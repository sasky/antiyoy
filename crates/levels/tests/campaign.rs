//! The converted campaign (docs/decisions.md C1–C5): every embedded level loads and is
//! valid, a sample plays 50 random rounds keeping every invariant, and Java 71 (the
//! old level 1) survived the conversion.
//!
//! Run in release for the full sample: `cargo test -p antiyoy-levels --release --test campaign`.

use antiyoy_ai::{Ai, RandomAi};
use antiyoy_core::rules::PLAYER_FRACTION;
use antiyoy_core::{Coord, GameStatus, Object, State, apply, invariants, start};
use antiyoy_levels::{
    LevelData, LevelInfo, Tier, bundled, campaign, load_level, next_level, tier_firsts,
};
use std::collections::BTreeMap;

/// Java 3 … 155 with an authored string, minus the three exclusions (C3).
const INCLUDED: u32 = 118;

fn check(state: &State, ctx: &str) {
    if let Err(v) = invariants::check(state) {
        panic!("invariants broken {ctx}:\n  {}", v.join("\n  "));
    }
}

fn loaded(info: &LevelInfo) -> (LevelData, State) {
    let data = bundled(info.number).unwrap_or_else(|| panic!("level {} bundled", info.number));
    let mut state = load_level(&data, info.number as u64);
    start(&mut state);
    (data, state)
}

/// C3: every included level loads, starts, keeps the invariants and gives the
/// human a province with a town.
#[test]
fn every_campaign_level_loads_and_is_valid() {
    assert_eq!(campaign().len() as u32, INCLUDED);
    for (k, info) in campaign().iter().enumerate() {
        assert_eq!(info.number, k as u32 + 1, "numbers are 1…N");
        let (data, state) = loaded(info);
        let n = info.number;
        check(&state, &format!("after start of level {n}"));
        assert_eq!(state.game.status, GameStatus::Playing, "level {n}");
        assert!(data.fractions_quantity >= 2, "level {n}");
        assert!(
            state.provinces.iter().any(|p| p.fraction == PLAYER_FRACTION
                && p.hexes
                    .iter()
                    .any(|&c| state.field.hex(c).object == Object::Town)),
            "level {n}: no fraction-0 province with a town"
        );
        for h in &data.hexes {
            assert!(
                state.field.in_bounds(Coord::new(h.i1, h.i2)),
                "level {n}: ({}, {}) off the board",
                h.i1,
                h.i2
            );
        }
        assert_eq!(
            (info.java_index, info.fractions, info.hexes, info.difficulty),
            (
                data.source.as_ref().unwrap().java_index,
                data.fractions_quantity,
                data.hexes.len(),
                data.difficulty
            ),
            "level {n}: manifest and level disagree"
        );
    }
}

/// Every tenth level, the largest, one with 11 fractions and the three with buildings
/// on lone hexes (Java 107, 148, 151; decision R20) play 50 rounds of random legal moves
/// with the invariants checked after every command (5 rounds under debug).
#[test]
fn campaign_sample_plays_fifty_rounds() {
    let rounds = if cfg!(debug_assertions) { 5 } else { 50 };
    let levels = campaign();
    let mut sample: Vec<&LevelInfo> = levels.iter().filter(|l| l.number % 10 == 0).collect();
    sample.push(levels.iter().max_by_key(|l| l.hexes).unwrap());
    sample.push(levels.iter().find(|l| l.fractions == 11).unwrap());
    for java_index in [107, 148, 151] {
        sample.push(levels.iter().find(|l| l.java_index == java_index).unwrap());
    }
    for info in sample {
        let (_, mut state) = loaded(info);
        let mut ai = RandomAi::new(info.number as u64 ^ 0x5EED);
        let mut commands = 0;
        while state.game.status == GameStatus::Playing && state.game.round < rounds {
            let cmd = ai.next_command(&state);
            apply(&mut state, cmd).unwrap_or_else(|e| {
                panic!("level {}: legal command {cmd:?} rejected: {e}", info.number)
            });
            commands += 1;
            check(
                &state,
                &format!("level {}, command #{commands} {cmd:?}", info.number),
            );
        }
    }
}

/// C4: the converted Java 71 is the board the TS port shipped as level 1.
#[test]
fn level_seventy_one_matches_the_old_level_one() {
    let old = LevelData::from_json(include_str!("fixtures/old-level-1.json")).unwrap();
    let info = campaign().iter().find(|l| l.java_index == 71).unwrap();
    let new = bundled(info.number).unwrap();
    let multiset = |d: &LevelData| {
        let mut m: BTreeMap<(u8, String, Option<u8>), usize> = BTreeMap::new();
        for h in &d.hexes {
            let key = (
                h.fraction,
                format!("{:?}", h.object),
                h.unit.as_ref().map(|u| u.strength),
            );
            *m.entry(key).or_default() += 1;
        }
        m
    };
    assert_eq!(new.hexes.len(), old.hexes.len());
    assert_eq!(multiset(&new), multiset(&old));
}

/// Java's tier entry points (`CampaignProgressManager.isLevelLocked`): Java 3, 11,
/// 24 and 60.
#[test]
fn tier_firsts_are_1_5_11_32() {
    assert_eq!(tier_firsts().collect::<Vec<_>>(), vec![1, 5, 11, 32]);
    let tiers: Vec<Tier> = tier_firsts()
        .map(|n| campaign()[n as usize - 1].tier)
        .collect();
    assert_eq!(
        tiers,
        vec![Tier::Easy, Tier::Normal, Tier::Hard, Tier::Expert]
    );
}

#[test]
fn java_71_is_level_37() {
    let info = campaign().iter().find(|l| l.java_index == 71).unwrap();
    assert_eq!(info.number, 37);
}

/// NEXT goes to the next included level and stops after the last (plan, Review Focus).
#[test]
fn next_level_walks_the_campaign() {
    assert_eq!(next_level(1), Some(2));
    assert_eq!(campaign().last().unwrap().number, INCLUDED);
    assert_eq!(next_level(INCLUDED), None);
    assert_eq!(next_level(0), None);
    assert!(bundled(0).is_none());
    assert!(bundled(INCLUDED + 1).is_none());
}

/// C2: `load_level` gives each listed province its starting money (Java 96's
/// `setProvinceMoney(13, 9, 120)`).
#[test]
fn load_level_applies_province_money() {
    let info = campaign().iter().find(|l| l.java_index == 96).unwrap();
    let data = bundled(info.number).unwrap();
    let state = load_level(&data, info.number as u64);
    assert!(data.provinces.iter().any(|p| p.money == 120));
    for p in &data.provinces {
        let at = state.province_at(Coord::new(p.i1, p.i2)).unwrap();
        assert_eq!(at.money, p.money);
    }
}

/// C2: a legacy province whose hex tokens disagree starts with what Java plays, the
/// token of `detectProvinces`' seed hex (the province's last token), not the town's.
/// Java 90's province at (15,10): town 100, seed 80. Java 98's at (0,18) (town 250,
/// seed 10) is then set to 500 by `setProvinceMoney(7, 21, 500)`, in Java and here.
#[test]
fn mismatched_province_money_follows_java() {
    for (java_index, at, money) in [(90, Coord::new(15, 10), 80), (98, Coord::new(0, 18), 500)] {
        let info = campaign()
            .iter()
            .find(|l| l.java_index == java_index)
            .unwrap();
        let data = bundled(info.number).unwrap();
        let state = load_level(&data, info.number as u64);
        assert_eq!(
            state.province_at(at).unwrap().money,
            money,
            "Java {java_index}"
        );
    }
}
