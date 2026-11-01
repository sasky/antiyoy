//! Tests for the rules the TS port never implemented, written from the specs.
//! Each test names the spec rule it covers.

use antiyoy_core::rules::*;
use antiyoy_core::turns::{end_turn, next_turn, turn_start};
use antiyoy_core::units::MoveKind;
use antiyoy_core::{
    Command, Coord, DeathCause, Event, Field, GameStatus, Object, RuleError, State, UndoStack,
    Unit, apply, invariants, legal_commands, legal_moves, new_state, reachable_hexes, start,
};

const N: u8 = NEUTRAL_FRACTION;

fn c(i1: i32, i2: i32) -> Coord {
    Coord::new(i1, i2)
}

/// Board builder: a `w × h` field of neutral land with the listed hexes owned.
struct Board {
    field: Field,
    q: u8,
}

impl Board {
    fn new(w: i32, h: i32) -> Self {
        Self {
            field: Field::filled(w, h, true, N),
            q: 2,
        }
    }
    fn own(mut self, fraction: u8, hexes: &[(i32, i32)]) -> Self {
        for &(a, b) in hexes {
            self.field.hex_mut(c(a, b)).fraction = fraction;
        }
        self
    }
    fn obj(mut self, at: (i32, i32), o: Object) -> Self {
        self.field.hex_mut(c(at.0, at.1)).object = o;
        self
    }
    fn unit(mut self, at: (i32, i32), strength: u8, ready: bool) -> Self {
        self.field.hex_mut(c(at.0, at.1)).unit = Some(Unit::new(strength, ready));
        self
    }
    fn water(mut self, at: (i32, i32)) -> Self {
        self.field.hex_mut(c(at.0, at.1)).active = false;
        self
    }
    fn fractions(mut self, q: u8) -> Self {
        self.q = q;
        self
    }
    fn state(self) -> State {
        let s = new_state(self.field, self.q, 1);
        invariants::check(&s).expect("test board is valid");
        s
    }
}

fn money_at(s: &State, at: Coord) -> i32 {
    s.province_at(at).expect("province").money
}

fn set_money(s: &mut State, at: Coord, money: i32) {
    let i = s.province_index_at(at).expect("province");
    s.provinces[i].money = money;
}

fn ok(s: &mut State, cmd: Command) -> Vec<Event> {
    let events = apply(s, cmd).unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    invariants::check(s).unwrap_or_else(|v| panic!("after {cmd:?}: {v:?}"));
    events
}

/// Fraction 0 owns column i2 = 2 from i1 = 0..len, town at the start.
fn strip(len: i32) -> Board {
    let hexes: Vec<(i32, i32)> = (0..len).map(|i| (i, 2)).collect();
    Board::new(10, 5).own(0, &hexes).obj((0, 2), Object::Town)
}

// ---------------------------------------------------------------- units.allium

#[test]
fn reachable_hexes_bfs_stops_at_move_limit() {
    // UnitMoves / reachable_hexes: up to MOVE_LIMIT (4) friendly hops.
    let s = strip(8).unit((1, 2), 1, true).state();
    let zone = reachable_hexes(&s, c(1, 2));
    assert!(zone.contains(&c(5, 2)), "4 hops away");
    assert!(!zone.contains(&c(6, 2)), "5 hops away");
    assert!(!zone.contains(&c(1, 2)), "own hex excluded");
}

#[test]
fn reachable_hexes_end_at_one_enemy_hex() {
    // Can enter ONE enemy hex at the end; cannot pass through enemy hexes.
    let s = strip(3)
        .own(1, &[(3, 2), (4, 2)])
        .obj((4, 2), Object::Town)
        .unit((2, 2), 2, true)
        .state();
    let zone = reachable_hexes(&s, c(2, 2));
    assert!(zone.contains(&c(3, 2)), "adjacent enemy hex");
    assert!(!zone.contains(&c(5, 2)), "nothing beyond the enemy hex");
}

#[test]
fn unit_cannot_attack_hex_it_cannot_beat() {
    // combat UnitAttacks: strength must exceed the defense number.
    let s = strip(3)
        .own(1, &[(3, 2), (4, 2)])
        .obj((4, 2), Object::Tower)
        .unit((2, 2), 2, true)
        .state();
    assert!(!reachable_hexes(&s, c(2, 2)).contains(&c(3, 2)));
    let mut s = s;
    let err = apply(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    )
    .unwrap_err();
    assert_eq!(
        err,
        RuleError::TooWeak {
            strength: 2,
            defense: 2
        }
    );
}

#[test]
fn move_spends_the_unit() {
    let mut s = strip(4).unit((1, 2), 1, true).state();
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(1, 2),
            to: c(3, 2),
        },
    );
    assert_eq!(
        ev[0],
        Event::UnitMoved {
            from: c(1, 2),
            to: c(3, 2)
        }
    );
    assert_eq!(s.field.hex(c(3, 2)).unit, Some(Unit::new(1, false)));
    assert!(s.field.hex(c(1, 2)).unit.is_none());
    let err = apply(
        &mut s,
        Command::Move {
            from: c(3, 2),
            to: c(2, 2),
        },
    )
    .unwrap_err();
    assert_eq!(err, RuleError::UnitNotReady(c(3, 2)));
}

#[test]
fn move_requires_ready_own_unit_and_a_different_hex() {
    let mut s = strip(4)
        .unit((1, 2), 1, false)
        .own(1, &[(1, 0), (2, 0)])
        .unit((1, 0), 1, true)
        .state();
    assert_eq!(
        apply(
            &mut s,
            Command::Move {
                from: c(1, 2),
                to: c(2, 2)
            }
        ),
        Err(RuleError::UnitNotReady(c(1, 2)))
    );
    assert_eq!(
        apply(
            &mut s,
            Command::Move {
                from: c(1, 0),
                to: c(2, 0)
            }
        ),
        Err(RuleError::NotYourUnit(c(1, 0)))
    );
    assert_eq!(
        apply(
            &mut s,
            Command::Move {
                from: c(3, 2),
                to: c(2, 2)
            }
        ),
        Err(RuleError::NoUnit(c(3, 2)))
    );
}

#[test]
fn cannot_move_onto_own_building() {
    let mut s = strip(4)
        .obj((2, 2), Object::Farm)
        .unit((1, 2), 1, true)
        .state();
    assert_eq!(
        apply(
            &mut s,
            Command::Move {
                from: c(1, 2),
                to: c(2, 2)
            }
        ),
        Err(RuleError::BuildingInTheWay(c(2, 2)))
    );
    assert_eq!(
        apply(
            &mut s,
            Command::Move {
                from: c(1, 2),
                to: c(0, 2)
            }
        ),
        Err(RuleError::BuildingInTheWay(c(0, 2)))
    );
    // …but can pass through it.
    assert!(
        legal_moves(&s, c(1, 2))
            .iter()
            .any(|&(to, _)| to == c(3, 2))
    );
}

#[test]
fn moving_onto_a_tree_cuts_it_for_a_reward() {
    // UnitMoves tree cutting + economy TreeCutReward.
    let mut s = strip(4)
        .obj((2, 2), Object::Pine)
        .unit((1, 2), 1, true)
        .state();
    let before = money_at(&s, c(0, 2));
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(1, 2),
            to: c(2, 2),
        },
    );
    assert!(ev.contains(&Event::TreeCut {
        at: c(2, 2),
        reward: TREE_CUT_REWARD
    }));
    assert_eq!(s.field.hex(c(2, 2)).object, Object::None);
    assert_eq!(money_at(&s, c(0, 2)), before + 3);
}

#[test]
fn moving_onto_a_grave_clears_it() {
    let mut s = strip(4)
        .obj((2, 2), Object::Grave)
        .unit((1, 2), 1, true)
        .state();
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(1, 2),
            to: c(2, 2),
        },
    );
    assert!(ev.contains(&Event::GraveCleared { at: c(2, 2) }));
    assert_eq!(s.field.hex(c(2, 2)).object, Object::None);
}

#[test]
fn merging_adds_strength_and_is_ready_only_if_both_were() {
    // UnitsMerge.
    let mut s = strip(5)
        .unit((1, 2), 1, true)
        .unit((2, 2), 2, true)
        .unit((3, 2), 1, true)
        .unit((4, 2), 1, false)
        .state();
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(1, 2),
            to: c(2, 2),
        },
    );
    assert!(ev.contains(&Event::UnitsMerged {
        at: c(2, 2),
        strength: 3,
        ready: true
    }));
    assert_eq!(s.field.hex(c(2, 2)).unit, Some(Unit::new(3, true)));
    ok(
        &mut s,
        Command::Move {
            from: c(3, 2),
            to: c(4, 2),
        },
    );
    assert_eq!(s.field.hex(c(4, 2)).unit, Some(Unit::new(2, false)));
}

#[test]
fn merge_cannot_exceed_knight() {
    let mut s = strip(4).unit((1, 2), 3, true).unit((2, 2), 2, true).state();
    assert_eq!(
        apply(
            &mut s,
            Command::Move {
                from: c(1, 2),
                to: c(2, 2)
            }
        ),
        Err(RuleError::MergeTooStrong { strength: 5 })
    );
    assert_eq!(
        legal_moves(&s, c(1, 2)).iter().find(|m| m.0 == c(2, 2)),
        None
    );
}

#[test]
fn legal_moves_classify_targets() {
    let s = strip(3)
        .unit((1, 2), 1, true)
        .unit((2, 2), 1, true)
        .own(1, &[(3, 2), (4, 2)])
        .obj((4, 2), Object::Town)
        .state();
    let moves = legal_moves(&s, c(1, 2));
    assert!(moves.contains(&(c(2, 2), MoveKind::Merge)));
    // (3,2) is defended by the adjacent rival town (1): a peasant cannot take it.
    assert!(!moves.iter().any(|m| m.0 == c(3, 2)));
    // Neutral land is undefended.
    assert!(moves.contains(&(c(1, 1), MoveKind::Attack)));
}

#[test]
fn attack_captures_kills_defender_and_spends_attacker() {
    // combat UnitAttacks + provinces HexChangesFraction.
    let mut s = strip(3)
        .own(1, &[(3, 2), (4, 2), (5, 2)])
        .obj((5, 2), Object::Town)
        .unit((3, 2), 1, false)
        .unit((2, 2), 2, true)
        .state();
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    );
    assert!(ev.contains(&Event::UnitKilled {
        at: c(3, 2),
        strength: 1,
        cause: DeathCause::Combat,
        grave: false
    }));
    assert!(ev.contains(&Event::HexCaptured {
        at: c(3, 2),
        from_fraction: 1,
        to_fraction: 0
    }));
    let h = s.field.hex(c(3, 2));
    assert_eq!(
        (h.fraction, h.object, h.unit),
        (0, Object::None, Some(Unit::new(2, false)))
    );
    assert!(
        s.province_at(c(0, 2)).unwrap().contains(c(3, 2)),
        "joined the attacker's province"
    );
    assert_eq!(s.province_at(c(4, 2)).unwrap().size(), 2);
}

#[test]
fn capturing_a_tower_destroys_it() {
    let mut s = strip(3)
        .own(1, &[(3, 2), (4, 2)])
        .obj((4, 2), Object::Town)
        .obj((3, 2), Object::Tower)
        .unit((2, 2), 3, true)
        .state();
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    );
    assert!(ev.contains(&Event::BuildingDestroyed {
        at: c(3, 2),
        object: Object::Tower
    }));
}

#[test]
fn capturing_the_capital_loses_the_money_and_relocates_it() {
    // ProvincesSplit: capital on the lost hex → money lost; fragments get capitals.
    let mut s = strip(3)
        .own(1, &[(3, 2), (4, 2), (5, 2), (6, 2)])
        .obj((4, 2), Object::Town)
        .unit((2, 2), 2, true)
        .fractions(2)
        .state();
    // Peasant-free town defence is 1; walk up to it first.
    set_money(&mut s, c(4, 2), 77);
    ok(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    );
    s.field.hex_mut(c(3, 2)).unit.as_mut().unwrap().ready = true;
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(3, 2),
            to: c(4, 2),
        },
    );
    let rest = s.province_at(c(5, 2)).expect("fragment (5,2)-(6,2)");
    assert_eq!(rest.money, 0, "money lost with the capital");
    let cap = rest.capital(&s.field).expect("new capital");
    assert!(ev.contains(&Event::CapitalPlaced { at: cap }));
}

#[test]
fn splitting_a_province_gives_the_money_to_the_largest_part() {
    // Fraction 1: the line (3,2)…(8,2), capital at (3,2); capture (5,2) → 2 + 3 hexes.
    let mut s = strip(3)
        .own(1, &[(3, 2), (4, 2), (5, 2), (6, 2), (7, 2), (8, 2)])
        .obj((3, 2), Object::Town)
        .unit((4, 3), 2, true)
        .own(0, &[(4, 3)])
        .state();
    // (4,3) is an orphan of fraction 0 next to (5,2): its unit attacks from there.
    set_money(&mut s, c(3, 2), 40);
    ok(
        &mut s,
        Command::Move {
            from: c(4, 3),
            to: c(5, 2),
        },
    );
    assert_eq!(
        s.province_at(c(6, 2)).unwrap().money,
        40,
        "largest fragment"
    );
    assert_eq!(
        s.province_at(c(3, 2)).unwrap().money,
        0,
        "smaller fragment, even with the capital"
    );
    // The orphan and the captured hex now form a new 0-money province (decision R8).
    let p = s.province_at(c(5, 2)).unwrap();
    assert_eq!((p.size(), p.money, p.fraction), (2, 0, 0));
}

#[test]
fn capture_merges_provinces_and_pools_money() {
    // ProvincesJoin.
    let mut s = Board::new(7, 5)
        .own(0, &[(0, 2), (1, 2), (3, 2), (4, 2)])
        .obj((0, 2), Object::Town)
        .obj((4, 2), Object::Town)
        .unit((1, 2), 1, true)
        .state();
    set_money(&mut s, c(0, 2), 11);
    set_money(&mut s, c(4, 2), 22);
    ok(
        &mut s,
        Command::Move {
            from: c(1, 2),
            to: c(2, 2),
        },
    );
    let p = s.province_at(c(2, 2)).unwrap();
    assert_eq!(p.size(), 5);
    assert_eq!(p.money, 33);
}

#[test]
fn purchase_costs_strength_times_ten_and_spawns_ready() {
    // PurchaseUnit.
    let mut s = strip(4).state();
    set_money(&mut s, c(0, 2), 30);
    let ev = ok(
        &mut s,
        Command::BuyUnit {
            at: c(2, 2),
            strength: 2,
        },
    );
    assert_eq!(
        ev[0],
        Event::UnitPurchased {
            at: c(2, 2),
            strength: 2,
            cost: 20
        }
    );
    assert_eq!(s.field.hex(c(2, 2)).unit, Some(Unit::new(2, true)));
    assert_eq!(money_at(&s, c(0, 2)), 10);
    assert_eq!(
        apply(
            &mut s,
            Command::BuyUnit {
                at: c(3, 2),
                strength: 2
            }
        ),
        Err(RuleError::NotEnoughMoney {
            cost: 20,
            money: 10
        })
    );
}

#[test]
fn purchase_rules() {
    let mut s = strip(5)
        .obj((2, 2), Object::Tower)
        .unit((3, 2), 3, false)
        .obj((4, 2), Object::Pine)
        .own(1, &[(1, 1), (0, 1)])
        .state();
    set_money(&mut s, c(0, 2), 100);
    assert_eq!(
        apply(
            &mut s,
            Command::BuyUnit {
                at: c(2, 2),
                strength: 1
            }
        ),
        Err(RuleError::BuildingInTheWay(c(2, 2)))
    );
    assert_eq!(
        apply(
            &mut s,
            Command::BuyUnit {
                at: c(3, 2),
                strength: 2
            }
        ),
        Err(RuleError::MergeTooStrong { strength: 5 })
    );
    assert_eq!(
        apply(
            &mut s,
            Command::BuyUnit {
                at: c(1, 1),
                strength: 1
            }
        ),
        Err(RuleError::NotYourHex(c(1, 1)))
    );
    assert_eq!(
        apply(
            &mut s,
            Command::BuyUnit {
                at: c(1, 2),
                strength: 5
            }
        ),
        Err(RuleError::InvalidStrength(5))
    );
    // Town is allowed (spec); merge keeps the existing unit's readiness; tree is cut.
    ok(
        &mut s,
        Command::BuyUnit {
            at: c(0, 2),
            strength: 1,
        },
    );
    ok(
        &mut s,
        Command::BuyUnit {
            at: c(3, 2),
            strength: 1,
        },
    );
    assert_eq!(s.field.hex(c(3, 2)).unit, Some(Unit::new(4, false)));
    let ev = ok(
        &mut s,
        Command::BuyUnit {
            at: c(4, 2),
            strength: 1,
        },
    );
    assert!(ev.contains(&Event::TreeCut {
        at: c(4, 2),
        reward: 3
    }));
}

// ------------------------------------------------------------ buildings.allium

#[test]
fn build_tower_and_strong_tower() {
    let mut s = strip(4).state();
    set_money(&mut s, c(0, 2), 50);
    ok(&mut s, Command::BuildTower { at: c(1, 2) });
    ok(&mut s, Command::BuildStrongTower { at: c(2, 2) });
    assert_eq!(money_at(&s, c(0, 2)), 0);
    assert_eq!(s.field.hex(c(1, 2)).object, Object::Tower);
    assert_eq!(s.field.hex(c(2, 2)).object, Object::StrongTower);
}

#[test]
fn buildings_need_a_free_own_province_hex_and_money() {
    let mut s = strip(4)
        .unit((1, 2), 1, true)
        .obj((2, 2), Object::Pine)
        .own(1, &[(1, 1), (0, 1)])
        .state();
    set_money(&mut s, c(0, 2), 14);
    assert_eq!(
        apply(&mut s, Command::BuildTower { at: c(1, 2) }),
        Err(RuleError::HexNotFree(c(1, 2)))
    );
    assert_eq!(
        apply(&mut s, Command::BuildTower { at: c(2, 2) }),
        Err(RuleError::HexNotFree(c(2, 2)))
    );
    assert_eq!(
        apply(&mut s, Command::BuildTower { at: c(1, 1) }),
        Err(RuleError::NotYourHex(c(1, 1)))
    );
    assert_eq!(
        apply(&mut s, Command::BuildTower { at: c(3, 2) }),
        Err(RuleError::NotEnoughMoney {
            cost: 15,
            money: 14
        })
    );
    // An orphan hex has no province to pay from.
    let mut s = strip(3).own(0, &[(4, 4)]).state();
    assert_eq!(
        apply(&mut s, Command::BuildTower { at: c(4, 4) }),
        Err(RuleError::NoProvince(c(4, 4)))
    );
}

#[test]
fn farm_must_touch_town_or_farm_and_gets_dearer() {
    let mut s = strip(5).state();
    set_money(&mut s, c(0, 2), 100);
    assert_eq!(
        apply(&mut s, Command::BuildFarm { at: c(2, 2) }),
        Err(RuleError::FarmNeedsTownOrFarm(c(2, 2)))
    );
    let ev = ok(&mut s, Command::BuildFarm { at: c(1, 2) });
    assert_eq!(
        ev,
        vec![Event::Built {
            at: c(1, 2),
            object: Object::Farm,
            cost: 12
        }]
    );
    let ev = ok(&mut s, Command::BuildFarm { at: c(2, 2) });
    assert_eq!(
        ev,
        vec![Event::Built {
            at: c(2, 2),
            object: Object::Farm,
            cost: 14
        }]
    );
}

#[test]
fn planted_tree_is_palm_by_water_else_pine() {
    // PlantTree: palm if near water, else pine; costs 10.
    let mut s = Board::new(7, 7)
        .own(0, &[(2, 2), (3, 2), (3, 3), (2, 3)])
        .obj((2, 2), Object::Town)
        .water((1, 3))
        .state();
    set_money(&mut s, c(2, 2), 20);
    assert!(s.field.is_near_water(c(2, 3)) && !s.field.is_near_water(c(3, 3)));
    ok(&mut s, Command::PlantTree { at: c(2, 3) });
    ok(&mut s, Command::PlantTree { at: c(3, 3) });
    assert_eq!(s.field.hex(c(2, 3)).object, Object::Palm);
    assert_eq!(s.field.hex(c(3, 3)).object, Object::Pine);
    assert_eq!(money_at(&s, c(2, 2)), 0);
}

// ---------------------------------------------------------------- trees.allium

/// Run expansion phases (via turn start of fraction 0) until something spawns.
fn expand_until(s: &mut State, at: Coord, tries: u32) -> Option<Object> {
    for _ in 0..tries {
        let mut probe = s.clone();
        antiyoy_core::trees::expansion_phase(&mut probe);
        if probe.field.hex(at).object != Object::None {
            return Some(probe.field.hex(at).object);
        }
        s.rng.next_u64(); // advance so the next probe rolls differently
    }
    None
}

#[test]
fn palm_spreads_along_the_coast() {
    // PalmSpreads: free, near water, next to a ready palm, 30%.
    let mut s = Board::new(5, 5).obj((0, 1), Object::Palm).state();
    assert_eq!(expand_until(&mut s, c(0, 2), 100), Some(Object::Palm));
}

#[test]
fn palm_never_spreads_inland() {
    let mut s = Board::new(7, 7).obj((3, 3), Object::Palm).state();
    assert_eq!(expand_until(&mut s, c(3, 4), 200), None);
}

#[test]
fn pine_needs_two_tree_neighbours_and_a_ready_pine() {
    // PineSpreads.
    let mut one = Board::new(7, 7).obj((3, 3), Object::Pine).state();
    assert_eq!(
        expand_until(&mut one, c(3, 4), 200),
        None,
        "only one tree neighbour"
    );
    let mut two = Board::new(7, 7)
        .obj((3, 3), Object::Pine)
        .obj((2, 4), Object::Palm)
        .state();
    // (3,4) touches (3,3) pine and (2,4) palm.
    assert_eq!(expand_until(&mut two, c(3, 4), 200), Some(Object::Pine));
    let mut blocked = two.clone();
    blocked.field.hex_mut(c(3, 3)).block_from_expanding = true;
    assert_eq!(
        expand_until(&mut blocked, c(3, 4), 200),
        None,
        "pine not ready to expand"
    );
}

#[test]
fn expansion_unblocks_trees_and_new_trees_do_not_chain() {
    let mut s = Board::new(9, 3).obj((0, 0), Object::Palm).state();
    for _ in 0..50 {
        let ev = antiyoy_core::trees::expansion_phase(&mut s);
        // A new palm can only appear next to a palm that existed before the phase.
        for e in &ev {
            if let Event::TreeSpawned { at, .. } = e {
                assert!(s.field.adjacent(*at).any(|n| n.object == Object::Palm));
            }
        }
        assert!(
            s.field.iter().all(|h| !h.block_from_expanding),
            "UnblockTrees"
        );
    }
}

#[test]
fn graves_become_trees_at_their_owners_turn_start() {
    // GravesToTrees (Java transformGraves): only the current fraction's graves.
    let mut s = Board::new(7, 7)
        .own(0, &[(3, 3), (3, 4), (3, 2)])
        .obj((3, 3), Object::Town)
        .obj((3, 2), Object::Grave)
        .own(1, &[(0, 0), (0, 1)])
        .obj((0, 1), Object::Town)
        .obj((0, 0), Object::Grave)
        .state();
    let ev = turn_start(&mut s, 0);
    assert!(ev.contains(&Event::GraveBecameTree {
        at: c(3, 2),
        object: Object::Pine
    }));
    assert_eq!(
        s.field.hex(c(0, 0)).object,
        Object::Grave,
        "rival grave untouched"
    );
    let ev = turn_start(&mut s, 1);
    // (0, 0) is on the map edge: off-map counts as water (R1) → palm.
    assert!(ev.contains(&Event::GraveBecameTree {
        at: c(0, 0),
        object: Object::Palm
    }));
}

// ---------------------------------------------------------------- turns.allium

#[test]
fn turn_start_readies_units_and_collects_income() {
    let mut s = strip(4).unit((1, 2), 1, false).state();
    set_money(&mut s, c(0, 2), 10);
    let ev = turn_start(&mut s, 0);
    assert!(s.field.hex(c(1, 2)).unit.unwrap().ready);
    // Income 4 hexes, upkeep 2 → +2.
    assert!(ev.contains(&Event::Income {
        capital: Some(c(0, 2)),
        profit: 2,
        money: 12
    }));
}

#[test]
fn bankruptcy_resets_money_and_kills_every_unit() {
    // CheckBankruptcy + KillAllUnits.
    let mut s = strip(4)
        .unit((1, 2), 4, false)
        .unit((2, 2), 1, false)
        .state();
    set_money(&mut s, c(0, 2), 0);
    let ev = turn_start(&mut s, 0);
    assert!(ev.contains(&Event::Bankrupt {
        capital: Some(c(0, 2))
    }));
    assert_eq!(money_at(&s, c(0, 2)), 0);
    for at in [c(1, 2), c(2, 2)] {
        assert!(s.field.hex(at).unit.is_none());
        assert_eq!(s.field.hex(at).object, Object::Grave);
    }
    invariants::check(&s).unwrap();
}

#[test]
fn alone_units_starve() {
    // CheckAloneUnits.
    let mut s = strip(3)
        .own(0, &[(4, 4)])
        .unit((4, 4), 1, false)
        .unit((1, 2), 1, false)
        .state();
    let ev = turn_start(&mut s, 0);
    assert!(ev.contains(&Event::UnitKilled {
        at: c(4, 4),
        strength: 1,
        cause: DeathCause::Starvation,
        grave: true
    }));
    assert!(
        s.field.hex(c(1, 2)).unit.is_some(),
        "unit with friends survives"
    );
}

#[test]
fn unit_dying_on_the_town_re_founds_the_capital() {
    let mut s = strip(4).unit((0, 2), 4, false).state();
    set_money(&mut s, c(0, 2), 0);
    let ev = turn_start(&mut s, 0);
    assert_eq!(s.field.hex(c(0, 2)).object, Object::Grave);
    let cap = s
        .province_at(c(1, 2))
        .unwrap()
        .capital(&s.field)
        .expect("capital");
    assert!(ev.contains(&Event::CapitalPlaced { at: cap }));
    invariants::check(&s).unwrap();
}

#[test]
fn end_turn_unreadies_and_passes_to_the_next_alive_fraction() {
    let mut s = Board::new(9, 9)
        .own(0, &[(0, 0), (1, 0)])
        .own(2, &[(8, 8), (7, 8)])
        .unit((1, 0), 1, true)
        .fractions(3)
        .state();
    // Fraction 1 has no province: skipped.
    assert_eq!(next_turn(&s, 0), 2);
    let ev = end_turn(&mut s);
    assert_eq!(ev[0], Event::TurnEnded { fraction: 0 });
    assert!(!s.field.hex(c(1, 0)).unit.unwrap().ready);
    assert_eq!(s.game.current_turn, 2);
    assert_eq!(s.game.round, 0);
    end_turn(&mut s);
    assert_eq!((s.game.current_turn, s.game.round), (0, 1));
}

#[test]
fn neutral_is_never_given_a_turn() {
    let s = Board::new(9, 9)
        .own(0, &[(0, 0), (1, 0)])
        .own(8, &[(8, 8), (7, 8)])
        .fractions(9)
        .state();
    assert_eq!(next_turn(&s, 0), 8);
}

#[test]
fn player_wins_when_no_enemy_has_a_province() {
    let mut s = Board::new(5, 5).own(0, &[(0, 0), (1, 0)]).state();
    let ev = end_turn(&mut s);
    assert!(ev.contains(&Event::GameOver {
        status: GameStatus::Won
    }));
    assert_eq!(apply(&mut s, Command::EndTurn), Err(RuleError::GameOver));
}

#[test]
fn player_loses_without_a_province() {
    let mut s = Board::new(5, 5).own(1, &[(0, 0), (1, 0)]).state();
    end_turn(&mut s);
    assert_eq!(s.game.status, GameStatus::Lost);
}

#[test]
fn start_runs_turn_zero_phases() {
    let mut s = strip(3).unit((1, 2), 1, false).state();
    let ev = start(&mut s);
    assert_eq!(
        ev[0],
        Event::TurnStarted {
            fraction: 0,
            round: 0
        }
    );
    assert!(s.any_unit_ready());
}

#[test]
fn legal_commands_all_apply() {
    let mut s = strip(5)
        .unit((1, 2), 2, true)
        .own(1, &[(5, 2), (6, 2)])
        .state();
    set_money(&mut s, c(0, 2), 60);
    let cmds = legal_commands(&s);
    assert_eq!(cmds.last(), Some(&Command::EndTurn));
    for cmd in cmds {
        let mut t = s.clone();
        ok(&mut t, cmd);
    }
}

#[test]
fn undo_stack_restores_and_end_turn_clears() {
    let mut s = strip(4)
        .unit((1, 2), 1, true)
        .own(1, &[(4, 4), (3, 4)])
        .state();
    let start_state = s.clone();
    let mut u = UndoStack::new();
    u.apply(
        &mut s,
        Command::Move {
            from: c(1, 2),
            to: c(2, 2),
        },
    )
    .unwrap();
    assert!(u.undo(&mut s));
    assert_eq!(s, start_state);
    assert!(!u.undo(&mut s));
    u.apply(
        &mut s,
        Command::Move {
            from: c(1, 2),
            to: c(2, 2),
        },
    )
    .unwrap();
    u.apply(&mut s, Command::EndTurn).unwrap();
    assert!(!u.can_undo());
}

// ---- units.allium PurchaseUnitByAttack (decisions R5) and buildings.allium BuildStrongTower (R19)

fn attack_board() -> State {
    // Human owns (2,2) town + (2,3); rival 1 owns (2,4) (2,5) (2,6) with town at (2,6).
    Board::new(7, 7)
        .own(0, &[(2, 2), (2, 3)])
        .obj((2, 2), Object::Town)
        .own(1, &[(2, 4), (2, 5), (2, 6)])
        .obj((2, 6), Object::Town)
        .state()
}

#[test]
fn buying_onto_an_adjacent_neutral_hex_captures_it() {
    let mut s = Board::new(7, 7)
        .own(0, &[(2, 2), (2, 3)])
        .obj((2, 2), Object::Town)
        .state();
    set_money(&mut s, c(2, 2), 20);
    let ev = ok(
        &mut s,
        Command::BuyUnitAttack {
            from: c(2, 2),
            at: c(2, 4),
            strength: 1,
        },
    );
    assert_eq!(s.field.hex(c(2, 4)).fraction, 0);
    assert_eq!(
        s.field.hex(c(2, 4)).unit,
        Some(Unit::new(1, false)),
        "arrives spent"
    );
    assert_eq!(money_at(&s, c(2, 2)), 10);
    assert!(ev.contains(&Event::UnitPurchased {
        at: c(2, 4),
        strength: 1,
        cost: 10
    }));
    assert!(
        ev.iter()
            .any(|e| matches!(e, Event::HexCaptured { at, to_fraction: 0, .. } if *at == c(2, 4)))
    );
    invariants::check(&s).unwrap();
}

#[test]
fn buying_onto_a_defended_hex_needs_the_strength() {
    let mut s = attack_board();
    s.field.hex_mut(c(2, 5)).object = Object::Tower; // defends (2,4) with 2
    set_money(&mut s, c(2, 2), 40);
    let weak = Command::BuyUnitAttack {
        from: c(2, 2),
        at: c(2, 4),
        strength: 1,
    };
    assert_eq!(
        apply(&mut s, weak),
        Err(RuleError::TooWeak {
            strength: 1,
            defense: 2
        })
    );
    assert_eq!(
        money_at(&s, c(2, 2)),
        40,
        "rejected command leaves state untouched"
    );
    ok(
        &mut s,
        Command::BuyUnitAttack {
            from: c(2, 2),
            at: c(2, 4),
            strength: 3,
        },
    );
    assert_eq!(s.field.hex(c(2, 4)).fraction, 0);
}

#[test]
fn a_bought_knight_always_wins() {
    let mut s = attack_board();
    s.field.hex_mut(c(2, 5)).object = Object::StrongTower; // defense 3
    set_money(&mut s, c(2, 2), 40);
    assert!(matches!(
        apply(
            &mut s,
            Command::BuyUnitAttack {
                from: c(2, 2),
                at: c(2, 4),
                strength: 3
            }
        ),
        Err(RuleError::TooWeak { .. })
    ));
    ok(
        &mut s,
        Command::BuyUnitAttack {
            from: c(2, 2),
            at: c(2, 4),
            strength: 4,
        },
    );
    assert_eq!(s.field.hex(c(2, 4)).unit, Some(Unit::new(4, false)));
}

#[test]
fn purchase_attacks_need_an_adjacent_enemy_hex() {
    let mut s = attack_board();
    set_money(&mut s, c(2, 2), 40);
    assert_eq!(
        apply(
            &mut s,
            Command::BuyUnitAttack {
                from: c(2, 2),
                at: c(2, 3),
                strength: 1
            }
        ),
        Err(RuleError::NotAnEnemyHex(c(2, 3)))
    );
    assert_eq!(
        apply(
            &mut s,
            Command::BuyUnitAttack {
                from: c(2, 2),
                at: c(5, 5),
                strength: 1
            }
        ),
        Err(RuleError::Unreachable {
            from: c(2, 2),
            to: c(5, 5)
        })
    );
}

#[test]
fn upgrading_a_tower_to_a_strong_tower() {
    // buildings.allium BuildStrongTower (amended): an own tower hex may be upgraded.
    let mut s = Board::new(5, 5)
        .own(0, &[(2, 2), (2, 3)])
        .obj((2, 2), Object::Town)
        .obj((2, 3), Object::Tower)
        .state();
    set_money(&mut s, c(2, 2), 40);
    ok(&mut s, Command::BuildStrongTower { at: c(2, 3) });
    assert_eq!(s.field.hex(c(2, 3)).object, Object::StrongTower);
    assert_eq!(money_at(&s, c(2, 2)), 5);
    invariants::check(&s).unwrap();
    // Still not on other buildings, and a plain tower never replaces anything.
    let mut t = Board::new(5, 5)
        .own(0, &[(2, 2), (2, 3)])
        .obj((2, 2), Object::Town)
        .obj((2, 3), Object::Farm)
        .state();
    set_money(&mut t, c(2, 2), 40);
    assert_eq!(
        apply(&mut t, Command::BuildStrongTower { at: c(2, 3) }),
        Err(RuleError::HexNotFree(c(2, 3)))
    );
    let mut u = Board::new(5, 5)
        .own(0, &[(2, 2), (2, 3)])
        .obj((2, 2), Object::Town)
        .obj((2, 3), Object::Tower)
        .state();
    set_money(&mut u, c(2, 2), 40);
    assert_eq!(
        apply(&mut u, Command::BuildTower { at: c(2, 3) }),
        Err(RuleError::HexNotFree(c(2, 3)))
    );
}

#[test]
fn legal_commands_include_purchase_attacks_and_undo_restores_them() {
    let mut s = attack_board();
    set_money(&mut s, c(2, 2), 20);
    let cmd = Command::BuyUnitAttack {
        from: c(2, 2),
        at: c(2, 4),
        strength: 1,
    };
    assert!(legal_commands(&s).contains(&cmd));
    let before = s.clone();
    let mut undo = UndoStack::new();
    undo.apply(&mut s, cmd).unwrap();
    assert!(undo.undo(&mut s));
    assert_eq!(s, before);
}

// Buildings on lone hexes (decision R20, Java over spec). Java's `detectProvinces`
// (FieldManager.java 366–394) forms provinces from groups of 2+ and clears nothing on a
// lone hex; only `splitProvince` destroys the building on a one-hex fragment it leaves
// (FieldManager.java 1234–1245, `destroyBuildingsOnHex` 857–865).

/// Strip of three for fraction 0 (town at (0,2)) and a two-hex fraction-1 province in the
/// far corner (town at (9,0)), so the game goes on.
fn with_rival(b: Board) -> Board {
    b.own(1, &[(8, 0), (9, 0)]).obj((9, 0), Object::Town)
}

#[test]
fn lone_buildings_authored_in_a_level_stay() {
    // R20: a lone tower and a lone farm of fraction 0 and a lone tower of fraction 1
    // survive the load (`new_state`), `start` and a full round (FieldManager.java
    // 366–394; GameController.turnStartActions 497–532 removes nothing).
    let mut s = with_rival(strip(3))
        .own(0, &[(4, 4), (6, 0)])
        .obj((4, 4), Object::Tower)
        .obj((6, 0), Object::Farm)
        .own(1, &[(8, 4)])
        .obj((8, 4), Object::Tower)
        .state();
    let lone = [
        (c(4, 4), Object::Tower),
        (c(6, 0), Object::Farm),
        (c(8, 4), Object::Tower),
    ];
    let mut events = start(&mut s);
    invariants::check(&s).unwrap();
    events.extend(ok(&mut s, Command::EndTurn));
    events.extend(ok(&mut s, Command::EndTurn));
    assert_eq!((s.game.current_turn, s.game.round), (0, 1));
    for (at, object) in lone {
        assert_eq!(s.field.hex(at).object, object, "{at:?}");
        assert!(s.province_at(at).is_none(), "{at:?} is in no province");
    }
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::BuildingDestroyed { .. })),
        "{events:?}"
    );
    // The rival's lone tower costs no upkeep: its province earns its two hexes
    // (Province.getTaxes counts `hexList` only, Province.java 177–185).
    assert!(events.contains(&Event::Income {
        capital: Some(c(9, 0)),
        profit: 2,
        money: STARTING_MONEY + 2
    }));
}

#[test]
fn lone_farm_earns_nothing_until_joined() {
    // R20 + R8: a lone farm is in no province, so it earns nothing (Province.getIncome
    // sums `hexList`, Province.java 137–143); capturing the hex between it and the
    // province joins it (`joinHexToAdjacentProvince`, FieldManager.java 1285–1299) and it
    // then earns and counts toward the farm price.
    let mut s = with_rival(strip(3))
        .own(0, &[(4, 2)])
        .obj((4, 2), Object::Farm)
        .unit((2, 2), 1, true)
        .state();
    let events = start(&mut s);
    let before = 3 - unit_tax(1);
    assert!(
        events.contains(&Event::Income {
            capital: Some(c(0, 2)),
            profit: before,
            money: STARTING_MONEY + before
        }),
        "{events:?}"
    );
    ok(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    );
    let p = s.province_at(c(0, 2)).unwrap();
    assert!(p.contains(c(4, 2)), "the farm hex joined");
    assert_eq!(s.field.hex(c(4, 2)).object, Object::Farm);
    let after = 4 + (FARM_INCOME + 1) - unit_tax(1);
    assert_eq!(antiyoy_core::economy::province_profit(&s.field, p), after);
    assert_eq!(
        antiyoy_core::economy::current_farm_cost(&s.field, p),
        PRICE_FARM + FARM_COST_INCREMENT
    );
    ok(&mut s, Command::EndTurn);
    let events = ok(&mut s, Command::EndTurn);
    assert!(
        events.iter().any(|e| matches!(
            e,
            Event::Income { capital: Some(at), profit, .. } if *at == c(0, 2) && *profit == after
        )),
        "{events:?}"
    );
}

#[test]
fn lone_tower_defends_its_hex() {
    // R20: defence reads the field, not provinces (Hex.getDefenseNumber, Hex.java
    // 221–242), so a lone tower still holds off a spearman; a baron takes it.
    let board = || {
        with_rival(strip(3))
            .own(1, &[(3, 2)])
            .obj((3, 2), Object::Tower)
    };
    let mut s = board().unit((2, 2), 2, true).state();
    assert!(!reachable_hexes(&s, c(2, 2)).contains(&c(3, 2)));
    assert_eq!(
        apply(
            &mut s,
            Command::Move {
                from: c(2, 2),
                to: c(3, 2),
            },
        ),
        Err(RuleError::TooWeak {
            strength: 2,
            defense: 2
        })
    );
    let mut s = board().unit((2, 2), 3, true).state();
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    );
    // The lone hex was in no province, so nothing splits (FieldManager.java 1206–1207):
    // its own tower is the only building lost.
    let destroyed: Vec<&Event> = ev
        .iter()
        .filter(|e| matches!(e, Event::BuildingDestroyed { .. }))
        .collect();
    assert_eq!(
        destroyed,
        [&Event::BuildingDestroyed {
            at: c(3, 2),
            object: Object::Tower
        }]
    );
}

#[test]
fn capturing_around_a_neutral_tower_keeps_it() {
    // R20 / ProvincesSplit requires the lost hex to be in a province: Java's
    // `splitProvince` returns at once otherwise (`if (oldProvince == null) return;`,
    // FieldManager.java 1206–1207), so taking the neutral land around a neutral tower
    // until it stands alone leaves the tower standing.
    let mut s = strip(3)
        .own(0, &[(2, 3)])
        .obj((4, 2), Object::Tower)
        .water((5, 2))
        .water((4, 3))
        .water((4, 1))
        .water((5, 1))
        .unit((2, 2), 3, true)
        .unit((2, 3), 3, true)
        .state();
    ok(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    );
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(2, 3),
            to: c(3, 3),
        },
    );
    let tower = s.field.hex(c(4, 2));
    assert_eq!((tower.fraction, tower.object), (N, Object::Tower));
    assert_eq!(
        s.field.friendly_neighbours(c(4, 2)).count(),
        0,
        "the tower stands alone"
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e, Event::BuildingDestroyed { .. })),
        "{ev:?}"
    );
}

#[test]
fn split_leaving_a_lone_hex_destroys_its_building() {
    // ProvincesSplit (R20 keeps this): capturing (3,2) leaves (2,3) alone, and its
    // tower goes (FieldManager.splitProvince 1234–1245 → destroyBuildingsOnHex).
    let mut s = strip(3)
        .own(1, &[(2, 3), (3, 2), (4, 2), (5, 2)])
        .obj((2, 3), Object::Tower)
        .obj((5, 2), Object::Town)
        .unit((2, 2), 3, true)
        .state();
    let ev = ok(
        &mut s,
        Command::Move {
            from: c(2, 2),
            to: c(3, 2),
        },
    );
    assert_eq!(s.field.hex(c(2, 3)).object, Object::None);
    assert!(s.province_at(c(2, 3)).is_none());
    assert!(ev.contains(&Event::BuildingDestroyed {
        at: c(2, 3),
        object: Object::Tower
    }));
    assert_eq!(s.province_at(c(5, 2)).unwrap().size(), 2);
}
