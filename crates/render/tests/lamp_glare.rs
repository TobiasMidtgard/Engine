//! Lamps glare at night: a lantern 8 m away in the dark shows a halo in the air round it (the
//! eye's glare), where before it was a dull dot with nothing round it, and a lantern behind a
//! wall has none. Needs a GPU or lavapipe; passes with a note when neither is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 320;
const H: u32 = 200;
const LAMP: DVec3 = DVec3::new(0.0, 1.9, -8.0);

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Mean linear luma of the pixels `dx`, `dy` (± 1) from where `p` lands.
fn luma_near(app: &App, img: &RgbaImage, p: DVec3, dx: i32, dy: i32) -> f32 {
    let view = app
        .world
        .resource::<Renderer>()
        .last_view()
        .unwrap()
        .clone();
    let clip = view.unjittered_view_proj * (p - view.origin).as_vec3().extend(1.0);
    let ndc = clip.truncate() / clip.w;
    let (x, y) = (
        ((ndc.x * 0.5 + 0.5) * W as f32) as i32 + dx,
        ((0.5 - ndc.y * 0.5) * H as f32) as i32 + dy,
    );
    let mut sum = 0.0;
    for oy in -1..=1 {
        for ox in -1..=1 {
            let px = img.get_pixel(
                (x + ox).clamp(0, W as i32 - 1) as u32,
                (y + oy).clamp(0, H as i32 - 1) as u32,
            );
            sum += (0.2126 * linear(px[0]) + 0.7152 * linear(px[1]) + 0.0722 * linear(px[2])) / 9.0;
        }
    }
    sum
}

/// A lantern at night over dark ground, seen from 8 m; `wall` puts a wall between.
fn render(glare: f32, wall: bool, name: &str) -> Option<(App, RgbaImage)> {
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
        s.lamp_glare = glare;
    }
    app.world.resource_mut::<FogSettings>().density = 0.0;
    app.world.resource_mut::<Atmosphere>().enabled = false;
    app.world.resource_mut::<AmbientLight>().brightness = 0.0;
    let w = &mut app.world;
    // Opened up for the night: moonlit ground (0.02 cd/m²) would show dark gray.
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: -2.0 },
            ..Camera::perspective(60.0)
        },
        Transform::from_xyz(0.0, 1.7, 0.0).looking_at(LAMP, Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [60.0, 60.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.1, 0.1, 0.1).with_roughness(1.0),
        ),
    ));
    if wall {
        w.spawn((
            Transform::from_xyz(0.0, 1.5, -6.0),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [1.0, 3.0, 0.2],
                },
                StandardMaterial::color(0.02, 0.02, 0.02).with_roughness(1.0),
            ),
        ));
    }
    w.spawn((
        Transform::from_translation(LAMP),
        PointLight {
            color: [1.0, 0.62, 0.3],
            intensity_lm: 600.0,
            range: 6.0,
            radius: 0.03,
        },
    ));
    app.update_n(4);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lamp_glare_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    let img = image::open(&path).expect("read back").to_rgba8();
    Some((app, img))
}

/// The air round the lantern: 6 and 14 pixels to its side (about 1.1° and 2.6°).
fn halo(app: &App, img: &RgbaImage) -> [f32; 2] {
    [
        luma_near(app, img, LAMP, 6, 0),
        luma_near(app, img, LAMP, 14, 0),
    ]
}

#[test]
fn a_lantern_glares_in_the_dark_unless_hidden() {
    let Some((app, img)) = render(0.0, false, "none") else {
        return;
    };
    let none = halo(&app, &img);
    drop(app);
    let (app, img) = render(0.04, false, "seen").expect("a GPU the first time");
    let seen = halo(&app, &img);
    drop(app);
    let (app, img) = render(0.04, true, "hidden").expect("a GPU the first time");
    let hidden = halo(&app, &img);
    eprintln!("halo: none {none:.4?}, seen {seen:.4?}, hidden {hidden:.4?}");
    assert!(
        seen[0] > none[0] + 0.05 && seen[1] > none[1] + 0.01,
        "no halo round the lantern: {seen:?} against {none:?} without glare"
    );
    assert!(seen[0] > seen[1] * 1.5, "the halo fades outward: {seen:?}");
    assert!(
        hidden[0] < 0.005 && hidden[1] < 0.005,
        "a halo round a lantern behind a wall: {hidden:?}"
    );
}
