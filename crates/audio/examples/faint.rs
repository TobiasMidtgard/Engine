//! Going down (sound only): a quiet yard of an afternoon, you 4 m off. A wounded man by you
//! faints from loss of blood at 1 s (the RPG's `fainted`); at 5 s a woman further off is put
//! to sleep where she stands; she wakes and gets up at 10.5 s, and he comes round and gets up
//! at 13.5 s.
//!
//! ```text
//! cargo run -p engine_audio --release --example faint -- [out.wav] [--before]
//! ```
//!
//! Both drops are Animation's `collapse_back`, played when `downed` rises; the get-ups when
//! it is let go. `--before` is as it was: neither the drops nor the get-ups were heard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("faint.wav"));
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
        town: false,
        room_crowds: false,
        floored: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.0, -4.0), Vec3::Y),
    ));
    let person = |app: &mut App, p: DVec3, sex: f32| {
        app.world
            .spawn((
                Appearance {
                    sex,
                    ..Default::default()
                },
                AnimationParams::default(),
                Transform::from_translation(p),
            ))
            .id()
    };
    let him = person(&mut app, DVec3::new(1.0, 0.0, -4.0), 1.0);
    let her = person(&mut app, DVec3::new(-5.0, 0.0, -9.0), 0.0);
    let secs = 17.5;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..(secs * fps) as usize {
        let t = i as f64 / fps;
        {
            let mut w = app.world.resource_mut::<WeatherState>();
            w.time_of_day_h = 15.0;
            w.wind = Vec3::new(0.5, 0.0, 0.2);
        }
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        if at(1.0) {
            app.world.write_message(StoryEvent {
                kind: "fainted".into(),
                actor: Some(him),
                ..Default::default()
            });
        }
        let down = |from: f64, to: f64| if t >= from && t < to { 1.0 } else { 0.0 };
        app.world
            .get_mut::<AnimationParams>(him)
            .unwrap()
            .set("downed", down(1.0, 13.5));
        app.world
            .get_mut::<AnimationParams>(her)
            .unwrap()
            .set("downed", down(5.0, 10.5));
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("collapse"))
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
