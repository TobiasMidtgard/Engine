//! Propellers and ship screws: one rotor model in any medium.
//!
//! Blade-element momentum theory (Glauert; see Wikipedia "Blade element momentum theory" and
//! MIT 2.611 for the marine side): the disc is cut into rings; in each, the blade section
//! sees the axial speed plus the induced inflow and the blade's own rotation, makes lift and
//! drag from its angle of attack, and the ring's momentum balance sets the inflow. Prandtl's
//! tip loss closes the edges. The same rotor in air and water differs only by the medium:
//! density (thrust), viscosity (section drag through the Reynolds number), compressibility in
//! air (Prandtl-Glauert lift rise, drag rise toward Mach 1 at the tips) and cavitation in
//! water (Burrill's limit on blade loading against the cavitation number).
//!
//! Results come out as the usual coefficients against the advance ratio J = V / (n D):
//! thrust T = CT ρ n² D⁴ and power P = CP ρ n³ D⁵ (n in rev/s), so a [`RotorMap`] made once
//! serves every density; [`RotorMap::operate`] finds the shaft speed an engine's power can
//! turn and the thrust that gives.

use super::{FluidKind, Medium, skin_friction};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// A rotor's shape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rotor {
    /// Diameter, m.
    pub diameter: f32,
    /// Number of blades.
    pub blades: u32,
    /// Geometric pitch over diameter (advance per turn at the blade's zero-lift line / D):
    /// about 0.6-1.2 for propellers, 0.8-1.4 for screws.
    pub pitch_ratio: f32,
    /// Blade area over disc area: 0.05-0.12 for propellers, 0.4-1.0 for screws.
    pub area_ratio: f32,
    /// Hub diameter over diameter.
    pub hub_ratio: f32,
}

impl Default for Rotor {
    fn default() -> Self {
        Self {
            diameter: 1.9,
            blades: 2,
            pitch_ratio: 0.75,
            area_ratio: 0.08,
            hub_ratio: 0.15,
        }
    }
}

/// One operating point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Thrust, N.
    pub thrust: f32,
    /// Shaft torque, N·m.
    pub torque: f32,
    /// Shaft power, W.
    pub power: f32,
    /// Propulsive efficiency T·V / P.
    pub efficiency: f32,
    /// Helical tip speed over the speed of sound (air).
    pub tip_mach: f32,
    /// Fraction of the thrust lost to cavitation (water), 0..1.
    pub cavitation: f32,
}

const RINGS: usize = 14;

impl Rotor {
    /// Thrust, torque and power at axial speed `v` (m/s) and shaft speed `rpm` in `medium`.
    pub fn point(&self, medium: &Medium, v: f32, rpm: f32) -> Point {
        let n = rpm.max(1.0) / 60.0;
        let omega = 2.0 * PI * n;
        let r_tip = self.diameter * 0.5;
        let r_hub = (self.hub_ratio * r_tip).max(0.02 * r_tip);
        let b = self.blades.max(1) as f32;
        // Mean chord from the blade area ratio, tapering toward the tip.
        let mean_chord = self.area_ratio * PI * r_tip * r_tip / (b * (r_tip - r_hub).max(1e-3));
        let pitch = self.pitch_ratio * self.diameter;
        let dr = (r_tip - r_hub) / RINGS as f32;
        let (mut thrust, mut torque) = (0.0f32, 0.0f32);
        let water = medium.kind == FluidKind::Water;
        for k in 0..RINGS {
            let r = r_hub + (k as f32 + 0.5) * dr;
            let x = r / r_tip;
            let chord = mean_chord * (1.25 - 0.5 * x).max(0.3) * if x > 0.9 { 0.8 } else { 1.0 };
            // Blade angle from the geometric pitch.
            let beta = (pitch / (2.0 * PI * r)).atan();
            let sigma = b * chord / (2.0 * PI * r);
            let (mut a, mut ap) = (0.3f32, 0.01f32);
            let mut ct_ring = 0.0;
            let mut cq_ring = 0.0;
            // Induced speeds are a × v_ref: the flight speed, or a share of the tip speed when
            // standing still (static thrust).
            let moving = v.abs() > 0.05 * omega * r_tip;
            let v_ref = if moving {
                v.abs()
            } else {
                0.05 * omega * r_tip
            };
            for _ in 0..40 {
                let va = v + a * v_ref;
                let vt = omega * r * (1.0 - ap);
                let phi = va.atan2(vt.max(1e-3));
                let w2 = va * va + vt * vt;
                let w = w2.sqrt();
                let alpha = beta - phi;
                let (cl, cd) = section(alpha, medium, w, chord);
                // Prandtl tip loss.
                let f_tip = {
                    let s = phi.sin().abs().max(1e-3);
                    let e = (-(b * 0.5) * (r_tip - r) / (r * s)).exp();
                    (2.0 / PI) * e.clamp(0.0, 1.0).acos()
                }
                .max(0.05);
                let cn = cl * phi.cos() - cd * phi.sin();
                let ctan = cl * phi.sin() + cd * phi.cos();
                // Ring thrust and torque per unit radius from the blade sections.
                let dt = 0.5 * medium.density * w2 * b * chord * cn;
                let dq = 0.5 * medium.density * w2 * b * chord * ctan * r;
                ct_ring = dt;
                cq_ring = dq;
                // Momentum: dT = 4π r ρ V² (1+a) a F (with a static-thrust form at V≈0).
                let k_a = sigma * cn * w2 / (4.0 * f_tip * v_ref * v_ref);
                let a_new = if moving {
                    // (1+a) a = k_a → a = (−1 + √(1 + 4 k_a)) / 2
                    0.5 * (-1.0 + (1.0 + 4.0 * k_a.max(-0.2)).sqrt())
                } else {
                    // Hover/bollard: induced speed vi = √(dT / (4π r ρ F dr·…)), as a ratio.
                    let vi = (dt.max(0.0) / (4.0 * PI * r * medium.density * f_tip)).sqrt();
                    vi / v_ref
                };
                let ap_new =
                    sigma * ctan * w2 / (4.0 * f_tip * (omega * r).powi(2)).max(1e-6) * 0.5;
                a = 0.5 * a + 0.5 * a_new.clamp(-0.4, 4.0);
                ap = 0.5 * ap + 0.5 * ap_new.clamp(-0.2, 0.5);
                let _ = w;
            }
            thrust += ct_ring * dr;
            torque += cq_ring * dr;
        }
        let power = torque * omega;
        let tip = (v * v + (omega * r_tip).powi(2)).sqrt();
        // Cavitation (water): Burrill's 5 % back-cavitation line, τc ≈ 0.28 (σ − 0.03)^0.57,
        // with σ and τc at 0.7 R. Above it the sheet spreads and thrust stops rising.
        let mut lost = 0.0;
        if water {
            let v07 = (v * v + (0.7 * omega * r_tip).powi(2)).sqrt();
            let area = self.area_ratio * PI * r_tip * r_tip * (1.067 - 0.229 * self.pitch_ratio);
            let q07 = medium.dynamic_pressure(v07);
            // Static head at the shaft (≈ medium.pressure) over the local dynamic pressure.
            let sigma07 = (medium.pressure - medium.vapour_pressure) / q07.max(1e-3);
            let tau_max = 0.28 * (sigma07 - 0.03).max(0.0).powf(0.57) * 1.6;
            let t_max = tau_max * area * q07;
            if thrust > t_max && thrust > 0.0 {
                lost = 1.0 - t_max / thrust;
                thrust = t_max;
            }
        }
        Point {
            thrust,
            torque,
            power,
            efficiency: if power > 1.0 {
                (thrust * v / power).clamp(0.0, 1.0)
            } else {
                0.0
            },
            tip_mach: if water {
                0.0
            } else {
                tip / medium.speed_of_sound.max(1.0)
            },
            cavitation: lost.clamp(0.0, 1.0),
        }
    }

    /// The shaft speed (rpm, at most `max_rpm`) at which this rotor absorbs `power_w` at
    /// axial speed `v`, and the operating point there: a fixed-pitch rotor on an engine.
    pub fn matched(&self, medium: &Medium, v: f32, power_w: f32, max_rpm: f32) -> (f32, Point) {
        let top = self.point(medium, v, max_rpm);
        if top.power <= power_w {
            return (max_rpm, top);
        }
        let (mut lo, mut hi) = (max_rpm * 0.02, max_rpm);
        for _ in 0..30 {
            let mid = 0.5 * (lo + hi);
            if self.point(medium, v, mid).power > power_w {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let rpm = 0.5 * (lo + hi);
        (rpm, self.point(medium, v, rpm))
    }
}

/// Lift and drag coefficients of a blade section at angle of attack `alpha` (rad), relative
/// speed `w` and chord `c`: thin-airfoil lift with a soft stall, profile drag from the
/// Reynolds number, a Prandtl-Glauert rise and a drag rise toward Mach 1 in air.
fn section(alpha: f32, medium: &Medium, w: f32, c: f32) -> (f32, f32) {
    // Cambered blade sections lift from about −3° (the pitch is measured to the chord).
    let alpha = alpha + 3f32.to_radians();
    let mach = if medium.kind == FluidKind::Air {
        medium.mach(w)
    } else {
        0.0
    };
    let pg = 1.0 / (1.0 - mach.min(0.9).powi(2)).sqrt();
    let stall = 14f32.to_radians();
    let cl_lin = 2.0 * PI * 0.9 * alpha * pg.min(1.8);
    let cl = if alpha.abs() < stall {
        cl_lin
    } else {
        // Past stall: lift falls toward flat-plate 2 sin α cos α.
        let flat = 2.0 * alpha.sin() * alpha.cos();
        let peak = 2.0 * PI * 0.9 * stall * alpha.signum() * pg.min(1.8);
        let t = ((alpha.abs() - stall) / 10f32.to_radians()).clamp(0.0, 1.0);
        peak * (1.0 - t) + flat * t
    };
    let re = medium.reynolds(w, c);
    let cd0 = 2.0 * skin_friction(re) * 1.25 + 0.002;
    let k = 0.012;
    let stall_drag = if alpha.abs() > stall {
        1.8 * (alpha.sin()).powi(2)
    } else {
        0.0
    };
    let wave = if mach > 0.75 {
        10.0 * (mach - 0.75).powi(2)
    } else {
        0.0
    };
    (cl, cd0 + k * cl * cl + stall_drag + wave)
}

/// A rotor's coefficients against advance ratio, made once and used every step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RotorMap {
    /// The rotor.
    pub rotor: Rotor,
    /// Advance ratios J = V / (n D) of the table rows.
    pub j: Vec<f32>,
    /// Thrust coefficient CT = T / (ρ n² D⁴) per row.
    pub ct: Vec<f32>,
    /// Power coefficient CP = P / (ρ n³ D⁵) per row.
    pub cp: Vec<f32>,
    /// Water (cavitation applies) or air (tip Mach applies).
    pub water: bool,
}

impl RotorMap {
    /// Tabulate `rotor` in `medium` at a typical shaft speed `rpm`.
    pub fn new(rotor: Rotor, medium: &Medium, rpm: f32) -> Self {
        let n = rpm / 60.0;
        let d = rotor.diameter;
        // Coefficients without cavitation (it depends on depth and speed: applied live).
        let mut dry = *medium;
        dry.vapour_pressure = -1e9;
        let mut map = Self {
            rotor,
            water: medium.kind == FluidKind::Water,
            ..Default::default()
        };
        let j_max = rotor.pitch_ratio * 1.25 + 0.1;
        let rows = 24;
        for i in 0..=rows {
            let j = j_max * i as f32 / rows as f32;
            let p = rotor.point(&dry, j * n * d, rpm);
            map.j.push(j);
            map.ct.push(p.thrust / (medium.density * n * n * d.powi(4)));
            map.cp
                .push(p.power / (medium.density * n.powi(3) * d.powi(5)));
        }
        map
    }

    fn at(&self, j: f32) -> (f32, f32) {
        if self.j.is_empty() {
            return (0.0, 0.0);
        }
        let last = self.j.len() - 1;
        if j <= self.j[0] {
            return (self.ct[0], self.cp[0]);
        }
        if j >= self.j[last] {
            return (self.ct[last].min(0.0), self.cp[last].max(0.0));
        }
        let step = self.j[1] - self.j[0];
        let k = (((j - self.j[0]) / step) as usize).min(last - 1);
        let t = (j - self.j[k]) / step;
        (
            self.ct[k] + (self.ct[k + 1] - self.ct[k]) * t,
            self.cp[k] + (self.cp[k + 1] - self.cp[k]) * t,
        )
    }

    /// Thrust (N) and shaft rpm with `power_w` on the shaft, at axial speed `v` in `medium`,
    /// the shaft limited to `max_rpm`. Applies cavitation in water.
    pub fn operate(&self, medium: &Medium, v: f32, power_w: f32, max_rpm: f32) -> (f32, f32) {
        let d = self.rotor.diameter;
        let rho = medium.density.max(1e-6);
        if power_w <= 0.0 || self.j.is_empty() {
            return (0.0, 0.0);
        }
        // Solve P = CP(J) ρ n³ D⁵ with J = V / (n D) for n (fixed point, a few rounds).
        let n_max = max_rpm / 60.0;
        let mut n = n_max * 0.7;
        for _ in 0..12 {
            let (_, cp) = self.at(v / (n * d).max(1e-3));
            let n_new = (power_w / (cp.max(1e-5) * rho * d.powi(5))).cbrt();
            n = (0.5 * n + 0.5 * n_new).clamp(n_max * 0.02, n_max);
        }
        let (ct, _) = self.at(v / (n * d).max(1e-3));
        let mut thrust = ct * rho * n * n * d.powi(4);
        if self.water && thrust > 0.0 {
            let r_tip = d * 0.5;
            let v07 = (v * v + (0.7 * PI * n * d).powi(2)).sqrt();
            let q07 = medium.dynamic_pressure(v07);
            let sigma07 = (medium.pressure - medium.vapour_pressure) / q07.max(1e-3);
            let area = self.rotor.area_ratio
                * PI
                * r_tip
                * r_tip
                * (1.067 - 0.229 * self.rotor.pitch_ratio);
            let tau_max = 0.28 * (sigma07 - 0.03).max(0.0).powf(0.57) * 1.6;
            thrust = thrust.min(tau_max * area * q07);
        }
        (thrust, n * 60.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A light-aircraft propeller (1.9 m, two blades) on 120 kW: about 2.6-3.6 kN static, and
    /// 75-88 % efficient in a 60 m/s climb (typical fixed-pitch numbers).
    #[test]
    fn a_light_aircraft_propeller() {
        let air = Medium::air_sea_level();
        let prop = Rotor::default();
        let (rpm0, s) = prop.matched(&air, 0.0, 120e3, 2700.0);
        let (_, c) = prop.matched(&air, 60.0, 120e3, 2700.0);
        println!(
            "static {:.0} N at {rpm0:.0} rpm; climb {:.0} N, η {:.2}, tip M {:.2}",
            s.thrust, c.thrust, c.efficiency, c.tip_mach
        );
        assert!((2400.0..4000.0).contains(&s.thrust), "static {}", s.thrust);
        assert!((0.7..0.9).contains(&c.efficiency), "η {}", c.efficiency);
    }

    /// The same rotor in water and air at the same shaft speed and advance ratio: thrust in
    /// the density ratio (≈ 830 ×), give or take the Reynolds number's effect on drag.
    #[test]
    fn water_pushes_by_its_density() {
        let air = Medium::air_sea_level();
        let mut deep = Medium::water(15.0, false, 30.0, 101_325.0);
        deep.vapour_pressure = 0.0;
        let r = Rotor {
            diameter: 0.5,
            blades: 3,
            pitch_ratio: 1.0,
            area_ratio: 0.6,
            hub_ratio: 0.2,
        };
        let a = r.point(&air, 2.0, 600.0);
        let w = r.point(&deep, 2.0, 600.0);
        let ratio = w.thrust / a.thrust;
        println!(
            "thrust air {:.2} N, water {:.0} N, ratio {ratio:.0}",
            a.thrust, w.thrust
        );
        assert!((650.0..1000.0).contains(&ratio), "{ratio}");
    }

    /// A small fast screw near the surface cavitates; the same screw deep down does not.
    #[test]
    fn a_shallow_fast_screw_cavitates() {
        let r = Rotor {
            diameter: 0.35,
            blades: 3,
            pitch_ratio: 1.1,
            area_ratio: 0.55,
            hub_ratio: 0.2,
        };
        let shallow = Medium::water(15.0, true, 0.3, 101_325.0);
        let deep = Medium::water(15.0, true, 60.0, 101_325.0);
        let s = r.point(&shallow, 8.0, 4500.0);
        let d = r.point(&deep, 8.0, 4500.0);
        println!(
            "shallow {:.0} N lost {:.2}, deep {:.0} N lost {:.2}",
            s.thrust, s.cavitation, d.thrust, d.cavitation
        );
        assert!(s.cavitation > 0.1, "{}", s.cavitation);
        assert!(d.cavitation < s.cavitation);
    }

    /// The map reproduces the direct calculation at another density.
    #[test]
    fn the_map_matches_the_direct_model() {
        let air = Medium::air_sea_level();
        let prop = Rotor::default();
        let map = RotorMap::new(prop, &air, 2500.0);
        let thin = Medium::air(0.9, 270.0, 70_000.0);
        let (t, rpm) = map.operate(&thin, 40.0, 100e3, 2700.0);
        let p = prop.point(&thin, 40.0, rpm);
        println!(
            "map {t:.0} N at {rpm:.0} rpm, direct {:.0} N at {:.0} W",
            p.thrust, p.power
        );
        assert!(
            (t - p.thrust).abs() < 0.08 * p.thrust.abs().max(100.0),
            "{t} vs {}",
            p.thrust
        );
        assert!(
            (p.power - 100e3).abs() < 10e3 || rpm >= 2699.0,
            "{}",
            p.power
        );
    }
}
