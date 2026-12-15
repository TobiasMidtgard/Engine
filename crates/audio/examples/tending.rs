//! Hurts tended and gear worn (sound only): a smithy's yard of an afternoon after a fight, you
//! beside the hero. It dresses a cut at 0.5 s and splints its leg at 4.5 s; the healer lays
//! hands on it at 10 s; it hones its sword on a whetstone at 15 s. In the next bout the sword
//! is battered at 20.5 s and snaps at 22.5 s; the smith 6 m off mends it at 25 s. Then its bow's
//! string snaps at 30 s, a mail sleeve's strap gives at 32.5 s, and at 35 s a lost hand is
//! grown back.
//!
//! ```text
//! cargo run -p engine_audio --release --example tending -- [out.wav] [--before]
//! ```
//!
//! The moments are the RPG's wound and wear story words (`wound_dressed`, `splinted`,
//! `healed`, `limb_regrown`, `gear_worn`, `gear_broke`, `repaired`) and Animation's tending
//! triggers (`splint`, `lay_hands`, `whetstone`). `--before` is as it was: the yard only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tending.wav"));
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
        tending: !before,
        town: false,
        room_crowds: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(0.3, -0.7, 0.4).normalize();
        w.wind = Vec3::new(0.4, 0.0, 0.2);
    }
    let at = |app: &mut App, p: DVec3| {
        app.world
            .spawn((AnimationParams::default(), Transform::from_translation(p)))
            .id()
    };
    let hero = at(&mut app, DVec3::new(0.8, 0.0, -1.8));
    let healer = at(&mut app, DVec3::new(0.8, 0.0, -2.6));
    let smith = at(&mut app, DVec3::new(-4.0, 0.0, -4.5));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.2, -4.0), Vec3::Y),
    ));
    let triggers: [(f64, &str, Entity); 3] = [
        (4.5, "splint", hero),
        (10.0, "lay_hands", healer),
        (15.0, "whetstone", hero),
    ];
    let stories: [(f64, &str, &str, Option<Entity>); 9] = [
        (0.5, "wound_dressed", "linen", None),
        (4.6, "splinted", "left leg", None),
        (11.9, "healed", "wounds", Some(healer)),
        (20.5, "gear_worn", "arming_sword", None),
        (22.5, "gear_broke", "arming_sword", None),
        (25.0, "repaired", "arming_sword", Some(smith)),
        (30.0, "gear_broke", "hunting_bow", None),
        (32.5, "gear_broke", "mail_sleeves", None),
        (35.0, "limb_regrown", "graft", None),
    ];
    let secs = 39.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let now = |when: f64| (t - when).abs() < 0.5 / fps;
        for (when, name, who) in triggers {
            if now(when) {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        for (when, kind, item, target) in stories {
            if now(when) {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(hero),
                    target,
                    item: item.into(),
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("tending"))
                .map(|c| (t, c.name.clone())),
        );
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    for (t, name) in &cues {
        println!("{t:6.2}s  {name}");
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
