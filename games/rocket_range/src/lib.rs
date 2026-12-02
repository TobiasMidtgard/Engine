//! The rocket range: a launch pad on the real Earth (the space module's Solar System at
//! full scale), rockets from `engine_vehicles::rocket`, and the checks that prove their
//! flight and the orbits they reach are right.
//!
//! [`sim_app`] builds the simulation without a window or renderer, for tests and the
//! headless proof runs; the game adds cameras, the HUD and the map on top.

use engine::core::time::TimeSource;
use engine::prelude::*;
use engine::world::physics::{Collider, RigidBody};
use engine::world::{Ground, GroundQuery, GroundSample, SurfaceId};
use engine_space::{SpaceFrame, SpacePlugin, SpaceState, demo};
use engine_vehicles::VehiclesPlugin;
use std::sync::{Arc, Mutex};

/// Where the range's pad is: Launch Complex 39A at Cape Canaveral (28.608° N, 80.604° W).
pub const PAD_LAT_DEG: f64 = 28.608;
pub const PAD_LON_DEG: f64 = -80.604;

/// Fixed step of the simulation, Hz.
pub const SIM_HZ: f64 = 60.0;

/// The simulation alone: world, Rapier physics, the Solar System anchored on Earth with
/// the pad at the world origin (+Y up, north −Z), and vehicles. Time is manual at
/// [`SIM_HZ`]: every `app.update()` is one step.
pub fn sim_app() -> App {
    let mut app = App::new();
    app.add_plugins(engine::world::WorldPlugin)
        .add_plugins(engine_physics::PhysicsPlugin)
        .insert_resource(engine::render::Atmosphere::earth())
        .insert_resource(SpaceFrame {
            anchor: "Earth".into(),
            home_lat_deg: PAD_LAT_DEG,
            home_lon_deg: PAD_LON_DEG,
            home_height_m: 0.0,
            ..Default::default()
        })
        .add_plugins(SpacePlugin)
        .add_plugins(VehiclesPlugin);
    add_sea_level(&mut app);
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / SIM_HZ,
        });
    app.world.resource_mut::<FixedTime>().set_hz(SIM_HZ);
    {
        let mut commands = app.world.commands();
        demo::spawn_solar_system(&mut commands);
        spawn_pad(&mut commands);
    }
    app.world.flush();
    // Let the space module place the bodies and write gravity.
    app.update();
    app
}

/// Earth's sea level as the world's ground, for the simulation without a terrain (tests and
/// proof runs): a sphere round Earth's center wherever the space module puts it. The
/// default ground is a flat plane at y = 0, which a rocket a couple of thousand kilometers
/// downrange is "under" (the planet curves away beneath the world's flat axes), and physics
/// holds a body that falls under its ground as lost.
pub fn add_sea_level(app: &mut App) {
    let sea = SeaLevel::default();
    app.insert_resource(Ground(Arc::new(sea.clone())))
        .insert_resource(sea)
        .add_systems(PostUpdate, track_sea_level);
}

#[derive(Resource, Clone)]
pub struct SeaLevel {
    center: Arc<Mutex<(DVec3, f64)>>,
}

impl Default for SeaLevel {
    fn default() -> Self {
        Self {
            center: Arc::new(Mutex::new((
                DVec3::new(0.0, -6_371_000.0, 0.0),
                6_371_000.0,
            ))),
        }
    }
}

impl GroundQuery for SeaLevel {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        let (c, r) = *self.center.lock().ok()?;
        let (dx, dz) = (p.x - c.x, p.z - c.z);
        let h2 = r * r - dx * dx - dz * dz;
        if h2 < 0.0 {
            return None;
        }
        let y = c.y + h2.sqrt();
        Some(GroundSample {
            height: y,
            normal: ((DVec3::new(p.x, y, p.z) - c) / r).as_vec3(),
            surface: SurfaceId(3),
        })
    }
}

fn track_sea_level(space: Option<Res<SpaceState>>, sea: Res<SeaLevel>) {
    if let Some(earth) = space.as_ref().and_then(|s| s.body("Earth"))
        && let Ok(mut c) = sea.center.lock()
    {
        *c = (earth.world_position, earth.radius_m);
    }
}

/// The pad: a 120 m concrete apron with its top at y = 0.
pub fn spawn_pad(commands: &mut Commands) -> Entity {
    commands
        .spawn((
            Transform::from_xyz(0.0, -1.0, 0.0),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(60.0, 1.0, 60.0)),
        ))
        .id()
}

/// Spawn a rocket design standing on the pad, with the simulation focus on it.
pub fn spawn_on_pad(app: &mut App, design: &engine_vehicles::rocket::RocketDesign) -> Entity {
    let body = {
        let mut commands = app.world.commands();
        let s = engine_vehicles::rocket::spawn(
            &mut commands,
            design,
            Transform::from_xyz(0.0, 0.05, 0.0),
        );
        commands
            .entity(s.body)
            .insert(engine::world::SimulationFocus::default());
        s.body
    };
    app.world.flush();
    body
}
