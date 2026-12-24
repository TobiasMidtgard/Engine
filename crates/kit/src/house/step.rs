//! What stands on the ground along the walls of a house of parts: a bench or pots by the door,
//! flowers under a window, split logs against a bare wall, a wash tub, a cask under the
//! downpipe, a shop's goods under its window. Never before a door, nor at the foot of a ladder. Like what hangs on its walls
//! ([`super::hangings`]) they are pieces of their own.

use engine_core::math::{Quat, Vec3};
use engine_core::transform::Transform;

use super::{Bay, Fill, Plan};
use crate::pieces::hung::{IVY, KINDS, LADDER, NET, OARS};
use crate::pieces::square::WEATHERED;
use crate::{KitPiece, Style};

/// What stands along the front and along another wall at most.
const MOST: [usize; 2] = [4, 3];
/// How far the foot of a wall stands out from its line, and what is left free between two
/// things and at the ends of a stretch (a door leaves some of its own bay free), meters.
const FOOT: f32 = 0.1;
const FREE: f32 = 0.06;

/// One kind of thing.
struct Thing {
    piece: &'static str,
    size: [f32; 3],
    /// How much of the wall it takes and of the ground before it, meters.
    takes: [f32; 2],
    /// How many different ones there are. (A town shows hundreds and builds a few.)
    kinds: u32,
    /// How often it is chosen, at the front and along the other walls, and both at a fine house.
    often: [[u32; 2]; 2],
    /// It is as high as a window: it stands before a bare wall only.
    high: bool,
}

const fn thing(
    piece: &'static str,
    size: [f32; 3],
    takes: [f32; 2],
    kinds: u32,
    often: [[u32; 2]; 2],
    high: bool,
) -> Thing {
    Thing {
        piece,
        size,
        takes,
        kinds,
        often,
        high,
    }
}

const THINGS: [Thing; 9] = [
    thing(
        "stoop",
        [1.7, 0.9, 0.6],
        [1.72, 0.56],
        6,
        [[30, 6], [8, 0]],
        false,
    ),
    thing(
        "door_pots",
        [1.3, 1.6, 0.6],
        [1.4, 0.56],
        5,
        [[18, 3], [44, 14]],
        false,
    ),
    thing(
        "flower_border",
        [1.6, 0.9, 0.5],
        [1.68, 0.5],
        4,
        [[24, 16], [24, 30]],
        false,
    ),
    thing(
        "woodpile",
        [2.0, 1.7, 0.7],
        [2.2, 0.8],
        2,
        [[12, 30], [0, 0]],
        true,
    ),
    thing(
        "wash_tub",
        [1.9, 0.8, 1.2],
        [1.9, 1.2],
        2,
        [[7, 12], [0, 0]],
        false,
    ),
    thing(
        "barrel",
        [0.6, 0.9, 0.6],
        [0.7, 0.7],
        2,
        [[9, 9], [4, 10]],
        false,
    ),
    thing(
        "crate",
        [0.7, 0.7, 0.7],
        [0.8, 0.8],
        2,
        [[8, 8], [3, 6]],
        false,
    ),
    thing(
        "timber_stack",
        [3.2, 0.5, 0.9],
        [3.3, 1.0],
        2,
        [[0, 12], [0, 0]],
        false,
    ),
    thing(
        "cart",
        [2.8, 1.3, 1.5],
        [3.0, 1.7],
        2,
        [[0, 8], [0, 6]],
        false,
    ),
];
/// A shop's goods under its window, how much of the wall they take and of the ground.
const GOODS: ([f32; 3], [f32; 2]) = ([2.0, 1.1, 0.7], [2.0, 0.7]);

/// A stretch of a wall on the ground with no door in it: its left end for who looks at it, the
/// way along it, its length, out of the house, and its bays.
struct Run<'a> {
    from: Vec3,
    way: Vec3,
    len: f32,
    out: Vec3,
    bays: Vec<&'a Bay>,
}

/// The stretches without a door or a shop along the walls of `plan`.
fn runs(plan: &Plan) -> Vec<Run<'_>> {
    let mut out: Vec<Run<'_>> = Vec::new();
    let mut open = None;
    for bay in plan.bays.iter().filter(|b| b.spot.floor == 0) {
        if matches!(plan.fill(bay.spot), Fill::Door | Fill::Shop) {
            open = None;
            continue;
        }
        let next = Some((bay.spot.side, bay.spot.bay));
        match out.last_mut().filter(|_| open == next) {
            Some(run) => {
                run.len += bay.across.length();
                run.bays.push(bay);
            }
            None => out.push(Run {
                from: bay.low,
                way: bay.across.normalize_or_zero(),
                len: bay.across.length(),
                out: bay.out,
                bays: vec![bay],
            }),
        }
        open = Some((bay.spot.side, bay.spot.bay + 1));
    }
    out
}

/// What stands along the walls of the house laid out in `plan`, each thing in the house's own
/// frame with its foot at the height 0: something on `share` in a hundred of the free stretches
/// of its front, on two thirds as many elsewhere, and goods before most shops. At a `fine` house
/// it is pots and flowers more than firewood and tubs. `hung` is what hangs on the walls. `roll`
/// are the dice: any number of them, the same ones each time.
pub fn doorsteps(
    plan: &Plan,
    share: u32,
    fine: bool,
    hung: &[(KitPiece, Transform)],
    roll: impl Fn(u32) -> u32,
) -> Vec<(KitPiece, Transform)> {
    let mut out = Vec::new();
    let mut stood = [0usize; 4];
    // (A shop's window is over the left of its two bays, its door, where it has one, at the
    // right.)
    let shops = plan.parts.iter().filter(|p| p.part == "shop");
    let shops = shops.filter_map(|p| plan.bays.iter().find(|b| Some(b.spot) == p.of));
    for (n, bay) in shops.filter(|b| b.spot.floor == 0).enumerate() {
        let n = 900 + n as u32 * 4;
        if roll(n) % 100 >= 84 || share == 0 {
            continue;
        }
        let (size, [wide, deep]) = GOODS;
        let along = bay.across.normalize_or_zero() * (FREE + wide * 0.5);
        let at = bay.low + along + bay.out * (FOOT + deep * 0.5);
        out.push((
            KitPiece::new("shop_goods", Style::Timber)
                .sized(size)
                .seed((roll(n + 1) >> 3) % 15 * 25),
            set(at, bay.out, 0.0),
        ));
    }
    for (n, run) in runs(plan).iter().enumerate() {
        let side = usize::from(run.out.z < 0.9);
        let here = &mut stood[run.bays[0].spot.side as usize % 4];
        let share = if side == 0 { share } else { share * 2 / 3 };
        let dice = |k: u32| roll(n as u32 * 40 + k);
        if dice(0) % 100 >= share {
            continue;
        }
        // Where along the stretch something reaches down to the ground: a ladder, a net, ivy, a
        // downpipe.
        let along = |p: Vec3| (p - run.from).dot(run.way);
        let on_it = |p: Vec3| (p - run.from).dot(run.out).abs() < 0.6 && p.y < 2.0;
        let mut feet: Vec<(f32, f32)> = hung
            .iter()
            .filter(|(p, _)| {
                p.piece == "wall_things" && matches!(p.seed % KINDS, LADDER | NET | IVY | OARS)
            })
            .map(|(_, t)| t.translation.as_vec3())
            .filter(|&p| on_it(p))
            .map(|p| (along(p), 0.75))
            .collect();
        let pipes: Vec<f32> = plan
            .parts
            .iter()
            .filter(|p| p.part == "downpipe" && on_it(p.at))
            .map(|p| along(p.at))
            .filter(|at| (-0.3..run.len + 0.3).contains(at))
            .collect();
        let mut stand = |piece: &str, size: [f32; 3], seed: u32, x: f32, deep: f32, turn: f32| {
            let at = run.from + run.way * x + run.out * (FOOT + deep * 0.5);
            let old = if matches!(piece, "barrel" | "crate") {
                WEATHERED
            } else {
                0
            };
            let piece = KitPiece::new(piece, Style::Timber).sized(size);
            out.push((piece.seed(seed * 25).flags(old), set(at, run.out, turn)));
        };
        // The rain off the roof is kept.
        for (k, &pipe) in pipes.iter().enumerate().take(2) {
            let x = pipe.max(0.4).min(run.len - 0.4);
            let free = x > 0.3 && feet.iter().all(|(p, half)| (p - x).abs() > half + 0.4);
            if free && dice(30 + k as u32) % 100 < 34 && *here < MOST[side] {
                let seed = dice(32 + k as u32) % 2;
                stand("rain_barrel", [0.7, 0.8, 0.7], seed, x, 0.76, 0.0);
                feet.push((x, 0.42));
                *here += 1;
            }
        }
        feet.extend(pipes.iter().map(|&x| (x, 0.15)));
        let mut x = FREE;
        for k in 0..4 {
            if *here >= MOST[side] || (k > 0 && dice(2 + k * 5) % 100 >= 74) {
                break;
            }
            // Where a thing `wide` across finds room, from `at` on.
            let room = |mut at: f32, wide: f32, high: bool| {
                loop {
                    let (from, to) = (at, at + wide);
                    if to > run.len - FREE {
                        return None;
                    }
                    let foot = feet
                        .iter()
                        .find(|(p, half)| p + half > from && p - half < to);
                    if let Some((p, half)) = foot {
                        at = p + half + 0.02;
                        continue;
                    }
                    let lit = run.bays.iter().find(|b| {
                        let left = along(b.low);
                        high && plan.fill(b.spot) != Fill::Wall
                            && left < to
                            && left + b.across.length() > from
                    });
                    match lit {
                        Some(b) => at = along(b.low) + b.across.length() + 0.02,
                        None => return Some(at),
                    }
                }
            };
            let fits: Vec<(&Thing, f32)> = THINGS
                .iter()
                .filter(|t| t.often[usize::from(fine)][side] > 0)
                .filter_map(|t| room(x, t.takes[0], t.high).map(|at| (t, at)))
                .collect();
            let all: u32 = fits
                .iter()
                .map(|(t, _)| t.often[usize::from(fine)][side])
                .sum();
            if all == 0 {
                break;
            }
            let mut pick = (dice(3 + k * 5) >> 3) % all;
            let Some(&(t, at)) = fits.iter().find(|(t, _)| {
                let hit = pick < t.often[usize::from(fine)][side];
                pick = pick.saturating_sub(t.often[usize::from(fine)][side]);
                hit
            }) else {
                break;
            };
            // Not always hard against the last one.
            let wide = t.takes[0];
            let loose = (dice(4 + k * 5) % 90) as f32 / 100.0;
            let at = room(at + loose, wide, t.high).unwrap_or(at);
            let seed = (dice(5 + k * 5) >> 4) % t.kinds;
            let askew = match t.piece {
                "flower_border" | "woodpile" => 0.0,
                "crate" => ((dice(6 + k * 5) % 21) as f32 - 10.0) * 0.012,
                _ => ((dice(6 + k * 5) % 9) as f32 - 4.0) * 0.012,
            };
            stand(t.piece, t.size, seed, at + wide * 0.5, t.takes[1], askew);
            *here += 1;
            x = at + wide + FREE;
        }
    }
    out
}

/// On the ground at `at`, its back to a wall that faces `out`.
fn set(at: Vec3, out: Vec3, turn: f32) -> Transform {
    Transform {
        translation: at.with_y(0.0).as_dvec3(),
        rotation: Quat::from_rotation_y(out.x.atan2(out.z) + turn),
        ..Transform::default()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::house::{SHOP, hangings, plan, traits};

    #[test]
    fn it_leaves_doors_free_and_nothing_stands_in_another() {
        let mut found: HashMap<String, usize> = HashMap::new();
        for seed in 0..90 {
            let look = ["oak", "orath", "arena"][seed as usize % 3];
            let mut piece = KitPiece::new("house", Style::Timber)
                .sized([[5.8, 7.8, 9.6][seed as usize % 5 % 3], 5.6, 8.0])
                .seed(seed)
                .flags(if seed % 4 == 0 { SHOP } else { 0 });
            piece.look = look.into();
            let laid = plan(&piece, &traits(look));
            let dice = |k: u32| (seed * 977 + k * 31).wrapping_mul(0x9e37_79b9) >> 7;
            let hung = hangings(&laid, 45, dice);
            let things = doorsteps(&laid, 80, look == "arena", &hung, |k| dice(3000 + k));
            let boxes: Vec<_> = things
                .iter()
                .map(|(p, t)| {
                    *found.entry(p.piece.clone()).or_default() += 1;
                    let wide = match p.piece.as_str() {
                        "rain_barrel" => 0.6,
                        "shop_goods" => GOODS.1[0],
                        key => {
                            let of = THINGS.iter().find(|t| t.piece == key).unwrap();
                            of.takes[0]
                        }
                    };
                    let (way, out) = (t.rotation * Vec3::X, t.rotation * Vec3::Z);
                    (t.translation.as_vec3(), way, out, wide * 0.5)
                })
                .collect();
            for (i, &(at, way, out, half)) in boxes.iter().enumerate() {
                assert_eq!(at.y, 0.0, "on the ground");
                let what = &things[i].0.piece;
                // (From the wall it stands at: a floor above may stand out over it.)
                let wall = laid.bays.iter().find(|b| {
                    let along = (at - b.low).dot(b.across) / b.across.length_squared();
                    b.spot.floor == 0 && b.out.dot(out) > 0.95 && (0.0..1.0).contains(&along)
                });
                let off = wall.map_or(f32::NAN, |b| (at - b.low).dot(b.out));
                assert!((0.3..1.2).contains(&off), "{seed} {what}: {off} m off");
                for b in laid.bays.iter().filter(|b| b.spot.floor == 0) {
                    let mid = b.low + b.across * 0.5;
                    if b.out.dot(out) < 0.95 || laid.fill(b.spot) == Fill::Wall {
                        continue;
                    }
                    let shop = laid.fill(b.spot) == Fill::Shop;
                    let door = laid.fill(b.spot) == Fill::Door || shop && what != "shop_goods";
                    let near = (mid - at).dot(way).abs() < half + b.across.length() * 0.5 - 0.05;
                    let high = what == "woodpile";
                    assert!(
                        !(near && (door || high)),
                        "{seed}: {what} before an opening"
                    );
                }
                for (j, other) in boxes.iter().enumerate().skip(i + 1) {
                    let same = other.2.dot(out) > 0.95;
                    let apart = (other.0 - at).dot(way).abs() + 0.02 >= half + other.3;
                    assert!(!same || apart, "{seed}: {what} in {}", things[j].0.piece);
                }
            }
            let again = doorsteps(&laid, 80, look == "arena", &hung, |k| dice(3000 + k));
            assert_eq!(things, again, "the same again");
        }
        println!("{found:?}");
        for t in &THINGS {
            assert!(found.contains_key(t.piece), "no {} anywhere", t.piece);
        }
        assert!(found.contains_key("rain_barrel") && found.contains_key("shop_goods"));
    }
}
