//! Voices in a fight (sound only): a sparring yard of an afternoon, a swordsman and a
//! swordswoman trading blows 3 m in front of you. Light and heavy strikes go in, some land and
//! some are taken on the guard; at 12 s the woman's heavy blow kills him.
//!
//! ```text
//! cargo run -p engine_audio --release --example fight_voices -- [out.wav] [--before] [--alone]
//! ```
//!
//! The fighters' [`AttackWindow`]s go from wind-up to active to recovery as the animation
//! module plays a strike; a blow that lands is a [`DamageEvent`] and a [`BodyHit`], one
//! taken on a guard a [`BodyHit`] with `blocked_by`, and the killing blow a [`Died`] too. The
//! blows themselves are the combat sounds already there. `--before` is as it was: the blows
//! without the voices. `--alone` leaves the yard's own sounds out.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    Appearance, Approach, AttackPhase, AttackWindow, BodyHit, BodyZone, DamageEvent, DamageKind,
    Died, ItemClass, Loadout, WeatherState, WorldPlugin,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let alone = args.iter().any(|a| a == "--alone");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fight_voices.wav"));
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
        fight_voices: !before,
        floored: false,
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
        w.time_of_day_h = 15.5;
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let fighter = |app: &mut App, p: DVec3, sex: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                Loadout {
                    main: ItemClass::OneHandedBlade,
                    ..Default::default()
                },
                AttackWindow::default(),
                Transform::from_translation(p),
            ))
            .id()
    };
    let man = fighter(&mut app, DVec3::new(-0.7, 0.0, -3.0), 1.0);
    let woman = fighter(&mut app, DVec3::new(0.7, 0.0, -3.0), 0.0);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    // (start, striker, heavy, damage: 0 = taken on the guard, kills)
    let strikes: [(f64, bool, bool, f32, bool); 9] = [
        (1.0, true, false, 8.0, false),
        (2.4, false, false, 0.0, false),
        (3.6, true, true, 24.0, false),
        (5.4, false, true, 28.0, false),
        (7.0, true, false, 6.0, false),
        (8.2, false, false, 10.0, false),
        (9.4, true, true, 0.0, false),
        (10.6, false, false, 0.0, false),
        (12.0, false, true, 40.0, true),
    ];
    let secs = 16.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let near = |t: f64, when: f64| (t - when).abs() < 0.5 / fps;
    for i in 0..frames {
        let t = i as f64 / fps;
        for (start, by_man, heavy, damage, kills) in strikes {
            let (who, other) = if by_man { (man, woman) } else { (woman, man) };
            let windup = if heavy { 0.5 } else { 0.3 };
            let phase = if near(t, start) {
                Some(Some(AttackPhase::Windup))
            } else if near(t, start + windup) {
                Some(Some(AttackPhase::Active))
            } else if near(t, start + windup + 0.2) {
                Some(Some(AttackPhase::Recovery))
            } else if near(t, start + windup + 0.6) {
                Some(None)
            } else {
                None
            };
            if let Some(phase) = phase
                && let Some(mut w) = app.world.get_mut::<AttackWindow>(who)
            {
                w.phase = phase;
                w.name = if heavy {
                    "attack_heavy"
                } else {
                    "attack_light"
                }
                .into();
            }
            if near(t, start + windup + 0.1) {
                let point = app
                    .world
                    .get::<Transform>(other)
                    .map_or(DVec3::ZERO, |t| t.translation)
                    + DVec3::Y * 1.2;
                app.world.write_message(BodyHit {
                    target: other,
                    attacker: Some(who),
                    zone: BodyZone::Chest,
                    approach: Approach::Front,
                    bone: None,
                    point: Vec3::new(0.0, 1.2, 0.0),
                    kind: DamageKind::Slash,
                    energy_j: if heavy { 120.0 } else { 50.0 },
                    cut_quality: 0.5,
                    blocked_by: (damage <= 0.0).then_some(other),
                });
                if damage > 0.0 {
                    app.world.write_message(DamageEvent {
                        target: other,
                        amount: damage,
                        kind: DamageKind::Slash,
                        point,
                        impulse: Vec3::new(0.0, 0.0, -20.0),
                        source: Some(who),
                    });
                }
                if kills {
                    app.world.write_message(Died {
                        entity: other,
                        killer: Some(who),
                        cause: DamageKind::Slash,
                        point,
                    });
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| !c.name.starts_with("foot") && !c.name.starts_with("gear"))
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
