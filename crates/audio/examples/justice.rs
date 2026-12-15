//! Bouts and the law (sound only): a village green of an afternoon, six people standing round
//! a fighting ring 9 m off, the lockup a little further. A bout called at 0.5 s and won (the
//! opponent yields) at 6.5 s; another lost on a foul at 12 s; a man accused and locked up at
//! 17 s, let out at 20.5 s; sentences at the ring: the stocks at 24 s, a flogging at 30 s, the
//! pillory with the false wares burnt at 38 s, a fine at 44.5 s; at the shrine one purged at
//! 48 s, one who failed of it at 53 s, a slanderer's penance at 57 s; a hanging at 62 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example justice -- [out.wav] [--before]
//! ```
//!
//! The moments are the story's words (`bout_start`, `bout_over`, `accused`, `released`,
//! `punished`, `purged`, `purge_failed`, `penance`). `--before` is as it was: the green only.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{Appearance, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("justice.wav"));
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
        justice: !before,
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
        w.wind = Vec3::new(0.3, 0.0, 0.1);
    }
    let ring = DVec3::new(2.0, 0.0, -8.0);
    let at = |app: &mut App, p: DVec3| app.world.spawn(Transform::from_translation(p)).id();
    let hero = at(&mut app, ring + DVec3::new(-1.0, 0.0, 0.0));
    let opponent = at(&mut app, ring + DVec3::new(1.0, 0.0, 0.0));
    for k in 0..6 {
        let a = k as f64 * std::f64::consts::TAU / 6.0 + 0.3;
        app.world.spawn((
            Appearance::default(),
            Transform::from_translation(ring + DVec3::new(a.cos() * 4.5, 0.0, a.sin() * 4.5)),
        ));
    }
    let prisoner = at(&mut app, DVec3::new(-24.0, 0.0, -6.0));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 1.0)).looking_at(ring, Vec3::Y),
    ));
    let moments: [(f64, &str, &str, Entity); 13] = [
        (0.5, "bout_start", "bout.fists", hero),
        (6.5, "bout_over", "bout.yielded", hero),
        (12.0, "bout_over", "bout.foul_blade", opponent),
        (17.0, "accused", "theft", prisoner),
        (20.5, "released", "a clue cleared them", prisoner),
        (24.0, "punished", "theft", opponent),
        (30.0, "punished", "assault", opponent),
        (38.0, "punished", "false_wares", opponent),
        (44.5, "punished", "trespass", opponent),
        (48.0, "purged", "theft", opponent),
        (53.0, "purge_failed", "theft", opponent),
        (57.0, "penance", "thief", opponent),
        (62.0, "punished", "murder", opponent),
    ];
    let secs = 72.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    for i in 0..frames {
        let t = i as f64 / fps;
        for (when, kind, item, actor) in moments {
            if (t - when).abs() < 0.5 / fps {
                let target = if actor == hero { Some(opponent) } else { None };
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(actor),
                    target,
                    item: item.into(),
                    ..Default::default()
                });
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
