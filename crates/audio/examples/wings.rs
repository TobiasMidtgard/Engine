//! Wild birds' wings (sound only): a lake shore meadow on a spring morning, you standing
//! still. A flock of 16 small birds feeding in the grass 10 m off goes up at 2 s; three rooks
//! clatter up from 8 m at 6 s and beat away over you; four mallards run off the water 14 m out
//! at 11 s; a grouse bursts out of the heather at your feet at 16 s; a heron heaves up off the
//! shallows at 20 s and flaps slowly past overhead; at 27 s the mallards come back and skid
//! down onto the lake.
//!
//! ```text
//! cargo run -p engine_audio --release --example wings -- [out.wav] [--before]
//! ```
//!
//! The birds move as NPC AI's wildlife birds do and set the same params: `fly`, `flap` (the
//! wing-beat phase), `glide`, `swim`, their breed in `BodyRequest`. `--before` is as it was:
//! only the morning, the wings silent.

use std::f32::consts::TAU;
use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::{WaterQuery, WaterSample, WeatherState, WorldPlugin};

/// A lake beyond z -10 m, its surface at 0.
struct Lake;

impl WaterQuery for Lake {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.z < -10.0).then_some(WaterSample {
            surface_height: 0.0,
            depth: 1.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// A bird's script: where it sits, when it goes up, which way it flies (m/s), its beats a
/// second, and when it comes down where (if it does).
struct Bird {
    kind: Option<&'static str>,
    sit: DVec3,
    up: f64,
    vel: DVec3,
    beats_hz: f32,
    swim: bool,
    down: Option<(f64, DVec3)>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("wings.wav"));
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
        wings: !before,
        bells: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Lake)));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 8.0;
        w.sun_direction = Vec3::new(0.6, 0.4, 0.2).normalize();
        w.wind = Vec3::new(0.5, 0.0, 0.2);
    }
    let mut birds: Vec<Bird> = Vec::new();
    // The small birds in the grass to the right.
    for k in 0..16 {
        let a = k as f64 * 2.4;
        birds.push(Bird {
            kind: None,
            sit: DVec3::new(9.0 + a.cos() * 1.5, 0.0, -2.0 + a.sin() * 1.5),
            up: 2.0 + 0.012 * k as f64,
            vel: DVec3::new(4.0, 2.5, -3.0),
            beats_hz: 16.0,
            swim: false,
            down: None,
        });
    }
    // Three rooks ahead, beating away over you.
    for k in 0..3 {
        birds.push(Bird {
            kind: Some("rook"),
            sit: DVec3::new(-2.0 + k as f64, 0.0, -8.0),
            up: 6.0 + 0.1 * k as f64,
            vel: DVec3::new(0.3, 1.2, 6.0),
            beats_hz: 4.5,
            swim: false,
            down: None,
        });
    }
    // Four mallards on the lake, round and back down at 27 s.
    for k in 0..4 {
        let sit = DVec3::new(-4.0 + 1.2 * k as f64, 0.0, -14.0);
        birds.push(Bird {
            kind: Some("mallard"),
            sit,
            up: 11.0 + 0.06 * k as f64,
            vel: DVec3::new(-5.0, 2.0, -2.0),
            beats_hz: 6.0,
            swim: true,
            down: Some((27.0 + 0.15 * k as f64, sit + DVec3::new(6.0, 0.0, -2.0))),
        });
    }
    // A grouse at your feet.
    birds.push(Bird {
        kind: Some("grouse"),
        sit: DVec3::new(1.5, 0.0, -1.5),
        up: 16.0,
        vel: DVec3::new(10.0, 1.5, -4.0),
        beats_hz: 20.0,
        swim: false,
        down: None,
    });
    // A heron in the shallows, slowly past overhead.
    birds.push(Bird {
        kind: Some("heron"),
        sit: DVec3::new(-6.0, 0.0, -11.0),
        up: 20.0,
        vel: DVec3::new(1.2, 0.5, 2.2),
        beats_hz: 2.3,
        swim: false,
        down: None,
    });
    let ids: Vec<Entity> = birds
        .iter()
        .map(|b| {
            let mut p = AnimationParams::default();
            p.set("fly", 0.0);
            p.set("swim", if b.swim { 1.0 } else { 0.0 });
            let mut e = app.world.spawn((p, Transform::from_translation(b.sit)));
            if let Some(k) = b.kind {
                e.insert(BodyRequest::new(k));
            }
            e.id()
        })
        .collect();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let secs = 33.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for (b, &e) in birds.iter().zip(&ids) {
            let (fly, swim, at, flap) = if t < b.up {
                (false, b.swim, b.sit, 0.0)
            } else if let Some((down, there)) = b.down.filter(|(d, _)| t >= *d) {
                let _ = down;
                (false, true, there, 0.0)
            } else {
                let air = t - b.up;
                let mut at = b.sit + b.vel * air;
                // Coming back round to land.
                if let Some((down, there)) = b.down {
                    let k = ((air - 4.0) / (down - b.up - 4.0)).clamp(0.0, 1.0);
                    let away = b.sit + b.vel * air.min(4.0);
                    at = away.lerp(there + DVec3::Y * 0.2, k);
                }
                (true, false, at, (air as f32 * b.beats_hz * TAU) % TAU)
            };
            let mut p = app.world.get_mut::<AnimationParams>(e).unwrap();
            p.set("fly", if fly { 1.0 } else { 0.0 });
            p.set("swim", if swim { 1.0 } else { 0.0 });
            p.set("flap", flap);
            p.set("glide", 0.0);
            app.world.get_mut::<Transform>(e).unwrap().translation = at;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wings"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
