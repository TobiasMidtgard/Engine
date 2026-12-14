//! The town dog on its rounds by the fish stall (sound only), as the NPC AI's `town_dog`
//! drives it: it snuffles along the stones and barks once, sits by the stall whining, the
//! fishmonger clicks to it and tosses a scrap, it snaps it up and chews, comes up panting to
//! be patted, then plays with the children down the street, yipping, and barks.
//!
//! ```text
//! cargo run -p engine_audio --release --example town_dog -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("town_dog.wav"));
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
        // The dog and the stall alone, nothing under them.
        weather_ambience: false,
        woods: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 10.0;
        w.sun_direction = Vec3::new(-0.5, 0.6, 0.3).normalize();
        w.precipitation_mm_h = 0.0;
        w.wind = Vec3::new(1.0, 0.0, 0.3);
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let dog = app.world.spawn(Transform::from_xyz(-3.0, 0.0, -6.0)).id();
    let fishmonger = app.world.spawn(Transform::from_xyz(1.6, 0.0, -2.2)).id();
    // You: the one who pats it.
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, -0.2)).id();
    // (s, who: 0 dog, 1 fishmonger, 2 you; trigger or "bark"; the dog's place then)
    let moments: [(f64, u8, &str, DVec3); 15] = [
        (0.8, 0, "sniff", DVec3::new(-3.0, 0.0, -6.0)),
        (2.6, 0, "sniff", DVec3::new(-2.0, 0.0, -5.0)),
        (4.2, 0, "bark", DVec3::new(-2.0, 0.0, -5.0)),
        (6.5, 0, "beg", DVec3::new(0.6, 0.0, -3.0)),
        (10.5, 0, "beg", DVec3::new(0.6, 0.0, -3.0)),
        (13.5, 1, "toss_scrap", DVec3::new(0.6, 0.0, -3.0)),
        (14.1, 0, "catch", DVec3::new(0.6, 0.0, -3.0)),
        (19.0, 0, "wag", DVec3::new(0.2, 0.0, -0.95)),
        (20.2, 2, "pat_dog", DVec3::new(0.2, 0.0, -0.95)),
        (24.0, 0, "play_bow", DVec3::new(-5.0, 0.0, -10.0)),
        (24.6, 0, "bark", DVec3::new(-5.0, 0.0, -10.0)),
        (27.0, 0, "play_bow", DVec3::new(-7.0, 0.0, -12.0)),
        (27.5, 0, "bark", DVec3::new(-7.0, 0.0, -12.0)),
        (29.0, 0, "sniff", DVec3::new(-7.0, 0.0, -12.0)),
        (30.5, 0, "bark", DVec3::new(-8.0, 0.0, -13.0)),
    ];
    let secs = 33.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        for &(at, who, what, place) in &moments {
            // The dog gets there a moment before.
            if (t - (at - 0.1)).abs() < 0.5 / fps {
                app.world
                    .entity_mut(dog)
                    .insert(Transform::from_translation(place));
            }
            if (t - at).abs() >= 0.5 / fps {
                continue;
            }
            let entity = [dog, fishmonger, you][who as usize];
            if what == "bark" {
                app.world.write_message(AnimalCall {
                    entity: dog,
                    position: place + DVec3::Y * 0.5,
                    species: "dog".into(),
                    call: "bark".into(),
                    urgency: 0.5,
                });
            } else {
                app.world.write_message(AnimationTrigger {
                    entity,
                    name: what.into(),
                });
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            println!("{t:5.1} s  {} {:?}", c.name, c.position);
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
