//! Fetching water at the well (sound only). Morning in the village: you stand 4 m from the
//! well as two neighbours come with their pails. The first lets the bucket down, winds it up
//! and pours it, then carries the pails home past you to her door and sets them down; the
//! second steps up and draws hers. `--dip`: at the river instead, one dips a bucket at the
//! water's edge beside you and carries it off.
//!
//! ```text
//! cargo run -p engine_audio --release --example well -- [out.wav] [--before] [--dip]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, AnimationTrigger};

/// One neighbour's morning: when they start drawing, where they stand, their door.
struct Fetch {
    who: Entity,
    from: f64,
    lip: DVec3,
    door: DVec3,
    secs: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let dip = args.iter().any(|a| a == "--dip");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("well.wav"));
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
        well: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let well = DVec3::new(0.0, 0.0, -4.0);
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(well + DVec3::Y, Vec3::Y),
    ));
    let mut fetches = Vec::new();
    let plan: Vec<(f64, DVec3, DVec3)> = if dip {
        // The water's edge 3 m to your left, the cottage behind you.
        vec![(1.0, DVec3::new(-3.0, 0.0, -1.5), DVec3::new(6.0, 0.0, 10.0))]
    } else {
        vec![
            (1.0, well + DVec3::X * 0.95, DVec3::new(-6.0, 0.0, 5.0)),
            (15.0, well + DVec3::X * 0.95, DVec3::new(8.0, 0.0, -10.0)),
        ]
    };
    for (from, lip, door) in plan {
        let face = if dip {
            lip + DVec3::new(-1.0, 0.0, 0.0)
        } else {
            well
        };
        let who = app
            .world
            .spawn((
                AnimationParams::default(),
                Transform::from_translation(lip).looking_at(face, Vec3::Y),
            ))
            .id();
        fetches.push(Fetch {
            who,
            from,
            lip,
            door,
            secs: if dip { 6.0 } else { 13.0 },
        });
    }
    let secs = if dip { 20.0 } else { 38.0 };
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        for k in &fetches {
            let local = t - k.from;
            let drawing = (0.0..k.secs).contains(&local);
            // Home at a stroll with the weight, 1.1 m/s.
            let way = k.door - k.lip;
            let walked = ((local - k.secs) * 1.1).clamp(0.0, way.length());
            let home = walked >= way.length();
            let carrying = local >= k.secs && !home;
            if local >= k.secs {
                let pos = k.lip + way.normalize() * walked;
                let mut tf = app.world.get_mut::<Transform>(k.who).unwrap();
                tf.translation = pos;
                *tf = tf.looking_at(k.door, Vec3::Y);
            }
            if (local).abs() < 0.5 / fps && !dip {
                app.world.write_message(AnimationTrigger {
                    entity: k.who,
                    name: "wind".into(),
                });
            }
            let at_door = k.secs + way.length() / 1.1;
            if (local - at_door).abs() < 0.5 / fps {
                app.world.write_message(AnimationTrigger {
                    entity: k.who,
                    name: "set_down_pails".into(),
                });
            }
            let mut p = app.world.get_mut::<AnimationParams>(k.who).unwrap();
            for (name, on) in [
                ("draw", drawing && !dip),
                ("dip", drawing && dip),
                ("carry_water", carrying),
            ] {
                let v = if on { 1.0 } else { 0.0 };
                if p.get(name) != v {
                    p.set(name, v);
                }
            }
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("well.") && c.name != "well.slosh" {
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
