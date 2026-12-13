//! A rocket launch (sound only). A launcher of 7.6 MN (a Falcon 9's nine engines) lights at
//! 1 s, is held down until 4 s, then lifts off and climbs, pitching downrange, until its first
//! stage cuts off at 40 s. You listen from `--at M` metres off (5 000 by default, a viewing
//! site; sound takes M / 343 s to arrive). `--hobby`: a 20 N hobby rocket motor 30 m off,
//! burning 1.6 s. `--before`: the old rocket voice.
//!
//! ```text
//! cargo run -p engine_audio --release --example launch -- [out.wav] [--at M] [--hobby] [--before] [--secs S]
//! ```

use std::path::PathBuf;

use engine_audio::vehicle::{EngineSound, EngineVoice};
use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings, PlayOptions};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{EngineKind, EngineState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse::<f64>().ok())
    };
    let before = flag("--before");
    let hobby = flag("--hobby");
    let at = value("--at").unwrap_or(if hobby { 30.0 } else { 5_000.0 });
    let out = args
        .iter()
        .enumerate()
        .find(|(i, a)| {
            !a.starts_with("--")
                && (*i == 0
                    || !args[i - 1].starts_with("--at") && !args[i - 1].starts_with("--secs"))
        })
        .map(|(_, a)| PathBuf::from(a))
        .unwrap_or_else(|| PathBuf::from("launch.wav"));
    let (full_n, light_s, release_s, cut_s) = if hobby {
        (20.0, 1.0, 1.0, 2.6)
    } else {
        (7.6e6, 1.0, 4.0, 40.0)
    };
    // Long enough for the cut-off to reach you from where the rocket is by then.
    let end_m = {
        let u = cut_s - release_s;
        let up = 0.5 * (6.0 + 0.25 * u) * u * u;
        (up * up + (at + 0.002 * up * u).powi(2)).sqrt()
    };
    let secs = value("--secs").unwrap_or(if hobby {
        8.0
    } else {
        cut_s + end_m / 343.0 + 5.0
    });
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
        water: false,
        moorings: false,
        frogs: false,
        bells: false,
        vehicles: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, at), Vec3::Y),
    ));
    let pad = DVec3::new(0.0, 0.0, at);
    let rocket = app
        .world
        .spawn((
            EngineState {
                kind: EngineKind::Rocket,
                ..Default::default()
            },
            Transform::from_translation(pad),
        ))
        .id();
    app.update();
    let mut old = None;
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let total = (secs * fps) as usize;
    for f in 0..total {
        let t = f as f64 / fps;
        let burning = (light_s..cut_s).contains(&t);
        // Thrust builds over half a second from lighting.
        let thrust = if burning {
            full_n * ((t - light_s) / 0.5).min(1.0)
        } else {
            0.0
        };
        // Up off the pad once released, accelerating, pitching downrange (away from you).
        let u = (t - release_s).max(0.0).min(cut_s - release_s);
        let accel = if hobby { 60.0 } else { 6.0 + 0.25 * u };
        let up = 0.5 * accel * u * u;
        let along = if hobby { 0.0 } else { 0.002 * up * u };
        let p = pad + DVec3::new(0.0, up, along);
        if let Some(mut s) = app.world.get_mut::<EngineState>(rocket) {
            s.running = burning;
            s.thrust_n = thrust as f32;
            s.throttle = if burning { 1.0 } else { 0.0 };
            s.load = s.throttle;
        }
        app.world.get_mut::<Transform>(rocket).unwrap().translation = p;
        if before && burning && old.is_none() {
            // The old voice, as vehicle_sounds played it: 25 m reference, 30 km reach.
            let mut audio = app.world.resource_mut::<Audio>();
            let seed = audio.next_seed();
            let fs = audio.sample_rate();
            old = Some(
                audio.play(
                    EngineSound::new(fs, EngineVoice::Rocket, seed),
                    PlayOptions::at(p)
                        .range(25.0, 30_000.0)
                        .follow(rocket)
                        .fade_in(0.3)
                        .reverb(0.2),
                ),
            );
        }
        if let Some(id) = old {
            let audio = app.world.resource::<Audio>();
            audio.set_param(id, "thrust", thrust as f32);
            audio.set_param(id, "running", if burning { 1.0 } else { 0.0 });
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!(
        "wrote {} ({secs:.1} s, listening from {at} m)",
        out.display()
    );
}
