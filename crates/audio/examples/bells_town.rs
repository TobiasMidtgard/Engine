//! The town's bells (sound only). You stand on a harbour street of a morning. The cathedral's
//! great bell (3 t, 250 m off) tolls three times; the parish church's tower bell (600 kg,
//! 110 m off) strikes four; a chapel's small bell (180 kg, 50 m off) rings three; a ship at
//! the quay (20 m off) strikes two bells; and a crier comes up the street ringing a hand bell.
//!
//! ```text
//! cargo run -p engine_audio --release --example bells_town -- [out.wav] [--before]
//! ```
//!
//! `--before` loads no bell recordings: every bell is its modelled partials alone.

use std::path::PathBuf;

use engine_audio::bells::{Bell, BellKind, RingBell, Ringing};
use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;

const SECS: f64 = 62.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("bells_town.wav"));
    let fps = 30.0;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / fps,
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    let root = if before {
        std::env::temp_dir().join("bells_town_no_recordings")
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    };
    app.insert_resource(engine_audio::recordings::Recordings::with_root(root));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let great = Bell {
        kind: BellKind::Tower,
        mass_kg: 3_000.0,
        hours: false,
    };
    // (at s, where, bell, ringing)
    let plan = [
        (
            1.0,
            DVec3::new(-150.0, 45.0, -200.0),
            great,
            Ringing::Toll(3),
        ),
        (
            16.0,
            DVec3::new(90.0, 30.0, -60.0),
            Bell::TOWER,
            Ringing::Toll(4),
        ),
        (
            30.0,
            DVec3::new(-30.0, 12.0, 40.0),
            Bell::CHAPEL,
            Ringing::Toll(3),
        ),
        (
            42.0,
            DVec3::new(15.0, 4.0, 12.0),
            Bell::SHIP,
            Ringing::Toll(2),
        ),
        (
            49.0,
            DVec3::new(8.0, 1.6, -6.0),
            Bell::HAND,
            Ringing::Alarm { secs: 4.0 },
        ),
    ];
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, SECS as f32 + 0.5)
        .expect("start recording");
    let frames = (SECS * fps) as usize;
    for f in 0..frames {
        let t = f as f64 / fps;
        for &(at, p, bell, ringing) in &plan {
            if (t - at).abs() < 0.5 / fps {
                println!("{t:5.1} s  {} kg", bell.mass_kg);
                app.world.write_message(RingBell {
                    bell: None,
                    position: p,
                    kind: Some(bell),
                    ringing,
                });
            }
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
