//! Parsers for the two Java campaign level encodings (M6 convert step).
//!
//! Legacy: `<difficulty> <size> <players> <fractions>/<tok>#<tok>#…`, each `tok` =
//! `i1 i2 fraction object unit ready money` (`LegacyImportManager.applyFullLevel`,
//! `FieldManager.decode`). Level code: `antiyoy_level_code#section:value#…`
//! (`DecodeManager`). Pure text in, `LevelData` out; no I/O.

use crate::{Difficulty, LevelData, LevelHex, LevelSource, LevelUnit, ProvinceStart};
use antiyoy_core::rules::NEUTRAL_FRACTION;
use antiyoy_core::{Dir, Object};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Easy,
    Normal,
    Hard,
    Expert,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError(pub String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub data: LevelData,
    pub excluded: Option<String>,
    /// `(i1, i2, name, money)` from a level code's `provinces` section, translated
    /// coordinates; recorded only (Java never shows or applies them in the campaign).
    pub authored_names: Vec<(i32, i32, String, i32)>,
}

/// Java `Hex.decode` / `Obj` codes.
fn object_from_code(code: i32) -> Result<Object, ParseError> {
    Ok(match code {
        0 => Object::None,
        1 => Object::Pine,
        2 => Object::Palm,
        3 => Object::Town,
        4 => Object::Tower,
        5 => Object::Grave,
        6 => Object::Farm,
        7 => Object::StrongTower,
        _ => return Err(err(format!("unknown object code {code}"))),
    })
}

fn difficulty_from_code(code: i32) -> Result<Difficulty, ParseError> {
    Ok(match code {
        0 => Difficulty::Easy,
        1 => Difficulty::Normal,
        2 => Difficulty::Hard,
        3 => Difficulty::Expert,
        4 => Difficulty::Balancer,
        5 => Difficulty::Master,
        _ => return Err(err(format!("unknown difficulty code {code}"))),
    })
}

fn err(msg: impl Into<String>) -> ParseError {
    ParseError(msg.into())
}

fn int(tok: &str, what: &str) -> Result<i32, ParseError> {
    tok.trim()
        .parse()
        .map_err(|_| err(format!("{what}: not a number: {tok:?}")))
}

fn fields<'a>(tok: &'a str, min: usize, what: &str) -> Result<Vec<&'a str>, ParseError> {
    let f: Vec<&str> = tok.split_whitespace().collect();
    if f.len() < min {
        return Err(err(format!("{what}: expected {min} fields in {tok:?}")));
    }
    Ok(f)
}

/// One parsed cell in Java field coordinates, before translation.
struct Cell {
    i1: i32,
    i2: i32,
    fraction: u8,
    object: Object,
    strength: Option<u8>,
    money: i32,
    /// Position of the token that last wrote this cell (legacy; 0 for level codes).
    token: usize,
}

/// Insert a cell; a later token for the same coordinates replaces the earlier one in place.
fn put(cells: &mut Vec<Cell>, cell: Cell) {
    match cells
        .iter_mut()
        .find(|c| (c.i1, c.i2) == (cell.i1, cell.i2))
    {
        Some(slot) => *slot = cell,
        None => cells.push(cell),
    }
}

fn fraction(tok: &str) -> Result<u8, ParseError> {
    u8::try_from(int(tok, "fraction")?).map_err(|_| err(format!("fraction out of range: {tok}")))
}

fn strength(tok: &str) -> Result<u8, ParseError> {
    u8::try_from(int(tok, "strength")?).map_err(|_| err(format!("strength out of range: {tok}")))
}

pub fn parse_level(text: &str, java_index: u32) -> Result<Parsed, ParseError> {
    let text = text.trim();
    if text.contains("antiyoy_level_code") {
        parse_level_code(text, java_index)
    } else {
        parse_legacy(text, java_index)
    }
}

/// Translate to a tight box and build the `LevelData` (name is a placeholder).
/// Returns the data and the `(min i1, min i2)` offset that was subtracted.
fn build(
    cells: &[Cell],
    difficulty: Difficulty,
    fractions_quantity: u8,
    java_index: u32,
    encoding: &str,
) -> Result<(LevelData, (i32, i32)), ParseError> {
    let min1 = cells
        .iter()
        .map(|c| c.i1)
        .min()
        .ok_or_else(|| err("no land"))?;
    let min2 = cells
        .iter()
        .map(|c| c.i2)
        .min()
        .ok_or_else(|| err("no land"))?;
    let max1 = cells.iter().map(|c| c.i1).max().unwrap_or(min1);
    let max2 = cells.iter().map(|c| c.i2).max().unwrap_or(min2);
    let hexes = cells
        .iter()
        .map(|c| LevelHex {
            i1: c.i1 - min1,
            i2: c.i2 - min2,
            fraction: c.fraction,
            object: c.object,
            unit: c.strength.map(|strength| LevelUnit { strength }),
        })
        .collect();
    let data = LevelData {
        name: format!("Level {java_index}"),
        description: None,
        width: max1 - min1 + 1,
        height: max2 - min2 + 1,
        fractions_quantity,
        difficulty,
        fog_of_war: false,
        hexes,
        provinces: Vec::new(),
        source: Some(LevelSource {
            java_index,
            encoding: encoding.to_string(),
            notes: Vec::new(),
        }),
    };
    Ok((data, (min1, min2)))
}

fn notes_mut(data: &mut LevelData) -> &mut Vec<String> {
    &mut data.source.as_mut().expect("source set by build").notes
}

fn parse_legacy(text: &str, java_index: u32) -> Result<Parsed, ParseError> {
    let (header, body) = text
        .split_once('/')
        .ok_or_else(|| err("legacy level: missing '/'"))?;
    let h = fields(header, 4, "legacy header")?;
    let difficulty = difficulty_from_code(int(h[0], "difficulty")?)?;
    let fractions_quantity =
        u8::try_from(int(h[3], "fractions")?).map_err(|_| err("fractions out of range"))?;

    let mut cells: Vec<Cell> = Vec::new();
    let tokens = body.split('#').map(str::trim).filter(|t| !t.is_empty());
    for (token, tok) in tokens.enumerate() {
        let f = fields(tok, 7, "legacy hex")?;
        let unit = int(f[4], "unit")?;
        put(
            &mut cells,
            Cell {
                i1: int(f[0], "i1")?,
                i2: int(f[1], "i2")?,
                fraction: fraction(f[2])?,
                object: object_from_code(int(f[3], "object")?)?,
                strength: if unit > 0 {
                    Some(strength(f[4])?)
                } else {
                    None
                },
                money: int(f[6], "money")?,
                token,
            },
        );
    }

    let (mut data, (min1, min2)) =
        build(&cells, difficulty, fractions_quantity, java_index, "legacy")?;

    // Provinces: connected same-fraction non-neutral groups of two or more hexes (a
    // single hex forms no province in core).
    let groups = province_groups(&cells);
    let mut starts: Vec<ProvinceStart> = Vec::new();
    let mut members: Vec<Vec<usize>> = Vec::new();
    for g in groups {
        // Located at the town (else the first hex); any member identifies the province.
        let rep = g
            .iter()
            .copied()
            .find(|&i| cells[i].object == Object::Town)
            .unwrap_or(g[0]);
        // The money is Java's (docs/decisions.md C2): `GameSaver.activateHexByString`
        // prepends every hex to `activeHexes`, `detectProvinces` seeds each province's
        // flood fill from its first hex in that list, and `recreateMap` gives the
        // province that seed's token: the hex written by the province's last token.
        let seed = *g
            .iter()
            .max_by_key(|&&i| cells[i].token)
            .expect("group of 2+");
        let money = cells[seed].money;
        let start = ProvinceStart {
            i1: cells[rep].i1 - min1,
            i2: cells[rep].i2 - min2,
            money,
        };
        if g.iter().any(|&i| cells[i].money != money) {
            let mut values: Vec<i32> = g.iter().map(|&i| cells[i].money).collect();
            values.sort();
            values.dedup();
            let values: Vec<String> = values.iter().map(i32::to_string).collect();
            let town = g
                .iter()
                .find(|&&i| cells[i].object == Object::Town)
                .map_or("none".to_string(), |&i| cells[i].money.to_string());
            notes_mut(&mut data).push(format!(
                "money_mismatch at ({},{}): {money} from Java's seed hex ({},{}), the last token; town {town}; tokens {}",
                start.i1,
                start.i2,
                cells[seed].i1 - min1,
                cells[seed].i2 - min2,
                values.join("/")
            ));
        }
        starts.push(start);
        members.push(g);
    }

    // Level-pack hooks (applied after loading in Java; legacy levels only).
    for &(_, i1, i2, money) in code_overrides().iter().filter(|o| o.0 == java_index) {
        let found = members
            .iter()
            .position(|g| g.iter().any(|&i| (cells[i].i1, cells[i].i2) == (i1, i2)));
        match found {
            Some(k) => starts[k].money = money,
            None => notes_mut(&mut data).push(format!("override_missed at java ({i1},{i2})")),
        }
    }
    data.provinces = starts;

    let excluded = forced_fog()
        .contains(&java_index)
        .then(|| "fog of war".to_string());
    Ok(Parsed {
        data,
        excluded,
        authored_names: Vec::new(),
    })
}

/// Indices into `cells` of each connected same-fraction non-neutral group of 2+ hexes,
/// in first-hex order, members in discovery order (flood fill over the six `Dir`s).
fn province_groups(cells: &[Cell]) -> Vec<Vec<usize>> {
    let at: BTreeMap<(i32, i32), usize> = cells
        .iter()
        .enumerate()
        .map(|(k, c)| ((c.i1, c.i2), k))
        .collect();
    let mut seen = vec![false; cells.len()];
    let mut out = Vec::new();
    for start in 0..cells.len() {
        if seen[start] || cells[start].fraction == NEUTRAL_FRACTION {
            continue;
        }
        seen[start] = true;
        let mut group = vec![start];
        let mut k = 0;
        while k < group.len() {
            let c = &cells[group[k]];
            k += 1;
            for d in Dir::ALL {
                let (d1, d2) = d.offset();
                if let Some(&n) = at.get(&(c.i1 + d1, c.i2 + d2))
                    && !seen[n]
                    && cells[n].fraction == c.fraction
                {
                    seen[n] = true;
                    group.push(n);
                }
            }
        }
        if group.len() >= 2 {
            out.push(group);
        }
    }
    out
}

/// `#name:value` sections of a level code, in order (`DecodeManager.getSection`
/// without its end-of-string quirk).
fn sections(text: &str) -> Vec<(&str, &str)> {
    text.split('#')
        .filter_map(|s| s.split_once(':'))
        .map(|(k, v)| (k.trim(), v))
        .collect()
}

fn parse_level_code(text: &str, java_index: u32) -> Result<Parsed, ParseError> {
    let secs = sections(text);
    let get = |name: &str| secs.iter().find(|(k, _)| *k == name).map(|(_, v)| *v);

    let general = fields(
        get("general").ok_or_else(|| err("missing general"))?,
        3,
        "general",
    )?;
    let difficulty = difficulty_from_code(int(general[0], "difficulty")?)?;
    let fractions_quantity =
        u8::try_from(int(general[2], "fractions")?).map_err(|_| err("fractions out of range"))?;

    let mut cells: Vec<Cell> = Vec::new();
    for tok in get("land")
        .ok_or_else(|| err("missing land"))?
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let f = fields(tok, 4, "land")?;
        put(
            &mut cells,
            Cell {
                i1: int(f[0], "i1")?,
                i2: int(f[1], "i2")?,
                fraction: fraction(f[2])?,
                object: object_from_code(int(f[3], "object")?)?,
                strength: None,
                money: 0,
                token: 0,
            },
        );
    }
    for tok in get("units")
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        let f = fields(tok, 3, "units")?;
        let (i1, i2) = (int(f[0], "i1")?, int(f[1], "i2")?);
        let cell = cells
            .iter_mut()
            .find(|c| (c.i1, c.i2) == (i1, i2))
            .ok_or_else(|| err(format!("unit off land at ({i1},{i2})")))?;
        cell.strength = Some(strength(f[2])?);
    }

    let (mut data, (min1, min2)) = build(
        &cells,
        difficulty,
        fractions_quantity,
        java_index,
        "level_code",
    )?;

    // editor_info: `color diplomacy fog [locked]`
    let (mut diplomacy, mut fog) = (false, false);
    if let Some(info) = get("editor_info") {
        let f = fields(info, 3, "editor_info")?;
        diplomacy = f[1].eq_ignore_ascii_case("true");
        fog = f[2].eq_ignore_ascii_case("true");
    }
    let goal = get("goal")
        .map(|g| g.split_whitespace().next().unwrap_or("").to_string())
        .filter(|g| !g.is_empty() && g != "def" && g != "destroy_everyone");
    let excluded = if fog {
        Some("fog of war".to_string())
    } else if diplomacy {
        Some("diplomacy".to_string())
    } else {
        goal.map(|g| format!("goal: {g}"))
    };

    if let Some(name) = get("map_name") {
        notes_mut(&mut data).push(format!("map_name: {}", name.trim()));
    }
    if get("real_money").is_some() {
        notes_mut(&mut data).push("real_money_ignored".to_string());
    }

    let mut authored_names = Vec::new();
    if let Some(p) = get("provinces") {
        for tok in p.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            let f: Vec<&str> = tok.split('@').collect();
            if f.len() < 5 {
                return Err(err(format!("provinces: expected 5 fields in {tok:?}")));
            }
            authored_names.push((
                int(f[0], "i1")? - min1,
                int(f[1], "i2")? - min2,
                f[3].to_string(),
                int(f[4], "money")?,
            ));
        }
    }

    Ok(Parsed {
        data,
        excluded,
        authored_names,
    })
}

/// Every `case N:` whose next statement is `return "…";` with a string other than
/// `"-"`, in file order. The `setProvinceMoney` switch in `LevelPack4/5/6` has no
/// `return`, so it yields nothing.
pub fn extract_levels(pack_source: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut rest = pack_source;
    while let Some(p) = rest.find("case ") {
        rest = &rest[p + 5..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let Ok(n) = rest[..digits].parse::<u32>() else {
            continue;
        };
        let Some(after) = rest[digits..].trim_start().strip_prefix(':') else {
            continue;
        };
        let Some(after) = after.trim_start().strip_prefix("return") else {
            continue;
        };
        let Some(after) = after.trim_start().strip_prefix('"') else {
            continue;
        };
        let Some(close) = after.find('"') else {
            continue;
        };
        let s = &after[..close];
        if s != "-" {
            out.push((n, s.to_string()));
        }
    }
    out
}

/// `setProvinceMoney` calls from `LevelPack4/5/6.onLevelLoaded`:
/// `(java_index, i1, i2, money)` in Java field coordinates.
pub fn code_overrides() -> &'static [(u32, i32, i32, i32)] {
    &[
        (96, 13, 9, 120),
        (97, 23, 10, 0),
        (97, 21, 12, 0),
        (98, 7, 21, 500),
        (101, 16, 14, 100),
        (103, 21, 13, 250),
        (104, 22, 12, 450),
        (105, 21, 15, 150),
        (110, 29, 12, 60),
    ]
}

/// Levels `applySpecialParameters` forces to fog of war.
pub fn forced_fog() -> &'static [u32] {
    &[100, 108]
}

/// `CampaignLevelFactory` tier constants (`NORMAL_LEVELS_START` 9, `HARD` 24, `EXPERT` 60).
pub fn tier(java_index: u32) -> Tier {
    match java_index {
        0..9 => Tier::Easy,
        9..24 => Tier::Normal,
        24..60 => Tier::Hard,
        _ => Tier::Expert,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY: &str = "0 4 1 7/21 13 7 0 0 0 10#21 14 1 4 0 0 10#20 14 1 0 0 0 10#21 15 1 0 2 1 10#18 17 1 2 0 0 10";

    fn has(p: &Parsed, hex: (i32, i32)) -> &LevelHex {
        p.data.hexes.iter().find(|h| (h.i1, h.i2) == hex).unwrap()
    }

    #[test]
    fn legacy_basic() {
        let p = parse_level(LEGACY, 3).unwrap();
        let d = &p.data;
        assert_eq!(d.hexes.len(), 5);
        // min i1 = 18, min i2 = 13
        assert_eq!((d.width, d.height), (4, 5));
        assert_eq!(has(&p, (3, 1)).object, Object::Tower);
        assert_eq!(has(&p, (3, 2)).unit, Some(LevelUnit { strength: 2 }));
        assert_eq!(has(&p, (0, 4)).object, Object::Palm);
        assert_eq!(d.difficulty, Difficulty::Easy);
        assert_eq!(d.fractions_quantity, 7);
        assert!(!d.fog_of_war);
        assert_eq!(p.excluded, None);
        // (3,0) neutral; fraction 1 hexes (3,1),(2,1),(3,2) connected; (0,4) is a lone
        // hex (no province in core)
        assert_eq!(d.provinces.len(), 1);
        assert!(d.provinces.contains(&ProvinceStart {
            i1: 3,
            i2: 1,
            money: 10
        }));
        let src = d.source.as_ref().unwrap();
        assert_eq!((src.java_index, src.encoding.as_str()), (3, "legacy"));
        assert!(src.notes.is_empty());
    }

    #[test]
    fn legacy_money_mismatch() {
        // Fraction 1: first token 30, the town 10 in the middle, last token 25. Java's
        // `recreateMap` seeds the province from its last token, so 25 (not the town's 10,
        // not the first token's 30).
        let s = "1 4 1 3/5 5 1 0 0 0 30#5 6 1 3 0 0 10#5 7 1 0 0 0 25#9 9 2 3 0 0 10";
        let p = parse_level(s, 1).unwrap();
        let notes = &p.data.source.as_ref().unwrap().notes;
        assert_eq!(
            notes,
            &[
                "money_mismatch at (0,1): 25 from Java's seed hex (0,2), the last token; town 10; tokens 10/25/30"
                    .to_string()
            ]
        );
        assert_eq!(
            p.data.provinces,
            vec![ProvinceStart {
                i1: 0,
                i2: 1,
                money: 25
            }]
        );
        assert_eq!(p.data.difficulty, Difficulty::Normal);
    }

    #[test]
    fn legacy_money_follows_the_latest_token_of_a_rewritten_hex() {
        // (5,5) is written again by the last token: Java prepends it again, so it seeds.
        let s = "1 4 1 3/5 5 1 0 0 0 30#5 6 1 3 0 0 10#5 7 1 0 0 0 25#5 5 1 0 0 0 40";
        let p = parse_level(s, 1).unwrap();
        assert_eq!(p.data.provinces[0].money, 40);
    }

    #[test]
    fn legacy_later_token_replaces_earlier() {
        let p = parse_level("0 4 1 3/5 5 1 0 0 0 10#5 5 2 3 0 0 10", 1).unwrap();
        assert_eq!(p.data.hexes.len(), 1);
        assert_eq!(p.data.hexes[0].fraction, 2);
    }

    const CODE: &str = "antiyoy_level_code#level_size:4#general:4 1 3#map_name:x#editor_info:1 false false #land:10 20 0 3,11 20 7 0#units:10 20 2 false,#";

    #[test]
    fn level_code_basic() {
        let p = parse_level(CODE, 96).unwrap();
        let d = &p.data;
        assert_eq!(d.difficulty, Difficulty::Balancer);
        assert_eq!(d.fractions_quantity, 3);
        assert_eq!((d.width, d.height), (2, 1));
        assert_eq!(has(&p, (0, 0)).object, Object::Town);
        assert_eq!(has(&p, (0, 0)).unit, Some(LevelUnit { strength: 2 }));
        assert!(d.provinces.is_empty());
        assert_eq!(p.excluded, None);
        let src = d.source.as_ref().unwrap();
        assert_eq!(src.encoding, "level_code");
        assert!(src.notes.contains(&"map_name: x".to_string()));
    }

    #[test]
    fn level_code_exclusions_and_notes() {
        let fog = CODE.replace("1 false false ", "1 false true ");
        assert_eq!(
            parse_level(&fog, 1).unwrap().excluded.as_deref(),
            Some("fog of war")
        );
        let dip = CODE.replace("1 false false ", "1 true false 1");
        assert_eq!(
            parse_level(&dip, 1).unwrap().excluded.as_deref(),
            Some("diplomacy")
        );
        let goal = format!("{CODE}goal:destroy_target_kingdom 4");
        assert_eq!(
            parse_level(&goal, 1).unwrap().excluded.as_deref(),
            Some("goal: destroy_target_kingdom")
        );
        let ok = format!("{CODE}goal:destroy_everyone 0#");
        assert_eq!(parse_level(&ok, 1).unwrap().excluded, None);
        let rm = format!("{CODE}real_money:1 1 50");
        let p = parse_level(&rm, 1).unwrap();
        assert!(
            p.data
                .source
                .unwrap()
                .notes
                .contains(&"real_money_ignored".to_string())
        );
    }

    #[test]
    fn level_code_provinces_recorded_only() {
        let s = format!("{CODE}provinces:10@20@25@Name@50,");
        let p = parse_level(&s, 1).unwrap();
        assert_eq!(p.authored_names, vec![(0, 0, "Name".to_string(), 50)]);
        assert!(p.data.provinces.is_empty());
    }

    #[test]
    fn extract_levels_skips_default_and_money_switch() {
        let src = r#"
            switch (index) {
                default:
                    return "-";
                case 8:
                    return "0 1 1 2/1 1 1 3 0 0 10";
                case 9:
                    return "-";
            }
            switch (index) {
                case 8:
                    setProvinceMoney(1, 2, 3);
                    break;
            }"#;
        assert_eq!(
            extract_levels(src),
            vec![(8, "0 1 1 2/1 1 1 3 0 0 10".to_string())]
        );
    }

    #[test]
    fn overrides_change_exactly_one_province() {
        // Java (13,9) is in the fraction-1 province; the fraction-2 one is untouched.
        let s = "4 4 1 7/13 9 1 3 0 0 10#13 10 1 0 0 0 10#20 20 2 3 0 0 10#20 21 2 0 0 0 10";
        let base = parse_level(s, 1).unwrap();
        let p = parse_level(s, 96).unwrap();
        assert_eq!(base.data.provinces.len(), 2);
        let changed: Vec<_> = p
            .data
            .provinces
            .iter()
            .zip(&base.data.provinces)
            .filter(|(a, b)| a != b)
            .collect();
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].0.money, 120);
        assert_eq!(code_overrides().len(), 9);
    }

    #[test]
    fn forced_fog_excludes() {
        let p = parse_level(LEGACY, 100).unwrap();
        assert_eq!(p.excluded.as_deref(), Some("fog of war"));
        assert_eq!(forced_fog(), &[100, 108]);
    }

    #[test]
    fn tiers() {
        assert_eq!(tier(8), Tier::Easy);
        assert_eq!(tier(9), Tier::Normal);
        assert_eq!(tier(23), Tier::Normal);
        assert_eq!(tier(24), Tier::Hard);
        assert_eq!(tier(59), Tier::Hard);
        assert_eq!(tier(60), Tier::Expert);
        assert_eq!(serde_json::to_string(&Tier::Expert).unwrap(), "\"expert\"");
    }
}
