//! Drawing plants: each plant entity gets three child parts (stump/base, wood, foliage) whose
//! meshes and materials follow its life stage, size and distance to the camera.
//!
//! - Saplings use a slender young mesh; grown trees the full mesh; far trees a cheaper one.
//! - Small plants (grass, flowers, ferns, mushrooms) disappear beyond a distance.
//! - Stumps show only the base, dead trees stand as grey snags, burnt ones as charcoal.
//! - A few years on, bracket fungi fruit on snags, stumps and logs (near the camera), and
//!   logs grow mossier as they rot.
//! - Glowing species pick a brighter material the healthier and better fed they are, breathe
//!   slowly, and light their surroundings through a pool of point lights (one per cluster).

use std::collections::HashMap;

use engine_assets::{Assets, Handle};
use engine_core::prelude::*;
use engine_render::{Camera, Mesh, MeshRenderer, PointLight, StandardMaterial};

use crate::assets::{FoliageVisuals, GLOW_LEVELS, SpeciesVisual};
use crate::ecology::InRegion;
use crate::felling::{FallingTree, LOG_BARE_YEARS, LOG_GREEN_YEARS, LogPose};
use crate::grass::RegionGrass;
use crate::meshgen::tree::{LEAF_STEPS, LOG_MOSS, STUMP_WEATHER};
use crate::plant::{EcologySettings, FelledLog, Plant, PlantStage};
use crate::season::{FoliageSeason, Leafing, shift_days};
use crate::species::{Layer, PlantForm, PlantLibrary, PlantSpecies};

/// The drawn parts of a plant (child entities) and what they currently show.
///
/// A slot gets its entity the first time it shows something, and loses it again after
/// [`PART_DROP_PASSES`] full passes hidden: meadow grass, small plants beyond their draw
/// distance and bare winter crowns keep no entity, as Unreal's instanced foliage keeps no
/// object for an instance it culls. Before, every plant had three parts and two in three of
/// them were hidden: half of the forest's entities, walked every frame for nothing.
#[derive(Component, Debug, Clone)]
pub struct PlantVisual {
    pub parts: [Option<Entity>; 3],
    shown: [Option<(Handle<Mesh>, Handle<StandardMaterial>)>; 3],
    /// Full passes each slot's entity has been hidden and idle.
    hidden: [u8; 3],
}

/// Full passes (one every 8 frames) a hidden part waits before its entity goes: about four
/// seconds at 60 fps, so a camera turning back and forth over a draw distance doesn't churn.
pub const PART_DROP_PASSES: u8 = 32;

/// Marks the child entities that draw a plant.
#[derive(Component, Debug, Clone, Copy)]
pub struct PlantPart;

/// The bracket fungi drawn on a dead tree or a stump (a child entity, added the first time
/// the plant has some) and what they currently show.
#[derive(Component, Debug, Clone)]
pub struct PlantFungi {
    pub part: Entity,
    shown: Part,
}

/// What a drawn part shows: a mesh and its material, or nothing.
pub(crate) type Part = Option<(Handle<Mesh>, Handle<StandardMaterial>)>;

/// Bracket fungi are drawn this close to the camera.
pub const FUNGI_DISTANCE_M: f32 = 45.0;
/// Years after a tree dies (or is felled) before brackets fruit on it.
pub const FUNGI_YEARS: f32 = 2.5;
/// Share of a log's life after which it is too far gone to fruit.
pub const LOG_FUNGI_ROT_END: f32 = 0.85;
/// Moss cushions on logs are drawn this close to the camera (beyond it the moss stain on the
/// bark stands in for them).
pub const LOG_MOSS_DISTANCE_M: f32 = 90.0;

/// The plant's leaf material slot: its tint in its region's season zone.
fn tint_of(plant: &Plant) -> usize {
    crate::assets::slot_of(&plant.genes)
}

/// Brightness level of a glowing plant: health and how well fed it is.
pub fn glow_level(plant: &Plant) -> usize {
    let b = plant.health * 0.55 + plant.vigor * 0.45;
    ((b * GLOW_LEVELS as f32) as usize).min(GLOW_LEVELS - 1)
}

fn is_small(sp: &PlantSpecies) -> bool {
    matches!(
        sp.form,
        PlantForm::Grass | PlantForm::Flower | PlantForm::Fern | PlantForm::Mushroom
    )
}

/// The crown to draw for a share of leaves (`amount`, 0..1): the full crown, the nearest of
/// its thinned copies (`thin`, one per [`LEAF_STEPS`] step), or none once it is all but bare.
fn leafy(full: Option<Handle<Mesh>>, thin: &[Handle<Mesh>], amount: f32) -> Option<Handle<Mesh>> {
    let (mut shown, mut share) = (full, 1.0);
    for (&step, mesh) in LEAF_STEPS.iter().zip(thin) {
        if amount >= 0.5 * (share + step) {
            return shown;
        }
        (shown, share) = (Some(*mesh), step);
    }
    if amount >= 0.5 * share { shown } else { None }
}

/// What each part should draw on `day` of the year ([`FoliageSeason`]).
pub fn desired_parts(
    plant: &Plant,
    sp: &PlantSpecies,
    vis: &SpeciesVisual,
    distance: f32,
    settings: &EcologySettings,
    day: f32,
) -> [Part; 3] {
    let v = vis.variant_of(plant);
    let tint = tint_of(plant);
    let pair = |m: &Option<Handle<Mesh>>, mat: Handle<StandardMaterial>| m.map(|m| (m, mat));
    let height = plant.height(sp).max(0.1);
    let leafing = sp.seasons.map_or(Leafing::SUMMER, |s| {
        s.leafing(day, shift_days(&plant.genes))
    });
    if is_small(sp)
        && (distance > settings.small_plant_distance_m * (0.6 + 0.4 * (height / 1.0).min(2.5))
            || !leafing.shows(&plant.genes))
    {
        return [None, None, None];
    }
    match plant.stage {
        PlantStage::Alive => {
            let sapling = v.sapling_wood.is_some() && plant.size < 0.22;
            let lod = if is_small(sp) {
                distance > settings.small_plant_lod_distance_m * (0.6 + 0.4 * height.min(2.5))
            } else {
                distance > settings.tree_lod_distance_m * (0.5 + plant.size)
            };
            let distant = !is_small(sp)
                && distance > settings.tree_distant_distance_m * (0.5 + plant.size)
                && v.foliage_distant.is_some();
            let mid = !is_small(sp)
                && distance > settings.tree_mid_distance_m * (0.5 + plant.size)
                && v.foliage_mid.is_some();
            let glow =
                (!vis.glow.is_empty()).then(|| vis.glow[tint % vis.glow.len()][glow_level(plant)]);
            let leaves = glow.unwrap_or(vis.leaves[tint]);
            let leaves_far = glow.unwrap_or(vis.leaves_far[tint]);
            let amount = if is_small(sp) { 1.0 } else { leafing.amount };
            if sapling {
                let crown = leafy(v.sapling_foliage, &v.sapling_foliage_thin, amount);
                [None, pair(&v.sapling_wood, vis.bark), pair(&crown, leaves)]
            } else if distant {
                // The whole trunk stands in for the base too (swaying with the crown; it
                // barely moves near the ground).
                let crown = leafy(v.foliage_distant, &v.foliage_distant_thin, amount);
                [
                    None,
                    pair(&v.wood_distant, vis.bark),
                    pair(&crown, leaves_far),
                ]
            } else if lod && (v.wood_lod.is_some() || v.foliage_lod.is_some()) {
                let or = |a: &Option<Handle<Mesh>>, b: &Option<Handle<Mesh>>| a.or(*b);
                let (crown, leaves) = match v.foliage_lod {
                    Some(_) => (
                        leafy(v.foliage_lod, &v.foliage_lod_thin, amount),
                        leaves_far,
                    ),
                    None => (leafy(v.foliage, &v.foliage_thin, amount), leaves),
                };
                [
                    // A tree's far trunk reaches the ground and stands in for its stump.
                    match v.wood_lod {
                        Some(_) => pair(&v.foliage_dead_lod, vis.dead_leaves),
                        None => pair(&v.base, vis.bark_rigid),
                    },
                    pair(&or(&v.wood_lod, &v.wood), vis.bark),
                    pair(&crown, leaves),
                ]
            } else if mid {
                // The near crown's cards, flat, with the near leaf material: the same crown.
                let crown = leafy(v.foliage_mid, &v.foliage_mid_thin, amount);
                [
                    pair(&v.base, vis.bark_rigid),
                    pair(&v.wood_mid.or(v.wood), vis.bark),
                    pair(&crown, leaves),
                ]
            } else {
                // Up close, in full leaf, a broadleaf crown leaf by leaf.
                let hero = vis.leaves_hero.filter(|_| {
                    vis.glow.is_empty()
                        && amount >= 1.0
                        && distance < settings.tree_hero_distance_m * (0.5 + plant.size)
                });
                let crown = match (hero, v.foliage_hero) {
                    (Some(m), Some(mesh)) => Some((mesh, m[tint])),
                    _ => pair(&leafy(v.foliage, &v.foliage_thin, amount), leaves),
                };
                [
                    // Plants without a stump (ferns) draw their withered leaves in its place.
                    pair(&v.base, vis.bark_rigid)
                        .or_else(|| pair(&v.foliage_dead, vis.dead_leaves)),
                    pair(&v.wood, vis.bark),
                    crown,
                ]
            }
        }
        PlantStage::Stump { years } => {
            // The cut silvers, then rots and mosses over (cushions in the foliage's place).
            let step = STUMP_WEATHER[1..]
                .iter()
                .take_while(|(from, _)| years >= *from)
                .count();
            let (base, moss) = match step {
                0 => (v.base, None),
                n => (
                    v.base_weathered.get(n - 1).copied().or(v.base),
                    v.base_moss.get(n - 1).copied().flatten(),
                ),
            };
            [pair(&base, vis.bark_rigid), None, pair(&moss, vis.moss)]
        }
        PlantStage::Dead { years } => {
            let wood = if plant.size < 0.22 {
                &v.sapling_wood
            } else if years > 1.5 && v.snag.is_some() {
                // Twigs drop off a dead tree within a couple of years.
                &v.snag
            } else {
                &v.wood
            };
            if sp.is_woody() {
                [
                    pair(&v.base, vis.dead_bark),
                    pair(wood, vis.dead_bark),
                    if years < 1.0 {
                        // A broadleaf that died in the growing season keeps its leaves brown
                        // and shrivelled on the twigs for a while, but they curl and fall: a
                        // thin crown, thinning through the year. A conifer's dead needles
                        // redden and stay on about a year (no thinned copies: the whole crown).
                        let crown = if v.foliage_thin.is_empty() {
                            v.foliage
                        } else {
                            leafy(v.foliage, &v.foliage_thin, 0.6 * (1.0 - years))
                        };
                        pair(&crown, vis.dead_leaves)
                    } else {
                        None
                    },
                ]
            } else {
                // The whole plant withered: its fronds and last year's alike.
                [
                    pair(&v.foliage_dead, vis.dead_leaves),
                    None,
                    pair(&v.foliage, vis.dead_leaves),
                ]
            }
        }
        PlantStage::Burnt { .. } => {
            if sp.is_woody() {
                let wood = if plant.size < 0.22 {
                    &v.sapling_wood
                } else if v.snag.is_some() {
                    &v.snag
                } else {
                    &v.wood
                };
                [pair(&v.base, vis.burnt), pair(wood, vis.burnt), None]
            } else {
                [None, None, None]
            }
        }
    }
}

/// The bracket fungi a plant shows: on a snag or an old stump of a grown tree, near the camera.
pub fn desired_fungi(plant: &Plant, vis: &SpeciesVisual, distance: f32) -> Part {
    if distance > FUNGI_DISTANCE_M || plant.size < 0.22 {
        return None;
    }
    let v = vis.variant_of(plant);
    let mesh = match plant.stage {
        PlantStage::Stump { years } if years >= FUNGI_YEARS + 1.0 => v.stump_fungi,
        // The snag mesh shows once the twigs have dropped.
        PlantStage::Dead { years } if years >= FUNGI_YEARS && v.snag.is_some() => v.snag_fungi,
        _ => None,
    };
    mesh.map(|m| (m, vis.fungi))
}

/// Turns a plant's pose ([`plant_pose`]) sits on: small plants lean with the slope they grow
/// on (trees grow straight up), and a world shift that turns the world turns this too.
/// Missing means none.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PlantBase(pub Quat);

/// How far small plants lean toward the slope's normal (1 = square to the ground).
const SLOPE_FOLLOW: f32 = 0.7;

/// The lean of a small plant on ground with normal `normal`.
pub fn slope_tilt(normal: Vec3) -> Quat {
    let n = Vec3::Y.lerp(normal.normalize_or(Vec3::Y), SLOPE_FOLLOW);
    Quat::from_rotation_arc(Vec3::Y, n.normalize_or(Vec3::Y))
}

/// Rotation and scale of a plant from its genes and size.
pub fn plant_pose(plant: &Plant) -> (Quat, Vec3) {
    let g = &plant.genes;
    let yaw = (g.lean_dir * 7.31 + g.variant as f32 * 0.77).rem_euclid(TAU);
    let axis = Vec3::new(g.lean_dir.cos(), 0.0, g.lean_dir.sin());
    let rotation = Quat::from_axis_angle(axis, g.lean) * Quat::from_rotation_y(yaw);
    let s = plant.size.max(0.02);
    (rotation, Vec3::new(s * g.crown, s * g.height, s * g.crown))
}

/// The active camera's world position.
pub fn camera_position(world_cams: &Query<(&Camera, &GlobalTransform)>) -> Option<DVec3> {
    world_cams
        .iter()
        .filter(|(c, _)| c.active)
        .max_by_key(|(c, _)| c.order)
        .map(|(_, t)| t.translation())
}

/// Keep every plant's parts in sync with its stage, size, distance and the season.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn sync_plant_visuals(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut loading: ResMut<crate::loading::FoliageLoading>,
    screen: Option<Res<engine_world::LoadingBudget>>,
    library: Res<PlantLibrary>,
    visuals: Res<FoliageVisuals>,
    settings: Res<EcologySettings>,
    season: Res<FoliageSeason>,
    ground: Option<Res<engine_world::Ground>>,
    cams: Query<(&Camera, &GlobalTransform)>,
    mut plants: Query<(
        Entity,
        Ref<Plant>,
        &mut Transform,
        Option<&mut PlantVisual>,
        Option<&mut PlantFungi>,
        Option<&PlantBase>,
        Option<&InRegion>,
    )>,
    mut parts: Query<
        (
            &mut MeshRenderer,
            crate::lod_fade::Busy,
            Has<crate::lod_fade::PartFade>,
        ),
        With<PlantPart>,
    >,
    mut fades: ResMut<crate::lod_fade::LodFades>,
    meadows: Query<(), With<RegionGrass>>,
    floors: Query<&crate::grass::RegionFloor>,
) {
    *frame = frame.wrapping_add(1);
    let full_pass =
        *frame % 8 == 1 || visuals.is_changed() || settings.is_changed() || season.is_changed();
    let cam = camera_position(&cams);
    // While loading, new ones get their parts a few ms a frame (their spawns cost about as
    // much again when the commands apply).
    // Timed from the first new one: the pass over the old ones isn't loading work.
    let mut started: Option<std::time::Instant> = None;
    let fresh_budget = loading.fresh_budget(screen.as_deref());
    let fresh_cap = loading.fresh_cap(screen.as_deref());
    let (mut fresh_seen, mut out_of_time, mut skipped) = (0u32, false, false);
    let mut asked_hero = false;
    for (entity, plant, mut transform, visual, fungi, base, region) in &mut plants {
        let fresh = visual.is_none();
        if fresh {
            if out_of_time {
                // Only one left without its parts is still loading.
                skipped = true;
                continue;
            }
            let since = *started.get_or_insert_with(std::time::Instant::now);
            fresh_seen += 1;
            out_of_time = fresh_seen >= fresh_cap
                || (fresh_seen.is_multiple_of(16) && since.elapsed() > fresh_budget);
        }
        if !full_pass && !fresh && !plant.is_changed() {
            continue;
        }
        let Some(vis) = visuals.get(plant.species) else {
            continue;
        };
        let sp = library.get(plant.species);
        if plant.is_changed() || fresh {
            let base = match base {
                Some(b) => b.0,
                // Small plants lean with the slope, worked out once.
                None if is_small(sp) => {
                    let normal = ground
                        .as_ref()
                        .and_then(|g| g.sample(transform.translation + DVec3::Y))
                        .map_or(Vec3::Y, |g| g.normal);
                    let tilt = slope_tilt(normal);
                    commands.entity(entity).insert(PlantBase(tilt));
                    tilt
                }
                None => Quat::IDENTITY,
            };
            let (rotation, scale) = plant_pose(&plant);
            let rotation = base * rotation;
            if transform.rotation != rotation || transform.scale != scale {
                transform.rotation = rotation;
                transform.scale = scale;
            }
        }
        let distance = cam
            .map(|c| c.distance(transform.translation) as f32)
            .unwrap_or(0.0);
        asked_hero |= visuals.want_hero(&plant, vis, distance, &settings);
        // Grass under a region's GPU meadow is drawn as blades there, and ferns as fronds in
        // its fern layer (`grass::sync_region_grass`).
        let region_e = region.and_then(|r| r.0);
        let meadow = match sp.form {
            PlantForm::Grass => region_e.is_some_and(|r| meadows.contains(r)),
            PlantForm::Fern => {
                region_e.is_some_and(|r| floors.get(r).is_ok_and(|f| f.ferns.is_some()))
            }
            _ => false,
        };
        let pick = |d: f32| {
            if meadow {
                [None, None, None]
            } else {
                desired_parts(&plant, sp, vis, d, &settings, season.day_of_year)
            }
        };
        let want = match &visual {
            // A level shown stays a little past its switch distance (no flicker on the edge).
            Some(v) if !plant.is_changed() => {
                crate::lod_fade::with_hysteresis(v.shown, distance, pick)
            }
            _ => pick(distance),
        };
        let shadows = sp.layer != Layer::Ground && sp.form != PlantForm::Mushroom;
        let want_fungi = if sp.is_tree() {
            desired_fungi(&plant, vis, distance)
        } else {
            None
        };
        match fungi {
            Some(mut fungi) if fungi.shown != want_fungi => {
                if let Ok((mut r, _, _)) = parts.get_mut(fungi.part) {
                    apply(&mut r, want_fungi);
                }
                fungi.shown = want_fungi;
            }
            None if want_fungi.is_some() => {
                let part = spawn_part(&mut commands, entity, want_fungi, true);
                commands.entity(entity).insert(PlantFungi {
                    part,
                    shown: want_fungi,
                });
            }
            _ => {}
        }
        match visual {
            Some(mut visual) => {
                if full_pass {
                    // Under a meadow that draws them, parts never show again: let them go as
                    // soon as they've faded.
                    let patience = if meadow { 1 } else { PART_DROP_PASSES };
                    drop_idle_parts(&mut commands, &mut visual, &want, &parts, patience);
                }
                if visual.shown == want {
                    continue;
                }
                for (i, part) in want.iter().enumerate() {
                    if visual.shown[i] == *part {
                        continue;
                    }
                    match visual.parts[i] {
                        Some(e) => {
                            if let Ok((mut r, busy, _)) = parts.get_mut(e) {
                                crate::lod_fade::swap(
                                    &mut commands,
                                    &mut fades,
                                    entity,
                                    e,
                                    Transform::default(),
                                    &mut r,
                                    visual.shown[i],
                                    *part,
                                    busy,
                                );
                            }
                        }
                        // Shown for the first time (or again after its entity went): it
                        // dithers in like any other level.
                        None => {
                            visual.parts[i] = Some(spawn_part_fading(
                                &mut commands,
                                &mut fades,
                                entity,
                                *part,
                                shadows,
                            ));
                        }
                    }
                }
                visual.shown = want;
            }
            None => {
                let parts = std::array::from_fn(|i| {
                    want[i]
                        .is_some()
                        .then(|| spawn_part(&mut commands, entity, want[i], shadows))
                });
                commands.entity(entity).insert(PlantVisual {
                    parts,
                    shown: want,
                    hidden: [0; 3],
                });
            }
        }
    }
    let loading = loading.bypass_change_detection();
    loading.plants_waiting = skipped;
    if asked_hero {
        loading.heroes_building = loading.heroes_building.max(1);
    }
}

/// Count the full passes each hidden, settled part of `visual` has waited, and despawn the ones
/// that have waited `patience` passes (and won't show anything this pass either).
#[allow(clippy::type_complexity)]
fn drop_idle_parts(
    commands: &mut Commands,
    visual: &mut PlantVisual,
    want: &[Part; 3],
    parts: &Query<
        (
            &mut MeshRenderer,
            crate::lod_fade::Busy,
            Has<crate::lod_fade::PartFade>,
        ),
        With<PlantPart>,
    >,
    patience: u8,
) {
    for (i, want) in want.iter().enumerate() {
        let Some(e) = visual.parts[i] else {
            continue;
        };
        // A fade still running (or a ghost still going out, timed on this part) keeps it.
        let settled = visual.shown[i].is_none()
            && want.is_none()
            && parts
                .get(e)
                .is_ok_and(|(r, busy, fading)| !r.visible && !busy && !fading);
        if !settled {
            visual.hidden[i] = 0;
            continue;
        }
        visual.hidden[i] = visual.hidden[i].saturating_add(1);
        if visual.hidden[i] >= patience {
            if let Ok(mut c) = commands.get_entity(e) {
                c.despawn();
            }
            visual.parts[i] = None;
            visual.hidden[i] = 0;
        }
    }
}

/// A child entity of `parent` dithering in to show `part`.
fn spawn_part_fading(
    commands: &mut Commands,
    fades: &mut crate::lod_fade::LodFades,
    parent: Entity,
    part: Part,
    shadows: bool,
) -> Entity {
    let mut r = part_renderer(None, shadows);
    let e = commands
        .spawn((
            Transform::default(),
            ChildOf(parent),
            PlantPart,
            crate::shadow_standin::CastsShadow(shadows),
        ))
        .id();
    crate::lod_fade::swap(
        commands,
        fades,
        parent,
        e,
        Transform::default(),
        &mut r,
        None,
        part,
        false,
    );
    commands.entity(e).insert(r);
    e
}

/// A part's renderer showing `part`.
fn part_renderer(part: Part, shadows: bool) -> MeshRenderer {
    let mut r = MeshRenderer::new(
        engine_render::Shape::Cuboid { size: [0.01; 3] },
        StandardMaterial::default(),
    );
    r.cast_shadows = shadows;
    apply(&mut r, part);
    r
}

/// A child entity of `parent` drawing `part`.
fn spawn_part(commands: &mut Commands, parent: Entity, part: Part, shadows: bool) -> Entity {
    let r = part_renderer(part, shadows);
    commands
        .spawn((
            Transform::default(),
            ChildOf(parent),
            r,
            PlantPart,
            crate::shadow_standin::CastsShadow(shadows),
        ))
        .id()
}

pub(crate) fn apply(r: &mut MeshRenderer, part: Part) {
    match part {
        Some((mesh, material)) => {
            r.mesh = engine_render::MeshRef::Handle(mesh);
            r.material = engine_render::MaterialRef::Handle(material);
            r.visible = true;
        }
        None => r.visible = false,
    }
}

/// The drawn parts of a falling tree or a log (wood, foliage, fungi, moss) and what they show.
#[derive(Component, Debug, Clone)]
pub struct LogVisual {
    pub parts: [Entity; 4],
    shown: [Part; 4],
}

/// What a falling tree or log draws: fresh logs keep their green crown for a few weeks, then
/// brown leaves for a year, then bare wood that mosses over and greys as it rots, with bracket
/// fungi on it (near the camera) through the middle of its decay. A deciduous tree that came
/// down out of leaf (`day` of the year) lies bare.
#[allow(clippy::too_many_arguments)]
pub fn desired_log_parts(
    vis: &SpeciesVisual,
    pose: &LogPose,
    size: f32,
    years: f32,
    rot: f32,
    distance: f32,
    settings: &EcologySettings,
    day: f32,
) -> [Part; 4] {
    let v = vis.variant(&pose.genes, pose.open);
    let tint = crate::assets::slot_of(&pose.genes);
    let lod = distance > settings.tree_lod_distance_m * (0.5 + size) && v.wood_lod.is_some();
    let mid = distance > settings.tree_mid_distance_m * (0.5 + size) && v.wood_mid.is_some();
    let amount = vis
        .built_from
        .seasons
        .map_or(1.0, |s| s.leafing(day, shift_days(&pose.genes)).amount);
    // Once browned, the leaves shrivel and drop through the year until the twigs are bare: a
    // fallen crown thins rather than staying a full ball of brown.
    let brown = ((years - LOG_GREEN_YEARS) / (LOG_BARE_YEARS - LOG_GREEN_YEARS)).clamp(0.0, 1.0);
    let amount = amount * (1.0 - 0.8 * brown * brown * (3.0 - 2.0 * brown));
    let (wood, foliage) = if size < 0.22 && v.sapling_wood.is_some() {
        (
            v.sapling_wood,
            leafy(v.sapling_foliage, &v.sapling_foliage_thin, amount),
        )
    } else if (years >= LOG_BARE_YEARS || pose.charred) && v.log.is_some() {
        // The twigs have rotted (or burnt) off.
        let log = match moss_stage(pose, rot) {
            0 => v.log,
            n => v.log_mossy.get(n - 1).copied().or(v.log),
        };
        (log, None)
    } else if lod {
        (
            v.wood_lod,
            leafy(v.foliage_lod, &v.foliage_lod_thin, amount),
        )
    } else if mid {
        (
            v.wood_mid,
            leafy(v.foliage_mid, &v.foliage_mid_thin, amount),
        )
    } else {
        (v.wood, leafy(v.foliage, &v.foliage_thin, amount))
    };
    let bark = if pose.charred {
        vis.burnt
    } else if rot > 0.45 {
        vis.dead_bark
    } else {
        vis.bark_rigid
    };
    let leaves = if pose.charred || years >= LOG_BARE_YEARS {
        None
    } else if years < LOG_GREEN_YEARS {
        Some(vis.leaves_still[tint])
    } else {
        Some(vis.dead_leaves_still)
    };
    let bare = (years >= LOG_BARE_YEARS || pose.charred) && v.log.is_some();
    let fungi = (bare
        && !pose.charred
        && years >= FUNGI_YEARS
        && rot < LOG_FUNGI_ROT_END
        && distance <= FUNGI_DISTANCE_M
        && size >= 0.22)
        .then_some(v.log_fungi)
        .flatten();
    let moss = (bare && !pose.charred && distance <= LOG_MOSS_DISTANCE_M)
        .then(|| v.log_moss.get(moss_stage(pose, rot)).copied().flatten())
        .flatten();
    [
        wood.map(|m| (m, bark)),
        foliage.zip(leaves),
        fungi.map(|m| (m, vis.fungi)),
        moss.map(|m| (m, vis.moss)),
    ]
}

/// How far a log has mossed over: the [`LOG_MOSS`] step it has reached (charred logs stay
/// at the first).
fn moss_stage(pose: &LogPose, rot: f32) -> usize {
    if pose.charred {
        return 0;
    }
    LOG_MOSS[1..]
        .iter()
        .take_while(|(from, _)| rot >= *from)
        .count()
}

/// Keep the parts of falling trees and logs in sync with their age, distance and the season.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn sync_log_visuals(
    mut commands: Commands,
    mut frame: Local<u32>,
    visuals: Res<FoliageVisuals>,
    settings: Res<EcologySettings>,
    season: Res<FoliageSeason>,
    cams: Query<(&Camera, &GlobalTransform)>,
    mut logs: Query<
        (
            Entity,
            &Transform,
            &LogPose,
            Option<&FelledLog>,
            Option<&FallingTree>,
            Option<&mut LogVisual>,
        ),
        Or<(With<FelledLog>, With<FallingTree>)>,
    >,
    mut parts: Query<&mut MeshRenderer, With<PlantPart>>,
) {
    *frame = frame.wrapping_add(1);
    let full_pass = *frame % 16 == 3 || visuals.is_changed() || season.is_changed();
    let cam = camera_position(&cams);
    for (entity, transform, pose, log, falling, visual) in &mut logs {
        if !full_pass && visual.is_some() {
            continue;
        }
        let (species, size, years, rot) = match (log, falling) {
            (_, Some(f)) => (f.species, f.size, f.years_dead, 0.0),
            (Some(l), None) => (l.species, l.size, l.years, l.years / l.rot_years.max(0.1)),
            _ => continue,
        };
        let Some(vis) = visuals.get(species) else {
            continue;
        };
        let distance = cam
            .map(|c| c.distance(transform.translation) as f32)
            .unwrap_or(0.0);
        let day = season.day_of_year;
        let want = desired_log_parts(vis, pose, size, years, rot, distance, &settings, day);
        match visual {
            Some(mut visual) => {
                for (i, part) in want.iter().enumerate() {
                    if visual.shown[i] != *part
                        && let Ok(mut r) = parts.get_mut(visual.parts[i])
                    {
                        apply(&mut r, *part);
                    }
                }
                visual.shown = want;
            }
            None => {
                let parts =
                    std::array::from_fn(|i| spawn_part(&mut commands, entity, want[i], true));
                commands
                    .entity(entity)
                    .insert(LogVisual { parts, shown: want });
            }
        }
    }
}

/// A point light cast by a cluster of glowing plants.
#[derive(Component, Debug, Clone, Copy)]
pub struct GlowLight {
    /// Lumens before the slow pulse.
    pub base_lm: f32,
    pub pulse_secs: f32,
    pub phase: f32,
}

/// Pool of glow lights.
#[derive(Resource, Default)]
pub struct GlowLights {
    pub lights: Vec<Entity>,
    timer: f32,
    last_camera: Option<DVec3>,
}

impl GlowLights {
    /// Follow a world re-anchoring ([`crate::shift`]): the lights themselves are root entities
    /// and move with the world; where they were gathered moves here.
    pub fn follow(&mut self, s: &engine_world::WorldShift) {
        self.last_camera = self.last_camera.map(|c| s.point(c));
    }
}

/// Most glow lights at once.
pub const MAX_GLOW_LIGHTS: usize = 40;

/// Gather glowing plants near the camera into clusters and light each with one point light.
#[allow(clippy::type_complexity)]
pub fn update_glow_lights(
    mut commands: Commands,
    time: Res<Time>,
    library: Res<PlantLibrary>,
    mut pool: ResMut<GlowLights>,
    cams: Query<(&Camera, &GlobalTransform)>,
    plants: Query<(&Plant, &GlobalTransform)>,
    mut lights: Query<(&mut PointLight, &mut Transform, &mut GlowLight)>,
) {
    let Some(cam) = camera_position(&cams) else {
        return;
    };
    pool.timer -= time.real_delta_secs();
    let moved = pool.last_camera.is_none_or(|c| c.distance(cam) > 15.0);
    if pool.timer > 0.0 && !moved {
        return;
    }
    pool.timer = 0.5;
    pool.last_camera = Some(cam);
    const CELL: f64 = 3.5;
    // cell → (lumens, weighted position, weighted color, pulse)
    let mut cells: HashMap<(i64, i64, i64), (f32, DVec3, Vec3, f32)> = HashMap::new();
    for (plant, gt) in &plants {
        let sp = library.get(plant.species);
        let Some(glow) = sp.glow else { continue };
        if !plant.stage.is_alive() {
            continue;
        }
        let p = gt.translation();
        if p.distance(cam) > 90.0 {
            continue;
        }
        let level = (glow_level(plant) as f32 + 0.5) / GLOW_LEVELS as f32;
        let lm = glow.lumens * plant.size * plant.size.sqrt() * level;
        if lm <= 0.01 {
            continue;
        }
        let key = (
            (p.x / CELL).floor() as i64,
            (p.y / CELL).floor() as i64,
            (p.z / CELL).floor() as i64,
        );
        let top = p + DVec3::Y * (plant.height(sp) as f64 * 0.8 + 0.15);
        let e = cells
            .entry(key)
            .or_insert((0.0, DVec3::ZERO, Vec3::ZERO, glow.pulse_secs));
        e.0 += lm;
        e.1 += top * lm as f64;
        e.2 += Vec3::from(glow.color) * lm;
    }
    let mut clusters: Vec<_> = cells.into_values().filter(|c| c.0 > 0.5).collect();
    clusters.sort_by(|a, b| b.0.total_cmp(&a.0));
    clusters.truncate(MAX_GLOW_LIGHTS);
    while pool.lights.len() < clusters.len() {
        let e = commands
            .spawn((
                Transform::default(),
                PointLight {
                    intensity_lm: 0.0,
                    range: 8.0,
                    radius: 0.3,
                    color: [1.0; 3],
                },
                GlowLight {
                    base_lm: 0.0,
                    pulse_secs: 7.0,
                    phase: 0.0,
                },
            ))
            .id();
        pool.lights.push(e);
    }
    for (i, &e) in pool.lights.iter().enumerate() {
        let Ok((mut light, mut t, mut g)) = lights.get_mut(e) else {
            continue;
        };
        match clusters.get(i) {
            Some(&(lm, wp, wc, pulse)) => {
                t.translation = wp / lm as f64;
                let c = wc / lm;
                light.color = (c / c.max_element().max(1e-3)).to_array();
                g.base_lm = lm;
                g.pulse_secs = pulse;
                g.phase = (t.translation.x * 0.37 + t.translation.z * 0.61) as f32;
                // Far enough to light the cave's walls and roof faintly, not just the floor
                // round each cluster.
                light.range = (6.0 + lm.sqrt() * 1.8).min(28.0);
            }
            None => {
                g.base_lm = 0.0;
                light.intensity_lm = 0.0;
            }
        }
    }
}

/// Slow breathing of glowing materials and their lights.
pub fn pulse_glow(
    time: Res<Time>,
    library: Res<PlantLibrary>,
    visuals: Res<FoliageVisuals>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut lights: Query<(&mut PointLight, &GlowLight)>,
) {
    let t = time.elapsed_secs();
    let breath = |pulse: f32, phase: f32| {
        if pulse <= 0.0 {
            1.0
        } else {
            0.84 + 0.16 * (t * std::f32::consts::TAU / pulse + phase).sin()
        }
    };
    for (i, sp) in library.species.iter().enumerate() {
        let Some(glow) = sp.glow else { continue };
        let Some(Some(vis)) = visuals.species.get(i) else {
            continue;
        };
        for (tint, levels) in vis.glow.iter().enumerate() {
            let k = breath(glow.pulse_secs, tint as f32 * 1.9);
            for (level, h) in levels.iter().enumerate() {
                if let Some(m) = materials.get_mut(*h) {
                    m.emissive_strength = glow.nits * (level as f32 + 0.5) / GLOW_LEVELS as f32 * k;
                }
            }
        }
    }
    for (mut light, g) in &mut lights {
        light.intensity_lm = g.base_lm * breath(g.pulse_secs, g.phase);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::VARIANTS;

    #[test]
    fn crowns_thin_step_by_step_as_leaves_fall() {
        let h = |i: u32| Handle::<Mesh>::from_index(i);
        let (full, thin) = (Some(h(0)), [h(1), h(2), h(3)]);
        assert_eq!(leafy(full, &thin, 1.0), full);
        assert_eq!(leafy(full, &thin, 0.85), full);
        assert_eq!(leafy(full, &thin, 0.55), Some(h(1)));
        assert_eq!(leafy(full, &thin, 0.25), Some(h(2)));
        assert_eq!(leafy(full, &thin, 0.08), Some(h(3)));
        assert_eq!(leafy(full, &thin, 0.02), None);
        // No thinned copies: full crown or nothing.
        assert_eq!(leafy(full, &[], 0.6), full);
        assert_eq!(leafy(full, &[], 0.3), None);
    }

    #[test]
    fn small_plants_lean_partly_with_the_slope() {
        assert_eq!(slope_tilt(Vec3::Y), Quat::IDENTITY);
        // A 30° slope facing +X: the plant leans toward +X, but less than the slope.
        let normal = Vec3::new(30f32.to_radians().sin(), 30f32.to_radians().cos(), 0.0);
        let up = slope_tilt(normal) * Vec3::Y;
        let lean = up.angle_between(Vec3::Y).to_degrees();
        assert!(up.x > 0.0 && (15.0..25.0).contains(&lean), "{up} {lean}");
    }

    /// A plant keeps an entity only for a slot that shows something: none while it is too far
    /// off to draw, one dithering in as the camera walks up, and none again a while after the
    /// camera has walked away.
    #[test]
    fn plant_parts_exist_only_while_something_is_drawn() {
        use engine_assets::Assets;
        use engine_render::Camera;
        let mut app = App::new();
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.add_plugins(engine_world::WorldPlugin);
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<engine_render::Image>>()
            .add_plugins(crate::FoliagePlugin);
        app.world.insert_resource(crate::FoliageLoading::in_frame());
        app.world.resource_mut::<EcologySettings>().paused = true;
        let far = DVec3::new(0.0, 1.7, 2000.0);
        let cam = app
            .world
            .spawn((Camera::default(), Transform::from_translation(far)))
            .id();
        // The camera's world transform is in place before the fern comes.
        app.update();
        let fern =
            crate::api::spawn_plant(&mut app.world, "fern", DVec3::new(0.0, 0.0, 2.5), 0.9, None)
                .unwrap();
        let part_count = |app: &mut App| {
            app.world
                .query_filtered::<(), With<PlantPart>>()
                .iter(&app.world)
                .count()
        };
        app.update_n(4);
        let visual = app
            .world
            .get::<PlantVisual>(fern)
            .expect("a visual far off");
        assert_eq!(visual.parts, [None; 3], "parts spawned for a fern 2 km off");
        assert_eq!(part_count(&mut app), 0);

        app.world.get_mut::<Transform>(cam).unwrap().translation = DVec3::new(0.0, 1.7, 6.0);
        app.update_n(20);
        let parts = app.world.get::<PlantVisual>(fern).unwrap().parts;
        let shown: Vec<Entity> = parts.iter().flatten().copied().collect();
        assert!(!shown.is_empty(), "nothing drawn up close");
        for &e in &shown {
            assert!(app.world.get::<MeshRenderer>(e).unwrap().visible);
        }
        assert_eq!(part_count(&mut app), shown.len());

        // Walked away: hidden at once, gone once the drop wait has passed.
        app.world.get_mut::<Transform>(cam).unwrap().translation = far;
        app.update_n(30);
        assert_eq!(app.world.get::<PlantVisual>(fern).unwrap().parts, parts);
        for &e in &shown {
            assert!(!app.world.get::<MeshRenderer>(e).unwrap().visible);
        }
        app.update_n(8 * PART_DROP_PASSES as usize + 16);
        assert_eq!(app.world.get::<PlantVisual>(fern).unwrap().parts, [None; 3]);
        for &e in &shown {
            assert!(app.world.get_entity(e).is_err(), "hidden part kept");
        }
        assert_eq!(part_count(&mut app), 0);

        // And back again.
        app.world.get_mut::<Transform>(cam).unwrap().translation = DVec3::new(0.0, 1.7, 6.0);
        app.update_n(20);
        let back = app.world.get::<PlantVisual>(fern).unwrap().parts;
        assert_eq!(back.map(|p| p.is_some()), parts.map(|p| p.is_some()));
    }

    /// A fern up close draws its withered frond (where it has one) with the dead-leaf
    /// material, beside its living fronds.
    #[test]
    fn ferns_draw_their_dead_frond_with_the_dead_leaves() {
        use engine_assets::Assets;
        use engine_render::{Camera, MeshRef};
        let mut app = App::new();
        // Game time, not the wall clock: the level fades run in seconds, and on a fast or
        // busy machine 60 real frames can end before a fade does.
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.add_plugins(engine_world::WorldPlugin);
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<engine_render::Image>>()
            .add_plugins(crate::FoliagePlugin);
        app.world.insert_resource(crate::FoliageLoading::in_frame());
        app.world.resource_mut::<EcologySettings>().paused = true;
        // The camera comes from afar, as a player walks up.
        let cam = app
            .world
            .spawn((
                Camera::default(),
                Transform::from_translation(DVec3::new(0.0, 1.7, 300.0)),
            ))
            .id();
        let ferns: Vec<Entity> = (0..VARIANTS as u32)
            .map(|v| {
                let mut genes = crate::plant::Genes::random(&mut Rng::new(v as u64));
                genes.variant = v as u8;
                crate::api::spawn_plant(
                    &mut app.world,
                    "fern",
                    DVec3::new(v as f64 * 0.8 - 2.0, 0.0, 2.5),
                    0.9,
                    Some(genes),
                )
                .unwrap()
            })
            .collect();
        app.update_n(4);
        for z in (0..30).rev() {
            app.world.get_mut::<Transform>(cam).unwrap().translation =
                DVec3::new(0.0, 1.7, z as f64 * 3.0);
            app.update();
        }
        app.update_n(60);
        let library = app.world.resource::<PlantLibrary>().clone();
        let visuals = app.world.resource::<FoliageVisuals>();
        let vis = visuals
            .get(library.id("fern").unwrap())
            .expect("fern visuals");
        let dead_leaves = vis.dead_leaves;
        let dead: Vec<_> = (0..VARIANTS)
            .map(|v| vis.variants[v].foliage_dead)
            .collect();
        assert!(
            dead.iter().any(Option::is_some),
            "no variant has a dead frond"
        );
        for (v, e) in ferns.into_iter().enumerate() {
            let Some(mesh) = dead[v] else { continue };
            let parts = app.world.get::<PlantVisual>(e).expect("fern parts").parts;
            let frond = parts[0].expect("a dead frond part");
            let r = app.world.get::<MeshRenderer>(frond).unwrap();
            assert!(r.visible, "variant {v}: dead frond hidden");
            assert!(
                app.world
                    .get::<engine_render::DitherFade>(frond)
                    .is_none_or(|d| d.0 == 0.0),
                "variant {v}: dead frond dithered out"
            );
            assert_eq!(r.mesh, MeshRef::Handle(mesh), "variant {v}");
            assert_eq!(
                r.material,
                engine_render::MaterialRef::Handle(dead_leaves),
                "variant {v}"
            );
        }
    }
}
