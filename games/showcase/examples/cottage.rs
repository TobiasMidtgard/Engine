//! A thatched and a tiled cottage on a grass plot in the afternoon sun, rendered into PNGs
//! without a window: the village's houses ([`showcase::cottage`]) built around a game's plan,
//! for checking how they look.
//!
//! ```text
//! cargo run -p showcase --example cottage --release -- [out_dir] [size]
//! ```

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_world::WorldPlugin;
use showcase::cottage::{Cottage, CottageLook, CottagePlugin, HouseSpec, build_all};

/// A cottage around a room `inner` (along the front, deep) with 0.45 m walls, its hearth in
/// the back right corner.
fn plan(seed: u64, inner: [f32; 2], thatch: bool) -> HouseSpec {
    let mut s = showcase::cottage::plan(seed, Vec2::from(inner), 0.45, 2.6, thatch);
    let (hx, hz) = (inner[0] * 0.5, inner[1] * 0.5);
    s.door_at = Some(hx - 1.25);
    s.chimney_xz = Some(Vec2::new(hx - 0.675, -hz + 0.2));
    s.no_window = vec![(Vec2::new(hx - 0.65, -hz - 0.45), 1.0)];
    s
}

const VIEWS: &[(&str, [f64; 3], [f64; 3])] = &[
    ("front", [3.0, 1.7, 13.0], [0.0, 2.4, 0.0]),
    ("corner", [-11.0, 2.2, 9.5], [-1.0, 2.6, 0.0]),
    ("roof", [6.0, 9.5, 9.0], [0.0, 3.5, 0.0]),
    ("eaves", [-3.0, 1.6, 5.2], [-2.0, 3.0, 2.6]),
    ("above", [0.5, 40.0, 14.0], [0.0, 0.0, 0.0]),
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "screenshots/cottage".into());
    let size: Vec<u32> = args
        .get(2)
        .map(|s| s.split('x').filter_map(|n| n.parse().ok()).collect())
        .filter(|s: &Vec<u32>| s.len() == 2)
        .unwrap_or_else(|| vec![1280, 720]);
    std::fs::create_dir_all(&out).expect("output directory");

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
    app.add_plugins((RenderPlugin, WorldPlugin, CottagePlugin { own_kit: true }));
    {
        let mut weather = app.world.resource_mut::<engine_world::WeatherState>();
        weather.sun_direction = Vec3::new(-0.45, -0.55, -0.7).normalize();
        weather.cloud_cover = 0.2;
    }
    let to_sun = Vec3::new(0.45, 0.55, 0.7).normalize();
    app.world.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(-to_sun.as_dvec3(), Vec3::Y),
    ));
    app.world.spawn((
        Transform::from_xyz(0.0, -0.02, 0.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [80.0, 80.0],
                subdivisions: 0,
            },
            StandardMaterial::hex(0x4f6b35).with_roughness(0.95),
        ),
    ));
    let specs = [plan(901, [6.4, 4.6], true), plan(902, [5.8, 4.4], false)];
    let t0 = std::time::Instant::now();
    let built = build_all(&specs);
    eprintln!("built 2 cottages in {:.2} s", t0.elapsed().as_secs_f32());
    for ((h, at), look) in built.into_iter().zip([0.0, -11.0]).zip([
        CottageLook {
            plaster: 0,
            timber: 0,
            roof: 0,
            slate: false,
        },
        CottageLook {
            plaster: 1,
            timber: 1,
            roof: 1,
            slate: false,
        },
    ]) {
        app.world.spawn((
            Transform::from_xyz(at, 0.0, 0.0),
            Cottage {
                parts: h.parts,
                look,
            },
        ));
    }
    let camera = app
        .world
        .spawn((Camera::default(), Transform::from_xyz(0.0, 2.0, 12.0)))
        .id();
    // Until the materials are made and the cottages spawned.
    let wait = std::time::Instant::now();
    while app.world.query::<&Cottage>().iter(&app.world).count() > 0 {
        app.update();
        if wait.elapsed().as_secs() > 120 {
            eprintln!("the village materials never came");
            std::process::exit(1);
        }
    }
    for (key, eye, target) in VIEWS {
        *app.world.get_mut::<Transform>(camera).expect("camera") =
            Transform::from_translation(DVec3::from_array(*eye))
                .looking_at(DVec3::from_array(*target), Vec3::Y);
        app.update_n(10);
        if let Some(d) = app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU: {}", d.0);
            std::process::exit(1);
        }
        let path = format!("{out}/{key}.png");
        if let Err(e) = capture_now(&mut app.world, &path) {
            eprintln!("{path}: {e}");
        } else {
            eprintln!("{path}");
        }
    }
}
