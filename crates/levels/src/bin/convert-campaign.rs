//! Converts the Java campaign into `data/campaign/NNN.json` + `manifest.json`
//! (docs/decisions.md C1–C3). Run by hand; its output is committed:
//!
//! `cargo run -p antiyoy-levels --bin convert-campaign -- android/core/src/yio/tro/antiyoy/gameplay/campaign crates/levels/data/campaign`
//!
//! Every `LevelPack*.java` is read, its levels extracted and sorted by Java index;
//! the included ones are numbered 1…N in that order. A level is excluded (with the
//! reason in the manifest, never dropped) when it fails to parse, `parse_level`
//! excludes it (fog of war, diplomacy, a goal other than destroying everyone), or it
//! fails validation: `load_level` with its campaign number as the seed (C5), `start`,
//! `invariants::check`, still playing, a fraction-0 province with a town, at least two
//! fractions. Exits non-zero if an override missed its province.

use antiyoy_core::rules::PLAYER_FRACTION;
use antiyoy_core::{GameStatus, Object, invariants, start};
use antiyoy_levels::java::{self, Tier};
use antiyoy_levels::{LevelData, ManifestEntry, load_level};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

/// `LevelPackOne` is checked first and only for 71..=80 (`LevelPackOne.check`); the
/// other packs follow in `CampaignLevelFactory.levelPacks` order (2…24), and the
/// first pack that has an index wins.
fn pack_order(file: &str) -> Option<u32> {
    let rest = file.strip_prefix("LevelPack")?.strip_suffix(".java")?;
    match rest {
        "One" => Some(1),
        n => n.parse().ok(),
    }
}

/// Why an included level fails the M6 validation, if it does.
fn validate(data: &LevelData, number: u32) -> Option<String> {
    if data.fractions_quantity < 2 {
        return Some(format!("{} fraction(s)", data.fractions_quantity));
    }
    let mut state = load_level(data, number as u64);
    start(&mut state);
    if let Err(v) = invariants::check(&state) {
        return Some(format!("invariants: {}", v.join("; ")));
    }
    if state.game.status != GameStatus::Playing {
        return Some(format!("{:?} at start", state.game.status));
    }
    let human_town = state.provinces.iter().any(|p| {
        p.fraction == PLAYER_FRACTION
            && p.hexes
                .iter()
                .any(|&c| state.field.hex(c).object == Object::Town)
    });
    (!human_town).then(|| "no fraction-0 province with a town".to_string())
}

fn run(src: &Path, out: &Path) -> Result<bool, String> {
    let mut packs: Vec<(u32, String)> = Vec::new();
    for entry in std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let name = entry.map_err(|e| e.to_string())?.file_name();
        let name = name.to_string_lossy().into_owned();
        if let Some(order) = pack_order(&name) {
            packs.push((order, name));
        }
    }
    packs.sort();

    let mut levels: BTreeMap<u32, String> = BTreeMap::new();
    for (order, name) in &packs {
        let text = std::fs::read_to_string(src.join(name)).map_err(|e| format!("{name}: {e}"))?;
        for (index, level) in java::extract_levels(&text) {
            if *order == 1 && !(71..=80).contains(&index) {
                continue;
            }
            if let Some(prev) = levels.get(&index) {
                if *prev != level {
                    println!("note: Java {index} in {name} shadowed by an earlier pack");
                }
                continue;
            }
            levels.insert(index, level);
        }
    }

    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    for old in std::fs::read_dir(out).map_err(|e| e.to_string())? {
        let path = old.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|x| x == "json") {
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }

    let mut manifest: Vec<ManifestEntry> = Vec::new();
    let mut number = 0u32;
    let mut mismatches: Vec<String> = Vec::new();
    let mut missed: Vec<String> = Vec::new();
    let mut notes = 0usize;
    let mut authored_names = 0usize;
    for (&java_index, text) in &levels {
        let tier: Tier = java::tier(java_index);
        // `parse_level` already applies `code_overrides` and `forced_fog` for this
        // index; never re-apply them here.
        let parsed = match java::parse_level(text, java_index) {
            Ok(p) => p,
            Err(e) => {
                manifest.push(ManifestEntry {
                    number: None,
                    java_index,
                    file: None,
                    tier,
                    excluded: Some(format!("parse error: {}", e.0)),
                    difficulty: None,
                    fractions: None,
                    hexes: None,
                    width: None,
                    height: None,
                    encoding: None,
                    notes: None,
                });
                continue;
            }
        };
        let mut data = parsed.data;
        authored_names += parsed.authored_names.len();
        let source = data.source.clone().expect("parse_level sets source");
        for n in &source.notes {
            if n.starts_with("money_mismatch") {
                mismatches.push(format!("Java {java_index}: {n}"));
            } else if n.starts_with("override_missed") {
                missed.push(format!("Java {java_index}: {n}"));
            }
        }
        notes += source.notes.len();
        let excluded = parsed.excluded.or_else(|| validate(&data, number + 1));
        let file = excluded.is_none().then(|| {
            number += 1;
            format!("{number:03}.json")
        });
        if let Some(file) = &file {
            data.name = format!("Level {number}");
            data.description = Some(format!("Antiyoy campaign level {java_index}"));
            let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
            std::fs::write(out.join(file), json + "\n").map_err(|e| format!("{file}: {e}"))?;
        }
        manifest.push(ManifestEntry {
            number: file.is_some().then_some(number),
            java_index,
            file,
            tier,
            excluded,
            difficulty: Some(data.difficulty),
            fractions: Some(data.fractions_quantity),
            hexes: Some(data.hexes.len()),
            width: Some(data.width),
            height: Some(data.height),
            encoding: Some(source.encoding),
            notes: Some(source.notes),
        });
    }
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(out.join("manifest.json"), json + "\n").map_err(|e| e.to_string())?;

    let excluded: Vec<&ManifestEntry> = manifest.iter().filter(|e| e.excluded.is_some()).collect();
    println!(
        "{} levels from {} packs: {} included, {} excluded",
        levels.len(),
        packs.len(),
        number,
        excluded.len()
    );
    for e in &excluded {
        println!(
            "  excluded Java {}: {}",
            e.java_index,
            e.excluded.as_deref().unwrap_or("")
        );
    }
    println!(
        "{notes} notes ({} money_mismatch, {} override_missed); {authored_names} authored province names ignored",
        mismatches.len(),
        missed.len()
    );
    for m in mismatches.iter().chain(&missed) {
        println!("  {m}");
    }
    let firsts: Vec<String> = manifest
        .iter()
        .filter(|e| e.number.is_some())
        .scan(None, |prev, e| {
            let first = *prev != Some(e.tier);
            *prev = Some(e.tier);
            Some(first.then(|| format!("{:?} {}", e.tier, e.number.unwrap())))
        })
        .flatten()
        .collect();
    println!("tier firsts: {}", firsts.join(", "));
    Ok(missed.is_empty())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [src, out] = args.as_slice() else {
        eprintln!("usage: convert-campaign <java campaign dir> <output dir>");
        return ExitCode::from(2);
    };
    match run(Path::new(src), Path::new(out)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("error: a code override missed its province (see override_missed above)");
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
