//! The air on a capsule coming home heat shield first: modified Newtonian flow over the
//! shield's spherical face and the conical afterbody behind it.
//!
//! In hypersonic flow the air meeting a surface loses the speed along its normal, so the
//! pressure there is `Cp = Cp_max · sin²δ` (Lees' modified Newtonian theory), with `δ` the
//! angle between the surface and the flow, and none at all on the faces turned away. Summed
//! over the face, panel by panel and each at its own place, it gives the capsule its drag,
//! its lift at an angle to the air and the moment that turns it: a capsule whose centre of
//! mass sits off its axis trims at an angle where that moment is zero, and flies with its
//! lift. Apollo's command module carried its centre of mass about 0.14 m off the axis and
//! 1.04 m up from the shield, trimmed about 20° off the wind and flew home at a lift-to-drag
//! of 0.30 (NASA SP-4029; MIT IL R-532); this theory gives 0.30 with 0.115 m. The face's normals all pass through the sphere's
//! centre, so its whole push does too: lift comes from the face tilting, not from a lever.
//!
//! The axial coefficient is scaled to [`super::blunt_cd`] at each Mach number (measured
//! drag, which the expansion round the shoulder lowers below Newtonian theory's), keeping the
//! theory's change with angle.

#[cfg(test)]
use engine_core::math::Quat;
use engine_core::math::Vec3;

use super::design::{HeatShieldSpec, PartSpec};

/// Stagnation pressure coefficient behind a hypersonic normal shock (γ = 1.4, high Mach).
pub const CP_MAX: f32 = 1.84;

/// Rings and slices of the shield's face.
const FACE_RINGS: usize = 10;
/// Rings of the afterbody's cone.
const CONE_RINGS: usize = 4;
/// Slices round the axis.
const SLICES: usize = 24;

/// One surface panel, in the part's axes: centre, outward normal, area (m²).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panel {
    pub at: Vec3,
    pub normal: Vec3,
    pub area: f32,
}

/// Height of the shield's spherical face over its rim, m.
pub fn face_depth(p: &PartSpec, s: &HeatShieldSpec) -> f32 {
    let rb = p.radius_m;
    let rn = s.nose_radius_m.max(rb * 1.001);
    rn - (rn * rn - rb * rb).sqrt()
}

/// The shield's face (a spherical cap of the shield's radius over the part's bottom, its
/// apex at the part's bottom, facing −Y) and the cone from its rim to the part's top.
pub fn panels(p: &PartSpec, s: &HeatShieldSpec) -> Vec<Panel> {
    let mut out = Vec::with_capacity((FACE_RINGS + CONE_RINGS) * SLICES);
    let rb = p.radius_m;
    let rn = s.nose_radius_m.max(rb * 1.001);
    let bottom = -0.5 * p.length_m;
    let center = Vec3::new(0.0, bottom + rn, 0.0);
    let theta_max = (rb / rn).asin();
    let dphi = std::f32::consts::TAU / SLICES as f32;
    for i in 0..FACE_RINGS {
        let t0 = theta_max * i as f32 / FACE_RINGS as f32;
        let t1 = theta_max * (i + 1) as f32 / FACE_RINGS as f32;
        let t = 0.5 * (t0 + t1);
        let area = rn * rn * (t0.cos() - t1.cos()) * dphi;
        for j in 0..SLICES {
            let phi = (j as f32 + 0.5) * dphi;
            let normal = Vec3::new(t.sin() * phi.cos(), -t.cos(), t.sin() * phi.sin());
            out.push(Panel {
                at: center + normal * rn,
                normal,
                area,
            });
        }
    }
    // The afterbody: a cone from the face's rim up to the part's top radius.
    let rim_y = center.y - rn * theta_max.cos();
    let top_y = 0.5 * p.length_m;
    let rt = p.top_radius();
    let height = (top_y - rim_y).max(1e-3);
    let slant = (height * height + (rb - rt) * (rb - rt)).sqrt();
    // Outward normal: radial, leaning up as the cone narrows.
    let (nr, ny) = (height / slant, (rb - rt) / slant);
    for i in 0..CONE_RINGS {
        let f = (i as f32 + 0.5) / CONE_RINGS as f32;
        let r = rb + (rt - rb) * f;
        let y = rim_y + height * f;
        let area = r * dphi * slant / CONE_RINGS as f32;
        for j in 0..SLICES {
            let phi = (j as f32 + 0.5) * dphi;
            let (c, s) = (phi.cos(), phi.sin());
            out.push(Panel {
                at: Vec3::new(r * c, y, r * s),
                normal: Vec3::new(nr * c, ny, nr * s),
                area,
            });
        }
    }
    out
}

/// Newtonian pressure coefficient on a panel moving along `dir` (unit, the part's axes):
/// the panels facing the way it moves take the air.
fn cp(panel: &Panel, dir: Vec3) -> f32 {
    let c = panel.normal.dot(dir);
    if c > 0.0 { CP_MAX * c * c } else { 0.0 }
}

/// Newtonian axial force coefficient heat shield first, straight into the air (referenced to
/// `area`): what [`super::blunt_cd`] scales.
pub fn axial_coefficient(panels: &[Panel], area: f32) -> f32 {
    let dir = Vec3::NEG_Y;
    let f: f32 = panels
        .iter()
        .map(|p| cp(p, dir) * p.area * -p.normal.y)
        .sum();
    f / area.max(1e-6)
}

/// Force on each panel per unit dynamic pressure (N/Pa = m²), moving along `dir` (unit, the
/// part's axes): `(where, force)`.
pub fn panel_forces(panels: &[Panel], dir: Vec3) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
    panels.iter().filter_map(move |p| {
        let k = cp(p, dir) * p.area;
        (k > 0.0).then(|| (p.at, -p.normal * k))
    })
}

/// Total force and moment about `about` per unit dynamic pressure, moving along `dir`.
pub fn totals(panels: &[Panel], dir: Vec3, about: Vec3) -> (Vec3, Vec3) {
    panel_forces(panels, dir).fold((Vec3::ZERO, Vec3::ZERO), |(f, m), (at, df)| {
        (f + df, m + (at - about).cross(df))
    })
}

/// How a capsule flies at its trim: where the air comes from and where its lift points, in
/// the part's axes, and how hard (per unit dynamic pressure, Newtonian).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trim {
    /// Angle between the axis and the way it moves, radians.
    pub alpha: f32,
    /// The way it moves through the air (unit, part axes; heat shield first is near −Y).
    pub moving: Vec3,
    /// Its lift (unit, part axes, square to `moving`).
    pub lift_dir: Vec3,
    /// Drag per unit dynamic pressure at trim over the axial force per unit dynamic pressure
    /// straight on (what [`super::blunt_cd`] scales).
    pub drag_ratio: f32,
    pub lift_to_drag: f32,
}

/// The trim of a capsule whose centre of mass is at `com` (part axes): the angle off the
/// wind, toward its centre of mass's side, where the air turns it no more, and stable there.
/// `None` when it has none within 60° (its centre of mass on the axis: it flies straight).
pub fn trim(panels: &[Panel], com: Vec3) -> Option<Trim> {
    let side = Vec3::new(com.x, 0.0, com.z);
    if side.length() < 1e-4 {
        return None;
    }
    let side = side.normalize();
    // Tilting the motion toward −side (the shield's far edge leading) or toward side, about
    // this axis.
    let axis = Vec3::Y.cross(side);
    let moving = |a: f32| side * a.sin() - Vec3::Y * a.cos();
    let moment = |a: f32| totals(panels, moving(a), com).1.dot(axis);
    let steps = 60;
    let mut found = None;
    for k in 0..steps {
        let (a0, a1) = (
            -1.05 + 2.1 * k as f32 / steps as f32,
            -1.05 + 2.1 * (k + 1) as f32 / steps as f32,
        );
        let (m0, m1) = (moment(a0), moment(a1));
        if m0.signum() != m1.signum() {
            let (mut lo, mut hi) = (a0, a1);
            for _ in 0..40 {
                let mid = 0.5 * (lo + hi);
                if moment(mid).signum() == m0.signum() {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let a = 0.5 * (lo + hi);
            // The trim nearest straight on (the one a capsule settles in from there).
            if found.is_none_or(|b: f32| a.abs() < b.abs()) && a.abs() > 1e-3 {
                found = Some(a);
            }
        }
    }
    let a = found?;
    let d = moving(a);
    let (f, _) = totals(panels, d, com);
    let drag = -f.dot(d);
    let lift = f + d * drag;
    let area_axial = panels
        .iter()
        .map(|p| cp(p, Vec3::NEG_Y) * p.area * -p.normal.y)
        .sum::<f32>();
    Some(Trim {
        alpha: a.abs(),
        moving: d,
        lift_dir: lift.normalize_or(Vec3::ZERO),
        drag_ratio: drag / area_axial.max(1e-6),
        lift_to_drag: lift.length() / drag.max(1e-6),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Apollo's command module as the heavy launcher carries it.
    fn apollo() -> (PartSpec, HeatShieldSpec) {
        let cm = super::super::presets::heavy_reference()
            .parts
            .into_iter()
            .find(|p| p.heat_shield.is_some())
            .unwrap();
        let s = cm.heat_shield.clone().unwrap();
        (cm, s)
    }

    /// Moving at `alpha` (radians) off the axis, heat shield first, tilted in the X–Y plane.
    fn dir(alpha: f32) -> Vec3 {
        Vec3::new(alpha.sin(), -alpha.cos(), 0.0)
    }

    #[test]
    fn a_flat_on_cap_gets_newtons_axial_force() {
        // A spherical cap of base radius b on a sphere of radius R, straight on:
        // C_A = Cp_max (1 − (b/R)²/2).
        let (cm, s) = apollo();
        let p = panels(&cm, &s);
        let area = std::f32::consts::PI * cm.radius_m * cm.radius_m;
        let ca = axial_coefficient(&p, area);
        let b = cm.radius_m / s.nose_radius_m;
        let exact = CP_MAX * (1.0 - 0.5 * b * b);
        assert!((ca - exact).abs() < 0.01 * exact, "{ca} against {exact}");
    }

    #[test]
    fn the_face_pushes_through_its_sphere_s_centre() {
        let (cm, s) = apollo();
        let p = panels(&cm, &s);
        let center = Vec3::new(0.0, -0.5 * cm.length_m + s.nose_radius_m, 0.0);
        let face: Vec<Panel> = p.iter().copied().filter(|q| q.normal.y < -0.5).collect();
        let (mut f, mut m) = (Vec3::ZERO, Vec3::ZERO);
        for q in &face {
            let k = cp(q, dir(0.3)) * q.area;
            f += -q.normal * k;
            m += (q.at - center).cross(-q.normal * k);
        }
        assert!(
            m.length() < 1e-3 * f.length(),
            "moment {m:?} for force {f:?}"
        );
    }

    #[test]
    fn apollo_s_centre_of_mass_trims_it_near_20_degrees_at_a_lift_to_drag_of_0_3() {
        let (cm, s) = apollo();
        let p = panels(&cm, &s);
        let t = trim(&p, cm.mass_offset_m).expect("a trim");
        println!(
            "trim {:.1}°, L/D {:.3}, drag ratio {:.3}, moving {:?}, lift {:?}",
            t.alpha.to_degrees(),
            t.lift_to_drag,
            t.drag_ratio,
            t.moving,
            t.lift_dir
        );
        assert!((15.0..25.0).contains(&t.alpha.to_degrees()), "{t:?}");
        assert!((0.28..0.32).contains(&t.lift_to_drag), "{t:?}");
        // No moment there, and turned back when tilted (the motion swung toward the lift
        // turns it back toward trim).
        let m = |d: Vec3| totals(&p, d.normalize(), cm.mass_offset_m).1;
        assert!(m(t.moving).length() < 1e-3);
        let axis = t.moving.cross(t.lift_dir);
        let tilt = |a: f32| Quat::from_axis_angle(axis, a) * t.moving;
        assert!(
            m(tilt(0.05)).dot(axis) * m(tilt(-0.05)).dot(axis) < 0.0,
            "unstable"
        );
        // An axisymmetric capsule has no trim.
        assert!(trim(&p, Vec3::new(0.0, -0.7, 0.0)).is_none());
    }
}
