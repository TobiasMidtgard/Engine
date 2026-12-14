//! Out of breath (sound only): the player walks, sprints ten seconds and stops to get their
//! breath back; then climbs a wall for eight seconds and rests at the top. The camera follows
//! a few steps behind. Pass `--woman` for a woman's breath.
//!
//! ```text
//! cargo run -p engine_audio --release --example winded -- [out.wav] [--woman]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{
    AppearanceRequest, ContactKind, GroundContact, LocomotionMode, LocomotionState,
    SurfaceMaterials, WeatherState, WorldPlugin,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let woman = args.iter().any(|a| a == "--woman");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("winded.wav"));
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
        woods: false,
        nature: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 16.0;
        w.sun_direction = Vec3::new(-0.5, 0.6, 0.3).normalize();
        w.precipitation_mm_h = 0.0;
        w.wind = Vec3::new(2.0, 0.0, 0.5);
    }
    let you = app
        .world
        .spawn((
            LocomotionState::default(),
            AppearanceRequest {
                sex: Some(if woman { 0.0 } else { 1.0 }),
                ..Default::default()
            },
            Transform::from_xyz(0.0, 0.0, 0.0),
        ))
        .id();
    let camera = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.8, 3.0)))
        .id();
    // (from s, what, speed m/s along -Z, climbing m/s)
    let plan: [(f64, LocomotionMode, f64, f64); 6] = [
        (0.0, LocomotionMode::Walk, 1.4, 0.0),
        (3.0, LocomotionMode::Sprint, 7.0, 0.0),
        (13.0, LocomotionMode::Idle, 0.0, 0.0),
        (30.0, LocomotionMode::Climb, 0.0, 0.6),
        (38.0, LocomotionMode::Idle, 0.0, 0.0),
        (52.0, LocomotionMode::Idle, 0.0, 0.0),
    ];
    let secs = 52.0;
    let mut at = DVec3::ZERO;
    let mut next_step = 0.0;
    let mut foot = 1.0f64;
    app.update();
    let gravel = app.world.resource::<SurfaceMaterials>().id("gravel");
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    for f in 0..(secs * fps) as usize {
        let t = f as f64 / fps;
        let &(_, mode, speed, climb) = plan.iter().rev().find(|p| p.0 <= t).unwrap();
        at += DVec3::new(0.0, climb, -speed) / fps;
        app.world.get_mut::<LocomotionState>(you).unwrap().mode = mode;
        app.world.get_mut::<Transform>(you).unwrap().translation = at;
        // Footsteps on gravel while on the move, so the breath sits in a scene.
        if speed > 0.0 && t >= next_step {
            foot = -foot;
            app.world.write_message(GroundContact {
                position: at + DVec3::new(0.12 * foot, 0.0, 0.0),
                normal: Vec3::Y,
                size: [0.1, 0.27],
                yaw: 0.0,
                load_kg: 75.0,
                speed: speed as f32,
                kind: ContactKind::Foot,
                surface: gravel,
                entity: Some(you),
            });
            next_step = t + if speed > 3.0 { 0.33 } else { 0.55 };
        }
        app.world.get_mut::<Transform>(camera).unwrap().translation =
            at + DVec3::new(0.0, 1.8, 3.0);
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("winded") {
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
