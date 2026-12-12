//! Atmospheric entry: a craft's entry body (the part tree from the root down to the first
//! decoupler) flown from the top of an atmosphere to the ground, with its heat shield
//! heating, glowing and burning away.
//!
//! - **Flight**: a point mass over a round, still planet (planar 3-DOF, RK4): drag, lift
//!   straight up (lifting capsules fly about L/D 0.3 on an offset centre of mass), gravity
//!   falling off with height, the curved path. Parachutes open under 120 m/s and 7 km and fill over 8 s.
//! - **Air**: an exponential atmosphere per planet (surface density and scale height).
//! - **Heating**: convective at the stagnation point by Sutton and Graves (1971),
//!   `q = k √(ρ/Rₙ) v³`; on Earth, radiation from the shock layer above 9 km/s by Tauber
//!   and Sutton (1991).
//! - **Shield**: the surface runs at radiative equilibrium. An ablator's surface stops at its
//!   char temperature and the rest of the heat burns it away at its effective heat of
//!   ablation (Q*); a reusable tile or hot structure fails when it passes its limit. Heat
//!   soaks in while it is hot, about `2 √(α t)` deep: the shield must keep that much unburnt
//!   material over the structure.

use std::f32::consts::PI;

use super::catalog::PartKind;
use super::materials::{self, Material};
use super::resolve::Placed;
use super::{CraftDesign, physics};

const SIGMA: f32 = 5.670_374e-8;

/// A world with an atmosphere to enter.
#[derive(Debug, Clone, Copy)]
pub struct Planet {
    pub name: &'static str,
    pub radius_m: f32,
    /// Gravitational parameter, m³/s².
    pub mu: f64,
    /// Air density at the surface, kg/m³, and its scale height, m.
    pub rho0: f32,
    pub scale_m: f32,
    /// Sutton–Graves constant for its air, SI.
    pub sutton_graves: f32,
    /// Where entry starts, m.
    pub top_m: f32,
    /// Typical arrivals: a name, the speed at the top of the air (m/s), the usual flight path
    /// angle (deg).
    pub arrivals: [(&'static str, f32, f32); 3],
    /// Shock-layer radiation (air: nitrogen and oxygen).
    pub radiates: bool,
}

pub const PLANETS: [Planet; 4] = [
    Planet {
        name: "Earth",
        radius_m: 6_371_000.0,
        mu: 3.986_004e14,
        rho0: 1.225,
        scale_m: 7_200.0,
        sutton_graves: 1.7415e-4,
        top_m: 120_000.0,
        arrivals: [
            ("Low orbit", 7_800.0, -1.5),
            ("The Moon", 11_000.0, -6.5),
            ("Mars, direct", 12_500.0, -7.0),
        ],
        radiates: true,
    },
    Planet {
        name: "Mars",
        radius_m: 3_389_500.0,
        mu: 4.282_8e13,
        rho0: 0.020,
        scale_m: 11_100.0,
        sutton_graves: 1.9027e-4,
        top_m: 125_000.0,
        arrivals: [
            ("Low orbit", 3_500.0, -2.0),
            ("From Earth", 5_800.0, -15.0),
            ("Fast transfer", 7_500.0, -14.0),
        ],
        radiates: false,
    },
    Planet {
        name: "Venus",
        radius_m: 6_051_800.0,
        mu: 3.248_6e14,
        rho0: 65.0,
        scale_m: 15_900.0,
        sutton_graves: 1.896e-4,
        top_m: 200_000.0,
        arrivals: [
            ("Low orbit", 7_300.0, -2.0),
            ("From Earth", 11_300.0, -8.0),
            ("Fast transfer", 13_000.0, -10.0),
        ],
        radiates: false,
    },
    Planet {
        name: "Titan",
        radius_m: 2_574_700.0,
        mu: 8.978e12,
        rho0: 5.4,
        scale_m: 40_000.0,
        sutton_graves: 1.7407e-4,
        top_m: 1_000_000.0,
        arrivals: [
            ("Low orbit", 1_500.0, -2.0),
            ("From Saturn orbit", 6_000.0, -65.0),
            ("Direct from Earth", 7_000.0, -65.0),
        ],
        radiates: false,
    },
];

impl Planet {
    pub fn density(&self, h: f32) -> f32 {
        self.rho0 * (-h.max(0.0) / self.scale_m).exp()
    }
}

/// What protects the entry body's leading face.
#[derive(Debug, Clone)]
pub struct Shield {
    pub material: std::sync::Arc<Material>,
    pub thickness_m: f32,
    /// A heat shield part (`false`: the capsule's own, or bare structure).
    pub fitted: bool,
}

impl Shield {
    pub fn ablates(&self) -> bool {
        self.material.ablation_mj_kg > 0.0
    }
    /// The surface temperature an ablator's char holds while it burns, K.
    pub fn char_k(&self) -> f32 {
        self.material.max_temp_k * 0.65
    }
    /// Thermal diffusivity, m²/s.
    pub fn diffusivity(&self) -> f32 {
        let m = &self.material;
        m.conductivity / (m.density * m.specific_heat).max(1.0)
    }
}

/// The body that enters.
#[derive(Debug, Clone)]
pub struct Vehicle {
    pub mass_kg: f32,
    /// Frontal area, m², and its radius, m.
    pub area_m2: f32,
    pub radius_m: f32,
    pub cd: f32,
    /// Nose (stagnation point) radius, m.
    pub nose_m: f32,
    /// Lift to drag it can fly (lift straight up).
    pub lift_to_drag: f32,
    pub shield: Shield,
    pub crewed: bool,
    /// Parachutes: drag area, m² (`Cd·A`).
    pub chute_cda: f32,
    /// The parts that enter (design ids).
    pub parts: Vec<u32>,
}

/// The parts that ride down together: the root and what hangs on it, stopping at decouplers.
pub fn entry_parts(design: &CraftDesign) -> Vec<u32> {
    let Some(root) = design.root() else {
        return Vec::new();
    };
    let mut out = vec![root.id];
    let mut i = 0;
    while i < out.len() {
        let id = out[i];
        for c in design.children(id) {
            if !matches!(c.part, PartKind::Decoupler | PartKind::RadialDecoupler) {
                out.push(c.id);
            }
        }
        i += 1;
    }
    out
}

/// The entry body of a design (`None` without parts). `lifting`: fly a capsule's lift.
pub fn vehicle(design: &CraftDesign, placed: &[Placed], lifting: bool) -> Option<Vehicle> {
    let parts = entry_parts(design);
    if parts.is_empty() {
        return None;
    }
    let mine: Vec<&Placed> = placed
        .iter()
        .filter(|p| parts.contains(&p.source))
        .collect();
    let mut mass = 0.0;
    let mut radius = 0.1f32;
    let mut crewed = false;
    let mut capsule = false;
    let mut chute = 0.0;
    let mut shield: Option<Shield> = None;
    for p in &mine {
        let m = physics::mass(p.kind, &p.params);
        mass += m.dry_kg + m.propellant_kg;
        let (lo, hi) = p.craft_bounds();
        radius = radius
            .max(lo.x.abs())
            .max(hi.x.abs())
            .max(lo.z.abs())
            .max(hi.z.abs());
        match p.kind {
            PartKind::Capsule | PartKind::Cockpit | PartKind::Habitat => {
                crewed |= p.kind != PartKind::Habitat || design.kind.vertical();
                capsule |= p.kind == PartKind::Capsule;
            }
            PartKind::Parachute => {
                let d = p.params.get("canopy_m");
                chute += 0.8 * PI * d * d * 0.25;
            }
            PartKind::HeatShield => {
                let mat = p
                    .params
                    .material
                    .clone()
                    .or_else(|| materials::get("avcoat"))?;
                let t = p.params.get("thickness_cm") * 0.01;
                if shield.as_ref().is_none_or(|s| !s.fitted) {
                    shield = Some(Shield {
                        material: mat,
                        thickness_m: t,
                        fitted: true,
                    });
                }
            }
            _ => {}
        }
    }
    let shield = match shield {
        Some(s) => s,
        // A capsule carries its own few centimetres of ablator; anything else meets the air
        // with its bare structure.
        None if capsule => Shield {
            material: materials::get("avcoat")?,
            thickness_m: 0.04,
            fitted: false,
        },
        None => {
            let root = mine.first()?;
            Shield {
                material: root
                    .params
                    .material
                    .clone()
                    .or_else(|| materials::get("al2219"))?,
                thickness_m: 0.004,
                fitted: false,
            }
        }
    };
    let blunt = capsule || shield.fitted;
    Some(Vehicle {
        mass_kg: mass.max(1.0),
        area_m2: PI * radius * radius,
        radius_m: radius,
        cd: if blunt { 1.3 } else { 0.9 },
        nose_m: if blunt { radius * 2.4 } else { radius * 0.6 },
        lift_to_drag: if lifting && capsule { 0.3 } else { 0.0 },
        shield,
        crewed,
        chute_cda: chute,
        parts,
    })
}

/// One moment of the entry.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sample {
    pub t: f32,
    pub alt_m: f32,
    pub speed: f32,
    /// Deceleration in Earth g.
    pub g: f32,
    /// Heating at the stagnation point, W/m² (convective, radiative).
    pub q_conv: f32,
    pub q_rad: f32,
    pub wall_k: f32,
    /// Shield burnt away so far, m.
    pub ablated_m: f32,
    pub range_km: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    /// Down safely.
    Landed,
    /// The ablator burnt through at `t` s.
    BurnedThrough(f32),
    /// The shield passed its temperature limit at `t` s (a tile or bare structure).
    Melted(f32),
    /// Too shallow: it bounced off the air back to space.
    SkippedOut,
    /// Still falling when the clock ran out.
    Unfinished,
}

/// The whole entry.
#[derive(Debug, Clone)]
pub struct Entry {
    pub samples: Vec<Sample>,
    pub outcome: Outcome,
    pub peak_q: f32,
    pub peak_q_t: f32,
    /// Total heat per m² at the stagnation point, J/m².
    pub heat_load: f32,
    pub peak_g: f32,
    pub peak_wall_k: f32,
    pub ablated_m: f32,
    /// How deep the heat soaked in, m.
    pub soak_m: f32,
    pub thickness_m: f32,
    /// Speed at the ground, m/s.
    pub landing_speed: f32,
    pub downrange_km: f32,
    pub duration_s: f32,
    /// The g it may take: 12 with crew aboard, 60 for a probe.
    pub g_limit: f32,
}

impl Entry {
    /// Unburnt shield left over the heat that soaked in, as a share of the thickness
    /// (under 0: the structure behind it got too hot).
    pub fn margin(&self) -> f32 {
        (self.thickness_m - self.ablated_m - self.soak_m) / self.thickness_m.max(1e-6)
    }
    pub fn survived(&self) -> bool {
        self.outcome == Outcome::Landed && self.margin() >= 0.0 && self.peak_g <= self.g_limit
    }
}

/// Earth shock-layer radiation (Tauber–Sutton), W/m², `v` m/s, `rho` kg/m³, `rn` m.
fn tauber_sutton(v: f32, rho: f32, rn: f32) -> f32 {
    const F: [(f32, f32); 19] = [
        (9.0, 1.5),
        (9.25, 4.3),
        (9.5, 9.7),
        (9.75, 19.5),
        (10.0, 35.0),
        (10.25, 55.0),
        (10.5, 81.0),
        (10.75, 115.0),
        (11.0, 151.0),
        (11.5, 238.0),
        (12.0, 359.0),
        (12.5, 495.0),
        (13.0, 660.0),
        (13.5, 850.0),
        (14.0, 1065.0),
        (14.5, 1313.0),
        (15.0, 1550.0),
        (15.5, 1780.0),
        (16.0, 2040.0),
    ];
    let kms = v / 1000.0;
    if kms < F[0].0 || rho <= 0.0 {
        return 0.0;
    }
    let f = match F.windows(2).find(|w| kms <= w[1].0) {
        Some(w) => w[0].1 + (w[1].1 - w[0].1) * (kms - w[0].0) / (w[1].0 - w[0].0),
        None => F[F.len() - 1].1,
    };
    let a = (1.072e6 * v.powf(-1.88) * rho.powf(-0.325)).min(1.0);
    4.736e4 * rn.powf(a) * rho.powf(1.22) * f * 1.0e4
}

/// Fly `veh` into `planet` at `speed` m/s and `gamma_deg` (negative: down) from the top of
/// its air.
pub fn simulate(planet: &Planet, veh: &Vehicle, speed: f32, gamma_deg: f32) -> Entry {
    let r0 = planet.radius_m as f64;
    // State: speed, flight path angle, height, range angle.
    let mut s = [
        speed as f64,
        (gamma_deg as f64).to_radians(),
        planet.top_m as f64,
        0.0f64,
    ];
    let m = veh.mass_kg as f64;
    let cda = (veh.cd * veh.area_m2) as f64;
    let ld = veh.lift_to_drag as f64;
    let chute = veh.chute_cda as f64;
    let deriv = |s: &[f64; 4], open: f64| -> [f64; 4] {
        let (v, g_a, h) = (s[0].max(1.0), s[1], s[2]);
        let r = r0 + h;
        let rho = planet.density(h as f32) as f64;
        let q = 0.5 * rho * v * v;
        let drag = q * (cda + chute * open) / m;
        // Lift up while falling, rolled to lift down while climbing (as Apollo rolled to
        // hold the glide), so a lifting capsule does not bounce back out of the air.
        let lift = q * cda * ld / m * if g_a > 0.0 { -1.0 } else { 1.0 };
        let g = planet.mu / (r * r);
        [
            -drag - g * g_a.sin(),
            lift / v - (g / v - v / r) * g_a.cos(),
            v * g_a.sin(),
            v * g_a.cos() / r,
        ]
    };
    let sh = &veh.shield;
    let eps = sh.material.emissivity.max(0.05);
    let (rho_s, qstar) = (
        sh.material.density.max(1.0),
        sh.material.ablation_mj_kg * 1.0e6,
    );
    let alpha = sh.diffusivity();
    let mut out = Entry {
        samples: Vec::new(),
        outcome: Outcome::Unfinished,
        peak_q: 0.0,
        peak_q_t: 0.0,
        heat_load: 0.0,
        peak_g: 0.0,
        peak_wall_k: 0.0,
        ablated_m: 0.0,
        soak_m: 0.0,
        thickness_m: sh.thickness_m,
        landing_speed: 0.0,
        downrange_km: 0.0,
        duration_s: 0.0,
        g_limit: if veh.crewed { 12.0 } else { 60.0 },
    };
    let mut t = 0.0f64;
    let mut hot_s = 0.0f32;
    let mut dipped = false;
    let mut chute_open = false;
    let mut chute_s = 0.0f64;
    let mut next_sample = 0.0f64;
    while t < 4_000.0 {
        let h = s[2] as f32;
        let v = s[0] as f32;
        let rho = planet.density(h);
        let q_conv = planet.sutton_graves * (rho / veh.nose_m.max(0.05)).sqrt() * v.powi(3);
        let q_rad = if planet.radiates {
            tauber_sutton(v, rho, veh.nose_m)
        } else {
            0.0
        };
        let q = q_conv + q_rad;
        let t_eq = (q / (eps * SIGMA)).max(0.0).powf(0.25).max(250.0);
        let wall = if sh.ablates() {
            t_eq.min(sh.char_k())
        } else {
            t_eq
        };
        // A smaller step through the hot, fast part.
        let dt = if q > 2.0e4 || rho > 1e-4 { 0.05 } else { 0.5 };
        if sh.ablates() {
            let net = (q - eps * SIGMA * wall.powi(4)).max(0.0);
            out.ablated_m += net / (qstar.max(1.0) * rho_s) * dt as f32;
        }
        if q > 5.0e4 {
            hot_s += dt as f32;
        }
        out.heat_load += q * dt as f32;
        // What the crew feels: the air's drag and lift.
        let q_dyn = 0.5 * rho as f64 * s[0] * s[0];
        let drag = q_dyn * cda / m;
        let lift = q_dyn * cda * ld / m;
        let decel = ((drag * drag + lift * lift).sqrt() / 9.806_65) as f32;
        if q > out.peak_q {
            out.peak_q = q;
            out.peak_q_t = t as f32;
        }
        if !chute_open {
            out.peak_g = out.peak_g.max(decel);
        }
        out.peak_wall_k = out.peak_wall_k.max(wall);
        if t >= next_sample {
            out.samples.push(Sample {
                t: t as f32,
                alt_m: h,
                speed: v,
                g: decel,
                q_conv,
                q_rad,
                wall_k: wall,
                ablated_m: out.ablated_m,
                range_km: (s[3] * r0 / 1000.0) as f32,
            });
            next_sample += 1.0;
        }
        if out.outcome == Outcome::Unfinished {
            if sh.ablates() && out.ablated_m >= sh.thickness_m {
                out.outcome = Outcome::BurnedThrough(t as f32);
            } else if !sh.ablates() && wall > sh.material.max_temp_k {
                out.outcome = Outcome::Melted(t as f32);
            }
        }
        // Parachutes open low and slow (from here on the ride is the parachutes', not the
        // entry's: their opening load is left out of the peak).
        if !chute_open && chute > 0.0 && v < 120.0 && h < 7_000.0 {
            chute_open = true;
        }
        if chute_open {
            chute_s += dt;
        }
        // RK4. The canopies fill over 8 s (reefed), so they don't snap the craft to a stop.
        let open = (chute_s / 8.0).clamp(0.0, 1.0).powi(2);
        let k1 = deriv(&s, open);
        let add = |a: &[f64; 4], k: &[f64; 4], f: f64| {
            [
                a[0] + k[0] * f,
                a[1] + k[1] * f,
                a[2] + k[2] * f,
                a[3] + k[3] * f,
            ]
        };
        let k2 = deriv(&add(&s, &k1, dt * 0.5), open);
        let k3 = deriv(&add(&s, &k2, dt * 0.5), open);
        let k4 = deriv(&add(&s, &k3, dt), open);
        for i in 0..4 {
            s[i] += dt / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
        t += dt;
        if s[2] < planet.top_m as f64 - 5_000.0 {
            dipped = true;
        }
        if dipped && s[2] > planet.top_m as f64 && s[1] > 0.0 {
            if out.outcome == Outcome::Unfinished {
                out.outcome = Outcome::SkippedOut;
            }
            break;
        }
        if s[2] <= 0.0 {
            if out.outcome == Outcome::Unfinished {
                out.outcome = Outcome::Landed;
            }
            break;
        }
    }
    out.ablated_m = out.ablated_m.min(sh.thickness_m);
    out.soak_m = 2.0 * (alpha * hot_s).sqrt();
    out.landing_speed = s[0] as f32;
    out.downrange_km = (s[3] * r0 / 1000.0) as f32;
    out.duration_s = t as f32;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capsule(material: &str, thickness_m: f32, lifting: bool) -> Vehicle {
        // About Apollo's command module: 5.6 t, 3.9 m across.
        let r = 1.95;
        Vehicle {
            mass_kg: 5_600.0,
            area_m2: PI * r * r,
            radius_m: r,
            cd: 1.3,
            nose_m: 4.7,
            lift_to_drag: if lifting { 0.3 } else { 0.0 },
            shield: Shield {
                material: materials::get(material).unwrap(),
                thickness_m,
                fitted: true,
            },
            crewed: true,
            chute_cda: 0.8 * PI * 25.0 * 25.0 * 0.25 * 3.0,
            parts: vec![],
        }
    }

    #[test]
    fn a_lunar_return_heats_like_apollo() {
        let e = simulate(&PLANETS[0], &capsule("avcoat", 0.05, true), 11_000.0, -6.5);
        assert_eq!(e.outcome, Outcome::Landed, "{e:?}");
        // Apollo 4: about 4–5 MW/m² at the stagnation point, some 7 g.
        assert!(
            (2.0e6..1.0e7).contains(&e.peak_q),
            "peak {:.1} MW/m²",
            e.peak_q / 1e6
        );
        assert!((4.0..10.0).contains(&e.peak_g), "{} g", e.peak_g);
        // A centimetre or two of ablator goes.
        assert!(
            (0.003..0.03).contains(&e.ablated_m),
            "{} cm",
            e.ablated_m * 100.0
        );
        assert!(e.survived());
        // Under parachutes at the end.
        assert!(e.landing_speed < 15.0, "{} m/s", e.landing_speed);
    }

    #[test]
    fn tiles_melt_where_ablators_hold() {
        let lunar = simulate(&PLANETS[0], &capsule("li900", 0.05, true), 11_000.0, -6.5);
        assert!(matches!(lunar.outcome, Outcome::Melted(_)), "{lunar:?}");
        // From low orbit the heating is a fifth of a lunar return's, but still more than a
        // tile on a capsule's small nose radius can shed (the Shuttle's big nose and wings
        // kept it far lower): capsules fly ablators.
        let leo = simulate(&PLANETS[0], &capsule("li900", 0.05, true), 7_800.0, -1.5);
        assert!(
            leo.peak_q < lunar.peak_q * 0.4,
            "{} {}",
            leo.peak_q,
            lunar.peak_q
        );
        let ablator = simulate(&PLANETS[0], &capsule("pica", 0.05, true), 7_800.0, -1.5);
        assert!(ablator.survived(), "{ablator:?}");
    }

    #[test]
    fn too_shallow_skips_and_too_steep_crushes() {
        let skip = simulate(&PLANETS[0], &capsule("avcoat", 0.05, true), 11_000.0, -2.0);
        assert_eq!(skip.outcome, Outcome::SkippedOut);
        let steep = simulate(
            &PLANETS[0],
            &capsule("avcoat", 0.05, false),
            11_000.0,
            -20.0,
        );
        assert!(
            steep.peak_g > 12.0 && !steep.survived(),
            "{} g",
            steep.peak_g
        );
    }

    #[test]
    fn a_thin_shield_burns_through() {
        let e = simulate(
            &PLANETS[0],
            &capsule("sla561v", 0.004, false),
            12_500.0,
            -8.0,
        );
        assert!(matches!(e.outcome, Outcome::BurnedThrough(_)), "{e:?}");
    }
}
