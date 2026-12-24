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
//! The fifth (Tab) is the crew launcher: K puts the orbital station in orbit over the pad and
//! flies the crew ship up to it and docks, by itself, on Soyuz MS-27's three-hour profile
//! (the ascent into the station's plane, two phasing burns half an orbit apart, the close
//! approach on the thrusters and the capture).
//!
//! The second rocket (Tab) is the reusable launcher, built from the vehicle creator's parts:
//! with G its booster lets go of the upper stage, turns round, flies back and lands on its
//! legs on the pad to the west while the upper stage goes on to orbit, where Space lets its
//! sixty satellites go. B moves the view between the ship and its booster.
//!
//! `--film <dir>` flies the heavy rocket to orbit by itself and saves pictures along the way
//! (with `--headless`, no window), for the proof page; `--film-moon <dir>` flies it to the
//! Moon and home; `--film-landing <dir>` flies the reusable launcher and follows its booster
//! home; `--film-dock <dir>` flies the crew ship to the station and docks; `--film-return
//! <dir>` brings it home from the station to the ground by the range.

mod ariane_mesh;
mod artemis_mesh;
mod atlas_mesh;
mod camera;
mod film;
mod hud;
mod juno_mesh;
mod lm_mesh;
mod map;
mod msl_mesh;
mod shuttle_mesh;
mod starship_mesh;
mod visual;
mod webb_mesh;

use engine::prelude::*;
use engine::world::{SimulationFocus, VehicleControls};
use engine_space::{SpaceClock, SpaceFrame, StarLight};
use engine_terrain::{FlatPad, PlanetTerrain};
use engine_vehicles::craft::CraftDesign;
use engine_vehicles::rocket::{AscentGuidance, LandingGuidance, Rocket, RocketDesign, presets};
use rocket_range::mission::{MoonAfterOrbit, MoonMission, TripBodies, moon_window};
use rocket_range::recovery::{self, LANDING_PAD_OFFSET, LANDING_PAD_RADIUS_M, LANDING_PAD_TOP_M};
use rocket_range::rendezvous::{CrewMission, CrewPhase};
use rocket_range::{PAD_LAT_DEG, PAD_LON_DEG, SIM_HZ};

/// Where the Atlas V 541 carrying Curiosity stands in the range's list.
pub const ATLAS_PICK: usize = 5;
/// Where the Atlas V 551 carrying Juno stands.
pub const JUNO_PICK: usize = 6;
/// Where Starship (Flight 5) stands, on its launch mount beside the catch tower.
pub const STARSHIP_PICK: usize = 7;
/// Where the Ariane 5 ECA carrying the James Webb Space Telescope stands.
pub const WEBB_PICK: usize = 8;
/// Where SLS with Orion (Artemis I) stands, on mobile launcher 1 at pad 39B.
pub const SLS_PICK: usize = 9;

/// The rocket the range flies now, and the list to pick from.
#[derive(Resource)]
pub struct Range {
    pub designs: Vec<RocketDesign>,
    /// The vehicle creator's craft a design was built as (drawn with the creator's parts).
    pub crafts: Vec<Option<CraftDesign>>,
    pub pick: usize,
    pub ship: Option<Entity>,
    /// What the camera and the flight display follow when it is not the ship: a booster on
    /// its way home.
    pub watch: Option<Entity>,
    /// Ascent target, m (circular).
    pub target_m: f64,
    pub azimuth_deg: f32,
}

impl Range {
    pub fn design(&self) -> &RocketDesign {
        &self.designs[self.pick]
    }

    /// The ascent the autopilot flies with this rocket: the reusable launcher's leaves its
    /// booster the propellant to come home.
    pub fn guidance(&self) -> AscentGuidance {
        if self.pick == ATLAS_PICK {
            rocket_range::mars_trip::atlas_ascent(self.azimuth_deg)
        } else if self.pick == JUNO_PICK {
            rocket_range::juno::juno_ascent(self.azimuth_deg)
        } else if self.pick == STARSHIP_PICK {
            rocket_range::starship::starship_ascent()
        } else if self.pick == WEBB_PICK {
            rocket_range::webb::webb_ascent(
                rocket_range::webb::DEFAULT_APOAPSIS_M,
                rocket_range::webb::AZIMUTH_DEG,
            )
        } else if self.pick == SLS_PICK {
            rocket_range::artemis::sls_ascent()
        } else if self.crew() {
            rocket_range::rendezvous::crew_ascent()
        } else if self.crafts[self.pick].is_some() {
            recovery::reusable_ascent()
        } else {
            AscentGuidance::circular(self.target_m, self.azimuth_deg)
        }
    }

    /// How high over the pad the rocket's origin stands, m: a craft from the vehicle creator
    /// has its origin wherever its root part is, so it is stood on its engines.
    pub fn stand_m(&self) -> f64 {
        match &self.crafts[self.pick] {
            Some(_) => recovery::standing_height(self.design()) + 0.05,
            None if self.pick == STARSHIP_PICK => {
                rocket_range::starship::on_mount().translation.y as f64
            }
            None => 0.05,
        }
    }

    /// Is the rocket picked the crew launcher?
    pub fn crew(&self) -> bool {
        self.crafts[self.pick]
            .as_ref()
            .is_some_and(|c| c.name == "Crew launcher")
    }

    /// The rocket on show: the booster being watched, or the ship.
    pub fn shown(&self) -> Option<Entity> {
        self.watch.or(self.ship)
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
    // Engines heard: the audio plugin plays every rocket's `EngineState` (the vehicles
    // module writes one per firing stage). Picture runs and other headless runs stay silent.
    let headless = app.world.resource::<EngineConfig>().headless;
    if film.is_some() || headless {
        app.insert_resource(engine_audio::AudioSettings {
            output: engine_audio::AudioOutput::Off,
            ..Default::default()
        });
    }
    app.add_plugins(DefaultPlugins)
        .add_plugins((
            engine_physics::PhysicsPlugin,
            engine_space::SpacePlugin,
            engine_terrain::TerrainPlugin,
            engine_vehicles::VehiclesPlugin,
            engine_vfx::VfxPlugin,
            engine_ui::UiPlugin,
            engine_audio::AudioPlugin,
            rocket_range::mission::MoonMissionPlugin,
            rocket_range::entry::EntryPlugin,
            recovery::RecoveryPlugin,
        ))
        .add_plugins(rocket_range::rendezvous::CrewMissionPlugin)
        .add_plugins(rocket_range::crew_return::CrewReturnPlugin)
        .add_plugins(rocket_range::mars::MarsPlugin)
        .add_plugins(rocket_range::mars_trip::MarsTripPlugin)
        .add_plugins(rocket_range::juno::JunoPlugin)
        .add_plugins(rocket_range::starship::StarshipPlugin)
        .add_plugins(rocket_range::webb::WebbPlugin)
        .add_plugins((
            rocket_range::apollo::ApolloPlugin,
            rocket_range::apollo::ApolloUpPlugin,
            rocket_range::shuttle::ShuttlePlugin,
        ))
        .add_systems(
            Update,
            (
                msl_mesh::dress_msl,
                atlas_mesh::dress_atlas,
                juno_mesh::dress_juno,
                starship_mesh::dress_starship,
                ariane_mesh::dress_ariane,
                webb_mesh::dress_webb,
                lm_mesh::dress_apollo,
                lm_mesh::tranquility_props,
                shuttle_mesh::dress_shuttle,
                shuttle_mesh::runway_dressing,
                shuttle_mesh::pad_39a,
                artemis_mesh::dress_sls,
                artemis_mesh::pad_39b,
            ),
        )
        .add_systems(
            Update,
            (
                msl_mesh::msl_motion,
                msl_mesh::msl_bridles,
                juno_mesh::juno_motion,
                starship_mesh::arms_motion,
                webb_mesh::webb_motion,
                shuttle_mesh::shuttle_motion,
                artemis_mesh::solar_wing_motion,
                starship_site,
            ),
        )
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
        .insert_resource(range())
        .init_resource::<camera::ViewState>()
        .add_systems(Startup, (setup, hud::spawn))
        .add_systems(Startup, lm_mesh::register_dust)
        .add_systems(
            Update,
            (
                controls,
                visual::dress_parts,
                visual::dress_plasma,
                shuttle_mesh::dress_orbiter_plasma,
                visual::dress_canopies,
                visual::canopy_visuals,
                visual::capsule_glow_onset.after(engine_vehicles::visuals::plasma_visuals),
                visual::light_beacons,
                visual::flash_beacons,
                lm_mesh::lunar_dust,
                hud::update,
                (
                    hud::update_trip,
                    hud::update_recovery,
                    hud::update_crew,
                    hud::update_return,
                    hud::update_mars_trip,
                    hud::update_juno,
                    hud::update_webb,
                    hud::update_mars,
                    hud::update_apollo,
                    hud::update_shuttle,
                )
                    .chain(),
                follow_crew,
                map::draw,
            ),
        )
        .add_systems(
            PostUpdate,
            (
                camera::follow,
                camera::haze_table,
                camera::sky_in_space,
                camera::fill_lamp,
            )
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

/// The rockets the range flies.
fn range() -> Range {
    let reusable = engine_vehicles::craft::presets::reusable_launcher();
    let built = engine_vehicles::craft::compile::rocket_design(
        &reusable,
        &engine_vehicles::craft::resolve(&reusable),
    );
    let crew = engine_vehicles::craft::presets::crew_launcher();
    let crew_built = engine_vehicles::craft::compile::rocket_design(
        &crew,
        &engine_vehicles::craft::resolve(&crew),
    );
    Range {
        designs: vec![
            presets::heavy_reference(),
            built,
            presets::light_launcher(),
            presets::sounding_rocket(),
            crew_built,
            rocket_range::mars_trip::atlas_msl_design(),
            rocket_range::juno::atlas_juno_design(),
            rocket_range::starship::starship_design(),
            rocket_range::webb::ariane_webb_design(),
            rocket_range::artemis::sls_design(),
        ],
        crafts: vec![
            None,
            Some(reusable),
            None,
            None,
            Some(crew),
            None,
            None,
            None,
            None,
            None,
        ],
        pick: 0,
        ship: None,
        watch: None,
        target_m: 190_000.0,
        azimuth_deg: 72.06,
    }
}

/// The landing pad as it is seen: a round concrete apron with its rings and cross.
fn dress_landing_pad(commands: &mut Commands) {
    let r = LANDING_PAD_RADIUS_M;
    let top = LANDING_PAD_TOP_M as f32;
    let at = LANDING_PAD_OFFSET;
    // Discs one on another, each a centimetre prouder than the one under it: concrete, a
    // yellow ring, the dark middle the engines scorch, a white ring.
    let discs: [(f32, u32, f32); 5] = [
        (r, 0x8f8d86, 0.9),
        (r * 0.80, 0xd9b233, 0.75),
        (r * 0.76, 0x4a4946, 0.92),
        (r * 0.36, 0xe6e4dc, 0.75),
        (r * 0.32, 0x3a3937, 0.95),
    ];
    for (i, (radius, color, rough)) in discs.into_iter().enumerate() {
        let height = top + 0.4 + 0.01 * i as f32;
        commands.spawn((
            Transform::from_translation(
                at + DVec3::new(0.0, (top - 0.5 * height + 0.01 * i as f32) as f64, 0.0),
            ),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius,
                    height,
                    segments: 96,
                },
                StandardMaterial::hex(color).with_roughness(rough),
            ),
        ));
    }
    // The cross in the middle.
    for turn in [0.25f32, -0.25] {
        commands.spawn((
            Transform::from_translation(at + DVec3::new(0.0, top as f64 + 0.03, 0.0))
                .with_rotation(Quat::from_rotation_y(turn * std::f32::consts::PI)),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [r * 0.56, 0.04, r * 0.07],
                },
                StandardMaterial::hex(0xe6e4dc).with_roughness(0.75),
            ),
        ));
    }
}

fn setup(mut commands: Commands, mut range: ResMut<Range>) {
    let bodies = engine_space::demo::spawn_solar_system(&mut commands);
    // Earth's ground: a coastal plain with the pad on it and the sea a few km east, as at
    // the Cape.
    let pad = rocket_range::range_pad();
    // Round the Kennedy Space Center: Merritt Island's scrub and marsh, the beach, Banana
    // Creek and the Shuttle Landing Facility's runway 15/33 (the ground the Shuttle lands on).
    let earth = PlanetTerrain::earthlike(7)
        .with_radius(6_371_000.0)
        .with_pad(pad)
        .with_overlay(
            rocket_range::cape::REACH_M,
            rocket_range::cape::BLEND_M,
            rocket_range::cape::height,
        )
        .with_overlay_paint(rocket_range::cape::paint);
    commands.entity(bodies["Earth"]).insert((
        Name::new("Earth"),
        earth.home_transform(pad),
        earth,
        engine_space::look::GroundDrawn,
    ));
    // The Moon's ground, for the low passes over it in lunar orbit, and Tranquility Base's:
    // the mare level round Eagle's spot and West crater and its neighbours over it.
    let (t_lat, t_lon) = rocket_range::apollo::a11::SITE;
    let tranquility = FlatPad {
        lat_deg: t_lat,
        lon_deg: t_lon,
        radius_m: 5_000.0,
        blend_m: 8_000.0,
        height_m: rocket_range::apollo::a11::SITE_HEIGHT_M,
        mountains: 0.0,
        sea_distance_m: 0.0,
        ..FlatPad::default()
    };
    commands.entity(bodies["Moon"]).insert((
        Name::new("Moon"),
        PlanetTerrain::moon(7)
            .with_radius(1_737_400.0)
            .with_pad(tranquility)
            .with_overlay(3_500.0, 1_500.0, rocket_range::apollo::tranquility_height),
    ));
    // Mars's ground, for the landing in Gale crater: the crater's floor flat round the site,
    // 4.5 km under the datum, and Mount Sharp rising to the south-south-east.
    let (site_lat, site_lon) = rocket_range::mars::msl::TARGET;
    let gale = FlatPad {
        lat_deg: site_lat,
        lon_deg: site_lon,
        radius_m: 7_000.0,
        blend_m: 9_000.0,
        height_m: rocket_range::mars::msl::SITE_HEIGHT_M,
        mountains: 1.0,
        mountain_azimuth_deg: 160.0,
        mountain_distance_m: 24_000.0,
        sea_distance_m: 0.0,
        ..FlatPad::default()
    };
    commands.entity(bodies["Mars"]).insert((
        Name::new("Mars"),
        PlanetTerrain::mars(7)
            .with_radius(3_389_500.0)
            .with_pad(gale),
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
        ServiceTower,
    ));
    recovery::spawn_landing_pad(&mut commands);
    dress_landing_pad(&mut commands);
    let ship = spawn_ship(&mut commands, &range);
    range.ship = Some(ship);
    commands.spawn((
        Camera::perspective(50.0),
        Transform::from_xyz(-60.0, 40.0, 140.0).looking_at(DVec3::new(0.0, 50.0, 0.0), Vec3::Y),
        camera::RangeCamera::default(),
    ));
}

/// The range's rocket standing on the pad, with the focus on it.
pub fn spawn_ship(commands: &mut Commands, range: &Range) -> Entity {
    let body = match &range.crafts[range.pick] {
        // A craft from the vehicle creator, with the creator's drawn parts.
        Some(craft) => engine_vehicles::craft::compile::spawn(
            commands,
            craft,
            Transform::from_xyz(0.0, range.stand_m(), 0.0),
        ),
        None => {
            engine_vehicles::rocket::spawn(
                commands,
                range.design(),
                Transform::from_xyz(0.0, range.stand_m(), 0.0),
            )
            .body
        }
    };
    commands.entity(body).insert(SimulationFocus::default());
    body
}

/// What the keys work on: the rocket, its controls, its autopilot, and whether a trip (to the
/// Moon or to Mars) flies it.
type ShipControls = (
    &'static mut Rocket,
    &'static mut VehicleControls,
    Option<&'static AscentGuidance>,
    Has<MoonMission>,
    Has<rocket_range::mars_trip::MarsTrip>,
    Has<rocket_range::juno::JunoTrip>,
    Has<rocket_range::webb::WebbTrip>,
);

/// Keys: staging, throttle, steering, autopilot, time warp, map, next rocket, reset.
#[allow(clippy::too_many_arguments)]
fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut commands: Commands,
    mut range: ResMut<Range>,
    mut view: ResMut<camera::ViewState>,
    mut clock: ResMut<SpaceClock>,
    mut ships: Query<ShipControls>,
    all: Query<Entity, With<Rocket>>,
    boosters: Query<Entity, With<LandingGuidance>>,
    trip: Option<Res<TripBodies>>,
    crews: Query<(Entity, &CrewMission)>,
    planets: Option<Res<rocket_range::mars_trip::TripPlanets>>,
    mut webb_plan: Local<Option<rocket_range::webb::WebbLaunch>>,
) {
    // Webb's launch on its day (planned once: the hour whose way out keeps its orbit
    // smallest, and the climb's target).
    if range.pick == WEBB_PICK
        && webb_plan.is_none()
        && let Some(p) = planets.as_deref()
    {
        *webb_plan = rocket_range::webb::webb_launch(p);
    }
    // The Atlas flies MSL's day: its launch and the azimuth to Mars.
    let msl = planets
        .as_deref()
        .and_then(rocket_range::mars_trip::msl_launch);
    let Some(ship) = range.ship else {
        return;
    };
    // B: the view goes to the booster coming home, and back to the ship.
    if keys.just_pressed(KeyCode::B) {
        range.watch = match range.watch {
            Some(_) => None,
            None => boosters.iter().next(),
        };
    }
    if range.watch.is_some_and(|w| !all.contains(w)) {
        range.watch = None;
    }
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
            && range.pick == ATLAS_PICK
            && let Some((launch, _)) = msl
        {
            // Curiosity's launch, 26 November 2011 at 15:02 UTC.
            clock.seconds = launch - 60.0;
        } else if window && range.pick == JUNO_PICK {
            // Juno's launch, 5 August 2011 at 16:25 UTC.
            clock.seconds = rocket_range::juno::launch_t() - 60.0;
        } else if window && range.pick == SLS_PICK {
            // Artemis I's day, 16 November 2022 (the engine's Moon flies it at 15:58 UTC).
            clock.seconds = rocket_range::artemis::launch_t() - 60.0;
        } else if window && range.pick == WEBB_PICK {
            // Webb's day, 25 December 2021 (its launch was 12:20 UTC; the plan's hour here).
            clock.seconds = webb_plan
                .as_ref()
                .map_or(rocket_range::webb::launch_t(), |l| l.launch)
                - 60.0;
        } else if window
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
        for (e, _) in &crews {
            commands.entity(e).despawn();
        }
        clock.warp = 1.0;
        // The focus (the new rocket) is set down where it stands.
        let stand = range.stand_m();
        commands.queue(move |world: &mut World| {
            engine_space::travel_home(world, stand);
        });
        range.watch = None;
        let ship = spawn_ship(&mut commands, &range);
        if range.pick == ATLAS_PICK {
            commands.queue(move |world: &mut World| {
                if let Some(mut r) = world.get_mut::<Rocket>(ship) {
                    rocket_range::mars_trip::ready_launcher(&mut r);
                }
            });
        }
        range.ship = Some(ship);
        return;
    }
    let Ok((mut rocket, mut c, guided, to_moon, to_mars, to_jupiter, to_l2)) = ships.get_mut(ship)
    else {
        return;
    };
    if to_moon
        || to_mars
        || to_jupiter
        || to_l2
        || crews
            .iter()
            .any(|(_, m)| m.ship == ship || m.station == ship)
    {
        // The trip flies itself; R takes the rocket back to the pad.
        return;
    }
    if keys.just_pressed(KeyCode::K) && range.crew() && rocket.clamped {
        start_crew_flight(&mut commands, ship);
        return;
    }
    if keys.just_pressed(KeyCode::L) {
        if rocket.clamped {
            commands.entity(ship).insert((
                AscentGuidance::circular(range.target_m, range.azimuth_deg),
                MoonAfterOrbit::default(),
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
        if range.pick == ATLAS_PICK && rocket.clamped {
            // To Mars: the parking orbit's plane laid through the way out on MSL's day,
            // then the trip from orbit.
            let azimuth = msl.map_or(range.azimuth_deg, |(_, az)| az);
            commands.entity(ship).insert((
                rocket_range::mars_trip::atlas_ascent(azimuth),
                rocket_range::mars_trip::MarsAfterOrbit {
                    launch_t: clock.seconds,
                },
            ));
        } else if range.pick == JUNO_PICK && rocket.clamped {
            // To Jupiter: the parking orbit laid through the way out on Juno's day.
            let azimuth = planets
                .as_deref()
                .and_then(rocket_range::juno::juno_launch)
                .map_or(range.azimuth_deg, |(_, az, _)| az);
            commands.entity(ship).insert((
                rocket_range::juno::juno_ascent(azimuth),
                rocket_range::juno::JunoAfterOrbit {
                    launch_t: clock.seconds,
                },
            ));
        } else if range.pick == SLS_PICK && rocket.clamped {
            // Artemis I: the climb, then the trip to the distant retrograde orbit and home.
            commands
                .entity(ship)
                .insert((range.guidance(), MoonAfterOrbit { artemis: true }));
        } else if range.pick == WEBB_PICK && rocket.clamped {
            // To L2: the climb straight onto the way out, then the trip.
            let (apo, az) = webb_plan.as_ref().map_or(
                (
                    rocket_range::webb::DEFAULT_APOAPSIS_M,
                    rocket_range::webb::AZIMUTH_DEG,
                ),
                |l| (l.apoapsis_m, l.azimuth_deg),
            );
            commands.entity(ship).insert((
                rocket_range::webb::webb_ascent(apo, az),
                rocket_range::webb::WebbAfterOrbit {
                    launch_t: clock.seconds,
                },
            ));
        } else if range.pick == STARSHIP_PICK && rocket.clamped {
            // Flight 5: the booster home to the tower's arms, the ship to the sea.
            commands.entity(ship).insert((
                range.guidance(),
                rocket_range::starship::StarshipFlight::default(),
            ));
        } else {
            commands.entity(ship).insert(range.guidance());
        }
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

/// Puts the orbital station in orbit for a launch now and sends the crew ship on the pad up to
/// it (see `rocket_range::rendezvous`).
pub fn start_crew_flight(commands: &mut Commands, ship: Entity) {
    commands
        .entity(ship)
        .insert(rocket_range::rendezvous::crew_ascent());
    commands.queue(move |world: &mut World| {
        let craft = engine_vehicles::craft::presets::orbital_station();
        let design = engine_vehicles::craft::compile::rocket_design(
            &craft,
            &engine_vehicles::craft::resolve(&craft),
        );
        let Some(space) = world.get_resource::<engine_space::SpaceState>().cloned() else {
            return;
        };
        let gravity = world.resource::<engine::world::Gravity>().clone();
        let mu = space.body("Earth").map_or(3.986_004_418e14, |b| b.mu);
        let lead = rocket_range::rendezvous::station_lead_deg(mu);
        let Some((tf, vel, hold, port)) =
            rocket_range::rendezvous::station_pose(&space, &gravity, &design, DVec3::ZERO, lead)
        else {
            engine::core::log::warn!("crew flight: the station has no free port");
            return;
        };
        let station = {
            let mut commands = world.commands();
            let station = engine_vehicles::craft::compile::spawn(&mut commands, &craft, tf);
            commands.entity(station).insert((vel, hold));
            station
        };
        world.flush();
        rocket_range::rendezvous::put_on_conic(world, station);
        world.spawn(CrewMission::new(ship, station, port));
    });
}

/// Once the crew ship has docked it is part of the station: the view follows the station.
fn follow_crew(
    mut range: ResMut<Range>,
    crews: Query<&CrewMission>,
    rockets: Query<(), With<Rocket>>,
) {
    let Some(ship) = range.ship else {
        return;
    };
    if rockets.contains(ship) {
        return;
    }
    if let Some(m) = crews
        .iter()
        .find(|m| m.ship == ship && m.phase == CrewPhase::Docked)
    {
        range.ship = Some(m.station);
        range.watch = None;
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

/// The service tower beside the other rockets on the pad.
#[derive(Component)]
struct ServiceTower;

/// The launch mount and the catch tower stand on the pad while Starship is the rocket picked,
/// and are taken away for any other (they would stand in its way).
fn starship_site(
    mut commands: Commands,
    range: Res<Range>,
    site: Query<Entity, With<rocket_range::starship::StarshipSite>>,
    mut service: Query<&mut Transform, With<ServiceTower>>,
    shuttles: Query<(), With<rocket_range::shuttle::ShuttleFlight>>,
    rockets: Query<&Rocket>,
) {
    let picked = range.pick == STARSHIP_PICK;
    // The other rockets' service tower steps aside (under the ground) for Starship's own, for
    // the Shuttle's (pad 39A's towers, `shuttle_mesh::pad_39a`) and for SLS's (mobile
    // launcher 1, `artemis_mesh::pad_39b`).
    let sls = rockets.iter().any(|r| r.design.name.starts_with("SLS"));
    let y = if picked || !shuttles.is_empty() || sls {
        -1_000.0
    } else {
        60.0
    };
    for mut tf in &mut service {
        if tf.translation.y != y {
            tf.translation.y = y;
        }
    }
    if picked && site.is_empty() {
        rocket_range::starship::spawn_tower(&mut commands);
        commands.queue(starship_mesh::spawn_tower_looks);
    } else if !picked {
        for e in &site {
            commands.entity(e).despawn();
        }
    }
}
