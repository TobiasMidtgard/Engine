//! Villagers talking (sound only): an evening street. Two women sit out by their doors on
//! stools; at 2 s a neighbour carries hers over from across the way, sets it down and sits,
//! and the three talk by turns. You walk slowly up the street from 12 m off, past them, and on
//! past two men stopped to talk at the corner.
//!
//! ```text
//! cargo run -p engine_audio --release --example talk -- [out.wav] [--before]
//! ```
//!
//! The turns are the NPCs' `talk_gesture` param (one at a time, 3 to 6.5 s, now and then a
//! pause), sitting is `sit` and a carried stool `carry_stool`; `--before` turns talk off, as
//! it was until now: they only moved their hands.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{
    Appearance, ContactKind, GroundContact, SurfaceMaterials, WeatherState, WorldPlugin,
};

struct Villager {
    name: &'static str,
    sex: f32,
    age: f32,
    at: DVec3,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("talk.wav"));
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
        talk: !before,
        bells: false,
        woods: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 19.8;
        w.sun_direction = Vec3::new(-0.8, 0.08, 0.3).normalize();
        w.wind = Vec3::new(0.8, 0.0, 0.3);
    }
    let cast = [
        Villager {
            name: "Agnes Thatcher",
            sex: 0.0,
            age: 58.0,
            at: DVec3::new(-2.2, 0.0, -4.0),
        },
        Villager {
            name: "Joan Cooper",
            sex: 0.0,
            age: 34.0,
            at: DVec3::new(-2.2, 0.0, -5.4),
        },
        Villager {
            name: "Maud Fletcher",
            sex: 0.0,
            age: 45.0,
            at: DVec3::new(3.0, 0.0, -4.6),
        },
        Villager {
            name: "Walter Reeve",
            sex: 1.0,
            age: 50.0,
            at: DVec3::new(1.6, 0.0, -22.0),
        },
        Villager {
            name: "Hugh Miller",
            sex: 1.0,
            age: 27.0,
            at: DVec3::new(2.6, 0.0, -22.6),
        },
    ];
    let people: Vec<Entity> = cast
        .iter()
        .map(|v| {
            app.world
                .spawn((
                    Name::new(v.name),
                    Appearance {
                        sex: v.sex,
                        age: v.age,
                        ..Default::default()
                    },
                    AnimationParams::default(),
                    Transform::from_translation(v.at),
                ))
                .id()
        })
        .collect();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 8.0)))
        .id();
    let secs = 34.0;
    app.update();
    let rock = app.world.resource::<SurfaceMaterials>().id("rock");
    // Agnes and Joan sit from the start; Maud carries her stool over from 0.5 s to 2 s
    // (from x 3 across to beside Agnes), sets it down and sits.
    for &k in &[0usize, 1] {
        app.world
            .get_mut::<AnimationParams>(people[k])
            .unwrap()
            .set("sit", 1.0);
    }
    app.world
        .get_mut::<AnimationParams>(people[2])
        .unwrap()
        .set("carry_stool", 1.0);
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    // Turns: (group, from s, until s, who in the group).
    let mut turns: Vec<(usize, f64, f64, usize)> = Vec::new();
    for (group, start, members) in [(0usize, 3.0, 3usize), (1, 1.0, 2)] {
        let mut t = start;
        let mut k = 0usize;
        let mut n = 0u32;
        while t < secs {
            n += 1;
            let len = 3.0 + ((n * 2654435761) % 350) as f64 / 100.0;
            turns.push((group, t, t + len, k));
            // Now and then nobody talks for a moment.
            t += len + if n.is_multiple_of(4) { 1.4 } else { 0.25 };
            k = (k + 1 + (n as usize % 2) * (members - 2).min(1)) % members;
        }
    }
    let members: [Vec<usize>; 2] = [vec![0, 1, 2], vec![3, 4]];
    let mut z = 8.0;
    let mut next_step = 0.0;
    let mut foot = 1.0;
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        // Maud crosses with her stool, sets it down and sits.
        if (0.5..2.0).contains(&t) {
            let x = 3.0 - (t - 0.5) / 1.5 * 4.6;
            app.world
                .get_mut::<Transform>(people[2])
                .unwrap()
                .translation = DVec3::new(x, 0.0, -4.6);
        }
        if (2.0..2.0 + 1.0 / fps).contains(&t) {
            app.world
                .get_mut::<AnimationParams>(people[2])
                .unwrap()
                .set("carry_stool", 0.0);
        }
        if (2.6..2.6 + 1.0 / fps).contains(&t) {
            app.world
                .get_mut::<AnimationParams>(people[2])
                .unwrap()
                .set("sit", 1.0);
        }
        // You stroll up the street.
        let speed = if (1.0..32.0).contains(&t) { 1.0 } else { 0.0 };
        z -= speed / fps;
        app.world.get_mut::<Transform>(ears).unwrap().translation = DVec3::new(0.4, 1.7, z);
        if speed > 0.0 && t >= next_step {
            foot = -foot;
            app.world.write_message(GroundContact {
                position: DVec3::new(0.4 + 0.12 * foot, 0.0, z),
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: 0.0,
                load_kg: 70.0,
                speed: speed as f32,
                kind: ContactKind::Foot,
                surface: rock,
                entity: None,
            });
            next_step = t + 0.62;
        }
        for (g, group) in members.iter().enumerate() {
            for (k, &who) in group.iter().enumerate() {
                let on = turns
                    .iter()
                    .any(|&(tg, a, b, tk)| tg == g && tk == k && (a..b).contains(&t));
                app.world
                    .get_mut::<AnimationParams>(people[who])
                    .unwrap()
                    .set("talk_gesture", if on { 1.0 } else { 0.0 });
            }
        }
        app.update();
        if std::env::var("ALL").is_ok() {
            let msgs = app.world.resource::<Messages<AudioCue>>();
            for c in msgs.iter_current_update_messages() {
                if !c.name.starts_with("footstep") {
                    println!("{t:5.1} s  {}", c.name);
                }
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
