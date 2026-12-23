//! Apollo 11's looks ([`rocket_range::apollo::lm_design`], [`rocket_range::apollo::csm_design`]).
//!
//! Eagle: the descent stage's octagonal box in gold and black Kapton foil, its four legs
//! (primary strut, two secondary struts and the deployment truss), the foot pads with the
//! 1.7 m contact probes under three of them, the ladder and porch on the front leg, and the
//! descent engine's bell; the ascent stage's faceted cabin with its two triangular windows
//! and square hatch, the propellant tank fairings either side, the aft equipment bay, the
//! docking tunnel, the rendezvous radar and steerable S-band dishes, the VHF antennas and
//! the four thruster quads. Columbia: the command module's cone in its silver tape, its
//! windows and hatch; the service module with its radiator bands, thruster quads and the
//! high-gain antenna; the service engine's bell. Pieces hang under each part's entity, so
//! the descent stage keeps its own when Eagle leaves it on the Moon.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef};
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{orient, placed, quad, rbox, rbox_rot, revolve, rod};
use engine_vehicles::models::aircraft::toolkit::{merged, transformed};
use engine_vehicles::rocket::{Rocket, RocketPart};
use rocket_range::apollo::lm;

/// A part already given its pieces.
#[derive(Component)]
pub struct ApolloDressed;

/// Gold Kapton, black Kapton, the ascent stage's grey and dark panels.
const BLACK_FOIL: u32 = 0x1d1b19;
const GREY: u32 = 0x9c9b95;
const DARK: u32 = 0x2a2a2c;
const SILVER_WHITE: u32 = 0xdcdddc;

/// Where the parts' middles sit in the design (y up from the pads; the CSM's own frame).
const DESCENT_MID: f32 = 0.5 * (lm::DESCENT_BOTTOM_M + lm::DESCENT_TOP_M);
const ASCENT_MID: f32 = 0.5 * (lm::ASCENT_BOTTOM_M + lm::ASCENT_TOP_M) + 0.25;
const CM_MID: f32 = 8.6;
const SM_MID: f32 = 3.7;
const SPS_MID: f32 = -0.9;

/// A body of revolution about +Y, faces out.
fn shell(profile: &[(f32, f32)], seg: usize, crease: f32) -> Mesh {
    let mut m = revolve(profile, seg, 0.0, crease);
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

/// A disc of radius `r` facing `up` (+Y) or down at height `y`.
fn disc(y: f32, r: f32, seg: usize, up: bool) -> Mesh {
    let mut m = revolve(&[(y, 0.0), (y, r)], seg, 0.0, 89.0);
    orient(&mut m, |_| if up { Vec3::Y } else { Vec3::NEG_Y });
    m
}

/// A rocket bell from its throat at `top` down to its exit at `bottom`, outside and inside.
fn bell(throat: f32, exit: f32, top: f32, bottom: f32, seg: usize) -> (Mesh, Mesh) {
    let n = 12;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (
                top + (bottom - top) * t,
                throat + (exit - throat) * t.powf(0.6),
            )
        })
        .collect();
    let out = shell(&prof, seg, 50.0);
    let inner: Vec<(f32, f32)> = prof.iter().map(|&(y, r)| (y, r - 0.012)).collect();
    let mut inside = revolve(&inner, seg, 0.0, 50.0);
    orient(&mut inside, |p| -Vec3::new(p.x, 0.0, p.z));
    (out, inside)
}

/// A dish of radius `r` and depth `d`, its rim at the origin, opening along +Y.
fn dish(r: f32, d: f32) -> Mesh {
    let n = 8;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (-d * (1.0 - t * t), r * t)
        })
        .collect();
    let mut front = revolve(&prof, 28, 0.0, 80.0);
    orient(&mut front, |_| Vec3::Y);
    let mut back: Vec<(f32, f32)> = prof.iter().map(|&(y, r)| (y - 0.01, r)).collect();
    back.reverse();
    let mut b = revolve(&back, 28, 0.0, 80.0);
    orient(&mut b, |_| Vec3::NEG_Y);
    merged([front, b])
}

/// Turn a mesh made about +Y so that +Y points along `dir`, and put it at `at`.
fn along(m: Mesh, dir: Vec3, at: Vec3) -> Mesh {
    placed(m, Quat::from_rotation_arc(Vec3::Y, dir.normalize()), at)
}

/// A thruster quad: a block with four small bells, two along ±Y and two either way along
/// `side`, its back to `out`.
fn quad_cluster(at: Vec3, out: Vec3, side: Vec3) -> Vec<(Mat, Mesh)> {
    let q = Quat::from_rotation_arc(Vec3::Z, out.normalize());
    let block = rbox_rot(at, Vec3::new(0.16, 0.16, 0.11), 0.03, q);
    let boom = rod(at - out * 0.25, at - out * 0.05, 0.05, 8);
    let mut bells = Vec::new();
    for d in [Vec3::Y, Vec3::NEG_Y, side, -side] {
        let (o, i) = bell(0.025, 0.06, 0.0, 0.17, 12);
        bells.push(along(o, -d, at + d * 0.15));
        bells.push(along(i, -d, at + d * 0.15));
    }
    vec![
        (Mat::Satin(DARK), merged([block, boom])),
        (Mat::Niobium, merged(bells)),
    ]
}

// ---------------------------------------------------------------- Eagle's descent stage

/// The descent stage in the design's own heights (pads at 0, front +Z).
fn descent() -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (lm::DESCENT_BOTTOM_M, lm::DESCENT_TOP_M);
    let flat = 0.5 * lm::DESCENT_ACROSS_M;
    let r8 = flat / (PI / 8.0).cos();
    let turn = Quat::from_rotation_y(PI / 8.0);
    let octagon = |p: &[(f32, f32)]| placed(shell(p, 8, 30.0), turn, Vec3::ZERO);
    let mut gold = vec![octagon(&[(lo + 0.08, r8), (hi - 0.06, r8)])];
    // The four bays between the legs, set in and wrapped in black foil.
    let mut black = Vec::new();
    for k in 0..4 {
        let a = FRAC_PI_4 + k as f32 * FRAC_PI_2;
        let n = Vec3::new(a.sin(), 0.0, a.cos());
        black.push(quad(
            n * (flat + 0.012) + Vec3::Y * (0.5 * (lo + hi)),
            n,
            Vec3::Y,
            Vec2::new(0.5 * (hi - lo) - 0.12, 0.62),
        ));
    }
    // The base heat shield and the rim of the deck; the deck itself under the ascent stage.
    black.push(octagon(&[(lo, r8 * 0.97), (lo + 0.08, r8)]));
    black.push(placed(disc(lo, r8 * 0.97, 8, false), turn, Vec3::ZERO));
    let deck = vec![
        placed(disc(hi, r8 * 0.99, 8, true), turn, Vec3::ZERO),
        octagon(&[(hi - 0.06, r8), (hi, r8 * 0.99)]),
    ];
    // Thermal blanket creases: thin bands round the gold.
    for y in [lo + 0.45, lo + 0.95, hi - 0.35] {
        gold.push(octagon(&[(y, r8 + 0.006), (y + 0.03, r8 + 0.006)]));
    }
    let mut out = vec![
        (Mat::Gold, merged(gold)),
        (Mat::Satin(BLACK_FOIL), merged(black)),
        (Mat::Aluminium, merged(deck)),
    ];
    // The descent engine's bell, its exit just under the stage.
    let (bo, bi) = bell(0.3, lm::DPS_EXIT_RADIUS_M, lo + 0.55, lm::DPS_EXIT_M, 48);
    out.push((Mat::Niobium, bo));
    out.push((Mat::Soot, bi));
    out.extend(legs());
    out
}

/// The four legs: struts, pads, probes, the ladder and the porch.
fn legs() -> Vec<(Mat, Mesh)> {
    let flat = 0.5 * lm::DESCENT_ACROSS_M;
    let (mut gold, mut silver, mut dark, mut pads) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let side = Vec3::Y.cross(out);
        let top = out * (flat + 0.05) + Vec3::Y * (lm::DESCENT_TOP_M - 0.25);
        let foot = out * lm::FOOT_OUT_M + Vec3::Y * 0.32;
        // The primary strut: the foil-wrapped upper cylinder and the bright piston below.
        let mid = top.lerp(foot, 0.55);
        gold.push(rod(top, mid, 0.085, 14));
        silver.push(rod(mid, foot, 0.06, 14));
        silver.push(rod(mid - (mid - top).normalize() * 0.04, mid, 0.095, 14));
        // Two secondary struts from the stage's lower corners, and the deployment truss.
        let knee = top.lerp(foot, 0.62);
        for s in [-1.0_f32, 1.0] {
            let base =
                out * (flat + 0.02) + side * (s * 0.95) + Vec3::Y * (lm::DESCENT_BOTTOM_M + 0.12);
            gold.push(rod(base, knee, 0.045, 10));
            let up =
                out * (flat + 0.02) + side * (s * 0.55) + Vec3::Y * (lm::DESCENT_BOTTOM_M + 0.6);
            dark.push(rod(up, base.lerp(knee, 0.45), 0.025, 8));
        }
        dark.push(rod(knee - side * 0.1, knee + side * 0.1, 0.07, 10));
        // The pad: a shallow dish of foil, 0.94 m across, on a ball joint.
        let pad_prof = [
            (0.0, 0.0),
            (0.02, 0.3),
            (0.07, lm::PAD_RADIUS_M - 0.02),
            (0.16, lm::PAD_RADIUS_M),
            (0.2, lm::PAD_RADIUS_M - 0.02),
        ];
        pads.push(transformed(
            merged([
                shell(&pad_prof, 28, 40.0),
                disc(0.2, lm::PAD_RADIUS_M - 0.02, 28, true),
            ]),
            Mat4::from_translation(out * lm::FOOT_OUT_M),
        ));
        silver.push(rod(foot, foot - Vec3::Y * 0.12, 0.08, 10));
        // Contact probes under every pad but the ladder's.
        if k != 0 {
            let p0 = out * (lm::FOOT_OUT_M - 0.25) + Vec3::Y * 0.05;
            dark.push(rod(p0, p0 - Vec3::Y * 1.73, 0.012, 6));
        }
    }
    // The ladder on the front leg's strut, and the porch at the hatch.
    let out = Vec3::Z;
    let top = out * (flat + 0.05) + Vec3::Y * (lm::DESCENT_TOP_M - 0.25);
    let foot = out * lm::FOOT_OUT_M + Vec3::Y * 0.32;
    let dir = (foot - top).normalize();
    let face = dir.cross(Vec3::X).normalize();
    let mut ladder = Vec::new();
    for s in [-1.0_f32, 1.0] {
        let x = Vec3::X * (s * 0.24) + face * 0.12;
        ladder.push(rod(top + x, top.lerp(foot, 0.85) + x, 0.018, 6));
    }
    for i in 1..9 {
        let p = top.lerp(foot, 0.85 * i as f32 / 9.0) + face * 0.12;
        ladder.push(rod(p - Vec3::X * 0.24, p + Vec3::X * 0.24, 0.014, 6));
    }
    let porch = rbox(
        Vec3::new(0.0, lm::DESCENT_TOP_M - 0.04, flat + 0.3),
        Vec3::new(0.45, 0.025, 0.32),
        0.01,
    );
    let rails = merged([
        rod(
            Vec3::new(-0.45, lm::DESCENT_TOP_M, flat + 0.6),
            Vec3::new(-0.45, lm::DESCENT_TOP_M + 0.45, flat + 0.15),
            0.014,
            6,
        ),
        rod(
            Vec3::new(0.45, lm::DESCENT_TOP_M, flat + 0.6),
            Vec3::new(0.45, lm::DESCENT_TOP_M + 0.45, flat + 0.15),
            0.014,
            6,
        ),
    ]);
    vec![
        (Mat::Gold, merged(gold)),
        (
            Mat::Aluminium,
            merged([merged(silver), merged(ladder), porch, rails]),
        ),
        (Mat::Satin(DARK), merged(dark)),
        (Mat::Gold, merged(pads)),
    ]
}

// ---------------------------------------------------------------- Eagle's ascent stage

/// The ascent stage in the design's own heights (front +Z).
fn ascent() -> Vec<(Mat, Mesh)> {
    let floor = lm::ASCENT_BOTTOM_M + 0.25;
    let cab_y = floor + 1.5;
    let mut grey = Vec::new();
    let mut dark = Vec::new();
    let mut gold = Vec::new();
    // The crew cabin: a faceted cylinder along the front-back axis, 2.34 m across.
    let cabin_axis = Quat::from_rotation_x(FRAC_PI_2);
    let cabin = |z0: f32, z1: f32, r0: f32, r1: f32| {
        placed(
            revolve(&[(z0, r0), (z1, r1)], 10, 0.0, 30.0),
            cabin_axis * Quat::from_rotation_y(PI / 10.0),
            Vec3::Y * cab_y,
        )
    };
    let mut c = cabin(-0.2, 1.05, 1.17, 1.17);
    orient(&mut c, |p| Vec3::new(p.x, p.y - cab_y, 0.0));
    grey.push(c);
    // Its face: a shallow faceted cap leaning back at the top, dark, with the windows and
    // the hatch.
    let mut face = cabin(1.05, 1.32, 1.17, 0.95);
    orient(&mut face, |p| Vec3::new(p.x, p.y - cab_y, 0.4));
    dark.push(face);
    let mut front = placed(
        disc(0.0, 0.95, 10, true),
        cabin_axis,
        Vec3::new(0.0, cab_y, 1.32),
    );
    orient(&mut front, |_| Vec3::Z);
    dark.push(front);
    let mut glass = Vec::new();
    for s in [-1.0_f32, 1.0] {
        // Triangular windows, leaning in and back: a quad pinched to a point at the top.
        let c0 = Vec3::new(s * 0.45, cab_y + 0.45, 1.36);
        let n = Vec3::new(s * 0.35, 0.35, 1.0).normalize();
        let mut w = quad(c0, n, Vec3::X, Vec2::new(0.26, 0.24));
        w.vertices[2].position[0] = c0.x + s * 0.2;
        w.vertices[3].position[0] = c0.x + s * 0.2;
        glass.push(w);
    }
    glass.push(quad(
        Vec3::new(0.0, cab_y + 0.95, 0.9),
        Vec3::new(0.0, 1.0, 0.3).normalize(),
        Vec3::X,
        Vec2::new(0.14, 0.12),
    ));
    let hatch = rbox(
        Vec3::new(0.0, cab_y - 0.55, 1.33),
        Vec3::new(0.42, 0.42, 0.03),
        0.03,
    );
    // The midsection and the aft equipment bay behind it.
    grey.push(rbox(
        Vec3::new(0.0, cab_y + 0.15, -0.75),
        Vec3::new(1.2, 1.15, 0.65),
        0.18,
    ));
    let bay = rbox(
        Vec3::new(0.0, cab_y + 0.35, -1.6),
        Vec3::new(1.05, 0.7, 0.3),
        0.05,
    );
    dark.push(bay);
    for k in 0..5 {
        let y = cab_y - 0.15 + 0.2 * k as f32;
        grey.push(rbox(
            Vec3::new(0.0, y, -1.92),
            Vec3::new(0.95, 0.03, 0.03),
            0.01,
        ));
    }
    // The propellant tank fairings, oxidizer to the left and fuel to the right.
    for (s, z) in [(-1.0_f32, -0.45), (1.0, -0.6)] {
        let prof = [
            (-0.55, 0.0),
            (-0.5, 0.35),
            (-0.35, 0.55),
            (0.0, 0.62),
            (0.35, 0.55),
            (0.5, 0.35),
            (0.55, 0.0),
        ];
        let mut tank = revolve(&prof, 20, 0.0, 70.0);
        orient(&mut tank, |p| Vec3::new(p.x, 0.0, p.z));
        grey.push(transformed(
            tank,
            Mat4::from_scale_rotation_translation(
                Vec3::new(1.0, 1.25, 1.0),
                Quat::from_rotation_z(FRAC_PI_2),
                Vec3::new(s * 1.25, floor + 0.65, z),
            ),
        ));
    }
    // Underside: gold and black blankets over the base; the ascent engine's bell.
    gold.push(rbox(
        Vec3::new(0.0, floor + 0.08, -0.3),
        Vec3::new(1.35, 0.1, 1.1),
        0.08,
    ));
    let (bo, bi) = bell(0.16, 0.43, floor + 0.3, lm::ASCENT_BOTTOM_M - 0.02, 36);
    // The docking tunnel and its drogue rim, the overhead hatch's ring.
    let tunnel = shell(&[(cab_y + 1.15, 0.44), (lm::TOP_M - 0.05, 0.42)], 28, 40.0);
    let rim = shell(&[(lm::TOP_M - 0.08, 0.5), (lm::TOP_M, 0.5)], 28, 40.0);
    // The rendezvous radar dish up front, the steerable S-band dish on its boom, the VHF
    // whips and the docking target's standoff cross.
    let radar_at = Vec3::new(0.0, cab_y + 1.1, 0.85);
    let radar = merged([
        along(dish(0.3, 0.12), Vec3::new(0.0, 0.6, 1.0), radar_at),
        rod(radar_at - Vec3::Y * 0.3, radar_at, 0.05, 8),
    ]);
    let sband_at = Vec3::new(1.35, cab_y + 1.1, -0.4);
    let sband = merged([
        along(dish(0.33, 0.1), Vec3::new(0.6, 0.6, 0.5), sband_at),
        rod(Vec3::new(1.0, cab_y + 0.85, -0.4), sband_at, 0.035, 8),
    ]);
    let whips = merged([
        rod(
            Vec3::new(-0.7, cab_y + 1.0, 0.0),
            Vec3::new(-0.95, cab_y + 1.6, 0.2),
            0.012,
            6,
        ),
        rod(
            Vec3::new(0.8, floor, -1.3),
            Vec3::new(1.05, floor - 0.45, -1.55),
            0.012,
            6,
        ),
    ]);
    let target = merged([
        rod(
            Vec3::new(-0.6, cab_y + 1.0, 0.25),
            Vec3::new(-0.6, cab_y + 1.45, 0.25),
            0.015,
            6,
        ),
        rod(
            Vec3::new(-0.75, cab_y + 1.38, 0.25),
            Vec3::new(-0.45, cab_y + 1.38, 0.25),
            0.015,
            6,
        ),
    ]);
    let mut out = vec![
        (Mat::Panels(GREY), merged(grey)),
        (Mat::Satin(DARK), merged([merged(dark), hatch])),
        (Mat::Glass, merged(glass)),
        (Mat::Gold, merged(gold)),
        (Mat::Niobium, bo),
        (Mat::Soot, bi),
        (Mat::Aluminium, merged([tunnel, rim, radar, sband])),
        (Mat::Satin(SILVER_WHITE), merged([whips, target])),
    ];
    // The thruster quads at the four corners.
    for k in 0..4 {
        let a = FRAC_PI_4 + k as f32 * FRAC_PI_2;
        let o = Vec3::new(a.sin(), 0.0, a.cos());
        let side = Vec3::Y.cross(o);
        out.extend(quad_cluster(o * 1.85 + Vec3::Y * (cab_y + 0.35), o, side));
    }
    out
}

// ---------------------------------------------------------------- Columbia

/// The command module: its cone in silver tape over the heat shield, its windows, hatch
/// and the probe's collar (the part spans 7.0 to 10.2 m).
fn command_module() -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (CM_MID - 1.6, CM_MID + 1.6);
    let r = 1.96;
    let cone = shell(&[(lo + 0.25, r), (hi - 0.2, 0.42), (hi, 0.4)], 64, 20.0);
    let shoulder = shell(
        &[(lo, r - 0.08), (lo + 0.1, r + 0.01), (lo + 0.25, r)],
        64,
        60.0,
    );
    let base = {
        let mut m = revolve(
            &[(lo, 0.0), (lo - 0.12, r * 0.7), (lo, r - 0.08)],
            64,
            0.0,
            40.0,
        );
        orient(&mut m, |_| Vec3::NEG_Y);
        m
    };
    let slope = (r - 0.42) / (hi - 0.2 - lo - 0.25);
    let on_cone = |y: f32, a: f32| {
        let rad = r - (y - lo - 0.25) * slope + 0.01;
        let n = Vec3::new(a.cos(), slope, -a.sin()).normalize();
        (Vec3::new(a.cos() * rad, y, -a.sin() * rad), n)
    };
    let mut windows = Vec::new();
    for a in [-0.55_f32, -0.25, 0.25, 0.55] {
        let (p, n) = on_cone(lo + 1.05, FRAC_PI_2 + a);
        windows.push(quad(p, n, Vec3::Y, Vec2::new(0.13, 0.11)));
    }
    let (hp, hn) = on_cone(lo + 0.9, FRAC_PI_2);
    let hatch = quad(hp + hn * 0.005, hn, Vec3::Y, Vec2::new(0.35, 0.3));
    let collar = shell(&[(hi - 0.05, 0.38), (hi + 0.08, 0.3)], 28, 40.0);
    vec![
        (Mat::Aluminium, merged([cone, collar])),
        (Mat::Satin(0xc9c9c6), shoulder),
        (Mat::Ablator, base),
        (Mat::Glass, merged(windows)),
        (Mat::Satin(0x8f8f8b), hatch),
    ]
}

/// The service module: its drum with radiator bands, thruster quads, the high-gain antenna
/// and the aft bulkhead (the part spans −0.05 to 7.45 m).
fn service_module() -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (SM_MID - 3.75, SM_MID + 3.75);
    let r = 1.96;
    let drum = shell(&[(lo, r), (hi, r)], 64, 60.0);
    let mut bands = Vec::new();
    for (y0, y1) in [(hi - 1.3, hi - 0.4), (lo + 1.2, lo + 2.6)] {
        bands.push(shell(&[(y0, r + 0.006), (y1, r + 0.006)], 64, 60.0));
    }
    let aft = disc(lo, r, 64, false);
    let fwd = disc(hi, r, 64, true);
    let mut out = vec![
        (Mat::Satin(SILVER_WHITE), merged([drum, aft, fwd])),
        (Mat::Satin(0xf3f2ee), merged(bands)),
    ];
    for k in 0..4 {
        let a = FRAC_PI_4 + k as f32 * FRAC_PI_2;
        let o = Vec3::new(a.cos(), 0.0, -a.sin());
        out.extend(quad_cluster(
            o * (r + 0.25) + Vec3::Y * (hi - 0.9),
            o,
            Vec3::Y.cross(o),
        ));
    }
    // The high-gain antenna: four dishes round a horn, on a boom off the aft end.
    let foot = Vec3::new(-0.6, lo + 0.1, -r);
    let at = Vec3::new(-0.9, lo - 0.9, -r - 1.6);
    let mut hga = vec![rod(foot, at, 0.05, 8)];
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2;
        let off = Vec3::new(a.cos(), a.sin(), 0.0) * 0.42;
        hga.push(along(dish(0.39, 0.12), Vec3::NEG_Z, at + off));
    }
    out.push((Mat::Aluminium, merged(hga)));
    out
}

/// The service engine's bell (the part spans −2.3 to 0.5 m).
fn sps() -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (SPS_MID - 1.4, SPS_MID + 1.4);
    let (o, i) = bell(0.42, 1.25, hi, lo, 64);
    let (o2, _) = bell(0.42, 0.62, hi, hi - 0.9, 64);
    vec![
        (Mat::Niobium, o),
        (Mat::Gunmetal, o2),
        (Mat::Soot, i),
        (
            Mat::Gunmetal,
            shell(&[(hi, 0.55), (hi + 0.1, 0.5)], 32, 40.0),
        ),
    ]
}

/// A part's pieces by its catalogue name, in the part's own frame.
fn pieces(name: &str) -> Vec<(Mat, Mesh)> {
    let (list, mid) = match name {
        "lm:descent" => (descent(), DESCENT_MID),
        "lm:ascent" => (ascent(), ASCENT_MID),
        "csm:cm" => (command_module(), CM_MID),
        "csm:sm" => (service_module(), SM_MID),
        "csm:sps" => (sps(), SPS_MID),
        _ => return Vec::new(),
    };
    let back = Mat4::from_translation(Vec3::new(0.0, -mid, 0.0));
    list.into_iter()
        .map(|(m, mesh)| (m, transformed(mesh, back)))
        .collect()
}

/// Give every Apollo part its pieces, once.
pub fn dress_apollo(world: &mut World) {
    let mut todo: Vec<(Entity, String, u32)> = Vec::new();
    {
        let mut q =
            world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<ApolloDressed>>();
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
            if spec.catalog.starts_with("lm:") || spec.catalog.starts_with("csm:") {
                todo.push((e, spec.catalog.clone(), index));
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
        for (i, (mat, mesh)) in pieces(&name).into_iter().enumerate() {
            let key = format!("apollo/{name}/{index}/{i}");
            if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
                world
                    .resource_mut::<Assets<Mesh>>()
                    .insert_keyed(&key, mesh);
            }
            let m = materials::ensure(world, mat);
            let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m));
            world.spawn((Transform::default(), r, ChildOf(e)));
        }
        world.entity_mut(e).insert(ApolloDressed);
    }
}

// ---------------------------------------------------------------- lunar dust

/// The descent and ascent engines blow the Moon's dust out along the ground from this
/// height, m (Aldrin: "picking up some dust" at 40 ft; Armstrong saw it from about 100 ft).
const DUST_FROM_M: f64 = 40.0;

/// The dust sheet under Eagle's engine (one, following whichever piece is firing).
#[derive(Component)]
pub struct LunarDust;

/// Lunar dust blown by a rocket engine: with no air to hold it, every grain flies out flat
/// and fast on its own ballistic line, so the dust goes in thin radial streaks along the
/// ground (the sheets seen from Eagle's window), plus a low veil close in.
fn dust_effect() -> engine_vfx::EffectDesc {
    use engine_vfx::{Curve, EffectDesc, EmitShape, EmitterDesc, Facing, Gradient, Sprite};
    let grey = |a: f32| {
        Gradient::new(&[
            (0.0, [0.85, 0.82, 0.78, 0.0]),
            (0.1, [0.85, 0.82, 0.78, a]),
            (1.0, [0.9, 0.87, 0.82, 0.0]),
        ])
    };
    EffectDesc {
        name: "apollo.dust".into(),
        description: "Lunar dust blown out along the ground by a landing engine: thin, fast \
                      radial streaks in vacuum and a low veil under the nozzle."
            .into(),
        emitters: vec![
            EmitterDesc {
                name: "streaks".into(),
                rate: 320.0,
                shape: EmitShape::Ring {
                    radius: 2.5,
                    thickness: 2.0,
                },
                speed: [28.0, 60.0],
                velocity: [0.0, 1.2, 0.0],
                gravity: 1.0,
                lifetime: [0.5, 1.1],
                size: [0.35, 0.9],
                size_over_life: Curve::new(&[(0.0, 0.8), (1.0, 2.4)]),
                rotation_deg: [0.0, 360.0],
                sprite: Sprite::Smoke,
                facing: Facing::Velocity,
                stretch: 0.09,
                lit: 1.0,
                color: grey(0.55),
                soft: 0.4,
                erode: 0.4,
                ..Default::default()
            },
            EmitterDesc {
                name: "veil".into(),
                rate: 60.0,
                shape: EmitShape::Disc { radius: 3.5 },
                speed: [6.0, 14.0],
                velocity: [0.0, 0.6, 0.0],
                gravity: 1.0,
                lifetime: [0.8, 1.6],
                size: [1.6, 3.2],
                size_over_life: Curve::new(&[(0.0, 0.6), (1.0, 2.2)]),
                rotation_deg: [0.0, 360.0],
                spin_deg: [-20.0, 20.0],
                sprite: Sprite::Smoke,
                lit: 1.0,
                color: grey(0.3),
                soft: 0.6,
                erode: 0.5,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Add the dust to the effect library.
pub fn register_dust(world: &mut World) {
    if let Some(mut lib) = world.get_resource_mut::<engine_vfx::EffectLibrary>()
        && let Err(e) = lib.insert(dust_effect())
    {
        engine::core::log::warn!("apollo dust effect: {e}");
    }
}

/// Keep the dust under whichever of Eagle's engines fires within [`DUST_FROM_M`] of the
/// ground, thicker the lower it is.
#[allow(clippy::type_complexity)]
pub fn lunar_dust(
    mut commands: Commands,
    rockets: Query<(&Rocket, &Transform), Without<LunarDust>>,
    mut dust: Query<(&mut Transform, &mut engine_vfx::ParticleEffect), With<LunarDust>>,
    ground: Option<Res<engine::world::Ground>>,
) {
    let Some(ground) = ground else {
        return;
    };
    // The lowest firing piece of Eagle.
    let mut best: Option<(f64, DVec3, f32)> = None;
    for (r, tf) in &rockets {
        if !r.design.name.contains("Eagle") || r.telemetry.thrust_n <= 0.0 {
            continue;
        }
        let p = tf.translation;
        let Some(g) = ground.0.height(p) else {
            continue;
        };
        let h = p.y - g;
        if h < DUST_FROM_M && best.is_none_or(|b| h < b.0) {
            let near = (1.0 - h / DUST_FROM_M).clamp(0.0, 1.0);
            best = Some((h, DVec3::new(p.x, g + 0.2, p.z), near.sqrt() as f32));
        }
    }
    let rate = best.map_or(0.0, |b| b.2);
    if let Ok((mut tf, mut fx)) = dust.single_mut() {
        if let Some((_, at, _)) = best {
            tf.translation = at;
        }
        if (fx.rate - rate).abs() > 0.01 {
            fx.rate = rate;
        }
    } else if let Some((_, at, _)) = best {
        let mut fx = engine_vfx::ParticleEffect::new("apollo.dust");
        fx.rate = rate;
        fx.leave_mark = false;
        commands.spawn((
            Name::new("lunar dust"),
            LunarDust,
            Transform::from_translation(at),
            fx,
        ));
    }
}

// ---------------------------------------------------------------- Tranquility Base

/// What Armstrong and Aldrin left round Eagle, in the lander's own axes (front +Z, which
/// faced west; +X to its left, south), m, from the ALSJ traverse map.
const FLAG_AT: Vec2 = Vec2::new(2.0, 7.5);
const SOLAR_WIND_AT: Vec2 = Vec2::new(-2.5, 6.0);
const TV_AT: Vec2 = Vec2::new(-12.0, 14.0);
const SEISMOMETER_AT: Vec2 = Vec2::new(15.0, 5.0);
const REFLECTOR_AT: Vec2 = Vec2::new(12.0, 8.5);

type Pieces = Vec<(Mat, Mesh)>;

/// The things left at Tranquility Base (spawned once Eagle waits for liftoff).
#[derive(Component)]
pub struct TranquilityProp;

/// A sheet seen from both sides.
fn sheet(c: Vec3, n: Vec3, u: Vec3, half: Vec2) -> Mesh {
    merged([
        quad(c + n * 0.002, n, u, half),
        quad(c - n * 0.002, -n, u, half),
    ])
}

/// The flag on its pole, with the crossbar that held it out in the vacuum (the flag
/// faced the lander, the bar to the pole's right seen from Eagle).
fn flag() -> Vec<(Mat, Mesh)> {
    let top = 2.2;
    let pole = rod(
        Vec3::new(0.0, -0.3, 0.0),
        Vec3::new(0.0, top + 0.05, 0.0),
        0.016,
        10,
    );
    let (w, h) = (1.52_f32, 0.91_f32);
    let bar = rod(
        Vec3::new(0.0, top, 0.0),
        Vec3::new(-w - 0.02, top, 0.0),
        0.01,
        8,
    );
    let n = Vec3::Z;
    // The cloth bunched along the bar: a gentle ripple across it.
    let wave = |x: f32| 0.035 * (x * 9.0).sin();
    let mut red = Vec::new();
    let mut white = Vec::new();
    let sh = h / 13.0;
    let cols = 8;
    for k in 0..13 {
        let y = top - 0.03 - sh * (k as f32 + 0.5);
        for j in 0..cols {
            let x0 = -w * j as f32 / cols as f32;
            let x1 = -w * (j + 1) as f32 / cols as f32;
            let c = Vec3::new(0.5 * (x0 + x1), y, wave(0.5 * (x0 + x1)));
            let u = Vec3::new(x1 - x0, 0.0, wave(x1) - wave(x0)).normalize();
            let nn = u.cross(Vec3::Y).normalize() * n.z.signum();
            let s = sheet(c, nn, u, Vec2::new(0.5 * (x0 - x1).abs() + 0.002, 0.5 * sh));
            if k % 2 == 0 {
                red.push(s)
            } else {
                white.push(s)
            }
        }
    }
    // The canton over the stripes' top seven, and its stars.
    let (cw, ch) = (0.4 * w, 7.0 * sh);
    let mut blue = Vec::new();
    let mut stars = Vec::new();
    let ccols = 3;
    for j in 0..ccols {
        let x0 = -cw * j as f32 / ccols as f32;
        let x1 = -cw * (j + 1) as f32 / ccols as f32;
        let c = Vec3::new(
            0.5 * (x0 + x1),
            top - 0.03 - 0.5 * ch,
            wave(0.5 * (x0 + x1)),
        );
        let u = Vec3::new(x1 - x0, 0.0, wave(x1) - wave(x0)).normalize();
        let nn = u.cross(Vec3::Y).normalize();
        blue.push(sheet(
            c + nn * 0.003,
            nn,
            u,
            Vec2::new(0.5 * (x0 - x1).abs(), 0.5 * ch),
        ));
    }
    for r in 0..9 {
        let across = if r % 2 == 0 { 6 } else { 5 };
        for i in 0..across {
            let fx = (i as f32 + if r % 2 == 0 { 0.5 } else { 1.0 }) / 6.0;
            let x = -cw * fx;
            let y = top - 0.03 - ch * (r as f32 + 0.5) / 9.0;
            let nn = Vec3::new(-(9.0 * x).cos() * 0.035 * 9.0, 0.0, 1.0).normalize();
            stars.push(sheet(
                Vec3::new(x, y, wave(x)) + nn * 0.006,
                nn,
                Vec3::X,
                Vec2::splat(0.012),
            ));
        }
    }
    vec![
        (Mat::Aluminium, merged([pole, bar])),
        (Mat::Satin(0xb22234), merged(red)),
        (Mat::Satin(0xe8e6e0), merged(white)),
        (Mat::Satin(0x3c3b6e), merged(blue)),
        (Mat::Satin(0xf4f2ec), merged(stars)),
    ]
}

/// The solar wind composition experiment: an aluminium foil sheet hung on a pole.
fn solar_wind() -> Vec<(Mat, Mesh)> {
    let pole = rod(
        Vec3::new(0.0, -0.2, 0.0),
        Vec3::new(0.0, 1.6, 0.0),
        0.012,
        8,
    );
    let foil = sheet(
        Vec3::new(0.0, 0.95, 0.02),
        Vec3::new(0.3, 0.0, 1.0),
        Vec3::Y,
        Vec2::new(0.68, 0.15),
    );
    vec![(Mat::Aluminium, pole), (Mat::Stainless, foil)]
}

/// The black-and-white television camera on its tripod, its cable trailing to Eagle.
fn tv_camera() -> Vec<(Mat, Mesh)> {
    let head = Vec3::new(0.0, 1.35, 0.0);
    let legs: Vec<Mesh> = (0..3)
        .map(|k| {
            let a = k as f32 * std::f32::consts::TAU / 3.0;
            rod(
                head,
                Vec3::new(0.45 * a.cos(), 0.0, 0.45 * a.sin()),
                0.012,
                6,
            )
        })
        .collect();
    let body = rbox(
        head + Vec3::new(0.0, 0.1, 0.0),
        Vec3::new(0.08, 0.08, 0.17),
        0.02,
    );
    let lens = rod(
        head + Vec3::new(0.0, 0.1, -0.17),
        head + Vec3::new(0.0, 0.1, -0.26),
        0.04,
        12,
    );
    vec![
        (Mat::Aluminium, merged(legs)),
        (Mat::Satin(0xcfcac0), body),
        (Mat::Satin(0x18181a), lens),
    ]
}

/// The passive seismometer: a gold-wrapped drum between two solar panel wings, its
/// antenna up.
fn seismometer() -> Vec<(Mat, Mesh)> {
    let drum = shell(&[(0.0, 0.3), (0.55, 0.3)], 18, 30.0);
    let lid = disc(0.55, 0.3, 18, true);
    let mut panels = Vec::new();
    let mut frame = Vec::new();
    for s in [-1.0_f32, 1.0] {
        let c = Vec3::new(s * 0.85, 0.45, 0.0);
        let n = Vec3::new(s * 0.18, 1.0, 0.0).normalize();
        panels.push(sheet(c, n, Vec3::Z, Vec2::new(0.5, 0.3)));
        frame.push(rod(
            Vec3::new(s * 0.3, 0.45, 0.0),
            Vec3::new(s * 0.35, 0.45, 0.0),
            0.02,
            6,
        ));
    }
    let mast = rod(
        Vec3::new(0.0, 0.55, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        0.015,
        6,
    );
    let ant = rod(
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, 1.05, 0.08),
        0.05,
        12,
    );
    vec![
        (Mat::Gold, merged([drum, lid])),
        (Mat::Satin(0x1b2238), merged(panels)),
        (Mat::Aluminium, merged([merged(frame), mast, ant])),
    ]
}

/// The laser ranging retroreflector: a square panel of a hundred corner cubes tilted to
/// face Earth, on its base.
fn reflector() -> Vec<(Mat, Mesh)> {
    let base = rbox(Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.32, 0.08, 0.22), 0.02);
    let tilt = Quat::from_rotation_x(-0.45);
    let panel = rbox_rot(
        Vec3::new(0.0, 0.32, 0.0),
        Vec3::new(0.23, 0.23, 0.03),
        0.01,
        tilt,
    );
    let mut cubes = Vec::new();
    let n = tilt * Vec3::Z;
    for i in 0..10 {
        for j in 0..10 {
            let off = Vec3::new(-0.2 + 0.044 * i as f32, -0.2 + 0.044 * j as f32, 0.032);
            cubes.push(quad(
                Vec3::new(0.0, 0.32, 0.0) + tilt * off,
                n,
                tilt * Vec3::X,
                Vec2::splat(0.018),
            ));
        }
    }
    let legs = merged([
        rod(
            Vec3::new(-0.15, 0.16, 0.1),
            Vec3::new(-0.15, 0.3, 0.0),
            0.012,
            6,
        ),
        rod(
            Vec3::new(0.15, 0.16, 0.1),
            Vec3::new(0.15, 0.3, 0.0),
            0.012,
            6,
        ),
    ]);
    vec![
        (Mat::Aluminium, merged([base, panel, legs])),
        (Mat::Glass, merged(cubes)),
    ]
}

/// Put the things Armstrong and Aldrin left round Eagle while it waits for liftoff, and
/// clear them away when no flight back up is going on.
pub fn tranquility_props(world: &mut World) {
    use rocket_range::apollo::{LunarAscent, UpPhase};
    let lm = {
        let mut q = world.query::<&LunarAscent>();
        q.iter(world)
            .next()
            .map(|m| (m.lm, m.phase == UpPhase::Surface))
    };
    let have = {
        let mut q = world.query_filtered::<Entity, With<TranquilityProp>>();
        q.iter(world).collect::<Vec<_>>()
    };
    let Some((lm, surface)) = lm else {
        for e in have {
            world.despawn(e);
        }
        return;
    };
    if !have.is_empty() || !surface {
        return;
    }
    let Some(tf) = world.get::<Transform>(lm).copied() else {
        return;
    };
    if !world.contains_resource::<Assets<Mesh>>() {
        return;
    }
    let yaw = {
        let f = tf.rotation * Vec3::Z;
        Quat::from_rotation_y(f.x.atan2(f.z))
    };
    let props: [(&str, Vec2, Pieces); 5] = [
        ("flag", FLAG_AT, flag()),
        ("solar_wind", SOLAR_WIND_AT, solar_wind()),
        ("tv", TV_AT, tv_camera()),
        ("seismometer", SEISMOMETER_AT, seismometer()),
        ("reflector", REFLECTOR_AT, reflector()),
    ];
    for (name, at, pieces) in props {
        let off = (yaw * Vec3::new(at.x, 0.0, at.y)).as_dvec3();
        let mut p = tf.translation + off;
        let ground = world
            .get_resource::<engine::world::Ground>()
            .and_then(|g| g.0.height(p));
        let Some(g) = ground else {
            continue;
        };
        p.y = g;
        // The flag faces the lander; the rest face the way Eagle does.
        let turn = if name == "flag" {
            yaw * Quat::from_rotation_y(std::f32::consts::PI)
        } else {
            yaw
        };
        let root = world
            .spawn((
                Name::new(format!("tranquility {name}")),
                TranquilityProp,
                Transform::from_translation(p).with_rotation(turn),
            ))
            .id();
        for (i, (mat, mesh)) in pieces.into_iter().enumerate() {
            let key = format!("apollo/site/{name}/{i}");
            if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
                world
                    .resource_mut::<Assets<Mesh>>()
                    .insert_keyed(&key, mesh);
            }
            let m = materials::ensure(world, mat);
            let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m));
            world.spawn((Transform::default(), r, ChildOf(root)));
        }
    }
}
