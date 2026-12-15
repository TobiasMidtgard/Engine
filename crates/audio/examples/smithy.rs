//! The smithy and the still room (sound only): a smith's shop by night, you standing inside the
//! door. The smith 2.5 m ahead forges a bar from 1 s to 9 s while the apprentice beside the
//! forge pumps the bellows from 3 s to 8 s; at 9.5 s the bar is quenched in the trough; at 13 s
//! it goes back in the coals and is forged again from 14 s to 19 s with the bellows going.
//! Then, at the alchemist's bench behind you, herbs are ground from 21 s to 26 s and a potion
//! poured at 26.5 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example smithy -- [out.wav] [--before]
//! ```
//!
//! The moves are Animation's smithy clips: the game's `forge`, `bellows` and `mortar` params
//! and its `quench`, `heat_iron` and `pour_flask` triggers. `--before` is as it was: the
//! shop and its forge fire only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Room, RoomBox, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("smithy.wav"));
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
        smithy: !before,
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 21.0;
    // A smith's shop 8 m by 10 m, 4 m high, its forge's coals burning.
    app.world.spawn((
        Room {
            name: "smithy.shop".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(4.0, 2.0, 5.0),
            }],
            indoor: true,
            reverb_s: 0.9,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 2.0, -2.0),
    ));
    app.world.spawn((
        Name::new("smithy forge brazier"),
        Transform::from_xyz(1.6, 0.9, -4.6),
    ));
    let facing = |p: DVec3, to: DVec3| Transform::from_translation(p).looking_at(to, Vec3::Y);
    let mut body = |p: DVec3, to: DVec3| {
        app.world
            .spawn((AnimationParams::default(), facing(p, to)))
            .id()
    };
    let smith = body(DVec3::new(0.0, 0.0, -2.5), DVec3::new(0.0, 0.0, -4.0));
    let apprentice = body(DVec3::new(1.6, 0.0, -3.9), DVec3::new(1.6, 0.0, -5.0));
    let alchemist = body(DVec3::new(-1.0, 0.0, 1.6), DVec3::new(-1.0, 0.0, 3.0));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let triggers: [(f64, Entity, &str); 3] = [
        (9.5, smith, "quench"),
        (13.0, smith, "heat_iron"),
        (26.5, alchemist, "pour_flask"),
    ];
    let secs = 31.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let on = |a: f64, b: f64| if (a..b).contains(&t) { 1.0f32 } else { 0.0 };
        app.world
            .get_mut::<AnimationParams>(smith)
            .unwrap()
            .set("forge", on(1.0, 9.0).max(on(14.0, 19.0)));
        app.world
            .get_mut::<AnimationParams>(apprentice)
            .unwrap()
            .set("bellows", on(3.0, 8.0).max(on(14.0, 19.0)));
        app.world
            .get_mut::<AnimationParams>(alchemist)
            .unwrap()
            .set("mortar", on(21.0, 26.0));
        for (when, who, name) in triggers {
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
                .filter(|c| c.name.starts_with("smithy"))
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
