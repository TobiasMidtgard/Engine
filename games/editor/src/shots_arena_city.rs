//! `--script arena_city`: Arena City laid out after its district plan
//! (`wiki/src/images/cities/plans/arena-city.svg`) and its picture
//! (`wiki/src/images/cities/arena-city.jpg`), and `--script arena_models`: the generated
//! models it is built from, one by one.
//!
//! The bowl is the kit's: a round floor of paving between four channels, the Grand Exchange
//! in its moat at the middle and a stage in each quarter, the Ward Wall round the floor, the
//! Ring Canal outside it, and nine rings of terraces stepping up and back to the rim, cut by
//! eight great stairs. What stands on the rings is generated models from
//! `assets/fetched/city/arena/parts` (`sizes.txt` there lists each one's width, height and
//! depth), a district's own kinds in its part of the bowl; the market's stalls, goods and
//! boats are Vantress's (`assets/fetched/city/vantress/parts`). A model this machine lacks
//! is left out. Distances are a third of the Codex's; buildings are full size.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::house;
use engine_kit::pieces::arena;
use engine_kit::{Cover, KitPiece, Style};

use crate::city_fill::{self, Living, Plot, Street};
use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, kit, part_at, viewport_only};

/// Where the generated models are, under the assets folder.
const PARTS: &str = "fetched/city/arena";
/// The water's surface.
const WATER: f64 = 0.5;
/// The floor's paving and the canal's quay.
pub(crate) const FLOOR: f64 = 1.5;
/// The floor's edge, where the Ward Wall stands.
pub(crate) const FLOOR_R: f64 = 62.0;
/// The moat round the Grand Exchange: its outer bank.
pub(crate) const MOAT_R: f64 = 13.5;
/// The Grand Exchange, across.
pub(crate) const EXCHANGE: f64 = 19.0;
/// Half the width of the four channels that cross the floor.
pub(crate) const CHANNEL: f64 = 3.0;
/// The first ring's inner edge from the centre: the Ring Canal's outer bank.
const RING_0: f64 = 70.0;
/// A ring's depth and how much higher each stands than the one below.
pub(crate) const DEPTH: f64 = 13.0;
const STEP: f64 = 9.0;
pub(crate) const RINGS: i32 = 9;
/// A great stair's share of the bowl, degrees; there are eight.
pub(crate) const STAIR: f64 = 5.0;
/// The bowl's outer wall: its thickness.
const WALL: f64 = 1.6;
/// How wide the Great South Gate stands.
const GATE: f64 = 24.0;

/// A direction on the plan: degrees clockwise from north. North is +z and east -x, as the
/// engine's sun has it (it stands in the south, -z, at noon).
pub(crate) fn dir(degrees: f64) -> DVec3 {
    let a = degrees.to_radians();
    DVec3::new(-a.sin(), 0.0, a.cos())
}

/// The turn that faces a piece's +z toward the centre from the bearing `degrees`.
pub(crate) fn inward(degrees: f64) -> f64 {
    PI - degrees.to_radians()
}

/// The turn that faces a piece's +z away from the centre.
pub(crate) fn outward(degrees: f64) -> f64 {
    -degrees.to_radians()
}

/// Ring `k`'s inner edge from the centre, and the height of its terrace.
pub(crate) fn ring_r(k: i32) -> f64 {
    RING_0 + DEPTH * k as f64
}

pub(crate) fn ring_y(k: i32) -> f64 {
    FLOOR + STEP * k as f64
}

/// How many plots a ring has between one great stair and the next: each about 10.5 m wide.
fn plots(k: i32) -> i32 {
    let arc = (45.0 - STAIR).to_radians() * (ring_r(k) + DEPTH * 0.6);
    (arc / 10.5).round().max(1.0) as i32
}

/// The bearing of plot `i` of sector `j` on ring `k`, and its angle, degrees.
fn plot(k: i32, j: i32, i: i32) -> (f64, f64) {
    let wide = (45.0 - STAIR) / plots(k) as f64;
    (
        45.0 * j as f64 + STAIR * 0.5 + wide * (i as f64 + 0.5),
        wide,
    )
}

pub(crate) fn hash(a: i32, b: i32, salt: u32) -> u32 {
    let mut h = (a as u32).wrapping_mul(0x9e37_79b1)
        ^ (b as u32).wrapping_mul(0x85eb_ca6b)
        ^ salt.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

pub(crate) fn unit(a: i32, b: i32, salt: u32) -> f64 {
    (hash(a, b, salt) % 10_000) as f64 / 10_000.0
}

/// Width, height and depth in metres of every generated model this machine has.
pub(crate) struct Sizes(HashMap<String, [f64; 3]>, HashSet<String>);

impl Sizes {
    fn load(world: &World) -> Self {
        Self::load_sets(world, &[PARTS, "fetched/city/vantress"])
    }

    /// The models of these sets (folders under the assets folder), the first set that has a
    /// name winning.
    pub(crate) fn load_sets(world: &World, sets: &[&str]) -> Self {
        let root = world
            .get_resource::<engine::assets::AssetServer>()
            .map(|s| s.root())
            .unwrap_or_default();
        let mut map = HashMap::new();
        let mut files = HashSet::new();
        for set in sets {
            let dir = root.join(set).join("parts");
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "glb")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                {
                    files.insert(stem.to_string());
                }
            }
            let text = std::fs::read_to_string(dir.join("sizes.txt")).unwrap_or_default();
            for line in text.lines() {
                let mut words = line.split_whitespace();
                let Some(name) = words.next() else {
                    continue;
                };
                let size: Vec<f64> = words.filter_map(|w| w.parse().ok()).collect();
                if size.len() == 3 && dir.join(format!("{name}.glb")).exists() {
                    map.entry(name.to_string())
                        .or_insert([size[0], size[1], size[2]]);
                }
            }
        }
        Self(map, files)
    }

    /// Whether this machine has the model at all (small things have no size on record).
    pub(crate) fn has(&self, name: &str) -> bool {
        self.1.contains(name)
    }

    pub(crate) fn get(&self, name: &str) -> Option<[f64; 3]> {
        self.0.get(name).copied()
    }
}

/// One of Arena City's own models at `at`, turned `yaw` and scaled, if this machine has it.
/// `ARENA_PARTS` names another folder beside `parts` to look in first (a set with smaller
/// textures, for a machine short of memory).
fn model(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f64) -> Option<Entity> {
    model_in(world, &[PARTS], "ARENA_PARTS", name, at, yaw, scale)
}

/// A generated model from the first of `sets` that has it (else Vantress's), at `at`, turned
/// `yaw` and scaled. The environment variable `folder_var` names another folder beside
/// `parts` to look in first.
pub(crate) fn model_in(
    world: &mut World,
    sets: &[&str],
    folder_var: &str,
    name: &str,
    at: DVec3,
    yaw: f64,
    scale: f64,
) -> Option<Entity> {
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    let mut found = None;
    for set in sets {
        let mut key = format!("{set}/parts/{name}.glb");
        if let Ok(folder) = std::env::var(folder_var) {
            let other = format!("{set}/{folder}/{name}.glb");
            if root.join(&other).exists() {
                key = other;
            }
        }
        if root.join(&key).exists() {
            found = Some(key);
            break;
        }
    }
    let Some(key) = found else {
        return part_at(world, name, at, yaw, scale as f32);
    };
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y(yaw as f32))
        .with_scale(Vec3::splat(scale as f32));
    match crate::models::spawn_copy(world, &key, t, None) {
        Ok(e) => Some(e),
        Err(e) => {
            engine::core::log::warn!("arena: {key}: {e}");
            None
        }
    }
}

/// A piece of the arena's kit.
fn piece(key: &str, size: [f64; 3], flags: u32, seed: u32) -> KitPiece {
    let mut p = KitPiece::new(key, Style::Castle);
    p.size = [size[0] as f32, size[1] as f32, size[2] as f32];
    p.flags = flags;
    p.seed = seed;
    p
}

/// The districts of the bowl (the Codex's plan): which one a bearing on a ring belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum District {
    CanalQuay,
    Hotel,
    Dining,
    Merchant,
    Southgate,
    Fighters,
    Artisan,
    Home,
    HighRim,
}

fn district(degrees: f64, k: i32) -> District {
    let a = degrees.rem_euclid(360.0);
    if k == 0 {
        return District::CanalQuay;
    }
    if k == RINGS - 1 {
        return District::HighRim;
    }
    match a {
        a if !(30.0..330.0).contains(&a) => District::Hotel,
        a if a < 120.0 => {
            if k <= 4 {
                District::Artisan
            } else {
                District::Home
            }
        }
        a if a < 135.0 => {
            if k <= 4 {
                District::Fighters
            } else {
                District::Home
            }
        }
        a if a < 170.0 => District::Fighters,
        a if a < 190.0 => District::Southgate,
        a if a < 255.0 => District::Merchant,
        _ => District::Dining,
    }
}

/// The kinds of building a district is built of, the commonest first (a name is listed more
/// than once to make it commoner).
fn houses_of(d: District) -> &'static [&'static str] {
    match d {
        District::CanalQuay => &[
            "canal_tavern",
            "arcade_house",
            "porters_shed",
            "arcade_block",
            "canal_tavern",
            "deep_shed",
        ],
        District::Hotel => &[
            "grand_hotel",
            "arcade_block",
            "grand_hotel",
            "bath_house",
            "arcade_house",
        ],
        District::Dining => &[
            "dining_house",
            "dining_house",
            "arcade_block",
            "wine_house",
            "arcade_house",
        ],
        District::Merchant => &[
            "deep_shed",
            "counting_house",
            "deep_shed",
            "arcade_block",
            "arcade_house",
        ],
        District::Southgate => &["counting_house", "arcade_house", "arcade_block"],
        District::Fighters => &[
            "fighters_hall",
            "arcade_house",
            "training_yard",
            "arcade_block",
            "fighters_hall",
        ],
        District::Artisan => &[
            "workshop_court",
            "arcade_block",
            "workshop_court",
            "arcade_house",
            "forge_house",
        ],
        District::Home => &[
            "balcony_house",
            "arcade_house",
            "balcony_house",
            "arcade_block",
            "school_house",
        ],
        District::HighRim => &["rim_lodge", "wind_garden", "wind_garden"],
    }
}

/// Any town building, for a plot whose district's own kinds are not on this machine.
const COMMON: &[&str] = &["arcade_block", "arcade_house", "balcony_house"];

/// A lantern's light on the paving and walls round it.
pub(crate) fn lamp(world: &mut World, at: DVec3, lumens: f32, range: f32) {
    let light = PointLight {
        color: [1.0, 0.72, 0.42],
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
        name: Some("Lantern light".into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
}

/// A lamp standard at `at` with its light (the city's own, or Vantress's lantern post).
fn post(world: &mut World, sizes: &Sizes, at: DVec3, yaw: f64) {
    if let Some([_, h, _]) = sizes.get("lamp_standard") {
        model(world, "lamp_standard", at, yaw, 1.0);
        lamp(world, at + DVec3::Y * (h * 0.86), 2600.0, 17.0);
    } else if let Some([_, h, _]) = sizes.get("lantern_post") {
        part_at(world, "lantern_post", at, yaw, 1.0);
        let out = DQuat::from_rotation_y(yaw) * DVec3::new(0.26 * h, 0.66 * h, 0.12 * h);
        lamp(world, at + out, 2400.0, 16.0);
    }
}

/// A plain mesh with no body: the steppe, the canal's bed.
pub(crate) fn ground(
    world: &mut World,
    name: &str,
    at: DVec3,
    size: [f32; 2],
    material: StandardMaterial,
) {
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at)).unwrap_or_default(),
    );
    components.insert(
        "MeshRenderer".into(),
        serde_json::to_value(MeshRenderer::new(
            Shape::Plane {
                size,
                subdivisions: 1,
            },
            material,
        ))
        .unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some(name.into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
}

/// Clear water over pale stone, its surface at `at.y`: a round body `radius` wide.
fn water(world: &mut World, name: &str, at: DVec3, radius: f32) {
    let mut body = engine_water::WaterBody::lake(radius)
        .with_bed(engine_water::WaterBed::Flat { depth_m: 2.0 })
        .with_optics(engine_water::WaterOptics::tropical());
    body.waves = engine_water::WaveSettings::lake(12.0);
    body.interactive = false;
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at)).unwrap_or_default(),
    );
    components.insert(
        "WaterBody".into(),
        serde_json::to_value(&body).unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some(name.into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None);
}

/// The floor: its four quarters, the Grand Exchange, the four stages and their bridges, the
/// bridges over the channels, the Ward Wall and the bridges over the Ring Canal.
fn floor(world: &mut World) {
    let v = DVec3::new;
    let channel = (CHANNEL * 10.0) as u32;
    for q in 0..4 {
        kit(
            world,
            piece("floor_quadrant", [FLOOR_R, FLOOR, MOAT_R], channel, q * 25),
            v(0.0, 0.0, 0.0),
            q as f64 * FRAC_PI_2,
        );
    }
    kit(
        world,
        piece(
            "round_stage",
            [EXCHANGE, FLOOR + 0.2, EXCHANGE],
            arena::EXCHANGE,
            0,
        ),
        v(0.0, 0.0, 0.0),
        0.0,
    );
    for q in 0..4 {
        let a = 45.0 + 90.0 * q as f64;
        // A stage in each quarter, and the bridge from the Exchange toward it.
        kit(
            world,
            piece("round_stage", [10.0, 0.5, 10.0], 0, 25 + q * 25),
            dir(a) * 38.0 + v(0.0, FLOOR, 0.0),
            0.0,
        );
        let mid = (EXCHANGE * 0.5 + MOAT_R) * 0.5;
        kit(
            world,
            piece(
                "stone_bridge",
                [MOAT_R - EXCHANGE * 0.5 + 0.9, 0.25, 2.8],
                0,
                q * 25,
            ),
            dir(a) * mid + v(0.0, FLOOR + 0.1, 0.0),
            FRAC_PI_2 - a.to_radians(),
        );
        // Two bridges over each channel.
        let arm = 90.0 * q as f64;
        for (n, r) in [24.0, 47.0].into_iter().enumerate() {
            kit(
                world,
                piece(
                    "stone_bridge",
                    [CHANNEL * 2.0 + 1.0, 0.65, 3.4],
                    0,
                    (q * 2 + n as u32) * 25,
                ),
                dir(arm) * r + v(0.0, FLOOR, 0.0),
                -arm.to_radians(),
            );
        }
    }
    // The Ward Wall: a ring of runs, open at the four water gates and where bridges cross
    // the Ring Canal, two runs from each gate and on the four diagonals.
    let runs = 64;
    let wall_r = FLOOR_R + 0.7;
    let len = 2.0 * wall_r * (PI / runs as f64).tan();
    for i in 0..runs {
        let a = 360.0 * i as f64 / runs as f64;
        match i % 16 {
            // The water gate, and a postern beside each of its wings.
            0 | 1 | 15 => continue,
            2 | 8 | 14 => {
                kit(
                    world,
                    piece(
                        "stone_bridge",
                        [RING_0 - FLOOR_R + 0.6, 0.7, 3.2],
                        0,
                        i as u32 * 25,
                    ),
                    dir(a) * ((RING_0 + FLOOR_R) * 0.5) + v(0.0, FLOOR, 0.0),
                    FRAC_PI_2 - a.to_radians(),
                );
            }
            _ => {
                kit(
                    world,
                    piece(
                        "ward_wall",
                        [len + 0.05, FLOOR + 1.0 + 3.0, 1.2],
                        0,
                        (i as u32 % 5) * 25,
                    ),
                    dir(a) * wall_r + v(0.0, -1.0, 0.0),
                    outward(a),
                );
            }
        }
    }
}

/// The bowl: nine rings of terraces, the eight great stairs and the outer wall.
fn bowl(world: &mut World) {
    let v = DVec3::new;
    for k in 0..RINGS {
        let (r, top) = (ring_r(k), ring_y(k));
        // The lowest ring is the canal's quay and stands in the water.
        let rise = if k == 0 { top + 1.5 } else { STEP };
        let size = [r, rise, DEPTH];
        let mut flags = 0;
        if k == 0 {
            flags |= arena::QUAY | arena::NO_RAIL;
        }
        if k == RINGS - 1 {
            flags |= arena::RIM;
        }
        for j in 0..8 {
            let at_stair = 45.0 * j as f64;
            let stair = if k == 0 { "terrace" } else { "ring_stair" };
            kit(
                world,
                piece(stair, size, flags | arena::sector(STAIR as f32), 0),
                dir(at_stair) * r + v(0.0, top - rise, 0.0),
                inward(at_stair),
            );
            for i in 0..plots(k) {
                let (a, wide) = plot(k, j, i);
                kit(
                    world,
                    piece(
                        "terrace",
                        size,
                        flags | arena::sector(wide as f32),
                        (hash(i, j, k as u32) % 4) * 25,
                    ),
                    dir(a) * r + v(0.0, top - rise, 0.0),
                    inward(a),
                );
            }
        }
    }
    // The outer wall, open to the south where the gate stands.
    let rim = ring_r(RINGS);
    let runs = 96;
    let len = 2.0 * rim * (PI / runs as f64).tan();
    let height = ring_y(RINGS - 1) + 1.2;
    for i in 0..runs {
        if (runs / 2 - 1..=runs / 2 + 1).contains(&i) {
            continue;
        }
        let a = 360.0 * i as f64 / runs as f64;
        kit(
            world,
            piece(
                "bowl_wall",
                [len + 0.1, height, WALL],
                0,
                (i as u32 % 6) * 25,
            ),
            dir(a) * (rim + WALL * 0.5 - 0.35),
            outward(a),
        );
    }
}

/// A building of the city: its kind, the bearing and ring it stands on, the middle of its
/// foot and its width, height and depth as it stands.
#[derive(Debug, Clone)]
pub(crate) struct House {
    pub(crate) name: &'static str,
    pub(crate) at: DVec3,
    pub(crate) bearing: f64,
    pub(crate) ring: i32,
    pub(crate) size: [f64; 3],
}

/// How tall a kind of building may stand: most no higher than lets the promenade of the ring
/// above look over their roofs to the floor; the landmarks stand above the rest.
fn tallest(name: &str) -> f64 {
    match name {
        "banner_tower" => 21.0,
        "grand_hotel" | "bath_house" | "counting_house" => STEP + 2.0,
        "wine_house" | "arcade_house" => STEP + 1.6,
        _ => STEP + 0.4,
    }
}

/// Whether the common houses on the rings are merged out of parts (`engine_kit::house`, look
/// "arena"). `ARENA_HOUSES=models` builds them of whole models, as they were; so does a
/// machine that has not got the parts.
fn parted() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *THERE.get_or_init(|| {
        std::env::var("ARENA_HOUSES").as_deref() != Ok("models")
            && std::path::Path::new("assets/fetched/city/house/arena.glb").is_file()
    })
}

/// The different houses of parts the city has been built of: bays, floors, seed, flags.
static DESIGNS: std::sync::Mutex<std::collections::BTreeSet<[u32; 4]>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// How deep a house of parts stands on its terrace.
const PARTED_DEEP: f64 = 7.0;

/// The houses of parts that fill a common building's share of ring `k`, `slot` degrees from
/// the bearing `from`, wall to wall: each one's piece, bearing and size as it stands. None
/// where the share is too narrow, or the parts are not there.
///
/// Every house that differs in anything is a mesh of its own, and a city has room for about
/// a hundred of those: so they differ in width, in what the kind they stand for asks (a
/// shop under an arcade house, a balcony on a balcony house) and in their party walls only.
fn parted_row(name: &str, k: i32, from: f64, slot: f64, n: i32) -> Vec<(KitPiece, f64, [f64; 3])> {
    // Their fronts touch a little inside the wall line, so that the backs do not gape.
    let line = ring_r(k) + DEPTH - 0.25 - PARTED_DEEP * 0.7;
    let length = slot.to_radians() * line - 0.3;
    let mut left = (length / 2.0).floor().max(0.0) as u32;
    if !parted() || left < 2 {
        return Vec::new();
    }
    let mut bays = Vec::new();
    while left > 0 {
        let mut b = (2 + hash(n, bays.len() as i32, 71) % 4).min(left);
        if left - b == 1 {
            b = if b < 5 { b + 1 } else { b - 1 };
        }
        bays.push(b);
        left -= b;
    }
    let total: u32 = bays.iter().sum();
    let mut along = (slot.to_radians() * line - total as f64 * 2.0) * 0.5;
    let mut row = Vec::new();
    for (i, &b) in bays.iter().enumerate() {
        let wide = b as f64 * 2.0;
        let a = from + ((along + wide * 0.5) / line).to_degrees();
        along += wide;
        let roll = hash(n, i as i32, 72) % 100;
        let tall = name == "arcade_house" && roll.is_multiple_of(3);
        let (kind, mut flags) = if tall {
            (4, house::FLAT)
        } else if name != "balcony_house" && b > 2 && roll < 45 {
            (0, house::SHOP)
        } else if name == "balcony_house" || roll < 65 {
            (1, house::BALCONY)
        } else if b > 2 && roll > 84 {
            (3, house::HIPPED)
        } else {
            (2, 0)
        };
        if i + 1 < bays.len() {
            flags |= house::PARTY_LEFT;
        }
        if i > 0 {
            flags |= house::PARTY_RIGHT;
        }
        let floors: u32 = if tall { 3 } else { 2 };
        // Of the broader ones there are two that differ in their windows and doors.
        let twin = if b > 2 { hash(n, i as i32, 73) % 2 } else { 0 };
        let seed = 1 + kind + b * 5 + floors * 23 + twin * 61;
        DESIGNS.lock().unwrap().insert([b, floors, seed, flags]);
        let piece = KitPiece::new("house", Style::Stone)
            .look("arena")
            .sized([wide as f32, floors as f32 * 3.0, PARTED_DEEP as f32])
            .seed(seed)
            .flags(flags);
        let ridge = house::plan(&piece, &house::traits(&piece.look)).ridge as f64;
        row.push((piece, a, [wide, ridge, PARTED_DEEP]));
    }
    row
}

/// The buildings on the rings: a district's own kinds side by side along the back of every
/// terrace, against the wall of the ring above, with the promenade before them; a tower at
/// either end of every sector on the fourth ring and the rim.
fn town(world: &mut World, sizes: &Sizes) -> Vec<House> {
    let mut houses = Vec::new();
    for k in 0..RINGS {
        let r = ring_r(k);
        let rim = k == RINGS - 1;
        let towers = (k == 3 || rim) && sizes.get("banner_tower").is_some();
        // How a kind stands here: its scale, and the angle it takes along the ring, degrees.
        let stand = |name: &'static str, salt: i32| -> Option<(f64, [f64; 3], f64)> {
            let [w, h, d] = sizes.get(name)?;
            let deep = if rim { 10.6 } else { 8.8 };
            let s = (tallest(name) / h).min(deep / d).min(1.15) * (0.93 + 0.07 * unit(salt, k, 3));
            let front = r + DEPTH - 0.25 - d * s;
            Some((
                s,
                [w * s, h * s, d * s],
                ((w * s + 0.4) / front).to_degrees(),
            ))
        };
        for j in 0..8 {
            // The sector between two great stairs, clear of their cheek walls.
            let clear = STAIR * 0.5 + (1.2 / r).to_degrees();
            let (from, to) = (45.0 * j as f64 + clear, 45.0 * (j + 1) as f64 - clear);
            let tower = towers.then(|| stand("banner_tower", j)).flatten();
            let ends = tower.map_or(0.0, |t| t.2 * 2.0);
            // Choose buildings until the arc is full.
            let mut row: Vec<(&'static str, f64, [f64; 3], f64)> = Vec::new();
            let mut used = 0.0;
            let mut last = "";
            loop {
                let n = row.len() as i32;
                let a = from + ends * 0.5 + used;
                let here = district(a, k);
                let mut kinds: Vec<&'static str> = houses_of(here).to_vec();
                if here != District::HighRim {
                    kinds.extend_from_slice(COMMON);
                }
                let first = hash(n + j * 97, k, 1) as usize % houses_of(here).len();
                let found = (0..kinds.len())
                    .map(|t| kinds[(first + t) % kinds.len()])
                    .filter(|name| *name != last)
                    .find_map(|name| {
                        let (s, size, angle) = stand(name, n + j * 31)?;
                        (used + angle <= to - from - ends).then_some((name, s, size, angle))
                    });
                let Some(next) = found else {
                    break;
                };
                used += next.3;
                last = next.0;
                row.push(next);
            }
            if let Some((s, size, angle)) = tower {
                row.insert(0, ("banner_tower", s, size, angle));
                row.push(("banner_tower", s, size, angle));
                used += angle * 2.0;
            }
            // What is left of the arc is shared out between them.
            let spare = (to - from - used) / row.len().max(1) as f64;
            let mut at_angle = from;
            for (i, (name, s, size, angle)) in row.into_iter().enumerate() {
                let a = at_angle + (angle + spare) * 0.5;
                let made = if COMMON.contains(&name) {
                    parted_row(
                        name,
                        k,
                        at_angle,
                        angle + spare,
                        i as i32 + j * 53 + k * 211,
                    )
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
                        });
                    }
                    continue;
                }
                let back = r + DEPTH - 0.25 - size[2] * 0.5;
                let at = dir(a) * back + DVec3::Y * ring_y(k);
                model(world, name, at, inward(a), s);
                houses.push(House {
                    name,
                    at,
                    bearing: a,
                    ring: k,
                    size,
                });
            }
        }
    }
    houses
}

/// The market on the floor: rings of stalls round each stage and along the avenues, goods
/// beside them, and lamp standards.
fn market(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    let stalls = [
        "market_stall",
        "market_stall",
        "market_stall_ochre",
        "market_stall",
        "market_stall_blue",
        "market_stall_green",
    ];
    let goods = [
        "crate_empty",
        "cask",
        "basket",
        "rice_sack",
        "rain_jar",
        "rice_sack_open",
        "handcart",
        "planter_box",
    ];
    let set = |world: &mut World, at: DVec3, yaw: f64, seed: (i32, i32)| {
        let name = stalls[hash(seed.0, seed.1, 11) as usize % stalls.len()];
        if !sizes.has(name) {
            return;
        }
        part_at(world, name, at, yaw, 1.0);
        city_fill::wares(world, Style::Timber, at, yaw, hash(seed.0, seed.1, 10));
        // Goods at one end of the stall, sometimes at both.
        for side in [-1.0, 1.0] {
            if unit(seed.0, seed.1, 12 + side as u32) < 0.45 {
                continue;
            }
            let good =
                goods[hash(seed.0, seed.1, 14 + (side as i32 + 1) as u32) as usize % goods.len()];
            if !sizes.has(good) {
                continue;
            }
            let off = DQuat::from_rotation_y(yaw) * v(side * 2.1, 0.0, 0.3);
            part_at(
                world,
                good,
                at + off,
                yaw + unit(seed.0, seed.1, 16) * TAU,
                1.0,
            );
        }
    };
    for q in 0..4 {
        let mid = 45.0 + 90.0 * q as f64;
        let stage = dir(mid) * 38.0;
        // Two rings of stalls round the stage, facing it, open toward the avenue.
        for (ring, r, n) in [(0, 9.5, 12), (1, 14.5, 18)] {
            for i in 0..n {
                let a = 360.0 * (i as f64 + 0.5 * ring as f64) / n as f64;
                let off = dir(a) * r;
                let at = stage + off;
                // Keep the avenue from the Exchange to the stage and beyond it clear.
                let along = off.dot(dir(mid));
                let across = off.dot(dir(mid + 90.0));
                if across.abs() < 2.6 && along.abs() > 1.0 {
                    continue;
                }
                let from_centre = at.length();
                if !(MOAT_R + 3.0..FLOOR_R - 4.0).contains(&from_centre)
                    || at.x.abs() < CHANNEL + 2.5
                    || at.z.abs() < CHANNEL + 2.5
                {
                    continue;
                }
                set(
                    world,
                    at + v(0.0, FLOOR, 0.0),
                    inward(a) + PI,
                    (q * 100 + i, ring),
                );
            }
        }
        // A row along each bank of the two channels that bound the quarter.
        for (bank, arm) in [(0, mid - 45.0), (1, mid + 45.0)] {
            let side = if bank == 0 { 1.0 } else { -1.0 };
            for i in 0..9 {
                let along = 17.0 + 4.6 * i as f64;
                if (along - 24.0).abs() < 3.6 || (along - 47.0).abs() < 3.6 {
                    continue;
                }
                let at = dir(arm) * along + dir(arm + 90.0) * (side * (CHANNEL + 4.2));
                if at.length() > FLOOR_R - 4.0 {
                    continue;
                }
                set(
                    world,
                    at + v(0.0, FLOOR, 0.0),
                    inward(arm + 90.0 * side) + PI,
                    (q * 100 + 50 + i, 2 + bank),
                );
            }
        }
        // Lamp standards round the stage and along the avenue.
        for i in 0..4 {
            let a = mid + 45.0 + 90.0 * i as f64;
            post(
                world,
                sizes,
                stage + dir(a) * 6.6 + v(0.0, FLOOR, 0.0),
                inward(a),
            );
        }
        for r in [18.0, 27.0, 50.0, 57.0] {
            for side in [-1.0, 1.0] {
                post(
                    world,
                    sizes,
                    dir(mid) * r + dir(mid + 90.0) * (side * 3.4) + v(0.0, FLOOR, 0.0),
                    inward(mid) + side * FRAC_PI_2,
                );
            }
        }
    }
}

/// Boats on the Ring Canal, the channels and the moat.
fn boats(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    let float = |world: &mut World, name: &str, at: DVec3, yaw: f64| {
        if sizes.has(name) {
            part_at(world, name, at + v(0.0, WATER - 0.12, 0.0), yaw, 1.0);
        }
    };
    // Along the canal's outer quay, and a few under way in mid-channel.
    let n = 56;
    for i in 0..n {
        let a = 360.0 * (i as f64 + unit(i, 0, 21) * 0.6) / n as f64;
        let near = a.rem_euclid(22.5);
        if !(3.0..19.5).contains(&near) {
            // Clear of the bridges and gates.
            continue;
        }
        let roll = unit(i, 1, 22);
        let name = if roll < 0.62 { "skiff" } else { "cargo_boat" };
        let r = if roll > 0.3 && roll < 0.42 {
            (RING_0 + FLOOR_R + 1.4) * 0.5
        } else {
            RING_0 - 1.3
        };
        if unit(i, 2, 23) < 0.2 {
            continue;
        }
        float(
            world,
            name,
            dir(a) * r,
            inward(a) + FRAC_PI_2 + (unit(i, 3, 24) - 0.5) * 0.2,
        );
    }
    for q in 0..4 {
        let arm = 90.0 * q as f64;
        for (i, along) in [18.0, 31.0, 38.0, 55.0].into_iter().enumerate() {
            if unit(q, i as i32, 25) < 0.25 {
                continue;
            }
            let side = if hash(q, i as i32, 26).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            let name = if i % 2 == 0 { "cargo_boat" } else { "skiff" };
            float(
                world,
                name,
                dir(arm) * along + dir(arm + 90.0) * (side * (CHANNEL - 1.3)),
                inward(arm) + (unit(q, i as i32, 27) - 0.5) * 0.15,
            );
        }
        // A skiff in the moat.
        let a = 22.0 + 90.0 * q as f64;
        float(
            world,
            "skiff",
            dir(a) * ((EXCHANGE * 0.5 + MOAT_R) * 0.5),
            inward(a) + FRAC_PI_2,
        );
    }
}

/// Lamp standards on the rings: at the head of each flight of every great stair and along
/// the promenades.
fn ring_lamps(world: &mut World, sizes: &Sizes) {
    for k in 0..RINGS {
        let r = ring_r(k) + 1.1;
        for j in 0..8 {
            let stair = 45.0 * j as f64;
            let half = STAIR * 0.5 + 0.9 * 180.0 / PI / r;
            for side in [-1.0, 1.0] {
                post(
                    world,
                    sizes,
                    dir(stair + side * half) * r + DVec3::Y * ring_y(k),
                    inward(stair) - side * FRAC_PI_2,
                );
            }
            // One in the middle of the sector on every other ring.
            if k % 2 == 0 {
                let a = stair + 22.5;
                post(world, sizes, dir(a) * r + DVec3::Y * ring_y(k), inward(a));
            }
        }
    }
}

/// The four water gates in the Ward Wall and the Great South Gate in the bowl's wall, with
/// the wall carried on over it.
fn gates(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    if sizes.get("arena_gate").is_some() {
        for q in 0..4 {
            let a = 90.0 * q as f64;
            model(
                world,
                "arena_gate",
                // Its piers stand in the channel, so its foot is on the bed's kerb.
                dir(a) * (FLOOR_R + 0.7) + v(0.0, WATER - 0.3, 0.0),
                outward(a),
                1.0,
            );
        }
    }
    // The Great South Gate fills most of three runs of the bowl's wall; short runs close
    // the rest, and the wall is carried on over the gate.
    let rim = ring_r(RINGS);
    let height = ring_y(RINGS - 1) + 1.2;
    let face = rim + WALL * 0.5 - 0.35;
    let gap = rim * (1.5 * 360.0_f64 / 96.0).to_radians().tan();
    let mut over = 0.0;
    if let Some([w, h, d]) = sizes.get("south_gate") {
        let s = GATE / w;
        // Its front stands a little proud of the wall.
        model(
            world,
            "south_gate",
            dir(180.0) * (face + WALL * 0.5 + 1.4 - d * s * 0.5),
            outward(180.0),
            s,
        );
        over = h * s - 1.2;
    }
    let side = gap - GATE * 0.5 + 0.8;
    for e in [-1.0, 1.0] {
        kit(
            world,
            piece("bowl_wall", [side, height, WALL], 0, 25),
            dir(180.0) * face + dir(90.0) * (e * (gap - side * 0.5 + 0.2)),
            outward(180.0),
        );
    }
    kit(
        world,
        piece("bowl_wall", [GATE + 0.4, height - over, WALL], 0, 50),
        dir(180.0) * face + v(0.0, over, 0.0),
        outward(180.0),
    );
}

/// What hangs and stands about the city: banners on the Ward Wall and down the outside of
/// the bowl, and on the promenades awnings with tables under them and planters at the
/// balustrade.
fn dress(world: &mut World, sizes: &Sizes, houses: &[House]) {
    let v = DVec3::new;
    // The Ward Wall: a banner at every second pier, facing the floor.
    let wall_r = FLOOR_R + 0.7;
    for i in 0..64 {
        if i % 2 == 0 || matches!(i % 16, 1 | 15) {
            continue;
        }
        let a = 360.0 * (i as f64 + 0.5) / 64.0;
        kit(
            world,
            piece("arena_banner", [0.9, 2.3, 0.1], 0, (i as u32 % 4) * 25),
            dir(a) * (wall_r - 0.64) + v(0.0, FLOOR + 2.75, 0.0),
            inward(a),
        );
    }
    // Down the outside of the bowl: a great banner on every fourth pier, and one at either
    // side of the Great South Gate.
    let rim = ring_r(RINGS);
    let top = ring_y(RINGS - 1) + 1.2;
    for i in 0..96 {
        if i % 4 != 2 || (46..=49).contains(&i) {
            continue;
        }
        let a = 360.0 * (i as f64 + 0.5) / 96.0;
        kit(
            world,
            piece("arena_banner", [2.6, 13.0, 0.5], 0, (i as u32 % 5) * 25),
            dir(a) * (rim + WALL - 0.3) + v(0.0, top - 3.0, 0.0),
            outward(a),
        );
    }
    for e in [-1.0, 1.0] {
        kit(
            world,
            piece("arena_banner", [3.4, 19.0, 0.5], 0, 50),
            dir(180.0) * (rim + WALL - 0.3)
                + dir(90.0) * (e * (GATE * 0.5 + 3.4))
                + v(0.0, 44.0, 0.0),
            outward(180.0),
        );
    }
    // The promenades.
    for (n, h) in houses.iter().enumerate() {
        let n = n as i32;
        if h.name == "banner_tower" {
            continue;
        }
        let front = v(h.at.x, 0.0, h.at.z).length() - h.size[2] * 0.5;
        let edge = ring_r(h.ring);
        let y = DVec3::Y * ring_y(h.ring);
        let turn = |along: f64| h.bearing + (along / front).to_degrees();
        let eats = matches!(
            district(h.bearing, h.ring),
            District::Dining | District::Hotel | District::CanalQuay | District::Merchant
        );
        let room = front - edge;
        if eats && room > 3.6 && unit(n, h.ring, 31) < 0.6 {
            // An awning before the house, a table and two benches under it.
            let side = if hash(n, h.ring, 32).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            let along = side * h.size[0] * 0.2;
            let w = (h.size[0] * 0.5).clamp(2.6, 4.6);
            let gold = hash(n, h.ring, 33).is_multiple_of(5);
            let seed = 4 * (hash(n, h.ring, 34) % 6) + if gold { 2 } else { 0 };
            let a = turn(along);
            kit(
                world,
                piece("awning", [w, 2.9, 2.3], 0, seed),
                dir(a) * (front - 1.3) + y,
                inward(a),
            );
            kit(
                world,
                piece("table", [1.6, 0.8, 0.9], 0, seed),
                dir(a) * (front - 1.3) + y,
                inward(a),
            );
            for z in [-0.75, 0.75] {
                kit(
                    world,
                    piece("bench", [1.6, 0.5, 0.4], 0, seed),
                    dir(a) * (front - 1.3 + z) + y,
                    inward(a),
                );
            }
        }
        // A cypress at the end of a plot on the upper rings, more of them toward the rim.
        if h.ring >= 3 && sizes.has("cypress_planter") {
            let often = 0.12 + 0.11 * (h.ring - 3) as f64;
            for e in [-1.0, 1.0] {
                if unit(n * 2 + e as i32, h.ring, 41) > often {
                    continue;
                }
                let a = turn(e * (h.size[0] * 0.5 + 0.35));
                model(
                    world,
                    "cypress_planter",
                    dir(a) * (front - 0.9) + y,
                    unit(n, e as i32, 42) * TAU,
                    0.8 + 0.4 * unit(n, e as i32, 43),
                );
            }
        }
        // Planters at the balustrade, or at the water's edge mooring goods.
        if h.ring > 0 && sizes.has("planter_box") {
            for e in [-1.0, 1.0] {
                if unit(n * 2 + e as i32, h.ring, 35) < 0.4 {
                    continue;
                }
                let a = turn(e * h.size[0] * (0.2 + 0.2 * unit(n, e as i32, 36)));
                part_at(
                    world,
                    "planter_box",
                    dir(a) * (edge + 0.75) + y,
                    inward(a) + FRAC_PI_2,
                    1.0,
                );
            }
        } else if h.ring == 0 {
            let goods = ["cask", "crate_empty", "rice_sack", "basket", "handcart"];
            for e in [-1.0, 1.0] {
                let good = goods[hash(n, e as i32, 37) as usize % goods.len()];
                if !sizes.has(good) || unit(n, e as i32, 38) < 0.35 {
                    continue;
                }
                let a = turn(e * h.size[0] * 0.3);
                part_at(
                    world,
                    good,
                    dir(a) * (edge + 1.0 + unit(n, e as i32, 39)) + y,
                    unit(n, e as i32, 40) * TAU,
                    1.0,
                );
            }
        }
    }
}

/// The whole city.
/// What the households and shops leave on the promenades before their doors, and the yard
/// walls between neighbours. `ARENA_BARE` leaves the terraces as empty as they were.
fn street_life(world: &mut World, houses: &[House]) -> usize {
    if std::env::var("ARENA_BARE").is_ok() {
        return 0;
    }
    let plots: Vec<Plot> = houses
        .iter()
        .filter(|h| h.name != "banner_tower")
        .map(|h| Plot {
            at: h.at,
            yaw: inward(h.bearing),
            size: h.size,
        })
        .collect();
    // Nothing on the eight great stairs.
    let clear = |p: DVec3| {
        let bearing = (-p.x).atan2(p.z).to_degrees().rem_euclid(45.0);
        let r = p.x.hypot(p.z).max(1.0);
        bearing.min(45.0 - bearing) < STAIR * 0.5 + (1.6 / r).to_degrees()
    };
    let street = Street {
        style: Style::Stone,
        shops: 3,
        lines: 1,
        lane: 0.0,
        clear: &clear,
    };
    let living = Living {
        walls: 25,
        galleries: 0,
        roofs: 30,
        steps: 55,
        cover: Cover::Clay,
        neat: true,
        clear: &clear,
    };
    let mut placed =
        city_fill::fronts(world, &plots, &street) + city_fill::gaps(world, &plots, &street);
    // Along every promenade: benches against the balustrade, their backs to the view, about
    // one to nine metres of house front, and a string of lanterns across at the corner of
    // every second house (at both corners of a broad one).
    for (n, h) in houses.iter().enumerate() {
        if h.name == "banner_tower" {
            continue;
        }
        let n = n as i32;
        let front = DVec3::new(h.at.x, 0.0, h.at.z).length() - h.size[2] * 0.5;
        let edge = ring_r(h.ring);
        if front - edge < 3.2 {
            continue;
        }
        let y = DVec3::Y * ring_y(h.ring);
        let turn = |along: f64| h.bearing + (along / front).to_degrees();
        let wide = h.size[0];
        let seats = ((wide / 9.0).round() as i32).max(1);
        for k in 0..seats {
            if h.ring == 0 || unit(n * 8 + k, h.ring, 71) > 0.65 {
                continue;
            }
            // (Between the planters, which stand a fifth to two fifths of the way out.)
            let along = wide * ((k as f64 + 0.5) / seats as f64 - 0.5) * 0.9;
            let a = turn(if seats == 1 { 0.0 } else { along });
            let at = dir(a) * (edge + 0.85) + y;
            if !clear(at) {
                placed += city_fill::thing(
                    world,
                    Style::Stone,
                    "bench",
                    [1.6, 0.5, 0.4],
                    0,
                    at,
                    outward(a),
                    n as u32,
                );
            }
        }
        let ends: &[f64] = if wide > 14.0 { &[-1.0, 1.0] } else { &[-1.0] };
        for e in ends {
            if wide <= 14.0 && !hash(n, h.ring, 72).is_multiple_of(2) {
                continue;
            }
            let a = turn(e * (wide * 0.5 - 0.6));
            let from = dir(a) * (front - 0.3) + y;
            let to = dir(a) * (edge + 0.45) + y;
            // Where the two close views stand (612, 613) no lantern hangs before the lens.
            let stands = [(100.0, 1), (296.0, 5)];
            let near = stands.iter().any(|&(b, k)| {
                h.ring == k
                    && (dir(b) * (ring_r(k) + 1.0) - dir(a) * (ring_r(k) + 1.0)).length() < 7.0
            });
            if !near && !clear(from) && !clear(to) {
                placed += city_fill::strung(world, Style::Stone, from, to, false, n as u32);
            }
        }
    }
    let lived = city_fill::lived_in(world, &plots, &living);
    engine::core::log::info!("arena: {lived}");
    placed
}

fn build(world: &mut World) -> Vec<House> {
    let v = DVec3::new;
    let sizes = Sizes::load(world);
    use engine::render::MaterialPreset;
    // The steppe the bowl stands on, and the canal's bed of pale stone.
    ground(
        world,
        "Steppe",
        v(0.0, 0.0, 0.0),
        [2600.0, 2600.0],
        StandardMaterial::preset(MaterialPreset::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0xd2c08e),
    );
    // The Black Track: the road of dark cinders that comes up from the south to the gate.
    ground(
        world,
        "Black Track",
        dir(180.0) * (ring_r(RINGS) + WALL + 500.0) + v(0.0, 0.04, 0.0),
        [11.0, 1000.0],
        StandardMaterial::preset(MaterialPreset::Gravel)
            .with_triplanar_world()
            .with_tint_hex(0x4a443e),
    );
    ground(
        world,
        "Canal bed",
        v(0.0, 0.03, 0.0),
        [(RING_0 * 2.0 + 2.0) as f32; 2],
        StandardMaterial::preset(MaterialPreset::Concrete)
            .with_triplanar_world()
            .with_tint_hex(0xd8ceb4),
    );
    water(
        world,
        "Ring Canal",
        v(0.0, WATER, 0.0),
        (RING_0 - 0.1) as f32,
    );
    floor(world);
    bowl(world);
    let houses = town(world, &sizes);
    market(world, &sizes);
    boats(world, &sizes);
    ring_lamps(world, &sizes);
    gates(world, &sizes);
    dress(world, &sizes, &houses);
    let life = street_life(world, &houses);
    engine::core::log::info!("arena: {life} things on the promenades");
    let mut kinds: HashMap<&str, u32> = HashMap::new();
    for h in &houses {
        *kinds.entry(h.name).or_default() += 1;
    }
    let mut list: Vec<_> = kinds.into_iter().collect();
    list.sort();
    engine::core::log::info!("arena: {} buildings: {list:?}", houses.len());
    engine::core::log::info!(
        "arena: {} different houses of parts",
        DESIGNS.lock().unwrap().len()
    );
    if let Some(h) = houses.iter().max_by(|a, b| a.size[1].total_cmp(&b.size[1])) {
        engine::core::log::info!(
            "arena: the tallest is a {} on ring {} at bearing {:.0}, {:.1} m to its top at {:.1} m",
            h.name,
            h.ring,
            h.bearing,
            h.size[1],
            h.at.y + h.size[1]
        );
    }
    houses
}

/// `--script arena_city`: the views by day (600 to 611) and at dusk (620 to 631). `ARENA_ONLY`
/// ("600,623") picks some, `ARENA_WAIT` the frames each settles for, `ARENA_DAY` and
/// `ARENA_DUSK` the hours (hundredths), `ARENA_EV` / `ARENA_DUSK_EV` stops from the meter
/// (tenths).
pub fn city(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: i32| -> i32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let wait = env("ARENA_WAIT", 30) as u32;
    let day = env("ARENA_DAY", 1450) as f32 / 100.0;
    let dusk = env("ARENA_DUSK", 1860) as f32 / 100.0;
    let day_ev = env("ARENA_EV", 0) as f32 / 10.0;
    let dusk_ev = env("ARENA_DUSK_EV", -5) as f32 / 10.0;
    let haze = env("ARENA_HAZE", 30) as f32 * 1e-6;
    let only = std::env::var("ARENA_ONLY").unwrap_or_default();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "arena-city".into();
            editor.grid = false;
            editor.icons = false;
            world.resource_mut::<FogSettings>().density = haze;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.25;
            }
            if let Some(mut settings) = world.get_resource_mut::<RenderSettings>() {
                settings.ground_from_view = true;
            }
            let houses = build(world);
            // `ARENA_PEOPLE` (homes in a hundred lived in): its townsfolk.
            crate::city_people::arena::people(world, &houses);
        })),
        Step::Wait(3),
    ];
    // With people, the world plays for `ARENA_SETTLE` seconds (240) before the pictures, so
    // they are about their day.
    if crate::city_people::share("ARENA_PEOPLE") > 0 {
        let away = dir(0.0) * 900.0 + v(0.0, 3.0, 0.0);
        let settle_s = env("ARENA_SETTLE", 240) as u32;
        crate::city_people::settle(&mut steps, "arena", day, settle_s, away);
    }
    let rim_y = ring_y(RINGS - 1);
    // The views: lens, eye, where it looks, frames to settle, and the name.
    let views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        // The whole bowl from high over the south, as the plan has it.
        (
            30.0,
            dir(180.0) * 440.0 + v(0.0, 360.0, 0.0),
            dir(180.0) * 14.0 + v(0.0, 26.0, 0.0),
            wait * 3,
            "arena_city_from_the_south",
        ),
        // As the city's picture has it: the floor below and the tiers beyond, from a first
        // floor balcony on the third ring, beside a great stair.
        (
            64.0,
            dir(229.6) * (ring_r(2) + 1.0) + v(0.0, ring_y(2) + 3.5, 0.0),
            dir(45.0) * 30.0 + v(0.0, 9.0, 0.0),
            wait,
            "the_floor_from_a_merchant_balcony",
        ),
        // On the floor, among the stalls, the Exchange ahead.
        (
            58.0,
            dir(225.0) * 30.0 + dir(135.0) * 1.5 + v(0.0, FLOOR + 1.7, 0.0),
            v(0.0, FLOOR + 5.0, 0.0),
            wait,
            "the_market_and_the_grand_exchange",
        ),
        // From a boat on the Ring Canal.
        (
            60.0,
            dir(30.0) * 66.3 + v(0.0, WATER + 1.1, 0.0),
            dir(58.0) * 67.5 + v(0.0, 6.0, 0.0),
            wait,
            "the_ring_canal",
        ),
        // A promenade of the Hotel Terraces.
        (
            58.0,
            dir(8.0) * (ring_r(2) + 0.95) + v(0.0, ring_y(2) + 1.75, 0.0),
            dir(27.0) * (ring_r(2) + 2.4) + v(0.0, ring_y(2) + 2.8, 0.0),
            wait,
            "a_promenade_of_the_hotel_terraces",
        ),
        // The north water gate from the floor, the great stair of the Hotel Terraces beyond.
        (
            55.0,
            dir(0.0) * (FLOOR_R - 8.0) + dir(90.0) * 1.2 + v(0.0, FLOOR + 1.7, 0.0),
            dir(0.0) * ring_r(4) + v(0.0, ring_y(3), 0.0),
            wait,
            "the_north_gate_and_the_great_stair",
        ),
        // From the rim, down across the bowl.
        (
            56.0,
            dir(184.6) * (ring_r(8) + 1.0) + v(0.0, rim_y + 3.5, 0.0),
            dir(4.0) * 40.0 + v(0.0, 10.0, 0.0),
            wait * 2,
            "the_bowl_from_the_high_rim",
        ),
        // The bowl on the steppe, from the caravan fields.
        (
            40.0,
            dir(199.0) * 430.0 + v(0.0, 6.0, 0.0),
            v(0.0, 40.0, 0.0),
            wait * 2,
            "the_bowl_on_the_steppe",
        ),
        // Straight down, north up, to set beside the plan.
        (
            30.0,
            dir(180.0) * 0.5 + v(0.0, 800.0, 0.0),
            v(0.0, 0.0, 0.0),
            wait * 3,
            "arena_city_from_above",
        ),
        // The Great South Gate from the road.
        (
            52.0,
            dir(187.0) * (ring_r(RINGS) + 78.0) + v(0.0, 1.8, 0.0),
            dir(180.0) * ring_r(RINGS) + v(0.0, 24.0, 0.0),
            wait,
            "the_great_south_gate",
        ),
        // A water gate in the Ward Wall, from the floor.
        (
            55.0,
            dir(74.0) * 47.0 + v(0.0, FLOOR + 1.7, 0.0),
            dir(90.0) * (FLOOR_R + 2.0) + v(0.0, FLOOR + 4.0, 0.0),
            wait,
            "a_water_gate_in_the_ward_wall",
        ),
        // The High Rim: lodges and gardens above everything.
        (
            58.0,
            dir(52.0) * (ring_r(8) + 0.95) + v(0.0, rim_y + 1.75, 0.0),
            dir(68.0) * (ring_r(8) + 2.2) + v(0.0, rim_y + 2.6, 0.0),
            wait,
            "the_high_rim",
        ),
        // Along a promenade of the first ring, at a walker's height.
        (
            52.0,
            dir(100.0) * (ring_r(1) + 1.3) + v(0.0, ring_y(1) + 1.7, 0.0),
            dir(117.0) * (ring_r(1) + 3.2) + v(0.0, ring_y(1) + 1.7, 0.0),
            wait,
            "along_a_promenade_of_the_first_ring",
        ),
        // House fronts on the fifth ring, from its parapet.
        (
            50.0,
            dir(296.0) * (ring_r(5) + 0.8) + v(0.0, ring_y(5) + 1.75, 0.0),
            dir(305.0) * (ring_r(5) + 5.0) + v(0.0, ring_y(5) + 2.4, 0.0),
            wait,
            "house_fronts_on_the_fifth_ring",
        ),
    ];
    // Close looks at the kit's pieces, for checking them (`ARENA_ONLY=640,...`).
    let checks: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        (
            50.0,
            dir(225.0) * 30.0 + v(0.0, FLOOR + 9.0, 0.0),
            dir(225.0) * 29.0 + v(0.0, FLOOR, 0.0),
            wait,
            "check_paving_from_above",
        ),
        (
            55.0,
            dir(60.0) * (ring_r(2) + 1.5) + v(0.0, ring_y(2) + 1.7, 0.0),
            dir(47.0) * (ring_r(2) + 5.0) + v(0.0, ring_y(2) + 1.0, 0.0),
            wait,
            "check_a_great_stair",
        ),
        (
            55.0,
            dir(100.0) * 52.0 + v(0.0, FLOOR + 1.7, 0.0),
            dir(112.0) * 62.0 + v(0.0, FLOOR + 2.6, 0.0),
            wait,
            "check_the_ward_wall",
        ),
        (
            55.0,
            dir(84.0) * 30.0 + v(0.0, FLOOR + 1.7, 0.0),
            dir(90.0) * 24.0 + v(0.0, FLOOR + 0.6, 0.0),
            wait,
            "check_a_bridge",
        ),
        (
            50.0,
            dir(140.0) * (ring_r(RINGS) + 55.0) + v(0.0, 1.7, 0.0),
            dir(150.0) * ring_r(RINGS) + v(0.0, 20.0, 0.0),
            wait,
            "check_the_bowl_wall",
        ),
        (
            55.0,
            dir(250.0) * 28.0 + v(0.0, FLOOR + 1.7, 0.0),
            dir(225.0) * 38.0 + v(0.0, FLOOR + 0.8, 0.0),
            wait,
            "check_a_stage",
        ),
    ];
    let first = views.len();
    let views: Vec<_> = views.into_iter().chain(checks).collect();
    for (pass, hour, compensation) in [(0u32, day, day_ev), (1, dusk, dusk_ev)] {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            if k >= first && (pass > 0 || only.is_empty()) {
                continue;
            }
            let number = if k >= first {
                640 + (k - first) as u32
            } else {
                600 + pass * 20 + k as u32
            };
            if !only.is_empty() && !only.split(',').any(|n| n.trim().parse() == Ok(number)) {
                continue;
            }
            let far = from.y > 100.0 || from.length() > 400.0;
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
                        // A far view keeps its depth for the city, but never clips the
                        // ground at the camera's own feet.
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

/// `--script arena_models`: every generated model of the city this machine has, in a row on
/// paving, each from the front quarter. `ARENA_MODELS` ("grand_hotel,banner_tower") picks
/// some.
pub fn models(dir_out: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let pick = std::env::var("ARENA_MODELS").unwrap_or_default();
    let root = PathBuf::from("assets").join(PARTS).join("parts");
    let text = std::fs::read_to_string(root.join("sizes.txt")).unwrap_or_default();
    let mut row: Vec<(String, f64, [f64; 3])> = Vec::new();
    let mut x = 0.0;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(name) = words.next() else {
            continue;
        };
        let size: Vec<f64> = words.filter_map(|w| w.parse().ok()).collect();
        if size.len() != 3
            || !root.join(format!("{name}.glb")).exists()
            || !pick.is_empty() && !pick.split(',').any(|p| p.trim() == name)
        {
            continue;
        }
        x += size[0] * 0.5;
        row.push((name.to_string(), x, [size[0], size[1], size[2]]));
        x += size[0] * 0.5 + 14.0;
    }
    let placed = row.clone();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.grid = false;
            editor.icons = false;
            use engine::render::MaterialPreset;
            ground(
                world,
                "Paving",
                v(0.0, 0.0, 0.0),
                [3000.0, 3000.0],
                StandardMaterial::preset(MaterialPreset::Concrete)
                    .with_triplanar_world()
                    .with_tint_hex(0xcfc2a8),
            );
            for (name, x, _) in &placed {
                model(world, name, v(*x, 0.0, 0.0), 0.0, 1.0);
                part_at(world, "crate_empty", v(*x, 0.0, 9.0), 0.4, 1.0);
            }
            hold_hour(world, 15.0);
        })),
        Step::Wait(3),
    ];
    for (k, (name, x, [w, h, d])) in row.iter().enumerate() {
        let reach = w.max(*h).max(*d) * 1.45 + 5.0;
        for (view, bearing) in [("front", 28.0_f64), ("back", 208.0)] {
            let a = bearing.to_radians();
            steps.push(Step::Camera(
                v(*x + a.sin() * reach, h * 0.55, a.cos() * reach),
                v(*x, h * 0.45, 0.0),
            ));
            steps.push(Step::Wait(24));
            steps.push(Step::Shot(Box::leak(
                format!("{}_{name}_{view}", 660 + k).into_boxed_str(),
            )));
        }
    }
    ShotScript::new(dir_out, steps)
}
