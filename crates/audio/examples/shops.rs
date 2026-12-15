//! Shop fronts (sound only): a street of a morning, you standing across it. At 0.5 s the baker
//! 5 m to your left lets its shutter down and lays the loaves out; at 3 s the potter 7 m to
//! your right does the same with its pots. A buyer is served bread at 11 s and pays; another
//! buys a pot at 15 s. From 20 s the baker takes its loaves in and puts the shutter up
//! (25 s), then the potter (from 23 s, shut at 28 s).
//!
//! ```text
//! cargo run -p engine_audio --release --example shops -- [out.wav] [--before]
//! ```
//!
//! The moments are what NPC AI's shops send: triggers `open_shutter`, `lay_out`, `serve_board`,
//! `take_in` and `close_shutter` on the keeper, story events `shop_open`, `buy` and
//! `shop_shut`. `--before` is as it was: the morning only.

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
        .unwrap_or_else(|| PathBuf::from("shops.wav"));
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
        shops: !before,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 8.0;
        w.sun_direction = Vec3::new(0.6, 0.35, 0.3).normalize();
        w.wind = Vec3::new(0.4, 0.0, 0.1);
    }
    let person = |app: &mut App, at: DVec3| {
        app.world
            .spawn((AnimationParams::default(), Transform::from_translation(at)))
            .id()
    };
    let baker = person(&mut app, DVec3::new(-5.0, 0.0, -4.0));
    let potter = person(&mut app, DVec3::new(7.0, 0.0, -4.5));
    let buyer_a = person(&mut app, DVec3::new(-4.6, 0.0, -2.8));
    let buyer_b = person(&mut app, DVec3::new(6.5, 0.0, -3.2));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // (when, who, trigger)
    let triggers = [
        (0.5, baker, "open_shutter"),
        (1.9, baker, "lay_out"),
        (4.1, baker, "lay_out"),
        (6.3, baker, "lay_out"),
        (3.0, potter, "open_shutter"),
        (4.4, potter, "lay_out"),
        (6.6, potter, "lay_out"),
        (8.8, potter, "lay_out"),
        (11.0, baker, "serve_board"),
        (15.0, potter, "serve_board"),
        (20.0, baker, "take_in"),
        (22.2, baker, "take_in"),
        (25.0, baker, "close_shutter"),
        (23.0, potter, "take_in"),
        (25.2, potter, "take_in"),
        (28.0, potter, "close_shutter"),
    ];
    // (when, kind, actor, target, item)
    let stories = [
        (1.9, "shop_open", baker, None, "bread"),
        (4.4, "shop_open", potter, None, "pots"),
        (13.7, "buy", buyer_a, Some(baker), "bread"),
        (17.7, "buy", buyer_b, Some(potter), "pots"),
        (25.0, "shop_shut", baker, None, "bread"),
        (28.0, "shop_shut", potter, None, "pots"),
    ];
    let secs = 30.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        for (when, kind, actor, target, item) in stories {
            if at(when) {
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
        for (when, who, name) in triggers {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("shop") || c.name.starts_with("laundry"))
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
