//! The hurt tended (sound only): a street after a fight, of a grey morning, you by a wall.
//! At 1 s a man kneels by a body lying on its side 4 m off and turns it onto its face; at
//! 4.5 s gets his hands under its armpits and drags it clear, backing away past you, and lets
//! it down at 12.5 s. At 11 s a man lying out cold by the wall comes round and sits up, a hand
//! to his head; at 15 s a woman helps him to his feet
//! and walks him off, his arm over her shoulders, till they stop at 24 s. At 24.5 s two
//! bearers kneel by a body lying beside their stretcher, lift it together and lay it on; at
//! 30.5 s they lift the stretcher, carry it across in front of you and set it down at 39 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example tend_hurt -- [out.wav] [--before]
//! ```
//!
//! The moments are Animation's rescue triggers (`roll_over`, `grab_to_drag`, `let_go_drag`,
//! `come_to_sitting`, `help_up` / `helped_up`, `load_stretcher` / `laid_on_stretcher`, `lift_stretcher`,
//! `set_down_stretcher`) and params
//! (`dragging_body`, `supporting` / `supported`, `carrying_stretcher`, `stretcher_end`).
//! `--before` is as it was: nothing of it heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn person(app: &mut App, at: DVec3, sex: f32) -> Entity {
    app.world
        .spawn((
            AnimationParams::default(),
            Appearance {
                sex,
                age: 35.0,
                ..Default::default()
            },
            Transform::from_translation(at),
        ))
        .id()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tend_hurt.wav"));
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 8.0;
    let rescuer = person(&mut app, DVec3::new(-3.0, 0.0, -4.0), 1.0);
    let body = person(&mut app, DVec3::new(-3.0, 0.0, -4.6), 1.0);
    let helper = person(&mut app, DVec3::new(3.0, 0.0, -2.0), 0.0);
    let hurt = person(&mut app, DVec3::new(3.2, 0.0, -2.3), 1.0);
    let front = person(&mut app, DVec3::new(-6.0, 0.0, -3.0), 1.0);
    let back = person(&mut app, DVec3::new(-8.2, 0.0, -3.0), 1.0);
    let laid = person(&mut app, DVec3::new(-7.1, 0.0, -3.4), 1.0);
    app.world
        .get_mut::<AnimationParams>(back)
        .unwrap()
        .set("stretcher_end", 1.0);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 42.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let play = |app: &mut App, e: Entity, name: &str| {
        app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    let set = |app: &mut App, e: Entity, name: &str, on: bool| {
        if let Some(mut p) = app.world.get_mut::<AnimationParams>(e) {
            p.set(name, if on { 1.0 } else { 0.0 });
        }
    };
    let walk = |app: &mut App, who: &[Entity], v: DVec3| {
        for &e in who {
            if let Some(mut tr) = app.world.get_mut::<Transform>(e) {
                tr.translation += v / fps;
            }
        }
    };
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(1.0) {
            play(&mut app, rescuer, "roll_over");
            play(&mut app, body, "rolled_over");
        }
        if at(4.5) {
            play(&mut app, rescuer, "grab_to_drag");
            play(&mut app, body, "grabbed_to_drag");
            set(&mut app, rescuer, "dragging_body", true);
        }
        // Backing away with the body, past you: a hitch at a time.
        if (6.3..12.3).contains(&t) {
            let step = 0.45 + 0.4 * ((t - 6.3) * std::f64::consts::TAU / 1.05).sin().abs();
            walk(
                &mut app,
                &[rescuer, body],
                DVec3::new(0.95 * step, 0.0, 0.2 * step),
            );
        }
        if at(12.5) {
            play(&mut app, rescuer, "let_go_drag");
            play(&mut app, body, "dropped_from_drag");
            set(&mut app, rescuer, "dragging_body", false);
        }
        if at(11.0) {
            play(&mut app, hurt, "come_to_sitting");
        }
        if at(15.0) {
            play(&mut app, helper, "help_up");
            play(&mut app, hurt, "helped_up");
            set(&mut app, helper, "supporting", true);
            set(&mut app, hurt, "supported", true);
        }
        if (18.0..24.0).contains(&t) {
            walk(&mut app, &[helper, hurt], DVec3::new(0.5, 0.0, -0.25));
        }
        if at(24.2) {
            set(&mut app, helper, "supporting", false);
            set(&mut app, hurt, "supported", false);
        }
        if at(24.5) {
            for e in [front, back] {
                play(&mut app, e, "load_stretcher");
            }
            play(&mut app, laid, "laid_on_stretcher");
        }
        if at(30.5) {
            for e in [front, back] {
                play(&mut app, e, "lift_stretcher");
                set(&mut app, e, "carrying_stretcher", true);
            }
        }
        if (32.5..38.7).contains(&t) {
            walk(&mut app, &[front, back, laid], DVec3::new(1.2, 0.0, 0.0));
        }
        if at(39.0) {
            for e in [front, back] {
                play(&mut app, e, "set_down_stretcher");
                set(&mut app, e, "carrying_stretcher", false);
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
