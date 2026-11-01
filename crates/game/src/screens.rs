//! The app's screens (M6): the title, the level select and the game itself, as a Bevy
//! state. Screen commands (`UiCommand::StartLevel`, `Continue`, …) move between them and
//! start or resume games; the board exists only while `Screen::Playing` (spawned by
//! `sync_board`, despawned on leaving), and the floor grid is every screen's backdrop.
//! The HUD sees the screen, the save, the progress and the level list through
//! `HudSnapshot` only. Starting a level over another level's save asks first (the
//! abandon panel, `ConfirmAbandon`; docs/decisions.md I12).

use antiyoy_core::GameStatus;
use antiyoy_levels::{Difficulty, Tier, campaign, next_level};
use bevy::prelude::*;
use bevy::window::RequestRedraw;

use crate::board::{
    GameRes, HudSnapshot, SaveSync, Selection, UiCommand, autosave, despawn_board, restart_with,
    seed_for,
};
use crate::camera::CameraRig;
use crate::progress::{Progress, is_unlocked};
use crate::storage::{GameStorage, SAVE_KEY, SaveGame, Storage, decode};

#[derive(States, Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Screen {
    #[default]
    Title,
    Levels,
    Playing,
}

impl Screen {
    /// Lower-case name for logs and the probe.
    pub fn name(self) -> &'static str {
        match self {
            Screen::Title => "title",
            Screen::Levels => "levels",
            Screen::Playing => "playing",
        }
    }
}

/// What the stored save holds, for the title's CONTINUE line and the abandon panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveInfo {
    pub level: u32,
    /// The core round (the HUD shows `round + 1`, as the turn chip does).
    pub round: u32,
    /// The level's header difficulty (not an `ANTIYOY_AI` / `?ai=` override).
    pub difficulty: Difficulty,
}

impl SaveInfo {
    pub fn new(level: u32, round: u32) -> Self {
        Self {
            level,
            round,
            difficulty: level_difficulty(level),
        }
    }

    pub fn of(save: &SaveGame) -> Self {
        Self::new(save.level, save.state.game.round)
    }
}

/// A campaign level's header difficulty (`Easy` for a number not in the campaign).
pub fn level_difficulty(level: u32) -> Difficulty {
    campaign()
        .iter()
        .find(|l| l.number == level)
        .map_or(Difficulty::Easy, |l| l.difficulty)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellState {
    Locked,
    Unlocked,
    InProgress,
    Completed,
}

/// One level select cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelCell {
    pub number: u32,
    pub tier: Tier,
    pub difficulty: Difficulty,
    pub state: CellState,
}

/// Every campaign level as a cell, in campaign order.
pub fn level_cells(save: Option<SaveInfo>, progress: &Progress) -> Vec<LevelCell> {
    campaign()
        .iter()
        .map(|l| LevelCell {
            number: l.number,
            tier: l.tier,
            difficulty: l.difficulty,
            state: cell_state(l.number, save, progress),
        })
        .collect()
}

/// A cell's state (I12): in progress if it is the saved game's level (its tap resumes
/// the save, so this wins over completed), completed if the progress has it, unlocked
/// by `progress::is_unlocked` (the tier firsts and the level after a completed one),
/// else locked.
pub fn cell_state(number: u32, save: Option<SaveInfo>, progress: &Progress) -> CellState {
    if save.is_some_and(|s| s.level == number) {
        CellState::InProgress
    } else if progress.completed.contains(&number) {
        CellState::Completed
    } else if is_unlocked(progress, number) {
        CellState::Unlocked
    } else {
        CellState::Locked
    }
}

/// Completed levels that are in the campaign (the level select counter).
pub fn completed_count(progress: &Progress) -> u32 {
    campaign()
        .iter()
        .filter(|l| progress.completed.contains(&l.number))
        .count() as u32
}

/// A tier's Java index range, for its level select header (`JAVA 3–8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TierRange {
    pub tier: Tier,
    pub java_min: u32,
    pub java_max: u32,
}

/// The Java index range of every tier with included levels, in campaign order.
pub fn tier_ranges() -> Vec<TierRange> {
    let mut ranges: Vec<TierRange> = Vec::new();
    for l in campaign() {
        match ranges.iter_mut().find(|r| r.tier == l.tier) {
            Some(r) => {
                r.java_min = r.java_min.min(l.java_index);
                r.java_max = r.java_max.max(l.java_index);
            }
            None => ranges.push(TierRange {
                tier: l.tier,
                java_min: l.java_index,
                java_max: l.java_index,
            }),
        }
    }
    ranges
}

fn in_campaign(n: u32) -> bool {
    campaign().iter().any(|l| l.number == n)
}

/// Where a screen command leads: the screen to show, whether a different game now
/// sits in `GameRes` (the board and the camera start over for it), and the level the
/// abandon panel asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    pub to: Screen,
    pub new_game: bool,
    pub confirm: Option<u32>,
}

impl Flow {
    fn show(to: Screen) -> Option<Self> {
        Some(Self {
            to,
            new_game: false,
            confirm: None,
        })
    }

    fn play(new_game: bool) -> Option<Self> {
        Some(Self {
            to: Screen::Playing,
            new_game,
            confirm: None,
        })
    }

    /// Stay on the level select with the abandon panel up for `level`.
    fn confirm(level: u32) -> Option<Self> {
        Some(Self {
            to: Screen::Levels,
            new_game: false,
            confirm: Some(level),
        })
    }
}

/// One screen command against the game, the selection and the save; `None` when it
/// does nothing. Plain function so the flow is unit-tested (docs/decisions.md I12).
/// - `StartLevel(n)` with no save starts `n` fresh. With the save of level `n` it
///   resumes that game (the in-progress cell reads as "continue"; RESTART starts over).
///   With another level's save it starts nothing and asks: `Flow::confirm(n)`, the
///   abandon panel.
/// - `Abandon(n)` (the panel's ABANDON) removes the save and starts `n` fresh.
/// - `Continue` / `KeepPlaying` resume the save (`GameRes` already holds it unless the
///   session started elsewhere, e.g. a deep link).
/// - `QuitToLevels` writes the save first (a quit during the rivals' turn included), so
///   CONTINUE resumes exactly this game; a finished game has no save (`autosave`).
/// - `NextLevel` starts the campaign level after the current one fresh (the win's save
///   is already gone), on a won game only: a second NEXT in the same frame meets the
///   new level in play and does nothing, instead of skipping a level.
pub fn screen_command(
    g: &mut GameRes,
    sel: &mut Selection,
    msg: UiCommand,
    storage: &dyn Storage,
    sync: &mut SaveSync,
) -> Option<Flow> {
    match msg {
        UiCommand::StartLevel(n) | UiCommand::Abandon(n) if !in_campaign(n) => {
            warn!("{msg:?} ignored: no such campaign level");
            None
        }
        UiCommand::StartLevel(n) => match sync.info {
            Some(save) if save.level == n => resume(g, sel, storage, sync),
            Some(save) => {
                info!(
                    "save: level {} is in progress; asking before level {n}",
                    save.level
                );
                Flow::confirm(n)
            }
            None => start(g, sel, n, storage, sync),
        },
        UiCommand::Abandon(n) => {
            if let Some(save) = sync.info {
                info!("save: abandoned level {} for level {n}", save.level);
            }
            start(g, sel, n, storage, sync)
        }
        UiCommand::Continue | UiCommand::KeepPlaying => resume(g, sel, storage, sync),
        UiCommand::ShowLevels => Flow::show(Screen::Levels),
        UiCommand::ShowTitle => Flow::show(Screen::Title),
        UiCommand::QuitToLevels => {
            autosave(storage, g, sync, false);
            *sel = Selection::default();
            Flow::show(Screen::Levels)
        }
        UiCommand::NextLevel if g.state.game.status != GameStatus::Won => {
            warn!("{msg:?} ignored: level {} is not won", g.level);
            None
        }
        UiCommand::NextLevel => match next_level(g.level) {
            Some(n) => start(g, sel, n, storage, sync),
            None => {
                warn!("{msg:?} ignored: level {} is the last", g.level);
                None
            }
        },
        _ => None,
    }
}

/// A fresh game of `level`; a fresh level has nothing worth resuming, so the save goes.
fn start(
    g: &mut GameRes,
    sel: &mut Selection,
    level: u32,
    storage: &dyn Storage,
    sync: &mut SaveSync,
) -> Option<Flow> {
    restart_with(g, sel, level);
    autosave(storage, g, sync, true);
    Flow::play(true)
}

/// Back into the saved game: `GameRes` when it already is that game (undo history and
/// the AIs kept), else the save loaded from storage.
fn resume(
    g: &mut GameRes,
    sel: &mut Selection,
    storage: &dyn Storage,
    sync: &mut SaveSync,
) -> Option<Flow> {
    let Some(save) = storage.load(SAVE_KEY).and_then(|json| decode(&json)) else {
        warn!("save: nothing to resume");
        sync.info = None;
        return None;
    };
    if save.level == g.level && save.state == g.state {
        return Flow::play(false);
    }
    let (version, over, seed) = (g.version + 1, g.ai_override(), seed_for(save.level));
    *g = GameRes::resume(save, seed).with_ai(over);
    g.version = version;
    sync.saved = version;
    *sel = Selection::default();
    info!("save: resumed level {}", g.level);
    Flow::play(true)
}

/// Set when a screen command put a different game in `GameRes`; `OnEnter(Playing)`
/// frames the camera on it.
#[derive(Resource, Default)]
pub struct NewGame(pub bool);

/// The level whose cell was tapped while another level's game is saved: the level
/// select shows the abandon panel for it (`HudSnapshot.confirm_abandon`). Set by that
/// `StartLevel` only; every other screen command (ABANDON, KEEP PLAYING, BACK) clears it.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct ConfirmAbandon(pub Option<u32>);

/// Applies the screen commands (`UiCommand::is_screen`) after the game's own
/// (`apply_ui_commands`), moving to the screen they lead to. A new game started while
/// the game shows (NEXT) stays on `Playing`: `sync_board` sees the new level and
/// respawns the board in the same frame (`BoardIndex` keys its tiles on the level).
#[allow(clippy::too_many_arguments)]
pub fn apply_screen_commands(
    mut msgs: MessageReader<UiCommand>,
    mut game: ResMut<GameRes>,
    mut selection: ResMut<Selection>,
    storage: Res<GameStorage>,
    mut sync: ResMut<SaveSync>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut new_game: ResMut<NewGame>,
    mut confirm: ResMut<ConfirmAbandon>,
    mut rig: Option<ResMut<CameraRig>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    for &msg in msgs.read().filter(|m| m.is_screen()) {
        let flow = screen_command(&mut game, &mut selection, msg, &*storage.0, &mut sync);
        let ask = flow.and_then(|f| f.confirm);
        if confirm.0 != ask {
            confirm.0 = ask;
            redraw.write(RequestRedraw);
        }
        let Some(flow) = flow else {
            continue;
        };
        if flow.to != *screen.get() {
            // `OnEnter(Playing)` frames a new game.
            new_game.0 |= flow.new_game;
            info!("screen: {} (level {})", flow.to.name(), game.level);
            next.set(flow.to);
        } else if flow.new_game {
            // A new game while it shows (NEXT): no re-entry, which would only land next
            // frame (`StateTransition` runs before `Update`); `sync_board` respawns the
            // board for the new level this frame, and the camera frames it now.
            info!("screen: {} (level {})", flow.to.name(), game.level);
            if let Some(rig) = rig.as_deref_mut() {
                rig.frame(&game);
            }
        }
        // The transition happens next frame; render on demand would wait for input.
        redraw.write(RequestRedraw);
    }
}

/// `OnEnter(Screen::Playing)`: frame the camera on a newly started or resumed game.
pub fn frame_new_game(
    mut new_game: ResMut<NewGame>,
    game: Res<GameRes>,
    rig: Option<ResMut<CameraRig>>,
) {
    if std::mem::take(&mut new_game.0)
        && let Some(mut rig) = rig
    {
        rig.frame(&game);
    }
}

/// Fills the snapshot's screen fields: the screen, the level and the next one, the save,
/// the counters, the abandon panel's level, and the level cells and tier ranges while
/// the level select shows.
pub fn sync_screen(
    screen: Res<State<Screen>>,
    game: Res<GameRes>,
    sync: Res<SaveSync>,
    confirm: Res<ConfirmAbandon>,
    mut hud: ResMut<HudSnapshot>,
    mut done: Local<bool>,
) {
    let changed =
        screen.is_changed() || game.is_changed() || sync.is_changed() || confirm.is_changed();
    if *done && !changed {
        return;
    }
    *done = true;
    let now = *screen.get();
    hud.screen = now;
    hud.level = game.level;
    hud.next_level = next_level(game.level);
    hud.save = sync.info;
    hud.total = campaign().len() as u32;
    hud.completed = completed_count(&sync.progress);
    hud.confirm_abandon = confirm.0.filter(|_| now == Screen::Levels);
    if now == Screen::Levels {
        let cells = level_cells(sync.info, &sync.progress);
        if hud.levels != cells {
            hud.levels = cells;
        }
        if hud.tier_ranges.is_empty() {
            hud.tier_ranges = tier_ranges();
        }
    }
}

/// Registers the screen state (starting on `initial`) and its enter / exit systems; the
/// command and snapshot systems run in `main`'s update chain.
pub fn add(app: &mut App, initial: Screen) {
    app.insert_state(initial)
        .init_resource::<NewGame>()
        .init_resource::<ConfirmAbandon>()
        .add_systems(OnExit(Screen::Playing), despawn_board)
        .add_systems(OnEnter(Screen::Playing), frame_new_game);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{
        BoardIndex, Overlay, TentView, TileView, apply_ui_commands, handle_and_save, step_and_save,
    };
    use crate::progress::{PROGRESS_KEY, load_progress};
    use crate::storage::MemStorage;
    use antiyoy_core::rules::{NEUTRAL_FRACTION, PLAYER_FRACTION};
    use antiyoy_core::{Command, Coord, Object};
    use antiyoy_levels::tier_firsts;

    fn sync_with(info: Option<SaveInfo>) -> SaveSync {
        SaveSync {
            enabled: true,
            saved: 1,
            note: None,
            info,
            progress: Progress::default(),
        }
    }

    /// Strips every rival (or, with `lose`, the human) off the board: hexes neutral,
    /// buildings and units gone, provinces dropped, as `main`'s `ANTIYOY_STATUS` setup
    /// does to a level. The human's next END TURN then wins (loses) through core.
    fn decide_on_end_turn(g: &mut GameRes, lose: bool) {
        let gone = |f: u8| (f == PLAYER_FRACTION) == lose && f != NEUTRAL_FRACTION;
        for h in g
            .state
            .field
            .iter_mut()
            .filter(|h| h.active && gone(h.fraction))
        {
            h.fraction = NEUTRAL_FRACTION;
            h.unit = None;
            if h.contains_building() {
                h.object = Object::None;
            }
        }
        g.state.provinces.retain(|p| !gone(p.fraction));
        antiyoy_core::invariants::check(&g.state).expect("still valid");
    }

    /// Level `n` fresh, marked won (NEXT acts on a won game only).
    fn won(n: u32) -> GameRes {
        let mut g = GameRes::start_level(n);
        g.state.game.status = GameStatus::Won;
        g
    }

    fn end_turn(g: &mut GameRes, sel: &mut Selection, mem: &MemStorage, sync: &mut SaveSync) {
        let end = UiCommand::Command(Command::EndTurn);
        handle_and_save(g, sel, end, 0.0, mem, sync);
    }

    /// Level 1 with one END TURN and the rivals' turns played, and saved.
    fn saved_game() -> (GameRes, Selection, SaveSync, MemStorage) {
        let mut g = GameRes::start_level(1);
        let mut sel = Selection::default();
        let mut sync = sync_with(None);
        sync.saved = g.version;
        let mem = MemStorage::default();
        end_turn(&mut g, &mut sel, &mem, &mut sync);
        step_and_save(&mut g, &mut sel, 0.0, true, &mem, &mut sync);
        assert!(g.is_human_turn());
        assert!(mem.load(SAVE_KEY).is_some());
        (g, sel, sync, mem)
    }

    #[test]
    fn quit_to_levels_keeps_the_save_and_continue_resumes_it() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        sel.menu_open = true;
        let state = g.state.clone();
        let flow = screen_command(&mut g, &mut sel, UiCommand::QuitToLevels, &mem, &mut sync);
        assert_eq!(flow, Flow::show(Screen::Levels));
        assert!(!sel.menu_open, "the menu closes");
        let info = sync.info.expect("the save stays");
        assert_eq!((info.level, info.round), (1, g.state.game.round));
        assert_eq!(info.difficulty, Difficulty::Easy);
        assert_eq!(decode(&mem.load(SAVE_KEY).unwrap()).unwrap().state, g.state);
        let flow = screen_command(&mut g, &mut sel, UiCommand::ShowTitle, &mem, &mut sync);
        assert_eq!(flow, Flow::show(Screen::Title));
        let flow = screen_command(&mut g, &mut sel, UiCommand::ShowLevels, &mem, &mut sync);
        assert_eq!(flow, Flow::show(Screen::Levels));
        // CONTINUE: the same game, not a new one.
        let flow = screen_command(&mut g, &mut sel, UiCommand::Continue, &mem, &mut sync);
        assert_eq!(flow, Flow::play(false));
        assert_eq!(g.state, state);
        // Tapping the in-progress cell resumes it too.
        let flow = screen_command(&mut g, &mut sel, UiCommand::StartLevel(1), &mem, &mut sync);
        assert_eq!(flow, Flow::play(false));
        assert_eq!(g.state, state);
    }

    /// A session that started on another game (a deep link): CONTINUE loads the save.
    #[test]
    fn continue_loads_the_save_when_another_game_is_up() {
        let (saved, _, _, mem) = saved_game();
        let mut g = GameRes::start_level(5);
        let mut sel = Selection::default();
        let mut sync = sync_with(Some(SaveInfo::new(1, saved.state.game.round)));
        let flow = screen_command(&mut g, &mut sel, UiCommand::Continue, &mem, &mut sync);
        assert_eq!(flow, Flow::play(true));
        assert_eq!((g.level, &g.state), (1, &saved.state));
        assert_eq!(sync.saved, g.version, "no rewrite of what was just loaded");
        // No save at all: nothing happens.
        let empty = MemStorage::default();
        let mut sync = sync_with(None);
        let flow = screen_command(&mut g, &mut sel, UiCommand::Continue, &empty, &mut sync);
        assert_eq!(flow, None);
    }

    /// I12: with no save, a cell starts its level fresh at once.
    #[test]
    fn start_level_without_a_save_plays_that_level_fresh() {
        let mut g = GameRes::start_level(1);
        let mut sel = Selection::default();
        let mut sync = sync_with(None);
        let mem = MemStorage::default();
        sel.unit = Some(Coord::new(1, 1));
        let version = g.version;
        let flow = screen_command(&mut g, &mut sel, UiCommand::StartLevel(11), &mem, &mut sync);
        assert_eq!(flow, Flow::play(true));
        assert_eq!(g.level, 11);
        assert_eq!(g.state.game.round, 0);
        assert!(g.version > version, "views rebuild");
        assert_eq!(sel.unit, None);
        assert_eq!(sync.info, None);
        assert!(mem.load(SAVE_KEY).is_none());
        // Not a campaign level: ignored (ABANDON too).
        let n = campaign().len() as u32 + 1;
        for msg in [UiCommand::StartLevel(n), UiCommand::Abandon(n)] {
            let flow = screen_command(&mut g, &mut sel, msg, &mem, &mut sync);
            assert_eq!((flow, g.level), (None, 11));
        }
    }

    /// I12 (ruling R6): the saved level's own cell resumes that game, never a fresh
    /// start and never the abandon panel.
    #[test]
    fn the_saved_levels_cell_resumes_it() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        let state = g.state.clone();
        let flow = screen_command(&mut g, &mut sel, UiCommand::QuitToLevels, &mem, &mut sync);
        assert_eq!(flow, Flow::show(Screen::Levels));
        let flow = screen_command(&mut g, &mut sel, UiCommand::StartLevel(1), &mem, &mut sync);
        assert_eq!(flow, Flow::play(false));
        assert_eq!((g.level, &g.state), (1, &state));
        // A session holding another game (a deep link) loads the save for it.
        let mut other = GameRes::start_level(5);
        let flow = screen_command(
            &mut other,
            &mut sel,
            UiCommand::StartLevel(1),
            &mem,
            &mut sync,
        );
        assert_eq!(flow, Flow::play(true));
        assert_eq!((other.level, &other.state), (1, &state));
    }

    /// I12: another level's cell while a game is saved asks first. KEEP PLAYING resumes
    /// the saved game; ABANDON removes the save and starts the tapped level.
    #[test]
    fn another_levels_cell_asks_before_abandoning_the_save() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        let state = g.state.clone();
        let saved = mem.load(SAVE_KEY);
        screen_command(&mut g, &mut sel, UiCommand::QuitToLevels, &mem, &mut sync);
        let flow = screen_command(&mut g, &mut sel, UiCommand::StartLevel(5), &mem, &mut sync);
        assert_eq!(flow, Flow::confirm(5));
        assert_eq!(flow.unwrap().to, Screen::Levels);
        assert_eq!((g.level, &g.state), (1, &state), "nothing started");
        assert_eq!(mem.load(SAVE_KEY), saved, "the save is untouched");
        // KEEP PLAYING: the saved game, as it was.
        let flow = screen_command(&mut g, &mut sel, UiCommand::KeepPlaying, &mem, &mut sync);
        assert_eq!(flow, Flow::play(false));
        assert_eq!((g.level, &g.state), (1, &state));
        // Asked again, ABANDON: level 5 fresh, the save gone.
        screen_command(&mut g, &mut sel, UiCommand::QuitToLevels, &mem, &mut sync);
        let flow = screen_command(&mut g, &mut sel, UiCommand::StartLevel(5), &mem, &mut sync);
        assert_eq!(flow, Flow::confirm(5));
        let flow = screen_command(&mut g, &mut sel, UiCommand::Abandon(5), &mem, &mut sync);
        assert_eq!(flow, Flow::play(true));
        assert_eq!((g.level, g.state.game.round), (5, 0));
        assert_eq!(sync.info, None);
        assert!(mem.load(SAVE_KEY).is_none());
        // With the save gone, the next cell starts at once.
        let flow = screen_command(&mut g, &mut sel, UiCommand::StartLevel(11), &mem, &mut sync);
        assert_eq!((flow, g.level), (Flow::play(true), 11));
    }

    /// I12: a win marks the level complete and saves the progress, and removes the game
    /// save, before the overlay shows (the same `handle_and_save`); NEXT plays the next
    /// level; the level select shows the won level completed and the next unlocked, also
    /// after a reload (progress read back from storage).
    #[test]
    fn a_win_completes_the_level_and_drops_the_save() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        decide_on_end_turn(&mut g, false);
        end_turn(&mut g, &mut sel, &mem, &mut sync);
        assert_eq!(g.state.game.status, GameStatus::Won);
        assert_eq!(sync.progress.completed, vec![1]);
        assert_eq!(load_progress(&mem), sync.progress, "stored");
        assert!(mem.load(PROGRESS_KEY).is_some());
        assert!(mem.load(SAVE_KEY).is_none(), "no save of a finished game");
        assert_eq!(sync.info, None);
        // Anything else under the overlay (the menu) writes nothing back.
        handle_and_save(
            &mut g,
            &mut sel,
            UiCommand::Menu(true),
            0.0,
            &mem,
            &mut sync,
        );
        assert!(mem.load(SAVE_KEY).is_none());
        assert_eq!(sync.progress.completed, vec![1]);
        // NEXT: level 2, fresh, no save to ask about.
        let flow = screen_command(&mut g, &mut sel, UiCommand::NextLevel, &mem, &mut sync);
        assert_eq!(flow, Flow::play(true));
        assert_eq!((g.level, g.state.game.round), (2, 0));
        let state =
            |cells: &[LevelCell], n: u32| cells.iter().find(|c| c.number == n).unwrap().state;
        let cells = level_cells(sync.info, &sync.progress);
        assert_eq!(state(&cells, 1), CellState::Completed);
        assert_eq!(state(&cells, 2), CellState::Unlocked);
        assert_eq!(state(&cells, 3), CellState::Locked);
        assert_eq!(completed_count(&sync.progress), 1);
        // A reload reads the same progress and builds the same cells.
        let reloaded = load_progress(&mem);
        assert_eq!(level_cells(None, &reloaded), cells);
    }

    /// I12: a win can land inside a rival turn (with 7 fractions, as on level 37, the
    /// rivals can wipe each other out and leave the human alone): `step_and_save` then
    /// marks the level complete, removes the save and NEXT is offered, as after the
    /// human's own END TURN.
    #[test]
    fn a_win_during_the_rivals_turn_completes_the_level() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        // The human ends the turn while rivals still hold land, so nothing is decided.
        end_turn(&mut g, &mut sel, &mem, &mut sync);
        assert!(g.rivals_moving());
        assert!(mem.load(SAVE_KEY).is_some(), "the rival turn starts saved");
        // The rivals are gone before the current rival's turn ends (as if eliminated
        // by each other): its END TURN decides the game for the human.
        decide_on_end_turn(&mut g, false);
        assert!(step_and_save(&mut g, &mut sel, 0.0, true, &mem, &mut sync));
        assert_eq!(g.state.game.status, GameStatus::Won);
        assert_eq!(sync.progress.completed, vec![1]);
        assert_eq!(load_progress(&mem), sync.progress, "stored");
        assert!(mem.load(SAVE_KEY).is_none(), "no save of a finished game");
        assert_eq!(sync.info, None);
        assert!(crate::hud::gameover::next_enabled(
            Some(g.state.game.status),
            next_level(g.level)
        ));
        let flow = screen_command(&mut g, &mut sel, UiCommand::NextLevel, &mem, &mut sync);
        assert_eq!(flow, Flow::play(true));
        assert_eq!((g.level, g.state.game.round), (2, 0));
    }

    /// I12: a loss removes the save too and completes nothing; QUIT TO LEVELS after a
    /// finished game leaves no save, so CONTINUE never reopens it.
    #[test]
    fn a_finished_game_leaves_no_save() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        decide_on_end_turn(&mut g, true);
        end_turn(&mut g, &mut sel, &mem, &mut sync);
        assert_eq!(g.state.game.status, GameStatus::Lost);
        assert!(sync.progress.completed.is_empty());
        assert!(mem.load(PROGRESS_KEY).is_none());
        assert!(mem.load(SAVE_KEY).is_none());
        let flow = screen_command(&mut g, &mut sel, UiCommand::QuitToLevels, &mem, &mut sync);
        assert_eq!(flow, Flow::show(Screen::Levels));
        assert!(mem.load(SAVE_KEY).is_none());
        assert_eq!(sync.info, None);
        let flow = screen_command(&mut g, &mut sel, UiCommand::Continue, &mem, &mut sync);
        assert_eq!(flow, None);
        // A won game quit the same way: no save either.
        let (mut g, mut sel, mut sync, mem) = saved_game();
        decide_on_end_turn(&mut g, false);
        end_turn(&mut g, &mut sel, &mem, &mut sync);
        screen_command(&mut g, &mut sel, UiCommand::QuitToLevels, &mem, &mut sync);
        assert!(mem.load(SAVE_KEY).is_none());
    }

    /// Dev sessions (a disabled sync) never write progress either.
    #[test]
    fn a_dev_session_records_no_progress() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        sync.enabled = false;
        decide_on_end_turn(&mut g, false);
        end_turn(&mut g, &mut sel, &mem, &mut sync);
        assert_eq!(g.state.game.status, GameStatus::Won);
        assert!(sync.progress.completed.is_empty());
        assert!(mem.load(PROGRESS_KEY).is_none());
    }

    #[test]
    fn next_level_starts_the_next_included_level() {
        let mut g = GameRes::start_level(4);
        let mut sel = Selection::default();
        let mut sync = sync_with(None);
        let mem = MemStorage::default();
        // Not won yet: NEXT does nothing.
        let flow = screen_command(&mut g, &mut sel, UiCommand::NextLevel, &mem, &mut sync);
        assert_eq!((flow, g.level), (None, 4));
        g.state.game.status = GameStatus::Won;
        let flow = screen_command(&mut g, &mut sel, UiCommand::NextLevel, &mem, &mut sync);
        assert_eq!(flow, Flow::play(true));
        assert_eq!(Some(g.level), next_level(4));
        assert_eq!(g.level, 5);
        // The last level has no next.
        let last = campaign().last().unwrap().number;
        let mut g = won(last);
        let flow = screen_command(&mut g, &mut sel, UiCommand::NextLevel, &mem, &mut sync);
        assert_eq!((flow, g.level), (None, last));
    }

    #[test]
    fn cells_unlock_tier_firsts_and_mark_the_saved_level() {
        let cells = level_cells(Some(SaveInfo::new(7, 3)), &Progress::default());
        assert_eq!(cells.len(), campaign().len());
        let state = |n: u32| cells.iter().find(|c| c.number == n).unwrap().state;
        for n in tier_firsts() {
            assert_eq!(state(n), CellState::Unlocked, "{n}");
        }
        assert_eq!(state(7), CellState::InProgress);
        assert_eq!(state(2), CellState::Locked);
        let unlocked = cells
            .iter()
            .filter(|c| c.state == CellState::Unlocked)
            .count();
        assert_eq!(unlocked, tier_firsts().count());
    }

    /// I12: completed levels show completed (even when saved again), the level after a
    /// completed one unlocks, the saved level is in progress.
    #[test]
    fn cells_follow_the_progress() {
        let mut progress = Progress::default();
        crate::progress::mark_complete(&mut progress, 1);
        crate::progress::mark_complete(&mut progress, 2);
        let cells = level_cells(Some(SaveInfo::new(3, 0)), &progress);
        let state = |n: u32| cells.iter().find(|c| c.number == n).unwrap().state;
        assert_eq!(state(1), CellState::Completed);
        assert_eq!(state(2), CellState::Completed);
        assert_eq!(state(3), CellState::InProgress);
        assert_eq!(state(4), CellState::Locked);
        assert_eq!(state(5), CellState::Unlocked);
        assert_eq!(completed_count(&progress), 2);
        // A number that is not in the campaign does not count.
        crate::progress::mark_complete(&mut progress, 9999);
        assert_eq!(completed_count(&progress), 2);
    }

    /// I12: a completed level that is also the save's level (replayed after the win)
    /// shows InProgress, because its tap resumes the save; once that game ends it is
    /// Completed again.
    #[test]
    fn a_replayed_completed_level_shows_in_progress() {
        let mut progress = Progress::default();
        crate::progress::mark_complete(&mut progress, 2);
        let state = |save: Option<SaveInfo>| {
            level_cells(save, &progress)
                .into_iter()
                .find(|c| c.number == 2)
                .unwrap()
                .state
        };
        assert_eq!(state(Some(SaveInfo::new(2, 4))), CellState::InProgress);
        assert_eq!(state(Some(SaveInfo::new(3, 0))), CellState::Completed);
        assert_eq!(state(None), CellState::Completed);
    }

    #[test]
    fn tier_ranges_come_from_the_campaign() {
        let ranges = tier_ranges();
        let tiers: Vec<Tier> = ranges.iter().map(|r| r.tier).collect();
        assert_eq!(tiers, [Tier::Easy, Tier::Normal, Tier::Hard, Tier::Expert]);
        for r in &ranges {
            let java = campaign()
                .iter()
                .filter(|l| l.tier == r.tier)
                .map(|l| l.java_index);
            assert_eq!(Some(r.java_min), java.clone().min());
            assert_eq!(Some(r.java_max), java.max());
        }
        assert_eq!((ranges[0].java_min, ranges[0].java_max), (3, 8));
    }

    /// I12 through the real systems: the abandon panel's level reaches the snapshot on
    /// the level select only, and ABANDON, KEEP PLAYING or BACK take it down.
    #[test]
    fn the_abandon_panel_shows_until_answered() {
        let (g, _, _, mem) = saved_game();
        let info = Some(SaveInfo::of(&decode(&mem.load(SAVE_KEY).unwrap()).unwrap()));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_resource(g)
            .init_resource::<Selection>()
            .init_resource::<HudSnapshot>()
            .init_resource::<BoardIndex>()
            .insert_resource(SaveSync {
                saved: 2,
                ..sync_with(info)
            })
            .insert_resource(GameStorage(Box::new(mem)))
            .add_message::<UiCommand>()
            .add_message::<RequestRedraw>()
            .add_systems(
                Update,
                (apply_ui_commands, apply_screen_commands, sync_screen).chain(),
            );
        add(&mut app, Screen::Levels);
        app.update();
        let send = |app: &mut App, msg: UiCommand| {
            app.world_mut().write_message(msg);
            app.update();
            app.update();
        };
        let hud = |app: &App| {
            let h = app.world().resource::<HudSnapshot>();
            (h.screen, h.confirm_abandon)
        };
        let level = |app: &App| app.world().resource::<GameRes>().level;
        let saved = |app: &App| app.world().resource::<GameStorage>().0.load(SAVE_KEY);
        assert_eq!(hud(&app), (Screen::Levels, None));
        assert_eq!(
            app.world().resource::<HudSnapshot>().tier_ranges,
            tier_ranges()
        );

        send(&mut app, UiCommand::StartLevel(5));
        assert_eq!(hud(&app), (Screen::Levels, Some(5)));
        assert_eq!(level(&app), 1);
        send(&mut app, UiCommand::KeepPlaying);
        assert_eq!(hud(&app), (Screen::Playing, None));
        assert_eq!(level(&app), 1);

        send(&mut app, UiCommand::QuitToLevels);
        send(&mut app, UiCommand::StartLevel(5));
        assert_eq!(hud(&app), (Screen::Levels, Some(5)));
        send(&mut app, UiCommand::ShowTitle);
        assert_eq!(hud(&app), (Screen::Title, None));
        send(&mut app, UiCommand::ShowLevels);
        assert_eq!(
            hud(&app),
            (Screen::Levels, None),
            "the question is not kept"
        );

        send(&mut app, UiCommand::StartLevel(5));
        assert_eq!(hud(&app), (Screen::Levels, Some(5)));
        assert!(saved(&app).is_some());
        send(&mut app, UiCommand::Abandon(5));
        assert_eq!(hud(&app), (Screen::Playing, None));
        assert_eq!(level(&app), 5);
        assert!(saved(&app).is_none(), "the old save is gone");
    }

    /// I12: NEXT acts on a won game only. Two NEXT activations in one frame (a double
    /// tap on a slow frame) start the next level once: the second meets level 2 in play
    /// and does nothing, rather than skipping to level 3 (still locked).
    #[test]
    fn two_nexts_in_one_frame_start_only_the_next_level() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
        decide_on_end_turn(&mut g, false);
        end_turn(&mut g, &mut sel, &mem, &mut sync);
        assert_eq!(g.state.game.status, GameStatus::Won);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_resource(g)
            .insert_resource(sel)
            .init_resource::<HudSnapshot>()
            .init_resource::<BoardIndex>()
            .insert_resource(sync)
            .insert_resource(GameStorage(Box::new(mem)))
            .add_message::<UiCommand>()
            .add_message::<RequestRedraw>()
            .add_systems(
                Update,
                (apply_ui_commands, apply_screen_commands, sync_screen).chain(),
            );
        add(&mut app, Screen::Playing);
        app.update();
        app.world_mut().write_message(UiCommand::NextLevel);
        app.world_mut().write_message(UiCommand::NextLevel);
        app.update();
        let g = app.world().resource::<GameRes>();
        assert_eq!((g.level, g.state.game.round), (2, 0));
        assert_eq!(g.state.game.status, GameStatus::Playing);
        let progress = &app.world().resource::<SaveSync>().progress;
        assert_eq!(cell_state(3, None, progress), CellState::Locked);
    }

    /// NEXT from inside the game, with the real system order of `main` (commands, then
    /// `sync_board`): level 9's tiles must not be synced against level 10's field (122 of
    /// them lie off it), and the new board is spawned whole.
    #[test]
    fn next_level_respawns_the_board_before_it_syncs() {
        use crate::board::sync_board;
        use crate::materials::MaterialLibrary;
        use crate::models::ModelLibrary;
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::state::app::StatesPlugin,
            bevy::asset::AssetPlugin::default(),
        ))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .insert_resource(won(9))
        .init_resource::<Selection>()
        .init_resource::<HudSnapshot>()
        .init_resource::<BoardIndex>()
        .init_resource::<MaterialLibrary>()
        .insert_resource(crate::platform::Platform {
            reduced_motion: false,
            dpr: 1.0,
            phone: false,
            pulse_fps: 30.0,
            safe_area: [0.0; 4],
            ai_override: None,
            ai_instant: true,
            level: None,
        })
        .insert_resource(sync_with(None))
        .insert_resource(GameStorage(Box::new(MemStorage::default())))
        .add_message::<UiCommand>()
        .add_message::<RequestRedraw>()
        .add_systems(
            Update,
            (
                apply_ui_commands,
                apply_screen_commands,
                sync_board.run_if(in_state(Screen::Playing)),
                sync_screen,
            )
                .chain(),
        );
        let lib = ModelLibrary::placeholders(&mut app.world_mut().resource_mut::<Assets<Mesh>>());
        app.insert_resource(lib);
        add(&mut app, Screen::Playing);
        // The board's tiles: their coords, which must all be land of the current game.
        let tiles = |app: &mut App| -> Vec<Coord> {
            let mut q = app.world_mut().query::<&TileView>();
            let mut v: Vec<Coord> = q.iter(app.world()).map(|t| t.coord).collect();
            v.sort_by_key(|c| (c.i1, c.i2));
            v
        };
        let land = |app: &App| -> Vec<Coord> {
            let g = app.world().resource::<GameRes>();
            let mut v: Vec<Coord> = g.state.field.active_hexes().map(|h| h.coord).collect();
            v.sort_by_key(|c| (c.i1, c.i2));
            v
        };
        app.update();
        app.update();
        assert_eq!(tiles(&mut app), land(&app), "level 9's board");
        let old = tiles(&mut app);
        assert_eq!(next_level(9), Some(10));
        app.world_mut().write_message(UiCommand::NextLevel);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<GameRes>().level, 10);
        assert_eq!(
            *app.world().resource::<State<Screen>>().get(),
            Screen::Playing
        );
        let new = tiles(&mut app);
        assert_eq!(new, land(&app), "level 10's board, whole");
        assert_ne!(new, old);
        // RESTART replaces the game in place on the same level: the same field, so the
        // tiles stay and sync against it.
        app.world_mut().write_message(UiCommand::Restart);
        for _ in 0..2 {
            app.update();
        }
        assert_eq!(app.world().resource::<GameRes>().level, 10);
        assert_eq!(tiles(&mut app), land(&app));
    }

    /// The flow through real state transitions: the board's entities go when the game
    /// is left (the floor stays), a level starts on its own board, NEXT stays in it.
    #[test]
    fn leaving_the_game_despawns_the_board_and_keeps_the_floor() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_resource(GameRes::start_level(1))
            .init_resource::<Selection>()
            .init_resource::<HudSnapshot>()
            .init_resource::<BoardIndex>()
            .insert_resource(sync_with(None))
            .insert_resource(GameStorage(Box::new(MemStorage::default())))
            .add_message::<UiCommand>()
            .add_message::<RequestRedraw>()
            .add_systems(
                Update,
                (apply_ui_commands, apply_screen_commands, sync_screen).chain(),
            );
        add(&mut app, Screen::Playing);
        app.update();
        let floor = app.world_mut().spawn(crate::floor::FloorGrid).id();
        let spawn_board = |app: &mut App| {
            let w = app.world_mut();
            let tile = w.spawn(TileView::test(Coord::new(0, 0))).id();
            let tent = w.spawn(TentView).id();
            let overlay = w.spawn(Overlay).id();
            let piece = w.spawn_empty().id();
            w.resource_mut::<BoardIndex>()
                .track_test_piece(Coord::new(0, 0), piece);
            [tile, tent, overlay, piece]
        };
        let send = |app: &mut App, msg: UiCommand| {
            app.world_mut().write_message(msg);
            app.update();
            // The transition runs on the next frame.
            app.update();
        };
        let screen = |app: &App| *app.world().resource::<State<Screen>>().get();
        let alive = |app: &App, es: &[Entity]| {
            es.iter()
                .filter(|&&e| app.world().get_entity(e).is_ok())
                .count()
        };

        let board = spawn_board(&mut app);
        send(&mut app, UiCommand::QuitToLevels);
        assert_eq!(screen(&app), Screen::Levels);
        assert_eq!(alive(&app, &board), 0, "the board is gone");
        assert_eq!(alive(&app, &[floor]), 1, "the floor stays");
        let hud = app.world().resource::<HudSnapshot>();
        assert_eq!(hud.screen, Screen::Levels);
        assert_eq!(hud.levels.len(), campaign().len());

        send(&mut app, UiCommand::ShowTitle);
        assert_eq!(screen(&app), Screen::Title);
        send(&mut app, UiCommand::StartLevel(5));
        assert_eq!(screen(&app), Screen::Playing);
        assert_eq!(app.world().resource::<GameRes>().level, 5);
        assert_eq!(app.world().resource::<HudSnapshot>().next_level, Some(6));

        // NEXT from the won game: the same screen, the next level (`sync_board`
        // respawns the board: `next_level_respawns_the_board_before_it_syncs`).
        app.world_mut().resource_mut::<GameRes>().state.game.status = GameStatus::Won;
        send(&mut app, UiCommand::NextLevel);
        assert_eq!(screen(&app), Screen::Playing);
        assert_eq!(app.world().resource::<GameRes>().level, 6);
        assert_eq!(alive(&app, &[floor]), 1);
    }
}
