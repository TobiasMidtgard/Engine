//! Sneaking past (sound only). You crouch behind a cart in a farmyard. At 2 s a villager 14 m
//! off grows curious and stares (`curious`); at 5 s it comes to look (`search`), walking up to
//! 2.5 m from you by 12 s, looking about, then off again; at 22 s it gives up (`gave_up`).
//! `--seen`: at 12 s it makes you out instead (`noticed`). `--before`: without the sneaking
//! sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example sneak -- [out.wav] [--seen] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WorldPlugin};

const END_S: f64 = 28.0;

/// Where the villager is at `t`: by the house, coming over, looking about, going back.
fn villager_at(t: f64) -> DVec3 {
    let far = DVec3::new(-10.0, 0.0, 10.0);
    let near = DVec3::new(-1.5, 0.0, 2.0);
    let k = if t < 5.0 {
        0.0
    } else if t < 12.0 {
        (t - 5.0) / 7.0
    } else if t < 15.0 {
        1.0
    } else if t < 21.0 {
        1.0 - (t - 15.0) / 6.0
    } else {
        0.0
    };
    far.lerp(near, k)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let seen = args.iter().any(|a| a == "--seen");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("sneak.wav"));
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
        sneaking: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.0, 0.0).looking_at(DVec3::new(-10.0, 1.0, 10.0), Vec3::Y),
    ));
    let player = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let villager = app
        .world
        .spawn(Transform::from_translation(villager_at(0.0)))
        .id();
    let mut words: Vec<(f64, &str)> = vec![(2.0, "curious"), (5.0, "search")];
    words.push(if seen {
        (12.0, "noticed")
    } else {
        (22.0, "gave_up")
    });
    let total = (END_S * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, END_S as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let walk = if seen {
            villager_at(t.min(12.0))
        } else {
            villager_at(t)
        };
        app.world
            .get_mut::<Transform>(villager)
            .unwrap()
            .translation = walk;
        for &(at, kind) in &words {
            if f == (at * fps) as usize {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(player),
                    target: Some(villager),
                    item: "sight".into(),
                    ..Default::default()
                });
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("sneak.") {
                println!("{t:5.1} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
