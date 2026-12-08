//! Night vision (`RenderSettings::night_desaturation`): as the light falls the rods take over
//! from the cones, and what they see has no color. Firelight, which the rods barely see, keeps
//! its warmth at the dim edge of a hearth's reach (a third of a candela a square meter: a wall
//! across a hearth-lit room at night) instead of turning a cold gray, while dim blue-white
//! moonlight turns blue-gray. Needs a GPU or lavapipe; passes with a note when neither is
//! available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};

const W: u32 = 256;
const H: u32 = 128;
/// 0.3 cd/m² shows a little under the middle gray.
const EV100: f32 = 0.5;

const FIRELIGHT: [f32; 3] = [1.0, 0.5, 0.22];
const MOONLIGHT: [f32; 3] = [0.8, 0.9, 1.0];

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Two glowing panels, each filling half the picture: firelit at 0.3 cd/m² on the left,
/// moonlit at 0.03 on the right. Their mean linear color, left and right.
fn render(name: &str, night: f32) -> Option<[[f32; 3]; 2]> {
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
        s.anti_aliasing = AntiAliasing::None;
        s.film_grain = 0.0;
        s.vignette = 0.0;
        s.sharpness = 0.0;
        s.bloom_intensity = 0.0;
        s.volumetric_fog = false;
        s.saturation = 1.0;
        s.contrast = 1.0;
        s.night_desaturation = night;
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
    for (x, color, nits) in [(-2.0, FIRELIGHT, 0.3), (2.0, MOONLIGHT, 0.03)] {
        w.spawn((
            Transform::from_xyz(x, 0.0, 0.0),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [4.0, 4.0, 0.1],
                },
                StandardMaterial::color(0.0, 0.0, 0.0)
                    .with_roughness(1.0)
                    .with_emissive(color, nits / luminance(color)),
            )
            .without_shadows(),
        ));
    }
    app.update_n(3);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("night_vision_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    let img = image::open(&path).expect("png").to_rgba8();
    let mean = |x0: u32| {
        let mut sum = [0.0f32; 3];
        let mut n = 0.0;
        for y in H / 4..3 * H / 4 {
            for x in x0..x0 + W / 4 {
                let p = img.get_pixel(x, y);
                for (s, v) in sum.iter_mut().zip(p.0) {
                    *s += linear(v);
                }
                n += 1.0;
            }
        }
        sum.map(|s| s / n)
    };
    Some([mean(W / 8), mean(5 * W / 8)])
}

#[test]
fn firelight_keeps_its_warmth_where_moonlight_turns_blue_gray() {
    let (Some(day), Some(night)) = (render("off", 0.0), render("on", 0.7)) else {
        return;
    };
    let warmth = |c: [f32; 3]| c[0] / c[2].max(1e-4);
    let [fire_day, moon_day] = day;
    let [fire_night, moon_night] = night;
    eprintln!("firelit: {fire_day:?} -> {fire_night:?}; moonlit: {moon_day:?} -> {moon_night:?}");
    // The firelit wall: the old fade (to the photopic gray, by 0.3 cd/m² four fifths of the way)
    // left it a third as warm; the rods see too little of firelight to gray it so.
    assert!(
        warmth(fire_night) > 0.6 * warmth(fire_day),
        "firelight grayed: {fire_day:?} -> {fire_night:?}"
    );
    // And it is not brightened by the rods: it may only darken.
    assert!(luminance(fire_night) <= luminance(fire_day) * 1.02);
    // The moonlit wall turns blue-gray: well bluer than red, and less warm than its own
    // blue-white shows with the cones alone.
    assert!(
        moon_night[2] > 1.15 * moon_night[0],
        "moonlight stayed white: {moon_day:?} -> {moon_night:?}"
    );
    assert!(warmth(moon_night) < 0.9 * warmth(moon_day));
}
