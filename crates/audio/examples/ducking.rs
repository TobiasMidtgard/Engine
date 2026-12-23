//! A runner ducking under beams and sticking landings (sound only): along a jetty under its
//! crossbeams, under an eave's corner, a leap at a spot on a wall top landed dead still, a
//! rope walked to a roof and stepped off onto it, another beam and another leap stuck. The
//! listener rides 4 m behind, as a third-person camera does.
//!
//! ```text
//! cargo run -p engine_audio --release --example ducking -- [out.wav] [--before]
//! ```
//!
//! The runner sends what the movement module sends: its moves as animation triggers (`duck`,
//! `land_stick`, `step_off` among them), its steps as ground contacts, its speed as
//! `LocomotionState`. `--before` is as it was: those three triggers went unheard.

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationTrigger;
use engine_world::{
    ContactKind, GroundContact, LocomotionMode, LocomotionState, SurfaceMaterials, WorldPlugin,
};

/// What the runner is doing from a time on: speed (m/s), whether its feet step (and on
/// what), whether it slides, vertical speed.
#[derive(Clone, Copy)]
struct Phase {
    from: f64,
    speed: f32,
    steps: Option<&'static str>,
    slide: bool,
    fall: f32,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ducking.wav"));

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
        weather_ambience: false,
        water: false,
        nature: false,
        woods: false,
        moorings: false,
        frogs: false,
        bells: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(-4.0, 1.8, 0.0),
        ))
        .id();
    let runner = app
        .world
        .spawn((
            LocomotionState::default(),
            Transform::from_xyz(0.0, 0.0, 0.0)
                .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
        ))
        .id();
    let p = |from, speed, steps, slide, fall| Phase {
        from,
        speed,
        steps,
        slide,
        fall,
    };
    let phases = [
        p(0.0, 5.5, Some("wood"), false, 0.0),
        p(2.0, 4.1, Some("wood"), false, 0.0),
        p(2.6, 5.5, Some("wood"), false, 0.0),
        p(4.4, 4.1, Some("stone"), false, 0.0),
        p(5.0, 5.5, Some("stone"), false, 0.0),
        p(6.5, 6.0, None, false, -2.0),
        p(7.3, 0.0, None, false, 0.0),
        p(8.4, 1.1, None, false, 0.0),
        p(12.2, 5.0, Some("wood"), false, 0.0),
        p(13.5, 3.8, Some("wood"), false, 0.0),
        p(14.0, 5.5, Some("wood"), false, 0.0),
        p(14.6, 6.0, None, false, -2.0),
        p(15.4, 0.0, None, false, 0.0),
    ];
    let mut moves = vec![
        (2.0, "duck"),
        (4.4, "duck"),
        (6.5, "leap"),
        (7.3, "land_stick"),
        (8.2, "line_land"),
        (12.2, "step_off"),
        (13.5, "duck"),
        (14.6, "leap"),
        (15.4, "land_stick"),
    ];
    for k in 0..6 {
        moves.push((8.6 + 0.6 * k as f64, "line_step"));
    }
    moves.sort_by(|a, b| a.0.total_cmp(&b.0));
    if before {
        moves.retain(|(_, m)| !matches!(*m, "duck" | "land_stick" | "step_off"));
    }
    let secs = 17.0f32;
    let total = (secs * fps as f32) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs + 1.0)
        .expect("start recording");
    let mats = app.world.resource::<SurfaceMaterials>().clone();
    let (mut x, mut stride, mut slid) = (0.0f64, 0.0f32, 0.0f32);
    let mut left = true;
    let mut done = 0;
    for f in 0..total {
        let t = f as f64 / fps;
        let dt = 1.0 / fps as f32;
        let ph = *phases.iter().rev().find(|p| t >= p.from).unwrap();
        x += (ph.speed * dt) as f64;
        while done < moves.len() && t >= moves[done].0 {
            app.world.write_message(AnimationTrigger {
                entity: runner,
                name: moves[done].1.into(),
            });
            done += 1;
        }
        let feet = DVec3::new(x, 0.0, 0.0);
        if let Some(surface) = ph.steps {
            stride += ph.speed * dt;
            let every = 0.7 + 0.11 * ph.speed;
            if stride >= every {
                stride -= every;
                left = !left;
                app.world.write_message(GroundContact {
                    position: feet + DVec3::Z * if left { 0.12 } else { -0.12 },
                    normal: Vec3::Y,
                    size: [0.11, 0.28],
                    yaw: 0.0,
                    load_kg: 75.0,
                    speed: ph.speed,
                    kind: ContactKind::Foot,
                    surface: mats.id(surface),
                    entity: Some(runner),
                });
            }
        }
        if ph.slide {
            slid += ph.speed * dt;
            if slid >= 0.4 {
                slid -= 0.4;
                app.world.write_message(GroundContact {
                    position: feet,
                    normal: Vec3::Y,
                    size: [0.4, 0.9],
                    yaw: 0.0,
                    load_kg: 75.0,
                    speed: ph.speed,
                    kind: ContactKind::Body,
                    surface: mats.id("wood"),
                    entity: Some(runner),
                });
            }
        }
        let mode = match (ph.steps, ph.slide) {
            (_, true) => LocomotionMode::Slide,
            (Some(_), _) => LocomotionMode::Run,
            _ => LocomotionMode::Air,
        };
        *app.world.get_mut::<LocomotionState>(runner).unwrap() = LocomotionState {
            mode,
            velocity: Vec3::new(ph.speed, ph.fall, 0.0),
            grounded: ph.steps.is_some(),
            ..Default::default()
        };
        app.world.get_mut::<Transform>(runner).unwrap().translation = feet;
        app.world.get_mut::<Transform>(ears).unwrap().translation =
            feet + DVec3::new(-4.0, 1.8, 0.0);
        app.update();
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("move") {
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
