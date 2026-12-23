//! A body patted down and its purse taken (sound only): a forest road at dusk by a tipped
//! handcart, you standing 2.5 m from a carter lying on his back. At 1 s a thief kneels at his
//! hip, pats him down, takes the purse off his belt and weighs it; at 10 s a second thief
//! does the same to another lying 5 m off.
//!
//! ```text
//! cargo run -p engine_audio --release --example frisk -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's paired triggers `pat_down` (the thief) and `patted_down` (the
//! body, which makes no sound of its own). `--before` is as it was: nothing is heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("frisk.wav"));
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
        rescue: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.resource_mut::<WeatherState>().time_of_day_h = 19.5;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 0.5, -2.0), Vec3::Y),
    ));
    let at = |x: f64, z: f64| DVec3::new(x, 0.0, z);
    let ids: Vec<Entity> = [at(0.4, -2.4), at(0.9, -2.3), at(-3.6, -3.4), at(-3.1, -3.3)]
        .into_iter()
        .map(|p| app.world.spawn(Transform::from_translation(p)).id())
        .collect();
    let moments = [
        (1.0, ids[1], "pat_down"),
        (1.0, ids[0], "patted_down"),
        (10.0, ids[3], "pat_down"),
        (10.0, ids[2], "patted_down"),
    ];
    let secs = 18.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        for &(when, who, name) in &moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("rescue"))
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
