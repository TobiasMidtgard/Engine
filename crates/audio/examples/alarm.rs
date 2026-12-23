//! Alarms (sound only): a bandit camp's lookout 25 m off raises the gang (a shout, the horn,
//! the gang answering), an ambusher springs out of the brush beside you, the leader throws
//! down her sword and kneels, then snatches it up and fights on; last, a hue and cry is taken
//! up in a street; and at 26 s a village guard who has found a body 40 m off blows the horn
//! from his belt (the RPG's `alarm_raised`, item `horn`).
//!
//! ```text
//! cargo run -p engine_audio --release --example alarm -- [out.wav]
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
        .unwrap_or_else(|| PathBuf::from("alarm.wav"));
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
        music_library: String::new(),
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let lookout = app.world.spawn(Transform::from_xyz(-15.0, 3.0, -20.0)).id();
    let ambusher = app.world.spawn(Transform::from_xyz(4.0, 1.2, -3.0)).id();
    let leader = app.world.spawn(Transform::from_xyz(-2.0, 1.2, -6.0)).id();
    let witness = app.world.spawn(Transform::from_xyz(10.0, 1.6, -14.0)).id();
    let guard = app.world.spawn(Transform::from_xyz(25.0, 1.0, -30.0)).id();
    let moments = [
        (0.5, "raise", lookout, ""),
        (10.0, "ambush", ambusher, ""),
        (13.5, "surrender", leader, ""),
        (17.0, "fight_on", leader, ""),
        (21.0, "hue", witness, ""),
        (26.0, "alarm_raised", guard, "horn"),
    ];
    let secs = 30.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        while next < moments.len() && t >= moments[next].0 {
            let (_, kind, who, item) = moments[next];
            let hue = kind == "hue";
            app.world.write_message(StoryEvent {
                kind: kind.into(),
                actor: (!hue).then_some(who),
                target: hue.then_some(who),
                place: "burnt_mill".into(),
                item: item.into(),
                ..Default::default()
            });
            next += 1;
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("alarm.") {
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
