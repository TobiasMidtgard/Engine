//! Roads that lie on the land. A [`KitRoad`] is a line across the country with the lie of the
//! ground on either side of it: a cobbled street between kerb stones, a cart track with grass
//! between its ruts, a trodden path, a stream between its banks or a strand along the water's
//! edge. The [`crate::KitPlugin`]
//! builds its meshes and collider, as it does a piece's: crowned and sagging, following every
//! rise, its edges breaking up into the grass. Where two roads meet, the lesser one runs in
//! under the greater and the kerbs of both open for the way through.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, TAU};

use engine_assets::{Assets, Handle};
use engine_core::glam::Vec3Swizzles;
use engine_core::prelude::*;
use engine_render::mesh::Vertex;
use engine_render::{GrassField, GrassStyle, MaterialRef, Mesh, MeshRef, MeshRenderer};
use engine_world::physics::{Collider, ColliderShape, RigidBody};
use serde::{Deserialize, Serialize};

use crate::build::{Builder, Rng};
use crate::mats::{Mat, Wood, material};
use crate::pieces::landmarks::cloth;
use crate::pieces::yard::boulder;
use crate::{KitGhost, KitPart};

/// How many heights of the ground a [`Row`] knows, from the left bank to the right.
pub const ACROSS: usize = 7;
/// How far beyond its edge a road knows the ground, meters.
const BANK: f32 = 0.9;
/// From one row to the next along a road, meters.
pub const STEP: f32 = 0.8;
/// Rows a mesh runs over, so that a long road is drawn (and thinned far off) in stretches.
const STRETCH: usize = 28;

/// One step along a road: its middle (x, z), then the ground's height from left to right.
pub type Row = [f32; 2 + ACROSS];

/// A road, a path or a stream along a line, in the frame of its entity.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KitRoad {
    /// "street", "lane" (a narrow street), "track", "path", "garden" (a narrow path to a door),
    /// "stream" or "strand" (sand and pebbles on both sides of the water's edge).
    pub kind: String,
    /// Across, meters.
    pub width: f32,
    pub seed: u32,
    /// Laid on a floor or a deck, where no grass grows along it.
    pub bare: bool,
    /// Its rows, about [`STEP`] apart.
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    Strand,
    Stream,
    Path,
    Track,
    Street,
}

impl KitRoad {
    /// A road of `kind` along `line`, eased round its bends. `ground` tells how high the
    /// ground lies at a point; the point's own height is the line's there.
    pub fn lay(
        kind: &str,
        width: f32,
        seed: u32,
        line: &[Vec3],
        ground: &mut dyn FnMut(Vec3) -> f32,
    ) -> Self {
        let way = even(&eased(line), STEP);
        let reach = width * 0.5 + BANK;
        let cm = |v: f32| (v * 100.0).round() / 100.0;
        let rows = (0..way.len())
            .map(|i| {
                let side = side_of(
                    way[i.saturating_sub(1)].xz(),
                    way[(i + 1).min(way.len() - 1)].xz(),
                );
                let mut row = [0.0; 2 + ACROSS];
                (row[0], row[1]) = (cm(way[i].x), cm(way[i].z));
                for (k, h) in row[2..].iter_mut().enumerate() {
                    let s = (k as f32 / (ACROSS - 1) as f32 * 2.0 - 1.0) * reach;
                    *h = cm(ground(way[i] + Vec3::new(side.x, 0.0, side.y) * s));
                }
                row
            })
            .collect();
        Self {
            kind: kind.into(),
            width,
            seed,
            bare: false,
            rows,
        }
    }

    fn sort(&self) -> Option<Sort> {
        Some(match self.kind.as_str() {
            "street" | "lane" => Sort::Street,
            "track" => Sort::Track,
            "path" | "garden" => Sort::Path,
            "stream" => Sort::Stream,
            "strand" => Sort::Strand,
            _ => return None,
        })
    }

    /// Its middle line, on the ground.
    pub fn line(&self) -> Vec<Vec3> {
        self.rows
            .iter()
            .map(|r| Vec3::new(r[0], r[2 + ACROSS / 2], r[1]))
            .collect()
    }

    /// The box around it, its banks and all.
    fn bounds(&self) -> (Vec3, Vec3) {
        let grow = Vec3::new(1.0, 0.0, 1.0) * (self.width * 0.5 + BANK) + Vec3::Y;
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in self.line() {
            (lo, hi) = (lo.min(p - grow), hi.max(p + grow));
        }
        (lo, hi)
    }
}

/// Another road that this one meets, in this one's frame.
#[derive(Debug, Clone)]
pub struct Crossing {
    pub line: Vec<Vec3>,
    pub half: f32,
    /// The other is the greater road: this one runs in under it.
    pub over: bool,
}

impl Crossing {
    /// How far `p` is from its middle, meters (far, where it passes well over or under).
    fn from(&self, p: Vec3) -> f32 {
        let mut best = f32::MAX;
        for w in self.line.windows(2) {
            let (a, d) = (w[0], w[1] - w[0]);
            let t = ((p - a).xz().dot(d.xz()) / d.xz().length_squared().max(1e-6)).clamp(0.0, 1.0);
            let at = a + d * t;
            if (at.y - p.y).abs() < 1.2 {
                best = best.min(at.xz().distance(p.xz()));
            }
        }
        best
    }
}

/// A stretch of a road: its meshes, and what one walks on.
pub struct Stretch {
    pub meshes: Vec<(Mat, Mesh)>,
    pub walk: Option<(Mat, Vec<Vec3>, Vec<[u32; 3]>)>,
    /// The grass along it, about its middle.
    pub grass: Option<(Vec3, GrassField)>,
}

// ------------------------------------------------------------------------------ the line

/// To the right of the way from `a` to `b`, on the ground (x, z).
fn side_of(a: Vec2, b: Vec2) -> Vec2 {
    let d = (b - a).normalize_or(Vec2::X);
    Vec2::new(-d.y, d.x)
}

/// `line` with its corners rounded (a Catmull-Rom curve through the points).
fn eased(line: &[Vec3]) -> Vec<Vec3> {
    let n = line.len();
    if n < 3 {
        return line.to_vec();
    }
    let at = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
    let mut out = vec![line[0]];
    for i in 0..n as isize - 1 {
        let (b, c) = (at(i), at(i + 1));
        // (No swing wider than the step itself: a long stretch next to a short one would loop.)
        let step = b.distance(c);
        let pull = |v: Vec3| v.clamp_length_max(step);
        let (m0, m1) = (pull((c - at(i - 1)) * 0.5), pull((at(i + 2) - b) * 0.5));
        let k = (step / 0.4).ceil().max(1.0) as usize;
        for j in 1..=k {
            let t = j as f32 / k as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                b * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + m0 * (t3 - 2.0 * t2 + t)
                    + c * (3.0 * t2 - 2.0 * t3)
                    + m1 * (t3 - t2),
            );
        }
    }
    out
}

/// Points along `line` as near to `step` apart as makes them even.
fn even(line: &[Vec3], step: f32) -> Vec<Vec3> {
    let len: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    if line.len() < 2 || len < 1e-3 {
        return Vec::new();
    }
    let n = (len / step).round().max(1.0) as usize;
    let each = len / n as f32;
    let mut out = vec![line[0]];
    let (mut i, mut gone) = (0, 0.0);
    for k in 1..n {
        let want = each * k as f32;
        while i + 2 < line.len() && gone + line[i].distance(line[i + 1]) < want {
            gone += line[i].distance(line[i + 1]);
            i += 1;
        }
        let seg = line[i].distance(line[i + 1]).max(1e-6);
        out.push(line[i].lerp(line[i + 1], ((want - gone) / seg).clamp(0.0, 1.0)));
    }
    out.push(line[line.len() - 1]);
    out
}

// --------------------------------------------------------------------------- the surface

/// A smooth unevenness from -1 to 1 along `x`.
fn swell(x: f32, k: f32) -> f32 {
    ((x * 0.9 + k).sin() + 0.6 * (x * 2.3 + k * 1.7).sin() + 0.4 * (x * 5.1 + k * 0.6).sin()) / 2.0
}

/// The same over a surface.
fn patch(x: f32, z: f32, k: f32) -> f32 {
    ((x * 1.3 + z * 0.7 + k).sin()
        + (z * 1.9 - x * 0.8 + k * 1.3).sin()
        + 0.6 * (x * 3.7 + z * 2.9 + k * 0.7).sin())
        / 2.6
}

/// 1 on `x = 0`, falling to nothing about `wide` away.
fn bell(x: f32, wide: f32) -> f32 {
    (-(x / wide) * (x / wide)).exp()
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Station {
    mid: Vec2,
    side: Vec2,
    /// How far along the road, meters.
    along: f32,
    ground: [f32; ACROSS],
    /// The ground in the middle, evened out along the road.
    level: f32,
    /// Beyond the road's end, where it runs out into the ground.
    out: bool,
}

struct Way<'a> {
    sort: Sort,
    half: f32,
    /// Its own unevenness.
    k: f32,
    st: Vec<Station>,
    others: &'a [Crossing],
}

/// How far apart the ruts of a cart are, from the middle, meters.
const RUT: f32 = 0.74;

impl Way<'_> {
    fn new<'a>(road: &KitRoad, sort: Sort, others: &'a [Crossing]) -> Way<'a> {
        let rows = &road.rows;
        let mut level: Vec<f32> = rows.iter().map(|r| r[2 + ACROSS / 2]).collect();
        for _ in 0..8 {
            let was = level.clone();
            for i in 1..was.len() - 1 {
                level[i] = (was[i - 1] + was[i] * 2.0 + was[i + 1]) * 0.25;
            }
        }
        let mut along = 0.0;
        let mut st: Vec<Station> = Vec::with_capacity(rows.len() + 2);
        for (i, r) in rows.iter().enumerate() {
            let mid = Vec2::new(r[0], r[1]);
            let near = |j: usize| Vec2::new(rows[j][0], rows[j][1]);
            if i > 0 {
                along += near(i - 1).distance(mid);
            }
            let mut ground = [0.0; ACROSS];
            ground.copy_from_slice(&r[2..]);
            st.push(Station {
                mid,
                side: side_of(near(i.saturating_sub(1)), near((i + 1).min(rows.len() - 1))),
                along,
                ground,
                level: level[i],
                out: false,
            });
        }
        let beyond = |s: &Station, way: f32| Station {
            mid: s.mid + Vec2::new(s.side.y, -s.side.x) * (0.7 * way),
            side: s.side,
            along: s.along + 0.7 * way,
            ground: s.ground,
            level: s.level,
            out: true,
        };
        let (first, last) = (beyond(&st[0], -1.0), beyond(&st[st.len() - 1], 1.0));
        st.insert(0, first);
        st.push(last);
        Way {
            sort,
            half: road.width * 0.5,
            k: (road.seed % 997) as f32 * 0.37,
            st,
            others,
        }
    }

    fn ground(&self, s: &Station, across: f32) -> f32 {
        let reach = self.half + BANK;
        let t = ((across + reach) / (2.0 * reach)).clamp(0.0, 1.0) * (ACROSS - 1) as f32;
        let i = (t as usize).min(ACROSS - 2);
        s.ground[i] + (s.ground[i + 1] - s.ground[i]) * (t - i as f32)
    }

    /// How high the road's bed lies: on the ground, built up where the land falls away beside.
    fn bed(&self, s: &Station, across: f32) -> f32 {
        let g = self.ground(s, across);
        let fade = 1.0 - smoothstep(self.half, self.half + BANK * 0.7, across.abs());
        g + ((s.level - g) * 0.5 * fade).max(0.0)
    }

    /// The edge on one side (-1 left, 1 right), wandering in and out.
    fn edge(&self, s: &Station, side: f32) -> f32 {
        let wander = match self.sort {
            Sort::Street => 0.0,
            Sort::Track => 0.08,
            Sort::Path => 0.2,
            Sort::Stream => 0.1,
            Sort::Strand => 0.16,
        };
        self.half * (1.0 + wander * swell(s.along * 0.8, self.k + side * 2.1))
    }

    /// The road's surface `across` from its middle: how high over its bed, and its shade.
    fn face(&self, s: &Station, across: f32) -> (f32, Vec3) {
        let (a, k) = (s.along, self.k);
        let off = across.abs();
        let edge = self.edge(s, across.signum());
        match self.sort {
            Sort::Street => {
                let u = (off / self.half).min(1.0);
                let wheels = bell(off - RUT, 0.24);
                let y = 0.06 + 0.075 * (1.0 - u * u) * (self.half / 2.3).min(1.0) - 0.02 * wheels
                    + 0.013 * patch(across * 1.7, a * 0.7, k);
                let mossy = smoothstep(0.72, 1.0, u + 0.14 * patch(across * 2.0, a * 0.5, k * 2.0));
                let tone = 1.0 + 0.13 * patch(across * 0.9, a * 0.31, k + 4.0) - 0.16 * wheels;
                (
                    y,
                    Vec3::splat(tone) * Vec3::ONE.lerp(Vec3::new(0.6, 0.72, 0.42), mossy),
                )
            }
            Sort::Track => {
                let drift = 0.09 * swell(a * 0.3, k);
                let rut = bell((across - drift).abs() - RUT, 0.16);
                let deep = 0.75 + 0.25 * swell(a * 0.55, k + 3.0);
                let fall = smoothstep(edge * 0.72, edge + 0.55, off);
                let y = 0.105 - 0.085 * rut * deep
                    + 0.02 * bell(across, 0.3)
                    + 0.012 * patch(across * 2.6, a * 1.3, k)
                    - 0.19 * fall;
                let earth = Vec3::new(0.66, 0.6, 0.5) * (1.0 + 0.16 * patch(across, a * 0.5, k));
                let green = Vec3::new(0.42, 0.47, 0.24);
                let grown = (0.75 * bell(across - drift, 0.36)).max(fall);
                (y, earth.lerp(green, grown) * (1.0 - 0.42 * rut))
            }
            Sort::Path => {
                let fall = smoothstep(edge * 0.62, edge + 0.42, off);
                let y = 0.062 - 0.028 * bell(across, edge * 0.5)
                    + 0.01 * patch(across * 3.0, a * 1.2, k)
                    - 0.15 * fall;
                let earth = Vec3::new(0.66, 0.59, 0.48) * (1.0 + 0.18 * patch(across, a * 0.6, k));
                (y, earth.lerp(Vec3::new(0.4, 0.45, 0.22), fall))
            }
            Sort::Stream | Sort::Strand => (0.0, Vec3::ONE),
        }
    }

    fn put(s: &Station, across: f32, y: f32) -> Vec3 {
        let p = s.mid + s.side * across;
        Vec3::new(p.x, y, p.y)
    }

    /// A point of the surface.
    fn top(&self, s: &Station, across: f32) -> (Vec3, Vec3) {
        let (y, shade) = self.face(s, across);
        let y = if s.out {
            self.ground(s, across) - 0.07
        } else {
            self.bed(s, across) + y
        };
        (Self::put(s, across, y), shade)
    }

    /// The station `along` the road, between its rows.
    fn at(&self, along: f32) -> Station {
        let i = self
            .st
            .iter()
            .rposition(|s| s.along <= along)
            .unwrap_or(0)
            .min(self.st.len() - 2);
        let (a, b) = (&self.st[i], &self.st[i + 1]);
        let t = ((along - a.along) / (b.along - a.along).max(1e-5)).clamp(0.0, 1.0);
        let mut ground = a.ground;
        for (g, h) in ground.iter_mut().zip(&b.ground) {
            *g += (h - *g) * t;
        }
        Station {
            mid: a.mid.lerp(b.mid, t),
            side: a.side.lerp(b.side, t).normalize_or(a.side),
            along,
            ground,
            level: a.level + (b.level - a.level) * t,
            out: false,
        }
    }

    /// How far `p` lies within the greater roads it meets (negative: outside), meters.
    fn under(&self, p: Vec3) -> f32 {
        self.others
            .iter()
            .filter(|c| c.over)
            .map(|c| c.half - c.from(p))
            .fold(f32::MIN, f32::max)
    }

    /// Whether another road takes the place of what would stand at `p`.
    fn open(&self, p: Vec3, gap: f32) -> bool {
        self.others.iter().any(|c| c.from(p) < c.half + gap)
    }
}

/// A grid of points over the stations, for one mesh a stretch.
struct Sheet {
    mat: Mat,
    across: usize,
    /// A point and its shade, station by station.
    points: Vec<(Vec3, Vec3)>,
    /// How deep in a greater road each point lies.
    under: Vec<f32>,
}

impl Sheet {
    fn new(
        way: &Way,
        mat: Mat,
        across: usize,
        f: &dyn Fn(&Station, usize) -> (Vec3, Vec3),
    ) -> Self {
        let mut points = Vec::with_capacity(way.st.len() * across);
        let mut under = Vec::with_capacity(way.st.len() * across);
        for s in &way.st {
            for i in 0..across {
                let (mut p, shade) = f(s, i);
                let deep = way.under(p);
                p.y -= 0.075 * smoothstep(0.0, 0.3, deep);
                points.push((p, shade));
                under.push(deep);
            }
        }
        Self {
            mat,
            across,
            points,
            under,
        }
    }

    /// The part of it from station `from` to station `to`.
    fn mesh(&self, from: usize, to: usize) -> Mesh {
        let n = self.across;
        let rows = self.points.len() / n;
        let at = |j: usize, i: usize| self.points[j * n + i].0;
        let mut mesh = Mesh::default();
        for j in from..=to {
            for i in 0..n {
                let (p, shade) = self.points[j * n + i];
                let right = at(j, (i + 1).min(n - 1)) - at(j, i.saturating_sub(1));
                let on = at((j + 1).min(rows - 1), i) - at(j.saturating_sub(1), i);
                let up = right.cross(on).normalize_or(Vec3::Y);
                let mut v = Vertex::new(p, up, p.xz());
                v.color = [shade.x, shade.y, shade.z, 1.0];
                mesh.vertices.push(v);
            }
        }
        for j in from..to {
            for i in 0..n - 1 {
                let hidden = [(j, i), (j, i + 1), (j + 1, i), (j + 1, i + 1)]
                    .iter()
                    .all(|(j, i)| self.under[j * n + i] > 0.4);
                if hidden {
                    continue;
                }
                let a = ((j - from) * n + i) as u32;
                let (b, c, d) = (a + 1, a + n as u32, a + n as u32 + 1);
                mesh.indices.extend([a, b, c, b, d, c]);
            }
        }
        mesh
    }
}

// ------------------------------------------------------------------------ what lies on it

/// A tuft of grass at `at`, `tall` at its highest.
fn tuft(b: &mut Builder, at: Vec3, tall: f32) {
    b.plain();
    let turn = b.rng.range(0.0, TAU);
    let tint = Vec3::new(0.62, 0.85, 0.36) * b.rng.range(0.6, 1.1);
    for i in 0..5 {
        let a = turn + TAU * i as f32 / 5.0 + b.rng.s() * 0.5;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-out.z, 0.0, out.x);
        let (high, lean) = (tall * b.rng.range(0.55, 1.0), tall * b.rng.range(0.25, 0.8));
        let wide = 0.011 + 0.02 * tall;
        let foot = at + out * b.rng.range(0.0, 0.035);
        let blade = |u: f32, v: f32| {
            foot + side * ((u - 0.5) * wide * (1.0 - v * v * 0.85))
                + out * (lean * v * v)
                + Vec3::Y * (high * v)
        };
        let shade = |_: f32, v: f32| tint * (0.6 + 0.6 * v);
        b.add(
            Mat::Leaves,
            &cloth(1, 2, &blade, &shade),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    }
}

/// The way a thing lies along the road at `s`: its long side along it, level across.
fn lie(way: &Way, along: f32, across: f32) -> (Vec3, Quat) {
    let (a, b) = (
        way.top(&way.at(along - 0.2), across).0,
        way.top(&way.at(along + 0.2), across).0,
    );
    let d = b - a;
    let turn = Quat::from_rotation_y((-d.z).atan2(d.x))
        * Quat::from_rotation_z(d.y.atan2(d.xz().length()));
    ((a + b) * 0.5, turn)
}

/// The kerb stones of a street, the grates that drain it and the weeds along both.
fn kerbs(way: &Way, b: &mut Builder, from: f32, to: f32) {
    for side in [-1.0f32, 1.0] {
        let mut a = from + b.rng.range(0.0, 0.1);
        while a < to {
            let long = b.rng.range(0.6, 1.02).min(to - a + 0.2);
            let mid = a + long * 0.5;
            a += long;
            let s = way.at(mid);
            let off = way.edge(&s, side) + 0.09;
            let (p, turn) = lie(way, mid, off * side);
            if way.open(p, 0.22) {
                continue;
            }
            // Here and there one has sunk, and the grass has its place.
            let sunk = b.rng.f() < 0.06;
            let size = Vec3::new(long - 0.018, 0.26, 0.21 + 0.025 * b.rng.s());
            let up = if sunk {
                -0.045
            } else {
                0.075 + 0.009 * b.rng.s()
            };
            let tilt = Quat::from_rotation_x(b.rng.s() * 0.045)
                * Quat::from_rotation_y(b.rng.s() * 0.018)
                * Quat::from_rotation_z(b.rng.s() * 0.012);
            b.vary(0.15);
            b.bevel(Mat::Stone, size, p + Vec3::Y * (up - 0.13), turn * tilt);
            if sunk || b.rng.f() < 0.45 {
                let along = turn * Vec3::X * (b.rng.s() * long * 0.45);
                let out = turn * Vec3::Z * (side * b.rng.range(0.1, 0.2));
                let foot = p + along + out - Vec3::Y * 0.03;
                let tall = b.rng.range(0.09, 0.24);
                tuft(b, foot, tall);
            }
            // Weeds in the gutter, where no foot goes.
            if b.rng.f() < 0.2 {
                let inner = off - b.rng.range(0.13, 0.3);
                let foot = way.top(&s, inner * side).0;
                let tall = b.rng.range(0.03, 0.08);
                tuft(b, foot - Vec3::Y * 0.006, tall);
            }
        }
    }
    // An iron grate over the drain every score of paces, by turns left and right.
    const EVERY: f32 = 19.0;
    let mut n = ((from - 7.0) / EVERY).ceil().max(0.0);
    while way.half > 1.8 && n * EVERY + 7.0 < to {
        let mid = n * EVERY + 7.0;
        let side = if n as i32 % 2 == 0 { 1.0 } else { -1.0 };
        n += 1.0;
        let (p, turn) = lie(way, mid, (way.half - 0.24) * side);
        if way.open(p, 0.8) {
            continue;
        }
        b.plain();
        b.at(p + Vec3::Y * 0.004, turn, |b| {
            b.tinted(Vec3::splat(0.25));
            b.cube(Mat::Iron, Vec3::new(0.5, 0.012, 0.3), Vec3::ZERO);
            b.vary(0.1);
            for z in [-0.15f32, 0.15] {
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.54, 0.03, 0.035),
                    Vec3::new(0.0, 0.006, z),
                );
            }
            for x in 0..7 {
                let x = -0.255 + 0.085 * x as f32;
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.03, 0.028, 0.3),
                    Vec3::new(x, 0.006, 0.0),
                );
            }
        });
    }
    b.plain();
}

/// What grows and lies on a cart track: grass between the ruts and along the edges, stones
/// the wheels threw out, water standing in the ruts where the ground is level.
fn track_goods(way: &Way, b: &mut Builder, from: f32, to: f32) {
    let mut a = from;
    while a < to {
        a += b.rng.range(0.16, 0.42);
        let s = way.at(a);
        let drift = 0.09 * swell(a * 0.3, way.k);
        for (mid, spread, often) in [
            (drift, 0.26, 0.85),
            (-way.edge(&s, -1.0) - 0.12, 0.3, 0.6),
            (way.edge(&s, 1.0) + 0.12, 0.3, 0.6),
        ] {
            if b.rng.f() > often {
                continue;
            }
            let p = way.top(&s, mid + b.rng.s() * spread).0;
            if way.open(p, 0.1) {
                continue;
            }
            let tall = b.rng.range(0.06, if spread < 0.28 { 0.17 } else { 0.27 });
            tuft(b, p - Vec3::Y * 0.01, tall);
        }
        if b.rng.f() < 0.3 {
            let across = b.rng.s() * way.half * 0.85;
            let p = way.top(&s, across).0;
            if !way.open(p, 0.05) {
                let r = b.rng.range(0.035, 0.1);
                let (turn, k) = (b.rng.range(0.0, TAU), b.rng.range(0.0, 9.0));
                b.vary(0.2);
                let size = Vec3::new(r * 1.5, r, r * 1.2);
                boulder(b, p + Vec3::Y * r * 0.1, size, turn, k, 6);
            }
        }
    }
    // Puddles.
    let mut a = from + b.rng.range(0.0, 5.0);
    while a + 2.4 < to {
        let long = b.rng.range(1.1, 2.6);
        let mid = a + long * 0.5;
        a += long + b.rng.range(2.5, 9.0);
        let side = if b.rng.f() < 0.5 { -RUT } else { RUT };
        let (lo, hi) = (way.at(mid - long * 0.5), way.at(mid + long * 0.5));
        let (lo, hi) = (way.top(&lo, side).0.y, way.top(&hi, side).0.y);
        let here = way.at(mid);
        let p = way.top(&here, side).0;
        if (hi - lo).abs() > 0.035 || way.open(p, 0.6) {
            continue;
        }
        let y = lo.max(hi).max(p.y) + 0.018;
        let shape = |u: f32, v: f32| {
            let t = (v - 0.5) * long;
            let s = way.at(mid + t);
            let drift = 0.09 * swell(s.along * 0.3, way.k);
            let wide = 0.2
                * (1.0 - (2.0 * v - 1.0).powi(4)).max(0.0).sqrt()
                * (1.0 + 0.2 * swell(s.along * 3.0, way.k));
            Way::put(&s, side + drift + (u * 2.0 - 1.0) * wide, y)
        };
        b.plain();
        b.add(
            Mat::Puddle,
            &cloth(2, 10, &shape, &|_, _| Vec3::ONE),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
    }
}

/// Flat stones trodden into a path, and the grass that leans in over its edges.
fn path_goods(way: &Way, b: &mut Builder, from: f32, to: f32) {
    let mut a = from;
    while a < to {
        a += b.rng.range(0.22, 0.6);
        let s = way.at(a);
        for side in [-1.0f32, 1.0] {
            if b.rng.f() < 0.6 {
                let off = way.edge(&s, side) + b.rng.range(-0.06, 0.26);
                let p = way.top(&s, off * side).0;
                if !way.open(p, 0.1) {
                    let tall = b.rng.range(0.07, 0.24);
                    tuft(b, p - Vec3::Y * 0.012, tall);
                }
            }
        }
        if b.rng.f() < 0.34 {
            let p = way.top(&s, b.rng.s() * way.half * 0.6).0;
            if !way.open(p, 0.1) {
                let r = b.rng.range(0.13, 0.27);
                let turn = b.rng.range(0.0, TAU);
                let flag: Vec<Vec2> = (0..7)
                    .map(|i| {
                        let a = TAU * (i as f32 + 0.3 * b.rng.s()) / 7.0;
                        Vec2::from_angle(a) * r * b.rng.range(0.78, 1.12) * Vec2::new(1.3, 0.9)
                    })
                    .collect();
                b.vary(0.16);
                let lean = Quat::from_rotation_x(b.rng.s() * 0.03 - FRAC_PI_2);
                let lie = Quat::from_rotation_y(turn) * lean;
                b.prism(Mat::Stone, &flag, 0.07, p - Vec3::Y * 0.022, lie);
            }
        }
    }
}

/// The stones, reeds and rushes along a stream.
fn stream_goods(way: &Way, b: &mut Builder, from: f32, to: f32) {
    let mut a = from;
    while a < to {
        a += b.rng.range(0.25, 0.55);
        let s = way.at(a);
        for side in [-1.0f32, 1.0] {
            let off = way.edge(&s, side) + b.rng.range(-0.22, 0.4);
            let y = way.bank(&s, off).0;
            let p = Way::put(&s, off * side, y);
            if way.open(p, 0.1) {
                continue;
            }
            if b.rng.f() < 0.72 {
                let r = 0.14 + 0.32 * b.rng.f().powi(2);
                let size = Vec3::new(
                    r * b.rng.range(1.0, 1.7),
                    r * 0.8,
                    r * b.rng.range(0.9, 1.3),
                );
                let (turn, k) = (b.rng.range(0.0, TAU), b.rng.range(0.0, 9.0));
                b.vary(0.2);
                boulder(b, p + Vec3::Y * r * 0.12, size, turn, k, 8);
            }
            if b.rng.f() < 0.45 {
                let foot = p + Vec3::new(b.rng.s(), 0.0, b.rng.s()) * 0.14;
                let tall = b.rng.range(0.16, 0.5);
                tuft(b, foot, tall);
            }
            // Reeds stand together, a clump every few paces.
            if swell(a * 0.6, way.k + side * 3.0) > 0.35 {
                for _ in 0..3 {
                    let foot = p + Vec3::new(b.rng.s(), 0.0, b.rng.s()) * 0.22;
                    let lean = Vec3::new(b.rng.s(), 0.0, b.rng.s()) * 0.2;
                    let tall = b.rng.range(0.7, 1.35);
                    let tint = Vec3::new(0.62, 0.7, 0.34) * b.rng.range(0.7, 1.15);
                    crate::pieces::yard::blade(b, foot, tall, 0.028, lean, tint);
                }
            }
        }
    }
}

impl Way<'_> {
    /// How high the water of a stream stands at `s`.
    fn water(&self, s: &Station) -> f32 {
        let hold = |u: f32| self.ground(s, u * self.half);
        [-1.0, -0.5, 0.0, 0.5, 1.0]
            .into_iter()
            .map(hold)
            .fold(s.level, f32::max)
            + 0.1
    }

    /// A stream's bank `off` its middle (the higher of the two sides'): its height and shade.
    fn bank(&self, s: &Station, off: f32) -> (f32, Vec3) {
        let water = self.water(s);
        let edge = self.half;
        let g = self.ground(s, off).max(self.ground(s, -off));
        let crest = (water + 0.09).max(g + 0.1);
        let rise = smoothstep(edge - 0.25, edge + 0.28, off);
        let fall = smoothstep(edge + 0.36, edge + BANK, off);
        let lump = 0.03 * patch(off * 3.0, s.along * 1.4, self.k);
        let y = (water - 0.11) * (1.0 - rise) + (crest + lump) * rise;
        let shade = Vec3::splat(0.55 + 0.5 * rise).lerp(Vec3::new(0.5, 0.6, 0.32), fall);
        (y + (g - 0.08 - y) * fall, shade)
    }
}

impl Way<'_> {
    /// Which side of a strand the water is on (-1 left, 1 right): the lower one.
    fn seaward(&self) -> f32 {
        let fall: f32 = self
            .st
            .iter()
            .map(|s| s.ground[0] - s.ground[ACROSS - 1])
            .sum();
        if fall < 0.0 { -1.0 } else { 1.0 }
    }

    /// A strand `off` its middle toward the water: how high it lies, and its shade.
    fn strand(&self, s: &Station, off: f32, sea: f32) -> (Vec3, Vec3) {
        let (a, k) = (s.along, self.k);
        let across = off * sea;
        let g = self.ground(s, across);
        let edge = self.edge(s, -sea);
        // It runs out under the grass on one side and under the water on the other.
        let fall = smoothstep(-edge + 0.9, -edge - 0.5, off).max(smoothstep(
            self.half - 0.6,
            self.half + 0.6,
            off,
        ));
        let ridge = 0.03 * bell(off + 2.1 + 0.5 * swell(a * 0.3, k), 0.5);
        let y = 0.1 + ridge + 0.016 * patch(off * 0.9, a * 0.8, k) - 0.24 * fall;
        let y = if s.out { g - 0.12 } else { g + y };
        // Wet where the last wave ran up, shingle in bands above that, dry sand by the grass.
        let run = 0.5 * swell(a * 0.45, k + 1.0);
        let wet = smoothstep(-1.7, -0.7, off + run);
        let stony = smoothstep(0.1, 0.7, patch(off * 0.8, a * 0.23, k + 2.0));
        let sand = Vec3::new(1.0, 0.93, 0.78).lerp(Vec3::new(0.74, 0.72, 0.68), 0.7 * stony);
        let tone = 1.0 + 0.07 * patch(off * 1.7, a * 1.1, k + 5.0);
        let turf = smoothstep(-edge + 0.9, -edge, off);
        // (Damp, and full of crumbs of it, where the weed lies.)
        let line = bell(off + 2.1 + 0.5 * swell(a * 0.3, k), 0.3) * patch(a * 1.3, off, k + 3.0);
        let sand = sand * (1.0 - 0.35 * line.max(0.0));
        let shade = (sand * tone * (1.0 - 0.45 * wet)).lerp(Vec3::new(0.5, 0.5, 0.28), turf);
        (Self::put(s, across, y), shade)
    }
}

/// A handful of weed the tide left: brown ribbons, limp on the sand and over each other.
fn wrack(b: &mut Builder, at: Vec3) {
    // (Bladder wrack is olive while it is wet, and nearly black when it has dried.)
    let dry = b.rng.f();
    let dye = Vec3::new(0.09, 0.075, 0.022).lerp(Vec3::new(0.035, 0.024, 0.014), dry);
    let first = b.rng.range(0.0, TAU);
    for i in 0..4 + b.rng.pick(3) {
        let to = Vec2::from_angle(first + i as f32 * 2.4 + b.rng.s() * 0.5);
        let from = to * b.rng.range(-0.16, 0.05);
        let (long, wide) = (b.rng.range(0.12, 0.4), b.rng.range(0.014, 0.034));
        let (k, bend) = (b.rng.range(0.0, TAU), b.rng.s() * 0.5);
        let lift = 0.006 + 0.004 * i as f32;
        let ribbon = |u: f32, v: f32| {
            let sway = 0.035 * (v * 7.0 + k).sin() + bend * long * v * v;
            let half = (u - 0.5) * wide * (1.0 - (v * 2.0 - 1.0).powi(4) * 0.7);
            let on = from + to * (long * v) + to.perp() * (sway + half);
            let up = lift + 0.007 * (v * 9.0 + k * 2.0).sin() + 0.3 * half;
            at + Vec3::new(on.x, up, on.y)
        };
        b.tinted(dye * b.rng.range(0.7, 1.35));
        let weed = cloth(1, 5, &ribbon, &|_, _| Vec3::ONE);
        b.add(Mat::Linen, &weed, Vec3::ZERO, Quat::IDENTITY);
    }
    b.plain();
}

/// A tree the sea has had for years, lying `along` the strand at `at`: bent, thicker at its
/// foot, its branches broken off short, bleached to silver.
fn driftwood(b: &mut Builder, at: Vec3, along: Vec3) {
    let (half, r) = (b.rng.range(0.4, 1.4), b.rng.range(0.045, 0.11));
    let across = Vec3::new(along.z, 0.0, -along.x);
    let (k, bend) = (b.rng.range(0.0, TAU), b.rng.range(0.03, 0.12) * half);
    let trunk = |u: f32| {
        at + along * (half * u)
            + across * (bend * (u * 2.3 + k).sin() + bend * 0.35 * (u * 6.1 + k).sin())
            + Vec3::Y * (r * 0.62 + 0.02 * (u * 3.0 + k).cos().max(0.0))
    };
    // (The boards' own brown is dark: this is what makes a pale grey of it.)
    let silver = Vec3::new(5.2, 10.4, 20.5) * b.rng.range(0.8, 1.1);
    let thick = |u: f32| r * (1.0 - 0.28 * u + 0.09 * (u * 11.0 + k).sin());
    b.tinted(silver);
    limb(b, &trunk, &thick, 12, 8);
    for i in 0..1 + b.rng.pick(3) {
        let u = b.rng.range(-0.55, 0.75);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let foot = trunk(u);
        let way = (along * b.rng.range(0.3, 1.0)
            + across * side * b.rng.range(0.5, 1.0)
            + Vec3::Y * b.rng.range(0.1, 0.8))
        .normalize();
        let long = half * b.rng.range(0.16, 0.42);
        let twig = |v: f32| {
            let v = v * 0.5 + 0.5;
            foot + way * (long * v) + along * (0.18 * long * v * v)
        };
        let thin = thick(u) * b.rng.range(0.35, 0.55);
        b.tinted(silver * b.rng.range(0.75, 1.05));
        limb(b, &twig, &|v| thin * (0.8 - 0.35 * v), 4, 6);
    }
    b.plain();
}

/// Round wood along `line`, as thick as `thick` says, from -1 to 1, its ends worn round.
fn limb(
    b: &mut Builder,
    line: &dyn Fn(f32) -> Vec3,
    thick: &dyn Fn(f32) -> f32,
    n: usize,
    sides: u32,
) {
    let mut mesh = Mesh::default();
    let mut run = 0.0;
    let mut last = line(-1.0);
    // (Two rings more at each end, where it closes.)
    let rings: Vec<(f32, f32)> = [(-1.0, 0.0), (-0.995, 0.62)]
        .into_iter()
        .chain((1..n).map(|i| (i as f32 / n as f32 * 2.0 - 1.0, 1.0)))
        .chain([(0.995, 0.62), (1.0, 0.0)])
        .collect();
    for (j, &(u, share)) in rings.iter().enumerate() {
        let p = line(u);
        run += p.distance(last);
        last = p;
        let way = (line((u + 0.05).min(1.0)) - line((u - 0.05).max(-1.0))).normalize_or(Vec3::X);
        let side = way.cross(Vec3::Y).normalize_or(Vec3::Z);
        let up = side.cross(way);
        let (r, end) = (thick(u), (1.0 - share) * u.signum());
        for i in 0..=sides {
            let (sin, cos) = (TAU * i as f32 / sides as f32).sin_cos();
            // (Not quite round, and no two rings alike.)
            let knot = 1.0 + 0.09 * (3.0 * cos + 2.0 * sin + u * 9.0).sin();
            let out = side * cos + up * sin;
            let normal = (out * share + way * end).normalize_or(out);
            let uv = Vec2::new(i as f32 / sides as f32 * TAU * r, run) / crate::grain::LENGTH;
            let mut v = Vertex::new(p + out * (r * share * knot), normal, uv);
            let dark = 0.72 + 0.28 * knot * (0.5 + 0.5 * sin).max(0.3);
            v.color = [dark, dark, dark, 1.0];
            mesh.vertices.push(v);
        }
        if j > 0 {
            let row = sides + 1;
            let at = j as u32 * row;
            for i in 0..sides {
                let (a, c) = (at + i, at + i + 1);
                mesh.indices.extend([a - row, a, c - row, a, c, c - row]);
            }
        }
    }
    b.add(Mat::Sawn(Wood::Boards), &mesh, Vec3::ZERO, Quat::IDENTITY);
}

/// What the sea leaves on a strand: pebbles in bands, a line of weed as far as the last tide
/// came, a grey log here and there, and the first grass above.
fn strand_goods(way: &Way, b: &mut Builder, from: f32, to: f32) {
    let sea = way.seaward();
    let mut a = from;
    while a < to {
        a += b.rng.range(0.14, 0.4);
        let s = way.at(a);
        let stones = 1 + b.rng.pick(3);
        for _ in 0..stones {
            let off = b.rng.range(-0.86, 0.3) * way.half;
            let stony = patch(off * 0.8, s.along * 0.23, way.k + 2.0);
            if stony < 0.1 && b.rng.f() < 0.8 {
                continue;
            }
            let p = way.strand(&s, off, sea).0;
            if way.open(p, 0.05) {
                continue;
            }
            let large = b.rng.f() < 0.05;
            let r = b.rng.range(0.03, 0.085) * if large { 3.0 } else { 1.0 };
            let (turn, k) = (b.rng.range(0.0, TAU), b.rng.range(0.0, 9.0));
            b.vary(0.25);
            let size = Vec3::new(r * 1.6, r * 0.8, r * 1.2);
            boulder(b, p + Vec3::Y * r * 0.1, size, turn, k, 6);
        }
        // Weed, thrown up in a line that wanders.
        if b.rng.f() < 0.75 {
            let off = -2.1 - 0.5 * swell(s.along * 0.3, way.k) + b.rng.s() * b.rng.f() * 0.5;
            let p = way.strand(&s, off, sea).0;
            if !way.open(p, 0.1) {
                wrack(b, p);
            }
        }
        // The first grass, in tufts.
        if b.rng.f() < 0.8 {
            let off = -way.edge(&s, -sea) + b.rng.range(-0.3, 0.9);
            let p = way.strand(&s, off, sea).0;
            if !way.open(p, 0.1) {
                let tall = b.rng.range(0.12, 0.42);
                tuft(b, p - Vec3::Y * 0.012, tall);
            }
        }
    }
    // Driftwood.
    let mut a = from + b.rng.range(0.0, 14.0);
    while a < to {
        let s = way.at(a);
        a += b.rng.range(9.0, 22.0);
        let off = b.rng.range(-0.75, -0.35) * way.half;
        let p = way.strand(&s, off, sea).0;
        if way.open(p, 1.2) {
            continue;
        }
        let along = Vec3::new(s.side.y, 0.0, -s.side.x);
        let turn = Quat::from_rotation_y(b.rng.s() * 0.6);
        driftwood(b, p, turn * along);
    }
    b.plain();
}

/// The grass of a stretch of road: turf leaning in over both its edges, and between the ruts
/// of a track. It thins out into whatever grows beyond.
fn verge(way: &Way, from: usize, to: usize) -> (Vec3, GrassField) {
    const CELL_M: f32 = 0.34;
    let wide = way.half + 1.9;
    let sea = way.seaward();
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for s in &way.st[from..=to] {
        (lo, hi) = (lo.min(s.mid - wide), hi.max(s.mid + wide));
    }
    let (mid, size) = ((lo + hi) * 0.5, hi - lo);
    let base = way.st[(from + to) / 2].level;
    let n = (size / CELL_M).ceil().max(Vec2::splat(2.0));
    let style = GrassStyle {
        blades_per_m2: 760.0,
        height: match way.sort {
            Sort::Street => 0.13,
            Sort::Path => 0.17,
            Sort::Track => 0.2,
            Sort::Stream => 0.34,
            Sort::Strand => 0.3,
        },
        width: 0.009,
        clump_height: 0.45,
        bloom: 0.014,
        bloom_length: 0.0,
        bloom_size: 0.016,
        bloom_color: [0.75, 0.74, 0.62],
        draw_distance: 70.0,
        ..GrassStyle::meadow()
    };
    let field = GrassField::flat(size.x, size.y).with_style(style).sample(
        [n.x as u32 + 1, n.y as u32 + 1],
        |x, z| {
            let p = mid + Vec2::new(x, z);
            // The place along the road nearest to it.
            let mut best = (f32::MAX, 0.0f32, 0.0f32, false);
            for i in from..to {
                let (a, b) = (&way.st[i], &way.st[i + 1]);
                let d = b.mid - a.mid;
                let t = (p - a.mid).dot(d) / d.length_squared().max(1e-6);
                let past = (i == from && t < 0.0) || (i + 1 == to && t > 1.0);
                let t = t.clamp(0.0, 1.0);
                let away = p - a.mid.lerp(b.mid, t);
                if away.length_squared() < best.0 {
                    let across = away.dot(a.side.lerp(b.side, t));
                    best = (
                        away.length_squared(),
                        a.along + (b.along - a.along) * t,
                        across,
                        past,
                    );
                }
            }
            let (_, along, across, past) = best;
            let s = way.at(along);
            let side = across.signum();
            let off = across.abs();
            let edge = way.edge(&s, side);
            let g = way.ground(&s, across);
            let (top, thick) = match way.sort {
                Sort::Street => {
                    let grown = smoothstep(edge + 0.14, edge + 0.32, off);
                    (g, grown * (1.0 - smoothstep(edge + 0.8, edge + 1.7, off)))
                }
                Sort::Track => {
                    let drift = 0.09 * swell(along * 0.3, way.k);
                    let ridge =
                        0.95 * bell(across - drift, 0.33) * (0.75 + 0.35 * swell(along, way.k));
                    let grown = smoothstep(edge - 0.32, edge + 0.3, off);
                    let out = 1.0 - smoothstep(edge + 0.8, edge + 1.7, off);
                    (way.top(&s, across).0.y.max(g), ridge.max(grown * out))
                }
                Sort::Path => {
                    let grown = smoothstep(edge - 0.16, edge + 0.3, off);
                    let out = 1.0 - smoothstep(edge + 0.6, edge + 1.5, off);
                    (way.top(&s, across).0.y.max(g), 0.95 * grown * out)
                }
                Sort::Stream => {
                    let grown = smoothstep(way.half + 0.1, way.half + 0.5, off);
                    let out = 1.0 - smoothstep(way.half + 1.0, way.half + 1.8, off);
                    (way.bank(&s, off).0.max(g), 0.9 * grown * out)
                }
                Sort::Strand if side == sea => (g, 0.0),
                Sort::Strand => {
                    let grown = smoothstep(edge - 0.8, edge + 0.4, off);
                    let out = 1.0 - smoothstep(edge + 0.8, edge + 1.7, off);
                    (way.strand(&s, -off, sea).0.y.max(g), 0.8 * grown * out)
                }
            };
            let point = Vec3::new(p.x, top, p.y);
            let patchy = 0.8 + 0.4 * patch(p.x * 0.9, p.y * 0.9, way.k);
            let thick = if past || way.open(point, 0.15) {
                0.0
            } else {
                (thick * patchy).clamp(0.0, 1.0)
            };
            (
                top - base,
                thick,
                0.2 + 0.15 * patch(p.x * 0.4, p.y * 0.4, way.k + 2.0),
            )
        },
    );
    (Vec3::new(mid.x, base, mid.y), field)
}

/// Builds a road, a mesh for every material of every stretch. `plain`: only what shows where
/// it goes (a ghost).
pub fn raise(road: &KitRoad, others: &[Crossing], plain: bool) -> Vec<Stretch> {
    let Some(sort) = road.sort() else {
        return Vec::new();
    };
    if road.rows.len() < 2 {
        return Vec::new();
    }
    let way = Way::new(road, sort, others);
    let half = way.half;
    let mut sheets = Vec::new();
    match sort {
        Sort::Street => {
            const N: usize = 13;
            sheets.push(Sheet::new(&way, Mat::Cobbles, N, &|s, i| {
                way.top(s, (i as f32 / (N - 1) as f32 * 2.0 - 1.0) * half)
            }));
            for side in [-1.0f32, 1.0] {
                sheets.push(Sheet::new(&way, Mat::Soil, 4, &|s, i| {
                    // From under the kerb out into the grass.
                    let i = if side > 0.0 { i } else { 3 - i };
                    let out = [0.0, 0.2, 0.34, 0.56][i]
                        * (1.0 + 0.24 * swell(s.along * 1.1, way.k + side));
                    let off = (half + out) * side;
                    let (g, bed) = (way.ground(s, off), way.bed(s, off));
                    let y = match i {
                        0 => bed + 0.03,
                        1 => bed + 0.035 + 0.012 * swell(s.along * 2.0, way.k),
                        2 => g.max(bed - 0.04) + 0.015,
                        _ => g - 0.07,
                    };
                    let y = if s.out { g - 0.07 } else { y };
                    let green = i as f32 / 3.0;
                    let shade =
                        Vec3::splat(0.85).lerp(Vec3::new(0.72, 1.0, 0.4), green.min(0.6) / 0.6);
                    (Way::put(s, off, y), shade)
                }));
            }
        }
        Sort::Track | Sort::Path => {
            const TRACK: [f32; 8] = [0.0, 0.22, 0.44, 0.6, 0.74, 0.88, 1.06, 1.26];
            let mut cols: Vec<f32> = match sort {
                Sort::Track => TRACK.iter().map(|c| c * (half / 1.7).max(0.75)).collect(),
                _ => [0.0, 0.32, 0.64].iter().map(|c| c * half).collect(),
            };
            let inner = cols.len();
            cols.extend([1.0, 1.25, 1.5]);
            let n = cols.len() * 2 - 1;
            sheets.push(Sheet::new(&way, Mat::Gravel, n, &|s, i| {
                let c = i as isize - (cols.len() as isize - 1);
                let (side, i) = (if c < 0 { -1.0 } else { 1.0 }, c.unsigned_abs());
                let off = if i < inner {
                    cols[i]
                } else {
                    let edge = way.edge(s, side);
                    [edge, edge + 0.3, edge + 0.6][i - inner].max(cols[inner - 1] + 0.04)
                };
                way.top(s, off * side)
            }));
        }
        Sort::Strand => {
            const N: usize = 17;
            let sea = way.seaward();
            sheets.push(Sheet::new(&way, Mat::Sand, N, &|s, i| {
                let across = (i as f32 / (N - 1) as f32 * 2.0 - 1.0) * (half + 0.6);
                way.strand(s, across * sea, sea)
            }));
        }
        Sort::Stream => {
            let bank = |s: &Station, off: f32, side: f32| {
                let (y, shade) = way.bank(s, off);
                let y = if s.out { way.ground(s, off) - 0.12 } else { y };
                (Way::put(s, off * side, y), shade)
            };
            for side in [-1.0f32, 1.0] {
                sheets.push(Sheet::new(&way, Mat::Soil, 8, &|s, i| {
                    let i = if side > 0.0 { i } else { 7 - i };
                    let t = i as f32 / 7.0;
                    let edge = way.edge(s, side) - half;
                    bank(s, half - 0.35 + (BANK + 0.35) * t + edge * (1.0 - t), side)
                }));
            }
            let level = |s: &Station, i: usize, y: f32| {
                let across = (i as f32 / 6.0 * 2.0 - 1.0) * (half + 0.12);
                let y = if s.out {
                    way.ground(s, across) - 0.15
                } else {
                    y
                };
                Way::put(s, across, y)
            };
            sheets.push(Sheet::new(&way, Mat::Gravel, 7, &|s, i| {
                let y = way.water(s) - 0.078 + 0.014 * patch(i as f32, s.along * 1.7, way.k);
                let tone = 0.62 + 0.14 * patch(i as f32 * 0.7, s.along, way.k + 1.0);
                (level(s, i, y), Vec3::new(1.0, 0.95, 0.78) * tone)
            }));
            sheets.push(Sheet::new(&way, Mat::StreamWater, 7, &|s, i| {
                let ripple = 0.012 * patch(i as f32 * 1.9, s.along * 2.6, way.k + 2.0);
                (
                    level(s, i, way.water(s) + ripple),
                    Vec3::new(0.3, 0.33, 0.24),
                )
            }));
        }
    }
    let last = way.st.len() - 1;
    let mut out = Vec::new();
    let mut from = 0;
    while from < last {
        let to = if from + STRETCH + 6 >= last {
            last
        } else {
            from + STRETCH
        };
        let mut meshes: Vec<(Mat, Mesh)> = Vec::new();
        for sheet in &sheets {
            let mesh = sheet.mesh(from, to);
            match meshes.iter_mut().find(|(m, _)| *m == sheet.mat) {
                Some((_, all)) => join(all, &mesh),
                None => meshes.push((sheet.mat, mesh)),
            }
        }
        // (One walks on the road's own surface; into a stream one steps.)
        let walk = (sort != Sort::Stream && !plain).then(|| {
            let (mat, m) = &meshes[0];
            let points = m.vertices.iter().map(|v| Vec3::from(v.position)).collect();
            let faces = m.indices.as_chunks::<3>().0.to_vec();
            (*mat, points, faces)
        });
        if !plain {
            let mut b = Builder::new(road.seed.wrapping_mul(97).wrapping_add(from as u32));
            b.rng = Rng::new(
                road.seed
                    .wrapping_mul(97)
                    .wrapping_add(from as u32 * 13 + 5),
            );
            let (a, z) = (way.st[from.max(1)].along, way.st[to.min(last - 1)].along);
            match sort {
                Sort::Street => kerbs(&way, &mut b, a, z),
                Sort::Track => track_goods(&way, &mut b, a, z),
                Sort::Path => path_goods(&way, &mut b, a, z),
                Sort::Stream => stream_goods(&way, &mut b, a, z),
                Sort::Strand => strand_goods(&way, &mut b, a, z),
            }
            meshes.extend(b.meshes.into_iter().map(|(mat, _, m)| (mat, m)));
        }
        meshes.retain(|(_, m)| !m.indices.is_empty());
        out.push(Stretch {
            meshes,
            walk: walk.filter(|(_, _, f): &(_, _, Vec<[u32; 3]>)| !f.is_empty()),
            grass: (!plain && !road.bare).then(|| verge(&way, from, to)),
        });
        from = to;
    }
    out
}

fn join(all: &mut Mesh, m: &Mesh) {
    let base = all.vertices.len() as u32;
    all.vertices.extend_from_slice(&m.vertices);
    all.indices.extend(m.indices.iter().map(|i| i + base));
}

// -------------------------------------------------------------------------- in the scene

/// A road whose meshes are built.
#[derive(Component, Debug, Clone, Copy)]
pub struct KitRoadBuilt {
    ghost: bool,
}

/// What a road was built as: where it lies, and the meshes that are its alone.
pub struct Laid {
    low: DVec3,
    high: DVec3,
    meshes: Vec<Handle<Mesh>>,
}

type Roads<'a> = (
    Entity,
    &'a KitRoad,
    &'a Transform,
    Option<&'a KitRoadBuilt>,
    Option<&'a Children>,
    Has<KitGhost>,
);

/// Roads that are new or changed.
type Stale = Or<(Changed<KitRoad>, Without<KitRoadBuilt>)>;

/// Builds the roads that are new or changed, and those that meet them again.
#[allow(clippy::too_many_arguments)]
pub fn lay_roads(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    surfaces: Option<Res<engine_world::SurfaceMaterials>>,
    changed: Query<Entity, Stale>,
    mut gone: RemovedComponents<KitRoad>,
    roads: Query<Roads>,
    parts: Query<(), With<KitPart>>,
    mut laid: Local<HashMap<Entity, Laid>>,
) {
    let mut stale: HashSet<Entity> = changed.iter().filter(|e| roads.contains(*e)).collect();
    let mut felt: Vec<(DVec3, DVec3)> = Vec::new();
    for e in gone.read() {
        if roads.contains(e) {
            continue;
        }
        if let Some(l) = laid.remove(&e) {
            felt.push((l.low, l.high));
            for h in l.meshes {
                meshes.remove(h);
            }
        }
    }
    if stale.is_empty() && felt.is_empty() {
        return;
    }
    let bounds = |road: &KitRoad, at: &Transform| {
        let (lo, hi) = road.bounds();
        (
            at.translation + lo.as_dvec3(),
            at.translation + hi.as_dvec3(),
        )
    };
    // (A ghost shows where a road would go; the real ones do not make way for it yet.)
    for (e, road, at, _, _, ghost) in &roads {
        if stale.contains(&e) && !ghost {
            felt.push(bounds(road, at));
            felt.extend(laid.get(&e).map(|l| (l.low, l.high)));
        }
    }
    let meet =
        |a: &(DVec3, DVec3), b: &(DVec3, DVec3)| a.0.cmple(b.1).all() && b.0.cmple(a.1).all();
    for (e, road, at, _, _, ghost) in &roads {
        if !ghost && road.rows.len() > 1 {
            let b = bounds(road, at);
            if felt.iter().any(|f| meet(f, &b)) {
                stale.insert(e);
            }
        }
    }
    for (e, road, at, built, children, ghost) in &roads {
        if !stale.contains(&e) {
            continue;
        }
        let here = bounds(road, at);
        let rank = |r: &KitRoad, t: &Transform| {
            let p = t.translation;
            (
                r.sort(),
                (r.width * 100.0) as i64,
                (p.x * 100.0) as i64,
                (p.z * 100.0) as i64,
            )
        };
        let others: Vec<Crossing> = roads
            .iter()
            .filter(|(o, r, t, _, _, g)| {
                *o != e && !ghost && !g && r.rows.len() > 1 && meet(&bounds(r, t), &here)
            })
            .map(|(_, r, t, _, _, _)| {
                let shift = (t.translation - at.translation).as_vec3();
                Crossing {
                    line: r.line().into_iter().map(|p| p + shift).collect(),
                    half: r.width * 0.5,
                    over: rank(r, t) > rank(road, at),
                }
            })
            .collect();
        for c in children.into_iter().flat_map(|c| c.iter()) {
            if parts.contains(c) {
                commands.entity(c).despawn();
            }
        }
        let mut mine = Vec::new();
        for stretch in raise(road, &others, ghost) {
            for (mat, mesh) in stretch.meshes {
                let h = meshes.add(mesh);
                mine.push(h);
                let look = if ghost {
                    crate::ghost_material()
                } else {
                    material(mat)
                };
                let mut r = MeshRenderer::new(MeshRef::Handle(h), MaterialRef::Inline(look));
                r.cast_shadows = !ghost && mat.casts_shadow() && mat != Mat::StreamWater;
                commands.spawn((KitPart, Transform::IDENTITY, r, ChildOf(e)));
            }
            if let Some((mid, field)) = stretch.grass {
                let at = Transform::from_translation(mid.as_dvec3());
                commands.spawn((KitPart, at, field, ChildOf(e)));
            }
            if let Some((mat, vertices, indices)) = stretch.walk {
                let mut collider = Collider {
                    shape: ColliderShape::TriMesh {
                        vertices: vertices.into(),
                        indices: indices.into(),
                    },
                    ..Default::default()
                };
                if let Some(s) = &surfaces {
                    collider.surface = s.id_or_default(mat.surface());
                }
                commands.spawn((
                    KitPart,
                    Transform::IDENTITY,
                    RigidBody::fixed(),
                    collider,
                    ChildOf(e),
                ));
            }
        }
        let now = Laid {
            low: here.0,
            high: here.1,
            meshes: mine,
        };
        if let Some(was) = laid.insert(e, now) {
            for h in was.meshes {
                meshes.remove(h);
            }
        }
        if built.is_none_or(|b| b.ghost != ghost) {
            commands.entity(e).insert(KitRoadBuilt { ghost });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [(&str, f32); 6] = [
        ("strand", 10.0),
        ("street", 4.6),
        ("track", 3.4),
        ("path", 1.6),
        ("garden", 1.1),
        ("stream", 2.2),
    ];

    fn hills(p: Vec3) -> f32 {
        p.x * 0.09 - p.z * 0.14 + 0.35 * (p.x * 0.35).sin() + 0.25 * (p.z * 0.5).cos()
    }

    fn road(kind: &str, width: f32, line: &[Vec3]) -> KitRoad {
        KitRoad::lay(kind, width, 7, line, &mut |p| hills(p))
    }

    const BEND: [Vec3; 4] = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(18.0, 0.0, 3.0),
        Vec3::new(30.0, 0.0, 16.0),
        Vec3::new(34.0, 0.0, 40.0),
    ];

    #[test]
    fn no_ground_shows_through_a_road_across_a_slope() {
        for (kind, width) in KINDS {
            // (What is wider takes its bends wider.)
            let bend = BEND.map(|p| p * (width / 4.6).max(1.0));
            let r = road(kind, width, &bend);
            let stretches = raise(&r, &[], false);
            assert!(
                stretches.len() >= 2,
                "{kind}: {} stretches",
                stretches.len()
            );
            let line = r.line();
            let (mut seen, mut buried) = (0, 0);
            for s in &stretches {
                let (_, m) = &s.meshes[if kind == "stream" { 1 } else { 0 }];
                for v in &m.vertices {
                    let p = Vec3::from(v.position);
                    let near = line.iter().map(|l| l.xz().distance(p.xz()));
                    let ends = p
                        .xz()
                        .distance(line[0].xz())
                        .min(p.xz().distance(bend[3].xz()));
                    if near.fold(f32::MAX, f32::min) < width * 0.36
                        && ends > (width * 0.42).max(2.5)
                    {
                        seen += 1;
                        buried += (p.y < hills(p) + 0.004) as u32;
                    }
                    assert!(Vec3::from(v.normal).y > 0.5, "{kind}: a face turned over");
                }
            }
            assert!(
                seen > 100 && buried == 0,
                "{kind}: {buried} of {seen} buried"
            );
        }
    }

    #[test]
    fn a_road_costs_a_few_hundred_triangles_a_meter() {
        for (kind, width) in KINDS {
            let r = road(kind, width, &BEND);
            let len = r.rows.len() as f32 * STEP;
            let all: usize = raise(&r, &[], false)
                .iter()
                .flat_map(|s| s.meshes.iter().map(|(_, m)| m.indices.len() / 3))
                .sum();
            let each = all as f32 / len;
            println!("{kind}: {each:.0} triangles a meter");
            assert!(each < 900.0, "{kind}: {each} a meter");
        }
    }

    #[test]
    fn a_lane_runs_in_under_the_street_it_meets() {
        let street = road(
            "street",
            4.6,
            &[Vec3::new(-20.0, 0.0, 0.0), Vec3::new(20.0, 0.0, 0.0)],
        );
        let lane = road("track", 3.4, &[Vec3::ZERO, Vec3::new(0.0, 0.0, 24.0)]);
        let meets = |r: &KitRoad, over| {
            [Crossing {
                line: r.line(),
                half: r.width * 0.5,
                over,
            }]
        };
        // Nothing of the lane is left in the middle of the street.
        let drawn = |s: &Stretch, inside: &dyn Fn(Vec3) -> bool| {
            s.meshes.iter().any(|(_, m)| {
                m.indices
                    .iter()
                    .any(|i| inside(Vec3::from(m.vertices[*i as usize].position)))
            })
        };
        let lanes = raise(&lane, &meets(&street, true), false);
        assert!(!drawn(&lanes[0], &|p| p.z.abs() < 0.8));
        assert!(drawn(&lanes[0], &|p| p.z > 3.0));
        // And no kerb stone stands in the mouth of the lane, though they do beside it.
        let streets = raise(&street, &meets(&lane, false), false);
        let kerb = |inside: &dyn Fn(Vec3) -> bool| {
            streets.iter().any(|s| {
                let of = s.meshes.iter().filter(|(mat, _)| *mat == Mat::Stone);
                of.flat_map(|(_, m)| &m.vertices)
                    .any(|v| inside(Vec3::from(v.position)))
            })
        };
        assert!(!kerb(&|p| p.z > 0.0 && p.x.abs() < 1.2));
        assert!(kerb(&|p| p.z > 0.0 && p.x > 3.0));
        assert!(kerb(&|p| p.z < 0.0 && p.x.abs() < 1.2));
    }
}
