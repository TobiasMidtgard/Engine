//! The long galleries on the fronts of Vantress's houses of parts, with the stairs outside that
//! go up to them, and what hangs on the bare walls beside them. They come after everything that
//! is strung over the lanes, and go only where nothing is in their way
//! (`VANTRESS_GALLERIES=off`: the city without them, for a picture of before).

use engine_kit::house::{Gallery, Space, galleries};

use super::*;

/// Something strung through the air: its ends, how far it hangs through, and how far under and
/// over it it needs to be clear (who rides or walks on it, what is pegged to it).
#[derive(Debug, Clone, Copy)]
pub(super) struct Strung {
    from: DVec3,
    to: DVec3,
    sag: f64,
    under: f64,
    over: f64,
}

thread_local! {
    /// Every line the builders have strung since the list was last emptied.
    static AIR: std::cell::RefCell<Vec<Strung>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Every line strung so far.
pub(super) fn strung() -> Vec<Strung> {
    AIR.with(|a| a.borrow().clone())
}

pub(super) fn clear_the_air() {
    AIR.with(|a| a.borrow_mut().clear());
}

/// [`crate::shots_vantress::rope_line`], noted in [`AIR`].
pub(super) fn rope_line(world: &mut World, from: DVec3, to: DVec3, sag: f32, kind: u32, seed: u32) {
    let (under, over) = match kind {
        layers::ZIPLINE => (HANGS, 0.3),
        layers::TIGHTROPE => (0.3, 2.0),
        layers::LANTERNS => (0.75, 0.15),
        _ => (1.2, 0.15),
    };
    AIR.with(|a| {
        a.borrow_mut().push(Strung {
            from,
            to,
            sag: sag as f64,
            under,
            over,
        })
    });
    crate::shots_vantress::rope_line(world, from, to, sag, kind, seed);
}

impl Strung {
    /// Whether it goes through `space`.
    pub(super) fn crosses(&self, space: &Space) -> bool {
        let long = self.from.distance(self.to);
        // (Most hang at the other end of the city.)
        let mid = (self.from + self.to) * 0.5;
        if mid.distance(space.at) > long * 0.5 + space.half[0].hypot(space.half[1]) + 6.0 {
            return false;
        }
        let steps = (long / 0.25).ceil().max(1.0) as u32;
        (0..=steps).any(|n| {
            let t = n as f64 / steps as f64;
            let p = self.from.lerp(self.to, t);
            let y = p.y - self.sag * 4.0 * t * (1.0 - t) + self.over;
            space.holds(p.with_y(y), self.under + self.over, 0.2)
        })
    }
}

impl Set {
    /// What it takes up; a catwalk with who walks on it.
    pub(super) fn space(&self) -> Space {
        let head = if self.what == "catwalk" { 0.9 } else { 0.0 };
        Space {
            at: self.at - DVec3::Y * self.tall.1,
            yaw: self.yaw,
            half: [self.half.0, self.half.1],
            tall: self.tall.0 + self.tall.1 + head,
        }
    }
}

fn wanted() -> bool {
    std::env::var("VANTRESS_GALLERIES").as_deref() != Ok("off")
}

/// The dice of the houses of parts, one after another as they stand in their rafts' rows, each
/// with its place in the list.
pub(super) fn homes(
    houses: &[House],
) -> impl Iterator<Item = (usize, &House, &Made, impl Fn(u32) -> u32)> {
    let mut row = ((i32::MIN, 0), 0);
    houses.iter().enumerate().filter_map(move |(n, house)| {
        row = if row.0 == house.raft {
            (row.0, row.1 + 1)
        } else {
            (house.raft, 0)
        };
        let ((i, j), k) = row;
        let made = house.made.as_ref()?;
        Some((n, house, made, move |salt: u32| hash(i * 5 + k, j, salt)))
    })
}

/// Which of the houses have a gallery, and where: about half of those that have room for one,
/// none in Argent Heights.
pub(super) fn planned_galleries(houses: &[House], quays: &Quays) -> Vec<(usize, Gallery)> {
    let set = SET.with(|s| s.borrow().clone());
    let air = strung();
    // (Every house's own box is in the list, and so is each gallery once it is up.)
    let mut stands: Vec<(Option<&Set>, Space)> = set.iter().map(|s| (Some(s), s.space())).collect();
    let mut out = Vec::new();
    for (n, house, made, h) in homes(houses) {
        let share = match cell(house.raft.0, house.raft.1) {
            b'A' => 0,
            b'K' | b'T' => 62,
            _ => 74,
        };
        if h(194) % 100 >= share {
            continue;
        }
        let near: Vec<Space> = stands
            .iter()
            .filter(|(of, s)| {
                let own = of.is_some_and(|s| s.what == "house" && s.at == house.at);
                !own && s.at.with_y(0.0).distance(house.at.with_y(0.0))
                    < s.half[0].hypot(s.half[1]) + house.r * 1.5 + 5.0
            })
            .map(|(_, s)| *s)
            .collect();
        let roll = |q: u32| h(195 + q) >> 4;
        let fits = |g: &Gallery| {
            g.spaces(house.at, house.yaw).iter().all(|space| {
                // (What stands on the deck: a stair, the posts of its landing.)
                let grounded = space.at.y < house.at.y + 0.5;
                let turn = DQuat::from_rotation_y(space.yaw);
                let footed = || {
                    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                        .into_iter()
                        .all(|(x, z)| {
                            let own = DVec3::new(x * space.half[0], 0.0, z * space.half[1]);
                            let (i, j) = raft_at(space.at + turn * own);
                            present(i, j)
                        })
                        && !quays.stood_in(space.at, space.half[0].max(space.half[1]) * 2.0)
                };
                (!grounded || footed())
                    && !near.iter().any(|s| s.meets(space))
                    && !air.iter().any(|line| line.crosses(space))
            })
        };
        let Some(gallery) = galleries(&made.plan, made.piece.cover, roll)
            .into_iter()
            .find(fits)
        else {
            continue;
        };
        stands.extend(
            gallery
                .spaces(house.at, house.yaw)
                .into_iter()
                .map(|s| (None, s)),
        );
        out.push((n, gallery));
    }
    out
}

/// Builds the galleries, noted in [`SET`], and hangs on the bare walls of the houses of parts
/// what their people hang there ([`house::hangings`]): most in the poor wards by the water, next
/// to nothing in Argent Heights, and nothing behind a gallery. Returns how many galleries there
/// are, how many of them with a roof and how many with a stair.
pub(super) fn dress_fronts(world: &mut World, houses: &[House], quays: &Quays) -> [usize; 3] {
    let up = if wanted() {
        planned_galleries(houses, quays)
    } else {
        Vec::new()
    };
    let mut count = [0; 3];
    let put = |world: &mut World, house: &House, piece: KitPiece, own: Transform| {
        let out = own.rotation * Vec3::Z;
        let at = house.at + DQuat::from_rotation_y(house.yaw) * own.translation;
        let yaw = house.yaw + (out.x as f64).atan2(out.z as f64);
        shots_kit::kit(world, piece, at, yaw);
    };
    for (n, gallery) in &up {
        let house = &houses[*n];
        for s in gallery.spaces(house.at, house.yaw) {
            SET.with(|set| {
                set.borrow_mut().push(Set {
                    what: "long_gallery".into(),
                    at: s.at,
                    yaw: s.yaw,
                    half: (s.half[0], s.half[1]),
                    tall: (s.tall, 0.0),
                })
            });
        }
        count[0] += 1;
        count[1] +=
            usize::from(gallery.pieces[0].0.flags & engine_kit::pieces::gallery::ROOFED != 0);
        count[2] += usize::from(gallery.pieces.len() > 1);
        if tell() {
            engine::core::log::info!(
                "gallery on floor {} at {:.1} {:.1}, {} pieces, {:?}",
                gallery.floor,
                house.at.x,
                house.at.z,
                gallery.pieces.len(),
                gallery.pieces[0].0
            );
        }
        for (piece, own) in &gallery.pieces {
            put(world, house, piece.clone(), *own);
        }
    }
    for (n, house, made, h) in homes(houses) {
        let share = match cell(house.raft.0, house.raft.1) {
            b'Y' | b'F' | b'R' | b'W' => 62,
            b'A' => 10,
            _ => 48,
        };
        let dice = |k: u32| roll_of(h(192) as i32, k as i32, 193);
        let gallery = up.iter().find(|g| g.0 == n).map(|g| &g.1);
        for (piece, own) in house::hangings(&made.plan, share, dice) {
            if gallery.is_none_or(|g| !g.hides(&own)) {
                put(world, house, piece, own);
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A good share of the houses have a gallery, some with a stair up to it, and none of them
    /// runs into anything: a neighbour, a lamp post, a catwalk, a line, the next gallery. The
    /// roofs' rain comes down beside them.
    #[test]
    fn galleries_hang_where_nothing_is_in_their_way() {
        SET.with(|s| s.borrow_mut().clear());
        clear_the_air();
        let (sizes, houses, masts, ..) = super::super::tests::planned();
        let quays = Quays::of(&sizes, &crossings(&sizes));
        let mut world = World::new();
        world.insert_resource(engine::core::registry::TypeRegistry::default());
        strings(&mut world, &houses);
        high_road(&mut world, &sizes, &houses, &masts, &quays.twins);
        let before = SET.with(|s| s.borrow().clone());
        let air = AIR.with(|a| a.borrow().clone());
        assert!(air.len() > 100, "only {} lines", air.len());
        let up = planned_galleries(&houses, &quays);
        let mut spaces: Vec<(usize, Space)> = Vec::new();
        for (n, gallery) in &up {
            let house = &houses[*n];
            for space in gallery.spaces(house.at, house.yaw) {
                for t in &before {
                    let own = t.what == "house" && t.at == house.at;
                    assert!(own || !t.space().meets(&space), "{t:?} in {space:?}");
                }
                assert!(!air.iter().any(|line| line.crosses(&space)), "{space:?}");
                let other = spaces.iter().find(|(o, s)| o != n && s.meets(&space));
                assert!(other.is_none(), "{other:?} in {space:?}");
                spaces.push((*n, space));
            }
        }
        let made = homes(&houses).count();
        let [all, roofed, climbed] = dress_fronts(&mut world, &houses, &quays);
        println!("{all} galleries on {made} houses, {roofed} with a roof, {climbed} with a stair");
        assert_eq!(all, up.len());
        assert!(all > 80 && roofed > 20 && climbed > 5);
        // The rain comes down beside them.
        let set = SET.with(|s| s.borrow().clone());
        let up: Vec<_> = set.iter().filter(|s| s.what == "long_gallery").collect();
        for d in drains(&houses, &quays, &set) {
            let (hook, foot) = (d.hook(), d.foot());
            let into = up.iter().find(|s| s.blocks(foot, 0.05, hook.y - foot.y));
            assert!(
                into.is_none(),
                "a chain at {foot} comes down through {into:?}"
            );
        }
    }
}
