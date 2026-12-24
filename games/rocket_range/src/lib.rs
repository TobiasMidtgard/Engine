//! The rocket range: a launch pad on the real Earth (the space module's Solar System at
//! full scale), rockets from `engine_vehicles::rocket`, and the checks that prove their
//! flight and the orbits they reach are right.
//!
//! [`sim_app`] builds the simulation without a window or renderer, for tests and the
//! headless proof runs; the game adds cameras, the HUD and the map on top.

pub mod apollo;
pub mod artemis;
pub mod cape;
pub mod crew_return;
pub mod entry;
pub mod juno;
pub mod mars;
pub mod mars_trip;
pub mod mission;
pub mod recovery;
pub mod rendezvous;
pub mod shuttle;
pub mod starship;
pub mod webb;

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

/// The pad on the game's Earth: a coastal plain with the sea a few km east, as at the Cape.
pub fn range_pad() -> engine_terrain::FlatPad {
    engine_terrain::FlatPad {
        lat_deg: PAD_LAT_DEG,
        lon_deg: PAD_LON_DEG,
        radius_m: 600.0,
        blend_m: 2_000.0,
        height_m: 0.0,
        mountains: 0.0,
        sea_azimuth_deg: 90.0,
        sea_distance_m: 3_000.0,
        ..engine_terrain::FlatPad::default()
    }
}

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
        .add_plugins(VehiclesPlugin)
        .add_plugins(recovery::RecoveryPlugin);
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
        recovery::spawn_landing_pad(&mut commands);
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

/// How high over Earth's sea level the [`SeaLevel`] ground answers, m.
const EARTH_GROUND_REACH_M: f64 = 2_000_000.0;

/// How far from straight up world +Y may lean for the [`SeaLevel`] ground to answer (cos 30°).
const SEA_COLUMN_COS: f64 = 0.866;

#[derive(Resource, Clone)]
pub struct SeaLevel {
    center: Arc<Mutex<(DVec3, f64)>>,
    /// The body it is the level of, and how far over that body's datum it lies, m.
    of: Arc<Mutex<(String, f64)>>,
}

impl Default for SeaLevel {
    fn default() -> Self {
        Self {
            center: Arc::new(Mutex::new((
                DVec3::new(0.0, -6_371_000.0, 0.0),
                6_371_000.0,
            ))),
            of: Arc::new(Mutex::new(("Earth".into(), 0.0))),
        }
    }
}

impl SeaLevel {
    /// Make it the level `height_m` over another body's datum (a Mars landing's plain, with
    /// no terrain in the simulation).
    pub fn set_body(&self, body: &str, height_m: f64) {
        if let Ok(mut of) = self.of.lock() {
            *of = (body.into(), height_m);
        }
    }
}

impl GroundQuery for SeaLevel {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        let (c, r) = *self.center.lock().ok()?;
        // Only over Earth: anywhere else (out at the Moon, in a world turned so that Earth
        // lies straight "below" a ship there) there is no ground. Answering for the whole
        // column under Earth's disc put the sea 380 000 km away under a ship passing low over
        // the Moon, and physics lifted it out at 600 m/s.
        if (p - c).length() > r + EARTH_GROUND_REACH_M {
            return None;
        }
        // And only where world +Y is near the local up: the sea is sampled down the world's
        // column, and away from the top of the globe that column meets the sphere high above
        // a ship's true sea level. Falling home at 10 km/s in a fixed (not turning) frame, a
        // ship 1 108 km up found that sea above it and physics stopped it dead. Down low the
        // world turns with Earth with its home under the ship, so +Y is up there.
        if (p - c).normalize_or(DVec3::Y).y < SEA_COLUMN_COS {
            return None;
        }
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

/// A ground answered only on the upper side of its planet as the world sees it (where the
/// surface's normal leans less than 60° from world +Y). Planet terrains report the surface
/// point on the radial line through a point; on the far side of the globe from the world's
/// top that point lies above anything there, and physics holds a body it finds under its
/// ground as lost.
pub struct UprightGround(pub Arc<dyn GroundQuery>);

impl GroundQuery for UprightGround {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        self.0
            .sample(p)
            .filter(|s| s.normal.y >= 0.5 && p.y - s.height < EARTH_GROUND_REACH_M)
    }

    fn height(&self, p: DVec3) -> Option<f64> {
        self.sample(p).map(|s| s.height)
    }
}

/// No ground anywhere: out between the worlds, where no planet's terrain answers.
pub struct NoGround;

impl GroundQuery for NoGround {
    fn sample(&self, _p: DVec3) -> Option<GroundSample> {
        None
    }
}

/// Is `g` the world's default ground, the flat plane at y = 0 everywhere? Asked where no
/// planet's surface is flat and level at y = 0 (a terrain there answers the radial surface
/// point, nowhere near it).
fn is_flat_default(g: &dyn GroundQuery) -> bool {
    [
        DVec3::new(1e15, -1e15, 3e14),
        DVec3::new(-2e14, 5e14, -1e15),
    ]
    .into_iter()
    .all(|p| {
        g.sample(p)
            .is_some_and(|s| s.height == 0.0 && s.normal == Vec3::Y)
    })
}

/// Keeps the world's ground right for space as the terrain module installs and removes it:
/// a planet's terrain is wrapped in [`UprightGround`], and the flat default the terrain module
/// puts back when no terrain answers (far from every planet) becomes [`NoGround`]. That plane
/// at y = 0 lay 12 km above the ship 39 000 km out from the Moon, falling in at 1.2 km/s:
/// physics held it as fallen out of the world, still, with its thrusters firing against
/// nothing, and the burn there could not turn.
pub fn keep_ground_upright(mut ground: ResMut<Ground>, mut ours: Local<usize>) {
    let at = Arc::as_ptr(&ground.bypass_change_detection().0) as *const () as usize;
    if at != *ours {
        let inner = ground.0.clone();
        ground.0 = if is_flat_default(inner.as_ref()) {
            Arc::new(NoGround)
        } else {
            Arc::new(UprightGround(inner))
        };
        *ours = Arc::as_ptr(&ground.0) as *const () as usize;
    }
}

/// Above this altitude over the world's anchor the focus ship floats in no water, m.
const WATER_REACH_M: f64 = 20_000.0;

/// Water floats things only near the ground: physics' buoyancy is on while the focus rocket is
/// below [`WATER_REACH_M`] (or none flies). A planet's rivers and lakes answer the world's
/// water for the lake on the radial line under a point, as a world height; 2 700 km over Earth
/// on the way home from the Moon, with Earth's center off to the side of the world's axes, a
/// lake's surface came out above the capsule, and physics' water drag took 5.4 of its 9.3 km/s
/// in a second (it entered at 7.1 km/s, straight down).
pub fn water_only_near_the_ground(
    rockets: Query<&engine_vehicles::rocket::Rocket, With<engine::world::SimulationFocus>>,
    mut settings: ResMut<engine_physics::PhysicsSettings>,
) {
    let near = rockets
        .iter()
        .all(|r| r.telemetry.altitude_m < WATER_REACH_M);
    if settings.buoyancy != near {
        settings.buoyancy = near;
    }
}

fn track_sea_level(space: Option<Res<SpaceState>>, sea: Res<SeaLevel>) {
    let Some((name, lift)) = sea.of.lock().ok().map(|o| o.clone()) else {
        return;
    };
    if let Some(body) = space.as_ref().and_then(|s| s.body(&name))
        && let Ok(mut c) = sea.center.lock()
    {
        *c = (body.world_position, body.radius_m + lift);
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

#[cfg(test)]
mod ground_tests {
    use super::*;

    #[test]
    fn the_flat_default_ground_is_told_from_a_planet_s() {
        assert!(is_flat_default(Ground::default().0.as_ref()));
        assert!(!is_flat_default(&SeaLevel::default()));
        assert!(!is_flat_default(&NoGround));
    }
}
