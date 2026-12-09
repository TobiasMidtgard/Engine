//! A polished marble square seen from afar at a low angle (the showcase plaza at sunset): it
//! mirrors the block standing on it, not only the sky. Needs a GPU or lavapipe; passes with a
//! note when neither is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 640;
const H: u32 = 360;
/// A point on the marble between the camera and the red block, where the block's mirror image
/// appears.
const FLOOR_SPOT: DVec3 = DVec3::new(0.0, 0.0, 2.0);

fn plaza_app(floor: StandardMaterial, configure: impl FnOnce(&mut RenderSettings)) -> App {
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
        configure(&mut s);
    }
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 14.0 },
            ..Camera::perspective(60.0)
        },
        Transform::from_xyz(0.0, 5.0, 40.0).looking_at(DVec3::new(0.0, 1.0, 0.0), Vec3::Y),
    ));
    w.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(0.3, -0.25, -0.9), Vec3::Y),
    ));
    w.spawn((
        Transform::from_xyz(0.0, -0.1, 0.0),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 16.0,
                height: 0.2,
                segments: 128,
            },
            floor.with_triplanar_world(),
        ),
    ));
    w.spawn((
        Transform::from_xyz(0.0, 2.0, -4.0),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [8.0, 4.0, 2.0],
            },
            StandardMaterial::color(0.8, 0.05, 0.03).with_roughness(0.6),
        ),
    ));
    app
}

fn render(app: &mut App, name: &str) -> Option<RgbaImage> {
    app.update_n(8);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    Some(image::open(&path).expect("png").to_rgba8())
}

/// Mean sRGB color of a 7x7 block around where world point `p` lands.
fn color_at(app: &App, img: &RgbaImage, p: DVec3) -> [f32; 3] {
    let view = app
        .world
        .resource::<Renderer>()
        .last_view()
        .unwrap()
        .clone();
    let clip = view.unjittered_view_proj * (p - view.origin).as_vec3().extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let x = ((ndc.x * 0.5 + 0.5) * W as f32) as i32;
    let y = ((0.5 - ndc.y * 0.5) * H as f32) as i32;
    let mut sum = [0.0; 3];
    for dy in -3..=3 {
        for dx in -3..=3 {
            let px = img.get_pixel(
                (x + dx).clamp(0, W as i32 - 1) as u32,
                (y + dy).clamp(0, H as i32 - 1) as u32,
            );
            for c in 0..3 {
                sum[c] += px[c] as f32 / 49.0;
            }
        }
    }
    sum
}

fn marble() -> StandardMaterial {
    StandardMaterial::preset(MaterialPreset::Marble).with_texture_scale(1.6)
}

#[test]
fn polished_marble_seen_from_afar_mirrors_the_block_on_it() {
    for (name, floor) in [
        (
            "plain",
            StandardMaterial::color(0.7, 0.7, 0.7).with_roughness(0.08),
        ),
        ("marble", marble()),
    ] {
        let mut on = plaza_app(floor, |_| {});
        let mut off = plaza_app(floor, |s| s.screen_space_reflections = false);
        let (Some(a_img), Some(b_img)) = (
            render(&mut on, &format!("grazing_{name}_on")),
            render(&mut off, &format!("grazing_{name}_off")),
        ) else {
            return;
        };
        let a = color_at(&on, &a_img, FLOOR_SPOT);
        let b = color_at(&off, &b_img, FLOOR_SPOT);
        eprintln!("{name}: {a:?} with reflections, {b:?} without");
        // The red block's mirror image reddens the floor in front of it (about 65 levels of
        // 255 on lavapipe); without reflections the floor there shows the sky.
        assert!(
            a[0] > b[0] + 30.0 && a[0] > a[2] * 1.4,
            "the {name} floor seen from 40 m doesn't mirror the red block: {a:?} with reflections, {b:?} without"
        );
    }
}
