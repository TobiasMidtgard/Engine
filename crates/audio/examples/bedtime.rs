//! Into bed and out of it (sound only). In a cottage's sleeping room before dawn, you stand
//! between two beds: at 1 s the one on your right lies down (animation param `sleep` to 1) and
//! goes off to sleep; the one on your left has been snoring all along, and at 10 s a villager
//! shakes them awake (the RPG's `woke`, item `shaken`, with `sleep` to 0) and they get up; at
//! 18 s the one on your right gets up of themselves.
//!
//! ```text
//! cargo run -p engine_audio --release --example bedtime -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("bedtime.wav"));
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 4.5;
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.0, -3.0), Vec3::Y),
    ));
    let bed = |lying: bool| {
        let mut p = AnimationParams::default();
        p.set("sleep", if lying { 1.0 } else { 0.0 });
        p
    };
    let right = app
        .world
        .spawn((bed(false), Transform::from_xyz(2.2, 0.0, -2.0)))
        .id();
    let left = app
        .world
        .spawn((bed(true), Transform::from_xyz(-2.2, 0.0, -2.4)))
        .id();
    let waker = app.world.spawn(Transform::from_xyz(-1.6, 0.0, -1.8)).id();
    let secs = 25.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let set = |app: &mut App, e: Entity, v: f32| {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set("sleep", v);
    };
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(1.0) {
            set(&mut app, right, 1.0);
        }
        if at(10.0) {
            set(&mut app, left, 0.0);
            app.world.write_message(StoryEvent {
                kind: "woke".into(),
                actor: Some(waker),
                target: Some(left),
                item: "shaken".into(),
                ..Default::default()
            });
        }
        if at(18.0) {
            set(&mut app, right, 0.0);
        }
        app.update();
        for c in app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
        {
            if c.name.starts_with("sleep.") || c.name.starts_with("brews.") {
                println!("{t:5.2} s  {}", c.name);
            }
        }
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
