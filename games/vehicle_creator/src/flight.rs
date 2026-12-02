//! Test flight: the design leaves the editor as a real vehicle on the apron (the vehicle
//! module's physics, or the rocketry module's for rockets, missiles and spaceships) and a
//! simple pilot flies it, so a design can be seen working: a rocket lights its first stage
//! and climbs on its plume, a car drives off in a long curve, a plane takes off and climbs,
//! an airship drops ballast and motors away. The camera follows it; Fly again returns to
//! the hangar.

use engine::prelude::*;
use engine::world::VehicleControls;
use engine_vehicles::craft::{self, CraftKind};
use engine_vehicles::rocket::Rocket;

use crate::editor::{CraftBody, Editor};

/// The flight under way, if any.
#[derive(Resource, Debug, Default)]
pub struct Flight {
    pub body: Option<Entity>,
    /// Seconds since launch (game time).
    pub t: f32,
    kind: CraftKind,
    /// Where the body started, so the camera can follow its offset.
    start: DVec3,
    /// The most thrust seen since the last staging press (rockets), N.
    peak_thrust: f32,
    /// The plane has rotated off the runway, and the speed it does so at (m/s).
    rotated: bool,
    rotate_at: f32,
    /// Staging presses made, and when the last one was.
    presses: usize,
    last_press: f32,
}

impl Flight {
    pub fn active(&self) -> bool {
        self.body.is_some()
    }

    /// Where the body started (the camera follows its offset from here).
    pub fn start(&self) -> DVec3 {
        self.start
    }
}

/// Start a flight of the editor's design, or end the one under way.
pub fn toggle(world: &mut World) {
    if world.resource::<Flight>().active() {
        stop(world);
    } else {
        start(world);
    }
}

pub fn start(world: &mut World) {
    let (design, lift, stall) = {
        let e = world.resource::<Editor>();
        (e.design.clone(), e.lift, e.stats.number("stall_mps"))
    };
    if design.kind == CraftKind::Boat {
        world.resource_mut::<Editor>().note =
            "Boats need water: the apron has none, so this one stays in the hangar.".into();
        return;
    }
    // The airship floats moored where the editor shows it; everything else stands on the
    // apron.
    let at = DVec3::new(0.0, lift as f64 + 0.02, 0.0);
    let transform = Transform::from_translation(at);
    let body = {
        let mut commands = world.commands();
        craft::compile::spawn(&mut commands, &design, transform)
    };
    world.flush();
    *world.resource_mut::<Flight>() = Flight {
        body: Some(body),
        t: 0.0,
        kind: design.kind,
        start: at,
        peak_thrust: 0.0,
        rotated: false,
        // A little above the clean stall speed, as a pilot would.
        rotate_at: stall.map_or(28.0, |v| v * 1.15),
        presses: 0,
        last_press: 0.0,
    };
    world.resource_mut::<Editor>().note = match design.kind {
        CraftKind::Car => "Test drive: full throttle into a long right-hand curve.",
        CraftKind::Plane => "Test flight: take-off run, rotate, climb out.",
        CraftKind::Airship => "Test flight: drop ballast, engines ahead.",
        _ => "Launch: first stage lit, the next ones staged as each burns out.",
    }
    .into();
}

pub fn stop(world: &mut World) {
    // Everything the flight made: its body and any stages it dropped.
    let mut q = world.query_filtered::<Entity, (
        Or<(With<engine_vehicles::Vehicle>, With<Rocket>)>,
        Without<ChildOf>,
    )>();
    let doomed: Vec<Entity> = q.iter(world).collect();
    for e in doomed {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    *world.resource_mut::<Flight>() = Flight::default();
    let mut ed = world.resource_mut::<Editor>();
    ed.note.clear();
    // Redraw the editor's craft where it stands.
    ed.built = 0;
}

/// The test pilot, and the editor's craft kept out of sight meanwhile.
#[allow(clippy::type_complexity)]
pub fn pilot(
    time: Res<Time>,
    mut flight: ResMut<Flight>,
    mut craft: Query<&mut Transform, (With<CraftBody>, Without<VehicleControls>)>,
    mut q: Query<(
        &Transform,
        &mut VehicleControls,
        Option<&mut Rocket>,
        Option<&engine_vehicles::VehicleTelemetry>,
    )>,
) {
    let Some(body) = flight.body else {
        return;
    };
    for mut t in &mut craft {
        t.translation.y = -10_000.0;
    }
    let Ok((tf, mut c, rocket, tel)) = q.get_mut(body) else {
        return;
    };
    flight.t += time.delta_secs();
    let t = flight.t;
    match flight.kind {
        CraftKind::Car => {
            c.throttle = 0.85;
            c.steer = if t > 2.5 { 0.12 } else { 0.0 };
        }
        CraftKind::Plane => {
            c.throttle = 1.0;
            let v = tel.map_or(0.0, |t| t.airspeed);
            if v > flight.rotate_at {
                flight.rotated = true;
            }
            // Rotate, then hold the nose about 8° up.
            let nose = (tf.rotation * Vec3::NEG_Z).y.asin().to_degrees();
            c.pitch = if flight.rotated {
                ((8.0 - nose) * 0.15).clamp(-0.5, 1.0)
            } else {
                0.0
            };
            let right = (tf.rotation * Vec3::X).y.asin().to_degrees();
            c.steer = (right * 0.03).clamp(-0.3, 0.3);
        }
        CraftKind::Airship => {
            c.lift = if t < 4.0 { 1.0 } else { 0.0 };
            c.throttle = 0.8;
        }
        CraftKind::Boat => {}
        CraftKind::Rocket | CraftKind::Missile | CraftKind::Spaceship => {
            c.throttle = 1.0;
            if let Some(mut r) = rocket {
                let thrust = r.telemetry.thrust_n;
                flight.peak_thrust = flight.peak_thrust.max(thrust);
                // Light the first stage at once; press again a second after the thrust
                // falls away (a stage burned out, or a separation left nothing lit), while
                // presses are left and the last one has been made.
                let pending = flight.presses > r.telemetry.stage;
                let spent = thrust < (flight.peak_thrust * 0.2).max(1.0);
                let due = if flight.presses == 0 {
                    t > 0.2
                } else {
                    spent && t - flight.last_press > 1.0
                };
                if due && !pending && flight.presses < r.telemetry.stages {
                    r.stage();
                    flight.presses += 1;
                    flight.last_press = t;
                    flight.peak_thrust = 0.0;
                }
            }
        }
    }
}
