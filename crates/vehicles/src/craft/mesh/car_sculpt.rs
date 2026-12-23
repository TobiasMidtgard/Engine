//! Sculpted coupé and saloon bodies, drawn the way a production car's surfaces are: side,
//! plan and section profiles (bonnet and deck, fender crowns, the widest-point line with
//! its tumblehome above and tuck-under below, a shoulder crease that rises over the rear
//! haunch, a narrower greenhouse with its own roof line) blended into one signed-distance
//! shell, with the openings (slim wrap-round headlamps, the lower grille and corner
//! intakes, a full-width tail-lamp bar, exhausts, a side vent) carved as real pockets.
//!
//! The profiles are drawn once for a reference car (4.6 m, axles at −1.35 / +1.30 m,
//! heights above the ground) and stretched to the design's numbers: lengthwise piecewise
//! through the bumpers and axles, so the wheel arches always land on the wheels; across by
//! the width; up by the body height above the clearance. Wheel wells, liners and arch lips
//! are cut in the design's own frame, so they stay round whatever the stretch.
//!
//! The glass is see-through (tinted, with a black frit band) over a cabin: the shell's own
//! inner skin a few centimetres in (headliner, door cards, floor and bulkheads), seats, a
//! dashboard, a steering wheel and a centre console.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::{Mesh, Vertex};

use super::materials::Mat;
use super::parts::{Drawn, Paint, add};
use super::shapes::{pipe, rbox, rbox_rot, rod};
use crate::craft::Params;
use crate::craft::geometry::BodyShape;
use crate::models::cars::details::Proj;
use crate::models::cars::glass::Pane;
use crate::models::cars::mesher::{self, Assign, field_ao, split, surface_nets, vtx};
use crate::models::cars::sdf::{Table, bump, gradient, on_surface, rmax, rmin, sd_polygon, sstep};

/// The saloon's and the pickup's style numbers (`BODY_STYLES`); the coupé is 0.
pub const SALOON: usize = 1;
pub const PICKUP: usize = 2;
pub const VAN: usize = 3;

/// Half the width of a panel shut line (reference metres).
const GAP: f32 = 0.0045;

/// The reference car's bumpers and axles (z) and the floor height its profiles are drawn on.
const REF_Z: [f32; 4] = [-2.30, -1.35, 1.30, 2.30];
const REF_FLOOR: f32 = 0.125;

/// The glass's black ceramic edge band and its seals.
const FRIT: Mat = Mat::Gloss(0x060708);

/// The pickup's bed: front wall (reference z, behind the cab) and floor height.
const BED_Z0: f32 = 0.985;
const BED_FLOOR: f32 = 0.66;

/// How far a pocket's rounded lip can sit below the plain skin past its outline.
const LIP: f32 = 0.05;

fn poly(points: &[(f32, f32)]) -> Vec<Vec2> {
    points.iter().map(|&(a, b)| Vec2::new(a, b)).collect()
}

fn lift(points: &[(f32, f32)], dh: f32) -> Vec<Vec2> {
    points.iter().map(|&(a, b)| Vec2::new(a, b + dh)).collect()
}

/// Design ↔ reference coordinates.
#[derive(Debug, Clone, Copy)]
struct Map {
    /// Design knots along z (bumpers and axles).
    zd: [f32; 4],
    sx: f32,
    sy: f32,
    clearance: f32,
}

impl Map {
    fn seg(&self, z: f32) -> usize {
        if z < self.zd[1] {
            0
        } else if z < self.zd[2] {
            1
        } else {
            2
        }
    }

    /// Reference z and the stretch dz_ref/dz there.
    fn z(&self, z: f32) -> (f32, f32) {
        let i = self.seg(z);
        let s = (REF_Z[i + 1] - REF_Z[i]) / (self.zd[i + 1] - self.zd[i]);
        (REF_Z[i] + (z - self.zd[i]) * s, s)
    }

    fn z_back(&self, zr: f32) -> f32 {
        let i = if zr < REF_Z[1] {
            0
        } else if zr < REF_Z[2] {
            1
        } else {
            2
        };
        let s = (self.zd[i + 1] - self.zd[i]) / (REF_Z[i + 1] - REF_Z[i]);
        self.zd[i] + (zr - REF_Z[i]) * s
    }

    fn h(&self, y: f32) -> f32 {
        REF_FLOOR + (y - self.clearance) * self.sy
    }

    fn y_back(&self, h: f32) -> f32 {
        self.clearance + (h - REF_FLOOR) / self.sy
    }

    /// (|x|, h, z) in the reference frame, and the largest stretch there (reference
    /// distances divided by it are design distances, or a little less).
    fn refp(&self, p: Vec3) -> (Vec3, f32) {
        let (z, sz) = self.z(p.z);
        (
            Vec3::new(p.x.abs() * self.sx, self.h(p.y), z),
            self.sx.max(self.sy).max(sz),
        )
    }

    /// A design point from reference (x, h, z) (x keeps its sign).
    fn back(&self, x: f32, h: f32, z: f32) -> Vec3 {
        Vec3::new(x / self.sx, self.y_back(h), self.z_back(z))
    }
}

/// The openings, outlined in front view (|x|, h), rear view (|x|, h) or side view (z, h).
struct Openings {
    headlight: Vec<Vec2>,
    grille: Vec<Vec2>,
    intake: Vec<Vec2>,
    tail: Vec<Vec2>,
    vent: Option<Vec<Vec2>>,
    exhaust: (Vec2, f32),
    /// Projector lens centres (|x|, h) and radius.
    projectors: ([f32; 2], f32, f32),
}

/// A sculpted coupé or saloon body.
pub struct Sculpt {
    pub b: BodyShape,
    m: Map,
    saloon: bool,
    /// A pickup: a tall bonnet, a crew cab with a vertical back window, an open bed.
    truck: bool,
    /// A panel van: one box from a short bonnet to an upright tail, glass only in the cab.
    van: bool,
    /// Greenhouse shift rearward (reference m) from the cabin-forward number.
    shift: f32,
    hood: Table,
    fender: Table,
    plan: Table,
    hmax: Table,
    cup: Table,
    clow: Table,
    shoulder: Table,
    floor: Table,
    nose: Table,
    tail: Table,
    roof: Table,
    gh_w: Table,
    belt: Table,
    crease: Table,
    corner_x: Table,
    windshield: Pane,
    backlight: Pane,
    side: Pane,
    open: Openings,
    /// Design wheel centres (z), centre height and arch radius; the wells' inner wall |x|.
    za: [f32; 2],
    ay: f32,
    ra: f32,
    liner_x: f32,
    /// Lowest glass (reference h): nothing below it is glass.
    glass_floor: f32,
}

impl Sculpt {
    pub fn new(p: &Params) -> Self {
        let b = BodyShape::of(p);
        let saloon = b.style == SALOON;
        let truck = b.style == PICKUP;
        let van = b.style == VAN;
        let (zf, zr) = b.axles();
        let l = b.length;
        let roof_ref = if van {
            1.925
        } else if truck {
            1.745
        } else if saloon {
            1.455
        } else {
            1.25
        };
        let half_ref = if van {
            0.965
        } else if truck {
            1.0
        } else if saloon {
            0.955
        } else {
            0.985
        };
        let m = Map {
            zd: [-l * 0.5, zf, zr, l * 0.5],
            sx: half_ref / (b.width * 0.5),
            sy: (roof_ref - REF_FLOOR) / b.height.max(0.5),
            clearance: b.clearance,
        };
        let shift = ((0.45 - b.cabin) * 0.8).clamp(-0.3, 0.3);
        let sh = |pts: &[(f32, f32)]| {
            let moved: Vec<(f32, f32)> = pts.iter().map(|&(z, v)| (z + shift, v)).collect();
            Table::of(&moved)
        };
        let blank = || Table::from_fn(0.0, 1.0, 2, |_| (0.0, 0.0));
        let mut s = if van {
            Self {
                hood: Table::of(&[
                    (-2.30, 0.77),
                    (-2.22, 0.85),
                    (-2.05, 0.925),
                    (-1.85, 0.99),
                    (-1.68, 1.03),
                    (-1.50, 1.05),
                    (0.00, 1.07),
                    (2.30, 1.09),
                ]),
                fender: Table::of(&[
                    (-2.30, 0.0),
                    (-1.90, 0.008),
                    (-1.35, 0.012),
                    (-1.0, 0.0),
                    (2.3, 0.0),
                ]),
                plan: Table::of(&[
                    (-2.30, 0.87),
                    (-2.16, 0.925),
                    (-1.92, 0.952),
                    (-1.35, 0.962),
                    (2.00, 0.965),
                    (2.30, 0.945),
                ]),
                hmax: Table::of(&[(-2.3, 0.70), (2.3, 0.72)]),
                cup: Table::of(&[(-2.3, 0.16), (2.3, 0.12)]),
                clow: Table::of(&[(-2.3, 0.3), (2.3, 0.3)]),
                shoulder: Table::of(&[(-2.3, 0.045), (2.3, 0.04)]),
                floor: Table::of(&[
                    (-2.30, 0.30),
                    (-2.10, 0.20),
                    (-1.80, 0.125),
                    (1.75, 0.125),
                    (2.05, 0.19),
                    (2.30, 0.27),
                ]),
                nose: Table::of(&[
                    (0.25, -2.17),
                    (0.33, -2.255),
                    (0.45, -2.288),
                    (0.68, -2.30),
                    (0.78, -2.285),
                    (0.84, -2.23),
                ]),
                tail: Table::of(&[(0.26, 2.15), (0.34, 2.255), (0.45, 2.288), (1.95, 2.30)]),
                roof: Table::of(&[
                    (-1.80, 0.98),
                    (-1.62, 1.15),
                    (-1.40, 1.42),
                    (-1.20, 1.64),
                    (-1.03, 1.79),
                    (-0.86, 1.875),
                    (-0.60, 1.915),
                    (0.00, 1.925),
                    (2.10, 1.925),
                    (2.30, 1.91),
                ]),
                gh_w: Table::of(&[(-2.0, 0.96), (2.4, 0.96)]),
                belt: Table::of(&[(-2.0, 1.04), (2.3, 1.09)]),
                crease: Table::of(&[(-2.3, 0.90), (2.3, 0.93)]),
                ..Self::blank(b, m, 0.0, blank)
            }
        } else if truck {
            Self {
                hood: Table::of(&[
                    (-2.30, 0.985),
                    (-2.22, 1.03),
                    (-2.05, 1.06),
                    (-1.60, 1.085),
                    (-1.00, 1.105),
                    (-0.70, 1.12),
                    (-0.52, 1.15),
                    (-0.30, 1.16),
                    (0.50, 1.165),
                    (2.30, 1.17),
                ]),
                fender: Table::of(&[
                    (-2.30, 0.0),
                    (-2.05, 0.012),
                    (-1.35, 0.02),
                    (-0.80, 0.012),
                    (-0.50, 0.0),
                    (2.30, 0.0),
                ]),
                plan: Table::of(&[
                    (-2.30, 0.92),
                    (-2.18, 0.965),
                    (-1.95, 0.99),
                    (-1.35, 1.0),
                    (-0.70, 0.99),
                    (0.30, 0.985),
                    (1.00, 0.99),
                    (1.30, 1.0),
                    (2.05, 0.997),
                    (2.30, 0.985),
                ]),
                hmax: Table::of(&[(-2.3, 0.78), (2.3, 0.80)]),
                cup: Table::of(&[(-2.3, 0.22), (2.3, 0.18)]),
                clow: Table::of(&[(-2.3, 0.3), (2.3, 0.3)]),
                shoulder: Table::of(&[(-2.3, 0.04), (-0.6, 0.035), (2.3, 0.03)]),
                floor: Table::of(&[
                    (-2.30, 0.36),
                    (-2.15, 0.27),
                    (-1.90, 0.19),
                    (-1.60, 0.125),
                    (1.60, 0.125),
                    (1.95, 0.20),
                    (2.30, 0.33),
                ]),
                nose: Table::of(&[
                    (0.30, -2.16),
                    (0.40, -2.255),
                    (0.55, -2.285),
                    (0.80, -2.30),
                    (0.95, -2.29),
                    (1.01, -2.24),
                    (1.05, -2.12),
                ]),
                tail: Table::of(&[
                    (0.30, 2.14),
                    (0.38, 2.26),
                    (0.50, 2.29),
                    (1.12, 2.30),
                    (1.17, 2.28),
                    (1.21, 2.18),
                ]),
                roof: Table::of(&[
                    (-0.78, 1.08),
                    (-0.62, 1.17),
                    (-0.42, 1.37),
                    (-0.22, 1.55),
                    (-0.06, 1.67),
                    (0.10, 1.725),
                    (0.30, 1.745),
                    (0.75, 1.745),
                    (0.95, 1.735),
                ]),
                gh_w: Table::of(&[(-0.8, 0.98), (1.0, 0.98)]),
                belt: Table::of(&[(-0.8, 1.15), (0.0, 1.16), (1.0, 1.17)]),
                crease: Table::of(&[(-2.3, 0.97), (2.3, 1.0)]),
                ..Self::blank(b, m, 0.0, blank)
            }
        } else if saloon {
            Self {
                hood: Table::of(&[
                    (-2.30, 0.60),
                    (-2.20, 0.665),
                    (-2.05, 0.725),
                    (-1.80, 0.78),
                    (-1.35, 0.83),
                    (-0.90, 0.865),
                    (-0.50, 0.895),
                    (-0.20, 0.92),
                    (0.30, 0.94),
                    (0.90, 0.96),
                    (1.40, 0.98),
                    (1.80, 0.998),
                    (2.10, 1.012),
                    (2.30, 1.02),
                ]),
                fender: Table::of(&[
                    (-2.30, 0.0),
                    (-2.05, 0.02),
                    (-1.70, 0.04),
                    (-1.35, 0.045),
                    (-0.90, 0.03),
                    (-0.50, 0.0),
                    (0.60, 0.0),
                    (1.00, 0.015),
                    (1.35, 0.03),
                    (1.85, 0.025),
                    (2.30, 0.01),
                ]),
                plan: Table::of(&[
                    (-2.30, 0.80),
                    (-2.10, 0.875),
                    (-1.80, 0.915),
                    (-1.35, 0.935),
                    (-0.90, 0.93),
                    (-0.40, 0.922),
                    (0.30, 0.92),
                    (0.85, 0.935),
                    (1.30, 0.955),
                    (1.65, 0.948),
                    (1.95, 0.915),
                    (2.15, 0.87),
                    (2.30, 0.80),
                ]),
                hmax: Table::of(&[
                    (-2.3, 0.50),
                    (-1.4, 0.53),
                    (-0.4, 0.57),
                    (0.6, 0.60),
                    (1.3, 0.64),
                    (2.3, 0.65),
                ]),
                cup: Table::of(&[
                    (-2.3, 0.5),
                    (-1.4, 0.5),
                    (-0.6, 0.7),
                    (0.3, 0.8),
                    (1.0, 0.8),
                    (1.5, 0.7),
                    (2.3, 0.65),
                ]),
                clow: Table::of(&[
                    (-2.3, 0.35),
                    (-1.0, 0.45),
                    (0.3, 0.5),
                    (1.5, 0.45),
                    (2.3, 0.4),
                ]),
                shoulder: Table::of(&[
                    (-2.3, 0.06),
                    (-1.4, 0.07),
                    (-0.5, 0.05),
                    (0.3, 0.04),
                    (1.0, 0.05),
                    (1.5, 0.06),
                    (2.3, 0.05),
                ]),
                floor: Table::of(&[
                    (-2.30, 0.25),
                    (-2.10, 0.19),
                    (-1.85, 0.15),
                    (-1.55, 0.125),
                    (1.55, 0.13),
                    (1.85, 0.17),
                    (2.10, 0.25),
                    (2.30, 0.34),
                ]),
                nose: Table::of(&[
                    (0.12, -2.05),
                    (0.20, -2.165),
                    (0.30, -2.24),
                    (0.40, -2.262),
                    (0.50, -2.255),
                    (0.58, -2.228),
                    (0.65, -2.19),
                    (0.71, -2.14),
                    (0.84, -2.03),
                ]),
                tail: Table::of(&[
                    (0.24, 1.96),
                    (0.36, 2.08),
                    (0.52, 2.17),
                    (0.70, 2.225),
                    (0.86, 2.255),
                    (0.96, 2.272),
                    (1.01, 2.282),
                    (1.05, 2.262),
                    (1.10, 2.16),
                ]),
                roof: sh(&[
                    (-0.80, 0.86),
                    (-0.62, 0.93),
                    (-0.40, 1.07),
                    (-0.18, 1.22),
                    (0.00, 1.33),
                    (0.15, 1.40),
                    (0.35, 1.44),
                    (0.60, 1.455),
                    (0.85, 1.452),
                    (1.05, 1.432),
                    (1.20, 1.39),
                    (1.36, 1.30),
                    (1.52, 1.19),
                    (1.68, 1.095),
                    (1.84, 1.03),
                    (2.00, 0.99),
                ]),
                gh_w: sh(&[
                    (-0.8, 0.82),
                    (0.9, 0.82),
                    (1.2, 0.79),
                    (1.5, 0.74),
                    (1.8, 0.67),
                    (2.1, 0.58),
                ]),
                belt: sh(&[
                    (-0.8, 0.925),
                    (-0.2, 0.935),
                    (0.5, 0.95),
                    (1.1, 0.965),
                    (1.6, 0.985),
                    (2.1, 1.0),
                ]),
                crease: Table::of(&[
                    (-2.3, 0.68),
                    (-1.7, 0.73),
                    (-1.0, 0.75),
                    (-0.2, 0.76),
                    (0.6, 0.775),
                    (1.2, 0.80),
                    (1.8, 0.815),
                    (2.3, 0.82),
                ]),
                ..Self::blank(b, m, shift, blank)
            }
        } else {
            Self {
                hood: Table::of(&[
                    (-2.30, 0.56),
                    (-2.20, 0.615),
                    (-2.05, 0.675),
                    (-1.80, 0.735),
                    (-1.35, 0.79),
                    (-0.90, 0.825),
                    (-0.50, 0.855),
                    (-0.25, 0.875),
                    (0.05, 0.905),
                    (0.50, 0.925),
                    (0.90, 0.94),
                    (1.30, 0.945),
                    (1.75, 0.95),
                    (2.05, 0.968),
                    (2.30, 0.982),
                ]),
                fender: Table::of(&[
                    (-2.30, 0.0),
                    (-2.10, 0.03),
                    (-1.75, 0.065),
                    (-1.35, 0.075),
                    (-0.95, 0.055),
                    (-0.55, 0.02),
                    (-0.25, 0.0),
                    (0.55, 0.0),
                    (0.95, 0.025),
                    (1.30, 0.05),
                    (1.80, 0.042),
                    (2.30, 0.02),
                ]),
                plan: Table::of(&[
                    (-2.30, 0.84),
                    (-2.10, 0.895),
                    (-1.80, 0.93),
                    (-1.35, 0.948),
                    (-0.95, 0.935),
                    (-0.50, 0.905),
                    (0.00, 0.893),
                    (0.45, 0.905),
                    (0.85, 0.945),
                    (1.25, 0.985),
                    (1.60, 0.968),
                    (1.95, 0.905),
                    (2.15, 0.85),
                    (2.30, 0.78),
                ]),
                hmax: Table::of(&[
                    (-2.3, 0.46),
                    (-1.4, 0.49),
                    (-0.4, 0.52),
                    (0.6, 0.56),
                    (1.3, 0.62),
                    (2.3, 0.62),
                ]),
                cup: Table::of(&[
                    (-2.3, 0.55),
                    (-1.4, 0.55),
                    (-0.6, 0.85),
                    (0.3, 1.0),
                    (1.0, 0.95),
                    (1.5, 0.8),
                    (2.3, 0.75),
                ]),
                clow: Table::of(&[
                    (-2.3, 0.35),
                    (-1.0, 0.45),
                    (0.3, 0.5),
                    (1.5, 0.45),
                    (2.3, 0.4),
                ]),
                shoulder: Table::of(&[
                    (-2.3, 0.06),
                    (-1.4, 0.075),
                    (-0.5, 0.05),
                    (0.3, 0.035),
                    (1.0, 0.055),
                    (1.5, 0.07),
                    (2.3, 0.05),
                ]),
                floor: Table::of(&[
                    (-2.30, 0.24),
                    (-2.10, 0.19),
                    (-1.85, 0.15),
                    (-1.55, 0.125),
                    (1.55, 0.13),
                    (1.85, 0.17),
                    (2.10, 0.25),
                    (2.30, 0.34),
                ]),
                nose: Table::of(&[
                    (0.10, -2.05),
                    (0.18, -2.16),
                    (0.28, -2.235),
                    (0.37, -2.258),
                    (0.45, -2.25),
                    (0.53, -2.22),
                    (0.59, -2.175),
                    (0.64, -2.13),
                    (0.76, -2.05),
                ]),
                tail: Table::of(&[
                    (0.22, 1.94),
                    (0.34, 2.06),
                    (0.50, 2.15),
                    (0.66, 2.205),
                    (0.82, 2.24),
                    (0.92, 2.262),
                    (0.97, 2.276),
                    (1.01, 2.255),
                    (1.06, 2.16),
                ]),
                roof: sh(&[
                    (-0.62, 0.55),
                    (-0.40, 0.80),
                    (-0.25, 0.875),
                    (-0.05, 1.01),
                    (0.15, 1.12),
                    (0.32, 1.205),
                    (0.48, 1.24),
                    (0.65, 1.25),
                    (0.85, 1.238),
                    (1.05, 1.20),
                    (1.25, 1.135),
                    (1.45, 1.065),
                    (1.65, 1.005),
                    (1.85, 0.965),
                    (2.05, 0.90),
                ]),
                gh_w: sh(&[
                    (-0.6, 0.80),
                    (0.8, 0.80),
                    (1.1, 0.76),
                    (1.4, 0.67),
                    (1.7, 0.565),
                    (2.0, 0.46),
                ]),
                belt: sh(&[
                    (-0.6, 0.855),
                    (-0.2, 0.868),
                    (0.4, 0.885),
                    (1.0, 0.91),
                    (1.6, 0.94),
                    (2.1, 0.965),
                ]),
                crease: Table::of(&[
                    (-2.3, 0.62),
                    (-1.7, 0.68),
                    (-1.0, 0.70),
                    (-0.2, 0.705),
                    (0.6, 0.72),
                    (1.2, 0.76),
                    (1.8, 0.78),
                    (2.3, 0.78),
                ]),
                ..Self::blank(b, m, shift, blank)
            }
        };
        // The greenhouse starts flush with the door tops (the drawn widths only narrow it
        // toward the tail, leaving shelves over the rear haunches).
        let designed = s.gh_w.clone();
        let flush = |z: f32| designed.at(z).min(s.side_w(z, s.belt.at(z), 0.0).0 - 0.006);
        let gh = Table::from_fn(-2.0, 2.4, 2400, |z| {
            (flush(z), (flush(z + 1e-3) - flush(z - 1e-3)) / 2e-3)
        });
        s.gh_w = gh;
        let corner = |z: f32| s.corner(z).0;
        let cx = Table::from_fn(-2.0, 2.4, 1200, |z| (corner(z), 0.0));
        s.corner_x = cx;
        let (ws, bl, side) = s.windows();
        s.windshield = ws;
        s.backlight = bl;
        s.side = side;
        s
    }

    fn blank(b: BodyShape, m: Map, shift: f32, blank: impl Fn() -> Table) -> Self {
        let saloon = b.style == SALOON;
        let truck = b.style == PICKUP;
        let van = b.style == VAN;
        let dh = if saloon { 0.045 } else { 0.0 };
        let pane =
            || Pane::from_edges(vec![Vec2::ZERO; 2], vec![Vec2::ONE; 2], 0.0, Proj::Top, 0.0);
        let (zf, zr) = b.axles();
        let mut out = Self {
            b,
            m,
            saloon,
            truck,
            van,
            shift,
            hood: blank(),
            fender: blank(),
            plan: blank(),
            hmax: blank(),
            cup: blank(),
            clow: blank(),
            shoulder: blank(),
            floor: blank(),
            nose: blank(),
            tail: blank(),
            roof: blank(),
            gh_w: blank(),
            belt: blank(),
            crease: blank(),
            corner_x: blank(),
            windshield: pane(),
            backlight: pane(),
            side: pane(),
            open: Openings {
                headlight: lift(
                    &[
                        (0.38, 0.566),
                        (0.47, 0.604),
                        (0.62, 0.625),
                        (0.77, 0.628),
                        (0.862, 0.606),
                        (0.882, 0.565),
                        (0.80, 0.533),
                        (0.62, 0.522),
                        (0.47, 0.534),
                    ],
                    dh,
                ),
                grille: lift(
                    &[
                        (-0.37, 0.235),
                        (0.37, 0.235),
                        (0.43, 0.30),
                        (0.395, 0.425),
                        (0.31, 0.45),
                        (-0.31, 0.45),
                        (-0.395, 0.425),
                        (-0.43, 0.30),
                    ],
                    dh * 0.6,
                ),
                intake: lift(
                    &[
                        (0.575, 0.215),
                        (0.78, 0.195),
                        (0.83, 0.25),
                        (0.81, 0.33),
                        (0.67, 0.355),
                        (0.585, 0.325),
                    ],
                    dh * 0.6,
                ),
                tail: if saloon {
                    poly(&[
                        (0.0, 0.905),
                        (0.62, 0.903),
                        (0.80, 0.892),
                        (0.86, 0.905),
                        (0.866, 0.955),
                        (0.80, 0.962),
                        (0.62, 0.948),
                        (0.0, 0.95),
                    ])
                } else {
                    poly(&[
                        (0.0, 0.872),
                        (0.62, 0.870),
                        (0.80, 0.858),
                        (0.868, 0.872),
                        (0.875, 0.922),
                        (0.80, 0.93),
                        (0.62, 0.916),
                        (0.0, 0.918),
                    ])
                },
                vent: (!saloon).then(|| {
                    poly(&[
                        (-0.95, 0.465),
                        (-0.84, 0.465),
                        (-0.715, 0.635),
                        (-0.825, 0.635),
                    ])
                }),
                exhaust: (Vec2::new(0.50, 0.255), 0.052),
                projectors: ([0.56, 0.70], 0.578 + dh, 0.029),
            },
            za: [zf, zr],
            ay: b.axle_height(),
            ra: b.wheel_radius + 0.035,
            liner_x: b.hub_x() - 0.05,
            glass_floor: if saloon { 0.88 } else { 0.8 },
        };
        if truck {
            // A tall, upright face: a wide grille between slim lamps at the top corners, a
            // bumper intake below; vertical lamps up the bed's corners at the back.
            out.open = Openings {
                headlight: poly(&[
                    (0.565, 0.77),
                    (0.83, 0.765),
                    (0.905, 0.79),
                    (0.93, 0.86),
                    (0.915, 0.925),
                    (0.565, 0.932),
                ]),
                grille: poly(&[
                    (-0.50, 0.53),
                    (0.50, 0.53),
                    (0.535, 0.59),
                    (0.535, 0.925),
                    (-0.535, 0.925),
                    (-0.535, 0.59),
                ]),
                intake: poly(&[
                    (0.22, 0.31),
                    (0.56, 0.30),
                    (0.60, 0.36),
                    (0.58, 0.43),
                    (0.24, 0.43),
                ]),
                tail: poly(&[(0.80, 0.74), (0.95, 0.74), (0.95, 1.10), (0.80, 1.10)]),
                vent: None,
                exhaust: (Vec2::new(0.62, 0.275), 0.04),
                projectors: ([0.67, 0.80], 0.855, 0.042),
            };
            out.glass_floor = 1.12;
        }
        if van {
            // Lamps high on the front corners, a grille between, a bumper intake; tall
            // lamps up the rear pillars.
            out.open = Openings {
                headlight: poly(&[
                    (0.53, 0.665),
                    (0.80, 0.66),
                    (0.885, 0.69),
                    (0.905, 0.76),
                    (0.87, 0.82),
                    (0.53, 0.83),
                ]),
                grille: poly(&[
                    (-0.48, 0.52),
                    (0.48, 0.52),
                    (0.505, 0.57),
                    (0.505, 0.80),
                    (-0.505, 0.80),
                    (-0.505, 0.57),
                ]),
                intake: poly(&[
                    (0.20, 0.29),
                    (0.52, 0.285),
                    (0.56, 0.34),
                    (0.54, 0.41),
                    (0.22, 0.41),
                ]),
                tail: poly(&[(0.80, 0.46), (0.94, 0.46), (0.94, 0.98), (0.80, 0.98)]),
                vent: None,
                exhaust: (Vec2::new(0.60, 0.26), 0.036),
                projectors: ([0.64, 0.78], 0.745, 0.04),
            };
            out.glass_floor = 1.0;
        }
        out
    }

    // ------------------------------------------------------------------ the profiles

    /// Half-width of the lower body at reference `(z, h)` and its slopes along z and h;
    /// `lip` is the arch lip's bulge (reference m).
    fn side_w(&self, z: f32, h: f32, lip: f32) -> (f32, f32, f32) {
        let (wp, dwp) = self.plan.eval(z);
        let hm = self.hmax.at(z);
        let (c, dh) = if h > hm {
            let c = self.cup.at(z);
            (c * (h - hm) * (h - hm), 2.0 * c * (h - hm))
        } else {
            let c = self.clow.at(z);
            (c * (hm - h) * (hm - h), -2.0 * c * (hm - h))
        };
        // The character line: above it the side leans in harder, a crisp highlight along
        // the doors that rises over the rear haunch.
        let hk = self.crease.at(z);
        let k = 0.012;
        let e = h - hk;
        let soft = 0.5 * (e + (e * e + k * k).sqrt());
        let slope_k = if self.van {
            0.05
        } else if self.truck {
            0.08
        } else {
            0.22
        } * sstep(-2.2, -1.7, z);
        let (c, dh) = (
            c + slope_k * soft,
            dh + slope_k * 0.5 * (1.0 + e / (e * e + k * k).sqrt()),
        );
        // A sculpted scoop low on the doors, deepest just ahead of the rear wheel.
        let scoop = if self.truck || self.van {
            0.0
        } else if self.saloon {
            0.008
        } else {
            0.016
        } * sstep(-0.55, 0.55, z)
            * (1.0 - sstep(0.62, 0.86, z))
            * bump(0.40, 0.14, h);
        (wp - c - scoop + lip, dwp, -dh)
    }

    /// Height of the lower body's top at reference `(z, |x|)`.
    fn top_h(&self, z: f32, ax: f32) -> (f32, f32, f32) {
        let (tc, dtc) = self.hood.eval(z);
        let (f, df) = self.fender.eval(z);
        let wp = self.plan.at(z);
        let u = ax / wp;
        let t = ((u - 0.3) / 0.55).clamp(0.0, 1.0);
        let s = t * t * (3.0 - 2.0 * t);
        let ds = 6.0 * t * (1.0 - t) / 0.55 / wp;
        let crown = 0.018 * (1.0 - (u * u).min(1.0));
        (tc + f * s + crown, dtc + df * s, f * ds - 0.036 * u / wp)
    }

    /// The arch lip's bulge at a design point (reference m across).
    fn lip(&self, p: Vec3, h: f32) -> f32 {
        let mut lip = 0.0;
        for za in self.za {
            let rho = Vec2::new(p.z - za, p.y - self.ay).length();
            // Pickups wear a broad, square-shouldered flare round each arch.
            let (a, w) = if self.truck {
                (0.024, 0.07)
            } else {
                (0.011, 0.045)
            };
            lip += a * bump(self.ra + 0.04, w, rho) * sstep(0.12, 0.3, h);
        }
        lip * self.m.sx
    }

    /// The lower body (below the belt), reference distance.
    fn lower(&self, q: Vec3, lip: f32) -> f32 {
        let (ax, h, z) = (q.x, q.y, q.z);
        let (w, wz, wh) = self.side_w(z, h, lip);
        let d_side = (ax - w) / (1.0 + wz * wz + wh * wh).sqrt();
        let (t, tz, tx) = self.top_h(z, ax);
        let d_top = (h - t) / (1.0 + tz * tz + tx * tx).sqrt();
        let mut d = rmax(d_side, d_top, self.shoulder.at(z));
        // Nose and tail, rounded in plan view.
        let (pf, pr, rf, rr) = if self.van {
            (0.10, 0.03, 0.08, 0.05)
        } else if self.truck {
            (0.07, 0.025, 0.07, 0.04)
        } else {
            (0.16, 0.17, 0.11, 0.13)
        };
        let (zf, dzf) = self.nose.eval(h);
        let plan_f = pf * (ax / 0.92).powi(2);
        let d_front = (zf + plan_f - z) / (1.0 + dzf * dzf + (2.0 * pf * ax / 0.85).powi(2)).sqrt();
        d = rmax(d, d_front, rf);
        let (zr, dzr) = self.tail.eval(h);
        let plan_r = pr * (ax / 0.92).powi(2);
        let d_rear = (z - zr + plan_r) / (1.0 + dzr * dzr + (2.0 * pr * ax / 0.85).powi(2)).sqrt();
        d = rmax(d, d_rear, rr);
        let (b, db) = self.floor.eval(z);
        let d_bot = (b - h) / (1.0 + db * db).sqrt();
        d = rmax(d, d_bot, 0.04);
        if self.truck {
            // The bed: a tub inside walls 5 cm thick, floor at wheel-arch height, a gap
            // behind the cab.
            let (z_in0, z_in1) = (BED_Z0 + 0.06, 2.235);
            let tub = (ax - (self.plan.at(z) - 0.055))
                .max(BED_FLOOR - h)
                .max(z_in0 - z)
                .max(z - z_in1);
            d = rmax(d, -tub, 0.015);
            // The cab and the bed are separate bodies: a slot between them.
            let slot = (z - BED_Z0).abs() - 0.018;
            d = rmax(d, -slot.max(0.32 - h), 0.004);
        }
        d
    }

    /// The greenhouse (pillars, roof and the glass areas, solid), reference distance.
    fn greenhouse(&self, q: Vec3) -> f32 {
        let (ax, h, z) = (q.x, q.y, q.z);
        let (z0, z1) = if self.van {
            (-1.95, 2.40)
        } else if self.truck {
            (-0.95, BED_Z0 - 0.02)
        } else {
            (-0.95 + self.shift, 2.25 + self.shift)
        };
        if !(z0..=z1).contains(&z) || h < 0.6 {
            return 0.35_f32.max(z0 - z).max(z - z1).max(0.6 - h);
        }
        let hb = self.belt.at(z);
        let wb = self.gh_w.at(z);
        let dh = (h - hb).max(0.0);
        let (k1, k2) = self.tumblehome();
        let wg = wb - k1 * dh - k2 * dh * dh;
        let slope = k1 + 2.0 * k2 * dh;
        let d_side = (ax - wg) / (1.0 + slope * slope).sqrt();
        let (_, drc) = self.roof.eval(z);
        let r = self.roof_at(z, ax);
        let d_top = (h - r) / (1.0 + drc * drc + (0.18 * ax / 0.36).powi(2)).sqrt();
        let mut d = rmax(d_side, d_top, if self.truck { 0.035 } else { 0.05 });
        if self.truck {
            // The cab's back wall, upright.
            d = rmax(d, z - (BED_Z0 - 0.035), 0.03);
        }
        if self.van {
            // The upright tail, round the corners.
            let plan_r = 0.03 * (ax / 0.92).powi(2);
            d = rmax(d, z - 2.30 + plan_r, 0.05);
        }
        d.max(hb - 0.14 - h)
    }

    /// The greenhouse sides' lean in: linear and quadratic in the height over the belt.
    fn tumblehome(&self) -> (f32, f32) {
        if self.van {
            (0.05, 0.05)
        } else if self.truck {
            (0.13, 0.12)
        } else if self.saloon {
            (0.24, 0.3)
        } else {
            (0.30, 0.35)
        }
    }

    fn gh_side(&self, z: f32, h: f32) -> f32 {
        let dh = (h - self.belt.at(z)).max(0.0);
        let (k1, k2) = self.tumblehome();
        self.gh_w.at(z) - k1 * dh - k2 * dh * dh
    }

    fn roof_at(&self, z: f32, ax: f32) -> f32 {
        if self.truck || self.van {
            self.roof.at(z) - 0.03 * (ax / 0.8).powi(2)
        } else {
            self.roof.at(z) - 0.055 * (ax / 0.6).powi(2)
        }
    }

    /// Where the greenhouse top meets its side at reference `z`: (|x|, h).
    fn corner(&self, z: f32) -> (f32, f32) {
        let mut x = self.gh_w.at(z) - 0.1;
        for _ in 0..8 {
            x = self.gh_side(z, self.roof_at(z, x));
        }
        (x, self.roof_at(z, x))
    }

    /// The glass outlines: windshield and backlight in plan view (x, z), the side glass in
    /// side view (z, h).
    fn windows(&self) -> (Pane, Pane, Pane) {
        let n = 40;
        let s = self.shift;
        let pane = |a: f32, b: f32, bends: (f32, f32), inset: f32, frit: f32| {
            let mut lo = Vec::new();
            let mut hi = Vec::new();
            for i in 0..=n {
                let t = i as f32 / n as f32 * 2.0 - 1.0;
                let edge = |z: f32, bend: f32| {
                    let xm = self.corner(z).0 - inset;
                    let x = t * xm;
                    Vec2::new(x, z + bend * (x / 0.62).powi(2))
                };
                lo.push(edge(a, bends.0));
                hi.push(edge(b, bends.1));
            }
            Pane::from_edges(lo, hi, frit, Proj::Top, 0.0)
        };
        let (ws, bl) = if self.van {
            (
                pane(-1.71, -1.08, (0.03, 0.02), 0.07, 0.045),
                // Unused: the van's rear windows are upright (see `glass`).
                pane(0.0, 0.1, (0.0, 0.0), 0.1, 0.0),
            )
        } else if self.truck {
            (
                pane(-0.60, -0.10, (0.03, 0.012), 0.07, 0.04),
                // Unused: the pickup's back window is upright (see `glass`).
                pane(0.0, 0.1, (0.0, 0.0), 0.1, 0.0),
            )
        } else if self.saloon {
            (
                pane(-0.585 + s, 0.07 + s, (0.07, 0.035), 0.085, 0.05),
                pane(1.10 + s, 1.80 + s, (0.05, -0.08), 0.095, 0.045),
            )
        } else {
            (
                pane(-0.215 + s, 0.285 + s, (0.07, 0.035), 0.085, 0.05),
                pane(1.0 + s, 1.77 + s, (0.05, -0.10), 0.095, 0.045),
            )
        };
        let saloon = self.saloon;
        let top = |z: f32| {
            let (_, hc) = self.corner(z - 0.075);
            let tip = if self.van {
                self.belt.at(z) + (-0.80 - z) * 12.0
            } else if self.truck {
                self.belt.at(z) + (BED_Z0 - 0.11 - z) * 12.0
            } else if saloon {
                self.belt.at(z) + (1.47 + s - z) * 2.1
            } else {
                0.975 + (1.50 + s - z) * 1.25
            };
            (hc - 0.045).min(tip)
        };
        let bot = |z: f32| self.belt.at(z) + 0.012;
        let mut zs = if self.van { -1.9 } else { -0.9 + s };
        while top(zs) < bot(zs) + 0.004 {
            zs += 0.002;
        }
        let mut ze = 1.9 + s;
        while top(ze) < bot(ze) + 0.004 {
            ze -= 0.002;
        }
        let mut lo = Vec::new();
        let mut hi = Vec::new();
        for i in 0..=n * 2 {
            let z = zs + (ze - zs) * i as f32 / (n * 2) as f32;
            lo.push(Vec2::new(z, bot(z)));
            hi.push(Vec2::new(z, top(z).max(bot(z))));
        }
        (ws, bl, Pane::from_edges(lo, hi, 0.032, Proj::Side, 0.0))
    }

    /// The B pillar's reference z on saloons.
    fn b_pillar(&self) -> Option<f32> {
        if self.truck {
            Some(0.12)
        } else {
            self.saloon.then_some(0.36 + self.shift)
        }
    }

    // ------------------------------------------------------------------ the shell

    /// The plain shell (no openings) at a design point.
    fn plain(&self, p: Vec3) -> f32 {
        let (q, k) = self.m.refp(p);
        let lip = self.lip(p, q.y);
        let mut d = rmin(self.lower(q, lip), self.greenhouse(q), 0.018) / k;
        // Wheel wells, with the inner wall left standing.
        for za in self.za {
            let rho = Vec2::new(p.z - za, p.y - self.ay).length();
            let well = (rho - self.ra).max(self.liner_x - p.x.abs());
            d = rmax(d, -well, 0.012);
        }
        d
    }

    fn in_well(&self, p: Vec3, slack: f32) -> bool {
        self.za.iter().any(|&za| {
            Vec2::new(p.z - za, p.y - self.ay).length() < self.ra + slack
                && p.x.abs() > self.liner_x - 0.02
        })
    }

    /// The opening nearest a design point whose outline (grown by `margin`) holds it.
    fn opening(&self, p: Vec3, margin: f32) -> Option<Opening> {
        let (q, _) = self.m.refp(p);
        let fx = Vec2::new(q.x, q.y);
        let mut best: Option<(f32, Opening)> = None;
        let mut consider = |d: f32, f: Opening| {
            if d < margin && best.is_none_or(|(b, _)| d < b) {
                best = Some((d, f));
            }
        };
        let o = &self.open;
        if q.z < -1.5 {
            consider(sd_polygon(fx, &o.headlight) - 0.012, Opening::Headlight);
            consider(
                sd_polygon(Vec2::new(p.x.signum() * q.x, q.y), &o.grille) - 0.03,
                Opening::Grille,
            );
            consider(sd_polygon(fx, &o.intake) - 0.02, Opening::Intake);
        }
        if q.z > 1.7 {
            consider(
                (fx - o.exhaust.0).length() - o.exhaust.1 - 0.02,
                Opening::Exhaust,
            );
            consider(self.tail_outline(q) - 0.01, Opening::Tail);
        }
        if let Some(v) = &o.vent
            && q.x > 0.6
        {
            consider(sd_polygon(Vec2::new(q.z, q.y), v) - 0.015, Opening::Vent);
        }
        best.map(|(_, f)| f)
    }

    /// The shell with every opening carved as a pocket.
    pub fn shell(&self, p: Vec3) -> f32 {
        let plain = self.plain(p);
        if plain > 0.05 || self.opening(p, LIP).is_none() {
            return plain;
        }
        let o = &self.open;
        let (q0, _) = self.m.refp(p);
        let mut d = plain;
        let pocket = |d: f32, outline: f32, depth: f32, r: f32| {
            let region = outline.max(-(plain + depth));
            rmax(d, -region, r)
        };
        if q0.z < -1.55 || q0.z > 1.75 {
            // The outlines are read on the skin under `p`, so the pocket walls stand square
            // to the raked panels round them.
            let skin = |x: Vec3| self.plain(x);
            let at = if plain > -0.15 && !self.in_well(p, 0.1) {
                on_surface(&skin, p, plain)
            } else {
                p
            };
            let (q, _) = self.m.refp(at);
            let fx = Vec2::new(q.x, q.y);
            if q0.z < -1.55 {
                let front = Vec2::new(at.x.signum() * q.x, q.y);
                d = pocket(d, sd_polygon(fx, &o.headlight) - 0.004, 0.05, 0.008);
                d = pocket(d, sd_polygon(front, &o.grille) - 0.025, 0.09, 0.014);
                d = pocket(d, sd_polygon(fx, &o.intake) - 0.015, 0.07, 0.012);
            } else {
                d = pocket(d, (fx - o.exhaust.0).length() - o.exhaust.1, 0.25, 0.006);
                d = pocket(d, self.tail_outline(q) + 0.002, 0.012, 0.004);
            }
        }
        if let Some(v) = &o.vent
            && q0.x > 0.6
            && (-1.05..-0.6).contains(&q0.z)
            && (0.4..0.7).contains(&q0.y)
        {
            d = pocket(d, sd_polygon(Vec2::new(q0.z, q0.y), v) - 0.012, 0.03, 0.008);
        }
        d
    }

    // ------------------------------------------------------------------ surface fields

    /// The glass fields at a design point (reference units): (side, windshield, backlight),
    /// each negative inside its outline.
    fn glass(&self, p: Vec3) -> (f32, f32, f32) {
        let (q, _) = self.m.refp(p);
        let (ax, h, z) = (q.x, q.y, q.z);
        if h < self.glass_floor - 0.1 {
            return (1.0, 1.0, 1.0);
        }
        let low = self.glass_floor - h;
        let mut side = self
            .side
            .sd(Vec2::new(z, h))
            .max(self.corner_x.at(z) - 0.03 - ax)
            .max(low);
        if let Some(zb) = self.b_pillar() {
            side = side.max(0.035 - (z - zb).abs());
        }
        let x = p.x.signum() * ax;
        let ws = self.windshield.sd(Vec2::new(x, z)).max(low);
        let bl = if self.van {
            // Two upright windows in the rear doors.
            let e = Vec2::new(ax - 0.40, h - 1.52).abs() - Vec2::new(0.31, 0.22);
            let r = e.max(Vec2::ZERO).length() + e.x.max(e.y).min(0.0) - 0.03;
            r.max(2.15 - z)
        } else if self.truck {
            // The upright back window, in rear view.
            let e = Vec2::new(ax, h - 1.48).abs() - Vec2::new(0.52, 0.16);
            let r = e.max(Vec2::ZERO).length() + e.x.max(e.y).min(0.0);
            r.max(BED_Z0 - 0.2 - z).max(z - BED_Z0)
        } else {
            self.backlight.sd(Vec2::new(x, z)).max(low)
        };
        (side, ws, bl)
    }

    /// Negative over clear glass.
    fn clear(&self, p: Vec3) -> f32 {
        let (s, w, b) = self.glass(p);
        (s + 0.006).min(w + 0.045).min(b + 0.04)
    }

    /// Negative over the glass with its black frit band and seals.
    fn framed(&self, p: Vec3) -> f32 {
        let (s, w, b) = self.glass(p);
        (s - 0.012).min(w).min(b)
    }

    /// Front view signed distance to the headlamp outline (reference), 1 off the nose.
    fn head(&self, p: Vec3) -> f32 {
        let (q, _) = self.m.refp(p);
        if q.z > -1.5 {
            return 1.0;
        }
        sd_polygon(Vec2::new(q.x, q.y), &self.open.headlight)
    }

    fn tail_lamp(&self, p: Vec3) -> f32 {
        let (q, _) = self.m.refp(p);
        if q.z < 1.7 {
            return 1.0;
        }
        self.tail_outline(q)
    }

    /// The tail-lamp bar at a reference point: the rear-view band, carried round the
    /// corners onto the flanks (where it ends square across the side, not along it, so
    /// no outline edge runs at a grazing angle to the skin).
    fn tail_outline(&self, q: Vec3) -> f32 {
        if self.van {
            return sd_polygon(Vec2::new(q.x.min(0.9), q.y), &self.open.tail).max(2.18 - q.z);
        }
        if self.truck {
            // Up the bed's corners, round onto the flanks.
            return sd_polygon(Vec2::new(q.x.min(0.9), q.y), &self.open.tail).max(2.16 - q.z);
        }
        sd_polygon(Vec2::new(q.x.clamp(0.1, 0.80), q.y), &self.open.tail).max(2.03 - q.z)
    }

    /// Negative over the dark openings: grille, intakes, vent, exhausts.
    fn dark(&self, p: Vec3) -> f32 {
        let (q, _) = self.m.refp(p);
        let o = &self.open;
        let fx = Vec2::new(q.x, q.y);
        let mut d = 1.0f32;
        if q.z < -1.5 {
            d = d
                .min(sd_polygon(Vec2::new(p.x.signum() * q.x, q.y), &o.grille) - 0.022)
                .min(sd_polygon(fx, &o.intake) - 0.012);
        }
        if q.z > 1.7 {
            d = d.min((fx - o.exhaust.0).length() - o.exhaust.1 - 0.004);
        }
        if let Some(v) = &o.vent
            && q.x > 0.6
        {
            d = d.min(sd_polygon(Vec2::new(q.z, q.y), v) - 0.01);
        }
        d
    }

    /// Negative over the lower trim: splitter, side skirts and the rear diffuser.
    fn lower_trim(&self, p: Vec3) -> f32 {
        let (q, _) = self.m.refp(p);
        if self.van {
            let line =
                0.25 + 0.23 * (1.0 - sstep(-2.14, -2.04, q.z)) + 0.13 * sstep(2.12, 2.20, q.z);
            return q.y - line;
        }
        if self.truck {
            // Black bumpers front and back, a rocker strip between.
            let line =
                0.27 + 0.21 * (1.0 - sstep(-2.12, -2.02, q.z)) + 0.14 * sstep(2.10, 2.18, q.z);
            return q.y - line;
        }
        let line = if q.z < 0.0 {
            0.17 + 0.02 * sstep(-2.05, -1.80, q.z)
        } else {
            0.19 + 0.145 * sstep(1.70, 1.95, q.z)
        };
        q.y - line
    }

    /// The doors' shut lines (reference z), front edge first.
    fn door_lines(&self) -> Vec<f32> {
        let s = self.shift;
        let front = self.m.z(self.za[0] + self.ra + 0.16).0;
        let behind = self.m.z(self.za[1] - self.ra - 0.08).0;
        if self.van {
            // The front door from the windscreen pillar, the sliding door behind it.
            vec![-1.58, -0.72, 0.52]
        } else if self.truck {
            vec![front, 0.14, BED_Z0 - 0.09]
        } else if self.saloon {
            let zb = self.b_pillar().unwrap_or(0.36);
            vec![front, zb + 0.02, (1.0 + s).min(behind)]
        } else {
            vec![front, (0.58 + s).min(behind)]
        }
    }

    /// Signed offset from the nearest panel shut line (doors, bonnet, boot lid, fuel flap),
    /// reference metres; 1 where no line runs. The line is the band |g| < GAP, cut at both
    /// edges since it is narrower than the mesh's cells.
    fn seam_g(&self, p: Vec3) -> f32 {
        let (q, _) = self.m.refp(p);
        let (ax, h, z) = (q.x, q.y, q.z);
        let s = self.shift;
        let mut best = 1.0f32;
        let mut take = |g: f32, mask: f32| {
            if mask < 0.0 && g.abs() < best.abs() {
                best = g;
            }
        };
        let on_side = self.plan.at(z) * 0.72 - ax;
        let belt = self.belt.at(z);
        // A van's doors run up its panel sides to the roof.
        let top = if self.van { 1.80 } else { belt + 0.02 };
        for zl in self.door_lines() {
            let mask = (0.2 - h).max(h - top).max(on_side);
            take(z - zl, mask);
        }
        // The bonnet: a lid between the wings from the nose's top edge to the cowl.
        let (cowl, nose_top) = if self.van {
            (-1.66, 0.82)
        } else if self.truck {
            (-0.56, 0.945)
        } else if self.saloon {
            (-0.70 + s, 0.70)
        } else {
            (-0.33 + s, 0.648)
        };
        let lid_x = if self.truck || self.van { 0.86 } else { 0.74 };
        take((ax - lid_x).max(z - cowl).max(nose_top - h), -1.0);
        // The boot lid, down the tail to below the lamps.
        let (deck, low) = if self.van {
            // The rear doors, split down the middle.
            take(ax, (2.2 - z).max(0.42 - h).max(h - 1.84));
            (2.2, 0.42)
        } else if self.truck {
            // The tailgate.
            (2.12, 0.46)
        } else if self.saloon {
            (1.86 + s, 0.875)
        } else {
            (1.83 + s, 0.84)
        };
        let gate_x = if self.van {
            0.86
        } else if self.truck {
            0.78
        } else {
            0.70
        };
        take((ax - gate_x).max(deck - z).max(low - h), -1.0);
        // The fuel flap on the right rear wing.
        let (zf, hf) = if self.van {
            (1.15, 0.86)
        } else if self.truck {
            (1.55, 0.98)
        } else if self.saloon {
            (1.28 + s * 0.5, 0.86)
        } else {
            (1.12 + s * 0.5, 0.80)
        };
        let e = Vec2::new(z - zf, h - hf).abs() - Vec2::splat(0.055);
        let sq = e.max(Vec2::ZERO).length() + e.x.max(e.y).min(0.0) - 0.018;
        take(sq, (-p.x).max(on_side));
        best
    }

    /// x of the shell's outer surface at design (y, z), by bisection outward.
    fn surface_x(&self, y: f32, z: f32) -> f32 {
        let (mut lo, mut hi) = (0.0f32, self.b.width * 0.5 + 0.2);
        for _ in 0..30 {
            let m = (lo + hi) * 0.5;
            if self.shell(Vec3::new(m, y, z)) < 0.0 {
                lo = m;
            } else {
                hi = m;
            }
        }
        lo
    }

    /// z of the shell's surface at design (x, y), searched from the nose (or the tail).
    fn surface_z(&self, x: f32, y: f32, front: bool) -> f32 {
        let l = self.b.length * 0.5 + 0.2;
        let (mut inside, mut outside) = if front { (0.0, -l) } else { (0.0, l) };
        for _ in 0..34 {
            let m = (inside + outside) * 0.5;
            if self.shell(Vec3::new(x, y, m)) < 0.0 {
                inside = m;
            } else {
                outside = m;
            }
        }
        inside
    }

    /// The cabin's inner skin: the shell `t` in, inside a box from the cowl to the rear
    /// bulkhead and above the floor (negative inside the cabin).
    fn cavity(&self, p: Vec3, box_: &CabinBox) -> f32 {
        let walls = (box_.z0 - p.z).max(p.z - box_.z1).max(box_.y0 - p.y);
        (self.plain(p) + box_.t).max(walls)
    }

    fn cabin_box(&self) -> CabinBox {
        let s = self.shift;
        let (z0, z1) = if self.van {
            (-1.66, -0.45)
        } else if self.truck {
            (-0.55, BED_Z0 - 0.06)
        } else if self.saloon {
            (-0.55 + s, 1.62 + s)
        } else {
            (-0.18 + s, 1.32 + s)
        };
        CabinBox {
            z0: self.m.z_back(z0),
            z1: self.m.z_back(z1),
            y0: self.m.y_back(if self.van {
                0.48
            } else if self.truck {
                0.58
            } else {
                0.25
            }),
            t: 0.035,
        }
    }
}

struct CabinBox {
    z0: f32,
    z1: f32,
    y0: f32,
    t: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opening {
    Headlight,
    Grille,
    Intake,
    Tail,
    Exhaust,
    Vent,
}

// ---------------------------------------------------------------------- small meshes

/// A flat quad with outward normal `n` (counter-clockwise seen from outside).
fn push_quad(m: &mut Mesh, c: [Vec3; 4], n: Vec3) {
    let base = m.vertices.len() as u32;
    for (i, p) in c.iter().enumerate() {
        let uv = Vec2::new((i == 1 || i == 2) as u8 as f32, (i >= 2) as u8 as f32);
        m.vertices.push(Vertex::new(*p, n, uv));
    }
    let cross = (c[1] - c[0]).cross(c[2] - c[0]);
    if cross.dot(n) >= 0.0 {
        m.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    } else {
        m.indices
            .extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// A honeycomb mesh: hexagonal cells of circumradius `a`, `bar` wide and `depth` deep,
/// over the points where `inside(x, y)` holds, the front face at `front(x, y)` (z),
/// facing `dir` (−1 forward, +1 rearward).
fn honeycomb(
    inside: impl Fn(f32, f32) -> bool,
    front: impl Fn(f32, f32) -> f32,
    (x0, x1, y0, y1): (f32, f32, f32, f32),
    a: f32,
    bar: f32,
    depth: f32,
    dir: f32,
) -> Mesh {
    let mut m = Mesh::default();
    let dx = 1.5 * a;
    let dy = 3f32.sqrt() * a;
    let cols = ((x1 - x0) / dx).ceil() as i32 + 1;
    let rows = ((y1 - y0) / dy).ceil() as i32 + 1;
    let n = Vec3::new(0.0, 0.0, dir);
    for i in 0..cols {
        for j in 0..rows {
            let cx = x0 + i as f32 * dx;
            let cy = y0 + (j as f32 + if i % 2 == 1 { 0.5 } else { 0.0 }) * dy;
            // Three edges per cell (the others belong to the neighbours).
            for e in 0..3 {
                let a0 = PI / 3.0 * e as f32;
                let a1 = a0 + PI / 3.0;
                let p0 = Vec2::new(cx + a * a0.cos(), cy + a * a0.sin());
                let p1 = Vec2::new(cx + a * a1.cos(), cy + a * a1.sin());
                let mid = (p0 + p1) * 0.5;
                if !inside(mid.x, mid.y) {
                    continue;
                }
                let along = (p1 - p0).normalize();
                let across = Vec2::new(-along.y, along.x) * (bar * 0.5);
                let z = front(mid.x, mid.y);
                let corner = |p: Vec2, s: f32, zz: f32| {
                    Vec3::new(p.x + across.x * s, p.y + across.y * s, zz)
                };
                let zb = z - dir * depth;
                push_quad(
                    &mut m,
                    [
                        corner(p0, -1.0, z),
                        corner(p1, -1.0, z),
                        corner(p1, 1.0, z),
                        corner(p0, 1.0, z),
                    ],
                    n,
                );
                for s in [-1.0f32, 1.0] {
                    let side = Vec3::new(across.x * s, across.y * s, 0.0).normalize();
                    push_quad(
                        &mut m,
                        [
                            corner(p0, s, z),
                            corner(p1, s, z),
                            corner(p1, s, zb),
                            corner(p0, s, zb),
                        ],
                        side,
                    );
                }
            }
        }
    }
    m
}

/// A ring (torus) about `axis` through `c`: radius `r`, tube radius `t`.
fn ring(c: Vec3, axis: Vec3, r: f32, t: f32) -> Mesh {
    let q = Quat::from_rotation_arc(Vec3::Z, axis.normalize());
    let path: Vec<Vec3> = (0..=40)
        .map(|i| {
            let a = TAU * i as f32 / 40.0;
            c + q * Vec3::new(r * a.cos(), r * a.sin(), 0.0)
        })
        .collect();
    pipe(&path, t, 10)
}

// ---------------------------------------------------------------------- drawing

/// Draw a sculpted coupé or saloon body (part local: ground at y = 0, nose toward −Z).
pub fn draw(d: &mut Drawn, p: &Params, paint: Paint) {
    let body = Sculpt::new(p);
    let b = body.b;
    let shell = |q: Vec3| body.shell(q);
    let cell = (b.length / 200.0).clamp(0.016, 0.045);
    let min = Vec3::new(
        -b.width * 0.5 - 0.15,
        b.clearance - 0.1,
        -b.length * 0.5 - 0.12,
    );
    let max = Vec3::new(
        b.width * 0.5 + 0.15,
        b.clearance + b.height + 0.12,
        b.length * 0.5 + 0.12,
    );
    let raw = surface_nets(&shell, min, max, cell, true, 1.6);
    let raw = mesher::refine(&raw, &shell, 1, 20.0, 0.0005);
    let clear = |q: Vec3| body.clear(q);
    let framed = |q: Vec3| body.framed(q);
    let head = |q: Vec3| body.head(q) - 0.004;
    let drl_out = |q: Vec3| body.head(q) + 0.007;
    let drl_in = |q: Vec3| body.head(q) + 0.017;
    let tail = |q: Vec3| body.tail_lamp(q) + 0.002;
    let tail_lit = |q: Vec3| body.tail_lamp(q) + 0.009;
    let dark = |q: Vec3| body.dark(q);
    let trim = |q: Vec3| body.lower_trim(q);
    let seam_out = |q: Vec3| body.seam_g(q) - GAP;
    let seam_in = |q: Vec3| body.seam_g(q) + GAP;
    let fields: [&(dyn Fn(Vec3) -> f32 + Sync); 11] = [
        &clear, &framed, &head, &drl_out, &drl_in, &tail, &tail_lit, &dark, &trim, &seam_out,
        &seam_in,
    ];
    let raw = mesher::decimate(&raw, 0.001, 9.0, 0.3, true, |q| {
        if fields.iter().any(|f| f(q).abs() < 0.015) {
            0.0
        } else {
            1.0
        }
    });
    let cm = mesher::cut(&raw, &fields);
    let inside = |k: usize, t: [u32; 3]| cm.side(k, t) < 0.0;
    let meshes = split(
        &cm.raw,
        9,
        |c, n, t| {
            let well = body.in_well(c, 0.012) && c.x.abs() < body.liner_x + 0.06;
            // Side glass never faces up; the windshield and backlight may lie nearly flat
            // where they meet the roof.
            let (_, ws, bl) = body.glass(c);
            let glazed = !well && (n.y < 0.95 || ws.min(bl) < 0.0);
            let mesh = if inside(0, t) && glazed {
                1 // clear glass
            } else if inside(1, t) && glazed {
                2 // frit band and seals
            } else if inside(2, t) && c.z < 0.0 {
                if inside(3, t) && !inside(4, t) {
                    3 // running-light strip
                } else {
                    6 // dark chrome reflector
                }
            } else if inside(5, t) && c.z > 0.0 {
                if inside(6, t) { 4 } else { 7 } // lit strip, smoked lens
            } else if inside(7, t)
                || inside(8, t)
                || well
                || (inside(9, t) && !inside(10, t) && body.seam_g(c).abs() < GAP)
            {
                5 // openings, lower trim, wheel-well liners, shut lines
            } else {
                0
            };
            Some(Assign { mesh, mode: 0 })
        },
        |_, _, q, n| vtx(q, n, Vec2::new(q.z, q.y), field_ao(&shell, q, n, 0.12)),
    );
    let mats = [
        Mat::Gloss(paint.own),
        Mat::CarGlass,
        // The frit band and seals: black ceramic, glossy.
        FRIT,
        Mat::Lamp,
        Mat::TailLamp,
        Mat::Trim,
        Mat::LampLens,
        Mat::TailLens,
        Mat::Trim,
    ];
    for (mat, mesh) in mats.into_iter().zip(meshes) {
        add(d, mat, mesh);
    }
    draw_cabin(d, &body, cell);
    draw_details(d, &body, paint);
}

/// The cabin seen through the glass: the inner skin, seats, dashboard, wheel, console.
fn draw_cabin(d: &mut Drawn, body: &Sculpt, cell: f32) {
    let b = body.b;
    let m = body.m;
    let cb = body.cabin_box();
    let cavity = |q: Vec3| body.cavity(q, &cb);
    let min = Vec3::new(-b.width * 0.5, cb.y0 - 0.05, cb.z0 - 0.05);
    let max = Vec3::new(b.width * 0.5, b.clearance + b.height + 0.05, cb.z1 + 0.05);
    let mut raw = surface_nets(&cavity, min, max, cell * 1.3, true, 1.6);
    mesher::flip(&mut raw);
    let skin = |q: Vec3| body.plain(q);
    let belt_y = |z: f32| m.y_back(body.belt.at(m.z(z).0));
    // Behind the glass the inner skin would hide the cabin, so it is cut away there, along
    // the glass outline pushed out onto the skin with a margin. Cut exactly: dropping whole
    // triangles left a saw-toothed headliner edge showing through the windshield.
    let hole = |c: Vec3| {
        let near = (body.plain(c) + cb.t).abs() - cell * 1.6;
        if near > 0.0 {
            return near;
        }
        let g = gradient(&skin, c, 0.004).normalize_or_zero();
        (body.framed(c + g * cb.t) - cell * 0.6).max(near)
    };
    let cm = mesher::cut(&raw, &[&hole]);
    let raw = cm.raw.clone();
    let meshes = split(
        &raw,
        2,
        |c, _, t| {
            if cm.side(0, t) < 0.0 {
                return None;
            }
            let mesh = if c.y > belt_y(c.z) + 0.05 { 1 } else { 0 };
            Some(Assign { mesh, mode: 0 })
        },
        |_, _, q, n| vtx(q, n, Vec2::new(q.z, q.y), 0.8),
    );
    let mut it = meshes.into_iter();
    add(d, Mat::Satin(0x1d1d20), it.next().unwrap_or_default());
    add(d, Mat::Satin(0x77736c), it.next().unwrap_or_default());

    // Seats: bolstered cushions and backrests leaning back, headrests.
    let s = body.shift;
    let floor = cb.y0;
    let leather = Mat::Satin(0x26221f);
    let rows: Vec<(f32, f32, bool)> = if body.van {
        vec![(-1.02, 0.40, true)]
    } else if body.truck {
        vec![(-0.06, 0.42, true), (0.66, 0.42, false)]
    } else if body.saloon {
        vec![(0.30 + s, 0.37, true), (1.22 + s, 0.38, false)]
    } else {
        vec![(0.50 + s, 0.37, true)]
    };
    let lean = Quat::from_rotation_x(-0.32);
    for (zr, xr, front) in rows {
        let z = m.z_back(zr);
        let xs: Vec<f32> = if front {
            vec![-xr / m.sx, xr / m.sx]
        } else {
            vec![-xr / m.sx, 0.0, xr / m.sx]
        };
        for x in xs {
            let w = if front { 0.24 } else { 0.21 };
            let seat_y = floor + 0.14;
            add(
                d,
                leather,
                rbox(Vec3::new(x, seat_y, z), Vec3::new(w, 0.06, 0.25), 0.05),
            );
            let back_c = Vec3::new(x, seat_y + 0.33, z + 0.3);
            add(
                d,
                leather,
                rbox_rot(back_c, Vec3::new(w, 0.3, 0.06), 0.05, lean),
            );
            if front {
                for sx in [-1.0f32, 1.0] {
                    add(
                        d,
                        leather,
                        rbox_rot(
                            back_c + Vec3::new(sx * (w - 0.02), -0.03, -0.04),
                            Vec3::new(0.035, 0.24, 0.08),
                            0.03,
                            lean,
                        ),
                    );
                }
            }
            add(
                d,
                leather,
                rbox_rot(
                    back_c + lean * Vec3::new(0.0, 0.4, 0.0),
                    Vec3::new(0.12, 0.08, 0.05),
                    0.04,
                    lean,
                ),
            );
        }
    }

    // Dashboard under the windshield, the instrument binnacle and the steering wheel.
    let z_dash = if body.van {
        m.z_back(-1.50)
    } else if body.truck {
        m.z_back(-0.50)
    } else {
        m.z_back(if body.saloon { -0.38 } else { -0.02 } + s)
    };
    let y_dash = m.y_back(body.belt.at(m.z(z_dash).0)) - 0.04;
    let inner_w = body.surface_x(y_dash, z_dash) - 0.08;
    add(
        d,
        Mat::Satin(0x18181a),
        rbox(
            Vec3::new(0.0, y_dash - 0.05, z_dash),
            Vec3::new(inner_w, 0.12, 0.2),
            0.06,
        ),
    );
    let drv = -0.37 / m.sx;
    let wheel_c = Vec3::new(drv, y_dash + 0.02, z_dash + 0.34);
    let axis = Vec3::new(0.0, 0.42, -1.0).normalize();
    add(d, Mat::Trim, ring(wheel_c, axis, 0.18, 0.016));
    add(
        d,
        Mat::Trim,
        rod(wheel_c - axis * 0.02, wheel_c - axis * 0.28, 0.03, 12),
    );
    for a in [0.0f32, PI, 1.5 * PI] {
        let q = Quat::from_rotation_arc(Vec3::Z, axis);
        let tip = wheel_c + q * Vec3::new(0.17 * a.cos(), 0.17 * a.sin(), 0.0);
        add(d, Mat::Satin(0x3a3a3e), rod(wheel_c, tip, 0.012, 8));
    }
    add(
        d,
        Mat::Satin(0x101012),
        rbox(
            Vec3::new(drv, y_dash + 0.09, z_dash + 0.05),
            Vec3::new(0.16, 0.05, 0.08),
            0.04,
        ),
    );
    // Centre console between the front seats.
    let z_seat = if body.van {
        m.z_back(-1.02)
    } else if body.truck {
        m.z_back(-0.06)
    } else {
        m.z_back(if body.saloon { 0.30 } else { 0.50 } + s)
    };
    add(
        d,
        Mat::Satin(0x18181a),
        rbox(
            Vec3::new(0.0, floor + 0.12, (z_dash + z_seat) * 0.5 + 0.1),
            Vec3::new(0.09, 0.1, (z_seat - z_dash) * 0.5 + 0.1),
            0.04,
        ),
    );
}

/// Projectors, honeycomb grilles, handles, mirrors, plates, exhaust tips, diffuser fins.
fn draw_details(d: &mut Drawn, body: &Sculpt, paint: Paint) {
    let b = body.b;
    let m = body.m;
    let o = &body.open;
    // Projector lamps sitting in the headlamp pockets.
    let (pxs, ph, pr) = o.projectors;
    for sx in [-1.0f32, 1.0] {
        for &px in &pxs {
            let c = m.back(sx * px, ph, -2.0);
            let z = body.surface_z(c.x, c.y, true);
            let at = Vec3::new(c.x, c.y, z);
            add(
                d,
                Mat::Chrome,
                rod(at + Vec3::Z * 0.004, at - Vec3::Z * 0.02, pr + 0.008, 24),
            );
            add(
                d,
                Mat::Lamp,
                rod(at - Vec3::Z * 0.02, at - Vec3::Z * 0.026, pr, 24),
            );
        }
    }
    // Honeycomb in the grille and corner intakes, set back in their pockets.
    let to_ref = |x: f32, y: f32| Vec2::new(x.abs() * m.sx, m.h(y));
    let span = |pts: &[Vec2]| {
        pts.iter()
            .fold((f32::MAX, f32::MIN, f32::MAX, f32::MIN), |a, p| {
                (a.0.min(p.x), a.1.max(p.x), a.2.min(p.y), a.3.max(p.y))
            })
    };
    let front_at = |x: f32, y: f32, set: f32| body.surface_z(x, y, true) + set;
    let (gx0, gx1, gy0, gy1) = span(&o.grille);
    let grille = honeycomb(
        |x, y| {
            let q = to_ref(x, y);
            sd_polygon(Vec2::new(x.signum() * q.x, q.y), &o.grille) < -0.03
        },
        |x, y| front_at(x, y, 0.045),
        (gx0 / m.sx, gx1 / m.sx, m.y_back(gy0), m.y_back(gy1)),
        0.017,
        0.004,
        0.02,
        -1.0,
    );
    add(d, Mat::Satin(0x0c0c0d), grille);
    for sx in [-1.0f32, 1.0] {
        let (ix0, ix1, iy0, iy1) = span(&o.intake);
        let (lo, hi) = if sx > 0.0 { (ix0, ix1) } else { (-ix1, -ix0) };
        let comb = honeycomb(
            |x, y| x * sx > 0.0 && sd_polygon(to_ref(x, y), &o.intake) < -0.018,
            |x, y| front_at(x, y, 0.035),
            (lo / m.sx, hi / m.sx, m.y_back(iy0), m.y_back(iy1)),
            0.015,
            0.004,
            0.02,
            -1.0,
        );
        add(d, Mat::Satin(0x0c0c0d), comb);
    }
    // Flush door handles just ahead of each door's rear edge.
    let lines = body.door_lines();
    for w in lines.windows(2) {
        let zr = w[1] - 0.16;
        let hr = body.belt.at(zr) - 0.075;
        let (y, z) = (m.y_back(hr), m.z_back(zr));
        let x = body.surface_x(y, z);
        for s in [-1.0f32, 1.0] {
            add(
                d,
                Mat::Chrome,
                rbox(
                    Vec3::new(s * (x + 0.001), y, z),
                    Vec3::new(0.007, 0.011, 0.07),
                    0.007,
                ),
            );
        }
    }
    // Mirrors on the door tops behind the A pillars: a sculpted cap on a slim arm.
    let zm_r = if body.van {
        -1.56
    } else if body.truck {
        -0.48
    } else {
        (if body.saloon { -0.43 } else { -0.08 }) + body.shift
    };
    // Pickups carry tall towing mirrors.
    let mirror = if body.truck || body.van {
        Vec3::new(0.11, 0.10, 0.05)
    } else {
        Vec3::new(0.09, 0.048, 0.045)
    };
    let hm_r = body.belt.at(zm_r) + 0.07;
    let (ym, zm) = (m.y_back(hm_r), m.z_back(zm_r));
    let xg = body.surface_x(m.y_back(body.belt.at(zm_r) + 0.01), zm);
    for s in [-1.0f32, 1.0] {
        let at = Vec3::new(s * (xg + 0.12), ym, zm + 0.03);
        add(d, Mat::Gloss(paint.own), rbox(at, mirror, 0.04));
        add(
            d,
            Mat::Chrome,
            rbox(
                at + Vec3::new(0.0, 0.0, mirror.z - 0.002),
                Vec3::new(mirror.x - 0.015, mirror.y - 0.012, 0.002),
                0.002,
            ),
        );
        add(
            d,
            Mat::Trim,
            rbox(
                Vec3::new(s * (xg + 0.035), ym - 0.035, zm + 0.04),
                Vec3::new(0.04, 0.012, 0.03),
                0.01,
            ),
        );
    }
    // Number plates.
    let plate = |y: f32, front: bool| {
        let z = body.surface_z(0.0, y, front);
        let z = if front { z - 0.012 } else { z + 0.012 };
        rbox(Vec3::new(0.0, y, z), Vec3::new(0.25, 0.055, 0.006), 0.004)
    };
    // Work bodies carry the front plate on the bumper, between the intakes.
    let (_, _, gy0, gy1) = span(if body.truck || body.van {
        &o.intake
    } else {
        &o.grille
    });
    add(
        d,
        Mat::Satin(0xf0efe9),
        plate(m.y_back((gy0 + gy1) * 0.5), true),
    );
    add(
        d,
        Mat::Satin(0xf0efe9),
        plate(
            m.y_back(if body.van {
                0.33
            } else if body.truck {
                0.335
            } else if body.saloon {
                0.62
            } else {
                0.58
            }),
            false,
        ),
    );
    // Exhaust tips in their pockets.
    let (e, er) = o.exhaust;
    for s in [-1.0f32, 1.0] {
        let c = m.back(s * e.x, e.y, 2.2);
        let z = body.surface_z(c.x, c.y, false);
        add(
            d,
            Mat::Chrome,
            rod(
                Vec3::new(c.x, c.y, z - 0.12),
                Vec3::new(c.x, c.y, z - 0.005),
                er / m.sx * 0.82,
                20,
            ),
        );
        add(
            d,
            Mat::Soot,
            rod(
                Vec3::new(c.x, c.y, z - 0.10),
                Vec3::new(c.x, c.y, z - 0.004),
                er / m.sx * 0.7,
                20,
            ),
        );
    }
    if body.truck {
        draw_truck_details(d, body);
        return;
    }
    if body.van {
        draw_van_details(d, body);
        return;
    }
    // Diffuser fins under the tail.
    for k in [-1.5f32, -0.5, 0.5, 1.5] {
        let x = k * b.width * 0.1;
        let z = m.z_back(1.84);
        add(
            d,
            Mat::Trim,
            rbox(
                Vec3::new(x, b.clearance + 0.07, z),
                Vec3::new(0.006, 0.04, 0.10),
                0.005,
            ),
        );
    }
}

/// The van's working kit: a roof rack with a ladder on it, rubbing strips along the sides,
/// the sliding door's track, and a step, handles and a high brake light at the back.
fn draw_van_details(d: &mut Drawn, body: &Sculpt) {
    let b = body.b;
    let m = body.m;
    let top = b.clearance + b.height;
    // The roof's height at (x, z), searched down from above.
    let roof_y = |x: f32, z: f32| {
        let (mut out, mut inside) = (top + 0.3, b.clearance + b.height * 0.5);
        for _ in 0..30 {
            let mid = (out + inside) * 0.5;
            if body.shell(Vec3::new(x, mid, z)) < 0.0 {
                inside = mid;
            } else {
                out = mid;
            }
        }
        inside
    };
    let back = body.surface_z(0.0, top - 0.25, false);
    let (z0, z1) = (m.z_back(-1.05), back - 0.14);
    let rail_x = body.surface_x(top - 0.12, (z0 + z1) * 0.5) - 0.13;
    let rail_y = roof_y(rail_x, (z0 + z1) * 0.5) + 0.085;
    let rack = Mat::Satin(0x1c1d1f);
    for sx in [-1.0f32, 1.0] {
        let x = sx * rail_x;
        add(
            d,
            rack,
            rbox(
                Vec3::new(x, rail_y, (z0 + z1) * 0.5),
                Vec3::new(0.022, 0.018, (z1 - z0) * 0.5),
                0.01,
            ),
        );
        for k in 0..4 {
            let z = z0 + 0.08 + (z1 - z0 - 0.16) * k as f32 / 3.0;
            let ry = roof_y(x, z);
            add(
                d,
                rack,
                rbox(
                    Vec3::new(x, (ry + rail_y) * 0.5, z),
                    Vec3::new(0.03, (rail_y - ry) * 0.5 + 0.01, 0.05),
                    0.01,
                ),
            );
        }
    }
    let bars = 6;
    for k in 0..bars {
        let z = z0 + 0.1 + (z1 - z0 - 0.2) * k as f32 / (bars - 1) as f32;
        add(
            d,
            rack,
            rbox(
                Vec3::new(0.0, rail_y + 0.022, z),
                Vec3::new(rail_x + 0.02, 0.014, 0.022),
                0.008,
            ),
        );
    }
    // An aluminium ladder lying on the bars, strapped down.
    let ly = rail_y + 0.05;
    let (lz0, lz1) = (z0 + 0.25, z1 - 0.05);
    for sx in [-1.0f32, 1.0] {
        add(
            d,
            Mat::Aluminium,
            rbox(
                Vec3::new(sx * 0.21, ly, (lz0 + lz1) * 0.5),
                Vec3::new(0.012, 0.035, (lz1 - lz0) * 0.5),
                0.004,
            ),
        );
    }
    let rungs = ((lz1 - lz0) / 0.28) as usize;
    for k in 0..=rungs {
        let z = lz0 + 0.06 + (lz1 - lz0 - 0.12) * k as f32 / rungs as f32;
        add(
            d,
            Mat::Aluminium,
            rod(Vec3::new(-0.21, ly, z), Vec3::new(0.21, ly, z), 0.014, 8),
        );
    }
    for t in [0.25f32, 0.75] {
        let z = lz0 + (lz1 - lz0) * t;
        add(
            d,
            Mat::Satin(0xc8452c),
            rbox(
                Vec3::new(0.0, ly + 0.002, z),
                Vec3::new(0.26, 0.04, 0.022),
                0.006,
            ),
        );
    }
    // Black rubbing strips along the lower sides, between the wheel arches and behind.
    let yr = b.clearance + 0.3;
    let (ra, za) = (body.ra, body.za);
    let segments = [
        (za[0] + ra + 0.1, za[1] - ra - 0.1),
        (za[1] + ra + 0.1, body.surface_z(0.0, yr, false) - 0.1),
    ];
    for (a, c) in segments {
        let n = ((c - a) / 0.3).ceil().max(1.0) as usize;
        for k in 0..n {
            let (s0, s1) = (
                a + (c - a) * k as f32 / n as f32,
                a + (c - a) * (k + 1) as f32 / n as f32,
            );
            let z = (s0 + s1) * 0.5;
            let x = body.surface_x(yr, z);
            for sx in [-1.0f32, 1.0] {
                add(
                    d,
                    Mat::Trim,
                    rbox(
                        Vec3::new(sx * (x + 0.006), yr, z),
                        Vec3::new(0.014, 0.045, (s1 - s0) * 0.5 + 0.002),
                        0.01,
                    ),
                );
            }
        }
    }
    // The sliding door's track along the rear quarter, at the waist.
    let yt = b.clearance + b.height * 0.56;
    let (t0, t1) = (m.z_back(0.52) - 0.04, body.surface_z(0.0, yt, false) - 0.12);
    let n = ((t1 - t0) / 0.3).ceil().max(1.0) as usize;
    for k in 0..n {
        let (s0, s1) = (
            t0 + (t1 - t0) * k as f32 / n as f32,
            t0 + (t1 - t0) * (k + 1) as f32 / n as f32,
        );
        let z = (s0 + s1) * 0.5;
        let x = body.surface_x(yt, z);
        for sx in [-1.0f32, 1.0] {
            add(
                d,
                Mat::Satin(0x2a2c30),
                rbox(
                    Vec3::new(sx * (x + 0.002), yt, z),
                    Vec3::new(0.008, 0.016, (s1 - s0) * 0.5 + 0.002),
                    0.005,
                ),
            );
        }
    }
    // At the back: a step across the bumper, door handles and a high brake light.
    let ys = b.clearance + 0.2;
    let zs = body.surface_z(0.0, ys + 0.15, false);
    add(
        d,
        Mat::Satin(0x1c1d1f),
        rbox(
            Vec3::new(0.0, ys, zs + 0.09),
            Vec3::new(b.width * 0.28, 0.025, 0.1),
            0.012,
        ),
    );
    let yh = b.clearance + b.height * 0.5;
    let zh = body.surface_z(0.0, yh, false);
    for sx in [-1.0f32, 1.0] {
        add(
            d,
            Mat::Trim,
            rbox(
                Vec3::new(sx * 0.09, yh, zh + 0.012),
                Vec3::new(0.05, 0.016, 0.012),
                0.008,
            ),
        );
    }
    let yb = top - 0.08;
    let zb = body.surface_z(0.0, yb, false);
    add(
        d,
        Mat::TailLamp,
        rbox(
            Vec3::new(0.0, yb, zb + 0.006),
            Vec3::new(0.16, 0.022, 0.01),
            0.008,
        ),
    );
}

/// The pickup's bed liner, tow hitch, side steps and a tailgate handle.
fn draw_truck_details(d: &mut Drawn, body: &Sculpt) {
    let b = body.b;
    let m = body.m;
    // A ribbed black liner on the bed floor.
    let (z0, z1) = (m.z_back(BED_Z0 + 0.07), m.z_back(2.225));
    let y = m.y_back(BED_FLOOR) + 0.004;
    let half = body.plan.at(1.6) / m.sx - 0.07;
    add(
        d,
        Mat::Satin(0x161718),
        rbox(
            Vec3::new(0.0, y, (z0 + z1) * 0.5),
            Vec3::new(half, 0.006, (z1 - z0) * 0.5),
            0.004,
        ),
    );
    let ribs = 9;
    for i in 0..ribs {
        let x = (i as f32 / (ribs - 1) as f32 * 2.0 - 1.0) * (half - 0.06);
        add(
            d,
            Mat::Satin(0x1c1d1f),
            rbox(
                Vec3::new(x, y + 0.012, (z0 + z1) * 0.5),
                Vec3::new(0.018, 0.01, (z1 - z0) * 0.5 - 0.02),
                0.006,
            ),
        );
    }
    // Tow hitch receiver under the rear bumper.
    let zt = body.surface_z(0.0, m.y_back(0.3), false);
    add(
        d,
        Mat::Trim,
        rbox(
            Vec3::new(0.0, m.y_back(0.24), zt + 0.06),
            Vec3::new(0.035, 0.035, 0.12),
            0.006,
        ),
    );
    add(
        d,
        Mat::Chrome,
        rod(
            Vec3::new(0.0, m.y_back(0.24), zt + 0.16),
            Vec3::new(0.0, m.y_back(0.24) + 0.06, zt + 0.16),
            0.026,
            16,
        ),
    );
    // Side steps under the cab doors, on brackets.
    let (zs0, zs1) = (m.z_back(-0.88), m.z_back(BED_Z0 - 0.12));
    let ys = b.clearance + 0.01;
    for sx in [-1.0f32, 1.0] {
        let x = sx * (body.surface_x(m.y_back(0.35), (zs0 + zs1) * 0.5) + 0.02);
        add(
            d,
            Mat::Trim,
            rbox(
                Vec3::new(x, ys, (zs0 + zs1) * 0.5),
                Vec3::new(0.07, 0.022, (zs1 - zs0) * 0.5),
                0.015,
            ),
        );
        for t in [0.15f32, 0.85] {
            let z = zs0 + (zs1 - zs0) * t;
            add(
                d,
                Mat::Trim,
                rbox(
                    Vec3::new(x - sx * 0.08, ys + 0.03, z),
                    Vec3::new(0.06, 0.012, 0.025),
                    0.006,
                ),
            );
        }
    }
    // The bed rails: find the top of each side wall by feeling down from above.
    let zf = m.z_back(BED_Z0 + 0.06);
    let zr = m.z_back(2.2);
    let zmid = (zf + zr) * 0.5;
    // The wall's outer face part way up, felt for from outside (the middle is the empty
    // bed, so the usual search out from the centre line would miss it).
    let yw = m.y_back(BED_FLOOR + 0.25);
    let mut outer_x = b.width * 0.5 + 0.2;
    while outer_x > 0.2 && body.plain(Vec3::new(outer_x, yw, zmid)) > 0.0 {
        outer_x -= 0.004;
    }
    let wall_x = outer_x - 0.03;
    // The highest solid point across the wall's thickness (the wall is thin, so one probe
    // line could miss it and fall to the bed floor).
    let rail_top = |z: f32| {
        let mut best = b.clearance;
        for i in 0..8 {
            let x = outer_x - 0.005 - 0.01 * i as f32;
            let mut y = b.clearance + b.height;
            while y > best && body.plain(Vec3::new(x, y, z)) > 0.0 {
                y -= 0.004;
            }
            best = best.max(y);
        }
        best
    };
    let ry = rail_top(zmid);
    // Black caps along both rails.
    for sx in [-1.0f32, 1.0] {
        add(
            d,
            Mat::Trim,
            rbox(
                Vec3::new(sx * wall_x, ry + 0.008, zmid),
                Vec3::new(0.045, 0.012, (zr - zf) * 0.5),
                0.008,
            ),
        );
    }
    // A sports bar over the front of the bed: two hoops' legs on the rails, a crossbar
    // with a forward brace each side, and a row of four lamp pods on top facing ahead.
    let zb = m.z_back(BED_Z0 + 0.2);
    let ryb = rail_top(zb);
    let top = ryb + 0.42;
    let xb = wall_x - 0.02;
    let tube = 0.032;
    let bar = Mat::Trim;
    for sx in [-1.0f32, 1.0] {
        let foot = Vec3::new(sx * xb, ryb + 0.01, zb);
        let knee = Vec3::new(sx * (xb - 0.05), top - 0.06, zb - 0.03);
        add(
            d,
            bar,
            pipe(
                &[foot, knee, Vec3::new(sx * (xb - 0.16), top, zb - 0.04)],
                tube,
                12,
            ),
        );
        // Foot plate on the rail.
        add(
            d,
            bar,
            rbox(foot - Vec3::Y * 0.004, Vec3::new(0.05, 0.008, 0.07), 0.006),
        );
        // Brace back to the rail behind the hoop.
        add(
            d,
            bar,
            rod(
                Vec3::new(sx * (xb - 0.04), top - 0.16, zb - 0.02),
                Vec3::new(sx * xb, ryb + 0.01, zb + 0.42),
                tube * 0.8,
                10,
            ),
        );
        add(
            d,
            bar,
            rbox(
                Vec3::new(sx * xb, ryb + 0.004, zb + 0.42),
                Vec3::new(0.045, 0.008, 0.05),
                0.006,
            ),
        );
    }
    add(
        d,
        bar,
        rod(
            Vec3::new(-(xb - 0.16), top, zb - 0.04),
            Vec3::new(xb - 0.16, top, zb - 0.04),
            tube,
            12,
        ),
    );
    for k in 0..4 {
        let x = (k as f32 - 1.5) * 0.26;
        let c = Vec3::new(x, top + 0.07, zb - 0.06);
        add(d, Mat::Trim, rbox(c, Vec3::new(0.085, 0.045, 0.04), 0.015));
        add(
            d,
            Mat::LampLens,
            rbox(c - Vec3::Z * 0.038, Vec3::new(0.07, 0.033, 0.006), 0.01),
        );
        add(
            d,
            Mat::Trim,
            rod(c - Vec3::Y * 0.04, c - Vec3::Y * 0.1, 0.012, 8),
        );
    }
    // The tailgate handle.
    let yh = m.y_back(1.09);
    let zh = body.surface_z(0.0, yh, false);
    add(
        d,
        Mat::Trim,
        rbox(
            Vec3::new(0.0, yh, zh + 0.004),
            Vec3::new(0.11, 0.025, 0.008),
            0.008,
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;
    use crate::craft::catalog::PartKind;

    fn paint() -> Paint {
        Paint {
            own: 0xaa2222,
            primary: 0xaa2222,
            secondary: 0x111111,
            accent: 0xffcc00,
            trim: 0x333333,
        }
    }

    fn drawn(style: usize) -> (Sculpt, Drawn, u128) {
        let p = Part::new(PartKind::CarBody)
            .with("style", style as f32)
            .all_params();
        let t = std::time::Instant::now();
        let mut d = Drawn::default();
        draw(&mut d, &p, paint());
        (Sculpt::new(&p), d, t.elapsed().as_millis())
    }

    fn tris(d: &Drawn, m: Mat) -> usize {
        d.fixed
            .iter()
            .filter(|p| p.mat == m)
            .map(|p| p.mesh.triangle_count())
            .sum()
    }

    /// Both styles mesh with clear glass, a frit band, lit lamps, a cabin and trim.
    #[test]
    fn coupe_saloon_and_pickup_mesh_with_glass_lamps_and_a_cabin() {
        for style in [0, SALOON, PICKUP] {
            let (_, d, ms) = drawn(style);
            let paint_tris = tris(&d, Mat::Gloss(0xaa2222));
            println!(
                "style {style}: {paint_tris} paint, {} glass, {} frit, {} lamp, {} cabin tris in {ms} ms",
                tris(&d, Mat::CarGlass),
                tris(&d, FRIT),
                tris(&d, Mat::Lamp),
                tris(&d, Mat::Satin(0x1d1d20)),
            );
            assert!(paint_tris > 4000);
            assert!(tris(&d, Mat::CarGlass) > 200, "style {style}: no glass");
            assert!(tris(&d, FRIT) > 50, "style {style}: no frit");
            assert!(tris(&d, Mat::Lamp) > 50, "style {style}: no headlamps");
            assert!(tris(&d, Mat::TailLamp) > 10, "style {style}: no tail lamps");
            assert!(
                tris(&d, Mat::Satin(0x1d1d20)) > 200,
                "style {style}: no cabin"
            );
            assert!(
                tris(&d, Mat::Satin(0x0c0c0d)) > 200,
                "style {style}: no grille"
            );
        }
    }

    /// The wheel arches sit over the wheels whatever the stretch: just above each wheel's
    /// top there is open well, and the body closes over it.
    #[test]
    fn arches_follow_the_wheels() {
        for (style, len, wb, r, h, c) in [
            (0usize, 4.45f32, 2.62f32, 0.34f32, 1.28f32, 0.13f32),
            (SALOON, 4.9, 2.95, 0.36, 1.43, 0.13),
            (0, 4.1, 2.4, 0.31, 1.28, 0.13),
            (PICKUP, 5.45, 3.35, 0.44, 1.62, 0.26),
            (VAN, 5.15, 3.3, 0.35, 1.80, 0.17),
        ] {
            let p = Part::new(PartKind::CarBody)
                .with("style", style as f32)
                .with("height", h)
                .with("clearance", c)
                .with("length", len)
                .with("wheelbase", wb)
                .with("wheel_radius", r)
                .all_params();
            let s = Sculpt::new(&p);
            for za in s.za {
                // Over a pickup's rear wheel the wing is the bed's thin side wall.
                let x = s.b.width * 0.5 - if style == PICKUP { 0.03 } else { 0.1 };
                let open = Vec3::new(x, s.ay + r + 0.012, za);
                let closed = Vec3::new(x, s.ay + r + 0.11, za);
                assert!(
                    s.shell(open) > 0.0,
                    "len {len}: arch not open over the wheel at {za}"
                );
                assert!(
                    s.shell(closed) < 0.0,
                    "len {len}: no wing over the wheel at {za}"
                );
            }
        }
    }

    /// The greenhouse is narrower than the shoulders: the roof sits well inside the body's
    /// widest point, as on a real car (not a slab-sided box).
    #[test]
    fn the_greenhouse_sits_inside_the_shoulders() {
        for style in [0, SALOON] {
            let p = Part::new(PartKind::CarBody)
                .with("style", style as f32)
                .all_params();
            let s = Sculpt::new(&p);
            let z = s.m.z_back(0.6);
            let roof_y = s.b.clearance + s.b.height - 0.12;
            let widest = (0..40)
                .map(|i| s.surface_x(s.b.clearance + 0.1 + i as f32 * 0.02, z))
                .fold(0.0f32, f32::max);
            let at_roof = s.surface_x(roof_y, z);
            println!("style {style}: widest {widest:.3}, at the roof {at_roof:.3}");
            assert!(
                at_roof < widest - 0.18,
                "style {style}: slab-sided greenhouse"
            );
        }
    }

    /// The doors' shut lines are drawn: dark trim crosses the side at each door line.
    #[test]
    fn doors_have_shut_lines() {
        for style in [0, SALOON, PICKUP, VAN] {
            let (s, d, _) = drawn(style);
            for zl in s.door_lines() {
                let z = s.m.z_back(zl);
                let on_line = d
                    .fixed
                    .iter()
                    .filter(|p| p.mat == Mat::Trim)
                    .flat_map(|p| p.mesh.vertices.iter())
                    .filter(|v| {
                        (v.position[2] - z).abs() < 0.008
                            && v.normal[0].abs() > 0.6
                            && v.position[1] > s.b.clearance + 0.25
                            && v.position[1] < s.m.y_back(s.belt.at(zl)) - 0.05
                    })
                    .count();
                assert!(on_line > 6, "style {style}: no shut line at z {z:.2}");
            }
        }
    }

    /// Pickups and vans: glass, not paint, faces forward in the windscreen, and the pickup
    /// has an open bed behind its cab.
    #[test]
    fn work_bodies_have_windscreens_and_a_bed() {
        let work = |style: usize| {
            let (len, w, h, wb, c, r) = if style == PICKUP {
                (5.45, 2.02, 1.62, 3.35, 0.26, 0.44)
            } else {
                (5.15, 1.95, 1.80, 3.30, 0.17, 0.35)
            };
            Part::new(PartKind::CarBody)
                .with("style", style as f32)
                .with("length", len)
                .with("width", w)
                .with("height", h)
                .with("wheelbase", wb)
                .with("clearance", c)
                .with("wheel_radius", r)
                .all_params()
        };
        for style in [PICKUP, VAN] {
            let p = work(style);
            let s = Sculpt::new(&p);
            let mut d = Drawn::default();
            draw(&mut d, &p, paint());
            let top = s.b.clearance + s.b.height - 0.15;
            let ws = |m: Mat| {
                d.fixed
                    .iter()
                    .filter(|p| p.mat == m)
                    .flat_map(|p| p.mesh.vertices.iter())
                    .filter(|v| {
                        v.normal[2] < -0.3
                            && v.normal[1] < 0.9
                            && v.position[0].abs() < 0.3
                            && v.position[1] > s.m.y_back(s.glass_floor) + 0.1
                            && v.position[1] < top
                    })
                    .count()
            };
            let (glass, paint) = (ws(Mat::CarGlass), ws(Mat::Gloss(0xaa2222)));
            println!("style {style}: windscreen {glass} glass, {paint} paint vertices");
            assert!(
                glass > 3 * paint.max(1),
                "style {style}: windscreen is paint"
            );
        }
        let s = Sculpt::new(&work(PICKUP));
        let in_bed = Vec3::new(0.0, s.m.y_back(BED_FLOOR + 0.2), s.m.z_back(1.7));
        let bed_floor = Vec3::new(0.0, s.m.y_back(BED_FLOOR - 0.06), s.m.z_back(1.7));
        assert!(s.shell(in_bed) > 0.0, "the bed is not open");
        assert!(s.shell(bed_floor) < 0.0, "the bed has no floor");
    }
}
