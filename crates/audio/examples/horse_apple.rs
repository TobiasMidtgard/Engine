//! A horse fed from the hand (sound only): in a stable yard at night, a horse 1.5 m in front
//! of you snorts at you, a stranger, at 0.5 s; at 2 s you give it an apple, and at 10 s a
//! handful of oats.
//!
//! ```text
//! cargo run -p engine_audio --release --example horse_apple -- [out.wav]
//! ```
//!
//! The RPG's story event `horse_fed` (the horse the target, the treat the item) and the
//! horse's own `snort` call.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{AnimalCall, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("horse_apple.wav"));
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
    app.world.resource_mut::<WeatherState>().time_of_day_h = 22.0;
    // The horse faces you (+z), its head at about 0.5 m in front of your hand.
    let horse = app
        .world
        .spawn(
            Transform::from_translation(DVec3::new(0.0, 0.0, -2.5))
                .looking_at(DVec3::new(0.0, 0.0, 0.0), Vec3::Y),
        )
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -2.0), Vec3::Y),
    ));
    let secs = 18.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(0.5) {
            app.world.write_message(AnimalCall {
                entity: horse,
                position: DVec3::new(0.0, 1.5, -1.5),
                species: "horse".into(),
                call: "snort".into(),
                urgency: 0.6,
            });
        }
        for (when, treat) in [(2.0, "apple"), (10.0, "oats")] {
            if at(when) {
                app.world.write_message(StoryEvent {
                    kind: "horse_fed".into(),
                    target: Some(horse),
                    item: treat.into(),
                    ..Default::default()
                });
            }
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
