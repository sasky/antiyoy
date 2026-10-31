//! The app's screens (M6): the title, the level select and the game itself, as a Bevy
//! state. Screen commands (`UiCommand::StartLevel`, `Continue`, …) move between them and
//! start or resume games; the board exists only while `Screen::Playing` (spawned by
//! `sync_board`, despawned on leaving), and the floor grid is every screen's backdrop.
//! The HUD sees the screen, the save and the level list through `HudSnapshot` only.

use antiyoy_levels::{Difficulty, Tier, campaign, next_level, tier_firsts};
use bevy::prelude::*;
use bevy::window::RequestRedraw;

use crate::board::{
    GameRes, HudSnapshot, SaveSync, Selection, UiCommand, autosave, despawn_board, restart_with,
    seed_for,
};
use crate::camera::CameraRig;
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
    /// Set once saved progress exists (M6 Task 4).
    #[allow(dead_code)]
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
pub fn level_cells(save: Option<SaveInfo>) -> Vec<LevelCell> {
    campaign()
        .iter()
        .map(|l| LevelCell {
            number: l.number,
            tier: l.tier,
            difficulty: l.difficulty,
            state: cell_state(l.number, save),
        })
        .collect()
}

/// A cell's state. Until saved progress exists (M6 Task 4 swaps this body for completed
/// levels and `is_unlocked`): the first level of each tier is unlocked, the saved game's
/// level is in progress (tappable: it resumes), every other level is locked.
pub fn cell_state(number: u32, save: Option<SaveInfo>) -> CellState {
    if save.is_some_and(|s| s.level == number) {
        CellState::InProgress
    } else if tier_firsts().any(|n| n == number) {
        CellState::Unlocked
    } else {
        CellState::Locked
    }
}

/// Where a screen command leads: the screen to show, and whether a different game now
/// sits in `GameRes` (the board and the camera start over for it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    pub to: Screen,
    pub new_game: bool,
}

impl Flow {
    fn show(to: Screen) -> Option<Self> {
        Some(Self {
            to,
            new_game: false,
        })
    }

    fn play(new_game: bool) -> Option<Self> {
        Some(Self {
            to: Screen::Playing,
            new_game,
        })
    }
}

/// One screen command against the game, the selection and the save; `None` when it
/// does nothing. Plain function so the flow is unit-tested.
/// - `StartLevel(n)` resumes the save when it is level `n`'s; otherwise it starts `n`
///   fresh and removes the save. Until Task 4's abandon check, that overwrites another
///   level's save without asking.
/// - `Continue` / `KeepPlaying` resume the save (`GameRes` already holds it unless the
///   session started elsewhere, e.g. a deep link).
/// - `QuitToLevels` writes the save first (a quit during the rivals' turn included), so
///   CONTINUE resumes exactly this game.
/// - `NextLevel` starts the campaign level after the current one fresh.
/// - `Abandon(n)` is wired by Task 4 (progress and the abandon check); a no-op here.
pub fn screen_command(
    g: &mut GameRes,
    sel: &mut Selection,
    msg: UiCommand,
    storage: &dyn Storage,
    sync: &mut SaveSync,
) -> Option<Flow> {
    match msg {
        UiCommand::StartLevel(n) => {
            if !campaign().iter().any(|l| l.number == n) {
                warn!("{msg:?} ignored: no such campaign level");
                return None;
            }
            if sync.info.is_some_and(|s| s.level == n) {
                return resume(g, sel, storage, sync);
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
        UiCommand::NextLevel => match next_level(g.level) {
            Some(n) => start(g, sel, n, storage, sync),
            None => {
                warn!("{msg:?} ignored: level {} is the last", g.level);
                None
            }
        },
        UiCommand::Abandon(_) => {
            warn!("{msg:?} ignored: the abandon check is M6 Task 4");
            None
        }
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
    mut rig: Option<ResMut<CameraRig>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    for &msg in msgs.read().filter(|m| m.is_screen()) {
        let Some(flow) = screen_command(&mut game, &mut selection, msg, &*storage.0, &mut sync)
        else {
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
/// the counters, and the level cells while the level select shows.
pub fn sync_screen(
    screen: Res<State<Screen>>,
    game: Res<GameRes>,
    sync: Res<SaveSync>,
    mut hud: ResMut<HudSnapshot>,
    mut done: Local<bool>,
) {
    if *done && !screen.is_changed() && !game.is_changed() && !sync.is_changed() {
        return;
    }
    *done = true;
    let now = *screen.get();
    hud.screen = now;
    hud.level = game.level;
    hud.next_level = next_level(game.level);
    hud.save = sync.info;
    hud.total = campaign().len() as u32;
    // Saved progress is Task 4.
    hud.completed = 0;
    hud.confirm_abandon = None;
    if now == Screen::Levels {
        let cells = level_cells(sync.info);
        if hud.levels != cells {
            hud.levels = cells;
        }
    }
}

/// Registers the screen state (starting on `initial`) and its enter / exit systems; the
/// command and snapshot systems run in `main`'s update chain.
pub fn add(app: &mut App, initial: Screen) {
    app.insert_state(initial)
        .init_resource::<NewGame>()
        .add_systems(OnExit(Screen::Playing), despawn_board)
        .add_systems(OnEnter(Screen::Playing), frame_new_game);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{
        BoardIndex, Overlay, TentView, TileView, apply_ui_commands, handle_and_save,
    };
    use crate::storage::MemStorage;
    use antiyoy_core::{Command, Coord};

    fn sync_with(info: Option<SaveInfo>) -> SaveSync {
        SaveSync {
            enabled: true,
            saved: 1,
            note: None,
            info,
        }
    }

    /// Level 1 with one END TURN played and saved.
    fn saved_game() -> (GameRes, Selection, SaveSync, MemStorage) {
        let mut g = GameRes::start_level(1);
        let mut sel = Selection::default();
        let mut sync = sync_with(None);
        sync.saved = g.version;
        let mem = MemStorage::default();
        let end = UiCommand::Command(Command::EndTurn);
        handle_and_save(&mut g, &mut sel, end, 0.0, &mem, &mut sync);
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

    /// R3 (M6 Task 3): until Task 4's abandon check, starting another level removes the
    /// save of the game in progress.
    #[test]
    fn start_level_plays_that_level_fresh() {
        let (mut g, mut sel, mut sync, mem) = saved_game();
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
        // Not a campaign level: ignored.
        let n = campaign().len() as u32 + 1;
        let flow = screen_command(&mut g, &mut sel, UiCommand::StartLevel(n), &mem, &mut sync);
        assert_eq!((flow, g.level), (None, 11));
    }

    #[test]
    fn next_level_starts_the_next_included_level() {
        let mut g = GameRes::start_level(4);
        let mut sel = Selection::default();
        let mut sync = sync_with(None);
        let mem = MemStorage::default();
        let flow = screen_command(&mut g, &mut sel, UiCommand::NextLevel, &mem, &mut sync);
        assert_eq!(flow, Flow::play(true));
        assert_eq!(Some(g.level), next_level(4));
        assert_eq!(g.level, 5);
        // The last level has no next.
        let last = campaign().last().unwrap().number;
        let mut g = GameRes::start_level(last);
        let flow = screen_command(&mut g, &mut sel, UiCommand::NextLevel, &mem, &mut sync);
        assert_eq!((flow, g.level), (None, last));
    }

    #[test]
    fn cells_unlock_tier_firsts_and_mark_the_saved_level() {
        let cells = level_cells(Some(SaveInfo::new(7, 3)));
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
        .insert_resource(GameRes::start_level(9))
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

        // NEXT from the game: the same screen, the next level (`sync_board` respawns
        // the board: `next_level_respawns_the_board_before_it_syncs`).
        send(&mut app, UiCommand::NextLevel);
        assert_eq!(screen(&app), Screen::Playing);
        assert_eq!(app.world().resource::<GameRes>().level, 6);
        assert_eq!(alive(&app, &[floor]), 1);
    }
}
