//! Components and resources: plants, their genes and life stage, ecology regions, resource
//! sources (springs, mineral pools) and felled logs.

use engine_core::prelude::*;

use crate::species::{Layer, Need, SpeciesId};

/// Per-plant variation, inherited from the parent with small mutations. Two oaks never look or
/// behave quite the same, and a population on dry ground drifts toward drought-tolerant genes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Genes {
    /// Growth speed multiplier (≈ 0.75..1.25).
    pub vigor: f32,
    /// Mature height multiplier (≈ 0.75..1.25).
    pub height: f32,
    /// Crown width multiplier (≈ 0.75..1.25).
    pub crown: f32,
    /// Leaf color shift toward the species' accent color, -1..1.
    pub hue: f32,
    /// Drought tolerance: shifts the water need down (positive) or up, -1..1.
    pub drought: f32,
    /// Shade tolerance: shifts the light need down (positive) or up, -1..1.
    pub shade: f32,
    /// Which mesh variant draws it.
    pub variant: u8,
    /// Lean of the whole plant, radians (trees reaching for light, wind-bent pines).
    pub lean: f32,
    /// Direction of the lean, radians around +Y.
    pub lean_dir: f32,
    /// Its region's season zone (`crate::assets::SEASON_ZONE_DAYS`): 0 keeps the calendar.
    pub season_zone: u8,
}

impl Default for Genes {
    fn default() -> Self {
        Self {
            vigor: 1.0,
            height: 1.0,
            crown: 1.0,
            hue: 0.0,
            drought: 0.0,
            shade: 0.0,
            variant: 0,
            lean: 0.0,
            lean_dir: 0.0,
            season_zone: 0,
        }
    }
}

impl Genes {
    /// Random genes for a plant with no parent (seed rain, hand planting).
    pub fn random(rng: &mut Rng) -> Self {
        Self {
            vigor: rng.range(0.85, 1.15),
            height: rng.range(0.82, 1.18),
            crown: rng.range(0.82, 1.18),
            hue: rng.range(-1.0, 1.0),
            drought: rng.range(-0.4, 0.4),
            shade: rng.range(-0.4, 0.4),
            variant: rng.next_u32() as u8,
            lean: rng.range(0.0, 0.06),
            lean_dir: rng.range(0.0, TAU),
            season_zone: 0,
        }
    }

    /// A child's genes: the parent's, mutated a little.
    pub fn inherit(&self, rng: &mut Rng) -> Self {
        let m =
            |v: f32, s: f32, lo: f32, hi: f32, rng: &mut Rng| (v + rng.range(-s, s)).clamp(lo, hi);
        Self {
            vigor: m(self.vigor, 0.08, 0.7, 1.3, rng),
            height: m(self.height, 0.08, 0.7, 1.3, rng),
            crown: m(self.crown, 0.08, 0.7, 1.3, rng),
            hue: m(self.hue, 0.35, -1.0, 1.0, rng),
            drought: m(self.drought, 0.15, -1.0, 1.0, rng),
            shade: m(self.shade, 0.15, -1.0, 1.0, rng),
            variant: rng.next_u32() as u8,
            lean: rng.range(0.0, 0.06),
            lean_dir: rng.range(0.0, TAU),
            season_zone: self.season_zone,
        }
    }
}

/// Where a plant is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum PlantStage {
    /// Alive and growing (`Plant::size` says how big).
    #[default]
    Alive,
    /// Felled: only the stump is left. Resprouting species grow back from it.
    Stump { years: f32 },
    /// Died standing (drought, shade, old age, trampling): a dry snag or wilted clump.
    Dead { years: f32 },
    /// Burnt by fire: a charred snag that eventually collapses.
    Burnt { years: f32 },
}

impl PlantStage {
    pub fn is_alive(&self) -> bool {
        matches!(self, PlantStage::Alive)
    }
}

/// Light at the foot of a tree's crown ([`Plant::low_light`]) above which its lower branches
/// live: it grows an open-grown crown.
pub const OPEN_GROWN_LIGHT: f32 = 0.5;

/// A living (or dead, or chopped) plant. Put it on an entity with a `Transform` at the base of
/// the plant; the foliage module grows it, spreads its seeds, draws it and reacts to chopping
/// and fire. Spawn plants with [`crate::spawn_plant`] or the `foliage.plant` API.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct Plant {
    pub species: SpeciesId,
    pub age_years: f32,
    /// 0..1 fraction of mature size.
    pub size: f32,
    /// 0..1. Falls when conditions are poor; the plant dies near 0.
    pub health: f32,
    /// 0..1 how good conditions were at the last ecology step.
    pub vigor: f32,
    /// What held it back the most at the last ecology step.
    pub limiting: Need,
    pub stage: PlantStage,
    pub genes: Genes,
    /// Chop damage taken so far (see `PlantSpecies::toughness`).
    pub chop_damage: f32,
    /// 0..1: light reaching the foot of its crown (a third of the way up), slow to come back
    /// once lost: a tree whose lower branches had light keeps them, one shaded by its
    /// neighbors sheds them and does not grow them again ([`Plant::open_grown`]).
    pub low_light: f32,
}

impl Default for Plant {
    fn default() -> Self {
        Self {
            species: SpeciesId(0),
            age_years: 0.0,
            size: 0.05,
            health: 1.0,
            vigor: 1.0,
            limiting: Need::None,
            stage: PlantStage::Alive,
            genes: Genes::default(),
            chop_damage: 0.0,
            low_light: 1.0,
        }
    }
}

impl Plant {
    pub fn new(species: SpeciesId, size: f32, genes: Genes) -> Self {
        Self {
            species,
            size,
            genes,
            ..Default::default()
        }
    }

    /// Current height, meters.
    pub fn height(&self, species: &crate::species::PlantSpecies) -> f32 {
        species.max_height_m * self.size * self.genes.height
    }

    /// Current crown radius, meters.
    pub fn crown_radius(&self, species: &crate::species::PlantSpecies) -> f32 {
        species.crown_radius_m * self.size.max(0.05) * self.genes.crown
    }

    /// Grown in the open (at a forest's edge, in a clearing, alone in a field): its crown
    /// reaches far down the trunk, as an open-grown tree's does (live crown ratio 0.6-1.0
    /// against 0.2-0.6 in a closed stand), not a forest tree's high crown on a bare bole.
    pub fn open_grown(&self) -> bool {
        self.low_light > OPEN_GROWN_LIGHT
    }

    /// Mature enough to make seeds.
    pub fn is_mature(&self) -> bool {
        self.stage.is_alive() && self.size > 0.55
    }
}

/// An area where plants grow, compete and spread on their own: a forest, a meadow, a cave.
///
/// Soil moisture, nutrients and minerals come from this region's base values with patchy
/// noise, plus every [`ResourceSource`] inside it, plus live wetness from rain (the weather's
/// `SurfaceLayers`) and the ground surface material (rock holds little water, soil a lot).
/// Light comes from `sky_light` minus the shade of taller plants. Temperature comes from the
/// weather and any heat (fire) at the plant.
///
/// Regions far from the player stop simulating and catch up (in coarse steps) when the player
/// returns, so a planet full of forests costs nothing until you visit one.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct EcologyRegion {
    /// Half size along world X and Z, meters.
    pub half_extents: [f32; 2],
    /// Elliptical (with a ragged, natural edge) instead of rectangular.
    pub round: bool,
    /// Circles where nothing grows: ponds, paths, building plots. Local `[x, z, radius]` in
    /// meters from the region's center.
    pub keep_clear: Vec<[f32; 3]>,
    /// Circles kept free of trees and shrubs, though ground plants still grow there: sight
    /// lines, the view from a bench. Local `[x, z, radius]` like `keep_clear`. Crowns that
    /// grow into one below [`CLEAR_HEIGHT_M`] are cut back too ([`EcologyRegion::brushing`]).
    pub sight_lines: Vec<[f32; 3]>,
    /// Circles kept clear of branches below [`CLEAR_HEIGHT_M`]: a trail's brushed corridor.
    /// Local `[x, z, radius]` like `keep_clear`.
    pub corridors: Vec<[f32; 3]>,
    /// Soil grid cell size, meters.
    pub cell_m: f32,
    /// Species that can arrive from outside on the wind or with animals (names).
    pub species: Vec<String>,
    /// Seeds per hectare per year that arrive from outside, so bare ground recolonizes.
    pub seed_rain: f32,
    /// Light reaching the ground before plants shade it (1 open sky, 0.02 deep cave).
    pub sky_light: f32,
    /// Base soil moisture, nutrients and minerals, 0..1.
    pub moisture: f32,
    pub nutrients: f32,
    pub minerals: f32,
    /// 0..1: how patchy the soil is.
    pub patchiness: f32,
    /// Most plants per layer (canopy, understory, ground).
    pub max_plants: [u32; 3],
    /// Simulated years per ecology step.
    pub step_years: f32,
    /// Multiplies the global growth speed in this region only (a time-lapse plot in a
    /// showcase, an enchanted grove). 1 = normal speed.
    pub time_scale: f32,
    /// Stop simulating when the nearest focus is farther than this, meters.
    pub active_radius_m: f32,
    /// History simulated once when the region first runs (an old-growth forest, a clearing
    /// cut years ago).
    pub history: RegionHistory,
    pub seed: u64,
}

impl Default for EcologyRegion {
    fn default() -> Self {
        Self {
            half_extents: [40.0, 40.0],
            round: false,
            keep_clear: Vec::new(),
            sight_lines: Vec::new(),
            corridors: Vec::new(),
            cell_m: 2.0,
            species: Vec::new(),
            seed_rain: 2.0,
            sky_light: 1.0,
            moisture: 0.4,
            nutrients: 0.45,
            minerals: 0.0,
            patchiness: 0.5,
            max_plants: [600, 600, 3000],
            step_years: 0.25,
            time_scale: 1.0,
            active_radius_m: 1500.0,
            history: RegionHistory::default(),
            seed: 1,
        }
    }
}

impl EcologyRegion {
    /// Whether a plant of `layer` may take root at `local` (meters from the region's center):
    /// only ground plants grow in the sight lines.
    pub fn may_root(&self, layer: Layer, local: DVec2) -> bool {
        layer == Layer::Ground
            || !self
                .sight_lines
                .iter()
                .any(|c| local.distance(DVec2::new(c[0] as f64, c[1] as f64)) < c[2] as f64)
    }
}

/// Headroom kept under branches over a trail or a sight line, meters. Hiking trails are cleared
/// 2.5 m high and anything reaching in below is cut (US Forest Service, *Trail Construction
/// and Maintenance Notebook*, "Clearing and Brushing").
pub const CLEAR_HEIGHT_M: f32 = 2.5;

/// What the keepers of a trail or a view do to a woody plant growing into it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Brushing {
    Keep,
    /// A shrub cut back to this size, its crown just outside.
    CutBack(f32),
    /// Cut at the ground: a young tree (crews fell those rather than prune more than half a
    /// tree away), or a shrub too close to keep (it may sprout again from the stump).
    CutDown,
    /// A grown tree whose high crown clears the corridor but which grew up in the open, its
    /// branches reaching down the trunk into it: its low limbs are sawn off ("pruned up", as
    /// crews do along a trail), so it carries a forest tree's high crown from now on.
    PruneUp,
}

impl EcologyRegion {
    /// Whether a living plant at `local` (meters from the region's center) reaches into a
    /// trail's corridor or a sight line below [`CLEAR_HEIGHT_M`], and what is done about it.
    /// Ground plants, and trees whose crowns start above the clearance, are left alone (unless
    /// grown in the open, their limbs low: [`Brushing::PruneUp`]).
    pub fn brushing(
        &self,
        species: &crate::species::PlantSpecies,
        plant: &Plant,
        local: DVec2,
    ) -> Brushing {
        if species.layer == Layer::Ground
            || (self.corridors.is_empty() && self.sight_lines.is_empty())
        {
            return Brushing::Keep;
        }
        let high = plant.height(species) * species.shape.crown_base >= CLEAR_HEIGHT_M;
        if high && !(species.is_tree() && plant.open_grown()) {
            return Brushing::Keep;
        }
        let room = self
            .corridors
            .iter()
            .chain(&self.sight_lines)
            .map(|c| local.distance(DVec2::new(c[0] as f64, c[1] as f64)) as f32 - c[2])
            .fold(f32::INFINITY, f32::min);
        let reach = plant.crown_radius(species);
        // (A shrub cut back to fit sits right at the edge; rounding leaves it there.)
        if reach <= room + 0.01 {
            return Brushing::Keep;
        }
        if high {
            return Brushing::PruneUp;
        }
        let fits = room / (species.crown_radius_m * plant.genes.crown).max(1e-3);
        if species.is_tree() || fits < 0.15 {
            Brushing::CutDown
        } else {
            Brushing::CutBack(fits)
        }
    }
}

/// What happened to a region before the game starts. Simulated in coarse steps when the region
/// first runs: grow for `grow_years`, apply `disturbance`, then grow `years_since` more.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RegionHistory {
    pub grow_years: f32,
    pub disturbance: Disturbance,
    pub years_since: f32,
    /// Plant this many random seedlings per layer before growing (a head start).
    pub initial_plants: [u32; 3],
}

/// Something that cleared part of a region in its history.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum Disturbance {
    #[default]
    None,
    /// Every tree within `radius` of `center` (local X/Z offset) was felled.
    ClearCut { center: [f32; 2], radius: f32 },
    /// Fire burnt everything within `radius`.
    Burn { center: [f32; 2], radius: f32 },
    /// A storm threw down the big trees within `radius`: uprooted or snapped, their trunks
    /// lying downwind (toward `toward_deg`, degrees from +X toward +Z) where they fell, the
    /// canopy open above them. Its trunks lie as they would `years_ago` years after the storm
    /// (under about a year: still in their branches), however long the region has grown since.
    Windthrow {
        center: [f32; 2],
        radius: f32,
        toward_deg: f32,
        years_ago: f32,
    },
    /// Several of the above.
    Many(Vec<Disturbance>),
}

/// Adds water, nutrients or minerals to the soil around it: a spring, a mineral pool, a
/// compost heap, a dry rocky ridge (negative values). Levels are added at the center and fade
/// to zero at `radius_m`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct ResourceSource {
    pub radius_m: f32,
    pub water: f32,
    pub nutrients: f32,
    pub minerals: f32,
}

impl Default for ResourceSource {
    fn default() -> Self {
        Self {
            radius_m: 10.0,
            water: 0.5,
            nutrients: 0.0,
            minerals: 0.0,
        }
    }
}

/// Global ecology settings.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EcologySettings {
    /// Simulated years per second of world time. Real trees take decades; games compress it
    /// (the default grows an oak in about five hours of play). Time dilation applies on top.
    pub years_per_second: f32,
    /// Pause growth everywhere.
    pub paused: bool,
    /// Draw small plants (grass, flowers, ferns, mushrooms) up to this distance, meters.
    pub small_plant_distance_m: f32,
    /// Small plants beyond this distance use their simplified mesh, meters.
    pub small_plant_lod_distance_m: f32,
    /// Trees beyond this distance use their simplified mesh, meters, scaled by
    /// `0.5 + size`: a grown tree switches at 1.5× this (105 m by default), a sapling sooner.
    pub tree_lod_distance_m: f32,
    /// Trees and shrubs beyond this distance draw their middle level (the near crown's cards
    /// flat, the limbs without twigs: about a fifth of the triangles), meters, scaled like
    /// `tree_lod_distance_m` (24 m for a grown tree by default).
    pub tree_mid_distance_m: f32,
    /// Broadleaf trees and shrubs within this distance draw their crown leaf by leaf (in full
    /// leaf), meters, scaled like `tree_lod_distance_m` (12 m for a grown tree by default:
    /// past that a leaf is under about 6 pixels at 1080p, where the near crown's cards show
    /// the same leaves for a tenth of the triangles).
    pub tree_hero_distance_m: f32,
    /// Trees beyond this distance use their cheapest mesh (a trunk and a few big crown
    /// cards, a few hundred triangles), meters, scaled like `tree_lod_distance_m` (360 m for a
    /// grown tree by default): for valleys of scenery trees seen from afar.
    pub tree_distant_distance_m: f32,
    /// Scenery trees ([`crate::SceneryTree`]) beyond this distance are not drawn, meters (not
    /// scaled by size).
    pub scenery_tree_draw_distance_m: f32,
    /// Only trees this close to a `FocusPoints` focus have a trunk collider, meters (colliders
    /// stream in and out as the focus moves; every tree has one when there is no focus).
    pub collider_distance_m: f32,
    /// Scenery trees this close to a focus are solid (trunk and thick limbs,
    /// [`crate::solids`]), meters.
    pub tree_solid_distance_m: f32,
    /// Most catch-up years a far region simulates when the player returns.
    pub max_catch_up_years: f32,
    /// Draw each region's grass as GPU blades (`engine_render::GrassField`, fed from the
    /// ecology) instead of one mesh per tuft.
    pub gpu_grass: bool,
    /// With `gpu_grass`, draw a region's ferns as GPU fronds in a floor layer of their own
    /// (`grass::FloorLayer::Ferns`) instead of a mesh and an entity each.
    pub gpu_ferns: bool,
    /// With `gpu_grass`, grow the forest floor's herbs as several kinds (wood sorrel, woodruff,
    /// wood anemone, broad shade herbs; `grass::herb_kind`) instead of one, and lay twigs
    /// among its fallen leaves.
    pub herb_kinds: bool,
    /// Trees and shrubs sway on their wind skeletons (`meshgen::wind_bones`): trunk, limbs,
    /// branches and leaf sprays each at their own frequency, sprays twisting to show their
    /// undersides, through Rendering's `PlantWindMeshes`. Off: the whole plant sways as one.
    pub bone_wind: bool,
    /// Fixed ticks between gathering a region's ecology step and writing it back (at least
    /// 1): time for the step to finish on its worker so the frame doesn't wait for it. The
    /// same in every run, so the forest grows the same whatever the thread timing.
    pub step_write_back_ticks: u32,
    /// Further ticks a step its worker hasn't finished by then may take, landing at the first
    /// tick it is done, before the tick waits for it. 0: always land at the write-back tick,
    /// waiting if need be, so thread timing never changes the forest (tests, reproducible
    /// runs). Waiting held a frame 270-480 ms while zones loaded (lead's fortress traces,
    /// 2026-11-06: the step sat behind loading builds on a full pool).
    pub step_late_ticks: u32,
    /// Depth of the forest floor's relief drawn by parallax, meters (0: flat, as before round
    /// 76). Within about 14 m the ground's texture is marched along the view ray, so stones,
    /// leaves and crumbs stand up and hide what lies behind them instead of being painted flat.
    pub ground_parallax_m: f32,
}

impl Default for EcologySettings {
    fn default() -> Self {
        Self {
            years_per_second: 1.0 / 600.0,
            paused: false,
            small_plant_distance_m: 110.0,
            small_plant_lod_distance_m: 22.0,
            tree_lod_distance_m: 70.0,
            tree_mid_distance_m: 16.0,
            tree_hero_distance_m: 8.0,
            tree_distant_distance_m: 240.0,
            scenery_tree_draw_distance_m: 6000.0,
            collider_distance_m: 150.0,
            tree_solid_distance_m: 80.0,
            max_catch_up_years: 40.0,
            gpu_grass: true,
            gpu_ferns: true,
            herb_kinds: true,
            bone_wind: true,
            step_write_back_ticks: crate::ecology::WRITE_BACK_TICKS,
            step_late_ticks: crate::ecology::LATE_STEP_TICKS,
            ground_parallax_m: 0.025,
        }
        .with_ab_env()
    }
}

impl EcologySettings {
    /// `FOLIAGE_DISTANCES=hero=4,mid=10,lod=50,distant=200,small=60,smalllod=15` overrides
    /// these distances (meters), for A/B runs of one binary on the PC: the game itself doesn't
    /// set them.
    fn with_ab_env(mut self) -> Self {
        if let Ok(spec) = std::env::var("FOLIAGE_DISTANCES") {
            for kv in spec.split(',') {
                let Some((k, v)) = kv.split_once('=') else {
                    continue;
                };
                let Ok(v) = v.parse::<f32>() else { continue };
                match k {
                    "hero" => self.tree_hero_distance_m = v,
                    "mid" => self.tree_mid_distance_m = v,
                    "lod" => self.tree_lod_distance_m = v,
                    "distant" => self.tree_distant_distance_m = v,
                    "small" => self.small_plant_distance_m = v,
                    "smalllod" => self.small_plant_lod_distance_m = v,
                    _ => {}
                }
            }
        }
        self
    }
}

/// A felled tree lying on the ground (after it has fallen). It rots away over `rot_years`,
/// feeding the soil (a nurse log).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct FelledLog {
    pub species: SpeciesId,
    /// Years since it fell.
    pub years: f32,
    pub rot_years: f32,
    /// Size of the tree when it fell (0..1).
    pub size: f32,
    /// Thrown by the wind roots and all: its root plate stands up at the butt.
    pub uprooted: bool,
}

impl Default for FelledLog {
    fn default() -> Self {
        Self {
            species: SpeciesId(0),
            years: 0.0,
            rot_years: 12.0,
            size: 1.0,
            uprooted: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::species::PlantLibrary;

    #[test]
    fn trail_crews_cut_back_shrubs_and_fell_young_trees_but_leave_tall_crowns() {
        let library = PlantLibrary::default();
        let region = EcologyRegion {
            corridors: vec![[0.0, 0.0, 2.0]],
            ..Default::default()
        };
        let at = DVec2::new(3.0, 0.0);
        let plant = |name: &str, size: f32| {
            let mut p = Plant::new(library.id(name).unwrap(), size, Genes::default());
            p.genes.crown = 1.0;
            p.genes.height = 1.0;
            (library.get(p.species), p)
        };
        let (hazel, p) = plant("hazel", 1.0);
        let Brushing::CutBack(size) = region.brushing(hazel, &p, at) else {
            panic!("a hazel 1 m from the corridor stays whole");
        };
        assert!((size * hazel.crown_radius_m - 1.0).abs() < 0.05, "{size}");
        let (oak, young) = plant("oak", 0.3);
        assert_eq!(region.brushing(oak, &young, at), Brushing::CutDown);
        // A grown forest oak's crown starts well above head height: it may arch over the trail.
        let (_, mut grown) = plant("oak", 1.0);
        grown.low_light = 0.2;
        assert_eq!(region.brushing(oak, &grown, at), Brushing::Keep);
        // One grown in the open keeps limbs low down its trunk: those are sawn off.
        grown.low_light = 1.0;
        assert!(grown.open_grown());
        assert_eq!(region.brushing(oak, &grown, at), Brushing::PruneUp);
        let (fern, f) = plant("fern", 1.0);
        assert_eq!(
            region.brushing(fern, &f, DVec2::new(1.0, 0.0)),
            Brushing::Keep
        );
        // Far enough off, nothing is cut.
        assert_eq!(
            region.brushing(hazel, &p, DVec2::new(4.5, 0.0)),
            Brushing::Keep
        );
    }
}
