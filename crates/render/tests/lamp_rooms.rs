//! Lamps stay in their room: a lamp inside a house lights the street only through its door, and
//! neither the house next door nor the ground behind its walls. Lamps have no shadows, so
//! before, a lamp in a house lit everything round it facing it as if its walls weren't there. The room is
//! the house's `SkyLightVolume`, and its door a `SkyOpening` open by an amount; or, the same,
//! the house's `engine_world` `Room` and its door a `Portal`. Needs a GPU or lavapipe; passes
//! with a note when neither is available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, Renderer, capture_now};
use image::RgbaImage;

const W: u32 = 320;
const H: u32 = 200;
const LAMP: DVec3 = DVec3::new(0.0, 1.5, 0.0);

/// The room: the inside of the walls, 4 x 2.5 x 4 m, its floor at 0.
const ROOM_CENTER: DVec3 = DVec3::new(0.0, 1.25, 0.0);
const ROOM_HALF: [f32; 3] = [2.0, 1.25, 2.0];

#[derive(Clone, Copy, PartialEq)]
enum Room {
    /// The walls, no indoor volume: the lamp lights through them.
    None,
    /// The walls and their indoor volume, its door open by this much.
    Door(f32),
    /// The walls, an `engine_world` room inside them and a door portal open by this much.
    Portal(f32),
}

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

/// A house at night with a lamp inside and a door in its +z wall, 1 m wide and 2 m tall, seen
/// from outside.
fn render(room: Room, name: &str) -> Option<(App, RgbaImage)> {
    render_lit(room, LAMP, name)
}

/// [`render`] with the lamp at `lamp`.
fn render_lit(room: Room, lamp: DVec3, name: &str) -> Option<(App, RgbaImage)> {
    render_sized(room, lamp, PointLight::default().radius, name)
}

/// [`render_lit`] with a lamp of radius `radius`.
fn render_sized(room: Room, lamp: DVec3, radius: f32, name: &str) -> Option<(App, RgbaImage)> {
    engine_core::log::init("error");
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = W;
        w.height = H;
    }
    if let Room::Portal(_) = room {
        app.add_plugins(engine_world::WorldPlugin);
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
        // What's tested is the room keeping the lamp in, not the walls' shadows: lamps here
        // have none, so without a room the lamp lights through its walls.
        s.lamp_shadows = 0;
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
        Transform::from_xyz(6.0, 2.5, 7.0).looking_at(DVec3::new(0.8, 0.6, 1.0), Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [60.0, 60.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.5, 0.5, 0.5).with_roughness(1.0),
        ),
    ));
    // Walls 0.2 m thick round the room, a roof, and the door's gap in the +z wall.
    wall(w, DVec3::new(2.1, 1.3, 0.0), [0.2, 2.6, 4.4]);
    wall(w, DVec3::new(-2.1, 1.3, 0.0), [0.2, 2.6, 4.4]);
    wall(w, DVec3::new(0.0, 1.3, -2.1), [4.4, 2.6, 0.2]);
    wall(w, DVec3::new(-1.35, 1.3, 2.1), [1.7, 2.6, 0.2]);
    wall(w, DVec3::new(1.35, 1.3, 2.1), [1.7, 2.6, 0.2]);
    wall(w, DVec3::new(0.0, 2.3, 2.1), [1.0, 0.6, 0.2]);
    wall(w, DVec3::new(0.0, 2.7, 0.0), [4.4, 0.2, 4.4]);
    // The house next door, its wall facing this one.
    wall(w, DVec3::new(-4.5, 1.3, 3.0), [0.4, 2.6, 3.0]);
    w.spawn((
        Transform::from_translation(lamp),
        PointLight {
            intensity_lm: 800.0,
            range: 12.0,
            radius,
            ..Default::default()
        },
    ));
    if let Room::Door(open) = room {
        w.spawn((
            Transform::from_translation(ROOM_CENTER),
            SkyLightVolume::new(ROOM_HALF).with_door(
                BoxFace::PosZ,
                [-0.5, -1.25],
                [0.5, 0.75],
                open,
            ),
        ));
    }
    if let Room::Portal(open) = room {
        let w = &mut app.world;
        w.spawn((
            Transform::from_translation(ROOM_CENTER),
            engine_world::Room::new("house", Vec3::from(ROOM_HALF)),
        ));
        // In the middle of the +z wall, facing out; the house behind it.
        w.spawn((
            Transform::from_xyz(0.0, 1.0, 2.1),
            engine_world::Portal {
                kind: engine_world::PortalKind::Door,
                half_size: Vec2::new(0.5, 1.0),
                open,
                back: "house".into(),
                ..Default::default()
            },
        ));
    }
    app.update_n(4);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let path =
        std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lamp_rooms_{name}.png"));
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(
            &path,
            std::path::Path::new(&out).join(format!("lamp_rooms_{name}.png")),
        );
    }
    let img = image::open(&path).expect("png").to_rgba8();
    Some((app, img))
}

/// The wall next door, the ground behind the house's +x wall, and the ground the lamp lights
/// through the door.
fn measure(app: &App, img: &RgbaImage) -> [f32; 3] {
    [
        DVec3::new(-4.29, 1.0, 3.5),
        DVec3::new(3.2, 0.0, -0.5),
        DVec3::new(0.0, 0.0, 3.0),
    ]
    .map(|p| luma_at(app, img, p))
}

#[test]
fn a_lamp_in_a_house_lights_the_street_only_through_its_door() {
    let Some((app0, img0)) = render(Room::None, "walls_only") else {
        return;
    };
    let [wall0, behind0, door0] = measure(&app0, &img0);
    drop(app0);
    let (app, img) = render(Room::Door(1.0), "open").expect("rendered once");
    let [wall, behind, door] = measure(&app, &img);
    drop(app);
    let (app, img) = render(Room::Door(0.0), "shut").expect("rendered once");
    let [_, _, shut] = measure(&app, &img);
    drop(app);
    let (app, img) = render(Room::Portal(1.0), "portal_open").expect("rendered once");
    let [p_wall, p_behind, p_door] = measure(&app, &img);
    drop(app);
    let (app, img) = render(Room::Portal(0.0), "portal_shut").expect("rendered once");
    let [_, _, p_shut] = measure(&app, &img);
    drop(app);
    eprintln!(
        "as a room and a portal: wall {p_wall:.4}, behind it {p_behind:.4}, through the door \
         {p_door:.4} ({p_shut:.4} shut)"
    );
    assert!(
        p_wall < wall0 * 0.05 && p_behind < behind0 * 0.05,
        "the room doesn't keep the lamp in: {p_wall:.4}, {p_behind:.4}"
    );
    assert!(
        p_door > door0 * 0.95 && p_shut < door0 * 0.05,
        "the portal doesn't let the lamp's light out by how far it is open: {p_door:.4}, \
         {p_shut:.4} against {door0:.4}"
    );
    eprintln!(
        "without the room: wall {wall0:.4}, behind it {behind0:.4}, through the door {door0:.4}"
    );
    eprintln!(
        "with it: wall {wall:.4}, behind it {behind:.4}, through the door {door:.4} ({shut:.4} shut)"
    );
    assert!(
        wall0 > 0.01 && behind0 > 0.01,
        "the lamp doesn't light the outside without the room: {wall0}, {behind0}"
    );
    assert!(door0 > 0.01, "nothing lit through the door: {door0}");
    assert!(
        wall < wall0 * 0.05,
        "the lamp lights the house next door through its walls: {wall:.4} against {wall0:.4}"
    );
    assert!(
        behind < behind0 * 0.05,
        "the lamp lights the ground behind its wall: {behind:.4} against {behind0:.4}"
    );
    assert!(
        door > door0 * 0.95,
        "the door doesn't let the lamp's light out: {door:.4} against {door0:.4}"
    );
    assert!(
        shut < door0 * 0.05,
        "a shut door lets the lamp's light out: {shut:.4} against {door0:.4}"
    );
}

/// A street lamp in front of a house lights the outside of its walls as if the house had no
/// room: its room keeps out only the light of lamps on the other side of a wall.
#[test]
fn a_street_lamp_lights_the_outside_of_a_house() {
    let street = DVec3::new(0.8, 1.9, 4.0);
    let Some((app0, img0)) = render_lit(Room::None, street, "street_walls_only") else {
        return;
    };
    // The +z wall's outer face either side of the door, and the ground before it.
    let spots = [
        DVec3::new(1.4, 1.2, 2.21),
        DVec3::new(-1.2, 1.2, 2.21),
        DVec3::new(1.5, 0.0, 3.5),
    ];
    let lit0 = spots.map(|p| luma_at(&app0, &img0, p));
    drop(app0);
    for room in [Room::Door(0.0), Room::Portal(0.0)] {
        let (app, img) = render_lit(room, street, "street_room").expect("rendered once");
        let lit = spots.map(|p| luma_at(&app, &img, p));
        drop(app);
        eprintln!("without the room {lit0:?}, with it {lit:?}");
        for (a, b) in lit.iter().zip(lit0) {
            assert!(
                b > 0.01 && *a > b * 0.95,
                "the house's room keeps a street lamp off its own walls: {lit:?} against {lit0:?}"
            );
        }
    }
}

/// A large light's patch through a doorway has soft edges, a small one's crisp: the door's
/// edges blur across the penumbra the light's sphere casts through it. Before, a burning room's
/// light (a sphere half a meter across) left the door as a hard-edged beam across the street,
/// a projector's rather than a fire's.
#[test]
fn a_large_light_spills_out_of_a_door_with_soft_edges() {
    // On the ground 3.5 m out, the ray from the lamp crosses the door's plane (z = 2) at 4/7 of
    // the way: x = 0.35 there is 0.15 m inside the door's edge, x = 0.65 0.15 m outside it.
    let inside = DVec3::new(0.35 * 3.5 / 2.0, 0.0, 3.5);
    let outside = DVec3::new(0.65 * 3.5 / 2.0, 0.0, 3.5);
    let Some((app, img)) = render_sized(Room::Door(1.0), LAMP, 0.02, "door_small_lamp") else {
        return;
    };
    let (small_in, small_out) = (luma_at(&app, &img, inside), luma_at(&app, &img, outside));
    drop(app);
    let (app, img) =
        render_sized(Room::Door(1.0), LAMP, 0.3, "door_large_lamp").expect("rendered once");
    let (large_in, large_out) = (luma_at(&app, &img, inside), luma_at(&app, &img, outside));
    eprintln!(
        "small lamp: inside the edge {small_in:.4}, outside {small_out:.4}; large lamp: inside \
         {large_in:.4}, outside {large_out:.4}"
    );
    assert!(small_in > 0.01, "nothing lit through the door: {small_in}");
    assert!(
        small_out < small_in * 0.03,
        "a small lamp's patch has a soft edge: {small_out:.4} beside {small_in:.4}"
    );
    assert!(
        large_out > small_in * 0.08 && large_in < small_in * 0.95,
        "a large lamp's patch keeps a hard edge: inside {large_in:.4}, outside {large_out:.4} \
         against {small_in:.4}"
    );
}
