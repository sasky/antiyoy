//! Campaign progress (M6): the completed levels, stored apart from the game save under
//! `antiyoy.progress` (docs/decisions.md I12). A level is unlocked when it opens its
//! tier, is completed, or follows a completed level in campaign order (Java's
//! `CampaignProgressManager.isLevelLocked`).

use antiyoy_levels::{campaign, tier_firsts};
use serde::{Deserialize, Serialize};

use crate::storage::Storage;

pub const PROGRESS_VERSION: u32 = 1;
pub const PROGRESS_KEY: &str = "antiyoy.progress";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub version: u32,
    /// Completed campaign numbers, sorted, each once.
    pub completed: Vec<u32>,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            version: PROGRESS_VERSION,
            completed: Vec::new(),
        }
    }
}

/// Java's `!isLevelLocked`: a tier's first level, a completed level, or the level after
/// a completed one (the previous included level, in campaign order).
pub fn is_unlocked(p: &Progress, number: u32) -> bool {
    let levels = campaign();
    let previous = levels
        .iter()
        .position(|l| l.number == number)
        .and_then(|i| i.checked_sub(1))
        .map(|i| levels[i].number);
    tier_firsts().any(|n| n == number)
        || p.completed.contains(&number)
        || previous.is_some_and(|n| p.completed.contains(&n))
}

/// Adds `number` to the completed levels (once; the list stays sorted).
pub fn mark_complete(p: &mut Progress, number: u32) {
    if let Err(i) = p.completed.binary_search(&number) {
        p.completed.insert(i, number);
    }
}

/// The stored progress; the default (nothing completed) when there is none, it does not
/// parse or it is another version.
pub fn decode(json: &str) -> Progress {
    match serde_json::from_str::<Progress>(json) {
        Ok(mut p) if p.version == PROGRESS_VERSION => {
            p.completed.sort_unstable();
            p.completed.dedup();
            p
        }
        _ => Progress::default(),
    }
}

pub fn load_progress(storage: &dyn Storage) -> Progress {
    storage
        .load(PROGRESS_KEY)
        .map_or_else(Progress::default, |json| decode(&json))
}

pub fn save_progress(storage: &dyn Storage, p: &Progress) {
    match serde_json::to_string(p) {
        Ok(json) => storage.store(PROGRESS_KEY, &json),
        Err(e) => bevy::log::warn!("progress: could not serialise ({e}); not saving"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemStorage;
    use antiyoy_levels::next_level;

    /// I12: the tier firsts (1, 5, 11, 32) are open from the start, nothing else is.
    #[test]
    fn tier_firsts_are_unlocked_from_the_start() {
        let p = Progress::default();
        assert!(is_unlocked(&p, 1));
        assert!(!is_unlocked(&p, 2));
        assert!(is_unlocked(&p, 5));
        assert!(!is_unlocked(&p, 6));
    }

    /// I12: completing a level unlocks the next included one, and stays unlocked itself.
    #[test]
    fn completing_a_level_unlocks_the_next() {
        let mut p = Progress::default();
        mark_complete(&mut p, 1);
        assert!(is_unlocked(&p, 1));
        assert!(is_unlocked(&p, 2));
        assert!(!is_unlocked(&p, 3));
        // A completed level stays open even when the one before it is not completed.
        mark_complete(&mut p, 3);
        assert!(is_unlocked(&p, 3) && is_unlocked(&p, 4));
    }

    #[test]
    fn mark_complete_is_idempotent_and_sorted() {
        let mut p = Progress::default();
        mark_complete(&mut p, 9);
        mark_complete(&mut p, 2);
        mark_complete(&mut p, 9);
        assert_eq!(p.completed, vec![2, 9]);
    }

    #[test]
    fn next_level_follows_the_campaign() {
        let last = campaign().last().unwrap().number;
        assert_eq!(next_level(last), None);
        assert_eq!(next_level(37), Some(38));
    }

    #[test]
    fn unreadable_progress_is_the_default() {
        assert_eq!(decode("garbage"), Progress::default());
        assert_eq!(decode(""), Progress::default());
        assert_eq!(
            decode(r#"{"version":99,"completed":[1]}"#),
            Progress::default()
        );
        assert_eq!(
            decode(r#"{"version":1,"completed":[4,1,4]}"#).completed,
            vec![1, 4]
        );
    }

    #[test]
    fn progress_round_trips_through_storage() {
        let mem = MemStorage::default();
        assert_eq!(load_progress(&mem), Progress::default());
        let mut p = Progress::default();
        mark_complete(&mut p, 37);
        save_progress(&mem, &p);
        assert_eq!(load_progress(&mem), p);
        mem.store(PROGRESS_KEY, "garbage");
        assert_eq!(load_progress(&mem), Progress::default());
    }
}
