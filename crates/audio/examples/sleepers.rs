//! Sleepers heard through the walls (sound only). Past midnight you walk down a village lane,
//! 1.2 m/s, past three cottages on your right; in each someone is abed (animation param
//! `sleep`), behind the cottage fronts 2.5 m from you: a heavy snorer, a light one and one
//! breathing slowly. `--before`: without the sleepers' sounds. `--open`: no walls (the
//! cottages' fronts don't muffle them).
//!
//! ```text
//! cargo run -p engine_audio --release --example sleepers -- [out.wav] [--before] [--open]
//! ```

use std::path::PathBuf;
use std::sync::Arc;

use engine_audio::sleepers::Sleep;
use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::animation::AnimationParams;
use engine_world::physics::{ColliderShape, Hit, PhysicsQueries, PhysicsQuery, QueryFilter};
use engine_world::{SurfaceId, WeatherState, WorldPlugin};

/// The cottages' fronts: a wall along the lane at `x` = 2.5 m.
struct Fronts;

impl PhysicsQuery for Fronts {
    fn raycast(&self, origin: DVec3, dir: Vec3, max_distance: f32, _: &QueryFilter) -> Option<Hit> {
        if dir.x.abs() < 1e-6 {
            return None;
        }
        let t = ((2.5 - origin.x) / dir.x as f64) as f32;
        (t > 0.0 && t <= max_distance).then(|| Hit {
            entity: Entity::PLACEHOLDER,
            point: origin + (dir * t).as_dvec3(),
            normal: Vec3::NEG_X,
            distance: t,
            surface: SurfaceId(12),
        })
    }
    fn shapecast(
        &self,
        _: &ColliderShape,
        _: DVec3,
        _: Quat,
        _: Vec3,
        _: f32,
        _: &QueryFilter,
    ) -> Option<Hit> {
        None
    }
    fn overlap(&self, _: &ColliderShape, _: DVec3, _: Quat, _: &QueryFilter, _: &mut Vec<Entity>) {}
    fn closest_point(&self, _: DVec3, _: f32, _: &QueryFilter) -> Option<Hit> {
        None
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let before = args.iter().any(|a| a == "--before");
    let open = args.iter().any(|a| a == "--open");
    let out = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("sleepers.wav"));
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
        sleepers: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    if !open {
        app.insert_resource(PhysicsQueries(Arc::new(Fronts)));
    }
    if let Some(mut w) = app.world.get_resource_mut::<WeatherState>() {
        // A cool night after midnight: the crickets few, an owl now and then.
        w.time_of_day_h = 1.0;
        w.sun_direction = Vec3::new(1.0, -0.6, 0.2).normalize();
        w.temperature_c = 9.0;
    }
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(0.0, 1.7, -18.0),
        ))
        .id();
    // A heavy snorer, a light one, one breathing, each in a cottage on the right.
    for (k, style) in [Sleep::Deep, Sleep::Light, Sleep::Breathing]
        .into_iter()
        .enumerate()
    {
        let mut p = AnimationParams::default();
        p.set("sleep", 1.0);
        let e = app
            .world
            .spawn((p, Transform::from_xyz(4.5, 0.6, -10.0 + k as f64 * 10.0)))
            .id();
        // Find the entity id whose style is the one wanted: respawn until it is.
        let mut e = e;
        while Sleep::of(e.to_bits()) != style {
            let p = app.world.get::<AnimationParams>(e).unwrap().clone();
            let t = *app.world.get::<Transform>(e).unwrap();
            app.world.despawn(e);
            e = app.world.spawn((p, t)).id();
        }
    }
    let secs = 34.0;
    let total = (secs * fps) as usize;
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, secs as f32 + 1.0)
        .expect("start recording");
    for f in 0..total {
        let t = f as f64 / fps;
        app.world.get_mut::<Transform>(ears).unwrap().translation =
            DVec3::new(0.0, 1.7, -18.0 + 1.2 * t);
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        for c in msgs.iter_current_update_messages() {
            if c.name.starts_with("sleep.") {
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
