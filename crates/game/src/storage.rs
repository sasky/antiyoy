//! Save games behind a small synchronous key/value trait: `window.localStorage` in the
//! browser, files natively (`${ANTIYOY_SAVE_DIR:-.antiyoy-save}/<key>.json`). A save is
//! tens of kilobytes, so the synchronous API is enough for the MVP; the trait lets
//! IndexedDB replace it later without touching the callers.

use antiyoy_core::State;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// `tests/fixtures/save-v2.json` must keep decoding (`the_checked_in_save_still_decodes`):
/// a serde change to `SaveGame` or core's `State` fails it, so bump this with a migration.
/// 2 since M6: campaign numbers (a version-1 save's `level` 1 was Java 71, now 37), so a
/// version-1 save is unreadable and the game starts fresh (docs/decisions.md I10).
pub const SAVE_VERSION: u32 = 2;
pub const SAVE_KEY: &str = "antiyoy.save";

pub trait Storage {
    fn load(&self, key: &str) -> Option<String>;
    /// Failures (quota, private mode, disk) are logged once and otherwise ignored.
    fn store(&self, key: &str, value: &str);
    fn remove(&self, key: &str);
}

/// The game's storage, inserted by `main`.
#[derive(Resource)]
pub struct GameStorage(pub Box<dyn Storage + Send + Sync>);

/// What is written to storage: the whole core state plus what resume needs to know.
/// Undo history is not saved (docs/decisions.md R17, I10).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SaveGame {
    pub version: u32,
    pub level: u32,
    pub human: u8,
    pub state: State,
}

/// `None` (logged once) if the save cannot be serialised; callers skip the write.
pub fn encode(save: &SaveGame) -> Option<String> {
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    match serde_json::to_string(save) {
        Ok(json) => Some(json),
        Err(e) => {
            warn_once(&WARNED, &format!("could not serialise ({e}); not saving"));
            None
        }
    }
}

/// `None` on a parse error, a save of another `version`, a level that is not bundled,
/// a `human` that is not a fraction of the state, or a state that breaks core's
/// invariants (a tampered or schema-drifted save must not panic the game later).
pub fn decode(json: &str) -> Option<SaveGame> {
    let save: SaveGame = serde_json::from_str(json).ok()?;
    let valid = save.version == SAVE_VERSION
        && antiyoy_levels::bundled(save.level).is_some()
        && save.human < save.state.game.fractions_quantity
        && antiyoy_core::invariants::check(&save.state).is_ok();
    valid.then_some(save)
}

fn warn_once(flag: &std::sync::atomic::AtomicBool, what: &str) {
    if !flag.swap(true, std::sync::atomic::Ordering::Relaxed) {
        warn!("save: {what}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct FileStorage {
    dir: std::path::PathBuf,
    warned: std::sync::atomic::AtomicBool,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileStorage {
    pub fn new(dir: impl Into<std::path::PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            warned: Default::default(),
        }
    }

    fn path(&self, key: &str) -> std::path::PathBuf {
        self.dir.join(format!("{key}.json"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Storage for FileStorage {
    fn load(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.path(key)).ok()
    }

    fn store(&self, key: &str, value: &str) {
        let result =
            std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.path(key), value));
        if let Err(e) = result {
            warn_once(&self.warned, &format!("write failed ({e}); not saving"));
        }
    }

    fn remove(&self, key: &str) {
        let _ = std::fs::remove_file(self.path(key));
    }
}

#[cfg(target_arch = "wasm32")]
pub struct LocalStorage {
    warned: std::sync::atomic::AtomicBool,
}

#[cfg(target_arch = "wasm32")]
impl LocalStorage {
    fn area() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
}

#[cfg(target_arch = "wasm32")]
impl Storage for LocalStorage {
    fn load(&self, key: &str) -> Option<String> {
        Self::area()?.get_item(key).ok().flatten()
    }

    fn store(&self, key: &str, value: &str) {
        let ok = Self::area().is_some_and(|s| s.set_item(key, value).is_ok());
        if !ok {
            warn_once(&self.warned, "localStorage write failed; not saving");
        }
    }

    fn remove(&self, key: &str) {
        if let Some(s) = Self::area() {
            let _ = s.remove_item(key);
        }
    }
}

pub fn platform_storage() -> Box<dyn Storage + Send + Sync> {
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(LocalStorage {
            warned: Default::default(),
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dir = std::env::var("ANTIYOY_SAVE_DIR").unwrap_or_else(|_| ".antiyoy-save".into());
        Box::new(FileStorage::new(dir))
    }
}

/// In-memory storage for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemStorage {
    pub map: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
    pub stores: std::sync::atomic::AtomicUsize,
}

#[cfg(test)]
impl Storage for MemStorage {
    fn load(&self, key: &str) -> Option<String> {
        self.map.lock().unwrap().get(key).cloned()
    }
    fn store(&self, key: &str, value: &str) {
        self.stores
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.map.lock().unwrap().insert(key.into(), value.into());
    }
    fn remove(&self, key: &str) {
        self.map.lock().unwrap().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SaveGame {
        let level = antiyoy_levels::bundled(1).expect("level 1");
        SaveGame {
            version: SAVE_VERSION,
            level: 1,
            human: 0,
            state: antiyoy_levels::load_level(&level, 1),
        }
    }

    #[test]
    fn encode_decode_round_trips() {
        let save = sample();
        let back = decode(&encode(&save).unwrap()).expect("decodes");
        assert_eq!(back.state.field, save.state.field);
        assert_eq!(back.state.provinces, save.state.provinces);
        assert_eq!(back.state.game, save.state.game);
        assert_eq!(back.state.rng, save.state.rng);
        assert_eq!(back, save);
    }

    /// A save written by the current `encode` (`board::save_tests::write_save_fixture`):
    /// any serde drift in `State` must be a deliberate `SAVE_VERSION` bump or migration.
    #[test]
    fn the_checked_in_save_still_decodes() {
        let json = include_str!("../tests/fixtures/save-v2.json");
        let save =
            decode(json).expect("save-v2.json no longer decodes: bump SAVE_VERSION or migrate");
        assert_eq!((save.version, save.level, save.human), (2, 37, 0));
        assert_eq!(save.state.game.round, 2);
        assert!(save.state.field.iter().any(|h| h.unit.is_some()));
    }

    #[test]
    fn garbage_is_none() {
        assert!(decode("garbage").is_none());
        assert!(decode("").is_none());
        assert!(decode("{}").is_none());
    }

    /// Version 1 (before M6's campaign numbering) included.
    #[test]
    fn other_version_is_none() {
        let mut save = sample();
        save.version = 1;
        assert!(decode(&encode(&save).unwrap()).is_none());
        save.version = 0;
        assert!(decode(&encode(&save).unwrap()).is_none());
        save.version = SAVE_VERSION + 1;
        assert!(decode(&encode(&save).unwrap()).is_none());
    }

    #[test]
    fn human_out_of_range_is_none() {
        let mut save = sample();
        save.human = 200;
        assert!(decode(&encode(&save).unwrap()).is_none());
        save.human = save.state.game.fractions_quantity;
        assert!(decode(&encode(&save).unwrap()).is_none());
    }

    #[test]
    fn unknown_level_is_none() {
        let mut save = sample();
        save.level = 999;
        assert!(decode(&encode(&save).unwrap()).is_none());
    }

    #[test]
    fn invariant_breaking_state_is_none() {
        let mut save = sample();
        // A province claiming a hex that is not its own in the field.
        let p = save
            .state
            .provinces
            .iter()
            .position(|p| p.fraction != 7)
            .unwrap();
        let other = save
            .state
            .provinces
            .iter()
            .find(|q| q.fraction != save.state.provinces[p].fraction && q.fraction != 7)
            .unwrap()
            .hexes[0];
        save.state.provinces[p].hexes.push(other);
        assert!(antiyoy_core::invariants::check(&save.state).is_err());
        assert!(decode(&encode(&save).unwrap()).is_none());
    }

    /// A province hex off the board (a corrupt save) is refused by core's
    /// `invariants::check`, which reports it instead of panicking (I10, I12).
    #[test]
    fn off_board_province_hex_is_none() {
        let level = antiyoy_levels::bundled(37).expect("level 37");
        let mut state = antiyoy_levels::load_level(&level, 37);
        antiyoy_core::start(&mut state);
        let off = antiyoy_core::Coord::new(state.field.width + 3, -2);
        state.provinces[0].hexes[0] = off;
        let errors = antiyoy_core::invariants::check(&state).expect_err("off the board");
        assert!(errors.contains(&format!("model: {off:?} is off the board")));
        let save = SaveGame {
            version: SAVE_VERSION,
            level: 37,
            human: 0,
            state,
        };
        assert!(decode(&encode(&save).unwrap()).is_none());
    }

    #[test]
    fn file_storage_stores_loads_removes() {
        let dir = std::env::temp_dir().join(format!("antiyoy-test-{}", std::process::id()));
        let s = FileStorage::new(&dir);
        assert_eq!(s.load("k"), None);
        s.store("k", "one");
        assert_eq!(s.load("k").as_deref(), Some("one"));
        s.store("k", "two");
        assert_eq!(s.load("k").as_deref(), Some("two"));
        s.remove("k");
        assert_eq!(s.load("k"), None);
        s.remove("k"); // removing a missing key is fine
        let _ = std::fs::remove_dir_all(&dir);
    }
}
