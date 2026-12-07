//! Local exposure (`RenderSettings::local_exposure_*`): a part of the picture far brighter
//! than the middle gray (a window onto daylight from a dim room) is held back and a far darker
//! one (a corner the candles miss) lifted, while the middle tones, even right beside the
//! bright part, stay as they were: the bilateral grid leaves no halo round a window's edge.
//! With no tonemapper the picture is the scene's values, untouched. Needs a GPU or lavapipe;
//! passes with a note when neither is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 384;
const H: u32 = 192;
const EV100: f32 = 3.0;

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

/// A panel's luminance (cd/m²) that is `stops` over the middle gray at EV100 (pre-exposed
/// 2^-3.263, `local_exposure::MIDDLE_LOG2`).
fn nits(stops: f32) -> f32 {
    2f32.powf(engine_render::local_exposure::MIDDLE_LOG2 + stops) * 1.2 * 2f32.powf(EV100)
}

/// Three glowing panels side by side, each 2 m wide and filling the picture's height: 6 stops
/// over the middle gray (the window), at it, and 5 under it (the corner).
fn render(name: &str, tonemapper: Tonemapper, local: bool) -> Option<(App, RgbaImage)> {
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
        s.tonemapper = tonemapper;
        s.anti_aliasing = AntiAliasing::None;
        s.film_grain = 0.0;
        s.vignette = 0.0;
        s.sharpness = 0.0;
        s.bloom_intensity = 0.0;
        s.volumetric_fog = false;
        s.night_desaturation = 0.0;
        s.saturation = 1.0;
        s.contrast = 1.0;
        if !local {
            s.local_exposure_highlights = 1.0;
            s.local_exposure_shadows = 1.0;
        }
    }
    app.world.resource_mut::<FogSettings>().density = 0.0;
    app.world.resource_mut::<AmbientLight>().brightness = 0.0;
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: EV100 },
            ..Camera::perspective(40.0)
        },
        Transform::from_xyz(0.0, 0.0, 4.0).looking_at(DVec3::ZERO, Vec3::Y),
    ));
    for (x, stops) in [(-2.0, 6.0), (0.0, 0.0), (2.0, -5.0)] {
        w.spawn((
            Transform::from_xyz(x, 0.0, 0.0),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [2.0, 4.0, 0.1],
                },
                StandardMaterial::color(0.0, 0.0, 0.0)
                    .with_roughness(1.0)
                    .with_emissive([1.0, 1.0, 1.0], nits(stops)),
            )
            .without_shadows(),
        ));
    }
    app.update_n(3);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("local_exposure_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    let img = image::open(&path).expect("png").to_rgba8();
    Some((app, img))
}

/// The window's middle, the middle panel's middle and its edge 8 cm from the window, the
/// corner's middle.
const SPOTS: [DVec3; 4] = [
    DVec3::new(-2.0, 0.0, 0.05),
    DVec3::new(0.0, 0.0, 0.05),
    DVec3::new(-0.92, 0.0, 0.05),
    DVec3::new(2.0, 0.0, 0.05),
];

fn lumas(name: &str, tonemapper: Tonemapper, local: bool) -> Option<[f32; 4]> {
    let (app, img) = render(name, tonemapper, local)?;
    Some(SPOTS.map(|p| luma_at(&app, &img, p)))
}

#[test]
fn a_window_is_held_back_and_a_corner_lifted_with_no_halo() {
    let Some(off) = lumas("off", Tonemapper::AgX, false) else {
        return;
    };
    let on = lumas("on", Tonemapper::AgX, true).expect("a GPU the first time");
    eprintln!("window, middle, middle by the window, corner: off {off:?}, on {on:?}");
    assert!(
        off[0] > 0.5 && off[3] > 0.0005,
        "the panels aren't in view: {off:?}"
    );
    assert!(
        on[0] < off[0] * 0.85,
        "the window should be held back: {} -> {}",
        off[0],
        on[0]
    );
    assert!(
        on[3] > off[3] * 1.3,
        "the dark corner should be lifted: {} -> {}",
        off[3],
        on[3]
    );
    for i in [1, 2] {
        assert!(
            (on[i] - off[i]).abs() < off[i] * 0.04,
            "the middle tones should stay (spot {i}): {} -> {}",
            off[i],
            on[i]
        );
    }
}

#[test]
fn with_no_tonemapper_the_picture_is_untouched() {
    let Some(off) = lumas("raw_off", Tonemapper::None, false) else {
        return;
    };
    let on = lumas("raw_on", Tonemapper::None, true).expect("a GPU the first time");
    for i in 0..4 {
        assert!(
            (on[i] - off[i]).abs() <= off[i] * 0.01 + 0.0005,
            "spot {i} changed with no tonemapper: {} -> {}",
            off[i],
            on[i]
        );
    }
}
