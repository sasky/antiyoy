//! Towers, strong towers, farms and planted trees (buildings.allium).

use crate::command::{Event, RuleError, own_province_hex, pay};
use crate::economy::current_farm_cost;
use crate::hex::{Coord, Object};
use crate::rules::{PRICE_STRONG_TOWER, PRICE_TOWER, PRICE_TREE};
use crate::state::State;

/// Price of `object` for the province containing `at` (farms escalate per province).
pub fn price(state: &State, at: Coord, object: Object) -> Option<i32> {
    match object {
        Object::Tower => Some(PRICE_TOWER),
        Object::StrongTower => Some(PRICE_STRONG_TOWER),
        Object::Farm => state
            .province_at(at)
            .map(|p| current_farm_cost(&state.field, p)),
        Object::Pine | Object::Palm => Some(PRICE_TREE),
        _ => None,
    }
}

/// Validate building `object` (Tower, StrongTower or Farm) on `at`; returns the
/// province index and the cost.
pub fn check_build(state: &State, at: Coord, object: Object) -> Result<(usize, i32), RuleError> {
    let province = own_province_hex(state, at)?;
    let hex = state.field.hex(at);
    // buildings.allium BuildStrongTower: a strong tower may replace a tower (R19).
    let upgrade =
        object == Object::StrongTower && hex.object == Object::Tower && hex.unit.is_none();
    if !hex.is_free() && !upgrade {
        return Err(RuleError::HexNotFree(at));
    }
    if object == Object::Farm {
        let fraction = state.field.hex(at).fraction;
        let supported = state
            .field
            .adjacent(at)
            .any(|n| n.fraction == fraction && matches!(n.object, Object::Town | Object::Farm));
        if !supported {
            return Err(RuleError::FarmNeedsTownOrFarm(at));
        }
    }
    let cost = price(state, at, object).expect("buildable object");
    let money = state.provinces[province].money;
    if money < cost {
        return Err(RuleError::NotEnoughMoney { cost, money });
    }
    Ok((province, cost))
}

pub(crate) fn build(state: &mut State, at: Coord, object: Object) -> Result<Vec<Event>, RuleError> {
    let (province, cost) = check_build(state, at, object)?;
    pay(state, province, cost)?;
    state.field.hex_mut(at).object = object;
    Ok(vec![Event::Built { at, object, cost }])
}

/// The tree a hex would get: palm next to water, pine inland.
pub fn tree_for(state: &State, at: Coord) -> Object {
    if state.field.is_near_water(at) {
        Object::Palm
    } else {
        Object::Pine
    }
}

/// Validate planting a tree on `at`; returns the paying province's index.
pub fn check_plant(state: &State, at: Coord) -> Result<usize, RuleError> {
    let province = own_province_hex(state, at)?;
    if !state.field.hex(at).is_free() {
        return Err(RuleError::HexNotFree(at));
    }
    let money = state.provinces[province].money;
    if money < PRICE_TREE {
        return Err(RuleError::NotEnoughMoney {
            cost: PRICE_TREE,
            money,
        });
    }
    Ok(province)
}

pub(crate) fn plant_tree(state: &mut State, at: Coord) -> Result<Vec<Event>, RuleError> {
    let province = check_plant(state, at)?;
    pay(state, province, PRICE_TREE)?;
    let object = tree_for(state, at);
    state.field.hex_mut(at).object = object;
    Ok(vec![Event::Built {
        at,
        object,
        cost: PRICE_TREE,
    }])
}
