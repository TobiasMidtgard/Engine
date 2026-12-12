//! A town seen from above in afternoon sun: a grid of about 1 600 houses with roofs and
//! chimneys along streets, trees in the yards, on a plain 1.2 km across. For checking that
//! views from high up (a city from the air, a map's camera, a tower top) get sun shadows and
//! sky occlusion like views from the street.
//!
//! ```sh
//! cargo run -p engine_render --example town_from_above -- <out-dir> [variant...] [--size WxH]
//! ```
//!
//! Variants (default `high`): `high` from 400 m up and 650 m out, `mid` from 150 m up, `low`
//! from a rooftop at 25 m, `street` at eye height.

use engine_core::prelude::*;
use engine_render::RenderDisabled;
use engine_render::capture_now;
use engine_render::prelude::*;

/// Frames before each shot: the probes and the metered exposure settle.
const FRAMES: usize = 40;

/// Houses along each side of the grid.
const GRID: i32 = 40;
/// A plot's pitch (house plus street), meters.
const PITCH: f64 = 22.0;

fn hash(i: i32, j: i32, salt: u32) -> f64 {
    let mut h = (i as u32).wrapping_mul(0x9e37_79b1)
        ^ (j as u32).wrapping_mul(0x85eb_ca77)
        ^ salt.wrapping_mul(0xc2b2_ae3d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f64 / 65535.0
}

fn block(w: &mut World, center: DVec3, size: [f32; 3], material: StandardMaterial) {
    w.spawn((
        Transform::from_translation(center),
        MeshRenderer::new(Shape::Cuboid { size }, material),
    ));
}

fn town(w: &mut World) {
    let plaster = [
        [0.78, 0.74, 0.66],
        [0.70, 0.62, 0.52],
        [0.82, 0.80, 0.76],
        [0.66, 0.58, 0.50],
    ];
    let roofs = [[0.42, 0.17, 0.12], [0.30, 0.26, 0.24], [0.48, 0.30, 0.18]];
    let half = GRID as f64 * PITCH * 0.5;
    for i in 0..GRID {
        for j in 0..GRID {
            let x = -half + (i as f64 + 0.5) * PITCH;
            let z = -half + (j as f64 + 0.5) * PITCH;
            // A square left open every so often.
            if (i % 9 == 4) && (j % 9 == 4) {
                continue;
            }
            let wide = 9.0 + 5.0 * hash(i, j, 1);
            let deep = 8.0 + 4.0 * hash(i, j, 2);
            let tall = 5.0 + 9.0 * hash(i, j, 3) * hash(i, j, 4) + 3.0 * hash(i, j, 5);
            let c = plaster[(hash(i, j, 6) * 4.0) as usize % 4];
            let r = roofs[(hash(i, j, 7) * 3.0) as usize % 3];
            block(
                w,
                DVec3::new(x, tall * 0.5, z),
                [wide as f32, tall as f32, deep as f32],
                StandardMaterial::color(c[0], c[1], c[2]).with_roughness(0.9),
            );
            // A roof a little wider than the walls, stepped in two to read as a ridge.
            block(
                w,
                DVec3::new(x, tall + 0.6, z),
                [wide as f32 + 0.8, 1.2, deep as f32 + 0.8],
                StandardMaterial::color(r[0], r[1], r[2]).with_roughness(0.8),
            );
            block(
                w,
                DVec3::new(x, tall + 1.8, z),
                [wide as f32 * 0.9, 1.2, deep as f32 * 0.45],
                StandardMaterial::color(r[0], r[1], r[2]).with_roughness(0.8),
            );
            if hash(i, j, 8) > 0.4 {
                block(
                    w,
                    DVec3::new(x + wide * 0.3, tall + 2.6, z - deep * 0.15),
                    [0.8, 2.4, 0.8],
                    StandardMaterial::color(0.35, 0.3, 0.28).with_roughness(0.9),
                );
            }
            // A tree in the yard of about every third plot.
            if hash(i, j, 9) > 0.66 {
                let tx = x + (wide * 0.5 + 2.5) * if hash(i, j, 10) > 0.5 { 1.0 } else { -1.0 };
                let tz = z + (hash(i, j, 11) - 0.5) * deep;
                let crown = 2.5 + 2.0 * hash(i, j, 12);
                block(
                    w,
                    DVec3::new(tx, 2.0, tz),
                    [0.5, 4.0, 0.5],
                    StandardMaterial::color(0.25, 0.18, 0.12).with_roughness(0.9),
                );
                w.spawn((
                    Transform::from_xyz(tx, 4.0 + crown * 0.8, tz),
                    MeshRenderer::new(
                        Shape::Sphere {
                            radius: crown as f32,
                            segments: 16,
                        },
                        StandardMaterial::color(0.16, 0.26, 0.10).with_roughness(0.95),
                    ),
                ));
            }
        }
    }
    // The plain round it, and the streets' packed earth under the town.
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [3000.0, 3000.0],
                subdivisions: 4,
            },
            StandardMaterial::color(0.28, 0.33, 0.18).with_roughness(1.0),
        ),
    ));
    w.spawn((
        Transform::from_xyz(0.0, 0.02, 0.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [(half * 2.0) as f32, (half * 2.0) as f32],
                subdivisions: 4,
            },
            StandardMaterial::color(0.5, 0.45, 0.38).with_roughness(1.0),
        ),
    ));
}

fn world(variant: &str, size: UVec2) -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = size.x;
        w.height = size.y;
    }
    app.add_plugins(engine_world::WorldPlugin);
    app.add_plugins(RenderPlugin);
    let w = &mut app.world;
    let (eye, target) = match variant {
        "mid" => (
            DVec3::new(-60.0, 150.0, -420.0),
            DVec3::new(0.0, 0.0, -60.0),
        ),
        "low" => (
            DVec3::new(-11.0, 25.0, -150.0),
            DVec3::new(30.0, 0.0, -40.0),
        ),
        "street" => (
            DVec3::new(-11.0, 1.7, -120.0),
            DVec3::new(-11.0, 4.0, -40.0),
        ),
        _ => (
            DVec3::new(-120.0, 400.0, -650.0),
            DVec3::new(0.0, 0.0, -20.0),
        ),
    };
    w.spawn((
        Camera {
            exposure: Exposure::Auto {
                min_ev100: -3.0,
                max_ev100: 16.0,
                speed: 20.0,
                compensation: 0.0,
            },
            ..Camera::perspective(50.0)
        },
        Transform::from_translation(eye).looking_at(target, Vec3::Y),
    ));
    // Afternoon sun at about 30 degrees, from the south-west behind the camera's left.
    w.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(0.55, -0.55, 0.62), Vec3::Y),
    ));
    town(w);
    app
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut size = UVec2::new(2560, 1440);
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--size" {
            if let Some((w, h)) = args.get(i + 1).and_then(|s| s.split_once('x')) {
                size = UVec2::new(w.parse().unwrap_or(2560), h.parse().unwrap_or(1440));
            }
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let out = std::path::PathBuf::from(
        rest.first()
            .cloned()
            .unwrap_or_else(|| "town_from_above".into()),
    );
    let mut variants: Vec<String> = rest.iter().skip(1).cloned().collect();
    if variants.is_empty() {
        variants = vec!["high".into()];
    }
    std::fs::create_dir_all(&out).expect("output directory");
    engine_core::log::init("warn");
    for variant in variants {
        let mut app = world(&variant, size);
        let started = std::time::Instant::now();
        app.update_n(FRAMES);
        if let Some(d) = app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU ({})", d.0);
            return;
        }
        let path = out.join(format!("town_{variant}.png"));
        capture_now(&mut app.world, &path).expect("screenshot");
        println!(
            "{} ({:.1} s for {FRAMES} frames)",
            path.display(),
            started.elapsed().as_secs_f32(),
        );
    }
}
