//! Captives (sound only): a stable yard at dusk, you standing by the gate. At 1 s a guard
//! 3 m off hauls a thief lying tied on his face up onto his feet, then marches him past you
//! by the arm and the rope for ten seconds; at 17 s, 2.5 m off the other way, a friend
//! steps up behind a woman standing tied and cuts her free with a dagger.
//!
//! ```text
//! cargo run -p engine_audio --release --example captives -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's paired triggers `haul_up` and `hauled_up`, the captor's
//! param `escorting` while marching, and `cut_rope` and `cut_free`. `--before` is as it was:
//! nothing is heard but the march's footsteps, which aren't in this scene either.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("captives.wav"));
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
            .looking_at(DVec3::new(0.0, 1.0, -3.0), Vec3::Y),
    ));
    let at = |x: f64, z: f64| DVec3::new(x, 0.0, z);
    // The captor and the thief, then the friend and the woman.
    let ids: Vec<Entity> = [at(-2.6, -2.0), at(-3.1, -1.6), at(2.0, -1.4), at(2.1, -1.0)]
        .into_iter()
        .map(|p| {
            app.world
                .spawn((AnimationParams::default(), Transform::from_translation(p)))
                .id()
        })
        .collect();
    let moments = [
        (1.0, ids[0], "haul_up"),
        (1.0, ids[1], "hauled_up"),
        (17.0, ids[2], "cut_rope"),
        (17.0, ids[3], "cut_free"),
    ];
    let march = (5.6, 15.6);
    let secs = 25.0;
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
        // Set escorting from the haul on; marched across in front of you, 1 m/s.
        if (t - 1.0).abs() < 0.5 / fps {
            app.world
                .get_mut::<AnimationParams>(ids[0])
                .unwrap()
                .set("escorting", 1.0);
        }
        if t > march.0 && t < march.1 {
            for (k, dx) in [(0, 0.0), (1, -0.4)] {
                let x = -2.6 + dx + (t - march.0);
                app.world.get_mut::<Transform>(ids[k]).unwrap().translation =
                    DVec3::new(x, 0.0, -2.0 + 0.4 * k as f64);
            }
        }
        if (t - march.1).abs() < 0.5 / fps {
            app.world
                .get_mut::<AnimationParams>(ids[0])
                .unwrap()
                .set("escorting", 0.0);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("captive"))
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
