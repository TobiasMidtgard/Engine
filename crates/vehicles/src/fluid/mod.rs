//! One fluid model for air and water.
//!
//! Air and water obey the same Navier-Stokes equations; they differ in density, viscosity,
//! speed of sound, and in water's free surface and vapour pressure. A [`Medium`] holds those
//! properties, and everything here works in any medium:
//!
//! * [`lbm`]: a lattice Boltzmann flow solver (D3Q19, two-relaxation-time collision with a
//!   Smagorinsky eddy viscosity, bounce-back walls, a moving floor for cars) that measures the
//!   force and moment on a voxelized shape. The vehicle creator's wind tunnel and towing tank
//!   run it on a craft's real mesh.
//! * [`voxel`]: turns triangle meshes into solid cells (surface cells plus a flood fill, so
//!   overlapping and slightly open parts still make one closed body).
//! * [`rotor`]: blade-element momentum theory for propellers and ship screws: the same rotor
//!   in air or water, with tip Mach in air and cavitation in water.
//!
//! Forces scale with density; the shape of the flow depends only on the Reynolds number
//! (speed × size / kinematic viscosity), the Mach number (air) and, for water, the Froude
//! number (free surface) and the cavitation number. See
//! `/mnt/project-files/engine-design/fluid-dynamics.md`.

pub mod gpu;
pub mod lbm;
pub mod rotor;
pub mod voxel;

use engine_world::air::AirSample;
use serde::{Deserialize, Serialize};

/// Which fluid a [`Medium`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FluidKind {
    /// A gas: compressible at speed (Mach matters), no free surface.
    #[default]
    Air,
    /// A liquid: incompressible at vehicle speeds, with a free surface and cavitation.
    Water,
}

/// The properties of the fluid around something, SI units.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Medium {
    /// Air or water.
    pub kind: FluidKind,
    /// Density, kg/m³.
    pub density: f32,
    /// Kinematic viscosity, m²/s (dynamic viscosity / density).
    pub kinematic_viscosity: f32,
    /// Speed of sound, m/s.
    pub speed_of_sound: f32,
    /// Static pressure, Pa.
    pub pressure: f32,
    /// Temperature, K.
    pub temperature: f32,
    /// Vapour pressure, Pa: water boils (cavitates) where its pressure falls below this.
    pub vapour_pressure: f32,
}

impl Default for Medium {
    fn default() -> Self {
        Self::air_sea_level()
    }
}

/// Dynamic viscosity of air (Pa·s) by Sutherland's law.
pub fn air_viscosity(temperature_k: f32) -> f32 {
    let (mu0, t0, s) = (1.716e-5, 273.15, 110.4);
    mu0 * (temperature_k / t0).powf(1.5) * (t0 + s) / (temperature_k + s)
}

impl Medium {
    /// Standard sea-level air: 1.225 kg/m³, 15 °C, 101 325 Pa.
    pub fn air_sea_level() -> Self {
        Self::air(1.225, 288.15, 101_325.0)
    }

    /// Air (or any gas treated as air) of a given density, temperature and pressure.
    pub fn air(density: f32, temperature_k: f32, pressure_pa: f32) -> Self {
        let density = density.max(1e-9);
        Self {
            kind: FluidKind::Air,
            density,
            kinematic_viscosity: air_viscosity(temperature_k) / density,
            speed_of_sound: (1.4 * 287.05 * temperature_k.max(1.0)).sqrt(),
            pressure: pressure_pa,
            temperature: temperature_k,
            vapour_pressure: 0.0,
        }
    }

    /// The air the world reports at a point (any planet's atmosphere).
    pub fn from_air(a: &AirSample) -> Self {
        let mut m = Self::air(a.density, a.temperature_k, a.pressure_pa);
        if a.speed_of_sound > 0.0 {
            m.speed_of_sound = a.speed_of_sound;
        }
        m
    }

    /// Water at a temperature (°C), fresh or sea water, at a depth below the surface (m) under
    /// an air pressure (Pa).
    pub fn water(temperature_c: f32, sea: bool, depth_m: f32, air_pressure_pa: f32) -> Self {
        let t = temperature_c.clamp(0.0, 40.0);
        // Fresh water density (Kell, simplified) and the sea's extra 25 kg/m³.
        let fresh = 1000.0 - 0.0068 * (t - 4.0).powi(2);
        let density = if sea { fresh + 25.0 } else { fresh };
        // Dynamic viscosity (Vogel equation), Pa·s.
        let mu = 2.414e-5 * 10f32.powf(247.8 / (t + 273.15 - 140.0)) * if sea { 1.08 } else { 1.0 };
        // Vapour pressure (Antoine equation for water), Pa.
        let pv = 133.322 * 10f32.powf(8.07131 - 1730.63 / (233.426 + t));
        Self {
            kind: FluidKind::Water,
            density,
            kinematic_viscosity: mu / density,
            speed_of_sound: 1402.0 + 5.0 * t - 0.055 * t * t + if sea { 50.0 } else { 0.0 },
            pressure: air_pressure_pa + density * 9.81 * depth_m.max(0.0),
            temperature: t + 273.15,
            vapour_pressure: pv,
        }
    }

    /// Sea water at 15 °C just under the surface.
    pub fn sea() -> Self {
        Self::water(15.0, true, 0.0, 101_325.0)
    }

    /// Dynamic pressure ½ρV², Pa.
    pub fn dynamic_pressure(&self, speed: f32) -> f32 {
        0.5 * self.density * speed * speed
    }

    /// Reynolds number of a body of length `length_m` moving at `speed` m/s.
    pub fn reynolds(&self, speed: f32, length_m: f32) -> f32 {
        speed.abs() * length_m / self.kinematic_viscosity.max(1e-12)
    }

    /// Mach number at `speed` m/s (0 in water at any vehicle speed worth noting).
    pub fn mach(&self, speed: f32) -> f32 {
        speed.abs() / self.speed_of_sound.max(1.0)
    }

    /// Cavitation number σ = (p − p_v) / ½ρV² at a local speed: below about 1 a foil's
    /// suction side starts to boil.
    pub fn cavitation_number(&self, speed: f32) -> f32 {
        (self.pressure - self.vapour_pressure) / self.dynamic_pressure(speed).max(1e-6)
    }
}

/// Skin friction coefficient of a flat plate (ITTC 1957 line for turbulent flow, Blasius
/// below transition): the drag of the wetted area per dynamic pressure.
pub fn skin_friction(reynolds: f32) -> f32 {
    let re = reynolds.max(1.0);
    if re < 5e5 {
        1.328 / re.sqrt()
    } else {
        0.075 / (re.log10() - 2.0).powi(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_and_water_properties_match_the_tables() {
        let a = Medium::air_sea_level();
        assert!(
            (a.kinematic_viscosity - 1.46e-5).abs() < 0.05e-5,
            "{}",
            a.kinematic_viscosity
        );
        assert!((a.speed_of_sound - 340.3).abs() < 1.0);
        let w = Medium::water(15.0, false, 0.0, 101_325.0);
        assert!((w.density - 999.0).abs() < 1.5, "{}", w.density);
        assert!(
            (w.kinematic_viscosity - 1.14e-6).abs() < 0.06e-6,
            "{}",
            w.kinematic_viscosity
        );
        assert!(
            (w.vapour_pressure - 1705.0).abs() < 60.0,
            "{}",
            w.vapour_pressure
        );
        // Same body, same speed: water's Reynolds number is ~13 × air's, its forces ~815 ×.
        let ratio = w.reynolds(10.0, 1.0) / a.reynolds(10.0, 1.0);
        assert!((11.0..15.0).contains(&ratio), "{ratio}");
        assert!((w.density / a.density - 815.0).abs() < 5.0);
        // Skin friction: ITTC at Re 1e7 is 0.00301.
        assert!((skin_friction(1e7) - 0.00301).abs() < 0.0001);
    }
}
