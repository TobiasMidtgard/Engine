//! Wrists tied behind the back (sound only): a stable yard at night, you standing 2.5 m from
//! a thief knocked out on his face. At 1 s a guard kneels at his hip, draws his wrists up
//! behind his back, winds a rope round them three times and knots it tight; at 11 s a second
//! guard ties another lying 5 m off.
//!
//! ```text
//! cargo run -p engine_audio --release --example tie_wrists -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's paired triggers `tie_wrists` (the captor) and `wrists_tied`
//! (the body, out cold, which makes no sound of its own). `--before` is as it was: nothing is
//! heard.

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
        .unwrap_or_else(|| PathBuf::from("tie_wrists.wav"));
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 22.5;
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
        (1.0, ids[1], "tie_wrists"),
        (1.0, ids[0], "wrists_tied"),
        (11.0, ids[3], "tie_wrists"),
        (11.0, ids[2], "wrists_tied"),
    ];
    let secs = 20.0;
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
