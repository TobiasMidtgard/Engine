//! The hangar apron the craft stands on (the ground around it is [`crate::ground`]): painted
//! guide lines under a late afternoon sun, and a camera that orbits the craft and frames it whatever its size (a
//! 1 m missile or a 120 m launcher).

use engine::prelude::*;

use crate::editor::Editor;

/// Where the camera sits around the craft.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    /// Around the craft, radians (0 = looking at its left side from −X... see `dir`).
    pub yaw: f32,
    /// Above the horizon, radians.
    pub pitch: f32,
    /// Distance as a multiple of the craft's framing distance.
    pub zoom: f32,
    /// Vertical field of view, degrees.
    pub fov_deg: f32,
    /// Pan offset from the craft's centre (world), metres.
    pub pan: Vec3,
    /// A fixed distance from the aim point, metres (0 frames the craft, times `zoom`).
    pub reach: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: 0.75,
            pitch: 0.2,
            zoom: 1.0,
            fov_deg: 30.0,
            pan: Vec3::ZERO,
            reach: 0.0,
        }
    }
}

/// The ground's surface tiles.
#[derive(Component)]
pub struct Apron;

pub fn setup(
    mut commands: Commands,
    mut settings: ResMut<RenderSettings>,
    atmosphere: Option<ResMut<Atmosphere>>,
    fog: Option<ResMut<FogSettings>>,
) {
    if let Some(mut atmosphere) = atmosphere {
        // The farmland and woods of the country round the field, seen from high up.
        let c = StandardMaterial::hex(0x56603f).base_color;
        atmosphere.ground_color = [c[0], c[1], c[2]];
    }
    // A clear day: the default ground haze (10 km, thinning in 35 m) hid the country beyond
    // the field; this sees about 80 km along the ground and thins over the first 100 m up
    // (a slower falloff greys the whole sky near the horizon).
    if let Some(mut fog) = fog {
        fog.density = 0.00005;
        fog.height_falloff = 0.008;
    }
    settings.shadow_distance = 160.0;
    settings.ao_radius = 0.35;
    settings.vignette = 0.2;
    settings.sharpness = 0.2;
    settings.tonemapper = Tonemapper::Neutral;
    let mut camera = Camera::perspective(30.0);
    if let Projection::Perspective { near, .. } = &mut camera.projection {
        *near = 0.05;
    }
    // `--dusk`: the sun just under the horizon, the sky's afterglow lighting the apron and
    // the camera exposed for it (about EV 4), so anything glowing shows as it would.
    let dusk = std::env::args().any(|a| a == "--dusk");
    if dusk {
        camera = camera.with_exposure(Exposure::Manual { ev100: 4.0 });
    }
    commands.spawn((
        Name::new("camera"),
        camera,
        Orbit::default(),
        Transform::from_xyz(12.0, 4.0, 12.0),
    ));
    // Late-afternoon sun from the camera's left, high enough to model every curve.
    commands.spawn((
        Name::new("sun"),
        if dusk {
            DirectionalLight {
                color: [1.0, 0.52, 0.28],
                illuminance: 220.0,
                cast_shadows: true,
                angular_size_deg: 0.53,
            }
        } else {
            DirectionalLight {
                color: [1.0, 0.95, 0.88],
                illuminance: 95_000.0,
                cast_shadows: true,
                angular_size_deg: 0.53,
            }
        },
        Transform::default().looking_at(
            if dusk {
                DVec3::new(-0.55, -0.03, -0.83)
            } else {
                DVec3::new(-0.45, -0.55, -0.7)
            },
            Vec3::Y,
        ),
    ));
    // Painted guide lines: a yellow cross and a ring under the craft.
    // Yellow on black, as airfields paint lines on pale concrete so they read.
    let paint = StandardMaterial::hex(0xd9a520).with_roughness(0.7);
    let border = StandardMaterial::hex(0x151515).with_roughness(0.8);
    for (size, at, mat) in [
        ([0.25, 0.01, 60.0], Vec3::new(0.0, 0.0047, 0.0), paint),
        ([60.0, 0.01, 0.25], Vec3::new(0.0, 0.0047, 0.0), paint),
        ([0.5, 0.01, 60.3], Vec3::new(0.0, 0.0038, 0.0), border),
        ([60.3, 0.01, 0.5], Vec3::new(0.0, 0.0038, 0.0), border),
    ] {
        let mut r = MeshRenderer::new(Shape::Cuboid { size }, mat);
        r.cast_shadows = false;
        commands.spawn((
            Name::new("guide line"),
            Transform::from_translation(at.as_dvec3()),
            r,
        ));
    }
}

/// The camera's direction for an orbit (from the craft toward the camera).
pub fn orbit_dir(o: &Orbit) -> Vec3 {
    Vec3::new(
        o.yaw.sin() * o.pitch.cos(),
        o.pitch.sin(),
        o.yaw.cos() * o.pitch.cos(),
    )
}

/// Places the camera from its [`Orbit`] around the craft's bounds; in the window,
/// left-drag turns, right-drag pans and scroll zooms.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn orbit_camera(
    config: Res<EngineConfig>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<Mouse>,
    ui: Option<Res<engine_ui::input::UiInputState>>,
    editor: Res<Editor>,
    window: Res<engine::core::window::Window>,
    flight: Res<crate::flight::Flight>,
    bodies: Query<&Transform, Without<Orbit>>,
    mut cams: Query<(&mut Transform, &mut Orbit, &mut Camera)>,
    build: Option<Res<crate::cam::BuildCam>>,
    mut dragging: Local<(bool, bool)>,
) {
    // A test flight's camera is `flight_cam`'s; the editor's own camera holds the view while
    // building in the window.
    if flight.active() || build.is_some_and(|b| b.on) {
        return;
    }
    let over_ui = ui.is_some_and(|u| u.hit.is_some());
    if mouse.just_pressed(MouseButton::Left) {
        dragging.0 = !over_ui;
    }
    if mouse.just_pressed(MouseButton::Right) {
        dragging.1 = !over_ui;
    }
    if !mouse.pressed(MouseButton::Left) {
        dragging.0 = false;
    }
    if !mouse.pressed(MouseButton::Right) {
        dragging.1 = false;
    }
    // A test flight's camera rides along with the body.
    let follow = flight
        .body
        .and_then(|b| bodies.get(b).ok())
        .map_or(Vec3::ZERO, |t| flight.follow(t.translation));
    let (lo, hi) = editor.world_bounds();
    let (lo, hi) = (lo + follow, hi + follow);
    let center = (lo + hi) * 0.5;
    let aspect = window.width.max(1) as f32 / window.height.max(1) as f32;
    for (mut t, mut orbit, mut camera) in &mut cams {
        let fov = orbit.fov_deg.to_radians();
        // The distance that fits the bounds' eight corners in the view, with a margin.
        let fit = {
            let dir = orbit_dir(&orbit);
            let right = Vec3::Y.cross(dir).normalize_or(Vec3::X);
            let up = dir.cross(right);
            let (tv, th) = ((fov * 0.5).tan() * 0.86, (fov * 0.5).tan() * aspect * 0.86);
            let mut need = 0.5f32;
            for k in 0..8 {
                let c = Vec3::new(
                    if k & 1 == 0 { lo.x } else { hi.x },
                    if k & 2 == 0 { lo.y } else { hi.y },
                    if k & 4 == 0 { lo.z } else { hi.z },
                ) - center;
                let toward = c.dot(dir);
                need = need
                    .max(toward + c.dot(right).abs() / th)
                    .max(toward + c.dot(up).abs() / tv);
            }
            need
        };
        if !config.headless {
            if dragging.0 && !editor.shape.took_press {
                orbit.yaw -= motion.delta.x * 0.006;
                orbit.pitch = (orbit.pitch + motion.delta.y * 0.004).clamp(-0.2, 1.45);
            }
            if dragging.1 {
                let dir = orbit_dir(&orbit);
                let right = Vec3::Y.cross(dir).normalize_or(Vec3::X);
                let up = dir.cross(right);
                let k = fit * orbit.zoom * 0.0015;
                orbit.pan += (-right * motion.delta.x + up * motion.delta.y) * k;
            }
            if !over_ui && motion.scroll.y != 0.0 {
                orbit.zoom = (orbit.zoom * 0.9f32.powf(motion.scroll.y)).clamp(0.08, 4.0);
            }
        }
        let aim = center + orbit.pan;
        let dist = if orbit.reach > 0.0 {
            orbit.reach
        } else {
            fit * orbit.zoom
        };
        let mut eye = aim + orbit_dir(&orbit) * dist;
        eye.y = eye.y.max(aim.y.min(0.0) + 0.4);
        *t = Transform::from_translation(eye.as_dvec3()).looking_at(aim.as_dvec3(), Vec3::Y);
        if let Projection::Perspective { fov_y_deg, .. } = &mut camera.projection
            && (*fov_y_deg - orbit.fov_deg).abs() > 1e-4
        {
            *fov_y_deg = orbit.fov_deg;
        }
    }
}
