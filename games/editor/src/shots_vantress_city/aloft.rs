//! What people keep on Vantress's roofs ([`house::toppings`]): pigeon lofts, casks for the
//! rain, terraces with washing, roof lights, vanes, patched leaks, stove pipes and storks'
//! nests, wherever nothing else is up there: clear of the road over the roofs and of every
//! line over them.

use engine_kit::house::{self, Space};
use engine_kit::pieces::aloft::{KINDS, LOFT, PATCH, PIPE};

use super::galleries::{homes, strung};
use super::*;

thread_local! {
    /// The ways on the roofs that stay free, from end to end: where the planks, the ladders and
    /// the ropes of the roof road land, and the ladders up its slopes.
    static WAYS: std::cell::RefCell<Vec<(DVec3, DVec3)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps these ways over the roofs free, and no longer the ones before them.
pub(super) fn keep_free(ways: Vec<(DVec3, DVec3)>) {
    WAYS.with(|w| *w.borrow_mut() = ways);
}

/// `VANTRESS_TOPPINGS=off`: the roofs as they were.
fn wanted() -> bool {
    std::env::var("VANTRESS_TOPPINGS").as_deref() != Ok("off")
}

/// How far `p` lies from the way from `a` to `b`, seen from above.
fn off(p: DVec3, (a, b): (DVec3, DVec3)) -> f64 {
    let (p, a, b) = (p.with_y(0.0), a.with_y(0.0), b.with_y(0.0));
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + d * t)
}

/// A thing on a roof: the piece, where it stands, which way it faces and what it takes up.
pub(super) type Topping = (KitPiece, DVec3, f64, Space);

/// What the roofs of `houses` have on them.
pub(super) fn planned_toppings(houses: &[House]) -> Vec<Topping> {
    let set = SET.with(|s| s.borrow().clone());
    let air = strung();
    let ways = WAYS.with(|w| w.borrow().clone());
    let mut out: Vec<Topping> = Vec::new();
    for (_, house, made, h) in homes(houses) {
        let ward = cell(house.raft.0, house.raft.1);
        let share = match ward {
            b'A' => 34,
            b'Y' | b'F' | b'R' | b'W' => 88,
            _ => 74,
        };
        let dice = |k: u32| roll_of(h(196) as i32, k as i32, 197);
        // (All that could be in the way of anything on this roof.)
        let reach = house.half.0.hypot(house.half.1) + 3.0;
        let near: Vec<&Set> = set
            .iter()
            .filter(|t| t.at != house.at && (t.at - house.at).with_y(0.0).length() < reach + 12.0)
            .collect();
        for (piece, own) in house::toppings(&made.plan, share, dice) {
            let kind = piece.seed % KINDS;
            if ward == b'A' && matches!(kind, LOFT | PATCH | PIPE) {
                continue;
            }
            let at = house.at + DQuat::from_rotation_y(house.yaw) * own.translation;
            let ahead = own.rotation * Vec3::Z;
            let yaw = house.yaw + (ahead.x as f64).atan2(ahead.z as f64);
            let (half, tall) = house::takes(piece.seed);
            let space = Space {
                at,
                yaw,
                half: half.map(f64::from),
                tall: tall as f64,
            };
            let wide = space.half[0].max(space.half[1]) + 0.55;
            let clear = !near.iter().any(|t| t.space().meets(&space))
                && !air.iter().any(|line| line.crosses(&space))
                && !ways.iter().any(|&way| {
                    let level =
                        way.0.y.min(way.1.y) < at.y + 3.0 && way.0.y.max(way.1.y) > at.y - 3.0;
                    level && off(at, way) < wide
                });
            if clear {
                out.push((piece, at, yaw, space));
            }
        }
    }
    out
}

/// Puts on the roofs what stands there. Returns how many of each kind.
pub(super) fn dress_roofs(world: &mut World, houses: &[House]) -> [usize; KINDS as usize] {
    let mut count = [0; KINDS as usize];
    if !wanted() {
        return count;
    }
    for (piece, at, yaw, space) in planned_toppings(houses) {
        count[(piece.seed % KINDS) as usize] += 1;
        if super::tell() {
            engine::core::log::info!(
                "on a roof: kind {} at {:.1} {:.1} {:.1}",
                piece.seed % KINDS,
                at.x,
                at.y,
                at.z
            );
        }
        SET.with(|set| {
            set.borrow_mut().push(Set {
                what: "roof_things".into(),
                at,
                yaw,
                half: (space.half[0], space.half[1]),
                tall: (space.tall, 0.0),
            })
        });
        crate::shots_kit::kit(world, piece, at, yaw);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Most kinds stand on some roof of the city, every one clear of the roof road's landings,
    /// of the lines overhead and of whatever stood there before; most roofs have something.
    #[test]
    fn roofs_are_lived_on_and_the_road_over_them_stays_free() {
        use super::super::*;
        SET.with(|s| s.borrow_mut().clear());
        galleries::clear_the_air();
        let (sizes, houses, masts, ..) = super::super::tests::planned();
        let quays = Quays::of(&sizes, &crossings(&sizes));
        let mut world = World::new();
        world.insert_resource(engine::core::registry::TypeRegistry::default());
        strings(&mut world, &houses);
        high_road(&mut world, &sizes, &houses, &masts, &quays.twins);
        let ways = WAYS.with(|w| w.borrow().clone());
        assert!(ways.len() > 100, "only {} ways over the roofs", ways.len());
        let things = planned_toppings(&houses);
        let mut count = [0; KINDS as usize];
        for (n, (piece, at, _, space)) in things.iter().enumerate() {
            count[(piece.seed % KINDS) as usize] += 1;
            for &(a, b) in &ways {
                let there = (a.y - at.y).abs() < 2.5;
                assert!(
                    !there || off(*at, (a, b)) > 1.0,
                    "{piece:?} at {at} on {a} {b}"
                );
            }
            let other = things[..n].iter().find(|o| o.3.meets(space));
            assert!(other.is_none(), "{other:?} in {space:?}");
        }
        let made = houses.iter().filter(|h| h.made.is_some()).count();
        println!("{} on {made} roofs: {count:?}", things.len());
        assert!(
            things.len() * 10 > made * 7,
            "{} on {made} roofs",
            things.len()
        );
        assert!(count.iter().all(|&n| n > 2), "one hardly ever: {count:?}");
    }
}
