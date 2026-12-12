//! A cobbled village street at night after rain: plastered houses on both sides, lanterns on
//! posts every 9 m down alternate sides, a dim moon. Seen from eye height in the middle of the
//! street, where each lantern's light should streak down the wet stones toward the camera.
//!
//! ```sh
//! cargo run -p engine_render --example wet_street -- <out-dir> [variant...] [--size WxH]
//! ```
//!
//! Variants (default `wet`): `dry`; `wet` soaks the street as during rain; names holding
//! `damp` wet it only halfway, `after` soaks it with the rain stopped, `low` puts the camera at 1 m, `concrete` lays a concrete road in
//! place of the setts, `soil` a muddy lane whose hollows fill with water the rain rings,
//! `no_ssr` turns screen-space reflections off.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{LampFlicker, MaterialPreset, RenderDisabled, capture_now};

/// Frames before each shot: the probes and the metered exposure settle.
const FRAMES: usize = 48;

fn block(w: &mut World, min: DVec3, max: DVec3, material: StandardMaterial) {
    w.spawn((
        Transform::from_translation((min + max) * 0.5),
        MeshRenderer::new(
            Shape::Cuboid {
                size: (max - min).as_vec3().to_array(),
            },
            material,
        ),
    ));
}

/// A lantern on a post at `(x, z)` hanging toward the street (`side` ±1: the post's side of
/// it), its flame 1.94 m up as the game hangs them.
fn lantern(w: &mut World, x: f64, z: f64, side: f64, seed: u32) {
    let d = DVec3::new;
    let timber = StandardMaterial::color(0.18, 0.11, 0.06).with_roughness(0.85);
    block(
        w,
        d(x - 0.07, 0.0, z - 0.07),
        d(x + 0.07, 2.3, z + 0.07),
        timber,
    );
    let arm = x - side * 0.5;
    block(
        w,
        d(x.min(arm) - 0.04, 2.22, z - 0.04),
        d(x.max(arm) + 0.04, 2.28, z + 0.04),
        timber,
    );
    let flame = d(x - side * 0.45, 1.94, z);
    w.spawn((
        Transform::from_translation(flame),
        MeshRenderer::new(
            Shape::Sphere {
                radius: 0.02,
                segments: 10,
            },
            StandardMaterial::color(1.0, 0.7, 0.3).with_emissive([1.0, 0.6, 0.25], 20000.0),
        )
        .without_shadows(),
    ));
    w.spawn((
        Transform::from_translation(flame),
        PointLight {
            color: [1.0, 0.62, 0.3],
            intensity_lm: 600.0,
            range: 14.0,
            radius: 0.03,
        },
        LampFlicker::lantern().with_seed(seed),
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
    if variant.contains("no_ssr") {
        app.world
            .resource_mut::<RenderSettings>()
            .screen_space_reflections = false;
    }
    let w = &mut app.world;
    let eye = if variant.contains("low") { 1.0 } else { 1.7 };
    w.spawn((
        Camera {
            exposure: Exposure::Auto {
                min_ev100: -3.0,
                max_ev100: 16.0,
                speed: 20.0,
                compensation: 0.0,
            },
            ..Camera::perspective(55.0)
        },
        Transform::from_xyz(0.3, eye, -2.0).looking_at(DVec3::new(0.0, 1.0, 30.0), Vec3::Y),
    ));
    let soaked = !variant.contains("dry");
    if soaked {
        let wetness = if variant.contains("damp") { 0.5 } else { 1.0 };
        w.insert_resource(engine_world::SurfaceLayers {
            grid: engine_world::Grid2::centered(
                DVec2::new(0.0, 25.0),
                128.0,
                1.0,
                engine_world::SurfaceCell {
                    wetness,
                    puddle_m: 0.0,
                    ..Default::default()
                },
            ),
        });
        // Steady rain, unless it has stopped (`after`).
        if !variant.contains("after") {
            w.insert_resource(engine_world::WeatherState {
                precipitation_mm_h: 4.0,
                cloud_cover: 1.0,
                ..Default::default()
            });
        }
    }
    // A thin moon behind cloud, low over the street's far end.
    w.spawn((
        DirectionalLight {
            illuminance: 0.08,
            color: [0.7, 0.8, 1.0],
            ..Default::default()
        },
        Transform::default().looking_at(DVec3::new(0.3, -0.5, -0.8), Vec3::Y),
    ));
    let road = if variant.contains("concrete") {
        StandardMaterial::preset(MaterialPreset::Concrete).with_tint_hex(0x8a8580)
    } else if variant.contains("soil") {
        StandardMaterial::preset(MaterialPreset::ForestSoil)
    } else {
        StandardMaterial::preset(MaterialPreset::Cobblestone).with_tint_hex(0xc4beb6)
    };
    w.spawn((
        Transform::from_xyz(0.0, 0.0, 25.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [9.0, 80.0],
                subdivisions: 4,
            },
            road.with_triplanar_world(),
        ),
    ));
    // The houses: a row of plastered fronts each side, 7 to 9 m tall, with dark doors.
    let plaster = StandardMaterial::preset(MaterialPreset::Plaster).with_tint_hex(0xe8e0d2);
    let door = StandardMaterial::color(0.12, 0.08, 0.05).with_roughness(0.7);
    for (i, side) in [(0usize, -1.0f64), (1, 1.0)] {
        let face = side * 4.5;
        let back = side * 12.0;
        let mut z = -10.0;
        let mut k = i;
        while z < 70.0 {
            let len = 7.0 + (k % 3) as f64 * 1.5;
            let h = 7.0 + (k % 4) as f64 * 0.7;
            block(
                w,
                DVec3::new(face.min(back), 0.0, z),
                DVec3::new(face.max(back), h, z + len - 0.15),
                plaster,
            );
            let dz = z + len * 0.5;
            block(
                w,
                DVec3::new(face - side * 0.05 - 0.03, 0.0, dz - 0.55),
                DVec3::new(face - side * 0.05 + 0.03, 2.1, dz + 0.55),
                door,
            );
            z += len;
            k += 1;
        }
    }
    for (i, z) in [4.0, 13.0, 22.0, 31.0, 40.0, 49.0].into_iter().enumerate() {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        lantern(w, side * 3.9, z, side, 10 + i as u32);
    }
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
    let out =
        std::path::PathBuf::from(rest.first().cloned().unwrap_or_else(|| "wet_street".into()));
    let mut variants: Vec<String> = rest.iter().skip(1).cloned().collect();
    if variants.is_empty() {
        variants = vec!["wet".into()];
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
        let path = out.join(format!("wet_street_{variant}.png"));
        capture_now(&mut app.world, &path).expect("screenshot");
        println!(
            "{} ({:.1} s for {FRAMES} frames)",
            path.display(),
            started.elapsed().as_secs_f32(),
        );
    }
}
