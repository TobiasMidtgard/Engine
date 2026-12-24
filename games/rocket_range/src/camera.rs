//! The range's camera: a chase view around the rocket (drag with the right mouse button,
//! scroll to zoom), and the map, high over Earth with the rocket's path drawn on it.

use engine::prelude::*;
use engine_space::SpaceState;

/// Where the camera looks from, around its target.
#[derive(Component, Debug, Clone, Copy)]
pub struct RangeCamera {
    /// Around local up (radians) and above the horizon.
    pub yaw: f64,
    pub pitch: f64,
    /// From the rocket's middle, m (chase) or Earth's center in radii (map).
    pub distance: f64,
    pub map_distance_radii: f64,
}

impl Default for RangeCamera {
    fn default() -> Self {
        Self {
            yaw: 0.6,
            pitch: 0.12,
            distance: 160.0,
            map_distance_radii: 4.0,
        }
    }
}

/// The view the player chose, and where a scripted film wants the camera.
#[derive(Resource, Debug, Clone, Default)]
pub struct ViewState {
    pub map: bool,
    /// Set by the film: the camera stays put here (world) looking at the rocket.
    pub fixed_at: Option<DVec3>,
    /// Set by the film: the camera stands on the far side of the rocket from this body, so
    /// the body is behind it (yaw and pitch tilt the line a little).
    pub backdrop: Option<String>,
    /// The same with another ship behind the rocket (the station a crew ship closes on).
    pub backdrop_ship: Option<Entity>,
    /// Set by the film: a soft lamp beside the camera, lumens, the way a photographer fills a
    /// subject that its light leaves in shade (Webb's telescope behind its sunshield).
    pub fill_lm: Option<f32>,
    /// Set by the film: the camera stands off along this direction in the ship's own axes
    /// (its nose +Y), looking at the ship's middle raised `aim_up_m` along its nose, with the
    /// nose up in the picture: for a view framed on the craft itself, whichever way it is
    /// turned (Webb's mirror from in front).
    pub in_ship: Option<DVec3>,
    pub aim_up_m: f64,
    /// Set by the film: frame the rocket and this other ship together, the camera off to
    /// the side of the line between them on the Sun's side (turned round that line by the
    /// yaw), far enough to take both in.
    pub pair: Option<Entity>,
}

/// The film's fill lamp ([`ViewState::fill_lm`]).
#[derive(Component)]
pub struct FillLamp;

/// Keeps the film's fill lamp a little above and beside the camera, or dark.
pub fn fill_lamp(
    mut commands: Commands,
    view: Res<ViewState>,
    cams: Query<(&Transform, &RangeCamera), Without<FillLamp>>,
    mut lamps: Query<(&mut Transform, &mut PointLight), With<FillLamp>>,
) {
    let Some((cam, rc)) = cams.iter().next() else {
        return;
    };
    let lm = view.fill_lm.unwrap_or(0.0);
    let at = cam.translation
        + (cam.rotation * (Vec3::Y * 0.35 + Vec3::X * 0.25)).as_dvec3() * rc.distance;
    if let Some((mut t, mut l)) = lamps.iter_mut().next() {
        t.translation = at;
        l.intensity_lm = lm;
        l.range = (rc.distance * 4.0) as f32;
        l.radius = (rc.distance * 0.15) as f32;
    } else if lm > 0.0 {
        commands.spawn((
            Transform::from_translation(at),
            PointLight {
                color: [1.0, 0.98, 0.95],
                intensity_lm: lm,
                range: (rc.distance * 4.0) as f32,
                radius: (rc.distance * 0.15) as f32,
            },
            FillLamp,
        ));
    }
}

/// Earth's center in the world now.
pub fn earth_center(space: &SpaceState) -> DVec3 {
    space
        .body("Earth")
        .map_or(DVec3::new(0.0, -6_371_000.0, 0.0), |b| b.world_position)
}

/// The body the world is anchored on (the one the rocket is falling round): its center in
/// the world and its radius.
pub fn home_body(space: &SpaceState) -> (DVec3, f64) {
    space
        .anchor
        .map(|i| &space.bodies[i])
        .map_or((earth_center(space), 6_371_000.0), |b| {
            (b.world_position, b.radius_m)
        })
}

#[allow(clippy::too_many_arguments)]
pub fn follow(
    range: Res<crate::Range>,
    view: Res<ViewState>,
    space: Option<Res<SpaceState>>,
    mouse: Res<ButtonInput<MouseButton>>,
    input: Res<Mouse>,
    fixed: Res<FixedTime>,
    ships: Query<
        (
            &Transform,
            Option<&TransformInterpolation>,
            &engine_vehicles::rocket::Rocket,
        ),
        Without<RangeCamera>,
    >,
    mut cams: Query<(&mut Transform, &mut RangeCamera, &mut Camera)>,
) {
    let (Some(ship), Some(space)) = (range.ship, space) else {
        return;
    };
    let Ok((ship_t, interp, rocket)) = range
        .watch
        .and_then(|w| ships.get(w).ok())
        .map_or_else(|| ships.get(ship), Ok)
    else {
        return;
    };
    // Where the ship is drawn: between its last two physics steps, as its parts are. One
    // step is 130 m at orbital speed, and aimed at the last step itself the camera lost the
    // ship it was 70 m from.
    let ship_t = &interp
        .and_then(|i| i.previous)
        .map_or(*ship_t, |p| p.lerp(ship_t, fixed.alpha()));
    let (center, radius) = home_body(&space);
    // The rocket's middle, from its parts.
    let mid = {
        let (lo, hi) = rocket.parts.iter().map(|&i| &rocket.design.parts[i]).fold(
            (f32::MAX, f32::MIN),
            |(lo, hi), p| {
                (
                    lo.min(p.position.y - 0.5 * p.length_m),
                    hi.max(p.position.y + 0.5 * p.length_m),
                )
            },
        );
        // Open canopies are part of the picture too, when the camera is far enough off to
        // take them in (close up, the capsule under them is the picture).
        let far = cams.iter().next().map_or(0.0, |c| c.1.distance as f32);
        let hi = rocket
            .parts
            .iter()
            .filter(|&&i| rocket.chutes[i].open > 0.0 && !rocket.chutes[i].cut)
            .filter_map(|&i| {
                let p = &rocket.design.parts[i];
                p.parachute.as_ref().and_then(|c| {
                    let reach = crate::visual::part_canopy_reach(p, c.area_m2);
                    (far > 1.4 * reach)
                        .then(|| p.position.y + 0.5 * p.length_m + reach * rocket.chutes[i].open)
                })
            })
            .fold(hi, f32::max);
        if lo < hi { 0.5 * (lo + hi) } else { 0.0 }
    };
    let target = ship_t.translation + (ship_t.rotation * Vec3::Y * mid).as_dvec3();
    let up = (target - center).normalize_or(DVec3::Y);
    for (mut t, mut cam, mut camera) in &mut cams {
        if mouse.pressed(MouseButton::Right) {
            cam.yaw -= input.delta.x as f64 * 0.004;
            cam.pitch = (cam.pitch + input.delta.y as f64 * 0.004).clamp(-1.4, 1.4);
        }
        let zoom = (1.0f64 - input.scroll.y as f64 * 0.1).clamp(0.5, 2.0);
        if view.map {
            cam.map_distance_radii = (cam.map_distance_radii * zoom).clamp(1.2, 200.0);
        } else {
            cam.distance = (cam.distance * zoom).clamp(8.0, 50_000.0);
        }
        // A frame on the local horizon: north-ish and east around `up`.
        let east = DVec3::Y.cross(up).normalize_or(DVec3::X);
        let north = up.cross(east);
        let dir = |yaw: f64, pitch: f64| {
            (east * yaw.cos() + north * yaw.sin()) * pitch.cos() + up * pitch.sin()
        };
        let (eye, look, look_up) = if view.map {
            let r = radius * cam.map_distance_radii;
            let eye = center + dir(cam.yaw, cam.pitch.max(0.2) + 0.3) * r;
            (eye, center, up)
        } else if let Some(at) = view.fixed_at {
            (at, target, up)
        } else if let Some(d) = view.in_ship {
            let nose = (ship_t.rotation * Vec3::Y).as_dvec3();
            let aim = target + nose * view.aim_up_m;
            let off = (ship_t.rotation.as_dquat() * d).normalize_or(nose);
            (aim + off * cam.distance, aim, nose)
        } else if let Some((other, sun)) = view
            .pair
            .and_then(|e| ships.get(e).ok())
            .map(|(t, i, _)| {
                i.and_then(|i| i.previous)
                    .map_or(*t, |p| p.lerp(t, fixed.alpha()))
                    .translation
            })
            .zip(space.body("Sun").map(|b| b.world_position))
        {
            // Both ships in the picture, lit from behind the camera.
            let mid = 0.5 * (target + other);
            let gap = (other - target).length();
            let line = (other - target).normalize_or(east);
            let sunward = (sun - mid).normalize_or(up);
            let n = (sunward - line * sunward.dot(line)).normalize_or(up);
            let d = (n * cam.yaw.cos() + line.cross(n) * cam.yaw.sin()) * cam.pitch.cos()
                + up * cam.pitch.sin();
            let reach = cam.distance.max(1.7 * gap + 12.0);
            (mid + d.normalize_or(n) * reach, mid, up)
        } else if let Some(behind) = view
            .backdrop_ship
            .and_then(|e| ships.get(e).ok())
            .map(|(t, ..)| t.translation)
            .or_else(|| {
                view.backdrop
                    .as_deref()
                    .and_then(|n| space.body(n))
                    .map(|b| b.world_position)
            })
        {
            // Behind the rocket from the body, raised and turned by the pitch and yaw.
            let away = (target - behind).normalize_or(up);
            let side = away.cross(up).normalize_or(east);
            let lift = side.cross(away).normalize_or(up);
            let d = (away * cam.yaw.cos() + side * cam.yaw.sin()) * cam.pitch.cos()
                + lift * cam.pitch.sin();
            (target + d * cam.distance, target, lift)
        } else {
            (target + dir(cam.yaw, cam.pitch) * cam.distance, target, up)
        };
        t.translation = eye;
        t.rotation = Transform::from_translation(eye)
            .looking_at(look, look_up.as_vec3())
            .rotation;
        if let Projection::Perspective { near, .. } = &mut camera.projection {
            *near = if view.map { 1_000.0 } else { 0.3 };
        }
    }
}

/// Camera height above which the renderer's aerial perspective table is switched off, m.
const HAZE_TABLE_CEILING_M: f64 = 5_000.0;

/// From high up the whole planet lies inside the renderer's aerial perspective table (400 km
/// of log-spaced slices), and its far slices draw rainbow-colored rings across the ground
/// (seen at 170 km). Marching the haze per pixel, as the table's own fallback does, has
/// none, so the range uses the table only near the ground, where it was made for.
pub fn haze_table(
    space: Option<Res<SpaceState>>,
    cams: Query<&Transform, With<RangeCamera>>,
    settings: Option<ResMut<engine::render::RenderSettings>>,
) {
    let (Some(space), Some(mut settings)) = (space, settings) else {
        return;
    };
    let Some(cam) = cams.iter().next() else {
        return;
    };
    let (center, radius) = home_body(&space);
    let height = (cam.translation - center).length() - radius;
    let low = height < HAZE_TABLE_CEILING_M;
    if settings.aerial_table != low {
        settings.aerial_table = low;
    }
}

/// How far from an airy planet's centre (in its radii) the sky stops drawing its air: past it
/// the planet is a few degrees across and its own far look draws it.
const SKY_AIR_REACH_RADII: f64 = 30.0;

/// Out in space, `engine_space` keeps the sky over the nearest airy planet (out to its sphere of
/// influence, past the Moon for Earth) or, with none near, over a stand-in far below the focus
/// along the world's y. The renderer takes the Sun under that planet's horizon for night and
/// lifts the black of space to its night-sky blue, which auto exposure then meters, opening up
/// till every sunlit ship is white (seen past the Moon on Artemis I). Far from any air there is
/// no night to see: the sky's planet goes under the camera on the side away from the Sun, with
/// no air, so the Sun always stands overhead and space stays black.
pub fn sky_in_space(
    atmosphere: Option<ResMut<engine::render::Atmosphere>>,
    stars: Query<&Transform, With<engine_space::StarLight>>,
    cams: Query<&Transform, With<RangeCamera>>,
) {
    let Some(mut atmo) = atmosphere else {
        return;
    };
    if !atmo.enabled {
        return;
    }
    let (Some(star), Some(cam)) = (stars.iter().next(), cams.iter().next()) else {
        return;
    };
    let eye = cam.translation;
    let off = (atmo.planet_center - eye).length();
    if atmo.density_scale > 0.0 && off < SKY_AIR_REACH_RADII * atmo.planet_radius {
        return;
    }
    // The light shines from the Sun toward its -Z: the Sun lies along its back.
    let to_sun = star.back().as_dvec3().normalize_or(DVec3::Y);
    let below = off.max(1.0);
    let center = eye - to_sun * below;
    if (center - atmo.planet_center).length() > 1.0 || atmo.density_scale > 0.0 {
        atmo.planet_center = center;
        atmo.planet_radius = 1.0;
        atmo.density_scale = 0.0;
    }
}
