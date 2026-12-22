//! The curfew bell (sound only). You stand in a street 120 m from the town's bell tower as
//! the clock comes up to nine at night: the tower strikes nine and, after a pause, tolls the
//! curfew, slow, until the ringer lets the rope go.
//!
//! ```text
//! cargo run -p engine_audio --release --example curfew -- [--before] [out.wav]
//! ```
//!
//! `--before`: the nine strikes alone, as the bells struck the hour before.

use std::path::PathBuf;

use engine_audio::bells::{Bell, RingBell, Ringing};
use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{GameClock, WorldPlugin};

const SECS: f64 = 118.0;

fn main() {
    let before = std::env::args().any(|a| a == "--before");
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("curfew.wav"));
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
    // A few seconds before nine; in real time (before: stopped, the hour rung by hand).
    let mut clock = GameClock::at(3, 21.0 - 2.0 / 3600.0);
    clock.timescale = if before { 0.0 } else { 1.0 };
    app.insert_resource(clock);
    let tower = app
        .world
        .spawn((
            Name::new("Bell tower"),
            Transform::from_xyz(80.0, 30.0, -90.0),
        ))
        .id();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, SECS as f32 + 0.5)
        .expect("start recording");
    let frames = (SECS * fps) as usize;
    for f in 0..frames {
        if before && f == (2.0 * fps) as usize {
            app.world.write_message(RingBell {
                bell: Some(tower),
                position: DVec3::new(80.0, 30.0, -90.0),
                kind: Some(Bell::TOWER),
                ringing: Ringing::Toll(9),
            });
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
