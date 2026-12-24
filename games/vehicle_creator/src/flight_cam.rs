//! The camera on a test flight: a chase view round the craft that never shakes.
//!
//! It is placed after physics and the space module have moved everything this frame
//! (PostUpdate, after [`engine_space::SpacePlaced`]) and aims at the craft where it is drawn:
//! between its last two physics steps, as its parts are, in world (f64) positions. The
//! hangar's camera followed the body's last physics step in f32 in Update, so the craft
//! jumped against the camera every frame the renderer drew between steps, and more the
//! higher and faster it flew.
//!
//! On the ground the view turns round world up; in space round the local up of the body the
//! craft falls round, so the horizon stays level all the way to orbit and at the Moon. Drag
//! with either mouse button to look round, scroll to come closer or go out (to thousands of
//! times the craft's size).

use engine::prelude::*;
use engine_space::SpaceState;

use crate::editor::Editor;
use crate::flight::Flight;
use crate::hangar::{Orbit, orbit_dir};
use crate::space_flight::SpaceFlight;

/// How far out the view may zoom, as a multiple of the craft's framing distance.
const MAX_ZOOM: f32 = 4_000.0;
const MIN_ZOOM: f32 = 0.15;

/// The camera's state on a flight (the look-round angles and zoom live in the hangar
/// camera's [`Orbit`], so the views shots ask for frame flights as they did).
#[derive(Resource, Debug, Default)]
pub struct FlightCam {
    /// Mouse drags started off the flight display.
    dragging: bool,
    /// The local up last frame (in space), to carry the view's turn over smoothly when the
    /// world re-anchors.
    up: Option<DVec3>,
}

/// Distance that frames the box `lo..hi` (centred on the aim) from direction `dir`.
fn fit(lo: Vec3, hi: Vec3, dir: Vec3, fov_deg: f32, aspect: f32) -> f32 {
    let center = (lo + hi) * 0.5;
    let fov = fov_deg.to_radians();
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
}

/// The box round what is left of a rocket after staging, in its body's axes: from its parts'
/// own places on the body (staging moves a piece's origin onto its centre of mass).
fn rocket_bounds(
    rocket: Option<&engine_vehicles::rocket::Rocket>,
    parts: &Query<(&Transform, Option<&TransformInterpolation>), Without<Orbit>>,
) -> Option<(Vec3, Vec3)> {
    let rocket = rocket?;
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &i in &rocket.parts {
        let (Some(Some(e)), Some(spec)) = (rocket.part_entities.get(i), rocket.design.parts.get(i))
        else {
            continue;
        };
        let Ok((t, _)) = parts.get(*e) else {
            continue;
        };
        let r = spec.radius_m.max(spec.top_radius_m).max(0.2);
        let half = Vec3::new(r, (spec.length_m * 0.5).max(0.2), r);
        // The part's half box, turned onto the body's axes.
        let m = Mat3::from_quat(t.rotation);
        let reach = m.x_axis.abs() * half.x + m.y_axis.abs() * half.y + m.z_axis.abs() * half.z;
        let c = t.translation.as_vec3();
        lo = lo.min(c - reach);
        hi = hi.max(c + reach);
    }
    (lo.x <= hi.x).then_some((lo, hi))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn follow(
    config: Res<EngineConfig>,
    flight: Res<Flight>,
    space_flight: Res<SpaceFlight>,
    space: Res<SpaceState>,
    editor: Res<Editor>,
    fixed: Res<FixedTime>,
    window: Res<engine::core::window::Window>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<Mouse>,
    ui: Option<Res<engine_ui::input::UiInputState>>,
    mut state: ResMut<FlightCam>,
    bodies: Query<(&Transform, Option<&TransformInterpolation>), Without<Orbit>>,
    rockets: Query<&engine_vehicles::rocket::Rocket>,
    mut cams: Query<(&mut Transform, &mut Orbit, &mut Camera)>,
) {
    let Some(body) = flight.body else {
        state.up = None;
        return;
    };
    let Ok((tf, interp)) = bodies.get(body) else {
        return;
    };
    // Where the craft is drawn this frame.
    let drawn = interp
        .and_then(|i| i.previous)
        .map_or(*tf, |p| p.lerp(tf, fixed.alpha()));
    // The editor's bounds of the craft, about the body's origin (the editor shows it at
    // `flight.start`), turned with the body.
    let (lo, hi) = rocket_bounds(rockets.get(body).ok(), &bodies).unwrap_or_else(|| {
        let (lo, hi) = editor.world_bounds();
        let start = flight.editor_at().as_vec3();
        (lo - start, hi - start)
    });
    let middle = drawn.translation + (drawn.rotation * ((lo + hi) * 0.5)).as_dvec3();
    // Up: world +Y on the test ground, the local vertical in space.
    let up = if space_flight.on() {
        space
            .anchor
            .map(|i| (middle - space.bodies[i].world_position).normalize_or(DVec3::Y))
            .unwrap_or(DVec3::Y)
    } else {
        DVec3::Y
    };
    state.up = Some(up);
    let over_ui = ui.is_some_and(|u| u.hit.is_some());
    if mouse.just_pressed(MouseButton::Left) || mouse.just_pressed(MouseButton::Right) {
        state.dragging = !over_ui;
    }
    if !mouse.pressed(MouseButton::Left) && !mouse.pressed(MouseButton::Right) {
        state.dragging = false;
    }
    let aspect = window.width.max(1) as f32 / window.height.max(1) as f32;
    for (mut t, mut orbit, mut camera) in &mut cams {
        if !config.headless {
            if state.dragging {
                orbit.yaw -= motion.delta.x * 0.006;
                orbit.pitch = (orbit.pitch + motion.delta.y * 0.004).clamp(-1.45, 1.45);
            }
            if !over_ui && motion.scroll.y != 0.0 {
                orbit.zoom = (orbit.zoom * 0.88f32.powf(motion.scroll.y)).clamp(MIN_ZOOM, MAX_ZOOM);
            }
        }
        // The view's direction in the hangar's axes (y up, the runway along −z), carried onto
        // the local horizon: east for +x, up for +y, south for +z.
        let d = orbit_dir(&orbit);
        let east = DVec3::Y.cross(up).normalize_or(DVec3::X);
        let north = up.cross(east);
        let dir = (east * d.x as f64 + up * d.y as f64 - north * d.z as f64).normalize_or(up);
        let dist = if orbit.reach > 0.0 {
            orbit.reach as f64
        } else {
            (fit(lo, hi, d, orbit.fov_deg, aspect) * orbit.zoom) as f64
        };
        let pan = east * orbit.pan.x as f64 + up * orbit.pan.y as f64 - north * orbit.pan.z as f64;
        let aim = middle + pan;
        let mut eye = aim + dir * dist;
        if !space_flight.on() {
            // Not under the field.
            eye.y = eye.y.max(aim.y.min(0.0) + 0.4);
        }
        *t = Transform::from_translation(eye).looking_at(aim, up.as_vec3());
        if let Projection::Perspective {
            fov_y_deg, near, ..
        } = &mut camera.projection
        {
            if (*fov_y_deg - orbit.fov_deg).abs() > 1e-4 {
                *fov_y_deg = orbit.fov_deg;
            }
            // Far out, a near plane a hair from the eye wastes the depth buffer.
            let want = (dist as f32 * 0.002).clamp(0.05, 50.0);
            if (*near - want).abs() > want * 0.2 {
                *near = want;
            }
        }
    }
}
