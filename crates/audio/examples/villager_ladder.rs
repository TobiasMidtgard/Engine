//! Up to the hayloft (sound only): a farmhand walks up to a ladder 2.5 m in front of you,
//! climbs it from 2.5 s to the loft 2.7 m up, and walks off across the loft's boards.
//!
//! ```text
//! cargo run -p engine_audio --release --example villager_ladder -- [out.wav] [--before]
//! ```
//!
//! `--before` is before this round: the ladder silent (NPC AI's `climb` was unread; only the
//! player's ladder knocked).

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, ContactKind, GroundContact, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("villager_ladder.wav"));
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
        traversal: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -2.5), Vec3::Y),
    ));
    let hand = app
        .world
        .spawn((
            Appearance {
                sex: 1.0,
                age: 24.0,
                ..Default::default()
            },
            AnimationParams::default(),
            Transform::from_xyz(-5.0, 0.0, -2.5),
        ))
        .id();
    let (climb_at, top_at, loft) = (2.5, 2.5 + 2.7 / 0.32, 2.7);
    let secs = 15.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut next_step = 0.3f64;
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        app.world.resource_mut::<WeatherState>().time_of_day_h = 10.0;
        // To the ladder's foot, up it, and off across the loft.
        let (x, y) = if t < climb_at {
            (-5.0 + (t / climb_at) * 5.0, 0.0)
        } else if t < top_at {
            (0.0, (t - climb_at) * 0.32)
        } else {
            ((t - top_at) * 1.3, loft)
        };
        app.world.get_mut::<Transform>(hand).unwrap().translation = DVec3::new(x, y, -2.5);
        let walking = t < climb_at || t >= top_at + 0.3;
        if walking && t >= next_step {
            next_step = t + 0.55;
            app.world.write_message(GroundContact {
                position: DVec3::new(x, y, -2.5),
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: GroundContact::yaw_of(Vec3::X),
                load_kg: 75.0,
                speed: 1.3,
                kind: ContactKind::Foot,
                surface: None,
                entity: Some(hand),
            });
        }
        {
            let climb = if (climb_at..top_at).contains(&t) {
                1.0
            } else {
                0.0
            };
            let mut p = app.world.get_mut::<AnimationParams>(hand).unwrap();
            if p.get("climb") != climb {
                p.set("climb", climb);
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("move."))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    let n = cues.len();
    for (t, name) in cues.iter().take(10) {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "{n} cues; wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
