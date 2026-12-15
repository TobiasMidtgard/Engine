//! Tinkering (sound only): a clearing at the wood's edge of an afternoon, you by the hero.
//! It sets a spring trap 3 m ahead at 0.5 s, which a wolf steps into at 4 s; a deer crosses a
//! tripwire bell at 6.5 s; a noisemaker set at 8 s ticks and goes off at 11 s, rattling for
//! eight seconds; a clockwork decoy wound and let go at 13 s walks off across the clearing,
//! coughing, until it runs down at 23 s; a powder charge set at 22 s fizzes and blows at
//! 29 s; then the hero prises the trap open at 32 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example tinker -- [out.wav] [--before] [--alone]
//! ```
//!
//! The moments are the RPG's story words `device_set`, `device_sprung`, `bell_rang`,
//! `noisemaker`, `decoy_walked`, `decoy_down` and `freed`, and the charge's `WorldImpulse`. `--before` is
//! as it was: the clearing and the blast only. `--alone` leaves the clearing's own sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{StoryEvent, WeatherState, WorldImpulse, WorldPlugin};

/// (when, story word, actor, target, item)
type Moment = (
    f64,
    &'static str,
    Option<Entity>,
    Option<Entity>,
    &'static str,
);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tinker.wav"));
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
        tinkering: !before,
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
        w.time_of_day_h = 15.0;
        w.sun_direction = Vec3::new(0.4, -0.6, 0.3).normalize();
        w.wind = Vec3::new(0.8, 0.0, 0.3);
    }
    let spot = |app: &mut App, p: DVec3| app.world.spawn(Transform::from_translation(p)).id();
    let hero = spot(&mut app, DVec3::new(0.5, 0.0, -0.6));
    let trap = spot(&mut app, DVec3::new(0.0, 0.0, -3.0));
    let wolf = spot(&mut app, DVec3::new(0.0, 0.0, -3.0));
    let deer = spot(&mut app, DVec3::new(-6.0, 0.0, -9.0));
    let noisemaker = spot(&mut app, DVec3::new(7.0, 0.0, -10.0));
    let decoy = spot(&mut app, DVec3::new(1.5, 0.0, -2.0));
    let charge = spot(&mut app, DVec3::new(-5.0, 0.0, -8.0));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let moments: [Moment; 9] = [
        (
            0.5,
            "device_set",
            Some(hero),
            Some(trap),
            "item.spring_trap",
        ),
        (
            4.0,
            "device_sprung",
            Some(hero),
            Some(wolf),
            "item.spring_trap",
        ),
        (
            6.5,
            "bell_rang",
            Some(hero),
            Some(deer),
            "item.tripwire_bell",
        ),
        (
            8.0,
            "device_set",
            Some(hero),
            Some(noisemaker),
            "item.noisemaker",
        ),
        (
            11.0,
            "noisemaker",
            None,
            Some(noisemaker),
            "item.noisemaker",
        ),
        (
            13.0,
            "device_set",
            Some(hero),
            Some(decoy),
            "item.clockwork_decoy",
        ),
        (
            14.4,
            "decoy_walked",
            None,
            Some(decoy),
            "item.clockwork_decoy",
        ),
        (
            22.0,
            "device_set",
            Some(hero),
            Some(charge),
            "item.powder_charge",
        ),
        (32.0, "freed", Some(wolf), None, "item.spring_trap"),
    ];
    let secs = 35.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let (mut decoy_alive, mut charge_alive) = (true, true);
    for i in 0..frames {
        let t = i as f64 / fps;
        let near = |when: f64| (t - when).abs() < 0.5 / fps;
        for (when, kind, actor, target, item) in moments {
            if near(when) {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor,
                    target,
                    item: item.into(),
                    ..Default::default()
                });
            }
        }
        // The decoy walks off to the right at a stroll, and winds down.
        if decoy_alive && t > 14.4 {
            if t > 23.0 {
                app.world.despawn(decoy);
                decoy_alive = false;
                app.world.write_message(StoryEvent {
                    kind: "decoy_down".into(),
                    item: "item.clockwork_decoy".into(),
                    ..Default::default()
                });
            } else if let Some(mut tr) = app.world.get_mut::<Transform>(decoy) {
                tr.translation += DVec3::new(0.9, 0.0, -0.35) / fps;
            }
        }
        if charge_alive && near(29.0) {
            app.world.write_message(WorldImpulse {
                center: DVec3::new(-5.0, 0.3, -8.0),
                radius: 6.0,
                strength: 60.0,
                energy_j: 250_000.0,
                heat_c: 900.0,
                source: Some(hero),
            });
            app.world.despawn(charge);
            charge_alive = false;
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| !c.name.starts_with("bird") && !c.name.starts_with("foot"))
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
