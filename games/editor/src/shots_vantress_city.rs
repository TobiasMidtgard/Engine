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

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::path::PathBuf;

use engine::prelude::*;
use engine_kit::pieces::layers;
use engine_kit::{KitPiece, Style};

use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, kit, lake, part, viewport_only};
use crate::shots_vantress::{hash, rope_line};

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
    ("winch_drum", (3, 18, 3, 18), 0, 1.0),
    ("bell_crane", (24, 9, 24, 10), 1, 1.0),
    // The Fossil Exchange is the biggest hall of its ward.
    ("warehouse", (21, 9, 22, 10), 0, 1.3),
];

/// Width, height and depth in metres of every generated model this machine has.
struct Sizes(HashMap<String, [f64; 3]>);

impl Sizes {
    fn load() -> Self {
        let dir = std::path::Path::new(PARTS);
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
        Self(map)
    }

    fn get(&self, name: &str) -> Option<[f64; 3]> {
        self.0.get(name).copied()
    }
}

fn cell(i: i32, j: i32) -> u8 {
    if i < 0 || j < 0 {
        return b'.';
    }
    MAP.get(j as usize)
        .and_then(|row| row.as_bytes().get(i as usize))
        .copied()
        .unwrap_or(b'.')
}

fn within(r: Rafts, i: i32, j: i32) -> bool {
    (r.0..=r.2).contains(&i) && (r.1..=r.3).contains(&j)
}

fn landmark(i: i32, j: i32) -> Option<usize> {
    LANDMARKS.iter().position(|l| within(l.1, i, j))
}

/// The rafts the picture names, and the bridge routes' rafts: always there.
fn named(i: i32, j: i32) -> bool {
    i == MID.0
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
    DVec3::new(
        (i - MID.0) as f64 * PITCH.0,
        DECK,
        (j - MID.1) as f64 * PITCH.1,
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
    match cell(i, j) {
        // Reedwalk dries its hides on its east side, downwind of its houses.
        b'Y' if i >= 22 => 74,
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
    if garden(i, j) || hash(i, j, 31) % 100 < yards_of(i, j) {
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
    let (i0, j0, i1, j1) = SQUARE;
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

/// A house that stands in the city: the middle of its foot, half its greatest width and
/// its height.
struct House {
    at: DVec3,
    r: f64,
    h: f64,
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

/// A row raft: one to three different houses side by side along the back of the deck, built
/// a little bigger or smaller so that they fill it, each nearer or further back and not quite
/// square to the rest, with alleys between where there is room, goods before the doors and a
/// lantern post on the lane.
fn row(world: &mut World, sizes: &Sizes, i: i32, j: i32, houses: &mut Vec<House>) {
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
    let mut picked: Vec<(&str, [f64; 3], bool)> = Vec::new();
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
            return;
        };
        total = narrowest.1[0];
        picked.push(narrowest);
    }
    let fill = ((room - 0.9 * unit(i, j, 35)) / total).clamp(0.8, 1.12);
    let mut placed: Vec<(&str, f64, [f64; 3], bool)> = picked
        .iter()
        .enumerate()
        .map(|(k, &(name, [w, h, d], side_on))| {
            let s = (fill * (0.97 + 0.06 * unit(i * 7 + k as i32, j, 34))).min(deep / d);
            (name, s, [w * s, h * s, d * s], side_on)
        })
        .collect();
    let width: f64 = placed.iter().map(|p| p.2[0]).sum();
    if width > room {
        for p in &mut placed {
            p.1 *= room / width;
            p.2 = p.2.map(|a| a * room / width);
        }
    }
    // What is left of the deck's width is shared out: some before the first house, the
    // rest as alleys between them.
    let slack = (room - placed.iter().map(|p| p.2[0]).sum::<f64>()).max(0.0);
    let lead = slack * unit(i, j, 45) * if placed.len() > 1 { 0.4 } else { 1.0 };
    let alley = if placed.len() > 1 {
        (slack - lead) / (placed.len() - 1) as f64
    } else {
        0.0
    };
    let mut x = -room * 0.5 + lead;
    let mut lane = -depth;
    for (k, &(name, s, [w, h, d], side_on)) in placed.iter().enumerate() {
        let k = k as i32;
        let back = 0.1 + 0.5 * unit(i * 5 + k, j, 36);
        // A shed side-on shows its door to one end of the lane or the other.
        let quarter = match (side_on, hash(i * 5 + k, j, 46) % 2) {
            (false, _) => 0.0,
            (true, 0) => FRAC_PI_2,
            (true, _) => -FRAC_PI_2,
        };
        let yaw = turns as f64 * FRAC_PI_2 + quarter + (unit(i * 5 + k, j, 37) - 0.5) * 0.07;
        let at = local(c, turns, v(x + w * 0.5, 0.0, -depth * 0.5 + back + d * 0.5));
        part(world, name, at, yaw, s as f32);
        houses.push(House {
            at,
            r: w.max(d) * 0.5,
            h,
        });
        let front = -depth * 0.5 + back + d;
        lane = f64::max(lane, front);
        for g in 0..hash(i * 5 + k, j, 38) % 4 {
            let g = g as i32;
            let gx = x + w * (0.12 + 0.76 * unit(i * 5 + k, j * 3 + g, 39));
            let gz = (front + 0.5 + 1.1 * unit(i * 5 + k, j * 3 + g, 40)).min(depth * 0.5 - 0.6);
            good(
                world,
                letter,
                local(c, turns, v(gx, 0.0, gz)),
                hash(i * 5 + k, j * 3 + g, 43),
            );
        }
        x += w + alley;
    }
    if unit(i, j, 41) < 0.56 && lane < depth * 0.5 - 1.2 {
        let at = v(
            (unit(i, j, 42) - 0.5) * (len - 2.4),
            0.0,
            depth * 0.5 - 0.75,
        );
        post(world, sizes, local(c, turns, at), unit(i, j, 44) * TAU);
    }
}

/// An open raft: hides on frames in Reedwalk, a crane or a boat on the slip in the
/// Raftworks and round the prison, a garden in Argent Heights, a few stalls elsewhere.
fn yard(world: &mut World, sizes: &Sizes, i: i32, j: i32, cranes: &mut u32) {
    let v = DVec3::new;
    let letter = cell(i, j);
    // A yard is laid out along the deck's long side.
    let turns = facing(i, j) & 2;
    let c = centre(i, j);
    let u = |salt: u32| unit(i, j, salt);
    let quarter = turns as f64 * FRAC_PI_2;
    match letter {
        b'Y' => {
            // Hides drying on frames in rows, baskets beside them and a vat on one in three.
            for k in 0..2 {
                for m in 0..2 {
                    if k == 1 && m == 1 && u(50) < 0.34 {
                        part(
                            world,
                            "rain_tank",
                            local(c, turns, v(3.0, 0.0, 1.6)),
                            u(51) * TAU,
                            0.42,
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
            post(
                world,
                sizes,
                local(c, turns, v(0.0, 0.0, -0.4)),
                u(63) * TAU,
            );
        }
        b'W' | b'P' => {
            let edge = [(0, 1, 0u8), (1, 0, 1), (0, -1, 2), (-1, 0, 3)]
                .into_iter()
                .find(|&(di, dj, _)| !present(i + di, j + dj));
            match edge {
                Some((_, _, side)) if *cranes < 4 && sizes.get("dock_crane").is_some() => {
                    // A crane at the water's edge, its jib over the water.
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
                    // A boat hauled out on the deck, and the winch that hauled it.
                    if sizes.get("skiff").is_some() {
                        part(
                            world,
                            "skiff",
                            local(c, turns, v(-0.4, 0.12, 0.6)),
                            quarter + 0.3 + u(50) * 0.5,
                            1.0,
                        );
                    }
                    part(
                        world,
                        "chain_winch",
                        local(c, turns, v(3.8, 0.0, -2.4)),
                        u(51) * TAU,
                        1.0,
                    );
                }
            }
            for g in 0..3 + hash(i, j, 64) % 4 {
                let at = v(-5.2 + 2.6 * u(65 + g), 0.0, -4.0 + 8.0 * u(70 + g));
                good(world, letter, local(c, turns, at), hash(i, j, 75 + g));
            }
            post(world, sizes, local(c, turns, v(4.9, 0.0, 3.4)), u(63) * TAU);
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
            // A few stalls with their goods, and a lamp.
            for k in 0..3 {
                let at = v(-3.8 + 3.8 * k as f64 + (u(52 + k) - 0.5) * 0.5, 0.0, -2.0);
                let yaw = quarter + (u(55 + k) - 0.5) * 0.24;
                part(
                    world,
                    stall(sizes, hash(i, j, 70 + k)),
                    local(c, turns, at),
                    yaw,
                    (0.95 + 0.1 * u(58 + k)) as f32,
                );
                let before = at + v((u(61 + k) - 0.5) * 1.6, 0.0, 1.8);
                good(world, b'K', local(c, turns, before), hash(i, j, 64 + k));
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

/// Knot Square: the statue on its plinth in the middle of the plaza, and the market round it
/// in three rings of stalls with walks between, open on the four ways in.
fn square(world: &mut World, sizes: &Sizes) {
    let v = DVec3::new;
    let a = centre(SQUARE.0, SQUARE.1);
    let b = centre(SQUARE.2, SQUARE.3);
    let mid = (a + b) * 0.5;
    // Half the plaza, less the room the stalls need at its edge.
    let reach = v((b.x - a.x + RAFT.0) * 0.5, 0.0, (b.z - a.z + RAFT.1) * 0.5);
    let plinth = KitPiece::new("plinth", Style::Stone).sized([2.6, 2.4, 2.6]);
    let top = plinth.size().y as f64;
    kit(world, plinth, mid, 0.0);
    part(world, "statue", mid + v(0.0, top, 0.0), 0.0, 2.0);
    let rings = [
        (reach.x - 4.4, reach.z - 4.0, 18),
        ((reach.x - 4.4) * 0.73, (reach.z - 4.0) * 0.7, 13),
        ((reach.x - 4.4) * 0.45, (reach.z - 4.0) * 0.4, 8),
    ];
    for (ring, (rx, rz, n)) in rings.into_iter().enumerate() {
        for k in 0..n {
            let t = (k as f64 + 0.5) / n as f64 * TAU;
            // The ways in from the four sides stay open.
            let off = (t / FRAC_PI_2).round() * FRAC_PI_2 - t;
            if ring == 0 && off.abs() < 0.2 {
                continue;
            }
            let h = hash(k, ring as i32, 80);
            let jitter = |s: u32| ((h >> s) % 100) as f64 / 100.0 - 0.5;
            let p = v(
                t.sin() * rx + jitter(0) * 0.7,
                0.0,
                t.cos() * rz + jitter(7) * 0.7,
            );
            // The outer ring looks in, the middle ring out at it across the walk between,
            // and the inner ring in at the statue.
            let toward = if ring == 1 { p } else { -p };
            let yaw = toward.x.atan2(toward.z) + jitter(14) * 0.3;
            let s = 0.95 + 0.12 * (jitter(21) + 0.5);
            let cloth = stall(sizes, hash(k, ring as i32, 81));
            part(world, cloth, mid + p, yaw, s as f32);
            let side = DQuat::from_rotation_y(yaw) * v(2.1, 0.0, 0.3 + jitter(3));
            good(world, b'K', mid + p + side, h);
            if h & 1 == 0 {
                good(world, b'K', mid + p - side, h >> 3);
            }
        }
    }
    // Lamps at the plaza's corners and on the walk between the rings.
    for (k, (x, z)) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let corner = v(x * (reach.x - 1.4), 0.0, z * (reach.z - 1.4));
        post(world, sizes, mid + corner, k as f64 * 1.7);
        let walk = v(x * reach.x * 0.5, 0.0, z * reach.z * 0.47);
        post(world, sizes, mid + walk, k as f64 * 2.3 + 0.8);
    }
}

/// A boat on the water at `at`, its length along `along`.
fn boat(world: &mut World, sizes: &Sizes, name: &str, at: DVec3, along: DVec3) {
    if sizes.get(name).is_none() {
        return;
    }
    // The skiff's model lies along x, the cargo boat's along z.
    let (yaw, draught) = match name {
        "skiff" => ((-along.z).atan2(along.x), 0.22),
        _ => (along.x.atan2(along.z), 0.4),
    };
    part(world, name, DVec3::new(at.x, -draught, at.z), yaw, 1.0);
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
    kit(world, walk, DVec3::new(mid.x, DECK - 0.07, mid.z), yaw);
}

fn build(world: &mut World) {
    let v = DVec3::new;
    let sizes = Sizes::load();
    let cells: Vec<(i32, i32)> = (0..MAP.len() as i32)
        .flat_map(|j| (0..MAP[0].len() as i32).map(move |i| (i, j)))
        .collect();
    // The decks. A raft has its mooring posts only at corners that look on water.
    for &(i, j) in cells.iter().filter(|&&(i, j)| present(i, j)) {
        let mut flags = 1;
        for (k, (sx, sz)) in [(-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().enumerate() {
            if present(i + sx, j) && present(i, j + sz) && present(i + sx, j + sz) {
                flags |= 2 << k;
            }
        }
        let raft = KitPiece::new("raft", L)
            .sized([RAFT.0 as f32, DECK as f32, RAFT.1 as f32])
            .seed(hash(i, j, 22) % 100)
            .flags(flags);
        let lift = (unit(i, j, 23) - 0.5) * 0.05;
        let yaw = (unit(i, j, 24) - 0.5) * 0.012;
        kit(world, raft, centre(i, j) + v(0.0, lift, 0.0), yaw);
    }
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
    let mut houses = Vec::new();
    let mut cranes = 0;
    for &(i, j) in cells.iter().filter(|&&(i, j)| present(i, j)) {
        let c = centre(i, j);
        match use_of(&sizes, i, j) {
            Use::Row => row(world, &sizes, i, j, &mut houses),
            Use::Yard => yard(world, &sizes, i, j, &mut cranes),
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
        for (k, (di, dj)) in [(0, 1), (1, 0), (0, -1), (-1, 0)].into_iter().enumerate() {
            if present(i + di, j + dj) {
                continue;
            }
            let h = hash(i * 4 + k as i32, j, 70);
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
            let clear = !present(i + 2 * di, j + 2 * dj);
            if roll < 12 && clear {
                let len = 6.5 + ((h >> 16) % 30) as f64 / 10.0;
                let pier = c + out * (half + len * 0.5) + along * slide;
                let yaw = if di != 0 { 0.0 } else { FRAC_PI_2 };
                boardwalk(world, pier, len, 2.2, yaw, h);
                let hand = if h & 1 == 0 { 1.0 } else { -1.0 };
                let at = pier + out * (len * 0.2) + along * hand * (1.3 + beam(&sizes, name) * 0.5);
                boat(world, &sizes, name, at, out);
            } else if roll < 52 {
                let at = c + out * (half + 0.3 + beam(&sizes, name) * 0.5) + along * slide;
                let lie = along + out * (((h >> 12) % 100) as f64 / 100.0 - 0.5) * 0.12;
                boat(world, &sizes, name, at, lie);
            } else if roll < 63 {
                let at = c + out * (half - 0.55) + along * slide;
                post(world, &sizes, at, (h % 628) as f64 / 100.0);
            }
        }
    }
    // Plank walks over the channels: on the four bridge routes, and one channel raft's
    // width in three elsewhere. A boat is under way on one stretch of open channel in seven.
    for &(i, j) in cells.iter().filter(|&&(i, j)| !present(i, j)) {
        let h = hash(i, j, 90);
        let east_west = present(i - 1, j) && present(i + 1, j);
        let north_south = present(i, j - 1) && present(i, j + 1);
        let c = centre(i, j);
        let slide = ((h >> 8) % 1000) as f64 / 500.0 - 1.0;
        if east_west && (j == MID.1 || h % 100 < 34) {
            let span = 2.0 * PITCH.0 - RAFT.0 + 0.5;
            let at = c + v(0.0, 0.0, slide * (RAFT.1 * 0.5 - 1.8));
            boardwalk(world, at, span, 2.6, 0.0, h);
        } else if north_south && (i == MID.0 || h % 100 < 34) {
            let span = 2.0 * PITCH.1 - RAFT.1 + 0.5;
            let at = c + v(slide * (RAFT.0 * 0.5 - 1.8), 0.0, 0.0);
            boardwalk(world, at, span, 2.6, FRAC_PI_2, h);
        } else if (h >> 4).is_multiple_of(7) && cell(i, j) == b'.' {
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
                let at = c + v(
                    ((h >> 20) % 100) as f64 / 25.0 - 2.0,
                    0.0,
                    ((h >> 26) % 32) as f64 / 8.0 - 2.0,
                );
                boat(
                    world,
                    &sizes,
                    name,
                    at,
                    v(heading.cos(), 0.0, heading.sin()),
                );
            }
        }
    }
    // Lantern strings and washing from house to house across the lanes and alleys.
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
    // Swamp cypresses in clumps on the shallows round the city, clear of every deck.
    let half = v(
        MAP[0].len() as f64 * PITCH.0 * 0.5,
        0.0,
        MAP.len() as f64 * PITCH.1 * 0.5,
    );
    let middle = (centre(0, 0) + centre(MAP[0].len() as i32 - 1, MAP.len() as i32 - 1)) * 0.5;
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
            if decks {
                continue;
            }
            let s = 0.42 + 0.46 * unit(k, m, 99);
            part(
                world,
                "cypress",
                v(at.x, -0.5 * s, at.z),
                unit(k, m, 100) * TAU,
                s as f32,
            );
        }
    }
    let lamps = world.query::<&PointLight>().iter(world).count();
    engine::core::log::info!(
        "vantress: {} houses, {lamps} lamps, {} models",
        houses.len(),
        sizes.0.len()
    );
}

/// Vantress after its picture: the whole city from the south, then Knot Square, a channel
/// from a boat, a lane in the Lantern Ward, the wards' landmarks, the square from a gallery
/// and the city in its swamp, by day (380 to 389) and at dusk (390 to 399).
/// `VANTRESS_ONLY` ("380,390") picks shots, `VANTRESS_WAIT` the frames before each,
/// `VANTRESS_DAY` the day's hour in hundredths (1400), `VANTRESS_DUSK` the evening's (1860;
/// several with commas are each taken),
/// and `VANTRESS_DAY_EV` and `VANTRESS_EV` how far from the meter the views from the air are
/// taken by day and in the evening, in tenths of a stop (-5, -7).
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
    // From the air the meter reads mostly water, darker than the roofs, and would wash the
    // city out: both are taken a little under it.
    let by_day = stops("VANTRESS_DAY_EV", -5);
    let at_dusk = stops("VANTRESS_EV", -7);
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
            // Swamp water as the picture has it: slate blue-grey, clouded with fine pale silt
            // that gives the evening sky back, and nothing to be seen a hand's depth down.
            let mut bodies = world.query::<&mut engine_water::WaterBody>();
            for mut body in bodies.iter_mut(world) {
                body.optics = engine_water::WaterOptics {
                    absorption: [0.5, 0.42, 0.36],
                    scattering: 3.0,
                    scatter_color: [0.42, 0.5, 0.6],
                    backscatter: 0.04,
                    roughness: 0.04,
                    foam: 0.7,
                    caustics: 0.15,
                    refraction: 0.3,
                };
            }
            // Clear evening air: the far wards stay readable from across the city, with no
            // ground fog off the weather either.
            world.resource_mut::<FogSettings>().density = 0.000_04;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
            }
            build(world);
        })),
        Step::Wait(3),
    ];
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
    let views: [(f32, DVec3, DVec3, u32, &str); 10] = [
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
    ];
    let several = dusks.len() > 1;
    let mut passes = vec![(0u32, day, by_day)];
    passes.extend(dusks.iter().map(|&hour| (1u32, hour, at_dusk)));
    for (pass, hour, compensation) in passes {
        steps.push(Step::Do(Box::new(move |world, _| hold_hour(world, hour))));
        for (k, &(fov_y_deg, from, to, frames, name)) in views.iter().enumerate() {
            let number = 380 + pass * 10 + k as u32;
            if !only.is_empty() && !only.split(',').any(|n| n.parse() == Ok(number)) {
                continue;
            }
            // From the decks the meter reads the houses; from the air it reads the water.
            let compensation = if from.y > 10.0 { compensation } else { 0.0 };
            steps.push(Step::Do(Box::new(move |world, editor| {
                if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
                    c.projection = Projection::Perspective {
                        fov_y_deg,
                        near: 0.3,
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
            let label = match (pass, several) {
                (0, _) => String::new(),
                (_, false) => "_at_dusk".into(),
                (_, true) => format!("_at_{:.0}", hour * 100.0),
            };
            steps.push(Step::Shot(Box::leak(
                format!("{number}_{name}{label}").into_boxed_str(),
            )));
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
