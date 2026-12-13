//! Lamps cast shadows (`engine_render::lamp_shadows`): a block hanging under a lamp shades the
//! floor beneath it, the lamp's cube map keeps that shadow while nothing moves, and the shadow
//! follows the block when it moves. Before, lamps had no shadows: the floor under a table was
//! lit as if the table weren't there. Needs a GPU or lavapipe; passes with a note when neither
//! is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 320;
const H: u32 = 200;
const LAMP: DVec3 = DVec3::new(0.0, 2.2, 0.0);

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

/// A floor at night, a lamp 2.2 m over it and a 0.4 m block hanging a meter under the lamp.
fn scene(lamp_shadows: u32) -> Option<(App, Entity)> {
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
        Transform::from_xyz(3.0, 3.0, 3.0).looking_at(DVec3::new(0.3, 0.0, 0.3), Vec3::Y),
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
    let block = w
        .spawn((
            Transform::from_xyz(0.0, 1.2, 0.0),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.4, 0.4, 0.4],
                },
                StandardMaterial::color(0.5, 0.5, 0.5).with_roughness(1.0),
            ),
        ))
        .id();
    w.spawn((
        Transform::from_translation(LAMP),
        PointLight {
            intensity_lm: 800.0,
            range: 10.0,
            radius: 0.02,
            ..Default::default()
        },
    ));
    app.update_n(4);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    Some((app, block))
}

fn shoot(app: &mut App, name: &str) -> RgbaImage {
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lamp_shadows_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(
            &path,
            std::path::Path::new(&out).join(format!("lamp_shadows_{name}.png")),
        );
    }
    image::open(&path).expect("png").to_rgba8()
}

/// The floor under the block, and the floor as far from the lamp beside it (the lamp lights
/// both alike but for the block).
const UNDER: DVec3 = DVec3::new(0.0, 0.0, 0.0);
const BESIDE: DVec3 = DVec3::new(1.2, 0.0, -1.2);

#[test]
fn a_block_under_a_lamp_shades_the_floor_and_its_shadow_follows_it() {
    let Some((mut off, _)) = scene(0) else {
        return;
    };
    let img = shoot(&mut off, "off");
    let (under_off, beside_off) = (luma_at(&off, &img, UNDER), luma_at(&off, &img, BESIDE));
    drop(off);
    let (mut on, block) = scene(4).expect("a GPU the first time");
    let img = shoot(&mut on, "on");
    let (under, beside) = (luma_at(&on, &img, UNDER), luma_at(&on, &img, BESIDE));
    eprintln!(
        "without: under {under_off:.4} beside {beside_off:.4}; with: under {under:.4} beside {beside:.4}"
    );
    // Without shadows the floor right under the lamp is the brightest; with them, dark.
    assert!(under_off > beside_off, "{under_off} {beside_off}");
    assert!(under < 0.1 * under_off, "under {under} of {under_off}");
    assert!(
        (beside - beside_off).abs() < 0.1 * beside_off,
        "beside {beside} of {beside_off}"
    );
    // Nothing moves: the cached faces keep the shadow.
    on.update_n(3);
    let img = shoot(&mut on, "kept");
    let kept = luma_at(&on, &img, UNDER);
    assert!(kept < 0.1 * under_off, "kept {kept} of {under_off}");
    // The block moves aside: the floor under the lamp is lit again, the floor it now hangs over
    // is shaded.
    on.world.get_mut::<Transform>(block).unwrap().translation = DVec3::new(0.6, 1.2, -0.6);
    on.update_n(3);
    let img = shoot(&mut on, "moved");
    let (under_moved, beside_moved) = (luma_at(&on, &img, UNDER), luma_at(&on, &img, BESIDE));
    eprintln!("moved: under {under_moved:.4} beside {beside_moved:.4}");
    assert!(
        under_moved > 0.8 * under_off,
        "under {under_moved} of {under_off}"
    );
    assert!(
        beside_moved < 0.3 * beside_off,
        "beside {beside_moved} of {beside_off}"
    );
}

/// A lamp that strays a little (a carried torch, a flame's wander) keeps its maps while within
/// its slack (`lamp_shadows::LAMP_SHADOW_SLACK` of its radius), and they are looked up from
/// where they were drawn: looked up from where the lamp is now, the lit floor compared against
/// depths seen from elsewhere and went dark in blotches.
#[test]
fn a_lamp_straying_within_its_slack_leaves_the_lit_floor_lit() {
    let Some((mut app, _)) = scene(4) else {
        return;
    };
    let lamp = app
        .world
        .query_filtered::<Entity, With<PointLight>>()
        .iter(&app.world)
        .next()
        .unwrap();
    // A hearth-sized flame: it may stray 10 cm.
    app.world.get_mut::<PointLight>(lamp).unwrap().radius = 0.2;
    app.update_n(3);
    let img = shoot(&mut app, "stray_before");
    let (under, beside) = (luma_at(&app, &img, UNDER), luma_at(&app, &img, BESIDE));
    // 8 cm up: within its slack, far past the maps' bias.
    app.world.get_mut::<Transform>(lamp).unwrap().translation = LAMP + DVec3::new(0.0, 0.08, 0.0);
    app.update_n(2);
    let img = shoot(&mut app, "stray_after");
    let (under_after, beside_after) = (luma_at(&app, &img, UNDER), luma_at(&app, &img, BESIDE));
    eprintln!(
        "before: under {under:.4} beside {beside:.4}; after: under {under_after:.4} beside {beside_after:.4}"
    );
    assert!(
        beside_after > 0.85 * beside,
        "the lit floor went dark: {beside_after} of {beside}"
    );
    assert!(
        under_after < 0.2 * beside_after,
        "the block's shadow went: under {under_after}, beside {beside_after}"
    );
}

/// The scene with a brighter lamp nearer the camera that takes the one near shadow slot, so
/// the lamp over the block is a far lamp (`lamp_shadows::is_far`), with `far` far lamps
/// allowed.
fn far_scene(far: u32) -> Option<App> {
    let (mut app, _) = scene(1)?;
    app.world.resource_mut::<RenderSettings>().far_lamp_shadows = far;
    app.world.spawn((
        Transform::from_xyz(0.5, 0.3, 4.0),
        PointLight {
            intensity_lm: 20_000.0,
            range: 2.5,
            radius: 0.02,
            ..Default::default()
        },
    ));
    app.update_n(4);
    Some(app)
}

/// A town has hundreds of lanterns and only the nearest few get full shadow maps; the next
/// ones get small maps of their own, so their light stays off what stands behind a wall or
/// under a table: the block shades the floor under a far lamp too.
#[test]
fn a_far_lamp_shades_the_floor_under_the_block_too() {
    let Some(mut without) = far_scene(0) else {
        return;
    };
    let img = shoot(&mut without, "far_off");
    let (under_off, beside_off) = (
        luma_at(&without, &img, UNDER),
        luma_at(&without, &img, BESIDE),
    );
    drop(without);
    let mut with = far_scene(60).expect("a GPU the first time");
    let shadowed = with
        .world
        .resource::<Renderer>()
        .last_view()
        .unwrap()
        .lamp_shadows
        .iter()
        .filter(|l| engine_render::lamp_shadows::is_far(l.slot))
        .count();
    assert_eq!(shadowed, 1, "the lamp over the block has a far map");
    let img = shoot(&mut with, "far_on");
    let (under, beside) = (luma_at(&with, &img, UNDER), luma_at(&with, &img, BESIDE));
    eprintln!(
        "far lamp without its map: under {under_off:.4} beside {beside_off:.4}; with: under {under:.4} beside {beside:.4}"
    );
    assert!(under_off > beside_off, "{under_off} {beside_off}");
    assert!(under < 0.15 * under_off, "under {under} of {under_off}");
    assert!(
        (beside - beside_off).abs() < 0.15 * beside_off,
        "beside {beside} of {beside_off}"
    );
}

/// The scene with a 1.2 m block (no lamp's housing) 0.2 m over the floor and the lamp `radius`
/// meters round, or without lamp shadows: the floor's light along +x from under the block,
/// linear luma.
fn floor_row(lamp_shadows: u32, radius: f32) -> Option<Vec<f32>> {
    let (mut app, block) = scene(lamp_shadows)?;
    app.world.get_mut::<Transform>(block).unwrap().translation = DVec3::new(0.0, 0.8, 0.0);
    app.world.entity_mut(block).insert(MeshRenderer::new(
        Shape::Cuboid {
            size: [1.2, 1.2, 1.2],
        },
        StandardMaterial::color(0.5, 0.5, 0.5).with_roughness(1.0),
    ));
    let lamp = app
        .world
        .query_filtered::<Entity, With<PointLight>>()
        .iter(&app.world)
        .next()
        .unwrap();
    {
        let mut l = app.world.get_mut::<PointLight>(lamp).unwrap();
        l.radius = radius;
        l.intensity_lm = 3000.0;
    }
    app.update_n(6);
    let img = shoot(&mut app, &format!("row_{lamp_shadows}_{radius}"));
    Some(
        (0..50)
            .map(|i| {
                luma_at(
                    &app,
                    &img,
                    DVec3::new(0.06 * i as f64, 0.0, 0.06 * i as f64),
                )
            })
            .collect(),
    )
}

/// How wide the shadow's edge is along the row (meters along the floor): from where a tenth
/// of the light gets past the block to where nine tenths do.
fn edge_width(on: &[f32], off: &[f32]) -> f32 {
    // From 0.6 m out: nearer, the block itself stands between the camera and the floor.
    let ratio: Vec<f32> = on
        .iter()
        .zip(off)
        .skip(10)
        .map(|(a, b)| a / b.max(1e-6))
        .collect();
    let at = |level: f32| ratio.iter().position(|&r| r > level).unwrap_or(ratio.len());
    let step = 0.06;
    (at(0.9) as f32 - at(0.1) as f32) * step
}

/// A lamp as big as a fire's glowing heap or a ruin's embers (1 m round) gives the shadow of a
/// crate beside it a wide soft edge, about as wide as the light's size times how far the floor
/// is past the crate over how far the crate is from the light: here most of a meter. The edge
/// was held to a dozen texels, a candle's hand's breadth, and a big light's shadows came out
/// hard and blocky; a candle's stay crisp.
#[test]
fn a_big_lamp_casts_a_wide_soft_shadow_edge() {
    let Some(off) = floor_row(0, 1.0) else {
        return;
    };
    let big = floor_row(4, 1.0).expect("a GPU the first time");
    let small = floor_row(4, 0.02).expect("a GPU the first time");
    let (big_edge, small_edge) = (edge_width(&big, &off), edge_width(&small, &off));
    eprintln!("edge: big lamp {big_edge:.2} m, small lamp {small_edge:.2} m");
    eprintln!(
        "big {:?}",
        big.iter()
            .zip(&off)
            .map(|(a, b)| (a / b * 100.0).round())
            .collect::<Vec<_>>()
    );
    eprintln!(
        "small {:?}",
        small
            .iter()
            .zip(&off)
            .map(|(a, b)| (a / b * 100.0).round())
            .collect::<Vec<_>>()
    );
    assert!(big_edge > 0.5, "the big lamp's edge is {big_edge} m");
    assert!(small_edge < 0.3, "the small lamp's edge is {small_edge} m");
}
