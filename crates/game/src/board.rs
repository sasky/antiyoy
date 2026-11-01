//! The board: holds the core game, applies commands (the seam the HUD will use),
//! and keeps entities in sync with core state — tiles, pieces, Light Tents,
//! selection overlays and the unit-state animation.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::Duration;

use antiyoy_ai::{Ai, Difficulty, RandomAi, make_ai};
use antiyoy_core::rules::{MAX_STRENGTH, unit_tax};
use antiyoy_core::units::MoveKind;
use antiyoy_core::{Command, Coord, Event, GameStatus, Object, State, UndoStack, legal_moves};
use bevy::prelude::*;
use bevy::window::RequestRedraw;
use bevy::winit::{UpdateMode, WinitSettings};

use crate::geom::{p, polar};
use crate::intent::{HexInfo, Target, TrayItem, hex_info, hint_text, tray_cost, tray_targets};
use crate::materials::{MatKey, MaterialLibrary, Variant};
use crate::models::*;
use crate::palette::{emission, fraction_color};
use crate::platform::Platform;
use crate::present::BoardTarget;
use crate::progress::{Progress, mark_complete, save_progress};
use crate::screens::{LevelCell, SaveInfo, Screen, TierRange};
use crate::storage::{GameStorage, SAVE_KEY, SAVE_VERSION, SaveGame, Storage, encode};
use crate::tent::{FaceState, face_angle, face_states, faces_at_corner};

/// One global clock for every ready-unit pulse (and the END TURN pulse).
pub const PULSE_PERIOD: f32 = 1.6;
const LIFT: f32 = 0.10;
const LIFT_TIME: f32 = 0.12;

// ------------------------------------------------------------------ game + seam

#[derive(Resource)]
pub struct GameRes {
    pub state: State,
    pub undo: UndoStack,
    /// Bumped on every state change; views rebuild from it.
    pub version: u64,
    /// The fraction the local human plays (always 0 in the campaign).
    pub human: u8,
    /// The bundled level this game was started from (saved with it).
    pub level: u32,
    /// The difficulty the rivals play: the level's, unless `ai_override` is set.
    pub difficulty: Difficulty,
    /// `Platform.ai_override`, kept so `Restart` rebuilds the same AIs.
    ai_override: Option<Difficulty>,
    seed: u64,
    /// One AI per fraction, indexed by fraction (the human's slot is never asked).
    ais: Vec<Box<dyn Ai + Send + Sync>>,
    /// Commands the current rival has played this turn (pacing and the guard).
    rival_commands: u32,
    /// `Time::elapsed_secs` of the last paced rival step or turn start.
    rival_clock: f32,
    /// `Time::elapsed_secs` when the human's turn ended (for the `ai:` log line).
    rivals_since: f32,
}

impl GameRes {
    /// A game of `LEVEL` from `state` (tests and the dev setups that replace the level).
    pub fn new(state: State, seed: u64) -> Self {
        Self::new_at(state, LEVEL, seed)
    }

    /// A fresh game of bundled level `level`.
    pub fn start_level(level: u32) -> Self {
        Self::new_at(level_state(level), level, seed_for(level))
    }

    fn new_at(mut state: State, level: u32, seed: u64) -> Self {
        antiyoy_core::start(&mut state);
        Self::with_state(state, level, 0, seed)
    }

    /// Continue a saved game: the state is already started, undo history is empty and
    /// the AIs are rebuilt and re-seeded (docs/decisions.md I10). A save taken during
    /// the rivals' turns simply continues them.
    pub fn resume(save: SaveGame, seed: u64) -> Self {
        Self::with_state(save.state, save.level, save.human, seed)
    }

    fn with_state(state: State, level: u32, human: u8, seed: u64) -> Self {
        let difficulty = level_difficulty(level);
        let ais = build_ais(&state, difficulty, human, seed);
        Self {
            state,
            undo: UndoStack::new(),
            version: 1,
            human,
            level,
            difficulty,
            ai_override: None,
            seed,
            ais,
            rival_commands: 0,
            rival_clock: 0.0,
            rivals_since: 0.0,
        }
    }

    /// Rivals play `over` instead of the level's difficulty (`ANTIYOY_AI`, `?ai=`);
    /// `None` keeps the level's.
    pub fn with_ai(mut self, over: Option<Difficulty>) -> Self {
        self.ai_override = over;
        if let Some(d) = over {
            self.difficulty = d;
            self.ais = build_ais(&self.state, d, self.human, self.seed);
        }
        self
    }

    /// The rival difficulty override this game was built with (kept by every new game).
    pub fn ai_override(&self) -> Option<Difficulty> {
        self.ai_override
    }

    pub fn save(&self) -> SaveGame {
        SaveGame {
            version: SAVE_VERSION,
            level: self.level,
            human: self.human,
            state: self.state.clone(),
        }
    }

    pub fn is_human_turn(&self) -> bool {
        self.state.game.current_turn == self.human && self.state.game.status == GameStatus::Playing
    }

    /// A rival is to move: the game runs and it is not the human's turn.
    pub fn rivals_moving(&self) -> bool {
        self.state.game.current_turn != self.human && self.state.game.status == GameStatus::Playing
    }
}

/// The bundled level's difficulty (level 37, Java 71: balancer), as the AI crate numbers it.
fn level_difficulty(level: u32) -> Difficulty {
    antiyoy_levels::bundled(level)
        .and_then(|l| Difficulty::from_code(l.difficulty.code()))
        .unwrap_or(Difficulty::Easy)
}

/// One AI per fraction, `make_ai(difficulty, fraction, seed ^ (fraction << 16))`; the human's
/// slot holds a `RandomAi` that is never asked.
fn build_ais(
    state: &State,
    difficulty: Difficulty,
    human: u8,
    seed: u64,
) -> Vec<Box<dyn Ai + Send + Sync>> {
    (0..state.game.fractions_quantity)
        .map(|f| -> Box<dyn Ai + Send + Sync> {
            if f == human {
                Box::new(RandomAi::new(seed))
            } else {
                // `plan_turn` mixes in the round and the fraction itself; a plain
                // `seed ^ f` would cancel its `^ fraction` and give every rival the
                // same stream (the simulation's shape, crates/ai/tests).
                make_ai(difficulty, f, seed ^ ((f as u64) << 16))
            }
        })
        .collect()
}

/// The campaign level the game plays: 37, the converted Java 71 (the board the TS
/// port shipped as level 1; docs/decisions.md C4), the dev and acceptance map. `main`'s
/// dev setups use it too.
pub const LEVEL: u32 = 37;

/// A level's seed for `load_level` (capitals) and the AIs: its campaign number (C5).
pub fn seed_for(level: u32) -> u64 {
    level as u64
}

/// A fresh copy of a bundled level, before the game starts (`GameRes::new` starts it).
/// `GameRes::start_level` (new games, `UiCommand::Restart`) builds the game from this.
pub fn level_state(level: u32) -> State {
    let data = antiyoy_levels::bundled(level).expect("bundled level");
    antiyoy_levels::load_level(&data, seed_for(level))
}

/// What a HUD (or input) may ask for. The HUD only ever reads [`HudSnapshot`] and
/// sends these — Bevy UI or an HTML overlay can sit on either side of this seam.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub enum UiCommand {
    Command(Command),
    Undo,
    /// Enter placement mode for this tray item in the selected province.
    Tray(TrayItem),
    /// Pick the unit strength (1–4) for the UNIT item.
    Strength(u8),
    /// Leave placement mode and close the sheet; with neither open, clear the selection.
    Cancel,
    /// Start the bundled level again.
    Restart,
    /// Open (`true`) or close the menu panel.
    Menu(bool),
    /// The phone bottom sheet opened at this height (css px), or closed.
    Sheet(Option<f32>),
    // Screen commands (M6), handled by `screens::screen_command`.
    /// Play this campaign level (a level select cell).
    StartLevel(u32),
    /// Resume the saved game (title CONTINUE).
    Continue,
    /// Open the level select (title CAMPAIGN).
    ShowLevels,
    /// Back to the title (level select BACK).
    ShowTitle,
    /// Leave the game for the level select; the save is kept (menu QUIT TO LEVELS).
    QuitToLevels,
    /// Play the campaign level after this one (win overlay NEXT).
    NextLevel,
    /// Start this level over another level's save, confirmed (abandon panel ABANDON).
    Abandon(u32),
    /// Keep the saved game instead (abandon panel KEEP PLAYING; same as `Continue`).
    KeepPlaying,
}

impl UiCommand {
    /// Moves between screens or games (`screens::screen_command`), not a game command.
    pub fn is_screen(&self) -> bool {
        matches!(
            self,
            UiCommand::StartLevel(_)
                | UiCommand::Continue
                | UiCommand::ShowLevels
                | UiCommand::ShowTitle
                | UiCommand::QuitToLevels
                | UiCommand::NextLevel
                | UiCommand::Abandon(_)
                | UiCommand::KeepPlaying
        )
    }
}

/// Funds and profit per turn of the selected province (the funds chip).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProvinceInfo {
    pub money: i32,
    pub profit: i32,
}

/// One tray button: its cost for the selected province (prices that do not depend on
/// a province show without one), whether the province can pay it, and how many hexes
/// it could go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayState {
    pub item: TrayItem,
    pub cost: Option<i32>,
    pub affordable: bool,
    pub targets: usize,
}

/// One RECRUIT option (phone sheet card, desktop strength picker): a unit of strength
/// index + 1 bought by the selected province. Like [`TrayState`], with its upkeep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitOption {
    pub cost: i32,
    /// Upkeep per turn (positive).
    pub upkeep: i32,
    pub affordable: bool,
    pub targets: usize,
}

/// Read-only view of the game for the HUD.
#[derive(Resource, Clone, Debug)]
pub struct HudSnapshot {
    /// The fraction the local human plays (hex info says YOU for it).
    pub human: u8,
    pub current_turn: u8,
    pub round: u32,
    pub status: Option<GameStatus>,
    pub human_turn: bool,
    /// Any of the human's units can still act; when false, END TURN pulses.
    pub any_unit_ready: bool,
    /// Phase of the shared 1.6 s pulse clock, 0..1 (for the END TURN pulse).
    pub pulse_phase: f32,
    pub can_undo: bool,
    /// The selected province's funds and profit per turn.
    pub province: Option<ProvinceInfo>,
    /// UNIT, TOWER, FORTRESS, FARM, TREE in tray order.
    pub tray: [TrayState; 5],
    /// Strengths 1–4 for the selected province, whatever strength is picked: the
    /// UNIT button and the RECRUIT cards stay usable while a cheaper unit fits.
    pub units: [UnitOption; 4],
    /// The unit strength last picked (1–4).
    pub strength: u8,
    /// The tray item being placed, if any.
    pub placing: Option<TrayItem>,
    /// Context hint chip text.
    pub hint: &'static str,
    /// Long-press (else hover) hex and its info.
    pub hex_info: Option<(Coord, HexInfo)>,
    pub menu_open: bool,
    /// Height (css px) of the open phone bottom sheet.
    pub sheet: Option<f32>,
    /// Device pixel ratio (icon density).
    pub dpr: f32,
    /// `prefers-reduced-motion` (the board's source, `Platform`): the END TURN pulse
    /// is a static outline.
    pub reduced_motion: bool,
    /// Safe-area insets in css px, top, right, bottom, left (`Platform.safe_area`):
    /// the HUD's screen margins clear them.
    pub safe_area: [f32; 4],
    /// The screen on show (`screens::sync_screen` fills this and the fields below).
    pub screen: Screen,
    /// The campaign level of the current game, and the one after it (win NEXT).
    pub level: u32,
    pub next_level: Option<u32>,
    /// The saved game, if any (title CONTINUE line, abandon panel body).
    pub save: Option<SaveInfo>,
    /// Every campaign level, built on entering the level select.
    pub levels: Vec<LevelCell>,
    /// Each tier's Java index range (the level select's tier headers).
    pub tier_ranges: Vec<TierRange>,
    /// Completed campaign levels and all of them (level select counter).
    pub completed: u32,
    pub total: u32,
    /// The level tapped while another level's save exists (abandon panel).
    pub confirm_abandon: Option<u32>,
}

impl Default for HudSnapshot {
    fn default() -> Self {
        Self {
            human: 0,
            current_turn: 0,
            round: 0,
            status: None,
            human_turn: false,
            any_unit_ready: false,
            pulse_phase: 0.0,
            can_undo: false,
            province: None,
            tray: TrayItem::ALL.map(|item| TrayState {
                item,
                cost: None,
                affordable: false,
                targets: 0,
            }),
            units: std::array::from_fn(|i| UnitOption {
                cost: antiyoy_core::rules::unit_price(i as u8 + 1),
                upkeep: unit_tax(i as u8 + 1),
                affordable: false,
                targets: 0,
            }),
            strength: 1,
            placing: None,
            hint: "",
            hex_info: None,
            menu_open: false,
            sheet: None,
            dpr: 1.0,
            reduced_motion: false,
            safe_area: [0.0; 4],
            screen: Screen::default(),
            level: LEVEL,
            next_level: None,
            save: None,
            levels: Vec::new(),
            tier_ranges: Vec::new(),
            completed: 0,
            total: 0,
            confirm_abandon: None,
        }
    }
}

impl HudSnapshot {
    /// END TURN pulses when it is the human's turn and none of their units can act.
    /// The redraw policy keeps frames coming for it, as for the ready-unit rings.
    pub fn end_turn_pulses(&self) -> bool {
        self.human_turn && !self.any_unit_ready
    }
}

/// An active placement: what is being placed and the hexes it can go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Placing {
    pub item: TrayItem,
    pub strength: u8,
    pub targets: Vec<Target>,
}

#[derive(Resource, Debug)]
pub struct Selection {
    pub unit: Option<Coord>,
    pub moves: Vec<(Coord, MoveKind)>,
    /// `Time::elapsed_secs` when selected (for the lift).
    pub since: f32,
    /// A hex of the selected province (always the human's).
    pub province: Option<Coord>,
    pub placing: Option<Placing>,
    /// Hex under the desktop pointer.
    pub hover: Option<Coord>,
    /// Hex held by a long-press, until release.
    pub info: Option<Coord>,
    /// The unit strength last picked (1–4).
    pub strength: u8,
    /// Height (css px) of the open phone bottom sheet.
    pub sheet: Option<f32>,
    pub menu_open: bool,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            unit: None,
            moves: Vec::new(),
            since: 0.0,
            province: None,
            placing: None,
            hover: None,
            info: None,
            strength: 1,
            sheet: None,
            menu_open: false,
        }
    }
}

impl Selection {
    /// Drop the unit, the province and any placement (keeps strength, pointer, sheet
    /// and menu state).
    pub fn clear(&mut self) {
        self.unit = None;
        self.moves.clear();
        self.province = None;
        self.placing = None;
    }

    pub fn clear_unit(&mut self) {
        self.unit = None;
        self.moves.clear();
    }
}

/// Autosave bookkeeping. `enabled` is off in dev sessions (`main`'s dev variables,
/// `ANTIYOY_SHOWCASE`, `ANTIYOY_STATUS`): they never write or remove a save.
#[derive(Resource)]
pub struct SaveSync {
    pub enabled: bool,
    /// `GameRes::version` at the last write (or at launch).
    pub saved: u64,
    /// One-off message for the first frame (the logger is not up before the app runs).
    pub note: Option<&'static str>,
    /// What the stored save holds (`None`: no save), kept in step with every write and
    /// removal; the title's CONTINUE and the level select read it.
    pub info: Option<SaveInfo>,
    /// The campaign progress as stored (`antiyoy.progress`, loaded at launch even in a
    /// dev session; only an enabled sync writes it).
    pub progress: Progress,
}

/// Logs who the rivals are and how they move (`ai: …`, first frame).
pub fn log_ai(game: Res<GameRes>, platform: Res<Platform>) {
    info!(
        "ai: rivals play {:?} ({}), {}",
        game.difficulty,
        if game.ai_override.is_some() {
            "override"
        } else {
            "level"
        },
        if platform.ai_instant {
            "instant".to_string()
        } else {
            format!("{AI_STEP} s per command")
        }
    );
}

pub fn log_save_note(sync: Res<SaveSync>) {
    if let Some(note) = sync.note {
        if note.contains("ignoring") {
            warn!("{note}");
        } else {
            info!("{note}");
        }
    }
}

/// Write the save when the game changed since the last write; `restarted` removes it
/// instead (a fresh level has nothing worth resuming until the first command). A
/// finished game removes it too, so CONTINUE never reopens a won or lost game, and a
/// win first marks the level complete in the stored progress (docs/decisions.md I12).
/// Runs before the snapshot, so both are written before the game-over overlay shows.
pub fn autosave(storage: &dyn Storage, g: &GameRes, sync: &mut SaveSync, restarted: bool) {
    if !sync.enabled {
        return;
    }
    let status = g.state.game.status;
    if status == GameStatus::Won && !sync.progress.completed.contains(&g.level) {
        mark_complete(&mut sync.progress, g.level);
        save_progress(storage, &sync.progress);
        info!("progress: level {} complete", g.level);
    }
    if restarted || status != GameStatus::Playing {
        storage.remove(SAVE_KEY);
        sync.saved = g.version;
        sync.info = None;
    } else if g.version != sync.saved {
        if let Some(json) = encode(&g.save()) {
            storage.store(SAVE_KEY, &json);
            sync.info = Some(SaveInfo::new(g.level, g.state.game.round));
        }
        sync.saved = g.version;
    }
}

pub fn apply_ui_commands(
    mut msgs: MessageReader<UiCommand>,
    mut game: ResMut<GameRes>,
    mut selection: ResMut<Selection>,
    storage: Res<GameStorage>,
    mut sync: ResMut<SaveSync>,
    time: Res<Time>,
) {
    let now = time.elapsed_secs();
    for &msg in msgs.read() {
        info!("ui: {msg:?}");
        // Screen commands are `screens::apply_screen_commands`'.
        if !msg.is_screen() {
            handle_and_save(&mut game, &mut selection, msg, now, &*storage.0, &mut sync);
        }
    }
}

/// `handle_ui`, then the save: a `Restart` removes it, anything that changed the game
/// writes it (END TURN included). Rival turns are saved by `step_rivals` when the
/// human's turn starts, not per step.
pub fn handle_and_save(
    g: &mut GameRes,
    sel: &mut Selection,
    msg: UiCommand,
    now: f32,
    storage: &dyn Storage,
    sync: &mut SaveSync,
) {
    handle_ui(g, sel, msg, now);
    autosave(storage, g, sync, matches!(msg, UiCommand::Restart));
}

/// One `UiCommand` against the game and the selection; the rivals then play in
/// `step_rivals`. Plain function so the seam is unit-tested. Once the game is won or
/// lost only `Restart` and the commands that close things (`Cancel`, `Menu`, `Sheet`)
/// get through: no key or stray button can play on, undo out of the result or start a
/// placement under the game-over overlay (docs/decisions.md I9). The same four are
/// refused while the rivals move (A9).
pub fn handle_ui(g: &mut GameRes, sel: &mut Selection, msg: UiCommand, now: f32) {
    let plays = matches!(
        msg,
        UiCommand::Command(_) | UiCommand::Undo | UiCommand::Tray(_) | UiCommand::Strength(_)
    );
    if plays && g.state.game.status != GameStatus::Playing {
        warn!("{msg:?} ignored: the game is over");
    } else if plays && g.rivals_moving() {
        // E would end the rival's turn; Z and the tray have no human turn to act on.
        warn!("{msg:?} ignored: the rivals are moving");
    } else {
        handle(g, sel, msg, now);
    }
    close_stale_sheet(g, sel);
}

/// The phone bottom sheet must not outlive what it was opened for: it closes once no
/// province is selected, it is not the human's turn, or the game is not running
/// (docs/decisions.md I9). Runs after every `UiCommand` and every board tap.
pub fn close_stale_sheet(g: &GameRes, sel: &mut Selection) {
    if sel.sheet.is_some() && (sel.province.is_none() || !g.is_human_turn()) {
        sel.sheet = None;
    }
}

fn handle(g: &mut GameRes, sel: &mut Selection, msg: UiCommand, now: f32) {
    let result = match msg {
        UiCommand::Undo => {
            if g.undo.undo(&mut g.state) {
                Ok(())
            } else {
                Err("nothing to undo".to_string())
            }
        }
        UiCommand::Command(cmd) => g
            .undo
            .apply(&mut g.state, cmd)
            .map(|events| turn_events(g, sel, &events, now))
            .map_err(|e| e.to_string()),
        UiCommand::Restart => {
            restart_with(g, sel, g.level);
            return;
        }
        UiCommand::Tray(item) => {
            start_placing(g, sel, item);
            return;
        }
        UiCommand::Strength(s) => {
            sel.strength = s.clamp(1, MAX_STRENGTH);
            if let Some(p) = &sel.placing
                && p.item == TrayItem::Unit
            {
                start_placing(g, sel, TrayItem::Unit);
            }
            return;
        }
        UiCommand::Cancel => {
            if sel.placing.is_some() || sel.sheet.is_some() {
                sel.placing = None;
                sel.sheet = None;
            } else {
                sel.clear();
            }
            return;
        }
        UiCommand::Menu(open) => {
            sel.menu_open = open;
            return;
        }
        UiCommand::Sheet(h) => {
            sel.sheet = h;
            return;
        }
        // `screens::screen_command` handles these.
        UiCommand::StartLevel(_)
        | UiCommand::Continue
        | UiCommand::ShowLevels
        | UiCommand::ShowTitle
        | UiCommand::QuitToLevels
        | UiCommand::NextLevel
        | UiCommand::Abandon(_)
        | UiCommand::KeepPlaying => return,
    };
    match result {
        Ok(()) => {
            g.version += 1;
            revalidate(g, sel, now);
        }
        Err(e) => warn!("{msg:?} rejected: {e}"),
    }
}

/// Replace the game with a fresh one of `level` (same AI override) and clear the
/// selection. The version moves on, so every view rebuilds.
pub fn restart_with(g: &mut GameRes, sel: &mut Selection, level: u32) {
    let version = g.version + 1;
    *g = GameRes::start_level(level).with_ai(g.ai_override);
    // Views rebuild on a version change, so never reuse an old one.
    g.version = version;
    *sel = Selection::default();
}

/// Seconds between two paced rival commands (docs/decisions.md A9).
pub const AI_STEP: f32 = 0.12;
/// After this many commands in one rival turn, the rest of that turn plays at once.
pub const AI_PACED_COMMANDS: u32 = 20;

/// Hard stop for one rival turn: the AI caps its plan at 400 commands plus END TURN.
const AI_GUARD: u32 = 500;

/// One frame of rival play; true when it applied anything. Plain function so the
/// pacing is unit-tested (docs/decisions.md A9). `instant` plays every rival turn out
/// now. Otherwise one command each time the step clock falls `AI_STEP` behind `now`,
/// except that a rival with `AI_PACED_COMMANDS` commands behind it this turn plays the
/// rest of that turn at once. The clock starts at END TURN and advances by exactly
/// `AI_STEP` per command (so frames do not stretch the cadence), but never lags more
/// than one step behind `now`: after a stall at most one extra command follows.
pub fn step_rival(g: &mut GameRes, sel: &mut Selection, now: f32, instant: bool) -> bool {
    let mut stepped = false;
    // Bounded: every rival turn ends by `AI_GUARD` commands.
    for _ in 0..AI_GUARD * (g.state.game.fractions_quantity as u32 + 1) {
        if !g.rivals_moving() {
            break;
        }
        if instant || g.rival_commands >= AI_PACED_COMMANDS {
            rival_command(g, sel, now);
            // The next rival's first command comes one step after this burst.
            g.rival_clock = now;
            stepped = true;
            continue;
        }
        if now - g.rival_clock >= AI_STEP {
            rival_command(g, sel, now);
            g.rival_clock = (g.rival_clock + AI_STEP).max(now - AI_STEP);
            stepped = true;
        }
        break;
    }
    stepped
}

/// The current rival's next command (END TURN when it is refused or the guard is hit).
fn rival_command(g: &mut GameRes, sel: &mut Selection, now: f32) {
    let turn = g.state.game.current_turn;
    let cmd = match g.ais.get_mut(turn as usize) {
        Some(ai) if g.rival_commands < AI_GUARD => ai.next_command(&g.state),
        _ => Command::EndTurn,
    };
    g.rival_commands += 1;
    let events = match antiyoy_core::apply(&mut g.state, cmd) {
        Ok(events) => events,
        Err(e) => {
            warn!("ai: fraction {turn} {cmd:?} refused ({e}); ending its turn");
            antiyoy_core::apply(&mut g.state, Command::EndTurn).unwrap_or_default()
        }
    };
    g.version += 1;
    turn_events(g, sel, &events, now);
}

/// Turn bookkeeping after any applied command: the human's END TURN starts the step
/// clock; a rival's turn start resets its command count; the human's turn start drops
/// the unit, province, placement and sheet (docs/decisions.md I4: Java
/// `turnStartActions()` → `deselectAll()`), keeping the picked strength, the hover,
/// the long-press info and the menu.
fn turn_events(g: &mut GameRes, sel: &mut Selection, events: &[Event], now: f32) {
    for e in events {
        match *e {
            Event::TurnEnded { fraction } if fraction == g.human => {
                g.rivals_since = now;
                g.rival_clock = now;
            }
            Event::TurnEnded { fraction } => {
                info!(
                    "ai: fraction {fraction} played {} commands",
                    g.rival_commands
                )
            }
            Event::TurnStarted { fraction, .. } => {
                g.rival_commands = 0;
                if fraction == g.human {
                    info!("ai: rivals moved for {:.2} s", now - g.rivals_since);
                    sel.clear();
                    sel.sheet = None;
                    g.version += 1;
                }
            }
            _ => {}
        }
    }
}

/// Plays the rivals (`step_rival`) while it is their turn, keeps frames coming in
/// between steps, and saves once the human's turn starts or the game ends (not per
/// step).
pub fn step_rivals(
    mut game: ResMut<GameRes>,
    mut selection: ResMut<Selection>,
    platform: Res<Platform>,
    storage: Res<GameStorage>,
    mut sync: ResMut<SaveSync>,
    time: Res<Time>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    if !game.rivals_moving() {
        return;
    }
    // Render on demand would otherwise sleep until the next input.
    redraw.write(RequestRedraw);
    // Only a real step marks the game and the selection changed (views rebuild).
    if step_and_save(
        game.bypass_change_detection(),
        selection.bypass_change_detection(),
        time.elapsed_secs(),
        platform.ai_instant,
        &*storage.0,
        &mut sync,
    ) {
        game.set_changed();
        selection.set_changed();
    }
}

/// `step_rival`, then the save once the rivals are done (the human's turn started or
/// the game ended); never per paced step. Any `UiCommand` handled during the rivals'
/// turn (a refused E press, Cancel, Menu) still saves mid-turn through the handler,
/// because the paced steps moved `version` past `sync.saved`; that is harmless, since
/// resuming re-plans the rival turn deterministically from the saved state.
pub fn step_and_save(
    g: &mut GameRes,
    sel: &mut Selection,
    now: f32,
    instant: bool,
    storage: &dyn Storage,
    sync: &mut SaveSync,
) -> bool {
    let stepped = step_rival(g, sel, now, instant);
    if stepped && !g.rivals_moving() {
        autosave(storage, g, sync, false);
    }
    stepped
}

/// Enter placement of `item` for the selected province (with no lit hexes when it
/// cannot afford any; the hint says so). Ignored without a province or off-turn.
fn start_placing(g: &GameRes, sel: &mut Selection, item: TrayItem) {
    let Some(province) = sel.province.filter(|_| g.is_human_turn()) else {
        debug!("{item:?}: no province selected");
        return;
    };
    let strength = sel.strength;
    sel.placing = Some(Placing {
        item,
        strength,
        targets: tray_targets(&g.state, province, item, strength),
    });
}

/// After the state changed: placement ends; the unit stays selected (moves
/// recomputed) while it is still an own ready unit; the province stays while its hex
/// is still the human's.
fn revalidate(g: &GameRes, sel: &mut Selection, now: f32) {
    sel.placing = None;
    let state = &g.state;
    let own = |c: Coord| {
        g.is_human_turn()
            && state.field.land(c).is_some_and(|h| h.fraction == g.human)
            && state.province_at(c).is_some()
    };
    if let Some(u) = sel.unit {
        if own(u) && state.field.hex(u).unit.is_some_and(|u| u.ready) {
            sel.moves = legal_moves(state, u);
        } else {
            sel.clear_unit();
            sel.since = now;
        }
    }
    if sel.province.is_some_and(|p| !own(p)) {
        sel.province = None;
    }
}

/// Fills everything in the snapshot except `pulse_phase` (the animation clock).
pub fn fill_snapshot(hud: &mut HudSnapshot, game: &GameRes, sel: &Selection, platform: &Platform) {
    let state = &game.state;
    hud.human = game.human;
    hud.current_turn = state.game.current_turn;
    hud.round = state.game.round;
    hud.status = Some(state.game.status);
    hud.human_turn = game.is_human_turn();
    hud.any_unit_ready = hud.human_turn && state.ready_units(game.human).next().is_some();
    hud.can_undo = game.undo.can_undo();
    let province = sel.province.and_then(|c| state.province_at(c));
    hud.province = province.map(|p| ProvinceInfo {
        money: p.money,
        profit: antiyoy_core::economy::province_profit(&state.field, p),
    });
    // Off the map: no province, so only province-independent prices show.
    let at = sel.province.unwrap_or(Coord::new(-1, -1));
    let money = province.map(|p| p.money);
    hud.tray = TrayItem::ALL.map(|item| {
        let cost = tray_cost(state, at, item, sel.strength);
        let targets = match (&sel.placing, province) {
            (Some(p), _) if p.item == item => p.targets.len(),
            (_, Some(_)) if hud.human_turn => tray_targets(state, at, item, sel.strength).len(),
            _ => 0,
        };
        TrayState {
            item,
            cost,
            affordable: hud.human_turn && matches!((cost, money), (Some(c), Some(m)) if m >= c),
            targets,
        }
    });
    hud.units = std::array::from_fn(|i| {
        let strength = i as u8 + 1;
        let cost = antiyoy_core::rules::unit_price(strength);
        UnitOption {
            cost,
            upkeep: unit_tax(strength),
            affordable: hud.human_turn && money.is_some_and(|m| m >= cost),
            targets: if province.is_some() && hud.human_turn {
                tray_targets(state, at, TrayItem::Unit, strength).len()
            } else {
                0
            },
        }
    });
    hud.strength = sel.strength;
    hud.placing = sel.placing.as_ref().map(|p| p.item);
    hud.hint = hint_text(
        hud.human_turn,
        sel.province.is_some(),
        sel.unit.is_some(),
        hud.placing,
        sel.placing.as_ref().map_or(0, |p| p.targets.len()),
    );
    if let Some(why) = idle_tray_hint(hud, sel.unit.is_some()) {
        hud.hint = why;
    }
    hud.hex_info = sel
        .info
        .or(sel.hover)
        .and_then(|c| hex_info(state, c).map(|i| (c, i)));
    hud.menu_open = sel.menu_open;
    hud.sheet = sel.sheet;
    hud.dpr = platform.dpr;
    hud.reduced_motion = platform.reduced_motion;
    hud.safe_area = platform.safe_area;
}

/// With a province selected on the human's turn, nothing placing and no unit selected,
/// the tray hint ("Pick from the tray…") is wrong when every item and strength has no
/// target: say why instead (docs/decisions.md H8).
fn idle_tray_hint(hud: &HudSnapshot, unit: bool) -> Option<&'static str> {
    let stuck = hud.human_turn
        && hud.province.is_some()
        && hud.placing.is_none()
        && !unit
        && hud.tray.iter().all(|t| t.targets == 0)
        && hud.units.iter().all(|u| u.targets == 0);
    let broke = hud.tray.iter().all(|t| !t.affordable) && hud.units.iter().all(|u| !u.affordable);
    stuck.then_some(if broke {
        "Not enough funds to buy anything"
    } else {
        "No free hex for anything"
    })
}

/// Rebuilds the HUD snapshot when the game or the selection changed.
pub fn sync_hud(
    game: Res<GameRes>,
    selection: Res<Selection>,
    platform: Res<Platform>,
    mut hud: ResMut<HudSnapshot>,
    mut done: Local<bool>,
) {
    if *done && !game.is_changed() && !selection.is_changed() && !platform.is_changed() {
        return;
    }
    *done = true;
    fill_snapshot(&mut hud, &game, &selection, &platform);
}

// ------------------------------------------------------------------- unit state

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitVis {
    Ready,
    Selected,
    Spent,
    Rival,
}

/// The unit-state rules from asset-spec.md sheet 13.
pub fn unit_vis(game: &GameRes, sel: &Selection, at: Coord, fraction: u8, ready: bool) -> UnitVis {
    if !game.is_human_turn() || fraction != game.human {
        UnitVis::Rival
    } else if sel.unit == Some(at) {
        UnitVis::Selected
    } else if ready {
        UnitVis::Ready
    } else {
        UnitVis::Spent
    }
}

fn unit_part_variant(vis: UnitVis, reduced_motion: bool) -> impl Fn(MatKey) -> Option<Variant> {
    move |k| match (vis, k) {
        (UnitVis::Spent, MatKey::BaseDisc) => None,
        (UnitVis::Spent, MatKey::Cap | MatKey::Edge) => Some(Variant::Spent),
        (UnitVis::Ready, MatKey::Cap) if !reduced_motion => Some(Variant::Breathing),
        _ => Some(Variant::Normal),
    }
}

// ------------------------------------------------------------------- views

#[derive(Component)]
pub struct TileView {
    pub coord: Coord,
    look: (u8, Variant),
}

#[derive(Component)]
pub struct UnitView {
    pub vis: UnitVis,
}

#[derive(Component)]
pub struct ReadyRing;

#[cfg(test)]
impl TileView {
    pub fn test(coord: Coord) -> Self {
        Self {
            coord,
            look: (0, Variant::Normal),
        }
    }
}

#[derive(Component)]
pub struct TentView;

#[derive(Component)]
pub struct Overlay;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PieceSig {
    object: Object,
    fraction: u8,
    unit: Option<(u8, UnitVis)>,
}

#[derive(Resource, Default)]
pub struct BoardIndex {
    pieces: HashMap<Coord, (PieceSig, Entity)>,
    seen: (u64, u64, Option<Coord>, bool),
    /// The placement targets last drawn (`None`: not placing).
    seen_placing: Option<Vec<Target>>,
    tiles_spawned: bool,
    /// The level whose tiles are spawned: a new game of another level (NEXT, while the
    /// game shows) respawns them before anything syncs against the new field.
    level: Option<u32>,
}

/// `OnExit(Screen::Playing)`: despawns the board (tiles, pieces, Light Tents, selection
/// overlays) and forgets it, so `sync_board` spawns the next game's from scratch. The
/// floor quad stays: it is the backdrop of every screen.
#[allow(clippy::type_complexity)]
pub fn despawn_board(
    mut commands: Commands,
    mut index: ResMut<BoardIndex>,
    views: Query<Entity, Or<(With<TileView>, With<TentView>, With<Overlay>)>>,
) {
    for e in &views {
        commands.entity(e).despawn();
    }
    for (_, (_, e)) in index.pieces.drain() {
        commands.entity(e).despawn();
    }
    *index = BoardIndex::default();
}

#[cfg(test)]
impl BoardIndex {
    /// Tracks `e` as the piece standing on `c` (a test stand-in for `sync_board`).
    pub fn track_test_piece(&mut self, c: Coord, e: Entity) {
        let sig = PieceSig {
            object: Object::None,
            fraction: 0,
            unit: None,
        };
        self.pieces.insert(c, (sig, e));
    }
}

pub fn world(c: Coord) -> Vec3 {
    let (x, n) = c.world_position();
    p(x, n, 0.0)
}

#[allow(clippy::too_many_arguments)]
pub fn sync_board(
    mut commands: Commands,
    game: Res<GameRes>,
    selection: Res<Selection>,
    lib: Res<ModelLibrary>,
    platform: Res<Platform>,
    mut mats: ResMut<MaterialLibrary>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    mut index: ResMut<BoardIndex>,
    mut tiles: Query<(Entity, &mut TileView, &Children)>,
    mut parts: Query<(&Part, &mut MeshMaterial3d<StandardMaterial>)>,
    tents: Query<Entity, With<TentView>>,
    overlays: Query<Entity, With<Overlay>>,
) {
    let key = (
        game.version,
        lib.version,
        selection.unit,
        platform.reduced_motion,
    );
    let placing = selection.placing.as_ref().map(|p| p.targets.as_slice());
    let new_board = index.level != Some(game.level);
    if index.seen == key
        && index.seen_placing.as_deref() == placing
        && index.tiles_spawned
        && !new_board
    {
        return;
    }
    let lib_changed = index.seen.1 != lib.version;
    index.seen = key;
    index.seen_placing = placing.map(<[Target]>::to_vec);
    let state = &game.state;
    let mats = &mut *mats;
    let assets = &mut *assets;

    // Tiles: spawned once, re-materialed when ownership or highlight changes. While
    // placing, the placement's own-hex targets light up instead of the unit's moves.
    let in_range = |c: Coord| match placing {
        Some(targets) => targets.iter().any(|t| t.at == c && !t.attack),
        None => selection
            .moves
            .iter()
            .any(|&(t, k)| t == c && k != MoveKind::Attack),
    };
    let look_of = |c: Coord, fraction: u8| {
        let v = if selection.unit == Some(c) {
            Variant::Selected
        } else if in_range(c) {
            Variant::Range
        } else {
            Variant::Normal
        };
        (fraction, v)
    };
    if !index.tiles_spawned || lib_changed || new_board {
        for (e, _, _) in &tiles {
            commands.entity(e).despawn();
        }
        for hex in state.field.active_hexes() {
            let look = look_of(hex.coord, hex.fraction);
            let e = spawn_model(
                &mut commands,
                &lib,
                mats,
                assets,
                "tile_hex",
                Some(look.0),
                Transform::from_translation(world(hex.coord)),
                tile_variant(look.1),
            );
            commands.entity(e).insert(TileView {
                coord: hex.coord,
                look,
            });
        }
        index.tiles_spawned = true;
        index.level = Some(game.level);
    } else {
        for (_, mut tile, children) in &mut tiles {
            // A tile of another field (a path that skipped the respawn) waits a frame
            // rather than panicking off the board.
            let Some(hex) = state.field.get(tile.coord) else {
                continue;
            };
            let look = look_of(tile.coord, hex.fraction);
            if tile.look == look {
                continue;
            }
            tile.look = look;
            for child in children.iter() {
                if let Ok((part, mut mat)) = parts.get_mut(child) {
                    let v = tile_variant(look.1)(part.0).unwrap_or(Variant::Normal);
                    mat.0 = mats.get(assets, part.0, Some(look.0), v);
                }
            }
        }
    }

    // Pieces: respawned per hex when what stands there (or its unit state) changes.
    let mut alive = Vec::new();
    for hex in state.field.active_hexes() {
        let unit = hex.unit.map(|u| {
            (
                u.strength,
                unit_vis(&game, &selection, hex.coord, hex.fraction, u.ready),
            )
        });
        let sig = PieceSig {
            object: hex.object,
            fraction: hex.fraction,
            unit,
        };
        if hex.object == Object::None && unit.is_none() {
            continue;
        }
        alive.push(hex.coord);
        if let Some((old, e)) = index.pieces.get(&hex.coord) {
            if *old == sig && !lib_changed {
                continue;
            }
            commands.entity(*e).despawn();
        }
        let root = commands
            .spawn((
                Transform::from_translation(world(hex.coord)),
                Visibility::default(),
            ))
            .id();
        let building = match hex.object {
            Object::Town => Some("bld_town"),
            Object::Farm => Some("bld_farm"),
            Object::Tower => Some("bld_tower"),
            Object::StrongTower => Some("bld_fortress"),
            Object::Pine => Some("nat_pine"),
            Object::Palm => Some("nat_palm"),
            Object::Grave => Some("nat_grave"),
            Object::None => None,
        };
        if let Some(name) = building {
            let tint = hex.object.is_building().then_some(hex.fraction);
            let b = spawn_model(
                &mut commands,
                &lib,
                mats,
                assets,
                name,
                tint,
                Transform::IDENTITY,
                |_| Some(Variant::Normal),
            );
            commands.entity(root).add_child(b);
        }
        if let Some((strength, vis)) = unit {
            let name = UNITS[strength as usize - 1].name;
            let tint = Some(hex.fraction);
            let u = spawn_model(
                &mut commands,
                &lib,
                mats,
                assets,
                name,
                tint,
                Transform::IDENTITY,
                unit_part_variant(vis, platform.reduced_motion),
            );
            commands.entity(u).insert(UnitView { vis });
            commands.entity(root).add_child(u);
            if vis == UnitVis::Ready {
                let (ring, v, scale) = if platform.reduced_motion {
                    ("fx_ready_ring_static", Variant::Static, 1.0)
                } else {
                    ("fx_ready_ring", Variant::Normal, READY_RING_R0)
                };
                let r = spawn_model(
                    &mut commands,
                    &lib,
                    mats,
                    assets,
                    ring,
                    tint,
                    Transform::from_scale(Vec3::new(scale, 1.0, scale)),
                    |_| Some(v),
                );
                if !platform.reduced_motion {
                    commands.entity(r).insert(ReadyRing);
                }
                commands.entity(root).add_child(r);
            }
        }
        index.pieces.insert(hex.coord, (sig, root));
    }
    let gone: Vec<Coord> = index
        .pieces
        .keys()
        .copied()
        .filter(|c| !alive.contains(c))
        .collect();
    for c in gone {
        if let Some((_, e)) = index.pieces.remove(&c) {
            commands.entity(e).despawn();
        }
    }

    // Light Tents: rebuilt whenever anything changes (cheap; recomputes face states).
    for e in &tents {
        commands.entity(e).despawn();
    }
    for hex in state.field.active_hexes().filter(|h| h.contains_tower()) {
        spawn_tent(
            &mut commands,
            &lib,
            mats,
            assets,
            state,
            hex.coord,
            hex.object == Object::StrongTower,
        );
    }

    // Selection overlays: dashed ring on the selected tile, dashed inset on attack
    // targets (the unit's, or the placement's purchase-attacks while placing).
    for e in &overlays {
        commands.entity(e).despawn();
    }
    let mut overlay = |name: &str, at: Coord| {
        let e = spawn_model(
            &mut commands,
            &lib,
            mats,
            assets,
            name,
            None,
            Transform::from_translation(world(at)),
            |_| Some(Variant::Normal),
        );
        commands.entity(e).insert(Overlay);
    };
    if let Some(sel) = selection.unit {
        overlay("fx_select_ring", sel);
    }
    match placing {
        Some(targets) => {
            for t in targets.iter().filter(|t| t.attack) {
                overlay("fx_attack_hex", t.at);
            }
        }
        None => {
            for &(c, k) in &selection.moves {
                if k == MoveKind::Attack {
                    overlay("fx_attack_hex", c);
                }
            }
        }
    }
}

fn tile_variant(v: Variant) -> impl Fn(MatKey) -> Option<Variant> {
    move |k| match k {
        MatKey::TileTop => Some(v),
        MatKey::TileRim if v == Variant::Selected => Some(Variant::Selected),
        _ => Some(Variant::Normal),
    }
}

fn spawn_tent(
    commands: &mut Commands,
    lib: &ModelLibrary,
    mats: &mut MaterialLibrary,
    assets: &mut Assets<StandardMaterial>,
    state: &State,
    at: Coord,
    fort: bool,
) {
    let owner = state.field.hex(at).fraction;
    let apex_h = if fort { FORT_APEX } else { TOWER_APEX };
    let base = world(at);
    let apex = base + Vec3::Y * apex_h;
    let root = commands
        .spawn((Transform::IDENTITY, Visibility::default(), TentView))
        .id();
    let mut add = |commands: &mut Commands, name: &str, tint: Option<u8>, t: Transform| {
        let e = spawn_model(commands, lib, mats, assets, name, tint, t, |_| {
            Some(Variant::Normal)
        });
        commands.entity(root).add_child(e);
    };
    let states = face_states(&state.field, at);
    for (i, s) in states.iter().enumerate() {
        let rot = Quat::from_rotation_y((face_angle(i) - 90.0).to_radians());
        let base_t = Transform::from_translation(base + polar(TENT_APOTHEM, face_angle(i), 0.012))
            .with_rotation(rot);
        match *s {
            FaceState::Active => {
                add(
                    commands,
                    if fort { "tent_face_fort" } else { "tent_face" },
                    Some(owner),
                    Transform::from_translation(apex).with_rotation(rot),
                );
                add(commands, "tent_base", Some(owner), base_t);
            }
            FaceState::Offline { fraction } => {
                add(
                    commands,
                    if fort {
                        "tent_offline_fort"
                    } else {
                        "tent_offline"
                    },
                    None,
                    Transform::from_translation(apex).with_rotation(rot),
                );
                add(commands, "tent_base_dashed", Some(fraction), base_t);
            }
            FaceState::None => {}
        }
    }
    // Ribs along the tent edges where at least one adjacent face is lit.
    for k in 0..6 {
        if faces_at_corner(k)
            .iter()
            .any(|&i| states[i] == FaceState::Active)
        {
            let corner = base + polar(TENT_CORNER, 60.0 * k as f32, 0.0);
            let d = corner - apex;
            let t = Transform::from_translation(apex)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize()))
                .with_scale(Vec3::new(1.0, d.length(), 1.0));
            add(commands, "tent_edge", Some(owner), t);
        }
    }
    add(
        commands,
        if fort {
            "tent_crystal_fort"
        } else {
            "tent_crystal"
        },
        Some(owner),
        Transform::from_translation(apex),
    );
}

// ------------------------------------------------------------------- animation

/// Pulse: ring radius 0.34 → 0.60 and alpha 0.8 → 0 over 1.6 s; caps breathe
/// 5.0 ↔ 3.0 on the same clock. Selected units lift 0.10 over 120 ms (ease-out).
#[allow(clippy::too_many_arguments)]
pub fn animate_units(
    time: Res<Time>,
    selection: Res<Selection>,
    platform: Res<Platform>,
    mats: Res<MaterialLibrary>,
    mut assets: ResMut<Assets<StandardMaterial>>,
    mut rings: Query<&mut Transform, (With<ReadyRing>, Without<UnitView>)>,
    mut units: Query<(&UnitView, &mut Transform), Without<ReadyRing>>,
    mut hud: ResMut<HudSnapshot>,
) {
    let t = time.elapsed_secs();
    let phase = (t / PULSE_PERIOD).fract();
    hud.pulse_phase = phase;
    if !platform.reduced_motion {
        let radius = READY_RING_R0 + (READY_RING_R1 - READY_RING_R0) * phase;
        for mut tf in &mut rings {
            tf.scale = Vec3::new(radius, 1.0, radius);
        }
        let alpha = 0.8 * (1.0 - phase);
        for (_, h) in mats.instances(MatKey::ReadyRing, Variant::Normal) {
            if let Some(mut m) = assets.get_mut(h) {
                m.base_color.set_alpha(alpha);
            }
        }
        let breath = 4.0 + (TAU * phase).cos();
        for (tint, h) in mats.instances(MatKey::Cap, Variant::Breathing) {
            if let (Some(mut m), Some(f)) = (assets.get_mut(h), tint) {
                m.emissive = emission(fraction_color(f), breath);
            }
        }
    }
    let lift = LIFT * ease_out(((t - selection.since) / LIFT_TIME).clamp(0.0, 1.0));
    for (view, mut tf) in &mut units {
        let y = if view.vis == UnitVis::Selected {
            lift
        } else {
            0.0
        };
        if tf.translation.y != y {
            tf.translation.y = y;
        }
    }
}

fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

/// How long the app keeps drawing at the pulse rate after the last asset load settles: a
/// loaded model is swapped in by `load_gltf_models`, and new meshes, glyphs and textures
/// reach the GPU over the next frames.
const LOAD_GRACE: f32 = 0.5;

/// The asset handles on screen or about to be: the HUD's fonts (`TextFont`) and icons
/// (`ImageNode`), and the `.glb` models still waiting to replace their placeholders.
/// Read generically, so the HUD needs no hook for it.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Loads<'w, 's> {
    server: Res<'w, AssetServer>,
    models: Res<'w, ModelLibrary>,
    images: Query<'w, 's, &'static ImageNode>,
    texts: Query<'w, 's, &'static TextFont>,
}

impl Loads<'_, '_> {
    /// Any of the handles still loading.
    fn pending(&self) -> bool {
        let settled =
            |id: bevy::asset::UntypedAssetId| load_settled(self.server.get_load_states(id));
        self.models
            .pending_handles()
            .any(|h| !settled(h.id().untyped()))
            || self.images.iter().any(|i| !settled(i.image.id().untyped()))
            || self.texts.iter().any(|t| match &t.font {
                bevy::text::FontSource::Handle(h) => !settled(h.id().untyped()),
                _ => false,
            })
    }
}

/// A load has settled once the asset and everything it depends on are loaded, or it
/// failed (a missing icon must not keep the app awake). `None` is an asset the server
/// does not track (added in code, or a built-in default): nothing to wait for.
pub fn load_settled(
    states: Option<(
        bevy::asset::LoadState,
        bevy::asset::DependencyLoadState,
        bevy::asset::RecursiveDependencyLoadState,
    )>,
) -> bool {
    match states {
        None => true,
        Some((load, _, rec)) => {
            load.is_failed() || rec.is_failed() || (load.is_loaded() && rec.is_loaded())
        }
    }
}

/// The winit update mode: reactive at the pulse rate while something animates (motion
/// allowed) or an asset is still loading; otherwise wait for input (low-power, 30 s).
/// Bevy sends no winit wake when a load finishes, so without the loading case a
/// reduced-motion session would sleep through its late fonts, icons and models until
/// the first input (docs/decisions.md V6).
pub fn redraw_mode(
    animating: bool,
    reduced_motion: bool,
    loading: bool,
    pulse_fps: f32,
) -> UpdateMode {
    if (animating && !reduced_motion) || loading {
        UpdateMode::reactive(Duration::from_secs_f32(1.0 / pulse_fps))
    } else {
        UpdateMode::reactive_low_power(Duration::from_secs(30))
    }
}

/// Render on demand: redraw at ~30 fps only while something animates (ready
/// pulses, the END TURN pulse, the selection lift) or assets are still loading;
/// otherwise wait for input.
#[allow(clippy::too_many_arguments)]
pub fn redraw_policy(
    time: Res<Time>,
    selection: Res<Selection>,
    platform: Res<Platform>,
    rings: Query<(), With<ReadyRing>>,
    hud: Res<HudSnapshot>,
    loads: Loads,
    mut last_pending: Local<Option<f32>>,
    mut winit: ResMut<WinitSettings>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let now = time.elapsed_secs();
    if loads.pending() {
        *last_pending = Some(now);
    }
    let loading = last_pending.is_some_and(|t| now - t < LOAD_GRACE);
    let animating = !rings.is_empty() || (hud.screen == Screen::Playing && hud.end_turn_pulses());
    let lifting = selection.unit.is_some() && now - selection.since < LIFT_TIME + 0.05;
    let mode = redraw_mode(
        animating,
        platform.reduced_motion,
        loading,
        platform.pulse_fps,
    );
    if winit.focused_mode != mode {
        winit.focused_mode = mode;
        winit.unfocused_mode = mode;
    }
    if lifting {
        redraw.write(RequestRedraw);
    }
}

/// Logs the window's physical/logical size and scale factor, and the board's render
/// target (DPR cap, present.rs), whenever they change.
pub fn log_window(
    window: Single<&Window, Changed<Window>>,
    target: Res<BoardTarget>,
    mut last: Local<(u32, u32, f32)>,
    mut last_target: Local<(UVec2, f32)>,
) {
    let r = &window.resolution;
    let key = (r.physical_width(), r.physical_height(), r.scale_factor());
    if *last != key {
        *last = key;
        info!(
            "window: physical {}x{}, logical {}x{}, scale factor {} (override {:?})",
            key.0,
            key.1,
            r.width(),
            r.height(),
            key.2,
            r.scale_factor_override()
        );
    }
    let t = (target.physical, target.scale);
    if *last_target != t {
        *last_target = t;
        info!(
            "target: {}x{} px, scale {}, logical {}x{}",
            t.0.x,
            t.0.y,
            t.1,
            t.0.x as f32 / t.1,
            t.0.y as f32 / t.1
        );
    }
}

/// Logs `first frame` on the second `Update` run (the first presented frame); the headless
/// check times it for time-to-first-frame.
pub fn log_first_frame(mut n: Local<u32>) {
    *n += 1;
    if *n == 2 {
        info!("first frame");
    }
}

/// Frames per second over 5 s windows, logged (the redraw cap is measured from this).
pub fn log_frame_rate(
    time: Res<Time<Real>>,
    mut acc: Local<(f32, u32)>,
    rings: Query<(), With<ReadyRing>>,
) {
    acc.0 += time.delta_secs();
    acc.1 += 1;
    if acc.0 >= 5.0 {
        info!(
            "frames: {:.1} fps over {:.1}s (pulsing: {})",
            acc.1 as f32 / acc.0,
            acc.0,
            !rings.is_empty()
        );
        *acc = (0.0, 0);
    }
}

/// Select the unit at `at` and its province (ends any placement).
pub fn select_unit(state: &State, sel: &mut Selection, at: Coord, now: f32) {
    sel.unit = Some(at);
    sel.moves = legal_moves(state, at);
    sel.since = now;
    sel.province = Some(at);
    sel.placing = None;
}

/// Select the province containing `at` (clears the unit and any placement).
pub fn select_province(sel: &mut Selection, at: Coord) {
    sel.clear();
    sel.province = Some(at);
}

/// The world-space bounds of the board's land (x, north).
pub fn board_bounds(state: &State) -> Rect {
    let mut r = Rect {
        min: Vec2::splat(f32::MAX),
        max: Vec2::splat(f32::MIN),
    };
    for h in state.field.active_hexes() {
        let (x, n) = h.coord.world_position();
        r = r.union_point(Vec2::new(x, n));
    }
    r
}

#[cfg(test)]
mod save_tests {
    use super::*;
    use crate::storage::{MemStorage, decode};
    use std::sync::atomic::Ordering;

    fn setup() -> (GameRes, Selection, SaveSync, MemStorage) {
        let g = GameRes::new(level_state(LEVEL), seed_for(LEVEL));
        let sync = SaveSync {
            enabled: true,
            saved: g.version,
            note: None,
            info: None,
            progress: Progress::default(),
        };
        (g, Selection::default(), sync, MemStorage::default())
    }

    /// Rewrites `crates/game/tests/fixtures/save-v2.json` (level 37 after two END TURNs,
    /// as `encode` writes it). Run deliberately, only alongside a `SAVE_VERSION` decision:
    /// `cargo test -p antiyoy-game write_save_fixture -- --ignored`.
    #[test]
    #[ignore]
    fn write_save_fixture() {
        let (mut g, mut sel, _, _) = setup();
        for _ in 0..2 {
            handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 0.0);
            step_rival(&mut g, &mut sel, 0.0, true);
        }
        let json = encode(&g.save()).unwrap();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/save-v2.json");
        std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
        std::fs::write(path, json + "\n").unwrap();
    }

    #[test]
    fn a_version_change_stores_exactly_once() {
        let (mut g, mut sel, mut sync, mem) = setup();
        // Nothing changed yet: no write.
        autosave(&mem, &g, &mut sync, false);
        assert_eq!(mem.stores.load(Ordering::Relaxed), 0);
        // Selection-only commands do not change the game.
        handle_and_save(&mut g, &mut sel, UiCommand::Cancel, 0.0, &mem, &mut sync);
        assert_eq!(mem.stores.load(Ordering::Relaxed), 0);
        // End turn changes it: one write (the rivals then play in `step_rivals`, which
        // writes again only when the human's turn comes back).
        handle_and_save(
            &mut g,
            &mut sel,
            UiCommand::Command(Command::EndTurn),
            0.0,
            &mem,
            &mut sync,
        );
        assert_eq!(mem.stores.load(Ordering::Relaxed), 1);
        assert_eq!(sync.saved, g.version);
        autosave(&mem, &g, &mut sync, false);
        assert_eq!(mem.stores.load(Ordering::Relaxed), 1);
        // The stored game resumes to the same state.
        let save = decode(&mem.load(SAVE_KEY).unwrap()).unwrap();
        let back = GameRes::resume(save, seed_for(LEVEL));
        assert_eq!(back.state, g.state);
        assert_eq!(back.level, LEVEL);
        assert!(!back.undo.can_undo());
    }

    /// Paced rival steps do not write; the human's turn coming back writes once.
    #[test]
    fn rival_turns_save_once_when_the_human_turn_starts() {
        let (mut g, mut sel, mut sync, mem) = setup();
        let end = UiCommand::Command(Command::EndTurn);
        handle_and_save(&mut g, &mut sel, end, 0.0, &mem, &mut sync);
        assert_eq!(mem.stores.load(Ordering::Relaxed), 1);
        let mut t = 0.0;
        while g.rivals_moving() {
            t += AI_STEP + 0.001;
            step_and_save(&mut g, &mut sel, t, false, &mem, &mut sync);
            if g.rivals_moving() {
                assert_eq!(mem.stores.load(Ordering::Relaxed), 1, "no write per step");
            }
            assert!(t < 600.0, "the rivals never finished");
        }
        assert_eq!(mem.stores.load(Ordering::Relaxed), 2);
        assert_eq!(sync.saved, g.version);
        let save = decode(&mem.load(SAVE_KEY).unwrap()).unwrap();
        assert_eq!(save.state, g.state);
    }

    #[test]
    fn restart_removes_the_save() {
        let (mut g, mut sel, mut sync, mem) = setup();
        handle_and_save(
            &mut g,
            &mut sel,
            UiCommand::Command(Command::EndTurn),
            0.0,
            &mem,
            &mut sync,
        );
        assert!(mem.load(SAVE_KEY).is_some());
        handle_and_save(&mut g, &mut sel, UiCommand::Restart, 0.0, &mem, &mut sync);
        assert!(mem.load(SAVE_KEY).is_none());
        assert_eq!(sync.saved, g.version);
    }

    #[test]
    fn a_disabled_sync_never_touches_storage() {
        let (mut g, mut sel, mut sync, mem) = setup();
        sync.enabled = false;
        mem.store(SAVE_KEY, "real save");
        let before = mem.stores.load(Ordering::Relaxed);
        for msg in [UiCommand::Command(Command::EndTurn), UiCommand::Restart] {
            handle_and_save(&mut g, &mut sel, msg, 0.0, &mem, &mut sync);
        }
        assert_eq!(mem.stores.load(Ordering::Relaxed), before);
        assert_eq!(mem.load(SAVE_KEY).as_deref(), Some("real save"));
    }
}

#[cfg(test)]
mod redraw_tests {
    use super::*;
    use bevy::asset::{
        AssetLoadError, DependencyLoadState as Dep, LoadState as Load,
        RecursiveDependencyLoadState as Rec,
    };
    use std::sync::Arc;

    const FPS: f32 = 30.0;

    fn pulse() -> UpdateMode {
        UpdateMode::reactive(Duration::from_secs_f32(1.0 / FPS))
    }

    fn idle() -> UpdateMode {
        UpdateMode::reactive_low_power(Duration::from_secs(30))
    }

    /// docs/decisions.md V6: reduced motion sleeps between inputs, but never while an
    /// asset is still loading (Bevy sends no wake when a load finishes).
    #[test]
    fn loads_keep_the_app_awake_even_with_reduced_motion() {
        // (animating, reduced_motion, loading) → mode
        assert_eq!(redraw_mode(true, false, false, FPS), pulse());
        assert_eq!(redraw_mode(true, true, false, FPS), idle());
        assert_eq!(redraw_mode(false, false, false, FPS), idle());
        assert_eq!(redraw_mode(false, true, false, FPS), idle());
        for animating in [false, true] {
            for reduced in [false, true] {
                assert_eq!(redraw_mode(animating, reduced, true, FPS), pulse());
            }
        }
    }

    #[test]
    fn a_load_settles_when_loaded_with_dependencies_or_failed() {
        let failed = || Arc::new(AssetLoadError::AssetMetaReadError);
        assert!(load_settled(None), "not tracked by the server");
        assert!(load_settled(Some((Load::Loaded, Dep::Loaded, Rec::Loaded))));
        assert!(load_settled(Some((
            Load::Failed(failed()),
            Dep::NotLoaded,
            Rec::NotLoaded
        ))));
        assert!(load_settled(Some((
            Load::Loaded,
            Dep::Failed(failed()),
            Rec::Failed(failed())
        ))));
        assert!(!load_settled(Some((
            Load::Loading,
            Dep::Loading,
            Rec::Loading
        ))));
        assert!(!load_settled(Some((
            Load::NotLoaded,
            Dep::NotLoaded,
            Rec::NotLoaded
        ))));
        // A glTF whose own file is in but whose meshes are not yet.
        assert!(!load_settled(Some((
            Load::Loaded,
            Dep::Loading,
            Rec::Loading
        ))));
    }

    /// The system end to end: an icon still loading keeps a reduced-motion session at the
    /// pulse rate; once it is in (and the grace has passed) it sleeps again; a missing
    /// file settles as failed.
    #[test]
    fn redraw_policy_waits_for_a_loading_icon_then_sleeps() {
        use bevy::time::TimeUpdateStrategy;
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into(),
                meta_check: bevy::asset::AssetMetaCheck::Never,
                ..default()
            },
            bevy::image::ImagePlugin::default(),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .insert_resource(WinitSettings::desktop_app())
        .insert_resource(Platform {
            reduced_motion: true,
            dpr: 1.0,
            phone: true,
            pulse_fps: FPS,
            safe_area: [0.0; 4],
            ai_override: None,
            ai_instant: false,
            level: None,
        })
        .init_resource::<Selection>()
        .init_resource::<HudSnapshot>()
        .insert_resource(ModelLibrary::empty())
        .add_message::<RequestRedraw>()
        .add_systems(Update, redraw_policy);
        let mode = |app: &App| app.world().resource::<WinitSettings>().focused_mode;
        let server = app.world().resource::<AssetServer>().clone();
        let settle = |app: &mut App, id: bevy::asset::UntypedAssetId| {
            let t0 = std::time::Instant::now();
            while !load_settled(server.get_load_states(id)) {
                assert!(
                    t0.elapsed().as_secs() < 10,
                    "load never settled: {:?}",
                    server.get_load_states(id)
                );
                app.update();
                std::thread::sleep(Duration::from_millis(5));
            }
        };

        // `ImagePlugin` only pre-registers the PNG loader; the renderer registers it
        // (with the GPU's compressed formats). Until then a PNG load stays `Loading`,
        // which holds the icon in flight for as long as the test needs.
        let icon: Handle<Image> = server.load("icons/png/menu@2x.png");
        app.world_mut().spawn(ImageNode::new(icon.clone()));
        for _ in 0..(LOAD_GRACE / 0.1) as usize + 3 {
            app.update();
            assert_eq!(mode(&app), pulse(), "awake while the icon loads");
        }
        app.register_asset_loader(bevy::image::ImageLoader::new(
            bevy::image::CompressedImageFormats::empty(),
        ));
        settle(&mut app, icon.id().untyped());
        assert!(server.is_loaded_with_dependencies(&icon));
        app.update();
        assert_eq!(mode(&app), pulse(), "still drawing during the grace");
        for _ in 0..(LOAD_GRACE / 0.1) as usize + 1 {
            app.update();
        }
        assert_eq!(mode(&app), idle(), "asleep once the icon is in");

        let missing: Handle<Image> = server.load("icons/png/no-such-icon.png");
        app.world_mut().spawn(ImageNode::new(missing.clone()));
        app.update();
        settle(&mut app, missing.id().untyped());
        assert!(
            server
                .get_load_state(&missing)
                .is_some_and(|s| s.is_failed())
        );
        for _ in 0..(LOAD_GRACE / 0.1) as usize + 1 {
            app.update();
        }
        assert_eq!(mode(&app), idle(), "a failed load does not keep it awake");
    }
}

#[cfg(test)]
mod ai_tests {
    use super::*;

    fn level_game() -> (GameRes, Selection) {
        (
            GameRes::new(level_state(LEVEL), seed_for(LEVEL)),
            Selection::default(),
        )
    }

    /// Paced steps every `AI_STEP` from `t` until the human's turn (bounded).
    fn run_paced(g: &mut GameRes, sel: &mut Selection, mut t: f32) -> f32 {
        for _ in 0..5_000 {
            if !g.rivals_moving() {
                break;
            }
            t += AI_STEP + 0.001;
            step_rival(g, sel, t, false);
        }
        assert!(!g.rivals_moving(), "the rivals never finished");
        t
    }

    /// docs/decisions.md I4 (decided by Cam 2026-10-31, Java `turnStartActions()` →
    /// `deselectAll()`): when the human's turn starts the unit, province, placement and
    /// sheet are dropped; the picked strength, hover, long-press info and menu stay.
    /// END TURN itself already clears most of it (`revalidate`, `close_stale_sheet`), so
    /// the selection is put back after it: only the turn-start reset can clear it.
    #[test]
    fn selection_clears_when_the_human_turn_starts() {
        let (mut g, mut sel) = level_game();
        let own = g
            .state
            .provinces
            .iter()
            .find(|p| p.fraction == g.human)
            .and_then(|p| p.capital(&g.state.field))
            .expect("a human province");
        handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 0.0);
        assert!(g.rivals_moving());
        sel.unit = Some(own);
        sel.moves = vec![(own, MoveKind::Move)];
        sel.province = Some(own);
        sel.placing = Some(Placing {
            item: TrayItem::Tower,
            strength: 1,
            targets: Vec::new(),
        });
        sel.sheet = Some(369.0);
        sel.strength = 3;
        sel.hover = Some(own);
        sel.info = Some(own);
        sel.menu_open = true;
        let version = g.version;
        run_paced(&mut g, &mut sel, 0.0);
        assert!(g.is_human_turn());
        assert!(g.version > version);
        assert_eq!(sel.unit, None);
        assert!(sel.moves.is_empty());
        assert_eq!(sel.province, None);
        assert!(sel.placing.is_none());
        assert_eq!(sel.sheet, None);
        assert_eq!(sel.strength, 3, "the picked strength stays");
        assert_eq!((sel.hover, sel.info), (Some(own), Some(own)));
        assert!(sel.menu_open, "the menu stays as it was");
    }

    /// docs/decisions.md A9: END TURN hands over to the rivals without playing them;
    /// they then play one command per `AI_STEP`.
    #[test]
    fn rivals_play_one_command_per_ai_step() {
        let (mut g, mut sel) = level_game();
        handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 1.0);
        assert!(g.rivals_moving(), "END TURN alone does not play the rivals");
        let (state, version) = (g.state.clone(), g.version);
        assert!(!step_rival(&mut g, &mut sel, 1.0 + AI_STEP * 0.5, false));
        assert_eq!((&g.state, g.version), (&state, version), "too early");
        let mut t = 1.0;
        let mut steps = 0;
        while g.rivals_moving() && steps < 5_000 {
            // A hair past the interval (f32 sums of 0.12 fall just short of it).
            t += AI_STEP + 0.001;
            let before = g.version;
            assert!(step_rival(&mut g, &mut sel, t, false));
            let bumps = g.version - before;
            // One command (one bump); the one that starts the human's turn also bumps
            // for the selection reset (I4).
            if g.rivals_moving() {
                assert_eq!(bumps, 1, "one command per step");
                assert!(g.rival_commands < AI_PACED_COMMANDS || steps == 0);
            } else {
                assert_eq!(bumps, 2);
            }
            // Nothing more inside the same step.
            assert!(!step_rival(&mut g, &mut sel, t + AI_STEP * 0.5, false));
            steps += 1;
        }
        assert!(g.is_human_turn());
        assert!(steps >= 2, "each rival plays at least its END TURN");
    }

    /// After `AI_PACED_COMMANDS` commands in one rival turn the rest of that turn is
    /// played at once; the next rival is paced again.
    #[test]
    fn a_long_rival_turn_finishes_at_once_after_sixty_commands() {
        let (mut g, mut sel) = level_game();
        handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 0.0);
        let rival = g.state.game.current_turn;
        g.rival_commands = AI_PACED_COMMANDS;
        // Even inside the step interval.
        assert!(step_rival(&mut g, &mut sel, 0.01, false));
        assert_ne!(
            g.state.game.current_turn, rival,
            "the rest of the turn played"
        );
        if g.rivals_moving() {
            assert_eq!(g.rival_commands, 0);
            let version = g.version;
            assert!(
                !step_rival(&mut g, &mut sel, 0.02, false),
                "next rival paced"
            );
            assert_eq!(g.version, version);
        }
    }

    /// The step clock advances by exactly `AI_STEP` per command, so at a 60 fps frame
    /// clock the rivals take `commands × AI_STEP` (plus under a frame), not a frame
    /// more per step; after a stall at most one extra command catches up.
    #[test]
    fn the_cadence_averages_ai_step_and_never_bursts() {
        const FRAME: f32 = 1.0 / 60.0;
        let (mut g, mut sel) = level_game();
        handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 0.0);
        let (mut t, mut commands) = (0.0f32, 0u64);
        while g.rivals_moving() {
            t += FRAME;
            let v = g.version;
            step_rival(&mut g, &mut sel, t, false);
            // One bump per command, one more for the I4 reset at the human's turn.
            commands += (g.version - v) - u64::from(g.is_human_turn() && g.version != v);
            assert!(t < 120.0);
        }
        assert!(commands >= 2);
        let paced = commands as f32 * AI_STEP;
        assert!(
            t >= paced - 0.001 && t < paced + FRAME + 0.001,
            "{commands} commands took {t} s, expected {paced} s"
        );

        // A stall: three seconds without a frame, then frames again.
        let mut g =
            GameRes::new(level_state(LEVEL), seed_for(LEVEL)).with_ai(Some(Difficulty::Balancer));
        let mut sel = Selection::default();
        handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 0.0);
        let v = g.version;
        let mut t = 3.0;
        for _ in 0..3 {
            step_rival(&mut g, &mut sel, t, false);
            t += FRAME;
        }
        assert!(
            g.version - v <= 2,
            "at most one catch-up command after a stall"
        );
    }

    /// `Platform.ai_instant` (`?ai=instant`, check.mjs): one call plays every rival turn.
    #[test]
    fn instant_rivals_play_the_whole_round_in_one_step() {
        let (mut g, mut sel) = level_game();
        handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 0.0);
        assert!(step_rival(&mut g, &mut sel, 0.0, true));
        assert!(g.is_human_turn());
        assert_eq!(g.state.game.round, 1);
    }

    /// While the rivals move, nothing the human sends plays for them: E would end the
    /// rival's turn, Z or the tray act on a turn that is not the human's.
    #[test]
    fn the_human_cannot_play_during_the_rivals_turns() {
        let (mut g, mut sel) = level_game();
        handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), 0.0);
        let (state, version) = (g.state.clone(), g.version);
        for msg in [
            UiCommand::Command(Command::EndTurn),
            UiCommand::Undo,
            UiCommand::Tray(TrayItem::Unit),
            UiCommand::Strength(2),
        ] {
            handle_ui(&mut g, &mut sel, msg, 0.0);
        }
        assert_eq!((&g.state, g.version), (&state, version));
        assert!(sel.placing.is_none());
    }

    /// The level's difficulty (level 37, Java 71: balancer) unless overridden; `Restart`
    /// keeps the override and rebuilds one AI per fraction.
    #[test]
    fn difficulty_comes_from_the_level_unless_overridden() {
        let (g, mut sel) = level_game();
        assert_eq!(g.difficulty, Difficulty::Balancer);
        assert_eq!(g.ais.len(), g.state.game.fractions_quantity as usize);
        let mut g = g.with_ai(Some(Difficulty::Easy));
        assert_eq!(g.difficulty, Difficulty::Easy);
        handle_ui(&mut g, &mut sel, UiCommand::Restart, 0.0);
        assert_eq!(g.difficulty, Difficulty::Easy);
        assert_eq!(g.ais.len(), g.state.game.fractions_quantity as usize);
        let g = GameRes::new(level_state(LEVEL), seed_for(LEVEL)).with_ai(None);
        assert_eq!(g.difficulty, Difficulty::Balancer);
    }
}

/// Pacing report for docs/roadmap.md (M5 notes), never asserted:
/// `cargo test -p antiyoy-game --release pacing_report -- --ignored --nocapture`.
/// The dev map (`LEVEL`, 37: Java 71, the former level 1) through the real seam at a
/// 60 fps frame clock; the human is either passive (END TURN only) or a heuristic AI
/// of the same difficulty sending `UiCommand`s.
#[cfg(test)]
mod pacing_report {
    use super::*;

    #[test]
    #[ignore]
    fn pacing_report() {
        const FRAME: f32 = 1.0 / 60.0;
        for difficulty in [Difficulty::Easy, Difficulty::Normal, Difficulty::Balancer] {
            for human_plays in [false, true] {
                let mut g =
                    GameRes::new(level_state(LEVEL), seed_for(LEVEL)).with_ai(Some(difficulty));
                let mut sel = Selection::default();
                let mut human = make_ai(difficulty, g.human, seed_for(LEVEL) ^ 0x5EED);
                let (mut t, mut waits, mut counts) = (0.0f32, Vec::new(), Vec::new());
                for _round in 0..40 {
                    if g.state.game.status != GameStatus::Playing {
                        break;
                    }
                    if human_plays {
                        for _ in 0..500 {
                            let cmd = human.next_command(&g.state);
                            if cmd == Command::EndTurn {
                                break;
                            }
                            handle_ui(&mut g, &mut sel, UiCommand::Command(cmd), t);
                        }
                    }
                    handle_ui(&mut g, &mut sel, UiCommand::Command(Command::EndTurn), t);
                    let start = t;
                    let mut per = Vec::new();
                    let mut turn = g.state.game.current_turn;
                    let mut n = 0;
                    while g.rivals_moving() {
                        t += FRAME;
                        let before = g.state.game.current_turn;
                        let v = g.version;
                        step_rival(&mut g, &mut sel, t, false);
                        // One bump per command, plus one for the I4 reset when the
                        // human's turn starts.
                        let human_back = !g.rivals_moving() && g.is_human_turn();
                        if g.version != v && before == turn {
                            n += (g.version - v) as u32 - human_back as u32;
                        }
                        if g.state.game.current_turn != turn {
                            per.push((turn, n));
                            turn = g.state.game.current_turn;
                            n = 0;
                        }
                    }
                    waits.push(t - start);
                    counts.push(per);
                }
                let max = waits.iter().cloned().fold(0.0f32, f32::max);
                let mean = waits.iter().sum::<f32>() / waits.len().max(1) as f32;
                let mut cmds: Vec<u32> = counts.iter().flatten().map(|&(_, n)| n).collect();
                cmds.sort_unstable();
                println!(
                    "{difficulty:?} human {}: {} rounds, status {:?}; rival turn commands median {} max {}; \
                     wait for the human's turn mean {mean:.2} s, max {max:.2} s",
                    if human_plays { "plays" } else { "passive" },
                    waits.len(),
                    g.state.game.status,
                    cmds.get(cmds.len() / 2).copied().unwrap_or(0),
                    cmds.last().copied().unwrap_or(0),
                );
                for (i, (w, per)) in waits.iter().zip(&counts).enumerate().take(12) {
                    println!("  round {i}: {w:.2} s {per:?}");
                }
            }
        }
    }
}
