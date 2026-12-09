//! The night's fill light stays outside a shut room: a dark house at night with its door shut
//! and a small window, lit only by the ambient fill (the weather's starlight and airglow). The
//! fill is light from the sky, so inside it comes in through the window and fades into the room;
//! before, it lit the room evenly all through, its back wall as bright as the ground outside.
//! Needs a GPU or lavapipe; passes with a note when neither is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 320;
const H: u32 = 200;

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

fn block(w: &mut World, at: DVec3, size: [f32; 3]) {
    w.spawn((
        Transform::from_translation(at),
        MeshRenderer::new(
            Shape::Cuboid { size },
            StandardMaterial::color(0.6, 0.6, 0.6).with_roughness(1.0),
        ),
    ));
}

/// The room's inside: x -3..3, z -2..2, 2.6 m high; its window in the -z wall.
fn render(camera: (DVec3, DVec3), name: &str) -> Option<(App, RgbaImage)> {
    engine_core::log::init("error");
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = W;
        w.height = H;
    }
    app.add_plugins(engine_world::WorldPlugin);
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
    }
    app.world.resource_mut::<FogSettings>().density = 0.0;
    app.world.resource_mut::<Atmosphere>().enabled = false;
    // The weather's night fill, and nothing else: no sun, moon or lamps.
    *app.world.resource_mut::<AmbientLight>() = AmbientLight {
        color: [0.35, 0.45, 0.8],
        brightness: 0.15,
    };
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: -3.0 },
            ..Camera::perspective(70.0)
        },
        Transform::from_translation(camera.0).looking_at(camera.1, Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [60.0, 60.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.6, 0.6, 0.6).with_roughness(1.0),
        ),
    ));
    let d = DVec3::new;
    // Walls 0.2 m thick, a roof; the -z wall round a window 1 m wide, 0.9 m tall.
    block(w, d(3.1, 1.3, 0.0), [0.2, 2.6, 4.4]);
    block(w, d(-3.1, 1.3, 0.0), [0.2, 2.6, 4.4]);
    block(w, d(0.0, 1.3, 2.1), [6.4, 2.6, 0.2]);
    block(w, d(-1.75, 1.3, -2.1), [2.5, 2.6, 0.2]);
    block(w, d(1.75, 1.3, -2.1), [2.5, 2.6, 0.2]);
    block(w, d(0.0, 0.5, -2.1), [1.0, 1.0, 0.2]);
    block(w, d(0.0, 2.25, -2.1), [1.0, 0.7, 0.2]);
    block(w, d(0.0, 2.7, 0.0), [6.4, 0.2, 4.4]);
    w.spawn((
        Transform::from_xyz(0.0, 1.3, 0.0),
        engine_world::Room::new("house", Vec3::new(3.0, 1.3, 2.0)),
    ));
    // The window faces -z (its front, outside), the house behind it.
    w.spawn((
        Transform::from_xyz(0.0, 1.45, -2.1)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
        engine_world::Portal {
            kind: engine_world::PortalKind::Window,
            half_size: Vec2::new(0.5, 0.45),
            open: 1.0,
            glass: 0.8,
            back: "house".into(),
            ..Default::default()
        },
    ));
    app.update_n(4);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("night_fill_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    let img = image::open(&path).expect("read back").to_rgba8();
    Some((app, img))
}

#[test]
fn the_night_fill_stays_out_of_a_shut_room() {
    // Outside, the ground before the house.
    let Some((app, img)) = render(
        (DVec3::new(2.0, 1.7, -9.0), DVec3::new(0.0, 0.0, -4.0)),
        "outside",
    ) else {
        return;
    };
    let ground = luma_at(&app, &img, DVec3::new(0.0, 0.0, -4.0));
    drop(app);
    // Inside, by the window, looking at the back wall.
    let (app, img) = render(
        (DVec3::new(0.0, 1.6, -1.6), DVec3::new(0.0, 1.0, 2.0)),
        "inside",
    )
    .expect("a GPU the first time");
    let back = luma_at(&app, &img, DVec3::new(-1.5, 1.2, 2.0));
    let floor = luma_at(&app, &img, DVec3::new(1.5, 0.0, 1.5));
    eprintln!("ground outside {ground:.4}, back wall {back:.4}, floor {floor:.4}");
    assert!(ground > 0.01, "the ground outside is dark: {ground}");
    assert!(
        back < ground * 0.4 && floor < ground * 0.4,
        "the fill lights the shut room like the open ground: back wall {back}, floor {floor} \
         against {ground} outside"
    );
}
