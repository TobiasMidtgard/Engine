//! What hangs on the walls of a house of parts ([`crate::pieces::hung`]): something on this
//! bare bay and nothing on that one, washing out of the upper floors, ladders and nets and ivy
//! where one can reach. The things are pieces of their own beside the house, not merged into
//! it: two houses from one plan hang out different washing.

use engine_core::math::Quat;
use engine_core::transform::Transform;

use super::merge::bend;
use super::{Fill, Plan};
use crate::pieces::hung::{BASKETS, IVY, KINDS, LADDER, NET, OARS, SHELF, STRINGS, WASHING};
use crate::{KitPiece, Style};

/// What hangs at the front and on its other walls at most.
const MOST: [usize; 2] = [3, 2];
/// What stands out from a wall by itself: nothing hangs this near it, meters.
const NEAR: f32 = 1.05;

/// What hangs on the walls of the house laid out in `plan`, each thing in the house's own
/// frame: on `share` in a hundred of the bare bays of its front, on half as many elsewhere.
/// `roll` are the dice: any number of them, the same ones each time.
pub fn hangings(plan: &Plan, share: u32, roll: impl Fn(u32) -> u32) -> Vec<(KitPiece, Transform)> {
    let mut out = Vec::new();
    let mut hung = [0, 0];
    for (n, bay) in plan.bays.iter().enumerate() {
        let n = n as u32 * 4;
        let front = bay.out.z > 0.9;
        let share = if front { share } else { share / 2 };
        let wide = bay.across.length();
        if roll(n) % 100 >= share
            || hung[usize::from(!front)] >= MOST[usize::from(!front)]
            || bay.high < 2.6
            || !(1.5..2.8).contains(&wide)
            || plan.fill(bay.spot) != Fill::Wall
        {
            continue;
        }
        let foot = bay.low + bay.across * 0.5;
        // (A sign, an awning or a lamp of the bay beside it reaches into this one; a floor
        // that stands out over it is no matter.)
        let taken = plan.parts.iter().any(|p| {
            matches!(
                p.part,
                "sign" | "awning" | "balcony" | "hoist" | "lamp" | "downpipe"
            ) && p.axes.z_axis.normalize_or_zero().dot(bay.out) > 0.7
                && (p.at.y - foot.y).abs() < bay.high
                && (p.at - foot).dot(bay.across / wide).abs() < NEAR
                && (p.at - foot).dot(bay.out).abs() < 1.0
        });
        if taken {
            continue;
        }
        let list: &[u32] = if bay.spot.floor == 0 {
            &[IVY, LADDER, SHELF, NET, OARS, BASKETS, IVY, STRINGS]
        } else {
            &[WASHING, WASHING, STRINGS, WASHING, SHELF, WASHING, BASKETS]
        };
        let kind = list[(roll(n + 1) >> 3) as usize % list.len()];
        // (Two of each kind: a city shows hundreds and builds sixteen.)
        let seed = kind + KINDS * (roll(n + 2) % 2);
        let piece = KitPiece::new("wall_things", Style::Timber)
            .sized([1.5, 2.4, 0.4])
            .seed(seed);
        let at = bend(foot + bay.out * WALL, plan);
        let rot = Quat::from_rotation_y(bay.out.x.atan2(bay.out.z));
        out.push((
            piece,
            Transform {
                translation: at.as_dvec3(),
                rotation: rot,
                ..Transform::default()
            },
        ));
        hung[usize::from(!front)] += 1;
    }
    out
}

/// How far the boards of a wall stand out from its line, meters.
const WALL: f32 = 0.07;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::house::{SHOP, plan, traits};
    use engine_core::math::Vec3;

    #[test]
    fn it_hangs_on_bare_walls_only() {
        let mut found = [0usize; KINDS as usize];
        for seed in 0..60 {
            let piece = KitPiece::new("house", Style::Timber)
                .sized([7.8, 5.6, 8.0])
                .seed(seed)
                .flags(if seed % 3 == 0 { SHOP } else { 0 });
            let mut piece = piece;
            piece.look = "oak".into();
            let laid = plan(&piece, &traits("oak"));
            let dice = |k: u32| (seed * 977 + k * 31).wrapping_mul(0x9e37_79b9) >> 7;
            let things = hangings(&laid, 60, dice);
            assert!(things.len() <= MOST[0] + MOST[1], "{} things", things.len());
            for (thing, t) in &things {
                found[(thing.seed % KINDS) as usize] += 1;
                let out = t.rotation * Vec3::Z;
                let bare = laid.bays.iter().any(|b| {
                    let foot = b.low + b.across * 0.5;
                    b.out.dot(out) > 0.99
                        && foot.distance(t.translation.as_vec3()) < 0.45
                        && laid.fill(b.spot) == Fill::Wall
                });
                assert!(bare, "house {seed}: {} at {}", thing.seed, t.translation);
            }
            assert_eq!(things, hangings(&laid, 60, dice), "the same again");
        }
        println!("{found:?}");
        assert!(
            found.iter().all(|&n| n > 0),
            "one kind never hangs: {found:?}"
        );
    }
}
