//! "Dress it": one click puts round a house what people leave about one.
//!
//! [`dressing`] plans it, pure: for each side of the ground floor what suits it (a doorstep
//! bench under a window, a wash tub, firewood or eel pots along a blank wall, a sign by a
//! shop's door), kept out of the ways in, off what already stands there and off whatever is
//! not flat ground. [`dress`] asks the scene for the ground and the eaves, hangs rain chains
//! and gutters from them, and puts it all under the house in one undo step. Pressed again,
//! it takes its own things away and lays the house out another way; what somebody put there
//! by hand stays.
//!
//! A house is a building of the kit, whose walls are pieces ([`sides`]), or a generated
//! model of one, whose walls are felt for with rays ([`felt`]). [`brush`] is the tool in the
//! scene view: click a house, or Shift+click for every house about it.

use std::collections::{HashMap, HashSet};

use engine::core::math::{DQuat, DVec3, Quat, Vec3};
use engine::core::prelude::*;
use engine::prelude::{Assets, Handle, MeshRenderer};
use engine::render::{Mesh, ResolvedMesh};
use engine::world::{BuildingUse, Room};
use engine_kit::pieces::{rain, street};
use engine_kit::{KitPiece, Style};

use crate::editor::{self, Editor};
use crate::kit::{self, CELL};
use crate::scene_ops::EditorOnly;
use crate::town::{self, Placed};
use crate::undo::Command;
use crate::view::ViewInfo;

/// From the middle of a kit wall to clear of its footing, and from a model's felt wall.
const WALL: f64 = 0.3;
const FELT: f64 = 0.05;
/// Half a doorway's width that stays open, and how far out from it.
const DOORWAY: (f64, f64) = (0.8, 2.2);
/// The same before a shop front: people stand along its whole counter.
const COUNTER: (f64, f64) = (1.7, 1.5);
/// How uneven the ground under a thing may be, meters.
const FLAT: f64 = 0.14;
/// The least a model is across and high to be a house, meters.
const HOUSE: (f64, f64) = (2.6, 2.4);
/// How far about the house clicked Shift+click dresses the others, meters.
const STREET: f64 = 30.0;

/// How much a click leaves about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Much {
    Little,
    #[default]
    LivedIn,
    Lot,
}

impl Much {
    pub const ALL: [Much; 3] = [Much::Little, Much::LivedIn, Much::Lot];

    pub fn label(self) -> &'static str {
        match self {
            Much::Little => "A little",
            Much::LivedIn => "Lived in",
            Much::Lot => "A lot",
        }
    }

    /// Sides in a hundred that get something, and most things a side gets.
    fn share(self) -> (u32, usize) {
        match self {
            Much::Little => (45, 1),
            Much::LivedIn => (80, 2),
            Much::Lot => (100, 3),
        }
    }
}

/// What "Dress it" put round each building this session, and which arrangement it was.
#[derive(Debug, Default)]
pub struct Dressed {
    /// The tool is on: a click in the scene view dresses the house under the cursor.
    pub brush: bool,
    pub much: Much,
    by: HashMap<Entity, (Vec<Entity>, u32)>,
}

/// A stretch of wall round the ground floor: the wall piece it is, its middle on the ground
/// and the turn that faces out, in the house's frame; half its length, and how far out from
/// it things stand clear of its face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    pub key: &'static str,
    pub at: DVec3,
    pub yaw: f64,
    pub half: f64,
    pub face: f64,
}

impl Side {
    fn out(&self) -> DVec3 {
        DVec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }

    /// A point `along` it (to the right, seen from inside) and `out` from the wall's middle.
    fn point(&self, along: f64, out: f64) -> DVec3 {
        let o = self.out();
        self.at + DVec3::new(o.z, 0.0, -o.x) * along + o * out
    }

    /// The box, in x and z, from `along - half` to `along + half` and `from` to `to` out.
    fn patch(&self, along: f64, half: f64, from: f64, to: f64) -> Patch {
        let (a, b) = (self.point(along - half, from), self.point(along + half, to));
        Patch {
            low: a.min(b),
            high: a.max(b),
        }
    }
}

/// A box on the ground, along the building's own axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Patch {
    pub low: DVec3,
    pub high: DVec3,
}

impl Patch {
    pub fn round(at: DVec3, r: f64) -> Patch {
        let r = DVec3::new(r, 0.0, r);
        Patch {
            low: at - r,
            high: at + r,
        }
    }

    pub fn meets(&self, o: &Patch) -> bool {
        self.low.x < o.high.x
            && o.low.x < self.high.x
            && self.low.z < o.high.z
            && o.low.z < self.high.z
    }
}

/// What is dressed: its ground floor's sides, what is in the way, and what it is.
#[derive(Debug, Clone)]
pub struct Lot {
    pub sides: Vec<Side>,
    /// The ground floor's own cells, and what stands about already.
    pub taken: Vec<Patch>,
    pub style: Style,
    pub use_: BuildingUse,
    pub much: Much,
    pub seed: u32,
    /// Its eaves are straight enough for a gutter.
    pub gutters: bool,
}

/// A thing put by a wall: its piece and own size, how it stands (its middle out from the
/// wall's face, its half size along the wall and out from it), and whether it is low enough
/// to stand under a window.
#[derive(Debug, Clone)]
struct Thing {
    piece: KitPiece,
    half: (f64, f64),
    low: bool,
}

fn hash(a: u32, b: u32, c: u32) -> u32 {
    let mut h = a
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(b.wrapping_mul(0x85eb_ca77))
        .wrapping_add(c.wrapping_mul(0xc2b2_ae3d));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// A thing of `key` for a house of `style`, rolled with `h`.
fn thing(key: &str, style: Style, h: u32) -> Thing {
    // (A layout and one of the 25 colours: `KitPiece::seed`.)
    let seed = h % 5 + 25 * ((h >> 8) % 4);
    let piece = KitPiece::new(key, style).seed(seed);
    let (piece, half, low) = match key {
        "stoop" => (piece, (0.95, 0.32), true),
        "wash_tub" => (piece, (0.95, 0.6), true),
        "barrel" => (piece, (0.34, 0.34), true),
        "crate" => (piece, (0.4, 0.4), true),
        "umbrella" => (piece.flags(rain::UMBRELLA_SHUT), (0.2, 0.2), true),
        "timber_stack" if h & 0x1000 != 0 => (piece.flags(street::SAWHORSE), (1.7, 0.95), true),
        "timber_stack" => (piece, (1.7, 0.5), true),
        "bench" => (piece, (0.85, 0.25), true),
        "eel_pots" => (piece, (0.95, 0.55), false),
        "net_rack" => (piece, (1.7, 0.55), false),
        "woodpile" => (piece, (1.05, 0.45), false),
        "hay" => (piece, (0.85, 0.55), true),
        "cart" => (piece, (1.45, 0.8), false),
        "shop_sign" => (piece.flags(street::SIGN_LANTERN), (0.15, 0.6), false),
        _ => (piece, (0.35, 0.35), false),
    };
    Thing { piece, half, low }
}

/// What stands along the walls of a building of this use and style, likeliest first.
fn goods(use_: &BuildingUse, style: Style) -> Vec<&'static str> {
    use BuildingUse as U;
    let vantress = style == Style::Lacquer;
    let mut out = match use_ {
        U::Workshop => vec![
            "timber_stack",
            "crate",
            "cart",
            "barrel",
            "timber_stack",
            "wash_tub",
        ],
        U::Shop | U::Store => vec!["crate", "barrel", "cart", "crate", "stoop"],
        U::Tavern => vec!["barrel", "bench", "barrel", "crate", "woodpile", "stoop"],
        U::Farm => vec!["hay", "cart", "woodpile", "barrel", "stoop", "hay"],
        U::Barracks => vec!["barrel", "crate", "bench", "woodpile"],
        U::Shrine => vec!["stoop"],
        _ => vec!["stoop", "wash_tub", "woodpile", "barrel", "crate", "stoop"],
    };
    if vantress && !matches!(use_, U::Shrine | U::Barracks) {
        out.push("eel_pots");
        out.push("net_rack");
    }
    out
}

/// Where everything goes, in the building's frame. `ground` tells how high the ground (or
/// the deck) lies at a point, `None` over water or where something else stands.
pub fn dressing(
    lot: &Lot,
    ground: &mut dyn FnMut(DVec3) -> Option<f64>,
) -> Vec<(KitPiece, Transform)> {
    let mut out: Vec<(KitPiece, Transform)> = Vec::new();
    // The ways in stay open.
    let mut taken = lot.taken.clone();
    for s in &lot.sides {
        match s.key {
            "door" | "arch" => taken.push(s.patch(0.0, DOORWAY.0, 0.0, DOORWAY.1)),
            "shop" => taken.push(s.patch(0.0, COUNTER.0, 0.0, COUNTER.1)),
            _ => {}
        }
    }
    let mut put = |out: &mut Vec<(KitPiece, Transform)>,
                   s: &Side,
                   t: &Thing,
                   along: f64,
                   back: f64,
                   turn: f64|
     -> bool {
        let patch = s.patch(along, t.half.0, back, back + 2.0 * t.half.1);
        if taken.iter().any(|o| o.meets(&patch)) {
            return false;
        }
        let at = s.point(along, back + t.half.1);
        let Some(y) = ground(at) else { return false };
        let flat = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .into_iter()
            .all(|(a, b)| {
                let p = s.point(along + a * t.half.0, back + t.half.1 * (1.0 + b));
                ground(p).is_some_and(|g| (g - y).abs() < FLAT)
            });
        if !flat || !(-1.8..0.6).contains(&y) {
            return false;
        }
        taken.push(patch);
        let rotation = Quat::from_rotation_y((s.yaw + turn) as f32);
        out.push((
            t.piece.clone(),
            Transform::from_translation(at.with_y(y)).with_rotation(rotation),
        ));
        true
    };
    let trade = matches!(
        lot.use_,
        BuildingUse::Shop | BuildingUse::Tavern | BuildingUse::Workshop
    );
    // By the doors first: the sign of a trade, the umbrellas in their jar, a barrel.
    let mut signed = false;
    for (k, s) in lot.sides.iter().enumerate() {
        let h = hash(lot.seed, k as u32, 1);
        let side = if h & 1 == 0 { 1.0 } else { -1.0 };
        match s.key {
            "door" | "shop" => {
                if trade && !signed {
                    let sign = thing("shop_sign", lot.style, h >> 4);
                    let along = if s.key == "shop" { 1.95 } else { 1.3 };
                    signed = put(&mut out, s, &sign, side * along, s.face, 0.0)
                        || put(&mut out, s, &sign, -side * along, s.face, 0.0);
                }
                if s.key == "door" && h >> 8 & 3 != 0 {
                    let jar = thing("umbrella", lot.style, h >> 10);
                    let _ = put(&mut out, s, &jar, -side * 1.05, s.face, 0.0)
                        || put(&mut out, s, &jar, side * 1.05, s.face, 0.0);
                }
            }
            _ => {}
        }
    }
    // Then the walls between them, each with what suits it.
    let goods = goods(&lot.use_, lot.style);
    let (share, most) = lot.much.share();
    let mut last: [&str; 2] = [""; 2];
    for (k, s) in lot.sides.iter().enumerate() {
        let k = k as u32;
        if hash(lot.seed, k, 2) % 100 >= share || matches!(s.key, "half" | "balcony") {
            continue;
        }
        let window = s.key == "window";
        let mut here = 0;
        for tries in 0..14 {
            if here == most {
                break;
            }
            let h = hash(lot.seed, k, 10 + tries);
            // The likelier things come first in the list.
            let n = goods.len() as f32;
            let r = (h & 0xffff) as f32 / 65536.0;
            let key = goods[((r * r * 0.7 + r * 0.3) * n) as usize % goods.len()];
            // A house does not have the same thing on two walls running.
            if last.contains(&key) && !matches!(key, "barrel" | "crate") {
                continue;
            }
            // Later things are the small ones that fill the gaps.
            if here > 0 && !matches!(key, "barrel" | "crate" | "stoop") {
                continue;
            }
            let t = thing(key, lot.style, h >> 7);
            if window && !t.low {
                continue;
            }
            let room = s.half - t.half.0;
            if room < 0.0 {
                continue;
            }
            let along = ((h >> 16 & 0xff) as f64 / 127.5 - 1.0) * room;
            // Nothing stands quite straight.
            let askew = match key {
                "stoop" | "woodpile" | "shop_sign" => 0.0,
                "barrel" | "crate" => ((h >> 20) % 100) as f64 / 100.0 * 1.2 - 0.6,
                _ => ((h >> 20) % 100) as f64 / 100.0 * 0.16 - 0.08,
            };
            let gap = 0.02 + ((h >> 24) % 10) as f64 * 0.008;
            if put(&mut out, s, &t, along, s.face + gap, askew) {
                here += 1;
                last = [last[1], key];
                // Barrels and crates come in twos.
                if matches!(key, "barrel" | "crate") && lot.much != Much::Little {
                    let next = thing(
                        if h >> 28 & 1 == 0 { "barrel" } else { "crate" },
                        lot.style,
                        h >> 11,
                    );
                    let step = t.half.0 + next.half.0 + 0.03;
                    let _ = put(&mut out, s, &next, along + step, s.face + gap, askew * 0.4)
                        || put(&mut out, s, &next, along - step, s.face + gap, askew * 0.4);
                }
            }
        }
    }
    out
}

/// The sides of a building's ground floor, going round it, with the wall piece on each.
pub fn sides(placed: &[Placed]) -> Vec<Side> {
    let floors = town::floors(placed);
    let Some(cells) = floors.get(&0) else {
        return Vec::new();
    };
    town::perimeter(cells)
        .into_iter()
        .filter_map(|(at, yaw)| {
            let wall = placed.iter().find(|p| {
                p.level() == 0
                    && matches!(p.piece.snap, kit::Snap::Edge)
                    && (p.local.translation.with_y(0.0) - at).length() < 0.05
                    && matches!(
                        p.piece.key,
                        "wall" | "door" | "window" | "shop" | "balcony" | "arch" | "half"
                    )
            })?;
            Some(Side {
                key: wall.piece.key,
                at,
                yaw,
                half: CELL * 0.5,
                face: WALL,
            })
        })
        .collect()
}

/// What of a building stands in the way on the ground: its floors, and the free pieces put
/// about it by hand.
fn in_the_way(placed: &[Placed]) -> Vec<Patch> {
    let floors = town::floors(placed);
    let mut out: Vec<Patch> = floors
        .get(&0)
        .into_iter()
        .flatten()
        .map(|&(x, z)| {
            let low = DVec3::new(x as f64 * CELL, 0.0, z as f64 * CELL);
            Patch {
                low,
                high: low + DVec3::new(CELL, 0.0, CELL),
            }
        })
        .collect();
    for p in placed {
        if p.level() == 0 && !matches!(p.piece.snap, kit::Snap::Edge | kit::Snap::Cell) {
            let s = p.piece.size;
            let r = 0.5 * (s[0].max(0.3).hypot(s[2].max(0.3))) as f64;
            out.push(Patch::round(p.local.translation, r.min(2.0)));
        } else if p.piece.key == "porch" {
            out.push(Patch::round(p.local.translation, 1.9));
        }
    }
    out
}

/// The walls of a model felt from outside, in its frame: along each side of its box, what a
/// hand would meet at knee, waist and head height. Stretches of 1.2 m and more in one plane
/// are walls; the middle of its front (+z, as the models are made) is where its door is.
/// `feel` tells how far a ray from a point goes along a direction before it meets the model.
pub fn felt(
    low: DVec3,
    high: DVec3,
    feel: &mut dyn FnMut(DVec3, DVec3) -> Option<f64>,
) -> Vec<Side> {
    use std::f64::consts::{FRAC_PI_2, PI};
    const STEP: f64 = 0.4;
    let mid = (low + high) * 0.5;
    let half = (high - low) * 0.5;
    let mut out = Vec::new();
    for (yaw, reach, wide) in [
        (0.0, half.z, half.x),
        (FRAC_PI_2, half.x, half.z),
        (PI, half.z, half.x),
        (-FRAC_PI_2, half.x, half.z),
    ] {
        let side = Side {
            key: "window",
            at: mid.with_y(0.0),
            yaw,
            half: wide,
            face: FELT,
        };
        let n = (2.0 * wide / STEP).floor().max(1.0) as i32;
        let mut depth = |along: f64| {
            [0.35, 0.9, 1.6]
                .into_iter()
                .filter_map(|y| {
                    let from = side.point(along, reach + 0.6).with_y(y);
                    feel(from, -side.out()).map(|d| reach + 0.6 - d)
                })
                // (Through an open door or past a corner: nothing there.)
                .filter(|d| *d > reach * 0.3)
                .reduce(f64::max)
        };
        let faces: Vec<(f64, Option<f64>)> = (0..=n)
            .map(|k| {
                let along = (k as f64 - n as f64 * 0.5) * STEP;
                (along, depth(along))
            })
            .collect();
        let mut run: Vec<(f64, f64)> = Vec::new();
        for (along, face) in faces.into_iter().chain([(0.0, None)]) {
            if let Some(face) = face
                && run.first().is_none_or(|(_, f)| (f - face).abs() < 0.18)
            {
                run.push((along, face));
                continue;
            }
            if let (Some(a), Some(b)) = (run.first(), run.last())
                && b.0 - a.0 >= 1.2
            {
                let face = run.iter().map(|r| r.1).fold(f64::MIN, f64::max);
                out.push(Side {
                    at: side.point((a.0 + b.0) * 0.5, face),
                    half: (b.0 - a.0) * 0.5,
                    ..side
                });
            }
            run = face.map(|f| (along, f)).into_iter().collect();
        }
        if yaw == 0.0
            && let Some(face) = depth(0.0)
        {
            out.push(Side {
                key: "door",
                at: side.point(0.0, face),
                half: wide.min(2.0),
                ..side
            });
        }
    }
    out
}

/// What a model of a house is, by its name.
fn use_of(name: &str) -> BuildingUse {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["workshop", "smith", "forge", "mill"]) {
        BuildingUse::Workshop
    } else if has(&["shop", "lodging", "store"]) {
        BuildingUse::Shop
    } else if has(&["warehouse", "shed", "granary"]) {
        BuildingUse::Store
    } else if has(&["inn", "tavern", "alehouse"]) {
        BuildingUse::Tavern
    } else if has(&["farm", "barn"]) {
        BuildingUse::Farm
    } else if has(&["temple", "shrine", "chapel", "pagoda"]) {
        BuildingUse::Shrine
    } else {
        BuildingUse::Home
    }
}

/// `root` and everything under it.
fn family(world: &World, root: Entity) -> HashSet<Entity> {
    let mut out = HashSet::new();
    let mut open = vec![root];
    while let Some(e) = open.pop() {
        if out.insert(e) {
            open.extend(world.get::<Children>(e).into_iter().flat_map(|c| c.iter()));
        }
    }
    out
}

/// The box round a model's own meshes in its frame (its place and turn, meters), the kit
/// pieces put under it left out.
fn model_box(world: &World, root: Entity) -> Option<(DVec3, DVec3)> {
    let f = town::frame(world, root);
    let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for e in family(world, root) {
        if world.get::<engine_kit::KitPart>(e).is_some() {
            continue;
        }
        for c in crate::snap::box_corners(world, e) {
            let c = town::to_local(f, c);
            low = low.min(c);
            high = high.max(c);
        }
    }
    (low.x < high.x).then_some((low, high))
}

/// The house `e` is part of: a building of the kit, or a model as big as a house.
pub fn house_of(world: &World, e: Entity) -> Option<Entity> {
    let mut up = Some(e);
    while let Some(x) = up {
        if world.get::<Room>(x).is_some() && world.get::<Children>(x).is_some() {
            return Some(x);
        }
        up = world.get::<ChildOf>(x).map(|c| c.parent());
    }
    let model = town::model_of(world, e)?;
    let (low, high) = model_box(world, model)?;
    let size = high - low;
    (size.x.min(size.z) >= HOUSE.0 && size.y >= HOUSE.1).then_some(model)
}

/// How far from a house's middle its walls and what stands before them can be, meters.
const ABOUT: f64 = 30.0;

/// A drawn mesh and its box in the world.
pub struct Drawn {
    pub e: Entity,
    global: GlobalTransform,
    mesh: Handle<Mesh>,
    pub low: DVec3,
    pub high: DVec3,
}

/// Every drawn mesh of the scene with its box, but for what the editor draws for itself, for
/// feeling about with many rays: [`crate::picking`] measures all of them anew for each ray,
/// and a walled town took minutes. (Many pieces share a mesh: each is measured once.)
pub fn drawn(world: &mut World) -> Vec<Drawn> {
    let mut q = world.query_filtered::<(Entity, &GlobalTransform, &ResolvedMesh, &MeshRenderer), Without<EditorOnly>>();
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return Vec::new();
    };
    let mut boxes = HashMap::new();
    q.iter(world)
        .filter(|(_, _, _, r)| r.visible)
        .filter_map(|(e, global, resolved, _)| {
            let mesh = meshes.get(resolved.mesh)?;
            let b = *boxes.entry(resolved.mesh).or_insert_with(|| mesh.aabb());
            let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            for k in 0..8 {
                let pick = |bit: u32, lo: f32, hi: f32| if k & bit == 0 { lo } else { hi };
                let corner = Vec3::new(
                    pick(1, b.min.x, b.max.x),
                    pick(2, b.min.y, b.max.y),
                    pick(4, b.min.z, b.max.z),
                );
                let p = global.transform_point(corner.as_dvec3());
                (low, high) = (low.min(p), high.max(p));
            }
            Some(Drawn {
                e,
                global: *global,
                mesh: resolved.mesh,
                low,
                high,
            })
        })
        .collect()
}

/// The scene as a dresser feels it: a house at a time, with hundreds of rays each.
struct Feel {
    all: Vec<Drawn>,
    /// The ones about the house being dressed.
    near: Vec<usize>,
}

impl Feel {
    fn new(world: &mut World) -> Self {
        Self {
            all: drawn(world),
            near: Vec::new(),
        }
    }

    /// Attends to what (still) stands within `r` meters of `p`, on the level.
    fn about(&mut self, world: &World, p: DVec3, r: f64) {
        self.near = (0..self.all.len())
            .filter(|&k| {
                let m = &self.all[k];
                let gap = (m.low - p).max(p - m.high).max(DVec3::ZERO);
                gap.x.hypot(gap.z) < r && world.get::<ResolvedMesh>(m.e).is_some()
            })
            .collect();
    }

    /// How far a ray goes before it meets one of the meshes `keep` names.
    fn ray(
        &self,
        world: &World,
        from: DVec3,
        dir: Vec3,
        keep: &dyn Fn(Entity) -> bool,
    ) -> Option<f64> {
        let meshes = world.get_resource::<Assets<Mesh>>()?;
        self.near
            .iter()
            .map(|&k| &self.all[k])
            .filter(|m| crate::picking::ray_box(from, dir.as_dvec3(), m.low, m.high).is_some())
            .filter(|m| keep(m.e))
            .filter_map(|m| crate::picking::ray_mesh(&m.global, meshes.get(m.mesh)?, from, dir))
            .min_by(f64::total_cmp)
    }

    /// The surface, mesh or ground, straight under `over`, no further down than `most`.
    fn under(&self, world: &World, over: DVec3, most: f64) -> Option<DVec3> {
        let mesh = self.ray(world, over, Vec3::NEG_Y, &|_| true);
        let ground = world
            .get_resource::<engine::world::Ground>()
            .and_then(|g| crate::landscape::ground_hit(g, over, Vec3::NEG_Y, most))
            .map(|p| (p - over).length());
        let d = match (mesh, ground) {
            (Some(a), Some(b)) => a.min(b),
            (a, b) => a.or(b)?,
        };
        (d <= most).then(|| over - DVec3::Y * d)
    }
}

/// What there is to dress about house `b`, with the `seed` of an arrangement: `None` if it
/// has no walls on the ground.
fn lot(world: &mut World, sense: &Feel, b: Entity, much: Much, roll: u32) -> Option<Lot> {
    if world.get::<Room>(b).is_some() {
        let placed = town::pieces(world, Some(b));
        let sides = sides(&placed);
        return (!sides.is_empty()).then(|| Lot {
            style: town::wall_style(world, &placed, 0),
            use_: world
                .get::<engine::world::Building>(b)
                .map_or(BuildingUse::Home, |x| x.use_.clone()),
            much,
            seed: hash(town::building_seed(world, Some(b)), roll, 7),
            taken: in_the_way(&placed),
            sides,
            gutters: true,
        });
    }
    let (low, high) = model_box(world, b)?;
    let f = town::frame(world, b);
    let own = family(world, b);
    let mut feel = |from: DVec3, dir: DVec3| {
        let from = town::to_world(f, Transform::from_translation(from)).translation;
        let dir = (f.1 * dir).as_vec3();
        sense.ray(world, from, dir, &|e| own.contains(&e))
    };
    let sides = felt(low, high, &mut feel);
    let path = world.get::<crate::models::Model>(b)?.path.clone();
    let (place, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let at = f.0;
    // Its things stand off its walls, where they were felt; its own middle is taken.
    let core = |s: &Side| s.at - s.out() * 0.3;
    let inner = sides.iter().map(core).fold(
        Patch {
            low: DVec3::INFINITY,
            high: DVec3::NEG_INFINITY,
        },
        |p, c| Patch {
            low: p.low.min(c),
            high: p.high.max(c),
        },
    );
    (!sides.is_empty()).then(|| Lot {
        style: if place.contains("vantress") {
            Style::Lacquer
        } else {
            Style::Timber
        },
        use_: use_of(name),
        much,
        seed: hash(
            (at.x * 10.0).round() as i64 as u32,
            (at.z * 10.0).round() as i64 as u32,
            roll,
        ),
        taken: vec![inner],
        sides,
        gutters: false,
    })
}

/// [`dress`] for a bigger step to take in: what was done, and how many of the houses have no
/// walls on the ground. Nothing goes where `clear` says no.
pub fn dress_with(
    world: &mut World,
    editor: &mut Editor,
    houses: &[Entity],
    clear: &dyn Fn(DVec3) -> bool,
) -> (Vec<Command>, usize) {
    let mut commands = Vec::new();
    // What has just been put down is not in the scene's meshes yet.
    let mut stood: Vec<(DVec3, f64)> = Vec::new();
    let mut bare = 0;
    let mut sense = Feel::new(world);
    for &b in houses {
        let (before, roll) = editor.build.dressed.by.remove(&b).unwrap_or_default();
        for e in before {
            // (Undone since, or taken out by hand: gone.)
            if world.get::<ChildOf>(e).is_some_and(|c| c.parent() == b) {
                commands.push(town::despawn_piece(world, e));
            }
        }
        let f = town::frame(world, b);
        sense.about(world, f.0, ABOUT);
        let Some(mut lot) = lot(world, &sense, b, editor.build.dressed.much, roll) else {
            bare += 1;
            continue;
        };
        let mut wanted = eaves(world, &sense, f, &lot, b);
        for (piece, at) in &wanted {
            if piece.piece == "rain_barrel" {
                lot.taken.push(Patch::round(at.translation, 0.42));
            }
        }
        let mut ground = |p: DVec3| {
            let over = town::to_world(f, Transform::from_translation(p + DVec3::Y * 2.0));
            let over = over.translation;
            if !clear(over) {
                return None;
            }
            if stood
                .iter()
                .any(|(q, r)| q.distance_squared(over.with_y(q.y)) < r * r)
            {
                return None;
            }
            let hit = sense.under(world, over, 4.0)?;
            Some(town::to_local(f, hit).y)
        };
        wanted.extend(dressing(&lot, &mut ground));
        // (Under a model that was made bigger or smaller, its things keep their own size.)
        let scale = world.get::<Transform>(b).map_or(Vec3::ONE, |t| t.scale);
        let mut put = Vec::new();
        for (piece, at) in &wanted {
            stood.push((town::to_world(f, *at).translation, 0.6));
            let local = Transform {
                translation: at.translation / scale.as_dvec3(),
                rotation: at.rotation,
                scale: 1.0 / scale,
            };
            let (e, cmd) = town::spawn_kit(world, piece, local, Some(b));
            commands.push(cmd);
            put.push(e);
        }
        editor.build.dressed.by.insert(b, (put, roll + 1));
    }
    (commands, bare)
}

/// Dresses `houses`: takes away what it put about each before, plans another arrangement
/// and puts it down, all one undo step. Returns how many things stand there now.
pub fn dress(world: &mut World, editor: &mut Editor, houses: &[Entity]) -> usize {
    let (commands, bare) = dress_with(world, editor, houses, &|_| true);
    let n: usize = houses
        .iter()
        .filter_map(|b| editor.build.dressed.by.get(b))
        .map(|(put, _)| put.len())
        .sum();
    let t = editor::now(world);
    let name = match houses {
        [b] => crate::scene_ops::label(world, *b),
        _ => format!("{} houses", houses.len()),
    };
    if commands.is_empty() {
        editor.info(
            t,
            if bare == houses.len() {
                format!("{name}: no walls on the ground to dress")
            } else {
                format!("No room about {name}: everything round it is taken")
            },
        );
        return 0;
    }
    editor
        .history
        .record(world, Command::Group(format!("Dress {name}"), commands), t);
    editor.info(
        t,
        format!(
            "Dressed {name}: {n} thing{} round it. Again for another arrangement, Ctrl+click \
             takes one out",
            if n == 1 { "" } else { "s" }
        ),
    );
    n
}

/// Every house within [`STREET`] of `b`, itself first.
pub fn street(world: &mut World, b: Entity) -> Vec<Entity> {
    let mid = town::frame(world, b).0;
    let near = |world: &World, e: Entity| town::frame(world, e).0.distance(mid) < STREET;
    let mut out = vec![b];
    for (e, _) in town::buildings(world) {
        if e != b && near(world, e) {
            out.push(e);
        }
    }
    let mut q = world
        .query_filtered::<Entity, (With<crate::models::Model>, With<crate::scene_ops::InScene>)>();
    let models: Vec<Entity> = q.iter(world).collect();
    for e in models {
        if e != b && near(world, e) && house_of(world, e) == Some(e) {
            out.push(e);
        }
    }
    out
}

/// The palette's row: the brush, and how much it leaves about.
pub fn row(ui: &mut egui::Ui, dressed: &mut Dressed) {
    ui.horizontal(|ui| {
        ui.toggle_value(&mut dressed.brush, "🎍 Dress houses")
            .on_hover_text(
                "Click a house, built or ready-made: benches, barrels, firewood, a wash tub, \
                 a shop's sign and rain chains go along its walls, and the ways in stay open. \
                 Click it again for another arrangement; Shift+click dresses the whole street; \
                 Ctrl+click takes one thing out. Esc puts the tool away",
            );
        for much in Much::ALL {
            let on = dressed.much == much;
            if ui
                .add_enabled(dressed.brush, egui::Button::selectable(on, much.label()))
                .clicked()
            {
                dressed.much = much;
            }
        }
    });
}

/// The tool in the scene view: the house under the cursor outlined, a click dresses it,
/// Shift+click every house about it. `true` while it has the clicks.
pub fn brush(
    ui: &egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    view: &ViewInfo,
    response: &egui::Response,
) -> bool {
    let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
    // (Ctrl+click takes a thing out, as with every tool.)
    if !editor.build.dressed.brush || ctrl {
        return false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        editor.build.dressed.brush = false;
        return true;
    }
    let Some(pos) = response.hover_pos() else {
        return true;
    };
    let (origin, dir) = view.ray(pos);
    let Some(b) =
        crate::picking::pick_mesh(world, origin, dir).and_then(|(e, _)| house_of(world, e))
    else {
        return true;
    };
    let f = town::frame(world, b);
    let mut corners = Vec::new();
    for e in family(world, b) {
        corners.extend(crate::snap::box_corners(world, e));
    }
    let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for c in &corners {
        low = low.min(*c);
        high = high.max(*c);
    }
    if low.x < high.x {
        world
            .resource_mut::<engine::debug::DebugDraw>()
            .aabb(low, high, [1.0, 0.72, 0.3, 1.0])
            .on_top();
    }
    if response.clicked() {
        let houses = if shift { street(world, b) } else { vec![b] };
        dress(world, editor, &houses);
        let t = editor::now(world);
        engine::core::log::debug!("dress: {} houses at {:?}, {t:.1} s", houses.len(), f.0);
    }
    true
}

/// Rain chains from the building's eaves into barrels, with a gutter along a straight one:
/// found by looking down on the roof along each outside corner.
fn eaves(
    world: &World,
    sense: &Feel,
    f: (DVec3, DQuat),
    lot: &Lot,
    b: Entity,
) -> Vec<(KitPiece, Transform)> {
    let most = match lot.much {
        Much::Little => 1,
        Much::LivedIn => 2,
        Much::Lot => 4,
    };
    let mut out: Vec<(KitPiece, Transform)> = Vec::new();
    // (Castle roofs are flat behind battlements and drain inside.)
    if lot.style == Style::Castle {
        return out;
    }
    let own = family(world, b);
    let mut chains = 0;
    let n = lot.sides.len();
    let start = hash(lot.seed, 0, 3) as usize;
    for k in 0..n {
        if chains == most {
            break;
        }
        let k = (start + k * 5) % n.max(1);
        let s = lot.sides[k];
        let h = hash(lot.seed, k as u32, 4);
        for end in [1.0, -1.0] {
            // The end of its wall, not in the middle of a run or an inside corner.
            let tip = s.point(end * s.half, 0.0);
            let goes_on = lot.sides.iter().any(|o| {
                o.at.distance(s.at) > 0.1
                    && (o.yaw - s.yaw).abs() < 0.01
                    && [1.0, -1.0]
                        .into_iter()
                        .any(|e| o.point(e * o.half, 0.0).distance(tip) < 0.05)
            });
            if goes_on || chains == most {
                continue;
            }
            let along = end * (s.half - 0.38);
            let foot = s.point(along, s.face + 0.36);
            if lot.taken.iter().any(|t| t.meets(&Patch::round(foot, 0.36)))
                || (s.key == "door" || s.key == "shop") && lot.much != Much::Lot
            {
                continue;
            }
            let high = town::to_world(
                f,
                Transform::from_translation(s.point(along, 0.1) + DVec3::Y * 40.0),
            )
            .translation;
            // (Its own roof, not a mast's rope or a tree over it.)
            let Some(d) = sense.ray(world, high, Vec3::NEG_Y, &|e| own.contains(&e)) else {
                continue;
            };
            let roof = high - DVec3::Y * d;
            let eye = roof
                + town::to_world(f, Transform::from_translation(s.at + s.out() * 30.0)).translation
                - town::to_world(f, Transform::from_translation(s.at)).translation;
            let Some((edge, under)) =
                town::eave(roof, eye, &mut |over| sense.under(world, over, 80.0))
            else {
                continue;
            };
            // An eave, that the water runs toward: not a gable's edge.
            let (edge, under) = (town::to_local(f, edge), town::to_local(f, under));
            if town::to_local(f, roof).y - edge.y < 0.05 || under.y.abs() > 0.4 {
                continue;
            }
            let long = edge.y - under.y - rain::BARREL_BRIM as f64;
            if !(1.2..14.0).contains(&long) {
                continue;
            }
            let seed = h % 5 + 25 * ((h >> 8) % 3);
            // Along a straight eave a gutter brings it the water of the whole wall.
            let run = lot
                .sides
                .iter()
                .filter(|o| {
                    (o.yaw - s.yaw).abs() < 0.01
                        && (o.at - s.at).dot(s.out()).abs() < 0.05
                        && (o.at - s.at).dot(s.point(-end, 0.0) - s.at) >= -0.05
                })
                .count();
            let drop = if lot.gutters && h >> 12 & 3 != 0 {
                let len = (run as f64 * CELL - 0.8).min(7.0) as f32;
                let back = s.point(-end, 0.0) - s.at;
                let gutter = KitPiece::new("rain_gutter", lot.style)
                    .sized([len, 0.0, 0.0])
                    .seed(seed);
                out.push((
                    gutter,
                    Transform::from_translation(edge + s.out() * 0.02)
                        .with_rotation(Quat::from_rotation_y(back.z.atan2(-back.x) as f32)),
                ));
                rain::gutter_drop(len) as f64
            } else {
                0.0
            };
            let chain = KitPiece::new("rain_chain", lot.style)
                .sized([0.0, (long - drop) as f32, 0.0])
                .seed(seed);
            out.push((
                chain,
                Transform::from_translation(under + DVec3::Y * rain::BARREL_BRIM as f64),
            ));
            let barrel =
                KitPiece::new("rain_barrel", lot.style)
                    .seed(seed)
                    .flags(if h >> 16 & 1 == 0 {
                        rain::BARREL_LID
                    } else {
                        0
                    });
            out.push((
                barrel,
                Transform::from_translation(under)
                    .with_rotation(Quat::from_rotation_y(s.yaw as f32)),
            ));
            chains += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn house(use_: BuildingUse, style: Style, much: Much, seed: u32) -> Lot {
        // Three cells by two: a door in the middle of the front, windows about it.
        let cells: Vec<(i32, i32)> = (0..3).flat_map(|x| (0..2).map(move |z| (x, z))).collect();
        let sides: Vec<Side> = town::perimeter(&cells)
            .into_iter()
            .enumerate()
            .map(|(k, (at, yaw))| Side {
                key: match (at.x.round() as i32, at.z.round() as i32) {
                    (6, 8) => "door",
                    _ if k % 2 == 0 => "window",
                    _ => "wall",
                },
                at,
                yaw,
                half: 2.0,
                face: WALL,
            })
            .collect();
        Lot {
            sides,
            taken: vec![Patch {
                low: DVec3::ZERO,
                high: DVec3::new(12.0, 0.0, 8.0),
            }],
            style,
            use_,
            much,
            seed,
            gutters: true,
        }
    }

    /// The walls of a model are felt where they are: an L of two boxes, an open porch in its
    /// front, with the door in the middle of the front.
    #[test]
    fn a_models_walls_are_found_with_rays() {
        // The main part, and a wing on the right that stands 1.5 m further forward.
        let boxes = [
            (DVec3::new(-4.05, 0.0, -3.0), DVec3::new(4.05, 6.0, 2.0)),
            (DVec3::new(1.0, 0.0, -3.0), DVec3::new(4.05, 6.0, 3.5)),
        ];
        let mut feel = |from: DVec3, dir: DVec3| {
            boxes
                .iter()
                .filter_map(|(low, high)| {
                    let (a, b) = ((*low - from) / dir, (*high - from) / dir);
                    let near = a.min(b).max_element();
                    (near >= 0.0 && near <= a.max(b).min_element()).then_some(near)
                })
                .reduce(f64::min)
        };
        let sides = felt(
            DVec3::new(-4.05, 0.0, -3.0),
            DVec3::new(4.05, 6.0, 3.5),
            &mut feel,
        );
        let front: Vec<&Side> = sides
            .iter()
            .filter(|s| s.yaw == 0.0 && s.key == "window")
            .collect();
        assert_eq!(front.len(), 2, "{front:#?}");
        assert!((front[0].at.z - 2.0).abs() < 0.01 && front[0].at.x < 0.0);
        assert!((front[1].at.z - 3.5).abs() < 0.01 && front[1].at.x > 2.0);
        let door = sides.iter().find(|s| s.key == "door").unwrap();
        assert!(door.at.x.abs() < 0.01 && (door.at.z - 2.0).abs() < 0.01);
        // The three other sides are one wall each.
        assert_eq!(sides.len(), 6, "{sides:#?}");
        let back = sides.iter().find(|s| s.yaw > 3.0).unwrap();
        assert!((back.at.z + 3.0).abs() < 0.01 && back.half > 3.6);
    }

    /// Every use, style and amount: nothing before the door, nothing inside the walls,
    /// nothing in anything else, and more of it the more is asked for.
    #[test]
    fn a_dressed_house_can_still_be_walked_into() {
        use BuildingUse as U;
        for use_ in [U::Home, U::Shop, U::Tavern, U::Workshop, U::Farm, U::Store] {
            for style in [Style::Timber, Style::Stone, Style::Lacquer] {
                let mut count = [0; 3];
                for (m, much) in Much::ALL.into_iter().enumerate() {
                    for seed in 0..40 {
                        let lot = house(use_.clone(), style, much, seed);
                        let things = dressing(&lot, &mut |_| Some(0.0));
                        count[m] += things.len();
                        let door = lot.sides.iter().find(|s| s.key == "door");
                        for (piece, at) in &things {
                            let p = at.translation;
                            assert!(
                                p.x < -0.1 || p.x > 12.1 || p.z < -0.1 || p.z > 8.1,
                                "{} at {p:?} is in the house",
                                piece.piece
                            );
                            let door = door.map(|s| s.patch(0.0, 0.6, 0.0, 2.0));
                            assert!(
                                door.is_none_or(|d| !d.meets(&Patch::round(p, 0.1))),
                                "{} at {p:?} stands before the door",
                                piece.piece
                            );
                        }
                        for (i, a) in things.iter().enumerate() {
                            for b in &things[i + 1..] {
                                assert!(
                                    a.1.translation.distance(b.1.translation) > 0.3,
                                    "{} in {}",
                                    a.0.piece,
                                    b.0.piece
                                );
                            }
                        }
                    }
                }
                println!("{use_:?} {style:?}: {count:?} things on 40 houses");
                assert!(count[0] >= 40 && count[0] < count[1] && count[1] < count[2]);
            }
        }
    }

    /// Nothing is put over water, on a step or on what already stands there.
    #[test]
    fn a_house_at_the_edge_of_its_raft_keeps_its_things_aboard() {
        for seed in 0..60 {
            let lot = house(BuildingUse::Home, Style::Lacquer, Much::Lot, seed);
            // The deck ends 0.9 m behind the back wall and beside the west one.
            let mut deck = |p: DVec3| (p.z > -0.9 && p.x > -0.9).then_some(0.0);
            for (piece, at) in dressing(&lot, &mut deck) {
                let p = at.translation;
                assert!(p.z > -0.9 && p.x > -0.9, "{} at {p:?}", piece.piece);
            }
            // A step 0.3 m up along the front: nothing stands half on it.
            let mut step = |p: DVec3| Some(if p.z > 8.6 { 0.3 } else { 0.0 });
            for (piece, at) in dressing(&lot, &mut step) {
                let p = at.translation;
                let deep = 0.2;
                assert!(
                    (p.z - 8.6).abs() > deep || p.x < 0.0 || p.x > 12.0,
                    "{} at {p:?}",
                    piece.piece
                );
            }
        }
    }

    /// The same roll gives the same house, the next one another.
    #[test]
    fn another_press_is_another_arrangement() {
        let lay = |seed| {
            dressing(
                &house(BuildingUse::Home, Style::Timber, Much::LivedIn, seed),
                &mut |_| Some(0.0),
            )
            .iter()
            .map(|(p, at)| {
                (
                    p.piece.clone(),
                    at.translation.to_array().map(|v| (v * 100.0) as i64),
                )
            })
            .collect::<Vec<_>>()
        };
        assert_eq!(lay(3), lay(3));
        assert_ne!(lay(3), lay(4));
    }
}
