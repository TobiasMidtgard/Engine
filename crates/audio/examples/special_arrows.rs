//! The RPG's special arrows (sound only), in an archery yard. At 1 s a whistling arrow flies
//! across the yard from far left, passing 5 m in front of you into a post; at 3.5 s a fire
//! arrow is loosed from beside you into a target 12 m off, where it burns until 11 s; at 6 s a
//! water arrow bursts on a lantern 12 m away; at 8 s a second whistle is sent up high over
//! the yard as a signal and comes down far behind.
//!
//! ```text
//! cargo run -p engine_audio --release --example special_arrows -- [out.wav] [--before]
//! ```
//!
//! The arrows are made and flown as the game's `archery` does (named entities moved under
//! gravity, a fire arrow's flame a child light, a water arrow gone where it bursts), with no
//! bow sounds or traces. `--before` is as it was: silence.

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::PointLight;
use engine_world::{WeatherState, WorldPlugin};

struct Shot {
    at: f64,
    name: &'static str,
    from: DVec3,
    vel: DVec3,
    /// Stops at this height or below (a post, a target), or bursts (water).
    stop_x: Option<f64>,
    burns_until: f64,
    arrow: Option<Entity>,
    flame: Option<Entity>,
    done: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("special_arrows.wav"));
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
        special_arrows: !before,
        bells: false,
        woods: false,
        nature: false,
        town: false,
        room_crowds: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = 15.0;
        w.wind = Vec3::ZERO;
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_translation(DVec3::new(0.0, 1.6, 0.0))
            .looking_at(DVec3::new(0.0, 1.5, -10.0), Vec3::Y),
    ));
    let shot = |at, name, from, vel, stop_x, burns_until| Shot {
        at,
        name,
        from,
        vel,
        stop_x,
        burns_until,
        arrow: None,
        flame: None,
        done: false,
    };
    let mut shots = [
        shot(
            1.0,
            "Whistling arrows arrow",
            DVec3::new(-45.0, 2.0, -5.0),
            DVec3::new(58.0, 3.5, 0.0),
            Some(22.0),
            0.0,
        ),
        shot(
            3.5,
            "Fire arrows arrow",
            DVec3::new(-0.8, 1.5, -0.3),
            DVec3::new(0.5, 1.2, -45.0),
            None,
            11.0,
        ),
        shot(
            6.0,
            "Water arrows arrow",
            DVec3::new(-0.8, 1.5, -0.3),
            DVec3::new(25.0, 2.0, -42.0),
            Some(7.0),
            0.0,
        ),
        shot(
            8.0,
            "Whistling arrows arrow",
            DVec3::new(1.0, 1.6, -1.0),
            DVec3::new(-8.0, 42.0, 20.0),
            None,
            0.0,
        ),
    ];
    let secs = 18.0;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 0.5)
        .expect("start recording");
    let frames = (secs * fps) as usize;
    let dt = 1.0 / fps;
    let mut cues: Vec<(f64, String)> = Vec::new();
    for i in 0..frames {
        let t = i as f64 / fps;
        for s in shots.iter_mut() {
            if s.done {
                if let Some(f) = s.flame
                    && t >= s.burns_until
                {
                    app.world.despawn(f);
                    s.flame = None;
                }
                continue;
            }
            match s.arrow {
                None if t >= s.at => {
                    let e = app
                        .world
                        .spawn((Name::new(s.name), Transform::from_translation(s.from)))
                        .id();
                    if s.name.starts_with("Fire") {
                        s.flame = Some(
                            app.world
                                .spawn((
                                    Transform::default(),
                                    PointLight {
                                        color: [1.0, 0.62, 0.3],
                                        intensity_lm: 260.0,
                                        range: 7.0,
                                        radius: 0.05,
                                    },
                                    ChildOf(e),
                                ))
                                .id(),
                        );
                    }
                    s.arrow = Some(e);
                }
                Some(e) => {
                    s.vel.y -= 9.81 * dt;
                    let p = app.world.get::<Transform>(e).unwrap().translation + s.vel * dt;
                    let into_post = s
                        .stop_x
                        .is_some_and(|x| if s.vel.x > 0.0 { p.x >= x } else { p.x <= x });
                    let landed = p.y <= 0.0 || into_post || p.z < -12.0;
                    if landed {
                        s.done = true;
                        if s.name.starts_with("Water") {
                            app.world.despawn(e);
                            continue;
                        }
                    } else {
                        app.world.get_mut::<Transform>(e).unwrap().translation = p;
                    }
                }
                _ => {}
            }
        }
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("arrow."))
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
