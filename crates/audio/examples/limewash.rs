//! Limewashing the house front (sound only): a quiet lane on a fair evening, you standing
//! across it from a cottage 5 m away. One of the household carries a bucket of lime out of the
//! door (0.5 s) to the wall, sets it down (3 s) and works the broad brush up and down the
//! render from 4.5 s, dipping it at 13 s and, along the wall with the bucket on its other
//! hand, at 22 s. At 30 s it takes the bucket up and carries it back in.
//!
//! ```text
//! cargo run -p engine_audio --release --example limewash -- [out.wav] [--before]
//! ```
//!
//! The moments are what NPC AI's limewashing sends: the params `carry_bucket` and `limewash`
//! and the triggers `set_down_bucket`, `dip_brush`, `dip_brush_left` and `take_up_bucket`.
//! `--before` is as it was: none of it heard.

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
        .unwrap_or_else(|| PathBuf::from("limewash.wav"));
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
        limewash: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 17.8;
        w.sun_direction = Vec3::new(-0.6, 0.25, 0.3).normalize();
        w.wind = Vec3::new(0.2, 0.0, 0.1);
    }
    // The cottage's wall runs along x at z = -5; its door at x = -1.5, the washed stretch
    // from x = -0.7 to x = 1.9. The worker faces the wall.
    let door = DVec3::new(-1.5, 0.0, -4.4);
    let wall_from = DVec3::new(-0.4, 0.0, -4.4);
    let wall_to = DVec3::new(1.6, 0.0, -4.4);
    let face_wall = |p: DVec3| Transform::from_translation(p).looking_at(p - DVec3::Z, Vec3::Y);
    let worker = app
        .world
        .spawn((AnimationParams::default(), face_wall(door)))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.5, 1.7, 0.6))
            .looking_at(DVec3::new(0.5, 1.5, -5.0), Vec3::Y),
    ));
    let secs = 34.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let moments = [
        (3.0, "set_down_bucket"),
        (13.0, "dip_brush"),
        (22.0, "dip_brush_left"),
        (30.0, "take_up_bucket"),
    ];
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        for (when, name) in moments {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: worker,
                    name: name.into(),
                });
            }
        }
        let carrying = (0.5..2.8).contains(&t) || (30.8..33.5).contains(&t);
        let dipping = (13.0..15.2).contains(&t) || (22.0..24.2).contains(&t);
        let brushing = (4.5..29.5).contains(&t) && !dipping;
        // Out to the wall, along it as the band grows, and back to the door.
        let pos = match t {
            t if t < 2.8 => door.lerp(wall_from, ((t - 0.5) / 2.3).clamp(0.0, 1.0)),
            t if t < 30.8 => wall_from.lerp(wall_to, ((t - 4.5) / 25.0).clamp(0.0, 1.0)),
            t => wall_to.lerp(door, ((t - 30.8) / 2.7).clamp(0.0, 1.0)),
        };
        *app.world.get_mut::<Transform>(worker).unwrap() = face_wall(pos);
        {
            let mut p = app.world.get_mut::<AnimationParams>(worker).unwrap();
            p.set("carry_bucket", if carrying { 1.0 } else { 0.0 });
            p.set("limewash", if brushing { 1.0 } else { 0.0 });
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("limewash"))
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
