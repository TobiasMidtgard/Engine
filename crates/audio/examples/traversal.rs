//! A free run across a town, as heard (sound only): from the street up a wall onto the roofs,
//! a leap and a roll, a slide under a beam and a vault, a swing on a bar, the grapple out to a
//! tower and a long drop, a rope, a dash, an awning and a haystack. The listener rides 4 m
//! behind, as a third-person camera does.
//!
//! ```text
//! cargo run -p engine_audio --release --example traversal -- [out.wav] [--before]
//! ```
//!
//! The runner is a body sending what the movement module sends: its moves as animation
//! triggers, its steps (and slides' scrapes) as ground contacts, its speed as
//! `LocomotionState`. `--before` turns the traversal sounds off, as they were until now: only
//! the steps and the slides.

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
        .unwrap_or_else(|| PathBuf::from("traversal.wav"));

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
        traversal: !before,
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
        p(0.0, 5.5, Some("stone"), false, 0.0),
        p(1.5, 5.5, None, false, 0.0),
        p(2.1, 5.5, Some("stone"), false, 0.0),
        p(3.0, 2.0, None, false, 0.0),
        p(4.5, 6.0, Some("wood"), false, 0.0),
        p(6.5, 8.0, None, false, -3.0),
        p(7.6, 4.0, None, false, 0.0),
        p(8.2, 7.0, Some("wood"), false, 0.0),
        p(10.0, 6.0, None, true, 0.0),
        p(10.9, 6.0, Some("wood"), false, 0.0),
        p(11.0, 5.0, None, false, 0.0),
        p(11.6, 6.0, Some("wood"), false, 0.0),
        p(12.5, 6.0, None, false, 0.0),
        p(14.4, 6.0, Some("wood"), false, 0.0),
        p(15.0, 3.0, Some("wood"), false, 0.0),
        p(15.3, 13.0, None, false, 0.0),
        p(17.0, 6.0, None, false, -18.0),
        p(18.6, 2.0, None, false, 0.0),
        p(19.0, 6.0, Some("stone"), false, 0.0),
        p(19.6, 3.0, None, false, 0.0),
        p(21.6, 5.0, Some("stone"), false, 0.0),
        p(22.5, 14.0, None, false, 0.0),
        p(22.9, 6.0, Some("stone"), false, 0.0),
        p(23.4, 6.0, None, false, -6.0),
        p(24.6, 2.0, None, false, -4.0),
        p(25.3, 0.0, None, false, 0.0),
    ];
    let moves = [
        (1.5, "jump"),
        (2.1, "land"),
        (3.0, "wall_runup"),
        (3.5, "ledge_grab"),
        (4.0, "mantle"),
        (6.5, "leap"),
        (7.5, "hard_land"),
        (7.6, "roll"),
        (10.0, "slide"),
        (11.0, "vault"),
        (12.5, "jump"),
        (13.0, "bar_grab"),
        (13.8, "bar_release"),
        (14.4, "land"),
        (15.0, "grapple_fire"),
        (15.3, "grapple_hit"),
        (17.0, "grapple_release"),
        (18.6, "hard_land"),
        (19.6, "rope_grab"),
        (21.0, "let_go"),
        (21.6, "land"),
        (22.5, "dash"),
        (23.4, "jump"),
        (24.0, "awning_bounce"),
        (24.6, "double_jump"),
        (25.3, "hay"),
    ];
    let secs = 27.0f32;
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
