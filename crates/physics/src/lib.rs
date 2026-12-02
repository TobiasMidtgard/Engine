#![doc = include_str!("../README.md")]

mod api;
mod articulation;
pub mod audit;
mod breaking;
mod budget;
mod buoyancy;
mod capsule_box;
mod character;
mod cones;
mod convert;
mod debug;
pub mod demo;
mod fine;
pub mod fit;
mod grounding;
mod lod;
mod mesh_contacts;
mod precise;
mod queries;
mod report;
mod rolling;
mod settings;
mod shape_jobs;
mod shift;
mod sim;
mod simplify;
mod step;

use std::sync::Arc;

use engine_core::prelude::*;
use engine_world::physics::{self as contract, PhysicsQueries};
use engine_world::{GroundContact, NoiseEvent, WorldImpulse};
use parking_lot::RwLock;

pub use breaking::BreakTorque;
pub use debug::PhysicsDebug;
pub use engine_world::physics::{Fit, FitCollider};
pub use fine::FineSteps;
pub use settings::PhysicsSettings;

/// Rigid-body physics on Rapier: bodies, colliders, joints, characters and scene queries,
/// behind the `engine_world::physics` contract. Add exactly one physics plugin.
pub struct PhysicsPlugin;

/// The simulation, shared between the step (writer) and [`PhysicsQueries`] (readers).
#[derive(Resource, Clone)]
pub(crate) struct SharedSimulation(pub(crate) Arc<RwLock<sim::Simulation>>);

/// What the last physics step did (read-only; also in `Diagnostics` as `physics.*`).
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhysicsStats {
    /// Dynamic and kinematic bodies plus characters.
    pub bodies: usize,
    /// Bodies that are moving (not asleep).
    pub awake: usize,
    /// Rapier worlds in use (see the crate docs on regions).
    pub regions: usize,
    /// Collider pairs touching.
    pub touching: usize,
    /// Time the last step's own work took (sync, simulate, write back), milliseconds; not
    /// what ran beside it.
    pub step_ms: f64,
    /// How far big simulations are degraded to keep steps within
    /// [`PhysicsSettings::step_budget_ms`]: 0 (not at all) to 3.
    pub load_level: u8,
    /// Substeps in the last fixed step.
    pub substeps: u32,
    /// Joints solved as articulations (see [`PhysicsSettings::articulated_joints`]).
    pub articulated: usize,
    /// Static colliders copied into regions, all regions together (a static shared by two
    /// regions counts twice).
    pub static_copies: usize,
    /// Awake bodies simulated coarsely, far from every focus (see
    /// [`PhysicsSettings::coarse_beyond_m`]).
    pub coarse_awake: usize,
    /// Awake bodies simulated at half rate, farther still (see
    /// [`PhysicsSettings::half_rate_beyond_m`]).
    pub half_rate_awake: usize,
    /// Awake bodies in regions stepping in fine substeps (see [`FineSteps`]).
    pub fine_awake: usize,
    /// Bodies not asleep in regions resting past the world's `SimulationRange`: held where
    /// they are, not stepping, until a focus comes back within range.
    pub resting_awake: usize,
    /// Bodies in dormant regions: asleep and apart from everything awake, so they sit steps
    /// out though a region near them keeps stepping.
    pub dormant: usize,
    /// Bodies held asleep until the ground under them loads (past the simulation range, with
    /// no collider under them yet).
    pub ungrounded: usize,
}

impl PhysicsStats {
    fn from_sim(sim: &sim::Simulation, step_ms: f64, substeps: u32) -> Self {
        let (mut by_tier, mut fine_awake, mut dormant) = ([0usize; 4], 0, 0);
        for (_, r) in sim.live_regions() {
            if r.dormant {
                dormant += r.world.bodies.iter().filter(|(_, b)| !b.is_fixed()).count();
            }
            let awake = r
                .world
                .bodies
                .iter()
                .filter(|(_, b)| !b.is_fixed() && !b.is_sleeping())
                .count();
            by_tier[r.tier.min(lod::REST) as usize] += awake;
            if r.fine.is_some() {
                fine_awake += awake;
            }
        }
        let awake = by_tier.iter().sum();
        Self {
            bodies: sim.bodies.len() + sim.characters.len(),
            awake,
            regions: sim.live_regions().count(),
            touching: sim.contacts.touching.len(),
            step_ms,
            load_level: sim.load.level,
            substeps,
            articulated: sim
                .joints
                .values()
                .filter(|j| matches!(j.created, Some((_, sim::JointHandle::Articulated { .. }))))
                .count(),
            static_copies: sim.live_regions().map(|(_, r)| r.statics.len()).sum(),
            coarse_awake: by_tier[1],
            half_rate_awake: by_tier[2],
            fine_awake,
            resting_awake: by_tier[3],
            dormant,
            ungrounded: sim.ungrounded.len(),
        }
    }
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        contract::claim_backend(app, "engine_physics (rapier3d)");
        let shared = Arc::new(RwLock::new(sim::Simulation::default()));
        app.insert_resource(SharedSimulation(shared.clone()))
            .insert_resource(PhysicsQueries(Arc::new(queries::RapierQueries(shared))))
            .init_resource::<PhysicsSettings>()
            .init_resource::<PhysicsStats>()
            .init_resource::<PhysicsDebug>()
            .init_resource::<step::PendingRemovals>()
            // Normally added by `WorldPlugin`; repeated so plugin order doesn't matter.
            .init_resource::<engine_world::Gravity>()
            .init_resource::<engine_world::SurfaceMaterials>()
            .init_resource::<engine_world::FocusPoints>()
            .add_message::<contract::ApplyImpulse>()
            .add_message::<contract::ContactEvent>()
            .add_message::<WorldImpulse>()
            .add_message::<GroundContact>()
            .add_message::<NoiseEvent>()
            .add_message::<engine_world::WorldShift>()
            .register_resource::<PhysicsSettings>(
                "Physics tuning: solver iterations, substep length (s), region radius (m), \
                 freeze distance (m), max speed (m/s), contact/impact events, buoyancy, blasts.",
            )
            .register_resource::<PhysicsDebug>(
                "Physics debug drawing (needs DebugPlugin): colliders, contacts, joints, \
                 regions, centers_of_mass, velocities (bools), radius_m around the focus, on_top.",
            )
            .register_resource::<PhysicsStats>(
                "Last physics step (read-only): bodies, awake bodies, regions, touching pairs, \
                 step time (ms), substeps.",
            )
            .init_resource::<step::StepCarry>()
            .init_resource::<step::InFlight>()
            // `PhysicsSettings::overlap_frame`: Rapier's step runs beside Extract, Render and
            // Last, and is collected at the start of the next frame (or by the next sync, when
            // two fixed steps fall in one frame).
            // (Queued only when a step is pending, so no frame waits for an idle pool.)
            .add_systems(
                First,
                step::step_pending
                    .pipe(engine_core::schedule::queue_when(step::finish_step))
                    .after(engine_core::off_frame::apply_off_frame_system),
            )
            .add_systems(Extract, step::kick_step)
            // Reading the world and writing it back are plain systems (queries, and commands
            // for what they add or take off), so the fixed step's other work runs beside
            // them where it touches none of theirs. `SimSet::DuringPhysics` (water, fire,
            // smoke and cloth fields) starts beside the read too: it touches nothing the read
            // does, and the read was the only physics work left inside the fixed step once
            // Rapier's part ran beside the frame (`overlap_frame`); before, the fields waited
            // for it (0.68 ms a step at the fortress on the RTX 5080 PC, round 29). Rapier's
            // part touches only the simulation, so the fields run beside it as well.
            .add_systems(
                FixedUpdate,
                (
                    step::physics_sync,
                    step::physics_simulate,
                    step::physics_write_back,
                )
                    .chain()
                    .in_set(SimSet::Physics),
            )
            .init_resource::<demo::StationWork>()
            .init_resource::<demo::FloatWork>()
            // The replays take the whole world (they spawn and despawn stations): plain
            // systems check for work and queue them as commands on the steps that have some,
            // as an exclusive system (even one with a run_if) waits for an idle pool every
            // step (engine_core::schedule::queue_when). The cycles tick beside the others.
            .add_systems(
                FixedUpdate,
                (
                    demo::tick_stations,
                    demo::stations_have_work
                        .pipe(engine_core::schedule::queue_when(demo::replay_stations))
                        .in_set(demo::StationReplays),
                )
                    .chain()
                    .in_set(SimSet::Gameplay),
            )
            .add_systems(
                FixedUpdate,
                demo::jenga::drive_rods
                    .in_set(SimSet::Gameplay)
                    .after(demo::StationReplays),
            )
            .add_systems(
                FixedUpdate,
                (
                    demo::tick_floaters,
                    demo::floaters_have_work
                        .pipe(engine_core::schedule::queue_when(demo::replay_floaters)),
                )
                    .chain()
                    .in_set(SimSet::Gameplay),
            )
            // Exclusive work queued as a command on the frames that have some: with `run_if`,
            // each would still wait for an idle pool every frame (`queue_when`).
            .add_systems(
                Update,
                demo::art_busy.pipe(engine_core::schedule::queue_when(demo::finish_art)),
            )
            .add_systems(Update, demo::use_stations)
            .add_systems(
                Update,
                fit::fits_waiting.pipe(engine_core::schedule::queue_when(fit::fit_colliders)),
            )
            .add_systems(
                PostUpdate,
                (shift::shift_simulation, demo::follow_world_shift)
                    .in_set(engine_world::WorldShiftSet::Apply),
            )
            .add_systems(PostUpdate, debug::draw_physics_debug)
            .add_systems(Last, step::note_removals);
        // Only asked for (it reads every drawn mesh): `audit` module docs.
        if std::env::var_os("PHYSICS_COLLIDER_AUDIT").is_some() {
            // After transforms settle: a mesh spawned this frame (a streamed cell, a LOD ghost)
            // still has an identity transform before then, and would be judged at the origin.
            app.add_systems(
                PostUpdate,
                audit::audit_colliders.in_set(engine_core::schedule::UpdateSet::AfterPropagate),
            );
        }
        api::register(app);
    }
}
