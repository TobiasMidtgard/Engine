//! `--script second_city`: the Second City, two cities one above the other, laid out after
//! its district plan (`wiki/src/images/cities/plans/second-city.svg`) and its picture
//! (`wiki/src/images/cities/second-city.jpg`).
//!
//! Below is the lawful city: the Great Boulevard from the harbour in the west to the Land
//! Gate in the old wall in the east, the Courts and the glass-roofed Arcades north of it,
//! the terraces of Lampward south of it, Wallside under the wall and the Harbour behind its
//! Long Mole. Above, five floors up, is the Eaves: a street of dark boards on iron arches
//! that runs the city's length in the courts behind the boulevard's houses, on both sides,
//! and crosses the boulevard on iron bridges with cabins on them. On it stand the sealed
//! houses of the High Slates, the Red Exchange under its Great Sail, the Dusk Stair, the
//! Hollow Market strung over the Arcades' roofs, the Pale Archive's white tower and, over
//! Lampward, the open lead roofs of the Moon Runs. Masts along the roof street carry the
//! night-sails: furled by night, spread by day.
//!
//! The kit builds the decks, bridges, arcades, sails, walls, quays and paving; what stands
//! on them is generated models from `assets/fetched/city/second/parts` (`sizes.txt` there
//! lists each one's width, height and depth). A model this machine lacks is left out. The
//! Codex's city is a mile and a half long; this one is a third of that, buildings full size.
//!
//! +X is west (the sea), +Z north.

use std::f64::consts::PI;
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::{dam, eaves};
use engine_kit::{Cover, KitPiece, Style};

use crate::city_fill::{self, Living, Plot, Street};
use crate::shots::{ShotScript, Step};
use crate::shots_arena_city::{Sizes, hash, model_in, unit};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where the generated models are, under the assets folder: the Second City's own, then
/// Keth Veyra's (boats, cranes, cargo, stalls).
const SETS: &[&str] = &["fetched/city/second", "fetched/city/keth"];
/// The city's ground over the editor's own, so that the sea can lie below the quays.
pub(crate) const G: f64 = 4.0;
/// The sea's surface.
const SEA_Y: f64 = 1.2;
/// The walk of the rooftop street.
pub(crate) const DECK_Y: f64 = G + 26.0;
/// Half the Great Boulevard's width, house front to house front.
pub(crate) const BLVD: f64 = 12.0;
/// The courts behind the boulevard's houses, either side: their near and far edges, and the
/// middle and width of the deck that stands in each.
pub(crate) const COURT: (f64, f64) = (26.0, 62.0);
pub(crate) const DECK_Z: f64 = 38.0;
pub(crate) const DECK_W: f64 = 22.0;
/// Where the fronts of the houses on the deck stand: the walk runs between this line and
/// the deck's inner edge.
pub(crate) const UP_FRONT: f64 = DECK_Z - 2.0;
/// The back streets: Court Street north of the boulevard and Tallow Lane south of it run
/// from `BACK` to `BACK + 12`.
pub(crate) const BACK: f64 = 76.0;
/// The city's ends: the boulevard's west end at the harbour square, the quay's edge, the
/// old wall in the east and the walls north and south.
pub(crate) const WEST_END: f64 = 190.0;
pub(crate) const QUAY_X: f64 = 290.0;
pub(crate) const WALL_X: f64 = -300.0;
pub(crate) const WALL_N: f64 = 214.0;
pub(crate) const WALL_S: f64 = -240.0;
/// The streets that cross the boulevard from north to south (their middles; each is 12 m
/// wide), and the bridges of the Eaves over the boulevard.
pub(crate) const CROSS: [f64; 4] = [104.0, 14.0, -76.0, -186.0];
pub(crate) const BRIDGES: [f64; 5] = [150.0, 60.0, -25.0, -130.0, -240.0];
/// The Arcades' four covered streets (their middles) and where they run from and to.
pub(crate) const ARCADES: [f64; 4] = [-160.0, -122.0, -84.0, -46.0];
pub(crate) const ARCADE_Z: (f64, f64) = (90.0, 206.0);
/// The Moon Runs: the middles of the two long roofs over Lampward's yards, and their ends.
pub(crate) const RUNS: [f64; 2] = [-108.0, -160.0];
pub(crate) const RUN_X: (f64, f64) = (-170.0, 62.0);
/// The turns that face a model's front north, south, west and east.
const NORTH: f64 = 0.0;
const SOUTH: f64 = PI;
const WEST: f64 = PI * 0.5;
const EAST: f64 = -PI * 0.5;
/// The colours of the city's lights: gas, the Red Exchange's oxblood glass, the Hollow
/// Market's violet and the cold blue of ward-thread.
const GAS: [f32; 3] = [1.0, 0.74, 0.44];
const RED: [f32; 3] = [1.0, 0.1, 0.07];
const VIOLET: [f32; 3] = [0.6, 0.28, 1.0];
const WARD: [f32; 3] = [0.3, 0.72, 1.0];

/// Put a full moon low over the old wall, in the east, at `hour`: a night early in summer,
/// when the full moon rises south of east, and the day of the month on which it stands
/// about seven degrees up at that hour.
fn moon_over_the_wall(world: &mut World, hour: f32, moon_lux: f32, night_fill: f32) {
    let Some(mut sky) = world.get_resource::<engine_weather::Sky>().copied() else {
        return;
    };
    sky.hour = hour;
    sky.day_of_year = 150.0;
    let (Some(climate), Some(sim)) = (
        world.get_resource::<engine_weather::Climate>(),
        world.get_resource::<engine_weather::WeatherSim>(),
    ) else {
        return;
    };
    let mut best = (f32::MAX, sky.moon_phase);
    for i in 0..600 {
        sky.moon_phase = 0.3 + i as f32 * 0.0005;
        let moon = engine_weather::sky::compute_lights(&sky, climate, sim).moon_dir;
        let up = moon.y.clamp(-1.0, 1.0).asin().to_degrees();
        // East is -X.
        if moon.x < 0.0 && (up - 7.0).abs() < best.0 {
            best = ((up - 7.0).abs(), sky.moon_phase);
        }
    }
    sky.moon_phase = best.1;
    // A bright moon and a blue fill, so the roofs and the iron read beside the gas light.
    sky.moon_lux = moon_lux;
    sky.night_fill = night_fill;
    world.insert_resource(sky);
}

/// One of the city's models at `at`, turned `yaw` and scaled, if this machine has it.
/// `SECOND_PARTS` names another folder beside `parts` to look in first.
/// `yaw` is the way its front looks, whichever side of the model that is.
fn model(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f64) -> Option<Entity> {
    let turn = facing(name).unwrap_or(0.0);
    model_in(world, SETS, "SECOND_PARTS", name, at, yaw + turn, scale)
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

/// A gas lamp at `at` and its light. The lamp's lanterns hang either side of the post along
/// X, so its light is two halves a step off the post along Z, below the lanterns, where
/// neither the post nor a lantern stands in their way.
fn lamp(world: &mut World, at: DVec3, scale: f64, lumens: f32, range: f32) {
    model(world, "gas_lamp", at, 0.0, scale);
    // The boulevard's lamps get both halves; a lesser street's lamp one light.
    let sides: &[f64] = if lumens > 6000.0 {
        &[-1.0, 1.0]
    } else {
        &[1.0]
    };
    for side in sides {
        glow(
            world,
            at + DVec3::new(0.0, 3.1 * scale, side * 0.7),
            GAS,
            lumens / sides.len() as f32,
            range,
        );
    }
}

/// A building standing in the city: its kind, where, which way it faces, its size, and
/// whether it stands on the Eaves.
pub(crate) struct House {
    pub name: &'static str,
    pub at: DVec3,
    pub yaw: f64,
    pub size: [f64; 3],
    pub up: bool,
}

/// The turn that brings a model's front to the way it is asked to face, where its front
/// is known: the models come with their fronts on different sides.
fn facing(name: &str) -> Option<f64> {
    match name {
        "boulevard_block" | "eaves_house" | "clock_tower" | "harbour_warehouse"
        | "wall_tenement" | "night_garden" | "eaves_tavern" | "iron_stair" => Some(0.0),
        "blood_house" | "curio_shop" | "slate_house" | "theatre" | "customs_hall" | "clan_den"
        | "sail_loft" => Some(-PI * 0.5),
        "boulevard_mansion" | "town_house" | "town_pair" | "red_rotunda" | "magistrates_hall"
        | "arcade_shops" | "prison" | "net_row" | "tannery" | "tall_house" | "speakers_chimney" => {
            Some(PI * 0.5)
        }
        _ => None,
    }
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

/// The house of parts (`engine_kit::house`, look "second") that stands where the common house
/// `name` stood, `wide` across, `deepest` deep at most and about `high`; `None` for anything
/// else, which keeps its model.
fn parted(name: &str, wide: f64, deepest: f64, high: f64, n: i32) -> Option<(KitPiece, [f64; 3])> {
    // Only the lawful city's ordinary houses: the Eaves keep their own crooked roof houses.
    if !matches!(name, "town_house" | "tall_house") {
        return None;
    }
    let floors = (((high - 2.5) / 3.0).round() as u32).clamp(1, 4);
    let shop = wide > 5.0 && hash(n, 0, 95).is_multiple_of(4);
    let flags = if shop { engine_kit::house::SHOP } else { 0 };
    city_fill::house_of_parts("second", wide, deepest, floors, flags, n)
}

/// A row of buildings from `from` along `dir` (a unit step in the ground plane) for `len`
/// metres, their fronts on that line and facing `yaw`. `deep` is the deepest a building may
/// be (a deeper one is made smaller) and `pick` names each plot's building.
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
    pick: &dyn Fn(i32) -> &'static str,
) {
    let out = DVec3::new(yaw.sin(), 0.0, yaw.cos());
    let up = from.y > G + 10.0;
    let mut t = 0.0;
    let mut plot = (from.x * 3.0 + from.z * 7.0) as i32;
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
        // A common house is merged out of parts, its front on the line, wall to wall with
        // the next.
        let room = (len + 0.5 - t).min(wide);
        if let Some((piece, size)) = parted(name, room, size[2] * scale, size[1] * scale, plot) {
            if t + size[0] > len + 0.5 {
                misses += 1;
                continue;
            }
            let at = from + dir * (t + size[0] * 0.5) - out * (size[2] * 0.5);
            kit(world, piece, at, yaw);
            houses.push(House {
                name,
                at,
                yaw,
                size,
                up,
            });
            t += size[0] + 0.04;
            continue;
        }
        if t + wide > len + 0.5 {
            misses += 1;
            continue;
        }
        let at = from + dir * (t + wide * 0.5) - out * (size[2] * scale * 0.5);
        if model_in(world, SETS, "SECOND_PARTS", name, at, yaw + turn, scale).is_some() {
            houses.push(House {
                name,
                at,
                yaw,
                size: [wide, size[1] * scale, size[2] * scale],
                up,
            });
        }
        t += wide + 0.15 + 0.5 * unit(plot, 7, 3);
    }
}

/// The stretches of a line from `a` to `b` that the cross streets leave: each `(from, to)`.
pub(crate) fn blocks(a: f64, b: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut from = a;
    let mut cuts: Vec<f64> = CROSS.iter().copied().filter(|c| *c > a && *c < b).collect();
    cuts.sort_by(|x, y| x.total_cmp(y));
    for c in cuts {
        if c - 6.0 > from + 4.0 {
            out.push((from, c - 6.0));
        }
        from = c + 6.0;
    }
    if b > from + 4.0 {
        out.push((from, b));
    }
    out
}

/// The stretches of a deck from `a` to `b` where houses can stand: clear of the cross streets
/// below and of the bridges and spurs that land on it.
fn deck_blocks(a: f64, b: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for (x0, x1) in blocks(a, b) {
        let mut from = x0;
        let mut cuts: Vec<f64> = BRIDGES
            .iter()
            .copied()
            .filter(|c| *c > x0 && *c < x1)
            .collect();
        cuts.sort_by(|x, y| x.total_cmp(y));
        for c in cuts {
            if c - 5.0 > from + 4.0 {
                out.push((from, c - 5.0));
            }
            from = c + 5.0;
        }
        if x1 > from + 4.0 {
            out.push((from, x1));
        }
    }
    out
}

/// A deck along the boulevard from `x0` to `x1` whose switches change along it: `breaks` are
/// where they may change and `flags` gives them for the stretch round a place.
fn deck_run(
    world: &mut World,
    (x0, x1): (f64, f64),
    z: f64,
    wide: f64,
    breaks: &[f64],
    flags: &dyn Fn(f64) -> u32,
) {
    let mut at: Vec<f64> = breaks
        .iter()
        .copied()
        .filter(|b| *b > x0 + 0.5 && *b < x1 - 0.5)
        .collect();
    at.push(x0);
    at.push(x1);
    at.sort_by(|a, b| a.total_cmp(b));
    let mut from = at[0];
    let mut now = flags((at[0] + at[1]) * 0.5);
    for pair in at.windows(2).skip(1) {
        let next = flags((pair[0] + pair[1]) * 0.5);
        if next != now {
            deck_x(world, (from, pair[0]), z, wide, now);
            from = pair[0];
            now = next;
        }
    }
    deck_x(world, (from, x1), z, wide, now);
}

/// A stretch of deck along the boulevard (east to west) from `x0` to `x1`, its middle at
/// `z`, in pieces of even length.
fn deck_x(world: &mut World, (x0, x1): (f64, f64), z: f64, wide: f64, flags: u32) {
    let n = ((x1 - x0) / 44.0).ceil().max(1.0);
    let len = (x1 - x0) / n;
    for i in 0..n as i32 {
        kit(
            world,
            piece("eaves_deck", [len, DECK_Y - G, wide], flags, 1),
            DVec3::new(x0 + len * (i as f64 + 0.5), G, z),
            0.0,
        );
    }
}

/// A stretch of deck from south to north at `x`, from `z0` to `z1`.
fn deck_z(world: &mut World, x: f64, (z0, z1): (f64, f64), wide: f64, flags: u32) {
    let n = ((z1 - z0) / 44.0).ceil().max(1.0);
    let len = (z1 - z0) / n;
    for i in 0..n as i32 {
        kit(
            world,
            piece("eaves_deck", [len, DECK_Y - G, wide], flags, 1),
            DVec3::new(x, G, z0 + len * (i as f64 + 0.5)),
            WEST,
        );
    }
}

/// A pier under a deck that has none of its own.
fn pier(world: &mut World, x: f64, z: f64) {
    kit(
        world,
        piece("eaves_pier", [1.4, DECK_Y - G - 0.3, 1.4], 0, 1),
        DVec3::new(x, G, z),
        0.0,
    );
}

/// The ground, the sea, the quays and the Long Mole, the old wall, and the land beyond.
fn the_ground(world: &mut World) {
    let v = DVec3::new;
    // Cobbles under the whole city, and pale pavements along the boulevard.
    let (cx, lx) = ((QUAY_X + WALL_X) * 0.5, QUAY_X - WALL_X);
    let (cz, lz) = ((WALL_N + WALL_S) * 0.5, WALL_N - WALL_S);
    kit(
        world,
        piece("cobbled_ground", [lx + 16.0, G + 1.0, lz + 16.0], 0, 1),
        v(cx - 8.0, G, cz),
        0.0,
    );
    for side in [-1.0, 1.0] {
        kit(
            world,
            piece(
                "cobbled_ground",
                [WEST_END - WALL_X - 8.0, 0.16, 4.6],
                eaves::FLAGS,
                2,
            ),
            v(
                (WEST_END + WALL_X + 8.0) * 0.5,
                G + 0.16,
                side * (BLVD - 2.3),
            ),
            0.0,
        );
    }
    // The square before the Hall of Magistrates.
    kit(
        world,
        piece("cobbled_ground", [100.0, 0.12, 32.0], eaves::FLAGS, 3),
        v(72.0, G + 0.12, BACK + 28.0),
        0.0,
    );
    // The sea, and the green land outside the walls.
    kit(
        world,
        piece("dam_water", [2400.0, 3.0, 4200.0], dam::SEA, 1),
        v(QUAY_X + 1196.0, SEA_Y, 0.0),
        0.0,
    );
    for (i, (x, z, l, w)) in [
        (
            (QUAY_X + WALL_X - 1408.0) * 0.5,
            WALL_N + 700.0,
            QUAY_X - WALL_X + 1408.0,
            1384.0,
        ),
        (
            (QUAY_X + WALL_X - 1408.0) * 0.5,
            WALL_S - 700.0,
            QUAY_X - WALL_X + 1408.0,
            1384.0,
        ),
        (WALL_X - 708.0, cz, 1400.0, lz + 16.0),
    ]
    .into_iter()
    .enumerate()
    {
        kit(
            world,
            piece(
                "dam_step",
                [l, G + 0.9, w],
                dam::GREEN | dam::NO_EDGE,
                30 + i as u32,
            ),
            v(x, -1.0, z + w * 0.5),
            NORTH,
        );
    }
    // The quay wall along the harbour and the coast either side of it.
    kit(
        world,
        piece("dam_step", [lz + 1400.0, G + 1.0, 9.0], dam::NO_EDGE, 4),
        v(QUAY_X, -1.0, cz),
        WEST,
    );
    kit(
        world,
        piece("cobbled_ground", [26.0, 0.1, lz], eaves::QUAY, 5),
        v(QUAY_X - 13.0, G + 0.1, cz),
        0.0,
    );
    // The Long Mole: out from the quay south of the boulevard, then north to the Night
    // Berth, its parapet to the open sea.
    kit(
        world,
        piece("dam_step", [150.0, G + 1.4, 11.0], 0, 6),
        v(QUAY_X + 72.0, -1.0, -62.0),
        SOUTH,
    );
    kit(
        world,
        piece("dam_step", [232.0, G + 1.4, 11.0], 0, 7),
        v(QUAY_X + 152.0, -1.0, 54.0),
        WEST,
    );
    // The old wall round the landward sides, a tower every seventy metres or so, the Land
    // Gate where the boulevard meets it and a tall tower where the Eaves do.
    let wall = |world: &mut World, a: DVec3, b: DVec3, yaw: f64, seed: u32| {
        let len = a.distance(b);
        let n = (len / 36.0).ceil().max(1.0);
        for i in 0..n as i32 {
            let at = a.lerp(b, (i as f64 + 0.5) / n);
            kit(
                world,
                piece("curtain", [len / n, 11.0, 3.0], 0, seed + i as u32),
                at,
                yaw,
            );
        }
    };
    wall(world, v(WALL_X, G, 9.0), v(WALL_X, G, WALL_N), WEST, 40);
    wall(world, v(WALL_X, G, WALL_S), v(WALL_X, G, -9.0), WEST, 50);
    wall(
        world,
        v(WALL_X, G, WALL_N),
        v(QUAY_X - 2.0, G, WALL_N),
        0.0,
        60,
    );
    wall(
        world,
        v(WALL_X, G, WALL_S),
        v(QUAY_X - 2.0, G, WALL_S),
        0.0,
        80,
    );
    kit(
        world,
        piece("gatehouse", [18.0, 15.0, 10.0], 0, 3),
        v(WALL_X, G, 0.0),
        EAST,
    );
    for (i, z) in [WALL_S, -160.0, -84.0, 122.0, WALL_N]
        .into_iter()
        .enumerate()
    {
        kit(
            world,
            piece("tower", [8.0, 17.0, 8.0], 0, 10 + i as u32),
            v(WALL_X, G, z),
            0.0,
        );
    }
    // The Last Plank's tower.
    kit(
        world,
        piece("tower", [11.0, DECK_Y - G + 5.0, 11.0], 1, 20),
        v(WALL_X, G, DECK_Z),
        0.0,
    );
    for (i, x) in [-200.0, -100.0, 0.0, 100.0, 200.0, QUAY_X - 2.0]
        .into_iter()
        .enumerate()
    {
        for (k, z) in [WALL_N, WALL_S].into_iter().enumerate() {
            kit(
                world,
                piece("tower", [8.0, 17.0, 8.0], 0, 70 + (i * 2 + k) as u32),
                v(x, G, z),
                0.0,
            );
        }
    }
    // Low hills inland, so the land does not end in a line.
    for i in 0..26 {
        let a = PI * (0.5 + unit(i, 0, 7) * 1.0);
        let r = 900.0 + 900.0 * unit(i, 1, 7);
        let at = v(WALL_X - r * a.sin(), G - 2.0, r * a.cos() * 1.3);
        if at.x > WALL_X - 240.0 {
            continue;
        }
        let flags = if i % 3 == 0 { 0 } else { dam::WOODED };
        kit(
            world,
            piece(
                "valley_hill",
                [
                    300.0 + 380.0 * unit(i, 2, 7),
                    36.0 + 70.0 * unit(i, 3, 7),
                    240.0 + 260.0 * unit(i, 4, 7),
                ],
                flags,
                i as u32,
            ),
            at,
            unit(i, 5, 7) * PI,
        );
    }
}

/// The Great Boulevard and the two back streets: four rows of houses the city's length, two
/// either side, with a court between each pair for the Eaves to stand in.
fn the_boulevard(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let grand = |i: i32| match hash(i, 0, 11) % 5 {
        0 | 1 => "boulevard_block",
        2 | 3 => "boulevard_mansion",
        _ => "tall_house",
    };
    let poor = |i: i32| match hash(i, 0, 12) % 4 {
        0 => "town_pair",
        1 => "town_house",
        _ => "wall_tenement",
    };
    for (x0, x1) in blocks(WALL_X + 12.0, WEST_END) {
        let pick: &dyn Fn(i32) -> &'static str = if x1 < -180.0 { &poor } else { &grand };
        let len = x1 - x0;
        for side in [1.0, -1.0] {
            let (to_road, away) = if side > 0.0 {
                (SOUTH, NORTH)
            } else {
                (NORTH, SOUTH)
            };
            // On the boulevard, and on the back street behind the court.
            row(
                world,
                sizes,
                houses,
                v(x0, G, side * BLVD),
                DVec3::X,
                len,
                to_road,
                COURT.0 - BLVD,
                pick,
            );
            row(
                world,
                sizes,
                houses,
                v(x0, G, side * BACK),
                DVec3::X,
                len,
                away,
                BACK - COURT.1,
                pick,
            );
            // Back to back with those, a row of smaller houses on the lane under the deck.
            row(
                world,
                sizes,
                houses,
                v(x0, G, side * (COURT.1 - 12.0)),
                DVec3::X,
                len,
                to_road,
                12.0,
                &poor,
            );
        }
    }
    // Plane trees, gas lamps and carriages along the boulevard.
    let mut x = WALL_X + 20.0;
    let mut i = 0;
    while x < WEST_END - 6.0 {
        i += 1;
        let crossing = CROSS.iter().any(|c| (x - c).abs() < 8.0);
        for side in [-1.0, 1.0] {
            if crossing {
                continue;
            }
            // A young plane tree here and there, small enough to leave the lamps clear.
            if (i + if side > 0.0 { 0 } else { 2 }) % 4 == 0 {
                model(
                    world,
                    "plane_tree",
                    v(x + 6.0, G - 0.1, side * (BLVD - 3.0)),
                    unit(i, side as i32, 21) * PI * 2.0,
                    0.5 + 0.14 * unit(i, side as i32, 22),
                );
            }
            let at = v(x, G + 0.16, side * (BLVD - 4.2));
            lamp(world, at, 1.0, 7000.0, 32.0);
        }
        x += 12.0;
    }
    for i in 0..26 {
        let x = WALL_X + 30.0 + (WEST_END - WALL_X - 50.0) * unit(i, 0, 23);
        let lane = if i % 2 == 0 { 3.2 } else { -3.2 };
        model(
            world,
            "carriage",
            v(x, G, lane + unit(i, 1, 23) - 0.5),
            if i % 2 == 0 { WEST } else { EAST },
            1.0,
        );
    }
    // Lamps down the back streets and the cross streets.
    for z in [BACK + 6.0, -BACK - 6.0] {
        let mut x = WALL_X + 26.0;
        while x < WEST_END {
            let at = v(x, G, z + 4.6);
            lamp(world, at, 0.9, 4200.0, 24.0);
            x += 30.0;
        }
    }
    for c in CROSS {
        for z in [-52.0, -30.0, 30.0, 52.0] {
            let at = v(c + 4.8, G, z);
            lamp(world, at, 0.9, 4200.0, 22.0);
        }
    }
}

/// The Eaves along the boulevard: a deck in each court the city's length, bridges over the
/// boulevard between them, and the platforms that carry the High Slates and the Red
/// Exchange out over the houses of Court Street.
fn the_eaves(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let (east, west) = (WALL_X + 6.0, WEST_END - 4.0);
    let shelf = (DECK_Z + DECK_W * 0.5, BACK + 1.0);
    let (lane, spur) = (CROSS[1], BRIDGES[2]);
    for side in [1.0, -1.0] {
        // The deck, its railings open where a bridge or a spur lands and, on the north
        // deck, along the platforms.
        let (inner, outer) = if side > 0.0 {
            (eaves::NO_RAIL_BACK, eaves::NO_RAIL_FRONT)
        } else {
            (eaves::NO_RAIL_FRONT, eaves::NO_RAIL_BACK)
        };
        let mut breaks = Vec::new();
        for b in BRIDGES {
            breaks.extend([b - 3.5, b + 3.5]);
        }
        breaks.extend([
            lane - 3.5,
            lane + 3.5,
            lane + 6.0,
            CROSS[0] - 6.0,
            CROSS[0] + 6.0,
        ]);
        let flags = |x: f64| {
            let mut f = eaves::LANTERNS;
            if BRIDGES.iter().any(|b| (x - b).abs() < 3.5) {
                f = inner | eaves::NO_PIERS;
                if (x - spur).abs() < 3.5 {
                    f |= outer;
                }
            }
            if side > 0.0 {
                if (x - lane).abs() < 3.5 {
                    f |= outer;
                }
                if x > lane + 6.0 && (x - CROSS[0]).abs() > 6.0 {
                    f |= outer;
                }
            }
            f
        };
        deck_run(world, (east, west), side * DECK_Z, DECK_W, &breaks, &flags);
        let mut x = east + 16.0;
        while x < west {
            glow(
                world,
                v(x, DECK_Y + 3.0, side * (DECK_Z - DECK_W * 0.5 + 0.6)),
                GAS,
                2400.0,
                15.0,
            );
            x += 33.0;
        }
    }
    // The bridges, each with its cabin.
    let reach = DECK_Z - DECK_W * 0.5 + 0.4;
    for (i, b) in BRIDGES.into_iter().enumerate() {
        kit(
            world,
            piece(
                "eaves_bridge",
                [reach * 2.0, 4.4, 5.4],
                eaves::CABIN | eaves::LANTERNS,
                i as u32,
            ),
            v(b, DECK_Y, 0.0),
            WEST,
        );
        glow(world, v(b, DECK_Y + 2.0, 0.0), GAS, 2600.0, 14.0);
    }
    // The platforms over Court Street's houses, from the cross street at the Arcades' edge
    // to the harbour end, on lattice girders.
    for (x0, x1) in blocks(lane + 6.0, west) {
        deck_x(
            world,
            (x0, x1),
            (shelf.0 + shelf.1) * 0.5,
            shelf.1 - shelf.0,
            eaves::NO_PIERS | eaves::TRUSS | eaves::NO_RAIL_BACK,
        );
    }
    // The First Plank: a gantry on from the north deck's end over the warehouses' yard.
    deck_x(
        world,
        (west, 250.0),
        DECK_Z,
        5.0,
        eaves::NO_PIERS | eaves::TRUSS,
    );
    for x in [195.0, 217.0, 244.0] {
        pier(world, x, DECK_Z);
    }
    // The High Slates: the sealed houses on the platform, night gardens before them.
    let slates = (CROSS[0] + 8.0, west - 2.0);
    row(
        world,
        sizes,
        houses,
        v(slates.0, DECK_Y, UP_FRONT),
        DVec3::X,
        slates.1 - slates.0,
        SOUTH,
        26.0,
        &|_| "slate_house",
    );
    for (i, x) in [slates.0 + 10.0, slates.0 + 40.0, slates.1 - 12.0]
        .into_iter()
        .enumerate()
    {
        model(
            world,
            "night_garden",
            v(x, DECK_Y, DECK_Z - 3.5),
            if i % 2 == 0 { SOUTH } else { NORTH },
            1.0,
        );
        glow(world, v(x, DECK_Y + 2.6, DECK_Z - 3.5), WARD, 900.0, 10.0);
    }
    // The Red Exchange: the rotunda on the platform under the Great Sail, a row of blood
    // houses along the walk either side of the square before it, more of them flanking it,
    // and stalls on the square.
    let mid = (CROSS[0] + CROSS[1]) * 0.5;
    model(
        world,
        "red_rotunda",
        v(mid, DECK_Y, DECK_Z + 22.0),
        SOUTH,
        1.5,
    );
    let mut blood = Vec::new();
    for dx in [16.0, 25.0, 34.0] {
        for side in [-1.0, 1.0] {
            blood.push((side * dx, UP_FRONT + 4.4, SOUTH));
        }
    }
    for dz in [19.0, 29.0] {
        blood.push((-31.0, DECK_Z + dz, WEST));
        blood.push((31.0, DECK_Z + dz, EAST));
    }
    for (dx, z, yaw) in blood {
        let at = v(mid + dx, DECK_Y, z);
        if model(world, "blood_house", at, yaw, 1.0).is_some() {
            houses.push(House {
                name: "blood_house",
                at,
                yaw,
                size: [6.6, 9.0, 8.7],
                up: true,
            });
        }
        let out = DVec3::new(yaw.sin(), 0.0, yaw.cos());
        glow(world, at + out * 4.0 + DVec3::Y * 3.0, RED, 4200.0, 15.0);
    }
    for (dx, dz) in [(-6.5, 5.0), (6.5, 5.0), (-13.0, 9.0), (13.0, 9.0)] {
        let at = v(mid + dx, DECK_Y, DECK_Z + dz);
        model(world, "bazaar_stall", at, SOUTH, 1.0);
        glow(world, at + DVec3::Y * 2.4, WARD, 700.0, 7.0);
    }
    for (dx, dz) in [(0.0, 7.0), (-13.0, 16.0), (13.0, 16.0), (0.0, 36.0)] {
        glow(
            world,
            v(mid + dx, DECK_Y + 5.0, DECK_Z + dz),
            RED,
            9000.0,
            24.0,
        );
    }
    // East of the Exchange, over the Arcades' block and Wallside: tall crooked houses, the
    // riggers' lofts and shops, their backs to the deck's outer edge.
    let north = |i: i32| match hash(i, 1, 13) % 7 {
        0 => "sail_loft",
        1 | 2 => "curio_shop",
        3 => "eaves_tavern",
        _ => "eaves_house",
    };
    for (x0, x1) in deck_blocks(east + 8.0, CROSS[1] - 6.0) {
        row(
            world,
            sizes,
            houses,
            v(x0 + 2.0, DECK_Y, UP_FRONT),
            DVec3::X,
            x1 - x0 - 4.0,
            SOUTH,
            10.0,
            &north,
        );
    }
    // The south deck: curio shops and bazaar stalls opposite the Exchange, houses beyond.
    let south = |i: i32| match hash(i, 2, 14) % 6 {
        0 | 1 => "curio_shop",
        2 => "blood_house",
        3 => "eaves_tavern",
        _ => "eaves_house",
    };
    for (x0, x1) in deck_blocks(east + 8.0, west) {
        row(
            world,
            sizes,
            houses,
            v(x0 + 2.0, DECK_Y, -UP_FRONT),
            DVec3::X,
            x1 - x0 - 4.0,
            NORTH,
            10.0,
            &south,
        );
    }
    if sizes.has("bazaar_stall") {
        for i in 0..22 {
            let x = east + 20.0 + (west - east - 40.0) * unit(i, 0, 31);
            if BRIDGES.iter().any(|b| (x - b).abs() < 7.0) {
                continue;
            }
            let at = v(
                x,
                DECK_Y,
                -(DECK_Z - DECK_W * 0.5) - 2.0 - 0.8 * unit(i, 1, 31),
            );
            model(world, "bazaar_stall", at, SOUTH, 1.0);
            if i % 2 == 0 {
                glow(world, at + DVec3::Y * 2.4, VIOLET, 1500.0, 9.0);
            }
        }
    }
    // The Dusk Stair, in the cross street at the Arcades' corner, up to the north deck.
    model(
        world,
        "iron_stair",
        v(CROSS[2], G, COURT.0 - 4.6),
        SOUTH,
        1.0,
    );
    glow(
        world,
        v(CROSS[2], G + 6.0, COURT.0 - 11.0),
        GAS,
        4000.0,
        18.0,
    );
}

/// The masts and night-sails along the roof street, and the Great Sail over the Exchange.
fn the_sails(world: &mut World, spread: bool) {
    let v = DVec3::new;
    let flag = if spread { 0 } else { eaves::FURLED };
    let mut stops: Vec<f64> = BRIDGES.to_vec();
    stops.push(WEST_END);
    stops.push(WALL_X + 8.0);
    stops.sort_by(|a, b| a.total_cmp(b));
    let mut k = 0;
    for pair in stops.windows(2) {
        let (a, b) = (pair[0] + 9.0, pair[1] - 9.0);
        let n = ((b - a) / 42.0).floor().max(1.0);
        let step = (b - a) / n;
        for i in 0..n as i32 {
            let x = a + step * (i as f64 + 0.5);
            for side in [1.0, -1.0] {
                k += 1;
                if side < 0.0 && k % 3 == 0 {
                    continue;
                }
                kit(
                    world,
                    piece("night_sail", [step - 7.0, 13.0, 10.0], flag, 1),
                    v(x, DECK_Y, side * (DECK_Z - 5.0)),
                    0.0,
                );
                glow(
                    world,
                    v(x, DECK_Y + 8.0, side * (DECK_Z - 5.0)),
                    WARD,
                    1200.0,
                    16.0,
                );
            }
        }
    }
    let mid = (CROSS[0] + CROSS[1]) * 0.5;
    kit(
        world,
        piece("night_sail", [50.0, 36.0, 30.0], flag, 2),
        v(mid, DECK_Y, DECK_Z + 22.0),
        0.0,
    );
}

/// The Courts: the Hall of Magistrates on its square with the clock tower beside it (the
/// Quiet Bell hangs in its top), the Bridewell, the advocates' houses, and at the head of
/// the lane the Pale Archive's white tower with the Eaves' spur out to it.
fn the_courts(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let street = BACK + 12.0;
    let hall = v(72.0, G, street + 60.0);
    model(world, "magistrates_hall", hall, SOUTH, 1.0);
    model(world, "clock_tower", v(34.0, G, street + 34.0), SOUTH, 1.0);
    // The Quiet Bell: a red light in the bell chamber, the upper city's half of the tower.
    glow(world, v(23.6, G + 33.5, street + 26.7), RED, 5000.0, 14.0);
    model(world, "prison", v(156.0, G, street + 96.0), SOUTH, 1.0);
    for dx in [-36.0, -12.0, 12.0, 36.0] {
        let at = v(72.0 + dx, G + 0.12, street + 8.0);
        lamp(world, at, 1.0, 5200.0, 26.0);
    }
    let grand = |i: i32| match hash(i, 3, 15) % 3 {
        0 => "boulevard_block",
        _ => "boulevard_mansion",
    };
    // West of the square on Court Street, and a street of advocates behind the Hall.
    row(
        world,
        sizes,
        houses,
        v(128.0, G, street),
        DVec3::X,
        58.0,
        SOUTH,
        16.0,
        &grand,
    );
    row(
        world,
        sizes,
        houses,
        v(62.0, G, WALL_N - 24.0),
        DVec3::X,
        72.0,
        SOUTH,
        15.0,
        &grand,
    );
    // The Pale Archive, and the spur from the north deck up the lane to a platform round it.
    let lane = CROSS[1];
    let tower = v(lane + 26.0, G, WALL_N - 30.0);
    model(world, "pale_tower", tower, SOUTH, 1.2);
    deck_z(
        world,
        lane,
        (DECK_Z + DECK_W * 0.5, tower.z + 2.5),
        5.0,
        eaves::LANTERNS,
    );
    deck_x(
        world,
        (lane + 2.5, tower.x - 15.0),
        tower.z,
        5.0,
        eaves::NO_PIERS | eaves::TRUSS,
    );
    kit(
        world,
        piece(
            "eaves_deck",
            [30.0, DECK_Y - G, 24.0],
            eaves::NO_PIERS | eaves::TRUSS,
            9,
        ),
        v(tower.x, G, tower.z),
        0.0,
    );
    for (dx, dz) in [(-14.0, -11.0), (-14.0, 11.0), (14.0, -11.0), (14.0, 11.0)] {
        pier(world, tower.x + dx, tower.z + dz);
    }
    glow(
        world,
        tower + v(0.0, DECK_Y - G + 6.0, -9.0),
        WARD,
        5000.0,
        26.0,
    );
}

/// The Arcades: four covered streets of shops under glass, the Matinée at their corner, and
/// the Hollow Market on a deck strung across their roofs.
fn the_arcades(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let (z0, z1) = ARCADE_Z;
    let shops = |_: i32| "arcade_shops";
    for (i, c) in ARCADES.into_iter().enumerate() {
        let flags = if i == 3 { eaves::BLACK } else { 0 };
        kit(
            world,
            piece("glass_arcade", [z1 - z0, 16.0, 9.0], flags, 1),
            v(c, G, (z0 + z1) * 0.5),
            WEST,
        );
        row(
            world,
            sizes,
            houses,
            v(c + 4.5, G, z0),
            DVec3::Z,
            z1 - z0,
            EAST,
            12.0,
            &shops,
        );
        row(
            world,
            sizes,
            houses,
            v(c - 4.5, G, z0),
            DVec3::Z,
            z1 - z0,
            WEST,
            12.0,
            &shops,
        );
        let mut z = z0 + 10.0;
        while z < z1 {
            glow(world, v(c, G + 9.0, z), GAS, 7000.0, 22.0);
            z += 20.0;
        }
    }
    // The Matinée and the hotels beside it.
    model(world, "theatre", v(-6.0, G, BACK + 12.0 + 22.0), SOUTH, 1.0);
    row(
        world,
        sizes,
        houses,
        v(-24.0, G, WALL_N - 24.0),
        DVec3::X,
        30.0,
        SOUTH,
        15.0,
        &|_| "boulevard_mansion",
    );
    // The Hollow Market: a deck across the arcades' roofs on piers in the lanes between
    // them, a spur to it from the north deck, and its stalls and shops.
    let (mz, mw) = (150.0, 24.0);
    let spur = BRIDGES[2];
    let (mx0, mx1) = (ARCADES[0] - 19.5, spur + 3.0);
    deck_x(
        world,
        (mx0, mx1),
        mz,
        mw,
        eaves::NO_PIERS | eaves::TRUSS | eaves::LANTERNS,
    );
    let mut lanes: Vec<f64> = ARCADES.windows(2).map(|p| (p[0] + p[1]) * 0.5).collect();
    lanes.push(mx0 + 1.2);
    lanes.push(mx1 - 1.6);
    for x in lanes {
        for z in [mz - mw * 0.5 + 1.2, mz + mw * 0.5 - 1.2] {
            pier(world, x, z);
        }
    }
    deck_z(
        world,
        spur,
        (DECK_Z + DECK_W * 0.5, COURT.1),
        6.0,
        eaves::LANTERNS,
    );
    deck_z(
        world,
        spur,
        (COURT.1, BACK + 12.0),
        6.0,
        eaves::NO_PIERS | eaves::TRUSS,
    );
    deck_z(
        world,
        spur,
        (BACK + 12.0, mz - mw * 0.5),
        6.0,
        eaves::LANTERNS,
    );
    let wares = |i: i32| match hash(i, 4, 16) % 3 {
        0 => "curio_shop",
        _ => "eaves_house",
    };
    row(
        world,
        sizes,
        houses,
        v(mx0 + 3.0, DECK_Y, mz + 2.0),
        DVec3::X,
        mx1 - mx0 - 14.0,
        SOUTH,
        9.5,
        &wares,
    );
    if sizes.has("bazaar_stall") {
        for i in 0..30 {
            let x = mx0 + 5.0 + (mx1 - mx0 - 18.0) * (i as f64 + 0.5) / 30.0;
            let near = i % 2 == 0;
            let at = v(x, DECK_Y, mz - if near { 9.0 } else { 3.6 });
            model(
                world,
                "bazaar_stall",
                at,
                if near { NORTH } else { SOUTH },
                1.0,
            );
            if i % 3 == 0 {
                glow(world, at + DVec3::Y * 2.6, VIOLET, 2600.0, 12.0);
            } else if i % 3 == 1 {
                glow(world, at + DVec3::Y * 2.6, WARD, 1400.0, 10.0);
            }
        }
    }
}

/// Lampward: six rows of terraces south of Tallow Lane, and over the yards between them the
/// Moon Runs, long open roofs of lead with the clans' dens, the Speaker's Chimney, the
/// Trial Roof and no lamps at all.
fn lampward(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let homes = |i: i32| match hash(i, 5, 17) % 5 {
        0 | 1 => "town_pair",
        _ => "town_house",
    };
    let poor = |i: i32| match hash(i, 5, 18) % 3 {
        0 => "town_house",
        _ => "wall_tenement",
    };
    // Each row's front and the way it faces; the yards lie between rows 1-2, 3-4 and 5-6.
    let rows = [
        (-BACK - 12.0, NORTH),
        (-128.0, SOUTH),
        (-140.0, NORTH),
        (-180.0, SOUTH),
        (-192.0, NORTH),
        (WALL_S + 12.0, SOUTH),
    ];
    for (x0, x1) in blocks(WALL_X + 12.0, WEST_END + 8.0) {
        let pick: &dyn Fn(i32) -> &'static str = if x1 < -180.0 { &poor } else { &homes };
        for (front, yaw) in rows {
            row(
                world,
                sizes,
                houses,
                v(x0, G, front),
                DVec3::X,
                x1 - x0,
                yaw,
                12.0,
                pick,
            );
        }
    }
    for z in [-134.0, -186.0, WALL_S + 6.0] {
        let mut x = WALL_X + 30.0;
        let mut i = 0;
        while x < WEST_END {
            i += 1;
            let at = v(x, G, z + if i % 2 == 0 { 4.4 } else { -4.4 });
            lamp(world, at, 0.9, 4200.0, 22.0);
            x += 26.0;
        }
    }
    // The Moon Runs.
    for z in RUNS {
        deck_x(world, RUN_X, z, 18.0, eaves::LEADS | eaves::LANE);
    }
    // Gantries from run to run, and the Trial Roof between them on its own piers.
    let gap = (RUNS[0] - 9.0, RUNS[1] + 9.0);
    for (i, x) in [40.0, -140.0].into_iter().enumerate() {
        kit(
            world,
            piece(
                "eaves_bridge",
                [gap.0 - gap.1 + 0.6, 3.6, 3.4],
                0,
                10 + i as u32,
            ),
            v(x, DECK_Y, (gap.0 + gap.1) * 0.5),
            WEST,
        );
    }
    let trial = (-66.0, -26.0);
    kit(
        world,
        piece(
            "eaves_deck",
            [trial.1 - trial.0, DECK_Y - G, gap.0 - gap.1],
            eaves::LEADS | eaves::NO_PIERS | eaves::TRUSS,
            11,
        ),
        v((trial.0 + trial.1) * 0.5, G, (gap.0 + gap.1) * 0.5),
        0.0,
    );
    for x in [trial.0 + 2.0, trial.1 - 2.0] {
        pier(world, x, -134.0);
    }
    for i in 0..14 {
        let a = i as f64 / 14.0 * PI * 2.0;
        kit(
            world,
            piece("chimney_stack", [1.4, 2.6, 0.8], 0, i as u32),
            v(-46.0 + a.cos() * 15.0, DECK_Y, -134.0 + a.sin() * 12.0),
            a,
        );
    }
    // Dens under their great roofs, the Speaker's Chimney, and stacks along the runs.
    for (i, x) in [-150.0, -112.0, -6.0, 26.0, 50.0].into_iter().enumerate() {
        let z = RUNS[i % 2];
        let at = v(x, DECK_Y, z);
        if model(
            world,
            "clan_den",
            at,
            if i % 2 == 0 { SOUTH } else { NORTH },
            1.0,
        )
        .is_some()
        {
            houses.push(House {
                name: "clan_den",
                at,
                yaw: SOUTH,
                size: [14.0, 7.0, 9.0],
                up: true,
            });
        }
    }
    model(
        world,
        "speakers_chimney",
        v(-90.0, DECK_Y, RUNS[0]),
        SOUTH,
        1.0,
    );
    model(world, "night_garden", v(-88.0, DECK_Y, RUNS[1]), SOUTH, 0.9);
    for i in 0..44 {
        let x = RUN_X.0 + 4.0 + (RUN_X.1 - RUN_X.0 - 8.0) * unit(i, 0, 41);
        let z = RUNS[(i % 2) as usize]
            + if hash(i, 1, 41).is_multiple_of(2) {
                7.6
            } else {
                -7.6
            };
        kit(
            world,
            piece(
                "chimney_stack",
                [1.2 + 1.6 * unit(i, 2, 41), 1.8 + 2.4 * unit(i, 3, 41), 0.8],
                0,
                20 + i as u32 % 6,
            ),
            v(x, DECK_Y, z),
            0.0,
        );
    }
    // The way over from the south deck, and the Leap: seven metres of nothing over Tallow
    // Lane.
    let over = BRIDGES[2];
    deck_z(
        world,
        over,
        (-BACK - 1.0, -DECK_Z - DECK_W * 0.5),
        4.0,
        eaves::NO_PIERS | eaves::TRUSS,
    );
    deck_z(
        world,
        over,
        (RUNS[0] + 9.0, -BACK - 8.0),
        4.0,
        eaves::NO_PIERS | eaves::TRUSS,
    );
}

/// Wallside: the tanneries on their brook and the mews under the wall, north of the
/// boulevard's poor end.
fn wallside(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let (x0, x1) = (WALL_X + 12.0, CROSS[3] - 6.0);
    let poor = |i: i32| match hash(i, 6, 19) % 3 {
        0 => "town_house",
        _ => "wall_tenement",
    };
    for (front, yaw) in [
        (BACK + 12.0, SOUTH),
        (140.0, SOUTH),
        (178.0, NORTH),
        (190.0, SOUTH),
    ] {
        row(
            world,
            sizes,
            houses,
            v(x0, G, front),
            DVec3::X,
            x1 - x0,
            yaw,
            13.0,
            &poor,
        );
    }
    // Tanners' Brook, and the works along it.
    kit(
        world,
        piece("dam_water", [x1 - x0, 0.3, 5.0], dam::RIVER, 9),
        v((x0 + x1) * 0.5, G + 0.08, 106.0),
        0.0,
    );
    for (i, x) in [x0 + 16.0, x0 + 46.0, x0 + 76.0].into_iter().enumerate() {
        model(
            world,
            "tannery",
            v(x, G, 119.0),
            if i % 2 == 0 { SOUTH } else { NORTH },
            1.0,
        );
    }
    for z in [134.0, 184.0] {
        let mut x = x0 + 12.0;
        while x < x1 {
            glow(world, v(x, G + 4.0, z), GAS, 3200.0, 20.0);
            x += 34.0;
        }
    }
}

/// The Harbour: warehouses behind the quay, the net rows, the customs house on the square
/// at the boulevard's end, ships at the quay and along the Long Mole.
fn the_harbour(world: &mut World, sizes: &Sizes, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let store = |_: i32| "harbour_warehouse";
    let nets = |i: i32| match hash(i, 7, 20) % 3 {
        0 => "town_house",
        _ => "net_row",
    };
    for (z0, z1) in [(34.0, WALL_N - 12.0), (WALL_S + 12.0, -34.0)] {
        // On the quay, facing the water; behind them across the yard, facing the town; and
        // the net rows across the street from those.
        row(
            world,
            sizes,
            houses,
            v(QUAY_X - 24.0, G, z0),
            DVec3::Z,
            z1 - z0,
            WEST,
            18.0,
            &store,
        );
        row(
            world,
            sizes,
            houses,
            v(224.0, G, z0),
            DVec3::Z,
            z1 - z0,
            EAST,
            16.0,
            &store,
        );
        row(
            world,
            sizes,
            houses,
            v(210.0, G, z0),
            DVec3::Z,
            z1 - z0,
            WEST,
            10.0,
            &nets,
        );
    }
    // The square at the boulevard's end: the customs house, lamps, the fish market.
    model(
        world,
        "customs_hall",
        v(WEST_END + 40.0, G, 26.0),
        SOUTH,
        1.0,
    );
    for (dx, dz) in [(12.0, -10.0), (12.0, 10.0), (50.0, -10.0), (50.0, 10.0)] {
        let at = v(WEST_END + dx, G, dz);
        lamp(world, at, 1.0, 5200.0, 26.0);
    }
    for i in 0..12 {
        let at = v(
            WEST_END + 22.0 + 36.0 * unit(i, 0, 51),
            G,
            -26.0 + 14.0 * unit(i, 1, 51),
        );
        let name = if i % 3 == 0 {
            "cargo_stack"
        } else {
            "fruit_stall"
        };
        model(world, name, at, unit(i, 2, 51) * PI * 2.0, 1.0);
    }
    // Cranes and cargo on the quay, lamps along it and along the mole.
    for (i, z) in [-150.0, -90.0, 70.0, 140.0].into_iter().enumerate() {
        model(world, "dock_crane", v(QUAY_X - 6.0, G, z), WEST, 1.2);
        for k in 0..4 {
            model(
                world,
                "cargo_stack",
                v(
                    QUAY_X - 9.0 - 6.0 * unit(i as i32, k, 52),
                    G,
                    z + 8.0 + 5.0 * k as f64,
                ),
                unit(i as i32, k, 53) * PI,
                1.0,
            );
        }
    }
    let mut z = WALL_S + 20.0;
    while z < WALL_N {
        let at = v(QUAY_X - 3.0, G, z);
        lamp(world, at, 0.9, 4200.0, 24.0);
        z += 38.0;
    }
    let top = G + 0.4;
    for i in 0..5 {
        let at = v(QUAY_X + 14.0 + 30.0 * i as f64, top, -56.5);
        lamp(world, at, 1.1, 5200.0, 26.0);
    }
    for i in 0..7 {
        let at = v(QUAY_X + 147.0, top, -40.0 + 34.0 * i as f64);
        lamp(world, at, 1.1, 5200.0, 26.0);
    }
    // Ships: cutters at the quay and the Night Berth, fishing boats and barges in the basin.
    let float = SEA_Y - 0.9;
    for (x, z, yaw) in [
        (QUAY_X + 9.0, 96.0, NORTH),
        (QUAY_X + 9.0, -116.0, NORTH),
        (QUAY_X + 136.0, 132.0, NORTH),
        (QUAY_X + 136.0, 56.0, SOUTH),
        (QUAY_X + 60.0, -46.0, WEST),
    ] {
        model(world, "cutter_ship", v(x, float, z), yaw, 1.0);
    }
    glow(world, v(QUAY_X + 140.0, G + 5.0, 150.0), RED, 4000.0, 24.0);
    for i in 0..12 {
        let at = v(
            QUAY_X + 22.0 + 100.0 * unit(i, 0, 54),
            SEA_Y - 0.3,
            -30.0 + 180.0 * unit(i, 1, 54),
        );
        let name = if i % 4 == 0 { "barge" } else { "fishing_boat" };
        model(world, name, at, unit(i, 2, 54) * PI * 2.0, 1.0);
    }
}

/// Lights at the doors of the upper city, by what each house is.
fn dress(world: &mut World, houses: &[House]) {
    for (i, h) in houses.iter().enumerate() {
        if !h.up || i % 2 == 1 {
            continue;
        }
        let out = DVec3::new(h.yaw.sin(), 0.0, h.yaw.cos());
        let at = h.at + out * (h.size[2] * 0.5 + 1.4) + DVec3::Y * 2.8;
        let color = match i % 6 {
            0 => RED,
            2 => VIOLET,
            _ => GAS,
        };
        glow(world, at, color, 2200.0, 13.0);
    }
}

/// What the households and shops leave in the streets before their doors, the yard walls
/// between neighbours and the lines over the lanes; the Eaves keep their decks clear.
/// `SECOND_BARE` leaves the streets as they were.
fn street_life(world: &mut World, houses: &[House]) -> usize {
    if std::env::var("SECOND_BARE").is_ok() {
        return 0;
    }
    let plots: Vec<Plot> = houses
        .iter()
        .filter(|h| !h.up)
        .map(|h| Plot {
            at: h.at,
            yaw: h.yaw,
            size: h.size,
        })
        .collect();
    // Nothing in the boulevard's carriageway or off the quay.
    let clear = |p: DVec3| p.z.abs() < BLVD - 2.6 || p.x > QUAY_X - 1.0;
    let street = Street {
        style: Style::Stone,
        shops: 3,
        lines: 3,
        lane: 9.0,
        clear: &clear,
    };
    let living = Living {
        walls: 30,
        galleries: 18,
        roofs: 45,
        steps: 45,
        cover: Cover::Slate,
        neat: false,
        clear: &clear,
    };
    let placed = city_fill::fronts(world, &plots, &street)
        + city_fill::gaps(world, &plots, &street)
        + city_fill::lines(world, &plots, &street)
        + the_promenade(world);
    let lived = city_fill::lived_in(world, &plots, &living);
    engine::core::log::info!("second city: {lived}");
    placed
}

/// Along the boulevard's pavements benches, trees in tubs and flower sellers, and lanterns over
/// the carriageway from kerb to kerb, clear of the bridges and the cross streets.
fn the_promenade(world: &mut World) -> usize {
    let style = Style::Stone;
    let kerb = BLVD - 3.9;
    let at = |x: f64, z: f64| DVec3::new(x, G + 0.16, z);
    let crossed = |x: f64| CROSS.iter().any(|c| (x - c).abs() < 11.0);
    let mut placed = 0;
    let (from, to) = (WALL_X + 24.0, WEST_END - 12.0);
    for i in 0..((to - from) / 9.0) as i32 {
        let x = from + 9.0 * i as f64;
        if crossed(x) {
            continue;
        }
        for (k, side) in [(0, -1.0), (1, 1.0)] {
            let roll = hash(i, k, 48);
            // (They look at the houses.)
            let yaw = if side > 0.0 { 0.0 } else { PI };
            let one = |world: &mut World, key: &str, flags: u32| {
                let p = at(x + 2.0 * unit(i, k, 49), side * kerb);
                city_fill::thing(world, style, key, [0.0; 3], flags, p, yaw, roll / 6)
            };
            placed += match roll % 6 {
                0 | 1 => one(world, "bench", 0),
                2 => one(world, "tree_tub", 1),
                3 => one(world, "stall", 0),
                _ => 0,
            };
        }
        if i % 3 == 1 {
            // (From house to house, high enough for a coach and its driver's hat.)
            let (p, wide) = (at(x + 4.0, 0.0) + DVec3::Y * 6.6, 2.0 * BLVD);
            let line = [wide, 0.9, 0.0];
            placed += city_fill::thing(world, style, "line", line, 2, p, PI * 0.5, i as u32);
        }
    }
    placed
}

/// The land outside the old wall, north, west and south of it, down to the coast.
fn the_land(world: &mut World) -> [usize; 2] {
    let taken = |p: DVec3| {
        let city = p.x > WALL_X - 16.0 && p.z < WALL_N + 16.0 && p.z > WALL_S - 16.0;
        // (The road in through the Land Gate.)
        let road = p.x < WALL_X && p.z.abs() < 11.0;
        // (Inland the hills begin.)
        city || road || p.x > QUAY_X - 14.0 || p.x < WALL_X - 200.0
    };
    let land = city_fill::Country {
        middle: DVec3::new(-40.0, G - 0.1, 0.0),
        reach: 620.0,
        yaw: -0.12,
        tilled: 70,
        trees: &[("oak", 12.0), ("beech", 14.0), ("birch", 9.0)],
        taken: &taken,
    };
    city_fill::country(world, &land)
}

fn build(world: &mut World, spread: bool) {
    let sizes = Sizes::load_sets(world, SETS);
    let mut houses = Vec::new();
    the_ground(world);
    the_boulevard(world, &sizes, &mut houses);
    the_eaves(world, &sizes, &mut houses);
    the_sails(world, spread);
    the_courts(world, &sizes, &mut houses);
    the_arcades(world, &sizes, &mut houses);
    lampward(world, &sizes, &mut houses);
    wallside(world, &sizes, &mut houses);
    the_harbour(world, &sizes, &mut houses);
    dress(world, &houses);
    let life = street_life(world, &houses);
    let [fields, trees] = the_land(world);
    engine::core::log::info!("second city: {fields} fields and {trees} trees outside the wall");
    crate::city_people::second::people(world, &houses);
    let up = houses.iter().filter(|h| h.up).count();
    engine::core::log::info!(
        "second city: {} different houses of parts",
        city_fill::designs("second")
    );
    engine::core::log::info!(
        "second city: {} buildings, {} of them on the roofs, {} things in the streets",
        houses.len(),
        up,
        life
    );
}

/// `--script second_city`: the city by night (views 1100 on) and by day (1120 on).
/// `SECOND_ONLY` picks views by number, `SECOND_WAIT` the frames each settles,
/// `SECOND_PARTS` another folder of models, `SECOND_NIGHT` and `SECOND_DAY` the hours times
/// a hundred, `SECOND_MOON` and `SECOND_FILL` the moon's light (lux) and the night's blue
/// fill times a hundred, and `SECOND_SAILS` (`spread` or `furled`) the night-sails; left unset they are
/// spread when only day views are asked for.
pub fn city(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: i32| -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let wait = env("SECOND_WAIT", 30) as u32;
    let night = env("SECOND_NIGHT", 2130) as f32 / 100.0;
    let day = env("SECOND_DAY", 1500) as f32 / 100.0;
    let night_ev = env("SECOND_NIGHT_EV", 0) as f32 / 10.0;
    let day_ev = env("SECOND_EV", 0) as f32 / 10.0;
    let haze = env("SECOND_HAZE", 30) as f32 * 1e-6;
    let moon_lux = env("SECOND_MOON", 150) as f32 / 100.0;
    let night_fill = env("SECOND_FILL", 70) as f32 / 100.0;
    let only = std::env::var("SECOND_ONLY").unwrap_or_default();
    let picked: Vec<u32> = only
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let spread = match std::env::var("SECOND_SAILS").as_deref() {
        Ok("spread") => true,
        Ok("furled") => false,
        _ => !picked.is_empty() && picked.iter().all(|n| *n >= 1120),
    };
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "second_city".into();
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
            build(world, spread);
        })),
        Step::Wait(3),
    ];
    // With people, the world plays for `SECOND_SETTLE` seconds (240) before the pictures,
    // so they are about their day at the day pictures' hour.
    if crate::city_people::share("SECOND_PEOPLE") > 0 {
        let away = v(-1100.0, 6.0, 500.0);
        let settle_s = env("SECOND_SETTLE", 240) as u32;
        let middles = vec![v(150.0, 0.0, -13.0), v(-150.0, 0.0, -13.0)];
        crate::city_people::settle_about(&mut steps, "second", day, settle_s, away, middles);
    }
    let walk = DECK_Z - 6.0;
    // The views: lens, eye, where it looks, frames to settle, and the name.
    let views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        // As the picture has it: down the boulevard from over its west end, the Eaves
        // either side and the bridges across.
        (
            52.0,
            v(136.0, G + 41.0, -2.0),
            v(-60.0, G + 12.0, 1.0),
            wait * 2,
            "the_great_boulevard_and_the_eaves",
        ),
        (
            36.0,
            v(500.0, 170.0, -250.0),
            v(20.0, 10.0, -10.0),
            wait * 3,
            "the_second_city_from_over_the_sea",
        ),
        (
            60.0,
            v(96.0, G + 2.0, -5.0),
            v(-60.0, G + 16.0, 3.0),
            wait,
            "on_the_great_boulevard",
        ),
        (
            60.0,
            v(118.0, DECK_Y + 1.8, walk - 2.0),
            v(64.0, DECK_Y + 6.0, DECK_Z + 12.0),
            wait,
            "on_the_roof_street_at_the_red_exchange",
        ),
        (
            50.0,
            v(8.0, DECK_Y + 22.0, 4.0),
            v(58.0, DECK_Y + 6.0, DECK_Z + 16.0),
            wait,
            "the_red_exchange",
        ),
        (
            50.0,
            v(196.0, DECK_Y + 16.0, 10.0),
            v(150.0, DECK_Y + 6.0, DECK_Z + 12.0),
            wait,
            "the_high_slates",
        ),
        (
            52.0,
            v(-8.0, DECK_Y + 20.0, 104.0),
            v(-110.0, DECK_Y - 4.0, 154.0),
            wait,
            "the_hollow_market_over_the_arcades",
        ),
        (
            32.0,
            v(-10.0, 1150.0, -14.0),
            v(-10.0, 0.0, -13.0),
            wait * 3,
            "the_second_city_from_above",
        ),
        (
            50.0,
            v(470.0, 34.0, 200.0),
            v(270.0, 10.0, 10.0),
            wait,
            "the_harbour_and_the_long_mole",
        ),
        (
            50.0,
            v(96.0, DECK_Y + 16.0, -66.0),
            v(-40.0, DECK_Y - 2.0, -134.0),
            wait,
            "the_moon_runs_over_lampward",
        ),
        (
            62.0,
            v(ARCADES[1], G + 1.8, ARCADE_Z.0 + 4.0),
            v(ARCADES[1], G + 5.5, ARCADE_Z.1),
            wait,
            "under_the_glass_of_the_arcades",
        ),
        (
            55.0,
            v(92.0, G + 2.0, BACK + 14.0),
            v(52.0, G + 22.0, BACK + 62.0),
            wait,
            "the_courts_and_the_quiet_bell",
        ),
        // Down a terrace street of Lampward at a walker's height, its houses either side.
        (
            58.0,
            v(90.0, G + 1.8, -135.0),
            v(20.0, G + 4.5, -133.5),
            wait,
            "a_terrace_street_of_lampward",
        ),
    ];
    for (pass, hour, compensation) in [(0u32, night, night_ev), (1, day, day_ev)] {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = 1100 + pass * 20 + k as u32;
            if !picked.is_empty() && !picked.contains(&number) {
                continue;
            }
            // Down in the street the lamps' own glare darkens the picture: open up a stop.
            let compensation = if pass == 0 && matches!(k, 2 | 10) {
                compensation + 1.0
            } else {
                compensation
            };
            let reach = from.distance(to) as f32;
            let far = reach > 380.0;
            steps.push(Step::Do(Box::new(move |world, editor| {
                if pass == 0 {
                    moon_over_the_wall(world, hour, moon_lux, night_fill);
                }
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
            let label = if pass == 0 { "_by_night" } else { "_by_day" };
            steps.push(Step::Shot(Box::leak(
                format!("{number}_{name}{label}").into_boxed_str(),
            )));
        }
    }
    ShotScript::new(dir_out, steps)
}
