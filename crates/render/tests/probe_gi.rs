//! Probe GI (`RenderSettings::probe_gi`): a closed room keeps the noon sky out, a sunlit patch on
//! the floor lights the room around it, a torch's light bounces off the walls of its room at night,
//! and none of it leaks through a wall into the room next door; an indoor volume's closed faces
//! stop the probes' rays where no mesh does (rock drawn by another feature); a mirror reflects what
//! is behind the camera through world reflections; and walking with a budget smaller than a plane
//! of probes never starts them all over. On a GPU that holds the frame's ray scene (lavapipe does)
//! the rays trace it (`trial_cut_more::RAY_WORLD`, the one part of the ray-traced lighting on
//! here), and a large mesh is in it within a few frames, its structure compacted; elsewhere they
//! walk the probes' own scene in software. The software walk's gather is tested on that walk alone:
//! meshes far from the probe grid are not built for its rays, a still scene isn't gathered again
//! every frame, moving entities far from the grid don't gather it again, a near one moving updates
//! only its own instance and the rays see it where it went, a large mesh builds on a worker before
//! the rays see it, and a world shift moves the gather without reading every entity again
//! (tests/ray_scene.rs holds the frame's ray scene to the same, and its pictures to the software
//! walk's). With `trial_cut_more::RAY_PROBES` on the frame's ray scene a change of light reaches
//! the probes four times sooner and the probes inside the ground sleep. Hair indoors takes the
//! probes' light as the walls do. Needs a GPU or lavapipe; passes with a note when neither is
//! available.

use engine_core::prelude::*;
use engine_render::prelude::*;
use engine_render::settings::trial_cut_more::{RAY_WORLD, RAYS};
use engine_render::{RenderDisabled, capture_now};

const W: u32 = 160;
const H: u32 = 120;
/// The room's inside: 6 m square, 3 m high, the floor's top at y = 0.
const HALF: f64 = 3.0;
const HEIGHT: f64 = 3.0;
const THICK: f64 = 0.3;

fn app(probe_gi: bool) -> App {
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
        s.anti_aliasing = AntiAliasing::None;
        // Only the probes bounce light here, and no dust in a room's air glows in front of
        // the walls they light (a closed volume over a sunlit roofless room has it).
        s.screen_space_gi = false;
        s.room_dust = 0.0;
        s.probe_gi = probe_gi;
        s.gi_probe_spacing = 1.0;
        s.gi_probe_grid = [16, 8, 16];
        s.gi_probes_per_frame = 16 * 8 * 16;
        s.gi_hysteresis = 0.5;
        // The ray-traced lighting's parts are off here whatever the defaults hold, but for
        // the frame's ray scene, which the probes trace where the GPU holds it: a test that
        // wants another part sets it, one that wants the software walk asks for it
        // (`app_rays(false)`).
        s.trial_cuts_more = (s.trial_cuts_more & !RAYS) | RAY_WORLD;
    }
    app
}

fn slab(w: &mut World, center: DVec3, size: DVec3, albedo: f32) {
    w.spawn((
        Transform::from_translation(center),
        MeshRenderer::new(
            Shape::Cuboid {
                size: size.as_vec3().to_array(),
            },
            StandardMaterial::color(albedo, albedo, albedo).with_roughness(0.9),
        ),
    ));
}

/// A closed room centered on `at` (its floor's top), its walls `albedo`; `hole`: a square
/// opening of that size in the roof, its middle above `at + (0, 0, hole_z)`; `floor`: the floor's
/// albedo.
fn room(w: &mut World, at: DVec3, albedo: f32, floor: f32, hole: Option<(f64, f64)>) {
    let (h, t) = (HALF, THICK);
    let outer = 2.0 * (h + t);
    slab(
        w,
        at + DVec3::new(0.0, -t * 0.5, 0.0),
        DVec3::new(outer, t, outer),
        floor,
    );
    for (x, z, sx, sz) in [
        (h + t * 0.5, 0.0, t, outer),
        (-h - t * 0.5, 0.0, t, outer),
        (0.0, h + t * 0.5, outer, t),
        (0.0, -h - t * 0.5, outer, t),
    ] {
        slab(
            w,
            at + DVec3::new(x, HEIGHT * 0.5, z),
            DVec3::new(sx, HEIGHT, sz),
            albedo,
        );
    }
    let roof_y = HEIGHT + t * 0.5;
    match hole {
        None => slab(
            w,
            at + DVec3::new(0.0, roof_y, 0.0),
            DVec3::new(outer, t, outer),
            albedo,
        ),
        Some((size, z)) => {
            // Four slabs around the opening.
            let (lo, hi) = (z - size * 0.5, z + size * 0.5);
            let edge = h + t;
            slab(
                w,
                at + DVec3::new(0.0, roof_y, (lo - edge) * 0.5),
                DVec3::new(outer, t, lo + edge),
                albedo,
            );
            slab(
                w,
                at + DVec3::new(0.0, roof_y, (hi + edge) * 0.5),
                DVec3::new(outer, t, edge - hi),
                albedo,
            );
            for side in [-1.0, 1.0] {
                slab(
                    w,
                    at + DVec3::new(side * (size * 0.5 + edge) * 0.5, roof_y, z),
                    DVec3::new(edge - size * 0.5, t, size),
                    albedo,
                );
            }
        }
    }
}

fn camera(w: &mut World, eye: DVec3, target: DVec3, ev100: f32) {
    w.spawn((
        Camera {
            exposure: Exposure::Manual { ev100 },
            ..Camera::perspective(70.0)
        },
        Transform::from_translation(eye).looking_at(target, Vec3::Y),
    ));
}

fn sun(w: &mut World, illuminance: f32, toward: DVec3) {
    w.spawn((
        DirectionalLight {
            illuminance,
            ..Default::default()
        },
        Transform::default().looking_at(toward, Vec3::Y),
    ));
}

fn ground(w: &mut World) {
    w.spawn((
        Transform::from_translation(DVec3::new(0.0, -THICK, 0.0)),
        MeshRenderer::new(
            Shape::Plane {
                size: [400.0, 400.0],
                subdivisions: 1,
            },
            StandardMaterial::color(0.3, 0.3, 0.3),
        ),
    ));
}

/// Mean brightness (0..255, linear-ish without a tonemapper) of the image's rectangle
/// `(x0, y0, x1, y1)` in fractions of its size, after `frames` frames; `None` without a GPU.
fn shoot(mut app: App, frames: usize, name: &str, rect: [f32; 4]) -> Option<f32> {
    app.update_n(frames);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    // Where probe GI is on, its rays traced on the path asked for, with nothing lost in the
    // frames so far (a loss shows in the diagnostics the frame after it).
    if app.world.resource::<Diagnostics>().get("render.gi.on") == Some(1.0) {
        on_hardware(&app);
    }
    let mean = brightness(&mut app, name, rect);
    let d = app.world.resource::<Diagnostics>();
    eprintln!(
        "{name}: {mean:.1} (probes {:?}, instances {:?} gathered, {:?} in the ray scene)",
        d.get("render.gi.probes_updated"),
        d.get("render.gi.instances"),
        d.get("render.ray.instances")
    );
    Some(mean)
}

/// Mean brightness of `rect` (as [`shoot`]) now, keeping the app.
fn brightness(app: &mut App, name: &str, rect: [f32; 4]) -> f32 {
    let dir = std::env::temp_dir().join("engine-probe-gi");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(&path, std::path::Path::new(&out).join(name));
    }
    let image = image::open(&path).expect("read the shot").to_rgb8();
    let (x0, y0) = ((rect[0] * W as f32) as u32, (rect[1] * H as f32) as u32);
    let (x1, y1) = ((rect[2] * W as f32) as u32, (rect[3] * H as f32) as u32);
    let mut sum = 0.0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = image.get_pixel(x, y);
            sum += (p[0] as f32 + p[1] as f32 + p[2] as f32) / 3.0;
        }
    }
    sum / ((x1 - x0) * (y1 - y0)) as f32
}

/// Looking at the far wall and the ceiling from near the back wall.
const EYE: DVec3 = DVec3::new(-0.5, 1.4, 2.4);
const TARGET: DVec3 = DVec3::new(0.3, 1.9, -3.0);
/// The far wall and ceiling, clear of the floor.
const UPPER: [f32; 4] = [0.15, 0.1, 0.85, 0.5];

#[test]
fn a_closed_room_keeps_the_noon_sky_out() {
    let scene = |gi: bool| {
        let mut app = app(gi);
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, None);
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
        camera(w, EYE, TARGET, 12.0);
        app
    };
    let Some(off) = shoot(scene(false), 6, "closed_off.png", UPPER) else {
        return;
    };
    let on = shoot(scene(true), 12, "closed_on.png", UPPER).expect("GPU");
    // Without the probes the walls see the sky through the guess; with them, only the fill.
    assert!(
        on < off * 0.4,
        "closed room: {on:.1} with probes, {off:.1} without"
    );
    assert!(on < 25.0, "closed room with probes: {on:.1}");
}

#[test]
fn a_sunlit_patch_on_the_floor_lights_the_room() {
    let scene = |floor: f32| {
        let mut app = app(true);
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, floor, Some((1.4, -0.5)));
        ground(w);
        // Nearly overhead, so the patch falls on the floor below the opening.
        sun(w, 110_000.0, DVec3::new(0.05, -1.0, -0.1));
        camera(w, EYE, TARGET, 12.0);
        app
    };
    let Some(dark) = shoot(scene(0.03), 16, "patch_dark_floor.png", UPPER) else {
        return;
    };
    let white = shoot(scene(0.8), 16, "patch_white_floor.png", UPPER).expect("GPU");
    // The walls and ceiling see the sunlit floor through the probes.
    assert!(
        white > dark * 1.5 + 4.0,
        "walls over a white floor {white:.1}, over a black one {dark:.1}"
    );
}

/// A lamp in the middle of room A at night; room B shares A's +X wall.
fn night(gi: bool, look_into_b: bool) -> App {
    let mut app = app(gi);
    let w = &mut app.world;
    room(w, DVec3::ZERO, 0.7, 0.6, None);
    let b = DVec3::X * (2.0 * HALF + THICK);
    room(w, b, 0.7, 0.6, None);
    ground(w);
    sun(w, 0.05, DVec3::new(0.3, -1.0, -0.4));
    w.spawn((
        Transform::from_translation(DVec3::new(-0.5, 1.2, -0.5)),
        PointLight {
            color: [1.0, 0.7, 0.4],
            intensity_lm: 2000.0,
            // Directly it reaches only the walls of its own room.
            range: 3.4,
            radius: 0.05,
        },
    ));
    let at = if look_into_b { b } else { DVec3::ZERO };
    camera(w, at + EYE, at + TARGET, 2.0);
    app
}

#[test]
fn a_lamp_lights_its_room_by_bounce_and_nothing_leaks_next_door() {
    let Some(a_off) = shoot(night(false, false), 6, "night_a_off.png", UPPER) else {
        return;
    };
    let a_on = shoot(night(true, false), 16, "night_a_on.png", UPPER).expect("GPU");
    let b_off = shoot(night(false, true), 6, "night_b_off.png", UPPER).expect("GPU");
    let b_on = shoot(night(true, true), 16, "night_b_on.png", UPPER).expect("GPU");
    assert!(
        a_on > a_off * 1.2 + 3.0,
        "the lamp's room: {a_on:.1} with probes, {a_off:.1} without"
    );
    assert!(
        b_on < b_off + 3.0 && b_on < a_on * 0.2,
        "the room next door: {b_on:.1} with probes, {b_off:.1} without (the lamp's {a_on:.1})"
    );
}

/// Whether the rays traced on the GPU's ray-tracing hardware: the frame's ray scene. Where the
/// settings ask for it (`gi_hardware_rays` and `trial_cut_more::RAY_WORLD`) and the device can
/// hold the scene (`render.ray.supported`), they must have, with nothing lost: rays that fell
/// back to software fail here instead of passing as a device that cannot hold the scene. Where
/// the settings ask for the software walk, they must not have.
fn on_hardware(app: &App) -> bool {
    let s = app.world.resource::<RenderSettings>();
    let wanted = s.gi_hardware_rays && s.trial_cuts_more & RAY_WORLD != 0;
    let d = app.world.resource::<Diagnostics>();
    let hardware = d.get("render.gi.hardware_rays") == Some(1.0);
    if !wanted {
        assert!(
            !hardware,
            "the software walk was asked for and the hardware traced"
        );
        return false;
    }
    if d.get("render.ray.supported") != Some(1.0) {
        return false;
    }
    assert_eq!(
        d.get("render.ray.losses"),
        Some(0.0),
        "the GPU lost the frame's ray scene"
    );
    assert!(hardware, "the hardware rays fell back to software");
    assert_eq!(
        d.get("render.gi.ray_world"),
        Some(1.0),
        "the probes traced a scene of their own"
    );
    true
}

/// The rays walked the probes' own scene in software, as the tests of its gather ask
/// (`app_rays(false)`): they read `render.gi.meshes`, `gathered`, `full_gather`, `instances` and
/// the like, which only that walk's gather sets. (The frame's ray scene has no gather of the
/// probes'; each of those tests names its twin on the frame's ray scene in tests/ray_scene.rs.)
fn software_walk(app: &App) {
    assert!(!on_hardware(app), "the software walk was asked for");
    assert_eq!(
        app.world
            .resource::<Diagnostics>()
            .get("render.gi.ray_world"),
        Some(0.0),
        "the probes traced the frame's ray scene"
    );
}

/// The software walk builds a hierarchy only for the meshes near the probe grid: a mesh 2 km
/// away is not built (`render.gi.meshes` counts those built). (The frame's ray scene holds what
/// is within its reaches of the camera: tests/ray_scene.rs, `the_scene_follows_the_camera`.)
#[test]
fn meshes_far_from_the_grid_are_not_built_for_its_rays() {
    let meshes = |far: bool| {
        let mut app = app_rays(false);
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, None);
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
        camera(w, EYE, TARGET, 12.0);
        if far {
            // Its own mesh (no other cuboid has this size), 2 km away.
            slab(w, DVec3::new(2000.0, 4.0, 0.0), DVec3::splat(7.7), 0.5);
        }
        app.update_n(4);
        if app.world.get_resource::<RenderDisabled>().is_some() {
            eprintln!("skipping: no GPU");
            return None;
        }
        software_walk(&app);
        app.world.resource::<Diagnostics>().get("render.gi.meshes")
    };
    let Some(near) = meshes(false) else {
        return;
    };
    let with_far = meshes(true).expect("GPU");
    eprintln!("meshes built: {near} near the room, {with_far} with a far one");
    assert!(near > 0.0);
    assert_eq!(with_far, near, "the far mesh was built");
}

#[test]
fn an_indoor_volume_keeps_the_sky_out_where_no_mesh_roofs_the_room() {
    // A room whose roof the probes can't see (a cave's rock drawn by another feature): open to
    // the sky for their rays unless a `SkyLightVolume` closes it.
    let scene = |volume: bool| {
        let mut app = app(true);
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, Some((2.0 * HALF, 0.0)));
        ground(w);
        // Its light falls away from the far wall's inner face.
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, 0.4));
        if volume {
            w.spawn((
                Transform::from_xyz(0.0, HEIGHT * 0.5, 0.0),
                SkyLightVolume::new([HALF as f32, HEIGHT as f32 * 0.5 + 0.2, HALF as f32])
                    .open(BoxFace::NegZ),
            ));
        }
        camera(w, EYE, DVec3::new(0.3, 1.0, -3.0), 12.0);
        app
    };
    // The far wall, below the sky over the open top.
    const WALL: [f32; 4] = [0.2, 0.35, 0.8, 0.65];
    let Some(open) = shoot(scene(false), 16, "roofless_open.png", WALL) else {
        return;
    };
    let closed = shoot(scene(true), 16, "roofless_volume.png", WALL).expect("GPU");
    assert!(
        closed < open * 0.5,
        "far wall: {closed:.1} inside the volume, {open:.1} without it"
    );
}

#[test]
fn a_volume_lets_the_sky_in_only_through_its_opening() {
    // The same roofless room, its volume open at the top: through the whole top, or only
    // through a skylight a tenth of its width (a cave mouth in a wide rock face).
    let scene = |opening: bool| {
        let mut app = app(true);
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, Some((2.0 * HALF, 0.0)));
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, 0.4));
        let mut volume = SkyLightVolume::new([HALF as f32, HEIGHT as f32 * 0.5 + 0.2, HALF as f32])
            .open(BoxFace::PosY);
        if opening {
            let r = HALF as f32 * 0.1;
            volume = volume.with_opening([-r, -r], [r, r]);
        }
        w.spawn((Transform::from_xyz(0.0, HEIGHT * 0.5, 0.0), volume));
        camera(w, EYE, DVec3::new(0.3, 1.0, -3.0), 12.0);
        app
    };
    const WALL: [f32; 4] = [0.2, 0.35, 0.8, 0.65];
    let Some(whole) = shoot(scene(false), 16, "skylight_whole.png", WALL) else {
        return;
    };
    let small = shoot(scene(true), 16, "skylight_small.png", WALL).expect("GPU");
    assert!(
        small < whole * 0.5,
        "far wall: {small:.1} through a skylight, {whole:.1} through the whole top"
    );
}

#[test]
fn probes_outside_a_closed_volume_do_not_light_its_walls() {
    // The roofless room under its closed volume: the probes above it, outside the volume, see
    // the open sky. The upper walls, between them and the probes inside, must not take their
    // light.
    let scene = |volume: bool| {
        let mut app = app(true);
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, Some((2.0 * HALF, 0.0)));
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, 0.4));
        if volume {
            w.spawn((
                Transform::from_xyz(0.0, HEIGHT * 0.5, 0.0),
                SkyLightVolume::new([HALF as f32, HEIGHT as f32 * 0.5 + 0.2, HALF as f32]),
            ));
        }
        camera(w, EYE, TARGET, 12.0);
        app
    };
    // The far wall's upper part, in its shade.
    const FAR_UPPER: [f32; 4] = [0.15, 0.35, 0.8, 0.6];
    let Some(open) = shoot(scene(false), 16, "walled_open.png", FAR_UPPER) else {
        return;
    };
    let closed = shoot(scene(true), 16, "walled_closed.png", FAR_UPPER).expect("GPU");
    assert!(
        closed < open * 0.1,
        "upper walls: {closed:.1} inside the closed volume, {open:.1} without it"
    );
}

/// A mirror facing the camera reflects a sunlit red wall behind the camera: off screen, so
/// screen-space reflections can't see it, but world reflections trace it in the rays' scene.
#[test]
fn a_mirror_reflects_a_wall_behind_the_camera() {
    let scene = |world_reflections: bool| {
        let mut app = app(true);
        app.world.resource_mut::<RenderSettings>().world_reflections = world_reflections;
        mirror(&mut app.world);
        app
    };
    let Some(off) = red_share(scene(false), "mirror_off.png") else {
        return;
    };
    let on = red_share(scene(true), "mirror_on.png").expect("GPU");
    assert!(
        on > 0.25 && on > off + 0.2,
        "mirror's red share: {on:.2} with world reflections, {off:.2} without"
    );
}

/// A mirror facing the camera, and a red wall behind the camera that the sun lights.
fn mirror(w: &mut World) {
    ground(w);
    w.spawn((
        Transform::from_translation(DVec3::new(0.0, 1.5, -3.0)),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [5.0, 3.0, 0.1],
            },
            StandardMaterial::color(0.95, 0.95, 0.95)
                .with_metallic(1.0)
                .with_roughness(0.05),
        ),
    ));
    w.spawn((
        Transform::from_translation(DVec3::new(0.0, 2.0, 4.0)),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [8.0, 4.0, 0.3],
            },
            StandardMaterial::color(0.8, 0.05, 0.05).with_roughness(0.9),
        ),
    ));
    // From behind the mirror, onto the red wall's face.
    sun(w, 110_000.0, DVec3::new(0.2, -0.8, 0.6));
    camera(
        w,
        DVec3::new(0.0, 1.5, 1.0),
        DVec3::new(0.0, 1.5, -3.0),
        14.0,
    );
}

/// How much redder than its other channels the middle of the picture is (0 = gray, 1 = pure
/// red), after 12 frames; `None` without a GPU.
fn red_share(mut app: App, name: &str) -> Option<f32> {
    app.update_n(12);
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("skipping: no GPU ({})", d.0);
        return None;
    }
    let dir = std::env::temp_dir().join("engine-probe-gi");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    capture_now(&mut app.world, &path).expect("screenshot");
    if let Ok(out) = std::env::var("ENGINE_SHOTS") {
        let _ = std::fs::copy(&path, std::path::Path::new(&out).join(name));
    }
    let image = image::open(&path).expect("read the shot").to_rgb8();
    let mut sum = [0.0f32; 3];
    let mut n = 0.0;
    for y in H * 3 / 10..H * 7 / 10 {
        for x in W * 3 / 10..W * 7 / 10 {
            let p = image.get_pixel(x, y);
            for c in 0..3 {
                sum[c] += p[c] as f32;
            }
            n += 1.0;
        }
    }
    let [r, g, b] = sum.map(|c| c / n);
    let share = (r - 0.5 * (g + b)) / r.max(1.0);
    eprintln!("{name}: rgb {r:.1} {g:.1} {b:.1}, red share {share:.2}");
    Some(share)
}

/// The software walk's instance gather runs again only when the scene changes: a still room is
/// gathered in the first frames and then left alone, and a wall that moves is gathered again
/// the next frame. (The frame's ray scene builds nothing for a scene at rest and puts what moves
/// in its moving structure: tests/ray_scene.rs, `a_lid_that_slides_or_leaves_lets_the_sun_in`.)
#[test]
fn a_still_scene_is_not_gathered_again_every_frame() {
    let mut app = app_rays(false);
    let w = &mut app.world;
    room(w, DVec3::ZERO, 0.7, 0.5, None);
    sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
    camera(w, EYE, TARGET, 12.0);
    let block = w
        .spawn((
            Transform::from_translation(DVec3::new(0.0, 0.5, 0.0)),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.5, 1.0, 0.5],
                },
                StandardMaterial::color(0.5, 0.5, 0.5),
            ),
        ))
        .id();
    app.update_n(6);
    if app.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("skipping: no GPU");
        return;
    }
    software_walk(&app);
    let gathered = |app: &App| {
        let d = app.world.resource::<Diagnostics>();
        (
            d.get("render.gi.gathered").unwrap_or(-1.0),
            d.get("render.gi.instances").unwrap_or(-1.0),
            d.get("render.gi.full_gather").unwrap_or(-1.0),
        )
    };
    let still = gathered(&app);
    app.world
        .get_mut::<Transform>(block)
        .expect("block")
        .translation
        .x = 1.0;
    app.update();
    let moved = gathered(&app);
    eprintln!("still: {still:?}, after a move: {moved:?}");
    assert_eq!(
        still,
        (0.0, 7.0, 0.0),
        "a still room's gather (gathered, instances, all read again)"
    );
    // Only the block's instance is read and written again.
    assert_eq!(moved, (1.0, 7.0, 0.0), "after the block moved");
}

/// A crowd far from the probe grid costs the software walk's gather nothing: moving one of them
/// doesn't gather the instances again, moving or removing one near the grid does, and the gather
/// reads only the entities near the grid (`render.gi.build_ms` stays small with thousands far
/// away). (The frame's ray scene leaves out what is past its reaches, tests/ray_scene.rs,
/// `the_scene_follows_the_camera`; what far movers cost its features is not tested there.)
#[test]
fn far_entities_moving_leave_the_gather_alone() {
    let mut app = app_rays(false);
    let w = &mut app.world;
    room(w, DVec3::ZERO, 0.7, 0.5, None);
    sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
    camera(w, EYE, TARGET, 12.0);
    let crate_at = |w: &mut World, at: DVec3| {
        w.spawn((
            Transform::from_translation(at),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.5, 1.0, 0.5],
                },
                StandardMaterial::color(0.5, 0.5, 0.5),
            ),
        ))
        .id()
    };
    let near = crate_at(w, DVec3::new(0.0, 0.5, 0.0));
    // 20 000 crates 1-2 km away.
    let mut far = Vec::new();
    for i in 0..20_000 {
        let (x, z) = ((i % 200) as f64, (i / 200) as f64);
        far.push(crate_at(w, DVec3::new(1000.0 + 5.0 * x, 0.5, 5.0 * z)));
    }
    app.update_n(6);
    if app.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("skipping: no GPU");
        return;
    }
    software_walk(&app);
    let diag = |app: &App, name: &str| {
        app.world
            .resource::<Diagnostics>()
            .get(name)
            .unwrap_or(-1.0)
    };
    assert_eq!(
        diag(&app, "render.gi.instances"),
        7.0,
        "the room and one crate"
    );

    // A far crate walks: no gather.
    let mut gathers = 0.0;
    let mut slowest: f64 = 0.0;
    for step in 0..10 {
        app.world
            .get_mut::<Transform>(far[step * 997])
            .expect("crate")
            .translation
            .y += 0.1;
        app.update();
        gathers += diag(&app, "render.gi.gathered");
        slowest = slowest.max(diag(&app, "render.gi.extract_ms"));
    }
    eprintln!("far crates moving: {gathers} gathers, slowest extract {slowest:.2} ms");
    assert_eq!(
        gathers, 0.0,
        "a far crate's move gathered the instances again"
    );

    // The near crate moves: its instance is updated, still 7, and only it is read.
    app.world
        .get_mut::<Transform>(near)
        .expect("crate")
        .translation
        .x = 1.0;
    app.update();
    assert_eq!(diag(&app, "render.gi.gathered"), 1.0);
    assert_eq!(diag(&app, "render.gi.full_gather"), 0.0);
    assert_eq!(diag(&app, "render.gi.instances"), 7.0);

    // And goes: 6 left.
    app.world.despawn(near);
    app.update();
    assert_eq!(
        diag(&app, "render.gi.instances"),
        6.0,
        "the removed crate is still in the rays"
    );
}

/// A lid over the roof's opening slides aside while the scene runs: on the software walk only
/// its instance is updated (the instance hierarchy refit, nothing read again), and the room
/// lights up as much as a room whose lid lay aside from the start. (On the frame's ray scene:
/// tests/ray_scene.rs, `a_lid_that_slides_or_leaves_lets_the_sun_in`.)
#[test]
fn a_lid_slid_aside_lets_the_sun_in_like_one_that_was_never_on() {
    let lid_over = DVec3::new(0.0, HEIGHT + THICK * 1.5, -0.5);
    let lid_aside = DVec3::new(2.2, HEIGHT + THICK * 1.5, -0.5);
    let scene = |lid_at: DVec3| {
        let mut app = app_rays(false);
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.8, Some((1.4, -0.5)));
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.05, -1.0, -0.1));
        camera(w, EYE, TARGET, 12.0);
        let lid = w
            .spawn((
                Transform::from_translation(lid_at),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [1.8, THICK as f32, 2.0],
                    },
                    StandardMaterial::color(0.7, 0.7, 0.7).with_roughness(0.9),
                ),
            ))
            .id();
        (app, lid)
    };
    let (mut slid, lid) = scene(lid_over);
    slid.update_n(16);
    if slid.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("skipping: no GPU");
        return;
    }
    software_walk(&slid);
    let (closed, _) = scene(lid_over);
    let closed = shoot(closed, 16, "lid_closed_sw.png", UPPER).expect("GPU");
    // Slide it aside over a few frames.
    let mut full_gathers = 0.0;
    for step in 1..=4 {
        slid.world
            .get_mut::<Transform>(lid)
            .expect("lid")
            .translation = lid_over.lerp(lid_aside, step as f64 / 4.0);
        slid.update();
        full_gathers += slid
            .world
            .resource::<Diagnostics>()
            .get("render.gi.full_gather")
            .unwrap_or(-1.0);
    }
    assert_eq!(
        full_gathers, 0.0,
        "sliding the lid read every instance again"
    );
    let slid = shoot(slid, 16, "lid_slid_sw.png", UPPER).expect("GPU");
    let (open, _) = scene(lid_aside);
    let open = shoot(open, 20, "lid_open_sw.png", UPPER).expect("GPU");
    assert!(
        open > closed * 1.3 + 3.0,
        "the opening should light the room: lid on {closed:.1}, never on {open:.1}"
    );
    assert!(
        (slid - open).abs() < (open - closed) * 0.15 + 1.0,
        "lid slid aside {slid:.1}, never on {open:.1}, on {closed:.1}"
    );
}

/// A closed sphere of 66k triangles around the camera (inside the probe grid, 8 m high around
/// it).
fn large_sphere(w: &mut World) {
    w.spawn((
        Transform::from_translation(DVec3::new(0.0, 1.5, 0.0)),
        MeshRenderer::new(
            Shape::Sphere {
                radius: 3.0,
                segments: 256,
            },
            StandardMaterial {
                double_sided: true,
                ..StandardMaterial::color(0.7, 0.7, 0.7).with_roughness(0.9)
            },
        ),
    ));
}

/// On the software walk a mesh too large to build on the render thread builds on a worker, and
/// the rays see it once it's done: a closed sphere of 66k triangles around the camera keeps most
/// of the noon sky out.
#[test]
fn a_large_mesh_builds_on_a_worker_and_then_blocks_the_sky() {
    let scene = |gi: bool| {
        let mut app = app(gi);
        app.world.resource_mut::<RenderSettings>().gi_hardware_rays = false;
        let w = &mut app.world;
        large_sphere(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
        camera(w, EYE, TARGET, 12.0);
        app
    };
    let mut app = scene(true);
    app.update();
    if app.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("skipping: no GPU");
        return;
    }
    let diag = |app: &App, name: &str| {
        app.world
            .resource::<Diagnostics>()
            .get(name)
            .unwrap_or(-1.0)
    };
    let building = diag(&app, "render.gi.building");
    let mut seen_after = None;
    for frame in 1..200 {
        if diag(&app, "render.gi.instances") == 1.0 {
            seen_after = Some(frame);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.update();
    }
    eprintln!("building at first: {building}, in the rays after {seen_after:?} frames");
    assert_eq!(building, 1.0, "the sphere builds on a worker");
    assert!(seen_after.is_some(), "the sphere never reached the rays");
    assert_eq!(diag(&app, "render.gi.building"), 0.0);
    let on = shoot(app, 12, "large_sphere.png", UPPER).expect("GPU");
    let off = shoot(scene(false), 6, "large_sphere_off.png", UPPER).expect("GPU");
    // Without the probes the inside sees the sky through the guess.
    assert!(
        on < off * 0.7,
        "inside the sphere: {on:.1}, {off:.1} without probes"
    );
}

/// A [`WorldShift`](engine_world::WorldShift) (a floating-origin move, or a jump that
/// re-anchors the world) moves every root transform, so every mesh entity's change ticks move.
/// The software walk's gather moves its cached boxes with the shift instead of reading them all
/// again: only an entity that also moved on its own is refreshed. Transforms written without a
/// change aren't refreshed either. After the shift the closed room still keeps the noon sky
/// out, as before it. Run for a plain move and for one that also turns the world (re-homing on a
/// planet). (The frame's ray scene: tests/ray_scene.rs, `a_world_shift_moves_the_scene_along`.)
#[test]
fn a_world_shift_moves_the_gather_without_reading_every_entity() {
    // Whole meters and a quarter turn: the walls stay on whole meters, between the probes.
    let turn = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2);
    let shifts = [
        (
            "move",
            engine_world::WorldShift::translate(DVec3::new(3000.0, 0.0, -1700.0)),
        ),
        (
            "turn",
            engine_world::WorldShift {
                rotation: turn,
                ..engine_world::WorldShift::translate(DVec3::new(-850.0, 0.0, 420.0))
            },
        ),
    ];
    for (name, shift) in shifts {
        let mut app = app_rays(false);
        app.add_message::<engine_world::WorldShift>();
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, None);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
        camera(w, EYE, TARGET, 12.0);
        let crate_at = |w: &mut World, at: DVec3| {
            w.spawn((
                Transform::from_translation(at),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [0.5, 1.0, 0.5],
                    },
                    StandardMaterial::color(0.5, 0.5, 0.5),
                ),
            ))
            .id()
        };
        // 2000 crates 1-2 km away, and one that also moves on the shift's frame.
        let far: Vec<Entity> = (0..2000)
            .map(|i| {
                let (x, z) = ((i % 50) as f64, (i / 50) as f64);
                crate_at(w, DVec3::new(1000.0 + 20.0 * x, 0.5, 20.0 * z))
            })
            .collect();
        app.update_n(16);
        if app.world.get_resource::<RenderDisabled>().is_some() {
            eprintln!("skipping: no GPU");
            return;
        }
        software_walk(&app);
        let diag = |app: &App, name: &str| {
            app.world
                .resource::<Diagnostics>()
                .get(name)
                .unwrap_or(-1.0)
        };
        let instances = diag(&app, "render.gi.instances");
        let before = brightness(&mut app, &format!("shift_{name}_before_sw.png"), UPPER);

        // Transforms written without changing (as some systems do every frame): nothing to
        // refresh either.
        for &e in &far {
            app.world
                .get_mut::<GlobalTransform>(e)
                .expect("crate")
                .set_changed();
        }
        app.update();
        assert_eq!(
            (
                diag(&app, "render.gi.unchanged"),
                diag(&app, "render.gi.changed")
            ),
            (2000.0, 0.0),
            "{name}: transforms written unchanged"
        );

        // The shift, as `engine_world` applies it: every root transform moves.
        let mut roots = app.world.query::<&mut Transform>();
        for mut t in roots.iter_mut(&mut app.world) {
            *t = shift.transform(&t);
        }
        app.world
            .get_mut::<Transform>(far[7])
            .expect("crate")
            .translation
            .y += 1.0;
        app.world.write_message(shift);
        app.update();
        let (shifted, changed) = (
            diag(&app, "render.gi.shifted"),
            diag(&app, "render.gi.changed"),
        );
        eprintln!(
            "{name}: shifted {shifted}, changed {changed}, extract {:.2} ms",
            diag(&app, "render.gi.extract_ms")
        );
        assert!(
            shifted >= 2000.0,
            "{name}: {shifted} mesh entities taken as moved by the shift"
        );
        assert_eq!(changed, 1.0, "{name}: only the crate that moved itself");
        assert_eq!(diag(&app, "render.gi.full_gather"), 1.0);
        assert_eq!(diag(&app, "render.gi.instances"), instances, "{name}");

        // The probes start over after the jump; light that came in through the first frames'
        // guesses bounces out over a few dozen frames (as after any jump).
        app.update_n(60);
        // The shift's frame and those after it went through on the software walk.
        software_walk(&app);
        assert_eq!(diag(&app, "render.gi.instances"), instances, "{name}");
        let after = brightness(&mut app, &format!("shift_{name}_after_sw.png"), UPPER);
        eprintln!("{name}: the room {before:.1} before the shift, {after:.1} after");
        assert!(
            (after - before).abs() <= before * 0.15 + 2.0,
            "{name}: the room {before:.1} before the shift, {after:.1} after"
        );
    }
}

/// Walking with a budget smaller than one plane of probes never starts every probe over: the
/// probes that scroll in wait in a queue, cleared so they light nothing, while those already
/// lit keep lighting. A closed room stays as dark as when standing still (it used to flash to
/// the sky guess with every step, then relight in rows: playtests 2 and 3).
#[test]
fn walking_with_a_small_budget_never_relights_the_room_in_rows() {
    const STEP: f64 = 0.5;
    const STEPS: usize = 4;
    let scene = |eye: DVec3| {
        let mut app = app(true);
        // One plane across x is 8 x 16 = 128 probes.
        app.world
            .resource_mut::<RenderSettings>()
            .gi_probes_per_frame = 64;
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, None);
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
        camera(w, eye, eye + (TARGET - EYE), 12.0);
        app
    };
    let diag = |app: &App, name: &str| {
        app.world
            .resource::<Diagnostics>()
            .get(&format!("render.gi.{name}"))
            .unwrap_or(-1.0)
    };
    let end = EYE + DVec3::X * STEP * STEPS as f64;
    let mut walk = scene(EYE);
    // 2048 probes at 64 a frame, then a few turns of history.
    walk.update_n(90);
    if walk.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("skipping: no GPU");
        return;
    }
    assert_eq!(diag(&walk, "pending"), 0.0, "the first lighting drained");
    let resets = diag(&walk, "resets");
    let before = brightness(&mut walk, "walk_before.png", UPPER);
    let mut scrolled = 0.0;
    let mut cleared = 0.0;
    for i in 1..=STEPS {
        let eye = EYE + DVec3::X * STEP * i as f64;
        let mut q = walk.world.query_filtered::<&mut Transform, With<Camera>>();
        for mut t in q.iter_mut(&mut walk.world) {
            *t = Transform::from_translation(eye).looking_at(eye + (TARGET - EYE), Vec3::Y);
        }
        walk.update();
        scrolled += diag(&walk, "scrolled_in");
        cleared += diag(&walk, "cleared");
    }
    let walking = brightness(&mut walk, "walk_walking.png", UPPER);
    let pending = diag(&walk, "pending");
    assert_eq!(
        diag(&walk, "resets"),
        resets,
        "a walk started every probe over"
    );
    walk.update_n(8);
    assert_eq!(
        diag(&walk, "pending"),
        0.0,
        "the queue drains standing still"
    );
    let still = shoot(scene(end), 90, "walk_still.png", UPPER).expect("GPU");
    eprintln!(
        "closed room: {before:.1} before, {walking:.1} walking, {still:.1} standing there; \
         scrolled in {scrolled}, cleared {cleared}, pending after the walk {pending}"
    );
    assert_eq!(scrolled, 2.0 * 128.0, "two steps of one plane each");
    assert!(cleared > 0.0, "some waited for a trace");
    assert!(
        (walking - still).abs() < still * 0.25 + 3.0,
        "walking {walking:.1}, standing there {still:.1}"
    );
}

/// [`app`] with probe GI on and its rays on the GPU's ray-tracing hardware, through the frame's
/// ray scene, or walking the probes' own scene in software (`RenderSettings::gi_hardware_rays`;
/// the hardware needs a device that can hold the frame's ray scene).
fn app_rays(hardware: bool) -> App {
    let mut app = app(true);
    app.world.resource_mut::<RenderSettings>().gi_hardware_rays = hardware;
    app
}

/// Two pictures of one scene are this far apart (of 255) where only the output's dither
/// differs: post.wgsl's dither moves each pixel a level either way, seeded by the clock, so two
/// runs of the same path are as far apart.
const DITHER: u8 = 2;
/// How far apart two pictures of one scene may be where nothing should show (the share of
/// pixels apart by more than the dither, the most any is, and the mean): the limits
/// tests/ray_scene.rs holds the frame's ray scene's pictures to against the software walk's. A
/// wrong face, side or transform moves whole regions by tens of levels.
const APART_SHARE: f32 = 0.005;
const APART_MOST: u8 = 32;
const APART_MEAN: f32 = 1.0;

/// Frames between two builds of the frame's ray scene's still structure at most
/// (`ray_scene/tlas.rs`, `STILL_EVERY`).
const STILL_EVERY: usize = 4;
/// Probes a frame for frames that only wait (most of a frame's time on a software GPU is the
/// probes' rays).
const FEW_PROBES: u32 = 16;

/// On the frame's ray scene a scene starts empty (a frame with no mesh near traces nothing), and
/// a large mesh is in the rays within `STILL_EVERY` frames of showing up: the GPU builds its
/// structure (the probes gather nothing, so no worker of theirs builds anything), compacts it
/// once it has served a while (`render.ray.compacted`), builds the fence that orders the next
/// top-level build after the compaction's copy (`render.ray.fences`), and loses nothing; the
/// rays see it: the sphere keeps most of the noon sky out. (The software walk's worker build is
/// `a_large_mesh_builds_on_a_worker_and_then_blocks_the_sky`.)
#[test]
fn on_ray_tracing_hardware_a_large_mesh_is_in_the_rays_at_once() {
    let mut app = app_rays(true);
    {
        let w = &mut app.world;
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
        camera(w, EYE, TARGET, 12.0);
    }
    app.update_n(2);
    if app.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("skipping: no GPU");
        return;
    }
    let diag = |app: &App, name: &str| {
        app.world
            .resource::<Diagnostics>()
            .get(name)
            .unwrap_or(-1.0)
    };
    if !on_hardware(&app) {
        eprintln!("skipping: the GPU cannot hold the frame's ray scene");
        return;
    }
    // In the rays: in one of the structures as last built.
    let built = |app: &App| {
        diag(app, "render.ray.still_instances") + diag(app, "render.ray.moving_instances")
    };
    assert_eq!(built(&app), 0.0, "nothing near the camera");
    let (compacted, fences) = (
        diag(&app, "render.ray.compacted"),
        diag(&app, "render.ray.fences"),
    );
    large_sphere(&mut app.world);
    let mut seen_after = None;
    for frame in 1..=STILL_EVERY {
        app.update();
        if built(&app) == 1.0 {
            seen_after = Some(frame);
            break;
        }
    }
    eprintln!("the sphere is in the rays after {seen_after:?} frames");
    assert!(
        seen_after.is_some(),
        "the sphere is not in the rays {STILL_EVERY} frames after it showed up"
    );
    // The probes gather nothing on the frame's ray scene: no instance of theirs, and no
    // hierarchy of the sphere built on a worker for the software walk.
    assert_eq!(
        (
            diag(&app, "render.gi.instances"),
            diag(&app, "render.gi.meshes")
        ),
        (0.0, 0.0),
        "the probes gathered the sphere into a scene of their own"
    );
    // A structure is compacted once it has served a while (`COMPACT_AFTER_FRAMES` in
    // ray_scene/blas.rs, 120): frames of few probes until it is.
    app.world
        .resource_mut::<RenderSettings>()
        .gi_probes_per_frame = FEW_PROBES;
    let mut compacted_after = None;
    for frame in 1..400 {
        app.update();
        if diag(&app, "render.ray.compacted") > compacted {
            compacted_after = Some(frame);
            break;
        }
    }
    eprintln!("compacted after {compacted_after:?} more frames");
    assert!(
        compacted_after.is_some(),
        "the sphere's structure was never compacted"
    );
    // The frames after the swap (the still structure's next build, within `STILL_EVERY` frames,
    // its top-level build ordered after the copy by the fence, as nothing else is built) went
    // through with nothing lost, the sphere still in the rays.
    app.world
        .resource_mut::<RenderSettings>()
        .gi_probes_per_frame = 16 * 8 * 16;
    app.update_n(STILL_EVERY);
    assert!(on_hardware(&app));
    assert_eq!(built(&app), 1.0, "the compacted sphere is in the rays");
    let fenced = diag(&app, "render.ray.fences");
    eprintln!("fences built: {fenced}, {fences} before the sphere");
    assert!(fenced > fences, "the fence built for the swap");
    let on = shoot(app, 12, "rt_large_sphere.png", UPPER).expect("GPU");
    let off = {
        let mut app = crate::app(false);
        let w = &mut app.world;
        large_sphere(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.4));
        camera(w, EYE, TARGET, 12.0);
        shoot(app, 6, "rt_large_sphere_off.png", UPPER).expect("GPU")
    };
    assert!(
        on < off * 0.7,
        "inside the sphere: {on:.1}, {off:.1} without probes"
    );
}

/// What the probes' update did in a frame of the scene as it stands, as
/// `render.gi.probes_counted`, `probes_traced` and `probes_awake` read it back: the probes it
/// was given, those that traced, those awake after. A count is read back frames after it was
/// taken, sooner or later with the machine's speed, so four pictures are taken first: each
/// waits for the GPU, and by the fourth the count read is one taken since the first.
fn probe_counts(app: &mut App) -> [f64; 3] {
    let dir = std::env::temp_dir().join("engine-probe-gi");
    let _ = std::fs::create_dir_all(&dir);
    for _ in 0..4 {
        capture_now(&mut app.world, dir.join("probe_count.png")).expect("screenshot");
    }
    let d = app.world.resource::<Diagnostics>();
    ["counted", "traced", "awake"].map(|n| {
        d.get(&format!("render.gi.probes_{n}"))
            .filter(|v| *v >= 0.0)
            .expect("the probes are counted")
    })
}

/// `trial_cut_more::RAY_PROBES` (step 6 of the ray-traced lighting round): on the frame's ray
/// scene a frame traces four times the probes, so a change of light reaches them in a
/// quarter of the frames. The lid of [`a_lid_slid_aside_lets_the_sun_in_like_one_that_was_never_on`]
/// slides off the roof's opening, and the far wall and the ceiling, lit only by the probes,
/// are timed to 63% of the way to the light they settle at: with an eighth of the grid
/// traced a frame and hysteresis 0.9, each probe is traced every eighth frame and the light
/// takes about 9.5 of its traces; with the switch, every other frame. With the lid on, the
/// switch changes nothing in the room over 16 frames (the probes stuck in the lid sleep then,
/// and one that blended in rays nobody traced for it lit the ceiling, 21 Nov).
#[test]
fn a_change_of_light_reaches_the_probes_four_times_sooner() {
    use engine_render::settings::trial_cut_more::RAY_PROBES;
    const GRID: u32 = 16 * 8 * 16;
    let lid_over = DVec3::new(0.0, HEIGHT + THICK * 1.5, -0.5);
    let lid_aside = DVec3::new(2.2, HEIGHT + THICK * 1.5, -0.5);
    let mut app = app_rays(true);
    let lid = {
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.8, Some((1.4, -0.5)));
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.05, -1.0, -0.1));
        camera(w, EYE, TARGET, 12.0);
        w.spawn((
            Transform::from_translation(lid_aside),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [1.8, THICK as f32, 2.0],
                },
                StandardMaterial::color(0.7, 0.7, 0.7).with_roughness(0.9),
            ),
        ))
        .id()
    };
    let place = |app: &mut App, at: DVec3| {
        app.world
            .get_mut::<Transform>(lid)
            .expect("lid")
            .translation = at;
    };
    // Settled: every probe traced each frame, keeping a quarter of its light. The light
    // bouncing in the closed room settles slowly: keeping half, 24 frames left a tenth of the
    // open room's light in it.
    let settle = |app: &mut App| {
        {
            let mut s = app.world.resource_mut::<RenderSettings>();
            s.gi_probes_per_frame = GRID;
            s.gi_hysteresis = 0.25;
            s.trial_cuts_more &= !RAY_PROBES;
        }
        app.update_n(48);
    };
    settle(&mut app);
    if app.world.get_resource::<RenderDisabled>().is_some() {
        eprintln!("skipping: no GPU");
        return;
    }
    if !on_hardware(&app) {
        eprintln!("skipping: the GPU cannot hold the frame's ray scene");
        return;
    }
    let open = brightness(&mut app, "sooner_open.png", UPPER);
    let diag = |app: &App, name: &str| {
        app.world
            .resource::<Diagnostics>()
            .get(name)
            .unwrap_or(-1.0)
    };
    let mut frames = [0u32; 2];
    let mut closed_at = [(0.0f32, 0.0f32); 2];
    for (i, raised) in [false, true].into_iter().enumerate() {
        place(&mut app, lid_over);
        settle(&mut app);
        {
            let mut s = app.world.resource_mut::<RenderSettings>();
            s.gi_probes_per_frame = GRID / 8;
            s.gi_hysteresis = 0.9;
            if raised {
                s.trial_cuts_more |= RAY_PROBES;
            }
        }
        app.update_n(8);
        // The closed room over 16 frames (each capture is one): a probe asleep at the raised
        // rate traces one of them.
        let (mut closed, mut brightest) = (0.0, 0.0f32);
        for _ in 0..16 {
            let now = brightness(&mut app, &format!("sooner_closed_{i}.png"), UPPER);
            closed += now / 16.0;
            brightest = brightest.max(now);
        }
        closed_at[i] = (closed, brightest);
        let per_frame = if raised { GRID / 2 } else { GRID / 8 };
        assert_eq!(diag(&app, "render.gi.probes_updated"), per_frame as f64);
        assert_eq!(diag(&app, "render.gi.probes_raised"), raised as u8 as f64);
        assert_eq!(diag(&app, "render.gi.probes_budget_cut"), 0.0);
        assert!(
            open > closed * 1.3 + 3.0,
            "the opening should light the room: lid on {closed:.1}, aside {open:.1}"
        );
        // The lid slides aside (the frame of the update is the first with it there).
        place(&mut app, lid_aside);
        app.update();
        let goal = closed + 0.63 * (open - closed);
        let mut n = 1;
        loop {
            let now = brightness(&mut app, &format!("sooner_{i}.png"), UPPER);
            n += 1;
            if now >= goal {
                break;
            }
            assert!(
                n < 200,
                "switch {raised}: the light never arrived: {now:.1} of {closed:.1} to {open:.1}"
            );
        }
        on_hardware(&app);
        eprintln!("switch {raised}: 63% of {closed:.1} to {open:.1} in {n} frames");
        frames[i] = n;
    }
    let [(off, off_most), (on, on_most)] = closed_at;
    assert!(
        (on - off).abs() <= off * 0.05 + 1.0 && on_most <= off_most * 1.05 + 1.0,
        "the switch changed the closed room: {off:.1} (at most {off_most:.1}) without it, \
         {on:.1} (at most {on_most:.1}) with it"
    );
    assert!(
        frames[0] >= 3 * frames[1],
        "four times the probes a frame: {} frames without the switch, {} with it",
        frames[0],
        frames[1]
    );
}

/// `trial_cut_more::RAY_PROBES`: on the frame's ray scene a probe whose rays mostly meet the
/// inside of something sleeps, as one with nothing near does: it traces one turn in eight.
/// Under open ground (a single-sided plane 0.3 m down) the grid's three lowest layers, 768
/// probes, see its back and light nothing. They are awake without the switch and asleep with
/// it, and the picture stays the same. The software walk keeps them awake.
#[test]
fn probes_inside_the_ground_sleep() {
    use engine_render::settings::trial_cut_more::RAY_PROBES;
    const GRID: f64 = (16 * 8 * 16) as f64;
    const UNDER: f64 = (3 * 16 * 16) as f64;
    // The scene with `bits` on, some frames in: what the update counted, and the picture.
    // `None` where the path asked for can't run here.
    let run = |hardware: bool, bits: u32, name: &str| -> Option<([f64; 3], image::RgbImage)> {
        let mut app = app_rays(hardware);
        app.world.resource_mut::<RenderSettings>().trial_cuts_more |= bits;
        {
            let w = &mut app.world;
            ground(w);
            slab(
                w,
                DVec3::new(1.0, 0.5, -2.0),
                DVec3::new(2.0, 1.0, 2.0),
                0.6,
            );
            sun(w, 110_000.0, DVec3::new(0.3, -1.0, -0.2));
            camera(w, EYE, DVec3::new(0.5, 0.0, -2.0), 13.0);
        }
        app.update_n(10);
        if let Some(d) = app.world.get_resource::<RenderDisabled>() {
            eprintln!("skipping: no GPU ({})", d.0);
            return None;
        }
        if on_hardware(&app) != hardware {
            eprintln!("skipping {name}: the GPU cannot hold the frame's ray scene");
            return None;
        }
        let diag = |app: &App, n: &str| app.world.resource::<Diagnostics>().get(n).unwrap_or(-1.0);
        let counts = probe_counts(&mut app);
        let raised = hardware && bits & RAY_PROBES != 0;
        assert_eq!(
            diag(&app, "render.gi.probes_raised"),
            raised as u8 as f64,
            "{name}"
        );
        assert_eq!(
            diag(&app, "render.gi.ray_world"),
            hardware as u8 as f64,
            "{name}"
        );
        assert_eq!(counts[0], GRID, "{name}: every probe each frame");
        eprintln!(
            "{name}: given {}, traced {}, awake {}",
            counts[0], counts[1], counts[2]
        );
        let dir = std::env::temp_dir().join("engine-probe-gi");
        let path = dir.join(name);
        capture_now(&mut app.world, &path).expect("screenshot");
        if let Ok(out) = std::env::var("ENGINE_SHOTS") {
            let _ = std::fs::copy(&path, std::path::Path::new(&out).join(name));
        }
        Some((counts, image::open(&path).expect("read the shot").to_rgb8()))
    };
    let apart = |a: &image::RgbImage, b: &image::RgbImage| {
        let (mut over, mut most, mut sum) = (0u32, 0u8, 0u64);
        for (p, q) in a.pixels().zip(b.pixels()) {
            let d = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0);
            over += (d > DITHER) as u32;
            most = most.max(d);
            sum += d as u64;
        }
        (
            over as f32 / (W * H) as f32,
            most,
            sum as f32 / (W * H) as f32,
        )
    };
    // The software walk: the switch changes nothing.
    let Some((sw_off, _)) = run(false, 0, "stuck_sw_off.png") else {
        return;
    };
    let (sw_on, _) = run(false, RAY_PROBES, "stuck_sw_on.png").expect("GPU");
    assert!(
        sw_off[2] >= UNDER,
        "the probes under the ground are awake: {}",
        sw_off[2]
    );
    assert!(
        (sw_on[2] - sw_off[2]).abs() <= GRID * 0.02,
        "the software walk keeps its probes awake: {} without the switch, {} with it",
        sw_off[2],
        sw_on[2]
    );
    // On the frame's ray scene.
    let Some((off, before)) = run(true, 0, "stuck_ray_world_off.png") else {
        return;
    };
    let (on, after) = run(true, RAY_PROBES, "stuck_ray_world_on.png").expect("GPU");
    let asleep = off[2] - on[2];
    assert!(
        (UNDER * 0.8..=UNDER + 64.0).contains(&asleep),
        "the {UNDER} probes under the ground sleep: awake {} without the switch, {} with it",
        off[2],
        on[2]
    );
    assert!(
        on[2] >= 2.0 * 16.0 * 16.0,
        "the probes above the ground stay awake: {}",
        on[2]
    );
    let (share, most, mean) = apart(&before, &after);
    eprintln!("{share:.4} of the pixels apart, at most {most}, mean {mean:.2}");
    assert!(
        share <= APART_SHARE && most <= APART_MOST && mean <= APART_MEAN,
        "the sleeping probes changed the picture: {share:.4} apart, at most {most}, mean \
         {mean:.2}"
    );
}

/// A curtain of fair hair 18 cm wide hanging 20 cm (as tests/strands.rs has it).
fn hair_curtain() -> engine_render::StrandGroom {
    let points = 10u32;
    let mut g = engine_render::StrandGroom {
        points_per: points,
        ..Default::default()
    };
    let mut seed = 12345u32;
    let mut rand = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    for _ in 0..3000 {
        let x = (rand() + rand() - 1.0) * 0.09;
        let z = (rand() - 0.5) * 0.01;
        for j in 0..points {
            let t = j as f32 / (points - 1) as f32;
            g.points.push([x, 0.1 - 0.2 * t, z, 4e-5 * (1.0 - 0.6 * t)]);
        }
        g.roots.push([0.55, 0.42, 0.25, rand()]);
    }
    g
}

#[test]
fn hair_indoors_takes_the_probes_light_as_the_walls_do() {
    // The room lit through a small skylight, its volume open there: the guess lights all
    // within 4 m of the opening as if under the sky, the probes find the room far darker.
    // Hair in it, 60 cm before the eye, must follow the walls' light, not the guess (in a
    // cellar it shone cold white with the sky by the stair hole while the walls round it
    // took the candles' amber).
    let scene = |probes: bool| {
        let mut app = app(probes);
        let groom = app
            .world
            .resource_mut::<engine_assets::Assets<engine_render::StrandGroom>>()
            .add(hair_curtain());
        let w = &mut app.world;
        room(w, DVec3::ZERO, 0.7, 0.5, Some((0.6, 0.0)));
        ground(w);
        sun(w, 110_000.0, DVec3::new(0.3, -1.0, 0.4));
        w.spawn((
            Transform::from_xyz(0.0, HEIGHT * 0.5, 0.0),
            SkyLightVolume::new([HALF as f32, HEIGHT as f32 * 0.5 + 0.2, HALF as f32])
                .open(BoxFace::PosY)
                .with_opening([-0.3, -0.3], [0.3, 0.3]),
        ));
        w.spawn((
            Transform::from_xyz(0.0, 1.4, 1.8),
            engine_render::StrandInstance::new(groom),
        ));
        camera(
            w,
            DVec3::new(0.0, 1.4, 2.4),
            DVec3::new(0.0, 1.4, -3.0),
            12.0,
        );
        app
    };
    const HAIR: [f32; 4] = [0.47, 0.42, 0.53, 0.58];
    const WALL: [f32; 4] = [0.7, 0.3, 0.85, 0.6];
    let mut lit = Vec::new();
    for probes in [false, true] {
        let mut app = scene(probes);
        app.update_n(16);
        if app.world.get_resource::<RenderDisabled>().is_some() {
            eprintln!("skipping: no GPU");
            return;
        }
        let name = if probes { "hair_probes" } else { "hair_guess" };
        let hair = brightness(&mut app, &format!("{name}.png"), HAIR);
        let wall = brightness(&mut app, &format!("{name}_wall.png"), WALL);
        eprintln!("{name}: hair {hair:.1}, wall {wall:.1}");
        lit.push((hair, wall));
    }
    let (hair, wall) = (lit[1].0 / lit[0].0, lit[1].1 / lit[0].1);
    eprintln!("with the probes: hair x{hair:.2}, wall x{wall:.2}");
    assert!(
        wall < 0.7,
        "the probes should find the walls darker than the guess: x{wall:.2}"
    );
    // (Not to the same factor: the hair hangs in the room's air, nearer its back, and takes
    // no reflection of the sky off a smooth face. Taking the guess, it kept x1.)
    assert!(
        hair < 0.6 && (hair / wall).ln().abs() < 2f32.ln(),
        "the hair should follow the walls' light: x{hair:.2} against x{wall:.2}"
    );
}
