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

use super::design::{HeatShieldSpec, PartSpec, RocketDesign};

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
    let rb = base_radius(p);
    let rn = s.nose_radius_m.max(rb * 1.001);
    rn - (rn * rn - rb * rb).sqrt()
}

/// The shield's face (a spherical cap of the shield's radius over the part's bottom, its
/// apex at the part's bottom, facing −Y) and the cone from its rim to the part's top.
pub fn panels(p: &PartSpec, s: &HeatShieldSpec) -> Vec<Panel> {
    let mut out = face(p, s);
    out.extend(afterbody(p, s));
    out
}

/// The panels of a piece flying heat shield first, in the axes of its shield part (the
/// lowest shielded part, [`super::flight::shield_part`]): that part's face and, when a
/// capsule with a shield of its own sits on a separate heat-shield part, the capsule's cone
/// above it (else the shield part's own). Also the capsule's slot, whose air this covers.
pub fn of_piece(
    design: &RocketDesign,
    parts: &[usize],
) -> Option<(usize, Option<usize>, Vec<Panel>)> {
    let i = super::flight::shield_part(design, parts)?;
    let p = &design.parts[i];
    let s = p.heat_shield.as_ref()?;
    let down = p.rotation * Vec3::NEG_Y;
    let low = |j: usize| design.parts[j].position.dot(down);
    let above = parts
        .iter()
        .copied()
        .filter(|&j| j != i && design.parts[j].heat_shield.is_some())
        .max_by(|&a, &b| low(a).total_cmp(&low(b)));
    let mut out = face(p, s);
    match above {
        // The capsule's side: a cone from the shield's rim to the capsule's top.
        Some(j) => {
            let q = &design.parts[j];
            let (rb, rim_y) = rim(p, s);
            let top = p.rotation.inverse()
                * (q.position + q.rotation * (Vec3::Y * (0.5 * q.length_m)) - p.position);
            out.extend(cone(rb, rim_y, q.top_radius(), top.y));
        }
        None => out.extend(afterbody(p, s)),
    }
    Some((i, above, out))
}

/// The shield's face: a spherical cap over the part's bottom, facing −Y.
pub fn face(p: &PartSpec, s: &HeatShieldSpec) -> Vec<Panel> {
    let mut out = Vec::with_capacity(FACE_RINGS * SLICES);
    let rb = base_radius(p);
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
    out
}

/// The afterbody: a cone from the face's rim up to the part's top radius.
pub fn afterbody(p: &PartSpec, s: &HeatShieldSpec) -> Vec<Panel> {
    let (rb, rim_y) = rim(p, s);
    cone(rb, rim_y, p.top_radius(), 0.5 * p.length_m)
}

/// The radius of a shield's face: the part's widest end (a shield drawn from a point at its
/// apex out to its rim is as wide as its top).
pub fn base_radius(p: &PartSpec) -> f32 {
    p.radius_m.max(p.top_radius())
}

/// The face's rim: its radius and height in the part's axes.
fn rim(p: &PartSpec, s: &HeatShieldSpec) -> (f32, f32) {
    let rb = base_radius(p);
    let rn = s.nose_radius_m.max(rb * 1.001);
    let center_y = -0.5 * p.length_m + rn;
    let theta_max = (rb / rn).asin();
    (rb, center_y - rn * theta_max.cos())
}

/// A cone round the Y axis from radius `rb` at height `y0` up to `rt` at `y1`, its normals
/// outward (leaning up as it narrows).
fn cone(rb: f32, y0: f32, rt: f32, y1: f32) -> Vec<Panel> {
    let mut out = Vec::with_capacity(CONE_RINGS * SLICES);
    let dphi = std::f32::consts::TAU / SLICES as f32;
    let height = (y1 - y0).max(1e-3);
    let slant = (height * height + (rb - rt) * (rb - rt)).sqrt();
    let (nr, ny) = (height / slant, (rb - rt) / slant);
    for i in 0..CONE_RINGS {
        let f = (i as f32 + 0.5) / CONE_RINGS as f32;
        let r = rb + (rt - rb) * f;
        let y = y0 + height * f;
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

// ---------------------------------------------------------------- heating

/// A blunt shield's effective nose radius for stagnation-point heating, from its face's
/// radius of curvature and its base radius. A truncated sphere turns the flow at its edge
/// sooner than a whole sphere would, which steepens the velocity gradient at its centre:
/// Apollo's (a 4.69 m face, 1.96 m base radius) heated as a sphere of "almost twice the base
/// radius" (NASA TFAWS 2012 aerothermodynamics course, slide 21; Zoby and Sullivan 1966).
pub fn effective_radius(face_radius_m: f32, base_radius_m: f32) -> f32 {
    face_radius_m.min(2.0 * base_radius_m)
}

/// The radius the glowing shock layer of a shield is worked out for, in base radii: Lee and
/// Goodrich took Apollo's standoff as a 10 ft sphere's (NASA TN D-6792, 1972), 1.56 of its
/// base radii.
pub const RADIATING_RADIUS_OF_BASE: f32 = 3.048 / 1.956;

/// Altitudes (km) and freestream densities (kg/m³) of the radiative heating table.
const RAD_RHO: [f32; 4] = [6.3137e-4, 3.0592e-4, 1.4713e-4, 6.6593e-5];
/// Velocities of the table, km/s.
const RAD_V: [f32; 8] = [9.0, 9.5, 10.0, 11.0, 12.0, 14.0, 16.0, 18.0];
/// Nose radii of the table, m.
const RAD_R: [f32; 3] = [1.0, 2.3, 5.0];
/// Equilibrium stagnation-point radiative heating of air, MW/m², by density (54, 60, 66 and
/// 72 km), velocity and nose radius: Sutton and Hartung, "Equilibrium Radiative Heating
/// Tables for Earth Entry", NASA TM-102652 (1990), tables 5 to 8.
const RAD_Q: [[[f32; 3]; 8]; 4] = [
    [
        [1.632e-1, 3.062e-1, 5.744e-1],
        [6.268e-1, 1.029, 1.651],
        [2.239, 3.293, 4.707],
        [9.059, 12.15, 15.98],
        [20.24, 25.92, 32.70],
        [54.47, 69.61, 85.32],
        [108.3, 129.1, 154.1],
        [164.6, 200.0, 234.4],
    ],
    [
        [5.156e-2, 9.884e-2, 1.822e-1],
        [2.470e-1, 4.021e-1, 6.324e-1],
        [9.077e-1, 1.360, 1.940],
        [3.822, 5.196, 6.784],
        [8.765, 11.30, 14.11],
        [24.72, 29.69, 37.20],
        [48.54, 55.10, 68.10],
        [79.27, 91.70, 100.5],
    ],
    [
        [1.484e-2, 3.010e-2, 5.611e-2],
        [9.651e-2, 1.612e-1, 2.503e-1],
        [3.497e-1, 5.428e-1, 7.805e-1],
        [1.511, 2.148, 2.845],
        [3.585, 4.810, 6.056],
        [10.65, 13.23, 15.60],
        [21.81, 25.59, 30.50],
        [36.67, 41.25, 47.60],
    ],
    [
        [3.759e-3, 7.889e-3, 1.550e-2],
        [3.176e-2, 5.744e-2, 9.484e-2],
        [1.207e-1, 1.965e-1, 2.939e-1],
        [5.131e-1, 7.794e-1, 1.082],
        [1.252, 1.804, 2.382],
        [3.947, 5.270, 6.465],
        [8.453, 10.66, 12.39],
        [14.59, 17.73, 20.48],
    ],
];

/// Where `x` falls between neighbours of `xs` (ascending): the lower index and the fraction
/// past it, extrapolating from the end pairs.
fn bracket(xs: &[f32], x: f32) -> (usize, f32) {
    let i = xs
        .windows(2)
        .position(|w| x <= w[1])
        .unwrap_or(xs.len() - 2);
    (i, (x - xs[i]) / (xs[i + 1] - xs[i]))
}

/// Log-linear interpolation between `a` and `b`.
fn log_lerp(a: f32, b: f32, f: f32) -> f32 {
    (a.ln() + (b.ln() - a.ln()) * f).exp()
}

/// Heating of the shield's face by the light of the glowing shock layer in front of it,
/// W/m², at freestream density `rho` (kg/m³) and airspeed `v` (m/s), for a shock layer of
/// radius `radius_m`: the equilibrium table ([`RAD_Q`]), interpolated in the logarithms of
/// density, radius and heating, then cooled by the energy the gas radiates away (Tauber and
/// Wakefield's coupling, 1 + 3.45 Γ^0.7 for air, Γ = 2 q / ρ v³). Under 9 km/s it falls away
/// as the table's first steps do, and below 8 km/s there is none worth counting.
pub fn radiative_flux(rho: f32, v: f32, radius_m: f32) -> f32 {
    let kms = v / 1000.0;
    if rho <= 0.0 || kms < 8.0 {
        return 0.0;
    }
    let (ri, rf) = bracket(&RAD_R.map(f32::ln), radius_m.max(0.1).ln());
    let (vi, vf) = bracket(&RAD_V, kms);
    let at = |h: usize| {
        let row = |k: usize| log_lerp(RAD_Q[h][k][ri], RAD_Q[h][k][ri + 1], rf);
        log_lerp(row(vi), row(vi + 1), vf)
    };
    // Density falls with the table's rows: bracket in -ln ρ.
    let (hi, hf) = bracket(&RAD_RHO.map(|r| -r.ln()), -rho.ln());
    let q = log_lerp(at(hi), at(hi + 1), hf) * 1.0e6;
    if !q.is_finite() {
        return 0.0;
    }
    let gamma = 2.0 * q / (rho * v * v * v);
    q / (1.0 + 3.45 * gamma.max(0.0).powf(0.7))
}

#[cfg(test)]
mod heating_tests {
    use super::*;

    #[test]
    fn radiative_heating_reads_the_table_and_cools_by_coupling() {
        // 60 km, 11 km/s, a 2.3 m shock layer: 5.196 MW/m² in the table, less the energy the
        // gas radiates away (Γ = 2q/ρv³).
        let (rho, v) = (3.0592e-4f32, 11_000.0f32);
        let table = 5.196e6f32;
        let gamma = 2.0 * table / (rho * v * v * v);
        let want = table / (1.0 + 3.45 * gamma.powf(0.7));
        let got = radiative_flux(rho, v, 2.3);
        assert!((got / want - 1.0).abs() < 1e-3, "{got} against {want}");
        // Between the table's rows and columns it moves smoothly, and it grows with speed,
        // density and the shock layer's size.
        assert!(radiative_flux(rho, 10_500.0, 3.0) < radiative_flux(rho, 11_000.0, 3.0));
        assert!(radiative_flux(2.0e-4, v, 3.0) < radiative_flux(rho, v, 3.0));
        assert!(radiative_flux(rho, v, 2.3) < radiative_flux(rho, v, 3.0));
        // A return from low orbit (7.8 km/s) has none; nor has the vacuum.
        assert_eq!(radiative_flux(rho, 7_800.0, 3.0), 0.0);
        assert_eq!(radiative_flux(0.0, v, 3.0), 0.0);
    }

    #[test]
    fn apollo_heats_as_a_sphere_twice_its_base_radius() {
        assert!((effective_radius(4.69, 1.956) - 3.912).abs() < 1e-3);
        // A hemisphere is its own radius.
        assert_eq!(effective_radius(1.0, 1.0), 1.0);
    }
}
