//! `--script vantress_city`: Vantress laid out after its picture
//! (`wiki/src/images/cities/vantress.jpg`), as a city people live in, and
//! `--script vantress_models`: the generated models it is built from, one by one.
//!
//! The decks are the kit's rafts, a raft to a letter of `MAP`, close enough to step from one
//! to the next: nine district islands with ragged outlines in open swamp water. Everything
//! that stands on them is a generated model from `assets/fetched/city/vantress/parts`
//! (`sizes.txt` there lists each one's width, height and depth): whole weathered houses in
//! rows along the lanes, no two rafts alike, the landmarks where the picture has them, the
//! market round the statue, goods before the doors, boats made fast along the quays and
//! swamp cypresses round the edge. A model this machine lacks is left out.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::house;
use engine_kit::pieces::{
    crossings as spans, garden as beds, landmarks, layers, rain, street, sump as mats,
    water as rafts,
};
use engine_kit::{KitPiece, Style};
use engine_npc::populace::{
    PieceKind, PlanHouse, PlanPiece, PlanStall, PlanYard, TownPlan, Use as Kind, Walk as Floor,
    door, on_walk,
};
use engine_npc::trades::MARKET_ROOM;
use engine_water::{OutfallMouth, Waste, WaterOutfall};

use crate::shots::{ShotScript, Step};
use crate::shots_kit::{self, hold_hour, lake, viewport_only};
use crate::shots_vantress::hash as roll_of;
use crate::vantress_eaves::{EAVES, Hook};
use crate::vantress_houses::{self as parted, Made};
use crate::vantress_roofs::{CELLS, ROOFS};

mod aloft;
mod galleries;
mod waterfront;

use galleries::rope_line;

const L: Style = Style::Lacquer;
/// A raft's deck, east to west and north to south: wider than it is deep, so the rows of
/// houses stand close with a lane between.
const RAFT: (f64, f64) = (12.0, 9.6);
/// A raft and the hand's width of water to the next, east and south.
const PITCH: (f64, f64) = (RAFT.0 + 0.12, RAFT.1 + 0.12);
/// A deck's height over the water.
const DECK: f64 = 0.6;
/// Where the generated models are, from the engine's folder.
const PARTS: &str = "assets/fetched/city/vantress/parts";

/// The city, north at the top: a letter is a 12 m raft of that ward, a dot open water.
/// T the pagoda quarter, A Argent Heights, R Rainworks, L the Lantern Ward, K Knot Square,
/// F Fossil Reach, W the Raftworks, P the Dockside Prison's island, Y Reedwalk Yards.
const MAP: [&str; 23] = [
    "...........................",
    "..TTT...AAAAAAA....RRRR....",
    ".TTTTT.AAAAAAAAA..RRRRRR...",
    ".TTTTT.AAAAAAAAA..RRRRRR...",
    ".TTTTT.AAAAAAAAA..RRRRRR...",
    "..TTT...AAAAAAA...RRRRR....",
    "...........................",
    ".LLLLLLL...KKKKK...FFFFF...",
    "LLLLLLLLL.KKKKKKK.FFFFFF...",
    "LLLLLLLLL.KKKKKKK.FFFFFFF..",
    "LLLLLLLLL.KKKKKKK.FFFFFFF..",
    "LLLLLLLLL.KKKKKKK.FFFFFF...",
    "LLLLLLLLL.KKKKKKK.FFFFFF...",
    ".LLLLLLL..KKKKKKK..FFFFF...",
    "..LLLLL....KKKKK...........",
    "...........................",
    ".WWWWW....PPPP....YYYYYYY..",
    "WWWWWWW..PPPPPP..YYYYYYYY..",
    "WWWWWWW..PPPPPP..YYYYYYYY..",
    "WWWWWWW..PPPPPP..YYYYYYYY..",
    ".WWWWW....PPPP....YYYYYY...",
    "..WWW..............YYYY....",
    "...........................",
];
/// A ward the Build tool stamps (`stamp_ward`): while one is set the builders read its map
/// instead of the city's, measure from its first raft and roll their dice with its seed.
#[derive(Clone)]
struct Ward {
    rows: Vec<Vec<u8>>,
    /// The first raft's middle at the water's level.
    origin: DVec3,
    seed: i32,
}

thread_local! {
    static WARD: std::cell::RefCell<Option<Ward>> = const { std::cell::RefCell::new(None) };
}

/// Whether a ward is being stamped: then the city's landmarks, square and bridge routes are
/// not on the map.
fn stamping() -> bool {
    WARD.with(|w| w.borrow().is_some())
}

/// The water's level under what is being built.
fn water_y() -> f64 {
    WARD.with(|w| w.borrow().as_ref().map_or(0.0, |w| w.origin.y))
}

/// A raft's own dice: the same for a raft of the city every time, and a ward's seed's own.
fn hash(i: i32, j: i32, salt: u32) -> u32 {
    let seed = WARD.with(|w| w.borrow().as_ref().map_or(0, |w| w.seed));
    roll_of(
        i.wrapping_add(seed),
        j.wrapping_add(seed.wrapping_mul(7)),
        salt,
    )
}

/// The raft the world is measured from: the statue's.
const MID: (i32, i32) = (13, 11);
/// A block of rafts on the map: its first raft's column and row, then its last's.
type Rafts = (i32, i32, i32, i32);

/// Knot Square's open plaza: the statue stands in its middle.
const SQUARE: Rafts = (12, 10, 14, 12);
/// The Rainworks' cistern yard.
const TANKS: Rafts = (21, 2, 22, 3);

/// The landmarks: a model, the rafts it stands on, the quarter turns of its front (0 south,
/// 1 east, 2 north, 3 west) and its scale.
const LANDMARKS: &[(&str, Rafts, u8, f32)] = &[
    ("gilded_ledger", (12, 8, 14, 9), 0, 1.0),
    ("hall_of_seals", (15, 10, 15, 12), 3, 1.0),
    ("tavern", (11, 10, 11, 11), 1, 1.0),
    ("pagoda", (2, 2, 2, 3), 0, 1.0),
    ("theatre_tent", (3, 2, 4, 3), 0, 1.0),
    ("prison", (11, 17, 12, 19), 0, 1.0),
    // (The great winch and the divers' bell are as big as houses there.)
    ("winch_drum", (3, 18, 3, 18), 0, 1.7),
    ("bell_crane", (24, 9, 24, 10), 1, 1.5),
    // The Fossil Exchange is the biggest hall of its ward.
    ("warehouse", (21, 9, 22, 10), 0, 1.3),
];

/// Width, height and depth in metres of every generated model this machine has.
#[derive(Default, Clone)]
struct Sizes(HashMap<String, [f64; 3]>);

impl Sizes {
    fn load() -> Self {
        Self::at(std::path::Path::new(PARTS))
    }

    /// The sizes of the models in the folder `dir`.
    fn at(dir: &std::path::Path) -> Self {
        let text = std::fs::read_to_string(dir.join("sizes.txt")).unwrap_or_default();
        let mut map = HashMap::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(name) = words.next() else {
                continue;
            };
            let size: Vec<f64> = words.filter_map(|w| w.parse().ok()).collect();
            if size.len() == 3 && dir.join(format!("{name}.glb")).exists() {
                map.insert(name.to_string(), [size[0], size[1], size[2]]);
            }
        }
        let sizes = Self(map);
        MODELS.with(|m| *m.borrow_mut() = sizes.clone());
        sizes
    }

    fn get(&self, name: &str) -> Option<[f64; 3]> {
        self.0.get(name).copied()
    }
}

fn cell(i: i32, j: i32) -> u8 {
    if i < 0 || j < 0 {
        return b'.';
    }
    let stamped = WARD.with(|w| {
        w.borrow().as_ref().map(|w| {
            w.rows
                .get(j as usize)
                .and_then(|row| row.get(i as usize))
                .copied()
                .unwrap_or(b'.')
        })
    });
    if let Some(letter) = stamped {
        return letter;
    }
    MAP.get(j as usize)
        .and_then(|row| row.as_bytes().get(i as usize))
        .copied()
        .unwrap_or(b'.')
}

fn within(r: Rafts, i: i32, j: i32) -> bool {
    // (The named blocks are the city's: a stamped ward has none.)
    !stamping() && (r.0..=r.2).contains(&i) && (r.1..=r.3).contains(&j)
}

fn landmark(i: i32, j: i32) -> Option<usize> {
    LANDMARKS.iter().position(|l| within(l.1, i, j))
}

/// The rafts the picture names, and the bridge routes' rafts: always there.
fn named(i: i32, j: i32) -> bool {
    // (A stamped ward is built as it is drawn: every raft of it is there.)
    stamping()
        || i == MID.0
        || j == MID.1
        || landmark(i, j).is_some()
        || within(SQUARE, i, j)
        || within(TANKS, i, j)
}

/// A raft floats at (`i`, `j`): the map's letter, less one edge raft in six (a ragged
/// outline) and one inner raft in thirty (a basin).
fn present(i: i32, j: i32) -> bool {
    if cell(i, j) == b'.' {
        return false;
    }
    if named(i, j) {
        return true;
    }
    let edge = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .any(|(a, b)| cell(i + a, j + b) == b'.');
    let roll = hash(i, j, 21) % 100;
    if edge { roll >= 16 } else { roll >= 3 }
}

/// A number from 0 to 1 that is this raft's own.
fn unit(i: i32, j: i32, salt: u32) -> f64 {
    (hash(i, j, salt) % 10_000) as f64 / 10_000.0
}

/// The middle of a raft's deck.
fn centre(i: i32, j: i32) -> DVec3 {
    let origin = WARD.with(|w| w.borrow().as_ref().map(|w| w.origin));
    if let Some(origin) = origin {
        return origin + DVec3::new(i as f64 * PITCH.0, DECK, j as f64 * PITCH.1);
    }
    DVec3::new(
        (i - MID.0) as f64 * PITCH.0,
        DECK,
        (j - MID.1) as f64 * PITCH.1,
    )
}

/// The raft a point lies on or over: `centre` the other way round.
fn raft_at(p: DVec3) -> (i32, i32) {
    let first = centre(0, 0);
    (
        ((p.x - first.x) / PITCH.0).round() as i32,
        ((p.z - first.z) / PITCH.1).round() as i32,
    )
}

/// A point of a raft's own frame (x along its row, z toward its front, the origin in the
/// middle of the deck) in the world, for a raft at `c` turned `turns` quarters.
fn local(c: DVec3, turns: u8, p: DVec3) -> DVec3 {
    c + DQuat::from_rotation_y(turns as f64 * FRAC_PI_2) * p
}

/// The houses a ward builds, the likelier ones named more than once.
fn houses_of(letter: u8) -> &'static [&'static str] {
    match letter {
        b'A' => &["mansion", "villa", "town_house", "mansion", "villa"],
        b'K' => &[
            "shop_house",
            "lodging_house",
            "tenement",
            "town_house",
            "row_houses",
            "house_narrow",
            "shop_house",
        ],
        b'R' => &[
            "workshop",
            "warehouse",
            "workshop",
            "house_crooked",
            "row_houses",
            "house_narrow",
        ],
        b'F' => &[
            "workshop",
            "warehouse",
            "shop_house",
            "tenement",
            "house_narrow",
            "house_crooked",
        ],
        b'W' | b'P' => &[
            "warehouse",
            "workshop",
            "fisher_hut",
            "house_crooked",
            "workshop",
        ],
        b'Y' => &[
            "fisher_hut",
            "house_crooked",
            "workshop",
            "house_narrow",
            "fisher_hut",
        ],
        _ => &[
            "house_crooked",
            "house_narrow",
            "tenement",
            "row_houses",
            "lodging_house",
            "shop_house",
            "fisher_hut",
            "house_crooked",
            "house_narrow",
        ],
    }
}

/// What any ward builds where it has none of its own models yet.
const COMMON: &[&str] = &[
    "house_crooked",
    "house_narrow",
    "tenement",
    "workshop",
    "row_houses",
    "fisher_hut",
    "shop_house",
];

/// How many of a ward's rafts in a hundred are open yards.
fn yards_of(i: i32, j: i32) -> u32 {
    if parted::there() {
        // (A city of parts is built up: what is open is a yard that something is done in.)
        return match cell(i, j) {
            b'Y' if !stamping() && i >= 22 => 62,
            b'Y' if stamping() => 40,
            b'P' => 20,
            b'W' => 26,
            b'F' => 14,
            b'Y' => 9,
            b'A' | b'R' => 10,
            _ => 5,
        };
    }
    match cell(i, j) {
        // Reedwalk dries its hides on its east side, downwind of its houses.
        b'Y' if !stamping() && i >= 22 => 74,
        b'Y' if stamping() => 45,
        b'Y' => 9,
        b'W' => 26,
        b'P' => 40,
        b'F' => 14,
        b'A' | b'R' => 10,
        _ => 5,
    }
}

/// Goods a ward leaves about its decks.
fn goods(letter: u8) -> &'static [&'static str] {
    match letter {
        b'A' => &["planter_box", "rain_jar", "planter_box", "cask"],
        b'R' => &["rain_jar", "rain_jar", "cask", "crate_empty"],
        b'K' => &["crate_empty", "basket", "rice_sack", "cask", "handcart"],
        b'F' => &["crate_empty", "cask", "basket", "chain_winch"],
        b'W' | b'P' => &[
            "cask",
            "crate_empty",
            "chain_winch",
            "rice_sack",
            "handcart",
        ],
        b'Y' => &["basket", "basket", "planter_box", "rice_sack", "handcart"],
        _ => &[
            "basket",
            "crate_empty",
            "rain_jar",
            "rice_sack",
            "planter_box",
        ],
    }
}

/// One of a ward's goods on the deck at `at`: a basket has its fish or eels, a crate its
/// lotus roots and a handcart its greens, most of the time.
fn good(world: &mut World, letter: u8, at: DVec3, h: u32) {
    let v = DVec3::new;
    let list = goods(letter);
    let name = list[(h % list.len() as u32) as usize];
    let yaw = ((h >> 8) % 628) as f64 / 100.0;
    part(world, name, at, yaw, 1.0);
    match name {
        "basket" if h & 0x1_0000 == 0 => {
            let heap = if h & 0x2_0000 == 0 { "fish" } else { "eels" };
            part(world, heap, at + v(0.0, 0.25, 0.0), yaw + 0.4, 0.9);
        }
        "crate_empty" if h & 0x4_0000 == 0 => {
            part(world, "lotus_roots", at + v(0.0, 0.17, 0.0), yaw + 0.4, 0.8);
        }
        "handcart" => {
            let (s, c) = yaw.sin_cos();
            part(
                world,
                "greens",
                at + v(c * 0.3, 0.69, -s * 0.3),
                yaw + 0.3,
                1.0,
            );
        }
        _ => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// Houses in a row along the back of the deck, a lane before their doors.
    Row,
    /// An open working yard, a garden or a few stalls.
    Yard,
    /// Knot Square's plaza.
    Square,
    /// The Rainworks' cisterns.
    Tanks,
    /// Under a landmark.
    Landmark,
}

fn use_of(sizes: &Sizes, i: i32, j: i32) -> Use {
    if within(SQUARE, i, j) {
        return Use::Square;
    }
    if within(TANKS, i, j) {
        return Use::Tanks;
    }
    if let Some(k) = landmark(i, j) {
        // Until its model is here, its rafts are built on like their neighbours.
        if sizes.get(LANDMARKS[k].0).is_some() {
            return Use::Landmark;
        }
    }
    // (The great winch hauls over open decks: nothing stands between it and the water.)
    let slipway = !stamping() && matches!((i, j), (2 | 3, 19));
    if garden(i, j) || slipway || hash(i, j, 31) % 100 < yards_of(i, j) {
        Use::Yard
    } else {
        Use::Row
    }
}

/// Argent Heights is laid out in rows of mansions with a row of gardens before each: its
/// even rows are the gardens.
fn garden(i: i32, j: i32) -> bool {
    cell(i, j) == b'A' && j % 2 == 0
}

/// The way a raft's houses face, in quarter turns: onto the square beside it, else onto the
/// water where it lies on an edge (south before the other sides), else mostly south, so the
/// lanes run east and west with a side lane here and there.
fn facing(i: i32, j: i32) -> u8 {
    if cell(i, j) == b'A' {
        return 0;
    }
    // (No raft of a stamped ward is at these: nothing stands off the map's edge.)
    let (i0, j0, i1, j1) = if stamping() { (-9, -9, -9, -9) } else { SQUARE };
    if (i0..=i1).contains(&i) && j == j1 + 1 {
        return 2;
    }
    if (i0..=i1).contains(&i) && j == j0 - 1 {
        return 0;
    }
    if (j0..=j1).contains(&j) && i == i0 - 1 {
        return 1;
    }
    if (j0..=j1).contains(&j) && i == i1 + 1 {
        return 3;
    }
    let roll = hash(i, j, 41) % 100;
    let open = |di: i32, dj: i32| !present(i + di, j + dj);
    if open(0, 1) && roll < 80 {
        return 0;
    }
    let sides: Vec<u8> = [(1, 0, 1u8), (-1, 0, 3), (0, -1, 2)]
        .into_iter()
        .filter(|&(di, dj, _)| open(di, dj))
        .map(|(_, _, turns)| turns)
        .collect();
    if !sides.is_empty() && roll < 85 {
        return sides[(roll as usize) % sides.len()];
    }
    match roll {
        0..=71 => 0,
        72..=85 => 1,
        _ => 3,
    }
}

/// Weather and paint: the tints (times the albedo) that the houses of one model come in, so a
/// ward built of a dozen models is not of a dozen colours. Soot, a warm wash, a cool one, tar,
/// ochre, algae.
const TINTS: [[f32; 3]; 11] = [
    [1.0, 1.0, 1.0],
    [0.8, 0.79, 0.78],
    [1.06, 0.98, 0.88],
    [0.88, 0.94, 1.0],
    [0.66, 0.65, 0.64],
    [0.96, 0.88, 0.76],
    [0.82, 0.9, 0.82],
    // The cypresses' four: a leaf reflects far less than the generated colour map has it,
    // and in sun from above the crowns came out pale as frost.
    [0.62, 0.74, 0.56],
    [0.54, 0.66, 0.5],
    [0.7, 0.8, 0.62],
    [0.58, 0.64, 0.56],
];

/// Tints the model under `root` with `TINTS[k]`: a tinted copy of each of its materials,
/// shared by every model of that kind and tint (the meshes stay shared as they are).
fn tint(world: &mut World, root: Entity, k: usize) {
    let k = k % TINTS.len();
    // (A tint is a copy of a material that a saved scene could not name: the models of a
    // ward stamped in the Build tool keep their own.)
    if k == 0 || stamping() {
        return;
    }
    let rgb = TINTS[k];
    let mut stack = vec![root];
    let mut drawn = Vec::new();
    while let Some(e) = stack.pop() {
        if let Some(children) = world.get::<Children>(e) {
            stack.extend(children.iter());
        }
        if let Some(r) = world.get::<MeshRenderer>(e) {
            drawn.push((e, r.material.clone()));
        }
    }
    for (e, material) in drawn {
        let mut all = world.resource_mut::<Assets<StandardMaterial>>();
        let (key, base) = match &material {
            MaterialRef::Asset(key) => (format!("{key}@tint{k}"), all.by_key(key)),
            MaterialRef::Handle(h) => (format!("vantress/tint/{}/{k}", h.index()), Some(*h)),
            MaterialRef::Inline(_) => continue,
        };
        let Some(mut made) = base.and_then(|h| all.get(h).cloned()) else {
            engine::core::log::warn!("vantress: no material to tint for {key}");
            continue;
        };
        let tinted = all.get_or_insert_keyed(&key, || {
            for (c, by) in made.base_color.iter_mut().zip(rgb) {
                *c *= by;
            }
            made
        });
        if let Some(mut r) = world.get_mut::<MeshRenderer>(e) {
            r.material = MaterialRef::Handle(tinted);
        }
    }
}

/// A house that stands in the city: the middle of its foot, half its greatest width and
/// its height; the way its row runs, and half its width along the row and from back to
/// front.
struct House {
    name: &'static str,
    /// The raft it stands on, or off, on a stage of its own.
    raft: (i32, i32),
    at: DVec3,
    yaw: f64,
    scale: f64,
    r: f64,
    h: f64,
    along: DVec3,
    half: (f64, f64),
    /// The bamboo scaffold up its back, if it has one: the middle of its foot at the wall,
    /// the level way out from the wall, half its length and how high it goes.
    scaffold: Option<(DVec3, DVec3, f64, f64)>,
    /// What it is made of, where it is merged out of parts and not a model.
    made: Option<Made>,
}

/// Where each house model's chimney ends, in the model's own meters (x, y, z; +z its front):
/// the highest small top of its mesh (found by `city-models/chimneys.py`).
const CHIMNEYS: &[(&str, [f64; 3])] = &[
    ("house_crooked", [0.4, 8.5, -2.2]),
    ("house_narrow", [0.9, 10.0, -1.7]),
    ("lodging_house", [3.0, 13.9, 0.4]),
    ("mansion", [-4.0, 15.4, 2.4]),
    ("row_houses", [-3.9, 11.1, -2.4]),
    ("shop_house", [2.6, 10.0, 0.1]),
    ("tavern", [1.2, 10.9, -3.9]),
    ("tenement", [2.5, 13.0, 0.3]),
    ("town_house", [3.4, 13.0, 0.2]),
    ("villa", [3.3, 11.8, 3.6]),
];

/// The way the air moves over the city: east and a little south, as the duckweed's windrows
/// lie.
const WIND: (f64, f64) = (0.95, 0.31);

impl House {
    /// Its chimney's top, if its model has one.
    fn chimney(&self) -> Option<DVec3> {
        if let Some(made) = &self.made {
            let mouth = made.plan.flues.first()?.as_dvec3();
            return Some(self.at + DQuat::from_rotation_y(self.yaw) * (mouth * self.scale));
        }
        let &(_, [x, y, z]) = CHIMNEYS.iter().find(|(name, _)| *name == self.name)?;
        Some(self.at + DQuat::from_rotation_y(self.yaw) * (DVec3::new(x, y, z) * self.scale))
    }

    /// How far from its middle its walls are, going level along the unit vector `dir`.
    fn reach(&self, dir: DVec3) -> f64 {
        let across = DVec3::new(-self.along.z, 0.0, self.along.x);
        let (a, b) = (dir.dot(self.along).abs(), dir.dot(across).abs());
        f64::min(self.half.0 / a.max(1e-6), self.half.1 / b.max(1e-6))
    }

    /// Where the level line from `from` along the unit vector `dir` enters and leaves its
    /// footprint, in meters along the line: `None` where it passes the house by.
    fn through(&self, from: DVec3, dir: DVec3) -> Option<(f64, f64)> {
        through(self.at, self.along, self.half, from, dir)
    }

    /// How far beside its footprint the point `p` is (negative within it).
    fn beside(&self, p: DVec3) -> f64 {
        let rel = (p - self.at).with_y(0.0);
        let across = DVec3::new(-self.along.z, 0.0, self.along.x);
        let (x, z) = (
            rel.dot(self.along).abs() - self.half.0,
            rel.dot(across).abs() - self.half.1,
        );
        if x > 0.0 && z > 0.0 {
            x.hypot(z)
        } else {
            x.max(z)
        }
    }

    /// How high its roof is over the point `p`, chimneys left out (`vantress_roofs`):
    /// `None` beside the roof, over a porch or a shop's awning (nothing stands on canvas), and
    /// for a model that has no roof table.
    fn roof(&self, p: DVec3) -> Option<f64> {
        let own = DQuat::from_rotation_y(-self.yaw) * (p - self.at) / self.scale;
        if let Some(made) = &self.made {
            let h = made.plan.roof_at(own.x as f32, own.z as f32)?;
            return Some(self.at.y + h as f64 * self.scale);
        }
        let (_, [x0, z0, x1, z1], cells) = ROOFS.iter().find(|r| r.0 == self.name)?;
        // In cells, counted from the middle of the first.
        let n = CELLS as f64;
        let u = (own.x - *x0 as f64) / (*x1 - *x0) as f64 * n - 0.5;
        let w = (own.z - *z0 as f64) / (*z1 - *z0) as f64 * n - 0.5;
        if !(-0.5..=n - 0.5).contains(&u) || !(-0.5..=n - 0.5).contains(&w) {
            return None;
        }
        let floor = self.h * 0.45;
        let cell = |i: f64, j: f64| {
            let (i, j) = (
                i.clamp(0.0, n - 1.0) as usize,
                j.clamp(0.0, n - 1.0) as usize,
            );
            let h = cells[j * CELLS + i] as f64 * 0.1 * self.scale;
            (h >= floor).then_some(h)
        };
        let (i, j) = (u.floor(), w.floor());
        let (fu, fw) = (u - i, w - j);
        let (mut sum, mut weight) = (0.0, 0.0);
        for (di, dj, share) in [
            (0.0, 0.0, (1.0 - fu) * (1.0 - fw)),
            (1.0, 0.0, fu * (1.0 - fw)),
            (0.0, 1.0, (1.0 - fu) * fw),
            (1.0, 1.0, fu * fw),
        ] {
            if let Some(h) = cell(i + di, j + dj) {
                sum += h * share;
                weight += share;
            }
        }
        (weight > 0.3).then(|| self.at.y + sum / weight)
    }

    /// How high it stands at the point `p`: its roof there, a porch or an awning where the
    /// roof stops short of its footprint, `None` beside it.
    fn top(&self, p: DVec3) -> Option<f64> {
        self.roof(p).or_else(|| {
            let across = DVec3::new(-self.along.z, 0.0, self.along.x);
            let rel = p - self.at;
            let inside =
                rel.dot(self.along).abs() <= self.half.0 && rel.dot(across).abs() <= self.half.1;
            // (A model with no roof table is taken for as high as it is all over.)
            let share = if ROOFS.iter().any(|r| r.0 == self.name) {
                0.3
            } else {
                1.0
            };
            inside.then_some(self.at.y + self.h * share)
        })
    }

    /// How square a line along the level unit vector `dir` meets its walls: 1 straight on,
    /// 0.7 across a corner.
    fn square(&self, dir: DVec3) -> f64 {
        let a = dir.dot(self.along).abs();
        a.max((1.0 - a * a).max(0.0).sqrt())
    }

    /// Whether a line along the level unit vector `dir` meets its walls within twenty
    /// degrees of square.
    fn square_to(&self, dir: DVec3) -> bool {
        let a = dir.dot(self.along).abs();
        !(0.34..=0.94).contains(&a)
    }
}

/// Where the level line from `from` along the unit vector `dir` enters and leaves the level
/// box about `mid` that is `half.0` to either side along `along` and `half.1` across it, in
/// meters along the line: `None` where it passes the box by.
fn through(
    mid: DVec3,
    along: DVec3,
    half: (f64, f64),
    from: DVec3,
    dir: DVec3,
) -> Option<(f64, f64)> {
    let across = DVec3::new(-along.z, 0.0, along.x);
    let rel = from - mid;
    let mut span = (f64::NEG_INFINITY, f64::INFINITY);
    for (axis, half) in [(along, half.0), (across, half.1)] {
        let (o, d) = (rel.dot(axis), dir.dot(axis));
        if d.abs() < 1e-9 {
            if o.abs() > half {
                return None;
            }
            continue;
        }
        let (a, b) = ((-half - o) / d, (half - o) / d);
        span = (span.0.max(a.min(b)), span.1.min(a.max(b)));
    }
    (span.0 < span.1).then_some(span)
}

/// Mist that lies out on the swamp in the evening: its fog's full density, which `light`
/// thins by day.
#[derive(Component)]
struct Mist(f32);

/// A hearth's smoke with the density it has in the streets. The renderer draws the 64 bodies
/// of fog nearest the eye: seen from the air a city's worth of them would crowd the mist and
/// the big fires out, so there only the `far` ones show (`far_view`).
#[derive(Component)]
struct Smoke {
    density: f32,
    far: bool,
}

/// A body of smoke or mist round `at`, leaning `lean` radians downwind.
fn fog(world: &mut World, name: &str, at: DVec3, lean: f64, volume: FogVolume) -> Entity {
    // Its top goes downwind: a turn about the level axis across the wind.
    let across = DVec3::new(WIND.1, 0.0, -WIND.0).normalize();
    let turn = DQuat::from_axis_angle(across, lean).as_quat();
    let mut components = serde_json::Map::new();
    components.insert(
        "Transform".into(),
        serde_json::to_value(Transform::from_translation(at).with_rotation(turn))
            .unwrap_or_default(),
    );
    components.insert(
        "FogVolume".into(),
        serde_json::to_value(volume).unwrap_or_default(),
    );
    let doc = engine::core::scene::EntityDoc {
        name: Some(name.into()),
        components,
        children: Vec::new(),
    };
    crate::scene_ops::spawn_doc_tree(world, &doc, None)
}

/// A hearth's smoke from a chimney's top: a thick foot standing in the flue's draught, and
/// over it a thinner body the wind has taken, drawn out and breaking up.
fn smoke(world: &mut World, top: DVec3, seed: u32, far: bool) {
    let f = |k: u32| (hash(seed as i32, k as i32, 131) % 1000) as f64 / 1000.0;
    let wind = DVec3::new(WIND.0, 0.0, WIND.1);
    let size = 0.8 + 0.5 * f(0);
    let soot = 0.42 + 0.2 * f(1) as f32;
    let foot = FogVolume {
        shape: FogShape::Ellipsoid,
        half_extents: [0.34 * size as f32, 0.95 * size as f32, 0.34 * size as f32],
        density: 0.55,
        albedo: [soot, soot * 0.97, soot * 0.93],
        edge_falloff: 0.25,
        noise: 0.45,
        noise_scale: 0.6,
        ..Default::default()
    };
    let density = foot.density;
    let e = fog(
        world,
        "Chimney smoke",
        top + DVec3::Y * (0.75 * size) + wind * (0.15 * size),
        0.2,
        foot,
    );
    // (From the air the foot is a pixel: the drift alone shows there.)
    world.entity_mut(e).insert(Smoke {
        density,
        far: false,
    });
    let drift = FogVolume {
        shape: FogShape::Ellipsoid,
        half_extents: [0.8 * size as f32, 2.3 * size as f32, 0.8 * size as f32],
        density: 0.16,
        albedo: [soot + 0.1, soot + 0.1, soot + 0.1],
        edge_falloff: 0.7,
        noise: 0.75,
        noise_scale: 1.3,
        ..Default::default()
    };
    let density = drift.density;
    let e = fog(
        world,
        "Chimney smoke",
        top + DVec3::Y * (2.7 * size) + wind * (1.7 * size),
        0.95 + 0.25 * f(2),
        drift,
    );
    world.entity_mut(e).insert(Smoke { density, far });
}

/// The smoke of a big fire (a tannery's vats, a forge, a tavern's kitchen), `size` meters
/// across where it leaves the roof at `foot`: three bodies, each wider, thinner and further
/// downwind than the one below, a column that stands over the roofs and is seen from across
/// the city.
fn plume(world: &mut World, foot: DVec3, size: f64, seed: u32) {
    let f = |k: u32| (hash(seed as i32, k as i32, 133) % 1000) as f64 / 1000.0;
    let wind = DVec3::new(WIND.0, 0.0, WIND.1);
    let soot = 0.3 + 0.12 * f(0) as f32;
    // Each body: how far up and downwind its middle is (in sizes), its half width and half
    // height (in sizes), its density, and how far it leans.
    let bodies = [
        (1.3, 0.25, 0.55, 1.5, 0.6, 0.25),
        (4.0, 1.9, 1.15, 2.6, 0.27, 0.7),
        (7.6, 5.6, 2.1, 3.9, 0.11, 1.0),
    ];
    for (k, (up, down, wide, tall, density, lean)) in bodies.into_iter().enumerate() {
        let pale = soot + 0.07 * k as f32;
        let body = FogVolume {
            shape: FogShape::Ellipsoid,
            half_extents: [
                (wide * size) as f32,
                (tall * size) as f32,
                (wide * size) as f32,
            ],
            density,
            albedo: [pale, pale * 0.98, pale * 0.95],
            edge_falloff: 0.3 + 0.2 * k as f32,
            noise: 0.5 + 0.12 * k as f32,
            noise_scale: (0.9 + 0.7 * k as f64) as f32 * size as f32,
            ..Default::default()
        };
        let at = foot + DVec3::Y * (up * size) + wind * (down * size);
        let e = fog(
            world,
            "Smoke plume",
            at,
            lean + 0.15 * f(k as u32 + 1),
            body,
        );
        world.entity_mut(e).insert(Smoke { density, far: true });
    }
}

/// A lantern's light on the decks and walls round it.
fn lamp(world: &mut World, at: DVec3, lumens: f32, range: f32) {
    let light = PointLight {
        color: [1.0, 0.7, 0.4],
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

/// A lantern post on the deck at `at`, its arm turned `yaw`, with its light. The renderer
/// tiles up to 256 lamps a view, so the city's lamps are its posts and no more.
fn post(world: &mut World, sizes: &Sizes, at: DVec3, yaw: f64) {
    let Some([_, h, _]) = sizes.get("lantern_post") else {
        return;
    };
    part(world, "lantern_post", at, yaw, 1.0);
    // The lantern hangs from the arm at the post's right hand; the light is beside it, on
    // the side away from the post, so the post is not lit harder than the lane.
    let out = DQuat::from_rotation_y(yaw) * DVec3::new(0.26 * h, 0.66 * h, 0.12 * h);
    lamp(world, at + out, 2400.0, 16.0);
}

thread_local! {
    /// What the builders have left at doors and along quays since the list was last
    /// emptied: each piece and where it stands (for the log, and for tests).
    static LEFT: std::cell::RefCell<Vec<(&'static str, DVec3)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A thing that has been set down: what it is, its foot, its turn, half its length and depth
/// (its own x and z), and how high above and below its foot it reaches.
#[derive(Debug, Clone)]
struct Set {
    what: String,
    at: DVec3,
    yaw: f64,
    half: (f64, f64),
    tall: (f64, f64),
}

impl Set {
    /// How far outside it the point `p` is, seen from above (negative within it).
    fn off(&self, p: DVec3) -> f64 {
        let own = DQuat::from_rotation_y(-self.yaw) * (p - self.at);
        let (x, z) = (own.x.abs() - self.half.0, own.z.abs() - self.half.1);
        if x > 0.0 && z > 0.0 {
            x.hypot(z)
        } else {
            x.max(z)
        }
    }

    /// Whether it stands in the way of an upright thing `r` round at `p`, reaching `up` over
    /// its foot.
    fn blocks(&self, p: DVec3, r: f64, up: f64) -> bool {
        self.at.y - self.tall.1 < p.y + up
            && self.at.y + self.tall.0 > p.y + 0.02
            && self.off(p) < r
    }
}

thread_local! {
    /// Everything the builders have set down since the list was last emptied, but for the
    /// decks and what floats or hangs: what the last ones to come have to find room between.
    static SET: std::cell::RefCell<Vec<Set>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// [`shots_kit::kit`], noted in [`SET`].
fn kit(world: &mut World, piece: KitPiece, at: DVec3, yaw: f64) -> Entity {
    if !matches!(
        piece.piece.as_str(),
        "raft" | "scum" | "line" | "lantern" | "boat_lamp" | "outfall" | "slipway" | "hall_sign"
    ) {
        let size = piece.size().as_dvec3();
        // (A plank from roof to roof has its rise where others have their depth.)
        let (deep, tall) = match piece.piece.as_str() {
            "roof_plank" => (size.y, (size.z.abs() * 0.5 + 1.2, size.z.abs() * 0.5 + 0.3)),
            "catwalk" => (size.z, (1.1, 0.4)),
            // (Its stays stand out fore and aft.)
            "hide_frame" => (size.y * 0.48, (size.y + 0.9, 0.0)),
            // (Its foot is given at the wall: it stands out from there.)
            "scaffold" => (size.z * 2.0, (size.y, 0.0)),
            _ => (size.z, (size.y, 0.0)),
        };
        SET.with(|s| {
            s.borrow_mut().push(Set {
                what: piece.piece.clone(),
                at,
                yaw,
                half: (size.x * 0.5, deep * 0.5),
                tall,
            })
        });
    }
    shots_kit::kit(world, piece, at, yaw)
}

/// [`shots_kit::part_at`], noted in [`SET`] with the size its model has.
fn part_at(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f32) -> Option<Entity> {
    if let Some([w, h, d]) = MODELS.with(|m| m.borrow().get(name)) {
        let s = scale as f64;
        SET.with(|set| {
            set.borrow_mut().push(Set {
                what: name.to_string(),
                at,
                yaw,
                half: (w * s * 0.5, d * s * 0.5),
                tall: (h * s, 0.0),
            })
        });
    }
    shots_kit::part_at(world, name, at, yaw, scale)
}

/// Puts down a house made of parts, noted in [`SET`] as a model is.
fn made_at(world: &mut World, made: &Made, at: DVec3, yaw: f64) -> Entity {
    let [w, h, d] = made.size();
    SET.with(|set| {
        set.borrow_mut().push(Set {
            what: made.piece.piece.clone(),
            at,
            yaw,
            half: (w * 0.5, d * 0.5),
            tall: (h, 0.0),
        })
    });
    shots_kit::kit(world, made.piece.clone(), at, yaw)
}

/// [`part_at`], for a model nobody asks back for.
fn part(world: &mut World, name: &str, at: DVec3, yaw: f64, scale: f32) {
    part_at(world, name, at, yaw, scale);
}

thread_local! {
    /// The sizes read last: how big what is set down is.
    static MODELS: std::cell::RefCell<Sizes> = std::cell::RefCell::new(Sizes::default());
}

/// Sets a street piece down and notes it in [`LEFT`].
fn leave(world: &mut World, piece: KitPiece, at: DVec3, yaw: f64) {
    let key = engine_kit::catalog::find(&piece.piece).map_or("", |p| p.key);
    kit(world, piece, at, yaw);
    LEFT.with(|l| l.borrow_mut().push((key, at)));
}

/// What the people of a house leave at its door, hard against its front: a shop's sign on
/// its post at one corner (a shop house nearly always, a lodging house its key, a workshop
/// now and then), and at the other a bench with the day's things on it, a wash tub, eel pots
/// stacked to dry, a cook's stove and table or flowers in pots, as its ward lives. A shop of
/// parts has its goods out under its window. `x`, `w` and `front` are the house's left end
/// along the row, its width and its front in the raft's frame; `free` is the deck left before
/// it, `quay` where a net or a timber stack lies along the deck's edge there; where a way over
/// the water lands is left clear, and so are the doors of the house, where it is `made` of
/// parts. Returns where along the row the things stand (the middle and half the width of
/// each), so goods are not set down in them.
#[allow(clippy::too_many_arguments)]
fn doorstep(
    world: &mut World,
    quays: &Quays,
    letter: u8,
    (name, made): (&str, Option<&Made>),
    h: u32,
    (c, turns): (DVec3, u8),
    (x, w, front): (f64, f64, f64),
    free: f64,
    quay: Option<(f64, f64)>,
) -> Vec<(f64, f64)> {
    let v = DVec3::new;
    let mut taken = Vec::new();
    if !worn() || letter == b'A' {
        return taken;
    }
    let yaw = turns as f64 * FRAC_PI_2;
    let mut sign_left = h & 0x100 == 0;
    let (window, doors) = made.map_or((None, Vec::new()), |m| m.shop_front());
    let row = |own: f64| x + w * 0.5 + own;
    let doors: Vec<f64> = doors.into_iter().map(row).collect();
    if let Some(at) = window
        .map(row)
        .filter(|_| (h >> 5) % 100 < 86 && free > 2.0)
    {
        let (wide, off) = (2.0, 0.46);
        let stands = local(c, turns, v(at, 0.0, front + off));
        let netted = quay.is_some_and(|(q, half)| (at - q).abs() < half + 1.0 && free < 3.3);
        if !netted && !quays.stood_in(stands, wide) {
            let goods = KitPiece::new("shop_goods", L)
                .sized([wide as f32, 1.1, 0.7])
                .seed((h >> 14) % 15 * 25);
            leave(world, goods, stands, yaw);
            taken.push((at, wide * 0.5));
            // (The sign's post at the other corner, by the door.)
            if at - x < 1.5 {
                sign_left = false;
            } else if x + w - at < 1.5 {
                sign_left = true;
            }
        }
    }
    let trade = match name {
        "shop_house" => 75,
        "lodging_house" => 60,
        "workshop" => 30,
        _ => 0,
    };
    let signed = h % 100 < trade && free > 1.5;
    if signed {
        let sx = if sign_left { x + 0.22 } else { x + w - 0.22 };
        // Rooms to let under a key, a workshop under an anchor or a boot, a shop under any.
        let kind = match name {
            "lodging_house" => 1,
            "workshop" => 3 + (h >> 12) % 2,
            _ => (h >> 12) % 6,
        };
        let lantern = if (h >> 20).is_multiple_of(3) {
            street::SIGN_LANTERN
        } else {
            0
        };
        let sign = KitPiece::new("shop_sign", L)
            .sized([0.3, 2.85 + ((h >> 16) % 4) as f32 * 0.1, 1.2])
            .seed(kind + 25 * ((h >> 24) % 3))
            .flags(lantern);
        leave(world, sign, local(c, turns, v(sx, 0.0, front + 0.1)), yaw);
        taken.push((sx, 0.3));
    }
    if matches!(name, "warehouse" | "mansion" | "villa") {
        return taken;
    }
    // In a hundred houses of the ward: benches, wash tubs, heaps of eel pots, cook stands,
    // flowers in pots.
    let (stoop, tub, pots, cook, green) = match letter {
        b'L' => (34, 10, 7, 4, 22),
        b'K' | b'T' => (22, 4, 0, 9, 34),
        b'F' => (20, 6, 22, 2, 12),
        b'Y' => (26, 14, 8, 2, 14),
        b'R' => (22, 10, 0, 3, 30),
        b'W' | b'P' => (16, 4, 6, 2, 8),
        _ => (25, 8, 5, 3, 24),
    };
    let roll = (h >> 8) % 100;
    // (The piece, its width, how far its middle stands off the wall, the lane it needs.)
    let (key, wide, off, needs) = if roll < stoop {
        ("stoop", 1.7, 0.24, 1.2)
    } else if roll < stoop + tub {
        ("wash_tub", 1.9, 0.6, 2.0)
    } else if roll < stoop + tub + pots {
        ("eel_pots", 1.9, 0.5, 1.9)
    } else if roll < stoop + tub + pots + cook {
        ("cook_stand", 2.0, 0.85, 2.3)
    } else if roll < stoop + tub + pots + cook + green {
        ("door_pots", 1.4, 0.38, 1.3)
    } else {
        return taken;
    };
    // At the corner the sign is not at; a house no wider than the thing has it in the middle.
    // Never before a door or in the shop's goods: rather at the other corner, or between.
    let left = if signed { !sign_left } else { h & 0x200 == 0 };
    let clear = |px: f64, wide: f64| {
        !doors.iter().any(|d| (d - px).abs() < wide * 0.5 + 0.55)
            && !taken
                .iter()
                .any(|&(at, half)| (at - px).abs() < half + wide * 0.5 + 0.05)
    };
    let place = |wide: f64| {
        let loose = 0.15 + 0.3 * ((h >> 18) % 4) as f64 / 3.0;
        let ends = [x + wide * 0.5 + loose, x + w - wide * 0.5 - loose];
        if w < wide + 1.0 {
            x + w * 0.5
        } else {
            let mut places = vec![ends[usize::from(!left)], ends[usize::from(left)]];
            places.extend((1..8).map(|k| ends[0] + (ends[1] - ends[0]) * k as f64 / 8.0));
            let free = places.iter().find(|&&px| clear(px, wide));
            *free.unwrap_or(&places[0])
        }
    };
    // Too narrow a lane for it, or a net drying across from it: a bench takes the least
    // room.
    let crowded = quay.is_some_and(|(at, half)| (place(wide) - at).abs() < half + wide * 0.5);
    let (key, wide, off) = if free < needs || (crowded && free < needs + 1.3) {
        if free < 1.2 {
            return taken;
        }
        ("stoop", 1.7, 0.24)
    } else {
        (key, wide, off)
    };
    let px = place(wide);
    if signed && w < wide + 1.6 || made.is_some() && !clear(px, wide) {
        return taken;
    }
    let layouts = match key {
        "stoop" => 12,
        "door_pots" => 5,
        _ => 4,
    };
    let piece = KitPiece::new(key, L).seed((h >> 22) % layouts * 25);
    let askew = (((h >> 26) % 9) as f64 - 4.0) * 0.015;
    let at = local(c, turns, v(px, 0.0, front + off));
    if quays.stood_in(at, wide) {
        return taken;
    }
    leave(world, piece, at, yaw + askew);
    taken.push((px, wide * 0.5));
    taken
}

/// What dries and seasons along a quay, where a row's lane runs beside open water: a net
/// over its rack in the wards that fish, sawn timber on bearers in those that build. `len`
/// and `depth` are the deck's along the row and from back to front; `posts` are where lamp
/// posts stand along that edge. Returns the piece's middle along the row and half its
/// length.
fn quayside(
    world: &mut World,
    letter: u8,
    (i, j): (i32, i32),
    (c, turns): (DVec3, u8),
    (len, depth): (f64, f64),
    posts: &[f64],
) -> Option<(f64, f64)> {
    let v = DVec3::new;
    let h = hash(i, j, 141);
    // In a hundred quays of the ward: net racks, timber stacks.
    let (racks, stacks) = match letter {
        b'F' => (80, 0),
        b'L' => (42, 8),
        b'Y' => (36, 12),
        b'W' | b'P' => (16, 62),
        b'K' | b'T' | b'R' => (22, 14),
        _ => (0, 0),
    };
    let roll = h % 100;
    let long = 2.6 + 1.2 * ((h >> 8) % 100) as f64 / 100.0;
    let (key, inset) = if roll < racks {
        ("net_rack", 0.78)
    } else if roll < racks + stacks {
        ("timber_stack", 0.82)
    } else {
        return None;
    };
    // Clear of the mooring posts at the deck's corners and of the lamp posts along its edge.
    let reach = len * 0.5 - 1.7 - long * 0.5;
    if reach < 0.0 {
        return None;
    }
    let px = (0..4)
        .map(|k| (((h >> (12 + 5 * k)) % 31) as f64 / 15.0 - 1.0) * reach)
        .find(|px| {
            posts
                .iter()
                .all(|post| (post - px).abs() > long * 0.5 + 0.8)
        })?;
    let piece = KitPiece::new(key, L)
        .sized([long as f32, 0.0, 0.0])
        .seed((h >> 4) % 6 * 25);
    let askew = (((h >> 26) % 9) as f64 - 4.0) * 0.012;
    leave(
        world,
        piece,
        local(c, turns, v(px, 0.0, depth * 0.5 - inset)),
        turns as f64 * FRAC_PI_2 + askew,
    );
    Some((px, long * 0.5))
}

/// A row raft: one to three different houses side by side along the back of the deck, built
/// a little bigger or smaller so that they fill it, each nearer or further back and not quite
/// square to the rest, with alleys between where there is room, goods before the doors and a
/// lantern post on the lane.
fn row(world: &mut World, sizes: &Sizes, quays: &Quays, i: i32, j: i32, houses: &mut Vec<House>) {
    let v = DVec3::new;
    let letter = cell(i, j);
    let turns = facing(i, j);
    let c = centre(i, j);
    // The deck along the row, and from the row's back to its front.
    let (len, depth) = if turns.is_multiple_of(2) {
        RAFT
    } else {
        (RAFT.1, RAFT.0)
    };
    // How deep a house may be: a lane's width less than the deck, or out over the garden
    // before it.
    let deep = if garden(i, j + 1) && present(i, j + 1) {
        depth + 2.6
    } else {
        depth - 2.4
    };
    // The ward's houses this machine has. A shed too deep for the deck stands side-on to
    // the lane where it fits that way: its size is given as it stands, and it is marked.
    let have = |list: &[&'static str]| -> Vec<(&'static str, [f64; 3], bool)> {
        list.iter()
            .filter_map(|&n| sizes.get(n).map(|s| (n, s)))
            .map(|(n, [w, h, d])| {
                if d * 0.86 > deep && w * 0.86 <= deep {
                    (n, [d, h, w], true)
                } else {
                    (n, [w, h, d], false)
                }
            })
            .collect()
    };
    let mut list = have(houses_of(letter));
    if list.is_empty() {
        list = have(COMMON);
    }
    if list.is_empty() {
        return;
    }
    let room = len - 0.3;
    let mut placed = if parted::there() && letter != b'A' {
        let next = |di: i32, dj: i32| {
            present(i + di, j + dj)
                && use_of(sizes, i + di, j + dj) == Use::Row
                && facing(i + di, j + dj) == turns
        };
        // (Past the row's left end and its right one, as one looks out of its doors.)
        let ends = match turns {
            0 => [next(-1, 0), next(1, 0)],
            1 => [next(0, 1), next(0, -1)],
            2 => [next(1, 0), next(-1, 0)],
            _ => [next(0, -1), next(0, 1)],
        };
        terrace(letter, (i, j), &list, room, deep, ends)
    } else {
        models_row((i, j), &list, room, deep)
    };
    let width: f64 = placed.iter().map(|p| p.size[0]).sum();
    if width > room {
        for p in placed.iter_mut().filter(|p| p.made.is_none()) {
            p.scale *= room / width;
            p.size = p.size.map(|a| a * room / width);
        }
    }
    // What is left of the deck's width is shared out: some before the first house, the
    // rest as alleys between them. (Houses that share a wall stay together.)
    let slack = (room - placed.iter().map(|p| p.size[0]).sum::<f64>()).max(0.0);
    let alleys = placed.iter().filter(|p| p.apart).count();
    let lead = slack * unit(i, j, 45) * if alleys > 0 { 0.4 } else { 1.0 };
    let alley = if alleys > 0 {
        (slack - lead) / alleys as f64
    } else {
        0.0
    };
    // The lamp posts this deck gets along its front: the lane's own, and the quay's where
    // the front is on the water (`stand` sets that one up).
    let own_post = unit(i, j, 41) < 0.56;
    let fore: Side = (
        (i, j),
        match turns {
            0 => (0, 1),
            1 => (1, 0),
            2 => (0, -1),
            _ => (-1, 0),
        },
    );
    let on_water = !present(i + fore.1.0, j + fore.1.1);
    let mut posts = Vec::new();
    if own_post {
        posts.push((unit(i, j, 42) - 0.5) * (len - 2.4));
    }
    let h70 = hash(i * 4 + turns as i32, j, 70);
    if on_water && (52..63).contains(&(h70 % 100)) {
        let slide = (((h70 >> 8) % 1000) as f64 / 500.0 - 1.0) * (len * 0.5 - 2.4);
        posts.push(-slide);
    }
    // Along a quay no bridge lands on and no mast stands before: nets and timber.
    let quay = (worn()
        && on_water
        && deep < depth
        && !quays.landed.contains(&fore)
        && quays.twin(fore).is_none())
    .then(|| quayside(world, letter, (i, j), (c, turns), (len, depth), &posts))
    .flatten();
    let mut x = -room * 0.5 + lead;
    let mut lane = -depth;
    for (k, lot) in placed.iter().enumerate() {
        let (name, s, [w, h, d], side_on) = (lot.name, lot.scale, lot.size, lot.side_on);
        let k = k as i32;
        if k > 0 && lot.apart {
            x += alley;
        }
        let back = 0.1 + 0.5 * unit(i * 5 + k, j, 36);
        // A shed side-on shows its door to one end of the lane or the other.
        let quarter = match (side_on, hash(i * 5 + k, j, 46) % 2) {
            (false, _) => 0.0,
            (true, 0) => FRAC_PI_2,
            (true, _) => -FRAC_PI_2,
        };
        // (Houses that share a wall stand in one line, near enough.)
        let askew = if lot.made.is_some() { 0.008 } else { 0.07 };
        let yaw = turns as f64 * FRAC_PI_2 + quarter + (unit(i * 5 + k, j, 37) - 0.5) * askew;
        let at = local(c, turns, v(x + w * 0.5, 0.0, -depth * 0.5 + back + d * 0.5));
        if let Some(made) = &lot.made {
            made_at(world, made, at, yaw);
        } else if let Some(e) = part_at(world, name, at, yaw, s as f32) {
            // Three houses in ten keep the model's own colours.
            const WEAR: [usize; 10] = [0, 0, 0, 1, 1, 2, 3, 4, 5, 6];
            tint(
                world,
                e,
                WEAR[(hash(i * 5 + k, j, 131) >> 4) as usize % WEAR.len()],
            );
        }
        houses.push(House {
            name,
            raft: (i, j),
            at,
            yaw,
            scale: s,
            r: w.max(d) * 0.5,
            h,
            along: local(DVec3::ZERO, turns, v(1.0, 0.0, 0.0)),
            half: (w * 0.5, d * 0.5),
            scaffold: None,
            made: lot.made.clone(),
        });
        let front = -depth * 0.5 + back + d;
        lane = f64::max(lane, front);
        // Its back wall. Where that looks onto the next raft's lane or yard it is put to
        // use: a cargo net or a ladder up it, washing along it, goods stacked at its foot.
        // Over water a net now and then; hard against another row's backs, nothing.
        let (bi, bj) = match turns {
            0 => (0, -1),
            1 => (-1, 0),
            2 => (0, 1),
            _ => (1, 0),
        };
        let seen = match (present(i + bi, j + bj), use_of(sizes, i + bi, j + bj)) {
            (false, _) => Some(false),
            (true, Use::Landmark) => None,
            (true, Use::Row) => (facing(i + bi, j + bj) == turns).then_some(true),
            (true, _) => Some(true),
        };
        let hb = hash(i * 5 + k, j, 120);
        let wall = -depth * 0.5 + back;
        let away = turns as f64 * FRAC_PI_2 + std::f64::consts::PI;
        let spot = |t: f64, off: f64| local(c, turns, v(x + w * t, 0.0, wall - off));
        let t = 0.3 + 0.4 * unit(i * 5 + k, j, 121);
        let mut scaffold = None;
        match (seen, hb % 100) {
            (Some(true), 0..=29) | (Some(false), 0..=21) => {
                let net = KitPiece::new("net", L)
                    .sized([
                        (w * 0.4).clamp(1.5, 3.0) as f32,
                        (h * 0.42).min(4.5) as f32,
                        0.2,
                    ])
                    .seed((hb >> 8) % 4 * 25);
                kit(world, net, spot(t, 0.1), away);
            }
            (Some(true), 30..=44) => {
                let ladder = KitPiece::new("ladder", L)
                    .sized([0.5, (h * 0.5).min(5.5) as f32, 0.2])
                    .seed((hb >> 8) % 4 * 25);
                kit(world, ladder, spot(t, 0.06), away);
            }
            (Some(true), 45..=69) if w > 3.0 => {
                let up = v(0.0, 2.6 + 0.5 * unit(i * 5 + k, j, 122), 0.0);
                rope_line(
                    world,
                    spot(0.1, 0.32) + up,
                    spot(0.9, 0.32) + up,
                    0.3,
                    layers::CLOTHESLINE,
                    hb >> 8,
                );
            }
            // A bamboo scaffold up the back of a tall house, a plank lift at every storey:
            // the climb from the lane behind it to the catwalks and the roofs.
            (Some(true), 70..=91) if h > 6.5 && w > 3.0 && high() => {
                let long = (w * 0.62).clamp(2.6, 5.0);
                let frame = KitPiece::new("scaffold", L)
                    .sized([long as f32, (h * 0.6).clamp(4.5, 9.0) as f32, 0.9])
                    .seed((hb >> 8) % 4 * 25);
                kit(world, frame, spot(0.5, 0.02), away);
                scaffold = Some(long);
                if let Some(house) = houses.last_mut() {
                    let (foot, out) = (spot(0.5, 0.02), spot(0.5, 1.02));
                    let tall = (h * 0.6).clamp(4.5, 9.0);
                    house.scaffold = Some((foot, out - foot, long * 0.5, tall));
                }
                if tell() {
                    let (foot, out) = (spot(0.5, 0.02), spot(0.5, 1.02));
                    engine::core::log::info!(
                        "scaffold {long:.1} m long, {:.1} high at {:.1} {:.1}, outward {:.0} {:.0}, \
                         behind {name}",
                        (h * 0.6).clamp(4.5, 9.0),
                        foot.x,
                        foot.z,
                        out.x - foot.x,
                        out.z - foot.z
                    );
                }
            }
            _ => {}
        }
        if seen == Some(true) && hb % 100 < 86 {
            for g in 0..(hb >> 16) % 3 {
                let g = g as i32;
                let tg = 0.1 + 0.8 * unit(i * 5 + k, j * 3 + g, 123);
                // Clear of the net's or the ladder's foot.
                if hb % 100 < 45 && (tg - t).abs() * w < 1.9 {
                    continue;
                }
                // Nor among a scaffold's poles.
                if scaffold.is_some_and(|long| (tg - 0.5).abs() * w < long * 0.5 + 0.5) {
                    continue;
                }
                let off = 0.5 + 0.35 * unit(i * 5 + k, j * 3 + g, 124);
                good(
                    world,
                    letter,
                    spot(tg, off),
                    hash(i * 5 + k, j * 3 + g, 125),
                );
            }
        }
        let trade = match &lot.made {
            Some(made) if made.shop() => "shop_house",
            _ => name,
        };
        let taken = doorstep(
            world,
            quays,
            letter,
            (trade, lot.made.as_ref()),
            hash(i * 5 + k, j, 140),
            (c, turns),
            (x, w, front),
            depth * 0.5 - front,
            quay,
        );
        for g in 0..hash(i * 5 + k, j, 38) % 4 {
            let g = g as i32;
            let gx = x + w * (0.12 + 0.76 * unit(i * 5 + k, j * 3 + g, 39));
            let gz = (front + 0.5 + 1.1 * unit(i * 5 + k, j * 3 + g, 40)).min(depth * 0.5 - 0.6);
            // Not in the bench or the tub at the door, nor in the net along the quay.
            if taken.iter().any(|&(at, half)| (gx - at).abs() < half + 0.4)
                || quay.is_some_and(|(at, half)| {
                    (gx - at).abs() < half + 0.4 && gz > depth * 0.5 - 1.7
                })
            {
                continue;
            }
            good(
                world,
                letter,
                local(c, turns, v(gx, 0.0, gz)),
                hash(i * 5 + k, j * 3 + g, 43),
            );
        }
        x += w;
    }
    if own_post && lane < depth * 0.5 - 1.2 {
        let at = v(
            (unit(i, j, 42) - 0.5) * (len - 2.4),
            0.0,
            depth * 0.5 - 0.75,
        );
        post(world, sizes, local(c, turns, at), unit(i, j, 44) * TAU);
    }
}

/// A house's place in a row: the model it is, or the parts, and how big it stands there.
struct Lot {
    name: &'static str,
    scale: f64,
    size: [f64; 3],
    /// Turned a quarter, its door to the row's end.
    side_on: bool,
    /// With an alley between it and the house before it.
    apart: bool,
    made: Option<Made>,
}

/// A row of whole models: up to three, stretched to fill the deck.
fn models_row(
    (i, j): (i32, i32),
    list: &[(&'static str, [f64; 3], bool)],
    room: f64,
    deep: f64,
) -> Vec<Lot> {
    let mut picked: Vec<(&'static str, [f64; 3], bool)> = Vec::new();
    let mut total = 0.0;
    for k in 0..8 {
        if picked.len() == 3 || total > room - 2.6 {
            break;
        }
        let (name, size, side_on) = list[(hash(i * 7 + k, j, 33) as usize) % list.len()];
        if picked.last().is_some_and(|p| p.0 == name) && list.len() > 1 {
            continue;
        }
        if total + size[0] > room * 1.17 || size[2] * 0.86 > deep {
            continue;
        }
        total += size[0];
        picked.push((name, size, side_on));
    }
    if picked.is_empty() {
        // Every house is wider than this deck: the narrowest, built to fit.
        let Some(&narrowest) = list.iter().min_by(|a, b| a.1[0].total_cmp(&b.1[0])) else {
            return Vec::new();
        };
        total = narrowest.1[0];
        picked.push(narrowest);
    }
    let fill = ((room - 0.9 * unit(i, j, 35)) / total).clamp(0.8, 1.12);
    picked
        .iter()
        .enumerate()
        .map(|(k, &(name, [w, h, d], side_on))| {
            let s = (fill * (0.97 + 0.06 * unit(i * 7 + k as i32, j, 34))).min(deep / d);
            Lot {
                name,
                scale: s,
                size: [w * s, h * s, d * s],
                side_on,
                apart: k > 0,
                made: None,
            }
        })
        .collect()
}

/// A row built wall to wall out of parts, with one of the ward's own models at an end of it
/// now and then. `ends` says whether the row goes on past its left and its right end.
fn terrace(
    letter: u8,
    (i, j): (i32, i32),
    list: &[(&'static str, [f64; 3], bool)],
    room: f64,
    deep: f64,
    ends: [bool; 2],
) -> Vec<Lot> {
    // (One width of bay in the whole city: what is left of a deck is a gap at the row's end.)
    let bay = 1.86;
    let bays = (room / bay + 0.05).floor().max(2.0) as u32;
    let kept = match letter {
        b'W' | b'P' | b'F' | b'R' => 26,
        b'K' => 14,
        _ => 11,
    };
    // The Raftworks' and the Rainworks' stores, which carry their names, stand near what they
    // are named for ([`STORES`]).
    let store = STORES
        .iter()
        .any(|&(w, near, _)| w == letter && (i - near.0).abs().max((j - near.1).abs()) <= 3);
    let kept = if store { 60 } else { kept };
    // (What stands in for a house of parts anywhere is not worth keeping.)
    let own: Vec<_> = list
        .iter()
        .filter(|(name, size, _)| {
            (!store || *name == "warehouse")
                && !matches!(*name, "house_narrow" | "house_crooked" | "row_houses")
                && size[0] <= room - 2.0 * bay
                && size[2] * 0.86 <= deep
        })
        .collect();
    let model = (!own.is_empty() && hash(i, j, 180) % 100 < kept).then(|| {
        let &&(name, [w, h, d], side_on) = &own[(hash(i, j, 181) >> 3) as usize % own.len()];
        let s = (deep / d).min(1.0);
        Lot {
            name,
            scale: s,
            size: [w * s, h * s, d * s],
            side_on,
            apart: false,
            made: None,
        }
    });
    let taken = model
        .as_ref()
        .map_or(0, |m| (m.size[0] / bay).ceil() as u32);
    let salt = 182;
    let widths = parted::split(bays - taken, |k| hash(i * 7 + k as i32, j, salt) >> 4);
    let mut row: Vec<Option<KitPiece>> = widths
        .iter()
        .enumerate()
        .map(|(k, &n)| {
            let roll = |q: u32| hash(i * 7 + k as i32, j, salt + 1 + q) >> 4;
            Some(parted::pick(letter, n, bay, deep, roll))
        })
        .collect();
    let first = hash(i, j, 190) & 16 == 0;
    let mut ends = ends;
    if model.is_some() {
        ends[usize::from(!first)] = false;
    }
    parted::lean_together(&mut row, ends);
    let mut lots: Vec<Lot> = row
        .into_iter()
        .flatten()
        .map(|piece| {
            let made = Made::new(piece);
            Lot {
                name: "house",
                scale: 1.0,
                size: made.size(),
                side_on: false,
                apart: false,
                made: Some(made),
            }
        })
        .collect();
    if let Some(mut model) = model {
        if first {
            lots[0].apart = true;
            lots.insert(0, model);
        } else {
            model.apart = true;
            lots.push(model);
        }
    }
    lots
}

/// What a yard of Reedwalk is given over to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tannery {
    /// Hides drying on frames.
    Hides,
    /// The great vats.
    Vats,
    /// The pits, and a flume to the sump.
    Pits,
}

/// What Reedwalk's yard (`i`, `j`) is: the pits lie along the south quay, where the water
/// takes their waste away from the city; the vats stand among the houses of the ward's west
/// half (a stamped ward: on one yard in three), while they have a model; hides dry on the
/// rest.
fn tannery(sizes: &Sizes, i: i32, j: i32) -> Tannery {
    if !works() {
        return Tannery::Hides;
    }
    if !present(i, j + 1) && !present(i, j + 2) {
        return Tannery::Pits;
    }
    let west = if stamping() {
        hash(i, j, 49).is_multiple_of(3)
    } else {
        i <= 20
    };
    if west && sizes.get("tan_vat").is_some() {
        Tannery::Vats
    } else {
        Tannery::Hides
    }
}

/// Sets a living plant down, `tall` meters high: one of the foliage module's, which sways in
/// the wind and is drawn simpler from afar. Nothing grows where that module is not running.
pub(crate) fn grow(world: &mut World, species: &str, at: DVec3, tall: f64) {
    use engine_foliage::PlantLibrary;
    let Some(most) = world.get_resource::<PlantLibrary>().and_then(|library| {
        let id = library.id_or_err(species).ok()?;
        Some(library.get(id).max_height_m as f64)
    }) else {
        return;
    };
    let size = (tall / most) as f32;
    if let Ok(e) = engine_foliage::api::spawn_plant(world, species, at, size, None)
        && let Some(mut t) = world.get_mut::<Transform>(e)
    {
        // (On the deck, not on the lake's bed under it.)
        t.translation.y = at.y;
    }
}

/// A tree in a tub, `tall` meters high, a bench round it if the tub is wide enough for one.
pub(crate) fn tub(world: &mut World, species: &str, at: DVec3, across: f64, tall: f64, seed: u32) {
    let bench = if across > 1.7 { beds::TUB_BENCH } else { 0 };
    let high = 0.45 + 0.13 * across;
    let tub = KitPiece::new("tree_tub", L)
        .sized([across as f32, high as f32, across as f32])
        .seed(seed)
        .flags(bench);
    kit(world, tub, at, (seed % 8) as f64 * 0.11);
    let earth = at + DVec3::Y * (high - beds::EARTH as f64 + 0.04);
    grow(world, species, earth, tall);
}

/// A garden raft of Argent Heights: a stretch of the avenue between two rows of mansions.
/// Dark cypresses stand in long beds down both sides, no two of a height and one missing
/// here and there, ferns and flowers at their feet, a gap in each bed to walk through; and
/// down the middle, on every other raft or so, an old tree with a bench round it.
fn avenue(world: &mut World, i: i32, j: i32) {
    let v = DVec3::new;
    let c = centre(i, j);
    let u = |s: u32| unit(i, j, 200 + s);
    for (side, z) in [(0u32, -2.95), (1, 2.95)] {
        // Two beds with the way through between them, not in the same place each time.
        let gap = -1.6 + 3.2 * u(side);
        let ends = [(-5.55, gap - 0.75), (gap + 0.75, 5.55)];
        for (n, (a, b)) in ends.into_iter().enumerate() {
            let n = side * 2 + n as u32;
            let (long, deep) = (b - a, 1.35 + 0.25 * u(4 + n));
            let high = 0.42 + 0.12 * u(8 + n);
            let mid = c + v((a + b) * 0.5, 0.0, z);
            let seat = hash(i, j, 212 + n).is_multiple_of(3);
            let bed = KitPiece::new("garden_bed", L)
                .sized([long as f32, high as f32, deep as f32])
                .seed(hash(i, j, 216 + n) % 25)
                .flags(if seat { beds::BED_SEAT } else { 0 });
            // Its front to the middle of the avenue.
            kit(world, bed, mid, side as f64 * std::f64::consts::PI);
            let earth = mid + v(0.0, high - beds::EARTH as f64 + 0.03, 0.0);
            // A cypress every two meters or so.
            let trees = (long / 2.05).floor().max(1.0) as u32;
            for k in 0..trees {
                let s = 20 + n * 16 + k * 3;
                let x = ((k as f64 + 0.5) / trees as f64 - 0.5) * long + (u(s) - 0.5) * 0.4;
                let at = earth + v(x, 0.0, (u(s + 1) - 0.5) * 0.3);
                let tall = 5.4 + 3.2 * u(s + 2);
                match hash(i, j, 300 + s) % 100 {
                    0..14 => grow(world, "fern", at, 0.85),
                    14..24 => grow(world, "olive", at, tall * 0.5),
                    _ => grow(world, "italian cypress", at, tall),
                }
            }
            for k in 0..(long * 1.7) as u32 {
                let s = 400 + n * 40 + k * 4;
                let at = earth
                    + v(
                        (u(s) - 0.5) * (long - 0.5),
                        0.0,
                        (u(s + 1) - 0.5) * (deep - 0.5),
                    );
                let (what, tall) = match hash(i, j, 600 + s) % 10 {
                    0..4 => ("wildflowers", 0.36 + 0.14 * u(s + 2)),
                    4..6 => ("bluebell", 0.3),
                    _ => ("fern", 0.35 + 0.35 * u(s + 2)),
                };
                grow(world, what, at, tall);
            }
        }
    }
    // Down the middle.
    let middle = c + v((u(12) - 0.5) * 3.0, 0.0, (u(13) - 0.5) * 0.4);
    let seed = hash(i, j, 214) % 25;
    match hash(i, j, 215) % 5 {
        0 | 1 => tub(world, "rowan", middle, 2.1, 6.2 + 1.6 * u(14), seed),
        2 => tub(world, "olive", middle, 1.9, 4.8 + 1.2 * u(14), seed),
        3 => part(world, "rain_jar", middle, u(58) * TAU, 1.2),
        _ => {}
    }
}

/// Whether an old tree in a tub shades the market yard (`i`, `j`).
fn shaded(i: i32, j: i32) -> bool {
    marks() && !stamping() && hash(i, j, 73) % 5 < 2
}

/// Whether the great hides hang over Reedwalk's yard (`i`, `j`): on every other yard of
/// hides, so that the frames stand clear of one another.
fn great_hides(sizes: &Sizes, i: i32, j: i32) -> bool {
    marks() && tannery(sizes, i, j) == Tannery::Hides && (i + j) % 2 == 0
}

/// Whether Fossil Reach's yard (`i`, `j`) has a glass shed: the two by the bell crane, as the
/// city's picture has them (a stamped ward: one yard in two), while there is a model of one.
fn glass(sizes: &Sizes, i: i32, j: i32) -> bool {
    let here = if stamping() {
        hash(i, j, 49).is_multiple_of(2)
    } else {
        i == 23 && (10..=11).contains(&j)
    };
    here && works() && sizes.get("glass_shed").is_some()
}

/// Whether the city has its works: Reedwalk's pits, flumes and vats, Fossil Reach's glass
/// sheds, and drains whose streams the water pours (`VANTRESS_WORKS=off`: none of them, the
/// city as it was before, for a picture).
fn works() -> bool {
    std::env::var("VANTRESS_WORKS").as_deref() != Ok("off")
}

/// Whether the city has what its picture knows it by: the market's tents, the great hides,
/// the slipways, the halls' names and the avenue of Argent Heights (`VANTRESS_MARKS=off`:
/// none of them, the city as it was before, for a picture).
fn marks() -> bool {
    works() && std::env::var("VANTRESS_MARKS").as_deref() != Ok("off")
}

/// Whether the city shows its years: old decks (stained, patched, mossy, with puddles and
/// sedge) and what its people leave at their doors (`VANTRESS_WEAR=off`: new decks and bare
/// doorsteps, the city as it was before, for a picture).
fn worn() -> bool {
    std::env::var("VANTRESS_WEAR").as_deref() != Ok("off")
}

/// An open raft: hides on frames in Reedwalk, a crane or a boat on the slip in the
/// Raftworks and round the prison, a garden in Argent Heights, a few stalls elsewhere.
fn yard(world: &mut World, sizes: &Sizes, quays: &Quays, i: i32, j: i32, cranes: &mut u32) {
    let v = DVec3::new;
    let letter = cell(i, j);
    // A yard is laid out along the deck's long side.
    let turns = facing(i, j) & 2;
    let c = centre(i, j);
    let u = |salt: u32| unit(i, j, salt);
    let quarter = turns as f64 * FRAC_PI_2;
    match letter {
        b'Y' if tannery(sizes, i, j) == Tannery::Pits => {
            // The pits, on the quay the sump takes their waste from: a stage of them along
            // the deck's north side, and a flume from it out over the south edge that pours
            // what is baled out of them into the water (the water's own drain, and the
            // biggest in the city).
            let pits = KitPiece::new("tan_pits", L)
                .sized([9.2, 0.9, 4.6])
                .seed(hash(i, j, 50) % 100);
            kit(world, pits, c + v(-0.7, 0.0, -1.5), (u(51) - 0.5) * 0.03);
            // (West of the deck's middle: the boat view of the drains lies off its east.)
            let x = -3.6 + 1.8 * u(52);
            let reach = RAFT.1 * 0.5 - 0.8 + 2.2;
            let flume = KitPiece::new("flume", L)
                .sized([reach as f32, 1.25, 0.44])
                .seed(hash(i, j, 53) % 100)
                .flags(mats::POURS | (22 << 8));
            let mouth = mats::flume_mouth(&flume);
            let trough = kit(world, flume, c + v(x, 0.0, 0.8), 0.0);
            world.entity_mut(trough).insert((
                WaterOutfall {
                    waste: Waste::Tannery,
                    flow_l_s: 16.0,
                    reach_m: reach as f32 + 0.6,
                },
                OutfallMouth(mouth),
            ));
            // Bark for the liquor and hides waiting their turn, between the pits and the edge.
            for g in 0..3 + hash(i, j, 64) % 3 {
                let at = v(-5.0 + 5.2 * u(65 + g), 0.0, 2.6 + 1.4 * u(70 + g));
                good(world, letter, c + at, hash(i, j, 75 + g));
            }
            part(
                world,
                "tannery_frame",
                c + v(4.4, 0.0, -2.6),
                FRAC_PI_2 + (u(60) - 0.5) * 0.2,
                1.0,
            );
            post(world, sizes, c + v(-5.2, 0.0, 3.9), u(63) * TAU);
        }
        b'Y' if tannery(sizes, i, j) == Tannery::Vats => {
            // Two of the great vats the hides finish in, copper lids green with the years,
            // a frame of hides between them and the bark and baskets that feed them.
            for (k, (at, s)) in [(v(-2.9, 0.0, -1.3), 1.0), (v(3.1, 0.0, 1.2), 0.8)]
                .into_iter()
                .enumerate()
            {
                let at = at
                    + v(
                        (u(52 + k as u32) - 0.5) * 0.6,
                        0.0,
                        (u(54 + k as u32) - 0.5) * 0.5,
                    );
                part(
                    world,
                    "tan_vat",
                    local(c, turns, at),
                    u(56 + k as u32) * TAU,
                    s * (0.94 + 0.12 * u(58 + k as u32) as f32),
                );
            }
            part(
                world,
                "tannery_frame",
                local(c, turns, v(3.3, 0.0, -3.1)),
                quarter + (u(60) - 0.5) * 0.16,
                1.0,
            );
            for g in 0..2 + hash(i, j, 64) % 3 {
                let at = v(-5.2 + 4.0 * u(65 + g), 0.0, 3.2 + (u(70 + g) - 0.5) * 1.2);
                good(world, letter, local(c, turns, at), hash(i, j, 75 + g));
            }
            post(world, sizes, local(c, turns, v(0.4, 0.0, 3.9)), u(63) * TAU);
        }
        b'F' if glass(sizes, i, j) => {
            // A glass shed: the Reach's curing house, its blue roof seen from across the
            // city, along the deck's long side with a lane before its door.
            let [w, _, _] = sizes.get("glass_shed").unwrap_or([11.0, 5.0, 6.0]);
            let s = (11.2 / w).min(1.0);
            part(
                world,
                "glass_shed",
                local(c, turns, v(0.0, 0.0, -1.2)),
                quarter + (u(51) - 0.5) * 0.04,
                s as f32,
            );
            for g in 0..2 + hash(i, j, 64) % 3 {
                let at = v(-5.0 + 10.0 * u(65 + g), 0.0, 3.5 + (u(70 + g) - 0.5) * 0.8);
                good(world, letter, local(c, turns, at), hash(i, j, 75 + g));
            }
            post(world, sizes, local(c, turns, v(5.2, 0.0, 3.9)), u(63) * TAU);
        }
        b'Y' => {
            // The great hides, as big as sails, on every other yard: a frame of them along
            // the deck's middle, the yard's beast painted on some.
            let great = great_hides(sizes, i, j);
            if great {
                let hides = KitPiece::new("hide_frame", L)
                    .sized([10.8, 6.8 + 1.8 * u(48) as f32, 0.0])
                    .seed(hash(i, j, 45) % 5 + 25 * (hash(i, j, 46) % 3))
                    .flags(if hash(i, j, 44).is_multiple_of(3) {
                        landmarks::HIDE_BEAST
                    } else {
                        0
                    });
                kit(
                    world,
                    hides,
                    local(c, turns, v(0.0, 0.0, -1.0)),
                    quarter + (u(43) - 0.5) * 0.06,
                );
            }
            // Hides drying on frames in rows, baskets beside them and a vat on one in three.
            for k in 0..if great { 0 } else { 2 } {
                for m in 0..2 {
                    if k == 1 && m == 1 && u(50) < 0.34 {
                        let (vat, s) = match sizes.get("tan_vat") {
                            Some(_) if works() => ("tan_vat", 0.62),
                            _ => ("rain_tank", 0.42),
                        };
                        part(
                            world,
                            vat,
                            local(c, turns, v(3.0, 0.0, 1.6)),
                            u(51) * TAU,
                            s,
                        );
                        continue;
                    }
                    let n = (k * 2 + m) as u32;
                    let at = v(
                        -2.9 + 5.8 * m as f64 + (u(52 + n) - 0.5) * 0.7,
                        0.0,
                        -2.7 + 4.2 * k as f64 + (u(56 + n) - 0.5) * 0.6,
                    );
                    let yaw = quarter + (u(60 + n) - 0.5) * 0.16;
                    part(world, "tannery_frame", local(c, turns, at), yaw, 1.0);
                }
            }
            for g in 0..2 + hash(i, j, 64) % 3 {
                let at = v(-5.0 + 10.0 * u(65 + g), 0.0, 3.6 + (u(70 + g) - 0.5) * 0.9);
                good(world, letter, local(c, turns, at), hash(i, j, 75 + g));
            }
            let lamp = v(0.0, 0.0, if great { 2.4 } else { -0.4 });
            post(world, sizes, local(c, turns, lamp), u(63) * TAU);
        }
        b'W' | b'P' => {
            let edge = [(0, 1, 0u8), (1, 0, 1), (0, -1, 2), (-1, 0, 3)]
                .into_iter()
                .find(|&(di, dj, _)| !present(i + di, j + dj));
            match edge {
                Some((_, _, side)) if *cranes < 4 && sizes.get("dock_crane").is_some() => {
                    // A crane at the water's edge, its jib over the water. (`crane_yard`
                    // tells the roof road which yards these are.)
                    debug_assert!(crane_yard(sizes, i, j));
                    *cranes += 1;
                    let half = if side % 2 == 0 { RAFT.1 } else { RAFT.0 } * 0.5;
                    part(
                        world,
                        "dock_crane",
                        local(c, side, v(0.0, 0.0, half - 2.6)),
                        side as f64 * FRAC_PI_2,
                        1.0,
                    );
                }
                _ => {
                    // A boat hauled out on the deck, and the winch that hauled it: at the
                    // head of the ways, where the yard has a slipway (`stand` lays it).
                    let ways = [(0, 1, 0u8), (1, 0, 1), (0, -1, 2), (-1, 0, 3)]
                        .into_iter()
                        .find(|&(di, dj, _)| quays.slips.contains(&((i, j), (di, dj))));
                    let (winch, yaw) = match ways {
                        Some((_, _, side)) => {
                            let half = if side % 2 == 0 { RAFT.1 } else { RAFT.0 } * 0.5;
                            let at = local(c, side, v(0.3, 0.0, half - 2.7));
                            (at, side as f64 * FRAC_PI_2 + (u(51) - 0.5) * 0.2)
                        }
                        None => (local(c, turns, v(3.8, 0.0, -2.4)), u(51) * TAU),
                    };
                    if ways.is_none() && sizes.get("skiff").is_some() {
                        part(
                            world,
                            "skiff",
                            local(c, turns, v(-0.4, 0.12, 0.6)),
                            quarter + 0.3 + u(50) * 0.5,
                            1.0,
                        );
                    }
                    part(world, "chain_winch", winch, yaw, 1.0);
                    // The planking for her, stacked to season, and a plank on the
                    // sawhorse half cut.
                    if worn() {
                        let stack = KitPiece::new("timber_stack", L)
                            .sized([2.6 + 0.5 * u(52) as f32, 0.0, 0.0])
                            .seed(hash(i, j, 53) % 6 * 25)
                            .flags(street::SAWHORSE);
                        leave(
                            world,
                            stack,
                            local(c, turns, v(1.5, 0.0, 2.9)),
                            quarter + (u(54) - 0.5) * 0.1,
                        );
                    }
                }
            }
            for g in 0..3 + hash(i, j, 64) % 4 {
                let at = v(-5.2 + 2.6 * u(65 + g), 0.0, -4.0 + 8.0 * u(70 + g));
                good(world, letter, local(c, turns, at), hash(i, j, 75 + g));
            }
            post(world, sizes, local(c, turns, v(4.9, 0.0, 3.4)), u(63) * TAU);
        }
        b'A' if marks() && !stamping() => {
            avenue(world, i, j);
            post(world, sizes, local(c, turns, v(0.0, 0.0, 4.2)), u(63) * TAU);
        }
        b'A' => {
            // A garden: planter boxes in rows, a rain jar, a young cypress or two, a lamp.
            for k in 0..3 {
                for m in 0..2 {
                    let n = (k * 2 + m) as u32;
                    let at = v(-3.4 + 3.4 * k as f64, 0.0, -0.4 + 3.2 * m as f64);
                    let yaw = quarter + (u(52 + n) - 0.5) * 0.1;
                    part(world, "planter_box", local(c, turns, at), yaw, 1.5);
                }
            }
            part(
                world,
                "rain_jar",
                local(c, turns, v(5.1, 0.0, -1.4)),
                u(58) * TAU,
                1.0,
            );
            for (k, at) in [v(-5.0, 0.0, -1.2), v(4.9, 0.0, 3.6)]
                .into_iter()
                .enumerate()
            {
                let s = 0.3 + 0.16 * u(59 + k as u32);
                part(
                    world,
                    "cypress",
                    local(c, turns, at),
                    u(61 + k as u32) * TAU,
                    s as f32,
                );
            }
            post(world, sizes, local(c, turns, v(0.0, 0.0, 4.0)), u(63) * TAU);
        }
        _ => {
            // A few stalls with their goods, and a lamp. On two yards in five an old tree in
            // a tub stands where the third stall would, with a bench round it.
            let shade = shaded(i, j);
            if shade {
                let (kind, tall) =
                    [("rowan", 6.4), ("olive", 5.6), ("rowan", 5.4)][hash(i, j, 74) as usize % 3];
                let at = local(c, turns, v(-3.6, 0.0, 0.4 + (u(77) - 0.5) * 0.8));
                tub(
                    world,
                    kind,
                    at,
                    2.0,
                    tall + 1.6 * u(78),
                    hash(i, j, 79) % 25,
                );
            }
            for k in if shade { 1 } else { 0 }..3 {
                let at = v(-3.8 + 3.8 * k as f64 + (u(52 + k) - 0.5) * 0.5, 0.0, -2.0);
                let yaw = quarter + (u(55 + k) - 0.5) * 0.24;
                let s = 0.95 + 0.1 * u(58 + k);
                let cloth = stall(sizes, hash(i, j, 70 + k));
                part(world, cloth, local(c, turns, at), yaw, s as f32);
                wares(world, local(c, turns, at), yaw, s, hash(i, j, 190 + k));
                let before = at + v((u(61 + k) - 0.5) * 1.6, 0.0, 1.8);
                good(world, b'K', local(c, turns, before), hash(i, j, 64 + k));
            }
            // Where there is a market there is somebody cooking for it: a stove and a
            // table under the yard's lamp, in two yards of three. (Not where a ferry or a
            // bridge comes ashore: then at the yard's other end.)
            if worn() && !hash(i, j, 68).is_multiple_of(3) {
                let cook = KitPiece::new("cook_stand", L).seed(hash(i, j, 69) % 4 * 25);
                let x = 2.3 + 0.6 * u(71);
                let spot = [x, -x - 0.9]
                    .map(|x| local(c, turns, v(x, 0.0, 3.3)))
                    .into_iter()
                    .find(|&p| !quays.stood_in(p, 1.9));
                if let Some(at) = spot {
                    let yaw = quarter + std::f64::consts::PI + (u(72) - 0.5) * 0.3;
                    leave(world, cook, at, yaw);
                }
            }
            post(world, sizes, local(c, turns, v(4.8, 0.0, 3.6)), u(67) * TAU);
        }
    }
}

/// A market stall in one of the cloths this machine has: red most often, then blue, ochre
/// and green (the same model with its awning dyed).
fn stall(sizes: &Sizes, h: u32) -> &'static str {
    const CLOTHS: [(&str, u32); 4] = [
        ("market_stall", 36),
        ("market_stall_blue", 28),
        ("market_stall_ochre", 20),
        ("market_stall_green", 16),
    ];
    let mut roll = h % 100;
    for (name, share) in CLOTHS {
        if roll < share {
            return if sizes.get(name).is_some() {
                name
            } else {
                "market_stall"
            };
        }
        roll -= share;
    }
    "market_stall"
}

/// Knot Square's plaza: its middle on the deck, and half its width and depth.
fn plaza() -> (DVec3, DVec3) {
    let a = centre(SQUARE.0, SQUARE.1);
    let b = centre(SQUARE.2, SQUARE.3);
    let reach = DVec3::new((b.x - a.x + RAFT.0) * 0.5, 0.0, (b.z - a.z + RAFT.1) * 0.5);
    ((a + b) * 0.5, reach)
}

/// What the stall at `at` sells, `s` times the model's size and looking along `yaw`: trays on
/// its counter, and a row of the same trade's goods on the ledge behind the seller. (Five
/// trades, each made once for the whole city: `h` picks one.)
fn wares(world: &mut World, at: DVec3, yaw: f64, s: f64, h: u32) {
    let own = |y: f64, z: f64| at + DQuat::from_rotation_y(yaw) * DVec3::new(0.0, y, z) * s;
    let trade = h % 5;
    let trays = KitPiece::new("wares", L).sized([2.2, 0.5, 0.7]).seed(trade);
    kit(world, trays, own(0.722, 0.3), yaw);
    let row = KitPiece::new("wares", L).sized([2.1, 0.4, 0.2]).seed(trade);
    kit(world, row, own(1.004, -0.69), yaw);
}

/// The market's stalls, in three rings round the statue with walks between, open on the four
/// ways in: where each stands, the way its counter looks, and its own dice (its place in its
/// ring, its ring, and their roll).
fn stalls() -> Vec<(DVec3, f64, (i32, i32, u32))> {
    let (mid, reach) = plaza();
    // Half the plaza, less the room the stalls need at its edge: they stand as close as
    // their cloths allow, with a walk between one ring and the next.
    let (x, z) = (reach.x - 2.2, reach.z - 2.1);
    let rings = if marks() {
        [
            (x, z, 21),
            (x * 0.735, z * 0.69, 14),
            (x * 0.465, z * 0.385, 8),
        ]
    } else {
        let (x, z) = (reach.x - 4.4, reach.z - 4.0);
        [(x, z, 18), (x * 0.73, z * 0.7, 13), (x * 0.45, z * 0.4, 8)]
    };
    let mut out = Vec::new();
    for (ring, (rx, rz, n)) in rings.into_iter().enumerate() {
        // As far from one stall to the next all the way round (even steps of the angle
        // crowd them at the two narrow ends).
        let fine = 720;
        let mut way = vec![0.0];
        for q in 0..fine {
            let t = (q as f64 + 0.5) / fine as f64 * TAU;
            way.push(way[q] + (t.cos() * rx).hypot(t.sin() * rz));
        }
        for k in 0..n {
            let share = (k as f64 + 0.5) / n as f64 * way[fine];
            let t = way.partition_point(|&w| w < share) as f64 / fine as f64 * TAU;
            // The ways in from the four sides stay open.
            let off = (t / FRAC_PI_2).round() * FRAC_PI_2 - t;
            if ring == 0 && off.abs() < 0.2 {
                continue;
            }
            let h = hash(k, ring as i32, 80);
            let jitter = |s: u32| ((h >> s) % 100) as f64 / 100.0 - 0.5;
            let p = DVec3::new(
                t.sin() * rx + jitter(0) * 0.4,
                0.0,
                t.cos() * rz + jitter(7) * 0.3,
            );
            // The outer ring looks in, the middle ring out at it across the walk between,
            // and the inner ring in at the statue.
            let toward = if ring == 1 { p } else { -p };
            // (Square to the plaza more than to the middle, as tents pitched in rows are.)
            let round = toward.x.atan2(toward.z);
            let square = (round / FRAC_PI_2).round() * FRAC_PI_2;
            let yaw = square + (round - square) * 0.75 + jitter(14) * 0.14;
            out.push((mid + p, yaw, (k, ring as i32, h)));
        }
    }
    out
}

/// Knot Square: the statue on its plinth in the middle of the plaza, and the market round it.
fn square(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    let (mid, reach) = plaza();
    let plinth = KitPiece::new("plinth", Style::Stone).sized([2.6, 2.4, 2.6]);
    let top = plinth.size().y as f64;
    kit(world, plinth, mid, 0.0);
    part(world, "statue", mid + v(0.0, top, 0.0), 0.0, 2.0);
    for (at, yaw, (k, ring, h)) in stalls() {
        let jitter = |s: u32| ((h >> s) % 100) as f64 / 100.0 - 0.5;
        // Three in four trade under a tent, blue, red or unbleached: the picture's sea of
        // peaked cloths. The rest have a counter with an awning.
        let roll = hash(k, ring, 82);
        if marks() && roll % 100 < 76 {
            let size = |s: u32| ((roll >> s) % 10) as f32 * 0.045;
            let tent = KitPiece::new("market_tent", L)
                .sized([2.9 + size(8), 3.0 + size(12) * 1.7, 2.65 + size(16)])
                .seed((roll >> 20) % 6 + 25 * ((roll >> 24) % 3));
            kit(world, tent, at, yaw);
            continue;
        }
        let s = 0.95 + 0.12 * (jitter(21) + 0.5);
        let cloth = stall(sizes, hash(k, ring, 81));
        part(world, cloth, at, yaw, s as f32);
        wares(world, at, yaw, s, hash(k, ring, 191));
        let side = DQuat::from_rotation_y(yaw) * v(2.1, 0.0, 0.3 + jitter(3));
        good(world, b'K', at + side, h);
        if h & 1 == 0 {
            good(world, b'K', at - side, h >> 3);
        }
    }
    // Lamps at the plaza's corners and on the walk between the rings.
    for (k, (x, z)) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let corner = v(x * (reach.x - 1.4), 0.0, z * (reach.z - 1.4));
        post(world, sizes, mid + corner, k as f64 * 1.7);
        let walk = v(x * reach.x * 0.53, 0.0, z * reach.z * 0.54);
        post(world, sizes, mid + walk, k as f64 * 2.3 + 0.8);
    }
}

thread_local! {
    /// The boats set on the water since the list was last emptied: where each lies, whether
    /// it carries a lantern and whether that lantern has a light of its own (for the log,
    /// and for tests).
    static AFLOAT: std::cell::RefCell<Vec<(DVec3, bool, bool)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// How many boat lanterns get a light of their own: the renderer tiles 256 lamps a view and
/// the city's posts take nearly all of them, so the rest only glow.
const BOAT_LIGHTS: usize = 6;

/// A boat on the water at `at`, lying along `along`. `lit` boats in a hundred carry a
/// lantern on a pole for the evening (a boat under way nearly always, a moored one now and
/// then); `VANTRESS_BOATS=dark` leaves the lanterns off.
fn boat(world: &mut World, sizes: &Sizes, name: &str, at: DVec3, along: DVec3, lit: u32) {
    let Some([w, _, d]) = sizes.get(name) else {
        return;
    };
    // The skiff's model lies along x, the cargo boat's along z.
    let (yaw, draught) = match name {
        "skiff" => ((-along.z).atan2(along.x), 0.22),
        _ => (along.x.atan2(along.z), 0.4),
    };
    part(
        world,
        name,
        DVec3::new(at.x, water_y() - draught, at.z),
        yaw,
        1.0,
    );
    let h = hash((at.x * 9.0) as i32, (at.z * 9.0) as i32, 95);
    let lantern = boat_lanterns() && h % 100 < lit;
    let mut light = false;
    if lantern {
        // Stepped just inside the bow or the stern, leaning out over one side: before the
        // wicker tilt of a cargo boat, on the end thwart of a skiff.
        let fore = along.normalize_or_zero();
        let side = DVec3::new(-fore.z, 0.0, fore.x);
        let end = if h & 0x100 == 0 { 1.0 } else { -1.0 };
        let hand = if h & 0x200 == 0 { 1.0 } else { -1.0 };
        let (len, wide, foot, tall) = match name {
            "skiff" => (w, d, 0.2, 1.9 + (h >> 12) as f64 % 4.0 * 0.1),
            _ => (d, w, 0.3, 2.5 + (h >> 12) as f64 % 4.0 * 0.1),
        };
        let step = at + fore * (end * (len * 0.5 - 0.75)) + side * (hand * wide * 0.22);
        let step = DVec3::new(step.x, water_y() + foot, step.z);
        // (The piece leans toward its +x: turned to lean out over that side.)
        let out = side * hand;
        let turn = (-out.z).atan2(out.x);
        let storm = if (h >> 10).is_multiple_of(3) {
            rafts::STORM
        } else {
            0
        };
        let pole = KitPiece::new("boat_lamp", L)
            .sized([0.7, tall as f32, 0.3])
            .seed(h % 4 * 25)
            .flags(storm);
        kit(world, pole, step, turn);
        // The first few under way get a light as well: warm on the hull and on the water.
        let lights = AFLOAT.with(|a| a.borrow().iter().filter(|b| b.2).count());
        if lit >= 80 && lights < BOAT_LIGHTS {
            let lean = 0.13 * tall + 0.46;
            lamp(
                world,
                step + out * lean + DVec3::Y * (tall - 0.5),
                900.0,
                9.0,
            );
            light = true;
        }
    }
    if lantern && std::env::var("VANTRESS_BOATS").is_ok_and(|v| v == "tell") {
        engine::core::log::info!(
            "vantress: {name} with a lantern at {:.1} {:.1}, heading {:.1} {:.1}{}",
            at.x,
            at.z,
            along.x,
            along.z,
            if light { ", lit" } else { "" }
        );
    }
    AFLOAT.with(|a| a.borrow_mut().push((at, lantern, light)));
}

/// Whether boats carry lanterns (`VANTRESS_BOATS=dark`: none do, as before; `=tell` logs
/// where each lantern is).
fn boat_lanterns() -> bool {
    std::env::var("VANTRESS_BOATS").map_or(true, |v| v != "dark")
}

/// A boat's width across.
fn beam(sizes: &Sizes, name: &str) -> f64 {
    sizes.get(name).map_or(1.8, |s| s[0].min(s[2]))
}

/// A plank walk floating between two decks or out from one: `len` long, turned `yaw`.
fn boardwalk(world: &mut World, mid: DVec3, len: f64, width: f64, yaw: f64, seed: u32) {
    let walk = KitPiece::new("raft", L)
        .sized([len as f32, 0.5, width as f32])
        .seed(seed % 100)
        .flags(31);
    kit(
        world,
        walk,
        DVec3::new(mid.x, water_y() + DECK - 0.07, mid.z),
        yaw,
    );
}

/// A way over the water from one raft to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// A humpbacked timber bridge on piles: a ward's main way, with boats under it.
    PileBridge,
    /// Planks on ropes.
    RopeBridge,
    /// Two rope bridges that meet on a staging raft in the middle of a wide channel.
    Staged,
    /// A level plank walk on piles.
    PileWalk,
    /// A punt pulled along a rope.
    Ferry,
    /// Floating planks inside an island, over a basin or a notch.
    Planks,
}

/// One crossing: what it is, the rafts it joins (the west one first, or the north one),
/// where on their sides it lands (meters from their middles, south or east) and whether it
/// is the first between its two islands (those carry lanterns).
#[derive(Debug, Clone, Copy)]
struct Crossing {
    way: Way,
    from: (i32, i32),
    to: (i32, i32),
    slide: f64,
    main: bool,
}

impl Crossing {
    /// It runs east (else south).
    fn east(&self) -> bool {
        self.from.1 == self.to.1
    }

    /// How wide it is where it comes ashore, meters.
    fn width(&self) -> f64 {
        match self.way {
            Way::PileBridge => 2.8,
            Way::RopeBridge | Way::Staged => 1.5,
            Way::PileWalk => 2.0,
            Way::Ferry => 2.4,
            Way::Planks => 2.6,
        }
    }

    /// Its ends, on the edges of the two decks.
    fn ends(&self) -> (DVec3, DVec3) {
        let (a, b) = (
            centre(self.from.0, self.from.1),
            centre(self.to.0, self.to.1),
        );
        let (out, along) = if self.east() {
            (DVec3::X * RAFT.0 * 0.5, DVec3::Z)
        } else {
            (DVec3::Z * RAFT.1 * 0.5, DVec3::X)
        };
        (a + out + along * self.slide, b - out + along * self.slide)
    }
}

/// The island each raft is of: the rafts reached from it deck to deck.
fn islands() -> HashMap<(i32, i32), usize> {
    let mut of = HashMap::new();
    let mut count = 0;
    for j in 0..MAP.len() as i32 {
        for i in 0..MAP[0].len() as i32 {
            if !present(i, j) || of.contains_key(&(i, j)) {
                continue;
            }
            of.insert((i, j), count);
            let mut open = vec![(i, j)];
            while let Some((a, b)) = open.pop() {
                for (da, db) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let next = (a + da, b + db);
                    if present(next.0, next.1) && !of.contains_key(&next) {
                        of.insert(next, count);
                        open.push(next);
                    }
                }
            }
            count += 1;
        }
    }
    of
}

/// Where a crossing may come ashore on one side of a raft.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Landing {
    /// Nowhere: the backs of its houses, or a landmark's flank.
    Shut,
    /// Anywhere along it.
    Open,
    /// On the lane before its houses, this far from the side's middle.
    Lane(f64),
}

/// How raft (`i`, `j`) takes a crossing on its side toward `side`.
fn landing(sizes: &Sizes, i: i32, j: i32, side: (i32, i32)) -> Landing {
    let front = |turns: u8| [(0, 1), (1, 0), (0, -1), (-1, 0)][turns as usize % 4];
    match use_of(sizes, i, j) {
        Use::Square | Use::Yard | Use::Tanks => Landing::Open,
        Use::Landmark => {
            let turns = landmark(i, j).map_or(0, |k| LANDMARKS[k].2);
            if front(turns) == side {
                Landing::Open
            } else {
                Landing::Shut
            }
        }
        Use::Row => {
            let f = front(facing(i, j));
            if f == side {
                Landing::Open
            } else if f == (-side.0, -side.1) {
                Landing::Shut
            } else {
                let depth = if f.0 == 0 { RAFT.1 } else { RAFT.0 };
                Landing::Lane((f.0 + f.1) as f64 * (depth * 0.5 - 1.3))
            }
        }
    }
}

/// Every way over the water: between each two islands a channel or two apart, a main
/// crossing and others spaced along the water they share, landing where the decks are
/// open (a lane, a yard, a house's front, never its back); and floating planks over one
/// basin in three inside an island. Knot Square's and Argent Heights' main ways are pile
/// bridges, the other wards' rope bridges; a channel two rafts wide gets a pile walk (a
/// long pile bridge from the Heights), then a ferry at the Raftworks and the prison, or
/// two rope bridges by way of a staging raft.
fn crossings(sizes: &Sizes) -> Vec<Crossing> {
    struct Found {
        from: (i32, i32),
        to: (i32, i32),
        east: bool,
        gap: i32,
        slide: Option<f64>,
    }
    impl Found {
        /// Where along the shared water it is.
        fn pos(&self) -> i32 {
            if self.east { self.from.1 } else { self.from.0 }
        }
    }
    let island = islands();
    let mut out = Vec::new();
    let mut pairs: BTreeMap<(usize, usize), Vec<Found>> = BTreeMap::new();
    for j in 0..MAP.len() as i32 {
        for i in 0..MAP[0].len() as i32 {
            if !present(i, j) {
                continue;
            }
            for (di, dj) in [(1, 0), (0, 1)] {
                let water = |n: i32| !present(i + di * n, j + dj * n);
                let Some(gap) = (1..=2).find(|&n| (1..=n).all(water) && !water(n + 1)) else {
                    continue;
                };
                let to = (i + di * (gap + 1), j + dj * (gap + 1));
                let h = hash(i * 2 + di, j, 90);
                let half = if di != 0 { RAFT.1 } else { RAFT.0 } * 0.5;
                let free = (((h >> 8) % 1000) as f64 / 500.0 - 1.0) * (half - 2.0);
                let (a, b) = (island[&(i, j)], island[&to]);
                if a == b {
                    if gap == 1 && h % 100 < 34 {
                        out.push(Crossing {
                            way: Way::Planks,
                            from: (i, j),
                            to,
                            slide: free,
                            main: false,
                        });
                    }
                    continue;
                }
                let near = landing(sizes, i, j, (di, dj));
                let far = landing(sizes, to.0, to.1, (-di, -dj));
                let slide = match (near, far) {
                    (Landing::Shut, _) | (_, Landing::Shut) => None,
                    (Landing::Open, Landing::Open) => Some(free),
                    (Landing::Lane(s), Landing::Open) | (Landing::Open, Landing::Lane(s)) => {
                        Some(s)
                    }
                    (Landing::Lane(s), Landing::Lane(t)) => ((s - t).abs() < 0.5).then_some(s),
                };
                pairs.entry((a.min(b), a.max(b))).or_default().push(Found {
                    from: (i, j),
                    to,
                    east: di != 0,
                    gap,
                    slide,
                });
            }
        }
    }
    let letters = |f: &Found| [cell(f.from.0, f.from.1), cell(f.to.0, f.to.1)];
    for found in pairs.values() {
        // The narrowest water, and of the places there the ones with open landings; where
        // every landing is shut, the narrowest water all the same.
        let open = |f: &&Found| f.slide.is_some();
        let narrow = found
            .iter()
            .filter(open)
            .map(|f| f.gap)
            .min()
            .or_else(|| found.iter().map(|f| f.gap).min())
            .unwrap_or(1);
        let mut good: Vec<&Found> = found
            .iter()
            .filter(|f| f.gap == narrow)
            .filter(open)
            .collect();
        if good.is_empty() {
            good = found.iter().filter(|f| f.gap == narrow).collect();
        }
        good.sort_by_key(|f| (f.east, f.pos()));
        // The main one: on the statue's row or column where that crosses here, else a third
        // of the way along. Then up to two more, the furthest from it first, two rafts apart.
        let route = |f: &Found| if f.east { MID.1 } else { MID.0 };
        let main = good
            .iter()
            .position(|f| f.pos() == route(f))
            .unwrap_or((good.len() - 1) / 3);
        let mut picks = vec![good[main]];
        let mut rest: Vec<&Found> = good.clone();
        rest.sort_by_key(|f| -(f.pos() - good[main].pos()).abs());
        for f in &rest {
            let apart = picks
                .iter()
                .all(|p| p.east != f.east || (p.pos() - f.pos()).abs() >= 2);
            if apart && picks.len() < 3 {
                picks.push(f);
            }
        }
        // Where the shared water is too short for that, a second one beside the first.
        if picks.len() == 1
            && let Some(f) = rest.iter().find(|f| f.from != picks[0].from)
        {
            picks.push(f);
        }
        for (k, f) in picks.into_iter().enumerate() {
            let wards = letters(f);
            let has = |ward: u8| wards.contains(&ward);
            let way = match (f.gap, k) {
                (1, 0) if has(b'K') || has(b'A') => Way::PileBridge,
                (1, _) => Way::RopeBridge,
                (_, 0) if has(b'A') => Way::PileBridge,
                (_, 0) => Way::PileWalk,
                (_, 1) if has(b'W') || has(b'P') => Way::Ferry,
                _ => Way::Staged,
            };
            out.push(Crossing {
                way,
                from: f.from,
                to: f.to,
                slide: f.slide.unwrap_or(0.0),
                main: k == 0,
            });
        }
    }
    out
}

/// Builds one crossing.
fn cross(world: &mut World, c: &Crossing) {
    let v = DVec3::new;
    let (a, b) = c.ends();
    let (mid, len) = ((a + b) * 0.5, a.distance(b));
    // A piece's length runs along its x: east as it stands, south turned a quarter.
    let yaw = if c.east() { 0.0 } else { -FRAC_PI_2 };
    let seed = hash(c.from.0, c.from.1, 92);
    let rope = |world: &mut World, a: DVec3, b: DVec3, lit: bool| {
        let len = a.distance(b);
        let bridge = KitPiece::new("rope_bridge", L)
            .sized([len as f32, (0.2 + len * 0.03) as f32, c.width() as f32])
            .seed(seed % 8 * 25)
            .flags(if lit { rafts::BRIDGE_LANTERNS } else { 0 });
        kit(world, bridge, (a + b) * 0.5, yaw);
    };
    match c.way {
        Way::PileBridge => {
            let rise = (0.5 + len * 0.055).min(1.9);
            let bridge = KitPiece::new("pile_bridge", L)
                .sized([len as f32 + 0.3, rise as f32, c.width() as f32])
                .seed(seed % 8 * 25)
                .flags(spans::LANTERNS);
            kit(world, bridge, mid, yaw);
            lamp(world, mid + v(0.0, rise + 1.9, 0.0), 1800.0, 14.0);
        }
        Way::RopeBridge => rope(world, a, b, c.main),
        Way::Staged => {
            // The staging raft keeps the rope bridges long enough for their gates.
            let side = if c.east() { 4.4 } else { 3.2 };
            let along = (b - a) / len;
            let stage = KitPiece::new("raft", L)
                .sized([side as f32, DECK as f32, side as f32])
                .seed(seed % 100)
                .flags(1);
            kit(world, stage, mid, 0.0);
            let corner = v(side * 0.5 - 0.45, 0.0, side * 0.5 - 0.45);
            kit(
                world,
                KitPiece::new("lantern", L).seed(seed % 7),
                mid + DQuat::from_rotation_y(yaw) * corner,
                0.0,
            );
            rope(world, a, mid - along * (side * 0.5), c.main);
            rope(world, mid + along * (side * 0.5), b, c.main);
        }
        Way::PileWalk => {
            let walk = KitPiece::new("pile_walk", L)
                .sized([len as f32 + 0.3, 0.4, c.width() as f32])
                .seed(seed % 8 * 25);
            kit(world, walk, mid, yaw);
        }
        Way::Ferry => {
            let ferry = KitPiece::new("ferry", L)
                .sized([len as f32, 0.5, c.width() as f32])
                // Somewhere in the middle of its crossing.
                .seed(3 + seed % 5 + (seed >> 8) % 4 * 25);
            kit(world, ferry, mid, yaw);
        }
        Way::Planks => boardwalk(world, mid, len + 0.5, c.width(), yaw, seed),
    }
}

/// What a ward's water carries most of: a number from 0 to 99 picks duckweed, scum or oil.
fn floating(letter: u8, roll: u32) -> u32 {
    let (weed, scum) = match letter {
        b'W' | b'F' | b'P' => (30, 70),
        b'Y' => (25, 90),
        b'A' => (80, 100),
        _ => (50, 90),
    };
    if roll < weed {
        mats::DUCKWEED
    } else if roll < scum {
        mats::FOAM
    } else {
        mats::SLICK
    }
}

/// A mat on the water at (`x`, `z`), `len` by `wide`, its length turned `yaw`.
fn mat(world: &mut World, at: DVec3, len: f32, wide: f32, yaw: f64, kind: u32, seed: u32) {
    let piece = KitPiece::new("scum", L)
        .sized([len, 0.02, wide])
        .seed(seed % 6 * 25)
        .flags(kind);
    kit(world, piece, DVec3::new(at.x, 0.0, at.z), yaw);
}

/// The sump the city floats in: duckweed, scum and oil lying against the hulls, thick in
/// the corners and the narrow channels where nothing moves them on, carpets of duckweed
/// adrift on the open water round the city, and the drains that feed it all.
fn sump(world: &mut World, sizes: &Sizes, cells: &[(i32, i32)]) {
    let v = DVec3::new;
    // The water lays its own skin; the kit's mats are for water without one.
    let mats_too = std::env::var("VANTRESS_SKIN").as_deref() == Ok("kit");
    const LENGTHS: [f32; 4] = [3.0, 4.5, 6.0, 8.0];
    const WIDTHS: [f32; 3] = [0.9, 1.4, 2.0];
    for &(i, j) in cells.iter().filter(|&&(i, j)| present(i, j)) {
        let c = centre(i, j);
        let letter = cell(i, j);
        for (k, (di, dj)) in [(0, 1), (1, 0), (0, -1), (-1, 0)].into_iter().enumerate() {
            if present(i + di, j + dj) {
                continue;
            }
            let out = v(di as f64, 0.0, dj as f64);
            let along = v(-dj as f64, 0.0, di as f64);
            let (half, side) = if di != 0 {
                (RAFT.0 * 0.5, RAFT.1 * 0.5)
            } else {
                (RAFT.1 * 0.5, RAFT.0 * 0.5)
            };
            // Up to two mats against this side of the hull, their length along it.
            for (m, share) in [62, 30].into_iter().enumerate() {
                let h = hash(i * 4 + k as i32, j * 2 + m as i32, 110);
                if !mats_too || h % 100 >= share {
                    continue;
                }
                let len = LENGTHS[((h >> 12) % 4) as usize];
                let wide = WIDTHS[((h >> 14) % 3) as usize];
                let slide =
                    (((h >> 16) % 1000) as f64 / 500.0 - 1.0) * (side - len as f64 * 0.35).max(0.0);
                let at = c + out * (half + wide as f64 * 0.42) + along * slide;
                let yaw = if di != 0 { FRAC_PI_2 } else { 0.0 };
                let kind = floating(letter, (h >> 7) % 100);
                mat(world, at, len, wide, yaw, kind, h >> 26);
            }
            // A drain through the hull on one house raft's side in seven; the tanners' yards
            // and the prison have more to be rid of.
            let h = hash(i * 4 + k as i32, j, 113);
            let drains = match (use_of(sizes, i, j), letter) {
                (_, b'Y' | b'P') => 34,
                (Use::Row, _) => 14,
                _ => 0,
            };
            if h % 100 < drains {
                let slide = (((h >> 8) % 1000) as f64 / 500.0 - 1.0) * (side - 1.5);
                let at = c + out * (half - 0.02) + along * slide;
                let mut drain = KitPiece::new("outfall", L)
                    .sized([0.4, DECK as f32, 1.6])
                    .seed(h % 5 * 25)
                    .flags(if works() { mats::POURS } else { 0 });
                if !mats_too {
                    // No fan of kit scum under it: the water's skin gathers there.
                    drain.size[2] = -1.0;
                }
                let pipe = kit(world, drain, at, (di as f64).atan2(dj as f64));
                // What it lets out stains the water where it lands (the water's own drains):
                // the tanners' spent bark liquor, rust brown and the most of it; the prison's
                // one sewer; soap and lime milk from the wash houses of Argent Heights; a
                // house's grey-brown slops everywhere else.
                let share = ((h >> 20) % 100) as f32 / 100.0;
                let (waste, flow_l_s) = match letter {
                    b'Y' => (Waste::Tannery, 6.0 + 8.0 * share),
                    b'P' => (Waste::Sewage, 9.0),
                    b'A' => (Waste::Lime, 1.5 + 2.0 * share),
                    _ => (Waste::Sewage, 1.0 + 3.5 * share),
                };
                world.entity_mut(pipe).insert(WaterOutfall {
                    waste,
                    flow_l_s,
                    reach_m: 0.7,
                });
                // (With its mouth told, the water draws the stream that pours from it.)
                if works() {
                    world
                        .entity_mut(pipe)
                        .insert(OutfallMouth(mats::OUTFALL_MOUTH));
                }
            }
        }
    }
    if !mats_too {
        return;
    }
    // The water itself: a mat pushed into every corner and narrow channel, and carpets
    // adrift within a few rafts' lengths of the city.
    let cols = MAP[0].len() as i32;
    let rows = MAP.len() as i32;
    for j in -3..rows + 3 {
        for i in -3..cols + 3 {
            if present(i, j) {
                continue;
            }
            let h = hash(i, j, 112);
            let decks: Vec<(i32, i32)> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .filter(|&(a, b)| present(i + a, j + b))
                .collect();
            let c = centre(i, j);
            if decks.len() >= 2 && h % 100 < 72 {
                // Pushed toward the decks: into the corner, or to one side of a channel.
                let (mut px, mut pz) = (0.0, 0.0);
                for &(a, b) in &decks {
                    px += a as f64;
                    pz += b as f64;
                }
                if px == 0.0 && pz == 0.0 {
                    let (a, b) = decks[(h >> 8) as usize % decks.len()];
                    (px, pz) = (a as f64, b as f64);
                }
                let len = 6.0 + ((h >> 10) % 3) as f32 * 1.5;
                let wide = 3.0 + ((h >> 13) % 3) as f32;
                let at = c + v(
                    px.signum() * px.abs().min(1.0) * (RAFT.0 * 0.5 - len as f64 * 0.45),
                    0.0,
                    pz.signum() * pz.abs().min(1.0) * (RAFT.1 * 0.5 - wide as f64 * 0.45),
                );
                let near = decks[0];
                let kind = floating(cell(i + near.0, j + near.1), (h >> 17) % 100);
                mat(world, at, len, wide, 0.0, kind, h >> 26);
                continue;
            }
            let reach = |r: i32| (-r..=r).any(|a| (-r..=r).any(|b| present(i + a, j + b)));
            let share = if reach(2) {
                10
            } else if reach(4) {
                4
            } else {
                0
            };
            if h % 100 < share {
                // Windrows: long and narrow, all lying the way the wind has drawn them out.
                let len = 10.0 + ((h >> 10) % 3) as f32 * 3.0;
                let wide = 2.5 + ((h >> 13) % 3) as f32 * 0.75;
                let at = c + v(
                    (unit(i, j, 114) - 0.5) * RAFT.0,
                    0.0,
                    (unit(i, j, 115) - 0.5) * RAFT.1,
                );
                let yaw = -0.32 + ((h >> 17) % 3) as f64 * 0.06;
                mat(world, at, len, wide, yaw, mats::DUCKWEED, h >> 26);
            }
        }
    }
}

/// Which of raft (`i`, `j`)'s mooring posts stand in the way where the crossings land on it:
/// the raft piece's flags that leave them out.
fn landing_posts(ways: &[Crossing], i: i32, j: i32) -> u32 {
    let mut flags = 0;
    for c in ways {
        let step = if c.east() { (1, 0) } else { (0, 1) };
        let side = if c.from == (i, j) {
            step
        } else if c.to == (i, j) {
            (-step.0, -step.1)
        } else {
            continue;
        };
        // Half its width, and room for a shoulder.
        let half = c.width() * 0.5 + 0.45;
        for (k, (sx, sz)) in [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().enumerate() {
            // The two posts of this corner that stand along the side it lands on.
            let (sign, reach, beside) = match side {
                (di, 0) if di == sx => (sz, RAFT.1 * 0.5, rafts::NO_POST_Z),
                (0, dj) if dj == sz => (sx, RAFT.0 * 0.5, rafts::NO_POST_X),
                _ => continue,
            };
            let corner = reach - rafts::POST_IN as f64;
            for (at, flag) in [
                (corner, rafts::NO_CORNER),
                (corner - rafts::POST_APART as f64, beside),
            ] {
                if (sign as f64 * at - c.slide).abs() < half {
                    flags |= flag << k;
                }
            }
        }
    }
    flags
}

/// The decks. A raft has its mooring posts only at corners that look on water, and none
/// where one of the crossings `ways` lands.
fn decks(world: &mut World, cells: &[(i32, i32)], ways: &[Crossing]) {
    let v = DVec3::new;
    for &(i, j) in cells.iter().filter(|&&(i, j)| present(i, j)) {
        let mut flags = 1 | landing_posts(ways, i, j);
        for (k, (sx, sz)) in [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().enumerate() {
            if present(i + sx, j) && present(i, j + sz) && present(i + sx, j + sz) {
                flags |= 2 << k;
            }
        }
        // An old deck comes in four times the layouts of a new one (sixteen): neighbours
        // are not stained, patched and overgrown alike. (Each layout is a mesh of its own
        // for every set of corners: a layout to every raft cost half a gigabyte.)
        let (seed, flags) = if worn() {
            (hash(i, j, 22) % 400, flags)
        } else {
            (hash(i, j, 22) % 100, flags | rafts::FRESH)
        };
        let raft = KitPiece::new("raft", L)
            .sized([RAFT.0 as f32, DECK as f32, RAFT.1 as f32])
            .seed(seed)
            .flags(flags);
        let lift = (unit(i, j, 23) - 0.5) * 0.05;
        let yaw = (unit(i, j, 24) - 0.5) * 0.012;
        kit(world, raft, centre(i, j) + v(0.0, lift, 0.0), yaw);
    }
}

/// A raft's side: the raft on the map and the step off it (east, south).
type Side = ((i32, i32), (i32, i32));

/// A mast with a crow's nest: where its foot is, how tall it stands, the side of the raft
/// it stands off, and whether it is one of a channel's twins.
#[derive(Debug, Clone, Copy)]
struct Mast {
    at: DVec3,
    tall: f64,
    side: Side,
    twin: bool,
}

impl Mast {
    /// Where its lines are made fast: over the nest's rail.
    fn top(&self) -> DVec3 {
        self.at + DVec3::Y * (self.tall - 0.8)
    }
}

/// A rope walk over a channel: twin masts of a height on the quays of two islands that
/// face each other, a tightrope from nest to nest. The sides they stand off, the west one
/// first (or the north one), how far along those sides from their middles (south or east),
/// and how tall they are.
#[derive(Debug, Clone, Copy)]
struct Twin {
    from: Side,
    to: Side,
    slide: f64,
    tall: f64,
}

impl Twin {
    /// Where the mast off `side` stands, at the water's level.
    fn foot(side: Side, slide: f64) -> DVec3 {
        let ((i, j), (di, dj)) = side;
        let out = DVec3::new(di as f64, 0.0, dj as f64);
        let along = DVec3::new(dj.abs() as f64, 0.0, di.abs() as f64);
        let half = if di != 0 { RAFT.0 } else { RAFT.1 } * 0.5;
        centre(i, j) + out * (half + 1.15) + along * slide - DVec3::Y * 0.2
    }

    fn feet(&self) -> (DVec3, DVec3) {
        (
            Self::foot(self.from, self.slide),
            Self::foot(self.to, self.slide),
        )
    }
}

/// What the ways over the water take of the quays: the sides the crossings land on and just
/// where (the spot, the way inland and half its width), the open water they span, and the
/// channels' twin masts.
#[derive(Default)]
struct Quays {
    landed: HashSet<Side>,
    ashore: Vec<(DVec3, DVec3, f64)>,
    spanned: HashSet<(i32, i32)>,
    twins: Vec<Twin>,
    /// The boat yards' sides with a slipway down into the water.
    slips: HashSet<Side>,
}

impl Quays {
    fn of(sizes: &Sizes, ways: &[Crossing]) -> Self {
        let mut q = Self::default();
        for c in ways {
            let step = if c.east() { (1, 0) } else { (0, 1) };
            q.landed.insert((c.from, step));
            q.landed.insert((c.to, (-step.0, -step.1)));
            let (a, b) = c.ends();
            let inland = DVec3::new(-step.0 as f64, 0.0, -step.1 as f64);
            let half = c.width() * 0.5;
            q.ashore.extend([(a, inland, half), (b, -inland, half)]);
            let mut at = (c.from.0 + step.0, c.from.1 + step.1);
            while at != c.to {
                q.spanned.insert(at);
                at = (at.0 + step.0, at.1 + step.1);
            }
        }
        // (`VANTRESS_TWINS=off`: the city before its rope walks, for a picture.)
        if high() && std::env::var("VANTRESS_TWINS").as_deref() != Ok("off") {
            q.twins = twins(sizes, ways);
            for t in &q.twins {
                let step = t.from.1;
                let mut at = (t.from.0.0 + step.0, t.from.0.1 + step.1);
                while at != t.to.0 {
                    q.spanned.insert(at);
                    at = (at.0 + step.0, at.1 + step.1);
                }
            }
        }
        q.slips = slipways(sizes, &q);
        for ((i, j), (di, dj)) in q.slips.clone() {
            q.spanned.insert((i + di, j + dj));
        }
        q
    }

    /// Whether a thing `wide` across at `p` stands in the way of who comes ashore.
    fn stood_in(&self, p: DVec3, wide: f64) -> bool {
        self.ashore.iter().any(|&(at, inland, half)| {
            let rel = (p - at).with_y(0.0);
            let (deep, beside) = (rel.dot(inland), rel.x * inland.z - rel.z * inland.x);
            (-0.5..2.6).contains(&(deep - wide * 0.5)) && beside.abs() < half + wide * 0.5 + 0.2
        })
    }

    /// The twin mast that stands off `side`: how far along it, and how tall.
    fn twin(&self, side: Side) -> Option<(f64, f64)> {
        self.twins
            .iter()
            .find(|t| t.from == side || t.to == side)
            .map(|t| (t.slide, t.tall))
    }
}

/// The Raftworks' slipways: on the yards with no crane that lie on two rafts' width of open
/// water where nothing lands, one to a yard, its south side before the others.
fn slipways(sizes: &Sizes, quays: &Quays) -> HashSet<Side> {
    let mut out = HashSet::new();
    if !marks() {
        return out;
    }
    for j in 0..MAP.len() as i32 {
        for i in 0..MAP[0].len() as i32 {
            if !present(i, j)
                || cell(i, j) != b'W'
                || use_of(sizes, i, j) != Use::Yard
                || crane_yard(sizes, i, j)
            {
                continue;
            }
            let free = [(0, 1), (-1, 0), (1, 0), (0, -1)]
                .into_iter()
                .find(|&step| {
                    let (di, dj) = step;
                    (1..=2).all(|n| !present(i + di * n, j + dj * n))
                        && !quays.landed.contains(&((i, j), step))
                        && quays.twin(((i, j), step)).is_none()
                        && !quays.spanned.contains(&(i + di, j + dj))
                });
            if let Some(step) = free {
                out.insert(((i, j), step));
            }
        }
    }
    out
}

/// The channels' rope walks: between each two islands a crossing joins, twin masts where
/// their quays face each other over up to three rafts of water, a tightrope from nest to
/// nest. They stand
/// on quays no crossing lands on where the islands have such, over the narrowest water
/// there, before a lane or a yard rather than behind a row of houses, and as far along the
/// water from the crossings as the islands allow; where every quay is taken, at the end of
/// one a crossing leaves room on. With them every island is reached from its neighbours
/// over the roofs, and left the same way.
fn twins(sizes: &Sizes, ways: &[Crossing]) -> Vec<Twin> {
    let island = islands();
    // Where along its side each crossing lands.
    let landed: HashMap<Side, f64> = ways
        .iter()
        .flat_map(|c| {
            let step = if c.east() { (1, 0) } else { (0, 1) };
            [
                ((c.from, step), c.slide),
                ((c.to, (-step.0, -step.1)), c.slide),
            ]
        })
        .collect();
    // Each place two islands face each other: what speaks against it (crossings on its
    // quays, backs of houses, the water's width, a crossing close by along the water, and
    // a roll of its own), then its quays and where along them the masts stand. The place
    // with the least against it is taken.
    type Place = ((usize, usize, i32, i32, u32), Side, Side, f64);
    let mut places: BTreeMap<(usize, usize), Vec<Place>> = BTreeMap::new();
    for j in 0..MAP.len() as i32 {
        for i in 0..MAP[0].len() as i32 {
            if !present(i, j) {
                continue;
            }
            for (di, dj) in [(1, 0), (0, 1)] {
                let water = |n: i32| !present(i + di * n, j + dj * n);
                let Some(gap) = (1..=3).find(|&n| (1..=n).all(water) && !water(n + 1)) else {
                    continue;
                };
                let to = (i + di * (gap + 1), j + dj * (gap + 1));
                let (a, b) = (island[&(i, j)], island[&to]);
                // (Islands a crossing joins: neighbours, as those on foot know them.)
                let joined = |c: &Crossing| {
                    let (x, y) = (island[&c.from], island[&c.to]);
                    (x, y) == (a, b) || (x, y) == (b, a)
                };
                if a == b || !ways.iter().any(joined) {
                    continue;
                }
                let (near, far): (Side, Side) = (((i, j), (di, dj)), (to, (-di, -dj)));
                let h = hash(i * 2 + di, j, 152);
                let half = if di != 0 { RAFT.1 } else { RAFT.0 } * 0.5;
                let taken: Vec<f64> = [near, far]
                    .iter()
                    .filter_map(|side| landed.get(side).copied())
                    .collect();
                let away = |slide: f64| {
                    taken
                        .iter()
                        .map(|t| (t - slide).abs())
                        .fold(f64::MAX, f64::min)
                };
                let slide = if taken.is_empty() {
                    (((h >> 10) % 1000) as f64 / 500.0 - 1.0) * (half - 2.4)
                } else if away(half - 1.3) >= away(1.3 - half) {
                    half - 1.3
                } else {
                    1.3 - half
                };
                // (A mast's stand and a bridge's head want three meters between them.)
                if away(slide) < 3.0 {
                    continue;
                }
                let shut = [near, far]
                    .into_iter()
                    .filter(|&((x, y), step)| landing(sizes, x, y, step) == Landing::Shut)
                    .count();
                let pos = |from: (i32, i32)| if di != 0 { from.1 } else { from.0 };
                let apart = ways
                    .iter()
                    .filter(|c| c.east() == (di != 0) && joined(c))
                    .map(|c| (pos(c.from) - pos((i, j))).abs())
                    .min()
                    .unwrap_or(9)
                    .min(4);
                places.entry((a.min(b), a.max(b))).or_default().push((
                    (taken.len(), shut, gap, -apart, h % 1000),
                    near,
                    far,
                    slide,
                ));
            }
        }
    }
    places
        .into_values()
        .filter_map(|list| list.into_iter().min_by_key(|p| p.0))
        .map(|(_, from, to, slide)| Twin {
            from,
            to,
            slide,
            tall: 12.5 + (hash(from.0.0 * 2 + from.1.0, from.0.1, 153) % 3) as f64 * 1.5,
        })
        .collect()
}

/// What stands on the rafts and lies along them: the rows of houses, the yards, the
/// cisterns, and on the sides that look on water the plank quays, piers, boats and lamps.
/// `landed` are the sides a crossing lands on, left clear.
fn stand(
    world: &mut World,
    sizes: &Sizes,
    cells: &[(i32, i32)],
    quays: &Quays,
    houses: &mut Vec<House>,
    masts: &mut Vec<Mast>,
    cranes: &mut u32,
) {
    let v = DVec3::new;
    for &(i, j) in cells.iter().filter(|&&(i, j)| present(i, j)) {
        let c = centre(i, j);
        match use_of(sizes, i, j) {
            Use::Row => row(world, sizes, quays, i, j, houses),
            Use::Yard => yard(world, sizes, quays, i, j, cranes),
            Use::Tanks => {
                // Two cisterns to a raft, no two the same size, and jars at their feet.
                for (k, (x, z)) in [(-2.9, -1.7), (2.9, 1.5)].into_iter().enumerate() {
                    let k = k as u32;
                    let s = 0.7 + 0.2 * unit(i, j, 50 + k);
                    let at = c + v(x + unit(i, j, 52 + k) - 0.5, 0.0, z);
                    part(world, "rain_tank", at, unit(i, j, 54 + k) * TAU, s as f32);
                    let jar = at + v(-x.signum() * 3.4, 0.0, 2.2);
                    part(world, "rain_jar", jar, unit(i, j, 56 + k) * TAU, 1.0);
                }
            }
            Use::Square | Use::Landmark => {}
        }
        // Along the water: a boat made fast on about every other open side, a lamp on some
        // of the rest, and now and then a plank pier with a boat at its end.
        let mut taken: [Vec<(f64, f64)>; 4] = Default::default();
        for (k, (di, dj)) in OUT.into_iter().enumerate() {
            let here: Side = ((i, j), (di, dj));
            if present(i + di, j + dj) {
                continue;
            }
            let h = hash(i * 4 + k as i32, j, 70);
            // One of a channel's twin masts, on a stand of its own before the deck's edge:
            // the quay is kept clear for it.
            if let Some((slide, tall)) = quays.twin(here) {
                let at = Twin::foot(here, slide);
                let yaw = (di as f64).atan2(dj as f64);
                let along = v(-dj as f64, 0.0, di as f64);
                taken[k].push(((at - c).dot(along), 1.3));
                let foot = KitPiece::new("pile_walk", L)
                    .sized([2.4, 0.4, 2.4])
                    .seed((h >> 3) % 2 * 25)
                    .flags(spans::NO_RAIL);
                kit(world, foot, at, yaw);
                let mast = KitPiece::new("mast", L)
                    .sized([2.0, tall as f32, 2.0])
                    .seed((h >> 5) % 2 * 25)
                    .flags(layers::NO_STAYS);
                kit(world, mast, at, yaw + std::f64::consts::PI);
                masts.push(Mast {
                    at,
                    tall,
                    side: here,
                    twin: true,
                });
                continue;
            }
            if quays.landed.contains(&here) {
                continue;
            }
            if quays.slips.contains(&here) {
                // The yard's ways run down into the water here, a hull on most of them.
                taken[k].push((0.0, 2.9));
                let edge = if di != 0 { RAFT.0 } else { RAFT.1 } * 0.5;
                let ways = KitPiece::new("slipway", L)
                    .sized([4.6 + (h % 8) as f32 * 0.1, 1.9, 10.4])
                    .seed((h >> 4) % 3 * 25)
                    .flags(if (h >> 8).is_multiple_of(4) {
                        0
                    } else {
                        landmarks::SLIP_HULL
                    });
                let at = c + v(di as f64, 0.0, dj as f64) * edge;
                kit(world, ways, at, (di as f64).atan2(dj as f64));
                continue;
            }
            let roll = h % 100;
            let out = v(di as f64, 0.0, dj as f64);
            let along = v(-dj as f64, 0.0, di as f64);
            // Half the deck toward the water, and half its side there.
            let (half, side) = if di != 0 {
                (RAFT.0 * 0.5, RAFT.1 * 0.5)
            } else {
                (RAFT.1 * 0.5, RAFT.0 * 0.5)
            };
            let slide = (((h >> 8) % 1000) as f64 / 500.0 - 1.0) * (side - 2.4);
            let name = if (h >> 20) % 10 < 6 {
                "skiff"
            } else {
                "cargo_boat"
            };
            // A pier on piles out into open water: a boat at one hand or at both, goods
            // waiting at its head under a lantern on a pole. (Not where a view is taken from
            // the water: its boat would fill the picture.)
            let len = 7.0 + ((h >> 16) % 50) as f64 / 10.0;
            let pier = c + out * (half + len * 0.5 - 0.1) + along * slide;
            let clear = !present(i + 2 * di, j + 2 * dj)
                && (stamping()
                    || BOAT_EYES.iter().all(|&(a, b, x, z)| {
                        let eye = centre(a, b) + v(x, 0.0, z);
                        (eye.x - pier.x).hypot(eye.z - pier.z) > len * 0.5 + 9.0
                    }));
            // A hut on a stage of its own out over the water, off about one side in four: an
            // island grows where there is room, and its edge is never a straight line.
            let shanty = fringe()
                && cell(i, j) != b'A'
                && clear
                && !quays.spanned.contains(&(i + di, j + dj))
                && !present(i + di + dj, j + dj + di)
                && !present(i + di - dj, j + dj - di)
                && (roll >= 79 || ((22..52).contains(&roll) && (h >> 23) % 100 < 45));
            if shanty
                && let Some(hut) = stage_hut(world, sizes, (i, j), (c, out, along), (half, side), h)
            {
                let (house, goods, run, wide) = hut;
                good(world, cell(i, j), goods, h >> 9);
                houses.push(house);
                taken[k].push((run, wide));
                continue;
            }
            // A plank skirt on piles along more than half of the other open sides, a step
            // down from the deck, its mooring posts to the water: from the air a ward's edge
            // is a ragged quay, not the sawn sides of its rafts. Boats lie along it.
            let hs = hash(i * 4 + k as i32, j, 71);
            let skirt = (!(roll < 22 && clear) && hs % 100 < 58).then(|| {
                let wide = 1.1 + ((hs >> 8) % 8) as f64 * 0.1;
                let len = (4.5 + ((hs >> 12) % 70) as f64 / 10.0).min(side * 2.0 - 0.6);
                let run = (((hs >> 20) % 1000) as f64 / 500.0 - 1.0) * (side - len * 0.5 - 0.2);
                (wide, len, run)
            });
            // (No two skirts that meet at a corner are of a height: their planks would
            // flicker through each other.)
            let drop = 0.18 + 0.04 * ((hs >> 28) % 3) as f64 + 0.02 * di.abs() as f64;
            if let Some((wide, len, run)) = skirt {
                let at = c + out * (half + wide * 0.5 - 0.05) + along * run - v(0.0, drop, 0.0);
                let walk = KitPiece::new("pile_walk", L)
                    .sized([len as f32, 0.4, wide as f32])
                    .seed((hs >> 3) % 6 * 25)
                    .flags(spans::NO_RAIL);
                // (The walk's +z, where its posts stand, turned to the water.)
                kit(world, walk, at, (di as f64).atan2(dj as f64));
                taken[k].push((run, len * 0.5 + 0.1));
                if (hs >> 5).is_multiple_of(3) {
                    let end = if hs & 2 == 0 { 1.0 } else { -1.0 };
                    good(
                        world,
                        cell(i, j),
                        at + along * (end * (len * 0.5 - 0.8)),
                        hs >> 9,
                    );
                }
            }
            if roll < 22 && clear {
                // A piece's length runs along its x: turned to run out from the deck.
                let yaw = (-out.z).atan2(out.x);
                let walk = KitPiece::new("pile_walk", L)
                    .sized([len as f32, 0.4, 2.0])
                    .seed((h >> 3) % 6 * 25)
                    .flags(spans::NO_RAIL);
                kit(world, walk, pier, yaw);
                taken[k].push((slide, 1.2));
                let hand = if h & 1 == 0 { 1.0 } else { -1.0 };
                let off = |name: &str| 1.15 + beam(sizes, name) * 0.5;
                boat(
                    world,
                    sizes,
                    name,
                    pier + out * (len * 0.2) + along * hand * off(name),
                    out,
                    45,
                );
                if (h >> 5) % 5 < 2 {
                    let at = pier - out * (len * 0.12) - along * hand * off("skiff");
                    boat(world, sizes, "skiff", at, out, 30);
                }
                let head = pier + out * (len * 0.5 - 0.75);
                good(world, cell(i, j), head + along * (0.4 * hand), h >> 9);
                // (A lantern on one pier in five: a view takes 256 lamps at most.)
                if (h >> 7).is_multiple_of(5) {
                    let pole = KitPiece::new("lantern", L).seed(h % 4 * 25);
                    kit(world, pole, head - along * (0.7 * hand), yaw);
                }
            } else if roll < 52 {
                // (Alongside the skirt where there is one, else alongside the deck.)
                let (off, slide) = match skirt {
                    Some((wide, len, run)) => {
                        let share = ((h >> 8) % 1000) as f64 / 500.0 - 1.0;
                        (wide, run + share * (len * 0.5 - 1.0))
                    }
                    // (Clear of the quay's piles.)
                    None => (if fringe() { 0.25 } else { 0.0 }, slide),
                };
                let at = c + out * (half + off + 0.3 + beam(sizes, name) * 0.5) + along * slide;
                let lie = along + out * (((h >> 12) % 100) as f64 / 100.0 - 0.5) * 0.12;
                boat(world, sizes, name, at, lie, 40);
            } else if roll < 63 {
                let at = c + out * (half - 0.55) + along * slide;
                post(world, sizes, at, (h % 628) as f64 / 100.0);
            } else if roll < 79 && high() {
                // A mast off the deck's edge, on the skirt where there is one and on a stand
                // of its own where not: rungs up to a crow's nest over the roofs, where the
                // high lines start (`high_road`).
                let at = match skirt {
                    Some((wide, _, run)) => {
                        c + out * (half + wide * 0.5 - 0.05) + along * run - v(0.0, drop, 0.0)
                    }
                    None => {
                        let at = c + out * (half + 1.15) + along * slide - v(0.0, drop, 0.0);
                        taken[k].push((slide, 1.3));
                        let foot = KitPiece::new("pile_walk", L)
                            .sized([2.4, 0.4, 2.4])
                            .seed((h >> 3) % 6 * 25)
                            .flags(spans::NO_RAIL);
                        kit(world, foot, at, (di as f64).atan2(dj as f64));
                        at
                    }
                };
                let tall = 10.5 + ((h >> 12) % 60) as f64 / 10.0;
                let mast = KitPiece::new("mast", L)
                    .sized([2.0, tall as f32, 2.0])
                    .seed((h >> 5) % 4 * 25)
                    .flags(layers::NO_STAYS);
                // (Its rungs, on its +z, turned to the deck.)
                kit(world, mast, at, (-di as f64).atan2(-dj as f64));
                masts.push(Mast {
                    at,
                    tall,
                    side: here,
                    twin: false,
                });
            }
        }
        if fringe() {
            for (k, taken) in taken.into_iter().enumerate() {
                quay_edge(world, quays, (i, j), k, taken);
            }
        }
    }
}

/// The four ways out of a raft, as (east, south).
const OUT: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

/// Old piles along side `k` ([`OUT`]) of raft `ij` where it lies on open water, but for what
/// is `taken` (how far along, and half how wide) and where a way over lands.
fn quay_edge(
    world: &mut World,
    quays: &Quays,
    (i, j): (i32, i32),
    k: usize,
    mut taken: Vec<(f64, f64)>,
) {
    /// From pile to pile.
    const APART: f64 = 1.95;
    let (di, dj) = OUT[k];
    if present(i + di, j + dj) {
        return;
    }
    let c = centre(i, j);
    let out = DVec3::new(di as f64, 0.0, dj as f64);
    let along = DVec3::new(-dj as f64, 0.0, di as f64);
    let (half, side) = if di != 0 {
        (RAFT.0 * 0.5, RAFT.1 * 0.5)
    } else {
        (RAFT.1 * 0.5, RAFT.0 * 0.5)
    };
    for &(at, inland, wide) in &quays.ashore {
        let rel = at - c;
        if inland.dot(out) < -0.9
            && (rel.dot(out) - half).abs() < 1.5
            && rel.dot(along).abs() < side + wide
        {
            taken.push((rel.dot(along), wide + 0.4));
        }
    }
    taken.push((side + 1.0, 1.15));
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut from = -side + 0.15;
    for (n, (mid, wide)) in taken.into_iter().enumerate() {
        let room = mid - wide - from;
        let piles = (room / APART).floor() as i32;
        // (In runs of three at most, from a few meshes that all of them share.)
        let mut x = from + (room - piles as f64 * APART) * 0.5;
        let mut left = piles;
        while left > 0 {
            let run = left.min(3);
            let h = hash(i * 16 + left, j * 16 + k as i32 * 4 + n as i32, 153);
            let len = run as f64 * APART;
            let row = KitPiece::new("quay_piles", L)
                .sized([len as f32, 1.15, 0.4])
                .seed(h % 6 * 25)
                // (A glow and no more: the city's lamps are spoken for.)
                .flags(if (h >> 8).is_multiple_of(4) {
                    spans::QUAY_LAMP
                } else {
                    0
                });
            kit(
                world,
                row,
                c + out * half + along * (x + len * 0.5),
                out.x.atan2(out.z),
            );
            x += len;
            left -= run;
        }
        from = from.max(mid + wide);
    }
}

/// Whether huts stand out over the water off the islands' edges (`VANTRESS_FRINGE=off`: the
/// city before them, for a picture).
fn fringe() -> bool {
    std::env::var("VANTRESS_FRINGE").as_deref() != Ok("off")
}

/// A small house on a stage of planks and piles off a deck's edge, its door to one end of
/// the stage, where goods wait and now and then a lantern hangs, and a skiff made fast
/// behind it. `ij` is the raft it stands off; `c`, `out` and `along` are its deck's middle,
/// the way to the water and the way along the edge; `half` and `side` the deck's half width
/// toward the water and along it. Returns the house, where its goods go, and how far along
/// the edge the stage lies and half how much of it it takes.
fn stage_hut(
    world: &mut World,
    sizes: &Sizes,
    ij: (i32, i32),
    (c, out, along): (DVec3, DVec3, DVec3),
    (half, side): (f64, f64),
    h: u32,
) -> Option<(House, DVec3, f64, f64)> {
    let made = (parted::there() && (h >> 3) % 100 >= 30).then(|| {
        let floors = if (h >> 6) & 3 == 0 { 2.0 } else { 1.0 };
        let hut = KitPiece::new("house", L)
            .look("oak")
            .sized([3.9, 2.8 * floors, 4.8])
            .seed(1 + (h >> 11) % 4);
        Made::new(hut)
    });
    let name = match (&made, (h >> 3) % 100) {
        (Some(_), _) => "house",
        (None, 0..64) => "fisher_hut",
        _ => "house_narrow",
    };
    let [w, tall, d] = match &made {
        Some(made) => made.size(),
        None => sizes.get(name)?,
    };
    let wide = 4.7 + ((h >> 10) % 5) as f64 * 0.1;
    let len = (6.8 + ((h >> 13) % 8) as f64 * 0.1).min(side * 2.0 - 0.5);
    let scale = match made {
        Some(_) => 1.0,
        None => ((len - 1.9) / d).min((wide - 0.5) / w).min(1.0),
    };
    let run = (((h >> 8) % 1000) as f64 / 500.0 - 1.0) * (side - len * 0.5 - 0.15);
    let hand = if h & 1 == 0 { 1.0 } else { -1.0 };
    // (A step down from the deck, no two alike.)
    let drop = 0.13 + 0.03 * ((h >> 17) % 4) as f64;
    let stage = c + out * (half + wide * 0.5 - 0.05) + along * run - DVec3::Y * drop;
    let walk = KitPiece::new("pile_walk", L)
        .sized([len as f32, 0.4, wide as f32])
        .seed((h >> 3) % 6 * 25)
        .flags(spans::NO_RAIL);
    // (The stage's +z, where its posts stand, turned to the water.)
    kit(world, walk, stage, out.x.atan2(out.z));
    let front = along * hand;
    let askew = (((h >> 19) % 9) as f64 - 4.0) * 0.012;
    let yaw = front.x.atan2(front.z) + askew;
    let at = stage - front * (len * 0.5 - d * scale * 0.5 - 0.15)
        + out * (wide * 0.5 - w * scale * 0.5 - 0.2);
    if let Some(made) = &made {
        made_at(world, made, at, yaw);
    } else if let Some(e) = part_at(world, name, at, yaw, scale as f32) {
        tint(world, e, (h >> 21) as usize % 7);
    }
    let end = stage + front * (len * 0.5 - 0.7);
    if (h >> 7).is_multiple_of(3) {
        let pole = KitPiece::new("lantern", L).seed(h % 4 * 25);
        kit(world, pole, end - out * (wide * 0.5 - 0.5), yaw);
    }
    if (h >> 5) % 5 < 3 {
        let at = stage + out * (wide * 0.5 + 0.45 + beam(sizes, "skiff") * 0.5);
        boat(world, sizes, "skiff", at - front * 0.6, along, 35);
    }
    let house = House {
        name,
        raft: ij,
        at,
        yaw,
        scale,
        r: w.max(d) * scale * 0.5,
        h: tall * scale,
        along: DQuat::from_rotation_y(yaw) * DVec3::X,
        half: (w * scale * 0.5, d * scale * 0.5),
        scaffold: None,
        made,
    };
    let goods = end + out * (wide * 0.5 - 0.9);
    Some((house, goods, run, len * 0.5 + 0.1))
}

/// Whether `VANTRESS_HIGH=tell` asks for a log line for each catwalk, scaffold and mast line
/// (for placing a camera).
fn tell() -> bool {
    std::env::var("VANTRESS_HIGH").as_deref() == Ok("tell")
}

/// Whether the high road is built: `VANTRESS_HIGH=off` leaves its catwalks, scaffolds, masts
/// and lines out (for a picture of the city before it).
fn high() -> bool {
    std::env::var("VANTRESS_HIGH").as_deref() != Ok("off")
}

/// What a line of the high road is made fast to: a house's roof or a mast's nest, by its
/// place among the houses or the masts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Hold {
    Roof(usize),
    Nest(usize),
}

/// Where a zip line is made fast on a roof: a level standing board out over the eave with a
/// gate at its outer end that carries the line over one's head (`layers::zip_gate`). The
/// board's inner end and its outer one, at its top, and how far down past it the gate's
/// posts go to the slates.
#[derive(Debug, Clone, Copy)]
struct Gate {
    house: usize,
    inner: DVec3,
    outer: DVec3,
    leg: f64,
}

/// How wide a gate's standing board is, m.
const GATE_WIDE: f64 = 1.1;

impl Gate {
    /// The gate on the roof of house `k` where the level line through `by` toward the unit
    /// vector `out` leaves it: at the eave there, its board on the highest slates under it.
    /// `None` where no board would lie well: a roof too steep, an eave down by the lane.
    fn at(houses: &[House], k: usize, by: DVec3, out: DVec3) -> Option<Self> {
        let house = &houses[k];
        let (_, wall) = house.through(by, out)?;
        let across = DVec3::new(-out.z, 0.0, out.x);
        let roof = |t: f64, side: f64| house.roof(by + out * t + across * side);
        // (A model's roof may stop short of its footprint.)
        let eave = (0..=16)
            .map(|n| wall - 0.15 * n as f64)
            .find(|&t| roof(t, 0.0).is_some())?;
        let end = eave + 0.3;
        let posts = end - layers::GATE_IN as f64;
        let mut best: Option<Self> = None;
        for n in 0..=5 {
            let start = eave - 1.0 - 0.2 * n as f64;
            let mut top = f64::MIN;
            for m in 0..=8 {
                let t = start + (end - start) * m as f64 / 8.0;
                for side in [-0.5, 0.0, 0.5] {
                    top = top.max(roof(t, side * GATE_WIDE).unwrap_or(f64::MIN));
                }
            }
            // (A hand over the roof the table knows: the models' slates stand proud of it.)
            let y = top + 0.14;
            let Some(inner) = roof(start + 0.2, 0.0) else {
                break;
            };
            let side = GATE_WIDE * 0.5 + 0.13;
            let foot = [-side, side]
                .into_iter()
                .filter_map(|side| roof(posts, side))
                .fold(y, f64::min);
            let gate = Self {
                house: k,
                inner: (by + out * start).with_y(y),
                outer: (by + out * end).with_y(y),
                leg: y - foot,
            };
            // One steps up onto it from the slates behind, and it is well over the lane.
            let sound = y - inner <= 0.45 && gate.leg <= 2.2 && y >= house.at.y + 3.2;
            if sound && best.is_none_or(|b| gate.leg < b.leg - 0.05) {
                best = Some(gate);
            }
        }
        best
    }

    /// The level way out from its house, toward the line.
    fn out(&self) -> DVec3 {
        (self.outer - self.inner).normalize_or_zero()
    }

    /// Where the line is made fast.
    fn tie(&self) -> DVec3 {
        self.outer - self.out() * layers::GATE_IN as f64 + DVec3::Y * layers::GATE_UP as f64
    }

    fn build(&self, world: &mut World, seed: u32) {
        let out = self.out();
        // (One in two has a lantern: a glow and no more, the city's lamps are spoken for.)
        let lamp = if seed.is_multiple_of(2) {
            layers::GATE_LAMP
        } else {
            0
        };
        let piece = KitPiece::new("zip_gate", L)
            .sized([
                self.inner.distance(self.outer) as f32,
                layers::GATE_UP,
                GATE_WIDE as f32,
            ])
            .flags(layers::gate_legs(self.leg as f32) | lamp)
            .seed(seed % 1000);
        let mid = (self.inner + self.outer) * 0.5;
        kit(world, piece, mid, (-out.z).atan2(out.x));
    }
}

/// A line of the high road from hold to hold, its higher end first: a zip line carries one
/// down it and never back, a tightrope is walked either way. Where a zip line is made fast to
/// a roof it has a gate there.
#[derive(Debug, Clone, Copy)]
struct Rope {
    ends: (Hold, Hold),
    from: DVec3,
    to: DVec3,
    zip: bool,
    sag: f32,
    seed: u32,
    gates: [Option<Gate>; 2],
}

/// How much a zip line and a tightrope hang through in the middle, m.
const SAG: (f32, f32) = (0.4, 0.25);

impl Rope {
    /// From nest to nest, the higher of the two first: a zip line where one stands a meter
    /// and a half over the other, else a tightrope.
    fn hung(a: (Hold, DVec3), b: (Hold, DVec3), seed: u32) -> Self {
        let (high, low) = if a.1.y >= b.1.y { (a, b) } else { (b, a) };
        let zip = high.1.y - low.1.y >= 1.5;
        Self {
            ends: (high.0, low.0),
            from: high.1,
            to: low.1,
            zip,
            sag: if zip { SAG.0 } else { SAG.1 },
            seed,
            gates: [None; 2],
        }
    }

    /// A zip line down from `high` to the gate `low`.
    fn down(high: (Hold, DVec3), upper: Option<Gate>, low: Gate, seed: u32) -> Self {
        Self {
            ends: (high.0, Hold::Roof(low.house)),
            from: high.1,
            to: low.tie(),
            zip: true,
            sag: SAG.0,
            seed,
            gates: [upper, Some(low)],
        }
    }

    fn hang(&self, world: &mut World) {
        let kind = if self.zip {
            layers::ZIPLINE
        } else {
            layers::TIGHTROPE
        };
        rope_line(world, self.from, self.to, self.sag, kind, self.seed);
        for (k, gate) in self.gates.iter().flatten().enumerate() {
            gate.build(world, (self.seed >> 3) + 7 * k as u32);
        }
    }

    fn line(&self) -> Line {
        Line {
            from: self.from,
            to: self.to,
            sag: self.sag as f64,
            zip: self.zip,
        }
    }
}

/// How far under a zip line its rider's feet hang, with a hand to spare, and how far over
/// what lies under it a tightrope is strung, m.
const HANGS: f64 = 2.25;
const WALKS: f64 = 0.7;

/// A line in the air, from one end to the other.
#[derive(Debug, Clone, Copy)]
struct Line {
    from: DVec3,
    to: DVec3,
    sag: f64,
    zip: bool,
}

impl Line {
    fn level(&self) -> f64 {
        (self.to.x - self.from.x).hypot(self.to.z - self.from.z)
    }

    /// The level unit vector along it.
    fn dir(&self) -> DVec3 {
        (self.to - self.from).with_y(0.0).normalize_or_zero()
    }

    fn at(&self, t: f64) -> DVec3 {
        self.from.lerp(self.to, t) - DVec3::Y * (self.sag * 4.0 * t * (1.0 - t))
    }

    /// The lowest a body on it reaches: a rider's feet, or a little under a walker's.
    fn under(&self) -> f64 {
        if self.zip { HANGS } else { WALKS }
    }

    /// What it would be strung through or too low over, if anything, going by the houses'
    /// real roofs, their chimneys, the masts and their nests, the landmarks and what stands
    /// in the yards; looked at every 0.4 m, a shoulder's width to either side. The houses
    /// and masts it is made fast to are left out: a house for the first stride only.
    fn strikes(
        &self,
        sizes: &Sizes,
        houses: &[House],
        masts: &[Mast],
        ends: (Hold, Hold),
    ) -> Option<String> {
        let (level, dir) = (self.level(), self.dir());
        let beside = DVec3::new(-dir.z, 0.0, dir.x);
        // How far along the line and how far beside it a point is.
        let off = |p: DVec3| {
            let rel = p - self.from;
            (rel.dot(dir), rel.dot(beside).abs())
        };
        let by = |p: DVec3, r: f64| {
            let (along, side) = off(p);
            side < r && (-r..=level + r).contains(&along)
        };
        let near: Vec<usize> = (0..houses.len())
            .filter(|&k| by(houses[k].at, houses[k].half.0.hypot(houses[k].half.1) + 1.0))
            .collect();
        let steps = (level / 0.4).ceil().max(1.0) as u32;
        for n in 0..=steps {
            let t = n as f64 / steps as f64;
            let p = self.at(t);
            let feet = p.y - self.under();
            for &k in &near {
                let own = |end: Hold, far: f64| end == Hold::Roof(k) && far < 1.2;
                if own(ends.0, t * level) || own(ends.1, (1.0 - t) * level) {
                    continue;
                }
                for side in [-0.5, 0.0, 0.5] {
                    if let Some(y) = houses[k].top(p + beside * side)
                        && y > feet
                    {
                        return Some(format!(
                            "{} ({k}) at {:.1} {:.1}: {:.1} m over its roof",
                            houses[k].name,
                            p.x,
                            p.z,
                            p.y - y
                        ));
                    }
                }
                if let Some(c) = houses[k].chimney()
                    && (c.x - p.x).hypot(c.z - p.z) < 0.9
                    && c.y > feet
                {
                    return Some(format!("the chimney of {} ({k})", houses[k].name));
                }
            }
            for (k, m) in masts.iter().enumerate() {
                let own = ends.0 == Hold::Nest(k) || ends.1 == Hold::Nest(k);
                let off = (m.at.x - p.x).hypot(m.at.z - p.z);
                if !own && off < 1.9 && m.at.y + m.tall > feet {
                    return Some(format!("mast {k}"));
                }
                // (Nor a zip line in reach of who stands in its nest: a jump at the nest's own
                // line would take hold of this one.)
                if self.zip && !own && off < 3.3 && (-2.0..=4.5).contains(&(p.y - m.top().y)) {
                    return Some(format!("the nest of mast {k}"));
                }
            }
            let (i, j) = raft_at(p);
            if present(i, j) {
                let Some(top) = yard_top(sizes, i, j) else {
                    return Some(format!("the raft ({i}, {j})"));
                };
                if feet < DECK + f64::max(top, 2.2) + 0.3 {
                    return Some(format!("what stands on the raft ({i}, {j})"));
                }
            }
            for &(name, r, turns, scale) in LANDMARKS {
                let Some([w, h, d]) = sizes.get(name) else {
                    continue;
                };
                let mid = (centre(r.0, r.1) + centre(r.2, r.3)) * 0.5;
                let (w, d) = if turns.is_multiple_of(2) {
                    (w, d)
                } else {
                    (d, w)
                };
                let s = scale as f64;
                if DECK + h * s > feet
                    && (p.x - mid.x).abs() < w * s * 0.5 + 1.0
                    && (p.z - mid.z).abs() < d * s * 0.5 + 1.0
                {
                    return Some(name.to_string());
                }
            }
        }
        None
    }

    /// Whether it passes well over or under the line `other`: a rider under the one keeps
    /// clear of a walker on the other. Lines that do not cross do.
    fn passes(&self, other: &Line) -> bool {
        if !crossed(self.from, self.to, other.from, other.to) {
            return true;
        }
        let height = |a: &Line, b: &Line| {
            let (d, e) = (a.dir(), b.dir());
            let n = DVec3::new(-e.z, 0.0, e.x);
            let t = (b.from - a.from).dot(n) / d.dot(n);
            a.at((t / a.level()).clamp(0.0, 1.0)).y
        };
        let (y, z) = (height(self, other), height(other, self));
        let over = if y > z { self } else { other };
        (y - z).abs() >= if over.zip { HANGS + 1.7 } else { 2.1 }
    }
}

/// A plank catwalk between the walls of two houses.
#[derive(Debug, Clone, Copy)]
struct Walk {
    houses: (usize, usize),
    from: DVec3,
    to: DVec3,
    wide: f32,
    flags: u32,
    seed: u32,
}

/// How a runner gets from one roof to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    /// The two roofs meet: a step over, and nothing is built.
    Step,
    /// A plank from roof to roof.
    Plank,
    /// A ladder up the higher house from the lower one's roof, with a plank out to its foot
    /// where there is air between them.
    Ladder,
    /// A tightrope from the top of one roof to the top of the other.
    Rope,
}

/// One way from a roof to the next, its lower end first.
#[derive(Debug, Clone, Copy)]
struct Link {
    houses: (usize, usize),
    /// Where it leaves the first roof, and where it comes onto the second (a ladder: the
    /// edge of the higher roof).
    from: DVec3,
    to: DVec3,
    span: Span,
    /// The open air between the two roofs' edges, meters.
    gap: f64,
    /// How much trouble it is to build and to cross: the roof road takes the easiest first.
    cost: f64,
}

impl Link {
    /// Whether it lies like a lid on the catwalk `walk`: along over it, too low over it, or
    /// landing on the eave its end leads to. Who comes along the catwalk climbs up there.
    fn covers(&self, walk: &Walk) -> bool {
        if self.span == Span::Step {
            return false;
        }
        let flat = |a: DVec3, b: DVec3| (a.x - b.x).hypot(a.z - b.z);
        let lands = [(self.houses.0, self.from), (self.houses.1, self.to)]
            .iter()
            .any(|&(k, p)| {
                walk.houses.0 == k && flat(p, walk.from) < 1.4
                    || walk.houses.1 == k && flat(p, walk.to) < 1.4
            });
        let (d, run) = (walk_dir(walk), flat(walk.from, walk.to));
        let n = (flat(self.from, self.to) / 0.3).ceil().max(1.0) as usize;
        // How much of it is over the planks, and how low.
        let over: Vec<f64> = (0..=n)
            .map(|k| self.from.lerp(self.to, k as f64 / n as f64))
            .filter_map(|p| {
                let along = (p - walk.from).with_y(0.0).dot(d).clamp(0.0, run);
                let under = walk.from.lerp(walk.to, along / run);
                let head = p.y - under.y;
                (flat(p, under) < walk.wide as f64 * 0.5 + 0.8 && (0.0..4.5).contains(&head))
                    .then_some(head)
            })
            .collect();
        lands || over.len() as f64 * 0.3 > 3.0 || over.iter().any(|&head| head < 2.4)
    }

    /// Where it lands on the roof of house `k`, if it does: its end, or a rope step's two.
    fn landing(&self, houses: &[House], k: usize) -> Vec<DVec3> {
        let (from, to) = if self.span == Span::Rope {
            let [a, b] = rope_steps(houses, self);
            (vec![a.0, a.1], vec![b.0, b.1])
        } else {
            (vec![self.from], vec![self.to])
        };
        if self.houses.0 == k {
            from
        } else if self.houses.1 == k {
            to
        } else {
            Vec::new()
        }
    }

    /// The way through the air: a rope from step to step, else from roof to roof.
    fn line(&self, houses: &[House]) -> Line {
        let (from, to, sag) = if self.span == Span::Rope {
            let [a, b] = rope_steps(houses, self);
            (a.1, b.1, STEP_SAG as f64)
        } else {
            (self.from, self.to, 0.0)
        };
        Line {
            from,
            to,
            sag,
            zip: false,
        }
    }
}

/// A roofer's ladder up the slope of a house's roof, from its foot to its hook.
#[derive(Debug, Clone, Copy)]
struct Climb {
    house: usize,
    from: DVec3,
    to: DVec3,
}

/// A ladder from the end of a catwalk up to the roof of the house it ends at: its foot
/// beside the catwalk, how high it goes, and the level way out from the wall behind it.
#[derive(Debug, Clone, Copy)]
struct Up {
    house: usize,
    foot: DVec3,
    tall: f64,
    out: DVec3,
}

/// The roof road: the ways from roof to roof, the ladders up the slopes they land on, and
/// the ladders up to it from the catwalks below.
#[derive(Default)]
struct Roofs {
    /// Which roofs are joined: houses of one number reach each other by the links.
    group: Vec<usize>,
    links: Vec<Link>,
    climbs: Vec<Climb>,
    ups: Vec<Up>,
}

/// The high road as it is planned: its catwalks, the lines from its masts, the zip lines from
/// roof to roof over the water, and the road over the roofs (its ropes over the water too).
#[derive(Default)]
struct High {
    walks: Vec<Walk>,
    ropes: Vec<Rope>,
    over: Vec<Rope>,
    roofs: Roofs,
}

impl High {
    /// Where it goes over roofs: a stretch at each place it lands, and the ladders up slopes.
    fn on_roofs(&self, houses: &[House]) -> Vec<(DVec3, DVec3)> {
        let mut out = Vec::new();
        for link in &self.roofs.links {
            for k in [link.houses.0, link.houses.1] {
                out.extend(link.landing(houses, k).iter().map(|&p| (p, p)));
            }
        }
        out.extend(self.roofs.climbs.iter().map(|c| (c.from, c.to)));
        out.extend(self.roofs.ups.iter().map(|up| {
            let top = up.foot + DVec3::Y * up.tall;
            (top, top - up.out * 1.2)
        }));
        for rope in self.ropes.iter().chain(&self.over) {
            out.extend([(rope.from, rope.from), (rope.to, rope.to)]);
        }
        out
    }

    /// Everything of it one could run into on another line of it.
    fn lines(&self, houses: &[House]) -> Vec<Line> {
        let mut out: Vec<Line> = self
            .ropes
            .iter()
            .chain(&self.over)
            .map(Rope::line)
            .collect();
        for l in self.roofs.links.iter().filter(|l| l.span != Span::Step) {
            out.push(l.line(houses));
        }
        for w in &self.walks {
            out.push(Line {
                from: w.from,
                to: w.to,
                sag: 0.0,
                zip: false,
            });
        }
        out
    }
}

/// Whether the roof road is built: `VANTRESS_ROOFS=off` leaves its planks, ladders and
/// ropes out (for a picture of the city before it).
fn roofed() -> bool {
    std::env::var("VANTRESS_ROOFS").as_deref() != Ok("off")
}

/// The longest plank laid from roof to roof, the highest ladder stood against a wall and
/// the longest rope stretched between two roofs, meters.
const PLANK: f64 = 6.5;
const LADDER: f64 = 7.5;
const ROPE: f64 = 24.0;
/// How far a rope step runs out level from where a roof rope would meet the slates, m: a
/// runner walks onto a rope where the floor falls away under it within a step, and a slope
/// alone does not always fall fast enough. Over a roof that falls slowly the step is longer,
/// up to [`STEP_FAR`].
const STEP_OUT: f64 = 1.3;
const STEP_FAR: f64 = 4.3;
/// A step out along the rope from a rope step's end, the roof is this far under it or more.
const STEP_CLEAR: f64 = 0.75;
/// The longest legs a rope step's outer end stands on, m.
const STEP_LEG: f64 = 2.5;
/// How much a roof rope hangs through in the middle, m.
const STEP_SAG: f32 = 0.2;

/// The rope steps of a rope of the roof road, the lower end's first: where the board lies
/// on the slates, its outer end (where the rope is made fast) and how far that end stands
/// over the roof under it (0 past the eave: nothing to stand a leg on).
fn rope_steps(houses: &[House], link: &Link) -> [(DVec3, DVec3, f64); 2] {
    let d = link.to - link.from;
    let dir = DVec3::new(d.x, 0.0, d.z).normalize_or_zero();
    [
        (link.from, dir, link.houses.0),
        (link.to, -dir, link.houses.1),
    ]
    .map(|(tie, out, k)| {
        let inner = tie + DVec3::Y * 0.16;
        let clear = |far: f64| {
            houses[k]
                .roof(inner + out * (far + 1.0))
                .is_none_or(|y| inner.y - y >= STEP_CLEAR)
        };
        let far = (0..=10)
            .map(|n| STEP_OUT + 0.3 * n as f64)
            .find(|&far| clear(far))
            .unwrap_or(STEP_FAR);
        let outer = inner + out * far;
        let leg = houses[k]
            .roof(outer - out * 0.22)
            .map_or(0.0, |y| (outer.y - 0.12 - y).max(0.0));
        (inner, outer, leg)
    })
}

/// Up a roof from `foot` going level along `inward` for as long as it rises: the points of
/// the slope, every 0.3 m, the foot first.
fn slope(house: &House, foot: DVec3, inward: DVec3) -> Vec<DVec3> {
    let mut out = vec![foot];
    for k in 1..28 {
        let p = foot + inward * (k as f64 * 0.3);
        let last = out[out.len() - 1];
        match house.roof(p) {
            Some(y) if y > last.y + 0.03 => out.push(DVec3::new(p.x, y, p.z)),
            _ => break,
        }
    }
    out
}

/// The way from the roof of house `ia` to that of `ib` along the level line from `origin`
/// along `dir`, if there is one.
fn link_along(
    sizes: &Sizes,
    houses: &[House],
    masts: &[Mast],
    (ia, ib): (usize, usize),
    origin: DVec3,
    dir: DVec3,
) -> Option<Link> {
    let (a, b) = (&houses[ia], &houses[ib]);
    let at = |t: f64| origin + dir * t;
    let (_, out_a) = a.through(origin, dir)?;
    let (in_b, _) = b.through(origin, dir)?;
    // The roofs' own edges along the line: a model's roof may stop short of its footprint.
    let edge = |h: &House, start: f64, step: f64| {
        (0..=16)
            .map(|k| start + step * k as f64)
            .find(|&t| h.roof(at(t)).is_some())
    };
    let (ta, tb) = (edge(a, out_a, -0.15)?, edge(b, in_b, 0.15)?);
    if tb - ta < -1.5 {
        return None;
    }
    let gap = (tb - ta).max(0.0);
    // Where one stands on a roof: a step in from its edge, or on the edge itself.
    let land = |h: &House, t: f64, inset: f64| {
        let p = at(t + inset);
        h.roof(p).map(|y| DVec3::new(p.x, y, p.z))
    };
    let pa = land(a, ta, -0.4).or_else(|| land(a, ta, -0.15))?;
    let pb = land(b, tb, 0.4).or_else(|| land(b, tb, 0.15))?;
    let level = |p: DVec3, q: DVec3| (q.x - p.x).hypot(q.z - p.z);
    let (run, rise) = (level(pa, pb), (pb.y - pa.y).abs());
    // The lower end first.
    let turned = pb.y < pa.y;
    let order = |from: DVec3, to: DVec3, span: Span, cost: f64| Link {
        houses: if turned { (ib, ia) } else { (ia, ib) },
        from,
        to,
        span,
        gap,
        cost,
    };
    let (low, high) = if turned { (pb, pa) } else { (pa, pb) };
    let link = if gap <= 0.4 && rise <= 1.0 {
        order(low, high, Span::Step, 0.2 + rise)
    } else if gap <= PLANK && rise <= f64::max(0.45 * run, 0.6) {
        order(low, high, Span::Plank, 1.0 + gap + 2.0 * rise)
    } else if gap <= 4.5 {
        // A ladder up to the edge of the higher roof.
        let top = if turned {
            land(a, ta, -0.15)?
        } else {
            land(b, tb, 0.15)?
        };
        let up = top.y - low.y;
        if !(0.6..=LADDER).contains(&up) {
            return None;
        }
        order(low, top, Span::Ladder, 4.0 + gap + up)
    } else if (4.5..=ROPE).contains(&gap) {
        // A rope from the top of one slope to the top of the other, near enough level to
        // walk both ways.
        // (Made fast as high up each slope as the lower of the two goes.)
        let (up_a, up_b) = (slope(a, pa, -dir), slope(b, pb, dir));
        let top = f64::min(up_a[up_a.len() - 1].y, up_b[up_b.len() - 1].y) + 0.6;
        let hold = |up: &[DVec3]| *up.iter().rev().find(|p| p.y <= top).unwrap_or(&up[0]);
        let (top_a, top_b) = (hold(&up_a), hold(&up_b));
        let (run, rise) = (level(top_a, top_b), (top_b.y - top_a.y).abs());
        if rise > f64::max(1.5, 0.15 * run) {
            return None;
        }
        let (low, high) = if top_b.y < top_a.y {
            (top_b, top_a)
        } else {
            (top_a, top_b)
        };
        Link {
            houses: if top_b.y < top_a.y {
                (ib, ia)
            } else {
                (ia, ib)
            },
            from: low,
            to: high,
            span: Span::Rope,
            gap,
            cost: 20.0 + gap,
        }
    } else {
        return None;
    };
    if gap > 0.8 {
        // Nothing stands in the way: no third house and no mast as high as the crossing,
        // and what stands in a yard under it is well below.
        let under = link.from.y.min(link.to.y) - 0.5;
        let blocked = houses.iter().enumerate().any(|(ic, c)| {
            ic != ia
                && ic != ib
                && c.at.y + c.h > under
                && c.through(origin, dir)
                    .is_some_and(|(c0, c1)| c1 > ta + 0.1 && c0 < tb - 0.1)
        });
        let masted = masts.iter().any(|m| {
            let rel = m.at - origin;
            let (along, beside) = (rel.dot(dir), rel.x * dir.z - rel.z * dir.x);
            (ta..=tb).contains(&along) && beside.abs() < 1.9 && m.at.y + m.tall > under
        });
        let open = (0..=(gap / 0.8) as u32).all(|n| {
            let (i, j) = raft_at(at(ta + (n as f64 * 0.8).min(gap)));
            !present(i, j) || yard_top(sizes, i, j).is_some_and(|top| under - DECK >= top + 0.5)
        });
        // (A landmark is passed a meter off at the nearest, or over its top.)
        let walled = LANDMARKS.iter().any(|&(name, r, turns, scale)| {
            let Some([w, h, d]) = sizes.get(name) else {
                return false;
            };
            let mid = (centre(r.0, r.1) + centre(r.2, r.3)) * 0.5;
            let (w, d) = if turns.is_multiple_of(2) {
                (w, d)
            } else {
                (d, w)
            };
            let half = (w * scale as f64 * 0.5 + 1.0, d * scale as f64 * 0.5 + 1.0);
            DECK + h * scale as f64 > under
                && through(mid, DVec3::X, half, origin, dir)
                    .is_some_and(|(c0, c1)| c1 > ta && c0 < tb)
        });
        if blocked || masted || walled || !open {
            return None;
        }
    }
    Some(link)
}

/// Whether the boat yard (`i`, `j`) is one with a dock crane at its water's edge: the first
/// four of the Raftworks' and the prison island's yards that lie on the water, as `stand`
/// comes to them.
fn crane_yard(sizes: &Sizes, i: i32, j: i32) -> bool {
    let slip = |i: i32, j: i32| {
        present(i, j)
            && matches!(cell(i, j), b'W' | b'P')
            && use_of(sizes, i, j) == Use::Yard
            && [(0, 1), (1, 0), (0, -1), (-1, 0)]
                .iter()
                .any(|&(di, dj)| !present(i + di, j + dj))
    };
    let before = (0..MAP.len() as i32)
        .flat_map(|n| (0..MAP[0].len() as i32).map(move |m| (m, n)))
        .take_while(|&at| at != (i, j))
        .filter(|&(m, n)| slip(m, n))
        .count();
    sizes.get("dock_crane").is_some() && slip(i, j) && before < 4
}

/// How high the tallest thing on a raft stands over its deck, for a plank or a rope that
/// would cross above it: nothing on a raft of houses (those are looked at one by one), the
/// frames, vats, stalls and lamp of a yard, a glass shed, a garden's young cypresses, a
/// boat yard's dock crane, the lamps before a landmark (the landmark itself is looked at
/// apart). `None` where nothing crosses at all: the square and the tanks.
fn yard_top(sizes: &Sizes, i: i32, j: i32) -> Option<f64> {
    match use_of(sizes, i, j) {
        Use::Row => Some(0.0),
        Use::Landmark => Some(4.1),
        Use::Yard => Some(match cell(i, j) {
            b'A' => 9.4,
            b'F' if glass(sizes, i, j) => 5.6,
            b'W' | b'P' if crane_yard(sizes, i, j) => 12.5,
            b'Y' if tannery(sizes, i, j) == Tannery::Vats => 4.6,
            b'Y' if great_hides(sizes, i, j) => 9.7,
            b'T' | b'K' | b'L' | b'R' if shaded(i, j) => 9.4,
            _ => 4.1,
        }),
        _ => None,
    }
}

/// The easiest way from the roof of house `ia` to that of `ib`: tried square across where
/// they stand side by side or face to face, at several places along the walls they share,
/// else from middle to middle.
fn roof_link(
    sizes: &Sizes,
    houses: &[House],
    masts: &[Mast],
    walks: &[Walk],
    ia: usize,
    ib: usize,
) -> Option<Link> {
    let (a, b) = (&houses[ia], &houses[ib]);
    let d = DVec3::new(b.at.x - a.at.x, 0.0, b.at.z - a.at.z);
    let dist = d.length();
    if dist < 1.0 || dist > a.r + b.r + ROPE {
        return None;
    }
    let across = DVec3::new(-a.along.z, 0.0, a.along.x);
    let mut u = if d.dot(a.along).abs() >= d.dot(across).abs() {
        a.along
    } else {
        across
    };
    if d.dot(u) < 0.0 {
        u = -u;
    }
    let w = DVec3::new(-u.z, 0.0, u.x);
    let (ha, hb, off) = (a.reach(w), b.reach(w), d.dot(w));
    let (lo, hi) = (f64::max(-ha, off - hb) + 0.4, f64::min(ha, off + hb) - 0.4);
    let square = hi - lo >= 0.3;
    let lines: Vec<(DVec3, DVec3)> = if square {
        [0.5, 0.2, 0.8, 0.35, 0.65]
            .iter()
            .map(|f| (a.at + w * (lo + (hi - lo) * f), u))
            .collect()
    } else {
        // Corner to corner: from the middle or either half of the one to the middle or
        // either half of the other.
        let beside = DVec3::new(-d.z, 0.0, d.x) / dist;
        let (ha, hb) = (a.reach(beside) * 0.55, b.reach(beside) * 0.55);
        [0.0, 1.0, -1.0]
            .iter()
            .flat_map(|fa| [0.0, 1.0, -1.0].map(|fb| (fa, fb)))
            .map(|(fa, fb)| {
                let (from, to) = (a.at + beside * (fa * ha), b.at + beside * (fb * hb));
                (
                    from,
                    DVec3::new(to.x - from.x, 0.0, to.z - from.z).normalize(),
                )
            })
            .collect()
    };
    lines
        .iter()
        .filter_map(|&(origin, dir)| link_along(sizes, houses, masts, (ia, ib), origin, dir))
        .filter(|link| {
            let ends = (Hold::Roof(link.houses.0), Hold::Roof(link.houses.1));
            link.span != Span::Rope
                || rope_steps(houses, link).iter().all(|s| s.2 <= STEP_LEG)
                    && link
                        .line(houses)
                        .strikes(sizes, houses, masts, ends)
                        .is_none()
        })
        .filter(|link| !walks.iter().any(|w| link.covers(w)))
        .map(|mut link| {
            // (Corner to corner is the builders' last choice.)
            if !square {
                link.cost += 2.0;
            }
            link
        })
        .min_by(|x, y| x.cost.total_cmp(&y.cost))
}

impl Up {
    /// Whether its rails stand clear of where the way `link` lands on its roof.
    fn spares(&self, houses: &[House], link: &Link) -> bool {
        link.landing(houses, self.house)
            .iter()
            .all(|p| (p.x - self.foot.x).hypot(p.z - self.foot.z) >= 1.1)
    }
}

/// From the catwalks up to the roofs: at one end of each, a ladder beside it up the wall to
/// the eave, at whichever of its two houses has the lower one. The storey-high road and
/// the roof road are one road. (Not where a way of the roof road lands: a ladder's rails
/// stand up over the eave.)
fn walk_ups(houses: &[House], walks: &[Walk], links: &[Link]) -> Vec<Up> {
    let mut ups = Vec::new();
    for w in walks {
        let d = w.to - w.from;
        let dir = DVec3::new(d.x, 0.0, d.z).normalize_or_zero();
        let beside = DVec3::new(-dir.z, 0.0, dir.x);
        // (The walk's ends are sunk half a meter into the walls: the eaves are that far
        // back out along it.)
        let ends = [
            (w.houses.0, w.from + dir * 0.55, -dir),
            (w.houses.1, w.to - dir * 0.55, dir),
        ];
        let up = ends
            .iter()
            .flat_map(|&end| [1.0, -1.0].map(|side| (end, side)))
            .filter_map(|((k, eave, inward), side)| {
                let foot = eave + beside * (side * (w.wide as f64 * 0.5 + 0.34)) - inward * 0.12;
                let top = houses[k].roof(foot + inward * 0.3)?;
                let tall = top - foot.y;
                let up = Up {
                    house: k,
                    foot,
                    tall,
                    out: -inward,
                };
                ((1.5..=LADDER).contains(&tall) && links.iter().all(|l| up.spares(houses, l)))
                    .then_some(up)
            })
            .min_by(|x, y| x.tall.total_cmp(&y.tall));
        ups.extend(up);
    }
    ups
}

/// Whether the level lines from `a` to `b` and from `c` to `d` cross.
fn crossed(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> bool {
    let side = |p: DVec3, q: DVec3, r: DVec3| (q.x - p.x) * (r.z - p.z) - (q.z - p.z) * (r.x - p.x);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// The road over the roofs: within each ward every roof joined to its neighbours, by a step
/// where two roofs meet, a plank over an alley or a lane, a ladder up to a higher eave and,
/// where houses stand far apart, a rope. The easiest ways are taken first until no roof of
/// a ward is left out, then some more planks for the choice of them; and wherever one of
/// them lands low on a steep roof, a roofer's ladder lies up the slope to its ridge.
fn roof_road(sizes: &Sizes, houses: &[House], masts: &[Mast], walks: &[Walk]) -> Roofs {
    let island = islands();
    let home: Vec<Option<usize>> = houses
        .iter()
        .map(|h| island.get(&h.raft).copied())
        .collect();
    let mut ways: Vec<Link> = Vec::new();
    for ia in 0..houses.len() {
        for ib in ia + 1..houses.len() {
            if home[ia].is_some() && home[ia] == home[ib] {
                ways.extend(roof_link(sizes, houses, masts, walks, ia, ib));
            }
        }
    }
    ways.sort_by(|x, y| x.cost.total_cmp(&y.cost).then(x.houses.cmp(&y.houses)));
    // Which roofs are joined already.
    let mut group: Vec<usize> = (0..houses.len()).collect();
    fn root(group: &mut [usize], mut k: usize) -> usize {
        while group[k] != k {
            group[k] = group[group[k]];
            k = group[k];
        }
        k
    }
    let mut roofs = Roofs::default();
    let mut ends = vec![0u8; houses.len()];
    let mut spare = Vec::new();
    // (No way is laid across another.)
    let clear = |links: &[Link], way: &Link| {
        way.span == Span::Step
            || !links
                .iter()
                .any(|l| l.span != Span::Step && crossed(l.from, l.to, way.from, way.to))
    };
    for way in ways {
        let (ra, rb) = (
            root(&mut group, way.houses.0),
            root(&mut group, way.houses.1),
        );
        if ra != rb && clear(&roofs.links, &way) {
            group[ra] = rb;
        } else if way.span != Span::Step {
            spare.push(way);
            continue;
        }
        ends[way.houses.0] += 1;
        ends[way.houses.1] += 1;
        roofs.links.push(way);
    }
    // A second way round: two in three of the planks left over and one in three of the
    // short ladders, four ways to a roof at most.
    for way in spare {
        let (ia, ib) = way.houses;
        let h = hash(ia as i32, ib as i32, 152);
        let wanted = match way.span {
            Span::Plank => way.gap <= 5.0 && h % 100 < 66,
            Span::Ladder => way.to.y - way.from.y <= 3.0 && h % 100 < 33,
            _ => false,
        };
        if wanted && ends[ia] < 4 && ends[ib] < 4 && clear(&roofs.links, &way) {
            ends[ia] += 1;
            ends[ib] += 1;
            roofs.links.push(way);
        }
    }
    // Up the slopes from where the ways land, to the ridge or as far as the slope runs
    // straight: one ladder to a side of a roof.
    for link in &roofs.links {
        if link.span == Span::Rope {
            continue;
        }
        let d = link.to - link.from;
        let dir = DVec3::new(d.x, 0.0, d.z).normalize_or_zero();
        for (k, foot, inward) in [
            (link.houses.0, link.from, -dir),
            (link.houses.1, link.to, dir),
        ] {
            let line = slope(&houses[k], foot, inward);
            // (As far as the roof keeps to one slope within a hand's breadth or two.)
            let straight = |n: usize| {
                (1..n).all(|m| {
                    let even = foot.y + (line[n].y - foot.y) * m as f64 / n as f64;
                    (line[m].y - even).abs() <= 0.3
                })
            };
            let Some(n) = (4..line.len()).rev().find(|&n| straight(n)) else {
                continue;
            };
            let (up, along) = (line[n].y - foot.y, n as f64 * 0.3);
            // (One is enough for a house in a row, and every other one has none.)
            let row = houses[k].made.is_some();
            let near = (row && hash(k as i32, 0, 153) % 100 < 45)
                || roofs
                    .climbs
                    .iter()
                    .any(|c| c.house == k && (row || c.from.distance(foot) < 2.5));
            if up >= 1.0 && up >= along * 0.5 && !near {
                roofs.climbs.push(Climb {
                    house: k,
                    from: foot,
                    to: line[n],
                });
            }
        }
    }
    roofs.group = (0..houses.len()).map(|k| root(&mut group, k)).collect();
    roofs
}

/// Whether the scaffold up the back of `house` stands in the way of the catwalk `walk`.
fn scaffolded(house: &House, walk: &Walk) -> bool {
    let Some((foot, out, half, tall)) = house.scaffold else {
        return false;
    };
    let d = walk.to - walk.from;
    let run = DVec3::new(d.x, 0.0, d.z).length();
    // (Its lifts are 0.9 m deep; a rail stands on the top one.)
    let mid = foot + out * 0.6;
    let along = DVec3::new(-out.z, 0.0, out.x);
    let room = walk.wide as f64 * 0.5 + 0.3;
    walk.from.y < foot.y + tall + 1.0
        && through(
            mid,
            along,
            (half + room, 0.6 + room),
            walk.from,
            walk_dir(walk),
        )
        .is_some_and(|(a, b)| b > 0.6 && a < run - 0.6)
}

/// The level unit vector along a catwalk.
fn walk_dir(walk: &Walk) -> DVec3 {
    (walk.to - walk.from).with_y(0.0).normalize_or_zero()
}

/// The least angle between two lines from one mast, by its cosine: thirty degrees, so that a
/// runner in the nest takes the one looked along.
const APART: f64 = 0.866;

/// The high road: plank catwalks from house to house over the lanes and alleys a storey or
/// two up, and lines from mast to mast over the roofs and the water. Vantress is built in
/// layers, and who knows it crosses a ward without touching a deck.
fn high_plan(sizes: &Sizes, houses: &[House], masts: &[Mast], twins: &[Twin]) -> High {
    let v = DVec3::new;
    let mut plan = High::default();
    // (Two catwalks to a house at most: more and its walls are all planks.)
    let mut landed = vec![0u8; houses.len()];
    for ia in 0..houses.len() {
        for ib in ia + 1..houses.len() {
            let (a, b) = (&houses[ia], &houses[ib]);
            if landed[ia] >= 2 || landed[ib] >= 2 || a.h.min(b.h) < 7.5 {
                continue;
            }
            let d = v(b.at.x - a.at.x, 0.0, b.at.z - a.at.z);
            let dist = d.length();
            if !(1.0..=a.r + b.r + 7.0).contains(&dist) {
                continue;
            }
            let dir = d / dist;
            let (ea, eb) = (a.reach(dir), b.reach(dir));
            let gap = dist - ea - eb;
            if !(1.6..=6.5).contains(&gap) || !a.square_to(dir) || !b.square_to(dir) {
                continue;
            }
            // Nothing stands between the two: across a row of three, the walk would run
            // through the house in the middle.
            let across = v(-dir.z, 0.0, dir.x);
            let between = houses.iter().enumerate().any(|(ic, c)| {
                let rel = c.at - a.at;
                let along = rel.x * dir.x + rel.z * dir.z;
                let side = (rel.x * across.x + rel.z * across.z).abs();
                ic != ia
                    && ic != ib
                    && along + c.reach(dir) > ea
                    && along - c.reach(dir) < dist - eb
                    && side < c.reach(across) + 0.8
            });
            if between {
                continue;
            }
            let h = hash(ia as i32, ib as i32, 150);
            if h % 100 >= 62 {
                continue;
            }
            // A storey or two up, under the lower one's eaves; its ends half a meter into
            // the walls (the houses' sizes are their eaves', wider than their walls).
            let share = 0.44 + 0.14 * ((h >> 20) % 100) as f64 / 100.0;
            let up = v(0.0, (a.h.min(b.h) * share).clamp(3.4, 8.5), 0.0);
            let sink = 0.55;
            let (wide, flags) = match (h >> 8) % 10 {
                // A bare beam to balance over.
                0..=2 => (0.4, layers::NO_RAIL),
                3..=7 => (0.9, 0),
                _ => (1.1, layers::BOTH_RAILS),
            };
            let walk = Walk {
                houses: (ia, ib),
                from: a.at + dir * (ea - sink) + up,
                to: b.at - dir * (eb - sink) + up,
                wide,
                flags,
                seed: (h >> 12) % 6 * 25,
            };
            // (Nor through a scaffold's poles: its lifts would hang over the planks.)
            if houses.iter().any(|h| scaffolded(h, &walk)) {
                continue;
            }
            plan.walks.push(walk);
            landed[ia] += 1;
            landed[ib] += 1;
        }
    }
    plan.roofs = roof_road(sizes, houses, masts, &plan.walks);
    // (A roof whose only way over would run above a catwalk has the catwalk give way.)
    let group = std::mem::take(&mut plan.roofs.group);
    let walks = plan.walks.len();
    plan.walks
        .retain(|w| group[w.houses.0] == group[w.houses.1]);
    if plan.walks.len() < walks {
        plan.roofs = roof_road(sizes, houses, masts, &plan.walks);
    }
    plan.roofs.ups = walk_ups(houses, &plan.walks, &plan.roofs.links);
    let top = |k: usize| masts[k].top();
    let level = |a: DVec3, b: DVec3| (b.x - a.x).hypot(b.z - a.z);
    let toward = |a: DVec3, b: DVec3| (b - a).with_y(0.0).normalize_or_zero();
    // Which way the lines of each mast go.
    let mut tied: Vec<Vec<DVec3>> = vec![Vec::new(); masts.len()];
    let mut pairs = HashSet::new();
    // The channels' rope walks first: a tightrope between each two twin masts.
    for t in twins {
        let off = |side: Side| masts.iter().position(|m| m.twin && m.side == side);
        if let (Some(ia), Some(ib)) = (off(t.from), off(t.to)) {
            tied[ia].push(toward(top(ia), top(ib)));
            tied[ib].push(toward(top(ib), top(ia)));
            pairs.insert((ia.min(ib), ia.max(ib)));
            plan.ropes.push(Rope::hung(
                (Hold::Nest(ia), top(ia)),
                (Hold::Nest(ib), top(ib)),
                hash(ia as i32, 10, 151),
            ));
        }
    }
    over_water(sizes, houses, masts, &mut plan);
    // Each mast's nest to the nearest other mast's that a line reaches clear of everything:
    // a zip line down from the taller, a tightrope where they are of a height. Three lines
    // to a nest at most, one between any two, and no two close together.
    let mut lines = plan.lines(houses);
    let clear = |lines: &[Line], line: &Line, ends: (Hold, Hold)| {
        lines.iter().all(|l| line.passes(l)) && line.strikes(sizes, houses, masts, ends).is_none()
    };
    let room = |tied: &[Vec<DVec3>], k: usize, to: DVec3| {
        let dir = toward(top(k), to);
        tied[k].len() < 3 && tied[k].iter().all(|d| d.dot(dir) < APART)
    };
    for ia in 0..masts.len() {
        let top_a = top(ia);
        // (A tightrope no longer than a runner keeps her balance on: thirty-six meters.)
        let mut near: Vec<usize> = (0..masts.len())
            .filter(|&ib| {
                let rope = (top_a.y - top(ib).y).abs() < 1.5;
                (14.0..=if rope { 36.0 } else { 55.0 }).contains(&level(top_a, top(ib)))
            })
            .collect();
        near.sort_by(|&x, &y| level(top_a, top(x)).total_cmp(&level(top_a, top(y))));
        let found = near.iter().find_map(|&ib| {
            let free = room(&tied, ia, top(ib))
                && room(&tied, ib, top_a)
                && !pairs.contains(&(ia.min(ib), ia.max(ib)));
            let rope = Rope::hung(
                (Hold::Nest(ia), top_a),
                (Hold::Nest(ib), top(ib)),
                hash(ia as i32, 11, 151),
            );
            (free && clear(&lines, &rope.line(), rope.ends)).then_some((ib, rope))
        });
        let Some((ib, rope)) = found else {
            continue;
        };
        tied[ia].push(toward(top_a, top(ib)));
        tied[ib].push(toward(top(ib), top_a));
        pairs.insert((ia.min(ib), ia.max(ib)));
        lines.push(rope.line());
        plan.ropes.push(rope);
    }
    // A mast with one line or none: a zip line from its nest down to a gate on the nearest
    // roof well under it, no steeper than one in two. Who comes over a channel's rope rides
    // on into the ward.
    for ia in 0..masts.len() {
        if tied[ia].len() >= 2 {
            continue;
        }
        let top_a = top(ia);
        let mut near: Vec<(f64, Gate)> = (0..houses.len())
            .filter(|&k| (6.0..=42.0).contains(&level(top_a, houses[k].at)))
            .flat_map(|k| gates_toward(houses, k, top_a))
            .map(|(skew, g)| (level(top_a, g.tie()) + 12.0 * skew, g))
            .filter(|(_, g)| {
                let (far, drop) = (level(top_a, g.tie()), top_a.y - g.tie().y);
                (9.0..=36.0).contains(&far)
                    && (f64::max(1.5, far * 0.08)..=far * 0.5).contains(&drop)
            })
            .collect();
        near.sort_by(|x, y| x.0.total_cmp(&y.0));
        let found = near.iter().find_map(|&(_, gate)| {
            let rope = Rope::down(
                (Hold::Nest(ia), top_a),
                None,
                gate,
                hash(ia as i32, 12, 151),
            );
            let free = room(&tied, ia, gate.tie()) && spare(houses, &plan, &gate);
            (free && clear(&lines, &rope.line(), rope.ends)).then_some(rope)
        });
        if let Some(rope) = found {
            tied[ia].push(toward(top_a, rope.to));
            lines.push(rope.line());
            plan.ropes.push(rope);
        }
    }
    plan
}

/// The gates the roof of house `k` could have for a line from the point `from`: at the eave
/// that looks to it, in the middle and to either hand of it, each with how far askew to the
/// wall its board would lie (0 square, up to 0.2).
fn gates_toward(houses: &[House], k: usize, from: DVec3) -> Vec<(f64, Gate)> {
    let house = &houses[k];
    let to = (from - house.at).with_y(0.0).normalize_or_zero();
    let beside = DVec3::new(-to.z, 0.0, to.x);
    let half = house.reach(beside) * 0.55;
    [0.0, half, -half]
        .into_iter()
        .filter_map(|off| {
            let by = house.at + beside * off;
            let out = (from - by).with_y(0.0).normalize_or_zero();
            let skew = 1.0 - house.square(out);
            (skew <= 0.2)
                .then(|| Gate::at(houses, k, by, out))
                .flatten()
                .map(|g| (skew, g))
        })
        .collect()
}

/// Whether there is room for `gate` on its roof: two gates to a house at most, a stride and
/// more from any other's, from the ends of the planks, ladders, ropes and catwalks there and
/// from the roofers' ladders.
fn spare(houses: &[House], plan: &High, gate: &Gate) -> bool {
    let k = gate.house;
    let flat = |a: DVec3, b: DVec3| (a.x - b.x).hypot(a.z - b.z);
    // How far the point `p` is from the gate's board.
    let off = |p: DVec3| {
        (0..=4)
            .map(|n| flat(gate.inner.lerp(gate.outer, n as f64 / 4.0), p))
            .fold(f64::MAX, f64::min)
    };
    let mut others = 0;
    for g in plan
        .ropes
        .iter()
        .chain(&plan.over)
        .flat_map(|r| r.gates.iter().flatten())
        .filter(|g| g.house == k)
    {
        others += 1;
        if off(g.inner) < 2.2 || off(g.outer) < 2.2 {
            return false;
        }
    }
    let links = plan
        .roofs
        .links
        .iter()
        .flat_map(|l| l.landing(houses, k))
        .all(|p| off(p) >= 1.3);
    // (Nor over the end of a catwalk, where one climbs up, or by the ladder there.)
    let walks = plan
        .walks
        .iter()
        .all(|w| (w.houses.0 != k || off(w.from) >= 1.4) && (w.houses.1 != k || off(w.to) >= 1.4));
    let ups = plan
        .roofs
        .ups
        .iter()
        .all(|u| u.house != k || off(u.foot) >= 1.2);
    let climbs =
        plan.roofs.climbs.iter().all(|c| {
            c.house != k || (0..=3).all(|n| off(c.from.lerp(c.to, n as f64 / 3.0)) >= 0.95)
        });
    others < 2 && links && climbs && walks && ups
}

/// Builds a way of the roof road.
fn lay(world: &mut World, houses: &[House], link: &Link) {
    let v = DVec3::new;
    let d = link.to - link.from;
    let level = v(d.x, 0.0, d.z);
    let (run, dir) = (level.length(), level.normalize_or_zero());
    let h = hash(link.houses.0 as i32, link.houses.1 as i32, 153);
    // A plank from `a` to `b`, its boards a hand over the roof on their cross timbers.
    let plank = |world: &mut World, a: DVec3, b: DVec3| {
        let (a, b) = (a + DVec3::Y * 0.16, b + DVec3::Y * 0.16);
        let run = (b.x - a.x).hypot(b.z - a.z);
        let wide = [0.55, 0.65, 0.7, 0.85][(h >> 4) as usize % 4];
        // The long ones have a hand rope three times in five; one in three has a lantern to
        // find it by after dark (a glow and no more: the city's lamps are all spoken for).
        let rope = run >= 3.4 && (h >> 8) % 5 < 3;
        let lamp = (h >> 12).is_multiple_of(3);
        let flags =
            if rope { layers::HAND_ROPE } else { 0 } | if lamp { layers::WAY_LAMP } else { 0 };
        let piece = KitPiece::new("roof_plank", L)
            .sized([run as f32, wide, (b.y - a.y) as f32])
            .flags(flags)
            .seed(h % 1000);
        let mid = v((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5);
        kit(world, piece, mid, (a.z - b.z).atan2(b.x - a.x));
    };
    match link.span {
        Span::Step => {}
        Span::Plank => plank(world, link.from, link.to),
        Span::Ladder => {
            // The ladder hangs from the higher roof's edge, a hand outside it, its back to
            // that house; where there is air under its foot, a level plank out to it.
            let foot = v(link.to.x, link.from.y, link.to.z) - dir * 0.27;
            if run > 0.9 {
                plank(world, link.from, foot + dir * 0.4);
            }
            let ladder = KitPiece::new("ladder", L)
                .sized([0.5, (link.to.y - link.from.y) as f32, 0.2])
                .seed(h % 1000);
            kit(world, ladder, foot, (-dir.x).atan2(-dir.z));
        }
        Span::Rope => {
            // A rope step out from each roof, and the rope from step to step, its top
            // level with their boards.
            let steps = rope_steps(houses, link);
            for (k, (inner, outer, leg)) in steps.into_iter().enumerate() {
                let piece = KitPiece::new("roof_plank", L)
                    .sized([inner.distance(outer) as f32, 0.5, 0.0])
                    .flags(layers::rope_step(leg as f32))
                    .seed(h % 1000 + k as u32);
                let mid = v(
                    (inner.x + outer.x) * 0.5,
                    inner.y,
                    (inner.z + outer.z) * 0.5,
                );
                kit(
                    world,
                    piece,
                    mid,
                    (inner.z - outer.z).atan2(outer.x - inner.x),
                );
            }
            rope_line(
                world,
                steps[0].1 + DVec3::Y * 0.02,
                steps[1].1 + DVec3::Y * 0.02,
                STEP_SAG,
                layers::TIGHTROPE,
                h,
            );
        }
    }
}

/// Builds the high road `high_plan` lays out, and returns how many catwalks, how many lines
/// from its masts and how many zip lines over the water it has.
fn high_road(
    world: &mut World,
    sizes: &Sizes,
    houses: &[House],
    masts: &[Mast],
    twins: &[Twin],
) -> (usize, usize, usize) {
    if !high() {
        return (0, 0, 0);
    }
    let tell = tell();
    let plan = high_plan(sizes, houses, masts, twins);
    aloft::keep_free(plan.on_roofs(houses));
    if tell {
        for t in twins {
            let (a, b) = t.feet();
            engine::core::log::info!(
                "rope walk {:.1} m up from {:.1} {:.1} to {:.1} {:.1}",
                t.tall - 0.8,
                a.x,
                a.z,
                b.x,
                b.z
            );
        }
    }
    for w in &plan.walks {
        let d = w.to - w.from;
        let walk = KitPiece::new("catwalk", L)
            .sized([d.length() as f32, 0.2, w.wide])
            .flags(w.flags)
            .seed(w.seed);
        kit(world, walk, (w.from + w.to) * 0.5, (-d.z).atan2(d.x));
        if tell {
            engine::core::log::info!(
                "catwalk {:.1} m long, {} wide from {:.1} {:.1} {:.1} to {:.1} {:.1} {:.1}, \
                 {} to {}",
                d.length(),
                w.wide,
                w.from.x,
                w.from.y,
                w.from.z,
                w.to.x,
                w.to.y,
                w.to.z,
                houses[w.houses.0].name,
                houses[w.houses.1].name
            );
        }
    }
    for r in plan.ropes.iter().chain(&plan.over) {
        r.hang(world);
        if tell {
            engine::core::log::info!(
                "{} from {:.1} {:.1} {:.1} to {:?} at {:.1} {:.1} {:.1}",
                if r.zip { "zip line" } else { "tightrope" },
                r.from.x,
                r.from.y,
                r.from.z,
                r.ends.1,
                r.to.x,
                r.to.y,
                r.to.z
            );
        }
    }
    if roofed() {
        for link in &plan.roofs.links {
            lay(world, houses, link);
        }
        for c in &plan.roofs.climbs {
            // A roofer's ladder lies on the slates from the foot up to its hook (a hand
            // over them: the models' slates stand proud of the roof the table knows).
            let (a, b) = (c.from + DVec3::Y * 0.17, c.to + DVec3::Y * 0.17);
            let piece = KitPiece::new("roof_plank", L)
                .sized([
                    (b.x - a.x).hypot(b.z - a.z) as f32,
                    0.42,
                    (b.y - a.y) as f32,
                ])
                .flags(layers::ROOF_LADDER)
                .seed(c.house as u32 % 1000);
            let mid = DVec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5);
            kit(world, piece, mid, (a.z - b.z).atan2(b.x - a.x));
        }
        for up in &plan.roofs.ups {
            let ladder = KitPiece::new("ladder", L)
                .sized([0.5, up.tall as f32, 0.2])
                .seed(up.house as u32 % 1000);
            kit(world, ladder, up.foot, up.out.x.atan2(up.out.z));
        }
        if tell {
            for l in &plan.roofs.links {
                engine::core::log::info!(
                    "roof {:?} over {:.1} m from {:.1} {:.1} {:.1} to {:.1} {:.1} {:.1}",
                    l.span,
                    l.gap,
                    l.from.x,
                    l.from.y,
                    l.from.z,
                    l.to.x,
                    l.to.y,
                    l.to.z
                );
            }
        }
        let count = |span: Span| plan.roofs.links.iter().filter(|l| l.span == span).count();
        engine::core::log::info!(
            "vantress: the roof road has {} planks, {} ladders up to higher roofs, {} ropes, \
             {} places where two roofs meet, {} roofers' ladders up the slopes and {} ladders \
             up from the catwalks",
            count(Span::Plank),
            count(Span::Ladder),
            count(Span::Rope),
            count(Span::Step),
            plan.roofs.climbs.len(),
            plan.roofs.ups.len()
        );
    }
    (plan.walks.len(), plan.ropes.len(), plan.over.len())
}

/// The ways over the water from roof to roof, for those who do not care for bridges: between
/// each two islands whose houses look at each other a rope or two of the roof road, walked
/// either way, and a zip line down to each side from a house that stands well over one
/// across the water. Each hangs clear from end to end, and they are spread along the
/// channel, so that every stretch of it has one near.
fn over_water(sizes: &Sizes, houses: &[House], masts: &[Mast], plan: &mut High) {
    /// How far apart the middles of two ways over one channel are, m: two ropes, and a zip
    /// line and anything else.
    const ROPES: f64 = 22.0;
    const ZIPS: f64 = 13.0;
    let island = islands();
    let home: Vec<Option<usize>> = houses
        .iter()
        .map(|h| island.get(&h.raft).copied())
        .collect();
    let level = |a: DVec3, b: DVec3| (b.x - a.x).hypot(b.z - a.z);
    // The houses that face each other over the water between each two islands.
    let mut channels: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for ia in 0..houses.len() {
        for ib in ia + 1..houses.len() {
            let (Some(a), Some(b)) = (home[ia], home[ib]) else {
                continue;
            };
            let gap = level(houses[ia].at, houses[ib].at) - houses[ia].r - houses[ib].r;
            if a != b && gap <= 34.0 {
                channels
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((ia, ib));
            }
        }
    }
    // How many of these ways each house holds: two at most.
    let mut held = vec![0u8; houses.len()];
    let mut lines = plan.lines(houses);
    for (&(west, _), pairs) in &channels {
        let mut mids: Vec<DVec3> = Vec::new();
        let far = |mids: &[DVec3], line: &Line, apart: f64| {
            let mid = (line.from + line.to) * 0.5;
            mids.iter().all(|&m| level(m, mid) >= apart)
        };
        let mut ropes: Vec<Link> = pairs
            .iter()
            .filter_map(|&(ia, ib)| roof_link(sizes, houses, masts, &plan.walks, ia, ib))
            .filter(|l| matches!(l.span, Span::Rope | Span::Plank))
            .collect();
        ropes.sort_by(|x, y| x.cost.total_cmp(&y.cost).then(x.houses.cmp(&y.houses)));
        let mut laid = 0;
        for link in ropes {
            let (ia, ib) = link.houses;
            let line = link.line(houses);
            if laid < 2
                && held[ia] < 2
                && held[ib] < 2
                && far(&mids, &line, ROPES)
                && lines.iter().all(|l| line.passes(l))
                && plan.roofs.ups.iter().all(|u| u.spares(houses, &link))
            {
                laid += 1;
                held[ia] += 1;
                held[ib] += 1;
                mids.push((line.from + line.to) * 0.5);
                lines.push(line);
                plan.roofs.links.push(link);
            }
        }
        // The zip lines each way: off the higher eaves, one in four or five down.
        for eastward in [true, false] {
            let mut zips: Vec<(f64, Gate, Gate)> = Vec::new();
            for &(ia, ib) in pairs {
                let (up, down) = if (home[ia] == Some(west)) == eastward {
                    (ia, ib)
                } else {
                    (ib, ia)
                };
                if held[up] >= 2 || held[down] >= 2 || houses[up].h < houses[down].h {
                    continue;
                }
                // From the middle of the higher house and either half of it.
                let d = houses[down].at - houses[up].at;
                let beside = DVec3::new(-d.z, 0.0, d.x).normalize_or_zero();
                let half = houses[up].reach(beside) * 0.55;
                for by in [0.0, half, -half].map(|off| houses[up].at + beside * off) {
                    for (skew, low) in gates_toward(houses, down, by) {
                        let turn = 1.0 - houses[up].square(low.out());
                        if turn > 0.2 {
                            continue;
                        }
                        let Some(high) = Gate::at(houses, up, by, -low.out()) else {
                            continue;
                        };
                        let run = level(high.tie(), low.tie());
                        let drop = high.tie().y - low.tie().y;
                        if (9.0..=42.0).contains(&run)
                            && (f64::max(1.5, run * 0.07)..=run * 0.5).contains(&drop)
                        {
                            let steep = (drop / run - 0.22).abs();
                            let cost = run * 0.4 + steep * 40.0 + 15.0 * (skew + turn);
                            zips.push((cost, high, low));
                        }
                    }
                }
            }
            zips.sort_by(|x, y| x.0.total_cmp(&y.0));
            for (_, high, low) in zips {
                let seed = hash(high.house as i32, low.house as i32, 154);
                let rope = Rope::down((Hold::Roof(high.house), high.tie()), Some(high), low, seed);
                let line = rope.line();
                if far(&mids, &line, ZIPS)
                    && spare(houses, plan, &high)
                    && spare(houses, plan, &low)
                    && lines.iter().all(|l| line.passes(l))
                    && line.strikes(sizes, houses, masts, rope.ends).is_none()
                {
                    held[high.house] += 1;
                    held[low.house] += 1;
                    mids.push((line.from + line.to) * 0.5);
                    lines.push(line);
                    plan.over.push(rope);
                    break;
                }
            }
        }
    }
}

/// Lantern strings and washing from house to house across the lanes and alleys.
fn strings(world: &mut World, houses: &[House]) {
    let v = DVec3::new;
    for (ia, a) in houses.iter().enumerate() {
        let near = houses
            .iter()
            .enumerate()
            .skip(ia + 1)
            .map(|(ib, b)| (ib, b, a.at.distance(b.at) - a.r - b.r))
            .filter(|&(_, _, gap)| (1.2..=8.0).contains(&gap))
            .min_by(|x, y| x.2.total_cmp(&y.2));
        let Some((ib, b, _)) = near else {
            continue;
        };
        let h = hash(ia as i32, ib as i32, 95);
        if h % 100 >= 50 {
            continue;
        }
        let kind = if (h >> 8) % 100 < 62 {
            layers::LANTERNS
        } else {
            layers::CLOTHESLINE
        };
        let from = a.at + v(0.0, a.h * 0.56, 0.0);
        let to = b.at + v(0.0, b.h * 0.56, 0.0);
        rope_line(
            world,
            from,
            to,
            0.5 + ((h >> 16) % 50) as f32 / 100.0,
            kind,
            h,
        );
    }
}

/// Whether the city has its rain gear (`VANTRESS_RAIN=off`: without, for a picture of
/// before).
fn rained() -> bool {
    std::env::var("VANTRESS_RAIN").as_deref() != Ok("off")
}

/// What a rain chain leads the water to.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Catch {
    /// A barrel standing here (a chain close to the wall leans out over its near side).
    Barrel(DVec3),
    /// A bowl of pebbles on the deck.
    Bowl,
    /// The canal under the eave.
    Canal,
}

/// The way one house's roof gives up its rain: a chain of cups from its eave, what is under
/// it, and the gutter that brings it the water of a straight eave.
#[derive(Debug, Clone)]
struct Drain {
    /// Whose roof it is (the house's place in the list).
    house: usize,
    /// The point on the eave's edge, and out of the wall there.
    eave: DVec3,
    out: DVec3,
    catch: Catch,
    /// The way the gutter runs back from the chain, and its length.
    gutter: Option<(DVec3, f64)>,
}

impl Drain {
    /// Where the chain is hung: from the eave, or from its gutter's outlet.
    fn hook(&self) -> DVec3 {
        let drop = self
            .gutter
            .map_or(0.0, |(_, len)| rain::gutter_drop(len as f32) as f64);
        self.eave - DVec3::Y * drop
    }

    /// The foot of the chain: at a barrel's water, on the deck, on the canal.
    fn foot(&self) -> DVec3 {
        let y = match self.catch {
            Catch::Barrel(at) => at.y + rain::BARREL_BRIM as f64,
            Catch::Bowl => water_y() + DECK,
            Catch::Canal => water_y(),
        };
        self.eave.with_y(y)
    }
}

/// Whether a thing `r` round at `p` stands on decks all round.
fn on_deck(p: DVec3, r: f64) -> bool {
    [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
        .into_iter()
        .all(|(x, z)| {
            let q = p + DVec3::new(x, 0.0, z) * r;
            let (i, j) = raft_at(q);
            present(i, j)
        })
}

/// Where the roofs' water comes down: for most houses a chain of cups or two, at their
/// corners and at the ends of their straight eaves, which get gutters, wherever what already
/// stands there leaves room under the eave. Along the lanes it ends in barrels; in Argent
/// Heights, and where a barrel has no room, in a bowl of pebbles; over open water, in it.
fn drains(houses: &[House], quays: &Quays, set: &[Set]) -> Vec<Drain> {
    let mut out: Vec<Drain> = Vec::new();
    // (The houses' own boxes are in the list too, awnings, porches and all: a chain hangs
    // inside its own house's, and the table has seen to it that nothing is under it.)
    let others = |k: usize, p: DVec3, r: f64, up: f64| {
        set.iter().any(|s| {
            !(s.what == houses[k].name && s.at.distance(houses[k].at) < 0.5) && s.blocks(p, r, up)
        })
    };
    for (k, house) in houses.iter().enumerate() {
        let of_parts = house.made.as_ref().map(Made::hooks);
        let table = || EAVES.iter().find(|e| e.0 == house.name).map(|e| e.1);
        let Some(hooks) = of_parts.as_deref().or_else(table) else {
            continue;
        };
        let (i, j) = house.raft;
        let grand = cell(i, j) == b'A';
        let roll = hash(k as i32, 3, 150);
        if roll % 100 >= if grand { 55 } else { 90 } {
            continue;
        }
        let want = if grand {
            1
        } else {
            1 + (roll >> 8) as usize % 2
        };
        let turn = DQuat::from_rotation_y(house.yaw);
        // A gutter's end before a corner, the front before the other sides.
        let mut order: Vec<(u32, &Hook)> = hooks
            .iter()
            .enumerate()
            .map(|(n, hook)| {
                let luck = hash(k as i32, n as i32, 151) % 100;
                let gutter = if hook.5 != 0.0 { 60 } else { 0 };
                let front = if hook.0 == 2 { 45 } else { 0 };
                (luck + 200 - gutter - front, hook)
            })
            .collect();
        order.sort_by_key(|o| o.0);
        let mut hung = 0;
        for (n, &(_, &(side, along, far, level, gap, straight))) in order.iter().enumerate() {
            if hung == want {
                break;
            }
            let place = |along: f64, far: f64| match side {
                0 => DVec3::new(far, 0.0, along),
                1 => DVec3::new(-far, 0.0, along),
                2 => DVec3::new(along, 0.0, far),
                _ => DVec3::new(along, 0.0, -far),
            };
            let s = house.scale;
            let eave =
                house.at + turn * (place(along as f64, far as f64) + DVec3::Y * level as f64) * s;
            let outward = turn * place(0.0, 1.0);
            let deck = eave.with_y(water_y() + DECK);
            if out.iter().any(|d| d.eave.distance(eave) < 2.4) {
                continue;
            }
            let clear = |p: DVec3, r: f64, up: f64| {
                !others(k, p, r, up)
                    && houses
                        .iter()
                        .enumerate()
                        .all(|(o, h)| o == k || h.beside(p) > r + 0.05)
            };
            let reach = rain::BARREL_REACH as f64;
            let gutter = (straight != 0.0 && !grand).then(|| {
                let back = turn * place(straight.signum() as f64, 0.0);
                (back, straight.abs() as f64 * s)
            });
            // Room for the gutter all along the eave: no neighbour's wall, no catwalk.
            let gutter = gutter.filter(|&(back, len)| {
                let steps = (len / 0.5).ceil() as usize;
                (0..=steps).all(|n| {
                    let p = eave + back * (len * n as f64 / steps as f64) - DVec3::Y * 0.3;
                    clear(p, 0.1, 0.3)
                })
            });
            let catch = if on_deck(deck, 0.12) {
                // Its near side to the wall, under the chain if the eave is wide enough.
                let lean = (reach + 0.03 - gap as f64 * s).max(0.0);
                let barrel = deck + outward * lean;
                if !grand
                    && lean < 0.24
                    && (roll >> (12 + n % 8)) % 10 < 8
                    && on_deck(barrel, reach)
                    && clear(barrel, reach, 0.9)
                    && !quays.stood_in(barrel, 2.0 * reach)
                {
                    Catch::Barrel(barrel)
                } else if gap as f64 * s > 0.2
                    && on_deck(deck, 0.25)
                    && clear(deck, 0.25, 0.2)
                    && !quays.stood_in(deck, 0.5)
                {
                    Catch::Bowl
                } else {
                    continue;
                }
            } else if !on_water(deck) {
                continue;
            } else {
                Catch::Canal
            };
            let drain = Drain {
                house: k,
                eave,
                out: outward,
                catch,
                gutter,
            };
            let (foot, hook) = (drain.foot(), drain.hook());
            if !clear(foot, 0.1, hook.y - foot.y) {
                continue;
            }
            out.push(drain);
            hung += 1;
        }
    }
    out
}

/// Whether no deck comes within half a meter of `p`.
fn on_water(p: DVec3) -> bool {
    [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.0, 0.0)]
        .into_iter()
        .all(|(x, z)| {
            let (i, j) = raft_at(p + DVec3::new(x, 0.0, z) * 0.5);
            !present(i, j)
        })
}

/// Hangs the houses' rain chains and gutters, stands barrels and bowls under them, and puts
/// the town's paper umbrellas where people stand about in the rain: over every street cook,
/// over hawkers' goods on Knot Square, shut in a jar or drying open beside the doors'
/// benches. Returns how many chains, barrels, gutters and umbrellas there are.
fn rainwork(world: &mut World, houses: &[House], quays: &Quays) -> [usize; 4] {
    if !rained() {
        return [0; 4];
    }
    let v = DVec3::new;
    let set = SET.with(|s| s.borrow().clone());
    let mut count = [0; 4];
    for (k, d) in drains(houses, quays, &set).into_iter().enumerate() {
        let h = hash(k as i32, 5, 152);
        let (hook, foot) = (d.hook(), d.foot());
        // (To the nearest decimeter, so that chains share their meshes; the hook takes up
        // the rest.)
        let long = ((hook.y - foot.y) * 10.0).round() / 10.0;
        if tell() {
            engine::core::log::info!(
                "rain chain {:.1} {:.1} {:.1}, {long:.1} m, out {:.2} {:.2}, {}, {:?}, gutter {:.1} m",
                foot.x,
                foot.y,
                foot.z,
                d.out.x,
                d.out.z,
                houses[d.house].name,
                d.catch,
                d.gutter.map_or(0.0, |g| g.1)
            );
        }
        let chain = KitPiece::new("rain_chain", L)
            .sized([0.0, long as f32, 0.0])
            .seed(h % 3 * 25)
            .flags(if d.catch == Catch::Bowl {
                rain::CHAIN_BOWL
            } else {
                0
            });
        kit(world, chain, foot, (h >> 8) as f64 % 6.0);
        count[0] += 1;
        if let Catch::Barrel(at) = d.catch {
            let barrel = KitPiece::new("rain_barrel", L)
                .seed((h >> 4) % 6 * 25)
                .flags(if (h >> 12).is_multiple_of(3) {
                    rain::BARREL_LID
                } else {
                    0
                });
            // Its bucket stands along the wall, not out in the lane.
            let along = d.out.cross(DVec3::Y);
            let along = if h & 0x8_0000 == 0 { along } else { -along };
            leave(world, barrel, at, (-along.z).atan2(along.x));
            count[1] += 1;
        }
        if let Some((back, len)) = d.gutter {
            let long = (len * 5.0).floor() / 5.0;
            let gutter = KitPiece::new("rain_gutter", L)
                .sized([long as f32, 0.0, 0.0])
                .seed((h >> 16) % 3 * 25);
            // It runs back along its own -x.
            kit(world, gutter, d.eave + d.out * 0.02, back.z.atan2(-back.x));
            count[2] += 1;
        }
    }
    // Umbrellas. (The barrels have joined the list since.)
    let set = SET.with(|s| s.borrow().clone());
    let clear = |p: DVec3, r: f64, up: f64| {
        set.iter().all(|s| !s.blocks(p, r, up)) && houses.iter().all(|h| h.beside(p) > r)
    };
    for (n, s) in set.iter().enumerate() {
        let h = hash(n as i32, 9, 153);
        let own = |x: f64, z: f64| s.at + DQuat::from_rotation_y(s.yaw) * v(x, 0.0, z);
        match s.what.as_str() {
            // (A gallery over the stove keeps the rain off as well.)
            "cook_stand"
                if set
                    .iter()
                    .any(|g| g.what == "long_gallery" && g.blocks(own(0.1, -0.5), 1.0, 2.75)) => {}
            "cook_stand" => {
                let up = KitPiece::new("umbrella", L)
                    .sized([2.3, 2.75, 2.3])
                    .seed(h % 5 + 25 * ((h >> 8) % 3))
                    .flags(rain::UMBRELLA_UP);
                kit(world, up, own(0.1, -0.5), s.yaw);
                count[3] += 1;
            }
            "stoop" if h % 100 < 40 => {
                let shut = h % 100 < 24;
                let (r, off) = if shut { (0.2, 1.08) } else { (0.55, 1.45) };
                let spot = [1.0, -1.0]
                    .map(|side| own(side * off, if shut { 0.0 } else { 0.35 }))
                    .into_iter()
                    .find(|&p| on_deck(p, r) && clear(p, r, 0.9) && !quays.stood_in(p, 2.0 * r));
                if let Some(at) = spot {
                    if tell() {
                        engine::core::log::info!("umbrella {:.1} {:.1}, shut {shut}", at.x, at.z);
                    }
                    let piece = KitPiece::new("umbrella", L)
                        .seed((h >> 8) % 5)
                        .flags(if shut { rain::UMBRELLA_SHUT } else { 0 });
                    let turn = if shut {
                        s.yaw
                    } else {
                        s.yaw + ((h >> 12) % 100) as f64 / 50.0
                    };
                    leave(world, piece, at, turn);
                    count[3] += 1;
                }
            }
            _ => {}
        }
    }
    // Hawkers with no stall of their own, each under an umbrella with their goods about them.
    let (mid, reach) = plaza();
    let mut pitched: Vec<DVec3> = Vec::new();
    for n in 0..400 {
        if pitched.len() == 12 || WARD.with(|w| w.borrow().is_some()) {
            break;
        }
        let at = mid
            + v(
                (unit(n, 0, 154) * 2.0 - 1.0) * (reach.x - 1.6),
                0.0,
                (unit(n, 1, 154) * 2.0 - 1.0) * (reach.z - 1.6),
            );
        let rel = at - mid;
        // The four ways in stay open, and room to walk round the statue.
        if rel.x.abs() < 2.2
            || rel.z.abs() < 2.2
            || pitched.iter().any(|p| p.distance(at) < 4.6)
            || !clear(at, 1.25, 2.6)
            || quays.stood_in(at, 2.4)
        {
            continue;
        }
        let h = hash(n, 2, 154);
        let up = KitPiece::new("umbrella", L)
            .sized([2.3, 2.45, 2.3])
            .seed(h % 5 + 25 * ((h >> 8) % 3))
            .flags(rain::UMBRELLA_UP);
        kit(world, up, at, unit(n, 3, 154) * TAU);
        for g in 0..3 {
            let t = (g as f64 + 0.6 * unit(n, 4 + g, 154)) / 3.0 * TAU;
            good(
                world,
                b'K',
                at + v(t.cos(), 0.0, t.sin()) * 0.75,
                hash(n, 7 + g, 154),
            );
        }
        if tell() {
            engine::core::log::info!("hawker's umbrella {:.1} {:.1}", at.x, at.z);
        }
        pitched.push(at);
        count[3] += 1;
    }
    count
}

/// The wards the Build tool stamps with one click: a key, a name, and a map drawn as the
/// city's own is (a letter is a raft of that ward, a dot open water; north at the top).
pub(crate) const WARDS: &[(&str, &str, &[&str])] = &[
    ("lanes", "Lane block", &["LLL", "LLL"]),
    (
        "lantern",
        "Lantern Ward",
        &[".LLL.", "LLLLL", "LLLLL", ".LLL."],
    ),
    ("reach", "Fossil Reach quay", &["FFFF", "FFFF", ".FFF"]),
    ("raftworks", "Raftworks yard", &[".WWW", "WWWW", "WWW."]),
    ("reedwalk", "Reedwalk tannery", &["YYYY", "YYYY", "YYY."]),
    ("heights", "Argent Heights", &["AAAA", "AAAA", "AAAA"]),
    ("rainworks", "Rainworks row", &["RRR", "RRR"]),
];

/// From one raft's middle to the next, east and south: the grid wards are stamped on, so
/// that two stamped side by side are a hand's width apart like the rafts within them.
pub(crate) const WARD_PITCH: (f64, f64) = PITCH;

/// The decks of ward `k` for the tool's ghost, each in the frame of the first raft's middle
/// at the water's level.
pub(crate) fn ward_decks(k: usize) -> Vec<(KitPiece, Transform)> {
    let Some((_, _, rows)) = WARDS.get(k) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (j, row) in rows.iter().enumerate() {
        for (i, letter) in row.bytes().enumerate() {
            if letter == b'.' {
                continue;
            }
            let raft = KitPiece::new("raft", L)
                .sized([RAFT.0 as f32, DECK as f32, RAFT.1 as f32])
                .flags(1);
            let at = DVec3::new(i as f64 * PITCH.0, DECK, j as f64 * PITCH.1);
            out.push((raft, Transform::from_translation(at)));
        }
    }
    out
}

/// How many rafts ward `k` is across and deep.
pub(crate) fn ward_span(k: usize) -> (usize, usize) {
    WARDS.get(k).map_or((0, 0), |(_, _, rows)| {
        (rows.iter().map(|r| r.len()).max().unwrap_or(0), rows.len())
    })
}

/// Builds ward `k` with the middle of its first (north-west) raft over `origin`, a point at
/// the water's level, rolled with `seed`: decks, rows of houses and yards as the city's own
/// wards have them, plank quays, piers, boats and lamps along the water, lantern strings
/// and washing across the lanes. Everything is spawned into the scene as it is in the city;
/// returns how many houses were built, or `None` where this machine has no models.
pub(crate) fn stamp_ward(world: &mut World, k: usize, origin: DVec3, seed: u32) -> Option<usize> {
    let (_, _, rows) = WARDS.get(k)?;
    let root = world
        .get_resource::<engine::assets::AssetServer>()
        .map(|s| s.root())
        .unwrap_or_default();
    let sizes = Sizes::at(&root.join("fetched/city/vantress/parts"));
    if sizes.0.is_empty() {
        return None;
    }
    let mut cells = Vec::new();
    for (j, row) in rows.iter().enumerate() {
        for i in 0..row.len() {
            cells.push((i as i32, j as i32));
        }
    }
    let ward = Ward {
        rows: rows.iter().map(|r| r.bytes().collect()).collect(),
        origin,
        seed: 1 + (seed % 100_000) as i32,
    };
    WARD.with(|w| *w.borrow_mut() = Some(ward));
    SET.with(|s| s.borrow_mut().clear());
    galleries::clear_the_air();
    decks(world, &cells, &[]);
    let mut houses = Vec::new();
    let mut masts = Vec::new();
    let mut cranes = 0;
    stand(
        world,
        &sizes,
        &cells,
        &Quays::default(),
        &mut houses,
        &mut masts,
        &mut cranes,
    );
    strings(world, &houses);
    high_road(world, &sizes, &houses, &masts, &[]);
    galleries::dress_fronts(world, &houses, &Quays::default());
    aloft::dress_roofs(world, &houses);
    rainwork(world, &houses, &Quays::default());
    waterfront::waterfront(world, &cells, &Quays::default());
    WARD.with(|w| *w.borrow_mut() = None);
    Some(houses.len())
}

/// How many homes in a hundred have people in them (`VANTRESS_PEOPLE`; without it, or at 0,
/// the city stands empty, as it is built in the Build tool).
fn peopled() -> u32 {
    std::env::var("VANTRESS_PEOPLE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// What a model is to the people of the city: a home, a place of work, or nothing they go
/// into (the theatre's tent, the cranes).
fn kind(name: &str) -> Option<Kind> {
    Some(match name {
        "tavern" => Kind::Tavern,
        "warehouse" => Kind::Warehouse,
        "workshop" => Kind::Workshop,
        "shop_house" | "gilded_ledger" => Kind::Shop,
        "hall_of_seals" | "prison" => Kind::Hall,
        "pagoda" => Kind::Temple,
        "theatre_tent" | "winch_drum" | "bell_crane" => return None,
        _ => Kind::Home,
    })
}

/// The city as its people need it told (`engine_npc::populace`): every deck and crossing as
/// a floor, every house with its door and what it is for, Knot Square as the market and its
/// stalls. `share` homes in a hundred are lived in, spread over all the wards (the workplaces
/// take their hands from the homes nearest them).
///
/// The floors lie a finger under the planks the kit built, so feet stand on the planks: a
/// rope bridge's under its sag, a pile bridge's under its hump.
fn town_plan(sizes: &Sizes, houses: &[House], ways: &[Crossing], share: u32) -> TownPlan {
    let v = DVec3::new;
    let under = v(0.0, 0.04, 0.0);
    let mut plan = TownPlan {
        town: "vantress".into(),
        seed: 0x7a17,
        ..Default::default()
    };
    for j in 0..MAP.len() as i32 {
        for i in 0..MAP[0].len() as i32 {
            if present(i, j) {
                let lift = v(0.0, (unit(i, j, 23) - 0.5) * 0.05, 0.0);
                // (A floor reaches to the middle of the hand's width of water between two
                // rafts, so the floors of an island lie edge to edge: a stall's keeper or a
                // door over a seam stands on a floor.)
                plan.walks.push(Floor::new(
                    centre(i, j) + lift - under,
                    DVec2::new(PITCH.0 * 0.5, PITCH.1 * 0.5),
                    0.0,
                ));
            }
        }
    }
    for c in ways {
        let (a, b) = c.ends();
        let (mid, len) = ((a + b) * 0.5, a.distance(b));
        let yaw = if c.east() { 0.0 } else { -FRAC_PI_2 };
        let mut span = |mid: DVec3, len: f64, wide: f64, drop: f64| {
            plan.walks.push(Floor::new(
                mid - under - v(0.0, drop, 0.0),
                DVec2::new(len * 0.5, wide * 0.5),
                yaw as f32,
            ));
        };
        let sag = |len: f64| 0.2 + len * 0.03;
        match c.way {
            Way::PileBridge => span(mid, len + 0.3, 2.8, 0.08),
            Way::RopeBridge => span(mid, len, 1.5, sag(len) + 0.08),
            Way::Staged => {
                let side = if c.east() { 4.4 } else { 3.2 };
                let along = (b - a) / len;
                span(mid, side, side, 0.0);
                for (from, to) in [
                    (a, mid - along * (side * 0.5)),
                    (mid + along * (side * 0.5), b),
                ] {
                    let len = from.distance(to);
                    span((from + to) * 0.5, len, 1.5, sag(len) + 0.08);
                }
            }
            Way::PileWalk => span(mid, len + 0.3, 2.0, 0.0),
            Way::Planks => span(mid, len + 0.5, 2.6, 0.07),
            // (A punt on its rope is no floor.)
            Way::Ferry => {}
        }
    }
    let mut house = |id: String, name: &str, at: DVec3, yaw: f64, scale: f64, trade: &str| {
        let made = houses.iter().find(|h| h.made.is_some() && h.at == at);
        let size = match made.and_then(|h| h.made.as_ref()) {
            Some(made) => Some(made.size()),
            None => sizes.get(name),
        };
        let (Some(use_), Some([w, _, d])) = (kind(name), size) else {
            return;
        };
        plan.houses.push(PlanHouse {
            id,
            use_,
            floor: at,
            half: DVec2::new(w * scale * 0.5, d * scale * 0.5),
            yaw: yaw as f32,
            trade: trade.into(),
        });
    };
    for &(name, r, turns, scale) in LANDMARKS {
        let mid = (centre(r.0, r.1) + centre(r.2, r.3)) * 0.5;
        house(
            name.to_string(),
            name,
            mid,
            turns as f64 * FRAC_PI_2,
            scale as f64,
            "",
        );
    }
    for (k, h) in houses.iter().enumerate() {
        let (i, j) = h.raft;
        let home = kind(h.name) == Some(Kind::Home);
        if home && hash(k as i32, 3, 170) % 100 >= share {
            continue;
        }
        // The yards' own trades: Reedwalk tans, the Raftworks builds boats.
        let trade = match cell(i, j) {
            b'Y' => "tanner",
            b'W' => "boatwright",
            _ => "",
        };
        house(format!("h{k}"), h.name, h.at, h.yaw, h.scale, trade);
    }
    // (A house whose door opens over the water, at a raft's edge, is left to itself: its
    // people would start their day in the sump.)
    let all = std::mem::take(&mut plan.houses);
    plan.houses = all
        .into_iter()
        .filter(|h| on_walk(&plan, door(h)))
        .collect();
    let (mid, reach) = plaza();
    // (No strollers besides the townsfolk: the crowd's bodies are soldiers' until the
    // generated people are here.)
    plan.yards.push(PlanYard {
        name: MARKET_ROOM.into(),
        centre: mid,
        half: DVec2::new(reach.x, reach.z),
        yaw: 0.0,
        crowd: 0,
    });
    // A stall's keeper stands behind its counter, looking out over it at the buyers.
    let deep = sizes.get("market_stall").map_or(1.6, |s| s[2]);
    for (at, yaw, _) in stalls() {
        let facing = DQuat::from_rotation_y(yaw) * DVec3::Z;
        plan.stalls.push(PlanStall {
            at: at - facing * (deep * 0.5 + 0.45),
            facing: facing.as_vec3(),
        });
    }
    plan.pieces = SET.with(|s| s.borrow().iter().filter_map(furniture).collect());
    plan
}

/// A thing in the street as the townsfolk need it told: the benches, tubs, stoves, nets,
/// timber and eel pots they use, and what else stands in their way at the height of a knee.
/// (The kit's pieces and the townsfolk's have the same front, +z.)
fn furniture(s: &Set) -> Option<PlanPiece> {
    let kind = match s.what.as_str() {
        "stoop" => PieceKind::Bench,
        "wash_tub" => PieceKind::WashTub,
        "cook_stand" => PieceKind::CookStand,
        "net_rack" => PieceKind::NetRack,
        "timber_stack" => PieceKind::TimberStack,
        "eel_pots" => PieceKind::EelPots,
        "rain_barrel" | "shop_sign" | "barrel" | "crate" | "cart" => PieceKind::Other,
        _ => return None,
    };
    // (Of a shop's sign only the post stands in the lane: its arm is over their heads.)
    let half = if s.what == "shop_sign" {
        DVec2::splat(0.1)
    } else {
        DVec2::new(s.half.0, s.half.1)
    };
    Some(PlanPiece {
        kind,
        at: s.at,
        yaw: s.yaw as f32,
        half,
        tall: s.tall.0,
    })
}

/// People the city: households in a share of its homes, shopkeepers, stallholders, craftsmen
/// and dockers, who live their days once the world plays. The city keeps its own lanterns, so
/// the lamp posts the townsfolk system would stand at the bridge heads are taken away again.
fn people(world: &mut World, sizes: &Sizes, houses: &[House], ways: &[Crossing], share: u32) {
    let plan = town_plan(sizes, houses, ways, share);
    let made = engine_npc::populace::people_town(world, &plan);
    // The houses are whole models with no rooms inside: a room that keeps the sky's light out
    // would black out the foot of a portico or an arcade its model's box takes in.
    let mut rooms = world.query::<&mut engine::world::Room>();
    for mut room in rooms.iter_mut(world) {
        if room.name.starts_with("vantress.") {
            room.indoor = false;
        }
    }
    // Their bodies are the townsfolk system's stand-ins (fighters in their side's colour)
    // until generated people are here: in undyed and earth-dyed cloth at least, each their own.
    const CLOTH: [u32; 8] = [
        0x6b5a45, 0x7a6a52, 0x54483a, 0x5c4a3c, 0x4a5560, 0x6e4f3a, 0x59604a, 0x8a7a62,
    ];
    for (k, &e) in made.folk.iter().enumerate() {
        let color = CLOTH[(hash(k as i32, 5, 171) >> 4) as usize % CLOTH.len()];
        world.entity_mut(e).insert(engine_npc::StandIn {
            color: Some(color),
            plain: true,
        });
    }
    // No puppet booth, no barges and no piles of the townsfolk system's own making among the
    // city's models.
    if let Some(mut busking) = world.get_resource_mut::<engine_npc::busker::Busking>() {
        busking.quiet = true;
    }
    if let Some(mut haul) = world.get_resource_mut::<engine_npc::haul::Haul>() {
        haul.quiet = true;
    }
    let mut spots = world.query::<(Entity, &engine::world::UseSpot)>();
    let lamps: Vec<Entity> = spots
        .iter(world)
        .filter(|(_, s)| s.kind == engine::world::SpotKind::Other("lamp".into()))
        .map(|(e, _)| e)
        .collect();
    for &e in &lamps {
        world.despawn(e);
    }
    engine::core::log::info!(
        "vantress: {} people in {} houses ({} of them homes), {} floors, {} places",
        made.folk.len(),
        plan.houses.len(),
        plan.houses.iter().filter(|h| h.use_ == Kind::Home).count(),
        made.floors,
        made.spots - lamps.len()
    );
}

/// The halls' names in gold over their doors, as the city's picture has them: the landmark
/// (or the ward and the kind of house, for the ones that are a house of their ward: the one
/// nearest a spot), the name's number, and the middle of the board and its size on the
/// front of the model, in the model's own meters.
type Named = (&'static str, u32, [f64; 3], [f32; 2]);
const NAMED: &[Named] = &[
    ("gilded_ledger", 0, [0.0, 9.0, 6.2], [8.6, 0.85]),
    ("hall_of_seals", 1, [0.0, 7.35, 4.2], [3.9, 0.7]),
    ("prison", 5, [0.0, 9.95, 10.65], [8.4, 1.0]),
    ("theatre_tent", 6, [0.0, 5.05, 5.62], [5.0, 0.62]),
    ("warehouse", 2, [0.0, 3.65, 4.2], [4.6, 0.6]),
];

/// The two stores with a name: their ward, the raft of what they are named for (a winch, the
/// tanks), and which name it is.
const STORES: [(u8, (i32, i32), u32); 2] = [(b'W', (3, 18), 3), (b'R', (21, 3), 4)];

/// Hangs the halls' names. Returns how many there are.
fn names(world: &mut World, sizes: &Sizes, houses: &[House]) -> usize {
    if !marks() {
        return 0;
    }
    let mut n = 0;
    let mut hang = |world: &mut World, at: DVec3, yaw: f64, s: f64, named: &Named| {
        let &(_, name, on, [w, h]) = named;
        let sign = KitPiece::new("hall_sign", L)
            .sized([w * s as f32, h * s as f32, 0.0])
            .seed(name);
        let on = DQuat::from_rotation_y(yaw) * (DVec3::from_array(on) * s);
        kit(world, sign, at + on, yaw);
        n += 1;
    };
    for &(name, r, turns, scale) in LANDMARKS {
        let Some(named) = NAMED.iter().find(|n| n.0 == name) else {
            continue;
        };
        if sizes.get(name).is_none() {
            continue;
        }
        let mid = (centre(r.0, r.1) + centre(r.2, r.3)) * 0.5;
        hang(world, mid, turns as f64 * FRAC_PI_2, scale as f64, named);
    }
    // The Raftworks' and the Rainworks' own houses: the warehouse of the ward nearest its
    // winch, and nearest its tanks.
    let store = NAMED[NAMED.len() - 1];
    for &(letter, near, name) in &STORES {
        let to = centre(near.0, near.1);
        let house = houses
            .iter()
            .filter(|h| {
                let (i, j) = h.raft;
                h.name == "warehouse" && cell(i, j) == letter
            })
            .min_by(|a, b| a.at.distance(to).total_cmp(&b.at.distance(to)));
        if let Some(h) = house {
            hang(
                world,
                h.at,
                h.yaw,
                h.scale,
                &(store.0, name, store.2, store.3),
            );
        }
    }
    n
}

/// The boats under way: one on a stretch of open channel in seven, near the decks and clear
/// of the crossings. Nearly all carry a lantern for the evening.
fn under_way(world: &mut World, sizes: &Sizes, cells: &[(i32, i32)], quays: &Quays) {
    let v = DVec3::new;
    for &(i, j) in cells
        .iter()
        .filter(|&&(i, j)| cell(i, j) == b'.' && !quays.spanned.contains(&(i, j)))
    {
        let h = hash(i, j, 90);
        if !(h >> 4).is_multiple_of(7) {
            continue;
        }
        let near = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (2, 0),
            (-2, 0),
            (0, 2),
            (0, -2),
        ]
        .into_iter()
        .any(|(a, b)| present(i + a, j + b));
        if near {
            let name = if h & 0x100 == 0 {
                "cargo_boat"
            } else {
                "skiff"
            };
            let heading = ((h >> 12) % 628) as f64 / 100.0;
            let at = centre(i, j)
                + v(
                    ((h >> 20) % 100) as f64 / 25.0 - 2.0,
                    0.0,
                    ((h >> 26) % 32) as f64 / 8.0 - 2.0,
                );
            boat(
                world,
                sizes,
                name,
                at,
                v(heading.cos(), 0.0, heading.sin()),
                90,
            );
        }
    }
}

/// The middle of the map, and half its extent.
fn map_box() -> (DVec3, DVec3) {
    let (wide, deep) = (MAP[0].len() as i32, MAP.len() as i32);
    (
        (centre(0, 0) + centre(wide - 1, deep - 1)) * 0.5,
        DVec3::new(
            wide as f64 * PITCH.0 * 0.5,
            0.0,
            deep as f64 * PITCH.1 * 0.5,
        ),
    )
}

/// The great swamp that closes in round the city: where each of its trees stands and how
/// tall it is. They stand crown to crown in long ragged banks with open leads of water
/// between them, tallest in the middle of a bank; the nearest are three rafts from any deck,
/// clear of the boats, and past [`SWAMP_ENDS`] of the map's reach there are none.
fn swamp_banks() -> Vec<(DVec3, f64)> {
    const STEP: f64 = 8.6;
    let (middle, half) = map_box();
    // Smooth noise from 0 to 1: a value on every corner of a square grid, eased in between.
    let noise = |x: f64, z: f64, wide: f64, salt: u32| {
        let (x, z) = (x / wide, z / wide);
        let ease = |t: f64| t * t * (3.0 - 2.0 * t);
        let (i, j) = (x.floor() as i32, z.floor() as i32);
        let (a, b) = (ease(x - x.floor()), ease(z - z.floor()));
        let row = |j: i32| {
            let (l, r) = (unit(i, j, salt), unit(i + 1, j, salt));
            l + (r - l) * a
        };
        row(j) + (row(j + 1) - row(j)) * b
    };
    let across = (half.x * SWAMP_ENDS / STEP) as i32;
    let deep = (half.z * SWAMP_ENDS / STEP) as i32;
    let mut trees = Vec::new();
    for n in -deep..=deep {
        for m in -across..=across {
            let x = (m as f64 + 0.8 * (unit(m, n, 110) - 0.5)) * STEP;
            let z = (n as f64 + 0.8 * (unit(m, n, 111) - 0.5)) * STEP;
            // How far out of the middle, 1 at the map's edge, the corners a little rounded.
            let out = ((x / half.x).abs().powi(4) + (z / half.z).abs().powi(4)).powf(0.25);
            if out > SWAMP_ENDS {
                continue;
            }
            let at = middle + DVec3::new(x, 0.0, z);
            let i = (at.x / PITCH.0).round() as i32 + MID.0;
            let j = (at.z / PITCH.1).round() as i32 + MID.1;
            if (-3..=3).any(|a| (-3..=3).any(|b| present(i + a, j + b))) {
                continue;
            }
            // Thicker the further out.
            let bank = 0.68 * noise(x, z, 46.0, 112) + 0.32 * noise(x, z, 17.0, 113);
            let thick = bank - 0.575 + 0.16 * ((out - 1.0) / (SWAMP_ENDS - 1.0)).clamp(0.0, 1.0);
            if thick < 0.0 {
                continue;
            }
            let tall = 7.5 + 34.0 * thick.min(0.2) + 4.0 * unit(m, n, 114);
            trees.push((DVec3::new(at.x, 0.0, at.z), tall));
        }
    }
    trees
}

/// The two kinds of tree the swamp's banks grow, made known to the foliage module. A swamp
/// cypress is a larch's cousin in habit, a soft cone of level boughs with hanging twigs:
/// heavier, bare to a third of its height, never quite straight and flat at the top with age.
/// The water tupelo between them is an alder's: round-headed on a swollen foot. Their leaves
/// stay on here whatever the season: a drowned city wants its swamp.
fn swamp_kinds(world: &mut World) -> [&'static str; 2] {
    const KINDS: [&str; 2] = ["vantress cypress", "vantress tupelo"];
    let Some(mut library) = world.get_resource_mut::<engine_foliage::PlantLibrary>() else {
        return KINDS;
    };
    if let Some(larch) = library.id("larch") {
        let mut kind = library.get(larch).clone();
        kind.name = KINDS[0].into();
        kind.max_height_m = 20.0;
        kind.crown_radius_m = 4.5;
        kind.trunk_radius_m = 0.62;
        kind.bark_color = [0.12, 0.1, 0.082];
        kind.leaf_color = [0.056, 0.074, 0.043];
        kind.accent_color = [0.088, 0.096, 0.066];
        kind.seasons = None;
        kind.canopy_density = 1.0;
        kind.shape.crown_base = 0.38;
        kind.shape.branches = 5;
        kind.shape.angle_low_deg = 102.0;
        kind.shape.angle_high_deg = 78.0;
        kind.shape.gnarl = 0.6;
        kind.shape.tip_bend = -0.5;
        kind.shape.leaf_density = 1.05;
        library.add(kind);
    }
    if let Some(alder) = library.id("alder") {
        let mut kind = library.get(alder).clone();
        kind.name = KINDS[1].into();
        kind.max_height_m = 18.0;
        kind.crown_radius_m = 4.6;
        kind.trunk_radius_m = 0.55;
        kind.bark_color = [0.13, 0.115, 0.095];
        kind.leaf_color = [0.047, 0.063, 0.036];
        kind.accent_color = [0.078, 0.084, 0.052];
        kind.seasons = None;
        kind.shape.crown_base = 0.4;
        kind.shape.gnarl = 0.7;
        kind.shape.tip_bend = -0.35;
        library.add(kind);
    }
    KINDS
}

/// How far out the swamp's banks reach, as a share of the map's own half extent.
const SWAMP_ENDS: f64 = 1.9;

fn build(world: &mut World) {
    let v = DVec3::new;
    let sizes = Sizes::load();
    let cells: Vec<(i32, i32)> = (0..MAP.len() as i32)
        .flat_map(|j| (0..MAP[0].len() as i32).map(move |i| (i, j)))
        .collect();
    SET.with(|s| s.borrow_mut().clear());
    galleries::clear_the_air();
    // The ways over the water, and the decks with their landings kept clear.
    let ways = crossings(&sizes);
    decks(world, &cells, &ways);
    // The landmarks, each in the middle of its rafts, a lamp at either hand of its front.
    for &(name, r, turns, scale) in LANDMARKS {
        let Some([w, _, d]) = sizes.get(name) else {
            continue;
        };
        let mid = (centre(r.0, r.1) + centre(r.2, r.3)) * 0.5;
        part(world, name, mid, turns as f64 * FRAC_PI_2, scale);
        for side in [-1.0, 1.0] {
            let at = v(
                side * (w * scale as f64 * 0.5 + 0.2),
                0.0,
                d * scale as f64 * 0.5 + 1.0,
            );
            post(
                world,
                &sizes,
                local(mid, turns, at),
                (turns as f64 + 1.0 - side) * FRAC_PI_2,
            );
        }
    }
    square(world, &sizes);
    for c in &ways {
        cross(world, c);
    }
    let quays = Quays::of(&sizes, &ways);
    let mut houses = Vec::new();
    let mut masts = Vec::new();
    let mut cranes = 0;
    LEFT.with(|l| l.borrow_mut().clear());
    AFLOAT.with(|a| a.borrow_mut().clear());
    stand(
        world,
        &sizes,
        &cells,
        &quays,
        &mut houses,
        &mut masts,
        &mut cranes,
    );
    let left = LEFT.with(|l| {
        let mut count = BTreeMap::new();
        for (key, _) in l.borrow().iter() {
            *count.entry(*key).or_insert(0) += 1;
        }
        count
    });
    engine::core::log::info!("vantress: left at doors and on quays: {left:?}");
    let named = names(world, &sizes, &houses);
    engine::core::log::info!(
        "vantress: {named} halls carry their names, {} slipways",
        quays.slips.len()
    );
    under_way(world, &sizes, &cells, &quays);
    sump(world, &sizes, &cells);
    strings(world, &houses);
    let (walks, ropes, lines) = high_road(world, &sizes, &houses, &masts, &quays.twins);
    let [long, roofed, climbed] = galleries::dress_fronts(world, &houses, &quays);
    engine::core::log::info!(
        "vantress: {long} long galleries, {roofed} of them roofed, {climbed} with a stair outside"
    );
    let aloft = aloft::dress_roofs(world, &houses);
    engine::core::log::info!(
        "vantress: on the roofs {} pigeon lofts, {} casks, {} roof lights, {} patched leaks, \
         {} stove pipes, {} terraces, {} vanes, {} storks' nests",
        aloft[0],
        aloft[1],
        aloft[2],
        aloft[3],
        aloft[4],
        aloft[5],
        aloft[6],
        aloft[7]
    );
    let [chains, barrels, gutters, umbrellas] = rainwork(world, &houses, &quays);
    engine::core::log::info!(
        "vantress: {chains} rain chains, {barrels} of them into barrels, {gutters} gutters, \
         {umbrellas} paper umbrellas"
    );
    let [piers, moored, way] = waterfront::waterfront(world, &cells, &quays);
    engine::core::log::info!(
        "vantress: {piers} piers and jetties, {moored} boats of parts tied up, {way} under way"
    );
    let share = peopled();
    if share > 0 {
        people(world, &sizes, &houses, &ways, share);
    }
    // Swamp cypresses in clumps on the shallows round the city, clear of every deck.
    let (middle, half) = map_box();
    for k in 0..150 {
        let t = unit(k, 0, 96) * TAU;
        let reach = 0.96 + 0.6 * unit(k, 1, 96);
        // A ring that hugs the map's corners more than an ellipse would.
        let squared = |a: f64| a.signum() * a.abs().powf(0.6);
        let clump = middle
            + v(
                squared(t.cos()) * half.x * reach,
                0.0,
                squared(t.sin()) * half.z * reach,
            );
        for m in 0..2 + hash(k, 2, 96) % 4 {
            let m = m as i32;
            let at = clump
                + v(
                    (unit(k, m, 97) - 0.5) * 17.0,
                    0.0,
                    (unit(k, m, 98) - 0.5) * 17.0,
                );
            let i = (at.x / PITCH.0).round() as i32 + MID.0;
            let j = (at.z / PITCH.1).round() as i32 + MID.1;
            let decks = (-1..=1).any(|a| (-1..=1).any(|b| present(i + a, j + b)));
            // (Nor in a boat or on a pier.)
            let moored = SET.with(|s| s.borrow().iter().any(|s| s.off(at) < 2.2));
            if decks || moored {
                continue;
            }
            let s = 0.42 + 0.46 * unit(k, m, 99);
            let tree = part_at(
                world,
                "cypress",
                v(at.x, -0.5 * s, at.z),
                unit(k, m, 100) * TAU,
                s as f32,
            );
            if let Some(e) = tree {
                // Some darker, some greener, some greyer.
                tint(world, e, 7 + (hash(k, m, 101) >> 4) as usize % 4);
            }
        }
    }
    // Beyond them the swamp itself: living trees, which stand their knees in the water.
    if std::env::var("VANTRESS_SWAMP").as_deref() != Ok("off") {
        let banks = swamp_banks();
        engine::core::log::info!("vantress: {} trees in the swamp's banks", banks.len());
        let [cypress, tupelo] = swamp_kinds(world);
        for (k, (at, tall)) in banks.into_iter().enumerate() {
            let (kind, tall) = if hash(k as i32, 1, 115) % 100 < 62 {
                (cypress, tall)
            } else {
                (tupelo, tall * 0.82)
            };
            grow(world, kind, at - DVec3::Y * 0.35, tall);
        }
    }
    // Hearths: smoke from the chimney of about two houses in five. The renderer draws the
    // 64 bodies of fog nearest the eye, so a view shows the smoke of the streets round it.
    let mut smokes = 0;
    for (k, house) in houses.iter().enumerate() {
        let h = hash(k as i32, 7, 130);
        if let (Some(top), true) = (house.chimney(), h % 100 < 42) {
            // (One in five is also seen from the air: 20 or so.)
            smoke(world, top, h >> 8, smokes % 5 == 0);
            smokes += 1;
        }
    }
    // The big fires, seen from across the city: Reedwalk's vats, the Raftworks' forge and
    // pitch kettle, the kitchen of the Drunken Sailor, a smokehouse in Fossil Reach and a
    // bakery in the Lantern Ward.
    for (k, &(i, j, x, z, up, size)) in PLUMES.iter().enumerate() {
        plume(world, centre(i, j) + v(x, up, z), size, k as u32);
    }
    // Evening mist: banks lying on the water among the cypresses, a ring of them round the
    // city, thin and broken by day and thick enough at dusk to take the lanterns' glow.
    let mut banks = 0;
    for k in 0..26 {
        let t = (k as f64 + 0.5 * unit(k, 0, 140)) / 26.0 * TAU;
        let reach = 1.02 + 0.3 * unit(k, 1, 140);
        let squared = |a: f64| a.signum() * a.abs().powf(0.6);
        let at = middle
            + v(
                squared(t.cos()) * half.x * reach,
                0.9,
                squared(t.sin()) * half.z * reach,
            );
        let (long, wide) = (22.0 + 14.0 * unit(k, 2, 140), 11.0 + 8.0 * unit(k, 3, 140));
        let density = 0.03 + 0.03 * unit(k, 4, 140) as f32;
        let bank = FogVolume {
            shape: FogShape::Ellipsoid,
            half_extents: [long as f32, 1.5, wide as f32],
            density,
            albedo: [0.86, 0.9, 0.93],
            edge_falloff: 1.2,
            noise: 0.7,
            noise_scale: 7.0,
            anisotropy: 0.6,
            ..Default::default()
        };
        let e = fog(world, "Swamp mist", at, 0.0, bank);
        world.entity_mut(e).insert(Mist(density));
        banks += 1;
    }
    let lamps = world.query::<&PointLight>().iter(world).count();
    let drains = world.query::<&WaterOutfall>().iter(world).count();
    let (boats, lanterns, lights) = AFLOAT.with(|a| {
        let a = a.borrow();
        (
            a.len(),
            a.iter().filter(|b| b.1).count(),
            a.iter().filter(|b| b.2).count(),
        )
    });
    engine::core::log::info!(
        "vantress: {boats} boats on the water, {lanterns} with a lantern, {lights} of those \
         with a light"
    );
    engine::core::log::info!(
        "vantress: {} houses, {lamps} lamps, {drains} drains, {} models, {} crossings, \
         {lines} high lines, \
         {walks} catwalks, {} masts with {ropes} lines between them, {smokes} chimneys \
         smoking, {} big fires, {banks} mist banks",
        houses.len(),
        sizes.0.len(),
        ways.len(),
        masts.len(),
        PLUMES.len()
    );
}

/// The big fires' smoke: the raft, how far east and south of its middle, how high over the
/// deck the smoke starts, and how wide it is there (m).
const PLUMES: [(i32, i32, f64, f64, f64, f64); 6] = [
    (22, 18, 1.5, -1.0, 3.2, 1.5),
    (19, 19, -2.0, 1.5, 3.0, 1.2),
    (2, 18, 2.0, 2.0, 5.5, 1.4),
    (11, 10, 0.5, -2.0, 11.5, 1.2),
    (22, 11, 0.0, 1.0, 9.5, 1.1),
    (4, 10, -1.0, 0.0, 10.5, 1.0),
];

/// its middle): piers keep off.
const BOAT_EYES: [(i32, i32, f64, f64); 3] =
    [(9, 13, 0.4, 3.0), (17, 5, -2.0, 2.0), (21, 21, 3.6, 7.2)];

/// What floats on Vantress's water: a town sump's skin thin enough that the channels stay
/// water from the air (duckweed against the hulls and in the dead corners, froth in rows,
/// oil off the yards, leaves).
const SKIN: engine_water::WaterScum = engine_water::WaterScum {
    duckweed: 0.18,
    scum: 0.1,
    oil: 0.4,
    litter: 0.35,
};

/// The skin for the views of the whole city: from there the duckweed that lies thin round the
/// hulls runs together into meadows, which the city's picture has none of.
const FAR_SKIN: engine_water::WaterScum = engine_water::WaterScum {
    duckweed: 0.06,
    scum: 0.06,
    oil: 0.3,
    litter: 0.2,
};

/// The water's skin for a view from the city, or from `far` off (`VANTRESS_SKIN`: the same for
/// both).
fn skin(far: bool) -> engine_water::WaterScum {
    let usual = if far { FAR_SKIN } else { SKIN };
    match std::env::var("VANTRESS_SKIN").as_deref() {
        Ok("clean" | "kit") => engine_water::WaterScum::CLEAN,
        Ok("sump") => engine_water::WaterScum::sump(),
        Ok("swamp") => engine_water::WaterScum::swamp(),
        Ok("harbour") => engine_water::WaterScum::harbour(),
        Ok(list) => skin_of(list).unwrap_or(usual),
        Err(_) => usual,
    }
}

/// "weed,scum,oil,litter" in hundredths (`VANTRESS_SKIN`).
fn skin_of(list: &str) -> Option<engine_water::WaterScum> {
    let mut parts = list.split(',').map(|v| {
        v.trim()
            .parse::<f32>()
            .ok()
            .map(|v| (v / 100.0).clamp(0.0, 1.0))
    });
    let skin = engine_water::WaterScum {
        duckweed: parts.next()??,
        scum: parts.next()??,
        oil: parts.next()??,
        litter: parts.next()??,
    };
    parts.next().is_none().then_some(skin)
}

/// Vantress's water on every body of water in the scene. Sump water: a city's drains in a
/// swamp that does not flow, olive-brown and thick with what is in it, so nothing shows a
/// hand's depth down, and a greasy film dulls the mirror a little (`VANTRESS_WATER=slate` is
/// the cleaner slate blue the city had before). What floats on it is the water's own skin
/// (duckweed mats that pack against the hulls, froth in windrows, oil films, sodden leaves),
/// thinner than the water's own `sump` preset: at that cover the channels read from the air
/// as meadows between the islands. `VANTRESS_SKIN` picks one of the water's presets ("sump",
/// "swamp", "harbour"), "clean" none, "kit" none with the kit's floating mats laid out
/// instead (as before the water had a skin), or four covers in hundredths,
/// "weed,scum,oil,litter".
pub(crate) fn sump_water(world: &mut World) {
    let optics = if std::env::var("VANTRESS_WATER").as_deref() == Ok("slate") {
        engine_water::WaterOptics {
            absorption: [0.5, 0.42, 0.36],
            scattering: 3.0,
            scatter_color: [0.42, 0.5, 0.6],
            backscatter: 0.04,
            roughness: 0.04,
            foam: 0.7,
            caustics: 0.15,
            refraction: 0.3,
        }
    } else {
        engine_water::WaterOptics {
            absorption: [1.2, 1.05, 1.25],
            scattering: 3.0,
            scatter_color: [0.42, 0.4, 0.27],
            backscatter: 0.016,
            roughness: 0.08,
            foam: 0.5,
            caustics: 0.0,
            refraction: 0.15,
        }
    };
    let skin = skin(false);
    let mut bodies = world.query::<&mut engine_water::WaterBody>();
    for mut body in bodies.iter_mut(world) {
        body.optics = optics;
        body.scum = skin;
    }
    swamp_ground(world);
}

/// The light from below in a town on the sump: off its dark water and wet decks, as the
/// view shows them, and not off the meadow the renderer takes the ground for where it is
/// told nothing (its grass green would light the undersides of the galleries and the
/// eaves). The renderer measures the ground from the view only where a game asks for it,
/// because a mirror or a portal sees another ground: Vantress has neither.
fn swamp_ground(world: &mut World) {
    if let Some(mut settings) = world.get_resource_mut::<RenderSettings>() {
        settings.ground_from_view = true;
    }
}

/// Whether this script lays the far views' shadows and sky map out itself, as it did before
/// the renderer lifted them for a high camera (`VANTRESS_RIG=script`): kept to compare.
fn own_rig() -> bool {
    std::env::var("VANTRESS_RIG").as_deref() == Ok("script")
}

/// Before the renderer starts. With `VANTRESS_RIG=script`: shadow maps and the map of what is
/// open to the sky fine enough to hold a whole city seen from far off (their sizes are fixed
/// at startup).
pub fn startup(world: &mut World) {
    if !own_rig() {
        return;
    }
    let mut settings = world
        .get_resource::<RenderSettings>()
        .cloned()
        .unwrap_or_default();
    settings.shadow_map_size = 4096;
    settings.sky_occlusion_size = 4096;
    world.insert_resource(settings);
}

/// Sets the renderer up for a view of the whole city from `reach` meters off, or back for
/// the views from the decks (`None`).
///
/// A camera high over the city gets its shadow cascades and its map of what is open to the
/// sky from the renderer, which lifts both to where the view meets the ground. What is left
/// to this view: ambient occlusion that looks as far as a lane is wide, and fog lit as far
/// as the swamp's mist lies. (`VANTRESS_RIG=script` lays the shadows and the sky map out
/// here instead, as this script did before the renderer could.)
fn far_view(world: &mut World, reach: Option<f32>) {
    let usual = RenderSettings::default();
    let own = own_rig();
    let far = reach.is_some();
    let mut smokes = world.query::<(&Smoke, &mut FogVolume)>();
    for (smoke, mut body) in smokes.iter_mut(world) {
        // (And those thinner: a plume is a few pixels wide there, a blob if it is as thick.)
        body.density = smoke.density
            * match (far, smoke.far) {
                (true, false) => 0.0,
                (true, true) => 0.3,
                _ => 1.0,
            };
    }
    let mut waters = world.query::<&mut engine_water::WaterBody>();
    for mut water in waters.iter_mut(world) {
        water.scum = skin(far);
    }
    // From the air a bank of mist shows the grid the renderer marches its fog on: the far
    // views go without (`VANTRESS_AIR_MIST`, hundredths of its density, brings some back).
    if far {
        let share = std::env::var("VANTRESS_AIR_MIST")
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
            .map_or(0.0, |n| n / 100.0);
        let mut banks = world.query_filtered::<&mut FogVolume, With<Mist>>();
        for mut bank in banks.iter_mut(world) {
            bank.density *= share;
        }
    }
    let mut settings = world.resource_mut::<RenderSettings>();
    match reach {
        Some(reach) => {
            if own {
                settings.shadow_distance = reach * 1.7;
                settings.shadow_split_lambda = 0.0;
                settings.sky_occlusion_extent = reach * 2.4;
            }
            settings.ao_radius = 3.0;
            settings.volumetric_fog_range = reach * 1.5;
        }
        None => {
            settings.volumetric_fog_range = usual.volumetric_fog_range;
            settings.shadow_distance = usual.shadow_distance;
            settings.shadow_split_lambda = usual.shadow_split_lambda;
            settings.sky_occlusion_extent = usual.sky_occlusion_extent;
            settings.ao_radius = usual.ao_radius;
        }
    }
}

/// How a view is lit: the hour, the share of the sky under cloud, and how many times
/// brighter than for the streets the lanterns burn (from far off a lantern's pool of light
/// is a few pixels: a wide shot is lit for the wide shot).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Take {
    hour: f32,
    /// Twice the sky and more is a closed, grey one ([`Take::OVERCAST`]): the weather's own
    /// overcast, whose light has no side, and not only this much cloud under an open sky.
    clouds: f32,
    lamps: f32,
    /// Stops from the meter, where the take sets its own.
    stops: Option<f32>,
    /// How many times their own reach the lanterns' light carries, where the take sets it
    /// (else the square root of `lamps`: as far as the brighter light still shows).
    reach: Option<f32>,
    /// The picture's white balance where the take sets it: below zero cooler, as the blue
    /// hour is photographed (the renderer's own is 0).
    tint: Option<f32>,
    /// How much of their colour dim things lose where the take sets it (the renderer's own
    /// is what the eye loses at night; a photograph, 0, keeps it all).
    rods: Option<f32>,
    /// The picture's contrast where the take sets it (the renderer's own is 1): from high in
    /// the air the light in between lies over the city as a thin veil, and a photographer
    /// takes it off again.
    contrast: Option<f32>,
    /// How strong the picture's colours are where the take sets it (the renderer's own is 1).
    color: Option<f32>,
}

impl Take {
    /// The clouds of a take under a closed sky.
    const OVERCAST: f32 = 2.0;

    /// The streets' light at `hour`: the weather's own sky, the lanterns as they are.
    fn at(hour: f32) -> Self {
        Self {
            hour,
            clouds: engine::world::WeatherState::default().cloud_cover,
            lamps: 1.0,
            stops: None,
            reach: None,
            tint: None,
            rods: None,
            contrast: None,
            color: None,
        }
    }

    /// The takes an environment variable asks for, else `usual`: "1660" or "1852:90:300" or
    /// "1500:::-150" or "1848:100:600::60" or "1838:35:800:-60:35:-150:0:130", the hour, then
    /// the cloud cover, the lanterns' strength, the stops from the meter, the lanterns' reach,
    /// the white balance, the colour dim things lose, the contrast and the strength of the
    /// colours, all in hundredths; several with commas between.
    fn list(name: &str, usual: Take) -> Vec<Take> {
        let list: Vec<Take> = std::env::var(name)
            .unwrap_or_default()
            .split(',')
            .filter_map(|take| {
                let mut parts = take
                    .split(':')
                    .map(|p| p.trim().parse::<f32>().ok().map(|n| n / 100.0));
                Some(Take {
                    hour: parts.next()??,
                    clouds: parts.next().flatten().unwrap_or(usual.clouds),
                    lamps: parts.next().flatten().unwrap_or(usual.lamps),
                    stops: parts.next().flatten().or(usual.stops),
                    reach: parts.next().flatten().or(usual.reach),
                    tint: parts.next().flatten().or(usual.tint),
                    rods: parts.next().flatten().or(usual.rods),
                    contrast: parts.next().flatten().or(usual.contrast),
                    color: parts.next().flatten().or(usual.color),
                })
            })
            .collect();
        if list.is_empty() { vec![usual] } else { list }
    }

    /// Its name on a shot when a view is taken more than once.
    fn label(&self) -> String {
        let stops = self
            .stops
            .map_or(String::new(), |s| format!("_ev{:.0}", s * 100.0));
        let reach = self
            .reach
            .map_or(String::new(), |r| format!("_reach{:.0}", r * 100.0));
        let tint = self
            .tint
            .map_or(String::new(), |t| format!("_wb{:.0}", t * 100.0));
        let rods = self
            .rods
            .map_or(String::new(), |r| format!("_rods{:.0}", r * 100.0));
        let contrast = self
            .contrast
            .map_or(String::new(), |c| format!("_c{:.0}", c * 100.0));
        let color = self
            .color
            .map_or(String::new(), |c| format!("_s{:.0}", c * 100.0));
        format!(
            "_at_{:.0}_{:.0}_{:.0}{stops}{reach}{tint}{rods}{contrast}{color}",
            self.hour * 100.0,
            self.clouds * 100.0,
            self.lamps * 100.0
        )
    }
}

/// How many times their own strength the lanterns burn at now, and how many times their own
/// reach their light carries.
#[derive(Resource)]
struct LampGain(f32, f32);

/// The picture's white balance, the colour dim things lose, the contrast and the strength of
/// the colours, as the scene had them before any take set its own.
#[derive(Resource, Clone, Copy)]
struct Grade(f32, f32, f32, f32);

/// The weather the pictures are taken in (`VANTRESS_WEATHER`: "rain", "storm", "fog",
/// "clouds"); unset, the dry evening air the views were found in.
fn asked_air() -> Option<crate::town_mood::Air> {
    crate::town_mood::Air::named(&std::env::var("VANTRESS_WEATHER").ok()?)
}

/// How many times their own strength everything that shines by itself (lit windows, lanterns)
/// shines now, of those that have a material of their own.
#[derive(Resource)]
struct ShineGain(f32);

/// Lets everything that shines by itself shine `times` as strongly as in the streets: from
/// high in the air a lit window is a pixel or two of its whole wall, and would drown in it.
fn shine(world: &mut World, times: f32) {
    let was = world.get_resource::<ShineGain>().map_or(1.0, |g| g.0);
    if (times - was).abs() < 1e-3 {
        return;
    }
    let Some(mut materials) = world.get_resource_mut::<Assets<StandardMaterial>>() else {
        return;
    };
    let shining: Vec<_> = materials
        .iter()
        .filter(|(_, m)| m.emissive_strength > 0.0 && m.emissive != [0.0; 3])
        .map(|(h, _)| h)
        .collect();
    for h in shining {
        if let Some(m) = materials.get_mut(h) {
            m.emissive_strength *= times / was;
        }
    }
    world.insert_resource(ShineGain(times));
}

/// How much cooler a take under a closed sky is balanced.
const GREY_COOLER: f32 = 0.45;

/// Lights the scene for a take.
fn light(world: &mut World, take: Take, far: bool) {
    use crate::town_mood::Air;
    // Damp air lays a mist on open water, and across the whole city that mist is a grey
    // sheet: the far views are taken in dry air.
    if let Some(mut weather) = world.get_resource_mut::<engine_weather::Weather>() {
        weather.tweaks.humidity = far.then_some(0.4);
        weather.tweaks.fog = far.then_some(0.0);
    }
    let grey = take.clouds >= Take::OVERCAST;
    let air = asked_air().or(grey.then_some(Air::Clouds));
    if let Some(air) = air {
        air.set(world);
    } else if Air::of(world) == Some(Air::Clouds) {
        // (After a take under a closed sky the next one opens it again.)
        Air::Clear.set(world);
    }
    hold_hour(world, take.hour);
    // Where the sun stands tells a take before sunset (its last light is on every wall that
    // faces it) from one in the blue hour.
    if let (Some(sky), Some(climate), Some(sim)) = (
        world.get_resource::<engine_weather::Sky>(),
        world.get_resource::<engine_weather::Climate>(),
        world.get_resource::<engine_weather::WeatherSim>(),
    ) {
        let sun = engine_weather::sky::compute_lights(sky, climate, sim).sun_elevation_deg;
        engine::core::log::info!(
            "vantress: a take at {:.2} h, the sun {sun:.1} degrees up",
            take.hour
        );
    }
    if let Some(state) = world.get_resource::<engine::world::WeatherState>() {
        engine::core::log::info!(
            "vantress: {:.0} % cloud, {:.0} % humid, fog {:.3}",
            state.cloud_cover * 100.0,
            state.humidity * 100.0,
            state.fog
        );
    }
    if air.is_none()
        && let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>()
    {
        weather.cloud_cover = take.clouds;
    }
    // The mist burns off by day and gathers again as the light goes.
    let share = if (7.5..17.6).contains(&take.hour) {
        0.12
    } else {
        1.0
    };
    let mut banks = world.query::<(&Mist, &mut FogVolume)>();
    for (mist, mut bank) in banks.iter_mut(world) {
        bank.density = mist.0 * share;
    }
    // A take that grades the picture its own way leaves the next one what the scene had.
    let found = world.get_resource::<Grade>().copied();
    let mut grade = None;
    if let Some(mut settings) = world.get_resource_mut::<RenderSettings>() {
        let own = found.unwrap_or(Grade(
            settings.white_balance,
            settings.night_desaturation,
            settings.contrast,
            settings.saturation,
        ));
        // (Under a closed sky everything is lit by grey cloud, which the renderer's own
        // balance, set for sunlight, shows as yellow: a photographer cools it.)
        let usual = if air == Some(Air::Clouds) {
            own.0 - GREY_COOLER
        } else {
            own.0
        };
        settings.white_balance = take.tint.unwrap_or(usual);
        settings.night_desaturation = take.rods.unwrap_or(own.1);
        settings.contrast = take.contrast.unwrap_or(own.2);
        settings.saturation = take.color.unwrap_or(own.3);
        grade = Some(own);
    }
    if let (None, Some(grade)) = (found, grade) {
        world.insert_resource(grade);
    }
    // (`VANTRESS_AIR_SHINE`, hundredths.)
    let from_afar = std::env::var("VANTRESS_AIR_SHINE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .map_or(3.0, |n| n / 100.0);
    shine(world, if far { from_afar } else { 1.0 });
    // Lamps cast no shadows from afar, so a long reach lights roofs through the houses and
    // the whole city glows alike: a take from the air burns them brighter over a shorter
    // reach, as pools on the decks.
    let reach = take.reach.unwrap_or(take.lamps.sqrt());
    let (was, was_reach) = world
        .get_resource::<LampGain>()
        .map_or((1.0, 1.0), |g| (g.0, g.1));
    if (take.lamps - was).abs() > 1e-3 || (reach - was_reach).abs() > 1e-3 {
        let mut lamps = world.query::<&mut PointLight>();
        for mut lamp in lamps.iter_mut(world) {
            lamp.intensity_lm *= take.lamps / was;
            lamp.range *= reach / was_reach;
        }
        world.insert_resource(LampGain(take.lamps, reach));
    }
}

/// Steps that let the city's people be about their day at `hour` of a market day: the clock
/// is set `seconds` before it and the world runs that long, two seconds a frame with the
/// view turned out over the open swamp (a frame of the whole city would take as long as the
/// people do), then time stands still, as it does while a scene is edited.
fn settle(steps: &mut Vec<Step>, hour: f32, seconds: u32) {
    use engine::core::time::TimeSource;
    const FRAME_S: f64 = 2.0;
    let from = hour as f64 - seconds as f64 / 3600.0;
    steps.push(Step::Camera(
        DVec3::new(0.0, 3.0, -420.0),
        DVec3::new(0.0, 3.0, -900.0),
    ));
    steps.push(Step::Do(Box::new(move |world, _| {
        world.insert_resource(engine::world::GameClock {
            timescale: 1.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, from)
        });
        let mut time = world.resource_mut::<Time>();
        time.resume();
        time.set_source(TimeSource::Manual { step_secs: FRAME_S });
        time.set_max_delta(FRAME_S);
        let mut fixed = world.resource_mut::<FixedTime>();
        let hz = fixed.hz();
        fixed.set_max_steps((FRAME_S * hz) as u32);
    })));
    steps.push(Step::Wait((seconds as f64 / FRAME_S).ceil() as u32));
    steps.push(Step::Do(Box::new(|world, _| {
        let mut time = world.resource_mut::<Time>();
        time.set_source(TimeSource::Realtime);
        time.set_max_delta(0.25);
        time.pause();
        world.resource_mut::<FixedTime>().set_max_steps(8);
        tell_people(world);
    })));
}

/// Says in the log where the city's people are: how many, how many of them on the decks of
/// each ward, and the lowest of them (nobody should be in the water).
fn tell_people(world: &mut World) {
    let mut q = world.query::<(&Transform, &engine_npc::days::Resident)>();
    let mut wards: BTreeMap<char, u32> = BTreeMap::new();
    let (mut low, mut count) = (f64::MAX, 0);
    for (t, _) in q.iter(world) {
        let (i, j) = raft_at(t.translation);
        *wards.entry(cell(i, j) as char).or_default() += 1;
        low = low.min(t.translation.y);
        count += 1;
    }
    let hour = world
        .get_resource::<engine::world::GameClock>()
        .map_or(0.0, |c| c.hour());
    engine::core::log::info!(
        "vantress: at {hour:.2} h {count} people, by ward {wards:?} ('.' is off the decks), \
         the lowest at {low:.2} m"
    );
}

/// A run of `VANTRESS_PILOT`: "x y z dx dy dz", with "@524" in front to start it before that
/// view and not the first, and "own" behind for the view over the runner's shoulder. The
/// movement system's pilot stands at that spot (its feet) and goes off along (dx, dy, dz), or
/// stands still for zeros.
struct Run {
    before: Option<u32>,
    feet: DVec3,
    along: Vec3,
    own: bool,
}

impl Run {
    /// The runs of a text, one after another between semicolons ("here" is not one of them).
    fn parse(text: &str) -> Vec<Self> {
        text.split(';')
            .filter(|run| !run.contains("here"))
            .filter_map(|run| {
                let spot: Vec<f64> = run
                    .split_whitespace()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                let [x, y, z, dx, dy, dz] = spot[..] else {
                    return None;
                };
                Some(Self {
                    before: run
                        .split_whitespace()
                        .find_map(|s| s.strip_prefix('@')?.parse().ok()),
                    feet: DVec3::new(x, y, z),
                    along: Vec3::new(dx as f32, dy as f32, dz as f32),
                    own: run.contains("own"),
                })
            })
            .collect()
    }

    /// The steps that start it, the camera already where the run is watched from. `step` is
    /// the game time of a frame in milliseconds (0: as long as it took to draw), `play` that
    /// the world does not play yet.
    fn set_off(self, steps: &mut Vec<Step>, step: u32, play: bool) {
        if play {
            steps.push(Step::Do(Box::new(move |world, editor| {
                crate::town_run::sync_now(world);
                crate::editor::play(world, editor);
                if step > 0 {
                    let step_secs = step as f64 / 1000.0;
                    world
                        .resource_mut::<Time>()
                        .set_source(engine::core::time::TimeSource::Manual { step_secs });
                    // A long frame still gets all its fixed steps: none of its time is
                    // dropped.
                    let mut fixed = world.resource_mut::<FixedTime>();
                    let steps = (step_secs * fixed.hz()).ceil() as u32;
                    fixed.set_max_steps(steps.max(8));
                }
                // While the world plays the weather runs too, and a front soon greys the sky:
                // the pictures of a run keep the sky the still pictures have.
                if let Some(mut weather) = world.get_resource_mut::<engine_weather::Weather>() {
                    weather.auto = false;
                    weather.tweaks.cloud_cover =
                        Some(engine::world::WeatherState::default().cloud_cover);
                }
            })));
            steps.push(Step::Wait(4));
        }
        // The scene has a dozen frames to come in for the view before the runner sets off, or
        // the first pictures of the run have their near roofs still blurred.
        steps.push(Step::Wait(12));
        let Self {
            feet, along, own, ..
        } = self;
        steps.push(Step::Do(Box::new(move |world, _| {
            crate::town_run::put_runner(world, Some(feet), along, own);
        })));
        // (A way that leans up starts with a jump, onto a zip line for one: a fifth of a
        // second of it.)
        if along.y > 0.5 {
            steps.push(Step::Wait((200 / step.max(16)).max(1)));
            steps.push(Step::Do(Box::new(|world, _| {
                crate::town_run::release_jump(world);
            })));
        }
    }
}

/// Vantress after its picture: the whole city from the south, then Knot Square, a channel
/// from a boat, a lane in the Lantern Ward, the wards' landmarks, the square from a gallery
/// and the city in its swamp, by day (380 to 389) and at dusk (390 to 399), then the ways
/// over the water and the sump (480 to 484, 490 to 494), the high road over the lanes
/// (485 to 489, 495 to 499), the rope walks over the channels (500 and 501, 550 and 551)
/// and the works of Reedwalk and Fossil Reach (502 to 505, 552 to 555).
/// `VANTRESS_ONLY` ("380,390") picks shots, `VANTRESS_WAIT` the frames before each,
/// `VANTRESS_DAY` the day's hour in hundredths (1400), `VANTRESS_DUSK` the evening's (1860;
/// several with commas are each taken), `VANTRESS_AIR_DAY` and `VANTRESS_AIR_DUSK` the takes
/// of the two views of the whole city (see `Take::list`), `VANTRESS_AIR_VIEW`
/// ("x y z x y z lens") where those are taken from, `VANTRESS_AIR_HAZE` how thick the air
/// is in them (12; the streets' `VANTRESS_HAZE`, 40), `VANTRESS_AIR_SHINE` how strongly
/// lit windows shine in them (300, hundredths), `VANTRESS_WATER=slate` the cleaner
/// water the city had before, and `VANTRESS_DAY_EV` and `VANTRESS_EV` how far from the
/// meter the views from above the roofs are taken by day and in the evening, in tenths of a
/// stop (-13, -7; the streets' `VANTRESS_STREET_EV`, 0; `VANTRESS_AIR_EV`, 14, for the
/// whole city in a take that names no stops of its own). `VANTRESS_HIGH=off` leaves the
/// high road out, `=tell` logs where its pieces lie, `VANTRESS_TWINS=off` leaves the
/// channels' twin masts out, `VANTRESS_SWAMP=off` the swamp's banks; `VANTRESS_TRY` takes
/// trial views (520 on, 570 on), `VANTRESS_TRY_TAKE` the takes of those (see `Take::list`).
/// `VANTRESS_WEAR=off` builds it with new decks and bare doorsteps (no stains, repairs,
/// moss, sedge or puddles; no benches, tubs, eel pots, nets, timber, cooks or shop signs);
/// views 506 to 509 (556 to 559 at dusk) are of those. `VANTRESS_BOATS=dark` leaves the
/// boats' lanterns out, `=tell` logs where the boats that carry one lie; views 510 to 512
/// (560 to 562 at dusk) are of boats with theirs. `VANTRESS_ROOFS=off` leaves the road over
/// the roofs out (its planks, ladders, ropes and roofers' ladders, and the ladders up to it
/// from the catwalks; `VANTRESS_HIGH=tell` logs where its ways lie); views 513 to 518 (563
/// to 568 at dusk) are of it.
/// `VANTRESS_MARKS=off` builds it without the market's tents, the great hides, the slipways,
/// the halls' names and the avenue of Argent Heights.
/// `VANTRESS_WORKS=off` builds the city without Reedwalk's pits, flumes and vats, Fossil
/// Reach's glass sheds and the drains' pouring streams. `VANTRESS_PEOPLE` (homes in a hundred
/// that are lived in; unset: none) gives the city its townsfolk, and the script then plays
/// the scene and lets them be about their day for `VANTRESS_SETTLE` seconds (240) before
/// each pass of pictures.
/// `VANTRESS_PILOT` ("x y z dx dy dz") plays the scene with the movement system's runner
/// set down at that spot and steered along that way: the trial views are then pictures of
/// a run, `VANTRESS_STEP` (milliseconds of game time a frame) spacing them evenly. A way
/// that leans up (dy over 0.5) starts with a jump: onto the zip line overhead. Several
/// runs, each from a view on ("@524 x y z dx dy dz; @531 ..."), come after one another,
/// the views before the first of them still pictures.
pub fn city(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let env = |name: &str, default: u32| -> u32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let stops = |name: &str, default: i32| -> f32 {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default) as f32
            / 10.0
    };
    let wait = env("VANTRESS_WAIT", 30);
    let dusks: Vec<f32> = std::env::var("VANTRESS_DUSK")
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<f32>().ok())
        .map(|h| h / 100.0)
        .collect();
    let dusks = if dusks.is_empty() { vec![18.6] } else { dusks };
    let day = env("VANTRESS_DAY", 1400) as f32 / 100.0;
    // From far off the sun stands lower than for the streets: long shadows give the roofs
    // and lanes their depth, as a photograph from the air has them. (At 14 h and 15 h the sun
    // glares off the water on the right of the picture.)
    let air_days = Take::list("VANTRESS_AIR_DAY", Take::at(16.4));
    // The whole city in the evening is taken as its own picture has it: under a closed sky with
    // the sun still just up, so the light is grey and comes from everywhere, and the lamps,
    // brighter than on the streets and over a shorter reach, show as points along the walks. It
    // is taken a stop over the meter, which reads the pale swamp round the city. All that wet
    // wood and slate mirrors the grey sky, a pale sheen that a photographer takes off with a
    // filter: here the contrast does (and as that strengthens the colours too, they are taken
    // back). In the blue hour after that everything but the lamps comes out blue, whatever the
    // balance.
    let air_dusks = Take::list(
        "VANTRESS_AIR_DUSK",
        Take {
            hour: 17.55,
            clouds: Take::OVERCAST,
            lamps: 14.0,
            stops: Some(1.0),
            reach: Some(0.5),
            tint: Some(-0.7),
            rods: Some(0.0),
            contrast: Some(2.05),
            color: Some(0.48),
        },
    );
    let haze = env("VANTRESS_HAZE", 40) as f32 * 1e-6;
    let air_haze = env("VANTRESS_AIR_HAZE", 12) as f32 * 1e-6;
    // From the air the meter reads mostly water, darker than the roofs, and would wash the
    // city out: both are taken under it, by day well under (at half a stop the houses and
    // trees came out pale as frost).
    let by_day = stops("VANTRESS_DAY_EV", -13);
    let at_dusk = stops("VANTRESS_EV", -7);
    // The streets are taken at the meter; in the rain at dusk it reads the lanterns and the
    // sky's last light, and would leave the houses between them black.
    let street = stops("VANTRESS_STREET_EV", 0);
    // Takes in the blue hour: there the meter reads the lanterns and would leave the water and
    // the swamp black, so the whole city is taken a stop and a half over it.
    let air_dusk = stops("VANTRESS_AIR_EV", 14);
    let only = std::env::var("VANTRESS_ONLY").unwrap_or_default();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "vantress".into();
            editor.grid = false;
            editor.icons = false;
            lake(world, v(0.0, 0.0, 0.0), 0.0);
            sump_water(world);
            // Clear evening air: the far wards stay readable from across the city, with no
            // ground fog off the weather either.
            world.resource_mut::<FogSettings>().density = haze;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
            }
            // The plants grow in the frame that sets them, not over the next hundred: a
            // picture is not taken of half a swamp.
            if let Some(mut loading) = world.get_resource_mut::<engine_foliage::FoliageLoading>() {
                loading.background = false;
            }
            build(world);
        })),
        Step::Wait(3),
    ];
    // `VANTRESS_PILOT`: see `Run`. "here x y z x y z" (an eye and where it looks) presses the
    // Build tool's "Run from here" from that view instead.
    // `VANTRESS_PEOPLE` (homes in a hundred that are lived in): the world plays, and before
    // the first view by day and the first at dusk the people get `VANTRESS_SETTLE` seconds
    // (240) to be about what they do at that hour; then time stands still for the pictures.
    let lived_in = peopled() > 0;
    let settle_s = env("VANTRESS_SETTLE", 240);
    if lived_in {
        steps.push(Step::Do(Box::new(|world, editor| {
            crate::town_run::sync_now(world);
            crate::editor::play(world, editor);
        })));
        steps.push(Step::Wait(4));
    }
    let pilot = std::env::var("VANTRESS_PILOT").unwrap_or_default();
    let spot: Vec<f64> = pilot
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    if let ([ex, ey, ez, tx, ty, tz], true) = (&spot[..], pilot.contains("here")) {
        // "here", an eye and where it looks: the Build tool's "Run from here" from that view.
        steps.push(Step::Camera(v(*ex, *ey, *ez), v(*tx, *ty, *tz)));
        steps.push(Step::Wait(2));
        steps.push(Step::Do(Box::new(crate::town_run::run_from_view)));
        steps.push(Step::Wait(8));
    }
    let mut runs = Run::parse(&pilot);
    // `VANTRESS_STEP` (milliseconds): each frame is that much game time, whatever the frame
    // took to draw, so the pictures of a run are evenly spaced like a film's.
    let step = env("VANTRESS_STEP", 0);
    let mut playing = false;
    // A raft's middle on the map, at the water.
    let at = |i: i32, j: i32| {
        v(
            (i - MID.0) as f64 * PITCH.0,
            0.0,
            (j - MID.1) as f64 * PITCH.1,
        )
    };
    // The views: lens, eye, where it looks, frames to settle, and the name by day.
    let eye = DECK + 1.7;
    let mut views: Vec<(f32, DVec3, DVec3, u32, &str)> = vec![
        // As the city's own picture has it: from high over the south shore, the wards
        // filling the frame.
        (
            28.0,
            v(0.0, 276.0, 250.0),
            v(0.0, 0.0, 9.0),
            wait * 3,
            "vantress_from_the_south",
        ),
        (
            58.0,
            at(13, 13) + v(1.2, eye, -3.4),
            at(13, 9) + v(-1.0, 6.5, 0.0),
            wait,
            "knot_square_and_the_market",
        ),
        (
            55.0,
            at(9, 13) + v(0.4, 1.9, 3.0),
            at(9, 7) + v(-0.6, 5.0, 0.0),
            wait,
            "lantern_run_channel_from_a_boat",
        ),
        (
            58.0,
            at(2, 10) + v(0.0, eye, 2.9),
            at(7, 10) + v(0.0, 3.4, 2.6),
            wait,
            "a_lane_in_the_lantern_ward",
        ),
        (
            40.0,
            at(3, 7) + v(6.0, 24.0, 18.0),
            at(3, 2) + v(2.0, 8.0, 2.0),
            wait,
            "the_pagoda_and_the_hanging_theatre",
        ),
        (
            40.0,
            at(21, 7) + v(-8.0, 28.0, 22.0),
            at(21, 3) + v(0.0, 4.0, 0.0),
            wait,
            "the_rainworks_cisterns",
        ),
        (
            40.0,
            at(7, 23) + v(0.0, 40.0, 26.0),
            at(7, 18) + v(0.0, 3.0, 0.0),
            wait,
            "the_raftworks_and_the_dockside_prison",
        ),
        (
            40.0,
            at(21, 23) + v(6.0, 38.0, 24.0),
            at(21, 18) + v(0.0, 3.0, 2.0),
            wait,
            "reedwalk_yards",
        ),
        // As the square's own picture has it: from a gallery at its south-west corner, the
        // market below, the Gilded Ledger behind the statue and the Hall of Seals to the right.
        (
            58.0,
            at(13, 11) + v(-13.0, 8.6, 13.4),
            at(13, 11) + v(3.0, 4.6, -12.0),
            wait,
            "knot_square_from_a_gallery",
        ),
        // From lower and further off: the house fronts, and the swamp the city floats in.
        (
            34.0,
            v(-30.0, 205.0, 300.0),
            v(0.0, 0.0, 12.0),
            wait * 3,
            "vantress_in_its_swamp",
        ),
        // The ways over the water (480 on by day, 490 on at dusk): a rope bridge from the
        // Lantern Ward to the pagoda quarter, walked up to.
        (
            58.0,
            at(2, 7) + v(-4.7, eye + 0.2, -3.7),
            at(2, 5) + v(-4.4, 2.2, 4.8),
            wait,
            "the_rope_bridge_to_the_pagoda_quarter",
        ),
        // The long pile bridge from Argent Heights to the Rainworks, from a boat south of it.
        (
            55.0,
            at(17, 5) + v(-2.0, 1.6, 2.0),
            at(16, 3) + v(3.0, 2.6, 3.5),
            wait,
            "the_long_bridge_to_the_rainworks",
        ),
        // The Raftworks' ferry and pile walk to the prison's island.
        (
            50.0,
            at(8, 21) + v(-1.0, 7.0, 3.0),
            at(8, 18) + v(-2.0, 0.5, 3.0),
            wait,
            "the_ferry_and_the_pile_walk_to_the_prison",
        ),
        // Fossil Reach to Reedwalk: a pile walk, and two rope bridges by a staging raft.
        (
            50.0,
            at(17, 15) + v(0.0, 9.0, 0.0),
            at(21, 15) + v(0.0, 0.5, -3.0),
            wait,
            "the_ways_from_fossil_reach_to_reedwalk",
        ),
        // The sump: Reedwalk's drains, scum and duckweed along its south quays, from a boat
        // close under the hulls.
        (
            50.0,
            at(21, 21) + v(3.6, 1.1, RAFT.1 * 0.5 + 2.4),
            at(19, 21) + v(0.0, 0.3, RAFT.1 * 0.5 + 0.3),
            wait,
            "reedwalks_drains_and_the_sump",
        ),
        // The high road (485 on by day, 495 on at dusk): a catwalk with a rope rail from
        // house to house over a lane of the Lantern Ward, looked up at from the lane.
        (
            58.0,
            v(-99.0, 2.2, -6.9),
            v(-93.7, 4.0, -6.4),
            wait,
            "a_catwalk_over_a_lane",
        ),
        // A bare beam to balance over, and another behind it, two lanes further north.
        (
            58.0,
            v(-81.5, 2.3, -25.9),
            v(-70.0, 4.6, -26.0),
            wait,
            "beams_over_a_lane",
        ),
        // A bamboo scaffold up a back wall, the climb from the lane to the catwalks.
        (
            58.0,
            v(-106.5, 2.3, 1.2),
            v(-112.6, 5.0, 4.4),
            wait,
            "a_scaffold_up_a_back_wall",
        ),
        // The tallest: up a town house of Argent Heights, from its garden.
        (
            58.0,
            v(16.0, 2.4, -89.5),
            v(9.8, 5.5, -82.8),
            wait,
            "a_scaffold_in_argent_heights",
        ),
        // Two masts with crow's nests and the tightrope between them, behind the pagoda and
        // the Hanging Theatre, from a boat north of their island.
        (
            55.0,
            v(-118.0, 1.8, -112.0),
            v(-123.2, 10.0, -93.4),
            wait,
            "masts_and_a_tightrope_behind_the_pagoda",
        ),
        // The channels' rope walks (500 on by day, 550 on at dusk): the twin masts between
        // Knot Square and the prison's island, from a boat east of them.
        (
            62.0,
            v(31.0, 1.8, 47.0),
            v(14.2, 7.5, 43.7),
            wait,
            "the_rope_walk_to_the_prison_island",
        ),
        // The longest: three rafts of water from the Raftworks to the prison's island, over
        // the pile walk and the ferry, from a boat south of them.
        (
            52.0,
            v(-60.0, 3.0, 88.0),
            v(-60.6, 8.5, 58.8),
            wait,
            "the_long_rope_from_the_raftworks",
        ),
        // The works (502 on by day, 552 on at dusk): Reedwalk's tanning pits on its south
        // quay, from over the deck beside them.
        (
            45.0,
            at(23, 20) + v(5.2, 4.2, 3.6),
            at(23, 20) + v(-1.5, 1.1, -1.5),
            wait,
            "the_tanning_pits_of_reedwalk",
        ),
        // Their flume pouring spent liquor into the sump, from a boat off the quay.
        (
            50.0,
            at(23, 20) + v(5.8, 1.8, 11.5),
            at(23, 20) + v(-1.7, 1.4, 2.5),
            wait,
            "a_flume_pours_into_the_sump",
        ),
        // Two of the great vats among the houses of Reedwalk's west half, from their yard.
        (
            42.0,
            at(19, 19) + v(-5.5, 2.35, 4.5),
            at(19, 19) + v(1.0, 3.0, 0.0),
            wait,
            "the_vats_of_reedwalk",
        ),
        // Fossil Reach's two glass sheds by the bell crane, from a mast's height off the
        // quay (at dusk their roofs glow).
        (
            40.0,
            at(23, 11) + v(14.8, 7.5, 9.0),
            at(23, 11) + v(0.0, 3.5, -4.0),
            wait,
            "the_glass_sheds_of_fossil_reach",
        ),
        // The lived-in lanes. A net over its rack between two heaps of eel pots on Fossil
        // Reach's north quay, from a boat.
        (
            50.0,
            at(21, 8) + v(0.0, 1.9, -13.8),
            at(21, 8) + v(0.0, 1.5, -2.8),
            wait,
            "nets_and_eel_pots_on_fossil_reachs_quay",
        ),
        // Two cooks at their stoves in the pagoda quarter, a timber stack between them.
        (
            55.0,
            at(5, 4) + v(0.0, 2.2, 9.0),
            at(5, 4) + v(0.0, 1.2, 3.0),
            wait,
            "two_cooks_in_the_pagoda_quarter",
        ),
        // Eel pots stacked at a door of the Lantern Ward, on an old deck.
        (
            50.0,
            at(4, 10) + v(3.1, 2.0, 4.7),
            at(4, 10) + v(-1.4, 0.9, 2.1),
            wait,
            "eel_pots_at_a_door_in_the_lantern_ward",
        ),
        // The Raftworks' south quay from a boat: timber seasoning, a cobbler's sign.
        (
            55.0,
            at(1, 19) + v(-5.6, 1.9, 13.2),
            at(1, 19) + v(-5.6, 1.6, 2.7),
            wait,
            "timber_on_the_raftworks_quay",
        ),
        // Boats under way with their lanterns (510 on by day, 560 on at dusk, when they are
        // lit). A skiff in the channel before Fossil Reach, from the Rainworks' south quay.
        (
            50.0,
            v(93.0, 1.7, -56.0),
            v(98.8, 1.5, -48.5),
            wait,
            "a_skiff_with_its_lantern_before_fossil_reach",
        ),
        // A skiff turning into the channel between the Lantern Ward and Knot Square, from
        // another boat.
        (
            50.0,
            v(-40.7, 1.6, -49.5),
            v(-47.0, 1.5, -46.7),
            wait,
            "a_skiff_with_its_lantern_off_the_lantern_ward",
        ),
        // Covered boats under the garden walls of Argent Heights, from the open water north
        // of them.
        (
            50.0,
            v(31.0, 1.8, -115.0),
            v(25.6, 1.8, -105.5),
            wait,
            "covered_boats_under_argent_heights",
        ),
        // The road over the roofs. As one who runs it sees it: along a plank ten meters up
        // in the Pagoda quarter, the pagoda at the left hand and the market below.
        (
            65.0,
            v(-112.57, 12.4, -59.48),
            v(-113.02, 10.4, -66.7),
            wait,
            "along_a_plank_ten_meters_up_in_the_pagoda_quarter",
        ),
        // In the Lantern Ward: a plank over a market lane, and at its far end a roofer's
        // ladder up the slates to the ridge.
        (
            65.0,
            v(-122.6, 9.9, 6.2),
            v(-123.63, 7.6, 0.07),
            wait,
            "a_plank_and_a_roofers_ladder_in_the_lantern_ward",
        ),
        // The same road from under it: planks from eave to eave over a lane of the Lantern
        // Ward, seen from the deck.
        (
            60.0,
            v(-150.0, 2.2, -16.0),
            v(-142.0, 7.0, -16.0),
            wait,
            "planks_over_a_lane_of_the_lantern_ward",
        ),
        // The highest plank of the city, fourteen meters up between the roof terraces of
        // two lodging houses.
        (
            50.0,
            v(-95.5, 18.6, 30.5),
            v(-103.5, 14.0, 23.5),
            wait,
            "a_plank_between_two_roof_terraces",
        ),
        // Where a plank comes onto a roof and a roofer's ladder goes on up to the ridge,
        // its hooks over it beside the chimney.
        (
            55.0,
            v(-134.0, 9.9, -3.2),
            v(-136.2, 8.9, -7.4),
            wait,
            "a_roofers_ladder_up_to_the_ridge",
        ),
        // Reedwalk: a ladder from a low roof up to the eave of the next.
        (
            45.0,
            v(115.0, 6.8, 89.0),
            v(108.5, 5.6, 86.3),
            wait,
            "a_ladder_up_to_a_higher_roof_in_reedwalk",
        ),
        // The frame of the city's own picture: the wards fill it from side to side, the swamp
        // only shows round the edges.
        (
            36.0,
            v(-8.0, 165.0, 205.0),
            v(-8.0, 0.0, 22.0),
            wait * 3,
            "vantress_as_its_picture_has_it",
        ),
    ];
    // `VANTRESS_AIR_VIEW` ("x y z x y z lens") looks at the whole city from somewhere else.
    let asked: Vec<f64> = std::env::var("VANTRESS_AIR_VIEW")
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    if let (&[ex, ey, ez, tx, ty, tz, lens], Some(last)) = (asked.as_slice(), views.last_mut()) {
        (last.0, last.1, last.2) = (lens as f32, v(ex, ey, ez), v(tx, ty, tz));
    }
    // `VANTRESS_TRY` ("x y z x y z lens; ...": an eye, where it looks, a lens in degrees, and
    // if need be the frames to settle) takes trial views, numbered from 520 by day and from
    // 570 at dusk: for finding a camera without a build in between.
    views.resize(40, (50.0, DVec3::ZERO, DVec3::ZERO, 0, ""));
    for (n, text) in std::env::var("VANTRESS_TRY")
        .unwrap_or_default()
        .split(';')
        .enumerate()
    {
        let f: Vec<f64> = text
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        let frames = f.get(7).map_or(wait, |&n| n as u32);
        if let [ex, ey, ez, tx, ty, tz, lens] = f[..f.len().min(7)] {
            let name: &str = Box::leak(format!("trial_{n}").into_boxed_str());
            views.push((lens as f32, v(ex, ey, ez), v(tx, ty, tz), frames, name));
        }
    }
    let several = dusks.len() > 1;
    let mut passes = vec![(0u32, day, by_day)];
    passes.extend(dusks.iter().map(|&hour| (1u32, hour, at_dusk)));
    let mut settled = None;
    for (pass, hour, compensation) in passes {
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = match k {
                0..10 => 380 + pass * 10 + k as u32,
                10..20 => 470 + pass * 10 + k as u32,
                _ => 480 + pass * 50 + k as u32,
            };
            if name.is_empty()
                || !only.is_empty() && !only.split(',').any(|n| n.parse() == Ok(number))
            {
                continue;
            }
            if lived_in && settled != Some(pass) {
                settled = Some(pass);
                settle(&mut steps, hour, settle_s);
            }
            // From the decks the meter reads the houses; from the air it reads the water.
            // The whole city from far off is its own kind of view: see `far_view`.
            let far = from.y > 100.0;
            let compensation = match (far && pass > 0, from.y > 10.0) {
                (true, _) => air_dusk,
                // The pagoda's view by day is half bright sky and open water, and the meter
                // would leave the quarter itself in the dark.
                (_, true) if pass == 0 && k == 4 => compensation + 1.5,
                (_, true) => compensation,
                _ => street,
            };
            let takes = match (far, pass) {
                (false, _) if name.starts_with("trial") => {
                    Take::list("VANTRESS_TRY_TAKE", Take::at(hour))
                }
                (false, _) => vec![Take::at(hour)],
                (true, 0) => air_days.clone(),
                (true, _) => air_dusks.clone(),
            };
            for &take in &takes {
                let reach = from.distance(to) as f32;
                let compensation = take.stops.unwrap_or(compensation);
                steps.push(Step::Do(Box::new(move |world, editor| {
                    light(world, take, far);
                    far_view(world, far.then_some(reach));
                    world.resource_mut::<FogSettings>().density = if far { air_haze } else { haze };
                    if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
                        c.projection = Projection::Perspective {
                            fov_y_deg,
                            near: if far { reach * 0.5 } else { 0.3 },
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
                if let Some(k) = runs
                    .iter()
                    .position(|r| r.before.is_none_or(|n| n == number))
                {
                    runs.remove(k).set_off(&mut steps, step, !playing);
                    playing = true;
                }
                steps.push(Step::Wait(frames));
                steps.push(Step::Do(Box::new(|world, _| {
                    crate::town_run::tell_runner(world);
                })));
                let label = match (pass, several, takes.len() > 1) {
                    (_, _, true) => take.label(),
                    (0, _, _) => String::new(),
                    (_, false, _) => "_at_dusk".into(),
                    (_, true, _) => format!("_at_{:.0}", take.hour * 100.0),
                };
                steps.push(Step::Shot(Box::leak(
                    format!("{number}_{name}{label}").into_boxed_str(),
                )));
            }
        }
    }
    ShotScript::new(dir, steps)
}

/// `--script vantress_models`: every generated model this machine has, in a row on grass with
/// a crate a step before its front, by day and at dusk. `VANTRESS_MODELS` ("skiff,pagoda")
/// picks some.
pub fn models(dir: impl Into<PathBuf>) -> ShotScript {
    let v = DVec3::new;
    let only = std::env::var("VANTRESS_MODELS").unwrap_or_default();
    let sizes = Sizes::load();
    let mut names: Vec<&String> = sizes
        .0
        .keys()
        .filter(|name| only.is_empty() || only.split(',').any(|n| n == name.as_str()))
        .collect();
    names.sort();
    let mut row: Vec<(String, f64, [f64; 3])> = Vec::new();
    let mut x = 0.0;
    for name in names {
        let size = sizes.0[name];
        x += size[0] * 0.5;
        row.push((name.clone(), x, size));
        x += size[0] * 0.5 + 6.0;
    }
    let placed = row.clone();
    let mut steps = vec![
        Step::Do(Box::new(move |world, editor| {
            viewport_only(world);
            crate::shots::meadow(world, editor);
            editor.grid = false;
            editor.icons = false;
            for (name, x, size) in &placed {
                part(world, name, v(*x, 0.0, 0.0), 0.0, 1.0);
                part(
                    world,
                    "crate_empty",
                    v(*x, 0.0, size[2] * 0.5 + 1.2),
                    0.0,
                    1.0,
                );
            }
        })),
        Step::Wait(3),
    ];
    for (pass, hour) in [(0, 10.5f32), (1, 18.6)] {
        steps.push(Step::Do(Box::new(move |world, _| hold_hour(world, hour))));
        for (k, (name, x, [w, h, d])) in row.iter().enumerate() {
            let reach = h.max(*w).max(*d) * 1.25 + 2.0;
            steps.push(Step::Camera(
                v(x + reach * 0.62, h * 0.55 + reach * 0.22, reach * 0.9),
                v(*x, h * 0.45, 0.0),
            ));
            steps.push(Step::Wait(if k == 0 { 40 } else { 10 }));
            let label = if pass == 0 { "day" } else { "dusk" };
            steps.push(Step::Shot(Box::leak(
                format!("{}_{name}_{label}", 400 + k + pass * 40).into_boxed_str(),
            )));
        }
    }
    ShotScript::new(dir, steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A city of houses that are all alike is no city, and one of houses that are all meshes
    /// of their own is more than a graphics card holds.
    #[test]
    fn the_rows_are_built_of_many_houses_and_few_meshes() {
        let (_, houses, ..) = planned();
        let made: Vec<&Made> = houses.iter().filter_map(|h| h.made.as_ref()).collect();
        let mut count: HashMap<u64, usize> = HashMap::new();
        for m in &made {
            *count.entry(m.piece.key()).or_default() += 1;
        }
        let most = count.values().max().copied().unwrap_or(0);
        println!(
            "{} houses of parts and {} models, {} meshes, the most seen one {most} times",
            made.len(),
            houses.len() - made.len(),
            count.len()
        );
        assert!(made.len() > 250);
        assert!((60..=130).contains(&count.len()), "{} meshes", count.len());
        assert!(most <= 24, "one house stands {most} times");
    }

    #[test]
    fn a_point_knows_its_raft() {
        for (i, j) in [(0, 0), (13, 11), (26, 22), (5, 17)] {
            let on_it = centre(i, j) + DVec3::new(5.9, 3.0, -4.7);
            assert_eq!(raft_at(on_it), (i, j));
        }
    }

    #[test]
    fn a_house_knows_where_its_walls_are() {
        let house = House {
            name: "tenement",
            raft: (0, 0),
            at: DVec3::ZERO,
            yaw: 0.0,
            scale: 1.0,
            r: 3.0,
            h: 10.0,
            along: DVec3::X,
            half: (3.0, 2.0),
            scaffold: None,
            made: None,
        };
        assert!((house.reach(DVec3::X) - 3.0).abs() < 1e-9);
        assert!((house.reach(DVec3::Z) - 2.0).abs() < 1e-9);
        let diagonal = DVec3::new(1.0, 0.0, 1.0).normalize();
        assert!((house.reach(diagonal) - 2.0 * 2f64.sqrt()).abs() < 1e-9);
        assert!(house.square_to(DVec3::X) && house.square_to(-DVec3::Z));
        assert!(!house.square_to(diagonal));
        // In a row turned a quarter its width runs north and south.
        let turned = House {
            along: local(DVec3::ZERO, 1, DVec3::X),
            ..house
        };
        assert!((turned.reach(DVec3::X) - 2.0).abs() < 1e-9);
        assert!((turned.reach(DVec3::Z) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn a_stamped_ward_reads_its_own_map_and_leaves_the_citys_alone() {
        let city = (cell(2, 2), present(13, 11), centre(14, 11), hash(3, 4, 5));
        assert!(!stamping());
        assert_eq!(hash(3, 4, 5), roll_of(3, 4, 5));
        let ward = Ward {
            rows: vec![b".LL".to_vec(), b"LLL".to_vec()],
            origin: DVec3::new(100.0, 2.0, -40.0),
            seed: 7,
        };
        WARD.with(|w| *w.borrow_mut() = Some(ward));
        assert!(stamping());
        assert_eq!((cell(0, 0), cell(1, 0), cell(3, 0)), (b'.', b'L', b'.'));
        // Every raft drawn is there, nothing else, and none of the city's named blocks.
        assert!(present(1, 0) && present(2, 1) && !present(0, 0) && !present(5, 5));
        assert!(landmark(12, 8).is_none() && !within(SQUARE, 13, 11));
        assert_eq!(
            centre(1, 1),
            DVec3::new(100.0 + PITCH.0, 2.0 + DECK, -40.0 + PITCH.1)
        );
        assert_eq!(water_y(), 2.0);
        assert_ne!(hash(3, 4, 5), city.3, "a ward rolls its own dice");
        // A raft of a stamped ward faces one of the four ways, like any other.
        assert!(facing(1, 0) < 4 && facing(2, 1) < 4);
        WARD.with(|w| *w.borrow_mut() = None);
        assert_eq!(
            (cell(2, 2), present(13, 11), centre(14, 11), hash(3, 4, 5)),
            city
        );
        assert_eq!(water_y(), 0.0);
    }

    #[test]
    fn every_ward_is_one_island_with_a_deck_for_each_raft() {
        for (k, (key, label, rows)) in WARDS.iter().enumerate() {
            let rafts: Vec<(i32, i32)> = rows
                .iter()
                .enumerate()
                .flat_map(|(j, row)| {
                    row.bytes()
                        .enumerate()
                        .filter(|&(_, b)| b != b'.')
                        .map(move |(i, _)| (i as i32, j as i32))
                })
                .collect();
            assert!(rafts.len() >= 4, "{key}");
            assert!(!label.is_empty());
            assert_eq!(ward_decks(k).len(), rafts.len(), "{key}");
            let (across, deep) = ward_span(k);
            assert!(across >= 2 && deep >= 2, "{key}");
            // Walking from raft to raft reaches them all.
            let mut seen = HashSet::from([rafts[0]]);
            let mut open = vec![rafts[0]];
            while let Some((i, j)) = open.pop() {
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let next = (i + a, j + b);
                    if rafts.contains(&next) && seen.insert(next) {
                        open.push(next);
                    }
                }
            }
            assert_eq!(seen.len(), rafts.len(), "{key} is in pieces");
        }
        assert!(ward_decks(WARDS.len()).is_empty());
        assert_eq!(ward_span(WARDS.len()), (0, 0));
    }

    /// The models a machine may or may not have: with none, the landmarks' rafts are built
    /// on like their neighbours; with all, they are landmarks.
    fn models(all: bool) -> Sizes {
        let mut map = HashMap::new();
        if all {
            for l in LANDMARKS {
                map.insert(l.0.to_string(), [8.0, 8.0, 8.0]);
            }
        }
        Sizes(map)
    }

    /// The swamp closes in on every side of the city and keeps off its decks and boats.
    #[test]
    fn the_swamp_closes_in_all_round_and_keeps_off_the_decks() {
        let trees = swamp_banks();
        assert!((700..1200).contains(&trees.len()), "{} trees", trees.len());
        let (middle, half) = map_box();
        let mut sides = [0; 8];
        for (at, tall) in &trees {
            assert!((7.0..19.0).contains(tall), "{tall} m tall");
            let d = *at - middle;
            sides[((d.z / half.z).atan2(d.x / half.x) / TAU * 8.0).rem_euclid(8.0) as usize] += 1;
            for (i, j) in (0..MAP.len() as i32)
                .flat_map(|j| (0..MAP[0].len() as i32).map(move |i| (i, j)))
                .filter(|&(i, j)| present(i, j))
            {
                assert!(centre(i, j).distance(*at) > 25.0, "a tree by raft {i} {j}");
            }
        }
        assert!(sides.iter().all(|&n| n > 25), "{sides:?}");
    }

    /// The rafts reached from the statue's deck to deck and over `ways`.
    fn reached(ways: &[Crossing]) -> HashSet<(i32, i32)> {
        let mut seen = HashSet::from([MID]);
        let mut open = vec![MID];
        while let Some((i, j)) = open.pop() {
            let decks = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .map(|(a, b)| (i + a, j + b))
                .filter(|&(a, b)| present(a, b));
            let over = ways.iter().filter_map(|c| {
                if c.from == (i, j) {
                    Some(c.to)
                } else if c.to == (i, j) {
                    Some(c.from)
                } else {
                    None
                }
            });
            for next in decks.chain(over).collect::<Vec<_>>() {
                if seen.insert(next) {
                    open.push(next);
                }
            }
        }
        seen
    }

    #[test]
    fn every_raft_is_reached_on_foot_from_the_statue() {
        let rafts = (0..MAP.len() as i32)
            .flat_map(|j| (0..MAP[0].len() as i32).map(move |i| (i, j)))
            .filter(|&(i, j)| present(i, j))
            .count();
        for all in [false, true] {
            let ways = crossings(&models(all));
            // Bridges and walks alone, without waiting for a ferry.
            let dry: Vec<Crossing> = ways
                .iter()
                .copied()
                .filter(|c| c.way != Way::Ferry)
                .collect();
            assert_eq!(reached(&dry).len(), rafts, "landmark models: {all}");
        }
    }

    #[test]
    fn every_island_has_two_ways_off_it_and_they_land_in_the_open() {
        for all in [false, true] {
            let sizes = models(all);
            let ways = crossings(&sizes);
            let island = islands();
            let count = island.values().max().map_or(0, |n| n + 1);
            assert!(count >= 9, "the nine wards are islands, found {count}");
            for k in 0..count {
                let off = ways
                    .iter()
                    .filter(|c| (island[&c.from] == k) != (island[&c.to] == k))
                    .count();
                assert!(off >= 2, "island {k} has {off} ways off it");
            }
            for c in ways.iter().filter(|c| c.way != Way::Planks) {
                let step = if c.east() { (1, 0) } else { (0, 1) };
                let near = landing(&sizes, c.from.0, c.from.1, step);
                let far = landing(&sizes, c.to.0, c.to.1, (-step.0, -step.1));
                assert!(
                    near != Landing::Shut && far != Landing::Shut,
                    "{c:?} lands behind a house"
                );
                let (a, b) = c.ends();
                assert!(a.distance(b) < 25.0, "{c:?} is {} m long", a.distance(b));
            }
        }
    }

    /// `cargo test -p editor print_crossings -- --ignored --nocapture`: the list.
    #[test]
    #[ignore]
    fn print_crossings() {
        let island = islands();
        for c in crossings(&models(true)) {
            let (a, b) = c.ends();
            println!(
                "{:?} {}{} ({},{}) to ({},{}), {:.1} m, slide {:.1}{}",
                c.way,
                cell(c.from.0, c.from.1) as char,
                cell(c.to.0, c.to.1) as char,
                c.from.0,
                c.from.1,
                c.to.0,
                c.to.1,
                a.distance(b),
                c.slide,
                if c.main { ", main" } else { "" },
            );
        }
        println!("{} islands", island.values().max().map_or(0, |n| n + 1));
        for j in 0..MAP.len() as i32 {
            let row: String = (0..MAP[0].len() as i32)
                .map(|i| {
                    if present(i, j) {
                        cell(i, j) as char
                    } else {
                        '.'
                    }
                })
                .collect();
            println!("map {row}");
        }
        // What stands on each raft: a row of houses, an open yard (the small letter), the
        // square, the cisterns, a landmark.
        let sizes = models(true);
        for j in 0..MAP.len() as i32 {
            let row: String = (0..MAP[0].len() as i32)
                .map(|i| match (present(i, j), use_of(&sizes, i, j)) {
                    (false, _) => '.',
                    (_, Use::Row) => cell(i, j) as char,
                    (_, Use::Yard) => (cell(i, j) as char).to_ascii_lowercase(),
                    (_, Use::Square) => '+',
                    (_, Use::Tanks) => 'o',
                    (_, Use::Landmark) => '#',
                })
                .collect();
            println!("use {row}");
        }
        // Where the drains are, for aiming a view at one.
        for j in 0..MAP.len() as i32 {
            for i in 0..MAP[0].len() as i32 {
                if !present(i, j) {
                    continue;
                }
                for (k, (di, dj)) in [(0, 1), (1, 0), (0, -1), (-1, 0)].into_iter().enumerate() {
                    if present(i + di, j + dj) {
                        continue;
                    }
                    let h = hash(i * 4 + k as i32, j, 113);
                    let drains = match (use_of(&sizes, i, j), cell(i, j)) {
                        (_, b'Y' | b'P') => 34,
                        (Use::Row, _) => 14,
                        _ => 0,
                    };
                    if h % 100 < drains {
                        let side = if di != 0 { RAFT.1 * 0.5 } else { RAFT.0 * 0.5 };
                        let slide = (((h >> 8) % 1000) as f64 / 500.0 - 1.0) * (side - 1.5);
                        println!(
                            "drain {} ({i},{j}) side ({di},{dj}) slide {slide:.1}",
                            cell(i, j) as char
                        );
                    }
                }
            }
        }
    }

    /// `sizes.txt` of the generated models as the city's pictures were taken with (12-13):
    /// the tests walk the city this machine would build with every model at hand.
    const SIZES: &str = "
        bell_crane 10.987 9.989 6.703
        cargo_boat 2.294 2.297 7.993
        cypress 14.606 15.978 10.637
        dock_crane 11.066 11.992 4.41
        fisher_hut 5.338 5.542 5.992
        gilded_ledger 15.626 16.946 15.987
        glass_shed 11.192 5.089 6.083
        hall_of_seals 13.99 14.956 9.442
        house_crooked 6.925 8.498 6.227
        house_narrow 4.521 9.995 6.222
        lantern_post 1.177 3.499 0.541
        lodging_house 10.17 13.996 6.474
        mansion 11.325 15.432 11.984
        market_stall 2.973 2.695 1.622
        market_stall_blue 2.973 2.695 1.622
        market_stall_green 2.973 2.695 1.622
        market_stall_ochre 2.973 2.695 1.622
        pagoda 10.945 23.865 9.124
        prison 23.807 18.187 23.993
        rain_tank 6.201 7.994 5.807
        row_houses 10.994 11.091 6.999
        shop_house 8.044 9.995 7.452
        skiff 4.499 1.663 1.782
        tan_vat 4.596 4.134 4.327
        tannery_frame 4.998 3.994 2.552
        tavern 7.853 10.908 9.994
        tenement 6.696 12.99 6.071
        theatre_tent 13.994 9.362 13.303
        town_house 6.014 12.99 6.305
        villa 10.558 11.842 10.977
        warehouse 6.011 7.335 11.494
        winch_drum 5.993 4.856 3.547
        workshop 5.678 6.497 7.738
    ";

    fn real() -> Sizes {
        let mut map = HashMap::new();
        for line in SIZES.lines() {
            let mut words = line.split_whitespace();
            if let Some(name) = words.next() {
                let size: Vec<f64> = words.filter_map(|w| w.parse().ok()).collect();
                map.insert(name.to_string(), [size[0], size[1], size[2]]);
            }
        }
        Sizes(map)
    }

    /// The city's houses, masts and high road as `build` lays them out.
    pub(super) fn planned() -> (Sizes, Vec<House>, Vec<Mast>, High, Vec<Rope>) {
        let sizes = real();
        let mut world = World::new();
        world.insert_resource(TypeRegistry::default());
        let cells: Vec<(i32, i32)> = (0..MAP.len() as i32)
            .flat_map(|j| (0..MAP[0].len() as i32).map(move |i| (i, j)))
            .collect();
        let quays = Quays::of(&sizes, &crossings(&sizes));
        let (mut houses, mut masts, mut cranes) = (Vec::new(), Vec::new(), 0);
        stand(
            &mut world,
            &sizes,
            &cells,
            &quays,
            &mut houses,
            &mut masts,
            &mut cranes,
        );
        under_way(&mut world, &sizes, &cells, &quays);
        let high = high_plan(&sizes, &houses, &masts, &quays.twins);
        let over = high.over.clone();
        (sizes, houses, masts, high, over)
    }

    #[test]
    fn runs_are_told_one_after_another_each_from_its_view_on() {
        let runs = Run::parse("@524 41 12.3 -7.2 1 0.6 0; 1 2 3 0 0 -1 own; here 1 2 3 4 5 6");
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].before, Some(524));
        assert_eq!(runs[0].feet, DVec3::new(41.0, 12.3, -7.2));
        assert!(runs[0].along.y > 0.5 && !runs[0].own);
        assert_eq!(runs[1].before, None);
        assert!(runs[1].own);
        assert!(Run::parse("").is_empty());
    }

    /// What the townsfolk are told of the city holds together: a floor under every raft and
    /// every bridge, every house they are given with its door on a floor, and every stall's
    /// keeper too. Nobody starts a day in the sump.
    #[test]
    fn the_townsfolk_are_told_of_floors_under_every_door_bridge_and_stall() {
        let (sizes, houses, ..) = planned();
        let ways = crossings(&sizes);
        let plan = town_plan(&sizes, &houses, &ways, 100);
        let rafts = (0..MAP.len() as i32)
            .flat_map(|j| (0..MAP[0].len() as i32).map(move |i| (i, j)))
            .filter(|&(i, j)| present(i, j))
            .count();
        let dry: Vec<&Crossing> = ways.iter().filter(|c| c.way != Way::Ferry).collect();
        assert!(plan.walks.len() >= rafts + dry.len());
        // (Every house of the city and its landmarks: none is left out for a door over a seam.)
        assert!(plan.houses.len() > 330, "{} houses", plan.houses.len());
        for h in &plan.houses {
            assert!(on_walk(&plan, door(h)), "{}'s door is off the decks", h.id);
        }
        assert!(!plan.stalls.is_empty());
        for s in &plan.stalls {
            assert!(
                on_walk(&plan, s.at),
                "a keeper stands off the decks at {}",
                s.at
            );
        }
        for c in dry {
            let (a, b) = c.ends();
            assert!(on_walk(&plan, (a + b) * 0.5), "no floor under {c:?}");
        }
        // They are told of the benches, tubs and stoves at the doors, each where it stands.
        let told = |k: PieceKind| plan.pieces.iter().filter(|p| p.kind == k).count();
        assert!(told(PieceKind::Bench) > 60 && told(PieceKind::WashTub) > 15);
        assert!(told(PieceKind::CookStand) > 5 && told(PieceKind::NetRack) > 5);
        for p in &plan.pieces {
            assert!(
                on_walk(&plan, p.at),
                "a {:?} off the decks at {}",
                p.kind,
                p.at
            );
        }
        // With nobody at home the places of work are still there.
        let empty = town_plan(&sizes, &houses, &ways, 0);
        assert!(!empty.houses.is_empty());
        assert!(empty.houses.iter().all(|h| h.use_ != Kind::Home));
    }

    /// Reedwalk's works are where the city's picture has them: pits on the yards of its
    /// south quay, vats on the yards of its west half, and two glass sheds in Fossil Reach.
    #[test]
    fn the_works_stand_where_the_citys_picture_has_them() {
        let sizes = real();
        let mut found = (0, 0, 0);
        for j in 0..MAP.len() as i32 {
            for i in 0..MAP[0].len() as i32 {
                if !present(i, j) || use_of(&sizes, i, j) != Use::Yard {
                    continue;
                }
                match cell(i, j) {
                    b'Y' => match tannery(&sizes, i, j) {
                        Tannery::Pits => {
                            assert!(!present(i, j + 1), "pits at {i} {j} have no open quay");
                            found.0 += 1;
                        }
                        Tannery::Vats => found.1 += 1,
                        Tannery::Hides => {}
                    },
                    b'F' if glass(&sizes, i, j) => found.2 += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(found, (3, 4, 2), "yards of pits, of vats, of glass sheds");
    }

    /// The lanes are lived in: shops under their signs, benches, tubs and eel pots at doors,
    /// cooks at their stoves, flowers in pots, goods before the shops, nets and timber along
    /// the quays. Each stands on a deck, none
    /// in the swept streets of Argent Heights, and no two in one place.
    #[test]
    fn the_lanes_are_lived_in_and_nothing_is_left_in_anothers_place() {
        LEFT.with(|l| l.borrow_mut().clear());
        let (_, houses, ..) = planned();
        let left = LEFT.with(|l| l.borrow().clone());
        let count = |key: &str| left.iter().filter(|(k, _)| *k == key).count();
        let found = [
            "shop_sign",
            "stoop",
            "wash_tub",
            "eel_pots",
            "cook_stand",
            "net_rack",
            "timber_stack",
            "door_pots",
            "shop_goods",
        ]
        .map(count);
        println!(
            "signs, benches, tubs, eel pots, cook stands, net racks, timber stacks, flowers in \
             pots, shops with goods out: {found:?}"
        );
        for (n, least) in found.into_iter().zip([25, 50, 8, 8, 3, 6, 4, 30, 20]) {
            assert!(n >= least, "too few of a kind in {found:?}");
        }
        assert_eq!(
            found.iter().sum::<usize>(),
            left.len(),
            "a piece of no kind"
        );
        let sizes = Sizes::load();
        let quays = Quays::of(&sizes, &crossings(&sizes));
        for (k, (key, at)) in left.iter().enumerate() {
            // (A shop's sign hangs over the lane.)
            assert!(
                *key == "shop_sign" || !quays.stood_in(*at, 0.9),
                "{key} at {at:?} stands in a landing"
            );
            let (i, j) = raft_at(*at);
            assert!(present(i, j), "{key} at {at:?} is off the decks");
            assert_ne!(cell(i, j), b'A', "{key} at {at:?} is in Argent Heights");
            let c = centre(i, j);
            assert!(
                (at.x - c.x).abs() < RAFT.0 * 0.5 - 0.05
                    && (at.z - c.z).abs() < RAFT.1 * 0.5 - 0.05,
                "{key} at {at:?} stands on a seam"
            );
            for (other, to) in &left[k + 1..] {
                let apart = (at.x - to.x).hypot(at.z - to.z);
                assert!(
                    apart > 0.7,
                    "{key} and {other} stand in each other at {at:?}"
                );
            }
        }
        // Who comes out of a door walks straight on.
        for house in &houses {
            let doors = house.made.as_ref().map(|m| m.shop_front().1);
            for door in doors.into_iter().flatten() {
                let own = DVec3::new(door, 0.0, house.half.1 + 0.4);
                let step = house.at + DQuat::from_rotation_y(house.yaw) * own;
                for (key, at) in left.iter().filter(|(key, _)| *key != "shop_sign") {
                    let apart = (at.x - step.x).hypot(at.z - step.z);
                    assert!(
                        apart > 0.9,
                        "{key} at {at:?} before a door of {:?}",
                        house.at
                    );
                }
            }
        }
    }

    /// Most houses lead their rain down a chain or two, from the eave to a barrel, a bowl or
    /// the canal: none through a neighbour, a bench or a catwalk, none in a landing, and no
    /// two on one corner.
    #[test]
    fn the_roofs_give_up_their_rain_where_nothing_stands_in_its_way() {
        SET.with(|s| s.borrow_mut().clear());
        let (sizes, houses, ..) = planned();
        let quays = Quays::of(&sizes, &crossings(&sizes));
        let set = SET.with(|s| s.borrow().clone());
        let drains = drains(&houses, &quays, &set);
        let count = |f: &dyn Fn(&Drain) -> bool| drains.iter().filter(|d| f(d)).count();
        let barrels = count(&|d| matches!(d.catch, Catch::Barrel(_)));
        let bowls = count(&|d| d.catch == Catch::Bowl);
        let gutters = count(&|d| d.gutter.is_some());
        println!(
            "{} chains on {} houses: {barrels} into barrels, {bowls} into bowls, {} into the \
             water; {gutters} gutters",
            drains.len(),
            houses.len(),
            drains.len() - barrels - bowls
        );
        // (A house of parts has its gutters already.)
        assert!(drains.len() > 200 && barrels > 120 && gutters > 2);
        for (k, d) in drains.iter().enumerate() {
            let (hook, foot) = (d.hook(), d.foot());
            assert!(hook.y - foot.y > 0.9, "a chain of {:.1} m", hook.y - foot.y);
            assert!((d.out.length() - 1.0).abs() < 1e-6 && d.out.y.abs() < 1e-6);
            for (o, h) in houses.iter().enumerate() {
                assert!(
                    o == d.house || h.beside(foot) > 0.1,
                    "a chain at {foot:?} hangs in {} at {:?}",
                    h.name,
                    h.at
                );
            }
            if let Catch::Barrel(at) = d.catch {
                assert!(on_deck(at, 0.3), "a barrel at {at:?} stands over the water");
                assert!(
                    !quays.stood_in(at, 0.6),
                    "a barrel in the landing at {at:?}"
                );
                assert!(at.distance(d.eave.with_y(at.y)) < 0.25);
            }
            for other in &drains[k + 1..] {
                assert!(d.eave.distance(other.eave) > 2.0);
            }
        }
    }

    /// Evening on the water: nearly every boat under way and some of the moored ones carry
    /// a lantern, only as many of those have a light as the renderer's lamp tiles leave room
    /// for, and no boat lies on a deck.
    /// The market's tents stand close, but none in another: their cloths may lap a hand's
    /// width, and the four ways in stay open.
    #[test]
    fn the_market_tents_stand_clear_of_one_another() {
        let (mid, reach) = plaza();
        let all = stalls();
        assert!(all.len() > 34, "only {} stalls", all.len());
        let corners = |&(at, yaw, _): &(DVec3, f64, (i32, i32, u32))| {
            [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, z)| {
                at + DQuat::from_rotation_y(yaw) * DVec3::new(x * 1.65, 0.0, z * 1.52)
            })
        };
        let lap = |a: &[DVec3; 4], b: &[DVec3; 4]| {
            let mut least = f64::MAX;
            for poly in [a, b] {
                for i in 0..2 {
                    let n = (poly[i + 1] - poly[i]).normalize();
                    let span = |p: &[DVec3; 4]| {
                        p.iter().fold((f64::MAX, f64::MIN), |(lo, hi), c| {
                            (lo.min(c.dot(n)), hi.max(c.dot(n)))
                        })
                    };
                    let (a, b) = (span(a), span(b));
                    least = least.min(a.1.min(b.1) - a.0.max(b.0));
                }
            }
            least
        };
        for (i, a) in all.iter().enumerate() {
            let p = a.0 - mid;
            assert!(
                p.x.abs() < reach.x - 1.4 && p.z.abs() < reach.z - 1.4,
                "{p}"
            );
            let way_in = p.x.abs().min(p.z.abs());
            assert!(a.2.1 != 0 || way_in > 1.7, "a tent in a way in: {p}");
            for b in &all[..i] {
                let lap = lap(&corners(a), &corners(b));
                assert!(lap < 0.25, "{} and {} lap {lap:.2} m", a.0, b.0);
            }
        }
    }

    #[test]
    fn the_boats_carry_lanterns_and_only_a_few_of_them_lights() {
        AFLOAT.with(|a| a.borrow_mut().clear());
        let _ = planned();
        let afloat = AFLOAT.with(|a| a.borrow().clone());
        let lanterns = afloat.iter().filter(|b| b.1).count();
        let lights = afloat.iter().filter(|b| b.2).count();
        println!(
            "{} boats, {lanterns} lanterns, {lights} lights",
            afloat.len()
        );
        assert!(afloat.len() >= 100, "{} boats", afloat.len());
        assert!(
            lanterns * 3 >= afloat.len() && lanterns * 3 <= afloat.len() * 2,
            "{lanterns} lanterns on {} boats",
            afloat.len()
        );
        assert_eq!(lights, BOAT_LIGHTS);
        for (at, lantern, light) in &afloat {
            let (i, j) = raft_at(*at);
            assert!(!present(i, j), "a boat at {at:?} lies on a deck");
            assert!(*lantern || !*light, "a light without its lantern at {at:?}");
        }
    }

    /// Prints what is left at doors and on quays, ward by ward, with where each piece
    /// stands (for placing a camera): `cargo test -p editor --bins print_street_life --
    /// --ignored --nocapture`.
    #[test]
    #[ignore = "prints the street life; not a check"]
    fn print_street_life() {
        LEFT.with(|l| l.borrow_mut().clear());
        let _ = planned();
        for (key, at) in LEFT.with(|l| l.borrow().clone()) {
            let (i, j) = raft_at(at);
            println!(
                "{} {key} at {:.1} {:.1} on raft {i} {j} facing {}",
                cell(i, j) as char,
                at.x,
                at.z,
                facing(i, j)
            );
        }
    }

    /// Prints the huts that stand out over the water, each with the way to the water from its
    /// raft (for placing a camera): `cargo test -p editor --bins print_stage_huts --
    /// --ignored --nocapture`.
    #[test]
    #[ignore = "prints the huts; not a check"]
    fn print_stage_huts() {
        for h in planned().1 {
            if raft_at(h.at) != h.raft {
                let out = h.at - centre(h.raft.0, h.raft.1);
                let ward = cell(h.raft.0, h.raft.1) as char;
                println!(
                    "{ward} {} at {:.1} {:.1} out {:.1} {:.1}",
                    h.name, h.at.x, h.at.z, out.x, out.z
                );
            }
        }
    }

    #[test]
    fn every_island_is_reached_overhead_from_its_neighbours_and_left_the_same_way() {
        let (sizes, houses, masts, high, over) = planned();
        let island = islands();
        let home = |h: Hold| match h {
            Hold::Roof(k) => island[&houses[k].raft],
            Hold::Nest(k) => island[&masts[k].side.0],
        };
        // Who rides or walks from which island to which: down a zip line one way, along a
        // tightrope both.
        let mut have = HashSet::new();
        for r in high.ropes.iter().chain(&over) {
            let (a, b) = (home(r.ends.0), home(r.ends.1));
            have.insert((a, b));
            if !r.zip {
                have.insert((b, a));
            }
            assert!(r.from.y >= r.to.y, "{r:?} runs uphill");
        }
        let ways = crossings(&sizes);
        let mut joined = 0;
        for c in ways.iter().filter(|c| island[&c.from] != island[&c.to]) {
            let (a, b) = (island[&c.from], island[&c.to]);
            assert!(have.contains(&(a, b)), "no line from island {a} to {b}");
            assert!(have.contains(&(b, a)), "no line from island {b} to {a}");
            joined += 1;
        }
        assert!(joined >= 20, "{joined} crossings between islands");
        // The channels' twins: of a height, clear of the crossings' heads, open water and
        // nothing else between them, a rope a runner walks in half a minute.
        let quays = Quays::of(&sizes, &ways);
        assert!(quays.twins.len() >= 12, "{} rope walks", quays.twins.len());
        for t in &quays.twins {
            let (a, b) = t.feet();
            assert!((7.0..36.0).contains(&a.distance(b)), "{t:?}");
            assert!((a.y - b.y).abs() < 1e-9);
            let step = t.from.1;
            let mut at = (t.from.0.0 + step.0, t.from.0.1 + step.1);
            while at != t.to.0 {
                assert!(!present(at.0, at.1), "{t:?} runs over a deck");
                at = (at.0 + step.0, at.1 + step.1);
            }
            for c in ways.iter().filter(|c| c.way != Way::Planks) {
                let side = if c.east() { (1, 0) } else { (0, 1) };
                if (c.from, side) == t.from || (c.to, (-side.0, -side.1)) == t.to {
                    assert!((c.slide - t.slide).abs() >= 3.0, "{t:?} stands in {c:?}");
                }
            }
            let twins = masts
                .iter()
                .filter(|m| m.twin && (m.side == t.from || m.side == t.to))
                .count();
            assert_eq!(twins, 2, "{t:?}");
        }
        // Three lines to a nest and no more, and every mast has one at least.
        for (k, mast) in masts.iter().enumerate() {
            let lines = high
                .ropes
                .iter()
                .filter(|r| r.ends.0 == Hold::Nest(k) || r.ends.1 == Hold::Nest(k))
                .count();
            assert!(lines <= 3, "mast {k}: {lines} lines");
            assert!(lines >= 1 || !mast.twin, "twin mast {k} has no line");
        }
    }

    /// Which group of roofs each house is in, going by the ways between them: houses of one
    /// group reach each other over the roofs.
    fn joined(houses: usize, links: &[Link]) -> Vec<usize> {
        let mut group: Vec<usize> = (0..houses).collect();
        let mut changed = true;
        while changed {
            changed = false;
            for l in links {
                let low = group[l.houses.0].min(group[l.houses.1]);
                for k in [l.houses.0, l.houses.1] {
                    changed |= group[k] != low;
                    group[k] = low;
                }
            }
        }
        group
    }

    /// The road over the roofs leaves no roof out: from any house of a ward every other one
    /// of that ward is reached by steps, planks, ladders and ropes that are walked or
    /// climbed either way. Each way is one a builder would build: a plank no longer than
    /// planks come and no steeper than feet hold on it, a ladder no higher than a mast, and
    /// both its ends on the roofs they say they are on.
    #[test]
    fn every_roof_of_a_ward_is_reached_from_every_other_over_the_roofs() {
        let (_, houses, _, high, _) = planned();
        let roofs = &high.roofs;
        let island = islands();
        let groups_of = joined(houses.len(), &roofs.links);
        let mut wards: BTreeMap<usize, HashSet<usize>> = BTreeMap::new();
        for (k, h) in houses.iter().enumerate() {
            let home = island[&h.raft];
            wards.entry(home).or_default().insert(groups_of[k]);
        }
        for (ward, groups) in &wards {
            for &g in groups.iter().filter(|_| groups.len() > 1) {
                let of: Vec<_> = (0..houses.len()).filter(|&k| groups_of[k] == g).collect();
                for &k in of.iter().take(3) {
                    let h = &houses[k];
                    println!(
                        "{} of {} in this part: {} on {:?} at {:.1} {:.1}, {:.1} high",
                        k,
                        of.len(),
                        h.name,
                        h.raft,
                        h.at.x,
                        h.at.z,
                        h.h
                    );
                }
            }
            assert_eq!(groups.len(), 1, "island {ward}'s roofs are in {groups:?}");
        }
        let level = |a: DVec3, b: DVec3| (b.x - a.x).hypot(b.z - a.z);
        let on = |k: usize, p: DVec3| houses[k].roof(p).is_some_and(|y| (y - p.y).abs() < 0.05);
        for l in &roofs.links {
            let (run, up) = (level(l.from, l.to), l.to.y - l.from.y);
            assert!(up >= 0.0, "the lower end comes first: {l:?}");
            assert!(on(l.houses.0, l.from) && on(l.houses.1, l.to), "{l:?}");
            match l.span {
                Span::Step => assert!(l.gap <= 0.4 && up <= 1.0, "{l:?}"),
                Span::Plank => assert!(l.gap <= PLANK && up <= 0.45 * run + 0.6, "{l:?}"),
                Span::Ladder => assert!((0.6..=LADDER).contains(&up) && l.gap <= 4.5, "{l:?}"),
                Span::Rope => {
                    assert!(l.gap <= ROPE && up <= 0.15 * run + 1.5, "{l:?}");
                    // Its steps: a runner walks onto the rope where the floor falls away
                    // within a step of its end, and steps off onto a board.
                    let steps = rope_steps(&houses, l);
                    let rope = level(steps[0].1, steps[1].1);
                    assert!(rope >= 3.0, "{rope:.1} m of rope between its steps: {l:?}");
                    for (k, (inner, outer, leg)) in steps.into_iter().enumerate() {
                        let house = &houses[[l.houses.0, l.houses.1][k]];
                        let far = level(inner, outer);
                        let out = (outer - inner) / far;
                        assert!(
                            (STEP_OUT - 0.01..=STEP_FAR + 0.01).contains(&far),
                            "{far:.1}: {l:?}"
                        );
                        assert!(leg <= STEP_LEG, "a leg of {leg:.1} m: {l:?}");
                        assert!(
                            house
                                .roof(outer + out)
                                .is_none_or(|y| outer.y - y >= STEP_CLEAR),
                            "the roof is {:?} under the rope a step out, the step {far:.1} m: {l:?}",
                            house.roof(outer + out).map(|y| outer.y - y)
                        );
                    }
                }
            }
        }
        // More than a bare tree of them: there is a choice of ways.
        assert!(
            roofs.links.len() > houses.len(),
            "{} ways",
            roofs.links.len()
        );
        // From most catwalks a ladder goes up to the roofs, to the eave of a house the
        // catwalk ends at.
        assert!(
            roofs.ups.len() * 2 >= high.walks.len(),
            "{} ladders",
            roofs.ups.len()
        );
        for up in &roofs.ups {
            let top = up.foot - up.out * 0.3 + DVec3::Y * up.tall;
            assert!(on(up.house, top), "{up:?}");
        }
        // A roofer's ladder lies on its roof from end to end, and goes up it.
        for c in &roofs.climbs {
            let mid = (c.from + c.to) * 0.5;
            let under = houses[c.house].roof(mid);
            assert!(under.is_some_and(|y| (y - mid.y).abs() <= 0.35), "{c:?}");
            assert!(c.to.y - c.from.y >= 1.0, "{c:?}");
        }
    }

    /// Every line of the city hangs clear from end to end: through no house, no nest and no
    /// landmark, over the roofs with room for a rider's feet, and past every other line. A
    /// zip line is made fast to a nest or to a gate on a roof's eave, and no two lines leave
    /// a nest within thirty degrees of each other.
    /// Who comes to the end of a catwalk climbs up there, by a ladder or by the eave: no
    /// plank, rope step or gate lies over it, and the ladder's rails stand in nobody's way.
    #[test]
    fn one_climbs_out_at_the_end_of_every_catwalk() {
        let (_, houses, _, high, _) = planned();
        for w in &high.walks {
            for l in &high.roofs.links {
                assert!(!l.covers(w), "{l:?} lies over {w:?}");
            }
            for g in high.ropes.iter().chain(&high.over).flat_map(|r| r.gates) {
                let Some(g) = g else { continue };
                for (k, end) in [(w.houses.0, w.from), (w.houses.1, w.to)] {
                    let off = (g.inner.lerp(g.outer, 0.5) - end).with_y(0.0).length();
                    assert!(g.house != k || off >= 1.4, "{g:?} stands over {w:?}");
                }
            }
        }
        assert!(
            high.roofs.ups.len() >= 12,
            "{} ladders",
            high.roofs.ups.len()
        );
        for u in &high.roofs.ups {
            for l in &high.roofs.links {
                assert!(u.spares(&houses, l), "{u:?} stands in the way of {l:?}");
            }
        }
    }

    #[test]
    fn every_line_hangs_clear_and_is_made_fast_to_something_built_for_it() {
        let (sizes, houses, masts, high, _) = planned();
        let mut hung: Vec<(Line, (Hold, Hold))> = high
            .ropes
            .iter()
            .chain(&high.over)
            .map(|r| (r.line(), r.ends))
            .collect();
        for l in high.roofs.links.iter().filter(|l| l.span == Span::Rope) {
            let ends = (Hold::Roof(l.houses.0), Hold::Roof(l.houses.1));
            hung.push((l.line(&houses), ends));
        }
        assert!(hung.len() >= 65, "{} lines", hung.len());
        for (k, (line, ends)) in hung.iter().enumerate() {
            let struck = line.strikes(&sizes, &houses, &masts, *ends);
            assert!(struck.is_none(), "{ends:?} {line:?}: {struck:?}");
            for (other, _) in &hung[..k] {
                assert!(line.passes(other), "{line:?} runs into {other:?}");
            }
        }
        for r in high.ropes.iter().chain(&high.over) {
            for (hold, gate, at) in [(r.ends.0, r.gates[0], r.from), (r.ends.1, r.gates[1], r.to)] {
                match hold {
                    Hold::Nest(k) => {
                        assert!(gate.is_none() && at == masts[k].top(), "{r:?}");
                    }
                    Hold::Roof(k) => {
                        let g = gate.expect("a gate on every roof a line comes to");
                        assert!(g.house == k && g.tie().distance(at) < 1e-6, "{r:?}");
                        // Its board: on the roof behind, over the eave before, level.
                        let house = &houses[k];
                        let behind = house.roof(g.inner + g.out() * 0.2);
                        assert!(
                            behind.is_some_and(|y| (0.0..=0.45).contains(&(g.inner.y - y))),
                            "{g:?} over {behind:?}"
                        );
                        assert!(house.roof(g.outer + g.out() * 0.4).is_none(), "{g:?}");
                        assert!(g.leg <= 2.2, "{g:?}");
                        // The line leaves it and comes to it over the board's outer end.
                        let away = if hold == r.ends.0 {
                            r.to - r.from
                        } else {
                            r.from - r.to
                        };
                        let dir = away.with_y(0.0).normalize();
                        assert!(dir.dot(g.out()) > 0.999, "{r:?}");
                    }
                }
            }
        }
        for k in 0..masts.len() {
            let ways: Vec<DVec3> = high
                .ropes
                .iter()
                .filter_map(|r| {
                    let d = (r.to - r.from).with_y(0.0).normalize();
                    if r.ends.0 == Hold::Nest(k) {
                        Some(d)
                    } else {
                        (r.ends.1 == Hold::Nest(k)).then_some(-d)
                    }
                })
                .collect();
            for (n, a) in ways.iter().enumerate() {
                for b in &ways[..n] {
                    let angle = a.dot(*b).clamp(-1.0, 1.0).acos().to_degrees();
                    assert!(
                        angle >= 29.9,
                        "two lines {angle:.0} degrees apart at mast {k}"
                    );
                }
            }
        }
        // No scaffold's lifts over a catwalk's planks.
        for w in &high.walks {
            let through = houses.iter().position(|h| scaffolded(h, w));
            assert!(through.is_none(), "{w:?} runs through a scaffold");
        }
    }

    /// No mooring post stands where a crossing comes ashore, on the raft it lands on.
    #[test]
    fn no_mooring_post_stands_in_a_landing() {
        let ways = crossings(&real());
        let raft = |i, j| {
            KitPiece::new("raft", L)
                .sized([RAFT.0 as f32, DECK as f32, RAFT.1 as f32])
                .flags(1 | landing_posts(&ways, i, j))
        };
        let mut left_out = 0;
        for c in &ways {
            let (a, b) = c.ends();
            for (at, (i, j)) in [(a, c.from), (b, c.to)] {
                let posts = rafts::raft_posts(&raft(i, j));
                left_out += 12 - posts.len();
                for (_, _, foot, _) in posts {
                    let foot = centre(i, j) + foot.as_dvec3();
                    let (x, z) = ((foot.x - at.x).abs(), (foot.z - at.z).abs());
                    let (before, beside) = if c.east() { (x, z) } else { (z, x) };
                    assert!(
                        before > 1.0 || beside >= c.width() * 0.5 + 0.4,
                        "a post {beside:.2} m beside the middle of {c:?}"
                    );
                }
            }
        }
        assert!(left_out > 10, "{left_out} posts left out");
    }

    /// `cargo test -p editor print_high_road -- --ignored --nocapture`: who gets where.
    #[test]
    #[ignore]
    fn print_high_road() {
        let (sizes, houses, masts, high, over) = planned();
        let island = islands();
        let count = island.values().max().map_or(0, |n| n + 1);
        println!(
            "{} houses, {} masts, {} catwalks, {} mast lines, {} island lines, {count} islands",
            houses.len(),
            masts.len(),
            high.walks.len(),
            high.ropes.len(),
            over.len()
        );
        let home = |h: Hold| match h {
            Hold::Roof(k) => island.get(&houses[k].raft).copied(),
            Hold::Nest(k) => island.get(&masts[k].side.0).copied(),
        };
        let letter = |k: usize| {
            island
                .iter()
                .find(|(_, v)| **v == k)
                .map_or('?', |(r, _)| cell(r.0, r.1) as char)
        };
        for r in high.ropes.iter().chain(&over) {
            let (a, b) = (home(r.ends.0), home(r.ends.1));
            println!(
                "{} {:?} {} to {:?} {}, {:.1} m, drop {:.1}",
                if r.zip { "zip" } else { "rope" },
                r.ends.0,
                a.map_or('?', letter),
                r.ends.1,
                b.map_or('?', letter),
                (r.to.x - r.from.x).hypot(r.to.z - r.from.z),
                r.from.y - r.to.y
            );
        }
        // The plan, for drawing it: decks, houses, catwalks, lines and crossings.
        for (&(i, j), k) in &island {
            let c = centre(i, j);
            println!("plan raft {:.2} {:.2} {} {k}", c.x, c.z, cell(i, j) as char);
        }
        for h in &houses {
            println!(
                "plan house {:.2} {:.2} {:.2} {:.2} {:.3} {:.3} {:.1}",
                h.at.x, h.at.z, h.half.0, h.half.1, h.along.x, h.along.z, h.h
            );
        }
        for &(name, r, turns, scale) in LANDMARKS {
            let [w, _, d] = sizes.get(name).unwrap_or([8.0; 3]);
            let mid = (centre(r.0, r.1) + centre(r.2, r.3)) * 0.5;
            let (w, d) = if turns.is_multiple_of(2) {
                (w, d)
            } else {
                (d, w)
            };
            println!(
                "plan mark {:.2} {:.2} {:.2} {:.2} {name}",
                mid.x,
                mid.z,
                w * scale as f64 * 0.5,
                d * scale as f64 * 0.5
            );
        }
        for w in &high.walks {
            println!(
                "plan walk {:.2} {:.2} {:.2} {:.2}",
                w.from.x, w.from.z, w.to.x, w.to.z
            );
        }
        for (r, what) in high
            .ropes
            .iter()
            .map(|r| (r, "mast"))
            .chain(over.iter().map(|r| (r, "roof")))
        {
            println!(
                "plan {} {:.2} {:.2} {:.2} {:.2} {what}",
                if r.zip { "zip" } else { "rope" },
                r.from.x,
                r.from.z,
                r.to.x,
                r.to.z
            );
        }
        for r in high.ropes.iter().chain(&over) {
            println!(
                "line {} {:?} {:?} {:.1} {:.1} {:.1} to {:.1} {:.1} {:.1}",
                if r.zip { "zip" } else { "rope" },
                r.ends.0,
                r.ends.1,
                r.from.x,
                r.from.y,
                r.from.z,
                r.to.x,
                r.to.y,
                r.to.z
            );
            for g in r.gates.iter().flatten() {
                println!(
                    "plan gate {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {}",
                    g.inner.x,
                    g.inner.z,
                    g.outer.x,
                    g.outer.z,
                    g.outer.y,
                    g.leg,
                    houses[g.house].name
                );
            }
        }
        for m in &masts {
            println!("plan mast {:.2} {:.2} {}", m.at.x, m.at.z, m.twin as u8);
        }
        // The roof road: each way, and which group of joined roofs each house is in.
        let roofs = &high.roofs;
        let count = |span: Span| roofs.links.iter().filter(|l| l.span == span).count();
        println!(
            "roof road: {} steps, {} planks, {} ladders, {} ropes, {} climbs",
            count(Span::Step),
            count(Span::Plank),
            count(Span::Ladder),
            count(Span::Rope),
            roofs.climbs.len()
        );
        let groups = joined(houses.len(), &roofs.links);
        for (k, h) in houses.iter().enumerate() {
            println!("plan roof {:.2} {:.2} {}", h.at.x, h.at.z, groups[k]);
        }
        for l in &roofs.links {
            println!(
                "plan span {:.2} {:.2} {:.2} {:.2} {:?} {:.1} {:.1} {:.1}",
                l.from.x, l.from.z, l.to.x, l.to.z, l.span, l.gap, l.from.y, l.to.y
            );
            if l.span == Span::Rope {
                for (inner, outer, leg) in rope_steps(&houses, l) {
                    println!(
                        "plan step {:.2} {:.2} {:.2} {:.2} {:.1} {:.1}",
                        inner.x, inner.z, outer.x, outer.z, outer.y, leg
                    );
                }
            }
        }
        for c in &roofs.climbs {
            println!(
                "plan climb {:.2} {:.2} {:.2} {:.2} {:.1} {:.1}",
                c.from.x, c.from.z, c.to.x, c.to.z, c.from.y, c.to.y
            );
        }
        for up in &roofs.ups {
            println!(
                "plan up {:.2} {:.2} {:.1} {:.1}",
                up.foot.x, up.foot.z, up.foot.y, up.tall
            );
        }
        let ways = crossings(&sizes);
        for c in ways.iter().filter(|c| c.way != Way::Planks) {
            let (a, b) = c.ends();
            println!(
                "plan cross {:.2} {:.2} {:.2} {:.2} {:?}",
                a.x, a.z, b.x, b.z, c.way
            );
        }
        let mut by_pair: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
        for c in ways.iter().filter(|c| island[&c.from] != island[&c.to]) {
            let (a, b) = (island[&c.from], island[&c.to]);
            by_pair
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(format!(
                    "{:?} ({},{}) to ({},{})",
                    c.way, c.from.0, c.from.1, c.to.0, c.to.1
                ));
        }
        let quays = Quays::of(&sizes, &ways);
        for (pair, list) in &by_pair {
            let twin = quays.twins.iter().find(|t| {
                let (a, b) = (island[&t.from.0], island[&t.to.0]);
                (a.min(b), a.max(b)) == *pair
            });
            println!(
                "islands {} {} {}{}: {list:?}, twin {twin:?}",
                pair.0,
                pair.1,
                letter(pair.0),
                letter(pair.1)
            );
        }
        for (k, m) in masts.iter().enumerate() {
            println!(
                "mast {k} {} at {:.1} {:.1}, {:.1} tall{}",
                home(Hold::Nest(k)).map_or('?', letter),
                m.at.x,
                m.at.z,
                m.tall,
                if m.twin { ", twin" } else { "" }
            );
        }
    }

    #[test]
    fn the_wards_get_the_crossings_their_water_asks_for() {
        let ways = crossings(&models(true));
        let count = |way: Way| ways.iter().filter(|c| c.way == way).count();
        assert!(count(Way::PileBridge) >= 4, "Knot Square's four main ways");
        assert!(count(Way::RopeBridge) >= 6);
        assert!(count(Way::PileWalk) >= 2);
        assert!(
            count(Way::Ferry) >= 2,
            "the Raftworks' and the prison's ferries"
        );
        // A lamp to a pile bridge, and the renderer lights 256 a view.
        assert!(count(Way::PileBridge) <= 10);
        // Narrow water is bridged, wide water walked on piles, ferried or staged.
        for c in &ways {
            let rafts = (c.to.0 - c.from.0) + (c.to.1 - c.from.1) - 1;
            match c.way {
                Way::RopeBridge | Way::Planks => assert_eq!(rafts, 1, "{c:?}"),
                Way::PileWalk | Way::Ferry | Way::Staged => assert_eq!(rafts, 2, "{c:?}"),
                Way::PileBridge => {}
            }
        }
    }
}
