//! Caves grown from their records (engine-design/rpg-gap-plan/caves-rpg.md): a dungeon record's
//! `cave` names chambers and the passages between them; the game raises a knoll of rock over
//! them and carves them out of it, so a new cave is data, not code.
//!
//! * **The rock** ([`Carving`]): one field over the cave's frame, solid under the knoll's top
//!   and outside the hollow. The hollow is the chambers (eggs standing on flat floors) and the
//!   passages (round tubes along their floors), joined smoothly and roughened by noise on the
//!   walls and roofs but not the floors; the knoll rises over every roof by the record's
//!   `cover` and falls away round them, lumpy, into the ground. Meshed with surface nets
//!   ([`surface_nets`]): one surface without seams, grass on the knoll's gentle slopes, bare
//!   rock on its crags and inside, earth on the floors. One static triangle collider.
//! * **Seated** ([`seat`]): the knoll stands on the ground at its site, raised so every floor
//!   inside is above the ground under it (the Valley's ground can't have holes), its mouths
//!   sloping down to meet the ground outside.
//! * **Rooms**: each chamber is an Indoors room (`cave.<dungeon>.<chamber>`, with the near half
//!   of each passage), dark and out of the weather; a mouth is an opening to the outside, and a
//!   crack up to the sky lets daylight down.
//! * **What it holds**, from the record: foes brought when the player first comes near
//!   ([`NEAR_M`]), lying up until they hear the player; chests filled from their loot lists;
//!   fires and lanterns; traps (the barrow's pressure plate). The boss beaten clears it; going
//!   back after ten days away (thirty cleared) it has filled again: its plain foes back, its
//!   chests full, its traps armed.

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::resource::IsResource;
use engine::core::math::{hash01, noise, smoothstep};
use engine::prelude::*;
use engine::render::{MaterialPreset, Vertex};
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::{Indoors, PortalKind};
use engine::world::physics::{Collider, ColliderShape, RigidBody};
use engine::world::{DamageEvent, DamageKind, Died, MoveIntent, Saved};
use engine_fire::rooms::{FireRoom, Lining};
use engine_rpg::dungeons::{self, CaveDef, DungeonDef, Trap};
use engine_rpg::{ItemContainer, RpgRecords, WorldItem};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use showcase::furniture::Kind;

use crate::builder::{Builder, FurnitureLook};
use crate::flow::hero;
use crate::foes::FoeAs;
use crate::lamps::{CELLAR_LANTERN_LM, LitHours, lantern};
use crate::stage::{Site, mat, prop, stage_id};

/// Where a cave stands: its dungeon record, its middle on the ground in the farm's frame, and
/// which way its main mouth (the frame's +Z) faces, degrees about +Y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaveSite {
    pub id: &'static str,
    pub at: DVec3,
    pub yaw_deg: f64,
    /// Its footprint's half size round `at` (x, z in its own frame), for the map and the foes'
    /// zone.
    pub half: [f64; 2],
}

/// The Valley's caves (STAND-IN sites until their regions are built), both in the low hills
/// at the south end of the farm's land, past the barrow.
pub const CAVES: [CaveSite; 2] = [
    // Its mouth facing up the Valley towards the farm: the wolves that take the Ostrows'
    // sheep come from here (world 114, -262).
    CaveSite {
        id: "hollowfang_den",
        at: DVec3::new(-11.0, 0.0, -227.0),
        yaw_deg: 0.0,
        half: [19.0, 22.0],
    },
    // Its landing facing east to the lake shore, its chimney's way out west into the hills
    // (world 168, -260).
    CaveSite {
        id: "smugglers_cut",
        at: DVec3::new(43.0, 0.0, -225.0),
        yaw_deg: 90.0,
        half: [18.0, 24.0],
    },
];

/// The surface nets' cell, m.
pub const CELL: f32 = 0.3;
/// How steeply the knoll falls away round the cave (rise over run).
const SLOPE: f32 = 0.62;
/// The player this near a cave's middle brings its foes, m.
pub const NEAR_M: f64 = 48.0;
/// How the hollow's pieces join (the smooth union's reach, m).
const JOIN: f32 = 0.5;

/// Everything a cave built, by its dungeon id (moved together when it is seated).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct CavePart(pub &'static str);

/// A cave's chest, filled again when the cave fills.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct CaveChest(pub &'static str);

/// One of a cave's foes (named; the boss clears the cave).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct CaveFoe {
    pub cave: &'static str,
    pub name: String,
    pub boss: bool,
    /// Lying up until they hear the player.
    pub sleeping: bool,
}

/// The caves seated on the ground (dungeon id, the knoll's base height).
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct CavesSeated(pub BTreeMap<&'static str, f64>);

/// What has happened in a cave since it last filled. Saved, on the cave's own entity.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CaveState {
    /// Its foes are about (this session's: brought again after a load, but for the beaten).
    #[serde(skip)]
    pub roused: bool,
    /// The foes beaten since it last filled (by name), who don't come back until it does.
    pub beaten: Vec<String>,
    /// The boss beaten (it stays beaten).
    pub boss_beaten: bool,
}

/// A cave's room name for a chamber.
pub fn room_name(id: &str, chamber: &str) -> String {
    format!("cave.{id}.{chamber}")
}

fn v3(a: [f32; 3]) -> Vec3 {
    Vec3::from_array(a)
}

// --- The rock -----------------------------------------------------------------------------

/// One piece of the hollow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    /// A chamber: an egg standing on its floor at `c`, half sizes `r` (x, z), `h` high.
    Egg { c: Vec3, r: Vec2, h: f32 },
    /// A stretch of passage between floor points; `open` for a mouth's last stretch (no
    /// knoll over it).
    Tube {
        a: Vec3,
        b: Vec3,
        w: f32,
        h: f32,
        open: bool,
    },
    /// A crack up through the roof from `c` (a floor point), `r` wide.
    Shaft { c: Vec3, r: f32, from: f32 },
}

impl Piece {
    /// The hollow's distance at `p` (negative inside), the floor under it, and how rough its
    /// walls may be.
    fn void(&self, p: Vec3) -> (f32, f32, f32) {
        match *self {
            Piece::Egg { c, r, h } => {
                let cy = c.y + 0.42 * h;
                let ry = 0.62 * h;
                let d = Vec3::new(p.x - c.x, p.y - cy, p.z - c.z);
                let rr = Vec3::new(r.x, ry, r.y);
                let k0 = (d / rr).length();
                let k1 = (d / (rr * rr)).length();
                let e = if k1 < 1e-6 {
                    -rr.min_element()
                } else {
                    k0 * (k0 - 1.0) / k1
                };
                (
                    e.max(c.y - p.y),
                    c.y,
                    (0.12 * r.min_element()).clamp(0.22, 0.55),
                )
            }
            Piece::Tube { a, b, w, h, .. } => {
                let lift = Vec3::Y * (h * 0.5);
                let (aa, bb) = (a + lift, b + lift);
                let ab = bb - aa;
                let t = ((p - aa).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                let mut q = p - (aa + ab * t);
                q.y *= w / h;
                let floor = a.y + (b.y - a.y) * t;
                (
                    (q.length() - w * 0.5).max(floor - p.y),
                    floor,
                    (0.14 * w).clamp(0.16, 0.4),
                )
            }
            Piece::Shaft { c, r, from } => {
                let d = Vec2::new(p.x - c.x, p.z - c.z).length() - r;
                (d.max(from - p.y), c.y, 0.18)
            }
        }
    }

    /// Where the knoll stands over this piece: its top over (x, z).
    fn hump(&self, x: f32, z: f32, cover: f32) -> Option<f32> {
        match *self {
            Piece::Egg { c, r, h } => {
                let k = Vec2::new((x - c.x) / r.x, (z - c.z) / r.y).length();
                let out = ((k - 1.0) * (r.x + r.y) * 0.5).max(0.0);
                Some(c.y + 1.04 * h + cover - SLOPE * out)
            }
            Piece::Tube { a, b, w, h, open } => {
                if open {
                    return None;
                }
                let (pa, ab) = (Vec2::new(x - a.x, z - a.z), Vec2::new(b.x - a.x, b.z - a.z));
                let t = (pa.dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                let out = ((pa - ab * t).length() - w * 0.5).max(0.0);
                Some(a.y.max(b.y) + h + cover - SLOPE * out)
            }
            Piece::Shaft { .. } => None,
        }
    }

    /// Its bounds, m.
    fn bounds(&self) -> (Vec3, Vec3) {
        match *self {
            Piece::Egg { c, r, h } => (
                c - Vec3::new(r.x, 0.3 * h, r.y),
                c + Vec3::new(r.x, 1.1 * h, r.y),
            ),
            Piece::Tube { a, b, w, h, .. } => {
                let m = Vec3::new(w, h, w) * 0.6;
                (a.min(b) - m, a.max(b) + m + Vec3::Y * h)
            }
            Piece::Shaft { c, r, from } => (
                Vec3::new(c.x - r, from, c.z - r),
                Vec3::new(c.x + r, from + 40.0, c.z + r),
            ),
        }
    }
}

/// Polynomial smooth minimum (reach `k`).
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// The pieces of a cave's hollow from its record, its floors raised by `lift` (the mouths'
/// outer ends stay on the ground: `ground` under them, in the frame).
pub fn pieces(cave: &CaveDef, lift: f32, ground: &dyn Fn(f32, f32) -> f32) -> Vec<Piece> {
    let up = Vec3::Y * lift;
    let mut out: Vec<Piece> = cave
        .chambers
        .iter()
        .map(|c| Piece::Egg {
            c: v3(c.at) + up,
            r: Vec2::new(c.size[0], c.size[1]),
            h: c.height,
        })
        .collect();
    for p in &cave.passages {
        let Some(from) = cave.chamber(&p.from) else {
            continue;
        };
        let a = v3(from.at) + up;
        if p.is_shaft() {
            out.push(Piece::Shaft {
                c: a,
                r: p.width * 0.5,
                from: a.y + from.height * 0.7,
            });
            continue;
        }
        let mut pts = vec![a];
        pts.extend(p.via.iter().map(|v| v3(*v) + up));
        if p.is_mouth() {
            let Some(o) = p.out else { continue };
            // Out on the ground, a little under it so the floor meets it without a step.
            pts.push(Vec3::new(o[0], ground(o[0], o[2]) - 0.04, o[2]));
        } else if let Some(to) = cave.chamber(&p.to) {
            pts.push(v3(to.at) + up);
        } else {
            continue;
        }
        let n = pts.len() - 1;
        for (i, w) in pts.windows(2).enumerate() {
            out.push(Piece::Tube {
                a: w[0],
                b: w[1],
                w: p.width,
                h: p.height,
                open: p.is_mouth() && i == n - 1,
            });
        }
    }
    out
}

/// A cave's field over its frame, with the ground under it sampled once.
pub struct Carving {
    pub pieces: Vec<Piece>,
    pub cover: f32,
    pub seed: u64,
    /// The hollow's bounds (with room for the walls' roughness).
    lo: Vec3,
    hi: Vec3,
}

impl Carving {
    pub fn new(cave: &CaveDef, pieces: Vec<Piece>) -> Self {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in &pieces {
            let (a, b) = p.bounds();
            lo = lo.min(a);
            hi = hi.max(b);
        }
        Self {
            pieces,
            cover: cave.cover,
            seed: cave.seed,
            lo: lo - Vec3::splat(1.2),
            hi: hi + Vec3::splat(1.2),
        }
    }

    /// The knoll's top over (x, z): the pieces' humps joined smoothly, lumpy.
    pub fn top(&self, x: f32, z: f32) -> f32 {
        let mut t = f32::MIN;
        for p in &self.pieces {
            if let Some(h) = p.hump(x, z, self.cover) {
                t = if t == f32::MIN { h } else { -smin(-t, -h, 3.0) };
            }
        }
        let lumps = noise::quick::fbm2(
            f64::from(x) * 0.07,
            f64::from(z) * 0.07,
            self.seed,
            3,
            2.1,
            0.5,
        );
        t + lumps * 1.1
    }

    /// The hollow at `p`: its distance (negative inside), roughened.
    pub fn void(&self, p: Vec3) -> f32 {
        if p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() {
            return 3.0;
        }
        let (mut d, mut floor, mut rough) = (f32::MAX, 0.0, 0.0);
        for piece in &self.pieces {
            let (e, f, r) = piece.void(p);
            if e < d {
                floor = f;
                rough = r;
            }
            d = if d == f32::MAX { e } else { smin(d, e, JOIN) };
        }
        // The smooth join digs under the floors where many pieces meet: the floor holds.
        d = d.max(floor - p.y);
        if d > 2.0 {
            return d;
        }
        let wall = smoothstep(0.2, 1.1, p.y - floor);
        let n = noise::fbm3(
            f64::from(p.x) * 0.55,
            f64::from(p.y) * 0.7,
            f64::from(p.z) * 0.55,
            self.seed ^ 0x5eed,
            3,
            2.2,
            0.5,
        );
        let grit = noise::fbm3(
            f64::from(p.x) * 2.4,
            f64::from(p.y) * 2.4,
            f64::from(p.z) * 2.4,
            self.seed ^ 0x9e17,
            2,
            2.0,
            0.5,
        );
        d + rough * n * wall + (0.05 * wall + 0.015) * grit
    }

    /// The rock's field: negative in solid rock.
    pub fn field(&self, p: Vec3, top: f32) -> f32 {
        let outer = p.y - top;
        if outer > 0.6 {
            return outer;
        }
        outer.max(-self.void(p))
    }

    /// Whether the surface at `p` is the knoll's outside (else the hollow's).
    pub fn outside(&self, p: Vec3) -> bool {
        p.y - self.top(p.x, p.z) > -self.void(p)
    }
}

/// The grid a carving is meshed on: from `lo`, `n` corners a side, `CELL` apart.
#[derive(Debug, Clone, Copy)]
pub struct Grid {
    pub lo: Vec3,
    pub n: [usize; 3],
}

impl Grid {
    /// Round the knoll, from under the lowest ground to over the highest top.
    pub fn round(carving: &Carving, ground: &dyn Fn(f32, f32) -> f32) -> Self {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        let mut top = f32::MIN;
        for p in &carving.pieces {
            let (a, b) = p.bounds();
            if !matches!(p, Piece::Shaft { .. }) {
                lo = lo.min(a);
                hi = hi.max(b);
            }
            if let Some(h) = p.hump((a.x + b.x) * 0.5, (a.z + b.z) * 0.5, carving.cover) {
                top = top.max(h);
            }
        }
        let g0 = [
            (lo.x, lo.z),
            (hi.x, lo.z),
            (lo.x, hi.z),
            (hi.x, hi.z),
            ((lo.x + hi.x) * 0.5, (lo.z + hi.z) * 0.5),
        ]
        .into_iter()
        .map(|(x, z)| ground(x, z))
        .fold(f32::MAX, f32::min);
        // An egg's knoll falls slower along its long side (its rim distance is measured in
        // its mean radius): reach out far enough that every hump is under the ground at the
        // grid's sides, so the rock's edge never shows.
        let fall = carving
            .pieces
            .iter()
            .filter_map(|p| match *p {
                Piece::Egg { r, .. } => Some((r.x + r.y) * 0.5 / r.max_element()),
                _ => None,
            })
            .fold(1.0f32, f32::min)
            * SLOPE;
        let reach = ((top + 1.5 - (g0 - 1.0)) / fall).max(2.0) + 1.0;
        // Off the round numbers, so no level floor lies exactly on a row of samples (a zero
        // there pinches the surface).
        let lo = Vec3::new(
            lo.x - reach - 0.0731,
            g0 - 1.2 - 0.0413,
            lo.z - reach - 0.1129,
        );
        let hi = Vec3::new(hi.x + reach, top + 2.5, hi.z + reach);
        let n = ((hi - lo) / CELL).ceil();
        Self {
            lo,
            n: [n.x as usize + 1, n.y as usize + 1, n.z as usize + 1],
        }
    }

    fn at(&self, i: usize, j: usize, k: usize) -> Vec3 {
        self.lo + Vec3::new(i as f32, j as f32, k as f32) * CELL
    }
}

/// The carved rock as triangles in the cave's frame: positions, normals and triangles
/// (counter-clockwise seen from the open side).
#[derive(Debug, Clone, Default)]
pub struct Rock {
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
}

/// Samples the field on the grid (in slabs across threads) and meshes its zero surface with
/// naive surface nets: one vertex per cell the surface crosses (the mean of its edges'
/// crossings), a quad per crossed edge.
pub fn surface_nets(carving: &Carving, grid: Grid) -> Rock {
    let [nx, ny, nz] = grid.n;
    // The knoll's top per column, then the field per corner.
    let mut tops = vec![0.0f32; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let p = grid.at(i, 0, k);
            tops[k * nx + i] = carving.top(p.x, p.z);
        }
    }
    let idx = |i: usize, j: usize, k: usize| (k * ny + j) * nx + i;
    let mut f = vec![0.0f32; nx * ny * nz];
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 8));
    let slab = nz.div_ceil(threads);
    std::thread::scope(|s| {
        for (t, chunk) in f.chunks_mut(slab * ny * nx).enumerate() {
            let tops = &tops;
            s.spawn(move || {
                for (n, v) in chunk.iter_mut().enumerate() {
                    let at = t * slab * ny * nx + n;
                    let k = at / (ny * nx);
                    let j = (at / nx) % ny;
                    let i = at % nx;
                    *v = carving.field(grid.at(i, j, k), tops[k * nx + i]);
                }
            });
        }
    });
    // A vertex in every crossed cell.
    let (cx, cy, cz) = (nx - 1, ny - 1, nz - 1);
    let cell = |i: usize, j: usize, k: usize| (k * cy + j) * cx + i;
    let mut vert = vec![u32::MAX; cx * cy * cz];
    let mut points = Vec::new();
    const CORNERS: [(usize, usize, usize); 8] = [
        (0, 0, 0),
        (1, 0, 0),
        (0, 1, 0),
        (1, 1, 0),
        (0, 0, 1),
        (1, 0, 1),
        (0, 1, 1),
        (1, 1, 1),
    ];
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for k in 0..cz {
        for j in 0..cy {
            for i in 0..cx {
                let v: [f32; 8] = CORNERS.map(|(a, b, c)| f[idx(i + a, j + b, k + c)]);
                let solid = v.iter().filter(|x| **x < 0.0).count();
                if solid == 0 || solid == 8 {
                    continue;
                }
                let (mut sum, mut n) = (Vec3::ZERO, 0.0);
                for (a, b) in EDGES {
                    if (v[a] < 0.0) != (v[b] < 0.0) {
                        let t = v[a] / (v[a] - v[b]);
                        let pa = Vec3::new(
                            CORNERS[a].0 as f32,
                            CORNERS[a].1 as f32,
                            CORNERS[a].2 as f32,
                        );
                        let pb = Vec3::new(
                            CORNERS[b].0 as f32,
                            CORNERS[b].1 as f32,
                            CORNERS[b].2 as f32,
                        );
                        sum += pa + (pb - pa) * t;
                        n += 1.0;
                    }
                }
                vert[cell(i, j, k)] = points.len() as u32;
                points.push(grid.at(i, j, k) + sum / n * CELL);
            }
        }
    }
    // A quad across every crossed edge between four crossed cells.
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let mut normals = vec![Vec3::ZERO; points.len()];
    let mut quad = |q: [u32; 4], open: Vec3, tris: &mut Vec<[u32; 3]>| {
        if q.contains(&u32::MAX) {
            return;
        }
        let p = q.map(|v| points[v as usize]);
        let mut n = (p[1] - p[0]).cross(p[2] - p[0]) + (p[2] - p[0]).cross(p[3] - p[0]);
        let q = if n.dot(open) < 0.0 {
            n = -n;
            [q[0], q[3], q[2], q[1]]
        } else {
            q
        };
        for v in q {
            normals[v as usize] += n;
        }
        tris.push([q[0], q[1], q[2]]);
        tris.push([q[0], q[2], q[3]]);
    };
    for k in 1..cz {
        for j in 1..cy {
            for i in 0..cx {
                // Along x: the four cells round the edge (i, j, k)-(i+1, j, k).
                let (a, b) = (f[idx(i, j, k)], f[idx(i + 1, j, k)]);
                if (a < 0.0) != (b < 0.0) {
                    let open = if a < 0.0 { Vec3::X } else { Vec3::NEG_X };
                    quad(
                        [
                            vert[cell(i, j - 1, k - 1)],
                            vert[cell(i, j, k - 1)],
                            vert[cell(i, j, k)],
                            vert[cell(i, j - 1, k)],
                        ],
                        open,
                        &mut tris,
                    );
                }
            }
        }
    }
    for k in 1..cz {
        for j in 0..cy {
            for i in 1..cx {
                let (a, b) = (f[idx(i, j, k)], f[idx(i, j + 1, k)]);
                if (a < 0.0) != (b < 0.0) {
                    let open = if a < 0.0 { Vec3::Y } else { Vec3::NEG_Y };
                    quad(
                        [
                            vert[cell(i - 1, j, k - 1)],
                            vert[cell(i, j, k - 1)],
                            vert[cell(i, j, k)],
                            vert[cell(i - 1, j, k)],
                        ],
                        open,
                        &mut tris,
                    );
                }
            }
        }
    }
    for k in 0..cz {
        for j in 1..cy {
            for i in 1..cx {
                let (a, b) = (f[idx(i, j, k)], f[idx(i, j, k + 1)]);
                if (a < 0.0) != (b < 0.0) {
                    let open = if a < 0.0 { Vec3::Z } else { Vec3::NEG_Z };
                    quad(
                        [
                            vert[cell(i - 1, j - 1, k)],
                            vert[cell(i, j - 1, k)],
                            vert[cell(i, j, k)],
                            vert[cell(i - 1, j, k)],
                        ],
                        open,
                        &mut tris,
                    );
                }
            }
        }
    }
    let normals = normals
        .into_iter()
        .map(|n| n.try_normalize().unwrap_or(Vec3::Y))
        .collect();
    Rock {
        points,
        normals,
        tris,
    }
}

/// Drops the triangles buried `depth` under the ground (all three corners): the knoll's skirt
/// runs on under the land only so its edge never shows.
pub fn bury(rock: &mut Rock, ground: &dyn Fn(f32, f32) -> f32, depth: f32) {
    let points = &rock.points;
    rock.tris.retain(|t| {
        t.iter().any(|v| {
            let p = points[*v as usize];
            p.y > ground(p.x, p.z) - depth
        })
    });
}

/// What a triangle of the rock is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Skin {
    /// The knoll's gentle slopes.
    Turf,
    /// The knoll's crags and the mouths' faces.
    Crag,
    /// Inside: the walls and roofs.
    Rock,
    /// Inside: the floors.
    Floor,
}

/// Each triangle's skin, by which surface it lies on and how it faces.
pub fn skins(carving: &Carving, rock: &Rock) -> Vec<Skin> {
    rock.tris
        .iter()
        .map(|t| {
            let p = t.map(|v| rock.points[v as usize]);
            let c = (p[0] + p[1] + p[2]) / 3.0;
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            if carving.outside(c) {
                if n.y > 0.66 { Skin::Turf } else { Skin::Crag }
            } else if n.y > 0.62 {
                Skin::Floor
            } else {
                Skin::Rock
            }
        })
        .collect()
}

fn skin_color(skin: Skin, p: Vec3, salt: u64) -> [f32; 4] {
    let patch = hash01(
        (p.x * 0.7).floor() as i64,
        (p.y * 0.7).floor() as i64,
        (p.z * 0.7).floor() as i64,
        salt,
    );
    let fine = hash01(
        (p.x * 2.6).floor() as i64,
        (p.y * 2.6).floor() as i64,
        (p.z * 2.6).floor() as i64,
        salt ^ 7,
    );
    let v = 0.82 + 0.22 * patch + 0.07 * fine;
    match skin {
        Skin::Turf => [v * 1.02, v, v * 0.92, 1.0],
        Skin::Crag => [v * 1.03, v, v * 0.95, 1.0],
        // Streaked darker where water runs down.
        Skin::Rock => {
            let streak = 0.86
                + 0.14
                    * hash01(
                        (p.x * 4.0).floor() as i64,
                        0,
                        (p.z * 4.0).floor() as i64,
                        salt ^ 3,
                    );
            [v * streak, v * streak, v * streak * 1.02, 1.0]
        }
        Skin::Floor => [v * 0.95, v * 0.9, v * 0.84, 1.0],
    }
}

fn skin_material(skin: Skin) -> StandardMaterial {
    match skin {
        Skin::Turf => mat(MaterialPreset::Grass, [0.6, 0.72, 0.44]).with_roughness(0.95),
        Skin::Crag => mat(MaterialPreset::Rock, [0.6, 0.58, 0.54]),
        Skin::Rock => mat(MaterialPreset::Rock, [0.42, 0.4, 0.38]).with_roughness(0.82),
        Skin::Floor => mat(MaterialPreset::ForestSoil, [0.4, 0.35, 0.29]),
    }
}

/// One skin's vertices, triangles and where each rock point went in it.
type SkinPart = (Vec<Vertex>, Vec<u32>, BTreeMap<u32, u32>);

/// The rock's meshes, one per skin (each with its own vertices).
pub fn meshes(rock: &Rock, skins: &[Skin], salt: u64) -> Vec<(Skin, Mesh)> {
    let mut by: BTreeMap<Skin, SkinPart> = BTreeMap::new();
    for (t, skin) in rock.tris.iter().zip(skins) {
        let (verts, idx, map) = by.entry(*skin).or_default();
        for v in t {
            let i = *map.entry(*v).or_insert_with(|| {
                let p = rock.points[*v as usize];
                verts.push(Vertex {
                    position: p.to_array(),
                    normal: rock.normals[*v as usize].to_array(),
                    uv: [p.x * 0.25, p.z * 0.25],
                    color: skin_color(*skin, p, salt),
                });
                (verts.len() - 1) as u32
            });
            idx.push(i);
        }
    }
    by.into_iter()
        .map(|(s, (v, i, _))| (s, Mesh::new(v, i)))
        .collect()
}

// --- Building and seating -----------------------------------------------------------------

fn origin(world: &World, s: &CaveSite) -> DVec3 {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    site.at(s.at)
}

fn turn(s: &CaveSite) -> Quat {
    Quat::from_rotation_y((s.yaw_deg as f32).to_radians())
}

/// A frame point of cave `s` in the world (before seating: on the site's ground level).
pub fn point(world: &World, s: &CaveSite, local: Vec3) -> DVec3 {
    let lift = world
        .get_resource::<CavesSeated>()
        .and_then(|c| c.0.get(s.id).copied())
        .map_or(0.0, |h| h - origin(world, s).y);
    origin(world, s) + (turn(s) * local).as_dvec3() + DVec3::Y * lift
}

/// Builds every cave's rooms, openings, chests, lights, traps and places (`Startup`, after
/// the stage); the rock comes when it is seated.
pub fn build(world: &mut World) {
    let Some(records) = world.get_resource::<RpgRecords>().cloned() else {
        return;
    };
    for s in CAVES {
        let Some(def) = records.dungeons.get(s.id).cloned() else {
            continue;
        };
        let Some(cave) = def.cave.clone() else {
            continue;
        };
        let before: std::collections::HashSet<Entity> =
            world.query::<Entity>().iter(world).collect();
        let o = origin(world, &s);
        let mut queue = bevy_ecs::world::CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, world);
            let mut b = Builder::at(&mut commands, o);
            b.yaw = s.yaw_deg as f32;
            let flat = |_: f32, _: f32| 0.0;
            let ps = pieces(&cave, 0.0, &flat);
            let carving = Carving::new(&cave, ps);
            rooms(&mut b, &s, &def, &cave, &carving);
            contents(&mut b, &s, &def, &cave);
            b.c.spawn((
                Name::new(format!("cave state {}", s.id)),
                CaveState::default(),
                stage_id(&format!("cave state {}", s.id)),
                Saved,
            ));
            b.c.spawn((
                Name::new(s.id),
                Transform::from_translation(b.p(0.0, 0.0, f64::from(mouth_out(&cave).z))),
            ));
        }
        queue.apply(world);
        let built: Vec<Entity> = world
            .query_filtered::<Entity, Without<IsResource>>()
            .iter(world)
            .filter(|e| !before.contains(e))
            .collect();
        for e in built {
            world.entity_mut(e).insert(CavePart(s.id));
        }
    }
}

/// The main mouth's outer floor point (the first mouth's), in the frame.
fn mouth_out(cave: &CaveDef) -> Vec3 {
    cave.passages
        .iter()
        .find_map(|p| p.out.filter(|_| p.is_mouth()).map(v3))
        .unwrap_or(Vec3::new(0.0, 0.0, 10.0))
}

fn stone_room() -> FireRoom {
    FireRoom {
        lining: Lining::Stone,
        lining_kg_m2: 0.0,
        pace: 3.0,
    }
}

fn arr(p: Vec3) -> [f64; 3] {
    [f64::from(p.x), f64::from(p.y), f64::from(p.z)]
}

/// A room's box: its low and high corners in the cave's frame.
type RoomBox = ([f64; 3], [f64; 3]);

/// Each chamber's room (its egg's middle and the near half of every passage it opens on),
/// the mouths' openings to the outside and the cracks' to the sky.
fn rooms(b: &mut Builder, s: &CaveSite, def: &DungeonDef, cave: &CaveDef, carving: &Carving) {
    let mut boxes: BTreeMap<&str, Vec<RoomBox>> = BTreeMap::new();
    for c in &cave.chambers {
        let at = v3(c.at);
        let half = Vec3::new(c.size[0] * 0.78, 0.0, c.size[1] * 0.78);
        boxes.entry(c.id.as_str()).or_default().push((
            arr(at - half - Vec3::Y * 0.2),
            arr(at + half + Vec3::Y * (c.height * 0.95)),
        ));
    }
    for p in &cave.passages {
        if p.is_shaft() {
            continue;
        }
        let Some(from) = cave.chamber(&p.from) else {
            continue;
        };
        let mut pts = vec![v3(from.at)];
        pts.extend(p.via.iter().map(|v| v3(*v)));
        let to = if p.is_mouth() {
            p.out.map(v3)
        } else {
            cave.chamber(&p.to).map(|c| v3(c.at))
        };
        let Some(to) = to else { continue };
        pts.push(to);
        // Samples every 1.2 m; each goes to the nearer end's chamber (a mouth's all to its
        // chamber, up to where the passage comes out from under the knoll).
        let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut walked = 0.0;
        let mut mouth_at = None;
        for w in pts.windows(2) {
            let len = w[0].distance(w[1]);
            let steps = (len / 1.2).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let q = w[0].lerp(w[1], t);
                let along = walked + len * t;
                if p.is_mouth() && carving.top(q.x, q.z) < q.y + p.height + 0.2 {
                    mouth_at.get_or_insert((q, (w[1] - w[0]).normalize_or_zero()));
                    continue;
                }
                let owner = if p.is_mouth() || along < total * 0.5 {
                    p.from.as_str()
                } else {
                    p.to.as_str()
                };
                let half = Vec3::new(p.width * 0.42, 0.0, p.width * 0.42);
                boxes.entry(owner).or_default().push((
                    arr(q - half - Vec3::Y * 0.2),
                    arr(q + half + Vec3::Y * (p.height * 0.9)),
                ));
            }
            walked += len;
        }
        if let Some((q, dir)) = mouth_at {
            let yaw = dir.x.atan2(dir.z).to_degrees();
            b.portal(
                &format!("{} mouth", def.name),
                arr(q + Vec3::Y * (p.height * 0.5)),
                yaw,
                false,
                [p.width * 0.5, p.height * 0.5],
                PortalKind::Opening,
                1.0,
                ("", &room_name(s.id, &p.from)),
            );
        }
    }
    for (chamber, bx) in boxes {
        b.room(&room_name(s.id, chamber), &bx, stone_room(), -2.2);
    }
    // The cracks to the sky: an opening up through the roof.
    for p in cave.passages.iter().filter(|p| p.is_shaft()) {
        let Some(c) = cave.chamber(&p.from) else {
            continue;
        };
        b.portal(
            &format!("{} crack", def.name),
            arr(v3(c.at) + Vec3::Y * (c.height * 0.92)),
            0.0,
            true,
            [p.width * 0.4, p.width * 0.4],
            PortalKind::Window,
            1.0,
            ("", &room_name(s.id, &p.from)),
        );
    }
}

fn chamber_point(cave: &CaveDef, at: &str, offset: [f32; 3]) -> Option<Vec3> {
    cave.chamber(at).map(|c| v3(c.at) + v3(offset))
}

/// The record's chests, lights, traps and the wolves' leavings.
fn contents(b: &mut Builder, s: &CaveSite, def: &DungeonDef, cave: &CaveDef) {
    for (i, c) in def.chests.iter().enumerate() {
        let Some(at) = chamber_point(cave, &c.at, c.offset) else {
            continue;
        };
        let key = format!("{} {} {i}", s.id, c.name.to_lowercase());
        let (kind, size, color) = match c.look.as_str() {
            "crate" => (Some(Kind::Crate), Vec3::new(0.8, 0.6, 0.6), 0x6b5236),
            "pack" => (None, Vec3::new(0.5, 0.32, 0.36), 0x5a4a34),
            _ => (Some(Kind::Chest), Vec3::new(0.9, 0.56, 0.6), 0x2e2620),
        };
        let lo = at - Vec3::new(size.x, 0.0, size.z) * 0.5;
        let hi = at + Vec3::new(size.x * 0.5, size.y, size.z * 0.5);
        let e = b.bx(
            &key,
            arr(lo),
            arr(hi),
            StandardMaterial::hex(color).with_roughness(0.8),
        );
        let mut box_ = ItemContainer::with_loot(&c.name, &c.loot);
        box_.owner = (!def.owner.is_empty()).then(|| def.owner.clone());
        b.c.entity(e)
            .insert((box_, stage_id(&key), Saved, CaveChest(s.id)));
        if let Some(kind) = kind {
            b.c.entity(e).insert(FurnitureLook {
                kind,
                size,
                seed: i as u64 + 3,
            });
        }
    }
    for (i, l) in def.lights.iter().enumerate() {
        let Some(at) = chamber_point(cave, &l.at, l.offset) else {
            continue;
        };
        let name = format!("{} {} {i}", s.id, l.kind);
        match l.kind.as_str() {
            "lantern" => {
                b.lamp(
                    &name,
                    lantern(CELLAR_LANTERN_LM),
                    arr(at + Vec3::Y * 0.02),
                    1.0,
                    LitHours::always(),
                );
            }
            "candle" => {
                b.lamp(
                    &name,
                    engine_fire::lamps::Lamp::candle(),
                    arr(at),
                    1.0,
                    LitHours::always(),
                );
            }
            "fire" => {
                let p = b.p(f64::from(at.x), f64::from(at.y), f64::from(at.z));
                let fire =
                    b.c.spawn((
                        engine_fire::hearth(0.6, Vec3::Y * 3.0),
                        Transform::from_translation(p),
                    ))
                    .id();
                // The hearth names itself; this one is the cave's.
                b.c.entity(fire)
                    .remove::<engine_fire::Flue>()
                    .insert(Name::new(name.clone()));
                let stones = prop(
                    b.c,
                    &format!("{name} stones"),
                    Transform::from_translation(p),
                    Shape::Torus {
                        radius: 0.5,
                        tube: 0.12,
                        segments: 14,
                    },
                    mat(MaterialPreset::Rock, [0.4, 0.38, 0.35]),
                );
                let _ = stones;
            }
            // Daylight down a crack: a cool soft light under it.
            _ => {
                let c = cave.chamber(&l.at).map_or(3.0, |c| c.height);
                b.light(
                    &name,
                    arr(at + Vec3::Y * (c * 0.75)),
                    900.0,
                    c * 3.0,
                    [0.78, 0.86, 1.0],
                );
            }
        }
    }
    for (i, t) in def.traps.iter().enumerate() {
        let Some(at) = chamber_point(cave, &t.at, t.offset) else {
            continue;
        };
        let name = format!("{} pressure plate {i}", s.id);
        b.deco(
            &format!("{name} stone"),
            arr(at - Vec3::new(0.42, -0.01, 0.42)),
            arr(at + Vec3::new(0.42, 0.035, 0.42)),
            mat(MaterialPreset::Cobblestone, [0.44, 0.42, 0.4]),
        );
        let mut trap = Trap {
            dungeon: s.id.into(),
            ..Default::default()
        };
        if !t.kind.is_empty() {
            trap.kind = t.kind.clone();
        }
        if t.hide > 0 {
            trap.hide = t.hide;
        }
        if t.difficulty > 0.0 {
            trap.difficulty = t.difficulty;
        }
        b.c.spawn((
            Name::new(name.clone()),
            Transform::from_translation(b.p(
                f64::from(at.x),
                f64::from(at.y) + 0.05,
                f64::from(at.z),
            )),
            trap,
            Interactable {
                enabled: false,
                ..Interactable::new("Disarm the pressure plate").reach(1.8)
            },
            stage_id(&name),
            Saved,
        ));
    }
    // A den is strewn with what its wolves brought home.
    if def.foes.iter().any(|f| f.foe.starts_with("wolf")) {
        for c in &cave.chambers {
            for k in 0..(c.size[0] * c.size[1] / 3.0) as u32 {
                let a = hash01(k as i64, 3, 1, s.id.len() as u64 + 5) * std::f32::consts::TAU;
                let r = hash01(k as i64, 4, 1, 11).sqrt() * c.size[0].min(c.size[1]) * 0.6;
                let p = v3(c.at) + Vec3::new(a.cos() * r, 0.05, a.sin() * r);
                prop(
                    b.c,
                    "den bone",
                    Transform::from_translation(b.p(
                        f64::from(p.x),
                        f64::from(p.y),
                        f64::from(p.z),
                    ))
                    .with_rotation(Quat::from_rotation_y(a * 1.7) * Quat::from_rotation_z(1.5)),
                    Shape::Capsule {
                        radius: 0.025 + 0.015 * hash01(k as i64, 5, 1, 2),
                        height: 0.22 + 0.2 * hash01(k as i64, 6, 1, 2),
                        segments: 6,
                    },
                    StandardMaterial::hex(0xd6cbb0).with_roughness(0.85),
                );
            }
        }
    }
}

/// Seats each cave once its ground is known (`Update`): raises it so every floor inside is
/// over the ground, then grows its rock.
pub fn seat(world: &mut World) {
    let done = world.get_resource::<CavesSeated>().map_or(0, |c| c.0.len());
    if done >= CAVES.len() {
        return;
    }
    let Some(records) = world.get_resource::<RpgRecords>().cloned() else {
        return;
    };
    let mut seated = world
        .get_resource::<CavesSeated>()
        .cloned()
        .unwrap_or_default();
    for s in CAVES {
        if seated.0.contains_key(s.id) {
            continue;
        }
        let Some(cave) = records.dungeons.get(s.id).and_then(|d| d.cave.clone()) else {
            seated.0.insert(s.id, 0.0);
            continue;
        };
        let o = origin(world, &s);
        let rot = turn(&s);
        let land = world.get_resource::<engine::world::Ground>().cloned();
        let base = land
            .as_ref()
            .and_then(|g| g.0.height(DVec3::new(o.x, 1000.0, o.z)))
            .unwrap_or(o.y);
        let ground = |x: f32, z: f32| -> f32 {
            let w = o + (rot * Vec3::new(x, 0.0, z)).as_dvec3();
            land.as_ref()
                .and_then(|g| g.0.height(DVec3::new(w.x, 1000.0, w.z)))
                .map_or(0.0, |h| (h - base) as f32)
        };
        // Every floor inside over the ground under it.
        let flat = pieces(&cave, 0.0, &ground);
        let mut lift = 0.0f32;
        for p in &flat {
            // The middles and the rims, so no slope of the land shows through a floor.
            let samples: Vec<Vec3> = match *p {
                Piece::Egg { c, r, .. } => (0..17)
                    .map(|k| {
                        let a = k as f32 * std::f32::consts::TAU / 8.0;
                        let m = match k {
                            16 => 0.0,
                            0..8 => 0.6,
                            _ => 1.0,
                        };
                        c + Vec3::new(a.cos() * r.x * m, 0.0, a.sin() * r.y * m)
                    })
                    .collect(),
                Piece::Tube {
                    a,
                    b,
                    w,
                    open: false,
                    ..
                } => {
                    let side = Vec3::new(b.z - a.z, 0.0, a.x - b.x).normalize_or_zero() * w * 0.5;
                    (0..=4)
                        .flat_map(|k| {
                            let q = a.lerp(b, k as f32 / 4.0);
                            [q, q + side, q - side]
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            for q in samples {
                lift = lift.max(ground(q.x, q.z) + 0.06 - q.y);
            }
        }
        let carving = Carving::new(&cave, pieces(&cave, lift, &ground));
        let grid = Grid::round(&carving, &ground);
        let mut rock = surface_nets(&carving, grid);
        bury(&mut rock, &ground, 0.4);
        let sk = skins(&carving, &rock);
        let at = DVec3::new(o.x, base, o.z);
        // The built things up onto the seat.
        let dy = base + f64::from(lift) - o.y;
        let mut q = world.query::<(&CavePart, &mut Transform, Option<&ChildOf>)>();
        for (part, mut t, parent) in q.iter_mut(world) {
            if part.0 == s.id && parent.is_none() {
                t.translation.y += dy;
            }
        }
        if !rock.tris.is_empty() {
            let meshes = meshes(&rock, &sk, s.id.len() as u64 * 977);
            for (skin, mesh) in meshes {
                let r = world
                    .get_resource_mut::<Assets<Mesh>>()
                    .map(|mut a| MeshRenderer::new(a.add(mesh), skin_material(skin)));
                let mut e = world.spawn((
                    Name::new(format!("{} rock {skin:?}", s.id).to_lowercase()),
                    Transform::from_translation(at).with_rotation(rot),
                    CavePart(s.id),
                ));
                if let Some(r) = r {
                    e.insert(r);
                }
            }
            world.spawn((
                Name::new(format!("{} rock collider", s.id)),
                Transform::from_translation(at).with_rotation(rot),
                CavePart(s.id),
                RigidBody::fixed(),
                Collider {
                    shape: ColliderShape::TriMesh {
                        vertices: rock.points.into(),
                        indices: rock.tris.into(),
                    },
                    ..Default::default()
                },
            ));
        }
        seated.0.insert(s.id, base + f64::from(lift));
    }
    world.insert_resource(seated);
}

// --- What goes on in a cave ----------------------------------------------------------------

fn call(world: &mut World, api: &str, args: Value) -> Option<Value> {
    engine::core::registry::call_api(world, api, args).ok()
}

fn state(world: &mut World, id: &str) -> Option<(Entity, CaveState)> {
    let name = format!("cave state {id}");
    let mut q = world.query::<(Entity, &Name, &CaveState)>();
    q.iter(world)
        .find(|(_, n, _)| n.as_str() == name)
        .map(|(e, _, s)| (e, s.clone()))
}

/// The room of cave `id` a point is in, if any.
fn room_of(world: &World, id: &str, at: DVec3) -> Option<String> {
    let prefix = format!("cave.{id}.");
    world
        .get_resource::<Indoors>()
        .and_then(|i| i.room_at(at))
        .map(|r| r.name.clone())
        .filter(|n| n.starts_with(&prefix))
}

/// Brings the cave's foes (but the beaten), each lying up in its chamber until it hears the
/// player.
fn rouse(world: &mut World, s: &CaveSite, def: &DungeonDef, st: &CaveState) {
    let Some(cave) = def.cave.as_ref() else {
        return;
    };
    for (gi, f) in def.foes.iter().enumerate() {
        let Some(c) = cave.chamber(&f.at) else {
            continue;
        };
        for n in 0..f.count.max(1) {
            let name = if f.count > 1 {
                format!("{} {}", f.name, n + 1)
            } else {
                f.name.clone()
            };
            if st.beaten.contains(&name) || (f.boss && st.boss_beaten) {
                continue;
            }
            let a = (gi as f32 * 2.3 + n as f32 * 1.9) % std::f32::consts::TAU;
            let r = c.size[0].min(c.size[1]) * 0.4;
            let p = point(
                world,
                s,
                v3(c.at) + Vec3::new(a.cos() * r, 0.1, a.sin() * r),
            );
            let face = point(world, s, v3(c.at));
            let wolf = f.foe.starts_with("wolf");
            let spawned = if wolf {
                call(
                    world,
                    "npc.spawn_animal",
                    json!({"species": "wolf", "position": [p.x, p.y, p.z],
                           "herd": 900 + gi as u64, "range": r.max(2.0), "name": name}),
                )
            } else {
                let weapon = if f.boss { "sword_and_shield" } else { "sword" };
                call(
                    world,
                    "npc.spawn",
                    json!({"position": [p.x, p.y + 0.95, p.z], "skills": if f.boss { "veteran" } else { "soldier" },
                           "weapon": weapon, "faction": "enemy", "squad": 90 + gi as u64,
                           "name": name, "patrol_radius": r.max(1.5),
                           "face": [face.x, face.y + 0.95, face.z]}),
                )
            };
            let Some(e) =
                spawned.and_then(|v| engine::core::registry::resolve_entity(world, &v["id"]).ok())
            else {
                continue;
            };
            world.entity_mut(e).insert((
                FoeAs(f.foe.clone()),
                CaveFoe {
                    cave: s.id,
                    name: name.clone(),
                    boss: f.boss,
                    sleeping: f.sleeping,
                },
                CavePart(s.id),
            ));
            if !wolf {
                world.entity_mut(e).insert(engine_rpg::Opinion {
                    outlook: "bandits".into(),
                    faction: "bandit".into(),
                    place: s.id.into(),
                    ..Default::default()
                });
                if f.sleeping {
                    world.write_message(engine::world::MindEffect {
                        target: e,
                        kind: engine::world::MindKind::Calm,
                        secs: 1.0e6,
                        source: None,
                    });
                }
            }
        }
    }
}

/// The player heard near a lying-up foe (crouched, from nearer), or it struck, or its fellows
/// already fighting near the player: it gets up and comes at them.
fn waken(world: &mut World, h: Entity, at: DVec3, id: &str) {
    let mut q = world.query::<(Entity, &CaveFoe, &Transform, Option<&engine_npc::NpcVitals>)>();
    let foes: Vec<(Entity, bool, f64, bool)> = q
        .iter(world)
        .filter(|(_, f, _, _)| f.cave == id)
        .map(|(e, f, t, v)| {
            let hurt = v.is_some_and(|v| v.health < v.max_health * 0.999);
            (e, f.sleeping, t.translation.distance(at), hurt)
        })
        .collect();
    if !foes.iter().any(|f| f.1) {
        return;
    }
    let crouched = world.get::<MoveIntent>(h).is_some_and(|m| m.crouch);
    let hear = if crouched { 3.5 } else { 9.0 };
    let alarm = foes.iter().any(|f| !f.1 && f.2 < 14.0);
    let woke: Vec<Entity> = foes
        .into_iter()
        .filter(|f| f.1 && (f.2 < hear || f.3 || alarm))
        .map(|f| f.0)
        .collect();
    if woke.is_empty() {
        return;
    }
    for &e in &woke {
        if let Some(mut f) = world.get_mut::<CaveFoe>(e) {
            f.sleeping = false;
        }
        if let Some(mut s) = world.get_mut::<engine_npc::Spellbound>(e) {
            s.calm_until = 0.0;
        }
    }
    let ids: Vec<u64> = woke.iter().map(|e| e.to_bits()).collect();
    call(
        world,
        "npc.order",
        json!({"ids": ids, "order": {"attack": h.to_bits()}}),
    );
}

/// Fills cave `id` again: its plain foes back (the beaten forgotten), its chests new, its
/// traps armed.
pub fn fill_again(world: &mut World, id: &'static str, st: &mut CaveState) {
    st.beaten.clear();
    st.roused = false;
    let gone: Vec<Entity> = {
        let mut q = world.query::<(Entity, &CaveFoe)>();
        q.iter(world)
            .filter(|(_, f)| f.cave == id)
            .map(|(e, _)| e)
            .collect()
    };
    for e in gone {
        world.despawn(e);
    }
    let resets = hero(world)
        .and_then(|h| world.get::<dungeons::Dungeons>(h).cloned())
        .and_then(|d| d.visits.get(id).map(|v| v.resets))
        .unwrap_or(0);
    let mut q = world.query::<(&mut ItemContainer, &Name, &CaveChest)>();
    for (mut c, name, chest) in q.iter_mut(world) {
        if chest.0 == id {
            c.stacks.clear();
            c.chits = 0;
            c.rolled = false;
            c.seed = engine_rpg::loot::hash(name.as_str()) ^ u64::from(resets + 1).rotate_left(23);
        }
    }
    let mut q = world.query::<&mut Trap>();
    for mut t in q.iter_mut(world) {
        if t.dungeon == id {
            t.armed = true;
            t.found = false;
        }
    }
}

/// The plates of cave `id`: seen crouching near, disarmed by the use key, set off underfoot.
fn traps(world: &mut World, h: Entity, feet: DVec3, id: &str, used: &[(Entity, Entity)]) {
    let plates: Vec<(Entity, Trap, DVec3)> = {
        let mut q = world.query::<(Entity, &Trap, &Transform)>();
        q.iter(world)
            .filter(|(_, t, _)| t.dungeon == id)
            .map(|(e, t, tr)| (e, t.clone(), tr.translation))
            .collect()
    };
    for (plate, trap, p) in plates {
        if trap.armed {
            let crouched = world.get::<MoveIntent>(h).is_some_and(|m| m.crouch);
            if crouched && !trap.found && feet.distance(p) <= dungeons::TRAP_SEEN_M {
                dungeons::notice(world, h, plate);
            }
            let on = (feet.x - p.x).abs() < 0.42
                && (feet.z - p.z).abs() < 0.42
                && (feet.y - p.y).abs() < 0.45;
            let pressed = used.iter().any(|&(a, t)| a == h && t == plate);
            let set_off = if pressed {
                matches!(dungeons::try_disarm(world, h, plate), Ok(false))
            } else {
                on
            };
            if set_off {
                let level = engine_rpg::foes::zone_level(world, Some(h), id);
                let damage = dungeons::dart_damage(level);
                world.write_message(DamageEvent {
                    target: h,
                    amount: damage,
                    kind: DamageKind::Pierce,
                    point: feet + DVec3::Y * 1.2,
                    impulse: Vec3::ZERO,
                    source: None,
                });
                dungeons::sprung(world, h, plate, damage);
                for k in 0..3 {
                    let a = f64::from(k) * 2.2;
                    world.spawn((
                        Name::new("spent dart"),
                        Transform::from_translation(
                            p + DVec3::new(0.5 * a.cos(), 0.0, 0.5 * a.sin()),
                        ),
                        WorldItem::new("barrow_dart", 1),
                    ));
                }
            }
        }
        let t = world.get::<Trap>(plate).cloned().unwrap_or(trap);
        if let Some(mut i) = world.get_mut::<Interactable>(plate) {
            let want = t.armed && t.found;
            if i.enabled != want {
                i.enabled = want;
            }
        }
    }
}

/// The caves' going-on each frame (`Update`, exclusive): the player going in and out (and a
/// cave filling again), its foes brought, woken and beaten, its traps.
pub fn run(
    world: &mut World,
    mut uses: Local<MessageCursor<Interact>>,
    mut deaths: Local<MessageCursor<Died>>,
) {
    let used: Vec<(Entity, Entity)> = world
        .get_resource::<Messages<Interact>>()
        .map(|m| uses.read(m).map(|u| (u.actor, u.target)).collect())
        .unwrap_or_default();
    let died: Vec<Entity> = world
        .get_resource::<Messages<Died>>()
        .map(|m| deaths.read(m).map(|d| d.entity).collect())
        .unwrap_or_default();
    let Some(h) = hero(world) else {
        return;
    };
    let Some(at) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let feet = at - DVec3::Y * 0.95;
    let Some(records) = world.get_resource::<RpgRecords>().cloned() else {
        return;
    };
    for s in CAVES {
        let Some(def) = records.dungeons.get(s.id) else {
            continue;
        };
        let Some((se, mut st)) = state(world, s.id) else {
            continue;
        };
        let before = st.clone();
        let room = room_of(world, s.id, at);
        let was_inside = dungeons::inside(world, h, s.id);
        if room.is_some() && !was_inside {
            if dungeons::due_reset(world, h, s.id) {
                fill_again(world, s.id, &mut st);
                dungeons::mark_reset(world, h, s.id);
            }
            let _ = dungeons::enter(world, h, s.id);
        } else if room.is_none() && was_inside {
            dungeons::leave(world, h, s.id);
        }
        let near = at.distance(point(world, &s, Vec3::ZERO)) <= NEAR_M;
        if near && !st.roused && world.contains_resource::<CavesSeated>() {
            st.roused = true;
            rouse(world, &s, def, &st);
        }
        if st.roused {
            waken(world, h, at, s.id);
        }
        for e in &died {
            let Some(f) = world.get::<CaveFoe>(*e).cloned() else {
                continue;
            };
            if f.cave != s.id {
                continue;
            }
            if !st.beaten.contains(&f.name) {
                st.beaten.push(f.name.clone());
            }
            if f.boss && !st.boss_beaten {
                st.boss_beaten = true;
                dungeons::clear(world, h, s.id, "killed");
            }
        }
        traps(world, h, feet, s.id, &used);
        if st != before
            && let Some(mut c) = world.get_mut::<CaveState>(se)
        {
            *c = st;
        }
    }
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.register_component::<CaveState>(
        "A cave's going-on since it last filled: the foes beaten (by name), its boss beaten.",
    )
    .save_component::<CaveState>();
    app.add_systems(Update, (seat, run).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn records() -> RpgRecords {
        RpgRecords::base()
    }

    fn den() -> (DungeonDef, CaveDef) {
        let r = records();
        let d = r.dungeons.get("hollowfang_den").cloned().unwrap();
        let c = d.cave.clone().unwrap();
        (d, c)
    }

    #[test]
    fn the_caves_records_load_with_their_zones() {
        let r = records();
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        for s in CAVES {
            let d = r.dungeons.get(s.id).unwrap();
            assert!(d.cave.is_some(), "{}", s.id);
            assert_eq!(r.zones.get(s.id).map(|z| z.levels), d.levels, "{}", s.id);
        }
    }

    #[test]
    fn a_cave_is_hollow_in_every_chamber_and_passage_and_solid_round_them() {
        let (_, cave) = den();
        let flat = |_: f32, _: f32| 0.0;
        let carving = Carving::new(&cave, pieces(&cave, 0.0, &flat));
        let f = |p: Vec3| carving.field(p, carving.top(p.x, p.z));
        for c in &cave.chambers {
            let at = v3(c.at);
            assert!(f(at + Vec3::Y * 1.0) > 0.0, "{} hollow", c.id);
            assert!(f(at + Vec3::Y * 0.12) > 0.0, "{} floor walkable", c.id);
            assert!(f(at - Vec3::Y * 0.25) < 0.0, "{} floor solid", c.id);
            // (Off the middle: the bone pit's crack goes up through its roof there.)
            let roof = at + Vec3::new(c.size[0] * 0.5, c.height + carving.cover * 0.5, 0.0);
            assert!(f(roof) < 0.0, "{} roofed", c.id);
        }
        for p in pieces(&cave, 0.0, &flat) {
            if let Piece::Tube { a, b, h, .. } = p {
                for k in 1..4 {
                    let q = a.lerp(b, k as f32 / 4.0);
                    assert!(f(q + Vec3::Y * (h * 0.5)) > 0.0, "passage at {q}");
                    assert!(f(q + Vec3::Y * 0.12) > 0.0, "passage floor at {q}");
                }
            }
        }
        // The knoll over the bone pit, and open sky well away.
        assert!(carving.top(-4.5, 0.5) > 0.9 + 4.4 + 1.0);
        assert!(f(Vec3::new(60.0, 1.0, 0.0)) > 0.0);
    }

    #[test]
    fn the_rock_is_one_closed_surface_in_four_skins() {
        let (_, cave) = den();
        let flat = |_: f32, _: f32| 0.0;
        let carving = Carving::new(&cave, pieces(&cave, 0.0, &flat));
        let grid = Grid::round(&carving, &flat);
        let mut rock = surface_nets(&carving, grid);
        bury(&mut rock, &flat, 0.4);
        assert!(
            rock.tris.len() > 20_000 && rock.tris.len() < 600_000,
            "{}",
            rock.tris.len()
        );
        // No edge over the ground with one triangle: no hole anywhere you can see (the skirt
        // ends under the land). Surface nets pinch where two surfaces share a cell (an edge
        // of four triangles, at a mouth's lip): a handful at most.
        let mut edges: BTreeMap<(u32, u32), i32> = BTreeMap::new();
        for t in &rock.tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let seen =
            |(a, b): &(u32, u32)| rock.points[*a as usize].y.max(rock.points[*b as usize].y) > -0.2;
        let holes = edges.iter().filter(|(e, n)| **n == 1 && seen(e)).count();
        assert_eq!(holes, 0, "edges over the ground with one triangle");
        let pinched = edges.iter().filter(|(e, n)| **n > 2 && seen(e)).count();
        assert!(
            pinched * 2000 < edges.len(),
            "{pinched} pinched of {}",
            edges.len()
        );
        let sk = skins(&carving, &rock);
        for s in [Skin::Turf, Skin::Crag, Skin::Rock, Skin::Floor] {
            assert!(sk.contains(&s), "{s:?}");
        }
        // Inside faces open into the hollow: a floor's normal points up.
        let floor = sk.iter().position(|s| *s == Skin::Floor).unwrap();
        let t = rock.tris[floor];
        let p = t.map(|v| rock.points[v as usize]);
        assert!((p[1] - p[0]).cross(p[2] - p[0]).y > 0.0);
    }

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_npc::NpcPlugin,
            engine_rpg::RpgPlugin {
                records: Some(records()),
            },
        ));
        app.insert_resource(Site::VALLEY);
        register(&mut app);
        app.add_systems(Startup, build);
        app.world.spawn((
            Name::new("Wren"),
            engine::world::Interactor,
            crate::Hero,
            Transform::from_translation(
                Site::VALLEY.at(CAVES[0].at) + DVec3::new(0.0, 0.95, 200.0),
            ),
        ));
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "endurance"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update_n(3);
        app
    }

    #[test]
    fn a_foe_sees_a_hero_on_the_players_side_and_sides_can_change() {
        let mut app = app();
        crate::people::register(&mut app);
        let h = hero(&mut app.world).unwrap();
        // As flow::spawn_hero gives him.
        app.world
            .entity_mut(h)
            .insert(engine::world::Faction::PLAYER);
        let at = app.world.get::<Transform>(h).unwrap().translation;
        let v = call(
            &mut app.world,
            "npc.spawn",
            json!({"position": [at.x + 6.0, at.y - 0.95, at.z], "skills": "veteran",
                   "weapon": "sword", "faction": "enemy", "name": "Footpad",
                   "face": [at.x, at.y - 0.95, at.z]}),
        )
        .unwrap();
        let foe = engine::core::registry::resolve_entity(&mut app.world, &v["id"]).unwrap();
        app.update_n(180);
        let seen = call(&mut app.world, "npc.inspect", json!({"id": foe.to_bits()})).unwrap();
        assert_eq!(seen["target"].as_u64(), Some(h.to_bits()), "{seen}");
        // Talked down: on no side, nobody's foe; then turned again.
        call(
            &mut app.world,
            "game.side",
            json!({"who": "Foot*", "side": "none"}),
        )
        .unwrap();
        assert!(app.world.get::<engine::world::Faction>(foe).is_none());
        // Struck by the hero, armed and on no side: they turn on him.
        app.world.write_message(DamageEvent {
            target: foe,
            amount: 1.0,
            kind: DamageKind::Blunt,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(h),
        });
        app.update_n(2);
        assert_eq!(
            app.world.get::<engine::world::Faction>(foe),
            Some(&engine::world::Faction::RIVAL)
        );
        call(
            &mut app.world,
            "game.side",
            json!({"who": "Footpad", "side": "player"}),
        )
        .unwrap();
        assert_eq!(
            app.world.get::<engine::world::Faction>(foe),
            Some(&engine::world::Faction::PLAYER)
        );
    }

    fn hero_to(app: &mut App, local: Vec3) {
        let h = hero(&mut app.world).unwrap();
        let p = point(&app.world, &CAVES[0], local) + DVec3::Y * 0.95;
        app.world.get_mut::<Transform>(h).unwrap().translation = p;
    }

    #[test]
    fn the_den_has_rooms_its_wolves_and_its_mother_clears_it() {
        let mut app = app();
        let h = hero(&mut app.world).unwrap();
        assert!(
            app.world
                .get_resource::<CavesSeated>()
                .is_some_and(|c| c.0.len() == 2)
        );
        let (def, cave) = den();
        let throat = v3(cave.chamber("throat").unwrap().at);
        let indoors = app.world.resource::<Indoors>();
        let at = point(&app.world, &CAVES[0], throat + Vec3::Y);
        assert_eq!(
            indoors.room_at(at).map(|r| r.name.clone()),
            Some(room_name("hollowfang_den", "throat"))
        );
        // Near: the pack is brought, lying up.
        hero_to(&mut app, mouth_out(&cave) + Vec3::Z * 12.0);
        app.update_n(3);
        let foes: Vec<(Entity, CaveFoe)> = {
            let mut q = app.world.query::<(Entity, &CaveFoe)>();
            q.iter(&app.world).map(|(e, f)| (e, f.clone())).collect()
        };
        let n: u32 = def.foes.iter().map(|f| f.count).sum();
        assert_eq!(foes.len() as u32, n, "{foes:?}");
        // In at the throat.
        hero_to(&mut app, throat);
        app.update_n(2);
        assert!(dungeons::inside(&app.world, h, "hollowfang_den"));
        // The den mother beaten: cleared.
        let mother = foes.iter().find(|(_, f)| f.boss).unwrap().0;
        app.world.write_message(DamageEvent {
            target: mother,
            amount: 100_000.0,
            kind: DamageKind::Slash,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(h),
        });
        app.update_n(4);
        assert!(dungeons::is_cleared(&app.world, h, "hollowfang_den"));
        let (_, st) = state(&mut app.world, "hollowfang_den").unwrap();
        assert!(st.boss_beaten && st.beaten.contains(&"The den mother".to_string()));
    }
}
