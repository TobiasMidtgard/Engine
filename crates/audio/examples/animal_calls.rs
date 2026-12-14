//! The NPC AI's horse, fox and rabbit calls (sound only, the calls alone), one after another
//! as on a meadow at dusk: a grazing horse nickers and snorts near by, one startled whinnies
//! as it bolts, a stallion squeals driving another off, a fox barks twice from the wood's
//! edge, and a hurt fox and a hurt rabbit scream.
//!
//! ```text
//! cargo run -p engine_audio --release --example animal_calls -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{AnimalCall, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("animal_calls.wav"));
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
        // The calls alone, nothing under them.
        weather_ambience: false,
        woods: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 20.5;
        w.sun_direction = Vec3::new(-0.9, -0.05, 0.3).normalize();
        w.precipitation_mm_h = 0.0;
        w.wind = Vec3::new(1.0, 0.0, 0.3);
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // (s, species, call, urgency, where)
    let calls: [(f64, &str, &str, f32, DVec3); 9] = [
        (1.0, "horse", "nicker", 0.1, DVec3::new(4.0, 1.4, -3.0)),
        (3.0, "horse", "snort", 0.2, DVec3::new(4.5, 1.4, -3.5)),
        (5.0, "horse", "nicker", 0.1, DVec3::new(-3.0, 1.4, -5.0)),
        (7.5, "horse", "whinny", 0.8, DVec3::new(-12.0, 1.5, -20.0)),
        (11.0, "horse", "squeal", 0.9, DVec3::new(15.0, 1.5, -25.0)),
        (14.5, "fox", "bark", 0.3, DVec3::new(-40.0, 0.4, -60.0)),
        (16.0, "fox", "bark", 0.3, DVec3::new(-40.0, 0.4, -60.0)),
        (19.0, "fox", "scream", 1.0, DVec3::new(30.0, 0.4, -45.0)),
        (22.5, "rabbit", "scream", 1.0, DVec3::new(10.0, 0.2, -15.0)),
    ];
    let secs = 26.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        for &(at, species, call, urgency, position) in &calls {
            if (t - at).abs() < 0.5 / fps {
                let animal = app.world.spawn(Transform::from_translation(position)).id();
                app.world.write_message(AnimalCall {
                    entity: animal,
                    position,
                    species: species.into(),
                    call: call.into(),
                    urgency,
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
