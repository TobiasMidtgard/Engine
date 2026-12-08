//! Boosters that come home: a landing pad a short walk from the launch pad, and the rule that
//! a dropped stage with a control core, engines and folding legs flies itself back to it
//! ([`LandingGuidance`]) while the rest of the ship goes on to orbit.

use engine::prelude::*;
use engine::world::SimulationFocus;
use engine::world::physics::{Collider, RigidBody};
use engine_vehicles::rocket::{AscentGuidance, LandingGuidance, Rocket, RocketDesign};

/// Where the landing pad is from the launch pad, m (world axes at the pad: +Y up, north −Z):
/// 457 m to the west-south-west, inside the range's flat ground.
pub const LANDING_PAD_OFFSET: DVec3 = DVec3::new(-420.0, 0.0, 180.0);

/// Radius of the landing pad's concrete, m, and how far its top stands over the ground.
pub const LANDING_PAD_RADIUS_M: f32 = 45.0;
pub const LANDING_PAD_TOP_M: f64 = 0.3;

/// The ascent the reusable launcher (the vehicle creator's preset) flies: due east to a
/// 250 km orbit, its booster let go early and steep with 110 t of propellant kept for the
/// way home (Falcon 9 keeps about a tenth of its load to come back to the launch site).
pub fn reusable_ascent() -> AscentGuidance {
    AscentGuidance {
        reserve_kg: 110_000.0,
        handover_gamma_deg: 40.0,
        ..AscentGuidance::circular(250_000.0, 90.0)
    }
}

/// The landing pad's body: boosters land at the middle of its top.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LandingPad;

impl LandingPad {
    /// The middle of the pad's top, from its body's transform.
    pub fn top(transform: &Transform) -> DVec3 {
        transform.translation + (transform.rotation * Vec3::Y).as_dvec3() * 1.0
    }
}

/// The landing pad's collider (a slab two metres thick with its top
/// [`LANDING_PAD_TOP_M`] over the ground).
pub fn spawn_landing_pad(commands: &mut Commands) -> Entity {
    let r = LANDING_PAD_RADIUS_M;
    commands
        .spawn((
            Transform::from_translation(
                LANDING_PAD_OFFSET + DVec3::new(0.0, LANDING_PAD_TOP_M - 1.0, 0.0),
            ),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(r, 1.0, r)),
            LandingPad,
        ))
        .id()
}

/// How far under a design's origin its lowest solid point is, m: stand it this high over the
/// pad (legs folded) and it rests on its engines.
pub fn standing_height(design: &RocketDesign) -> f64 {
    use engine_vehicles::rocket::PartKind;
    let mut lowest = 0.0f32;
    for p in &design.parts {
        if matches!(p.kind, PartKind::Fin | PartKind::Legs) || p.radius_m <= 0.0 {
            continue;
        }
        let axis = p.rotation * Vec3::Y;
        let reach = (axis.y * p.length_m * 0.5).abs()
            + p.radius_m.max(p.top_radius()) * (1.0 - axis.y * axis.y).max(0.0).sqrt();
        lowest = lowest.min(p.position.y - reach);
    }
    -lowest as f64
}

/// A stage that was just dropped and can fly itself home?
fn comes_home(rocket: &Rocket) -> bool {
    let d = &rocket.design;
    let any = |f: &dyn Fn(usize) -> bool| rocket.parts.iter().any(|&i| f(i));
    rocket.controlled
        && !rocket.parts.contains(&d.root())
        && any(&|i| d.parts[i].engine.is_some())
        && any(&|i| d.parts[i].legs.as_ref().is_some_and(|l| l.folds))
}

/// Puts [`LandingGuidance`] to the landing pad on every dropped stage that can use it, and
/// the simulation's focus with it (above the ship's own, so the world follows the landing).
#[allow(clippy::type_complexity)]
pub fn home_boosters(
    mut commands: Commands,
    pads: Query<&Transform, With<LandingPad>>,
    dropped: Query<(Entity, &Rocket), (Added<Rocket>, Without<LandingGuidance>)>,
) {
    let Some(pad) = pads.iter().next() else {
        return;
    };
    for (entity, rocket) in &dropped {
        if comes_home(rocket) {
            commands.entity(entity).insert((
                LandingGuidance::home(LandingPad::top(pad)),
                SimulationFocus { priority: 5 },
            ));
        }
    }
}

/// The landing pad's rule ([`home_boosters`]); spawn the pad with [`spawn_landing_pad`].
pub struct RecoveryPlugin;

impl Plugin for RecoveryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            home_boosters.before(engine_vehicles::VehicleSet::Controls),
        );
    }
}
