//! A wedding (sound only): before the church door 14 m off a ring is given, the vows made,
//! and the bells ring out in a peal (rounds, then plain hunting); the guests cheer; the couple
//! walk out past you between two rows throwing grain; later, the toast on the green.
//!
//! ```text
//! cargo run -p engine_audio --release --example wedding -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("wedding.wav"));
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
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(2.5, 1.7, -6.0),
    ));
    app.world.spawn((
        Name::new("Church of St Hild"),
        Transform::from_xyz(-4.0, 0.0, -24.0),
    ));
    let bride = app.world.spawn(Transform::from_xyz(-1.0, 1.6, -14.0)).id();
    let groom = app.world.spawn(Transform::from_xyz(0.0, 1.7, -14.0)).id();
    let guests: Vec<Entity> = (0..8)
        .map(|k| {
            let side = if k % 2 == 0 { -2.0 } else { 2.0 };
            app.world
                .spawn(Transform::from_xyz(side, 1.6, -12.0 + (k / 2) as f64 * 2.5))
                .id()
        })
        .collect();
    let secs = 44.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let story = |kind: &str, actor: Entity, target: Entity| StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target: Some(target),
        item: "grain".into(),
        ..Default::default()
    };
    let mut next_throw = 12.0;
    let mut k = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        // Out through the rows and past you, 12 s to 26 s.
        let s = ((t - 12.0) / 14.0).clamp(0.0, 1.0);
        let z = -14.0 + 20.0 * s;
        app.world.get_mut::<Transform>(bride).unwrap().translation = DVec3::new(-0.4, 1.6, z);
        app.world.get_mut::<Transform>(groom).unwrap().translation = DVec3::new(0.4, 1.7, z);
        if at(4.0) {
            app.world.write_message(AnimationTrigger {
                entity: groom,
                name: "give_ring".into(),
            });
        }
        if at(4.2) {
            app.world.write_message(story("wedded", groom, bride));
        }
        for (when, name) in [(6.0, "cheer"), (34.0, "toast")] {
            if at(when) {
                for g in &guests {
                    app.world.write_message(AnimationTrigger {
                        entity: *g,
                        name: name.into(),
                    });
                }
            }
        }
        if t >= next_throw && t < 22.0 {
            next_throw += 0.45;
            let g = guests[k % guests.len()];
            let to = if k % 2 == 0 { bride } else { groom };
            app.world.write_message(story("shower", g, to));
            k += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("wedding.") && c.name != "wedding.grain" {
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
