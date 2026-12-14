//! Street hawkers at your door (sound only), as the NPC AI's `hawker` drives them: the
//! milk-woman cries her milk in the morning and fills a neighbour's jug; then the pie-man
//! rings his bell, cries his pies and sells two, one to you.
//!
//! ```text
//! cargo run -p engine_audio --release --example hawkers -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::Vec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{LineKind, SpokenLine, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("hawkers.wav"));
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
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 7.0;
        w.sun_direction = Vec3::new(-0.8, 0.2, 0.3).normalize();
        w.precipitation_mm_h = 0.0;
        w.wind = Vec3::new(1.0, 0.0, 0.3);
    }
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let milkmaid = app.world.spawn(Transform::from_xyz(3.0, 0.0, -5.0)).id();
    let neighbour = app.world.spawn(Transform::from_xyz(2.5, 0.0, -3.8)).id();
    let pieman = app.world.spawn(Transform::from_xyz(-2.0, 0.0, -3.0)).id();
    let child = app.world.spawn(Transform::from_xyz(-3.0, 0.0, -2.0)).id();
    enum Do {
        Say(Entity, &'static str, &'static str),
        Story(&'static str, Entity, Option<Entity>, &'static str),
    }
    let script: Vec<(f64, Do)> = vec![
        (1.0, Do::Story("hawk", milkmaid, None, "milk")),
        (1.0, Do::Say(milkmaid, "Milkmaid", "Milk below, maids!")),
        (5.0, Do::Say(neighbour, "Neighbour", "Over here!")),
        (8.0, Do::Story("buy", neighbour, Some(milkmaid), "milk")),
        (10.8, Do::Say(milkmaid, "Milkmaid", "There you are.")),
        (14.0, Do::Story("hawk", pieman, None, "pies")),
        (15.8, Do::Say(pieman, "Pieman", "Hot pies, hot!")),
        (19.5, Do::Story("buy", you, Some(pieman), "pies")),
        (21.6, Do::Say(pieman, "Pieman", "There you are.")),
        (23.5, Do::Story("buy", child, Some(pieman), "pies")),
    ];
    let secs = 28.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        for (at, what) in &script {
            if (t - at).abs() >= 0.5 / fps {
                continue;
            }
            match *what {
                Do::Say(who, name, text) => {
                    app.world.write_message(SpokenLine {
                        speaker: Some(who),
                        speaker_name: name.into(),
                        text: text.into(),
                        kind: LineKind::Shout,
                        ..Default::default()
                    });
                }
                Do::Story(kind, actor, target, item) => {
                    app.world.write_message(StoryEvent {
                        kind: kind.into(),
                        actor: Some(actor),
                        target,
                        item: item.into(),
                        amount: 1.0,
                        ..Default::default()
                    });
                }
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
