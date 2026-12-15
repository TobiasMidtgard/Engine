//! A snow day (sound only): a town square under fresh snow of a still morning, you at its edge.
//! A child rolls a snowball big across the square 4 m to your left from 0 to 6 s, then lifts
//! the middle ball on at 6.5 s and sets it down at 8.5 s, and packs the head on from 9 s to
//! 13 s. From 14 s two sides of children pelt each other, one side 1 m before you, the other
//! 7 m off: a throw every second or so, the balls bursting in the snow or smacking into
//! someone, who brushes it off.
//!
//! ```text
//! cargo run -p engine_audio --release --example snowday -- [out.wav] [--before]
//! ```
//!
//! The moves are NPC AI's snow day and Animation's snow clips: params `roll_snow` (`ball_r`)
//! and `pack_snow`, triggers `snowball`, `lift_load`, `set_down_load` and `flinch`, the
//! bursts the game draws ("snow burst") and its story word `snowball`. `--before` is as it
//! was: silence but the square.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, SurfaceLayers, WeatherState, WorldPlugin};

/// When the game lets a ball go after the throw starts, and how long it flies (s).
const RELEASE_S: f64 = 1.25;
const FLY_S: f64 = 0.7;
const BURST_S: f64 = 0.55;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("snowday.wav"));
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
        snowday: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 10.0;
        w.temperature_c = -3.0;
        w.precipitation_mm_h = 0.0;
    }
    {
        // Fresh snow 12 cm deep over the square.
        let mut s = app.world.resource_mut::<SurfaceLayers>();
        for x in -20..=20 {
            for z in -20..=20 {
                s.modify(DVec3::new(x as f64, 0.0, z as f64), |c| c.snow_m = 0.12);
            }
        }
    }
    let facing = |p: DVec3, to: DVec3| Transform::from_translation(p).looking_at(to, Vec3::Y);
    let mut body = |p: DVec3, to: DVec3| {
        app.world
            .spawn((AnimationParams::default(), facing(p, to)))
            .id()
    };
    let roller = body(DVec3::new(-4.0, 0.0, -6.0), DVec3::new(-4.0, 0.0, 0.0));
    let near: Vec<Entity> = [-2.0, 0.0, 2.0]
        .iter()
        .map(|&x| body(DVec3::new(x, 0.0, -1.0), DVec3::new(x, 0.0, -8.0)))
        .collect();
    let far: Vec<Entity> = [-2.0, 0.0, 2.0]
        .iter()
        .map(|&x| body(DVec3::new(x, 0.0, -7.0), DVec3::new(x, 0.0, 0.0)))
        .collect();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.7, 1.5))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    // The fight: (when thrown, by, at, hits).
    let mut throws: Vec<(f64, Entity, Entity, bool)> = Vec::new();
    for k in 0..12 {
        let t = 14.0 + k as f64 * 1.1;
        let (by, at) = if k % 2 == 0 {
            (far[k % 3], near[(k / 2) % 3])
        } else {
            (near[k % 3], far[(k + 1) % 3])
        };
        throws.push((t, by, at, k % 3 != 1));
    }
    let secs = 31.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let mut cues: Vec<(f64, String)> = Vec::new();
    let mut pieces: Vec<Entity> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        let on = |a: f64, b: f64| if (a..b).contains(&t) { 1.0f32 } else { 0.0 };
        // The roller pushes its ball toward you at 0.3 m/s, the ball growing.
        let z = -6.0 + 0.3 * t.min(6.0);
        if let Some(mut tr) = app.world.get_mut::<Transform>(roller) {
            tr.translation = DVec3::new(-4.0, 0.0, z);
        }
        {
            let mut p = app.world.get_mut::<AnimationParams>(roller).unwrap();
            p.set("roll_snow", on(0.0, 6.0));
            p.set("ball_r", 0.15 + 0.25 * (t.min(6.0) / 6.0) as f32);
            p.set("pack_snow", on(9.0, 13.0));
        }
        let say = |name: &str, who: Entity, app: &mut App| {
            app.world.write_message(AnimationTrigger {
                entity: who,
                name: name.into(),
            });
        };
        let at = |when: f64| (t - when).abs() < 0.5 / fps;
        if at(6.5) {
            say("lift_load", roller, &mut app);
        }
        if at(8.5) {
            say("set_down_load", roller, &mut app);
        }
        // Last frame's bursts drawn afresh, as the game does.
        for e in pieces.drain(..) {
            app.world.despawn(e);
        }
        for &(when, by, target, hits) in &throws {
            if at(when) {
                say("snowball", by, &mut app);
            }
            let landed = when + RELEASE_S + FLY_S;
            let to = app.world.get::<Transform>(target).unwrap().translation;
            let to = if hits {
                to + DVec3::Y * 1.15
            } else {
                to + DVec3::new(1.1, 0.0, 0.6)
            };
            if hits && at(landed) {
                say("flinch", target, &mut app);
                app.world.write_message(StoryEvent {
                    kind: "snowball".into(),
                    actor: Some(by),
                    target: Some(target),
                    ..Default::default()
                });
            }
            if (landed..landed + BURST_S).contains(&t) {
                let s = (t - landed) / BURST_S;
                for k in 0..7 {
                    let a = k as f64 * 0.9;
                    let d = DVec3::new(a.cos(), 0.6, a.sin());
                    let p = to + d * (0.08 + 0.4 * s) - DVec3::Y * (1.2 * s * s);
                    pieces.push(
                        app.world
                            .spawn((Name::new("snow burst"), Transform::from_translation(p)))
                            .id(),
                    );
                }
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("snow"))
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
