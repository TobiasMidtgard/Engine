//! The simulation behind the contract: Rapier worlds ("regions") anchored at f64 positions.
//!
//! # Regions
//!
//! Rapier works in `f32`, which is millimeter-precise only within a few kilometers of its
//! origin. The engine's worlds span light-minutes, so every moving thing lives in a
//! [`Region`]: a separate Rapier world whose local origin is an `f64` anchor near the bodies in
//! it. A crate on the Moon and a car on Earth are in different regions and both simulate with
//! full precision.
//!
//! * A moving body joins the nearest region within [`PhysicsSettings::region_radius_m`] / 2 of
//!   it, or starts a new one there.
//! * Each step a region re-centers its anchor on its moving bodies when they drift away from it,
//!   bodies that wander out of its radius (with everything jointed to them) move to another
//!   region, and two regions whose moving bodies come close merge so they can collide.
//! * Static colliders are copied into every region they could touch (Rapier shares the shape
//!   data, so copies are cheap). A static collider far from every region gets a region of its
//!   own so scene queries still find it.
//! * Regions far from every `SimulationFocus` can be frozen
//!   ([`PhysicsSettings::freeze_distance_m`]).

use std::collections::{BTreeMap, HashMap, HashSet};

use engine_core::ecs::entity::{EntityHashMap, EntityHashSet};
use engine_core::math::{DVec3, Mat3, Quat, Vec3};
use engine_core::prelude::*;
use engine_world::SurfaceId;
use engine_world::physics::{
    BodyKind, CharacterController, Collider, ContactEvent, ContactPhase, Joint, JointKind,
    RigidBody, Velocity,
};
use parking_lot::Mutex;
use rapier3d::prelude::{
    Aabb, ActiveCollisionTypes, ActiveEvents, ActiveHooks, ColliderBuilder, ColliderHandle,
    CollisionEvent, CollisionEventFlags, ContactModificationContext, ContactPair, EventHandler,
    ImpulseJointHandle, LockedAxes, MassProperties as RapierMassProperties, MultibodyJointHandle,
    PairFilterContext, PhysicsHooks, PhysicsWorld, Pose, RigidBodyBuilder, RigidBodyHandle,
    RigidBodySet, RigidBodyType, RopeJointBuilder, SharedShape, SoftBodySet, SoftBodyTearEvent,
    SolverFlags,
};

use crate::convert;
use crate::settings::PhysicsSettings;
use crate::step::{HARD_IMPACT_SPEED, SLOW_ROLL_SPEED};

/// The gap a bullet-fast impact's contacts are given, m: just short of touching, where the
/// solver holds a contact rigidly (`ContactFilter::modify_solver_contacts`).
const HARD_IMPACT_GAP: f32 = 1.0e-4;

/// Index of a region in [`Simulation::regions`].
pub type RegionId = u32;

/// One Rapier world with its `f64` anchor. See the [module docs](self).
pub struct Region {
    /// World position of the Rapier origin.
    pub anchor: DVec3,
    pub world: PhysicsWorld,
    /// A fixed body at the local origin: the "world" end of joints attached to nothing.
    pub ground: RigidBodyHandle,
    /// Dynamic and kinematic bodies and characters simulated here.
    pub movers: u32,
    /// Static colliders whose home this region is (it must exist so queries find them).
    pub home_statics: u32,
    /// Static colliders copied into this region.
    pub statics: EntityHashSet,
    /// Too far from every focus to simulate this step.
    pub frozen: bool,
    /// Level of detail, from how near its nearest mover is to a focus ([`crate::lod`]): 0 full,
    /// 1 coarse, 2 half rate.
    pub tier: u8,
    /// Half rate: world time the region has not stepped yet, seconds (it steps every other
    /// frame, and its bodies are drawn moving on in between).
    pub owed_secs: f32,
    /// The shortest substep a body here asks for (`FineSteps`), seconds ([`crate::fine`]).
    pub fine: Option<f32>,
    /// Holds bodies that ask for fine steps and others too (as of the last step).
    pub mixed: bool,
    /// Holds only sleeping bodies, moved out of a region that keeps stepping
    /// ([`Simulation::split_dormant`]): it sits steps out until something here wakes.
    pub dormant: bool,
    /// Every fast body here fell through the ground, as of the last look ([`crate::lod`]):
    /// they don't keep it stepping past the simulation range.
    pub lost: bool,
    /// How far the farthest-reaching body here reaches from its origin, meters (as of the
    /// last step).
    pub reach: f64,
    /// Colliders changed while frozen: refresh the query structures before the next query.
    pub needs_refresh: bool,
    /// This substep, the region's Rapier step spreads over the wide pool (it is the busiest
    /// region; see `step::assign_pools`).
    pub wide: bool,
    /// Collision events from Rapier, drained after every substep.
    pub collector: Collector,
    /// Local bounds of every collider here, refreshed after each step (scene-query culling).
    pub bounds: Option<(Vec3, Vec3)>,
    /// Steps until [`Self::follow_bounds`] measures every collider again.
    pub bounds_clock: u32,
    /// What [`Self::refresh_queries`] took in before the step ended
    /// ([`Self::changes_since_step`]).
    came: Vec<ColliderHandle>,
    came_stale: bool,
    /// Colliders added or moved since the last step, not yet in the query tree.
    pub fresh: Vec<ColliderHandle>,
    /// Bodies Rapier switched off in the step just run because their state went non-finite
    /// (`step::report_quarantine`), for [`Simulation::after_quarantine`].
    pub(crate) quarantined: Vec<Entity>,
    /// Everything moved (the region was re-anchored): refresh the whole query tree.
    pub stale_all: bool,
    /// Articulation links as the last step left them (see [`crate::articulation`]).
    pub links: crate::articulation::Links,
    /// Hidden ropes carrying heavy bodies hung on light chains ([`Simulation::hang_loads`]).
    pub load_lines: Vec<LoadLine>,
    /// Bounds of the convex hulls here at the pose they were measured at: a hull's bounds
    /// visit every point, so they are only measured again when it moves ([`Self::update_bounds`]).
    /// By collider index: generation, pose, shape address and bounds.
    hull_bounds: Vec<Option<(u32, Pose, usize, Aabb)>>,
    /// The awake colliders of the last [`Self::touches`] walk, by collider index: the walk's
    /// stamp, the body's mass and whether the collider can spin ([`Touch::spins`]).
    touch_marks: Vec<(u64, f32, bool)>,
    touch_stamp: u64,
    /// Per collider: the touch stamp when it was in a pending pair (a cheap look before the
    /// pending set's).
    pending_marks: Vec<u64>,
    /// Awake bodies' velocities as the last step began, by body index, stamped with
    /// `step_stamp` ([`Region::note_velocities`]).
    before_step: Vec<(u64, Vec3)>,
    step_stamp: u64,
    /// Fast free bodies' velocities as this left them in Rapier and their true `f64` values
    /// ([`crate::precise`]).
    pub(crate) precise: HashMap<RigidBodyHandle, (Vec3, DVec3)>,
}

/// Contact pairs a worker reads at once in [`Region::touches`] on a wide pool.
const TOUCH_CHUNK: usize = 2048;

/// The contact pairs a substep left for a closer look ([`Region::touches`]), each sorted by
/// collider handles.
#[derive(Default)]
pub(crate) struct Touches {
    /// Pairs where a side is a round shape or an articulation link, and the pushback they owe
    /// ([`crate::rolling::resist`]).
    pub spins: usize,
    pub pushes: Vec<crate::rolling::Resist>,
    /// The pairs waiting to be confirmed as touching ([`Contacts::pending`]) that Rapier has in
    /// contact, with what confirming them needs.
    pub touched: Vec<Touched>,
    /// Hard hits, with the pair's impulse.
    pub hits: Vec<(ColliderHandle, ColliderHandle, f32)>,
}

/// A close pair in contact this substep: Rapier's order of its colliders, its impulse and its
/// deepest point ([`deepest`]).
pub(crate) struct Touched {
    pub pair: (ColliderHandle, ColliderHandle),
    pub impulse: f32,
    pub deepest: Option<(f32, Vec3, Vec3)>,
}

/// A pair of colliders in a fixed order, whichever way round they come.
pub(crate) fn ordered(h1: ColliderHandle, h2: ColliderHandle) -> (ColliderHandle, ColliderHandle) {
    if h1.into_raw_parts() <= h2.into_raw_parts() {
        (h1, h2)
    } else {
        (h2, h1)
    }
}

impl Region {
    fn new(anchor: DVec3, settings: &PhysicsSettings) -> Self {
        let mut world = PhysicsWorld::new();
        if crate::mesh_contacts::enabled() {
            world.narrow_phase = rapier3d::geometry::NarrowPhase::with_query_dispatcher(
                crate::mesh_contacts::MeshContacts,
            );
        }
        world.gravity = Vec3::ZERO;
        settings.apply_to(&mut world.integration_parameters);
        let ground = world.insert_body(RigidBodyBuilder::fixed());
        // Step the empty world once. Rapier builds its persistent islands at a world's first
        // step with time in it (zero-length steps, as resting regions once took, don't): island
        // ids handed out before that build, of bodies migrated out meanwhile, outlived it
        // and indexed past its tables ("index out of bounds" in rapier's `persistent.rs`,
        // a crash in the exe while zones woke).
        world.integration_parameters.dt = 1.0 / 60.0;
        world.step();
        Self {
            anchor,
            world,
            ground,
            movers: 0,
            home_statics: 0,
            statics: EntityHashSet::default(),
            frozen: false,
            tier: 0,
            owed_secs: 0.0,
            fine: None,
            mixed: false,
            dormant: false,
            lost: false,
            reach: 0.0,
            needs_refresh: true,
            wide: false,
            collector: Collector::default(),
            bounds: None,
            fresh: Vec::new(),
            quarantined: Vec::new(),
            stale_all: false,
            links: Default::default(),
            load_lines: Vec::new(),
            hull_bounds: Vec::new(),
            bounds_clock: 0,
            came: Vec::new(),
            came_stale: false,
            touch_marks: Vec::new(),
            touch_stamp: 0,
            pending_marks: Vec::new(),
            before_step: Vec::new(),
            step_stamp: 0,
            precise: HashMap::new(),
        }
    }

    /// The contact pairs of the awake bodies that need a closer look after a substep, from one
    /// pass over them: pairs that can spin or roll ([`crate::rolling`]) and, with `min_speed`,
    /// hard hits ([`Simulation::process_contacts`]). A heap of rocks has thousands of resting
    /// pairs and few of either, and each pair's contact data is scattered in memory, so every
    /// pair is read once: the awake colliders' masses and shapes are noted first.
    /// Note the awake bodies' velocities before a step: a landing faces the way its body was
    /// travelling, before the solver stopped it ([`Simulation::impact_for`]).
    pub(crate) fn note_velocities(&mut self) {
        self.step_stamp += 1;
        let (stamp, world, seen) = (self.step_stamp, &self.world, &mut self.before_step);
        for h in world.islands.active_bodies() {
            let Some(rb) = world.bodies.get(h).filter(|rb| rb.is_dynamic()) else {
                continue;
            };
            let i = h.into_raw_parts().0 as usize;
            if seen.len() <= i {
                seen.resize(i + 1, (0, Vec3::ZERO));
            }
            seen[i] = (stamp, rb.linvel());
        }
    }

    /// A body's velocity as the last step began, if it was awake then.
    fn velocity_before(&self, h: RigidBodyHandle) -> Option<Vec3> {
        self.before_step
            .get(h.into_raw_parts().0 as usize)
            .filter(|v| v.0 == self.step_stamp)
            .map(|v| v.1)
    }

    /// `rolling`: the hard-ground rolling resistance and the surfaces' own. `pending`: the
    /// pairs waiting to be confirmed as touching, [`ordered`].
    pub(crate) fn touches(
        &mut self,
        sub_dt: f32,
        min_speed: Option<f32>,
        rolling: (f32, &MaterialCache),
        pending: &HashSet<(ColliderHandle, ColliderHandle)>,
    ) -> Touches {
        let world = &self.world;
        let g = world.gravity.length();
        self.touch_stamp += 1;
        let stamp = self.touch_stamp;
        let marks = &mut self.touch_marks;
        let pending_marks = &mut self.pending_marks;
        for &(a, b) in pending {
            for h in [a, b] {
                let i = h.into_raw_parts().0 as usize;
                if pending_marks.len() <= i {
                    pending_marks.resize(i + 1, 0);
                }
                pending_marks[i] = stamp;
            }
        }
        let pending_marks = &*pending_marks;
        let maybe_pending =
            |h: ColliderHandle| pending_marks.get(h.into_raw_parts().0 as usize) == Some(&stamp);
        let link = |h: RigidBodyHandle| world.multibody_joints.rigid_body_link(h).is_some();
        let (mut awake, mut bodies) = (Vec::new(), 0usize);
        for h in world.islands.active_bodies() {
            let Some(rb) = world.bodies.get(h).filter(|rb| rb.is_dynamic()) else {
                continue;
            };
            bodies += 1;
            let linked = link(h);
            for &c in rb.colliders() {
                let Some(co) = world.colliders.get(c) else {
                    continue;
                };
                let spins = linked || crate::rolling::rolls(co.shape().shape_type());
                let i = c.into_raw_parts().0 as usize;
                if marks.len() <= i {
                    marks.resize(i + 1, (0, 0.0, false));
                }
                marks[i] = (stamp, rb.mass(), spins);
                awake.push(c);
            }
        }
        // A side's mass (infinite unless dynamic) and whether it spins: awake ones were noted
        // above, the rest (fixed, kinematic or asleep) are looked up.
        let noted = |h: ColliderHandle| {
            marks
                .get(h.into_raw_parts().0 as usize)
                .filter(|m| m.0 == stamp)
                .map(|m| (m.1, m.2))
        };
        let lookup = |h: ColliderHandle| {
            let co = world.colliders.get(h)?;
            let body = co.parent().and_then(|b| Some((b, world.bodies.get(b)?)));
            let mass = body
                .filter(|(_, rb)| rb.is_dynamic())
                .map_or(f32::INFINITY, |(_, rb)| rb.mass());
            let spins = crate::rolling::rolls(co.shape().shape_type())
                || body.is_some_and(|(b, _)| link(b));
            Some((mass, spins))
        };
        let mut out = Touches::default();
        if awake.is_empty() {
            return out;
        }
        let look = |out: &mut Touches,
                    pair: &ContactPair,
                    (m1, s1): (f32, bool),
                    (m2, s2): (f32, bool)| {
            if !pair.has_any_active_contact() {
                return;
            }
            let key = (pair.collider1, pair.collider2);
            if maybe_pending(key.0)
                && maybe_pending(key.1)
                && pending.contains(&ordered(key.0, key.1))
            {
                out.touched.push(Touched {
                    pair: key,
                    impulse: pair.total_impulse_magnitude(),
                    deepest: deepest(world, pair),
                });
            }
            if s1 || s2 {
                out.spins += 1;
                crate::rolling::resist(world, pair, rolling.0, rolling.1, &mut out.pushes);
            }
            // A hit: an impulse that changes the lighter dynamic side's speed (the one it
            // changes most) by `min_speed` beyond holding it up.
            if let Some(min_speed) = min_speed {
                let impulse = pair.total_impulse_magnitude();
                if impulse / m1.min(m2).max(1e-3) - g * sub_dt >= min_speed {
                    out.hits.push((key.0, key.1, impulse));
                }
            }
        };
        if bodies * 4 >= self.movers as usize {
            // Much of the region is awake: read every pair in the order they are stored,
            // skipping those with no awake side (cheaper than hopping from collider to
            // collider through the contact graph).
            let read = |out: &mut Touches, pairs: &[&ContactPair]| {
                for pair in pairs {
                    let (n1, n2) = (noted(pair.collider1), noted(pair.collider2));
                    if n1.is_none() && n2.is_none() {
                        continue;
                    }
                    let (Some(a), Some(b)) = (
                        n1.or_else(|| lookup(pair.collider1)),
                        n2.or_else(|| lookup(pair.collider2)),
                    ) else {
                        continue;
                    };
                    look(out, pair, a, b);
                }
            };
            let pairs: Vec<&ContactPair> = world.narrow_phase.contact_pairs().collect();
            // A busy region's pairs are read in chunks on the pool its step ran on (only the
            // wide pool has more than one thread), and joined back in order.
            match world.physics_pipeline.thread_pool() {
                Some(pool) if pool.current_num_threads() > 1 && pairs.len() >= 2 * TOUCH_CHUNK => {
                    use rayon::prelude::*;
                    let parts: Vec<Touches> = pool.install(|| {
                        pairs
                            .par_chunks(TOUCH_CHUNK)
                            .map(|chunk| {
                                let mut part = Touches::default();
                                read(&mut part, chunk);
                                part
                            })
                            .collect()
                    });
                    for part in parts {
                        out.spins += part.spins;
                        out.pushes.extend(part.pushes);
                        out.touched.extend(part.touched);
                        out.hits.extend(part.hits);
                    }
                }
                _ => read(&mut out, &pairs),
            }
        } else {
            // Only the awake colliders' pairs; one with two awake sides from its first.
            for c in awake {
                for pair in world.narrow_phase.contact_pairs_with(c) {
                    let (n1, n2) = (noted(pair.collider1), noted(pair.collider2));
                    if n1.is_some() && n2.is_some() && pair.collider1 != c {
                        continue;
                    }
                    let (Some(a), Some(b)) = (
                        n1.or_else(|| lookup(pair.collider1)),
                        n2.or_else(|| lookup(pair.collider2)),
                    ) else {
                        continue;
                    };
                    look(&mut out, pair, a, b);
                }
            }
        }
        // The narrow phase runs on several threads: sort so results don't depend on timing.
        let raw = |h: ColliderHandle| h.into_raw_parts();
        out.hits.sort_unstable_by_key(|&(a, b, _)| (raw(a), raw(b)));
        out
    }

    /// Speed of the fastest awake body here, m/s.
    pub fn fastest(&self) -> f32 {
        let w = &self.world;
        w.islands
            .active_bodies()
            .filter_map(|h| w.bodies.get(h))
            .map(|b| b.linvel().length())
            .fold(0.0, f32::max)
    }

    /// World position → this region's local `f32` coordinates.
    pub fn local(&self, p: DVec3) -> Vec3 {
        (p - self.anchor).as_vec3()
    }

    /// Local coordinates → world position.
    pub fn global(&self, v: Vec3) -> DVec3 {
        self.anchor + v.as_dvec3()
    }

    /// World-space bounds of everything in this region (from the broad phase), if any.
    pub fn world_bounds(&self) -> Option<(DVec3, DVec3)> {
        self.bounds
            .map(|(lo, hi)| (self.global(lo), self.global(hi)))
    }

    /// Put colliders added or moved since the last step into the query tree now (the step
    /// would only do it after characters looked for the ground under them).
    pub fn refresh_queries(&mut self) {
        let w = &mut self.world;
        let params = w.integration_parameters;
        let handles: Vec<ColliderHandle> = if self.stale_all {
            w.colliders.iter().map(|(h, _)| h).collect()
        } else {
            std::mem::take(&mut self.fresh)
        };
        // (The step's end still learns of them: [`Self::changes_since_step`].)
        self.came_stale |= self.stale_all;
        if !self.stale_all {
            self.came.extend_from_slice(&handles);
        }
        for h in handles {
            if let Some(c) = w.colliders.get(h) {
                let aabb = c.compute_broad_phase_aabb(&params, &w.bodies);
                w.broad_phase.set_aabb(&params, h, aabb);
            }
        }
        self.queries_refreshed();
    }

    /// Colliders that came (or moved) in since the last step ended, and whether the region was
    /// re-anchored, including those [`Self::refresh_queries`] already put in the query tree;
    /// forgotten as they are told.
    pub fn changes_since_step(&mut self) -> (bool, Vec<ColliderHandle>) {
        let mut came = std::mem::take(&mut self.came);
        came.extend_from_slice(&self.fresh);
        let stale = std::mem::take(&mut self.came_stale) || self.stale_all;
        (stale, came)
    }

    /// The query tree is up to date (after a step or a refresh).
    pub fn queries_refreshed(&mut self) {
        self.fresh.clear();
        self.stale_all = false;
    }

    /// Grow [`Self::bounds`] by the colliders `added` (a region that doesn't step: what left
    /// it leaves the bounds a little wide, which culling only errs safe on).
    pub fn extend_bounds(&mut self, added: &[ColliderHandle]) {
        for h in added {
            if let Some(c) = self.world.colliders.get(*h) {
                let a = c.compute_aabb();
                self.bounds = Some(match self.bounds {
                    None => (a.mins, a.maxs),
                    Some((lo, hi)) => (lo.min(a.mins), hi.max(a.maxs)),
                });
            }
        }
    }

    /// After a step: grow [`Self::bounds`] by what moved in it (the awake bodies' colliders) and
    /// by `fresh`, the colliders that came in, and recompute them from every collider only every
    /// [`BOUNDS_EVERY`] steps or after the region was re-anchored (`stale`). Walking all of a
    /// region's ~1,600 colliders every step (the terrain tiles and scenery are most of them,
    /// and never move) was 0.5-0.8 ms a step on 4 cores. In between they only err wide, which
    /// culling errs safe on, as Rapier's own broad phase keeps loose boxes.
    pub fn follow_bounds(&mut self, stale: bool, fresh: &[ColliderHandle]) {
        if stale || self.bounds.is_none() || self.bounds_clock == 0 {
            self.bounds_clock = BOUNDS_EVERY;
            self.update_bounds();
            return;
        }
        self.bounds_clock -= 1;
        let moved: Vec<ColliderHandle> = self
            .world
            .islands
            .active_bodies()
            .filter_map(|h| self.world.bodies.get(h))
            .flat_map(|rb| rb.colliders().iter().copied())
            .chain(fresh.iter().copied())
            .collect();
        self.extend_bounds(&moved);
    }

    /// Recompute [`Self::bounds`] from the colliders.
    pub fn update_bounds(&mut self) {
        let hulls = &mut self.hull_bounds;
        self.bounds = self.world.colliders.iter().fold(None, |acc, (h, c)| {
            let a = if c.shape().as_convex_polyhedron().is_some() {
                // Measured again when it moves or gets a new shape.
                let (i, generation) = h.into_raw_parts();
                let (pose, shape) = (*c.position(), c.shape() as *const _ as *const () as usize);
                if hulls.len() <= i as usize {
                    hulls.resize(i as usize + 1, None);
                }
                let slot = &mut hulls[i as usize];
                match *slot {
                    Some((g, at, was, a)) if g == generation && at == pose && was == shape => a,
                    _ => {
                        let a = c.compute_aabb();
                        *slot = Some((generation, pose, shape, a));
                        a
                    }
                }
            } else {
                c.compute_aabb()
            };
            Some(match acc {
                None => (a.mins, a.maxs),
                Some((lo, hi)) => (lo.min(a.mins), hi.max(a.maxs)),
            })
        });
    }
}

/// Steps between [`Region::follow_bounds`]'s full measures of a region's colliders.
pub const BOUNDS_EVERY: u32 = 30;

/// Collects Rapier collision events during a step.
#[derive(Default)]
pub struct Collector(pub Mutex<Vec<CollisionEvent>>);

impl EventHandler for Collector {
    fn handle_collision_event(
        &self,
        _bodies: &RigidBodySet,
        _colliders: &rapier3d::prelude::ColliderSet,
        event: CollisionEvent,
        _contact_pair: Option<&ContactPair>,
    ) {
        self.0.lock().push(event);
    }

    fn handle_contact_force_event(
        &self,
        _dt: f32,
        _bodies: &RigidBodySet,
        _colliders: &rapier3d::prelude::ColliderSet,
        _contact_pair: &ContactPair,
        _total_force_magnitude: f32,
    ) {
    }

    fn handle_soft_body_tear_event(&self, _soft_bodies: &SoftBodySet, _event: &SoftBodyTearEvent) {}
}

/// A dynamic or kinematic body.
pub struct BodyEntry {
    pub region: RegionId,
    pub handle: RigidBodyHandle,
    pub kind: BodyKind,
    pub desc: RigidBody,
    /// Parent entity in the ECS hierarchy (bodies are normally roots).
    pub parent: Option<Entity>,
    /// The `Transform` this backend last wrote (local to `parent`), to tell gameplay
    /// teleports apart from our own writes.
    pub written: Option<(DVec3, Quat)>,
    /// The `Velocity` this backend last wrote.
    pub written_velocity: Option<Velocity>,
    /// Gameplay force (N) and torque (N·m), world axes, and the world point the force acts at.
    pub external: (Vec3, Vec3, Option<DVec3>),
    /// This body's time rate relative to the world (from `LocalTimeScale`).
    pub time_factor: f32,
    /// Forces currently set on the Rapier body (to know when they must be reset).
    pub forces_set: bool,
    /// Moved by gameplay through `Velocity` (kinematic) rather than `Transform`.
    pub kinematic_by_velocity: bool,
    /// Where gameplay last put this kinematic body through its `Transform` (region-local):
    /// the substeps of the next step carry it there evenly.
    pub kinematic_goal: Option<Pose>,
    /// Was asleep after the last step (its Transform needs no write).
    pub was_sleeping: bool,
    /// Mass properties need writing back.
    pub mass_dirty: bool,
    /// The water's level (`-inf` when dry) and current at this body when it was last seen
    /// asleep, to wake it when the water changes (`step::wake_for_water`).
    pub water_mark: Option<(f64, Vec3)>,
    /// How far its colliders reach from its origin, meters (never shrinks).
    pub reach: f32,
    /// Where an awake body was last found clear of the water (no water there, or well above
    /// it), and the substeps left before the water is looked at again (`step::prepare_forces`).
    pub dry: Option<(DVec3, u8)>,
    /// The longest substep it asks for (`FineSteps`), seconds.
    pub fine: Option<f32>,
    /// Given its `TransformInterpolation` by the step, which takes it off while the body
    /// sleeps (`step::physics_write_back`).
    pub interpolated: bool,
}

/// A collider: attached to a body, or static (copied into every region it can touch).
pub struct ColliderEntry {
    /// Owning dynamic/kinematic body, `None` for static colliders.
    pub body: Option<Entity>,
    pub desc: Collider,
    pub shape: SharedShape,
    /// Static: world pose and bounding radius around it.
    pub world_pose: (DVec3, Quat),
    pub radius: f64,
    /// Static: the region that must exist for it (its home).
    pub home: Option<RegionId>,
    /// Static: the fixed body entity it belongs to (itself or an ancestor), if any.
    pub owner: Option<Entity>,
    /// Rapier colliders for it: one for attached colliders, one per region for statics.
    pub handles: Vec<(RegionId, ColliderHandle)>,
}

/// A joint between two bodies (or a body and the world).
pub struct JointEntry {
    pub desc: Joint,
    /// Region and Rapier handle once created.
    pub created: Option<(RegionId, JointHandle)>,
    /// (static collider, body) pairs this joint keeps apart (see [`Simulation::no_contact`]).
    pub no_contact: Vec<(Entity, Entity)>,
    /// The rest pose, fixed when the joint is first made (so a door carried into another region
    /// keeps its limits): body A's rotation seen from side B (B's body space, or the world's
    /// axes when B is the world or a static body).
    pub rest: Option<Quat>,
    /// Breaks above this torque, N·m ([`crate::BreakTorque`]).
    pub break_torque: Option<f32>,
}

impl JointEntry {
    pub fn new(desc: Joint) -> Self {
        Self {
            desc,
            created: None,
            no_contact: Vec::new(),
            rest: None,
            break_torque: None,
        }
    }

    /// Whether this joint can break (by force or by torque). Breakable joints stay constraint
    /// joints, whose forces the solver reports, and are never articulated.
    pub fn breakable(&self) -> bool {
        self.desc.break_force.is_some() || self.break_torque.is_some()
    }

    /// A breakable fixed joint, held by capped motors ([`convert::yielding`]).
    pub fn yields(&self) -> bool {
        self.breakable() && matches!(self.desc.kind, JointKind::Fixed)
    }
}

/// Joints by the entities they hold ([`Simulation::joint_graph`]).
pub type JointGraph = EntityHashMap<Vec<Entity>>;

/// How a joint lives in Rapier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointHandle {
    /// A constraint the solver pulls together each step: joints to the world or to kinematic
    /// bodies, ropes, springs, breakable joints and loops.
    Impulse(ImpulseJointHandle),
    /// A link of an articulation (reduced coordinates, see [`crate::articulation`]): body B
    /// only moves along the joint's free axes, so the joint cannot stretch. A ball joint's cone
    /// limit is a separate constraint.
    Articulated {
        link: MultibodyJointHandle,
        cone: Option<ImpulseJointHandle>,
    },
}

impl JointHandle {
    /// Take the joint out of `world`.
    pub fn remove(self, world: &mut PhysicsWorld, wake: bool) {
        match self {
            Self::Impulse(h) => {
                world.impulse_joints.remove(h, wake);
            }
            Self::Articulated { link, cone } => {
                if world
                    .multibody_joints
                    .get(link)
                    .is_some_and(|(_, id)| id != 0)
                {
                    world.multibody_joints.remove(link, wake);
                }
                if let Some(c) = cone {
                    world.impulse_joints.remove(c, wake);
                }
            }
        }
    }

    pub fn impulse(self) -> Option<ImpulseJointHandle> {
        match self {
            Self::Impulse(h) => Some(h),
            Self::Articulated { .. } => None,
        }
    }
}

/// A kinematic character capsule.
pub struct CharacterEntry {
    pub region: RegionId,
    pub body: RigidBodyHandle,
    pub collider: ColliderHandle,
    pub desc: CharacterController,
    /// Translation this backend last wrote.
    pub written: Option<DVec3>,
    /// The moving body the character stood on before this step, and that body's pose then.
    pub platform: Option<(RigidBodyHandle, Pose)>,
    /// Desired velocity this step and its time step (set before moving).
    pub desired: Vec3,
    /// The character's own time step (`Time::delta_for` its `LocalTimeScale`).
    pub dt: f32,
    /// The world's time step, for the platform under the character.
    pub world_dt: f32,
    pub state: engine_world::physics::CharacterState,
    /// Standing still on fixed ground where its last full move left it: that place, and the
    /// steps it may skip its move before it looks again ([`crate::character`]).
    pub rest: Option<(Vec3, u8)>,
}

/// What the step produced for one body, to write back into the ECS.
pub struct BodyWrite {
    pub entity: Entity,
    pub translation: DVec3,
    pub rotation: Quat,
    pub velocity: Velocity,
    /// Asleep after this step.
    pub asleep: bool,
}

/// A contact that started with a real impact (for footsteps, dents, noise).
#[derive(Debug, Clone, Copy)]
pub struct Impact {
    pub event: ContactEvent,
    /// The moving body that hit something, its mass and the other side's surface.
    pub body: Entity,
    pub mass: f32,
    pub other_static: bool,
    pub other_surface: SurfaceId,
    /// Contact normal pointing from the other side toward the mover.
    pub normal: Vec3,
    pub tangent_speed: f32,
    pub size: [f32; 2],
    /// Horizontal direction the contact runs along: the travel when sliding, else the shape's
    /// longest lying axis.
    pub forward: Vec3,
}

/// Contact bookkeeping: Rapier reports pairs as soon as they are close (speculative contacts);
/// the contract wants "started touching". A pair is pending until the solver pushes it apart
/// or it actually touches, then `Started` is sent with that step's impulse.
#[derive(Default)]
pub struct Contacts {
    /// Close pairs not yet touching: key → (region, handle1, handle2).
    pub pending: BTreeMap<(Entity, Entity), (RegionId, ColliderHandle, ColliderHandle)>,
    /// Touching pairs we reported: key → (a, b, sensor).
    pub touching: BTreeMap<(Entity, Entity), (Entity, Entity, bool)>,
    /// Pairs to re-check after a collider was rebuilt or moved between regions.
    pub recheck: Vec<(Entity, Entity)>,
    pub out: Vec<ContactEvent>,
    pub impacts: Vec<Impact>,
    /// Touching pairs whose last substep pushed hard enough to count as a hit (see
    /// [`Simulation::rehits`]): a hit is reported when a pair starts pushing that hard.
    pub hitting: BTreeMap<(Entity, Entity), RegionId>,
    /// Pairs gone pending this substep, before [`Region::touches`] could see them.
    pub fresh: Vec<(Entity, Entity)>,
    /// Colliders rebuilt since their pairs were last looked at
    /// ([`Simulation::tidy_rebuilt_contacts`]): a zone's 700 statics placed again each scanned
    /// every pair (7,000 touching in the proving ground's region), 5-50 ms of a sync.
    pub rebuilt: EntityHashSet,
}

/// An articulated group counts as this much nearer when the articulation budget ranks groups
/// (`Simulation::budget_articulations`), so groups at about the same distance don't swap back
/// and forth.
const KEEP_PLACE: f64 = 0.8;

/// A jointed group moving faster than this (its fastest point, m/s) may be articulated
/// ([`Simulation::budget_articulations`]): a ragdoll falling, tumbling or thrown.
pub const STIR_SPEED: f32 = 2.5;

/// An articulated group slower than this lets go of its place, m/s
/// ([`Simulation::budget_articulations`]).
pub const CALM_SPEED: f32 = 1.0;

/// Steps between two looks of the articulation budget (it also looks whenever joints are made).
pub const BUDGET_EVERY: u32 = 6;

/// The contact pair of colliders `h1` and `h2`. Rapier finds it by walking the first
/// collider's pairs, and a fixed one (the ground under a yard) can have thousands, which made
/// each lookup cost microseconds: walk from a moving side.
pub(crate) fn pair_between(
    world: &PhysicsWorld,
    h1: ColliderHandle,
    h2: ColliderHandle,
) -> Option<&ContactPair> {
    let moving = |h: ColliderHandle| {
        world
            .colliders
            .get(h)
            .and_then(|c| c.parent())
            .and_then(|b| world.bodies.get(b))
            .is_some_and(|b| !b.is_fixed())
    };
    if moving(h1) {
        world.narrow_phase.contact_pair(h1, h2)
    } else {
        world.narrow_phase.contact_pair(h2, h1)
    }
}

fn pair_key(a: Entity, b: Entity) -> (Entity, Entity) {
    if a < b { (a, b) } else { (b, a) }
}

/// Everything the backend knows. Shared (behind a lock) with [`crate::queries`].
#[derive(Default)]
pub struct Simulation {
    /// How long Rapier's part of the last step took (`physics_simulate`), ms: a step quicker
    /// than [`PhysicsSettings::overlap_min_ms`] isn't run beside the frame.
    pub last_simulate_ms: f64,
    pub regions: Vec<Option<Region>>,
    pub bodies: EntityHashMap<BodyEntry>,
    pub colliders: EntityHashMap<ColliderEntry>,
    pub joints: EntityHashMap<JointEntry>,
    pub characters: EntityHashMap<CharacterEntry>,
    pub contacts: Contacts,
    pub settings: PhysicsSettings,
    /// How loaded the step is, and how far big simulations degrade for it (`crate::budget`).
    pub load: crate::budget::Load,
    /// Friction and restitution per surface material.
    pub materials: MaterialCache,
    /// Joints that broke this step (to despawn).
    pub broken_joints: Vec<Entity>,
    /// Body writes produced by the last step.
    pub writes: Vec<BodyWrite>,
    /// Length of the last substep, seconds (turns impulses into forces for debug drawing).
    pub last_sub_dt: f32,
    /// (static collider, body) pairs that must not touch: the body is jointed to the static's
    /// fixed body with `collide_connected: false`. Rapier filters contacts between two jointed
    /// bodies by itself, but statics are bare colliders and joints pin to the region's ground
    /// body, so [`ContactFilter`] does it for them. Counts joints asking.
    pub no_contact: HashMap<(Entity, Entity), u32>,
    /// Static colliders that take part in [`Self::no_contact`] (their copies run the filter).
    pub filtered_statics: EntityHashSet,
    /// Meshes that float bodies ([`crate::buoyancy`]), by shape.
    pub hulls: crate::buoyancy::HullCache,
    /// The water's answers this step, shared by its substeps and floating bodies.
    pub water_cache: crate::buoyancy::WaterCache,
    /// Bodies whose jointed group lost a joint or a body, to articulate again if it can now
    /// ([`Self::rearticulate`]).
    pub regroup: Vec<Entity>,
    /// Bodies of jointed groups the articulation budget holds to constraint joints
    /// ([`Self::budget_articulations`]).
    pub held: EntityHashSet,
    /// Bodies whose jointed group gained or lost a joint or a body, to hang its loads again
    /// ([`Self::hang_loads`]).
    pub rehang: Vec<Entity>,
    /// Bodies with forces of their own set in Rapier (`BodyEntry::forces_set`), so a step
    /// reaches the sleeping ones among them without visiting every body.
    pub forced: EntityHashSet,
    /// Steps since the articulation budget last looked.
    pub budget_clock: u32,
    /// Steps since the water under sleeping bodies was last looked at.
    pub water_clock: u32,
    /// Steps since far movers were last split off into coarse regions ([`crate::lod`]).
    pub lod_clock: u32,
    /// The world's `SimulationRange`: regions past it rest ([`crate::lod::REST`]).
    pub range: Option<engine_world::SimulationRange>,
    /// The world's ground as of the last step (to tell a body fallen through it from one
    /// travelling, [`crate::lod`]).
    pub ground: Option<engine_world::Ground>,
    /// Bodies told to rest (the proving ground's stations nobody is near): held asleep, and
    /// kinematic ones still, every step.
    pub resting: EntityHashSet,
    /// Bodies held asleep until the ground under them loads ([`crate::grounding`]).
    pub ungrounded: EntityHashSet,
    /// Held bodies (`resting`, `ungrounded`) whose gravity is off while held, given back once
    /// they are let go (`step::hold_resting`).
    pub weightless: EntityHashSet,
    /// Bodies of far regions told to settle sooner ([`Simulation::settle_far`]), woken and
    /// given the usual rule back when their region comes near again.
    pub far_settling: EntityHashSet,
    /// Bodies whose mass may have changed since the last write back (their
    /// `BodyEntry::mass_dirty` set), so it looks at these, not every body.
    pub(crate) mass_changed: Vec<Entity>,
    /// Bodies the next write back looks at besides each region's awake ones: those awake at
    /// the last write back (to write them once more as they fall asleep) and new ones.
    pub(crate) write_next: Vec<Entity>,
    /// Inputs refused for being non-finite, by entity and component, so each is logged once
    /// ([`Simulation::takes`]).
    pub(crate) refused: HashSet<(Entity, &'static str)>,
    /// Bodies whose `Transform` was non-finite when they were to be made: made once it is
    /// finite (`physics_sync`).
    pub(crate) unplaced: Vec<Entity>,
    /// Bodies Rapier switched off because their state went non-finite, until their owner
    /// places them again ([`Simulation::after_quarantine`]). Their joints wait with them.
    pub(crate) switched_off: EntityHashSet,
    /// Bodies switched off (`true`) or back on (`false`) since the last write back, which
    /// gives or takes their `SwitchedOff` marker.
    pub(crate) off_marks: Vec<(Entity, bool)>,
    /// Static colliders whose shape is being built off the frame ([`crate::shape_jobs`]).
    pub(crate) pending_statics: crate::shape_jobs::PendingStatics,
    /// Bodies and characters near a static still being built, held until it is there
    /// ([`crate::shape_jobs`]), with the velocity (linear, angular) each had, given back when
    /// let go.
    pub(crate) held_for_shapes: EntityHashMap<(Vec3, Vec3)>,
}

/// Rapier hooks: drop the contacts listed in [`Simulation::no_contact`], and keep round bodies
/// spinning on their axis from bumping over edges they roll across (see `modify_solver_contacts`).
pub struct ContactFilter<'a> {
    pub no_contact: &'a HashMap<(Entity, Entity), u32>,
    /// Length of the substep being solved, seconds (0 when only detecting collisions).
    pub dt: f32,
}

impl PhysicsHooks for ContactFilter<'_> {
    /// Rapier keeps contacts up to 2 cm before two shapes touch, and the solver acts on such a
    /// contact when the gap would close within the substep, judged by the velocity of the
    /// body's point at the contact. For a body spinning about its own axis of symmetry (a rolling
    /// ball, barrel or wheel) that misleads: the point just ahead of the one it rests on dives
    /// toward the ground at up to `ω·r`, yet the surface there doesn't move, the next point
    /// takes its place. A rolling body meets such a contact at every new triangle of terrain or
    /// a mesh, and the solver stops its "fall" with a kick: a barrel rolling at 8 m/s jumped
    /// 20 cm. So each contact's gap is moved by the closing speed the symmetric spin alone
    /// adds, which leaves the gap closing as fast as the shape itself moves.
    ///
    /// Bullet-fast impacts are made hard. Rapier's contacts give a little once shapes touch (the
    /// contact stiffness), which at a bullet's speed is a lot: a ball at 1000 m/s sank 5 cm into
    /// a board before stopping, past the middle of a 2 cm board, and the next fresh contact
    /// pushed it out the far side. A contact closing faster than [`HARD_IMPACT_SPEED`] is
    /// given as just short of touching, which the solver holds rigidly, so the ball stops where
    /// it meets the board.
    ///
    /// Only colliders that spin fast, move bullet-fast or are small get this hook
    /// (`step::refresh_contact_hooks`).
    fn modify_solver_contacts(&self, ctx: &mut ContactModificationContext) {
        if self.dt <= 0.0 {
            return;
        }
        let spin = |c: ColliderHandle, b: Option<RigidBodyHandle>| {
            let (collider, body) = (ctx.colliders.get(c)?, ctx.bodies.get(b?)?);
            crate::rolling::symmetric_spin(collider, body)
                .filter(|(w, _, r)| w.length() * r >= SLOW_ROLL_SPEED)
        };
        let (s1, s2) = (
            spin(ctx.collider1, ctx.rigid_body1),
            spin(ctx.collider2, ctx.rigid_body2),
        );
        let bodies = ctx.bodies;
        let (b1, b2) = (
            ctx.rigid_body1.and_then(|b| bodies.get(b)),
            ctx.rigid_body2.and_then(|b| bodies.get(b)),
        );
        let fast = |b: Option<&rapier3d::prelude::RigidBody>| {
            b.is_some_and(|b| b.linvel().length() > HARD_IMPACT_SPEED)
        };
        let impact = fast(b1) || fast(b2);
        if s1.is_none() && s2.is_none() && !impact {
            return;
        }
        let Some(m) = ctx.rigid_mut() else {
            return;
        };
        let n = *m.normal;
        let surface = |s: Option<(Vec3, Vec3, f32)>, p: Vec3| {
            s.map_or(Vec3::ZERO, |(w, on_axis, _)| w.cross(p - on_axis))
        };
        let velocity = |b: Option<&rapier3d::prelude::RigidBody>, p: Vec3| {
            b.map_or(Vec3::ZERO, |b| b.velocity_at_point(p))
        };
        for c in m.solver_contacts.iter_mut() {
            // The anchors are world points here; `n` points from collider 1 to collider 2.
            let closing = (surface(s1, c.anchor1) - surface(s2, c.anchor2)).dot(n);
            c.dist += closing * self.dt;
            if impact
                && (velocity(b1, c.anchor1) - velocity(b2, c.anchor2)).dot(n) > HARD_IMPACT_SPEED
            {
                c.dist = c.dist.max(HARD_IMPACT_GAP);
            }
        }
    }

    fn filter_contact_pair(&self, ctx: &PairFilterContext) -> Option<SolverFlags> {
        let apart = |collider: ColliderHandle, body: Option<RigidBodyHandle>| {
            let (Some(c), Some(b)) = (ctx.colliders.get(collider), body) else {
                return false;
            };
            let body = Entity::from_bits(ctx.bodies[b].user_data as u64);
            self.no_contact
                .contains_key(&(convert::entity_of(c.user_data), body))
        };
        if apart(ctx.collider1, ctx.rigid_body2) || apart(ctx.collider2, ctx.rigid_body1) {
            None
        } else {
            Some(SolverFlags::default())
        }
    }
}

/// Friction, restitution and extra rolling resistance (soft ground) of each `SurfaceMaterials`
/// entry, copied when the table changes.
#[derive(Clone, Default)]
pub struct MaterialCache(pub Vec<(f32, f32, f32)>);

impl MaterialCache {
    fn entry(&self, id: SurfaceId) -> (f32, f32, f32) {
        self.0
            .get(id.0 as usize)
            .or_else(|| self.0.first())
            .copied()
            .unwrap_or((0.7, 0.1, 0.0))
    }

    pub fn get(&self, id: SurfaceId) -> (f32, f32) {
        let (f, r, _) = self.entry(id);
        (f, r)
    }

    /// Rolling resistance a surface adds on top of `PhysicsSettings::rolling_resistance`.
    pub fn rolling(&self, id: SurfaceId) -> f32 {
        self.entry(id).2
    }
}

/// Contact distance under which a close pair counts as touching, meters.
const TOUCH_DISTANCE: f32 = 0.01;

/// A region keeps a static's copy until the static is this many times its reach away.
const STATIC_KEEP: f64 = 1.2;

impl Simulation {
    // ------------------------------------------------------------------ regions

    /// Is `e`'s body moving and awake (not fixed, not asleep)?
    pub(crate) fn is_awake(&self, e: Entity) -> bool {
        self.bodies.get(&e).is_some_and(|b| {
            self.regions
                .get(b.region as usize)
                .and_then(|r| r.as_ref())
                .and_then(|r| r.world.bodies.get(b.handle))
                .is_some_and(|rb| !rb.is_fixed() && !rb.is_sleeping())
        })
    }

    pub fn region(&self, id: RegionId) -> &Region {
        self.regions[id as usize].as_ref().expect("live region")
    }

    pub fn region_mut(&mut self, id: RegionId) -> &mut Region {
        self.regions[id as usize].as_mut().expect("live region")
    }

    pub fn live_regions(&self) -> impl Iterator<Item = (RegionId, &Region)> {
        self.regions
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.as_ref().map(|r| (i as RegionId, r)))
    }

    pub(crate) fn live_region_ids(&self) -> Vec<RegionId> {
        self.live_regions().map(|(i, _)| i).collect()
    }

    /// Nearest region whose anchor is within `max` meters of `p`.
    /// The nearest region within `max` of `p` for a mover: not a dormant one, which a mover
    /// joining would wake whole (the fortress's fresh debris joined the dormant yard 200 m off).
    fn nearest_region(&self, p: DVec3, max: f64) -> Option<RegionId> {
        self.live_regions()
            .filter(|(_, r)| !r.dormant)
            .map(|(id, r)| (id, r.anchor.distance(p)))
            .filter(|(_, d)| *d <= max)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// The region a new mover at `p` belongs to (created if needed): the nearest at full
    /// detail (and without fine steps) in reach, or else the nearest in reach (a far one splits off again,
    /// [`crate::lod`]).
    /// Whether gameplay's `what` (a component or message) for `e` can be used: `finite` says
    /// it holds no NaN and no infinity. One that does is dropped by the caller, and the first
    /// from each entity is logged here with who sent what. Inside Rapier a non-finite number
    /// spreads through everything in contact within one step and gets all of it switched off
    /// ([`crate::step`]'s quarantine report): a ragdoll's bad force took the hero standing
    /// beside it (2026-12-22).
    pub(crate) fn takes(&mut self, e: Entity, what: &'static str, finite: bool) -> bool {
        if finite {
            return true;
        }
        if self.refused.len() >= 4096 {
            self.refused.clear();
        }
        if self.refused.insert((e, what)) {
            engine_core::log::warn!(
                "physics: {e:?} was given a non-finite {what} (NaN or infinite); dropped"
            );
        }
        false
    }

    /// Bodies Rapier switched off in the step just run because their state went non-finite:
    /// they stay where they were, still, until their owner places them again (a finite
    /// `Transform` write switches a body back on, `physics_sync`). Their joints are taken out
    /// and made again once both ends are back: what the solver kept for them (an
    /// articulation's coordinates, a joint's last impulses) is non-finite too, and an
    /// articulation left in wrote its NaN poses over the bodies after every step, so a frozen
    /// ragdoll's parts read NaN to everything else (2026-12-22).
    pub(crate) fn after_quarantine(&mut self, entities: &[Entity]) {
        let mut off = EntityHashSet::default();
        for e in entities {
            if self.bodies.contains_key(e) {
                off.insert(*e);
                self.write_next.push(*e);
                self.off_marks.push((*e, true));
            }
        }
        if off.is_empty() {
            return;
        }
        for j in self.joints.values_mut() {
            if !(off.contains(&j.desc.body_a) || j.desc.body_b.is_some_and(|b| off.contains(&b))) {
                continue;
            }
            if let Some((rid, h)) = j.created.take()
                && let Some(Some(region)) = self.regions.get_mut(rid as usize)
            {
                h.remove(&mut region.world, false);
            }
        }
        self.switched_off.extend(off);
    }

    /// Whether joint `j` waits for a body Rapier switched off ([`Self::after_quarantine`]).
    pub(crate) fn waits_for_a_body(&self, j: &JointEntry) -> bool {
        !self.switched_off.is_empty()
            && (self.switched_off.contains(&j.desc.body_a)
                || j.desc
                    .body_b
                    .is_some_and(|b| self.switched_off.contains(&b)))
    }

    pub fn region_for_mover(&mut self, p: DVec3) -> RegionId {
        let join = self.settings.region_radius_m * 0.5;
        let full = self
            .live_regions()
            .filter(|(_, r)| r.tier == 0 && r.fine.is_none() && !r.dormant)
            .map(|(id, r)| (id, r.anchor.distance(p)))
            .filter(|(_, d)| *d <= join)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id);
        full.or_else(|| self.nearest_region(p, join))
            .unwrap_or_else(|| self.create_region(p))
    }

    pub(crate) fn create_region(&mut self, anchor: DVec3) -> RegionId {
        let region = Region::new(anchor, &self.settings);
        let id = match self.regions.iter().position(Option::is_none) {
            Some(i) => {
                self.regions[i] = Some(region);
                i as RegionId
            }
            None => {
                self.regions.push(Some(region));
                (self.regions.len() - 1) as RegionId
            }
        };
        // Copy in every static collider it can touch.
        let started = std::time::Instant::now();
        let cpu = cpu_time::ThreadTime::try_now().ok();
        let reach = self.static_reach();
        let statics: Vec<Entity> = self
            .colliders
            .iter()
            .filter(|(_, c)| {
                c.body.is_none() && c.world_pose.0.distance(anchor) <= c.radius + reach
            })
            .map(|(e, _)| *e)
            .collect();
        let found = started.elapsed();
        let copies = statics.len();
        for e in statics {
            self.insert_static_copy(e, id);
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        if ms > 1.0 && crate::report::wanted() {
            engine_core::log::info!(
                "physics regions: new region {id} copied {copies} statics of {} in {ms:.1} ms \
                 (finding them {:.1}; {:.1} ms on the CPU)",
                self.colliders.len(),
                found.as_secs_f64() * 1000.0,
                cpu.and_then(|c| c.try_elapsed().ok())
                    .map_or(f64::NAN, |c| c.as_secs_f64() * 1000.0)
            );
        }
        id
    }

    /// How far a region reaches for static colliders: copies of the ones whose bounding
    /// sphere comes this close to its anchor.
    pub(crate) fn static_reach(&self) -> f64 {
        self.settings.region_radius_m * 1.25 + 50.0
    }

    /// Remove regions that have nothing left to simulate or answer.
    pub fn prune_regions(&mut self) {
        for id in self.live_region_ids() {
            let r = self.region(id);
            if r.movers == 0 && r.home_statics == 0 {
                let statics: Vec<Entity> = r.statics.iter().copied().collect();
                for e in statics {
                    if let Some(c) = self.colliders.get_mut(&e) {
                        c.handles.retain(|(rid, _)| *rid != id);
                    }
                }
                self.regions[id as usize] = None;
            }
        }
    }

    // ------------------------------------------------------------------ bodies

    /// Create (or recreate) the Rapier body for `entity` at world pose `pose`.
    #[allow(clippy::too_many_arguments)]
    pub fn create_body(
        &mut self,
        entity: Entity,
        desc: &RigidBody,
        pose: (DVec3, Quat),
        velocity: Velocity,
        parent: Option<Entity>,
    ) {
        self.remove_body(entity);
        // A body told to rest before it was made (a station resting as it is built) starts
        // asleep.
        let resting = self.resting.contains(&entity);
        let region_id = self.region_for_mover(pose.0);
        let region = self.region_mut(region_id);
        let local = region.local(pose.0);
        let kind = match desc.kind {
            BodyKind::Kinematic => RigidBodyType::KinematicPositionBased,
            _ => RigidBodyType::Dynamic,
        };
        let builder = RigidBodyBuilder::new(kind)
            .pose(Pose::from_parts(local, pose.1))
            .linvel(velocity.linear)
            .angvel(velocity.angular)
            .sleeping(resting)
            .user_data(entity.to_bits() as u128);
        let handle = region.world.bodies.insert(body_params(builder, desc));
        region.movers += 1;
        self.bodies.insert(
            entity,
            BodyEntry {
                region: region_id,
                handle,
                kind: desc.kind,
                desc: desc.clone(),
                parent,
                written: None,
                written_velocity: None,
                external: (Vec3::ZERO, Vec3::ZERO, None),
                time_factor: 1.0,
                forces_set: false,
                kinematic_by_velocity: false,
                kinematic_goal: None,
                was_sleeping: false,
                mass_dirty: true,
                water_mark: None,
                reach: 0.0,
                dry: None,
                fine: None,
                interpolated: false,
            },
        );
        self.mass_changed.push(entity);
        self.write_next.push(entity);
    }

    /// Update damping, gravity scale, CCD, sleeping and locks without recreating the body.
    pub fn update_body_params(&mut self, entity: Entity, desc: &RigidBody) {
        let Some(entry) = self.bodies.get_mut(&entity) else {
            return;
        };
        entry.desc = desc.clone();
        let (region, handle) = (entry.region, entry.handle);
        let rb = &mut self.region_mut(region).world.bodies[handle];
        rb.set_linear_damping(convert::damping(desc.linear_damping));
        rb.set_angular_damping(convert::damping(desc.angular_damping));
        rb.set_gravity_scale(desc.gravity_scale, true);
        rb.enable_ccd(desc.ccd);
        // (Rapier's resting speed, as a body built may sleep; the budget's levels raise it.)
        rb.activation_mut().normalized_linear_threshold = if desc.can_sleep {
            crate::budget::SLEEP_SPEED
        } else {
            -1.0
        };
        rb.set_locked_axes(locked_axes(desc.lock_rotation), true);
        self.fix_mass(entity);
    }

    /// Remove a body; its colliders are left without a body (the caller re-resolves them).
    /// Whether it is told to rest stays: it is remade the same way (recreated as another kind,
    /// or made after it was told). The entity's removal forgets it ([`Self::forget_body`]).
    pub fn remove_body(&mut self, entity: Entity) -> Vec<Entity> {
        let Some(entry) = self.bodies.remove(&entity) else {
            return Vec::new();
        };
        if self.switched_off.remove(&entity) {
            self.off_marks.push((entity, false));
        }
        let attached: Vec<Entity> = self
            .colliders
            .iter()
            .filter(|(_, c)| c.body == Some(entity))
            .map(|(e, _)| *e)
            .collect();
        for e in &attached {
            self.remove_collider_handles(*e);
            if let Some(c) = self.colliders.get_mut(e) {
                c.body = None;
            }
        }
        // Joints on it are dropped by Rapier with the body; mark them for re-creation.
        for j in self.joints.values_mut() {
            if j.desc.body_a == entity || j.desc.body_b == Some(entity) {
                self.regroup.push(j.desc.body_a);
                self.regroup.extend(j.desc.body_b);
                if let Some((rid, _)) = j.created
                    && rid == entry.region
                {
                    j.created = None;
                }
            }
        }
        let region = self.region_mut(entry.region);
        region.world.remove_body(entry.handle);
        region.movers = region.movers.saturating_sub(1);
        attached
    }

    /// The entity has no `RigidBody` any more: remove its body, and forget that it was told
    /// to rest.
    pub fn forget_body(&mut self, entity: Entity) -> Vec<Entity> {
        self.resting.remove(&entity);
        self.ungrounded.remove(&entity);
        self.held_for_shapes.remove(&entity);
        self.weightless.remove(&entity);
        self.remove_body(entity)
    }

    /// Stop holding `entities` asleep ([`Simulation::resting`]) and wake them where they are,
    /// so what hung mid-air falls on (a paused station going on).
    pub fn release(&mut self, entities: &[Entity]) {
        for e in entities {
            if !self.resting.remove(e) {
                continue;
            }
            let Some((region, handle)) = self
                .bodies
                .get(e)
                .map(|b| (b.region, b.handle))
                .or_else(|| self.characters.get(e).map(|c| (c.region, c.body)))
            else {
                continue;
            };
            if let Some(rb) = self
                .regions
                .get_mut(region as usize)
                .and_then(|r| r.as_mut())
                .and_then(|r| r.world.bodies.get_mut(handle))
                && !rb.is_fixed()
            {
                rb.wake_up(true);
            }
        }
    }

    /// Wake a body or a character's body where it is (no longer held), moving as it was.
    pub(crate) fn wake(&mut self, e: Entity, velocity: (Vec3, Vec3)) {
        let Some((region, handle)) = self
            .bodies
            .get(&e)
            .map(|b| (b.region, b.handle))
            .or_else(|| self.characters.get(&e).map(|c| (c.region, c.body)))
        else {
            return;
        };
        if let Some(rb) = self
            .regions
            .get_mut(region as usize)
            .and_then(|r| r.as_mut())
            .and_then(|r| r.world.bodies.get_mut(handle))
            && !rb.is_fixed()
        {
            if rb.is_dynamic() {
                rb.set_linvel(velocity.0, false);
                rb.set_angvel(velocity.1, false);
            }
            rb.wake_up(true);
        }
    }

    /// Give a body the mass properties its `RigidBody` asks for: `mass_kg` alone scales the
    /// collider densities (so the mass spreads as the shapes do); a center of mass or inertia
    /// override replaces the colliders' contribution with exactly the designed values.
    pub fn fix_mass(&mut self, entity: Entity) {
        let Some(entry) = self.bodies.get_mut(&entity) else {
            return;
        };
        entry.mass_dirty = true;
        self.mass_changed.push(entity);
        let entry = &self.bodies[&entity];
        let (region, handle) = (entry.region, entry.handle);
        let desc = entry.desc.clone();
        // Start from the densities the colliders ask for (an earlier override may have scaled
        // or zeroed them).
        let densities: Vec<(ColliderHandle, f32)> = self
            .colliders
            .values()
            .filter(|c| c.body == Some(entity))
            .filter_map(|c| {
                let h = c.handles.iter().find(|(r, _)| *r == region)?.1;
                Some((
                    h,
                    if c.desc.sensor {
                        0.0
                    } else {
                        c.desc.density.max(0.0)
                    },
                ))
            })
            .collect();
        let world = &mut self.region_mut(region).world;
        for (h, d) in &densities {
            if let Some(c) = world.colliders.get_mut(*h) {
                c.set_density(*d);
            }
        }
        let Some(rb) = world.bodies.get_mut(handle) else {
            return;
        };
        rb.set_additional_mass(0.0, true);
        let handles: Vec<ColliderHandle> = rb.colliders().to_vec();
        let solid = || {
            handles
                .iter()
                .filter_map(|h| world.colliders.get(*h))
                .filter(|c| !c.is_sensor())
        };
        let mass = desc.mass_kg.filter(|m| *m > 0.0);
        if desc.center_of_mass.is_none() && desc.inertia.is_none() {
            let Some(target) = mass else {
                return;
            };
            let total: f32 = solid().map(|c| c.mass()).sum();
            if total > 1e-9 {
                for h in &handles {
                    if let Some(c) = world.colliders.get_mut(*h)
                        && !c.is_sensor()
                    {
                        let d = c.density();
                        c.set_density(d * target / total);
                    }
                }
            } else if let Some(rb) = world.bodies.get_mut(handle) {
                rb.set_additional_mass(target, true);
            }
            return;
        }
        // Designed mass properties: what the colliders imply, overridden where given.
        let derived = solid()
            .map(|c| {
                let local = c.position_wrt_parent().copied().unwrap_or_default();
                c.mass_properties().transform_by(&local)
            })
            .fold(RapierMassProperties::default(), |a, b| a + b);
        let m = mass.unwrap_or(derived.mass()).max(1e-6);
        let com = desc.center_of_mass.unwrap_or(derived.local_com);
        let props = match desc.inertia {
            Some(i) => RapierMassProperties::new(com, m, i.max(Vec3::splat(1e-6))),
            None => {
                // The shapes' inertia, scaled to the designed mass and taken about the
                // designed center of mass (parallel axes).
                let scale = if derived.mass() > 1e-9 {
                    m / derived.mass()
                } else {
                    1.0
                };
                let d = com - derived.local_com;
                let shifted = derived.reconstruct_inertia_matrix() * scale
                    + (Mat3::IDENTITY * d.length_squared()
                        - Mat3::from_cols(d * d.x, d * d.y, d * d.z))
                        * m;
                RapierMassProperties::with_inertia_matrix(com, m, shifted)
            }
        };
        for h in &handles {
            if let Some(c) = world.colliders.get_mut(*h) {
                c.set_density(0.0);
            }
        }
        if let Some(rb) = world.bodies.get_mut(handle) {
            rb.set_additional_mass_properties(props, true);
        }
    }

    // ------------------------------------------------------------------ colliders

    fn collider_builder(
        entity: Entity,
        desc: &Collider,
        shape: SharedShape,
        pose: Pose,
        friction: f32,
        restitution: f32,
    ) -> ColliderBuilder {
        let mut b = ColliderBuilder::new(shape)
            .position(pose)
            .friction(friction)
            .restitution(restitution)
            .density(desc.density.max(0.0))
            .sensor(desc.sensor)
            .collision_groups(convert::groups(&desc.layers))
            .user_data(convert::pack_user_data(entity, desc.surface, desc.sensor))
            .active_events(ActiveEvents::COLLISION_EVENTS);
        if desc.sensor {
            b = b
                .density(0.0)
                .active_collision_types(ActiveCollisionTypes::all());
        }
        b
    }

    /// Insert or replace a collider attached to `body` at `local_pose` (relative to the body).
    #[allow(clippy::too_many_arguments)]
    pub fn attach_collider(
        &mut self,
        entity: Entity,
        body: Entity,
        desc: &Collider,
        shape: SharedShape,
        local_pose: Pose,
        friction: f32,
        restitution: f32,
    ) {
        self.remove_collider(entity, false);
        let Some(b) = self.bodies.get_mut(&body) else {
            return;
        };
        let aabb = shape.compute_local_aabb();
        let reach =
            local_pose.translation.length() + aabb.center().length() + aabb.half_extents().length();
        b.reach = b.reach.max(reach);
        let (region_id, handle) = (b.region, b.handle);
        let builder = Self::collider_builder(
            entity,
            desc,
            shape.clone(),
            local_pose,
            friction,
            restitution,
        );
        let region = self.region_mut(region_id);
        let world = &mut region.world;
        let ch = world
            .colliders
            .insert_with_parent(builder, handle, &mut world.bodies);
        region.fresh.push(ch);
        self.colliders.insert(
            entity,
            ColliderEntry {
                body: Some(body),
                desc: convert::shapeless(desc),
                shape,
                world_pose: (DVec3::ZERO, Quat::IDENTITY),
                radius: 0.0,
                home: None,
                owner: None,
                handles: vec![(region_id, ch)],
            },
        );
        self.fix_mass(body);
    }

    /// Insert or replace a static collider at world pose `pose`.
    pub fn add_static(
        &mut self,
        entity: Entity,
        owner: Option<Entity>,
        desc: &Collider,
        shape: SharedShape,
        pose: (DVec3, Quat),
    ) {
        self.remove_collider(entity, false);
        let aabb = shape.compute_local_aabb();
        let radius = (aabb.center().length() + aabb.half_extents().length()) as f64;
        self.colliders.insert(
            entity,
            ColliderEntry {
                body: None,
                desc: convert::shapeless(desc),
                shape,
                world_pose: pose,
                radius,
                home: None,
                owner,
                handles: Vec::new(),
            },
        );
        self.place_static(entity);
    }

    /// (Re)compute which regions a static collider is copied into, creating a home region if
    /// none is near.
    pub fn place_static(&mut self, entity: Entity) {
        let Some(c) = self.colliders.get(&entity) else {
            return;
        };
        let (center, radius) = (c.world_pose.0, c.radius);
        let reach = self.static_reach();
        let wanted: Vec<RegionId> = self
            .live_regions()
            .filter(|(_, r)| r.anchor.distance(center) <= radius + reach)
            .map(|(id, _)| id)
            .collect();
        self.remove_collider_handles(entity);
        for id in &wanted {
            self.insert_static_copy(entity, *id);
        }
        let home_ok = self.colliders[&entity]
            .home
            .is_some_and(|h| self.regions.get(h as usize).is_some_and(|r| r.is_some()));
        if !home_ok {
            // (Any region may hold a static: it wakes nothing.)
            let home = self
                .live_regions()
                .map(|(id, r)| (id, r.anchor.distance(center)))
                .filter(|(_, d)| *d <= self.settings.region_radius_m)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id);
            let home = match home {
                Some(id) => id,
                None => self.create_region(center),
            };
            self.colliders.get_mut(&entity).unwrap().home = Some(home);
            self.region_mut(home).home_statics += 1;
            if !self.colliders[&entity]
                .handles
                .iter()
                .any(|(r, _)| *r == home)
            {
                self.insert_static_copy(entity, home);
            }
        }
    }

    fn insert_static_copy(&mut self, entity: Entity, region_id: RegionId) {
        let materials = self.materials.clone();
        let Some(c) = self.colliders.get(&entity) else {
            return;
        };
        if c.handles.iter().any(|(r, _)| *r == region_id) {
            return;
        }
        let (friction, restitution) = materials.get(c.desc.surface);
        let region = self.regions[region_id as usize].as_mut().expect("live");
        let pose = Pose::from_parts(region.local(c.world_pose.0), c.world_pose.1);
        let mut builder = Self::collider_builder(
            entity,
            &c.desc,
            c.shape.clone(),
            pose,
            friction,
            restitution,
        );
        if self.filtered_statics.contains(&entity) {
            builder = builder.active_hooks(ActiveHooks::FILTER_CONTACT_PAIRS);
        }
        let h = region.world.colliders.insert(builder);
        region.statics.insert(entity);
        region.needs_refresh = true;
        region.fresh.push(h);
        self.colliders
            .get_mut(&entity)
            .unwrap()
            .handles
            .push((region_id, h));
    }

    fn remove_collider_handles(&mut self, entity: Entity) {
        let Some(c) = self.colliders.get_mut(&entity) else {
            return;
        };
        let handles = std::mem::take(&mut c.handles);
        for (rid, h) in handles {
            if let Some(Some(region)) = self.regions.get_mut(rid as usize) {
                region.world.remove_collider(h);
                region.statics.remove(&entity);
                region.needs_refresh = true;
            }
        }
    }

    /// Forget a collider. With `user_removed`, contacts it had end now (the game removed it);
    /// otherwise it is being rebuilt and its contacts are re-checked after the next step.
    pub fn remove_collider(&mut self, entity: Entity, user_removed: bool) {
        if user_removed {
            self.remove_colliders(&[entity]);
        } else if self.drop_collider(entity) {
            self.contacts.rebuilt.insert(entity);
        }
    }

    /// Forget colliders the game removed; the contacts they had end now. One look over the
    /// pairs for them all.
    pub fn remove_colliders(&mut self, entities: &[Entity]) {
        let gone: EntityHashSet = entities
            .iter()
            .copied()
            .filter(|e| self.drop_collider(*e))
            .collect();
        if gone.is_empty() {
            return;
        }
        let pairs = self.forget_pairs(&gone);
        for k in pairs {
            let (a, b, sensor) = self.contacts.touching.remove(&k).unwrap();
            self.contacts.out.push(ended(a, b, sensor));
        }
    }

    /// Look once over the pairs of the colliders rebuilt since the last look: pending ones
    /// are dropped (their handles are gone) and touching ones re-checked after the next step.
    /// Runs before every step.
    pub fn tidy_rebuilt_contacts(&mut self) {
        if self.contacts.rebuilt.is_empty() {
            return;
        }
        let rebuilt = std::mem::take(&mut self.contacts.rebuilt);
        let pairs = self.forget_pairs(&rebuilt);
        self.contacts.recheck.extend(pairs);
    }

    /// Drop the pending pairs of `gone` and return their touching pairs.
    fn forget_pairs(&mut self, gone: &EntityHashSet) -> Vec<(Entity, Entity)> {
        self.contacts
            .pending
            .retain(|k, _| !gone.contains(&k.0) && !gone.contains(&k.1));
        self.contacts
            .touching
            .keys()
            .filter(|k| gone.contains(&k.0) || gone.contains(&k.1))
            .copied()
            .collect()
    }

    /// Remove a collider from the simulation, its pairs left for the caller. Was it there?
    fn drop_collider(&mut self, entity: Entity) -> bool {
        if !self.colliders.contains_key(&entity) {
            return false;
        }
        self.remove_collider_handles(entity);
        let c = self.colliders.remove(&entity).unwrap();
        if let Some(home) = c.home
            && let Some(Some(r)) = self.regions.get_mut(home as usize)
        {
            r.home_statics = r.home_statics.saturating_sub(1);
        }
        if let Some(body) = c.body {
            self.fix_mass(body);
        }
        true
    }

    /// Update a static collider's pose after gameplay moved it.
    pub fn move_static(&mut self, entity: Entity, pose: (DVec3, Quat)) {
        let Some(c) = self.colliders.get_mut(&entity) else {
            return;
        };
        c.world_pose = pose;
        let handles = c.handles.clone();
        let reach = self.static_reach();
        let mut out_of_reach = false;
        for (rid, h) in handles {
            let region = self.region_mut(rid);
            if region.anchor.distance(pose.0) > reach + 1.0e4 {
                out_of_reach = true;
            }
            let local = Pose::from_parts(region.local(pose.0), pose.1);
            if let Some(col) = region.world.colliders.get_mut(h) {
                col.set_position(local);
            }
            region.needs_refresh = true;
            region.fresh.push(h);
        }
        if out_of_reach {
            self.place_static(entity);
        }
    }

    /// Re-apply friction/restitution after the surface material table changed.
    pub fn refresh_materials(&mut self) {
        let materials = self.materials.clone();
        let updates: Vec<(RegionId, ColliderHandle, f32, f32)> = self
            .colliders
            .values()
            .flat_map(|c| {
                let (f, r) = materials.get(c.desc.surface);
                c.handles.iter().map(move |(rid, h)| (*rid, *h, f, r))
            })
            .collect();
        for (rid, h, f, r) in updates {
            if let Some(col) = self.region_mut(rid).world.colliders.get_mut(h) {
                col.set_friction(f);
                col.set_restitution(r);
            }
        }
    }

    // ------------------------------------------------------------------ joints

    /// Try to create a joint in Rapier. Returns false if a body it needs doesn't exist yet.
    ///
    /// `graph` is [`Self::joint_graph`] (current for every joint), `static_pose` gives the world pose of entities that aren't simulated bodies (static
    /// bodies and plain entities a joint is pinned to).
    pub fn create_joint(
        &mut self,
        entity: Entity,
        static_pose: &dyn Fn(Entity) -> Option<(DVec3, Quat)>,
        graph: &JointGraph,
    ) -> bool {
        let Some(entry) = self.joints.get(&entity) else {
            return true;
        };
        if entry.created.is_some() {
            return true;
        }
        let desc = entry.desc.clone();
        let side_a = if self.bodies.contains_key(&desc.body_a) {
            JointSide::Body(desc.body_a)
        } else if let Some(p) = static_pose(desc.body_a) {
            JointSide::World(p.0 + (p.1 * desc.anchor_a).as_dvec3())
        } else {
            return false;
        };
        let side_b = match desc.body_b {
            None => JointSide::World(desc.anchor_b),
            Some(b) if self.bodies.contains_key(&b) => JointSide::Body(b),
            Some(b) => match static_pose(b) {
                Some(p) => JointSide::World(p.0 + (p.1 * desc.anchor_b.as_vec3()).as_dvec3()),
                None => return false,
            },
        };
        // Both bodies must share a region.
        if let (JointSide::Body(a), JointSide::Body(b)) = (side_a, side_b) {
            let (ra, rb) = (self.bodies[&a].region, self.bodies[&b].region);
            if ra != rb {
                self.merge_regions(ra, rb);
            }
        }
        let region_id = match (side_a, side_b) {
            (JointSide::Body(a), _) => self.bodies[&a].region,
            (_, JointSide::Body(b)) => self.bodies[&b].region,
            (JointSide::World(p), JointSide::World(_)) => self.region_for_mover(p),
        };
        let (h1, anchor1, rot1) = self.joint_side(region_id, side_a, desc.anchor_a);
        let (h2, anchor2, rot2) = self.joint_side(region_id, side_b, desc.anchor_b.as_vec3());
        // The rest pose is the pose the bodies had when the joint was first made.
        let rest = *self
            .joints
            .get_mut(&entity)
            .unwrap()
            .rest
            .get_or_insert_with(|| (rot2.inverse() * rot1).normalize());
        let axis = match &desc.kind {
            JointKind::Revolute { axis, .. } | JointKind::Prismatic { axis, .. } => {
                axis.try_normalize().unwrap_or(Vec3::X)
            }
            _ => Vec3::X,
        };
        let frames = convert::JointFrames {
            anchor1,
            anchor2,
            axis,
            rest,
        };
        let dynamic = |sim: &Self, side: &JointSide| match side {
            JointSide::Body(e) => sim.bodies[e].kind == BodyKind::Dynamic,
            JointSide::World(_) => false,
        };
        // Joints are articulated by jointed group (see `articulable`). A joint that pins an
        // articulated group, or brings a far heavier or lighter body into it, turns the group's
        // joints back into constraint joints.
        let group = match (side_a, side_b) {
            (JointSide::Body(e), _) if dynamic(self, &side_a) => Some(e),
            (_, JointSide::Body(e)) if dynamic(self, &side_b) => Some(e),
            _ => None,
        };
        let (mut articulable, mut floating) = (false, false);
        if let Some(e) = group {
            let (ok, free, joints) = self.articulable(e, graph);
            floating = free;
            if self.settings.articulated_joints {
                articulable = ok;
                if !ok {
                    self.unarticulate(&joints, static_pose, graph);
                }
            }
        }
        let free = |side: &JointSide| match side {
            JointSide::Body(e) => {
                dynamic(self, side) && !self.bodies[e].desc.lock_rotation.contains(&true)
            }
            JointSide::World(_) => false,
        };
        let articulate = articulable
            && !self.joints[&entity].breakable()
            && convert::articulates(&desc.kind)
            && free(&side_a)
            && free(&side_b);
        let entry = &self.joints[&entity];
        let yields = entry.yields().then(|| {
            (
                desc.break_force.unwrap_or(f32::MAX),
                entry.break_torque.unwrap_or(f32::MAX),
            )
        });
        let region = self.region_mut(region_id);
        let world = &mut region.world;
        let handle = articulate
            .then(|| crate::articulation::link(world, h1, h2, &desc, frames))
            .flatten()
            .unwrap_or_else(|| {
                let mut joint = convert::joint(&desc.kind, frames, desc.collide_connected);
                if let Some((force, torque)) = yields {
                    convert::yielding(&mut joint, force, torque);
                }
                // The joints of a free-floating group (a ragdoll on constraint joints) rub
                // like an articulation's.
                if floating
                    && let (Some(rb1), Some(rb2)) = (world.bodies.get(h1), world.bodies.get(h2))
                {
                    let (torque, force) = crate::articulation::friction_of(
                        (rb1, frames.anchor1),
                        (rb2, frames.anchor2),
                    );
                    convert::add_friction(&mut joint, &desc.kind, torque, force);
                }
                JointHandle::Impulse(world.impulse_joints.insert(h1, h2, joint, true))
            });
        if matches!(handle, JointHandle::Impulse(_)) {
            self.rehang.push(desc.body_a);
            self.rehang.extend(desc.body_b);
        }
        // A body jointed to a fixed body: keep it off that body's colliders too.
        let mut apart = Vec::new();
        if !desc.collide_connected
            && let Some(b) = desc.body_b
        {
            for (fixed, body) in [(desc.body_a, b), (b, desc.body_a)] {
                if !self.bodies.contains_key(&body) || self.bodies.contains_key(&fixed) {
                    continue;
                }
                apart.extend(
                    self.colliders
                        .iter()
                        .filter(|(e, c)| {
                            c.body.is_none() && (**e == fixed || c.owner == Some(fixed))
                        })
                        .map(|(e, _)| (*e, body)),
                );
            }
            apart.sort();
        }
        let old = std::mem::take(&mut self.joints.get_mut(&entity).unwrap().no_contact);
        self.release_no_contact(&old);
        for pair in &apart {
            *self.no_contact.entry(*pair).or_default() += 1;
            self.filter_static(pair.0);
        }
        let entry = self.joints.get_mut(&entity).unwrap();
        entry.created = Some((region_id, handle));
        entry.no_contact = apart;
        true
    }

    fn release_no_contact(&mut self, pairs: &[(Entity, Entity)]) {
        for pair in pairs {
            if let Some(n) = self.no_contact.get_mut(pair) {
                *n -= 1;
                if *n == 0 {
                    self.no_contact.remove(pair);
                }
            }
        }
    }

    /// Run [`ContactFilter`] on a static collider's copies (now and in regions it enters later).
    fn filter_static(&mut self, entity: Entity) {
        if !self.filtered_statics.insert(entity) {
            return;
        }
        let Some(c) = self.colliders.get(&entity) else {
            return;
        };
        for (rid, h) in &c.handles {
            if let Some(Some(region)) = self.regions.get_mut(*rid as usize)
                && let Some(col) = region.world.colliders.get_mut(*h)
            {
                col.set_active_hooks(col.active_hooks() | ActiveHooks::FILTER_CONTACT_PAIRS);
            }
        }
    }

    /// Rapier body, local anchor and body rotation for one side of a joint. For a body side,
    /// `anchor` is already in the body's space; for a world side, the anchor is the world point
    /// itself, pinned to the region's ground body.
    fn joint_side(
        &self,
        region_id: RegionId,
        side: JointSide,
        anchor: Vec3,
    ) -> (RigidBodyHandle, Vec3, Quat) {
        let region = self.region(region_id);
        match side {
            JointSide::Body(e) => {
                let b = &self.bodies[&e];
                (b.handle, anchor, *region.world.bodies[b.handle].rotation())
            }
            JointSide::World(p) => (region.ground, region.local(p), Quat::IDENTITY),
        }
    }

    /// Every joint by the bodies (and pinned entities) it holds, for [`Self::create_joint`].
    pub fn joint_graph(&self) -> JointGraph {
        let mut graph = JointGraph::default();
        for (e, j) in &self.joints {
            for side in [Some(j.desc.body_a), j.desc.body_b].into_iter().flatten() {
                graph.entry(side).or_default().push(*e);
            }
        }
        graph
    }

    /// The dynamic bodies held together with `start` by joints (through each other), and the
    /// joints on them.
    fn jointed_group(&self, start: Entity, graph: &JointGraph) -> (Vec<Entity>, Vec<Entity>) {
        let dynamic = |e: &Entity| {
            self.bodies
                .get(e)
                .is_some_and(|b| b.kind == BodyKind::Dynamic)
        };
        let (mut bodies, mut joints) = (vec![start], Vec::new());
        let mut seen = EntityHashSet::default();
        seen.insert(start);
        let mut next = 0;
        while let Some(&body) = bodies.get(next) {
            next += 1;
            for j in graph.get(&body).into_iter().flatten() {
                let Some(entry) = self.joints.get(j) else {
                    continue;
                };
                let other = if entry.desc.body_a == body {
                    entry.desc.body_b
                } else {
                    Some(entry.desc.body_a)
                };
                if !joints.contains(j) {
                    joints.push(*j);
                }
                if let Some(other) = other.filter(dynamic)
                    && seen.insert(other)
                {
                    bodies.push(other);
                }
            }
        }
        (bodies, joints)
    }

    /// Whether the joints of `body`'s jointed group may be articulated, and those joints. Only a
    /// group that floats free may: pinned to the world, a static or a kinematic body, reduced
    /// coordinates can't give way to a contact they can't satisfy (a bridge plank wedged
    /// against its tower), where a free articulation can always move as a whole, so a contact
    /// never sees more than the group's mass. And only one whose masses are close (see
    /// `articulation::MAX_MASS_RATIO`).
    ///
    /// Also whether the group floats free at all (its joints then get a ragdoll's joint
    /// friction, see `articulation::JOINT_FRICTION`).
    fn articulable(&self, body: Entity, graph: &JointGraph) -> (bool, bool, Vec<Entity>) {
        let (bodies, joints) = self.jointed_group(body, graph);
        let (free, close) = self.group_kind(&bodies, &joints);
        let held = bodies.iter().any(|e| self.held.contains(e));
        (free && close && !held, free, joints)
    }

    /// Whether a jointed group floats free (every joint has dynamic bodies on both sides), and
    /// whether its masses are close enough to articulate.
    fn group_kind(&self, bodies: &[Entity], joints: &[Entity]) -> (bool, bool) {
        let dynamic = |e: Entity| {
            self.bodies
                .get(&e)
                .is_some_and(|b| b.kind == BodyKind::Dynamic)
        };
        let free = joints.iter().all(|j| {
            let d = &self.joints[j].desc;
            dynamic(d.body_a) && d.body_b.is_some_and(dynamic)
        });
        let close = crate::articulation::close_masses(bodies.iter().map(|e| {
            let b = &self.bodies[e];
            self.region(b.region)
                .world
                .bodies
                .get(b.handle)
                .map_or(0.0, |rb| rb.mass())
        }));
        (free, close)
    }

    /// Keep at most `PhysicsSettings::max_articulated` moving jointed groups articulated: the
    /// ones nearest a focus (or the origin, without one; an articulated group keeps its place
    /// unless another comes a fifth closer). With a focus, only those within
    /// `PhysicsSettings::articulate_within_m` of it (an articulated one until a quarter
    /// farther), and only while they move fast enough to land hard: a group starts over
    /// [`STIR_SPEED`] and lets go under [`CALM_SPEED`], when a ragdoll is settling or lying still
    /// and its constraint joints rest closed, so its place goes to one still tumbling. The others are held to constraint joints until they
    /// rank among the nearest again. Sleeping groups keep their joints and don't count.
    pub fn budget_articulations(
        &mut self,
        graph: &JointGraph,
        foci: &[DVec3],
        static_pose: &dyn Fn(Entity) -> Option<(DVec3, Quat)>,
    ) {
        if !self.settings.articulated_joints {
            self.held.clear();
            return;
        }
        let bodies = &self.bodies;
        self.held.retain(|e| bodies.contains_key(e));
        struct Group {
            bodies: Vec<Entity>,
            joints: Vec<Entity>,
            articulated: bool,
            held: bool,
            rank: f64,
            /// Moving too slowly to land hard: constraint joints rest closed.
            calm: bool,
        }
        let mut starts: Vec<Entity> = self.joints.values().map(|j| j.desc.body_a).collect();
        starts.sort();
        starts.dedup();
        let mut seen = EntityHashSet::default();
        let mut groups = Vec::new();
        for start in starts {
            if seen.contains(&start)
                || !self
                    .bodies
                    .get(&start)
                    .is_some_and(|b| b.kind == BodyKind::Dynamic)
            {
                continue;
            }
            let (bodies, joints) = self.jointed_group(start, graph);
            seen.extend(bodies.iter().copied());
            if !matches!(self.group_kind(&bodies, &joints), (true, true)) {
                continue;
            }
            let rb = |e: &Entity| {
                let b = &self.bodies[e];
                let region = self.region(b.region);
                region
                    .world
                    .bodies
                    .get(b.handle)
                    .map(|rb| (rb, region.global(rb.translation())))
            };
            if !bodies
                .iter()
                .any(|e| rb(e).is_some_and(|(rb, _)| !rb.is_sleeping()))
            {
                continue;
            }
            let near = rb(&start).map_or(f64::INFINITY, |(_, at)| {
                foci.iter().map(|f| f.distance(at)).fold(
                    if foci.is_empty() {
                        at.length()
                    } else {
                        f64::INFINITY
                    },
                    f64::min,
                )
            });
            let articulated = joints.iter().any(|j| {
                matches!(
                    self.joints[j].created,
                    Some((_, JointHandle::Articulated { .. }))
                )
            });
            // Fastest point of the group (spin measured half a meter out).
            let speed = bodies
                .iter()
                .filter_map(rb)
                .map(|(rb, _)| rb.linvel().length() + 0.5 * rb.angvel().length())
                .fold(0.0f32, f32::max);
            groups.push(Group {
                held: bodies.iter().any(|e| self.held.contains(e)),
                rank: if articulated { near * KEEP_PLACE } else { near },
                calm: !foci.is_empty() && speed < if articulated { CALM_SPEED } else { STIR_SPEED },
                bodies,
                joints,
                articulated,
            });
        }
        let max = self.settings.max_articulated as usize;
        // Past this, a constraint joint's few centimeters on a hard landing are too small to see.
        // Without a focus every group is in reach.
        let reach = if foci.is_empty() {
            f64::INFINITY
        } else {
            self.settings.articulate_within_m as f64
        };
        if groups.len() <= max && groups.iter().all(|g| !g.held && g.rank <= reach && !g.calm) {
            return;
        }
        // Nearest first; on a tie, articulated ones.
        groups.sort_by(|a, b| {
            a.rank
                .total_cmp(&b.rank)
                .then(b.articulated.cmp(&a.articulated))
        });
        let mut places = 0..max;
        for g in groups {
            // Calm groups and those out of reach don't take a place.
            let place = if g.rank <= reach && !g.calm {
                places.next().unwrap_or(max)
            } else {
                max
            };
            if place < max && g.held {
                for e in &g.bodies {
                    self.held.remove(e);
                }
                // The next `create_joint`s make its constraint joints again as articulations.
                for e in &g.joints {
                    let j = self.joints.get_mut(e).unwrap();
                    if let Some((rid, h @ JointHandle::Impulse(_))) = j.created
                        && !j.breakable()
                        && convert::articulates(&j.desc.kind)
                    {
                        j.created = None;
                        if let Some(Some(region)) = self.regions.get_mut(rid as usize) {
                            h.remove(&mut region.world, true);
                        }
                    }
                }
            } else if place >= max && !g.held {
                self.held.extend(g.bodies.iter().copied());
                if g.articulated {
                    self.unarticulate(&g.joints, static_pose, graph);
                }
            }
        }
    }

    /// Make the articulated ones of `joints` constraint joints.
    fn unarticulate(
        &mut self,
        joints: &[Entity],
        static_pose: &dyn Fn(Entity) -> Option<(DVec3, Quat)>,
        graph: &JointGraph,
    ) {
        let mut redo = Vec::new();
        for e in joints {
            let j = self.joints.get_mut(e).unwrap();
            if let Some((rid, h @ JointHandle::Articulated { .. })) = j.created {
                j.created = None;
                if let Some(Some(region)) = self.regions.get_mut(rid as usize) {
                    h.remove(&mut region.world, true);
                }
                redo.push(*e);
            }
        }
        for e in redo {
            self.create_joint(e, static_pose, graph);
        }
    }

    /// Hang the heavy bodies of [`Self::rehang`]'s jointed groups on hidden ropes. A light
    /// chain holding a far heavier body (a 17 t wrecking ball on 11 kg links) can't carry it on
    /// constraint joints: the iterative solver's few passes leave its links tens of centimeters
    /// apart, and extra passes cost the whole island (tens of milliseconds while the ball plows
    /// through a crate wall); such groups can't be articulations either (Rapier's blow up). So a
    /// body over [`LOAD_RATIO`] times as heavy as a link above it also hangs from the chain's
    /// pin on a rope as long as the chain pulled straight: the rope carries the load in one
    /// exact constraint, and the links only their own weight. Slack, the rope does nothing.
    /// Only for groups pinned at one place without loops, through joints that keep their
    /// anchors together (fixed, ball and hinge joints).
    pub fn hang_loads(&mut self, graph: &JointGraph) {
        let mut bodies = std::mem::take(&mut self.rehang);
        bodies.sort();
        bodies.dedup();
        let mut done = EntityHashSet::default();
        for start in bodies {
            if done.contains(&start)
                || !self
                    .bodies
                    .get(&start)
                    .is_some_and(|b| b.kind == BodyKind::Dynamic)
            {
                continue;
            }
            let (group, joints) = self.jointed_group(start, graph);
            done.extend(group.iter().copied());
            let rid = self.bodies[&start].region;
            let handles: Vec<RigidBodyHandle> =
                group.iter().map(|e| self.bodies[e].handle).collect();
            let lines = self.loads(&group, &joints, graph, rid);
            let region = self.region_mut(rid);
            let mut gone = Vec::new();
            region.load_lines.retain(|l| {
                let keep = !handles.contains(&l.body);
                if !keep {
                    gone.push(l.joint);
                }
                keep
            });
            for h in gone {
                region.world.impulse_joints.remove(h, true);
            }
            for (pin, pin_anchor, body, anchor, length) in lines {
                let mut joint = RopeJointBuilder::new(length).build();
                joint.set_local_anchor1(pin_anchor);
                joint.set_local_anchor2(anchor);
                joint.set_contacts_enabled(true);
                let h = region.world.impulse_joints.insert(pin, body, joint, true);
                region.load_lines.push(LoadLine { joint: h, body });
            }
        }
    }

    /// The loads of a jointed group to hang ([`Self::hang_loads`]): pin body and its anchor,
    /// heavy body and its anchor (local), rope length.
    fn loads(
        &self,
        group: &[Entity],
        joints: &[Entity],
        graph: &JointGraph,
        rid: RegionId,
    ) -> Vec<(RigidBodyHandle, Vec3, RigidBodyHandle, Vec3, f32)> {
        let world = &self.region(rid).world;
        let in_group = |e: &Entity| group.contains(e);
        // A joint's Rapier side on `body` (its handle and local anchor) and the other side.
        let sides = |j: &Entity, body: Option<Entity>| {
            let entry = &self.joints[j];
            let Some((r, JointHandle::Impulse(h))) = entry.created else {
                return None;
            };
            let joint = world.impulse_joints.get(h).filter(|_| r == rid)?;
            let one = (joint.body1(), joint.data.local_frame1.translation);
            let two = (joint.body2(), joint.data.local_frame2.translation);
            let on_a = match body {
                Some(b) => entry.desc.body_a == b,
                None => in_group(&entry.desc.body_a),
            };
            Some(if on_a { (one, two) } else { (two, one) })
        };
        let rigid = |j: &Entity| {
            matches!(
                self.joints[j].desc.kind,
                JointKind::Fixed | JointKind::Spherical { .. } | JointKind::Revolute { .. }
            )
        };
        let mass = |h: RigidBodyHandle| world.bodies.get(h).map_or(0.0, |rb| rb.mass());
        // The pin: the one joint holding the group to something outside it.
        let mut pins = joints.iter().filter(|j| {
            let d = &self.joints[*j].desc;
            in_group(&d.body_a) != d.body_b.is_some_and(|b| in_group(&b))
        });
        let (Some(pin), None) = (pins.next(), pins.next()) else {
            return Vec::new();
        };
        let d = &self.joints[pin].desc;
        let first = if in_group(&d.body_a) {
            d.body_a
        } else {
            d.body_b.unwrap()
        };
        let Some(((_, first_anchor), (holder, holder_anchor))) =
            rigid(pin).then(|| sides(pin, Some(first))).flatten()
        else {
            return Vec::new();
        };
        // Walk down from the pin: where each body hangs from, how far from the pin along the
        // chain pulled straight, and the lightest body above it.
        struct Hung {
            body: Entity,
            anchor: Vec3,
            length: f32,
            lightest: f32,
        }
        let mut hung = vec![Hung {
            body: first,
            anchor: first_anchor,
            length: 0.0,
            lightest: f32::MAX,
        }];
        let mut walked = EntityHashSet::default();
        walked.insert(*pin);
        let mut lines = Vec::new();
        let mut next = 0;
        while let Some(at) = hung.get(next) {
            let (body, anchor, length, lightest) = (at.body, at.anchor, at.length, at.lightest);
            next += 1;
            let handle = self.bodies[&body].handle;
            let lightest = lightest.min(mass(handle));
            for j in graph.get(&body).into_iter().flatten() {
                if !walked.insert(*j) || !self.joints.contains_key(j) {
                    continue;
                }
                let d = &self.joints[j].desc;
                let other = if d.body_a == body {
                    d.body_b
                } else {
                    Some(d.body_a)
                };
                let Some(other) = other.filter(in_group) else {
                    continue;
                };
                if !rigid(j) {
                    continue;
                }
                let Some(((_, out), (child, child_anchor))) = sides(j, Some(body)) else {
                    return Vec::new();
                };
                if hung.iter().any(|h| h.body == other) {
                    // A loop.
                    return Vec::new();
                }
                let length = length + (out - anchor).length();
                if mass(child) > lightest * LOAD_RATIO {
                    lines.push((holder, holder_anchor, child, child_anchor, length));
                }
                hung.push(Hung {
                    body: other,
                    anchor: child_anchor,
                    length,
                    lightest,
                });
            }
        }
        lines
    }

    /// After joints or bodies went away: groups that can be articulated now have their
    /// constraint joints made again (by the next [`Self::create_joint`]s) as articulations.
    pub fn rearticulate(&mut self, graph: &JointGraph) {
        let mut bodies = std::mem::take(&mut self.regroup);
        self.rehang.extend(bodies.iter().copied());
        bodies.sort();
        bodies.dedup();
        let mut done = EntityHashSet::default();
        for body in bodies {
            if done.contains(&body)
                || !self
                    .bodies
                    .get(&body)
                    .is_some_and(|b| b.kind == BodyKind::Dynamic)
            {
                continue;
            }
            let (ok, _, joints) = self.articulable(body, graph);
            for e in joints {
                let j = self.joints.get_mut(&e).unwrap();
                done.insert(j.desc.body_a);
                done.extend(j.desc.body_b);
                if ok
                    && let Some((rid, h @ JointHandle::Impulse(_))) = j.created
                    && !j.breakable()
                    && convert::articulates(&j.desc.kind)
                {
                    j.created = None;
                    if let Some(Some(region)) = self.regions.get_mut(rid as usize) {
                        h.remove(&mut region.world, true);
                    }
                }
            }
        }
    }

    /// Take every joint out of Rapier; the next step makes them again (with the same rest
    /// poses), e.g. as articulations or not after `articulated_joints` changed.
    pub fn unmake_joints(&mut self) {
        for j in self.joints.values_mut() {
            if let Some((rid, h)) = j.created.take()
                && let Some(Some(region)) = self.regions.get_mut(rid as usize)
            {
                h.remove(&mut region.world, true);
            }
        }
    }

    pub fn remove_joint(&mut self, entity: Entity) {
        let Some(j) = self.joints.remove(&entity) else {
            return;
        };
        self.regroup.push(j.desc.body_a);
        self.regroup.extend(j.desc.body_b);
        self.release_no_contact(&j.no_contact);
        if let Some((rid, h)) = j.created
            && let Some(Some(region)) = self.regions.get_mut(rid as usize)
        {
            h.remove(&mut region.world, true);
        }
    }

    // ------------------------------------------------------------------ characters

    pub fn create_character(&mut self, entity: Entity, desc: &CharacterController, at: DVec3) {
        let half = (desc.height * 0.5 - desc.radius).max(0.0);
        // A changed controller (crouching, sliding) keeps its body, platform and state; only
        // the capsule changes.
        if let Some(c) = self.characters.get_mut(&entity) {
            c.desc = *desc;
            let (rid, collider) = (c.region, c.collider);
            if let Some(col) = self.region_mut(rid).world.colliders.get_mut(collider) {
                col.set_shape(SharedShape::capsule_y(half, desc.radius.max(0.01)));
                col.set_collision_groups(convert::groups(&desc.layers));
            }
            return;
        }
        let region_id = self.region_for_mover(at);
        let region = self.region_mut(region_id);
        let local = region.local(at);
        let body = region.world.bodies.insert(
            RigidBodyBuilder::kinematic_position_based()
                .translation(local)
                .user_data(entity.to_bits() as u128),
        );
        let collider = ColliderBuilder::capsule_y(half, desc.radius.max(0.01))
            // Characters move only by their own sweeps (the controller), but bodies hitting
            // them bounce off as off any kinematic body: crates land on heads, barrels stop.
            .collision_groups(convert::groups(&desc.layers))
            .user_data(convert::pack_user_data(entity, SurfaceId(15), false))
            .density(0.0);
        let world = &mut region.world;
        let collider = world
            .colliders
            .insert_with_parent(collider, body, &mut world.bodies);
        region.fresh.push(collider);
        region.movers += 1;
        self.characters.insert(
            entity,
            CharacterEntry {
                region: region_id,
                body,
                collider,
                desc: *desc,
                written: None,
                platform: None,
                desired: Vec3::ZERO,
                dt: 0.0,
                world_dt: 0.0,
                state: Default::default(),
                rest: None,
            },
        );
    }

    pub fn remove_character(&mut self, entity: Entity) {
        self.held_for_shapes.remove(&entity);
        if let Some(c) = self.characters.remove(&entity) {
            let region = self.region_mut(c.region);
            region.world.remove_body(c.body);
            region.movers = region.movers.saturating_sub(1);
        }
    }

    // ------------------------------------------------------------------ region upkeep

    /// World-space box around every mover in a region (bodies and characters: every body
    /// there but the fixed ground).
    fn mover_bounds(&self, id: RegionId) -> Option<(DVec3, DVec3)> {
        let region = self.region(id);
        region
            .world
            .bodies
            .iter()
            .filter(|(_, rb)| !rb.is_fixed())
            .map(|(_, rb)| rb.translation())
            .fold(None, |acc: Option<(Vec3, Vec3)>, p| {
                Some(match acc {
                    None => (p, p),
                    Some((lo, hi)) => (lo.min(p), hi.max(p)),
                })
            })
            .map(|(lo, hi)| (region.global(lo), region.global(hi)))
    }

    /// Re-center, split and merge regions so every mover stays near its region's anchor and
    /// movers that could touch share a region. Also freezes regions far from every focus, and
    /// sets each region's level of detail ([`crate::lod`]).
    /// `max_speed_step`: the fastest awake body's travel in a step of `dt` seconds, anywhere.
    pub fn maintain_regions(&mut self, foci: &[DVec3], max_speed_step: f64, dt: f64) {
        let radius = self.settings.region_radius_m;
        // Freeze far regions.
        let freeze = self.settings.freeze_distance_m;
        for r in self.regions.iter_mut().flatten() {
            r.frozen = match freeze {
                Some(d) if !foci.is_empty() => {
                    foci.iter().all(|f| f.distance(r.anchor) > d + radius)
                }
                _ => false,
            };
            if r.frozen {
                // Paused, so not drawn moving on either.
                r.owed_secs = 0.0;
            }
        }
        // Movers nearer than the margin may touch before regions are looked at again.
        let margin = 20.0 + max_speed_step * 4.0;
        self.lod_clock += 1;
        // Bodies asking for fine steps keep to regions of their own (`crate::fine`).
        let splits = tracing::info_span!("region splits").entered();
        let piece = crate::report::Piece::start("upkeep: splits: fine steps");
        let newly_mixed = self.update_fine();
        drop(piece);
        let piece = crate::report::Piece::start("upkeep: splits: dormant wakes");
        self.wake_dormant();
        drop(piece);
        let piece = crate::report::Piece::start("upkeep: splits: splits");
        let splitting = newly_mixed || self.lod_clock.is_multiple_of(crate::lod::LOD_EVERY);
        if self.lod_clock.is_multiple_of(crate::lod::LOD_EVERY) {
            let _far = tracing::info_span!("split far").entered();
            self.split_far(foci, margin * 1.25);
            drop(_far);
            let _dormant = tracing::info_span!("split dormant").entered();
            self.split_dormant(margin * 2.0);
        }
        if splitting {
            let _fine = tracing::info_span!("split fine").entered();
            self.split_fine(dt);
        }
        drop(piece);
        // Only splits move bodies between here and the first look (merges, after, keep the
        // finest of the two).
        if splitting {
            let piece = crate::report::Piece::start("upkeep: splits: fine steps again");
            self.update_fine();
            drop(piece);
        }
        let tiers = tracing::info_span!("region tiers").entered();
        let piece = crate::report::Piece::start("upkeep: tiers");
        self.update_tiers(foci);
        self.settle_far();
        drop((tiers, piece));
        drop(splits);
        let piece = crate::report::Piece::start("upkeep: movers");

        let mut bounds: Vec<(RegionId, DVec3, DVec3)> = Vec::new();
        for id in self.live_region_ids() {
            if self.region(id).movers == 0 || self.region(id).frozen {
                continue;
            }
            let Some((lo, hi)) = self.mover_bounds(id) else {
                continue;
            };
            let center = (lo + hi) * 0.5;
            // Re-center when the movers drifted away from the anchor.
            if center.distance(self.region(id).anchor) > radius * 0.25 {
                let started = std::time::Instant::now();
                self.rebase(id, center);
                let ms = started.elapsed().as_secs_f64() * 1000.0;
                if ms > 1.0 && crate::report::wanted() {
                    let r = self.region(id);
                    engine_core::log::info!(
                        "physics regions: re-centering region {id} ({} bodies, {} colliders) \
                         took {ms:.1} ms",
                        r.world.bodies.len(),
                        r.world.colliders.len()
                    );
                }
            }
            // Movers far outside the radius leave for another region (only possible when the
            // box around them reaches that far, so most steps there are none to look for).
            let anchor = self.region(id).anchor;
            let reach = radius * 1.25;
            let farthest = (lo - anchor).abs().max((hi - anchor).abs());
            let strays: Vec<Entity> = if farthest.length() > reach {
                self.bodies
                    .iter()
                    .filter(|(_, b)| b.region == id)
                    .filter_map(|(e, b)| {
                        let rb = self.region(id).world.bodies.get(b.handle)?;
                        let p = self.region(id).global(rb.translation());
                        (p.distance(anchor) > reach).then_some(*e)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            for e in strays {
                if self.bodies.get(&e).is_some_and(|b| b.region == id) {
                    let p = self.body_world_position(e);
                    let target = match self.nearest_region(p, radius * 0.5) {
                        Some(t) if t != id => t,
                        _ => self.create_region(p),
                    };
                    self.migrate_group(e, target);
                }
            }
            bounds.push((id, lo - DVec3::splat(margin), hi + DVec3::splat(margin)));
        }

        // Merge regions whose movers could touch (if the result still fits). Regions of
        // different tiers lie inside each other's boxes (one holds the movers around the focus,
        // the other the far ones), so for them the movers themselves are compared.
        drop(piece);
        let _merges = tracing::info_span!("region merges").entered();
        let _piece = crate::report::Piece::start("upkeep: merges");
        let look_closer = self.lod_clock.is_multiple_of(crate::lod::CLOSE_EVERY);
        for i in 0..bounds.len() {
            for j in (i + 1)..bounds.len() {
                let (a, alo, ahi) = bounds[i];
                let (b, blo, bhi) = bounds[j];
                let overlap = alo.cmple(bhi).all() && blo.cmple(ahi).all();
                let span = (ahi.max(bhi) - alo.min(blo)).max_element();
                let live = |s: &Self, id: RegionId| {
                    s.regions.get(id as usize).is_some_and(|r| r.is_some())
                };
                if overlap && span < radius * 2.0 && live(self, a) && live(self, b) {
                    let (ta, tb) = (self.region(a).tier, self.region(b).tier);
                    let (fa, fb) = (self.region(a).fine, self.region(b).fine);
                    // Regions with and without fine steps are compared every step: the fine
                    // ones are small, and their margin covers only a step of travel. This comes
                    // before the tiers: far from every focus, a yard holding a character keeps
                    // the coarse tier while its cradle drops to half rate, and merging them at
                    // the tiers' wide margin stepped the whole yard finely.
                    let (da, db) = (self.region(a).dormant, self.region(b).dormant);
                    let apart = if fa.is_some() != fb.is_some() {
                        let (fine, other) = if fa.is_some() { (a, b) } else { (b, a) };
                        // (Three steps of the two regions' own fastest travel, as the split
                        // uses: a fast plane elsewhere must not pull the yard in.)
                        let fastest = self.region(a).fastest().max(self.region(b).fastest());
                        let fine_margin = crate::fine::MARGIN + 3.0 * fastest as f64 * dt;
                        !self.movers_near(fine, other, fine_margin)
                    } else if ta != tb || da != db {
                        // (A dormant region lies among the movers it was split from, so it
                        // merges only when they come close, as one of another tier does.)
                        !(look_closer && self.movers_close(a, b, margin))
                    } else {
                        false
                    };
                    if apart {
                        continue;
                    }
                    let (big, small) = if self.region(a).movers >= self.region(b).movers {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    if crate::report::wanted() && self.region(small).movers >= 100 {
                        engine_core::log::info!(
                            "physics regions: merging region {small} ({} movers, dormant {}) into \
                             {big} ({} movers, dormant {})",
                            self.region(small).movers,
                            self.region(small).dormant,
                            self.region(big).movers,
                            self.region(big).dormant
                        );
                    }
                    self.merge_regions(big, small);
                    let merged = self.region_mut(big);
                    merged.dormant = da && db;
                    merged.tier = ta.min(tb);
                    merged.fine = crate::fine::finest(fa, fb);
                }
            }
        }
        self.prune_regions();
    }

    fn body_world_position(&self, e: Entity) -> DVec3 {
        let b = &self.bodies[&e];
        let region = self.region(b.region);
        region
            .world
            .bodies
            .get(b.handle)
            .map(|rb| region.global(rb.translation()))
            .unwrap_or(region.anchor)
    }

    /// Move a region's anchor to `new_anchor`, shifting everything in it.
    fn rebase(&mut self, id: RegionId, new_anchor: DVec3) {
        let delta = {
            let region = self.region_mut(id);
            let delta = (new_anchor - region.anchor).as_vec3();
            region.anchor = new_anchor;
            // The ground body stays at the local origin (new joints pinned to the world are
            // placed relative to it): the world-side frames of joints on it move instead.
            let ground = region.ground;
            let handles: Vec<RigidBodyHandle> = region
                .world
                .bodies
                .iter()
                .map(|(h, _)| h)
                .filter(|h| *h != ground)
                .collect();
            for (_, j) in region.world.impulse_joints.iter_mut() {
                if j.body1() == ground {
                    let mut f = j.data.local_frame1;
                    f.translation -= delta;
                    j.data.set_local_frame1(f);
                }
                if j.body2() == ground {
                    let mut f = j.data.local_frame2;
                    f.translation -= delta;
                    j.data.set_local_frame2(f);
                }
            }
            for h in handles {
                let rb = &mut region.world.bodies[h];
                let mut pose = *rb.position();
                pose.translation -= delta;
                let sleeping = rb.is_sleeping();
                rb.set_position(pose, false);
                if rb.is_kinematic() {
                    rb.set_next_kinematic_position(pose);
                }
                if sleeping {
                    rb.sleep();
                }
            }
            // Attached colliders follow their bodies only when the region steps; move them now
            // so queries before then (characters looking for the ground) find them.
            let world = &mut region.world;
            for (_, col) in world.colliders.iter_mut() {
                if let Some(parent) = col.parent()
                    && let Some(rb) = world.bodies.get(parent)
                    && let Some(rel) = col.position_wrt_parent()
                {
                    col.set_position(*rb.position() * *rel);
                }
            }
            region.needs_refresh = true;
            region.stale_all = true;
            delta
        };
        // Kinematic goals are in the region's frame too: left as they were, a deck driven by
        // its `Transform` glided the whole re-anchoring in one step and threw off its crates.
        for b in self.bodies.values_mut().filter(|b| b.region == id) {
            if let Some(goal) = &mut b.kinematic_goal {
                goal.translation -= delta;
            }
        }
        // Static copies: drop the ones left out of reach (a region following a car or a ship
        // would otherwise collect every static it passed), re-place the rest, and copy in
        // the ones now in reach. A copy stays a little past the reach it came in at, so one at
        // the edge doesn't come and go as the region re-centers; a static's home copy stays.
        let reach = self.static_reach();
        let anchor = self.region(id).anchor;
        let left: Vec<(Entity, ColliderHandle)> = self
            .region(id)
            .statics
            .iter()
            .filter_map(|e| {
                let c = self.colliders.get(e)?;
                let far = c.world_pose.0.distance(anchor) > c.radius + reach * STATIC_KEEP;
                let h = c.handles.iter().find(|(r, _)| *r == id)?.1;
                (far && c.home != Some(id)).then_some((*e, h))
            })
            .collect();
        for (e, h) in left {
            let region = self.region_mut(id);
            region.world.remove_collider(h);
            region.statics.remove(&e);
            region.needs_refresh = true;
            if let Some(c) = self.colliders.get_mut(&e) {
                c.handles.retain(|(r, _)| *r != id);
            }
        }
        let statics: Vec<Entity> = self.region(id).statics.iter().copied().collect();
        for e in statics {
            let Some(c) = self.colliders.get(&e) else {
                continue;
            };
            let pose = c.world_pose;
            let handle = c.handles.iter().find(|(r, _)| *r == id).map(|(_, h)| *h);
            let region = self.region_mut(id);
            let local = region.local(pose.0);
            if let Some(h) = handle
                && let Some(col) = region.world.colliders.get_mut(h)
            {
                col.set_position(Pose::from_parts(local, pose.1));
            }
        }
        let add: Vec<Entity> = self
            .colliders
            .iter()
            .filter(|(_, c)| c.body.is_none())
            .filter(|(_, c)| c.world_pose.0.distance(anchor) <= c.radius + reach)
            .filter(|(_, c)| !c.handles.iter().any(|(r, _)| *r == id))
            .map(|(e, _)| *e)
            .collect();
        for e in add {
            self.insert_static_copy(e, id);
        }
    }

    /// Every body connected to `start` through joints (including itself).
    fn joint_group(&self, start: Entity) -> Vec<Entity> {
        let mut group = vec![start];
        let mut seen = EntityHashSet::default();
        seen.insert(start);
        let mut i = 0;
        while i < group.len() {
            let e = group[i];
            for j in self.joints.values() {
                let other = if j.desc.body_a == e {
                    j.desc.body_b
                } else if j.desc.body_b == Some(e) {
                    Some(j.desc.body_a)
                } else {
                    None
                };
                if let Some(o) = other
                    && self.bodies.contains_key(&o)
                    && seen.insert(o)
                {
                    group.push(o);
                }
            }
            i += 1;
        }
        group
    }

    /// Move `start` and everything jointed to it into region `target`.
    fn migrate_group(&mut self, start: Entity, target: RegionId) {
        let group = self.joint_group(start);
        self.migrate_bodies(&group, target);
    }

    /// Move every mover of `small` into `big`.
    pub fn merge_regions(&mut self, big: RegionId, small: RegionId) {
        if big == small {
            return;
        }
        let bodies: Vec<Entity> = self
            .bodies
            .iter()
            .filter(|(_, b)| b.region == small)
            .map(|(e, _)| *e)
            .collect();
        self.migrate_bodies(&bodies, big);
        let chars: Vec<Entity> = self
            .characters
            .iter()
            .filter(|(_, c)| c.region == small)
            .map(|(e, _)| *e)
            .collect();
        for e in chars {
            self.migrate_character(e, big);
        }
    }

    pub(crate) fn migrate_character(&mut self, e: Entity, target: RegionId) {
        let Some(c) = self.characters.get(&e) else {
            return;
        };
        let (from, body, collider) = (c.region, c.body, c.collider);
        if from == target {
            return;
        }
        let (rb, col, offset) = {
            let src = self.region_mut(from);
            let col = src.world.colliders.remove(
                collider,
                &mut src.world.islands,
                &mut src.world.bodies,
                &mut src.world.soft_bodies,
                false,
            );
            let rb = src.world.remove_body(body);
            src.movers = src.movers.saturating_sub(1);
            (rb, col, src.anchor)
        };
        let (Some(mut rb), Some(col)) = (rb, col) else {
            return;
        };
        let dst = self.region_mut(target);
        let shift = (offset - dst.anchor).as_vec3();
        let mut pose = *rb.position();
        pose.translation += shift;
        rb.set_position(pose, true);
        let nb = dst.world.bodies.insert(rb);
        let world = &mut dst.world;
        let nc = world
            .colliders
            .insert_with_parent(col, nb, &mut world.bodies);
        dst.fresh.push(nc);
        dst.movers += 1;
        let c = self.characters.get_mut(&e).unwrap();
        c.region = target;
        c.body = nb;
        c.collider = nc;
    }

    /// Move bodies (with their colliders and the joints among them) into region `target`.
    pub(crate) fn migrate_bodies(&mut self, entities: &[Entity], target: RegionId) {
        // Joints touching these bodies are recreated in the target region.
        let set: EntityHashSet = entities.iter().copied().collect();
        for j in self.joints.values_mut() {
            if (set.contains(&j.desc.body_a) || j.desc.body_b.is_some_and(|b| set.contains(&b)))
                && let Some((rid, h)) = j.created.take()
                && let Some(Some(r)) = self.regions.get_mut(rid as usize)
            {
                h.remove(&mut r.world, false);
            }
        }
        let started = std::time::Instant::now();
        let cpu = cpu_time::ThreadTime::try_now().ok();
        let from = entities
            .first()
            .and_then(|e| self.bodies.get(e))
            .map(|b| b.region);
        // Each body's colliders, found in one pass (a pass per body made moving a yard of
        // 1400 bodies take 30 ms on the lead's PC).
        let mut owned: HashMap<Entity, Vec<Entity>> = HashMap::new();
        for (ce, c) in &self.colliders {
            if let Some(b) = c.body.filter(|b| set.contains(b)) {
                owned.entry(b).or_default().push(*ce);
            }
        }
        let mut moved: EntityHashSet = EntityHashSet::default();
        for &e in entities {
            let Some(b) = self.bodies.get(&e) else {
                continue;
            };
            let (from, handle) = (b.region, b.handle);
            if from == target {
                continue;
            }
            let collider_entities = owned.remove(&e).unwrap_or_default();
            // Take the Rapier objects out of the old region.
            let (rb, cols, from_anchor) = {
                let src = self.region_mut(from);
                let mut cols = Vec::new();
                let rb_cols: Vec<ColliderHandle> = src
                    .world
                    .bodies
                    .get(handle)
                    .map(|rb| rb.colliders().to_vec())
                    .unwrap_or_default();
                for h in rb_cols {
                    if let Some(col) = src.world.colliders.remove(
                        h,
                        &mut src.world.islands,
                        &mut src.world.bodies,
                        &mut src.world.soft_bodies,
                        false,
                    ) {
                        cols.push((h, col));
                    }
                }
                let rb = src.world.remove_body(handle);
                src.movers = src.movers.saturating_sub(1);
                (rb, cols, src.anchor)
            };
            let Some(mut rb) = rb else {
                continue;
            };
            let dst = self.region_mut(target);
            let shift = (from_anchor - dst.anchor).as_vec3();
            let mut pose = *rb.position();
            pose.translation += shift;
            let sleeping = rb.is_sleeping();
            rb.set_position(pose, false);
            if rb.is_kinematic() {
                rb.set_next_kinematic_position(pose);
            }
            let nb = dst.world.bodies.insert(rb);
            // (Rapier wakes what it inserts: a sleeping body sleeps on in its new region.)
            if sleeping {
                dst.world.bodies[nb].sleep();
            }
            let mut new_handles: HashMap<ColliderHandle, ColliderHandle> = HashMap::new();
            for (old, col) in cols {
                let world = &mut dst.world;
                let nc = world
                    .colliders
                    .insert_with_parent(col, nb, &mut world.bodies);
                dst.fresh.push(nc);
                new_handles.insert(old, nc);
            }
            dst.movers += 1;
            let entry = self.bodies.get_mut(&e).unwrap();
            entry.region = target;
            entry.handle = nb;
            // A kinematic body's goal is in its region's frame: left in the old one, the body
            // glides to it at the regions' distance in one step and launches what it carries.
            if let Some(goal) = &mut entry.kinematic_goal {
                goal.translation += shift;
            }
            entry.forces_set = true;
            self.forced.insert(e);
            for ce in collider_entities {
                if let Some(c) = self.colliders.get_mut(&ce) {
                    for (rid, h) in c.handles.iter_mut() {
                        *rid = target;
                        if let Some(n) = new_handles.get(h) {
                            *h = *n;
                        }
                    }
                }
                moved.insert(ce);
            }
        }
        if moved.is_empty() {
            return;
        }
        // Their contacts are looked at again after the next step.
        let pairs: Vec<(Entity, Entity)> = self
            .contacts
            .touching
            .keys()
            .filter(|k| moved.contains(&k.0) || moved.contains(&k.1))
            .copied()
            .collect();
        self.contacts.recheck.extend(pairs);
        self.contacts
            .pending
            .retain(|k, _| !moved.contains(&k.0) && !moved.contains(&k.1));
        if entities.len() >= 100 && crate::report::wanted() {
            engine_core::log::info!(
                "physics regions: moved {} bodies from region {from:?} to {target} in {:.1} ms \
                 ({:.1} on the CPU)",
                entities.len(),
                started.elapsed().as_secs_f64() * 1000.0,
                cpu.and_then(|c| c.try_elapsed().ok())
                    .map_or(f64::NAN, |c| c.as_secs_f64() * 1000.0)
            );
        }
    }

    // ------------------------------------------------------------------ contacts

    /// Turn Rapier's collision events from the last substep into contract events.
    pub(crate) fn process_contacts(
        &mut self,
        region_id: RegionId,
        hits: &[(ColliderHandle, ColliderHandle, f32)],
        touched: &[Touched],
    ) {
        let mut events: Vec<CollisionEvent> =
            std::mem::take(&mut *self.region(region_id).collector.0.lock());
        // The narrow phase runs on several threads: sort so results don't depend on timing.
        events.sort_by_key(|ev| {
            let (a, b) = (ev.collider1(), ev.collider2());
            (a.into_raw_parts(), b.into_raw_parts())
        });
        for ev in events {
            let (h1, h2, flags, started) = match ev {
                CollisionEvent::Started(a, b, f) => (a, b, f, true),
                CollisionEvent::Stopped(a, b, f) => (a, b, f, false),
            };
            if flags.contains(CollisionEventFlags::REMOVED) {
                // Removals are reported (or re-checked) when we remove the collider.
                continue;
            }
            let region = self.region(region_id);
            let (Some(c1), Some(c2)) = (
                region.world.colliders.get(h1),
                region.world.colliders.get(h2),
            ) else {
                continue;
            };
            let (e1, e2) = (
                convert::entity_of(c1.user_data),
                convert::entity_of(c2.user_data),
            );
            let key = pair_key(e1, e2);
            let sensor = flags.contains(CollisionEventFlags::SENSOR);
            if started {
                if self.contacts.touching.contains_key(&key) {
                    continue;
                }
                if sensor {
                    let point = region.global(c2.translation());
                    self.contacts.touching.insert(key, (e1, e2, true));
                    self.contacts.out.push(ContactEvent {
                        phase: ContactPhase::Started,
                        a: e1,
                        b: e2,
                        point,
                        normal: Vec3::ZERO,
                        impulse: 0.0,
                        sensor: true,
                    });
                } else {
                    self.contacts.pending.insert(key, (region_id, h1, h2));
                    self.contacts.fresh.push(key);
                }
            } else {
                self.contacts.pending.remove(&key);
                if let Some((a, b, s)) = self.contacts.touching.remove(&key) {
                    self.contacts.out.push(ended(a, b, s));
                }
            }
        }
        self.confirm_pending(region_id, touched);
        self.rehits(region_id, hits);
    }

    /// Hard hits between colliders already touching. Rapier keeps a pair in contact while the
    /// shapes stay within its prediction distance, so a crate tumbling over the ground, a drum
    /// bouncing down a runway or a ragdoll's limbs slapping down send `Started` once; every later
    /// landing is a spike in the pair's impulse. A hit is a substep whose impulse changes the
    /// lighter body's speed by `impact_min_speed` beyond holding it up against gravity, on a
    /// pair whose previous substep was no hit (one hit lasts a substep or two). `hits` are the
    /// substep's hits, from [`Region::touches`].
    fn rehits(&mut self, region_id: RegionId, hits: &[(ColliderHandle, ColliderHandle, f32)]) {
        let world = &self.region(region_id).world;
        let mut hard = Vec::new();
        for &(h1, h2, impulse) in hits {
            let (Some(c1), Some(c2)) = (world.colliders.get(h1), world.colliders.get(h2)) else {
                continue;
            };
            if c1.is_sensor() || c2.is_sensor() {
                continue;
            }
            let (a, b) = (
                convert::entity_of(c1.user_data),
                convert::entity_of(c2.user_data),
            );
            hard.push((pair_key(a, b), a, b, h1, h2, impulse));
        }
        let mut was: Vec<(Entity, Entity)> = Vec::new();
        self.contacts.hitting.retain(|k, r| {
            if *r == region_id {
                was.push(*k);
                false
            } else {
                true
            }
        });
        for (key, a, b, h1, h2, impulse) in hard {
            self.contacts.hitting.insert(key, region_id);
            if was.binary_search(&key).is_ok() || !self.contacts.touching.contains_key(&key) {
                continue;
            }
            let world = &self.region(region_id).world;
            let Some(pair) = pair_between(world, h1, h2) else {
                continue;
            };
            let Some((point, normal)) = deepest_point(world, pair) else {
                continue;
            };
            let event = ContactEvent {
                phase: ContactPhase::Started,
                a,
                b,
                point: self.region(region_id).global(point),
                normal,
                impulse,
                sensor: false,
            };
            if let Some(i) = self.impact_for(region_id, h1, h2, event) {
                self.contacts.impacts.push(i);
            }
        }
    }

    /// Promote close pairs that now actually touch (or were pushed apart) to `Started`. What
    /// they need was read with every other pair in contact ([`Region::touches`]: `touched`);
    /// only pairs gone pending this substep, and those moved by a kinematic side alone, are
    /// looked up here. Pairs with an awake side that `touched` lacks have no contact now.
    fn confirm_pending(&mut self, region_id: RegionId, touched: &[Touched]) {
        let fresh: HashSet<(Entity, Entity)> = self.contacts.fresh.drain(..).collect();
        let keys: Vec<((Entity, Entity), ColliderHandle, ColliderHandle)> = self
            .contacts
            .pending
            .iter()
            .filter(|(_, (r, _, _))| *r == region_id)
            .map(|(k, (_, h1, h2))| (*k, *h1, *h2))
            .collect();
        if keys.is_empty() {
            return;
        }
        let seen: HashMap<(ColliderHandle, ColliderHandle), &Touched> = touched
            .iter()
            .map(|t| (ordered(t.pair.0, t.pair.1), t))
            .collect();
        for (key, h1, h2) in keys {
            let region = self.region(region_id);
            // Neither side can move (asleep or fixed): the pair stays apart until one wakes.
            let world = &region.world;
            let body = |h: ColliderHandle| {
                world
                    .colliders
                    .get(h)
                    .and_then(|c| c.parent())
                    .and_then(|b| world.bodies.get(b))
            };
            let still = |h: ColliderHandle| body(h).is_none_or(|b| b.is_sleeping() || b.is_fixed());
            if still(h1) && still(h2) {
                continue;
            }
            let (pair, impulse, deepest) = match seen.get(&ordered(h1, h2)) {
                Some(t) => (t.pair, t.impulse, t.deepest),
                None => {
                    let awake = |h: ColliderHandle| {
                        body(h).is_some_and(|b| b.is_dynamic() && !b.is_sleeping())
                    };
                    if !fresh.contains(&key) && (awake(h1) || awake(h2)) {
                        continue;
                    }
                    let Some(pair) = pair_between(&region.world, h1, h2) else {
                        self.contacts.pending.remove(&key);
                        continue;
                    };
                    (
                        (pair.collider1, pair.collider2),
                        pair.total_impulse_magnitude(),
                        deepest(&region.world, pair),
                    )
                }
            };
            let Some((dist, point, normal)) = deepest else {
                continue;
            };
            if impulse <= 1.0e-6 && dist > TOUCH_DISTANCE {
                continue;
            }
            let c1 = &region.world.colliders[pair.0];
            let c2 = &region.world.colliders[pair.1];
            let (a, b) = (
                convert::entity_of(c1.user_data),
                convert::entity_of(c2.user_data),
            );
            let event = ContactEvent {
                phase: ContactPhase::Started,
                a,
                b,
                point: region.global(point),
                normal,
                impulse,
                sensor: false,
            };
            // Impact info for footsteps/dents/noise: the dynamic side that hit something.
            let impact = self.impact_for(region_id, pair.0, pair.1, event);
            self.contacts.pending.remove(&key);
            self.contacts.touching.insert(key, (a, b, false));
            self.contacts.hitting.insert(key, region_id);
            self.contacts.out.push(event);
            if let Some(i) = impact {
                self.contacts.impacts.push(i);
            }
        }
    }

    fn impact_for(
        &self,
        region_id: RegionId,
        h1: ColliderHandle,
        h2: ColliderHandle,
        event: ContactEvent,
    ) -> Option<Impact> {
        let region = self.region(region_id);
        let world = &region.world;
        let side = |h: ColliderHandle| {
            let c = &world.colliders[h];
            let body = c
                .parent()
                .and_then(|p| Some((p, world.bodies.get(p)?)))
                .filter(|(_, b)| b.is_dynamic());
            (c, body)
        };
        let (c1, b1) = side(h1);
        let (c2, b2) = side(h2);
        // Prefer the dynamic body hitting something static.
        let (mover_c, mover_b, other_c, other_dynamic, normal_sign) = match (b1, b2) {
            (Some(b), None) => (c1, b, c2, false, -1.0),
            (None, Some(b)) => (c2, b, c1, false, 1.0),
            (Some(x), Some(y)) if x.1.mass() <= y.1.mass() => (c1, x, c2, true, -1.0),
            (Some(_), Some(y)) => (c2, y, c1, true, 1.0),
            _ => return None,
        };
        let (mover_h, mover_b) = mover_b;
        let mass = mover_b.mass();
        let n = event.normal * normal_sign; // from the other side toward the mover
        // Travelling the way it went into the step: the solver may have stopped it since.
        let v = region
            .velocity_before(mover_h)
            .unwrap_or_else(|| mover_b.linvel());
        let tangent = v - n * v.dot(n);
        let ext = mover_c.compute_aabb().half_extents() * 2.0;
        // Along the travel when sliding; else along the shape's longest axis lying flat.
        let flat = |d: Vec3| Vec3::new(d.x, 0.0, d.z);
        let forward = if tangent.length() > 0.2 {
            flat(tangent)
        } else {
            let half = mover_c.shape().compute_local_aabb().half_extents();
            let rot = mover_c.rotation();
            [Vec3::X * half.x, Vec3::Y * half.y, Vec3::Z * half.z]
                .map(|axis| flat(rot * axis))
                .into_iter()
                .fold(Vec3::ZERO, |a, b| {
                    if b.length_squared() > a.length_squared() {
                        b
                    } else {
                        a
                    }
                })
        }
        .normalize_or(Vec3::NEG_Z);
        Some(Impact {
            event,
            body: convert::entity_of(mover_b.user_data),
            mass,
            other_static: !other_dynamic,
            other_surface: convert::surface_of(other_c.user_data),
            normal: n,
            tangent_speed: tangent.length(),
            size: [ext.x.min(ext.z).max(0.05), ext.x.max(ext.z).max(0.05)],
            forward,
        })
    }

    /// After a rebuild or a move between regions, end contacts that no longer exist.
    pub fn recheck_contacts(&mut self) {
        let keys = std::mem::take(&mut self.contacts.recheck);
        for key in keys {
            if !self.contacts.touching.contains_key(&key) {
                continue;
            }
            let still = (|| {
                let c1 = self.colliders.get(&key.0)?;
                let c2 = self.colliders.get(&key.1)?;
                for (r1, h1) in &c1.handles {
                    for (r2, h2) in &c2.handles {
                        if r1 == r2 {
                            let pair = pair_between(&self.region(*r1).world, *h1, *h2);
                            if pair.is_some_and(|p| p.has_any_active_contact())
                                || self
                                    .region(*r1)
                                    .world
                                    .narrow_phase
                                    .intersection_pair(*h1, *h2)
                                    == Some(true)
                            {
                                return Some(true);
                            }
                        }
                    }
                }
                Some(false)
            })()
            .unwrap_or(false);
            if !still {
                let (a, b, s) = self.contacts.touching.remove(&key).unwrap();
                self.contacts.out.push(ended(a, b, s));
            }
        }
    }
}

/// The deepest point of a contact pair: (distance, region-local point on collider 1, normal).
fn deepest(world: &PhysicsWorld, pair: &ContactPair) -> Option<(f32, Vec3, Vec3)> {
    let c1 = world.colliders.get(pair.collider1)?;
    let mut best: Option<(f32, Vec3, Vec3)> = None;
    for m in pair.manifolds() {
        for c in &m.points {
            if best.is_none_or(|d| c.dist < d.0) {
                best = Some((
                    c.dist,
                    c1.position().transform_point(c.local_p1),
                    m.data.normal,
                ));
            }
        }
    }
    best
}

/// [`deepest`]'s point and normal.
fn deepest_point(world: &PhysicsWorld, pair: &ContactPair) -> Option<(Vec3, Vec3)> {
    deepest(world, pair).map(|(_, p, n)| (p, n))
}

/// One end of a joint: a simulated body, or a fixed point in the world.
#[derive(Clone, Copy)]
enum JointSide {
    Body(Entity),
    World(DVec3),
}

fn ended(a: Entity, b: Entity, sensor: bool) -> ContactEvent {
    ContactEvent {
        phase: ContactPhase::Ended,
        a,
        b,
        point: DVec3::ZERO,
        normal: Vec3::ZERO,
        impulse: 0.0,
        sensor,
    }
}

fn locked_axes(lock: [bool; 3]) -> LockedAxes {
    let mut axes = LockedAxes::empty();
    if lock[0] {
        axes |= LockedAxes::ROTATION_LOCKED_X;
    }
    if lock[1] {
        axes |= LockedAxes::ROTATION_LOCKED_Y;
    }
    if lock[2] {
        axes |= LockedAxes::ROTATION_LOCKED_Z;
    }
    axes
}

fn body_params(builder: RigidBodyBuilder, desc: &RigidBody) -> RigidBodyBuilder {
    builder
        .linear_damping(convert::damping(desc.linear_damping))
        .angular_damping(convert::damping(desc.angular_damping))
        .gravity_scale(desc.gravity_scale)
        .ccd_enabled(desc.ccd)
        .can_sleep(desc.can_sleep)
        .locked_axes(locked_axes(desc.lock_rotation))
}

/// A heavy body this many times as heavy as a link of the chain it hangs on also hangs on a
/// hidden rope ([`Simulation::hang_loads`]): the mass ratio past which a group can't be
/// articulated either.
pub const LOAD_RATIO: f32 = 100.0;

/// A hidden rope carrying a heavy body from its chain's pin ([`Simulation::hang_loads`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadLine {
    pub joint: ImpulseJointHandle,
    /// The heavy body.
    pub body: RigidBodyHandle,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A region's world takes bodies, refreshes without time passing, loses some (migrated
    /// out) and only then steps: the order a region sees when zones wake one a frame.
    #[test]
    fn a_region_steps_after_refreshes_and_departures() {
        let mut r = Region::new(DVec3::ZERO, &PhysicsSettings::default());
        let w = &mut r.world;
        let bodies: Vec<RigidBodyHandle> = (0..20)
            .map(|i| {
                let at = Vec3::new(i as f32 * 3.0, 0.0, 0.0);
                let rb = w.insert_body(RigidBodyBuilder::dynamic().translation(at));
                w.insert_collider(ColliderBuilder::cuboid(0.5, 0.5, 0.5), Some(rb));
                rb
            })
            .collect();
        w.integration_parameters.dt = 0.0;
        w.step();
        for h in &bodies[..6] {
            w.remove_body(*h);
        }
        w.integration_parameters.dt = 1.0 / 60.0;
        w.step();
        assert_eq!(w.bodies.len(), 15);
    }

    /// A car (a box over raycast wheels) doing 25 m/s over a mesh ground isn't swept: it moves
    /// a fraction of its length a substep. Falling at the ground fast, it is. A bullet flying
    /// level over the ground isn't either (the ground's box holds it, a hill at the chunk's
    /// corner, but no triangle comes near its path); at a wall ahead, it is.
    #[test]
    fn a_car_rolling_over_mesh_ground_is_not_swept() {
        #[derive(PartialEq, Clone, Copy)]
        enum Wall {
            None,
            Old,
            New,
        }
        let dt = 1.0 / 120.0;
        let swept = |shape: ColliderBuilder, y: f32, velocity: Vec3, wall: Wall| {
            let mut r = Region::new(DVec3::ZERO, &PhysicsSettings::default());
            let w = &mut r.world;
            // 40 x 40 m of 1 m cells at y = 0, one far corner raised 6 m.
            let n = 40u32;
            let mut vertices = Vec::new();
            for z in 0..=n {
                for x in 0..=n {
                    let y = if x == n && z == n { 6.0 } else { 0.0 };
                    vertices.push(Vec3::new(x as f32 - 20.0, y, z as f32 - 20.0));
                }
            }
            let mut indices = Vec::new();
            for z in 0..n {
                for x in 0..n {
                    let i = z * (n + 1) + x;
                    indices.push([i, i + n + 1, i + 1]);
                    indices.push([i + 1, i + n + 1, i + n + 2]);
                }
            }
            w.insert_collider(ColliderBuilder::trimesh(vertices, indices).unwrap(), None);
            let board = || {
                let at = Vec3::new(0.0, 1.0, 2.5);
                ColliderBuilder::cuboid(2.0, 1.0, 0.05).translation(at)
            };
            if wall == Wall::Old {
                w.insert_collider(board(), None);
            }
            let at = Vec3::new(0.0, y, 0.0);
            let body = w.insert_body(
                RigidBodyBuilder::dynamic()
                    .translation(at)
                    .ccd_enabled(true),
            );
            w.insert_collider(shape, Some(body));
            w.integration_parameters.dt = dt;
            w.step();
            let rb = &mut w.bodies[body];
            rb.set_translation(at, true);
            rb.set_linvel(velocity, true);
            rb.set_angvel(Vec3::ZERO, true);
            if wall == Wall::New {
                // Made since the step: not in the query tree yet.
                let h = w.insert_collider(board(), None);
                r.fresh.push(h);
            }
            crate::step::sweeps_wanted(&r, dt)
        };
        let car = || ColliderBuilder::cuboid(0.88, 0.32, 2.2);
        let ahead = Vec3::new(0.0, 0.0, 25.0);
        assert!(
            !swept(car(), 0.57, ahead, Wall::None),
            "swept rolling over the ground"
        );
        assert!(
            !swept(car(), 0.57, ahead, Wall::Old),
            "swept rolling at a wall 0.2 m a substep"
        );
        let falling = Vec3::new(0.0, -30.0, 0.0);
        assert!(
            swept(car(), 0.57, falling, Wall::None),
            "not swept falling at the ground"
        );
        let shot = || ColliderBuilder::ball(0.02);
        let fast = Vec3::new(0.0, 0.0, 300.0);
        assert!(
            !swept(shot(), 1.0, fast, Wall::None),
            "a shot swept for the ground beside its path"
        );
        assert!(
            swept(shot(), 1.0, fast, Wall::Old),
            "a shot not swept at a wall"
        );
        assert!(
            swept(shot(), 1.0, fast, Wall::New),
            "a shot not swept at a new wall"
        );
        let away = Vec3::new(0.0, 0.0, -300.0);
        assert!(
            !swept(shot(), 1.0, away, Wall::New),
            "a shot swept for a new wall behind it"
        );
    }
}
