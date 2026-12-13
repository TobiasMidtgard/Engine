//! A torch-lit crypt at night: a stone passage 3 m wide and 24 m long under a low roof, four
//! torches on its walls (flickering, shadowed), barrels and a sarcophagus, and at its far end a
//! doorway onto the moonlit night. Where dungeon and cave lighting shows: the torches' falloff
//! and color, their shadows, the light they bounce, the dust in the air, and the dark between
//! them.
//!
//! ```sh
//! cargo run -p engine_render --example torch_crypt -- <out-dir> [variant...] [--size WxH]
//! ```
//!
//! Variants (default `base`): `base`; names holding `no_probes`, `no_dust`, `no_shadows` or
//! `no_local` turn that part off; `blur_tiles` runs bounce light's blurs over tiles
//! (`trial_cut_more::SCREEN_BLUR_TILES`; with `ENGINE_PROFILE=1` the "bounce light: blur"
//! rows say what it buys).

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

/// The passage: inside x -1.5..1.5, z -24..0, 3.2 m high; the doorway at z -24 (1.4 m wide,
/// 2.4 m high) onto open ground.
fn crypt(w: &mut World) {
    let stone = StandardMaterial::preset(MaterialPreset::Rock).with_triplanar_world();
    let wall = StandardMaterial::preset(MaterialPreset::Brick).with_triplanar_world();
    let floor = StandardMaterial::preset(MaterialPreset::Cobblestone).with_triplanar_world();
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let d = DVec3::new;
    let (x0, x1, z0, z1, top, t) = (-1.5, 1.5, -24.0, 0.0, 3.2, 0.6);
    block(w, d(x0 - t, -0.3, z0 - t), d(x1 + t, 0.0, z1 + t), floor);
    block(w, d(x0 - t, top, z0 - t), d(x1 + t, top + t, z1 + t), stone);
    block(w, d(x0 - t, 0.0, z0), d(x0, top, z1), wall);
    block(w, d(x1, 0.0, z0), d(x1 + t, top, z1), wall);
    block(w, d(x0 - t, 0.0, z1), d(x1 + t, top, z1 + t), wall);
    // The far wall with its doorway.
    block(w, d(x0 - t, 0.0, z0 - t), d(-0.7, top, z0), wall);
    block(w, d(0.7, 0.0, z0 - t), d(x1 + t, top, z0), wall);
    block(w, d(-0.7, 2.4, z0 - t), d(0.7, top, z0), wall);
    // Ribs across the roof every 4 m.
    for k in 0..6 {
        let z = -2.0 - 4.0 * f64::from(k);
        block(w, d(x0, top - 0.35, z - 0.25), d(x1, top, z + 0.25), stone);
    }
    // A sarcophagus, barrels, a table with a jug.
    block(
        w,
        d(-0.6, 0.0, -11.2),
        d(0.6, 0.9, -8.8),
        StandardMaterial::preset(MaterialPreset::Marble),
    );
    for (x, z) in [(1.05, -4.0), (1.05, -4.8), (-1.05, -15.5)] {
        w.spawn((
            Transform::from_xyz(x, 0.45, z),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.32,
                    height: 0.9,
                    segments: 24,
                },
                wood,
            ),
        ));
    }
    block(w, d(-1.4, 0.75, -6.0), d(-0.6, 0.8, -5.0), wood);
    for (x, z) in [
        (-1.35, -5.95),
        (-0.65, -5.95),
        (-1.35, -5.05),
        (-0.65, -5.05),
    ] {
        block(
            w,
            d(x - 0.04, 0.0, z - 0.04),
            d(x + 0.04, 0.75, z + 0.04),
            wood,
        );
    }
    // The ground outside the doorway, and the dust in the passage's air (a closed volume).
    w.spawn((
        Transform::from_xyz(0.0, -0.05, -40.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [80.0, 30.0],
                subdivisions: 2,
            },
            StandardMaterial::preset(MaterialPreset::Grass),
        ),
    ));
    w.spawn((
        Transform::from_xyz(0.0, top * 0.5, (z0 + z1) * 0.5),
        SkyLightVolume::new([1.5, (top * 0.5) as f32, 12.0]).with_window(
            BoxFace::NegZ,
            [-0.7, -(top * 0.5) as f32],
            [0.7, 2.4 - (top * 0.5) as f32],
            1.0,
        ),
    ));
}

/// A torch on a wall bracket at `at`, its flame `out` from the wall.
fn torch(w: &mut World, at: DVec3, out: DVec3, seed: u32) {
    let flame = at + out * 0.18 + DVec3::new(0.0, 0.32, 0.0);
    block(
        w,
        at - DVec3::new(0.03, 0.0, 0.03) + out * 0.12,
        at + DVec3::new(0.03, 0.3, 0.03) + out * 0.18,
        StandardMaterial::color(0.12, 0.08, 0.05).with_roughness(0.9),
    );
    w.spawn((
        Transform::from_translation(flame),
        MeshRenderer::new(
            Shape::Sphere {
                radius: 0.05,
                segments: 12,
            },
            StandardMaterial::color(1.0, 0.6, 0.25).with_emissive([1.0, 0.55, 0.2], 6000.0),
        )
        .without_shadows(),
    ));
    w.spawn((
        Transform::from_translation(flame),
        PointLight {
            color: [1.0, 0.58, 0.28],
            intensity_lm: 900.0,
            range: 10.0,
            radius: 0.08,
        },
        LampFlicker::torch().with_seed(seed),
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
    app.add_plugins(RenderPlugin);
    {
        let mut s = app.world.resource_mut::<RenderSettings>();
        s.film_grain = 0.0;
        s.probe_gi = !variant.contains("no_probes");
        s.gi_probe_spacing = 1.0;
        s.gi_probe_grid = [16, 8, 32];
        s.gi_probes_per_frame = 16 * 8 * 32;
        if variant.contains("no_dust") {
            s.room_dust = 0.0;
        }
        if variant.contains("no_shadows") {
            s.lamp_shadows = 0;
        }
        if variant.contains("no_local") {
            s.local_exposure_highlights = 1.0;
            s.local_exposure_shadows = 1.0;
        }
        if variant.contains("blur_tiles") {
            s.trial_cuts_more |= engine_render::settings::trial_cut_more::SCREEN_BLUR_TILES;
        }
    }
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Auto {
                min_ev100: -4.0,
                max_ev100: 16.0,
                speed: 40.0,
                compensation: 0.0,
            },
            ..Camera::perspective(65.0)
        },
        Transform::from_xyz(0.6, 1.6, -0.8).looking_at(DVec3::new(-0.2, 1.3, -14.0), Vec3::Y),
    ));
    // The moon, high over the doorway.
    w.spawn((
        DirectionalLight {
            illuminance: 0.3,
            color: [0.7, 0.8, 1.0],
            ..Default::default()
        },
        Transform::default().looking_at(DVec3::new(0.2, -0.8, 0.5), Vec3::Y),
    ));
    crypt(w);
    for (k, (x, z)) in [(-1.5, -3.0), (1.5, -8.0), (-1.5, -13.5), (1.5, -19.0)]
        .into_iter()
        .enumerate()
    {
        torch(
            w,
            DVec3::new(x, 1.5, z),
            DVec3::new(-x.signum(), 0.0, 0.0),
            k as u32,
        );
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
    let out = std::path::PathBuf::from(
        rest.first()
            .cloned()
            .unwrap_or_else(|| "torch_crypt".into()),
    );
    let mut variants: Vec<String> = rest.iter().skip(1).cloned().collect();
    if variants.is_empty() {
        variants = vec!["base".into()];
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
        let path = out.join(format!("torch_crypt_{variant}.png"));
        capture_now(&mut app.world, &path).expect("screenshot");
        let d = app.world.resource::<Diagnostics>();
        println!(
            "{} ({:.1} s for {FRAMES} frames, gpu {:.1} ms; probe GI on {:?}, {:?} probes a \
             frame, {:?} instances)",
            path.display(),
            started.elapsed().as_secs_f32(),
            d.get("render.gpu_ms").unwrap_or(0.0),
            d.get("render.gi.on"),
            d.get("render.gi.probes_updated"),
            d.get("render.ray.instances"),
        );
        let row = |name: &str| d.get(&format!("render.gpu.{name}")).unwrap_or(0.0);
        println!(
            "  bounce light: trace {:.3} ms, temporal {:.3}, blur near {:.3}, blur {:.3}; \
             ambient occlusion {:.3}, its blur {:.3}",
            row("bounce light"),
            row("bounce light: temporal"),
            row("bounce light: blur near"),
            row("bounce light: blur"),
            row("ambient occlusion"),
            row("ambient occlusion: blur"),
        );
    }
}
