//! Wild flora: the generator's plant kinds growing through the wilds, each in the countries
//! and places it lives in ([`Species`]): ferns in patches under the trees, mushrooms in
//! troops and rings, flowers in drifts along the verges, palms and cacti in the south.
//!
//! The land is laid out in square cells round the camera; each cell decides, from its key
//! alone, what stands where (so it is the same every visit). A few individuals of each kind
//! are grown once ([`WildFlora::variants`]) and drawn many times as instance rows, at full
//! detail near the camera and light further off.
//!
//! Tall kinds (trees, palms, great cacti) have a grid of their own, of cells four times as
//! wide laid out to [`WildFlora::far_reach_m`]: they are the skyline of open country, so
//! they stand far beyond where the flowers stop, a few thousand triangles each from there.
//!
//! Climbers ([`Pattern::Trunks`]) stand in no cell: they grow up the trunks of the trees in
//! reach, each tree deciding from where it stands whether it carries one and of which kind.
//! A climber is drawn by itself, leaning as its tree leans and as wide as its trunk.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use engine_assets::{Assets, Handle};
use engine_core::diagnostics::Metrics;
use engine_core::math::Rng;
use engine_core::prelude::*;
use engine_core::tasks::AsyncComputeTaskPool;
use engine_render::{
    Camera, InstanceRow, MaxDrawDistance, Mesh, MeshInstances, MeshRenderer, NoMeshLod,
    NoVirtualGeometry, StandardMaterial,
};
use engine_world::{
    Biome, BiomeMap, ForestCover, Ground, Scalability, SurfaceId, SurfaceMaterials, Water,
    WorldShift,
};

use super::alien::AlienWorld;
use super::genome::{Form, Genome};
use super::library::{self, Pattern, Species};
use crate::far_woods::KeepClear;
use crate::growth::{
    GrowthMaterials, PARTS, PlantParts, Skeleton, Support, glow_material, grow_meshes,
};
use crate::plant::EcologyRegion;
use crate::scenery_tree::SceneryTree;
use crate::species::PlantLibrary;
use crate::visuals::{camera_position, plant_pose};

/// How wild flora is grown.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WildFlora {
    pub enabled: bool,
    /// Side of a cell, meters.
    pub cell_m: f32,
    /// Plants are drawn within this of the camera (small kinds less far), meters.
    pub reach_m: f32,
    /// Plants nearer than this are drawn at full detail, meters.
    pub near_m: f32,
    /// Plants nearer than this are drawn at middling detail, lightest beyond, meters.
    pub mid_m: f32,
    /// Tall kinds (trees, palms, great cacti) are laid out in cells four times as wide, out
    /// to this far in open country (down to 0.4 of it in a wood, whose own trees hide them;
    /// no further than 400 m without [`Self::far_impostors`]): they stand on the skyline,
    /// not only round the walker.
    pub far_reach_m: f32,
    /// Tall kinds at the far level stand one entity each, not as rows of one mesh, so the
    /// renderer draws each as an impostor (one baked quad) once it is small on screen: a
    /// few thousand triangles less for every tree far off. Off: rows, always meshes.
    pub far_impostors: bool,
    /// More or fewer plants everywhere (1: each kind's own density). The game's quality
    /// setting thins them further below High ([`quality_of`]).
    pub density: f32,
    /// Individuals grown of each kind.
    pub variants: u32,
    /// Grow this world's alien flora instead of Earth's.
    pub alien: Option<AlienWorld>,
    /// Most cells being laid out, and plants being grown, at once.
    pub cells_per_frame: u32,
    /// Lay out and grow on the async task pool.
    pub background: bool,
    /// Circles left to others (a hand-made valley's own ground), world X/Z.
    pub keep_clear: Vec<KeepClear>,
    /// Kinds this world does without, by name.
    pub without: Vec<String>,
}

impl Default for WildFlora {
    fn default() -> Self {
        Self {
            enabled: true,
            cell_m: 16.0,
            reach_m: 64.0,
            near_m: 6.0,
            mid_m: 20.0,
            far_reach_m: 800.0,
            far_impostors: true,
            density: 1.0,
            variants: 3,
            alien: None,
            cells_per_frame: 6,
            background: true,
            keep_clear: Vec::new(),
            without: Vec::new(),
        }
    }
}

/// A plant standing in a cell.
#[derive(Debug, Clone, Copy)]
struct Placed {
    /// Its kind and which individual of it: `kind * variants + variant`.
    slot: u32,
    /// From the state's origin when it was laid out.
    offset: DVec3,
    yaw: f32,
    scale: f32,
    tint: f32,
}

/// Levels of detail an individual is grown at: near, middle distance, far.
const LODS: usize = 3;
const LOD_DETAIL: [f32; LODS] = [0.8, 0.35, 0.14];
/// Tall kinds are seen whole from much further off: their levels switch further out
/// ([`lod_of`]) and the last is lighter still.
const TALL_DETAIL: [f32; LODS] = [0.8, 0.16, 0.04];
/// A far tree's leaves against a near one's: see [`bake`].
const FAR_CROWN_SHADE: f32 = 0.62;

/// One grown individual: its parts at each level of detail.
struct Baked {
    lods: [[Option<Handle<Mesh>>; PARTS]; LODS],
}

type Slot<T> = Arc<Mutex<Option<T>>>;

/// A cell being laid out: the origin it is laid out from, and where its plants land.
type PendingCell = (DVec3, Slot<Vec<Placed>>);

/// One grid of cells: those laid out, those being laid out, and the camera's cell when they
/// were last streamed.
#[derive(Default)]
struct Layer {
    cells: HashMap<(i64, i64), Vec<Placed>>,
    pending: HashMap<(i64, i64), PendingCell>,
    seen: Option<(i64, i64)>,
}

/// The wild flora in place: cells by key (keyed from `origin`, moved by world shifts).
#[derive(Resource, Default)]
pub struct FloraState {
    origin: DVec3,
    kinds: Arc<Vec<Species>>,
    /// The small plants' cells, and the tall kinds' wider ones.
    layers: [Layer; 2],
    baked: HashMap<u32, Baked>,
    baking: HashMap<u32, Slot<[PlantParts; LODS]>>,
    /// The entity drawing one part of one individual at one level of detail.
    drawn: HashMap<(u32, u8, u8), Entity>,
    /// Tall plants drawn far off one by one ([`WildFlora::far_impostors`]): by layer cell
    /// and place in it, the individual and its parts' entities.
    alone: HashMap<(i64, i64, u32), (u32, Vec<Entity>)>,
    materials: Option<GrowthMaterials>,
    glow: HashMap<u32, Handle<StandardMaterial>>,
    /// Where rows were last rebuilt.
    rebuilt_at: Option<DVec3>,
    dirty: bool,
    /// Plants and triangles drawn after the last rebuild (near plants at full detail).
    pub plants: usize,
    pub triangles: usize,
    /// Plants and triangles at each level of detail: near, middle, far.
    pub by_lod: [(usize, usize); LODS],
    /// Plants and triangles drawn of each kind at each level of detail.
    pub by_kind: HashMap<(u32, u8), (usize, usize)>,
    /// Tall plants standing far off as entities of their own after the last rebuild, and
    /// those of them far enough to be drawn as impostors (counted as 4 triangles each).
    pub far_alone: usize,
    pub far_cards: usize,
    /// Climbers up tree trunks after the last rebuild.
    pub climbers: usize,
    /// The climber each tree carries: its individual, level of detail and drawn parts.
    climbing: HashMap<Entity, (u32, u8, Vec<Entity>)>,
    tris: HashMap<u32, [usize; LODS]>,
    /// Frames until the rows are rebuilt for trees that just arrived (they get their place in
    /// the world a frame after they are planted).
    new_trees: u8,
    /// The quality setting's share of the density and of the reach it was all grown at.
    quality: Option<(f32, f32)>,
    /// The triangles drawn when the cost line was last logged.
    logged: usize,
}

impl FloraState {
    /// Cells being laid out and plants being grown (foliage loading waits on them).
    pub fn building(&self) -> usize {
        self.layers.iter().map(|l| l.pending.len()).sum::<usize>() + self.baking.len()
    }

    /// What is drawn and what it costs, in one line: the plants and triangles at each level
    /// of detail, then the kinds with the most triangles, heaviest first.
    pub fn cost_line(&self) -> String {
        let mut kinds: HashMap<u32, usize> = HashMap::new();
        for (&(kind, _), &(_, triangles)) in &self.by_kind {
            *kinds.entry(kind).or_default() += triangles;
        }
        let mut kinds: Vec<(u32, usize)> = kinds.into_iter().collect();
        kinds.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let k = |n: usize| format!("{:.0}k", n as f64 / 1000.0);
        let mut line = format!(
            "wild flora: {} plants ({} climbers, {} far ones as impostors), {} triangles (near {}, middle {}, far {})",
            self.plants,
            self.climbers,
            self.far_cards,
            k(self.triangles),
            k(self.by_lod[0].1),
            k(self.by_lod[1].1),
            k(self.by_lod[2].1),
        );
        for (i, (kind, triangles)) in kinds.into_iter().take(6).enumerate() {
            let name = self
                .kinds
                .get(kind as usize)
                .map(|s| s.genome.name.as_str());
            line.push_str(if i == 0 { "; " } else { ", " });
            line.push_str(&format!("{} {}", name.unwrap_or("?"), k(triangles)));
        }
        line
    }

    /// Kinds standing somewhere in the laid-out cells.
    pub fn kinds_placed(&self, variants: u32) -> Vec<String> {
        let mut seen: Vec<u32> = self
            .layers
            .iter()
            .flat_map(|l| l.cells.values())
            .flatten()
            .map(|p| p.slot / variants.max(1))
            .collect();
        seen.sort_unstable();
        seen.dedup();
        seen.into_iter()
            .filter_map(|k| self.kinds.get(k as usize).map(|s| s.genome.name.clone()))
            .collect()
    }
}

/// The share of [`WildFlora::density`] and of [`WildFlora::reach_m`] the game's quality
/// setting leaves: all of both at High, 0.6 of the plants out to 48 m at Medium, 0.35 of them
/// out to 32 m at Low. Ultra grows what High does: more plants further off is not what the
/// extra frame time is best spent on.
pub fn quality_of(quality: Option<&Scalability>) -> (f32, f32) {
    quality.map_or((1.0, 1.0), |q| {
        (q.density.clamp(0.2, 1.0), q.view_distance.clamp(0.5, 1.0))
    })
}

/// How big a kind stands, meters.
fn size_of(g: &Genome) -> f32 {
    match g.form {
        Form::Fungus => g.height_m * (1.0 + g.spread),
        Form::Succulent => g.leaf_m * 1.5,
        Form::Rooted => g.trunk_m + g.leaf_m,
        _ => g.height_m,
    }
}

/// A tall kind: laid out in the wide cells and seen from far off.
fn tall(g: &Genome) -> bool {
    size_of(g) > 2.5
}

/// Without impostors a tall plant far off is a mesh of thousands of triangles: tall kinds
/// then stand no further than this, meters.
const MESH_FAR_M: f32 = 400.0;

/// How far off a kind is still worth drawing, meters: small plants within `reach`, tall
/// ones out to `far_reach` (as `cards`: far ones are the renderer's impostors).
fn draw_distance(g: &Genome, reach: f32, far_reach: f32, cards: bool) -> f32 {
    let size = size_of(g);
    if tall(g) {
        let per_m = if cards {
            // Drawn as an impostor once it is small, it costs next to nothing: it stands
            // for as long as it is more than a few pixels tall.
            110.0
        } else if g.form == Form::Tree {
            // A tree's crown shows from further than a palm's or a cactus's column.
            45.0
        } else {
            40.0
        };
        let far_reach = if cards {
            far_reach
        } else {
            far_reach.min(MESH_FAR_M)
        };
        (size * per_m).clamp(reach.max(14.0), far_reach.max(reach).max(14.0))
    } else {
        (size * 90.0).clamp(14.0, reach.max(14.0))
    }
}

/// The level of detail a plant of this kind is drawn at from `d` meters: small plants by
/// the settings' distances, tall ones from as many times further as they are taller.
fn lod_of(g: &Genome, d: f32, near_m: f32, mid_m: f32) -> u8 {
    let k = if tall(g) {
        (size_of(g) / 2.0).clamp(1.5, 3.5)
    } else {
        1.0
    };
    (d > near_m * k) as u8 + (d > mid_m * k) as u8
}

/// The share of the far reach worth laying out in country this wooded (0 open .. 1 closed
/// forest): a wood's own trees hide what stands far off behind them.
fn sight_of(woods: f32) -> f32 {
    1.0 - 0.6 * smoothstep(0.25, 0.6, woods)
}

fn seed_of(key: (i64, i64)) -> u64 {
    (key.0 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (key.1 as u64).wrapping_mul(0xc2b2_ae3d)
}

/// Water deeper than this over the ground is standing water (less is a puddle).
const WET_M: f32 = 0.02;
/// A shore kind ([`Pattern::Shore`]) laid out within this of where water meets land goes to
/// the water's edge: its density over a strip twice this wide gathers along the shore.
const SHORE_M: f64 = 12.0;

/// Everything laying a cell out needs, owned, so it runs off the frame.
struct CellJob {
    corner: DVec3,
    origin: DVec3,
    cell_m: f32,
    cam_y: f64,
    seed: u64,
    density: f32,
    variants: u32,
    /// Lays out the tall kinds (the wide cells), or the small ones.
    tall: bool,
    kinds: Arc<Vec<Species>>,
    biomes: BiomeMap,
    ground: Option<Ground>,
    cover: ForestCover,
    bare: Vec<SurfaceId>,
    /// Standing water, where the world tells of it.
    water: Option<Water>,
    regions: Vec<(DVec2, DVec2)>,
    keep_clear: Vec<KeepClear>,
}

impl CellJob {
    fn run(self) -> Vec<Placed> {
        let mut out = Vec::new();
        let c = self.corner;
        let side = self.cell_m as f64;
        let center = c + DVec3::new(side * 0.5, 0.0, side * 0.5);
        let Some(mid) = self
            .biomes
            .sample(DVec3::new(center.x, self.cam_y, center.z))
        else {
            return out;
        };
        let area = self.cell_m * self.cell_m / 100.0;
        let left_out = |x: f64, z: f64| {
            self.regions
                .iter()
                .any(|(lo, hi)| x > lo.x && z > lo.y && x < hi.x && z < hi.y)
                || self
                    .keep_clear
                    .iter()
                    .any(|k| DVec2::new(x - k.center.x, z - k.center.z).length() < k.radius as f64)
        };
        let ground_at = |x: f64, z: f64| -> Option<engine_world::GroundSample> {
            match &self.ground {
                Some(g) => g.sample(crate::ground_probe(g, x, z, self.cam_y)?),
                None => Some(engine_world::GroundSample {
                    height: 0.0,
                    normal: Vec3::Y,
                    surface: SurfaceId(0),
                }),
            }
        };
        // How deep the water stands over the ground at a spot (0: none, or none known).
        let depth_at = |x: f64, z: f64, height: f64| -> f32 {
            self.water
                .as_ref()
                .and_then(|w| w.sample(DVec3::new(x, height + 0.05, z)))
                .map_or(0.0, |s| s.depth.max(0.0))
        };
        for (k, kind) in self.kinds.iter().enumerate() {
            // Climbers grow up the trees in reach, not in cells.
            if kind.pattern == Pattern::Trunks || tall(&kind.genome) != self.tall {
                continue;
            }
            // A shore kind needs to be told where the water is.
            if kind.pattern == Pattern::Shore && self.water.is_none() {
                continue;
            }
            // A wide cell may span two countries: each spot is asked again below.
            if !self.tall && !kind.habitat.contains(&mid.biome) {
                continue;
            }
            let mut rng = Rng::new(self.seed ^ (k as u64 + 1).wrapping_mul(0xa24b_aed4_963e_e407));
            let g = &kind.genome;
            // How many stand together, and how far apart.
            let reach = match g.form {
                Form::Fungus => (g.height_m * 6.0).clamp(0.25, 4.0),
                Form::Fern => g.height_m * 1.6,
                Form::Herb => (g.height_m * 0.9).max(0.25),
                Form::Succulent => g.leaf_m * 2.5,
                _ => 2.0,
            };
            let (group, radius) = match kind.pattern {
                Pattern::Scattered | Pattern::Shore | Pattern::Trunks => (1.0, 0.0),
                Pattern::Clumps => (7.0, reach * 2.2),
                Pattern::Troops => (5.0, reach * 1.6),
                Pattern::Rings => (11.0, rng.range(1.2, 3.5)),
            };
            let expected = kind.density * area * self.density / group;
            let groups = expected.floor() as u32 + (rng.f32() < expected.fract()) as u32;
            for _ in 0..groups {
                let gx = c.x + rng.f32() as f64 * side;
                let gz = c.z + rng.f32() as f64 * side;
                let spot = DVec3::new(gx, self.cam_y, gz);
                let here = self.biomes.sample(spot).unwrap_or(mid);
                if !kind.habitat.contains(&here.biome) {
                    continue;
                }
                // Under trees or in the open, as the kind likes.
                let shade = self
                    .cover
                    .0
                    .sample(spot)
                    .map_or(0.0, |f| f.density.clamp(0.0, 1.0))
                    .max(here.woods);
                let fit = if kind.shade > 0.0 {
                    smoothstep(0.1, 0.45, shade)
                } else if kind.shade < 0.0 {
                    1.0 - smoothstep(0.35, 0.75, shade)
                } else {
                    1.0
                };
                if rng.f32() > fit.powf(kind.shade.abs()) && kind.shade != 0.0 {
                    continue;
                }
                let members = match kind.pattern {
                    Pattern::Scattered | Pattern::Shore | Pattern::Trunks => 1,
                    _ => (group * rng.range(0.5, 1.6)).round().max(2.0) as u32,
                };
                let arc0 = rng.range(0.0, std::f32::consts::TAU);
                let arc = rng.range(0.5, 1.0) * std::f32::consts::TAU;
                for m in 0..members {
                    let (dx, dz) = match kind.pattern {
                        Pattern::Scattered | Pattern::Shore | Pattern::Trunks => (0.0, 0.0),
                        Pattern::Rings => {
                            let a = arc0 + arc * (m as f32 + rng.range(-0.3, 0.3)) / members as f32;
                            let r = radius * rng.range(0.92, 1.08);
                            (a.cos() * r, a.sin() * r)
                        }
                        _ => {
                            // Thick in the middle, thinning out.
                            let a = rng.range(0.0, std::f32::consts::TAU);
                            let r = radius * rng.f32().powf(0.7);
                            (a.cos() * r, a.sin() * r)
                        }
                    };
                    let (mut x, mut z) = (gx + dx as f64, gz + dz as f64);
                    // A group may spill over the cell's edge, never into what is left out.
                    if left_out(x, z) {
                        continue;
                    }
                    let Some(mut gs) = ground_at(x, z) else {
                        continue;
                    };
                    let mut depth = depth_at(x, z, gs.height);
                    if kind.pattern == Pattern::Shore {
                        // A shore kind within reach of where water meets land goes to it:
                        // onto the bank's lip, or a step or two out into the water.
                        let wet = |x: f64, z: f64| {
                            ground_at(x, z).map(|s| depth_at(x, z, s.height) > WET_M)
                        };
                        let here = depth > WET_M;
                        let turn = rng.range(0.0, std::f32::consts::TAU) as f64;
                        let step = rng.range(-1.5, 3.0) as f64;
                        let edge = (0..8).find_map(|i| {
                            let (s, c) = (turn + i as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
                            if wet(x + c * SHORE_M, z + s * SHORE_M) != Some(!here) {
                                return None;
                            }
                            // Halve in on the water's edge along this line.
                            let (mut same, mut other) = (0.0, SHORE_M);
                            for _ in 0..5 {
                                let m = 0.5 * (same + other);
                                if wet(x + c * m, z + s * m) == Some(here) {
                                    same = m;
                                } else {
                                    other = m;
                                }
                            }
                            // The edge, and the way from it out into the water.
                            let out = if here { -1.0 } else { 1.0 };
                            Some((x + c * other, z + s * other, c * out, s * out))
                        });
                        let Some((ex, ez, wx, wz)) = edge else {
                            continue;
                        };
                        // No deeper than it wades: else nearer the edge.
                        let stood = [1.0, 0.5, 0.0].into_iter().find_map(|k| {
                            let (sx, sz) = (ex + wx * step * k, ez + wz * step * k);
                            let s = ground_at(sx, sz)?;
                            let d = depth_at(sx, sz, s.height);
                            (d <= g.wade_m()).then_some((sx, sz, s, d))
                        });
                        let Some(stood) = stood else {
                            continue;
                        };
                        (x, z, gs, depth) = stood;
                        if left_out(x, z) {
                            continue;
                        }
                    }
                    // Nothing stands in water deeper than it wades.
                    if depth > g.wade_m() {
                        continue;
                    }
                    // Steep ground carries nothing, and a tree whose roots stand out round it
                    // wants it level. Wading, the water hides where roots fall short of the
                    // bed, so a bank's slope will do, and the bed is bare of all but waders.
                    let wading = depth > WET_M;
                    let level = if wading { 0.0 } else { g.level_ground() };
                    if (!wading && self.bare.contains(&gs.surface)) || gs.normal.y < level.max(0.6)
                    {
                        continue;
                    }
                    let p = DVec3::new(x, gs.height, z);
                    // Off the road by its height: low things at the trodden edge, trees
                    // meters back (`road_clearance_m`).
                    let clear = (0.6 + 0.5 * reach.min(3.0)).max(
                        crate::road_clearance_m(size_of(g), crate::road_roll(x, z))
                            * crate::stands::road_crowding(here.biome),
                    );
                    if self.biomes.road_m(p) < clear {
                        continue;
                    }
                    let variant = rng.range(0.0, self.variants as f32) as u32 % self.variants;
                    out.push(Placed {
                        slot: k as u32 * self.variants + variant,
                        offset: p - self.origin,
                        yaw: rng.range(0.0, std::f32::consts::TAU),
                        scale: rng.range(0.7, 1.2),
                        tint: rng.range(0.88, 1.1),
                    });
                }
            }
        }
        out
    }
}

/// The trunk a climber is grown round, meters; on a tree it is scaled to the tree's own.
const CLIMBED_RADIUS_M: f32 = 0.22;
/// How wide a climber winds, of its tree's trunk radius: just proud of the bark at chest
/// height, a little off it higher up where the trunk has tapered.
const TRUNK_AT_CHEST: f32 = 1.0;
/// Trunks thinner than this carry no climber, meters.
const LEAST_TRUNK_M: f32 = 0.09;
/// A tree in a climber's country carries one this often (at density 1).
const CLIMBED_SHARE: f32 = 0.4;

/// The climber a tree carries, if any, decided from where the tree stands (`at`, from the
/// scatter's origin) so it is the same every visit: the kind's index and its turn.
fn climber_of(kinds: &[Species], biome: Biome, at: DVec3, density: f32) -> Option<(usize, f32)> {
    let key = ((at.x * 4.0).round() as i64, (at.z * 4.0).round() as i64);
    let mut rng = Rng::new(seed_of(key) ^ 0x71ee_c11b);
    let grows = |s: &Species| s.pattern == Pattern::Trunks && s.habitat.contains(&biome);
    let total: f32 = kinds.iter().filter(|s| grows(s)).map(|s| s.density).sum();
    if total <= 0.0 || rng.f32() > CLIMBED_SHARE * density {
        return None;
    }
    let mut pick = rng.f32() * total;
    let (k, _) = kinds
        .iter()
        .enumerate()
        .filter(|(_, s)| grows(s))
        .find(|(_, s)| {
            pick -= s.density;
            pick <= 0.0
        })?;
    Some((k, rng.range(0.0, std::f32::consts::TAU)))
}

/// The shade of individual `variant` of a tall kind, as a row's tint would give it: within
/// what the small plants' own tints span.
fn shade_of(variant: u32, variants: u32) -> f32 {
    0.9 + 0.18 * (variant as f32 + 0.5) / variants.max(1) as f32
}

/// Grow individual `variant` of a kind, near and far. A climber is grown up a trunk of
/// [`CLIMBED_RADIUS_M`] when it is `on_trunk`; with none it creeps.
fn bake(genome: &Genome, variant: u32, variants: u32, on_trunk: bool) -> [PlantParts; LODS] {
    let mut graph = genome.graph();
    graph.support = graph.support.filter(|_| on_trunk).map(|s| Support {
        radius_m: CLIMBED_RADIUS_M,
        ..s
    });
    let sk = Skeleton::develop(&graph, 0x5eed + variant as u64 * 7919);
    let age = genome.mature_days();
    let details = if tall(genome) {
        TALL_DETAIL
    } else {
        LOD_DETAIL
    };
    let tree = genome.form == Form::Tree;
    // A tall plant's shade is its individual's (a small one's is each plant's own, its row's):
    // from yellower to bluer over the individuals grown.
    let shade = tall(genome).then(|| shade_of(variant, variants));
    let mut lod = 0;
    details.map(|detail| {
        let mut grown = grow_meshes(&graph, &sk, age, detail);
        if let Some(t) = shade {
            let parts = [
                &mut grown.stems,
                &mut grown.leaves,
                &mut grown.petals,
                &mut grown.fruit,
                &mut grown.sprays,
            ];
            for part in parts {
                for v in &mut part.vertices {
                    v.color[0] *= t;
                    v.color[1] *= t;
                    v.color[2] *= 2.0 - t;
                }
            }
        }
        // A tree seen from far off casts no shadow, on itself either: its leaves are baked
        // as dark as a near crown's are on the whole, half of them in its own shade.
        if tree && lod > 1 {
            for v in &mut grown.leaves.vertices {
                for c in &mut v.color[..3] {
                    *c *= FAR_CROWN_SHADE;
                }
            }
        }
        lod += 1;
        PlantParts::from_grown(grown)
    })
}

/// Grow wild flora in the cells near the camera and drop the cells it left.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn stream_wild_flora(
    mut commands: Commands,
    (settings, quality, metrics, water): (
        Res<WildFlora>,
        Option<Res<Scalability>>,
        Option<Res<Metrics>>,
        Option<Res<Water>>,
    ),
    biomes: Option<Res<BiomeMap>>,
    cover: Res<ForestCover>,
    ground: Option<Res<Ground>>,
    surfaces: Option<Res<SurfaceMaterials>>,
    cams: Query<(&Camera, &GlobalTransform)>,
    regions: Query<(&EcologyRegion, &GlobalTransform)>,
    trees: Query<(Entity, &SceneryTree, &GlobalTransform)>,
    new_trees: Query<(), Added<SceneryTree>>,
    library: Option<Res<PlantLibrary>>,
    mut state: ResMut<FloraState>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    images: Option<ResMut<Assets<engine_render::Image>>>,
    mut loading: Option<ResMut<crate::loading::FoliageLoading>>,
) {
    // Nothing to draw with (a headless world without a renderer): nothing grown.
    let (Some(mut meshes), Some(mut materials), Some(mut images)) = (meshes, materials, images)
    else {
        return;
    };
    let off = !settings.enabled || biomes.is_none();
    // Fewer plants, less far, on the lower quality settings: all grown again when it changes.
    let (thin, near) = quality_of(quality.as_deref());
    let requalified = state.quality.replace((thin, near)) != Some((thin, near));
    let density = settings.density * thin;
    if off
        || requalified
        || settings.is_changed()
        || biomes.as_ref().is_some_and(|b| b.is_changed())
    {
        let had = !state.drawn.is_empty()
            || state
                .layers
                .iter()
                .any(|l| !l.cells.is_empty() || !l.pending.is_empty());
        for (_, e) in std::mem::take(&mut state.drawn) {
            commands.entity(e).despawn();
        }
        for (_, (_, parts)) in std::mem::take(&mut state.alone) {
            for e in parts {
                commands.entity(e).despawn();
            }
        }
        for (_, (_, _, parts)) in std::mem::take(&mut state.climbing) {
            for e in parts {
                commands.entity(e).despawn();
            }
        }
        state.layers = Default::default();
        state.baked.clear();
        state.baking.clear();
        state.glow.clear();
        state.tris.clear();
        state.rebuilt_at = None;
        let mut kinds = match &settings.alien {
            Some(world) => library::alien(world),
            None => library::terrestrial(),
        };
        kinds.retain(|s| !settings.without.contains(&s.genome.name));
        state.kinds = Arc::new(kinds);
        if off {
            if had && let Some(l) = loading.as_mut() {
                l.flora_building = 0;
            }
            return;
        }
    }
    let Some(biomes) = biomes else {
        return;
    };
    let Some(cam) = camera_position(&cams) else {
        return;
    };
    if state.kinds.is_empty() {
        return;
    }
    let variants = settings.variants.max(1);
    let origin = state.origin;
    let reach = settings.reach_m * near;
    let woods = biomes.sample(cam).map_or(0.0, |b| b.woods);
    let cards = settings.far_impostors;
    let far_m = if cards {
        settings.far_reach_m
    } else {
        settings.far_reach_m.min(MESH_FAR_M)
    };
    let far_reach = (far_m * sight_of(woods)).max(settings.reach_m) * near;
    // Two grids: small plants in small cells round the camera, tall ones (trees, palms, great
    // cacti) in cells four times as wide, out to where they stop being seen.
    for tall in [false, true] {
        let cell_m = settings.cell_m.max(4.0) * if tall { 4.0 } else { 1.0 };
        let reach = if tall { far_reach } else { reach };
        let key_of = |p: DVec3| {
            (
                ((p.x - origin.x) / cell_m as f64).floor() as i64,
                ((p.z - origin.z) / cell_m as f64).floor() as i64,
            )
        };
        let corner = |key: (i64, i64)| {
            origin
                + DVec3::new(
                    key.0 as f64 * cell_m as f64,
                    0.0,
                    key.1 as f64 * cell_m as f64,
                )
        };
        let distance = |key: (i64, i64)| {
            let c = corner(key);
            let dx = (cam.x - (c.x + cell_m as f64).min(cam.x).max(c.x)).abs();
            let dz = (cam.z - (c.z + cell_m as f64).min(cam.z).max(c.z)).abs();
            DVec2::new(dx, dz).length() as f32
        };
        let here = key_of(cam);
        let state = &mut *state;
        let layer = &mut state.layers[tall as usize];
        if layer.seen != Some(here) || !layer.pending.is_empty() {
            let _span = tracing::info_span!(target: "engine_foliage", "wild flora cells").entered();
            layer.seen = Some(here);
            let gone: Vec<_> = layer
                .cells
                .keys()
                .copied()
                .filter(|&k| distance(k) > reach + cell_m)
                .collect();
            for k in gone {
                layer.cells.remove(&k);
                state.dirty = true;
            }
            layer.pending.retain(|&k, _| distance(k) <= reach + cell_m);
            let r = (reach / cell_m).ceil() as i64 + 1;
            let mut todo = Vec::new();
            for j in here.1 - r..=here.1 + r {
                for i in here.0 - r..=here.0 + r {
                    let d = distance((i, j));
                    if d <= reach
                        && !layer.cells.contains_key(&(i, j))
                        && !layer.pending.contains_key(&(i, j))
                    {
                        todo.push((d, (i, j)));
                    }
                }
            }
            todo.sort_by(|a, b| a.0.total_cmp(&b.0));
            let room = (settings.cells_per_frame as usize).saturating_sub(layer.pending.len());
            if todo.len() > room {
                layer.seen = None;
            }
            let pool = AsyncComputeTaskPool::try_get().filter(|_| settings.background);
            let named = |n: &str| surfaces.as_ref().and_then(|m| m.id(n));
            let bare: Vec<SurfaceId> = [
                "water", "snow", "ice", "rock", "concrete", "asphalt", "gravel",
            ]
            .into_iter()
            .filter_map(named)
            .collect();
            let rects: Vec<(DVec2, DVec2)> = regions
                .iter()
                .map(|(r, t)| {
                    let p = t.translation();
                    let h = DVec2::new(r.half_extents[0] as f64, r.half_extents[1] as f64);
                    (DVec2::new(p.x, p.z) - h, DVec2::new(p.x, p.z) + h)
                })
                .collect();
            for (_, key) in todo.into_iter().take(room) {
                let job = CellJob {
                    corner: corner(key),
                    origin,
                    cell_m,
                    cam_y: cam.y,
                    seed: seed_of(key) ^ if tall { 0x7a11_7a11 } else { 0 },
                    density,
                    variants,
                    tall,
                    kinds: state.kinds.clone(),
                    biomes: biomes.clone(),
                    ground: ground.as_deref().cloned(),
                    cover: cover.clone(),
                    bare: bare.clone(),
                    water: water.as_deref().cloned(),
                    regions: rects.clone(),
                    keep_clear: settings.keep_clear.clone(),
                };
                let out: Slot<Vec<Placed>> = Arc::new(Mutex::new(None));
                let slot = out.clone();
                let run = move || {
                    let placed =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job.run()))
                            .unwrap_or_else(|_| {
                                tracing::warn!("foliage: a wild flora cell failed to lay out");
                                Vec::new()
                            });
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(placed);
                    }
                };
                match pool {
                    Some(pool) => pool.spawn(async move { run() }).detach(),
                    None => run(),
                }
                layer.pending.insert(key, (origin, out));
            }
        }
        // Cells laid out: in place.
        let ready: Vec<_> = layer
            .pending
            .iter()
            .filter(|(_, p)| p.1.lock().is_ok_and(|o| o.is_some()))
            .map(|(&k, _)| k)
            .collect();
        for key in ready {
            let (laid_from, out) = layer.pending.remove(&key).expect("pending cell");
            let mut placed = out
                .lock()
                .ok()
                .and_then(|mut o| o.take())
                .unwrap_or_default();
            // The world moved while it was laid out: its plants are from the old origin.
            let moved = laid_from - state.origin;
            if moved != DVec3::ZERO {
                for p in &mut placed {
                    p.offset += moved;
                }
            }
            layer.cells.insert(key, placed);
            state.dirty = true;
        }
    }
    // Individuals grown: their meshes in place.
    let grown: Vec<u32> = state
        .baking
        .iter()
        .filter(|(_, b)| b.lock().is_ok_and(|o| o.is_some()))
        .map(|(&s, _)| s)
        .collect();
    for slot in grown {
        let Some(parts) = state
            .baking
            .remove(&slot)
            .and_then(|b| b.lock().ok().and_then(|mut o| o.take()))
        else {
            continue;
        };
        state
            .tris
            .insert(slot, [0, 1, 2].map(|l| parts[l].triangles));
        let lods = parts.map(|p| p.meshes.map(|m| m.map(|m| meshes.add(m))));
        state.baked.insert(slot, Baked { lods });
        state.dirty = true;
    }
    // Trees just planted: their climbers once they have their place.
    if !new_trees.is_empty() {
        state.new_trees = 2;
    } else if state.new_trees > 0 {
        state.new_trees -= 1;
        state.dirty |= state.new_trees == 0;
    }
    // Rows: every plant in reach, by individual, near or far.
    let moved = state
        .rebuilt_at
        .is_none_or(|at| DVec2::new(cam.x - at.x, cam.z - at.z).length() > 4.0);
    if state.dirty || moved {
        let _span = tracing::info_span!(target: "engine_foliage", "wild flora rows").entered();
        state.dirty = false;
        state.rebuilt_at = Some(cam);
        let anchor = DVec3::new(cam.x.round(), cam.y.round(), cam.z.round());
        let mut rows: HashMap<(u32, u8), Vec<InstanceRow>> = HashMap::new();
        let mut wanted: Vec<u32> = Vec::new();
        let (mut plants, mut triangles, mut far_cards) = (0usize, 0usize, 0usize);
        let mut by_lod = [(0usize, 0usize); LODS];
        let mut by_kind: HashMap<(u32, u8), (usize, usize)> = HashMap::new();
        let kinds = state.kinds.clone();
        // Tall plants far off, each by itself: where it stands in its cell, which individual.
        let mut alone: Vec<((i64, i64, u32), u32, Transform)> = Vec::new();
        for (&cell, placed) in state.layers.iter().flat_map(|l| l.cells.iter()) {
            for (nth, p) in placed.iter().enumerate() {
                let Some(kind) = kinds.get((p.slot / variants) as usize) else {
                    continue;
                };
                let at = origin + p.offset;
                let d = DVec2::new(at.x - cam.x, at.z - cam.z).length() as f32;
                if d > draw_distance(&kind.genome, reach, far_reach, cards) + 4.0 {
                    continue;
                }
                if !state.baked.contains_key(&p.slot) {
                    wanted.push(p.slot);
                    continue;
                }
                let lod = lod_of(&kind.genome, d, settings.near_m, settings.mid_m);
                let is_tall = tall(&kind.genome);
                let stands_alone = is_tall && lod as usize == LODS - 1 && cards;
                // Past where it would stop as a mesh it is small enough on screen to be
                // an impostor: counted as the quads it is drawn with.
                let card = stands_alone && d > draw_distance(&kind.genome, reach, far_reach, false);
                far_cards += card as usize;
                plants += 1;
                if let Some(t) = state.tris.get(&p.slot) {
                    let t = if card { 4 } else { t[lod as usize] };
                    triangles += t;
                    by_lod[lod as usize].0 += 1;
                    by_lod[lod as usize].1 += t;
                    let k = by_kind.entry((p.slot / variants, lod)).or_default();
                    k.0 += 1;
                    k.1 += t;
                }
                if stands_alone {
                    alone.push((
                        (cell.0, cell.1, nth as u32),
                        p.slot,
                        Transform {
                            translation: at,
                            rotation: Quat::from_rotation_y(p.yaw),
                            scale: Vec3::splat(p.scale),
                        },
                    ));
                    continue;
                }
                rows.entry((p.slot, lod)).or_default().push(InstanceRow {
                    position: (at - anchor).as_vec3(),
                    yaw: p.yaw,
                    scale: p.scale,
                    // A tall plant's shade is its individual's, grown into it ([`bake`]): far
                    // off it stands alone, where a row's tint cannot follow.
                    tint: if is_tall {
                        [1.0; 3]
                    } else {
                        [p.tint, p.tint, 2.0 - p.tint]
                    },
                });
            }
        }
        // Climbers up the trunks in reach: which tree carries which, and how it stands.
        let mut climbers: Vec<(Entity, u32, u8, Transform)> = Vec::new();
        if let Some(library) = library.as_deref() {
            for (tree_entity, tree, at) in &trees {
                let p = at.translation();
                let d = DVec2::new(p.x - cam.x, p.z - cam.z).length() as f32;
                let (lean, pose) = plant_pose(&tree.plant());
                let trunk = library.get(tree.species).trunk_radius_m * pose.x * TRUNK_AT_CHEST;
                if d > reach || trunk < LEAST_TRUNK_M {
                    continue;
                }
                let Some(biome) = biomes.sample(p).map(|b| b.biome) else {
                    continue;
                };
                let Some((k, yaw)) = climber_of(&kinds, biome, p - origin, density) else {
                    continue;
                };
                let variant = (yaw * 977.0) as u32 % variants;
                let slot = k as u32 * variants + variant;
                if !state.baked.contains_key(&slot) {
                    wanted.push(slot);
                    continue;
                }
                let lod = (d > settings.near_m) as u8 + (d > settings.mid_m) as u8;
                plants += 1;
                if let Some(t) = state.tris.get(&slot) {
                    triangles += t[lod as usize];
                    by_lod[lod as usize].0 += 1;
                    by_lod[lod as usize].1 += t[lod as usize];
                    let n = by_kind.entry((k as u32, lod)).or_default();
                    n.0 += 1;
                    n.1 += t[lod as usize];
                }
                climbers.push((
                    tree_entity,
                    slot,
                    lod,
                    Transform {
                        translation: p,
                        // Leaning as the trunk leans, wound as tight as it is thick.
                        rotation: at.rotation() * lean * Quat::from_rotation_y(yaw),
                        scale: Vec3::splat((trunk / CLIMBED_RADIUS_M).clamp(0.5, 2.2)),
                    },
                ));
            }
        }
        state.climbers = climbers.len();
        state.far_alone = alone.len();
        state.far_cards = far_cards;
        state.plants = plants;
        state.triangles = triangles;
        state.by_lod = by_lod;
        state.by_kind = by_kind;
        if let Some(m) = metrics.as_deref() {
            m.set("foliage.flora_plants", plants as f64);
            m.set("foliage.flora_climbers", state.climbers as f64);
            m.set("foliage.flora_triangles", triangles as f64);
            m.set("foliage.flora_triangles_near", by_lod[0].1 as f64);
            m.set("foliage.flora_triangles_middle", by_lod[1].1 as f64);
            m.set("foliage.flora_triangles_far", by_lod[2].1 as f64);
            m.set("foliage.flora_far_alone", alone.len() as f64);
            m.set("foliage.flora_far_cards", far_cards as f64);
        }
        // With the profiler on, the log says what stands and which kinds weigh most, whenever
        // that has changed by a tenth.
        if engine_core::profile::enabled()
            && triangles.abs_diff(state.logged) * 10 > state.logged.max(1)
        {
            state.logged = triangles;
            tracing::info!(target: "engine_foliage", "{}", state.cost_line());
        }
        // Grow the individuals asked for, nearest kinds first come first.
        wanted.sort_unstable();
        wanted.dedup();
        let pool = AsyncComputeTaskPool::try_get().filter(|_| settings.background);
        let room = (settings.cells_per_frame as usize).saturating_sub(state.baking.len());
        if wanted.len() > room {
            state.dirty = true;
        }
        for slot in wanted.into_iter().take(room) {
            if state.baking.contains_key(&slot) {
                continue;
            }
            let kind = &kinds[(slot / variants) as usize];
            let genome = kind.genome.clone();
            let on_trunk = kind.pattern == Pattern::Trunks;
            let out: Slot<[PlantParts; LODS]> = Arc::new(Mutex::new(None));
            let done = out.clone();
            let run = move || {
                let parts = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    bake(&genome, slot % variants, variants, on_trunk)
                }))
                .unwrap_or_else(|_| {
                    tracing::warn!("foliage: {} failed to grow", genome.name);
                    [0; LODS].map(|_| PlantParts::from_grown(Default::default()))
                });
                if let Ok(mut s) = done.lock() {
                    *s = Some(parts);
                }
            };
            match pool {
                Some(pool) => pool.spawn(async move { run() }).detach(),
                None => run(),
            }
            state.baking.insert(slot, out);
        }
        if state.materials.is_none() {
            state.materials = Some(GrowthMaterials::new(&mut materials, &mut images));
        }
        let mats = state.materials.clone().expect("growth materials");
        // One entity per part of each individual, near and far; rows replaced whole.
        let mut live: Vec<(u32, u8, u8)> = Vec::new();
        for ((slot, lod), rows) in rows {
            let kind = &kinds[(slot / variants) as usize];
            let Some(baked) = state.baked.get(&slot) else {
                continue;
            };
            let handles = baked.lods[lod as usize];
            let rows: Arc<[InstanceRow]> = rows.into();
            for (part, mesh) in handles.iter().enumerate() {
                let Some(mesh) = mesh else {
                    continue;
                };
                let key = (slot, lod, part as u8);
                live.push(key);
                let place = (
                    Transform::from_translation(anchor),
                    MeshInstances { rows: rows.clone() },
                );
                if let Some(&e) = state.drawn.get(&key) {
                    commands.entity(e).insert(place);
                    continue;
                }
                let material = match part {
                    0 => mats.stems,
                    1 | 4 => mats.leaves,
                    2 => mats.petals,
                    3 => mats.fruit,
                    _ => *state
                        .glow
                        .entry(slot / variants)
                        .or_insert_with(|| materials.add(glow_material(&kind.genome.graph()))),
                };
                let mut renderer = MeshRenderer::new(*mesh, material);
                // Far plants and the small ones cast no shadow worth its cost; a tree in the
                // middle distance without one looks pasted on the hill.
                renderer.cast_shadows = lod == 0 || (lod == 1 && tall(&kind.genome));
                let e = commands
                    .spawn((
                        place,
                        renderer,
                        MaxDrawDistance(draw_distance(&kind.genome, reach, far_reach, cards)),
                        NoMeshLod,
                        NoVirtualGeometry,
                    ))
                    .id();
                state.drawn.insert(key, e);
            }
        }
        let dead: Vec<_> = state
            .drawn
            .keys()
            .copied()
            .filter(|k| !live.contains(k))
            .collect();
        for k in dead {
            if let Some(e) = state.drawn.remove(&k) {
                commands.entity(e).despawn();
            }
        }
        // Tall plants far off: an entity per part of each, kept while it stands there.
        let standing: std::collections::HashSet<(i64, i64, u32)> =
            alone.iter().map(|a| a.0).collect();
        let gone: Vec<_> = state
            .alone
            .keys()
            .copied()
            .filter(|k| !standing.contains(k))
            .collect();
        for k in gone {
            for e in state.alone.remove(&k).map(|a| a.1).unwrap_or_default() {
                commands.entity(e).despawn();
            }
        }
        for (key, slot, place) in alone {
            if state.alone.get(&key).is_some_and(|a| a.0 == slot) {
                continue;
            }
            for e in state.alone.remove(&key).map(|a| a.1).unwrap_or_default() {
                commands.entity(e).despawn();
            }
            let kind = &kinds[(slot / variants) as usize];
            let Some(handles) = state.baked.get(&slot).map(|b| b.lods[LODS - 1]) else {
                continue;
            };
            let mut parts = Vec::new();
            for (part, mesh) in handles.iter().enumerate() {
                let Some(mesh) = mesh else {
                    continue;
                };
                let material = match part {
                    0 => mats.stems,
                    1 | 4 => mats.leaves,
                    2 => mats.petals,
                    3 => mats.fruit,
                    _ => *state
                        .glow
                        .entry(slot / variants)
                        .or_insert_with(|| materials.add(glow_material(&kind.genome.graph()))),
                };
                let mut renderer = MeshRenderer::new(*mesh, material);
                renderer.cast_shadows = false;
                parts.push(
                    commands
                        .spawn((
                            place,
                            renderer,
                            MaxDrawDistance(draw_distance(&kind.genome, reach, far_reach, cards)),
                            NoMeshLod,
                            NoVirtualGeometry,
                        ))
                        .id(),
                );
            }
            state.alone.insert(key, (slot, parts));
        }
        // Climbers: one entity per part, replaced when its tree's distance changes its detail.
        let carried: Vec<Entity> = climbers.iter().map(|c| c.0).collect();
        let left: Vec<Entity> = state
            .climbing
            .keys()
            .copied()
            .filter(|e| !carried.contains(e))
            .collect();
        for tree in left {
            for e in state
                .climbing
                .remove(&tree)
                .map(|c| c.2)
                .unwrap_or_default()
            {
                commands.entity(e).despawn();
            }
        }
        for (tree, slot, lod, place) in climbers {
            if state
                .climbing
                .get(&tree)
                .is_some_and(|c| c.0 == slot && c.1 == lod)
            {
                continue;
            }
            for e in state
                .climbing
                .remove(&tree)
                .map(|c| c.2)
                .unwrap_or_default()
            {
                commands.entity(e).despawn();
            }
            let kind = &kinds[(slot / variants) as usize];
            let Some(handles) = state.baked.get(&slot).map(|b| b.lods[lod as usize]) else {
                continue;
            };
            let mut parts = Vec::new();
            for (part, mesh) in handles.iter().enumerate() {
                let Some(mesh) = mesh else {
                    continue;
                };
                let material = match part {
                    0 => mats.stems,
                    1 | 4 => mats.leaves,
                    2 => mats.petals,
                    3 => mats.fruit,
                    _ => *state
                        .glow
                        .entry(slot / variants)
                        .or_insert_with(|| materials.add(glow_material(&kind.genome.graph()))),
                };
                let mut renderer = MeshRenderer::new(*mesh, material);
                renderer.cast_shadows = lod == 0;
                parts.push(
                    commands
                        .spawn((
                            place,
                            renderer,
                            MaxDrawDistance(draw_distance(&kind.genome, reach, far_reach, cards)),
                            NoMeshLod,
                            NoVirtualGeometry,
                        ))
                        .id(),
                );
            }
            state.climbing.insert(tree, (slot, lod, parts));
        }
    }
    if let Some(l) = loading.as_mut() {
        let n = state.building();
        if l.flora_building != n {
            l.flora_building = n;
        }
    }
}

/// Keep the cells where the world went.
pub fn follow_world_shift(
    mut commands: Commands,
    mut shifts: MessageReader<WorldShift>,
    mut state: ResMut<FloraState>,
    mut settings: ResMut<WildFlora>,
) {
    for s in shifts.read() {
        // The circles left alone are places: they move with the world. Quietly, or everything
        // grown would be dropped and grown again for a setting that did not really change.
        for k in &mut settings.bypass_change_detection().keep_clear {
            k.center = s.point(k.center);
        }
        if s.is_translation_only() {
            state.origin = s.point(state.origin);
            state.rebuilt_at = state.rebuilt_at.map(|p| s.point(p));
        } else {
            for (_, e) in std::mem::take(&mut state.drawn) {
                commands.entity(e).despawn();
            }
            for (_, (_, parts)) in std::mem::take(&mut state.alone) {
                for e in parts {
                    commands.entity(e).despawn();
                }
            }
            for (_, (_, _, parts)) in std::mem::take(&mut state.climbing) {
                for e in parts {
                    commands.entity(e).despawn();
                }
            }
            state.layers = Default::default();
            state.rebuilt_at = None;
        }
    }
}

/// Kinds that can grow in `biome`, from Earth's flora.
pub fn kinds_of(biome: Biome) -> Vec<String> {
    library::terrestrial()
        .into_iter()
        .filter(|s| s.habitat.contains(&biome))
        .map(|s| s.genome.name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::{BiomeQuery, BiomeSample, ForestQuery, ForestSample};

    /// One country everywhere, wooded where x > 0, a road along z = 0.
    struct Country(Biome);
    impl BiomeQuery for Country {
        fn sample(&self, x: f64, z: f64) -> Option<BiomeSample> {
            Some(BiomeSample {
                biome: self.0,
                dry: 0.2,
                wet: 0.3,
                woods: if x > 0.0 { 0.8 } else { 0.0 },
                mountain: 0.0,
                road_m: z.abs() as f32 - 3.0,
                season_days: 0.0,
            })
        }
    }
    struct HalfWoods;
    impl ForestQuery for HalfWoods {
        fn sample(&self, p: DVec3) -> Option<ForestSample> {
            Some(ForestSample {
                density: if p.x > 0.0 { 0.8 } else { 0.0 },
                conifer: 0.2,
            })
        }
    }

    fn app(biome: Biome, alien: Option<AlienWorld>) -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<engine_render::Image>>()
            .init_resource::<FloraState>()
            .insert_resource(WildFlora {
                background: false,
                cells_per_frame: 400,
                alien,
                ..Default::default()
            })
            .insert_resource(BiomeMap::new(Arc::new(Country(biome))))
            .insert_resource(ForestCover(Arc::new(HalfWoods)))
            .add_systems(Update, stream_wild_flora);
        app.world.spawn((
            Camera::default(),
            Transform::from_xyz(0.0, 1.7, 20.0),
            GlobalTransform::from(Transform::from_xyz(0.0, 1.7, 20.0)),
        ));
        app
    }

    fn placed(app: &App) -> Vec<(String, DVec3)> {
        let state = app.world.resource::<FloraState>();
        let v = app.world.resource::<WildFlora>().variants;
        state
            .layers
            .iter()
            .flat_map(|l| l.cells.values())
            .flatten()
            .map(|p| {
                (
                    state.kinds[(p.slot / v) as usize].genome.name.clone(),
                    state.origin + p.offset,
                )
            })
            .collect()
    }

    /// A pond over everything west of x = -30, a hand deeper each meter out from its bank.
    struct Pond;
    impl engine_world::WaterQuery for Pond {
        fn sample(&self, p: DVec3) -> Option<engine_world::WaterSample> {
            let depth = (-30.0 - p.x) as f32 * 0.1;
            (depth > 0.0).then_some(engine_world::WaterSample {
                surface_height: depth as f64,
                depth,
                velocity: Vec3::ZERO,
                normal: Vec3::Y,
            })
        }
    }

    #[test]
    fn mangroves_line_the_shore_and_nothing_else_stands_in_the_pond() {
        let mut dry = app(Biome::Delta, None);
        dry.update_n(8);
        let all = placed(&dry);
        // A world that tells of no water grows no shore kinds, and its plants stand anywhere.
        assert!(!all.iter().any(|(n, _)| n.ends_with("mangrove")));
        assert!(all.iter().any(|(_, p)| p.x < -40.0));

        let mut app = app(Biome::Delta, None);
        app.insert_resource(Water(Arc::new(Pond)));
        app.update_n(8);
        let all = placed(&app);
        let red: Vec<f64> = all
            .iter()
            .filter(|(n, _)| n == "red mangrove")
            .map(|(_, p)| p.x)
            .collect();
        let grey: Vec<f64> = all
            .iter()
            .filter(|(n, _)| n == "grey mangrove")
            .map(|(_, p)| p.x)
            .collect();
        assert!(
            red.len() > 20 && grey.len() > 8,
            "{} red, {} grey",
            red.len(),
            grey.len()
        );
        // At the water's edge (x = -30.2), on the bank's lip or a few steps out: the red
        // ones wade to their stilts' depth, the grey ones only to their pegs'.
        assert!(red.iter().all(|&x| (-33.6..=-28.4).contains(&x)), "{red:?}");
        assert!(red.iter().any(|&x| x < -31.5) && red.iter().any(|&x| x > -30.0));
        assert!(
            grey.iter().all(|&x| (-31.6..=-28.4).contains(&x)),
            "{grey:?}"
        );
        // Everything else keeps its feet dry, bar a puddle.
        for (name, p) in &all {
            let wades = name.ends_with("mangrove") || name == "swamp cypress";
            assert!(wades || p.x > -30.6, "{name} at {}", p.x);
        }
    }

    #[test]
    fn a_wood_grows_its_ferns_fungi_and_flowers_and_leaves_the_road_bare() {
        let mut app = app(Biome::Temperate, None);
        app.update_n(6);
        let all = placed(&app);
        assert!(all.len() > 300, "{} plants", all.len());
        let count = |name: &str, wooded: bool| {
            all.iter()
                .filter(|(n, p)| n == name && (p.x > 0.0) == wooded)
                .count()
        };
        // Ferns and mushrooms under the trees, daisies in the open.
        assert!(count("male fern", true) > 4 * count("male fern", false).max(1));
        assert!(count("fly agaric", true) > 4 * count("fly agaric", false).max(1));
        assert!(count("oxeye daisy", false) > 4 * count("oxeye daisy", true).max(1));
        // Nothing on the road, and nothing from another country.
        assert!(all.iter().all(|(_, p)| p.z.abs() > 3.0));
        assert!(all.iter().all(|(n, _)| n != "saguaro" && n != "agave"));
        let state = app.world.resource::<FloraState>();
        assert!(state.plants > 100, "{} drawn", state.plants);
        assert!(state.building() == 0);
        assert!(!state.drawn.is_empty());
        println!(
            "temperate: {} placed, {} drawn, {} triangles {:?}, {} draw entities",
            all.len(),
            state.plants,
            state.triangles,
            state.by_lod,
            state.drawn.len()
        );
        let mut heavy: Vec<(usize, usize, u8, &str)> = state
            .by_kind
            .iter()
            .map(|(&(k, lod), &(n, t))| (t, n, lod, state.kinds[k as usize].genome.name.as_str()))
            .collect();
        heavy.sort_unstable_by(|a, b| b.cmp(a));
        for (t, n, lod, name) in heavy.iter().take(24) {
            println!("  {name:24} lod {lod}: {n:5} plants {t:8} triangles");
        }
        assert!(state.triangles < 2_600_000, "{} triangles", state.triangles);
    }

    #[test]
    fn climbers_grow_up_the_trees_in_reach() {
        let mut app = app(Biome::Temperate, None);
        let library = PlantLibrary::default();
        for i in 0..60u64 {
            let at = Transform::from_xyz(4.0 + (i % 10) as f64 * 3.7, 0.0, (i / 10) as f64 * 6.1);
            let tree = SceneryTree::new(&library, "oak", i).expect("oak");
            app.world.spawn((tree, at, GlobalTransform::from(at)));
        }
        // A sapling too thin to climb.
        let thin = Transform::from_xyz(2.0, 0.0, 12.0);
        app.world.spawn((
            SceneryTree {
                size: 0.1,
                ..SceneryTree::new(&library, "oak", 99).expect("oak")
            },
            thin,
            GlobalTransform::from(thin),
        ));
        app.insert_resource(library);
        app.update_n(8);
        let state = app.world.resource::<FloraState>();
        assert!(
            (10..45).contains(&state.climbers),
            "{} of 60 oaks carry a climber",
            state.climbers
        );
        assert_eq!(state.climbing.len(), state.climbers);
        // None of them stands in a cell: they are on the trunks only.
        let climbing = |n: &str| {
            state
                .kinds
                .iter()
                .any(|s| s.genome.name == n && s.pattern == Pattern::Trunks)
        };
        assert!(placed(&app).iter().all(|(n, _)| !climbing(n)));
        // The same trees carry the same climbers on the next visit.
        let before = state.climbers;
        app.world.resource_mut::<FloraState>().dirty = true;
        app.update_n(2);
        assert_eq!(app.world.resource::<FloraState>().climbers, before);
    }

    #[test]
    fn a_circle_left_alone_moves_with_the_world_and_nothing_is_regrown() {
        let mut app = app(Biome::Temperate, None);
        app.add_message::<WorldShift>()
            .add_systems(Update, follow_world_shift.before(stream_wild_flora));
        app.world.resource_mut::<WildFlora>().keep_clear = vec![KeepClear {
            center: DVec3::new(30.0, 0.0, 40.0),
            radius: 12.0,
        }];
        app.update_n(6);
        let inside = |app: &App, c: DVec3| {
            placed(app)
                .iter()
                .filter(|(_, p)| DVec2::new(p.x - c.x, p.z - c.z).length() < 12.0)
                .count()
        };
        assert_eq!(inside(&app, DVec3::new(30.0, 0.0, 40.0)), 0);
        let before = placed(&app).len();
        assert!(before > 100);
        // The world re-centres: the circle is the same place, 500 m off in the new frame.
        let by = DVec3::new(-500.0, 0.0, 250.0);
        app.world.write_message(WorldShift::translate(by));
        for mut t in app
            .world
            .query::<&mut GlobalTransform>()
            .iter_mut(&mut app.world)
        {
            *t = GlobalTransform::from(Transform::from_translation(t.translation() + by));
        }
        app.update_n(6);
        let circle = app.world.resource::<WildFlora>().keep_clear[0].center;
        assert!((circle - DVec3::new(-470.0, 0.0, 290.0)).length() < 1e-6);
        // What was laid out stayed (the circle moving is no change of setting), and the
        // circle is still bare where it now is.
        assert_eq!(placed(&app).len(), before);
        assert_eq!(inside(&app, circle), 0);
    }

    #[test]
    fn lower_quality_grows_fewer_plants_less_far() {
        // The plants of the near grid: trees are laid out to the skyline at any quality.
        let near = |app: &App| -> Vec<(String, DVec3)> {
            let state = app.world.resource::<FloraState>();
            let low = |name: &str| {
                let kind = state.kinds.iter().find(|k| k.genome.name == name);
                kind.is_some_and(|k| !tall(&k.genome))
            };
            placed(app).into_iter().filter(|(n, _)| low(n)).collect()
        };
        let grown = |preset| {
            let mut app = app(Biome::Temperate, None);
            app.insert_resource(Scalability::preset(preset));
            app.update_n(6);
            let cam = DVec3::new(0.0, 0.0, 20.0);
            let near = near(&app);
            let far = near
                .iter()
                .map(|(_, p)| DVec2::new(p.x - cam.x, p.z - cam.z).length())
                .fold(0.0, f64::max);
            (near.len(), far)
        };
        use engine_world::QualityPreset::{High, Low, Medium, Ultra};
        let (low, medium, high, ultra) = (grown(Low), grown(Medium), grown(High), grown(Ultra));
        // Cells are 16 m, so the furthest plant is within a cell's diagonal of the reach.
        assert!(
            low.1 < 32.0 + 23.0 && medium.1 < 48.0 + 23.0,
            "{low:?} {medium:?}"
        );
        assert!(high.1 > 64.0, "{high:?}");
        // A third of the plants on a quarter of the ground; six tenths on half of it.
        assert!(
            low.0 * 6 < high.0 && medium.0 * 2 < high.0,
            "{low:?} {medium:?} {high:?}"
        );
        assert!(low.0 > 20 && low.0 < medium.0);
        assert_eq!(ultra, high);
        // Changing it in play grows everything again at the new setting.
        let mut app = app(Biome::Temperate, None);
        app.update_n(6);
        assert_eq!(near(&app).len(), high.0);
        app.insert_resource(Scalability::preset(Low));
        app.update_n(6);
        assert_eq!(near(&app).len(), low.0);
    }

    #[test]
    fn tall_plants_far_off_stand_alone_for_the_renderer_to_draw_as_impostors() {
        let mut desert = app(Biome::Desert, None);
        desert.update_n(10);
        let (alone, parts, far) = {
            let state = desert.world.resource::<FloraState>();
            (
                state.far_alone,
                state.alone.values().map(|a| a.1.len()).sum::<usize>(),
                state.by_lod[LODS - 1].0,
            )
        };
        // Hundreds of Joshua trees and cacti beyond the middle distance, each an entity (or
        // two: stems and leaves) of its own, with no row: the renderer's impostors are for
        // single meshes.
        assert!(alone > 100 && alone <= far, "{alone} alone of {far} far");
        assert!(parts >= alone, "{parts} parts of {alone}");
        let mut alone_drawn = desert
            .world
            .query_filtered::<&MeshRenderer, Without<MeshInstances>>();
        assert_eq!(alone_drawn.iter(&desert.world).count(), parts);
        assert!(alone_drawn.iter(&desert.world).all(|r| !r.cast_shadows));
        // A tall kind's rows carry no tint: its shade is grown into the individual.
        let mut rows = desert.world.query::<(&MeshInstances, &MeshRenderer)>();
        assert!(rows.iter(&desert.world).count() > 0);
        assert!((shade_of(0, 3) - 0.93).abs() < 0.01 && (shade_of(2, 3) - 1.05).abs() < 0.01);
        // Switched off, they go back into rows and the lone entities are gone.
        desert.world.resource_mut::<WildFlora>().far_impostors = false;
        desert.update_n(10);
        let state = desert.world.resource::<FloraState>();
        assert_eq!((state.far_alone, state.alone.len()), (0, 0));
        // Without cards the far level stops at half the distance: fewer of them, all in rows.
        let rows_far = state.by_lod[LODS - 1].0;
        assert!(rows_far > 100 && rows_far < far, "{rows_far} of {far}");
        let mut alone_drawn = desert
            .world
            .query_filtered::<&MeshRenderer, Without<MeshInstances>>();
        assert_eq!(alone_drawn.iter(&desert.world).count(), 0);
    }

    #[test]
    fn tall_plants_keep_off_the_road_and_low_ones_come_up_at_its_edge() {
        // The road runs along z = 0, 6 m wide.
        for biome in [
            Biome::Desert,
            Biome::Temperate,
            Biome::DryHills,
            Biome::Downland,
        ] {
            let mut app = app(biome, None);
            app.update_n(8);
            let state = app.world.resource::<FloraState>();
            let size = |name: &str| {
                let kind = state.kinds.iter().find(|k| k.genome.name == name);
                size_of(&kind.unwrap().genome)
            };
            let all = placed(&app);
            let from_road = |p: &DVec3| p.z.abs() as f32 - 3.0;
            for (name, p) in &all {
                let clear = crate::road_clearance_m(size(name), 0.0);
                assert!(
                    from_road(p) >= clear - 1e-3,
                    "{name} {} m off",
                    from_road(p)
                );
            }
            // Nothing over head height within 5 m of the road; in the desert, where they
            // stand thickest, cacti and Joshua trees do in the next ten.
            let tall = |(n, _): &&(String, DVec3)| size(n) > 2.5;
            let near = all.iter().filter(tall).filter(|(_, p)| from_road(p) < 5.0);
            assert_eq!(near.count(), 0, "{biome:?}");
            let beside = all.iter().filter(tall).filter(|(_, p)| from_road(p) < 15.0);
            assert!(beside.count() > 0 || biome != Biome::Desert, "{biome:?}");
        }
        // Low things still grow right up to the trodden edge.
        let mut wood = app(Biome::Temperate, None);
        wood.update_n(8);
        let edge = placed(&wood)
            .iter()
            .filter(|(_, p)| p.z.abs() < 3.0 + 1.5)
            .count();
        assert!(edge > 0);
    }

    #[test]
    fn the_cost_line_names_the_heaviest_kinds() {
        let mut app = app(Biome::Temperate, None);
        app.init_resource::<Metrics>();
        app.update_n(8);
        let state = app.world.resource::<FloraState>();
        assert!(state.triangles > 0);
        let line = state.cost_line();
        assert!(
            line.starts_with(&format!("wild flora: {} plants", state.plants)),
            "{line}"
        );
        assert!(line.contains("; ") && line.contains("near "), "{line}");
        let metrics = format!("{:?}", app.world.resource::<Metrics>());
        assert!(metrics.contains("foliage.flora_triangles"), "{metrics}");
    }

    #[test]
    fn each_country_has_its_own_plants() {
        let mut desert = app(Biome::Desert, None);
        desert.update_n(6);
        let names: Vec<String> = placed(&desert).into_iter().map(|(n, _)| n).collect();
        assert!(names.iter().any(|n| n == "saguaro" || n == "barrel cactus"));
        assert!(names.iter().all(|n| n != "male fern" && n != "bluebell"));
        for biome in Biome::ALL {
            assert!(
                kinds_of(biome).len() >= 4,
                "{biome:?} has {:?}",
                kinds_of(biome)
            );
        }
    }

    #[test]
    fn tall_kinds_stand_out_to_the_skyline() {
        let mut desert = app(Biome::Desert, None);
        desert.update_n(8);
        let cam = DVec3::new(0.0, 0.0, 20.0);
        let far = |tall: bool| {
            let state = desert.world.resource::<FloraState>();
            let v = desert.world.resource::<WildFlora>().variants;
            state.layers[tall as usize]
                .cells
                .values()
                .flatten()
                .map(|p| {
                    let kind = &state.kinds[(p.slot / v) as usize].genome;
                    assert_eq!(super::tall(kind), tall, "{} in the wrong grid", kind.name);
                    let at = state.origin + p.offset;
                    DVec2::new(at.x - cam.x, at.z - cam.z).length()
                })
                .fold(0.0, f64::max)
        };
        // Flowers and rosettes stop within a cell of the near reach; cacti and Joshua trees
        // carry on to the far one.
        assert!(far(false) < 64.0 + 23.0, "{}", far(false));
        assert!(
            far(true) > 600.0 && far(true) < 800.0 + 91.0,
            "{}",
            far(true)
        );
        let names: Vec<String> = placed(&desert).into_iter().map(|(n, _)| n).collect();
        assert!(names.iter().any(|n| n == "joshua tree"), "{names:?}");
        // A tree is drawn at its far level from where a flower would long be gone.
        let state = desert.world.resource::<FloraState>();
        let joshua = &state
            .kinds
            .iter()
            .find(|s| s.genome.name == "joshua tree")
            .unwrap()
            .genome;
        assert_eq!(lod_of(joshua, 15.0, 6.0, 20.0), 0);
        assert_eq!(lod_of(joshua, 50.0, 6.0, 20.0), 1);
        assert_eq!(lod_of(joshua, 200.0, 6.0, 20.0), 2);
        assert!(draw_distance(joshua, 64.0, 800.0, false) > 250.0);
        assert!(draw_distance(joshua, 64.0, 800.0, false) < 400.0);
        assert!(draw_distance(joshua, 64.0, 800.0, true) > 600.0);
        // Open country is laid out to the far reach, a wood to under half of it.
        assert_eq!(sight_of(0.0), 1.0);
        assert!(sight_of(0.15) > 0.99 && sight_of(0.9) < 0.5);
    }

    #[test]
    fn the_same_cell_grows_the_same_plants_every_visit() {
        let mut a = app(Biome::OldForest, None);
        a.update_n(6);
        let mut b = app(Biome::OldForest, None);
        b.update_n(6);
        let (mut pa, mut pb) = (placed(&a), placed(&b));
        let key =
            |x: &(String, DVec3)| (x.0.clone(), (x.1.x * 100.0) as i64, (x.1.z * 100.0) as i64);
        pa.sort_by_key(key);
        pb.sort_by_key(key);
        assert_eq!(pa.len(), pb.len());
        assert!(
            pa.iter()
                .zip(&pb)
                .all(|(x, y)| x.0 == y.0 && x.1.distance(y.1) < 1e-6)
        );
    }

    #[test]
    fn an_alien_world_grows_its_own_flora() {
        let mut app = app(Biome::Temperate, Some(AlienWorld::default()));
        app.update_n(6);
        let names: Vec<String> = placed(&app).into_iter().map(|(n, _)| n).collect();
        assert!(names.len() > 200, "{} plants", names.len());
        assert!(
            names
                .iter()
                .any(|n| n == "bell choir" || n == "lantern reed")
        );
        assert!(names.iter().all(|n| n != "male fern"));
        let state = app.world.resource::<FloraState>();
        assert!(!state.glow.is_empty(), "nothing glows");
    }

    #[test]
    fn switched_off_it_grows_nothing() {
        let mut app = app(Biome::Temperate, None);
        app.update_n(4);
        app.world.resource_mut::<WildFlora>().enabled = false;
        app.update_n(2);
        let state = app.world.resource::<FloraState>();
        assert!(state.layers.iter().all(|l| l.cells.is_empty()) && state.drawn.is_empty());
    }
}
