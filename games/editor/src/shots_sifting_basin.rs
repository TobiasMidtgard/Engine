//! `--script sifting_basin`: the Sifting Basin laid out after its district plan
//! (`wiki/src/images/cities/plans/sifting-basin.svg`) and its pictures
//! (`wiki/src/images/cities/sifting-basin*.jpg`).
//!
//! The city fills a hollow in the desert. The kit builds the ground: seven rings of mud
//! terraces stepping down from the rim to the floor, cut by seven stairs and the ramp of the
//! Glass Road; the Windward Steps in the east as dry sand terraces between canvas sails; the
//! windcatcher walls and the Catch Ring outside the rim. What stands on it is generated
//! models from `assets/fetched/city/basin/parts` (`sizes.txt` there lists each one's width,
//! height and depth), a district's own kinds in its part of the hollow, with the Cistern Ward
//! and the Great Colony Fields on the floor. A model this machine lacks is left out.
//! Distances are about a sixth of the Codex's; buildings are full size.

use std::f64::consts::PI;
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::{arena, basin};
use engine_kit::{Cover, KitPiece, Style};

use crate::city_fill::{self, Living, Plot, Street};
use crate::shots::{ShotScript, Step};
use crate::shots_arena_city::{Sizes, dir, ground, hash, inward, lamp, model_in, outward, unit};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where the generated models are, under the assets folder: the Basin's own, then Arena
/// City's (its cypress).
const SETS: &[&str] = &["fetched/city/basin", "fetched/city/arena"];
/// The floor's edge: the first ring's inner edge from the centre.
pub(crate) const FLOOR_R: f64 = 100.0;
/// A ring's depth and how much higher each stands than the one below.
pub(crate) const DEPTH: f64 = 24.0;
const STEP: f64 = 8.0;
pub(crate) const RINGS: i32 = 6;
/// A ring's lane: its middle from the ring's inner edge, and its width. Houses stand on both
/// sides of it: a front row along the edge over the hollow and a back row against the wall
/// of the ring above.
pub(crate) const LANE: f64 = 12.2;
pub(crate) const LANE_WIDE: f64 = 4.4;
/// The dry steps a ring is cut into on the Windward Steps.
const SIFTS: i32 = 6;
/// The stairs down the hollow: bearing and width, degrees. They part the districts; the
/// seventh is the ramp of the Glass Road.
pub(crate) const STAIRS: [(f64, f64); 8] = [
    (40.0, 4.0),
    (90.0, 4.0),
    (140.0, 4.0),
    (205.0, 4.0),
    (250.0, 4.0),
    (300.0, 4.0),
    (318.0, 7.0),
    (345.0, 4.0),
];
/// How far outside the rim the Catch Ring lies, and how wide and deep it is.
const CATCH: f64 = 26.0;
const CATCH_WIDE: f64 = 10.0;
const CATCH_DEEP: f64 = 5.0;

/// Ring `k`'s inner edge from the centre, and the height of its terrace.
pub(crate) fn ring_r(k: i32) -> f64 {
    FLOOR_R + DEPTH * k as f64
}

pub(crate) fn ring_y(k: i32) -> f64 {
    STEP * (k + 1) as f64
}

/// The stretch of the hollow between stair `j` and the next, clear of both: from and to,
/// degrees.
pub(crate) fn sector(j: usize) -> (f64, f64) {
    let (a, w) = STAIRS[j];
    let (b, x) = STAIRS[(j + 1) % STAIRS.len()];
    let b = if b < a { b + 360.0 } else { b };
    (a + w * 0.5, b - x * 0.5)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum District {
    HighTerraces,
    Windward,
    Cradle,
    Whitekiln,
    Assay,
    Weighmarket,
}

pub(crate) fn district(degrees: f64) -> District {
    match degrees.rem_euclid(360.0) {
        a if !(40.0..345.0).contains(&a) => District::HighTerraces,
        a if a < 140.0 => District::Windward,
        a if a < 205.0 => District::Cradle,
        a if a < 250.0 => District::Whitekiln,
        a if a < 300.0 => District::Assay,
        _ => District::Weighmarket,
    }
}

/// The kinds of building a district is built of on ring `k`, the commonest first.
fn houses_of(d: District, k: i32) -> &'static [&'static str] {
    match d {
        District::HighTerraces => &[
            "merchant_villa",
            "court_house",
            "merchant_villa",
            "tall_house",
            "guesthouse",
        ],
        District::Windward => &["keepers_house"],
        District::Cradle => &[
            "keepers_house",
            "court_house",
            "keepers_house",
            "adobe_house",
        ],
        District::Whitekiln => &[
            "glass_studio",
            "kiln_house",
            "glass_studio",
            "tall_house",
            "adobe_house",
        ],
        District::Assay if k <= 1 => &["furnace_stack", "crushing_shed", "furnace_stack"],
        District::Assay => &["crushing_shed", "warehouse", "crushing_shed", "adobe_house"],
        District::Weighmarket => &[
            "caravan_court",
            "warehouse",
            "guesthouse",
            "tall_house",
            "adobe_house",
        ],
    }
}

/// Any town house, for a plot whose district's own kinds are not on this machine.
const COMMON: &[&str] = &["adobe_house", "court_house", "tall_house"];

/// The one great building of a sector on a ring, if it has one.
fn landmark(j: usize, k: i32) -> Option<&'static str> {
    match (j, k) {
        (6, 4) => Some("exchange_hall"),
        (6, 2) => Some("great_scales"),
        (4, 4) => Some("measures_house"),
        (3, 2) => Some("long_furnace"),
        (2, 3) => Some("brood_registry"),
        _ => None,
    }
}

/// How tall a kind of building may stand: a house little higher than the promenade of the
/// ring above; the great buildings stand over the rest.
fn tallest(name: &str) -> f64 {
    match name {
        "sailhouse" => 20.0,
        "furnace_stack" => 15.0,
        "measures_house" => 14.0,
        "exchange_hall" => 12.0,
        "long_furnace" | "brood_registry" => 11.0,
        "merchant_villa" | "guesthouse" | "tall_house" => STEP + 2.5,
        "great_scales" | "sifters_shrine" => 9.0,
        "crushing_shed" | "keepers_house" => 6.5,
        _ => STEP + 0.6,
    }
}

/// One of the city's models at `at`, turned `yaw` and scaled, if this machine has it.
/// `BASIN_PARTS` names another folder beside `parts` to look in first.
fn model(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f64) -> Option<Entity> {
    model_in(world, SETS, "BASIN_PARTS", name, at, yaw, scale)
}

fn piece(key: &str, size: [f64; 3], flags: u32, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, Style::Castle);
    p.size = [size[0] as f32, size[1] as f32, size[2] as f32];
    p.flags = flags;
    p.seed = seed;
    p
}

/// A lantern on its post at `at`, with its light.
fn post(world: &mut World, sizes: &Sizes, at: DVec3, yaw: f64) {
    for name in ["brass_lantern", "lamp_standard"] {
        if let Some([_, h, _]) = sizes.get(name) {
            model(world, name, at, yaw, 1.0);
            lamp(world, at + DVec3::Y * (h * 0.84), 2400.0, 16.0);
            return;
        }
    }
}

/// The ground: the floor, the rings and their stairs, the desert round the rim with the
/// Catch Ring in it, and the windcatcher walls.
fn hollow(world: &mut World) {
    let v = DVec3::new;
    use engine::render::MaterialPreset;
    ground(
        world,
        "Basin floor",
        v(0.0, 0.0, 0.0),
        [(FLOOR_R * 2.0 + 6.0) as f32; 2],
        StandardMaterial::preset(MaterialPreset::Plaster)
            .with_triplanar_world()
            .with_tint_hex(0xd9c7a8)
            .with_roughness(0.96),
    );
    for k in 0..RINGS {
        let (r, top) = (ring_r(k), ring_y(k));
        for &(a, wide) in &STAIRS {
            kit(
                world,
                piece("mud_stair", [r, STEP, DEPTH], arena::sector(wide as f32), 0),
                dir(a) * r + v(0.0, top - STEP, 0.0),
                inward(a),
            );
        }
        for j in 0..STAIRS.len() {
            let (from, to) = sector(j);
            let sand = district((from + to) * 0.5) == District::Windward;
            let arc = (to - from).to_radians() * (r + DEPTH * 0.6);
            let n = (arc / if sand { 24.0 } else { 12.0 }).round().max(1.0) as i32;
            let wide = (to - from) / n as f64;
            for i in 0..n {
                let a = from + wide * (i as f64 + 0.5);
                let seed = (hash(i, j as i32, k as u32) % 4) * 25;
                let angle = arena::sector(wide as f32);
                if sand {
                    // Dry steps: the sifting grounds.
                    let deep = DEPTH / SIFTS as f64;
                    for step in 0..SIFTS {
                        let out = deep * step as f64;
                        let rise = STEP * (step + 1) as f64 / SIFTS as f64;
                        kit(
                            world,
                            piece(
                                "mud_terrace",
                                [r + out, rise, deep],
                                angle | basin::SAND,
                                seed + step as u32,
                            ),
                            dir(a) * (r + out) + v(0.0, top - STEP, 0.0),
                            inward(a),
                        );
                    }
                } else {
                    kit(
                        world,
                        piece("mud_terrace", [r, STEP, DEPTH], angle, seed),
                        dir(a) * r + v(0.0, top - STEP, 0.0),
                        inward(a),
                    );
                }
            }
        }
    }
    // The desert: a bank from the rim out to the Catch Ring, the ring's dry bed, and the
    // open sand beyond it.
    let (rim, top) = (ring_r(RINGS), ring_y(RINGS - 1));
    let angle = arena::sector(5.0) | basin::PLAIN;
    for i in 0..72 {
        let a = 5.0 * i as f64 + 2.5;
        for (out, deep, drop, rise) in [
            (0.0, CATCH, 0.0, 8.0),
            (CATCH, CATCH_WIDE, CATCH_DEEP, 2.0),
            (CATCH + CATCH_WIDE, 1400.0, 0.0, 8.0),
        ] {
            kit(
                world,
                piece("mud_terrace", [rim + out, rise, deep], angle, 0),
                dir(a) * (rim + out) + v(0.0, top - drop - rise, 0.0),
                inward(a),
            );
        }
    }
    // The town wall on the rim: packed mud, a man and a half high, open only at the Glass
    // Gate and along the Windward Steps, where the sand has to come in.
    for i in 0..130 {
        let a = 141.0 + 2.0 * i as f64;
        if (a - 318.0).abs() < 2.0 {
            continue;
        }
        kit(
            world,
            piece(
                "mud_terrace",
                [rim + 1.2, 4.4, 1.3],
                arena::sector(2.0),
                (i as u32 % 4) * 25,
            ),
            dir(a) * (rim + 1.2) + v(0.0, top, 0.0),
            inward(a),
        );
    }
    // The Glass Road crosses the Catch Ring on a bank.
    kit(
        world,
        piece(
            "mud_terrace",
            [rim + CATCH - 0.5, 8.0, CATCH_WIDE + 1.0],
            arena::sector(3.4) | basin::PLAIN,
            0,
        ),
        dir(318.0) * (rim + CATCH - 0.5) + v(0.0, top - 7.98, 0.0),
        inward(318.0),
    );
    // The Glass Road runs on over the desert.
    for i in 0..15 {
        kit(
            world,
            piece("sand_road", [7.5, 0.35, 60.0], 0, i * 7),
            dir(318.0) * (rim + 2.0 + 30.0 + 60.0 * i as f64) + v(0.0, top, 0.0),
            outward(318.0),
        );
    }
    // The windcatcher walls: three lines outside the eastern rim.
    let out = rim + 12.0;
    let len = 2.0 * out * (1.5f64).to_radians().tan();
    for (from, to) in [(48, 72), (78, 102), (108, 132)] {
        for a in (from..to).step_by(3) {
            let a = a as f64 + 1.5;
            kit(
                world,
                piece("wind_wall", [len + 0.1, 17.0, 1.8], 0, (a as u32 % 5) * 25),
                dir(a) * out + v(0.0, top, 0.0),
                outward(a),
            );
        }
    }
    // Dunes on the open desert, their backs to the east wind. The Glass Road stays clear.
    for i in 0..46 {
        let a = 360.0 * unit(i, 7, 71);
        if (a - 318.0).abs() < 9.0 {
            continue;
        }
        let (l, w) = (70.0 + 150.0 * unit(i, 7, 72), 50.0 + 60.0 * unit(i, 7, 73));
        let d = rim + CATCH + CATCH_WIDE + 30.0 + l.max(w) * 0.5 + 900.0 * unit(i, 7, 74).powi(2);
        let h = 4.0 + l * 0.06 * (0.6 + 0.8 * unit(i, 7, 75));
        kit(
            world,
            piece("dune", [l, h, w], 0, (i as u32 * 13) % 100),
            dir(a) * d + v(0.0, top, 0.0),
            -PI * 0.5 + (unit(i, 7, 76) - 0.5) * 0.5,
        );
    }
}

/// A building of the city: its kind, the bearing and ring it stands on, the middle of its
/// foot, its width, height and depth as it stands, and whether it is in the front row.
#[derive(Debug, Clone)]
pub(crate) struct House {
    pub(crate) name: &'static str,
    pub(crate) at: DVec3,
    pub(crate) bearing: f64,
    pub(crate) ring: i32,
    pub(crate) size: [f64; 3],
    pub(crate) front: bool,
}

/// An open plot in a ring's front row: its middle's bearing, its ring, how wide it is along
/// the lane, and whether it is the square before a great building.
#[derive(Debug, Clone, Copy)]
struct Gap {
    bearing: f64,
    ring: i32,
    wide: f64,
    square: bool,
}

/// The floors and flags of a house of parts (`engine_kit::house`, look "basin") that stands
/// for the common house `name`: mud brick under a flat roof, a shop in some of the broader.
fn parted(name: &'static str) -> impl Fn(u32, u32) -> (u32, u32) {
    move |bays, roll| {
        let floors = match name {
            "tall_house" => 2 + u32::from(roll.is_multiple_of(3)),
            "court_house" => 1,
            _ => 1 + roll % 2,
        };
        let shop = bays > 2 && roll % 5 == 1;
        let flags = engine_kit::house::FLAT | if shop { engine_kit::house::SHOP } else { 0 };
        (floors, flags)
    }
}

/// The kinds of building in a district's front row on ring `k`; none where the ground
/// before the back row stays open.
fn fronts_of(d: District, k: i32) -> &'static [&'static str] {
    match d {
        District::HighTerraces => &["court_house", "adobe_house", "merchant_villa", "guesthouse"],
        District::Whitekiln => &["glass_studio", "adobe_house", "kiln_house", "court_house"],
        District::Assay if k <= 1 => &[],
        District::Assay => &["crushing_shed", "adobe_house", "warehouse"],
        District::Weighmarket => &["adobe_house", "tall_house", "court_house", "glass_studio"],
        District::Cradle => &["adobe_house", "court_house"],
        District::Windward => &[],
    }
}

/// The buildings on the rings, a medina in steps: on every ring a back row against the wall
/// of the ring above and a front row along the edge over the hollow, a lane between them,
/// and a sector's great building in the middle of its back row with a square before it.
/// One plot in four of the front row stays open, every other one in the Cradle Courts, whose
/// open plots are nursery yards. Furnace Row keeps open ground instead of a front row; the
/// Windward Steps keep their sand.
fn town(world: &mut World, sizes: &Sizes) -> (Vec<House>, Vec<Gap>) {
    let (mut houses, mut gaps) = (Vec::new(), Vec::new());
    for k in 0..RINGS {
        let r = ring_r(k);
        // A building as it stands: its scale, its size and the arc it takes `at_r` from the
        // centre, no deeper than `deep`.
        let stand =
            |name: &'static str, salt: i32, deep: f64, at_r: f64| -> Option<(f64, [f64; 3], f64)> {
                let [w, h, d] = sizes.get(name)?;
                let s = (tallest(name) / h).min(deep / d).min(1.2) * (0.8 + 0.2 * unit(salt, k, 3));
                Some((
                    s,
                    [w * s, h * s, d * s],
                    ((w * s + 0.5) / at_r).to_degrees(),
                ))
            };
        for j in 0..STAIRS.len() {
            let clear = (1.4 / r).to_degrees();
            let (from, to) = sector(j);
            let (from, to) = (from + clear, to - clear);
            let here = district((from + to) * 0.5);
            if here == District::Windward {
                continue;
            }
            // The back row.
            let deep = match here {
                District::Assay if k <= 1 => 16.0,
                _ => DEPTH - 0.25 - LANE - LANE_WIDE * 0.5,
            };
            let face = r + DEPTH - 0.25 - deep;
            let great = landmark(j, k)
                .and_then(|name| Some((name, stand(name, j as i32, 13.0, r + DEPTH - 13.25)?)));
            let mut row: Vec<(&'static str, f64, [f64; 3], f64)> = Vec::new();
            let mut used = great.map_or(0.0, |g| g.1.2);
            let mut last = "";
            loop {
                let n = row.len() as i32;
                let own = houses_of(here, k);
                let mut kinds: Vec<&'static str> = own.to_vec();
                kinds.extend_from_slice(COMMON);
                let first = hash(n + j as i32 * 97, k, 1) as usize % own.len();
                let found = (0..kinds.len())
                    .map(|t| kinds[(first + t) % kinds.len()])
                    .filter(|name| *name != last)
                    .find_map(|name| {
                        let (s, size, angle) = stand(name, n + j as i32 * 31, deep, face)?;
                        (used + angle <= to - from).then_some((name, s, size, angle))
                    });
                let Some(next) = found else {
                    break;
                };
                used += next.3;
                last = next.0;
                row.push(next);
            }
            if let Some((name, (s, size, angle))) = great {
                row.insert(row.len() / 2, (name, s, size, angle));
            }
            if row.is_empty() {
                continue;
            }
            // What is left of the arc is shared out between the houses.
            let spare = (to - from - used) / row.len() as f64;
            let mut at_angle = from;
            let mut square: Option<(f64, f64)> = None;
            for (i, (name, s, size, angle)) in row.into_iter().enumerate() {
                let a = at_angle + (angle + spare) * 0.5;
                // A common house is a row of houses of parts, wall to wall, backs to the
                // wall of the ring above.
                let made: Vec<(KitPiece, f64, [f64; 3])> = if COMMON.contains(&name) {
                    let line = r + DEPTH - 0.25 - 5.0;
                    city_fill::row_of_parts(
                        "basin",
                        (angle + spare).to_radians() * line - 0.3,
                        deep.min(8.0),
                        i as i32 + j as i32 * 53 + k * 211,
                        false,
                        &parted(name),
                    )
                    .into_iter()
                    .map(|(piece, along, size)| {
                        let at_a = at_angle
                            + (angle + spare) * 0.5
                            + ((along - (angle + spare).to_radians() * line * 0.5 + 0.15) / line)
                                .to_degrees();
                        (piece, at_a, size)
                    })
                    .collect()
                } else {
                    Vec::new()
                };
                at_angle += angle + spare;
                if !made.is_empty() {
                    for (piece, a, size) in made {
                        let back = r + DEPTH - 0.25 - size[2] * 0.5;
                        let at = dir(a) * back + DVec3::Y * ring_y(k);
                        kit(world, piece, at, inward(a));
                        houses.push(House {
                            name,
                            at,
                            bearing: a,
                            ring: k,
                            size,
                            front: false,
                        });
                    }
                    continue;
                }
                let back = r + DEPTH - 0.25 - size[2] * 0.5;
                let at = dir(a) * back + DVec3::Y * ring_y(k);
                model(world, name, at, inward(a), s);
                if great.is_some_and(|g| g.0 == name) {
                    square = Some((a, angle * 0.5 + (4.0 / r).to_degrees()));
                    engine::core::log::info!(
                        "sifting basin: {name} on ring {k} at {a:.1} degrees, {:.1} m wide",
                        size[0]
                    );
                }
                houses.push(House {
                    name,
                    at,
                    bearing: a,
                    ring: k,
                    size,
                    front: false,
                });
            }
            // The front row, its doors to the lane.
            let kinds = fronts_of(here, k);
            if kinds.is_empty() {
                continue;
            }
            let edge = r + 1.0;
            let metres = |degrees: f64| degrees.to_radians() * edge;
            let mut a0 = from;
            let mut n = 0;
            while metres(to - a0) > 3.0 {
                n += 1;
                let roll = hash(n + j as i32 * 53, k, 61);
                let first = roll as usize % kinds.len();
                let found = (0..kinds.len() + COMMON.len()).find_map(|t| {
                    let name = if t < kinds.len() {
                        kinds[(first + t) % kinds.len()]
                    } else {
                        COMMON[t - kinds.len()]
                    };
                    Some((name, stand(name, n + j as i32 * 17, 9.0, edge)?))
                });
                let Some((name, (s, size, angle))) = found else {
                    break;
                };
                // The square before the sector's great building takes its ground whole.
                if let Some((c, half)) = square
                    && a0 + angle > c - half
                    && a0 < c + half
                {
                    let end = (c + half).min(to);
                    gaps.push(Gap {
                        bearing: (a0 + end) * 0.5,
                        ring: k,
                        wide: metres(end - a0),
                        square: true,
                    });
                    a0 = end;
                    continue;
                }
                let open = if here == District::Cradle { 2 } else { 4 };
                if roll.is_multiple_of(open) || a0 + angle > to {
                    let end = (a0 + (7.0 + 3.0 * unit(n, k, 62)) / edge * 180.0 / PI).min(to);
                    let end = if a0 + angle > to { to } else { end };
                    gaps.push(Gap {
                        bearing: (a0 + end) * 0.5,
                        ring: k,
                        wide: metres(end - a0),
                        square: false,
                    });
                    a0 = end;
                    continue;
                }
                let a = a0 + angle * 0.5;
                // The same in the front row, backs to the terrace's edge.
                let made = if COMMON.contains(&name) {
                    let line = edge + 5.0;
                    city_fill::row_of_parts(
                        "basin",
                        angle.to_radians() * line - 0.3,
                        size[2].clamp(5.0, 7.0),
                        n + j as i32 * 59 + k * 223,
                        true,
                        &parted(name),
                    )
                } else {
                    Vec::new()
                };
                if !made.is_empty() {
                    let line = edge + 5.0;
                    for (piece, along, size) in made {
                        let a = a0 + ((along + 0.15) / line).to_degrees();
                        let at = dir(a) * (edge + size[2] * 0.5) + DVec3::Y * ring_y(k);
                        kit(world, piece, at, outward(a));
                        houses.push(House {
                            name,
                            at,
                            bearing: a,
                            ring: k,
                            size,
                            front: true,
                        });
                    }
                    a0 += angle;
                    continue;
                }
                let at = dir(a) * (edge + size[2] * 0.5) + DVec3::Y * ring_y(k);
                model(world, name, at, outward(a), s);
                houses.push(House {
                    name,
                    at,
                    bearing: a,
                    ring: k,
                    size,
                    front: true,
                });
                a0 += angle;
            }
        }
    }
    (houses, gaps)
}

/// The Windward Steps: sails along every dry step, mineral nests in the sand behind them,
/// basket carts by the ramps, and on the rim above them the Sailhouse, the Sifters' Shrine
/// and two keepers' houses.
fn windward(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    let deep = DEPTH / SIFTS as f64;
    for k in 0..RINGS {
        let (r, top) = (ring_r(k), ring_y(k));
        for j in 0..2usize {
            let (from, to) = sector(j);
            for step in 0..SIFTS {
                let out = deep * step as f64 + 1.7;
                let y = top - STEP + STEP * (step + 1) as f64 / SIFTS as f64;
                let arc = (to - from).to_radians() * (r + out);
                let n = (arc / (11.0 + 3.0 * (step % 2) as f64)).floor().max(1.0) as i32;
                for i in 0..n {
                    let h = hash(i + step * 131, k * 8 + j as i32, 21);
                    let a = from
                        + (to - from) * (i as f64 + 0.3 + 0.4 * unit(i, k + step, 22)) / n as f64;
                    // A sail on every other step, where the wall behind it leaves it room.
                    if step % 2 == 0 && !h.is_multiple_of(5) {
                        let tall = 3.0 + 1.4 * unit(i, k, 23);
                        let (size, flags) = if h.is_multiple_of(4) {
                            ([3.2, tall + 1.6, 1.4], basin::LATEEN)
                        } else {
                            ([4.2 + 1.6 * unit(i, k, 24), tall, 1.5], 0)
                        };
                        kit(
                            world,
                            piece("sail_baffle", size, flags, h % 100),
                            dir(a) * (r + out) + v(0.0, y, 0.0),
                            inward(a) + (unit(i, k, 25) - 0.5) * 0.5,
                        );
                    }
                    // Nests in ones and twos behind the sail.
                    if sizes.has("nest_mound") {
                        for t in 0..(h % 3) as i32 {
                            let da = (unit(i * 7 + t, k, 26) - 0.5) * (5.0 / r).to_degrees();
                            let dr = 0.4 + 1.4 * unit(i * 7 + t, k, 27);
                            model(
                                world,
                                "nest_mound",
                                dir(a + da) * (r + out + dr) + v(0.0, y, 0.0),
                                unit(i + t, k, 28) * PI * 2.0,
                                0.8 + 0.5 * unit(i + t, k, 29),
                            );
                        }
                    }
                }
            }
            // A cart on the first step by each ramp.
            for name in ["basket_cart", "handcart"] {
                if sizes.has(name) {
                    let a = from + (2.5 / r).to_degrees();
                    model(
                        world,
                        name,
                        dir(a) * (r + deep * 0.5) + v(0.0, top - STEP + STEP / SIFTS as f64, 0.0),
                        inward(a) + 1.2,
                        1.0,
                    );
                    break;
                }
            }
        }
    }
    let (rim, rim_y) = (ring_r(RINGS), ring_y(RINGS - 1));
    for (name, a, high) in [
        ("sailhouse", 75.0, 20.0),
        ("sifters_shrine", 105.0, 9.0),
        ("keepers_house", 44.0, 4.4),
        ("keepers_house", 136.0, 4.4),
    ] {
        if let Some([_, h, d]) = sizes.get(name) {
            let s = (high / h).min(1.2);
            model(
                world,
                name,
                dir(a) * (rim + 2.0 + d * s * 0.5) + v(0.0, rim_y, 0.0),
                inward(a),
                s,
            );
        }
    }
}

/// Where the Cistern Ward's Well Court stands, and the middle of the Great Colony Fields.
fn well() -> DVec3 {
    dir(338.0) * 34.0
}

fn fields() -> DVec3 {
    dir(135.0) * 52.0
}

/// The floor: the Cistern Ward round its Well Court (reservoirs, baths, pools, fountains and
/// houses), the Blue Channel running from it, and the Great Colony Fields.
fn floor(world: &mut World, sizes: &Sizes) -> Vec<House> {
    let v = DVec3::new;
    let c = well();
    let mut taken: Vec<(DVec3, f64)> = Vec::new();
    let mut houses = Vec::new();
    let put = |world: &mut World,
               taken: &mut Vec<(DVec3, f64)>,
               name: &'static str,
               at: DVec3,
               yaw: f64,
               high: f64|
     -> Option<[f64; 3]> {
        let [w, h, d] = sizes.get(name)?;
        let s = (high / h).min(1.2);
        let reach = (w.max(d) * s) * 0.62;
        if taken.iter().any(|(p, r)| p.distance(at) < r + reach)
            || at.length() > FLOOR_R - 6.0 - reach
        {
            return None;
        }
        model(world, name, at, yaw, s);
        taken.push((at, reach));
        Some([w * s, h * s, d * s])
    };
    // The Blue Channel takes its ground first: tiled troughs from the Well Court to the fields.
    let (from, to) = (c + dir(150.0) * 16.0, fields() + dir(330.0) * 30.0);
    let run = to - from;
    let n = (run.length() / 6.3).floor().max(1.0) as i32;
    let yaw = (run.x).atan2(run.z);
    for i in 0..n {
        let at = from + run * ((i as f64 + 0.5) / n as f64);
        kit(
            world,
            piece("tiled_pool", [2.2, 0.36, 6.2], 0, i as u32 * 7),
            at,
            yaw,
        );
        taken.push((at, 3.6));
    }
    put(world, &mut taken, "well_court", c, inward(338.0), 11.0);
    put(
        world,
        &mut taken,
        "basin_baths",
        c + dir(75.0) * 34.0,
        inward(75.0) + PI,
        10.0,
    );
    for (i, a) in [15.0, 200.0, 250.0, 300.0, 120.0].into_iter().enumerate() {
        put(
            world,
            &mut taken,
            "domed_cistern",
            c + dir(a) * (30.0 + 4.0 * (i % 2) as f64),
            a.to_radians(),
            7.0,
        );
    }
    // Pools and fountains in the courts between them.
    for (i, a) in [170.0f64, 225.0, 275.0, 330.0, 40.0, 100.0]
        .into_iter()
        .enumerate()
    {
        let at = c + dir(a) * (17.0 + 3.0 * (i % 3) as f64);
        if taken.iter().any(|(p, r)| p.distance(at) < r + 5.5) {
            continue;
        }
        if i % 3 == 2 && put(world, &mut taken, "tiled_fountain", at, a.to_radians(), 3.2).is_some()
        {
            continue;
        }
        kit(
            world,
            piece(
                "tiled_pool",
                [7.0 + (i % 2) as f64 * 2.0, 0.55, 4.6],
                0,
                i as u32 * 13,
            ),
            at,
            inward(a),
        );
        taken.push((at, 5.2));
    }
    // The ward's houses in two rings round the courts, their doors to the middle.
    for (ring, n) in [(48.0, 22), (62.0, 30)] {
        for i in 0..n {
            let a = 360.0 * i as f64 / n as f64 + 5.0 * ring;
            let at = c + dir(a) * (ring + 3.0 * unit(i, n, 31));
            let name = ["adobe_house", "court_house", "tall_house", "adobe_house"]
                [hash(i, n, 32) as usize % 4];
            let yaw = inward(a) + (unit(i, n, 33) - 0.5) * 0.3;
            if let Some(size) = put(world, &mut taken, name, at, yaw, tallest(name)) {
                houses.push(House {
                    name,
                    at,
                    bearing: a,
                    ring: -1,
                    size,
                    front: false,
                });
            }
        }
    }
    // Palms and lanterns in the open ground of the ward.
    for i in 0..40 {
        let a = 360.0 * unit(i, 3, 34);
        let at = c + dir(a) * (10.0 + 46.0 * unit(i, 3, 35));
        if at.length() > FLOOR_R - 8.0 || taken.iter().any(|(p, r)| p.distance(at) < r + 1.6) {
            continue;
        }
        if i % 4 == 0 {
            post(world, sizes, at, a.to_radians());
        } else if sizes.has("date_palm") {
            model(
                world,
                "date_palm",
                at,
                a.to_radians() * 3.0,
                0.85 + 0.4 * unit(i, 3, 36),
            );
        }
        taken.push((at, 1.4));
    }
    // The Great Colony Fields: sails in rows across the wind, nests behind them, carts.
    let f = fields();
    for row in -3..=3 {
        for col in -4..=4 {
            let at = f
                + v(col as f64 * 8.5, 0.0, row as f64 * 9.0)
                + v(unit(row, col, 37) - 0.5, 0.0, unit(row, col, 38) - 0.5) * 2.4;
            if at.distance(f) > 36.0 || taken.iter().any(|(p, r)| p.distance(at) < r + 3.0) {
                continue;
            }
            let h = hash(row, col, 39);
            if !h.is_multiple_of(4) {
                kit(
                    world,
                    piece(
                        "sail_baffle",
                        [4.4, 3.0 + 1.2 * unit(row, col, 40), 1.4],
                        if h.is_multiple_of(7) {
                            basin::LATEEN
                        } else {
                            0
                        },
                        h % 100,
                    ),
                    at,
                    PI * 0.5 + (unit(row, col, 41) - 0.5) * 0.4,
                );
            }
            for t in 0..(h % 3) as i32 {
                if sizes.has("nest_mound") {
                    model(
                        world,
                        "nest_mound",
                        at + v(
                            2.0 + 2.0 * unit(row + t, col, 42),
                            0.0,
                            (unit(row, col + t, 43) - 0.5) * 5.0,
                        ),
                        unit(row, col + t, 44) * PI * 2.0,
                        0.8 + 0.5 * unit(row + t, col, 45),
                    );
                }
            }
            if h.is_multiple_of(11) {
                for name in ["basket_cart", "handcart"] {
                    if sizes.has(name) {
                        model(
                            world,
                            name,
                            at + v(-3.0, 0.0, 2.0),
                            unit(row, col, 46) * 6.0,
                            1.0,
                        );
                        break;
                    }
                }
            }
        }
    }
    houses
}

/// The life of the streets: lanterns at the head of every stair, shade cloths over the
/// lanes, goods by the walls, the yards of the Cradle Courts, and what stands in the open
/// plots of the front rows: pools and trees on the High Terraces, stalls in the Weighmarket
/// and Whitekiln, stores in the Assay Yards, a fountain in the square before a great
/// building.
fn dress(world: &mut World, sizes: &Sizes, houses: &[House], gaps: &[Gap]) {
    let v = DVec3::new;
    // The Glass Gate at the top of the road's ramp.
    if let Some([w, _, _]) = sizes.get("glass_gate") {
        let s = 16.0 / w;
        model(
            world,
            "glass_gate",
            dir(318.0) * (ring_r(RINGS) + 2.0) + v(0.0, ring_y(RINGS - 1), 0.0),
            outward(318.0),
            s,
        );
    }
    for k in 0..RINGS {
        let (r, top) = (ring_r(k), ring_y(k));
        for &(a, wide) in &STAIRS {
            let side = (wide * 0.5).to_radians() * r + 0.7;
            let a = a + (side / r).to_degrees() * if (k + a as i32) % 2 == 0 { 1.0 } else { -1.0 };
            post(
                world,
                sizes,
                dir(a) * (r + 0.9) + v(0.0, top, 0.0),
                inward(a),
            );
        }
    }
    let goods = [
        "cask",
        "crate_empty",
        "rice_sack",
        "basket",
        "rain_jar",
        "rice_sack_open",
    ];
    let stalls = [
        "market_stall_ochre",
        "market_stall_blue",
        "market_stall",
        "market_stall_green",
    ];
    // One of the goods at `at`, if this machine has it.
    let good = |world: &mut World, salt: i32, t: i32, at: DVec3| {
        let name = goods[hash(salt, t, 54) as usize % goods.len()];
        if sizes.has(name) {
            model(world, name, at, unit(salt, t, 56) * 6.0, 1.0);
        }
    };
    let tree = |world: &mut World, name: &str, salt: i32, at: DVec3| {
        if sizes.has(name) {
            model(
                world,
                name,
                at,
                unit(salt, 5, 57) * 6.0,
                0.8 + 0.35 * unit(salt, 5, 58),
            );
        }
    };
    for (n, h) in houses.iter().enumerate() {
        if h.ring < 0 {
            continue;
        }
        let n = n as i32;
        let here = district(h.bearing);
        let (r, top) = (ring_r(h.ring), ring_y(h.ring));
        let roll = hash(n, h.ring, 51);
        if h.front {
            // Goods by the door of a front house, now and then.
            if roll % 5 == 2 {
                let face = h.at.length() + h.size[2] * 0.5;
                good(
                    world,
                    n,
                    0,
                    dir(h.bearing) * (face + 0.5) + v(0.0, top, 0.0),
                );
            }
            continue;
        }
        let front = h.at.length() - h.size[2] * 0.5;
        let wide = (h.size[0] / front).to_degrees();
        let great = matches!(
            h.name,
            "furnace_stack"
                | "great_scales"
                | "exchange_hall"
                | "measures_house"
                | "long_furnace"
                | "brood_registry"
        );
        // Shade over the lane before the door.
        let shaded = matches!(
            here,
            District::Weighmarket | District::Whitekiln | District::HighTerraces
        );
        if shaded && roll.is_multiple_of(3) && !great && front - r > LANE {
            kit(
                world,
                piece(
                    "shade_cloth",
                    [
                        (h.size[0] * 0.7).clamp(3.0, 6.0),
                        3.1 + 0.4 * unit(n, 1, 52),
                        LANE_WIDE - 0.3,
                    ],
                    if roll.is_multiple_of(2) {
                        basin::STRIPED
                    } else {
                        0
                    },
                    roll % 100,
                ),
                dir(h.bearing) * (front - LANE_WIDE * 0.5) + v(0.0, top, 0.0),
                inward(h.bearing),
            );
        }
        // Goods against the wall of a warehouse, a shed or a caravan court.
        if matches!(
            h.name,
            "warehouse" | "crushing_shed" | "caravan_court" | "kiln_house"
        ) || roll % 6 == 2
        {
            for t in 0..(1 + roll % 3) as i32 {
                let da = wide * (unit(n, t, 55) - 0.5) * 0.8;
                good(
                    world,
                    n,
                    t,
                    dir(h.bearing + da) * (front - 0.5 - 0.45 * t as f64) + v(0.0, top, 0.0),
                );
            }
        }
        // A lantern by every tenth door.
        if roll % 10 == 9 {
            post(
                world,
                sizes,
                dir(h.bearing - wide * 0.5) * (front - 0.45) + v(0.0, top, 0.0),
                inward(h.bearing),
            );
        }
    }
    for (n, g) in gaps.iter().enumerate() {
        let n = n as i32;
        let here = district(g.bearing);
        let (r, top) = (ring_r(g.ring), ring_y(g.ring));
        let roll = hash(n, g.ring, 66);
        // `out` metres from the ring's edge, `along` of the way from the plot's middle to its end.
        let spot = |out: f64, along: f64| {
            let half = (g.wide * 0.5 / (r + out)).to_degrees();
            dir(g.bearing + half * along) * (r + out) + v(0.0, top, 0.0)
        };
        if g.square {
            let fountain = sizes.has("tiled_fountain")
                && model(
                    world,
                    "tiled_fountain",
                    spot(5.6, 0.0),
                    inward(g.bearing),
                    1.0,
                )
                .is_some();
            if !fountain {
                kit(
                    world,
                    piece("tiled_pool", [6.0, 0.55, 4.0], 0, roll % 100),
                    spot(5.6, 0.0),
                    inward(g.bearing),
                );
            }
            for side in [-1.0, 1.0] {
                tree(world, "date_palm", n + side as i32, spot(2.4, 0.8 * side));
                post(world, sizes, spot(9.6, 0.55 * side), inward(g.bearing));
            }
            if here == District::Weighmarket {
                for side in [-1.0, 1.0] {
                    let name = stalls[hash(n, side as i32, 53) as usize % stalls.len()];
                    if sizes.has(name) {
                        let (at, yaw) = (spot(4.0, 0.5 * side), outward(g.bearing));
                        model(world, name, at, yaw, 1.0);
                        city_fill::wares(world, Style::Timber, at, yaw, hash(n, side as i32, 54));
                    }
                }
            }
            continue;
        }
        match here {
            District::HighTerraces => {
                kit(
                    world,
                    piece(
                        "tiled_pool",
                        [(g.wide - 2.6).clamp(2.4, 6.4), 0.5, 3.0],
                        0,
                        roll % 100,
                    ),
                    spot(3.6, 0.0),
                    inward(g.bearing),
                );
                let name = if roll.is_multiple_of(2) {
                    "cypress_planter"
                } else {
                    "date_palm"
                };
                tree(world, name, n, spot(1.8, -0.82));
                tree(world, name, n + 1, spot(1.8, 0.82));
                if g.wide > 6.0 {
                    kit(
                        world,
                        piece(
                            "shade_cloth",
                            [3.6, 2.7, 2.8],
                            if roll.is_multiple_of(3) {
                                basin::STRIPED
                            } else {
                                0
                            },
                            roll % 100,
                        ),
                        spot(7.9, 0.0),
                        inward(g.bearing),
                    );
                }
            }
            District::Weighmarket | District::Whitekiln => {
                let many = if here == District::Weighmarket && g.wide > 8.4 {
                    2
                } else {
                    1
                };
                for t in 0..many {
                    let name = stalls[hash(n, t, 53) as usize % stalls.len()];
                    let along = if many == 2 {
                        -0.45 + 0.9 * t as f64
                    } else {
                        0.0
                    };
                    if sizes.has(name) {
                        let (at, yaw) = (spot(6.6, along), outward(g.bearing));
                        model(world, name, at, yaw, 1.0);
                        city_fill::wares(world, Style::Timber, at, yaw, hash(n, t, 54));
                    }
                }
                for t in 0..(1 + roll % 3) as i32 {
                    good(
                        world,
                        n + 900,
                        t,
                        spot(2.0 + 1.5 * unit(n, t, 67), (unit(n, t, 68) - 0.5) * 1.5),
                    );
                }
                if roll % 2 == 1 {
                    tree(world, "date_palm", n, spot(2.2, 0.8));
                }
            }
            District::Assay => {
                for t in 0..(3 + roll % 3) as i32 {
                    good(
                        world,
                        n + 900,
                        t,
                        spot(2.0 + 6.0 * unit(n, t, 67), (unit(n, t, 68) - 0.5) * 1.6),
                    );
                }
            }
            // A nursery yard: a sail, nests in the sand and a palm.
            District::Cradle => {
                kit(
                    world,
                    piece(
                        "sail_baffle",
                        [4.0, 3.0 + 0.8 * unit(n, 2, 59), 1.4],
                        if roll.is_multiple_of(5) {
                            basin::LATEEN
                        } else {
                            0
                        },
                        roll % 100,
                    ),
                    spot(2.8, 0.0),
                    inward(g.bearing) + (unit(n, 3, 59) - 0.5) * 0.4,
                );
                if sizes.has("nest_mound") {
                    for t in 0..(3 + roll % 4) as i32 {
                        model(
                            world,
                            "nest_mound",
                            spot(4.0 + 4.6 * unit(n, t, 63), (unit(n, t, 60) - 0.5) * 1.7),
                            unit(n, t, 64) * 6.0,
                            0.8 + 0.5 * unit(n, t, 65),
                        );
                    }
                }
                if !roll.is_multiple_of(3) {
                    tree(world, "date_palm", n, spot(1.9, 0.85));
                }
            }
            District::Windward => {}
        }
    }
}

/// The whole city.
/// What the households and shops leave in the lanes before their doors, the yard walls
/// between neighbours and the washing over the lanes. `BASIN_BARE` leaves them as they were.
fn street_life(world: &mut World, houses: &[House]) -> usize {
    if std::env::var("BASIN_BARE").is_ok() {
        return 0;
    }
    let plots: Vec<Plot> = houses
        .iter()
        .map(|h| Plot {
            at: h.at,
            yaw: if h.front {
                outward(h.bearing)
            } else {
                inward(h.bearing)
            },
            size: h.size,
        })
        .collect();
    // Nothing on the stairs down the hollow or on the Glass Road's ramp.
    let clear = |p: DVec3| {
        let r = p.x.hypot(p.z);
        let bearing = (-p.x).atan2(p.z).to_degrees().rem_euclid(360.0);
        r > FLOOR_R - 2.0
            && STAIRS
                .iter()
                .any(|&(a, wide)| (bearing - a).abs() < wide * 0.5 + (1.5 / r).to_degrees())
    };
    let street = Street {
        style: Style::Stone,
        shops: 4,
        lines: 2,
        lane: LANE_WIDE + 2.5,
        clear: &clear,
    };
    let living = Living {
        walls: 55,
        galleries: 60,
        roofs: 60,
        steps: 55,
        cover: Cover::Thatch,
        neat: false,
        clear: &clear,
    };
    let placed = city_fill::fronts(world, &plots, &street)
        + city_fill::gaps(world, &plots, &street)
        + city_fill::lines(world, &plots, &street);
    let lived = city_fill::lived_in(world, &plots, &living);
    engine::core::log::info!("sifting basin: {lived}");
    placed
}

fn build(world: &mut World) {
    let sizes = Sizes::load_sets(world, &[SETS[0], SETS[1], "fetched/city/vantress"]);
    // Desert to the horizon, not the grass the air's far ground is by itself.
    if let Some(mut air) = world.get_resource_mut::<Atmosphere>() {
        air.ground_color = [0.40, 0.28, 0.16];
    }
    hollow(world);
    let (mut houses, gaps) = town(world, &sizes);
    windward(world, &sizes);
    houses.extend(floor(world, &sizes));
    dress(world, &sizes, &houses, &gaps);
    let life = street_life(world, &houses);
    engine::core::log::info!(
        "sifting basin: {} different houses of parts",
        city_fill::designs("basin")
    );
    engine::core::log::info!(
        "sifting basin: {} buildings, {} open plots, {} things in the lanes",
        houses.len(),
        gaps.len(),
        life
    );
    // `BASIN_PEOPLE` (homes in a hundred lived in): its townsfolk.
    crate::city_people::basin::people(world, &houses);
}

/// `--script sifting_basin`: the city by day (views 700 on) and at dusk (720 on).
/// `BASIN_ONLY` picks views by number, `BASIN_WAIT` the frames each settles, `BASIN_PARTS`
/// another folder of models, `BASIN_DAY` and `BASIN_DUSK` the hours times a hundred.
pub fn city(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: i32| -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let wait = env("BASIN_WAIT", 30) as u32;
    let day = env("BASIN_DAY", 1450) as f32 / 100.0;
    let dusk = env("BASIN_DUSK", 1860) as f32 / 100.0;
    let day_ev = env("BASIN_EV", 0) as f32 / 10.0;
    let dusk_ev = env("BASIN_DUSK_EV", -5) as f32 / 10.0;
    let haze = env("BASIN_HAZE", 30) as f32 * 1e-6;
    let only = std::env::var("BASIN_ONLY").unwrap_or_default();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "sifting-basin".into();
            editor.grid = false;
            editor.icons = false;
            world.resource_mut::<FogSettings>().density = haze;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.1;
            }
            if let Some(mut settings) = world.get_resource_mut::<RenderSettings>() {
                settings.ground_from_view = true;
            }
            build(world);
        })),
        Step::Wait(3),
    ];
    // With people, the world plays for `BASIN_SETTLE` seconds (240) before the pictures, so
    // they are about their day.
    if crate::city_people::share("BASIN_PEOPLE") > 0 {
        let away = dir(0.0) * 900.0 + v(0.0, 3.0, 0.0);
        let settle_s = env("BASIN_SETTLE", 240) as u32;
        crate::city_people::settle(&mut steps, "basin", day, settle_s, away);
    }
    let (rim, rim_y) = (ring_r(RINGS), ring_y(RINGS - 1));
    let (c, f) = (well(), fields());
    // On ring `k` at bearing `a`: `out` metres back from its edge, `up` above its paving.
    let on = |k: i32, a: f64, out: f64, up: f64| {
        dir(a) * (ring_r(k) + out) + v(0.0, ring_y(k) + up, 0.0)
    };
    // The views: lens, eye, where it looks, frames to settle, and the name.
    let views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        (
            30.0,
            dir(215.0) * 640.0 + v(0.0, 480.0, 0.0),
            v(0.0, 14.0, 0.0),
            wait * 3,
            "the_sifting_basin_from_the_south_west",
        ),
        // As the city's picture has it: from the head of the Glass Road's ramp, the Exchange
        // on its steps to one side, over the roofs to the floor and the Windward Steps.
        (
            58.0,
            on(5, 319.6, 0.6, 3.2),
            dir(60.0) * 30.0 + v(0.0, 16.0, 0.0),
            wait,
            "the_basin_from_the_exchange_steps",
        ),
        (
            60.0,
            on(1, 128.0, 13.2, 2.4),
            on(3, 38.0, 0.0, -12.0),
            wait,
            "the_windward_steps",
        ),
        (
            55.0,
            c + dir(185.0) * 30.0 + v(0.0, 2.4, 0.0),
            c + v(0.0, 5.0, 0.0),
            wait,
            "the_cistern_ward_and_the_well_court",
        ),
        (
            55.0,
            on(1, 253.0, 4.0, 1.8),
            on(1, 277.0, 12.0, 6.0),
            wait,
            "furnace_row_in_the_assay_yards",
        ),
        (
            55.0,
            on(3, 247.0, LANE, 1.7),
            on(3, 229.0, LANE, 2.8),
            wait,
            "a_lane_of_whitekiln",
        ),
        (
            55.0,
            on(4, 331.7, -3.0, 3.2),
            on(4, 332.9, 14.0, 5.0),
            wait,
            "the_exchange_steps",
        ),
        (
            30.0,
            dir(180.0) * 0.5 + v(0.0, 1150.0, 0.0),
            v(0.0, 0.0, 0.0),
            wait * 3,
            "the_sifting_basin_from_above",
        ),
        (
            55.0,
            dir(119.0) * (rim - 3.0) + v(0.0, rim_y + 3.2, 0.0),
            dir(84.0) * (rim + 10.0) + v(0.0, rim_y + 9.0, 0.0),
            wait,
            "the_windcatcher_walls",
        ),
        (
            55.0,
            on(4, 351.0, LANE, 1.7),
            on(4, 10.0, LANE, 2.8),
            wait,
            "a_lane_of_the_high_terraces",
        ),
        (
            55.0,
            f + dir(205.0) * 34.0 + v(0.0, 1.9, 0.0),
            f + dir(40.0) * 30.0 + v(0.0, 6.0, 0.0),
            wait,
            "the_great_colony_fields",
        ),
        (
            50.0,
            dir(317.3) * (rim + 56.0) + v(0.0, rim_y + 1.9, 0.0),
            dir(318.0) * rim + v(0.0, rim_y + 5.5, 0.0),
            wait,
            "the_glass_gate_from_the_glass_road",
        ),
    ];
    for (pass, hour, compensation) in [(0u32, day, day_ev), (1, dusk, dusk_ev)] {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = 700 + pass * 20 + k as u32;
            if !only.is_empty() && !only.split(',').any(|n| n.trim().parse() == Ok(number)) {
                continue;
            }
            let far = from.y > 200.0 || from.length() > 450.0;
            let reach = from.distance(to) as f32;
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
                            (reach * 0.3).min(from.y as f32 * 0.5).max(0.3)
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
