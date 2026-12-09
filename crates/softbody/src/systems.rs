//! The plugin's systems: build bodies from their specs, gather colliders, react to world
//! events, step every body (in parallel) and send the results back to the world.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

use bevy_ecs::change_detection::Tick;
use bevy_ecs::system::SystemChangeTick;
use engine_core::ecs::entity::{EntityHashMap, EntityHashSet};
use engine_core::prelude::*;
use engine_core::time::FixedTime;
use engine_world::animation::SkeletonPose;
use engine_world::physics::{
    ApplyImpulse, BodyKind, CharacterController, CharacterState, Collider, ColliderShape,
    MassProperties, RigidBody,
};
use engine_world::{
    ContactKind, Env, FocusPoints, GroundContact, IgniteRequest, NoiseEvent, ProjectileTrace,
    Scalability, SimulationRange, SmokeEmission, SurfaceId, SurfaceMaterials, SurfaceMoved,
    WaterDisturbance, WorldImpulse, WorldShift,
};

use crate::body::{FrameSource, SoftBodySim, SoftKind};
use crate::character::BoneColliders;
use crate::collide::{LocalCollider, LocalShape};
use crate::field::{BAKE_REACH, FieldCache};
use crate::rope::{BridgePlank, SoftLoad};
use crate::settings::SoftBodyConfig;
use crate::solver::{ColliderImpulse, Sim, WaterSurface};
use crate::{
    Cloth, HairEmitter, HairGroom, Rope, RopeBridge, SoftVolume, cloth, hair, rope, sway, volume,
};

/// A frame turning further than this in one step (radians) has been teleported, not turned.
const TELEPORT_TURN: f32 = 0.8;

/// A spec that couldn't be built, and why. Removed (and the build retried) when the spec
/// changes.
#[derive(Component, Debug, Clone)]
pub struct SoftBodyFailed(pub String);

/// Results of the last step, sent to the world by [`emit_outputs`].
#[derive(Debug, Clone, Default)]
pub struct StepOutput {
    /// Reaction impulses on the rigid bodies of the colliders it touched (body, linear and
    /// angular about its center of mass), worked out against the colliders it stepped
    /// with: a body stepped beside the physics step used the last step's.
    pub impulses: Vec<(Entity, Vec3, Vec3)>,
    /// Reaction impulses on entities that rope ends are tied to (entity, impulse, frame
    /// position).
    pub pulls: Vec<(Entity, ColliderImpulse, DVec3)>,
    pub smoke: Vec<DVec3>,
    /// Landing speed, point and the ground's surface there (when known).
    pub impact: Option<(f32, DVec3, Option<SurfaceId>)>,
    /// Where it pushed the water's surface this step: point on the surface, velocity
    /// relative to the water, radius and mass (for `WaterDisturbance`).
    pub water: Vec<(DVec3, Vec3, f32, f32)>,
}

/// A collider as every soft body sees it this step.
#[derive(Debug, Clone)]
pub struct WorldCollider {
    pub shape: LocalShape,
    pub pos: DVec3,
    pub rot: Quat,
    pub prev_pos: DVec3,
    pub prev_rot: Quat,
    pub friction: f32,
    /// Collider entity (for ignore lists).
    pub entity: Entity,
    /// Rigid body to push back, when dynamic.
    pub body: Option<Entity>,
    /// That body's center of mass.
    pub com: DVec3,
}

impl WorldCollider {
    fn bound(&self) -> f64 {
        self.shape.bounding_radius() as f64 + (self.pos - self.prev_pos).length()
    }
}

/// Every collider soft bodies can touch this step, plus last step's poses.
#[derive(Resource, Default)]
pub struct ColliderWorld {
    pub list: Vec<WorldCollider>,
    prev: HashMap<(Entity, u32), (DVec3, Quat)>,
    seen: HashMap<(Entity, u32), (DVec3, Quat)>,
    /// Mesh and height-grid colliders baked for the solver.
    pub fields: FieldCache,
    /// Meshes near a soft body still being baked (world center, radius): a body they can
    /// reach waits for them rather than fall through them meanwhile.
    pub baking: Vec<(DVec3, f64)>,
}

impl ColliderWorld {
    fn push(&mut self, key: (Entity, u32), mut c: WorldCollider) {
        let (pp, pr) = self.prev.get(&key).copied().unwrap_or((c.pos, c.rot));
        // A teleport (more than 10 m in a step) doesn't sweep.
        if (pp - c.pos).length() < 10.0 {
            c.prev_pos = pp;
            c.prev_rot = pr;
        } else {
            c.prev_pos = c.pos;
            c.prev_rot = c.rot;
        }
        self.seen.insert(key, (c.pos, c.rot));
        self.list.push(c);
    }
}

/// One thread's share of a side-by-side gather, handed over when the thread is done.
struct Gathered<'a, T> {
    local: Vec<T>,
    into: &'a std::sync::Mutex<Vec<T>>,
}

impl<T> Drop for Gathered<'_, T> {
    fn drop(&mut self) {
        if !self.local.is_empty() {
            let mut all = self.into.lock().unwrap_or_else(|e| e.into_inner());
            all.append(&mut self.local);
        }
    }
}

/// Loads standing on bridges this step: feet position, mass, the entity they stand on.
#[derive(Resource, Default)]
pub struct LoadList(pub Vec<(DVec3, f32, Option<Entity>)>);

/// World transform from `Transform`s, fresh this step even before propagation: a root's own,
/// a child's composed onto its parent's (so cloth on a boat's mast keeps up with the boat
/// physics just moved). Falls back to `GlobalTransform` past a few levels.
fn world_transform(
    e: Entity,
    q: &Query<(&GlobalTransform, Option<&Transform>, Option<&ChildOf>)>,
) -> Option<GlobalTransform> {
    fresh_transform(e, q, 0)
}

fn fresh_transform(
    e: Entity,
    q: &Query<(&GlobalTransform, Option<&Transform>, Option<&ChildOf>)>,
    depth: u32,
) -> Option<GlobalTransform> {
    let (g, t, parent) = q.get(e).ok()?;
    Some(match (t, parent) {
        (Some(t), None) => GlobalTransform::from(*t),
        (Some(t), Some(parent)) if depth < 6 => fresh_transform(parent.0, q, depth + 1)
            .map(|p| p.mul_transform(t))
            .unwrap_or(*g),
        _ => *g,
    })
}

/// The dynamic rigid body that carries `e`: `e` itself or its nearest ancestor with one.
fn find_carrier(e: Entity, parents: &Query<&ChildOf>, rigid: &Query<&RigidBody>) -> Option<Entity> {
    let mut cursor = Some(e);
    for _ in 0..8 {
        let c = cursor?;
        if let Ok(rb) = rigid.get(c) {
            return (rb.kind == BodyKind::Dynamic).then_some(c);
        }
        cursor = parents.get(c).ok().map(|p| p.0);
    }
    None
}

/// The solver's shapes for a physics collider shape, posed in the collider's space. `grid`
/// answers meshes and height grids (with the part's scale, offset and rotation), or `None`
/// while they aren't baked.
fn convert_shape(
    shape: &ColliderShape,
    scale: Vec3,
    offset: Vec3,
    rot: Quat,
    out: &mut Vec<(LocalShape, Vec3, Quat)>,
    grid: &mut dyn FnMut(&ColliderShape, Vec3, Vec3, Quat) -> Option<LocalShape>,
) {
    let s = scale.abs();
    match shape {
        ColliderShape::Sphere { radius } => {
            out.push((
                LocalShape::Sphere {
                    radius: radius * s.max_element(),
                },
                offset,
                rot,
            ));
        }
        ColliderShape::Cuboid { half_extents } => {
            out.push((
                LocalShape::Cuboid {
                    half: *half_extents * s,
                },
                offset,
                rot,
            ));
        }
        ColliderShape::Capsule {
            radius,
            half_height,
        } => out.push((
            LocalShape::Capsule {
                half_height: half_height * s.y,
                radius: radius * s.x.max(s.z),
            },
            offset,
            rot,
        )),
        ColliderShape::Cylinder {
            radius,
            half_height,
        } => out.push((
            LocalShape::Cylinder {
                half_height: half_height * s.y,
                radius: radius * s.x.max(s.z),
            },
            offset,
            rot,
        )),
        ColliderShape::ConvexHull { points } => {
            if points.is_empty() {
                return;
            }
            let aabb = Aabb::from_points(points.iter().map(|p| *p * s));
            out.push((
                LocalShape::Cuboid {
                    half: aabb.half_extents(),
                },
                offset + rot * aabb.center(),
                rot,
            ));
        }
        ColliderShape::Compound(parts) => {
            for (o, r, part) in parts {
                convert_shape(part, scale, offset + rot * (*o * s), rot * *r, out, grid);
            }
        }
        ColliderShape::TriMesh { .. } | ColliderShape::Heightfield { .. } => {
            if let Some(g) = grid(shape, scale, offset, rot) {
                out.push((g, offset, rot));
            }
        }
    }
}

/// How far a collider's shape reaches from its origin (unscaled), m.
fn shape_reach(shape: &ColliderShape) -> f32 {
    let farthest = |points: &mut dyn Iterator<Item = Vec3>| {
        points
            .map(|p| p.length_squared())
            .fold(0.0f32, f32::max)
            .sqrt()
    };
    match shape {
        ColliderShape::Sphere { radius } => *radius,
        ColliderShape::Cuboid { half_extents } => half_extents.length(),
        ColliderShape::Capsule {
            radius,
            half_height,
        }
        | ColliderShape::Cylinder {
            radius,
            half_height,
        } => radius + half_height,
        ColliderShape::ConvexHull { points } => farthest(&mut points.iter().copied()),
        ColliderShape::TriMesh { vertices, .. } => farthest(&mut vertices.iter().copied()),
        ColliderShape::Heightfield { heights, size, .. } => {
            let tall = heights.iter().fold(0.0f32, |m, h| m.max(h.abs()));
            Vec3::new(size[0] * 0.5, tall, size[1] * 0.5).length()
        }
        ColliderShape::Compound(parts) => parts
            .iter()
            .map(|(o, _, part)| o.length() + shape_reach(part))
            .fold(0.0, f32::max),
    }
}

/// Colliders are gathered for bodies that may wake within this many meters of the focus
/// moving: a body stepped beside the physics step uses the colliders gathered the step
/// before, so it has them on the step it wakes.
const WAKE_MARGIN: f64 = 5.0;
/// How far a collider can have moved since last frame's transform, m (a car at 300 km/h
/// moves 1.4 m a frame at 60 Hz).
const STALE_SLACK: f64 = 2.0;
/// How far a skeleton's bone colliders reach from its origin, m (a horse with a rider, a
/// raised arm).
const SKELETON_REACH: f64 = 4.0;

/// Collect physics colliders (meshes and height grids baked once a soft body comes near),
/// character capsules and bone capsules.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn gather_colliders(
    mut world: ResMut<ColliderWorld>,
    colliders: Query<(Entity, Ref<Collider>, Option<&ChildOf>)>,
    transforms: Query<(&GlobalTransform, Option<&Transform>, Option<&ChildOf>)>,
    rigid: Query<(&RigidBody, Option<&MassProperties>)>,
    characters: Query<(Entity, &CharacterController), Without<BoneColliders>>,
    skinned: Query<(Entity, &BoneColliders, &SkeletonPose)>,
    materials: Res<SurfaceMaterials>,
    bodies: Query<&SoftBodySim>,
    (focus, range, config): (
        Res<FocusPoints>,
        Option<Res<SimulationRange>>,
        Res<SoftBodyConfig>,
    ),
    mut shapes: Local<Vec<(LocalShape, Vec3, Quat)>>,
    mut bone_shapes: Local<Vec<(LocalShape, DVec3, Quat)>>,
    mut reaches: Local<EntityHashMap<f32>>,
    mut shifts: MessageReader<WorldShift>,
) {
    // Re-anchored this frame: last frame's transforms are far off.
    let shifted = shifts.read().count() > 0;
    let world = &mut *world;
    world.list.clear();
    world.seen.clear();
    world.baking.clear();
    // Only colliders that can reach a body that's awake (or wakes this step): resting
    // bodies don't collide, and the rest of the world's colliders aren't converted at all.
    let range = range.map_or_else(SimulationRange::default, |r| *r);
    let near_bodies: Vec<(DVec3, f64)> = bodies
        .iter()
        .filter(|b| !b.frozen || !rests(b, &focus, &range, &config, WAKE_MARGIN))
        .map(|b| (b.center, b.radius as f64 + BAKE_REACH))
        .collect();
    // Their bounds, to pass over the world's far colliders at a glance.
    let (lo, hi) = near_bodies.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), (c, r)| (lo.min(*c - *r), hi.max(*c + *r)),
    );
    let near = |p: DVec3, reach: f64| {
        p.cmpge(lo - reach).all()
            && p.cmple(hi + reach).all()
            && near_bodies
                .iter()
                .any(|(b, body_reach)| (p - *b).length() < reach + body_reach)
    };
    // Most of the world's colliders are far from every awake body: they are passed over side
    // by side, by their reach (kept by entity until the shape changes) around last frame's
    // transform (with room for a frame's motion), before working out where their parents are
    // now. The few near ones go on in entity order, so the list doesn't depend on threads.
    let mut candidates = Vec::new();
    if !near_bodies.is_empty() {
        let found = std::sync::Mutex::new(Vec::new());
        let cached = &*reaches;
        colliders.par_iter().for_each_init(
            || Gathered {
                local: Vec::new(),
                into: &found,
            },
            |g, (entity, collider, _)| {
                if collider.sensor {
                    return;
                }
                let (reach, fresh) = match cached.get(&entity) {
                    Some(r) if !collider.is_changed() => (*r, false),
                    _ => (shape_reach(&collider.shape), true),
                };
                let near_last = transforms.get(entity).is_ok_and(|(last, ..)| {
                    shifted
                        || near(
                            last.translation(),
                            reach as f64 * last.scale().max_element() as f64 + STALE_SLACK,
                        )
                });
                if near_last || fresh {
                    g.local.push((entity, reach, fresh, near_last));
                }
            },
        );
        candidates = found.into_inner().unwrap_or_else(|e| e.into_inner());
        candidates.sort_unstable_by_key(|c| c.0);
    }
    for &(entity, reach, fresh, _) in &candidates {
        if fresh {
            reaches.insert(entity, reach);
        }
    }
    // Despawned colliders' reaches go once they are most of the map.
    if reaches.len() > 2 * colliders.iter().len() + 1024 {
        reaches.retain(|e, _| colliders.contains(*e));
    }
    for (entity, reach, _, near_last) in candidates {
        let Ok((entity, collider, parent)) = colliders.get(entity) else {
            continue;
        };
        if !near_last {
            continue;
        }
        let reach = reach as f64;
        let Some(t) = world_transform(entity, &transforms) else {
            continue;
        };
        if !near(t.translation(), reach * t.scale().max_element() as f64) {
            continue;
        }
        // The rigid body this collider belongs to: itself or an ancestor.
        let mut body = None;
        let mut cursor = Some(entity);
        let mut next_parent = parent.map(|p| p.0);
        for _ in 0..4 {
            let Some(e) = cursor else { break };
            if let Ok((rb, mass)) = rigid.get(e) {
                body = Some((e, rb.kind, mass.copied()));
                break;
            }
            cursor = next_parent;
            next_parent = cursor
                .and_then(|c| transforms.get(c).ok())
                .and_then(|(_, _, p)| p.map(|p| p.0));
        }
        let dynamic = matches!(body, Some((_, BodyKind::Dynamic, _)));
        let com = match body {
            Some((b, _, mass)) => {
                let bt = world_transform(b, &transforms).unwrap_or(t);
                let c = mass.map(|m| m.center_of_mass).unwrap_or(Vec3::ZERO);
                bt.transform_point(c.as_dvec3())
            }
            None => t.translation(),
        };
        let friction = materials.get(collider.surface).friction;
        let rot = t.rotation();
        let changed = collider.is_changed();
        let fields = &mut world.fields;
        let baking = &mut world.baking;
        let mut part = 0;
        shapes.clear();
        convert_shape(
            &collider.shape,
            t.scale(),
            Vec3::ZERO,
            Quat::IDENTITY,
            &mut shapes,
            &mut |shape, scale, offset, r| {
                part += 1;
                let key = (entity, part - 1);
                let at = |c: Vec3| t.translation() + (rot * (offset + r * c)).as_dvec3();
                let grid = fields.shape(key, shape, scale, changed, |c, radius| {
                    near_bodies
                        .iter()
                        .any(|(b, reach)| (at(c) - *b).length() < radius as f64 + reach)
                });
                if let Some((c, radius)) = fields.baking(key) {
                    baking.push((at(c), radius as f64));
                }
                grid
            },
        );
        for (k, (shape, offset, r)) in shapes.drain(..).enumerate() {
            world.push(
                (entity, k as u32),
                WorldCollider {
                    shape,
                    pos: t.translation() + (rot * offset).as_dvec3(),
                    rot: rot * r,
                    prev_pos: DVec3::ZERO,
                    prev_rot: Quat::IDENTITY,
                    friction,
                    entity,
                    body: dynamic.then(|| body.map(|b| b.0)).flatten(),
                    com,
                },
            );
        }
    }
    for (entity, cc) in &characters {
        let Some(t) = world_transform(entity, &transforms) else {
            continue;
        };
        if !near(t.translation(), cc.height as f64) {
            continue;
        }
        world.push(
            (entity, 10_000),
            WorldCollider {
                shape: LocalShape::Capsule {
                    half_height: (cc.height * 0.5 - cc.radius).max(0.0),
                    radius: cc.radius,
                },
                pos: t.translation(),
                rot: Quat::IDENTITY,
                prev_pos: DVec3::ZERO,
                prev_rot: Quat::IDENTITY,
                friction: 0.6,
                entity,
                body: None,
                com: t.translation(),
            },
        );
    }
    for (entity, bones, pose) in &skinned {
        let Some(t) = world_transform(entity, &transforms) else {
            continue;
        };
        if !near(t.translation(), SKELETON_REACH) {
            continue;
        }
        bone_shapes.clear();
        bones.resolve(&t, pose, &mut bone_shapes);
        for (k, (shape, pos, rot)) in bone_shapes.drain(..).enumerate() {
            world.push(
                (entity, 20_000 + k as u32),
                WorldCollider {
                    shape,
                    pos,
                    rot,
                    prev_pos: DVec3::ZERO,
                    prev_rot: Quat::IDENTITY,
                    friction: bones.friction,
                    entity,
                    body: None,
                    com: pos,
                },
            );
        }
    }
    world.fields.sweep();
    std::mem::swap(&mut world.prev, &mut world.seen);
}

/// `PreUpdate`: when the game's [`Scalability`] changes, substeps follow its effects quality
/// and the half-rate distance its view distance (how far `SimulationRange` reaches follows
/// it already).
pub fn follow_scalability(
    scalability: Option<Res<Scalability>>,
    mut config: ResMut<SoftBodyConfig>,
) {
    let Some(s) = scalability.filter(|s| s.is_changed()) else {
        return;
    };
    config.quality = s.effects.clamp(0.5, 1.5);
    config.lod_distance = SoftBodyConfig::default().lod_distance * s.view_distance.max(0.25);
}

/// Move every body, the collider history (for sweeps) and the gathered loads into the new
/// frame when the world is re-anchored or its surface is put back ([`SurfaceMoved`]), and
/// leave what moved them in [`FrameShift`] for the crate's other followers. Runs in
/// `WorldShiftSet::Apply`.
pub fn follow_world_shift(
    mut shifts: MessageReader<WorldShift>,
    mut surface: MessageReader<SurfaceMoved>,
    mut seen: ResMut<SurfaceSeen>,
    mut frame: ResMut<FrameShift>,
    mut caches: ShiftCaches,
    mut anchors: Query<&mut SurfaceAnchor>,
) {
    let shift = shifts.read().copied().reduce(|a, b| a.then(&b));
    let moved = surface.read().map(|m| m.shift).reduce(|a, b| a.then(&b));
    // When the anchors already saw this move (it landed before this frame's fixed steps),
    // the bodies went along then.
    let moved = moved.filter(|_| !seen.0);
    seen.0 = false;
    frame.0 = match (shift, moved) {
        (Some(s), Some(m)) => Some(s.then(&m)),
        (s, m) => s.or(m),
    };
    let Some(s) = frame.0 else {
        return;
    };
    caches.shift(&s, None);
    // The world crate moves the anchors themselves; what they were is in the new frame too.
    for mut a in &mut anchors {
        if let Some((p, r)) = a.last {
            a.last = Some((s.point(p), s.orientation(r)));
        }
    }
}

/// What moved world points this frame: its [`WorldShift`]s, then a [`SurfaceMoved`] the
/// anchors hadn't seen. Set in `WorldShiftSet::Apply` by [`follow_world_shift`].
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FrameShift(pub Option<WorldShift>);

/// Whether a [`SurfaceAnchor`] saw the surface move since the last `WorldShiftSet::Apply`.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct SurfaceSeen(bool);

/// A still root entity, near soft bodies and props, that nothing in this crate moves: when
/// something other than a [`WorldShift`] re-places it, the bodies' world positions go along.
/// The space module does that coming back from a trip: it puts what it parked on the planet
/// back where it was on the planet, while the shifts in between map world points only nearly
/// so (the yard came back 11 m off from a Moon trip, and more the longer the trip). An editor
/// moving the whole scene works the same way. `spawn_demo` and `spawn_sailboat` place one.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct SurfaceAnchor {
    last: Option<(DVec3, Quat)>,
}

/// How a [`SurfaceAnchor`] moved this fixed step outside a [`WorldShift`], as a shift, and
/// where it was before.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct SurfaceMove(pub Option<(WorldShift, DVec3)>);

/// Soft bodies this far from a moved anchor go along with it, m.
const SURFACE_REACH_M: f64 = 20_000.0;

/// `FixedPreUpdate`: see whether a [`SurfaceAnchor`] was re-placed since the last step and
/// move the bodies near it, before anything steps. One move per step (the first anchor's):
/// anchors moved together all moved alike.
pub fn follow_surface_anchors(
    mut anchors: Query<(&Transform, &mut SurfaceAnchor), Without<ChildOf>>,
    mut moved: ResMut<SurfaceMove>,
    mut seen: ResMut<SurfaceSeen>,
    mut caches: ShiftCaches,
) {
    moved.0 = None;
    for (t, mut a) in &mut anchors {
        let now = (t.translation, t.rotation);
        if let Some((p, r)) = a.last
            && moved.0.is_none()
            && ((now.0 - p).length() > 1e-3 || turned(now.1, r) > 1e-4)
        {
            let rotation = (now.1.as_dquat() * r.as_dquat().inverse()).normalize();
            let s = WorldShift {
                rotation,
                translation: now.0 - rotation * p,
                ..WorldShift::IDENTITY
            };
            moved.0 = Some((s, p));
        }
        a.last = Some(now);
    }
    if let Some((s, from)) = moved.0 {
        engine_core::log::info!(
            "softbody: the surface moved by {:.2} m outside a world shift; bodies follow",
            (s.point(from) - from).length()
        );
        caches.shift(&s, Some(from));
        seen.0 = true;
    }
}

/// The angle between two orientations, radians, in f64. `acos` of their dot product reads
/// an f32 quaternion's rounding (a length off 1 by 1e-8) as a turn of 1e-4 rad, so this
/// takes the angle of the relative turn from its sine and cosine instead.
fn turned(a: Quat, b: Quat) -> f64 {
    let d = a.as_dquat().normalize() * b.as_dquat().normalize().inverse();
    2.0 * d.xyz().length().atan2(d.w.abs())
}

/// Soft bodies and the crate's caches of world positions.
#[derive(SystemParam)]
pub struct ShiftCaches<'w, 's> {
    bodies: Query<'w, 's, &'static mut SoftBodySim>,
    colliders: ResMut<'w, ColliderWorld>,
    loads: ResMut<'w, LoadList>,
    ropes: Query<'w, 's, &'static mut Rope>,
    gpu: ResMut<'w, crate::gpu_cloth::GpuClothShift>,
}

impl ShiftCaches<'_, '_> {
    /// Move everything by `s`; with `near`, only the bodies within [`SURFACE_REACH_M`] of it
    /// (and GPU cloth, the colliders and loads, which are all near the focus).
    fn shift(&mut self, s: &WorldShift, near: Option<DVec3>) {
        let s = *s;
        let close = |p: DVec3| near.is_none_or(|n| (p - n).length() < SURFACE_REACH_M);
        // World-anchored rope ends move with the world (without counting as a spec change,
        // which would rebuild the rope), so a later rebuild ties them in the right place.
        for mut rope in &mut self.ropes {
            let rope = rope.bypass_change_detection();
            for end in [&mut rope.end_a, &mut rope.end_b] {
                if let rope::RopeEnd::World { at } = end
                    && close(DVec3::from_array(*at))
                {
                    *at = s.point(DVec3::from_array(*at)).to_array();
                }
            }
        }
        for mut b in &mut self.bodies {
            if close(b.center) {
                b.follow_shift(&s);
            }
        }
        if near.is_some() {
            // A world shift reaches the GPU cloth through its own reader.
            let pending = &mut self.gpu.0;
            *pending = Some(pending.map_or(s, |p| p.then(&s)));
        }
        let colliders = &mut *self.colliders;
        for (p, r) in colliders
            .prev
            .values_mut()
            .chain(colliders.seen.values_mut())
        {
            (*p, *r) = (s.point(*p), s.orientation(*r));
        }
        for c in &mut colliders.list {
            (c.pos, c.rot) = (s.point(c.pos), s.orientation(c.rot));
            (c.prev_pos, c.prev_rot) = (s.point(c.prev_pos), s.orientation(c.prev_rot));
            c.com = s.point(c.com);
        }
        for (p, _, _) in &mut self.loads.0 {
            *p = s.point(*p);
        }
    }
}

/// Collect weights standing on soft decks: physics characters and [`SoftLoad`]s.
pub fn gather_loads(
    mut loads: ResMut<LoadList>,
    characters: Query<(&Transform, &CharacterController, Option<&CharacterState>)>,
    soft: Query<(&GlobalTransform, &SoftLoad)>,
) {
    loads.0.clear();
    for (t, cc, state) in &characters {
        let feet = t.translation - DVec3::Y * (cc.height * 0.5) as f64;
        loads
            .0
            .push((feet, cc.mass_kg, state.and_then(|s| s.ground_entity)));
    }
    for (t, l) in &soft {
        loads.0.push((t.translation(), l.mass_kg, None));
    }
}

/// The skeleton of `e` or its nearest ancestor that has one.
fn find_skeleton<'a>(
    e: Entity,
    parents: &Query<&ChildOf>,
    skeletons: &'a Query<(&GlobalTransform, &SkeletonPose)>,
) -> Option<(Entity, &'a GlobalTransform, &'a SkeletonPose)> {
    let mut cursor = Some(e);
    for _ in 0..8 {
        let c = cursor?;
        if let Ok((t, p)) = skeletons.get(c) {
            return Some((c, t, p));
        }
        cursor = parents.get(c).ok().map(|p| p.0);
    }
    None
}

fn report(commands: &mut Commands, e: Entity, what: &str, result: Result<SoftBodySim, String>) {
    match result {
        Ok(body) => {
            commands.entity(e).insert(body);
        }
        Err(reason) => {
            engine_core::log::warn!("{what} on entity {e} can't be built: {reason}");
            commands.entity(e).insert(SoftBodyFailed(reason));
        }
    }
}

type Unbuilt = (Without<SoftBodySim>, Without<SoftBodyFailed>);

/// How long one frame may spend building new bodies under a real clock (at least one is built).
pub const BUILD_BUDGET_MS: f32 = 3.0;

/// A groom built on a worker: its entity, the spec it was built from, and the result.
type BuiltGroom = (Entity, HairGroom, Result<SoftBodySim, String>);

/// Hair grooms building on the async pool under a real clock: one groom (the dog's 5200-guide
/// coat) took 112 ms on the frame on the cloud VM. Results are taken at the next frames.
#[derive(Resource, Default)]
pub struct GroomBuilds {
    building: std::collections::HashSet<Entity>,
    channel: Option<(
        std::sync::mpsc::Sender<BuiltGroom>,
        std::sync::Mutex<std::sync::mpsc::Receiver<BuiltGroom>>,
    )>,
}

impl GroomBuilds {
    /// Whether any groom is building on a worker.
    pub fn busy(&self) -> bool {
        !self.building.is_empty()
    }
}

/// Build simulations for new specs (after transforms propagate, so they start in place).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn build_bodies(
    mut commands: Commands,
    cloths: Query<(Entity, &Cloth, &GlobalTransform), Unbuilt>,
    ropes: Query<(Entity, &Rope, &GlobalTransform), Unbuilt>,
    bridges: Query<(Entity, &RopeBridge, &GlobalTransform), Unbuilt>,
    volumes: Query<(Entity, &SoftVolume, &GlobalTransform), Unbuilt>,
    grooms: Query<(Entity, &HairGroom), Unbuilt>,
    parents: Query<&ChildOf>,
    rigid: Query<&RigidBody>,
    skeletons: Query<(&GlobalTransform, &SkeletonPose)>,
    all_transforms: Query<&GlobalTransform>,
    meshes: Option<Res<engine_assets::Assets<engine_render::Mesh>>>,
    skins: Option<Res<hair::MeshSkins>>,
    time: Res<Time>,
    mut groom_builds: ResMut<GroomBuilds>,
) {
    // Grooms built on a worker since the last frame (still unbuilt, with the same spec).
    let done: Vec<BuiltGroom> = groom_builds
        .channel
        .as_ref()
        .and_then(|(_, rx)| rx.lock().ok().map(|rx| rx.try_iter().collect()))
        .unwrap_or_default();
    // Reported this frame: still unbuilt until the commands apply, so not handed out again.
    let mut just_built = Vec::new();
    for (e, built_from, result) in done {
        groom_builds.building.remove(&e);
        if grooms.get(e).is_ok_and(|(_, spec)| *spec == built_from) {
            report(&mut commands, e, "HairGroom", result);
            just_built.push(e);
        }
    }
    // Under a real clock a frame builds bodies until `BUILD_BUDGET_MS` have passed (at least
    // one); the rest stay unbuilt and build on the next frames. A zone arriving with dozens of
    // cloths, bridges and grooms built them all on one frame (up to 135 ms on the cloud VM).
    let manual = matches!(time.source(), engine_core::time::TimeSource::Manual { .. });
    let started = Instant::now();
    let mut built = 0u32;
    let mut over = move || {
        let stop = !manual && built > 0 && started.elapsed().as_secs_f32() * 1e3 >= BUILD_BUDGET_MS;
        if !stop {
            built += 1;
        }
        stop
    };
    for (e, spec, t) in &cloths {
        if crate::gpu_cloth::runs_on_gpu(spec) {
            continue; // simulated and drawn by the render feature
        }
        let skeleton = find_skeleton(e, &parents, &skeletons);
        if matches!(spec.pins, cloth::ClothPins::Bones { .. })
            && skeleton.is_some_and(|s| s.2.bones.is_empty())
        {
            continue; // the pose isn't evaluated yet
        }
        if over() {
            return;
        }
        let _span = tracing::info_span!("softbody: build cloth").entered();
        report(
            &mut commands,
            e,
            "Cloth",
            cloth::build(
                spec,
                e,
                t,
                skeleton,
                find_carrier(e, &parents, &rigid).is_some(),
            ),
        );
    }
    for (e, spec, t) in &ropes {
        if over() {
            return;
        }
        let _span = tracing::info_span!("softbody: build rope").entered();
        let resolve = |other: Entity| all_transforms.get(other).ok().copied();
        report(
            &mut commands,
            e,
            "Rope",
            rope::build_rope(spec, e, t, resolve),
        );
    }
    for (e, spec, t) in &bridges {
        if over() {
            return;
        }
        let _span = tracing::info_span!("softbody: build bridge").entered();
        let material = match &spec.plank_material {
            Some(key) => engine_render::MaterialRef::Asset(key.clone()),
            None => engine_render::MaterialRef::Inline(
                engine_render::StandardMaterial::hex(spec.plank_color)
                    .with_roughness(spec.plank_roughness),
            ),
        };
        let result = rope::build_bridge(spec, e, t, |index, half| {
            let plank = commands
                .spawn((
                    Transform::default(),
                    TransformInterpolation::default(),
                    RigidBody::kinematic(),
                    Collider::cuboid(half).with_density(600.0),
                    BridgePlank { bridge: e, index },
                ))
                .id();
            match &spec.plank_mesh {
                // A unit mesh on a scaled child, so the collider keeps its true size.
                Some(key) => {
                    commands.spawn((
                        Transform::from_scale(half * 2.0),
                        engine_render::MeshRenderer::new(
                            engine_render::MeshRef::Asset(key.clone()),
                            material.clone(),
                        ),
                        ChildOf(plank),
                    ));
                }
                None => {
                    commands
                        .entity(plank)
                        .insert(engine_render::MeshRenderer::new(
                            engine_render::Shape::Cuboid {
                                size: (half * 2.0).to_array(),
                            },
                            material.clone(),
                        ));
                }
            }
            plank
        });
        // Planks are root entities posed in the world, not children of the bridge: movement
        // and physics read a deck's motion from its own `Transform`, which on a child is
        // relative to its parent (a plank tilting a little under a walker then read as metres
        // per step far from the parent's origin, and flung the player).
        if let Ok(body) = &result
            && let Some(bridge) = &body.bridge
        {
            for ((plank, _, _), &(translation, rotation)) in
                bridge.planks.iter().zip(&bridge.plank_poses)
            {
                commands.entity(*plank).insert(Transform {
                    translation,
                    rotation,
                    scale: Vec3::ONE,
                });
            }
        }
        report(&mut commands, e, "RopeBridge", result);
    }
    for (e, spec, t) in &volumes {
        if over() {
            return;
        }
        let _span = tracing::info_span!("softbody: build volume").entered();
        report(&mut commands, e, "SoftVolume", volume::build(spec, t));
    }
    let meshes = meshes.as_deref();
    for (e, spec) in &grooms {
        let skeleton = find_skeleton(e, &parents, &skeletons);
        if skeleton.is_some_and(|s| s.2.bones.is_empty()) || spec.waiting_for_mesh(meshes) {
            continue; // the pose isn't evaluated (or the body mesh isn't built) yet
        }
        if groom_builds.building.contains(&e) || just_built.contains(&e) {
            continue;
        }
        if !manual && let Some(pool) = engine_core::tasks::AsyncComputeTaskPool::try_get() {
            // In play on a worker, from copies of what it reads: the pose, the meshes its
            // surface emitters grow from and their skins.
            let _span = tracing::info_span!("softbody: hand hair to a worker").entered();
            let skeleton = skeleton.map(|(owner, t, pose)| (owner, *t, pose.clone()));
            let mut own_meshes = engine_assets::Assets::<engine_render::Mesh>::default();
            let mut own_skins = hair::MeshSkins::default();
            for emitter in &spec.emitters {
                if let HairEmitter::Surface { mesh, .. } = emitter {
                    if let Some(m) =
                        meshes.and_then(|a| a.loaded_by_key(mesh).and_then(|h| a.get(h)))
                    {
                        own_meshes.insert_keyed(mesh, m.clone());
                    }
                    if let Some(skin) = skins.as_ref().and_then(|s| s.0.get(mesh)) {
                        own_skins.0.insert(mesh.clone(), skin.clone());
                    }
                }
            }
            let tx = groom_builds
                .channel
                .get_or_insert_with(|| {
                    let (tx, rx) = std::sync::mpsc::channel();
                    (tx, std::sync::Mutex::new(rx))
                })
                .0
                .clone();
            let spec = spec.clone();
            groom_builds.building.insert(e);
            pool.spawn(async move {
                let skeleton = skeleton.as_ref().map(|(owner, t, pose)| (*owner, t, pose));
                let result = hair::build(&spec, skeleton, Some(&own_meshes), Some(&own_skins));
                let _ = tx.send((e, spec, result));
            })
            .detach();
            continue;
        }
        if over() {
            return;
        }
        let _span = tracing::info_span!("softbody: build hair").entered();
        report(
            &mut commands,
            e,
            "HairGroom",
            hair::build(spec, skeleton, meshes, skins.as_deref()),
        );
    }
}

/// When a spec changes (data edit, AI patch), throw the simulation away so it rebuilds.
#[allow(clippy::type_complexity)]
pub fn rebuild_changed(
    mut commands: Commands,
    changed: Query<
        (Entity, Option<&SoftBodySim>),
        (
            Or<(
                Changed<Cloth>,
                Changed<Rope>,
                Changed<RopeBridge>,
                Changed<SoftVolume>,
                Changed<HairGroom>,
            )>,
            Or<(With<SoftBodySim>, With<SoftBodyFailed>)>,
        ),
    >,
    added: Query<
        (),
        Or<(
            Added<Cloth>,
            Added<Rope>,
            Added<RopeBridge>,
            Added<SoftVolume>,
            Added<HairGroom>,
        )>,
    >,
) {
    for (e, body) in &changed {
        if added.contains(e) {
            continue;
        }
        if let Some(bridge) = body.and_then(|b| b.bridge.as_ref()) {
            for (plank, _, _) in &bridge.planks {
                commands.entity(*plank).despawn();
            }
        }
        commands
            .entity(e)
            .remove::<SoftBodySim>()
            .remove::<SoftBodyFailed>();
    }
}

/// Bullets, explosions and fire.
pub fn react_to_events(
    mut traces: MessageReader<ProjectileTrace>,
    mut impulses: MessageReader<WorldImpulse>,
    mut ignites: MessageReader<IgniteRequest>,
    mut bodies: Query<&mut SoftBodySim>,
) {
    for t in traces.read() {
        for mut body in &mut bodies {
            let reach = body.radius as f64 + t.radius as f64 + 0.1;
            if point_segment_distance(body.center, t.from, t.to) > reach {
                continue;
            }
            projectile(&mut body, t);
        }
    }
    for i in impulses.read() {
        for mut body in &mut bodies {
            let d = (body.center - i.center).length() - body.radius as f64;
            if d > i.radius as f64 {
                continue;
            }
            let center = body.local(i.center);
            let (radius, k) = (i.radius.max(0.1), push_factor(body.kind));
            body.sim.add_velocity(|p| {
                let off = p - center;
                let dist = off.length();
                off.normalize_or(Vec3::Y) * (i.strength * k * (1.0 - dist / radius).max(0.0))
            });
            let b = &mut *body;
            if i.heat_c > 300.0
                && let Some(c) = b.cloth.as_mut()
            {
                c.ignite(&b.sim, center, i.radius * 0.5);
            }
        }
    }
    for r in ignites.read() {
        for mut body in &mut bodies {
            if body.cloth.is_none()
                || (body.center - r.position).length() > (body.radius + r.radius) as f64
            {
                continue;
            }
            let at = body.local(r.position);
            let b = &mut *body;
            if let Some(c) = b.cloth.as_mut() {
                c.ignite(&b.sim, at, r.radius.max(0.05));
            }
        }
    }
}

/// How much of the air's velocity a body picks up from a blast.
fn push_factor(kind: SoftKind) -> f32 {
    match kind {
        SoftKind::Cloth | SoftKind::Hair => 0.6,
        SoftKind::Rope | SoftKind::Bridge => 0.3,
        SoftKind::Volume => 0.15,
    }
}

fn point_segment_distance(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    (a + ab * t - p).length()
}

/// Apply one projectile to one body.
pub fn projectile(body: &mut SoftBodySim, t: &ProjectileTrace) {
    let from = body.local(t.from);
    let to = body.local(t.to);
    let dir = (to - from).normalize_or_zero();
    let b = body;
    match b.kind {
        SoftKind::Cloth => {
            if let (Some(c), Some(s)) = (b.cloth.as_mut(), b.surface.as_mut())
                && !c
                    .pierce(&mut b.sim, s, from, to, t.radius, t.speed)
                    .is_empty()
            {
                b.topology_version += 1;
            }
        }
        SoftKind::Rope | SoftKind::Bridge => {
            if let Some(state) = b.bridge.as_mut()
                && state.lines.cuttable
            {
                let hit = state.lines.segments_near(&b.sim, from, to, t.radius);
                if state.lines.cut(&mut b.sim, &hit) {
                    b.tubes = state.lines.tubes();
                    b.topology_version += 1;
                }
            }
        }
        SoftKind::Volume | SoftKind::Hair => {
            // A shove along the bullet near its path.
            let reach = 0.25 + t.radius * 4.0;
            let speed = (t.speed * 0.01).min(6.0);
            let (a, ab) = (from, to - from);
            b.sim.add_velocity(|p| {
                let s = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
                let d = (a + ab * s - p).length();
                dir * speed * (1.0 - d / reach).max(0.0)
            });
        }
    }
}

/// Everything a body's step reads.
struct StepContext<'a, 'w, 's> {
    time: &'a Time,
    config: &'a SoftBodyConfig,
    colliders: &'a ColliderWorld,
    env: &'a Env<'w>,
    /// Where frames are now; `None` beside the physics step, which reads each body's
    /// `snapshot` instead.
    live: Option<LiveFrames<'a, 'w, 's>>,
    scales: &'a Query<'w, 's, &'static LocalTimeScale>,
    loads: &'a [(DVec3, f32, Option<Entity>)],
    range: SimulationRange,
    /// Under a real clock, how long (µs) this step's bodies have spent settling so far; a
    /// manual clock (tests, tours) settles by count alone.
    settled_us: Option<&'a AtomicU32>,
}

type TransformQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static GlobalTransform,
        Option<&'static Transform>,
        Option<&'static ChildOf>,
    ),
>;

/// The transforms and skeletons frames follow.
#[derive(Clone, Copy)]
struct LiveFrames<'a, 'w, 's> {
    transforms: &'a TransformQuery<'w, 's>,
    poses: &'a Query<'w, 's, &'static SkeletonPose>,
}

/// A step slower than this logs which body held it up, ms.
const SLOW_STEP_MS: f64 = 50.0;

/// [`SLOW_STEP_MS`], or `ENGINE_SOFTBODY_SLOW_MS` to name the slowest body of shorter steps
/// when profiling a stop.
fn slow_step_ms() -> f64 {
    static MS: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *MS.get_or_init(|| {
        std::env::var("ENGINE_SOFTBODY_SLOW_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(SLOW_STEP_MS)
    })
}
/// Most settling (prewarm) a body does a frame, in particle substeps: about 3 ms on the PC.
/// Counted rather than timed, so a body settles the same way on every machine.
const PREWARM_WORK: usize = 30_000;
/// In play, a body stops settling for the frame once it has settled this long (ms) ...
const PREWARM_BODY_MS: f32 = 2.0;
/// ... or once all the bodies of one step have settled this long between them (µs): the
/// count above is particles times substeps and misses collisions, so a cape on a mannequin
/// settled 90 ms in one frame on the session VM, and fifteen bodies loaded together 232 ms
/// (yard arrival, 2026-11-05).
const PREWARM_STEP_US: u32 = 4_000;
/// A body whose particles all move slower than this (m/s) ...
pub(crate) const SLEEP_SPEED: f32 = 0.01;
/// ... for this many steps in a row, with nothing near it moving, goes to sleep: it isn't
/// stepped until something near it moves, it is loaded, its pins move, the wind changes by
/// SLEEP_WIND, or it is hit (PhysX's `setSleepLinearVelocity` and wake counter, Unity's
/// `Cloth.sleepThreshold`). An idle rope bridge or a hanging curtain on a still day costs
/// nothing.
pub(crate) const SLEEP_STEPS: u32 = 60;
/// Change of wind (m/s) that wakes a sleeping body.
const SLEEP_WIND: f32 = 0.5;
/// How near a moving collider's bounds come to a body's (m) to keep it awake or wake it.
const WAKE_REACH: f64 = 0.5;
/// How far a particle of a big body moves before the ground under it is asked again, m.
const GROUND_MOVE: f64 = 0.3;
/// Side of the patch of ground its particles share a question about, m.
const GROUND_CELL: f64 = 0.5;
/// A big body asks the ground under one particle in this many each step anyway.
const GROUND_REFRESH: usize = 64;
/// Longest a body waits for a mesh near it to bake, s (real time: baking is). A statue
/// bakes in about a second.
const HOLD_FOR_BAKE_SECS: f32 = 5.0;

/// The body that took longest in the last step, and how long (ms), for `softbody.stats`.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct SlowestBody(pub Option<(Entity, f64)>);

/// How the bodies stepped beside the physics step went: wall and busy time (ms) and the
/// slowest, for the diagnostics [`step_bodies`] writes.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct BesidePhysics {
    wall: f64,
    busy: f64,
    slowest: Option<(Entity, f64)>,
}

/// `FixedUpdate`, after `Gameplay` and before `Physics`: which bodies step beside the
/// physics step ([`step_beside_physics`], in `SimSet::DuringPhysics`), and where their frames
/// are for it. A body rides the physics step when a frame follows a moving rigid body or a
/// character controller (or something on one): a sail on its boat, a cape on the player.
/// Those step after it, in [`step_bodies`]; the rest (curtains, flags, the statue's sheet,
/// hair on animated skeletons) take their frames from here and last step's colliders, as
/// Chaos Cloth steps on the previous frame's transforms beside the physics.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn snapshot_frames(
    config: Res<SoftBodyConfig>,
    focus: Res<FocusPoints>,
    range: Option<Res<SimulationRange>>,
    mut bodies: Query<(Entity, &mut SoftBodySim)>,
    transforms: TransformQuery,
    poses: Query<&'static SkeletonPose>,
    movers: Query<(Option<&RigidBody>, Has<CharacterController>)>,
    mut physical: Local<HashMap<Entity, bool>>,
    (time, engine, job): (Res<Time>, Option<Res<EngineConfig>>, Res<FrameJob>),
) {
    let range = range.map_or_else(SimulationRange::default, |r| *r);
    let beside = beside_frame(&config, engine.as_deref(), &time);
    // Heavy bodies are solved beside the frame, once a frame: on a step with another after it
    // in this frame they only count it ([`kick_heavy_bodies`]), and the frame's last step
    // sends them off with the steps they owe, solved one after another on the job, as
    // physics overlaps only its last step. Stepped here on those steps instead (6c9e212),
    // they were softbody's 9.8 ms a frame on the main thread at the paddock (PC, 2.9 steps a
    // frame); sent off on each, the next step began with a job that had no time (build 5's
    // stutter). While last step's job still runs, nothing new joins it (see
    // `join_heavy_bodies`).
    let kick = !job.job.is_pending();
    let live = LiveFrames {
        transforms: &transforms,
        poses: &poses,
    };
    physical.clear();
    let mut rides = |e: Entity| {
        *physical.entry(e).or_insert_with(|| {
            let mut cursor = Some(e);
            for _ in 0..8 {
                let Some(c) = cursor else { break };
                if let Ok((rigid, controller)) = movers.get(c)
                    && (controller || rigid.is_some_and(|r| r.kind != BodyKind::Static))
                {
                    return true;
                }
                cursor = transforms.get(c).ok().and_then(|(_, _, p)| p.map(|p| p.0));
            }
            false
        })
    };
    for (e, mut b) in &mut bodies {
        // Still being solved: written now, its solve would be dropped.
        if job.in_flight.contains(&e) {
            continue;
        }
        let b = &mut *b;
        b.overlaps = config.enabled
            && b.bridge.is_none()
            && !b.frames.iter().any(|f| match *f {
                FrameSource::World => false,
                FrameSource::Entity(e) => rides(e),
                FrameSource::Bone { owner, .. } => rides(owner),
                FrameSource::Blend(blend) => rides(blend.owner),
            });
        b.kicked = beside && kick && b.overlaps && costly(b);
        b.snapshot.clear();
        // Only what its step reads: frames a body at rest doesn't follow (hair rides them).
        if b.overlaps && (b.strands.is_some() || !rests(b, &focus, &range, &config, 0.0)) {
            b.snapshot
                .extend(b.frames.iter().map(|f| frame_world(f, live)));
        }
    }
}

/// `SimSet::DuringPhysics`: step the bodies [`snapshot_frames`] found don't ride the physics
/// step, at the same time as it. Reads no transforms, poses or physics: their frames from the
/// snapshot, last step's colliders and loads.
#[allow(clippy::too_many_arguments)]
pub fn step_beside_physics(
    time: Res<Time>,
    config: Res<SoftBodyConfig>,
    colliders: Res<ColliderWorld>,
    loads: Res<LoadList>,
    env: Env,
    scales: Query<&'static LocalTimeScale>,
    mut bodies: Query<(Entity, &mut SoftBodySim)>,
    mut stats: ResMut<BesidePhysics>,
    range: Option<Res<SimulationRange>>,
) {
    *stats = BesidePhysics::default();
    if !config.enabled {
        return;
    }
    let manual = matches!(time.source(), engine_core::time::TimeSource::Manual { .. });
    let settled = AtomicU32::new(0);
    let ctx = StepContext {
        time: &time,
        config: &config,
        colliders: &colliders,
        env: &env,
        live: None,
        scales: &scales,
        loads: &loads.0,
        range: range.map_or_else(SimulationRange::default, |r| *r),
        settled_us: (!manual).then_some(&settled),
    };
    let start = Instant::now();
    let took = step_all(
        bodies.iter_mut().filter(|(_, b)| b.overlaps && !b.kicked),
        &ctx,
    );
    stats.wall = start.elapsed().as_secs_f64() * 1000.0;
    stats.busy = took.iter().map(|(_, ms)| ms).sum();
    stats.slowest = took.into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
}

/// Whether heavy bodies are solved beside the frame ([`kick_heavy_bodies`]):
/// `ENGINE_SOFTBODY_BESIDE=on|off`, else [`SoftBodyConfig::beside_frame`], else in play (a real
/// clock, off the frame) and in headless runs that ask for the game's way
/// (`ENGINE_OFF_FRAME=always`). Tests and plain headless runs step every body at once, so a
/// run is the same every time.
pub(crate) fn beside_frame(
    config: &SoftBodyConfig,
    engine: Option<&EngineConfig>,
    time: &Time,
) -> bool {
    static FORCED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    let forced = *FORCED.get_or_init(
        || match std::env::var("ENGINE_SOFTBODY_BESIDE").as_deref() {
            Ok("on") => Some(true),
            Ok("off") => Some(false),
            _ => None,
        },
    );
    forced.or(config.beside_frame).unwrap_or_else(|| {
        engine.is_none_or(|c| c.off_frame())
            && (engine.is_some_and(|c| c.headless)
                || matches!(time.source(), engine_core::time::TimeSource::Realtime))
    })
}

/// A heavy body's solve beside the frame: its own copy of the sim, and how it was prepared.
struct InFlight {
    entity: Entity,
    sim: Box<Sim>,
    prep: Prepared,
    solved: Option<Solved>,
    /// Its particles, for the trace.
    particles: usize,
    kind: SoftKind,
}

/// The heavy bodies' solves started at the end of the last fixed step ([`kick_heavy_bodies`]),
/// taken at the start of this one ([`join_heavy_bodies`]), and how the last ones went.
#[derive(Resource, Default)]
pub struct FrameJob {
    job: engine_core::beside::Beside<Vec<InFlight>>,
    /// The change tick the bodies were written with as they left: one written since (cut,
    /// grabbed, rebuilt, moved by a world shift) keeps what was done to it, and its solve is
    /// dropped.
    tick: Tick,
    /// Set by the job as it ends, so a step can tell it isn't done without waiting for it.
    done: Arc<AtomicBool>,
    /// The bodies the running job is solving: they keep what they had as they left until
    /// it is taken, and no step touches them meanwhile.
    in_flight: EntityHashSet,
    /// Whether a step may go on without the running job (a real clock: a manual one, in
    /// tests and tours, waits, so a run is the same every time).
    may_hold: bool,
    /// Fixed steps the running job was let run past (they come out of a frame-time cliff:
    /// two fixed steps in one frame give the job no time between them).
    held: u32,
    /// Work of the solves taken this step (ms, summed), the slowest, how long the step waited
    /// for them (ms) and how many were dropped, for the diagnostics [`step_bodies`] writes.
    busy: f64,
    slowest: Option<(Entity, f64)>,
    wait: f64,
    dropped: usize,
    solved: usize,
}

/// `FixedPostUpdate`, the end of the fixed step: prepare the bodies [`snapshot_frames`] marked
/// heavy and beside the physics step (frames from its snapshot, this step's colliders and
/// loads), then solve copies of their sims beside the frame (Update, PostUpdate, drawing, the
/// next frame's First) on `tasks::beside_pool`, as physics steps Rapier. Readers (drawing,
/// guides, the api) meanwhile see the sims as the last step left them, which drawing already
/// interpolates between; [`join_heavy_bodies`] takes the solves at the start of the next step.
/// Cloth and hair beside the frame are a step behind for drawing; a pinned root follows the
/// bones of the step it was taken in.
#[allow(clippy::too_many_arguments)]
pub fn kick_heavy_bodies(
    time: Res<Time>,
    (config, engine): (Res<SoftBodyConfig>, Option<Res<EngineConfig>>),
    colliders: Res<ColliderWorld>,
    loads: Res<LoadList>,
    env: Env,
    scales: Query<&'static LocalTimeScale>,
    mut bodies: Query<(Entity, &mut SoftBodySim)>,
    range: Option<Res<SimulationRange>>,
    mut job: ResMut<FrameJob>,
    (ticks, fixed): (SystemChangeTick, Res<FixedTime>),
) {
    // The last job still runs (see `join_heavy_bodies`): its bodies wait for it, and no
    // others were sent (`snapshot_frames`).
    if !config.enabled || job.job.is_pending() {
        return;
    }
    // Another step follows in this frame: the heavy bodies owe this one and are solved with
    // the frame's last (see `snapshot_frames`).
    if !fixed.is_last_step() {
        for (e, mut b) in &mut bodies {
            if !b.kicked {
                continue;
            }
            let b = &mut *b;
            // What it sent the world went out this step.
            b.out = StepOutput::default();
            if b.lod_every > 1 {
                // A far body counts it as one of the steps it skips.
                if b.lod_wait + 1 < b.lod_every {
                    let owner = b.time_owner.unwrap_or(e);
                    b.lod_debt += time.delta_for(scales.get(owner).ok());
                    b.lod_wait += 1;
                }
            } else {
                b.owed = (b.owed + 1).min(MAX_OWED_STEPS);
            }
        }
        return;
    }
    let ctx = StepContext {
        time: &time,
        config: &config,
        colliders: &colliders,
        env: &env,
        live: None,
        scales: &scales,
        loads: &loads.0,
        range: range.map_or_else(SimulationRange::default, |r| *r),
        settled_us: None,
    };
    let mut work: Vec<(f32, InFlight)> = Vec::new();
    for (e, mut b) in &mut bodies {
        if !b.kicked {
            // No longer sent: its spare copy goes.
            if b.spare.is_some() {
                b.spare = None;
            }
            continue;
        }
        let b = &mut *b;
        let owed = std::mem::take(&mut b.owed);
        let Some(mut prep) = prepare(e, b, &ctx) else {
            continue;
        };
        if !prep.swap {
            prep.steps += owed;
        }
        let sim = match b.spare.take() {
            Some(mut spare) => {
                Sim::clone_from(&mut spare, &b.sim);
                spare
            }
            None => Box::new(b.sim.clone()),
        };
        // Its loads are the copy's to apply.
        b.sim.loads.clear();
        work.push((
            b.step_ms,
            InFlight {
                entity: e,
                sim,
                prep,
                solved: None,
                particles: b.particle_count(),
                kind: b.kind,
            },
        ));
    }
    if work.is_empty() {
        return;
    }
    // Longest first, so the costly ones start at once (see step_all).
    work.sort_by(|a, b| b.0.total_cmp(&a.0));
    let work: Vec<InFlight> = work.into_iter().map(|(_, w)| w).collect();
    job.in_flight = work.iter().map(|w| w.entity).collect();
    job.tick = ticks.this_run();
    let beside = beside_frame(&config, engine.as_deref(), &time);
    // Under a real clock settling stops for the frame by time, as on the frame; a manual
    // clock (tests, tours) settles by count alone.
    let timed = !matches!(time.source(), engine_core::time::TimeSource::Manual { .. });
    let done = Arc::new(AtomicBool::new(false));
    job.done = done.clone();
    job.may_hold = timed;
    job.job.start("softbody solve", beside, move || {
        let work = solve_beside(work, timed);
        done.store(true, Ordering::Release);
        work
    });
}

/// Solve the bodies sent beside the frame, each its own task on the split pool when there
/// are several; settling stops by time when `timed`.
fn solve_beside(mut work: Vec<InFlight>, timed: bool) -> Vec<InFlight> {
    let settled = AtomicU32::new(0);
    let one = |w: &mut InFlight, settled: &AtomicU32| {
        let _span = tracing::info_span!(
            "softbody: solve beside the frame",
            kind = ?w.kind,
            particles = w.particles
        )
        .entered();
        w.solved = Some(solve(&mut w.sim, &w.prep, timed.then_some(settled)));
    };
    match engine_core::tasks::split_pool() {
        Some(pool) if work.len() > 1 && pool.thread_num() > 1 => {
            let (one, settled) = (&one, &settled);
            pool.scope(|scope| {
                for w in work.iter_mut() {
                    scope.spawn(async move { one(w, settled) });
                }
            });
        }
        _ => work.iter_mut().for_each(|w| one(w, &settled)),
    }
    work
}

/// `FixedPreUpdate`, the start of the fixed step, before anything moves the bodies: take the
/// solves [`kick_heavy_bodies`] started at the end of the last one and finish those bodies'
/// steps (sleep, tearing and fire, planks, what they send the world, which goes out this step).
/// A body written since it left (cut, grabbed, rebuilt, moved by a world shift) keeps that
/// and loses the step.
///
/// Under a real clock a job not done yet is left to run rather than waited for: the frame went on without it
/// (two fixed steps in one frame give it no time between them; 99 frames of the stutter
/// flight waited 12-44 ms here, VM), its bodies keep last step's state, and the steps it ran
/// past are lost to them, not made up: build 5 put them into the next step, up to four steps
/// long with the substeps of one, and the yard's shot curtain stretched to 1.9 times its
/// length and flew in the wind (examples/shot_curtain.rs).
pub fn join_heavy_bodies(
    mut job: ResMut<FrameJob>,
    mut bodies: Query<&mut SoftBodySim>,
    colliders: Res<ColliderWorld>,
    env: Env,
) {
    let job = &mut *job;
    (job.busy, job.slowest, job.wait, job.dropped, job.solved) = (0.0, None, 0.0, 0, 0);
    if job.may_hold && job.job.is_pending() && !job.done.load(Ordering::Acquire) {
        job.held += 1;
        if job.held == 1 {
            // Drawn where the last step left them, not moving through it again each step
            // (without marking them written, which would drop their solve).
            for &e in &job.in_flight {
                if let Ok(mut b) = bodies.get_mut(e) {
                    let sim = &mut b.bypass_change_detection().sim;
                    sim.step_start.clone_from(&sim.pos);
                }
            }
        }
        return;
    }
    let waited = Instant::now();
    job.held = 0;
    job.in_flight.clear();
    let Some(done) = job.job.take() else {
        return;
    };
    job.wait = waited.elapsed().as_secs_f64() * 1000.0;
    for f in done {
        let (Ok(mut b), Some(solved)) = (bodies.get_mut(f.entity), f.solved) else {
            continue;
        };
        if b.last_changed() != job.tick {
            job.dropped += 1;
            continue;
        }
        let ms = f64::from(f.prep.prep_ms + solved.solve_ms);
        job.busy += ms;
        if job.slowest.is_none_or(|(_, s)| ms > s) {
            job.slowest = Some((f.entity, ms));
        }
        job.solved += 1;
        let b = &mut *b;
        let mut sim = f.sim;
        std::mem::swap(&mut b.sim, &mut sim);
        // The state it left with is the next copy's buffers.
        b.spare = Some(sim);
        finish(b, f.prep, solved, &colliders, &env);
    }
}

/// Step `bodies`, longest first, each its own task (the pool takes them in order), so the
/// costly bodies start at once and the cheap ones fill in around them: the step takes about
/// as long as its slowest body, not two costly ones queued on one thread. How long each took,
/// ms.
fn step_all<'b>(
    bodies: impl Iterator<Item = (Entity, Mut<'b, SoftBodySim>)>,
    ctx: &StepContext,
) -> Vec<(Entity, f64)> {
    let mut order: Vec<(Entity, Mut<SoftBodySim>)> = bodies.collect();
    order.sort_by(|(_, a), (_, b)| b.step_ms.total_cmp(&a.step_ms));
    let timed = |e: Entity, body: &mut SoftBodySim, ctx: &StepContext| {
        // Costly bodies get a span naming their kind and size, so a trace says which body
        // holds the step (cheap ones would only add noise).
        let _span = (body.step_ms >= POOL_BODY_MS).then(|| {
            tracing::info_span!(
                "softbody: step body",
                kind = ?body.kind,
                particles = body.particle_count()
            )
            .entered()
        });
        let t = Instant::now();
        step_one(e, body, ctx);
        (e, t.elapsed().as_secs_f64() * 1000.0)
    };
    // Only bodies that took real work last step go to the pool; the rest (resting, frozen,
    // far) step here first. A thread waiting in a compute-pool scope runs other systems'
    // tasks meanwhile: at the fortress 24 bodies with under 1 ms of work between them held
    // the step 7-10 ms (VM) that way. With one costly body or none there is nothing to
    // spread, so no scope at all.
    // (A big body that stepped last time counts as costly too: it may have just woken.)
    order.sort_by(|(_, a), (_, b)| {
        costly(b)
            .cmp(&costly(a))
            .then(b.step_ms.total_cmp(&a.step_ms))
    });
    let heavy = order.iter().take_while(|(_, b)| costly(b)).count();
    let (busy, light) = order.split_at_mut(heavy);
    let mut took: Vec<(Entity, f64)> = light
        .iter_mut()
        .map(|(e, body)| timed(*e, body, ctx))
        .collect();
    // On the leaf pool, not in a compute-pool scope: a thread waiting in that scope runs whole
    // other systems meanwhile, and step_beside_physics showed 10-59 ms a step at the lake
    // (VM) for bodies a fraction of that (engine_core::tasks, nested scopes).
    let pool = engine_core::tasks::split_pool();
    match pool {
        Some(pool) if busy.len() > 1 && pool.thread_num() > 1 => {
            let timed = &timed;
            took.extend(pool.scope(|scope| {
                for (e, body) in busy.iter_mut() {
                    let e = *e;
                    scope.spawn(async move { timed(e, body, ctx) });
                }
            }));
        }
        _ => took.extend(busy.iter_mut().map(|(e, body)| timed(*e, body, ctx))),
    }
    took
}

/// A body whose last step took this long (ms) or more steps on the pool ([`step_all`]).
const POOL_BODY_MS: f32 = 0.5;

/// Whether a body is worth a thread of its own: its last step took real work, or it is big
/// and awake (one that stepped last time may have just woken).
fn costly(b: &SoftBodySim) -> bool {
    b.step_ms >= POOL_BODY_MS || (!b.frozen && !b.asleep() && b.particle_count() >= 256)
}

/// Step the soft bodies that ride the physics step (in parallel), after it, and write the
/// diagnostics of all of them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn step_bodies(
    time: Res<Time>,
    config: Res<SoftBodyConfig>,
    colliders: Res<ColliderWorld>,
    loads: Res<LoadList>,
    env: Env,
    transforms: TransformQuery,
    poses: Query<&'static SkeletonPose>,
    scales: Query<&'static LocalTimeScale>,
    mut bodies: Query<(Entity, &mut SoftBodySim)>,
    names: Query<&Name>,
    (diagnostics, mut slowest_body, beside, frame_job): (
        Res<Metrics>,
        ResMut<SlowestBody>,
        Res<BesidePhysics>,
        Res<FrameJob>,
    ),
    range: Option<Res<SimulationRange>>,
) {
    if !config.enabled {
        // Hold still (drawing interpolates between the last two steps).
        for (_, mut b) in &mut bodies {
            let sim = &mut b.sim;
            sim.step_start.clone_from(&sim.pos);
        }
        return;
    }
    let manual = matches!(time.source(), engine_core::time::TimeSource::Manual { .. });
    let settled = AtomicU32::new(0);
    let ctx = StepContext {
        time: &time,
        config: &config,
        colliders: &colliders,
        env: &env,
        live: Some(LiveFrames {
            transforms: &transforms,
            poses: &poses,
        }),
        scales: &scales,
        loads: &loads.0,
        range: range.map_or_else(SimulationRange::default, |r| *r),
        settled_us: (!manual).then_some(&settled),
    };
    let start = Instant::now();
    let took = step_all(bodies.iter_mut().filter(|(_, b)| !b.overlaps), &ctx);
    // How much work the step was against how long it took (their ratio is how many threads
    // it kept busy), and the body that held it up longest, beside the physics step or after,
    // or beside the frame (whose work is off the frame but for waiting on it).
    let wall = start.elapsed().as_secs_f64() * 1000.0 + beside.wall + frame_job.wait;
    let busy: f64 = took.iter().map(|(_, ms)| ms).sum::<f64>() + beside.busy + frame_job.busy;
    let slowest = took
        .iter()
        .copied()
        .chain(beside.slowest)
        .chain(frame_job.slowest)
        .max_by(|a, b| a.1.total_cmp(&b.1));
    // On the main thread this step: the bodies beside the physics step (wall) and the heavy
    // bodies' preparation for the job beside the frame (last step's).
    diagnostics.set("softbody.beside_physics_ms", beside.wall);
    diagnostics.set("softbody.beside_frame_ms", frame_job.busy);
    diagnostics.set("softbody.beside_frame_wait_ms", frame_job.wait);
    diagnostics.set("softbody.beside_frame_bodies", frame_job.solved as f64);
    diagnostics.set("softbody.beside_frame_dropped", frame_job.dropped as f64);
    diagnostics.set("softbody.beside_frame_held", f64::from(frame_job.held));
    diagnostics.set("softbody.busy_ms", busy);
    diagnostics.set("softbody.slowest_ms", slowest.map_or(0.0, |s| s.1));
    slowest_body.0 = slowest;
    let env_ms: f64 = bodies.iter().map(|(_, b)| f64::from(b.env_ms)).sum();
    diagnostics.set("softbody.env_ms", env_ms);
    let asleep = bodies.iter().filter(|(_, b)| b.asleep()).count();
    diagnostics.set("softbody.asleep", asleep as f64);
    if wall > slow_step_ms()
        && let Some((e, ms)) = slowest
    {
        let name = names
            .get(e)
            .map_or_else(|_| format!("{e}"), |n| n.as_str().to_string());
        let parts = bodies.get(e).map(|(_, b)| b.parts).unwrap_or_default();
        engine_core::log::warn!(
            "softbody step took {wall:.0} ms ({busy:.0} ms of work over {} bodies); slowest: {name} {ms:.0} ms (asking the world {:.1}, water {:.1}, solving {:.1} with {} settling steps, fire and tearing {:.1})",
            bodies.iter().filter(|(_, b)| b.steps > 0).count(),
            parts.env_ms,
            parts.water_ms,
            parts.solve_ms,
            parts.prewarm_steps,
            parts.fire_ms,
        );
    }
    let mut particles = 0;
    let mut count = 0;
    let mut frozen = 0;
    for (_, b) in &bodies {
        particles += b.particle_count();
        count += 1;
        frozen += b.frozen as usize;
    }
    diagnostics.set("softbody.step_ms", wall);
    diagnostics.set("softbody.bodies", count as f64);
    diagnostics.set("softbody.particles", particles as f64);
    diagnostics.set("softbody.frozen", frozen as f64);
}

/// A resting groom moves rigidly with its bones, each strand with the one its root grows
/// from, so far hair stays on a head that walks and turns, at a transform a particle.
fn ride(b: &mut SoftBodySim, ctx: &StepContext) {
    if (b.center - b.sim.origin).length() > 50.0 {
        b.sim.rebase(b.center);
    }
    let poses = frame_poses(b, ctx);
    let Some(strands) = &b.strands else {
        return;
    };
    let runs = strands
        .guides
        .iter()
        .map(|g| (g.first as usize..(g.first + g.count) as usize, g.frame));
    if b.sim.ride(runs, &poses) {
        b.update_bounds();
    }
}

/// Where each of a body's frames is now (body-local), `None` for the world frame or one whose
/// owner is gone.
fn frame_poses(b: &SoftBodySim, ctx: &StepContext) -> Vec<Option<(Vec3, Quat)>> {
    let origin = b.sim.origin;
    b.frames
        .iter()
        .enumerate()
        .map(|(k, src)| {
            let pose = match ctx.live {
                Some(live) => frame_world(src, live),
                None => b.snapshot.get(k).copied().flatten(),
            };
            pose.map(|(p, r)| ((p - origin).as_vec3(), r))
        })
        .collect()
}

/// Where a frame is in the world now, `None` for the world frame or one whose owner is gone.
fn frame_world(src: &FrameSource, live: LiveFrames) -> Option<(DVec3, Quat)> {
    match *src {
        FrameSource::World => None,
        FrameSource::Entity(e) => {
            world_transform(e, live.transforms).map(|t| (t.translation(), t.rotation()))
        }
        FrameSource::Bone { owner, bone } => world_transform(owner, live.transforms)
            .zip(live.poses.get(owner).ok())
            .and_then(|(t, p)| p.bone_world(&t, bone)),
        FrameSource::Blend(blend) => world_transform(blend.owner, live.transforms)
            .zip(live.poses.get(blend.owner).ok())
            .and_then(|(t, p)| blend.world(&t, p)),
    }
}

/// How far a body's surface is from the nearest focus point, m (0 with none).
fn focus_distance(b: &SoftBodySim, focus: &FocusPoints) -> f32 {
    if focus.points.is_empty() {
        0.0
    } else {
        (focus.distance(b.center) - b.radius as f64).max(0.0) as f32
    }
}

/// Whether a body rests (isn't stepped) this step, for how far it is from the focus (less
/// `margin` m: whether it may wake soon).
fn rests(
    b: &SoftBodySim,
    focus: &FocusPoints,
    range: &SimulationRange,
    config: &SoftBodyConfig,
    margin: f64,
) -> bool {
    let dist = (focus_distance(b, focus) as f64 - margin).max(0.0) as f32;
    // Beyond the simulation range a body rests in its last pose (waking again a little nearer
    // than it fell asleep, so one at the edge doesn't flicker), and costs nothing.
    let resting = if b.frozen {
        !range.is_active_sphere(focus, b.center, b.radius as f64 + margin)
    } else {
        !focus.points.is_empty() && dist as f64 > range.active_m * (1.0 + range.hysteresis)
    };
    // A cloth that collides with itself rests from twice the LOD distance (a little nearer
    // waking): stepped coarsely there it folds through itself and comes back tangled, and
    // self-collision is most of its cost (the unveiling sheet balled up at the plaza).
    // Hair and fur rest from the LOD distance itself, riding their bones: a head is about
    // seven pixels tall at 30 m (1600x900, 60 degrees), too small to see sway, but stepped
    // they cost as much as near (the dog's fur, the paddock people's hair seen from the plaza;
    // at the lake two people's hair 30-60 m off took 6-11 ms a step on the cloud VM). Unreal's
    // groom LODs likewise turn the simulation off a short way out.
    let hysteresis = if b.frozen { 0.9 } else { 1.0 };
    let far = 2.0 * config.lod_distance * hysteresis;
    let far_strands = config.lod_distance * hysteresis;
    let strands_far = b.strands.is_some() && dist > far_strands;
    let resting = resting || (b.sim.params.self_collide > 0.0 && dist > far) || strands_far;
    // One still settling keeps going, a budget a frame, so it is ready when it is first seen
    // up close; past the freeze distance it waits until the focus comes nearer. The lake's
    // dinghy sail (re)built with its zone settled 610 m from the fortress for 11-15 ms a frame
    // (VM), and the yard's unveiling sheet 550 m off the same way.
    // Hair and fur past the LOD distance rest even while settling: riding their bones they
    // show nothing of it, and they settle when they come near (a rest shape solved on a worker
    // put a far head's hair back to settling and woke it, guides.rs `rests_at`).
    (resting || dist > config.freeze_distance)
        && (b.pending_prewarm == 0 || dist > config.freeze_distance || strands_far)
}

fn step_one(entity: Entity, body: &mut SoftBodySim, ctx: &StepContext) {
    if let Some(prep) = prepare(entity, body, ctx) {
        let solved = solve(&mut body.sim, &prep, ctx.settled_us);
        finish(body, prep, solved, ctx.colliders, ctx.env);
    }
}

/// What a body's step worked out on the frame before its solve: the solve's inputs and what
/// [`finish`] needs back.
struct Prepared {
    /// Time it took to get here, ms.
    prep_ms: f32,
    dt: f32,
    /// Fixed steps of `dt` it takes (more than one for a heavy body beside the frame in a
    /// frame of several steps, see [`kick_heavy_bodies`]).
    steps: u32,
    origin: DVec3,
    /// Colliders near it, in its coordinates.
    local: Vec<LocalCollider>,
    /// Its first settling step stands in for the frame's own (far off).
    swap: bool,
    /// Settling steps it must take, and may.
    least: u32,
    most: u32,
    /// Near and too big for any settling step a frame: its own steps settle it instead,
    /// damped hard ([`SETTLE_DAMPING`]) and counted off its settling.
    settle_in_step: bool,
    loaded: bool,
    rain: f32,
    wind_here: Vec3,
    up: Vec3,
}

/// What a body's solve gave back for [`finish`].
struct Solved {
    /// What it pushed on colliders and pulled frames with in the frame's step.
    impulses: Vec<ColliderImpulse>,
    pulls: Vec<ColliderImpulse>,
    /// Settling steps taken.
    runs: u32,
    solve_ms: f32,
}

/// Everything of a body's step before its solve: level of detail, rest and sleep, frames,
/// the world around it and the colliders near it. `None` when it isn't solved this step.
fn prepare(entity: Entity, body: &mut SoftBodySim, ctx: &StepContext) -> Option<Prepared> {
    let started = Instant::now();
    let b = body;
    b.out = StepOutput::default();
    b.env_ms = 0.0;
    b.parts = Default::default();
    // Level of detail.
    let focus = &ctx.env.focus;
    let dist = focus_distance(b, focus);
    let owner = b.time_owner.unwrap_or(entity);
    let mut dt = ctx.time.delta_for(ctx.scales.get(owner).ok());
    let self_colliding = b.sim.params.self_collide > 0.0;
    if rests(b, focus, &ctx.range, ctx.config, 0.0) {
        if !b.frozen {
            b.frozen = true;
            b.sim.step_start.clone_from(&b.sim.pos);
            (b.lod_every, b.lod_wait, b.lod_debt) = (1, 0, 0.0);
        }
        b.step_ms = 0.0;
        if b.strands.is_some() {
            ride(b, ctx);
            b.step_ms = started.elapsed().as_secs_f32() * 1000.0;
        }
        return None;
    }
    // Waking from rest, it comes along with whatever its pins were carried to meanwhile (a
    // hoist that kept cycling), as in a teleport, instead of being dragged there in a step.
    let woke = std::mem::replace(&mut b.frozen, false);
    // A mesh it can reach is still baking (just come near, or changed): wait for it, up to
    // HOLD_FOR_BAKE_SECS. Stepped meanwhile, cloth would fall through it, and hang tangled in it
    // once it is solid.
    let waiting = ctx
        .colliders
        .baking
        .iter()
        .any(|(at, radius)| (*at - b.center).length() < radius + b.radius as f64);
    if !waiting {
        b.held = (None, false);
    } else if !b.held.1 {
        let since = *b.held.0.get_or_insert_with(Instant::now);
        b.held.1 = since.elapsed().as_secs_f32() > HOLD_FOR_BAKE_SECS;
        if !b.held.1 {
            b.step_ms = 0.0;
            b.sim.step_start.clone_from(&b.sim.pos);
            return None;
        }
    }
    // A far flag in the wind sways instead of being stepped: frozen it would read as broken,
    // stepped it costs as much as near. It learns how while still stepped (see `sway`).
    // From the LOD distance itself (45 m at Ultra): the loop is its own flapping, recorded at
    // the full step, so it looks as stepped did; from twice it, the lake stop's five banners
    // 63-79 m off were stepped every other step at 0.35-0.7 ms each.
    let sway_from = ctx.config.lod_distance * if b.far.is_some() { 0.9 } else { 1.0 };
    if dist > sway_from && b.steps > 0 {
        let wind = ctx.env.wind(b.center) * b.settings.wind_scale;
        if !sway::can_sway(b, wind) {
            sway::stop(b);
        } else if matches!(b.far, Some(sway::FarSway::Swaying(_))) {
            if sway::sway(b, wind, dt) {
                (b.lod_every, b.lod_wait, b.lod_debt) = (1, 0, 0.0);
                b.step_ms = started.elapsed().as_secs_f32() * 1000.0;
                return None;
            }
        } else {
            sway::learn(b, wind, dt);
        }
    } else if b.far.is_some() {
        sway::stop(b);
    }
    // Farther bodies step less often, each step covering the time skipped: every 2nd fixed
    // step past lod_distance, every 4th past twice that. One hanging on something moving
    // steps at least every other, to keep up with it.
    // A flag recording its flapping to loop (see `sway`) steps every fixed step meanwhile,
    // so the loop keeps the folds a coarse step would blur.
    let cap = if matches!(b.far, Some(sway::FarSway::Learning(_))) {
        1
    } else if b.carried {
        2
    } else {
        4
    };
    let mut every = 1;
    let mut far = ctx.config.lod_distance;
    while dist > far && every < cap {
        every *= 2;
        far *= 2.0;
    }
    if b.steps > 0 && b.lod_wait + 1 < b.lod_every.min(every) {
        b.lod_debt += dt;
        b.lod_wait += 1;
        return None;
    }
    dt += b.lod_debt;
    // Entering a tier, each body starts its cycle at its own phase (from where it is, so the
    // same every run), so the far bodies' catch-up steps spread over the frames instead of
    // all landing on every 4th.
    let phase = if every > 1 && every != b.lod_every {
        let cell = (b.center / 2.0).floor().as_ivec3();
        let h = (cell.x.wrapping_mul(73_856_093) ^ cell.z.wrapping_mul(19_349_663)) as u32;
        h % every
    } else {
        0
    };
    (b.lod_every, b.lod_wait, b.lod_debt) = (every, phase, 0.0);

    // Keep coordinates small.
    if (b.center - b.sim.origin).length() > 50.0 {
        b.sim.rebase(b.center);
    }
    let origin = b.sim.origin;

    // Frames.
    let mut poses = frame_poses(b, ctx);
    // A frame that jumps further in one step than anything moves (a respawn, a boat sent
    // back to its mooring) carries the whole body with it instead of dragging it across.
    let jump = (5.0f32).max(2.0 * b.radius);
    let teleport = (b.steps > 0)
        .then(|| {
            poses.iter().enumerate().find_map(|(i, pose)| {
                let (p, r) = (*pose)?;
                let f = &b.sim.frames[i];
                (woke
                    || (p - f.to_pos).length() > jump
                    || r.angle_between(f.to_rot) > TELEPORT_TURN)
                    .then_some((i as u16, p, r))
            })
        })
        .flatten();
    if let Some((i, p, r)) = teleport {
        b.sim.carry(i, p, r);
    }
    // Scalp hair follows bones posed once a drawn frame: evenly, not in stairs.
    if b.sim.tress.is_some() {
        if b.steps == 0 || teleport.is_some() {
            b.cadence.reset();
        } else {
            b.cadence.spread(&mut poses, &b.sim.frames);
        }
    }
    for (i, pose) in poses.iter().enumerate() {
        if let Some((p, r)) = *pose {
            if b.steps == 0 || teleport.is_some() {
                b.sim.snap_frame(i as u16, p, r);
            } else {
                b.sim.set_frame(i as u16, p, r);
            }
        }
    }
    b.carried = b.sim.frames.iter().any(|f| {
        f.to_pos.distance_squared(f.from_pos) > 1e-6 || f.to_rot.angle_between(f.from_rot) > 1e-3
    });

    // Asleep: stays so while nothing about it changes.
    let wind_here = ctx.env.wind(b.center) * b.settings.wind_scale;
    if b.asleep() {
        if disturbed(b, ctx, wind_here) {
            b.calm = 0;
        } else {
            b.step_ms = 0.0;
            b.sim.step_start.clone_from(&b.sim.pos);
            return None;
        }
    }

    // Environment.
    let asked = Instant::now();
    let s = b.settings;
    let env = ctx.env;
    let p = &mut b.sim.params;
    // A far body's step covers the steps it skipped with the substeps of one: less work, a
    // little softer where it's hard to see.
    // A cloth colliding with itself keeps its substeps (each twice as long), so its folds
    // stay apart.
    let lod = if self_colliding {
        1.0
    } else {
        1.0 / b.lod_every as f32
    };
    p.substeps = ((s.substeps as f32 * ctx.config.quality * lod).round() as u32).max(1);
    p.gravity = env.gravity(b.center) * s.gravity_scale;
    b.wind = wind_here;
    p.wind = b.wind;
    p.damping = s.damping;
    p.friction = s.friction;
    p.max_speed = s.max_speed;
    p.buoyancy = s.buoyancy;
    p.water_drag = s.water_drag;
    let up = env.up(b.center);
    if b.radius > 6.0 {
        let (at, asked_origin) = &mut b.ground_at;
        let fresh = at.len() != b.sim.len() || *asked_origin != origin;
        if fresh {
            at.clear();
            *asked_origin = origin;
        }
        b.sim.ground.resize(b.sim.len(), [0.0; 4]);
        b.ground_surface.resize(b.sim.len(), None);
        // Particles over the same patch of ground share one question: asked all at once
        // (on arrival, after a world shift), 2576 of a curtain's were an 86 ms step.
        let mut asked: HashMap<(i64, i64), Ground> = HashMap::new();
        for i in 0..b.sim.len() {
            let wp = origin + b.sim.pos[i].as_dvec3();
            if fresh {
                at.push(wp);
            } else if (wp - at[i]).length() < GROUND_MOVE
                // A few each step all the same, so ground that changes (a crater) is seen.
                && !(i + b.steps as usize).is_multiple_of(GROUND_REFRESH)
            {
                continue;
            }
            at[i] = wp;
            let cell = (
                (wp.x / GROUND_CELL).floor() as i64,
                (wp.z / GROUND_CELL).floor() as i64,
            );
            (b.sim.ground[i], b.ground_surface[i]) = *asked
                .entry(cell)
                .or_insert_with(|| ground_plane(env, wp, origin));
        }
    } else {
        // One plane under its middle, asked again as it moves (or now and then).
        let (at, asked_origin) = &mut b.ground_at;
        if at.len() != 1
            || *asked_origin != origin
            || (b.center - at[0]).length() > GROUND_MOVE
            || b.steps.is_multiple_of(GROUND_REFRESH as u64)
            || b.sim.ground.len() != 1
        {
            *at = vec![b.center];
            *asked_origin = origin;
            let (plane, surface) = ground_plane(env, b.center, origin);
            b.sim.ground.clear();
            b.sim.ground.push(plane);
            b.ground_surface.clear();
            b.ground_surface.push(surface);
        }
    }

    // Colliders near the body.
    let mut local = std::mem::take(&mut b.scratch_colliders);
    local.clear();
    if s.collide {
        let reach = b.radius as f64 + s.max_speed as f64 * dt as f64 + 0.5;
        for (id, c) in ctx.colliders.list.iter().enumerate() {
            if (c.pos - b.center).length() > reach + c.bound() || b.ignore.contains(&c.entity) {
                continue;
            }
            local.push(LocalCollider {
                shape: c.shape.clone(),
                from_pos: (c.prev_pos - origin).as_vec3(),
                from_rot: c.prev_rot,
                to_pos: (c.pos - origin).as_vec3(),
                to_rot: c.rot,
                friction: c.friction,
                id: id as u32,
                dynamic: c.body.is_some(),
            });
        }
    }

    // Weight on bridge planks.
    if let Some(bridge) = b.bridge.as_ref()
        && !bridge.planks.is_empty()
    {
        let g = b.sim.params.gravity;
        for (feet, mass, ground) in ctx.loads {
            let hit = ground
                .and_then(|g| bridge.planks.iter().position(|p| p.0 == g))
                .map(|k| (k, 0.5))
                .or_else(|| bridge.plank_under(*feet));
            if let Some((k, across)) = hit {
                let (_, l, r) = bridge.planks[k];
                b.sim.loads.push((l, g * (mass * (1.0 - across))));
                b.sim.loads.push((r, g * (mass * across)));
            }
        }
    }

    // Water around the body, and how wet it gets.
    let watered = Instant::now();
    b.sim.water = water_surface(env, b.center, b.radius, origin);
    b.parts.water_ms = watered.elapsed().as_secs_f32() * 1000.0;
    let rain = if env.weather.is_raining() {
        env.weather.precipitation_mm_h
    } else {
        0.0
    };
    let warmth = drying_warmth(env.temperature(b.center));
    soak(b, dt, rain, warmth);
    b.env_ms = asked.elapsed().as_secs_f32() * 1000.0;
    b.parts.env_ms = b.env_ms;

    // Step, plus prewarm on the first updates: as much as fits in PREWARM_WORK a frame, the
    // rest on later frames, so a big new body (or one built far away and only now woken)
    // settles over a few frames instead of stalling one step for hundreds of ms, and a small
    // one settles at once. Out of sight, at least one settling step a frame, so a big body
    // built far away is settled when it's reached; near, a body too big for the budget
    // settles only as it steps (settling there shows as a fast-forward).
    let loaded = !b.sim.loads.is_empty();
    let work = b.sim.len() * b.sim.substeps_for(1.0 / 60.0) as usize;
    let fits = (PREWARM_WORK / work.max(1)) as u32;
    let least = u32::from(dist > ctx.config.lod_distance);
    // Past the LOD distance, a settling body's first settling step stands in for the frame's
    // own step: the two made one more full step a frame for each such body, side by side
    // with the others (the PC's slowest body took 16.75 ms a frame on the climb, round 22).
    // It settles in as many frames; that far off, the time it skips doesn't show.
    let swap = least > 0 && b.pending_prewarm > 0;
    let most = fits.max(least).min(b.pending_prewarm);
    let settle_in_step = most == 0 && b.pending_prewarm > 0;
    Some(Prepared {
        prep_ms: started.elapsed().as_secs_f32() * 1000.0,
        dt,
        steps: 1,
        origin,
        local,
        swap,
        least,
        most,
        settle_in_step,
        loaded,
        rain,
        wind_here,
        up,
    })
}

/// Velocity damping (1/s) of the steps that settle a near body too big to settle ahead
/// ([`Prepared::settle_in_step`]). Undamped, a long groom built on a stand pose swung its
/// tips 0.3-0.56 m up and back over the head in its first quarter second (the character
/// creator's shots, 17 Nov 2026), in view, on everyone with long hair who streamed in near.
/// At 6/s, about critical for a 60 cm lock, it sags into place at under 1.5 m/s (3.5
/// undamped) and is nearly at rest when its settling is done and the damping goes back.
pub(crate) const SETTLE_DAMPING: f32 = 6.0;

/// A body's solve: its step and settling steps. Touches only its `Sim`, so it can run beside
/// the frame ([`kick_heavy_bodies`]).
fn solve(sim: &mut Sim, prep: &Prepared, settled_us: Option<&AtomicU32>) -> Solved {
    let solving = Instant::now();
    let local = &prep.local;
    // What it pushed on colliders and pulled frames with in the frame's step (the settling
    // step's, when it stands in).
    let damping = sim.params.damping;
    if prep.settle_in_step {
        sim.params.damping = damping.max(SETTLE_DAMPING);
    }
    let (impulses, pulls) = if prep.steps > 1 {
        steps_of(sim, prep.dt, prep.steps, local)
    } else {
        sim.step(if prep.swap { 1.0 / 60.0 } else { prep.dt }, local);
        (sim.collider_impulses.clone(), sim.frame_impulses.clone())
    };
    sim.params.damping = damping;
    let mut runs = u32::from(prep.swap);
    if prep.settle_in_step {
        // Its own steps were its settling (at most what it still owes).
        return Solved {
            impulses,
            pulls,
            runs: prep.steps,
            solve_ms: solving.elapsed().as_secs_f32() * 1000.0,
        };
    }
    let settling = Instant::now();
    while runs < prep.most {
        // In play, past the steps it must take, stop when this body or this step's bodies
        // have settled long enough for the frame; the rest waits for the next.
        if runs >= prep.least
            && let Some(spent) = settled_us
            && (settling.elapsed().as_secs_f32() * 1000.0 >= PREWARM_BODY_MS
                || spent.load(Ordering::Relaxed) >= PREWARM_STEP_US)
        {
            break;
        }
        let one = Instant::now();
        sim.step(1.0 / 60.0, local);
        if let Some(spent) = settled_us {
            let us = u32::try_from(one.elapsed().as_micros()).unwrap_or(u32::MAX);
            spent.fetch_add(us, Ordering::Relaxed);
        }
        runs += 1;
    }
    if runs > 0 {
        sim.step_start.clone_from(&sim.pos);
    }
    Solved {
        impulses,
        pulls,
        runs,
        solve_ms: solving.elapsed().as_secs_f32() * 1000.0,
    }
}

/// `steps` steps of `dt` one after another, the frames' motion this step spread over them
/// (each step moves a frame its share of the way). What it pushed on colliders and pulled
/// frames with, summed.
fn steps_of(
    sim: &mut Sim,
    dt: f32,
    steps: u32,
    local: &[LocalCollider],
) -> (Vec<ColliderImpulse>, Vec<ColliderImpulse>) {
    let from: Vec<_> = sim
        .frames
        .iter()
        .map(|f| (f.from_pos, f.from_rot))
        .collect();
    let to: Vec<_> = sim.frames.iter().map(|f| (f.to_pos, f.to_rot)).collect();
    let mut impulses: Vec<ColliderImpulse> = Vec::new();
    let mut pulls: Vec<ColliderImpulse> = Vec::new();
    let add = |sum: &mut Vec<ColliderImpulse>, these: &[ColliderImpulse]| {
        sum.resize(sum.len().max(these.len()), ColliderImpulse::default());
        for (s, i) in sum.iter_mut().zip(these) {
            s.linear += i.linear;
            s.angular += i.angular;
        }
    };
    for k in 0..steps {
        let (t0, t1) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
        for (f, (&(p0, r0), &(p1, r1))) in sim.frames.iter_mut().zip(from.iter().zip(&to)) {
            (f.from_pos, f.from_rot) = (p0.lerp(p1, t0), r0.slerp(r1, t0));
            (f.to_pos, f.to_rot) = (p0.lerp(p1, t1), r0.slerp(r1, t1));
        }
        sim.step(dt, local);
        add(&mut impulses, &sim.collider_impulses);
        add(&mut pulls, &sim.frame_impulses);
    }
    (impulses, pulls)
}

/// Fixed steps a heavy body owes at most when the frame's last step sends it beside the frame
/// (as many as a frame runs).
const MAX_OWED_STEPS: u32 = 8;

/// Everything of a body's step after its solve: sleep, tearing and fire, bridge planks and
/// what it sends the world. `colliders` are the ones it was prepared with.
fn finish(
    b: &mut SoftBodySim,
    prep: Prepared,
    solved: Solved,
    colliders: &ColliderWorld,
    env: &Env,
) {
    let finishing = Instant::now();
    let Prepared {
        dt,
        steps,
        origin,
        local,
        loaded,
        rain,
        wind_here,
        up,
        ..
    } = prep;
    // Wetting, burning and the like follow the time of all its steps.
    let dt = dt * steps as f32;
    let Solved {
        impulses,
        pulls,
        runs,
        solve_ms,
    } = solved;
    b.pending_prewarm = b.pending_prewarm.saturating_sub(runs);
    b.parts.solve_ms = solve_ms;
    b.parts.prewarm_steps = runs;
    b.steps += 1;
    // Still enough to sleep?
    let fastest = b
        .sim
        .vel
        .iter()
        .zip(&b.sim.inv_mass)
        .filter(|(_, w)| **w > 0.0)
        .fold(0.0f32, |m, (v, _)| m.max(v.length_squared()));
    let quiet = fastest < SLEEP_SPEED * SLEEP_SPEED
        && !b.carried
        && b.pending_prewarm == 0
        && !loaded
        && b.cloth.as_ref().is_none_or(|c| c.burning == 0)
        // Soaking and drying go on while it rests, and water moves it.
        && rain == 0.0
        && b.sim.water.is_none()
        && b.wet.iter().all(|w| *w == 0.0)
        // Hair cut off lies there for a while and is gone: that while goes on.
        && b.sim.tress.as_ref().is_none_or(|t| !t.shedding())
        // Only what could wake it keeps it awake: the colliders gathered for the step reach
        // as far as the body could move in it (metres at a coarse step), so a person walking
        // past the jellies 4 m off kept them stepping for good.
        && local
            .iter()
            .all(|c| {
                colliders
                    .list
                    .get(c.id as usize)
                    .is_none_or(|w| !moves_near(b, w))
            });
    b.calm = if quiet { b.calm + 1 } else { 0 };
    if b.asleep() {
        (b.sleep_wind, b.sleep_topology) = (wind_here, b.topology_version);
    }

    // Cloth: tearing and fire.
    let burning = Instant::now();
    let mut changed = false;
    if let (Some(c), Some(surface)) = (b.cloth.as_mut(), b.surface.as_mut()) {
        changed |= c.tear_overstretched(&mut b.sim, surface);
        if c.flammable && b.steps.is_multiple_of(15) {
            let heat = &env.heat;
            let mut hot = Vec::new();
            for (t, tri) in c.triangles.iter().enumerate().step_by(3) {
                if !c.alive[t] || c.burn[t] > 0.0 {
                    continue;
                }
                let wp = origin + b.sim.pos[tri[0] as usize].as_dvec3();
                if heat.sample(wp) > 250.0 {
                    hot.push(b.sim.pos[tri[0] as usize]);
                }
            }
            for h in hot {
                c.ignite(&b.sim, h, c.cell * 1.5);
            }
        }
        let lost_before = c.lost;
        let smoke = c.update_burn(dt, b.steps, &mut b.sim, surface, up);
        changed |= c.lost != lost_before;
        b.out.smoke = smoke.into_iter().map(|p| origin + p.as_dvec3()).collect();
    }
    b.parts.fire_ms = burning.elapsed().as_secs_f32() * 1000.0;
    if changed {
        b.topology_version += 1;
    }

    // Bridge planks follow the deck.
    let rope_radius = b.tubes.first().map(|t| t.radius).unwrap_or(0.02);
    if let Some(bridge) = b.bridge.as_mut()
        && !bridge.planks.is_empty()
    {
        bridge.plank_poses = (0..bridge.planks.len())
            .map(|k| {
                let (c, q) = bridge.plank_pose(&b.sim, k, rope_radius);
                (origin + c.as_dvec3(), q)
            })
            .collect();
    }

    // Outputs.
    for (k, imp) in impulses.iter().enumerate() {
        if imp.linear == Vec3::ZERO {
            continue;
        }
        let Some(c) = colliders.list.get(local[k].id as usize) else {
            continue;
        };
        if let Some(target) = c.body {
            let angular = imp.angular + (c.pos - c.com).as_vec3().cross(imp.linear);
            b.out.impulses.push((target, imp.linear, angular));
        }
    }
    for (k, imp) in pulls.iter().enumerate() {
        if imp.linear == Vec3::ZERO {
            continue;
        }
        if let FrameSource::Entity(e) = b.frames[k] {
            let f = b.sim.frames[k];
            b.out.pulls.push((e, *imp, origin + f.to_pos.as_dvec3()));
        }
    }
    let (speed, at) = b.sim.ground_impact;
    if b.kind == SoftKind::Volume && speed > 1.5 {
        b.out.impact = Some((speed, origin + at.as_dvec3(), surface_at(b, at)));
    }
    b.out.water = surface_pushes(&b.sim, origin);
    b.update_bounds();
    b.scratch_colliders = local;
    b.step_ms = prep.prep_ms + solve_ms + finishing.elapsed().as_secs_f32() * 1000.0;
}

/// Patches of the water's surface a body's pushes are gathered into, m across.
const PUSH_CELL: f32 = 0.6;
/// Pushes sent per body per step, at most (the strongest).
const MAX_PUSHES: usize = 6;
/// Slower than this through the water (m/s), a particle makes no rings: cloth drifting with
/// the current or lying still on a pond leaves the surface alone.
const PUSH_SPEED: f32 = 0.12;

/// What crosses or moves along the water's surface, gathered into a few patches: where on
/// the surface (world), velocity relative to the water, radius and mass.
fn surface_pushes(sim: &Sim, origin: DVec3) -> Vec<(DVec3, Vec3, f32, f32)> {
    let Some(water) = sim.water else {
        return Vec::new();
    };
    let band = 2.0 * sim.params.radius.max(0.01);
    // Per patch: weighted position, velocity, mass, and the push (mass × speed).
    let mut cells: HashMap<(i32, i32), (Vec3, Vec3, f32, f32)> = HashMap::new();
    for (i, (&x, &v)) in sim.pos.iter().zip(&sim.vel).enumerate() {
        let w = sim.inv_mass[i];
        if w <= 0.0 || water.depth(x).abs() > band {
            continue;
        }
        let rel = v - water.current;
        let speed = rel.length();
        if speed < PUSH_SPEED {
            continue;
        }
        let m = 1.0 / w;
        let key = (
            (x.x / PUSH_CELL).floor() as i32,
            (x.z / PUSH_CELL).floor() as i32,
        );
        let c = cells.entry(key).or_default();
        c.0 += x * m;
        c.1 += rel * m;
        c.2 += m;
        c.3 += m * speed;
    }
    let mut pushes: Vec<_> = cells.into_values().collect();
    pushes.sort_by(|a, b| b.3.total_cmp(&a.3));
    pushes.truncate(MAX_PUSHES);
    pushes
        .into_iter()
        .map(|(x, v, m, _)| {
            let at = x / m;
            let on = Vec3::new(at.x, water.height(at), at.z);
            (origin + on.as_dvec3(), v / m, PUSH_CELL * 0.5, m)
        })
        .collect()
}

/// Seconds for a particle fully under water to soak through.
const SOAK_SECS: f32 = 4.0;
/// How fast wetness spreads along the fabric or strand (wicking), m²/s: a few centimeters past
/// the waterline in the first seconds.
const WICK: f32 = 5e-4;
/// How fast water runs down a hanging wet body, per second, on a vertical link.
const DRAIN: f32 = 0.02;
/// Wetness lost per second in still air at 15 °C.
const DRY: f32 = 0.003;

/// Water shallower than this (m) doesn't count: a film running down a stream's wall reports
/// a surface as high as the wall, and the surface over a body would slope up to meet it.
const MIN_WATER_DEPTH: f32 = 0.05;

/// The water surface over a body (3 × 3 samples across its bounds) in its local frame, or
/// `None` when no water is near. Where a sample falls on dry land (past a stream's bank), the
/// surface carries on level with the water's mean height there: what is on the bank stands
/// above it anyway.
fn water_surface(env: &Env, center: DVec3, radius: f32, origin: DVec3) -> Option<WaterSurface> {
    let sample = |p: DVec3| {
        env.water_query
            .sample(p)
            .filter(|w| w.depth >= MIN_WATER_DEPTH)
    };
    let mid = sample(center)?;
    if mid.surface_height < center.y - f64::from(radius) - 0.25 {
        return None;
    }
    let r = f64::from(radius.max(0.25));
    let mut heights = [None; 9];
    let mut current = Vec3::ZERO;
    let (mut sum, mut wet) = (0.0, 0);
    for (k, h) in heights.iter_mut().enumerate() {
        let p = center + DVec3::new((k % 3) as f64 - 1.0, 0.0, (k / 3) as f64 - 1.0) * r;
        if let Some(w) = sample(p) {
            let y = (w.surface_height - origin.y) as f32;
            *h = Some(y);
            sum += y;
            current += w.velocity;
            wet += 1;
        }
    }
    let level = sum / wet.max(1) as f32;
    let min = (center - origin).as_vec3() - Vec3::new(r as f32, 0.0, r as f32);
    Some(WaterSurface {
        min: Vec2::new(min.x, min.z),
        cell: Vec2::splat(r as f32),
        heights: heights.map(|h| h.unwrap_or(level)),
        current: current / wet.max(1) as f32,
    })
}

/// How fast cloth dries at an air temperature (°C), as a factor on [`DRY`].
pub(crate) fn drying_warmth(temperature_c: f32) -> f32 {
    ((temperature_c + 5.0) / 20.0).clamp(0.3, 2.0)
}

/// Wetness after `dt` out of the water: rain wets it (`rain_mm_h`), wind (m/s) and warmth
/// ([`drying_warmth`]) dry it.
pub(crate) fn in_the_open(wet: f32, dt: f32, rain_mm_h: f32, wind: f32, warmth: f32) -> f32 {
    let gain = rain_mm_h * 0.004;
    let loss = DRY * (1.0 + wind / 4.0) * warmth;
    (wet + dt * (gain - loss)).clamp(0.0, 1.0)
}

/// Wet what is under water or out in the rain, wick it along the body and dry the rest
/// (faster in wind and warmth); soaked particles weigh more.
fn soak(b: &mut SoftBodySim, dt: f32, rain_mm_h: f32, warmth: f32) {
    let n = b.sim.len();
    b.wet.resize(n, 0.0);
    let soak = b.settings.soak;
    if soak <= 0.0 {
        b.wet.iter_mut().for_each(|w| *w = 0.0);
        return;
    }
    let wind = b.wind.length();
    let r = b.sim.params.radius.max(0.005);
    let floor = b.wet_floor.clamp(0.0, 1.0);
    for i in 0..n {
        // As far as it is in the water (across its thickness, as the solver's lift).
        let under = b.sim.water.map_or(0.0, |w| {
            ((w.depth(b.sim.pos[i]) + r) / (2.0 * r)).clamp(0.0, 1.0)
        });
        let w = &mut b.wet[i];
        *w = if under > 0.0 {
            (*w + dt * under / SOAK_SECS).clamp(0.0, 1.0)
        } else {
            in_the_open(*w, dt, rain_mm_h, wind, warmth)
        }
        .max(floor);
    }
    if b.wet.iter().any(|&w| w > 0.0) {
        let up = -b.sim.params.gravity.normalize_or(Vec3::NEG_Y);
        for d in &b.sim.distances {
            let (a, c) = (d.a as usize, d.b as usize);
            let rest = d.rest.max(1e-3);
            // Wicking evens it out; water runs down toward the lower end.
            let mut flow = (b.wet[a] - b.wet[c]) * (WICK * dt / (rest * rest)).min(0.1);
            let slope = ((b.sim.pos[a] - b.sim.pos[c]).dot(up) / rest).clamp(-1.0, 1.0);
            flow += DRAIN
                * dt
                * slope
                * if slope > 0.0 {
                    b.wet[a] * (1.0 - b.wet[c])
                } else {
                    b.wet[c] * (1.0 - b.wet[a])
                };
            b.wet[a] -= flow;
            b.wet[c] += flow;
        }
    }
    // A head of hair: along every strand, as along a rope, and handed to its solver.
    if let Some(tress) = b.sim.tress.as_mut() {
        if b.wet.iter().any(|&w| w > 0.0) {
            let up = -b.sim.params.gravity.normalize_or(Vec3::NEG_Y);
            for strand in &tress.strands {
                let run = strand.first as usize..(strand.first + strand.count) as usize;
                if run.end > n {
                    continue;
                }
                for c in run.start + 1..run.end {
                    let a = c - 1;
                    let rest = tress.verts[c].rest_len.max(1e-3);
                    let mut flow = (b.wet[a] - b.wet[c]) * (WICK * dt / (rest * rest)).min(0.1);
                    let slope = ((b.sim.pos[a] - b.sim.pos[c]).dot(up) / rest).clamp(-1.0, 1.0);
                    flow += DRAIN
                        * dt
                        * slope
                        * if slope > 0.0 {
                            b.wet[a] * (1.0 - b.wet[c])
                        } else {
                            b.wet[c] * (1.0 - b.wet[a])
                        };
                    b.wet[a] -= flow;
                    b.wet[c] += flow;
                }
            }
            tress.wet.clear();
            tress.wet.extend_from_slice(&b.wet);
        } else {
            tress.wet.clear();
        }
    }
    let wet = &b.wet;
    b.sim.set_mass_scales(|i| 1.0 + soak * wet[i]);
    if let Some(c) = b.cloth.as_mut() {
        c.wetness = wet.iter().sum::<f32>() / n.max(1) as f32;
    }
}

/// Whether something has changed for a sleeping body: it was hit or pushed (moving
/// particles), torn, loaded, carried, rained on or reached by water, the wind changed, its
/// person got wetter than it is (`wet_floor`: hair at rest on someone standing still stayed
/// dry when they were soaked), or a collider near it moves.
fn disturbed(b: &SoftBodySim, ctx: &StepContext, wind: Vec3) -> bool {
    let floor = b.wet_floor.clamp(0.0, 1.0);
    if b.carried
        || (floor > 0.0
            && b.settings.soak > 0.0
            && (b.wet.len() < b.sim.len() || b.wet.iter().any(|w| *w < floor)))
        || b.topology_version != b.sleep_topology
        || (wind - b.sleep_wind).length() > SLEEP_WIND
        || b.cloth.as_ref().is_some_and(|c| c.burning > 0)
        || ctx.env.weather.is_raining()
        || ctx.env.water(b.center).is_some()
        || b.sim
            .vel
            .iter()
            .zip(&b.sim.inv_mass)
            .any(|(v, w)| *w > 0.0 && v.length_squared() > SLEEP_SPEED * SLEEP_SPEED)
    {
        return true;
    }
    let reach = b.radius as f64 + WAKE_REACH;
    ctx.loads
        .iter()
        .any(|(feet, _, _)| (*feet - b.center).length() < reach)
        || ctx
            .colliders
            .list
            .iter()
            .any(|c| !b.ignore.contains(&c.entity) && moves_near(b, c))
}

/// Whether `c` moved this step within [`WAKE_REACH`] of the body's bounds: what keeps a body
/// awake, and wakes it asleep.
fn moves_near(b: &SoftBodySim, c: &WorldCollider) -> bool {
    (c.pos - b.center).length() < b.radius as f64 + WAKE_REACH + c.bound()
        && ((c.pos - c.prev_pos).length_squared() > 1e-8 || c.rot.angle_between(c.prev_rot) > 1e-4)
}

/// A ground plane (`n.xyz`, offset; see `Sim::ground`) and the surface it is of.
type Ground = ([f32; 4], Option<SurfaceId>);

fn ground_plane(env: &Env, at: DVec3, origin: DVec3) -> Ground {
    match env.ground(at) {
        Some(g) => {
            let n = g.normal.normalize_or(Vec3::Y);
            let q = (DVec3::new(at.x, g.height, at.z) - origin).as_vec3();
            ([n.x, n.y, n.z, -n.dot(q)], Some(g.surface))
        }
        // No ground: a plane far below.
        None => ([0.0, 1.0, 0.0, 1e6], None),
    }
}

/// The surface under a body's landing at `at` (local): the one plane's, or the plane of
/// the particle nearest it.
fn surface_at(b: &SoftBodySim, at: Vec3) -> Option<SurfaceId> {
    if b.ground_surface.len() <= 1 {
        return b.ground_surface.first().copied().flatten();
    }
    let nearest = b
        .sim
        .pos
        .iter()
        .enumerate()
        .min_by(|x, y| {
            x.1.distance_squared(at)
                .total_cmp(&y.1.distance_squared(at))
        })?
        .0;
    b.ground_surface.get(nearest).copied().flatten()
}

/// Send reaction impulses, smoke, landings and noise to the world.
#[allow(clippy::too_many_arguments)]
pub fn emit_outputs(
    bodies: Query<(Entity, &SoftBodySim)>,
    rigid: Query<&RigidBody>,
    parents: Query<&ChildOf>,
    poses: Query<(&GlobalTransform, Option<&Transform>, Option<&ChildOf>)>,
    mass: Query<&MassProperties>,
    mut apply: MessageWriter<ApplyImpulse>,
    mut smoke: MessageWriter<SmokeEmission>,
    mut contacts: MessageWriter<GroundContact>,
    mut noise: MessageWriter<NoiseEvent>,
    mut water: MessageWriter<WaterDisturbance>,
    mut sums: Local<HashMap<Entity, (Vec3, Vec3)>>,
) {
    sums.clear();
    for (entity, body) in &bodies {
        for &(position, velocity, radius, mass_kg) in &body.out.water {
            water.write(WaterDisturbance {
                position,
                velocity,
                radius,
                mass_kg,
                source: Some(entity),
            });
        }
        for &(target, linear, angular) in &body.out.impulses {
            let s = sums.entry(target).or_default();
            s.0 += linear;
            s.1 += angular;
        }
        for (e, imp, frame_pos) in &body.out.pulls {
            // The frame may be a child of the body (a sail on a boat's rig).
            let Some(carrier) = find_carrier(*e, &parents, &rigid) else {
                continue;
            };
            let Some(t) = world_transform(carrier, &poses) else {
                continue;
            };
            let com = mass.get(carrier).map_or(t.translation(), |m| {
                t.transform_point(m.center_of_mass.as_dvec3())
            });
            let angular = imp.angular + (*frame_pos - com).as_vec3().cross(imp.linear);
            let s = sums.entry(carrier).or_default();
            s.0 += imp.linear;
            s.1 += angular;
        }
        // A burning triangle puffs about 1.5 times a second; a whole curtain alight gives
        // a few hundredths of a kilogram of smoke a second (a dozen smoke grenades at the
        // 2 g a puff it once had).
        for p in &body.out.smoke {
            smoke.write(SmokeEmission {
                position: *p,
                velocity: Vec3::Y * 0.8,
                radius: 0.12,
                mass_kg: 0.000_12,
                temperature_c: 300.0,
                darkness: 0.55,
            });
        }
        if let Some((speed, at, surface)) = body.out.impact {
            let mass = body
                .sim
                .base_inv_mass
                .iter()
                .map(|w| if *w > 0.0 { 1.0 / w } else { 0.0 })
                .sum::<f32>();
            contacts.write(GroundContact {
                position: at,
                normal: Vec3::Y,
                size: [body.radius * 1.4; 2],
                yaw: 0.0,
                load_kg: mass,
                speed,
                kind: ContactKind::Body,
                surface,
                entity: None,
            });
            noise.write(NoiseEvent {
                position: at,
                radius: (speed * 3.0).min(30.0),
                source: None,
            });
        }
    }
    for (e, (linear, angular)) in sums.drain() {
        apply.write(ApplyImpulse {
            entity: e,
            impulse: linear,
            at: None,
            angular,
        });
    }
}

/// Move bridge planks to where the deck is, and take away the planks of bridges that are
/// gone (planks aren't children of their bridge, see [`build_bodies`]).
pub fn drive_planks(
    mut commands: Commands,
    bodies: Query<&SoftBodySim>,
    bridges: Query<(), With<RopeBridge>>,
    mut planks: Query<(Entity, &mut Transform, &BridgePlank)>,
) {
    for body in &bodies {
        let Some(bridge) = body.bridge.as_ref() else {
            continue;
        };
        for ((plank, _, _), &(pos, rot)) in bridge.planks.iter().zip(&bridge.plank_poses) {
            // A deck at rest leaves its planks alone (no write for physics and the renderer).
            if let Ok((_, mut t, _)) = planks.get_mut(*plank)
                && (t.translation != pos || t.rotation != rot)
            {
                t.translation = pos;
                t.rotation = rot;
            }
        }
    }
    for (e, _, plank) in &planks {
        if bridges.get(plank.bridge).is_err() {
            commands.entity(e).despawn();
        }
    }
}
