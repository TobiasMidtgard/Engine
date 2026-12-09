//! Engines drawn from their designs ([`crate::craft::engine`]): every cylinder at its bore and
//! stroke in its bank, finned barrels and heads on air-cooled engines, blocks with cam covers
//! and coil packs on liquid-cooled ones, a header pipe from every exhaust port, intake runners,
//! turbochargers, superchargers, pulleys and belts, reduction cases; turbines as cutaways with
//! every compressor and turbine stage, the combustor and the afterburner; electric motors with
//! their finned cans, inverters and orange cables.
//!
//! The engine frame: crankshaft (or spool) along +Y with the front (pulleys, propeller flange,
//! intake) at +Y, the cylinders' "up" along +Z, the crank at the origin.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Quat, Vec3};
use engine_render::Mesh;

use super::materials::Mat;
use super::parts::Piece;
use super::shapes::*;
use crate::craft::engine::{
    Design, Electric, EngineModel, Fuel, Induction, Layout, Piston, Turbine, TurbineKind,
};

/// How an engine is dressed for where it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dress {
    /// Cam-cover and accent paint.
    pub accent: u32,
    /// What the engine drives.
    pub drives: Drives,
    /// A reduction gear between the crank and the output (propellers, ships).
    pub reduction: f32,
    /// Drawn on a stand by itself.
    pub stand: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drives {
    /// A car's gearbox behind the engine.
    Wheels,
    /// A propeller on the front flange.
    Propeller,
    /// A ship's shaft out of the back.
    Shaft,
    /// Nothing (a jet).
    Thrust,
}

/// Collects pieces.
#[derive(Default)]
struct Kit(Vec<Piece>);

impl Kit {
    fn add(&mut self, mat: Mat, mesh: Mesh) {
        if !mesh.indices.is_empty() {
            self.0.push(Piece { mat, mesh });
        }
    }
}

/// A body of revolution (profile `(along, radius)`) laid along `u` from `at`.
fn along(profile: &[(f32, f32)], seg: usize, u: Vec3, at: Vec3) -> Mesh {
    placed(
        revolve(profile, seg, 0.0, 50.0),
        Quat::from_rotation_arc(Vec3::Y, u.normalize_or(Vec3::Y)),
        at,
    )
}

/// A thin disc (fin) across `u` at `at`.
fn fin(r0: f32, r1: f32, t: f32, u: Vec3, at: Vec3, seg: usize) -> Mesh {
    along(
        &[(-t * 0.5, r0), (-t * 0.5, r1), (t * 0.5, r1), (t * 0.5, r0)],
        seg,
        u,
        at,
    )
}

/// A box with its local Z along `u` (and local Y along the crank).
fn box_on(c: Vec3, h: Vec3, r: f32, u: Vec3) -> Mesh {
    rbox_rot(
        c,
        h,
        r,
        Quat::from_rotation_arc(Vec3::Z, u.normalize_or(Vec3::Z)),
    )
}

/// Draw an engine; returns its pieces in the engine frame.
pub fn draw(design: &Design, m: &EngineModel, dress: Dress) -> Vec<Piece> {
    let mut kit = Kit::default();
    match design {
        Design::Piston(e) => piston(&mut kit, e, m, dress),
        Design::Turbine(t) => turbine(&mut kit, t, m, dress),
        Design::Electric(e) => electric(&mut kit, e, m, dress),
    }
    if dress.stand {
        stand(&mut kit, m, dress);
    }
    kit.0
}

/// One cylinder: its axis direction (outward from the crank) and its place along the crank.
struct Cyl {
    u: Vec3,
    y: f32,
    bank: usize,
}

fn cylinders(e: &Piston) -> Vec<Cyl> {
    let n = e.cylinders as usize;
    let pitch = e.pitch();
    match e.layout {
        Layout::Inline => (0..n)
            .map(|i| Cyl {
                u: Vec3::Z,
                y: (i as f32 - (n as f32 - 1.0) * 0.5) * pitch,
                bank: 0,
            })
            .collect(),
        Layout::Vee | Layout::Flat => {
            let half = if e.layout == Layout::Flat {
                PI * 0.5
            } else {
                (e.bank_deg * 0.5).to_radians()
            };
            let per = e.per_bank() as f32;
            (0..n)
                .map(|c| {
                    let bank = c % 2;
                    let i = (c / 2) as f32;
                    let s = if bank == 0 { 1.0 } else { -1.0 };
                    Cyl {
                        u: Vec3::new(s * half.sin(), 0.0, half.cos()),
                        // The banks are staggered by a rod's width.
                        y: (i - (per - 1.0) * 0.5) * pitch + s * pitch * 0.22,
                        bank,
                    }
                })
                .collect()
        }
        Layout::Radial => {
            let rows = e.radial_rows() as usize;
            let per = e.per_bank() as usize;
            (0..n)
                .map(|c| {
                    let row = c / per;
                    let k = c % per;
                    let a = (k as f32 + if row % 2 == 1 { 0.5 } else { 0.0 }) / per as f32 * TAU;
                    Cyl {
                        u: Vec3::new(a.sin(), 0.0, a.cos()),
                        y: (row as f32 - (rows as f32 - 1.0) * 0.5) * -e.bore * 1.55,
                        bank: k,
                    }
                })
                .collect()
        }
    }
}

fn piston(kit: &mut Kit, e: &Piston, m: &EngineModel, dress: Dress) {
    let (b, s) = (e.bore, e.stroke);
    let deck = e.deck_height();
    let cyls = cylinders(e);
    let ys: Vec<f32> = cyls.iter().map(|c| c.y).collect();
    let (y_lo, y_hi) = (
        ys.iter().cloned().fold(f32::MAX, f32::min) - b * 0.75,
        ys.iter().cloned().fold(f32::MIN, f32::max) + b * 0.75,
    );
    let big = b > 0.18;
    let seg = if big { 40 } else { 24 };
    let diesel = e.fuel != Fuel::Petrol;
    let block_mat = if e.air_cooled || dress.drives == Drives::Propeller {
        Mat::Alloy
    } else if big {
        Mat::Satin(0x4f6d5a)
    } else {
        Mat::Gunmetal
    };
    // Crinkle red on sporty engines, cast alloy on the rest, machinery green on big diesels.
    let cover_mat = if big {
        Mat::Satin(0x4f6d5a)
    } else if e.tune >= 0.6 && !e.air_cooled {
        Mat::Satin(0x9e1b1b)
    } else if diesel {
        Mat::Satin(0x2b2f33)
    } else {
        Mat::Alloy
    };
    let crank_r = s * 0.5 + b * 0.3;
    // ---- crankcase and sump
    match e.layout {
        Layout::Radial => {
            let rows = e.radial_rows() as f32;
            let r = crank_r + b * 0.25;
            let half = rows * b * 0.8 + b * 0.2;
            kit.add(
                Mat::Alloy,
                along(
                    &[
                        (-half - b * 0.1, r * 0.7),
                        (-half, r),
                        (half, r),
                        (half + b * 0.15, r * 0.8),
                    ],
                    seg.max(36),
                    Vec3::Y,
                    Vec3::ZERO,
                ),
            );
        }
        Layout::Flat => {
            let h = b * 0.9 + s * 0.3;
            kit.add(
                block_mat,
                rbox(
                    Vec3::new(0.0, (y_lo + y_hi) * 0.5, 0.0),
                    Vec3::new(crank_r * 0.9, (y_hi - y_lo) * 0.5, h),
                    b * 0.12,
                ),
            );
            // Sump under the case.
            kit.add(
                block_mat,
                rbox(
                    Vec3::new(0.0, (y_lo + y_hi) * 0.5 - b * 0.2, -h - s * 0.35),
                    Vec3::new(crank_r * 0.7, (y_hi - y_lo) * 0.42, s * 0.4),
                    b * 0.1,
                ),
            );
        }
        _ => {
            let half_w = match e.layout {
                Layout::Vee => {
                    let a = (e.bank_deg * 0.5).to_radians();
                    (crank_r + b * 0.4) * a.sin().max(0.6) + b * 0.25
                }
                _ => b * 0.75 + s * 0.3,
            };
            kit.add(
                block_mat,
                rbox(
                    Vec3::new(0.0, (y_lo + y_hi) * 0.5, -s * 0.1),
                    Vec3::new(half_w, (y_hi - y_lo) * 0.5, crank_r * 0.95),
                    b * 0.1,
                ),
            );
            // Oil pan with cooling ribs.
            let pan_z = -crank_r - s * 0.45;
            kit.add(
                block_mat,
                rbox(
                    Vec3::new(0.0, (y_lo + y_hi) * 0.5, pan_z),
                    Vec3::new(half_w * 0.82, (y_hi - y_lo) * 0.46, s * 0.5),
                    b * 0.12,
                ),
            );
            let ribs = ((y_hi - y_lo) / (b * 0.6)) as usize;
            for k in 1..ribs {
                let y = y_lo + (y_hi - y_lo) * k as f32 / ribs as f32;
                kit.add(
                    block_mat,
                    rbox(
                        Vec3::new(0.0, y, pan_z - s * 0.12),
                        Vec3::new(half_w * 0.84, b * 0.025, s * 0.38),
                        b * 0.01,
                    ),
                );
            }
            if big {
                // Crankcase doors along the side, one per cylinder.
                for c in &cyls {
                    for side in [-1.0f32, 1.0] {
                        kit.add(
                            Mat::Satin(0x3f5a49),
                            box_on(
                                Vec3::new(side * half_w, c.y, -s * 0.1),
                                Vec3::new(b * 0.32, b * 0.32, b * 0.04),
                                b * 0.06,
                                Vec3::X * side,
                            ),
                        );
                    }
                }
            }
        }
    }
    // ---- cylinders and heads, bank by bank
    let liquid_banks = !e.air_cooled && e.layout != Layout::Radial;
    if liquid_banks {
        let banks = e.banks() as usize;
        for bank in 0..banks {
            let mine: Vec<&Cyl> = cyls.iter().filter(|c| c.bank == bank).collect();
            let Some(first) = mine.first() else { continue };
            let u = first.u;
            let y0 = mine.iter().map(|c| c.y).fold(f32::MAX, f32::min) - b * 0.62;
            let y1 = mine.iter().map(|c| c.y).fold(f32::MIN, f32::max) + b * 0.62;
            let yc = (y0 + y1) * 0.5;
            let base = crank_r * 0.7;
            // Block (water jacket) from the crankcase to the deck.
            kit.add(
                block_mat,
                box_on(
                    u * ((base + deck) * 0.5) + Vec3::Y * yc,
                    Vec3::new(b * 0.7, (y1 - y0) * 0.5, (deck - base) * 0.5),
                    b * 0.08,
                    u,
                ),
            );
            // Head, then the cam cover over it.
            let head_h = b * 0.62;
            kit.add(
                Mat::Alloy,
                box_on(
                    u * (deck + head_h * 0.5) + Vec3::Y * yc,
                    Vec3::new(b * 0.74, (y1 - y0) * 0.5 + b * 0.04, head_h * 0.5),
                    b * 0.05,
                    u,
                ),
            );
            let cover_h = b * 0.32;
            let ctop = deck + head_h + cover_h;
            kit.add(
                cover_mat,
                box_on(
                    u * (deck + head_h + cover_h * 0.5) + Vec3::Y * yc,
                    Vec3::new(b * 0.6, (y1 - y0) * 0.5 - b * 0.05, cover_h * 0.5),
                    cover_h * 0.45,
                    u,
                ),
            );
            // Coil packs (petrol) or injectors and a fuel rail (diesel), one per cylinder.
            for c in &mine {
                let top = u * ctop + Vec3::Y * c.y;
                if diesel {
                    kit.add(
                        Mat::Chrome,
                        rod(top - u * cover_h * 0.4, top + u * b * 0.18, b * 0.05, 10),
                    );
                    if big {
                        // Cylinder cover with its exhaust valve housing.
                        kit.add(
                            Mat::Satin(0x4f6d5a),
                            along(
                                &[(0.0, b * 0.32), (b * 0.38, b * 0.28), (b * 0.42, 0.0)],
                                seg,
                                u,
                                top,
                            ),
                        );
                    }
                } else {
                    kit.add(
                        Mat::Trim,
                        box_on(
                            top + u * b * 0.06,
                            Vec3::new(b * 0.16, b * 0.14, b * 0.1),
                            b * 0.03,
                            u,
                        ),
                    );
                }
            }
            if diesel && !big {
                let w = Vec3::Y.cross(u).normalize();
                let rail: Vec<Vec3> = [y0 + b * 0.3, y1 - b * 0.3]
                    .iter()
                    .map(|&y| u * (ctop + b * 0.1) + w * b * 0.35 + Vec3::Y * y)
                    .collect();
                kit.add(Mat::Chrome, pipe(&rail, b * 0.06, 10));
            }
            // Gasket line and head bolts along the deck.
            for c in &mine {
                for side in [-1.0f32, 1.0] {
                    let w = Vec3::Y.cross(u).normalize();
                    for dy in [-0.4f32, 0.4] {
                        let at = u * (deck + head_h * 0.98)
                            + w * side * b * 0.66
                            + Vec3::Y * (c.y + dy * b);
                        kit.add(Mat::Chrome, rod(at, at + u * b * 0.06, b * 0.035, 6));
                    }
                }
            }
        }
    } else {
        // Air-cooled (and radial) cylinders: finned barrels and heads, rocker boxes, push rods.
        let fins_barrel = 9usize;
        let fins_head = 7usize;
        let base = if e.layout == Layout::Radial {
            crank_r + b * 0.2
        } else {
            crank_r * 0.85
        };
        for c in &cyls {
            let u = c.u;
            let at = Vec3::Y * c.y;
            kit.add(
                Mat::Gunmetal,
                along(&[(base, b * 0.56), (deck, b * 0.56)], seg, u, at),
            );
            for k in 0..fins_barrel {
                let t = (k as f32 + 0.5) / fins_barrel as f32;
                let r1 = b * (0.72 + 0.1 * t);
                kit.add(
                    Mat::Gunmetal,
                    fin(
                        b * 0.5,
                        r1,
                        b * 0.025,
                        u,
                        at + u * (base + (deck - base) * t),
                        seg,
                    ),
                );
            }
            // Head: a squat cylinder with deep fins and a rocker box on top.
            let head_h = b * 0.85;
            kit.add(
                Mat::Alloy,
                along(
                    &[
                        (deck, b * 0.6),
                        (deck + head_h * 0.8, b * 0.58),
                        (deck + head_h, b * 0.4),
                        (deck + head_h, 0.0),
                    ],
                    seg,
                    u,
                    at,
                ),
            );
            for k in 0..fins_head {
                let t = (k as f32 + 0.5) / fins_head as f32;
                kit.add(
                    Mat::Alloy,
                    fin(
                        b * 0.5,
                        b * (0.95 - 0.25 * t * t),
                        b * 0.022,
                        u,
                        at + u * (deck + head_h * 0.85 * t),
                        seg,
                    ),
                );
            }
            // Two rocker boxes (intake and exhaust), front and back.
            for side in [-1.0f32, 1.0] {
                kit.add(
                    cover_mat,
                    box_on(
                        at + u * (deck + head_h * 0.95) + Vec3::Y * side * b * 0.28,
                        Vec3::new(b * 0.3, b * 0.17, b * 0.12),
                        b * 0.07,
                        u,
                    ),
                );
                // Push rod tube down to the crankcase.
                let w = Vec3::Y.cross(u).normalize();
                kit.add(
                    Mat::Chrome,
                    rod(
                        at + u * (base - b * 0.05) + Vec3::Y * side * b * 0.22 + w * b * 0.1,
                        at + u * (deck + head_h * 0.85) + Vec3::Y * side * b * 0.26 + w * b * 0.1,
                        b * 0.045,
                        8,
                    ),
                );
            }
            // Spark plugs (two per cylinder on aero engines) with ignition leads.
            if !diesel {
                let w = Vec3::Y.cross(u).normalize();
                for side in [-1.0f32, 1.0] {
                    let plug = at + u * (deck + head_h * 0.5) + w * side * b * 0.62;
                    kit.add(
                        Mat::Trim,
                        rod(plug, plug + w * side * b * 0.18, b * 0.05, 8),
                    );
                }
            }
        }
        if e.layout == Layout::Radial {
            // Ignition harness ring and the front reduction or nose case.
            let ring_r = deck + b * 0.4;
            let ring: Vec<Vec3> = (0..=48)
                .map(|k| {
                    let a = k as f32 / 48.0 * TAU;
                    Vec3::new(
                        a.sin() * ring_r * 0.62,
                        ys[0] + b * 0.7,
                        a.cos() * ring_r * 0.62,
                    )
                })
                .collect();
            kit.add(Mat::Satin(0x2c2c2c), pipe(&ring, b * 0.04, 8));
        }
    }
    // ---- intake and exhaust
    exhausts_and_intakes(kit, e, &cyls, deck, crank_r, dress, (y_lo, y_hi), seg);
    // ---- front: timing cover, pulleys and belt, or the propeller's nose case
    let front = y_hi + b * 0.08;
    match dress.drives {
        Drives::Propeller => {
            let case_r = if e.layout == Layout::Radial {
                crank_r * 0.85
            } else {
                b * 0.75
            };
            let geared = dress.reduction > 1.05;
            let (len, rr) = if geared {
                (b * 1.6, case_r * 1.15)
            } else {
                (b * 0.6, case_r * 0.6)
            };
            let off = prop_offset(e, dress);
            kit.add(
                Mat::Alloy,
                along(
                    &[
                        (0.0, rr),
                        (len * 0.6, rr * 0.92),
                        (len, rr * 0.45),
                        (len, 0.0),
                    ],
                    seg.max(32),
                    Vec3::Y,
                    Vec3::new(0.0, front, off * 0.5),
                ),
            );
            // Propeller flange.
            kit.add(
                Mat::Chrome,
                along(
                    &[(0.0, b * 0.45), (b * 0.12, b * 0.45), (b * 0.12, 0.0)],
                    32,
                    Vec3::Y,
                    Vec3::new(0.0, front + len, off),
                ),
            );
        }
        _ => {
            if e.layout != Layout::Radial {
                // Timing cover up the front of the block.
                let h = deck + b * 0.6;
                kit.add(
                    Mat::Alloy,
                    rbox(
                        Vec3::new(0.0, front, h * 0.4),
                        Vec3::new(b * 0.7, b * 0.08, h * 0.55),
                        b * 0.08,
                    ),
                );
                pulleys(kit, e, front + b * 0.12, deck, big);
            }
        }
    }
    // ---- back: flywheel and gearbox, accessory case and magnetos, or marine gear
    let back = y_lo - b * 0.06;
    let fly_r = (s * 0.5 + b * 0.75).max(b * 1.1);
    match dress.drives {
        Drives::Wheels => {
            let len = 0.42 + (m.peak_torque_nm / 600.0).sqrt() * 0.16;
            let gray = Mat::Satin(0x8f949a);
            let c = Vec3::new(0.0, back, -s * 0.05);
            // Bell housing over the flywheel and clutch.
            kit.add(
                gray,
                along(
                    &[
                        (0.0, fly_r * 1.05),
                        (-len * 0.22, fly_r),
                        (-len * 0.38, fly_r * 0.66),
                        (-len * 0.4, 0.0),
                    ],
                    40,
                    Vec3::Y,
                    c,
                ),
            );
            kit.add(
                gray,
                fin(fly_r * 0.9, fly_r * 1.1, b * 0.08, Vec3::Y, c, 40),
            );
            // The gear case: a cast box tapering to the tail housing and output flange.
            let (gw, gh) = (fly_r * 0.52, fly_r * 0.6);
            let mid = c - Vec3::Y * len * 0.66;
            kit.add(gray, rbox(mid, Vec3::new(gw, len * 0.28, gh), gw * 0.35));
            kit.add(
                gray,
                along(
                    &[
                        (0.0, gw * 0.8),
                        (-len * 0.2, gw * 0.5),
                        (-len * 0.24, gw * 0.42),
                        (-len * 0.24, 0.0),
                    ],
                    24,
                    Vec3::Y,
                    mid - Vec3::Y * len * 0.27,
                ),
            );
            kit.add(
                Mat::Gunmetal,
                fin(
                    0.0,
                    gw * 0.55,
                    b * 0.1,
                    Vec3::Y,
                    mid - Vec3::Y * len * 0.52,
                    24,
                ),
            );
            // Lengthwise ribs down the sides and a bolted seam round the case.
            for side in [-1.0f32, 1.0] {
                for k in 0..3 {
                    let z = gh * (-0.5 + 0.5 * k as f32);
                    kit.add(
                        gray,
                        rbox(
                            mid + Vec3::new(side * gw * 1.02, 0.0, z),
                            Vec3::new(gw * 0.06, len * 0.25, b * 0.03),
                            b * 0.01,
                        ),
                    );
                }
            }
            kit.add(
                Mat::Satin(0x7d8288),
                rbox(
                    mid + Vec3::Y * len * 0.1,
                    Vec3::new(gw * 1.04, b * 0.05, gh * 1.03),
                    b * 0.02,
                ),
            );
            // Shift tower on top.
            kit.add(
                Mat::Gunmetal,
                rbox(
                    mid + Vec3::new(0.0, -len * 0.1, gh),
                    Vec3::new(gw * 0.35, len * 0.08, gh * 0.18),
                    b * 0.03,
                ),
            );
        }
        Drives::Shaft => {
            kit.add(
                block_mat,
                along(
                    &[(0.0, fly_r), (-b * 0.8, fly_r * 0.95), (-b * 0.8, 0.0)],
                    40,
                    Vec3::Y,
                    Vec3::new(0.0, back, 0.0),
                ),
            );
            if dress.reduction > 1.05 {
                // Marine reverse-reduction gear: a box with the output flange low.
                kit.add(
                    Mat::Satin(0x3d5a7a),
                    rbox(
                        Vec3::new(0.0, back - b * 1.6, -fly_r * 0.2),
                        Vec3::new(fly_r * 0.85, b * 0.8, fly_r * 1.1),
                        b * 0.15,
                    ),
                );
            }
        }
        Drives::Propeller => {
            // Accessory case with two magnetos.
            let z = if e.layout == Layout::Radial {
                0.0
            } else {
                b * 0.3
            };
            kit.add(
                Mat::Alloy,
                rbox(
                    Vec3::new(0.0, back - b * 0.25, z),
                    Vec3::new(b * 0.9, b * 0.25, b * 0.9),
                    b * 0.12,
                ),
            );
            for side in [-1.0f32, 1.0] {
                kit.add(
                    Mat::Satin(0x202020),
                    rod(
                        Vec3::new(side * b * 0.5, back - b * 0.5, z + b * 0.4),
                        Vec3::new(side * b * 0.5, back - b * 1.0, z + b * 0.4),
                        b * 0.22,
                        16,
                    ),
                );
            }
        }
        Drives::Thrust => {}
    }
}

/// How far the propeller shaft sits above the crank (spur reduction gears on inline and V
/// engines; radials and flats keep it on the crank).
pub fn prop_offset(e: &Piston, dress: Dress) -> f32 {
    if dress.reduction > 1.05 && matches!(e.layout, Layout::Inline | Layout::Vee) {
        e.bore * 0.9
    } else {
        0.0
    }
}

fn pulleys(kit: &mut Kit, e: &Piston, y: f32, deck: f32, big: bool) {
    let b = e.bore;
    if big {
        return;
    }
    let k = b / 0.086;
    let crank = Vec3::new(0.0, y, 0.0);
    let pump = Vec3::new(0.0, y, deck * 0.62);
    let alt = Vec3::new(b * 1.3, y, deck * 0.85);
    let ac = Vec3::new(-b * 1.25, y, deck * 0.1);
    let pts = [
        (crank, 0.075 * k),
        (pump, 0.05 * k),
        (alt, 0.032 * k),
        (ac, 0.045 * k),
    ];
    for (c, r) in pts {
        kit.add(
            Mat::Alloy,
            along(
                &[
                    (0.0, r * 0.9),
                    (0.0, r),
                    (0.025, r),
                    (0.025, r * 0.9),
                    (0.03, 0.0),
                ],
                24,
                Vec3::Y,
                c,
            ),
        );
    }
    // Alternator body behind its pulley.
    kit.add(
        Mat::Alloy,
        along(
            &[
                (0.0, 0.06 * k),
                (-0.12 * k, 0.06 * k),
                (-0.14 * k, 0.035 * k),
            ],
            20,
            Vec3::Y,
            alt,
        ),
    );
    // Belt: a loop around the pulleys.
    let by = 0.013 * k;
    let loop_pts = [
        crank + Vec3::new(0.0, by, -0.075 * k),
        ac + Vec3::new(-0.045 * k, by, 0.0),
        pump + Vec3::new(-0.04 * k, by, 0.03 * k),
        alt + Vec3::new(0.0, by, 0.032 * k),
        alt + Vec3::new(0.032 * k, by, 0.0),
        crank + Vec3::new(0.075 * k, by, 0.0),
        crank + Vec3::new(0.0, by, -0.075 * k),
    ];
    kit.add(Mat::Rubber, pipe(&spline(&loop_pts, 6), 0.006 * k, 6));
}

#[allow(clippy::too_many_arguments)]
fn exhausts_and_intakes(
    kit: &mut Kit,
    e: &Piston,
    cyls: &[Cyl],
    deck: f32,
    crank_r: f32,
    dress: Dress,
    (y_lo, y_hi): (f32, f32),
    seg: usize,
) {
    let b = e.bore;
    let big = b > 0.18;
    let head_h = if e.air_cooled || e.layout == Layout::Radial {
        b * 0.85
    } else {
        b * 0.62
    };
    let pr = (b * 0.17).max(0.012);
    let port_h = deck + head_h * 0.5;
    let turbo = e.induction == Induction::Turbo;
    let blower = e.induction == Induction::Supercharged;
    if e.layout == Layout::Radial {
        // Exhaust from each cylinder's front to a collector ring; intake from the rear blower.
        let front = cyls.iter().map(|c| c.y).fold(f32::MIN, f32::max) + b * 0.9;
        let ring_r = deck * 0.72;
        let ring: Vec<Vec3> = (0..=64)
            .map(|k| {
                let a = k as f32 / 64.0 * TAU;
                Vec3::new(a.sin() * ring_r, front, a.cos() * ring_r)
            })
            .collect();
        kit.add(Mat::HotSteel, pipe(&ring, pr * 1.3, 12));
        let rear = cyls.iter().map(|c| c.y).fold(f32::MAX, f32::min) - b * 1.1;
        let blower_r = crank_r * 0.95;
        kit.add(
            Mat::Alloy,
            along(
                &[
                    (0.0, blower_r * 0.6),
                    (-b * 0.2, blower_r),
                    (-b * 0.9, blower_r),
                    (-b, 0.0),
                ],
                40,
                Vec3::Y,
                Vec3::new(0.0, rear + b * 0.3, 0.0),
            ),
        );
        for c in cyls {
            let port = Vec3::Y * c.y + c.u * port_h;
            let to_ring = Vec3::new(c.u.x * ring_r, front, c.u.z * ring_r);
            kit.add(
                Mat::HotSteel,
                pipe(
                    &spline(
                        &[
                            port + Vec3::Y * b * 0.35,
                            port + Vec3::Y * b * 0.7 - c.u * b * 0.1,
                            to_ring,
                        ],
                        5,
                    ),
                    pr,
                    10,
                ),
            );
            let inlet = Vec3::Y * c.y + c.u * (deck + head_h * 0.3) - Vec3::Y * b * 0.35;
            let from = Vec3::Y * (rear + b * 0.1) + c.u * blower_r * 0.9;
            kit.add(
                Mat::Chrome,
                pipe(
                    &spline(&[from, from + c.u * b * 0.4 + Vec3::Y * b * 0.2, inlet], 5),
                    pr * 0.8,
                    10,
                ),
            );
        }
        return;
    }
    // Exhaust side and intake side of each bank. V: intake in the valley, exhaust outside.
    // Flat: exhaust down, intake up. Inline: exhaust on −X, intake on +X.
    let out_of = |c: &Cyl| -> (Vec3, Vec3) {
        let w = Vec3::Y.cross(c.u).normalize();
        match e.layout {
            Layout::Vee => {
                let away = Vec3::new(c.u.x.signum(), 0.0, 0.0);
                if w.dot(away) > 0.0 { (w, -w) } else { (-w, w) }
            }
            Layout::Flat => (Vec3::NEG_Z, Vec3::Z),
            _ => (Vec3::NEG_X, Vec3::X),
        }
    };
    // Collector per bank: low along the engine's side (petrol), or a big receiver at head height
    // (large diesels).
    let banks = e.banks() as usize;
    let rear_y = y_lo - b * 0.2;
    for bank in 0..banks {
        let mine: Vec<&Cyl> = cyls.iter().filter(|c| c.bank == bank).collect();
        let Some(first) = mine.first() else { continue };
        let (ex, _) = out_of(first);
        let u = first.u;
        if big {
            let rr = b * 0.55;
            let line_at = u * (port_h + b * 0.2) + ex * (b * 1.35);
            kit.add(
                Mat::Satin(0x6a6f72),
                along(
                    &[
                        (y_lo - b * 0.3, rr * 0.6),
                        (y_lo, rr),
                        (y_hi, rr),
                        (y_hi + b * 0.3, rr * 0.6),
                    ],
                    seg,
                    Vec3::Y,
                    Vec3::new(line_at.x, 0.0, line_at.z),
                ),
            );
            for c in &mine {
                let port = Vec3::Y * c.y + u * port_h + ex * b * 0.7;
                kit.add(
                    Mat::Satin(0x6a6f72),
                    rod(port, Vec3::new(line_at.x, c.y, line_at.z), b * 0.2, 16),
                );
            }
            // Turbocharger at the back end of the receiver.
            turbocharger(
                kit,
                Vec3::new(line_at.x, y_lo - b * 0.9, line_at.z + b * 0.4),
                b * 0.75,
            );
            // Scavenge or charge air receiver on the other side, lower.
            let (_, inn) = out_of(first);
            let air = u * (deck * 0.75) + inn * (b * 1.25);
            kit.add(
                Mat::Satin(0x4f6d5a),
                along(
                    &[(y_lo, 0.0), (y_lo, rr * 1.1), (y_hi, rr * 1.1), (y_hi, 0.0)],
                    seg,
                    Vec3::Y,
                    Vec3::new(air.x, 0.0, air.z),
                ),
            );
            continue;
        }
        let low = match e.layout {
            Layout::Flat => -crank_r - b * 0.9,
            _ => -crank_r * 0.2,
        };
        let coll = |y: f32| -> Vec3 {
            match e.layout {
                Layout::Flat => Vec3::new(u.x * (deck * 0.55), y, low),
                _ => u * (port_h * 0.35) + ex * (b * 1.15) + Vec3::new(0.0, y, low * 0.0),
            }
        };
        let join = coll(rear_y);
        if dress.drives == Drives::Propeller && e.layout != Layout::Flat {
            // Aero stubs: a short pipe from every port, swept back, out through the cowl.
            for c in &mine {
                let port = Vec3::Y * c.y + u * port_h + ex * (b * 0.72);
                let path = [
                    port,
                    port + ex * b * 0.5 - Vec3::Y * b * 0.1,
                    port + ex * b * 1.05 - Vec3::Y * b * 0.45,
                ];
                kit.add(Mat::HotSteel, pipe(&spline(&path, 4), pr * 1.1, 10));
            }
            continue;
        }
        for c in &mine {
            let port = Vec3::Y * c.y + u * port_h + ex * (b * 0.72);
            let path = [
                port,
                port + ex * b * 0.45,
                port + ex * b * 0.7 - u * b * 0.6 + Vec3::Y * (rear_y - c.y) * 0.15,
                coll(c.y + (rear_y - c.y) * 0.45),
                join,
            ];
            kit.add(Mat::HotSteel, pipe(&spline(&path, 5), pr, 10));
            // Port flange.
            kit.add(
                Mat::HotSteel,
                box_on(port, Vec3::new(b * 0.26, b * 0.24, b * 0.04), b * 0.03, ex),
            );
        }
        // Collector, then the turbo (one per bank on a V) or the tailpipe.
        let down = join - Vec3::Y * b * 0.8 - u * b * 0.3;
        if turbo && (bank == 0 || e.layout == Layout::Vee) {
            let t_at = join + ex * b * 0.4 - Vec3::Y * b * 0.4;
            turbocharger(kit, t_at, b * 0.75);
            kit.add(
                Mat::HotSteel,
                pipe(
                    &spline(
                        &[t_at, t_at - Vec3::Y * b * 0.6, down - Vec3::Y * b * 0.4],
                        5,
                    ),
                    pr * 1.3,
                    12,
                ),
            );
            // Charge pipe forward to the intercooler (cars) and back to the throttle.
            if dress.drives == Drives::Wheels {
                let fwd = Vec3::new(t_at.x, y_hi + b * 1.2, t_at.z + b * 0.2);
                kit.add(
                    Mat::Alloy,
                    pipe(
                        &spline(
                            &[
                                t_at + Vec3::Z * b * 0.5,
                                t_at + Vec3::Z * b * 0.5 + Vec3::Y * b,
                                fwd,
                            ],
                            6,
                        ),
                        pr * 1.15,
                        14,
                    ),
                );
            }
        } else {
            kit.add(Mat::HotSteel, pipe(&[join, down], pr * 1.2, 12));
        }
    }
    // Intake: plenum with runners to every port, throttle body at the front.
    if big {
        return;
    }
    let plen_at = |c: &Cyl| -> Vec3 {
        match e.layout {
            Layout::Vee => Vec3::new(0.0, c.y, deck * 1.25 + head_h),
            Layout::Flat => Vec3::new(0.0, c.y, crank_r + b * 1.0),
            _ => Vec3::new(b * 1.25 + 0.03, c.y, port_h + b * 0.35),
        }
    };
    let pc = plen_at(&cyls[0]);
    let plen_h = Vec3::new(b * 0.42, (y_hi - y_lo) * 0.44, b * 0.38);
    kit.add(
        if blower {
            Mat::Alloy
        } else {
            Mat::Satin(0x2a2a2a)
        },
        rbox(Vec3::new(pc.x, (y_lo + y_hi) * 0.5, pc.z), plen_h, b * 0.2),
    );
    if blower {
        // Roots blower ribs and its drive pulley at the front.
        for k in 0..6 {
            let y = y_lo + (y_hi - y_lo) * (k as f32 + 0.5) / 6.0;
            kit.add(
                Mat::Alloy,
                rbox(
                    Vec3::new(pc.x, y, pc.z + plen_h.z * 0.9),
                    Vec3::new(plen_h.x * 1.05, b * 0.03, b * 0.08),
                    b * 0.02,
                ),
            );
        }
        kit.add(
            Mat::Gunmetal,
            along(
                &[(0.0, b * 0.5), (b * 0.2, b * 0.5), (b * 0.2, 0.0)],
                24,
                Vec3::Y,
                Vec3::new(pc.x, y_hi + b * 0.1, pc.z),
            ),
        );
    }
    kit.add(
        Mat::Alloy,
        along(
            &[(0.0, b * 0.32), (b * 0.5, b * 0.32), (b * 0.5, b * 0.26)],
            24,
            Vec3::Y,
            Vec3::new(pc.x, y_hi - b * 0.1, pc.z),
        ),
    );
    for c in cyls {
        let (_, inn) = out_of(c);
        let port = Vec3::Y * c.y + c.u * port_h + inn * (b * 0.72);
        let p = plen_at(c);
        let path = [
            port,
            port + inn * b * 0.35 + c.u * b * 0.1,
            Vec3::new(p.x, c.y, p.z)
                - (Vec3::new(p.x, 0.0, p.z) - Vec3::new(port.x, 0.0, port.z)).normalize_or(Vec3::Z)
                    * plen_h.x
                    * 0.6,
        ];
        kit.add(
            Mat::Alloy,
            pipe(&spline(&path, 5), (b * 0.18).max(0.012), 10),
        );
    }
}

/// A turbocharger: the hot turbine snail and the alloy compressor snail on one shaft (along
/// X), centre `at`, size `r` (housing radius).
fn turbocharger(kit: &mut Kit, at: Vec3, r: f32) {
    let shaft = Vec3::Y;
    for (dx, mat, rr) in [
        (-r * 0.55, Mat::HotSteel, r),
        (r * 0.55, Mat::Alloy, r * 0.9),
    ] {
        kit.add(
            mat,
            along(
                &[
                    (-r * 0.35, rr * 0.3),
                    (-r * 0.3, rr * 0.85),
                    (0.0, rr),
                    (r * 0.3, rr * 0.85),
                    (r * 0.35, rr * 0.3),
                ],
                28,
                shaft,
                at + Vec3::Y * dx,
            ),
        );
    }
    kit.add(
        Mat::Gunmetal,
        rod(at - Vec3::Y * r * 0.3, at + Vec3::Y * r * 0.3, r * 0.35, 16),
    );
    // Compressor inlet.
    kit.add(
        Mat::Alloy,
        along(
            &[(0.0, r * 0.42), (r * 0.5, r * 0.45), (r * 0.5, r * 0.38)],
            24,
            Vec3::Y,
            at + Vec3::Y * r * 0.85,
        ),
    );
}

// ---------------------------------------------------------------------------- turbines

/// The cutaway's open wedge, radians (from +X toward −Z): the part's +X side and top.
const CUT: (f32, f32) = (0.17, 4.54);

fn shell(kit: &mut Kit, mat: Mat, profile: &[(f32, f32)], cut: bool) {
    if cut {
        kit.add(
            mat,
            revolve_arc(profile, 48, 0.0, 40.0, CUT.0, CUT.1, false),
        );
        let inner: Vec<(f32, f32)> = profile.iter().map(|&(y, r)| (y, r * 0.97)).collect();
        kit.add(
            Mat::Satin(0xb9bec2),
            revolve_arc(&inner, 48, 0.0, 40.0, CUT.0, CUT.1, true),
        );
    } else {
        kit.add(mat, revolve(profile, 64, 0.0, 40.0));
    }
}

/// A bladed disc: `n` blades from `r0` to `r1` at `y`, chord `c`, twisted by `twist` rad.
#[allow(clippy::too_many_arguments)]
fn blade_row(
    kit: &mut Kit,
    mat: Mat,
    y: f32,
    r0: f32,
    r1: f32,
    c: f32,
    n: usize,
    twist: f32,
    disc: bool,
) {
    if disc {
        kit.add(
            Mat::Gunmetal,
            fin(0.0, r0, c * 0.9, Vec3::Y, Vec3::Y * y, 32),
        );
    }
    let mut m = Mesh::default();
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        let radial = Vec3::new(a.cos(), 0.0, -a.sin());
        let q = Quat::from_rotation_arc(Vec3::X, radial) * Quat::from_rotation_x(twist);
        let blade = rbox_rot(
            radial * ((r0 + r1) * 0.5) + Vec3::Y * y,
            Vec3::new((r1 - r0) * 0.5, c * 0.5, c * 0.08),
            c * 0.04,
            q,
        );
        m.merge(&blade);
    }
    kit.add(mat, m);
}

fn turbine(kit: &mut Kit, t: &Turbine, m: &EngineModel, dress: Dress) {
    let fan = t.bypass > 0.05;
    // A centrifugal core is much wider than its intake face: draw everything to the casing.
    let face = t.face_diameter() * if t.centrifugal > 0 && !fan { 1.95 } else { 1.0 };
    let len = m.size.z;
    let cut = dress.stand || dress.drives == Drives::Thrust;
    let (y0, y1) = (-len * 0.5, len * 0.5);
    let rf = face * 0.5;
    let reverse = t.kind == TurbineKind::Shaft && dress.drives == Drives::Propeller;
    // Core section lengths.
    let ax = t.axial as f32;
    let cf = t.centrifugal as f32;
    let comp_len = face * (0.11 * ax + 0.25 * cf) + face * 0.1;
    let burn_len = face * 0.55;
    let turb_stages = 1
        + (t.axial as usize) / 6
        + if fan {
            2 + (t.bypass * 0.5) as usize
        } else {
            0
        }
        + if t.kind == TurbineKind::Shaft { 2 } else { 0 };
    let turb_len = face * 0.12 * turb_stages as f32;
    // Direction of flow: front to back, or back to front (reverse-flow turboprop).
    let dir = if reverse { 1.0 } else { -1.0 };
    let start = if reverse {
        y0 + face * 0.4
    } else {
        y1 - if fan { face * 0.45 } else { face * 0.15 }
    };
    let core_r = if fan {
        rf * (0.45 + 0.2 / (1.0 + t.bypass))
    } else {
        rf
    };
    let casing_d = face * 1.18;
    let case_r = (casing_d * 0.5).max(core_r * 1.12);
    // Outer casing (cut open), the fan duct for turbofans.
    if fan {
        shell(
            kit,
            Mat::Aluminium,
            &[
                (y1, rf * 1.12),
                (y1 - len * 0.1, rf * 1.16),
                (y1 - len * 0.55, rf * 1.1),
                (y1 - len * 0.7, rf * 0.95),
            ],
            cut,
        );
        // Fan and its spinner at the front.
        let fy = y1 - face * 0.2;
        let blades = if t.bypass > 2.0 { 24 } else { 18 };
        blade_row(
            kit,
            Mat::Alloy,
            fy,
            rf * 0.3,
            rf * 1.08,
            face * 0.22,
            blades,
            0.85,
            true,
        );
        kit.add(
            Mat::Alloy,
            along(
                &[(0.0, rf * 0.3), (face * 0.18, rf * 0.22), (face * 0.3, 0.0)],
                32,
                Vec3::Y,
                Vec3::Y * fy,
            ),
        );
        // Outlet guide vanes and the splitter.
        blade_row(
            kit,
            Mat::Satin(0x8a9096),
            fy - face * 0.35,
            core_r * 1.05,
            rf * 1.1,
            face * 0.1,
            40,
            0.2,
            false,
        );
        shell(
            kit,
            Mat::Satin(0xc7ccd1),
            &[
                (fy - face * 0.25, core_r * 0.98),
                (fy - face * 0.6, core_r * 1.08),
                (start + dir * (comp_len + burn_len + turb_len), core_r * 1.0),
                (y0 + len * 0.02, core_r * 0.72),
            ],
            cut,
        );
    } else {
        shell(
            kit,
            Mat::Aluminium,
            &[
                (y1, case_r * 0.92),
                (y1 - face * 0.1, case_r),
                (y0 + face * 0.25, case_r),
                (y0, case_r * 0.82),
            ],
            cut,
        );
        if !reverse {
            // Bellmouth or intake lip.
            kit.add(
                Mat::Alloy,
                along(
                    &[
                        (0.0, case_r * 0.98),
                        (face * 0.06, case_r * 1.03),
                        (face * 0.1, case_r * 0.9),
                    ],
                    48,
                    Vec3::Y,
                    Vec3::Y * (y1 - face * 0.1),
                ),
            );
        }
    }
    // Spool shaft.
    kit.add(
        Mat::Chrome,
        rod(
            Vec3::Y * (y0 + face * 0.1),
            Vec3::Y * (y1 - face * 0.1),
            face * 0.04,
            12,
        ),
    );
    // Axial compressor: hub grows, tip shrinks as the pressure rises.
    let mut y = start;
    let n_ax = t.axial as usize;
    for k in 0..n_ax {
        let f = k as f32 / (n_ax.max(1)) as f32;
        let hub = core_r * (0.45 + 0.3 * f);
        let tip = core_r * (0.95 - 0.15 * f);
        let c = face * 0.07;
        blade_row(
            kit,
            if f < 0.6 { Mat::Alloy } else { Mat::Stainless },
            y,
            hub,
            tip,
            c,
            28 + 3 * k,
            0.6,
            true,
        );
        blade_row(
            kit,
            Mat::Satin(0x9aa0a6),
            y + dir * face * 0.055,
            hub * 1.02,
            tip,
            c * 0.7,
            34 + 3 * k,
            -0.5,
            false,
        );
        y += dir * face * 0.11;
    }
    // Centrifugal stages: impeller and diffuser.
    for _ in 0..t.centrifugal {
        let r_out = core_r * 1.25;
        let prof = [
            (0.0, core_r * 0.35),
            (dir * face * 0.08, core_r * 0.5),
            (dir * face * 0.18, r_out * 0.85),
            (dir * face * 0.2, r_out),
            (dir * face * 0.2, 0.0),
        ];
        let prof: Vec<(f32, f32)> = if dir < 0.0 {
            prof.iter().rev().copied().collect()
        } else {
            prof.to_vec()
        };
        kit.add(Mat::Alloy, along(&prof, 40, Vec3::Y, Vec3::Y * y));
        for k in 0..14 {
            let a = k as f32 / 14.0 * TAU;
            let radial = Vec3::new(a.cos(), 0.0, -a.sin());
            kit.add(
                Mat::Alloy,
                rbox_rot(
                    radial * (r_out * 0.7) + Vec3::Y * (y + dir * face * 0.13),
                    Vec3::new(r_out * 0.3, face * 0.07, face * 0.006),
                    face * 0.004,
                    Quat::from_rotation_arc(Vec3::X, radial),
                ),
            );
        }
        kit.add(
            Mat::Gunmetal,
            fin(
                r_out,
                r_out * 1.18,
                face * 0.08,
                Vec3::Y,
                Vec3::Y * (y + dir * face * 0.2),
                40,
            ),
        );
        y += dir * face * 0.25;
    }
    // Combustor: annular liner with fuel nozzles.
    let cb_mid = y + dir * burn_len * 0.5;
    let liner_r = core_r * 0.75;
    kit.add(
        Mat::HotSteel,
        along(
            &[
                (-burn_len * 0.45, liner_r * 0.6),
                (-burn_len * 0.3, liner_r * 0.92),
                (burn_len * 0.3, liner_r * 0.92),
                (burn_len * 0.45, liner_r * 0.75),
            ],
            40,
            Vec3::Y,
            Vec3::Y * cb_mid,
        ),
    );
    let nozzles = (12.0 + core_r * 20.0) as usize;
    for k in 0..nozzles {
        let a = k as f32 / nozzles as f32 * TAU;
        let radial = Vec3::new(a.cos(), 0.0, -a.sin());
        let p0 = radial * (core_r * 1.05) + Vec3::Y * (cb_mid - dir * burn_len * 0.45);
        kit.add(
            Mat::Chrome,
            rod(
                p0,
                p0 - radial * core_r * 0.3 + Vec3::Y * dir * face * 0.05,
                face * 0.012,
                6,
            ),
        );
    }
    y += dir * burn_len;
    // Turbine stages (hot).
    for k in 0..turb_stages {
        let f = k as f32 / turb_stages.max(1) as f32;
        let hub = core_r * (0.55 - 0.1 * f);
        let tip = core_r * (0.85 + 0.25 * f * if fan { 1.0 } else { 0.4 });
        blade_row(
            kit,
            Mat::HotSteel,
            y,
            hub,
            tip,
            face * 0.07,
            60 + 4 * k,
            0.9,
            true,
        );
        blade_row(
            kit,
            Mat::Soot,
            y - dir * face * 0.05,
            hub,
            tip,
            face * 0.05,
            48 + 4 * k,
            -0.8,
            false,
        );
        y += dir * face * 0.12;
    }
    // Exhaust.
    match (t.kind, dress.drives) {
        (TurbineKind::Shaft, Drives::Propeller) => {
            // Reverse flow: the exhaust turns out through two stubs behind the gearbox, which
            // sits at the front with the propeller shaft.
            let ey = y1 - face * 1.6;
            for side in [-1.0f32, 1.0] {
                kit.add(
                    Mat::HotSteel,
                    pipe(
                        &spline(
                            &[
                                Vec3::new(side * case_r * 0.5, ey, 0.0),
                                Vec3::new(side * case_r * 1.1, ey + face * 0.1, -case_r * 0.15),
                                Vec3::new(side * case_r * 1.35, ey - face * 0.3, -case_r * 0.3),
                            ],
                            6,
                        ),
                        case_r * 0.28,
                        16,
                    ),
                );
            }
            kit.add(
                Mat::Alloy,
                along(
                    &[
                        (0.0, case_r * 0.95),
                        (face * 0.6, case_r * 0.9),
                        (face * 1.0, case_r * 0.5),
                        (face * 1.05, 0.0),
                    ],
                    48,
                    Vec3::Y,
                    Vec3::Y * (y1 - face * 1.1),
                ),
            );
            // Intake screen at the back.
            kit.add(
                Mat::Gunmetal,
                along(
                    &[(0.0, case_r * 0.95), (face * 0.4, case_r * 0.95)],
                    48,
                    Vec3::Y,
                    Vec3::Y * (y0 + face * 0.05),
                ),
            );
        }
        (TurbineKind::Shaft, _) => {
            // Exhaust volute rising from the power turbine, output shaft out of the back.
            let vy = y0 + face * 0.6;
            kit.add(
                Mat::HotSteel,
                rbox(
                    Vec3::new(0.0, vy, case_r * 0.8),
                    Vec3::new(case_r * 0.9, face * 0.45, case_r * 1.2),
                    face * 0.1,
                ),
            );
            kit.add(
                Mat::Chrome,
                rod(Vec3::Y * y0, Vec3::Y * (y0 - face * 0.6), face * 0.09, 16),
            );
        }
        _ => {
            let cone_y = y;
            kit.add(
                Mat::HotSteel,
                along(
                    &[
                        (0.0, core_r * 0.5),
                        (-face * 0.5, core_r * 0.25),
                        (-face * 0.75, 0.0),
                    ],
                    40,
                    Vec3::Y,
                    Vec3::Y * cone_y,
                ),
            );
            if t.afterburner {
                // Afterburner duct, spray rings and flame holders, then the nozzle petals.
                let ab0 = cone_y - face * 0.3;
                for (k, rr) in [0.55f32, 0.8].iter().enumerate() {
                    let ring: Vec<Vec3> = (0..=48)
                        .map(|i| {
                            let a = i as f32 / 48.0 * TAU;
                            Vec3::new(
                                a.cos() * core_r * rr,
                                ab0 - k as f32 * face * 0.12,
                                -a.sin() * core_r * rr,
                            )
                        })
                        .collect();
                    kit.add(Mat::Chrome, pipe(&ring, face * 0.01, 6));
                }
                let petals = 18;
                for k in 0..petals {
                    let a = k as f32 / petals as f32 * TAU;
                    let radial = Vec3::new(a.cos(), 0.0, -a.sin());
                    let q = Quat::from_rotation_arc(Vec3::Z, radial);
                    kit.add(
                        Mat::HotSteel,
                        rbox_rot(
                            radial * (core_r * 0.93) + Vec3::Y * (y0 + face * 0.25),
                            Vec3::new(core_r * 0.17, face * 0.25, face * 0.01),
                            face * 0.005,
                            q * Quat::from_rotation_x(-0.12),
                        ),
                    );
                }
            }
        }
    }
    let _ = dress.accent;
}

// ---------------------------------------------------------------------------- electric

fn electric(kit: &mut Kit, e: &Electric, m: &EngineModel, dress: Dress) {
    let r = m.size.x * 0.5;
    let l = m.size.z;
    let (y0, y1) = (-l * 0.5, l * 0.5);
    // Can with axial cooling fins and two end bells.
    kit.add(
        Mat::Satin(0x3b4046),
        along(
            &[(y0 + l * 0.1, r * 0.88), (y1 - l * 0.1, r * 0.88)],
            48,
            Vec3::Y,
            Vec3::ZERO,
        ),
    );
    let fins = 28;
    let mut fm = Mesh::default();
    for k in 0..fins {
        let a = k as f32 / fins as f32 * TAU;
        let radial = Vec3::new(a.cos(), 0.0, -a.sin());
        fm.merge(&rbox_rot(
            radial * (r * 0.93),
            Vec3::new(r * 0.08, l * 0.38, r * 0.018),
            r * 0.01,
            Quat::from_rotation_arc(Vec3::X, radial),
        ));
    }
    kit.add(Mat::Satin(0x3b4046), fm);
    for (y, s) in [(y1 - l * 0.1, 1.0f32), (y0 + l * 0.1, -1.0)] {
        kit.add(
            Mat::Alloy,
            along(
                &[
                    (0.0, r * 0.95),
                    (s * l * 0.06, r * 0.9),
                    (s * l * 0.1, r * 0.5),
                    (s * l * 0.11, 0.0),
                ],
                48,
                Vec3::Y,
                Vec3::Y * y,
            ),
        );
    }
    // Output shaft (front), inverter on top, three orange phase cables.
    kit.add(
        Mat::Chrome,
        rod(Vec3::Y * y1, Vec3::Y * (y1 + l * 0.18), r * 0.14, 16),
    );
    let inv_h = Vec3::new(r * 0.8, l * 0.42, r * 0.28);
    let inv_c = Vec3::new(0.0, 0.0, r + inv_h.z + r * 0.05);
    kit.add(Mat::Alloy, rbox(inv_c, inv_h, r * 0.06));
    kit.add(
        Mat::Satin(dress.accent),
        rbox(
            inv_c + Vec3::Z * inv_h.z,
            Vec3::new(inv_h.x * 0.7, inv_h.y * 0.6, r * 0.01),
            r * 0.005,
        ),
    );
    let thick = (e.power_kw / e.voltage * 0.0016).clamp(0.008, 0.03);
    for k in 0..3 {
        let x = (k as f32 - 1.0) * r * 0.25;
        let a = inv_c + Vec3::new(x, -inv_h.y, -inv_h.z * 0.4);
        let b = Vec3::new(x, y0 + l * 0.18, r * 0.9);
        kit.add(
            Mat::Satin(0xe36b1a),
            pipe(
                &spline(&[a, a - Vec3::Y * l * 0.12, b + Vec3::Z * r * 0.15, b], 6),
                thick,
                8,
            ),
        );
    }
    // HV cables away to the battery.
    for side in [-1.0f32, 1.0] {
        let a = inv_c + Vec3::new(side * inv_h.x * 0.6, -inv_h.y, 0.0);
        kit.add(
            Mat::Satin(0xe36b1a),
            pipe(
                &spline(
                    &[
                        a,
                        a - Vec3::Y * l * 0.3,
                        a - Vec3::Y * l * 0.5 - Vec3::Z * r,
                    ],
                    6,
                ),
                thick * 1.3,
                8,
            ),
        );
    }
    if dress.stand && e.battery_kwh > 0.0 {
        // The pack beside it: modules in a tray (≈ 0.25 kWh per litre at pack level).
        let vol = e.battery_kwh / 250.0;
        let h = 0.14f32.max((vol / 2.0).cbrt() * 0.4);
        // A sample tray of modules, not the whole pack, so the motor stays the subject.
        let w = (vol / h).sqrt().min(r * 2.2);
        let h = h.min(r * 0.7);
        let c = Vec3::new(-(r + w * 0.5 + 0.25), 0.0, stand_floor(m) + h * 0.5);
        kit.add(
            Mat::Gunmetal,
            rbox(c, Vec3::new(w * 0.5, w * 0.5, h * 0.5), 0.02),
        );
        let n = (w / 0.3).clamp(2.0, 10.0) as usize;
        for i in 0..n {
            for j in 0..n {
                let p = c + Vec3::new(
                    (i as f32 + 0.5) / n as f32 * w - w * 0.5,
                    (j as f32 + 0.5) / n as f32 * w - w * 0.5,
                    h * 0.5,
                );
                kit.add(
                    Mat::Satin(0x2b6cb0),
                    rbox(
                        p,
                        Vec3::new(w / n as f32 * 0.42, w / n as f32 * 0.42, 0.01),
                        0.004,
                    ),
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------- stand

/// The floor under an engine on its stand, in the engine frame (z).
pub fn stand_floor(m: &EngineModel) -> f32 {
    -(m.size.y * 0.62 + m.size.y * 0.1)
}

/// How far below its part origin an engine part on the stand reaches (negative), with the part
/// lying down (thrust axis forward, engine up along +Y).
pub fn bench_floor(kind: crate::craft::catalog::PartKind, p: &crate::craft::Params) -> f32 {
    use crate::craft::catalog::PartKind;
    use crate::craft::engine;
    let m = engine::model(kind, p);
    let f = stand_floor(&m);
    match kind {
        PartKind::Propeller => {
            let lift = match engine::design(kind, p) {
                Some(Design::Piston(e)) => -prop_offset(
                    &e,
                    Dress {
                        accent: 0,
                        drives: Drives::Propeller,
                        reduction: p.get("reduction"),
                        stand: true,
                    },
                ),
                _ => 0.0,
            };
            f + lift
        }
        PartKind::Screw => f.min(-p.get("diameter") * 0.5),
        _ => f,
    }
}

fn stand(kit: &mut Kit, m: &EngineModel, _dress: Dress) {
    let s = m.size;
    let floor = stand_floor(m);
    let l = s.z;
    let t = (s.y * 0.035).max(0.012);
    let blue = Mat::Satin(0x2f5d8a);
    // Base: two rails along the engine and two cross members, on the floor.
    for side in [-1.0f32, 1.0] {
        kit.add(
            blue,
            rbox(
                Vec3::new(side * s.x * 0.42, 0.0, floor + t),
                Vec3::new(t, l * 0.5, t),
                t * 0.3,
            ),
        );
    }
    for y in [-l * 0.36, l * 0.36] {
        kit.add(
            blue,
            rbox(
                Vec3::new(0.0, y, floor + t * 2.5),
                Vec3::new(s.x * 0.45, t, t * 0.6),
                t * 0.3,
            ),
        );
        // A post up to a cradle under the crankcase.
        let top = -s.y * 0.3;
        kit.add(
            blue,
            rbox(
                Vec3::new(0.0, y, (floor + top) * 0.5),
                Vec3::new(t * 1.2, t * 1.2, (top - floor) * 0.5),
                t * 0.3,
            ),
        );
        kit.add(
            Mat::Gunmetal,
            rbox(
                Vec3::new(0.0, y, top),
                Vec3::new(s.x * 0.22, t * 1.5, t * 0.5),
                t * 0.3,
            ),
        );
    }
}

/// Roughly where an engine part on the stand reaches (lying down as on the stand: thrust
/// forward along −Z, up +Y), for framing the view.
pub fn bench_bounds(
    kind: crate::craft::catalog::PartKind,
    p: &crate::craft::Params,
) -> (Vec3, Vec3) {
    use crate::craft::catalog::PartKind;
    use crate::craft::engine;
    let m = engine::model(kind, p);
    let s = m.size;
    // The engine's centre along its own +Y (forward), as each part draws it.
    let along = match kind {
        PartKind::Propeller => {
            let r = crate::craft::physics::propeller_cowl_radius(p);
            r * 3.2 - s.z * 0.5
        }
        PartKind::Screw => p.get("diameter") * 1.6 + s.z * 0.6,
        _ => 0.0,
    };
    let half_len = s.z * 0.75;
    let half_w = (s.x * 0.65).max(s.y * 0.4);
    let lo = Vec3::new(-half_w, bench_floor(kind, p), -(along + half_len));
    let hi = Vec3::new(half_w, s.y * 0.85, -(along - half_len));
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;
    use crate::craft::catalog::PartKind;
    use crate::craft::engine;
    use crate::craft::mesh::parts::{self, Context, Paint};

    const PAINT: Paint = Paint {
        own: 0xffffff,
        primary: 0xffffff,
        secondary: 0x222222,
        accent: 0xc0392b,
        trim: 0x111111,
    };

    /// Every standard engine draws, on the stand and in place, with sane geometry that fits
    /// its stand's floor.
    #[test]
    fn every_standard_engine_draws() {
        for kind in [
            PartKind::Motor,
            PartKind::Propeller,
            PartKind::Jet,
            PartKind::Screw,
        ] {
            for st in engine::standards(kind) {
                let mut part = Part::new(kind);
                for (k, v) in engine::standard_params(kind, st.name) {
                    part.set(k, v);
                }
                let p = part.all_params();
                for bench in [false, true] {
                    let d = parts::draw(
                        kind,
                        &p,
                        PAINT,
                        Context {
                            waterline: None,
                            bench,
                            ..Context::default()
                        },
                    );
                    let verts: usize = d.fixed.iter().map(|pc| pc.mesh.vertices.len()).sum();
                    assert!(verts > 50, "{} {}: {verts} vertices", st.name, bench);
                    assert!(verts < 400_000, "{} {}: {verts} vertices", st.name, bench);
                    for pc in &d.fixed {
                        for v in &pc.mesh.vertices {
                            assert!(
                                v.position.iter().all(|c| c.is_finite()),
                                "{}: bad vertex",
                                st.name
                            );
                        }
                    }
                }
                let m = engine::model(kind, &p);
                assert!(stand_floor(&m) < 0.0);
            }
        }
    }
}
