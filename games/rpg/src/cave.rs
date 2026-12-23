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
use engine_anim::build::humanoid::{
    LEVER_DOWN, LEVER_DOWN_AT, LEVER_HANDLE, LEVER_LENGTH, LEVER_PIVOT, LEVER_UP, PULL_LEVER_SECS,
    lever_angle,
};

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
/// How thick the knoll's beds of rock are, m (its slopes step down in ledges this high).
const BED: f32 = 0.9;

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

/// Where a cave foe lies up, and where it last stood in the open hollow (kept out of the rock
/// by [`keep_foes`]).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Lair {
    pub at: DVec3,
    pub last: DVec3,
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

    /// How far from the frame's middle (x, z) the hollow reaches, m.
    pub fn reach(&self) -> f64 {
        let x = self.lo.x.abs().max(self.hi.x.abs());
        let z = self.lo.z.abs().max(self.hi.z.abs());
        f64::from(x.hypot(z))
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
        let t = t + lumps * 1.1;
        // Bedded rock where it breaks through: in patches the slopes step down in ledges, each
        // bed's face steep (bare rock) and its top gentle (turf), the beds warped so they
        // wander; between the patches, smooth turfed slopes (no wedding cake all round).
        let warp = noise::quick::fbm2(
            f64::from(x) * 0.09,
            f64::from(z) * 0.09,
            self.seed ^ 0xbed,
            3,
            2.0,
            0.5,
        ) * 0.9;
        let u = (t + warp) / BED;
        let stepped = (u.floor() + smoothstep(0.5, 0.92, u.fract())) * BED - warp;
        let patch = noise::quick::fbm2(
            f64::from(x) * 0.045,
            f64::from(z) * 0.045,
            self.seed ^ 0x1ed6e,
            2,
            2.0,
            0.5,
        );
        let ledges = 0.75 * smoothstep(-0.12, 0.3, patch);
        t * (1.0 - ledges) + stepped * ledges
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
                // Turf on the ledges, bare rock on the beds' faces and in patches where the
                // soil has washed off.
                let bare = noise::quick::fbm2(
                    f64::from(c.x) * 0.3,
                    f64::from(c.z) * 0.3,
                    carving.seed ^ 0xba5e,
                    2,
                    2.0,
                    0.5,
                ) > 0.32;
                if n.y > 0.8 && !bare {
                    Skin::Turf
                } else {
                    Skin::Crag
                }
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
        Skin::Turf => mat(MaterialPreset::Grass, [0.74, 0.84, 0.5]).with_roughness(0.95),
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
            dress(&mut b, &s, &def, &cave, &carving);
            gates_and_ways(&mut b, &s, &def, &cave);
            seams(&mut b, &s, &def, &cave, &carving);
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
    // Each chamber's box holds all of its egg, the walls' roughness and its roof: a room box
    // keeps the sky's light out (the renderer's indoor volumes), so rock outside it would glow
    // with the evening sky in the dark.
    for c in &cave.chambers {
        let at = v3(c.at);
        let half = Vec3::new(c.size[0] + WALL_M, 0.0, c.size[1] + WALL_M);
        boxes.entry(c.id.as_str()).or_default().push((
            arr(at - half - Vec3::Y * 0.4),
            arr(at + half + Vec3::Y * roof_m(c)),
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
        let mut samples: Vec<(Vec3, &str)> = Vec::new();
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
                if mouth_at.is_none() {
                    let owner = if p.is_mouth() || along < total * 0.5 {
                        p.from.as_str()
                    } else {
                        p.to.as_str()
                    };
                    samples.push((q, owner));
                }
            }
            walked += len;
        }
        // Wide enough for the walls (the last two by a mouth narrower, so its opening sits on
        // their face).
        let n = samples.len();
        for (i, (q, owner)) in samples.into_iter().enumerate() {
            let by_mouth = mouth_at.is_some() && i + 2 >= n;
            let r = if by_mouth {
                p.width * 0.42
            } else {
                p.width * 0.5 + 0.45
            };
            let half = Vec3::new(r, 0.0, r);
            boxes.entry(owner).or_default().push((
                arr(q - half - Vec3::Y * 0.3),
                arr(q + half + Vec3::Y * (p.height + 0.45)),
            ));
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
    // A cave rings long, the more the bigger the chamber (the Audio module's reverb, which
    // also hears "cave" in the name and drips water).
    for (chamber, bx) in boxes {
        let ring = cave.chamber(chamber).map_or(3.0, |c| {
            (2.2 + 0.12 * (c.size[0] + c.size[1]) + 0.15 * c.height).clamp(2.4, 4.0)
        });
        b.room_ringing(&room_name(s.id, chamber), &bx, stone_room(), -2.2, ring);
    }
    // The cracks to the sky: an opening up through the roof.
    for p in cave.passages.iter().filter(|p| p.is_shaft()) {
        let Some(c) = cave.chamber(&p.from) else {
            continue;
        };
        b.portal(
            &format!("{} crack", def.name),
            arr(v3(c.at) + Vec3::Y * roof_m(c)),
            0.0,
            true,
            [p.width * 0.4, p.width * 0.4],
            PortalKind::Window,
            1.0,
            ("", &room_name(s.id, &p.from)),
        );
    }
}

/// How far a chamber's room reaches out past its egg's widest, m (the walls' roughness).
const WALL_M: f32 = 0.7;

/// The top of a chamber's room over its floor, m: over its egg's crown and the roof's
/// roughness.
fn roof_m(c: &dungeons::Chamber) -> f32 {
    c.height * 1.04 + 0.6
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

// --- The look: what the rock dropped and what its keepers left lying -----------------------

/// How far the hollow runs from `from` along `dir` before the rock, up to `max` (`None`: it
/// runs on, out of a chamber into a passage or up a crack).
fn reach(carving: &Carving, from: Vec3, dir: Vec3, max: f32) -> Option<f32> {
    let mut t = 0.0;
    while t < max {
        if carving.void(from + dir * t) > 0.0 {
            return Some(t);
        }
        t += 0.05;
    }
    None
}

/// A frame point in the world (before seating).
fn wp(b: &Builder, p: Vec3) -> DVec3 {
    b.p(f64::from(p.x), f64::from(p.y), f64::from(p.z))
}

fn loose_rock() -> StandardMaterial {
    mat(MaterialPreset::Rock, [0.44, 0.42, 0.39])
}

/// Rock wet with what drips down it: limestone flowstone, paler and glossy.
fn wet_rock() -> StandardMaterial {
    mat(MaterialPreset::Rock, [0.56, 0.53, 0.48]).with_roughness(0.34)
}

fn root_wood() -> StandardMaterial {
    mat(MaterialPreset::Bark, [0.36, 0.27, 0.2])
}

fn cloth(hex: u32) -> StandardMaterial {
    StandardMaterial::hex(hex).with_roughness(0.95)
}

/// A rough stone `size` across (x, up, z), a little sunk, its foot on frame point `foot`;
/// solid when it is big enough to trip over.
fn stone(
    b: &mut Builder,
    name: &str,
    foot: Vec3,
    size: Vec3,
    yaw: f32,
    seed: u32,
    m: StandardMaterial,
) -> Entity {
    // Sizes in 5 cm steps and nine shapes, so like stones share their meshes.
    let size = ((size * 20.0).round() / 20.0).max(Vec3::splat(0.05));
    let centre = foot + Vec3::Y * (size.y * 0.32);
    let e = prop(
        b.c,
        name,
        Transform::from_translation(wp(b, centre))
            .with_rotation(b.turn() * Quat::from_rotation_y(yaw)),
        Shape::Rock {
            size: size.to_array(),
            seed: seed % 9,
            detail: if size.max_element() > 0.5 { 4 } else { 3 },
        },
        m,
    );
    if size.y > 0.4 {
        b.c.entity(e).insert((
            RigidBody::fixed(),
            Collider::cuboid(size * Vec3::new(0.4, 0.42, 0.4)),
        ));
    }
    e
}

/// A shape lying on the floor, turned `yaw` in the frame and scaled.
fn lay(
    b: &mut Builder,
    name: &str,
    at: Vec3,
    rot: Quat,
    scale: Vec3,
    shape: Shape,
    m: StandardMaterial,
) {
    prop(
        b.c,
        name,
        Transform::from_translation(wp(b, at))
            .with_rotation(b.turn() * rot)
            .with_scale(scale),
        shape,
        m,
    );
}

/// The wall's foot at angle `a` round chamber `c`, `inset` in from the wall, and the way out
/// to the wall; `None` where a passage opens instead.
fn wall_foot(carving: &Carving, c: &dungeons::Chamber, a: f32, inset: f32) -> Option<(Vec3, Vec3)> {
    let at = v3(c.at);
    let dir = Vec3::new(a.cos(), 0.0, a.sin());
    // The egg's width 0.3 m over its floor that way.
    let ell = 1.0 / ((a.cos() / c.size[0]).powi(2) + (a.sin() / c.size[1]).powi(2)).sqrt();
    let k = (0.3 - 0.42 * c.height) / (0.62 * c.height);
    let expect = ell * (1.0 - k * k).max(0.05).sqrt();
    let t = reach(carving, at + Vec3::Y * 0.3, dir, expect * 1.2 + 0.4)?;
    (t < expect * 1.12 + 0.3 && t > inset + 0.2).then(|| (at + dir * (t - inset), dir))
}

/// Things in a chamber that dressing must keep clear of: its chests, lights, traps, levers and
/// things lying about.
fn kept_clear(def: &DungeonDef, cave: &CaveDef, chamber: &str) -> Vec<Vec3> {
    let mut out = Vec::new();
    for c in def.chests.iter().filter(|c| c.at == chamber) {
        out.extend(chamber_point(cave, &c.at, c.offset));
    }
    for l in def
        .lights
        .iter()
        .filter(|l| l.at == chamber && l.kind != "daylight")
    {
        out.extend(chamber_point(cave, &l.at, l.offset));
    }
    for t in def.traps.iter().filter(|t| t.at == chamber) {
        out.extend(chamber_point(cave, &t.at, t.offset));
    }
    for l in def.gates.iter().filter_map(|g| g.lever.as_ref()) {
        if l.at == chamber {
            out.extend(chamber_point(cave, &l.at, l.offset));
        }
    }
    for i in def.items.iter().filter(|i| i.at == chamber) {
        out.extend(chamber_point(cave, &i.at, i.offset));
    }
    // A seam's foot by the wall (where its chamber's floor meets it that way).
    if let Some(c) = cave.chamber(chamber) {
        for v in def.veins.iter().filter(|v| v.at == chamber) {
            let a = v.bearing.to_radians();
            let ell = 1.0 / ((a.cos() / c.size[0]).powi(2) + (a.sin() / c.size[1]).powi(2)).sqrt();
            for k in [0.55, 0.75, 0.95] {
                out.push(v3(c.at) + Vec3::new(a.cos(), 0.0, a.sin()) * ell * k);
            }
        }
    }
    out
}

fn clear_of(kept: &[Vec3], p: Vec3, r: f32) -> bool {
    kept.iter()
        .all(|k| Vec2::new(k.x - p.x, k.z - p.z).length() > r)
}

/// Dresses each chamber: rubble fallen along the walls' foot with its chips round it,
/// stalactites over the floor and stalagmites by the walls, puddles where the drips land, roots
/// hanging in the mouths and round a crack to the sky; then what lives there has left lying (a
/// wolves' den its bedding and a stolen fleece, smugglers their goods, beds, table and rope).
fn dress(b: &mut Builder, s: &CaveSite, def: &DungeonDef, cave: &CaveDef, carving: &Carving) {
    use std::f32::consts::TAU;
    let salt = s.id.len() as u64 * 131 + 17;
    let r = |k: u32, j: i64| hash01(i64::from(k), j, 7, salt);
    // A worked cave (lamps, a fire) has had its floors cleared.
    let worked = def
        .lights
        .iter()
        .any(|l| l.kind == "lantern" || l.kind == "fire");
    let wolves = def.foes.iter().any(|f| f.foe.starts_with("wolf"));
    for (ci, c) in cave.chambers.iter().enumerate() {
        let at = v3(c.at);
        let j0 = ci as i64 * 100;
        let kept = kept_clear(def, cave, &c.id);
        // Rubble at the wall's foot, chips round it.
        let n = ((c.size[0] + c.size[1]) * if worked { 0.9 } else { 1.7 }) as u32;
        for k in 0..n {
            let a = (k as f32 + 0.6 * r(k, j0)) / n as f32 * TAU;
            let w = 0.28 + 0.8 * r(k, j0 + 1).powi(2);
            let Some((foot, dir)) = wall_foot(carving, c, a, w * 0.3) else {
                continue;
            };
            if !clear_of(&kept, foot, 0.9 + w * 0.5) {
                continue;
            }
            let size = Vec3::new(
                w,
                w * (0.45 + 0.3 * r(k, j0 + 2)),
                w * (0.65 + 0.35 * r(k, j0 + 3)),
            );
            stone(
                b,
                "cave rubble",
                foot,
                size,
                a * 3.1,
                k * 7 + ci as u32,
                loose_rock(),
            );
            for i in 0..3 {
                let j = j0 + 10 + i;
                let p = foot - dir * (w * 0.5 + 0.5 * r(k, j))
                    + Vec3::new(r(k, j + 5) - 0.5, 0.0, r(k, j + 9) - 0.5) * 1.2;
                if carving.void(p + Vec3::Y * 0.15) > -0.12 || !clear_of(&kept, p, 0.6) {
                    continue;
                }
                let cw = 0.05 + 0.15 * r(k, j + 13).powi(2);
                stone(
                    b,
                    "cave chip",
                    p,
                    Vec3::new(cw, cw * 0.6, cw * 0.8),
                    r(k, j + 17) * TAU,
                    k + i as u32,
                    loose_rock(),
                );
            }
        }
        // Stalactites, clear of heads in the middle, lower by the walls.
        let m = (c.size[0] * c.size[1] * if worked { 0.6 } else { 1.3 }) as u32;
        for k in 0..m {
            let j = j0 + 40;
            let a = r(k, j) * TAU;
            let f = r(k, j + 1).sqrt() * 0.8;
            let p = at + Vec3::new(a.cos() * c.size[0] * f, 0.0, a.sin() * c.size[1] * f);
            let Some(up) = reach(carving, p + Vec3::Y * 1.0, Vec3::Y, c.height * 1.4) else {
                continue;
            };
            let roof = p.y + 1.0 + up;
            let headroom = if f > 0.55 { 1.7 } else { 2.3 };
            let len = (0.2 + 0.75 * r(k, j + 2).powi(2)).min(roof - p.y - headroom);
            if len < 0.12 {
                continue;
            }
            let rad = len * (0.1 + 0.06 * r(k, j + 3));
            lay(
                b,
                "cave stalactite",
                Vec3::new(p.x, roof + 0.06 - len * 0.5, p.z),
                Quat::from_rotation_x(std::f32::consts::PI)
                    * Quat::from_rotation_y(r(k, j + 4) * TAU),
                Vec3::new(rad, len, rad * (0.8 + 0.3 * r(k, j + 5))),
                Shape::Cone {
                    radius: 1.0,
                    height: 1.0,
                    segments: 7,
                },
                wet_rock(),
            );
        }
        // Stalagmites by the walls where the drips have built them up.
        if !worked {
            for k in 0..(c.size[0] + c.size[1]) as u32 {
                let j = j0 + 60;
                let Some((foot, dir)) =
                    wall_foot(carving, c, r(k, j) * TAU, 0.5 + 0.6 * r(k, j + 1))
                else {
                    continue;
                };
                if !clear_of(&kept, foot, 1.0) {
                    continue;
                }
                let len = 0.18 + 0.55 * r(k, j + 2).powi(2);
                let rad = len * (0.2 + 0.08 * r(k, j + 3));
                lay(
                    b,
                    "cave stalagmite",
                    foot + Vec3::Y * (len * 0.5 - 0.03),
                    Quat::from_rotation_y(r(k, j + 4) * TAU),
                    Vec3::new(rad, len, rad),
                    Shape::Cone {
                        radius: 1.0,
                        height: 1.0,
                        segments: 7,
                    },
                    wet_rock(),
                );
                // A worn lump at its foot.
                stone(
                    b,
                    "cave stalagmite foot",
                    foot - dir * 0.04,
                    Vec3::splat(rad * 2.6) * Vec3::new(1.0, 0.5, 1.0),
                    0.0,
                    k,
                    wet_rock(),
                );
            }
        }
        // Puddles where the drips fall, each in a ring of damp floor.
        for k in 0..if worked { 1 } else { 2 } {
            let j = j0 + 80;
            let a = r(k, j) * TAU;
            let f = 0.15 + 0.45 * r(k, j + 1);
            let p = at + Vec3::new(a.cos() * c.size[0] * f, 0.0, a.sin() * c.size[1] * f);
            if !clear_of(&kept, p, 1.4) || carving.void(p + Vec3::Y * 1.2) > -0.6 {
                continue;
            }
            let (rx, rz) = (0.4 + 0.5 * r(k, j + 2), 0.3 + 0.35 * r(k, j + 3));
            let turn = Quat::from_rotation_y(r(k, j + 4) * TAU);
            let disc = Shape::Cylinder {
                radius: 1.0,
                height: 1.0,
                segments: 28,
            };
            lay(
                b,
                "cave damp",
                p + Vec3::Y * 0.004,
                turn,
                Vec3::new(rx * 1.45, 0.006, rz * 1.5),
                disc,
                StandardMaterial::hex(0x231f1b).with_roughness(0.45),
            );
            lay(
                b,
                "cave puddle",
                p + Vec3::Y * 0.009,
                turn,
                Vec3::new(rx, 0.006, rz),
                disc,
                StandardMaterial::hex(0x0d0f11).with_roughness(0.04),
            );
        }
    }
    roots(b, cave, carving, salt);
    if wolves {
        den_leavings(b, cave, salt);
    }
    if worked {
        smugglers_goods(b, def, cave, carving, salt);
    }
}

/// Roots hanging through the roof where the turf is thin: by each mouth and round a crack.
fn roots(b: &mut Builder, cave: &CaveDef, carving: &Carving, salt: u64) {
    use std::f32::consts::TAU;
    let r = |k: u32, j: i64| hash01(i64::from(k), j, 11, salt);
    let mut spots: Vec<(Vec3, f32)> = Vec::new();
    for (pi, p) in cave.passages.iter().enumerate() {
        let Some(c) = cave.chamber(&p.from) else {
            continue;
        };
        let at = v3(c.at);
        if p.is_mouth() {
            let to = p.via.first().copied().or(p.out).map_or(at, v3);
            let d = Vec3::new(to.x - at.x, 0.0, to.z - at.z).normalize_or_zero();
            let side = Vec3::new(d.z, 0.0, -d.x);
            for k in 0..7u32 {
                let j = pi as i64 * 20;
                let q = at
                    + d * c.size[0].max(c.size[1]) * (0.35 + 0.6 * r(k, j))
                    + side * (r(k, j + 1) - 0.5) * p.width;
                spots.push((Vec3::new(q.x, c.at[1], q.z), 1.0));
            }
        } else if p.is_shaft() {
            for k in 0..9u32 {
                let a = k as f32 / 9.0 * TAU + r(k, 3);
                let q =
                    at + Vec3::new(a.cos(), 0.0, a.sin()) * (p.width * 0.5 + 0.15 + 0.25 * r(k, 4));
                spots.push((q, 0.6));
            }
        }
    }
    for (i, (q, long)) in spots.into_iter().enumerate() {
        let Some(up) = reach(carving, q + Vec3::Y * 1.0, Vec3::Y, 8.0) else {
            continue;
        };
        let roof = q.y + 1.0 + up;
        let k = i as u32;
        for s in 0..(2 + (r(k, 30) * 3.0) as u32) {
            let j = 40 + i64::from(s) * 7;
            let len = ((0.3 + 1.2 * r(k, j)) * long).min(roof - q.y - 1.5);
            if len < 0.15 {
                continue;
            }
            let off = Vec3::new(r(k, j + 1) - 0.5, 0.0, r(k, j + 2) - 0.5) * 0.35;
            let lean = Quat::from_rotation_z((r(k, j + 3) - 0.5) * 0.4)
                * Quat::from_rotation_x((r(k, j + 4) - 0.5) * 0.4);
            let rad = 0.008 + 0.02 * r(k, j + 5);
            let top = Vec3::new(q.x + off.x, roof + 0.08, q.z + off.z);
            lay(
                b,
                "cave root",
                top - lean * Vec3::Y * (len * 0.5),
                lean,
                Vec3::new(rad, len, rad),
                Shape::Cylinder {
                    radius: 1.0,
                    height: 1.0,
                    segments: 5,
                },
                root_wood(),
            );
        }
    }
}

/// A wolves' den: trodden bedding where they lie up, a stolen ewe's fleece and its skull in the
/// pit, tufts of wool blown into the corners.
fn den_leavings(b: &mut Builder, cave: &CaveDef, salt: u64) {
    use std::f32::consts::TAU;
    let r = |k: u32, j: i64| hash01(i64::from(k), j, 13, salt);
    let sphere = Shape::Sphere {
        radius: 1.0,
        segments: 14,
    };
    if let Some(c) = cave.chamber("bed") {
        for k in 0..5u32 {
            let a = r(k, 0) * TAU;
            let f = 0.2 + 0.45 * r(k, 1);
            let p = v3(c.at) + Vec3::new(a.cos() * c.size[0] * f, 0.0, a.sin() * c.size[1] * f);
            lay(
                b,
                "den bedding",
                p,
                Quat::from_rotation_y(r(k, 2) * TAU),
                Vec3::new(0.7 + 0.35 * r(k, 3), 0.09, 0.5 + 0.25 * r(k, 4)),
                sphere,
                mat(MaterialPreset::Grass, [0.66, 0.55, 0.36]).with_roughness(1.0),
            );
        }
    }
    let Some(c) = cave.chamber("bonepit").or_else(|| cave.chambers.first()) else {
        return;
    };
    let wool = cloth(0xd8d0bf);
    let p = v3(c.at) + Vec3::new(c.size[0] * 0.35, 0.0, -c.size[1] * 0.3);
    lay(
        b,
        "den fleece",
        p,
        Quat::from_rotation_y(0.7),
        Vec3::new(0.55, 0.07, 0.42),
        sphere,
        wool,
    );
    lay(
        b,
        "den sheep skull",
        p + Vec3::new(0.7, 0.07, 0.25),
        Quat::from_rotation_y(2.1) * Quat::from_rotation_z(0.3),
        Vec3::new(0.075, 0.07, 0.13),
        sphere,
        StandardMaterial::hex(0xd6cbb0).with_roughness(0.85),
    );
    for k in 0..14u32 {
        let a = r(k, 20) * TAU;
        let f = 0.3 + 0.6 * r(k, 21);
        let q = v3(c.at) + Vec3::new(a.cos() * c.size[0] * f, 0.0, a.sin() * c.size[1] * f);
        let w = 0.04 + 0.06 * r(k, 22);
        lay(
            b,
            "den wool tuft",
            q + Vec3::Y * (w * 0.3),
            Quat::from_rotation_y(a),
            Vec3::new(w, w * 0.55, w * 0.8),
            sphere,
            wool,
        );
    }
}

/// The smugglers' goods along the walls: barrels and crates at the landing and in the store,
/// sacks, rope, a mooring post at the water's edge; in their den bedrolls, a table and stools by
/// the fire, a pot and cups.
fn smugglers_goods(
    b: &mut Builder,
    def: &DungeonDef,
    cave: &CaveDef,
    carving: &Carving,
    salt: u64,
) {
    use std::f32::consts::TAU;
    let r = |k: u32, j: i64| hash01(i64::from(k), j, 17, salt);
    let sphere = Shape::Sphere {
        radius: 1.0,
        segments: 14,
    };
    // Off the ways through: the chambers' middles and the passages' floors.
    let in_way = |q: Vec3, r: f32| -> bool {
        cave.chambers
            .iter()
            .any(|c| Vec2::new(c.at[0] - q.x, c.at[2] - q.z).length() < 1.3 + r)
            || carving.pieces.iter().any(|p| match *p {
                Piece::Tube { a, b, w, .. } => {
                    let (pa, ab) = (
                        Vec2::new(q.x - a.x, q.z - a.z),
                        Vec2::new(b.x - a.x, b.z - a.z),
                    );
                    let t = (pa.dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                    (pa - ab * t).length() < w * 0.5 + 0.2 + r
                        && (q.y - (a.y + (b.y - a.y) * t)).abs() < 2.0
                }
                _ => false,
            })
    };
    // Spots along a chamber's walls, `inset` in, clear of its chests, lights and traps.
    let spots = |c: &dungeons::Chamber, inset: f32, n: u32| -> Vec<(Vec3, Vec3)> {
        let kept = kept_clear(def, cave, &c.id);
        let mut out: Vec<(Vec3, Vec3)> = Vec::new();
        for k in 0..48u32 {
            let a = (k as f32 + 0.3) / 48.0 * TAU + c.at[0];
            if let Some((p, d)) = wall_foot(carving, c, a, inset)
                && clear_of(&kept, p, 1.3)
                && !in_way(p, 0.4)
                && out.iter().all(|(q, _)| q.distance(p) > 1.5)
            {
                out.push((p, d));
            }
            if out.len() as u32 >= n {
                break;
            }
        }
        out
    };
    let sack = |b: &mut Builder, p: Vec3, k: u32| {
        if in_way(p, 0.2) {
            return;
        }
        let s = Vec3::new(
            0.26 + 0.06 * r(k, 1),
            0.3 + 0.08 * r(k, 2),
            0.22 + 0.05 * r(k, 3),
        );
        lay(
            b,
            "smugglers sack",
            p + Vec3::Y * (s.y * 0.85),
            Quat::from_rotation_y(r(k, 4) * TAU) * Quat::from_rotation_z((r(k, 5) - 0.5) * 0.3),
            s,
            Shape::Sphere {
                radius: 1.0,
                segments: 14,
            },
            cloth(0x8a7352),
        );
    };
    let barrel = |b: &mut Builder, p: Vec3, k: u32| {
        if in_way(p, 0.3) {
            return;
        }
        b.furniture(
            &format!("smugglers barrel {k}"),
            arr(p - Vec3::new(0.3, 0.0, 0.3)),
            arr(p + Vec3::new(0.3, 0.86, 0.3)),
            22.0,
            true,
        );
    };
    let crate_ = |b: &mut Builder, p: Vec3, s: f32, k: u32| {
        if in_way(p, s * 0.5) {
            return;
        }
        b.furniture(
            &format!("smugglers crate {k}"),
            arr(p - Vec3::new(s * 0.5, 0.0, s * 0.42)),
            arr(p + Vec3::new(s * 0.5, s * 0.72, s * 0.42)),
            12.0,
            true,
        );
    };
    let coil = |b: &mut Builder, p: Vec3, k: u32| {
        if in_way(p, 0.25) {
            return;
        }
        for i in 0..3 {
            lay(
                b,
                "smugglers rope",
                p + Vec3::Y * (0.035 + 0.06 * i as f32),
                Quat::from_rotation_y(r(k, 9 + i) * TAU),
                Vec3::splat(1.0 - 0.08 * i as f32),
                Shape::Torus {
                    radius: 0.24,
                    tube: 0.032,
                    segments: 18,
                },
                cloth(0x9c8459),
            );
        }
    };
    let side = |d: Vec3| Vec3::new(d.z, 0.0, -d.x);
    if let Some(c) = cave.chamber("landing") {
        let s = spots(c, 0.55, 4);
        for (i, (p, d)) in s.iter().enumerate() {
            let k = 100 + i as u32 * 10;
            match i % 3 {
                0 => {
                    barrel(b, *p, k);
                    barrel(b, *p + side(*d) * 0.66, k + 1);
                    sack(b, *p - *d * 0.6 + side(*d) * 0.3, k + 2);
                }
                1 => {
                    coil(b, *p, k);
                    coil(b, *p + side(*d) * 0.62, k + 3);
                }
                _ => {
                    for (n, o) in [-0.32f32, 0.0, 0.34].into_iter().enumerate() {
                        sack(b, *p + side(*d) * o - *d * (0.1 * n as f32), k + n as u32);
                    }
                }
            }
        }
        // A mooring post where the boat comes in at the mouth, a rope round it.
        if let Some(m) = cave
            .passages
            .iter()
            .find(|p| p.is_mouth() && p.from == "landing")
        {
            let to = m.via.first().copied().or(m.out).map_or(v3(c.at), v3);
            let d = Vec3::new(to.x - c.at[0], 0.0, to.z - c.at[2]).normalize_or_zero();
            // On the chamber's level floor, where the mouth opens.
            let post = v3(c.at) + d * (c.size[0].min(c.size[1]) * 0.6) + side(d) * (m.width * 0.36);
            lay(
                b,
                "smugglers mooring post",
                post + Vec3::Y * 0.55,
                Quat::IDENTITY,
                Vec3::ONE,
                Shape::Cylinder {
                    radius: 0.09,
                    height: 1.1,
                    segments: 9,
                },
                mat(MaterialPreset::WoodPlanks, [0.42, 0.32, 0.25]),
            );
            lay(
                b,
                "smugglers mooring rope",
                post + Vec3::Y * 0.85,
                Quat::IDENTITY,
                Vec3::new(1.0, 1.6, 1.0),
                Shape::Torus {
                    radius: 0.1,
                    tube: 0.022,
                    segments: 12,
                },
                cloth(0x9c8459),
            );
        }
    }
    if let Some(c) = cave.chamber("store") {
        let s = spots(c, 0.6, 5);
        for (i, (p, d)) in s.iter().enumerate() {
            let k = 200 + i as u32 * 10;
            match i % 3 {
                // A stack of crates, the top one askew.
                0 => {
                    crate_(b, *p, 0.8, k);
                    crate_(b, *p + side(*d) * 0.85, 0.7, k + 1);
                    crate_(b, *p + Vec3::Y * 0.58 + side(*d) * 0.2, 0.6, k + 2);
                }
                1 => {
                    barrel(b, *p, k);
                    barrel(b, *p + side(*d) * 0.66, k + 1);
                    barrel(b, *p - *d * 0.62 + side(*d) * 0.33, k + 2);
                }
                _ => {
                    for n in 0..4u32 {
                        let o = Vec3::new(
                            r(k, 30 + i64::from(n)) - 0.5,
                            0.0,
                            r(k, 40 + i64::from(n)) - 0.5,
                        ) * 0.7;
                        sack(b, *p + o, k + n);
                    }
                }
            }
        }
    }
    if let Some(c) = cave.chamber("den") {
        let fire = def
            .lights
            .iter()
            .find(|l| l.kind == "fire" && l.at == "den")
            .and_then(|l| chamber_point(cave, &l.at, l.offset));
        let s = spots(c, 0.5, 3);
        // Bedrolls along the walls.
        for (i, (p, d)) in s.iter().take(2).enumerate() {
            // Along the wall.
            let yaw = d.x.atan2(d.z);
            lay(
                b,
                "smugglers bedroll",
                *p - *d * 0.15 + Vec3::Y * 0.07,
                Quat::from_rotation_y(yaw) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                Vec3::new(0.34, 1.0, 1.0),
                Shape::Capsule {
                    radius: 0.2,
                    height: 1.9,
                    segments: 10,
                },
                cloth(if i == 0 { 0x5b4636 } else { 0x6a3b2c }),
            );
            lay(
                b,
                "smugglers blanket roll",
                *p - *d * 0.15 + Vec3::Y * 0.22 + Quat::from_rotation_y(yaw) * Vec3::X * 0.85,
                Quat::from_rotation_y(yaw) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                Vec3::ONE,
                Shape::Capsule {
                    radius: 0.11,
                    height: 0.6,
                    segments: 8,
                },
                cloth(0x7a6a52),
            );
        }
        if let Some((p, d)) = s.get(2) {
            sack(b, *p, 320);
            coil(b, *p + side(*d) * 0.6, 321);
        }
        // A table and two stools near the fire, a pot on its stones, cups and a jug.
        if let Some(f) = fire {
            // On the side of the fire furthest from the ways through and the middle.
            let mut ways: Vec<Vec3> = vec![v3(c.at)];
            for p in &carving.pieces {
                if let Piece::Tube { a, b, .. } = *p {
                    ways.extend((0..=6).map(|k| a.lerp(b, k as f32 / 6.0)));
                }
            }
            let kept = kept_clear(def, cave, &c.id);
            let room = |q: Vec3| {
                ways.iter()
                    .map(|w| Vec2::new(w.x - q.x, w.z - q.z).length())
                    .fold(f32::MAX, f32::min)
            };
            let best = (0..12)
                .map(|k| {
                    let a = k as f32 / 12.0 * TAU;
                    f + Vec3::new(a.cos(), 0.0, a.sin()) * 1.6
                })
                .filter(|q| carving.void(*q + Vec3::Y * 1.0) < -0.8 && clear_of(&kept, *q, 1.2))
                .max_by(|a, b| room(*a).total_cmp(&room(*b)));
            let to = best.map_or(Vec3::X, |q| (q - f).normalize_or_zero());
            if let Some(t) = best.filter(|q| room(*q) > 1.5) {
                b.furniture(
                    "smugglers table",
                    arr(t - Vec3::new(0.55, 0.0, 0.4)),
                    arr(t + Vec3::new(0.55, 0.74, 0.4)),
                    18.0,
                    true,
                );
                for (n, sx) in [-0.85f32, 0.85].into_iter().enumerate() {
                    b.furniture(
                        &format!("smugglers stool {n}"),
                        arr(t + Vec3::new(sx - 0.17, 0.0, -0.17)),
                        arr(t + Vec3::new(sx + 0.17, 0.45, 0.17)),
                        2.0,
                        false,
                    );
                }
                for o in [(-0.3f32, -0.12f32), (0.22, 0.15)] {
                    lay(
                        b,
                        "smugglers cup",
                        t + Vec3::new(o.0, 0.79, o.1),
                        Quat::IDENTITY,
                        Vec3::ONE,
                        Shape::Cylinder {
                            radius: 0.04,
                            height: 0.1,
                            segments: 10,
                        },
                        mat(MaterialPreset::WoodPlanks, [0.5, 0.38, 0.28]),
                    );
                }
                lay(
                    b,
                    "smugglers jug",
                    t + Vec3::new(0.05, 0.86, -0.05),
                    Quat::IDENTITY,
                    Vec3::new(0.09, 0.12, 0.09),
                    sphere,
                    StandardMaterial::hex(0x8a5a3a).with_roughness(0.6),
                );
            }
            lay(
                b,
                "smugglers pot",
                f + Vec3::new(0.0, 0.2, 0.0) + to * 0.55,
                Quat::IDENTITY,
                Vec3::ONE,
                Shape::Cylinder {
                    radius: 0.16,
                    height: 0.22,
                    segments: 14,
                },
                crate::lamps::iron(),
            );
        }
    }
}

/// Boulders flanking each mouth outside, and the scree fanned out below it (`seat`, once the
/// ground there is known).
fn mouth_stones(
    world: &mut World,
    s: &CaveSite,
    cave: &CaveDef,
    at: DVec3,
    rot: Quat,
    ground: &dyn Fn(f32, f32) -> f32,
) {
    use std::f32::consts::TAU;
    let salt = s.id.len() as u64 * 977 + 5;
    let r = |k: u32, j: i64| hash01(i64::from(k), j, 19, salt);
    for (pi, p) in cave
        .passages
        .iter()
        .enumerate()
        .filter(|(_, p)| p.is_mouth())
    {
        let (Some(c), Some(o)) = (cave.chamber(&p.from), p.out) else {
            continue;
        };
        let o = v3(o);
        let back = p.via.last().copied().map_or(v3(c.at), v3);
        let d = Vec3::new(o.x - back.x, 0.0, o.z - back.z).normalize_or_zero();
        let side = Vec3::new(d.z, 0.0, -d.x);
        let mut put = |name: &str, q: Vec3, size: Vec3, k: u32, solid: bool| {
            let size = ((size * 20.0).round() / 20.0).max(Vec3::splat(0.05));
            let y = ground(q.x, q.z) + size.y * 0.25;
            let e = world
                .spawn((
                    Name::new(name.to_string()),
                    Transform::from_translation(at + (rot * Vec3::new(q.x, y, q.z)).as_dvec3())
                        .with_rotation(rot * Quat::from_rotation_y(r(k, 99) * TAU)),
                    MeshRenderer::new(
                        Shape::Rock {
                            size: size.to_array(),
                            seed: k % 9,
                            detail: if size.max_element() > 0.5 { 4 } else { 3 },
                        },
                        mat(MaterialPreset::Rock, [0.6, 0.58, 0.54]),
                    ),
                    CavePart(s.id),
                ))
                .id();
            if solid {
                world.entity_mut(e).insert((
                    RigidBody::fixed(),
                    Collider::cuboid(size * Vec3::new(0.4, 0.42, 0.4)),
                ));
            }
        };
        let j = pi as i64 * 50;
        for sgn in [-1.0f32, 1.0] {
            for k in 0..3u32 {
                let kk = k + if sgn > 0.0 { 10 } else { 0 } + pi as u32 * 31;
                let w = 0.8 + 1.1 * r(kk, j) * (1.0 - 0.25 * k as f32);
                let q = o - d * (0.3 + 1.3 * k as f32 - 0.6 * r(kk, j + 1))
                    + side * sgn * (p.width * 0.5 + w * 0.45 + 0.3 * r(kk, j + 2));
                put(
                    "cave mouth boulder",
                    q,
                    Vec3::new(w, w * (0.5 + 0.25 * r(kk, j + 3)), w * 0.8),
                    kk,
                    true,
                );
            }
        }
        for k in 0..16u32 {
            let kk = 100 + k + pi as u32 * 31;
            let q =
                o + d * (0.4 + 4.5 * r(kk, j + 5)) + side * (r(kk, j + 6) - 0.5) * (p.width + 2.0);
            let w = 0.08 + 0.3 * r(kk, j + 7).powi(2);
            put("cave scree", q, Vec3::new(w, w * 0.55, w * 0.8), kk, false);
        }
    }
}

/// Boulders broken out of the knoll's beds, lying on its ledges, with smaller ones beside them
/// (`seat`): they break up its outline. None near a mouth or a crack.
fn knoll_stones(
    world: &mut World,
    s: &CaveSite,
    carving: &Carving,
    at: DVec3,
    rot: Quat,
    ground: &dyn Fn(f32, f32) -> f32,
) {
    use std::f32::consts::TAU;
    let salt = s.id.len() as u64 * 389 + 11;
    let r = |k: u32, j: i64| hash01(i64::from(k), j, 23, salt);
    let half = [s.half[0] as f32, s.half[1] as f32];
    let mut placed = 0;
    for k in 0..120u32 {
        if placed >= 26 {
            break;
        }
        let x = (r(k, 0) * 2.0 - 1.0) * half[0];
        let z = (r(k, 1) * 2.0 - 1.0) * half[1];
        let top = carving.top(x, z);
        if top < ground(x, z) + 0.6 || carving.void(Vec3::new(x, top, z)) < 1.4 {
            continue;
        }
        placed += 1;
        let w = 0.5 + 1.7 * r(k, 2).powi(2);
        for (i, (dx, dz, f)) in [(0.0, 0.0, 1.0), (0.7, 0.3, 0.45), (-0.4, 0.8, 0.3)]
            .into_iter()
            .enumerate()
        {
            if i > 0 && r(k, 10 + i as i64) < 0.4 {
                continue;
            }
            let a = r(k, 3) * TAU;
            let (sin, cos) = a.sin_cos();
            let q = Vec3::new(
                x + (dx * cos - dz * sin) * w,
                0.0,
                z + (dx * sin + dz * cos) * w,
            );
            let top = carving.top(q.x, q.z);
            if carving.void(Vec3::new(q.x, top, q.z)) < 1.0 {
                continue;
            }
            let size = Vec3::new(w * f, w * f * (0.42 + 0.3 * r(k, 4)), w * f * 0.8);
            let size = ((size * 20.0).round() / 20.0).max(Vec3::splat(0.05));
            let e = world
                .spawn((
                    Name::new("cave knoll boulder"),
                    Transform::from_translation(
                        at + (rot * Vec3::new(q.x, top + size.y * 0.08, q.z)).as_dvec3(),
                    )
                    .with_rotation(rot * Quat::from_rotation_y(a * 2.3 + i as f32)),
                    MeshRenderer::new(
                        Shape::Rock {
                            size: size.to_array(),
                            seed: (k + i as u32) % 9,
                            detail: if size.max_element() > 0.5 { 4 } else { 3 },
                        },
                        mat(MaterialPreset::Rock, [0.6, 0.58, 0.54]),
                    ),
                    CavePart(s.id),
                ))
                .id();
            if size.y > 0.45 {
                world.entity_mut(e).insert((
                    RigidBody::fixed(),
                    Collider::cuboid(size * Vec3::new(0.4, 0.42, 0.4)),
                ));
            }
        }
    }
}

// --- Gates, levers, hidden ways and things lying about ------------------------------------

/// A gate across a cave's passage (saved open or shut): its bars ride up into the roof.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CaveGate {
    pub cave: String,
    /// Its place in the dungeon record's `gates`.
    pub index: usize,
    pub open: bool,
    /// How far up it has slid, 0..1 (it follows `open`).
    pub lift: f32,
}

/// How far a gate's bars rise when it is open, m, and how far up they have been moved (its
/// lift as its `Transform` shows it; saved with the `Transform`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GateRise {
    pub rise: f32,
    pub shown: f32,
}

/// A gate's lever (it swings as the gate goes up and down).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct GateLever {
    pub cave: &'static str,
    pub index: usize,
}

/// Loose stones walling up a hidden passage at its near end (saved: found, shifted).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LooseStones {
    pub cave: String,
    /// Its place in the cave record's `passages`.
    pub passage: usize,
    pub hide: i32,
    pub found: bool,
    pub shifted: bool,
}

/// A wall of loose stones' half height, m.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct StoneWall {
    pub half_h: f32,
}

/// One stone of a wall of loose stones (tumbled down when the wall is shifted).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LooseStone;

/// How far a crouching player can feel the draught through loose stones, m.
const DRAUGHT_M: f64 = 4.0;
/// How fast a gate slides, of its rise a second.
const GATE_SPEED: f32 = 0.4;
/// How long a hauled lever takes to spring back up once let go, s.
const LEVER_BACK_S: f32 = 1.4;

/// A lever's tilt about its pin, `deg` up from straight out of its post.
fn lever_tilt(deg: f32) -> Quat {
    Quat::from_rotation_x(-deg.to_radians())
}

/// A lever's angle `t` s into a haul: with the hands' clip down, then sprung back up.
fn lever_pose(t: f32) -> f32 {
    if t <= PULL_LEVER_SECS {
        lever_angle(t)
    } else {
        let u = smoothstep(0.0, 1.0, (t - PULL_LEVER_SECS) / LEVER_BACK_S);
        LEVER_DOWN + (LEVER_UP - LEVER_DOWN) * u
    }
}

/// The floor points of the passage between chambers `a` and `b` (either way round in the
/// record), from `a`, with the passage.
fn passage_points<'c>(
    cave: &'c CaveDef,
    a: &str,
    b: &str,
) -> Option<(Vec<Vec3>, &'c dungeons::Passage)> {
    let p = cave
        .passages
        .iter()
        .find(|p| (p.from == a && p.to == b) || (p.from == b && p.to == a))?;
    let mut pts = vec![v3(cave.chamber(&p.from)?.at)];
    pts.extend(p.via.iter().map(|v| v3(*v)));
    pts.push(v3(cave.chamber(&p.to)?.at));
    if p.from != a {
        pts.reverse();
    }
    Some((pts, p))
}

/// The point `t` (0..1) of the way along `pts`, and the way the passage runs there.
fn along(pts: &[Vec3], t: f32) -> (Vec3, Vec3) {
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total * t.clamp(0.0, 1.0);
    let n = pts.len().saturating_sub(1);
    for (i, w) in pts.windows(2).enumerate() {
        let len = w[0].distance(w[1]);
        if left <= len || i + 1 == n {
            let d = (w[1] - w[0]).normalize_or_zero();
            return (w[0] + d * left.min(len), d);
        }
        left -= len;
    }
    (pts.first().copied().unwrap_or_default(), Vec3::Z)
}

/// Where a passage leaves chamber `c` (walking from its middle along `pts`), `past` m on.
fn leaving(c: &dungeons::Chamber, pts: &[Vec3], past: f32) -> (Vec3, Vec3) {
    let at = v3(c.at);
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut t = 0.0;
    while t < 1.0 {
        let (q, _) = along(pts, t);
        let k = Vec2::new((q.x - at.x) / c.size[0], (q.z - at.z) / c.size[1]).length();
        if k > 1.0 {
            break;
        }
        t += 0.1 / total.max(0.1);
    }
    along(pts, (t + past / total.max(0.1)).min(1.0))
}

/// Each gate of the record across its passage, shut, and its lever; the loose stones that wall
/// up each hidden passage; the things lying about.
fn gates_and_ways(b: &mut Builder, s: &CaveSite, def: &DungeonDef, cave: &CaveDef) {
    let iron = crate::lamps::iron;
    for (i, g) in def.gates.iter().enumerate() {
        let Some((pts, p)) = passage_points(cave, &g.from, &g.to) else {
            continue;
        };
        let (q, d) = along(&pts, g.along);
        let (w, h) = (p.width, p.height);
        let yaw = d.x.atan2(d.z);
        let key = format!("{} gate {i}", s.id);
        let gate =
            b.c.spawn((
                Name::new(format!("{} {}", def.name, g.name)),
                Transform::from_translation(wp(b, q + Vec3::Y * (h * 0.5)))
                    .with_rotation(b.turn() * Quat::from_rotation_y(yaw)),
                CaveGate {
                    cave: s.id.into(),
                    index: i,
                    ..Default::default()
                },
                GateRise {
                    rise: h * 0.92,
                    shown: 0.0,
                },
                RigidBody::fixed(),
                Collider::cuboid(Vec3::new(w * 0.5, h * 0.5, 0.06)),
                Interactable::new(format!("Open {}", g.name)).reach(2.2),
                stage_id(&key),
                Saved,
            ))
            .id();
        // Upright bars from the floor into the roof (the tube's cross-section is an ellipse
        // `w` wide and `h` high), two cross bars.
        let (a, c) = (w * 0.5, h * 0.5);
        let n = ((w - 0.16) / 0.13).floor().max(2.0) as i32;
        for k in 0..=n {
            let x = -a + 0.08 + (w - 0.16) * k as f32 / n as f32;
            let top = c * (1.0 - (x / a).powi(2)).max(0.0).sqrt() + 0.55;
            let bottom = -c - 0.04;
            let e = prop(
                b.c,
                "gate bar",
                Transform::from_xyz(f64::from(x), f64::from((top + bottom) * 0.5), 0.0),
                Shape::Cylinder {
                    radius: 0.022,
                    height: top - bottom,
                    segments: 8,
                },
                iron(),
            );
            b.c.entity(e).insert(ChildOf(gate));
        }
        for y in [-c + 0.35, -c + h * 0.62] {
            let half = a * (1.0 - (y / c).powi(2)).max(0.0).sqrt() + 0.06;
            let e = prop(
                b.c,
                "gate cross bar",
                Transform::from_xyz(0.0, f64::from(y), 0.0)
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                Shape::Cylinder {
                    radius: 0.03,
                    height: half * 2.0,
                    segments: 8,
                },
                iron(),
            );
            b.c.entity(e).insert(ChildOf(gate));
        }
        // The lever: on the face of an iron-banded post, facing the chamber's open floor, its
        // pin where the hands' clip has it (a person hauls it from LEVER_PIVOT.z in front).
        if let Some(l) = &g.lever
            && let Some(at) = chamber_point(cave, &l.at, l.offset)
        {
            let out = cave
                .chamber(&l.at)
                .map(|c| v3(c.at) - at)
                .map(|v| Vec3::new(v.x, 0.0, v.z))
                .filter(|v| v.length() > 0.3)
                .map_or(
                    Vec3::new(d.x, 0.0, d.z).normalize_or(Vec3::Z),
                    Vec3::normalize,
                );
            let face = Quat::from_rotation_y(out.x.atan2(out.z));
            let (post_h, post_d) = (LEVER_PIVOT.y + 0.32, 0.2);
            let post_at = at - out * (0.06 + post_d * 0.5);
            let post =
                b.c.spawn((
                    Name::new("gate lever post"),
                    Transform::from_translation(wp(b, post_at + Vec3::Y * (post_h * 0.5)))
                        .with_rotation(b.turn() * face),
                    MeshRenderer::new(
                        Shape::RoundedCuboid {
                            size: [0.24, post_h, post_d],
                            radius: 0.025,
                            segments: 0,
                        },
                        mat(MaterialPreset::WoodPlanks, [0.34, 0.26, 0.19]),
                    ),
                    RigidBody::fixed(),
                    Collider::cuboid(Vec3::new(0.12, post_h * 0.5, post_d * 0.5)),
                ))
                .id();
            // Two iron bands round it and an iron plate behind the pin.
            for (k, y) in [0.22 - post_h * 0.5, post_h * 0.5 - 0.12]
                .into_iter()
                .enumerate()
            {
                let band = prop(
                    b.c,
                    if k == 0 {
                        "lever post band"
                    } else {
                        "lever post cap band"
                    },
                    Transform::from_xyz(0.0, f64::from(y), 0.0),
                    Shape::Cuboid {
                        size: [0.25, 0.05, post_d + 0.01],
                    },
                    iron(),
                );
                b.c.entity(band).insert(ChildOf(post));
            }
            let plate = prop(
                b.c,
                "lever plate",
                Transform::from_xyz(
                    0.0,
                    f64::from(LEVER_PIVOT.y - post_h * 0.5),
                    f64::from(post_d * 0.5 + 0.01),
                ),
                Shape::RoundedCuboid {
                    size: [0.17, 0.34, 0.02],
                    radius: 0.008,
                    segments: 0,
                },
                iron(),
            );
            b.c.entity(plate).insert(ChildOf(post));
            let pivot =
                b.c.spawn((
                    Name::new(format!("{} lever", g.name)),
                    Transform::from_translation(wp(b, at + Vec3::Y * LEVER_PIVOT.y))
                        .with_rotation(b.turn() * face * lever_tilt(LEVER_UP)),
                    GateLever {
                        cave: s.id,
                        index: i,
                    },
                    Interactable::new("Pull the lever").reach(1.8),
                ))
                .id();
            // The pin, the arm out along the pivot's +Z, the cross handle at its end.
            let pin = prop(
                b.c,
                "gate lever pin",
                Transform::from_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                Shape::Cylinder {
                    radius: 0.035,
                    height: 0.09,
                    segments: 10,
                },
                iron(),
            );
            let arm = prop(
                b.c,
                "gate lever handle",
                Transform::from_xyz(0.0, 0.0, f64::from(LEVER_LENGTH * 0.5))
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                Shape::Cylinder {
                    radius: 0.022,
                    height: LEVER_LENGTH,
                    segments: 8,
                },
                iron(),
            );
            let grip = prop(
                b.c,
                "gate lever grip",
                Transform::from_xyz(0.0, 0.0, f64::from(LEVER_LENGTH))
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                Shape::Capsule {
                    radius: 0.03,
                    height: LEVER_HANDLE,
                    segments: 8,
                },
                mat(MaterialPreset::WoodPlanks, [0.42, 0.32, 0.25]),
            );
            for e in [pin, arm, grip] {
                b.c.entity(e).insert(ChildOf(pivot));
            }
        }
    }
    // Loose stones a little way into each hidden passage, filling it.
    for (pi, p) in cave.passages.iter().enumerate().filter(|(_, p)| p.hidden) {
        let (Some(c), Some((pts, _))) =
            (cave.chamber(&p.from), passage_points(cave, &p.from, &p.to))
        else {
            continue;
        };
        let (q, d) = leaving(c, &pts, 0.9);
        let (w, h) = (p.width, p.height);
        let key = format!("{} loose stones {pi}", s.id);
        let wall =
            b.c.spawn((
                Name::new("loose stones"),
                Transform::from_translation(wp(b, q + Vec3::Y * (h * 0.5)))
                    .with_rotation(b.turn() * Quat::from_rotation_y(d.x.atan2(d.z))),
                LooseStones {
                    cave: s.id.into(),
                    passage: pi,
                    hide: p.hide,
                    ..Default::default()
                },
                StoneWall { half_h: h * 0.5 },
                RigidBody::fixed(),
                Collider::cuboid(Vec3::new(w * 0.5, h * 0.5, 0.3)),
                Interactable {
                    enabled: false,
                    ..Interactable::new("Shift the loose stones").reach(2.0)
                },
                stage_id(&key),
                Saved,
            ))
            .id();
        // Rows of stones, biggest at the bottom, packed past the passage's walls.
        let rows = [(3, 0.55, -0.5), (3, 0.46, -0.05), (2, 0.4, 0.38)];
        for (ri, (count, size, y)) in rows.into_iter().enumerate() {
            for k in 0..count {
                let x = (k as f32 - (count - 1) as f32 * 0.5) * w / count as f32 * 0.95;
                let jig = hash01(k as i64, ri as i64, pi as i64, 41);
                let sz = Vec3::new(size * (1.0 + 0.25 * jig), size * 0.8, size * 0.9);
                let e = prop(
                    b.c,
                    "loose stone",
                    Transform::from_xyz(
                        f64::from(x),
                        f64::from(y * h),
                        f64::from(0.1 * (jig - 0.5)),
                    )
                    .with_rotation(
                        Quat::from_rotation_y(jig * 3.0) * Quat::from_rotation_z(jig - 0.5),
                    ),
                    Shape::Rock {
                        size: sz.to_array(),
                        seed: (k + ri as u32 * 3) % 9,
                        detail: 3,
                    },
                    loose_rock(),
                );
                b.c.entity(e).insert((ChildOf(wall), LooseStone));
            }
        }
    }
    for (i, it) in def.items.iter().enumerate() {
        if let Some(at) = chamber_point(cave, &it.at, it.offset) {
            // Up off the floor: on a crate of its own.
            let up = it.offset[1];
            if up > 0.2 {
                let s = up / 0.72;
                let foot = at - Vec3::Y * up;
                b.furniture(
                    &format!("smugglers crate under {}", it.item),
                    arr(foot - Vec3::new(s * 0.5, 0.0, s * 0.42)),
                    arr(foot + Vec3::new(s * 0.5, up - 0.005, s * 0.42)),
                    12.0,
                    true,
                );
            }
            b.item(
                &format!("{} {} {i}", s.id, it.item),
                &it.item,
                it.count.max(1),
                arr(at),
                30.0 * i as f32,
            );
        }
    }
}

/// Each seam of ore the record names: on its chamber's wall where a look from the middle along
/// its bearing meets the rock, facing into the chamber.
fn seams(b: &mut Builder, s: &CaveSite, def: &DungeonDef, cave: &CaveDef, carving: &Carving) {
    for (i, v) in def.veins.iter().enumerate() {
        let Some(c) = cave.chamber(&v.at) else {
            continue;
        };
        let a = v.bearing.to_radians();
        let dir = Vec3::new(a.cos(), 0.0, a.sin());
        let from = v3(c.at) + Vec3::Y * v.height;
        let Some(t) = reach(carving, from, dir, c.size[0].max(c.size[1]) * 2.0 + 1.0) else {
            continue;
        };
        let hit = from + dir * t;
        // Into the hollow: down the field's slope; kept upright-ish.
        let e = 0.06;
        let grad = Vec3::new(
            carving.void(hit + Vec3::X * e) - carving.void(hit - Vec3::X * e),
            carving.void(hit + Vec3::Y * e) - carving.void(hit - Vec3::Y * e),
            carving.void(hit + Vec3::Z * e) - carving.void(hit - Vec3::Z * e),
        );
        let n = (-grad).normalize_or(-dir);
        let flat = Vec3::new(n.x, 0.0, n.z).normalize_or(-dir);
        let tilt = -n.y.clamp(-0.45, 0.45).asin();
        let name = if v.name.is_empty() {
            format!("a seam of {}", v.ore.replace('_', " "))
        } else {
            v.name.clone()
        };
        let key = format!("{} seam {i}", s.id);
        let rot =
            b.turn() * Quat::from_rotation_y(flat.x.atan2(flat.z)) * Quat::from_rotation_x(tilt);
        let at = wp(b, hit - n * 0.04);
        crate::veins::spawn(
            b.c,
            &key,
            &name,
            &v.ore,
            (v.min, v.max, v.regrow_days),
            Transform::from_translation(at).with_rotation(rot),
            s.id,
        );
    }
}

fn tell(world: &mut World, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Info,
            icon,
            title,
            text,
            3.0,
        );
    }
}

fn story(world: &mut World, kind: &str, who: Entity, target: Entity, place: &str) {
    world.write_message(engine::world::StoryEvent {
        kind: kind.into(),
        actor: Some(who),
        target: Some(target),
        place: place.into(),
        amount: 1.0,
        ..Default::default()
    });
}

/// A lever being hauled: seconds into the haul, by whom (its gate goes when it comes down,
/// [`LEVER_DOWN_AT`] in; it springs back up after).
#[derive(Component, Debug, Clone, Copy)]
pub struct Hauled {
    pub t: f32,
    pub who: Entity,
}

/// A lever come down: its gate goes up (or down).
fn work_lever(world: &mut World, who: Entity, lever: Entity) {
    let Some(l) = world.get::<GateLever>(lever).cloned() else {
        return;
    };
    let gate = {
        let mut q = world.query::<(Entity, &CaveGate)>();
        q.iter(world)
            .find(|(_, g)| g.cave == l.cave && g.index == l.index)
            .map(|(e, _)| e)
    };
    if let Some(g) = gate
        && let Some(mut st) = world.get_mut::<CaveGate>(g)
    {
        st.open = !st.open;
        let open = st.open;
        story(
            world,
            if open { "gate_opened" } else { "gate_shut" },
            who,
            g,
            l.cave,
        );
    }
}

/// Gates opened by their levers (when the hauled lever comes down) or keys and sliding to where
/// they should be; loose stones felt by a crouching player and shifted.
fn gates_and_stones(
    world: &mut World,
    records: &RpgRecords,
    h: Entity,
    feet: DVec3,
    used: &[(Entity, Entity)],
    dt: f32,
) {
    // Levers hauled swing with the hands, work their gates as they come down and spring
    // back up.
    let hauled: Vec<(Entity, Hauled)> = {
        let mut q = world.query::<(Entity, &Hauled)>();
        q.iter(world).map(|(e, h)| (e, *h)).collect()
    };
    for (l, mut hl) in hauled {
        let before = hl.t;
        hl.t += dt;
        if before < LEVER_DOWN_AT && hl.t >= LEVER_DOWN_AT {
            work_lever(world, hl.who, l);
        }
        if let Some(mut t) = world.get_mut::<Transform>(l) {
            let (y, _, _) = t.rotation.to_euler(EulerRot::YXZ);
            t.rotation = Quat::from_rotation_y(y) * lever_tilt(lever_pose(hl.t));
        }
        if hl.t >= PULL_LEVER_SECS + LEVER_BACK_S {
            world.entity_mut(l).remove::<Hauled>();
            if let Some(mut i) = world.get_mut::<Interactable>(l) {
                i.enabled = true;
            }
        } else {
            world.entity_mut(l).insert(hl);
        }
    }
    for &(who, target) in used.iter().filter(|(a, _)| *a == h) {
        if world.get::<GateLever>(target).is_some() {
            // The hands go to it; the gate goes when it comes down.
            if world.get::<Hauled>(target).is_none() {
                crate::delve::pull_lever(world, target);
                world.entity_mut(target).insert(Hauled { t: 0.0, who });
                if let Some(mut i) = world.get_mut::<Interactable>(target) {
                    i.enabled = false;
                }
            }
        } else if let Some(st) = world.get::<CaveGate>(target).cloned() {
            let key = records
                .dungeons
                .get(&st.cave)
                .and_then(|d| d.gates.get(st.index))
                .map(|g| (g.key.clone(), g.name.clone()))
                .unwrap_or_default();
            if st.open {
                continue;
            }
            let has = !key.0.is_empty()
                && world
                    .get::<engine_rpg::Belongings>(who)
                    .is_some_and(|b| b.count(&key.0) > 0);
            if has {
                if let Some(mut g) = world.get_mut::<CaveGate>(target) {
                    g.open = true;
                }
                story(world, "gate_unlocked", who, target, &st.cave);
            } else {
                tell(
                    world,
                    "lock",
                    "Locked",
                    &format!(
                        "{} won't move: it wants its key or its lever",
                        capital(&key.1)
                    ),
                );
            }
        } else if let Some(ls) = world.get::<LooseStones>(target).cloned()
            && ls.found
            && !ls.shifted
        {
            shift_stones(world, target);
            story(world, "hidden_way", who, target, &ls.cave);
        }
    }
    // Felt by a crouching player close enough, with the Perception for it.
    let crouched = world.get::<MoveIntent>(h).is_some_and(|m| m.crouch);
    let perception = world
        .get::<engine_rpg::stats::Attributes>(h)
        .map_or(4, |a| a.perception);
    let walls: Vec<(Entity, LooseStones, DVec3)> = {
        let mut q = world.query::<(Entity, &LooseStones, &Transform)>();
        q.iter(world)
            .map(|(e, l, t)| (e, l.clone(), t.translation))
            .collect()
    };
    for (e, ls, at) in walls {
        if crouched
            && !ls.found
            && at.distance(feet) <= DRAUGHT_M
            && dungeons::spots(perception, ls.hide)
        {
            if let Some(mut l) = world.get_mut::<LooseStones>(e) {
                l.found = true;
            }
            tell(
                world,
                "eye",
                "A draught",
                "Cold air through the loose stones: there is a way behind them",
            );
            story(world, "hidden_found", h, e, &ls.cave);
        }
        let ls = world.get::<LooseStones>(e).cloned().unwrap_or(ls);
        if ls.shifted && world.get::<Collider>(e).is_some() {
            shift_stones(world, e);
        }
        if let Some(mut i) = world.get_mut::<Interactable>(e) {
            let want = ls.found && !ls.shifted;
            if i.enabled != want {
                i.enabled = want;
            }
        }
    }
    // Gates slide; levers swing with them.
    let gates: Vec<(Entity, CaveGate, GateRise)> = {
        let mut q = world.query::<(Entity, &CaveGate, &GateRise)>();
        q.iter(world).map(|(e, g, r)| (e, g.clone(), *r)).collect()
    };
    for (e, g, r) in gates {
        let target = if g.open { 1.0 } else { 0.0 };
        let lift = if (g.lift - target).abs() < 1e-4 {
            target
        } else {
            g.lift + (target - g.lift).clamp(-GATE_SPEED * dt, GATE_SPEED * dt)
        };
        if lift != g.lift
            && let Some(mut c) = world.get_mut::<CaveGate>(e)
        {
            c.lift = lift;
        }
        if (lift - r.shown).abs() > 1e-5 {
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation.y += f64::from((lift - r.shown) * r.rise);
            }
            if let Some(mut gr) = world.get_mut::<GateRise>(e) {
                gr.shown = lift;
            }
        }
        // Passable once the bars are over a head.
        let solid = lift < 0.75;
        let has = world.get::<Collider>(e).is_some();
        if solid != has {
            if solid {
                let (w, h) = records
                    .dungeons
                    .get(&g.cave)
                    .and_then(|d| {
                        let gd = d.gates.get(g.index)?;
                        let (_, p) = passage_points(d.cave.as_ref()?, &gd.from, &gd.to)?;
                        Some((p.width, p.height))
                    })
                    .unwrap_or((2.0, 2.4));
                world
                    .entity_mut(e)
                    .insert(Collider::cuboid(Vec3::new(w * 0.5, h * 0.5, 0.06)));
            } else {
                world.entity_mut(e).remove::<Collider>();
            }
        }
    }
}

/// The loose stones pulled down: the wall goes (stones tumbled to the floor beside it).
fn shift_stones(world: &mut World, wall: Entity) {
    if let Some(mut l) = world.get_mut::<LooseStones>(wall) {
        l.shifted = true;
    }
    world.entity_mut(wall).remove::<Collider>();
    let stones: Vec<Entity> = {
        let mut q = world.query_filtered::<(Entity, &ChildOf), With<LooseStone>>();
        q.iter(world)
            .filter(|(_, c)| c.parent() == wall)
            .map(|(e, _)| e)
            .collect()
    };
    let half = world.get::<StoneWall>(wall).map_or(0.8, |w| w.half_h);
    for (k, s) in stones.into_iter().enumerate() {
        // Tumbled down to the floor on the near side.
        if let Some(mut st) = world.get_mut::<Transform>(s) {
            let x = st.translation.x * 1.4;
            st.translation = DVec3::new(
                x,
                f64::from(-half + 0.14 + 0.1 * (k % 2) as f32),
                -0.7 - 0.25 * (k % 3) as f64,
            );
            st.rotation = Quat::from_rotation_z(0.6 * k as f32 + 0.4) * st.rotation;
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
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
    let mut floors = Vec::new();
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
            let (mut points, mut tris) = (rock.points, rock.tris);
            land_to_npcs(&mut points, &mut tris);
            world.spawn((
                Name::new(format!("{} rock collider", s.id)),
                Transform::from_translation(at).with_rotation(rot),
                CavePart(s.id),
                RigidBody::fixed(),
                Collider {
                    shape: ColliderShape::TriMesh {
                        vertices: points.into(),
                        indices: tris.into(),
                    },
                    ..Default::default()
                },
            ));
        }
        mouth_stones(world, &s, &cave, at, rot, &ground);
        knoll_stones(world, &s, &carving, at, rot, &ground);
        seated.0.insert(s.id, base + f64::from(lift));
        floors.push(Floor::new(s.id, at, rot, carving));
    }
    world.insert_resource(seated);
    if !floors.is_empty() {
        let mut all: Vec<Floor> = world
            .get_resource::<CaveFloors>()
            .map(|f| f.0.iter().cloned().collect())
            .unwrap_or_default();
        all.extend(floors);
        world.insert_resource(CaveFloors(std::sync::Arc::new(all)));
    }
}

// --- The caves' floors to the rest of the world --------------------------------------------

/// A seated cave's hollow: the floor under a body inside it, the rock round it.
#[derive(Clone)]
pub struct Floor {
    pub id: &'static str,
    /// Its rock's frame: where it sits and how it is turned.
    pub at: DVec3,
    pub rot: Quat,
    pub carving: std::sync::Arc<Carving>,
    /// How far from `at` (x, z) the hollow reaches, m.
    reach: f64,
}

impl Floor {
    pub fn new(id: &'static str, at: DVec3, rot: Quat, carving: Carving) -> Self {
        let reach = carving.reach();
        Self {
            id,
            at,
            rot,
            carving: std::sync::Arc::new(carving),
            reach,
        }
    }

    /// `p` in the cave's frame, when the hollow could reach it.
    fn local(&self, p: DVec3) -> Option<Vec3> {
        let (dx, dz) = (p.x - self.at.x, p.z - self.at.z);
        (dx * dx + dz * dz <= self.reach * self.reach)
            .then(|| self.rot.inverse() * (p - self.at).as_vec3())
    }

    /// The hollow's floor under `p` (world height) when `p` is in the hollow: the first rock
    /// at or below it, as a [`engine::world::GroundQuery`] answers for a cave.
    pub fn under(&self, p: DVec3) -> Option<f64> {
        let l = self.local(p)?;
        let void = |y: f32| self.carving.void(Vec3::new(l.x, y, l.z));
        if void(l.y) > 0.0 {
            return None;
        }
        let mut y = l.y;
        for _ in 0..40 {
            let below = y - 0.12;
            if void(below) >= 0.0 {
                let (mut hi, mut lo) = (y, below);
                for _ in 0..6 {
                    let m = 0.5 * (hi + lo);
                    if void(m) >= 0.0 {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                return Some(self.at.y + f64::from(0.5 * (hi + lo)));
            }
            y = below;
        }
        None
    }

    /// Whether `p` is in the rock round the hollow (in a wall, under a floor, under the
    /// knoll), not in its air nor out past it on the land.
    pub fn in_rock(&self, p: DVec3) -> bool {
        self.local(p).is_some_and(|l| {
            let d = self.carving.void(l);
            d > 0.0 && d < 2.0 && l.y < self.carving.top(l.x, l.z) - 0.1
        })
    }
}

/// The seated caves' hollows (set by [`seat`]).
#[derive(Resource, Clone, Default)]
pub struct CaveFloors(pub std::sync::Arc<Vec<Floor>>);

/// The rock in the default surface table (footsteps on stone).
const ROCK_SURFACE: engine::world::SurfaceId = engine::world::SurfaceId(1);

/// How deep under a mesh [`land_to_npcs`] puts its speck, m.
const NPC_LAND_DEPTH: f32 = 54.0;

/// Makes a static mesh land to NPC AI rather than a block. NPC AI makes one solid box of a
/// small static mesh (under 25 m half its size; `engine_npc`'s world model) and pushes anyone
/// inside it out at once, so a hollow mesh (a cave's rock, a barrow's mound over its rooms)
/// throws out everyone in it. A speck of a triangle deep under the mesh makes it tall enough to
/// be left to [`engine::world::Ground`], which knows the hollows' floors ([`CaveFloors`]) and
/// the mounds' turf ([`GroundHills`]); nobody ever reaches the speck.
pub fn land_to_npcs(points: &mut Vec<Vec3>, tris: &mut Vec<[u32; 3]>) {
    if points.is_empty() {
        return;
    }
    let mid = points.iter().fold(Vec3::ZERO, |a, p| a + *p) / points.len() as f32;
    let low = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let y = low - NPC_LAND_DEPTH;
    let n = points.len() as u32;
    points.extend([
        Vec3::new(mid.x, y, mid.z),
        Vec3::new(mid.x + 0.1, y, mid.z),
        Vec3::new(mid.x, y, mid.z + 0.1),
    ]);
    // Facing up, as every other triangle.
    tris.push([n, n + 2, n + 1]);
}

/// A rise of turf on the land (a barrow's mound) in the world's ground, so NPC AI's bodies walk
/// over it as the player does rather than through it: its height over a point in its frame.
#[derive(Clone)]
pub struct Hill {
    pub id: &'static str,
    /// Its frame (not turned): where its foot is, at the land's height there.
    pub at: DVec3,
    /// How far from `at` (x, z) it reaches, m.
    pub reach: f64,
    /// Its height in the frame at (x, z): none off it, nor over rooms hollowed under it (a body
    /// in them stands on their stone, which NPC AI sees).
    pub height: fn(f32, f32) -> Option<f32>,
}

impl Hill {
    fn local(&self, p: DVec3) -> Option<(f32, f32)> {
        let (dx, dz) = (p.x - self.at.x, p.z - self.at.z);
        (dx * dx + dz * dz <= self.reach * self.reach).then_some((dx as f32, dz as f32))
    }

    /// Its turf under `p` (world height) when that is at or below `p`.
    pub fn under(&self, p: DVec3) -> Option<f64> {
        let (x, z) = self.local(p)?;
        let y = self.at.y + f64::from((self.height)(x, z)?);
        (y <= p.y + 0.01).then_some(y)
    }

    /// Its turf's normal at `p` (up where it has no slope to measure).
    fn normal(&self, p: DVec3) -> Vec3 {
        let Some((x, z)) = self.local(p) else {
            return Vec3::Y;
        };
        let d = 0.25;
        let h = |x: f32, z: f32| (self.height)(x, z);
        match (h(x - d, z), h(x + d, z), h(x, z - d), h(x, z + d)) {
            (Some(w), Some(e), Some(s), Some(n)) => {
                Vec3::new((w - e) / (2.0 * d), 1.0, (s - n) / (2.0 * d))
                    .try_normalize()
                    .unwrap_or(Vec3::Y)
            }
            _ => Vec3::Y,
        }
    }
}

/// The mounds on the land the world's ground knows (set by the barrow when it is seated).
#[derive(Resource, Clone, Default)]
pub struct GroundHills(pub std::sync::Arc<Vec<Hill>>);

/// The ground the rest of the world asks about, with the caves' floors in it: a point in a
/// cave's hollow stands on its rock floor (NPC AI's bodies and footsteps follow
/// [`engine::world::Ground`], and leave big meshes like the caves' rock to it), anywhere else
/// on the land as before.
/// The mounds' turf ([`GroundHills`]) is in it too: a body walks over a barrow, not through it.
struct CaveGround {
    inner: std::sync::Arc<dyn engine::world::GroundQuery>,
    floors: std::sync::Arc<Vec<Floor>>,
    hills: std::sync::Arc<Vec<Hill>>,
}

impl CaveGround {
    /// The highest mound's turf at or below `p` (with the mound).
    fn hill(&self, p: DVec3) -> Option<(f64, &Hill)> {
        self.hills
            .iter()
            .filter_map(|h| h.under(p).map(|y| (y, h)))
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }
}

impl engine::world::GroundQuery for CaveGround {
    fn sample(&self, p: DVec3) -> Option<engine::world::GroundSample> {
        if let Some(height) = self.floors.iter().find_map(|f| f.under(p)) {
            return Some(engine::world::GroundSample {
                height,
                normal: Vec3::Y,
                surface: ROCK_SURFACE,
            });
        }
        let land = self.inner.sample(p);
        match (self.hill(p), land) {
            (Some((y, h)), land) if land.is_none_or(|l| y > l.height) => {
                Some(engine::world::GroundSample {
                    height: y,
                    normal: h.normal(p),
                    surface: land.map_or(engine::world::SurfaceId::DEFAULT, |l| l.surface),
                })
            }
            (_, land) => land,
        }
    }

    fn height(&self, p: DVec3) -> Option<f64> {
        if let Some(y) = self.floors.iter().find_map(|f| f.under(p)) {
            return Some(y);
        }
        let land = self.inner.height(p);
        match (self.hill(p), land) {
            (Some((y, _)), land) if land.is_none_or(|l| y > l) => Some(y),
            (_, land) => land,
        }
    }
}

/// The ground this module put in: (the ground it wrapped, the caves and mounds it knew).
#[derive(Resource, Clone)]
struct CaveGroundOn(std::sync::Arc<dyn engine::world::GroundQuery>, usize);

/// Points where the caves' ground answers otherwise than the land under it: in each cave's
/// first chamber, and on top of each mound.
fn probes(floors: &[Floor], hills: &[Hill]) -> Vec<DVec3> {
    let mut out = Vec::new();
    for f in floors {
        if let Some(&Piece::Egg { c, h, .. }) = f
            .carving
            .pieces
            .iter()
            .find(|p| matches!(p, Piece::Egg { .. }))
        {
            out.push(f.at + (f.rot * (c + Vec3::Y * (h * 0.4))).as_dvec3());
        }
    }
    for hl in hills {
        let r = hl.reach as f32;
        for (x, z) in [(0.0, 0.0), (0.4 * r, 0.0), (0.0, 0.4 * r), (-0.4 * r, 0.0)] {
            if let Some(y) = (hl.height)(x, z) {
                out.push(hl.at + DVec3::new(f64::from(x), f64::from(y) + 0.5, f64::from(z)));
                break;
            }
        }
    }
    out
}

/// Whether `now` answers as `ours` does at a probe where ours is not the land: ours, under a
/// wrapper someone put over it since.
fn still_ours(
    now: &dyn engine::world::GroundQuery,
    ours: &dyn engine::world::GroundQuery,
    land: &dyn engine::world::GroundQuery,
    probes: &[DVec3],
) -> bool {
    probes
        .iter()
        .any(|&p| match (now.height(p), ours.height(p), land.height(p)) {
            (Some(n), Some(o), l) => l.is_none_or(|l| (o - l).abs() > 0.3) && (n - o).abs() < 0.05,
            _ => false,
        })
}

/// Keeps the caves' floors and the mounds' turf in the world's ground: wraps whatever ground
/// the terrain put in once a cave or a mound is seated, and again whenever it puts in a new one
/// (`Update`).
///
/// The showcase's tile cache wraps every ground put in, this one too, in `PostUpdate`; so the
/// ground found here is often the cache over ours. That one still has our floors in it
/// ([`still_ours`]), and is wrapped from the same land again: before, it was wrapped as if it
/// were new land, and the wrappers piled up two a frame, every ground sample walking down
/// through all of them (Water's report: sampling slowing from 0.8 s to 3 s over a run).
pub fn ground_knows_caves(world: &mut World) {
    let floors = world
        .get_resource::<CaveFloors>()
        .map(|f| f.0.clone())
        .unwrap_or_default();
    let hills = world
        .get_resource::<GroundHills>()
        .map(|h| h.0.clone())
        .unwrap_or_default();
    let known = floors.len() + hills.len();
    if known == 0 {
        return;
    }
    let Some(now) = world
        .get_resource::<engine::world::Ground>()
        .map(|g| g.0.clone())
    else {
        return;
    };
    let on = world
        .get_resource::<CaveGroundOn>()
        .map(|on| (on.0.clone(), on.1));
    if on
        .as_ref()
        .is_some_and(|(ours, k)| std::sync::Arc::ptr_eq(ours, &now) && *k == known)
    {
        return;
    }
    // Ours (with a cave more or fewer), or ours under the cache: the land we wrapped. Else a
    // new ground from the terrain (perhaps under the cache): wrap it.
    let land = world.get_resource::<CaveLand>().map(|l| l.0.clone());
    let inner = match (on, land) {
        (Some((ours, _)), Some(land))
            if std::sync::Arc::ptr_eq(&ours, &now)
                || still_ours(&*now, &*ours, &*land, &probes(&floors, &hills)) =>
        {
            land
        }
        _ => now.clone(),
    };
    world.insert_resource(CaveLand(inner.clone()));
    let wrapped: std::sync::Arc<dyn engine::world::GroundQuery> = std::sync::Arc::new(CaveGround {
        inner,
        floors,
        hills,
    });
    world.insert_resource(engine::world::Ground(wrapped.clone()));
    world.insert_resource(CaveGroundOn(wrapped, known));
}

/// The land under the caves' ground (what the terrain put in).
#[derive(Resource, Clone)]
struct CaveLand(std::sync::Arc<dyn engine::world::GroundQuery>);

/// Keeps the caves' foes in the hollow, where NPC AI cannot see the rock: one that has gone
/// into a wall or under a floor goes back to where it last stood in the open; one lying up
/// stays in its lair (`FixedUpdate`, after NPC AI has moved them).
pub fn keep_foes(world: &mut World) {
    let Some(floors) = world.get_resource::<CaveFloors>().map(|f| f.0.clone()) else {
        return;
    };
    let mut q = world.query::<(
        &CaveFoe,
        &mut Lair,
        &mut Transform,
        Option<&mut engine_npc::wildlife::AnimalMind>,
    )>();
    for (f, mut lair, mut t, mind) in q.iter_mut(world) {
        let Some(floor) = floors.iter().find(|fl| fl.id == f.cave) else {
            continue;
        };
        if f.sleeping {
            // An animal lies down to it (its pose is drawn from its state after this).
            if let Some(mut m) = mind
                && m.state != engine_npc::wildlife::AnimalState::Rest
            {
                m.state = engine_npc::wildlife::AnimalState::Rest;
            }
            // Lying up: in its lair, on the floor there.
            let y = floor.under(lair.at + DVec3::Y * 0.6).unwrap_or(lair.at.y);
            let at = DVec3::new(lair.at.x, y, lair.at.z);
            if t.translation.distance(at) > 0.05 {
                t.translation = at;
            }
            lair.last = at;
            continue;
        }
        if floor.in_rock(t.translation + DVec3::Y * 0.4) {
            t.translation = lair.last;
        } else {
            lair.last = t.translation;
        }
    }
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
                Lair { at: p, last: p },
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
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs().max(0.0));
    gates_and_stones(world, &records, h, feet, &used, dt);
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.register_component::<CaveState>(
        "A cave's going-on since it last filled: the foes beaten (by name), its boss beaten.",
    )
    .save_component::<CaveState>();
    app.register_component::<CaveGate>(
        "A gate across a cave's passage: open or shut, and how far up it has slid.",
    )
    .save_component::<CaveGate>();
    app.register_component::<GateRise>(
        "How far a cave gate's bars rise, and how far up its Transform has them now.",
    )
    .save_component::<GateRise>();
    app.register_component::<LooseStones>(
        "Loose stones walling up a cave's hidden passage: found (a draught felt), shifted.",
    )
    .save_component::<LooseStones>();
    app.add_systems(Update, (seat, ground_knows_caves, run).chain());
    app.add_systems(FixedUpdate, keep_foes.after(engine_npc::NpcSet::Act));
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

    /// Land at 0.25 m everywhere.
    struct Land;
    impl engine::world::GroundQuery for Land {
        fn sample(&self, _p: DVec3) -> Option<engine::world::GroundSample> {
            Some(engine::world::GroundSample {
                height: 0.25,
                normal: Vec3::Y,
                surface: engine::world::SurfaceId::DEFAULT,
            })
        }
    }

    /// A stand-in for the showcase's tile cache: wraps whatever ground it finds that isn't its
    /// own (`PostUpdate`), answering through it.
    struct Cache(std::sync::Arc<dyn engine::world::GroundQuery>);
    impl engine::world::GroundQuery for Cache {
        fn sample(&self, p: DVec3) -> Option<engine::world::GroundSample> {
            self.0.sample(p)
        }
    }

    fn cache(
        mut ground: ResMut<engine::world::Ground>,
        mut mine: Local<Option<std::sync::Arc<dyn engine::world::GroundQuery>>>,
    ) {
        if mine.as_ref().is_some_and(|m| {
            std::ptr::addr_eq(std::sync::Arc::as_ptr(m), std::sync::Arc::as_ptr(&ground.0))
        }) {
            return;
        }
        let fresh: std::sync::Arc<dyn engine::world::GroundQuery> =
            std::sync::Arc::new(Cache(ground.0.clone()));
        *mine = Some(fresh.clone());
        ground.0 = fresh;
    }

    /// A mound seated under a cache that wraps every new ground: the land under ours stays
    /// the land the terrain put in, frame after frame (the wrappers don't pile up), and the
    /// mound is still in the ground; a new land put in is wrapped.
    #[test]
    fn the_caves_ground_under_a_cache_does_not_pile_up_wrappers() {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.add_plugins(engine::world::WorldPlugin);
        let land: std::sync::Arc<dyn engine::world::GroundQuery> = std::sync::Arc::new(Land);
        app.insert_resource(engine::world::Ground(land.clone()));
        let hill = Hill {
            id: "test_mound",
            at: DVec3::new(10.0, 0.25, 10.0),
            reach: 6.0,
            height: |x, z| {
                let d = (x * x + z * z).sqrt();
                (d < 6.0).then(|| 2.0 * (1.0 - d / 6.0))
            },
        };
        app.insert_resource(GroundHills(std::sync::Arc::new(vec![hill])));
        app.add_systems(Update, ground_knows_caves);
        app.add_systems(PostUpdate, cache);
        app.update_n(40);
        let under = app.world.resource::<CaveLand>().0.clone();
        assert!(
            std::sync::Arc::ptr_eq(&under, &land),
            "the land under the caves' ground is the terrain's"
        );
        let g = app.world.resource::<engine::world::Ground>().0.clone();
        let top = g.height(DVec3::new(10.0, 5.0, 10.0)).unwrap();
        assert!((top - 2.25).abs() < 1e-6, "the mound's top: {top}");
        // The terrain puts in new land: that is what is wrapped from then on.
        let new_land: std::sync::Arc<dyn engine::world::GroundQuery> = std::sync::Arc::new(Land);
        app.insert_resource(engine::world::Ground(new_land.clone()));
        app.update_n(10);
        let under = app.world.resource::<CaveLand>().0.clone();
        assert!(
            std::sync::Arc::ptr_eq(&under, &new_land),
            "the new land is wrapped, not the old"
        );
    }

    #[test]
    fn a_body_in_the_hollow_stands_on_the_rock_floor_not_the_land_under_it() {
        use engine::world::GroundQuery;
        let (_, cave) = den();
        let lift = 1.2;
        let carving = Carving::new(&cave, pieces(&cave, lift, &|_, _| 0.0));
        let at = DVec3::new(100.0, 0.25, -50.0);
        let rot = Quat::from_rotation_y(0.6);
        let floor = Floor::new("hollowfang_den", at, rot, carving);
        let ground = CaveGround {
            inner: std::sync::Arc::new(Land),
            floors: std::sync::Arc::new(vec![floor.clone()]),
            hills: Default::default(),
        };
        for id in ["bonepit", "bed", "throat"] {
            let c = cave.chamber(id).unwrap();
            let mid = at + (rot * Vec3::new(c.at[0], c.at[1] + lift, c.at[2])).as_dvec3();
            // From the air over the floor, as NPC AI asks from a body's knees: the floor.
            let h = ground.height(mid + DVec3::Y * 0.6).unwrap();
            assert!(
                (h - mid.y).abs() < 0.35,
                "{id}: floor {h:.2}, chamber {:.2}",
                mid.y
            );
            let s = ground.sample(mid + DVec3::Y * 0.6).unwrap();
            assert_eq!(s.surface, ROCK_SURFACE);
            // From high above (the knoll's side of things) and far off: the land as before.
            assert_eq!(ground.height(DVec3::new(mid.x, 1000.0, mid.z)), Some(0.25));
            assert_eq!(ground.height(mid + DVec3::new(80.0, 0.6, 0.0)), Some(0.25));
            // Under the floor is rock; the air over it is not.
            assert!(floor.in_rock(mid - DVec3::Y * 0.5), "{id}");
            assert!(!floor.in_rock(mid + DVec3::Y * 0.6), "{id}");
        }
        // Out on the land past the rock: not rock.
        assert!(!floor.in_rock(at + DVec3::new(0.0, 0.5, 60.0)));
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
    fn a_cave_is_dressed_and_its_ways_stay_clear() {
        let mut app = app();
        let r = records();
        let named = |app: &mut App, s: &str| -> Vec<(Entity, Transform, &'static str)> {
            let mut q = app.world.query::<(Entity, &Name, &Transform, &CavePart)>();
            q.iter(&app.world)
                .filter(|(_, n, _, _)| n.as_str().starts_with(s))
                .map(|(e, _, t, p)| (e, *t, p.0))
                .collect()
        };
        for (what, at_least) in [
            ("cave rubble", 20),
            ("cave chip", 20),
            ("cave stalactite", 20),
            ("cave stalagmite", 6),
            ("cave puddle", 6),
            ("cave root", 20),
            ("den bedding", 3),
            ("smugglers barrel", 4),
            ("smugglers crate", 3),
            ("smugglers sack", 5),
            ("smugglers bedroll", 2),
            ("smugglers table", 1),
            ("cave mouth boulder", 18),
        ] {
            let n = named(&mut app, what).len();
            assert!(n >= at_least, "{what}: {n}");
        }
        // Nothing the dressing put down in the middle of a chamber or along a passage's floor
        // (the record's chests stand where it says).
        let solid: Vec<(Name, DVec3, &'static str)> = {
            let mut q = app.world.query_filtered::<(&Name, &Transform, &CavePart), (
                With<Collider>,
                Without<CaveChest>,
                Without<CaveGate>,
                Without<LooseStones>,
            )>();
            q.iter(&app.world)
                .filter(|(n, _, _)| !n.as_str().contains("rock collider"))
                .map(|(n, t, p)| (n.clone(), t.translation, p.0))
                .collect()
        };
        for s in CAVES {
            let cave = r.dungeons.get(s.id).and_then(|d| d.cave.clone()).unwrap();
            let mut ways: Vec<(Vec3, f32)> =
                cave.chambers.iter().map(|c| (v3(c.at), 0.9)).collect();
            for p in pieces(&cave, 0.0, &|_, _| 0.0) {
                if let Piece::Tube {
                    a, b, open: false, ..
                } = p
                {
                    ways.extend((0..=8).map(|k| (a.lerp(b, k as f32 / 8.0), 0.55)));
                }
            }
            for (q, clear) in ways {
                let w = point(&app.world, &s, q);
                for (n, at, id) in &solid {
                    // (Boulders up on the knoll stand over the ways, not in them.)
                    if *id == s.id && (at.y - w.y).abs() < 2.0 {
                        let d = DVec3::new(at.x - w.x, 0.0, at.z - w.z).length();
                        assert!(
                            d > f64::from(clear),
                            "{n} in the way at {q} of {} ({d:.2} m)",
                            s.id
                        );
                    }
                }
            }
            // Stalactites hang clear of a walker's head.
            for (_, t, id) in named(&mut app, "cave stalactite") {
                if id != s.id {
                    continue;
                }
                let c = cave
                    .chambers
                    .iter()
                    .min_by(|a, b| {
                        let d = |c: &dungeons::Chamber| {
                            point(&app.world, &s, v3(c.at)).distance(t.translation)
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap();
                let floor = point(&app.world, &s, v3(c.at)).y;
                let tip = t.translation.y - f64::from(t.scale.y) * 0.5;
                assert!(
                    tip > floor + 1.6,
                    "{} {}: tip {:.2} over the floor",
                    s.id,
                    c.id,
                    tip - floor
                );
            }
        }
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

    #[test]
    fn the_den_gate_opens_by_its_lever_or_its_key_and_shuts_again() {
        let mut app = app();
        let h = hero(&mut app.world).unwrap();
        let gate = |app: &mut App| -> (Entity, CaveGate) {
            let mut q = app.world.query::<(Entity, &CaveGate)>();
            q.iter(&app.world)
                .find(|(_, g)| g.cave == "smugglers_cut")
                .map(|(e, g)| (e, g.clone()))
                .unwrap()
        };
        let lever = {
            let mut q = app.world.query::<(Entity, &GateLever)>();
            q.iter(&app.world)
                .find(|(_, l)| l.cave == "smugglers_cut")
                .map(|(e, _)| e)
                .unwrap()
        };
        let (g, st) = gate(&mut app);
        assert!(!st.open && app.world.get::<Collider>(g).is_some());
        let y0 = app.world.get::<Transform>(g).unwrap().translation.y;
        let rise = app.world.get::<GateRise>(g).unwrap().rise;
        let pull = |app: &mut App, target: Entity| {
            app.world.write_message(Interact {
                actor: h,
                target,
                from: DVec3::ZERO,
            });
        };
        // The lever: hauled down (the gate goes as it comes down, then the lever springs back
        // up), up the gate goes into the roof, and the way is open.
        pull(&mut app, lever);
        app.update_n(20);
        assert!(app.world.get::<Hauled>(lever).is_some());
        assert!(!gate(&mut app).1.open, "not before the lever is down");
        app.update_n(280);
        assert!(app.world.get::<Hauled>(lever).is_none());
        let (_, st) = gate(&mut app);
        assert!(st.open && st.lift == 1.0, "{st:?}");
        assert!(app.world.get::<Collider>(g).is_none());
        let y1 = app.world.get::<Transform>(g).unwrap().translation.y;
        assert!((y1 - y0 - f64::from(rise)).abs() < 1e-3, "{y0} {y1} {rise}");
        // Pulled again: down it comes, solid.
        pull(&mut app, lever);
        app.update_n(300);
        let (_, st) = gate(&mut app);
        assert!(!st.open && st.lift == 0.0, "{st:?}");
        assert!(app.world.get::<Collider>(g).is_some());
        let y2 = app.world.get::<Transform>(g).unwrap().translation.y;
        assert!((y2 - y0).abs() < 1e-3);
        // Locked to a hand without its key.
        pull(&mut app, g);
        app.update_n(2);
        assert!(!gate(&mut app).1.open);
        // The key lies on a crate on the landing; with it, the gate opens from this side.
        let lying = {
            let mut q = app.world.query::<(&WorldItem, &CavePart)>();
            q.iter(&app.world)
                .any(|(i, c)| i.item == "smugglers_key" && c.0 == "smugglers_cut")
        };
        assert!(lying);
        call(
            &mut app.world,
            "rpg.give",
            json!({"item": "smugglers_key", "count": 1}),
        )
        .unwrap();
        pull(&mut app, g);
        app.update_n(2);
        assert!(gate(&mut app).1.open);
    }

    #[test]
    fn loose_stones_hide_a_way_a_crouching_eye_finds_and_a_hand_shifts() {
        let mut app = app();
        let h = hero(&mut app.world).unwrap();
        let (_, cave) = den();
        let wall = {
            let mut q = app.world.query::<(Entity, &LooseStones)>();
            q.iter(&app.world)
                .find(|(_, l)| l.cave == "hollowfang_den")
                .map(|(e, _)| e)
                .unwrap()
        };
        let stones =
            |app: &mut App| -> LooseStones { app.world.get::<LooseStones>(wall).cloned().unwrap() };
        assert!(app.world.get::<Collider>(wall).is_some());
        assert!(!app.world.get::<Interactable>(wall).unwrap().enabled);
        // A step short of the stones, on the wolves' bed side.
        let at = app.world.get::<Transform>(wall).unwrap().translation;
        let bed = point(&app.world, &CAVES[0], v3(cave.chamber("bed").unwrap().at));
        let back = DVec3::new(bed.x - at.x, 0.0, bed.z - at.z).normalize();
        app.world.get_mut::<Transform>(h).unwrap().translation =
            DVec3::new(at.x, bed.y + 0.95, at.z) + back * 1.5;
        let set = |app: &mut App, perception: i32, crouch: bool| {
            app.world
                .get_mut::<engine_rpg::stats::Attributes>(h)
                .unwrap()
                .perception = perception;
            app.world.entity_mut(h).insert(MoveIntent {
                crouch,
                ..Default::default()
            });
        };
        // Standing, or too dull an eye: nothing.
        set(&mut app, 8, false);
        app.update_n(3);
        assert!(!stones(&mut app).found);
        set(&mut app, 3, true);
        app.update_n(3);
        assert!(!stones(&mut app).found);
        // Crouched with the eye for it: a draught, and the stones can be shifted.
        set(&mut app, 5, true);
        app.update_n(3);
        assert!(stones(&mut app).found);
        assert!(app.world.get::<Interactable>(wall).unwrap().enabled);
        let before: Vec<DVec3> = {
            let mut q = app
                .world
                .query_filtered::<(&Transform, &ChildOf), With<LooseStone>>();
            q.iter(&app.world)
                .filter(|(_, c)| c.parent() == wall)
                .map(|(t, _)| t.translation)
                .collect()
        };
        assert_eq!(before.len(), 8);
        app.world.write_message(Interact {
            actor: h,
            target: wall,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        let st = stones(&mut app);
        assert!(st.found && st.shifted);
        assert!(app.world.get::<Collider>(wall).is_none());
        assert!(!app.world.get::<Interactable>(wall).unwrap().enabled);
        let after: Vec<DVec3> = {
            let mut q = app
                .world
                .query_filtered::<(&Transform, &ChildOf), With<LooseStone>>();
            q.iter(&app.world)
                .filter(|(_, c)| c.parent() == wall)
                .map(|(t, _)| t.translation)
                .collect()
        };
        // Tumbled to the floor (the wall's middle is at half its height).
        assert!(after.iter().all(|p| p.y < -0.5), "{after:?}");
        // Behind them, the hunter's cache.
        let cache = {
            let mut q = app.world.query::<(&ItemContainer, &CaveChest)>();
            q.iter(&app.world).any(|(c, id)| {
                id.0 == "hollowfang_den" && c.loot.as_deref() == Some("hunters_cache")
            })
        };
        assert!(cache);
        let r = records();
        let d = r.dungeons.get("hollowfang_den").unwrap();
        assert!(
            d.cave
                .as_ref()
                .unwrap()
                .passages
                .iter()
                .any(|p| p.hidden && p.to == "cache")
        );
    }

    #[test]
    fn a_seam_gives_its_ore_to_a_pick_and_grows_back() {
        let mut app = app();
        crate::veins::register(&mut app);
        app.update_n(2);
        let h = hero(&mut app.world).unwrap();
        let r = records();
        let cut = r.dungeons.get("smugglers_cut").unwrap();
        let chimney = cut
            .cave
            .as_ref()
            .unwrap()
            .chamber("chimney")
            .unwrap()
            .clone();
        let (seam, t) = {
            let mut q = app
                .world
                .query::<(Entity, &crate::veins::OreVein, &Transform)>();
            q.iter(&app.world)
                .find(|(_, v, _)| v.place == "smugglers_cut")
                .map(|(e, _, t)| (e, *t))
                .unwrap()
        };
        // On the chimney's wall, facing in.
        let mid = point(&app.world, &CAVES[1], v3(chimney.at) + Vec3::Y * 1.15);
        let off = mid - t.translation;
        assert!(off.length() > 0.8 && off.length() < 3.5, "{off}");
        let out = t.rotation * Vec3::Z;
        assert!(out.dot(off.as_vec3().normalize()) > 0.5, "{out} {off}");
        let lumps = |app: &mut App| -> Vec<f64> {
            let mut q = app
                .world
                .query::<(&Transform, &crate::veins::Nugget, &ChildOf)>();
            q.iter(&app.world)
                .filter(|(_, _, c)| c.parent() == seam)
                .map(|(t, _, _)| t.translation.z)
                .collect()
        };
        assert!(lumps(&mut app).iter().all(|z| *z > 0.0));
        // No pick: nothing to be had.
        let err = engine_rpg::craft::gather(&mut app.world, h, seam).unwrap_err();
        assert!(err.contains("pick"), "{err}");
        call(
            &mut app.world,
            "rpg.give",
            json!({"item": "miners_pick", "count": 1}),
        )
        .unwrap();
        let got = engine_rpg::craft::gather(&mut app.world, h, seam).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "iron_ore");
        assert!((3..=6).contains(&got[0].1), "{got:?}");
        app.update_n(1);
        let ev = app.world.resource::<Messages<engine::world::StoryEvent>>();
        assert!(
            ev.get_cursor()
                .read(ev)
                .any(|e| e.kind == "ore_struck" && e.place == "smugglers_cut")
        );
        // Chips fly, the lumps are gone into the rock, the prompt goes.
        let chips = {
            let mut q = app.world.query::<&crate::veins::Chip>();
            q.iter(&app.world).count()
        };
        assert_eq!(chips, 7);
        assert!(lumps(&mut app).iter().all(|z| *z < 0.0));
        assert!(!app.world.get::<Interactable>(seam).unwrap().enabled);
        assert!(engine_rpg::craft::gather(&mut app.world, h, seam).is_err());
        // A month on, it has grown back.
        {
            let mut g = app.world.get_mut::<engine_rpg::Gatherable>(seam).unwrap();
            g.taken_h = g.taken_h.map(|t| t - 31.0 * 24.0);
        }
        app.update_n(1);
        assert!(lumps(&mut app).iter().all(|z| *z > 0.0));
        assert!(app.world.get::<Interactable>(seam).unwrap().enabled);
        // The den has its silver.
        let mut q = app.world.query::<&crate::veins::OreVein>();
        assert!(
            q.iter(&app.world)
                .any(|v| v.place == "hollowfang_den" && v.ore == "silver_ore")
        );
    }
}
