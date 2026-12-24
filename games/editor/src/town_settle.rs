//! A whole place in one click: a hamlet, a village, a walled town or a castle, laid out on
//! the ground that is there.
//!
//! [`lay_out`] plans it, pure: a road that follows the land, a green or a market where it
//! widens, lanes off it, houses along both sides that face it and never quite line up, yards
//! behind them and trees where there is room; or a ring of towers with a gate, and what a
//! castle needs along the inside of its walls. Every house stands level on the highest
//! ground under it, a stone footing makes up the rest and steps go up to its door. [`build`]
//! puts it down out of the same blueprints, roads and kit pieces the other tools use, dressed
//! as "Dress it" does, in one undo step: from there on every house is a house, every road a
//! road and every wall a piece.
//!
//! Before it is put down R turns it and "Another" rolls the dice; the ghost shows the roofs,
//! the walls and the roads.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use engine::core::math::{DVec2, DVec3, Quat, Vec3};
use engine::core::prelude::*;
use engine::prelude::Assets;
use engine::render::{GrassField, GrassStyle, Mesh, ResolvedMesh};
use engine::world::BuildingUse;
use engine_kit::pieces::{castle, footing, garden};
use engine_kit::{Cover, KitPiece, Style};

use crate::editor::{self, Editor};
use crate::kit::{CELL, LEVEL};
use crate::town;
use crate::town_blueprints::{self as blueprints, Rng};
use crate::town_dress::{self, Drawn};
use crate::town_icons;
use crate::undo::Command;

mod harbour;
mod infill;
pub(crate) mod made;
mod places;
mod quarter;

pub use harbour::STEP_BACK;

/// The steepest ground a house is put on, meters from its lowest corner to its highest.
const SLOPE: f64 = 1.7;
/// Ground this uneven is what a floor's own footing covers.
pub(crate) const LEVEL_ENOUGH: f64 = 0.3;
/// The step up to a door that needs no steps, and how wide a flight is.
pub(crate) const DOORSTEP: f64 = 0.3;
pub(crate) const FLIGHT: f64 = 1.7;
/// A curtain wall's thickness with its plinth, and how far down its foundation goes.
const CURTAIN: f64 = 4.0;
const FOUNDATION: f64 = 2.3;
/// The gatehouse's width.
const GATE: f64 = 10.0;
/// How far apart the ground is felt for.
const FEEL: f64 = 2.0;

/// What a click puts down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Hamlet,
    Village,
    Town,
    Quarter,
    Harbour,
    Castle,
    Farmstead,
    Abbey,
    Camp,
}

impl Kind {
    pub const ALL: [Kind; 9] = [
        Kind::Farmstead,
        Kind::Hamlet,
        Kind::Village,
        Kind::Harbour,
        Kind::Town,
        Kind::Quarter,
        Kind::Castle,
        Kind::Abbey,
        Kind::Camp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Hamlet => "Hamlet",
            Kind::Village => "Village",
            Kind::Town => "Walled town",
            Kind::Quarter => "City quarter",
            Kind::Harbour => "Fishing village",
            Kind::Castle => "Castle",
            Kind::Farmstead => "Farmstead",
            Kind::Abbey => "Abbey",
            Kind::Camp => "Camp",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Kind::Hamlet => "🏡",
            Kind::Village => "🏠",
            Kind::Town => "♜",
            Kind::Quarter => "🏢",
            Kind::Harbour => "⚓",
            Kind::Castle => "🏰",
            Kind::Farmstead => "🌾",
            Kind::Abbey => "⛪",
            Kind::Camp => "⛺",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Kind::Hamlet => {
                "A handful of cottages and a farm or two along a cart track, a well where it \
                 bends, gardens behind them and trees about."
            }
            Kind::Village => {
                "A street with a market, an inn, a chapel and shops where it widens, lanes off \
                 it, cottages and barns toward its ends, gardens behind."
            }
            Kind::Town => {
                "Narrow houses shoulder to shoulder inside a ring of walls and towers, a main \
                 street from gate to gate, a market, a chapel and a keep; farms outside."
            }
            Kind::Quarter => {
                "Streets of a city: closed rows of tall houses out of ready-made parts, wall to \
                 wall and no two alike, a market where the street bends, cobbled lanes behind. \
                 Put several side by side for a whole city."
            }
            Kind::Harbour => {
                "A street along the water, piers with boats tied up on both sides, nets and \
                 boats on the strand, an inn that looks at the sea, a chapel and a lighthouse. \
                 On dry land the click lets the sea in, as high as the cursor is."
            }
            Kind::Castle => {
                "A ring of towers and curtain walls on the lie of the land, a gatehouse, a keep \
                 at the back of the court, and a hall, a chapel, stables and quarters along \
                 the walls."
            }
            Kind::Farmstead => {
                "A farm on its own: a house at the head of a yard with barns down its sides, a \
                 duck pond, an orchard behind its hedge, and fields."
            }
            Kind::Abbey => {
                "A church with two towers beside a cloister, a refectory and a dormitory, a \
                 churchyard with a high cross, herbs, a fish pond and a guest house, all behind \
                 a wall."
            }
            Kind::Camp => {
                "Tents about a fire with a commander's pavilion. Small: a few travellers. \
                 Larger: a ring of sharpened stakes round it, a gate and lookouts."
            }
        }
    }

    /// Houses wanted, by size.
    fn houses(self, size: usize) -> usize {
        let k = size.min(2);
        match self {
            Kind::Hamlet => [5, 8, 11][k],
            Kind::Village => [14, 22, 32][k],
            Kind::Town => [26, 38, 52][k],
            Kind::Quarter => [32, 74, 100][k],
            Kind::Harbour => [10, 16, 24][k],
            Kind::Castle => 6,
            Kind::Farmstead => [5, 8, 11][k],
            Kind::Abbey => [5, 7, 9][k],
            Kind::Camp => 0,
        }
    }

    /// Half the main street's length, or the ring's radius for what has a wall round it.
    fn reach(self, size: usize) -> f64 {
        let k = size.min(2);
        match self {
            Kind::Hamlet => [34.0, 44.0, 56.0][k],
            Kind::Village => [56.0, 72.0, 90.0][k],
            Kind::Town => [52.0, 64.0, 78.0][k],
            Kind::Quarter => [34.0, 44.0, 56.0][k],
            Kind::Harbour => [50.0, 62.0, 76.0][k],
            Kind::Castle => [27.0, 34.0, 42.0][k],
            Kind::Farmstead => [34.0, 42.0, 52.0][k],
            Kind::Abbey => [44.0, 52.0, 60.0][k],
            Kind::Camp => [12.0, 20.0, 28.0][k],
        }
    }
}

/// The tool: what is picked, how big, the dice, and the plan under the cursor.
pub struct Settle {
    pub kind: Option<Kind>,
    /// 0 small, 1 middling, 2 large.
    pub size: usize,
    pub roll: u32,
    /// Grass grows between the houses and round them.
    pub grass: bool,
    /// Nobody has lived there for a long time.
    pub fallen: bool,
    /// Whose parts its homes are made of (`engine_kit::house::look`).
    pub parts: String,
    /// Homes built wall by wall, with rooms to walk into, instead of out of parts.
    pub rooms: bool,
    pub hover: Option<DVec3>,
    plan: Option<(String, Plan)>,
    /// The ground felt so far, on a lattice of [`FEEL`] (`None`: water, or something built).
    felt: HashMap<(i64, i64), Option<f64>>,
}

impl Default for Settle {
    fn default() -> Self {
        Settle {
            kind: None,
            size: 1,
            roll: 0,
            grass: true,
            fallen: false,
            parts: "oak".into(),
            rooms: false,
            hover: None,
            plan: None,
            felt: HashMap::new(),
        }
    }
}

/// One house (or anything a blueprint makes) with what it needs to stand on this ground.
#[derive(Debug, Clone)]
pub struct Lot {
    pub key: &'static str,
    pub size: [i32; 3],
    pub style: Style,
    pub cover: Option<Cover>,
    pub hip: bool,
    /// The blueprint's frame: its back left corner on the ground.
    pub at: Transform,
    /// Its footprint, meters.
    pub wide: DVec2,
    /// How far its footing goes down (0: the floor's own does), and the steps' rise.
    pub footing: f64,
    pub steps: f64,
    /// How far its door is from the middle of its front (`None`: it has none).
    pub door: Option<f64>,
    /// The house out of parts that stands here instead of the blueprint's.
    pub made: Option<KitPiece>,
}

impl Lot {
    /// About how far `p` is from its walls, meters.
    fn near(&self, p: DVec2) -> f64 {
        let mid = flat(self.at.translation) + turn(lot_yaw(self), self.wide * 0.5);
        (mid.distance(p) - self.wide.min_element() * 0.5).max(0.0)
    }
}

/// A place laid out, in the world.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub lots: Vec<Lot>,
    /// Roads (`town_lines` kinds) and their points.
    pub roads: Vec<(&'static str, Vec<DVec3>)>,
    /// Walls, towers, fences, plots, lamps: pieces that belong to no house.
    pub loose: Vec<(KitPiece, Transform)>,
    /// Trees: the species, where, and how tall as a share of full grown.
    pub trees: Vec<(&'static str, DVec3, f32)>,
    /// Its middle and how far its meadow goes, meters.
    pub middle: DVec2,
    pub reach: f64,
    /// What is taken: houses, yards and walls, then roads.
    pub taken: Vec<Rect>,
    /// Which of those are beds and hedges: grass grows up to them.
    pub planted: Vec<usize>,
    pub ways: Vec<Rect>,
    /// The strand between the last street and the water, where little grows.
    pub strand: Vec<Rect>,
    /// What stands in the water or lies on it, from the water up ([`Plan::launch`] puts it
    /// with the rest), and whether the place has a shore at all.
    pub afloat: Vec<(KitPiece, Transform)>,
    pub sea: bool,
    /// How high the water has to come up for that, where there is none yet.
    pub flood: Option<f64>,
}

/// A box on the ground: its middle (x, z), half its size, and its turn about y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub mid: DVec2,
    pub half: DVec2,
    pub yaw: f64,
}

impl Rect {
    fn axes(&self) -> [DVec2; 2] {
        let (s, c) = self.yaw.sin_cos();
        [DVec2::new(c, -s), DVec2::new(s, c)]
    }

    /// A point of it: `u` across and `v` out, from -1 to 1 at its edges.
    pub fn point(&self, u: f64, v: f64) -> DVec2 {
        let [x, z] = self.axes();
        self.mid + x * (u * self.half.x) + z * (v * self.half.y)
    }

    /// Whether the two are nearer than `gap`.
    pub fn meets(&self, o: &Rect, gap: f64) -> bool {
        let d = o.mid - self.mid;
        let (a, b) = (self.axes(), o.axes());
        a.iter().chain(&b).all(|n| {
            let reach = |r: &Rect, ax: &[DVec2; 2]| {
                r.half.x * ax[0].dot(*n).abs() + r.half.y * ax[1].dot(*n).abs()
            };
            d.dot(*n).abs() < reach(self, &a) + reach(o, &b) + gap
        })
    }

    /// How far `p` is outside it, meters (0 within).
    fn away(&self, p: DVec2) -> f64 {
        let [x, z] = self.axes();
        let d = p - self.mid;
        let u = (d.dot(x).abs() - self.half.x).max(0.0);
        let v = (d.dot(z).abs() - self.half.y).max(0.0);
        u.hypot(v)
    }

    fn holds(&self, p: DVec2, gap: f64) -> bool {
        let [x, z] = self.axes();
        let d = p - self.mid;
        d.dot(x).abs() < self.half.x + gap && d.dot(z).abs() < self.half.y + gap
    }
}

/// Which way `yaw` faces, on the ground.
fn facing(yaw: f64) -> DVec2 {
    DVec2::new(yaw.sin(), yaw.cos())
}

fn yaw_of(d: DVec2) -> f64 {
    d.x.atan2(d.y)
}

fn flat(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

fn turned(at: DVec3, yaw: f64) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw as f32))
}

/// What a house is: its blueprint, size, style, covering and whether its roof is hipped.
type House = (&'static str, [i32; 3], Style, Option<Cover>, bool);

/// How the places of one region look: most roofs alike, a second sort here and there.
struct Look {
    /// Whose parts its houses are made of, where they are made of parts.
    parts: String,
    stone: u32,
    roofs: [Cover; 3],
}

struct Site<'a> {
    ground: &'a mut dyn FnMut(DVec2) -> Option<f64>,
    rng: Rng,
    look: Look,
    kind: Kind,
    plan: Plan,
}

/// Lays `kind` out about `middle`, its main street (or its gate) toward `yaw`, `roll`ed.
/// `parts` names the look its homes are made of parts of; empty for homes built wall by wall
/// (a city quarter has none of those). `ground` tells how high the ground lies at a point,
/// `None` where nothing can stand.
pub fn lay_out(
    kind: Kind,
    size: usize,
    middle: DVec2,
    yaw: f64,
    roll: u32,
    parts: &str,
    ground: &mut dyn FnMut(DVec2) -> Option<f64>,
) -> Plan {
    let mut rng = Rng::new(roll.wrapping_mul(31).wrapping_add(kind as u32 * 7 + 1));
    let mut roofs = match rng.below(3) {
        0 => [Cover::Clay, Cover::Shingle, Cover::Thatch],
        1 => [Cover::Thatch, Cover::Clay, Cover::Shingle],
        _ => [Cover::Shingle, Cover::Slate, Cover::Clay],
    };
    if matches!(kind, Kind::Town | Kind::Quarter | Kind::Castle) {
        // (No thatch inside walls: a town that burnt once knows better.)
        roofs = match rng.below(2) {
            0 => [Cover::Clay, Cover::Slate, Cover::Clay],
            _ => [Cover::Slate, Cover::Clay, Cover::Shingle],
        };
    }
    let mut look = Look {
        parts: parts.into(),
        stone: [25, 40, 60][rng.below(3) as usize],
        roofs,
    };
    if !parts.is_empty() {
        // (The inn and the chapel go with the homes.)
        (look.stone, look.roofs) = match parts {
            "orath" => (100, [Cover::Clay; 3]),
            _ => (20, [Cover::Slate, Cover::Slate, Cover::Shingle]),
        };
    }
    let mut site = Site {
        ground,
        rng,
        look,
        kind,
        plan: Plan {
            middle,
            reach: kind.reach(size)
                * match kind {
                    Kind::Castle => 1.7,
                    Kind::Camp => 2.0,
                    _ => 1.35,
                },
            ..Plan::default()
        },
    };
    match kind {
        Kind::Hamlet | Kind::Village => site.village(size, middle, yaw),
        Kind::Town => site.town(size, middle, yaw),
        Kind::Quarter => site.quarter(size, middle, yaw),
        Kind::Harbour => site.harbour(size, middle),
        Kind::Castle => site.castle(size, middle, yaw),
        Kind::Farmstead => site.farmstead(size, middle, yaw),
        Kind::Abbey => site.abbey(size, middle, yaw),
        Kind::Camp => site.camp(size, middle, yaw),
    }
    site.dress_fronts();
    site.plan
}

/// The lowest and highest ground under a box, `None` where part of it is no ground to build
/// on.
pub(crate) fn lie(ground: &mut dyn FnMut(DVec2) -> Option<f64>, r: &Rect) -> Option<(f64, f64)> {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let n = |half: f64| ((half * 2.0 / 3.0).ceil() as i32).clamp(1, 12);
    let (nx, nz) = (n(r.half.x), n(r.half.y));
    for i in 0..=nx {
        for j in 0..=nz {
            let (u, v) = (i as f64 / nx as f64, j as f64 / nz as f64);
            let y = ground(r.point(u * 2.0 - 1.0, v * 2.0 - 1.0))?;
            low = low.min(y);
            high = high.max(y);
        }
    }
    Some((low, high))
}

/// How a house sits on the ground under it: the lowest and highest of that, and the rise of
/// the steps to its door (0: a threshold does).
pub struct Seat {
    pub low: f64,
    pub high: f64,
    pub steps: f64,
}

/// Sits the blueprint `key` down on `rect`; `None` where nothing can stand, or where the hill
/// goes up before its door.
pub fn seat(
    ground: &mut dyn FnMut(DVec2) -> Option<f64>,
    key: &str,
    size: [i32; 3],
    rect: &Rect,
) -> Option<Seat> {
    sits(ground, door_of(key, size), rect)
}

/// The same for anything on `rect` with its door `door` from the middle of its front.
fn sits(
    ground: &mut dyn FnMut(DVec2) -> Option<f64>,
    door: Option<f64>,
    rect: &Rect,
) -> Option<Seat> {
    let (low, high) = lie(ground, rect)?;
    let mut steps = 0.0;
    if let Some(x) = door {
        let front = rect.point(x / rect.half.x, 1.0);
        let up = high + 0.12 - ground(front + facing(rect.yaw) * 1.4)?;
        if up > DOORSTEP {
            // The flight goes as far down as the ground at its own foot.
            let reach = footing::steps_reach(up as f32) as f64;
            let there = ground(front + facing(rect.yaw) * (reach + 0.2))?;
            steps = (high + 0.12 - there).max(up);
        } else if up < -0.25 {
            return None;
        }
    }
    Some(Seat { low, high, steps })
}

impl Seat {
    /// The lot of the house that sits here, in its style, with its roof's cover and whether
    /// that is hipped.
    pub fn lot(
        &self,
        key: &'static str,
        size: [i32; 3],
        (style, cover, hip): (Style, Option<Cover>, bool),
        rect: &Rect,
    ) -> Lot {
        let back = rect.point(-1.0, -1.0);
        let uneven = self.high - self.low;
        Lot {
            key,
            size,
            style,
            cover,
            hip,
            at: turned(DVec3::new(back.x, self.high, back.y), rect.yaw),
            wide: rect.half * 2.0,
            footing: if uneven > LEVEL_ENOUGH {
                uneven + 0.35
            } else {
                0.0
            },
            steps: self.steps,
            door: door_of(key, size),
            made: None,
        }
    }
}

/// How something put down by hand with its frame at `root`, `wide` meters across and deep, sits
/// on the ground there: level with the highest of it, a stone footing under the rest, steps to
/// its door. `None` where it stands as it is: on a deck, over water, up against something.
pub fn by_hand(
    world: &mut World,
    key: &'static str,
    size: [i32; 3],
    look: (Style, Option<Cover>, bool),
    root: &Transform,
    wide: DVec2,
) -> Option<Lot> {
    /// Ground that falls away further than this is a cliff, meters.
    const DEEPEST: f64 = 7.0;
    let turn = root.rotation.as_dquat();
    let mid = root.translation + turn * DVec3::new(wide.x * 0.5, 0.0, wide.y * 0.5);
    let front = turn * DVec3::Z;
    let rect = Rect {
        mid: DVec2::new(mid.x, mid.z),
        half: wide * 0.5,
        yaw: front.x.atan2(front.z),
    };
    let mut felt = HashMap::new();
    let mut ground = felt_ground(world, &mut felt, root.translation.y);
    let (low, high) = lie(&mut ground, &rect)?;
    // (Level ground needs nothing under a house, and one held off the ground is meant to be.)
    let y = root.translation.y;
    if !(LEVEL_ENOUGH..DEEPEST).contains(&(high - low)) || y < low - 0.6 || y > high + 0.6 {
        return None;
    }
    // (The hill may go up before its door: a hand has its reasons.)
    let steps = seat(&mut ground, key, size, &rect).map_or(0.0, |s| s.steps);
    Some(Seat { low, high, steps }.lot(key, size, look, &rect))
}

/// Puts the building `bp` of a lot up, with what it needs under it, and adds what undoes it to
/// `commands`. `None` for what is nobody's building (a well).
pub fn put_up(
    world: &mut World,
    tool: &town::BuildTool,
    lot: &Lot,
    bp: blueprints::Plan,
    fallen: bool,
    commands: &mut Vec<Command>,
) -> Option<Entity> {
    let (name, use_) = bp.building.clone()?;
    // (A ruin is nobody's home.)
    let use_ = if fallen { BuildingUse::Yard } else { use_ };
    let (b, cmd) = town::new_building_named(world, tool, lot.at, name, use_);
    commands.push(cmd);
    let base = town::building_seed(world, Some(b));
    for it in bp.seeded(base).items {
        commands.push(town::spawn_kit(world, &it.piece, it.at, Some(b)).1);
    }
    for (piece, at) in under(lot) {
        commands.push(town::spawn_kit(world, &piece, at, Some(b)).1);
    }
    commands.extend(town::sync(world, b));
    Some(b)
}

impl Site<'_> {
    // ----------------------------------------------------------------------- the ground

    /// The lowest and highest ground under a box.
    fn lie(&mut self, r: &Rect) -> Option<(f64, f64)> {
        lie(self.ground, r)
    }

    fn on_ground(&mut self, p: DVec2) -> Option<DVec3> {
        (self.ground)(p).map(|y| DVec3::new(p.x, y, p.y))
    }

    fn free(&self, r: &Rect, gap: f64) -> bool {
        !self.plan.taken.iter().any(|t| t.meets(r, gap))
            && !self.plan.ways.iter().any(|t| t.meets(r, 0.2))
    }

    // ------------------------------------------------------------------------ the roads

    /// A road of `kind` from `from` toward `heading` for `len` meters: every few strides it
    /// takes the way that climbs least, without straying far from where it is going.
    fn walk(&mut self, from: DVec2, heading: f64, len: f64, wander: f64) -> Vec<DVec2> {
        const STRIDE: f64 = 8.0;
        let mut out = vec![from];
        let Some(mut y) = (self.ground)(from) else {
            return out;
        };
        let (mut p, mut h) = (from, heading);
        for _ in 0..(len / STRIDE).round().max(1.0) as usize {
            let mut best: Option<(f64, DVec2, f64, f64)> = None;
            for k in -2..=2 {
                let to = h + k as f64 * 0.2;
                let q = p + facing(to) * STRIDE;
                let Some(there) = (self.ground)(q) else {
                    continue;
                };
                // (Not over a house, a yard or a wall that stands already.)
                if self.plan.taken.iter().any(|t| t.holds(q, 3.0)) {
                    continue;
                }
                let climb = (there - y).abs() / STRIDE;
                let cost = climb * 9.0
                    + (to - h).abs() * 0.6
                    + (to - heading).powi(2) * 1.4
                    + self.rng.range(0.0, 0.3) * wander;
                if climb < 0.35 && best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, q, to, there));
                }
            }
            let Some((_, q, to, there)) = best else {
                break;
            };
            (p, h, y) = (q, to, there);
            out.push(p);
        }
        out
    }

    /// Puts a road down along `way`, eased round its bends.
    fn road(&mut self, kind: &'static str, way: &[DVec2]) {
        let Some(width) = crate::town_lines::find(kind).map(|k| k.width as f64) else {
            return;
        };
        if way.len() < 2 {
            return;
        }
        let eased = ease(way);
        let mut pts: Vec<DVec3> = Vec::new();
        for p in eased {
            match self.on_ground(p) {
                Some(p) => pts.push(p),
                None => break,
            }
        }
        for w in pts.windows(2) {
            let (a, b) = (flat(w[0]), flat(w[1]));
            self.plan.ways.push(Rect {
                mid: (a + b) * 0.5,
                half: DVec2::new(width * 0.5, (b - a).length() * 0.5),
                yaw: yaw_of(b - a),
            });
        }
        if pts.len() > 1 {
            self.plan.roads.push((kind, pts));
        }
    }

    // ----------------------------------------------------------------------- the houses

    /// Puts `house` with its middle at `mid`, its front toward `yaw`, if it can stand there:
    /// clear of everything by `gap`, on ground no steeper than `slope`, its steps on the
    /// ground and out of the road.
    fn house(&mut self, house: House, mid: DVec2, yaw: f64, gap: f64, slope: f64) -> bool {
        let (key, size, style, cover, hip) = house;
        let Some(mut wide) = footprint(key, size) else {
            return false;
        };
        let of_parts = self.of_parts(key);
        let mut mid = mid;
        if of_parts {
            // (No deeper than a roof spans well, its front where it was; some a bay narrower.)
            let deep = wide.y.min(8.0);
            mid += facing(yaw) * (wide.y - deep) * 0.5;
            wide.y = deep;
            if self.rng.chance(40) {
                wide.x -= 2.0;
            }
        }
        let rect = Rect {
            mid,
            half: wide * 0.5,
            yaw,
        };
        if !self.free(&rect, gap) {
            return false;
        }
        let made = of_parts.then(|| self.made(key, size, hip, wide));
        let door = match &made {
            Some(made) => made::door(made),
            None => door_of(key, size),
        };
        let Some(seat) = sits(self.ground, door, &rect) else {
            return false;
        };
        if seat.high - seat.low > slope || seat.steps > 2.2 {
            return false;
        }
        if seat.steps > 0.0 {
            let x = door.unwrap_or(0.0);
            let front = rect.point(x / rect.half.x, 1.0);
            let reach = footing::steps_reach(seat.steps as f32) as f64 + 0.2;
            let flight = Rect {
                mid: front + facing(yaw) * (reach * 0.5 + 0.1),
                half: DVec2::new(FLIGHT * 0.5, reach * 0.5),
                yaw,
            };
            if !self.free(&flight, 0.1) {
                return false;
            }
            self.plan.taken.push(flight);
        }
        let lot = seat.lot(key, size, (style, cover, hip), &rect);
        self.plan.lots.push(Lot { door, made, ..lot });
        self.plan.taken.push(rect);
        true
    }

    fn cover(&mut self) -> Cover {
        let k = match self.rng.below(100) {
            0..68 => 0,
            68..90 => 1,
            _ => 2,
        };
        self.look.roofs[k]
    }

    fn style(&mut self) -> Style {
        if self.rng.chance(self.look.stone) {
            Style::Stone
        } else {
            Style::Timber
        }
    }

    /// A house for a plot `far` along from the middle of the place (0) to its end (1).
    fn dwelling(&mut self, far: f64) -> House {
        let (style, cover) = (self.style(), self.cover());
        let hip = self.rng.chance(18);
        let r = self.rng.below(100);
        let (key, size): (&'static str, [i32; 3]) = match (self.kind, far) {
            (Kind::Town, f) if f < 0.55 => match r {
                0..42 => ("townhouse", [2, 3, 3]),
                42..64 => ("shop", [2, 2, 2]),
                64..80 => ("house", [2, 2, 3]),
                80..92 => ("house", [2, 3, 2]),
                _ => ("house", [3, 2, 3]),
            },
            (Kind::Town, _) => match r {
                0..30 => ("townhouse", [2, 3, 3]),
                30..60 => ("house", [2, 2, 2]),
                60..80 => ("house", [2, 3, 2]),
                _ => ("house", [3, 2, 2]),
            },
            (Kind::Harbour, f) if f < 0.7 => match r {
                0..30 => ("townhouse", [2, 3, 3]),
                30..60 => ("house", [2, 2, 2]),
                60..74 => ("house", [2, 3, 2]),
                74..84 => ("shop", [2, 2, 2]),
                _ => ("cottage", [2, 2, 1]),
            },
            (Kind::Village, f) if f < 0.4 => match r {
                0..22 => ("shop", [2, 2, 2]),
                22..46 => ("townhouse", [2, 3, 3]),
                46..74 => ("house", [3, 2, 2]),
                _ => ("house", [2, 2, 2]),
            },
            (Kind::Village, f) if f < 0.75 => match r {
                0..34 => ("house", [3, 2, 2]),
                34..56 => ("house", [2, 2, 2]),
                56..72 => ("house", [2, 3, 2]),
                _ => ("cottage", [2, 2, 1]),
            },
            _ => match r {
                0..52 => ("cottage", [2, 2, 1]),
                52..70 => ("house", [3, 2, 1]),
                70..86 => ("house", [2, 2, 2]),
                _ => ("house", [3, 2, 2]),
            },
        };
        (key, size, style, Some(cover), hip)
    }

    /// Houses along both sides of a road, `far` telling how far out each meter of it is.
    /// Stops once the place has `most` of them.
    fn rows(&mut self, way: &[DVec2], width: f64, most: usize, far: &dyn Fn(DVec2) -> f64) {
        let len = length(way);
        // From the middle of the place outward, so that the plots there are taken first.
        let mut spots: Vec<(f64, f64)> = Vec::new();
        for side in [-1.0, 1.0] {
            let mut s = self.rng.range(1.0, 5.0);
            while s < len {
                spots.push((s, side));
                s += 3.0;
            }
        }
        let key = |s: f64| far(along(way, s).0);
        spots.sort_by(|a, b| key(a.0).total_cmp(&key(b.0)));
        for (s, side) in spots {
            if self.plan.lots.len() >= most {
                break;
            }
            let (p, d) = along(way, s);
            let out = DVec2::new(-d.y, d.x) * side;
            let f = far(p).clamp(0.0, 1.0);
            // A gap here and there where nobody built, more of them further out.
            let gaps = if self.kind == Kind::Harbour {
                14.0
            } else {
                30.0
            };
            if self.rng.chance((f * gaps) as u32) && self.kind != Kind::Town {
                continue;
            }
            let house = self.dwelling(f);
            let Some(wide) = footprint(house.0, house.1) else {
                continue;
            };
            let (near, gap, askew) = match self.kind {
                // (Close together: the wind comes off the water.)
                Kind::Harbour => (
                    0.9 + self.rng.range(0.0, 0.7 + 1.5 * f),
                    0.5 + 1.6 * f,
                    0.04 + 0.05 * f,
                ),
                Kind::Town => (0.7 + self.rng.range(0.0, 0.8), 0.35, 0.02),
                _ => (
                    1.3 + self.rng.range(0.0, 1.0 + 4.0 * f),
                    1.2 + 3.5 * f,
                    0.05 + 0.1 * f,
                ),
            };
            let turn = self.rng.range(-askew, askew);
            // (Steps want more room before the door than a level house does.)
            for more in [0.0, 1.8] {
                let mid = p + out * (width * 0.5 + near + more + wide.y * 0.5);
                if self.house(house, mid, yaw_of(-out) + turn, gap, SLOPE) {
                    break;
                }
            }
        }
    }

    /// What lies between the houses from lot `from` on and their road: a path to the door,
    /// flowers along the wall, and before some a hedge or a fence that the path goes through.
    fn fronts(&mut self, from: usize) {
        // The roads as they are without the paths.
        let roads = self.plan.ways.clone();
        let nearest = |p: DVec2| {
            roads
                .iter()
                .map(|r| {
                    let z = facing(r.yaw);
                    let t = (p - r.mid).dot(z).clamp(-r.half.y, r.half.y);
                    let on = r.mid + z * t;
                    (p.distance(on) - r.half.x, on)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
        };
        for i in from..self.plan.lots.len() {
            let lot = self.plan.lots[i].clone();
            if !matches!(
                lot.key,
                "cottage" | "house" | "townhouse" | "shop" | "inn" | "chapel"
            ) {
                continue;
            }
            let Some(door) = lot.door else {
                continue;
            };
            let (yaw, wide) = (lot_yaw(&lot), lot.wide);
            // From the middle of its front wall: along it, and out from it.
            let wall = flat(lot.at.translation) + turn(yaw, DVec2::new(wide.x * 0.5, wide.y));
            let at = |x: f64, z: f64| wall + turn(yaw, DVec2::new(x, z));
            let step = if lot.steps > 0.0 {
                footing::steps_reach(lot.steps as f32) as f64 + 0.25
            } else {
                0.75
            };
            let Some((gap, on)) = nearest(at(door, step)) else {
                continue;
            };
            let dwelling = matches!(lot.key, "cottage" | "house");
            // How far out its front garden may go: short of the road by a stride.
            let room = [-0.5, 0.0, 0.5]
                .into_iter()
                .filter_map(|u| nearest(at(u * wide.x, 0.0)))
                .map(|n| n.0)
                .fold(f64::MAX, f64::min);
            let deep = (room - 0.55).min(4.2);
            let closed = dwelling && deep > step + 0.5 && deep > 1.7 && self.rng.chance(72);
            if gap > 0.45 && gap < 14.0 {
                let gate = at(door, if closed { deep + 0.6 } else { step + 0.5 });
                let mut way = vec![at(door, step)];
                if gate.distance(on) > 1.0 {
                    way.push(gate);
                }
                way.push(on);
                let clear = way.windows(2).all(|w| {
                    (0..=8).all(|k| {
                        let p = w[0].lerp(w[1], k as f64 / 8.0);
                        let own = p.distance(way[0]) < 0.7;
                        own || !self.plan.taken.iter().any(|t| t.holds(p, 0.5))
                    })
                });
                if clear {
                    self.road("garden", &way);
                }
            }
            if closed {
                self.enclosed(&lot, door, deep);
            }
            let share = match lot.key {
                "cottage" => 85,
                "house" => 70,
                "inn" => 100,
                _ => 0,
            };
            if room > 1.3 && self.rng.chance(share) {
                self.borders(&lot, door);
            }
        }
    }

    /// A hedge, a fence or a low wall round a front garden, `deep` out from the house, open
    /// before its `door`.
    fn enclosed(&mut self, lot: &Lot, door: f64, deep: f64) {
        /// Half the gap the path goes through.
        const GATE: f64 = 0.85;
        let (yaw, wide) = (lot_yaw(lot), lot.wide);
        let wall = flat(lot.at.translation) + turn(yaw, DVec2::new(wide.x * 0.5, wide.y));
        let piece = match self.rng.below(100) {
            0..38 => KitPiece::new("hedge", Style::Timber),
            38..62 => KitPiece::new("hedge", Style::Timber).flags(garden::HEDGE_THORN),
            _ if self.rng.chance(self.look.stone) => KitPiece::new("fence", Style::Stone),
            _ => KitPiece::new("fence", Style::Timber),
        };
        let (tall, thick) = if piece.piece == "hedge" {
            (self.rng.range(0.85, 1.15) as f32, 0.6)
        } else {
            (1.2, 0.0)
        };
        let half = wide.x * 0.5 + 0.35;
        // Along the front on both sides of the way in, and back to the house at both ends.
        let runs = [
            (DVec2::new(-half, deep), DVec2::new(door - GATE, deep)),
            (DVec2::new(door + GATE, deep), DVec2::new(half, deep)),
            (DVec2::new(-half, 0.45), DVec2::new(-half, deep - 0.3)),
            (DVec2::new(half, 0.45), DVec2::new(half, deep - 0.3)),
        ];
        let own = lot_rect(lot).mid;
        for (a, b) in runs {
            let long = a.distance(b);
            if long < 0.8 {
                continue;
            }
            let n = (long / 2.2).ceil() as usize;
            for k in 0..n {
                let mid = a.lerp(b, (k as f64 + 0.5) / n as f64);
                let along = b - a;
                let rect = Rect {
                    mid: wall + turn(yaw, mid),
                    half: DVec2::new(long / n as f64 * 0.5, 0.3),
                    yaw: yaw + (-along.y).atan2(along.x),
                };
                let free = |t: &Rect| t.mid.distance(own) < 0.01 || !t.meets(&rect, 0.12);
                if !self.plan.taken.iter().all(free)
                    || self.plan.ways.iter().any(|w| w.meets(&rect, 0.05))
                {
                    continue;
                }
                let size = [(long / n as f64) as f32 + 0.06, tall, thick];
                self.stand(piece.clone().sized(size), rect.mid, rect.yaw);
                self.plan.planted.push(self.plan.taken.len());
                self.plan.taken.push(rect);
            }
        }
    }

    /// Flowers along the front wall of a house, low ones under its windows and tall ones at
    /// its corners. Now and then a window is left without, for a bench or a tub
    /// ([`Site::dress_fronts`]).
    fn borders(&mut self, lot: &Lot, door: f64) {
        let (yaw, wide) = (lot_yaw(lot), lot.wide);
        let wall = flat(lot.at.translation) + turn(yaw, DVec2::new(wide.x * 0.5, wide.y));
        let out = if lot.footing > 0.0 { 0.72 } else { 0.5 };
        let half = wide.x * 0.5;
        let kind = self.rng.below(4) * 25;
        for (a, b, tall) in [
            (-half + 0.1, -half + 0.85, 1.9),
            (-half + 0.9, door - 0.95, 0.8),
            (door + 0.95, half - 0.9, 0.8),
            (half - 0.85, half - 0.1, 1.9),
        ] {
            let long = b - a;
            if long < 0.6 || tall < 1.0 && lot.made.is_some() && self.rng.chance(50) {
                continue;
            }
            let n = (long / 3.2).ceil() as usize;
            for k in 0..n {
                let x = a + long * (k as f64 + 0.5) / n as f64;
                let rect = Rect {
                    mid: wall + turn(yaw, DVec2::new(x, out)),
                    half: DVec2::new(long / n as f64 * 0.5, 0.36),
                    yaw,
                };
                let ends = [-1.0, 1.0].map(|u| (self.ground)(rect.point(u, 0.0)));
                let [Some(p), Some(q)] = ends else {
                    continue;
                };
                if (p - q).abs() > 0.3 || self.plan.ways.iter().any(|w| w.meets(&rect, 0.0)) {
                    continue;
                }
                let size = [(long / n as f64) as f32 - 0.06, tall, 0.72];
                let seed = kind + self.rng.below(25);
                if let Some(at) = self.on_ground(rect.mid) {
                    let bed = KitPiece::new("flower_border", Style::Timber).sized(size);
                    self.plan.loose.push((bed.seed(seed), turned(at, yaw)));
                    self.plan.planted.push(self.plan.taken.len());
                    self.plan.taken.push(rect);
                }
            }
        }
    }

    /// A kitchen garden behind some of the houses from lot `from` on: a few beds of tilled
    /// earth and a fence round them, each piece on the ground under it.
    fn yards(&mut self, from: usize, pct: u32) {
        for i in from..self.plan.lots.len() {
            let lot = self.plan.lots[i].clone();
            if !matches!(lot.key, "cottage" | "house") || !self.rng.chance(pct) {
                continue;
            }
            let yaw = lot_yaw(&lot);
            let back = flat(lot.at.translation) + turn(yaw, DVec2::new(lot.wide.x * 0.5, 0.0));
            let (w, d) = (
                2 + self.rng.below(2) as i32,
                1 + self.rng.below(100) as i32 / 55,
            );
            let half = DVec2::new(w as f64, d as f64) * CELL * 0.5;
            let away = 1.6 + self.rng.range(0.0, 2.0);
            let shift = self.rng.range(-2.0, 2.0);
            let rect = Rect {
                mid: back - facing(yaw) * (away + half.y) + turn(yaw, DVec2::new(shift, 0.0)),
                half,
                yaw,
            };
            if !self.free(&rect, 0.8) || self.lie(&rect).is_none_or(|(a, b)| b - a > 2.2) {
                continue;
            }
            self.plan.taken.push(rect);
            let corner = rect.point(-1.0, -1.0);
            let cells: Vec<(i32, i32)> = (0..w).flat_map(|x| (0..d).map(move |z| (x, z))).collect();
            for &(x, z) in &cells {
                let local = DVec2::new((x as f64 + 0.5) * CELL, (z as f64 + 0.5) * CELL);
                let half = CELL * 0.5 - 0.2;
                if let Some(at) = self.lying(corner + turn(yaw, local), yaw, half) {
                    let plot = KitPiece::new("plot", Style::Timber).seed(self.rng.below(97));
                    self.plan.loose.push((plot, at));
                }
            }
            let fence = if self.rng.chance(self.look.stone) {
                Style::Stone
            } else {
                Style::Timber
            };
            // The way in is on the house's side.
            let gate = self.rng.below(w as u32) as f64 * CELL + CELL * 0.5;
            for (at, out) in town::perimeter(&cells) {
                if out.abs() < 0.1 && (at.x - gate).abs() < 0.1 {
                    continue;
                }
                let p = corner + turn(yaw, flat(at));
                self.stand(KitPiece::new("fence", fence), p, yaw + out);
            }
        }
    }

    /// A loose piece on the ground at `p`.
    fn stand(&mut self, piece: KitPiece, p: DVec2, yaw: f64) {
        if let Some(at) = self.on_ground(p) {
            let seed = self.rng.below(97);
            self.plan.loose.push((piece.seed(seed), turned(at, yaw)));
        }
    }

    /// Lamp posts along a street, first one side and then the other, clear of the houses.
    fn lamps(&mut self, way: &[DVec2], width: f64, every: f64) {
        let mut s = every * 0.4;
        let mut side = 1.0;
        while s < length(way) {
            let (p, d) = along(way, s);
            let at = p + DVec2::new(-d.y, d.x) * side * (width * 0.5 + 0.45);
            if !self.plan.taken.iter().any(|t| t.holds(at, 0.35)) {
                self.stand(KitPiece::new("lamp", Style::Timber), at, yaw_of(d));
                side = -side;
            }
            s += every;
        }
    }

    /// `n` trees between `inner` and `outer` meters of `mid`, off the roofs and the roads.
    fn trees(&mut self, n: usize, mid: DVec2, inner: f64, outer: f64) {
        let kinds: [(&'static str, u32, f64); 6] = [
            ("oak", 24, 4.8),
            ("beech", 16, 4.6),
            ("birch", 20, 3.2),
            ("rowan", 14, 3.0),
            ("goat willow", 10, 3.0),
            ("hazel", 16, 2.2),
        ];
        for _ in 0..n {
            let mut r = self.rng.below(100);
            let Some(&(species, _, room)) = kinds.iter().find(|k| {
                let here = r < k.1;
                r = r.saturating_sub(k.1);
                here
            }) else {
                continue;
            };
            let a = self.rng.range(0.0, TAU);
            // (Even over the ring, not crowded at its middle.)
            let t = self.rng.range(0.0, 1.0);
            let r = (inner * inner + (outer * outer - inner * inner) * t).sqrt();
            let p = mid + facing(a) * r;
            let clear = !self.plan.taken.iter().any(|t| t.holds(p, room))
                && !self.plan.ways.iter().any(|t| t.holds(p, 1.4))
                && !self
                    .plan
                    .trees
                    .iter()
                    .any(|(_, q, _)| flat(*q).distance(p) < room);
            if clear && let Some(at) = self.on_ground(p) {
                let size = self.rng.range(0.45, 0.95) as f32;
                self.plan.trees.push((species, at, size));
            }
        }
    }

    // ----------------------------------------------------------------------- the places

    fn village(&mut self, size: usize, middle: DVec2, yaw: f64) {
        let big = self.kind == Kind::Village;
        let (reach, most) = (self.kind.reach(size), self.kind.houses(size));
        let (kind, width) = if big { ("street", 4.6) } else { ("track", 3.4) };
        let lean = self.rng.range(-0.25, 0.25);
        let ahead = self.walk(middle, yaw + lean, reach, 1.0);
        let mut main = self.walk(middle, yaw + PI + lean * 0.5, reach, 1.0);
        main.reverse();
        let here = length(&main);
        main.extend(ahead.into_iter().skip(1));
        self.road(kind, &main);
        let main = ease(&main);
        let mut side = if self.rng.chance(50) { 1.0 } else { -1.0 };
        // Spots along the street, from the middle outward: how far along, and which side.
        let spots: Vec<(f64, f64)> = [0.0, 9.0, -9.0, 18.0, -18.0, 27.0, -27.0]
            .into_iter()
            .filter(|off| (here + off) > 8.0 && here + off < length(&main) - 8.0)
            .flat_map(|off| [(off, side), (off, -side)])
            .collect();
        let look = |(off, side): (f64, f64)| {
            let (p, d) = along(&main, here + off);
            let out = DVec2::new(-d.y, d.x) * side;
            (p, out, yaw_of(-out))
        };
        // (Water or a cliff a few strides on: there is no street, and so no village.)
        if spots.is_empty() {
            return;
        }
        // Where it widens: a market or a well with trees by it, and what looks out on it.
        if big {
            let half = 6.0;
            let market: House = ("market", [3, 3, 1], Style::Stone, None, false);
            let mut square = spots[0];
            'market: for slope in [0.8, 1.7] {
                for &spot in &spots {
                    let (p, out, face) = look(spot);
                    let green = p + out * (width * 0.5 + 0.3 + half);
                    if self.house(market, green, face, 0.5, slope) {
                        square = spot;
                        break 'market;
                    }
                }
            }
            side = square.1;
            let (p, out, _) = look(square);
            let green = p + out * (width * 0.5 + 0.3 + half);
            // The inn looks at it from over the street, or from as near as there is room.
            let inn: House = ("inn", [4, 3, 2], Style::Timber, Some(self.cover()), false);
            let mut near = spots.clone();
            near.sort_by(|a, b| {
                let far =
                    |s: &(f64, f64)| (s.0 - square.0).abs() + if s.1 == side { 1.0 } else { 0.0 };
                far(a).total_cmp(&far(b))
            });
            'inn: for spot in near {
                let (p, out, face) = look(spot);
                for more in [0.0, 2.0, 5.0] {
                    let at = p + out * (width * 0.5 + 2.0 + more + 6.0);
                    if self.house(inn, at, face, 0.6, SLOPE) {
                        break 'inn;
                    }
                }
            }
            // The smith at the far end of what one hears from the inn.
            let smithy: House = (
                "smithy",
                [2, 2, 1],
                Style::Stone,
                Some(self.look.roofs[0]),
                false,
            );
            for &spot in spots.iter().rev() {
                let (p, out, face) = look(spot);
                let at = p + out * (width * 0.5 + 1.6 + CELL);
                if self.house(smithy, at, face, 0.6, SLOPE) {
                    break;
                }
            }
            // The chapel behind the market, on the higher ground of the two ways.
            let chapel: House = ("chapel", [2, 4, 2], Style::Castle, None, false);
            'chapel: for more in [6.0, 12.0, 20.0] {
                for turn in [0.0, 0.5, -0.5, 1.0, -1.0] {
                    let to = out.rotate(DVec2::from_angle(turn));
                    let at = green + to * (half + more + 8.0);
                    if self.house(chapel, at, yaw_of(-to), 1.5, SLOPE) {
                        break 'chapel;
                    }
                }
            }
        } else {
            let well: House = ("well", [1, 1, 1], Style::Stone, None, false);
            for &spot in &spots {
                let (p, out, face) = look(spot);
                if self.house(well, p + out * (width * 0.5 + 3.4), face, 0.5, 0.8) {
                    break;
                }
            }
        }
        let far = |q: DVec2| q.distance(middle) / reach;
        // Lanes off the street, first one side and then the other.
        let lanes = [0, 1, 2][size.min(2)] + if big { 2 } else { 0 };
        let mut ways = Vec::new();
        for k in 0..lanes {
            let s = here + (k as f64 / lanes.max(1) as f64 - 0.45) * reach * 1.3;
            let s = s + self.rng.range(-6.0, 6.0);
            let (from, d) = along(&main, s.clamp(4.0, length(&main) - 4.0));
            let side = if k % 2 == 0 { -side } else { side };
            let out = DVec2::new(-d.y, d.x) * side;
            let heading = yaw_of(out) + self.rng.range(-0.4, 0.4);
            let long = self.rng.range(0.42, 0.68) * reach;
            let way = self.walk(from, heading, long, 1.0);
            if way.len() > 2 {
                self.road(if big { "track" } else { "path" }, &way);
                ways.push(ease(&way));
            }
        }
        let first = self.plan.lots.len();
        self.rows(&main, width, first + most * 3 / 5, &far);
        for way in &ways {
            let w = if big { 3.4 } else { 1.6 };
            let share = (most - most * 3 / 5) / ways.len().max(1) + 1;
            let so_far = self.plan.lots.len();
            self.rows(way, w, so_far + share, &|q| far(q).max(0.45));
        }
        self.barns(middle, reach, if big { 3 } else { 2 });
        if self.kind == Kind::Village {
            self.windmill(middle, reach);
        }
        self.fronts(0);
        self.yards(first, if big { 45 } else { 65 });
        if big {
            self.lamps(&main, width, 15.0);
        }
        for end in [0.0, length(&main)] {
            let (p, d) = along(&main, end);
            let at = p + DVec2::new(-d.y, d.x) * (width * 0.5 + 0.7);
            self.stand(KitPiece::new("signpost", Style::Timber), at, yaw_of(d));
            // The road goes on to the next place, as a track or a path.
            let on = if end > 0.0 { d } else { -d };
            let way = self.walk(p, yaw_of(on), 56.0, 1.0);
            self.road(if big { "track" } else { "path" }, &way);
        }
        self.trees(most * 2, middle, 8.0, reach);
        self.trees(most * 3, middle, reach * 0.9, reach * 1.35);
    }

    /// Barns out toward the edge, each with a cart and hay by it.
    fn barns(&mut self, middle: DVec2, reach: f64, n: usize) {
        let mut built = 0;
        for _ in 0..n * 14 {
            if built == n {
                break;
            }
            let a = self.rng.range(0.0, TAU);
            let mid = middle + facing(a) * reach * self.rng.range(0.6, 0.95);
            let face = yaw_of(middle - mid) + self.rng.range(-0.5, 0.5);
            let cover = self.look.roofs[usize::from(self.look.roofs[0] == Cover::Slate)];
            let barn: House = ("barn", [2, 3, 2], Style::Timber, Some(cover), false);
            if !self.house(barn, mid, face, 2.0, SLOPE) {
                continue;
            }
            built += 1;
            for (key, x, z) in [("hay", 5.4, 2.0), ("cart", -5.8, 3.5), ("hay", 5.5, -0.4)] {
                let at = mid + turn(face, DVec2::new(x, z));
                if !self.plan.taken.iter().any(|t| t.holds(at, 0.8)) {
                    let askew = self.rng.range(-0.4, 0.4);
                    self.stand(
                        KitPiece::new(key, Style::Timber),
                        at,
                        face + FRAC_PI_2 + askew,
                    );
                }
            }
        }
    }

    /// A windmill on the highest ground at the village's edge, where the wind is, its sails
    /// toward the houses.
    fn windmill(&mut self, middle: DVec2, reach: f64) {
        let mut spots: Vec<(f64, DVec2)> = Vec::new();
        for k in 0..36 {
            let a = TAU * k as f64 / 36.0 + self.rng.range(0.0, 0.1);
            let p = middle + facing(a) * reach * self.rng.range(0.72, 1.12);
            if let Some(y) = (self.ground)(p) {
                spots.push((y, p));
            }
        }
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        let style = if self.look.stone > 50 {
            Style::Stone
        } else {
            Style::Timber
        };
        let mill: House = (
            "windmill",
            [2, 2, 3],
            style,
            Some(self.look.roofs[0]),
            false,
        );
        for (_, p) in spots {
            let face = yaw_of(middle - p) + self.rng.range(-0.3, 0.3);
            if self.house(mill, p, face, 5.0, SLOPE) {
                break;
            }
        }
    }

    /// The corners of a ring of walls about `middle`, `r` meters out, with a gate toward each
    /// of `gates`: (corner, whether a gate follows it).
    fn ring(&mut self, middle: DVec2, r: f64, gates: &[f64]) -> Vec<(DVec2, bool)> {
        // Half a gate's stretch of wall, tower to tower.
        let flank = (GATE * 0.5 + 6.0).min(r * 0.62);
        let open = (flank / r).atan();
        let mut out = Vec::new();
        for (i, &g) in gates.iter().enumerate() {
            let across = facing(g + FRAC_PI_2);
            out.push((middle + facing(g) * r - across * flank, true));
            out.push((middle + facing(g) * r + across * flank, false));
            let next = gates[(i + 1) % gates.len()] + if i + 1 == gates.len() { TAU } else { 0.0 };
            let arc = next - g - 2.0 * open;
            let n = ((arc * r / 24.0).round() as i32).max(2);
            for k in 1..n {
                let a = g + open + arc * (k as f64 + self.rng.range(-0.16, 0.16)) / n as f64;
                out.push((middle + facing(a) * r * self.rng.range(0.92, 1.1), false));
            }
        }
        out
    }

    /// Builds the ring: a tower at every corner, walls between them that step down with the
    /// ground, a gatehouse in every gate's stretch.
    fn walls(&mut self, ring: &[(DVec2, bool)], middle: DVec2) {
        for (i, &(a, gate)) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()].0;
            self.tower(a, middle);
            if !gate {
                self.curtain(a, b, middle, 2.1, 2.1);
                continue;
            }
            let mid = (a + b) * 0.5;
            let along = (b - a).normalize_or_zero();
            let mut out = yaw_of(DVec2::new(along.y, -along.x));
            if facing(out).dot(mid - middle) < 0.0 {
                out += PI;
            }
            let rect = Rect {
                mid,
                half: DVec2::new(GATE * 0.5, 4.0),
                yaw: out,
            };
            // The gate stands at the road's height.
            if let Some(at) = self.on_ground(mid) {
                let low = self.lie(&rect).map_or(at.y, |l| l.0);
                let gatehouse = KitPiece::new("gatehouse", Style::Castle).cover(Cover::Slate);
                self.plan.loose.push((gatehouse, turned(at, out)));
                if at.y - low > LEVEL_ENOUGH {
                    let foot = [GATE as f32 - 0.6, (at.y - low + 0.4) as f32, 7.2];
                    self.plan.loose.push((
                        KitPiece::new("footing", Style::Stone).sized(foot),
                        turned(at - DVec3::Y * 0.02, out),
                    ));
                }
            }
            self.plan.taken.push(rect);
            let half = along * (GATE * 0.5 - 0.6);
            self.curtain(a, mid - half, middle, 2.1, 0.0);
            self.curtain(mid + half, b, middle, 0.0, 2.1);
        }
    }

    fn tower(&mut self, at: DVec2, middle: DVec2) {
        let wide = self.rng.range(5.6, 6.8);
        let rect = Rect {
            mid: at,
            half: DVec2::splat(wide * 0.5),
            yaw: yaw_of(middle - at),
        };
        let Some((low, high)) = self.lie(&rect) else {
            return;
        };
        let spire = self.rng.chance(35);
        let tall = 11.5 + self.rng.range(0.0, 2.2) + if spire { 1.0 } else { 0.0 };
        let piece = KitPiece::new("tower", Style::Castle)
            .cover(Cover::Slate)
            .sized([wide as f32, tall as f32, 0.0])
            .flags(if spire { castle::SPIRE } else { 0 })
            .seed(self.rng.below(97));
        // Its door is on the court's side, at the height of the ground there.
        let door = (self.ground)(rect.point(0.0, 1.0)).unwrap_or(high);
        let y = door.max(high - 0.6);
        self.plan
            .loose
            .push((piece, turned(DVec3::new(at.x, y, at.y), rect.yaw)));
        if y - low > 0.15 {
            let foot = [wide as f32 - 0.5, (y - low + 0.4) as f32, wide as f32 - 0.5];
            self.plan.loose.push((
                KitPiece::new("footing", Style::Stone).sized(foot),
                turned(DVec3::new(at.x, y + 0.02, at.y), rect.yaw),
            ));
        }
        self.plan.taken.push(rect);
    }

    /// A wall from `a` to `b`, `in_a` and `in_b` meters short of them (its towers' faces):
    /// one run on level ground, several on a slope, each a step above the last.
    fn curtain(&mut self, a: DVec2, b: DVec2, middle: DVec2, in_a: f64, in_b: f64) {
        let d = (b - a).normalize_or_zero();
        let (a, b) = (a + d * in_a, b - d * in_b);
        let len = (b - a).dot(d);
        if len < 0.8 {
            return;
        }
        let mut yaw = yaw_of(DVec2::new(d.y, -d.x));
        if facing(yaw).dot((a + b) * 0.5 - middle) < 0.0 {
            yaw += PI;
        }
        let stretch = |s: f64, t: f64| Rect {
            mid: a + d * (s + t) * 0.5,
            half: DVec2::new((t - s) * 0.5, CURTAIN * 0.5),
            yaw,
        };
        let Some((low, high)) = self.lie(&stretch(0.0, len)) else {
            return;
        };
        let runs = (((high - low) / 1.6).ceil().max(1.0)).min((len / 4.0).floor().max(1.0));
        let step = len / runs;
        for k in 0..runs as usize {
            let (s, t) = (k as f64 * step, (k + 1) as f64 * step);
            let Some((low, high)) = self.lie(&stretch(s, t)) else {
                continue;
            };
            let y = ((low + high) * 0.5).min(low + FOUNDATION);
            let mid = a + d * (s + t) * 0.5;
            let wall = KitPiece::new("curtain", Style::Castle)
                .sized([(step + 0.02) as f32, 0.0, 0.0])
                .seed(self.rng.below(97));
            self.plan
                .loose
                .push((wall, turned(DVec3::new(mid.x, y, mid.y), yaw)));
        }
        self.plan.taken.push(stretch(0.0, len));
    }

    fn castle(&mut self, size: usize, middle: DVec2, yaw: f64) {
        let r = self.kind.reach(size);
        let ring = self.ring(middle, r, &[yaw]);
        self.walls(&ring, middle);
        let gate = facing(yaw);
        // The keep at the back of the court, looking at the gate.
        let storeys = 3 + (size > 1) as i32;
        let keep: House = ("keep", [3, 3, storeys], Style::Castle, None, false);
        let mut before = None;
        for back in [0.5, 0.42, 0.34, 0.25] {
            let at = middle - gate * r * back + facing(yaw + FRAC_PI_2) * self.rng.range(-3.0, 3.0);
            if self.house(keep, at, yaw, 2.4, 3.0) {
                before = Some(at + gate * 8.8);
                break;
            }
        }
        // The way in, from outside the gate to the keep's door.
        let mut way = vec![middle + gate * (r + 7.0), middle + gate * (r - 9.0)];
        let door = before.unwrap_or(middle);
        way.push((way[1] + door) * 0.5 + facing(yaw + FRAC_PI_2) * self.rng.range(-2.0, 2.0));
        way.push(door);
        self.road("street", &way);
        let out = self.walk(way[0], yaw, 46.0, 1.0);
        self.road("track", &out);
        let well: House = ("well", [1, 1, 1], Style::Stone, None, false);
        let side = if self.rng.chance(50) { 1.0 } else { -1.0 };
        let court = middle + gate * r * 0.12;
        for off in [7.0, -7.0, 9.5, -9.5] {
            if self.house(
                well,
                court + facing(yaw + FRAC_PI_2) * off * side,
                yaw,
                1.0,
                1.0,
            ) {
                break;
            }
        }
        // Along the inside of the walls: what a garrison and a household need.
        let slate = Some(Cover::Slate);
        let stone = Style::Stone;
        let mut wants: Vec<House> = vec![
            ("house", [4, 2, 2], stone, slate, true),
            ("chapel", [2, 4, 2], Style::Castle, None, false),
            (
                "barn",
                [3, 2, 1],
                Style::Timber,
                Some(Cover::Shingle),
                false,
            ),
            ("house", [3, 2, 2], stone, slate, false),
            ("smithy", [2, 2, 1], stone, slate, false),
            (
                "house",
                [2, 2, 2],
                Style::Timber,
                Some(self.look.roofs[0]),
                false,
            ),
            ("house", [2, 2, 1], stone, Some(self.look.roofs[0]), false),
        ];
        if size == 0 {
            wants.truncate(5);
        }
        let n = ring.len();
        for house in wants {
            let Some(wide) = footprint(house.0, house.1) else {
                continue;
            };
            'edges: for k in 0..n * 3 {
                // Longer stretches first come round first.
                let i = (k * 5 + self.rng.below(2) as usize) % n;
                let ((a, gate), (b, _)) = (ring[i], ring[(i + 1) % n]);
                if gate {
                    continue;
                }
                let d = (b - a).normalize_or_zero();
                let mut inward = DVec2::new(d.y, -d.x);
                if inward.dot(middle - a) < 0.0 {
                    inward = -inward;
                }
                for t in [0.5, 0.36, 0.64] {
                    let at = a
                        + (b - a) * t
                        + inward * (CURTAIN * 0.5 + 0.5 + k as f64 / n as f64)
                        + inward * wide.y * 0.5;
                    if self.house(house, at, yaw_of(inward), 0.45, SLOPE) {
                        break 'edges;
                    }
                }
            }
        }
        // Watch fires either side of the gate, stores by the walls, a tree in the court.
        let across = facing(yaw + FRAC_PI_2);
        for s in [-1.0, 1.0] {
            let at = middle + gate * (r - 7.5) + across * s * 4.4;
            self.stand(KitPiece::new("brazier", Style::Timber), at, yaw);
            let at = middle + gate * (r + 6.0) + across * s * 3.9;
            self.stand(KitPiece::new("lamp", Style::Timber), at, yaw);
        }
        for (key, n) in [("cart", 2), ("hay", 3), ("barrel", 5), ("crate", 5)] {
            for _ in 0..n {
                for _ in 0..12 {
                    let a = self.rng.range(0.0, TAU);
                    let p = middle + facing(a) * r * self.rng.range(0.35, 0.8);
                    let room = Rect {
                        mid: p,
                        half: DVec2::splat(if key == "cart" { 1.5 } else { 0.7 }),
                        yaw: a,
                    };
                    if self.free(&room, 0.2) {
                        self.plan.taken.push(room);
                        self.stand(KitPiece::new(key, Style::Timber), p, a);
                        break;
                    }
                }
            }
        }
        self.trees(3, middle, 4.0, r * 0.6);
        self.trees(34, middle, r + 9.0, r * 1.9);
    }

    fn town(&mut self, size: usize, middle: DVec2, yaw: f64) {
        let (r, most) = (self.kind.reach(size), self.kind.houses(size));
        // The far gate is not quite opposite: the main street bends at the market.
        let far_gate = yaw + PI + self.rng.range(-0.45, 0.45);
        let ring = self.ring(middle, r, &[yaw, far_gate]);
        self.walls(&ring, middle);
        let bend = middle + facing(yaw + FRAC_PI_2) * self.rng.range(-7.0, 7.0);
        let ends = [
            middle + facing(yaw) * (r + 7.0),
            middle + facing(yaw) * (r - 9.0),
            bend,
            middle + facing(far_gate) * (r - 9.0),
            middle + facing(far_gate) * (r + 7.0),
        ];
        self.road("street", &ends);
        let main = ease(&ends);
        for (from, heading) in [(ends[0], yaw), (ends[4], far_gate)] {
            let way = self.walk(from, heading, 48.0, 1.0);
            self.road("track", &way);
        }
        let here = nearest(&main, bend);
        let (p, d) = along(&main, here);
        let side = if self.rng.chance(50) { 1.0 } else { -1.0 };
        let out = DVec2::new(-d.y, d.x) * side;
        let market: House = ("market", [4, 3, 1], Style::Stone, None, false);
        let green = p + out * (2.6 + 6.0);
        self.house(market, green, yaw_of(-out), 0.4, 1.4);
        // Round the market: the inn, the chapel, and the keep by the far wall.
        let inn: House = ("inn", [4, 3, 2], Style::Timber, Some(self.cover()), false);
        let chapel: House = ("chapel", [2, 4, 2], Style::Castle, None, false);
        // (Over the street from the market; on a hillside the nearest spot that will take it,
        // or a smaller house.)
        'inn: for (wide, deep, slope) in [(4, 3, SLOPE), (3, 2, SLOPE), (3, 2, 3.0), (4, 3, 3.0)] {
            let inn: House = ("inn", [wide, deep, 2], inn.2, inn.3, inn.4);
            for off in [0.0, 7.0, -7.0, 14.0, -14.0, 21.0, -21.0, 28.0, -28.0] {
                let (p, d) = along(&main, here + off);
                let out = DVec2::new(-d.y, d.x) * side;
                // (Further back there is room for a flight of steps down to the street.)
                for (way, back) in [(-1.0, 1.2), (1.0, 1.2), (-1.0, 3.6), (1.0, 3.6)] {
                    let at = p + out * way * (2.3 + back + deep as f64 * CELL * 0.5);
                    if self.house(inn, at, yaw_of(-out * way), 0.4, slope) {
                        break 'inn;
                    }
                }
            }
        }
        for off in [0.0, 5.0, -5.0, 9.0] {
            let at = green + out * (6.0 + 1.6 + 8.0) + d * off;
            if self.house(chapel, at, yaw_of(-out), 0.8, SLOPE) {
                break;
            }
        }
        let keep: House = ("keep", [3, 3, 4], Style::Castle, None, false);
        'keep: for slope in [3.0, 5.0] {
            for turn in [0.0, 0.35, -0.35, 0.7, -0.7, 1.1, -1.1, 2.0, -2.0, 2.6] {
                for away in [0.66, 0.56, 0.46] {
                    let to = (-out).rotate(DVec2::from_angle(turn));
                    if self.house(keep, middle + to * r * away, yaw_of(-to), 2.6, slope) {
                        break 'keep;
                    }
                }
            }
        }
        // Lanes from the main street round toward the walls, joined by one along them.
        let mut ways = Vec::new();
        for k in 0..4 + size {
            let s = length(&main) * (0.2 + 0.6 * k as f64 / (3 + size) as f64);
            let (from, d) = along(&main, s + self.rng.range(-3.0, 3.0));
            let side = if k % 2 == 0 { side } else { -side };
            let heading = yaw_of(DVec2::new(-d.y, d.x) * side) + self.rng.range(-0.25, 0.25);
            let way = self.walk(from, heading, r * 0.62, 0.6);
            let way: Vec<DVec2> = way
                .into_iter()
                .take_while(|q| q.distance(middle) < r - 9.0)
                .collect();
            if way.len() > 2 {
                self.road("path", &way);
                ways.push(ease(&way));
            }
        }
        let far = |q: DVec2| q.distance(middle) / r;
        let inside = main.clone();
        let first = self.plan.lots.len();
        if self.look.parts.is_empty() {
            self.rows(&inside, 4.6, first + most * 3 / 5, &far);
            for way in &ways {
                let share = (most - most * 3 / 5) / ways.len().max(1) + 2;
                let so_far = self.plan.lots.len();
                self.rows(way, 1.6, so_far + share, &far);
            }
        } else {
            self.closed_rows(&main, &ways, middle, r);
        }
        self.lamps(&main, 4.6, 13.0);
        self.yards(first, 12);
        self.infill(&ring, middle, r);
        let within = self.plan.lots.len();
        // Outside the walls: a few farms.
        self.kind = Kind::Hamlet;
        self.barns(middle, r * 1.55, 2);
        self.yards(within, 90);
        self.trees(10, middle, 6.0, r * 0.85);
        self.trees(70, middle, r + 10.0, r * 1.75);
    }
}

// ---------------------------------------------------------------------------- the ground plan

fn turn(yaw: f64, p: DVec2) -> DVec2 {
    let (s, c) = yaw.sin_cos();
    DVec2::new(c, -s) * p.x + DVec2::new(s, c) * p.y
}

fn lot_yaw(lot: &Lot) -> f64 {
    let f = lot.at.rotation * Vec3::Z;
    (f.x as f64).atan2(f.z as f64)
}

/// The box a lot stands on.
fn lot_rect(lot: &Lot) -> Rect {
    let yaw = lot_yaw(lot);
    Rect {
        mid: flat(lot.at.translation) + turn(yaw, lot.wide * 0.5),
        half: lot.wide * 0.5,
        yaw,
    }
}

fn footprint(key: &str, size: [i32; 3]) -> Option<DVec2> {
    let bp = blueprints::find(key)?;
    let [w, d, _] = if bp.sized { size } else { bp.size };
    Some(DVec2::new(w as f64, d as f64) * CELL)
}

/// How far a blueprint's door is from the middle of its front (`None`: it has none).
fn door_of(key: &str, size: [i32; 3]) -> Option<f64> {
    if matches!(key, "market" | "well" | "farm" | "gate" | "watchtower") {
        return None;
    }
    let wide = footprint(key, size)?.x;
    let bays = (wide / CELL).round() as i32;
    Some(((bays / 2) as f64 + 0.5) * CELL - wide * 0.5)
}

fn length(way: &[DVec2]) -> f64 {
    way.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point `s` meters along a way, and which way it goes there.
fn along(way: &[DVec2], s: f64) -> (DVec2, DVec2) {
    let mut left = s.max(0.0);
    for w in way.windows(2) {
        let (d, len) = (w[1] - w[0], w[0].distance(w[1]));
        if len > 1e-6 && left <= len {
            return (w[0] + d * (left / len), d / len);
        }
        left -= len;
    }
    let n = way.len();
    let d = if n > 1 {
        (way[n - 1] - way[n - 2]).normalize_or(DVec2::Y)
    } else {
        DVec2::Y
    };
    (way.last().copied().unwrap_or_default(), d)
}

/// How far along a way comes nearest to `p`.
fn nearest(way: &[DVec2], p: DVec2) -> f64 {
    let n = length(way).ceil() as usize;
    (0..=n)
        .map(|s| s as f64)
        .min_by(|a, b| {
            let d = |s: f64| along(way, s).0.distance(p);
            d(*a).total_cmp(&d(*b))
        })
        .unwrap_or_default()
}

/// A way with its corners eased into bends, a point every 4 m or so.
fn ease(way: &[DVec2]) -> Vec<DVec2> {
    let n = way.len();
    if n < 3 {
        return way.to_vec();
    }
    let at = |i: isize| way[i.clamp(0, n as isize - 1) as usize];
    let mut out = vec![way[0]];
    for i in 0..n as isize - 1 {
        let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        let k = (b.distance(c) / 4.0).ceil().max(1.0) as usize;
        for j in 1..=k {
            let t = j as f64 / k as f64;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                (b * 2.0
                    + (c - a) * t
                    + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
                    + (b * 3.0 - a - c * 3.0 + d) * t3)
                    * 0.5,
            );
        }
    }
    out
}

// ---------------------------------------------------------------------------------- the scene

/// Everything drawn that a place could stand on or run into: what is in the scene. Not plants,
/// which are looked through, nor what a module draws beside the scene: the woods a landscape
/// grows are crowns meters over the ground.
fn stands(world: &mut World) -> Vec<Drawn> {
    let plants = plants(world);
    let mut all = town_dress::drawn(world);
    let ours = |e: Entity| {
        let mut top = Some(e);
        while let Some(e) = top {
            if world.get::<crate::scene_ops::InScene>(e).is_some() {
                return true;
            }
            top = world.get::<ChildOf>(e).map(|c| c.parent());
        }
        false
    };
    all.retain(|f| !plants.contains(&f.e) && ours(f.e));
    all
}

/// How high the ground is at `p`, from the meshes and the landscape there: `None` over water
/// and where something is built.
fn feel(world: &mut World, p: DVec2, near: f64, stands: &[Drawn]) -> Option<f64> {
    let (of, y) = topmost(world, p, near, stands)?;
    if let Some(e) = of {
        let mut top = e;
        while let Some(c) = world.get::<ChildOf>(top) {
            top = c.parent();
        }
        let named = |n: &str| {
            crate::kit::from_name(n).is_some() || crate::town_lines::from_name(n).is_some()
        };
        if world.get::<engine::world::Room>(top).is_some()
            || world.get::<crate::models::Model>(top).is_some()
            || world.get::<Name>(top).is_some_and(|n| named(n.as_str()))
        {
            return None;
        }
    }
    dry(world, p, y).then_some(y)
}

/// What is highest at `p` out of `stands` and the landscape, and how high: `None` where there
/// is nothing.
fn topmost(world: &World, p: DVec2, near: f64, stands: &[Drawn]) -> Option<(Option<Entity>, f64)> {
    let from = DVec3::new(p.x, near + 80.0, p.y);
    let meshes = world.get_resource::<Assets<Mesh>>();
    let mesh = stands
        .iter()
        .filter(|s| p.cmpge(flat(s.low)).all() && p.cmple(flat(s.high)).all())
        .filter_map(|s| {
            // (As it is now: a place is felt for while the scene goes on being edited.)
            let e = world.get_entity(s.e).ok()?;
            let mesh = meshes?.get(e.get::<ResolvedMesh>()?.mesh)?;
            let d = crate::picking::ray_mesh(e.get()?, mesh, from, Vec3::NEG_Y)?;
            Some((s.e, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    // (Asked for its height: a ray through a landscape is marched, a thousand times dearer.)
    let land = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.height(from));
    match (mesh, land) {
        (Some((_, m)), Some(l)) if l >= from.y - m => Some((None, l)),
        (Some((e, m)), _) => Some((Some(e), from.y - m)),
        (None, l) => l.map(|l| (None, l)),
    }
}

/// Whether no water stands over the ground at `p`, `y` high.
fn dry(world: &mut World, p: DVec2, y: f64) -> bool {
    !town::water_level(world, DVec3::new(p.x, y, p.y)).is_some_and(|w| w > y - 0.2)
}

fn plants(world: &mut World) -> HashSet<Entity> {
    let mut q = world.query_filtered::<Entity, With<engine_foliage::Plant>>();
    let mut out: HashSet<Entity> = q.iter(world).collect();
    let mut stack: Vec<Entity> = out.iter().copied().collect();
    while let Some(e) = stack.pop() {
        for c in world.get::<Children>(e).into_iter().flat_map(|c| c.iter()) {
            if out.insert(c) {
                stack.push(c);
            }
        }
    }
    out
}

/// Where a click puts the middle for a cursor on `hit`: on the 4 m grid, so that the ghost
/// holds still while the cursor wanders.
fn snapped(hit: DVec3) -> DVec3 {
    DVec3::new(
        (hit.x / CELL).round() * CELL,
        hit.y,
        (hit.z / CELL).round() * CELL,
    )
}

/// The ground as [`feel`] finds it, between the points of a lattice each felt once.
pub fn felt_ground<'a>(
    world: &'a mut World,
    felt: &'a mut HashMap<(i64, i64), Option<f64>>,
    near: f64,
) -> impl FnMut(DVec2) -> Option<f64> + 'a {
    let mut found = None;
    between(felt, move |p| {
        let stands = found.get_or_insert_with(|| stands(world));
        feel(world, p, near, stands)
    })
}

/// Everything drawn that one could stand on beside a house, for [`felt_beside`]: what is in the
/// scene but houses and what is on them.
pub fn but_houses(world: &mut World) -> Vec<Drawn> {
    let mut all = stands(world);
    all.retain(|s| {
        let mut own = Some(s.e);
        while let Some(e) = own {
            let house = world.get::<KitPiece>(e).is_some_and(|p| p.piece == "house");
            if house {
                return false;
            }
            own = world.get::<ChildOf>(e).map(|c| c.parent());
        }
        true
    });
    all
}

/// What one stands on beside the house at `at`, under its eaves too: the ground, a road, paving
/// or a deck, whatever is highest there out of `all` ([`but_houses`]). In a scene with nothing
/// under the house it is the level the house stands on.
pub fn felt_beside<'a>(
    world: &'a mut World,
    all: &'a [Drawn],
    felt: &'a mut HashMap<(i64, i64), Option<f64>>,
    at: DVec3,
) -> impl FnMut(DVec2) -> Option<f64> + 'a {
    let nothing =
        town::water_level(world, at).is_none() && topmost(world, flat(at), at.y, all).is_none();
    between(felt, move |p| {
        if nothing {
            return Some(at.y);
        }
        let (_, y) = topmost(world, p, at.y, all)?;
        dry(world, p, y).then_some(y)
    })
}

/// A height between the points of a lattice, each of them `feel`t once.
fn between<'a>(
    felt: &'a mut HashMap<(i64, i64), Option<f64>>,
    mut feel: impl FnMut(DVec2) -> Option<f64> + 'a,
) -> impl FnMut(DVec2) -> Option<f64> + 'a {
    let mut lattice = move |i: i64, j: i64| -> Option<f64> {
        *felt
            .entry((i, j))
            .or_insert_with(|| feel(DVec2::new(i as f64, j as f64) * FEEL))
    };
    move |p: DVec2| {
        let q = p / FEEL;
        let (i, j) = (q.x.floor(), q.y.floor());
        let (u, v) = (q.x - i, q.y - j);
        let (i, j) = (i as i64, j as i64);
        let a = lattice(i, j)? * (1.0 - u) + lattice(i + 1, j)? * u;
        let b = lattice(i, j + 1)? * (1.0 - u) + lattice(i + 1, j + 1)? * u;
        Some(a * (1.0 - v) + b * v)
    }
}

/// The plan under the cursor, laid out again when the cursor, the dice or the pick changed.
pub fn plan_at<'a>(
    world: &mut World,
    tool: &'a mut Settle,
    turns: u8,
    hit: DVec3,
) -> Option<&'a Plan> {
    let kind = tool.kind?;
    let at = snapped(hit);
    let key = format!(
        "settle:{kind:?}:{}:{}:{}:{}:{turns}:{}:{}",
        tool.size, tool.roll, tool.parts, tool.rooms, at.x, at.z
    );
    if tool.plan.as_ref().is_none_or(|(k, _)| *k != key) {
        // (A fishing village where there is no water brings its own.)
        let flood = (kind == Kind::Harbour && town::water_level(world, at).is_none())
            .then_some(at.y - STEP_BACK);
        let mut felt = felt_ground(world, &mut tool.felt, at.y);
        let mut ground = |p: DVec2| felt(p).filter(|y| flood.is_none_or(|w| *y > w + 0.2));
        let yaw = turns as f64 * FRAC_PI_2;
        let parts = if tool.rooms && kind != Kind::Quarter {
            ""
        } else {
            &tool.parts
        };
        let mut plan = lay_out(
            kind,
            tool.size,
            flat(at),
            yaw,
            tool.roll,
            parts,
            &mut ground,
        );
        drop(ground);
        drop(felt);
        if let Some(level) = flood.or_else(|| town::water_level(world, at)) {
            plan.launch(level);
        }
        plan.flood = flood;
        tool.plan = Some((key, plan));
    }
    tool.hover = Some(at);
    tool.plan.as_ref().map(|(_, p)| p)
}

impl Plan {
    /// Puts what is on the water with the rest, the water `level` high.
    fn launch(&mut self, level: f64) {
        for (piece, mut at) in self.afloat.drain(..) {
            at.translation.y += level;
            self.loose.push((piece, at));
        }
    }

    /// Whether the ground has room for the place at all: some of its houses, and what it is
    /// nothing without.
    fn fits(&self, kind: Kind, size: usize) -> bool {
        let lot = |key: &str| self.lots.iter().any(|l| l.key == key);
        let loose = |key: &str| self.loose.iter().filter(|(p, _)| p.piece == key).count();
        let heart = match kind {
            Kind::Castle => lot("keep"),
            Kind::Farmstead => lot("house") && lot("barn"),
            Kind::Abbey => lot("church") && loose("cloister") > 0,
            Kind::Camp => loose("campfire") > 0 && loose("tent") > 2,
            Kind::Harbour => self.sea,
            _ => true,
        };
        heart && self.homes() * 4 >= kind.houses(size)
    }

    /// What the ground does to the place, when it is steep or wet enough to matter.
    pub fn told(&self, kind: Kind, size: usize) -> Option<String> {
        let (n, of) = (self.homes(), kind.houses(size));
        if kind == Kind::Harbour && !self.sea {
            Some("No shore near here: hold it where land runs down to open water".into())
        } else if !self.fits(kind, size) {
            let label = kind.label().to_lowercase();
            Some(format!(
                "Too steep or wet here for a {label}: try flatter ground or a smaller one"
            ))
        } else if n * 4 < of * 3 {
            Some(format!(
                "Room for {n} of {of} houses here: flatter ground holds more"
            ))
        } else if self.flood.is_some() {
            Some("There is no water here: the click lets the sea in, up to this shore".into())
        } else {
            None
        }
    }
}

/// What the ghost shows: each house as its floor and its roof, the walls, towers and roads.
pub fn ghost(tool: &Settle) -> Option<(Vec<(KitPiece, Transform)>, String)> {
    let (key, plan) = tool.plan.as_ref()?;
    let mut out = Vec::new();
    for lot in &plan.lots {
        let f = (lot.at.translation, lot.at.rotation.as_dquat());
        let mid = DVec3::new(lot.wide.x * 0.5, 0.0, lot.wide.y * 0.5);
        let (w, d) = (lot.wide.x as f32, lot.wide.y as f32);
        let mut add = |piece: KitPiece, at: DVec3, yaw: f64| {
            out.push((piece, town::to_world(f, turned(at, yaw))));
        };
        if matches!(lot.key, "market" | "well") {
            add(
                KitPiece::new("floor", Style::Castle).sized([w, 0.0, d]),
                mid,
                0.0,
            );
            continue;
        }
        let storeys = blueprints::find(lot.key).map_or(lot.size[2], |b| {
            if b.sized { lot.size[2] } else { b.size[2] }
        });
        let top = match &lot.made {
            Some(made) => made.size().y as f64,
            None => storeys as f64 * LEVEL,
        };
        add(
            KitPiece::new("footing", Style::Stone).sized([w - 0.4, top as f32, d - 0.4]),
            mid + DVec3::Y * top,
            0.0,
        );
        if lot.key != "keep" {
            let (long, span, yaw) = if w >= d {
                (w, d, 0.0)
            } else {
                (d, w, FRAC_PI_2)
            };
            let roof = KitPiece::new("roof", lot.style)
                .cover(lot.cover.unwrap_or(lot.style.cover()))
                .sized([long, 0.0, span])
                .level(storeys);
            add(roof, mid + DVec3::Y * top, yaw);
        }
    }
    for (piece, at) in &plan.loose {
        if piece.piece == "house" {
            // (As its walls' bulk under a roof: a quarter of them is a lot to make for a look.)
            let (size, storeys) = (piece.size(), (piece.size[1] as f64 / LEVEL).round() as i32);
            let top = Transform {
                translation: at.translation + DVec3::Y * size.y as f64,
                ..*at
            };
            let walls = [size.x - 0.2, size.y, size.z - 0.4];
            out.push((KitPiece::new("footing", Style::Stone).sized(walls), top));
            let roof = KitPiece::new("roof", Style::Timber)
                .cover(Cover::Slate)
                .sized([size.x, 0.0, size.z])
                .level(storeys);
            out.push((roof, top));
            continue;
        }
        if matches!(
            piece.piece.as_str(),
            "curtain"
                | "tower"
                | "gatehouse"
                | "cloister"
                | "half"
                | "palisade"
                | "tent"
                | "pavilion"
                | "watch_tower"
                | "pile_walk"
                | "fishing_boat"
                | "barge"
                | "houseboat"
        ) {
            out.push((piece.clone(), *at));
        }
    }
    out.extend(roads(plan));
    if let Some(level) = plan.flood {
        // (How far the sea will come in: a sheet as wide as the bay in view, and the land
        // itself hides what of it stays dry.)
        let sheet = KitPiece::new("garden_bed", Style::Timber).sized([260.0, 0.25, 260.0]);
        let at = DVec3::new(plan.middle.x, level - 0.2, plan.middle.y);
        out.push((sheet, Transform::from_translation(at)));
    }
    Some((out, key.clone()))
}

/// Its roads as beds of soil, a stretch a piece.
fn roads(plan: &Plan) -> Vec<(KitPiece, Transform)> {
    let mut out = Vec::new();
    for (kind, pts) in &plan.roads {
        let wide = crate::town_lines::find(kind).map_or(2.0, |k| k.width);
        for w in pts.windows(2) {
            let d = w[1] - w[0];
            let bed = KitPiece::new("garden_bed", Style::Timber).sized([
                d.length() as f32,
                0.25,
                wide * 0.5,
            ]);
            let yaw = (-d.z).atan2(d.x);
            out.push((bed, turned((w[0] + w[1]) * 0.5, yaw)));
        }
    }
    out
}

/// The grass of a place: turf the sheep keep short among the houses, a meadow with flowers
/// beyond them, worn thin along the walls and the roads and none under either.
pub fn meadow(
    plan: &Plan,
    middle: DVec3,
    ground: &mut dyn FnMut(DVec2) -> Option<f64>,
) -> GrassField {
    const CELL_M: f64 = 1.3;
    let half = plan.reach;
    let turf = GrassStyle {
        height: 0.15,
        blades_per_m2: 620.0,
        width: 0.008,
        clump_height: 0.25,
        bloom: 0.012,
        bloom_length: 0.0,
        bloom_size: 0.016,
        bloom_color: [0.75, 0.74, 0.66],
        ..GrassStyle::meadow()
    };
    let flowers = GrassStyle {
        bloom: 0.05,
        bloom_length: 0.0,
        bloom_size: 0.026,
        bloom_color: [0.72, 0.52, 0.08],
        ..GrassStyle::meadow()
    };
    // Feet wear the ground about a house, not about a hedge.
    let (mut worn, mut beds) = (plan.ways.clone(), Vec::new());
    for (k, r) in plan.taken.iter().enumerate() {
        if plan.planted.contains(&k) {
            beds.push(*r);
        } else {
            worn.push(*r);
        }
    }
    let n = (half * 2.0 / CELL_M).round().max(2.0) as u32;
    let mut field = GrassField::flat(half as f32 * 2.0, half as f32 * 2.0)
        .with_style(turf)
        .sample([n, n], |x, z| {
            let p = plan.middle + DVec2::new(x as f64, z as f64);
            let Some(y) = ground(p) else {
                return (0.0, 0.0, 0.2);
            };
            let near = |list: &[Rect]| list.iter().map(|r| r.away(p)).fold(9.0, f64::min);
            let bare = near(&worn);
            // Thin where feet go, and out to nothing toward the edge of the place.
            let worn = ((bare - 0.5) / 2.2).clamp(0.0, 1.0);
            let edge = ((half - p.distance(plan.middle)) / 9.0).clamp(0.0, 1.0);
            // (On the strand it stops where the sand begins, half way down to the water.)
            let sand = plan
                .strand
                .iter()
                .any(|r| r.holds(p, 0.0) && (p - r.mid).dot(facing(r.yaw)) > -1.0);
            let lush = if bare < 0.5 || near(&beds) < 0.1 || sand {
                0.0
            } else {
                0.35 + 0.65 * worn
            };
            let dry = 0.12 + 0.2 * (1.0 - worn);
            ((y - middle.y) as f32, (lush * edge) as f32, dry as f32)
        });
    // The turf gives way to the meadow a stone's throw from the last wall.
    field.kinds = (0..n * n)
        .map(|k| {
            let at = |i: u32| (i as f64 / (n - 1) as f64 - 0.5) * half * 2.0;
            let p = plan.middle + DVec2::new(at(k % n), at(k / n));
            let near = plan.lots.iter().map(|l| l.near(p)).fold(99.0, f64::min);
            u8::from(near > 13.0)
        })
        .collect();
    field.styles = vec![flowers];
    field
}

/// Puts the plan under the cursor down, as one undo step, and rolls the dice for the next.
/// Returns how many houses it has.
pub fn build(world: &mut World, editor: &mut Editor) -> usize {
    let Some((_, plan)) = editor.build.settle.plan.take() else {
        return 0;
    };
    let Some(kind) = editor.build.settle.kind else {
        return 0;
    };
    let size = editor.build.settle.size;
    if !plan.fits(kind, size) {
        let t = editor::now(world);
        editor.error(t, plan.told(kind, size).unwrap_or_default());
        return 0;
    }
    let mut commands = Vec::new();
    if let Some(level) = plan.flood {
        commands.push(sea(world, DVec3::new(plan.middle.x, level, plan.middle.y)));
    }
    if editor.build.settle.grass {
        let mid = editor.build.settle.hover.unwrap_or_default();
        let mid = DVec3::new(plan.middle.x, mid.y, plan.middle.y);
        let field = {
            let mut felt = felt_ground(world, &mut editor.build.settle.felt, mid.y);
            let dry = |y: &f64| plan.flood.is_none_or(|w| *y > w + 0.2);
            meadow(&plan, mid, &mut |p| felt(p).filter(dry))
        };
        commands.push(grass(world, field, mid));
    }
    for (kind, pts) in &plan.roads {
        if let Some(kind) = crate::town_lines::find(kind) {
            commands.extend(crate::town_lines::lay(world, kind, pts));
        }
    }
    let fallen = editor.build.settle.fallen;
    let (mut houses, mut roots) = (Vec::new(), Vec::new());
    let mut brush = Rng::new(editor.build.settle.roll.wrapping_mul(97) + 5);
    let mut made = 0;
    let plain = plan.loose.iter().all(|(p, _)| p.piece != "house")
        && plan.lots.iter().all(|l| l.made.is_none());
    for lot in &plan.lots {
        if let Some(piece) = &lot.made {
            let f = (lot.at.translation, lot.at.rotation.as_dquat());
            let mid = DVec3::new(lot.wide.x * 0.5, 0.0, lot.wide.y * 0.5);
            let (e, cmd) = town::spawn_kit(world, piece, town::to_world(f, turned(mid, 0.0)), None);
            commands.push(cmd);
            roots.push(e);
            for (piece, at) in under(lot) {
                commands.push(town::spawn_kit(world, &piece, town::to_world(f, at), None).1);
            }
            made += 1;
            continue;
        }
        let mut bp = blueprints::plan(lot.key, lot.size, lot.style, lot.cover, lot.hip);
        // Half the homes were painted since they were built, in colours that keep the peace.
        let quiet = engine_kit::paint::quiet(lot.style);
        // (Beside houses of weathered boards none of that.)
        let home = matches!(lot.key, "cottage" | "house" | "inn") && !quiet.is_empty() && plain;
        if home && brush.chance(50) {
            let scheme =
                engine_kit::paint::SCHEMES[quiet[brush.below(quiet.len() as u32) as usize]];
            for it in &mut bp.items {
                if crate::town_paint::paints(&it.piece.piece) {
                    it.piece.paint = scheme.paint;
                }
            }
        }
        if bp.building.is_none() {
            // (A well: pieces of nobody's.)
            let f = (lot.at.translation, lot.at.rotation.as_dquat());
            for it in bp.items {
                let (e, cmd) = town::spawn_kit(world, &it.piece, town::to_world(f, it.at), None);
                commands.push(cmd);
                roots.push(e);
            }
            continue;
        }
        let lived_in = !matches!(bp.building, Some((_, BuildingUse::Yard)));
        if let Some(b) = put_up(world, &editor.build, lot, bp, fallen, &mut commands) {
            roots.push(b);
            if lived_in {
                houses.push(b);
            }
        }
    }
    for (piece, at) in &plan.loose {
        // (On the walls of ruins nothing hangs any more.)
        let hung = matches!(
            piece.piece.as_str(),
            "wall_things" | "roof_things" | "long_gallery" | "outside_stair"
        );
        if fallen && hung {
            continue;
        }
        let (e, cmd) = town::spawn_kit(world, piece, *at, None);
        commands.push(cmd);
        if piece.piece == "house" {
            roots.push(e);
        }
    }
    // What people leave about their houses, off the neighbours' plots and the roads.
    let clear = |p: DVec3| {
        let p = flat(p);
        !plan.ways.iter().any(|t| t.holds(p, 0.1)) && !plan.taken.iter().any(|t| t.holds(p, 0.15))
    };
    let homes: &[Entity] = if fallen { &[] } else { &houses };
    let (dressed, _) = crate::town_dress::dress_with(world, editor, homes, &clear);
    commands.extend(dressed);
    if fallen {
        for (k, b) in roots.into_iter().enumerate() {
            let how = 0.42 + 0.3 * brush.below(100) as f32 / 100.0;
            let green = 0.6 + 0.4 * brush.below(100) as f32 / 100.0;
            commands.extend(crate::town_ruin::ruin_with(
                world,
                b,
                how,
                green,
                k as u32 + 1,
            ));
        }
    }
    for (species, at, size) in &plan.trees {
        commands.extend(plant(world, species, *at, *size));
    }
    let n = houses.len() + made + plan.homes() - plan.lots.len();
    let t = editor::now(world);
    let label = kind.label().to_lowercase();
    editor.history.record(
        world,
        Command::Group(format!("Build a {label}"), commands),
        t,
    );
    editor.info(
        t,
        format!(
            "Built a {label}: {n} houses, {} roads, {} trees. Every house is a house and every \
             piece a piece. Ctrl+Z takes it all back",
            plan.roads.len(),
            plan.trees.len()
        ),
    );
    let tool = &mut editor.build.settle;
    tool.roll = tool.roll.wrapping_add(1);
    tool.felt.clear();
    n
}

/// What a lot needs under it, in its house's frame.
pub fn under(lot: &Lot) -> Vec<(KitPiece, Transform)> {
    let mut out = Vec::new();
    let mid = lot.wide * 0.5;
    if lot.footing > 0.0 {
        let size = [lot.wide.x as f32, lot.footing as f32, lot.wide.y as f32];
        out.push((
            KitPiece::new("footing", Style::Stone).sized(size),
            Transform::from_xyz(mid.x, -0.02, mid.y),
        ));
    }
    if lot.steps > 0.0
        && let Some(x) = lot.door
    {
        let size = [FLIGHT as f32, lot.steps as f32, 0.0];
        let rail = if lot.steps > 0.75 {
            footing::STEPS_RAIL
        } else {
            0
        };
        out.push((
            KitPiece::new("door_steps", Style::Stone)
                .sized(size)
                .flags(rail)
                .seed((lot.at.translation.x.abs() as u32) % 7),
            Transform::from_xyz(mid.x + x, 0.1, lot.wide.y + 0.18),
        ));
    }
    out
}

/// The sea at `at`, everywhere the land is lower, as a scene entity of its own.
fn sea(world: &mut World, at: DVec3) -> Command {
    let mut components = serde_json::Map::new();
    // (Grey-blue and a little cloudy, as a cold sea is near its shore: over a drowned meadow
    // a clear one looks like a lagoon, and one full of algae like an emerald.)
    let optics = engine_water::WaterOptics::from_constituents(engine_water::WaterConstituents {
        chlorophyll: 0.6,
        cdom_440: 0.08,
        sediment: 1.0,
        sediment_color: [0.55, 0.66, 0.78],
    });
    let body = engine_water::WaterBody::ocean()
        .with_waves(engine_water::WaveSettings::lake(harbour::FETCH))
        .with_optics(optics);
    for (name, value) in [
        (
            "Transform",
            serde_json::to_value(Transform::from_translation(at)),
        ),
        ("WaterBody", serde_json::to_value(&body)),
    ] {
        components.insert(name.into(), value.unwrap_or_default());
    }
    spawned(world, "Sea", components)
}

/// The place's grass as a scene entity of its own.
fn grass(world: &mut World, field: GrassField, at: DVec3) -> Command {
    let mut components = serde_json::Map::new();
    let value = |v: serde_json::Result<serde_json::Value>| v.unwrap_or_default();
    components.insert(
        "Transform".into(),
        value(serde_json::to_value(Transform::from_translation(at))),
    );
    components.insert("GrassField".into(), value(serde_json::to_value(&field)));
    spawned(world, "Meadow", components)
}

/// A new root of the scene made of `components`, and what undoes it.
fn spawned(
    world: &mut World,
    name: &str,
    components: serde_json::Map<String, serde_json::Value>,
) -> Command {
    let doc = engine::core::scene::EntityDoc {
        name: Some(name.into()),
        components,
        children: Vec::new(),
    };
    let e = crate::scene_ops::spawn_doc_tree(world, &doc, None);
    Command::Spawned {
        saved: crate::scene_ops::save_entity(world, e),
        parent: None,
    }
}

/// A living tree at `at`, `size` of full grown, as an undoable part of the scene.
fn plant(world: &mut World, species: &str, at: DVec3, size: f32) -> Option<Command> {
    let e = engine_foliage::api::spawn_plant(world, species, at, size, None)
        .inspect_err(|err| engine::core::log::warn!("settle: {err}"))
        .ok()?;
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation.y = at.y;
    }
    world.entity_mut(e).insert((
        crate::scene_ops::InScene,
        Name::new(town::capitalized(species)),
    ));
    Some(Command::Spawned {
        saved: crate::scene_ops::save_entity(world, e),
        parent: None,
    })
}

/// A small one of `kind` on level ground, for the palette's picture of it: its houses from
/// outside, its walls, gardens and roads.
pub fn picture(kind: Kind) -> Vec<(KitPiece, Transform)> {
    // (A camp without its stakes looks like nothing much.)
    let size = usize::from(kind == Kind::Camp);
    let parts = if kind == Kind::Quarter { "oak" } else { "" };
    let shore = |p: DVec2| (kind != Kind::Harbour || p.y < 16.0).then_some(0.0);
    let mut plan = lay_out(kind, size, DVec2::ZERO, 0.0, 1, parts, &mut { shore });
    plan.launch(-STEP_BACK);
    let mut out = Vec::new();
    for lot in &plan.lots {
        let f = (lot.at.translation, lot.at.rotation.as_dquat());
        let cover = lot.cover.unwrap_or(lot.style.cover());
        let house = blueprints::plan(lot.key, lot.size, lot.style, Some(cover), lot.hip);
        let outside = |i: &blueprints::Item| {
            let group = engine_kit::catalog::find(&i.piece.piece).map(|p| p.group);
            group != Some(engine_kit::catalog::FURNITURE)
                && !matches!(i.piece.piece.as_str(), "floor" | "stairs")
        };
        let items = house.items.into_iter().filter(outside);
        out.extend(items.map(|i| (i.piece, town::to_world(f, i.at))));
    }
    out.extend(plan.loose.iter().cloned());
    // Its roads as far as the last house, paved so that they show at this size.
    let far = |list: &[(KitPiece, Transform)]| {
        let away = list.iter().map(|(_, t)| flat(t.translation).length());
        away.fold(0.0, f64::max)
    };
    let edge = far(&out) + 3.0;
    for (kind, pts) in &plan.roads {
        let wide = crate::town_lines::find(kind).map_or(2.0, |k| k.width);
        for w in pts.windows(2) {
            let d = w[1] - w[0];
            let n = (d.length() / 3.0).ceil().max(1.0);
            let slab =
                KitPiece::new("floor", Style::Castle).sized([(d.length() / n) as f32, 0.0, wide]);
            for i in 0..n as usize {
                let at = w[0] + d * ((i as f64 + 0.5) / n);
                if flat(at).length() < edge {
                    out.push((slab.clone(), turned(at, (-d.z).atan2(d.x))));
                }
            }
        }
    }
    out
}

/// The palette's row: a whole place, and how big.
pub fn row(ui: &mut egui::Ui, tool: &mut Settle, icons: &mut town_icons::Icons) -> bool {
    let mut picked = false;
    ui.label(crate::theme::dim("A whole place in one click"));
    let wide = town_icons::width(ui);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
        for kind in Kind::ALL {
            let on = tool.kind == Some(kind);
            let drawn = icons.get(&format!("place:{kind:?}"), || picture(kind));
            if town_icons::tile(ui, wide, drawn, kind.icon(), kind.label(), on)
                .on_hover_text(kind.tip())
                .clicked()
            {
                tool.kind = (!on).then_some(kind);
                tool.felt.clear();
                picked = !on;
            }
        }
    });
    if tool.kind.is_some() {
        ui.horizontal(|ui| {
            ui.label(crate::theme::dim("Size"));
            for (k, text) in ["Small", "Middling", "Large"].into_iter().enumerate() {
                ui.selectable_value(&mut tool.size, k, text);
            }
            if ui
                .button("🎲 Another")
                .on_hover_text("Lay it out differently (R turns it a quarter)")
                .clicked()
            {
                tool.roll = tool.roll.wrapping_add(1);
            }
            ui.checkbox(&mut tool.grass, "Grass")
                .on_hover_text("Turf between the houses and a meadow with flowers round them");
            ui.checkbox(&mut tool.fallen, "In ruins").on_hover_text(
                "Nobody has lived there for a long time: roofs are down, walls broken and \
                     overgrown. The Ruin brush on the Finish page takes them one by one, back to \
                     whole if you like",
            );
        });
    }
    if let (Some(kind), Some((_, plan))) = (tool.kind, &tool.plan)
        && let Some(text) = plan.told(kind, tool.size)
    {
        ui.colored_label(crate::theme::WARN, text);
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hillside: up to one in six, with a hollow in it.
    fn hill(p: DVec2) -> Option<f64> {
        Some(p.x * 0.09 + (p.y * 0.05).sin() * 2.0 + (p.x * 0.03).cos() * 1.5)
    }

    fn all(ground: fn(DVec2) -> Option<f64>) -> Vec<(Kind, usize, u32, Plan)> {
        let mut out = Vec::new();
        for kind in Kind::ALL {
            for size in 0..3 {
                for roll in 0..6 {
                    let at = DVec2::new(20.0, -12.0);
                    // (A fishing village gets a shore.)
                    let dry = |p: &DVec2| kind != Kind::Harbour || harbour::on_a_bay(*p);
                    let mut land = |p: DVec2| ground(p).filter(|_| dry(&p));
                    let plan = lay_out(kind, size, at, 0.4, roll, "", &mut land);
                    out.push((kind, size, roll, plan));
                }
            }
        }
        out
    }

    /// On level ground and on a hillside every place gets most of the houses asked for, and
    /// what makes it one: a market, an inn and a chapel, or a keep and a gate.
    #[test]
    fn every_place_has_what_makes_it_one() {
        let level: fn(DVec2) -> Option<f64> = |_| Some(0.0);
        for (ground, share) in [(level, 0.75), (hill as fn(DVec2) -> Option<f64>, 0.55)] {
            for (kind, size, roll, plan) in all(ground) {
                // (A cloister's four walks lie on one level: no abbey on a hillside.)
                if kind == Kind::Abbey && share < 0.75 && plan.told(kind, size).is_some() {
                    continue;
                }
                let has = |key: &str| plan.lots.iter().any(|l| l.key == key);
                let what = format!(
                    "{kind:?} {size} roll {roll}: {:?}",
                    plan.lots.iter().map(|l| l.key).collect::<Vec<_>>()
                );
                let want = kind.houses(size) as f64 * share;
                assert!(
                    plan.homes() as f64 >= want,
                    "{} homes, {what}",
                    plan.homes()
                );
                assert!(!plan.roads.is_empty() && !plan.trees.is_empty(), "{what}");
                assert!(plan.fits(kind, size), "{what}");
                match kind {
                    Kind::Hamlet | Kind::Farmstead | Kind::Abbey | Kind::Camp => {}
                    Kind::Village => {
                        assert!(has("market") || has("inn"), "{what}");
                        assert!(has("windmill"), "{what}");
                    }
                    Kind::Town => assert!(has("inn") && has("keep"), "{what}"),
                    Kind::Quarter => assert!(has("market"), "{what}"),
                    Kind::Castle => assert!(has("keep") && has("barn"), "{what}"),
                    Kind::Harbour => {
                        assert!(plan.sea && has("lighthouse"), "{what}");
                        // (Sixteen meters of inn want a level spot.)
                        assert!(has("inn") || share < 0.75, "{what}");
                    }
                }
                let gates = plan
                    .loose
                    .iter()
                    .filter(|(p, _)| p.piece == "gatehouse")
                    .count();
                let want = match kind {
                    Kind::Town => 2,
                    Kind::Castle => 1,
                    _ => 0,
                };
                assert_eq!(gates, want, "{what}");
            }
        }
    }

    /// Over water, on an islet, on a causeway or among pools a place is told not to fit, or
    /// fits as it can, and nothing breaks.
    #[test]
    fn a_place_over_water_breaks_nothing() {
        type Land = fn(DVec2) -> Option<f64>;
        let dry: [Land; 6] = [
            |_| None,
            |p| (p.length() < 3.0).then_some(0.0),
            |p| (p.length() < 24.0).then_some(0.0),
            |p| (p.x.abs() < 7.0).then_some(0.0),
            |p| (p.length() > 12.0).then_some(0.0),
            |p| ((p.x * 0.11).sin() * (p.y * 0.13).sin() > -0.2).then_some(p.x * 0.05),
        ];
        for (n, land) in dry.into_iter().enumerate() {
            for kind in Kind::ALL {
                for size in 0..3 {
                    for roll in 0..6 {
                        let yaw = roll as f64 * 1.1;
                        let plan =
                            lay_out(kind, size, DVec2::ZERO, yaw, roll, "", &mut |p| land(p));
                        let fits = plan.fits(kind, size);
                        assert!(n > 1 || !fits, "{kind:?} {size} on {n}");
                        assert!(fits || plan.told(kind, size).is_some());
                    }
                }
            }
        }
    }

    /// No house stands in another, in a wall or in the road.
    #[test]
    fn nothing_stands_in_anything_else() {
        for (kind, size, roll, plan) in all(hill) {
            let rects: Vec<Rect> = plan.lots.iter().map(lot_rect).collect();
            for (i, a) in rects.iter().enumerate() {
                for (j, b) in rects.iter().enumerate().skip(i + 1) {
                    assert!(
                        !a.meets(b, 0.2),
                        "{kind:?} {size} roll {roll}: {} in {}",
                        plan.lots[i].key,
                        plan.lots[j].key
                    );
                }
                let road = plan.ways.iter().any(|w| w.meets(a, 0.0));
                assert!(!road, "{kind:?} {size} {roll}: {}", plan.lots[i].key);
            }
        }
    }

    /// Most doors have a path to them, and no hedge or flower bed stands in a road or a house.
    #[test]
    fn houses_have_front_gardens() {
        let mut counts = [0; 3];
        for (kind, size, roll, plan) in all(hill) {
            if !matches!(kind, Kind::Village | Kind::Hamlet) {
                continue;
            }
            let what = format!("{kind:?} {size} {roll}");
            let paths = plan.roads.iter().filter(|(k, _)| *k == "garden").count();
            assert!(paths * 3 > plan.lots.len(), "{what}: {paths} paths");
            for (piece, at) in &plan.loose {
                let k = match piece.piece.as_str() {
                    "hedge" => 0,
                    "flower_border" => 1,
                    _ => continue,
                };
                counts[k] += 1;
                let p = flat(at.translation);
                let road = plan.ways.iter().any(|w| w.holds(p, 0.0));
                let house = plan.lots.iter().any(|l| lot_rect(l).holds(p, 0.0));
                assert!(!road && !house, "{what}: a {} at {p}", piece.piece);
            }
            counts[2] += paths;
        }
        assert!(counts.iter().all(|n| *n > 60), "{counts:?}");
    }

    /// No house is sunk in the ground or stands on air: its floor is over the highest ground
    /// under it, and its footing goes down past the lowest.
    #[test]
    fn every_house_stands_on_the_ground() {
        for (kind, size, roll, plan) in all(hill) {
            for lot in &plan.lots {
                let r = lot_rect(lot);
                let y = lot.at.translation.y;
                for u in -4..=4 {
                    for v in -4..=4 {
                        let p = r.point(u as f64 / 4.0, v as f64 / 4.0);
                        let g = hill(p).unwrap_or_default();
                        let what = format!("{kind:?} {size} {roll} {}: {g} at {y}", lot.key);
                        assert!(g < y + 0.12, "buried, {what}");
                        assert!(g > y - lot.footing.max(0.45), "on air, {what}");
                    }
                }
            }
        }
    }

    /// Grass grows between the houses and round them, and none in a house or on a road.
    #[test]
    fn grass_keeps_off_floors_and_roads() {
        let plan = lay_out(Kind::Village, 1, DVec2::ZERO, 0.0, 2, "", &mut hill);
        let field = meadow(&plan, DVec3::ZERO, &mut hill);
        let n = field.resolution[0];
        let mut grown = 0;
        for k in 0..n * n {
            let at = |i: u32| (i as f64 / (n - 1) as f64 - 0.5) * plan.reach * 2.0;
            let p = DVec2::new(at(k % n), at(k / n));
            if field.density[k as usize] > 0.0 {
                grown += 1;
                let on = plan.ways.iter().chain(&plan.taken).any(|r| r.holds(p, 0.1));
                assert!(!on, "grass at {p}");
            }
        }
        assert!(grown > n * n / 2, "{grown} of {}", n * n);
        assert!(field.kinds.contains(&0) && field.kinds.contains(&1));
    }

    /// Two rolls are two places, and one roll always the same.
    #[test]
    fn the_dice_tell_places_apart() {
        let lay = |roll| {
            let plan = lay_out(Kind::Village, 1, DVec2::ZERO, 0.0, roll, "", &mut hill);
            plan.lots
                .iter()
                .map(|l| l.at.translation)
                .collect::<Vec<_>>()
        };
        assert_eq!(lay(3), lay(3));
        assert_ne!(lay(3), lay(4));
    }

    /// A mountainside is no place for a castle, and the tool says so; a meadow is.
    #[test]
    fn steep_ground_is_told_of() {
        let lay = |ground: &mut dyn FnMut(DVec2) -> Option<f64>| {
            lay_out(Kind::Castle, 1, DVec2::ZERO, 0.0, 1, "", ground)
        };
        let cliff = lay(&mut |p| Some(p.x * 0.9));
        assert!(!cliff.fits(Kind::Castle, 1));
        assert!(cliff.told(Kind::Castle, 1).unwrap().contains("Too steep"));
        let meadow = lay(&mut |_| Some(0.0));
        assert!(meadow.fits(Kind::Castle, 1) && meadow.told(Kind::Castle, 1).is_none());
    }
}
