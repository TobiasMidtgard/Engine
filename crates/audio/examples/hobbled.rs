//! Hamstrung (sound only): a fight in a yard, you 4 m off. At 1 s a blade from behind cuts a
//! fighter's right knee and drops him onto it; from 2 s he drags himself away on it, 2.5 m in
//! four seconds. At 7.5 s the other knee goes too, and from 8.5 s he walks on both knees.
//!
//! ```text
//! cargo run -p engine_audio --release --example hobbled -- [out.wav] [--before]
//! ```
//!
//! The wounds are the combat module's `BodyInjuries`, as Animation reads them. `--before` is
//! as it was: the knee going down and the dragging were silent.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::combat::{BodyInjuries, BodyZone};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("hobbled.wav"));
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
        bells: false,
        town: false,
        room_crowds: false,
        combat: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 0.5, -4.0), Vec3::Y),
    ));
    let him = app
        .world
        .spawn((
            BodyInjuries::default(),
            Transform::from_translation(DVec3::new(1.0, 0.0, -4.0)),
        ))
        .id();
    let secs = 12.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = 16.0;
            w.wind = Vec3::new(0.4, 0.0, 0.1);
        }
        {
            let mut inj = app.world.get_mut::<BodyInjuries>(him).unwrap();
            if t >= 1.0 {
                inj.get_mut(BodyZone::KneeR).wound = 0.7;
            }
            if t >= 7.5 {
                inj.get_mut(BodyZone::KneeL).wound = 0.65;
            }
        }
        // Dragging off to the left, then on his knees.
        let speed = if (2.0..6.0).contains(&t) {
            0.62
        } else if (8.5..11.5).contains(&t) {
            0.5
        } else {
            0.0
        };
        app.world.get_mut::<Transform>(him).unwrap().translation.x -= speed / fps;
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("hobbled"))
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
