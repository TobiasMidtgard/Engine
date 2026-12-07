//! A stone cottage and a smithy at dusk, rendered into PNGs without a window: the cottage's
//! hearth burning on its hearthstone, its smoke leaving at the top of the chimney, and the
//! forge's coals breathing with the bellows under the hood. `before` builds them as the Valley
//! did (a glowing box and a lamp); `after` with kept fires ([`engine_fire::hearth`],
//! [`engine_fire::forge`]).
//!
//! ```text
//! cargo run -p showcase --example hearths --release -- [out_dir] [before|after] [views] [size]
//! ```
//!
//! `views` is a comma-separated subset of: lane, roofs, plumes, hearth, forge (default all); `size`
//! the pictures' size, WxH (default 1280x720). `HEARTH_FILM=forge:90` films 90 frames (3 s at
//! 30 a second) of one view, as `film0000.png` on, in place of the stills.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_fire::FirePlugin;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_smoke::SmokePlugin;
use engine_world::{Portal, PortalKind, Room, RoomBox, WorldPlugin};

/// Seconds of evening before the first picture: the chimneys' plumes reach the sky.
const WARMUP_S: f32 = 40.0;

/// (key, eye, target, exposure EV100). The same fixed exposure before and after, so the two
/// compare (`HEARTH_EV` shifts them all).
const VIEWS: &[(&str, [f64; 3], [f64; 3], f32)] = &[
    ("lane", [-6.5, 1.7, -10.5], [3.0, 3.0, 1.0], -0.5),
    ("roofs", [-1.0, 3.0, -11.0], [3.0, 6.5, 2.0], -0.5),
    ("plumes", [3.0, 2.0, -12.0], [8.0, 6.0, 3.0], -0.5),
    ("hearth", [2.1, 1.3, -1.6], [0.0, 0.55, 2.2], 1.0),
    ("forge", [6.3, 1.55, -2.6], [9.0, 1.0, 1.1], 0.5),
];

fn stone() -> StandardMaterial {
    StandardMaterial::hex(0x77716a).with_roughness(0.95)
}

fn dark_stone() -> StandardMaterial {
    StandardMaterial::hex(0x3c3833).with_roughness(0.95)
}

fn timber() -> StandardMaterial {
    StandardMaterial::hex(0x5e4329).with_roughness(0.85)
}

fn thatch() -> StandardMaterial {
    StandardMaterial::hex(0x6b5634).with_roughness(1.0)
}

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x2b2b2d)
        .with_roughness(0.45)
        .with_metallic(0.9)
}

/// A box from its min and max corners.
fn block(world: &mut World, lo: [f64; 3], hi: [f64; 3], mat: StandardMaterial) -> Entity {
    let c = DVec3::new(
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    );
    let size = [
        (hi[0] - lo[0]) as f32,
        (hi[1] - lo[1]) as f32,
        (hi[2] - lo[2]) as f32,
    ];
    world
        .spawn((
            Transform::from_translation(c),
            MeshRenderer::new(Shape::Cuboid { size }, mat),
        ))
        .id()
}

/// A wall in the plane `axis` = `at` (0: x, 2: z), from `from` to `to` along the other
/// horizontal axis and `y0` to `y1` up, with rectangular holes (along_lo, along_hi, y_lo,
/// y_hi), as boxes around the holes.
#[allow(clippy::too_many_arguments)]
fn wall(
    world: &mut World,
    axis: usize,
    at: f64,
    from: f64,
    to: f64,
    (y0, y1): (f64, f64),
    holes: &[[f64; 4]],
    mat: StandardMaterial,
) {
    let t = 0.2;
    let mut piece = |a0: f64, a1: f64, b0: f64, b1: f64| {
        if a1 - a0 < 1e-3 || b1 - b0 < 1e-3 {
            return;
        }
        let (lo, hi) = if axis == 0 {
            ([at - t, b0, a0], [at + t, b1, a1])
        } else {
            ([a0, b0, at - t], [a1, b1, at + t])
        };
        block(world, lo, hi, mat);
    };
    let mut x = from;
    for h in holes {
        piece(x, h[0], y0, y1);
        piece(h[0], h[1], y0, h[2]);
        piece(h[0], h[1], h[3], y1);
        x = h[1];
    }
    piece(x, to, y0, y1);
}

/// A roof slope: a slab `len` long down the slope, from the ridge at `ridge_y` over `z = 0`
/// down to `z = side * run`, `width` along x at `x`.
fn slope(world: &mut World, x: f64, width: f32, ridge_y: f64, run: f64, drop: f64, side: f64) {
    let len = (run * run + drop * drop).sqrt();
    let angle = (drop / run).atan() as f32;
    world.spawn((
        Transform::from_xyz(x, ridge_y - drop * 0.5 + 0.12, side * run * 0.5)
            .with_rotation(Quat::from_rotation_x(side as f32 * angle)),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [width, 0.25, len as f32 + 0.3],
            },
            thatch(),
        ),
    ));
}

/// The old way: a glowing box where the fire is and a lamp in front of it.
fn glow(world: &mut World, name: &str, lo: [f64; 3], hi: [f64; 3], light_at: [f64; 3], lm: f32) {
    let e = block(
        world,
        lo,
        hi,
        StandardMaterial::hex(0x2a1a10).with_emissive([1.0, 0.42, 0.12], 2.5),
    );
    world
        .entity_mut(e)
        .insert(Name::new(format!("{name} fire")));
    world.spawn((
        Name::new(format!("{name} glow")),
        Transform::from_xyz(light_at[0], light_at[1], light_at[2]),
        PointLight {
            color: [1.0, 0.5, 0.22],
            intensity_lm: lm,
            range: 6.0,
            radius: 0.2,
        },
    ));
}

/// A stone cottage 6 by 5 m inside, its fireplace in the back wall, and a smithy beside it.
fn spawn_village(world: &mut World, kept: bool) {
    // The cottage: walls 2.6 m to the eaves, a thatched roof to 4.3 m.
    let (hx, hz, top) = (3.0, 2.5, 2.6);
    world.spawn((
        Name::new("cottage"),
        Transform::from_xyz(0.0, top * 0.5, 0.0),
        Room {
            name: "cottage.kitchen".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(hx as f32, top as f32 * 0.5, hz as f32),
            }],
            indoor: true,
            reverb_s: 0.5,
            exposure_ev: -1.0,
            priority: 0,
        },
    ));
    let door = [-2.2, -1.3, 0.0, 2.0];
    let window = [0.6, 1.6, 1.0, 1.9];
    wall(
        world,
        2,
        -hz - 0.2,
        -hx - 0.4,
        hx + 0.4,
        (0.0, top),
        &[door, window],
        stone(),
    );
    wall(
        world,
        2,
        hz + 0.2,
        -hx - 0.4,
        hx + 0.4,
        (0.0, top),
        &[],
        stone(),
    );
    wall(
        world,
        0,
        -hx - 0.2,
        -hz,
        hz,
        (0.0, top),
        &[[-0.5, 0.5, 1.0, 1.9]],
        stone(),
    );
    wall(world, 0, hx + 0.2, -hz, hz, (0.0, top), &[], stone());
    // Gables at both ends: stone stepped up under the roof's slopes.
    let (ridge, run, drop) = (4.3, hz + 0.6, 2.0);
    for x in [-hx - 0.2, hx + 0.2] {
        for k in 0..8 {
            let y = top + 0.2 * k as f64;
            let half = run * (ridge - (y + 0.2)) / drop;
            block(
                world,
                [x - 0.2, y, -half],
                [x + 0.2, y + 0.2, half],
                stone(),
            );
        }
    }
    for side in [-1.0, 1.0] {
        slope(world, 0.0, (2.0 * hx + 1.2) as f32, ridge, run, drop, side);
    }
    // Inside: a plank floor, beams, a table and benches, a stool by the fire.
    block(
        world,
        [-hx, 0.0, -hz],
        [hx, 0.04, hz],
        StandardMaterial::hex(0x4a3a2a).with_roughness(0.9),
    );
    for x in [-1.8, 0.0, 1.8] {
        block(
            world,
            [x - 0.1, top - 0.2, -hz],
            [x + 0.1, top, hz],
            timber(),
        );
    }
    block(world, [-2.4, 0.72, -1.2], [-0.8, 0.78, -0.4], timber());
    for (x, z) in [(-2.3, -1.1), (-0.9, -1.1), (-2.3, -0.5), (-0.9, -0.5)] {
        block(
            world,
            [x - 0.04, 0.0, z - 0.04],
            [x + 0.04, 0.72, z + 0.04],
            timber(),
        );
    }
    block(world, [-2.4, 0.42, -1.65], [-0.8, 0.46, -1.4], timber());
    block(world, [1.0, 0.0, 0.9], [1.35, 0.42, 1.25], timber());
    // The fireplace: a chimney breast in the back wall, the firebox open to the room, the
    // hearthstone in front, and the stack up through the roof.
    let (bz, fz) = (hz, hz - 0.7);
    block(world, [-0.95, 0.0, fz], [-0.55, 0.95, bz], stone());
    block(world, [0.55, 0.0, fz], [0.95, 0.95, bz], stone());
    block(world, [-0.95, 0.95, fz], [0.95, top, bz], stone());
    // The firebox inside, black with soot.
    let soot = StandardMaterial::hex(0x14110e).with_roughness(1.0);
    block(world, [-0.55, 0.0, bz - 0.15], [0.55, 0.95, bz], soot);
    block(world, [-0.57, 0.0, fz + 0.03], [-0.54, 0.96, bz], soot);
    block(world, [0.54, 0.0, fz + 0.03], [0.57, 0.96, bz], soot);
    block(world, [-0.57, 0.93, fz + 0.03], [0.57, 0.96, bz], soot);
    block(
        world,
        [-1.2, 0.0, fz - 0.55],
        [1.2, 0.07, fz + 0.1],
        dark_stone(),
    );
    block(
        world,
        [-0.45, top, hz - 0.3],
        [0.45, 5.4, hz + 0.45],
        stone(),
    );
    let fire_at = DVec3::new(0.0, 0.07, fz + 0.25);
    let stack_top = DVec3::new(0.0, 5.4, hz + 0.08);
    if kept {
        world.spawn((
            engine_fire::hearth(1.1, (stack_top - fire_at).as_vec3()),
            Transform::from_translation(fire_at),
        ));
    } else {
        glow(
            world,
            "cottage hearth",
            [-0.3, 0.07, fz + 0.2],
            [0.3, 0.4, fz + 0.45],
            [0.0, 0.6, fz - 0.4],
            1200.0,
        );
    }

    // The smithy: an open shed on posts against a stone back wall, the forge under its hood.
    let (x0, x1, z0, z1) = (6.5, 11.5, -2.0, 2.2);
    for (x, z) in [(x0, z0), (x1, z0)] {
        block(
            world,
            [x - 0.1, 0.0, z - 0.1],
            [x + 0.1, 2.7, z + 0.1],
            timber(),
        );
    }
    block(
        world,
        [x0 - 0.1, 2.6, z0 - 0.1],
        [x1 + 0.1, 2.8, z0 + 0.1],
        timber(),
    );
    block(
        world,
        [x0 - 0.2, 0.0, z1 - 0.2],
        [x1 + 0.2, 3.1, z1 + 0.2],
        stone(),
    );
    block(world, [x0 - 0.2, 0.0, z0], [x0 + 0.2, 1.0, z1], stone());
    world.spawn((
        Transform::from_xyz((x0 + x1) * 0.5, 3.0, 0.1).with_rotation(Quat::from_rotation_x(-0.14)),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [(x1 - x0) as f32 + 0.6, 0.15, 5.0],
            },
            StandardMaterial::hex(0x4a3c2c).with_roughness(0.9),
        ),
    ));
    block(
        world,
        [x0, 0.0, z0],
        [x1, 0.03, z1],
        StandardMaterial::hex(0x2c2722).with_roughness(1.0),
    );
    // The forge: a stone bed waist-high, its hood over it and the hood's chimney.
    let (fx, fz2) = (9.0, 1.2);
    block(
        world,
        [fx - 0.7, 0.0, fz2 - 0.55],
        [fx + 0.7, 0.78, z1 - 0.2],
        stone(),
    );
    block(
        world,
        [fx - 0.45, 0.78, fz2 - 0.35],
        [fx + 0.45, 0.82, fz2 + 0.35],
        dark_stone(),
    );
    block(
        world,
        [fx - 0.75, 1.75, fz2 - 0.6],
        [fx + 0.75, 1.95, z1 - 0.2],
        dark_stone(),
    );
    block(
        world,
        [fx - 0.5, 1.95, fz2 - 0.35],
        [fx + 0.5, 2.3, z1 - 0.2],
        dark_stone(),
    );
    block(
        world,
        [fx - 0.25, 2.3, fz2 - 0.2],
        [fx + 0.25, 4.4, fz2 + 0.3],
        stone(),
    );
    // The anvil on its stump, a quench tub, the bellows' frame beside the forge.
    block(
        world,
        [fx - 0.25, 0.0, -0.75],
        [fx + 0.25, 0.55, -0.35],
        timber(),
    );
    block(
        world,
        [fx - 0.33, 0.55, -0.68],
        [fx + 0.33, 0.8, -0.42],
        iron(),
    );
    block(world, [fx + 1.0, 0.0, 0.3], [fx + 1.6, 0.55, 0.9], timber());
    block(
        world,
        [fx - 1.6, 0.4, fz2 - 0.3],
        [fx - 0.75, 0.75, fz2 + 0.4],
        StandardMaterial::hex(0x3a2a1e).with_roughness(0.7),
    );
    let coals = DVec3::new(fx, 0.82, fz2);
    if kept {
        world.spawn((
            engine_fire::forge((DVec3::new(fx, 4.4, fz2 + 0.05) - coals).as_vec3()),
            Transform::from_translation(coals),
        ));
    } else {
        glow(
            world,
            "smithy forge",
            [fx - 0.3, 0.82, fz2 - 0.25],
            [fx + 0.3, 0.92, fz2 + 0.25],
            [fx, 1.2, fz2 - 0.5],
            900.0,
        );
    }

    // The lane: packed earth.
    world.spawn((
        Transform::from_xyz(0.0, -0.01, 0.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [400.0, 400.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x3d352b).with_roughness(0.95),
        ),
    ));
    // The cottage's door and windows, open to the evening.
    for (c, rot, half) in [
        ([-1.75, 1.0, -hz - 0.2], Quat::IDENTITY, [0.45, 1.0]),
        ([1.1, 1.45, -hz - 0.2], Quat::IDENTITY, [0.5, 0.45]),
        (
            [-hx - 0.2, 1.45, 0.0],
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            [0.5, 0.45],
        ),
    ] {
        world.spawn((
            Transform::from_xyz(c[0], c[1], c[2]).with_rotation(rot),
            Portal {
                kind: if half[1] > 0.9 {
                    PortalKind::Door
                } else {
                    PortalKind::Window
                },
                half_size: Vec2::new(half[0], half[1]),
                open: 1.0,
                glass: 0.0,
                front: "cottage.kitchen".into(),
                back: String::new(),
            },
        ));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "screenshots/hearths".into());
    let kept = args.get(2).is_none_or(|m| m != "before");
    let only: Option<Vec<String>> = args
        .get(3)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.split(',').map(str::to_string).collect());
    let size: Vec<u32> = args
        .get(4)
        .map(|s| s.split('x').filter_map(|n| n.parse().ok()).collect())
        .filter(|s: &Vec<u32>| s.len() == 2)
        .unwrap_or_else(|| vec![1280, 720]);
    let film: Option<(String, usize)> = std::env::var("HEARTH_FILM").ok().and_then(|s| {
        let (a, b) = s.split_once(':')?;
        Some((a.to_string(), b.parse().ok()?))
    });
    std::fs::create_dir_all(&out).expect("output directory");
    let wanted = |key: &str| only.as_ref().is_none_or(|o| o.iter().any(|k| k == key));

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = size[0];
        w.height = size[1];
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 30.0,
        });
    app.add_plugins((RenderPlugin, WorldPlugin, FirePlugin, SmokePlugin));
    // Step smoke on the spot: the evening below is simulated far faster than real time, and a
    // background step lands when its worker is done.
    app.world
        .resource_mut::<engine_smoke::SmokeSettings>()
        .background = false;
    // Experiments: SMOKE_TURB, SMOKE_DIFF, SMOKE_VORT override the smoke's eddies, mixing
    // and swirl.
    {
        let get = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<f32>().ok());
        let mut s = app.world.resource_mut::<engine_smoke::SmokeSettings>();
        if let Some(v) = get("SMOKE_TURB") {
            s.turbulence = v;
        }
        if let Some(v) = get("SMOKE_DIFF") {
            s.diffusion_m2_s = v;
        }
        if let Some(v) = get("SMOKE_VORT") {
            s.vorticity = v;
        }
        if let Some(v) = get("SMOKE_DETAIL") {
            s.detail = v;
        }
    }
    if let Some(r) = std::env::var("HEARTH_FINE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
    {
        app.world
            .resource_mut::<engine_smoke::SmokeSettings>()
            .fine_below_radius_m = r;
    }
    {
        let mut weather = app.world.resource_mut::<engine_world::WeatherState>();
        weather.temperature_c = 8.0;
        // A still evening: a breath of air from the west.
        weather.wind = Vec3::new(1.4, 0.0, 0.5);
        // After sunset, under a clear sky: still, stable air (smoke's Pasquill class F).
        weather.sun_direction = Vec3::new(0.6, -0.08, -0.8).normalize();
        weather.cloud_cover = 0.15;
        weather.humidity = 0.85;
    }
    if let Some(k) = std::env::var("HEARTH_SMOKE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
    {
        app.world
            .resource_mut::<engine_fire::FireSettings>()
            .smoke_yield *= k;
    }
    spawn_village(&mut app.world, kept);
    // Late dusk under a bright moon.
    let to_moon = Vec3::new(-0.5, 0.45, -0.6).normalize();
    app.world.spawn((
        DirectionalLight {
            color: [0.7, 0.8, 1.0],
            illuminance: 4.0,
            ..Default::default()
        },
        Transform::default().looking_at(-to_moon.as_dvec3(), Vec3::Y),
    ));
    let camera = app
        .world
        .spawn((Camera::default(), Transform::from_xyz(0.0, 2.0, -12.0)))
        .id();

    // Simulate without drawing until the plumes stand (far faster on a software GPU).
    let render = app
        .world
        .resource_mut::<Schedules>()
        .remove(Render)
        .expect("render schedule");
    app.world
        .resource_mut::<Schedules>()
        .insert(Schedule::new(Render));
    let started = std::time::Instant::now();
    let steps = (WARMUP_S * 30.0) as usize;
    app.update_n(steps);
    eprintln!(
        "simulated {WARMUP_S} s in {:.0} s",
        started.elapsed().as_secs_f32()
    );
    {
        let smoke = app.world.resource::<engine_smoke::SmokeDomains>();
        eprintln!(
            "smoke: {} volumes, {:.3} kg aloft",
            smoke.list.len(),
            smoke.mass_kg()
        );
        for d in &smoke.list {
            let dom = &d.domain;
            let (mut peak, mut at) = (0.0f32, 0usize);
            for (i, v) in dom.voxels.iter().enumerate() {
                if v.density > peak {
                    (peak, at) = (v.density, i);
                }
            }
            let (nx, ny) = (dom.dims.x as usize, dom.dims.y as usize);
            let cell = [at % nx, (at / nx) % ny, at / (nx * ny)];
            eprintln!(
                "  volume at {:.1?}, {:?} cells of {} m, densest {:.2e} kg/m³ at cell {cell:?}",
                dom.origin, dom.dims, dom.cell, peak
            );
            if std::env::var("HEARTH_PROFILE").is_ok() {
                let nz = dom.dims.z as usize;
                for y in (0..ny).step_by(2) {
                    let (mut m, mut sum, mut at) = (0.0f32, 0.0f32, (0, 0));
                    for z in 0..nz {
                        for x in 0..nx {
                            let v = dom.voxels[x + nx * (y + ny * z)].density;
                            sum += v;
                            if v > m {
                                (m, at) = (v, (x, z));
                            }
                        }
                    }
                    eprintln!(
                        "    y {y:2}: max {m:.1e} at {at:?}, layer {:.2} g",
                        sum * dom.cell.powi(3) * 1000.0
                    );
                }
            }
        }
        let mut fires = app.world.query::<(&Name, &engine_fire::Burning)>();
        for (name, b) in fires.iter(&app.world) {
            eprintln!(
                "{name:?}: flames {:.2}, coals {:.2}, {:.1} kW",
                b.intensity,
                b.glow,
                b.hrr_w / 1000.0
            );
        }
    }
    app.world.resource_mut::<Schedules>().insert(render);
    let ev_shift: f32 = std::env::var("HEARTH_EV")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let aim = |app: &mut App, eye: [f64; 3], target: [f64; 3], ev100: f32| {
        *app.world.get_mut::<Transform>(camera).expect("camera") =
            Transform::from_translation(DVec3::from_array(eye))
                .looking_at(DVec3::from_array(target), Vec3::Y);
        app.world
            .get_mut::<Camera>(camera)
            .expect("camera")
            .exposure = Exposure::Manual {
            ev100: ev100 + ev_shift,
        };
    };
    let check_gpu = |app: &App| {
        if let Some(d) = app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU: {}", d.0);
            std::process::exit(1);
        }
    };
    if let Some((key, frames)) = film {
        let (_, eye, target, ev) = VIEWS
            .iter()
            .find(|(k, ..)| *k == key)
            .expect("a view to film");
        aim(&mut app, *eye, *target, *ev);
        app.update_n(20);
        check_gpu(&app);
        for i in 0..frames {
            app.update();
            let path = format!("{out}/film{i:04}.png");
            if let Err(e) = capture_now(&mut app.world, &path) {
                eprintln!("{path}: {e}");
            }
        }
        eprintln!("filmed {frames} frames of {key}");
        return;
    }
    for (key, eye, target, ev) in VIEWS {
        if !wanted(key) {
            continue;
        }
        aim(&mut app, *eye, *target, *ev);
        let started = std::time::Instant::now();
        app.update_n(12);
        check_gpu(&app);
        let path = format!("{out}/{key}.png");
        match capture_now(&mut app.world, &path) {
            Ok(_) => eprintln!("{path} ({:.1} s)", started.elapsed().as_secs_f32()),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
}
