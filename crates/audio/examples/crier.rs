//! The town crier (sound only): mid-morning at the market cross, you 9 m off with the crowd.
//! At 1 s the crier swings the handbell, at 6 s stops and cries "Oyez!", unrolls the paper
//! and reads three pieces of news, 7 s each, the crowd round answering each; then "God save
//! the King!" and the paper is rolled up. The market's bustle is further off behind.
//!
//! ```text
//! cargo run -p engine_audio --release --example crier -- [out.wav] [--before] [--other]
//! ```
//!
//! `--other` reads a burial, one wanted and wolves on the road instead of a theft, one put in
//! the stocks and a wedding.

use std::path::PathBuf;

use engine_audio::crowd::Crowd;
use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{LineKind, SpokenLine, StoryEvent, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let other = args.iter().any(|a| a == "--other");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("crier.wav"));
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
        crier: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(9.0, 1.7, 1.5).looking_at(DVec3::ZERO, Vec3::Y),
    ));
    // The crier at the cross, facing the crowd (and you among them).
    let crier = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, 0.0).looking_at(DVec3::new(9.0, 0.0, 0.0), Vec3::Y),
        ))
        .id();
    // The market behind you.
    app.world.spawn((
        Crowd {
            people: 10,
            half_extents: Vec3::new(10.0, 2.0, 8.0),
            gain_db: -6.0,
            ..Default::default()
        },
        Transform::from_xyz(32.0, 0.0, 10.0),
    ));
    let news: [(&str, &str); 3] = if other {
        [
            (
                "burial:npc.miller",
                "Laid to rest yesterday, Hal Brook the miller. Pray for his soul!",
            ),
            (
                "wanted:npc.rook",
                "Wanted, for robbery on the king's road, one Jack Rook! Ten silver for him!",
            ),
            (
                "wolves:hurt",
                "Wolves on the north road! Travel in company, and not after dark!",
            ),
        ]
    } else {
        [
            (
                "theft:purse",
                "Stolen from the baker's stall, a purse of silver! Seen it? Tell the watch!",
            ),
            (
                "stocks:theft",
                "Put in the stocks till sundown, one Wat Hobb, for stealing of bread!",
            ),
            (
                "wedding:npc.ann npc.tom",
                "Wed this morning at Saint Anne's, Ann Cole and Tom Reeve! God bless them!",
            ),
        ]
    };
    let say = |app: &mut App, text: &str| {
        app.world.write_message(SpokenLine {
            speaker: Some(crier),
            speaker_name: "Crier".into(),
            text: text.into(),
            kind: LineKind::Shout,
            ..Default::default()
        });
    };
    let secs = 40.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let now = |at: f64| (t - at).abs() < 0.5 / fps;
        let bell = (1.0..6.0).contains(&t);
        app.world
            .get_mut::<AnimationParams>(crier)
            .unwrap()
            .set("bell", if bell { 1.0 } else { 0.0 });
        if now(6.4) {
            say(&mut app, "Oyez! Oyez! Oyez!");
        }
        if now(10.2) {
            app.world.write_message(AnimationTrigger {
                entity: crier,
                name: "unroll".into(),
            });
        }
        for (k, (item, text)) in news.iter().enumerate() {
            if now(11.0 + 7.0 * k as f64) {
                say(&mut app, text);
                app.world.write_message(StoryEvent {
                    kind: "proclaim".into(),
                    actor: Some(crier),
                    item: (*item).into(),
                    amount: 7.0,
                    ..Default::default()
                });
            }
        }
        if now(32.2) {
            say(&mut app, "God save the King!");
        }
        if now(35.2) {
            app.world.write_message(AnimationTrigger {
                entity: crier,
                name: "roll_up".into(),
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("crier.") {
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
