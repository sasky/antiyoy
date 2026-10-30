//! Income, upkeep and farm pricing (economy.allium). Pure getters only; the rules
//! that change money live in `turns` (income, bankruptcy) and `apply` (spending,
//! tree-cut reward).

use crate::hex::{Field, Hex, Object};
use crate::province::Province;
use crate::rules::{
    FARM_COST_INCREMENT, FARM_INCOME, PRICE_FARM, TAX_STRONG_TOWER, TAX_TOWER, unit_tax,
};

/// Trees yield 0, farms 5 (4 + 1 base), everything else 1.
pub fn hex_income(hex: &Hex) -> i32 {
    if hex.contains_tree() {
        0
    } else if hex.object == Object::Farm {
        FARM_INCOME + 1
    } else {
        1
    }
}

/// Upkeep for what stands on a hex: the unit if any, else a tower.
pub fn hex_tax(hex: &Hex) -> i32 {
    if let Some(u) = hex.unit {
        return unit_tax(u.strength);
    }
    match hex.object {
        Object::Tower => TAX_TOWER,
        Object::StrongTower => TAX_STRONG_TOWER,
        _ => 0,
    }
}

pub fn province_income(field: &Field, p: &Province) -> i32 {
    p.hexes.iter().map(|&c| hex_income(field.hex(c))).sum()
}

pub fn province_taxes(field: &Field, p: &Province) -> i32 {
    p.hexes.iter().map(|&c| hex_tax(field.hex(c))).sum()
}

pub fn province_profit(field: &Field, p: &Province) -> i32 {
    province_income(field, p) - province_taxes(field, p)
}

pub fn count_farms(field: &Field, p: &Province) -> usize {
    p.hexes
        .iter()
        .filter(|&&c| field.hex(c).object == Object::Farm)
        .count()
}

/// Farm price: 12 + 2 per farm already in the province.
pub fn current_farm_cost(field: &Field, p: &Province) -> i32 {
    PRICE_FARM + count_farms(field, p) as i32 * FARM_COST_INCREMENT
}

#[cfg(test)]
mod tests {
    //! Ported from the former TS port's economy.test.ts (same cases, same expectations).
    //! TS builds free-standing hexes at (0,0), (1,0), …; here they live in a field.
    use super::*;
    use crate::hex::{Coord, Unit};
    use crate::rules::NEUTRAL_FRACTION;

    fn hex() -> Hex {
        Hex::new(Coord::new(0, 0), true, NEUTRAL_FRACTION)
    }
    fn with(object: Object) -> Hex {
        let mut h = hex();
        h.object = object;
        h
    }
    fn with_unit(strength: u8) -> Hex {
        let mut h = hex();
        h.unit = Some(Unit::new(strength, true));
        h
    }
    /// A field with `n` land hexes at (0,0)…(n-1,0) and a province over them.
    fn province(n: i32) -> (Field, Province) {
        let field = Field::filled(n.max(1), 1, true, 0);
        let p = Province::new(0, 0, (0..n).map(|i| Coord::new(i, 0)).collect(), 10);
        (field, p)
    }

    // Hex income
    #[test]
    fn empty_hex_yields_1() {
        assert_eq!(hex_income(&hex()), 1);
    }
    #[test]
    fn pine_tree_yields_0() {
        assert_eq!(hex_income(&with(Object::Pine)), 0);
    }
    #[test]
    fn palm_tree_yields_0() {
        assert_eq!(hex_income(&with(Object::Palm)), 0);
    }
    #[test]
    fn farm_yields_5() {
        assert_eq!(hex_income(&with(Object::Farm)), 5);
    }
    #[test]
    fn tower_yields_1() {
        assert_eq!(hex_income(&with(Object::Tower)), 1);
    }
    #[test]
    fn town_yields_1() {
        assert_eq!(hex_income(&with(Object::Town)), 1);
    }

    // Hex tax
    #[test]
    fn empty_hex_no_tax() {
        assert_eq!(hex_tax(&hex()), 0);
    }
    #[test]
    fn tower_tax_1() {
        assert_eq!(hex_tax(&with(Object::Tower)), 1);
    }
    #[test]
    fn strong_tower_tax_6() {
        assert_eq!(hex_tax(&with(Object::StrongTower)), 6);
    }
    #[test]
    fn hex_with_peasant_tax_2() {
        assert_eq!(hex_tax(&with_unit(1)), 2);
    }
    #[test]
    fn hex_with_spearman_tax_6() {
        assert_eq!(hex_tax(&with_unit(2)), 6);
    }
    #[test]
    fn hex_with_baron_tax_18() {
        assert_eq!(hex_tax(&with_unit(3)), 18);
    }
    #[test]
    fn hex_with_knight_tax_36() {
        assert_eq!(hex_tax(&with_unit(4)), 36);
    }
    #[test]
    fn farm_has_no_tax() {
        assert_eq!(hex_tax(&with(Object::Farm)), 0);
    }

    // Unit tax
    #[test]
    fn unit_tax_strength_1_is_2() {
        assert_eq!(unit_tax(1), 2);
    }
    #[test]
    fn unit_tax_strength_2_is_6() {
        assert_eq!(unit_tax(2), 6);
    }
    #[test]
    fn unit_tax_strength_3_is_18() {
        assert_eq!(unit_tax(3), 18);
    }
    #[test]
    fn unit_tax_strength_4_is_36() {
        assert_eq!(unit_tax(4), 36);
    }
    #[test]
    fn unit_tax_invalid_strength_is_0() {
        assert_eq!(unit_tax(0), 0);
    }

    // Province income / tax / profit
    #[test]
    fn province_with_3_empty_hexes_has_income_3() {
        let (f, p) = province(3);
        assert_eq!(province_income(&f, &p), 3);
    }

    #[test]
    fn province_with_farm_has_income_6() {
        let (mut f, p) = province(2);
        f.hex_mut(Coord::new(1, 0)).object = Object::Farm;
        assert_eq!(province_income(&f, &p), 6);
    }

    #[test]
    fn province_with_tree_has_reduced_income() {
        let (mut f, p) = province(2);
        f.hex_mut(Coord::new(1, 0)).object = Object::Pine;
        assert_eq!(province_income(&f, &p), 1);
    }

    #[test]
    fn province_taxes_from_tower() {
        let (mut f, p) = province(2);
        f.hex_mut(Coord::new(1, 0)).object = Object::Tower;
        assert_eq!(province_taxes(&f, &p), 1);
    }

    #[test]
    fn province_taxes_from_unit() {
        let (mut f, p) = province(2);
        f.hex_mut(Coord::new(1, 0)).unit = Some(Unit::new(2, true));
        assert_eq!(province_taxes(&f, &p), 6);
    }

    #[test]
    fn profit_is_income_minus_taxes() {
        let (mut f, p) = province(3);
        f.hex_mut(Coord::new(2, 0)).object = Object::Farm;
        f.hex_mut(Coord::new(0, 0)).unit = Some(Unit::new(1, true));
        assert_eq!(province_profit(&f, &p), 5);
    }

    #[test]
    fn negative_profit() {
        let (mut f, p) = province(2);
        f.hex_mut(Coord::new(0, 0)).unit = Some(Unit::new(4, true));
        assert_eq!(province_profit(&f, &p), -34);
    }

    // Farm cost escalation
    #[test]
    fn zero_farms_cost_12() {
        let (f, p) = province(2);
        assert_eq!(current_farm_cost(&f, &p), 12);
    }

    #[test]
    fn one_farm_cost_14() {
        let (mut f, p) = province(2);
        f.hex_mut(Coord::new(0, 0)).object = Object::Farm;
        assert_eq!(current_farm_cost(&f, &p), 14);
    }

    #[test]
    fn three_farms_cost_18() {
        let (mut f, p) = province(4);
        for i in 0..3 {
            f.hex_mut(Coord::new(i, 0)).object = Object::Farm;
        }
        assert_eq!(current_farm_cost(&f, &p), 18);
    }

    #[test]
    fn count_farms_counts_correctly() {
        let (mut f, p) = province(3);
        f.hex_mut(Coord::new(0, 0)).object = Object::Farm;
        f.hex_mut(Coord::new(2, 0)).object = Object::Farm;
        assert_eq!(count_farms(&f, &p), 2);
    }
}
