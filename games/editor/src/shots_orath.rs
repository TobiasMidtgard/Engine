//! `--script orath`: Orath, the City of the Four Revelations, laid out after its district plan
//! (`wiki/src/images/cities/plans/orath.svg`) and its pictures
//! (`wiki/src/images/cities/orath*.jpg`).
//!
//! The city is a wheel on a hill. At the hub stands the Hollow Crown: seven arcaded terraces
//! round an open court, a gate two terraces tall on each avenue, forty ribs on the top
//! terrace, and in the court four bridges that meet over the First Spring in its pit of
//! black rock. Round the Crown's foot lies the Shared
//! Ring, and below it the town steps down the hill in three streets to the Outer Round and
//! the Pilgrim Wall. Four processional avenues climb to the Crown as flights of steps, one
//! through each faith's precinct; between them, down the middle of each wedge of the Fifth
//! Quarter, runs one of the Four Waters. The kit builds the ground, the Crown and the wall;
//! what stands on it is generated models from `assets/fetched/city/orath/parts` (`sizes.txt`
//! there lists each one's width, height and depth). A model this machine lacks is left out.
//! Distances are about a third of the Codex's; buildings are full size.

use std::f64::consts::PI;
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::house;
use engine_kit::pieces::{arena, crown};
use engine_kit::{Cover, KitPiece, Style};

use crate::city_fill::{self, Living, Plot, Street};
use crate::shots::{ShotScript, Step};
use crate::shots_arena_city::{Sizes, dir, hash, inward, lamp, model_in, outward, unit};
use crate::shots_kit::{hold_hour, kit, viewport_only};

/// Where the generated models are, under the assets folder: Orath's own, then Arena City's
/// (its cypress) and the Sifting Basin's (its fountain and cart).
const SETS: &[&str] = &[
    "fetched/city/orath",
    "fetched/city/arena",
    "fetched/city/basin",
];
/// The height of the Shared Ring, on which the Crown stands, over the basin.
pub(crate) const CROWN_Y: f64 = 17.6;
/// The Crown: its foot's distance from the centre, its terraces, each one's rise and depth.
pub(crate) const CROWN_R: f64 = 63.0;
const TIERS: i32 = 7;
const TIER_RISE: f64 = 5.5;
const TIER_DEEP: f64 = 3.5;
/// The court inside the Crown: its wall, the walk round the pit and that walk's height over
/// the Shared Ring.
const COURT_R: f64 = 30.0;
const WALK_R: f64 = 24.0;
const WALK_UP: f64 = 12.0;
/// The streets of the hill: each one's outer edge and the height of its paving. The first is
/// the Shared Ring.
pub(crate) const STREETS: [(f64, f64); 4] =
    [(112.0, CROWN_Y), (138.0, 13.6), (164.0, 9.6), (190.0, 5.6)];
/// The Outer Round's paving and the Pilgrim Wall at its edge.
pub(crate) const ROUND_Y: f64 = 1.6;
pub(crate) const WALL_R: f64 = 250.0;
/// Half the width of an avenue and of a water, in degrees.
pub(crate) const AVENUE: f64 = 2.5;
pub(crate) const WATER: f64 = 0.6;
/// The bearings of the Pilgrim Wall's nine gates.
const GATES: [f64; 9] = [0.0, 45.0, 90.0, 120.0, 165.0, 180.0, 195.0, 270.0, 315.0];

/// One of the city's models at `at`, turned `yaw` and scaled, if this machine has it.
/// `ORATH_PARTS` names another folder beside `parts` to look in first.
fn model(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f64) -> Option<Entity> {
    model_in(world, SETS, "ORATH_PARTS", name, at, yaw, scale)
}

fn piece(key: &str, size: [f64; 3], flags: u32, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, Style::Castle);
    p.size = [size[0] as f32, size[1] as f32, size[2] as f32];
    p.flags = flags;
    p.seed = seed;
    p
}

/// How far `degrees` is from the nearest avenue (the four axes) and the nearest water (the
/// four diagonals), in degrees.
fn off_avenue(degrees: f64) -> f64 {
    let a = degrees.rem_euclid(90.0);
    a.min(90.0 - a)
}

fn off_water(degrees: f64) -> f64 {
    (degrees.rem_euclid(90.0) - 45.0).abs()
}

/// An outward sector of a ring at bearing `at`, `wide` degrees across, its outer edge `r`
/// from the centre and its top at `top`.
#[allow(clippy::too_many_arguments)]
fn sector(
    world: &mut World,
    key: &str,
    at: f64,
    wide: f64,
    r: f64,
    top: f64,
    rise: f64,
    deep: f64,
    flags: u32,
) {
    kit(
        world,
        piece(
            key,
            [r, rise, deep],
            arena::sector(wide as f32) | flags,
            (at * 10.0) as u32 + r as u32 * 7,
        ),
        dir(at) * r + DVec3::Y * (top - rise),
        outward(at),
    );
}

/// A whole ring of outward sectors, each `wide` degrees: stairs where an avenue crosses it
/// and a channel where a water does, when `town` says so.
#[allow(clippy::too_many_arguments)]
fn ring(world: &mut World, r: f64, top: f64, rise: f64, deep: f64, flags: u32, town: bool) {
    let wide = 5.0;
    for i in 0..72 {
        let at = wide * i as f64;
        if town && i % 18 == 0 {
            sector(
                world,
                "crown_stair",
                at,
                wide,
                r,
                top,
                rise,
                deep,
                crown::HILL,
            );
        } else if town && i % 18 == 9 {
            let side = (wide * 0.5 - WATER) * 0.5 + WATER;
            for s in [-1.0, 1.0] {
                sector(
                    world,
                    "crown_tier",
                    at + s * side,
                    wide * 0.5 - WATER,
                    r,
                    top,
                    rise,
                    deep,
                    flags,
                );
            }
            sector(
                world,
                "crown_tier",
                at,
                WATER * 2.0,
                r,
                top,
                rise,
                deep,
                crown::WATER,
            );
        } else {
            sector(world, "crown_tier", at, wide, r, top, rise, deep, flags);
        }
    }
}

/// The ground: the basin, the Outer Round, the Pilgrim Wall and the streets of the hill.
fn hill(world: &mut World, sizes: &Sizes) {
    // The dry basin, out to the hills.
    ring(world, 3600.0, 0.04, 0.5, 3360.0, crown::EARTH, false);
    // Dry hills round the basin.
    for i in 0..34 {
        let at = 360.0 * (i as f64 + unit(i, 1, 41)) / 34.0;
        let r = 620.0 + 520.0 * unit(i, 2, 41);
        kit(
            world,
            piece(
                "dune",
                [
                    260.0 + 260.0 * unit(i, 3, 41),
                    26.0 + 50.0 * unit(i, 4, 41),
                    190.0 + 160.0 * unit(i, 5, 41),
                ],
                0,
                i as u32,
            ),
            dir(at) * r,
            unit(i, 6, 41) * PI * 2.0,
        );
    }
    // The Outer Round, a step above it.
    ring(
        world,
        WALL_R,
        ROUND_Y,
        ROUND_Y,
        62.0,
        crown::HILL | crown::NO_EDGE,
        true,
    );
    for (k, &(r, top)) in STREETS.iter().enumerate().rev() {
        let below = if k + 1 < STREETS.len() {
            STREETS[k + 1].1
        } else {
            ROUND_Y
        };
        let inner = if k == 0 { CROWN_R } else { STREETS[k - 1].0 };
        ring(
            world,
            r,
            top,
            top - below,
            r - inner + 1.0,
            crown::HILL,
            true,
        );
    }
    // The Pilgrim Wall: twelve feet of it, more a customs line than a defence, with a gate
    // house in each of its nine gaps and a tower between them.
    let wide = 2.5;
    for i in 0..144 {
        let at = wide * i as f64;
        if GATES.iter().any(|g| (g - at).abs() < 0.1) {
            if let Some([w, _, _]) = sizes.get("pilgrim_gate") {
                let chord = 2.0 * WALL_R * (wide * 0.5).to_radians().tan();
                model(
                    world,
                    "pilgrim_gate",
                    dir(at) * (WALL_R - 0.7) + DVec3::Y * ROUND_Y,
                    outward(at),
                    (chord + 0.6) / w,
                );
            }
            // The customs house, outside the wall beside the gate.
            model(
                world,
                "customs_house",
                dir(at + 2.7) * (WALL_R + 9.0) + DVec3::Y * 0.05,
                outward(at) - PI * 0.5,
                1.0,
            );
            continue;
        }
        sector(
            world,
            "crown_tier",
            at,
            wide,
            WALL_R + 0.05,
            ROUND_Y + 3.6,
            3.7,
            1.4,
            crown::HILL,
        );
        if i % 12 == 6 {
            model(
                world,
                "wall_tower",
                dir(at) * (WALL_R + 1.0) + DVec3::Y * 0.05,
                outward(at),
                1.0,
            );
        }
    }
}

/// The Hollow Crown.
fn the_crown(world: &mut World, sizes: &Sizes) {
    let wide = 9.0;
    for k in 0..TIERS {
        let r = CROWN_R - TIER_DEEP * k as f64;
        let top = CROWN_Y + TIER_RISE * (k + 1) as f64;
        let last = k == TIERS - 1;
        for i in 0..40 {
            let at = wide * i as f64;
            if i % 10 == 0 && k < 2 {
                // A gate on each avenue: one great arch two terraces tall.
                if k == 0 {
                    sector(
                        world,
                        "crown_tier",
                        at,
                        wide,
                        r,
                        top + TIER_RISE,
                        TIER_RISE * 2.0,
                        TIER_DEEP * 2.0 + 0.6,
                        crown::PORTAL,
                    );
                }
            } else {
                let deep = if last {
                    r - COURT_R - 3.0
                } else {
                    TIER_DEEP + 0.6
                };
                let flags = if last { crown::NO_EDGE } else { 0 };
                sector(
                    world,
                    "crown_tier",
                    at,
                    wide,
                    r,
                    top,
                    TIER_RISE,
                    deep,
                    flags,
                );
            }
        }
    }
    // The court: four storeys of arcades hung with banners over the walk, and under the walk
    // the black foundation.
    let walk = CROWN_Y + WALK_UP;
    let storey = (TIER_RISE * TIERS as f64 - WALK_UP) / 4.0;
    for i in 0..40 {
        let at = wide * i as f64;
        for m in 0..4 {
            let flags = crown::INNER
                | if m % 2 == 0 { crown::BANNERS } else { 0 }
                | if m < 3 { crown::NO_EDGE } else { 0 };
            kit(
                world,
                piece(
                    "crown_tier",
                    [COURT_R, storey, 3.0],
                    arena::sector(wide as f32) | flags,
                    (i * 4 + m) as u32,
                ),
                dir(at) * COURT_R + DVec3::Y * (walk + storey * m as f64),
                inward(at),
            );
        }
        let mouth = i % 10 == 0;
        kit(
            world,
            piece(
                "crown_tier",
                [WALK_R, WALK_UP + 2.0, COURT_R - WALK_R + 0.1],
                arena::sector(wide as f32)
                    | crown::INNER
                    | crown::DARK
                    | if mouth { crown::NO_EDGE } else { 0 },
                200 + i as u32,
            ),
            dir(at) * WALK_R + DVec3::Y * (CROWN_Y - 2.0),
            inward(at),
        );
    }
    kit(
        world,
        piece("spring_pit", [WALK_R * 2.0, 12.0, 17.0], 0, 3),
        DVec3::Y * (CROWN_Y - 2.0),
        0.0,
    );
    // The four bridges and the ring they meet at.
    let hub = 7.2;
    kit(
        world,
        piece("crown_hub", [hub * 2.0, 0.8, 7.0], 0, 1),
        DVec3::Y * walk,
        0.0,
    );
    for (i, at) in [0.0, 90.0, 180.0, 270.0].into_iter().enumerate() {
        let span = WALK_R - hub + 0.4;
        kit(
            world,
            piece("stone_bridge", [span, 0.9, 3.4], 0, i as u32),
            dir(at) * (hub + span * 0.5 - 0.2) + DVec3::Y * walk,
            outward(at) + PI * 0.5,
        );
    }
    // The forty ribs, on the top terrace.
    let top = CROWN_Y + TIER_RISE * TIERS as f64;
    for i in 0..40 {
        let at = wide * (i as f64 + 0.5);
        kit(
            world,
            piece("crown_rib", [1.5, 21.0, 6.5], 0, i as u32),
            dir(at) * 37.0 + DVec3::Y * top,
            outward(at),
        );
    }
    // The gates at the foot of the stairs: the Sunrise Arch in the east and the Burnt Gate
    // in the west.
    for (name, at, tall) in [("sunrise_arch", 90.0, 18.0), ("burnt_gate", 270.0, 12.0)] {
        if let Some([_, h, _]) = sizes.get(name) {
            model(
                world,
                name,
                dir(at) * (CROWN_R + 12.0) + DVec3::Y * CROWN_Y,
                outward(at),
                tall / h,
            );
        }
    }
    // The spring's light in the pit, and the lamps of the court.
    lamp(world, DVec3::Y * (CROWN_Y - 8.0), 60_000.0, 34.0);
    for i in 0..8 {
        let at = 45.0 * i as f64 + 22.5;
        lamp(
            world,
            dir(at) * (WALK_R + 3.0) + DVec3::Y * (walk + 3.2),
            5200.0,
            22.0,
        );
    }
}

/// A building standing in the town.
pub(crate) struct House {
    pub name: &'static str,
    pub at: DVec3,
    /// The bearing of its plot and the way it faces.
    pub bearing: f64,
    pub front: f64,
    pub size: [f64; 3],
}

/// Which precinct a bearing lies in: 0 the Dawn Steps (east), 1 the Underchoir (north), 2
/// the Returning Yards (south), 3 the Ash Gardens (west), or 4 the Fifth Quarter between.
fn precinct(degrees: f64) -> usize {
    let a = degrees.rem_euclid(360.0);
    if off_avenue(a) > 20.0 {
        4
    } else if (a - 90.0).abs() <= 20.0 {
        0
    } else if (a - 180.0).abs() <= 20.0 {
        2
    } else if (a - 270.0).abs() <= 20.0 {
        3
    } else {
        1
    }
}

/// Whether Orath's common houses are merged out of parts (`engine_kit::house`, look "orath").
/// `ORATH_HOUSES=models` builds them of whole models, as they were; so does a machine that
/// has not got the parts.
fn parted() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *THERE.get_or_init(|| {
        std::env::var("ORATH_HOUSES").as_deref() != Ok("models")
            && std::path::Path::new("assets/fetched/city/house/orath.glb").is_file()
    })
}

/// The house of parts that stands where the common house `name` stood on a plot `wide` across
/// and `deepest` deep at most; `None` for a landmark, which keeps its model.
///
/// Every house that differs in anything is a mesh of its own, and a city has room for about
/// a hundred of those: so there are few sizes, and of each a shop, one with a balcony, a
/// hipped one and a plain one at most.
fn parted_house(name: &str, wide: f64, deepest: f64, n: i32) -> Option<KitPiece> {
    if !parted() || deepest < 5.0 {
        return None;
    }
    let floors: u32 = match name {
        "tall_house_o" => 3 + u32::from(hash(n, 0, 94).is_multiple_of(4)),
        "stone_house" | "stair_house" => 2 + u32::from(hash(n, 0, 94).is_multiple_of(5)),
        "shop_house_o" => 2,
        "court_house_o" => 1 + hash(n, 0, 93) % 2,
        _ => return None,
    };
    let bays = ((wide / 2.0).round() as u32).clamp(2, 5);
    let depth: u32 = if deepest >= 8.0 && (bays + floors).is_multiple_of(2) {
        8
    } else if deepest >= 7.0 && bays > 3 {
        7
    } else if deepest >= 6.0 {
        6
    } else {
        5
    };
    let roll = hash(n, bays as i32, 91) % 100;
    let (kind, flags) = if name == "shop_house_o" && bays > 2 {
        (0, house::SHOP)
    } else if floors > 1 && roll < 30 {
        (1, house::BALCONY)
    } else if bays > 2 && roll > 84 {
        (3, house::HIPPED)
    } else if floors < 3 && (60..72).contains(&roll) {
        (4, house::FLAT)
    } else {
        (2, 0)
    };
    // (Of the commonest sizes there are three of each, of the rest two; the tall ones and
    // the shallow ones are one of a kind.)
    let twin = if floors > 3 || depth == 5 {
        0
    } else if floors == 2 && bays < 5 {
        hash(n, 0, 92) % 3
    } else {
        hash(n, 0, 92) % 2
    };
    let seed = 1 + kind + bays * 5 + floors * 23 + depth * 7 + twin * 61;
    DESIGNS
        .lock()
        .unwrap()
        .insert([bays, floors, depth, seed, flags]);
    Some(
        KitPiece::new("house", Style::Stone)
            .look("orath")
            .sized([bays as f32 * 2.0, floors as f32 * 3.0, depth as f32])
            .seed(seed)
            .flags(flags),
    )
}

/// The different houses of parts asked for so far: bays, floors, depth, seed and flags.
static DESIGNS: std::sync::Mutex<std::collections::BTreeSet<[u32; 5]>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// A row of buildings along the circle `r` from `from` to `to` degrees, standing on `y` and
/// facing the centre or away from it; `pick` names the building of each plot.
#[allow(clippy::too_many_arguments)]
fn row(
    world: &mut World,
    sizes: &Sizes,
    houses: &mut Vec<House>,
    r: f64,
    y: f64,
    (from, to): (f64, f64),
    facing_in: bool,
    deepest: f64,
    pick: &dyn Fn(i32, f64) -> &'static str,
) {
    let mut at = from;
    let mut plot = 0;
    while at < to {
        plot += 1;
        let name = pick(plot + r as i32, at);
        let Some(mut size) = sizes.get(name) else {
            at += 9.0 / r * 180.0 / PI;
            continue;
        };
        // A building much deeper than it is wide stands with its long side to the street.
        let turned = size[2] > size[0] * 1.25;
        if turned {
            size.swap(0, 2);
        }
        // No deeper than the row has room for.
        let mut scale = (deepest / size[2]).clamp(0.7, 1.0);
        // A common house is merged out of parts where the parts are there: as wide as its
        // model was to the nearest bay, its front on the same line, wall to wall with the next.
        let made = parted_house(name, size[0] * scale, deepest, plot + r as i32);
        let mut set_back = 0.0;
        let mut gap = 0.25;
        if let Some(piece) = &made {
            let plan = house::plan(piece, &house::traits(&piece.look));
            let [w, _, d] = piece.size;
            set_back = (size[2] * scale - d as f64) * 0.5;
            size = [w as f64, plan.ridge as f64, d as f64];
            scale = 1.0;
            gap = 0.04;
        }
        let turned = turned && made.is_none();
        let half = (size[0] * scale * 0.5 + gap) / r * 180.0 / PI;
        let centre = at + half;
        let blocked = |a: f64| off_avenue(a) < AVENUE + 0.4 || off_water(a) < WATER + 0.5;
        if blocked(centre - half) || blocked(centre + half) || blocked(centre) {
            at += 1.0;
            continue;
        }
        if centre + half > to {
            break;
        }
        let front = if facing_in {
            inward(centre)
        } else {
            outward(centre)
        };
        let turn = if turned { PI * 0.5 } else { 0.0 };
        let mut p = dir(centre) * r + DVec3::Y * y;
        let stands = match made {
            Some(piece) => {
                p += DVec3::new(front.sin(), 0.0, front.cos()) * set_back;
                kit(world, piece, p, front);
                true
            }
            None => model(world, name, p, front + turn, scale).is_some(),
        };
        if stands {
            houses.push(House {
                name,
                at: p,
                bearing: centre,
                front,
                size: [size[0] * scale, size[1] * scale, size[2] * scale],
            });
        }
        at = centre + half;
    }
}

/// The houses of a precinct or of the Fifth Quarter.
fn homes(quarter: usize, n: i32) -> &'static str {
    const COMMON: [&str; 6] = [
        "stone_house",
        "stair_house",
        "tall_house_o",
        "stone_house",
        "court_house_o",
        "shop_house_o",
    ];
    const FIFTH: [&str; 6] = [
        "shop_house_o",
        "stair_house",
        "tall_house_o",
        "shop_house_o",
        "stone_house",
        "road_shrine",
    ];
    let k = hash(n, quarter as i32, 31) as usize;
    if quarter == 4 {
        FIFTH[k % 6]
    } else {
        COMMON[k % 6]
    }
}

/// The great building that stands in a precinct's rows now and then.
fn great(quarter: usize, n: i32) -> Option<&'static str> {
    let k = hash(n, 5, 77) % 7;
    match (quarter, k) {
        (0, 0) => Some("teaching_court"),
        (0, 3) => Some("house_of_screens"),
        (1, 0 | 3) => Some("name_hall"),
        (2, 0 | 3) => Some("great_yard"),
        (3, 0) => Some("wound_house"),
        (3, 3) => Some("common_ovens_o"),
        _ => None,
    }
}

/// The town: the Shared Ring, the three streets of the hill and the Outer Round.
fn town(world: &mut World, sizes: &Sizes) -> Vec<House> {
    let mut houses = Vec::new();
    // The Shared Ring: the city's common buildings in one ring, facing the Crown.
    let shared = |n: i32, at: f64| -> &'static str {
        const HALLS: [&str; 8] = [
            "plain_house",
            "embassy",
            "archive_hall",
            "embassy",
            "four_courts",
            "cloister",
            "keyhouse",
            "embassy",
        ];
        if (200.0..250.0).contains(&at) {
            // Envoys' Walk: every embassy as wide as the next.
            "embassy"
        } else {
            HALLS[(n as usize + (at / 45.0) as usize) % 8]
        }
    };
    row(
        world,
        sizes,
        &mut houses,
        STREETS[0].0 - 24.0,
        CROWN_Y,
        (0.0, 360.0),
        true,
        14.0,
        &shared,
    );
    let shared_out = |n: i32, at: f64| -> &'static str { shared(n * 3 + 2, at + 90.0) };
    row(
        world,
        sizes,
        &mut houses,
        STREETS[0].0 - 7.5,
        CROWN_Y,
        (0.0, 360.0),
        false,
        12.0,
        &shared_out,
    );
    // The streets: a row along the edge that looks in on the lane, and a row against the
    // wall of the street above that looks out over it.
    for (k, &(r, top)) in STREETS.iter().enumerate().skip(1) {
        let street = move |n: i32, at: f64| -> &'static str {
            let q = precinct(at);
            great(q, n + k as i32 * 3).unwrap_or_else(|| homes(q, n))
        };
        let plain = move |n: i32, at: f64| -> &'static str { homes(precinct(at), n * 3 + 1) };
        row(
            world,
            sizes,
            &mut houses,
            r - 5.0,
            top,
            (0.0, 360.0),
            true,
            8.6,
            &plain,
        );
        row(
            world,
            sizes,
            &mut houses,
            r - 20.6,
            top,
            (0.0, 360.0),
            false,
            11.0,
            &street,
        );
    }
    // The Outer Round: against the hill a row of hostels, baths and yards; along the wall a
    // row of shops and stores, with the Changers' Arcade by the southern gates.
    let round_in = |n: i32, at: f64| -> &'static str {
        if off_water(at) < 9.0 && (90.0..180.0).contains(&at) {
            "washing_house"
        } else if (150.0..210.0).contains(&at) && n % 3 == 0 {
            "great_yard"
        } else {
            homes(4, n * 7)
        }
    };
    row(
        world,
        sizes,
        &mut houses,
        STREETS[3].0 + 9.0,
        ROUND_Y,
        (0.0, 360.0),
        false,
        13.0,
        &round_in,
    );
    let round_out = |n: i32, at: f64| -> &'static str {
        if (168.0..177.0).contains(&at) || (183.0..192.0).contains(&at) {
            "changers_arcade"
        } else if n % 4 == 0 {
            "shop_house_o"
        } else {
            homes(4, n * 5 + 2)
        }
    };
    for (from, to) in [
        (48.0, 78.0),
        (100.0, 164.0),
        (166.0, 179.0),
        (181.0, 194.0),
        (196.0, 268.0),
        (272.0, 312.0),
    ] {
        row(
            world,
            sizes,
            &mut houses,
            WALL_R - 8.0,
            ROUND_Y,
            (from, to),
            true,
            9.0,
            &round_out,
        );
    }
    // Between them, away from the markets and the tent fields, two more rows on a lane.
    let middle = |n: i32, _at: f64| -> &'static str { homes(4, n * 11 + 5) };
    for (from, to) in [(48.0, 76.0), (104.0, 164.0), (196.0, 268.0), (272.0, 312.0)] {
        for (r, facing_in) in [(STREETS[3].0 + 24.5, true), (STREETS[3].0 + 37.5, false)] {
            row(
                world,
                sizes,
                &mut houses,
                r,
                ROUND_Y,
                (from, to),
                facing_in,
                9.0,
                &middle,
            );
        }
    }
    houses
}

/// The Outer Round's open grounds and what lies outside the wall.
fn grounds(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    // The Lamp Market, inside the East Gate: stalls in rows either side of the avenue.
    if sizes.has("lamp_stall") {
        for i in 0..5 {
            for k in 0..4 {
                for side in [-1.0, 1.0] {
                    let at = 90.0 + side * (2.4 + 2.2 * k as f64);
                    let r = 208.0 + 7.5 * i as f64;
                    model(
                        world,
                        "lamp_stall",
                        dir(at) * r + DVec3::Y * ROUND_Y,
                        outward(at) + PI * 0.5 * side + (unit(i, k, 3) - 0.5) * 0.3,
                        1.0,
                    );
                }
            }
        }
    }
    // The Tent Fields, in the north of the Round, and the camps outside the southern gates
    // and on the north-east road.
    if sizes.has("pilgrim_tent") {
        let mut pitch = |from: f64, to: f64, r0: f64, r1: f64, y: f64, salt: u32| {
            let mut r = r0;
            let mut j = 0;
            while r < r1 {
                let step = 6.5 / r * 180.0 / PI;
                let mut at = from;
                let mut i = 0;
                while at < to {
                    if off_avenue(at) > AVENUE + 1.2
                        && off_water(at) > WATER + 1.2
                        && !hash(i, j, salt).is_multiple_of(6)
                    {
                        model(
                            world,
                            "pilgrim_tent",
                            dir(at) * (r + unit(i, j, salt) - 0.5) + DVec3::Y * y,
                            unit(i, j, salt + 1) * PI * 2.0,
                            0.9 + 0.3 * unit(i, j, salt + 2),
                        );
                    }
                    at += step;
                    i += 1;
                }
                r += 6.5;
                j += 1;
            }
        };
        pitch(4.0, 40.0, 222.0, 244.0, ROUND_Y, 11);
        pitch(320.0, 356.0, 222.0, 244.0, ROUND_Y, 12);
        pitch(150.0, 176.0, 266.0, 300.0, 0.05, 13);
        pitch(184.0, 212.0, 266.0, 300.0, 0.05, 14);
        pitch(28.0, 40.0, 330.0, 360.0, 0.05, 15);
    }
    // The four pilgrim roads.
    for at in [0.0, 90.0, 180.0, 270.0] {
        kit(
            world,
            piece("sand_road", [9.0, 0.5, 440.0], 0, at as u32),
            dir(at) * (WALL_R + 226.0) + DVec3::Y * 0.06,
            outward(at),
        );
    }
    // The Seven Granaries, along the east road.
    if sizes.has("granary_tower") {
        for i in 0..7 {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let along = WALL_R + 46.0 + 19.0 * i as f64;
            model(
                world,
                "granary_tower",
                dir(90.0) * along + v(0.0, 0.05, side * 17.0),
                outward(90.0) + PI * 0.5 * side,
                1.0,
            );
        }
    }
    // Orchard terraces in the north and the west, and cypress by the roads.
    if sizes.has("orchard_tree") {
        for (from, to) in [(280.0, 350.0), (10.0, 28.0), (50.0, 82.0), (215.0, 262.0)] {
            let mut r = WALL_R + 26.0;
            let mut j = 0;
            while r < WALL_R + 150.0 {
                let step = 9.0 / r * 180.0 / PI;
                let mut at = from;
                let mut i = 0;
                while at < to {
                    if !hash(i, j, 21).is_multiple_of(5) {
                        model(
                            world,
                            "orchard_tree",
                            dir(at) * r + DVec3::Y * 0.05,
                            unit(i, j, 22) * PI * 2.0,
                            0.85 + 0.4 * unit(i, j, 23),
                        );
                    }
                    at += step;
                    i += 1;
                }
                r += if j % 3 == 2 { 16.0 } else { 9.0 };
                j += 1;
            }
        }
    }
}

/// Street life: lamps along the avenues and lanes, cypress, shrines and bridges.
fn dress(world: &mut World, sizes: &Sizes, houses: &[House]) {
    let lamp_of = ["bronze_lamp", "brass_lantern", "lamp_standard"]
        .into_iter()
        .find_map(|name| sizes.get(name).map(|[_, h, _]| (name, h)));
    // The avenues: a lamp and a cypress at either side of every flight.
    for at in [0.0, 90.0, 180.0, 270.0] {
        for (k, &(r, top)) in STREETS.iter().enumerate() {
            for side in [-1.0, 1.0] {
                let a = at + side * (AVENUE + 0.9) * 138.0 / r;
                if let Some((name, h)) = lamp_of {
                    let p = dir(a) * (r - 9.0) + DVec3::Y * top;
                    model(world, name, p, outward(a), 1.0);
                    lamp(world, p + DVec3::Y * (h * 0.86), 3000.0, 20.0);
                }
                if sizes.has("cypress_planter") && k > 0 {
                    model(
                        world,
                        "cypress_planter",
                        dir(a) * (r - 15.0) + DVec3::Y * top,
                        0.0,
                        1.1,
                    );
                }
            }
        }
    }
    // A footbridge where each lane crosses a water, and a lamp by it.
    for at in [45.0, 135.0, 225.0, 315.0] {
        for &(r, top) in STREETS.iter().skip(1) {
            let lane = r - 12.3;
            let span = 2.0 * lane * WATER.to_radians().tan() + 2.4;
            kit(
                world,
                piece("stone_bridge", [span, 0.45, 3.2], 0, (at + r) as u32),
                dir(at) * lane + DVec3::Y * top,
                outward(at),
            );
            if let Some((name, h)) = lamp_of {
                let a = at + (WATER + 1.3) * 138.0 / r;
                let p = dir(a) * (lane + 2.4) + DVec3::Y * top;
                model(world, name, p, outward(a), 1.0);
                lamp(world, p + DVec3::Y * (h * 0.86), 2600.0, 18.0);
            }
        }
    }
    // Lamps along the lanes, one in three of them lit; a cypress in a gap now and then.
    for (k, &(r, top)) in STREETS.iter().enumerate().skip(1) {
        let lane = r - 12.3;
        let step = 15.0 / lane * 180.0 / PI;
        let mut at = 0.0;
        let mut i = 0;
        while at < 360.0 {
            if off_avenue(at) > AVENUE + 2.0 && off_water(at) > WATER + 2.5 {
                // The lanes' lamps hang from the house walls: only their light is here.
                if i % 3 == k as i32 % 3 {
                    lamp(world, dir(at) * lane + DVec3::Y * (top + 3.3), 2400.0, 17.0);
                }
                if sizes.has("cypress_planter") && hash(i, k as i32, 9).is_multiple_of(5) {
                    model(
                        world,
                        "cypress_planter",
                        dir(at + step * 0.5) * (r - 26.2) + DVec3::Y * top,
                        0.0,
                        1.0 + 0.3 * unit(i, k as i32, 10),
                    );
                }
            }
            at += step;
            i += 1;
        }
    }
    // A lit window's worth of light before one great building in four.
    for (i, h) in houses.iter().enumerate() {
        if h.size[0] > 12.0 && i % 4 == 0 {
            let out = DVec3::new(h.front.sin(), 0.0, h.front.cos());
            lamp(
                world,
                h.at + out * (h.size[2] * 0.5 + 1.5) + DVec3::Y * 3.2,
                2600.0,
                16.0,
            );
        }
    }
    // The fountain of the Shared Ring's four courts.
    if sizes.has("tiled_fountain") {
        for at in [45.0, 135.0, 225.0, 315.0] {
            model(
                world,
                "tiled_fountain",
                dir(at + 6.0) * (CROWN_R + 9.0) + DVec3::Y * CROWN_Y,
                0.0,
                1.2,
            );
        }
    }
    let _ = houses.iter().map(|h| h.bearing).sum::<f64>();
}

/// What the households and shops leave in the lanes, the yard walls between neighbours and
/// the washing strung across. `ORATH_BARE` leaves the streets as empty as they were.
fn street_life(world: &mut World, houses: &[House]) -> usize {
    if std::env::var("ORATH_BARE").is_ok() {
        return 0;
    }
    let plots: Vec<Plot> = houses
        .iter()
        .map(|h| Plot {
            at: h.at,
            yaw: h.front,
            size: h.size,
        })
        .collect();
    // Nothing on the avenues' steps or in the Four Waters.
    let clear = |p: DVec3| {
        let bearing = (-p.x).atan2(p.z).to_degrees();
        off_avenue(bearing) < AVENUE + 0.6 || off_water(bearing) < WATER + 0.7
    };
    let street = Street {
        style: Style::Stone,
        shops: 5,
        lines: 3,
        lane: 10.0,
        clear: &clear,
    };
    let living = Living {
        walls: 40,
        galleries: 22,
        roofs: 45,
        steps: 60,
        cover: Cover::Clay,
        neat: false,
        clear: &clear,
    };
    let placed = city_fill::fronts(world, &plots, &street)
        + city_fill::gaps(world, &plots, &street)
        + city_fill::lines(world, &plots, &street)
        + the_round(world);
    let lived = city_fill::lived_in(world, &plots, &living);
    engine::core::log::info!("orath: {lived}");
    placed
}

/// The Outer Round between the town's foot and the Pilgrim Wall: the Lamp Market's goods
/// and its strings of lanterns over the road, and round the rest of it what carters,
/// pilgrims and the wall's watch leave standing.
fn the_round(world: &mut World) -> usize {
    let style = Style::Stone;
    let ground = |at: f64, r: f64| dir(at) * r + DVec3::Y * ROUND_Y;
    let mut placed = 0;
    // The Lamp Market: goods beside every stall, and lanterns strung over the road between
    // the rows.
    for i in 0..5 {
        let r = 208.0 + 7.5 * i as f64;
        for k in 0..4 {
            for side in [-1.0, 1.0] {
                if hash(i, k, 51 + (side > 0.0) as u32).is_multiple_of(3) {
                    continue;
                }
                let at = 90.0 + side * (2.4 + 2.2 * k as f64);
                placed += city_fill::clutter(
                    world,
                    style,
                    ground(at + side * 0.1, r + 3.7),
                    outward(at) + PI * 0.5 * side,
                    hash(i, k, 53 + (side > 0.0) as u32),
                );
            }
        }
        placed += city_fill::strung(
            world,
            style,
            ground(90.0 - 1.55, r + 3.6),
            ground(90.0 + 1.55, r + 3.6),
            false,
            i as u32,
        );
    }
    // Round the Round: along the foot of the town and along the wall, a knot of gear every
    // dozen metres or so, thicker by the gates.
    for (j, r) in [(0, 192.5), (1, 245.5)] {
        let step = 11.0 / r * 180.0 / PI;
        let mut at = 0.0;
        let mut i = 0;
        while at < 360.0 {
            let jitter = (unit(i, j, 57) - 0.5) * step * 0.5;
            let a = at + jitter;
            let by_gate = GATES.iter().any(|g| (g - a).abs() < 6.0);
            if off_avenue(a) > AVENUE + 1.6
                && off_water(a) > WATER + 1.6
                && (by_gate || !hash(i, j, 58).is_multiple_of(3))
                && !GATES.iter().any(|g| (g - a).abs() < 1.9)
            {
                let facing = if j == 0 { outward(a) } else { inward(a) };
                placed += city_fill::clutter(world, style, ground(a, r), facing, hash(i, j, 59));
            }
            at += step;
            i += 1;
        }
    }
    // A watch fire and a signpost inside every gate.
    for (i, g) in GATES.iter().enumerate() {
        for side in [-1.0, 1.0] {
            let a = g + side * 1.5;
            kit(
                world,
                piece_in(style, "brazier", i as u32),
                ground(a, WALL_R - 4.0),
                inward(a),
            );
            placed += 1;
        }
        kit(
            world,
            piece_in(style, "signpost", i as u32),
            ground(g + 2.0, WALL_R - 8.0),
            inward(*g) + 0.5,
        );
        placed += 1;
    }
    placed
}

/// A kit piece at its catalogue size in another style than the Crown's.
fn piece_in(style: Style, key: &str, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, style);
    p.seed = seed % 8;
    p
}

fn build(world: &mut World) {
    let sizes = Sizes::load_sets(world, SETS);
    hill(world, &sizes);
    the_crown(world, &sizes);
    let houses = town(world, &sizes);
    grounds(world, &sizes);
    dress(world, &sizes, &houses);
    crate::city_people::orath::people(world, &houses);
    let life = street_life(world, &houses);
    engine::core::log::info!(
        "orath: {} buildings ({} different houses of parts), {} things in the streets",
        houses.len(),
        DESIGNS.lock().unwrap().len(),
        life
    );
}

/// `--script orath`: the city by day (views 900 on) and at dusk (920 on). `ORATH_ONLY` picks
/// views by number, `ORATH_WAIT` the frames each settles, `ORATH_PARTS` another folder of
/// models, `ORATH_DAY` and `ORATH_DUSK` the hours times a hundred.
pub fn city(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: i32| -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let wait = env("ORATH_WAIT", 30) as u32;
    let day = env("ORATH_DAY", 1550) as f32 / 100.0;
    let dusk = env("ORATH_DUSK", 1860) as f32 / 100.0;
    let day_ev = env("ORATH_EV", 0) as f32 / 10.0;
    let dusk_ev = env("ORATH_DUSK_EV", 4) as f32 / 10.0;
    let haze = env("ORATH_HAZE", 30) as f32 * 1e-6;
    let only = std::env::var("ORATH_ONLY").unwrap_or_default();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "orath".into();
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
    // With people, the world plays for `ORATH_SETTLE` seconds (240) before the pictures, so
    // they are about their day.
    if crate::city_people::share("ORATH_PEOPLE") > 0 {
        let away = dir(0.0) * 450.0 + v(0.0, 3.0, 0.0);
        let settle_s = env("ORATH_SETTLE", 240) as u32;
        crate::city_people::settle(&mut steps, "orath", day, settle_s, away);
    }
    let walk = CROWN_Y + WALK_UP;
    let top = CROWN_Y + TIER_RISE * TIERS as f64;
    // At bearing `at`, `r` from the centre and `y` up.
    let p = |at: f64, r: f64, y: f64| dir(at) * r + v(0.0, y, 0.0);
    // The views: lens, eye, where it looks, frames to settle, and the name.
    let views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        (
            30.0,
            p(192.0, 590.0, 240.0),
            v(0.0, 22.0, 20.0),
            wait * 3,
            "orath_from_the_south",
        ),
        // As the Crown's picture has it: across the court, the bridges over the spring.
        (
            68.0,
            p(214.0, WALK_R + 3.6, walk + 9.0),
            p(40.0, 14.0, walk - 3.0),
            wait,
            "the_court_of_the_hollow_crown",
        ),
        // As the street picture has it: up one of the Four Waters to the Crown.
        (
            50.0,
            p(225.0, STREETS[3].0 + 30.0, ROUND_Y + 2.6),
            p(225.0, 40.0, CROWN_Y + 34.0),
            wait,
            "the_third_water_and_the_crown",
        ),
        (
            45.0,
            p(183.5, STREETS[3].0 + 26.0, ROUND_Y + 1.8),
            p(180.0, 30.0, CROWN_Y + 26.0),
            wait,
            "the_avenue_of_the_return",
        ),
        (
            60.0,
            p(214.0, CROWN_R + 13.5, CROWN_Y + 1.8),
            p(186.0, CROWN_R - 22.0, CROWN_Y + 22.0),
            wait,
            "the_crowns_terraces_from_the_shared_ring",
        ),
        (
            72.0,
            p(198.0, 28.6, top + 2.4),
            p(18.0, 20.0, walk + 4.0),
            wait,
            "across_the_crown_from_its_rim",
        ),
        (
            58.0,
            p(128.0, 41.0, top + 2.0),
            p(118.0, 230.0, 0.0),
            wait,
            "the_city_from_the_top_terrace",
        ),
        (
            32.0,
            v(0.0, 1150.0, -1.0),
            v(0.0, 0.0, 0.0),
            wait * 3,
            "orath_from_above",
        ),
        (
            58.0,
            p(64.0, STREETS[1].0 - 12.3, STREETS[1].1 + 1.8),
            p(86.0, STREETS[1].0 - 12.6, STREETS[1].1 + 5.0),
            wait,
            "a_lane_of_the_dawn_steps",
        ),
        (
            56.0,
            p(90.5, 201.0, ROUND_Y + 2.1),
            p(89.8, 250.0, ROUND_Y + 4.6),
            wait,
            "the_lamp_market",
        ),
        (
            58.0,
            p(196.0, STREETS[2].0 - 12.3, STREETS[2].1 + 1.8),
            p(174.0, STREETS[2].0 - 13.0, STREETS[2].1 + 5.0),
            wait,
            "the_returning_yards",
        ),
        (
            42.0,
            p(204.0, 400.0, 20.0),
            v(0.0, 36.0, 0.0),
            wait * 2,
            "the_pilgrim_wall_and_the_southern_gates",
        ),
    ];
    for (pass, hour, compensation) in [(0u32, day, day_ev), (1, dusk, dusk_ev)] {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = 900 + pass * 20 + k as u32;
            if !only.is_empty() && !only.split(',').any(|n| n.trim().parse() == Ok(number)) {
                continue;
            }
            let far = from.y > 300.0 || from.length() > 560.0;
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
