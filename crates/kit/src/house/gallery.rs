//! Where a long gallery goes on the front of a house of parts, and the stair up to it
//! ([`crate::pieces::gallery`]): along a whole floor with no sign, awning or balcony in its way,
//! a door onto it where the wall behind is bare, and a roof of its own where the house's does
//! not come down over it. What stands beside the house its plan does not know, so it lays out every way
//! there is, the best first, and who builds the street takes the first that has [`Space`].

use engine_core::math::{DQuat, DVec3, Quat, Vec3};
use engine_core::transform::Transform;

use super::merge::bend;
use super::{Fill, Plan};
use crate::pieces::gallery::{
    DOOR_AT, JETTY, LANDING, LANDING_LEFT, LANDING_RIGHT, MIRROR, ROOFED,
};
use crate::{Cover, KitPiece, Style};

/// How far a gallery stands out over the street, and how long a stair to it runs, meters.
pub const OUT: f32 = 1.05;
const RUN: f32 = 3.0;
/// How far it is set before the line of the wall, whose boards stand out of that.
const OFF: f32 = 0.05;
/// How far under its boards a gallery needs the street to itself, and how far over them: for
/// who walks on it, and with a roof.
const UNDER: f32 = 0.45;
const HEAD: f32 = 1.95;
const ROOF: f32 = 2.7;
/// What is kept on one and which railing it has: a few of each, for a city shows a hundred.
const SEEDS: [u32; 6] = [0, 4, 8, 9, 13, 17];

/// A gallery on a house: the floor it runs along, and its pieces in the house's own frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Gallery {
    pub floor: u8,
    pub pieces: Vec<(KitPiece, Transform)>,
}

/// An upright box in the world that something takes up: the middle of its foot, its turn, half
/// its width and depth and how high it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    pub at: DVec3,
    pub yaw: f64,
    pub half: [f64; 2],
    pub tall: f64,
}

/// Every way to put a gallery with a roof of `cover` on the front of the house laid out in
/// `plan`, the best first: up a stair of its own before one that is reached from indoors, with
/// a roof before without, a low floor before a high one. `roll` are the dice.
pub fn galleries(plan: &Plan, cover: Cover, roll: impl Fn(u32) -> u32) -> Vec<Gallery> {
    let mut out = Vec::new();
    let top = plan.bays.iter().map(|b| b.spot.floor).max().unwrap_or(0);
    for floor in 1..=top {
        let bays: Vec<_> = plan
            .bays
            .iter()
            .filter(|b| (b.spot.side, b.spot.floor) == (0, floor))
            .collect();
        let Some(first) = bays.first().filter(|b| b.high > 2.7) else {
            continue;
        };
        let (up, line) = (first.low.y, first.low.z);
        let len: f32 = bays.iter().map(|b| b.across.x).sum();
        let mid = first.low.x + len * 0.5;
        // The doors there could be: where the wall is bare. (Where every bay has a window its
        // people climb out of one of those.)
        let doors: Vec<u32> = (0..bays.len() as u32)
            .filter(|&k| plan.fill(bays[k as usize].spot) == Fill::Wall)
            .collect();
        if len < 3.0 {
            continue;
        }
        // (The piece's own bays are as wide as the house's, or near enough.)
        let own = (len / 1.9).round().max(1.0);
        let door = match doors.len() {
            0 => 0,
            n => {
                let bay = doors[(roll(0) >> 4) as usize % n] as f32 + 0.5;
                (bay / bays.len() as f32 * own) as u32 + 1
            }
        };
        let clear = |head: f32| {
            plan.parts.iter().all(|p| {
                let over = match p.part {
                    // (How far each goes up and down from where it is hung.)
                    "sign" => [-0.6, 0.6],
                    "awning" => [-0.8, 0.3],
                    "balcony" => [-0.6, 1.2],
                    "hoist" => [-0.6, 0.8],
                    _ => return true,
                };
                p.axes.z_axis.z < 0.1
                    || p.at.y + over[1] < up - UNDER - 0.55
                    || p.at.y + over[0] > up + head
            })
        };
        if !clear(HEAD) {
            continue;
        }
        // The house's own eaves come down over a gallery under them.
        let sheltered = floor == top && plan.roof.is_none_or(|r| r.a == 0 || r.hipped);
        let roofs: &[bool] = if !sheltered && clear(ROOF) && roll(1) % 100 < 72 {
            &[true, false]
        } else {
            &[false]
        };
        let below = plan
            .bays
            .iter()
            .find(|b| (b.spot.side, b.spot.floor) == (0, floor - 1));
        let jetty = below.is_some_and(|b| line - b.low.z > 0.1);
        let seed = SEEDS[(roll(2) >> 3) as usize % SEEDS.len()];
        let foot = {
            let at = bend(Vec3::new(mid, up, line + OFF), plan);
            Vec3::new(at.x, 0.0, at.z)
        };
        // (Up to the first floor only: nobody builds a stair past somebody's window to the
        // third.)
        let mut stairs = vec![None];
        if floor == 1 {
            let right = roll(3) & 8 == 0;
            stairs.splice(0..0, [Some(right), Some(!right)]);
        }
        for stair in stairs {
            for &roofed in roofs {
                let mut flags = door << DOOR_AT;
                for (on, flag) in [
                    (roofed, ROOFED),
                    (jetty, JETTY),
                    (stair == Some(false), LANDING_LEFT),
                    (stair == Some(true), LANDING_RIGHT),
                ] {
                    if on {
                        flags |= flag;
                    }
                }
                let gallery = KitPiece::new("long_gallery", Style::Timber)
                    .cover(cover)
                    .sized([len, up, OUT])
                    .seed(seed)
                    .flags(flags);
                let mut pieces = vec![(gallery, Transform::from_translation(foot.as_dvec3()))];
                if let Some(right) = stair {
                    // Up along the side wall, to the back of the landing.
                    let side = if right { 1.0 } else { -1.0 };
                    let steps = KitPiece::new("outside_stair", Style::Timber)
                        .sized([RUN, up, LANDING])
                        .seed(seed % 2)
                        .flags(if right { MIRROR } else { 0 });
                    let at = foot + Vec3::new(side * len * 0.5, 0.0, -RUN * 0.5);
                    pieces.push((
                        steps,
                        Transform {
                            translation: at.as_dvec3(),
                            rotation: Quat::from_rotation_y(side * std::f32::consts::FRAC_PI_2),
                            ..Transform::default()
                        },
                    ));
                }
                out.push(Gallery { floor, pieces });
            }
        }
    }
    out
}

impl Gallery {
    /// Whether what hangs on the house's wall at `own` ([`super::hangings`]) would hang on the
    /// gallery's own stretch of it.
    pub fn hides(&self, own: &Transform) -> bool {
        let up = self.pieces[0].0.size[1];
        let out = own.rotation * Vec3::Z;
        out.z > 0.9 && (own.translation.y as f32 - up).abs() < 1.0
    }

    /// What it takes up on a house that stands at `at`, turned by `yaw`.
    pub fn spaces(&self, at: DVec3, yaw: f64) -> Vec<Space> {
        let mut out = Vec::new();
        for (piece, own) in &self.pieces {
            let turn = own.rotation * Vec3::Z;
            let turn = yaw + (turn.x as f64).atan2(turn.z as f64);
            let foot = at + DQuat::from_rotation_y(yaw) * own.translation;
            let mut take = |x: [f32; 2], y: [f32; 2], z: [f32; 2]| {
                let mid = Vec3::new((x[0] + x[1]) * 0.5, y[0], (z[0] + z[1]) * 0.5);
                out.push(Space {
                    at: foot + DQuat::from_rotation_y(turn) * mid.as_dvec3(),
                    yaw: turn,
                    half: [(x[1] - x[0]) as f64 * 0.5, (z[1] - z[0]) as f64 * 0.5],
                    tall: (y[1] - y[0]) as f64,
                });
            };
            let [w, h, d] = piece.size;
            if piece.piece == "outside_stair" {
                take([-w * 0.5 - 0.3, w * 0.5], [0.05, h + HEAD], [0.06, d]);
                continue;
            }
            let half = w * 0.5;
            let on = |flag: u32| piece.flags & flag != 0;
            let ends = [
                -half - if on(LANDING_LEFT) { LANDING } else { 0.0 },
                half + if on(LANDING_RIGHT) { LANDING } else { 0.0 },
            ];
            let head = if on(ROOFED) { ROOF } else { HEAD };
            // (Inside of its own ends: the next house stands wall to wall with this one.)
            take(
                [ends[0] + 0.06, ends[1] - 0.06],
                [h - UNDER, h + head],
                [0.06, d + if on(ROOFED) { 0.3 } else { 0.08 }],
            );
            for (flag, x) in [
                (LANDING_LEFT, [ends[0], -half]),
                (LANDING_RIGHT, [half, ends[1]]),
            ] {
                if on(flag) {
                    take(x, [0.05, h], [0.06, d]);
                }
            }
        }
        out
    }
}

impl Space {
    /// Whether it and `other` are in each other's way.
    pub fn meets(&self, other: &Space) -> bool {
        if self.at.y >= other.at.y + other.tall || other.at.y >= self.at.y + self.tall {
            return false;
        }
        // No line between them along a side of either.
        let axes = |s: &Space| {
            let turn = DQuat::from_rotation_y(s.yaw);
            [turn * DVec3::X, turn * DVec3::Z]
        };
        let (a, b) = (axes(self), axes(other));
        let off = other.at - self.at;
        a.iter().chain(&b).all(|n| {
            let reach = |s: &Space, own: &[DVec3; 2]| {
                s.half[0] * own[0].dot(*n).abs() + s.half[1] * own[1].dot(*n).abs()
            };
            off.dot(*n).abs() < reach(self, &a) + reach(other, &b)
        })
    }

    /// Whether `p`, or anything down to `under` it, is in it or within `r` of it on a level.
    pub fn holds(&self, p: DVec3, under: f64, r: f64) -> bool {
        let own = DQuat::from_rotation_y(-self.yaw) * (p - self.at);
        own.x.abs() < self.half[0] + r
            && own.z.abs() < self.half[1] + r
            && own.y > 0.0
            && own.y - under < self.tall
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house::{BALCONY, SHOP, plan, traits};
    use crate::pieces::gallery;

    fn house(seed: u32) -> KitPiece {
        let mut piece = KitPiece::new("house", Style::Timber)
            .sized([
                1.86 * (2 + seed % 3) as f32,
                2.8 * (1 + seed % 4) as f32,
                7.0,
            ])
            .seed(seed)
            .flags([0, SHOP, BALCONY][(seed / 3) as usize % 3]);
        piece.look = "oak".into();
        piece
    }

    #[test]
    fn it_runs_along_a_floor_with_a_door_to_it() {
        let (mut with, mut roofed, mut climbed) = (0, 0, 0);
        for seed in 0..240 {
            let piece = house(seed);
            let laid = plan(&piece, &traits("oak"));
            let dice = |k: u32| (seed * 977 + k * 31).wrapping_mul(0x9e37_79b9) >> 7;
            let ways = galleries(&laid, Cover::Slate, dice);
            assert_eq!(ways, galleries(&laid, Cover::Slate, dice), "the same again");
            with += usize::from(!ways.is_empty());
            roofed += usize::from(ways.iter().any(|g| g.pieces[0].0.flags & ROOFED != 0));
            climbed += usize::from(ways.iter().any(|g| g.pieces.len() > 1));
            for g in &ways {
                let (piece, at) = &g.pieces[0];
                let bays: Vec<_> = laid
                    .bays
                    .iter()
                    .filter(|b| (b.spot.side, b.spot.floor) == (0, g.floor))
                    .collect();
                assert!((piece.size[0] - laid.half[0] * 2.0).abs() < 0.01);
                assert!(
                    (piece.size[1] - bays[0].low.y).abs() < 1e-4,
                    "level with it"
                );
                assert!((at.translation.z as f32 - bays[0].low.z).abs() < 0.35);
                // Its door is where the wall is bare.
                let door = (piece.flags >> gallery::DOOR_AT) as usize & 15;
                if door == 0 {
                    assert!(bays.iter().all(|b| laid.fill(b.spot) != Fill::Wall));
                    continue;
                }
                let own = (piece.size[0] / 1.9).round();
                let x = piece.size[0] * ((door as f32 - 0.5) / own - 0.5);
                let bay = bays
                    .iter()
                    .min_by(|a, b| {
                        let off = |b: &crate::house::Bay| (b.low.x + b.across.x * 0.5 - x).abs();
                        off(a).total_cmp(&off(b))
                    })
                    .expect("a bay");
                assert_eq!(laid.fill(bay.spot), Fill::Wall, "house {seed}, door {door}");
                assert!((bay.low.x + bay.across.x * 0.5 - x).abs() < 0.3);
            }
        }
        println!("{with} of 240 have a way, {roofed} with a roof, {climbed} with a stair");
        assert!(with > 60 && roofed > 25 && climbed > 40);
    }

    #[test]
    fn its_stair_comes_up_at_its_landing() {
        for seed in 0..240 {
            let laid = plan(&house(seed), &traits("oak"));
            for g in galleries(&laid, Cover::Slate, |k| seed * 13 + k * 57) {
                let [(gallery, at), (stair, foot)] = g.pieces.as_slice() else {
                    continue;
                };
                let up = if stair.flags & MIRROR != 0 { -1.0 } else { 1.0 };
                // The last step's far edge, in the middle of its width.
                let last = Vec3::new(up * stair.size[0] * 0.5, stair.size[1], LANDING * 0.5);
                let head = foot.translation.as_vec3() + foot.rotation * last;
                let own = head - at.translation.as_vec3();
                assert!((own.y - gallery.size[1]).abs() < 1e-3 && own.z.abs() < 1e-3);
                let half = gallery.size[0] * 0.5;
                let left = gallery.flags & LANDING_LEFT != 0;
                let x = if left { -own.x } else { own.x };
                assert!((half..half + LANDING).contains(&x), "at {own}");
                // And not in the house, but beside it.
                assert!(g.spaces(DVec3::ZERO, 0.0).len() == 3);
            }
        }
    }

    #[test]
    fn two_spaces_know_when_they_meet() {
        let one = Space {
            at: DVec3::new(1.0, 0.0, 0.0),
            yaw: 0.3,
            half: [2.0, 0.5],
            tall: 2.0,
        };
        let along = DQuat::from_rotation_y(0.3) * DVec3::X;
        let out = DQuat::from_rotation_y(0.3) * DVec3::Z;
        let at = |p: DVec3| Space { at: p, ..one };
        assert!(one.meets(&at(one.at + along * 3.9)));
        assert!(!one.meets(&at(one.at + along * 4.1)));
        assert!(one.meets(&at(one.at + out * 0.9)));
        assert!(!one.meets(&at(one.at + out * 1.1)));
        assert!(!one.meets(&at(one.at + DVec3::Y * 2.0)));
        assert!(one.holds(one.at + along * 1.9 + DVec3::Y, 0.0, 0.0));
        assert!(one.holds(one.at + DVec3::Y * 3.0, 1.5, 0.0));
        assert!(!one.holds(one.at + DVec3::Y * 3.0, 0.5, 0.0));
    }
}
