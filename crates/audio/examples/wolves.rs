//! Wolves (sound only): on the road at night a pack of four has been shadowing you. One howls
//! far off at 1 s. At 7 s they close in and ring you 9 m off, snarling, going round. At 12 s
//! the one behind you rushes in, drops for the lunge and bites, while the one in front feints;
//! at 19 s another goes in. At 25 s you have hurt two and they break off, yelping, for the
//! trees.
//!
//! ```text
//! cargo run -p engine_audio --release --example wolves -- [out.wav] [--before]
//! ```

use std::path::PathBuf;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest};
use engine_world::{AnimalCall, DamageEvent, DamageKind, StoryEvent, WeatherState, WorldPlugin};

/// Where wolf `k` of 4 is at `t`, round you at the origin, and whether it snarls.
fn wolf_at(k: usize, t: f64) -> (DVec3, bool) {
    let base = k as f64 * std::f64::consts::FRAC_PI_2 + 0.4;
    // Shadowing 26 m off, closing to the ring by 9 s, going round it slowly.
    let (r, ang, snarl) = if t < 7.0 {
        (26.0, base, false)
    } else if t < 25.0 {
        let close = ((t - 7.0) / 2.0).min(1.0);
        (26.0 - 17.0 * close, base + 0.12 * (t - 7.0), close > 0.6)
    } else {
        // Off for the trees.
        (9.0 + 9.0 * (t - 25.0), base + 0.12 * 18.0, false)
    };
    let mut r = r;
    let mut snarl = snarl;
    // The rushes: wolf 2 at 12 s and wolf 0 at 19 s, in from 9 m to the lunge at 2.6 m, the
    // tell, the spring, and back out; the one across from it feints to 4.5 m.
    for (who, from, feinter) in [(2usize, 12.0, 0usize), (0, 19.0, 2)] {
        let x = t - from;
        if k == who && (0.0..4.0).contains(&x) {
            r = if x < 1.2 {
                9.0 - 6.4 * x / 1.2
            } else if x < 1.8 {
                2.6
            } else if x < 2.1 {
                2.6 - 1.8 * (x - 1.8) / 0.3
            } else {
                0.8 + 8.2 * ((x - 2.1) / 1.9)
            };
            snarl = (1.2..2.1).contains(&x);
        }
        if k == feinter && (0.0..2.5).contains(&x) {
            r = 9.0 - 4.5 * (x / 0.8).min(1.0);
            snarl = true;
        }
    }
    (DVec3::new(r * ang.cos(), 0.0, r * ang.sin()), snarl)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("wolves.wav"));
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
        wolves: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    // Night: the sun well down (crickets and an owl, not birdsong).
    app.world.resource_mut::<WeatherState>().sun_direction = Vec3::new(0.0, -0.5, 0.866);
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let wolves: Vec<Entity> = (0..4)
        .map(|k| {
            app.world
                .spawn((
                    AnimationParams::default(),
                    BodyRequest::new("wolf").with_seed(k as u64),
                    Transform::from_translation(wolf_at(k, 0.0).0),
                ))
                .id()
        })
        .collect();
    let secs = 34.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        let now = |at: f64| (t - at).abs() < 0.5 / fps;
        for (k, &w) in wolves.iter().enumerate() {
            let (p, snarl) = wolf_at(k, t);
            app.world.get_mut::<Transform>(w).unwrap().translation = p;
            app.world
                .get_mut::<AnimationParams>(w)
                .unwrap()
                .set("snarl", if snarl { 1.0 } else { 0.0 });
        }
        if now(1.0) {
            app.world.write_message(AnimalCall {
                entity: wolves[1],
                position: DVec3::new(-60.0, 1.0, -90.0),
                species: "wolf".into(),
                call: "howl".into(),
                urgency: 0.3,
            });
        }
        if now(8.5) {
            app.world.write_message(StoryEvent {
                kind: "wolves_circle".into(),
                actor: Some(wolves[0]),
                target: Some(you),
                amount: 4.0,
                ..Default::default()
            });
        }
        for (who, from) in [(2usize, 12.0), (0, 19.0)] {
            if now(from) {
                app.world.write_message(AnimationTrigger {
                    entity: wolves[who],
                    name: "rush".into(),
                });
            }
            if now(from + 2.05) {
                app.world.write_message(DamageEvent {
                    target: you,
                    amount: 8.0,
                    kind: DamageKind::Pierce,
                    point: DVec3::new(0.0, 0.6, 0.0),
                    impulse: Vec3::new(0.0, 0.0, 40.0),
                    source: Some(wolves[who]),
                });
            }
        }
        if now(25.0) {
            app.world.write_message(StoryEvent {
                kind: "wolves_gone".into(),
                actor: Some(wolves[0]),
                target: Some(you),
                item: "hurt".into(),
                amount: 4.0,
                ..Default::default()
            });
        }
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("wolves.") || c.name.starts_with("melee.") {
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
