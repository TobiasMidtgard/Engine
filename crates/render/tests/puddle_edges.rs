//! Puddles in the forest soil wear no bright outline under a street lamp at night. The soil's
//! generated water stands in its hollows with wet soil round it. Its shore faded from the
//! water's mirror to the soil's roughness over a few millimeters, and a surface of middling
//! roughness takes a lamp's highlight at angles where neither the mirror nor the rough soil
//! shows one, so each puddle near a lamp wore a thin white ring (the RPG's West End lane at
//! night). The test finds the water with the roughness debug view and compares the brightest
//! of the shore with the brightest of the soil beyond it. The hollows also fill and dry with
//! the ground's wetness (`SurfaceLayers`). Needs a GPU or lavapipe; passes with a note when
//! neither is available.

use std::path::Path;

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{DebugView, RenderDisabled, capture_now};
use image::RgbaImage;

const W: u32 = 960;
const H: u32 = 540;
/// Generated map size (the renderer's material texture size here too).
const MAP: u32 = 512;

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn luma(p: &image::Rgba<u8>) -> f32 {
    0.2126 * linear(p[0]) + 0.7152 * linear(p[1]) + 0.0722 * linear(p[2])
}

/// A lane of forest soil at night, seen from head height: a lantern carried at hip height
/// ahead of the camera, a street lamp by a whitewashed house across the lane, and a faint blue
/// sky fill. The ground's wetness is `wetness` (0 dry .. 1 soaked).
fn render(name: &str, wetness: f32) -> Option<(App, RgbaImage)> {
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
        s.material_texture_size = MAP;
    }
    app.world.insert_resource(engine_world::SurfaceLayers {
        grid: engine_world::Grid2::centered(
            DVec2::ZERO,
            64.0,
            1.0,
            engine_world::SurfaceCell {
                wetness,
                ..Default::default()
            },
        ),
    });
    app.world.resource_mut::<FogSettings>().density = 0.0;
    app.world.resource_mut::<Atmosphere>().enabled = false;
    {
        let mut a = app.world.resource_mut::<AmbientLight>();
        a.color = [0.6, 0.7, 1.0];
        a.brightness = 0.3;
    }
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: -1.0 },
            ..Camera::perspective(60.0)
        },
        Transform::from_xyz(0.0, 1.5, 2.0).looking_at(DVec3::new(0.0, 0.0, -0.2), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [16.0, 16.0],
                subdivisions: 1,
            },
            StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world(),
        ),
    ));
    w.spawn((
        Transform::from_xyz(0.3, 0.7, 1.2),
        PointLight {
            intensity_lm: 120.0,
            range: 10.0,
            color: [1.0, 0.62, 0.3],
            ..Default::default()
        },
    ));
    w.spawn((
        Transform::from_xyz(-3.0, 1.5, -3.0),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.3, 3.0, 8.0],
            },
            StandardMaterial::color(0.8, 0.78, 0.72).with_roughness(0.9),
        ),
    ));
    w.spawn((
        Transform::from_xyz(-2.2, 2.6, -2.0),
        PointLight {
            intensity_lm: 400.0,
            range: 12.0,
            color: [1.0, 0.7, 0.4],
            ..Default::default()
        },
    ));
    app.update_n(6);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let img = capture(&mut app, name);
    Some((app, img))
}

/// Draw a frame and read it back (also into `ENGINE_SHOTS` when set).
fn capture(app: &mut App, name: &str) -> RgbaImage {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("puddle_edges_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(
            &path,
            Path::new(&out).join(format!("puddle_edges_{name}.png")),
        );
    }
    image::open(&path).expect("png").to_rgba8()
}

/// The same view in the roughness debug view.
fn roughness_view(app: &mut App, name: &str) -> RgbaImage {
    app.world.resource_mut::<RenderSettings>().debug_view = DebugView::Roughness;
    app.update_n(2);
    capture(app, &format!("{name}_roughness"))
}

/// Pixels of the near ground (the lower half) at most `roughness` rough.
fn smooth_pixels(rough: &RgbaImage, roughness: f32) -> usize {
    rough
        .enumerate_pixels()
        .filter(|(_, y, p)| *y >= H / 2 && linear(p[1]) < roughness)
        .count()
}

/// `mask` grown by `r` pixels (a square).
fn dilate(mask: &[bool], r: i32) -> Vec<bool> {
    let (w, h) = (W as i32, H as i32);
    let mut rows = vec![false; mask.len()];
    for y in 0..h {
        for x in 0..w {
            rows[(y * w + x) as usize] =
                ((x - r).max(0)..=(x + r).min(w - 1)).any(|q| mask[(y * w + q) as usize]);
        }
    }
    let mut out = vec![false; mask.len()];
    for y in 0..h {
        for x in 0..w {
            out[(y * w + x) as usize] =
                ((y - r).max(0)..=(y + r).min(h - 1)).any(|q| rows[(q * w + x) as usize]);
        }
    }
    out
}

/// The picture's luma in and round its puddles, found by the roughness view: mean luma of the
/// water, of the shore (the soil within 8 pixels of the water, about 3 cm here) and of the soil
/// beyond it (20 to 40 pixels out), and the brightest 2% of the shore and of the soil beyond.
struct Shore {
    water: f32,
    shore: f32,
    beyond: f32,
    shore_bright: f32,
    beyond_bright: f32,
    water_px: usize,
}

fn shore(img: &RgbaImage, rough: &RgbaImage, name: &str) -> Shore {
    let (w, h) = (W as usize, H as usize);
    // The near ground, where a puddle spans dozens of pixels.
    let ground = |i: usize| i / w >= h / 2;
    let water: Vec<bool> = rough
        .pixels()
        .enumerate()
        .map(|(i, p)| ground(i) && linear(p[1]) < 0.1)
        .collect();
    let near = dilate(&water, 8);
    let mid = dilate(&water, 20);
    let far = dilate(&water, 40);
    let (mut a, mut b, mut c) = (Vec::new(), Vec::new(), Vec::new());
    let mut out = img.clone();
    for i in 0..w * h {
        let (x, y) = ((i % w) as u32, (i / w) as u32);
        let l = luma(img.get_pixel(x, y));
        if water[i] {
            c.push(l);
        }
        if !ground(i) || water[i] {
            continue;
        }
        if near[i] {
            a.push(l);
            out.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
        } else if far[i] && !mid[i] {
            b.push(l);
            out.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
        }
    }
    if let Ok(dir) = std::env::var("ENGINE_SHOTS") {
        let _ = out.save(Path::new(&dir).join(format!("puddle_edges_{name}_bands.png")));
    }
    let water_px = water.iter().filter(|w| **w).count();
    assert!(
        a.len() > 500 && b.len() > 500,
        "{name}: no puddles found on screen ({water_px} water pixels)"
    );
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let bright = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v[(v.len() as f32 * 0.98) as usize]
    };
    Shore {
        water: mean(&c),
        shore: mean(&a),
        beyond: mean(&b),
        shore_bright: bright(&mut a),
        beyond_bright: bright(&mut b),
        water_px,
    }
}

#[test]
fn puddles_wear_no_bright_ring_under_a_street_lamp() {
    let Some((mut app, img)) = render("lantern", 1.0) else {
        return;
    };
    let rough = roughness_view(&mut app, "lantern");
    let s = shore(&img, &rough, "lantern");
    eprintln!(
        "{} water px: water mean {:.4}; shore mean {:.4}, 98% {:.4}; beyond mean {:.4}, 98% {:.4}",
        s.water_px, s.water, s.shore, s.shore_bright, s.beyond, s.beyond_bright
    );
    // Before, the shore's brightest were 2.3 times the soil's (0.50 against 0.22).
    assert!(
        s.shore_bright < 1.3 * s.beyond_bright,
        "the shore glints brighter than the soil round it: {:.3} against {:.3}",
        s.shore_bright,
        s.beyond_bright
    );
    // The water is clear over soaked soil, not a black hole.
    assert!(
        s.water > 0.4 * s.beyond,
        "the water is near black: {:.4} against the soil's {:.4}",
        s.water,
        s.beyond
    );
}

/// The soil's hollows hold water only while the ground is wet: on dry ground they are damp
/// silt, rough, with no mirror anywhere; soaked, they stand full.
#[test]
fn the_soils_puddles_dry_up_with_the_ground() {
    let Some((mut app, _)) = render("dry", 0.0) else {
        return;
    };
    let dry = smooth_pixels(&roughness_view(&mut app, "dry"), 0.1);
    let Some((mut app, _)) = render("soaked", 1.0) else {
        return;
    };
    let soaked = smooth_pixels(&roughness_view(&mut app, "soaked"), 0.1);
    eprintln!("mirror-smooth pixels: dry {dry}, soaked {soaked}");
    assert!(
        soaked > 1500,
        "no water stands on soaked ground ({soaked} pixels)"
    );
    assert!(dry < 50, "water stands on dry ground ({dry} pixels)");
}
