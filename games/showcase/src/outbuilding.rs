//! Yards and outbuildings for games, in the village's materials: coursed rubble walls with
//! coping stones, lean-to (single-pitch) tiled roofs with their rafters, rows of posts under a
//! plate with knee braces, and boarded walls.
//!
//! A game gathers pieces into a [`Kit`], each placed by a transform in the kit's frame
//! ([`Kit::place`]), and spawns the kit's parts as one [`crate::cottage::Cottage`]. The pieces
//! are drawn only: the game keeps its own colliders (its wall boxes stand inside the stones).

use std::f32::consts::PI;

use engine::core::math::{Rng, hash01, smoothstep};
use engine::prelude::*;
use engine::render::Vertex;

use crate::texgen::{TILE_EXPOSURE, TILE_ROWS, TILE_WIDTH, TILES_ACROSS};
use crate::village::{Mb, Part};

/// Pieces gathered into one mesh per material part.
#[derive(Default)]
pub struct Kit {
    m: Vec<(Part, Mb)>,
}

impl Kit {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn get(&mut self, part: Part) -> &mut Mb {
        let i = match self.m.iter().position(|(p, _)| *p == part) {
            Some(i) => i,
            None => {
                self.m.push((part, Mb::new(false)));
                self.m.len() - 1
            }
        };
        &mut self.m[i].1
    }

    /// Build pieces with `f` in their own frame and move them by `at` (a rigid transform) into
    /// the kit's.
    pub fn place(&mut self, at: Mat4, f: impl FnOnce(&mut Kit)) {
        let marks: Vec<(Part, usize)> = self
            .m
            .iter()
            .map(|(p, mb)| (*p, mb.mesh.vertices.len()))
            .collect();
        f(self);
        for (part, mb) in &mut self.m {
            let from = marks.iter().find(|(p, _)| p == part).map_or(0, |(_, n)| *n);
            for v in &mut mb.mesh.vertices[from..] {
                v.position = at.transform_point3(Vec3::from(v.position)).to_array();
                v.normal = at
                    .transform_vector3(Vec3::from(v.normal))
                    .normalize_or(Vec3::Y)
                    .to_array();
            }
        }
    }

    /// Darken or lighten everything built so far by `f` of each point in the kit's frame (1:
    /// as built), as soot over a burnt opening or damp at a wall's foot.
    pub fn shade(&mut self, f: impl Fn(Vec3) -> f32) {
        for (_, mb) in &mut self.m {
            for v in &mut mb.mesh.vertices {
                let m = f(Vec3::from(v.position)).max(0.0);
                for c in &mut v.color[..3] {
                    *c *= m;
                }
            }
        }
    }

    /// The kit's meshes, one per part.
    pub fn finish(self) -> Vec<(Part, Mesh)> {
        self.m
            .into_iter()
            .filter(|(_, mb)| !mb.mesh.indices.is_empty())
            .map(|(p, mb)| (p, mb.mesh))
            .collect()
    }

    pub fn triangles(&self) -> usize {
        self.m.iter().map(|(_, mb)| mb.mesh.triangle_count()).sum()
    }
}

/// A placement: at `p`, turned `yaw` radians about +Y.
pub fn at(p: Vec3, yaw: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), p)
}

/// The stones' tints: gray limestone, buff sandstone, a few darker.
const STONE_TINTS: [Vec3; 5] = [
    Vec3::new(0.62, 0.6, 0.56),
    Vec3::new(0.7, 0.64, 0.54),
    Vec3::new(0.55, 0.55, 0.55),
    Vec3::new(0.66, 0.58, 0.5),
    Vec3::new(0.5, 0.49, 0.47),
];
const MORTAR: Vec3 = Vec3::new(0.5, 0.48, 0.45);
/// The dark between a dry wall's stones (no mortar: the shade inside the wall).
const DRY_GAP: Vec3 = Vec3::new(0.05, 0.045, 0.04);
/// The joint between stones.
const JOINT: f32 = 0.016;
/// How deep a face stone reaches into the wall behind its face.
const STONE_D: f32 = 0.2;

/// A straight wall of coursed rubble along X, centered on the origin, its faces toward ±Z.
#[derive(Clone, Debug)]
pub struct RubbleWall {
    pub len: f32,
    /// Face to face. The stones stand up to a centimeter out of it, the mortar between them
    /// [`MORTAR_IN`] behind it.
    pub t: f32,
    /// The footing's bottom (below the ground, so no gap shows on a slope).
    pub bottom: f32,
    /// The top at the -X end and at the +X end (a lean-to's side wall slopes).
    pub top: (f32, f32),
    /// Stones on the +Z face, on the -Z face.
    pub faces: [bool; 2],
    /// Dressed ends (stones across the end face): -X, +X.
    pub ends: [bool; 2],
    /// Doors and windows: (x0, x1, y0, y1), x from the middle. A timber lintel spans each one
    /// that stops under the top, and a window (bottom above 0.3 m) gets a stone sill.
    pub holes: Vec<[f32; 4]>,
    /// Coping slabs along a level top (on a dry wall, a row of stones set on edge).
    pub coping: bool,
    /// Dry stone: thin, uneven stones laid without mortar, deep shadow between them.
    pub dry: bool,
    /// A ruin's broken top: how far (m) below `top` the stones may stop, unevenly along the
    /// wall, the rubble core showing between the faces (0: a whole wall).
    pub ragged: f32,
    pub seed: u64,
}

/// How far the mortar lies behind a rubble wall's face.
pub const MORTAR_IN: f32 = 0.012;

impl RubbleWall {
    /// A level wall `len` long, `t` thick and `h` high, stones on both faces, no coping.
    pub fn new(len: f32, t: f32, h: f32, seed: u64) -> Self {
        Self {
            len,
            t,
            bottom: -0.25,
            top: (h, h),
            faces: [true, true],
            ends: [false, false],
            holes: Vec::new(),
            coping: false,
            dry: false,
            ragged: 0.0,
            seed,
        }
    }

    /// Where the stones stop at `x`: the top, less a ruin's breaks.
    pub fn broken_top(&self, x: f32) -> f32 {
        if self.ragged <= 0.0 {
            return self.top_at(x);
        }
        // Two octaves of smooth noise along the wall, pushed toward whole breaks and whole
        // stretches.
        let noise = |f: f32, salt: u64| {
            let i = (x / f).floor();
            let t = x / f - i;
            let a = hash01(i as i64, 0, 0, self.seed ^ salt);
            let b = hash01(i as i64 + 1, 0, 0, self.seed ^ salt);
            a + (b - a) * t * t * (3.0 - 2.0 * t)
        };
        let n = 0.65 * noise(1.9, 0x51) + 0.35 * noise(0.55, 0x77);
        self.top_at(x) - self.ragged * smoothstep(0.25, 0.8, n)
    }

    /// The top at `x`.
    pub fn top_at(&self, x: f32) -> f32 {
        let t = ((x + self.len * 0.5) / self.len.max(1e-3)).clamp(0.0, 1.0);
        self.top.0 + (self.top.1 - self.top.0) * t
    }
}

/// Where stones may not go: the holes, their lintels and their sills.
fn keep_out(w: &RubbleWall) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for &[x0, x1, y0, y1] in &w.holes {
        out.push([x0, x1, y0, y1]);
        let top = w.top_at(x0).min(w.top_at(x1));
        if y1 < top - 0.15 {
            out.push([x0 - 0.2, x1 + 0.2, y1, (y1 + 0.2).min(top)]);
        }
        if y0 > 0.3 {
            out.push([x0 - 0.07, x1 + 0.07, y0 - 0.08, y0]);
        }
    }
    out
}

/// The rows' bottoms and heights, from the footing to the highest top, with a joint at every
/// edge of what the stones keep out of.
fn rows(w: &RubbleWall, out: &[[f32; 4]], rng: &mut Rng) -> Vec<(f32, f32)> {
    let ymax = w.top.0.max(w.top.1);
    let cuts: Vec<f32> = out
        .iter()
        .flat_map(|o| [o[2], o[3]])
        .filter(|&c| c > w.bottom + 0.1 && c < ymax - 0.1)
        .collect();
    let mut rows = Vec::new();
    let mut y = w.bottom;
    while y < ymax - 0.05 {
        let mut h = if w.dry {
            rng.range(0.1, 0.22)
        } else {
            rng.range(0.19, 0.33)
        };
        if ymax - (y + h) < 0.14 {
            h = ymax - y;
        }
        if let Some(c) = cuts
            .iter()
            .copied()
            .filter(|&c| c > y + 0.09)
            .min_by(f32::total_cmp)
            && y + h > c - 0.09
        {
            h = c - y;
        }
        rows.push((y, h));
        y += h;
    }
    rows
}

fn stone_tint(rng: &mut Rng, y: f32) -> Vec3 {
    let t =
        STONE_TINTS[rng.range_i32(0, STONE_TINTS.len() as i32) as usize] * rng.range(0.82, 1.12);
    // Damp and dirt toward the ground.
    t * (0.78 + 0.22 * smoothstep(-0.2, 0.35, y))
}

/// One rough stone: its face toward `n` at `face` (the point on the face plane at the stone's
/// middle), `along` the face, `w` wide and `h` high.
#[allow(clippy::too_many_arguments)]
fn stone(
    m: &mut Mb,
    face: Vec3,
    along: Vec3,
    n: Vec3,
    w: f32,
    h: f32,
    dry: bool,
    rng: &mut Rng,
    seed: u64,
) {
    let out = if dry {
        rng.range(-0.02, 0.022)
    } else {
        rng.range(-0.006, 0.01)
    };
    let d = STONE_D + out;
    let tilt = Quat::from_axis_angle(n, rng.range(-0.025, 0.025))
        * Quat::from_axis_angle(Vec3::Y, rng.range(-0.02, 0.02));
    let ax = [tilt * along, tilt * Vec3::Y, tilt * n];
    let tint = stone_tint(rng, face.y);
    m.cbox_rough(
        face + n * (out - d * 0.5),
        ax,
        Vec3::new(w * 0.5 - JOINT * 0.5, h * 0.5 - JOINT * 0.5, d * 0.5),
        if dry {
            rng.range(0.025, 0.06)
        } else {
            rng.range(0.018, 0.04)
        },
        tint,
        1 << 4, // the back is inside the wall
        if dry { 0.016 } else { 0.01 },
        seed,
    );
}

/// Lay a [`RubbleWall`] into the kit.
pub fn rubble_wall(k: &mut Kit, w: &RubbleWall) {
    let mut rng = Rng::new(w.seed ^ 0x0b1e_57a6);
    let out = keep_out(w);
    let rows = rows(w, &out, &mut rng);
    let hl = w.len * 0.5;
    let ht = w.t * 0.5;
    let mut seed = w.seed.wrapping_mul(7919);
    // Mortar behind the face stones: strips between the holes' sides, the top following the
    // wall's.
    for (fi, s) in [(0usize, 1.0f32), (1, -1.0)] {
        if !w.faces[fi] {
            continue;
        }
        let z = s * (ht - if w.dry { 0.06 } else { MORTAR_IN });
        let mortar = if w.dry { DRY_GAP } else { MORTAR };
        let mut xs = vec![-hl, hl];
        for o in &out {
            xs.extend([o[0].clamp(-hl, hl), o[1].clamp(-hl, hl)]);
        }
        xs.sort_by(f32::total_cmp);
        xs.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        let mm = k.get(Part::Plaster);
        for pair in xs.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if b - a < 1e-3 {
                continue;
            }
            let mut spans: Vec<(f32, f32)> = out
                .iter()
                .filter(|o| o[0] <= a + 1e-4 && o[1] >= b - 1e-4)
                .map(|o| (o[2], o[3]))
                .collect();
            spans.sort_by(|p, q| p.0.total_cmp(&q.0));
            let (ta, tb) = (w.top_at(a), w.top_at(b));
            let core = |x: f32| w.broken_top(x) - 0.1;
            let mut y0 = w.bottom;
            let mut quad = |y0: f32, y1: f32, top: bool| {
                let (ya, yb) = if top { (ta, tb) } else { (y1, y1) };
                let pts = [
                    Vec3::new(a, y0, z),
                    Vec3::new(b, y0, z),
                    Vec3::new(b, yb.max(y0), z),
                    Vec3::new(a, ya.max(y0), z),
                ];
                mm.face(&pts, Vec3::Z * s, Vec3::X, Vec3::Y, mortar);
            };
            for (h0, h1) in spans {
                if h0 > y0 + 1e-3 {
                    quad(y0, h0.min(ta.min(tb)), false);
                }
                y0 = y0.max(h1);
            }
            if w.ragged > 0.0 {
                // Under a broken top the core follows the breaks, in short steps.
                let n = ((b - a) / 0.12).ceil().max(1.0) as usize;
                for i in 0..n {
                    let xa = a + (b - a) * i as f32 / n as f32;
                    let xb = a + (b - a) * (i + 1) as f32 / n as f32;
                    let (ya, yb) = (core(xa), core(xb));
                    if ya.max(yb) > y0 + 1e-3 {
                        let pts = [
                            Vec3::new(xa, y0, z),
                            Vec3::new(xb, y0, z),
                            Vec3::new(xb, yb.max(y0), z),
                            Vec3::new(xa, ya.max(y0), z),
                        ];
                        mm.face(&pts, Vec3::Z * s, Vec3::X, Vec3::Y, mortar);
                    }
                }
            } else if ta.max(tb) > y0 + 1e-3 {
                quad(y0, 0.0, true);
            }
        }
    }
    // A broken top: the rubble core between the faces, and loose stones lying on it.
    if w.ragged > 0.0 {
        let core = |x: f32| w.broken_top(x) - 0.1;
        let n = (w.len / 0.12).ceil().max(1.0) as usize;
        let zi = ht - MORTAR_IN;
        let mm = k.get(Part::Plaster);
        for i in 0..n {
            let xa = -hl + w.len * i as f32 / n as f32;
            let xb = -hl + w.len * (i + 1) as f32 / n as f32;
            let (ya, yb) = (core(xa), core(xb));
            let pts = [
                Vec3::new(xa, ya, zi),
                Vec3::new(xb, yb, zi),
                Vec3::new(xb, yb, -zi),
                Vec3::new(xa, ya, -zi),
            ];
            mm.face(&pts, Vec3::Y, Vec3::X, Vec3::Z, MORTAR * 0.7);
        }
        let loose = (w.len / 0.5) as usize;
        for _ in 0..loose {
            let x = rng.range(-hl + 0.15, hl - 0.15);
            let s = Vec3::new(
                rng.range(0.08, 0.17),
                rng.range(0.05, 0.1),
                rng.range(0.07, 0.14),
            );
            let turn = Quat::from_rotation_y(rng.range(0.0, PI))
                * Quat::from_rotation_z(rng.range(-0.3, 0.3));
            let tint = stone_tint(&mut rng, 2.0);
            seed += 1;
            k.get(Part::Stone).cbox_rough(
                Vec3::new(x, core(x) + s.y * 0.6, rng.range(-ht * 0.6, ht * 0.6)),
                [turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z],
                s,
                0.03,
                tint,
                0,
                0.012,
                seed,
            );
        }
    }
    // Face stones, course by course, stopping square at the holes and under the top.
    for (fi, s) in [(0usize, 1.0f32), (1, -1.0)] {
        if !w.faces[fi] {
            continue;
        }
        let n = Vec3::Z * s;
        for &(y0, h) in &rows {
            let mid = y0 + h * 0.5;
            let row_out: Vec<&[f32; 4]> = out.iter().filter(|o| mid > o[2] && mid < o[3]).collect();
            let mut x = -hl;
            while x < hl - 0.04 {
                let mut len = if w.dry {
                    rng.range(0.18, 0.5)
                } else {
                    rng.range(0.28, 0.72)
                };
                if hl - (x + len) < 0.2 {
                    len = hl - x;
                }
                if let Some(o) = row_out.iter().find(|o| x >= o[0] - 0.01 && x < o[1]) {
                    x = o[1];
                    continue;
                }
                if let Some(o) = row_out.iter().find(|o| x < o[0] && x + len > o[0]) {
                    len = o[0] - x;
                }
                let top = w.top_at(x + len * 0.5);
                let mut hh = h.min(top - y0);
                if w.ragged > 0.0 && y0 + h * 0.5 > w.broken_top(x + len * 0.5) {
                    hh = 0.0;
                }
                if len < 0.06 || hh < 0.07 {
                    x += len.max(0.06);
                    continue;
                }
                seed += 1;
                let face = Vec3::new(x + len * 0.5, y0 + hh * 0.5, s * ht);
                stone(
                    k.get(Part::Stone),
                    face,
                    Vec3::X,
                    n,
                    len,
                    hh,
                    w.dry,
                    &mut rng,
                    seed,
                );
                x += len;
            }
        }
    }
    // The ends: stones across the end face, two in a row on a thick wall, the joint moving
    // from row to row.
    for (ei, sx) in [(0usize, -1.0f32), (1, 1.0)] {
        if !w.ends[ei] {
            continue;
        }
        let x = sx * hl;
        let top = w.broken_top(x);
        let span = ht + 0.006;
        let mm = k.get(Part::Plaster);
        let pts = [
            Vec3::new(x - sx * MORTAR_IN, w.bottom, -span),
            Vec3::new(x - sx * MORTAR_IN, w.bottom, span),
            Vec3::new(x - sx * MORTAR_IN, top, span),
            Vec3::new(x - sx * MORTAR_IN, top, -span),
        ];
        let mortar = if w.dry { DRY_GAP } else { MORTAR };
        mm.face(&pts, Vec3::X * sx, Vec3::Z, Vec3::Y, mortar);
        for (r, &(y0, h)) in rows.iter().enumerate() {
            let hh = h.min(top - y0);
            if hh < 0.07 {
                continue;
            }
            let splits: Vec<f32> = if w.t > 0.75 {
                let c = if r % 2 == 0 { 0.15 } else { -0.15 } * w.t;
                vec![-span, c, span]
            } else {
                vec![-span, span]
            };
            for p in splits.windows(2) {
                seed += 1;
                let face = Vec3::new(x, y0 + hh * 0.5, (p[0] + p[1]) * 0.5);
                stone(
                    k.get(Part::Stone),
                    face,
                    Vec3::Z,
                    Vec3::X * sx,
                    p[1] - p[0],
                    hh,
                    w.dry,
                    &mut rng,
                    seed,
                );
            }
        }
    }
    // Lintels over the holes and sills under the windows.
    for &[x0, x1, y0, y1] in &w.holes {
        let top = w.top_at(x0).min(w.top_at(x1));
        if y1 < top - 0.15 {
            let c = Vec3::new(1.0, 0.92, 0.84) * rng.range(0.72, 0.9);
            k.get(Part::Timber).abox(
                Vec3::new(x0 - 0.2, y1, -ht - 0.015),
                Vec3::new(x1 + 0.2, (y1 + 0.2).min(top), ht + 0.015),
                0.02,
                0,
                c,
            );
        }
        if y0 > 0.3 {
            let tint = stone_tint(&mut rng, y0) * 1.08;
            seed += 1;
            k.get(Part::Stone).cbox_rough(
                Vec3::new((x0 + x1) * 0.5, y0 - 0.04, 0.0),
                [Vec3::X, Vec3::Y, Vec3::Z],
                Vec3::new((x1 - x0) * 0.5 + 0.07, 0.04, ht + 0.05),
                0.012,
                tint,
                0,
                0.004,
                seed,
            );
        }
    }
    // A dry wall's cope: stones on edge across the top, leaning a little this way and that.
    if w.coping && w.dry && w.ragged <= 0.0 {
        let y = w.top.0.max(w.top.1);
        let mut x = -hl;
        while x < hl - 0.03 {
            let mut wd = rng.range(0.07, 0.15);
            if hl - (x + wd) < 0.05 {
                wd = hl - x;
            }
            let h = rng.range(0.16, 0.28);
            let lean = Quat::from_axis_angle(Vec3::Z, rng.range(-0.12, 0.12));
            let tint = stone_tint(&mut rng, 2.0);
            seed += 1;
            k.get(Part::Stone).cbox_rough(
                Vec3::new(x + wd * 0.5, y + h * 0.45, rng.range(-0.02, 0.02)),
                [lean * Vec3::X, lean * Vec3::Y, Vec3::Z],
                Vec3::new(wd * 0.5 - 0.008, h * 0.5, ht + rng.range(0.0, 0.04)),
                0.025,
                tint,
                0,
                0.014,
                seed,
            );
            x += wd;
        }
    }
    // Coping: slabs across the top, a little wider than the wall.
    if w.coping && !w.dry && w.ragged <= 0.0 {
        let y = w.top.0.max(w.top.1);
        let (x0, x1) = (
            -hl - if w.ends[0] { 0.05 } else { 0.0 },
            hl + if w.ends[1] { 0.05 } else { 0.0 },
        );
        let mut x = x0;
        while x < x1 - 0.02 {
            let mut len = rng.range(0.38, 0.62);
            if x1 - (x + len) < 0.25 {
                len = x1 - x;
            }
            let tint = stone_tint(&mut rng, 2.0) * 1.05;
            let h = rng.range(0.11, 0.14);
            seed += 1;
            k.get(Part::Stone).cbox_rough(
                Vec3::new(x + len * 0.5, y + h * 0.5, 0.0),
                [Vec3::X, Vec3::Y, Vec3::Z],
                Vec3::new(len * 0.5 - 0.006, h * 0.5, ht + 0.05),
                0.03,
                tint,
                1 << 2,
                0.008,
                seed,
            );
            x += len;
        }
    }
}

/// How the top edge of a [`LeanRoof`] ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoofTop {
    /// Runs into a wall: a lead flashing over the top course.
    Wall,
    /// Stands free: a capping board.
    Board,
    /// One side of a ridge: half-round ridge tiles on a mortar bed (draw the other side
    /// with [`RoofTop::Open`]).
    Ridge,
    /// Nothing (the other side of a ridge).
    Open,
}

/// A single-pitch tiled roof across X, falling from its top edge to its eaves edge in the YZ
/// plane. Points are (z, y) of the rafters' top line (the deck's underside).
#[derive(Clone, Debug)]
pub struct LeanRoof {
    /// Verge to verge.
    pub x: (f32, f32),
    pub eaves: Vec2,
    pub top: Vec2,
    /// Rafters and the boards on them drawn underneath (a shed open to the ground).
    pub rafters: bool,
    pub top_edge: RoofTop,
    pub seed: u64,
}

/// Deck boards and battens: the tiles' base is this far above the rafters.
const DECK: f32 = 0.06;

fn up_normal(d: Vec2) -> Vec2 {
    let n = Vec2::new(-d.y, d.x);
    if n.y < 0.0 { -n } else { n }
}

/// Lay a [`LeanRoof`] into the kit.
pub fn lean_roof(k: &mut Kit, r: &LeanRoof) {
    let mut rng = Rng::new(r.seed ^ 0x1ea7_0f0f);
    let (x0, x1) = r.x;
    let d = (r.top - r.eaves).normalize_or(Vec2::Y);
    let n = up_normal(d);
    // (z, y) to the kit's frame.
    let to3 = |q: Vec2, x: f32| Vec3::new(x, q.y, q.x);
    let n3 = |v: Vec2| Vec3::new(0.0, v.y, v.x);
    let total = r.eaves.distance(r.top);
    let base = r.eaves + n * DECK;
    let courses = ((total - 0.06) / TILE_EXPOSURE).floor().max(1.0) as usize;
    let e = (total - 0.06) / courses as f32;
    let lip = 0.024;
    let over = 0.09;
    let seed = r.seed;
    let u = |x: f32| (x - x0) / (TILE_WIDTH * TILES_ACROSS as f32);
    {
        let rm = k.get(Part::Roof);
        for c in 0..courses {
            let s = c as f32 * e;
            let row = (TILE_ROWS as i32 * 1000 - c as i32).rem_euclid(TILE_ROWS as i32);
            let shift: f32 = if row % 2 == 1 { 0.5 } else { 0.0 };
            let pa = base + d * s;
            let pb = base + d * (s + e + over).min(total);
            let below = if c == 0 {
                -0.07
            } else {
                lip * over / (e + over)
            };
            let first = (-shift).floor() as i32;
            let last = ((x1 - x0) / TILE_WIDTH - shift).ceil() as i32;
            for i in first..last {
                let xa = (x0 + (i as f32 + shift) * TILE_WIDTH).max(x0);
                let xb = (x0 + (i as f32 + 1.0 + shift) * TILE_WIDTH).min(x1);
                if xb - xa < 0.01 {
                    continue;
                }
                let h = hash01(i as i64, c as i64, 1, seed);
                let h2 = hash01(i as i64, c as i64, 7, seed);
                let ja = lip + (h - 0.5) * 0.008;
                let jb = lip + (h2 - 0.5) * 0.008;
                let ds = (hash01(i as i64, c as i64, 9, seed) - 0.5) * 0.012;
                let la = pa + d * ds + n * ja;
                let lb = pa + d * ds + n * jb;
                let lo = pa + d * ds + n * below;
                let v_lip = (row + 1) as f32 / TILE_ROWS as f32 - 0.002;
                let v_top = (row as f32 + 1.0 - (e + over) / e) / TILE_ROWS as f32;
                let col = Vec3::splat(0.9 + 0.2 * hash01(i as i64, c as i64, 3, seed));
                let top = [to3(la, xa), to3(lb, xb), to3(pb, xb), to3(pb, xa)];
                let uvs = [
                    Vec2::new(u(xa), v_lip),
                    Vec2::new(u(xb), v_lip),
                    Vec2::new(u(xb), v_top),
                    Vec2::new(u(xa), v_top),
                ];
                rm.poly(&top, &uvs, &[col], n3(n));
                let lip_pts = [to3(lo, xa), to3(lo, xb), to3(lb, xb), to3(la, xa)];
                let uvl = [
                    Vec2::new(u(xa), v_lip),
                    Vec2::new(u(xb), v_lip),
                    Vec2::new(u(xb), v_lip - 0.01),
                    Vec2::new(u(xa), v_lip - 0.01),
                ];
                rm.poly(&lip_pts, &uvl, &[col * 0.8], n3(-d));
                for (x, l, end) in [(xa, la, -1.0f32), (xb, lb, 1.0)] {
                    if (x - x0).abs() < 1e-3 || (x - x1).abs() < 1e-3 {
                        let pts = [to3(lo, x), to3(l, x), to3(pb, x)];
                        let uvs = [
                            Vec2::new(u(x), v_lip),
                            Vec2::new(u(x) + 0.01, v_lip),
                            Vec2::new(u(x), v_top),
                        ];
                        rm.poly(&pts, &uvs, &[col * 0.7], Vec3::X * end);
                    }
                }
            }
        }
    }
    let wood = |rng: &mut Rng| Vec3::new(1.0, 0.94, 0.86) * rng.range(0.7, 0.95);
    let dz = n3(d);
    let nz = n3(n);
    let xm = (x0 + x1) * 0.5;
    let tm = k.get(Part::Timber);
    // The boards the tiles lie on, seen from below, and the rafters under them in a shed.
    let pts = [
        to3(r.eaves, x0),
        to3(r.eaves, x1),
        to3(r.top, x1),
        to3(r.top, x0),
    ];
    tm.face(&pts, -nz, Vec3::X, dz, Vec3::splat(0.62));
    if r.rafters {
        let count = ((x1 - x0 - 0.3) / 0.6).round().max(1.0) as usize;
        for i in 0..=count {
            let x = x0 + 0.15 + i as f32 / count as f32 * (x1 - x0 - 0.3);
            let mid = (r.eaves + r.top) * 0.5 - n * 0.07;
            let c = wood(&mut rng);
            tm.cbox(
                to3(mid, x),
                [dz, nz, Vec3::X],
                Vec3::new(total * 0.5, 0.07, 0.035),
                0.01,
                c,
                0,
            );
        }
    }
    // A fascia board along the eaves.
    let out = n3(-d * Vec2::new(1.0, 0.0)).normalize_or(Vec3::Z);
    let c = wood(&mut rng);
    tm.cbox(
        to3(r.eaves, xm) + out * 0.015 + Vec3::Y * (DECK * 0.5 - 0.05),
        [Vec3::X, Vec3::Y, out],
        Vec3::new((x1 - x0) * 0.5 + 0.02, 0.1, 0.015),
        0.005,
        c,
        0,
    );
    // Barge boards up both verges.
    for (x, sx) in [(x0, -1.0f32), (x1, 1.0)] {
        let mid = (r.eaves + r.top) * 0.5 + n * ((DECK + 0.014 - 0.16) * 0.5);
        let c = wood(&mut rng);
        tm.cbox(
            to3(mid, x + sx * 0.013),
            [dz, nz, Vec3::X],
            Vec3::new(total * 0.5 + 0.03, (0.16 + DECK + 0.014) * 0.5, 0.013),
            0.005,
            c,
            0,
        );
    }
    let ridge_line = r.top + n * (DECK + lip + 0.01);
    match r.top_edge {
        RoofTop::Wall => {
            // Lead flashing: over the top course and up the wall.
            let a = ridge_line - d * 0.16;
            let b = ridge_line;
            let up = b + Vec2::new(0.0, 0.14);
            let im = k.get(Part::Iron);
            for (p, q, f) in [(a, b, nz), (b, up, n3(-d * Vec2::new(1.0, 0.0)))] {
                let pts = [to3(p, x0), to3(p, x1), to3(q, x1), to3(q, x0)];
                im.face(&pts, f, Vec3::X, Vec3::Y, Vec3::splat(0.55));
            }
        }
        RoofTop::Board => {
            let c = wood(&mut rng);
            k.get(Part::Timber).cbox(
                to3(ridge_line - d * 0.06, xm),
                [Vec3::X, nz, dz],
                Vec3::new((x1 - x0) * 0.5 + 0.02, 0.025, 0.11),
                0.006,
                c,
                0,
            );
        }
        RoofTop::Ridge => {
            // Centered over the ridge, on the top courses' height there.
            let y = r.top.y + (DECK + 0.02) / n.y.max(0.2);
            ridge_caps(k, x0, x1, Vec2::new(r.top.x, y), seed);
        }
        RoofTop::Open => {}
    }
}

/// Half-round ridge tiles along X over the ridge point (z, y), on a mortar bed.
fn ridge_caps(k: &mut Kit, x0: f32, x1: f32, ridge: Vec2, seed: u64) {
    let tile_uv = |a: f32, b: f32| {
        Vec2::new(
            (0.15 + 0.7 * a) / TILES_ACROSS as f32,
            (0.15 + 0.6 * b) / TILE_ROWS as f32,
        )
    };
    let cap_len = 0.4;
    let n_caps = ((x1 - x0) / (cap_len - 0.04)).ceil() as usize;
    let segs = 9u32;
    let rm = k.get(Part::Roof);
    for c in 0..n_caps {
        let xa = x0 + c as f32 * (cap_len - 0.04) - 0.02;
        let xb = (xa + cap_len).min(x1 + 0.03);
        let (ra, rb) = (0.135, 0.12);
        let shade = 0.8 + 0.15 * hash01(c as i64, 0, 5, seed);
        let b = rm.mesh.vertices.len() as u32;
        for s in 0..=segs {
            let a = PI * s as f32 / segs as f32;
            let dir = Vec3::new(0.0, a.sin(), a.cos());
            for (x, r, t) in [(xa, ra, 0.0), (xb, rb, 1.0)] {
                let pos = Vec3::new(x, ridge.y - 0.04, ridge.x) + dir * r;
                rm.mesh.vertices.push(
                    Vertex::new(pos, dir, tile_uv(s as f32 / segs as f32, t))
                        .with_color(Vec3::splat(shade).extend(1.0)),
                );
            }
        }
        for s in 0..segs {
            let q = b + s * 2;
            // Wound so the faces look out along the radial normals.
            rm.mesh
                .indices
                .extend_from_slice(&[q, q + 1, q + 2, q + 1, q + 3, q + 2]);
        }
        let rim: Vec<Vec3> = (0..=segs)
            .map(|s| {
                let a = PI * s as f32 / segs as f32;
                Vec3::new(xa, ridge.y - 0.04, ridge.x) + Vec3::new(0.0, a.sin(), a.cos()) * ra
            })
            .collect();
        let c0 = Vec3::new(xa, ridge.y - 0.04, ridge.x);
        for s in 0..segs as usize {
            let (o0, o1) = (rim[s], rim[s + 1]);
            let (i0, i1) = (c0 + (o0 - c0) * 0.86, c0 + (o1 - c0) * 0.86);
            let uvs = [
                tile_uv(0.0, 0.0),
                tile_uv(0.1, 0.0),
                tile_uv(0.1, 0.1),
                tile_uv(0.0, 0.1),
            ];
            rm.poly(
                &[o0, o1, i1, i0],
                &uvs,
                &[Vec3::splat(shade * 0.75)],
                -Vec3::X,
            );
        }
    }
    let pm = k.get(Part::Plaster);
    for sz in [1.0f32, -1.0] {
        let z = ridge.x + sz * 0.125;
        let pts = [
            Vec3::new(x0, ridge.y - 0.04, z),
            Vec3::new(x1, ridge.y - 0.04, z),
            Vec3::new(x1, ridge.y - 0.1, z + sz * 0.035),
            Vec3::new(x0, ridge.y - 0.1, z + sz * 0.035),
        ];
        pm.face(
            &pts,
            Vec3::new(0.0, 0.6, sz),
            Vec3::X,
            Vec3::Y,
            Vec3::splat(0.55),
        );
    }
}

/// Posts standing in a row along X (at z = 0) on stone pads, under a plate whose top is at
/// `y_top`, with knee braces up to it.
#[derive(Clone, Debug)]
pub struct PostRow {
    pub xs: Vec<f32>,
    pub y_top: f32,
    /// The posts' side.
    pub post: f32,
    /// The plate's height and depth.
    pub plate: Vec2,
    pub braces: bool,
    pub seed: u64,
}

/// Lay a [`PostRow`] into the kit.
pub fn post_row(k: &mut Kit, r: &PostRow) {
    let mut rng = Rng::new(r.seed ^ 0x9057_0000);
    let wood = |rng: &mut Rng| Vec3::new(1.0, 0.95, 0.88) * rng.range(0.72, 0.98);
    let pad = 0.12;
    let y_plate = r.y_top - r.plate.x;
    let hp = r.post * 0.5;
    let n = r.xs.len();
    for (i, &x) in r.xs.iter().enumerate() {
        let tint = stone_tint(&mut rng, 0.1);
        k.get(Part::Stone).cbox_rough(
            Vec3::new(x, pad * 0.5 - 0.04, 0.0),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(hp + 0.08, pad * 0.5 + 0.04, hp + 0.08),
            0.02,
            tint,
            1 << 2,
            0.01,
            r.seed.wrapping_add(i as u64),
        );
        let c = wood(&mut rng);
        let tm = k.get(Part::Timber);
        tm.abox(
            Vec3::new(x - hp, pad, -hp),
            Vec3::new(x + hp, y_plate, hp),
            0.02,
            1,
            c,
        );
        if !r.braces {
            continue;
        }
        // Braces toward the neighbours: both ways from an inner post, inward from an end.
        let mut sides = Vec::new();
        if i > 0 {
            sides.push(-1.0f32);
        }
        if i + 1 < n {
            sides.push(1.0);
        }
        for sx in sides {
            let reach = 0.55;
            let a = Vec3::new(x + sx * hp, y_plate - reach, 0.0);
            let b = Vec3::new(x + sx * (hp + reach), y_plate, 0.0);
            let dir = (b - a).normalize();
            let len = a.distance(b) + 0.06;
            let c = wood(&mut rng);
            k.get(Part::Timber).cbox(
                (a + b) * 0.5,
                [dir, Vec3::Z.cross(dir), Vec3::Z],
                Vec3::new(len * 0.5, 0.05, hp * 0.6),
                0.012,
                c,
                0,
            );
        }
    }
    if let (Some(&first), Some(&last)) = (r.xs.first(), r.xs.last()) {
        let c = wood(&mut rng);
        k.get(Part::Timber).abox(
            Vec3::new(first - hp - 0.15, y_plate, -r.plate.y * 0.5),
            Vec3::new(last + hp + 0.15, r.y_top, r.plate.y * 0.5),
            0.025,
            0,
            c,
        );
    }
}

/// Upright boards along X, faces toward ±Z, the top following a slope; battens over the
/// joints on the +Z face, a rail across the -Z face.
#[derive(Clone, Debug)]
pub struct BoardWall {
    pub len: f32,
    /// Between the two faces' boards.
    pub t: f32,
    pub bottom: f32,
    pub top: (f32, f32),
    /// Boards on the +Z face, on the -Z face.
    pub faces: [bool; 2],
    pub seed: u64,
}

/// Lay a [`BoardWall`] into the kit.
pub fn board_wall(k: &mut Kit, w: &BoardWall) {
    let mut rng = Rng::new(w.seed ^ 0xb0a2_d500);
    let hl = w.len * 0.5;
    let ht = w.t * 0.5;
    let top_at = |x: f32| {
        let t = ((x + hl) / w.len.max(1e-3)).clamp(0.0, 1.0);
        w.top.0 + (w.top.1 - w.top.0) * t
    };
    // Weathered boards: silver-brown, each a little different.
    let wood = |rng: &mut Rng| Vec3::new(0.92, 0.88, 0.82) * rng.range(0.6, 0.9);
    let bt = 0.024;
    let tm = k.get(Part::Timber);
    for (fi, s) in [(0usize, 1.0f32), (1, -1.0)] {
        if !w.faces[fi] {
            continue;
        }
        let mut joints = Vec::new();
        let mut x = -hl;
        while x < hl - 0.02 {
            let mut bw = rng.range(0.17, 0.27);
            if hl - (x + bw) < 0.1 {
                bw = hl - x;
            }
            let top = top_at(x + bw * 0.5) + rng.range(-0.01, 0.01);
            let c = wood(&mut rng);
            let z = s * (ht + bt * 0.5);
            tm.cbox(
                Vec3::new(x + bw * 0.5, (w.bottom + top) * 0.5, z),
                [Vec3::Y, Vec3::X, Vec3::Z],
                Vec3::new((top - w.bottom) * 0.5, bw * 0.5 - 0.003, bt * 0.5),
                0.004,
                c,
                0,
            );
            x += bw;
            if x < hl - 0.02 {
                joints.push(x);
            }
        }
        if fi == 0 {
            for &jx in &joints {
                let top = top_at(jx);
                let c = wood(&mut rng) * 0.9;
                tm.cbox(
                    Vec3::new(jx, (w.bottom + top) * 0.5, ht + bt + 0.01),
                    [Vec3::Y, Vec3::X, Vec3::Z],
                    Vec3::new((top - w.bottom) * 0.5 - 0.02, 0.028, 0.01),
                    0.003,
                    c,
                    0,
                );
            }
        } else {
            for y in [w.bottom + 0.45, w.bottom + 1.85] {
                if y + 0.15 > w.top.0.min(w.top.1) - 0.1 {
                    continue;
                }
                let c = wood(&mut rng);
                tm.abox(
                    Vec3::new(-hl, y, -ht - bt - 0.05),
                    Vec3::new(hl, y + 0.14, -ht - bt),
                    0.01,
                    0,
                    c,
                );
            }
        }
    }
}

/// A round wall of coursed rubble about the Y axis (a well's head): stones outside and in,
/// a ring of coping slabs on top.
#[derive(Clone, Debug)]
pub struct RoundWall {
    /// Outer radius.
    pub r: f32,
    pub t: f32,
    pub bottom: f32,
    pub top: f32,
    pub coping: bool,
    pub seed: u64,
}

/// Lay a [`RoundWall`] into the kit.
pub fn round_wall(k: &mut Kit, w: &RoundWall) {
    let mut rng = Rng::new(w.seed ^ 0x2017_0d00);
    let mut seed = w.seed.wrapping_mul(104_729);
    let flat = RubbleWall::new(1.0, w.t, w.top, w.seed);
    let mut flat = flat;
    flat.bottom = w.bottom;
    let rows = rows(&flat, &[], &mut rng);
    // Mortar: a band inside each face.
    let segs = 24;
    for (r, sn) in [(w.r - MORTAR_IN, 1.0f32), (w.r - w.t + MORTAR_IN, -1.0)] {
        let mm = k.get(Part::Plaster);
        for i in 0..segs {
            let (a0, a1) = (
                i as f32 / segs as f32 * std::f32::consts::TAU,
                (i + 1) as f32 / segs as f32 * std::f32::consts::TAU,
            );
            let p = |a: f32, y: f32| Vec3::new(a.cos() * r, y, a.sin() * r);
            let mid = (a0 + a1) * 0.5;
            let n = Vec3::new(mid.cos(), 0.0, mid.sin()) * sn;
            let pts = [p(a0, w.bottom), p(a1, w.bottom), p(a1, w.top), p(a0, w.top)];
            mm.face(&pts, n, n.cross(Vec3::Y), Vec3::Y, MORTAR);
        }
    }
    for (r, sn) in [(w.r, 1.0f32), (w.r - w.t, -1.0)] {
        let circ = std::f32::consts::TAU * r;
        for &(y0, h) in &rows {
            let n_st = (circ / rng.range(0.3, 0.42)).round().max(6.0) as usize;
            let off = rng.f32();
            for i in 0..n_st {
                let a = (i as f32 + off) / n_st as f32 * std::f32::consts::TAU;
                let dir = Vec3::new(a.cos(), 0.0, a.sin());
                let along = Vec3::Y.cross(dir) * -1.0;
                let wd = circ / n_st as f32 * (if sn > 0.0 { 1.0 } else { 0.98 });
                seed += 1;
                stone(
                    k.get(Part::Stone),
                    dir * r + Vec3::Y * (y0 + h * 0.5),
                    along,
                    dir * sn,
                    wd,
                    h,
                    false,
                    &mut rng,
                    seed,
                );
            }
        }
    }
    if w.coping {
        let rm = w.r - w.t * 0.5;
        let n_c = (std::f32::consts::TAU * rm / 0.45).round().max(6.0) as usize;
        for i in 0..n_c {
            let a = (i as f32 + 0.5) / n_c as f32 * std::f32::consts::TAU;
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            let along = Vec3::Y.cross(dir) * -1.0;
            let len = std::f32::consts::TAU * (w.r + 0.05) / n_c as f32;
            let tint = stone_tint(&mut rng, 2.0) * 1.05;
            let h = rng.range(0.1, 0.13);
            seed += 1;
            k.get(Part::Stone).cbox_rough(
                dir * rm + Vec3::Y * (w.top + h * 0.5),
                [along, Vec3::Y, dir],
                Vec3::new(len * 0.5 - 0.006, h * 0.5, w.t * 0.5 + 0.05),
                0.025,
                tint,
                1 << 2,
                0.008,
                seed,
            );
        }
    }
}

/// Grey, weathered outdoor wood: posts and rails left to the rain.
fn weathered(rng: &mut Rng) -> Vec3 {
    Vec3::new(0.86, 0.84, 0.8) * rng.range(0.55, 0.85)
}

/// A split-log post standing at `base`: an uneven many-sided log `r` round and `h` high,
/// its top cut on a slant to shed the rain.
pub fn log_post(k: &mut Kit, base: Vec3, h: f32, r: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x1095_7000);
    let sides = 7;
    let lean = Vec3::new(rng.range(-0.02, 0.02), 1.0, rng.range(-0.02, 0.02)).normalize();
    let spin = rng.range(0.0, std::f32::consts::TAU);
    let slant = rng.range(0.03, 0.07);
    let rad: Vec<f32> = (0..sides).map(|_| r * rng.range(0.82, 1.12)).collect();
    let ring = |i: usize, y: f32| {
        let a = spin + i as f32 / sides as f32 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin()) * rad[i % sides];
        base + lean * y + d + Vec3::Y * (d.x / r) * slant * (y / h)
    };
    let col = weathered(&mut rng);
    let tm = k.get(Part::Timber);
    for i in 0..sides {
        let j = (i + 1) % sides;
        let pts = [ring(i, -0.1), ring(j, -0.1), ring(j, h), ring(i, h)];
        let mid = (pts[0] + pts[1] + pts[2] + pts[3]) * 0.25 - base;
        let n = Vec3::new(mid.x, 0.0, mid.z).normalize_or(Vec3::X);
        tm.face(&pts, n, Vec3::Y, Vec3::X, col * rng.range(0.9, 1.08));
    }
    let top: Vec<Vec3> = (0..sides).map(|i| ring(i, h)).collect();
    tm.face(&top, Vec3::Y, Vec3::X, Vec3::Z, col * 0.8);
}

/// A riven rail from `a` to `b`: a rough split timber `w` wide and `h` deep.
pub fn rail(k: &mut Kit, a: Vec3, b: Vec3, w: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7a11_0000);
    let d = (b - a).normalize_or(Vec3::X);
    let side = d.cross(Vec3::Y).normalize_or(Vec3::Z);
    let twist = Quat::from_axis_angle(d, rng.range(-0.25, 0.25));
    let up = twist * side.cross(d);
    let side = twist * side;
    let col = weathered(&mut rng);
    k.get(Part::Timber).cbox_rough(
        (a + b) * 0.5,
        [d, up, side],
        Vec3::new(a.distance(b) * 0.5, h * 0.5 * rng.range(0.85, 1.1), w * 0.5),
        0.012,
        col,
        0,
        0.008,
        seed,
    );
}

/// A gate hurdle along X from its middle, standing on y = 0: two heads, five rails, a
/// middle upright and two braces.
pub fn hurdle(k: &mut Kit, len: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x4e2d_1e00);
    let hl = len * 0.5;
    let tm = k.get(Part::Timber);
    for x in [-hl + 0.04, hl - 0.04] {
        let c = weathered(&mut rng);
        tm.abox(
            Vec3::new(x - 0.04, 0.0, -0.035),
            Vec3::new(x + 0.04, h, 0.035),
            0.01,
            1,
            c,
        );
    }
    for i in 0..5 {
        let y = 0.12 + (h - 0.22) * (i as f32 / 4.0).powf(1.15);
        let c = weathered(&mut rng);
        tm.abox(
            Vec3::new(-hl + 0.02, y, -0.012 - 0.035),
            Vec3::new(hl - 0.02, y + 0.075, 0.013 - 0.035),
            0.006,
            0,
            c,
        );
    }
    let c = weathered(&mut rng);
    tm.abox(
        Vec3::new(-0.035, 0.08, -0.06),
        Vec3::new(0.035, h - 0.04, -0.035),
        0.006,
        1,
        c,
    );
    for sx in [-1.0f32, 1.0] {
        let a = Vec3::new(sx * 0.06, 0.15, -0.06);
        let b = Vec3::new(sx * (hl - 0.1), h - 0.1, -0.06);
        let d = (b - a).normalize();
        let c = weathered(&mut rng);
        tm.cbox(
            (a + b) * 0.5,
            [d, Vec3::Z.cross(d), Vec3::Z],
            Vec3::new(a.distance(b) * 0.5, 0.035, 0.012),
            0.005,
            c,
            0,
        );
    }
}

/// A rough dressed stone block (a step, a pad) at `c` with half extents `h`.
pub fn stone_block(k: &mut Kit, c: Vec3, h: Vec3, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5b10_c000);
    let tint = stone_tint(&mut rng, c.y.max(0.4)) * 1.04;
    k.get(Part::Stone).cbox_rough(
        c,
        [Vec3::X, Vec3::Y, Vec3::Z],
        h,
        0.02,
        tint,
        0,
        0.008,
        seed,
    );
}

/// Canvas, weathered: drawn on the plaster part, its tint the cloth's.
const CANVAS: Vec3 = Vec3::new(0.6, 0.55, 0.44);

/// A ridge tent along X from its middle, standing on y = 0: two sagging canvas sides on a
/// ridge pole between two uprights, the back closed, the front flaps tied back, guy lines out
/// to pegs at both ends and pegs along the hems. `len` ridge long, `w` hem to hem, `h` high.
pub fn ridge_tent(k: &mut Kit, len: f32, w: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7e47_0000);
    let (hl, hw) = (len * 0.5, w * 0.5);
    let cloth = CANVAS * rng.range(0.85, 1.05);
    let inside = cloth * 0.45;
    let (nx, ns) = (8usize, 5usize);
    let sag = 0.05 + 0.02 * rng.f32();
    // Both sides: (u along, v ridge to hem) to a point, sagging between the poles and pegs.
    for s in [1.0f32, -1.0] {
        let out_n = Vec3::new(0.0, hw, s * h).normalize();
        let at = |i: usize, j: usize| {
            let u = i as f32 / nx as f32;
            let v = j as f32 / ns as f32;
            let p = Vec3::new(-hl + len * u, h - v * (h - 0.04), s * v * hw);
            let dip = (u * PI).sin() * (v * PI).sin().max(0.0);
            // Between the hem pegs the hem lifts a little.
            let hem = v * v * 0.04 * (u * PI * 4.0).sin().abs();
            p - out_n * sag * dip + Vec3::Y * hem
        };
        let m = k.get(Part::Plaster);
        for i in 0..nx {
            for j in 0..ns {
                let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(out_n);
                let n = if n.dot(out_n) < 0.0 { -n } else { n };
                // Weather streaks down the cloth, mud splashed up the hem.
                let streak = 0.9 + 0.15 * hash01(i as i64, 0, s as i64, seed);
                let v = (j as f32 + 0.5) / ns as f32;
                let shade = streak * (1.0 - 0.4 * v * v * v);
                m.face(&q, n, Vec3::X, Vec3::Y, cloth * shade);
                m.face(&q, -n, Vec3::X, Vec3::Y, inside * shade);
            }
        }
    }
    let m = k.get(Part::Plaster);
    // The back, closed.
    let back = [
        Vec3::new(-hl, 0.04, -hw),
        Vec3::new(-hl, 0.04, hw),
        Vec3::new(-hl, h, 0.0),
    ];
    m.face(&back, -Vec3::X, Vec3::Z, Vec3::Y, cloth * 0.95);
    m.face(&back, Vec3::X, Vec3::Z, Vec3::Y, inside);
    // The front flaps, rolled back to each side and tied.
    for s in [1.0f32, -1.0] {
        let flap = [
            Vec3::new(hl, h, 0.0),
            Vec3::new(hl, 0.04, s * hw),
            Vec3::new(hl + 0.3, 0.3, s * hw * 0.55),
        ];
        let n = (flap[1] - flap[0])
            .cross(flap[2] - flap[0])
            .normalize_or(Vec3::X);
        m.face(&flap, n, Vec3::Z, Vec3::Y, cloth * 0.9);
        m.face(&flap, -n, Vec3::Z, Vec3::Y, inside);
    }
    // The poles, the ridge pole, the guy lines and pegs.
    for x in [-hl, hl] {
        log_post(
            k,
            Vec3::new(x, 0.0, 0.0),
            h + 0.1,
            0.03,
            seed ^ x.to_bits() as u64,
        );
        let sx = x.signum();
        let peg = Vec3::new(x + sx * 0.95, 0.0, 0.0);
        rail(
            k,
            Vec3::new(x, h + 0.06, 0.0),
            peg + Vec3::Y * 0.12,
            0.012,
            0.012,
            seed + 3,
        );
        rail(
            k,
            peg - Vec3::Y * 0.05,
            peg + Vec3::Y * 0.16,
            0.03,
            0.03,
            seed + 4,
        );
    }
    rail(
        k,
        Vec3::new(-hl - 0.06, h + 0.03, 0.0),
        Vec3::new(hl + 0.06, h + 0.03, 0.0),
        0.05,
        0.05,
        seed + 5,
    );
    for s in [1.0f32, -1.0] {
        for i in 0..=4 {
            let x = -hl + len * i as f32 / 4.0;
            let p = Vec3::new(x, 0.0, s * (hw + 0.12));
            rail(
                k,
                p - Vec3::Y * 0.04,
                p + Vec3::Y * 0.1,
                0.025,
                0.025,
                seed + 6 + i,
            );
        }
    }
}

/// A plank trough along X from its middle on y = 0: `len` long, `w` wide, `h` high, its
/// boards held by two iron bands; the water is the game's.
pub fn trough(k: &mut Kit, len: f32, w: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7209_6000);
    let (hl, hw) = (len * 0.5, w * 0.5);
    let t = 0.05;
    let tm = k.get(Part::Timber);
    let c = |rng: &mut Rng| weathered(rng);
    tm.abox(
        Vec3::new(-hl, 0.08, -hw),
        Vec3::new(hl, 0.08 + t, hw),
        0.008,
        0,
        c(&mut rng),
    );
    for s in [1.0f32, -1.0] {
        let z = s * (hw - t * 0.5);
        tm.abox(
            Vec3::new(-hl, 0.08, z - t * 0.5),
            Vec3::new(hl, h, z + t * 0.5),
            0.01,
            0,
            c(&mut rng),
        );
        let x = s * (hl - t * 0.5);
        tm.abox(
            Vec3::new(x - t * 0.5, 0.08, -hw + t),
            Vec3::new(x + t * 0.5, h - 0.02, hw - t),
            0.01,
            2,
            c(&mut rng),
        );
        // A trestle foot under each end.
        tm.abox(
            Vec3::new(s * (hl - 0.25) - 0.06, 0.0, -hw - 0.08),
            Vec3::new(s * (hl - 0.25) + 0.06, 0.08, hw + 0.08),
            0.01,
            2,
            c(&mut rng),
        );
    }
    let im = k.get(Part::Iron);
    for x in [-hl * 0.6, hl * 0.6] {
        im.abox(
            Vec3::new(x - 0.025, 0.07, -hw - 0.006),
            Vec3::new(x + 0.025, h - 0.03, hw + 0.006),
            0.0,
            1,
            Vec3::splat(0.6),
        );
    }
}

/// A rack along X from its middle on y = 0: two crossed-leg ends, a bar across them `h` up,
/// and staves and spears leaning on it.
pub fn rack(k: &mut Kit, len: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x4ac4_0000);
    let hl = len * 0.5;
    for x in [-hl, hl] {
        for s in [1.0f32, -1.0] {
            rail(
                k,
                Vec3::new(x, 0.0, s * 0.35),
                Vec3::new(x, h + 0.12, -s * 0.08),
                0.06,
                0.06,
                seed + 1,
            );
        }
    }
    rail(
        k,
        Vec3::new(-hl - 0.1, h, 0.0),
        Vec3::new(hl + 0.1, h, 0.0),
        0.07,
        0.07,
        seed + 2,
    );
    let n = (len / 0.22) as usize;
    for i in 0..n {
        let x = -hl + 0.15 + (len - 0.3) * i as f32 / (n.max(2) - 1) as f32;
        let foot = Vec3::new(x + rng.range(-0.05, 0.05), 0.0, rng.range(0.38, 0.5));
        let top = Vec3::new(x + rng.range(-0.12, 0.12), h + rng.range(0.25, 0.7), -0.05);
        rail(k, foot, top, 0.035, 0.035, seed + 10 + i as u64);
        if i % 2 == 0 {
            // An iron head on a spear.
            let d = (top - foot).normalize();
            k.get(Part::Iron).cbox_rough(
                top + d * 0.1,
                [d, d.cross(Vec3::X).normalize_or(Vec3::Z), Vec3::X],
                Vec3::new(0.1, 0.008, 0.025),
                0.004,
                Vec3::splat(0.45),
                0,
                0.0,
                seed + 40 + i as u64,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(parts: &[(Part, Mesh)]) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for (_, m) in parts {
            for v in &m.vertices {
                let p = Vec3::from(v.position);
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        (lo, hi)
    }

    #[test]
    fn a_rubble_wall_stays_round_its_wall_and_keeps_its_door_clear() {
        let mut w = RubbleWall::new(4.0, 0.6, 2.5, 3);
        w.holes = vec![[-0.5, 0.5, 0.0, 2.0]];
        w.coping = true;
        let mut k = Kit::new();
        rubble_wall(&mut k, &w);
        let parts = k.finish();
        assert!(parts.iter().any(|(p, _)| *p == Part::Stone));
        let (lo, hi) = bounds(&parts);
        assert!(lo.x > -2.1 && hi.x < 2.1, "{lo} {hi}");
        assert!(hi.y < 2.5 + 0.16, "coping on top: {hi}");
        assert!(lo.z > -0.4 && hi.z < 0.4, "{lo} {hi}");
        // Nothing stands in the doorway (below the lintel, inside the jambs).
        for (_, m) in &parts {
            for t in m.indices.chunks(3) {
                let c = t
                    .iter()
                    .map(|&i| Vec3::from(m.vertices[i as usize].position))
                    .sum::<Vec3>()
                    / 3.0;
                assert!(
                    !(c.x.abs() < 0.42 && c.y > 0.05 && c.y < 1.95),
                    "a face in the door at {c}"
                );
            }
        }
    }

    #[test]
    fn a_lean_to_roof_falls_from_its_top_to_its_eaves() {
        let r = LeanRoof {
            x: (-2.0, 2.0),
            eaves: Vec2::new(2.0, 2.6),
            top: Vec2::new(-1.5, 3.6),
            rafters: true,
            top_edge: RoofTop::Wall,
            seed: 1,
        };
        let mut k = Kit::new();
        lean_roof(&mut k, &r);
        let parts = k.finish();
        let roof = &parts.iter().find(|(p, _)| *p == Part::Roof).unwrap().1;
        assert!(roof.triangle_count() > 200);
        let (lo, hi) = bounds(&parts);
        assert!(lo.y > 2.3 && hi.y < 3.9, "{lo} {hi}");
        assert!(lo.x > -2.1 && hi.x < 2.1, "{lo} {hi}");
    }

    #[test]
    fn placing_moves_only_the_placed_pieces() {
        let mut k = Kit::new();
        board_wall(
            &mut k,
            &BoardWall {
                len: 2.0,
                t: 0.1,
                bottom: 0.0,
                top: (2.0, 2.5),
                faces: [true, true],
                seed: 2,
            },
        );
        k.place(at(Vec3::new(10.0, 0.0, 0.0), 0.0), |k| {
            post_row(
                k,
                &PostRow {
                    xs: vec![-1.0, 1.0],
                    y_top: 3.0,
                    post: 0.2,
                    plate: Vec2::new(0.2, 0.24),
                    braces: true,
                    seed: 3,
                },
            );
        });
        let parts = k.finish();
        let (lo, hi) = bounds(&parts);
        assert!(lo.x > -1.1 && lo.x < -0.9, "{lo}");
        assert!(hi.x > 11.0 && hi.x < 11.4, "{hi}");
    }
    #[test]
    fn a_dry_wall_and_a_well_head_stay_in_their_bounds() {
        let mut w = RubbleWall::new(3.0, 0.5, 1.1, 5);
        w.dry = true;
        w.coping = true;
        let mut k = Kit::new();
        rubble_wall(&mut k, &w);
        round_wall(
            &mut k,
            &RoundWall {
                r: 0.8,
                t: 0.3,
                bottom: -0.2,
                top: 0.8,
                coping: true,
                seed: 6,
            },
        );
        log_post(&mut k, Vec3::new(5.0, 0.0, 0.0), 1.2, 0.08, 7);
        rail(
            &mut k,
            Vec3::new(5.0, 0.5, 0.0),
            Vec3::new(7.0, 0.5, 0.0),
            0.06,
            0.09,
            8,
        );
        hurdle(&mut k, 1.5, 1.0, 9);
        let parts = k.finish();
        let (lo, hi) = bounds(&parts);
        assert!(lo.x > -1.6 && hi.x < 7.1, "{lo} {hi}");
        assert!(hi.y < 1.1 + 0.33 && lo.y > -0.35, "{lo} {hi}");
        assert!(lo.z > -0.95 && hi.z < 0.95, "{lo} {hi}");
    }

    #[test]
    fn a_ruined_wall_stops_under_its_top_and_a_tent_and_trough_stay_in_their_bounds() {
        let mut w = RubbleWall::new(4.0, 0.5, 3.0, 11);
        w.ragged = 1.0;
        w.ends = [true, true];
        let mut k = Kit::new();
        rubble_wall(&mut k, &w);
        let (lo, hi) = bounds(&k.finish());
        assert!(hi.y < 3.0 + 0.15 && hi.y > 2.0, "{lo} {hi}");
        assert!((0..40).any(|i| w.broken_top(-2.0 + i as f32 * 0.1) < 2.7));
        let mut k = Kit::new();
        ridge_tent(&mut k, 2.4, 2.0, 1.6, 12);
        trough(&mut k, 2.0, 0.8, 0.6, 13);
        rack(&mut k, 1.8, 1.1, 14);
        k.shade(|p| if p.y > 1.0 { 0.5 } else { 1.0 });
        let (lo, hi) = bounds(&k.finish());
        assert!(lo.x > -2.4 && hi.x < 2.4, "{lo} {hi}");
        assert!(lo.y > -0.15 && hi.y < 2.1, "{lo} {hi}");
        assert!(lo.z > -1.3 && hi.z < 1.3, "{lo} {hi}");
    }
}
