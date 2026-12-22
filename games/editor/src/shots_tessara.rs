//! `--script tessara`: Tessara, the Open Machine, laid out after its district plan
//! (`wiki/src/images/cities/plans/tessara.svg`), its map (`tessara-map.jpg`) and its picture
//! of the Sunward Gardens (`wiki/src/images/cities/tessara.jpg`).
//!
//! The river runs from north to south down four levels of ground and over seven cascades:
//! the intake weir, the twin falls above the Forum, a fall either side of the Forum's
//! island, and the two broad falls into the harbour basin. On the upper level the Sunward
//! Gardens climb the east bank in five terraces and the Common Courts lie on the west
//! bank under the Living Terraces. On the middle level the Measure Forum stands on its
//! island with the Pattern Exchange and the Menders' Steps to the west and the Fitting
//! Quarter to the east. Below the last falls are the White Kilns, the walled Closed Kilns
//! and Rivergate round its basin. The Service Vaults, under the city, are not built.
//!
//! The kit builds the terraces, cascades, bridges, colonnades, canopies and paving; what
//! stands on them is generated models from `assets/fetched/city/tessara/parts` and the
//! pale houses made for Orath. A model this machine lacks is left out. The Codex's city is
//! about three kilometres across; this one is a third of that, buildings full size.
//!
//! +X is west, +Z north.

use std::f64::consts::PI;
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::{dam, tessara};
use engine_kit::{KitPiece, Style};

use crate::shots::{ShotScript, Step};
use crate::shots_arena_city::{Sizes, hash, model_in, unit};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where the generated models are, under the assets folder: the city's own, then Orath's
/// (pale houses with terracotta roofs, orchard trees), Keth Veyra's (cargo, boats, stalls),
/// the Basin's (a tiled fountain) and Arena City's.
const SETS: &[&str] = &[
    "fetched/city/tessara",
    "fetched/city/orath",
    "fetched/city/keth",
    "fetched/city/basin",
    "fetched/city/arena",
];

/// The four levels of ground, from the north down.
const NORTH_Y: f64 = 38.0;
const UP: f64 = 32.0;
const MID: f64 = 19.0;
const LOW: f64 = 5.0;
/// The river's level on each reach, from the north down.
const R_NORTH: f64 = 34.0;
const R_UP: f64 = 28.0;
const R_STEP: f64 = 22.0;
const R_MID: f64 = 16.0;
const R_GORGE: f64 = 10.0;
const R_POOL: f64 = 6.0;
const R_LOW: f64 = 2.0;
/// Where the levels of ground end, north to south.
const Z_NORTH: f64 = 336.0;
const Z_UP: f64 = 106.0;
const Z_MID: f64 = -104.0;
/// Half the river's width on the upper reaches, and below the twin falls.
const NARROW: f64 = 22.0;
const BROAD: f64 = 68.0;
/// The Forum's island: half its width, and its north and south ends.
const ISLE: f64 = 38.0;
const ISLE_N: f64 = 90.0;
const ISLE_S: f64 = -22.0;
/// The harbour basin: half its width and its south quay.
const BASIN: f64 = 150.0;
const BASIN_S: f64 = -330.0;
/// How far the ground is laid, east and west and north.
const EDGE: f64 = 1700.0;
/// The Sunward Gardens' terraces: the first face, each one's depth and rise, and how many.
const GARDEN_X: f64 = -70.0;
const GARDEN_DEEP: f64 = 40.0;
const GARDEN_RISE: f64 = 7.0;
const GARDENS: usize = 5;

const NORTH: f64 = 0.0;
const SOUTH: f64 = PI;
const WEST: f64 = PI * 0.5;
const EAST: f64 = -PI * 0.5;

const AMBER: [f32; 3] = [1.0, 0.72, 0.4];

/// The turn that brings a model's front to the way it is asked to face, where its front
/// is known: the models come with their fronts on different sides.
fn facing(name: &str) -> Option<f64> {
    match name {
        "long_stoa" | "kiln_hall" | "forum_tower" | "sky_skiff" | "garden_villa"
        | "pergola_terrace" | "curved_stoa" | "green_villa" => Some(0.0),
        "laurel_house" | "forum_baths" | "closed_kiln" | "market_canopy" | "tile_stall"
        | "mender_workshop" | "menders_hall" => Some(0.0),
        "civic_hall" => Some(PI * 0.5),
        "clinic" | "walking_hall" | "canopy_house" | "quay_warehouse" => Some(-PI * 0.5),
        _ => None,
    }
}

/// One of the city's models at `at`, turned `yaw` and scaled, if this machine has it.
/// `TESSARA_PARTS` names another folder beside `parts` to look in first.
fn model(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f64) -> Option<Entity> {
    let turn = facing(name).unwrap_or(0.0);
    model_in(world, SETS, "TESSARA_PARTS", name, at, yaw + turn, scale)
}

fn piece(key: &str, size: [f64; 3], flags: u32, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, Style::Castle);
    p.size = [size[0] as f32, size[1] as f32, size[2] as f32];
    p.flags = flags;
    p.seed = seed;
    p
}

/// A light of `color` on the paving and walls round `at`.
fn glow(world: &mut World, at: DVec3, color: [f32; 3], lumens: f32, range: f32) {
    let light = PointLight {
        color,
        intensity_lm: lumens,
        range,
        radius: 0.12,
    };
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at)).unwrap_or_default(),
    );
    components.insert(
        "PointLight".into(),
        serde_json::to_value(light).unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some("City light".into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
}

/// A ceramic lamp at `at` and its amber light.
fn lamp(world: &mut World, at: DVec3, lumens: f32) {
    if model(world, "ceramic_lamp", at, 0.0, 1.0).is_none() {
        model(world, "bronze_lamp", at, 0.0, 1.0);
    }
    glow(world, at + DVec3::new(0.6, 3.6, 0.0), AMBER, lumens, 22.0);
}

/// A building standing in the city: where, which way it faces and its size.
struct House {
    at: DVec3,
    yaw: f64,
    size: [f64; 3],
}

/// The turn for `name` and its size as it then stands: `[along the street, height, depth]`.
/// A model whose front is not known stands with its long side to the street.
fn stand(name: &str, size: [f64; 3]) -> (f64, [f64; 3]) {
    let turn = facing(name).unwrap_or(if size[2] > size[0] * 1.25 {
        PI * 0.5
    } else {
        0.0
    });
    if turn == 0.0 {
        (turn, size)
    } else {
        (turn, [size[2], size[1], size[0]])
    }
}

/// One building by name with its front on `at`, facing `yaw`; where it stands and its size.
fn building(
    world: &mut World,
    sizes: &Sizes,
    houses: &mut Vec<House>,
    name: &str,
    at: DVec3,
    yaw: f64,
    scale: f64,
) -> Option<[f64; 3]> {
    let size = sizes.get(name)?;
    let (turn, size) = stand(name, size);
    let out = DVec3::new(yaw.sin(), 0.0, yaw.cos());
    let mid = at - out * (size[2] * scale * 0.5);
    model_in(world, SETS, "TESSARA_PARTS", name, mid, yaw + turn, scale)?;
    let size = [size[0] * scale, size[1] * scale, size[2] * scale];
    houses.push(House { at: mid, yaw, size });
    Some(size)
}

/// A row of buildings from `from` along `dir` (a unit step in the ground plane) for `len`
/// metres, their fronts on that line and facing `yaw`. `deep` is the deepest a building may
/// be (a deeper one is made smaller), `gap` the space between two, and `pick` names each
/// plot's building.
#[allow(clippy::too_many_arguments)]
fn row(
    world: &mut World,
    sizes: &Sizes,
    houses: &mut Vec<House>,
    from: DVec3,
    dir: DVec3,
    len: f64,
    yaw: f64,
    deep: f64,
    gap: f64,
    pick: &dyn Fn(i32) -> &'static str,
) {
    let out = DVec3::new(yaw.sin(), 0.0, yaw.cos());
    let mut t = 0.0;
    let mut plot = (from.x * 3.0 + from.z * 7.0 + from.y) as i32;
    let mut misses = 0;
    let last = plot + 600;
    while t < len && misses < 6 && plot < last {
        plot += 1;
        let name = pick(plot);
        let Some(size) = sizes.get(name) else {
            // Not on this machine: the next plot's building stands here instead.
            continue;
        };
        let (turn, size) = stand(name, size);
        let scale = (deep / size[2]).clamp(0.72, 1.0);
        let wide = size[0] * scale;
        if t + wide > len + 0.5 {
            misses += 1;
            continue;
        }
        let at = from + dir * (t + wide * 0.5) - out * (size[2] * scale * 0.5);
        if model_in(world, SETS, "TESSARA_PARTS", name, at, yaw + turn, scale).is_some() {
            houses.push(House {
                at,
                yaw,
                size: [wide, size[1] * scale, size[2] * scale],
            });
        }
        t += wide + gap * (0.7 + 0.6 * unit(plot, 7, 3));
    }
}

/// A block of ground from `x0` to `x1` and `z0` to `z1` with its top at `top`.
fn slab(world: &mut World, x: (f64, f64), z: (f64, f64), top: f64, flags: u32) {
    let seed = hash(x.0 as i32, z.0 as i32, 5);
    kit(
        world,
        piece(
            "pale_ground",
            [x.1 - x.0, top + 4.0, z.1 - z.0],
            flags,
            seed,
        ),
        DVec3::new((x.0 + x.1) * 0.5, top, (z.0 + z.1) * 0.5),
        0.0,
    );
}

/// Paving laid on the ground from `x0` to `x1` and `z0` to `z1`, its top a hand above `y`.
fn paving(world: &mut World, x: (f64, f64), z: (f64, f64), y: f64, flags: u32) {
    kit(
        world,
        piece("pale_ground", [x.1 - x.0, 0.3, z.1 - z.0], flags, 3),
        DVec3::new((x.0 + x.1) * 0.5, y + 0.1, (z.0 + z.1) * 0.5),
        0.0,
    );
}

/// A reach of the river from `z0` up to `z1`, `half` wide either side of `x`, at `y`.
fn reach(world: &mut World, x: f64, half: f64, z: (f64, f64), y: f64) {
    kit(
        world,
        piece(
            "dam_water",
            [z.1 - z.0, y + 3.0, half * 2.0],
            dam::RIVER,
            hash(z.0 as i32, y as i32, 2),
        ),
        DVec3::new(x, y, (z.0 + z.1) * 0.5),
        WEST,
    );
}

/// A cascade `wide` across at `x` whose foot is at `z` on water at `y`, falling `drop`.
fn cascade(world: &mut World, x: f64, z: f64, y: f64, wide: f64, drop: f64, run: f64) {
    kit(
        world,
        piece(
            "river_cascade",
            [wide, drop, run],
            0,
            hash(x as i32, z as i32, 4),
        ),
        DVec3::new(x, y, z),
        SOUTH,
    );
}

/// A row of tall cypresses from `from` along `dir`, one every `step`.
fn cypresses(world: &mut World, from: DVec3, dir: DVec3, len: f64, step: f64) {
    let n = (len / step).floor() as i32;
    for i in 0..=n {
        let at = from + dir * (step * i as f64);
        let k = hash(at.x as i32, at.z as i32, 11) as i32;
        let scale = 0.7 + 0.5 * unit(k, i, 1);
        if model(world, "tall_cypress", at, unit(k, i, 2) * PI, scale).is_none() {
            model(world, "cypress_planter", at, 0.0, 1.0 + scale);
        }
    }
}

/// The ground on its four levels, the river and its seven cascades, the sea, and the hills
/// round the valley.
fn the_land(world: &mut World) {
    let v = DVec3::new;
    for side in [-1.0, 1.0] {
        // West when `side` is 1. Each block from its river bank out to the edge.
        let span = |near: f64| {
            if side > 0.0 {
                (near, EDGE)
            } else {
                (-EDGE, -near)
            }
        };
        slab(world, span(NARROW), (Z_NORTH, EDGE), NORTH_Y, tessara::LAWN);
        slab(world, span(NARROW), (Z_UP, Z_NORTH), UP, tessara::LAWN);
        slab(world, span(BROAD), (Z_MID, Z_UP), MID, tessara::LAWN);
        slab(
            world,
            span(BROAD),
            (Z_MID - 12.0, Z_MID),
            LOW,
            tessara::LAWN,
        );
        slab(
            world,
            span(BASIN),
            (-1100.0, Z_MID - 12.0),
            LOW,
            tessara::LAWN,
        );
        // The south quay, either side of the way out to the sea.
        let quay = if side > 0.0 {
            (30.0, BASIN)
        } else {
            (-BASIN, -30.0)
        };
        slab(world, quay, (BASIN_S - 150.0, BASIN_S), LOW, 0);
        // The walls between the levels, facing south.
        for (z, base, rise, near) in [
            (Z_NORTH, UP, NORTH_Y - UP, NARROW),
            (Z_UP, MID, UP - MID, NARROW),
            (Z_MID, LOW, MID - LOW, BROAD),
        ] {
            let far = 620.0;
            kit(
                world,
                piece(
                    "marble_terrace",
                    [far - near, rise + 0.05, 3.0],
                    tessara::HEDGE,
                    hash(z as i32, side as i32, 6),
                ),
                v(side * (near + far) * 0.5, base, z),
                SOUTH,
            );
        }
        // Parapets along the river.
        for (x, z0, z1, y) in [
            (NARROW + 0.4, Z_UP + 4.0, Z_NORTH - 4.0, UP),
            (NARROW + 0.4, Z_NORTH + 4.0, 620.0, NORTH_Y),
            (BROAD + 0.4, Z_MID + 4.0, Z_UP - 4.0, MID),
            (BASIN + 0.4, BASIN_S, Z_MID - 16.0, LOW),
        ] {
            kit(
                world,
                piece("mosaic_wall", [z1 - z0, 1.0, 0.4], 0, 7),
                v(side * x, y, (z0 + z1) * 0.5),
                WEST,
            );
        }
    }
    // The island.
    slab(world, (-ISLE, ISLE), (ISLE_S, ISLE_N), MID, 0);
    // The river, reach by reach, and the sea it runs out to.
    reach(world, 0.0, NARROW, (Z_NORTH + 6.0, EDGE), R_NORTH);
    reach(world, 0.0, NARROW, (140.0, Z_NORTH - 6.0), R_UP);
    reach(world, 0.0, NARROW, (112.0, 128.0), R_STEP);
    reach(world, 0.0, BROAD, (ISLE_S + 12.0, 100.0), R_MID);
    reach(world, 0.0, BROAD, (-76.0, ISLE_S), R_GORGE);
    reach(world, 0.0, BROAD, (-100.0, -86.0), R_POOL);
    kit(
        world,
        piece("dam_water", [EDGE * 2.0, R_LOW + 3.0, 3000.0], 0, 1),
        v(0.0, R_LOW, Z_MID - 6.0 - 1500.0),
        0.0,
    );
    cascade(
        world,
        0.0,
        Z_NORTH - 6.0,
        R_UP,
        NARROW * 2.0,
        R_NORTH - R_UP,
        12.0,
    );
    cascade(world, 0.0, 128.0, R_STEP, NARROW * 2.0, R_UP - R_STEP, 12.0);
    cascade(world, 0.0, 100.0, R_MID, NARROW * 2.0, R_STEP - R_MID, 12.0);
    for side in [-1.0, 1.0] {
        cascade(
            world,
            side * (ISLE + BROAD) * 0.5,
            ISLE_S,
            R_GORGE,
            BROAD - ISLE,
            R_MID - R_GORGE,
            12.0,
        );
    }
    cascade(
        world,
        0.0,
        -86.0,
        R_POOL,
        BROAD * 2.0,
        R_GORGE - R_POOL,
        10.0,
    );
    cascade(world, 0.0, -110.0, R_LOW, BROAD * 2.0, R_POOL - R_LOW, 10.0);
    // Hills round the valley: wooded ones near, bare ones behind.
    for i in 0..44 {
        let a = 2.0 * PI * (i as f64 + unit(i, 0, 9)) / 44.0;
        let r = 640.0 + 620.0 * unit(i, 1, 9);
        let at = v(r * a.sin(), 0.0, r * a.cos() * 1.1 + 80.0);
        // None in the sea, none in the river's way.
        if at.z < -420.0 || at.x.abs() < 260.0 {
            continue;
        }
        let ground = if at.z > Z_NORTH {
            NORTH_Y
        } else if at.z > Z_UP {
            UP
        } else if at.z > Z_MID {
            MID
        } else {
            LOW
        };
        let flags = if i % 4 == 0 { 0 } else { dam::WOODED };
        kit(
            world,
            piece(
                "valley_hill",
                [
                    300.0 + 380.0 * unit(i, 2, 9),
                    60.0 + 110.0 * unit(i, 3, 9),
                    240.0 + 260.0 * unit(i, 4, 9),
                ],
                flags,
                i as u32,
            ),
            v(at.x, ground - 2.0, at.z),
            unit(i, 5, 9) * PI,
        );
    }
}

/// A tram line along `z` from `x0` to `x1` at `y`, with a tram on it at each of `trams`.
fn tram_line(world: &mut World, x: (f64, f64), z: f64, y: f64, trams: &[f64]) {
    kit(
        world,
        piece("tram_track", [x.1 - x.0, 0.2, 3.2], 0, 1),
        DVec3::new((x.0 + x.1) * 0.5, y + 0.14, z),
        0.0,
    );
    for at in trams {
        model(world, "tram", DVec3::new(*at, y + 0.2, z), WEST, 1.0);
    }
}

/// The bridges over the river and the tram lines that cross them.
fn the_bridges(world: &mut World) {
    let v = DVec3::new;
    // Over the upper river, between the Common Courts and the Sunward Gardens.
    kit(
        world,
        piece("arch_bridge", [NARROW * 2.0 + 2.0, UP - R_UP, 8.0], 0, 1),
        v(0.0, UP, 230.0),
        0.0,
    );
    tram_line(world, (-66.0, 330.0), 230.0, UP, &[4.0, 190.0]);
    // The Forum's four bridges, two to each bank.
    for z in [62.0, 6.0] {
        for side in [-1.0, 1.0] {
            kit(
                world,
                piece("arch_bridge", [BROAD - ISLE + 2.0, MID - R_MID, 8.0], 0, 2),
                v(side * (BROAD + ISLE) * 0.5, MID, z),
                0.0,
            );
        }
    }
    tram_line(world, (-330.0, 420.0), 62.0, MID, &[52.0, -180.0, 250.0]);
    // The viaduct over the gorge, below the island.
    kit(
        world,
        piece("arch_bridge", [BROAD * 2.0 + 2.0, MID - R_GORGE, 8.0], 0, 3),
        v(0.0, MID, -52.0),
        0.0,
    );
    tram_line(world, (-330.0, 420.0), -52.0, MID, &[-14.0, 170.0]);
    // Down at the harbour: the terminus along the south quay and the line to the kilns.
    tram_line(world, (36.0, 430.0), BASIN_S - 26.0, LOW, &[90.0, 300.0]);
    tram_line(world, (-430.0, -36.0), BASIN_S - 26.0, LOW, &[-120.0]);
    for (x, z, y) in [
        (-58.0, 236.0, UP),
        (120.0, 236.0, UP),
        (0.0, 68.0, MID),
        (150.0, 68.0, MID),
        (-150.0, 68.0, MID),
        (110.0, -46.0, MID),
        (70.0, BASIN_S - 20.0, LOW),
    ] {
        model(world, "tram_stop", v(x, y + 0.1, z), SOUTH, 1.0);
    }
}

/// The Sunward Gardens: five terraces up the east bank, with villas, the Long Stoa, the
/// skiff pool and its pergola, the curved colonnade, and cypress everywhere.
fn sunward_gardens(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let (z0, z1) = (Z_UP + 6.0, Z_NORTH - 6.0);
    let long = z1 - z0;
    let south = v(0.0, 0.0, -1.0);
    for k in 0..GARDENS {
        let face = GARDEN_X - GARDEN_DEEP * k as f64;
        let base = UP + GARDEN_RISE * k as f64;
        let flags = if k % 2 == 0 {
            tessara::LAWN | tessara::HEDGE
        } else {
            0
        };
        kit(
            world,
            piece(
                "marble_terrace",
                [long, GARDEN_RISE + 0.05, GARDEN_DEEP + 0.5],
                flags,
                20 + k as u32,
            ),
            v(face, base, (z0 + z1) * 0.5),
            WEST,
        );
        let top = base + GARDEN_RISE;
        // Cypress along the back of each terrace, under the next wall.
        cypresses(
            world,
            v(face - GARDEN_DEEP + 3.0, top, z1 - 4.0),
            south,
            long - 8.0,
            9.0,
        );
        // Lamps along the balustrade.
        let mut z = z0 + 10.0;
        while z < z1 - 6.0 {
            lamp(world, v(face - 1.6, top, z), 2600.0);
            z += 26.0;
        }
    }
    // The ground behind the top terrace.
    let back = GARDEN_X - GARDEN_DEEP * GARDENS as f64;
    let crest = UP + GARDEN_RISE * GARDENS as f64;
    slab(
        world,
        (-EDGE, back),
        (Z_UP + 6.0, Z_NORTH - 6.0),
        crest,
        tessara::LAWN,
    );
    let top = |k: usize| UP + GARDEN_RISE * (k as f64 + 1.0);
    let face = |k: usize| GARDEN_X - GARDEN_DEEP * k as f64;
    // The promenade along the river, under the first wall: the Laurel House and its stoa.
    paving(world, (GARDEN_X + 2.0, -NARROW - 1.0), (z0, z1), UP, 0);
    building(
        world,
        sizes,
        houses,
        "laurel_house",
        v(-34.0, UP + 0.2, 300.0),
        WEST,
        1.0,
    );
    kit(
        world,
        piece("colonnade", [60.0, 6.5, 5.0], tessara::LIT, 31),
        v(GARDEN_X + 6.0, UP + 0.2, 160.0),
        WEST,
    );
    cypresses(
        world,
        v(-NARROW - 5.0, UP, z1 - 6.0),
        south,
        long - 12.0,
        13.0,
    );
    // First terrace: garden villas looking over the river.
    let villa = |i: i32| {
        [
            "garden_villa",
            "green_villa",
            "pergola_terrace",
            "green_villa",
        ][(i.rem_euclid(4)) as usize]
    };
    row(
        world,
        sizes,
        houses,
        v(face(0) - 12.0, top(0), z1 - 8.0),
        south,
        long - 16.0,
        WEST,
        22.0,
        9.0,
        &villa,
    );
    // Second terrace: the Long Stoa, with statues before it.
    row(
        world,
        sizes,
        houses,
        v(face(1) - 14.0, top(1), z1 - 10.0),
        south,
        long - 20.0,
        WEST,
        20.0,
        5.0,
        &|_| "long_stoa",
    );
    let mut z = z0 + 12.0;
    while z < z1 - 8.0 {
        model(
            world,
            "marble_statue",
            v(face(1) - 5.0, top(1), z),
            WEST,
            1.0,
        );
        model(
            world,
            "flower_planter",
            v(face(1) - 5.0, top(1), z + 9.0),
            0.0,
            1.0,
        );
        z += 18.0;
    }
    paving(
        world,
        (face(1) - GARDEN_DEEP + 1.0, face(1) - 1.0),
        (z0, z1),
        top(1) - 0.05,
        0,
    );
    // Third terrace: the skiff pool on its edge, the pergola beside it, villas along it.
    let pool_z = 161.0;
    kit(
        world,
        piece(
            "marble_terrace",
            [22.0, GARDEN_RISE + 0.1, 12.0],
            tessara::POOL | tessara::SPILL,
            41,
        ),
        v(face(2) + 1.2, top(1), pool_z),
        WEST,
    );
    model(
        world,
        "sky_skiff",
        v(face(2) - 4.5, top(2) + 0.05, pool_z - 3.0),
        SOUTH,
        1.0,
    );
    kit(
        world,
        piece("landing_pad", [5.0, 0.25, 5.0], 0, 42),
        v(face(2) - 15.5, top(2), pool_z + 6.0),
        0.0,
    );
    building(
        world,
        sizes,
        houses,
        "pergola_terrace",
        v(face(2) - 22.0, top(2), pool_z + 34.0),
        SOUTH,
        1.0,
    );
    kit(
        world,
        piece(
            "colonnade",
            [26.0, 5.6, 9.0],
            tessara::PERGOLA | tessara::LIT,
            43,
        ),
        v(face(2) - 22.0, top(2), pool_z + 2.0),
        WEST,
    );
    for (dz, name) in [
        (-14.0, "flower_planter"),
        (13.0, "flower_planter"),
        (16.5, "marble_statue"),
    ] {
        model(
            world,
            name,
            v(face(2) - 3.0, top(2), pool_z + dz),
            WEST,
            1.0,
        );
    }
    paving(
        world,
        (face(2) - GARDEN_DEEP + 1.0, face(2) - 1.0),
        (pool_z - 30.0, pool_z + 46.0),
        top(2) - 0.05,
        0,
    );
    row(
        world,
        sizes,
        houses,
        v(face(2) - 12.0, top(2), z1 - 8.0),
        south,
        z1 - 8.0 - (pool_z + 52.0),
        WEST,
        22.0,
        10.0,
        &villa,
    );
    // Fourth terrace: the curved colonnade over the pool, a garden pavilion beside it, and
    // the Philosophers' Walk.
    kit(
        world,
        piece(
            "colonnade",
            [34.0, 8.5, 5.0],
            tessara::CURVED | tessara::LIT,
            44,
        ),
        v(face(3) - 5.0, top(3), pool_z + 44.0),
        WEST,
    );
    model(
        world,
        "marble_statue",
        v(face(3) - 12.0, top(3), pool_z + 44.0),
        WEST,
        1.3,
    );
    building(
        world,
        sizes,
        houses,
        "curved_stoa",
        v(face(3) - 8.0, top(3), pool_z + 4.0),
        WEST,
        1.0,
    );
    kit(
        world,
        piece("colonnade", [70.0, 6.0, 4.6], tessara::LIT, 45),
        v(face(3) - 8.0, top(3), 270.0),
        WEST,
    );
    paving(
        world,
        (face(3) - GARDEN_DEEP + 1.0, face(3) - 1.0),
        (z0, z1),
        top(3) - 0.05,
        0,
    );
    for i in 0..9 {
        let z = z0 + 14.0 + i as f64 * 24.0;
        model(
            world,
            "marble_statue",
            v(face(3) - 3.5, top(3), z),
            WEST,
            1.0,
        );
    }
    // Fifth terrace: the best addresses, behind a wall of cypress.
    row(
        world,
        sizes,
        houses,
        v(face(4) - 12.0, top(4), z1 - 8.0),
        south,
        long - 16.0,
        WEST,
        24.0,
        14.0,
        &|i| ["garden_villa", "green_villa"][(i.rem_euclid(2)) as usize],
    );
    cypresses(
        world,
        v(face(4) - 4.0, top(4), z1 - 4.0),
        south,
        long - 8.0,
        6.0,
    );
    // Pools on the lawns.
    for (k, z) in [(0usize, 250.0), (4, 200.0)] {
        kit(
            world,
            piece(
                "marble_terrace",
                [18.0, 0.7, 8.0],
                tessara::POOL | tessara::NO_RAIL,
                50 + k as u32,
            ),
            v(face(k) - 4.0, top(k), z),
            WEST,
        );
    }
}

/// A court of the Common Courts round `(cx, cz)`: a row of houses along its north side and
/// one along its south, their backs to a tiled court with a fountain and a tree.
#[allow(clippy::too_many_arguments)]
fn court(
    world: &mut World,
    sizes: &Sizes,
    houses: &mut Vec<House>,
    cx: f64,
    cz: f64,
    wide: f64,
    deep: f64,
    y: f64,
) {
    let v = DVec3::new;
    let homes = |i: i32| {
        [
            "plain_house",
            "stone_house",
            "court_house_o",
            "shop_house_o",
            "stair_house",
            "plain_house",
            "tall_house_o",
        ][(i.rem_euclid(7)) as usize]
    };
    row(
        world,
        sizes,
        houses,
        v(cx + wide * 0.5, y, cz + deep * 0.5),
        v(-1.0, 0.0, 0.0),
        wide,
        NORTH,
        deep * 0.3,
        0.4,
        &homes,
    );
    row(
        world,
        sizes,
        houses,
        v(cx - wide * 0.5, y, cz - deep * 0.5),
        v(1.0, 0.0, 0.0),
        wide,
        SOUTH,
        deep * 0.3,
        0.4,
        &homes,
    );
    paving(
        world,
        (cx - wide * 0.5 + 2.0, cx + wide * 0.5 - 2.0),
        (cz - deep * 0.18, cz + deep * 0.18),
        y,
        tessara::TERRACOTTA,
    );
    let k = hash(cx as i32, cz as i32, 3) as i32;
    model(world, "tiled_fountain", v(cx - 4.0, y + 0.1, cz), 0.0, 0.8);
    let tree = if k % 2 == 0 {
        "olive_tree"
    } else {
        "orchard_tree"
    };
    if model(world, tree, v(cx + 7.0, y, cz), unit(k, 1, 2) * PI, 1.2).is_none() {
        model(world, "orchard_tree", v(cx + 7.0, y, cz), 0.0, 1.2);
    }
    lamp(
        world,
        v(cx + wide * 0.5 + 2.5, y, cz + deep * 0.5 + 2.0),
        2400.0,
    );
}

/// The Common Courts on the west bank of the upper river, the Common Baths and the school,
/// and above them the Living Terraces climbing west.
fn common_courts(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    // Streets of pale stone between the courts.
    paving(
        world,
        (NARROW + 1.0, 330.0),
        (Z_UP + 4.0, Z_NORTH - 4.0),
        UP - 0.06,
        0,
    );
    let (wide, deep) = (62.0, 46.0);
    for col in 0..4 {
        for line in 0..4 {
            let cx = 72.0 + col as f64 * (wide + 9.0);
            let cz = 138.0 + line as f64 * (deep + 9.0);
            // The tram line runs along z 230: no court on it.
            if (cz - 230.0).abs() < deep * 0.5 + 5.0 {
                continue;
            }
            court(world, sizes, houses, cx, cz, wide, deep, UP);
        }
    }
    // Along the tram line: the Common Baths, the school and the Plane Tree inn.
    for (name, x) in [
        ("forum_baths", 70.0),
        ("teaching_court", 140.0),
        ("laurel_house", 215.0),
    ] {
        building(world, sizes, houses, name, v(x, UP, 244.0), SOUTH, 0.9);
    }
    row(
        world,
        sizes,
        houses,
        v(40.0, UP, 222.0),
        v(1.0, 0.0, 0.0),
        270.0,
        NORTH,
        11.0,
        3.0,
        &|i| {
            ["shop_house_o", "canopy_house", "plain_house", "stone_house"]
                [(i.rem_euclid(4)) as usize]
        },
    );
    cypresses(
        world,
        v(NARROW + 6.0, UP, Z_NORTH - 8.0),
        v(0.0, 0.0, -1.0),
        210.0,
        14.0,
    );
    // The north level: more courts by the weir, and the works' wheels beside the fall.
    paving(
        world,
        (NARROW + 1.0, 250.0),
        (Z_NORTH + 3.0, 470.0),
        NORTH_Y - 0.06,
        0,
    );
    for col in 0..3 {
        for line in 0..2 {
            let cx = 80.0 + col as f64 * (wide + 9.0);
            let cz = 372.0 + line as f64 * (deep + 9.0);
            court(world, sizes, houses, cx, cz, wide, deep, NORTH_Y);
        }
    }
    for side in [-1.0, 1.0] {
        building(
            world,
            sizes,
            houses,
            "water_wheel",
            v(side * (NARROW + 4.0), NORTH_Y, Z_NORTH + 16.0),
            if side > 0.0 { EAST } else { WEST },
            1.0,
        );
    }
    kit(
        world,
        piece("colonnade", [40.0, 5.5, 4.6], tessara::LIT, 61),
        v(-NARROW - 8.0, NORTH_Y, Z_NORTH + 50.0),
        WEST,
    );
    // The Living Terraces: steps of vines climbing west, tended by nobody.
    let (z0, z1) = (Z_UP + 10.0, 520.0);
    for k in 0..6 {
        let face = 340.0 + 34.0 * k as f64;
        let base = UP + 5.0 * k as f64;
        kit(
            world,
            piece(
                "marble_terrace",
                [z1 - z0, 5.05, 34.5],
                tessara::LAWN | tessara::NO_RAIL,
                70 + k as u32,
            ),
            v(face, base, (z0 + z1) * 0.5),
            EAST,
        );
        let top = base + 5.0;
        let mut z = z0 + 6.0;
        let mut n = 0;
        while z + 44.0 < z1 {
            kit(
                world,
                piece(
                    "vine_rows",
                    [44.0, 1.2 + 0.5 * unit(n, k, 4), 26.0],
                    0,
                    (k * 31 + n) as u32,
                ),
                v(face + 17.0, top, z + 22.0),
                WEST,
            );
            if (n + k) % 3 == 0 {
                model(
                    world,
                    "field_machine",
                    v(face + 3.0, top, z + 30.0),
                    NORTH,
                    1.0,
                );
            }
            if (n + k) % 5 == 2 {
                model(
                    world,
                    "cargo_drone",
                    v(face + 14.0, top + 9.0, z + 12.0),
                    0.0,
                    1.0,
                );
            }
            z += 50.0;
            n += 1;
        }
    }
    slab(
        world,
        (544.0, EDGE),
        (Z_UP + 10.0, 520.0),
        UP + 30.0,
        tessara::LAWN,
    );
    // The Tasting Court and the stewards' lodge at the terraces' foot.
    row(
        world,
        sizes,
        houses,
        v(334.0, UP, 300.0),
        v(0.0, 0.0, -1.0),
        120.0,
        EAST,
        12.0,
        8.0,
        &|i| ["plain_house", "washing_house", "stone_house"][(i.rem_euclid(3)) as usize],
    );
}

/// The Measure Forum on its island: the tower at its head, the glass-roofed hall of the
/// Mnemeion, the colonnaded court and the baths.
fn measure_forum(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    paving(
        world,
        (-ISLE + 1.0, ISLE - 1.0),
        (ISLE_S + 1.0, ISLE_N - 1.0),
        MID - 0.06,
        0,
    );
    building(
        world,
        sizes,
        houses,
        "forum_tower",
        v(0.0, MID, ISLE_N - 6.0),
        SOUTH,
        1.0,
    );
    building(
        world,
        sizes,
        houses,
        "civic_hall",
        v(0.0, MID, 52.0),
        SOUTH,
        1.0,
    );
    building(
        world,
        sizes,
        houses,
        "forum_baths",
        v(0.0, MID, ISLE_S + 22.0),
        SOUTH,
        1.0,
    );
    // The court's colonnades along both shores of the island.
    for side in [-1.0, 1.0] {
        kit(
            world,
            piece("colonnade", [52.0, 6.5, 4.6], tessara::LIT, 81),
            v(side * (ISLE - 5.0), MID, 34.0),
            if side > 0.0 { EAST } else { WEST },
        );
        for (i, z) in [-12.0, 2.0, 70.0, 80.0].into_iter().enumerate() {
            let name = if i % 2 == 0 {
                "marble_statue"
            } else {
                "flower_planter"
            };
            model(
                world,
                name,
                v(side * (ISLE - 5.0), MID, z),
                if side > 0.0 { EAST } else { WEST },
                1.0,
            );
        }
        lamp(world, v(side * (ISLE - 3.0), MID, 20.0), 3000.0);
        lamp(world, v(side * (ISLE - 3.0), MID, -8.0), 3000.0);
    }
    kit(
        world,
        piece("mosaic_wall", [ISLE * 2.0, 1.0, 0.4], 0, 82),
        v(0.0, MID, ISLE_S + 0.4),
        0.0,
    );
    cypresses(
        world,
        v(-ISLE + 10.0, MID, ISLE_S + 6.0),
        v(1.0, 0.0, 0.0),
        ISLE * 2.0 - 20.0,
        7.0,
    );
}

/// The middle level's west bank: the Pattern Exchange under its canopies by the river, and
/// behind it the Menders' Steps climbing the hillside like the seats of a theatre.
fn exchange_and_steps(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    paving(
        world,
        (BROAD + 1.0, 228.0),
        (Z_MID + 4.0, Z_UP - 4.0),
        MID - 0.06,
        0,
    );
    // The canopy field: sails over the stalls, tilted every way.
    for i in 0..5 {
        for j in 0..4 {
            let at = v(98.0 + i as f64 * 22.0, MID, -32.0 + j as f64 * 19.0);
            let k = i * 7 + j;
            if (i + j) % 3 == 0
                && model(world, "market_canopy", at, unit(k, 0, 5) * 2.0 * PI, 1.0).is_some()
            {
                continue;
            }
            kit(
                world,
                piece(
                    "sun_canopy",
                    [13.0, 6.0 + 2.0 * unit(k, 1, 5), 11.0],
                    0,
                    k as u32,
                ),
                at,
                (k % 4) as f64 * PI * 0.5,
            );
            for s in 0..3 {
                let p = at + v(-4.0 + s as f64 * 4.0, 0.0, unit(k, s, 6) * 4.0 - 2.0);
                if model(world, "tile_stall", p, unit(k, s, 7) * PI, 1.0).is_none() {
                    model(world, "fruit_stall", p, unit(k, s, 7) * PI, 1.0);
                }
            }
        }
    }
    // Merchants' houses round the field.
    let shops = |i: i32| {
        [
            "canopy_house",
            "shop_house_o",
            "canopy_house",
            "tall_house_o",
        ][(i.rem_euclid(4)) as usize]
    };
    row(
        world,
        sizes,
        houses,
        v(90.0, MID, 54.0),
        v(1.0, 0.0, 0.0),
        130.0,
        SOUTH,
        12.0,
        1.0,
        &shops,
    );
    row(
        world,
        sizes,
        houses,
        v(220.0, MID, -44.0),
        v(-1.0, 0.0, 0.0),
        130.0,
        NORTH,
        12.0,
        1.0,
        &shops,
    );
    row(
        world,
        sizes,
        houses,
        v(90.0, MID, 72.0),
        v(1.0, 0.0, 0.0),
        130.0,
        NORTH,
        12.0,
        1.0,
        &shops,
    );
    row(
        world,
        sizes,
        houses,
        v(86.0, MID, -60.0),
        v(1.0, 0.0, 0.0),
        136.0,
        SOUTH,
        12.0,
        1.0,
        &shops,
    );
    row(
        world,
        sizes,
        houses,
        v(80.0, MID, Z_MID + 8.0),
        v(0.0, 0.0, 1.0),
        30.0,
        EAST,
        12.0,
        1.0,
        &shops,
    );
    for z in [-40.0, -10.0, 20.0, 46.0] {
        lamp(world, v(BROAD + 5.0, MID, z), 3000.0);
    }
    // The Steps: four terraces of workshops facing the river.
    let (z0, z1) = (Z_MID + 6.0, Z_UP - 8.0);
    for k in 0..4 {
        let face = 232.0 + 32.0 * k as f64;
        let base = MID + 5.0 * k as f64;
        kit(
            world,
            piece("marble_terrace", [z1 - z0, 5.05, 32.5], 0, 90 + k as u32),
            v(face, base, (z0 + z1) * 0.5),
            EAST,
        );
        let top = base + 5.0;
        for (from, len) in [(z0 + 4.0, 46.0 - z0), (78.0, z1 - 82.0)] {
            row(
                world,
                sizes,
                houses,
                v(face + 12.0, top, from),
                v(0.0, 0.0, 1.0),
                len - 14.0,
                EAST,
                13.0,
                0.6,
                &|i| {
                    [
                        "mender_workshop",
                        "stair_house",
                        "mender_workshop",
                        "stone_house",
                    ][(i.rem_euclid(4)) as usize]
                },
            );
        }
        let mut z = z0 + 14.0;
        while z < z1 - 6.0 {
            lamp(world, v(face + 2.0, top, z), 2200.0);
            z += 40.0;
        }
    }
    slab(
        world,
        (360.0, EDGE),
        (Z_MID + 6.0, Z_UP - 8.0),
        MID + 20.0,
        tessara::LAWN,
    );
    building(
        world,
        sizes,
        houses,
        "menders_hall",
        v(372.0, MID + 20.0, 20.0),
        EAST,
        1.0,
    );
    cypresses(
        world,
        v(366.0, MID + 20.0, z0 + 8.0),
        v(0.0, 0.0, 1.0),
        z1 - z0 - 16.0,
        12.0,
    );
}

/// The Fitting Quarter on the middle level's east bank: clinics under green roofs in
/// gardens, the Walking Halls and the apothecaries' colonnade.
fn fitting_quarter(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    paving(
        world,
        (-320.0, -BROAD - 1.0),
        (Z_MID + 4.0, Z_UP - 4.0),
        MID - 0.06,
        0,
    );
    let clinics =
        |i: i32| ["clinic", "walking_hall", "clinic", "green_villa"][(i.rem_euclid(4)) as usize];
    for (line, z) in [-84.0, -22.0, 34.0, 90.0].into_iter().enumerate() {
        // Clear of the tram lines along z 62 and z -52.
        let yaw = if line % 2 == 0 { NORTH } else { SOUTH };
        let dir = if line % 2 == 0 { -1.0 } else { 1.0 };
        let from = if line % 2 == 0 { -BROAD - 14.0 } else { -310.0 };
        row(
            world,
            sizes,
            houses,
            v(from, MID, z),
            v(dir, 0.0, 0.0),
            230.0,
            yaw,
            24.0,
            7.0,
            &clinics,
        );
        cypresses(
            world,
            v(
                -BROAD - 16.0,
                MID,
                z + if line % 2 == 0 { 4.0 } else { -4.0 },
            ),
            v(-1.0, 0.0, 0.0),
            230.0,
            21.0,
        );
    }
    kit(
        world,
        piece(
            "colonnade",
            [70.0, 6.0, 5.0],
            tessara::BACK_WALL | tessara::LIT,
            101,
        ),
        v(-BROAD - 7.0, MID, 8.0),
        WEST,
    );
    for z in [-70.0, -30.0, 50.0, 90.0] {
        lamp(world, v(-BROAD - 5.0, MID, z), 3000.0);
    }
    // Lawns stepping up to the eastern hills.
    for k in 0..3 {
        kit(
            world,
            piece(
                "marble_terrace",
                [Z_UP - Z_MID - 14.0, 6.05, 40.5],
                tessara::LAWN | tessara::HEDGE,
                110 + k as u32,
            ),
            v(
                -326.0 - 40.0 * k as f64,
                MID + 6.0 * k as f64,
                (Z_UP + Z_MID) * 0.5 - 1.0,
            ),
            WEST,
        );
        cypresses(
            world,
            v(
                -340.0 - 40.0 * k as f64,
                MID + 6.0 * (k + 1) as f64,
                Z_MID + 14.0,
            ),
            v(0.0, 0.0, 1.0),
            Z_UP - Z_MID - 28.0,
            16.0,
        );
    }
    slab(
        world,
        (-EDGE, -446.0),
        (Z_MID + 6.0, Z_UP - 8.0),
        MID + 18.0,
        tessara::LAWN,
    );
}

/// The lower level: the White Kilns' vaulted halls west of the basin, the Closed Kilns
/// behind their wall east of it, and Rivergate's quays, cranes and barges between.
fn kilns_and_rivergate(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    // The White Kilns.
    paving(
        world,
        (BASIN + 1.0, 450.0),
        (BASIN_S - 60.0, Z_MID - 6.0),
        LOW - 0.06,
        0,
    );
    for line in 0..3 {
        row(
            world,
            sizes,
            houses,
            v(200.0, LOW, -136.0 - line as f64 * 62.0),
            v(1.0, 0.0, 0.0),
            236.0,
            NORTH,
            44.0,
            5.0,
            &|_| "kiln_hall",
        );
        for i in 0..5 {
            let at = v(214.0 + i as f64 * 52.0, LOW, -182.0 - line as f64 * 62.0);
            model(
                world,
                "kiln_chimney",
                at,
                0.0,
                0.8 + 0.25 * unit(i, line, 8),
            );
        }
    }
    row(
        world,
        sizes,
        houses,
        v(BASIN + 34.0, LOW, Z_MID - 22.0),
        v(0.0, 0.0, -1.0),
        190.0,
        EAST,
        11.0,
        1.0,
        &|i| ["plain_house", "stone_house", "shop_house_o"][(i.rem_euclid(3)) as usize],
    );
    // The Closed Kilns: five houses behind one wall.
    let (x0, x1, z0, z1) = (-440.0, -196.0, -300.0, -128.0);
    paving(world, (x0, x1), (z0, z1), LOW - 0.06, 0);
    for (len, at, yaw) in [
        (x1 - x0, v((x0 + x1) * 0.5, LOW, z1), 0.0),
        (x1 - x0, v((x0 + x1) * 0.5, LOW, z0), 0.0),
        (z1 - z0, v(x0, LOW, (z0 + z1) * 0.5), WEST),
        (z1 - z0, v(x1, LOW, (z0 + z1) * 0.5), WEST),
    ] {
        kit(
            world,
            piece("mosaic_wall", [len, 5.0, 0.8], tessara::BLACK, 120),
            at,
            yaw,
        );
    }
    for line in 0..3 {
        row(
            world,
            sizes,
            houses,
            v(x1 - 14.0, LOW, z1 - 16.0 - line as f64 * 56.0),
            v(-1.0, 0.0, 0.0),
            x1 - x0 - 28.0,
            NORTH,
            34.0,
            12.0,
            &|_| "closed_kiln",
        );
    }
    paving(
        world,
        (-BASIN - 44.0, -BASIN - 1.0),
        (BASIN_S - 60.0, Z_MID - 6.0),
        LOW - 0.06,
        0,
    );
    // Rivergate: warehouses along the quays, the Crane Line, barges at their berths.
    paving(
        world,
        (-BASIN, BASIN),
        (BASIN_S - 60.0, BASIN_S),
        LOW + 0.02,
        0,
    );
    for side in [-1.0, 1.0] {
        let quay_yaw = if side > 0.0 { EAST } else { WEST };
        row(
            world,
            sizes,
            houses,
            v(
                side * (BASIN + 16.0),
                LOW,
                if side > 0.0 {
                    Z_MID - 26.0
                } else {
                    BASIN_S + 8.0
                },
            ),
            v(0.0, 0.0, -side),
            if side > 0.0 { 0.0 } else { 150.0 },
            quay_yaw,
            14.0,
            3.0,
            &|_| "quay_warehouse",
        );
        row(
            world,
            sizes,
            houses,
            v(
                side * 40.0 + if side > 0.0 { 0.0 } else { -100.0 },
                LOW,
                BASIN_S - 8.0,
            ),
            v(1.0, 0.0, 0.0),
            100.0,
            NORTH,
            14.0,
            3.0,
            &|i| ["quay_warehouse", "customs_house", "quay_warehouse"][(i.rem_euclid(3)) as usize],
        );
        for i in 0..5 {
            let z = Z_MID - 40.0 - i as f64 * 42.0;
            let quay = v(side * (BASIN + 4.5), LOW, z);
            if model(world, "jointed_crane", quay, quay_yaw, 1.0).is_none() {
                model(world, "dock_crane", quay, quay_yaw, 1.0);
            }
            lamp(world, quay + v(side * 3.0, 0.0, 14.0), 3200.0);
            let berth = v(side * (BASIN - 6.0), R_LOW - 0.3, z + 10.0);
            if i % 2 == 0 && model(world, "river_barge", berth, NORTH, 1.0).is_none() {
                model(world, "barge", berth, NORTH, 1.0);
            }
            for c in 0..3 {
                model(
                    world,
                    "cargo_stack",
                    quay + v(
                        side * (4.0 + c as f64 * 3.2),
                        0.0,
                        -8.0 + unit(i, c, 9) * 4.0,
                    ),
                    unit(i, c, 10) * PI,
                    1.0,
                );
            }
        }
    }
    for (x, z, yaw) in [
        (-60.0, -200.0, 0.4),
        (40.0, -260.0, 2.0),
        (0.0, -380.0, 0.0),
        (90.0, BASIN_S + 7.0, WEST),
        (-80.0, BASIN_S + 7.0, WEST),
    ] {
        if model(world, "river_barge", v(x, R_LOW - 0.3, z), yaw, 1.0).is_none() {
            model(world, "barge", v(x, R_LOW - 0.3, z), yaw, 1.0);
        }
    }
    for x in [-120.0, -60.0, 60.0, 120.0] {
        lamp(world, v(x, LOW, BASIN_S - 3.0), 3200.0);
    }
    // The Southern Recovery: the reed polishing beds beyond the port.
    for i in 0..4 {
        for j in 0..2 {
            kit(
                world,
                piece(
                    "marble_terrace",
                    [50.0, 0.8, 24.0],
                    tessara::POOL | tessara::NO_RAIL,
                    130 + i * 2 + j,
                ),
                v(
                    -190.0 - i as f64 * 56.0,
                    LOW,
                    BASIN_S - 40.0 - j as f64 * 30.0,
                ),
                SOUTH,
            );
        }
    }
}

/// Planters, statues and skiffs in the air: the small things between the buildings.
fn dress(world: &mut World, houses: &[House]) {
    for (i, h) in houses.iter().enumerate() {
        let i = i as i32;
        if i % 4 != 0 {
            continue;
        }
        let out = DVec3::new(h.yaw.sin(), 0.0, h.yaw.cos());
        let along = DVec3::new(out.z, 0.0, -out.x);
        let at = h.at + out * (h.size[2] * 0.5 + 1.6) + along * (h.size[0] * 0.5 - 1.0);
        model(world, "flower_planter", at, 0.0, 0.8);
    }
    // Skiffs and cargo drones over the valley.
    for i in 0..9 {
        let at = DVec3::new(
            -260.0 + 520.0 * unit(i, 0, 12),
            62.0 + 40.0 * unit(i, 1, 12),
            -260.0 + 560.0 * unit(i, 2, 12),
        );
        let name = if i % 3 == 0 {
            "cargo_drone"
        } else {
            "sky_skiff"
        };
        model(world, name, at, unit(i, 3, 12) * 2.0 * PI, 1.0);
    }
}

fn build(world: &mut World) {
    let sizes = Sizes::load_sets(world, SETS);
    let mut houses = Vec::new();
    the_land(world);
    the_bridges(world);
    sunward_gardens(world, &sizes, &mut houses);
    common_courts(world, &sizes, &mut houses);
    measure_forum(world, &sizes, &mut houses);
    exchange_and_steps(world, &sizes, &mut houses);
    fitting_quarter(world, &sizes, &mut houses);
    kilns_and_rivergate(world, &sizes, &mut houses);
    dress(world, &houses);
    engine::core::log::info!("tessara: {} buildings", houses.len());
}

/// `--script tessara`: the city by day (views 1200 on) and at dusk (1220 on).
/// `TESSARA_ONLY` picks views by number, `TESSARA_WAIT` the frames each settles,
/// `TESSARA_PARTS` another folder of models, `TESSARA_DAY` and `TESSARA_DUSK` the hours
/// times a hundred, `TESSARA_EV` and `TESSARA_DUSK_EV` the exposure in tenths of a stop,
/// and `TESSARA_HAZE` the haze.
pub fn city(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: i32| -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let wait = env("TESSARA_WAIT", 30) as u32;
    let day = env("TESSARA_DAY", 1550) as f32 / 100.0;
    let dusk = env("TESSARA_DUSK", 1850) as f32 / 100.0;
    let day_ev = env("TESSARA_EV", 0) as f32 / 10.0;
    let dusk_ev = env("TESSARA_DUSK_EV", 0) as f32 / 10.0;
    let haze = env("TESSARA_HAZE", 40) as f32 * 1e-6;
    let only = std::env::var("TESSARA_ONLY").unwrap_or_default();
    let picked: Vec<u32> = only
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "tessara".into();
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
    let third = UP + GARDEN_RISE * 3.0;
    let pool_x = GARDEN_X - GARDEN_DEEP * 2.0;
    // The views: lens, eye, where it looks, frames to settle, and the name.
    let views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        // As the picture has it: from the third terrace of the Sunward Gardens over the
        // skiff pool, up the river to the falls, the pergola on the right.
        (
            58.0,
            v(pool_x - 9.0, third + 2.3, 136.0),
            v(pool_x + 22.0, third - 5.0, 230.0),
            wait * 2,
            "the_sunward_gardens",
        ),
        // As the map has it: the whole city from over the sea, looking north.
        (
            40.0,
            v(60.0, 330.0, -760.0),
            v(0.0, 10.0, 0.0),
            wait * 3,
            "tessara_from_the_south",
        ),
        (
            50.0,
            v(150.0, MID + 60.0, -70.0),
            v(0.0, MID + 8.0, 40.0),
            wait,
            "the_measure_forum",
        ),
        (
            55.0,
            v(BROAD + 4.0, MID + 3.0, 40.0),
            v(0.0, R_STEP + 4.0, 118.0),
            wait,
            "the_twin_falls_above_the_forum",
        ),
        (
            58.0,
            v(84.0, MID + 2.2, -44.0),
            v(180.0, MID + 5.0, 20.0),
            wait,
            "the_pattern_exchange",
        ),
        (
            50.0,
            v(170.0, LOW + 46.0, -90.0),
            v(310.0, LOW + 6.0, -220.0),
            wait,
            "the_white_kilns",
        ),
        (
            52.0,
            v(110.0, LOW + 22.0, BASIN_S - 40.0),
            v(-40.0, LOW + 2.0, -170.0),
            wait,
            "rivergate_and_the_last_falls",
        ),
        (
            32.0,
            v(0.0, 1500.0, 40.0),
            v(0.0, 0.0, 41.0),
            wait * 3,
            "tessara_from_above",
        ),
        (
            60.0,
            v(104.0, UP + 1.9, 166.0),
            v(150.0, UP + 5.0, 190.0),
            wait,
            "a_street_of_the_common_courts",
        ),
        (
            52.0,
            v(-90.0, MID + 30.0, -90.0),
            v(-200.0, MID + 4.0, 20.0),
            wait,
            "the_fitting_quarter",
        ),
        (
            52.0,
            v(190.0, MID + 34.0, 120.0),
            v(300.0, MID + 12.0, 0.0),
            wait,
            "the_menders_steps",
        ),
        (
            50.0,
            v(300.0, UP + 44.0, 150.0),
            v(440.0, UP + 16.0, 320.0),
            wait,
            "the_living_terraces",
        ),
    ];
    for (pass, hour, compensation) in [(0u32, day, day_ev), (1, dusk, dusk_ev)] {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = 1200 + pass * 20 + k as u32;
            if !picked.is_empty() && !picked.contains(&number) {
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
