//! A village lane at night: two plastered cottages face each other across a dirt lane, each
//! with a hearth burning inside, an open door and a glazed window onto the lane; a lantern on a
//! post between them; a full moon high over the fields round about. Where night exteriors
//! show: the lantern's pool and glow in the air, firelight spilling out of doors and windows,
//! the moonlit grass and the dark between the lights.
//!
//! ```sh
//! cargo run -p engine_render --example night_lane -- <out-dir> [variant...] [--size WxH]
//! ```
//!
//! Variants (default `base`): `base`; names holding `no_probes`, `no_shadows`, `no_local`,
//! `no_moon`, `no_lanterns` or `no_glare` turn that part off; `dark_room` looks round the west
//! cottage from inside with its fire out and its door shut, lit by the night through its
//! window; `windows` looks at the east cottage's lit window from the lane; `clear_panes` glazes
//! the windows with clear glass instead of the game's dark pane; `wet` soaks the ground as after
//! rain, with standing water in its hollows.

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

/// A cottage whose lane-side wall stands at `x = face` (`side`, ±1 along x, from the house to the lane),
/// `z0..z1` long, its inside 5 m deep and 2.6 m high: an open door and a glazed window in that
/// wall, a hearth burning at the back.
#[allow(clippy::too_many_arguments)]
fn cottage(
    w: &mut World,
    name: &str,
    face: f64,
    side: f64,
    z0: f64,
    z1: f64,
    seed: u32,
    lit: bool,
    clear_panes: bool,
) {
    let plaster = StandardMaterial::preset(MaterialPreset::Plaster).with_triplanar_world();
    let stone = StandardMaterial::preset(MaterialPreset::Rock).with_triplanar_world();
    let planks = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let d = DVec3::new;
    let (t, h, depth) = (0.3, 2.6, 5.0);
    // Inside: x from `inner` to `back` (away from the lane).
    let inner = face - side * t;
    let back = inner - side * depth;
    let (xa, xb) = (back.min(inner), back.max(inner));
    let (zd0, zd1) = (z0 + 1.2, z0 + 2.2); // the door
    let (zw0, zw1, yw0, yw1) = (z1 - 2.4, z1 - 1.2, 0.9, 1.8); // the window
    let wall_x = |a: f64| (a.min(a + side * t), a.max(a + side * t));
    let (fx0, fx1) = wall_x(inner);
    // The lane-side wall round its door and window.
    block(w, d(fx0, 0.0, z0 - t), d(fx1, h, zd0), plaster);
    block(w, d(fx0, 2.0, zd0), d(fx1, h, zd1), plaster);
    block(w, d(fx0, 0.0, zd1), d(fx1, h, zw0), plaster);
    block(w, d(fx0, 0.0, zw0), d(fx1, yw0, zw1), plaster);
    block(w, d(fx0, yw1, zw0), d(fx1, h, zw1), plaster);
    block(w, d(fx0, 0.0, zw1), d(fx1, h, z1 + t), plaster);
    // The window's pane and mullions, as the game glazes them (or clear glass you see the
    // room through).
    let mid = (fx0 + fx1) * 0.5;
    let pane = if clear_panes {
        StandardMaterial::color(0.03, 0.04, 0.04)
            .with_roughness(0.05)
            .with_alpha(0.12)
    } else {
        StandardMaterial::hex(0x2a3a40)
            .with_roughness(0.06)
            .with_metallic(0.5)
    };
    block(w, d(mid - 0.015, yw0, zw0), d(mid + 0.015, yw1, zw1), pane);
    block(
        w,
        d(mid - 0.04, yw0, (zw0 + zw1) * 0.5 - 0.025),
        d(mid + 0.04, yw1, (zw0 + zw1) * 0.5 + 0.025),
        planks,
    );
    block(
        w,
        d(mid - 0.04, (yw0 + yw1) * 0.5 - 0.025, zw0),
        d(mid + 0.04, (yw0 + yw1) * 0.5 + 0.025, zw1),
        planks,
    );
    // The back and end walls, floor and roof.
    let (bx0, bx1) = (back.min(back - side * t), back.max(back - side * t));
    block(w, d(bx0, 0.0, z0 - t), d(bx1, h, z1 + t), plaster);
    block(w, d(xa, 0.0, z0 - t), d(xb, h, z0), plaster);
    block(w, d(xa, 0.0, z1), d(xb, h, z1 + t), plaster);
    block(w, d(xa, -0.1, z0), d(xb, 0.02, z1), planks);
    block(
        w,
        d(xa.min(fx0) - 0.4, h, z0 - t - 0.4),
        d(xb.max(fx1) + 0.4, h + 0.25, z1 + t + 0.4),
        planks,
    );
    // The hearth at the back wall, a table by the window.
    let hx = back + side * 0.45;
    let zc = (z0 + z1) * 0.5;
    block(
        w,
        d(hx - 0.45, 0.0, zc - 0.8),
        d(hx + 0.45, 0.5, zc + 0.8),
        stone,
    );
    block(
        w,
        d(hx - 0.45, 1.6, zc - 0.8),
        d(hx + 0.45, h, zc + 0.8),
        stone,
    );
    let tx = inner - side * 1.2;
    block(w, d(tx - 0.4, 0.72, zw0), d(tx + 0.4, 0.78, zw1), planks);
    if lit {
        let fire = d(hx, 0.75, zc);
        w.spawn((
            Transform::from_translation(fire),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.12,
                    segments: 12,
                },
                StandardMaterial::color(1.0, 0.6, 0.25).with_emissive([1.0, 0.5, 0.18], 4000.0),
            )
            .without_shadows(),
        ));
        w.spawn((
            Transform::from_translation(fire + d(side * 0.2, 0.2, 0.0)),
            PointLight {
                color: [1.0, 0.55, 0.25],
                intensity_lm: 2500.0,
                range: 12.0,
                radius: 0.25,
            },
            LampFlicker::hearth().with_seed(seed),
        ));
    } else {
        // Its fire out and its door shut.
        let (fx0, fx1) = wall_x(inner);
        block(w, d(fx0 + 0.05, 0.0, zd0), d(fx1 - 0.05, 2.0, zd1), planks);
    }
    // The room and its openings, as the game's builder places them.
    let (x_mid, half_x) = ((xa + xb) * 0.5, (xb - xa) * 0.5);
    w.spawn((
        Transform::from_xyz(x_mid, h * 0.5, zc),
        engine_world::Room::new(
            name,
            Vec3::new(half_x as f32, (h * 0.5) as f32, ((z1 - z0) * 0.5) as f32),
        ),
    ));
    // Portals face +Z in their own frame: turn that toward the lane, the room behind.
    let turn = Quat::from_rotation_y((side as f32) * std::f32::consts::FRAC_PI_2);
    w.spawn((
        Transform::from_xyz(face - side * t * 0.5, 1.0, (zd0 + zd1) * 0.5).with_rotation(turn),
        engine_world::Portal {
            kind: engine_world::PortalKind::Door,
            half_size: Vec2::new(0.5, 1.0),
            open: if lit { 1.0 } else { 0.0 },
            back: name.into(),
            ..Default::default()
        },
    ));
    w.spawn((
        Transform::from_xyz(face - side * t * 0.5, (yw0 + yw1) * 0.5, (zw0 + zw1) * 0.5)
            .with_rotation(turn),
        engine_world::Portal {
            kind: engine_world::PortalKind::Window,
            half_size: Vec2::new(((zw1 - zw0) * 0.5) as f32, ((yw1 - yw0) * 0.5) as f32),
            open: 0.0,
            glass: 0.8,
            back: name.into(),
            ..Default::default()
        },
    ));
}

/// A lantern on a post at `(x, z)`, its flame 1.94 m up as the game hangs them.
fn lantern(w: &mut World, x: f64, z: f64, seed: u32) {
    let d = DVec3::new;
    let timber = StandardMaterial::color(0.18, 0.11, 0.06).with_roughness(0.85);
    block(
        w,
        d(x - 0.07, 0.0, z - 0.07),
        d(x + 0.07, 2.3, z + 0.07),
        timber,
    );
    block(
        w,
        d(x - 0.04, 2.22, z - 0.04),
        d(x - 0.5, 2.28, z + 0.04),
        timber,
    );
    let flame = d(x - 0.45, 1.94, z);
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
    let dark_room = variant.contains("dark_room");
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = size.x;
        w.height = size.y;
    }
    app.add_plugins(engine_world::WorldPlugin);
    app.add_plugins(RenderPlugin);
    {
        let mut s = app.world.resource_mut::<RenderSettings>();
        s.film_grain = 0.0;
        s.probe_gi = !variant.contains("no_probes");
        if variant.contains("no_shadows") {
            s.lamp_shadows = 0;
        }
        if variant.contains("no_glare") {
            s.lamp_glare = 0.0;
        }
        if variant.contains("no_local") {
            s.local_exposure_highlights = 1.0;
            s.local_exposure_shadows = 1.0;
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
        if variant.contains("windows") {
            // On the lane, facing the east cottage's lit window.
            Transform::from_xyz(0.6, 1.6, 12.2).looking_at(DVec3::new(3.5, 1.3, 14.4), Vec3::Y)
        } else if dark_room {
            // Inside the west cottage, its fire out, toward its window.
            Transform::from_xyz(-7.8, 1.6, 5.0).looking_at(DVec3::new(-3.5, 0.9, 9.0), Vec3::Y)
        } else {
            Transform::from_xyz(0.4, 1.7, -3.0).looking_at(DVec3::new(-0.6, 1.1, 14.0), Vec3::Y)
        },
    ));
    // A full moon 52° up, as the game's 21:30 has it.
    // After rain: the ground soaked, water standing in its hollows.
    if variant.contains("wet") {
        w.insert_resource(engine_world::SurfaceLayers {
            grid: engine_world::Grid2::centered(
                DVec2::new(0.0, 20.0),
                128.0,
                1.0,
                engine_world::SurfaceCell {
                    wetness: 1.0,
                    puddle_m: 0.012,
                    ..Default::default()
                },
            ),
        });
    }
    if !variant.contains("no_moon") {
        w.spawn((
            DirectionalLight {
                illuminance: 0.29,
                color: [0.7, 0.8, 1.0],
                ..Default::default()
            },
            Transform::default().looking_at(DVec3::new(0.45, -0.79, 0.42), Vec3::Y),
        ));
    }
    // Meadow all round, the lane down the middle.
    w.spawn((
        Transform::from_xyz(0.0, 0.0, 20.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [240.0, 240.0],
                subdivisions: 4,
            },
            StandardMaterial::preset(MaterialPreset::Grass),
        ),
    ));
    w.spawn((
        Transform::from_xyz(0.0, 0.01, 20.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [3.2, 60.0],
                subdivisions: 2,
            },
            StandardMaterial::preset(MaterialPreset::ForestSoil),
        ),
    ));
    let clear = variant.contains("clear_panes");
    cottage(w, "lane.west", -3.0, 1.0, 4.0, 11.0, 1, !dark_room, clear);
    cottage(w, "lane.east", 3.5, -1.0, 9.0, 16.0, 2, true, clear);
    if !variant.contains("no_lanterns") {
        lantern(w, 2.0, 6.5, 3);
        lantern(w, -2.0, 18.0, 4);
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
        std::path::PathBuf::from(rest.first().cloned().unwrap_or_else(|| "night_lane".into()));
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
        let path = out.join(format!("night_lane_{variant}.png"));
        capture_now(&mut app.world, &path).expect("screenshot");
        let d = app.world.resource::<Diagnostics>();
        println!(
            "{} ({:.1} s for {FRAMES} frames, gpu {:.1} ms)",
            path.display(),
            started.elapsed().as_secs_f32(),
            d.get("render.gpu_ms").unwrap_or(0.0),
        );
    }
}
