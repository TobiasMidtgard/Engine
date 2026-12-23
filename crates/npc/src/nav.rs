//! Navigation: a walkable-height grid built lazily in chunks from the [`TacticalWorld`], the
//! `Ground` query and the `Water` query, plus A* pathfinding with string-pulled (smooth) paths.
//!
//! * Each cell stores the heights someone standing there could be at, lowest first, up to
//!   [`LAYERS`]: the ground or the top of whatever they stand on (a platform, a ramp), then each
//!   floor above it with a body's height of room under its ceiling (the upper floor of a house,
//!   a bridge over a road, the gallery over a hall), as Recast's layered heightfield keeps
//!   several walkable spans per column. Walls make tall cells that can't be stepped onto, so
//!   paths go around walls, up ramps and stairs and onto platforms and upper floors with no
//!   extra setup; a search moves from a surface to the neighbor's surface within a step of it,
//!   so a path under a bridge never jumps onto its deck.
//! * [`NavLinks`] join places walking can't (a ladder, a jump down from a wall top): a search
//!   takes a link like any other step, at its cost, and an agent following the path crosses it
//!   its own way (it climbs, it jumps).
//! * Cells next to walls are shrunk away by the agent radius; deep water is not walkable.
//!   Shallow water is waded, at a cost by its depth ([`WADE_PER_M`]): a ford is crossed when
//!   the bridge is far, the bridge taken when it is near.
//! * Callers add their own per-cell cost (fire heat, enemy sight lines) when they search, so
//!   NPCs route around burning grass or through cover.
//! * Given the world's [`GroundWear`] ([`NavCtx::worn`]), walking over worn ground costs less
//!   (down to half on a well-worn path), so routes take the paths feet have worn and the
//!   paths wear deeper the more they're used.
//! * Chunks are rebuilt when the world model changes (colliders appear or move, terrain is
//!   edited), and only where someone asks for a path, so it scales to planet-sized maps.

use bevy_platform::collections::HashMap;
use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, Mutex};

use engine_core::prelude::*;
use engine_core::tasks::AsyncComputeTaskPool;
use engine_world::interior::PortalEntry;
use engine_world::{Ground, GroundWear, Indoors, PortalKind, Water};

use crate::world_model::TacticalWorld;

/// Cells per chunk side.
const CHUNK: i32 = 32;

/// Walkable surfaces kept per cell (the ground floor, upper floors, a bridge deck, a roof): a
/// house of three floors and its attic. Higher ones are left out.
pub const LAYERS: usize = 4;

/// How much cheaper a well-worn path (wear 1) is to walk than untouched ground.
pub const WORN_DISCOUNT: f32 = 0.5;

/// Water at least this deep over a surface is waded (m): shallower is a wet foot.
pub const WADE_FROM_M: f32 = 0.12;
/// A meter waded costs this much more walking per meter of depth: knee-deep (0.5 m) a
/// ten-meter ford costs as much as a 35-meter walk round by a bridge.
pub const WADE_PER_M: f32 = 5.0;

/// Wear below this anywhere near a trip is treated as none (a few stray footprints).
const WORN_MIN: f32 = 0.05;

/// Hashes chunk coordinates with one multiply-xorshift per value (path searches look chunks up
/// thousands of times per step, and the default hasher is built for untrusted keys).
#[derive(Default)]
struct ChunkHasher(u64);

impl Hasher for ChunkHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }

    fn write_i32(&mut self, v: i32) {
        self.write_u64(v as u32 as u64);
    }

    fn write_u64(&mut self, v: u64) {
        let x = (self.0.rotate_left(26) ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = x ^ (x >> 29);
    }
}

type ChunkMap = HashMap<(i32, i32), Chunk, BuildHasherDefault<ChunkHasher>>;

/// Whether NPC work may finish beside the fixed step (on the async pool, a step or more later)
/// rather than at once: in play (a real clock, off the frame) and in headless runs that ask
/// for the game's way (`ENGINE_OFF_FRAME=always`). Tests (a manual clock, no headless flag)
/// and plain headless runs do it at once, so a run is the same every time. With no
/// `EngineConfig` (a bare app) it follows the clock alone.
pub(crate) fn off_the_step(config: Option<&EngineConfig>, time: &Time) -> bool {
    config.is_none_or(|c| c.off_frame())
        && (config.is_some_and(|c| c.headless)
            || matches!(time.source(), engine_core::time::TimeSource::Realtime))
}

/// Navigation settings (one grid for every agent of roughly human size).
#[derive(Resource, Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct NavSettings {
    /// Cell size, meters.
    pub cell: f32,
    /// Clearance kept from walls, meters.
    pub agent_radius: f32,
    /// Obstacles whose bottom is above this (lintels, branches) are walked under, meters.
    pub agent_height: f32,
    /// Highest step between neighboring cells, meters (stairs, curbs, ramps up to ~40°).
    pub max_step: f32,
    /// Water deeper than this is not walkable, meters.
    pub max_water_depth: f32,
    /// Largest search window side, cells (longer trips return a partial path to replan from).
    pub max_window: i32,
}

impl Default for NavSettings {
    fn default() -> Self {
        Self {
            cell: 0.5,
            agent_radius: 0.4,
            agent_height: 1.8,
            max_step: 0.4,
            max_water_depth: 0.9,
            max_window: 200,
        }
    }
}

struct Chunk {
    base: f64,
    /// Height above `base` per cell and surface (`LAYERS` per cell, lowest first).
    h: Vec<f32>,
    walk: Vec<bool>,
    /// Left out only for being on the lip over deep water (see `build_chunk`): a place to
    /// stand at the edge (to fish, to sit), not a way to walk along.
    lip: Vec<bool>,
    /// Water over each surface where it is waded (cm, 0 dry: see [`WADE_FROM_M`]).
    wade: Vec<u8>,
    /// Surfaces per cell (at least one: the ground or what stands on it).
    layers: Vec<u8>,
    /// The ground under the chunk and its margin, as `build_chunk` sampled it: kept so a
    /// chunk dropped for an obstacle change rebuilds without asking the ground again (the
    /// slow part on real terrain).
    ground: Vec<f64>,
}

impl Chunk {
    /// The surfaces of cell `i` (row by row within the chunk).
    fn column(&self, i: usize) -> Column {
        let mut c = Column {
            n: self.layers[i] as usize,
            ..Default::default()
        };
        for l in 0..c.n {
            c.h[l] = self.base + self.h[i * LAYERS + l] as f64;
            c.walk[l] = self.walk[i * LAYERS + l];
            c.lip[l] = self.lip[i * LAYERS + l];
            c.wade[l] = f32::from(self.wade[i * LAYERS + l]) / 100.0;
        }
        c
    }
}

/// The walkable surfaces of one cell, lowest first: the ground (or what stands on it) and the
/// floors above it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Column {
    /// Surfaces kept (0 where the grid isn't worked out).
    pub n: usize,
    /// Heights, meters (the first `n`).
    pub h: [f64; LAYERS],
    /// Whether a body fits there (the first `n`).
    pub walk: [bool; LAYERS],
    /// Not walkable only for being on the lip over deep water (the first `n`).
    pub lip: [bool; LAYERS],
    /// Water waded over each surface, meters (0 dry; the first `n`).
    pub wade: [f32; LAYERS],
}

impl Column {
    /// The surface someone at height `y` is on or just above: the highest one no more than a
    /// meter above `y`, else the lowest. A probe from high above gets the top surface.
    pub fn level(&self, y: f64) -> Option<usize> {
        if self.n == 0 {
            return None;
        }
        Some(
            (0..self.n)
                .rev()
                .find(|&l| self.h[l] <= y + 1.0)
                .unwrap_or(0),
        )
    }

    /// The surface nearest in height to `y`, and how far it is.
    pub fn closest(&self, y: f64) -> Option<(usize, f64)> {
        (0..self.n)
            .map(|l| (l, (self.h[l] - y).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The walkable surface nearest in height to `y`, if one is within `tol` of it.
    pub fn walkable_near(&self, y: f64, tol: f64) -> Option<usize> {
        (0..self.n)
            .filter(|&l| self.walk[l])
            .map(|l| (l, (self.h[l] - y).abs()))
            .filter(|&(_, d)| d <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(l, _)| l)
    }

    /// The surfaces as (height, walkable).
    pub fn iter(&self) -> impl Iterator<Item = (f64, bool)> + '_ {
        (0..self.n).map(|l| (self.h[l], self.walk[l]))
    }
}

/// A way between two places that walking can't join: a ladder up to a loft, a jump down from a
/// wall top, a hatch into a cellar. Searches take it like a step (at `cost` meters more than
/// the straight distance) when both ends lie on walkable surfaces in their window; an agent
/// following the path finds it again by its ends ([`NavLinks::at`]) and crosses it its own
/// way. A doorway wide enough for the grid is walked through like any gap (the agent opens the
/// door on the way, `engine_world`'s portals); every door and opening also gets a
/// [`NavLinkKind::Door`] link through its middle ([`door_links`]), so one narrower than an
/// agent's clearance (real doors are 0.9 to 1.2 m) still joins its rooms.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NavLink {
    pub a: DVec3,
    pub b: DVec3,
    /// Also from `b` to `a`.
    pub both_ways: bool,
    pub kind: NavLinkKind,
    /// Extra cost over the distance between the ends, meters of walking.
    pub cost: f32,
}

/// How a [`NavLink`] is crossed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavLinkKind {
    /// Climbed hand over hand (vertical, at a ladder's pace).
    Ladder,
    /// Jumped or dropped.
    Jump,
    /// Walked through a doorway, single file (made from `engine_world`'s portals).
    Door,
    /// Ridden over water on a rope ferry, waited for at its landing ([`crate::ferry`]).
    Ferry,
}

/// The navigation links of the world (see [`NavLink`]). Games and cells add them where they
/// place ladders and the like; changing them bumps `generation`, so paths are planned again.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct NavLinks {
    pub links: Vec<NavLink>,
    /// Links through the doors and openings of [`Indoors`], kept by [`door_links`].
    #[serde(skip)]
    pub doors: Vec<NavLink>,
    /// Links over the rope ferries that run, kept by [`door_links`] from
    /// [`crate::ferry::Ferries`].
    #[serde(skip)]
    pub ferries: Vec<NavLink>,
    #[serde(skip)]
    pub generation: u64,
}

impl NavLinks {
    /// Add a link; returns its index.
    pub fn add(&mut self, link: NavLink) -> usize {
        self.links.push(link);
        self.generation += 1;
        self.links.len() - 1
    }

    /// Remove every link within `radius` meters of `p` (both ends), e.g. when a cell unloads.
    pub fn remove_near(&mut self, p: DVec3, radius: f64) {
        let before = self.links.len();
        self.links
            .retain(|l| l.a.distance(p) > radius || l.b.distance(p) > radius);
        if self.links.len() != before {
            self.generation += 1;
        }
    }

    /// Every link: the placed ones, then the doors', then the ferries'.
    pub fn all(&self) -> impl Iterator<Item = &NavLink> {
        self.links.iter().chain(&self.doors).chain(&self.ferries)
    }

    /// The link a path crosses from waypoint `from` to waypoint `to` (its ends within 0.35 m
    /// of them), with whether it is crossed from `b` to `a`.
    pub fn at(&self, from: DVec3, to: DVec3) -> Option<(&NavLink, bool)> {
        const NEAR: f64 = 0.35;
        self.all().find_map(|l| {
            if flat_near(l.a, from, NEAR) && flat_near(l.b, to, NEAR) {
                Some((l, false))
            } else if l.both_ways && flat_near(l.b, from, NEAR) && flat_near(l.a, to, NEAR) {
                Some((l, true))
            } else {
                None
            }
        })
    }
}

/// How far either side of a doorway its link ends, meters: clear of the wall for an agent.
pub const DOOR_LINK_REACH: f64 = 0.9;

/// The [`NavLinkKind::Door`] link through a door or opening: from its sill, [`DOOR_LINK_REACH`]
/// in front, to as far behind. None for a window, or an opening too low to walk through.
pub fn door_link(p: &PortalEntry) -> Option<NavLink> {
    if p.portal.kind == PortalKind::Window || p.axis_y.length() < 0.8 {
        return None;
    }
    let sill = DVec3::new(p.center.x, p.center.y - p.axis_y.y.abs() as f64, p.center.z);
    let n = p.normal.with_y(0.0).normalize_or_zero().as_dvec3();
    if n == DVec3::ZERO {
        return None;
    }
    Some(NavLink {
        a: sill + n * DOOR_LINK_REACH,
        b: sill - n * DOOR_LINK_REACH,
        both_ways: true,
        kind: NavLinkKind::Door,
        cost: 0.0,
    })
}

/// Keep [`NavLinks::doors`] to the doors and openings of [`Indoors`] (`FixedUpdate`, while
/// the NPCs prepare). Paths are planned again only when the doorways themselves change.
pub(crate) fn door_links(
    indoors: Option<Res<Indoors>>,
    ferries: Option<Res<crate::ferry::Ferries>>,
    mut links: ResMut<NavLinks>,
) {
    // And the ferries that run (a ferry stops out of its ferryman's hours).
    if let Some(f) = ferries {
        let running = f.links();
        if running != links.ferries {
            links.ferries = running;
            links.generation += 1;
        }
    }
    let Some(indoors) = indoors else {
        return;
    };
    if !indoors.is_changed() {
        return;
    }
    let doors: Vec<NavLink> = indoors.portals.iter().filter_map(door_link).collect();
    if doors != links.doors {
        links.doors = doors;
        links.generation += 1;
    }
}

/// Within `r` meters across and a meter and a half up or down.
fn flat_near(a: DVec3, b: DVec3, r: f64) -> bool {
    DVec2::new(a.x - b.x, a.z - b.z).length() <= r && (a.y - b.y).abs() <= 1.5
}

/// The lazily built navigation grid. Use [`NavGrid::ctx`] to query it.
#[derive(Resource, Default)]
pub struct NavGrid {
    pub settings: NavSettings,
    chunks: ChunkMap,
    generation: u64,
    /// [`TacticalWorld::ground_generation`] when the kept ground was sampled.
    ground_generation: u64,
    /// Chunks built since startup (diagnostics).
    pub chunks_built: u64,
    scratch: Vec<u32>,
    /// Ground heights of chunks being worked out off the main thread (`warm_nav`).
    ground_jobs: HashMap<(i32, i32), GroundJob>,
    /// Ground heights worked out off the main thread, waiting for their chunk to be built.
    ground_ready: HashMap<(i32, i32), Vec<f64>>,
    /// Chunks asked for whose ground isn't sampled yet, left for [`warm_nav`] to work out
    /// first (see [`NavCtx::ensure_around`]).
    ground_wanted: Vec<(i32, i32)>,
    /// Set while [`warm_nav`] runs with an async pool: then no chunk whose ground hasn't been
    /// sampled is built on the step; it is asked of `warm_nav` and isn't walkable until then.
    warming: bool,
}

/// Most wanted chunks remembered for [`warm_nav`].
const MAX_WANTED: usize = 32;

/// A chunk's ground heights (its cells and margin, row by row), once worked out.
type GroundJob = Arc<Mutex<Option<Vec<f64>>>>;

impl std::fmt::Debug for NavGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NavGrid")
            .field("settings", &self.settings)
            .field("chunks", &self.chunks.len())
            .finish()
    }
}

/// Outcome of a path search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStatus {
    /// The path reaches the goal.
    Complete,
    /// The goal is unreachable or too far: the path gets as close as possible.
    Partial,
    /// Not even the start is walkable.
    Failed,
}

/// A grid query bound to the world it reads.
pub struct NavCtx<'a> {
    pub grid: &'a mut NavGrid,
    pub world: &'a TacticalWorld,
    pub ground: &'a Ground,
    pub water: &'a Water,
    /// How worn the ground is: worn cells cost less to cross (see [`NavCtx::worn`]).
    pub wear: Option<&'a GroundWear>,
    /// Ladders and the like searches may take (see [`NavCtx::linked`]).
    pub links: Option<&'a NavLinks>,
    /// Only the links walked on foot (doorways, narrow stairs): see [`NavCtx::linked_on_foot`].
    pub on_foot: bool,
}

impl NavGrid {
    /// The surface at `p` and whether it is walkable, only from what is already built (as
    /// [`NavCtx::peek`]): `None` where the grid hasn't been worked out yet.
    pub fn peek(&self, p: DVec3) -> Option<(f64, bool)> {
        let c = self.settings.cell as f64;
        let (x, z) = ((p.x / c).floor() as i32, (p.z / c).floor() as i32);
        let key = (x.div_euclid(CHUNK), z.div_euclid(CHUNK));
        let i = (z.rem_euclid(CHUNK) * CHUNK + x.rem_euclid(CHUNK)) as usize;
        let col = self.chunks.get(&key)?.column(i);
        let l = col.level(p.y)?;
        Some((col.h[l], col.walk[l]))
    }

    /// Whether the grid is worked out at `p` (X/Z) yet.
    pub fn built_at(&self, p: DVec3) -> bool {
        let c = self.settings.cell as f64;
        let (x, z) = ((p.x / c).floor() as i32, (p.z / c).floor() as i32);
        self.chunks
            .contains_key(&(x.div_euclid(CHUNK), z.div_euclid(CHUNK)))
    }

    /// Bind the grid to the world for queries (drops stale chunks if the world changed).
    pub fn ctx<'a>(
        &'a mut self,
        world: &'a TacticalWorld,
        ground: &'a Ground,
        water: &'a Water,
    ) -> NavCtx<'a> {
        if self.ground_generation != world.ground_generation {
            // Ground sampled ahead or kept where the ground changed is stale.
            let s = self.settings;
            let side = CHUNK as f64 * s.cell as f64;
            let pad = (s.agent_radius + 2.0 * s.cell) as f64;
            match world.ground_changes_since(self.ground_generation) {
                Some(changes) => {
                    let boxes: Vec<(DVec2, DVec2)> = changes
                        .map(|(min, max)| (min - DVec2::splat(pad), max + DVec2::splat(pad)))
                        .collect();
                    let hit = |&(kx, kz): &(i32, i32)| {
                        let (x0, z0) = (kx as f64 * side, kz as f64 * side);
                        boxes.iter().any(|(min, max)| {
                            !(x0 > max.x || x0 + side < min.x || z0 > max.y || z0 + side < min.y)
                        })
                    };
                    self.ground_jobs.retain(|k, _| !hit(k));
                    self.ground_ready.retain(|k, _| !hit(k));
                    for (k, chunk) in self.chunks.iter_mut() {
                        if hit(k) {
                            chunk.ground = Vec::new();
                        }
                    }
                }
                None => {
                    self.ground_jobs.clear();
                    self.ground_ready.clear();
                    for chunk in self.chunks.values_mut() {
                        chunk.ground = Vec::new();
                    }
                }
            }
            self.ground_generation = world.ground_generation;
        }
        if self.generation != world.generation {
            // Drop only the chunks near what changed, when the world model knows.
            match world.changes_since(self.generation) {
                Some(changes) => {
                    let s = self.settings;
                    let pad = (s.agent_radius + 2.0 * s.cell) as f64;
                    let side = CHUNK as f64 * s.cell as f64;
                    let mut dropped = Vec::new();
                    for (min, max) in changes {
                        let (min, max) = (min - DVec2::splat(pad), max + DVec2::splat(pad));
                        dropped.extend(self.chunks.keys().copied().filter(|&(kx, kz)| {
                            let (x0, z0) = (kx as f64 * side, kz as f64 * side);
                            !(x0 > max.x || x0 + side < min.x || z0 > max.y || z0 + side < min.y)
                        }));
                    }
                    // The ground under them hasn't changed: their rebuild starts from it.
                    for key in dropped {
                        if let Some(chunk) = self.chunks.remove(&key)
                            && !chunk.ground.is_empty()
                        {
                            self.ground_ready.insert(key, chunk.ground);
                        }
                    }
                }
                None => {
                    // Every obstacle may have changed (a rebuild): every chunk goes, but its
                    // ground stays for the rebuild, and so does ground being worked out. A
                    // world shift moves the ground too: it changes the ground generation,
                    // handled above, which has emptied both.
                    for (key, chunk) in self.chunks.drain() {
                        if !chunk.ground.is_empty() {
                            self.ground_ready.insert(key, chunk.ground);
                        }
                    }
                }
            }
            self.generation = world.generation;
        }
        NavCtx {
            grid: self,
            world,
            ground,
            water,
            wear: None,
            links: None,
            on_foot: false,
        }
    }

    /// Forget every chunk (call after big world edits the model doesn't see).
    pub fn clear(&mut self) {
        self.chunks.clear();
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Open {
    f: f32,
    idx: u32,
}
impl Eq for Open {}
impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .partial_cmp(&self.f)
            .unwrap_or(Ordering::Equal)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

/// A dense copy of part of the grid used by one search. Its nodes are surfaces: node
/// `cell * LAYERS + layer`, with `cell` row by row in the window.
struct Window {
    x0: i32,
    z0: i32,
    w: i32,
    d: i32,
    /// Per node (NaN where a cell has fewer surfaces).
    h: Vec<f64>,
    walk: Vec<bool>,
    /// Water waded per node, meters (0 dry).
    wade: Vec<f32>,
}

impl Window {
    /// The window cell at grid cell (`x`, `z`).
    fn idx(&self, x: i32, z: i32) -> Option<usize> {
        let (lx, lz) = (x - self.x0, z - self.z0);
        (lx >= 0 && lz >= 0 && lx < self.w && lz < self.d).then(|| (lz * self.w + lx) as usize)
    }

    /// Window cell coordinates of a node.
    fn xz(&self, node: usize) -> (i32, i32) {
        let c = (node / LAYERS) as i32;
        (c % self.w, c / self.w)
    }

    /// The walkable surface of window cell `cell` within `tol` of height `y` (the nearest).
    fn near(&self, cell: usize, y: f64, tol: f64) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for l in 0..LAYERS {
            let n = cell * LAYERS + l;
            if !self.walk[n] {
                continue;
            }
            let d = (self.h[n] - y).abs();
            if d <= tol && best.is_none_or(|b| d < b.1) {
                best = Some((n, d));
            }
        }
        best.map(|b| b.0)
    }

    /// The surface of window cell `cell` nearest in height to `y`, walkable or not (the first
    /// surface of a cell with none).
    fn nearest(&self, cell: usize, y: f64) -> usize {
        (0..LAYERS)
            .map(|l| cell * LAYERS + l)
            .filter(|&n| !self.h[n].is_nan())
            .min_by(|&a, &b| (self.h[a] - y).abs().total_cmp(&(self.h[b] - y).abs()))
            .unwrap_or(cell * LAYERS)
    }

    /// The surface one steps onto in window cell `cell` from node `from` (walkable, within a
    /// step of it), if any.
    fn step_to(&self, from: usize, cell: usize, step: f32, diagonal: bool) -> Option<usize> {
        // A hair over, so a stair whose rise per cell is exactly the step isn't lost to
        // rounding.
        let limit = if diagonal { step * 1.42 } else { step } as f64 + 0.01;
        self.near(cell, self.h[from], limit)
    }
}

impl<'a> NavCtx<'a> {
    /// Searches prefer worn ground: a step onto a cell costs `1 - WORN_DISCOUNT * wear` of
    /// its usual length (its extra cost is unchanged, so a worn path through fire or an
    /// enemy's sight line is no safer). Without wear (`None`, or none anywhere near the
    /// trip) paths are exactly as before.
    pub fn worn(mut self, wear: Option<&'a GroundWear>) -> Self {
        self.wear = wear;
        self
    }

    /// Searches may take these links ([`NavLinks`]) besides walking.
    pub fn linked(mut self, links: Option<&'a NavLinks>) -> Self {
        self.links = links.filter(|l| l.all().next().is_some());
        self
    }

    /// Searches may take the links of these one walks ([`NavLinkKind::Door`]: doorways and
    /// stairs too narrow for the grid), not ladders or jumps: for walkers that only steer
    /// (an NPC's brain, a crowd), whose legs carry them along the link's line.
    pub fn linked_on_foot(mut self, links: Option<&'a NavLinks>) -> Self {
        self.links = links.filter(|l| l.all().any(|l| l.kind == NavLinkKind::Door));
        self.on_foot = true;
        self
    }

    /// The highest wear on a coarse lattice (every other cell) over the cells a search from
    /// `a` to `b` with `margin` would cover; 0 without a wear source.
    fn wear_peak(&self, a: (i32, i32), b: (i32, i32), margin: i32, y: f64) -> f32 {
        let Some(wear) = self.wear else {
            return 0.0;
        };
        let max = self.grid.settings.max_window;
        let (x0, z0) = (a.0.min(b.0) - margin, a.1.min(b.1) - margin);
        let x1 = (a.0.max(b.0) + margin).min(x0 + max);
        let z1 = (a.1.max(b.1) + margin).min(z0 + max);
        let mut peak = 0.0f32;
        for z in (z0..=z1).step_by(2) {
            for x in (x0..=x1).step_by(2) {
                let (cx, cz) = self.cell_center(x, z);
                peak = peak.max(wear.wear(DVec3::new(cx, y, cz)));
                if peak >= 1.0 {
                    return 1.0;
                }
            }
        }
        peak
    }
    fn cell_of(&self, p: DVec3) -> (i32, i32) {
        let c = self.grid.settings.cell as f64;
        ((p.x / c).floor() as i32, (p.z / c).floor() as i32)
    }

    fn cell_center(&self, x: i32, z: i32) -> (f64, f64) {
        let c = self.grid.settings.cell as f64;
        ((x as f64 + 0.5) * c, (z as f64 + 0.5) * c)
    }

    fn ensure_chunk(&mut self, key: (i32, i32)) {
        self.ensure_chunks(&[key]);
    }

    /// Build, side by side, every chunk within `radius` meters of any of `points` that isn't
    /// built yet, so the [`sample`](Self::sample)s and
    /// [`nearest_walkable`](Self::nearest_walkable)s that follow don't build them one after
    /// another (`tactics::choose_position` weighs up to ~100 spots around an enemy: arriving at
    /// the fortress, one look built their chunks in a row for 102 ms, round 25 on Tobias's PC).
    /// While [`warm_nav`] samples ground off the step, only chunks whose ground is in are
    /// built; the rest are asked of it (see [`ensure_chunks`](Self::ensure_chunks)).
    pub fn ensure_around(&mut self, points: impl IntoIterator<Item = DVec3>, radius: f64) {
        let mut keys = Vec::new();
        for p in points {
            self.chunks_around(p, radius, &mut keys);
        }
        self.ensure_chunks(&keys);
    }

    /// Whether ground not worked out yet is left to [`warm_nav`] rather than built when asked
    /// for (see [`ensure_chunks`](Self::ensure_chunks)).
    pub fn warming(&self) -> bool {
        self.grid.warming
    }

    /// Whether every chunk within `radius` meters of `p` is built (so asking there builds
    /// nothing).
    pub fn built_around(&self, p: DVec3, radius: f64) -> bool {
        let mut keys = Vec::new();
        self.chunks_around(p, radius, &mut keys);
        keys.iter().all(|k| self.grid.chunks.contains_key(k))
    }

    /// The chunks within `radius` meters of `p` (a square), into `keys`.
    fn chunks_around(&self, p: DVec3, radius: f64, keys: &mut Vec<(i32, i32)>) {
        let (x0, z0) = self.cell_of(p - DVec3::new(radius, 0.0, radius));
        let (x1, z1) = self.cell_of(p + DVec3::new(radius, 0.0, radius));
        for kz in z0.div_euclid(CHUNK)..=z1.div_euclid(CHUNK) {
            for kx in x0.div_euclid(CHUNK)..=x1.div_euclid(CHUNK) {
                keys.push((kx, kz));
            }
        }
    }

    /// Build every chunk in `keys` that isn't built yet. Several at once are built on their own
    /// threads (a scoped thread each, not the compute pool: a pool scope opened inside a
    /// system's task runs other systems while it waits): a search into new ground needs a
    /// window of them, and built one after another they stalled a step for 150-415 ms on
    /// Tobias's PC (round 23, `find path` arriving at the field and the plaza).
    ///
    /// While [`warm_nav`] samples ground on the async pool (in play), a chunk whose ground
    /// isn't in yet isn't built here: it goes to [`NavGrid::ground_wanted`] (in `keys` order,
    /// so the first asked is worked out first) and is built a step or so later. Sampling the
    /// ground is the slow part (12-25 ms a chunk on the VM's stand-in for a planet): arriving
    /// at a zone, the fighters' and animals' first looks and paths each built one or two on
    /// the step, 48 steps over 15 ms on the route lap (2026-11-09).
    fn ensure_chunks(&mut self, keys: &[(i32, i32)]) {
        let mut missing: Vec<(i32, i32)> = Vec::with_capacity(keys.len());
        for &key in keys {
            if self.grid.chunks.contains_key(&key) || missing.contains(&key) {
                continue;
            }
            if !self.grid.warming || self.grid.ground_ready.contains_key(&key) {
                missing.push(key);
            } else if !self.grid.ground_wanted.contains(&key)
                && self.grid.ground_wanted.len() < MAX_WANTED
            {
                self.grid.ground_wanted.push(key);
            }
        }
        missing.sort_unstable();
        if missing.is_empty() {
            return;
        }
        let below: Vec<Option<Vec<f64>>> = missing
            .iter()
            .map(|k| self.grid.ground_ready.remove(k))
            .collect();
        let lease = engine_core::tasks::background_lease(
            std::thread::available_parallelism()
                .map_or(1, |n| n.get())
                .saturating_sub(1)
                .clamp(1, 16)
                .min(missing.len()),
        );
        let threads = lease.threads();
        let built: Vec<Chunk> = if threads <= 1 {
            let mut scratch = std::mem::take(&mut self.grid.scratch);
            let built = missing
                .iter()
                .zip(below)
                .map(|(&key, below)| self.build_chunk(key, below, &mut scratch))
                .collect();
            self.grid.scratch = scratch;
            built
        } else {
            let this = &*self;
            let mut work: Vec<(_, _, Option<Chunk>)> = missing
                .iter()
                .zip(below)
                .map(|(&key, below)| (key, below, None))
                .collect();
            let per = work.len().div_ceil(threads);
            std::thread::scope(|scope| {
                for part in work.chunks_mut(per) {
                    scope.spawn(move || {
                        let mut scratch = Vec::new();
                        for (key, below, out) in part {
                            *out = Some(this.build_chunk(*key, below.take(), &mut scratch));
                        }
                    });
                }
            });
            work.into_iter()
                .map(|(_, _, c)| c.expect("every chunk built"))
                .collect()
        };
        for (key, chunk) in missing.into_iter().zip(built) {
            self.grid.chunks.insert(key, chunk);
            self.grid.chunks_built += 1;
        }
    }

    /// Work out one chunk from the world (reads only): its cells' heights and which are
    /// walkable. `below`: its ground heights when already sampled ([`warm_nav`]).
    fn build_chunk(
        &self,
        key: (i32, i32),
        below: Option<Vec<f64>>,
        scratch: &mut Vec<u32>,
    ) -> Chunk {
        let _span = tracing::info_span!("nav chunk").entered();
        let s = self.grid.settings;
        let margin = (s.agent_radius / s.cell).ceil() as i32;
        let side = CHUNK + 2 * margin;
        let (cx0, cz0) = (key.0 * CHUNK - margin, key.1 * CHUNK - margin);
        let n = (side * side) as usize;
        let ground = match below {
            Some(g) if g.len() == n => g,
            _ => {
                let _span = tracing::info_span!("nav chunk: ground").entered();
                let mut g = Vec::with_capacity(n);
                for lz in 0..side {
                    for lx in 0..side {
                        let (x, z) = self.cell_center(cx0 + lx, cz0 + lz);
                        g.push(ground_height(self.ground, x, z));
                    }
                }
                g
            }
        };
        let mut cols = vec![[0.0f64; LAYERS]; n];
        let mut counts = vec![0u8; n];
        let mut wet = vec![[false; LAYERS]; n];
        let mut deep = vec![[0.0f32; LAYERS]; n];
        let mut spans = Vec::new();
        for lz in 0..side {
            for lx in 0..side {
                let (x, z) = self.cell_center(cx0 + lx, cz0 + lz);
                let i = (lz * side + lx) as usize;
                let k = self.world.walkable_layers_over(
                    x,
                    z,
                    ground[i],
                    s.agent_height,
                    scratch,
                    &mut spans,
                    &mut cols[i],
                );
                counts[i] = k as u8;
                for l in 0..k {
                    let h = cols[i][l];
                    if let Some(w) = self.water.sample(DVec3::new(x, h, z)) {
                        wet[i][l] = w.surface_height - h > s.max_water_depth as f64;
                        deep[i][l] = (w.surface_height - h) as f32;
                    }
                }
            }
        }
        let base = cols[(margin * side + margin) as usize][0];
        let cells = (CHUNK * CHUNK) as usize;
        let mut chunk = Chunk {
            base,
            h: vec![0.0; cells * LAYERS],
            walk: vec![false; cells * LAYERS],
            lip: vec![false; cells * LAYERS],
            wade: vec![0; cells * LAYERS],
            layers: vec![0; cells],
            ground: Vec::new(),
        };
        let r2 = (s.agent_radius / s.cell).powi(2) + 0.01;
        let (step, body) = (s.max_step as f64, s.agent_height as f64);
        let mut near = Vec::new();
        for lz in 0..CHUNK {
            for lx in 0..CHUNK {
                let (sx, sz) = (lx + margin, lz + margin);
                let i = (sz * side + sx) as usize;
                let o = (lz * CHUNK + lx) as usize;
                chunk.layers[o] = counts[i];
                for l in 0..counts[i] as usize {
                    let h = cols[i][l];
                    let mut ok = !wet[i][l];
                    let mut lip = false;
                    // Not on the lip over deep water: a cell beside one that drops more than
                    // a step into deep water (a deck's, a bridge's or a quay's edge) is left
                    // out, so ways keep a body's width from the edge, not along it.
                    if ok {
                        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            let j = ((sz + dz) * side + sx + dx) as usize;
                            let floor = (0..counts[j] as usize)
                                .rev()
                                .find(|&m| cols[j][m] <= h + step);
                            if floor.is_some_and(|m| cols[j][m] < h - step && wet[j][m]) {
                                ok = false;
                                lip = true;
                                break;
                            }
                        }
                    }
                    if ok {
                        // A neighbor within the agent radius whose surface at this level (the
                        // highest under its head) rises more than a step: a wall, a box side.
                        'n: for dz in -margin..=margin {
                            for dx in -margin..=margin {
                                if (dx * dx + dz * dz) as f32 > r2 || (dx == 0 && dz == 0) {
                                    continue;
                                }
                                let j = ((sz + dz) * side + sx + dx) as usize;
                                let level = (0..counts[j] as usize)
                                    .rev()
                                    .map(|m| cols[j][m])
                                    .find(|&hj| hj <= h + body);
                                if level.is_none_or(|hj| hj > h + step) {
                                    ok = false;
                                    break 'n;
                                }
                            }
                        }
                    }
                    // Clearance: no wall, post or block side within the agent radius (the
                    // heights above are sampled a cell apart, so they miss a wall's end or a
                    // thin wall).
                    if ok {
                        let (x, z) = self.cell_center(cx0 + sx, cz0 + sz);
                        ok = !self.crowded(DVec3::new(x, h, z), &mut near);
                    }
                    chunk.h[o * LAYERS + l] = (h - base) as f32;
                    chunk.walk[o * LAYERS + l] = ok;
                    let d = deep[i][l];
                    if ok && d >= WADE_FROM_M {
                        chunk.wade[o * LAYERS + l] = (d * 100.0).round().clamp(1.0, 255.0) as u8;
                    }
                    // A lip with room for a body is somewhere to stand.
                    chunk.lip[o * LAYERS + l] = lip && {
                        let (x, z) = self.cell_center(cx0 + sx, cz0 + sz);
                        !self.crowded(DVec3::new(x, h, z), &mut near)
                    };
                }
            }
        }
        chunk.ground = ground;
        chunk
    }

    /// Whether something stands in the way of a body at `p` (its feet): an obstacle side within
    /// the agent radius that rises more than a step above its feet and whose bounds start below
    /// its head (not one it stands on, not a lintel above it). A tilted ramp counts from its
    /// lowest corner: the way under its high end is not taken, as bodies don't fit there.
    fn crowded(&self, p: DVec3, near: &mut Vec<u32>) -> bool {
        let s = self.grid.settings;
        let r = s.agent_radius as f64;
        let (step, head) = (p.y + s.max_step as f64, p.y + s.agent_height as f64);
        self.world.obstacles_near(
            DVec2::new(p.x - r, p.z - r),
            DVec2::new(p.x + r, p.z + r),
            near,
        );
        near.iter().any(|&i| {
            let o = &self.world.obstacles[i as usize];
            if o.max.y <= step || o.min.y >= head {
                return false;
            }
            let (d, out) = o.footprint_distance(p);
            if d as f64 >= r {
                return false;
            }
            // How high it rises where it is nearest, just inside its edge.
            let q = p - out.as_dvec3() * (d as f64 + 0.02);
            let Some((top, _)) = o.vertical_span(q.x, q.z) else {
                return true;
            };
            if top <= step {
                return false;
            }
            // A stair two steps up: the step between (halfway to it, half as high) carries
            // the body up, as a character's step offset does. A crate beside the feet has
            // the floor halfway to it, and crowds the cell.
            if top <= p.y + 2.0 * s.max_step as f64 && d > 0.0 {
                let m = p - out.as_dvec3() * (d as f64 * 0.5);
                let mid = self.world.stacked_height_over(
                    m.x,
                    m.z,
                    p.y - 0.3,
                    s.agent_height,
                    &mut Vec::new(),
                );
                return mid < p.y + (top - p.y) * 0.5 - 0.05;
            }
            true
        })
    }

    /// The surfaces of grid cell (`x`, `z`), building its chunk if need be.
    fn cell(&mut self, x: i32, z: i32) -> Column {
        let key = (x.div_euclid(CHUNK), z.div_euclid(CHUNK));
        let i = (z.rem_euclid(CHUNK) * CHUNK + x.rem_euclid(CHUNK)) as usize;
        if let Some(chunk) = self.grid.chunks.get(&key) {
            return chunk.column(i);
        }
        self.ensure_chunk(key);
        // Ground not worked out yet (see `ensure_chunks`) isn't walkable until it is.
        match self.grid.chunks.get(&key) {
            Some(chunk) => chunk.column(i),
            None => Column::default(),
        }
    }

    /// The surface of grid cell (`x`, `z`) someone at height `y` is on ([`Column::level`]):
    /// its height and whether it is walkable ((0, false) where none is worked out).
    fn cell_at(&mut self, x: i32, z: i32, y: f64) -> (f64, bool) {
        let c = self.cell(x, z);
        c.level(y).map_or((0.0, false), |l| (c.h[l], c.walk[l]))
    }

    /// The surface of grid cell (`x`, `z`) nearest in height to `y`.
    fn cell_near(&mut self, x: i32, z: i32, y: f64) -> (f64, bool) {
        let (h, ok, _) = self.cell_near_wet(x, z, y);
        (h, ok)
    }

    /// [`Self::cell_near`], and the water waded there (m).
    fn cell_near_wet(&mut self, x: i32, z: i32, y: f64) -> (f64, bool, f32) {
        let c = self.cell(x, z);
        c.closest(y)
            .map_or((0.0, false, 0.0), |(l, _)| (c.h[l], c.walk[l], c.wade[l]))
    }

    /// Every walkable surface over `p` (X/Z), lowest first.
    pub fn surfaces(&mut self, p: DVec3) -> Column {
        let (x, z) = self.cell_of(p);
        self.cell(x, z)
    }

    /// Like `sample`, but only from what is already built: `None` where the grid hasn't been
    /// worked out yet (so a wide scan doesn't stall a step building it all at once).
    pub fn peek(&self, p: DVec3) -> Option<(f64, bool)> {
        self.grid.peek(p)
    }

    /// Height of the surface at `p` and whether it is walkable: the surface someone at `p` is
    /// on or just above ([`Column::level`]; probe from high above for the top one).
    pub fn sample(&mut self, p: DVec3) -> (f64, bool) {
        let (x, z) = self.cell_of(p);
        self.cell_at(x, z, p.y)
    }

    /// Like [`Self::sample`], but the lip over deep water counts as somewhere to stand (the
    /// water's edge, where people fish and sit; ways keep off it).
    pub fn sample_lip(&mut self, p: DVec3) -> (f64, bool) {
        let (x, z) = self.cell_of(p);
        let c = self.cell(x, z);
        c.level(p.y)
            .map_or((0.0, false), |l| (c.h[l], c.walk[l] || c.lip[l]))
    }

    /// Is `p` on a walkable surface (within a meter of `p.y`)?
    pub fn walkable(&mut self, p: DVec3) -> bool {
        let (x, z) = self.cell_of(p);
        self.cell(x, z).walkable_near(p.y, 1.0).is_some()
    }

    /// The walkable point nearest to `p` within `radius` meters (same level), if any.
    pub fn nearest_walkable(&mut self, p: DVec3, radius: f32) -> Option<DVec3> {
        let (x, z) = self.cell_of(p);
        let r = (radius / self.grid.settings.cell).ceil() as i32;
        let mut best: Option<(i32, DVec3)> = None;
        for dz in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dz * dz;
                if d2 > r * r || best.is_some_and(|b| b.0 <= d2) {
                    continue;
                }
                let c = self.cell(x + dx, z + dz);
                if let Some(l) = c.walkable_near(p.y, 1.2) {
                    let (cx, cz) = self.cell_center(x + dx, z + dz);
                    best = Some((d2, DVec3::new(cx, c.h[l], cz)));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn window(&mut self, a: (i32, i32), b: (i32, i32), margin: i32) -> Window {
        let max = self.grid.settings.max_window;
        let x0 = a.0.min(b.0) - margin;
        let z0 = a.1.min(b.1) - margin;
        let w = (a.0.max(b.0) + margin - x0 + 1).min(max);
        let d = (a.1.max(b.1) + margin - z0 + 1).min(max);
        // Keep the start inside when clamped.
        let x0 = x0
            .max(a.0 - w + margin.min(w - 1) + 1)
            .min(a.0 - margin.min(w - 1));
        let z0 = z0
            .max(a.1 - d + margin.min(d - 1) + 1)
            .min(a.1 - margin.min(d - 1));
        let mut h = vec![f64::NAN; (w * d) as usize * LAYERS];
        let mut walk = vec![false; (w * d) as usize * LAYERS];
        let mut wade = vec![0.0f32; (w * d) as usize * LAYERS];
        let (kx0, kx1) = (x0.div_euclid(CHUNK), (x0 + w - 1).div_euclid(CHUNK));
        let (kz0, kz1) = (z0.div_euclid(CHUNK), (z0 + d - 1).div_euclid(CHUNK));
        // The start's chunk first, then the goal's: ground nobody has sampled yet is left to
        // `warm_nav` (see `ensure_chunks`), those two first. Until it is built, ground there
        // isn't walkable to the search: the path stops short (partial) and is planned again.
        // A path at the fortress built five chunks at once, 15-22 ms each (VM).
        let key = |c: (i32, i32)| (c.0.div_euclid(CHUNK), c.1.div_euclid(CHUNK));
        let mut keys: Vec<(i32, i32)> = vec![key(a), key(b)];
        keys.extend((kz0..=kz1).flat_map(|kz| (kx0..=kx1).map(move |kx| (kx, kz))));
        self.ensure_chunks(&keys);
        // Copy chunk by chunk: one map lookup per chunk, not per cell.
        for kz in kz0..=kz1 {
            for kx in kx0..=kx1 {
                let Some(chunk) = self.grid.chunks.get(&(kx, kz)) else {
                    continue;
                };
                let (cx, cz) = (kx * CHUNK, kz * CHUNK);
                for z in cz.max(z0)..(cz + CHUNK).min(z0 + d) {
                    for x in cx.max(x0)..(cx + CHUNK).min(x0 + w) {
                        let ci = ((z - cz) * CHUNK + (x - cx)) as usize;
                        let wi = ((z - z0) * w + (x - x0)) as usize;
                        for l in 0..chunk.layers[ci] as usize {
                            h[wi * LAYERS + l] = chunk.base + chunk.h[ci * LAYERS + l] as f64;
                            walk[wi * LAYERS + l] = chunk.walk[ci * LAYERS + l];
                            wade[wi * LAYERS + l] = f32::from(chunk.wade[ci * LAYERS + l]) / 100.0;
                        }
                    }
                }
            }
        }
        Window {
            x0,
            z0,
            w,
            d,
            h,
            walk,
            wade,
        }
    }

    /// Find a path from `from` to `to`. `extra_cost` returns an additional cost multiplier
    /// (0 = normal, 1 = twice as expensive, `INFINITY` = avoid) for a world point; use it for
    /// fire, danger or enemy sight lines. Waypoints (including the goal) are written to `out`.
    pub fn find_path(
        &mut self,
        from: DVec3,
        to: DVec3,
        extra_cost: &mut dyn FnMut(DVec3) -> f32,
        out: &mut Vec<DVec3>,
    ) -> PathStatus {
        self.find_path_within(from, to, extra_cost, out, usize::MAX)
    }

    /// [`find_path`](Self::find_path), giving up after `max_cells` cells searched with a
    /// partial path toward the goal, as Detour's node pool (`dtNavMeshQuery::init`'s
    /// `maxNodes`) and Unreal's `MaxSearchNodes` (2048 polygons) bound a search. For probes
    /// that only ask whether a spot is near to walk to: an unreachable spot otherwise searches
    /// the whole window (up to 34 ms on the cloud VM for one tactical pick at the fortress).
    pub fn find_path_within(
        &mut self,
        from: DVec3,
        to: DVec3,
        extra_cost: &mut dyn FnMut(DVec3) -> f32,
        out: &mut Vec<DVec3>,
        max_cells: usize,
    ) -> PathStatus {
        let _span = tracing::info_span!("find path").entered();
        match self.plan_path(from, to, extra_cost, out, max_cells) {
            PathPlan::Done(status) => status,
            PathPlan::Search(search) => {
                let wear = self.wear.map(|w| &*w.0);
                search.run(extra_cost, wear, out)
            }
        }
    }

    /// The part of [`find_path_within`](Self::find_path_within) that needs the grid: the
    /// straight-walk shortcut (its answer is in `out` at once) and the search window copied out
    /// of the chunks. The search itself ([`PathSearch::run`]) owns what it reads, so it can run
    /// beside the frame (`brain`'s paths, engine-design/fixed-step-beside-frame.md) or here.
    pub(crate) fn plan_path(
        &mut self,
        from: DVec3,
        to: DVec3,
        extra_cost: &mut dyn FnMut(DVec3) -> f32,
        out: &mut Vec<DVec3>,
        max_cells: usize,
    ) -> PathPlan {
        out.clear();
        let s = self.grid.settings;
        let start = self.cell_of(from);
        let goal = self.cell_of(to);
        // Worn ground anywhere the search could go: it may be worth a detour, so search.
        let peak = self.wear_peak(start, goal, 24, from.y);
        let worn = peak > WORN_MIN;
        // Most trips in open ground are a straight walk: skip the search for those.
        if !worn && let Some(h) = self.straight_walk(from, to, extra_cost) {
            out.push(DVec3::new(to.x, h, to.z));
            return PathPlan::Done(PathStatus::Complete);
        }
        let win = self.window(start, goal, 24);
        // The ground under the start not worked out yet (see `ensure_chunks`): nowhere to go
        // for now. Partial with no path, so a walker stands and plans again (Failed would
        // send it straight at the goal through whatever is in the way).
        let home = (start.0.div_euclid(CHUNK), start.1.div_euclid(CHUNK));
        if !self.grid.chunks.contains_key(&home) {
            return PathPlan::Done(PathStatus::Partial);
        }
        let Some(start_cell) = win.idx(start.0, start.1) else {
            return PathPlan::Done(PathStatus::Failed);
        };
        let mut si = win.nearest(start_cell, from.y);
        if !win.walk[si] || (win.h[si] - from.y).abs() > 1.2 {
            // Standing next to a wall (inside the clearance margin): start from the nearest
            // walkable cell on the same level, one a step from its feet before one on top of
            // the barrel or crate it stands beside (it can't get up there).
            let mut best: Option<(i32, usize)> = None;
            for dz in -4..=4 {
                for dx in -4..=4 {
                    if let Some(c) = win.idx(start.0 + dx, start.1 + dz)
                        && let Some(i) = win.near(c, from.y, 1.2)
                    {
                        let off_level = (win.h[i] - from.y).abs() > s.max_step as f64;
                        let d2 = dx * dx + dz * dz + if off_level { 100 } else { 0 };
                        if best.is_none_or(|b| d2 < b.0) {
                            best = Some((d2, i));
                        }
                    }
                }
            }
            match best {
                Some((_, i)) => si = i,
                None => return PathPlan::Done(PathStatus::Failed),
            }
        }
        let goal_in = (
            goal.0.clamp(win.x0, win.x0 + win.w - 1),
            goal.1.clamp(win.z0, win.z0 + win.d - 1),
        );
        let clamped = goal_in != goal;
        let gi = win.nearest(win.idx(goal_in.0, goal_in.1).unwrap(), to.y);
        let links = self.window_links(&win);
        PathPlan::Search(PathSearch {
            settings: s,
            win,
            to,
            si,
            gi,
            clamped,
            worn,
            peak,
            max_cells,
            links,
        })
    }

    /// The links ([`NavLinks`]) with both ends on walkable surfaces in `win`, as node pairs
    /// with their cost (both ways for a two-way link), sorted by the node they leave from.
    fn window_links(&self, win: &Window) -> Vec<WindowLink> {
        let Some(links) = self.links else {
            return Vec::new();
        };
        let node = |p: DVec3| {
            let (x, z) = self.cell_of(p);
            win.near(win.idx(x, z)?, p.y, 1.2)
        };
        let mut out = Vec::new();
        for l in links.all() {
            if self.on_foot && l.kind != NavLinkKind::Door {
                continue;
            }
            let (Some(a), Some(b)) = (node(l.a), node(l.b)) else {
                continue;
            };
            let cost = l.a.distance(l.b) as f32 + l.cost.max(0.0);
            out.push(WindowLink {
                from: a as u32,
                to: b as u32,
                cost,
                a: l.a,
                b: l.b,
            });
            if l.both_ways {
                out.push(WindowLink {
                    from: b as u32,
                    to: a as u32,
                    cost,
                    a: l.b,
                    b: l.a,
                });
            }
        }
        out.sort_by_key(|e| e.from);
        out
    }

    /// If one can walk straight from `from` to `to` over free cells (walkable, connected, no
    /// extra cost, with clearance either side), the height of the goal cell.
    fn straight_walk(
        &mut self,
        from: DVec3,
        to: DVec3,
        extra_cost: &mut dyn FnMut(DVec3) -> f32,
    ) -> Option<f64> {
        let s = self.grid.settings;
        let (a, b) = (self.cell_of(from), self.cell_of(to));
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let n = dx.abs().max(dz.abs()) * 2;
        if n > s.max_window {
            return None;
        }
        // The chunks along the line; a line over ground not worked out yet isn't walked (the
        // search after it stops short there, see `window`).
        let key = |c: (i32, i32)| (c.0.div_euclid(CHUNK), c.1.div_euclid(CHUNK));
        let mut keys = vec![key(a), key(b)];
        for k in 0..=n.max(1) {
            let t = k as f32 / n.max(1) as f32;
            let x = (a.0 as f32 + 0.5 + dx as f32 * t).floor() as i32;
            let z = (a.1 as f32 + 0.5 + dz as f32 * t).floor() as i32;
            for c in [(x - 1, z - 1), (x + 1, z + 1)] {
                if keys.last() != Some(&key(c)) {
                    keys.push(key(c));
                }
            }
        }
        self.ensure_chunks(&keys);
        if keys.iter().any(|k| !self.grid.chunks.contains_key(k)) {
            return None;
        }
        let (h0, ok) = self.cell_near(a.0, a.1, from.y);
        if !ok || (h0 - from.y).abs() > 1.2 {
            return None;
        }
        let len = ((dx * dx + dz * dz) as f32).sqrt().max(1e-3);
        let (px, pz) = (-(dz as f32) / len, dx as f32 / len);
        let mut prev = (a, h0);
        for k in 1..=n.max(1) {
            let t = k as f32 / n.max(1) as f32;
            for off in [-0.35f32, 0.35, 0.0] {
                let x = (a.0 as f32 + 0.5 + dx as f32 * t + px * off).floor() as i32;
                let z = (a.1 as f32 + 0.5 + dz as f32 * t + pz * off).floor() as i32;
                // The surface at the walker's level: a deck overhead or a cellar below is
                // another way. Through water it searches: a bridge may be worth the walk.
                let (h, ok, wade) = self.cell_near_wet(x, z, prev.1);
                if !ok || wade > 0.0 {
                    return None;
                }
                if off == 0.0 && (x, z) != prev.0 {
                    let diagonal = x != prev.0.0 && z != prev.0.1;
                    let limit = if diagonal {
                        s.max_step * 1.42
                    } else {
                        s.max_step
                    } as f64;
                    if (h - prev.1).abs() > limit {
                        return None;
                    }
                    let (cx, cz) = self.cell_center(x, z);
                    if extra_cost(DVec3::new(cx, h, cz)) != 0.0 {
                        return None;
                    }
                    prev = ((x, z), h);
                }
            }
        }
        (prev.0 == b && (to.y - prev.1).abs() < 1.0).then_some(prev.1)
    }
}

/// What [`NavCtx::plan_path`] decided: answered already (in its `out`), or a search to run.
pub(crate) enum PathPlan {
    Done(PathStatus),
    Search(PathSearch),
}

/// A path search over a window copied out of the grid ([`NavCtx::plan_path`]): it owns
/// everything it reads, so it can run off the main thread.
pub(crate) struct PathSearch {
    settings: NavSettings,
    win: Window,
    to: DVec3,
    /// Start and goal cells in the window (the goal clamped into it).
    si: usize,
    gi: usize,
    clamped: bool,
    /// Worn ground in reach (and the most worn), see [`NavCtx::wear_peak`].
    worn: bool,
    peak: f32,
    max_cells: usize,
    /// Links in the window, sorted by the node they leave from.
    links: Vec<WindowLink>,
}

/// A [`NavLink`] one way between two window nodes.
struct WindowLink {
    from: u32,
    to: u32,
    /// Its length plus its extra cost, meters.
    cost: f32,
    /// Where it starts and ends.
    a: DVec3,
    b: DVec3,
}

impl PathSearch {
    /// The window's world bounds (X/Z min and max corners).
    pub(crate) fn bounds(&self) -> (DVec2, DVec2) {
        let c = self.settings.cell as f64;
        let w = &self.win;
        (
            DVec2::new(w.x0 as f64 * c, w.z0 as f64 * c),
            DVec2::new((w.x0 + w.w) as f64 * c, (w.z0 + w.d) as f64 * c),
        )
    }

    /// Search the window (A*, then string pulling), writing waypoints to `out`. `extra_cost`
    /// and `wear` are those of [`NavCtx::find_path_within`].
    pub(crate) fn run(
        self,
        extra_cost: &mut dyn FnMut(DVec3) -> f32,
        wear: Option<&dyn engine_world::WearQuery>,
        out: &mut Vec<DVec3>,
    ) -> PathStatus {
        let PathSearch {
            settings: s,
            win,
            to,
            si,
            gi,
            clamped,
            worn,
            peak,
            max_cells,
            links,
        } = self;
        out.clear();
        let center = |node: usize| {
            let (x, z) = win.xz(node);
            cell_center(&s, x + win.x0, z + win.z0)
        };
        let n = (win.w * win.d) as usize * LAYERS;
        let mut g = vec![f32::INFINITY; n];
        let mut parent = vec![u32::MAX; n];
        let mut closed = vec![false; n];
        let mut extra = vec![f32::NAN; n];
        let mut open = BinaryHeap::new();
        // What a step onto each surface costs per meter before its extra cost: 1, or less on
        // worn ground.
        let mut tread = if worn { vec![f32::NAN; n] } else { Vec::new() };
        let wear = wear.filter(|_| worn);
        // Wading costs more by the water's depth (see `WADE_PER_M`).
        let mut tread_at = |i: usize| -> f32 {
            let wet = WADE_PER_M * win.wade[i];
            let Some(wear) = wear else {
                return 1.0 + wet;
            };
            if tread[i].is_nan() {
                let (cx, cz) = center(i);
                tread[i] = 1.0 - WORN_DISCOUNT * wear.wear(DVec3::new(cx, win.h[i], cz));
            }
            tread[i] + wet
        };
        // The cheapest a meter can be (the coarse peak can miss a cell's true top, so allow
        // a little more): keeps the estimate from overshooting, so worn detours are found.
        let floor = if worn {
            1.0 - WORN_DISCOUNT * (peak * 1.25).min(1.0)
        } else {
            1.0
        };
        let (gx, gz) = win.xz(gi);
        let gy = win.h[gi];
        // Distance across plus the climb (every step pays its climb), so of two floors over
        // the goal the search goes for the goal's own.
        let heuristic = |i: usize| {
            let (x, z) = win.xz(i);
            let (dx, dz) = ((x - gx).abs() as f32, (z - gz).abs() as f32);
            let dy = if gy.is_nan() {
                0.0
            } else {
                (win.h[i] - gy).abs() as f32
            };
            ((dx.max(dz) + 0.4142 * dx.min(dz)) * s.cell + dy) * floor
        };
        let mut cost_of = |j: usize, extra: &mut [f32]| -> f32 {
            if extra[j].is_nan() {
                let (cx, cz) = center(j);
                extra[j] = extra_cost(DVec3::new(cx, win.h[j], cz)).max(0.0);
            }
            extra[j]
        };
        g[si] = 0.0;
        open.push(Open {
            f: heuristic(si),
            idx: si as u32,
        });
        let mut best = (heuristic(si), si);
        let mut reached = false;
        let mut searched = 0usize;
        const N8: [(i32, i32); 8] = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ];
        while let Some(Open { idx, .. }) = open.pop() {
            let i = idx as usize;
            if closed[i] {
                continue;
            }
            closed[i] = true;
            let hcur = heuristic(i);
            if hcur < best.0 {
                best = (hcur, i);
            }
            if i == gi {
                reached = true;
                break;
            }
            searched += 1;
            if searched >= max_cells {
                break;
            }
            let (x, z) = win.xz(i);
            for (dx, dz) in N8 {
                let (nx, nz) = (x + dx, z + dz);
                if nx < 0 || nz < 0 || nx >= win.w || nz >= win.d {
                    continue;
                }
                let diagonal = dx != 0 && dz != 0;
                let Some(j) = win.step_to(i, (nz * win.w + nx) as usize, s.max_step, diagonal)
                else {
                    continue;
                };
                if closed[j] {
                    continue;
                }
                if diagonal {
                    let a = (z * win.w + nx) as usize;
                    let b = (nz * win.w + x) as usize;
                    if win.step_to(i, a, s.max_step, false).is_none()
                        || win.step_to(i, b, s.max_step, false).is_none()
                    {
                        continue;
                    }
                }
                let e = cost_of(j, &mut extra);
                if !e.is_finite() {
                    continue;
                }
                let step = if diagonal {
                    std::f32::consts::SQRT_2
                } else {
                    1.0
                } * s.cell;
                let climb = (win.h[j] - win.h[i]).abs() as f32;
                let cost = g[i] + (step + climb) * (tread_at(j) + e);
                if cost < g[j] {
                    g[j] = cost;
                    parent[j] = i as u32;
                    open.push(Open {
                        f: cost + heuristic(j),
                        idx: j as u32,
                    });
                }
            }
            // Ladders and jumps from here.
            let first = links.partition_point(|l| (l.from as usize) < i);
            for l in links[first..].iter().take_while(|l| l.from as usize == i) {
                let (j, len) = (l.to as usize, l.cost);
                if closed[j] {
                    continue;
                }
                let e = cost_of(j, &mut extra);
                if !e.is_finite() {
                    continue;
                }
                let cost = g[i] + len * (tread_at(j) + e);
                if cost < g[j] {
                    g[j] = cost;
                    parent[j] = i as u32;
                    open.push(Open {
                        f: cost + heuristic(j),
                        idx: j as u32,
                    });
                }
            }
        }
        let end = if reached { gi } else { best.1 };
        // Walk back.
        let mut cells = Vec::new();
        let mut c = end;
        while c != si {
            cells.push(c);
            c = parent[c] as usize;
            if c == u32::MAX as usize {
                return PathStatus::Failed;
            }
        }
        cells.push(si);
        cells.reverse();
        // String pulling: skip waypoints while a straight walk stays on connected surfaces.
        let to_world = |i: usize| {
            let (cx, cz) = center(i);
            DVec3::new(cx, win.h[i], cz)
        };
        // The link the step into `cells[k]` takes, if it isn't a walk to a neighbor.
        let link_into = |k: usize| -> Option<&WindowLink> {
            if k == 0 || k >= cells.len() {
                return None;
            }
            let (a, b) = (cells[k - 1] as u32, cells[k] as u32);
            let first = links.partition_point(|l| l.from < a);
            links[first..]
                .iter()
                .take_while(|l| l.from == a)
                .find(|l| l.to == b)
        };
        // Shortcuts may not cross cells that cost more than the cells the path used, nor
        // wade deeper (a shortcut off a bridge's end across the ford below).
        let mut path_cost = 0.0f32;
        let mut path_wade = 0.0f32;
        for &c in &cells {
            if extra[c].is_finite() {
                path_cost = path_cost.max(extra[c]);
            }
            path_wade = path_wade.max(win.wade[c]);
        }
        let mut anchor = 0;
        let mut k = 1;
        while k < cells.len() {
            if k + 1 < cells.len()
                && link_into(k).is_none()
                && link_into(k + 1).is_none()
                && straight(&win, cells[anchor], cells[k + 1], s.max_step, &mut |i| {
                    win.wade[i] <= path_wade + 0.05 && cost_of(i, &mut extra) <= path_cost + 0.05
                })
                // On worn ground a shortcut must also cost no more than the path it skips
                // (or string pulling would cut the worn path's bends off).
                && (!worn || {
                    let (a, b) = (cells[anchor], cells[k + 1]);
                    let line = line_cost(&s, &win, a, b, &mut |i| {
                        tread_at(i) + cost_of(i, &mut extra)
                    });
                    line <= (g[b] - g[a]) * 1.02 + 0.05
                })
            {
                k += 1;
                continue;
            }
            // A link's ends go exactly where the link puts them (the agent following the
            // path finds the link by them).
            out.push(if let Some(l) = link_into(k + 1) {
                l.a
            } else if let Some(l) = link_into(k) {
                l.b
            } else {
                to_world(cells[k])
            });
            anchor = k;
            k += 1;
        }
        if reached && !clamped {
            // Finish at the exact goal when it's on the goal cell's level.
            let last = to_world(gi);
            if (to.y - last.y).abs() < 1.0 {
                if let Some(l) = out.last_mut() {
                    *l = DVec3::new(to.x, last.y, to.z);
                } else {
                    out.push(DVec3::new(to.x, last.y, to.z));
                }
            }
        }
        if reached && !clamped {
            return PathStatus::Complete;
        }
        // A goal just inside a wall's clearance (a cover spot, a mate lying by a wall): the
        // path ends on the nearest free cell, and the last step goes on to the goal itself.
        let last = to_world(end);
        let short = DVec2::new(to.x - last.x, to.z - last.z).length();
        if !clamped && short <= 1.0 && (to.y - last.y).abs() < 0.5 {
            out.push(DVec3::new(to.x, last.y, to.z));
            return PathStatus::Complete;
        }
        PathStatus::Partial
    }
}

fn cell_center(s: &NavSettings, x: i32, z: i32) -> (f64, f64) {
    let c = s.cell as f64;
    ((x as f64 + 0.5) * c, (z as f64 + 0.5) * c)
}

/// What walking straight between window nodes `a` and `b` costs, with `per_m` the cost per
/// meter of a surface (sampled along the center line, climbs left out).
fn line_cost(
    s: &NavSettings,
    win: &Window,
    a: usize,
    b: usize,
    per_m: &mut dyn FnMut(usize) -> f32,
) -> f32 {
    let ((ax, az), (bx, bz)) = (win.xz(a), win.xz(b));
    let (dx, dz) = (bx - ax, bz - az);
    let n = dx.abs().max(dz.abs()) * 2;
    if n == 0 {
        return 0.0;
    }
    let len = ((dx * dx + dz * dz) as f32).sqrt() * s.cell;
    let mut sum = 0.0;
    for k in 1..=n {
        let t = (k as f32 - 0.5) / n as f32;
        let x = (ax as f32 + 0.5 + dx as f32 * t).floor() as i32;
        let z = (az as f32 + 0.5 + dz as f32 * t).floor() as i32;
        let y = win.h[a] + (win.h[b] - win.h[a]) * t as f64;
        sum += per_m(win.nearest((z * win.w + x) as usize, y));
    }
    len * sum / n as f32
}

/// Can one walk straight between window nodes `a` and `b` (every crossed surface walkable and
/// a step from the previous one, ending on `b` itself and not on a floor above or below it)?
fn straight(
    win: &Window,
    a: usize,
    b: usize,
    step: f32,
    allowed: &mut dyn FnMut(usize) -> bool,
) -> bool {
    let ((ax, az), (bx, bz)) = (win.xz(a), win.xz(b));
    let (dx, dz) = (bx - ax, bz - az);
    let n = dx.abs().max(dz.abs()) * 2;
    if n == 0 {
        return a == b;
    }
    let mut prev = a;
    for k in 1..=n {
        let t = k as f32 / n as f32;
        // Sample at the center line and half a cell to either side (clearance).
        for off in [-0.35f32, 0.0, 0.35] {
            let len = ((dx * dx + dz * dz) as f32).sqrt();
            let (px, pz) = (-(dz as f32) / len * off, dx as f32 / len * off);
            let x = (ax as f32 + 0.5 + dx as f32 * t + px).floor() as i32;
            let z = (az as f32 + 0.5 + dz as f32 * t + pz).floor() as i32;
            if x < 0 || z < 0 || x >= win.w || z >= win.d {
                return false;
            }
            let cell = (z * win.w + x) as usize;
            if off == 0.0 {
                let j = if cell == prev / LAYERS {
                    prev
                } else {
                    match win.step_to(prev, cell, step, true) {
                        Some(j) => j,
                        None => return false,
                    }
                };
                if !allowed(j) {
                    return false;
                }
                prev = j;
            } else {
                let j = win.nearest(cell, win.h[prev]);
                if !win.walk[j] || !allowed(j) {
                    return false;
                }
            }
        }
    }
    prev == b
}

impl TacticalWorld {
    /// [`TacticalWorld::stacked_height`] with a caller-owned scratch buffer.
    pub fn stacked_height_scratch(
        &self,
        x: f64,
        z: f64,
        body_height: f32,
        ground: &Ground,
        scratch: &mut Vec<u32>,
    ) -> (f64, f64) {
        let g = ground_height(ground, x, z);
        (self.stacked_height_over(x, z, g, body_height, scratch), g)
    }

    /// The surfaces a body of `body_height` can stand on in the column at X/Z over ground
    /// height `g`, lowest first, into `out` (returns how many, at least one): the ground or
    /// what it would stand on there ([`Self::stacked_height_over`]), then the top of each solid
    /// above with a body's height of room under it, raised past what overlaps a body standing
    /// on it. Recast's layered heightfield from the analytic obstacles: the floors of a house,
    /// a bridge over a road. `spans`: scratch.
    #[allow(clippy::too_many_arguments)]
    pub fn walkable_layers_over(
        &self,
        x: f64,
        z: f64,
        g: f64,
        body_height: f32,
        scratch: &mut Vec<u32>,
        spans: &mut Vec<(f64, f64)>,
        out: &mut [f64; LAYERS],
    ) -> usize {
        let body = body_height as f64;
        self.obstacles_near(DVec2::new(x, z), DVec2::new(x, z), scratch);
        spans.clear();
        spans.extend(
            scratch
                .iter()
                .filter_map(|&i| self.obstacles[i as usize].vertical_span(x, z)),
        );
        // Raised past whatever a body standing at `h` would be inside (as
        // `stacked_height_over`, so the first surface is the one it finds).
        let raise = |mut h: f64| {
            for _ in 0..4 {
                let mut raised = false;
                for &(top, bottom) in spans.iter() {
                    if top > h + 0.01 && bottom < h + body {
                        h = top;
                        raised = true;
                    }
                }
                if !raised {
                    break;
                }
            }
            h
        };
        let mut h = raise(g);
        out[0] = h;
        let mut n = 1;
        while n < LAYERS {
            // The next solid above: the one whose underside is lowest.
            let Some(top) = spans
                .iter()
                .filter(|s| s.0 > h + 0.01 && s.1 >= h + body - 0.01)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|s| s.0)
            else {
                break;
            };
            h = raise(top);
            out[n] = h;
            n += 1;
        }
        n
    }

    /// [`Self::stacked_height_scratch`] over a ground height already sampled.
    pub fn stacked_height_over(
        &self,
        x: f64,
        z: f64,
        g: f64,
        body_height: f32,
        scratch: &mut Vec<u32>,
    ) -> f64 {
        let mut h = g;
        self.obstacles_near(DVec2::new(x, z), DVec2::new(x, z), scratch);
        for _ in 0..4 {
            let mut raised = false;
            for &i in scratch.iter() {
                if let Some((top, bottom)) = self.obstacles[i as usize].vertical_span(x, z)
                    && top > h + 0.01
                    && bottom < h + body_height as f64
                {
                    h = top;
                    raised = true;
                }
            }
            if !raised {
                break;
            }
        }
        h
    }
}

/// The ground's height at X/Z, from above (0 where there is no ground).
fn ground_height(ground: &Ground, x: f64, z: f64) -> f64 {
    ground.height(DVec3::new(x, 1.0e6, z)).unwrap_or(0.0)
}

/// Path following state for one agent (managed by the NPC systems).
#[derive(Component, Debug, Clone, Default)]
pub struct NavAgent {
    /// Waypoints still ahead.
    pub path: Vec<DVec3>,
    /// The goal the path was planned for.
    pub goal: Option<DVec3>,
    pub status: Option<PathStatus>,
    /// Local time (NPC clock) of the last plan.
    pub planned_at: f64,
}

impl NavAgent {
    /// The next waypoint, dropping ones already reached.
    pub fn next_waypoint(&mut self, at: DVec3, reach: f64) -> Option<DVec3> {
        while let Some(&p) = self.path.first() {
            let flat = DVec2::new(p.x - at.x, p.z - at.z).length();
            if flat <= reach && self.path.len() > 1 {
                self.path.remove(0);
            } else {
                return Some(p);
            }
        }
        None
    }

    /// Forget the current path.
    pub fn clear(&mut self) {
        self.path.clear();
        self.goal = None;
        self.status = None;
    }
}

/// How far round an awake NPC the grid is worked out ahead of need, in chunks (a chunk is
/// 16 m at the default cell): its own search for spots and the ring round its enemy.
const WARM_CHUNKS: i32 = 3;
/// Chunks whose ground is worked out off the main thread at once.
const WARM_JOBS: usize = 4;
/// Most chunks whose ground is in finished a step, and the time after which no more are
/// started that step (a chunk's obstacles and clearance take 0.3-1 ms).
const FINISH_PER_STEP: usize = 4;
const FINISH_BUDGET_SECS: f64 = 0.002;

/// Who [`warm_nav`] works the grid out round: awake fighters and animals.
type WarmFor = (
    Or<(With<crate::agent::Npc>, With<crate::wildlife::Animal>)>,
    Without<crate::rest::Resting>,
);

/// Works out the walkable grid round awake NPCs and animals ahead of need, nearest first, so their first
/// look round a new place (spots, high ground, a route) doesn't build a dozen chunks in a
/// single step. The ground under a chunk (the slow part on real terrain) is sampled on the
/// async pool and the chunk finished here a step or more later; without a pool, one chunk is
/// built a step.
#[allow(clippy::too_many_arguments)]
pub(crate) fn warm_nav(
    mut grid: ResMut<NavGrid>,
    world: Res<TacticalWorld>,
    ground: Res<Ground>,
    water: Res<Water>,
    agents: Query<(&Transform, Has<crate::wildlife::Animal>), WarmFor>,
    config: Option<Res<EngineConfig>>,
    time: Res<Time>,
) {
    if ground.is_changed() {
        grid.ground_jobs.clear();
        grid.ground_ready.clear();
    }
    // Collect what the pool has finished.
    let done: Vec<(i32, i32)> = grid
        .ground_jobs
        .iter()
        .filter(|(_, job)| job.lock().is_ok_and(|j| j.is_some()))
        .map(|(&k, _)| k)
        .collect();
    for key in done {
        if let Some(job) = grid.ground_jobs.remove(&key)
            && let Some(g) = job.lock().ok().and_then(|mut j| j.take())
        {
            grid.ground_ready.insert(key, g);
        }
    }
    // On the pool a chunk's ground comes in when its worker is done, which varies run to run:
    // tests and plain headless runs build it here, a chunk a step, the same every run.
    let pool = AsyncComputeTaskPool::try_get().filter(|_| off_the_step(config.as_deref(), &time));
    grid.warming = pool.is_some();
    let mut ctx = grid.ctx(&world, &ground, &water);
    // Finish chunks whose ground is ready (their obstacles and clearance are quick): those
    // asked for first, then those an awake NPC is near (ground kept from chunks an obstacle
    // change dropped elsewhere waits until something needs it). One a step without a pool
    // (the same every run); in play a few, while the step's budget lasts, so ground asked for
    // by a dozen fighters waking at once is walkable within a few steps.
    let homes: Vec<(i32, i32)> = agents
        .iter()
        .map(|(t, _)| {
            let (x, z) = ctx.cell_of(t.translation);
            (x.div_euclid(CHUNK), z.div_euclid(CHUNK))
        })
        .collect();
    let near_one = |key: &(i32, i32)| {
        homes.iter().any(|h| {
            let (dx, dz) = (key.0 - h.0, key.1 - h.1);
            dx * dx + dz * dz <= WARM_CHUNKS * WARM_CHUNKS
        })
    };
    // Chunks a look left for later are done once their ground is in, and leave the list.
    let wanted_keys = std::mem::take(&mut ctx.grid.ground_wanted);
    ctx.grid.ground_wanted = wanted_keys
        .into_iter()
        .filter(|k| !ctx.grid.chunks.contains_key(k))
        .collect();
    let started = std::time::Instant::now();
    let finish = if pool.is_some() { FINISH_PER_STEP } else { 1 };
    for _ in 0..finish {
        if pool.is_some() && started.elapsed().as_secs_f64() > FINISH_BUDGET_SECS {
            break;
        }
        let ready = ctx
            .grid
            .ground_wanted
            .iter()
            .copied()
            .find(|k| ctx.grid.ground_ready.contains_key(k));
        // (The lowest key, not the map's first: which chunk is built first decides paths.)
        let near_ready = || ctx.grid.ground_ready.keys().copied().filter(near_one).min();
        let Some(key) = ready.or_else(near_ready) else {
            break;
        };
        ctx.grid.ground_wanted.retain(|k| *k != key);
        if ctx.grid.chunks.contains_key(&key) {
            ctx.grid.ground_ready.remove(&key);
        } else {
            ctx.ensure_chunk(key);
        }
    }
    let room = if pool.is_some() {
        WARM_JOBS.saturating_sub(ctx.grid.ground_jobs.len())
    } else {
        1
    };
    if room == 0 {
        return;
    }
    let mut wanted: Vec<(i32, (i32, i32))> = Vec::new();
    // What a look asked for first, then the ground round awake NPCs, nearest first. An
    // animal wanders and flees close by: only the chunks next to its own, after the
    // fighters' nearest (a herd waking beside a fight mustn't hold up the fighters' ground).
    for &key in &ctx.grid.ground_wanted {
        if !ctx.grid.ground_jobs.contains_key(&key) && !ctx.grid.ground_ready.contains_key(&key) {
            wanted.push((-1, key));
        }
    }
    for (t, animal) in &agents {
        let (x, z) = ctx.cell_of(t.translation);
        let (kx, kz) = (x.div_euclid(CHUNK), z.div_euclid(CHUNK));
        let (reach, after) = if animal { (1, 2) } else { (WARM_CHUNKS, 0) };
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let d2 = dx * dx + dz * dz + after;
                let key = (kx + dx, kz + dz);
                if d2 - after > reach * reach
                    || ctx.grid.chunks.contains_key(&key)
                    || ctx.grid.ground_jobs.contains_key(&key)
                    || ctx.grid.ground_ready.contains_key(&key)
                {
                    continue;
                }
                match wanted.iter_mut().find(|w| w.1 == key) {
                    Some(w) => w.0 = w.0.min(d2),
                    None => wanted.push((d2, key)),
                }
            }
        }
    }
    wanted.sort_unstable();
    let Some(pool) = pool else {
        if let Some(&(_, key)) = wanted.first() {
            ctx.ensure_chunk(key);
        }
        return;
    };
    let s = ctx.grid.settings;
    let margin = (s.agent_radius / s.cell).ceil() as i32;
    let side = CHUNK + 2 * margin;
    for &(_, key) in wanted.iter().take(room) {
        let job: GroundJob = Arc::new(Mutex::new(None));
        let out = job.clone();
        let ground = ground.clone();
        let (cx0, cz0) = (key.0 * CHUNK - margin, key.1 * CHUNK - margin);
        let cell = s.cell as f64;
        pool.spawn(async move {
            let mut g = Vec::with_capacity((side * side) as usize);
            for lz in 0..side {
                for lx in 0..side {
                    let x = ((cx0 + lx) as f64 + 0.5) * cell;
                    let z = ((cz0 + lz) as f64 + 0.5) * cell;
                    g.push(ground_height(&ground, x, z));
                }
            }
            if let Ok(mut out) = out.lock() {
                *out = Some(g);
            }
        })
        .detach();
        ctx.grid.ground_jobs.insert(key, job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_model::{Obstacle, ObstacleShape};
    use bevy_platform::collections::HashSet;
    use engine_world::{WaterQuery, WaterSample, WearQuery};
    use std::sync::Arc;

    fn wall(i: u32, center: DVec3, half: Vec3, rot: Quat) -> Obstacle {
        Obstacle::new(
            Entity::from_raw_u32(i).unwrap(),
            center,
            rot,
            ObstacleShape::Box { half },
        )
    }

    fn path_len(from: DVec3, path: &[DVec3]) -> f64 {
        let mut p = from;
        let mut len = 0.0;
        for &q in path {
            len += p.distance(q);
            p = q;
        }
        len
    }

    #[test]
    fn while_warming_no_unsampled_chunk_is_built_on_the_step() {
        let (ground, water) = (Ground::default(), Water::default());
        let world = TacticalWorld::from_obstacles(Vec::new(), &ground);
        let mut grid = NavGrid {
            warming: true,
            ..NavGrid::default()
        };
        let mut ctx = grid.ctx(&world, &ground, &water);
        // Four spots in the middles of four chunks along x.
        let size = CHUNK as f64 * ctx.grid.settings.cell as f64;
        let spots = [0.5, 3.5, 6.5, 9.5].map(|k| DVec3::new(k * size, 0.0, 0.5 * size));
        ctx.ensure_around(spots, 0.1);
        assert!(ctx.grid.chunks.is_empty(), "no ground sampled on the step");
        let key = |p: DVec3| {
            let (x, z) = ctx.cell_of(p);
            (x.div_euclid(CHUNK), z.div_euclid(CHUNK))
        };
        let keys = spots.map(key);
        assert_eq!(
            ctx.grid.ground_wanted,
            keys.to_vec(),
            "all asked of warm_nav, first asked first"
        );
        // Asking there doesn't build it either: it isn't walkable until worked out.
        assert_eq!(ctx.sample(spots[2]), (0.0, false));
        assert!(ctx.grid.chunks.is_empty());
        assert_eq!(ctx.grid.ground_wanted.len(), 4, "asked once");
        // Ground worked out off the step makes a chunk cheap: the next look builds it.
        let margin = (ctx.grid.settings.agent_radius / ctx.grid.settings.cell).ceil() as i32;
        let side = (CHUNK + 2 * margin) as usize;
        ctx.grid
            .ground_ready
            .insert(keys[0], vec![0.0; side * side]);
        ctx.ensure_around(spots, 0.1);
        assert_eq!(ctx.grid.chunks.len(), 1);
        assert!(ctx.built_around(spots[0], 0.1) && !ctx.built_around(spots[1], 0.1));
        assert!(ctx.sample(spots[0]).1, "open ground, walkable once built");
        // Without warming (tests, tools) everything asked for is built at once.
        ctx.grid.warming = false;
        ctx.ensure_around(spots, 0.1);
        assert!(spots.iter().all(|&p| ctx.built_around(p, 0.1)));
    }

    #[test]
    fn while_warming_a_far_path_waits_for_its_ground_ends_first() {
        let (ground, water) = (Ground::default(), Water::default());
        let world = TacticalWorld::from_obstacles(Vec::new(), &ground);
        let mut grid = NavGrid {
            warming: true,
            ..NavGrid::default()
        };
        let mut ctx = grid.ctx(&world, &ground, &water);
        // Three chunks apart along x (within a search's window), on open ground nobody has
        // sampled.
        let size = CHUNK as f64 * ctx.grid.settings.cell as f64;
        let (from, to) = (
            DVec3::new(0.5 * size, 0.0, 0.5 * size),
            DVec3::new(3.5 * size, 0.0, 0.5 * size),
        );
        let mut path = Vec::new();
        let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
        assert_ne!(status, PathStatus::Complete, "{path:?}");
        assert!(ctx.grid.chunks.is_empty(), "no ground sampled on the step");
        let key = |p: DVec3| {
            let (x, z) = ctx.cell_of(p);
            (x.div_euclid(CHUNK), z.div_euclid(CHUNK))
        };
        assert_eq!(
            ctx.grid.ground_wanted[..2],
            [key(from), key(to)],
            "the start's and the goal's ground asked for first"
        );
        // Once the ground between is worked out, the same trip is a straight walk.
        let margin = (ctx.grid.settings.agent_radius / ctx.grid.settings.cell).ceil() as i32;
        let side = (CHUNK + 2 * margin) as usize;
        for key in std::mem::take(&mut ctx.grid.ground_wanted) {
            ctx.grid.ground_ready.insert(key, vec![0.0; side * side]);
        }
        for _ in 0..4 {
            if ctx.find_path(from, to, &mut |_| 0.0, &mut path) == PathStatus::Complete {
                break;
            }
            for key in std::mem::take(&mut ctx.grid.ground_wanted) {
                ctx.grid.ground_ready.insert(key, vec![0.0; side * side]);
            }
        }
        assert_eq!(
            ctx.find_path(from, to, &mut |_| 0.0, &mut path),
            PathStatus::Complete
        );
    }

    #[test]
    fn a_chunk_an_obstacle_change_drops_rebuilds_from_its_kept_ground() {
        let ground = Ground::default();
        let water = Water::default();
        let w = |i| {
            wall(
                i,
                DVec3::new(4.0, 1.0, 4.0),
                Vec3::new(1.5, 1.0, 0.3),
                Quat::IDENTITY,
            )
        };
        let mut world = TacticalWorld::from_obstacles(vec![w(1)], &ground);
        let mut grid = NavGrid::default();
        let p = DVec3::new(4.0, 0.0, 6.0);
        let before = grid.ctx(&world, &ground, &water).sample(p);
        // The wall moves: the chunk is dropped, its ground kept for the rebuild.
        let moved = wall(
            1,
            DVec3::new(4.0, 1.0, 6.0),
            Vec3::new(1.5, 1.0, 0.3),
            Quat::IDENTITY,
        );
        let replaced = [Entity::from_raw_u32(1).unwrap()].into_iter().collect();
        world.update(&replaced, vec![moved], &[], &ground);
        let mut ctx = grid.ctx(&world, &ground, &water);
        assert!(ctx.grid.chunks.is_empty());
        assert_eq!(ctx.grid.ground_ready.len(), 1);
        let after = ctx.sample(p);
        assert_ne!(before, after, "the moved wall now stands there");
        assert!(ctx.grid.ground_ready.is_empty(), "used by the rebuild");
        // A change to the ground far off keeps what is kept here.
        let far = (DVec2::new(200.0, 200.0), DVec2::new(208.0, 208.0));
        world.update(&HashSet::default(), Vec::new(), &[far], &ground);
        world.update(&replaced, vec![w(1)], &[], &ground);
        let mut ctx = grid.ctx(&world, &ground, &water);
        assert_eq!(
            ctx.grid.ground_ready.len(),
            1,
            "kept: the ground changed elsewhere"
        );
        let _ = ctx.sample(p);
        // A change to the ground itself keeps nothing.
        let region = (DVec2::new(0.0, 0.0), DVec2::new(8.0, 8.0));
        world.update(&HashSet::default(), Vec::new(), &[region], &ground);
        let ctx = grid.ctx(&world, &ground, &water);
        assert!(ctx.grid.chunks.is_empty());
        assert!(ctx.grid.ground_ready.is_empty());
    }

    #[test]
    fn chunks_built_together_match_chunks_built_one_by_one() {
        // Walls across several chunks, so clearance and heights differ chunk to chunk.
        let walls = (0..6)
            .map(|i| {
                wall(
                    i + 1,
                    DVec3::new(i as f64 * 13.0 - 30.0, 1.0, (i % 3) as f64 * 9.0 - 9.0),
                    Vec3::new(3.0, 1.0 + i as f32 * 0.3, 0.4),
                    Quat::from_rotation_y(i as f32 * 0.5),
                )
            })
            .collect();
        let world = TacticalWorld::from_obstacles(walls, &Ground::default());
        let (ground, water) = (Ground::default(), Water::default());
        let keys: Vec<(i32, i32)> = (-3..3).flat_map(|z| (-3..3).map(move |x| (x, z))).collect();
        let mut together = NavGrid::default();
        together.ctx(&world, &ground, &water).ensure_chunks(&keys);
        let mut alone = NavGrid::default();
        let mut ctx = alone.ctx(&world, &ground, &water);
        for &key in &keys {
            ctx.ensure_chunk(key);
        }
        assert_eq!(together.chunks_built, keys.len() as u64);
        for key in &keys {
            let (a, b) = (&together.chunks[key], &alone.chunks[key]);
            assert_eq!(a.base, b.base, "{key:?}");
            assert_eq!(a.h, b.h, "{key:?}");
            assert_eq!(a.walk, b.walk, "{key:?}");
        }
        assert!(together.chunks.values().any(|c| c.walk.iter().any(|w| !w)));
    }

    #[test]
    fn ground_around_spots_is_built_before_they_are_sampled() {
        let world = TacticalWorld::from_obstacles(Vec::new(), &Ground::default());
        let (ground, water) = (Ground::default(), Water::default());
        let mut grid = NavGrid::default();
        let mut ctx = grid.ctx(&world, &ground, &water);
        let span = CHUNK as f64 * ctx.grid.settings.cell as f64;
        // Spots in three chunks, one beside a chunk edge (its reach crosses into the next).
        let spots = [
            DVec3::new(span * 0.5, 0.0, span * 0.5),
            DVec3::new(span * 2.5, 0.0, span * 0.5),
            DVec3::new(span - 0.5, 0.0, span * 4.5),
        ];
        ctx.ensure_around(spots, 1.5);
        let built = ctx.grid.chunks_built;
        assert_eq!(built, 4);
        for p in spots {
            ctx.sample(p);
            ctx.nearest_walkable(p, 1.2);
        }
        assert_eq!(
            ctx.grid.chunks_built, built,
            "nothing left to build one by one"
        );
    }

    #[test]
    fn a_search_run_on_another_thread_answers_as_one_run_here() {
        // A wall, a fire and a worn trail: every part of the search has something to read.
        let world = TacticalWorld::from_obstacles(
            vec![wall(
                1,
                DVec3::new(0.0, 2.0, 0.0),
                Vec3::new(6.0, 2.0, 0.3),
                Quat::IDENTITY,
            )],
            &Ground::default(),
        );
        let fire = |p: DVec3| {
            if (p.x - 8.0).abs() < 2.0 && p.z.abs() < 2.0 {
                f32::INFINITY
            } else {
                0.0
            }
        };
        let wear = GroundWear(Arc::new(Trail(vec![
            DVec3::new(-12.0, 0.0, -6.0),
            DVec3::new(-9.0, 0.0, 0.0),
            DVec3::new(-12.0, 0.0, 6.0),
        ])));
        let (ground, water) = (Ground::default(), Water::default());
        let pairs = [
            (DVec3::new(0.0, 0.0, -5.0), DVec3::new(0.0, 0.0, 5.0)),
            (DVec3::new(-12.0, 0.0, -8.0), DVec3::new(-12.0, 0.0, 8.0)),
            (DVec3::new(4.0, 0.0, -4.0), DVec3::new(11.0, 0.0, 3.0)),
            (DVec3::new(-3.0, 0.0, 0.2), DVec3::new(3.0, 0.0, -0.2)),
        ];
        let mut searched = 0;
        for (from, to) in pairs {
            let mut here_grid = NavGrid::default();
            let mut here = Vec::new();
            let status = here_grid
                .ctx(&world, &ground, &water)
                .worn(Some(&wear))
                .find_path(from, to, &mut { fire }, &mut here);
            let mut grid = NavGrid::default();
            let mut ctx = grid.ctx(&world, &ground, &water).worn(Some(&wear));
            let mut there = Vec::new();
            let there_status = match ctx.plan_path(from, to, &mut { fire }, &mut there, usize::MAX)
            {
                PathPlan::Done(s) => s,
                PathPlan::Search(search) => {
                    searched += 1;
                    let wear = wear.0.clone();
                    let (s, path) = std::thread::spawn(move || {
                        let mut path = Vec::new();
                        let s = search.run(&mut { fire }, Some(&*wear), &mut path);
                        (s, path)
                    })
                    .join()
                    .unwrap();
                    there = path;
                    s
                }
            };
            assert_eq!(status, there_status, "{from} -> {to}");
            assert_eq!(here, there, "{from} -> {to}");
        }
        assert!(searched >= 3, "only {searched} pairs needed a search");
    }

    #[test]
    fn paths_go_around_a_wall() {
        let world = TacticalWorld::from_obstacles(
            vec![wall(
                1,
                DVec3::new(0.0, 2.0, 0.0),
                Vec3::new(6.0, 2.0, 0.3),
                Quat::IDENTITY,
            )],
            &Ground::default(),
        );
        let mut grid = NavGrid::default();
        let (ground, water) = (Ground::default(), Water::default());
        let mut ctx = grid.ctx(&world, &ground, &water);
        let mut path = Vec::new();
        let from = DVec3::new(0.0, 0.0, -5.0);
        let to = DVec3::new(0.0, 0.0, 5.0);
        let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
        assert_eq!(status, PathStatus::Complete);
        let len = path_len(from, &path);
        assert!(len > 13.0 && len < 18.0, "{len} {path:?}");
        assert!(path.last().unwrap().distance(to) < 0.01);
        // Every waypoint is off the wall.
        for p in &path {
            assert!(p.x.abs() > 6.0 || p.z.abs() > 0.5, "{p}");
        }
    }

    #[test]
    fn paths_climb_a_ramp_onto_a_platform() {
        let angle = 0.35f32;
        let ramp_len = 1.5 / angle.sin();
        let world = TacticalWorld::from_obstacles(
            vec![
                wall(
                    1,
                    DVec3::new(0.0, 0.75, 0.0),
                    Vec3::new(3.0, 0.75, 3.0),
                    Quat::IDENTITY,
                ),
                wall(
                    2,
                    DVec3::new(
                        0.0,
                        0.75 - 0.1,
                        3.0 + ramp_len as f64 * 0.5 * angle.cos() as f64,
                    ),
                    Vec3::new(1.0, 0.1, ramp_len * 0.5),
                    Quat::from_rotation_x(angle),
                ),
            ],
            &Ground::default(),
        );
        let mut grid = NavGrid::default();
        let (ground, water) = (Ground::default(), Water::default());
        let mut ctx = grid.ctx(&world, &ground, &water);
        let mut path = Vec::new();
        // From behind the platform to its top: must go around and up the ramp (+Z side).
        let from = DVec3::new(0.0, 0.0, -6.0);
        let to = DVec3::new(0.0, 1.5, 0.0);
        let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
        assert_eq!(status, PathStatus::Complete, "{path:?}");
        assert!((path.last().unwrap().y - 1.5).abs() < 0.05);
        assert!(
            path.iter().any(|p| p.z > 3.5 && p.y < 1.4),
            "path should use the ramp: {path:?}"
        );
    }

    #[test]
    fn a_path_starts_on_the_ground_beside_a_barrel() {
        // Pressed against a barrel by a wall's end (inside the clearance margin): the nearest
        // free cell is the barrel's top, a meter up, but the way out is along the ground.
        let barrel = Obstacle::new(
            Entity::from_raw_u32(2).unwrap(),
            DVec3::new(1.8, 0.5, 11.2),
            Quat::IDENTITY,
            ObstacleShape::Cylinder {
                radius: 0.32,
                half_height: 0.5,
            },
        );
        let world = TacticalWorld::from_obstacles(
            vec![
                wall(
                    1,
                    DVec3::new(0.0, 0.55, 10.5),
                    Vec3::new(1.6, 0.55, 0.25),
                    Quat::IDENTITY,
                ),
                barrel,
            ],
            &Ground::default(),
        );
        let mut grid = NavGrid::default();
        let (ground, water) = (Ground::default(), Water::default());
        let mut ctx = grid.ctx(&world, &ground, &water);
        let mut path = Vec::new();
        let from = DVec3::new(1.67, 0.0, 11.99);
        let to = DVec3::new(-10.0, 0.0, -3.8);
        let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
        assert_eq!(status, PathStatus::Complete, "{path:?}");
        assert!(path.iter().all(|p| p.y < 0.2), "{path:?}");
    }

    #[test]
    fn costs_steer_paths_around_fire() {
        let world = TacticalWorld::from_obstacles(Vec::new(), &Ground::default());
        let mut grid = NavGrid::default();
        let (ground, water) = (Ground::default(), Water::default());
        let mut ctx = grid.ctx(&world, &ground, &water);
        let mut path = Vec::new();
        let from = DVec3::new(-8.0, 0.0, 0.0);
        let to = DVec3::new(8.0, 0.0, 0.0);
        let fire = |p: DVec3| {
            if p.x.abs() < 3.0 && p.z.abs() < 3.0 {
                f32::INFINITY
            } else {
                0.0
            }
        };
        let status = ctx.find_path(from, to, &mut { fire }, &mut path);
        assert_eq!(status, PathStatus::Complete);
        let mut prev = from;
        for &p in &path {
            for k in 0..=10 {
                let q = prev.lerp(p, k as f64 / 10.0);
                assert!(
                    !(q.x.abs() < 2.9 && q.z.abs() < 2.9),
                    "walks through fire at {q}"
                );
            }
            prev = p;
        }
    }

    struct Lake;
    impl WaterQuery for Lake {
        fn sample(&self, p: DVec3) -> Option<WaterSample> {
            (p.x.abs() < 4.0 && p.z.abs() < 20.0).then_some(WaterSample {
                surface_height: 2.0,
                depth: 2.0,
                velocity: Vec3::ZERO,
                normal: Vec3::Y,
            })
        }
    }

    #[test]
    fn deep_water_is_not_walkable_and_partial_paths_get_close() {
        let world = TacticalWorld::from_obstacles(Vec::new(), &Ground::default());
        let mut grid = NavGrid::default();
        let ground = Ground::default();
        let water = Water(Arc::new(Lake));
        let mut ctx = grid.ctx(&world, &ground, &water);
        assert!(!ctx.walkable(DVec3::new(0.0, 0.0, 0.0)));
        let mut path = Vec::new();
        let status = ctx.find_path(
            DVec3::new(-10.0, 0.0, 0.0),
            DVec3::new(0.0, 0.0, 0.0),
            &mut |_| 0.0,
            &mut path,
        );
        assert_eq!(status, PathStatus::Partial);
        let end = *path.last().unwrap();
        assert!(end.x > -5.0 && end.x < -4.0, "{end}");
    }

    #[test]
    fn a_capped_search_gives_up_with_a_partial_path_toward_the_goal() {
        let world = TacticalWorld::from_obstacles(Vec::new(), &Ground::default());
        let mut grid = NavGrid::default();
        let ground = Ground::default();
        let water = Water(Arc::new(Lake));
        let mut ctx = grid.ctx(&world, &ground, &water);
        // Across the lake's south end: the walk goes round it, so it needs a search.
        let (from, to) = (DVec3::new(-10.0, 0.0, -15.0), DVec3::new(10.0, 0.0, -15.0));
        let mut path = Vec::new();
        assert_eq!(
            ctx.find_path_within(from, to, &mut |_| 0.0, &mut path, usize::MAX),
            PathStatus::Complete
        );
        let status = ctx.find_path_within(from, to, &mut |_| 0.0, &mut path, 10);
        assert_eq!(status, PathStatus::Partial);
        let end = *path.last().unwrap();
        assert!(end.distance(to) < from.distance(to), "{end}");
        // The middle of the lake can't be reached; a capped probe stops early all the same.
        let mid = DVec3::new(0.0, 0.0, 0.0);
        let status = ctx.find_path_within(from, mid, &mut |_| 0.0, &mut path, 200);
        assert_eq!(status, PathStatus::Partial);
    }

    /// Wear 1 within half a meter of a polyline, fading out by 1.2 m.
    struct Trail(Vec<DVec3>);
    impl WearQuery for Trail {
        fn wear(&self, p: DVec3) -> f32 {
            let q = DVec2::new(p.x, p.z);
            let mut d = f64::INFINITY;
            for s in self.0.windows(2) {
                let (a, b) = (DVec2::new(s[0].x, s[0].z), DVec2::new(s[1].x, s[1].z));
                let t = ((q - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                d = d.min(q.distance(a + (b - a) * t));
            }
            (1.0 - (d as f32 - 0.5) / 0.7).clamp(0.0, 1.0)
        }
    }

    /// The share of a path's length on ground worn at least `at`.
    fn share_worn(from: DVec3, path: &[DVec3], wear: &GroundWear, at: f32) -> f64 {
        let (mut on, mut all) = (0.0, 0.0);
        let mut prev = from;
        for &p in path {
            let n = (prev.distance(p) / 0.25).ceil().max(1.0) as usize;
            for k in 0..n {
                let q = prev.lerp(p, (k as f64 + 0.5) / n as f64);
                let l = prev.distance(p) / n as f64;
                all += l;
                if wear.wear(q) >= at {
                    on += l;
                }
            }
            prev = p;
        }
        on / all.max(1e-9)
    }

    #[test]
    fn a_worn_path_bends_a_route_onto_it() {
        let world = TacticalWorld::from_obstacles(Vec::new(), &Ground::default());
        let mut grid = NavGrid::default();
        let (ground, water) = (Ground::default(), Water::default());
        let from = DVec3::new(-15.0, 0.0, 0.0);
        let to = DVec3::new(15.0, 0.0, 0.0);
        // A path worn out to the side and back: 1.24x and 1.41x the straight walk.
        for out in [7.0, 10.0] {
            let trail = vec![
                from,
                DVec3::new(-10.0, 0.0, out),
                DVec3::new(10.0, 0.0, out),
                to,
            ];
            let trail_len = path_len(from, &trail[1..]);
            let ratio = trail_len / from.distance(to);
            let wear = GroundWear(Arc::new(Trail(trail)));
            let mut ctx = grid.ctx(&world, &ground, &water).worn(Some(&wear));
            let mut path = Vec::new();
            let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
            assert_eq!(status, PathStatus::Complete);
            let len = path_len(from, &path);
            let on = share_worn(from, &path, &wear, 0.5);
            assert!(
                path.iter().any(|p| p.z > out - 1.0),
                "{ratio:.2}x: the route keeps off the worn path: {path:?}"
            );
            assert!(
                on > 0.9 && (len / trail_len - 1.0).abs() < 0.06,
                "{ratio:.2}x: {:.0}% of the {len:.1} m route is on the {trail_len:.1} m path: \
                 {path:?}",
                on * 100.0
            );
        }
        // Worn ground straight across the way changes nothing: still a straight walk.
        let across = GroundWear(Arc::new(Trail(vec![
            DVec3::new(0.0, 0.0, -10.0),
            DVec3::new(0.0, 0.0, 10.0),
        ])));
        let mut ctx = grid.ctx(&world, &ground, &water).worn(Some(&across));
        let mut path = Vec::new();
        ctx.find_path(from, to, &mut |_| 0.0, &mut path);
        assert!(path_len(from, &path) < 30.2, "{path:?}");
    }

    #[test]
    fn without_wear_routes_are_unchanged() {
        struct Untouched;
        impl WearQuery for Untouched {
            fn wear(&self, _p: DVec3) -> f32 {
                0.0
            }
        }
        let world = TacticalWorld::from_obstacles(
            vec![wall(
                1,
                DVec3::new(0.0, 2.0, 0.0),
                Vec3::new(6.0, 2.0, 0.3),
                Quat::IDENTITY,
            )],
            &Ground::default(),
        );
        let (ground, water) = (Ground::default(), Water::default());
        let default = GroundWear::default();
        let untouched = GroundWear(Arc::new(Untouched));
        let trips = [
            (DVec3::new(0.0, 0.0, -5.0), DVec3::new(0.0, 0.0, 5.0)),
            (DVec3::new(-9.0, 0.0, -3.0), DVec3::new(8.0, 0.0, 4.0)),
            (DVec3::new(-20.0, 0.0, 2.0), DVec3::new(20.0, 0.0, 9.0)),
            (DVec3::new(3.0, 0.0, 1.0), DVec3::new(-3.0, 0.0, -1.5)),
        ];
        let fire = |p: DVec3| {
            if (p.x - 8.0).abs() < 2.0 && p.z.abs() < 3.0 {
                f32::INFINITY
            } else if p.z > 4.0 {
                0.7
            } else {
                0.0
            }
        };
        for (from, to) in trips {
            let mut runs = Vec::new();
            for wear in [None, Some(&default), Some(&untouched)] {
                let mut grid = NavGrid::default();
                let mut ctx = grid.ctx(&world, &ground, &water).worn(wear);
                let mut path = Vec::new();
                let status = ctx.find_path(from, to, &mut { fire }, &mut path);
                runs.push((status, path));
            }
            assert_eq!(runs[0], runs[1], "{from} -> {to}");
            assert_eq!(runs[0], runs[2], "{from} -> {to}");
        }
    }

    /// A small wear map that walkers tread: each walk adds wear along its line and the rest
    /// heals a little (a stand-in for terrain's, which this crate can't use).
    #[derive(Clone)]
    struct Field {
        wear: Vec<f32>,
    }
    const FIELD_W: i32 = 100;
    const FIELD_D: i32 = 80;
    impl Field {
        fn index(p: DVec3) -> Option<usize> {
            let (x, z) = (
                ((p.x + 25.0) / 0.5).floor() as i32,
                ((p.z + 20.0) / 0.5).floor() as i32,
            );
            (x >= 0 && z >= 0 && x < FIELD_W && z < FIELD_D).then_some((z * FIELD_W + x) as usize)
        }
        fn tread(&mut self, from: DVec3, path: &[DVec3]) {
            for w in &mut self.wear {
                *w *= 0.99;
            }
            let mut prev = from;
            let mut hit = std::collections::HashSet::new();
            for &p in path {
                let n = (prev.distance(p) / 0.2).ceil().max(1.0) as usize;
                for k in 0..=n {
                    if let Some(i) = Self::index(prev.lerp(p, k as f64 / n as f64)) {
                        hit.insert(i);
                    }
                }
                prev = p;
            }
            for i in hit {
                self.wear[i] = (self.wear[i] + 0.12).min(1.0);
            }
        }
    }
    impl WearQuery for Field {
        fn wear(&self, p: DVec3) -> f32 {
            Self::index(p).map_or(0.0, |i| self.wear[i])
        }
    }

    /// Walkers cross a field between two loose crowds of start and end points; returns how
    /// wide the band of worn ground (wear > 0.5) is across the middle, and its peak.
    fn walk_the_field(prefer_worn: bool) -> (f64, f32) {
        let world = TacticalWorld::from_obstacles(Vec::new(), &Ground::default());
        let (ground, water) = (Ground::default(), Water::default());
        let mut grid = NavGrid::default();
        let mut field = Field {
            wear: vec![0.0; (FIELD_W * FIELD_D) as usize],
        };
        let mut seed = 0x2545_F491_u32;
        let mut rand = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f64 / u32::MAX as f64
        };
        // A walk every few seconds for a quarter of an hour, alternating ways.
        for k in 0..240 {
            let mut end = |x: f64| {
                let (a, r) = (rand() * std::f64::consts::TAU, 5.0 * rand().sqrt());
                DVec3::new(x + a.cos() * r, 0.0, a.sin() * r)
            };
            let (mut from, mut to) = (end(-16.0), end(16.0));
            if k % 2 == 1 {
                std::mem::swap(&mut from, &mut to);
            }
            let wear = GroundWear(Arc::new(field.clone()));
            let mut ctx = grid
                .ctx(&world, &ground, &water)
                .worn(prefer_worn.then_some(&wear));
            let mut path = Vec::new();
            ctx.find_path(from, to, &mut |_| 0.0, &mut path);
            field.tread(from, &path);
        }
        // Across the middle of the field.
        let across: Vec<f32> = (0..FIELD_D)
            .map(|z| {
                let zm = z as f64 * 0.5 - 20.0 + 0.25;
                (-4..=4)
                    .map(|dx| field.wear(DVec3::new(dx as f64 * 0.5, 0.0, zm)))
                    .sum::<f32>()
                    / 9.0
            })
            .collect();
        let worn = across.iter().filter(|w| **w > 0.5).count() as f64 * 0.5;
        (worn, across.iter().cloned().fold(0.0, f32::max))
    }

    #[test]
    fn walkers_wear_a_path_that_draws_them_onto_it() {
        let (band, peak) = walk_the_field(true);
        let (spread, flat) = walk_the_field(false);
        // Taking the worn line, they wear one narrow path deep; walking straight, they wear
        // the field over a wide strip and nowhere deeply.
        assert!(
            peak > 0.8 && band > 0.0 && band <= 3.0,
            "preferring worn ground: band {band} m wide, peak {peak}"
        );
        assert!(
            flat < peak - 0.2 || spread > band * 2.0,
            "walking straight: band {spread} m, peak {flat} (vs {band} m, {peak})"
        );
    }

    /// A stream along z: its bed 0.6 m down between |x| 3, rising to the banks at |x| 4.5, the
    /// water 0.55 m deep in the middle.
    struct Stream;
    impl engine_world::GroundQuery for Stream {
        fn sample(&self, p: DVec3) -> Option<engine_world::GroundSample> {
            let x = p.x.abs();
            let height = if x < 3.0 {
                -0.6
            } else if x < 4.5 {
                -0.6 * (4.5 - x) / 1.5
            } else {
                0.0
            };
            Some(engine_world::GroundSample {
                height,
                normal: Vec3::Y,
                surface: Default::default(),
            })
        }
    }
    impl WaterQuery for Stream {
        fn sample(&self, p: DVec3) -> Option<WaterSample> {
            (p.x.abs() < 4.5).then_some(WaterSample {
                surface_height: -0.05,
                depth: 0.55,
                velocity: Vec3::ZERO,
                normal: Vec3::Y,
            })
        }
    }

    /// Where a path crosses x = 0: its z and height.
    fn crossing(from: DVec3, path: &[DVec3]) -> Option<(f64, f64)> {
        let mut p = from;
        for &q in path {
            if (p.x < 0.0) != (q.x < 0.0) {
                let t = -p.x / (q.x - p.x);
                return Some((p.z + (q.z - p.z) * t, p.y + (q.y - p.y) * t));
            }
            p = q;
        }
        None
    }

    #[test]
    fn a_ford_is_waded_when_the_bridge_is_far_and_the_bridge_taken_when_it_is_near() {
        let ground = Ground(Arc::new(Stream));
        let water = Water(Arc::new(Stream));
        let (from, to) = (DVec3::new(-10.0, 0.0, 0.0), DVec3::new(10.0, 0.0, 0.0));
        for (bridge_z, wades) in [(40.0, true), (6.0, false)] {
            // A plank bridge, its deck a step up off either bank.
            let deck = wall(
                1,
                DVec3::new(0.0, 0.1, bridge_z),
                Vec3::new(5.75, 0.1, 1.0),
                Quat::IDENTITY,
            );
            let world = TacticalWorld::from_obstacles(vec![deck], &ground);
            let mut grid = NavGrid::default();
            let mut ctx = grid.ctx(&world, &ground, &water);
            let mid = ctx.surfaces(DVec3::new(0.0, 0.0, 0.0));
            assert!(
                mid.n >= 1 && mid.walk[0] && (mid.wade[0] - 0.55).abs() < 0.05,
                "the ford is waded: {mid:?}"
            );
            assert_eq!(ctx.surfaces(DVec3::new(-8.0, 0.0, 0.0)).wade[0], 0.0);
            let mut path = Vec::new();
            let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
            assert_eq!(status, PathStatus::Complete, "bridge at {bridge_z}");
            let (z, y) = crossing(from, &path).expect("crosses");
            if wades {
                assert!(z.abs() < 3.0, "waded across near the line: {path:?} ({y})");
                assert!(path_len(from, &path) < 24.0);
            } else {
                assert!(
                    (z - bridge_z).abs() < 1.0 && y > 0.1,
                    "over the bridge: {path:?}"
                );
            }
        }
    }
}
