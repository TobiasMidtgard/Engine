//! Torches (sound only), at night in a village lane. You hold a pitch torch in your left hand:
//! you stand (0 to 4 s), walk on down the lane and the flame flares (4 to 8 s), swing it three
//! times at a wolf (8 to 11 s), the last one into its hide, and stand again. At 12 s a watchman carrying a torch walks past
//! 3 m off. At 16 s he lights the torch in a wall bracket 4 m ahead of you and walks on; at
//! 21 s your own torch gutters and goes out. `--before`: without the torch sounds.
//!
//! ```text
//! cargo run -p engine_audio --release --example torches -- [out.wav] [--before]
//! ```
//!
//! Each flame is lit as the fire module lights one: a `PointLight` flickering with
//! `LampFlicker::torch`, its brightness the flame's vigor (0.62 still, 1.12 carried, rising in
//! 0.8 s and falling back in 3 s).

use std::path::PathBuf;

use engine_audio::{AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::{LampFlicker, PointLight};
use engine_world::WorldPlugin;

const END_S: f64 = 24.0;
/// A torch's lumens at full vigor.
const TORCH_LM: f32 = 420.0;

/// A torch's light, as the fire module keeps it.
struct Flame {
    light: Option<Entity>,
    vigor: f32,
    seed: u32,
}

impl Flame {
    /// Burn on at `at`, moving at `speed` m/s (`lit` false: it dies).
    fn step(&mut self, app: &mut App, at: DVec3, speed: f64, lit: bool, dt: f32) {
        let target = if lit {
            0.62 + 0.5 * ((speed as f32 - 0.15) / 1.5).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tau = match (lit, target > self.vigor) {
            (false, _) => 0.15,
            (true, true) => 0.8,
            (true, false) => 3.0,
        };
        self.vigor += (target - self.vigor) * (1.0 - (-dt / tau).exp());
        let light = *self.light.get_or_insert_with(|| {
            app.world
                .spawn((
                    Name::new("Lamp light"),
                    Transform::from_translation(at),
                    PointLight {
                        color: [1.0, 0.56, 0.24],
                        intensity_lm: 0.0,
                        range: TORCH_LM.sqrt() * 0.6,
                        radius: 0.08,
                    },
                    LampFlicker::torch().with_seed(self.seed),
                ))
                .id()
        });
        app.world
            .entity_mut(light)
            .insert(Transform::from_translation(at));
        if let Some(mut pl) = app.world.get_mut::<PointLight>(light) {
            pl.intensity_lm = TORCH_LM * self.vigor;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("torches.wav"));
    let fps = 60.0;
    let dt: f32 = 1.0 / 60.0;
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: f64::from(dt),
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        bells: false,
        town: false,
        nature: false,
        woods: false,
        room_crowds: false,
        torches: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    {
        let mut w = app.world.resource_mut::<engine_world::WeatherState>();
        w.time_of_day_h = 22.0;
        w.wind = Vec3::ZERO;
    }
    let me = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let mut mine = Flame {
        light: None,
        vigor: 0.62,
        seed: 1,
    };
    let mut his = Flame {
        light: None,
        vigor: 0.62,
        seed: 2,
    };
    let mut wall = Flame {
        light: None,
        vigor: 0.0,
        seed: 3,
    };
    let wolf = app.world.spawn(Transform::from_xyz(0.4, 0.0, -7.2)).id();
    let mut last_mine = DVec3::ZERO;
    let mut last_his = DVec3::ZERO;
    let mut started = false;
    for f in 0..(END_S * fps) as usize {
        let t = f as f64 / fps;
        // You: still, then walking down the lane (-z) at 1.4 m/s, then still.
        let walked = (t.clamp(4.0, 8.0) - 4.0) * 1.4;
        let body = DVec3::new(0.0, 1.7, -walked);
        app.world.entity_mut(me).insert(
            Transform::from_translation(body)
                .looking_at(body + DVec3::new(0.0, 0.0, -10.0), Vec3::Y),
        );
        // The torch in the left fist, swung three times in an arc out in front.
        let mut hand = body + DVec3::new(-0.35, -0.3, -0.25);
        for k in 0..3 {
            let s = 8.2 + k as f64 * 0.9;
            let u = ((t - s) / 0.3).clamp(0.0, 1.0);
            if u > 0.0 && u < 1.0 {
                let a = std::f64::consts::PI * u;
                hand += DVec3::new(0.7 * (1.0 - a.cos()), 0.4 * a.sin(), -0.5 * a.sin());
            }
        }
        if !started {
            last_mine = hand;
        }
        let speed = hand.distance(last_mine) / dt as f64;
        last_mine = hand;
        if t < 23.0 {
            mine.step(&mut app, hand, speed, t < 21.0, dt);
        }
        // The watchman: from 12 s walks along x 3 m to your side, stops at the bracket at 16 s
        // (4 m ahead of where you stand), lights it, and walks on.
        if t >= 11.0 {
            let x = if t < 16.0 {
                -8.0 + (t - 11.0) * 1.4
            } else if t < 17.0 {
                -1.0
            } else {
                -1.0 + (t - 17.0) * 1.4
            };
            let his_at = DVec3::new(x, 1.2, -walked - 3.5);
            if t < 11.0 + dt as f64 {
                last_his = his_at;
            }
            let v = his_at.distance(last_his) / dt as f64;
            last_his = his_at;
            his.step(&mut app, his_at, v, true, dt);
        }
        if t >= 16.3 {
            wall.step(
                &mut app,
                DVec3::new(-1.6, 2.1, -walked - 4.0),
                0.0,
                true,
                dt,
            );
        }
        if (t - 10.15).abs() < 0.5 / fps {
            app.world.write_message(engine_world::StoryEvent {
                kind: "torch_burned".into(),
                actor: Some(me),
                target: Some(wolf),
                item: "torch".into(),
                ..Default::default()
            });
        }
        started = true;
        app.update();
        if f == 0 {
            app.world
                .resource_mut::<engine_audio::Audio>()
                .start_recording(&out, END_S as f32 + 0.5)
                .expect("start recording");
        }
        let msgs = app.world.resource::<Messages<engine_audio::AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("torch.") {
                println!("{t:5.2} s  {}", c.name);
            }
        }
    }
    while app.world.resource::<engine_audio::Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
