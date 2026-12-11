//! A craft's systems: power made, stored and used; the crew it houses and the air, water and
//! food that keep them; the link to the ground; the heat it must shed; floats and exotic lift.
//!
//! Every part may take part ([`part_systems`]); [`report`] adds them up for a craft at a
//! distance from the Sun. Numbers:
//!
//! - Crew needs per person per day (NASA Baseline Values and Assumptions Document, 2022):
//!   O₂ 0.82 kg, CO₂ 1.04 kg breathed out, water 2.5 kg drunk and in food plus 1.5 kg for
//!   hygiene, food 1.8 kg with packaging. Long trips want 25 m³ of habitable volume each.
//! - Life support: open loop (stored O₂, LiOH canisters at 1.3 kg per kg of CO₂, no water
//!   recovery); regenerative like the ISS (98 % of water back, oxygen by electrolysis, a
//!   Sabatier reactor returning half of it from CO₂); bioregenerative (plants make the air
//!   and half the food, at about 12 kW of grow light per person).
//! - Power: triple-junction cells 30 % efficient, silicon 16 %; arrays 50 to 130 W/kg; an
//!   MMRTG gives 110 W for 45 kg; a fuel cell 60 W/kg; a Kilopower-class reactor 10 kW for
//!   about 1.3 t. Li-ion packs 160 Wh/kg.
//! - Comms: Friis against a 34 m deep-space station (gain 56 / 68 / 79 dBi at S / X / Ka,
//!   system noise 25 / 25 / 35 K), Eb/N0 2.5 dB with turbo codes and 3 dB margin; lasers
//!   against a 5 m telescope at 1,550 nm, 12 photons a bit (DSOC's 267 Mb/s at 0.2 AU).
//! - Radiators shed εσ(T⁴ − T_sink⁴) from both faces (ε 0.85, sink 200 K).

use std::f32::consts::PI;

use super::catalog::PartKind;
use super::resolve::Placed;
use super::{CraftDesign, Params};

/// How far a solar array's cells start out from the part it is mounted on (the boom), m.
pub const PANEL_BOOM: f32 = 0.6;
/// The Sun's light at 1 AU, W/m².
pub const SOLAR_CONSTANT: f32 = 1_361.0;
/// Crew needs per person per day, kg.
pub const O2_KG_DAY: f32 = 0.82;
pub const CO2_KG_DAY: f32 = 1.04;
pub const WATER_KG_DAY: f32 = 4.0;
pub const FOOD_KG_DAY: f32 = 1.8;
/// Habitable volume a person wants on a long trip, m³.
pub const VOLUME_PER_CREW: f32 = 25.0;
/// Days a crew capsule's own open-loop supplies last.
pub const CAPSULE_DAYS: f32 = 7.0;

const BOLTZMANN_DB: f32 = -228.6;
const STEFAN: f32 = 5.670_374e-8;

/// Places a link is judged at, and how far they are, m.
pub const LINK_RANGES: [(&str, f64); 5] = [
    ("Low orbit", 2.0e6),
    ("Moon", 3.844e8),
    ("Mars (average)", 2.25e11),
    ("Jupiter", 7.8e11),
    ("Edge of the planets", 5.9e12),
];

/// Length and width of a solar array or radiator panel, m.
pub fn panel_dims(kind: PartKind, p: &Params) -> (f32, f32) {
    let area = p.get("area").max(0.01);
    let aspect = if kind == PartKind::SolarPanel {
        p.get("aspect").max(1.0)
    } else {
        2.5
    };
    let w = (area / aspect).sqrt();
    (area / w, w)
}

/// Size of a box-like system part (battery, power plant, antenna, life support rack), part
/// frame: X out from its mount, Y and Z across.
pub fn box_dims(kind: PartKind, p: &Params) -> engine_core::math::Vec3 {
    use engine_core::math::Vec3;
    match kind {
        PartKind::Battery => {
            let (_, wh_l) = battery_chemistry(p.choice("chemistry"));
            let v = (p.get("capacity_kwh") * 1000.0 / wh_l / 1000.0 * 1.3).max(0.002);
            let a = (v / 0.6).cbrt();
            Vec3::new(a * 0.6, a, a)
        }
        PartKind::PowerPlant => {
            let kw = p.get("power_kw");
            match p.choice("kind") {
                // An RTG: about 0.64 m long, 0.64 m across its fins per 110 W.
                0 => {
                    let k = (kw / 0.11).max(0.05).cbrt();
                    Vec3::new(0.66 * k + 0.5, 0.64 * k, 0.64 * k)
                }
                1 => {
                    let k = (kw / 7.0).max(0.01).cbrt();
                    Vec3::new(0.9 * k, 0.4 * k, 0.4 * k)
                }
                _ => {
                    let k = (kw / 10.0).max(0.02).powf(0.3);
                    Vec3::new(3.2 * k + 1.0, 1.2 * k, 1.2 * k)
                }
            }
        }
        PartKind::Antenna => {
            let d = p.get("diameter");
            match p.choice("kind") {
                0 => Vec3::new(0.25 + d * 3.0, 0.06, 0.06),
                1 => Vec3::new(0.3 + d * 0.45, d, d),
                2 => Vec3::new(0.12, d, d),
                _ => Vec3::new(0.35 + d * 1.6, d * 1.25, d * 1.25),
            }
        }
        PartKind::LifeSupport => {
            let crew = p.get("crew").max(1.0);
            let k = match p.choice("kind") {
                0 => 0.35,
                1 => 0.75,
                _ => 2.2,
            };
            let v = (k * crew).max(0.3);
            let a = (v / 0.8).cbrt();
            Vec3::new(a * 0.8, a * 1.1, a)
        }
        _ => Vec3::splat(0.5),
    }
}

/// How far a float hangs below its mount on its struts, m.
pub fn float_strut(p: &Params) -> f32 {
    match p.choice("kind") {
        0 => 0.35 + p.get("radius") * 0.8,
        1 => 0.05,
        _ => 0.25,
    }
}

/// The ring radius of a spin-ring habitat (to the tube's centre), m.
pub fn ring_radius(p: &Params) -> f32 {
    p.get("radius").max(2.0) * 3.0
}

/// The tube radius of a spin ring, m.
pub fn ring_tube_radius(p: &Params) -> f32 {
    (p.get("length") * 0.25).clamp(0.8, ring_radius(p) * 0.3)
}

/// The hub radius of a spin ring (where it docks), m.
pub fn ring_hub_radius(p: &Params) -> f32 {
    (p.get("radius") * 0.45).clamp(0.6, 2.5)
}

/// A habitat's profile about +Y (stations bottom to top).
pub fn habitat_stations(p: &Params) -> Vec<(f32, f32)> {
    let (r, l) = (p.get("radius"), p.get("length"));
    let h = l * 0.5;
    match p.choice("kind") {
        // Inflatable: a fat barrel on a narrow core.
        1 => {
            let core = (r * 0.45).max(0.6);
            let mut st = vec![(-h, core)];
            for k in 0..=8 {
                let t = k as f32 / 8.0;
                let y = -h * 0.82 + 1.64 * h * t;
                let bulge = (1.0 - (2.0 * t - 1.0).powi(4)).max(0.0).sqrt();
                st.push((y, core + (r - core) * (0.35 + 0.65 * bulge)));
            }
            st.push((h, core));
            st
        }
        // Cupola: a short frustum with its window ring and a flat top window.
        2 => vec![(-h, r), (h * 0.3, r * 0.95), (h, r * 0.55)],
        // Spin ring: a flat disc around the ring.
        3 => {
            let t = ring_tube_radius(p);
            let rr = ring_radius(p) + t;
            vec![(-t, rr), (t, rr)]
        }
        // Rigid: a cylinder with shallow end cones down to its hatch rings.
        _ => {
            let end = (r * 0.35).min(h * 0.4);
            let hatch = (r * 0.42).max(0.55);
            vec![(-h, hatch), (-h + end, r), (h - end, r), (h, hatch)]
        }
    }
}

/// Battery packs: (Wh/kg, Wh/L).
pub fn battery_chemistry(i: usize) -> (f32, f32) {
    match i {
        1 => (350.0, 350.0),
        2 => (400.0, 800.0),
        3 => (55.0, 80.0),
        _ => (160.0, 300.0),
    }
}

/// Solar cells: (efficiency, array kg/m²).
pub fn solar_cells(i: usize) -> (f32, f32) {
    match i {
        0 => (0.16, 3.5),
        2 => (0.29, 2.6),
        _ => (0.30, 3.8),
    }
}

/// A life support kind's numbers: (make-up mass per person-day kg, power per person W,
/// hardware kg fixed + per person, oxygen and water it returns, food it grows).
pub struct Eclss {
    pub makeup_kg_day: f32,
    pub power_w: f32,
    pub hardware_kg: (f32, f32),
    pub air_closure: f32,
    pub water_recovery: f32,
    pub food_closure: f32,
}

pub fn eclss(kind: usize) -> Eclss {
    match kind {
        0 => Eclss {
            // O₂ + LiOH + water + food.
            makeup_kg_day: O2_KG_DAY + 1.3 * CO2_KG_DAY + WATER_KG_DAY + FOOD_KG_DAY,
            power_w: 150.0,
            hardware_kg: (60.0, 30.0),
            air_closure: 0.0,
            water_recovery: 0.0,
            food_closure: 0.0,
        },
        2 => Eclss {
            makeup_kg_day: FOOD_KG_DAY * 0.5 + WATER_KG_DAY * 0.02 + 0.3,
            power_w: 12_000.0,
            hardware_kg: (1_500.0, 2_500.0),
            air_closure: 0.98,
            water_recovery: 0.98,
            food_closure: 0.5,
        },
        _ => Eclss {
            // Water lost in recovery, water split for the half of the O₂ Sabatier doesn't
            // return, food and spares.
            makeup_kg_day: WATER_KG_DAY * 0.02 + 0.5 * O2_KG_DAY * 18.0 / 16.0 + FOOD_KG_DAY + 0.3,
            power_w: 750.0,
            hardware_kg: (1_000.0, 500.0),
            air_closure: 0.5,
            water_recovery: 0.98,
            food_closure: 0.0,
        },
    }
}

/// An antenna's link numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Antenna {
    pub kind: usize,
    /// Transmit gain, dBi (lasers: linear aperture gain in dB too).
    pub gain_dbi: f32,
    pub power_w: f32,
    /// Hz (lasers: the optical carrier).
    pub frequency: f64,
}

impl Antenna {
    pub fn of(p: &Params) -> Self {
        let kind = p.choice("kind");
        let d = p.get("diameter");
        let frequency: f64 = if kind == 3 {
            3.0e8 / 1.55e-6
        } else {
            [2.2e9, 8.4e9, 32.0e9][p.choice("band").min(2)]
        };
        let lambda = (3.0e8 / frequency) as f32;
        let gain = match kind {
            0 => 1.6,
            1 => 0.6 * (PI * d / lambda).powi(2),
            2 => 0.5 * 4.0 * PI * d * d / (lambda * lambda),
            _ => (PI * d / lambda).powi(2),
        };
        Self {
            kind,
            gain_dbi: 10.0 * gain.max(1.0).log10(),
            power_w: p.get("power_w"),
            frequency,
        }
    }

    /// Data rate to the ground from `distance_m`, bit/s.
    pub fn rate_at(&self, distance_m: f64) -> f64 {
        if self.kind == 3 {
            // A 5 m telescope at 1,550 nm, 30 % optics and pointing, 12 photons a bit.
            let lambda = 1.55e-6;
            let gr = (std::f64::consts::PI * 5.0 / lambda).powi(2);
            let gt = 10f64.powf(self.gain_dbi as f64 / 10.0);
            let space = (lambda / (4.0 * std::f64::consts::PI * distance_m)).powi(2);
            let pr = self.power_w as f64 * gt * gr * space * 0.3;
            let photon = 6.626e-34 * 3.0e8 / lambda;
            return (pr / photon / 12.0).min(2.0e9);
        }
        // 34 m station: G/T by band.
        let gt_ground = if self.frequency < 4.0e9 {
            56.0 - 10.0 * 25f32.log10()
        } else if self.frequency < 20.0e9 {
            68.2 - 10.0 * 25f32.log10()
        } else {
            78.8 - 10.0 * 35f32.log10()
        };
        let lambda = 3.0e8 / self.frequency;
        let fspl = 20.0 * (4.0 * std::f64::consts::PI * distance_m / lambda).log10();
        let eirp = 10.0 * (self.power_w.max(1e-3)).log10() + self.gain_dbi;
        // Pr/N0 in dB-Hz, less 2 dB of line, pointing and atmosphere loss.
        let pr_n0 = eirp as f64 + gt_ground as f64 - fspl - BOLTZMANN_DB as f64 - 2.0;
        let rate_db = pr_n0 - 2.5 - 3.0;
        10f64.powf(rate_db / 10.0).min(1.5e9)
    }

    /// Power it draws while transmitting, W.
    pub fn draw_w(&self) -> f32 {
        self.power_w / if self.kind == 3 { 0.2 } else { 0.35 } + 5.0
    }
}

/// What one part adds to the craft's systems.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PartSystems {
    /// Electric power in full sunlight at 1 AU, W.
    pub solar_w: f32,
    /// Electric power that doesn't need the Sun, W.
    pub plant_w: f32,
    /// Waste heat of that plant, W.
    pub plant_heat_w: f32,
    pub battery_wh: f32,
    /// Steady electric load, W.
    pub draw_w: f32,
    /// Crew it houses.
    pub crew: f32,
    /// Pressurised volume, m³.
    pub pressurized_m3: f32,
    /// Life support: kind, crew it serves, days of supplies.
    pub eclss: Option<(usize, f32, f32)>,
    pub antenna: Option<Antenna>,
    /// Heat it can shed, W.
    pub radiator_w: f32,
    /// Spin gravity (g) of a spin ring.
    pub spin_g: Option<f32>,
    /// Closed buoyant volume of a float, m³.
    pub float_m3: f32,
    /// Heat shield: face area m² and heat load it takes, J/m².
    pub shield: Option<(f32, f32)>,
}

/// A part's contribution to the systems. Parts switched off make and use nothing, but keep
/// their crew room and volume.
pub fn part_systems(kind: PartKind, p: &Params) -> PartSystems {
    let mut s = PartSystems::default();
    let on = p.enabled;
    let superconductor = p.material.as_ref().is_some_and(|m| m.traits.superconductor);
    match kind {
        PartKind::SolarPanel => {
            let (eff, _) = solar_cells(p.choice("cells"));
            if on {
                s.solar_w = SOLAR_CONSTANT * eff * 0.85 * p.get("area");
            }
        }
        PartKind::Battery => {
            s.battery_wh = p.get("capacity_kwh") * 1000.0;
        }
        PartKind::PowerPlant => {
            let w = p.get("power_kw") * 1000.0;
            let eff = match p.choice("kind") {
                0 => 0.06,
                1 => 0.6,
                _ => 0.25,
            };
            if on {
                s.plant_w = w;
                s.plant_heat_w = w * (1.0 - eff) / eff;
            }
        }
        PartKind::Antenna => {
            let a = Antenna::of(p);
            s.antenna = on.then_some(a);
            if on {
                s.draw_w = a.draw_w();
            }
        }
        PartKind::Radiator => {
            let t = p.get("temp_k");
            if on {
                s.radiator_w = 2.0 * p.get("area") * 0.85 * STEFAN * (t.powi(4) - 200f32.powi(4));
                s.draw_w = 8.0 * p.get("area");
            }
        }
        PartKind::Habitat => {
            let form = super::geometry::Form::of(kind, p);
            let crew = p.get("crew");
            s.crew = crew;
            s.pressurized_m3 = if p.choice("kind") == 3 {
                let (rr, t) = (ring_radius(p), ring_tube_radius(p));
                2.0 * PI * PI * rr * t * t * 0.85
            } else {
                form.volume() * 0.85
            };
            if on {
                s.draw_w = 400.0 + 350.0 * crew;
            }
            if p.choice("kind") == 3 {
                let w = p.get("spin_rpm") * std::f32::consts::TAU / 60.0;
                s.spin_g = Some(w * w * ring_radius(p) / 9.806_65);
            }
        }
        PartKind::LifeSupport => {
            let e = eclss(p.choice("kind"));
            let crew = p.get("crew");
            s.eclss = Some((p.choice("kind"), crew, p.get("days")));
            if on {
                s.draw_w = e.power_w * crew;
            }
        }
        PartKind::Capsule => {
            s.crew = p.get("crew");
            let form = super::geometry::Form::of(kind, p);
            s.pressurized_m3 = form.volume() * 0.55;
            s.draw_w = 150.0 + 60.0 * s.crew;
            s.battery_wh = 2_000.0 * p.get("crew").max(1.0);
            s.antenna = Some(Antenna {
                kind: 0,
                gain_dbi: 6.0,
                power_w: 20.0,
                frequency: 2.2e9,
            });
        }
        PartKind::Cockpit => {
            s.crew = 1.0;
            s.draw_w = 300.0;
        }
        PartKind::Probe | PartKind::Satellite => {
            s.draw_w = 60.0;
            s.battery_wh = 400.0;
            s.antenna = Some(Antenna {
                kind: 0,
                gain_dbi: 2.0,
                power_w: 5.0,
                frequency: 2.2e9,
            });
            if kind == PartKind::Probe && p.choice("fit") == 0 {
                s.solar_w = SOLAR_CONSTANT * 0.3 * 0.85 * 4.0 * p.get("radius").max(0.3);
            }
        }
        PartKind::ReactionWheel => s.draw_w = 25.0,
        PartKind::Seeker => s.draw_w = 40.0,
        PartKind::Float => {
            let (l, r) = (p.get("length"), p.get("radius"));
            s.float_m3 = match p.choice("kind") {
                0 => PI * r * r * l * 0.8,
                _ => 4.0 / 3.0 * PI * r * r * r,
            };
        }
        PartKind::HeatShield => {
            let r = p.get("radius");
            let m = p
                .material
                .clone()
                .or_else(|| super::materials::get("avcoat"));
            if let Some(m) = m {
                s.shield = Some((
                    PI * r * r * 1.1,
                    m.heat_load_capacity(p.get("thickness_cm") * 0.01),
                ));
            }
        }
        PartKind::Custom => {
            let (vol, area) = custom_volume_area(p);
            match p.choice("function") {
                2 => {
                    s.crew = p.get("crew");
                    s.pressurized_m3 = vol * 0.85;
                    if on {
                        s.draw_w = 300.0 + 350.0 * s.crew;
                    }
                }
                // 250 Wh per litre of pack.
                3 => s.battery_wh = vol * 250_000.0,
                4 => {
                    if on {
                        s.radiator_w =
                            area * 0.5 * 0.85 * STEFAN * (290f32.powi(4) - 200f32.powi(4));
                    }
                }
                5 => s.float_m3 = vol,
                _ => {}
            }
        }
        _ => {}
    }
    if superconductor {
        // No resistive loss anywhere in it: 8 % less draw (typical bus and harness losses).
        s.draw_w *= 0.92;
    }
    s
}

/// A custom part's enclosed volume and skin area, m³ and m².
pub fn custom_volume_area(p: &Params) -> (f32, f32) {
    let (l, rb, rt) = (p.get("length"), p.get("radius_bottom"), p.get("radius_top"));
    let (w, d) = (p.get("width"), p.get("depth"));
    match p.choice("shape") {
        2 => (4.0 / 3.0 * PI * rb.powi(3), 4.0 * PI * rb * rb),
        3 => {
            let body = (l - 2.0 * rb).max(0.0);
            (
                PI * rb * rb * body + 4.0 / 3.0 * PI * rb.powi(3),
                2.0 * PI * rb * body + 4.0 * PI * rb * rb,
            )
        }
        4 => (w * l * d, 2.0 * (w * l + l * d + w * d)),
        7 => {
            let slope = (w * w + l * l).sqrt();
            (0.5 * w * l * d, w * l + d * l + d * slope + w * l)
        }
        5 => {
            let tube = rt.clamp(0.02, rb * 0.95);
            (2.0 * PI * PI * rb * tube * tube, 4.0 * PI * PI * rb * tube)
        }
        6 => {
            // A hexagon across corners of 2r.
            let a = 1.5 * 3f32.sqrt() * rb * rb;
            (a * l, 2.0 * a + 6.0 * rb * l)
        }
        _ => {
            let rt = if p.choice("shape") == 1 {
                rt.min(rb * 0.999)
            } else {
                rt
            };
            let slant = (l * l + (rb - rt).powi(2)).sqrt();
            (
                PI * l / 3.0 * (rb * rb + rb * rt + rt * rt),
                PI * (rb + rt) * slant + PI * (rb * rb + rt * rt),
            )
        }
    }
}

/// The craft's systems added up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemsReport {
    pub sun_distance_au: f32,
    /// Power made in sunlight and in shadow, W.
    pub power_sun_w: f32,
    pub power_shade_w: f32,
    pub draw_w: f32,
    pub battery_wh: f32,
    /// Hours the batteries carry the load in shadow (∞: the plants cover it).
    pub shade_hours: f32,
    pub crew_seats: f32,
    pub pressurized_m3: f32,
    /// Crew the life support serves.
    pub eclss_crew: f32,
    /// Days the supplies last for the crew aboard.
    pub endurance_days: f32,
    /// Share of the oxygen and water made aboard.
    pub air_closure: f32,
    pub water_recovery: f32,
    /// Make-up mass per day for the crew, kg.
    pub makeup_kg_day: f32,
    /// Best link rate at each of [`LINK_RANGES`], bit/s.
    pub link_bps: Vec<f64>,
    /// Heat made, and what radiators and the skin can shed, W.
    pub heat_w: f32,
    pub heat_shed_w: f32,
    pub spin_g: Option<f32>,
    pub float_m3: f32,
    /// Heat shield: face area m², what it takes per m², J/m².
    pub shield: Option<(f32, f32)>,
    /// Weight that exotic matter carries, N (at 1 g).
    pub antigravity_n: f32,
    /// Radiation shielding of the crew areas: aluminium-equivalent areal density, g/cm².
    pub shielding_g_cm2: f32,
    pub problems: Vec<String>,
}

/// The weight a part's exotic matter cancels, kg (its antigravity share of the mass made of
/// that material: all of a custom part, the structure of anything else).
pub fn antigravity_kg(kind: PartKind, p: &Params) -> f32 {
    let Some(m) = &p.material else {
        return 0.0;
    };
    if m.traits.antigravity == 0.0 {
        return 0.0;
    }
    let share = if kind == PartKind::Custom {
        1.0
    } else {
        super::materials::structural_share(kind).max(0.3)
    };
    m.traits.antigravity * super::physics::mass(kind, p).dry_kg * share
}

/// Fixed format for a data rate.
pub fn fmt_rate(bps: f64) -> String {
    if bps >= 1.0e9 {
        format!("{:.1} Gb/s", bps / 1.0e9)
    } else if bps >= 1.0e6 {
        format!("{:.1} Mb/s", bps / 1.0e6)
    } else if bps >= 1.0e3 {
        format!("{:.1} kb/s", bps / 1.0e3)
    } else if bps >= 1.0 {
        format!("{bps:.0} b/s")
    } else {
        "no link".into()
    }
}

/// Fixed format for power.
pub fn fmt_power(w: f32) -> String {
    if w.abs() >= 1.0e6 {
        format!("{:.2} MW", w / 1.0e6)
    } else if w.abs() >= 1.0e3 {
        format!("{:.1} kW", w / 1.0e3)
    } else {
        format!("{w:.0} W")
    }
}

/// The systems of a placed craft at `sun_au` from the Sun.
pub fn report(design: &CraftDesign, placed: &[Placed], sun_au: f32) -> SystemsReport {
    let mut r = SystemsReport {
        sun_distance_au: sun_au,
        ..Default::default()
    };
    let sun = 1.0 / (sun_au * sun_au).max(1e-4);
    let mut best = vec![0.0f64; LINK_RANGES.len()];
    let mut eclss_lines: Vec<(usize, f32, f32)> = Vec::new();
    let mut skin_shed = 0.0;
    let mut shield_area = 0.0;
    let mut shield_areal = 0.0;
    for p in placed {
        let s = part_systems(p.kind, &p.params);
        r.power_sun_w += s.solar_w * sun + s.plant_w;
        r.power_shade_w += s.plant_w;
        r.draw_w += s.draw_w;
        r.battery_wh += s.battery_wh;
        r.crew_seats += s.crew;
        r.pressurized_m3 += s.pressurized_m3;
        r.heat_w += s.draw_w + s.plant_heat_w;
        r.heat_shed_w += s.radiator_w;
        r.float_m3 += s.float_m3;
        if let Some(g) = s.spin_g {
            r.spin_g = Some(r.spin_g.map_or(g, |x: f32| x.max(g)));
        }
        if let Some(sh) = s.shield {
            r.shield = Some(
                r.shield
                    .map_or(sh, |x: (f32, f32)| if sh.0 > x.0 { sh } else { x }),
            );
        }
        if let Some(e) = s.eclss {
            eclss_lines.push(e);
        }
        if let Some(a) = s.antenna {
            for (i, (_, d)) in LINK_RANGES.iter().enumerate() {
                best[i] = best[i].max(a.rate_at(*d));
            }
        }
        // Pressurised parts shed some heat through their skin (about 15 W/m²) and shield
        // their crew with their walls.
        if s.pressurized_m3 > 0.0 {
            let area = super::geometry::Form::of(p.kind, &p.params).area();
            skin_shed += 15.0 * area;
            let mat = p.params.material.as_ref();
            let factor = mat.map_or(1.0, |m| m.shielding);
            let wall = match p.kind {
                PartKind::Habitat if p.params.choice("kind") == 1 => 18.0,
                PartKind::Habitat => 35.0,
                PartKind::Custom => {
                    p.params.get("wall_mm") * 0.001 * mat.map_or(2_840.0, |m| m.density)
                }
                _ => 30.0,
            };
            shield_area += area;
            shield_areal += area * wall * factor;
        }
        r.antigravity_n += antigravity_kg(p.kind, &p.params) * 9.806_65;
    }
    r.heat_shed_w += skin_shed;
    r.link_bps = best;
    if shield_area > 0.0 {
        r.shielding_g_cm2 = shield_areal / shield_area * 0.1;
    }
    let deficit = r.draw_w - r.power_shade_w;
    r.shade_hours = if deficit <= 0.0 {
        f32::INFINITY
    } else {
        r.battery_wh / deficit
    };
    // Life support: the crew aboard (seats), served by the racks.
    let crew = r.crew_seats;
    r.eclss_crew = eclss_lines.iter().map(|e| e.1).sum();
    if crew > 0.0 {
        if eclss_lines.is_empty() {
            r.endurance_days = if placed.iter().any(|p| p.kind == PartKind::Capsule) {
                CAPSULE_DAYS
            } else {
                0.0
            };
            r.makeup_kg_day = eclss(0).makeup_kg_day * crew;
        } else {
            // Supplies pooled; the closures weighted by the crew each rack serves.
            let served: f32 = r.eclss_crew.max(1e-3);
            let mut supplies = 0.0;
            let mut makeup = 0.0;
            for &(kind, n, days) in &eclss_lines {
                let e = eclss(kind);
                supplies += e.makeup_kg_day * n * days;
                makeup += e.makeup_kg_day * n / served;
                r.air_closure += e.air_closure * n / served;
                r.water_recovery += e.water_recovery * n / served;
            }
            r.makeup_kg_day = makeup * crew;
            r.endurance_days = supplies / r.makeup_kg_day.max(1e-3);
            if r.eclss_crew + 0.5 < crew {
                r.problems.push(format!(
                    "life support serves {:.0} of {:.0} crew",
                    r.eclss_crew, crew
                ));
            }
        }
        if r.pressurized_m3 / crew < 10.0 && r.endurance_days > 14.0 {
            r.problems.push(format!(
                "{:.0} m³ each is cramped for a long stay (25 m³ is comfortable)",
                r.pressurized_m3 / crew
            ));
        }
    }
    if r.draw_w > r.power_sun_w + 1.0 {
        r.problems.push(format!(
            "uses {} but makes {} in sunlight",
            fmt_power(r.draw_w),
            fmt_power(r.power_sun_w)
        ));
    }
    if r.heat_w > r.heat_shed_w * 1.05 && r.heat_w > 2_000.0 {
        r.problems.push(format!(
            "makes {} of heat but sheds {}: add radiators",
            fmt_power(r.heat_w),
            fmt_power(r.heat_shed_w)
        ));
    }
    if design.kind.vertical() && r.draw_w > 0.0 && r.shade_hours < 0.6 {
        r.problems.push(format!(
            "batteries last {:.0} min in shadow (a low orbit's night is 36 min)",
            r.shade_hours * 60.0
        ));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    fn params(kind: PartKind, set: &[(&str, f32)]) -> Params {
        let mut p = Part::new(kind);
        for (k, v) in set {
            p.set(k, *v);
        }
        p.all_params()
    }

    #[test]
    fn an_iss_wing_makes_about_its_real_power() {
        // One ISS solar wing: 32,800 silicon cells of 8 × 8 cm (210 m²), 32.8 kW.
        let p = params(PartKind::SolarPanel, &[("area", 210.0), ("cells", 0.0)]);
        let w = part_systems(PartKind::SolarPanel, &p).solar_w;
        assert!((28_000.0..42_000.0).contains(&w), "{w}");
    }

    #[test]
    fn a_dish_reaches_mars_at_kilobits_and_the_moon_at_megabits() {
        // MRO's 3 m dish, 100 W at X band: about 0.5-6 Mb/s from Mars.
        let p = params(
            PartKind::Antenna,
            &[
                ("kind", 1.0),
                ("diameter", 3.0),
                ("band", 1.0),
                ("power_w", 100.0),
            ],
        );
        let a = Antenna::of(&p);
        let mars = a.rate_at(2.25e11);
        assert!((2.0e5..2.0e7).contains(&mars), "{mars}");
        assert!(a.rate_at(3.844e8) > 1.0e8);
        // A laser terminal beats it at Mars (DSOC: 267 Mb/s at 0.2 AU).
        let l = params(
            PartKind::Antenna,
            &[("kind", 3.0), ("diameter", 0.22), ("power_w", 4.0)],
        );
        let dsoc = Antenna::of(&l).rate_at(3.0e10);
        assert!((5.0e7..1.0e9).contains(&dsoc), "{dsoc}");
    }

    #[test]
    fn regenerative_life_support_needs_a_third_of_open_loop_supplies() {
        let open = eclss(0).makeup_kg_day;
        let regen = eclss(1).makeup_kg_day;
        assert!(open > 7.0 && open < 9.0, "{open}");
        assert!(regen < open * 0.45, "{regen}");
    }

    #[test]
    fn a_spin_ring_makes_gravity() {
        // 3.7 rpm on a 36 m radius ring: about 0.55 g.
        let p = params(
            PartKind::Habitat,
            &[("kind", 3.0), ("radius", 12.0), ("spin_rpm", 3.7)],
        );
        let g = part_systems(PartKind::Habitat, &p).spin_g.unwrap();
        assert!((0.4..0.7).contains(&g), "{g}");
    }
}
