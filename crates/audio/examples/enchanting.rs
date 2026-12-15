//! Enchanting (sound only): the RPG hero at an enchanting table of a morning, a training dummy
//! 11 m off. An enchantment bound at 0.5 s; a piece unmade at 5 s (its enchantment learned at
//! 5.6 s); a wand recharged at 9 s; a curse lifted at 13 s; a scroll of Ember edge read at
//! the dummy at 17 s; wands of Frostbite at 20 s and Arc at 23 s; an ember-edged blade
//! striking it at 26 and 27.2 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example enchanting -- [out.wav] [--before]
//! ```
//!
//! The moments are the RPG's story words (`enchanted`, `unmade`, `enchantment_learned`,
//! `recharged`, `curse_lifted`, `scroll_read`, `wand_used`) and its `DamageEvent`s.
//! `--before` is as it was: the morning only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{DamageEvent, DamageKind, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("enchanting.wav"));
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
        enchanting: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 9.5;
        w.sun_direction = Vec3::new(0.3, -0.6, 0.4).normalize();
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let hero = app
        .world
        .spawn(Transform::from_translation(DVec3::new(0.0, 0.0, -2.5)))
        .id();
    let dummy = app
        .world
        .spawn(Transform::from_translation(DVec3::new(6.0, 0.0, -9.0)))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 1.0))
            .looking_at(DVec3::new(0.0, 1.2, -2.5), Vec3::Y),
    ));
    // (when, story word, item, place, damage kinds at the dummy this frame and the next)
    type Moment = (
        f64,
        &'static str,
        &'static str,
        &'static str,
        &'static [DamageKind],
    );
    let moments: [Moment; 10] = [
        (0.5, "enchanted", "iron_sword", "ember_edge", &[]),
        (5.0, "unmade", "old_ring", "glow", &[]),
        (5.6, "enchantment_learned", "old_ring", "glow", &[]),
        (9.0, "recharged", "wand", "soul_gem", &[]),
        (13.0, "curse_lifted", "grey_amulet", "priest", &[]),
        (
            17.0,
            "scroll_read",
            "scroll",
            "ember_edge",
            &[DamageKind::Fire],
        ),
        (20.0, "wand_used", "wand", "frostbite", &[DamageKind::Cold]),
        (23.0, "wand_used", "wand", "arc", &[DamageKind::Magic]),
        (26.0, "", "", "", &[DamageKind::Slash, DamageKind::Fire]),
        (27.2, "", "", "", &[DamageKind::Slash, DamageKind::Fire]),
    ];
    let secs = 30.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let hurt = |app: &mut App, kind: DamageKind| {
        app.world.write_message(DamageEvent {
            target: dummy,
            amount: 10.0,
            kind,
            point: DVec3::new(6.0, 1.0, -9.0),
            impulse: Vec3::ZERO,
            source: Some(hero),
        });
    };
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, kind, item, place, damage) in moments {
            if (t - when).abs() < 0.5 / fps {
                // A blade's blow lands a frame before what its enchantment adds.
                if damage.first() == Some(&DamageKind::Slash) {
                    hurt(&mut app, DamageKind::Slash);
                } else {
                    for k in damage {
                        hurt(&mut app, *k);
                    }
                }
                if !kind.is_empty() {
                    app.world.write_message(StoryEvent {
                        kind: kind.into(),
                        actor: Some(hero),
                        item: item.into(),
                        place: place.into(),
                        ..Default::default()
                    });
                }
            }
            if (t - when - 1.0 / fps).abs() < 0.5 / fps
                && damage.first() == Some(&DamageKind::Slash)
            {
                for k in &damage[1..] {
                    hurt(&mut app, *k);
                }
            }
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!(
        "wrote {}{}",
        out.display(),
        if before { " (before)" } else { "" }
    );
}
