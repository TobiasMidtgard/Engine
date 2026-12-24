//! The land round a city: fields in blocks with lanes between them, hedges, copses and trees
//! standing alone, so that from the walls one looks out over a country somebody lives off and
//! not over a green plain.

use engine::prelude::*;
use engine_kit::{KitPiece, Style};

use crate::shots_arena_city::{hash, unit};
use crate::shots_kit::kit;
use crate::shots_vantress_city::grow;

/// A field's length and width, meters, and the lane between one block of them and the next.
const FIELD: (f64, f64) = (48.0, 30.0);
const LANE: f64 = 7.0;
/// How many fields a block has each way.
const BLOCK: (i32, i32) = (2, 3);

/// Where the land is and what grows on it.
pub(crate) struct Country<'a> {
    /// The middle of it, on the ground, and how far it reaches from there.
    pub middle: DVec3,
    pub reach: f64,
    /// The way its fields run.
    pub yaw: f64,
    /// Of a hundred places for a field, how many are tilled; the rest is pasture and copses.
    pub tilled: u32,
    /// Its trees, by the foliage module's names, and how tall each grows.
    pub trees: &'a [(&'static str, f64)],
    /// What is not open land: the city, its roads, hills and waters.
    pub taken: &'a dyn Fn(DVec3) -> bool,
}

/// Lays out the land. Returns how many fields and how many trees there are.
/// `CITY_COUNTRY=off` leaves it bare, for a picture of before.
pub(crate) fn country(world: &mut World, land: &Country) -> [usize; 2] {
    let mut count = [0; 2];
    if std::env::var("CITY_COUNTRY").as_deref() == Ok("off") {
        return count;
    }
    let turn = DQuat::from_rotation_y(land.yaw);
    let block = (
        FIELD.0 * BLOCK.0 as f64 + LANE,
        FIELD.1 * BLOCK.1 as f64 + LANE,
    );
    let n = (land.reach / block.0).ceil() as i32 * BLOCK.0;
    let m = (land.reach / block.1).ceil() as i32 * BLOCK.1;
    let mut plant = |world: &mut World, at: DVec3, seed: (i32, i32)| {
        if (land.taken)(at) || land.trees.is_empty() {
            return;
        }
        let (name, tall) = land.trees[hash(seed.0, seed.1, 57) as usize % land.trees.len()];
        grow(
            world,
            name,
            at,
            tall * (0.7 + 0.45 * unit(seed.0, seed.1, 58)),
        );
        count[1] += 1;
    };
    let mut fields = 0;
    for i in -n..n {
        for j in -m..m {
            let (bi, bj) = (i.div_euclid(BLOCK.0), j.div_euclid(BLOCK.1));
            let own = DVec3::new(
                (i as f64 + 0.5) * FIELD.0 + bi as f64 * LANE,
                0.0,
                (j as f64 + 0.5) * FIELD.1 + bj as f64 * LANE,
            );
            if own.length() > land.reach {
                continue;
            }
            let place = |x: f64, z: f64| land.middle + turn * (own + DVec3::new(x, 0.0, z));
            let (a, c) = (FIELD.0 * 0.5, FIELD.1 * 0.5);
            let open = [(0.0, 0.0), (-a, -c), (a, -c), (a, c), (-a, c)]
                .into_iter()
                .all(|(x, z)| !(land.taken)(place(x, z)));
            // The farm tracks between the blocks.
            let track = |world: &mut World, x: f64, z: f64, long: f64, turned: f64| {
                let ends = [-0.5, 0.0, 0.5].map(|t| {
                    let (dx, dz) = if turned > 0.0 { (0.0, t) } else { (t, 0.0) };
                    place(x + dx * long, z + dz * long)
                });
                if !ends.into_iter().any(|p| (land.taken)(p)) {
                    let piece = KitPiece::new("field", Style::Timber)
                        .sized([long as f32, 0.3, 3.6])
                        .flags(engine_kit::pieces::fields::TRACK);
                    kit(world, piece, place(x, z), land.yaw + turned);
                }
            };
            let (first, last) = (
                i.rem_euclid(BLOCK.0) == 0,
                i.rem_euclid(BLOCK.0) == BLOCK.0 - 1,
            );
            if j.rem_euclid(BLOCK.1) == 0 {
                // (Each reaches to the middle of the crossing at its block's end.)
                let extra = if first || last { LANE * 0.5 } else { 0.0 };
                let off = if first { -0.5 } else { 0.5 } * extra;
                track(world, off, -c - LANE * 0.5, FIELD.0 + extra, 0.0);
            }
            if first {
                track(
                    world,
                    -a - LANE * 0.5,
                    0.0,
                    FIELD.1,
                    std::f64::consts::FRAC_PI_2,
                );
            }
            let roll = hash(i, j, 55);
            if open && roll % 100 < land.tilled {
                // (Neighbours in a block mostly carry the same crop, as one farm sows them.)
                let kind = if roll.is_multiple_of(3) {
                    roll / 100
                } else {
                    hash(bi, bj, 56)
                } % engine_kit::pieces::fields::KINDS;
                let piece = KitPiece::new("field", Style::Timber)
                    .sized([FIELD.0 as f32, 0.3, FIELD.1 as f32])
                    .seed(kind + engine_kit::pieces::fields::KINDS * (roll / 700 % 2));
                kit(world, piece, place(0.0, 0.0), land.yaw);
                fields += 1;
                // A tree in its hedge now and then.
                if roll.is_multiple_of(4) {
                    plant(world, place(-a + 1.0, c * 0.5), (i, j));
                }
            } else if roll % 7 < 3 {
                // A copse, or two or three trees on the pasture.
                let many = if roll.is_multiple_of(7) { 7 } else { 2 };
                for k in 0..many {
                    let (x, z) = (unit(i * 9 + k, j, 59) - 0.5, unit(i * 9 + k, j, 60) - 0.5);
                    plant(world, place(x * a * 1.3, z * c * 1.5), (i * 9 + k, j));
                }
            }
        }
    }
    count[0] = fields;
    count
}
