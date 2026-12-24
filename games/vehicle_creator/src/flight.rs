//! Test flight: the design leaves the editor as a real vehicle at its site on the test ground
//! ([`crate::ground`]: cars on the circuit, boats in the harbour basin, planes on the runway,
//! rockets and missiles on the pad) with the vehicle module's physics, or the rocketry
//! module's for rockets, missiles and spaceships. A test pilot flies it (laps the circuit,
//! loops the basin, takes off and climbs, drops ballast and motors away, stages each stage as
//! it burns out), or you do from the keyboard. The camera follows it; Fly again returns to
//! the hangar.
//!
//! Your controls: cars W throttle, S brake, A/D steer, Space handbrake; boats W/S ahead and
//! astern, A/D rudder; aircraft and rockets Shift/Ctrl throttle up/down (Z full, X cut), W/S
//! pitch (S pulls the nose up), A/D roll, Q/E yaw, Space stages, R/F drop ballast or vent.

use engine::prelude::*;
use engine::world::VehicleControls;
use engine_vehicles::craft::{self, CraftKind};
use engine_vehicles::rocket::Rocket;

use crate::editor::{CraftBody, Editor};
use crate::ground;

/// The flight under way, if any.
#[derive(Resource, Debug, Default)]
pub struct Flight {
    pub body: Option<Entity>,
    /// Seconds since launch (game time).
    pub t: f32,
    kind: CraftKind,
    /// Where the editor shows the craft (the camera frames the editor's bounds moved by the
    /// body's offset from here).
    start: DVec3,
    /// Where the body started on the test ground.
    site: DVec3,
    /// You fly it instead of the test pilot.
    pub manual: bool,
    /// Throttle you have set (aircraft and rockets hold it between key presses), 0..1.
    set_throttle: f32,
    /// The most thrust seen since the last staging press (rockets), N.
    peak_thrust: f32,
    /// The plane has rotated off the runway, and the speed it does so at (m/s).
    rotated: bool,
    rotate_at: f32,
    /// The test pilot's standing aileron and rudder trim.
    trim: Vec2,
    /// Staging presses made, and when the last one was.
    presses: usize,
    last_press: f32,
    /// One line on how it is going (speed, height, throttle, stage), for the panel.
    pub readout: String,
    /// Aircraft: angle of attack, sideslip, g, Mach and the wing's lift-to-drag, for the
    /// panel.
    pub data: String,
    /// Where an aircraft starts: an index into [`AIR_STARTS`] (0 = on the runway) and
    /// [`AIR_SPEEDS`].
    pub air_start: usize,
    pub air_speed: usize,
    /// Started in the air: the height (world y) and speed (m/s) the test pilot holds.
    hold_y: Option<f64>,
    air_v: f32,
    /// The road the car is tested on (an index into [`ROADS`]).
    pub road: usize,
    /// A crash test instead of laps: straight into a concrete barrier at [`CRASH_KMH`].
    pub crash: bool,
    /// A jump test instead of laps: straight over a dirt kicker at [`JUMP_KMH`].
    pub jump: bool,
    /// The crash barrier or the kicker, removed when the flight ends.
    barrier: Option<Entity>,
    /// Live car systems for the panel: tyres, brakes, suspension, engine and damage.
    pub car: Vec<String>,
    /// What the last test drive wore and broke, kept after it ends.
    pub report: Vec<String>,
    /// A pull-up test: started fast and high, the test pilot hauls the stick back until
    /// something gives ([`crate::breakup`]).
    pub pull: bool,
    /// The load factor the airframe broke at, if it has.
    pub broke: Option<f32>,
    /// The air's humidity: an index into [`crate::vapour::HUMIDITY`] (0 = fair).
    pub humidity: usize,
    /// Airshow smoke from the wingtips.
    pub smoke: bool,
    /// The lift and drag arrows are hidden.
    pub hide_arrows: bool,
}

/// Test roads: name, wetness, standing water (m), snow (m), air temperature (°C).
pub const ROADS: [(&str, f32, f32, f32, f32); 5] = [
    ("Dry", 0.0, 0.0, 0.0, 18.0),
    ("Wet", 1.0, 0.0, 0.0, 12.0),
    ("Flooded", 1.0, 0.004, 0.0, 12.0),
    ("Snow", 0.3, 0.0, 0.05, -4.0),
    ("Ice", 1.0, 0.0, 0.0, -6.0),
];

/// Crash test speed, km/h, and the barrier's distance ahead of the start, m.
pub const CRASH_KMH: f32 = 56.0;
const BARRIER_M: f32 = 32.0;

/// Jump test: approach speed, km/h; the kicker's distance ahead of the start, its length
/// along the ground and its lip angle (m, m, degrees): a long transition (well under 1 g
/// more at 50 km/h) so the springs are not bottomed at the lip, about 1.4 m high.
pub const JUMP_KMH: f32 = 50.0;
const KICKER_M: f32 = 30.0;
const KICKER_LEN: f32 = 10.8;
const KICKER_DEG: f32 = 13.0;

/// Air-start heights above the runway, m (0 = take off from the runway).
pub const AIR_STARTS: [f32; 5] = [0.0, 150.0, 600.0, 2000.0, 10_500.0];

/// Air-start speeds as multiples of the clean stall speed, with their names.
pub const AIR_SPEEDS: [(f32, &str); 3] = [(1.3, "Slow"), (1.8, "Cruise"), (2.6, "Fast")];

impl Flight {
    pub fn active(&self) -> bool {
        self.body.is_some()
    }

    /// Where the editor shows the craft (its body's origin there).
    pub fn editor_at(&self) -> DVec3 {
        self.start
    }

    /// The kind of craft flying.
    pub fn kind(&self) -> CraftKind {
        self.kind
    }

    /// How far to move the editor's framing to frame a body at `p`.
    pub fn follow(&self, p: DVec3) -> Vec3 {
        (p - self.start).as_vec3()
    }
}

/// Start a flight of the editor's design, or end the one under way.
pub fn toggle(world: &mut World) {
    if world.resource::<Flight>().active() {
        stop(world);
    } else {
        start(world);
    }
}

pub fn start(world: &mut World) {
    let (humidity, smoke, hide_arrows) = {
        let f = world.resource::<Flight>();
        (f.humidity, f.smoke, f.hide_arrows)
    };
    let (manual, air_start, air_speed, road, crash, jump, pull) = {
        let f = world.resource::<Flight>();
        (
            f.manual,
            f.air_start,
            f.air_speed,
            f.road,
            f.crash,
            f.jump,
            f.pull,
        )
    };
    let (design, lift, stall) = {
        let e = world.resource::<Editor>();
        (e.design.clone(), e.lift, e.stats.number("stall_mps"))
    };
    let editor_at = DVec3::new(0.0, lift as f64 + 0.02, 0.0);
    // At its site with its lowest point on the ground (a boat's keel at the surface, from
    // where it settles to its draft).
    let site = ground::start_of(&design).as_dvec3() + DVec3::Y * (lift as f64 + 0.02);
    // An air start: up over the runway, level and already flying.
    let air = (design.kind == CraftKind::Plane)
        .then(|| AIR_STARTS.get(air_start).copied().unwrap_or(0.0))
        .filter(|h| *h > 0.0);
    let at = site + DVec3::Y * air.unwrap_or(0.0) as f64;
    // Rockets and spaceships fly from the pad on the real Earth, with the Moon to fly to.
    let space = crate::space_flight::is_space_kind(design.kind);
    if space {
        crate::space_flight::enter(world);
    }
    let body = {
        let mut commands = world.commands();
        craft::compile::spawn(&mut commands, &design, Transform::from_translation(at))
    };
    world.flush();
    if space {
        crate::space_flight::focus(world, body);
        crate::moon_pilot::begin(world, body, manual);
    }
    let mut air_note = String::new();
    let mut air_v = 0.0;
    if air.is_some() {
        let (k, name) = AIR_SPEEDS[air_speed.min(AIR_SPEEDS.len() - 1)];
        let v = stall.unwrap_or(30.0) * k;
        air_v = v;
        world
            .entity_mut(body)
            .insert(engine::world::physics::Velocity {
                linear: Vec3::NEG_Z * v,
                angular: Vec3::ZERO,
            });
        air_note = format!(
            ", {} m up at {:.0} km/h ({})",
            air.unwrap_or(0.0),
            v * 3.6,
            name.to_lowercase()
        );
    }
    // A crash test: a concrete barrier across the straight, the car already rolling at it.
    let crash = crash && design.kind == CraftKind::Car;
    let mut barrier = None;
    if crash {
        let at = site + DVec3::new(0.0, 0.75 - lift as f64, -(BARRIER_M as f64));
        let mut concrete = StandardMaterial::preset(MaterialPreset::Concrete);
        concrete.base_color = [0.78, 0.77, 0.74, 1.0];
        barrier = Some(
            world
                .spawn((
                    Name::new("crash barrier"),
                    Transform::from_translation(at),
                    engine::world::physics::RigidBody::fixed(),
                    engine::world::physics::Collider::cuboid(Vec3::new(3.0, 0.75, 0.6)),
                    MeshRenderer::new(
                        Shape::Cuboid {
                            size: [6.0, 1.5, 1.2],
                        },
                        concrete,
                    ),
                ))
                .id(),
        );
        let v = CRASH_KMH / 3.6;
        world
            .entity_mut(body)
            .insert(engine::world::physics::Velocity {
                linear: Vec3::NEG_Z * v,
                angular: Vec3::ZERO,
            });
        engine_vehicles::wheels::set_rolling(world, body, v);
    }
    // A jump test: a compacted-dirt kicker across the straight, the car already rolling.
    let jump = jump && !crash && design.kind == CraftKind::Car;
    if jump {
        barrier = Some(spawn_kicker(world, site - DVec3::Y * (lift as f64 + 0.02)));
        let v = JUMP_KMH / 3.6;
        world
            .entity_mut(body)
            .insert(engine::world::physics::Velocity {
                linear: Vec3::NEG_Z * v,
                angular: Vec3::ZERO,
            });
        engine_vehicles::wheels::set_rolling(world, body, v);
    }
    *world.resource_mut::<Flight>() = Flight {
        body: Some(body),
        t: 0.0,
        kind: design.kind,
        start: editor_at,
        site,
        manual,
        set_throttle: 0.0,
        peak_thrust: 0.0,
        rotated: air.is_some(),
        // A little above the clean stall speed, as a pilot would.
        rotate_at: stall.map_or(28.0, |v| v * 1.15),
        trim: Vec2::ZERO,
        presses: 0,
        last_press: 0.0,
        readout: String::new(),
        data: String::new(),
        air_start,
        air_speed,
        hold_y: air.map(|_| at.y),
        air_v,
        road,
        crash,
        jump,
        barrier,
        car: Vec::new(),
        report: Vec::new(),
        pull: pull && design.kind == CraftKind::Plane,
        broke: None,
        humidity,
        smoke,
        hide_arrows,
    };
    let what = if pull && design.kind == CraftKind::Plane {
        "pull-up test: the stick hauled back until something gives"
    } else if crash {
        "crash test into a concrete barrier"
    } else if jump {
        "jump test over a dirt kicker"
    } else if manual {
        match design.kind {
            CraftKind::Car => "you drive: W throttle, S brake, A/D steer, Space handbrake",
            CraftKind::Boat => "you helm: W/S ahead and astern, A/D rudder",
            CraftKind::Airship => {
                "you fly: Shift/Ctrl throttle, W/S pitch, Q/E yaw, R drop ballast, F vent"
            }
            CraftKind::Plane => "you fly: Shift/Ctrl throttle, W/S pitch, A/D roll, Q/E yaw",
            _ => "you fly: Space stages, Shift/Ctrl throttle, W/S pitch, A/D roll, Q/E yaw",
        }
    } else {
        match design.kind {
            CraftKind::Car => "the test driver laps the circuit",
            CraftKind::Boat => "the test helm loops the basin",
            CraftKind::Plane if air.is_some() => "level flight along the runway",
            CraftKind::Plane => "take-off run, rotate, climb out",
            CraftKind::Airship if design.parts.iter().any(|p| !p.material.is_empty()) => {
                "rise on the field to 40 m, then engines ahead"
            }
            CraftKind::Airship => "drop ballast, engines ahead",
            _ => "first stage lit, the next ones staged as each burns out",
        }
    };
    let road_note = if design.kind == CraftKind::Car && road > 0 {
        format!(
            " on a {} road",
            ROADS[road.min(ROADS.len() - 1)].0.to_lowercase()
        )
    } else {
        String::new()
    };
    let speed_note = if crash {
        format!(" at {CRASH_KMH:.0} km/h")
    } else if jump {
        format!(" at {JUMP_KMH:.0} km/h")
    } else {
        String::new()
    };
    world.resource_mut::<Editor>().note = format!(
        "At {}{air_note}{road_note}: {what}{speed_note}.",
        ground::site_of(&design)
    );
}

/// The jump test driver: straight over the kicker holding [`JUMP_KMH`] and, in the air,
/// as a driver does: on the throttle to hold the nose up (the rear wheels' spin-up turns
/// the body back), a touch of brake if it rises too high; then brake to a stop well past the
/// landing. Steer, throttle, brake.
pub fn drive_jump(tf: &Transform, speed: f32, airborne: bool, site: DVec3) -> (f32, f32, f32) {
    let steer = steer_to(tf, Vec2::new(site.x as f32, site.z as f32 - 400.0)).0;
    let gone = site.z as f32 - tf.translation.z as f32;
    let pitch = (tf.rotation * Vec3::NEG_Z).y.asin();
    let (throttle, brake) = if airborne {
        if pitch > 0.3 { (0.0, 0.4) } else { (1.0, 0.0) }
    } else if gone > KICKER_M + 45.0 {
        (0.0, 0.6)
    } else if speed < JUMP_KMH / 3.6 {
        (0.6, 0.0)
    } else {
        (0.0, 0.0)
    };
    (steer, throttle, brake)
}

/// The jump kicker's profile along the run-up: (distance from the foot, height), every
/// 25 cm. A transition curving up from flat to [`KICKER_DEG`] (so the springs load
/// gradually), then a straight lip one wheelbase long that both axles leave from at the
/// same angle; the back drops straight to the ground.
fn kicker_profile() -> Vec<(f32, f32)> {
    let top = KICKER_DEG.to_radians();
    let curve = KICKER_LEN - 2.8;
    let step = 0.25;
    let n = (KICKER_LEN / step).round() as usize;
    let mut out = vec![(0.0, 0.0)];
    let mut y = 0.0;
    for k in 1..=n {
        let s = k as f32 * step;
        let mid = s - step * 0.5;
        let a = top * (mid / curve).min(1.0);
        y += step * a.tan();
        out.push((s, y));
    }
    out
}

/// The jump test's kicker: compacted dirt across the straight, its foot [`KICKER_M`] ahead
/// of `site` (ground level), rising toward −Z ([`kicker_profile`]).
pub(crate) fn spawn_kicker(world: &mut World, site: DVec3) -> Entity {
    use engine::render::{Mesh, Vertex};
    let prof = kicker_profile();
    let hw = 2.8f32;
    let at = |s: f32, y: f32, x: f32| Vec3::new(x, y, -KICKER_M - s);
    let mut verts: Vec<Vertex> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let mut quad = |verts: &mut Vec<Vertex>, p: [Vec3; 4], n: Vec3, uv: [Vec2; 4]| {
        let b = verts.len() as u32;
        for k in 0..4 {
            verts.push(Vertex::new(p[k], n, uv[k]));
        }
        let face = (p[1] - p[0]).cross(p[2] - p[0]);
        if face.dot(n) >= 0.0 {
            idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        } else {
            idx.extend([b, b + 2, b + 1, b, b + 3, b + 2]);
        }
    };
    for w in prof.windows(2) {
        let ((s0, y0), (s1, y1)) = (w[0], w[1]);
        let n = Vec3::new(0.0, s1 - s0, y1 - y0).normalize();
        let uv = |s: f32, x: f32| Vec2::new(x, s);
        quad(
            &mut verts,
            [
                at(s0, y0, -hw),
                at(s0, y0, hw),
                at(s1, y1, hw),
                at(s1, y1, -hw),
            ],
            n,
            [uv(s0, -hw), uv(s0, hw), uv(s1, hw), uv(s1, -hw)],
        );
        for x in [-hw, hw] {
            quad(
                &mut verts,
                [at(s0, 0.0, x), at(s1, 0.0, x), at(s1, y1, x), at(s0, y0, x)],
                Vec3::X * x.signum(),
                [
                    Vec2::new(s0, 0.0),
                    Vec2::new(s1, 0.0),
                    Vec2::new(s1, y1),
                    Vec2::new(s0, y0),
                ],
            );
        }
    }
    let (sl, yl) = *prof.last().unwrap_or(&(0.0, 0.0));
    quad(
        &mut verts,
        [
            at(sl, 0.0, -hw),
            at(sl, 0.0, hw),
            at(sl, yl, hw),
            at(sl, yl, -hw),
        ],
        Vec3::NEG_Z,
        [
            Vec2::new(-hw, 0.0),
            Vec2::new(hw, 0.0),
            Vec2::new(hw, yl),
            Vec2::new(-hw, yl),
        ],
    );
    let points: Vec<Vec3> = verts.iter().map(|v| Vec3::from(v.position)).collect();
    let tris: Vec<[u32; 3]> = idx.as_chunks::<3>().0.to_vec();
    let surface = world
        .get_resource::<engine::world::SurfaceMaterials>()
        .map(|s| s.id_or_default("gravel"))
        .unwrap_or_default();
    let mut dirt = StandardMaterial::preset(MaterialPreset::Gravel);
    dirt.mapping = TextureMapping::TriplanarWorld;
    dirt.texture_scale = 1.5;
    dirt.base_color = [0.6, 0.48, 0.36, 1.0];
    let mesh = Mesh::new(verts, idx);
    let collider = engine::world::physics::Collider {
        shape: engine::world::physics::ColliderShape::TriMesh {
            vertices: points.into(),
            indices: tris.into(),
        },
        ..Default::default()
    }
    .with_surface(surface);
    let kicker = world
        .spawn((
            Name::new("jump kicker"),
            Transform::from_translation(site),
            engine::world::physics::RigidBody::fixed(),
            collider,
        ))
        .id();
    if let Some(mut meshes) = world.get_resource_mut::<Assets<Mesh>>() {
        let h = meshes.add(mesh);
        world.entity_mut(kicker).insert(MeshRenderer::new(h, dirt));
    }
    kicker
}

pub fn stop(world: &mut World) {
    // What the car wore and broke, kept for the panel.
    let report = world
        .resource::<Flight>()
        .body
        .map(|b| car_report(world, b))
        .unwrap_or_default();
    if let Some(b) = world.resource::<Flight>().barrier
        && let Ok(em) = world.get_entity_mut(b)
    {
        em.despawn();
    }
    // Debris knocked off in a crash.
    let mut dq = world.query_filtered::<Entity, With<engine_vehicles::crash::Debris>>();
    let debris: Vec<Entity> = dq.iter(world).collect();
    for e in debris {
        world.despawn(e);
    }
    // Everything the flight made: its body and any stages it dropped.
    let mut q = world.query_filtered::<Entity, (
        Or<(With<engine_vehicles::Vehicle>, With<Rocket>)>,
        Without<ChildOf>,
    )>();
    let doomed: Vec<Entity> = q.iter(world).collect();
    for e in doomed {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    let (manual, air_start, air_speed, road, crash, jump, pull, kept) = {
        let f = world.resource::<Flight>();
        (
            f.manual,
            f.air_start,
            f.air_speed,
            f.road,
            f.crash,
            f.jump,
            f.pull,
            f.report.clone(),
        )
    };
    let (humidity, smoke, hide_arrows) = {
        let f = world.resource::<Flight>();
        (f.humidity, f.smoke, f.hide_arrows)
    };
    let mut report = report;
    if report.is_empty() {
        // An aircraft's report: what broke in the air.
        report = kept;
    }
    *world.resource_mut::<Flight>() = Flight {
        manual,
        air_start,
        air_speed,
        road,
        crash,
        jump,
        pull,
        report,
        humidity,
        smoke,
        hide_arrows,
        ..Flight::default()
    };
    // Back from space: the world goes home, then the bodies go.
    crate::space_flight::leave(world);
    world.resource_mut::<crate::moon_pilot::MoonPilot>().clear();
    let mut ed = world.resource_mut::<Editor>();
    ed.note.clear();
    // Redraw the editor's craft where it stands.
    ed.built = 0;
}

/// Steering toward a point (x, z) from the body's pose: −1 (left) .. 1 (right), and how far
/// off the nose the point is (radians, positive to the right).
/// Elevator that holds the nose level: a craft on exotic lift hangs from its field almost
/// at its centre of mass, with little pendulum to right it, so its pilot flies it level.
pub fn level_pitch(tf: &Transform, angular: Vec3) -> f32 {
    let nose = (tf.rotation * Vec3::NEG_Z)
        .y
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees();
    let rate = angular.dot(tf.rotation * Vec3::X).to_degrees();
    (-nose * 0.08 - rate * 0.25).clamp(-1.0, 1.0)
}

pub fn steer_to(tf: &Transform, target: Vec2) -> (f32, f32) {
    let p = tf.translation.as_vec3();
    let local = tf.rotation.inverse() * (Vec3::new(target.x, p.y, target.y) - p);
    let angle = local.x.atan2(-local.z);
    ((angle * 1.8).clamp(-1.0, 1.0), angle)
}

/// The test driver's controls on the circuit at `speed` (m/s): steer, throttle, brake.
pub fn drive_lap(tf: &Transform, speed: f32) -> (f32, f32, f32) {
    let p = tf.translation.as_vec3();
    let ahead = (12.0 + speed * 0.8).min(40.0);
    let target = ground::TRACK.look_ahead(Vec2::new(p.x, p.z), ahead);
    let (steer, _) = steer_to(tf, target);
    // Slow for the turns: about 0.8 g round the circuit's radius (tyres start cold and come
    // into their window over the lap), and in time to brake.
    let corner = (0.8 * 9.81 * ground::TRACK.radius).sqrt();
    // Brake in time: the distance to slow to the corner speed at about 0.65 g, plus margin.
    let braking = (speed * speed - corner * corner).max(0.0) / (2.0 * 6.4) + 25.0;
    let next_turn = ground::TRACK.look_ahead(Vec2::new(p.x, p.z), braking);
    let limit = if ground::TRACK.on_turn(Vec2::new(p.x, p.z)) || ground::TRACK.on_turn(next_turn) {
        corner
    } else {
        70.0
    };
    let throttle = if speed < limit { 0.9 } else { 0.0 };
    let brake = if speed > limit + 2.0 { 0.8 } else { 0.0 };
    (steer, throttle, brake)
}

/// The test pilot's take-off: full power down the runway's centre line, rotate, then hold
/// the nose about 8° up and fly the runway's track (−Z), banking gently back onto its line.
/// Steers by the ground track (the velocity), not the nose, so propeller yaw and sideslip
/// do not walk it off the line, and damps the yaw rate so the rudder does not hunt.
/// In the air the rudder keeps the ball centred (no sideslip through the air), so in a
/// crosswind the plane crabs into it while the bank steers its ground track; like a pilot
/// trimming out, it slowly winds in standing aileron and rudder (`trim`, kept between calls)
/// so a steady error does not leave it off the line. Returns (pitch, roll, yaw).
#[allow(clippy::too_many_arguments)]
pub fn fly_runway(
    tf: &Transform,
    vel: Vec3,
    spin: Vec3,
    sideslip_deg: f32,
    rotated: bool,
    trim: &mut Vec2,
    dt: f32,
) -> (f32, f32, f32) {
    let fwd = tf.rotation * Vec3::NEG_Z;
    let nose = fwd.y.asin().to_degrees();
    let pitch = if rotated {
        ((8.0 - nose) * 0.15).clamp(-0.5, 1.0)
    } else {
        0.0
    };
    // Track off the runway line (+ = to the right) and the drift off it (m).
    let heading = fwd.x.atan2(-fwd.z).to_degrees();
    let track = if vel.length() > 5.0 {
        vel.x.atan2(-vel.z).to_degrees()
    } else {
        heading
    };
    let off = tf.translation.x as f32;
    let course = (track + (off * 0.35).clamp(-10.0, 10.0)).clamp(-30.0, 30.0);
    // Heading rate (deg/s, + = turning right) and roll rate (+ = rolling right).
    let turn = -spin.y.to_degrees();
    let roll_rate = (spin.dot(fwd)).to_degrees();
    // Bank against the error (right wing up turns left), and lead with the rudder.
    let right = (tf.rotation * Vec3::X).y.asin().to_degrees();
    let want = if rotated {
        (course * 0.7 + turn * 1.5).clamp(-12.0, 12.0)
    } else {
        0.0
    };
    if rotated {
        trim.x = (trim.x + (right - want) * 0.004 * dt).clamp(-0.2, 0.2);
        trim.y = (trim.y + sideslip_deg * 0.01 * dt).clamp(-0.4, 0.4);
    }
    let roll = (trim.x + (right - want) * 0.025 - roll_rate * 0.008).clamp(-0.4, 0.4);
    let yaw = if rotated {
        trim.y + sideslip_deg * 0.03 - turn * 0.02
    } else {
        -course * 0.05 - turn * 0.04
    };
    (pitch, roll, yaw.clamp(-0.6, 0.6))
}

/// The test helm's controls in the basin at `speed` (m/s): rudder and throttle. Fast on the
/// straights, throttled back for the turns (a planing hull carves wide at speed).
pub fn helm_loop(tf: &Transform, speed: f32) -> (f32, f32) {
    let p = tf.translation.as_vec3();
    let here = Vec2::new(p.x, p.z);
    let target = ground::BOAT_LOOP.look_ahead(here, (20.0 + speed).min(45.0));
    let (steer, _) = steer_to(tf, target);
    let turning = ground::BOAT_LOOP.on_turn(here)
        || ground::BOAT_LOOP.on_turn(ground::BOAT_LOOP.look_ahead(here, 30.0 + speed * 2.5));
    // Keep the drives pushing through a turn: their thrust is what turns her.
    let throttle = if !turning {
        0.85
    } else if speed > 12.0 {
        0.15
    } else {
        0.55
    };
    (steer, throttle)
}

/// The test pilot (or your keys), and the editor's craft kept out of sight meanwhile.
#[allow(clippy::type_complexity)]
pub fn pilot(
    time: Res<Time>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut flight: ResMut<Flight>,
    mut craft: Query<&mut Transform, (With<CraftBody>, Without<VehicleControls>)>,
    mut q: Query<(
        &Transform,
        &mut VehicleControls,
        Option<&mut Rocket>,
        Option<&engine_vehicles::VehicleTelemetry>,
        Option<&engine::world::physics::Velocity>,
        Option<&engine_vehicles::Aircraft>,
        Option<&engine_vehicles::Wheels>,
        Option<&engine_vehicles::drivetrain::Drivetrain>,
        Option<&engine_vehicles::crash::CarDamage>,
        Option<&mut engine_vehicles::craft::compile::Antigravity>,
    )>,
) {
    let Some(body) = flight.body else {
        return;
    };
    for mut t in &mut craft {
        t.translation.y = -10_000.0;
    }
    let Ok((tf, mut c, mut rocket, tel, vel, aircraft, wheels, drivetrain, damage, antigravity)) =
        q.get_mut(body)
    else {
        return;
    };
    let dt = time.delta_secs();
    flight.t += dt;
    let t = flight.t;
    let speed = vel.map_or(0.0, |v| v.linear.length());
    if flight.manual {
        let key = |k: KeyCode| keys.as_ref().is_some_and(|i| i.pressed(k));
        let axis = |neg: KeyCode, pos: KeyCode| key(pos) as i32 as f32 - key(neg) as i32 as f32;
        match flight.kind {
            CraftKind::Car => {
                c.throttle = if key(KeyCode::W) { 1.0 } else { 0.0 };
                c.brake = if key(KeyCode::S) { 1.0 } else { 0.0 };
                // Ease the wheel toward the keys rather than snapping it.
                let want = axis(KeyCode::A, KeyCode::D);
                c.steer += (want - c.steer).clamp(-2.5 * dt, 2.5 * dt);
                c.handbrake = key(KeyCode::Space);
            }
            CraftKind::Boat => {
                c.throttle = axis(KeyCode::S, KeyCode::W);
                let want = axis(KeyCode::A, KeyCode::D);
                c.yaw += (want - c.yaw).clamp(-2.0 * dt, 2.0 * dt);
                c.steer = c.yaw;
            }
            _ => {
                let up = axis(KeyCode::ControlLeft, KeyCode::ShiftLeft);
                flight.set_throttle = (flight.set_throttle + up * 0.6 * dt).clamp(0.0, 1.0);
                if key(KeyCode::Z) {
                    flight.set_throttle = 1.0;
                }
                if key(KeyCode::X) {
                    flight.set_throttle = 0.0;
                }
                c.throttle = flight.set_throttle;
                c.pitch = axis(KeyCode::W, KeyCode::S);
                c.steer = axis(KeyCode::A, KeyCode::D);
                c.yaw = axis(KeyCode::Q, KeyCode::E);
                c.lift = axis(KeyCode::F, KeyCode::R);
                if let Some(r) = rocket.as_mut()
                    && keys
                        .as_ref()
                        .is_some_and(|i| i.just_pressed(KeyCode::Space))
                {
                    r.stage();
                }
            }
        }
    } else {
        match flight.kind {
            CraftKind::Car if flight.crash => {
                // Straight at the barrier holding the test speed; brake once it has hit.
                let hit = damage.is_some_and(|d| d.hits > 0);
                c.steer = steer_to(
                    tf,
                    Vec2::new(
                        flight.site.x as f32,
                        flight.site.z as f32 - BARRIER_M - 50.0,
                    ),
                )
                .0;
                c.throttle = if !hit && speed < CRASH_KMH / 3.6 {
                    0.5
                } else {
                    0.0
                };
                c.brake = if hit { 1.0 } else { 0.0 };
            }
            CraftKind::Car if flight.jump => {
                let airborne = wheels.is_some_and(|w| w.wheels.iter().all(|w| !w.state.grounded));
                (c.steer, c.throttle, c.brake) = drive_jump(tf, speed, airborne, flight.site);
            }
            CraftKind::Car => {
                let (steer, throttle, brake) = drive_lap(tf, speed);
                c.steer = steer;
                c.throttle = throttle;
                c.brake = brake;
            }
            CraftKind::Boat => {
                let (rudder, throttle) = helm_loop(tf, speed);
                c.yaw = rudder;
                c.steer = rudder;
                c.throttle = if t > 1.5 { throttle } else { 0.0 };
            }
            CraftKind::Plane => {
                c.throttle = 1.0;
                let v = tel.map_or(0.0, |t| t.airspeed);
                if v > flight.rotate_at {
                    flight.rotated = true;
                }
                let (lin, spin) = vel.map_or((Vec3::ZERO, Vec3::ZERO), |v| (v.linear, v.angular));
                let slip = tel.map_or(0.0, |t| t.sideslip_deg);
                let mut trim = flight.trim;
                let (pitch, roll, yaw) =
                    fly_runway(tf, lin, spin, slip, flight.rotated, &mut trim, dt);
                flight.trim = trim;
                c.pitch = pitch;
                c.steer = roll;
                c.yaw = yaw;
                if let Some(y) = flight.hold_y {
                    // Air start: hold the height (nose up as it sinks), part throttle.
                    let vs = tel.map_or(0.0, |t| t.vertical_speed);
                    let nose = (tf.rotation * Vec3::NEG_Z).y.asin().to_degrees();
                    let want =
                        (2.0 + (y - tf.translation.y) as f32 * 0.08 - vs * 0.8).clamp(-6.0, 12.0);
                    // The elevator bites with the square of the airspeed: soften it when
                    // fast, or a fighter pulls 9 g chasing a degree of nose.
                    let v = tel.map_or(40.0, |t| t.airspeed).max(20.0);
                    let soft = (flight.rotate_at * 1.4 / v).powi(2).clamp(0.05, 1.0);
                    c.pitch = ((want - nose) * 0.12 * soft).clamp(-0.6, 0.8);
                    // Hold about the start speed: an afterburner would run away with it.
                    let set = flight.air_v.max(1.0);
                    c.throttle = (0.5 + (set - v) * 0.05).clamp(0.05, 0.9);
                }
                if flight.pull {
                    if flight.broke.is_some() {
                        // Nothing left to fly with.
                        c.throttle = 0.0;
                        c.pitch = 0.0;
                    } else if t > 1.0 {
                        // Haul the stick back over a second and a half, and hold it there.
                        c.pitch = ((t - 1.0) / 1.5).min(1.0);
                        c.throttle = 1.0;
                    }
                }
            }
            CraftKind::Airship => match antigravity {
                // Exotic lift: rise to 40 m and hold it by the field (a spring on the height,
                // damped by the climb rate, about the field that balances the weight).
                Some(mut ag) if !ag.trim => {
                    let goal = ground::start_for(CraftKind::Airship).y + 40.0;
                    let vs = tel.map_or(0.0, |t| t.vertical_speed);
                    let e = goal - tf.translation.y as f32;
                    ag.level = (ag.balance * (1.0 + 0.04 * e - 0.12 * vs)).clamp(0.0, 1.0);
                    c.lift = 0.0;
                    c.throttle = if t < 6.0 { 0.0 } else { 0.8 };
                    c.pitch = level_pitch(tf, vel.map_or(Vec3::ZERO, |v| v.angular));
                }
                Some(_) => c.throttle = 0.0,
                None => {
                    c.lift = if t < 4.0 { 1.0 } else { 0.0 };
                    c.throttle = 0.8;
                }
            },
            // In space flight the Moon pilot flies it (`moon_pilot`).
            CraftKind::Rocket | CraftKind::Spaceship
                if crate::space_flight::is_space_kind(flight.kind) => {}
            CraftKind::Rocket | CraftKind::Missile | CraftKind::Spaceship => {
                c.throttle = 1.0;
                if let Some(r) = rocket.as_mut() {
                    let thrust = r.telemetry.thrust_n;
                    flight.peak_thrust = flight.peak_thrust.max(thrust);
                    // Light the first stage at once; press again a second after the thrust
                    // falls away (a stage burned out, or a separation left nothing lit),
                    // while presses are left and the last one has been made.
                    let pending = flight.presses > r.telemetry.stage;
                    let spent = thrust < (flight.peak_thrust * 0.2).max(1.0);
                    let due = if flight.presses == 0 {
                        t > 0.2
                    } else {
                        spent && t - flight.last_press > 1.0
                    };
                    if due && !pending && flight.presses < r.telemetry.stages {
                        r.stage();
                        flight.presses += 1;
                        flight.last_press = t;
                        flight.peak_thrust = 0.0;
                    }
                }
            }
        }
    }
    let height = (tf.translation.y - flight.site.y) as f32;
    let mut line = format!(
        "{:.0} km/h · {:.0} m up · throttle {:.0} %",
        speed * 3.6,
        height.max(0.0),
        c.throttle.abs() * 100.0
    );
    if let Some(r) = rocket.as_ref() {
        line.push_str(&format!(
            " · stage {}/{} · {}",
            r.telemetry.stage,
            r.telemetry.stages,
            craft::stats::fmt_force(r.telemetry.thrust_n)
        ));
    }
    line.push_str(if flight.manual {
        " · you fly"
    } else {
        " · test pilot"
    });
    if flight.readout != line {
        flight.readout = line;
    }
    let data = match (aircraft, tel) {
        (Some(a), Some(t)) if t.airspeed > 3.0 => {
            let (lift, drag) = a.surfaces.iter().fold((0.0, 0.0), |(l, d), s| {
                (l + s.state.lift_n, d + s.state.drag_n.abs())
            });
            let stalled = if t.stalled { " · STALL" } else { "" };
            format!(
                "AoA {:.1}° · slip {:.1}° · {:.2} g · Mach {:.2} · wing L/D {:.1}{stalled}",
                t.aoa_deg,
                t.sideslip_deg,
                t.g_load,
                t.mach,
                lift / drag.max(1.0)
            )
        }
        _ => String::new(),
    };
    if flight.data != data {
        flight.data = data;
    }
    let car = match wheels {
        Some(w) if flight.kind == CraftKind::Car => car_lines(w, drivetrain, damage),
        _ => Vec::new(),
    };
    if flight.car != car {
        flight.car = car;
    }
}

/// Front-left, front-right, rear-left, rear-right of a four-wheeled car (or every wheel).
fn corners(w: &engine_vehicles::Wheels) -> Vec<&engine_vehicles::wheels::Wheel> {
    w.wheels.iter().collect()
}

/// The live readout of a car's systems.
fn car_lines(
    w: &engine_vehicles::Wheels,
    d: Option<&engine_vehicles::drivetrain::Drivetrain>,
    dmg: Option<&engine_vehicles::crash::CarDamage>,
) -> Vec<String> {
    let ws = corners(w);
    let join = |f: &dyn Fn(&engine_vehicles::wheels::Wheel) -> String| {
        ws.iter().map(|w| f(w)).collect::<Vec<_>>().join(" ")
    };
    let compound = ws.first().map_or("", |w| w.tire.compound.data().name);
    let mut out = vec![
        format!(
            "Tyres ({compound}) °C: {} · bar {}",
            join(&|w| format!("{:.0}", w.state.tire.surface_c)),
            join(&|w| format!("{:.2}", w.state.tire.pressure_bar))
        ),
        format!(
            "Grip {} · tread {} mm{}",
            join(&|w| format!("{:.0}%", w.state.tire.condition * 100.0)),
            join(&|w| format!("{:.2}", w.state.tire.tread_mm.max(0.0))),
            if ws.iter().any(|w| w.state.tire.aquaplaning > 0.2) {
                " · AQUAPLANING"
            } else {
                ""
            }
        ),
        format!(
            "Brakes °C: {} · pads {} · fluid {:.0} °C",
            join(&|w| format!("{:.0}", w.state.brake.disc_c)),
            join(&|w| format!("{:.0}%", w.state.brake.factor * 100.0)),
            ws.iter().map(|w| w.state.brake.fluid_c).fold(0.0, f32::max)
        ),
        format!(
            "Camber {} ° · dampers {} °C",
            join(&|w| format!(
                "{:+.1}",
                w.state.lean.to_degrees() * if w.mount.x >= 0.0 { 1.0 } else { -1.0 }
            )),
            join(&|w| format!("{:.0}", w.state.damper_c))
        ),
    ];
    let mut engine = String::new();
    if let Some(d) = d {
        engine = format!("Engine power {:.0} %", d.state.health * 100.0);
    }
    if let Some(g) = dmg {
        engine.push_str(&format!(" · coolant {:.0} °C", g.coolant_c));
        if g.hits > 0 {
            let bent: Vec<String> = ws
                .iter()
                .filter(|w| w.state.bent_toe_deg.abs() > 0.05)
                .map(|w| format!("{:+.1}° toe", w.state.bent_toe_deg))
                .collect();
            out.push(format!(
                "Damage: {} dent{}, {:.0} kJ, radiator {:.0} %, {} piece{} off{}",
                g.dents.len(),
                if g.dents.len() == 1 { "" } else { "s" },
                g.energy_j / 1000.0,
                (1.0 - g.radiator) * 100.0,
                g.detached,
                if g.detached == 1 { "" } else { "s" },
                if bent.is_empty() {
                    String::new()
                } else {
                    format!(" · bent: {}", bent.join(", "))
                }
            ));
        }
    }
    if !engine.is_empty() {
        out.push(engine);
    }
    out
}

/// What a test drive wore out and broke.
fn car_report(world: &mut World, body: Entity) -> Vec<String> {
    let Ok(e) = world.get_entity(body) else {
        return Vec::new();
    };
    let Some(w) = e.get::<engine_vehicles::Wheels>() else {
        return Vec::new();
    };
    let ws = corners(w);
    let km = ws
        .iter()
        .map(|w| w.state.tire.distance_m)
        .fold(0.0, f32::max)
        / 1000.0;
    if km < 0.05 {
        return Vec::new();
    }
    let worn: f32 = ws.iter().map(|w| w.state.tire.worn_mm).fold(0.0, f32::max);
    let life = ws
        .iter()
        .filter_map(|w| w.state.tire.life_km())
        .fold(f32::MAX, f32::min);
    let mut out = vec![format!(
        "Last test drive: {km:.2} km · tread worn up to {:.3} mm{}",
        worn,
        if life < f32::MAX {
            format!(" (tyres last ≈ {:.0} km at this pace)", life)
        } else {
            String::new()
        }
    )];
    out.push(format!(
        "Pads left {} mm · discs peaked {} °C",
        ws.iter()
            .map(|w| format!("{:.2}", w.state.brake.pad_mm))
            .collect::<Vec<_>>()
            .join(" "),
        ws.iter()
            .map(|w| format!("{:.0}", w.state.brake.peak_c))
            .collect::<Vec<_>>()
            .join(" ")
    ));
    if let Some(d) = e.get::<engine_vehicles::drivetrain::Drivetrain>() {
        out.push(format!(
            "Engine ran {:.1} min ({:.0} s near the redline) · clutch took {:.0} kJ",
            d.state.run_s / 60.0,
            d.state.redline_s,
            d.state.clutch_j / 1000.0
        ));
    }
    if let Some(g) = e.get::<engine_vehicles::crash::CarDamage>()
        && g.hits > 0
    {
        out.push(format!(
            "Crash: {} dent{}, deepest {:.0} cm · radiator {:.0} % left · engine power {:.0} %",
            g.dents.len(),
            if g.dents.len() == 1 { "" } else { "s" },
            g.dents.iter().map(|d| d.depth).fold(0.0, f32::max) * 100.0,
            (1.0 - g.radiator) * 100.0,
            g.power() * 100.0
        ));
    }
    out
}

/// The test road while a car is out: wet, flooded, snowy or icy, everywhere on the ground.
pub fn road_system(
    flight: Res<Flight>,
    mut layers: ResMut<engine::world::SurfaceLayers>,
    mut weather: ResMut<engine::world::WeatherState>,
    mut applied: Local<Option<(usize, f32)>>,
) {
    let want = (flight.active() && flight.kind == CraftKind::Car).then_some(flight.road);
    match (want, *applied) {
        // Kept up every frame: the weather would otherwise dry or thaw it.
        (Some(r), prev) => {
            let (_, wet, water, snow, air) = ROADS[r.min(ROADS.len() - 1)];
            let cell = engine::world::SurfaceCell {
                wetness: wet,
                puddle_m: water,
                snow_m: snow,
                scorch: 0.0,
            };
            if layers.grid.default != cell || layers.grid.data.iter().any(|c| *c != cell) {
                layers.grid.data.fill(cell);
                layers.grid.default = cell;
            }
            let before = prev.map_or(weather.temperature_c, |p| p.1);
            if weather.temperature_c != air {
                weather.temperature_c = air;
            }
            *applied = Some((r, before));
        }
        (None, Some((_, air))) => {
            let cell = engine::world::SurfaceCell::default();
            layers.grid.data.fill(cell);
            layers.grid.default = cell;
            weather.temperature_c = air;
            *applied = None;
        }
        (None, None) => {}
    }
}

/// The force arrows of a flight: each lifting surface's lift (green) and drag (red, drawn
/// four times longer), from its centre of pressure, against the craft's weight.
#[derive(Component)]
pub struct ForceArrows;

/// Draw (or hide) the force arrows: one mesh each for lift and drag, rebuilt each frame.
#[allow(clippy::type_complexity)]
pub fn force_arrows(
    mut commands: Commands,
    flight: Res<Flight>,
    editor: Res<Editor>,
    bodies: Query<(&Transform, &engine_vehicles::Aircraft), Without<ForceArrows>>,
    mut arrows: Query<(Entity, &mut Transform), With<ForceArrows>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let found = flight
        .body
        .filter(|_| !flight.hide_arrows)
        .and_then(|b| bodies.get(b).ok());
    let Some((tf, aircraft)) = found else {
        for (e, _) in &arrows {
            commands.entity(e).despawn();
        }
        return;
    };
    let weight = (editor.stats.mass_kg * 9.81).max(100.0);
    let size = editor.stats.size.length().max(1.0);
    let mut lift = Mesh::default();
    let mut drag = Mesh::default();
    for s in &aircraft.surfaces {
        if s.water || s.state.lift_n == 0.0 && s.state.drag_n == 0.0 {
            continue;
        }
        let (sa, ca) = s.state.aoa.sin_cos();
        let rot = tf.rotation * s.rotation;
        let at = tf.rotation * s.position;
        let lift_dir = rot * Vec3::new(0.0, ca, -sa);
        let drag_dir = rot * Vec3::new(0.0, sa, ca);
        let r = (size * 0.004).clamp(0.01, 0.06);
        for (mesh, dir, n, k) in [
            (&mut lift, lift_dir, s.state.lift_n, 1.0),
            (&mut drag, drag_dir, s.state.drag_n, 6.0),
        ] {
            let len = n / weight * size * k;
            if len.abs() > 0.02 {
                let tip = at + dir * len;
                mesh.merge(&engine_vehicles::craft::mesh::shapes::rod(at, tip, r, 6));
                mesh.merge(&engine_vehicles::craft::mesh::shapes::rod(
                    tip,
                    tip + dir * len.signum() * r * 4.0,
                    r * 2.2,
                    6,
                ));
            }
        }
    }
    let ids: Vec<Entity> = arrows.iter().map(|(e, _)| e).collect();
    if ids.len() == 2 {
        for (_, mut t) in &mut arrows {
            t.translation = tf.translation;
        }
    } else {
        for e in ids {
            commands.entity(e).despawn();
        }
    }
    for (key, mesh, hex) in [
        ("vc/flight/lift", lift, 0x3ddc84u32),
        ("vc/flight/drag", drag, 0xff4d3d),
    ] {
        let h = meshes.insert_keyed(key, mesh);
        if arrows.iter().count() != 2 {
            let mut m = StandardMaterial::hex(hex);
            m.unlit = true;
            let mut mr = MeshRenderer::new(h, m);
            mr.cast_shadows = false;
            commands.spawn((ForceArrows, Transform::from_translation(tf.translation), mr));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use engine::core::time::{FixedTime, TimeSource};
    use engine::world::physics::{Collider, RigidBody, Velocity};
    use engine::world::{Water, WaterQuery, WaterSample};

    use super::*;

    /// The harbour basin's water, flat.
    struct Basin;
    impl WaterQuery for Basin {
        fn sample(&self, p: DVec3) -> Option<WaterSample> {
            let d = Vec2::new(p.x as f32, p.z as f32) - ground::BASIN_CENTER;
            (d.x.abs() < ground::BASIN_HALF.x && d.y.abs() < ground::BASIN_HALF.y).then_some(
                WaterSample {
                    surface_height: ground::WATER_Y as f64,
                    depth: ground::BASIN_DEPTH,
                    velocity: Vec3::ZERO,
                    normal: Vec3::Y,
                },
            )
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(engine::world::WorldPlugin);
        app.add_plugins((
            engine_physics::PhysicsPlugin,
            engine_vehicles::VehiclesPlugin,
        ));
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.world.resource_mut::<FixedTime>().set_hz(60.0);
        app.insert_resource(Water(Arc::new(Basin)));
        // Solid ground at y = 0 everywhere but the basin, and its floor.
        let (c, h) = (ground::BASIN_CENTER, ground::BASIN_HALF);
        for (x0, x1, z0, z1) in [
            (-3000.0, c.x - h.x, -3000.0, 3000.0),
            (c.x + h.x, 3000.0, -3000.0, 3000.0),
            (c.x - h.x, c.x + h.x, -3000.0, c.y - h.y),
            (c.x - h.x, c.x + h.x, c.y + h.y, 3000.0),
        ] {
            let half = Vec3::new((x1 - x0) * 0.5, 1.0, (z1 - z0) * 0.5);
            app.world.spawn((
                Transform::from_xyz(((x0 + x1) * 0.5) as f64, -1.0, ((z0 + z1) * 0.5) as f64),
                RigidBody::fixed(),
                Collider::cuboid(half),
            ));
        }
        app.world.spawn((
            Transform::from_xyz(
                c.x as f64,
                (ground::WATER_Y - ground::BASIN_DEPTH - 1.0) as f64,
                c.y as f64,
            ),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(h.x, 1.0, h.y)),
        ));
        app
    }

    fn spawn(app: &mut App, preset: &str) -> Entity {
        let ed = Editor::new(preset);
        let at = ground::start_of(&ed.design).as_dvec3() + DVec3::Y * (ed.lift as f64 + 0.02);
        let body = {
            let mut commands = app.world.commands();
            craft::compile::spawn(&mut commands, &ed.design, Transform::from_translation(at))
        };
        app.world.flush();
        body
    }

    fn pose(app: &App, e: Entity) -> (Transform, f32) {
        let tf = *app.world.get::<Transform>(e).unwrap();
        let v = app
            .world
            .get::<Velocity>(e)
            .map_or(0.0, |v| v.linear.length());
        (tf, v)
    }

    fn step(app: &mut App, seconds: f32, mut each: impl FnMut(&mut App)) {
        for _ in 0..(seconds * 60.0) as usize {
            each(app);
            app.update();
        }
    }

    /// How far (x, z) is from the course's centre line, metres.
    fn off_line(course: &ground::Course, p: Vec2) -> f32 {
        let c = course.center;
        let dz = (p.y - c.y).abs() - course.half_straight;
        if dz <= 0.0 {
            ((p.x - c.x).abs() - course.radius).abs()
        } else {
            let end = Vec2::new(c.x, c.y + (p.y - c.y).signum() * course.half_straight);
            (p.distance(end) - course.radius).abs()
        }
    }

    #[test]
    fn courses_run_clockwise_from_their_start() {
        for course in [ground::TRACK, ground::BOAT_LOOP] {
            let pts = course.points(3.0);
            assert!(pts.len() > 100);
            let s = course.start();
            assert!(off_line(&course, s) < 0.5);
            // From the start the course runs north (−Z) along the west straight.
            let a = course.look_ahead(s, 30.0);
            assert!(
                (a.x - s.x).abs() < 0.5 && a.y < s.y - 25.0,
                "{a:?} from {s:?}"
            );
            for p in &pts {
                assert!(off_line(&course, *p) < 0.05, "{p:?}");
            }
        }
        // The circuit and the basin loop stay clear of the runway and of each other.
        const {
            assert!(
                ground::TRACK.center.x - ground::TRACK.radius - ground::TRACK_HALF_WIDTH > 60.0
            );
            let basin_east = ground::BASIN_CENTER.x + ground::BASIN_HALF.x;
            assert!(basin_east < -ground::RUNWAY_HALF_WIDTH - 60.0);
            let b = ground::BOAT_LOOP;
            assert!(b.center.x + b.radius < basin_east - 40.0);
            assert!(
                b.center.y + b.half_straight + b.radius
                    < ground::BASIN_CENTER.y + ground::BASIN_HALF.y - 40.0
            );
        }
    }

    #[test]
    fn the_test_driver_laps_the_circuit_on_the_tarmac() {
        let mut app = app();
        let car = spawn(&mut app, "coupe");
        step(&mut app, 1.0, |_| {});
        let mut travelled = 0.0;
        let mut worst = 0.0f32;
        let mut last = pose(&app, car).0.translation;
        step(&mut app, 70.0, |app| {
            let (tf, v) = pose(app, car);
            let (steer, throttle, brake) = drive_lap(&tf, v);
            let mut c = app.world.get_mut::<VehicleControls>(car).unwrap();
            c.steer = steer;
            c.throttle = throttle;
            c.brake = brake;
            let p = tf.translation;
            travelled += (p - last).length();
            last = p;
            let off = off_line(&ground::TRACK, Vec2::new(p.x as f32, p.z as f32));
            worst = worst.max(off);
        });
        println!("coupe: {travelled:.0} m round the circuit, at most {worst:.1} m off the line");
        assert!(travelled > 1_500.0, "only {travelled:.0} m");
        // Inside the white lines all the way round.
        assert!(worst < 4.0, "ran {worst:.1} m off the centre line");
    }

    #[test]
    fn the_buggy_clears_the_kicker_and_lands_on_its_wheels() {
        let mut app = app();
        let car = spawn(&mut app, "buggy");
        let site = pose(&app, car).0.translation;
        spawn_kicker(&mut app.world, DVec3::new(site.x, 0.0, site.z));
        let v = JUMP_KMH / 3.6;
        app.world.entity_mut(car).insert(Velocity {
            linear: Vec3::NEG_Z * v,
            angular: Vec3::ZERO,
        });
        engine_vehicles::wheels::set_rolling(&mut app.world, car, v);
        let (mut air, mut top, mut worst_pitch, mut worst_roll) = (0.0f32, 0.0f64, 0.0f32, 0.0f32);
        step(&mut app, 8.0, |app| {
            let (tf, v) = pose(app, car);
            let w = app.world.get::<engine_vehicles::Wheels>(car).unwrap();
            let airborne = w.wheels.iter().all(|w| !w.state.grounded);
            let (steer, throttle, brake) = drive_jump(&tf, v, airborne, site);
            if airborne {
                air += 1.0 / 60.0;
            }
            top = top.max(tf.translation.y - site.y);
            let pitch = (tf.rotation * Vec3::NEG_Z).y.asin();
            let roll = (tf.rotation * Vec3::X).y.asin();
            worst_pitch = worst_pitch.max(pitch.abs());
            worst_roll = worst_roll.max(roll.abs());
            let mut c = app.world.get_mut::<VehicleControls>(car).unwrap();
            c.steer = steer;
            c.throttle = throttle;
            c.brake = brake;
        });
        let (tf, _) = pose(&app, car);
        let up = (tf.rotation * Vec3::Y).y;
        println!(
            "buggy jump: {air:.2} s in the air, {top:.2} m up, pitch at most {:.0}°, roll {:.0}°, \
             ends {:.0} m on, upright {up:.2}",
            worst_pitch.to_degrees(),
            worst_roll.to_degrees(),
            site.z - tf.translation.z
        );
        assert!(air > 0.6, "only {air:.2} s in the air");
        assert!(
            worst_pitch < 0.6,
            "pitched {:.0}°",
            worst_pitch.to_degrees()
        );
        assert!(up > 0.95, "not back on its wheels");
    }

    #[test]
    fn the_speedboat_floats_and_loops_the_basin() {
        let mut app = app();
        let boat = spawn(&mut app, "speedboat");
        step(&mut app, 6.0, |_| {});
        let (tf, v) = pose(&app, boat);
        let y = tf.translation.y as f32;
        println!(
            "speedboat afloat at y {y:.2} (water {}), {v:.2} m/s",
            ground::WATER_Y
        );
        assert!(
            (y - ground::WATER_Y).abs() < 1.5 && v < 1.0,
            "not floating: y {y:.2}, {v:.2} m/s"
        );
        let up = (tf.rotation * Vec3::Y).y;
        assert!(up > 0.95, "listing: up {up:.2}");
        let start = tf.translation;
        let mut worst = 0.0f32;
        let mut top = 0.0f32;
        step(&mut app, 60.0, |app| {
            let (tf, v) = pose(app, boat);
            let (rudder, throttle) = helm_loop(&tf, v);
            let mut c = app.world.get_mut::<VehicleControls>(boat).unwrap();
            c.yaw = rudder;
            c.steer = rudder;
            c.throttle = throttle;
            let p = tf.translation;
            worst = worst.max(off_line(
                &ground::BOAT_LOOP,
                Vec2::new(p.x as f32, p.z as f32),
            ));
            top = top.max(v);
        });
        let (tf, _) = pose(&app, boat);
        let moved = (tf.translation - start).length();
        println!(
            "speedboat: top speed {:.0} kn, at most {worst:.0} m off its loop, {moved:.0} m from the start",
            top * 1.944
        );
        assert!(top > 8.0, "top speed only {top:.1} m/s");
        assert!(worst < 15.0, "wandered {worst:.0} m off its loop");
        let d = Vec2::new(tf.translation.x as f32, tf.translation.z as f32) - ground::BASIN_CENTER;
        assert!(
            d.x.abs() < ground::BASIN_HALF.x && d.y.abs() < ground::BASIN_HALF.y,
            "left the basin: {d:?}"
        );
    }

    /// The splashdown capsule rides upright in the basin on its airbags.
    #[test]
    fn the_splashdown_capsule_floats_upright() {
        let mut app = app();
        let boat = spawn(&mut app, "splashdown_capsule");
        step(&mut app, 10.0, |_| {});
        let (tf, v) = pose(&app, boat);
        let y = tf.translation.y as f32;
        let up = (tf.rotation * Vec3::Y).y;
        println!(
            "capsule afloat at y {y:.2} (water {}), {v:.2} m/s, up {up:.2}",
            ground::WATER_Y
        );
        assert!(
            (y - ground::WATER_Y).abs() < 2.5 && v < 1.0,
            "not floating: y {y:.2}, {v:.2} m/s"
        );
        assert!(up > 0.9, "capsized: up {up:.2}");
    }

    /// Pull-up test: an airliner rebuilt in steel, started fast and high with the stick
    /// hauled back, breaks its wings off in the pull and loses their lift; the aluminium
    /// one pulls as hard and holds.
    #[test]
    fn a_steel_airliner_pulled_hard_loses_its_wings() {
        let pull = |steel: bool| {
            let mut app = app();
            let mut ed = Editor::new("twin_jet");
            if steel {
                ed.edit(|d| *d = craft::structure::built_in(d, "ss304l"));
            }
            let stall = ed.stats.number("stall_mps").unwrap_or(60.0);
            let v = stall * AIR_SPEEDS[2].0;
            let at = ground::start_of(&ed.design).as_dvec3() + DVec3::Y * 600.0;
            let body = {
                let mut commands = app.world.commands();
                craft::compile::spawn(&mut commands, &ed.design, Transform::from_translation(at))
            };
            app.world.flush();
            app.world.entity_mut(body).insert(Velocity {
                linear: Vec3::NEG_Z * v,
                angular: Vec3::ZERO,
            });
            app.insert_resource(ed);
            app.insert_resource(Flight {
                body: Some(body),
                kind: CraftKind::Plane,
                rotated: true,
                rotate_at: stall * 1.15,
                hold_y: Some(at.y),
                air_v: v,
                pull: true,
                ..Default::default()
            });
            app.add_systems(Update, (pilot, crate::breakup::breakup).chain());
            step(&mut app, 7.0, |_| {});
            let f = app.world.resource::<Flight>();
            let gone = app
                .world
                .get::<engine_vehicles::Aircraft>(body)
                .map_or(0, |a| a.surfaces.iter().filter(|s| s.span < 1e-3).count());
            println!(
                "steel {steel}: broke at {:?} g, {gone} surfaces gone",
                f.broke
            );
            (f.broke, gone)
        };
        let (broke, gone) = pull(true);
        let g = broke.expect("the steel wings held");
        assert!(g > 2.0 && g < 5.0, "broke at {g:.1} g");
        assert!(gone >= 2, "only {gone} surfaces lost");
        let (held, _) = pull(false);
        assert!(held.is_none(), "the aluminium airliner broke at {held:?} g");
    }

    /// The floatplane starts on the basin and rides level on its pontoons, its propeller
    /// clear of the water, and taxis on them.
    #[test]
    fn the_floatplane_rides_on_its_floats() {
        let mut app = app();
        let plane = spawn(&mut app, "floatplane");
        step(&mut app, 8.0, |_| {});
        let (tf, v) = pose(&app, plane);
        let y = tf.translation.y as f32;
        let up = (tf.rotation * Vec3::Y).y;
        let pitch = (tf.rotation * Vec3::NEG_Z).y.asin().to_degrees();
        println!(
            "floatplane afloat at y {y:.2} (water {}), {v:.2} m/s, up {up:.3}, pitch {pitch:.1}°",
            ground::WATER_Y
        );
        // Its body rides high: the pontoons hang under it on their struts.
        let vy = app.world.get::<Velocity>(plane).map_or(0.0, |v| v.linear.y);
        assert!(
            (y - ground::WATER_Y) < 2.5 && y > ground::WATER_Y && vy.abs() < 0.3,
            "not floating: y {y:.2}, {vy:.2} m/s up"
        );
        assert!(
            up > 0.97 && pitch.abs() < 6.0,
            "not level: up {up:.3}, pitch {pitch:.1}°"
        );
        let start = tf.translation;
        step(&mut app, 12.0, |app| {
            let mut c = app.world.get_mut::<VehicleControls>(plane).unwrap();
            c.throttle = 0.35;
        });
        let (tf, v) = pose(&app, plane);
        let moved = (tf.translation - start).length();
        let up = (tf.rotation * Vec3::Y).y;
        println!("floatplane taxied {moved:.0} m, {v:.1} m/s, up {up:.3}");
        assert!(moved > 20.0, "only moved {moved:.1} m");
        assert!(up > 0.9, "capsized taxiing: up {up:.2}");
    }

    /// The levium skiff hangs weightless on its field where it starts, rises when the field
    /// is turned up and holds a height with the test pilot's loop.
    #[test]
    fn the_levium_skiff_floats_on_its_field() {
        let mut app = app();
        let skiff = spawn(&mut app, "levium_skiff");
        let y0 = pose(&app, skiff).0.translation.y;
        step(&mut app, 4.0, |_| {});
        let ag = *app
            .world
            .get::<craft::compile::Antigravity>(skiff)
            .expect("no antigravity");
        println!(
            "skiff: {:.1} t of lift, balanced at {:.2} of the field",
            ag.lift_kg / 1000.0,
            ag.balance
        );
        assert!(ag.balance > 0.3 && ag.balance < 0.99, "{}", ag.balance);
        let (tf, v) = pose(&app, skiff);
        assert!(
            (tf.translation.y - y0).abs() < 1.0 && v < 0.5,
            "drifted: {:.2} m, {v:.2} m/s",
            tf.translation.y - y0
        );
        step(&mut app, 5.0, |app| {
            app.world.get_mut::<VehicleControls>(skiff).unwrap().lift = 1.0;
        });
        let rise = pose(&app, skiff).0.translation.y - y0;
        println!("skiff rose {rise:.1} m with the field up");
        assert!(rise > 3.0, "rose only {rise:.1} m");
        let up = (pose(&app, skiff).0.rotation * Vec3::Y).y;
        assert!(up > 0.9, "tipped: up {up:.2}");
        // Engines ahead with the field back at balance: it cruises level.
        // The test pilot's loop: hold this height with the field, the nose level with
        // the elevators.
        let hold = pose(&app, skiff).0.translation.y as f32;
        let mut worst = 1.0f32;
        let mut t = 0.0;
        step(&mut app, 16.0, |app| {
            t += 1.0 / 60.0;
            let (tf, _) = pose(app, skiff);
            let v = *app.world.get::<Velocity>(skiff).unwrap();
            {
                let mut ag = app
                    .world
                    .get_mut::<craft::compile::Antigravity>(skiff)
                    .unwrap();
                let e = hold - tf.translation.y as f32;
                ag.level = (ag.balance * (1.0 + 0.04 * e - 0.12 * v.linear.y)).clamp(0.0, 1.0);
            }
            let mut c = app.world.get_mut::<VehicleControls>(skiff).unwrap();
            c.lift = 0.0;
            c.throttle = if t < 4.0 { 0.0 } else { 0.8 };
            c.pitch = level_pitch(&tf, v.angular);
            worst = worst.min((tf.rotation * Vec3::Y).y);
        });
        let vel = app.world.get::<Velocity>(skiff).unwrap().linear;
        let v = vel.length();
        println!(
            "skiff cruising at {v:.1} m/s (climbing {:.1}), worst up {worst:.2}",
            vel.y
        );
        assert!(worst > 0.9, "pitched over: up {worst:.2}");
    }

    /// The propeller plane takes off down the runway and climbs out along its line, not
    /// drifting off over the basin.
    #[test]
    fn the_prop_plane_climbs_out_along_the_runway() {
        let mut app = app();
        let stall = Editor::new("prop_plane").stats.number("stall_mps");
        let rotate_at = stall.map_or(28.0, |v| v * 1.15);
        let plane = spawn(&mut app, "prop_plane");
        step(&mut app, 0.5, |_| {});
        let mut rotated = false;
        let mut worst = 0.0f32;
        let mut trim = Vec2::ZERO;
        step(&mut app, 45.0, |app| {
            let (tf, v) = pose(app, plane);
            rotated |= v > rotate_at;
            let w = *app.world.get::<Velocity>(plane).unwrap();
            let slip = app
                .world
                .get::<engine_vehicles::VehicleTelemetry>(plane)
                .map_or(0.0, |t| t.sideslip_deg);
            let (pitch, roll, yaw) = fly_runway(
                &tf,
                w.linear,
                w.angular,
                slip,
                rotated,
                &mut trim,
                1.0 / 60.0,
            );
            let mut c = app.world.get_mut::<VehicleControls>(plane).unwrap();
            c.throttle = 1.0;
            c.pitch = pitch;
            c.steer = roll;
            c.yaw = yaw;
            worst = worst.max(tf.translation.x.abs() as f32);
        });
        let (tf, v) = pose(&app, plane);
        let fwd = tf.rotation * Vec3::NEG_Z;
        let heading = fwd.x.atan2(-fwd.z).to_degrees();
        // The ground track, not the nose: in the breeze the plane crabs into the wind.
        let w = app.world.get::<Velocity>(plane).unwrap().linear;
        let track = w.x.atan2(-w.z).to_degrees();
        println!(
            "prop plane: {:.0} m up at {:.0} m/s, {:.0} m down range, track {track:.1}°, heading {heading:.1}°, at most {worst:.1} m off the line",
            tf.translation.y, v, -tf.translation.z
        );
        assert!(tf.translation.y > 20.0, "only {:.0} m up", tf.translation.y);
        assert!(worst < 12.0, "drifted {worst:.0} m off the runway line");
        assert!(track.abs() < 4.0, "tracking {track:.0}° off the runway");
        assert!(heading.abs() < 12.0, "heading {heading:.0}°");
    }
}
