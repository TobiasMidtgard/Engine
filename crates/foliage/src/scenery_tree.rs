//! Scenery trees: static trees for painted landscapes (a valley's woods, the hills seen from a
//! tower), drawn with a species' looks but outside the simulation. They don't grow, seed,
//! compete, burn or fall, and get no collider (add your own). Each draws its near, far or
//! distant level of detail by its distance to the camera and follows the season (autumn
//! colors, leaf fall), and only a slice of them is looked at each frame, so tens of thousands
//! cost little.
//!
//! ```ignore
//! let tree = SceneryTree::new(&library, "pine", seed).unwrap();
//! commands.spawn((Transform::from_translation(foot).with_rotation(yaw), tree));
//! ```
//!
//! Woods streamed around a moving camera mark their trees [`StreamedTree`] so they dither in
//! rather than appear, and take them away with [`RetireTree`] so they dither out rather than
//! vanish (Brightsund's tree pop-in, note 12 of 11-20).

use engine_core::prelude::*;
use engine_render::{Camera, MeshRenderer};

use crate::assets::FoliageVisuals;
use crate::plant::{EcologySettings, Genes, Plant};
use crate::season::FoliageSeason;
use crate::shadow_standin::CastsShadow;
use crate::species::{PlantLibrary, SpeciesId};
use crate::visuals::{Part, PlantPart, apply, camera_position, desired_parts, plant_pose};

/// A static tree with a species' looks (see the module docs). Put it on an entity with a
/// `Transform` at the foot of the tree: the transform places, turns and scales the tree; its
/// lean, height and crown width come from `genes` on top. The level-of-detail distances count
/// `size` (see [`EcologySettings::tree_lod_distance_m`]) but not the transform's scale, so vary
/// tree sizes through `size` rather than the scale.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct SceneryTree {
    pub species: SpeciesId,
    /// How grown it is, 0..1 (below about a fifth it draws as a sapling).
    pub size: f32,
    pub genes: Genes,
}

impl Default for SceneryTree {
    fn default() -> Self {
        Self {
            species: SpeciesId::default(),
            size: 1.0,
            genes: Genes::default(),
        }
    }
}

impl SceneryTree {
    /// A grown tree of the named species with genes picked from `seed`, or `None` if the
    /// library has no such species.
    pub fn new(library: &PlantLibrary, species: &str, seed: u64) -> Option<Self> {
        Some(Self {
            species: library.id(species)?,
            size: 1.0,
            genes: Genes::random(&mut Rng::new(seed)),
        })
    }

    /// The plant it would be: grown to `size`, alive.
    pub(crate) fn plant(&self) -> Plant {
        // Scenery trees keep their forest-grown crowns (they stand in groves and lines).
        Plant {
            low_light: 0.0,
            ..Plant::new(self.species, self.size, self.genes)
        }
    }
}

/// A scenery tree planted while the camera moves on (woods streamed around a strategy
/// camera): it dithers in over [`crate::lod_fade::FADE_S`] when it first shows, rather than
/// appear. Just after a camera cut ([`crate::lod_fade::LodFades::cut_m`]) it shows at once, as
/// part of the new view.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct StreamedTree;

/// Put on a scenery tree to take it away: it dithers out over [`crate::lod_fade::FADE_S`] and
/// is then despawned with its parts. It goes at once just after a camera cut or when it has
/// nothing drawn yet. Its level of detail stays as it was while it goes.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RetireTree {
    t: f32,
}

/// The drawn parts of a scenery tree (child entities: base, wood, foliage) and what they show.
#[derive(Component, Debug, Clone)]
pub struct SceneryTreeVisual {
    pub parts: [Entity; 3],
    shown: [Part; 3],
    /// Whether the parts cast sun shadows (only within the renderer's shadow reach).
    shadows: bool,
}

/// A scenery tree that has died where it stands, this many years ago: drawn as a dead tree is
/// (bare, in grey bark, its twigs gone after a couple of years, bracket fungi on it later).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct SceneryDead {
    pub years: f32,
}

/// Scenery trees are looked at in this many slices, one slice a frame.
const SLICES: u32 = 8;

/// How far past the renderer's shadow distance a tree still casts its shadow, meters (its
/// crown and its shadow reach in from beyond it).
const SHADOW_MARGIN_M: f32 = 40.0;

/// Keep each scenery tree's parts showing the right level of detail for its distance and the
/// season. New and changed trees are handled at once, the rest a slice a frame (all of them
/// when the visuals, the settings or the season change). Nothing is picked without an active
/// camera, and a new tree waits one frame for its world transform, so trees spawned with the
/// camera don't all start in full detail at the origin. Only trees within the renderer's
/// shadow reach cast shadows.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn sync_scenery_trees(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut loading: ResMut<crate::loading::FoliageLoading>,
    screen: Option<Res<engine_world::LoadingBudget>>,
    library: Res<PlantLibrary>,
    visuals: Res<FoliageVisuals>,
    settings: Res<EcologySettings>,
    season: Res<FoliageSeason>,
    render: Option<Res<engine_render::RenderSettings>>,
    cams: Query<(&Camera, &GlobalTransform)>,
    mut trees: Query<
        (
            Entity,
            Ref<SceneryTree>,
            Ref<GlobalTransform>,
            Option<&mut SceneryTreeVisual>,
            Has<crate::near_woods::NearWoodsTree>,
            Has<StreamedTree>,
            Option<&SceneryDead>,
        ),
        Without<RetireTree>,
    >,
    mut parts: Query<
        (
            &mut MeshRenderer,
            &mut Transform,
            &mut CastsShadow,
            crate::lod_fade::Busy,
        ),
        With<PlantPart>,
    >,
    mut fades: ResMut<crate::lod_fade::LodFades>,
) {
    *frame = frame.wrapping_add(1);
    let render_changed = render.as_ref().is_some_and(|r| r.is_changed());
    let all =
        visuals.is_changed() || settings.is_changed() || season.is_changed() || render_changed;
    let slice = *frame % SLICES;
    let Some(cam) = camera_position(&cams) else {
        return;
    };
    let shadow_reach = render.as_ref().map_or(350.0, |r| r.shadow_distance) + SHADOW_MARGIN_M;
    // While loading, new ones get their parts a few ms a frame (their spawns cost about as
    // much again when the commands apply).
    // Timed from the first new one: the pass over the old ones isn't loading work.
    let mut started: Option<std::time::Instant> = None;
    let fresh_budget = loading.fresh_budget(screen.as_deref());
    let fresh_cap = loading.fresh_cap(screen.as_deref());
    let (mut fresh_seen, mut out_of_time, mut skipped) = (0u32, false, false);
    let mut asked_hero = false;
    // Near woods trees planted while the camera moves on (a new cell coming into range) fade
    // in rather than appear; after a cut they are part of the new view.
    let fade_in = fades.settled();
    for (entity, tree, global, visual, near, planted, dead) in &mut trees {
        let streamed = near || planted;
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
        // Not propagated yet: its world transform still says the origin.
        if fresh && global.is_added() {
            continue;
        }
        if !all && !fresh && !tree.is_changed() && entity.index().index() % SLICES != slice {
            continue;
        }
        let Some(vis) = visuals.get(tree.species) else {
            continue;
        };
        let sp = library.get(tree.species);
        let mut plant = tree.plant();
        if let Some(d) = dead {
            plant.stage = crate::plant::PlantStage::Dead { years: d.years };
        }
        let distance = cam.distance(global.translation()) as f32;
        asked_hero |= visuals.want_hero(&plant, vis, distance, &settings);
        let shadows = distance <= shadow_reach;
        let pick = |d: f32| {
            if d > settings.scenery_tree_draw_distance_m {
                [None, None, None]
            } else {
                desired_parts(&plant, sp, vis, d, &settings, season.day_of_year)
            }
        };
        let want = match &visual {
            // A level shown stays a little past its switch distance (no flicker on the edge).
            Some(v) if !tree.is_changed() => {
                crate::lod_fade::with_hysteresis(v.shown, distance, pick)
            }
            _ => pick(distance),
        };
        // The parts carry the tree's own lean and size under the entity's transform.
        let (rotation, scale) = plant_pose(&plant);
        let pose = Transform::from_rotation(rotation).with_scale(scale);
        match visual {
            Some(mut visual) => {
                if visual.shown == want && visual.shadows == shadows && !tree.is_changed() {
                    continue;
                }
                for (i, &part) in visual.parts.iter().enumerate() {
                    let Ok((mut r, mut t, mut casts, busy)) = parts.get_mut(part) else {
                        continue;
                    };
                    if visual.shown[i] != want[i] {
                        // A tree that changed (felled, grown) switches at once.
                        let busy = busy || tree.is_changed();
                        crate::lod_fade::swap(
                            &mut commands,
                            &mut fades,
                            entity,
                            part,
                            pose,
                            &mut r,
                            visual.shown[i],
                            want[i],
                            busy,
                        );
                    }
                    if casts.0 != shadows {
                        casts.0 = shadows;
                    }
                    if *t != pose {
                        *t = pose;
                    }
                }
                visual.shown = want;
                visual.shadows = shadows;
            }
            None => {
                let parts = std::array::from_fn(|i| {
                    let mut r = MeshRenderer::new(
                        engine_render::Shape::Cuboid { size: [0.01; 3] },
                        engine_render::StandardMaterial::default(),
                    );
                    apply(&mut r, want[i]);
                    r.cast_shadows = shadows;
                    let mut part =
                        commands.spawn((pose, ChildOf(entity), r, PlantPart, CastsShadow(shadows)));
                    if streamed && fade_in && want[i].is_some() {
                        part.insert((
                            engine_render::DitherFade(-1.0),
                            crate::lod_fade::PartFade::appearing(),
                        ));
                    }
                    part.id()
                });
                commands.entity(entity).insert(SceneryTreeVisual {
                    parts,
                    shown: want,
                    shadows,
                });
            }
        }
    }
    let loading = loading.bypass_change_detection();
    loading.trees_waiting = skipped;
    if asked_hero {
        loading.heroes_building = loading.heroes_building.max(1);
    }
}

/// Dither retiring scenery trees out ([`RetireTree`]) and despawn them once gone. Runs after
/// [`crate::lod_fade::advance_fades`]: a part still fading in or switching levels stops there
/// and goes out from what it shows.
pub fn retire_scenery_trees(
    mut commands: Commands,
    time: Res<Time>,
    fades: Res<crate::lod_fade::LodFades>,
    mut trees: Query<(Entity, &mut RetireTree, Option<&SceneryTreeVisual>)>,
    mut parts: Query<(&MeshRenderer, Option<&mut engine_render::DitherFade>), With<PlantPart>>,
) {
    let step = time.delta_secs() / crate::lod_fade::FADE_S;
    for (entity, mut retire, visual) in &mut trees {
        let Some(visual) = visual else {
            commands.entity(entity).despawn();
            continue;
        };
        if retire.t == 0.0 {
            let shown = visual
                .parts
                .iter()
                .any(|&p| parts.get(p).is_ok_and(|(r, _)| r.visible));
            if !shown || !fades.settled() {
                commands.entity(entity).despawn();
                continue;
            }
            // Out from where a fade in had got to.
            let hidden = visual
                .parts
                .iter()
                .filter_map(|&p| parts.get(p).ok().and_then(|(_, d)| d.map(|d| d.hidden())))
                .fold(0.0f32, f32::max);
            retire.t = hidden.max(1e-3);
            for &p in &visual.parts {
                commands.entity(p).remove::<crate::lod_fade::PartFade>();
            }
        } else {
            retire.t += step;
        }
        if retire.t >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let fade = engine_render::DitherFade(retire.t);
        for &p in &visual.parts {
            match parts.get_mut(p) {
                Ok((_, Some(mut d))) => *d = fade,
                Ok((_, None)) => {
                    commands.entity(p).insert(fade);
                }
                Err(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FoliagePlugin;
    use engine_assets::{Assets, Handle};
    use engine_render::Mesh;

    /// An app drawing pines only (building every species' visuals would take a while).
    fn app() -> App {
        let mut app = App::new();
        app.world
            .resource_mut::<Time>()
            .set_source(engine_core::time::TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins(engine_world::WorldPlugin);
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<engine_render::StandardMaterial>>()
            .init_resource::<Assets<engine_render::Image>>()
            .add_plugins(FoliagePlugin);
        app.world.insert_resource(crate::FoliageLoading::in_frame());
        let all = PlantLibrary::default();
        let pine = all.get(all.id("pine").unwrap()).clone();
        app.world.insert_resource(PlantLibrary {
            species: vec![pine],
        });
        app
    }

    /// A spruce's limbs hide under its needle shelves: near, middle and far it casts its
    /// trunk-only far wood into every map, through one stand-in (or itself, far off).
    #[test]
    fn a_spruce_casts_its_trunk_alone() {
        use crate::shadow_standin::{CoarseStandIn, StandIn};
        use engine_render::ShadowTexelRange;
        let mut app = app();
        let all = PlantLibrary::default();
        let spruce = all.get(all.id("spruce").unwrap()).clone();
        app.world.insert_resource(PlantLibrary {
            species: vec![spruce],
        });
        let library = app.world.resource::<PlantLibrary>().clone();
        let tree = SceneryTree::new(&library, "spruce", 3).unwrap();
        app.world
            .spawn((Camera::default(), Transform::from_translation(DVec3::ZERO)));
        let at = |d: f64| Transform::from_translation(DVec3::new(d, 0.0, 0.0));
        let trees = [10.0, 60.0, 150.0].map(|d| app.world.spawn((at(d), tree)).id());
        app.update_n(SLICES as usize + 3);
        let vis = app
            .world
            .resource::<FoliageVisuals>()
            .get(tree.species)
            .unwrap();
        let v = vis.variants[tree.genes.variant as usize % crate::assets::VARIANTS].clone();
        let lod = engine_render::MeshRef::Handle(v.wood_lod.unwrap());
        for (i, t) in trees.into_iter().enumerate() {
            let p = app.world.get::<SceneryTreeVisual>(t).unwrap().parts[1];
            assert!(app.world.get::<CoarseStandIn>(p).is_none(), "tree {i}");
            let caster = app.world.get::<StandIn>(p).map_or(p, |s| s.0);
            let r = app.world.get::<MeshRenderer>(caster).unwrap();
            assert!(r.cast_shadows && r.visible, "tree {i}");
            assert_eq!(r.mesh, lod, "tree {i}");
            assert_eq!(
                app.world
                    .get::<ShadowTexelRange>(caster)
                    .copied()
                    .unwrap_or_default(),
                ShadowTexelRange::default(),
                "tree {i}"
            );
        }
    }

    /// A broadleaf's crown leaf by leaf is built only once one of its trees comes near: none
    /// for a wood seen from afar, then the near tree draws it.
    #[test]
    fn crowns_leaf_by_leaf_are_built_when_a_tree_comes_near() {
        let mut app = app();
        let all = PlantLibrary::default();
        let oak = all.get(all.id("oak").unwrap()).clone();
        app.world
            .insert_resource(PlantLibrary { species: vec![oak] });
        let library = app.world.resource::<PlantLibrary>().clone();
        let tree = SceneryTree::new(&library, "oak", 3).unwrap();
        let cam = app
            .world
            .spawn((Camera::default(), Transform::from_translation(DVec3::ZERO)))
            .id();
        let t = app
            .world
            .spawn((
                Transform::from_translation(DVec3::new(200.0, 0.0, 0.0)),
                tree,
            ))
            .id();
        app.update_n(SLICES as usize + 3);
        let heroes = |app: &App| {
            let vis = app
                .world
                .resource::<FoliageVisuals>()
                .get(tree.species)
                .unwrap();
            let n = vis
                .variants
                .iter()
                .filter(|v| v.foliage_hero.is_some())
                .count();
            (vis.hero_built, n, vis.variants.len())
        };
        assert!(!heroes(&app).0);
        assert_eq!(heroes(&app).1, 0, "no crowns leaf by leaf for a far tree");
        assert!(app.world.resource::<crate::FoliageLoading>().is_ready());
        // The camera walks up to it: the crowns are asked for, built, and drawn.
        app.world.get_mut::<Transform>(cam).unwrap().translation = DVec3::new(196.0, 0.0, 0.0);
        app.update_n(SLICES as usize + 3);
        let (built, n, all) = heroes(&app);
        assert!(built);
        assert_eq!(n, all, "every variant has its crown leaf by leaf");
        let vis = app
            .world
            .resource::<FoliageVisuals>()
            .get(tree.species)
            .unwrap();
        let v = vis.variants[tree.genes.variant as usize % crate::assets::VARIANTS].clone();
        assert_eq!(shown(&app, t)[2], v.foliage_hero);
        assert!(app.world.resource::<crate::FoliageLoading>().is_ready());
    }

    /// The meshes a scenery tree's parts show.
    fn shown(app: &App, tree: Entity) -> [Option<Handle<Mesh>>; 3] {
        let parts = app.world.get::<SceneryTreeVisual>(tree).unwrap().parts;
        parts.map(|p| {
            let r = app.world.get::<MeshRenderer>(p).unwrap();
            match (r.visible, &r.mesh) {
                (true, engine_render::MeshRef::Handle(h)) => Some(*h),
                _ => None,
            }
        })
    }

    #[test]
    fn scenery_trees_switch_detail_with_distance_and_stay_out_of_the_simulation() {
        let mut app = app();
        let library = app.world.resource::<PlantLibrary>().clone();
        let pine = SceneryTree::new(&library, "pine", 7).unwrap();
        assert!(SceneryTree::new(&library, "baobab", 7).is_none());
        let cam = app
            .world
            .spawn((Camera::default(), Transform::from_translation(DVec3::ZERO)))
            .id();
        let at = |d: f64| Transform::from_translation(DVec3::new(d, 0.0, 0.0));
        let trees = [10.0, 60.0, 150.0, 900.0, 9000.0].map(|d| app.world.spawn((at(d), pine)).id());
        // Spawned with the camera: the first frame waits for their world transforms, rather
        // than drawing every tree in full detail at the origin.
        app.update();
        assert!(app.world.get::<SceneryTreeVisual>(trees[4]).is_none());
        app.update_n(SLICES as usize + 2);
        let vis = app
            .world
            .resource::<FoliageVisuals>()
            .get(pine.species)
            .unwrap();
        let v = vis.variants[pine.genes.variant as usize % crate::assets::VARIANTS].clone();
        let [near, mid, far, distant, gone] = trees.map(|t| shown(&app, t));
        assert_eq!(near, [v.base, v.wood, v.foliage]);
        assert_eq!(mid, [v.base, v.wood_mid, v.foliage_mid]);
        assert!(v.foliage_mid.is_some());
        // The far trunk reaches the ground: no stump with it.
        assert_eq!(far, [None, v.wood_lod, v.foliage_lod]);
        assert_eq!(distant, [None, v.wood_distant, v.foliage_distant]);
        assert!(v.foliage_distant.is_some());
        assert_eq!(gone, [None; 3]);
        // Only trees within the shadow reach cast shadows: what each tree's wood casts with,
        // itself or its stand-in.
        let casts = |app: &App, t: Entity| {
            let p = app.world.get::<SceneryTreeVisual>(t).unwrap().parts[1];
            let r = app.world.get::<MeshRenderer>(p).unwrap();
            if r.cast_shadows {
                return Some(r.mesh.clone());
            }
            let s = app.world.get::<crate::shadow_standin::StandIn>(p)?.0;
            let s = app.world.get::<MeshRenderer>(s).unwrap();
            (s.visible && s.cast_shadows).then(|| s.mesh.clone())
        };
        let handle = |m: Option<Handle<Mesh>>| Some(engine_render::MeshRef::Handle(m.unwrap()));
        // The near tree casts its middle level's shadow, through a stand-in.
        assert_eq!(casts(&app, trees[0]), handle(v.wood_mid));
        let p = app.world.get::<SceneryTreeVisual>(trees[0]).unwrap().parts[1];
        let s = app
            .world
            .get::<crate::shadow_standin::StandIn>(p)
            .unwrap()
            .0;
        assert!(app.world.get::<engine_render::ShadowOnly>(s).is_some());
        assert_eq!(casts(&app, trees[1]), handle(v.wood_mid));
        assert_eq!(casts(&app, trees[2]), handle(v.wood_lod));
        assert_eq!(casts(&app, trees[3]), None);
        // In the coarse shadow maps the near and middle trees cast their far level, through a
        // second stand-in; their middle level stays in the fine maps; each map gets one.
        use crate::shadow_standin::{COARSE_TEXEL_M, CoarseStandIn};
        use engine_render::ShadowTexelRange;
        let coarse = |app: &App, t: Entity| {
            let p = app.world.get::<SceneryTreeVisual>(t).unwrap().parts[1];
            let s = app.world.get::<CoarseStandIn>(p)?.0;
            assert!(app.world.get::<engine_render::ShadowOnly>(s).is_some());
            let range = *app.world.get::<ShadowTexelRange>(s).unwrap();
            let s = app.world.get::<MeshRenderer>(s).unwrap();
            (s.visible && s.cast_shadows).then(|| (s.mesh.clone(), range))
        };
        let fine_range = |app: &App, t: Entity| {
            let p = app.world.get::<SceneryTreeVisual>(t).unwrap().parts[1];
            let caster = app.world.get::<StandIn>(p).map_or(p, |s| s.0);
            app.world
                .get::<ShadowTexelRange>(caster)
                .copied()
                .unwrap_or_default()
        };
        use crate::shadow_standin::StandIn;
        for t in [trees[0], trees[1]] {
            assert_eq!(
                coarse(&app, t),
                Some((
                    handle(v.wood_lod).unwrap(),
                    ShadowTexelRange::from_texels(COARSE_TEXEL_M)
                ))
            );
            assert_eq!(
                fine_range(&app, t),
                ShadowTexelRange::finer_than(COARSE_TEXEL_M)
            );
        }
        // The far tree casts its middle level into the finest maps, through a stand-in, and
        // itself into the others: its shadow keeps its shape as the view switches level.
        let far_casts = |app: &App, t: Entity| {
            let p = app.world.get::<SceneryTreeVisual>(t).unwrap().parts[1];
            let r = app.world.get::<MeshRenderer>(p).unwrap();
            assert!(r.cast_shadows);
            let own = app.world.get::<ShadowTexelRange>(p).copied();
            let s = app.world.get::<StandIn>(p).expect("a fine stand-in").0;
            assert!(app.world.get::<engine_render::ShadowOnly>(s).is_some());
            let fine = app.world.get::<MeshRenderer>(s).unwrap().mesh.clone();
            (r.mesh.clone(), own, fine, fine_range(app, t))
        };
        use crate::shadow_standin::FAR_FINE_TEXEL_M;
        let far = (
            handle(v.wood_lod).unwrap(),
            Some(ShadowTexelRange::from_texels(FAR_FINE_TEXEL_M)),
            handle(v.wood_mid).unwrap(),
            ShadowTexelRange::finer_than(FAR_FINE_TEXEL_M),
        );
        assert_eq!(coarse(&app, trees[2]), None);
        assert_eq!(far_casts(&app, trees[2]), far);
        // Crowns cast one-sided copies of their cards (each card's shadow once), never
        // themselves: the middle level into the fine maps, the far level into the coarse ones.
        let copy_of = |of: Option<Handle<Mesh>>| {
            let (_, copy) = v
                .one_sided
                .iter()
                .find(|(o, _)| Some(*o) == of)
                .expect("a one-sided copy");
            *copy
        };
        let crown_casts = |app: &App, t: Entity| {
            let p = app.world.get::<SceneryTreeVisual>(t).unwrap().parts[2];
            assert!(!app.world.get::<MeshRenderer>(p).unwrap().cast_shadows);
            let mesh = |s: Entity| app.world.get::<MeshRenderer>(s).unwrap().mesh.clone();
            let fine = mesh(app.world.get::<StandIn>(p).expect("a fine stand-in").0);
            let coarse = mesh(app.world.get::<CoarseStandIn>(p).expect("a coarse one").0);
            (fine, coarse)
        };
        let crown = (
            engine_render::MeshRef::Handle(copy_of(v.foliage_mid)),
            engine_render::MeshRef::Handle(copy_of(v.foliage_lod)),
        );
        for t in &trees[..3] {
            assert_eq!(crown_casts(&app, *t), crown);
        }
        let store = app.world.resource::<engine_assets::Assets<Mesh>>();
        let tris = |h: Handle<Mesh>| store.get(h).unwrap().indices.len() / 3;
        assert_eq!(
            tris(copy_of(v.foliage_mid)) * 2,
            tris(v.foliage_mid.unwrap())
        );
        // The camera walks up to the far tree: it draws in full detail within a few frames.
        app.world.get_mut::<Transform>(cam).unwrap().translation = DVec3::new(140.0, 0.0, 0.0);
        app.update_n(SLICES as usize + 1);
        assert_eq!(shown(&app, trees[2]), [v.base, v.wood, v.foliage]);
        assert_eq!(casts(&app, trees[2]), handle(v.wood_mid));
        // The tree left behind casts like the far one did, its coarse stand-in gone.
        assert_eq!(coarse(&app, trees[0]), None);
        assert_eq!(far_casts(&app, trees[0]), far);
        // Not plants: nothing grows them, and the ecology never sees them.
        let mut plants = app.world.query::<&Plant>();
        assert_eq!(plants.iter(&app.world).count(), 0);
    }

    #[test]
    fn walking_up_to_a_tree_cross_fades_its_detail() {
        use crate::lod_fade::FadeGhost;
        use engine_render::DitherFade;
        let mut app = app();
        let library = app.world.resource::<PlantLibrary>().clone();
        let pine = SceneryTree::new(&library, "pine", 7).unwrap();
        let cam = app
            .world
            .spawn((Camera::default(), Transform::from_translation(DVec3::ZERO)))
            .id();
        let tree = app
            .world
            .spawn((
                Transform::from_translation(DVec3::new(150.0, 0.0, 0.0)),
                pine,
            ))
            .id();
        app.update_n(SLICES as usize + 2);
        let before = shown(&app, tree);
        // Walk up at 1.5 m a frame (90 m/s at 60 fps: brisk, but no cut).
        let (mut ghosts_seen, mut dithered_seen) = (0, 0);
        for k in 1..=80 {
            app.world.get_mut::<Transform>(cam).unwrap().translation =
                DVec3::new(1.5 * k as f64, 0.0, 0.0);
            app.update();
            let mut ghosts = app.world.query_filtered::<(), With<FadeGhost>>();
            ghosts_seen += ghosts.iter(&app.world).count();
            let parts = app.world.get::<SceneryTreeVisual>(tree).unwrap().parts;
            dithered_seen += parts
                .iter()
                .filter(|&&p| app.world.get::<DitherFade>(p).is_some())
                .count();
        }
        assert_ne!(
            shown(&app, tree),
            before,
            "the tree should be in full detail by now"
        );
        assert!(
            ghosts_seen > 0 && dithered_seen > 0,
            "it switched without a fade"
        );
        // A second after, every fade is over: no ghosts, no dither left on the parts.
        app.update_n(60);
        let mut ghosts = app.world.query_filtered::<(), With<FadeGhost>>();
        assert_eq!(ghosts.iter(&app.world).count(), 0);
        let parts = app.world.get::<SceneryTreeVisual>(tree).unwrap().parts;
        assert!(
            parts
                .iter()
                .all(|&p| app.world.get::<DitherFade>(p).is_none())
        );
    }

    /// Brightsund's woods: a tree planted while the camera glides on dithers in, and one taken
    /// away dithers out and is gone half a second later; right after a cut both happen at once.
    #[test]
    fn streamed_trees_fade_in_and_retired_ones_fade_out() {
        use engine_render::DitherFade;
        let mut app = app();
        let library = app.world.resource::<PlantLibrary>().clone();
        let pine = SceneryTree::new(&library, "pine", 11).unwrap();
        let cam = app
            .world
            .spawn((Camera::default(), Transform::from_translation(DVec3::ZERO)))
            .id();
        let glide = |app: &mut App, k: usize| {
            for _ in 0..k {
                let x = app.world.get::<Transform>(cam).unwrap().translation.x;
                app.world.get_mut::<Transform>(cam).unwrap().translation.x = x + 0.5;
                app.update();
            }
        };
        glide(&mut app, crate::lod_fade::SETTLED_FRAMES as usize + 2);
        let at = Transform::from_translation(DVec3::new(120.0, 0.0, 0.0));
        let tree = app.world.spawn((at, pine, StreamedTree)).id();
        let mut dithered = 0;
        for _ in 0..8 {
            glide(&mut app, 1);
            if let Some(v) = app.world.get::<SceneryTreeVisual>(tree) {
                dithered += v
                    .parts
                    .iter()
                    .filter(|&&p| app.world.get::<DitherFade>(p).is_some())
                    .count();
            }
        }
        assert!(dithered > 0, "the planted tree appeared at once");
        glide(&mut app, 60);
        app.world.entity_mut(tree).insert(RetireTree::default());
        glide(&mut app, 2);
        assert!(app.world.get_entity(tree).is_ok(), "it went at once");
        let parts = app.world.get::<SceneryTreeVisual>(tree).unwrap().parts;
        assert!(
            parts.iter().any(|&p| app
                .world
                .get::<DitherFade>(p)
                .is_some_and(|d| d.hidden() > 0.0)),
            "it is not fading out"
        );
        glide(&mut app, 40);
        assert!(app.world.get_entity(tree).is_err(), "it never went");
        assert!(parts.iter().all(|&p| app.world.get_entity(p).is_err()));
        // After a cut: planted and taken away at once.
        app.world.get_mut::<Transform>(cam).unwrap().translation.x += 5_000.0;
        let far = Transform::from_translation(DVec3::new(5_200.0, 0.0, 0.0));
        let tree = app.world.spawn((far, pine, StreamedTree)).id();
        app.update_n(3);
        let parts = app.world.get::<SceneryTreeVisual>(tree).unwrap().parts;
        assert!(
            parts
                .iter()
                .all(|&p| app.world.get::<DitherFade>(p).is_none())
        );
        app.world.entity_mut(tree).insert(RetireTree::default());
        app.update_n(2);
        assert!(app.world.get_entity(tree).is_err());
    }

    /// Brightsund moves the world under its camera every 600 m (a floating origin): that is
    /// not a cut, so trees planted just after still fade in.
    #[test]
    fn a_world_shift_is_not_a_cut() {
        let mut app = app();
        let cam = app
            .world
            .spawn((Camera::default(), Transform::from_translation(DVec3::ZERO)))
            .id();
        for _ in 0..crate::lod_fade::SETTLED_FRAMES + 2 {
            app.world.get_mut::<Transform>(cam).unwrap().translation.x += 0.5;
            app.update();
        }
        let settled = |app: &App| app.world.resource::<crate::lod_fade::LodFades>().settled();
        assert!(settled(&app));
        app.world.write_message(engine_world::WorldShift {
            translation: DVec3::new(-600.0, 0.0, 0.0),
            ..engine_world::WorldShift::IDENTITY
        });
        app.update_n(3);
        let x = app.world.get::<Transform>(cam).unwrap().translation.x;
        assert!(x < -500.0, "the camera did not move with the world: {x}");
        assert!(settled(&app), "the shift read as a cut");
    }
}
