//! Defense and attack resolution (combat.allium), Generic ruleset.

use crate::hex::{Coord, Field, Object};
use crate::rules::{
    DEFENSE_STRONG_TOWER, DEFENSE_TOWER, DEFENSE_TOWN, KNIGHT_ALWAYS_WINS, MAX_STRENGTH,
};

/// Defense value of the building on a hex (0 for none, trees, graves, farms).
pub fn building_defense(object: Object) -> u8 {
    match object {
        Object::Town => DEFENSE_TOWN,
        Object::Tower => DEFENSE_TOWER,
        Object::StrongTower => DEFENSE_STRONG_TOWER,
        _ => 0,
    }
}

/// Defense number of `target`: the max of its own unit and building, and the units
/// and buildings on adjacent land of the same fraction. A unit standing at `ignore`
/// (the attacker) contributes nothing.
pub fn defense_number(field: &Field, target: Coord, ignore: Option<Coord>) -> u8 {
    let hex = field.hex(target);
    let unit_def = |c: Coord, u: Option<crate::hex::Unit>| match u {
        Some(u) if Some(c) != ignore => u.strength,
        _ => 0,
    };
    let mut defense = building_defense(hex.object).max(unit_def(target, hex.unit));
    for n in field.adjacent(target) {
        if n.active && n.fraction == hex.fraction {
            defense = defense
                .max(building_defense(n.object))
                .max(unit_def(n.coord, n.unit));
        }
    }
    defense
}

/// Can a unit of `strength` take `target`? Strength must beat the defense number,
/// except a knight always wins. `attacker` is the attacking unit's hex, if any.
pub fn can_unit_attack_hex(
    field: &Field,
    strength: u8,
    target: Coord,
    attacker: Option<Coord>,
) -> bool {
    if KNIGHT_ALWAYS_WINS && strength == MAX_STRENGTH {
        return true;
    }
    strength > defense_number(field, target, attacker)
}

#[cfg(test)]
mod tests {
    //! Ported from the former TS port's combat.test.ts (same cases, same expectations).
    use super::*;
    use crate::hex::Unit;
    use crate::rules::NEUTRAL_FRACTION;

    fn create_field(w: i32, h: i32) -> Field {
        Field::filled(w, h, true, 0)
    }
    fn c(i1: i32, i2: i32) -> Coord {
        Coord::new(i1, i2)
    }
    fn place_unit(f: &mut Field, at: Coord, strength: u8) {
        f.hex_mut(at).unit = Some(Unit::new(strength, true));
    }
    fn set_neighbours_fraction(f: &mut Field, at: Coord, fraction: u8) {
        let ns: Vec<Coord> = f.adjacent(at).map(|h| h.coord).collect();
        for n in ns {
            f.hex_mut(n).fraction = fraction;
        }
    }

    // Building defense
    #[test]
    fn town_has_defense_1() {
        assert_eq!(building_defense(Object::Town), 1);
    }
    #[test]
    fn tower_has_defense_2() {
        assert_eq!(building_defense(Object::Tower), 2);
    }
    #[test]
    fn strong_tower_has_defense_3() {
        assert_eq!(building_defense(Object::StrongTower), 3);
    }
    #[test]
    fn empty_hex_has_defense_0() {
        assert_eq!(building_defense(Object::None), 0);
    }
    #[test]
    fn tree_has_defense_0() {
        assert_eq!(building_defense(Object::Pine), 0);
    }

    // Defense number
    #[test]
    fn empty_hex_with_no_neighbours_has_defense_0() {
        let mut f = create_field(5, 5);
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        assert_eq!(defense_number(&f, c(2, 2), None), 0);
    }

    #[test]
    fn hex_with_unit_uses_unit_strength() {
        let mut f = create_field(5, 5);
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        place_unit(&mut f, c(2, 2), 3);
        assert_eq!(defense_number(&f, c(2, 2), None), 3);
    }

    #[test]
    fn hex_with_tower_uses_tower_defense() {
        let mut f = create_field(5, 5);
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        f.hex_mut(c(2, 2)).object = Object::Tower;
        assert_eq!(defense_number(&f, c(2, 2), None), 2);
    }

    #[test]
    fn takes_max_of_unit_and_building() {
        let mut f = create_field(5, 5);
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        f.hex_mut(c(2, 2)).object = Object::Town;
        place_unit(&mut f, c(2, 2), 2);
        assert_eq!(defense_number(&f, c(2, 2), None), 2);
    }

    #[test]
    fn adjacent_friendly_unit_projects_defense() {
        let mut f = create_field(5, 5);
        place_unit(&mut f, c(3, 2), 3);
        assert_eq!(defense_number(&f, c(2, 2), None), 3);
    }

    #[test]
    fn adjacent_friendly_tower_projects_defense() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(3, 2)).object = Object::StrongTower;
        assert_eq!(defense_number(&f, c(2, 2), None), 3);
    }

    #[test]
    fn adjacent_enemy_does_not_project_defense() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(3, 2)).fraction = 1;
        place_unit(&mut f, c(3, 2), 4);
        assert_eq!(defense_number(&f, c(2, 2), None), 0);
    }

    #[test]
    fn ignore_unit_excludes_attacker_from_adjacent_defense() {
        let mut f = create_field(5, 5);
        place_unit(&mut f, c(3, 2), 3);
        assert_eq!(defense_number(&f, c(2, 2), Some(c(3, 2))), 0);
    }

    #[test]
    fn defense_is_max_across_all_sources() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).object = Object::Town;
        place_unit(&mut f, c(3, 2), 2);
        f.hex_mut(c(1, 2)).object = Object::StrongTower;
        assert_eq!(defense_number(&f, c(2, 2), None), 3);
    }

    // Attack resolution
    #[test]
    fn strength_2_can_attack_defense_1() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).fraction = 1;
        f.hex_mut(c(2, 2)).object = Object::Town;
        set_neighbours_fraction(&mut f, c(2, 2), 0);
        assert!(can_unit_attack_hex(&f, 2, c(2, 2), None));
    }

    #[test]
    fn strength_1_cannot_attack_defense_1() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).fraction = 1;
        f.hex_mut(c(2, 2)).object = Object::Town;
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        assert!(!can_unit_attack_hex(&f, 1, c(2, 2), None));
    }

    #[test]
    fn strength_2_cannot_attack_defense_2() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).fraction = 1;
        f.hex_mut(c(2, 2)).object = Object::Tower;
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        assert!(!can_unit_attack_hex(&f, 2, c(2, 2), None));
    }

    #[test]
    fn knight_always_wins_regardless_of_defense() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).fraction = 1;
        f.hex_mut(c(2, 2)).object = Object::StrongTower;
        place_unit(&mut f, c(2, 2), 4);
        assert!(can_unit_attack_hex(&f, 4, c(2, 2), None));
    }

    #[test]
    fn strength_3_cannot_attack_hex_defended_by_knight() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).fraction = 1;
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        place_unit(&mut f, c(2, 2), 4);
        assert!(!can_unit_attack_hex(&f, 3, c(2, 2), None));
    }

    #[test]
    fn empty_undefended_hex_can_be_attacked_by_peasant() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).fraction = 1;
        set_neighbours_fraction(&mut f, c(2, 2), 1);
        assert!(can_unit_attack_hex(&f, 1, c(2, 2), None));
    }

    // Spec-derived extras
    #[test]
    fn neutral_land_is_undefended() {
        let f = Field::filled(5, 5, true, NEUTRAL_FRACTION);
        assert_eq!(defense_number(&f, c(2, 2), None), 0);
    }

    #[test]
    fn tower_projects_to_neighbours_so_spearman_cannot_take_them() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(3, 2)).object = Object::Tower;
        assert!(!can_unit_attack_hex(&f, 2, c(2, 2), None));
        assert!(can_unit_attack_hex(&f, 3, c(2, 2), None));
    }

    #[test]
    fn only_knight_beats_strong_tower() {
        let mut f = create_field(5, 5);
        f.hex_mut(c(2, 2)).object = Object::StrongTower;
        assert!(!can_unit_attack_hex(&f, 3, c(2, 2), None));
        assert!(can_unit_attack_hex(&f, 4, c(2, 2), None));
    }
}
