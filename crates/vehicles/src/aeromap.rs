//! Measured aerodynamics: force and moment coefficients over angle of attack and sideslip,
//! from a CFD run on the vehicle's real shape (the vehicle creator's wind tunnel).
//!
//! A vehicle with an [`AeroMap`] takes its whole-body forces from it: lift, drag, side force,
//! downforce and the three moments, from the flow around the shape it actually has (wing and
//! body together, downwash on the tail, the body's own lift, a car's underbody and diffuser).
//! `AeroBody`'s drag and downforce step aside; wing strips (`Aircraft`) still move control
//! surfaces and damp rotation, as increments over their neutral state, because the map holds
//! the craft with its controls centred and not turning.

use engine_core::math::Vec3;
use engine_core::prelude::*;

/// Force and moment coefficients over angle of attack × sideslip, in the vehicle's axes.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AeroMap {
    /// Reference area the coefficients are per, m² (wing area for aircraft, frontal area
    /// otherwise).
    pub area: f32,
    /// Reference length for the moments, m (mean chord for aircraft, length otherwise).
    pub length: f32,
    /// The point moments are about, body local (the centre of mass when measured).
    pub about: Vec3,
    /// Angles of attack of the rows, degrees, rising.
    pub alpha_deg: Vec<f32>,
    /// Sideslip angles of the columns, degrees, rising (wind from the right is positive).
    pub beta_deg: Vec<f32>,
    /// One entry per (alpha, beta), alpha-major: force coefficients along body x, y, z, then
    /// moment coefficients about body x, y, z. Force = q × area × C, moment = q × area ×
    /// length × C.
    pub coeffs: Vec<[f32; 6]>,
    /// Measured over a moving floor (a car at its ride height).
    pub floor: bool,
    /// Hash of the shape it was measured on: a changed design has to be measured again.
    pub shape_hash: u64,
    /// The Reynolds number the run resolved (the eddy viscosity covers the rest).
    pub reynolds: f32,
    /// Cells along the craft's longest side in the run.
    pub cells: u32,
}

/// Cells along the craft a run needs before the craft flies on it. Coarser grids smear the
/// boundary layer and read the drag two to three times high (a coupe: Cd 1.05 at 40 cells,
/// 0.81 at 64); they still show the flow and the trends.
pub const FLIGHT_CELLS: u32 = 128;

impl AeroMap {
    /// Was it measured on a grid fine enough to fly on?
    pub fn flight_grade(&self) -> bool {
        self.cells >= FLIGHT_CELLS
    }

    /// Is there anything to use?
    pub fn is_valid(&self) -> bool {
        !self.alpha_deg.is_empty()
            && !self.beta_deg.is_empty()
            && self.coeffs.len() == self.alpha_deg.len() * self.beta_deg.len()
            && self.area > 0.0
    }

    fn axis(v: &[f32], x: f32) -> (usize, usize, f32) {
        if v.len() == 1 || x <= v[0] {
            return (0, 0, 0.0);
        }
        let last = v.len() - 1;
        if x >= v[last] {
            return (last, last, 0.0);
        }
        let k = v.windows(2).position(|w| x <= w[1]).unwrap_or(last - 1);
        let t = (x - v[k]) / (v[k + 1] - v[k]).max(1e-6);
        (k, k + 1, t)
    }

    /// Coefficients at angle of attack `alpha` and sideslip `beta` (degrees), bilinear,
    /// clamped to the measured range. Past the measured angles of attack the force turns
    /// toward a flat plate's so a stalled or tumbling craft still feels the air.
    #[allow(clippy::needless_range_loop)]
    pub fn coefficients(&self, alpha: f32, beta: f32) -> [f32; 6] {
        if !self.is_valid() {
            return [0.0; 6];
        }
        let nb = self.beta_deg.len();
        let (a0, a1, ta) = Self::axis(&self.alpha_deg, alpha);
        let (b0, b1, tb) = Self::axis(&self.beta_deg, beta.abs());
        let get = |a: usize, b: usize| self.coeffs[a * nb + b];
        let mut c = [0.0f32; 6];
        for k in 0..6 {
            let lo = get(a0, b0)[k] * (1.0 - tb) + get(a0, b1)[k] * tb;
            let hi = get(a1, b0)[k] * (1.0 - tb) + get(a1, b1)[k] * tb;
            c[k] = lo * (1.0 - ta) + hi * ta;
        }
        // Measured at positive sideslip only (the craft is symmetric): side force, roll and
        // yaw change sign with it.
        if beta < 0.0 && self.beta_deg[0] >= 0.0 {
            c[0] = -c[0];
            c[3] = -c[3];
            c[5] = -c[5];
        }
        // Beyond the table: blend toward a flat plate normal to the flow.
        let lo = self.alpha_deg[0];
        let hi = *self.alpha_deg.last().unwrap_or(&0.0);
        let past = if alpha > hi {
            ((alpha - hi) / 20.0).clamp(0.0, 1.0)
        } else if alpha < lo {
            ((lo - alpha) / 20.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if past > 0.0 {
            let a = alpha.to_radians();
            // Flat-plate normal force 1.2 sin α on the plan area, here as body y and z.
            let k = 1.2 * a.sin();
            let plate = [0.0, k * a.cos(), k * a.sin(), 0.0, c[4], 0.0];
            for i in 0..6 {
                c[i] = c[i] * (1.0 - past) + plate[i] * past;
            }
        }
        c
    }

    /// Body-axes force and moment (about `about`) for the air flowing past the body at
    /// `air` (m/s, body axes: the air's velocity relative to the vehicle) with density `rho`.
    pub fn load(&self, air: Vec3, rho: f32) -> (Vec3, Vec3) {
        let v2 = air.length_squared();
        if v2 < 0.01 || !self.is_valid() {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        let (alpha, beta) = angles(air);
        let c = self.coefficients(alpha.to_degrees(), beta.to_degrees());
        let q = 0.5 * rho * v2;
        let f = Vec3::new(c[0], c[1], c[2]) * (q * self.area);
        let m = Vec3::new(c[3], c[4], c[5]) * (q * self.area * self.length);
        (f, m)
    }
}

/// Angle of attack and sideslip (radians) of air moving at `air` past a body (body axes:
/// x right, y up, nose along −z; air from ahead moves along +z). Positive alpha = air from
/// below the nose; positive beta = air from the right.
pub fn angles(air: Vec3) -> (f32, f32) {
    let v = air.length().max(1e-6);
    let alpha = air.y.atan2(air.z);
    let beta = (-air.x / v).clamp(-1.0, 1.0).asin();
    (alpha, beta)
}

/// The air's direction past a body (body axes, unit) for angle of attack `alpha` and
/// sideslip `beta` (radians): the inverse of [`angles`].
pub fn air_direction(alpha: f32, beta: f32) -> Vec3 {
    Vec3::new(
        -beta.sin(),
        alpha.sin() * beta.cos(),
        alpha.cos() * beta.cos(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_round_trip() {
        for (a, b) in [(0.0f32, 0.0f32), (8.0, 0.0), (-4.0, 6.0), (12.0, -5.0)] {
            let d = air_direction(a.to_radians(), b.to_radians());
            let (a2, b2) = angles(d * 30.0);
            assert!(
                (a2.to_degrees() - a).abs() < 0.01 && (b2.to_degrees() - b).abs() < 0.01,
                "{a},{b} -> {a2},{b2}"
            );
        }
    }

    #[test]
    fn the_map_interpolates_and_mirrors_sideslip() {
        let map = AeroMap {
            area: 10.0,
            length: 1.5,
            alpha_deg: vec![0.0, 10.0],
            beta_deg: vec![0.0, 10.0],
            coeffs: vec![
                [0.0, 0.2, 0.03, 0.0, 0.0, 0.0],
                [-0.1, 0.2, 0.04, -0.01, 0.0, 0.02],
                [0.0, 1.0, 0.08, 0.0, -0.1, 0.0],
                [-0.1, 1.0, 0.09, -0.01, -0.1, 0.02],
            ],
            ..Default::default()
        };
        let c = map.coefficients(5.0, 0.0);
        assert!((c[1] - 0.6).abs() < 1e-5);
        let l = map.coefficients(5.0, 5.0);
        let r = map.coefficients(5.0, -5.0);
        assert!((l[0] + r[0]).abs() < 1e-6 && (l[5] + r[5]).abs() < 1e-6);
        assert!((l[1] - r[1]).abs() < 1e-6);
    }
}
