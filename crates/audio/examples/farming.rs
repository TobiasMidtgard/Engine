//! The farming year (sound only). Harvest: you stand at the edge of a field of wheat as a band
//! of six reapers comes across it toward you with sickles, a step on together every 6 s, two
//! binders behind them tying sheaves, a stook set up every eight sheaves. At 34 s the last is
//! cut and they cheer the harvest home. `--sow`: in spring, three sowers walk their lands past
//! you casting seed.
//!
//! ```text
//! cargo run -p engine_audio --release --example farming -- [out.wav] [--before] [--sow]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::interior::{Room, RoomBox};
use engine_world::{ContactKind, GroundContact, StoryEvent, SurfaceMaterials, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let sow = args.iter().any(|a| a == "--sow");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("farming.wav"));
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
        water: false,
        moorings: false,
        frogs: false,
        farming: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.0, -20.0), Vec3::Y),
    ));
    app.world.spawn((
        Room {
            name: "town.north_field".into(),
            boxes: vec![RoomBox {
                center: Vec3::new(0.0, 1.0, -30.0),
                half_extents: Vec3::new(20.0, 2.0, 30.0),
            }],
            indoor: false,
            ..Default::default()
        },
        Transform::default(),
    ));
    // The hands: reapers abreast (or sowers on their lands), binders behind.
    let n = if sow { 3 } else { 8 };
    let hands: Vec<Entity> = (0..n)
        .map(|k| {
            app.world
                .spawn((
                    AnimationParams::default(),
                    Transform::from_xyz(-4.5 + 1.8 * k as f64, 0.0, -30.0),
                ))
                .id()
        })
        .collect();
    let dirt = app.world.resource::<SurfaceMaterials>().id("dirt");
    let mut was: Vec<DVec3> = vec![DVec3::ZERO; n];
    let mut walked = vec![0.0f64; n];
    let secs = 40.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut sheaves = 0u32;
    let mut stooks = 0.0;
    for f in 0..total {
        let t = f as f64 / fps;
        let now = |at: f64| (t - at).abs() < 0.5 / fps;
        for (k, &h) in hands.iter().enumerate() {
            let (pos, param, on) = if sow {
                // Lands 3 m apart, walked toward you and past at 0.55 m/s, each a little behind.
                let x = -4.5 + 3.0 * k as f64;
                let z = -18.0 + 0.55 * (t - 2.0 * k as f64).max(0.0);
                (
                    DVec3::new(x, 0.0, z.min(14.0)),
                    "sow",
                    t > 2.0 * k as f64 && z < 14.0,
                )
            } else {
                // The band from 26 m off, 0.4 m a cycle: cut 5.2 s, step 0.8 s.
                let cycle = (t / 6.0).floor();
                let stepping = t % 6.0 > 5.2;
                let z = -26.0
                    + 0.4 * cycle
                    + if stepping {
                        0.4 * (t % 6.0 - 5.2) / 0.8
                    } else {
                        0.0
                    };
                let done = t > 34.0;
                if k < 6 {
                    (
                        DVec3::new(-4.5 + 1.8 * k as f64, 0.0, z),
                        "reap",
                        !stepping && !done,
                    )
                } else {
                    (
                        DVec3::new(-2.0 + 4.0 * (k - 6) as f64, 0.0, z - 2.2),
                        "bind",
                        !stepping && !done,
                    )
                }
            };
            app.world.get_mut::<Transform>(h).unwrap().translation = pos;
            // Their steps on the tilled earth (the sowers walking, the band stepping on).
            let d = pos.distance(was[k]);
            was[k] = pos;
            walked[k] += if f == 0 { 0.0 } else { d };
            if walked[k] > if sow { 0.7 } else { 0.2 } {
                walked[k] = 0.0;
                app.world.write_message(GroundContact {
                    position: pos,
                    normal: Vec3::Y,
                    size: [0.1, 0.27],
                    yaw: 0.0,
                    load_kg: 70.0,
                    speed: (d * fps) as f32,
                    kind: ContactKind::Foot,
                    surface: dirt,
                    entity: Some(h),
                });
            }
            let mut p = app.world.get_mut::<AnimationParams>(h).unwrap();
            let v = if on { 1.0 } else { 0.0 };
            if p.get(param) != v {
                p.set(param, v);
            }
        }
        if !sow {
            for b in 0..2 {
                // A sheaf from each binder every 4 s or so, offset.
                let at = 1.5 + b as f64 * 1.9;
                if t < 34.0 && ((t - at) % 4.1).abs() < 0.5 / fps && t > at - 0.01 {
                    app.world.write_message(AnimationTrigger {
                        entity: hands[6 + b],
                        name: "bind".into(),
                    });
                    sheaves += 1;
                    if sheaves.is_multiple_of(8) {
                        stooks += 1.0;
                        app.world.write_message(StoryEvent {
                            kind: "stook".into(),
                            place: "town.north_field".into(),
                            amount: stooks,
                            ..Default::default()
                        });
                    }
                }
            }
            if now(34.5) {
                app.world.write_message(StoryEvent {
                    kind: "harvest_home".into(),
                    place: "town.north_field".into(),
                    amount: stooks,
                    ..Default::default()
                });
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("field.") {
                println!("{t:5.1} s  {}", c.name);
            }
        }
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop recording");
    println!("wrote {}", out.display());
}
