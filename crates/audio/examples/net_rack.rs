//! The net rack and the baskets (sound only): late morning at the landing, you by a net rack
//! 3 m off. A fisher carries the net up and hangs it on the rack at 1 s and mends it from 3 s;
//! neighbours walk past with their baskets on the way home from the board, one close by at
//! 2 s, two more at 7 and 10 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example net_rack -- [out.wav]
//! ```
//!
//! The moments are the NPC module's `catch.rs`: the story word `net_hung` with the fisher's
//! `hang` trigger, its `mend` param at the rack, and the buyers' `basket` param.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("net_rack.wav"));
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
        town: false,
        room_crowds: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 10.5;
        w.wind = Vec3::new(1.5, 0.0, 0.5);
    }
    let fisher = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -3.0).looking_at(DVec3::new(0.0, 0.0, -6.0), Vec3::Y),
        ))
        .id();
    // Buyers going home: (start s, from, to, walking s).
    let walks: [(f64, DVec3, DVec3, f64); 3] = [
        (
            1.0,
            DVec3::new(-6.0, 0.0, 1.5),
            DVec3::new(6.0, 0.0, 1.5),
            9.0,
        ),
        (
            7.0,
            DVec3::new(8.0, 0.0, -1.0),
            DVec3::new(-6.0, 0.0, -1.0),
            10.0,
        ),
        (
            10.0,
            DVec3::new(-7.0, 0.0, 3.0),
            DVec3::new(5.0, 0.0, 3.0),
            8.0,
        ),
    ];
    let buyers: Vec<Entity> = walks
        .iter()
        .map(|w| {
            let mut p = AnimationParams::default();
            p.set("basket", 1.0);
            app.world
                .spawn((p, Transform::from_translation(w.1 + DVec3::Y * -50.0)))
                .id()
        })
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let secs = 17.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let near = |when: f64| (t - when).abs() < 0.5 / fps;
        if near(1.0) {
            app.world.write_message(AnimationTrigger {
                entity: fisher,
                name: "hang".into(),
            });
            app.world.write_message(StoryEvent {
                kind: "net_hung".into(),
                actor: Some(fisher),
                item: "net".into(),
                ..Default::default()
            });
        }
        app.world
            .get_mut::<AnimationParams>(fisher)
            .unwrap()
            .set("mend", if (3.0..15.0).contains(&t) { 1.0 } else { 0.0 });
        for (w, &b) in walks.iter().zip(&buyers) {
            let k = (t - w.0) / w.3;
            let at = if (0.0..=1.0).contains(&k) {
                w.1.lerp(w.2, k)
            } else {
                w.1 + DVec3::Y * -50.0
            };
            let face = (w.2 - w.1).normalize();
            *app.world.get_mut::<Transform>(b).unwrap() =
                Transform::from_translation(at).looking_at(at + face, Vec3::Y);
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| !c.name.starts_with("bird") && !c.name.starts_with("foot"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!("wrote {}", out.display());
}
