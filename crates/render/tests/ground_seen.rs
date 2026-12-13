//! The light the ground bounces up onto walls comes from the ground the view sees
//! (`RenderSettings::ground_from_view`, `exposure::ExposureMeter::measured_ground`), not from
//! `Atmosphere::ground_color` alone: a wall in shade over a red floor takes the floor's red,
//! where the grass-green default lit every wall in a swamp town, a desert or a snowfield green
//! from below. Needs a GPU or lavapipe; passes with a note when neither is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};

const W: u32 = 256;
const H: u32 = 160;

/// A white wall in its own shade (the sun behind it) standing on a wide red floor, seen from
/// in front. Returns the wall's mean color in the middle of the picture, linear.
fn wall_color(from_view: bool) -> Option<[f32; 3]> {
    engine_core::log::init("error");
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = W;
        w.height = H;
    }
    app.add_plugins(RenderPlugin);
    {
        let mut s = app.world.resource_mut::<RenderSettings>();
        s.tonemapper = Tonemapper::None;
        s.bloom_intensity = 0.0;
        s.vignette = 0.0;
        s.film_grain = 0.0;
        s.saturation = 1.0;
        s.sharpness = 0.0;
        s.anti_aliasing = AntiAliasing::None;
        s.night_desaturation = 0.0;
        // The bounce from the screen and the probes would bring the floor's red on their own:
        // this is the light from below past their reach (a far view's walls).
        s.screen_space_gi = false;
        s.probe_gi = false;
        s.ground_from_view = from_view;
    }
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 13.0 },
            ..Camera::perspective(50.0)
        },
        Transform::from_xyz(0.0, 1.6, 7.0).looking_at(DVec3::new(0.0, 1.2, 0.0), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [60.0, 60.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.6, 0.08, 0.06).with_roughness(1.0),
        ),
    ));
    w.spawn((
        Transform::from_xyz(0.0, 2.0, 0.0),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [8.0, 4.0, 0.3],
            },
            StandardMaterial::color(0.8, 0.8, 0.8).with_roughness(1.0),
        ),
    ));
    // The sun high behind the wall: its face toward the camera is lit by sky and ground alone.
    let e = 50f64.to_radians();
    w.spawn((
        DirectionalLight {
            illuminance: 100_000.0,
            ..Default::default()
        },
        Transform::default().looking_at(DVec3::new(0.0, -e.sin(), e.cos()), Vec3::Y),
    ));
    app.update_n(16);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("ground_seen_{from_view}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(
            &path,
            std::path::Path::new(&out).join(format!("ground_seen_{from_view}.png")),
        );
    }
    let img = image::open(&path).expect("png").to_rgb8();
    let linear = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let mut sum = [0.0f32; 3];
    let mut n = 0.0;
    for y in H * 3 / 10..H * 4 / 10 {
        for x in W * 4 / 10..W * 6 / 10 {
            let p = img.get_pixel(x, y);
            for c in 0..3 {
                sum[c] += linear(p[c]);
            }
            n += 1.0;
        }
    }
    Some(sum.map(|s| s / n))
}

#[test]
fn a_wall_over_a_red_floor_is_lit_red_from_below() {
    let Some(off) = wall_color(false) else {
        return;
    };
    let on = wall_color(true).expect("a GPU the first time");
    eprintln!("ground color alone: {off:?}; the ground seen: {on:?}");
    // Lit from below by the red floor rather than the green default: redder against green.
    let ratio = |c: [f32; 3]| c[0] / c[1].max(1e-6);
    assert!(
        ratio(on) > ratio(off) * 1.15,
        "red/green {} against {}",
        ratio(on),
        ratio(off)
    );
    // The wall still sees the sky: it doesn't go dark.
    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    assert!(luma(on) > 0.5 * luma(off), "{} of {}", luma(on), luma(off));
}
