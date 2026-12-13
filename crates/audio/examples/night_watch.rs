//! The night watch (sound only). Half past ten at night in a lane: a watchman comes up the lane
//! toward you with his lantern swinging, calls ten o'clock at 4 s (his bell follows the call;
//! the call itself is his bark, not played here), stops before you and grounds his staff to
//! ask who goes there at 10 s, then walks on. At 17 s a noise wakes the cottager 6 m to your
//! right: the bed creaks, a light is struck, and at the door the bolt is drawn and it opens; it
//! looks out, then shuts and bolts it again. `--before`: without the night watch's sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example night_watch -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, StoryEvent, WeatherState, WorldPlugin};

/// Where along a walk of `way` (points, at 1.3 m/s) one is `t` s after starting it.
fn along(way: &[DVec3], t: f64) -> DVec3 {
    let mut left = t.max(0.0) * 1.3;
    for w in way.windows(2) {
        let leg = w[0].distance(w[1]);
        if left <= leg {
            return w[0] + (w[1] - w[0]) * (left / leg.max(1e-6));
        }
        left -= leg;
    }
    *way.last().unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("night_watch.wav"));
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
        bells: false,
        night_watch: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if let Some(mut c) = app.world.get_resource_mut::<GameClock>() {
        c.set_hour(22.5);
    }
    if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
        // Night: the owls and crickets, not the birds.
        w.time_of_day_h = 22.5;
        w.sun_direction = Vec3::new(1.0, -0.4, 0.2).normalize();
    }
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(DVec3::new(0.0, 1.7, -10.0), Vec3::Y),
    ));
    // The watchman's way: up the lane to you, a stop, then on past.
    let up = [DVec3::new(-12.0, 0.0, -9.0), DVec3::new(-1.5, 0.0, -2.0)];
    let on = [DVec3::new(-1.5, 0.0, -2.0), DVec3::new(9.0, 0.0, -12.0)];
    let watchman = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_translation(up[0]),
        ))
        .id();
    // The cottager: its bed, its door.
    let bed = DVec3::new(7.5, 0.0, 2.5);
    let door = DVec3::new(6.0, 0.0, 0.3);
    let cottager = app
        .world
        .spawn((AnimationParams::default(), Transform::from_translation(bed)))
        .id();
    let secs = 34.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut was = up[0];
    for f in 0..total {
        let t = f as f64 / fps;
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        // The watchman.
        let here = if t < 10.0 {
            along(&up, t)
        } else if t < 12.5 {
            up[1]
        } else {
            along(&on, t - 12.5)
        };
        {
            let mut tf = app.world.get_mut::<Transform>(watchman).unwrap();
            tf.translation = here;
            if here.distance(was) > 1e-4 {
                let ahead = here + (here - was).normalize();
                *tf = tf.looking_at(ahead, Vec3::Y);
            }
        }
        was = here;
        let mut p = app.world.get_mut::<AnimationParams>(watchman).unwrap();
        if p.get("lantern") != 1.0 {
            p.set("lantern", 1.0);
        }
        if at(4.0) {
            app.world.write_message(StoryEvent {
                kind: "hour".into(),
                target: Some(watchman),
                amount: 22.0,
                ..Default::default()
            });
        }
        if at(10.0) {
            app.world.write_message(StoryEvent {
                kind: "challenge".into(),
                actor: None,
                target: Some(watchman),
                ..Default::default()
            });
        }
        // The cottager: woken at 17 s, to the door from 20 s, back to bed at 30 s.
        if at(17.0) {
            app.world.write_message(StoryEvent {
                kind: "roused".into(),
                target: Some(cottager),
                place: "cottage".into(),
                ..Default::default()
            });
        }
        let c = if t < 20.0 {
            bed
        } else if t < 30.0 {
            along(&[bed, door], t - 20.0)
        } else {
            along(&[door, bed], t - 30.0)
        };
        app.world
            .get_mut::<Transform>(cottager)
            .unwrap()
            .translation = c;
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("watch.") {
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
