//! Children at play (sound only), from the townsfolk's story events: four children running
//! round 6 to 10 m off play tag (a tag every few seconds, "it" passing on), then hide and seek
//! (the seeker counting, giggles held in from the hiding places, two found).
//!
//! ```text
//! cargo run -p engine_audio --release --example play -- [out.wav]
//! ```
//!
//! Run from the repository root so the recordings in `assets/fetched` are found.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WorldPlugin};

/// (seconds, kind, item, actor, target): kids by index.
const MOMENTS: [(f64, &str, &str, usize, usize); 8] = [
    (0.5, "play", "tag", 0, 0),
    (4.5, "tagged", "tag", 0, 2),
    (9.0, "tagged", "tag", 2, 1),
    (12.5, "tagged", "tag", 1, 3),
    (17.0, "tagged", "tag", 3, 0),
    (22.0, "play", "hide_and_seek", 0, 0),
    (37.0, "found_you", "hide_and_seek", 0, 2),
    (42.0, "found_you", "hide_and_seek", 0, 1),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("play.wav"));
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
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let kids: Vec<Entity> = (0..4)
        .map(|_| app.world.spawn(Transform::from_xyz(0.0, 1.1, -8.0)).id())
        .collect();
    let secs = 46.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        // Running round a ground 8 m ahead, each their own way (still once hidden).
        let hiding = t > 22.0;
        for (i, k) in kids.iter().enumerate() {
            let phase = i as f64 * 1.7 + if hiding { 22.0 } else { t } * (0.35 + 0.1 * i as f64);
            let r = 2.0 + i as f64;
            let p = DVec3::new(phase.cos() * r, 1.1, -8.0 + phase.sin() * r);
            app.world.get_mut::<Transform>(*k).unwrap().translation = p;
        }
        while next < MOMENTS.len() && t >= MOMENTS[next].0 {
            let (_, kind, item, actor, target) = MOMENTS[next];
            let play = kind == "play";
            app.world.write_message(StoryEvent {
                kind: kind.into(),
                actor: (!play).then_some(kids[actor]),
                target: Some(kids[target]),
                item: item.into(),
                amount: if play { 4.0 } else { 0.0 },
                ..Default::default()
            });
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("play.") {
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
