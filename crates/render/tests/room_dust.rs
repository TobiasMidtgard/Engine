//! Dust in a room's air (`RenderSettings::room_dust`) lights up where light comes in, not all
//! over: in a house by day, the dust over the wall facing away from the window stays faint,
//! and the dust looking toward the window glows. Before, the air indoors was lit by the sky as
//! if the room weren't there for 4 m round every opening, so the dust made a grey haze through
//! the whole house. Needs a GPU or lavapipe; passes with a note when neither is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 320;
const H: u32 = 200;

/// The room: the inside of the walls, 6 x 2.6 x 5 m, its floor at 0.
const ROOM_CENTER: DVec3 = DVec3::new(0.0, 1.3, 0.0);
const ROOM_HALF: [f32; 3] = [3.0, 1.3, 2.5];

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

fn wall(w: &mut World, at: DVec3, size: [f32; 3]) {
    w.spawn((
        Transform::from_translation(at),
        MeshRenderer::new(
            Shape::Cuboid { size },
            StandardMaterial::color(0.6, 0.6, 0.6).with_roughness(1.0),
        ),
    ));
}

/// A house by day with a 1.2 x 1.2 m window in its +z wall, seen from inside: looking at the
/// back wall (`toward_window` false) or at the window wall. Its room is an `engine_world`
/// room with a window portal; looking toward the window it is a `SkyLightVolume` whose walls
/// take the sky only within 0.3 m of the window (with probe light off, walls take it within
/// 4 m of a room's opening and the wall beside the window would be as bright as outdoors).
/// Both get the dust.
fn render(dust: f32, toward_window: bool, name: &str) -> Option<(App, RgbaImage)> {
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
        s.volumetric_fog = true;
        s.room_dust = dust;
        s.probe_gi = false;
        s.screen_space_gi = false;
        s.ambient_occlusion = false;
    }
    app.world.resource_mut::<FogSettings>().density = 0.0;
    app.world.resource_mut::<AmbientLight>().brightness = 0.0;
    let w = &mut app.world;
    let (eye, at) = if toward_window {
        (DVec3::new(0.0, 1.4, -2.2), DVec3::new(0.0, 1.4, 2.5))
    } else {
        (DVec3::new(0.0, 1.4, 2.2), DVec3::new(0.0, 1.2, -2.5))
    };
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 9.0 },
            ..Camera::perspective(70.0)
        },
        Transform::from_translation(eye).looking_at(at, Vec3::Y),
    ));
    // The sun high in the south-west, its light on the roof, not through the window.
    w.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(0.4, -1.0, 0.3), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [60.0, 60.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.3, 0.3, 0.3).with_roughness(1.0),
        ),
    ));
    // Walls 0.2 m thick round the room, a roof, and the window's gap in the +z wall (sill at
    // 0.8 m, head at 2.0 m, from x -0.6 to 0.6).
    wall(w, DVec3::new(3.1, 1.3, 0.0), [0.2, 2.6, 5.4]);
    wall(w, DVec3::new(-3.1, 1.3, 0.0), [0.2, 2.6, 5.4]);
    wall(w, DVec3::new(0.0, 1.3, -2.6), [6.4, 2.6, 0.2]);
    wall(w, DVec3::new(-1.85, 1.3, 2.6), [2.5, 2.6, 0.2]);
    wall(w, DVec3::new(1.85, 1.3, 2.6), [2.5, 2.6, 0.2]);
    wall(w, DVec3::new(0.0, 0.4, 2.6), [1.2, 0.8, 0.2]);
    wall(w, DVec3::new(0.0, 2.3, 2.6), [1.2, 0.6, 0.2]);
    wall(w, DVec3::new(0.0, 2.7, 0.0), [6.4, 0.2, 5.4]);
    if toward_window {
        let mut room = SkyLightVolume::new(ROOM_HALF).with_window(
            BoxFace::PosZ,
            [-0.6, -0.5],
            [0.6, 0.7],
            1.0,
        );
        room.fade = 0.3;
        w.spawn((Transform::from_translation(ROOM_CENTER), room));
    } else {
        w.spawn((
            Transform::from_translation(ROOM_CENTER),
            engine_world::Room::new("house", Vec3::from(ROOM_HALF)),
        ));
        w.spawn((
            Transform::from_xyz(0.0, 1.4, 2.6),
            engine_world::Portal {
                kind: engine_world::PortalKind::Window,
                half_size: Vec2::new(0.6, 0.6),
                open: 1.0,
                back: "house".into(),
                ..Default::default()
            },
        ));
    }
    app.update_n(24);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("room_dust_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(
            &path,
            std::path::Path::new(&out).join(format!("room_dust_{name}.png")),
        );
    }
    let img = image::open(&path).expect("png").to_rgba8();
    Some((app, img))
}

/// The back wall, low and high, and its corner by the floor.
const BACK: [DVec3; 3] = [
    DVec3::new(-1.0, 0.8, -2.5),
    DVec3::new(1.0, 1.8, -2.5),
    DVec3::new(-2.0, 0.3, -2.5),
];
/// The floor halfway to the back wall, lit by the sky through the window.
const FLOOR: DVec3 = DVec3::new(0.0, 0.0, -0.5);
/// The window wall beside the window.
const BESIDE_WINDOW: DVec3 = DVec3::new(-1.0, 1.4, 2.5);

#[test]
fn room_dust_glows_toward_the_window_and_not_all_through_the_room() {
    let Some((clear, img)) = render(0.0, false, "clear") else {
        return;
    };
    let clear_back = BACK.map(|p| luma_at(&clear, &img, p));
    let floor = luma_at(&clear, &img, FLOOR);
    drop(clear);
    let (dusty, img) = render(0.012, false, "dusty").expect("a GPU the first time");
    let dusty_back = BACK.map(|p| luma_at(&dusty, &img, p));
    drop(dusty);
    eprintln!("back wall: clear {clear_back:.4?}, dusty {dusty_back:.4?}; floor {floor:.4}");
    // The back wall gets next to no light (no bounce here), so the dust's own light over it
    // is weighed against the sky-lit floor: before, it added a tenth of the floor's
    // brightness all over the wall.
    assert!(floor > 0.05, "the floor is dark: {floor}");
    for (c, d) in clear_back.iter().zip(&dusty_back) {
        assert!(
            d - c < 0.03 * floor,
            "haze over the back wall: {d} over {c} (the floor {floor})"
        );
    }
    // Looking toward the window, the dust in front of it scatters its light forward.
    let (clear, img) = render(0.0, true, "clear_window").unwrap();
    let clear_window = luma_at(&clear, &img, BESIDE_WINDOW);
    drop(clear);
    let (dusty, img) = render(0.012, true, "dusty_window").unwrap();
    let dusty_window = luma_at(&dusty, &img, BESIDE_WINDOW);
    eprintln!("beside the window: clear {clear_window:.4}, dusty {dusty_window:.4}");
    assert!(
        dusty_window > clear_window * 1.1,
        "no glow toward the window: {dusty_window} of {clear_window}"
    );
}

/// A smithy by day: the same room with its whole +z front open (a `SkyLightVolume` whose +z
/// face is one opening), seen from just inside the open front looking along it at the -x
/// wall's inside.
fn open_front(dust: f32, name: &str) -> Option<(App, RgbaImage)> {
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
        s.volumetric_fog = true;
        s.room_dust = dust;
        s.probe_gi = false;
        s.screen_space_gi = false;
        s.ambient_occlusion = false;
    }
    app.world.resource_mut::<FogSettings>().density = 0.0;
    app.world.resource_mut::<AmbientLight>().brightness = 0.0;
    let w = &mut app.world;
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100: 9.0 },
            ..Camera::perspective(70.0)
        },
        Transform::from_xyz(1.5, 1.5, 2.2).looking_at(DVec3::new(-3.0, 1.0, 1.2), Vec3::Y),
    ));
    w.spawn((
        DirectionalLight::default(),
        Transform::default().looking_at(DVec3::new(0.4, -1.0, 0.3), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [60.0, 60.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.3, 0.3, 0.3).with_roughness(1.0),
        ),
    ));
    wall(w, DVec3::new(3.1, 1.3, 0.0), [0.2, 2.6, 5.4]);
    wall(w, DVec3::new(-3.1, 1.3, 0.0), [0.2, 2.6, 5.4]);
    wall(w, DVec3::new(0.0, 1.3, -2.6), [6.4, 2.6, 0.2]);
    wall(w, DVec3::new(0.0, 2.7, 0.0), [6.4, 0.2, 5.4]);
    let mut room =
        SkyLightVolume::new(ROOM_HALF).with_window(BoxFace::PosZ, [-3.0, -1.3], [3.0, 1.3], 1.0);
    room.fade = 0.3;
    w.spawn((Transform::from_translation(ROOM_CENTER), room));
    app.update_n(24);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("room_dust_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(
            &path,
            std::path::Path::new(&out).join(format!("room_dust_{name}.png")),
        );
    }
    let img = image::open(&path).expect("png").to_rgba8();
    Some((app, img))
}

/// The -x wall's inside by the open front.
const BY_THE_FRONT: [DVec3; 3] = [
    DVec3::new(-2.95, 0.8, 1.6),
    DVec3::new(-2.95, 1.6, 0.8),
    DVec3::new(-2.95, 1.2, 2.2),
];

/// Air beside a wide opening is the outside's: a smithy's dust laid a milky veil over its open
/// front, lit by half the sky (RPG tour step 41).
#[test]
fn a_rooms_dust_thins_out_at_a_wide_open_front() {
    let Some((clear, img)) = open_front(0.0, "front_clear") else {
        return;
    };
    let clear_wall = BY_THE_FRONT.map(|p| luma_at(&clear, &img, p));
    drop(clear);
    let (dusty, img) = open_front(0.012, "front_dusty").expect("a GPU the first time");
    let dusty_wall = BY_THE_FRONT.map(|p| luma_at(&dusty, &img, p));
    eprintln!("by the front: clear {clear_wall:.4?}, dusty {dusty_wall:.4?}");
    // The wall by the front is dim, so judge the veil by what the dust adds, not as a
    // ratio: a full-strength veil there added 0.06 to 0.15.
    for (c, d) in clear_wall.iter().zip(&dusty_wall) {
        assert!(
            d - c < 0.01,
            "a veil over the wall by the open front: {d} over {c} without dust"
        );
    }
}
