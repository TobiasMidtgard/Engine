//! A coat taken off the fallen (sound only): in a lane at night, the hero kneels by a guard
//! lying 2.5 m from you and works his coat off him (0.5 to 8.5 s), then pulls it free and
//! bundles it.
//!
//! ```text
//! cargo run -p engine_audio --release --example strip_coat -- [out.wav]
//! ```
//!
//! The RPG's `strip.rs` uses the skinning kneel (param `skin`) and `take_hide` for it; with a
//! person lying before the knees they are heard as cloth and buttons, not a knife and a hide.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("strip_coat.wav"));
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 23.0;
    let hero = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-1.0, 0.0, -2.0),
        ))
        .id();
    app.world.spawn((
        Appearance {
            sex: 1.0,
            age: 30.0,
            ..Default::default()
        },
        Transform::from_xyz(-1.0, 0.0, -3.1),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.8, 1.7, 0.0))
            .looking_at(DVec3::new(-1.0, 0.4, -2.5), Vec3::Y),
    ));
    let secs = 12.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if (at(0.5) || at(8.5))
            && let Some(mut p) = app.world.get_mut::<AnimationParams>(hero)
        {
            p.set("skin", if at(0.5) { 1.0 } else { 0.0 });
        }
        if at(8.5) {
            app.world.write_message(AnimationTrigger {
                entity: hero,
                name: "take_hide".into(),
            });
        }
        app.update();
        for c in app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
        {
            if c.name.starts_with("afield") {
                println!("{t:5.2} s  {}", c.name);
            }
        }
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
