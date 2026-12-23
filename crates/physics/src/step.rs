//! The fixed-step system: read the ECS, step every region, write the results back.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine_core::ecs::system::SystemState;
use engine_core::math::{DVec3, Mat3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::tasks::{TaskPool, TaskPoolBuilder};
use engine_world::physics::{
    ApplyImpulse, BodyKind, CharacterController, CharacterMove, CharacterState, Collider,
    ContactEvent, ExternalForce, Joint, MassProperties, RigidBody, SwitchedOff, Velocity,
};
use engine_world::{
    ContactKind, FocusPoints, Gravity, GroundContact, NoiseEvent, SimulationFocus, SimulationRange,
    SurfaceMaterials, Water, WorldImpulse,
};
use rapier3d::prelude::{
    ActiveHooks, ColliderHandle, ImpulseJointHandle, PhysicsWorld, Pose, QueryFilter as RFilter,
    RigidBodyHandle, SharedShape,
};

use crate::buoyancy::{Surface, WATER_DENSITY};
use crate::character;
use crate::convert;
use crate::settings::PhysicsSettings;
use crate::sim::{BodyWrite, ContactFilter, MaterialCache, RegionId, Simulation};
use crate::{FineSteps, PhysicsStats, SharedSimulation};
use engine_core::ecs::entity::EntityHashMap;
use engine_core::transform::TransformInterpolation;
use engine_world::physics::PhysicsQueries;

/// Where entities are and what they hang from: read from the world (the demos, the report) or
/// through a plain system's queries ([`SyncView`], [`WriteBack`]).
pub(crate) trait Poses {
    fn transform(&self, e: Entity) -> Option<Transform>;
    fn parent(&self, e: Entity) -> Option<Entity>;
}

impl Poses for World {
    fn transform(&self, e: Entity) -> Option<Transform> {
        self.get::<Transform>(e).copied()
    }
    fn parent(&self, e: Entity) -> Option<Entity> {
        self.get::<ChildOf>(e).map(|p| p.parent())
    }
}

/// World pose (translation, rotation, scale) of `e`, composing `Transform`s up the hierarchy.
/// `GlobalTransform` is only updated in `PostUpdate`, so the step computes poses itself.
pub(crate) fn world_pose(world: &impl Poses, e: Entity) -> Option<Transform> {
    let t = world.transform(e)?;
    match world.parent(e) {
        Some(p) => Some(world_pose(world, p)?.mul_transform(&t)),
        None => Some(t),
    }
}

/// What [`physics_sync`] reads of the entities it is told about, as queries: a plain system
/// rather than an exclusive one, so the fixed step's other work runs beside it (an exclusive
/// system waits for an idle pool first, engine-perf/fixed-step-chain.md). All reads.
#[derive(SystemParam)]
pub(crate) struct SyncView<'w, 's> {
    transforms: Query<'w, 's, &'static Transform>,
    parents: Query<'w, 's, &'static ChildOf>,
    children: Query<'w, 's, &'static Children>,
    bodies: Query<'w, 's, &'static RigidBody>,
    colliders: Query<'w, 's, &'static Collider>,
    joints: Query<'w, 's, (&'static Joint, Option<&'static crate::BreakTorque>)>,
    controllers: Query<'w, 's, (&'static CharacterController, Has<CharacterState>)>,
    forced: Query<'w, 's, (), With<ExternalForce>>,
    velocities: Query<'w, 's, &'static Velocity>,
}

impl Poses for SyncView<'_, '_> {
    fn transform(&self, e: Entity) -> Option<Transform> {
        self.transforms.get(e).ok().copied()
    }
    fn parent(&self, e: Entity) -> Option<Entity> {
        self.parents.get(e).ok().map(|p| p.parent())
    }
}

/// The nearest entity at or above `e` (including `e`) with a `RigidBody`.
fn owning_body(view: &SyncView, e: Entity) -> Option<(Entity, BodyKind)> {
    let mut cur = e;
    loop {
        if let Ok(rb) = view.bodies.get(cur) {
            return Some((cur, rb.kind));
        }
        cur = view.parent(cur)?;
    }
}

/// `e` and its descendants that carry a `Collider` and belong to `body` (stopping at
/// descendants that are bodies themselves).
fn colliders_of(view: &SyncView, body: Entity, out: &mut Vec<Entity>) {
    let mut stack = vec![body];
    while let Some(e) = stack.pop() {
        if e != body && view.bodies.contains(e) {
            continue;
        }
        if view.colliders.contains(e) {
            out.push(e);
        }
        if let Ok(children) = view.children.get(e) {
            stack.extend(children.iter());
        }
    }
}

type Removed<'w, 's> = (
    RemovedComponents<'w, 's, RigidBody>,
    RemovedComponents<'w, 's, Collider>,
    RemovedComponents<'w, 's, Joint>,
    RemovedComponents<'w, 's, CharacterController>,
    RemovedComponents<'w, 's, ExternalForce>,
);

/// Entities whose physics components were removed, noted every frame (`Last`) so removals in
/// frames without a fixed step aren't missed.
#[derive(Resource, Default)]
pub(crate) struct PendingRemovals(Vec<Entity>);

pub(crate) fn note_removals(
    mut pending: ResMut<PendingRemovals>,
    mut bodies: RemovedComponents<RigidBody>,
    mut colliders: RemovedComponents<Collider>,
    mut joints: RemovedComponents<Joint>,
    mut characters: RemovedComponents<CharacterController>,
    mut forces: RemovedComponents<ExternalForce>,
) {
    pending.0.extend(bodies.read());
    pending.0.extend(colliders.read());
    pending.0.extend(joints.read());
    pending.0.extend(characters.read());
    pending.0.extend(forces.read());
}

/// What changed since the last sync, for [`physics_sync`].
#[allow(clippy::type_complexity)]
#[derive(SystemParam)]
pub(crate) struct SyncChanges<'w, 's> {
    bodies: Query<'w, 's, Entity, Changed<RigidBody>>,
    colliders: Query<'w, 's, Entity, (With<Collider>, Or<(Changed<Collider>, Changed<ChildOf>)>)>,
    moved_colliders: Query<'w, 's, Entity, (With<Collider>, Changed<Transform>)>,
    joints: Query<'w, 's, Entity, Changed<Joint>>,
    characters: Query<'w, 's, Entity, Changed<CharacterController>>,
    body_inputs: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            Option<&'static Velocity>,
            Option<&'static ExternalForce>,
        ),
        (
            With<RigidBody>,
            Or<(
                Changed<Transform>,
                Changed<Velocity>,
                Changed<ExternalForce>,
            )>,
        ),
    >,
    time_scaled: Query<'w, 's, (Entity, &'static LocalTimeScale), With<RigidBody>>,
    fine: Query<'w, 's, (Entity, &'static FineSteps), With<RigidBody>>,
    character_inputs: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            Option<&'static CharacterMove>,
            Option<&'static LocalTimeScale>,
        ),
        With<CharacterController>,
    >,
}

/// The resources [`physics_sync`] reads.
#[derive(SystemParam)]
pub(crate) struct SyncEnv<'w> {
    settings: Res<'w, PhysicsSettings>,
    materials: Res<'w, SurfaceMaterials>,
    range: Option<Res<'w, SimulationRange>>,
    ground: Option<Res<'w, engine_world::Ground>>,
    gravity: Res<'w, Gravity>,
    foci: Option<Res<'w, FocusPoints>>,
    water: Option<Res<'w, Water>>,
    time: Res<'w, Time>,
}

/// What the three parts of the physics step hand each other: [`physics_sync`] reads the
/// world, [`physics_simulate`] steps Rapier, [`physics_write_back`] writes the results.
#[derive(Resource, Default)]
pub(crate) struct StepCarry {
    started: Option<Instant>,
    /// Time the step's own three parts took so far, ms: not the span from the first's start
    /// to the last's end, which holds whatever ran beside `physics_simulate` and waited for
    /// the lock ([`PhysicsStats::step_ms`]).
    work_ms: f64,
    settings: PhysicsSettings,
    gravity: Gravity,
    foci: Vec<DVec3>,
    water: Option<Water>,
    dt: f32,
    /// New bodies, to get their companion components.
    inserts: Vec<Entity>,
    substeps: u32,
    report: bool,
    /// Synced, with Rapier's part left for [`kick_step`] (`PhysicsSettings::overlap_frame`).
    deferred: bool,
}

/// The physics step, first part (`FixedUpdate`, `SimSet::Physics`): read what gameplay
/// changed (bodies, colliders, joints, characters, poses, velocities, forces, impulses) into
/// the simulation. A plain system, reading through queries: round 29 on the RTX 5080 PC had
/// it exclusive, 0.68 ms alone in the fortress's 7.75 ms step, after waiting for an idle pool.
/// `PhysicsQueries` is taken for writing only so that nothing querying physics runs beside it
/// and waits on the simulation's lock.
#[allow(clippy::too_many_arguments)]
pub(crate) fn physics_sync(
    shared: Res<SharedSimulation>,
    _readers: ResMut<PhysicsQueries>,
    env: SyncEnv,
    view: SyncView,
    changes: SyncChanges,
    (mut pending, removed): (ResMut<PendingRemovals>, Removed),
    (mut impulses, mut blasts): (MessageReader<ApplyImpulse>, MessageReader<WorldImpulse>),
    (mut carry, mut flight): (ResMut<StepCarry>, ResMut<InFlight>),
    focus_bodies: Query<Entity, With<SimulationFocus>>,
) {
    // A step still beside the frame or never kicked: `First` finishes those
    // (`finish_step`), so only a schedule run without `First` gets here with one. Step it
    // now; this step's write back writes both (as two substeps would be).
    let leftover = finish_unwritten(&shared, &mut carry, &mut flight);
    let started = Instant::now();
    let shared = shared.0.clone();
    // (Queries from other threads hold it for reading.)
    let lock = tracing::info_span!("simulation lock").entered();
    let mut sim = shared.write();
    drop(lock);
    let sync = tracing::info_span!("sync from world").entered();

    // ---------------------------------------------------------------- settings & environment
    let mut settings = env.settings.clone();
    if let Some(on) = overlap_override() {
        settings.overlap_frame = on;
    }
    if settings != sim.settings {
        if settings.articulated_joints != sim.settings.articulated_joints {
            sim.unmake_joints();
        }
        sim.settings = settings.clone();
        for r in sim.regions.iter_mut().flatten() {
            settings.apply_to(&mut r.world.integration_parameters);
        }
    }
    let materials_changed = env.materials.is_changed() || sim.materials.0.is_empty();
    if materials_changed {
        let table = &env.materials;
        sim.materials = MaterialCache(
            table
                .materials
                .iter()
                .map(|m| (m.friction, m.restitution, crate::rolling::sinkage(m)))
                .collect(),
        );
        sim.refresh_materials();
    }
    sim.range = env.range.as_deref().copied();
    sim.ground = env.ground.as_deref().cloned();
    let gravity = env.gravity.clone();
    let mut foci = env
        .foci
        .as_ref()
        .map(|f| f.points.clone())
        .unwrap_or_default();
    // `FocusPoints` is gathered once a frame, but a frame can hold many steps (a slow frame
    // catching up, a time warp, a film's long frames). A focus that is itself a body (a rocket
    // flown as the camera's anchor) moved on in those steps, and measured against where it
    // was at the frame's start its own region went past the simulation range and stopped
    // stepping mid-frame (Rocketry: 7.8 km/s, frozen after ~28 km, at 240 steps a frame).
    // So such a focus also counts where its body is now.
    for e in &focus_bodies {
        if let Some(b) = sim.bodies.get(&e)
            && let Some(r) = sim.regions.get(b.region as usize).and_then(|r| r.as_ref())
            && let Some(rb) = r.world.bodies.get(b.handle)
        {
            let at = r.global(rb.translation());
            // (At 60 fps it is where the frame's focus point already is.)
            if foci.iter().all(|f| f.distance(at) > 50.0) {
                foci.push(at);
            }
        }
    }
    let water = env.water.as_deref().cloned();
    let dt = env.time.delta_secs();

    // ---------------------------------------------------------------- removals
    let _part = tracing::info_span!("sync removals").entered();
    let _piece = crate::report::Piece::start("sync: removals");
    let mut gone: Vec<Entity> = std::mem::take(&mut pending.0);
    {
        let (mut rb, mut co, mut jo, mut ch, mut fo) = removed;
        gone.extend(rb.read());
        gone.extend(co.read());
        gone.extend(jo.read());
        gone.extend(ch.read());
        gone.extend(fo.read());
    }
    let mut dirty_colliders: Vec<Entity> = Vec::new();
    let mut removed: Vec<Entity> = Vec::new();
    for e in gone {
        if !view.bodies.contains(e) {
            dirty_colliders.extend(sim.forget_body(e));
        }
        if !view.colliders.contains(e) && sim.colliders.contains_key(&e) {
            removed.push(e);
        }
        if !view.colliders.contains(e) {
            sim.pending_statics.remove(&e);
        }
        if !view.joints.contains(e) && sim.joints.contains_key(&e) {
            sim.remove_joint(e);
        }
        if !view.controllers.contains(e) && sim.characters.contains_key(&e) {
            sim.remove_character(e);
        }
        // A removed `ExternalForce` stops pushing (it kept its last force before).
        let unforced = (Vec3::ZERO, Vec3::ZERO, None);
        if !view.forced.contains(e)
            && let Some(entry) = sim.bodies.get_mut(&e)
            && entry.external != unforced
        {
            entry.external = unforced;
            entry.forces_set = true;
            sim.forced.insert(e);
        }
    }
    sim.remove_colliders(&removed);

    drop((_part, _piece));
    // ---------------------------------------------------------------- bodies
    let _part = tracing::info_span!("sync bodies").entered();
    let _piece = crate::report::Piece::start("sync: bodies");
    let mut inserts: Vec<Entity> = leftover;
    // (With those whose `Transform` was non-finite when they were to be made.)
    let unplaced = std::mem::take(&mut sim.unplaced);
    let again = unplaced
        .into_iter()
        .filter(|e| !changes.bodies.contains(*e) && view.bodies.contains(*e));
    for e in changes.bodies.iter().chain(again) {
        let desc = view.bodies.get(e).unwrap().clone();
        let existing = sim.bodies.get(&e).map(|b| b.kind);
        if desc.kind == BodyKind::Static {
            if existing.is_some() {
                dirty_colliders.extend(sim.remove_body(e));
            }
            colliders_of(&view, e, &mut dirty_colliders);
            continue;
        }
        if existing == Some(desc.kind) {
            sim.update_body_params(e, &desc);
            continue;
        }
        let Some(pose) = world_pose(&view, e) else {
            continue;
        };
        // Nowhere to put it (and no region can be anchored at a non-finite place): it is made
        // when its `Transform` is finite.
        if !sim.takes(e, "Transform", finite_pose(&pose)) {
            dirty_colliders.extend(sim.remove_body(e));
            sim.unplaced.push(e);
            continue;
        }
        let velocity = view.velocities.get(e).ok().copied().unwrap_or_default();
        let velocity = if sim.takes(e, "Velocity", finite_velocity(&velocity)) {
            velocity
        } else {
            Velocity::default()
        };
        let parent = view.parent(e);
        dirty_colliders.extend(sim.remove_body(e));
        sim.create_body(
            e,
            &desc,
            (pose.translation, pose.rotation),
            velocity,
            parent,
        );
        colliders_of(&view, e, &mut dirty_colliders);
        inserts.push(e);
    }

    drop((_part, _piece));
    // ---------------------------------------------------------------- colliders
    let _part = tracing::info_span!("sync colliders").entered();
    let _piece = crate::report::Piece::start("sync: colliders");
    let colliders_started = Instant::now();
    let mut moved_statics = 0usize;
    dirty_colliders.extend(changes.colliders.iter());
    for e in changes.moved_colliders.iter() {
        match sim.colliders.get(&e) {
            // Our own writes to a body's Transform move its colliders already.
            Some(c) if c.body == Some(e) => {}
            Some(c) if c.body.is_none() => {
                // A world shift moves the cached pose along with the entity: nothing to do.
                if let Some(p) = world_pose(&view, e)
                    && (c.world_pose.0.distance(p.translation) > 1e-6
                        || !c.world_pose.1.abs_diff_eq(p.rotation, 1e-6))
                {
                    sim.move_static(e, (p.translation, p.rotation));
                    moved_statics += 1;
                }
            }
            // (One being built is placed where it is when it's done.)
            None if sim.pending_statics.contains_key(&e) => {}
            _ => dirty_colliders.push(e),
        }
    }
    dirty_colliders.sort();
    dirty_colliders.dedup();
    let dirty_ms = colliders_started.elapsed().as_secs_f64() * 1000.0;
    // Read in place, not copied: a copy of a big mesh (and freeing it after) cost 10-50 ms of
    // a sync on the VM while zones were loading, about as much as building it.
    let mut wanted: Vec<(Entity, &Collider, Transform)> = dirty_colliders
        .into_iter()
        .filter_map(|e| Some((e, view.colliders.get(e).ok()?, world_pose(&view, e)?)))
        .collect();
    let read_ms = colliders_started.elapsed().as_secs_f64() * 1000.0 - dirty_ms;
    // Big static meshes go off the frame unless something moving is near them already
    // (`crate::shape_jobs`).
    let (mut off_frame, mut held_near) = (0usize, 0usize);
    if settings.static_meshes_off_frame {
        let mut movers: Option<Vec<crate::shape_jobs::Mover>> = None;
        // Light statics placed here this sync, and their points.
        let (mut light, mut light_points) = (0usize, 0usize);
        wanted.retain(|(e, desc, pose)| {
            // A changed collider's earlier job is dropped either way.
            sim.pending_statics.remove(e);
            let found = owning_body(&view, *e);
            if found.is_some_and(|(b, k)| k != BodyKind::Static && sim.bodies.contains_key(&b)) {
                return true;
            }
            let heavy = crate::shape_jobs::heavy(&desc.shape);
            if !heavy {
                // (Most syncs: a few, all here.)
                light += 1;
                light_points += shape_points(&desc.shape);
                if light <= INLINE_STATICS && light_points <= INLINE_POINTS {
                    return true;
                }
            }
            let (lo, hi) = crate::shape_jobs::world_bounds(
                &desc.shape,
                pose.translation,
                pose.rotation,
                pose.scale,
            );
            // Near something moving it goes first: a changed shape's old one stands in while
            // the new one is built (a few steps at most), and what is near a new one waits
            // for it, held (`place_pending_statics`).
            let movers = movers.get_or_insert_with(|| crate::shape_jobs::movers(&sim));
            let replacing = sim.colliders.get(e).is_some_and(|c| c.body.is_none());
            let near = crate::shape_jobs::near(movers, lo, hi);
            // A light one past this sync's share waits its turn in the queue, unless something
            // moving is near it: built and placed here, it holds nothing up.
            if !heavy && near {
                return true;
            }
            // (Its points are shared, not copied: copies took 24-48 ms for a zone's 54-89
            // meshes on the VM.)
            let Some(job) = crate::shape_jobs::Job::spawn(desc.shape.clone(), pose.scale, near)
            else {
                return true;
            };
            held_near += usize::from(near && !replacing);
            sim.pending_statics.insert(
                *e,
                crate::shape_jobs::Pending {
                    job,
                    desc: convert::shapeless(desc),
                    scale: pose.scale,
                    lo,
                    hi,
                    waited: 0,
                    held: 0,
                    replacing: near && replacing,
                },
            );
            off_frame += 1;
            false
        });
    }
    let moved_ms = colliders_started.elapsed().as_secs_f64() * 1000.0;
    let built_started = Instant::now();
    let shapes = build_shapes(&wanted);
    let built_ms = built_started.elapsed().as_secs_f64() * 1000.0;
    let (wanted_n, points) = (
        wanted.len(),
        wanted
            .iter()
            .map(|w| shape_points(&w.1.shape))
            .sum::<usize>(),
    );
    let (mut attached, mut statics) = (0usize, 0usize);
    let placed_started = Instant::now();
    for ((e, desc, pose), shape) in wanted.into_iter().zip(shapes) {
        let Some(shape) = shape else {
            engine_core::log::warn!(
                "physics: collider on {e} has a shape that can't be built ({:?}); skipped",
                std::mem::discriminant(&desc.shape)
            );
            continue;
        };
        let found = owning_body(&view, e);
        let owner = found.filter(|(b, k)| *k != BodyKind::Static && sim.bodies.contains_key(b));
        match owner {
            Some((body, _)) => {
                let body_pose = world_pose(&view, body).unwrap_or_default();
                let inv = body_pose.rotation.inverse();
                let local = Pose::from_parts(
                    inv * (pose.translation - body_pose.translation).as_vec3(),
                    inv * pose.rotation,
                );
                let (f, r) = sim.materials.get(desc.surface);
                sim.attach_collider(e, body, desc, shape, local, f, r);
                attached += 1;
            }
            None => {
                sim.add_static(
                    e,
                    found.map(|(b, _)| b),
                    desc,
                    shape,
                    (pose.translation, pose.rotation),
                );
                statics += 1;
            }
        }
    }
    let statics_ms = placed_started.elapsed().as_secs_f64() * 1000.0;
    let (pending_placed, waited_ms, pending_ms) = place_pending_statics(&view, &mut sim);
    sim.tidy_rebuilt_contacts();
    let total_ms = colliders_started.elapsed().as_secs_f64() * 1000.0;
    if total_ms > 5.0 && crate::report::wanted() {
        engine_core::log::info!(
            "physics: syncing colliders took {total_ms:.1} ms: {moved_statics} statics moved \
             ({moved_ms:.1} ms: dirty list {dirty_ms:.1}, reading {read_ms:.1}); {wanted_n} built \
             ({points} points, {built_ms:.1} ms); {attached} attached, {statics} static placed \
             ({statics_ms:.1} ms); {off_frame} queued off the frame ({held_near} with movers \
             near); {pending_placed} placed from off the frame ({pending_ms:.1} ms, \
             {waited_ms:.1} of it waiting), {} pending",
            sim.pending_statics.len()
        );
    }

    drop((_part, _piece));
    // ---------------------------------------------------------------- joints
    let _part = tracing::info_span!("sync joints and characters").entered();
    let _piece = crate::report::Piece::start("sync: joints and characters");
    for e in changes.joints.iter() {
        let (desc, break_torque) = view.joints.get(e).unwrap();
        let desc = desc.clone();
        // A world shift moves world anchors in the cache too.
        if sim.joints.get(&e).is_some_and(|j| j.desc == desc) {
            continue;
        }
        sim.remove_joint(e);
        let mut entry = crate::sim::JointEntry::new(desc);
        entry.break_torque = break_torque.map(|b| b.0);
        sim.joints.insert(e, entry);
    }
    if !sim.regroup.is_empty() {
        let graph = sim.joint_graph();
        sim.rearticulate(&graph);
    }
    // The articulation budget looks every few steps, and whenever joints are being made (so a
    // new ragdoll past the budget starts on constraint joints).
    sim.budget_clock += 1;
    let mut graph = None;
    if sim.settings.articulated_joints
        && (sim.budget_clock >= crate::sim::BUDGET_EVERY
            || sim
                .joints
                .values()
                .any(|j| j.created.is_none() && !sim.waits_for_a_body(j)))
    {
        sim.budget_clock = 0;
        let g = sim.joint_graph();
        let lookup = |x: Entity| world_pose(&view, x).map(|t| (t.translation, t.rotation));
        sim.budget_articulations(&g, &foci, &lookup);
        graph = Some(g);
    }
    let mut waiting: Vec<Entity> = sim
        .joints
        .iter()
        .filter(|(_, j)| j.created.is_none() && !sim.waits_for_a_body(j))
        .map(|(e, _)| *e)
        .collect();
    // In entity order, not the hash map's: the order joints reach Rapier is the order it solves
    // them in, and a hash order moves with every id (five resources added elsewhere shifted
    // them all and kept the proving ground's watchtower standing).
    waiting.sort_unstable();
    let graph = match graph {
        Some(g) => g,
        None if waiting.is_empty() => Default::default(),
        None => sim.joint_graph(),
    };
    for e in waiting {
        let lookup = |x: Entity| world_pose(&view, x).map(|t| (t.translation, t.rotation));
        sim.create_joint(e, &lookup, &graph);
    }
    if !sim.rehang.is_empty() {
        let graph = sim.joint_graph();
        sim.hang_loads(&graph);
    }

    // ---------------------------------------------------------------- characters
    for e in changes.characters.iter() {
        let (desc, has_state) = view.controllers.get(e).unwrap();
        let desc = *desc;
        let at = world_pose(&view, e)
            .map(|t| t.translation)
            .unwrap_or_default();
        // (One with a non-finite `Transform` is made below, once it is finite.)
        if !sim.characters.contains_key(&e) && !sim.takes(e, "Transform", at.is_finite()) {
            continue;
        }
        sim.create_character(e, &desc, at);
        if !has_state {
            inserts.push(e);
        }
    }
    for (e, t, mv, local) in changes.character_inputs.iter() {
        if !sim.characters.contains_key(&e) {
            // Its `Transform` was non-finite when it was to be made.
            if t.translation.is_finite()
                && let Ok((desc, has_state)) = view.controllers.get(e)
                && let Some(at) = world_pose(&view, e).filter(finite_pose)
            {
                sim.create_character(e, &desc.clone(), at.translation);
                if !has_state {
                    inserts.push(e);
                }
            }
            continue;
        }
        // A non-finite `Transform` or `CharacterMove` moves it nowhere: it stays where it is
        // (the write back puts its `Transform` right) and wants to go nowhere.
        let placed = sim.takes(e, "Transform", t.translation.is_finite());
        let desired = mv.map(|m| m.velocity).unwrap_or_default();
        let desired = if sim.takes(e, "CharacterMove", desired.is_finite()) {
            desired
        } else {
            Vec3::ZERO
        };
        let c = sim.characters.get_mut(&e).unwrap();
        let teleported = placed && c.written != Some(t.translation);
        c.desired = desired;
        c.world_dt = dt;
        c.dt = if let Some(l) = local {
            env.time.delta_for(Some(l))
        } else {
            dt
        };
        if teleported {
            // Taken as written, so the write back knows a later move of gameplay's from it.
            c.written = Some(t.translation);
            let (rid, body) = (c.region, c.body);
            let region = sim.region_mut(rid);
            let local_p = region.local(t.translation);
            if let Some(rb) = region.world.bodies.get_mut(body) {
                rb.set_translation(local_p, true);
                rb.set_next_kinematic_translation(local_p);
            }
        }
    }

    drop((_part, _piece));
    // ---------------------------------------------------------------- gameplay inputs
    let _part = tracing::info_span!("sync inputs").entered();
    let _piece = crate::report::Piece::start("sync: inputs");
    for (e, t, v, f) in changes.body_inputs.iter() {
        let (t, mut v, mut f) = (*t, v.copied(), f.copied());
        // Non-finite inputs stop here ([`Simulation::takes`]): the body stays where it is and
        // keeps its velocity, and a non-finite force is no force.
        let placed = finite_pose(&t);
        let (moving, pushed) = (
            v.is_none_or(|v| finite_velocity(&v)),
            f.is_none_or(|f| finite_force(&f)),
        );
        if !(placed && moving && pushed) {
            if !sim.bodies.contains_key(&e) {
                continue;
            }
            if !sim.takes(e, "Transform", placed) {
                // What its `Transform` holds is not where it is: the write back puts it right.
                sim.bodies.get_mut(&e).unwrap().written = None;
                sim.write_next.push(e);
            }
            if !sim.takes(e, "Velocity", moving) {
                v = None;
            }
            if !sim.takes(e, "ExternalForce", pushed) {
                f = Some(ExternalForce::default());
            }
        }
        let Some(entry) = sim.bodies.get(&e) else {
            continue;
        };
        let (rid, handle, kind) = (entry.region, entry.handle, entry.kind);
        // A kinematic body moved by its `Transform` is never written back, so until gameplay
        // moves it there is nothing to compare with: take its pose as gameplay's.
        let teleported = placed
            && match entry.written {
                Some(w) => w != (t.translation, t.rotation),
                None => kind == BodyKind::Kinematic,
            };
        let new_velocity = v.filter(|v| entry.written_velocity.is_none_or(|w| w != *v));
        let new_force = f
            .map(|f| (f.force, f.torque, f.at))
            .filter(|f| *f != entry.external);
        // (Its parent's pose may be the non-finite one.)
        let pose = teleported
            .then(|| world_pose(&view, e).unwrap_or(t))
            .filter(|pose| sim.takes(e, "Transform", finite_pose(pose)));
        if let Some(pose) = pose {
            let entry = &sim.bodies[&e];
            let by_velocity = match new_velocity {
                Some(v) => v.linear != Vec3::ZERO || v.angular != Vec3::ZERO,
                None => entry.kinematic_by_velocity,
            };
            let region = sim.region_mut(rid);
            let p = Pose::from_parts(region.local(pose.translation), pose.rotation);
            // A kinematic body driven by its `Transform` moves there over the step, carrying
            // what it touches; one driven by `Velocity` jumps there and goes on from it.
            let glide = kind == BodyKind::Kinematic && !by_velocity;
            let mut back_on = false;
            if let Some(rb) = region.world.bodies.get_mut(handle) {
                if !glide {
                    rb.set_position(p, true);
                }
                // Switched off for going non-finite ([`report_quarantine`]) and now put
                // somewhere by its owner: it simulates again from there, and its joints are
                // made again once their other ends are back too.
                if !rb.is_enabled() {
                    rb.set_enabled(true);
                    back_on = true;
                }
            }
            if back_on {
                sim.switched_off.remove(&e);
                sim.off_marks.push((e, false));
            }
            let entry = sim.bodies.get_mut(&e).unwrap();
            entry.written = Some((t.translation, t.rotation));
            entry.kinematic_goal = glide.then_some(p);
        }
        if let Some(v) = new_velocity {
            let entry = sim.bodies.get_mut(&e).unwrap();
            entry.written_velocity = Some(v);
            if kind == BodyKind::Kinematic {
                entry.kinematic_by_velocity = v.linear != Vec3::ZERO || v.angular != Vec3::ZERO;
            } else if let Some(rb) = sim.region_mut(rid).world.bodies.get_mut(handle) {
                rb.set_linvel(v.linear, true);
                rb.set_angvel(v.angular, true);
            }
        }
        if let Some(force) = new_force {
            let entry = sim.bodies.get_mut(&e).unwrap();
            entry.external = force;
            entry.forces_set = true;
            sim.forced.insert(e);
            if let Some(rb) = sim.region_mut(rid).world.bodies.get_mut(handle) {
                rb.wake_up(true);
            }
        }
    }
    {
        let time = &env.time;
        for entry in sim.bodies.values_mut() {
            entry.time_factor = 1.0;
            entry.fine = None;
        }
        for (e, f) in changes.fine.iter() {
            if let Some(entry) = sim.bodies.get_mut(&e) {
                entry.fine = Some(f.substep_secs.max(1e-4));
            }
        }
        for (e, l) in changes.time_scaled.iter() {
            if let Some(entry) = sim.bodies.get_mut(&e)
                && dt > 0.0
            {
                entry.time_factor = (time.delta_for(Some(l)) / dt).clamp(0.0, 20.0);
            }
        }
    }
    // Impulses and blasts.
    {
        let impulses: Vec<ApplyImpulse> = impulses.read().copied().collect();
        let blasts: Vec<WorldImpulse> = blasts.read().copied().collect();
        for i in impulses {
            apply_impulse(&mut sim, &i);
        }
        if settings.blast_response {
            for b in blasts {
                apply_blast(&mut sim, &b, settings.blast_scale);
            }
        }
    }
    drop((_part, _piece));
    let _part = tracing::info_span!("sync water and holds").entered();
    let piece = crate::report::Piece::start("sync: water");
    sim.water_clock += 1;
    if sim.water_clock >= WATER_LOOK_EVERY {
        sim.water_clock = 0;
        if settings.buoyancy
            && let Some(w) = water.as_ref()
        {
            wake_for_water(&mut sim, w);
        }
    }

    drop(piece);
    let piece = crate::report::Piece::start("sync: holds: ungrounded");
    crate::grounding::hold_ungrounded(&mut sim, &foci);
    drop(piece);
    let _piece = crate::report::Piece::start("sync: holds: resting");
    if !sim.resting.is_empty()
        || !sim.ungrounded.is_empty()
        || !sim.held_for_shapes.is_empty()
        || !sim.weightless.is_empty()
    {
        hold_resting(&mut sim);
    }
    drop((_part, _piece));
    drop(sync);
    drop(sim);
    if crate::report::wanted() {
        crate::report::part_ms("sync", started.elapsed().as_secs_f64() * 1000.0);
    }
    *carry = StepCarry {
        started: Some(started),
        work_ms: started.elapsed().as_secs_f64() * 1000.0,
        settings,
        gravity,
        foci,
        water,
        dt,
        inserts,
        substeps: 0,
        report: false,
        deferred: false,
    };
}

/// The physics step, second part (`FixedUpdate`, `SimSet::Physics`, after [`physics_sync`]):
/// region upkeep and Rapier. It touches only the simulation, so it is a plain system and
/// `SimSet::DuringPhysics` runs beside it (nothing there may query physics: the simulation
/// is locked for writing throughout). Regions step side by side on their own pool
/// ([`region_pool`]).
pub(crate) fn physics_simulate(
    shared: Res<SharedSimulation>,
    fixed: Res<FixedTime>,
    mut carry: ResMut<StepCarry>,
    #[cfg(test)] probe: Option<Res<tests::Beside>>,
) {
    #[cfg(test)]
    if let Some(p) = probe {
        p.meet(&p.simulating, &p.during);
    }
    if carry.started.is_none() {
        return;
    }
    // Overlapping the frame: the frame's last step is kicked after the frame's own work
    // ([`kick_step`]) and finished at the start of the next frame ([`finish_step`]). One
    // with another step after it in this frame runs here, so that step's gameplay sees it.
    // "Last" includes the step the frame's step budget ends on, so a frame cut short by the
    // budget still overlaps its final step.
    let last = fixed.is_last_step();
    // A step quicker than handing it to a thread and joining it runs here: at the arena
    // (VM) Rapier's part took 0.04 ms and `First` waited 2.6 ms a frame for its thread.
    if carry.settings.overlap_frame
        && last
        && shared.0.read().last_simulate_ms >= carry.settings.overlap_min_ms as f64
    {
        carry.deferred = true;
        return;
    }
    let lock = tracing::info_span!("simulation lock").entered();
    let sim = shared.0.write();
    drop(lock);
    simulate(sim, &mut carry);
}

/// `ENGINE_PHYSICS_OVERLAP=0` or `1` overrides [`PhysicsSettings::overlap_frame`], to compare
/// the two in one build.
fn overlap_override() -> Option<bool> {
    static OVERRIDE: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    *OVERRIDE.get_or_init(
        || match std::env::var("ENGINE_PHYSICS_OVERLAP").as_deref() {
            Ok("1" | "true" | "on") => Some(true),
            Ok("0" | "false" | "off") => Some(false),
            _ => None,
        },
    )
}

/// Rapier's step running beside the frame (`PhysicsSettings::overlap_frame`): kicked by
/// [`kick_step`], finished by [`finish_step`].
#[derive(Resource, Default)]
pub(crate) struct InFlight(Option<std::sync::Mutex<StepResult>>);

/// Where a step beside the frame hands its carry back (or its panic).
type StepResult = std::sync::mpsc::Receiver<std::thread::Result<StepCarry>>;

type StepJob = Box<dyn FnOnce() + Send>;

/// The one long-lived thread the steps beside the frame run on. A thread started for each
/// step (as until 17 Nov 2026) cost a thread start a step, and with the profiler on each left
/// its span tables behind in the profiler's per-thread lists, which grew by a hundred a second.
fn step_thread() -> Option<&'static std::sync::mpsc::Sender<StepJob>> {
    static TX: std::sync::OnceLock<Option<std::sync::mpsc::Sender<StepJob>>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<StepJob>();
        std::thread::Builder::new()
            .name("physics step".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job();
                }
            })
            .map_err(|e| tracing::warn!("physics: no thread for the steps beside the frame: {e}"))
            .ok()
            .map(|_| tx)
    })
    .as_ref()
}

/// `Extract`, first: with the frame's own work done (gameplay, cameras, transforms, debug
/// drawing, every query that `Update` and `PostUpdate` make), start the step that
/// [`physics_simulate`] left on its own thread, so it runs beside `Extract`, `Render` and
/// `Last` (as PhysX's `simulate` returns at once and `fetchResults` collects the step, and as
/// Chaos steps on its physics thread). It holds the simulation for writing: a query made
/// meanwhile waits for it (`wait for physics step` in a trace).
pub(crate) fn kick_step(
    shared: Res<SharedSimulation>,
    mut carry: ResMut<StepCarry>,
    mut flight: ResMut<InFlight>,
) {
    if !carry.deferred || flight.0.is_some() {
        return;
    }
    let shared = shared.0.clone();
    let mut taken = std::mem::take(&mut *carry);
    let (done, result) = std::sync::mpsc::sync_channel(1);
    let job: StepJob = Box::new(move || {
        let stepped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let _span = tracing::info_span!("physics step beside the frame").entered();
            simulate(shared.write(), &mut taken);
            taken.deferred = false;
            taken
        }));
        let _ = done.send(stepped);
    });
    match step_thread() {
        Some(tx) if tx.send(job).is_ok() => flight.0 = Some(std::sync::Mutex::new(result)),
        // (No thread to be had: the carry went with the job, so the bodies hold still for
        // this step.)
        _ => tracing::warn!("physics: no thread for the step beside the frame"),
    }
}

/// Whether [`finish_step`] has a step to finish.
pub(crate) fn step_pending(carry: Res<StepCarry>, flight: Res<InFlight>) -> bool {
    carry.deferred || flight.0.is_some()
}

/// Joins the step beside the frame, or steps one synced but never kicked, into `carry`:
/// `None` when there was neither, else how long the join waited (ms, when there was one).
fn complete(
    shared: &SharedSimulation,
    carry: &mut StepCarry,
    flight: &mut InFlight,
) -> Option<Option<f64>> {
    if let Some(h) = flight.0.take() {
        let waited = Instant::now();
        let joined = {
            let _span = tracing::info_span!("wait for physics step").entered();
            h.into_inner().unwrap_or_else(|p| p.into_inner()).recv()
        };
        match joined {
            Ok(Ok(c)) => *carry = c,
            Ok(Err(panic)) => std::panic::resume_unwind(panic),
            Err(_) => panic!("physics: the step thread went away mid-step"),
        }
        Some(Some(waited.elapsed().as_secs_f64() * 1000.0))
    } else if carry.deferred {
        simulate(shared.0.write(), carry);
        carry.deferred = false;
        Some(None)
    } else {
        None
    }
}

/// For [`physics_sync`]: a step [`complete`]d there is stepped but never written back on its
/// own; its new bodies go with the next step's.
fn finish_unwritten(
    shared: &SharedSimulation,
    carry: &mut StepCarry,
    flight: &mut InFlight,
) -> Vec<Entity> {
    complete(shared, carry, flight);
    if carry.started.is_none() {
        return Vec::new();
    }
    std::mem::take(carry).inserts
}

/// `First` (after time and messages, queued when [`step_pending`]): wait for the step beside
/// the frame, or step one that was synced but never kicked, and write it back. The first frame
/// after a step then draws it, and the fixed step's gameplay sees it as it would have inside
/// the step.
pub(crate) fn finish_step(world: &mut World) {
    let shared = world.resource::<SharedSimulation>().clone();
    let mut flight = std::mem::take(&mut *world.resource_mut::<InFlight>());
    let mut carry = std::mem::take(&mut *world.resource_mut::<StepCarry>());
    let done = complete(&shared, &mut carry, &mut flight);
    *world.resource_mut::<StepCarry>() = carry;
    let Some(waited) = done else {
        return;
    };
    if let Some(wait_ms) = waited
        && let Some(mut d) = world.get_resource_mut::<Diagnostics>()
    {
        d.set("physics.wait_ms", wait_ms);
    }
    if !world.contains_resource::<WriteBackState>() {
        let state = WriteBackState(SystemState::new(world));
        world.insert_resource(state);
    }
    world.resource_scope(|world, mut state: Mut<WriteBackState>| {
        // (Its resources are the step's own: always there once the plugin is in.)
        if let Ok(mut p) = state.0.get_mut(world) {
            write_back(&mut p);
        }
        state.0.apply(world);
    });
}

/// Rapier's part of the step, under the simulation's lock: region upkeep, the substeps,
/// characters and bounds. Inline in [`physics_simulate`], or on [`kick_step`]'s thread while
/// the frame draws.
fn simulate(mut sim: parking_lot::RwLockWriteGuard<'_, Simulation>, carry: &mut StepCarry) {
    let simulating = Instant::now();
    let (settings, gravity, foci, dt) = (
        carry.settings.clone(),
        carry.gravity.clone(),
        carry.foci.clone(),
        carry.dt,
    );
    // (The water is a handle on shared samples: cheap to take.)
    let water = carry.water.take();
    // ---------------------------------------------------------------- regions
    let upkeep = tracing::info_span!("region upkeep").entered();
    let mark = Instant::now();
    // Only awake bodies move (sleeping ones are held still).
    let max_step = sim
        .live_regions()
        .flat_map(|(_, r)| {
            let w = &r.world;
            w.islands
                .active_bodies()
                .filter_map(|h| w.bodies.get(h))
                .map(|b| b.linvel().length())
        })
        .fold(0.0f32, f32::max) as f64
        * dt as f64;
    let piece = crate::report::Piece::start("upkeep: regions");
    sim.maintain_regions(&foci, max_step, dt as f64);
    drop(piece);

    // ---------------------------------------------------------------- step
    let substeps = if dt > 0.0 {
        ((dt / settings.max_substep_secs.max(1e-4)).ceil() as u32)
            .clamp(1, settings.max_substeps.max(1))
    } else {
        0
    };
    let sub_dt = if substeps > 0 {
        dt / substeps as f32
    } else {
        0.0
    };
    if sub_dt > 0.0 {
        sim.last_sub_dt = sub_dt;
    }
    let region_ids: Vec<RegionId> = sim.live_regions().map(|(id, _)| id).collect();
    drop(upkeep);
    let upkept = mark.elapsed();
    let report = crate::report::wanted();
    let planning = tracing::info_span!("region plans").entered();
    // The kinematic and time-scaled bodies, and those gliding to a goal, by region, in one
    // walk of the books (walking them once per region was most of the plans' 0.1-0.2 ms a
    // step: ~3,000 bodies, ~10 regions; by region index, as hashing each body's region cost
    // as much again, round 15).
    let n_regions = sim.regions.len();
    let mut special_in: Vec<Vec<Entity>> = vec![Vec::new(); n_regions];
    let mut goals_in: Vec<Vec<Entity>> = vec![Vec::new(); n_regions];
    for (e, b) in &sim.bodies {
        let i = b.region as usize;
        if i >= n_regions {
            continue;
        }
        if b.kind == BodyKind::Kinematic || (b.time_factor - 1.0).abs() > 1e-3 {
            special_in[i].push(*e);
        }
        if b.kinematic_goal.is_some() {
            goals_in[i].push(*e);
        }
    }
    let busy = busy_regions(&sim, &goals_in);
    // Regions step side by side (Jolt and PhysX solve islands as parallel jobs; regions are
    // islands that share nothing): each substep's own work runs as one job per region on the
    // region pool, between passes that touch the shared books (forces, kinematics, contact
    // events, joints) one region at a time. A region's substeps run in order as before, so it
    // steps exactly as it would alone.
    let mut cones_in = crate::cones::cones_by_region(&sim);
    let mut plans: Vec<Plan> = Vec::new();
    for rid in region_ids.iter().copied() {
        let region_started = Instant::now();
        let (frozen, movers) = {
            let r = sim.region(rid);
            (
                r.frozen || r.tier >= crate::lod::REST || (!busy.contains(&rid) && idle(r)),
                r.movers,
            )
        };
        // Far regions step coarser, or sit a frame out (`crate::lod`).
        let plan = if frozen || movers == 0 || substeps == 0 {
            None
        } else {
            let r = sim.region_mut(rid);
            let plan = r.plan(dt, &settings);
            if plan.is_none() {
                continue;
            }
            plan
        };
        let Some((substeps, sub_dt)) = plan else {
            place_kinematics(
                &mut sim,
                rid,
                goals_in.get(rid as usize).map_or(&[], |v| v.as_slice()),
            );
            let r = sim.regions[rid as usize].as_mut().expect("live region");
            if r.needs_refresh {
                let _refresh = tracing::info_span!("refresh resting region").entered();
                // Only the query tree learns of the changes now (rays and overlaps see the new
                // colliders, and skip removed ones); Rapier takes them in at the region's next
                // real step, as it does any change made between steps. What doesn't step
                // needs no contacts: a zero-length step here walked all of a resting yard's
                // 40,000 pairs for one fresh collider, 9-19 ms four times a second.
                // (A body woken here, one just made or moved in, joins Rapier's active set only
                // in a step; the tiers look past that set in a region at rest, `update_tiers`.
                // A zero-length step here brought such bodies in: it walked every pair, 2-57 ms
                // a time, round 4 on the VM.)
                let t0 = Instant::now();
                let (fresh, stale) = (r.fresh.len(), r.stale_all);
                let added = r.fresh.clone();
                if r.stale_all || !r.fresh.is_empty() {
                    r.refresh_queries();
                }
                let t1 = Instant::now();
                if stale {
                    r.update_bounds();
                } else {
                    r.extend_bounds(&added);
                }
                // (Its bounds are up to date with them already.)
                let _ = r.changes_since_step();
                r.needs_refresh = false;
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                if ms > 2.0 && report {
                    engine_core::log::info!(
                        "physics regions: refreshing resting region {rid} ({} bodies, {} \
                         colliders, {fresh} fresh, stale {stale}) took {ms:.1} ms, bounds \
                         {:.1}",
                        r.world.bodies.len(),
                        r.world.colliders.len(),
                        t1.elapsed().as_secs_f64() * 1000.0
                    );
                }
            }
            continue;
        };
        let g = gravity.at(sim.region(rid).anchor);
        sim.region_mut(rid).world.gravity = g;
        refresh_contact_hooks(&mut sim.region_mut(rid).world);
        if sim.characters.values().any(|c| c.region == rid) {
            let r = sim.region_mut(rid);
            if r.stale_all || !r.fresh.is_empty() {
                r.refresh_queries();
            }
            character::find_platforms(&mut sim, rid, &gravity);
        }
        // The kinematic and time-scaled bodies here, found once for all substeps.
        let special: Vec<Entity> = special_in
            .get_mut(rid as usize)
            .map(std::mem::take)
            .unwrap_or_default();
        plans.push(Plan {
            rid,
            substeps,
            sub_dt,
            scaled: time_scaled(&sim, rid, &special),
            decks: decks(&sim, rid, &special),
            cones: cones_in.remove(&rid).unwrap_or_default(),
            special,
            ms: region_started.elapsed().as_secs_f64() * 1000.0,
        });
    }
    drop(planning);
    let planned = mark.elapsed();
    let rounds = plans.iter().map(|p| p.substeps).max().unwrap_or(0);
    // The water stands still through the step: its answers serve every substep (and, far
    // from the foci, a few steps).
    if sim.water_cache.asked() > 0 && crate::report::wanted() {
        crate::report::count("water samples a step, not", sim.water_cache.asked());
    }
    sim.water_cache.next_step();
    // The bodies with forces of their own, by region, once a step: `forced` holds those of
    // every region (1,500 at the plaza, the proving ground's bodies moved to a dormant
    // region), and walking it in every region's every substep was about 0.15 ms each.
    // (By region index: hashing each body's region was a tenth of an idle scene's step.)
    let mut forced_in: Vec<Vec<Entity>> = vec![Vec::new(); sim.regions.len()];
    {
        let Simulation { forced, bodies, .. } = &mut *sim;
        forced.retain(|e| {
            let Some(entry) = bodies.get(e) else {
                return false;
            };
            if let Some(list) = forced_in.get_mut(entry.region as usize) {
                list.push(*e);
            }
            true
        });
    }
    let min_speed = settings.contact_events.then_some(settings.impact_min_speed);
    // The substeps run on one of physics's own threads ([`region_pool`]), not the schedule's
    // thread this system runs on: there a region's Rapier step can't run in place (its pool
    // would be a thread of its own, [`lane`]), and handing every region's every substep over
    // and back cost more than the steps (VM loops, round 17: Rapier's part of the substeps
    // 0.5-1.6 ms a step against 0.2-1.8 ms of Rapier's own work, nearly all of it handed
    // over). One hand-over a step instead, and the regions' substeps then run in place there:
    // their own time fell 0.4 ms a step on the VM loops, the hand-over took 0.15-0.25 ms of it
    // back there (a 4-core machine where every core is busy; PHYSICS_REPORT times it).
    let mut run_rounds = |sim: &mut Simulation| {
        for sub in 0..rounds {
            let here: Vec<usize> = (0..plans.len())
                .filter(|&i| plans[i].substeps > sub)
                .collect();
            // Forces and kinematics, region by region (they read and write the body books).
            let mut marks = Vec::with_capacity(here.len());
            for &i in &here {
                let p = &plans[i];
                let ours = tracing::info_span!("substep upkeep").entered();
                let t0 = Instant::now();
                // Every substep: water pressure follows the pose (forces held over several
                // substeps lag behind it and pump energy into a floating body's rocking).
                prepare_forces(
                    sim,
                    p.rid,
                    &gravity,
                    water.as_ref(),
                    settings.buoyancy,
                    &foci,
                    forced_in.get(p.rid as usize).map_or(&[], |v| v.as_slice()),
                    p.sub_dt,
                );
                let t0b = Instant::now();
                drive_kinematics(sim, p.rid, &p.special, p.sub_dt, p.substeps - sub);
                drop(ours);
                marks.push((t0b - t0, t0b.elapsed()));
            }
            // Each region's substep on its own: cones, Rapier, rolling, the pairs to look at.
            let pending: Vec<HashSet<(ColliderHandle, ColliderHandle)>> = here
                .iter()
                .map(|&i| {
                    if !settings.contact_events {
                        return HashSet::new();
                    }
                    // (The pending pairs' contacts are read with all the others.)
                    sim.contacts
                        .pending
                        .values()
                        .filter(|v| v.0 == plans[i].rid)
                        .map(|v| crate::sim::ordered(v.1, v.2))
                        .collect()
                })
                .collect();
            let outs: Vec<SubstepOut> = {
                let s = &mut *sim;
                let shared = SubstepShared {
                    no_contact: &s.no_contact,
                    materials: &s.materials,
                    rolling: s.settings.rolling_resistance.max(0.0),
                    settings: &settings,
                    min_speed,
                };
                let mut jobs: Vec<Job> = Vec::new();
                let mut wanted: Vec<(RegionId, usize)> = here
                    .iter()
                    .enumerate()
                    .map(|(k, &i)| (plans[i].rid, k))
                    .collect();
                wanted.sort_unstable();
                let mut want = wanted.iter().peekable();
                for (id, r) in s.regions.iter_mut().enumerate() {
                    let Some(&&(rid, k)) = want.peek() else {
                        break;
                    };
                    if id as RegionId != rid {
                        continue;
                    }
                    want.next();
                    let i = here[k];
                    jobs.push((r.as_mut().expect("live region"), &plans[i], &pending[k]));
                }
                // Back in the order of `here`.
                let mut order: Vec<usize> = wanted.iter().map(|w| w.1).collect();
                let mut outs = run_substeps(jobs, &shared);
                let mut sorted: Vec<Option<SubstepOut>> = (0..outs.len()).map(|_| None).collect();
                for (out, k) in outs.drain(..).zip(order.drain(..)) {
                    sorted[k] = Some(out);
                }
                sorted
                    .into_iter()
                    .map(|o| o.expect("every job ran"))
                    .collect()
            };
            // Contact events and joints, region by region (the shared books again).
            let _events = tracing::info_span!("contacts and joints").entered();
            for ((&i, out), (forces, kinematics)) in here.iter().zip(outs).zip(marks) {
                let p = &mut plans[i];
                let t4 = Instant::now();
                if settings.contact_events {
                    sim.process_contacts(p.rid, &out.hits, &out.touched);
                } else {
                    sim.region(p.rid).collector.0.lock().clear();
                }
                let t5 = Instant::now();
                break_joints(sim, p.rid, p.sub_dt);
                let (events, joints) = (t5 - t4, t5.elapsed());
                let [cones, rapier, touches, rolling] = out.parts;
                let parts = [
                    forces,
                    kinematics + cones,
                    rapier,
                    touches,
                    rolling,
                    events,
                    joints,
                ];
                p.ms += parts.iter().map(|d| d.as_secs_f64()).sum::<f64>() * 1000.0;
                if report {
                    crate::report::substep_parts(parts);
                    crate::report::count("spin pairs", out.spins);
                    crate::report::count("hits", out.hits.len());
                }
            }
        }
    };
    match region_pool() {
        Some(pool) if rounds > 0 => {
            let sim: &mut Simulation = &mut sim;
            let span = tracing::Span::current();
            let handed = Instant::now();
            let times = pool.scope_with_executor(false, None, |scope| {
                scope.spawn(async move {
                    let started = Instant::now();
                    span.in_scope(|| run_rounds(sim));
                    (started, Instant::now())
                });
            });
            if report && let Some(&(started, ended)) = times.first() {
                // (How long a region thread took to pick the rounds up, and the schedule's
                // thread to come back after: the hand-over's cost.)
                let ms = |d: Duration| d.as_secs_f64() * 1000.0;
                crate::report::piece_ms("substeps: handing over", ms(started - handed), None);
                crate::report::piece_ms("substeps: handing back", ms(ended.elapsed()), None);
            }
        }
        _ => run_rounds(&mut sim),
    }
    let stepped = mark.elapsed();
    let finish = tracing::info_span!("characters and bounds").entered();
    for p in &plans {
        let t = Instant::now();
        let off = std::mem::take(&mut sim.region_mut(p.rid).quarantined);
        if !off.is_empty() {
            sim.after_quarantine(&off);
        }
        let (stale, fresh) = sim.region_mut(p.rid).changes_since_step();
        let changed = stale || !fresh.is_empty();
        sim.region_mut(p.rid).queries_refreshed();
        let piece = crate::report::Piece::start("characters: move");
        let resting = character::move_characters(&mut sim, p.rid, &gravity, changed);
        drop(piece);
        if report && resting > 0 {
            crate::report::count("characters resting", resting);
        }
        let piece = crate::report::Piece::start("characters: bounds");
        sim.region_mut(p.rid).follow_bounds(stale, &fresh);
        drop(piece);
        if report {
            let ms = p.ms + t.elapsed().as_secs_f64() * 1000.0;
            crate::report::region_ms(p.rid, ms);
        }
    }
    drop(finish);
    sim.recheck_contacts();
    sim.last_simulate_ms = simulating.elapsed().as_secs_f64() * 1000.0;
    drop(sim);
    if report {
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
        crate::report::part_ms("region upkeep", ms(upkept));
        crate::report::part_ms("plans", ms(planned - upkept));
        crate::report::part_ms("substeps", ms(stepped - planned));
        crate::report::part_ms("characters and bounds", ms(mark.elapsed() - stepped));
    }
    carry.substeps = substeps;
    carry.report = report;
    carry.work_ms += simulating.elapsed().as_secs_f64() * 1000.0;
}

/// What [`physics_write_back`] writes: poses, velocities and character states in place;
/// components added or taken off (interpolation, masses, companions of new bodies, broken
/// joints) as commands, applied at the fixed step's next sync point.
#[derive(SystemParam)]
pub(crate) struct WriteBack<'w, 's> {
    shared: Res<'w, SharedSimulation>,
    /// (Taken for writing so that nothing querying physics waits beside it on the lock.)
    _readers: ResMut<'w, PhysicsQueries>,
    carry: ResMut<'w, StepCarry>,
    transforms: Query<'w, 's, &'static mut Transform>,
    parents: Query<'w, 's, &'static ChildOf>,
    velocities: Query<'w, 's, &'static mut Velocity>,
    states: Query<'w, 's, &'static mut CharacterState>,
    masses: Query<'w, 's, &'static mut MassProperties>,
    kinds: Query<
        'w,
        's,
        (
            Has<RigidBody>,
            Has<TransformInterpolation>,
            Has<CharacterController>,
        ),
    >,
    contacts: MessageWriter<'w, ContactEvent>,
    noises: MessageWriter<'w, NoiseEvent>,
    grounds: MessageWriter<'w, GroundContact>,
    diagnostics: Option<ResMut<'w, Diagnostics>>,
    stats: ResMut<'w, PhysicsStats>,
    commands: Commands<'w, 's>,
}

impl Poses for WriteBack<'_, '_> {
    fn transform(&self, e: Entity) -> Option<Transform> {
        self.transforms.get(e).ok().copied()
    }
    fn parent(&self, e: Entity) -> Option<Entity> {
        self.parents.get(e).ok().map(|p| p.parent())
    }
}

/// Gameplay has moved an entity since the simulation last wrote it (`written`): a step whose
/// inputs were taken before that move (Rapier's part ran beside the frame, [`kick_step`])
/// must not write over it. The next step's sync takes the move as a teleport.
fn moved_since<T: PartialEq>(written: Option<T>, now: Option<T>) -> bool {
    matches!((written, now), (Some(w), Some(n)) if w != n)
}

/// No NaN and no infinity in a pose gameplay set ([`Simulation::takes`]).
fn finite_pose(t: &Transform) -> bool {
    t.translation.is_finite() && t.rotation.is_finite()
}

fn finite_velocity(v: &Velocity) -> bool {
    v.linear.is_finite() && v.angular.is_finite()
}

fn finite_force(f: &ExternalForce) -> bool {
    f.force.is_finite() && f.torque.is_finite() && f.at.is_none_or(|p| p.is_finite())
}

/// The physics step, last part (`FixedUpdate`, `SimSet::Physics`, after
/// [`physics_simulate`]): write poses, velocities, masses and character states back, send
/// contact messages and stats. A plain system (it was exclusive: every step waited for an
/// idle pool, even the steps whose write back waits for the next frame, `overlap_frame`).
pub(crate) fn physics_write_back(mut p: WriteBack) {
    write_back(&mut p);
}

/// [`WriteBack`] for [`finish_step`], which has the world: made once.
#[derive(Resource)]
pub(crate) struct WriteBackState(SystemState<WriteBack<'static, 'static>>);

fn write_back(p: &mut WriteBack) {
    // Rapier's part is still to run, beside the frame ([`kick_step`]).
    if p.carry.deferred {
        return;
    }
    let write_back = tracing::info_span!("write back").entered();
    let writing = Instant::now();
    let carry = std::mem::take(&mut *p.carry);
    let Some(started) = carry.started else {
        return;
    };
    let StepCarry {
        settings,
        gravity,
        foci,
        inserts,
        substeps,
        report,
        work_ms,
        ..
    } = carry;
    let shared = p.shared.0.clone();
    let mut sim = shared.write();

    // ---------------------------------------------------------------- write back
    collect_writes(&mut sim);
    let writes = std::mem::take(&mut sim.writes);
    // Bodies whose drawing the step smooths, and whether they fell asleep.
    let mut smoothed: Vec<(Entity, bool)> = Vec::new();
    for w in &writes {
        let parent = sim.bodies.get(&w.entity).and_then(|b| b.parent);
        let local = match parent.and_then(|pa| world_pose(p, pa)) {
            Some(pp) => {
                let inv = pp.rotation.inverse();
                (
                    (inv * (w.translation - pp.translation).as_vec3() / pp.scale).as_dvec3()
                        + DVec3::ZERO,
                    inv * w.rotation,
                )
            }
            None => (w.translation, w.rotation),
        };
        // Gameplay moved it since the step's inputs were taken (a teleport while the step ran
        // beside the frame): its move wins, and the next step starts from it.
        if moved_since(
            sim.bodies.get(&w.entity).and_then(|b| b.written),
            p.transforms
                .get(w.entity)
                .ok()
                // (A non-finite one is no move: the sync refused it.)
                .filter(|t| finite_pose(t))
                .map(|t| (t.translation, t.rotation)),
        ) {
            continue;
        }
        if let Ok(mut t) = p.transforms.get_mut(w.entity) {
            t.translation = local.0;
            t.rotation = local.1;
        }
        if let Ok(mut v) = p.velocities.get_mut(w.entity) {
            *v = w.velocity;
        }
        if let Some(entry) = sim.bodies.get_mut(&w.entity) {
            entry.written = Some(local);
            entry.written_velocity = Some(w.velocity);
            if entry.interpolated {
                smoothed.push((w.entity, w.asleep));
            }
        }
    }
    // Drawn between steps only while awake: an interpolated transform is recomputed every
    // frame (`propagate_transforms_system`), a still one only when it is written. Asleep, a
    // body is drawn where it was last written, as it would be anyway.
    for (e, asleep) in smoothed {
        let Ok((_, has, _)) = p.kinds.get(e) else {
            continue;
        };
        if asleep && has {
            p.commands.entity(e).try_remove::<TransformInterpolation>();
        } else if !asleep && !has {
            p.commands
                .entity(e)
                .try_insert(TransformInterpolation::default());
        }
    }
    // Mass properties.
    // (Those marked since the last write back, not a walk of every body.)
    let marked = std::mem::take(&mut sim.mass_changed);
    let masses: Vec<(Entity, MassProperties)> = marked
        .into_iter()
        .filter_map(|e| {
            let b = sim.bodies.get_mut(&e).filter(|b| b.mass_dirty)?;
            b.mass_dirty = false;
            Some((e, (b.region, b.handle)))
        })
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|(e, (rid, h))| {
            let rb = sim.region(rid).world.bodies.get(h)?;
            let m = &rb.mass_properties().local_mprops;
            Some((
                e,
                MassProperties {
                    mass_kg: m.mass(),
                    center_of_mass: m.local_com,
                    inertia: body_axis_inertia(m),
                },
            ))
        })
        .collect();
    for (e, m) in masses {
        if let Ok(mut had) = p.masses.get_mut(e) {
            *had = m;
        } else if p.kinds.contains(e) {
            p.commands.entity(e).try_insert(m);
        }
    }
    // Missing companion components on new bodies.
    // (Before the characters' states: commands apply in order, and a new character's first
    // state is the one written below.)
    for e in inserts {
        let Ok((body, interpolated, character)) = p.kinds.get(e) else {
            continue;
        };
        if body {
            if !p.velocities.contains(e) {
                p.commands.entity(e).try_insert(Velocity::default());
            }
            if !interpolated && !p.parents.contains(e) {
                p.commands
                    .entity(e)
                    .try_insert(TransformInterpolation::default());
                if let Some(b) = sim.bodies.get_mut(&e) {
                    b.interpolated = true;
                }
            }
        }
        if character && !p.states.contains(e) {
            p.commands.entity(e).try_insert(CharacterState::default());
        }
    }
    // Bodies Rapier switched off for going non-finite, and those their owners placed again.
    for (e, off) in std::mem::take(&mut sim.off_marks) {
        if off {
            p.commands.entity(e).try_insert(SwitchedOff);
        } else {
            p.commands.entity(e).try_remove::<SwitchedOff>();
        }
    }
    // Characters.
    let char_writes: Vec<(Entity, DVec3, CharacterState)> = sim
        .characters
        .iter()
        // Put somewhere by gameplay since the step's inputs were taken: as for bodies above.
        .filter(|(e, c)| {
            let now = p.transforms.get(**e).ok().map(|t| t.translation);
            // (A non-finite one is no move: the sync refused it.)
            !moved_since(c.written, now.filter(|at| at.is_finite()))
        })
        .filter_map(|(e, c)| {
            let region = sim.region(c.region);
            let rb = region.world.bodies.get(c.body)?;
            let p = rb.next_position().translation;
            Some((*e, region.global(p), c.state))
        })
        .collect();
    for (e, at, state) in char_writes {
        if let Ok(mut t) = p.transforms.get_mut(e) {
            t.translation = at;
        }
        if let Ok(mut had) = p.states.get_mut(e) {
            *had = state;
        } else if p.kinds.contains(e) {
            p.commands.entity(e).try_insert(state);
        }
        if let Some(c) = sim.characters.get_mut(&e) {
            c.written = Some(at);
        }
    }
    // Broken joints.
    for e in std::mem::take(&mut sim.broken_joints) {
        sim.joints.remove(&e);
        let Ok((is_body, ..)) = p.kinds.get(e) else {
            continue;
        };
        if is_body {
            p.commands.entity(e).try_remove::<Joint>();
        } else {
            p.commands.entity(e).try_despawn();
        }
    }

    // ---------------------------------------------------------------- messages
    let contacts: Vec<ContactEvent> = std::mem::take(&mut sim.contacts.out);
    let impacts = std::mem::take(&mut sim.contacts.impacts);
    let g = gravity
        .at(foci.first().copied().unwrap_or_default())
        .length()
        .max(0.1);
    p.contacts.write_batch(contacts);
    if settings.impact_events {
        for i in impacts {
            let dv = i.event.impulse / i.mass.max(1e-3);
            if dv < settings.impact_min_speed {
                continue;
            }
            p.noises.write(NoiseEvent {
                position: i.event.point,
                radius: (dv * 6.0).clamp(4.0, 80.0),
                source: Some(i.body),
            });
            if i.other_static {
                p.grounds.write(GroundContact {
                    position: i.event.point,
                    normal: i.normal,
                    size: i.size,
                    yaw: GroundContact::yaw_of(i.forward),
                    load_kg: i.mass * (1.0 + dv / g),
                    speed: i.tangent_speed,
                    kind: ContactKind::Body,
                    surface: Some(i.other_surface),
                    entity: Some(i.body),
                });
            }
        }
    }

    drop(write_back);
    let _stats = tracing::info_span!("stats").entered();
    if report {
        crate::report::part_ms("write back", writing.elapsed().as_secs_f64() * 1000.0);
        // (The report names entities from the world: at the next sync point.)
        let (shared, foci) = (shared.clone(), foci.clone());
        p.commands.queue(move |world: &mut World| {
            crate::report::step_done(world, &shared.read(), &foci, started);
        });
    }
    // ---------------------------------------------------------------- stats
    // The step's own work, not its span: round 21c on the RTX 5080 PC, the span (with the
    // frame's other systems running beside `physics_simulate`) sent the budget up a level on
    // slow frames, and the levels cost 20-25% of the frame rate in those runs.
    let step_ms = work_ms + writing.elapsed().as_secs_f64() * 1000.0;
    // ---------------------------------------------------------------- budget
    // (`settings` are the step's: degraded already, but with the budget as set.)
    let changed = sim.load.observe(step_ms, settings.step_budget_ms);
    if changed || (sim.load.level > 0 && sim.load.due()) {
        let load = sim.load.clone();
        for r in sim.regions.iter_mut().flatten() {
            crate::budget::apply_sleep(&mut r.world, &load);
        }
    }
    let stats = PhysicsStats::from_sim(&sim, step_ms, substeps);
    drop(sim);
    if let Some(d) = p.diagnostics.as_mut() {
        d.set("physics.bodies", stats.bodies as f64);
        d.set("physics.awake", stats.awake as f64);
        d.set("physics.regions", stats.regions as f64);
        d.set("physics.contacts", stats.touching as f64);
        d.set("physics.step_ms", stats.step_ms);
        d.set("physics.substeps", stats.substeps as f64);
        d.set("physics.articulated", stats.articulated as f64);
        d.set("physics.static_copies", stats.static_copies as f64);
    }
    *p.stats = stats;
}

fn apply_impulse(sim: &mut Simulation, i: &ApplyImpulse) {
    let finite =
        i.impulse.is_finite() && i.angular.is_finite() && i.at.is_none_or(|p| p.is_finite());
    if !sim.takes(i.entity, "ApplyImpulse", finite) {
        return;
    }
    let Some(b) = sim.bodies.get(&i.entity) else {
        return;
    };
    let (rid, h) = (b.region, b.handle);
    let region = sim.region_mut(rid);
    let anchor = region.anchor;
    let Some(rb) = region.world.bodies.get_mut(h) else {
        return;
    };
    if !rb.is_dynamic() {
        return;
    }
    match i.at {
        Some(p) => rb.apply_impulse_at_point(i.impulse, (p - anchor).as_vec3(), true),
        None => rb.apply_impulse(i.impulse, true),
    }
    if i.angular != Vec3::ZERO {
        rb.apply_torque_impulse(i.angular, true);
    }
}

/// Push dynamic bodies away from an explosion: aerodynamic drag of the blast wind
/// (`½·ρ·A·v²` over the blast's duration), so light and broad things fly, heavy ones budge.
fn apply_blast(sim: &mut Simulation, blast: &WorldImpulse, scale: f32) {
    if blast.radius <= 0.0 || blast.strength <= 0.0 {
        return;
    }
    let finite = blast.center.is_finite() && blast.radius.is_finite() && blast.strength.is_finite();
    if !sim.takes(Entity::PLACEHOLDER, "WorldImpulse", finite) {
        return;
    }
    let duration = (blast.radius / blast.strength).clamp(0.02, 0.5);
    let ids: Vec<RegionId> = sim.live_regions().map(|(id, _)| id).collect();
    for rid in ids {
        let region = sim.region_mut(rid);
        if region.anchor.distance(blast.center) > region_reach(region) + blast.radius as f64 {
            continue;
        }
        let center = region.local(blast.center);
        let ball = SharedShape::ball(blast.radius);
        let mut hits: Vec<(rapier3d::prelude::RigidBodyHandle, Vec3, Vec3)> = Vec::new();
        for (_, c) in region.world.intersect_shape(
            Pose::from_translation(center),
            &*ball,
            RFilter::exclude_fixed().exclude_sensors(),
        ) {
            let Some(parent) = c.parent() else {
                continue;
            };
            let aabb = c.compute_aabb();
            let closest = center.clamp(aabb.mins, aabb.maxs);
            let ext = aabb.half_extents() * 2.0;
            let area = (ext.x * ext.y * ext.z).max(1e-6).powf(2.0 / 3.0);
            hits.push((parent, closest, Vec3::splat(area)));
        }
        for (h, point, area) in hits {
            let Some(rb) = region.world.bodies.get_mut(h) else {
                continue;
            };
            if !rb.is_dynamic() {
                continue;
            }
            let com = rb.center_of_mass();
            let to = com - center;
            let d = to.length();
            let falloff = (1.0 - d / blast.radius).clamp(0.0, 1.0);
            let wind = blast.strength * falloff * falloff;
            let dir = to.try_normalize().unwrap_or(Vec3::Y);
            let impulse = 0.5 * 1.2 * area.x * wind * wind * duration * scale;
            rb.apply_impulse_at_point(dir * impulse, point, true);
        }
    }
}

fn region_reach(region: &crate::sim::Region) -> f64 {
    region
        .world_bounds()
        .map(|(lo, hi)| (hi - lo).length() * 0.5 + region.anchor.distance((lo + hi) * 0.5))
        .unwrap_or(0.0)
}

/// Steps between looks at the water under bodies ([`wake_for_water`]).
const WATER_LOOK_EVERY: u32 = 6;
/// A sleeping body wakes when the water at it rose or fell this far (m) since it fell asleep...
const WATER_WAKE_LEVEL: f64 = 0.02;
/// ...or its current changed this much (m/s).
const WATER_WAKE_CURRENT: f32 = 0.1;
/// A body afloat in a current faster than this (m/s) drifts with it and never falls asleep.
const WATER_CARRY: f32 = 0.02;
/// Water this far (m) below a body's bottom still counts as reaching it.
const WATER_REACH: f64 = 0.05;

/// Wake bodies the water moves. Rapier wakes a sleeping body only when another body touches it,
/// and the water is no body, so:
/// - a sleeping body wakes when the water reaching it rises, falls or starts to flow. Each look
///   compares the water with what it was when the body was first seen asleep, so a slow tide
///   adds up. A body the water stays clear of, or stays well over, sleeps on through waves.
/// - a body afloat in a current is carried along and must not fall asleep, though it may drift
///   slower than Rapier's sleep threshold: it is kept awake while it rests on nothing fixed.
fn wake_for_water(sim: &mut Simulation, water: &Water) {
    let Simulation {
        bodies,
        regions,
        resting,
        ..
    } = sim;
    for (e, entry) in bodies.iter_mut() {
        // (Held asleep whatever the water does.)
        if entry.kind != BodyKind::Dynamic || resting.contains(e) {
            continue;
        }
        let Some(region) = regions[entry.region as usize].as_mut() else {
            continue;
        };
        if region.frozen {
            continue;
        }
        let world = &mut region.world;
        // `get`, not `get_mut`: Rapier re-checks every body taken mutably.
        let Some(rb) = world.bodies.get(entry.handle) else {
            continue;
        };
        let sleeping = rb.is_sleeping();
        if !sleeping {
            entry.water_mark = None;
        }
        let anchor = region.anchor;
        let now = water
            .sample(anchor + rb.center_of_mass().as_dvec3())
            .map_or((f64::NEG_INFINITY, Vec3::ZERO), |s| {
                (s.surface_height, s.velocity)
            });
        let flowing = now.1.length() > WATER_CARRY;
        if !sleeping && !flowing {
            continue;
        }
        // No water here, now or when it fell asleep: nothing can reach the body, so its
        // bounds aren't needed (they visit every point of a hull).
        let then = entry.water_mark.map_or(f64::NEG_INFINITY, |m| m.0);
        if now.0 == f64::NEG_INFINITY && then == f64::NEG_INFINITY {
            if sleeping && entry.water_mark.is_none() {
                entry.water_mark = Some(now);
            }
            continue;
        }
        let (mut bottom, mut top) = (f32::INFINITY, f32::NEG_INFINITY);
        for &ch in rb.colliders() {
            if let Some(c) = world.colliders.get(ch)
                && !c.is_sensor()
            {
                let aabb = c.compute_aabb();
                bottom = bottom.min(aabb.mins.y);
                top = top.max(aabb.maxs.y);
            }
        }
        if bottom > top {
            continue;
        }
        let (bottom, top) = (anchor.y + bottom as f64, anchor.y + top as f64);
        let reaches = |level: f64| level > bottom - WATER_REACH;
        let over = |level: f64| level > top + WATER_REACH;
        let changed = sleeping
            && match entry.water_mark {
                None => {
                    entry.water_mark = Some(now);
                    false
                }
                Some(then) => {
                    (reaches(now.0) || reaches(then.0))
                        && (((now.0 - then.0).abs() > WATER_WAKE_LEVEL
                            && !(over(now.0) && over(then.0)))
                            || (now.1 - then.1).length() > WATER_WAKE_CURRENT)
                }
            };
        let carried = flowing && reaches(now.0) && !resting_on_fixed(world, rb);
        if changed || carried {
            entry.water_mark = None;
            if let Some(rb) = world.bodies.get_mut(entry.handle) {
                rb.wake_up(true);
            }
        }
    }
}

/// Does the body touch a fixed body or a static collider (a riverbed, a quay)?
fn resting_on_fixed(world: &PhysicsWorld, rb: &rapier3d::prelude::RigidBody) -> bool {
    rb.colliders().iter().any(|&ch| {
        world.narrow_phase.contact_pairs_with(ch).any(|pair| {
            let other = if pair.collider1 == ch {
                pair.collider2
            } else {
                pair.collider1
            };
            pair.has_any_active_contact()
                && world.colliders.get(other).is_some_and(|c| {
                    c.parent()
                        .and_then(|b| world.bodies.get(b))
                        .is_none_or(|b| !b.is_dynamic())
                })
        })
    })
}

/// Set this step's forces: gameplay `ExternalForce`, the difference between real gravity and
/// the region's gravity (planets), and buoyancy/drag in water.
#[allow(clippy::too_many_arguments)]
fn prepare_forces(
    sim: &mut Simulation,
    rid: RegionId,
    gravity: &Gravity,
    water: Option<&Water>,
    buoyancy: bool,
    foci: &[DVec3],
    forced: &[Entity],
    sub_dt: f32,
) {
    let region_g = sim.region(rid).world.gravity;
    let varying = !gravity.bodies.is_empty();
    let spinning = gravity.frame_spin != Vec3::ZERO;
    // The awake bodies and those with forces set: a sleeping body without forces has nothing
    // to do here, and there may be thousands of them (settled debris).
    let mut entities: Vec<Entity> = {
        let world = &sim.region(rid).world;
        world
            .islands
            .active_bodies()
            .filter_map(|h| world.bodies.get(h))
            .map(|rb| convert::entity_of(rb.user_data))
            .chain(forced.iter().copied())
            .collect()
    };
    entities.sort_unstable();
    entities.dedup();
    // Colliders whose water was looked at (each looks at up to 26 points).
    let mut wetted = 0;
    for e in entities {
        let Some(entry) = sim.bodies.get_mut(&e) else {
            sim.forced.remove(&e);
            continue;
        };
        if entry.region != rid || entry.kind != BodyKind::Dynamic {
            continue;
        }
        let (h, external, gravity_scale, had_forces, k, reach) = (
            entry.handle,
            entry.external,
            entry.desc.gravity_scale,
            entry.forces_set,
            entry.time_factor,
            entry.reach,
        );
        let mut dry = entry.dry;
        let region = sim.regions[rid as usize].as_mut().unwrap();
        let hulls = &mut sim.hulls;
        let wc = &mut sim.water_cache;
        let anchor = region.anchor;
        // Far away the water is looked at on a coarser grid.
        let cells = if region.tier >= 1 {
            crate::buoyancy::FAR_CELLS
        } else {
            crate::buoyancy::MAX_CELLS
        };
        // Read only: Rapier's `get_mut` flags the body as changed, which costs a sleeping one
        // its place in Rapier's bookkeeping every substep.
        let Some(rb) = region.world.bodies.get(h) else {
            continue;
        };
        // A sleeping body moves with no force: one only for gravity's change across the region
        // (planets), or left from before it slept, waits until it wakes (gameplay's own forces
        // wake it, and stay here). Taking it mutably every substep isn't free.
        let pushed = external.0 != Vec3::ZERO || external.1 != Vec3::ZERO;
        if rb.is_sleeping() && !(had_forces && pushed) {
            sim.forced.remove(&e);
            continue;
        }
        let com = rb.center_of_mass();
        let mass = rb.mass();
        let mut force = external.0;
        let mut torque = external.1;
        if let Some(at) = external.2 {
            torque += ((at - anchor).as_vec3() - com).cross(external.0);
        }
        // Fast bodies (`crate::precise`) feel gravity and the frame's turning as they are half
        // a substep on (the midpoint rule), and every bit of gravity's change across the
        // region. Taken where the substep starts, the pull leans back along the path, and a
        // ship coasting in orbit gained 0.08 mm/s² along it (16 m/s an orbit, 50 m off
        // within one); left out below 0.1 mm/s², as for slow bodies, it was 50 m too.
        let fast = rb.linvel().length_squared() > crate::precise::FAST_MS.powi(2);
        let (at, moving) = if fast {
            let ahead = rb.linvel() * (0.5 * sub_dt);
            (anchor + (com + ahead).as_dvec3(), rb.linvel())
        } else {
            (anchor + com.as_dvec3(), rb.linvel())
        };
        let mut pull = region_g;
        if varying {
            let dg = gravity.at(at) - region_g;
            if dg.length_squared() > 1.0e-8 || (fast && dg != Vec3::ZERO) {
                force += dg * mass * gravity_scale;
                pull += dg;
            }
        }
        // A world turning with its planet: Coriolis and centrifugal acceleration (scaled
        // like gravity, so bodies that ignore gravity ignore these too).
        if spinning {
            let v = if fast {
                moving + pull * gravity_scale * (0.5 * sub_dt)
            } else {
                moving
            };
            let a = gravity.frame_accel(at, v);
            force += a * mass * gravity_scale;
        }
        let mut wet = false;
        if buoyancy
            && let Some(w) = water
            && !rb.is_sleeping()
        {
            let world_com = anchor + com.as_dvec3();
            // Every awake body asked the water whether it was in it, every substep: at the
            // plaza, cars and walkers far from any water spent about 1 ms a step on 4 cores
            // in `Water::sample`. One found clear of it looks again after
            // [`DRY_RECHECK_SUBSTEPS`], or once it has moved [`DRY_MOVE_M`].
            let skip = match dry {
                Some((at, left)) if left > 0 && at.distance(world_com) < DRY_MOVE_M => {
                    dry = Some((at, left - 1));
                    true
                }
                _ => false,
            };
            let body_cells = cells.min(crate::buoyancy::cells_at(world_com, foci));
            let sample = if skip {
                None
            } else {
                wc.at(w, world_com, body_cells)
            };
            if !skip {
                // Clear: no water here, or its surface well below the body's lowest reach
                // even after falling for the substeps until the next look.
                let falls = rb.linvel().y.min(0.0).abs() * DRY_RECHECK_SUBSTEPS as f32 / 30.0;
                let clear = sample.is_none_or(|(surface, _)| {
                    world_com.y - (reach + falls + DRY_CLEARANCE_M) as f64 > surface
                });
                dry = clear.then_some((world_com, DRY_RECHECK_SUBSTEPS));
            }
            if let Some((surface_height, flow)) = sample.filter(|_| dry.is_none()) {
                let colliders: Vec<_> = rb.colliders().to_vec();
                let up = gravity.up_at(world_com);
                let g = gravity.at(world_com).length();
                let rho_g = WATER_DENSITY * g;
                let v = rb.linvel();
                let w_ang = rb.angvel();
                for ch in colliders {
                    let Some(c) = region.world.colliders.get(ch) else {
                        continue;
                    };
                    if c.is_sensor() {
                        continue;
                    }
                    wetted += 1;
                    let aabb = c.compute_aabb();
                    let cells = cells.min(crate::buoyancy::cells_at(
                        anchor + aabb.center().as_dvec3(),
                        foci,
                    ));
                    let height = (aabb.maxs.y - aabb.mins.y).max(1e-3);
                    // Lift (and its torque) from the pressure on the real shape where there
                    // is a mesh for it, else from the fraction of the box under water.
                    let hull = hulls.get(c.shared_shape());
                    let meshed = hull.is_some();
                    let (frac, current) = if let Some(hull) = hull {
                        let Some(surface) =
                            Surface::sample(w, wc, anchor, aabb.mins, aabb.maxs, cells)
                        else {
                            continue;
                        };
                        if aabb.mins.y >= surface.top {
                            continue;
                        }
                        let wetted = hull.at(cells).immerse(
                            c.position(),
                            &surface,
                            g,
                            com,
                            v - surface.current,
                            w_ang,
                        );
                        if wetted.volume <= 0.0 {
                            continue;
                        }
                        force += wetted.force;
                        torque += wetted.torque;
                        ((wetted.volume / hull.volume).min(1.0), surface.current)
                    } else {
                        let bottom = anchor.y + aabb.mins.y as f64;
                        let depth = (surface_height - bottom) as f32;
                        let frac = (depth / height).clamp(0.0, 1.0);
                        if frac <= 0.0 {
                            continue;
                        }
                        let lift = up * (rho_g * c.volume() * frac);
                        let center = aabb.center();
                        let point =
                            Vec3::new(center.x, aabb.mins.y + height * frac * 0.5, center.z);
                        force += lift;
                        torque += (point - com).cross(lift);
                        (frac, flow)
                    };
                    wet = true;
                    // Water drag relative to the current, and rotational drag.
                    let rel = v - current;
                    force -= rel * (mass * 0.8 * frac);
                    torque -= spin_drag(c, w_ang) * (mass * 0.3 * frac);
                    if !meshed {
                        // Bobbing dies out within a few periods (waves carry the energy
                        // away): heave damping at about half the critical value. Meshes damp
                        // heave, roll and pitch over their wetted bottom instead.
                        let area = (aabb.maxs.x - aabb.mins.x) * (aabb.maxs.z - aabb.mins.z);
                        let critical = 2.0 * (rho_g * area * mass).sqrt();
                        force -= up * (rel.dot(up) * critical * 0.5 * (frac * 2.0).min(1.0));
                    }
                }
            }
        }
        // All of these are pushes in the body's own seconds (water drag from its own-time
        // velocity, before `scale_time`): in world seconds they are `k²` as strong, like its
        // gravity.
        if (k - 1.0).abs() > 1e-3 {
            force *= k * k;
            torque *= k * k;
        }
        let rb = region.world.bodies.get_mut(h).unwrap();
        let needs = force != Vec3::ZERO || torque != Vec3::ZERO;
        if needs || had_forces {
            rb.reset_forces(false);
            rb.reset_torques(false);
            if needs {
                rb.add_force(force, false);
                rb.add_torque(torque, false);
            }
        }
        let forced = needs || (wet && had_forces);
        let entry = sim.bodies.get_mut(&e).unwrap();
        entry.forces_set = forced;
        entry.dry = dry;
        if !forced {
            sim.forced.remove(&e);
        }
    }
    if wetted > 0 && crate::report::wanted() {
        crate::report::count("buoyant colliders", wetted);
    }
}

/// Substeps an awake body found clear of the water goes before it is looked at again.
const DRY_RECHECK_SUBSTEPS: u8 = 10;
/// How far a body found clear of the water may move before it is looked at again, meters.
const DRY_MOVE_M: f64 = 2.0;
/// How far above the water a body's lowest reach must be to count as clear of it, meters.
const DRY_CLEARANCE_M: f32 = 1.0;

/// Water's drag on a collider turning at `spin`, per unit of the body's mass and wetness: about
/// each of the shape's own axes, as far as the shape reaches across that axis (a log rolls
/// through the water easily, end over end it sweeps its whole length).
fn spin_drag(c: &rapier3d::geometry::Collider, spin: Vec3) -> Vec3 {
    let h = c.shape().compute_local_aabb().half_extents();
    let reach = Vec3::new(
        h.y * h.y + h.z * h.z,
        h.x * h.x + h.z * h.z,
        h.x * h.x + h.y * h.y,
    );
    let rot = c.position().rotation;
    rot * (reach * 2.0 * (rot.inverse() * spin))
}

/// Whether `r`'s Rapier step sweeps fast bodies (continuous collision detection) this substep:
/// only while a body moves more than [`BULLET_STEP_M`] a substep (its fastest point, spin
/// included) with something within reach of its path, and, past full detail (tier 0), only a
/// body that asked for it (`engine_world::RigidBody::ccd`). Rapier's switch is the whole
/// world's: every car and plane asks for it, so a parked car, or the circuit's planes 145 m up
/// with nothing near them, kept the lake's boats beside them swept (8 ms a step at the field in
/// the loops' second round, 1.4-4 ms on the PC).
///
/// Rapier sweeps every dynamic body that moves more than half its thinnest collider in a
/// step against the fixed geometry around it. A boat's side walls are a few centimeters
/// thick, so a boat doing more than about 1 m/s, or rocking, was swept every step against the
/// terrain under the lake: 1.5-4 ms a step for the motorboat and rowboat 350 m from the plaza,
/// most of the PC's slow second loop (round 21d), and near the player the moat's motorboat
/// and the fortress's settling debris, about half of that region's Rapier step (round 23).
/// Slower than [`BULLET_STEP_M`], a thin body has speculative contacts instead
/// ([`speculate_thin`], `soft_ccd_prediction`): contacts made as far ahead as it moves, which stop it
/// at the surface with no sweep, as Jolt's discrete bodies, Box2D v3's and PhysX's speculative
/// CCD do; the sweep (Jolt's `LinearCast`, PhysX's swept CCD) is kept for what moves faster.
/// Past [`PhysicsSettings::coarse_beyond_m`] nobody sees a body poke into the ground for a step,
/// and one that falls through is caught ([`crate::grounding`]).
pub(crate) fn sweeps_wanted(r: &crate::sim::Region, dt: f32) -> bool {
    use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};
    let w = &r.world;
    let soft = w.soft_bodies.iter().next().is_some();
    // Every body awake, not only Rapier's active set: one woken or made since the last step
    // (a shot just fired) joins that set only inside the step.
    let found = w.bodies.iter().find_map(|(h, rb)| {
        if !rb.is_dynamic() || rb.is_sleeping() || (r.tier > 0 && !rb.is_ccd_enabled()) {
            return None;
        }
        let colliders = || rb.colliders().iter().filter_map(|c| w.colliders.get(*c));
        let mut path = colliders()
            .map(|c| c.compute_aabb())
            .reduce(|a, b| a.merged(&b))?;
        // Its fastest point's travel this substep.
        let reach = (path.center() - rb.center_of_mass()).length() + path.half_extents().length();
        let step = (rb.linvel().length() + rb.angvel().length() * reach) * dt;
        if step <= BULLET_STEP_M {
            return None;
        }
        // Rapier's own test (faster than half its thinnest part), but along the way it goes:
        // what moves less than half its own depth that way a substep can't pass through
        // anything, its contacts push it back out. That holds for a body that asked to be swept
        // too: a car's 4.4 m box rolling forward 0.2 m a substep was swept every substep
        // against the road under it (round 11), and is now only falling at it fast.
        let (moving, spinning) = (rb.linvel().length() * dt, rb.angvel().length() * reach * dt);
        let along = thickness_along(colliders(), rb.linvel().normalize_or_zero());
        let thinnest = thickness(colliders().map(|c| c.shape()));
        let part = |travel: f32, depth: f32| {
            if travel > 0.0 {
                travel / (0.5 * depth)
            } else {
                0.0
            }
        };
        if part(moving, along) + part(spinning, thinnest) <= 1.0 {
            return None;
        }
        // Colliders made or moved since the last step aren't in the query tree yet: a few are
        // looked at as the tree's are below, many (a region made or re-anchored) count as near.
        if r.stale_all || r.fresh.len() > FRESH_LOOKED_AT {
            return Some((rb.user_data, "new colliders near", None));
        }
        // Where it is and where it is going this substep, and a little more (the solve
        // changes its velocity): the box Rapier's sweep looks in. Fixed geometry must reach
        // into it, down to the triangles of a mesh or heightfield, as Rapier's own sweep looks:
        // the ground a car rolls on fills the box of every ground chunk under it, but its
        // triangles lie a wheel's travel below the body (the AI rally car was swept every
        // substep for that, round 11).
        let travel = rb.linvel() * dt;
        let slack = Vec3::splat(rb.angvel().length() * reach * dt + 0.25 * step + SWEEP_SLACK_M);
        let mut swept = path.merged(&Aabb::new(path.mins + travel, path.maxs + travel));
        swept.mins -= slack;
        swept.maxs += slack;
        // Bodies move too: for them, its path this substep and a margin all round.
        path.mins -= Vec3::splat(step + BULLET_MARGIN_M);
        path.maxs += Vec3::splat(step + BULLET_MARGIN_M);
        let bullet = rb.is_ccd_enabled();
        // (A body's box in the tree holds its own travel; a fresh one's is measured here.)
        let in_path = |co: &rapier3d::prelude::Collider, measure: bool| {
            let parent = co.parent().and_then(|p| w.bodies.get(p));
            if parent.is_none_or(|b| b.is_fixed()) {
                reaches_into(co, &swept)
            } else {
                // Rapier sweeps a body that didn't ask for it against fixed geometry only (and
                // soft bodies' meshes, which Rapier gives no parent).
                (bullet || soft) && (!measure || co.compute_aabb().intersects(&path))
            }
        };
        let fresh = r
            .fresh
            .iter()
            .filter_map(|c| w.colliders.get(*c))
            .filter(|co| co.parent() != Some(h) && !co.is_sensor())
            .find(|co| in_path(co, true))
            .map(|co| (rb.user_data, "new colliders near", Some(co.user_data)));
        if fresh.is_some() {
            return fresh;
        }
        let filter = rapier3d::prelude::QueryFilter::default()
            .exclude_rigid_body(h)
            .exclude_sensors();
        w.query_pipeline_with_filter(filter)
            .intersect_aabb_conservative(path)
            .find(|(_, co)| in_path(co, false))
            .map(|(_, co)| (rb.user_data, "something in its path", Some(co.user_data)))
    });
    if let Some((user, why, what)) = found
        && crate::report::wanted()
    {
        let what = what.and_then(|u| Entity::try_from_bits(u as u64));
        crate::report::sweeper(Entity::from_bits(user as u64), why, what);
    }
    found.is_some()
}

/// Does fixed collider `co` reach into `path` (a box in its region's frame)? A mesh,
/// heightfield or compound only where one of its triangles or parts does: their own boxes
/// span a whole ground chunk.
fn reaches_into(
    co: &rapier3d::prelude::Collider,
    path: &rapier3d::parry::bounding_volume::Aabb,
) -> bool {
    use rapier3d::parry::bounding_volume::BoundingVolume;
    use rapier3d::parry::shape::TypedShape;
    if !co.compute_aabb().intersects(path) {
        return false;
    }
    let local = path.transform_by(&co.position().inverse());
    match co.shape().as_typed_shape() {
        TypedShape::TriMesh(m) => m.bvh().intersect_aabb(&local).next().is_some(),
        TypedShape::Compound(c) => c.bvh().intersect_aabb(&local).next().is_some(),
        TypedShape::HeightField(f) => {
            let mut any = false;
            f.map_elements_in_local_aabb(&local, &mut |_, t| {
                any = any || t.local_aabb().intersects(&local);
            });
            any
        }
        _ => true,
    }
}

/// A body's depth along unit direction `d` (in its region's frame), as half a width, the way
/// Rapier's `ccd_thickness` measures: the least of its swept shapes', a box's, ball's or
/// capsule's exactly along `d`, any other's its thinnest part.
fn thickness_along<'a>(
    colliders: impl Iterator<Item = &'a rapier3d::prelude::Collider>,
    d: Vec3,
) -> f32 {
    use rapier3d::parry::shape::TypedShape;
    colliders
        .map(|c| {
            let local = c.position().rotation.inverse() * d;
            match c.shape().as_typed_shape() {
                TypedShape::Cuboid(b) => (local.abs() * b.half_extents).element_sum(),
                TypedShape::Ball(b) => b.radius,
                TypedShape::Capsule(k) => {
                    k.radius + 0.5 * (k.segment.b - k.segment.a).dot(local).abs()
                }
                _ => thickness(std::iter::once(c.shape())),
            }
        })
        .fold(f32::MAX, f32::min)
}

/// A body's thinnest part as Rapier's sweeps judge it: the least `ccd_thickness` of its
/// shapes, leaving out those it never sweeps (meshes, heightfields, polylines, voxels).
pub(crate) fn thickness<'a>(
    shapes: impl Iterator<Item = &'a dyn rapier3d::parry::shape::Shape>,
) -> f32 {
    use rapier3d::parry::shape::TypedShape;
    shapes
        .filter(|s| {
            !matches!(
                s.as_typed_shape(),
                TypedShape::TriMesh(_)
                    | TypedShape::Polyline(_)
                    | TypedShape::HeightField(_)
                    | TypedShape::Voxels(_)
            )
        })
        .map(|s| s.ccd_thickness())
        .fold(f32::MAX, f32::min)
}

/// Near a focus (tier 0), give the awake dynamic bodies that move more than half their
/// thinnest part this substep, but less than [`BULLET_STEP_M`], speculative contacts reaching as
/// far as they move (Rapier's `soft_ccd_prediction`), and take them away again once they are
/// slower: they then stop at a surface without being swept ([`sweeps_wanted`]). Only while they
/// are that fast: kept on, the farther contacts kept settling piles and jointed chains from
/// coming to rest as before.
fn speculate_thin(r: &mut crate::sim::Region, dt: f32) {
    if r.tier > 0 {
        return;
    }
    let w = &mut r.world;
    let mut changes: Vec<(rapier3d::prelude::RigidBodyHandle, f32)> = Vec::new();
    for h in w.islands.active_bodies() {
        let Some(rb) = w.bodies.get(h) else {
            continue;
        };
        if !rb.is_dynamic() {
            continue;
        }
        let step = rb.linvel().length() * dt;
        let thin = step <= BULLET_STEP_M
            && step
                > 0.5
                    * thickness(
                        rb.colliders()
                            .iter()
                            .filter_map(|c| w.colliders.get(*c))
                            .map(|c| c.shape()),
                    );
        let want = if thin { BULLET_STEP_M } else { 0.0 };
        if rb.soft_ccd_prediction() != want {
            changes.push((h, want));
        }
    }
    for (h, want) in changes {
        if let Some(rb) = w.bodies.get_mut(h) {
            rb.set_soft_ccd_prediction(want);
        }
    }
}

/// How far a body must move in a substep for its region to sweep, meters (6 m/s at 60 Hz).
pub(crate) const BULLET_STEP_M: f32 = 0.1;
/// Beyond its path, how near something must be to a fast body for its region to sweep, m.
const BULLET_MARGIN_M: f32 = 0.5;
/// Beyond where a fast body is and will be this substep, how near fixed geometry must reach for
/// its region to sweep, meters (a quarter of its step more: the solve changes its velocity).
const SWEEP_SLACK_M: f32 = 0.1;
/// Colliders made or moved since the last step that a fast body's path is checked against one
/// by one; past this many, it counts as having something near.
const FRESH_LOOKED_AT: usize = 256;

/// A body whose far edge moves faster than this from turning alone, m/s, gets its contacts
/// recomputed every step; below [`STILL_EDGE_SPEED`] Rapier may reuse them again.
const TURNING_EDGE_SPEED: f32 = 0.02;
const STILL_EDGE_SPEED: f32 = 0.01;
/// Dynamic bodies reaching less than this from their center of mass, m, never count as decks.
const DECK_REACH_M: f32 = 1.2;
/// A round collider whose rim moves faster than this from spinning on its axis, m/s, gets the
/// rolling correction of `ContactFilter::modify_solver_contacts`; below [`SLOW_ROLL_SPEED`] it
/// goes back to plain contacts. Slower spin makes too little of a false gap to matter.
const FAST_ROLL_SPEED: f32 = 1.0;
pub(crate) const SLOW_ROLL_SPEED: f32 = 0.5;
/// Dynamic bodies reaching less than this from their center of mass, m, get fresh contacts
/// every step while awake: Rapier's 5 cm of reuse is more than their own size.
const SMALL_REACH_M: f32 = 0.05;
/// A body faster than this, m/s, gets the hard stop of `ContactFilter::modify_solver_contacts`
/// for its impacts; below [`SLOW_IMPACT_SPEED`] it goes back to plain contacts.
pub(crate) const HARD_IMPACT_SPEED: f32 = 50.0;
const SLOW_IMPACT_SPEED: f32 = 25.0;

/// Give the colliders that need it the contact hook (`ContactFilter::modify_solver_contacts`),
/// and take it off again when they settle. Pairs with a hook are never recycled, and recycling
/// is worth keeping wherever it does no harm (about a tenth of a 1000-body pile's step time).
///
/// - Turning decks. Rapier reuses ("recycles") a contact pair while its bodies barely move
///   relative to each other, with the solver's lever arms frozen in world space until either
///   body has turned about 11°. Cargo riding a turning body (a turntable, a ship coming about)
///   never moves relative to it, so its friction pulls at points up to 11° behind and the cargo
///   creeps outward at about a tenth of the deck's speed until it slides off. The error grows
///   with the deck's size, so only bodies big enough to carry something count
///   ([`DECK_REACH_M`]): debris and crates tumbling in a settling pile keep the speed-up.
/// - Fast-rolling balls, barrels and wheels, whose contacts the hook corrects.
/// - Small bodies ([`SMALL_REACH_M`]). A reused contact keeps its old plane until the pair has
///   moved 5 cm, and a ball sliding along that plane rides on it as if it went on forever: a
///   14 mm Galton ball slid 6 cm off a 4 mm pin on air, and balls stayed wedged between pins
///   by planes of pins they had left 3 cm behind. Sleeping ones keep reusing (nothing moves).
/// - Bullet-fast bodies ([`HARD_IMPACT_SPEED`]), whose impacts the hook makes hard.
fn refresh_contact_hooks(world: &mut PhysicsWorld) {
    let PhysicsWorld {
        bodies, colliders, ..
    } = world;
    for (_, rb) in bodies.iter() {
        if rb.is_fixed() {
            continue;
        }
        let awake = !rb.is_sleeping();
        let spin = if awake { rb.angvel().length() } else { 0.0 };
        let speed = if awake { rb.linvel().length() } else { 0.0 };
        // A ball's radius from its inertia: close enough for any shape (a disc reads 1.1× its
        // radius, a rod 0.9× its half-length) and cheap for a thousand bodies a step.
        let reach = if rb.is_kinematic() {
            f32::INFINITY
        } else {
            let mass = rb.mass();
            let inertia = rb
                .mass_properties()
                .local_mprops
                .principal_inertia()
                .max_element();
            if mass > 0.0 {
                (2.5 * inertia / mass).sqrt()
            } else {
                0.0
            }
        };
        let edge_speed = if rb.is_kinematic() {
            // Gameplay turns these on purpose, and steadily: any turning counts.
            if spin > 1.0e-4 { f32::INFINITY } else { 0.0 }
        } else if reach < DECK_REACH_M {
            0.0
        } else {
            spin * reach
        };
        let small = reach < SMALL_REACH_M;
        for &h in rb.colliders() {
            // Look before touching: `get_mut` marks the collider modified, which costs the
            // broad phase work every step.
            let Some(c) = colliders.get(h) else {
                continue;
            };
            let roll_speed = if awake {
                crate::rolling::symmetric_spin(c, rb).map_or(0.0, |(w, _, r)| w.length() * r)
            } else {
                0.0
            };
            let hooks = c.active_hooks();
            let hooked = hooks.contains(ActiveHooks::MODIFY_SOLVER_CONTACTS);
            let wants = edge_speed > TURNING_EDGE_SPEED
                || roll_speed > FAST_ROLL_SPEED
                || speed > HARD_IMPACT_SPEED
                || (small && awake);
            let settled = edge_speed < STILL_EDGE_SPEED
                && roll_speed < SLOW_ROLL_SPEED
                && speed < SLOW_IMPACT_SPEED
                && !(small && awake);
            let hooks = if !hooked && wants {
                hooks | ActiveHooks::MODIFY_SOLVER_CONTACTS
            } else if hooked && settled {
                hooks - ActiveHooks::MODIFY_SOLVER_CONTACTS
            } else {
                continue;
            };
            if let Some(col) = colliders.get_mut(h) {
                col.set_active_hooks(hooks);
            }
        }
    }
}

/// Keep cargo riding a turning deck (a turntable, a carousel) on the circle it rides. The
/// solver's friction carries it at the deck's speed, but along the tangent where the step began,
/// so each step leaves it `r·(√(1+(ωΔt)²) − 1)` farther out: with one step a frame, a crate 3 m
/// out on a deck turning 0.4 rad/s crept 8 cm in 20 s, and cargo slides off a deck that turns
/// for minutes. PhysX's patch friction holds static contacts to anchors for the same reason;
/// here a crate held by friction (moving with the deck) is put back on its circle.
/// The kinematic bodies among `special` in region `rid`, for [`carry_on_decks`].
fn decks(sim: &Simulation, rid: RegionId, special: &[Entity]) -> Vec<RigidBodyHandle> {
    special
        .iter()
        .filter_map(|e| sim.bodies.get(e))
        .filter(|b| b.region == rid && b.kind == BodyKind::Kinematic)
        .map(|b| b.handle)
        .collect()
}

fn carry_on_decks(world: &mut PhysicsWorld, decks: &[RigidBodyHandle], dt: f32) {
    if decks.is_empty() {
        return;
    }
    let mut moves = Vec::new();
    for &deck in decks {
        let Some(d) = world.bodies.get(deck) else {
            continue;
        };
        let w = d.angvel();
        let spin = w.length();
        if spin < 1e-3 {
            continue;
        }
        let axis = w / spin;
        let (center, v0) = (d.center_of_mass(), d.linvel());
        let out_per_m = (1.0 + (spin * dt).powi(2)).sqrt() - 1.0;
        for &c in d.colliders() {
            for pair in world.narrow_phase.contact_pairs_with(c) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let other = if pair.collider1 == c {
                    pair.collider2
                } else {
                    pair.collider1
                };
                let Some(h) = world.colliders.get(other).and_then(|o| o.parent()) else {
                    continue;
                };
                let Some(rb) = world
                    .bodies
                    .get(h)
                    .filter(|rb| rb.is_dynamic() && !rb.is_sleeping())
                else {
                    continue;
                };
                let p = rb.center_of_mass();
                let r = p - center;
                let flat = r - axis * r.dot(axis);
                // Held by friction: moving with the deck, not sliding across it.
                let carried = v0 + w.cross(r);
                if (rb.linvel() - carried).length() > 0.1 || flat.length() < 1e-3 {
                    continue;
                }
                moves.push((h, -flat * out_per_m));
            }
        }
    }
    moves.sort_by_key(|m| m.0.into_raw_parts());
    moves.dedup_by_key(|m| m.0);
    for (h, by) in moves {
        if let Some(rb) = world.bodies.get_mut(h) {
            let mut pose = *rb.position();
            pose.translation += by;
            rb.set_position(pose, false);
        }
    }
}

/// Kinematic bodies moved by gameplay: those driven by `Velocity` advance by one substep, and
/// those put somewhere through their `Transform` go 1/`left` of the rest of the way there
/// (`left` substeps of this step remain, this one included).
fn drive_kinematics(
    sim: &mut Simulation,
    rid: RegionId,
    special: &[Entity],
    sub_dt: f32,
    left: u32,
) {
    // `Velocity` is in the body's own seconds: `time_factor` of it per world second.
    let moving: Vec<(rapier3d::prelude::RigidBodyHandle, Velocity)> = special
        .iter()
        .filter_map(|e| Some((e, sim.bodies.get(e)?)))
        .filter(|(e, b)| b.region == rid && b.kinematic_by_velocity && !sim.resting.contains(*e))
        .map(|(_, b)| {
            let v = b.written_velocity.unwrap_or_default();
            let k = b.time_factor;
            (
                b.handle,
                Velocity {
                    linear: v.linear * k,
                    angular: v.angular * k,
                },
            )
        })
        .collect();
    let gliding: Vec<(rapier3d::prelude::RigidBodyHandle, Pose)> = special
        .iter()
        .filter_map(|e| {
            let b = sim.bodies.get_mut(e).filter(|b| b.region == rid)?;
            let goal = if left <= 1 {
                b.kinematic_goal.take()
            } else {
                b.kinematic_goal
            };
            goal.map(|g| (b.handle, g))
        })
        .collect();
    let region = sim.region_mut(rid);
    for (h, v) in moving {
        if let Some(rb) = region.world.bodies.get_mut(h) {
            let p = *rb.position();
            let angle = v.angular * sub_dt;
            let rot = Quat::from_scaled_axis(angle) * p.rotation;
            rb.set_next_kinematic_position(Pose::from_parts(
                p.translation + v.linear * sub_dt,
                rot.normalize(),
            ));
        }
    }
    for (h, goal) in gliding {
        if let Some(rb) = region.world.bodies.get_mut(h) {
            let next = if left <= 1 {
                goal
            } else {
                let (p, k) = (*rb.position(), 1.0 / left as f32);
                Pose::from_parts(
                    p.translation.lerp(goal.translation, k),
                    p.rotation.slerp(goal.rotation, k).normalize(),
                )
            };
            rb.set_next_kinematic_position(next);
        }
    }
}

/// The regions with something to move though their bodies sleep: a character that isn't
/// resting, or a kinematic body gliding to a goal.
/// (`goals_in`: the bodies gliding to a goal, by region index.)
fn busy_regions(sim: &Simulation, goals_in: &[Vec<Entity>]) -> HashSet<RegionId> {
    let characters = sim
        .characters
        .iter()
        .filter(|(e, _)| !sim.resting.contains(*e))
        .map(|(_, c)| c.region);
    let gliding = goals_in
        .iter()
        .enumerate()
        .filter(|(_, list)| !list.is_empty())
        .map(|(i, _)| i as RegionId);
    characters.chain(gliding).collect()
}

/// A region (not [busy](busy_regions)) has nothing to step: every body in it asleep, none woken
/// since the last step (a wake-up shows on the body at once, though Rapier's islands learn of it
/// only as they step), no collider added or moved. Rapier's step would only walk its sleeping
/// contacts and pairs (3 ms for a resting proving ground), so it sits the step out, as Box2D and
/// PhysX leave sleeping islands out of the solver and the narrow phase. Bodies told to rest
/// ([`Simulation::resting`]) were put back to sleep before this.
fn idle(r: &crate::sim::Region) -> bool {
    // A dormant one is all asleep or held (`wake_dormant` saw to it this step), though Rapier's
    // active set may not know yet, and its changes wait for its first real step.
    if r.dormant {
        return true;
    }
    r.world.islands.active_bodies().next().is_none()
        && !r.needs_refresh
        && r.fresh.is_empty()
        && !r.stale_all
        && r.world
            .bodies
            .iter()
            .all(|(_, rb)| rb.is_fixed() || rb.is_sleeping())
}

/// Hold the bodies told to rest asleep ([`Simulation::resting`]), and those waiting for their
/// ground to load ([`Simulation::ungrounded`]) or for a static near them to be built
/// ([`Simulation::held_for_shapes`]): wake-ups from their
/// neighbours, from gameplay writing to them, or bodies made since they were told, go back to
/// sleep, still. Every one is looked at, not only Rapier's active ones: a body woken since the
/// last step joins them only as the next one starts, and wakes all it touches.
///
/// Held bodies weigh nothing until let go. `RigidBody::sleep` only flags a body: Rapier puts
/// a whole contact island to sleep, once every body in it has been still long enough, so held
/// bodies in an island with something awake (a paused station beside a running one, or
/// touching it) stayed in the step. Each step gravity gave them 0.16 m/s, too fast to count as
/// still, and what the solver did against it was undone with the velocity here: they sank
/// through the slab, 4 m in 7 s (the Galton board's balls, the rockfall's rocks), and never
/// slept. Weightless and stopped, they count as still, so their island sleeps when nothing
/// else in it moves, and stays where it is when something does.
fn hold_resting(sim: &mut Simulation) {
    let Simulation {
        resting,
        ungrounded,
        held_for_shapes,
        weightless,
        bodies,
        characters,
        regions,
        ..
    } = sim;
    // Let go since the last step: their weight back.
    weightless.retain(|e| {
        if resting.contains(e) || ungrounded.contains(e) || held_for_shapes.contains_key(e) {
            return true;
        }
        if let Some(b) = bodies.get(e)
            && let Some(rb) = regions
                .get_mut(b.region as usize)
                .and_then(|r| r.as_mut())
                .and_then(|r| r.world.bodies.get_mut(b.handle))
        {
            rb.set_gravity_scale(b.desc.gravity_scale, true);
        }
        false
    });
    let mut held = 0;
    for e in resting
        .iter()
        .chain(ungrounded.iter())
        .chain(held_for_shapes.keys())
    {
        // (A character told to rest stands still: its body sleeps too.)
        let Some((region, handle)) = bodies
            .get(e)
            .map(|b| (b.region, b.handle))
            .or_else(|| characters.get(e).map(|c| (c.region, c.body)))
        else {
            continue;
        };
        let Some(r) = regions.get_mut(region as usize).and_then(|r| r.as_mut()) else {
            continue;
        };
        // `get`, not `get_mut`: Rapier re-checks every body taken mutably.
        // (Rebuilt bodies, moved to another region, weigh again.)
        let Some(rb) = r.world.bodies.get(handle) else {
            continue;
        };
        let weighs = rb.is_dynamic() && rb.gravity_scale() != 0.0 && bodies.contains_key(e);
        if !weighs && rb.is_sleeping() {
            continue;
        }
        if let Some(rb) = r.world.bodies.get_mut(handle) {
            if weighs {
                rb.set_gravity_scale(0.0, false);
                weightless.insert(*e);
            }
            if !rb.is_sleeping() {
                rb.set_linvel(Vec3::ZERO, false);
                rb.set_angvel(Vec3::ZERO, false);
                rb.sleep();
                held += 1;
            }
        }
    }
    if held > 0 && crate::report::wanted() {
        crate::report::count("resting bodies put back to sleep", held);
    }
}

/// Kinematic bodies put somewhere through their `Transform` in a region that doesn't step
/// (asleep, out of reach or paused): place them there now.
/// (`gliding`: the region's bodies with a goal, from this step's walk of the books.)
fn place_kinematics(sim: &mut Simulation, rid: RegionId, gliding: &[Entity]) {
    if gliding.is_empty() {
        return;
    }
    let mut placed: Vec<(rapier3d::prelude::RigidBodyHandle, Pose)> = Vec::new();
    for e in gliding {
        if let Some(b) = sim.bodies.get_mut(e).filter(|b| b.region == rid)
            && let Some(g) = b.kinematic_goal.take()
        {
            placed.push((b.handle, g));
        }
    }
    if placed.is_empty() {
        return;
    }
    let region = sim.region_mut(rid);
    for (h, goal) in placed {
        if let Some(rb) = region.world.bodies.get_mut(h) {
            rb.set_position(goal, true);
        }
    }
    region.needs_refresh = true;
}

/// Bodies with their own time rate (`LocalTimeScale`): scale velocity and gravity so they move
/// `factor`× as fast as the world for one substep (`apply = true`), then undo it.
/// A body with its own time rate: its handle, rate, gravity scale and damping.
type Scaled = (RigidBodyHandle, f32, f32, [f32; 2]);

/// The bodies among `special` in region `rid` with their own time rate, for [`scale_time`].
fn time_scaled(sim: &Simulation, rid: RegionId, special: &[Entity]) -> Vec<Scaled> {
    special
        .iter()
        // (Not held ones: their gravity stays off, `hold_resting`.)
        .filter(|e| !sim.weightless.contains(*e))
        .filter_map(|e| sim.bodies.get(e))
        .filter(|b| {
            b.region == rid && b.kind == BodyKind::Dynamic && (b.time_factor - 1.0).abs() > 1e-3
        })
        .map(|b| {
            let damping = [
                convert::damping(b.desc.linear_damping),
                convert::damping(b.desc.angular_damping),
            ];
            (b.handle, b.time_factor, b.desc.gravity_scale, damping)
        })
        .collect()
}

fn scale_time(world: &mut PhysicsWorld, scaled: &[Scaled], apply: bool) {
    for &(h, k, gs, [lin, ang]) in scaled {
        let Some(rb) = world.bodies.get_mut(h) else {
            continue;
        };
        let k = k.max(1e-3);
        // Damping is per second of the body's own time: `k` times as fast per world second.
        let (m, gscale, d) = if apply {
            (k, gs * k * k, k)
        } else {
            (1.0 / k, gs, 1.0)
        };
        let (v, w) = (rb.linvel(), rb.angvel());
        rb.set_linvel(v * m, false);
        rb.set_angvel(w * m, false);
        rb.set_gravity_scale(gscale, false);
        rb.set_linear_damping(lin * d);
        rb.set_angular_damping(ang * d);
    }
}

/// A region stepping this frame: its substeps and what they need, found once.
struct Plan {
    rid: RegionId,
    substeps: u32,
    sub_dt: f32,
    /// Kinematic and time-scaled bodies.
    special: Vec<Entity>,
    scaled: Vec<Scaled>,
    decks: Vec<RigidBodyHandle>,
    cones: Vec<crate::cones::Cone>,
    /// Time its step took so far, ms.
    ms: f64,
}

/// What every region's substep job reads.
struct SubstepShared<'a> {
    no_contact: &'a HashMap<(Entity, Entity), u32>,
    materials: &'a crate::sim::MaterialCache,
    rolling: f32,
    settings: &'a crate::PhysicsSettings,
    min_speed: Option<f32>,
}

/// What a region's substep job leaves for the passes after it.
struct SubstepOut {
    hits: Vec<(ColliderHandle, ColliderHandle, f32)>,
    touched: Vec<crate::sim::Touched>,
    spins: usize,
    /// Cones and time rates, Rapier, touches, rolling (and cone friction).
    parts: [Duration; 4],
}

/// One substep of one region, touching nothing but the region.
fn substep(
    r: &mut crate::sim::Region,
    p: &Plan,
    pending: &HashSet<(ColliderHandle, ColliderHandle)>,
    shared: &SubstepShared,
) -> SubstepOut {
    let t0 = Instant::now();
    crate::cones::orient(&mut r.world, &p.cones);
    scale_time(&mut r.world, &p.scaled, true);
    let t1 = Instant::now();
    {
        let _rapier = tracing::info_span!("rapier step").entered();
        let filter = ContactFilter {
            no_contact: shared.no_contact,
            dt: p.sub_dt,
        };
        r.world.integration_parameters.dt = p.sub_dt;
        r.world.integration_parameters.num_solver_iterations =
            crate::fine::iterations(shared.settings, r.fine, p.sub_dt);
        let piece = crate::report::Piece::start("substeps: thin bodies");
        speculate_thin(r, p.sub_dt);
        drop(piece);
        let piece = crate::report::Piece::start("substeps: sweeps wanted");
        r.world.integration_parameters.max_ccd_substeps = usize::from(sweeps_wanted(r, p.sub_dt));
        drop(piece);
        let piece = crate::report::Piece::start("substeps: before Rapier");
        let collector = std::mem::take(&mut r.collector);
        let pool = match wide_pool() {
            Some(wide) if r.wide => Arc::clone(wide),
            _ => lane(),
        };
        r.world.set_thread_pool(Some(pool));
        crate::articulation::before_step(&mut r.world, &r.links);
        if shared.settings.contact_events {
            r.note_velocities();
        }
        drop(piece);
        let piece = crate::report::Piece::start("substeps: Rapier's step");
        let cpu = crate::report::wanted()
            .then(|| cpu_time::ThreadTime::try_now().ok())
            .flatten();
        let scaled: Vec<_> = p.scaled.iter().map(|s| s.0).collect();
        let fast = crate::precise::before(r, &scaled);
        r.world.step_with_events(&filter, &collector);
        crate::precise::after(r, fast, p.sub_dt);
        let cpu_ms = cpu
            .and_then(|c| c.try_elapsed().ok())
            .map_or(0.0, |c| c.as_secs_f64() * 1000.0);
        drop(piece);
        let piece = crate::report::Piece::start("substeps: after Rapier");
        report_quarantine(r);
        let off = r.world.quarantine().bodies();
        if !off.is_empty() {
            let off = off.iter().filter_map(|h| r.world.bodies.get(*h));
            let off: Vec<Entity> = off.map(|rb| convert::entity_of(rb.user_data)).collect();
            r.quarantined.extend(off);
        }
        if crate::report::wanted() {
            let c = &r.world.physics_pipeline.counters;
            crate::report::rapier_stages(p.rid, c);
            // Slow on the wall clock too, not just on this thread's CPU: a step on the wide pool
            // or a lane thread does its work elsewhere, and a starved one does almost none (the
            // lead's village route: a 300 ms "rapier step" with no line under 3 ms of CPU).
            if cpu_ms > 3.0 || c.step_time.time_ms() > 12.0 {
                engine_core::log::info!(
                    "physics: a Rapier step took {:.1} ms ({cpu_ms:.1} on the CPU; {} bodies, \
                     {} colliders, {} fresh): \
                     broad {:.1}, narrow {:.1}, islands {:.1}, solver {:.1}, user changes {:.1}, \
                     final broad {:.1}",
                    c.step_time.time_ms(),
                    r.world.bodies.len(),
                    r.world.colliders.len(),
                    r.fresh.len(),
                    c.cd.broad_phase_time.time_ms(),
                    c.cd.narrow_phase_time.time_ms(),
                    c.stages.island_construction_time.time_ms(),
                    c.stages.solver_time.time_ms(),
                    c.stages.user_changes.time_ms(),
                    c.cd.final_broad_phase_time.time_ms()
                );
                engine_core::log::info!(
                    "physics: its heaviest pairs: {}",
                    crate::report::heavy_pairs(&r.world, r.anchor, 4)
                );
            }
        }
        crate::articulation::after_step(&mut r.world, &mut r.links);
        r.collector = collector;
        r.needs_refresh = false;
        drop(piece);
    }
    scale_time(&mut r.world, &p.scaled, false);
    carry_on_decks(&mut r.world, &p.decks, p.sub_dt);
    let t2 = Instant::now();
    let touches = r.touches(
        p.sub_dt,
        shared.min_speed,
        (shared.rolling, shared.materials),
        pending,
    );
    let t3 = Instant::now();
    crate::rolling::resist_rolling(&mut r.world, touches.pushes);
    crate::cones::rub(&mut r.world, &p.cones);
    let t4 = Instant::now();
    SubstepOut {
        hits: touches.hits,
        touched: touches.touched,
        spins: touches.spins,
        parts: [t1 - t0, t2 - t1, t3 - t2, t4 - t3],
    }
}

/// Say which bodies Rapier switched off this step because their state went non-finite (NaN or
/// infinite): they stay where they were and stop simulating, so a ragdoll or a crate frozen in
/// the air is otherwise silent. The cause is the body's last input (a force, velocity, pose or
/// joint frame the owner set), not Rapier.
fn report_quarantine(r: &crate::sim::Region) {
    let q = r.world.quarantine();
    if q.bodies().is_empty() {
        return;
    }
    let names: Vec<String> = q
        .bodies()
        .iter()
        .take(8)
        .filter_map(|h| r.world.bodies.get(*h))
        .map(|rb| {
            let at = r.global(rb.translation());
            format!(
                "{:?} at ({:.1}, {:.1}, {:.1})",
                crate::convert::entity_of(rb.user_data),
                at.x,
                at.y,
                at.z
            )
        })
        .collect();
    engine_core::log::warn!(
        "physics: {} bodies went non-finite and were switched off: {}",
        q.bodies().len(),
        names.join(", ")
    );
}

/// A region's substep job: the region, its plan and its pairs waiting to be confirmed.
type Job<'a> = (
    &'a mut crate::sim::Region,
    &'a Plan,
    &'a HashSet<(ColliderHandle, ColliderHandle)>,
);

/// The name [`region_pool`]'s threads go by (and start with).
const REGION_THREADS: &str = "physics regions";

/// Threads that step regions side by side, a pool of their own: [`physics_simulate`] is a
/// plain system, so it runs on a compute-pool thread, and a scope opened there would run
/// other systems' tasks while it waits (one that asks the locked simulation anything would
/// never return). Region substeps never wait on anything, so this pool can't deadlock.
fn region_pool() -> Option<&'static TaskPool> {
    static POOL: std::sync::OnceLock<Option<TaskPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        (threads > 1).then(|| {
            TaskPoolBuilder::new()
                .num_threads((threads / 2).max(2))
                .thread_name(REGION_THREADS.into())
                .build()
        })
    })
    .as_ref()
}

/// Awake bodies a region needs before its own step spreads over [`wide_pool`]: below this
/// the hand-offs between Rapier's workers cost more than they save.
const WIDE_MIN_AWAKE: usize = 200;

/// Threads one busy region's Rapier step spreads over (Rapier's `parallel` build: its colored
/// contact solver, narrow phase and body passes run on the pool the step is given). A pool of
/// its own, held by one region at a time: Rapier broadcasts work to every thread of its pool and
/// spin-waits between solver stages, so two regions sharing threads would stall each other (the
/// 5-15 ms stalls of the global pool). Jolt splits one big island over the job system the same
/// way (its large island splitter); Rapier colors the contacts so same-color ones share no body.
fn wide_pool() -> Option<&'static Arc<rayon::ThreadPool>> {
    static POOL: std::sync::OnceLock<Option<Arc<rayon::ThreadPool>>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        // Rapier's solver is laid out for 8 workers, and past them its stage barriers cost
        // more than they share: on the 32-thread RTX 5080 PC the yard bench's mean step was
        // 3.95 ms on 8, 4.03 on 16 and 4.78 on 24 (round 21b). The rest of the machine is left
        // to the frame's other systems. (`PHYSICS_WIDE_THREADS=n` sets it, for measuring.)
        let n = std::env::var("PHYSICS_WIDE_THREADS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or((threads / 2).clamp(1, 8));
        (n > 1)
            .then(|| {
                rayon::ThreadPoolBuilder::new()
                    .num_threads(n)
                    .thread_name(|i| format!("physics wide {i}"))
                    .build()
                    .ok()
                    .map(Arc::new)
            })
            .flatten()
    })
    .as_ref()
}

/// A one-thread pool for a region stepping on its own: Rapier's parallel passes then run in
/// line, sharing nothing with other regions. On physics's own threads ([`region_pool`]) its
/// one thread is the calling thread itself (rayon's `use_current_thread`), so Rapier's
/// `install` runs the step right there: a pool of its own thread handed every substep over and
/// back, and on a busy machine waking it cost more than the step (2.2 ms of a substep's
/// Rapier part against 0.7 ms of Rapier's own work, VM loops, round 11). Other threads (the
/// schedule's, which run other modules' rayon work too and must stay out of a physics pool)
/// get a thread of their own, as before.
fn lane() -> Arc<rayon::ThreadPool> {
    thread_local! {
        static LANE: Arc<rayon::ThreadPool> = Arc::new(
            std::thread::current()
                .name()
                .is_some_and(|n| n.starts_with(REGION_THREADS))
                .then(|| {
                    rayon::ThreadPoolBuilder::new()
                        .num_threads(1)
                        .use_current_thread()
                        .build()
                        .ok()
                })
                .flatten()
                .unwrap_or_else(|| {
                    rayon::ThreadPoolBuilder::new()
                        .num_threads(1)
                        .thread_name(|_| "physics lane".into())
                        .build()
                        .expect("a one-thread pool")
                }),
        );
    }
    LANE.with(Arc::clone)
}

/// Give each region the pool its Rapier step runs on: the one with the most awake bodies (when
/// it has [`WIDE_MIN_AWAKE`]) gets [`wide_pool`], the rest their own [`lane`]s.
fn assign_pools(jobs: &mut [Job]) {
    let wide = jobs
        .iter()
        .enumerate()
        .map(|(i, j)| (i, j.0.world.islands.num_active_bodies()))
        .filter(|&(_, n)| n >= WIDE_MIN_AWAKE)
        .max_by_key(|&(_, n)| n)
        .map(|(i, _)| i);
    for (i, j) in jobs.iter_mut().enumerate() {
        j.0.wide = Some(i) == wide && wide_pool().is_some();
    }
}

/// Run the regions' substep `jobs` side by side on [`region_pool`] and the calling thread
/// ([`spread`]; in place when there is one, or a single thread); the results come back in the
/// jobs' order.
fn run_substeps(mut jobs: Vec<Job>, shared: &SubstepShared) -> Vec<SubstepOut> {
    assign_pools(&mut jobs);
    match region_pool() {
        Some(pool) if jobs.len() > 1 => {
            let n = jobs.len();
            let jobs: Vec<parking_lot::Mutex<Option<Job>>> = jobs
                .into_iter()
                .map(|j| parking_lot::Mutex::new(Some(j)))
                .collect();
            spread(pool, n, n - 1, |i| {
                let (r, p, pending) = jobs[i].lock().take().expect("each job runs once");
                substep(r, p, pending, shared)
            })
        }
        _ => jobs
            .into_iter()
            .map(|(r, p, pending)| substep(r, p, pending, shared))
            .collect(),
    }
}

/// Place the static shapes built off the frame that are ready, finish on the spot those that
/// waited too long, and hold what is near the others until they are there
/// ([`crate::shape_jobs`]). Returns how many were placed, the time (ms) spent waiting for or
/// finishing jobs, and the whole time (ms).
fn place_pending_statics(view: &SyncView, sim: &mut Simulation) -> (usize, f64, f64) {
    if sim.pending_statics.is_empty() && sim.held_for_shapes.is_empty() {
        return (0, 0.0, 0.0);
    }
    let started = Instant::now();
    let mut waited = std::time::Duration::ZERO;
    let looked = crate::report::Piece::start("sync: queued statics looked over");
    let movers = crate::shape_jobs::movers(sim);
    let mut ready: Vec<(Entity, Option<SharedShape>, bool)> = Vec::new();
    let mut hold: Vec<Entity> = Vec::new();
    // Where the regions are, for the copies each static will make (`place_static`).
    let (anchors, reach): (Vec<DVec3>, f64) = (
        sim.live_regions().map(|(_, r)| r.anchor).collect(),
        sim.static_reach(),
    );
    let copies_of = |lo: DVec3, hi: DVec3| {
        let (center, radius) = ((lo + hi) * 0.5, (hi - lo).length() * 0.5);
        anchors
            .iter()
            .filter(|a| a.distance(center) <= radius + reach)
            .count()
            .max(1)
    };
    let Simulation {
        pending_statics,
        colliders,
        ..
    } = sim;
    // Built ones taken this step: past [`COPIES_PER_STEP`] the rest wait their turn (still
    // counted ready, not waiting), unless something moving is near them.
    let mut copies = 0usize;
    for (e, p) in pending_statics.iter_mut() {
        if copies >= COPIES_PER_STEP && p.job.done() && !movers.iter().any(|m| m.near(p.lo, p.hi)) {
            continue;
        }
        p.waited += 1;
        if let Some(shape) = p.job.poll() {
            ready.push((*e, shape, false));
            copies += copies_of(p.lo, p.hi);
            continue;
        }
        let close: Vec<Entity> = movers
            .iter()
            .filter(|m| m.near(p.lo, p.hi))
            .map(|m| m.entity)
            .collect();
        let mut waits = false;
        if !close.is_empty() {
            p.job.hurry();
            // (An older shape of it stands in: nothing waits.)
            if colliders.get(e).is_some_and(|c| c.body.is_none()) {
                p.replacing = true;
            } else {
                p.held += 1;
                waits = true;
            }
        }
        // (An old shape standing in waits on a while for a shape thread building the new.)
        let replaced = p.replacing
            && p.waited >= crate::shape_jobs::MAX_REPLACE_STEPS
            && (p.waited > crate::shape_jobs::MAX_HOLD_STEPS || !p.job.building());
        if replaced
            || p.waited >= crate::shape_jobs::MAX_WAIT_STEPS
            || p.held > crate::shape_jobs::MAX_HOLD_STEPS
        {
            let t = Instant::now();
            ready.push((*e, p.job.finish(), true));
            let took = t.elapsed();
            waited += took;
            if took.as_secs_f64() > 0.002 && crate::report::wanted() {
                engine_core::log::info!(
                    "physics: waited {:.1} ms for the shape of {e} ({})",
                    took.as_secs_f64() * 1000.0,
                    if replaced {
                        "its old shape stood in long enough"
                    } else if p.held > crate::shape_jobs::MAX_HOLD_STEPS {
                        "it held something long enough"
                    } else {
                        "queued long enough"
                    }
                );
            }
        } else if waits {
            hold.extend(close);
        }
    }
    // Held from now on: how each was moving, given back when it goes on.
    let mut held: EntityHashMap<(Vec3, Vec3)> = EntityHashMap::default();
    for e in hold {
        let velocity = sim.held_for_shapes.get(&e).copied().or_else(|| {
            let b = sim.bodies.get(&e)?;
            let rb = sim.region(b.region).world.bodies.get(b.handle)?;
            Some((rb.linvel(), rb.angvel()))
        });
        held.insert(e, velocity.unwrap_or_default());
    }
    // What was held near a static now placed (or one it moved away from) goes on.
    let let_go: Vec<(Entity, (Vec3, Vec3))> = sim
        .held_for_shapes
        .iter()
        .filter(|(e, _)| !held.contains_key(*e))
        .map(|(e, v)| (*e, *v))
        .collect();
    if crate::report::wanted() && !held.is_empty() {
        crate::report::count("bodies held for a static shape being built", held.len());
    }
    sim.held_for_shapes = held;
    for (e, velocity) in let_go {
        sim.wake(e, velocity);
    }
    drop(looked);
    ready.sort_by_key(|r| r.0);
    let placing = crate::report::Piece::start("sync: queued statics placed");
    let placing_started = Instant::now();
    let copies_before: usize = sim.live_regions().map(|(_, r)| r.statics.len()).sum();
    let (mut placed, mut finished) = (0usize, 0usize);
    for (e, shape, forced) in ready {
        let Some(p) = sim.pending_statics.remove(&e) else {
            continue;
        };
        let Some(pose) = world_pose(view, e) else {
            continue;
        };
        // Rescaled while it was built: build it again at the new scale.
        let shape = if pose.scale == p.scale {
            shape
        } else {
            view.colliders
                .get(e)
                .ok()
                .and_then(|c| convert::shape_cached(&c.shape, pose.scale))
        };
        let Some(shape) = shape else {
            engine_core::log::warn!(
                "physics: collider on {e} has a shape that can't be built; skipped"
            );
            continue;
        };
        let found = owning_body(view, e);
        match found.filter(|(b, k)| *k != BodyKind::Static && sim.bodies.contains_key(b)) {
            Some((body, _)) => {
                let body_pose = world_pose(view, body).unwrap_or_default();
                let inv = body_pose.rotation.inverse();
                let local = Pose::from_parts(
                    inv * (pose.translation - body_pose.translation).as_vec3(),
                    inv * pose.rotation,
                );
                let (f, r) = sim.materials.get(p.desc.surface);
                sim.attach_collider(e, body, &p.desc, shape, local, f, r);
            }
            None => sim.add_static(
                e,
                found.map(|(b, _)| b),
                &p.desc,
                shape,
                (pose.translation, pose.rotation),
            ),
        }
        placed += 1;
        finished += usize::from(forced);
    }
    drop(placing);
    let placing_ms = placing_started.elapsed().as_secs_f64() * 1000.0;
    if placing_ms > 3.0 && crate::report::wanted() {
        engine_core::log::info!(
            "physics: placing {placed} queued statics took {placing_ms:.1} ms ({} copies into \
             {} regions)",
            sim.live_regions()
                .map(|(_, r)| r.statics.len())
                .sum::<usize>()
                - copies_before,
            sim.live_regions().count()
        );
    }
    if crate::report::wanted() {
        if placed > 0 {
            crate::report::count("static shapes placed from off the frame", placed);
        }
        if finished > 0 {
            crate::report::count("static shapes finished on the spot", finished);
        }
    }
    (
        placed,
        waited.as_secs_f64() * 1000.0,
        started.elapsed().as_secs_f64() * 1000.0,
    )
}

/// The Rapier shapes of `wanted`'s colliders. A tile of terrain or a big scenery mesh takes a
/// few milliseconds to build (its BVH, or a convex hull), and a batch arriving together (a zone
/// streaming in) took 10-40 ms of one sync on 4 cores; batches with some size spread over
/// [`region_pool`], whose tasks never wait on anything, so the simulation's lock held here is
/// safe (AGENTS.md: no pool scope that may run another module's work under a lock).
fn build_shapes(wanted: &[(Entity, &Collider, Transform)]) -> Vec<Option<SharedShape>> {
    let build = |(_, desc, pose): &(Entity, &Collider, Transform)| {
        convert::shape_cached(&desc.shape, pose.scale)
    };
    // Points across the batch: a box or a capsule is next to nothing to build.
    let weight: usize = wanted.iter().map(|w| shape_points(&w.1.shape)).sum();
    match region_pool() {
        Some(pool) if wanted.len() > 1 && weight >= BUILD_SPREAD_POINTS => {
            spread(pool, wanted.len(), pool.thread_num(), |i| build(&wanted[i]))
        }
        _ => wanted.iter().map(build).collect(),
    }
}

/// Vertices a collider's shape is built from (0 for primitives).
fn shape_points(shape: &engine_world::physics::ColliderShape) -> usize {
    use engine_world::physics::ColliderShape as S;
    match shape {
        S::TriMesh { vertices, .. } => vertices.len(),
        S::ConvexHull { points } => points.len(),
        S::Heightfield { heights, .. } => heights.len(),
        S::Compound(parts) => parts.iter().map(|(_, _, s)| shape_points(s)).sum(),
        _ => 0,
    }
}

/// `work(0..n)`, results in order, shared out one index at a time between the calling thread
/// and up to `helpers` tasks on `pool`. The caller works too, so when the pool's threads are
/// slow to start (a zone loading on every core) it does it all itself and waits only for the
/// items a helper already took: an even split waited for the slowest thread instead, 43-55 ms
/// for a batch the caller alone builds in 2-9 ms (VM loops, round 10). The same work-sharing
/// as Rayon's `join`, where the caller runs one half itself.
fn spread<R: Send>(
    pool: &TaskPool,
    n: usize,
    helpers: usize,
    work: impl Fn(usize) -> R + Sync,
) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let out: Vec<parking_lot::Mutex<Option<R>>> =
        (0..n).map(|_| parking_lot::Mutex::new(None)).collect();
    let take = || {
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= n {
                break;
            }
            let r = work(i);
            *out[i].lock() = Some(r);
        }
    };
    let take = &take;
    pool.scope(|scope| {
        for _ in 0..helpers.min(n.saturating_sub(1)) {
            scope.spawn(async move { take() });
        }
        take();
    });
    out.into_iter()
        .map(|r| r.into_inner().expect("every index was worked"))
        .collect()
}

/// Light static colliders (not [`crate::shape_jobs::heavy`]) one sync builds and places on
/// the spot, and their points at most; the rest are built on the shape threads and placed
/// [`COPIES_PER_STEP`] a step, unless something moving is near them. A zone streaming in
/// brought 300-900 small statics in one sync, each copied into every region within reach:
/// 10-31 ms of a step on the VM loops (round 20).
const INLINE_STATICS: usize = 128;
const INLINE_POINTS: usize = 4096;
/// Region copies of built statics placed from the queue a step ([`place_pending_statics`]),
/// counted before they are made; those with something moving near them are placed anyway.
/// Copies are what placing costs (a static goes into every region within reach, 1-17 of them
/// on the loops): about 4 us each on the VM, so 106 statics of 1664 copies took 6.5 ms of CPU
/// where 128 of 991 took 3.4 ms (round 20). 640 is about 2.5 ms.
const COPIES_PER_STEP: usize = 640;

/// Points a batch of new shapes must hold before [`build_shapes`] spreads it over threads.
const BUILD_SPREAD_POINTS: usize = 4096;

/// Remove joints whose constraint force went over their `break_force`, or whose constraint
/// torque went over their [`crate::BreakTorque`] (as PhysX's and Unity's joints break on
/// either).
fn break_joints(sim: &mut Simulation, rid: RegionId, sub_dt: f32) {
    if sub_dt <= 0.0 {
        return;
    }
    let candidates: Vec<(Entity, ImpulseJointHandle, f32, f32, bool)> = sim
        .joints
        .iter()
        .filter_map(|(e, j)| {
            let (r, h) = j.created?;
            if r != rid || !j.breakable() {
                return None;
            }
            let force = j.desc.break_force.unwrap_or(f32::INFINITY);
            let torque = j.break_torque.unwrap_or(f32::INFINITY);
            Some((*e, h.impulse()?, force, torque, j.yields()))
        })
        .collect();
    // (The iterations the region last stepped with: fewer under load, `crate::budget`.)
    let iterations = sim
        .region(rid)
        .world
        .integration_parameters
        .num_solver_iterations
        .clamp(1, 64) as f32;
    for (e, h, force_limit, torque_limit, yields) in candidates {
        let region = sim.region_mut(rid);
        let Some(joint) = region.world.impulse_joints.get(h) else {
            continue;
        };
        // Joint impulses are per solver iteration (each iteration is a small substep). A
        // yielding joint's are its motors' (`convert::yielding`), each capped at its limit: it
        // breaks when one runs at (nearly) its cap.
        let i = joint.impulses;
        let m = &joint.data.motors;
        let per_second = iterations / sub_dt;
        let axis = |k: usize| (i[k] + m[k].impulse) * per_second;
        let force = Vec3::new(axis(0), axis(1), axis(2));
        let torque = Vec3::new(axis(3), axis(4), axis(5));
        let (force, torque) = if yields {
            // At the cap on one axis is a yield, whatever the others carry.
            (
                force.abs().max_element() / 0.98,
                torque.abs().max_element() / 0.98,
            )
        } else {
            (force.length(), torque.length())
        };
        if force > force_limit || torque > torque_limit {
            let region = sim.region_mut(rid);
            region.world.impulse_joints.remove(h, true);
            sim.joints.get_mut(&e).unwrap().created = None;
            sim.broken_joints.push(e);
        }
    }
}

/// Positions and velocities of bodies that moved this step.
fn collect_writes(sim: &mut Simulation) {
    let mut writes = std::mem::take(&mut sim.writes);
    writes.clear();
    // Only bodies that can have moved: each region's awake ones, those awake at the last
    // write back and new ones (`Simulation::write_next`). A sleeping body written asleep
    // stays where it was written; walking all of them was most of the write back with
    // thousands asleep (Jolt and PhysX hand back their active bodies alone).
    let mut looked = engine_core::ecs::entity::EntityHashSet::default();
    let mut candidates = std::mem::take(&mut sim.write_next);
    for (_, r) in sim.live_regions() {
        let w = &r.world;
        candidates.extend(
            w.islands
                .active_bodies()
                .filter_map(|h| w.bodies.get(h))
                .map(|rb| crate::convert::entity_of(rb.user_data)),
        );
    }
    let mut awake_now = Vec::new();
    for e in candidates {
        if !looked.insert(e) {
            continue;
        }
        let Some(b) = sim.bodies.get_mut(&e) else {
            continue;
        };
        let e = &e;
        let Some(Some(region)) = sim.regions.get(b.region as usize) else {
            continue;
        };
        let Some(rb) = region.world.bodies.get(b.handle) else {
            continue;
        };
        if b.kind == BodyKind::Kinematic && !b.kinematic_by_velocity {
            continue;
        }
        let sleeping = rb.is_sleeping();
        if sleeping && b.was_sleeping && b.written.is_some() {
            continue;
        }
        // A resting region didn't step: its bodies are where they were written.
        if region.tier >= crate::lod::REST && b.written.is_some() {
            continue;
        }
        b.was_sleeping = sleeping;
        if !sleeping {
            awake_now.push(*e);
        }
        let p = rb.position();
        let velocity = if b.kind == BodyKind::Kinematic {
            b.written_velocity.unwrap_or_default()
        } else if sleeping {
            Velocity::default()
        } else {
            Velocity {
                linear: rb.linvel(),
                angular: rb.angvel(),
            }
        };
        // A half-rate region sitting this frame out: draw its bodies moving on.
        let ahead = region.owed_secs;
        let (translation, rotation) = if ahead > 0.0 && !sleeping {
            (
                p.translation + velocity.linear * ahead,
                (Quat::from_scaled_axis(velocity.angular * ahead) * p.rotation).normalize(),
            )
        } else {
            (p.translation, p.rotation)
        };
        writes.push(BodyWrite {
            entity: *e,
            translation: region.global(translation),
            rotation,
            velocity,
            asleep: sleeping,
        });
    }
    sim.write_next = awake_now;
    sim.writes = writes;
}

/// The moments of inertia about the body's own axes (the diagonal of its inertia tensor in
/// body space), as `MassProperties::inertia` reports them: Rapier keeps principal moments in a
/// frame of their own, sorted by size.
fn body_axis_inertia(m: &rapier3d::dynamics::MassProperties) -> Vec3 {
    let r = Mat3::from_quat(m.principal_inertia_local_frame);
    let p = m.principal_inertia();
    Vec3::new(
        (r.row(0) * r.row(0)).dot(p),
        (r.row(1) * r.row(1)).dot(p),
        (r.row(2) * r.row(2)).dot(p),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use engine_core::prelude::*;
    use engine_core::time::TimeSource;

    /// Two systems that each wait to see the other running: they meet only if they overlap.
    #[derive(Resource, Default)]
    pub(crate) struct Beside {
        pub simulating: AtomicBool,
        pub during: AtomicBool,
        met: AtomicUsize,
    }

    impl Beside {
        pub(crate) fn meet(&self, mine: &AtomicBool, theirs: &AtomicBool) {
            mine.store(true, Ordering::SeqCst);
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                if theirs.load(Ordering::SeqCst) {
                    self.met.fetch_add(1, Ordering::SeqCst);
                    return;
                }
                std::hint::spin_loop();
            }
        }
    }

    /// Rapier's part of the step runs beside `SimSet::DuringPhysics` (fire, smoke and cloth
    /// fields step there), not alone.
    #[test]
    fn the_simulation_steps_beside_during_physics() {
        fn during(probe: Res<Beside>) {
            probe.meet(&probe.during, &probe.simulating);
        }
        let mut app = App::new();
        app.add_plugins(engine_world::WorldPlugin);
        app.add_plugins(crate::PhysicsPlugin);
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.world.resource_mut::<FixedTime>().set_hz(60.0);
        app.init_resource::<Beside>();
        app.add_systems(FixedUpdate, during.in_set(SimSet::DuringPhysics));
        app.world.run_schedule(FixedUpdate);
        let met = app.world.resource::<Beside>().met.load(Ordering::SeqCst);
        assert_eq!(met, 2, "the simulation ran alone");
    }

    /// Where gameplay sees a body at each fixed step.
    #[derive(Resource, Default)]
    struct Track(Vec<(Entity, Vec<DVec3>)>);

    fn track(mut seen: ResMut<Track>, q: Query<&Transform>) {
        for (e, path) in &mut seen.0 {
            path.push(q.get(*e).unwrap().translation);
        }
    }

    /// A tumbling pile, frames at 120 Hz and the fixed step at 60, with Rapier's step inside
    /// the fixed step or beside the frame.
    fn pile(overlap: bool, frame_hz: f64) -> (App, Vec<Entity>) {
        use engine_world::physics::{Collider, RigidBody, Velocity};
        let mut app = App::new();
        app.add_plugins(engine_world::WorldPlugin);
        app.add_plugins(crate::PhysicsPlugin);
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / frame_hz,
            });
        app.world.resource_mut::<FixedTime>().set_hz(60.0);
        {
            let mut settings = app.world.resource_mut::<crate::PhysicsSettings>();
            settings.overlap_frame = overlap;
            // (These scenes step in microseconds: keep them beside the frame.)
            settings.overlap_min_ms = 0.0;
        }
        app.world.spawn((
            Transform::from_translation(DVec3::NEG_Y * 0.5),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(20.0, 0.5, 20.0)),
        ));
        let mut bodies = Vec::new();
        for i in 0..12 {
            let at = DVec3::new(
                (i % 3) as f64 * 0.45,
                0.6 + i as f64 * 0.7,
                (i % 2) as f64 * 0.3,
            );
            let rot = Quat::from_rotation_z(i as f32 * 0.4);
            bodies.push(
                app.world
                    .spawn((
                        Transform::from_translation(at).with_rotation(rot),
                        RigidBody::dynamic(),
                        Collider::cuboid(Vec3::splat(0.2)),
                        Velocity {
                            linear: Vec3::new(1.5, 0.0, -0.5),
                            angular: Vec3::new(0.0, 2.0, 1.0),
                        },
                    ))
                    .id(),
            );
        }
        app.insert_resource(Track(bodies.iter().map(|e| (*e, Vec::new())).collect()));
        app.add_systems(FixedUpdate, track.in_set(SimSet::Gameplay));
        (app, bodies)
    }

    /// With `overlap_frame`, Rapier's step runs on its own thread after the frame's own
    /// work, and gameplay in the fixed step sees the same bodies, step for step, as when it
    /// runs inside the fixed step: at 120 frames a second, and at 30 with two steps a frame.
    /// Asleep, bodies stop being drawn between steps.
    #[test]
    fn the_step_beside_the_frame_moves_bodies_as_the_step_inside_it() {
        beside_matches_inside(120.0, 480);
        beside_matches_inside(30.0, 120);
    }

    /// Bodies fall and tumble the same at 60 frames a second (one step a frame) as at 20
    /// (three steps a frame), with the step beside the frame and inside it: no step advances
    /// the world by the frame's time or twice.
    #[test]
    fn three_steps_a_frame_move_bodies_as_one_step_a_frame() {
        let run = |overlap: bool, frame_hz: f64, frames: usize| {
            let (mut app, _) = pile(overlap, frame_hz);
            app.world
                .resource_mut::<crate::PhysicsSettings>()
                .overlap_min_ms = 0.0;
            for _ in 0..frames {
                app.update();
            }
            std::mem::take(&mut app.world.resource_mut::<Track>().0)
        };
        let one = run(false, 60.0, 120);
        for (overlap, label) in [(false, "inside"), (true, "beside")] {
            let three = run(overlap, 20.0, 40);
            let steps = one[0].1.len().min(three[0].1.len());
            assert!(steps >= 110, "{steps} fixed steps");
            assert!(
                one[0].1.len().abs_diff(three[0].1.len()) <= 3,
                "{} steps at 60 Hz, {} at 20 Hz ({label})",
                one[0].1.len(),
                three[0].1.len()
            );
            for ((_, pa), (_, pb)) in one.iter().zip(&three) {
                for k in 0..steps {
                    assert!(
                        pa[k].distance(pb[k]) < 1e-3,
                        "step {k} ({label}): {} at one step a frame, {} at three",
                        pa[k],
                        pb[k]
                    );
                }
            }
        }
    }

    /// With `overlap_frame` but steps quicker than `overlap_min_ms`, no step goes to a
    /// thread, and gameplay sees the bodies just as with the step inside the fixed step.
    #[test]
    fn a_step_quicker_than_its_thread_hand_off_runs_inside() {
        let (mut inside, _) = pile(false, 120.0);
        let (mut quick, _) = pile(true, 120.0);
        quick
            .world
            .resource_mut::<crate::PhysicsSettings>()
            .overlap_min_ms = 1000.0;
        for _ in 0..240 {
            inside.update();
            quick.update();
            assert!(quick.world.resource::<super::InFlight>().0.is_none());
        }
        let a = &inside.world.resource::<Track>().0;
        let b = &quick.world.resource::<Track>().0;
        assert!(a[0].1.len() >= 100, "{} fixed steps", a[0].1.len());
        assert_eq!(a[0].1.len(), b[0].1.len());
        for ((_, pa), (_, pb)) in a.iter().zip(b) {
            for (k, (p, q)) in pa.iter().zip(pb).enumerate() {
                assert!(p.distance(*q) < 1e-3, "step {k}: {p} inside, {q} quick");
            }
        }
    }

    fn beside_matches_inside(frame_hz: f64, frames: usize) {
        let (mut inside, bodies) = pile(false, frame_hz);
        let (mut beside, _) = pile(true, frame_hz);
        let mut kicked = 0;
        for _ in 0..frames {
            inside.update();
            beside.update();
            kicked += beside.world.resource::<super::InFlight>().0.is_some() as usize;
            assert!(inside.world.resource::<super::InFlight>().0.is_none());
        }
        assert!(
            kicked >= frames / 2 - 10,
            "the step ran beside {kicked} frames of {frames}"
        );
        // Drawn from where the last step left the bodies, also after two steps in a frame.
        for e in &bodies {
            if let (Some(i), Some(t)) = (
                beside.world.get::<TransformInterpolation>(*e),
                inside.world.get::<TransformInterpolation>(*e),
            ) {
                assert_eq!(i.previous.is_some(), t.previous.is_some());
            }
        }
        let a = &inside.world.resource::<Track>().0;
        let b = &beside.world.resource::<Track>().0;
        let steps = a[0].1.len();
        assert!(steps >= 230, "{steps} fixed steps");
        assert_eq!(steps, b[0].1.len());
        let mut moved = 0.0f64;
        for ((_, pa), (_, pb)) in a.iter().zip(b) {
            for (k, (p, q)) in pa.iter().zip(pb).enumerate() {
                assert!(p.distance(*q) < 1e-3, "step {k}: {p} inside, {q} beside");
            }
            moved += pa[0].distance(*pa.last().unwrap());
        }
        assert!(moved > 3.0, "the pile hardly moved ({moved} m)");
        // Settled by now: asleep, they are drawn where they are written.
        for e in &bodies {
            assert!(
                beside.world.get::<TransformInterpolation>(*e).is_none(),
                "an asleep body is still interpolated"
            );
        }
    }
}
