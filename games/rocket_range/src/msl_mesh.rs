//! The Mars lander's looks ([`rocket_range::mars::msl_design`]): the 70° sphere-cone heat
//! shield under its tiles, the conical backshell with its thrusters, balance masses and
//! parachute cone, the descent stage (a frame of tanks and gold blankets with its eight
//! engines in four pairs, radar and the bridle device), and a six-wheeled rover on
//! rocker-bogies with its mast, high-gain antenna, arm and power source. Each part's pieces
//! hang under the part's entity, so they fall away with it; the wheels swing down from
//! under the body as the rover's legs deploy, and the mast stands up once it is down.

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef};
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{orient, placed, rbox, rbox_rot, revolve, rod};
use engine_vehicles::models::aircraft::toolkit::{merged, transformed};
use engine_vehicles::rocket::{Rocket, RocketPart};
use rocket_range::mars::{self, MarsLanding, WHEEL_AT, WHEEL_RADIUS_M, WHEEL_STOWED, part};

/// A part already given its pieces.
#[derive(Component)]
pub struct MslDressed;

/// A wheel's pieces: which wheel (they swing from folded to down with the rover's legs).
#[derive(Component)]
pub struct MslWheel(pub usize);

/// The rover's mast, standing up from folded on the deck about its foot.
#[derive(Component)]
pub struct MslMast;

/// The bridles between the descent stage and the rover, drawn while they hold it.
#[derive(Component)]
pub struct MslBridle(pub usize);

const WHITE: u32 = 0xe9e7e1;
const SHELL: u32 = 0xdcd8cc;
const DARK: u32 = 0x2a2a2d;
const ORANGE: u32 = 0xc9692c;
const SEG: usize = 72;

/// Where the mast pivots on the deck, from the rover's body centre, and how long it is.
const MAST_FOOT: Vec3 = Vec3::new(0.52, 0.32, -0.62);
const MAST_LEN: f32 = 1.1;

struct Piece {
    mat: Mat,
    mesh: Mesh,
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Fixed,
    Wheel(usize),
    Mast,
}

fn fixed(mat: Mat, mesh: Mesh) -> Piece {
    Piece {
        mat,
        mesh,
        kind: Kind::Fixed,
    }
}

/// A body of revolution about +Y whose faces point away from `inside` (a point on the axis).
fn shell(profile: &[(f32, f32)], inside: f32, crease: f32) -> Mesh {
    let mut m = revolve(profile, SEG, 0.0, crease);
    orient(&mut m, |p| Vec3::new(p.x, p.y - inside, p.z));
    m
}

/// The same, faces toward the axis (an inner wall seen from inside).
fn inner(profile: &[(f32, f32)], inside: f32, crease: f32) -> Mesh {
    let mut m = revolve(profile, SEG, 0.0, crease);
    orient(&mut m, |p| -Vec3::new(p.x, p.y - inside, p.z));
    m
}

// ---------------------------------------------------------------- heat shield

/// The 70° sphere-cone's face, (y, r) from the nose (part frame: nose at −0.4).
fn shield_face() -> Vec<(f32, f32)> {
    let rn = 1.125f32;
    let base = -0.4f32;
    let mut out = Vec::new();
    for k in 0..=6 {
        let phi = (20.0f32 * k as f32 / 6.0).to_radians();
        out.push((base + rn * (1.0 - phi.cos()), rn * phi.sin()));
    }
    let (y0, r0) = *out.last().unwrap();
    let slope = 20f32.to_radians().tan();
    for k in 1..=8 {
        let r = r0 + (2.17 - r0) * k as f32 / 8.0;
        out.push((y0 + (r - r0) * slope, r));
    }
    // The shoulder: a round from the cone's edge up to the rim.
    let (ys, rs) = *out.last().unwrap();
    let rho = 0.12f32;
    let (s20, c20) = (20f32.to_radians().sin(), 20f32.to_radians().cos());
    let (rc, yc) = (rs - rho * s20, ys + rho * c20);
    for k in 1..=8 {
        let th = (-70.0 + 160.0 * k as f32 / 8.0).to_radians();
        out.push((yc + rho * th.sin(), rc + rho * th.cos()));
    }
    out
}

fn heat_shield() -> Vec<Piece> {
    let face = shield_face();
    let (rim_y, rim_r) = *face.last().unwrap();
    let mut front = face.clone();
    front.push((rim_y + 0.05, rim_r));
    let mut pieces = vec![fixed(Mat::Ablator, shell(&front, 3.0, 25.0))];
    // The back: the carrier structure, a cone parallel to the face, and its rim ring.
    let mut back: Vec<(f32, f32)> = face
        .iter()
        .filter(|(_, r)| *r > 0.3 && *r < 2.1)
        .map(|&(y, r)| (y + 0.09, r))
        .collect();
    back.insert(0, (back[0].0, 0.0));
    back.push((rim_y + 0.05, 2.12));
    back.push((rim_y + 0.05, rim_r));
    back.reverse();
    pieces.push(fixed(Mat::Satin(0x3b3a38), inner(&back, -3.0, 25.0)));
    // Radial stiffeners and the separation fittings on the back.
    let mut ribs = Vec::new();
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let slope = 20f32.to_radians().tan();
        let at = |r: f32| d * r + Vec3::Y * (-0.332 + (r - 0.385) * slope + 0.12);
        ribs.push(rod(at(0.45), at(2.05), 0.025, 6));
    }
    for k in 0..4 {
        let a = (k as f32 + 0.5) / 4.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        ribs.push(rbox(
            d * 1.9 + Vec3::Y * 0.32,
            Vec3::new(0.07, 0.06, 0.07),
            0.02,
        ));
    }
    pieces.push(fixed(Mat::Gunmetal, merged(ribs)));
    pieces
}

// ---------------------------------------------------------------- backshell

/// The backshell's outside, (y, r) in its part frame (rim at −1.075, top at 1.075).
fn backshell_profile() -> Vec<(f32, f32)> {
    vec![
        (-1.075, 2.235),
        (-1.04, 2.24),
        (-1.0, 2.2),
        (0.415, 1.0),
        (0.44, 0.99),
        (0.96, 0.78),
        (0.99, 0.72),
        (1.06, 0.5),
        (1.075, 0.0),
    ]
}

fn backshell() -> Vec<Piece> {
    let prof = backshell_profile();
    let mut pieces = vec![fixed(Mat::Satin(SHELL), shell(&prof, 0.0, 12.0))];
    // Gold blankets inside, seen once the descent stage has dropped out of it.
    let inside: Vec<(f32, f32)> = prof
        .iter()
        .map(|&(y, r)| (y - 0.02, (r - 0.04).max(0.0)))
        .collect();
    pieces.push(fixed(Mat::Gold, inner(&inside, 0.0, 12.0)));
    // Seams: a band at the cone's break and rings of fasteners at the rim.
    let mut bands = vec![
        shell(&[(0.40, 1.012), (0.455, 1.0)], 0.0, 60.0),
        shell(&[(-1.075, 2.25), (-1.0, 2.215)], 0.0, 60.0),
    ];
    // The cruise stage's interface ring on top and the parachute's closeout.
    bands.push(shell(&[(0.97, 0.76), (1.0, 0.76), (1.0, 0.7)], 0.0, 30.0));
    pieces.push(fixed(Mat::Aluminium, merged(bands)));
    // Panel lines down the cone.
    let mut lines = Vec::new();
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        lines.push(rod(
            d * 2.205 + Vec3::Y * -0.99,
            d * 1.012 + Vec3::Y * 0.405,
            0.008,
            4,
        ));
    }
    pieces.push(fixed(Mat::Satin(0xa9a598), merged(lines)));
    pieces
}

/// A cluster of four attitude thrusters on the backshell's side (part frame at its centre;
/// the shell faces ±Z there).
fn rcs(side: f32) -> Vec<Piece> {
    let out = Vec3::Z * side;
    let mut body = vec![rbox(out * 0.02, Vec3::new(0.14, 0.11, 0.05), 0.02)];
    let mut bells = Vec::new();
    for (dx, dy) in [(-0.07, 0.05), (0.07, 0.05), (-0.07, -0.05), (0.07, -0.05)] {
        let base = Vec3::new(dx, dy, 0.0) + out * 0.06;
        bells.push(rod(base, base + out * 0.06, 0.018, 8));
    }
    body.push(rbox(
        out * 0.0 - Vec3::Y * 0.14,
        Vec3::new(0.05, 0.04, 0.03),
        0.01,
    ));
    vec![
        fixed(Mat::Satin(0x8d8c87), merged(body)),
        fixed(Mat::Niobium, merged(bells)),
    ]
}

/// The six tungsten entry balance masses in a row on the backshell's skin (the part sits
/// inside, where its mass trims the aeroshell; they are drawn where they ride).
fn balance_masses() -> Vec<Piece> {
    let mut m = Vec::new();
    for k in 0..6 {
        let a = (-0.16 + 0.064 * k as f32).clamp(-0.2, 0.2);
        let r = 2.08;
        let c = Vec3::new(r * a.cos(), 0.0, r * a.sin()) - Vec3::X * mars::EBM_AT[0];
        m.push(rbox_rot(
            c,
            Vec3::new(0.05, 0.11, 0.055),
            0.01,
            Quat::from_rotation_y(-a),
        ));
    }
    vec![fixed(Mat::Gunmetal, merged(m))]
}

/// The parachute's mortar canister under its closeout cone.
fn chute_pack() -> Vec<Piece> {
    vec![
        fixed(
            Mat::Satin(WHITE),
            shell(
                &[(-0.2, 0.45), (0.12, 0.45), (0.18, 0.38), (0.19, 0.0)],
                -1.0,
                30.0,
            ),
        ),
        fixed(Mat::Gold, shell(&[(-0.2, 0.47), (0.1, 0.47)], -1.0, 30.0)),
    ]
}

// ---------------------------------------------------------------- descent stage

fn descent_stage() -> Vec<Piece> {
    // The frame: an octagonal deck and its truss, around the rover's top.
    let mut frame = Vec::new();
    let ring = |r: f32, y: f32| -> Vec<Vec3> {
        (0..=8)
            .map(|k| {
                let a = (k as f32 + 0.5) / 8.0 * std::f32::consts::TAU;
                Vec3::new(r * a.cos(), y, r * a.sin())
            })
            .collect()
    };
    for (r, y) in [(1.28, -0.22), (1.28, 0.12), (0.62, 0.2)] {
        let pts = ring(r, y);
        for w in pts.windows(2) {
            frame.push(rod(w[0], w[1], 0.035, 6));
        }
    }
    let lo = ring(1.28, -0.22);
    let hi = ring(1.28, 0.12);
    let mid = ring(0.62, 0.2);
    for k in 0..8 {
        frame.push(rod(lo[k], hi[k], 0.03, 6));
        frame.push(rod(lo[k], hi[k + 1], 0.02, 6));
        frame.push(rod(hi[k], mid[k], 0.03, 6));
    }
    // The engine outriggers, out to the four pairs.
    let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    for (sx, sz) in corners {
        let c = Vec3::new(sx * 0.95, -0.17, sz * 0.95);
        frame.push(rod(c, Vec3::new(sx * 0.6, 0.15, sz * 0.6), 0.04, 6));
        frame.push(rod(c, Vec3::new(sx * 0.9, -0.2, sz * 0.2), 0.03, 6));
        frame.push(rod(c, Vec3::new(sx * 0.2, -0.2, sz * 0.9), 0.03, 6));
    }
    let mut pieces = vec![fixed(Mat::Aluminium, merged(frame))];
    // Gold-blanketed equipment boxes on the deck, and the deck plate.
    let mut boxes = Vec::new();
    for k in 0..4 {
        let a = (k as f32 + 0.5) / 4.0 * std::f32::consts::TAU + 0.39;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        boxes.push(rbox_rot(
            d * 0.98 + Vec3::Y * -0.04,
            Vec3::new(0.2, 0.13, 0.28),
            0.04,
            Quat::from_rotation_y(-a),
        ));
    }
    pieces.push(fixed(Mat::Gold, merged(boxes)));
    pieces.push(fixed(
        Mat::Satin(0x9a9893),
        shell(&[(0.18, 0.64), (0.22, 0.64), (0.22, 0.0)], -2.0, 30.0),
    ));
    // The radar: six small antennas on stalks, looking down and out.
    let mut radar = Vec::new();
    for k in 0..6 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU + 0.2;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        let at = d * 1.18 + Vec3::Y * -0.3;
        radar.push(rod(d * 1.25 + Vec3::Y * -0.2, at, 0.015, 5));
        let q = Quat::from_rotation_arc(Vec3::NEG_Y, (Vec3::NEG_Y * 2.0 + d).normalize());
        radar.push(placed(
            transformed(
                engine::render::mesh::cylinder(0.075, 0.075, 0.035, 14),
                Mat4::IDENTITY,
            ),
            q,
            at,
        ));
    }
    pieces.push(fixed(Mat::Satin(WHITE), merged(radar)));
    pieces
}

/// The three spherical propellant tanks and two pressurant tanks on top (tank part frame).
fn tanks() -> Vec<Piece> {
    let mut t = Vec::new();
    for k in 0..3 {
        let a = k as f32 / 3.0 * std::f32::consts::TAU + 0.5;
        let c = Vec3::new(0.52 * a.cos(), -0.02, 0.52 * a.sin());
        t.push(transformed(
            engine::render::mesh::uv_sphere(0.33, 22),
            Mat4::from_translation(c),
        ));
    }
    let mut p = Vec::new();
    for k in 0..2 {
        let a = k as f32 * std::f32::consts::PI + 1.55;
        let c = Vec3::new(0.62 * a.cos(), 0.0, 0.62 * a.sin());
        p.push(transformed(
            engine::render::mesh::uv_sphere(0.2, 18),
            Mat4::from_translation(c),
        ));
    }
    vec![
        fixed(Mat::Gold, merged(t)),
        fixed(Mat::Stainless, merged(p)),
    ]
}

/// A pair of landing engines (part frame).
fn engine_pair(index: usize) -> Vec<Piece> {
    let k = mars::part::ENGINES
        .iter()
        .position(|&e| e as usize == index)
        .unwrap_or(0);
    let (sx, sz) = ([1.0f32, -1.0, -1.0, 1.0][k], [1.0f32, 1.0, -1.0, -1.0][k]);
    let across = Vec3::new(-sz, 0.0, sx).normalize() * 0.13;
    let mut bells = Vec::new();
    let mut heads = Vec::new();
    for s in [-1.0, 1.0] {
        let c = across * s;
        heads.push(rod(c + Vec3::Y * 0.02, c + Vec3::Y * 0.16, 0.055, 12));
        bells.push(shell(
            &[(-0.25, 0.09), (-0.12, 0.06), (0.0, 0.035), (0.02, 0.035)],
            0.3,
            40.0,
        ));
        let last = bells.len() - 1;
        let m = std::mem::take(&mut bells[last]);
        bells[last] = transformed(m, Mat4::from_translation(c));
    }
    heads.push(rbox(Vec3::Y * 0.2, Vec3::new(0.2, 0.04, 0.08), 0.02));
    vec![
        fixed(Mat::Niobium, merged(bells)),
        fixed(Mat::Gunmetal, merged(heads)),
    ]
}

/// The bridle and umbilical device: a drum under the stage's middle.
fn bridle_device() -> Vec<Piece> {
    vec![fixed(
        Mat::Gunmetal,
        merged([
            rod(
                Vec3::new(-0.2, 0.0, 0.0),
                Vec3::new(0.2, 0.0, 0.0),
                0.12,
                16,
            ),
            rbox(Vec3::Y * 0.06, Vec3::new(0.26, 0.03, 0.18), 0.01),
        ]),
    )]
}

// ---------------------------------------------------------------- rover

fn rover() -> Vec<Piece> {
    let mut pieces = Vec::new();
    // The warm electronics box: white sides, a deck on top.
    pieces.push(fixed(
        Mat::Satin(WHITE),
        rbox(Vec3::ZERO, Vec3::new(0.74, 0.27, 1.02), 0.04),
    ));
    pieces.push(fixed(
        Mat::Aluminium,
        rbox(Vec3::Y * 0.29, Vec3::new(0.78, 0.025, 1.08), 0.01),
    ));
    // The power source at the back, tipped down: a finned drum between two white heat
    // exchangers.
    let rtg_at = Vec3::new(0.0, 0.18, 1.26);
    let tip = Quat::from_rotation_x(-0.55);
    let mut rtg = vec![placed(
        transformed(
            engine::render::mesh::cylinder(0.2, 0.2, 0.62, 20),
            Mat4::IDENTITY,
        ),
        tip,
        rtg_at,
    )];
    for k in 0..8 {
        let a = k as f32 / 8.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        rtg.push(placed(
            rbox(d * 0.29, Vec3::new(0.09, 0.3, 0.012).abs(), 0.005),
            tip * Quat::from_rotation_y(-a),
            rtg_at,
        ));
    }
    pieces.push(fixed(Mat::Gunmetal, merged(rtg)));
    pieces.push(fixed(
        Mat::Satin(WHITE),
        merged([
            rbox_rot(
                Vec3::new(0.45, 0.12, 1.15),
                Vec3::new(0.18, 0.2, 0.02),
                0.01,
                tip,
            ),
            rbox_rot(
                Vec3::new(-0.45, 0.12, 1.15),
                Vec3::new(0.18, 0.2, 0.02),
                0.01,
                tip,
            ),
        ]),
    ));
    // The high-gain antenna: a hexagonal plate on a gimbal, and the low-gain and UHF masts.
    let hga_at = Vec3::new(-0.42, 0.52, -0.25);
    let mut hga = vec![rod(Vec3::new(-0.42, 0.3, -0.25), hga_at, 0.04, 8)];
    hga.push(placed(
        transformed(
            engine::render::mesh::cylinder(0.3, 0.3, 0.03, 6),
            Mat4::IDENTITY,
        ),
        Quat::from_rotation_x(0.9),
        hga_at + Vec3::new(0.0, 0.08, 0.05),
    ));
    hga.push(rod(
        Vec3::new(-0.6, 0.3, 0.6),
        Vec3::new(-0.6, 0.62, 0.6),
        0.03,
        8,
    ));
    hga.push(rod(
        Vec3::new(0.62, 0.3, 0.75),
        Vec3::new(0.62, 0.48, 0.75),
        0.05,
        10,
    ));
    pieces.push(fixed(Mat::Satin(0xcfccc4), merged(hga)));
    // The arm, folded across the front with its turret of tools.
    let arm = vec![
        rod(
            Vec3::new(0.6, 0.0, -1.1),
            Vec3::new(-0.5, 0.0, -1.12),
            0.06,
            10,
        ),
        rod(
            Vec3::new(-0.5, 0.0, -1.12),
            Vec3::new(0.3, -0.12, -1.22),
            0.05,
            10,
        ),
        rbox(
            Vec3::new(0.62, 0.0, -1.06),
            Vec3::new(0.08, 0.1, 0.08),
            0.02,
        ),
    ];
    pieces.push(fixed(Mat::Satin(WHITE), merged(arm)));
    pieces.push(fixed(
        Mat::Gunmetal,
        merged([
            rbox(
                Vec3::new(0.35, -0.13, -1.26),
                Vec3::new(0.14, 0.12, 0.1),
                0.03,
            ),
            rod(
                Vec3::new(0.35, -0.25, -1.26),
                Vec3::new(0.35, -0.4, -1.26),
                0.02,
                8,
            ),
        ]),
    ));
    // The rocker pivots on the body's sides.
    let mut pivots = Vec::new();
    for s in [-1.0f32, 1.0] {
        pivots.push(rod(
            Vec3::new(s * 0.74, -0.05, -0.15),
            Vec3::new(s * 0.9, -0.05, -0.15),
            0.07,
            12,
        ));
    }
    pieces.push(fixed(Mat::Gunmetal, merged(pivots)));
    // The mast: folded along the deck until the rover stands it up.
    let mut mast = vec![rod(Vec3::ZERO, Vec3::Y * MAST_LEN, 0.05, 10)];
    mast.push(rbox(
        Vec3::Y * (MAST_LEN + 0.12),
        Vec3::new(0.16, 0.12, 0.13),
        0.02,
    ));
    let mut lenses = vec![
        rod(
            Vec3::new(-0.06, MAST_LEN + 0.14, -0.13),
            Vec3::new(-0.06, MAST_LEN + 0.14, -0.17),
            0.035,
            12,
        ),
        rod(
            Vec3::new(0.06, MAST_LEN + 0.12, -0.13),
            Vec3::new(0.06, MAST_LEN + 0.12, -0.16),
            0.025,
            12,
        ),
    ];
    lenses.push(rod(
        Vec3::new(0.0, MAST_LEN + 0.03, -0.13),
        Vec3::new(0.0, MAST_LEN + 0.03, -0.15),
        0.02,
        10,
    ));
    for (mat, mesh) in [
        (Mat::Satin(WHITE), merged(mast)),
        (Mat::Glass, merged(lenses)),
    ] {
        pieces.push(Piece {
            mat,
            mesh,
            kind: Kind::Mast,
        });
    }
    pieces
}

/// A wheel with its leg (wheel part frame, at its centre): an aluminium drum with chevron
/// grousers and a dark hub, and the strut up to the rocker or bogie.
fn wheel(k: usize) -> Vec<Piece> {
    let side = if WHEEL_AT[k][0] < 0.0 { -1.0f32 } else { 1.0 };
    let r = WHEEL_RADIUS_M;
    let w = 0.2f32;
    // About the X axis: a drum with lips.
    let x_axis = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let drum = shell(
        &[(-w, r * 0.86), (-w + 0.01, r), (w - 0.01, r), (w, r * 0.86)],
        0.0,
        40.0,
    );
    let drum = placed(drum, x_axis, Vec3::ZERO);
    let mut grousers = Vec::new();
    for g in 0..24 {
        let a = g as f32 / 24.0 * std::f32::consts::TAU;
        let q = Quat::from_rotation_x(a);
        for s in [-1.0f32, 1.0] {
            let c = q * Vec3::new(s * w * 0.5, 0.0, r + 0.008);
            let turn = q * Quat::from_rotation_y(s * 0.5);
            grousers.push(rbox_rot(c, Vec3::new(w * 0.52, 0.006, 0.01), 0.003, turn));
        }
    }
    let hub = placed(
        shell(&[(0.0, r * 0.86), (0.05, r * 0.5), (0.07, 0.0)], -0.5, 30.0),
        Quat::from_rotation_z(-side * std::f32::consts::FRAC_PI_2),
        Vec3::X * side * (w - 0.02),
    );
    // Rocker-bogie (deployed pose, body axes): each side's rocker turns on the body's side
    // pivot, its front arm down to the front wheel and its back arm to the bogie, which
    // carries the middle and rear wheels. Each wheel draws its own strut and arm.
    let rel = Vec3::from(WHEEL_AT[k]);
    let rocker = Vec3::new(side * 0.9, -0.05, -0.15);
    let bogie = Vec3::new(side * 1.12, -0.3, 0.6);
    let inner = Vec3::new(rel.x - side * (w + 0.04), rel.y, rel.z);
    let knee = Vec3::new(inner.x, -0.27, rel.z);
    let to = if rel.z < -0.5 { rocker } else { bogie };
    let local = |p: Vec3| p - rel;
    let mut parts = vec![
        // The axle stub into the hub, the strut up to the knee, the arm to its pivot.
        rod(local(inner), Vec3::X * -side * 0.02, 0.035, 8),
        rod(local(inner), local(knee), 0.042, 10),
        rbox(local(knee), Vec3::splat(0.055), 0.015),
        rod(local(knee), local(to), 0.045, 10),
    ];
    if rel.z.abs() < 0.5 {
        // The middle wheel draws the rocker's back arm and the bogie's pivot as well.
        parts.push(rod(local(bogie), local(rocker), 0.055, 12));
        parts.push(rod(
            local(bogie) - Vec3::X * side * 0.06,
            local(bogie) + Vec3::X * side * 0.06,
            0.07,
            12,
        ));
    }
    let leg = merged(parts);
    vec![
        Piece {
            mat: Mat::Aluminium,
            mesh: merged([drum, merged(grousers)]),
            kind: Kind::Wheel(k),
        },
        Piece {
            mat: Mat::Satin(DARK),
            mesh: hub,
            kind: Kind::Wheel(k),
        },
        Piece {
            mat: Mat::Aluminium,
            mesh: leg,
            kind: Kind::Wheel(k),
        },
    ]
}

// ---------------------------------------------------------------- cruise stage

/// The cruise stage (part frame, +Y away from the backshell): a 4 m disk, its outer ring of
/// solar cells facing out, the avionics drum in its middle under gold blankets, ten radiator
/// panels round the rim, the medium-gain horn and the two clusters of four thrusters.
fn cruise_stage() -> Vec<Piece> {
    let mut pieces = vec![
        // The array's frame and its face of cells.
        fixed(
            Mat::Aluminium,
            shell(
                &[(0.12, 1.0), (0.12, 1.98), (0.2, 2.0), (0.24, 1.98)],
                0.0,
                40.0,
            ),
        ),
        fixed(
            Mat::Solar,
            shell(&[(0.245, 1.97), (0.25, 1.05)], -2.0, 60.0),
        ),
        // The avionics drum and the cone down to the backshell.
        fixed(
            Mat::Gold,
            shell(
                &[(-0.3, 0.78), (-0.1, 0.95), (0.25, 0.95), (0.28, 0.6)],
                0.0,
                30.0,
            ),
        ),
    ];
    let mut rad = Vec::new();
    for k in 0..10 {
        let a = (k as f32 + 0.5) / 10.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        rad.push(rbox_rot(
            d * 1.55 + Vec3::Y * 0.06,
            Vec3::new(0.02, 0.05, 0.26),
            0.01,
            Quat::from_rotation_y(-a),
        ));
    }
    pieces.push(fixed(Mat::Satin(WHITE), merged(rad)));
    // The medium-gain horn and the star scanners.
    pieces.push(fixed(
        Mat::Satin(WHITE),
        merged([
            shell(&[(0.25, 0.12), (0.62, 0.24), (0.64, 0.24)], 0.0, 40.0),
            rbox(Vec3::new(0.55, 0.36, 0.3), Vec3::new(0.08, 0.1, 0.08), 0.02),
            rbox(
                Vec3::new(-0.55, 0.36, -0.3),
                Vec3::new(0.08, 0.1, 0.08),
                0.02,
            ),
        ]),
    ));
    let mut thr = Vec::new();
    for s in [-1.0f32, 1.0] {
        let c = Vec3::new(1.9 * s, 0.0, 0.0);
        thr.push(rbox(c, Vec3::new(0.1, 0.08, 0.16), 0.02));
        for k in 0..4 {
            let off = Vec3::new(
                0.0,
                if k < 2 { 0.08 } else { -0.08 },
                (k % 2) as f32 * 0.16 - 0.08,
            );
            let out = (Vec3::new(s, 0.0, 0.0) * 0.6 + off.normalize() * 0.8).normalize();
            thr.push(rod(c + off, c + off + out * 0.08, 0.018, 6));
        }
    }
    pieces.push(fixed(Mat::Gunmetal, merged(thr)));
    pieces
}

/// The two 75 kg tungsten cruise balance masses (part frame).
fn cruise_balance() -> Vec<Piece> {
    vec![fixed(
        Mat::Gunmetal,
        merged([
            rbox(Vec3::new(0.0, 0.0, 0.1), Vec3::new(0.06, 0.12, 0.06), 0.01),
            rbox(Vec3::new(0.0, 0.0, -0.1), Vec3::new(0.06, 0.12, 0.06), 0.01),
        ]),
    )]
}

fn decoupler_ring(r: f32) -> Vec<Piece> {
    vec![fixed(
        Mat::Gunmetal,
        shell(&[(-0.02, r), (0.02, r)], 0.0, 60.0),
    )]
}

/// A part's pieces, by its catalogue name.
fn pieces(name: &str, index: u32) -> Vec<Piece> {
    match name {
        "heatshield" => heat_shield(),
        "backshell" => backshell(),
        "rcs" => rcs(if index == part::RCS[0] { 1.0 } else { -1.0 }),
        "ebm" => balance_masses(),
        "chute" => chute_pack(),
        "descent" => descent_stage(),
        "tanks" => tanks(),
        "mle" => engine_pair(index as usize),
        "bridles" => bridle_device(),
        "rover" => rover(),
        "wheel" => wheel(part::WHEELS.iter().position(|&w| w == index).unwrap_or(0)),
        "shieldsep" => decoupler_ring(2.12),
        "bssep" => decoupler_ring(0.7),
        "cruise" => cruise_stage(),
        "cbm" => cruise_balance(),
        "cruisesep" => decoupler_ring(0.78),
        "scsep" => decoupler_ring(0.8),
        _ => Vec::new(),
    }
}

/// Give every Mars lander part its pieces, once (exclusive: meshes and materials go into the
/// world's stores by key).
pub fn dress_msl(world: &mut World) {
    let mut todo: Vec<(Entity, String, u32)> = Vec::new();
    {
        let mut q = world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<MslDressed>>();
        let found: Vec<(Entity, u32, Entity)> = q
            .iter(world)
            .map(|(e, p, c)| (e, p.index, c.parent()))
            .collect();
        for (e, index, body) in found {
            let Some(rocket) = world.get::<Rocket>(body) else {
                continue;
            };
            let Some(spec) = rocket.design.parts.iter().find(|p| p.part == index) else {
                continue;
            };
            if let Some(name) = spec.catalog.strip_prefix("msl:") {
                todo.push((e, name.to_string(), index));
            }
        }
    }
    if todo.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    for (e, name, index) in todo {
        for (i, pc) in pieces(&name, index).into_iter().enumerate() {
            let key = format!("msl/{name}/{index}/{i}");
            let have = world.resource::<Assets<Mesh>>().by_key(&key).is_some();
            if !have {
                world
                    .resource_mut::<Assets<Mesh>>()
                    .insert_keyed(&key, pc.mesh);
            }
            let mat = materials::ensure(world, pc.mat);
            let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(mat));
            let child = world.spawn((Transform::default(), r, ChildOf(e))).id();
            match pc.kind {
                Kind::Fixed => {}
                Kind::Wheel(k) => {
                    world.entity_mut(child).insert(MslWheel(k));
                }
                Kind::Mast => {
                    world.entity_mut(child).insert(MslMast);
                }
            }
        }
        world.entity_mut(e).insert(MslDressed);
    }
}

/// Wheels swing down with the rover's legs; the mast stands up a while after touchdown.
pub fn msl_motion(
    rockets: Query<&Rocket>,
    parts: Query<&ChildOf, With<RocketPart>>,
    landings: Query<&MarsLanding>,
    mut wheels: Query<(&ChildOf, &MslWheel, &mut Transform), Without<MslMast>>,
    mut masts: Query<(&ChildOf, &mut Transform), With<MslMast>>,
) {
    for (part_of, wheel, mut t) in &mut wheels {
        let Some(rocket) = parts
            .get(part_of.parent())
            .ok()
            .and_then(|b| rockets.get(b.parent()).ok())
        else {
            continue;
        };
        let k = wheel.0;
        let s = rocket.legs.clamp(0.0, 1.0);
        let ease = s * s * (3.0 - 2.0 * s);
        let off = (Vec3::from(WHEEL_AT[k]) - Vec3::from(WHEEL_STOWED[k])) * ease;
        // Folded, the leg is swung up along the body.
        let fold =
            Quat::from_rotation_z((1.0 - ease) * if WHEEL_AT[k][0] < 0.0 { -1.2 } else { 1.2 });
        let new = Transform {
            translation: off.as_dvec3(),
            rotation: fold,
            ..Default::default()
        };
        if *t != new {
            *t = new;
        }
    }
    let up_since = landings
        .iter()
        .find_map(|m| m.since("touchdown"))
        .unwrap_or(-1.0);
    for (_, mut t) in &mut masts {
        let s = ((up_since as f32 - 6.0) / 12.0).clamp(0.0, 1.0);
        let ease = s * s * (3.0 - 2.0 * s);
        // Folded back along the deck (its head toward the tail), then up.
        let q = Quat::from_rotation_x((1.0 - ease) * std::f32::consts::FRAC_PI_2);
        let new = Transform {
            translation: MAST_FOOT.as_dvec3(),
            rotation: q,
            ..Default::default()
        };
        if *t != new {
            *t = new;
        }
    }
}

/// The three bridles and the umbilical from the descent stage's device to the rover's deck,
/// while the sky crane holds it.
pub fn msl_bridles(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    landings: Query<&MarsLanding>,
    bodies: Query<(&Rocket, &Transform)>,
    mut lines: Query<(Entity, &MslBridle, &mut Transform, &mut MeshRenderer), Without<Rocket>>,
) {
    let held = landings.iter().find_map(|m| {
        let (ds, rover) = (m.descent_stage?, m.rover?);
        (m.phase == mars::MarsPhase::SkyCrane).then_some((ds, rover))
    });
    let ends = held.and_then(|(ds, rover)| {
        let (dr, dt) = bodies.get(ds).ok()?;
        let (rr, rt) = bodies.get(rover).ok()?;
        let (a, b) = mars::bridle_anchors(dr, rr);
        Some(core::array::from_fn::<(DVec3, DVec3), 4, _>(|k| {
            let (pa, pb) = if k < 3 {
                (a[k], b[k])
            } else {
                // The umbilical, a little aside.
                (a[0] * 0.5 + a[1] * 0.5, b[1] * 0.4 + b[2] * 0.6)
            };
            (
                dt.translation + (dt.rotation * pa).as_dvec3(),
                rt.translation + (rt.rotation * pb).as_dvec3(),
            )
        }))
    });
    if lines.is_empty() {
        let unit = meshes.add(engine::render::mesh::cylinder(1.0, 1.0, 1.0, 6));
        for k in 0..4 {
            let mut mat =
                StandardMaterial::hex(if k < 3 { 0xe8e2d0 } else { ORANGE }).with_roughness(0.8);
            mat.double_sided = true;
            let mut r = MeshRenderer::new(unit, mat);
            r.visible = false;
            commands.spawn((Transform::default(), r, MslBridle(k)));
        }
        return;
    }
    for (_, b, mut t, mut r) in &mut lines {
        let Some(ends) = ends else {
            if r.visible {
                r.visible = false;
            }
            continue;
        };
        let (a, c) = ends[b.0];
        let d = (c - a).as_vec3();
        let len = d.length().max(1e-3);
        let thick = if b.0 < 3 { 0.012 } else { 0.02 };
        *t = Transform {
            translation: a + (c - a) * 0.5,
            rotation: Quat::from_rotation_arc(Vec3::Y, d / len),
            scale: Vec3::new(thick, len, thick),
        };
        if !r.visible {
            r.visible = true;
        }
    }
}
