//! A village lane at night, rendered into PNGs without a window: lanterns on posts, a watchman
//! walking the lane with a torch, candles and a lantern on a bench, a torch dropped in the
//! grass, and the middle lantern knocked off its post. `before` builds the lights as the Valley
//! did (glowing boxes and lamps, nothing burns); `after` with [`engine_fire::lamps`]: real
//! small flames that lean into the air, a torch that flares as it is carried and smokes, a
//! dropped torch that lights the grass, a lantern that breaks and spills its oil burning.
//!
//! ```text
//! cargo run -p showcase --example lamps --release -- [out_dir] [before|after] [views] [size]
//! ```
//!
//! `views` is a comma-separated subset of: lane, lantern, bench, torch, grass, spill (default
//! all); `size` the pictures' size, WxH (default 1280x720). `LAMPS_FILM=lane:180` films 180
//! frames (6 s at 30 a second) of one view, as `film0000.png` on, in place of the stills; the
//! middle lantern falls a second into the film (at `LAMPS_FALL` seconds otherwise); in the
//! torch film the watchman stands a moment and then sets off (`LAMPS_WALK_FROM`).

use engine_core::math::smoothstep;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_fire::lamps::{Lamp, LampState, lamp_meshes};
use engine_fire::{FirePlugin, FuelPatch, PatchShape};
use engine_render::prelude::*;
use engine_render::{LampFlicker, RenderDisabled, capture_now};
use engine_smoke::SmokePlugin;
use engine_world::WorldPlugin;

/// Seconds of night before the first picture.
const WARMUP_S: f32 = 4.0;
/// Lantern posts along the lane (x), on its far side (z).
const POSTS: [f64; 3] = [-6.0, 0.0, 6.0];
const POST_Z: f64 = 2.6;
/// Where the lanterns hang.
const HOOK_Y: f64 = 2.15;
/// The watchman walks between these x, along z = 0.6.
const WALK: (f64, f64) = (-7.0, 7.0);
const WALK_M_S: f64 = 1.3;
/// The bench with candles and a lantern.
const BENCH: [f64; 3] = [-3.2, 0.0, 3.4];
/// The torch dropped in the grass.
const DROPPED: [f64; 3] = [3.5, 0.0, -1.6];

/// (key, eye, target, exposure EV100); "torch" follows the watchman.
const VIEWS: &[(&str, [f64; 3], [f64; 3], f32)] = &[
    ("lane", [-10.0, 1.7, -5.5], [1.0, 1.3, 1.8], 0.5),
    ("lantern", [-1.4, 1.9, 0.6], [0.0, 2.1, POST_Z], 1.0),
    ("bench", [-4.4, 1.2, 1.9], [BENCH[0], 0.55, BENCH[2]], 0.5),
    ("torch", [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 1.0),
    (
        "grass",
        [1.4, 1.3, -3.8],
        [DROPPED[0], 0.2, DROPPED[2]],
        2.5,
    ),
    ("spill", [-2.2, 1.6, -0.4], [0.0, 0.1, POST_Z - 0.6], 3.5),
];

fn timber() -> StandardMaterial {
    StandardMaterial::hex(0x5e4329).with_roughness(0.85)
}

fn block(world: &mut World, c: [f64; 3], size: [f32; 3], mat: StandardMaterial) -> Entity {
    world
        .spawn((
            Transform::from_xyz(c[0], c[1], c[2]),
            MeshRenderer::new(Shape::Cuboid { size }, mat),
        ))
        .id()
}

/// The old way: a glowing box and a lamp.
fn glow(world: &mut World, at: [f64; 3], size: f32, lm: f32, flicker: LampFlicker) -> Entity {
    block(
        world,
        at,
        [size, size * 1.6, size],
        StandardMaterial::hex(0x3a2a18).with_emissive([1.0, 0.66, 0.32], 3.0),
    );
    world
        .spawn((
            Transform::from_xyz(at[0], at[1], at[2]),
            PointLight {
                color: [1.0, 0.64, 0.32],
                intensity_lm: lm,
                range: 8.0,
                radius: 0.05,
            },
            flicker,
        ))
        .id()
}

/// Who carries the torch (a dark stand-in figure) and what he carries.
#[derive(Component)]
struct Watchman {
    torch: Entity,
}

/// The lantern that falls, and when.
#[derive(Component)]
struct Falls {
    at_s: f32,
    vy: f64,
}

fn spawn_lane(world: &mut World, real: bool) {
    let meshes = lamp_meshes(world);
    // The lane: packed earth between the verges.
    block(
        world,
        [0.0, 0.005, 0.6],
        [24.0, 0.01, 2.6],
        StandardMaterial::hex(0x4a3f33).with_roughness(1.0),
    );
    // Fuel: the verges are short grass wet with the evening's dew, the lane bare earth.
    world.spawn((
        Name::new("Dewy verges"),
        Transform::from_xyz(0.0, 0.0, 0.6),
        FuelPatch::grass(PatchShape::Disc { radius: 40.0 })
            .with_load(0.25)
            .with_moisture(0.16),
    ));
    world.spawn((
        Name::new("The lane (bare earth)"),
        Transform::from_xyz(0.0, 0.0, 0.6),
        FuelPatch::firebreak(PatchShape::Rect {
            half_extents: [12.0, 1.3],
        })
        .with_priority(10),
    ));
    // A low stone wall behind the posts, a cottage's front beyond it.
    block(
        world,
        [0.0, 0.4, POST_Z + 1.5],
        [24.0, 0.8, 0.45],
        StandardMaterial::hex(0x6e6a62).with_roughness(0.95),
    );
    block(
        world,
        [-3.0, 2.0, POST_Z + 5.0],
        [8.0, 4.0, 0.4],
        StandardMaterial::hex(0x77716a).with_roughness(0.95),
    );
    let glass = StandardMaterial::hex(0xe0c08a)
        .with_alpha(0.3)
        .with_roughness(0.1)
        .with_emissive([1.0, 0.72, 0.42], 0.35);
    let iron = StandardMaterial::hex(0x2b2b2d)
        .with_roughness(0.5)
        .with_metallic(0.8);
    for (k, x) in POSTS.into_iter().enumerate() {
        block(world, [x, 1.25, POST_Z], [0.12, 2.5, 0.12], timber());
        block(world, [x, 2.42, POST_Z - 0.2], [0.07, 0.07, 0.5], timber());
        let hook = [x, HOOK_Y, POST_Z - 0.4];
        if real {
            let mut e = world.spawn((
                Name::new(format!("Lane lantern {}", k + 1)),
                Lamp::lantern(),
                Transform::from_xyz(hook[0], hook[1], hook[2]),
                MeshRenderer::new(meshes.lantern, iron),
            ));
            if k == 1 {
                e.insert(Falls {
                    at_s: std::env::var("LAMPS_FALL")
                        .ok()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(9.0),
                    vy: 0.0,
                });
            }
            let lantern = e.id();
            let pane = world
                .spawn((
                    Transform::default(),
                    MeshRenderer::new(meshes.lantern_glass, glass).without_shadows(),
                ))
                .id();
            world.entity_mut(lantern).add_child(pane);
        } else {
            glow(
                world,
                [hook[0], hook[1] + 0.14, hook[2]],
                0.16,
                160.0,
                LampFlicker::lantern().with_seed(k as u32 * 77),
            );
        }
    }
    // The bench: three candles and a lantern standing on it.
    block(
        world,
        [BENCH[0], 0.42, BENCH[2]],
        [1.6, 0.08, 0.42],
        StandardMaterial::hex(0x6b5034).with_roughness(0.8),
    );
    for dx in [-0.65, 0.65] {
        block(
            world,
            [BENCH[0] + dx, 0.19, BENCH[2]],
            [0.08, 0.38, 0.36],
            timber(),
        );
    }
    for (i, dx) in [-0.5f64, -0.38, -0.2].into_iter().enumerate() {
        let at = [BENCH[0] + dx, 0.46, BENCH[2] - 0.05 + i as f64 * 0.04];
        if real {
            world.spawn((
                Name::new("Bench candle"),
                Lamp::candle(),
                Transform::from_xyz(at[0], at[1], at[2]),
                MeshRenderer::new(
                    meshes.candle,
                    StandardMaterial::hex(0xeadcb8)
                        .with_roughness(0.6)
                        .with_subsurface(0.6),
                ),
            ));
        } else {
            block(
                world,
                [at[0], at[1] + 0.075, at[2]],
                [0.022, 0.15, 0.022],
                StandardMaterial::hex(0xeadcb8),
            );
            glow(
                world,
                [at[0], at[1] + 0.17, at[2]],
                0.012,
                13.0,
                LampFlicker::candle().with_seed(i as u32 * 31),
            );
        }
    }
    let on_bench = [BENCH[0] + 0.35, 0.46, BENCH[2]];
    if real {
        let lantern = world
            .spawn((
                Name::new("Bench lantern"),
                Lamp::lantern(),
                Transform::from_xyz(on_bench[0], on_bench[1], on_bench[2]),
                MeshRenderer::new(meshes.lantern, iron),
            ))
            .id();
        let pane = world
            .spawn((
                Transform::default(),
                MeshRenderer::new(meshes.lantern_glass, glass).without_shadows(),
            ))
            .id();
        world.entity_mut(lantern).add_child(pane);
    } else {
        glow(
            world,
            [on_bench[0], on_bench[1] + 0.12, on_bench[2]],
            0.16,
            160.0,
            LampFlicker::lantern().with_seed(5),
        );
    }
    // The watchman and his torch.
    let torch = if real {
        world
            .spawn((
                Name::new("Watchman's torch"),
                Lamp::torch(),
                Transform::from_xyz(WALK.0, 1.0, 0.6),
                MeshRenderer::new(meshes.torch, timber()),
            ))
            .id()
    } else {
        let stick = block(
            world,
            [WALK.0, 1.3, 0.6],
            [0.04, 0.6, 0.04],
            StandardMaterial::hex(0x1a120c).with_emissive([1.0, 0.5, 0.2], 0.0),
        );
        world.entity_mut(stick).insert((
            PointLight {
                color: [1.0, 0.56, 0.24],
                intensity_lm: 320.0,
                range: 10.0,
                radius: 0.08,
            },
            LampFlicker::torch().with_seed(9),
        ));
        stick
    };
    world.spawn((
        Name::new("Watchman"),
        Watchman { torch },
        Transform::from_xyz(WALK.0, 0.9, 0.6),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.24,
                height: 1.8,
                segments: 16,
            },
            StandardMaterial::hex(0x2a2622).with_roughness(0.9),
        ),
    ));
    // A torch lying in the grass by the lane.
    if real {
        world.spawn((
            Name::new("Dropped torch"),
            Lamp::torch(),
            Transform::from_xyz(DROPPED[0] + 0.5, 0.05, DROPPED[2])
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            MeshRenderer::new(meshes.torch, timber()),
        ));
    } else {
        block(
            world,
            [DROPPED[0], 0.05, DROPPED[2]],
            [0.6, 0.04, 0.04],
            StandardMaterial::hex(0x1a120c).with_emissive([1.0, 0.5, 0.2], 2.0),
        );
    }
}

/// Where the watchman is at `t` seconds: walking the lane up and back.
fn walker_x(t: f64) -> (f64, f64) {
    // He stands at the lane's end until `LAMPS_WALK_FROM` seconds (the torch film shows his
    // torch burning low while he waits, then flaring as he sets off).
    let from: f64 = std::env::var("LAMPS_WALK_FROM")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let t = (t - from).max(0.0);
    let span = WALK.1 - WALK.0;
    let s = (t * WALK_M_S).rem_euclid(2.0 * span);
    if s < span {
        (WALK.0 + s, 1.0)
    } else {
        (WALK.1 - (s - span), -1.0)
    }
}

/// Walk the watchman, his torch held out in his right hand and swaying with his step.
fn walk(time: Res<Time>, men: Query<(Entity, &Watchman)>, mut transforms: Query<&mut Transform>) {
    let t = time.elapsed_secs_f64();
    for (e, w) in &men {
        let (x, dir) = walker_x(t);
        if let Ok(mut tr) = transforms.get_mut(e) {
            tr.translation = DVec3::new(x, 0.9, 0.6);
        }
        // Two steps a second: the hand bobs and swings a little.
        let phase = t * std::f64::consts::TAU;
        let hand = DVec3::new(
            x + 0.3 * dir + 0.06 * phase.sin(),
            1.05 + 0.03 * (2.0 * phase).sin(),
            0.0,
        );
        if let Ok(mut tr) = transforms.get_mut(w.torch) {
            tr.translation = hand;
            // Held a little forward of upright.
            tr.rotation = Quat::from_rotation_z(-0.25 * dir as f32 + 0.05 * phase.sin() as f32);
        }
    }
}

/// Knock the lantern off its hook when its time comes, and let it fall.
fn fall(time: Res<Time>, mut q: Query<(&mut Transform, &mut Falls)>) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs() as f64;
    for (mut tr, mut f) in &mut q {
        if t < f.at_s || tr.translation.y <= 0.0 {
            continue;
        }
        // Knocked outward: it swings off the hook toward the lane as it drops.
        f.vy -= 9.81 * dt;
        tr.translation.y = (tr.translation.y + f.vy * dt).max(0.0);
        let fallen = smoothstep(0.0, HOOK_Y as f32, (HOOK_Y - tr.translation.y) as f32) as f64;
        tr.translation.z = POST_Z - 0.4 - 0.5 * fallen;
        tr.rotation = Quat::from_rotation_x(-1.2 * fallen as f32);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "screenshots/lamps".into());
    let real = args.get(2).is_none_or(|m| m != "before");
    let only: Option<Vec<String>> = args
        .get(3)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.split(',').map(str::to_string).collect());
    let size: Vec<u32> = args
        .get(4)
        .map(|s| s.split('x').filter_map(|n| n.parse().ok()).collect())
        .filter(|s: &Vec<u32>| s.len() == 2)
        .unwrap_or_else(|| vec![1280, 720]);
    let film: Option<(String, usize)> = std::env::var("LAMPS_FILM").ok().and_then(|s| {
        let (a, b) = s.split_once(':')?;
        Some((a.to_string(), b.parse().ok()?))
    });
    if film.as_ref().is_some_and(|(k, _)| k == "torch") && std::env::var("LAMPS_WALK_FROM").is_err()
    {
        // SAFETY: set before any thread starts.
        unsafe {
            std::env::set_var(
                "LAMPS_WALK_FROM",
                format!("{}", WARMUP_S + 20.0 / 30.0 + 1.5),
            );
            std::env::set_var("LAMPS_FALL", "1e9");
        }
    }
    if film.is_some() && std::env::var("LAMPS_FALL").is_err() {
        // SAFETY: set before any thread starts.
        unsafe { std::env::set_var("LAMPS_FALL", format!("{}", WARMUP_S + 20.0 / 30.0 + 1.0)) };
    }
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
    app.world
        .resource_mut::<engine_smoke::SmokeSettings>()
        .background = false;
    if let Some(v) = std::env::var("SMOKE_DETAIL")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        app.world
            .resource_mut::<engine_smoke::SmokeSettings>()
            .detail = v;
    }
    if std::env::var("SMOKE_OFF").is_ok() {
        app.world
            .resource_mut::<engine_smoke::SmokeSettings>()
            .enabled = false;
    }
    app.add_systems(Update, (walk, fall));
    {
        let mut weather = app.world.resource_mut::<engine_world::WeatherState>();
        weather.temperature_c = 8.0;
        // A breath of air from the west, a clear night after the moon has risen.
        weather.wind = Vec3::new(0.8, 0.0, 0.3);
        weather.sun_direction = Vec3::new(0.5, -0.6, -0.6).normalize();
        weather.cloud_cover = 0.1;
        weather.humidity = 0.95;
    }
    spawn_lane(&mut app.world, real);
    let to_moon = Vec3::new(-0.5, 0.45, -0.6).normalize();
    app.world.spawn((
        DirectionalLight {
            color: [0.7, 0.8, 1.0],
            illuminance: 1.5,
            ..Default::default()
        },
        Transform::default().looking_at(-to_moon.as_dvec3(), Vec3::Y),
    ));
    let camera = app
        .world
        .spawn((Camera::default(), Transform::from_xyz(0.0, 2.0, -12.0)))
        .id();

    // Simulate without drawing until the night is under way.
    let render = app
        .world
        .resource_mut::<Schedules>()
        .remove(Render)
        .expect("render schedule");
    app.world
        .resource_mut::<Schedules>()
        .insert(Schedule::new(Render));
    app.update_n((WARMUP_S * 30.0) as usize);
    app.world.resource_mut::<Schedules>().insert(render);
    let ev_shift: f32 = std::env::var("LAMPS_EV")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let aim = |app: &mut App, key: &str, eye: [f64; 3], target: [f64; 3], ev100: f32| {
        let (eye, target) = if key == "torch" {
            // Beside the watchman, a little ahead of him.
            let (x, dir) = walker_x(app.world.resource::<Time>().elapsed_secs_f64());
            (
                DVec3::new(x + 2.4 * dir, 1.5, -2.2),
                DVec3::new(x, 1.35, 0.5),
            )
        } else {
            (DVec3::from_array(eye), DVec3::from_array(target))
        };
        *app.world.get_mut::<Transform>(camera).expect("camera") =
            Transform::from_translation(eye).looking_at(target, Vec3::Y);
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
    let report = |app: &mut App| {
        let mut q = app.world.query::<(&Name, &Lamp, Option<&LampState>)>();
        for (name, l, s) in q.iter(&app.world) {
            eprintln!(
                "  {name:?}: lit {} broken {} vigor {:.2}",
                l.lit,
                l.broken,
                s.map_or(0.0, |s| s.vigor)
            );
        }
        let field = app.world.resource::<engine_fire::FireField>();
        eprintln!("  fire: {:?}", field.stats);
        if std::env::var("LAMPS_CELLS").is_ok() {
            for (p, c) in field.cells_near(DVec3::new(0.0, 0.0, POST_Z - 0.9), 1.6) {
                if c.kind == engine_fire::FuelKind::Accelerant {
                    eprintln!(
                        "    {:.2?} burn {:.2} fuel {:.3} load {:.3} glow {:.2} scorch {:.2} flame {:.2}",
                        p,
                        c.burn,
                        c.fuel,
                        c.load,
                        c.glow,
                        c.scorch,
                        c.flame_length()
                    );
                }
            }
        }
        for d in &app.world.resource::<engine_smoke::SmokeDomains>().list {
            eprintln!(
                "  smoke volume at {:.1?}: {:.3} kg, fastest {:.1} m/s",
                d.domain.center(),
                d.domain.mass_kg,
                d.domain.max_speed
            );
        }
    };
    if let Some((key, frames)) = film {
        let (_, eye, target, ev) = VIEWS
            .iter()
            .find(|(k, ..)| *k == key)
            .expect("a view to film");
        aim(&mut app, &key, *eye, *target, *ev);
        app.update_n(20);
        check_gpu(&app);
        for i in 0..frames {
            if key == "torch" {
                aim(&mut app, &key, *eye, *target, *ev);
            }
            app.update();
            let path = format!("{out}/film{i:04}.png");
            if let Err(e) = capture_now(&mut app.world, &path) {
                eprintln!("{path}: {e}");
            }
        }
        report(&mut app);
        eprintln!("filmed {frames} frames of {key}");
        return;
    }
    for (key, eye, target, ev) in VIEWS {
        if !wanted(key) {
            continue;
        }
        if *key == "spill" {
            // Until the lantern has lain broken a few seconds.
            let fall: f32 = std::env::var("LAMPS_FALL")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(9.0);
            while app.world.resource::<Time>().elapsed_secs() < fall + 4.0 {
                app.update();
            }
        }
        aim(&mut app, key, *eye, *target, *ev);
        let started = std::time::Instant::now();
        app.update_n(12);
        check_gpu(&app);
        let path = format!("{out}/{key}.png");
        match capture_now(&mut app.world, &path) {
            Ok(_) => eprintln!("{path} ({:.1} s)", started.elapsed().as_secs_f32()),
            Err(e) => eprintln!("{path}: {e}"),
        }
    }
    report(&mut app);
}
