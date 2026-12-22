//! The shape of a house: how many storeys stand over each cell of its grid. It is read from
//! what stands there ([`Shape::of`]), so it can be told of any building on the kit's grid, one
//! out of a village as well as one built wall by wall, and nothing about it is saved.
//!
//! [`change`] turns one shape into another: walls, posts, floors, stairs and roofs come where
//! the new shape needs them and go where only the old one did. What both need is left alone,
//! with whatever has been made of it.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

use engine::core::math::{DVec3, Quat, Vec3};
use engine::core::prelude::*;
use engine_kit::pieces::roofs;
use engine_kit::{Cover, KitPiece, Paint, Style};

use crate::kit::{self, CELL, LEVEL};
use crate::town;

/// A cell of a building's grid, x and z.
pub type Cell = (i32, i32);

/// As high as a house is drawn, storeys.
pub const TALLEST: i32 = 6;

/// A piece as it stands in its building's frame.
pub type Stands = (KitPiece, Transform);

/// See the top of this file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape {
    pub tall: BTreeMap<Cell, i32>,
    /// Cells of one tall room (a chapel, a barn): walls on every storey, a floor only on the
    /// ground.
    pub open: BTreeSet<Cell>,
}

/// A part of a house under one roof: its cells, ends included, and its storeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub x0: i32,
    pub z0: i32,
    pub x1: i32,
    pub z1: i32,
    pub n: i32,
}

impl Part {
    pub fn cells(&self) -> impl Iterator<Item = Cell> + use<> {
        let p = *self;
        (p.x0..=p.x1).flat_map(move |x| (p.z0..=p.z1).map(move |z| (x, z)))
    }

    pub fn holds(&self, c: Cell) -> bool {
        (self.x0..=self.x1).contains(&c.0) && (self.z0..=self.z1).contains(&c.1)
    }

    pub fn wide(&self) -> i32 {
        self.x1 - self.x0 + 1
    }

    pub fn deep(&self) -> i32 {
        self.z1 - self.z0 + 1
    }

    /// The box over both corners, in either order.
    pub fn between(a: Cell, b: Cell, n: i32) -> Part {
        Part {
            x0: a.0.min(b.0),
            z0: a.1.min(b.1),
            x1: a.0.max(b.0),
            z1: a.1.max(b.1),
            n,
        }
    }
}

/// What a side of a part is up against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// Nothing, or something lower.
    Clear,
    /// A part as high as it, by its place in the list.
    Level(usize),
    /// The wall of something higher, by how many storeys.
    Wall(i32),
}

/// The sides of a part, as [`Shape::sides`] lists them.
const SIDES: [Cell; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// A roof laid out: its part, whether its ridge runs along x, and its box in meters.
#[derive(Debug, Clone, Copy)]
struct Laid {
    along_x: bool,
    /// Along the ridge, then across it.
    len: (f64, f64),
    span: (f64, f64),
    /// A lean-to's rise, and which way its wall is.
    lean: Option<(f64, Cell)>,
}

/// The place of an edge: in half cells, its storey, and which way it looks (quarter turns).
type Edge = (i32, i32, i32, i32);

fn half(v: f64) -> i32 {
    (v / (CELL * 0.5)).round() as i32
}

fn edge_of(at: DVec3, yaw: f64, l: i32) -> Edge {
    let looks = (yaw / FRAC_PI_2).round() as i32;
    (half(at.x), half(at.z), l, looks.rem_euclid(4))
}

fn yaw_of(at: &Transform) -> f64 {
    let f = at.rotation * Vec3::Z;
    (f.x as f64).atan2(f.z as f64)
}

/// Whether a piece fills an edge between two cells from floor to ceiling.
pub fn is_wall(key: &str) -> bool {
    matches!(
        key,
        "wall" | "door" | "window" | "shop" | "balcony" | "arch"
    )
}

/// What a roof is made of, and goes when it does.
fn is_roof(key: &str) -> bool {
    matches!(key, "roof" | "gable")
}

impl Shape {
    /// A plain box of a house, `w` by `d` cells and `n` storeys, from the cell (0, 0) on.
    #[cfg(test)]
    pub fn block(w: i32, d: i32, n: i32) -> Shape {
        Shape::default().with(Part::between((0, 0), (w - 1, d - 1), n))
    }

    /// The shape of what stands there; `None` if nothing of it has a floor on the ground.
    pub fn of(things: &[Stands]) -> Option<Shape> {
        let mut floors: BTreeMap<i32, BTreeSet<Cell>> = BTreeMap::new();
        for (p, at) in things {
            let l = kit::level_of(at.translation.y);
            // (Over a flight of stairs the floor above is left out.)
            let up = match p.piece.as_str() {
                "floor" => 0,
                "stairs" => 1,
                _ => continue,
            };
            if l >= 0 {
                let cell = kit::cell_of(at.translation);
                floors.entry(l + up).or_default().insert(cell);
            }
        }
        let mut shape = Shape::default();
        for &c in floors.get(&0)? {
            let n = (1..)
                .find(|l| !floors.get(l).is_some_and(|f| f.contains(&c)))
                .unwrap_or(1);
            shape.tall.insert(c, n);
        }
        // Walls with no floor behind them: a room open to its roof.
        let walls: Vec<(i32, [Cell; 2])> = things
            .iter()
            .filter(|(p, _)| is_wall(&p.piece))
            .map(|(_, at)| {
                let l = kit::level_of(at.translation.y);
                (l, kit::edge_cells(at.translation, yaw_of(at)))
            })
            .collect();
        loop {
            let mut grew = false;
            for room in shape.plateaus() {
                let n = shape.tall[&room[0]];
                let walled = walls.iter().any(|(l, [a, b])| {
                    *l == n
                        && [(a, b), (b, a)]
                            .iter()
                            .any(|(inside, out)| room.contains(inside) && shape.storeys(**out) <= n)
                });
                if walled && n < TALLEST * 2 {
                    grew = true;
                    for c in room {
                        shape.tall.insert(c, n + 1);
                        shape.open.insert(c);
                    }
                }
            }
            if !grew {
                return Some(shape);
            }
        }
    }

    /// How many storeys stand over a cell.
    pub fn storeys(&self, c: Cell) -> i32 {
        self.tall.get(&c).copied().unwrap_or(0)
    }

    pub fn top(&self) -> i32 {
        self.tall.values().copied().max().unwrap_or(0)
    }

    /// The cells that reach to storey `l`.
    pub fn level(&self, l: i32) -> Vec<Cell> {
        self.tall
            .iter()
            .filter(|(_, n)| **n > l)
            .map(|(c, _)| *c)
            .collect()
    }

    /// Cells side by side that are equally high.
    fn plateaus(&self) -> Vec<Vec<Cell>> {
        let mut out = Vec::new();
        let heights: BTreeSet<i32> = self.tall.values().copied().collect();
        for n in heights {
            let cells = self.tall.iter().filter(|(_, h)| **h == n).map(|(c, _)| *c);
            out.extend(rooms(cells.collect()));
        }
        out
    }

    /// The parts it falls into, each under a roof of its own: of equally high cells the
    /// largest box first, then the largest of what is left. The largest of all comes first.
    pub fn parts(&self) -> Vec<Part> {
        let mut out = Vec::new();
        for cells in self.plateaus() {
            let n = self.tall[&cells[0]];
            let mut left: BTreeSet<Cell> = cells.into_iter().collect();
            while let Some(p) = largest(&left, n) {
                for c in p.cells() {
                    left.remove(&c);
                }
                out.push(p);
            }
        }
        out.sort_by_key(|p| std::cmp::Reverse((p.wide() * p.deep(), p.n)));
        out
    }

    /// The part over a cell.
    pub fn part_at(&self, c: Cell) -> Option<Part> {
        self.parts().into_iter().find(|p| p.holds(c))
    }

    /// With a wing where nothing stands yet.
    pub fn with(&self, wing: Part) -> Shape {
        let mut out = self.clone();
        for c in wing.cells() {
            out.tall.entry(c).or_insert(wing.n);
        }
        out
    }

    /// With `by` storeys more over a part (fewer: under none it is gone).
    pub fn raised(&self, part: &Part, by: i32) -> Shape {
        let mut out = self.clone();
        for c in part.cells() {
            let n = (self.storeys(c) + by).min(TALLEST.max(self.storeys(c)));
            if n > 0 {
                out.tall.insert(c, n);
            } else {
                out.tall.remove(&c);
                out.open.remove(&c);
            }
        }
        out
    }

    /// Its outside walls: where each stands and which way it looks.
    fn walls(&self) -> BTreeMap<Edge, (DVec3, f64)> {
        let mut out = BTreeMap::new();
        for l in 0..self.top() {
            for (at, yaw) in town::perimeter(&self.level(l)) {
                let at = at + DVec3::Y * (l as f64 * LEVEL);
                out.insert(edge_of(at, yaw, l), (at, yaw));
            }
        }
        out
    }

    /// The posts at its corners and between its bays.
    fn posts(&self) -> BTreeMap<(i32, i32, i32), DVec3> {
        let mut out = BTreeMap::new();
        for l in 0..self.top() {
            for at in crate::town_blueprints::corners(&self.level(l)) {
                let at = at + DVec3::Y * (l as f64 * LEVEL);
                out.insert((half(at.x), half(at.z), l), at);
            }
        }
        out
    }

    /// Where its stairs go up, and from which storey: those it `has` as long as they lead
    /// somewhere, and one in a back corner where the storey above has none.
    fn stairs(&self, has: &[(Cell, i32)]) -> BTreeSet<(Cell, i32)> {
        let mut out: BTreeSet<(Cell, i32)> = BTreeSet::new();
        for l in 0..self.top() - 1 {
            let above: BTreeSet<Cell> = self.level(l + 1).into_iter().collect();
            let above = above.difference(&self.open).copied().collect();
            for room in rooms(above) {
                // (One cell has no room for a flight and a floor.)
                if room.len() < 2 {
                    continue;
                }
                let free = |c: &Cell| !out.contains(&(*c, l - 1));
                let old: Vec<Cell> = room
                    .iter()
                    .filter(|c| has.contains(&(**c, l)) && free(c))
                    .copied()
                    .collect();
                if !old.is_empty() {
                    out.extend(old.into_iter().map(|c| (c, l)));
                    continue;
                }
                let best = room.iter().filter(|c| free(c)).min_by_key(|c| {
                    let walled = SIDES
                        .iter()
                        .filter(|d| !room.contains(&(c.0 + d.0, c.1 + d.1)))
                        .count();
                    let side = if l % 2 == 0 { -c.0 } else { c.0 };
                    (has.contains(&(**c, l + 1)), walled < 2, c.1, side)
                });
                out.extend(best.map(|c| (*c, l)));
            }
        }
        out
    }

    /// Its floors, by cell and storey, open over the stairs.
    fn floors(&self, stairs: &BTreeSet<(Cell, i32)>) -> BTreeSet<(Cell, i32)> {
        self.tall
            .iter()
            .flat_map(|(c, n)| (0..*n).map(move |l| (*c, l)))
            .filter(|(c, l)| *l == 0 || !self.open.contains(c) && !stairs.contains(&(*c, l - 1)))
            .collect()
    }

    fn sides(&self, parts: &[Part], p: &Part) -> [Side; 4] {
        SIDES.map(|(dx, dz)| {
            let mut out = Side::Clear;
            for c in p.cells() {
                let next = (c.0 + dx, c.1 + dz);
                if p.holds(next) {
                    continue;
                }
                let n = self.storeys(next);
                if n > p.n {
                    let more = match out {
                        Side::Wall(m) => m.min(n - p.n),
                        _ => n - p.n,
                    };
                    out = Side::Wall(more);
                } else if n == p.n
                    && !matches!(out, Side::Wall(_))
                    && let Some(k) = parts.iter().position(|q| q.holds(next))
                {
                    out = match out {
                        Side::Level(j) => Side::Level(j.min(k)),
                        _ => Side::Level(k),
                    };
                }
            }
            out
        })
    }

    /// How its roofs lie. The ridge of a wing runs into the roof of what it was built onto, a
    /// lower wing leans on the wall of the higher, and two of a length lie side by side with
    /// a valley between them.
    fn lay(&self, parts: &[Part], hip: bool) -> Vec<Laid> {
        /// How far in from a wall a roof's edge ends that would stand out over it.
        const CLEAR: f64 = 0.1;
        let mut out: Vec<Laid> = Vec::new();
        for (k, p) in parts.iter().enumerate() {
            let sides = self.sides(parts, p);
            let (wide, deep) = (p.wide(), p.deep());
            // Whether a ridge square to side `s` would do: not much shorter than it spans.
            let fits = |s: usize| {
                let (len, span) = if s < 2 { (wide, deep) } else { (deep, wide) };
                span <= len.max(2)
            };
            let first = |f: &dyn Fn(Side) -> bool| (0..4).find(|&s| f(sides[s]));
            let joins = |s: Side| matches!(s, Side::Level(j) if j < k);
            let walled = |s: Side| matches!(s, Side::Wall(_));
            let own = if wide == deep {
                // (A square's ridge runs past its wings, not at them.)
                first(&|s| matches!(s, Side::Level(_))).is_none_or(|s| s >= 2)
            } else {
                wide > deep
            };
            let mut lean = None;
            let along_x = if let Some(s) = first(&joins) {
                if fits(s) { s < 2 } else { own }
            } else if let Some(s) = (0..4).find(|&s| self.is_below(p, SIDES[s])) {
                let (len, out) = if s < 2 { (deep, wide) } else { (wide, deep) };
                if let Side::Wall(more) = sides[s]
                    && len > out
                    && out <= 2
                {
                    let most = more as f64 * LEVEL - 0.45;
                    let rise = (out as f64 * CELL * 0.6).min(most);
                    lean = Some((rise, SIDES[s]));
                    s >= 2
                } else if fits(s) {
                    s < 2
                } else {
                    own
                }
            } else {
                own
            };
            let (x, z) = (
                (p.x0 as f64 * CELL, (p.x1 + 1) as f64 * CELL),
                (p.z0 as f64 * CELL, (p.z1 + 1) as f64 * CELL),
            );
            let (mut len, mut span) = if along_x { (x, z) } else { (z, x) };
            let ends = if along_x { [0, 1] } else { [2, 3] };
            let eaves = if along_x { [2, 3] } else { [0, 1] };
            let own_span = span.1 - span.0;
            for (e, s) in ends.into_iter().enumerate() {
                let more = match sides[s] {
                    Side::Level(j) if j < k => {
                        let q = &out[j];
                        let theirs = q.span.1 - q.span.0;
                        if q.along_x == along_x {
                            CLEAR - VERGE
                        } else {
                            let far = (own_span * 0.5 + 0.5).min(theirs * 0.5 - 0.35);
                            far + if hip { own_span * 0.5 } else { 0.0 }
                        }
                    }
                    Side::Wall(_) => CLEAR - VERGE,
                    _ => 0.0,
                };
                if e == 0 {
                    len.1 += more;
                } else {
                    len.0 -= more;
                }
            }
            if lean.is_none() {
                for (e, s) in eaves.into_iter().enumerate() {
                    if walled(sides[s]) {
                        let less = roofs::EAVE as f64 - CLEAR;
                        if e == 0 {
                            span.1 -= less;
                        } else {
                            span.0 += less;
                        }
                    }
                }
            }
            out.push(Laid {
                along_x,
                len,
                span,
                lean,
            });
        }
        out
    }

    /// Whether a part has the wall of something higher all along a side. (A tower at its front
    /// is no wall to lean on.)
    fn is_below(&self, p: &Part, (dx, dz): Cell) -> bool {
        p.cells()
            .map(|c| (c.0 + dx, c.1 + dz))
            .filter(|c| !p.holds(*c))
            .all(|c| self.storeys(c) > p.n)
    }

    /// Its roofs, each with the part it covers.
    fn roofs(&self, look: &Look) -> Vec<(Part, KitPiece, Transform)> {
        let parts = self.parts();
        let flat = look.style == Style::Castle;
        let laid = self.lay(&parts, look.hip && !flat);
        let mut out = Vec::new();
        for (p, r) in parts.iter().zip(laid) {
            let (len, span) = (r.len.1 - r.len.0, r.span.1 - r.span.0);
            let (u, v) = ((r.len.0 + r.len.1) * 0.5, (r.span.0 + r.span.1) * 0.5);
            let (x, z) = if r.along_x { (u, v) } else { (v, u) };
            let mut size = [len as f32, 0.0, span as f32];
            let mut yaw = if r.along_x { 0.0 } else { FRAC_PI_2 };
            // (A tower gets a pointed roof.)
            let mut flags = if look.hip || self.is_tower(p) {
                roofs::HIP
            } else {
                0
            };
            if flat {
                flags = roofs::FLAT;
            } else if let Some((rise, (dx, dz))) = r.lean {
                // (High at its -z, which goes to the wall.)
                size[1] = rise as f32;
                flags = roofs::LEAN;
                yaw = (-dx as f64).atan2(-dz as f64);
            }
            let piece = KitPiece::new("roof", look.style)
                .cover(look.cover)
                .sized(size)
                .level(p.n)
                .flags(flags);
            let at = DVec3::new(x, p.n as f64 * LEVEL, z);
            out.push((*p, piece, turned(at, yaw)));
        }
        out
    }

    /// One cell that stands over everything round it, three storeys high or more.
    fn is_tower(&self, p: &Part) -> bool {
        p.wide() == 1
            && p.deep() == 1
            && p.n >= 3
            && SIDES
                .iter()
                .all(|d| self.storeys((p.x0 + d.0, p.z0 + d.1)) < p.n)
    }

    /// The height of its highest ridge.
    fn ridge(&self, look: &Look) -> f64 {
        let parts = self.parts();
        let laid = self.lay(&parts, look.hip);
        parts
            .iter()
            .zip(laid)
            .map(|(p, r)| {
                let rise = match r.lean {
                    Some((rise, _)) => rise,
                    None => roofs::rise((r.span.1 - r.span.0) as f32, look.cover) as f64,
                };
                p.n as f64 * LEVEL + rise
            })
            .fold(0.0, f64::max)
    }

    /// The battlements of a castle: over every edge from which it goes down.
    fn battlements(&self) -> BTreeMap<Edge, (DVec3, f64)> {
        let mut out = BTreeMap::new();
        for (edge, (at, yaw)) in self.walls() {
            let [_, inside] = kit::edge_cells(at, yaw);
            if self.storeys(inside) == edge.2 + 1 {
                let up = (edge.0, edge.1, edge.2 + 1, edge.3);
                out.insert(up, (at + DVec3::Y * LEVEL, yaw));
            }
        }
        out
    }
}

/// How far a gabled roof stands out past its gable.
const VERGE: f64 = 0.3;

fn turned(at: DVec3, yaw: f64) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw as f32))
}

/// Cells that hang together by their sides, by group.
fn rooms(mut left: BTreeSet<Cell>) -> Vec<Vec<Cell>> {
    let mut out = Vec::new();
    while let Some(c) = left.pop_first() {
        let mut room = vec![c];
        let mut k = 0;
        while k < room.len() {
            let c = room[k];
            k += 1;
            for d in SIDES {
                let next = (c.0 + d.0, c.1 + d.1);
                if left.remove(&next) {
                    room.push(next);
                }
            }
        }
        out.push(room);
    }
    out
}

/// The largest box of cells among `left`; of two equally large ones the squarer.
fn largest(left: &BTreeSet<Cell>, n: i32) -> Option<Part> {
    let mut best: Option<Part> = None;
    let worth = |p: &Part| (p.wide() * p.deep(), -(p.wide() - p.deep()).abs());
    for &(x0, z0) in left {
        let mut far = i32::MAX;
        for z1 in z0.. {
            let run = (x0..).take_while(|x| left.contains(&(*x, z1))).count() as i32;
            far = far.min(run);
            if far == 0 {
                break;
            }
            let p = Part {
                x0,
                z0,
                x1: x0 + far - 1,
                z1,
                n,
            };
            if best.as_ref().is_none_or(|b| worth(&p) > worth(b)) {
                best = Some(p);
            }
        }
    }
    best
}

/// What a house is made of, for the pieces it gets.
#[derive(Debug, Clone)]
pub struct Look {
    /// Its topmost walls' style: the roof goes with it.
    pub style: Style,
    pub cover: Cover,
    pub hip: bool,
    /// The colours painted on it, on its walls and on its roof.
    pub paint: Paint,
    pub roof: Paint,
    /// The style of its walls by storey.
    walls: BTreeMap<i32, Style>,
}

impl Look {
    pub fn of(things: &[Stands]) -> Look {
        let mut count: BTreeMap<(i32, u8), (usize, Style)> = BTreeMap::new();
        for (p, at) in things.iter().filter(|(p, _)| is_wall(&p.piece)) {
            let l = kit::level_of(at.translation.y);
            let entry = count.entry((l, p.style as u8)).or_insert((0, p.style));
            entry.0 += 1;
        }
        let mut walls: BTreeMap<i32, Style> = BTreeMap::new();
        let mut most: BTreeMap<i32, usize> = BTreeMap::new();
        for ((l, _), (n, style)) in count {
            if n > most.get(&l).copied().unwrap_or(0) {
                most.insert(l, n);
                walls.insert(l, style);
            }
        }
        let style = walls
            .last_key_value()
            .map_or(Style::Timber, |(_, style)| *style);
        let roof = things.iter().find(|(p, _)| p.piece == "roof");
        let wall = things.iter().find(|(p, _)| is_wall(&p.piece));
        Look {
            style,
            cover: roof.map_or(style.cover(), |(p, _)| p.cover),
            // (A tower's point says nothing about the rest.)
            hip: things.iter().any(|(p, _)| {
                let wide = p.size[0].max(p.size[2]) as f64;
                p.piece == "roof" && p.flags & roofs::HIP != 0 && wide > CELL + 0.1
            }),
            paint: wall.map_or(Paint::default(), |(p, _)| p.paint),
            roof: roof.map_or(Paint::default(), |(p, _)| p.paint),
            walls,
        }
    }

    fn at(&self, l: i32) -> Style {
        let below = self.walls.range(..=l).next_back();
        below.map_or(self.style, |(_, style)| *style)
    }
}

/// What goes (by its place in the list) and what comes.
#[derive(Debug, Clone, Default)]
pub struct Change {
    pub out: Vec<usize>,
    pub new: Vec<(KitPiece, Transform)>,
}

/// What it takes to turn the house `things` of the shape `old` into one of the shape `new`.
/// `base` is the building's own seed ([`town::building_seed`]).
pub fn change(things: &[Stands], old: &Shape, new: &Shape, base: u32) -> Change {
    let look = Look::of(things);
    let mut out: BTreeSet<usize> = BTreeSet::new();
    let mut add: Vec<(KitPiece, Transform)> = Vec::new();
    let level = |at: &Transform| kit::level_of(at.translation.y);
    let cell = |at: &Transform| kit::cell_of(at.translation);
    let all = |key: &'static str| {
        things
            .iter()
            .enumerate()
            .filter(move |(_, (p, _))| p.piece == key)
            .map(|(k, (_, at))| (k, at))
    };
    let mid = |(c, l): (Cell, i32)| {
        DVec3::new(
            (c.0 as f64 + 0.5) * CELL,
            l as f64 * LEVEL,
            (c.1 as f64 + 0.5) * CELL,
        )
    };

    // Stairs and floors.
    let has: Vec<(Cell, i32)> = all("stairs").map(|(_, at)| (cell(at), level(at))).collect();
    let stairs = new.stairs(&has);
    out.extend(
        all("stairs")
            .filter(|(_, at)| !stairs.contains(&(cell(at), level(at))))
            .map(|(k, _)| k),
    );
    for &(c, l) in stairs.iter().filter(|s| !has.contains(s)) {
        let piece = KitPiece::new("stairs", look.at(l)).level(l);
        add.push((piece, turned(mid((c, l)), FRAC_PI_2)));
    }
    let floors = new.floors(&stairs);
    let mut lies: BTreeSet<(Cell, i32)> = BTreeSet::new();
    for (k, at) in all("floor").filter(|(_, at)| level(at) >= 0) {
        let place = (cell(at), level(at));
        if floors.contains(&place) {
            lies.insert(place);
        } else {
            out.insert(k);
        }
    }
    for &(c, l) in floors.difference(&lies) {
        let piece = KitPiece::new("floor", look.at(l)).level(l);
        add.push((piece, turned(mid((c, l)), 0.0)));
    }

    // Walls: those of the old outline that are not of the new one go, and so does what hung
    // on them.
    let (was, is) = (old.walls(), new.walls());
    let stands: BTreeMap<Edge, usize> = things
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| is_wall(&p.piece))
        .map(|(k, (_, at))| (edge_of(at.translation, yaw_of(at), level(at)), k))
        .collect();
    // (A wall may have been put in facing the other way.)
    let there = |e: &Edge| {
        let back = (e.0, e.1, e.2, (e.3 + 2) % 4);
        stands.get(e).or_else(|| stands.get(&back)).copied()
    };
    let gone: Vec<Edge> = was
        .keys()
        .filter(|e| !is.contains_key(*e))
        .copied()
        .collect();
    out.extend(gone.iter().filter_map(there));
    for (e, (at, yaw)) in is.iter().filter(|(e, _)| !was.contains_key(*e)) {
        if there(e).is_some_and(|k| !out.contains(&k)) {
            continue;
        }
        let [outside, inside] = kit::edge_cells(*at, *yaw);
        // Blind where a lower roof leans on it, and one bay in three of a longer side.
        let line = |e: &Edge| (if e.3 % 2 == 0 { e.1 } else { e.0 }, e.2, e.3);
        let long = is.keys().filter(|o| line(o) == line(e)).count() > 2;
        let blind = new.storeys(outside) == e.2 && e.2 > 0
            || long && (inside.0 * 2 + inside.1 + e.2).rem_euclid(3) == 0
            || new.open.contains(&inside) && e.2 > 0;
        let key = if blind { "wall" } else { "window" };
        let mut piece = KitPiece::new(key, look.at(e.2)).level(e.2);
        piece.paint = look.paint;
        add.push((piece, turned(*at, *yaw)));
    }

    // Posts.
    let (was_posts, posts) = (old.posts(), new.posts());
    let place = |at: &Transform| {
        let p = at.translation;
        (half(p.x), half(p.z), level(at))
    };
    let mut posted = BTreeSet::new();
    for (k, at) in all("corner") {
        let p = place(at);
        if posts.contains_key(&p) || !was_posts.contains_key(&p) {
            posted.insert(p);
        } else {
            out.insert(k);
        }
    }
    for (p, at) in posts.iter().filter(|(p, _)| !posted.contains(*p)) {
        let mut piece = KitPiece::new("corner", look.at(p.2)).level(p.2);
        piece.paint = look.paint;
        add.push((piece, turned(*at, 0.0)));
    }

    // Roofs: a part that keeps its cells and its neighbours keeps its roof.
    let same = |a: &(Part, KitPiece, Transform), b: &(Part, KitPiece, Transform)| {
        a.0 == b.0
            && a.1.flags == b.1.flags
            && (0..3).all(|i| (a.1.size[i] - b.1.size[i]).abs() < 0.01)
            && (a.2.translation - b.2.translation).length() < 0.01
            && a.2.rotation.dot(b.2.rotation).abs() > 0.999
    };
    let (was_roofs, new_roofs) = (old.roofs(&look), new.roofs(&look));
    let roofed = things.iter().any(|(p, _)| is_roof(&p.piece));
    for r in was_roofs
        .iter()
        .filter(|r| !new_roofs.iter().any(|n| same(r, n)))
    {
        out.extend(
            things
                .iter()
                .enumerate()
                .filter(|(_, (p, at))| {
                    is_roof(&p.piece) && level(at) == r.0.n && r.0.holds(cell(at))
                })
                .map(|(k, _)| k),
        );
    }
    if roofed {
        for (_, piece, at) in new_roofs
            .iter()
            .filter(|n| !was_roofs.iter().any(|r| same(r, n)))
        {
            let mut piece = piece.clone();
            piece.paint = look.roof;
            add.push((piece, *at));
        }
    }
    let was_up = old.battlements();
    if things.iter().any(|(p, _)| p.piece == "battlement") {
        let up = new.battlements();
        for (k, at) in all("battlement") {
            let e = edge_of(at.translation, yaw_of(at), level(at));
            if was_up.contains_key(&e) && !up.contains_key(&e) {
                out.insert(k);
            }
        }
        for (e, (at, yaw)) in up.iter().filter(|(e, _)| !was_up.contains_key(*e)) {
            let piece = KitPiece::new("battlement", Style::Castle).level(e.2);
            add.push((piece, turned(*at, *yaw)));
        }
    }

    // A chimney stands a meter over the highest ridge, on a wall that goes all the way up.
    let top = new.ridge(&look) + 1.0;
    let sound = |at: DVec3, yaw: f64| {
        let e = edge_of(at, yaw, 0);
        let [_, inside] = kit::edge_cells(at, yaw);
        let n = new.storeys(inside);
        n > 0 && (0..n).all(|l| is.contains_key(&(e.0, e.1, l, e.3)))
    };
    for (k, at) in all("chimney") {
        let old_piece = &things[k].0;
        let tall = (top - at.translation.y) as f32;
        let stays = sound(at.translation, yaw_of(at));
        if stays && (old_piece.size[1] - tall).abs() < 0.05 {
            continue;
        }
        out.insert(k);
        let to = if stays {
            Some((*at, None))
        } else {
            // The end of the highest part, away from the street.
            is.iter()
                .filter(|(e, (at, yaw))| e.2 == 0 && sound(*at, *yaw))
                .max_by_key(|(e, (at, yaw))| {
                    let [_, inside] = kit::edge_cells(*at, *yaw);
                    (new.storeys(inside), e.3 % 2, -e.1)
                })
                .map(|(e, (at, yaw))| (turned(*at, *yaw), Some(*e)))
        };
        let Some((at, moved)) = to else { continue };
        let mut piece = old_piece.clone();
        piece.size = [0.0, tall, 0.0];
        add.push((piece, at));
        // (Where it moves to, no window looks into the flue.)
        if let Some(e) = moved {
            for (p, at) in &mut add {
                let place = edge_of(at.translation, yaw_of(at), level(at));
                if is_wall(&p.piece) && (place.0, place.1, place.3) == (e.0, e.1, e.3) {
                    p.piece = "wall".into();
                }
            }
        }
    }

    // What stands about: out of a room that is gone, out of the way of a new one and of its
    // stairs; and what hung on a wall that is gone, or on an eave.
    let new_stairs: BTreeSet<(Cell, i32)> = stairs
        .iter()
        .filter(|s| !has.contains(s))
        .copied()
        .collect();
    let eaves = things
        .iter()
        .enumerate()
        .any(|(k, (p, _))| is_roof(&p.piece) && out.contains(&k));
    for (k, (p, at)) in things.iter().enumerate() {
        let key = p.piece.as_str();
        if is_wall(key)
            || is_roof(key)
            || matches!(
                key,
                "floor" | "corner" | "stairs" | "battlement" | "chimney"
            )
        {
            continue;
        }
        let (c, l) = (cell(at), level(at).max(0));
        let goes = match key {
            "footing" => new.storeys(c) == 0 && old.storeys(c) > 0,
            "rain_gutter" | "rain_chain" => eaves,
            "dormer" | "spire" => old.storeys(c) != new.storeys(c),
            _ => {
                let (was_in, is_in) = (old.storeys(c) > l, new.storeys(c) > l);
                let hung = gone.iter().any(|e| {
                    let half = CELL * 0.5;
                    let wall = DVec3::new(e.0 as f64 * half, 0.0, e.1 as f64 * half);
                    let off = at.translation - wall;
                    let (along, out) = if e.3 % 2 == 0 {
                        (off.x, off.z)
                    } else {
                        (off.z, off.x)
                    };
                    e.2 == l && along.abs() < half && out.abs() < 0.9
                });
                was_in != is_in
                    || hung
                    || is_in && (new_stairs.contains(&(c, l)) || new_stairs.contains(&(c, l - 1)))
            }
        };
        if goes {
            out.insert(k);
        }
    }
    for (piece, at) in &mut add {
        piece.seed = town::piece_seed(base, at);
    }
    Change {
        out: out.into_iter().collect(),
        new: add,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::town_blueprints::plan;

    fn stamped(key: &str, size: [i32; 3], style: Style) -> Vec<Stands> {
        let plan = plan(key, size, style, None, false);
        plan.items.into_iter().map(|i| (i.piece, i.at)).collect()
    }

    fn done(things: &[Stands], change: Change) -> Vec<Stands> {
        let mut out: Vec<Stands> = things
            .iter()
            .enumerate()
            .filter(|(k, _)| !change.out.contains(k))
            .map(|(_, t)| t.clone())
            .collect();
        out.extend(change.new);
        out
    }

    fn count(things: &[Stands], f: impl Fn(&str) -> bool) -> usize {
        things.iter().filter(|(p, _)| f(&p.piece)).count()
    }

    /// Whole all round: a wall on every edge of its outline on every storey and nowhere else,
    /// a post at every joint, a floor under every room and a roof over every part.
    fn whole(things: &[Stands], shape: &Shape, what: &str) {
        let level = |at: &Transform| kit::level_of(at.translation.y);
        let mut walls: Vec<(i32, i32, i32)> = Vec::new();
        for (p, at) in things.iter().filter(|(p, _)| is_wall(&p.piece)) {
            let e = edge_of(at.translation, yaw_of(at), level(at));
            walls.push((e.0, e.1, e.2));
            assert_eq!(p.level, e.2, "{what}: a wall that knows its storey");
        }
        walls.sort_unstable();
        let mut want: Vec<_> = shape.walls().keys().map(|e| (e.0, e.1, e.2)).collect();
        want.sort_unstable();
        assert_eq!(walls, want, "{what}: walls");
        let posts = count(things, |k| k == "corner");
        assert_eq!(posts, shape.posts().len(), "{what}: posts");
        for &c in shape.tall.keys() {
            assert!(
                things
                    .iter()
                    .any(|(p, at)| p.piece == "floor" && kit::cell_of(at.translation) == c),
                "{what}: no floor at {c:?}"
            );
        }
        let roofs = count(things, is_roof);
        assert_eq!(roofs, shape.parts().len(), "{what}: roofs");
        assert_eq!(Shape::of(things).as_ref(), Some(shape), "{what}: read back");
        // (One flight up to every storey of more than a cell, on a floor, out of the way of
        // the flight below it.)
        for l in 1..shape.top() {
            let up = shape.level(l);
            if up.len() < 2 || up.iter().any(|c| shape.open.contains(c)) {
                continue;
            }
            let climbs = things
                .iter()
                .any(|(p, at)| p.piece == "stairs" && level(at) == l - 1);
            let split = rooms(up.into_iter().collect()).iter().all(|r| r.len() < 2);
            assert!(climbs || split, "{what}: no way up to storey {l}");
        }
    }

    /// What a blueprint built is read back as the box it was built from, and leaving it as
    /// it is changes nothing.
    #[test]
    fn a_stamped_house_is_read_as_what_it_is() {
        for style in Style::ALL {
            for size in [[1, 1, 1], [3, 2, 2], [2, 4, 3], [4, 3, 1]] {
                let things = stamped("house", size, style);
                let shape = Shape::of(&things).expect("it has a floor");
                let what = format!("{style:?} {size:?}");
                assert_eq!(shape, Shape::block(size[0], size[1], size[2]), "{what}");
                whole(&things, &shape, &what);
                let change = change(&things, &shape, &shape, 3);
                assert!(change.out.is_empty(), "{what}: {:?}", change.out);
                assert!(change.new.is_empty(), "{what}: {:?}", change.new);
            }
        }
        for (key, size) in [("barn", [2, 3, 2]), ("chapel", [2, 4, 2])] {
            let shape = Shape::of(&stamped(key, size, Style::Stone)).expect("a floor");
            assert_eq!(shape.top(), 2, "{key}");
            assert_eq!(
                shape.open.len(),
                2 * size[1] as usize,
                "{key}: one tall room"
            );
        }
    }

    /// A door put into a wall stays when the house gets a wing elsewhere and a storey more.
    #[test]
    fn what_was_made_of_a_wall_stays() {
        let mut things = stamped("house", [3, 2, 1], Style::Timber);
        let shape = Shape::of(&things).expect("a floor");
        let k = things
            .iter()
            .position(|(p, at)| p.piece != "door" && is_wall(&p.piece) && yaw_of(at).abs() < 0.1)
            .expect("a wall by the door");
        things[k].0.piece = "shop".into();
        let wing = shape.with(Part::between((3, 0), (4, 0), 1));
        let things = done(&things, change(&things, &shape, &wing, 3));
        whole(&things, &wing, "with a wing");
        let part = wing.part_at((0, 0)).expect("the house itself");
        let higher = wing.raised(&part, 1);
        let things = done(&things, change(&things, &wing, &higher, 3));
        whole(&things, &higher, "a storey higher");
        assert_eq!(count(&things, |k| k == "shop"), 1);
        assert_eq!(count(&things, |k| k == "door"), 1);
        assert_eq!(count(&things, |k| k == "chimney"), 1);
        let chimney = things.iter().find(|(p, _)| p.piece == "chimney").unwrap();
        assert!(
            chimney.0.size[1] as f64 > higher.top() as f64 * LEVEL + 3.0,
            "it stands over the new roof: {:?}",
            chimney.0.size
        );
    }

    /// Wings and storeys on and off in any order: the house is whole every time, and what
    /// was added goes without a trace.
    #[test]
    fn a_house_is_whole_whatever_is_drawn() {
        let mut rng = 7u32;
        let mut roll = move |n: i32| {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((rng >> 16) % n as u32) as i32
        };
        for style in Style::ALL {
            for go in 0..6 {
                let mut things = stamped("house", [3, 2, 2], style);
                let mut shape = Shape::of(&things).expect("a floor");
                for step in 0..14 {
                    let new = if roll(3) > 0 {
                        let (x, z) = (roll(9) - 3, roll(8) - 3);
                        let to = (x + roll(3), z + roll(3));
                        shape.with(Part::between((x, z), to, 1 + roll(4)))
                    } else {
                        let cells: Vec<Cell> = shape.tall.keys().copied().collect();
                        let c = cells[roll(cells.len() as i32) as usize];
                        let part = shape.part_at(c).expect("a part over it");
                        shape.raised(&part, if roll(2) == 0 { 1 } else { -1 })
                    };
                    if new.tall.is_empty() {
                        continue;
                    }
                    let what = format!("{style:?} {go} step {step}");
                    things = done(&things, change(&things, &shape, &new, 3));
                    whole(&things, &new, &what);
                    shape = new;
                }
            }
        }
    }

    /// The roof of a wing runs into that of the house without standing out behind it, a low
    /// wing leans on the house, and neither pokes through a wall.
    #[test]
    fn roofs_meet() {
        let house = Shape::block(4, 2, 2);
        let look = Look::of(&stamped("house", [4, 2, 2], Style::Timber));
        let sizes = |s: &Shape| -> Vec<([f32; 3], u32)> {
            let roofs = s.roofs(&look);
            roofs.iter().map(|(_, p, _)| (p.size, p.flags)).collect()
        };
        // A wing two deep and as wide as the house is deep: ridge meets ridge.
        let cross = house.with(Part::between((1, 2), (2, 3), 2));
        let [main, wing] = sizes(&cross)[..] else {
            panic!("two roofs")
        };
        assert_eq!(main.0, [16.0, 0.0, 8.0]);
        assert_eq!(wing.0[2], 8.0);
        assert!((wing.0[0] - 11.65).abs() < 0.01, "{:?}", wing.0);
        // A long low aisle along it leans on its wall and stays under its eaves.
        let aisle = house.with(Part::between((0, 2), (3, 2), 1));
        let lean = sizes(&aisle)[1];
        assert_eq!(lean.1, roofs::LEAN);
        assert_eq!((lean.0[0], lean.0[2]), (16.0, 4.0));
        assert!(lean.0[1] > 1.5 && lean.0[1] < 2.6, "{:?}", lean.0);
        // A tower in the angle is pointed, a porch of one cell is not.
        let tower = house.with(Part::between((1, 2), (1, 2), 4));
        assert_eq!(sizes(&tower)[1].1, roofs::HIP);
        // The hall behind it keeps its gables: it does not lean on the tower.
        let (hall, flags) = sizes(&tower)[0];
        assert_eq!((hall[0], hall[1], flags), (16.0, 0.0, 0));
        assert!(hall[2] > 7.5 && hall[2] < 8.0, "{hall:?}");
        let porch = house.with(Part::between((1, 2), (1, 2), 1));
        assert_ne!(sizes(&porch)[1].1, roofs::HIP);
        // A lower wing off its end stops at the wall.
        let end = house.with(Part::between((4, 0), (5, 1), 1));
        let low = sizes(&end)[1];
        assert!(low.0[0] < 8.0 && low.0[0] > 7.5, "{:?}", low.0);
    }
}
