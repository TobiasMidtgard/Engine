//! A funeral passing (sound only): the church's passing bell rings the tellers and tolls; the
//! bearers lift the coffin and carry it along the lane past you, the priest ahead chanting a
//! psalm; at the grave the coffin is set down, the priest prays, and it is lowered and earth
//! spaded in.
//!
//! ```text
//! cargo run -p engine_audio --release --example funeral -- [out.wav]
//! ```
//!
//! Run from the repository root so the recordings in `assets/fetched` are found.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WorldPlugin};

const DEAD: &str = "miller_aldous";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("funeral.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.world.spawn((
        Name::new("Church of St Hild"),
        Transform::from_xyz(45.0, 0.0, -60.0),
    ));
    let priest = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-22.0, 1.6, -5.0),
        ))
        .id();
    let bearers: Vec<Entity> = (0..4)
        .map(|_| {
            app.world
                .spawn((
                    AnimationParams::default(),
                    Transform::from_xyz(-26.0, 1.6, -5.0),
                ))
                .id()
        })
        .collect();
    let secs = 78.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let story = |kind: &str, actor: Option<Entity>| StoryEvent {
        kind: kind.into(),
        actor,
        item: DEAD.into(),
        place: "valley.churchyard".into(),
        ..Default::default()
    };
    for f in 0..total {
        let t = f as f64 / fps;
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        // Along the lane at a slow walk from 5 s to 46 s, past you at about 28 s.
        let s = ((t - 5.0) / 41.0).clamp(0.0, 1.0);
        let x = -26.0 + 40.0 * s;
        app.world.get_mut::<Transform>(priest).unwrap().translation =
            DVec3::new(x + 4.0, 1.6, -5.0);
        for (k, b) in bearers.iter().enumerate() {
            let off = DVec3::new(
                if k < 2 { 0.6 } else { -0.6 },
                0.0,
                if k % 2 == 0 { -0.4 } else { 0.4 },
            );
            app.world.get_mut::<Transform>(*b).unwrap().translation =
                DVec3::new(x, 1.6, -5.0) + off;
        }
        if at(0.5) {
            app.world.write_message(story("knell", Some(priest)));
        }
        for (when, name) in [(4.0, "lift"), (46.5, "set_down"), (62.0, "lower")] {
            if at(when) {
                for b in &bearers {
                    app.world.write_message(AnimationTrigger {
                        entity: *b,
                        name: name.into(),
                    });
                    let carry = if name == "lift" { 1.0 } else { 0.0 };
                    app.world
                        .get_mut::<AnimationParams>(*b)
                        .unwrap()
                        .set("carry_coffin", carry);
                }
            }
        }
        if at(5.0) {
            app.world.write_message(story("funeral", Some(priest)));
        }
        if at(48.0) {
            app.world
                .get_mut::<AnimationParams>(priest)
                .unwrap()
                .set("pray", 1.0);
        }
        if at(62.0) {
            app.world.write_message(story("buried", Some(priest)));
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("funeral.") || c.name == "bell" {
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
