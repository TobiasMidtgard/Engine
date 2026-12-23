//! Rockets and missiles built from parts: stages, tanks and engines whose thrust and Isp
//! follow the air pressure, decouplers that drop spent stages as bodies of their own,
//! gimballed steering, drag by Mach number and heating on the way home.
//!
//! [`design`] holds the plain-data [`RocketDesign`] a vehicle creator writes and the
//! [`stage_stats`] it shows.

pub mod bellyflop;
pub mod deploy;
pub mod design;
pub mod docking;
pub mod flight;
pub mod glide;
pub mod guidance;
pub mod landing;
pub mod presets;
pub mod rendezvous;
pub mod shield;

pub use bellyflop::{BellyflopEvent, BellyflopGuidance, BellyflopPhase, BellyflopSample, Splash};
pub use deploy::{DeployPreview, DeployStrut, DeploySwing, Deployable};
pub use design::{
    DecouplerSpec, EngineSpec, FinSpec, GuidanceSpec, HeatShieldSpec, LegSpec, ParachuteSpec,
    PartKind, PartSpec, Propellant, RcsSpec, ReactionWheelSpec, RocketDesign, StageEvent,
    StageStats, TankSpec, stage_stats,
};
pub use flight::{
    CUT_AWAY_RATIO, ChuteRun, Rocket, RocketTelemetry, SpawnedRocket, Steer, axial_cd, blunt_cd,
    point_rotation, spawn,
};
pub use glide::{
    GearSpec, GlideEvent, GlideGuidance, GlidePhase, GlideSample, Landing, WingRun, WingSpec,
};
pub use guidance::{AscentEvent, AscentGuidance, AscentPhase, AscentSample};
pub use landing::{
    LandingEvent, LandingGuidance, LandingPhase, LandingSample, Touchdown, stopping_distance,
};

use engine_core::prelude::*;

/// One part of a flying rocket: a child entity of the rocket's body, placed at the part's
/// craft-local pose. A vehicle creator parents its drawn model under it; when the part's
/// stage drops away the entity moves to the dropped body with it, so its model follows.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RocketPart {
    /// `PartSpec::part` of the design.
    pub index: u32,
    /// The design part's `stage` number.
    pub stage: u32,
}
