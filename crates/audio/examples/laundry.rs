//! Wash day (sound only): you stand by a cottage near the river. A neighbour kneels at the
//! water's edge 7 m off, scrubbing and sloshing the linen and beating it with a battledore;
//! farther down the river (60 m) another beats hers. At 16 s the near one comes up to her line
//! 4 m from you and pegs out three pieces; they flap there in a light breeze, then in a
//! stiffening wind from 30 s; at 38 s she takes them in again.
//!
//! ```text
//! cargo run -p engine_audio --release --example laundry -- [out.wav]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState, WorldPlugin};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("laundry.wav"));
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
        moorings: false,
        frogs: false,
        weather_ambience: false,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world.resource_mut::<WeatherState>().wind = Vec3::new(3.0, 0.0, 1.0);
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut washing = AnimationParams::default();
    washing.set("wash", 1.0);
    let near = app
        .world
        .spawn((washing.clone(), Transform::from_xyz(-3.0, 0.0, -6.5)))
        .id();
    let far = app
        .world
        .spawn((washing, Transform::from_xyz(-25.0, 0.0, -55.0)))
        .id();
    let secs = 46.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    let mut next_beat = [3.0, 1.2];
    for f in 0..total {
        let t = f as f64 / fps;
        let at = |s: f64| (t - s).abs() < 0.5 / fps;
        // Washing at the river until 15 s, beating every few seconds.
        for (k, e) in [near, far].into_iter().enumerate() {
            let until = if k == 0 { 15.0 } else { 46.0 };
            if t < until && t >= next_beat[k] {
                next_beat[k] += if k == 0 { 3.1 } else { 2.6 };
                app.world.write_message(AnimationTrigger {
                    entity: e,
                    name: "beat".into(),
                });
                app.world.write_message(StoryEvent {
                    kind: "wash".into(),
                    actor: Some(e),
                    place: "water".into(),
                    amount: 1.0,
                    ..Default::default()
                });
            }
        }
        if at(15.0) {
            app.world
                .get_mut::<AnimationParams>(near)
                .unwrap()
                .set("wash", 0.0);
        }
        // Up to the line beside the cottage.
        if (15.0..16.0).contains(&t) {
            let s = (t - 15.0) as f32;
            let p = DVec3::new(-3.0, 0.0, -6.5).lerp(DVec3::new(2.0, 0.0, -3.5), s as f64);
            app.world.get_mut::<Transform>(near).unwrap().translation = p;
        }
        for when in [16.5, 19.2, 21.9] {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: near,
                    name: "hang".into(),
                });
            }
        }
        if at(23.0) {
            app.world.write_message(StoryEvent {
                kind: "washing_out".into(),
                actor: Some(near),
                place: "cottage".into(),
                amount: 3.0,
                ..Default::default()
            });
        }
        if at(30.0) {
            app.world.resource_mut::<WeatherState>().wind = Vec3::new(10.0, 0.0, 4.0);
        }
        for when in [38.0, 39.9, 41.8] {
            if at(when) {
                app.world.write_message(AnimationTrigger {
                    entity: near,
                    name: "take_in".into(),
                });
            }
        }
        if at(43.0) {
            app.world.write_message(StoryEvent {
                kind: "washing_in".into(),
                actor: Some(near),
                place: "cottage".into(),
                amount: 3.0,
                ..Default::default()
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("laundry.") && c.name != "laundry.beat" {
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
