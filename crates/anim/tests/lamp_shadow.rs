//! People cast lamp shadows: a person standing by a lamp at night shades the floor on the far
//! side, and the shadow follows when they move. Before, lamplight went through people (the
//! floor behind someone by a hearth was lit as if no one stood there). Needs a GPU or a software
//! Vulkan driver (lavapipe); passes with a note when neither is available (CI sets
//! ENGINE_REQUIRE_GPU=1, which turns that into a failure).

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::Outfit;
use engine_anim::demo::spawn_humanoid;
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use engine_world::WorldPlugin;
use image::RgbaImage;

const W: u32 = 320;
const H: u32 = 200;
/// The lamp: 1.5 m to the person's right and 2.2 m up.
const LAMP: DVec3 = DVec3::new(1.5, 2.2, 0.0);

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Mean linear luma of the 5x5 pixels around where `p` lands.
fn luma_at(app: &App, img: &RgbaImage, p: DVec3) -> f32 {
    let view = app
        .world
        .resource::<Renderer>()
        .last_view()
        .unwrap()
        .clone();
    let clip = view.unjittered_view_proj * (p - view.origin).as_vec3().extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let (x, y) = (
        ((ndc.x * 0.5 + 0.5) * W as f32) as i32,
        ((0.5 - ndc.y * 0.5) * H as f32) as i32,
    );
    let mut sum = 0.0;
    for dy in -2..=2 {
        for dx in -2..=2 {
            let px = img.get_pixel(
                (x + dx).clamp(0, W as i32 - 1) as u32,
                (y + dy).clamp(0, H as i32 - 1) as u32,
            );
            sum +=
                (0.2126 * linear(px[0]) + 0.7152 * linear(px[1]) + 0.0722 * linear(px[2])) / 25.0;
        }
    }
    sum
}

/// A floor at night, a lamp and a person standing at the origin.
fn scene(lamp_shadows: u32) -> Option<(App, Entity)> {
    engine_core::log::init("error");
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = W;
        w.height = H;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, RenderPlugin, AnimationPlugin));
    {
        let mut s = app.world.resource_mut::<RenderSettings>();
        s.tonemapper = Tonemapper::None;
        s.bloom_intensity = 0.0;
        s.vignette = 0.0;
        s.film_grain = 0.0;
        s.sharpness = 0.0;
        s.anti_aliasing = AntiAliasing::None;
        s.night_desaturation = 0.0;
        s.volumetric_fog = false;
        s.probe_gi = false;
        s.screen_space_gi = false;
        s.ambient_occlusion = false;
        s.lamp_shadows = lamp_shadows;
    }
    app.world.resource_mut::<FogSettings>().density = 0.0;
    app.world.resource_mut::<Atmosphere>().enabled = false;
    app.world.resource_mut::<AmbientLight>().brightness = 0.0;
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 3.0 },
            ..Camera::perspective(60.0)
        },
        Transform::from_xyz(0.0, 3.2, 4.0).looking_at(DVec3::new(-0.6, 0.0, 0.3), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [20.0, 20.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.5, 0.5, 0.5).with_roughness(1.0),
        ),
    ));
    let person = spawn_humanoid(w, Outfit::Athlete, Transform::default());
    w.spawn((
        Transform::from_translation(LAMP),
        PointLight {
            intensity_lm: 800.0,
            range: 10.0,
            radius: 0.02,
            ..Default::default()
        },
    ));
    app.update_n(12);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    Some((app, person))
}

fn shoot(app: &mut App, name: &str) -> RgbaImage {
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lamp_shadow_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(
            &path,
            std::path::Path::new(&out).join(format!("lamp_shadow_{name}.png")),
        );
    }
    image::open(&path).expect("png").to_rgba8()
}

/// Where the lamp throws the shadow of a point `height` up over `(x, z)` onto the floor.
fn cast(x: f64, z: f64, height: f64) -> DVec3 {
    let from = DVec3::new(x, height, z);
    let t = LAMP.y / (LAMP.y - from.y);
    let p = LAMP + (from - LAMP) * t;
    DVec3::new(p.x, 0.0, p.z)
}

#[test]
fn people_cast_lamp_shadows_that_follow_them() {
    // The hips' shadow on the floor, and where it falls after a step of 1.4 m.
    let behind = cast(0.0, 0.0, 0.9);
    let aside = cast(0.0, 1.4, 0.9);
    let Some((mut off, _)) = scene(0) else {
        return;
    };
    let img = shoot(&mut off, "off");
    let (lit, lit_aside) = (luma_at(&off, &img, behind), luma_at(&off, &img, aside));
    drop(off);

    let Some((mut app, person)) = scene(4) else {
        return;
    };
    let img = shoot(&mut app, "on");
    let (shaded, beside) = (luma_at(&app, &img, behind), luma_at(&app, &img, aside));
    eprintln!("behind the person: {lit} without lamp shadows, {shaded} with; beside {beside}");
    assert!(lit > 0.01, "the lamp lights the floor: {lit}");
    assert!(
        shaded < lit * 0.4,
        "the person shades the floor: {shaded} vs {lit}"
    );
    assert!(
        beside > lit_aside * 0.8,
        "and only behind them: {beside} vs {lit_aside}"
    );

    // A step aside: the shadow goes with them (the lamp's faces are drawn again).
    app.world
        .get_mut::<Transform>(person)
        .unwrap()
        .translation
        .z += 1.4;
    app.update_n(6);
    let img = shoot(&mut app, "moved");
    let (was, now) = (luma_at(&app, &img, behind), luma_at(&app, &img, aside));
    eprintln!("after the step: where they stood {was}, where they stand {now}");
    assert!(was > lit * 0.8, "the old spot is lit again: {was}");
    assert!(
        now < lit_aside * 0.4,
        "the shadow is where they are now: {now}"
    );
}
