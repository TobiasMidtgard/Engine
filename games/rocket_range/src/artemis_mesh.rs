//! SLS and Orion's looks for Artemis I ([`rocket_range::artemis`]), and pad 39B.
//!
//! The core stage in its orange foam: the forward skirt, the oxygen tank, the ribbed
//! intertank with the boosters' forward attach fittings, the long hydrogen tank with its
//! weld lands, the systems tunnel and the oxygen feedlines down one side, the engine section
//! and the boat tail's heat shield round four RS-25s. The five-segment boosters in white:
//! nose cone, frustum and forward skirt, five segments with their field joints, the aft
//! skirt, the nozzle, the separation motors. The white launch vehicle stage adapter, the
//! interim cryogenic propulsion stage (its hydrogen tank, the oxygen tank hung under it in
//! its truss, the RL10B-2 with its long nozzle), the Orion stage adapter. Orion: the
//! service module (radiator panels, foil, the main engine and its eight auxiliary thrusters,
//! the reaction control pods, the four solar wings that open once the fairings are gone),
//! the three fairing panels, the crew module (heat shield, the silver backshell's tiles,
//! windows, thrusters, the forward bay cover) and the launch abort system (the ogive cover,
//! the abort motor's four nozzles, the attitude control motor and the jettison motor).
//!
//! Pad 39B: mobile launcher 1's deck and tower with its umbilical arms (crew access arm,
//! service module, upper stage, core stage forward skirt and intertank umbilicals, the
//! tail service masts), and the pad's three lightning towers with their catenary wires.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef};
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{orient, placed, rbox, rbox_rot, revolve, rod};
use engine_vehicles::models::aircraft::toolkit::{self, merged};
use engine_vehicles::rocket::{Rocket, RocketPart};
use rocket_range::artemis::{at, part, sls};

/// A part already given its pieces.
#[derive(Component)]
pub struct SlsDressed;

/// One of Orion's solar wings: folded against the service module till the fairings go,
/// then swung out to `open` (its rotation about the hinge at `pivot`).
#[derive(Component, Clone, Copy, Debug)]
pub struct SolarWing {
    pub pivot: Vec3,
    pub open: Quat,
}

/// Pad 39B's pieces.
#[derive(Component)]
pub struct Pad39b;

type Pieces = Vec<(Mat, Mesh, Option<SolarWing>)>;

const WHITE: u32 = 0xeeede8;
const OFF_WHITE: u32 = 0xdedcd6;
const DARK: u32 = 0x2c2b29;
const ML_GREY: u32 = 0x9a9b98;

fn plain(list: Vec<(Mat, Mesh)>) -> Pieces {
    list.into_iter().map(|(m, x)| (m, x, None)).collect()
}

/// A band round the axis from `y0` to `y1` at radius `r` standing `out` proud.
fn band(y0: f32, y1: f32, r: f32, out: f32, seg: usize) -> Mesh {
    revolve(
        &[(y0, r - 0.01), (y0, r + out), (y1, r + out), (y1, r - 0.01)],
        seg,
        0.0,
        60.0,
    )
}

/// A bell from its throat at `top` to its exit at `bottom` about +Y: outside and inside.
fn bell(throat: f32, exit: f32, top: f32, bottom: f32, seg: usize, power: f32) -> (Mesh, Mesh) {
    let n = 16;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (
                top + (bottom - top) * t,
                throat + (exit - throat) * t.powf(power),
            )
        })
        .collect();
    let mut out = revolve(&prof, seg, 0.0, 50.0);
    orient(&mut out, |p| Vec3::new(p.x, 0.0, p.z));
    let inner: Vec<(f32, f32)> = prof
        .iter()
        .map(|&(y, r)| (y, (r - 0.015).max(0.01)))
        .collect();
    let mut inside = revolve(&inner, seg, 0.0, 50.0);
    orient(&mut inside, |p| -Vec3::new(p.x, 0.0, p.z));
    (out, inside)
}

// ---------------------------------------------------------------- the core stage

const CORE_HALF: f32 = 0.5 * sls::CORE_LENGTH_M;
const CORE_R: f32 = sls::CORE_RADIUS_M;

/// The core's stations (part frame, y up from its middle): the forward skirt's top, the
/// oxygen tank, the intertank, the hydrogen tank and the engine section.
mod core_at {
    use super::CORE_HALF;
    pub const SKIRT_BASE: f32 = CORE_HALF - 3.0;
    pub const LOX_BASE: f32 = SKIRT_BASE - 12.3;
    pub const INTERTANK_BASE: f32 = LOX_BASE - 6.7;
    pub const ENGINE_TOP: f32 = -CORE_HALF + 6.0;
}

/// The foam's shade: sprayed by hand in patches that came out a little lighter or darker,
/// browner where it is thicker over the domes and the intertank.
fn foam_tint(p: Vec3, darker: f32) -> Vec4 {
    let c = (Vec3::new(p.x, p.y * 0.4, p.z) / 1.3).floor();
    let r = toolkit::rand(c.x as i32, c.y as i32, c.z as i32, 22);
    let k = (0.93 + 0.12 * r) * (1.0 - darker);
    Vec4::new(k, k * (0.97 + 0.03 * r), k * 0.95, 1.0)
}

fn core() -> Pieces {
    use core_at::*;
    let h = CORE_HALF;
    // The stage's skin: one barrel 8.4 m across from the engine section to the skirt, the
    // forward skirt's open top ring.
    let prof = vec![
        (-h, 0.0),
        (-h, CORE_R - 0.25),
        (-h + 0.25, CORE_R),
        (h, CORE_R),
        (h, CORE_R - 0.15),
    ];
    let mut skin = revolve(&prof, 96, 0.0, 40.0);
    toolkit::tint(&mut skin, |p, _| {
        let intertank = (INTERTANK_BASE..LOX_BASE).contains(&p.y);
        let engine = p.y < ENGINE_TOP;
        foam_tint(
            p,
            if intertank {
                0.12
            } else if engine {
                0.06
            } else {
                0.0
            },
        )
    });
    let mut foam_bits = Vec::new();
    // Weld lands and the domes' rings show through the foam as faint bands.
    let mut y = ENGINE_TOP + 1.2;
    while y < INTERTANK_BASE - 1.0 {
        foam_bits.push(band(y - 0.05, y + 0.05, CORE_R, 0.012, 96));
        y += 3.3;
    }
    for y in [
        ENGINE_TOP,
        INTERTANK_BASE,
        LOX_BASE,
        SKIRT_BASE,
        LOX_BASE + 4.1,
        LOX_BASE + 8.2,
    ] {
        foam_bits.push(band(y - 0.08, y + 0.08, CORE_R, 0.025, 96));
    }
    // The intertank's stringers: 72 hat-section ribs under the foam.
    let mut ribs = Vec::new();
    for k in 0..72 {
        let a = TAU * k as f32 / 72.0;
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        ribs.push(rbox_rot(
            n * (CORE_R + 0.03) + Vec3::Y * (0.5 * (INTERTANK_BASE + LOX_BASE)),
            Vec3::new(0.035, 0.5 * (LOX_BASE - INTERTANK_BASE) - 0.15, 0.06),
            0.01,
            Quat::from_rotation_y(-a),
        ));
    }
    let mut ribs = merged(ribs);
    toolkit::tint(&mut ribs, |p, _| foam_tint(p, 0.16));
    // The boosters' forward attach fittings on the intertank's thrust beam, and the aft
    // attach rings' lugs on the engine section.
    let mut fittings = Vec::new();
    for side in [-1.0f32, 1.0] {
        fittings.push(rbox(
            Vec3::new(side * (CORE_R + 0.25), INTERTANK_BASE + 2.4, 0.0),
            Vec3::new(0.35, 0.7, 0.8),
            0.08,
        ));
        for dz in [-1.1f32, 1.1] {
            fittings.push(rbox(
                Vec3::new(side * (CORE_R + 0.15), -h + 4.5, dz),
                Vec3::new(0.25, 0.3, 0.35),
                0.05,
            ));
        }
    }
    // The systems tunnel and the two oxygen feedlines, down the side away from the tower's
    // umbilicals (+z), from the intertank into the engine section.
    let mut lines = Vec::new();
    let z_out = CORE_R;
    lines.push(rbox(
        Vec3::new(1.4, 0.5 * (INTERTANK_BASE + ENGINE_TOP), z_out + 0.16),
        Vec3::new(0.32, 0.5 * (INTERTANK_BASE - ENGINE_TOP), 0.2),
        0.12,
    ));
    for x in [-1.2f32, -0.4] {
        lines.push(rod(
            Vec3::new(x, INTERTANK_BASE + 0.8, z_out + 0.32),
            Vec3::new(x, ENGINE_TOP - 0.6, z_out + 0.32),
            0.27,
            16,
        ));
        // Brackets every few metres.
        let mut y = ENGINE_TOP + 1.0;
        while y < INTERTANK_BASE {
            lines.push(rbox(
                Vec3::new(x, y, z_out + 0.12),
                Vec3::new(0.12, 0.08, 0.16),
                0.02,
            ));
            y += 3.0;
        }
    }
    let mut lines = merged(lines);
    toolkit::tint(&mut lines, |p, _| foam_tint(p, 0.05));
    // The boat tail: the base heat shield (white flexible blankets over a dark frame) with
    // the four engines' openings left as dark rings, and the engine section's access doors.
    let mut base = Vec::new();
    base.push(revolve(
        &[(-h + 0.02, 0.0), (-h + 0.02, CORE_R - 0.25)],
        64,
        0.0,
        60.0,
    ));
    let mut rings = Vec::new();
    for (x, z) in [(1.6f32, 1.6f32), (-1.6, 1.6), (1.6, -1.6), (-1.6, -1.6)] {
        rings.push(placed(
            revolve(
                &[(-h, 1.05), (-h - 0.05, 1.05), (-h - 0.05, 1.35), (-h, 1.35)],
                32,
                0.0,
                60.0,
            ),
            Quat::IDENTITY,
            Vec3::new(x, 0.0, z),
        ));
    }
    let mut doors = Vec::new();
    for k in 0..4 {
        let a = FRAC_PI_4 + FRAC_PI_2 * k as f32;
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        doors.push(rbox_rot(
            n * (CORE_R + 0.01) + Vec3::Y * (-h + 3.2),
            Vec3::new(0.02, 0.8, 0.6),
            0.01,
            Quat::from_rotation_y(-a),
        ));
    }
    let mut doors = merged(doors);
    toolkit::tint(&mut doors, |p, _| foam_tint(p, 0.2));
    plain(vec![
        (Mat::Foam, skin),
        (Mat::Foam, merged(foam_bits)),
        (Mat::Foam, ribs),
        (Mat::Foam, lines),
        (Mat::Foam, doors),
        (Mat::Gunmetal, merged(fittings)),
        (Mat::Satin(OFF_WHITE), merged(std::mem::take(&mut base))),
        (Mat::Satin(DARK), merged(rings)),
    ])
}

/// An RS-25 on its part, turned onto its axis: the bell with its hatbands and the coolant
/// manifold at its exit, the throat, chamber and turbopumps' housings.
fn rs25(axis: Vec3) -> Pieces {
    let (out, inside) = bell(0.3, 1.15, 2.15, -2.15, 48, 0.55);
    let mut bands = Vec::new();
    for k in 1..6 {
        let t = k as f32 / 6.0;
        let y = 2.15 - 4.3 * t;
        let r = 0.3 + 0.85 * t.powf(0.55) + 0.02;
        bands.push(revolve(&[(y + 0.04, r), (y - 0.04, r)], 48, 0.0, 80.0));
    }
    bands.push(revolve(
        &[(-2.05, 1.16), (-2.05, 1.2), (-2.17, 1.2), (-2.17, 1.15)],
        48,
        0.0,
        60.0,
    ));
    let chamber = revolve(
        &[(2.15, 0.3), (2.35, 0.42), (2.75, 0.45), (2.9, 0.3)],
        24,
        0.0,
        50.0,
    );
    let pumps = merged([
        rbox(Vec3::new(0.55, 2.7, 0.0), Vec3::new(0.22, 0.35, 0.22), 0.1),
        rbox(Vec3::new(-0.55, 2.7, 0.0), Vec3::new(0.2, 0.3, 0.2), 0.1),
    ]);
    let q = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
    let turn = |m: Mesh| placed(m, q, Vec3::ZERO);
    plain(vec![
        (Mat::Stainless, turn(out)),
        (Mat::Soot, turn(inside)),
        (Mat::Gunmetal, turn(merged(bands))),
        (Mat::Copper, turn(chamber)),
        (Mat::Gunmetal, turn(pumps)),
    ])
}

// ---------------------------------------------------------------- the boosters

const SRB_HALF: f32 = 0.5 * sls::SRB_LENGTH_M;
const SRB_R: f32 = sls::SRB_RADIUS_M;

/// A five-segment booster on its part (`side` is the side of the core it stands on).
fn booster(side: f32) -> Pieces {
    let bottom = -SRB_HALF;
    let top = SRB_HALF;
    let mut prof = vec![
        (bottom + 0.2, 0.0),
        (bottom + 0.2, 2.62),
        (bottom + 0.5, 2.6),
        (bottom + 3.5, SRB_R + 0.04),
        (bottom + 3.6, SRB_R),
    ];
    prof.push((top - 9.4, SRB_R));
    // Frustum and the ogive nose with its cap.
    for k in 1..=12 {
        let t = k as f32 / 12.0;
        let y = top - 9.4 + 8.9 * t;
        let r = SRB_R * (1.0 - t * t).max(0.0).powf(0.55);
        prof.push((y, r.max(0.3)));
    }
    prof.push((top - 0.25, 0.26));
    prof.push((top, 0.0));
    let mut casing = revolve(&prof, 64, 0.0, 30.0);
    toolkit::tint(&mut casing, |p, _| {
        let k = if p.y < bottom + 3.5 { 0.93 } else { 1.0 };
        Vec4::new(k, k, k * 0.985, 1.0)
    });
    // Five segments: four field joints, and the factory joints halfway along each.
    let seg_len = (top - 9.4 - (bottom + 3.6)) / 5.0;
    let mut joints = Vec::new();
    for k in 1..5 {
        let y = bottom + 3.6 + seg_len * k as f32;
        joints.push(revolve(
            &[
                (y - 0.28, SRB_R + 0.005),
                (y - 0.2, SRB_R + 0.055),
                (y + 0.2, SRB_R + 0.055),
                (y + 0.28, SRB_R + 0.005),
            ],
            64,
            0.0,
            50.0,
        ));
    }
    for k in 0..5 {
        let y = bottom + 3.6 + seg_len * (k as f32 + 0.5);
        joints.push(band(y - 0.06, y + 0.06, SRB_R, 0.012, 64));
    }
    // The forward skirt's join to the frustum, and its black band.
    let mut dark = vec![band(top - 9.6, top - 9.2, SRB_R, 0.02, 64)];
    // The separation motors: four in the frustum, four on the aft skirt, on the side away
    // from the core; their dark nozzles.
    let mut motors = Vec::new();
    for k in 0..4 {
        let a = -0.55 + 0.37 * k as f32;
        let n = Vec3::new(side * a.cos(), 0.0, a.sin());
        motors.push(rbox_rot(
            n * 1.45 + Vec3::Y * (top - 5.2),
            Vec3::new(0.13, 0.5, 0.13),
            0.04,
            Quat::from_rotation_y(-a),
        ));
        motors.push(rbox_rot(
            n * 2.35 + Vec3::Y * (bottom + 1.9),
            Vec3::new(0.15, 0.6, 0.15),
            0.04,
            Quat::from_rotation_y(-a),
        ));
        dark.push(rbox_rot(
            n * 2.52 + Vec3::Y * (bottom + 1.5),
            Vec3::new(0.05, 0.12, 0.1),
            0.02,
            Quat::from_rotation_y(-a),
        ));
    }
    // The attach struts to the core: one forward into the intertank's thrust beam, three
    // aft at the engine section's ring.
    let gap_in = -side * SRB_R;
    let gap_out = -side * (at::SRB_X - CORE_R);
    let mut struts = Vec::new();
    let fwd = at::CORE_BASE + CORE_HALF + core_at::INTERTANK_BASE + 2.4 - SRB_HALF;
    struts.push(rbox(
        Vec3::new(0.5 * (gap_in + gap_out), fwd, 0.0),
        Vec3::new(0.5 * (gap_in - gap_out).abs() + 0.1, 0.25, 0.35),
        0.05,
    ));
    let aft = at::CORE_BASE + 4.5 - SRB_HALF;
    for (dy, dz) in [(0.0f32, 0.0f32), (0.15, 0.6), (-0.15, -0.6)] {
        struts.push(rod(
            Vec3::new(gap_in, aft + dy, dz),
            Vec3::new(gap_out, aft + dy, dz * 1.4),
            0.1,
            8,
        ));
    }
    struts.push(band(aft - 0.35, aft + 0.35, SRB_R, 0.09, 64));
    // The hold-down posts' shoes on the skirt's foot.
    for k in 0..4 {
        let a = FRAC_PI_4 + FRAC_PI_2 * k as f32;
        struts.push(rbox(
            Vec3::new(2.35 * a.cos(), bottom + 0.6, 2.35 * a.sin()),
            Vec3::new(0.3, 0.4, 0.3),
            0.05,
        ));
    }
    let (n_out, n_in) = bell(0.55, 1.95, bottom + 2.8, bottom - 0.3, 40, 0.7);
    plain(vec![
        (Mat::Satin(0xf2f1ec), casing),
        (Mat::Satin(0xdcdad4), merged(joints)),
        (Mat::Satin(DARK), merged(dark)),
        (Mat::Satin(0x3a3835), merged(motors)),
        (Mat::Gunmetal, merged(struts)),
        (Mat::Ablator, n_out),
        (Mat::Soot, n_in),
    ])
}

// ---------------------------------------------------------------- the upper stack

/// The launch vehicle stage adapter: 8.4 m tapering to 5 m.
fn lvsa() -> Pieces {
    let h = 0.5 * (at::LVSA_TOP - at::CORE_TOP);
    let mut cone = revolve(
        &[(-h, CORE_R), (-h + 0.6, CORE_R), (h - 0.4, 2.6), (h, 2.6)],
        96,
        0.0,
        25.0,
    );
    toolkit::tint(&mut cone, |p, _| {
        let k = 0.97 + 0.03 * toolkit::rand((p.y * 1.5) as i32, 0, 0, 5);
        Vec4::new(k, k, k, 1.0)
    });
    let mut seams = Vec::new();
    for k in 1..6 {
        let t = k as f32 / 6.0;
        let y = -h + 0.6 + (2.0 * h - 1.0) * t;
        let r = CORE_R + (2.6 - CORE_R) * t;
        seams.push(band(y - 0.02, y + 0.02, r, 0.01, 96));
    }
    // The separation joint at its foot.
    let joint = band(-h + 0.05, -h + 0.25, CORE_R, 0.04, 96);
    plain(vec![
        (Mat::Satin(WHITE), cone),
        (Mat::Satin(OFF_WHITE), merged(seams)),
        (Mat::Satin(0x6d6b67), joint),
    ])
}

/// The interim cryogenic propulsion stage: its hydrogen tank up top (white), the oxygen
/// tank hung under it in its truss, the equipment shelf.
fn icps() -> Pieces {
    let h = 0.5 * (at::ICPS_TOP - at::ICPS_BASE);
    let mut lh2 = Vec::new();
    let r = 2.55;
    let mut prof = vec![(h - 7.4, 0.0)];
    for k in 1..=6 {
        let a = k as f32 / 6.0 * FRAC_PI_2;
        prof.push((h - 7.4 + 0.9 * (1.0 - a.cos()) - 0.0, r * a.sin()));
    }
    prof.push((h - 0.3, r));
    prof.push((h, r - 0.1));
    prof.push((h, 0.0));
    lh2.push(revolve(&prof, 72, 0.0, 30.0));
    let mut panel_lines = Vec::new();
    let mut y = h - 6.0;
    while y < h - 0.5 {
        panel_lines.push(band(y - 0.02, y + 0.02, r, 0.01, 72));
        y += 1.3;
    }
    // The oxygen tank: an ellipsoid 3.2 m across.
    let mut lox_prof = Vec::new();
    for k in 0..=12 {
        let a = PI * k as f32 / 12.0;
        lox_prof.push((-h + 3.4 - 1.3 * a.cos(), (1.6 * a.sin()).max(0.0)));
    }
    let lox = revolve(&lox_prof, 48, 0.0, 40.0);
    let mut truss = Vec::new();
    for k in 0..8 {
        let a = TAU * k as f32 / 8.0;
        let b = a + TAU / 16.0;
        truss.push(rod(
            Vec3::new(1.5 * a.cos(), -h + 3.6, 1.5 * a.sin()),
            Vec3::new(2.4 * b.cos(), h - 7.2, 2.4 * b.sin()),
            0.05,
            6,
        ));
    }
    // The equipment shelf ring and its boxes, and the helium bottles.
    truss.push(band(h - 7.35, h - 7.15, 2.4, 0.15, 72));
    for k in 0..6 {
        let a = TAU * k as f32 / 6.0 + 0.3;
        truss.push(rbox(
            Vec3::new(2.15 * a.cos(), h - 7.0, 2.15 * a.sin()),
            Vec3::new(0.25, 0.15, 0.2),
            0.03,
        ));
    }
    plain(vec![
        (Mat::Satin(0xe7e6e1), merged(lh2)),
        (Mat::Satin(0xc9c7c1), merged(panel_lines)),
        (Mat::Aluminium, lox),
        (Mat::Gunmetal, merged(truss)),
    ])
}

/// The RL10B-2 with its extended carbon nozzle.
fn rl10(axis: Vec3) -> Pieces {
    let (out, inside) = bell(0.14, 1.07, 0.6, -3.5, 40, 0.6);
    let chamber = revolve(
        &[(0.6, 0.14), (0.8, 0.24), (1.3, 0.26), (1.5, 0.15)],
        20,
        0.0,
        50.0,
    );
    let ring = band(-0.95, -0.85, 0.55, 0.04, 40);
    // Up to the oxygen tank's bottom (1.6 m above the chamber): the injector dome, the
    // turbopump beside it, the feed lines and the conical thrust frame it hangs from.
    let dome = revolve(
        &[(1.5, 0.15), (1.62, 0.3), (1.85, 0.28), (1.95, 0.0)],
        24,
        0.0,
        40.0,
    );
    let mut works = vec![
        rbox(
            Vec3::new(0.42, 1.75, 0.0),
            Vec3::new(0.16, 0.28, 0.14),
            0.04,
        ),
        rbox(
            Vec3::new(-0.36, 1.7, 0.18),
            Vec3::new(0.12, 0.2, 0.12),
            0.03,
        ),
        rod(
            Vec3::new(0.42, 2.0, 0.0),
            Vec3::new(0.25, 3.15, 0.1),
            0.07,
            10,
        ),
        rod(
            Vec3::new(-0.36, 1.88, 0.18),
            Vec3::new(-0.2, 3.15, -0.2),
            0.06,
            10,
        ),
        rod(
            Vec3::new(0.42, 1.5, 0.0),
            Vec3::new(0.12, 1.3, 0.0),
            0.05,
            8,
        ),
    ];
    for k in 0..6 {
        let a = TAU * k as f32 / 6.0;
        let b = a + TAU / 12.0;
        works.push(rod(
            Vec3::new(0.28 * a.cos(), 1.9, 0.28 * a.sin()),
            Vec3::new(0.75 * b.cos(), 3.2, 0.75 * b.sin()),
            0.035,
            6,
        ));
    }
    works.push(band(3.12, 3.22, 0.78, 0.05, 40));
    let q = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
    let turn = |m: Mesh| placed(m, q, Vec3::ZERO);
    plain(vec![
        (Mat::Carbon, turn(out)),
        (Mat::Soot, turn(inside)),
        (Mat::Copper, turn(chamber)),
        (Mat::Gunmetal, turn(ring)),
        (Mat::Aluminium, turn(dome)),
        (Mat::Gunmetal, turn(merged(works))),
    ])
}

/// The Orion stage adapter: a short white cone.
fn osa() -> Pieces {
    let cone = revolve(&[(-0.75, 2.6), (0.75, 2.62)], 72, 0.0, 30.0);
    let ring = band(0.6, 0.75, 2.62, 0.03, 72);
    plain(vec![
        (Mat::Satin(WHITE), cone),
        (Mat::Satin(0x8a8884), ring),
    ])
}

// ---------------------------------------------------------------- Orion

/// The service module: 4 m across, white radiator panels and foil, the crew module adapter
/// on top, the aux thrusters and reaction control pods, and the solar wings.
fn esm() -> Pieces {
    let r = 2.0;
    let (bot, top) = (-2.4, 2.4);
    let body = revolve(
        &[(bot, 0.0), (bot, r), (top - 0.9, r), (top - 0.9, 0.0)],
        72,
        0.0,
        30.0,
    );
    // The crew module adapter: a ring tapering out to the crew module's base.
    let cma = revolve(
        &[(top - 0.9, r), (top - 0.6, 2.35), (top, 2.5), (top, 0.0)],
        72,
        0.0,
        30.0,
    );
    // Radiator panels on four quadrants, foil between them.
    let mut panels = Vec::new();
    let mut foil = Vec::new();
    for k in 0..8 {
        let a0 = TAU * k as f32 / 8.0 + 0.06;
        let a1 = TAU * (k + 1) as f32 / 8.0 - 0.06;
        let mut ring = Vec::new();
        let n = 6;
        for i in 0..=n {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            ring.push((a.cos(), a.sin()));
        }
        let (y0, y1) = (bot + 0.5, top - 1.05);
        let rr = r + 0.02;
        let mut quads = Vec::new();
        for w in ring.windows(2) {
            let (c0, c1) = (
                Vec3::new(w[0].0, 0.0, w[0].1),
                Vec3::new(w[1].0, 0.0, w[1].1),
            );
            let n = (c0 + c1).normalize();
            let half_w = 0.5 * (c1 - c0).length() * rr;
            quads.push(engine_vehicles::craft::mesh::shapes::quad(
                n * rr + Vec3::Y * 0.5 * (y0 + y1),
                n,
                Vec3::Y,
                Vec2::new(0.5 * (y1 - y0), half_w),
            ));
        }
        let mut m = merged(quads);
        orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
        if k % 2 == 0 {
            panels.push(m);
        } else {
            foil.push(m);
        }
    }
    let mut gold = vec![band(bot, bot + 0.5, r, 0.03, 72)];
    gold.push(revolve(
        &[(bot - 0.01, 0.0), (bot - 0.01, r)],
        72,
        0.0,
        60.0,
    ));
    // The eight auxiliary thrusters round the base, and the reaction control pods (four
    // pods of six) near the top.
    let mut thrusters = Vec::new();
    let mut nozzles = Vec::new();
    for k in 0..8 {
        let a = TAU * k as f32 / 8.0 + TAU / 16.0;
        let c = Vec3::new(1.55 * a.cos(), bot - 0.1, 1.55 * a.sin());
        let (o, i) = bell(0.04, 0.13, 0.0, -0.4, 16, 0.6);
        nozzles.push(placed(o, Quat::IDENTITY, c));
        nozzles.push(placed(i, Quat::IDENTITY, c));
    }
    for k in 0..4 {
        let a = TAU * k as f32 / 4.0 + FRAC_PI_4;
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        thrusters.push(rbox_rot(
            n * (r + 0.15) + Vec3::Y * (top - 1.4),
            Vec3::new(0.15, 0.3, 0.25),
            0.05,
            Quat::from_rotation_y(-a),
        ));
    }
    // The wings' hinges.
    let mut hinges = Vec::new();
    let mut pieces = plain(vec![
        (Mat::Satin(0xf1f1ee), body),
        (Mat::Satin(0xe2e1dc), cma),
        (Mat::Panels(0xf4f4f0), merged(panels)),
        (Mat::Aluminium, merged(foil)),
        (Mat::Gold, merged(gold)),
        (Mat::Satin(0xbdbab3), merged(thrusters)),
        (Mat::Niobium, merged(nozzles)),
    ]);
    for k in 0..4 {
        let a = TAU * k as f32 / 4.0 + FRAC_PI_4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let pivot = out * (r + 0.1) + Vec3::Y * (bot + 1.0);
        hinges.push(rbox(pivot, Vec3::splat(0.12), 0.03));
        let (frame, cells) = solar_wing();
        // Built along +x from the hinge, its cells facing +y; turned out along `out`.
        let turn = Quat::from_rotation_arc(Vec3::X, out);
        let wing = SolarWing { pivot, open: turn };
        pieces.push((Mat::Gunmetal, frame, Some(wing)));
        pieces.push((Mat::Solar, cells, Some(wing)));
    }
    pieces.push((Mat::Gunmetal, merged(hinges), None));
    pieces
}

/// One solar wing: three panels 2 m wide on a yoke, 7 m from the hinge; along +x, the
/// cells facing ±y.
fn solar_wing() -> (Mesh, Mesh) {
    let mut frame = Vec::new();
    let mut cells = Vec::new();
    frame.push(rod(Vec3::ZERO, Vec3::X * 0.9, 0.05, 8));
    for k in 0..3 {
        let x0 = 0.9 + 2.05 * k as f32;
        frame.push(rbox(
            Vec3::new(x0 + 1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.025, 1.0),
            0.01,
        ));
        cells.push(rbox(
            Vec3::new(x0 + 1.0, 0.0, 0.0),
            Vec3::new(0.97, 0.035, 0.97),
            0.005,
        ));
    }
    (merged(frame), merged(cells))
}

/// The service module's main engine (a Shuttle OMS engine), on its part.
fn oms_e(axis: Vec3) -> Pieces {
    let (out, inside) = bell(0.13, 0.55, 0.9, -1.05, 36, 0.6);
    let q = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
    plain(vec![
        (Mat::Niobium, placed(out, q, Vec3::ZERO)),
        (Mat::Soot, placed(inside, q, Vec3::ZERO)),
    ])
}

/// The three fairing panels round the service module.
fn fairings() -> Pieces {
    let (r, h) = (2.6, 2.6);
    let shell = revolve(&[(-h, r), (h - 0.3, r), (h, r - 0.25)], 72, 0.0, 30.0);
    let mut seams = Vec::new();
    for k in 0..3 {
        let a = TAU * k as f32 / 3.0 + 0.2;
        seams.push(rbox_rot(
            Vec3::new(r * a.cos(), 0.0, r * a.sin()),
            Vec3::new(0.02, h - 0.1, 0.05),
            0.01,
            Quat::from_rotation_y(-a),
        ));
    }
    seams.push(band(-h, -h + 0.12, r, 0.02, 72));
    plain(vec![
        (Mat::Satin(WHITE), shell),
        (Mat::Satin(0x7c7a76), merged(seams)),
    ])
}

/// The crew module: the heat shield, the backshell's silver tiles, the forward bay cover,
/// windows and thrusters.
fn crew_module() -> Pieces {
    let h = 0.5 * sls::CM_HEIGHT_M;
    let rb = sls::CM_RADIUS_M;
    // The heat shield: a shallow cap 5 m across.
    let mut shield = Vec::new();
    for k in 0..=10 {
        let t = k as f32 / 10.0;
        shield.push((-h - 0.32 * (1.0 - t * t), rb * t));
    }
    let shield = revolve(&shield, 72, 0.0, 30.0);
    // The backshell: the shoulder, then the cone (32.5° from the axis) to the forward bay.
    let top_r = 1.0;
    let prof = vec![
        (-h, rb),
        (-h + 0.1, rb - 0.02),
        (h - 0.75, top_r + 0.15),
        (h - 0.7, top_r),
    ];
    let mut back = revolve(&prof, 96, 0.0, 30.0);
    // The tiles: a grid of slightly differing silver squares.
    toolkit::tint(&mut back, |p, _| {
        let a = p.z.atan2(p.x);
        let c = ((a * 24.0 / PI).floor() as i32, (p.y * 3.5).floor() as i32);
        let r = toolkit::rand(c.0, c.1, 0, 41);
        let k = 0.86 + 0.16 * r;
        Vec4::new(k, k, k * 1.01, 1.0)
    });
    let mut grid = Vec::new();
    let mut y = -h + 0.3;
    while y < h - 0.8 {
        let t = (y + h) / (2.0 * h - 0.75);
        let r = rb + (top_r + 0.15 - rb) * t;
        grid.push(band(y - 0.008, y + 0.008, r, 0.006, 96));
        y += 0.29;
    }
    // The forward bay cover over the parachutes, and the docking ring.
    let bay = revolve(
        &[
            (h - 0.7, top_r),
            (h - 0.2, top_r - 0.05),
            (h, top_r - 0.25),
            (h, 0.0),
        ],
        64,
        0.0,
        30.0,
    );
    let dock = band(h - 0.05, h + 0.12, 0.6, 0.05, 48);
    // Windows: four in the cone, one in the hatch.
    let mut windows = Vec::new();
    for (k, a) in [
        (0, -0.45f32),
        (1, -0.15),
        (2, 0.15),
        (3, 0.45),
        (4, PI - 0.0),
    ]
    .into_iter()
    {
        let _ = k;
        let y = if a == PI { -0.15 } else { 0.35 };
        let t = (y + h) / (2.0 * h - 0.75);
        let r = rb + (top_r + 0.15 - rb) * t + 0.03;
        let n = Vec3::new(a.sin(), 0.0, -a.cos());
        let slope = Quat::from_axis_angle(n.cross(Vec3::Y).normalize(), -0.567);
        windows.push(rbox_rot(
            n * r + Vec3::Y * y,
            Vec3::new(0.16, 0.13, 0.01),
            0.04,
            slope * Quat::from_rotation_arc(Vec3::Z, n),
        ));
    }
    // The reaction control thrusters' ports: twelve round the cone.
    let mut ports = Vec::new();
    for k in 0..12 {
        let a = TAU * k as f32 / 12.0 + 0.1;
        let y = 0.85;
        let t = (y + h) / (2.0 * h - 0.75);
        let r = rb + (top_r + 0.15 - rb) * t;
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        ports.push(rbox_rot(
            n * r + Vec3::Y * y,
            Vec3::new(0.02, 0.08, 0.08),
            0.03,
            Quat::from_rotation_y(-a),
        ));
    }
    plain(vec![
        (Mat::Ablator, shield),
        (Mat::Aluminium, back),
        (Mat::Satin(0x9a9892), merged(grid)),
        (Mat::Satin(0xe9e8e4), bay),
        (Mat::Gunmetal, dock),
        (Mat::Glass, merged(windows)),
        (Mat::Soot, merged(ports)),
    ])
}

/// The launch abort system: the ogive cover over the crew module, the abort motor with its
/// four nozzles, the attitude control motor's ring and the jettison motor with its nose.
fn abort_system() -> Pieces {
    let len = at::TOP - at::CM_BASE;
    let h = 0.5 * len;
    // Part frame: the crew module's base at -h, the tip at +h.
    let base = -h;
    let cm_top = base + sls::CM_HEIGHT_M;
    let mut cover = vec![
        (base, sls::CM_RADIUS_M + 0.1),
        (base + 0.4, sls::CM_RADIUS_M + 0.08),
    ];
    for k in 1..=10 {
        let t = k as f32 / 10.0;
        let y = base + 0.4 + (cm_top + 0.6 - base - 0.4) * t;
        let r = (sls::CM_RADIUS_M + 0.08) * (1.0 - t).powf(0.8) + 0.55 * t;
        cover.push((y, r));
    }
    let cover = revolve(&cover, 72, 0.0, 30.0);
    // The tower: the abort motor from the cover up, its nozzle ring, the attitude control
    // motor and the jettison motor, and the nose.
    let y0 = cm_top + 0.6;
    let tower = revolve(
        &[
            (y0, 0.55),
            (y0 + 0.4, 0.5),
            (h - 2.2, 0.5),
            (h - 2.0, 0.6),
            (h - 1.4, 0.6),
            (h - 1.2, 0.42),
            (h - 0.4, 0.38),
            (h - 0.1, 0.18),
            (h, 0.0),
        ],
        48,
        0.0,
        30.0,
    );
    let mut nozzles = Vec::new();
    // The abort motor's four reverse-flow nozzles, canted 25° out, near its top.
    for k in 0..4 {
        let a = TAU * k as f32 / 4.0 + FRAC_PI_4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let dir = (out * 0.42 - Vec3::Y).normalize();
        let (o, i) = bell(0.1, 0.28, 0.0, -0.7, 20, 0.6);
        let q = Quat::from_rotation_arc(-Vec3::Y, dir);
        let c = out * 0.5 + Vec3::Y * (h - 2.6);
        nozzles.push(placed(o, q * Quat::from_rotation_x(PI), c));
        nozzles.push(placed(i, q * Quat::from_rotation_x(PI), c));
    }
    // The attitude control motor's eight ports and the jettison motor's four nozzles.
    let mut ports = Vec::new();
    for k in 0..8 {
        let a = TAU * k as f32 / 8.0;
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        ports.push(rbox_rot(
            n * 0.6 + Vec3::Y * (h - 1.7),
            Vec3::new(0.03, 0.09, 0.09),
            0.04,
            Quat::from_rotation_y(-a),
        ));
    }
    for k in 0..4 {
        let a = TAU * k as f32 / 4.0;
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        ports.push(rbox_rot(
            n * 0.42 + Vec3::Y * (h - 1.05),
            Vec3::new(0.05, 0.12, 0.1),
            0.04,
            Quat::from_rotation_y(-a),
        ));
    }
    let bands = merged([
        band(h - 2.05, h - 1.95, 0.6, 0.02, 48),
        band(y0 + 0.4, y0 + 0.55, 0.5, 0.03, 48),
    ]);
    plain(vec![
        (Mat::Satin(0xf3f2ee), cover),
        (Mat::Satin(0xf3f2ee), tower),
        (Mat::Satin(0x55524d), bands),
        (Mat::Soot, merged(nozzles)),
        (Mat::Soot, merged(ports)),
    ])
}

// ---------------------------------------------------------------- dressing

fn pieces(catalog: &str, spec: &engine_vehicles::rocket::PartSpec) -> Pieces {
    let axis = |s: &engine_vehicles::rocket::PartSpec| s.engine.as_ref().map(|e| e.axis);
    match catalog {
        "sls:core" => core(),
        "sls:srb" => booster(spec.position.x.signum()),
        "sls:rs25" => axis(spec).map_or_else(Vec::new, rs25),
        "sls:lvsa" => lvsa(),
        "sls:icps" => icps(),
        "sls:rl10" => axis(spec).map_or_else(Vec::new, rl10),
        "sls:osa" => osa(),
        "orion:esm" => esm(),
        "orion:omse" => axis(spec).map_or_else(Vec::new, oms_e),
        "orion:fairings" => fairings(),
        "orion:cm" => crew_module(),
        "orion:las" => abort_system(),
        _ => Vec::new(),
    }
}

/// Give SLS and Orion's parts their pieces.
pub fn dress_sls(world: &mut World) {
    let mut todo: Vec<(Entity, engine_vehicles::rocket::PartSpec)> = Vec::new();
    {
        let mut q = world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<SlsDressed>>();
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
            if spec.catalog.starts_with("sls:") || spec.catalog.starts_with("orion:") {
                todo.push((e, spec.clone()));
            }
        }
    }
    if todo.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    for (e, spec) in todo {
        for (i, (mat, mesh, wing)) in pieces(&spec.catalog, &spec).into_iter().enumerate() {
            let key = format!("sls/{}/{}/{i}", spec.catalog, spec.part);
            if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
                world
                    .resource_mut::<Assets<Mesh>>()
                    .insert_keyed(&key, mesh);
            }
            let m = materials::ensure(world, mat);
            let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m));
            let mut piece = world.spawn((Transform::default(), r, ChildOf(e)));
            if let Some(w) = wing {
                piece.insert((w, folded(w)));
            }
        }
        world.entity_mut(e).insert(SlsDressed);
    }
}

/// A wing folded flat against the service module, swung down along it.
fn folded(w: SolarWing) -> Transform {
    let down = w.open * Quat::from_rotation_z(-FRAC_PI_2 * 0.98);
    Transform {
        translation: w.pivot.as_dvec3(),
        rotation: down,
        scale: Vec3::splat(0.999),
    }
}

/// The wings open once the fairings round them and the core stage are gone, swinging out
/// over half a minute of real time.
pub fn solar_wing_motion(
    time: Res<Time>,
    mut wings: Query<(&SolarWing, &ChildOf, &mut Transform)>,
    parts: Query<&ChildOf, With<RocketPart>>,
    rockets: Query<&Rocket>,
) {
    let dt = time.delta_secs().min(0.1);
    for (w, child, mut tf) in &mut wings {
        let Some(rocket) = parts
            .get(child.parent())
            .ok()
            .and_then(|c| rockets.get(c.parent()).ok())
        else {
            continue;
        };
        // Folded under the fairings, and kept folded while the core stage still pushes
        // (Orion opened its wings some 20 minutes up, after the core stage had gone).
        let covered = rocket.parts.iter().any(|&i| {
            rocket
                .design
                .parts
                .get(i)
                .is_some_and(|p| p.part == part::FAIRINGS || p.part == part::CORE)
        });
        let want = if covered { folded(*w).rotation } else { w.open };
        if tf.rotation.angle_between(want) > 1e-4 {
            let step = (dt / 30.0 * PI).min(1.0);
            let a = tf.rotation.angle_between(want);
            let t = if a <= step { 1.0 } else { step / a };
            tf.rotation = tf.rotation.slerp(want, t);
        }
    }
}

// ---------------------------------------------------------------- pad 39B

/// Mobile launcher 1's tower: 12 m square, beside the stack on its −z side.
const TOWER_AT: Vec3 = Vec3::new(0.0, 0.0, -19.5);
const TOWER_HALF: f32 = 6.0;
const TOWER_TOP: f32 = 110.0;
const LEVEL: f32 = 6.1;

fn tower_pieces() -> Vec<(Mat, Mesh)> {
    let t = TOWER_AT;
    let s = TOWER_HALF;
    let corners = [
        Vec3::new(-s, 0.0, -s),
        Vec3::new(s, 0.0, -s),
        Vec3::new(s, 0.0, s),
        Vec3::new(-s, 0.0, s),
    ];
    let mut steel = Vec::new();
    let mut grating = Vec::new();
    for c in corners {
        steel.push(rod(t + c, t + c + Vec3::Y * TOWER_TOP, 0.5, 6));
    }
    for k in 0..4 {
        let mid = 0.5 * (corners[k] + corners[(k + 1) % 4]);
        steel.push(rod(t + mid, t + mid + Vec3::Y * TOWER_TOP, 0.3, 6));
    }
    let mut y = 0.0;
    let mut level = 0;
    while y < TOWER_TOP - 0.1 {
        let top = (y + LEVEL).min(TOWER_TOP);
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let mid = 0.5 * (a + b);
            steel.push(rod(t + a + Vec3::Y * top, t + b + Vec3::Y * top, 0.25, 4));
            for (p, q) in [(a, mid), (mid, b)] {
                let (lo, hi) = if level % 2 == 0 { (p, q) } else { (q, p) };
                steel.push(rod(t + lo + Vec3::Y * y, t + hi + Vec3::Y * top, 0.14, 4));
            }
        }
        grating.push(rbox(
            t + Vec3::Y * (top - 0.15),
            Vec3::new(s - 0.2, 0.12, s - 0.2),
            0.02,
        ));
        y = top;
        level += 1;
    }
    // The elevator shaft and the stairs' enclosure up one side.
    let shaft = rbox(
        t + Vec3::new(0.0, 0.5 * TOWER_TOP, -s + 1.6),
        Vec3::new(1.4, 0.5 * TOWER_TOP, 1.4),
        0.05,
    );
    // The umbilical arms toward the stack (+z from the tower), at the heights of the parts
    // they serve: the crew access arm with its white room at Orion's hatch, the service
    // module's umbilical, the upper stage's, the core stage's forward skirt and intertank
    // umbilicals.
    let face = t.z + s;
    let mut arms = Vec::new();
    let mut white = Vec::new();
    let arm = |y: f32, reach: f32, w: f32, x: f32| {
        rbox(
            Vec3::new(x, y, face + 0.5 * reach),
            Vec3::new(w, 0.9, 0.5 * reach),
            0.08,
        )
    };
    let cm_hatch = at::CM_BASE + 1.4;
    let reach_cm = -face - sls::CM_RADIUS_M - 0.6;
    arms.push(arm(cm_hatch - 1.2, reach_cm - 2.0, 1.4, 0.0));
    white.push(rbox(
        Vec3::new(0.0, cm_hatch, -sls::CM_RADIUS_M - 1.6),
        Vec3::new(1.6, 1.6, 1.0),
        0.1,
    ));
    let esm_y = at::ESM_BASE + 2.0;
    arms.push(arm(esm_y, -face - 2.7, 0.8, 1.8));
    let icps_y = at::ICPS_TOP - 2.0;
    arms.push(arm(icps_y, -face - 2.7, 0.8, -1.8));
    let skirt_y = at::CORE_TOP - 1.5;
    arms.push(arm(skirt_y, -face - CORE_R - 0.3, 1.0, 1.5));
    let intertank_y = at::CORE_BASE + CORE_HALF + core_at::INTERTANK_BASE + 3.4;
    arms.push(arm(intertank_y, -face - CORE_R - 0.3, 1.2, -1.5));
    // Hoses hanging from the arms' ends.
    for (y, x, reach) in [
        (esm_y, 1.8, -face - 2.7),
        (icps_y, -1.8, -face - 2.7),
        (skirt_y, 1.5, -face - CORE_R - 0.3),
        (intertank_y, -1.5, -face - CORE_R - 0.3),
    ] {
        arms.push(rod(
            Vec3::new(x, y - 0.9, face + reach - 0.3),
            Vec3::new(x * 0.6, y - 3.0, face + reach + 0.2),
            0.15,
            8,
        ));
    }
    // The tower's crane boom at the top and the lightning mast on it.
    arms.push(rbox(
        t + Vec3::new(0.0, TOWER_TOP + 1.0, 2.0),
        Vec3::new(1.0, 1.0, 9.0),
        0.1,
    ));
    // The deck: 41 by 48 m round the exhaust opening under the stack, and the tail
    // service masts on it, and the posts the boosters stand on.
    let mut deck = Vec::new();
    let (dx, dz) = (24.0, 20.5);
    let (hx, hz) = (11.5, 4.0);
    let d = 0.6;
    for (cx, cz, ex, ez) in [
        (0.0, -(hz + dz) * 0.5, dx, (dz - hz) * 0.5),
        (0.0, (hz + dz) * 0.5, dx, (dz - hz) * 0.5),
        (-(hx + dx) * 0.5, 0.0, (dx - hx) * 0.5, hz),
        ((hx + dx) * 0.5, 0.0, (dx - hx) * 0.5, hz),
    ] {
        deck.push(rbox(
            Vec3::new(cx, -d + 0.05, cz - 3.0),
            Vec3::new(ex, d, ez),
            0.05,
        ));
    }
    let mut masts = Vec::new();
    for x in [-3.2f32, 3.2] {
        masts.push(rbox(
            Vec3::new(x, 5.0, -CORE_R - 2.6),
            Vec3::new(1.2, 5.0, 1.6),
            0.1,
        ));
    }
    for side in [-1.0f32, 1.0] {
        for k in 0..4 {
            let a = FRAC_PI_4 + FRAC_PI_2 * k as f32;
            masts.push(rbox(
                Vec3::new(side * at::SRB_X + 2.35 * a.cos(), 0.25, 2.35 * a.sin()),
                Vec3::new(0.45, 0.3, 0.45),
                0.05,
            ));
        }
    }
    vec![
        (Mat::Satin(ML_GREY), merged(steel)),
        (Mat::Satin(0x6f706d), merged(grating)),
        (Mat::Satin(0xb9bab6), shaft),
        (Mat::Satin(0xa7a8a4), merged(arms)),
        (Mat::Satin(0xe6e5e0), merged(white)),
        (Mat::Satin(0x7a7b78), merged(deck)),
        (Mat::Satin(0x8d8e8a), merged(masts)),
    ]
}

/// The pad's three lightning towers, 180 m tall round the pad, and the catenary wires from
/// their tops, sagging to each other and down to anchors in the ground.
fn lightning_pieces() -> Vec<(Mat, Mesh)> {
    let r = 150.0;
    let top = 180.0;
    let mut steel = Vec::new();
    let mut tips = Vec::new();
    let mut wires = Vec::new();
    let towers: Vec<Vec3> = (0..3)
        .map(|k| {
            let a = TAU * k as f32 / 3.0 + 0.4;
            Vec3::new(r * a.cos(), 0.0, r * a.sin())
        })
        .collect();
    for &c in &towers {
        // A three-legged lattice tapering from 6 m to 2 m, with a fibreglass mast on top.
        let legs: Vec<f32> = (0..3).map(|k| TAU * k as f32 / 3.0).collect();
        let at_h = |h: f32, a: f32| {
            let w = 6.0 + (2.0 - 6.0) * (h / (top - 20.0));
            c + Vec3::new(w * a.cos(), h, w * a.sin())
        };
        for &a in &legs {
            steel.push(rod(at_h(0.0, a), at_h(top - 20.0, a), 0.35, 6));
        }
        let mut h = 0.0;
        let mut k = 0;
        while h < top - 20.0 - 0.1 {
            let n = (h + 8.0).min(top - 20.0);
            for i in 0..3 {
                let (a, b) = (legs[i], legs[(i + 1) % 3]);
                steel.push(rod(at_h(n, a), at_h(n, b), 0.16, 4));
                let (lo, hi) = if k % 2 == 0 { (a, b) } else { (b, a) };
                steel.push(rod(at_h(h, lo), at_h(n, hi), 0.1, 4));
            }
            h = n;
            k += 1;
        }
        tips.push(rod(c + Vec3::Y * (top - 20.0), c + Vec3::Y * top, 0.5, 8));
    }
    let sag = |a: Vec3, b: Vec3, drop: f32| -> Vec<Mesh> {
        let n = 16;
        let p = |i: usize| {
            let t = i as f32 / n as f32;
            a.lerp(b, t) - Vec3::Y * (drop * 4.0 * t * (1.0 - t))
        };
        (0..n).map(|i| rod(p(i), p(i + 1), 0.05, 4)).collect()
    };
    for i in 0..3 {
        let (a, b) = (towers[i], towers[(i + 1) % 3]);
        wires.extend(sag(a + Vec3::Y * top, b + Vec3::Y * top, 35.0));
        // Down to ground anchors beyond each tower, away from the pad.
        let out = a.normalize_or_zero() * 120.0;
        wires.extend(sag(a + Vec3::Y * top, a + out + Vec3::Y * 1.0, 10.0));
    }
    vec![
        (Mat::Satin(0x8f908c), merged(steel)),
        (Mat::Satin(0xd9d6cc), merged(tips)),
        (Mat::Satin(0x3c3d3b), merged(wires)),
    ]
}

/// Pad 39B stands while SLS is on the range's pad, and goes with it.
pub fn pad_39b(world: &mut World) {
    let on_pad = {
        let mut q = world.query::<(&Rocket, &Transform)>();
        q.iter(world)
            .any(|(r, tf)| r.design.name.starts_with("SLS") && tf.translation.length() < 200_000.0)
    };
    let have: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<Pad39b>>();
        q.iter(world).collect()
    };
    if !on_pad {
        for e in have {
            world.despawn(e);
        }
        return;
    }
    if !have.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    let root = world
        .spawn((Transform::default(), Name::new("Pad 39B"), Pad39b))
        .id();
    let mut all = tower_pieces();
    all.extend(lightning_pieces());
    for (i, (mat, mesh)) in all.into_iter().enumerate() {
        let key = format!("sls/pad39b/{i}");
        if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
            world
                .resource_mut::<Assets<Mesh>>()
                .insert_keyed(&key, mesh);
        }
        let m = materials::ensure(world, mat);
        world.spawn((
            Transform::default(),
            MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m)),
            ChildOf(root),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sls_part_with_a_look_gets_pieces() {
        let d = rocket_range::artemis::sls_design();
        for p in &d.parts {
            let n = pieces(&p.catalog, p).len();
            if p.catalog.ends_with(":hidden") {
                assert_eq!(n, 0, "{}", p.name);
            } else {
                assert!(n > 0, "{} ({}) has no pieces", p.name, p.catalog);
            }
        }
    }
}
