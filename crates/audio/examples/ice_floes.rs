//! Magic's ice floes (sound only), played out as the magic module lays them: you stand on a
//! lake shore; at 0.5 s a ball of frost freezes a wide floe 8 m out; from 1.5 s a frozen road
//! runs out across the water, a small floe every few steps; the ice lies a while (and sings
//! now and then); from 12 s the wide floe tells it is going with four cracks and at 16 s
//! breaks up and sinks; from 18 s the road goes too, floe by floe.
//!
//! ```text
//! cargo run -p engine_audio --release --example ice_floes -- [--before] [out.wav]
//! ```
//!
//! `--before`: with the floes' sounds off (as before, when they made none).

use std::path::PathBuf;

use engine_audio::{Audio, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::math::Vec3;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::MeshRenderer;
use engine_world::WorldPlugin;
use engine_world::physics::{Collider, ColliderShape};

const SECS: f64 = 22.0;

/// One floe: where, how wide, when it is laid, when it tells (four cracks) and breaks.
struct Plan {
    at: Vec3,
    radius: f32,
    laid: f64,
    tells: f64,
    breaks: f64,
    floe: Option<(Entity, Entity)>,
    cracked: usize,
}

fn main() {
    let before = std::env::args().any(|a| a == "--before");
    let out = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ice_floes.wav"));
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
        nature: false,
        town: false,
        room_crowds: false,
        ice: !before,
        ..Default::default()
    });
    app.add_plugins((WorldPlugin, AudioPlugin));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut plans = vec![Plan {
        at: Vec3::new(-3.0, 0.0, -8.0),
        radius: 5.0,
        laid: 0.5,
        tells: 12.0,
        breaks: 16.0,
        floe: None,
        cracked: 0,
    }];
    for k in 0..7 {
        plans.push(Plan {
            at: Vec3::new(3.0 + k as f32 * 0.4, 0.0, -3.0 - k as f32 * 1.6),
            radius: 1.4,
            laid: 1.5 + k as f64 * 0.35,
            tells: 99.0,
            breaks: 18.0 + k as f64 * 0.5,
            floe: None,
            cracked: 0,
        });
    }
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&out, SECS as f32 + 0.5)
        .expect("start recording");
    let frames = (SECS * fps) as usize;
    for f in 0..frames {
        let t = f as f64 / fps;
        for p in &mut plans {
            let at = Transform::from_translation(p.at.as_dvec3());
            if p.floe.is_none() && t >= p.laid && t < p.breaks {
                let plate = app
                    .world
                    .spawn((Name::new("Ice floe plate"), at, MeshRenderer::default()))
                    .id();
                let body = app
                    .world
                    .spawn((
                        Name::new("Ice floe"),
                        at,
                        Collider {
                            shape: ColliderShape::Cylinder {
                                radius: p.radius * 0.94,
                                half_height: 0.225,
                            },
                            ..Default::default()
                        },
                    ))
                    .id();
                p.floe = Some((body, plate));
            }
            let Some((body, plate)) = p.floe else {
                continue;
            };
            // Its ice dulls in four steps over its last 4 s.
            let step = ((t - p.tells) / 1.0).floor() as i64 + 1;
            if step > p.cracked as i64 && p.cracked < 4 && t < p.breaks {
                p.cracked += 1;
                app.world.entity_mut(plate).insert(MeshRenderer {
                    cast_shadows: p.cracked % 2 == 0,
                    ..Default::default()
                });
            }
            if t >= p.breaks && app.world.entity(body).contains::<Collider>() {
                app.world.entity_mut(body).remove::<Collider>();
            }
            if t >= p.breaks + 1.4 && app.world.get_entity(body).is_ok() {
                app.world.despawn(body);
                app.world.despawn(plate);
                p.floe = None;
                p.laid = f64::INFINITY;
            }
        }
        app.update();
    }
    while app.world.resource::<Audio>().is_recording() {
        app.update();
    }
    println!("wrote {}", out.display());
}
