//! Landing the catch (sound only): a fishing landing of a morning, you on the quay 3 m from a
//! fisher's board. The catch is laid out at 0.5 s; buyers come down with baskets and buy at
//! 4, 9 and 13 s; between them the fisher guts fish at the board from 5 s, throwing the guts
//! aside at 7 and 11 s; sold out at 16 s, the board comes in.
//!
//! ```text
//! cargo run -p engine_audio --release --example landing -- [out.wav] [--before]
//! ```
//!
//! The moments are the NPC module's `catch.rs` story words `catch_landed`, `fish_sale` and
//! `fish_sold`, and the fisher's `toss_scrap` trigger while its `chop` param is up.
//! `--before` is as it was: the gutting and the landing only.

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
        .unwrap_or_else(|| PathBuf::from("landing.wav"));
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
        landing: !before,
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
        w.time_of_day_h = 8.5;
        w.wind = Vec3::new(1.5, 0.0, 0.5);
    }
    let fisher = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -3.0).looking_at(DVec3::new(0.0, 0.0, 0.0), Vec3::Y),
        ))
        .id();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let stories: [(f64, &str, f64); 5] = [
        (0.5, "catch_landed", 24.0),
        (4.0, "fish_sale", 23.0),
        (9.0, "fish_sale", 22.0),
        (13.0, "fish_sale", 21.0),
        (16.0, "fish_sold", 3.0),
    ];
    let secs = 19.0;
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
        let gutting = (5.0..8.8).contains(&t) || (9.8..12.8).contains(&t);
        app.world
            .get_mut::<AnimationParams>(fisher)
            .unwrap()
            .set("chop", if gutting { 1.0 } else { 0.0 });
        if near(7.0) || near(11.0) {
            app.world.write_message(AnimationTrigger {
                entity: fisher,
                name: "toss_scrap".into(),
            });
        }
        for (when, kind, amount) in stories {
            if near(when) {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    actor: Some(fisher),
                    item: "fish".into(),
                    amount,
                    ..Default::default()
                });
            }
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
