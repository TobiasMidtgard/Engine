//! Waterline stains: a post standing in a pond shows wet wood above the water and slime at the
//! line, where `engine_world::Water` says the water stands; with the stains off, or with no
//! water, it is the same all the way up. Needs a GPU or lavapipe; passes with a note when
//! neither is available.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{AntiAliasing, RenderDisabled, Renderer, capture_now};
use engine_world::{Water, WaterQuery, WaterSample};
use image::RgbaImage;

const W: u32 = 320;
const H: u32 = 240;

/// A pond 30 m round the origin, its surface at y = 0.
struct Pond;

impl WaterQuery for Pond {
    fn sample(&self, p: DVec3) -> Option<WaterSample> {
        (p.x.hypot(p.z) < 30.0).then_some(WaterSample {
            surface_height: 0.0,
            depth: 1.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

/// A pale 0.8 m post from the pond's bed (y = −1) to 2.5 m up, seen side on in sunlight from
/// behind the camera. (The pond's surface itself isn't drawn: only what stands in it.)
fn post_app(water: bool, stains: bool) -> App {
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
        s.bloom_intensity = 0.0;
        s.vignette = 0.0;
        s.film_grain = 0.0;
        s.sharpness = 0.0;
        s.anti_aliasing = AntiAliasing::None;
        s.waterline_stains = stains;
    }
    if water {
        app.world.insert_resource(Water(Arc::new(Pond)));
    }
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 14.0 },
            ..Camera::perspective(50.0)
        },
        Transform::from_xyz(0.0, 0.7, 4.0).looking_at(DVec3::new(0.0, 0.6, 0.0), Vec3::Y),
    ));
    w.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(0.3, -0.8, -0.6), Vec3::Y),
    ));
    w.spawn((
        Transform::from_xyz(0.0, -1.0, 0.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [80.0, 80.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.3, 0.28, 0.25).with_roughness(0.9),
        ),
    ));
    w.spawn((
        Transform::from_xyz(0.0, 0.75, 0.0),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.8, 3.5, 0.8],
            },
            StandardMaterial::color(0.55, 0.5, 0.42).with_roughness(0.85),
        ),
    ));
    app
}

fn render(app: &mut App, name: &str) -> Option<RgbaImage> {
    app.update_n(4);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    Some(image::open(&path).expect("png").to_rgba8())
}

/// Mean colour in a 5x3 block round where world point `p` lands.
fn color_at(app: &App, img: &RgbaImage, p: DVec3) -> [f32; 3] {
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
    let mut sum = [0.0; 3];
    for dy in -1..=1 {
        for dx in -2..=2 {
            let px = img.get_pixel(
                (x + dx).clamp(0, W as i32 - 1) as u32,
                (y + dy).clamp(0, H as i32 - 1) as u32,
            );
            for c in 0..3 {
                sum[c] += px[c] as f32 / 15.0;
            }
        }
    }
    sum
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The post's face toward the camera at heights over the water: at the line (slime), in the
/// wet band, and well above it (dry).
fn post_colors(water: bool, stains: bool, name: &str) -> Option<[[f32; 3]; 3]> {
    let mut app = post_app(water, stains);
    let img = render(&mut app, name)?;
    let face = |y: f64| color_at(&app, &img, DVec3::new(0.0, y, 0.4));
    Some([face(0.02), face(0.22), face(1.6)])
}

#[test]
fn a_post_in_a_pond_is_wet_and_slimy_at_the_waterline() {
    let (Some(stained), Some(off), Some(dry)) = (
        post_colors(true, true, "waterline_on"),
        post_colors(true, false, "waterline_off"),
        post_colors(false, true, "waterline_no_water"),
    ) else {
        return;
    };
    let [line, band, above] = stained;
    eprintln!("stained: line {line:?}, band {band:?}, above {above:?}");
    eprintln!("off: {off:?}; no water: {dry:?}");
    // Slime at the line: much darker than the dry wood, and green over red and blue.
    assert!(
        luma(line) < 0.5 * luma(above),
        "the waterline is not dark: {line:?} vs {above:?}"
    );
    assert!(
        line[1] > line[2] && line[1] >= line[0] * 0.95,
        "the slime is not green: {line:?}"
    );
    // The wet band above it: darker than dry wood, not as dark as the slime.
    assert!(
        luma(band) < 0.85 * luma(above) && luma(band) > luma(line),
        "the wet band is wrong: {band:?} (line {line:?}, above {above:?})"
    );
    // Off, or with no water, the post is one colour all the way up.
    for (name, [l, b, a]) in [("off", off), ("no water", dry)] {
        assert!(
            (luma(l) - luma(a)).abs() < 0.08 * luma(a)
                && (luma(b) - luma(a)).abs() < 0.08 * luma(a),
            "{name}: the post is stained: {l:?} {b:?} {a:?}"
        );
    }
}
