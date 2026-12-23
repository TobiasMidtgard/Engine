//! One effect on a meadow under a low orange sun, seen from five meters behind a body standing
//! in it: how lit smoke, dust and steam sit against the ground at dusk, in the open and in the
//! shade of a wall.
//!
//! ```sh
//! cargo run -p engine_vfx --release --example lowsun -- out.png
//! LOWSUN_WALL=1 LOWSUN_ELEV=8 LOWSUN_EFFECT=spell.steam.impact cargo run ... -- out.png
//! ```
//!
//! `LOWSUN_ELEV` the sun's height in degrees (6), `LOWSUN_LUX` its light (30000), `LOWSUN_EV`
//! the exposure (auto when unset), `LOWSUN_WALL=1` a wall between the sun and the stage,
//! `LOWSUN_EFFECT` / `LOWSUN_SCALE` / `LOWSUN_SECS` what plays, how big and for how long before
//! the picture, `LOWSUN_SIZE=1280x720`. Needs a GPU or lavapipe.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_vfx::prelude::*;

const STEP: f64 = 1.0 / 30.0;

fn var<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(default)
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "screenshots/vfx/lowsun.png".into());
    let out = std::path::PathBuf::from(out);
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).expect("create the output folder");
    }
    let (width, height) = std::env::var("LOWSUN_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1280, 720));
    let elevation: f32 = var("LOWSUN_ELEV", 6.0);
    let lux: f32 = var("LOWSUN_LUX", 30_000.0);
    let effect: String = var("LOWSUN_EFFECT", "spell.steam.field".to_string());
    let scale: f32 = var("LOWSUN_SCALE", 1.1);
    let secs: f32 = var("LOWSUN_SECS", 3.0);
    let wall = var("LOWSUN_WALL", 0) != 0;

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = width;
        w.height = height;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((RenderPlugin, VfxPlugin));
    let w = &mut app.world;
    // The sun low in the west-south-west, the camera looking south (-z): the light comes from
    // the right and a little ahead.
    let e = elevation.to_radians() as f64;
    let toward_sun = DVec3::new(0.94 * e.cos(), e.sin(), -0.34 * e.cos());
    w.spawn((
        DirectionalLight {
            color: [1.0, 0.66, 0.36],
            illuminance: lux,
            ..Default::default()
        },
        Transform::default().looking_at(-toward_sun, Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [160.0, 160.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x4a6a2a).with_roughness(0.95),
        ),
    ));
    // A body in the effect and a post in the open beside it.
    for x in [0.0, 5.0] {
        w.spawn((
            Transform::from_xyz(x, 0.9, 0.0),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.5, 1.8, 0.3],
                },
                StandardMaterial::hex(0x6a5a4a).with_roughness(0.8),
            ),
        ));
    }
    if wall {
        let at = toward_sun * 14.0;
        w.spawn((
            Transform::from_xyz(at.x, 7.0, at.z).looking_at(DVec3::new(0.0, 7.0, 0.0), Vec3::Y),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [60.0, 14.0, 0.5],
                },
                StandardMaterial::hex(0x8a8580).with_roughness(0.85),
            ),
        ));
    }
    let mut camera = Camera::perspective(55.0);
    if let Ok(ev) = std::env::var("LOWSUN_EV") {
        camera.exposure = Exposure::Manual {
            ev100: ev.trim().parse().expect("LOWSUN_EV is a number"),
        };
    }
    w.spawn((
        camera,
        Transform::from_xyz(0.6, 2.0, 5.0).looking_at(DVec3::new(0.0, 1.1, 0.0), Vec3::Y),
    ));
    app.update();
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("no GPU: {}", d.0);
        return;
    }
    // Several effects in one run: `LOWSUN_EFFECT=a,b@0.6` (seconds after the `@`), each to its
    // own picture (`out-1.png`, `out-2.png`, ...).
    let plays: Vec<(String, f32)> = effect
        .split(',')
        .map(|s| match s.split_once('@') {
            Some((name, t)) => (name.trim().to_string(), t.trim().parse().unwrap_or(secs)),
            None => (s.trim().to_string(), secs),
        })
        .collect();
    for (i, (name, secs)) in plays.iter().enumerate() {
        let entity = (name != "none").then(|| {
            app.world
                .spawn((
                    Transform::default(),
                    ParticleEffect::new(name.clone()).with_scale(scale),
                ))
                .id()
        });
        // A big picture is slow to draw on a software GPU: play the effect at a quarter of
        // the size and draw only the last frames in full (enough of them for the
        // anti-aliasing's history to sharpen again).
        let frames = (secs / STEP as f32).ceil().max(1.0) as u32;
        let full = if width > 1280 { 16 } else { frames };
        for f in 0..frames {
            let small = f + full < frames;
            let mut w = app.world.resource_mut::<Window>();
            let size = if small {
                (width / 4, height / 4)
            } else {
                (width, height)
            };
            if (w.width, w.height) != size {
                (w.width, w.height) = size;
            }
            app.update();
        }
        let path = if plays.len() == 1 {
            out.clone()
        } else {
            let stem = out.file_stem().and_then(|s| s.to_str()).unwrap_or("lowsun");
            out.with_file_name(format!("{stem}-{}.png", i + 1))
        };
        match capture_now(&mut app.world, &path) {
            Ok(_) => println!("{}", path.display()),
            Err(e) => eprintln!("{e}"),
        }
        if let Some(entity) = entity {
            app.world.despawn(entity);
        }
        // Let every particle die before the next one plays.
        if i + 1 < plays.len() {
            let mut w = app.world.resource_mut::<Window>();
            (w.width, w.height) = (width / 4, height / 4);
            for _ in 0..(4.5 / STEP).ceil() as u32 {
                app.update();
            }
        }
    }
}
