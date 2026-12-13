//! Companions (sound only): walking a road with Vessa Thorn a step to your right. She joins,
//! then reacts to what you do: wages paid on time, a theft, a drink, a brawl, a job done,
//! trespass, a killing, then her wage falls due. Hob Garrow joins on your left and approves of
//! something; Vessa leaves in disgust and Hob is sent home.
//!
//! ```text
//! cargo run -p engine_audio --release --example companions -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("companions.wav"));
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
        water: false,
        moorings: false,
        frogs: false,
        nature: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let player = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let vessa = app
        .world
        .spawn((Name::new("Vessa Thorn"), Transform::from_xyz(1.1, 0.0, 0.6)))
        .id();
    let hob = app
        .world
        .spawn((Name::new("Hob Garrow"), Transform::from_xyz(-1.2, 0.0, 0.8)))
        .id();
    let secs = 36.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let ev = |kind: &str, member, item: &str, amount: f64| StoryEvent {
        kind: kind.into(),
        actor: Some(player),
        target: Some(member),
        item: item.into(),
        amount,
        ..Default::default()
    };
    let script = [
        (1.0, ev("companion_joins", vessa, "", 2.0)),
        (4.0, ev("approval", vessa, "paid", 4.0)),
        (6.5, ev("approval", vessa, "theft", -6.0)),
        (9.0, ev("approval", vessa, "drink", 4.0)),
        (11.5, ev("approval", vessa, "violence", -12.0)),
        (14.0, ev("approval", vessa, "job", 8.0)),
        (16.5, ev("approval", vessa, "trespass", -6.0)),
        (19.0, ev("approval", vessa, "murder", -18.0)),
        (22.0, ev("wage_due", vessa, "", 12.0)),
        (25.0, ev("companion_joins", hob, "", 3.0)),
        (27.5, ev("approval", hob, "bandits", 8.0)),
        (30.0, ev("companion_parts", vessa, "left", 0.0)),
        (32.5, ev("companion_parts", hob, "dismissed", 0.0)),
    ];
    for f in 0..total {
        let t = f as f64 / fps;
        for (when, e) in &script {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(e.clone());
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("companion.") {
                println!("{t:5.1} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
