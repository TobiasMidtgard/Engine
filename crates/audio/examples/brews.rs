//! Potions and poisons (sound only): a back lane behind an inn of an evening, you beside the
//! hero. It drinks a draught at 0.5 s and coats its blade at 4 s; it slips a drop into a
//! serving girl's cup at 8 s, and at 10 s, trying again, she sees it. At 13 s it throws a
//! sleeping draught 6 m ahead: the flask smashes and the cloud hangs till 21 s, and the guard
//! in it falls asleep at 15 s. At 23 s it pours lock acid on a door 3 m off, which eats the
//! lock through by 29 s; the guard wakes at 32 s, and at 34 s a man who drank blackroot dies.
//!
//! ```text
//! cargo run -p engine_audio --release --example brews -- [out.wav] [--before] [--alone]
//! ```
//!
//! The moments are the RPG's story words `drank`, `coated`, `slipped`, `slip_seen`,
//! `fell_asleep`, `acid`, `lock_eaten`, `woke` and `blackroot_death`, and its "… cloud" and
//! "Lock acid" entities. `--before` is as it was: the lane only. `--alone` leaves the lane's
//! own sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Appearance, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("brews.wav"));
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
        brews: !before,
        town: false,
        room_crowds: false,
        nature: !alone,
        weather_ambience: !alone,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 14.5;
        w.sun_direction = Vec3::new(0.4, -0.5, 0.3).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let at = |app: &mut App, p: DVec3| {
        app.world
            .spawn((Appearance::default(), Transform::from_translation(p)))
            .id()
    };
    let hero = at(&mut app, DVec3::new(0.6, 0.0, -0.8));
    let guard = at(&mut app, DVec3::new(-0.4, 0.0, -6.0));
    let girl = at(&mut app, DVec3::new(-1.5, 0.0, -1.5));
    let door = app.world.spawn(Transform::from_xyz(2.5, 1.0, -2.0)).id();
    let dying = at(&mut app, DVec3::new(-2.0, 0.0, -3.0));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let moments: [(f64, &str, Entity, Option<Entity>); 9] = [
        (0.5, "drank", hero, None),
        (4.0, "coated", hero, None),
        (8.0, "slipped", hero, Some(girl)),
        (10.0, "slip_seen", hero, Some(girl)),
        (15.0, "fell_asleep", guard, Some(hero)),
        (23.0, "acid", hero, Some(door)),
        (29.0, "lock_eaten", hero, Some(door)),
        (32.0, "woke", guard, None),
        (34.0, "blackroot_death", dying, None),
    ];
    let mut cloud: Option<Entity> = None;
    let mut acid: Option<Entity> = None;
    let secs = 38.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let near = |when: f64| (t - when).abs() < 0.5 / fps;
        if near(13.0) {
            cloud = Some(
                app.world
                    .spawn((
                        Name::new("sleeping draught cloud"),
                        Transform::from_xyz(-0.4, 0.0, -6.0),
                    ))
                    .id(),
            );
        }
        if near(21.0)
            && let Some(c) = cloud.take()
        {
            app.world.despawn(c);
        }
        if near(23.0) {
            acid = Some(
                app.world
                    .spawn((Name::new("Lock acid"), Transform::from_xyz(2.5, 1.0, -2.0)))
                    .id(),
            );
        }
        if near(29.0)
            && let Some(a) = acid.take()
        {
            app.world.despawn(a);
        }
        for (when, kind, actor, target) in moments {
            if (t - when).abs() < 0.5 / fps {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(actor),
                    target,
                    item: "item.brew".into(),
                    ..Default::default()
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("brews"))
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
