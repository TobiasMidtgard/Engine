//! `--script keth_veyra`: Keth Veyra, the Hundred-Gate City, laid out after its district plan
//! (`wiki/src/images/cities/plans/keth-veyra.svg`) and its pictures
//! (`wiki/src/images/cities/keth-veyra*.jpg`).
//!
//! The city is a dam. It crosses the gorge from north to south, the reservoir behind it to
//! the east and the valley before it to the west, so its stepped face (the Wet Face) looks
//! west, down the river. Five spillways come down that face between pairs of tall
//! buttresses; between them the face climbs in five terraces of houses to the crest, with
//! galleries (the Deep Streets) opening in the walls and a ramp from each terrace to the
//! next. On the crest stand the gate houses over the spillways (the Gateworks), the three
//! rookery towers (Rookery Crown) and, at the south end, the six keepers' halls and the
//! Covenant Hall (Keepers' Rise). The reservoir carries raft farms, islands and the work
//! harbour (Reservoir Range). At the dam's foot on the north bank lies Lowgate with its
//! wharves; downstream on the south bank Dry Foot, the foreigners' market; beyond them the
//! orchards and mills of the Mist Terraces. The kit builds the dam, the gorge and the water;
//! what stands on them is generated models from `assets/fetched/city/keth/parts`
//! (`sizes.txt` there lists each one's width, height and depth). A model this machine lacks
//! is left out. The Codex's dam is some 2.4 km long; this one is a quarter of that, as the
//! pictures show it, with buildings full size.
//!
//! +X is west (downstream), +Z north.

use std::f64::consts::PI;
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::dam;
use engine_kit::{Cover, KitPiece, Style};

use crate::city_fill::{self, Living, Plot, Street};
use crate::shots::{ShotScript, Step};
use crate::shots_arena_city::{Sizes, hash, lamp, model_in, unit};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where the generated models are, under the assets folder: Keth Veyra's own, then Orath's
/// (stalls, tents, gate, olive tree, lamp), Arena City's (cypress) and the Basin's.
const SETS: &[&str] = &[
    "fetched/city/keth",
    "fetched/city/orath",
    "fetched/city/arena",
    "fetched/city/basin",
];
/// Half the dam's length at the river: the gorge's sides start here and step back as they
/// climb.
pub(crate) const HALF: f64 = 280.0;
/// The crest: its height over the river, its downstream edge and its width.
pub(crate) const CREST_Y: f64 = 72.0;
pub(crate) const CREST_X: f64 = 10.0;
pub(crate) const CREST_W: f64 = 24.0;
/// The terraces of the face under the crest: how many, each one's rise and depth.
pub(crate) const STEPS: i32 = 5;
pub(crate) const RISE: f64 = 12.0;
pub(crate) const DEEP: f64 = 15.0;
/// The reservoir's surface.
const LAKE_Y: f64 = 66.0;
/// The spillways: where each crosses the dam and how wide it is.
pub(crate) const SPILLS: [(f64, f64); 5] = [
    (-208.0, 16.0),
    (-104.0, 16.0),
    (0.0, 22.0),
    (104.0, 16.0),
    (208.0, 16.0),
];
/// How far a buttress stands off its spillway's edge, and how wide it is.
const BUTTRESS: f64 = 5.0;
/// The steps of the gorge's sides: how many, and each one's depth (they rise as the dam's).
pub(crate) const SIDES: i32 = 6;
pub(crate) const SIDE_DEEP: f64 = 18.0;
/// The valley floor's height over the river, and half the river's width.
pub(crate) const FLOOR_Y: f64 = 1.2;
pub(crate) const RIVER_HALF: f64 = 85.0;
/// The turns that face a piece's +Z west (downstream), east, north and south.
const WEST: f64 = PI * 0.5;
const EAST: f64 = -PI * 0.5;
const NORTH: f64 = 0.0;
const SOUTH: f64 = PI;

/// One of the city's models at `at`, turned `yaw` and scaled, if this machine has it.
/// `KETH_PARTS` names another folder beside `parts` to look in first.
fn model(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f64) -> Option<Entity> {
    model_in(world, SETS, "KETH_PARTS", name, at, yaw, scale)
}

fn piece(key: &str, size: [f64; 3], flags: u32, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, Style::Castle);
    p.size = [size[0] as f32, size[1] as f32, size[2] as f32];
    p.flags = flags;
    p.seed = seed;
    p
}

/// Terrace `k`'s downstream edge (0 is the lowest; [`STEPS`] is the crest) and its paving's
/// height.
pub(crate) fn step_x(k: i32) -> f64 {
    CREST_X + DEEP * (STEPS - k) as f64
}

pub(crate) fn step_top(k: i32) -> f64 {
    RISE * (k + 1) as f64
}

/// The stretches of the face between the spillways' buttresses, out to `end` either way.
pub(crate) fn bays(end: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut from = -end;
    for (at, wide) in SPILLS {
        let off = wide * 0.5 + BUTTRESS + 0.5;
        out.push((from, at - off));
        from = at + off;
    }
    out.push((from, end));
    out
}

/// The dam itself, the gorge it stands in and the water either side of it.
fn the_dam(world: &mut World) {
    let v = DVec3::new;
    let end = HALF + SIDE_DEEP * SIDES as f64;
    // The crest, and the strip of its upstream face that shows over the reservoir.
    kit(
        world,
        piece("dam_step", [end * 2.0, RISE, CREST_W], 0, 1),
        v(CREST_X, CREST_Y - RISE, 0.0),
        WEST,
    );
    kit(
        world,
        piece("dam_step", [end * 2.0, 10.0, 3.0], 0, 2),
        v(CREST_X - CREST_W, CREST_Y - 10.0, 0.0),
        EAST,
    );
    // The terraces of the face, bay by bay; every second one has a gallery in its wall.
    for k in 0..STEPS {
        for (i, (z0, z1)) in bays(end).into_iter().enumerate() {
            let flags = if k % 2 == 1 { dam::GALLERY } else { 0 };
            kit(
                world,
                piece(
                    "dam_step",
                    [z1 - z0, RISE, DEEP + 1.0],
                    flags,
                    10 + k as u32 * 8 + i as u32,
                ),
                v(step_x(k), RISE * k as f64, (z0 + z1) * 0.5),
                WEST,
            );
        }
    }
    // The spillways and their buttresses.
    for (i, (at, wide)) in SPILLS.into_iter().enumerate() {
        kit(
            world,
            piece("spillway", [wide, LAKE_Y - 2.0, 88.0], 0, 60 + i as u32),
            v(CREST_X + 88.0, 0.3, at),
            WEST,
        );
        for side in [-1.0, 1.0] {
            kit(
                world,
                piece(
                    "dam_buttress",
                    [BUTTRESS, CREST_Y + 6.0, 95.0],
                    0,
                    70 + i as u32 * 2 + (side > 0.0) as u32,
                ),
                v(
                    CREST_X + 95.0,
                    0.0,
                    at + side * (wide * 0.5 + BUTTRESS * 0.5 + 0.2),
                ),
                WEST,
            );
        }
    }
    // The gorge: rock in steps either side, the high ground behind it and the valley floor.
    for (side, toward_river) in [(1.0, SOUTH), (-1.0, NORTH)] {
        for j in 0..SIDES {
            // The lower steps downstream are the Mist Terraces' farms: turf on top.
            let flags = dam::ROCK | dam::NO_EDGE | if j < 3 { dam::GREEN } else { 0 };
            kit(
                world,
                piece(
                    "dam_step",
                    [1560.0, RISE, SIDE_DEEP + 1.0],
                    flags,
                    90 + j as u32 + (side > 0.0) as u32 * 8,
                ),
                v(720.0, RISE * j as f64, side * (HALF + SIDE_DEEP * j as f64)),
                toward_river,
            );
        }
        kit(
            world,
            piece(
                "dam_step",
                [1560.0, 8.0, 2600.0],
                dam::ROCK | dam::NO_EDGE | dam::GREEN,
                110 + (side > 0.0) as u32,
            ),
            v(720.0, CREST_Y - 8.0, side * end),
            toward_river,
        );
        kit(
            world,
            piece(
                "dam_step",
                [2900.0, FLOOR_Y, 292.0 - RIVER_HALF],
                dam::NO_EDGE | dam::GREEN,
                114 + (side > 0.0) as u32,
            ),
            v(1586.0, 0.0, side * 292.0),
            if side > 0.0 { NORTH } else { SOUTH },
        );
    }
    // The pool under the falls, the river, and the reservoir.
    kit(
        world,
        piece("dam_water", [600.0, 2.5, 52.0], dam::RIVER, 120),
        v(111.0, 0.7, 0.0),
        WEST,
    );
    kit(
        world,
        piece(
            "dam_water",
            [2900.0, 2.5, RIVER_HALF * 2.0],
            dam::RIVER,
            121,
        ),
        v(1586.0, 0.7, 0.0),
        NORTH,
    );
    kit(
        world,
        piece("dam_water", [6000.0, LAKE_Y, 6000.0], 0, 122),
        v(CREST_X - CREST_W - 3000.0, LAKE_Y, 0.0),
        NORTH,
    );
    // Islands of the reservoir.
    let islands: [(f64, f64, f64, f64, f64); 9] = [
        (-240.0, 150.0, 120.0, 12.0, 80.0),
        (-330.0, -60.0, 90.0, 9.0, 60.0),
        (-470.0, 260.0, 150.0, 16.0, 100.0),
        (-560.0, -280.0, 170.0, 18.0, 110.0),
        (-700.0, 40.0, 110.0, 11.0, 70.0),
        (-880.0, 380.0, 220.0, 22.0, 140.0),
        (-930.0, -160.0, 160.0, 15.0, 100.0),
        (-1250.0, 120.0, 260.0, 26.0, 170.0),
        (-1300.0, -520.0, 300.0, 30.0, 190.0),
    ];
    for (i, (x, z, long, high, wide)) in islands.into_iter().enumerate() {
        kit(
            world,
            piece(
                "valley_hill",
                [long, high, wide],
                (i % 2) as u32 * dam::WOODED,
                130 + i as u32,
            ),
            v(x, LAKE_Y - 1.2, z),
            unit(i as i32, 3, 5) * PI,
        );
    }
    // Wooded hills on the high ground either side, and mountains round the horizon.
    for i in 0..22 {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let x = -260.0 + 1700.0 * unit(i, 0, 31);
        let z = side * (end + 280.0 + 760.0 * unit(i, 1, 31));
        kit(
            world,
            piece(
                "valley_hill",
                [
                    220.0 + 260.0 * unit(i, 2, 31),
                    28.0 + 46.0 * unit(i, 3, 31),
                    160.0 + 160.0 * unit(i, 4, 31),
                ],
                if i % 3 == 0 { 0 } else { dam::WOODED },
                150 + i as u32,
            ),
            v(x, CREST_Y - 0.5, z),
            unit(i, 5, 31) * PI,
        );
    }
    for i in 0..36 {
        let a = (i as f64 * 10.0 + 4.0 * unit(i, 0, 41)).to_radians();
        let r = 1700.0 + 800.0 * unit(i, 1, 41);
        let (x, z) = (r * a.cos(), r * a.sin());
        // The valley stays open downstream.
        if x > 0.0 && z.abs() < 520.0 {
            continue;
        }
        kit(
            world,
            piece(
                "valley_hill",
                [
                    700.0 + 600.0 * unit(i, 2, 41),
                    150.0 + 190.0 * unit(i, 3, 41),
                    500.0 + 400.0 * unit(i, 4, 41),
                ],
                dam::WOODED,
                200 + i as u32,
            ),
            v(x, if x < 0.0 { LAKE_Y - 2.0 } else { CREST_Y - 2.0 }, z),
            unit(i, 5, 41) * PI,
        );
    }
}

/// The quarter turn that brings a deep model's better long side to the street.
fn quarter(name: &str) -> f64 {
    match name {
        "terrace_house" => -PI * 0.5,
        _ => PI * 0.5,
    }
}

/// A building standing in the city: its kind, the middle of its foot, the way its front
/// faces and its width, height and depth.
pub(crate) struct House {
    pub name: &'static str,
    pub at: DVec3,
    pub yaw: f64,
    pub size: [f64; 3],
}

/// The house of parts (`engine_kit::house`, look "keth") that stands where the common house
/// `name` stood on a plot `wide` across and `deepest` deep at most; `None` for anything
/// else, which keeps its model.
fn parted(name: &str, wide: f64, deepest: f64, n: i32) -> Option<(KitPiece, [f64; 3])> {
    let floors = match name {
        "terrace_house" => 2 + u32::from(hash(n, 0, 94).is_multiple_of(3)),
        "buttress_house" => 2,
        "low_row" => 1 + hash(n, 0, 93) % 2,
        _ => return None,
    };
    let shop = wide > 5.0 && hash(n, 0, 95).is_multiple_of(5);
    let flags = if shop { engine_kit::house::SHOP } else { 0 };
    city_fill::house_of_parts("keth", wide, deepest, floors, flags, n)
}

/// A row of buildings along the dam (north to south) from `z0` to `z1`, their backs at
/// `back` and their fronts to the west; `pick` names each plot's building.
#[allow(clippy::too_many_arguments)]
fn row_west(
    world: &mut World,
    sizes: &Sizes,
    houses: &mut Vec<House>,
    back: f64,
    y: f64,
    (z0, z1): (f64, f64),
    deepest: f64,
    pick: &dyn Fn(i32) -> &'static str,
) {
    let mut z = z0;
    let mut plot = (back * 3.0 + y) as i32;
    let mut misses = 0;
    while z < z1 && misses < 5 {
        plot += 1;
        let Some(mut size) = sizes.get(pick(plot)) else {
            z += 6.0;
            continue;
        };
        let name = pick(plot);
        // A building much deeper than it is wide stands with its long side to the street.
        let turned = size[2] > size[0] * 1.25;
        if turned {
            size.swap(0, 2);
        }
        let scale = (deepest / size[2]).clamp(0.6, 1.35);
        let wide = size[0] * scale;
        // A common house is merged out of parts, its back to the terrace's wall, wall to
        // wall with the next.
        if let Some((piece, size)) = parted(name, wide.min(z1 - z), deepest, plot) {
            if z + size[0] > z1 {
                misses += 1;
                continue;
            }
            let at = DVec3::new(back + size[2] * 0.5, y, z + size[0] * 0.5);
            kit(world, piece, at, WEST);
            houses.push(House {
                name,
                at,
                yaw: WEST,
                size,
            });
            z += size[0] + 0.04;
            continue;
        }
        // Too wide for what is left of the row: try the next few plots' buildings.
        if z + wide > z1 {
            misses += 1;
            continue;
        }
        let at = DVec3::new(back + size[2] * scale * 0.5, y, z + wide * 0.5);
        let yaw = WEST + if turned { quarter(name) } else { 0.0 };
        if model(world, name, at, yaw, scale).is_some() {
            houses.push(House {
                name,
                at,
                yaw: WEST,
                size: [wide, size[1] * scale, size[2] * scale],
            });
        }
        z += wide + 0.3 + 0.8 * unit(plot, 7, 3);
    }
}

/// A row of buildings along the river (east to west) from `x0` to `x1` at `z`, facing
/// `yaw` (north or south).
#[allow(clippy::too_many_arguments)]
fn row_along(
    world: &mut World,
    sizes: &Sizes,
    houses: &mut Vec<House>,
    z: f64,
    y: f64,
    (x0, x1): (f64, f64),
    yaw: f64,
    pick: &dyn Fn(i32) -> &'static str,
) {
    let mut x = x0;
    let mut plot = (z * 3.0) as i32;
    let mut misses = 0;
    while x < x1 && misses < 5 {
        plot += 1;
        let name = pick(plot);
        let Some(mut size) = sizes.get(name) else {
            x += 6.0;
            continue;
        };
        let turned = size[2] > size[0] * 1.25;
        if turned {
            size.swap(0, 2);
        }
        if let Some((piece, size)) = parted(name, size[0].min(x1 - x), size[2], plot) {
            if x + size[0] > x1 {
                misses += 1;
                continue;
            }
            let at = DVec3::new(x + size[0] * 0.5, y, z);
            kit(world, piece, at, yaw);
            houses.push(House {
                name,
                at,
                yaw,
                size,
            });
            x += size[0] + 0.04;
            continue;
        }
        if x + size[0] > x1 {
            misses += 1;
            continue;
        }
        let at = DVec3::new(x + size[0] * 0.5, y, z);
        let turn = if turned { quarter(name) } else { 0.0 };
        if model(world, name, at, yaw + turn, 1.0).is_some() {
            houses.push(House {
                name,
                at,
                yaw,
                size,
            });
        }
        x += size[0] + 0.8 + 2.0 * unit(plot, 7, 5);
    }
}

/// The Wet Face: a ramp and a row of houses on every terrace of every bay.
fn wet_face(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    const RAMP: f64 = 24.0;
    let pick = |plot: i32| -> &'static str {
        match hash(plot, 2, 77) % 12 {
            0..=5 => "terrace_house",
            6 | 7 => "buttress_house",
            8 | 9 => "harness_workshop",
            10 => "animal_pens",
            _ => "fruit_stall",
        }
    };
    for k in 0..STEPS {
        // Where the gorge's side has not yet risen over this terrace.
        let end = HALF + SIDE_DEEP * (k + 1) as f64 - 3.0;
        let all = bays(end);
        let last = all.len() - 1;
        for (i, (z0, z1)) in all.into_iter().enumerate() {
            let back = step_x(k + 1) + 0.7;
            let y = step_top(k);
            let (mut from, mut to) = (z0 + 1.0, z1 - 1.0);
            // A ramp up to the next terrace, at alternate ends so the way zigzags up the
            // face. The end bays are reached from the gorge's side and need none.
            if i != 0 && i != last {
                let north_end = (k + i as i32) % 2 == 0;
                let (zc, turn) = if north_end {
                    to -= RAMP + 1.0;
                    (z1 - 1.0 - RAMP * 0.5, -PI * 0.5)
                } else {
                    from += RAMP + 1.0;
                    (z0 + 1.0 + RAMP * 0.5, PI * 0.5)
                };
                kit(
                    world,
                    piece(
                        "dam_ramp",
                        [RAMP, RISE, 4.0],
                        0,
                        300 + k as u32 * 8 + i as u32,
                    ),
                    DVec3::new(back + 1.7, y, zc),
                    turn,
                );
            }
            // Two houses of the Deep Streets show their fronts on the second terrace, either
            // side of the middle spillway: the Old Harness House and the Animal Infirmary.
            let landmark = match (k, i) {
                (1, 2) => Some("old_harness_house"),
                (1, 3) => Some("infirmary"),
                _ => None,
            };
            if let Some((name, mut size)) = landmark.and_then(|n| sizes.get(n).map(|s| (n, s))) {
                let turned = size[2] > size[0] * 1.25;
                if turned {
                    size.swap(0, 2);
                }
                let turn = if turned { quarter(name) } else { 0.0 };
                let scale = (11.0 / size[2]).clamp(0.6, 1.0);
                let wide = size[0] * scale;
                let mid = (from + to) * 0.5;
                let at = DVec3::new(back + size[2] * scale * 0.5, y, mid);
                if model(world, name, at, WEST + turn, scale).is_some() {
                    houses.push(House {
                        name,
                        at,
                        yaw: WEST,
                        size: [wide, size[1] * scale, size[2] * scale],
                    });
                }
                let gap = wide * 0.5 + 1.0;
                row_west(
                    world,
                    sizes,
                    houses,
                    back,
                    y,
                    (from, mid - gap),
                    10.5,
                    &pick,
                );
                row_west(world, sizes, houses, back, y, (mid + gap, to), 10.5, &pick);
            } else {
                row_west(world, sizes, houses, back, y, (from, to), 10.5, &pick);
            }
        }
    }
}

/// The crest: the Gateworks' houses over the spillways, the rookery towers and Keepers'
/// Rise.
fn the_crest(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let mid = CREST_X - CREST_W * 0.5;
    for (at, wide) in SPILLS {
        model(world, "gate_house", v(mid + 3.0, CREST_Y, at), WEST, 1.8);
        // The gate wheels, one either side of the house.
        for side in [-1.0, 1.0] {
            model(
                world,
                "gate_wheel",
                v(mid - 3.0, CREST_Y, at + side * (wide * 0.5 + 14.0)),
                NORTH,
                1.3,
            );
        }
    }
    // The Rookery Crown: three broad towers, and between them the chimneys whose heat makes
    // the updraught the Brinewings rise on.
    for z in [52.0, 156.0, 250.0] {
        model(world, "rookery_tower", v(mid, CREST_Y, z), WEST, 0.85);
    }
    for z in [100.0, 204.0] {
        model(world, "island_pavilion", v(mid, CREST_Y, z), WEST, 1.2);
    }
    // The crest road's upstream side: stalls, cargo and trees in tubs between the gate
    // houses, and two short rows of workshops on the southern half.
    let east = CREST_X - CREST_W;
    let mut z = -230.0;
    let mut i = 0;
    const SHOPS: [(f64, f64); 2] = [(-176.0, -136.0), (-72.0, -32.0)];
    // (North of the middle gate the upstream side is the work harbour's quay.)
    while z < 36.0 {
        i += 1;
        let by_gate = SPILLS
            .iter()
            .any(|(at, wide)| (z - at).abs() < wide * 0.5 + 24.0);
        let by_shops = SHOPS.iter().any(|(a, b)| z > a - 3.0 && z < b + 3.0);
        if !by_gate && !by_shops {
            let name = match hash(i, 0, 97) % 5 {
                0 | 1 => "fruit_stall",
                2 => "cargo_stack",
                _ => "cypress_planter",
            };
            model(world, name, v(east + 3.2, CREST_Y, z), WEST, 1.0);
        }
        z += 7.0 + 5.0 * unit(i, 1, 97);
    }
    let shops = |plot: i32| -> &'static str {
        if plot % 2 == 0 {
            "harness_workshop"
        } else {
            "terrace_house"
        }
    };
    for stretch in SHOPS {
        row_west(
            world,
            sizes,
            houses,
            east + 0.8,
            CREST_Y,
            stretch,
            7.0,
            &shops,
        );
    }
    // Fodder stores and the keepers' lofts at the north end.
    let stores = |plot: i32| -> &'static str {
        if plot % 3 == 0 {
            "fodder_store"
        } else {
            "terrace_house"
        }
    };
    row_west(
        world,
        sizes,
        houses,
        mid - 6.0,
        CREST_Y,
        (272.0, 380.0),
        9.0,
        &stores,
    );
    // Keepers' Rise: the six halls along the south end of the crest, the Covenant Hall on
    // the high ground beyond them.
    let halls = |_: i32| -> &'static str { "keeper_hall" };
    row_west(
        world,
        sizes,
        houses,
        mid - 8.0,
        CREST_Y,
        (-386.0, -236.0),
        13.0,
        &halls,
    );
    let end = HALF + SIDE_DEEP * SIDES as f64;
    model(
        world,
        "covenant_hall",
        v(mid + 4.0, CREST_Y, -end - 34.0),
        NORTH,
        1.0,
    );
    if sizes.has("cypress_planter") {
        for i in 0..10 {
            model(
                world,
                "cypress_planter",
                v(
                    mid + 4.0 + if i % 2 == 0 { -16.0 } else { 16.0 },
                    CREST_Y,
                    -end - 8.0 - 5.0 * (i / 2) as f64,
                ),
                0.0,
                1.0,
            );
        }
    }
}

/// The Reservoir Range: raft farms and raft houses, the work harbour under the crest.
fn the_reservoir(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    let shore = CREST_X - CREST_W;
    let mut rafts = 0;
    for i in 0..60 {
        let x = shore - 70.0 - 560.0 * unit(i, 0, 51);
        let z = -520.0 + 1040.0 * unit(i, 1, 51);
        // Clear of the work harbour.
        if x > shore - 150.0 && (40.0..230.0).contains(&z) {
            continue;
        }
        let (long, wide) = (22.0 + 30.0 * unit(i, 2, 51), 12.0 + 14.0 * unit(i, 3, 51));
        let yaw = (unit(i, 4, 51) - 0.5) * 0.6;
        kit(
            world,
            piece("raft_farm", [long, 0.4, wide], 0, 400 + i as u32),
            v(x, LAKE_Y, z),
            yaw,
        );
        if sizes.has("raft_house") && i % 2 == 0 {
            model(
                world,
                "raft_house",
                v(x + long * 0.5 + 6.0, LAKE_Y - 0.2, z + 2.0),
                yaw + PI * 0.5,
                1.0,
            );
            rafts += 1;
        }
    }
    // The work harbour: barges along a timber quay under the crest's upstream wall.
    for i in 0..5 {
        model(
            world,
            "barge",
            v(
                shore - 16.0 - 14.0 * (i % 2) as f64,
                LAKE_Y - 0.3,
                60.0 + 36.0 * i as f64,
            ),
            NORTH,
            1.0,
        );
    }
    for i in 0..3 {
        model(
            world,
            "dock_crane",
            v(shore + 5.0, CREST_Y, 80.0 + 60.0 * i as f64),
            EAST,
            1.0,
        );
    }
    // The breeding islands' towers.
    for (x, z, high) in [
        (-240.0, 150.0, 12.0),
        (-470.0, 260.0, 16.0),
        (-700.0, 40.0, 11.0),
    ] {
        model(
            world,
            "island_pavilion",
            v(x, LAKE_Y - 1.6 + high * 0.78, z),
            WEST,
            1.0,
        );
    }
    for i in 0..4 {
        model(
            world,
            "cargo_stack",
            v(shore + 4.0, CREST_Y, 64.0 + 44.0 * i as f64),
            unit(i, 3, 58) * PI,
            1.0,
        );
    }
    for i in 0..7 {
        model(
            world,
            "fishing_boat",
            v(
                shore - 120.0 - 420.0 * unit(i, 0, 57),
                LAKE_Y - 0.2,
                -420.0 + 840.0 * unit(i, 1, 57),
            ),
            unit(i, 2, 57) * PI * 2.0,
            1.0,
        );
    }
    engine::core::log::info!("keth veyra: {rafts} raft houses");
}

/// Below the dam: Lowgate on the north bank, Dry Foot on the south, and the Mist Terraces.
fn the_valley(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    // Lowgate: a stone quay on the river and low rows behind it.
    kit(
        world,
        piece("dam_step", [260.0, 2.2, 13.0], dam::NO_EDGE, 500),
        v(270.0, 0.0, RIVER_HALF + 1.0),
        SOUTH,
    );
    kit(
        world,
        piece("dam_step", [258.0, FLOOR_Y + 0.3, 146.0], dam::NO_EDGE, 501),
        v(271.0, 0.0, RIVER_HALF + 14.0),
        SOUTH,
    );
    kit(
        world,
        piece("dam_step", [150.0, FLOOR_Y + 0.3, 130.0], dam::NO_EDGE, 502),
        v(425.0, 0.0, -95.0),
        NORTH,
    );
    let low = |plot: i32| -> &'static str {
        match hash(plot, 4, 78) % 12 {
            0..=5 => "low_row",
            6 | 7 => "terrace_house",
            8 | 9 => "harness_workshop",
            10 => "forge",
            _ => "fruit_stall",
        }
    };
    // Blocks of two rows back to back, a street between each block and the next.
    for (j, z) in [
        108.0, 116.5, 134.0, 142.5, 160.0, 168.5, 186.0, 194.5, 212.0, 220.5, 238.0,
    ]
    .into_iter()
    .enumerate()
    {
        row_along(
            world,
            sizes,
            houses,
            z,
            FLOOR_Y,
            (152.0 + 6.0 * (j % 2) as f64, 396.0),
            if j % 2 == 0 { SOUTH } else { NORTH },
            &low,
        );
    }
    for i in 0..4 {
        model(
            world,
            "barge",
            v(176.0 + 44.0 * i as f64, 0.5, RIVER_HALF - 13.0),
            WEST,
            1.0,
        );
    }
    for i in 0..3 {
        model(
            world,
            "dock_crane",
            v(190.0 + 56.0 * i as f64, 2.2, RIVER_HALF + 7.0),
            SOUTH,
            1.0,
        );
    }
    // Lowgate climbs the gorge's north side step by step; a shorter climb faces it on the
    // south side, under Keepers' Rise. On the high ground above each stands a last street.
    let climb = |plot: i32| -> &'static str {
        match hash(plot, 6, 79) % 8 {
            0..=4 => "terrace_house",
            5 | 6 => "buttress_house",
            _ => "harness_workshop",
        }
    };
    let end = HALF + SIDE_DEEP * SIDES as f64;
    for (side, facing, reach) in [(1.0, SOUTH, 420.0), (-1.0, NORTH, 300.0)] {
        for j in 0..SIDES - 1 {
            row_along(
                world,
                sizes,
                houses,
                side * (HALF + SIDE_DEEP * j as f64 + 10.0),
                RISE * (j + 1) as f64,
                (112.0 + 5.0 * (j % 2) as f64, reach - 14.0 * j as f64),
                facing,
                &climb,
            );
        }
        for (r, back) in [16.0, 40.0].into_iter().enumerate() {
            row_along(
                world,
                sizes,
                houses,
                side * (end + back),
                CREST_Y,
                (44.0, 300.0 - 60.0 * r as f64),
                facing,
                &climb,
            );
        }
    }
    for i in 0..9 {
        model(
            world,
            "cargo_stack",
            v(
                150.0 + 27.0 * i as f64 + 6.0 * unit(i, 0, 59),
                2.2,
                RIVER_HALF + 4.0 + 5.0 * unit(i, 1, 59),
            ),
            unit(i, 2, 59) * PI * 2.0,
            1.0,
        );
    }
    // Dry Foot: the Broken Halter looking up at the dam, the inspected market before it,
    // the inspection gate on the road in and the caravans' camp.
    model(world, "tavern", v(400.0, FLOOR_Y + 0.3, -118.0), WEST, 1.0);
    model(world, "forge", v(392.0, FLOOR_Y + 0.3, -180.0), WEST, 1.0);
    if sizes.has("lamp_stall") {
        for i in 0..5 {
            for k in 0..3 {
                model(
                    world,
                    "lamp_stall",
                    v(
                        424.0 + 9.0 * i as f64,
                        FLOOR_Y + 0.3,
                        -170.0 - 10.0 * k as f64 + unit(i, k, 61) - 0.5,
                    ),
                    if k % 2 == 0 { SOUTH } else { NORTH },
                    1.0,
                );
            }
        }
    }
    model(world, "pilgrim_gate", v(352.0, FLOOR_Y, -195.0), WEST, 1.0);
    model(world, "customs_house", v(352.0, FLOOR_Y, -213.0), WEST, 1.0);
    let market = |plot: i32| -> &'static str {
        match plot % 4 {
            0 => "harness_workshop",
            1 => "fodder_store",
            _ => "low_row",
        }
    };
    row_along(
        world,
        sizes,
        houses,
        -101.0,
        FLOOR_Y,
        (356.0, 418.0),
        SOUTH,
        &market,
    );
    row_along(
        world,
        sizes,
        houses,
        -218.0,
        FLOOR_Y,
        (372.0, 496.0),
        NORTH,
        &market,
    );
    for i in 0..18 {
        let name = if i % 3 == 0 {
            "cargo_stack"
        } else {
            "fruit_stall"
        };
        model(
            world,
            name,
            v(
                420.0 + 8.0 * (i % 6) as f64 + unit(i, 0, 64),
                FLOOR_Y + 0.3,
                -134.0 - 9.0 * (i / 6) as f64,
            ),
            if (i / 6) % 2 == 0 { SOUTH } else { NORTH },
            1.0,
        );
    }
    if sizes.has("pilgrim_tent") {
        for i in 0..22 {
            model(
                world,
                "pilgrim_tent",
                v(
                    468.0 + 7.5 * (i % 6) as f64 + unit(i, 0, 63),
                    FLOOR_Y,
                    -195.0 - 8.0 * (i / 6) as f64 + unit(i, 1, 63),
                ),
                unit(i, 2, 63) * PI * 2.0,
                1.0,
            );
        }
    }
    // The Mist Terraces: mills on the river, farms and orchards on the valley floor and on
    // the lowest steps of the gorge.
    for i in 0..8 {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        model(
            world,
            "water_mill",
            v(520.0 + 82.0 * i as f64, FLOOR_Y, side * (RIVER_HALF + 9.0)),
            if side > 0.0 { SOUTH } else { NORTH },
            1.0,
        );
    }
    for i in 0..26 {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let x = 500.0 + 700.0 * unit(i, 0, 65);
        let z = side * (RIVER_HALF + 40.0 + 140.0 * unit(i, 1, 65));
        if let Some(size) = sizes.get("stilt_farm") {
            let yaw = if side > 0.0 { SOUTH } else { NORTH };
            let at = v(x, FLOOR_Y, z);
            if model(world, "stilt_farm", at, yaw, 1.0).is_some() {
                houses.push(House {
                    name: "stilt_farm",
                    at,
                    yaw,
                    size,
                });
            }
        }
    }
    if sizes.has("orchard_tree") {
        for side in [1.0, -1.0] {
            // Orchards in rows on the floor, clear of Lowgate and Dry Foot.
            for i in 0..26 {
                for k in 0..7 {
                    let x = 470.0 + 26.0 * i as f64 + 3.0 * unit(i, k, 67);
                    let z = side * (RIVER_HALF + 43.0 + 22.0 * k as f64 + 3.0 * unit(i, k, 68));
                    // Every second block of four rows is a field.
                    if hash(i, k, 69).is_multiple_of(5)
                        || (side < 0.0 && x < 530.0)
                        || (i / 4) % 2 == 1
                    {
                        continue;
                    }
                    model(
                        world,
                        "orchard_tree",
                        v(x, FLOOR_Y, z),
                        unit(i, k, 70) * PI * 2.0,
                        0.9 + 0.5 * unit(i, k, 71),
                    );
                }
            }
            // An orchard on the south bank under the dam, across the river from Lowgate.
            if side < 0.0 {
                for i in 0..8 {
                    for k in 0..15 {
                        if hash(i, k, 76).is_multiple_of(6) {
                            continue;
                        }
                        model(
                            world,
                            "orchard_tree",
                            v(
                                150.0 + 11.5 * i as f64 + 2.0 * unit(i, k, 77),
                                FLOOR_Y,
                                -(RIVER_HALF + 18.0 + 11.5 * k as f64 + 2.0 * unit(i, k, 78)),
                            ),
                            unit(i, k, 79) * PI * 2.0,
                            0.9 + 0.5 * unit(i, k, 80),
                        );
                    }
                }
            }
            // And along the gorge's three green steps.
            for j in 0..3 {
                for i in 0..44 {
                    // The houses of the gorge's sides come first.
                    let x = 130.0 + 30.0 * i as f64;
                    if hash(i, j, 72).is_multiple_of(4)
                        || x < if side > 0.0 { 440.0 } else { 320.0 }
                    {
                        continue;
                    }
                    model(
                        world,
                        "orchard_tree",
                        v(
                            130.0 + 30.0 * i as f64 + 4.0 * unit(i, j, 73),
                            RISE * (j + 1) as f64,
                            side * (HALF + SIDE_DEEP * j as f64 + 9.0),
                        ),
                        unit(i, j, 74) * PI * 2.0,
                        0.9 + 0.5 * unit(i, j, 75),
                    );
                }
            }
        }
    }
}

/// Lamps: along the crest, along every terrace's lane and in the lower towns.
fn dress(world: &mut World, sizes: &Sizes, houses: &[House]) {
    let v = DVec3::new;
    let end = HALF + SIDE_DEEP * SIDES as f64;
    let post = if sizes.has("bronze_lamp") {
        Some("bronze_lamp")
    } else {
        None
    };
    let mut z = -end + 14.0;
    let mut i = 0;
    while z < end - 10.0 {
        let at = v(CREST_X - 1.6, CREST_Y, z);
        if let Some(name) = post {
            model(world, name, at, 0.0, 1.0);
        }
        if i % 2 == 0 {
            lamp(world, at + DVec3::Y * 3.8, 3200.0, 20.0);
        }
        z += 26.0;
        i += 1;
    }
    for k in 0..STEPS {
        let reach = HALF + SIDE_DEEP * (k + 1) as f64 - 8.0;
        let mut z = -reach + 6.0 * k as f64;
        while z < reach {
            // Not in a spillway.
            if SPILLS
                .iter()
                .all(|(at, wide)| (z - at).abs() > wide * 0.5 + BUTTRESS + 2.0)
            {
                let at = v(step_x(k) - 3.2, step_top(k), z);
                if let Some(name) = post {
                    model(world, name, at, 0.0, 0.9);
                }
                lamp(world, at + DVec3::Y * 3.4, 2600.0, 18.0);
            }
            z += 44.0;
        }
    }
    // Trees along the terraces' edges, and woods on the high ground behind the rim streets.
    if sizes.has("orchard_tree") {
        for k in 0..STEPS {
            let reach = HALF + SIDE_DEEP * (k + 1) as f64 - 6.0;
            let mut z = -reach + 3.0 * k as f64;
            let mut i = 0;
            while z < reach {
                i += 1;
                let clear = SPILLS
                    .iter()
                    .all(|(at, wide)| (z - at).abs() > wide * 0.5 + BUTTRESS + 3.0);
                if clear && !hash(i, k, 91).is_multiple_of(3) {
                    let name = if hash(i, k, 92).is_multiple_of(4) && sizes.has("cypress_planter") {
                        "cypress_planter"
                    } else {
                        "orchard_tree"
                    };
                    model(
                        world,
                        name,
                        v(step_x(k) - 1.0, step_top(k), z),
                        unit(i, k, 93) * PI * 2.0,
                        0.7 + 0.35 * unit(i, k, 94),
                    );
                }
                z += 13.0 + 8.0 * unit(i, k, 95);
            }
        }
        for i in 0..260 {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let x = -10.0 + 760.0 * unit(i, 0, 96);
            let z = end + 58.0 + 300.0 * unit(i, 1, 96) * unit(i, 2, 96);
            model(
                world,
                "orchard_tree",
                v(x, CREST_Y, side * z),
                unit(i, 3, 96) * PI * 2.0,
                1.6 + 1.4 * unit(i, 4, 96),
            );
        }
    }
    for (i, h) in houses.iter().enumerate() {
        if h.at.x > 140.0 && i % 5 == 0 {
            let out = DVec3::new(h.yaw.sin(), 0.0, h.yaw.cos());
            let at = h.at + out * (h.size[2] * 0.5 + 1.6);
            if let Some(name) = post {
                model(world, name, at, h.yaw, 0.8);
            }
            lamp(world, at + DVec3::Y * 3.0, 2400.0, 16.0);
        }
    }
}

/// What the households and shops leave on the dam's steps and in the valley's streets
/// before their doors, the yard walls between neighbours and the washing over the lanes.
/// `KETH_BARE` leaves them as they were.
fn street_life(world: &mut World, houses: &[House]) -> usize {
    if std::env::var("KETH_BARE").is_ok() {
        return 0;
    }
    let plots: Vec<Plot> = houses
        .iter()
        .map(|h| Plot {
            at: h.at,
            yaw: h.yaw,
            size: h.size,
        })
        .collect();
    let clear = |_: DVec3| false;
    let street = Street {
        style: Style::Stone,
        shops: 4,
        lines: 3,
        lane: 9.0,
        clear: &clear,
    };
    let living = Living {
        walls: 50,
        galleries: 60,
        roofs: 55,
        steps: 65,
        cover: Cover::Shingle,
        neat: false,
        clear: &clear,
    };
    let placed = city_fill::fronts(world, &plots, &street)
        + city_fill::gaps(world, &plots, &street)
        + city_fill::lines(world, &plots, &street)
        + the_markets(world, houses);
    let lived = city_fill::lived_in(world, &plots, &living);
    engine::core::log::info!("keth veyra: {lived}");
    placed
}

/// Dry Foot's open ground between the inspection gate and the stalls, and Lowgate's wharf:
/// traders, cooks, goods on their way in and out, and lanterns over them.
fn the_markets(world: &mut World, houses: &[House]) -> usize {
    let v = DVec3::new;
    let near = |p: DVec3, x: f64, z: f64, r: f64| (p.x - x).hypot(p.z - z) < r;
    // The tavern, the forge and the road in from the gate stay clear.
    let clear = |p: DVec3| {
        near(p, 400.0, -118.0, 15.0) || near(p, 392.0, -180.0, 13.0) || (p.z + 198.0).abs() < 5.0
    };
    let y = FLOOR_Y + 0.3;
    let ground = (v(362.0, y, -209.0), v(418.0, y, -124.0));
    let mut placed = city_fill::square(world, Style::Stone, ground, 8.0, &clear);
    // The cranes' feet and the cargo they have set down are at the wharf's edge.
    let wharf = (
        v(152.0, 2.2, RIVER_HALF + 8.4),
        v(396.0, 2.2, RIVER_HALF + 13.4),
    );
    placed += city_fill::square(world, Style::Stone, wharf, 5.0, &|p| {
        (0..3).any(|i| near(p, 190.0 + 56.0 * i as f64, RIVER_HALF + 7.0, 6.0))
    });
    // Before Lowgate's first row of houses, from one end of the quay to the other.
    let front = (v(152.0, y, 98.0), v(396.0, y, 105.5));
    placed += city_fill::square(world, Style::Stone, front, 7.0, &|p| {
        hash((p.x / 7.0) as i32, 1, 35).is_multiple_of(4)
    });
    // The open ground at the ends of its streets, down to the last house.
    let ends = (v(366.0, y, 107.0), v(399.0, y, 243.0));
    placed += city_fill::square(world, Style::Stone, ends, 6.5, &|p| {
        houses.iter().any(|h| {
            let (wide, deep) = (h.size[0] * 0.5 + 2.4, h.size[2] * 0.5 + 2.4);
            let own = DQuat::from_rotation_y(-h.yaw) * (p - h.at);
            own.x.abs() < wide && own.z.abs() < deep
        })
    });
    // Dry Foot's market between and beside its rows of fruit and lamp sellers.
    let market = (v(419.0, y, -212.0), v(497.0, y, -108.0));
    placed += city_fill::square(world, Style::Stone, market, 7.5, &|p| {
        let rows =
            p.x < 466.0 && ((-155.5..-130.5).contains(&p.z) || (-193.5..-166.5).contains(&p.z));
        let tents = p.x > 462.0 && p.z < -190.0;
        rows || tents || near(p, 472.0, -162.0, 7.0)
    });
    placed
}

/// The valley's floor downstream: fields between the orchards, off the river, the mills and
/// the town's own ground.
fn the_fields(world: &mut World) -> [usize; 2] {
    let taken = |p: DVec3| {
        let orchard = p.x > 456.0 && ((p.x - 456.0) / 104.0) as i32 % 2 == 0;
        let town = if p.z > 0.0 { p.x < 456.0 } else { p.x < 540.0 };
        orchard || town || p.z.abs() < RIVER_HALF + 24.0 || p.z.abs() > HALF
    };
    // Kitchen gardens by hand where no block of fields fits: past the end of Lowgate's
    // streets, and on the south bank beside the orchard under the dam.
    let mut gardens = 0;
    let plots = (0..6)
        .map(|i| (428.0, 117.0 + 29.0 * i as f64))
        .chain((0..12).map(|i| {
            (
                270.0 + 49.0 * (i % 2) as f64,
                -119.0 - 29.0 * (i / 2) as f64,
            )
        }));
    for (i, (x, z)) in plots.enumerate() {
        if std::env::var("CITY_COUNTRY").as_deref() == Ok("off")
            || (x > 300.0 && z < -170.0 && z > -240.0)
        {
            continue;
        }
        let garden = piece("field", [46.0, 0.3, 27.0], 0, hash(i as i32, 0, 36));
        kit(world, garden, DVec3::new(x, FLOOR_Y, z), 0.0);
        gardens += 1;
    }
    let land = city_fill::Country {
        middle: DVec3::new(860.0, FLOOR_Y, 0.0),
        reach: 520.0,
        yaw: PI * 0.5,
        tilled: 88,
        trees: &[("olive", 5.0), ("oak", 10.0)],
        taken: &taken,
    };
    let [fields, trees] = city_fill::country(world, &land);
    [fields + gardens, trees]
}

fn build(world: &mut World) {
    let sizes = Sizes::load_sets(world, SETS);
    let mut houses = Vec::new();
    the_dam(world);
    wet_face(world, &sizes, &mut houses);
    the_crest(world, &sizes, &mut houses);
    the_reservoir(world, &sizes);
    the_valley(world, &sizes, &mut houses);
    dress(world, &sizes, &houses);
    crate::city_people::keth::people(world, &houses);
    let life = street_life(world, &houses);
    let [fields, trees] = the_fields(world);
    engine::core::log::info!("keth veyra: {fields} fields and {trees} trees in the valley");
    engine::core::log::info!(
        "keth veyra: {} buildings ({} different houses of parts), {} things in the streets",
        houses.len(),
        city_fill::designs("keth"),
        life
    );
}

/// `--script keth_veyra`: the city by day (views 1000 on) and at dusk (1020 on). `KETH_ONLY`
/// picks views by number, `KETH_WAIT` the frames each settles, `KETH_PARTS` another folder
/// of models, `KETH_DAY` and `KETH_DUSK` the hours times a hundred.
pub fn city(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: i32| -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let wait = env("KETH_WAIT", 30) as u32;
    let day = env("KETH_DAY", 1550) as f32 / 100.0;
    let dusk = env("KETH_DUSK", 1860) as f32 / 100.0;
    let day_ev = env("KETH_EV", 0) as f32 / 10.0;
    let dusk_ev = env("KETH_DUSK_EV", 4) as f32 / 10.0;
    let haze = env("KETH_HAZE", 30) as f32 * 1e-6;
    let only = std::env::var("KETH_ONLY").unwrap_or_default();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "keth_veyra".into();
            editor.grid = false;
            editor.icons = false;
            world.resource_mut::<FogSettings>().density = haze;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.0;
            }
            if let Some(mut settings) = world.get_resource_mut::<RenderSettings>() {
                settings.ground_from_view = true;
            }
            build(world);
        })),
        Step::Wait(3),
    ];
    // With people, the world plays for `KETH_SETTLE` seconds (240) before the pictures, so
    // they are about their day.
    if crate::city_people::share("KETH_PEOPLE") > 0 {
        let away = v(900.0, 4.0, -300.0);
        let settle_s = env("KETH_SETTLE", 240) as u32;
        // The dam is long and the lower towns lie downstream: it settles about two middles,
        // one over each half.
        let middles = vec![v(200.0, 0.0, 200.0), v(200.0, 0.0, -200.0)];
        crate::city_people::settle_about(&mut steps, "keth", day, settle_s, away, middles);
    }
    // The views: lens, eye, where it looks, frames to settle, and the name.
    let views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        // As the second picture has it: the face from down the river, the lake behind.
        (
            34.0,
            v(560.0, 150.0, 190.0),
            v(20.0, 34.0, -10.0),
            wait * 3,
            "keth_veyra_from_down_the_river",
        ),
        // As the first picture has it: along the crest from over its north end, the
        // reservoir on the left.
        (
            42.0,
            v(150.0, 168.0, 400.0),
            v(10.0, 36.0, -40.0),
            wait * 3,
            "the_dam_from_over_its_north_end",
        ),
        (
            58.0,
            v(150.0, 7.0, 52.0),
            v(30.0, 44.0, -30.0),
            wait,
            "the_wet_face_from_the_pool",
        ),
        (
            58.0,
            v(step_x(2) - 2.4, step_top(2) + 4.5, 33.0),
            v(step_x(2) - 8.0, step_top(2) + 3.0, 80.0),
            wait,
            "a_terrace_of_the_wet_face",
        ),
        (
            60.0,
            v(CREST_X - 5.0, CREST_Y + 1.9, -70.0),
            v(CREST_X - 12.0, CREST_Y + 6.0, 30.0),
            wait,
            "the_crest_road_and_the_gateworks",
        ),
        (
            50.0,
            v(70.0, 104.0, 60.0),
            v(-4.0, 84.0, 170.0),
            wait,
            "the_rookery_crown",
        ),
        (
            55.0,
            v(CREST_X - CREST_W + 1.5, CREST_Y + 2.4, 20.0),
            v(-330.0, LAKE_Y, 140.0),
            wait,
            "the_reservoir_range_from_the_crest",
        ),
        (
            32.0,
            v(60.0, 1450.0, -1.0),
            v(60.0, 0.0, 0.0),
            wait * 3,
            "keth_veyra_from_above",
        ),
        (
            55.0,
            v(430.0, 22.0, 64.0),
            v(230.0, 6.0, 160.0),
            wait,
            "lowgate_and_its_wharves",
        ),
        (
            55.0,
            v(472.0, 3.4, -162.0),
            v(395.0, 10.0, -126.0),
            wait,
            "dry_foot_and_the_broken_halter",
        ),
        (
            50.0,
            v(46.0, 96.0, -250.0),
            v(-8.0, 76.0, -340.0),
            wait,
            "keepers_rise",
        ),
        (
            42.0,
            v(900.0, 46.0, 150.0),
            v(300.0, 30.0, 20.0),
            wait * 2,
            "the_mist_terraces",
        ),
    ];
    for (pass, hour, compensation) in [(0u32, day, day_ev), (1, dusk, dusk_ev)] {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = 1000 + pass * 20 + k as u32;
            if !only.is_empty() && !only.split(',').any(|n| n.trim().parse() == Ok(number)) {
                continue;
            }
            let reach = from.distance(to) as f32;
            let far = reach > 380.0;
            steps.push(Step::Do(Box::new(move |world, editor| {
                hold_hour(world, hour);
                let usual = RenderSettings::default();
                let mut settings = world.resource_mut::<RenderSettings>();
                settings.ao_radius = if far { 3.0 } else { usual.ao_radius };
                settings.volumetric_fog_range = if far {
                    reach * 1.5
                } else {
                    usual.volumetric_fog_range
                };
                if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
                    c.projection = Projection::Perspective {
                        fov_y_deg,
                        near: if far {
                            (reach * 0.2).min(from.y as f32 * 0.5).max(0.3)
                        } else {
                            0.3
                        },
                    };
                    c.exposure = Exposure::Auto {
                        min_ev100: -3.0,
                        max_ev100: 18.0,
                        speed: 2.0,
                        compensation,
                    };
                }
            })));
            steps.push(Step::Camera(from, to));
            steps.push(Step::Wait(frames));
            let label = if pass == 0 { "" } else { "_at_dusk" };
            steps.push(Step::Shot(Box::leak(
                format!("{number}_{name}{label}").into_boxed_str(),
            )));
        }
    }
    ShotScript::new(dir_out, steps)
}
