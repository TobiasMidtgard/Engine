//! Villagers fighting a fire with buckets, rendered into PNGs without a window: a cart of
//! firewood and a woodpile burn in a yard at dusk, and from 35 s four villagers throw
//! buckets at them. Each bucket of water knocks the flames down in a burst of steam; two put
//! out the woodpile, the cart takes many and flares back between them.
//!
//! ```text
//! cargo run -p showcase --example buckets --release -- [out_dir] [before|after] [stages] [views] [size]
//! ```
//!
//! `before` throws the same buckets for show (as the Valley's villagers did: the water did
//! nothing); `after` (the default) throws them at the fire (`fire.douse`). `stages` is a
//! comma-separated list of seconds to take pictures at (default 34,37,52,90); `views` a
//! subset of: yard, cart (default all); `size` WxH (default 1280x720). `BUCKETS_FILM=34:300`
//! films 300 frames of the yard from 34 s, as `film0000.png` on. `BUCKETS_EV` shifts the
//! exposure.

use engine::assets::Assets;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_fire::douse::DouseStats;
use engine_fire::props::woodpile;
use engine_fire::{
    BurnTime, Burning, Charring, FireCommand, FireCommands, FirePlugin, FlameShape, FuelPatch,
    PatchShape,
};
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_smoke::SmokePlugin;
use engine_world::{BurnState, Combustible, WorldPlugin};

/// The cart of firewood and the woodpile by the barn.
const CART: [f64; 3] = [1.5, 0.0, 0.0];
const CRATES: [f64; 3] = [-3.2, 0.0, 0.6];
/// When the first bucket flies, s.
const FIRST: f32 = 35.0;
/// A bucket's flight from the hands to the fire, s.
const FLIGHT: f32 = 0.55;
/// Water in a bucket, kg.
const BUCKET_KG: f32 = 10.0;

/// (key, eye, target, exposure EV100).
const VIEWS: &[(&str, [f64; 3], [f64; 3], f32)] = &[
    ("yard", [-5.5, 2.3, -9.5], [-0.6, 1.0, 0.3], 1.5),
    ("cart", [4.8, 1.7, -4.6], [1.4, 1.0, 0.0], 2.0),
];

fn timber() -> StandardMaterial {
    StandardMaterial::hex(0x6b4a2c).with_roughness(0.85)
}

fn block(world: &mut World, c: [f64; 3], size: [f32; 3], mat: StandardMaterial) -> Entity {
    world
        .spawn((
            Transform::from_xyz(c[0], c[1], c[2]),
            MeshRenderer::new(Shape::Cuboid { size }, mat),
        ))
        .id()
}

/// A stack of split firewood that is already well alight, `kg` of it in a box `size` with
/// its base at `at`; `intensity` how fully it burns when the villagers come.
fn burns(world: &mut World, at: [f64; 3], size: [f32; 3], kg: f32, intensity: f32) -> Entity {
    let material = world.resource_scope(|_, mut images: Mut<Assets<Image>>| {
        engine_fire::props::firewood_material(&mut images)
    });
    let mesh = world
        .resource_mut::<Assets<Mesh>>()
        .add(woodpile(Vec3::from_array(size), kg.to_bits() as u64));
    let faces = 2.0 * (size[0] * size[1] + size[1] * size[2] + size[0] * size[2]);
    world
        .spawn((
            Transform::from_xyz(at[0], at[1], at[2]),
            MeshRenderer::new(mesh, material),
            Combustible {
                fuel_kg: kg,
                moisture: 0.1,
                ignition_c: 300.0,
                temperature_c: 900.0,
                state: BurnState::Burning,
            },
            Burning {
                fuel0_kg: kg,
                intensity,
                glow: 1.0,
                char: 0.1,
                ..Default::default()
            },
            BurnTime::wood(kg, faces),
            FlameShape {
                radius: (size[0].max(size[2]) * 0.5).max(0.3),
                height: (1.0 + kg / 60.0).min(2.6),
                offset: [0.0, size[1] * 0.4, 0.0],
            },
            Charring {
                shrink: 0.05,
                char_secs: 40.0,
                ..Default::default()
            },
        ))
        .id()
}

/// A villager with a bucket: where it stands, what it throws at, and when.
#[derive(Component)]
struct Thrower {
    at: DVec3,
    target: DVec3,
    times: Vec<f32>,
}

/// A bucket's water in the air.
#[derive(Component)]
struct Slug {
    from: DVec3,
    to: DVec3,
    thrown: f32,
    /// Its drops: lag behind the front (s) and size (m).
    drops: Vec<(Entity, f32)>,
    real: bool,
}

fn spawn_yard(world: &mut World) {
    // Packed earth: the yard doesn't burn.
    world.spawn((
        Name::new("Yard"),
        Transform::from_xyz(0.0, 0.0, 0.0),
        FuelPatch::firebreak(PatchShape::Disc { radius: 40.0 }),
    ));
    block(
        world,
        [0.0, 0.005, 0.0],
        [30.0, 0.01, 20.0],
        StandardMaterial::hex(0x5a4c3c).with_roughness(1.0),
    );
    // A barn's wall behind, a fence to the side.
    block(
        world,
        [0.0, 2.0, 5.0],
        [16.0, 4.0, 0.4],
        StandardMaterial::hex(0x7a6650).with_roughness(0.9),
    );
    for k in 0..9 {
        block(
            world,
            [-8.0, 0.55, -4.0 + k as f64 * 1.2],
            [0.1, 1.1, 0.1],
            timber(),
        );
    }
    block(world, [-8.0, 0.9, 0.8], [0.06, 0.1, 9.8], timber());
    // The cart: a load of firewood on a plank bed between two wheels, burning.
    let bed = burns(
        world,
        [CART[0], 0.58, CART[2]],
        [2.0, 0.65, 1.15],
        160.0,
        0.9,
    );
    world.entity_mut(bed).insert(Name::new("Cart of firewood"));
    block(
        world,
        [CART[0], 0.54, CART[2]],
        [2.2, 0.08, 1.3],
        StandardMaterial::hex(0x4a3420).with_roughness(0.9),
    );
    for dz in [-0.72, 0.72] {
        world.spawn((
            Transform::from_xyz(CART[0] - 0.1, 0.5, CART[2] + dz)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.5,
                    height: 0.08,
                    segments: 24,
                },
                StandardMaterial::hex(0x3d2a18).with_roughness(0.9),
            ),
        ));
    }
    for dz in [-0.3, 0.3] {
        block(
            world,
            [CART[0] - 2.0, 0.5, CART[2] + dz],
            [1.9, 0.07, 0.07],
            timber(),
        );
    }
    // A woodpile by the barn, caught from the cart.
    let pile = burns(world, CRATES, [1.1, 0.75, 0.7], 22.0, 0.7);
    world.entity_mut(pile).insert(Name::new("Woodpile"));
    // The well they draw from.
    block(
        world,
        [-1.0, 0.45, -6.5],
        [1.2, 0.9, 1.2],
        StandardMaterial::hex(0x6e6a62).with_roughness(0.95),
    );
    // The villagers: dark stand-ins, each with its throws.
    let throwers = [
        ([-3.2, -2.5], CRATES, vec![FIRST, FIRST + 7.0]),
        (
            [-0.8, -2.3],
            CART,
            (0..10).map(|k| FIRST + 1.0 + k as f32 * 7.5).collect(),
        ),
        (
            [3.8, -2.0],
            CART,
            (0..10).map(|k| FIRST + 3.5 + k as f32 * 7.5).collect(),
        ),
        (
            [1.6, -3.0],
            CART,
            (0..10).map(|k| FIRST + 6.0 + k as f32 * 7.5).collect(),
        ),
    ];
    for (k, (xz, target, times)) in throwers.into_iter().enumerate() {
        let at = DVec3::new(xz[0], 0.9, xz[1]);
        world.spawn((
            Name::new(format!("Villager {}", k + 1)),
            Transform::from_translation(at),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.23,
                    height: 1.75,
                    segments: 16,
                },
                StandardMaterial::hex(0x3a332c).with_roughness(0.9),
            ),
            Thrower {
                at,
                target: DVec3::new(target[0], 0.9, target[2]),
                times,
            },
        ));
    }
}

/// Throw each villager's buckets when their times come.
fn throw(
    mut commands: Commands,
    time: Res<Time>,
    throwers: Query<&Thrower>,
    real: Res<Real>,
    mut last: Local<f32>,
) {
    let t = time.elapsed_secs();
    let water = StandardMaterial::hex(0xc8dcea)
        .with_alpha(0.45)
        .with_roughness(0.05);
    for th in &throwers {
        for &at in &th.times {
            if at > *last && at <= t {
                let to_fire = (th.target - th.at).normalize();
                let from = th.at + DVec3::Y * 0.25 + to_fire * 0.35;
                // It lands on the near side of the fire's middle.
                let to = th.target - to_fire * 0.3;
                let drops = (0..9)
                    .map(|i| {
                        let size = 0.16 - i as f32 * 0.012;
                        let e = commands
                            .spawn((
                                Transform::from_translation(from),
                                MeshRenderer::new(
                                    Shape::Sphere {
                                        radius: size,
                                        segments: 10,
                                    },
                                    water,
                                )
                                .without_shadows(),
                            ))
                            .id();
                        (e, i as f32 * 0.018)
                    })
                    .collect();
                commands.spawn(Slug {
                    from,
                    to,
                    thrown: at,
                    drops,
                    real: real.0,
                });
            }
        }
    }
    *last = t;
}

#[derive(Resource)]
struct Real(bool);

/// Fly the water; where it lands, douse the fire (or, before, just let it vanish).
fn fly(
    mut commands: Commands,
    time: Res<Time>,
    slugs: Query<(Entity, &Slug)>,
    mut transforms: Query<&mut Transform>,
    mut fire: ResMut<FireCommands>,
) {
    let t = time.elapsed_secs();
    for (e, s) in &slugs {
        let mut all_down = true;
        for (k, (drop, lag)) in s.drops.iter().enumerate() {
            let u = ((t - s.thrown - lag) / FLIGHT).clamp(0.0, 1.0) as f64;
            if u < 1.0 {
                all_down = false;
            }
            // A low arc, spreading as it goes.
            let spread = u * 0.25 * (k as f64 * 2.4).sin();
            let p = s.from.lerp(s.to, u)
                + DVec3::Y * (4.0 * 0.6 * u * (1.0 - u))
                + DVec3::new(spread, 0.0, spread * 0.5);
            if let Ok(mut tr) = transforms.get_mut(*drop) {
                tr.translation = p;
                tr.scale = Vec3::new(1.0 + u as f32 * 0.6, 1.0, 1.0 + u as f32 * 0.6);
            }
        }
        if all_down {
            if s.real {
                fire.0.push(FireCommand::Douse {
                    at: s.to,
                    radius: 0.8,
                    water_kg: BUCKET_KG,
                });
            }
            for (d, _) in &s.drops {
                commands.entity(*d).despawn();
            }
            commands.entity(e).despawn();
        }
    }
}

fn report(world: &mut World, t: f32) {
    let mut q = world.query::<(&Name, &Burning, &Combustible)>();
    let mut line = format!("{t:5.1} s:");
    for (n, b, c) in q.iter(world) {
        line += &format!(
            " {}: flames {:.2} {:.0} kW water {:.1} kg fuel {:.0} kg {:.0} °C;",
            n.as_str(),
            b.intensity,
            b.hrr_w / 1000.0,
            b.water_kg,
            c.fuel_kg,
            c.temperature_c
        );
    }
    let s = world.resource::<DouseStats>();
    line += &format!(" buckets {} steam {:.1} kg", s.count, s.steam_kg);
    eprintln!("{line}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "screenshots/buckets".into());
    let real = args.get(2).is_none_or(|m| m != "before");
    let stages: Vec<f32> = args
        .get(3)
        .filter(|s| !s.is_empty() && *s != "default")
        .map(|s| s.split(',').filter_map(|n| n.parse().ok()).collect())
        .unwrap_or_else(|| vec![34.0, 37.0, 52.0, 90.0]);
    let only: Option<Vec<String>> = args
        .get(4)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.split(',').map(str::to_string).collect());
    let size: Vec<u32> = args
        .get(5)
        .map(|s| s.split('x').filter_map(|n| n.parse().ok()).collect())
        .filter(|s: &Vec<u32>| s.len() == 2)
        .unwrap_or_else(|| vec![1280, 720]);
    let film: Option<(f32, usize)> = std::env::var("BUCKETS_FILM").ok().and_then(|s| {
        let (a, b) = s.split_once(':')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    });
    let ev_shift: f32 = std::env::var("BUCKETS_EV")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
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
    app.insert_resource(Real(real));
    app.add_systems(Update, (throw, fly).chain());
    {
        let mut weather = app.world.resource_mut::<engine_world::WeatherState>();
        weather.temperature_c = 12.0;
        weather.wind = Vec3::new(1.0, 0.0, 0.6);
        // Just after sunset.
        weather.sun_direction = Vec3::new(0.6, -0.05, -0.8).normalize();
        weather.cloud_cover = 0.2;
        weather.humidity = 0.7;
    }
    spawn_yard(&mut app.world);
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
    app.update_n(2);
    // Simulate without drawing between the pictures.
    let render = app
        .world
        .resource_mut::<Schedules>()
        .remove(Render)
        .expect("render schedule");
    app.world
        .resource_mut::<Schedules>()
        .insert(Schedule::new(Render));
    let mut render = Some(render);
    let mut next_report = 0.0f32;
    let mut run_to = |app: &mut App, until: f32| {
        while app.world.resource::<Time>().elapsed_secs() + 1e-3 < until {
            app.update();
            let t = app.world.resource::<Time>().elapsed_secs();
            if t >= next_report {
                report(&mut app.world, t);
                next_report += 2.0;
            }
        }
    };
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
    let drawing = |app: &mut App, render: &mut Option<Schedule>| {
        if let Some(r) = render.take() {
            app.world.resource_mut::<Schedules>().insert(r);
        }
    };
    if let Some((at, frames)) = film {
        // The last few seconds drawn, so the smoke and the exposure have settled.
        run_to(&mut app, at - 0.7);
        drawing(&mut app, &mut render);
        let (_, eye, target, ev) = VIEWS[0];
        aim(&mut app, eye, target, ev);
        app.update_n(20);
        if let Some(d) = app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU: {}", d.0);
            std::process::exit(1);
        }
        for i in 0..frames {
            app.update();
            let path = format!("{out}/film{i:04}.png");
            if let Err(e) = capture_now(&mut app.world, &path) {
                eprintln!("{path}: {e}");
            }
        }
        let now = app.world.resource::<Time>().elapsed_secs();
        report(&mut app.world, now);
        eprintln!("filmed {frames} frames");
        return;
    }
    for at in stages {
        run_to(&mut app, at - 0.4);
        for (key, eye, target, ev) in VIEWS {
            if !wanted(key) {
                continue;
            }
            drawing(&mut app, &mut render);
            aim(&mut app, *eye, *target, *ev);
            let started = std::time::Instant::now();
            app.update_n(12);
            if let Some(d) = app.world.get_resource::<RenderDisabled>() {
                eprintln!("no GPU: {}", d.0);
                std::process::exit(1);
            }
            let path = format!("{out}/{:03}s_{key}.png", at as u32);
            match capture_now(&mut app.world, &path) {
                Ok(_) => eprintln!("{path} ({:.1} s)", started.elapsed().as_secs_f32()),
                Err(e) => eprintln!("{path}: {e}"),
            }
        }
        // Back to simulating only.
        if render.is_none() {
            let r = app
                .world
                .resource_mut::<Schedules>()
                .remove(Render)
                .expect("render schedule");
            app.world
                .resource_mut::<Schedules>()
                .insert(Schedule::new(Render));
            render = Some(r);
        }
        let now = app.world.resource::<Time>().elapsed_secs();
        report(&mut app.world, now);
    }
}
