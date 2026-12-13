#![doc = include_str!("../README.md")]

pub mod api;
pub mod assets;
pub mod bone_wind;
pub mod cave;
pub mod cover;
pub mod demo;
pub mod ecology;
pub mod far_woods;
pub mod felling;
pub mod flora;
pub mod grass;
pub mod grass_wear;
pub mod growth;
pub mod hand_felling;
pub mod loading;
pub mod lod_fade;
pub mod meadow;
pub mod meshgen;
pub mod near_woods;
pub mod obscurance;
pub mod plant;
pub mod scenery;
pub mod scenery_tree;
pub mod season;
pub mod shadow_standin;
pub mod shift;
pub mod sim;
pub mod solids;
pub mod species;
pub mod squash;
pub mod stands;
pub mod visuals;
pub mod walkers;
pub mod wilds;
pub mod wind;

use engine_assets::Assets;
use engine_core::prelude::*;
use engine_render::Mesh;
use engine_world::WorldShiftAppExt;

pub use api::spawn_plant;
pub use ecology::{InRegion, RegionState, RegionStats};
pub use far_woods::{FarWoods, KeepClear};
pub use felling::{ChopResult, FallingTree, FoliageCollider, LogPose, chop, fell_tree};
pub use loading::FoliageLoading;
pub use near_woods::{NearWoods, NearWoodsLog, NearWoodsTree};
pub use plant::{
    Disturbance, EcologyRegion, EcologySettings, FelledLog, Genes, Plant, PlantStage,
    RegionHistory, ResourceSource,
};
pub use scenery_tree::{RetireTree, SceneryTree, StreamedTree};
pub use season::FoliageSeason;
pub use species::{
    Bloom, Glow, Layer, Need, PlantForm, PlantLibrary, PlantSpecies, SpeciesId, Tolerance,
};
pub use wilds::{WildChunk, WildGrass};

/// Where to ask a ground for the point under world X/Z, given a height near it (`hint`).
///
/// A planet's ground answers along the radial line through the point asked, which leans off
/// the vertical away from the pole: asked from 10 km up 40 km out, it answered for ground
/// 60 m aside, and trees and grass stood on the tops of road cuttings' banks, in the air
/// over the road. So: ask from a little over the hint, then once more from just over the
/// ground found.
pub(crate) fn ground_probe(
    g: &engine_world::Ground,
    x: f64,
    z: f64,
    hint: f64,
) -> Option<engine_core::math::DVec3> {
    use engine_core::math::DVec3;
    let h = g.height(DVec3::new(x, hint + 300.0, z))?;
    Some(DVec3::new(x, h + 2.0, z))
}

/// How far from a road's edge a plant `height_m` tall may stand, meters.
///
/// A road is walked and ridden: its shoulder is trodden bare and the soil under it packed
/// hard for meters out, and what is tall enough to be in the way is cut back. So plants
/// stand off by their height, the way real waysides are zoned: mat-forming things ankle high
/// (plantain, daisies, small fungi) come up at the very edge, knee-high flowers from 1.5 m,
/// shrubs and head-high plants from 3 m, and nothing with a trunk within 5 m, a tall tree
/// 10 m. `roll` (0..1, the plant's own) sets it back up to half as far again, so the first
/// trees don't stand in a ruled line.
pub fn road_clearance_m(height_m: f32, roll: f32) -> f32 {
    /// (height, clearance): eased between, held beyond the ends.
    const ZONES: [(f32, f32); 5] = [
        (0.3, 0.6),
        (0.45, 1.5),
        (1.0, 3.0),
        (2.5, 5.0),
        (22.5, 10.0),
    ];
    let clear = match ZONES.iter().position(|z| height_m < z.0) {
        Some(0) => ZONES[0].1,
        None => ZONES[ZONES.len() - 1].1,
        Some(i) => {
            let (a, b) = (ZONES[i - 1], ZONES[i]);
            a.1 + (b.1 - a.1) * (height_m - a.0) / (b.0 - a.0)
        }
    };
    // The trodden edge is the same for every low plant; taller ones stand raggedly.
    clear * (1.0 + 0.5 * roll.clamp(0.0, 1.0) * (clear > ZONES[0].1) as u8 as f32)
}

/// A plant's own [`road_clearance_m`] roll, from where it stands.
pub(crate) fn road_roll(x: f64, z: f64) -> f32 {
    engine_core::math::hash01(
        (x * 4.0).floor() as i64,
        0,
        (z * 4.0).floor() as i64,
        0x70ad,
    )
}

/// Foliage & ecology: procedural trees, bushes, grass, flowers and glowing mushrooms that grow,
/// compete for water, light, soil and minerals, spread their seeds, can be chopped down and
/// burnt, and grow back. See the crate docs.
pub struct FoliagePlugin;

impl Plugin for FoliagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlantLibrary>()
            .init_resource::<EcologySettings>()
            .init_resource::<FoliageSeason>()
            .init_resource::<ecology::GrowthClock>()
            .init_resource::<assets::FoliageVisuals>()
            .init_resource::<engine_render::PlantWindMeshes>()
            .init_resource::<engine_render::PlantWindSpecies>()
            .init_resource::<loading::FoliageLoading>()
            .init_resource::<lod_fade::LodFades>()
            .init_resource::<visuals::GlowLights>()
            .init_resource::<FarWoods>()
            .init_resource::<cover::CoverPainted>()
            .init_resource::<far_woods::FarWoodsState>()
            .init_resource::<NearWoods>()
            .init_resource::<near_woods::NearWoodsState>()
            .init_resource::<WildGrass>()
            .init_resource::<wilds::WildState>()
            .init_resource::<flora::WildFlora>()
            .init_resource::<flora::FloraState>()
            .init_resource::<hand_felling::HandFelling>()
            .init_resource::<hand_felling::ChoppedSpots>()
            .shift_resource::<hand_felling::ChoppedSpots>()
            .shift_resource::<lod_fade::LodFades>()
            .add_message::<engine_world::DamageEvent>()
            .add_message::<engine_world::WorldImpulse>()
            .add_message::<engine_world::NoiseEvent>()
            .add_message::<engine_world::GroundContact>()
            .add_message::<engine_world::TerrainChanged>()
            .register_resource::<PlantLibrary>(
                "Plant species: looks, size, growth speed, needs (water, light, nutrients, minerals, \
                 temperature as tolerance curves), seeding, glow, fuel and toughness. Edit to tune a \
                 species live; add new ones with foliage.define_species.",
            )
            .register_resource::<hand_felling::HandFelling>(
                "Felling by hand: grown trees within offer_radius_m of the player offer verb (E); \
                 each press is one axe blow, a grown tree takes `blows` (bigger ones more, at most \
                 max_blows). enabled = false turns it off.",
            )
            .register_resource::<EcologySettings>(
                "Ecology speed (simulated years per second), pause, and draw distances for small \
                 plants, simplified and distant trees, and scenery trees (meters).",
            )
            .register_resource::<FarWoods>(
                "Cheap 3D woods from start_m to end_m (meters from the camera) wherever the \
                 terrain's ForestCover says the land is wooded: crossed crown cards in streamed \
                 cells, spaced wider with distance. Ground under placed scenery trees is left to \
                 them; keep_clear leaves more circles alone.",
            )
            .register_resource::<NearWoods>(
                "Real scenery trees planted inside the far woods' start_m wherever the terrain's \
                 ForestCover says the land is wooded (spacing_m apart in a closed wood, in \
                 streamed cells of cell_m), so walking into painted forest finds trees all round.",
            )
            .register_resource::<WildGrass>(
                "Wild grass, herbs and flowers on the open country beyond the ecology regions, \
                 wherever the world's biome map says what country it is (feather grass on the \
                 steppe, flowery turf on the downs, reeds in the marshes, heather on the moors), \
                 in streamed chunks of chunk_m out to reach_m; keep_clear leaves circles alone.",
            )
            .register_resource::<flora::WildFlora>(
                "Wild flora: the plant generator's kinds (ferns, fungi, flowers, cacti, palms, \
                 whole trees, climbers up tree trunks) scattered by biome round the camera; \
                 `enabled`, `density`, `reach_m` for small plants and `far_reach_m` for trees, \
                 palms and great cacti (`far_impostors`: far ones one entity each, so the \
                 renderer draws them as impostors), `alien` for another world's flora",
            )
            .register_resource::<FoliageSeason>(
                "The time of year plants show (day_of_year, 100 ≈ 10 April, 290 ≈ 17 October; \
                 midsummer by default), or follow_weather to take the weather's calendar: \
                 deciduous trees leaf out, turn and drop their leaves, ferns and flowers die back, \
                 grass turns to straw.",
            )
            .register_component::<Plant>(
                "A plant: species, size 0..1, age (years), health, vigor, what limits it, stage \
                 (alive, stump, dead, burnt), genes and chop damage. Spawn with foliage.plant.",
            )
            .register_component::<EcologyRegion>(
                "An area where plants grow, compete and spread on their own: size (meters), species \
                 that seed in, sky light, base soil moisture/nutrients/minerals, history to prewarm \
                 (grow years, clear-cut or burn), time scale.",
            )
            .register_component::<ResourceSource>(
                "Adds water, nutrients or minerals to the soil around it (a spring, a mineral pool, \
                 compost; negative for a dry ridge), fading to zero at radius_m meters.",
            )
            .register_component::<FelledLog>(
                "A fallen tree lying on the ground; rots away over rot_years, feeding the soil.",
            )
            .register_component::<LogPose>("Which way a log fell (yaw, radians) and the tree's genes.")
            .register_component::<demo::GroundCover>(
                "Forest or cave floor laid over the ground, textured from the soil and plants on it \
                 (leaf litter, needles, moss where wet, ash where burnt, packed earth on the trail, \
                 mud round pools, mineral crust where mineral water soaks in), with debris scattered.",
            )
            .register_component::<scenery::Rock>(
                "A procedural boulder, stone or pebble (scale = size in meters), sunk bury_m into the \
                 ground cover, with moss on top, lichen and a wet line below water_m.",
            )
            .register_component::<cave::CaveChamber>(
                "A cave's rock chamber seen from inside (origin = floor center): sculpted walls and \
                 a vaulted roof with stalactites and stalagmites, open at the floor and at a mouth \
                 in the -Z wall; moss and lichen only in the mouth's daylight.",
            )
            .register_component::<SceneryTree>(
                "A static tree with a species' looks for painted landscapes (whole valleys of \
                 them): no growth, seeding, fire or felling and no collider; it draws near, far \
                 or distant detail by camera distance and follows the season.",
            )
            .register_component::<growth::GrowingPlant>(
                "A plant grown from a growth graph (preset strawberry or sapling, or graph: a \
                 PlantGraph of stems, leaves, flowers and fruit generators), aged age_days and \
                 moving on days_per_second (a time-lapse); repeat starts it again from seed.",
            )
            .register_component::<scenery::LitterPiece>(
                "Scattered twig, branch, cone, leaves or reeds; hidden beyond draw_distance_m.",
            )
            .register_component::<demo::DemoFelling>(
                "Showcase: fells the nearest mature tree in a ring around it every every_secs seconds.",
            );
        engine_render::RenderAppExt::add_render_feature(app, scenery::SceneryFeature::default());
        // Unless rendering is off, the renderer wants the ground layers on its first frame.
        if !app
            .world
            .contains_resource::<engine_render::RenderDisabled>()
        {
            scenery::start_painting_ground_layers();
        }
        api::register(app);

        app.add_systems(First, loading::measure_frames)
            .add_systems(
                PreUpdate,
                // Unordered: plants a build spawns carry their region already, and a build
                // counts every source there is. The build is queued only while there is one
                // (it lands at the schedule's end).
                (
                    api::apply_new_sources,
                    ecology::regions_to_build
                        .pipe(engine_core::schedule::queue_when(ecology::init_regions)),
                    ecology::assign_regions,
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    demo::demo_felling_due
                        .pipe(engine_core::schedule::queue_when(demo::run_demo_felling))
                        .in_set(SimSet::Gameplay),
                    (
                        felling::damage_due
                            .pipe(engine_core::schedule::queue_when(felling::damage_work)),
                        felling::update_falling_trees,
                        felling::place_logs,
                        felling::release_grass_presses,
                    )
                        .chain()
                        .in_set(SimSet::PostPhysics),
                    (
                        ecology::react_to_fire,
                        ecology::scorch_small_plants,
                        ecology::trample,
                        ecology::follow_terrain,
                        ecology::grow_plants,
                        ecology::advance_regions
                            .pipe(engine_core::schedule::queue_when(ecology::ecology_step)),
                    )
                        .chain()
                        .in_set(SimSet::Environment),
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    shift::follow_world_shift,
                    far_woods::follow_world_shift,
                    near_woods::follow_world_shift,
                    wilds::follow_world_shift,
                    flora::scatter::follow_world_shift,
                )
                    .in_set(engine_world::WorldShiftSet::Apply),
            )
            .add_systems(
                Update,
                (
                    (felling::stream_tree_colliders, felling::sync_tree_colliders).chain(),
                    solids::stream_scenery_tree_solids,
                    demo::plant_edge_belts,
                    season::follow_weather_calendar,
                    (
                        grass::sync_region_grass,
                        grass_wear::wear_grass,
                        obscurance::publish_cover,
                    )
                        .chain(),
                    (walkers::bend_grass_for_walkers, walkers::leave_grass_wakes).chain(),
                    cover::paint_ground_cover
                        .after(grass_wear::wear_grass)
                        .run_if(resource_exists::<engine_world::GroundCover>)
                        .run_if(resource_exists::<engine_world::FocusPoints>),
                    (
                        (wilds::stream_wild_grass, wilds::follow_season).chain(),
                        flora::scatter::stream_wild_flora,
                    ),
                    felling::remove_orphan_colliders,
                    ecology::drop_unloaded_regions,
                    scenery::drop_unloaded_covers,
                    (
                        hand_felling::chop_pressed
                            .pipe(engine_core::schedule::queue_when(hand_felling::chop_work)),
                        hand_felling::offer_chops,
                    )
                        .chain(),
                    cave::sync_chamber_colliders,
                    (
                        scenery::scenery_due
                            .pipe(engine_core::schedule::queue_when(scenery::build_scenery)),
                        scenery::cull_debris,
                        assets::ensure_species_visuals,
                        bone_wind::register_bone_wind,
                        season::apply_season_colors,
                        season::apply_litter_color,
                        lod_fade::begin_fades,
                        visuals::sync_plant_visuals,
                        growth::grow_plants,
                        scenery_tree::sync_scenery_trees,
                        lod_fade::advance_fades,
                        scenery_tree::retire_scenery_trees,
                        far_woods::stream_far_woods,
                        far_woods::fade_far_cells,
                        (
                            near_woods::stream_near_woods,
                            near_woods::drop_near_woods_logs,
                        )
                            .chain(),
                        visuals::sync_log_visuals,
                        squash::press_fallen_crowns,
                        shadow_standin::sync_shadow_standins,
                        visuals::update_glow_lights,
                        visuals::pulse_glow,
                    )
                        .chain()
                        .run_if(resource_exists::<Assets<Mesh>>),
                )
                    .in_set(UpdateSet::Logic),
            );
    }
}
