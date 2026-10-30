//! Light Tent face states (asset-spec.md "Light Tent"). Pure logic over core
//! state; the board module turns it into entities.

use antiyoy_core::{Coord, Dir, Field};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceState {
    /// Neighbour owned by the tower's owner: face + ribs.
    Active,
    /// Neighbour held by a rival or neutral: face hidden, dashed outline, base
    /// segment dashed in that hex's colour (`fraction`).
    Offline { fraction: u8 },
    /// Neighbour is water or off the map: nothing.
    None,
}

/// Face i sits over neighbour i (N, NE, SE, S, SW, NW).
pub fn face_states(field: &Field, tower: Coord) -> [FaceState; 6] {
    let owner = field.hex(tower).fraction;
    Dir::ALL.map(|d| match field.land(tower.step(d)) {
        None => FaceState::None,
        Some(n) if n.fraction == owner => FaceState::Active,
        Some(n) => FaceState::Offline {
            fraction: n.fraction,
        },
    })
}

/// Plan angle (degrees, 0 = east, counter-clockwise) of the direction to neighbour i.
pub fn face_angle(i: usize) -> f32 {
    90.0 - 60.0 * i as f32
}

/// The two faces meeting at tent corner k (corner k sits at plan angle 60·k).
pub fn faces_at_corner(k: usize) -> [usize; 2] {
    [(7 - k) % 6, (8 - k) % 6]
}

#[cfg(test)]
mod tests {
    use super::*;
    use antiyoy_core::rules::NEUTRAL_FRACTION;

    #[test]
    fn face_states_follow_neighbour_ownership() {
        let mut f = Field::filled(5, 5, true, 0);
        let t = Coord::new(2, 2);
        f.hex_mut(t.step(Dir::NE)).fraction = 1;
        f.hex_mut(t.step(Dir::S)).fraction = NEUTRAL_FRACTION;
        f.hex_mut(t.step(Dir::SW)).active = false;
        let s = face_states(&f, t);
        assert_eq!(s[Dir::N.index()], FaceState::Active);
        assert_eq!(s[Dir::NE.index()], FaceState::Offline { fraction: 1 });
        assert_eq!(
            s[Dir::S.index()],
            FaceState::Offline {
                fraction: NEUTRAL_FRACTION
            }
        );
        assert_eq!(s[Dir::SW.index()], FaceState::None);
    }

    #[test]
    fn off_map_neighbour_is_none() {
        let f = Field::filled(3, 3, true, 0);
        assert_eq!(
            face_states(&f, Coord::new(0, 0))[Dir::S.index()],
            FaceState::None
        );
    }

    #[test]
    fn face_angles_point_at_neighbours() {
        for d in Dir::ALL {
            let (x, n) = Coord::new(0, 0).step(d).world_position();
            let a = n.atan2(x).to_degrees();
            let diff = (a - face_angle(d.index())).rem_euclid(360.0);
            assert!(
                diff < 0.01 || diff > 359.99,
                "{d:?}: {a} vs {}",
                face_angle(d.index())
            );
        }
    }

    #[test]
    fn corners_are_shared_by_adjacent_faces() {
        for k in 0..6 {
            let corner = 60.0 * k as f32;
            for i in faces_at_corner(k) {
                let d = (face_angle(i) - corner).rem_euclid(360.0);
                assert!(
                    (d - 30.0).abs() < 0.01 || (d - 330.0).abs() < 0.01,
                    "corner {k} face {i}"
                );
            }
        }
    }
}
