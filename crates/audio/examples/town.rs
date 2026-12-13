//! A Brightsund-like island town heard from its strategy camera (sound only): along the
//! streets from the market past the workshops to the harbour, up to the whole island, up to
//! the group of islands, and back down onto the woodcutter's and the sawmill.
//!
//! ```text
//! cargo run -p engine_audio --release --example town -- [out.wav] [--before] [--music] [--war]
//!     [--secs N]
//! ```
//!
//! `--music` plays Brightsund's score (assets/audio/brightsund_music.json, run from the
//! repository root after `cargo run -p fetch-assets`), `--war` its music for a war.
//!
//! The buildings are `engine_world::Building`s named as Brightsund names them; the camera
//! carries an `OverheadListener` with its focus. `--before` turns the town off (Brightsund
//! had no sound at all).

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::{
    Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, OverheadListener,
};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    Building, BuildingUse, Ground, GroundQuery, GroundSample, SurfaceId, Water, WaterQuery,
    WaterSample, WorldPlugin,
};

/// The island: a disc of land 190 m across... and the sea round it.
const ISLAND_R: f64 = 190.0;

struct Isle;
impl GroundQuery for Isle {
    fn sample(&self, p: DVec3) -> Option<GroundSample> {
        let r = (p.x * p.x + p.z * p.z).sqrt();
        Some(GroundSample {
            height: if r < ISLAND_R { 2.0 } else { -6.0 },
            normal: Vec3::Y,
            surface: SurfaceId(3),
        })
    }
}

struct Sea;
impl WaterQuery for Sea {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        let r = (p.x * p.x + p.z * p.z).sqrt();
        (r >= ISLAND_R).then_some(WaterSample {
            surface_height: 0.0,
            depth: 6.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// Look down this far for a camera distance, as Brightsund's camera does.
fn pitch_for(dist: f64) -> f64 {
    let t = ((dist / 22.0).ln() / (2600.0f64 / 22.0).ln()).clamp(0.0, 1.0);
    (28.0 + 30.0 * t.powf(0.8)).to_radians()
}

fn lerp(a: DVec3, b: DVec3, t: f64) -> DVec3 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The camera's focus and distance at `t` s.
fn view(t: f64) -> (DVec3, f64) {
    let market = DVec3::new(0.0, 2.0, 0.0);
    let harbour = DVec3::new(182.0, 2.0, 0.0);
    let middle = DVec3::new(20.0, 2.0, 0.0);
    let woods = DVec3::new(-135.0, 2.0, 60.0);
    let zoom = |a: f64, b: f64, u: f64| (a.ln() + (b.ln() - a.ln()) * smooth(u)).exp();
    match t {
        t if t < 14.0 => (lerp(market, harbour, t / 14.0), 40.0),
        t if t < 22.0 => (harbour, zoom(40.0, 600.0, (t - 14.0) / 8.0)),
        t if t < 30.0 => (lerp(harbour, middle, smooth((t - 22.0) / 8.0)), 600.0),
        t if t < 37.0 => (middle, zoom(600.0, 3000.0, (t - 30.0) / 7.0)),
        t => (
            lerp(middle, woods, smooth((t - 37.0) / 8.0)),
            zoom(3000.0, 40.0, (t - 37.0) / 8.0),
        ),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let music = args.iter().any(|a| a == "--music");
    let war = args.iter().any(|a| a == "--war");
    let secs: f32 = args
        .iter()
        .position(|a| a == "--secs")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(46.0);
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--secs"))
        .map(|(_, a)| a)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("town.wav"));

    let fps = 60.0;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / fps,
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        town: !before,
        // Brightsund had no sound at all before.
        water: !before,
        weather_ambience: !before,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: !before,
        music_library: if music {
            "audio/brightsund_music.json".into()
        } else {
            String::new()
        },
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if war {
        app.world.resource_mut::<engine_audio::MusicOverride>().mood = Some("war".into());
    }
    app.insert_resource(Ground(Arc::new(Isle)));
    app.insert_resource(Water(Arc::new(Sea)));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    let mut place = |name: &str, use_: BuildingUse, x: f64, z: f64| {
        app.world.spawn((
            Building {
                name: name.into(),
                use_,
                ..Default::default()
            },
            Transform::from_xyz(x, 5.0, z),
        ));
    };
    // The town round the market: rows of houses, the chapel, the tavern.
    place("Market", BuildingUse::Shop, 0.0, 0.0);
    place("Chapel", BuildingUse::Shrine, 25.0, 35.0);
    place("Tavern", BuildingUse::Tavern, -20.0, -25.0);
    for i in -4..=4 {
        for j in -3..=3 {
            if i32::abs(i) <= 1 && i32::abs(j) <= 1 {
                continue;
            }
            place(
                "House",
                BuildingUse::Home,
                i as f64 * 16.0,
                j as f64 * 16.0 + 70.0 * (j as f64).signum(),
            );
        }
    }
    // Workshops along the road to the harbour.
    place("Ironworks", BuildingUse::Workshop, 60.0, -18.0);
    place("Weaver", BuildingUse::Workshop, 85.0, 16.0);
    place("Bakery", BuildingUse::Workshop, 45.0, 18.0);
    place("Brewery", BuildingUse::Workshop, 110.0, -20.0);
    place("Brickworks", BuildingUse::Workshop, 20.0, -120.0);
    place("Clay Pit", BuildingUse::Workshop, 0.0, -150.0);
    // The harbour on the east shore.
    place("Harbour", BuildingUse::Other("harbour".into()), 186.0, 0.0);
    place("Fishery", BuildingUse::Workshop, 178.0, 45.0);
    place("Shipyard", BuildingUse::Workshop, 180.0, -50.0);
    // The farms and the woods to the west.
    place("Grain Mill", BuildingUse::Workshop, -90.0, -40.0);
    place("Grain Farm", BuildingUse::Farm, -120.0, -70.0);
    place("Sheep Farm", BuildingUse::Farm, -100.0, 110.0);
    place("Woodcutter", BuildingUse::Workshop, -140.0, 70.0);
    place("Sawmill", BuildingUse::Workshop, -120.0, 45.0);

    let (f0, d0) = view(0.0);
    let cam = app
        .world
        .spawn((
            AudioListener { priority: 10 },
            OverheadListener {
                focus: f0,
                ..Default::default()
            },
            Transform::from_translation(f0 + DVec3::new(0.0, d0, 0.0)),
        ))
        .id();
    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let (focus, dist) = view(t);
        let p = pitch_for(dist);
        // Looking north-east down onto the focus.
        let back = DVec3::new(0.0, p.sin(), p.cos());
        let at = focus + back * dist;
        let rot = Quat::from_rotation_x(-p as f32);
        *app.world.get_mut::<Transform>(cam).unwrap() =
            Transform::from_translation(at).with_rotation(rot);
        app.world.get_mut::<OverheadListener>(cam).unwrap().focus = focus;
        app.update();
        if std::env::var("TOWN_CUES").is_ok() {
            let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
            for c in msgs.iter_current_update_messages() {
                println!("{t:5.1} s  {}", c.name);
            }
        }
        if f % (fps as usize * 2) == 0 {
            println!(
                "{t:5.1} s  focus ({:.0}, {:.0}) dist {dist:.0} m",
                focus.x, focus.z
            );
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    let m = app.world.resource::<engine_audio::MusicState>();
    if !m.mood.is_empty() {
        println!("music: {} ({}), {}", m.mood, m.why, m.track);
    }
    println!("wrote {}", out.display());
}
