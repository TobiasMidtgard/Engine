//! The shape of every part at its size: the outline mass, drag, colliders, picking and the
//! meshes share ([`Form`]), its attach nodes and points on its skin.
//!
//! Part frames: stack parts stand along +Y (their `top` node up); wings and fins span +X from
//! a `root` at the origin; cars, hulls and gondolas face −Z with +Y up. Origins sit where
//! each part is easiest to place (the middle of a tank, the mount plate of an engine, the
//! ground under a car body, the keel of a hull).

use std::f32::consts::{PI, TAU};

use engine_core::math::{Quat, Vec3};

use super::catalog::PartKind;
use super::loft::Loft;
use super::physics;
use super::{Params, Part};

/// Where a part can meet another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub name: &'static str,
    /// Part local.
    pub pos: Vec3,
    /// Outward, part local, unit.
    pub normal: Vec3,
    /// Radius of the face there (stack nodes), m; 0 for point nodes.
    pub radius: f32,
}

const fn node(name: &'static str, pos: Vec3, normal: Vec3, radius: f32) -> Node {
    Node {
        name,
        pos,
        normal,
        radius,
    }
}

/// A part's outline.
#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    /// Body of revolution about +Y: (y, radius) stations from bottom to top. `square` 0 is
    /// round, 1 a rounded square.
    Lathe {
        stations: Vec<(f32, f32)>,
        square: f32,
    },
    /// A box (cars, gondolas, motors): centre and half extents, part local.
    Box { center: Vec3, half: Vec3 },
    /// A tapered panel from its root at the origin along +X. `chord_axis` is the chord's
    /// direction from trailing to leading edge (−Z for wings, +Y for rocket fins, −Z for
    /// rudders that hang along −Y when `down`).
    Panel {
        span: f32,
        root: f32,
        tip: f32,
        /// Leading-edge sweep, rad.
        sweep: f32,
        /// rad.
        dihedral: f32,
        thickness: f32,
        chord_axis: Vec3,
        down: bool,
    },
    /// A boat hull: sections from bow (s = 0) to stern (s = 1), see [`hull_section`].
    Hull(HullShape),
    /// A wheel about the X axis.
    Wheel { radius: f32, width: f32 },
    /// A freeform fuselage along +Y ([`Loft`], its stretch applied).
    Loft(std::sync::Arc<Loft>),
}

/// Hull dimensions (also the mesh's and hydrostatics' source).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullShape {
    pub length: f32,
    pub beam: f32,
    pub depth: f32,
    /// rad.
    pub deadrise: f32,
    pub flare: f32,
    pub planing: bool,
}

/// One cross-section of a hull at `s` (0 bow .. 1 stern): (half-beam at the chine, keel
/// height, chine height, half-beam at the deck), all metres above the keel's lowest point.
pub fn hull_section(h: &HullShape, s: f32) -> (f32, f32, f32, f32) {
    let s = s.clamp(0.0, 1.0);
    // Plan form: a fine entry that reaches full beam a little aft of midships for a planing
    // hull (wide, flat transom), fuller and rounder for a displacement hull.
    let full = if h.planing { 0.55 } else { 0.42 };
    let entry = (s / full).min(1.0);
    let plan = (entry * PI * 0.5).sin().powf(0.55 + 0.4 * (1.0 - h.flare));
    let aft_taper = if h.planing {
        1.0 - 0.06 * ((s - full) / (1.0 - full)).max(0.0)
    } else {
        // Displacement hulls close in toward a rounded stern.
        1.0 - 0.35 * ((s - full) / (1.0 - full)).max(0.0).powf(1.6)
    };
    let deck_half = 0.5 * h.beam * (0.04 + 0.96 * plan) * aft_taper;
    // The keel rises toward the bow (forefoot) and, on displacement hulls, a little aft.
    let rise = h.depth * 0.72 * (1.0 - (s / 0.3).min(1.0)).powf(1.8);
    let aft_rise = if h.planing {
        0.0
    } else {
        h.depth * 0.25 * ((s - 0.8) / 0.2).max(0.0).powi(2)
    };
    let keel = rise + aft_rise;
    // The chine is narrower than the deck at the bow (flare), the same aft.
    let chine_half = deck_half * (0.78 + 0.2 * (s / 0.6).min(1.0) - 0.1 * h.flare * (1.0 - s));
    // Deadrise is steepest at the bow.
    let dead = h.deadrise * (1.0 + 0.9 * (1.0 - (s / 0.5).min(1.0)));
    let chine = (keel + chine_half * dead.tan()).min(h.depth * 0.92);
    (chine_half, keel, chine, deck_half)
}

impl HullShape {
    pub fn of(p: &Params) -> Self {
        Self {
            length: p.get("length"),
            beam: p.get("beam"),
            depth: p.get("depth"),
            deadrise: p.get("deadrise_deg").to_radians(),
            flare: p.get("flare"),
            planing: p.choice("style") == 0,
        }
    }

    /// Station `s`'s z (bow at −L/2).
    pub fn z(&self, s: f32) -> f32 {
        (s - 0.5) * self.length
    }

    /// The cross-section's outline from the keel round the starboard side to the deck edge
    /// (x ≥ 0), as (x, y) points.
    pub fn outline(&self, s: f32) -> [(f32, f32); 4] {
        let (chine_half, keel, chine, deck_half) = hull_section(self, s);
        [
            (0.0, keel),
            (chine_half, chine),
            // A spray rail lip just above the chine.
            (chine_half * 1.02, chine + 0.04 * self.depth),
            (deck_half, self.depth),
        ]
    }

    /// Volume under the water plane `y = waterline` (keel at 0), its centre and the water
    /// plane's second moment about the centre line (for metacentric height).
    pub fn displaced(&self, waterline: f32) -> (f32, Vec3, f32) {
        let n = 64;
        let ds = 1.0 / n as f32;
        let (mut vol, mut moment, mut i_wp) = (0.0, Vec3::ZERO, 0.0);
        for k in 0..n {
            let s = (k as f32 + 0.5) * ds;
            let pts = self.outline(s);
            // Area of the half section under the waterline (polygon clipped at y = wl).
            let (area, cy, half_wl) = half_area_below(&pts, waterline);
            let dz = ds * self.length;
            let z = self.z(s);
            vol += 2.0 * area * dz;
            moment += Vec3::new(0.0, cy, z) * (2.0 * area * dz);
            // Water plane strip: width 2 × half_wl, I about x = 0 is (2 b)^3 / 12 per length.
            i_wp += (2.0 * half_wl).powi(3) / 12.0 * dz;
        }
        let c = if vol > 0.0 { moment / vol } else { Vec3::ZERO };
        (vol, c, i_wp)
    }
}

/// Area under `wl` of the half section bounded by `pts` (x ≥ 0, from the keel up) and the
/// centre line, its centroid height, and the half-width at the waterline.
fn half_area_below(pts: &[(f32, f32)], wl: f32) -> (f32, f32, f32) {
    // Polygon: centre line at the keel, the outline, then back along the centre line at the
    // top: clip each trapezoid strip in y.
    let mut area = 0.0;
    let mut my = 0.0;
    let mut half_wl = 0.0;
    let y0 = pts[0].1;
    if wl <= y0 {
        return (0.0, 0.0, 0.0);
    }
    // Integrate width(y) dy numerically.
    let top = pts[pts.len() - 1].1;
    let steps = 24;
    let y_end = wl.min(top);
    let dy = (y_end - y0) / steps as f32;
    for i in 0..steps {
        let y = y0 + (i as f32 + 0.5) * dy;
        let w = width_at(pts, y);
        area += w * dy;
        my += w * dy * y;
    }
    if wl < top {
        half_wl = width_at(pts, wl);
    }
    // Above the deck edge the hull is closed: nothing more displaces.
    let cy = if area > 0.0 { my / area } else { 0.0 };
    (area, cy, half_wl)
}

fn width_at(pts: &[(f32, f32)], y: f32) -> f32 {
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if y >= a.1 && y <= b.1 {
            let t = if (b.1 - a.1).abs() < 1e-6 {
                0.0
            } else {
                (y - a.1) / (b.1 - a.1)
            };
            return a.0 + (b.0 - a.0) * t;
        }
    }
    if y < pts[0].1 {
        0.0
    } else {
        pts[pts.len() - 1].0
    }
}

/// The nose cone's radius at `t` (0 base .. 1 tip) as a share of its base radius, for a
/// cone `fineness` (length / base radius) long.
pub fn nose_profile(shape: usize, t: f32, fineness: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let x = 1.0 - t; // share of the length from the tip
    match shape {
        // Tangent ogive: an arc of radius ρ = (R² + L²) / 2R meeting the body tangentially.
        0 => {
            let f = fineness.max(0.05);
            let rho = (1.0 + f * f) * 0.5;
            ((rho * rho - (t * f) * (t * f)).max(0.0).sqrt() + 1.0 - rho).max(0.0)
        }
        1 => x,
        // Blunt: an ellipse.
        2 => (1.0 - t * t).max(0.0).sqrt(),
        // Von Kármán (Haack series, C = 0), the least wave drag for its length.
        _ => {
            let th = (1.0 - 2.0 * x).clamp(-1.0, 1.0).acos();
            ((th - (2.0 * th).sin() * 0.5) / PI).max(0.0).sqrt()
        }
    }
}

/// How thick a folding booster leg's shell is at its hinge, m.
pub fn booster_leg_thickness(length: f32) -> f32 {
    0.12 + 0.03 * length
}

/// Where a folding booster leg's foot stands once it is down, from its hinge at the part's
/// origin, in the part's axes (x out from the stage, y up): the leg swings `swing_deg` out
/// and down from pointing straight up.
pub fn booster_leg_foot(p: &Params) -> Vec3 {
    let l = p.get("length");
    let a = p.get("swing_deg").to_radians();
    let hinge = booster_leg_hinge(p);
    hinge + Vec3::new(a.sin(), a.cos(), 0.0) * l - Vec3::Y * booster_leg_pad(l) * 0.2
}

/// The hinge line's centre of a folding booster leg, part axes.
pub fn booster_leg_hinge(p: &Params) -> Vec3 {
    Vec3::new(
        booster_leg_thickness(p.get("length")) * 0.5 + 0.05,
        0.0,
        0.0,
    )
}

/// Radius of a folding booster leg's foot pad, m.
pub fn booster_leg_pad(length: f32) -> f32 {
    0.25 + 0.035 * length
}

/// Fixed proportions some parts are drawn with.
pub mod sizes {
    /// Decoupler, heat shield etc thickness as a share of radius.
    pub const SHIELD_DEPTH: f32 = 0.18;
}

/// The radius at `y` of a lathe's stations.
pub fn lathe_radius(stations: &[(f32, f32)], y: f32) -> f32 {
    if stations.is_empty() {
        return 0.0;
    }
    if y <= stations[0].0 {
        return stations[0].1;
    }
    for w in stations.windows(2) {
        let (a, b) = (w[0], w[1]);
        if y <= b.0 {
            let t = if (b.0 - a.0).abs() < 1e-6 {
                1.0
            } else {
                (y - a.0) / (b.0 - a.0)
            };
            return a.1 + (b.1 - a.1) * t;
        }
    }
    stations[stations.len() - 1].1
}

/// A rounded-square cross-section's radius toward angle `a` for a circle of radius 1 (1 at
/// `square` = 0; up to √2 in the corners at `square` = 1).
pub fn square_radius(a: f32, square: f32) -> f32 {
    if square <= 0.0 {
        return 1.0;
    }
    let p = 2.0 + square * 6.0;
    let (c, s) = (a.cos().abs(), a.sin().abs());
    (c.powf(p) + s.powf(p)).powf(-1.0 / p)
}

/// The car body's ground-up outline numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyShape {
    pub style: usize,
    pub length: f32,
    pub width: f32,
    pub height: f32,
    pub wheelbase: f32,
    pub cabin: f32,
    pub clearance: f32,
    pub wheel_radius: f32,
}

impl BodyShape {
    pub fn of(p: &Params) -> Self {
        Self {
            style: p.choice("style"),
            length: p.get("length"),
            width: p.get("width"),
            height: p.get("height"),
            wheelbase: p.get("wheelbase").min(p.get("length") * 0.82),
            cabin: p.get("cabin"),
            clearance: p.get("clearance"),
            wheel_radius: p.get("wheel_radius"),
        }
    }

    /// Front and rear axle z.
    pub fn axles(&self) -> (f32, f32) {
        // The front overhang is shorter on sports cars and buggies.
        let front_over = match self.style {
            0 | 4 => 0.42,
            3 => 0.5,
            _ => 0.47,
        };
        let spare = self.length - self.wheelbase;
        let f = -self.wheelbase * 0.5 - spare * (front_over - 0.5);
        (f, f + self.wheelbase)
    }

    /// Wheel centre height when the car sits on its tyres.
    pub fn axle_height(&self) -> f32 {
        self.wheel_radius * 0.97
    }

    /// The wheel hub's inner face x (where a wheel's hub node meets the body).
    pub fn hub_x(&self) -> f32 {
        self.width * 0.5 - 0.035 - 0.14 * self.wheel_radius / 0.34
    }
}

impl Form {
    /// The form of a part.
    pub fn of(kind: PartKind, p: &Params) -> Form {
        let lathe = |stations: Vec<(f32, f32)>| Form::Lathe {
            stations,
            square: 0.0,
        };
        match kind {
            PartKind::Capsule => {
                let (r, h) = (p.get("radius"), p.get("height"));
                lathe(vec![
                    (-h * 0.5 - r * 0.12, 0.0),
                    (-h * 0.5 - r * 0.06, r * 0.7),
                    (-h * 0.5, r),
                    (-h * 0.5 + r * 0.08, r * 0.99),
                    (h * 0.5 - 0.12 * r, r * 0.42),
                    (h * 0.5, r * 0.36),
                ])
            }
            PartKind::Probe => {
                let (r, h) = (p.get("radius"), p.get("height"));
                lathe(vec![(-h * 0.5, r), (h * 0.5, r)])
            }
            PartKind::Cockpit => {
                let (r, l, taper) = (p.get("radius"), p.get("length"), p.get("taper"));
                let mut st = Vec::new();
                for k in 0..=12 {
                    let t = k as f32 / 12.0;
                    // Full for the rear 35 %, then an ogive-like taper to the front radius.
                    let u = ((t - 0.35) / 0.65).clamp(0.0, 1.0);
                    let shape = 1.0 - (1.0 - taper) * (1.0 - (1.0 - u * u).max(0.0).sqrt());
                    st.push(((t - 0.5) * l, (r * shape).max(r * 0.03)));
                }
                lathe(st)
            }
            PartKind::Tube => Form::Lathe {
                stations: vec![
                    (-p.get("length") * 0.5, p.get("radius_bottom")),
                    (p.get("length") * 0.5, p.get("radius_top")),
                ],
                square: p.get("squareness"),
            },
            PartKind::Nose => {
                let (l, r) = (p.get("length"), p.get("radius"));
                let shape = p.choice("shape");
                let st = (0..=16)
                    .map(|k| {
                        let t = k as f32 / 16.0;
                        (
                            t * l,
                            r * nose_profile(shape, t, l / r.max(1e-3)).max(if k == 16 {
                                0.0
                            } else {
                                0.01
                            }),
                        )
                    })
                    .collect();
                Form::Lathe {
                    stations: st,
                    square: p.get("squareness"),
                }
            }
            PartKind::Tank | PartKind::Warhead => {
                let (l, r) = (p.get("length"), p.get("radius"));
                lathe(vec![(-l * 0.5, r), (l * 0.5, r)])
            }
            PartKind::Booster => {
                let (l, r) = (p.get("length"), p.get("radius"));
                let n = physics::booster_nozzle(p);
                lathe(vec![
                    (-l * 0.5 - n.length, n.exit_radius),
                    (-l * 0.5 - n.length * 0.3, n.exit_radius * 0.62),
                    (-l * 0.5, r * 0.8),
                    (-l * 0.5 + 0.02, r),
                    (l * 0.5, r),
                ])
            }
            PartKind::RocketEngine => {
                let e = physics::rocket_engine(p);
                let plate = e.cluster_radius;
                lathe(vec![
                    (-e.length, plate.max(e.exit_radius)),
                    (-e.length * 0.25, plate * 0.9),
                    (0.0, plate),
                ])
            }
            PartKind::Jet => {
                let j = physics::jet(p);
                lathe(vec![
                    (-j.length * 0.5, j.radius * 0.62),
                    (-j.length * 0.2, j.radius * 0.95),
                    (j.length * 0.3, j.radius),
                    (j.length * 0.5, j.radius * 0.92),
                ])
            }
            PartKind::Propeller => {
                let r = physics::propeller_cowl_radius(p);
                let l = r * 3.2;
                lathe(vec![
                    (0.0, r),
                    (l * 0.7, r * 0.95),
                    (l, r * 0.55),
                    (l + r * 0.9, 0.0),
                ])
            }
            PartKind::Screw => {
                let d = p.get("diameter");
                lathe(vec![(-0.1 * d, d * 0.5), (0.25 * d, d * 0.5)])
            }
            PartKind::Envelope => {
                let (l, d) = (p.get("length"), p.get("diameter"));
                lathe(envelope_stations(l, d * 0.5))
            }
            PartKind::Decoupler => {
                let (r, h) = (p.get("radius"), p.get("height"));
                lathe(vec![(-h * 0.5, r), (h * 0.5, r)])
            }
            PartKind::EngineMount => {
                let (r, h) = (p.get("radius"), p.get("depth"));
                lathe(vec![(-h * 0.5, r * 0.97), (h * 0.5, r)])
            }
            PartKind::Parachute => {
                let r = p.get("radius");
                lathe(vec![(0.0, r), (r * 0.9, r * 0.8), (r * 1.15, r * 0.3)])
            }
            PartKind::HeatShield => {
                let r = p.get("radius");
                lathe(vec![
                    (-r * sizes::SHIELD_DEPTH, 0.0),
                    (-r * sizes::SHIELD_DEPTH * 0.6, r * 0.7),
                    (-r * 0.03, r),
                    (0.0, r),
                ])
            }
            PartKind::ReactionWheel => {
                let r = p.get("radius");
                lathe(vec![(-r * 0.25, r), (r * 0.25, r)])
            }
            PartKind::Seeker => {
                let r = p.get("radius");
                let mut st = vec![(0.0, r), (r * 0.4, r)];
                for k in 1..=8 {
                    let a = k as f32 / 8.0 * PI * 0.5;
                    st.push((r * 0.4 + a.sin() * r, a.cos() * r));
                }
                lathe(st)
            }
            PartKind::Wing => Form::Panel {
                span: p.get("span"),
                root: p.get("root_chord"),
                tip: p.get("tip_chord").min(p.get("root_chord")),
                sweep: p.get("sweep_deg").to_radians(),
                dihedral: p.get("dihedral_deg").to_radians(),
                thickness: p.get("thickness"),
                chord_axis: Vec3::NEG_Z,
                down: false,
            },
            PartKind::Fin => Form::Panel {
                span: p.get("span"),
                root: p.get("root_chord"),
                tip: p.get("tip_chord").min(p.get("root_chord")),
                sweep: p.get("sweep_deg").to_radians(),
                dihedral: 0.0,
                thickness: 0.05,
                chord_axis: Vec3::Y,
                down: false,
            },
            PartKind::Rudder => Form::Panel {
                span: p.get("span"),
                root: p.get("chord"),
                tip: p.get("chord") * 0.8,
                sweep: 0.15,
                dihedral: 0.0,
                thickness: 0.1,
                chord_axis: Vec3::NEG_Z,
                down: true,
            },
            PartKind::Wheel => Form::Wheel {
                radius: p.get("radius"),
                width: p.get("width"),
            },
            PartKind::Gear => {
                let (h, r) = (p.get("height"), p.get("wheel_radius"));
                Form::Box {
                    center: Vec3::new(0.0, -h * 0.5, 0.0),
                    half: Vec3::new(r * 0.5, h * 0.5 + r * 0.5, r),
                }
            }
            PartKind::Leg => {
                let l = p.get("length");
                Form::Box {
                    center: Vec3::new(l * 0.25, -l * 0.35, 0.0),
                    half: Vec3::new(l * 0.25 + 0.1, l * 0.4, l * 0.08 + 0.1),
                }
            }
            // Folded: flat up the stage's side from its hinge at the origin.
            PartKind::BoosterLeg => {
                let (l, w) = (p.get("length"), p.get("width"));
                let t = booster_leg_thickness(l);
                Form::Box {
                    center: Vec3::new(t * 0.5 + 0.05, l * 0.5, 0.0),
                    half: Vec3::new(t * 0.5 + 0.05, l * 0.5, w * 0.5),
                }
            }
            // Folded: hanging flat down the stage's side from its hinge at the origin.
            PartKind::GridFin => {
                let (s, w, c) = (p.get("size"), p.get("width"), p.get("chord"));
                Form::Box {
                    center: Vec3::new(c * 0.5 + 0.06, -s * 0.5, 0.0),
                    half: Vec3::new(c * 0.5 + 0.06, s * 0.5 + 0.1, w * 0.5),
                }
            }
            // A half shell about the axis `radius` behind its mount at the origin.
            PartKind::Fairing => {
                let (r, l) = (p.get("radius"), p.get("length"));
                Form::Box {
                    center: Vec3::new(-r * 0.5, l * 0.5, 0.0),
                    half: Vec3::new(r * 0.5, l * 0.5, r),
                }
            }
            PartKind::Satellite => {
                let (w, d, t) = (p.get("width"), p.get("depth"), p.get("thickness"));
                Form::Box {
                    center: Vec3::new(0.0, t * 0.5, 0.0),
                    half: Vec3::new(w * 0.5, t * 0.5, d * 0.5),
                }
            }
            PartKind::CarBody => {
                let b = BodyShape::of(p);
                Form::Box {
                    center: Vec3::new(0.0, b.clearance + b.height * 0.5, 0.0),
                    half: Vec3::new(b.width * 0.5, b.height * 0.5, b.length * 0.5),
                }
            }
            PartKind::Motor => {
                let s = physics::motor_size(p);
                Form::Box {
                    center: Vec3::new(0.0, -s.y * 0.5, 0.0),
                    half: s * 0.5,
                }
            }
            PartKind::SolarPanel | PartKind::Radiator => {
                let (l, w) = super::systems::panel_dims(kind, p);
                let boom = super::systems::PANEL_BOOM;
                Form::Box {
                    center: Vec3::new(boom + l * 0.5, 0.0, 0.0),
                    half: Vec3::new(l * 0.5, 0.025, w * 0.5),
                }
            }
            PartKind::Battery
            | PartKind::PowerPlant
            | PartKind::Antenna
            | PartKind::LifeSupport => {
                let size = super::systems::box_dims(kind, p);
                Form::Box {
                    center: Vec3::new(size.x * 0.5, 0.0, 0.0),
                    half: size * 0.5,
                }
            }
            PartKind::Float => {
                let (l, r) = (p.get("length"), p.get("radius"));
                let strut = super::systems::float_strut(p);
                let half = match p.choice("kind") {
                    0 => Vec3::new(r, r, l * 0.5),
                    _ => Vec3::splat(r),
                };
                Form::Box {
                    center: Vec3::new(strut + half.x, 0.0, 0.0),
                    half,
                }
            }
            PartKind::Habitat => lathe(super::systems::habitat_stations(p)),
            PartKind::DockingPort => {
                let r = p.get("radius");
                lathe(vec![(-r * 0.3, r * 1.08), (0.0, r * 1.08), (r * 0.3, r)])
            }
            PartKind::Truss => Form::Lathe {
                stations: vec![
                    (-p.get("length") * 0.5, p.get("width") * 0.5),
                    (p.get("length") * 0.5, p.get("width") * 0.5),
                ],
                square: 1.0,
            },
            PartKind::Custom => custom_form(p),
            PartKind::Hull => Form::Hull(HullShape::of(p)),
            PartKind::Fuselage => Form::Loft(std::sync::Arc::new(p.loft())),
            PartKind::Gondola => {
                let (l, w, h) = (p.get("length"), p.get("width"), p.get("height"));
                Form::Box {
                    center: Vec3::ZERO,
                    half: Vec3::new(w * 0.5, h * 0.5, l * 0.5),
                }
            }
            PartKind::RadialDecoupler => {
                let s = p.get("size");
                Form::Box {
                    center: Vec3::new(s * 0.5, 0.0, 0.0),
                    half: Vec3::new(s * 0.5, s * 1.2, s * 0.6),
                }
            }
            PartKind::Rcs => Form::Box {
                center: Vec3::new(0.1, 0.0, 0.0),
                half: Vec3::new(0.1, 0.16, 0.16),
            },
        }
    }

    /// Axis-aligned bounds, part local.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        match self {
            Form::Lathe { stations, square } => {
                let r = stations.iter().map(|s| s.1).fold(0.0, f32::max)
                    * if *square > 0.0 {
                        1.0 + 0.41 * square
                    } else {
                        1.0
                    };
                let y0 = stations.first().map(|s| s.0).unwrap_or(0.0);
                let y1 = stations.last().map(|s| s.0).unwrap_or(0.0);
                (Vec3::new(-r, y0, -r), Vec3::new(r, y1, r))
            }
            Form::Box { center, half } => (*center - *half, *center + *half),
            Form::Panel { .. } => {
                let pts = self.panel_corners();
                let mut lo = Vec3::splat(f32::MAX);
                let mut hi = Vec3::splat(f32::MIN);
                for p in pts {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                let t = self.panel_thickness() * 0.5;
                (lo - Vec3::splat(t), hi + Vec3::splat(t))
            }
            Form::Hull(h) => (
                Vec3::new(-h.beam * 0.5, 0.0, -h.length * 0.5),
                Vec3::new(h.beam * 0.5, h.depth, h.length * 0.5),
            ),
            Form::Wheel { radius, width } => (
                Vec3::new(0.0, -radius, -radius),
                Vec3::new(*width, *radius, *radius),
            ),
            Form::Loft(l) => l.bounds(),
        }
    }

    /// Thickest point of a panel, m.
    pub fn panel_thickness(&self) -> f32 {
        match self {
            Form::Panel {
                root, thickness, ..
            } => root * thickness,
            _ => 0.0,
        }
    }

    /// A panel's corners: root leading, root trailing, tip trailing, tip leading (part local).
    pub fn panel_corners(&self) -> [Vec3; 4] {
        let Form::Panel {
            span,
            root,
            tip,
            sweep,
            dihedral,
            chord_axis,
            down,
            ..
        } = self
        else {
            return [Vec3::ZERO; 4];
        };
        let c = *chord_axis;
        let out = if *down { Vec3::NEG_Y } else { Vec3::X };
        // Lift side (out × chord) for dihedral: with chord −Z and span +X that is +Y, so a
        // positive dihedral raises the tip.
        let up = if *down { Vec3::X } else { out.cross(c) };
        let up = if up.length_squared() < 0.5 {
            Vec3::Y
        } else {
            up.normalize()
        };
        let span_dir = (out * dihedral.cos() + up * dihedral.sin()).normalize();
        // Root: quarter chord at the origin.
        let root_le = c * (root * 0.25);
        let root_te = -c * (root * 0.75);
        let tip_le = root_le + span_dir * *span - c * (span * sweep.tan());
        let tip_te = tip_le - c * *tip;
        [root_le, root_te, tip_te, tip_le]
    }

    /// Volume of the form, m³ (closed bodies; panels by their airfoil area).
    pub fn volume(&self) -> f32 {
        match self {
            Form::Lathe { stations, square } => {
                let k = if *square > 0.0 {
                    // Area of the superellipse relative to the circle.
                    1.0 + 0.27 * square
                } else {
                    1.0
                };
                stations
                    .windows(2)
                    .map(|w| {
                        let (a, b) = (w[0], w[1]);
                        let h = (b.0 - a.0).abs();
                        PI * h / 3.0 * (a.1 * a.1 + a.1 * b.1 + b.1 * b.1)
                    })
                    .sum::<f32>()
                    * k
            }
            Form::Box { half, .. } => 8.0 * half.x * half.y * half.z,
            Form::Panel {
                span,
                root,
                tip,
                thickness,
                ..
            } => 0.68 * thickness * span * (root * root + root * tip + tip * tip) / 3.0,
            Form::Hull(h) => h.displaced(h.depth).0,
            Form::Wheel { radius, width } => PI * radius * radius * width,
            Form::Loft(l) => l.volume_centroid().0,
        }
    }

    /// Skin area, m² (for wall masses).
    pub fn area(&self) -> f32 {
        match self {
            Form::Lathe { stations, square } => {
                let k = 1.0 + 0.12 * square;
                let side: f32 = stations
                    .windows(2)
                    .map(|w| {
                        let (a, b) = (w[0], w[1]);
                        let slant = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
                        PI * (a.1 + b.1) * slant
                    })
                    .sum();
                let ends = PI
                    * (stations.first().map(|s| s.1 * s.1).unwrap_or(0.0)
                        + stations.last().map(|s| s.1 * s.1).unwrap_or(0.0));
                (side + ends) * k
            }
            Form::Box { half, .. } => 8.0 * (half.x * half.y + half.y * half.z + half.x * half.z),
            Form::Panel {
                span, root, tip, ..
            } => 2.04 * span * (root + tip) * 0.5,
            Form::Hull(h) => {
                // Bottom, sides and deck.
                h.length * (h.beam * 1.15 + 2.0 * h.depth * 0.9) + h.length * h.beam * 0.78
            }
            Form::Wheel { radius, width } => TAU * radius * (radius + width),
            Form::Loft(l) => l.area(),
        }
    }

    /// The form's centre of volume, part local.
    pub fn centroid(&self) -> Vec3 {
        match self {
            Form::Lathe { stations, .. } => {
                let (mut v, mut m) = (0.0, 0.0);
                for w in stations.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    let dv = PI * (b.0 - a.0).abs() / 3.0 * (a.1 * a.1 + a.1 * b.1 + b.1 * b.1);
                    v += dv;
                    m += dv * (a.0 + b.0) * 0.5;
                }
                if v > 0.0 {
                    Vec3::new(0.0, m / v, 0.0)
                } else {
                    Vec3::new(
                        0.0,
                        stations.iter().map(|s| s.0).sum::<f32>() / stations.len().max(1) as f32,
                        0.0,
                    )
                }
            }
            Form::Box { center, .. } => *center,
            Form::Panel { .. } => {
                let c = self.panel_corners();
                // Area-weighted centre of the trapezoid, weighted to the root's deeper chord.
                (c[0] + c[1]) * 0.3 + (c[2] + c[3]) * 0.2
            }
            Form::Hull(h) => h.displaced(h.depth).1,
            Form::Wheel { width, .. } => Vec3::new(width * 0.5, 0.0, 0.0),
            Form::Loft(l) => l.volume_centroid().1,
        }
    }

    /// Area facing along each part axis (x: seen from the side, y: from above / along a stack,
    /// z: from the front), m².
    pub fn projected(&self) -> Vec3 {
        let (lo, hi) = self.bounds();
        let s = hi - lo;
        match self {
            Form::Lathe { stations, .. } => {
                let r = stations.iter().map(|s| s.1).fold(0.0, f32::max);
                let side: f32 = stations
                    .windows(2)
                    .map(|w| (w[1].0 - w[0].0).abs() * (w[0].1 + w[1].1))
                    .sum();
                Vec3::new(side, PI * r * r, side)
            }
            Form::Loft(l) => l.projected(),
            Form::Panel { .. } => {
                let t = self.panel_thickness();
                let c = self.panel_corners();
                let plan = 0.5 * ((c[2] - c[0]).cross(c[3] - c[1])).length();
                match self {
                    Form::Panel { chord_axis, .. } if chord_axis.y.abs() > 0.5 => {
                        Vec3::new(t * s.x, t * s.z, plan)
                    }
                    _ => Vec3::new(t * s.z, plan, t * s.x),
                }
            }
            _ => Vec3::new(s.y * s.z, s.x * s.z, s.x * s.y) * 0.85,
        }
    }
}

/// The streamlined body of an airship's envelope, tail at −L/2, nose at +L/2.
pub fn envelope_stations(length: f32, radius: f32) -> Vec<(f32, f32)> {
    let n = 28;
    // r ∝ t^a (1 − t)^b, peak at a / (a + b) ≈ 0.6 from the tail: full, blunt nose and a
    // longer, finer tail.
    let (a, b) = (0.62f32, 0.42f32);
    let peak_t = a / (a + b);
    let peak = peak_t.powf(a) * (1.0 - peak_t).powf(b);
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let r = t.powf(a) * (1.0 - t).powf(b) / peak;
            ((t - 0.5) * length, radius * r)
        })
        .collect()
}

/// Nodes of a part.
pub fn nodes(kind: PartKind, p: &Params) -> Vec<Node> {
    let up = Vec3::Y;
    let down = Vec3::NEG_Y;
    let form = Form::of(kind, p);
    let ends = |form: &Form| -> (f32, f32, f32, f32) {
        if let Form::Lathe { stations, .. } = form {
            let (b, t) = (stations[0], stations[stations.len() - 1]);
            (b.0, b.1, t.0, t.1)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        }
    };
    let side = |form: &Form| -> Node {
        let (b, _, t, _) = ends(form);
        let ymid = (b + t) * 0.5;
        let r = match form {
            Form::Lathe { stations, .. } => lathe_radius(stations, ymid),
            _ => 0.0,
        };
        node("side", Vec3::new(r, ymid, 0.0), Vec3::X, 0.0)
    };
    match kind {
        PartKind::Nose | PartKind::Seeker => {
            let (b, rb, _, _) = ends(&form);
            vec![
                node("bottom", Vec3::new(0.0, b, 0.0), down, rb),
                side(&form),
            ]
        }
        PartKind::RocketEngine => {
            let e = physics::rocket_engine(p);
            vec![node("top", Vec3::ZERO, up, e.cluster_radius)]
        }
        PartKind::Booster => {
            let (l, r) = (p.get("length"), p.get("radius"));
            vec![
                node("top", Vec3::new(0.0, l * 0.5, 0.0), up, r),
                side(&form),
            ]
        }
        PartKind::HeatShield => vec![node("top", Vec3::ZERO, up, p.get("radius"))],
        PartKind::EngineMount => {
            let h = p.get("depth") * 0.5;
            let mut v = vec![node("top", Vec3::new(0.0, h, 0.0), up, p.get("radius"))];
            for (i, r) in super::mounts::rings(p).iter().enumerate() {
                v.push(node(
                    super::mounts::RING_NODES[i.min(2)],
                    Vec3::new(0.0, -h, 0.0),
                    down,
                    r.slot,
                ));
            }
            v.push(side(&form));
            v
        }
        PartKind::Parachute => vec![node("bottom", Vec3::ZERO, down, p.get("radius"))],
        PartKind::Jet => {
            let j = physics::jet(p);
            vec![
                node(
                    "top",
                    Vec3::new(0.0, j.length * 0.5, 0.0),
                    up,
                    j.radius * 0.92,
                ),
                node(
                    "bottom",
                    Vec3::new(0.0, -j.length * 0.5, 0.0),
                    down,
                    j.radius * 0.62,
                ),
                node(
                    "pylon",
                    Vec3::new(j.radius, j.length * 0.1, 0.0),
                    Vec3::X,
                    0.0,
                ),
            ]
        }
        PartKind::Propeller => {
            let r = physics::propeller_cowl_radius(p);
            vec![
                node("bottom", Vec3::ZERO, down, r),
                node("pylon", Vec3::new(r, r * 1.4, 0.0), Vec3::X, 0.0),
            ]
        }
        PartKind::Screw => {
            let d = p.get("diameter");
            // Strut top, above the shaft, ahead of the screw.
            vec![node(
                "pylon",
                Vec3::new(d * 0.5 + 0.08, d * 0.9, 0.0),
                Vec3::X,
                0.0,
            )]
        }
        PartKind::Wing | PartKind::Fin => vec![node("root", Vec3::ZERO, Vec3::NEG_X, 0.0)],
        PartKind::Rudder => vec![node("root", Vec3::ZERO, up, 0.0)],
        PartKind::Wheel => vec![node("hub", Vec3::ZERO, Vec3::NEG_X, 0.0)],
        PartKind::Gear => vec![node("mount", Vec3::ZERO, up, 0.0)],
        PartKind::Leg
        | PartKind::Rcs
        | PartKind::BoosterLeg
        | PartKind::GridFin
        | PartKind::Fairing => vec![node("mount", Vec3::ZERO, Vec3::NEG_X, 0.0)],
        PartKind::Satellite => vec![
            node("bottom", Vec3::ZERO, down, 0.0),
            node("top", Vec3::new(0.0, p.get("thickness"), 0.0), up, 0.0),
        ],
        PartKind::RadialDecoupler => {
            let s = p.get("size");
            vec![
                node("mount", Vec3::ZERO, Vec3::NEG_X, 0.0),
                node("side", Vec3::new(s, 0.0, 0.0), Vec3::X, 0.0),
            ]
        }
        PartKind::CarBody => {
            let b = BodyShape::of(p);
            let (zf, zr) = b.axles();
            let y = b.axle_height();
            let x = b.hub_x();
            vec![
                node("wheel_front", Vec3::new(x, y, zf), Vec3::X, 0.0),
                node("wheel_rear", Vec3::new(x, y, zr), Vec3::X, 0.0),
                // The motor hangs from it, under the bonnet.
                node(
                    "engine",
                    Vec3::new(
                        0.0,
                        // A saloon's bonnet sits lower against its taller roof.
                        b.clearance + b.height * if b.style == 1 { 0.49 } else { 0.55 },
                        match b.style {
                            // Buggies carry it behind the seats; sports cars well back
                            // behind the front axle (front-mid engine).
                            4 => zr - 0.2,
                            0 => zf + 0.5,
                            _ => zf + 0.25,
                        },
                    ),
                    down,
                    0.0,
                ),
                node("roof", Vec3::new(0.0, b.clearance + b.height, 0.0), up, 0.0),
                node(
                    "tail",
                    Vec3::new(0.0, b.clearance + b.height * 0.6, b.length * 0.5),
                    Vec3::Z,
                    0.0,
                ),
            ]
        }
        PartKind::SolarPanel
        | PartKind::Radiator
        | PartKind::Battery
        | PartKind::PowerPlant
        | PartKind::Antenna
        | PartKind::LifeSupport
        | PartKind::Float => vec![node("mount", Vec3::ZERO, Vec3::NEG_X, 0.0)],
        PartKind::Habitat if p.choice("kind") == 3 => {
            let hub = super::systems::ring_hub_radius(p);
            let h = super::systems::ring_tube_radius(p);
            vec![
                node("top", Vec3::new(0.0, h, 0.0), up, hub),
                node("bottom", Vec3::new(0.0, -h, 0.0), down, hub),
            ]
        }
        PartKind::Custom if matches!(p.choice("shape"), 4 | 7) => {
            let (l, w) = (p.get("length"), p.get("width"));
            let r = w * 0.5;
            vec![
                node("top", Vec3::new(0.0, l * 0.5, 0.0), up, r),
                node("bottom", Vec3::new(0.0, -l * 0.5, 0.0), down, r),
                node("side", Vec3::new(w * 0.5, 0.0, 0.0), Vec3::X, 0.0),
            ]
        }
        PartKind::Motor => vec![node("top", Vec3::ZERO, up, 0.0)],
        PartKind::Fuselage => {
            let l = p.loft();
            let (rb, rt) = l.end_radii();
            let (b, t) = (&l.stations[0], &l.stations[l.stations.len() - 1]);
            let (side, n) = l.surface(0.5, 0.0);
            vec![
                node("top", Vec3::new(0.0, t.y, t.center()), up, rt),
                node("bottom", Vec3::new(0.0, b.y, b.center()), down, rb),
                node("side", side, n, 0.0),
            ]
        }
        PartKind::Hull => {
            let h = HullShape::of(p);
            vec![
                node("deck", Vec3::new(0.0, h.depth, 0.0), up, 0.0),
                node(
                    "transom",
                    Vec3::new(0.0, h.depth * 0.45, h.length * 0.5),
                    Vec3::Z,
                    0.0,
                ),
            ]
        }
        PartKind::Gondola => {
            let h = p.get("height");
            vec![
                node("top", Vec3::new(0.0, h * 0.5, 0.0), up, 0.0),
                node("bottom", Vec3::new(0.0, -h * 0.5, 0.0), down, 0.0),
            ]
        }
        _ => {
            let (b, rb, t, rt) = ends(&form);
            vec![
                node("top", Vec3::new(0.0, t, 0.0), up, rt),
                node("bottom", Vec3::new(0.0, b, 0.0), down, rb),
                side(&form),
            ]
        }
    }
}

/// A custom part's outline: bodies of revolution for the round shapes, a box for boxes and
/// wedges, a flat disc around a torus.
pub fn custom_form(p: &Params) -> Form {
    let (l, rb, rt) = (p.get("length"), p.get("radius_bottom"), p.get("radius_top"));
    let (w, d) = (p.get("width"), p.get("depth"));
    let lathe = |stations: Vec<(f32, f32)>| Form::Lathe {
        stations,
        square: 0.0,
    };
    let h = l * 0.5;
    match p.choice("shape") {
        // Cone: the top radius runs to a point.
        1 => lathe(vec![(-h, rb), (h, rt.min(rb * 0.999).max(0.0))]),
        2 => {
            let r = rb;
            lathe(
                (0..=12)
                    .map(|k| {
                        let a = PI * (k as f32 / 12.0 - 0.5);
                        (
                            r * a.sin(),
                            (r * a.cos()).max(if k == 0 || k == 12 { 0.0 } else { 0.01 }),
                        )
                    })
                    .collect(),
            )
        }
        3 => {
            let r = rb;
            let body = (l - 2.0 * r).max(0.0) * 0.5;
            let mut st = Vec::new();
            for k in 0..=6 {
                let a = PI * 0.5 * (k as f32 / 6.0);
                st.push((
                    -body - r * a.cos(),
                    (r * a.sin()).max(if k == 0 { 0.0 } else { 0.01 }),
                ));
            }
            for k in 0..=6 {
                let a = PI * 0.5 * (k as f32 / 6.0);
                st.push((
                    body + r * a.sin(),
                    (r * a.cos()).max(if k == 6 { 0.0 } else { 0.01 }),
                ));
            }
            lathe(st)
        }
        4 | 7 => Form::Box {
            center: Vec3::ZERO,
            half: Vec3::new(w * 0.5, h, d * 0.5),
        },
        // Torus: the ring radius is the bottom radius, the tube's the top radius.
        5 => {
            let tube = rt.clamp(0.02, rb * 0.95);
            lathe(vec![(-tube, rb + tube), (tube, rb + tube)])
        }
        _ => lathe(vec![(-h, rb), (h, rt)]),
    }
}

/// A node by name.
pub fn find_node(kind: PartKind, p: &Params, name: &str) -> Option<Node> {
    nodes(kind, p).into_iter().find(|n| n.name == name)
}

/// The point and outward normal on a part's skin at `along` (0..1: bottom to top for stack
/// parts, front to back for cars, hulls and gondolas, root to tip for panels) and
/// `around_deg` (stack parts: from +X toward −Z; long parts: from +X toward +Y, so 90 is the
/// top and 270 the bottom; panels: below 180 the upper side).
pub fn surface(kind: PartKind, p: &Params, along: f32, around_deg: f32) -> (Vec3, Vec3) {
    let along = along.clamp(0.0, 1.0);
    let a = around_deg.to_radians();
    let form = Form::of(kind, p);
    match &form {
        Form::Lathe { stations, square } => {
            let (y0, y1) = (stations[0].0, stations[stations.len() - 1].0);
            let y = y0 + (y1 - y0) * along;
            let r = lathe_radius(stations, y) * square_radius(a, *square);
            // Slope of the profile tilts the normal.
            let dy = (y1 - y0).abs().max(1e-3) * 0.02;
            let dr = lathe_radius(stations, y + dy) - lathe_radius(stations, y - dy);
            let dir = Vec3::new(a.cos(), 0.0, -a.sin());
            let n = (dir * (2.0 * dy) - Vec3::Y * dr).normalize_or(dir);
            (dir * r + Vec3::Y * y, n)
        }
        Form::Box { center, half } => {
            let z = center.z - half.z + 2.0 * half.z * along;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            // Ray from the centre line to the box side.
            let tx = if d.x.abs() > 1e-4 {
                half.x / d.x.abs()
            } else {
                f32::MAX
            };
            let ty = if d.y.abs() > 1e-4 {
                half.y / d.y.abs()
            } else {
                f32::MAX
            };
            let t = tx.min(ty);
            let n = if tx < ty {
                Vec3::X * d.x.signum()
            } else {
                Vec3::Y * d.y.signum()
            };
            (Vec3::new(center.x + d.x * t, center.y + d.y * t, z), n)
        }
        Form::Hull(h) => {
            let s = along;
            let (chine_half, keel, chine, deck_half) = hull_section(h, s);
            let z = h.z(s);
            let side = if a.cos() >= 0.0 { 1.0 } else { -1.0 };
            let sn = a.sin();
            if sn > 0.5 {
                // Deck.
                (
                    Vec3::new(side * deck_half * a.cos().abs(), h.depth, z),
                    Vec3::Y,
                )
            } else if sn < -0.5 {
                // Bottom: between keel and chine.
                let t = a.cos().abs();
                let x = chine_half * t;
                let y = keel + (chine - keel) * t;
                let n =
                    Vec3::new(side * (chine - keel), -chine_half, 0.0).normalize_or(Vec3::NEG_Y);
                (Vec3::new(side * x, y, z), n)
            } else {
                let t = (sn + 0.5).clamp(0.0, 1.0);
                let x = chine_half + (deck_half - chine_half) * t;
                let y = chine + (h.depth - chine) * t;
                (Vec3::new(side * x, y, z), Vec3::X * side)
            }
        }
        Form::Panel { .. } => {
            let c = form.panel_corners();
            let le = c[0].lerp(c[3], along);
            let te = c[1].lerp(c[2], along);
            let mid = le.lerp(te, 0.4);
            let chord = (le - te).length();
            let span_dir = (c[3] - c[0]).normalize_or(Vec3::X);
            let chord_dir = (le - te).normalize_or(Vec3::NEG_Z);
            let n_up = chord_dir.cross(span_dir).normalize_or(Vec3::Y);
            let n_up = if n_up.y < 0.0 && n_up.x.abs() < 0.9 {
                -n_up
            } else {
                n_up
            };
            let t = form.panel_thickness() * 0.5 * chord / form_root(&form).max(1e-3);
            let up_side = a < PI;
            let n = if up_side { n_up } else { -n_up };
            (mid + n * t, n)
        }
        Form::Wheel { radius, width } => {
            let d = Vec3::new(0.0, a.sin(), -a.cos());
            (Vec3::new(width * along, 0.0, 0.0) + d * *radius, d)
        }
        Form::Loft(l) => l.surface(along, around_deg),
    }
}

fn form_root(f: &Form) -> f32 {
    match f {
        Form::Panel { root, .. } => *root,
        _ => 1.0,
    }
}

/// The rotation that seats `child_node` against a parent node whose outward normal is
/// `parent_normal` (both in the parent's frame), then turns the child by `extra`.
pub fn seat(child_node: &Node, parent_normal: Vec3, extra: Quat, axial: bool) -> Quat {
    let from = child_node.normal.normalize_or(Vec3::NEG_Y);
    let to = (-parent_normal).normalize_or(Vec3::Y);
    let arc = |from: Vec3, to: Vec3| {
        if from.dot(to) < -0.9999 {
            // Opposite: half a turn about the part's own up (or, for up and down nodes,
            // its Z), so side nodes keep the part upright.
            let axis = if from.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
            Quat::from_axis_angle(axis, PI)
        } else {
            Quat::from_rotation_arc(from, to)
        }
    };
    // On a skin that slopes along the parent's axis (a tapering tail cone, a nose), one
    // shortest turn from the node's normal to the skin's would twist the part about the
    // normal: a fin on a tail cone would come out yawed and fly crabwise. Seat it square
    // to the axis first, then tilt it with the slope (a turn about the skin's tangent
    // round the parent, which leans the part fore or aft without yawing it).
    // `axial`: the parent is a body of revolution or a loft along its +Y.
    let flat = Vec3::new(to.x, 0.0, to.z);
    let align = if axial && flat.length() > 0.3 {
        let flat = flat.normalize();
        Quat::from_rotation_arc(flat, to) * arc(from, flat)
    } else {
        arc(from, to)
    };
    align * extra
}

/// Everything a placed part needs from its design part: kind and filled-in params.
pub fn params_of(part: &Part) -> Params {
    part.all_params()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    #[test]
    fn nose_profiles_start_full_and_end_at_a_point() {
        for shape in 0..4 {
            assert!(
                (nose_profile(shape, 0.0, 2.5) - 1.0).abs() < 0.02,
                "{shape}"
            );
            assert!(nose_profile(shape, 1.0, 2.5) < 0.05, "{shape}");
            // Monotone toward the tip.
            let mut last = 2.0;
            for k in 0..=20 {
                let r = nose_profile(shape, k as f32 / 20.0, 2.5);
                assert!(r <= last + 1e-4, "{shape} {k}");
                last = r;
            }
        }
    }

    #[test]
    fn lathe_volume_of_a_cylinder() {
        let p = Part::new(PartKind::Tank)
            .with("length", 10.0)
            .with("radius", 2.0)
            .all_params();
        let v = Form::of(PartKind::Tank, &p).volume();
        assert!((v - PI * 4.0 * 10.0).abs() < 0.01, "{v}");
    }

    #[test]
    fn a_box_hull_would_displace_its_volume() {
        // Deadrise 0 and no flare: sections are nearly rectangular amidships.
        let h = HullShape {
            length: 10.0,
            beam: 3.0,
            depth: 1.5,
            deadrise: 0.0,
            flare: 0.0,
            planing: true,
        };
        let (v_half, c, iwp) = h.displaced(0.75);
        let (v_full, _, _) = h.displaced(1.5);
        assert!(v_half > 0.0 && v_full > v_half * 1.6, "{v_half} {v_full}");
        assert!(c.y > 0.0 && c.y < 0.75);
        assert!(iwp > 0.0);
        // Less than the bounding box.
        assert!(v_full < 10.0 * 3.0 * 1.5);
    }

    #[test]
    fn surface_points_sit_on_the_skin() {
        let p = Part::new(PartKind::Tank)
            .with("length", 4.0)
            .with("radius", 1.0)
            .all_params();
        let (pt, n) = surface(PartKind::Tank, &p, 0.5, 90.0);
        assert!((pt - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-3, "{pt}");
        assert!((n - Vec3::NEG_Z).length() < 1e-3, "{n}");
        let car = Part::new(PartKind::CarBody).all_params();
        let (pt, n) = surface(PartKind::CarBody, &car, 0.5, 90.0);
        assert!(n.y > 0.9 && pt.y > 1.0);
    }

    #[test]
    fn seat_turns_the_child_node_against_the_parent() {
        let child = node("bottom", Vec3::ZERO, Vec3::NEG_Y, 1.0);
        let q = seat(&child, Vec3::NEG_Y, Quat::IDENTITY, true);
        assert!((q * Vec3::NEG_Y - Vec3::Y).length() < 1e-4);
    }
}
