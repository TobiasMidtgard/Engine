//! `cargo run -p rocket_range --release` opens the range: a rocket on the pad at the Cape,
//! on the real-scale Earth, ready to fly to orbit.
//!
//! Keys: Space stages (the first press lights the engines and lets go of the pad), G flies
//! the ascent to orbit by itself (closed-loop guidance), J waits on the pad for the next
//! launch window to the Moon, L flies to the Moon and home by itself (from the pad: the
//! ascent first), Z / X full / no throttle, Shift and
//! Ctrl throttle up and down, W S A D Q E pitch, yaw and roll, T holds attitude, `,` and `.`
//! slow down and speed up time (the rails take the ship above 1.5×), M the map, Tab the next
//! rocket, R back to the pad. Drag with the right mouse button to look around the rocket and
//! scroll to come closer or go farther.
//!
//! `--film <dir>` flies the heavy rocket to orbit by itself and saves pictures along the way
//! (with `--headless`, no window), for the proof page; `--film-moon <dir>` flies it to the
//! Moon and home.

mod camera;
mod film;
mod hud;
mod map;
mod visual;

use engine::prelude::*;
use engine::world::{SimulationFocus, VehicleControls};
use engine_space::{SpaceClock, SpaceFrame, StarLight};
use engine_terrain::{FlatPad, PlanetTerrain};
use engine_vehicles::rocket::{AscentGuidance, Rocket, RocketDesign, presets};
use rocket_range::mission::{MoonAfterOrbit, MoonMission, TripBodies, moon_window};
use rocket_range::{PAD_LAT_DEG, PAD_LON_DEG, SIM_HZ};

/// The rocket the range flies now, and the list to pick from.
#[derive(Resource)]
pub struct Range {
    pub designs: Vec<RocketDesign>,
    pub pick: usize,
    pub ship: Option<Entity>,
    /// Ascent target, m (circular).
    pub target_m: f64,
    pub azimuth_deg: f32,
}

impl Range {
    pub fn design(&self) -> &RocketDesign {
        &self.designs[self.pick]
    }
}

fn main() {
    let mut app = App::new();
    engine::core::log::init("info,wgpu=warn,naga=warn");
    {
        let mut config = app.world.resource_mut::<EngineConfig>();
        config.app_name = "Rocket Range".into();
        config.width = 2560;
        config.height = 1440;
    }
    engine::apply_cli_args(&mut app);
    let film = film::Film::from_args();
    app.add_plugins(DefaultPlugins)
        .add_plugins((
            engine_physics::PhysicsPlugin,
            engine_space::SpacePlugin,
            engine_terrain::TerrainPlugin,
            engine_vehicles::VehiclesPlugin,
            engine_vfx::VfxPlugin,
            engine_ui::UiPlugin,
            rocket_range::mission::MoonMissionPlugin,
            rocket_range::entry::EntryPlugin,
        ))
        .add_systems(
            First,
            (
                rocket_range::keep_ground_upright,
                rocket_range::water_only_near_the_ground,
            ),
        )
        .insert_resource(SpaceFrame {
            anchor: "Earth".into(),
            home_lat_deg: PAD_LAT_DEG,
            home_lon_deg: PAD_LON_DEG,
            home_height_m: 0.0,
            ..Default::default()
        })
        .insert_resource(Range {
            designs: vec![
                presets::heavy_reference(),
                presets::light_launcher(),
                presets::sounding_rocket(),
            ],
            pick: 0,
            ship: None,
            target_m: 190_000.0,
            azimuth_deg: 72.06,
        })
        .init_resource::<camera::ViewState>()
        .add_systems(Startup, (setup, hud::spawn))
        .add_systems(
            Update,
            (
                controls,
                visual::dress_parts,
                visual::dress_plasma,
                visual::dress_canopies,
                visual::canopy_visuals,
                visual::capsule_glow_onset.after(engine_vehicles::visuals::plasma_visuals),
                visual::light_beacons,
                visual::flash_beacons,
                hud::update,
                hud::update_trip,
                map::draw,
            ),
        )
        .add_systems(
            PostUpdate,
            (camera::follow, camera::haze_table)
                .chain()
                .after(engine_space::SpacePlaced)
                .before(UpdateSet::Propagate),
        );
    app.world.resource_mut::<FixedTime>().set_hz(SIM_HZ);
    if let Some(film) = film {
        film.install(&mut app);
    }
    app.run();
}

fn setup(mut commands: Commands, mut range: ResMut<Range>) {
    let bodies = engine_space::demo::spawn_solar_system(&mut commands);
    // Earth's ground: a coastal plain with the pad on it and the sea a few km east, as at
    // the Cape.
    let pad = FlatPad {
        lat_deg: PAD_LAT_DEG,
        lon_deg: PAD_LON_DEG,
        radius_m: 600.0,
        blend_m: 2_000.0,
        height_m: 0.0,
        mountains: 0.0,
        sea_azimuth_deg: 90.0,
        sea_distance_m: 3_000.0,
        ..FlatPad::default()
    };
    let earth = PlanetTerrain::earthlike(7)
        .with_radius(6_371_000.0)
        .with_pad(pad);
    commands.entity(bodies["Earth"]).insert((
        Name::new("Earth"),
        earth.home_transform(pad),
        earth,
        engine_space::look::GroundDrawn,
    ));
    // The Moon's ground, for the low passes over it in lunar orbit.
    commands.entity(bodies["Moon"]).insert((
        Name::new("Moon"),
        PlanetTerrain::moon(7).with_radius(1_737_400.0),
    ));
    commands.spawn((
        StarLight::default(),
        DirectionalLight::default(),
        Transform::default(),
    ));
    // The pad: a concrete apron with a flame trench, and a service tower beside the rocket.
    rocket_range::spawn_pad(&mut commands);
    commands.spawn((
        Transform::from_xyz(0.0, -0.5, 0.0),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [120.0, 1.0, 120.0],
            },
            StandardMaterial::hex(0x9a978f).with_roughness(0.9),
        ),
    ));
    commands.spawn((
        Transform::from_xyz(0.0, -0.45, 0.0),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [14.0, 1.0, 50.0],
            },
            StandardMaterial::hex(0x2c2b29).with_roughness(0.95),
        ),
    ));
    let tower_h = 120.0;
    commands.spawn((
        Transform::from_xyz(-24.0, tower_h * 0.5, 0.0),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [12.0, tower_h as f32, 12.0],
            },
            StandardMaterial::hex(0xa8452c)
                .with_roughness(0.7)
                .with_metallic(0.4),
        ),
    ));
    let ship = spawn_ship(&mut commands, range.design());
    range.ship = Some(ship);
    commands.spawn((
        Camera::perspective(50.0),
        Transform::from_xyz(-60.0, 40.0, 140.0).looking_at(DVec3::new(0.0, 50.0, 0.0), Vec3::Y),
        camera::RangeCamera::default(),
    ));
}

/// A rocket standing on the pad, with the focus on it.
pub fn spawn_ship(commands: &mut Commands, design: &RocketDesign) -> Entity {
    let s = engine_vehicles::rocket::spawn(commands, design, Transform::from_xyz(0.0, 0.05, 0.0));
    commands.entity(s.body).insert(SimulationFocus::default());
    s.body
}

/// Keys: staging, throttle, steering, autopilot, time warp, map, next rocket, reset.
#[allow(clippy::too_many_arguments)]
fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut commands: Commands,
    mut range: ResMut<Range>,
    mut view: ResMut<camera::ViewState>,
    mut clock: ResMut<SpaceClock>,
    mut ships: Query<(
        &mut Rocket,
        &mut VehicleControls,
        Option<&AscentGuidance>,
        Has<MoonMission>,
    )>,
    all: Query<Entity, With<Rocket>>,
    trip: Option<Res<TripBodies>>,
) {
    let Some(ship) = range.ship else {
        return;
    };
    if keys.just_pressed(KeyCode::M) {
        view.map = !view.map;
    }
    if keys.just_pressed(KeyCode::Period) {
        clock.warp = next_warp(clock.warp, true);
    }
    if keys.just_pressed(KeyCode::Comma) {
        clock.warp = next_warp(clock.warp, false);
    }
    let window = keys.just_pressed(KeyCode::J);
    if keys.just_pressed(KeyCode::Tab) || keys.just_pressed(KeyCode::R) || window {
        if keys.just_pressed(KeyCode::Tab) {
            range.pick = (range.pick + 1) % range.designs.len();
        }
        if window
            && let Some(at) = trip.as_deref().and_then(|b| {
                moon_window(
                    b,
                    PAD_LAT_DEG,
                    PAD_LON_DEG,
                    range.azimuth_deg as f64,
                    clock.seconds + 600.0,
                )
            })
        {
            // A minute before the window, so the launch is in it.
            clock.seconds = at - 60.0;
        }
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.warp = 1.0;
        commands.queue(|world: &mut World| {
            engine_space::travel_home(world, 0.0);
        });
        let design = range.design().clone();
        range.ship = Some(spawn_ship(&mut commands, &design));
        return;
    }
    let Ok((mut rocket, mut c, guided, to_moon)) = ships.get_mut(ship) else {
        return;
    };
    if to_moon {
        // The trip flies itself; R takes the rocket back to the pad.
        return;
    }
    if keys.just_pressed(KeyCode::L) {
        if rocket.clamped {
            commands.entity(ship).insert((
                AscentGuidance::circular(range.target_m, range.azimuth_deg),
                MoonAfterOrbit,
            ));
        } else {
            commands.entity(ship).insert(MoonMission::default());
        }
        return;
    }
    let dt = time.real_delta_secs();
    if keys.just_pressed(KeyCode::Space) {
        rocket.stage_requests += 1;
        if c.throttle == 0.0 && guided.is_none() {
            c.throttle = 1.0;
        }
    }
    if keys.just_pressed(KeyCode::G) && guided.is_none() {
        commands
            .entity(ship)
            .insert(AscentGuidance::circular(range.target_m, range.azimuth_deg));
    }
    if guided.is_some() {
        // The autopilot flies; any steering key hands control back.
        let manual = [
            KeyCode::W,
            KeyCode::S,
            KeyCode::A,
            KeyCode::D,
            KeyCode::Q,
            KeyCode::E,
        ]
        .iter()
        .any(|k| keys.just_pressed(*k));
        if manual {
            commands.entity(ship).remove::<AscentGuidance>();
            rocket.steer = engine_vehicles::rocket::Steer::Manual;
        }
        return;
    }
    if keys.just_pressed(KeyCode::Z) {
        c.throttle = 1.0;
    }
    if keys.just_pressed(KeyCode::X) {
        c.throttle = 0.0;
    }
    if keys.pressed(KeyCode::ShiftLeft) {
        c.throttle = (c.throttle + dt * 0.5).min(1.0);
    }
    if keys.pressed(KeyCode::ControlLeft) {
        c.throttle = (c.throttle - dt * 0.5).max(0.0);
    }
    let axis =
        |a: KeyCode, b: KeyCode| keys.pressed(a) as i32 as f32 - keys.pressed(b) as i32 as f32;
    c.pitch = axis(KeyCode::S, KeyCode::W);
    c.yaw = axis(KeyCode::D, KeyCode::A);
    c.steer = axis(KeyCode::E, KeyCode::Q);
    if keys.just_pressed(KeyCode::T) {
        rocket.sas = !rocket.sas;
    }
}

/// The time warp steps.
const WARPS: [f64; 10] = [
    1.0,
    2.0,
    5.0,
    10.0,
    50.0,
    100.0,
    1_000.0,
    10_000.0,
    100_000.0,
    1_000_000.0,
];

fn next_warp(now: f64, up: bool) -> f64 {
    let i = WARPS.iter().position(|w| *w >= now - 1e-9).unwrap_or(0);
    if up {
        WARPS[(i + 1).min(WARPS.len() - 1)]
    } else {
        WARPS[i.saturating_sub(1)]
    }
}
