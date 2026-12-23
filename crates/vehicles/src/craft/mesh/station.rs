//! Spacecraft systems and station parts: solar wings and radiators on their booms, batteries,
//! power plants, antennas, habitat modules (rigid, inflatable, cupola, spin ring), life
//! support racks, docking ports, lattice trusses, floats and the custom part, each built from
//! the same sizes its physics and collider use (`craft::systems`, `geometry::Form`).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Mat4, Quat, Vec2, Vec3};
use engine_render::Mesh;

use super::materials::Mat;
use super::parts::{Drawn, Paint, add, band, ring};
use super::shapes::*;
use crate::craft::Params;
use crate::craft::catalog::PartKind;
use crate::craft::geometry::{Form, custom_form};
use crate::craft::systems::{self, PANEL_BOOM};
use crate::models::aircraft::toolkit::{self, merged};

/// White thermal blanket (station module covers, radiators).
const BLANKET: u32 = 0xe9e7e0;
const RADIATOR: u32 = 0xf3f3ef;
const SIGNAL: u32 = 0xe8612b;

/// +Y turned onto +X (bodies of revolution laid along a mount's outward axis).
fn y_to_x() -> Quat {
    Quat::from_rotation_z(-FRAC_PI_2)
}

/// +Y turned onto +Z.
fn seg_for(r: f32) -> usize {
    ((40.0 + r * 14.0) as usize).clamp(32, 112)
}

/// A flat polygon face (both windings fixed to `n`).
fn face(pts: &[Vec3], n: Vec3) -> Mesh {
    let (u, v) = if n.y.abs() > 0.9 {
        (Vec3::X, Vec3::Z)
    } else {
        (n.cross(Vec3::Y).normalize_or(Vec3::X), Vec3::Y)
    };
    toolkit::fan(pts, n, |p| Vec2::new(p.dot(u), p.dot(v)))
}

/// The boom and hinge a wing-like panel hangs off (solar arrays, radiators).
fn boom(d: &mut Drawn, w: f32) {
    let r = (0.03 + w * 0.012).min(0.12);
    add(
        d,
        Mat::Gunmetal,
        rod(Vec3::ZERO, Vec3::X * PANEL_BOOM, r, 14),
    );
    add(
        d,
        Mat::Aluminium,
        rbox(Vec3::X * 0.06, Vec3::new(0.06, r * 2.2, r * 2.2), 0.01),
    );
    // The drive and yoke at the panel's root.
    add(
        d,
        Mat::Gunmetal,
        rbox(
            Vec3::X * (PANEL_BOOM - 0.04),
            Vec3::new(0.04, r * 1.4, (w * 0.5).min(r * 6.0)),
            0.01,
        ),
    );
}

pub fn solar_panel(d: &mut Drawn, p: &Params) {
    let (l, w) = systems::panel_dims(PartKind::SolarPanel, p);
    boom(d, w);
    let x0 = PANEL_BOOM;
    // Blankets folded accordion-style when stowed; drawn deployed as hinged panels with a
    // gap between them and a frame round each.
    let n = ((l / w.max(0.3)).round() as usize)
        .clamp(1, 16)
        .max((l / 2.5).ceil() as usize)
        .min(40);
    let step = l / n as f32;
    let gap = (step * 0.03).min(0.04);
    let t = 0.012;
    for k in 0..n {
        let c = Vec3::new(x0 + (k as f32 + 0.5) * step, 0.0, 0.0);
        add(
            d,
            Mat::Solar,
            rbox(c, Vec3::new(step * 0.5 - gap, t, w * 0.5 - 0.02), 0.002),
        );
        add(
            d,
            Mat::Aluminium,
            merged([
                rbox(
                    c + Vec3::Z * (w * 0.5 - 0.012),
                    Vec3::new(step * 0.5 - gap * 0.5, t * 1.4, 0.014),
                    0.003,
                ),
                rbox(
                    c - Vec3::Z * (w * 0.5 - 0.012),
                    Vec3::new(step * 0.5 - gap * 0.5, t * 1.4, 0.014),
                    0.003,
                ),
                rbox(
                    c + Vec3::X * (step * 0.5 - gap),
                    Vec3::new(0.008, t * 1.4, w * 0.5),
                    0.003,
                ),
            ]),
        );
    }
    // A mast down the middle on the back of big wings.
    if l > 6.0 {
        add(
            d,
            Mat::Gunmetal,
            rod(
                Vec3::new(x0, -t * 3.0, 0.0),
                Vec3::new(x0 + l, -t * 3.0, 0.0),
                0.03 + w * 0.004,
                10,
            ),
        );
    }
}

pub fn radiator(d: &mut Drawn, p: &Params) {
    let (l, w) = systems::panel_dims(PartKind::Radiator, p);
    boom(d, w);
    let x0 = PANEL_BOOM;
    let n = ((l / 2.0).ceil() as usize).clamp(1, 30);
    let step = l / n as f32;
    let t = 0.02;
    for k in 0..n {
        let c = Vec3::new(x0 + (k as f32 + 0.5) * step, 0.0, 0.0);
        add(
            d,
            Mat::Satin(RADIATOR),
            rbox(c, Vec3::new(step * 0.5 - 0.03, t, w * 0.5 - 0.03), 0.006),
        );
        // Flow tubes across the panel from manifold to manifold, raised on both faces.
        let tubes = ((step / 0.25).round() as usize).clamp(3, 12);
        let mut ribs = Vec::new();
        for j in 0..tubes {
            let x = c.x - step * 0.5 + 0.06 + (step - 0.12) * (j as f32 + 0.5) / tubes as f32;
            for side in [-1.0f32, 1.0] {
                ribs.push(rod(
                    Vec3::new(x, side * t, -(w * 0.5 - 0.05)),
                    Vec3::new(x, side * t, w * 0.5 - 0.05),
                    0.011,
                    6,
                ));
            }
        }
        add(d, Mat::Satin(0xd6d7d1), merged(ribs));
        // Hinge brackets at the joint behind this panel, where the panels fold.
        if k > 0 {
            for sz in [-1.0f32, 1.0] {
                add(
                    d,
                    Mat::Gunmetal,
                    rbox(
                        Vec3::new(c.x - step * 0.5, 0.0, sz * (w * 0.5 - 0.12)),
                        Vec3::new(0.05, t * 2.2, 0.06),
                        0.01,
                    ),
                );
            }
        }
    }
    // Coolant manifolds along both long edges.
    for s in [-1.0f32, 1.0] {
        add(
            d,
            Mat::Gunmetal,
            rod(
                Vec3::new(x0, 0.0, s * (w * 0.5 - 0.02)),
                Vec3::new(x0 + l, 0.0, s * (w * 0.5 - 0.02)),
                0.03,
                10,
            ),
        );
    }
}

pub fn battery(d: &mut Drawn, p: &Params) {
    let s = systems::box_dims(PartKind::Battery, p);
    let c = Vec3::new(s.x * 0.5, 0.0, 0.0);
    add(
        d,
        Mat::Satin(0x3a3d42),
        rbox(c, s * 0.5, s.min_element() * 0.06),
    );
    // Cooling ribs across the top and a connector block.
    let n = 6;
    for k in 0..n {
        let z = -s.z * 0.4 + s.z * 0.8 * k as f32 / (n - 1) as f32;
        add(
            d,
            Mat::Aluminium,
            rbox(
                Vec3::new(s.x * 0.5, s.y * 0.5 + s.y * 0.02, z),
                Vec3::new(s.x * 0.45, s.y * 0.03, s.z * 0.02),
                0.002,
            ),
        );
    }
    add(
        d,
        Mat::Satin(SIGNAL),
        rbox(
            Vec3::new(s.x, s.y * 0.25, 0.0),
            Vec3::new(s.x * 0.04, s.y * 0.1, s.z * 0.15),
            0.004,
        ),
    );
}

pub fn power_plant(d: &mut Drawn, p: &Params) {
    let s = systems::box_dims(PartKind::PowerPlant, p);
    match p.choice("kind") {
        // RTG: a finned cylinder off its mount on a short stand.
        0 => {
            let r = s.y * 0.22;
            let x0 = 0.5;
            add(
                d,
                Mat::Gunmetal,
                rod(Vec3::ZERO, Vec3::X * x0, r * 0.35, 12),
            );
            add(
                d,
                Mat::Niobium,
                placed(
                    revolve(
                        &[
                            (0.0, 0.0),
                            (0.0, r * 0.8),
                            (s.x - x0, r),
                            (s.x - x0, r * 0.4),
                            (s.x - x0 + 0.02, 0.0),
                        ],
                        24,
                        0.0,
                        30.0,
                    ),
                    y_to_x(),
                    Vec3::X * x0,
                ),
            );
            for k in 0..8 {
                let a = k as f32 / 8.0 * TAU;
                let dir = Vec3::new(0.0, a.cos(), a.sin());
                add(
                    d,
                    Mat::Niobium,
                    rbox_rot(
                        Vec3::X * (x0 + (s.x - x0) * 0.5) + dir * (s.y * 0.36),
                        Vec3::new((s.x - x0) * 0.46, s.y * 0.14, 0.006),
                        0.002,
                        Quat::from_rotation_x(a),
                    ),
                );
            }
        }
        // Fuel cell stack with its reactant lines.
        1 => {
            add(
                d,
                Mat::Aluminium,
                rbox(s * Vec3::new(0.5, 0.0, 0.0), s * 0.5, 0.02),
            );
            for k in 0..5 {
                let x = s.x * (0.15 + 0.17 * k as f32);
                add(
                    d,
                    Mat::Gunmetal,
                    rbox(Vec3::X * x, Vec3::new(0.01, s.y * 0.53, s.z * 0.53), 0.004),
                );
            }
            for (z, m) in [(-0.25, Mat::Satin(0x3b6fd1)), (0.25, Mat::Satin(0xd8dde4))] {
                add(
                    d,
                    m,
                    pipe(
                        &[
                            Vec3::new(s.x * 0.1, s.y * 0.5, z * s.z),
                            Vec3::new(s.x * 0.1, s.y * 0.62, z * s.z),
                            Vec3::new(s.x * 0.9, s.y * 0.62, z * s.z),
                        ],
                        s.y * 0.04,
                        8,
                    ),
                );
            }
        }
        // Fission reactor: core at the far end of a boom behind a conical shadow shield,
        // with its radiator fins round the boom.
        _ => {
            let r = s.y * 0.5;
            let core_l = s.x * 0.18;
            let shield_x = s.x - core_l - r * 0.6;
            add(
                d,
                Mat::Gunmetal,
                rod(Vec3::ZERO, Vec3::X * shield_x, r * 0.12, 12),
            );
            add(
                d,
                Mat::Stainless,
                placed(
                    revolve(
                        &[(0.0, 0.0), (0.0, r * 0.5), (r * 0.6, r), (r * 0.6, 0.0)],
                        32,
                        0.0,
                        30.0,
                    ),
                    y_to_x(),
                    Vec3::X * shield_x,
                ),
            );
            add(
                d,
                Mat::Copper,
                placed(
                    band(0.0, core_l, r * 0.45, 28),
                    y_to_x(),
                    Vec3::X * (s.x - core_l),
                ),
            );
            add(
                d,
                Mat::Gold,
                placed(
                    band(core_l * 0.1, core_l * 0.9, r * 0.47, 28),
                    y_to_x(),
                    Vec3::X * (s.x - core_l),
                ),
            );
            for k in 0..4 {
                let a = k as f32 / 4.0 * TAU + PI * 0.25;
                let dir = Vec3::new(0.0, a.cos(), a.sin());
                add(
                    d,
                    Mat::Satin(RADIATOR),
                    rbox_rot(
                        Vec3::X * (shield_x * 0.5) + dir * (r * 0.55),
                        Vec3::new(shield_x * 0.42, r * 0.45, 0.012),
                        0.004,
                        Quat::from_rotation_x(a),
                    ),
                );
            }
        }
    }
}

pub fn antenna(d: &mut Drawn, p: &Params) {
    let dia = p.get("diameter");
    let s = systems::box_dims(PartKind::Antenna, p);
    match p.choice("kind") {
        0 => {
            add(d, Mat::Gunmetal, rod(Vec3::ZERO, Vec3::X * 0.06, 0.05, 14));
            add(
                d,
                Mat::Alloy,
                rod(Vec3::X * 0.05, Vec3::X * s.x, 0.008 + dia * 0.05, 8),
            );
            add(
                d,
                Mat::Trim,
                moved(
                    revolve(&[(0.0, 0.0), (0.0, 0.015), (0.03, 0.0)], 10, 0.0, 60.0),
                    Vec3::X * s.x,
                ),
            );
        }
        // Parabolic dish facing +X on a gimbal mast, a feed on three struts.
        1 => {
            let base = 0.3;
            let rr = dia * 0.5;
            let f = 0.4 * dia;
            add(
                d,
                Mat::Gunmetal,
                rod(
                    Vec3::ZERO,
                    Vec3::X * base,
                    (0.04 + dia * 0.03).min(0.25),
                    14,
                ),
            );
            add(
                d,
                Mat::Gunmetal,
                rbox(
                    Vec3::X * (base - 0.03),
                    Vec3::splat(0.05 + dia * 0.04),
                    0.01,
                ),
            );
            let n = 16;
            let profile: Vec<(f32, f32)> = (0..=n)
                .map(|k| {
                    let r = rr * k as f32 / n as f32;
                    (r * r / (4.0 * f), r)
                })
                .collect();
            let back: Vec<(f32, f32)> = profile
                .iter()
                .map(|&(y, r)| (y - 0.01 - dia * 0.006, r))
                .collect();
            let seg = seg_for(rr);
            add(
                d,
                Mat::Satin(0xeeede8),
                placed(revolve_in(&profile, seg, 70.0), y_to_x(), Vec3::X * base),
            );
            add(
                d,
                Mat::Satin(0xd9d8d2),
                placed(revolve(&back, seg, 0.0, 70.0), y_to_x(), Vec3::X * base),
            );
            let rim_y = rr * rr / (4.0 * f);
            let feed = Vec3::X * (base + f);
            for k in 0..3 {
                let a = k as f32 / 3.0 * TAU;
                let at = Vec3::new(base + rim_y, rr * 0.92 * a.cos(), rr * 0.92 * a.sin());
                add(d, Mat::Gunmetal, rod(at, feed, 0.006 + dia * 0.004, 6));
            }
            add(
                d,
                Mat::Gold,
                placed(
                    band(-dia * 0.04, dia * 0.04, dia * 0.035, 16),
                    y_to_x(),
                    feed,
                ),
            );
        }
        // Phased array: a flat tiled panel facing +X.
        2 => {
            add(
                d,
                Mat::Gunmetal,
                rbox(Vec3::X * 0.04, Vec3::new(0.04, dia * 0.5, dia * 0.5), 0.01),
            );
            let n = ((dia / 0.12).round() as usize).clamp(2, 24);
            let t = dia / n as f32;
            let mut tiles = Vec::new();
            for i in 0..n {
                for j in 0..n {
                    let y = -dia * 0.5 + (i as f32 + 0.5) * t;
                    let z = -dia * 0.5 + (j as f32 + 0.5) * t;
                    tiles.push(rbox(
                        Vec3::new(0.09, y, z),
                        Vec3::new(0.012, t * 0.45, t * 0.45),
                        0.002,
                    ));
                }
            }
            add(d, Mat::Satin(0xdcdad0), merged(tiles));
        }
        // Laser terminal: a sunshaded telescope on a two-axis gimbal.
        _ => {
            let r = dia * 0.6;
            add(
                d,
                Mat::Gunmetal,
                rod(Vec3::ZERO, Vec3::X * 0.2, r * 0.3, 14),
            );
            add(
                d,
                Mat::Gold,
                rbox(Vec3::X * 0.25, Vec3::new(0.08, r * 0.9, r * 0.9), 0.01),
            );
            add(
                d,
                Mat::Satin(0xeceae4),
                placed(
                    revolve(
                        &[(0.0, r * 0.9), (s.x - 0.35, r), (s.x - 0.3, r * 1.02)],
                        32,
                        0.0,
                        40.0,
                    ),
                    y_to_x(),
                    Vec3::X * 0.3,
                ),
            );
            add(
                d,
                Mat::Soot,
                placed(
                    revolve_in(&[(0.02, r * 0.85), (s.x - 0.3, r * 0.98)], 32, 40.0),
                    y_to_x(),
                    Vec3::X * 0.3,
                ),
            );
            add(
                d,
                Mat::Glass,
                placed(
                    annulus(0.05, 0.0, r * 0.85, 32, true),
                    y_to_x(),
                    Vec3::X * 0.3,
                ),
            );
        }
    }
}

pub fn habitat(d: &mut Drawn, p: &Params, paint: Paint) {
    let (r, l) = (p.get("radius"), p.get("length"));
    let st = systems::habitat_stations(p);
    let seg = seg_for(r);
    match p.choice("kind") {
        1 => {
            add(d, Mat::Fabric(0xece6d6), revolve(&st, seg, 0.0, 60.0));
            // Restraint straps round the bladder.
            for k in 1..8 {
                let y = st[0].0 + (st[st.len() - 1].0 - st[0].0) * k as f32 / 8.0;
                let rr = crate::craft::geometry::lathe_radius(&st, y);
                add(d, Mat::Satin(0xbab3a2), ring(y, rr, 0.06, 0.01, seg));
            }
            let core = st[0].1;
            let h = l * 0.5;
            add(
                d,
                Mat::Aluminium,
                band(-h - 0.12, -h + 0.05, core * 1.05, seg),
            );
            add(
                d,
                Mat::Aluminium,
                band(h - 0.05, h + 0.12, core * 1.05, seg),
            );
            windows(d, r * 0.98, 0.0, 2, 0.25);
        }
        2 => {
            // Cupola: an aluminium frustum with six side windows and a round top window.
            add(d, Mat::Aluminium, revolve(&st, seg, 0.0, 30.0));
            let h = l * 0.5;
            let (y0, y1) = (st[1].0, st[2].0);
            let (r0, r1) = (st[1].1, st[2].1);
            let ym = (y0 + y1) * 0.5;
            for k in 0..6 {
                let a = k as f32 / 6.0 * TAU;
                let rm = (r0 + r1) * 0.5;
                let slope = ((r0 - r1) / (y1 - y0)).atan();
                let out = Vec3::new(a.cos(), 0.0, -a.sin());
                let n = (out * slope.cos() + Vec3::Y * slope.sin()).normalize();
                let c = out * (rm + 0.012) + Vec3::Y * ym;
                let up = (Vec3::Y * slope.cos() - out * slope.sin()).normalize();
                let side = n.cross(up);
                let hw = rm * 0.38;
                let hh = (y1 - y0) * 0.36;
                let pts = [
                    c - side * hw - up * hh,
                    c + side * hw - up * hh,
                    c + side * hw * 0.8 + up * hh,
                    c - side * hw * 0.8 + up * hh,
                ];
                add(d, Mat::Glass, face(&pts, n));
            }
            add(d, Mat::Glass, annulus(h + 0.005, 0.0, r1 * 0.7, seg, false));
            add(d, Mat::Gunmetal, ring(h, r1 * 0.85, 0.05, 0.02, seg));
        }
        3 => spin_ring(d, p, paint),
        _ => {
            add(d, Mat::Satin(BLANKET), revolve(&st, seg, 0.0, 30.0));
            // Debris-shield panels: slightly raised plates in rows round the barrel.
            let (y0, y1) = (st[1].0, st[2].0);
            let rows = ((y1 - y0) / 1.4).round().max(1.0) as usize;
            let cols = ((TAU * r) / 1.6).round().max(4.0) as usize;
            let rad = |_y: f32| r;
            let mut plates = Vec::new();
            for i in 0..rows {
                let y = y0 + (i as f32 + 0.5) * (y1 - y0) / rows as f32;
                for j in 0..cols {
                    if (i + j) % 3 == 0 {
                        continue;
                    }
                    let a = (j as f32 + 0.5) / cols as f32 * TAU;
                    plates.push(plate(
                        &rad,
                        a,
                        y,
                        TAU * r / cols as f32 * 0.94,
                        (y1 - y0) / rows as f32 * 0.94,
                    ));
                }
            }
            add(d, Mat::Satin(0xdedbd2), merged(plates));
            // Hatch rings and berthing flanges at both ends.
            let (yb, yt) = (st[0].0, st[st.len() - 1].0);
            let hatch = st[0].1;
            add(
                d,
                Mat::Aluminium,
                band(yb - 0.15, yb + 0.02, hatch * 1.04, seg),
            );
            add(
                d,
                Mat::Aluminium,
                band(yt - 0.02, yt + 0.15, hatch * 1.04, seg),
            );
            add(d, Mat::Gunmetal, bolt_ring(yb - 0.15, hatch * 1.04, 16));
            add(d, Mat::Gunmetal, bolt_ring(yt + 0.15, hatch * 1.04, 16));
            // Handrails in yellow along the barrel.
            for k in 0..4 {
                let a = k as f32 / 4.0 * TAU + 0.4;
                let out = Vec3::new(a.cos(), 0.0, -a.sin());
                let pts: Vec<Vec3> = (0..=6)
                    .map(|i| {
                        let y = y0 + 0.3 + (y1 - y0 - 0.6) * i as f32 / 6.0;
                        let lift = if i % 2 == 0 { 0.02 } else { 0.09 };
                        out * (r + lift) + Vec3::Y * y
                    })
                    .collect();
                add(d, Mat::Satin(0xe2b43a), pipe(&pts, 0.018, 6));
            }
            if p.get("crew") > 0.0 {
                windows(d, r, (y0 + y1) * 0.5, 1, 0.22);
            }
            let _ = paint;
        }
    }
    super::interior::habitat(d, p);
}

/// A raised plate on a cylinder.
fn plate(radius: &dyn Fn(f32) -> f32, a: f32, y: f32, w: f32, h: f32) -> Mesh {
    let rr = radius(y) + 0.015;
    cyl_plate(rr, a, y, w, h, 0.05, 0.0)
}

fn bolt_ring(y: f32, r: f32, n: usize) -> Mesh {
    merged((0..n).map(|k| {
        let a = k as f32 / n as f32 * TAU;
        let dir = Vec3::new(a.cos(), 0.0, -a.sin());
        rbox(dir * (r + 0.01) + Vec3::Y * y, Vec3::splat(0.03), 0.01)
    }))
}

/// Round windows set into a cylinder of radius `r` at height `y`.
fn windows(d: &mut Drawn, r: f32, y: f32, n: usize, size: f32) {
    for k in 0..n {
        let a = 0.6 + k as f32 / n as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, -a.sin());
        let q = Quat::from_rotation_arc(Vec3::Y, out);
        let c = out * (r + 0.005) + Vec3::Y * y;
        add(
            d,
            Mat::Gunmetal,
            placed(
                revolve(
                    &[(0.0, size * 1.25), (0.03, size * 1.2), (0.03, size * 1.02)],
                    24,
                    0.0,
                    40.0,
                ),
                q,
                c,
            ),
        );
        add(
            d,
            Mat::Glass,
            placed(annulus(0.02, 0.0, size, 24, false), q, c),
        );
    }
}

/// A point on a torus about +Y: `rr` to the tube's centre line, tube radius `t`; `a` round
/// the ring (from +X toward −Z), `phi` round the tube (0 outboard, π/2 on top).
fn torus_at(rr: f32, t: f32, a: f32, phi: f32) -> Vec3 {
    Vec3::new(a.cos(), 0.0, -a.sin()) * (rr + t * phi.cos()) + Vec3::Y * (t * phi.sin())
}

/// A patch of a torus's skin over `a0..a1` round the ring and `p0..p1` round the tube,
/// raised `lift` off the tube (shield plates, paint bands).
fn torus_patch(rr: f32, t: f32, (a0, a1): (f32, f32), (p0, p1): (f32, f32), lift: f32) -> Mesh {
    let nu = (((a1 - a0).abs() * rr / 0.6).ceil() as usize).clamp(2, 400);
    let nv = (((p1 - p0).abs() * t / 0.25).ceil() as usize).clamp(1, 64);
    let rows: Vec<Vec<Vec3>> = (0..=nv)
        .map(|i| {
            let phi = p0 + (p1 - p0) * i as f32 / nv as f32;
            (0..=nu)
                .map(|j| torus_at(rr, t + lift, a0 + (a1 - a0) * j as f32 / nu as f32, phi))
                .collect()
        })
        .collect();
    let mut m = toolkit::grid(&rows, false, false, |i, j| {
        Vec2::new(j as f32 * (a1 - a0).abs() * rr / nu as f32, i as f32 * 0.25)
    });
    orient(&mut m, |p| {
        let a = (-p.z).atan2(p.x);
        p - Vec3::new(a.cos(), 0.0, -a.sin()) * rr
    });
    m
}

/// A spinning habitat ring: a torus of pressurised modules on spokes round a docking hub,
/// braced by tension cables like a wheel's.
fn spin_ring(d: &mut Drawn, p: &Params, paint: Paint) {
    let rr = systems::ring_radius(p);
    let t = systems::ring_tube_radius(p);
    let hub = systems::ring_hub_radius(p);
    let seg = seg_for(rr).max(96);
    let out = |a: f32| Vec3::new(a.cos(), 0.0, -a.sin());
    let circle: Vec<(f32, f32)> = (0..=24)
        .map(|k| {
            let a = k as f32 / 24.0 * TAU;
            (t * a.sin(), rr + t * a.cos())
        })
        .collect();
    add(d, Mat::Satin(BLANKET), revolve(&circle, seg, 0.0, 80.0));
    let nseg = 12usize;
    let span = TAU / nseg as f32;
    // Joint collars between the modules sit `jw` either side of each joint.
    let jw = (t * 0.16).clamp(0.12, 0.4);
    let hatch_at = |k: usize| k % 3 == 1;
    // The window band: a dark belt round the outboard rim with a pinstripe either side.
    let wb = 0.24f32;
    for k in 0..nseg {
        let (a0, a1) = (k as f32 * span + jw / rr, (k + 1) as f32 * span - jw / rr);
        add(
            d,
            Mat::Satin(paint.secondary),
            torus_patch(rr, t, (a0, a1), (-wb, wb), 0.012),
        );
        add(
            d,
            Mat::Gloss(paint.accent),
            merged([
                torus_patch(rr, t, (a0, a1), (-wb - 0.075, -wb - 0.035), 0.012),
                torus_patch(rr, t, (a0, a1), (wb + 0.035, wb + 0.075), 0.012),
            ]),
        );
        // Shield plates in rows over the top and underside, in two tones.
        let cols = (((a1 - a0) * rr) / 2.2).round().max(2.0) as usize;
        let mut light = Vec::new();
        let mut dark = Vec::new();
        for (row, (p0, p1)) in [(0.62f32, 1.18f32), (1.22, 1.78), (1.96, 2.52)]
            .into_iter()
            .chain([(-1.18f32, -0.62f32), (-1.78, -1.22), (-2.52, -1.96)])
            .enumerate()
        {
            for c in 0..cols {
                let w = (a1 - a0) / cols as f32;
                let (b0, b1) = (
                    a0 + c as f32 * w + 0.05 / rr,
                    a0 + (c + 1) as f32 * w - 0.05 / rr,
                );
                let m = torus_patch(rr, t, (b0, b1), (p0, p1), 0.035);
                if (row + c + k) % 3 == 0 {
                    dark.push(m);
                } else {
                    light.push(m);
                }
            }
        }
        add(d, Mat::Satin(0xdedbd2), merged(light));
        add(d, Mat::Satin(0xcbc6ba), merged(dark));
        // Yellow handrails along the crown on stand-offs.
        for phi in [1.08f32, 2.06] {
            let n = 10;
            let pts: Vec<Vec3> = (0..=n)
                .map(|i| {
                    let a = a0 + 0.4 / rr + (a1 - a0 - 0.8 / rr) * i as f32 / n as f32;
                    let lift = if i % 2 == 0 { 0.04 } else { 0.13 };
                    torus_at(rr, t + lift, a, phi)
                })
                .collect();
            add(d, Mat::Satin(0xe2b43a), pipe(&pts, 0.02, 6));
        }
        // An airlock on the crown of every third module, with its hazard ring.
        if hatch_at(k) {
            let am = (k as f32 + 0.5) * span;
            let q = Quat::from_rotation_y(am);
            let c = out(am) * rr + Vec3::Y * (t - 0.12);
            let hr = (t * 0.42).min(1.0);
            add(
                d,
                Mat::Satin(0xe4e1d8),
                placed(
                    revolve(
                        &[(0.0, hr * 1.08), (0.42, hr * 1.08), (0.5, hr), (0.5, 0.0)],
                        48,
                        0.0,
                        30.0,
                    ),
                    q,
                    c,
                ),
            );
            add(
                d,
                Mat::Gunmetal,
                placed(ring(0.36, hr * 1.08, 0.08, 0.03, 48), q, c),
            );
            add(
                d,
                Mat::Gunmetal,
                placed(bolt_ring(0.52, hr * 0.8, 16), q, c),
            );
            add(
                d,
                Mat::Satin(SIGNAL),
                placed(annulus(0.505, hr * 0.62, hr * 0.74, 48, false), q, c),
            );
            add(
                d,
                Mat::Satin(0xcfccc4),
                placed(band(0.5, 0.53, hr * 0.6, 48), q, c),
            );
        }
    }
    // Windows in the dark belt, each in a frame; none under the airlocks' modules' joints.
    let nwin = (TAU * rr / 2.0).round() as usize;
    let mut glass = Vec::new();
    let mut frames = Vec::new();
    for k in 0..nwin {
        let a = (k as f32 + 0.5) / nwin as f32 * TAU;
        let ma = a.rem_euclid(span);
        if ma < (jw + 0.5) / rr || ma > span - (jw + 0.5) / rr {
            continue;
        }
        let (hw, hh) = (0.34, (wb * t * 0.62).min(0.42));
        let da = hw / (rr + t);
        let dp = hh / t;
        frames.push(torus_patch(
            rr,
            t,
            (a - da - 0.05 / rr, a + da + 0.05 / rr),
            (-dp - 0.05 / t, dp + 0.05 / t),
            0.03,
        ));
        glass.push(torus_patch(rr, t, (a - da, a + da), (-dp, dp), 0.045));
    }
    add(d, Mat::Gunmetal, merged(frames));
    add(d, Mat::Glass, merged(glass));
    // Joint collars between the modules, bolted both sides.
    for k in 0..nseg {
        let a = k as f32 * span;
        let profile = [
            (-jw, t * 0.99),
            (-jw, t * 1.06),
            (-jw * 0.7, t * 1.085),
            (jw * 0.7, t * 1.085),
            (jw, t * 1.06),
            (jw, t * 0.99),
        ];
        let q = Quat::from_rotation_y(a) * Quat::from_rotation_x(FRAC_PI_2);
        add(
            d,
            Mat::Aluminium,
            placed(revolve(&profile, 48, 0.0, 40.0), q, out(a) * rr),
        );
        add(
            d,
            Mat::Gunmetal,
            placed(
                merged([
                    bolt_ring(-jw - 0.02, t * 1.03, 28),
                    bolt_ring(jw + 0.02, t * 1.03, 28),
                ]),
                q,
                out(a) * rr,
            ),
        );
    }
    // Conduits round the inboard side of the tube.
    let mut conduits = Vec::new();
    for phi in [2.75f32, PI, 3.53] {
        let r0 = rr + (t + 0.09) * phi.cos();
        let y0 = (t + 0.09) * phi.sin();
        let prof: Vec<(f32, f32)> = (0..=10)
            .map(|i| {
                let b = i as f32 / 10.0 * TAU;
                (y0 + 0.055 * b.sin(), r0 + 0.055 * b.cos())
            })
            .collect();
        conduits.push(revolve(&prof, seg, 0.0, 80.0));
    }
    add(d, Mat::Gunmetal, merged(conduits));
    // Spokes: pressurised tunnels to the hub, ringed, with a cable tray along each.
    let spokes = if rr > 15.0 { 6 } else { 4 };
    let sr = (t * 0.32).min(1.2);
    for k in 0..spokes {
        let a = (k as f32 + 0.5) / spokes as f32 * TAU;
        let (i0, i1) = (out(a) * hub, out(a) * (rr - t * 0.9));
        add(d, Mat::Satin(0xdedbd2), rod(i0, i1, sr, 24));
        let q = Quat::from_rotation_arc(Vec3::Y, out(a));
        let n = ((rr - t - hub) / 3.0).round().max(2.0) as usize;
        let mut rings = Vec::new();
        for i in 0..=n {
            let s = hub + 0.4 + (rr - t * 0.9 - hub - 0.8) * i as f32 / n as f32;
            let w = if i == 0 || i == n { 0.3 } else { 0.12 };
            rings.push(placed(ring(0.0, sr, w, 0.05, 32), q, out(a) * s));
        }
        add(d, Mat::Aluminium, merged(rings));
        let side = Vec3::Y.cross(out(a)).normalize();
        for s in [-1.0f32, 1.0] {
            let off = side * s * (sr + 0.08) + Vec3::Y * sr * 0.4;
            add(d, Mat::Gunmetal, rod(i0 + off, i1 + off, 0.045, 8));
        }
    }
    // Tension cables from the hub's ends out to the ring's crown and keel, at every joint.
    let mut cables = Vec::new();
    for k in 0..nseg {
        let a = k as f32 * span;
        for s in [-1.0f32, 1.0] {
            let h = out(a + span * 0.5) * hub * 0.95 + Vec3::Y * s * t * 0.85;
            let r = torus_at(rr, t * 1.07, a, s * 2.2);
            cables.push(rod(h, r, 0.022, 5));
        }
    }
    add(d, Mat::Gunmetal, merged(cables));
    // The hub, its bearing collars and four thruster quads.
    add(d, Mat::Aluminium, band(-t, t, hub, 48));
    for y in [-t, t] {
        add(d, Mat::Gunmetal, ring(y, hub, 0.3, 0.12, 48));
        add(
            d,
            Mat::Gunmetal,
            bolt_ring(y + y.signum() * 0.17, hub * 1.02, 24),
        );
    }
    add(d, Mat::Gunmetal, ring(-t * 0.6, hub, 0.1, 0.04, 48));
    add(d, Mat::Gunmetal, ring(t * 0.6, hub, 0.1, 0.04, 48));
    for k in 0..4 {
        let a = k as f32 / 4.0 * TAU;
        let o = out(a);
        let side = Vec3::Y.cross(o).normalize();
        let c = o * (hub + 0.18);
        add(
            d,
            Mat::Satin(0xdedbd2),
            rbox_rot(c, Vec3::new(0.18, 0.3, 0.3), 0.03, Quat::from_rotation_y(a)),
        );
        for dir in [Vec3::Y, -Vec3::Y, side, -side] {
            let base = c + o * 0.02 + dir * 0.3;
            add(d, Mat::Gunmetal, rod(base, base + dir * 0.14, 0.05, 10));
        }
    }
}

pub fn life_support(d: &mut Drawn, p: &Params) {
    let s = systems::box_dims(PartKind::LifeSupport, p);
    let c = Vec3::new(s.x * 0.5, 0.0, 0.0);
    match p.choice("kind") {
        // A greenhouse: a glazed box over rows of plants under grow lights.
        2 => {
            add(
                d,
                Mat::Satin(BLANKET),
                rbox(
                    c - Vec3::Y * s.y * 0.42,
                    Vec3::new(s.x * 0.5, s.y * 0.08, s.z * 0.5),
                    0.02,
                ),
            );
            let rows = 4;
            for k in 0..rows {
                let z = -s.z * 0.38 + s.z * 0.76 * k as f32 / (rows - 1) as f32;
                add(
                    d,
                    Mat::Satin(0x3f7d34),
                    rbox(
                        Vec3::new(s.x * 0.5, -s.y * 0.28, z),
                        Vec3::new(s.x * 0.44, s.y * 0.08, s.z * 0.07),
                        s.z * 0.05,
                    ),
                );
            }
            add(
                d,
                Mat::CarGlass,
                rbox(
                    c + Vec3::Y * s.y * 0.06,
                    Vec3::new(s.x * 0.5, s.y * 0.42, s.z * 0.5),
                    0.03,
                ),
            );
            add(
                d,
                Mat::Lamp,
                rbox(
                    c + Vec3::Y * s.y * 0.42,
                    Vec3::new(s.x * 0.42, 0.01, s.z * 0.4),
                    0.005,
                ),
            );
        }
        // A rack: CO₂ scrubber, oxygen generator, water processor and its tanks.
        k => {
            add(d, Mat::Satin(BLANKET), rbox(c, s * 0.5, 0.03));
            let front = s.x;
            for (i, h) in [0.3f32, 0.25, 0.3].iter().enumerate() {
                let y = -s.y * 0.5 + s.y * (0.05 + 0.32 * i as f32) + s.y * h * 0.5;
                add(
                    d,
                    Mat::Gunmetal,
                    rbox(
                        Vec3::new(front, y, 0.0),
                        Vec3::new(0.015, s.y * h * 0.45, s.z * 0.44),
                        0.006,
                    ),
                );
            }
            // Oxygen (green) and water (blue) tanks on the side, more of them on open loops.
            let n = if k == 0 { 3 } else { 2 };
            for i in 0..n {
                let y = -s.y * 0.3 + s.y * 0.3 * i as f32;
                let m = if i % 2 == 0 {
                    Mat::Satin(0x4e9c5a)
                } else {
                    Mat::Satin(0x3d6fc4)
                };
                add(
                    d,
                    m,
                    rod(
                        Vec3::new(s.x * 0.12, y, s.z * 0.5 + s.y * 0.1),
                        Vec3::new(s.x * 0.88, y, s.z * 0.5 + s.y * 0.1),
                        s.y * 0.1,
                        16,
                    ),
                );
            }
        }
    }
}

pub fn docking_port(d: &mut Drawn, p: &Params) {
    let r = p.get("radius");
    let seg = seg_for(r);
    add(d, Mat::Aluminium, band(-r * 0.3, 0.0, r * 1.08, seg));
    add(
        d,
        Mat::Gunmetal,
        ring(-r * 0.05, r * 1.08, r * 0.05, r * 0.03, seg),
    );
    add(
        d,
        Mat::Satin(BLANKET),
        revolve(
            &[(0.0, r * 1.0), (r * 0.3, r * 0.92), (r * 0.3, 0.0)],
            seg,
            0.0,
            30.0,
        ),
    );
    // Hatch.
    add(
        d,
        Mat::Satin(0xcfccc4),
        moved(band(0.0, 0.02, r * 0.55, seg), Vec3::Y * r * 0.3),
    );
    // Three guide petals leaning in.
    for k in 0..3 {
        let a = k as f32 / 3.0 * TAU + 0.3;
        let out = Vec3::new(a.cos(), 0.0, -a.sin());
        let q = Quat::from_rotation_y(a) * Quat::from_rotation_z(0.25);
        add(
            d,
            Mat::Aluminium,
            rbox_rot(
                out * r * 0.85 + Vec3::Y * r * 0.42,
                Vec3::new(0.015, r * 0.22, r * 0.25),
                0.01,
                q,
            ),
        );
    }
    add(d, Mat::Gunmetal, bolt_ring(r * 0.31, r * 0.75, 12));
}

pub fn truss(d: &mut Drawn, p: &Params) {
    let (l, w) = (p.get("length"), p.get("width"));
    let h = l * 0.5;
    let c = w * 0.5 * 0.92;
    let rl = (w * 0.035).clamp(0.015, 0.12);
    let corners = [
        Vec3::new(c, 0.0, c),
        Vec3::new(-c, 0.0, c),
        Vec3::new(-c, 0.0, -c),
        Vec3::new(c, 0.0, -c),
    ];
    let mut rods = Vec::new();
    for k in corners {
        rods.push(rod(k - Vec3::Y * h, k + Vec3::Y * h, rl, 8));
    }
    let bays = ((l / w).round() as usize).clamp(1, 48);
    let step = l / bays as f32;
    for b in 0..=bays {
        let y = -h + b as f32 * step;
        for i in 0..4 {
            let (a0, a1) = (corners[i], corners[(i + 1) % 4]);
            rods.push(rod(a0 + Vec3::Y * y, a1 + Vec3::Y * y, rl * 0.7, 6));
            if b < bays {
                let (s0, s1) = if b % 2 == 0 { (a0, a1) } else { (a1, a0) };
                rods.push(rod(
                    s0 + Vec3::Y * y,
                    s1 + Vec3::Y * (y + step),
                    rl * 0.55,
                    6,
                ));
            }
        }
    }
    add(d, Mat::Aluminium, merged(rods));
    // End plates where it bolts on.
    for y in [-h, h] {
        add(
            d,
            Mat::Gunmetal,
            rbox(Vec3::Y * y, Vec3::new(c + rl, 0.03, c + rl), 0.01),
        );
    }
}

pub fn float(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, r) = (p.get("length"), p.get("radius"));
    let strut = systems::float_strut(p);
    match p.choice("kind") {
        // A seaplane pontoon along Z, bow forward (−Z).
        0 => pontoon(d, l, r, strut, paint),
        // A stowed airbag: folded flat in a pack on its plate until it is blown up.
        1 if !p.enabled => {
            let s = (r * 0.38).max(0.08);
            add(
                d,
                Mat::Fabric(0xe5782a),
                rbox(
                    Vec3::X * (0.06 + s * 0.22),
                    Vec3::new(s * 0.22, s, s * 0.8),
                    s * 0.12,
                ),
            );
            add(
                d,
                Mat::Gunmetal,
                rbox(Vec3::X * 0.03, Vec3::new(0.03, r * 0.4, r * 0.4), 0.01),
            );
        }
        // A splashdown airbag: an orange bladder on a stowage plate.
        1 => {
            let cx = strut + r;
            let sphere: Vec<(f32, f32)> = (0..=16)
                .map(|k| {
                    let a = PI * (k as f32 / 16.0 - 0.5);
                    (
                        r * a.sin(),
                        (r * a.cos()).max(if k == 0 || k == 16 { 0.0 } else { 0.01 }),
                    )
                })
                .collect();
            add(
                d,
                Mat::Fabric(0xe5782a),
                placed(
                    scaled(revolve(&sphere, 32, 0.0, 70.0), Vec3::new(1.0, 0.85, 1.0)),
                    y_to_x(),
                    Vec3::X * cx,
                ),
            );
            add(
                d,
                Mat::Gunmetal,
                rbox(Vec3::X * 0.03, Vec3::new(0.03, r * 0.4, r * 0.4), 0.01),
            );
            // The sleeve from the stowage plate into the bladder.
            add(
                d,
                Mat::Fabric(0xc9601f),
                placed(
                    revolve(
                        &[
                            (0.05, 0.0),
                            (0.05, r * 0.36),
                            (cx - r * 0.6, r * 0.3),
                            (cx - r * 0.6, 0.0),
                        ],
                        24,
                        0.0,
                        40.0,
                    ),
                    y_to_x(),
                    Vec3::ZERO,
                ),
            );
            // White webbing: two straps over the crown and a belt round the middle.
            let at = |u: Vec3, v: Vec3, t: f32| {
                let k = 1.012;
                Vec3::X * cx
                    + (Vec3::X * (r * 0.85 * t.cos()) * u.x
                        + Vec3::new(0.0, r * t.cos(), r * t.cos()) * Vec3::new(0.0, u.y, u.z)
                        + Vec3::new(0.0, r * t.sin(), r * t.sin()) * v)
                        * k
            };
            let w = (r * 0.03).max(0.012);
            let mut straps = Vec::new();
            for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::Y, Vec3::Z)] {
                let pts: Vec<Vec3> = (0..=48).map(|i| at(u, v, i as f32 / 48.0 * TAU)).collect();
                straps.push(pipe(&pts, w, 6));
            }
            add(d, Mat::Satin(0xeeede6), merged(straps));
            // The relief valve on its crown.
            add(
                d,
                Mat::Gunmetal,
                rod(
                    Vec3::X * (cx + r * 0.84),
                    Vec3::X * (cx + r * 0.84 + r * 0.08),
                    r * 0.07,
                    16,
                ),
            );
        }
        // A buoy: a round float with a reflective band.
        _ => {
            let cx = strut + r;
            add(
                d,
                Mat::Gunmetal,
                rod(Vec3::ZERO, Vec3::X * (strut + 0.05), 0.04, 10),
            );
            let sphere: Vec<(f32, f32)> = (0..=16)
                .map(|k| {
                    let a = PI * (k as f32 / 16.0 - 0.5);
                    (
                        r * a.sin(),
                        (r * a.cos()).max(if k == 0 || k == 16 { 0.0 } else { 0.01 }),
                    )
                })
                .collect();
            add(
                d,
                Mat::Satin(SIGNAL),
                placed(revolve(&sphere, 32, 0.0, 70.0), y_to_x(), Vec3::X * cx),
            );
            add(
                d,
                Mat::Chrome,
                placed(ring(0.0, r, r * 0.15, 0.004, 32), y_to_x(), Vec3::X * cx),
            );
        }
    }
}

/// The custom part: its shape in its function's finish (a tank in panels, a habitat in
/// blanket white, a battery dark, a float orange), with end rings on round shapes.
/// A capsule's profile up its Y axis: a barrel from −`body` to `body` of radius `r` + `lift`
/// with hemispherical ends, `n` stations a dome.
fn capsule_profile(body: f32, r: f32, lift: f32, n: usize) -> Vec<(f32, f32)> {
    let rr = r + lift;
    let mut st = Vec::new();
    for k in 0..=n {
        let a = FRAC_PI_2 * (k as f32 / n as f32);
        st.push((
            -body - rr * a.cos(),
            (rr * a.sin()).max(if k == 0 { 0.0 } else { 0.005 }),
        ));
    }
    for k in 0..=n {
        let a = FRAC_PI_2 * (k as f32 / n as f32);
        st.push((
            body + rr * a.sin(),
            (rr * a.cos()).max(if k == n { 0.0 } else { 0.005 }),
        ));
    }
    st
}

/// The metal cradle a levium crystal hull is set in, like a gem in a ring: spun gunmetal
/// caps over both domes with gold lips and a gold finial on the nose (+Y), eight straps
/// running between them, gold-edged hoops round the barrel and a keel rail underneath (−Z,
/// where the gondola hangs).
fn levium_cradle(d: &mut Drawn, body: f32, r: f32, seg: usize) {
    let lift = (r * 0.012).max(0.012);
    let rr = r + lift;
    let gold = Mat::Gold;
    // How far down each dome its cap reaches, as the angle from the dome's rim.
    let (nose_a, tail_a) = (1.0_f32, 1.08_f32);
    let dome = |a: f32, sign: f32, rad: f32| (sign * (body + rad * a.sin()), rad * a.cos());
    let n = 20;
    // Nose cap, rim to tip, its edge turned in onto the crystal.
    let mut cap = vec![dome(nose_a, 1.0, r - 0.01)];
    cap.extend((0..=n).map(|k| {
        let a = nose_a + (FRAC_PI_2 - nose_a) * k as f32 / n as f32;
        let (y, x) = dome(a, 1.0, rr);
        (y, if k == n { 0.0 } else { x.max(0.004) })
    }));
    add(d, Mat::Gunmetal, revolve(&cap, seg, 0.0, 40.0));
    // Tail cap, tip to rim.
    let mut cap: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let a = FRAC_PI_2 - (FRAC_PI_2 - tail_a) * k as f32 / n as f32;
            let (y, x) = dome(a, -1.0, rr);
            (y, if k == 0 { 0.0 } else { x.max(0.004) })
        })
        .collect();
    cap.push(dome(tail_a, -1.0, r - 0.01));
    add(d, Mat::Gunmetal, revolve(&cap, seg, 0.0, 40.0));
    // Gold lips at the caps' rims.
    for (a, sign) in [(nose_a, 1.0), (tail_a, -1.0)] {
        let (y, x) = dome(a, sign, rr);
        add(d, gold, ring(y, x, r * 0.035, r * 0.018, seg));
    }
    // Finial on the nose: a gold knob and spike.
    let tip = body + rr;
    add(
        d,
        gold,
        revolve(
            &[
                (tip - 0.02, 0.0),
                (tip - 0.02, r * 0.09),
                (tip + r * 0.05, r * 0.08),
                (tip + r * 0.1, r * 0.035),
                (tip + r * 0.32, 0.004),
                (tip + r * 0.33, 0.0),
            ],
            24,
            0.0,
            40.0,
        ),
    );
    // Straps from rim to rim, clear of the propellers (sides) and keel (bottom).
    let strap = (r * 0.022).max(0.02);
    let ra = rr + strap * 0.4;
    for k in 0..8 {
        let phi = (22.5 + 45.0 * k as f32).to_radians();
        let at = |y: f32, rad: f32| Vec3::new(rad * phi.cos(), y, -rad * phi.sin());
        let mut path = Vec::new();
        for j in 0..=8 {
            let a = tail_a * (1.0 - j as f32 / 8.0);
            let (y, x) = dome(a, -1.0, ra);
            path.push(at(y, x));
        }
        for j in 0..=8 {
            let a = nose_a * j as f32 / 8.0;
            let (y, x) = dome(a, 1.0, ra);
            path.push(at(y, x));
        }
        add(d, Mat::Gunmetal, pipe(&path, strap, 6));
    }
    // Hoops round the barrel with gold edging, about every two diameters.
    let hoops = ((2.0 * body) / (r * 2.0)).round().max(1.0) as usize;
    for k in 0..=hoops {
        let y = -body + 2.0 * body * k as f32 / hoops as f32;
        add(d, Mat::Gunmetal, ring(y, r, r * 0.07, r * 0.03, seg));
        for side in [-1.0, 1.0] {
            add(
                d,
                gold,
                ring(y + side * r * 0.045, r, r * 0.012, r * 0.022, seg),
            );
        }
    }
    // Keel rail along the bottom, from cap to cap.
    let (y0, x0) = dome(tail_a * 0.6, -1.0, rr);
    let (y1, x1) = dome(nose_a * 0.6, 1.0, rr);
    let keel = r * 0.05;
    add(
        d,
        Mat::Gunmetal,
        pipe(
            &[
                Vec3::new(0.0, y0, -(x0 + keel * 0.5)),
                Vec3::new(0.0, -body, -(rr + keel * 0.6)),
                Vec3::new(0.0, body, -(rr + keel * 0.6)),
                Vec3::new(0.0, y1, -(x1 + keel * 0.5)),
            ],
            keel,
            8,
        ),
    );
}

pub fn custom(d: &mut Drawn, p: &Params, paint: Paint) {
    let mat = match p.choice("function") {
        1 => Mat::Panels(paint.own),
        2 => Mat::Satin(BLANKET),
        3 | 6 => Mat::Satin(0x3a3d42),
        4 => Mat::Satin(RADIATOR),
        5 => Mat::Satin(SIGNAL),
        _ => Mat::Panels(paint.own),
    };
    let (l, w, dp) = (p.get("length"), p.get("width"), p.get("depth"));
    match custom_form(p) {
        Form::Lathe { stations, .. } => {
            let r = stations.iter().map(|s| s.1).fold(0.0, f32::max);
            let seg = seg_for(r);
            let shape = p.choice("shape");
            let floats = p
                .material
                .as_ref()
                .is_some_and(|m| m.traits.antigravity > 0.0);
            if shape == 3 && floats && r > 0.4 {
                // A levium crystal hull: drawn with round domes and set in a metal cradle.
                let body = (l - 2.0 * r).max(0.0) * 0.5;
                add(
                    d,
                    mat,
                    revolve(&capsule_profile(body, r, 0.0, 24), seg.max(64), 0.0, 30.0),
                );
                levium_cradle(d, body, r, seg.max(64));
            } else {
                add(d, mat, revolve(&stations, seg, 0.0, 30.0));
            }
            if shape == 3 && r > 0.4 && !floats {
                // A capsule held in hoops: one at each end of the straight barrel and
                // more between, about every two diameters.
                let straight: Vec<f32> = stations
                    .iter()
                    .filter(|s| s.1 >= r * 0.995)
                    .map(|s| s.0)
                    .collect();
                if let (Some(&a), Some(&b)) = (straight.first(), straight.last()) {
                    let n = ((b - a) / (r * 2.0)).round().max(1.0) as usize;
                    for k in 0..=n {
                        let y = a + (b - a) * k as f32 / n as f32;
                        add(d, Mat::Gunmetal, ring(y, r, r * 0.05, r * 0.02, seg));
                    }
                }
            }
            if matches!(shape, 0 | 1 | 6) {
                let (y0, r0) = stations[0];
                let (y1, r1) = stations[stations.len() - 1];
                if r0 > 0.05 {
                    add(d, Mat::Gunmetal, ring(y0 + 0.03, r0, 0.06, 0.012, seg));
                }
                if r1 > 0.05 {
                    add(d, Mat::Gunmetal, ring(y1 - 0.03, r1, 0.06, 0.012, seg));
                }
            }
        }
        _ if p.choice("shape") == 7 => {
            // Wedge: full height at −X, a sloping face to the +X edge.
            let (hx, hy, hz) = (w * 0.5, l * 0.5, dp * 0.5);
            let a = Vec3::new(-hx, -hy, -hz);
            let b = Vec3::new(hx, -hy, -hz);
            let c = Vec3::new(-hx, hy, -hz);
            let a2 = a + Vec3::Z * dp;
            let b2 = b + Vec3::Z * dp;
            let c2 = c + Vec3::Z * dp;
            let slope = Vec3::new(l, w, 0.0).normalize();
            add(
                d,
                mat,
                merged([
                    face(&[a, b, c], Vec3::NEG_Z),
                    face(&[a2, b2, c2], Vec3::Z),
                    face(&[a, b, b2, a2], Vec3::NEG_Y),
                    face(&[a, c, c2, a2], Vec3::NEG_X),
                    face(&[b, c, c2, b2], slope),
                ]),
            );
        }
        Form::Box { center, half } => {
            add(d, mat, rbox(center, half, half.min_element() * 0.08));
        }
        _ => {}
    }
}

/// A seaplane float along Z (bow at −Z), hanging along +X from its mount: a chined
/// V-bottom with a step, a bow that sweeps up, an afterbody rising to the stern, a deck
/// with a walkway, hatches and cleats, faired struts, a bow bumper and a water rudder.
fn pontoon(d: &mut Drawn, l: f32, r: f32, strut: f32, paint: Paint) {
    let cx = strut + r;
    let h = l * 0.5;
    const STEP: f32 = 0.56;
    let b_full = r * 0.92;
    // Per share s of the length (0 bow): half beam, keel, chine and deck heights (up from
    // the float's centre line, toward the wing).
    let section = move |s: f32, aft: bool| -> (f32, f32, f32, f32) {
        let bow = (1.0 - s / 0.26).max(0.0);
        let mut b = b_full * (1.0 - bow.powf(1.7) * 0.93);
        let mut keel = -r + r * 1.25 * bow.powi(2);
        let mut deck = r * 0.82 - r * 0.32 * bow.powi(2);
        if aft {
            let t = ((s - STEP) / (1.0 - STEP)).clamp(0.0, 1.0);
            keel = -r * 0.86 + r * 1.32 * t.powf(1.15);
            b *= 1.0 - 0.72 * t.powf(1.4);
            deck -= r * 0.12 * t * t;
        }
        let dead = 0.42 + 0.5 * bow;
        let chine = (keel + b * 0.9 * dead.tan()).min(deck - r * 0.2);
        b = b.max(r * 0.05);
        (b, keel, chine, deck)
    };
    // The section outline, starboard half, keel to deck centre: (side, up).
    let outline = move |s: f32, aft: bool| -> Vec<Vec2> {
        let (b, k, c, dk) = section(s, aft);
        vec![
            Vec2::new(0.0, k),
            Vec2::new(b * 0.9, c),
            Vec2::new(b, c + r * 0.06),
            Vec2::new(b, dk - r * 0.1),
            Vec2::new(b * 0.86, dk),
            Vec2::new(0.0, dk + r * 0.04),
        ]
    };
    let to3 = move |q: Vec2, s: f32| Vec3::new(cx - q.y, q.x, -h + l * s);
    let mirror_y =
        |m: &Mesh| toolkit::transformed(m.clone(), Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)));
    let both = |m: Mesh| merged([mirror_y(&m), m]);
    // A strip between outline points k0..k1 over shares s0..s1.
    let strip = |s0: f32, s1: f32, aft: bool, k0: usize, k1: usize| {
        let n = ((s1 - s0) * 60.0).ceil().max(2.0) as usize;
        let rows: Vec<Vec<Vec3>> = (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let s = if aft {
                    s0 + (s1 - s0) * t
                } else {
                    s0 + (s1 - s0) * t.powf(1.5)
                };
                let o = outline(s, aft);
                (k0..=k1).map(|k| to3(o[k], s)).collect()
            })
            .collect();
        let mut m = toolkit::grid(&rows, false, false, |i, j| {
            Vec2::new(rows[i][j].z, j as f32 * r * 0.5)
        });
        orient(&mut m, |q| Vec3::new(q.x - cx, q.y, 0.0));
        m
    };
    let skin = Mat::Panels(paint.own);
    for (s0, s1, aft) in [(0.0, STEP, false), (STEP, 1.0, true)] {
        add(d, skin, both(strip(s0, s1, aft, 0, 1)));
        add(d, skin, both(strip(s0, s1, aft, 1, 3)));
        add(d, skin, both(strip(s0, s1, aft, 3, 5)));
    }
    // The step: the bottom drops back to the afterbody's keel line.
    let (fo, ao) = (outline(STEP, false), outline(STEP, true));
    let rows = vec![
        (0..3).map(|k| to3(fo[k], STEP)).collect::<Vec<_>>(),
        (0..3).map(|k| to3(ao[k], STEP)).collect::<Vec<_>>(),
    ];
    let mut m = toolkit::grid(&rows, false, false, |i, j| Vec2::new(i as f32, j as f32));
    orient(&mut m, |_| Vec3::Z);
    add(d, skin, both(m));
    // Stern cap.
    let o = outline(1.0, true);
    let mut ring: Vec<Vec3> = o.iter().map(|&q| to3(q, 1.0)).collect();
    ring.extend(o.iter().rev().map(|&q| to3(Vec2::new(-q.x, q.y), 1.0)));
    ring.dedup_by(|a, b| (*a - *b).length() < 1e-4);
    add(
        d,
        skin,
        toolkit::fan(&ring, Vec3::Z, |q| Vec2::new(q.y, q.x)),
    );
    // Chine strakes and a coloured band along each side.
    let rail: Vec<Vec3> = (0..=40)
        .map(|i| {
            let s = 0.04 + 0.9 * i as f32 / 40.0;
            let aft = s > STEP;
            let o = outline(s, aft);
            to3(o[1], s) + Vec3::new(0.0, r * 0.02, 0.0)
        })
        .collect();
    let split = rail
        .iter()
        .position(|q| q.z > -h + l * STEP)
        .unwrap_or(rail.len());
    for part in [&rail[..split], &rail[split..]] {
        if part.len() > 2 {
            add(
                d,
                Mat::Satin(0x2a2d31),
                both(pipe(part, (r * 0.03).max(0.008), 6)),
            );
        }
    }
    let band = |s: f32, f: f32| {
        let aft = s > STEP;
        let o = outline(s, aft);
        to3(o[2].lerp(o[3], f), s) + Vec3::new(0.0, 0.004, 0.0)
    };
    let rows: Vec<Vec<Vec3>> = (0..=40)
        .map(|i| {
            let s = 0.06 + 0.88 * i as f32 / 40.0;
            vec![band(s, 0.55), band(s, 0.75)]
        })
        .collect();
    let mut m = toolkit::grid(&rows, false, false, |i, j| Vec2::new(i as f32, j as f32));
    orient(&mut m, |_| Vec3::Y);
    add(d, Mat::Satin(paint.accent), both(m));
    // A dark non-slip walkway down the deck, hatch caps along it and two cleats.
    let walk: Vec<Vec<Vec3>> = (0..=30)
        .map(|i| {
            let s = 0.22 + 0.6 * i as f32 / 30.0;
            let (_, _, _, dk) = section(s, s > STEP);
            let w = section(s, s > STEP).0 * 0.35;
            vec![
                Vec3::new(cx - dk - r * 0.04 - 0.004, -w, -h + l * s),
                Vec3::new(cx - dk - r * 0.04 - 0.004, w, -h + l * s),
            ]
        })
        .collect();
    let mut m = toolkit::grid(&walk, false, false, |i, j| Vec2::new(i as f32, j as f32));
    orient(&mut m, |_| Vec3::NEG_X);
    add(d, Mat::Satin(0x3a3e44), m);
    for s in [0.12f32, 0.3, 0.48, 0.66, 0.84] {
        let (b, _, _, dk) = section(s, s > STEP);
        let y = if s < 0.2 { 0.0 } else { b * 0.6 };
        let c = Vec3::new(cx - dk - r * 0.03, y, -h + l * s);
        add(
            d,
            Mat::Gunmetal,
            toolkit::transformed(
                revolve(
                    &[
                        (0.0, 0.0),
                        (0.0, r * 0.11),
                        (r * 0.03, r * 0.1),
                        (r * 0.035, 0.0),
                    ],
                    16,
                    0.0,
                    40.0,
                ),
                Mat4::from_rotation_translation(Quat::from_rotation_z(FRAC_PI_2), c),
            ),
        );
    }
    for s in [0.05f32, 0.95] {
        let (_, _, _, dk) = section(s, s > STEP);
        let c = Vec3::new(cx - dk - r * 0.06, 0.0, -h + l * s);
        add(
            d,
            Mat::Chrome,
            rbox(c, Vec3::new(r * 0.03, r * 0.025, r * 0.14), r * 0.015),
        );
    }
    // A rubber bumper on the bow and a water rudder folded up behind the stern.
    let tip = to3(
        Vec2::new(0.0, (section(0.0, false).1 + section(0.0, false).3) * 0.5),
        0.0,
    );
    add(
        d,
        Mat::Trim,
        moved(
            scaled(
                engine_render::mesh::uv_sphere(1.0, 12),
                Vec3::new(r * 0.18, r * 0.12, r * 0.16),
            ),
            tip,
        ),
    );
    let (_, k1, _, _) = section(1.0, true);
    add(
        d,
        Mat::Satin(paint.own),
        rbox(
            Vec3::new(cx - k1 + r * 0.25, 0.0, h + r * 0.12),
            Vec3::new(r * 0.32, r * 0.02, r * 0.14),
            r * 0.015,
        ),
    );
    add(
        d,
        Mat::Gunmetal,
        rod(
            Vec3::new(cx - k1 - r * 0.05, 0.0, h - r * 0.02),
            Vec3::new(cx - k1 + r * 0.02, 0.0, h + r * 0.12),
            r * 0.025,
            8,
        ),
    );
    // Faired struts up to the mount: a pair forward and a pair aft, with flying wires.
    let fair = |a: Vec3, b: Vec3, rad: f32| {
        let c = (a + b) * 0.5;
        let m = rod(a - c, b - c, rad, 12);
        toolkit::transformed(
            m,
            Mat4::from_translation(c) * Mat4::from_scale(Vec3::new(1.0, 0.55, 2.4)),
        )
    };
    let sr = (r * 0.07).max(0.02);
    let mut feet = Vec::new();
    for z in [-l * 0.2, l * 0.14] {
        let s = (z + h) / l;
        let (b, _, _, dk) = section(s, s > STEP);
        for side in [-1.0f32, 1.0] {
            let top = Vec3::new(0.0, side * r * 0.35, z - r * 0.15);
            let foot = Vec3::new(cx - dk, side * b * 0.55, z);
            add(d, skin, fair(top, foot, sr));
            feet.push((top, foot));
        }
    }
    for side in 0..2 {
        let (ft, ff) = feet[side];
        let (at, af) = feet[side + 2];
        add(d, Mat::Trim, rod(ft, af, sr * 0.18, 6));
        add(d, Mat::Trim, rod(at, ff, sr * 0.18, 6));
    }
}

/// An engine mount plate: a thrust structure as wide as the stage, a dark heat shield on its
/// underside, and a cup and flange at every mount, tied to the centre by beams.
pub fn engine_mount(d: &mut Drawn, p: &Params, paint: Paint) {
    let (r, h) = (p.get("radius"), p.get("depth"));
    let (y0, y1) = (-h * 0.5, h * 0.5);
    let seg = seg_for(r);
    let collar = y1 - h * 0.3;
    add(d, Mat::Satin(paint.own), band(collar, y1, r, seg));
    add(
        d,
        Mat::Aluminium,
        revolve(
            &[(y0, 0.0), (y0, r * 0.97), (collar, r), (collar, 0.0)],
            seg,
            0.0,
            30.0,
        ),
    );
    add(d, Mat::Gunmetal, ring(collar, r, h * 0.05, r * 0.006, seg));
    add(
        d,
        Mat::Satin(0x2a2826),
        band(y0 - h * 0.03, y0, r * 0.955, seg),
    );
    let mounts = crate::craft::mounts::mount_points(p);
    let mut beams = Vec::new();
    let yb = y0 - h * 0.05;
    for (at, slot) in &mounts {
        let flat = Vec3::new(at.x, 0.0, at.z);
        if flat.length() > 1e-3 {
            let dir = flat.normalize();
            beams.push(rod(
                Vec3::new(0.0, yb, 0.0),
                Vec3::new(at.x, yb, at.z) + dir * (r * 0.95 - flat.length()).max(0.0),
                (h * 0.05).clamp(0.01, 0.06),
                6,
            ));
        }
        let s = slot.max(0.05);
        let sg = seg_for(s).min(48);
        let base = Vec3::new(at.x, y0, at.z);
        add(
            d,
            Mat::Gunmetal,
            moved(band(-h * 0.16, 0.0, s * 0.72, sg), base),
        );
        add(
            d,
            Mat::Aluminium,
            moved(ring(-h * 0.02, s * 0.86, h * 0.04, s * 0.04, sg), base),
        );
    }
    if !beams.is_empty() {
        add(d, Mat::Gunmetal, merged(beams));
    }
}
