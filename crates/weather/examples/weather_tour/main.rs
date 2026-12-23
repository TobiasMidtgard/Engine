//! Renders the weather station through a day of changing weather and saves a screenshot of
//! each moment: `cargo run -p engine_weather --release --example weather_tour [out_dir] [only]`.
//! Runs headless (needs a GPU or lavapipe). `only` is a comma-separated list of shot names.
//! For tuning, `CLOUD_SCALE`, `CLOUD_EXT`, `CLOUD_DETAIL` and `CLOUD_SHAPE` override the
//! matching `CloudSettings` fields.
//!
//! The station stands in a procedural landscape (see `landscape.rs`): a terrain with a meadow,
//! wooded hills and a mountain range, procedural trees, rocks, grass and a farm track, all
//! with textures painted on the CPU at startup.

mod landscape;
mod noise;
mod rocks;
mod terrain;
mod texgen;
mod trees;

use engine_assets::{Assets, Handle};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_weather::{GroundEffectSettings, PrecipitationSettings, WeatherPlugin};
use serde_json::{Value, json};

struct Shot {
    name: &'static str,
    /// Calls made before the shot: (api, args).
    setup: Vec<(&'static str, Value)>,
    eye: DVec3,
    target: DVec3,
    /// Frames to run before capturing (exposure settles, rain falls).
    frames: u32,
    /// Turn from `eye` toward the moon (it ends up in the upper part of the picture).
    face_moon: bool,
}

fn shots() -> Vec<Shot> {
    let set = |preset: &str| ("weather.set", json!({"preset": preset, "transition_s": 0}));
    let hour = |h: f32| ("weather.time", json!({"hour": h, "moon_phase": 0.5}));
    let advance = |s: f32| ("weather.advance", json!({"seconds": s}));
    let dry = || ("weather.ground", json!({"dry": true}));
    let station = DVec3::new(0.0, 1.0, 0.0);
    vec![
        Shot {
            name: "01_clear_morning",
            setup: vec![dry(), set("clear"), hour(9.0), advance(60.0)],
            eye: DVec3::new(-14.0, 3.0, 16.0),
            target: station,
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "02_fair_weather_clouds",
            setup: vec![set("partly_cloudy"), hour(14.0), advance(60.0)],
            eye: DVec3::new(0.0, 2.0, 18.0),
            target: DVec3::new(0.0, 60.0, -120.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "03_storm_rolling_in",
            setup: vec![
                set("partly_cloudy"),
                hour(15.0),
                advance(30.0),
                (
                    "weather.set",
                    json!({"preset": "storm", "transition_s": 900, "wind_from_deg": 250}),
                ),
                // The face of the front's wall of towers is 3 km off (it passes at 573 s).
                advance(500.0),
            ],
            eye: DVec3::new(12.0, 2.5, -10.0),
            // Upwind: the wind comes from the west-southwest (+X, a little -Z).
            target: DVec3::new(200.0, 60.0, -70.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "04_downpour",
            setup: vec![set("storm"), hour(15.5), advance(900.0)],
            eye: DVec3::new(-6.0, 1.6, 9.0),
            target: DVec3::new(2.0, 0.5, -2.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "05_puddles_after_the_rain",
            setup: vec![
                set("partly_cloudy"),
                hour(16.5),
                advance(120.0),
                ("weather.ground", json!({"wetness": 1.0, "puddle_m": 0.012})),
            ],
            eye: DVec3::new(5.5, 0.6, 5.0),
            target: DVec3::new(-3.0, 1.2, -3.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "06_night_rain_under_lamps",
            setup: vec![set("rain"), hour(22.5), advance(900.0)],
            eye: DVec3::new(-9.0, 1.7, 9.0),
            target: DVec3::new(-3.0, 1.5, 0.0),
            frames: 12,
            face_moon: false,
        },
        Shot {
            name: "07_lightning",
            setup: vec![
                set("storm"),
                hour(23.0),
                advance(300.0),
                ("weather.lightning", json!({"at": [60, 0, -160]})),
            ],
            eye: DVec3::new(0.0, 2.0, 14.0),
            target: DVec3::new(40.0, 60.0, -160.0),
            frames: 3,
            face_moon: false,
        },
        Shot {
            name: "08_foggy_morning",
            setup: vec![
                dry(),
                ("weather.ground", json!({"wetness": 0.3})),
                set("fog"),
                hour(7.0),
                advance(600.0),
            ],
            eye: DVec3::new(-14.0, 2.0, 14.0),
            target: station,
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "09_sunset",
            setup: vec![dry(), set("partly_cloudy"), hour(17.6), advance(120.0)],
            eye: DVec3::new(-10.5, 1.8, 1.6),
            target: DVec3::new(60.0, 10.0, 0.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "10_above_the_clouds",
            setup: vec![set("partly_cloudy"), hour(10.0), advance(60.0)],
            eye: DVec3::new(0.0, 4200.0, 0.0),
            target: DVec3::new(0.0, 2600.0, -6000.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "11_snow",
            setup: vec![dry(), set("snow"), hour(12.5), advance(4.0 * 3600.0)],
            eye: DVec3::new(-12.0, 2.5, 13.0),
            target: station,
            frames: 12,
            face_moon: false,
        },
        Shot {
            name: "12_clear_night_moon_and_stars",
            setup: vec![
                dry(),
                set("clear"),
                ("weather.time", json!({"hour": 19.5, "moon_phase": 0.4})),
                advance(60.0),
            ],
            eye: DVec3::new(2.0, 1.7, 14.0),
            target: DVec3::ZERO,
            frames: 12,
            face_moon: true,
        },
        Shot {
            name: "13_rainbow_in_the_showers",
            setup: vec![dry(), set("showers"), hour(17.0), advance(600.0)],
            // The camera turns to face away from the sun once the weather is right (see
            // `wait_for_rainbow`).
            eye: DVec3::new(6.0, 1.7, 8.0),
            target: DVec3::new(-100.0, 14.0, 10.0),
            frames: 10,
            face_moon: false,
        },
        // Close-ups of the station's props.
        Shot {
            name: "station_shelter",
            setup: vec![dry(), set("partly_cloudy"), hour(15.0), advance(60.0)],
            eye: DVec3::new(0.2, 1.6, 1.9),
            target: DVec3::new(-3.6, 1.2, -3.2),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "station_wind_mast",
            setup: vec![
                dry(),
                (
                    "weather.set",
                    json!({"preset": "partly_cloudy", "transition_s": 0, "wind_from_deg": 300}),
                ),
                hour(11.0),
                advance(60.0),
            ],
            eye: DVec3::new(3.2, 1.7, -0.6),
            target: DVec3::new(8.6, 3.4, -6.4),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "station_thermometer",
            setup: vec![dry(), set("clear"), hour(13.0), advance(60.0)],
            eye: DVec3::new(1.9, 2.0, -3.0),
            target: DVec3::new(2.9, 2.0, -5.75),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "station_enclosure",
            setup: vec![dry(), set("partly_cloudy"), hour(10.0), advance(60.0)],
            eye: DVec3::new(-6.6, 1.8, 2.0),
            target: DVec3::new(-10.4, 0.9, 5.4),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "station_wet_asphalt",
            setup: vec![
                set("overcast"),
                hour(13.0),
                advance(120.0),
                ("weather.ground", json!({"wetness": 1.0, "puddle_m": 0.006})),
            ],
            eye: DVec3::new(0.6, 1.3, 2.4),
            target: DVec3::new(-2.0, 0.0, -1.6),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "station_dusk_lamps",
            setup: vec![
                set("overcast"),
                hour(19.6),
                advance(120.0),
                ("weather.ground", json!({"wetness": 1.0, "puddle_m": 0.01})),
            ],
            eye: DVec3::new(6.2, 1.6, 4.4),
            target: DVec3::new(-3.0, 1.4, -3.0),
            frames: 12,
            face_moon: false,
        },
        // Out of the rain under the bus shelter, looking out at the soaked yard: the ground
        // under the roof is dry while everything in view past it is wet.
        Shot {
            name: "station_under_the_shelter",
            setup: vec![dry(), set("rain"), hour(14.0), advance(900.0)],
            eye: DVec3::new(-3.0, 1.5, -3.7),
            target: DVec3::new(1.5, 0.4, 3.5),
            frames: 12,
            face_moon: false,
        },
        // Fair-weather cumulus seen from a balloon with the sun behind it: their shadows
        // dapple the land below. The camera turns once cumulus drift over the valley in front
        // (see `wait_for_cloud_shadows`).
        Shot {
            name: "14_cloud_shadows_on_the_valley",
            setup: vec![dry(), set("partly_cloudy"), hour(11.0), advance(900.0)],
            eye: DVec3::new(0.0, 250.0, 0.0),
            target: DVec3::new(0.0, 0.0, -1500.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "15_flying_over_fair_weather_clouds",
            setup: vec![set("partly_cloudy"), hour(10.0), advance(60.0)],
            eye: DVec3::new(0.0, 4200.0, 0.0),
            target: DVec3::new(0.0, 2600.0, -6000.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "16_moonlit_clouds",
            setup: vec![
                dry(),
                set("partly_cloudy"),
                ("weather.time", json!({"hour": 22.0, "moon_phase": 0.5})),
                advance(60.0),
            ],
            eye: DVec3::new(2.0, 1.7, 14.0),
            target: DVec3::ZERO,
            frames: 10,
            face_moon: true,
        },
        // In the cloud layer among the heaps, then flying through it at airliner speed (the
        // camera moves every frame: the temporal march must keep up).
        Shot {
            name: "17_among_the_heaps",
            setup: vec![set("partly_cloudy"), hour(11.0), advance(60.0)],
            eye: DVec3::new(0.0, 2000.0, 0.0),
            target: DVec3::new(0.0, 1900.0, -3000.0),
            frames: 10,
            face_moon: false,
        },
        // Climbing out: the same heaps from 8, 16 and 25 km up.
        Shot {
            name: "19_climb_8km",
            setup: vec![set("partly_cloudy"), hour(11.0), advance(60.0)],
            eye: DVec3::new(0.0, 8000.0, 6000.0),
            target: DVec3::new(0.0, 2000.0, 0.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "20_climb_16km",
            setup: vec![],
            eye: DVec3::new(0.0, 16_000.0, 12_000.0),
            target: DVec3::new(0.0, 2000.0, 0.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "21_climb_25km",
            setup: vec![],
            eye: DVec3::new(0.0, 25_000.0, 18_000.0),
            target: DVec3::new(0.0, 2000.0, 0.0),
            frames: 10,
            face_moon: false,
        },
        Shot {
            name: "18_flying_through_clouds",
            setup: vec![set("partly_cloudy"), hour(11.0), advance(60.0)],
            eye: DVec3::new(0.0, 2000.0, 400.0),
            target: DVec3::new(0.0, 1900.0, -2600.0),
            frames: 24,
            face_moon: false,
        },
        // Facing the afternoon sun between heaps: the disc and its glare (playtest 3 item 36).
        Shot {
            name: "23_toward_the_sun",
            setup: vec![set("partly_cloudy"), hour(16.5), advance(60.0)],
            eye: DVec3::new(0.0, 4.0, 0.0),
            target: DVec3::new(0.0, 4.0, -100.0),
            frames: 16,
            face_moon: false,
        },
        // After the rain, an hour before sunset: the ground is soaked and steaming, the sky is
        // breaking, and the sun's shafts stand in the damp air between the heaps.
        Shot {
            name: "24_shafts_toward_the_sun_after_rain",
            setup: vec![
                set("partly_cloudy"),
                hour(17.0),
                advance(900.0),
                ("weather.ground", json!({"wetness": 1.0, "puddle_m": 0.006})),
                advance(1200.0),
            ],
            eye: DVec3::new(0.0, 6.0, 0.0),
            target: DVec3::new(0.0, 6.0, -100.0),
            frames: 16,
            face_moon: false,
        },
        // The same air from a hill, the sun just out of the frame: the shafts slant over the
        // valley and the shadowed air between them is grey.
        Shot {
            name: "25_shafts_beside_the_sun_over_the_valley",
            setup: vec![
                set("partly_cloudy"),
                hour(17.0),
                advance(900.0),
                ("weather.ground", json!({"wetness": 1.0, "puddle_m": 0.006})),
                advance(1200.0),
            ],
            eye: DVec3::new(0.0, 160.0, 0.0),
            target: DVec3::new(-1200.0, 40.0, -4000.0),
            frames: 16,
            face_moon: false,
        },
        // A still, damp dawn in a small valley north of the station: mist has pooled in the
        // dips of the meadow overnight and the first sun lights it (heights over the ground).
        Shot {
            name: "26_mist_in_the_hollows_at_dawn",
            setup: vec![
                set("clear"),
                hour(6.2),
                ("weather.tune", json!({"humidity": 0.9})),
                advance(60.0),
                ("weather.mist", json!({})),
            ],
            eye: DVec3::new(0.0, 12.0, -700.0),
            target: DVec3::new(-95.0, 2.0, -900.0),
            frames: 24,
            face_moon: false,
        },
        // Dusk on the hill by the station, a storm on its way: a flash inside the front's wall
        // of towers 12 km off lights it from within (heights over the ground; the flash is
        // struck three frames before the picture, `TOUR_LATE='weather.get {}'` leaves it out).
        Shot {
            name: "27_far_storm_cell_lit_from_within",
            setup: vec![
                set("partly_cloudy"),
                hour(15.0),
                advance(30.0),
                (
                    "weather.set",
                    json!({"preset": "storm", "transition_s": 900, "wind_from_deg": 250}),
                ),
                // The face of the wall is 10 km off (it passes at 573 s).
                advance(330.0),
                ("weather.time", json!({"hour": 18.6, "moon_phase": 0.5})),
            ],
            eye: DVec3::new(12.0, 120.0, -10.0),
            target: DVec3::new(10_400.0, 4600.0, -6000.0),
            // Long enough for the afternoon's bounce light to leave the meadow: the clock
            // jumps to dusk, and for some 60 frames the trees glowed green in a dark land.
            frames: 100,
            face_moon: false,
        },
        // A storm front by morning light, from the hill by the station (heights over the
        // ground): the wall of towers 8 km off with the sun on its face, the sky cleared
        // before it, the shelf cloud under it and the rain behind, dark to the ground.
        // `SQUALL_LINE=0`: the storm as an even deck, as before the squall line.
        Shot {
            name: "28_storm_front_by_morning_light",
            setup: vec![
                set("partly_cloudy"),
                hour(9.0),
                advance(60.0),
                (
                    "weather.set",
                    json!({"preset": "storm", "transition_s": 1800, "wind_from_deg": 250}),
                ),
                advance(750.0),
            ],
            eye: DVec3::new(12.0, 120.0, -10.0),
            target: DVec3::new(10_400.0, 1500.0, -6000.0),
            frames: 100,
            face_moon: false,
        },
        // The same front 200 s on: its shelf cloud 4 km off, a roll across the whole sky.
        Shot {
            name: "29_storm_front_shelf_cloud",
            setup: vec![
                set("partly_cloudy"),
                hour(9.0),
                advance(60.0),
                (
                    "weather.set",
                    json!({"preset": "storm", "transition_s": 1800, "wind_from_deg": 250}),
                ),
                advance(950.0),
            ],
            eye: DVec3::new(12.0, 120.0, -10.0),
            target: DVec3::new(10_400.0, 1500.0, -6000.0),
            frames: 100,
            face_moon: false,
        },
        // Hanging still inside a heap near its edge, looking out: the eddies inside the
        // cloud and its frayed edge, without the motion blur of the flight.
        Shot {
            name: "22_inside_a_heap",
            setup: vec![set("partly_cloudy"), hour(11.0), advance(60.0)],
            eye: DVec3::new(0.0, 2000.0, 400.0),
            target: DVec3::new(0.0, 1900.0, -2600.0),
            frames: 24,
            face_moon: false,
        },
        // Sunrise after a still, damp night, from 200 m over the plain west of the station
        // toward the sun: the low country lies under a sea of fog, the hills stand out of it
        // as islands and the trees on their slopes wade in it (heights over the ground; the
        // game says how high its valley fills).
        Shot {
            name: "30_sea_of_fog_at_sunrise",
            setup: vec![
                set("clear"),
                hour(6.9),
                ("weather.tune", json!({"humidity": 0.97})),
                advance(60.0),
                (
                    "weather.sea",
                    json!({"fill": 1.0, "level_m": 75.0, "depth_m": 75.0}),
                ),
            ],
            eye: DVec3::new(0.0, 200.0, 0.0),
            target: DVec3::new(-4000.0, 40.0, 1500.0),
            frames: 40,
            face_moon: false,
        },
        // A town's lamps a kilometer and a half off under a low overcast, on a moonless
        // night: the cloud over the town glows the color of its lamps (the town is lights
        // alone, `spawn_town`; it stands for one eight times as wide).
        Shot {
            name: "31_a_lit_town_under_low_cloud",
            setup: vec![
                set("overcast"),
                hour(23.5),
                advance(600.0),
                ("weather.glow", json!({"town_scale": 8.0})),
            ],
            eye: DVec3::new(0.0, 30.0, 0.0),
            target: DVec3::new(TOWN_AT.x, 260.0, TOWN_AT.z),
            frames: 16,
            face_moon: false,
        },
        // One thunderstorm 26 km off to the north-east in the last hour of sun: the tower's
        // sunlit flank, the anvil drawn out to the south by the wind aloft with mammatus
        // under it, over fair-weather heaps.
        Shot {
            name: "32_a_thunderhead_in_the_evening_sun",
            setup: vec![
                dry(),
                (
                    "weather.set",
                    json!({"preset": "thunderheads", "transition_s": 0, "wind_from_deg": 0}),
                ),
                hour(17.5),
                advance(60.0),
                (
                    "weather.cells",
                    json!({"clear": true, "raise": {
                        "bearing_deg": 60, "distance_km": 26, "age_min": 40, "life_min": 70
                    }}),
                ),
            ],
            eye: DVec3::new(0.0, 30.0, 0.0),
            target: DVec3::new(-20000.0, 6200.0, 6500.0),
            frames: 16,
            face_moon: false,
        },
        // Rain on a quarry face at dusk: the water comes down the rock in bands under the
        // ledge lips, falls from the lips, and the lanterns glint in it.
        Shot {
            name: "33_rain_on_a_quarry_face",
            setup: vec![
                ("tour.quarry", json!({})),
                set("rain"),
                hour(17.9),
                advance(600.0),
                ("weather.ground", json!({"wetness": 1.0, "puddle_m": 0.012})),
            ],
            eye: QUARRY_AT + DVec3::new(-14.0, 7.0, -30.0),
            target: QUARRY_AT + DVec3::new(6.0, 9.0, 8.0),
            frames: 24,
            face_moon: false,
        },
    ]
}

/// Where the lit town of stop 31 stands.
const TOWN_AT: DVec3 = DVec3::new(-1300.0, 0.0, 700.0);

/// The lamps of a town, as lights alone: twelve streets of gas lamps, 600 m by 330 m.
fn spawn_town(app: &mut App) {
    let mut lamps = Vec::new();
    for street in 0..12 {
        for k in 0..30 {
            let x = TOWN_AT.x + (k as f64 - 14.5) * 20.0;
            let z = TOWN_AT.z + (street as f64 - 5.5) * 30.0;
            let y = app
                .world
                .get_resource::<engine_world::Ground>()
                .and_then(|g| g.height(DVec3::new(x, 0.0, z)))
                .unwrap_or(0.0);
            lamps.push(DVec3::new(x, y + 5.0, z));
        }
    }
    for at in lamps {
        app.world.spawn((
            Transform::from_translation(at),
            PointLight {
                color: [1.0, 0.72, 0.42],
                intensity_lm: 7000.0,
                range: 40.0,
                radius: 0.15,
            },
        ));
    }
}

/// Where the quarry face of stop 33 stands (its foot, the middle of the face).
const QUARRY_AT: DVec3 = DVec3::new(640.0, 0.0, -420.0);

/// The quarry's floor: a few meters over the ground there, which is not level.
fn quarry_foot() -> DVec3 {
    landscape::ground(QUARRY_AT.x, QUARRY_AT.z) + DVec3::Y * 3.0
}

/// A stepped rock face for the rain to run down: three benches of 8 m with ledges 10 m deep,
/// 70 m long, a paved floor at its foot and lanterns on the ledges. Built only when a stop
/// asks for it (`tour.quarry`), so the stops before it keep their pictures.
fn spawn_quarry(app: &mut App) {
    let foot = quarry_foot();
    let rock = app
        .world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: [0.085, 0.105, 0.15, 1.0],
            perceptual_roughness: 0.9,
            ..Default::default()
        });
    let paving = app
        .world
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: [0.06, 0.07, 0.09, 1.0],
            perceptual_roughness: 0.55,
            ..Default::default()
        });
    let mut block = |size: Vec3, at: DVec3, yaw: f32, material: &Handle<StandardMaterial>| {
        let mesh = app
            .world
            .resource_mut::<Assets<Mesh>>()
            .add(engine_render::mesh::cuboid(size));
        app.world.spawn((
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
            MeshRenderer::new(MeshRef::Handle(mesh), MaterialRef::Handle(*material)),
        ));
    };
    // The floor, and the benches behind it (the face looks toward -z), each in slabs turned
    // a little so the face is not one plane.
    block(
        Vec3::new(90.0, 12.0, 60.0),
        foot + DVec3::new(0.0, -6.0, -22.0),
        0.0,
        &paving,
    );
    for tier in 0..3 {
        let front = tier as f64 * 10.0;
        for slab in 0..7 {
            let x = (slab as f64 - 3.0) * 10.0;
            let turn = ((slab * 7 + tier * 3) % 5) as f32 * 0.02 - 0.04;
            let jut = ((slab * 5 + tier * 11) % 4) as f64 * 0.25;
            block(
                Vec3::new(10.4, 20.0, 34.0 - front as f32),
                foot + DVec3::new(
                    x,
                    (tier + 1) as f64 * 8.0 - 10.0,
                    front - jut + (34.0 - front) / 2.0,
                ),
                turn,
                &rock,
            );
        }
    }
    // Lanterns on the floor and along the ledges.
    for tier in 0..3 {
        for k in 0..4 {
            let x = (k as f64 - 1.5) * 16.0 + tier as f64 * 5.0;
            let at = foot + DVec3::new(x, tier as f64 * 8.0 + 1.6, tier as f64 * 10.0 - 2.2);
            app.world.spawn((
                Transform::from_translation(at),
                PointLight {
                    color: [1.0, 0.66, 0.32],
                    intensity_lm: 2600.0,
                    range: 26.0,
                    radius: 0.12,
                },
            ));
        }
    }
    app.world.flush();
}

fn scene(app: &mut App) {
    landscape::build(&mut app.world);
    let mut commands = app.world.commands();
    engine_weather::demo::spawn_demo(&mut commands, DVec3::ZERO);
    app.world.flush();
}

/// Let the showers drift until the sun shines on the station while a shower falls a few
/// kilometers away on the opposite side, then face the shower (where the rainbow stands).
fn wait_for_rainbow(app: &mut App, camera: Entity, eye: DVec3) {
    for _ in 0..900 {
        let lights = engine_weather::sky::compute_lights(
            app.world.resource::<engine_weather::Sky>(),
            app.world.resource::<engine_weather::Climate>(),
            app.world.resource::<engine_weather::WeatherSim>(),
        );
        let sim = app.world.resource::<engine_weather::WeatherSim>();
        let sun = lights.sun_dir.as_dvec3();
        let sun_flat = DVec2::new(sun.x, sun.z).normalize_or(DVec2::X);
        let sunny = (0..5).all(|k| {
            let d = k as f64 * 2000.0;
            sim.cell_at(sun_flat * d).coverage < 0.45
        });
        // Rain close enough that the bow stands tall below the cloud base.
        let shower = (4..11)
            .map(|k| {
                sim.cell_at(-sun_flat * (k as f64 * 500.0))
                    .precipitation_mm_h
            })
            .fold(0.0f32, f32::max);
        if sunny && shower > 2.5 {
            let away = DVec3::new(-sun_flat.x, 0.0, -sun_flat.y);
            *app.world.get_mut::<Transform>(camera).unwrap() = Transform::from_translation(eye)
                .looking_at(eye + away * 100.0 + DVec3::Y * 18.0, Vec3::Y);
            return;
        }
        call_api(&mut app.world, "weather.advance", json!({"seconds": 60})).unwrap();
    }
    eprintln!("no rainbow weather found; shooting anyway");
}

/// Let the cumulus drift until the land in front of a camera with its back to the sun lies
/// under the field (not in one of its clear gaps), then face that way.
fn wait_for_cloud_shadows(app: &mut App, camera: Entity, eye: DVec3) {
    for _ in 0..120 {
        let lights = engine_weather::sky::compute_lights(
            app.world.resource::<engine_weather::Sky>(),
            app.world.resource::<engine_weather::Climate>(),
            app.world.resource::<engine_weather::WeatherSim>(),
        );
        let sim = app.world.resource::<engine_weather::WeatherSim>();
        let sun = lights.sun_dir.as_dvec3();
        let away = -DVec2::new(sun.x, sun.z).normalize_or(DVec2::X);
        let cover = (1..6)
            .map(|k| sim.cell_at(away * (k as f64 * 1500.0)).coverage)
            .sum::<f32>()
            / 5.0;
        if cover > 0.45 {
            let ahead = DVec3::new(away.x, 0.0, away.y) * eye.y * 6.0;
            *app.world.get_mut::<Transform>(camera).unwrap() = Transform::from_translation(eye)
                .looking_at(DVec3::new(eye.x, 0.0, eye.z) + ahead, Vec3::Y);
            return;
        }
        call_api(&mut app.world, "weather.advance", json!({"seconds": 60})).unwrap();
    }
    eprintln!("no cumulus over the valley found; shooting anyway");
}

/// Put the camera in the thick of a heap a few hundred meters from its edge, facing out.
fn place_inside_a_heap(app: &mut App, camera: Entity, height: f64) {
    let sim = app.world.resource::<engine_weather::WeatherSim>();
    let mut best: Option<(f32, DVec3, DVec3)> = None;
    for i in -20..=20 {
        for j in -20..=20 {
            let at = DVec2::new(i as f64 * 250.0, j as f64 * 250.0);
            let here = sim.cell_at(at).coverage;
            if here < 0.5 {
                continue;
            }
            for k in 0..8 {
                let a = k as f64 * std::f64::consts::FRAC_PI_4;
                let d = DVec2::new(a.cos(), a.sin());
                let out = sim.cell_at(at + d * 600.0).coverage;
                let drop = here - out;
                if best.is_none_or(|b| drop > b.0) {
                    // Back from the edge into the cloud.
                    let eye = DVec3::new(at.x - d.x * 250.0, height, at.y - d.y * 250.0);
                    best = Some((drop, eye, eye + DVec3::new(d.x, 0.05, d.y) * 100.0));
                }
            }
        }
    }
    match best {
        Some((_, eye, target)) => {
            *app.world.get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(eye).looking_at(target, Vec3::Y)
        }
        None => eprintln!("no heap found; shooting anyway"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_dir = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "target/weather_tour".into());
    let only: Option<Vec<String>> = args
        .get(2)
        .map(|s| s.split(',').map(str::to_string).collect());
    std::fs::create_dir_all(&out_dir).expect("output directory");

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        // `TOUR_SIZE=2560x1440` for pictures at a monitor's size (slow without a GPU).
        let size = std::env::var("TOUR_SIZE").ok().and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        });
        let (width, height) = size.unwrap_or((960, 540));
        let mut win = app.world.resource_mut::<Window>();
        win.width = width;
        win.height = height;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.05 });
    app.add_plugins((engine_world::WorldPlugin, RenderPlugin, WeatherPlugin));
    scene(&mut app);
    // `TOUR_FOV=30`: a longer lens (a 1440p picture's pixels at 720p's cost: noise that shows
    // only at a monitor's size shows here).
    let fov = std::env::var("TOUR_FOV")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(60.0);
    let camera = app
        .world
        .spawn((
            Camera::perspective(fov),
            Transform::from_xyz(0.0, 2.0, 10.0),
        ))
        .id();
    {
        let mut settings = app.world.resource_mut::<RenderSettings>();
        settings.environment_interval = 1;
    }
    {
        let mut c = app.world.resource_mut::<engine_weather::CloudSettings>();
        let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok());
        if let Some(v) = env("CLOUD_SCALE") {
            c.resolution_scale = v;
        }
        if let Some(v) = env("CLOUD_EXT") {
            c.extinction = v;
        }
        if let Some(v) = env("CLOUD_DETAIL") {
            c.detail_scale_m = v;
        }
        if let Some(v) = env("CLOUD_SHAPE") {
            c.shape_scale_m = v;
        }
        if let Some(v) = env("CLOUD_STEPS") {
            c.steps = v as u32;
        }
        if let Some(v) = env("CLOUD_SHADOWS") {
            c.cloud_shadows = v > 0.5;
        }
        if let Some(v) = env("CLOUD_TEMPORAL") {
            c.temporal = v > 0.5;
        }
        // `SQUALL_LINE=0`: storms arrive as an even deck, as before that round (for pairs).
        if let Some(v) = env("SQUALL_LINE") {
            c.shelf_cloud = v > 0.5;
        }
        // `SUN_SHAFTS=0`: no damp air under the clouds, as before that pass (for pairs).
        if let Some(v) = env("SUN_SHAFTS") {
            c.sun_shafts = v > 0.5;
        }
        if let Some(v) = env("HAZE_DAMP") {
            c.haze_damp = v;
        }
        if let Some(v) = env("HAZE_HEIGHT") {
            c.haze_height_m = v;
        }
        if let Some(v) = env("SHAFT_STEPS") {
            c.shaft_steps = v as u32;
        }
    }
    // `ROCK_WATER=0`: no water on rock faces and no streams off ledges (for pairs and costs).
    if std::env::var("ROCK_WATER").as_deref() == Ok("0") {
        app.world.resource_mut::<GroundEffectSettings>().faces = false;
        app.world.resource_mut::<PrecipitationSettings>().falls = false;
    }
    if std::env::var("SQUALL_LINE").is_ok_and(|v| v.trim() == "0") {
        app.world
            .resource_mut::<engine_weather::Weather>()
            .squall_lines = false;
    }
    // The weather clock spawns its sun and moon on the second frame.
    app.update_n(3);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("no GPU: {}", d.0);
        return;
    }
    // `TOUR_HOLLOWS=1`: where the land would hold mist (for finding a view of it).
    if std::env::var_os("TOUR_HOLLOWS").is_some() {
        let ground = app.world.resource::<engine_world::Ground>().clone();
        let mut found = Vec::new();
        for z in -60..=60 {
            for x in -60..=60 {
                let cell = IVec2::new(x, z);
                if let Some(site) = engine_weather::mist::hollow_in_cell(&ground, cell, 26.0) {
                    found.push((site.share, site.at));
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (share, at) in found.iter().take(60) {
            eprintln!("hollow {share:.2} at {:.0} {:.0} {:.0}", at.x, at.y, at.z);
        }
        eprintln!("{} cells of 14641 hold mist", found.len());
    }
    let mut quarry_built = false;
    for shot in shots() {
        if let Some(only) = &only
            && !only.iter().any(|o| shot.name.contains(o.as_str()))
        {
            continue;
        }
        let started = std::time::Instant::now();
        *app.world.get_mut::<Transform>(camera).unwrap() =
            Transform::from_translation(shot.eye).looking_at(shot.target, Vec3::Y);
        if let Some(mut cam) = app.world.get_mut::<Camera>(camera)
            && let Exposure::Auto {
                speed,
                compensation,
                ..
            } = &mut cam.exposure
        {
            *speed = 40.0;
            // Metering a frame filled with sunlit cloud tops or snow pulls it to mid grey, as
            // it does a camera; a photographer opens up 1½ stops for it, and so does the tour.
            let bright = ["above_the_clouds", "flying_over", "snow"];
            *compensation = if bright.iter().any(|b| shot.name.contains(b)) {
                1.5
            } else {
                0.0
            };
        }
        // `TOUR_EYE="x,y,z,tx,ty,tz"`: look from somewhere else (for finding a view); the
        // heights are over the ground there.
        let moved = std::env::var("TOUR_EYE").ok().and_then(|s| {
            let v: Vec<f64> = s.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            (v.len() == 6).then_some(v)
        });
        if let Some(v) = &moved {
            *app.world.get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(landscape::ground(v[0], v[2]) + DVec3::Y * v[1])
                    .looking_at(landscape::ground(v[3], v[5]) + DVec3::Y * v[4], Vec3::Y);
        }
        // Away from the station the world's focus goes along (the mist is laid round it); it
        // follows the camera a frame late.
        let quarry = shot.name.contains("quarry");
        let over_ground = quarry
            || shot.name.contains("hollows")
            || shot.name.contains("lit_from_within")
            || shot.name.contains("storm_front")
            || shot.name.contains("sea_of_fog");
        let away = moved.is_some() || over_ground;
        if over_ground && moved.is_none() {
            // (The quarry's stop counts its heights from the quarry's floor.)
            let on = |p: DVec3| {
                if quarry {
                    DVec3::new(p.x, quarry_foot().y + p.y, p.z)
                } else {
                    landscape::ground(p.x, p.z) + DVec3::Y * p.y
                }
            };
            *app.world.get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(on(shot.eye)).looking_at(on(shot.target), Vec3::Y);
        }
        if away {
            app.world
                .entity_mut(camera)
                .insert(engine_world::SimulationFocus::default());
            app.update_n(2);
        } else {
            app.world
                .entity_mut(camera)
                .remove::<engine_world::SimulationFocus>();
        }
        // `TOUR_CALLS='weather.mist {"on_land": false}; ...'`: more calls after each stop's own.
        // `TOUR_LATE` the same, made three frames before the picture (a lightning strike once
        // the exposure has settled).
        let calls = |var: &str| -> Vec<(String, Value)> {
            std::env::var(var)
                .unwrap_or_default()
                .split(';')
                .filter_map(|call| {
                    let (api, args) = call.trim().split_once(' ')?;
                    Some((api.to_string(), serde_json::from_str(args).ok()?))
                })
                .collect()
        };
        let more = calls("TOUR_CALLS");
        let mut late = calls("TOUR_LATE");
        if late.is_empty() && shot.name.contains("lit_from_within") {
            late.push((
                "weather.lightning".to_string(),
                json!({"at": [10_400, 0, -6000], "in_cloud": true, "now": true}),
            ));
        }
        // A stop that fills a sea of fog by hand leaves the next one the weather's own.
        let clear_sea = json!({"fill": null, "level_m": null, "depth_m": null});
        call_api(&mut app.world, "weather.sea", clear_sea).expect("weather.sea");
        let setup = shot.setup.iter().map(|(api, args)| (*api, args.clone()));
        let more = more.iter().map(|(api, args)| (api.as_str(), args.clone()));
        for (api, args) in setup.chain(more) {
            // The tour's own: build the quarry face the first time a stop asks for it.
            if api == "tour.quarry" {
                if !quarry_built {
                    spawn_quarry(&mut app);
                    quarry_built = true;
                }
                continue;
            }
            match call_api(&mut app.world, api, args) {
                // Where the mist lies, for aiming a camera at it.
                Ok(answer) if api == "weather.mist" || api == "weather.sea" => {
                    eprintln!("{}: {answer}", shot.name)
                }
                Ok(_) => {}
                Err(e) => panic!("{api}: {e}"),
            }
        }
        // Where a storm's squall line stands (for aiming at it and timing a stop).
        {
            let eye = app.world.get::<Transform>(camera).unwrap().translation;
            let sim = app.world.resource::<engine_weather::WeatherSim>();
            if let Some(l) = sim.squall_line(DVec2::new(eye.x, eye.z), 60_000.0) {
                eprintln!(
                    "squall line: face {:.0} m toward x{:+.2} z{:+.2}",
                    l.ahead_m, -l.toward.x, -l.toward.y
                );
            }
        }
        // `TOUR_CELLS=1`: the cloud and rain round the camera, a line per bearing (for
        // aiming at a storm cell): cover, type and mm/h every 3 km out to 30 km.
        if std::env::var_os("TOUR_CELLS").is_some() {
            let eye = app.world.get::<Transform>(camera).unwrap().translation;
            let sim = app.world.resource::<engine_weather::WeatherSim>();
            for k in 0..12 {
                let a = k as f64 * std::f64::consts::TAU / 12.0;
                let cells: Vec<String> = (1..=10)
                    .map(|i| {
                        let p = DVec2::new(eye.x, eye.z)
                            + DVec2::new(a.cos(), a.sin()) * (i as f64 * 3000.0);
                        let c = sim.cell_at(p);
                        format!(
                            "{:.0}/{:.0}/{:.0}",
                            c.coverage * 9.0,
                            c.cloud_type * 9.0,
                            c.precipitation_mm_h
                        )
                    })
                    .collect();
                eprintln!(
                    "cells x{:+.2} z{:+.2}: {}",
                    a.cos(),
                    a.sin(),
                    cells.join(" ")
                );
            }
        }
        if shot.name.contains("rainbow") {
            wait_for_rainbow(&mut app, camera, shot.eye);
        }
        if shot.name.contains("lit_town") {
            spawn_town(&mut app);
        }
        if shot.name.contains("cloud_shadows") {
            wait_for_cloud_shadows(&mut app, camera, shot.eye);
        }
        if shot.name.contains("toward_the_sun") {
            let lights = engine_weather::sky::compute_lights(
                app.world.resource::<engine_weather::Sky>(),
                app.world.resource::<engine_weather::Climate>(),
                app.world.resource::<engine_weather::WeatherSim>(),
            );
            // The sun a little above the middle of the frame, the horizon in view.
            let s = lights.sun_dir.as_dvec3();
            let flat = DVec3::new(s.x, 0.0, s.z).normalize_or(DVec3::Z);
            let elevation = (s.y.asin() - 0.12).max(0.02);
            let aim = flat * elevation.cos() + DVec3::Y * elevation.sin();
            *app.world.get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(shot.eye).looking_at(shot.eye + aim * 100.0, Vec3::Y);
        }
        if shot.name.contains("beside_the_sun") {
            let lights = engine_weather::sky::compute_lights(
                app.world.resource::<engine_weather::Sky>(),
                app.world.resource::<engine_weather::Climate>(),
                app.world.resource::<engine_weather::WeatherSim>(),
            );
            // The sun just out of the frame to the right, the view a little down on the land:
            // shafts cross the picture at a slant.
            let s = lights.sun_dir.as_dvec3();
            let turn = 0.85f64;
            let flat = DVec3::new(
                s.x * turn.cos() + s.z * turn.sin(),
                0.0,
                -s.x * turn.sin() + s.z * turn.cos(),
            )
            .normalize_or(DVec3::Z);
            let aim = flat * 0.998 - DVec3::Y * 0.06;
            *app.world.get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(shot.eye).looking_at(shot.eye + aim * 100.0, Vec3::Y);
        }
        if shot.name.contains("inside_a_heap") {
            place_inside_a_heap(&mut app, camera, shot.eye.y);
        }
        if shot.face_moon {
            // Where the moon is at the time the setup chose (the lights catch up next frame).
            let lights = engine_weather::sky::compute_lights(
                app.world.resource::<engine_weather::Sky>(),
                app.world.resource::<engine_weather::Climate>(),
                app.world.resource::<engine_weather::WeatherSim>(),
            );
            // Keep the horizon in view (aim at most 35° up), the moon above the middle.
            let m = lights.moon_dir.as_dvec3();
            let flat = DVec3::new(m.x, 0.0, m.z).normalize_or(DVec3::Z);
            let elevation = (m.y.asin() - 0.35).clamp(0.05, 0.6);
            let aim = flat * elevation.cos() + DVec3::Y * elevation.sin();
            *app.world.get_mut::<Transform>(camera).unwrap() =
                Transform::from_translation(shot.eye).looking_at(shot.eye + aim * 100.0, Vec3::Y);
        }
        if shot.name.contains("flying_through") {
            // 12 m a frame: 240 m/s at the tour's 20 frames a second.
            let step = (shot.target - shot.eye).normalize() * 12.0;
            for i in 0..shot.frames {
                let eye = shot.eye + step * i as f64;
                *app.world.get_mut::<Transform>(camera).unwrap() =
                    Transform::from_translation(eye).looking_at(eye + step * 100.0, Vec3::Y);
                app.update();
            }
        } else {
            // `TOUR_FRAMES=40`: more frames a stop (the clouds gather their picture over 16).
            let frames = std::env::var("TOUR_FRAMES")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(shot.frames as usize);
            if late.is_empty() {
                app.update_n(frames);
            } else {
                app.update_n(frames.saturating_sub(3));
                for (api, args) in &late {
                    if let Err(e) = call_api(&mut app.world, api, args.clone()) {
                        panic!("{api}: {e}");
                    }
                }
                app.update_n(3);
            }
        }
        let path = format!("{out_dir}/{}.png", shot.name);
        match capture_now(&mut app.world, &path) {
            Ok(_) => println!(
                "{} ({:.1} s): {}",
                shot.name,
                started.elapsed().as_secs_f32(),
                call_api(&mut app.world, "weather.get", json!({}))
                    .map(|v| format!(
                        "{} {:.0}°C cover {:.2} rain {:.1} mm/h wind {:.1} m/s",
                        v["here"],
                        v["temperature_c"].as_f64().unwrap_or(0.0),
                        v["cloud_cover"].as_f64().unwrap_or(0.0),
                        v["precipitation_mm_h"].as_f64().unwrap_or(0.0),
                        v["wind_speed_m_s"].as_f64().unwrap_or(0.0)
                    ))
                    .unwrap_or_default()
            ),
            Err(e) => eprintln!("{}: {e}", shot.name),
        }
        // `TOUR_DEBUG=1`: the exposure and the lights each picture was taken with. (A stop
        // straight after a great change of light is taken while the exposure still follows
        // it, and the meter's reading arrives a frame sooner or later from run to run: such a
        // stop comes out in one of two brightnesses, which this shows.)
        if std::env::var("TOUR_DEBUG").is_ok() {
            let ev = call_api(&mut app.world, "render.stats", json!({}))
                .map(|v| v["stats"]["ev100"].clone())
                .unwrap_or_default();
            let glow = call_api(&mut app.world, "weather.glow", json!({})).unwrap_or_default();
            let get = call_api(&mut app.world, "weather.get", json!({})).unwrap_or_default();
            let sun = app
                .world
                .resource::<engine_weather::sky::SkyLights>()
                .sun_dir;
            println!(
                "  ev100 {ev}, sun {}° toward x{:+.2} z{:+.2}, lamps {} sending up {} lm, sea of fog {}",
                get["sun_elevation_deg"],
                sun.x,
                sun.z,
                glow["lamps"],
                glow["up_lm"],
                get["fog_sea"]["fill"]
            );
        }
        if std::env::var("TOUR_GPU").is_ok() {
            // The weather's GPU passes, averaged over a few more frames.
            let mut sums = std::collections::BTreeMap::<String, f64>::new();
            for _ in 0..8 {
                app.update();
                let d = app
                    .world
                    .resource::<engine_core::diagnostics::Diagnostics>();
                for (k, v) in &d.metrics {
                    if k.starts_with("render.gpu.") && k.contains("weather") {
                        *sums.entry(k.clone()).or_default() += v / 8.0;
                    }
                }
            }
            for (k, v) in sums {
                println!("  {k}: {v:.2} ms");
            }
        }
    }
}
