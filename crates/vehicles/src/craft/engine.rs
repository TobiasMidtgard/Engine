//! The engine framework: every engine part (a car's powertrain, a propeller engine, a jet, a
//! ship's drive) is designed from the same physical numbers, and [`model`] turns them into
//! everything the craft needs: the full-throttle torque curve, idle and redline, peak power,
//! fuel flow, mass, size, thrust for turbines and the voice the audio module plays.
//!
//! The design *is* the part's params (flat numbers, like every other part), so sliders, undo,
//! saving and compiling all work on it. A [`Standard`] is a named set of those numbers: picking
//! one fills the sliders, and moving any slider makes the engine a custom one ([`which_standard`]
//! works out which standard, if any, a part's numbers are).
//!
//! - **Piston** engines follow the textbook mean-effective-pressure method (Heywood, *Internal
//!   Combustion Engine Fundamentals*): displacement from bore, stroke and cylinders; redline from
//!   the mean piston speed the build can take; indicated pressure from the charge density (boost
//!   and intercooling), volumetric efficiency (peaking at the cam's tuned rpm), fuel-air ratio,
//!   heating value and the cycle's efficiency at its compression ratio; minus friction that grows
//!   with piston speed. A propeller or screw on the shaft limits rpm through its tip speed.
//! - **Turbines** (turbojet, turbofan, turboprop, marine gas turbine) run a one-spool Brayton
//!   cycle with real component efficiencies: pressure ratio from the compressor stages, the fan's
//!   bypass stream, turbine inlet temperature, the jets' velocities or a free power turbine.
//! - **Electric** motors give full torque to their base speed and constant power above it, with
//!   motor, inverter and battery masses from today's packs.
//!
//! Checks against real engines (MAN G95ME-C, PT6A, CFM56-7, F404, Olympus 593, road cars) are
//! the tests at the bottom.

use std::f32::consts::PI;

use engine_core::math::Vec3;
use engine_world::EngineKind;

use super::Params;
use super::catalog::PartKind;

const AIR_R: f32 = 287.05;
const AMBIENT_K: f32 = 288.15;
const AMBIENT_BAR: f32 = 1.01325;
const RPM_TO_RAD: f32 = PI / 30.0;
/// Speed of sound at sea level, m/s (propeller tip limit).
const SOUND_MS: f32 = 340.3;
/// Propeller tips stay under this Mach number at full rpm.
pub const PROP_TIP_MACH: f32 = 0.88;
/// The tip speed a ship screw of diameter `d` m may reach before it cavitates badly, m/s:
/// big slow ship screws ≈ 44 m/s, small fast boat propellers ≈ 65.
pub fn screw_tip_ms(d: f32) -> f32 {
    42.0 + 22.0 / (0.5 + d)
}

/// What kind of engine a part carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Piston,
    Turbine,
    Electric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Inline,
    Vee,
    Flat,
    Radial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fuel {
    Petrol,
    Diesel,
    HeavyFuel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Induction {
    Natural,
    Turbo,
    Supercharged,
}

/// A piston engine's design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piston {
    pub layout: Layout,
    pub cylinders: u32,
    /// m.
    pub bore: f32,
    /// m.
    pub stroke: f32,
    pub two_stroke: bool,
    pub fuel: Fuel,
    pub induction: Induction,
    /// Manifold pressure over the atmosphere at full boost, bar.
    pub boost_bar: f32,
    pub compression: f32,
    pub air_cooled: bool,
    /// Cam and intake tuning, 0 (low-down torque) to 1 (top-end power, revs higher).
    pub tune: f32,
    /// A V engine's angle between its banks, degrees.
    pub bank_deg: f32,
}

impl Piston {
    /// Swept volume, m³.
    pub fn displacement(&self) -> f32 {
        self.cylinders as f32 * PI * 0.25 * self.bore * self.bore * self.stroke
    }

    /// Cylinders per bank (inline 1 bank; V and flat 2; radial cylinders per row).
    pub fn per_bank(&self) -> u32 {
        match self.layout {
            Layout::Inline => self.cylinders,
            Layout::Vee | Layout::Flat => self.cylinders.div_ceil(2),
            Layout::Radial => self.cylinders.div_ceil(self.radial_rows()),
        }
    }

    /// Banks of cylinders (radial: cylinders in each row).
    pub fn banks(&self) -> u32 {
        match self.layout {
            Layout::Inline => 1,
            Layout::Vee | Layout::Flat => 2.min(self.cylinders),
            Layout::Radial => self.per_bank(),
        }
    }

    /// A radial's rows: up to 9 cylinders in a row (odd counts per row fire evenly).
    pub fn radial_rows(&self) -> u32 {
        self.cylinders.div_ceil(9).max(1)
    }

    /// Distance between cylinder centres along the crank, m.
    pub fn pitch(&self) -> f32 {
        // Big crosshead diesels space their cylinders wider (MAN G95: 1.59 m at 950 mm bore).
        let big = ((self.bore - 0.15) / 0.45).clamp(0.0, 1.0);
        self.bore
            * if self.air_cooled {
                1.42
            } else {
                1.22 + 0.45 * big
            }
    }

    /// Crank axis to the top of the block (crank throw, rod, piston), m.
    pub fn deck_height(&self) -> f32 {
        self.stroke * (0.5 + 1.75) + self.bore * 0.55
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurbineKind {
    /// Thrust from the jets (turbojet, or turbofan with a bypass ratio).
    Jet,
    /// A free power turbine drives a shaft (turboprop, marine gas turbine).
    Shaft,
}

/// A gas turbine's design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turbine {
    pub kind: TurbineKind,
    /// Air through the engine (core plus bypass), kg/s.
    pub airflow: f32,
    pub bypass: f32,
    pub fan_pr: f32,
    pub axial: u32,
    pub centrifugal: u32,
    /// Turbine inlet temperature, K.
    pub tit_k: f32,
    pub afterburner: bool,
}

impl Turbine {
    /// Overall pressure ratio: the fan's root, then the axial and centrifugal stages.
    pub fn opr(&self) -> f32 {
        let fan = if self.bypass > 0.05 { self.fan_pr } else { 1.0 };
        (fan * 1.3f32.powi(self.axial as i32) * 4.5f32.powi(self.centrifugal as i32)).max(1.5)
    }

    /// The intake face's diameter (fan or first compressor stage), m.
    pub fn face_diameter(&self) -> f32 {
        let hub = if self.bypass > 0.05 { 0.3 } else { 0.45 };
        // About 200 kg/s per m² of face at Mach 0.6.
        let flux = if self.centrifugal > 0 && self.axial == 0 {
            140.0
        } else {
            200.0
        };
        (4.0 * self.airflow / (PI * flux * (1.0 - hub * hub))).sqrt()
    }
}

/// An electric motor and its battery.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Electric {
    pub power_kw: f32,
    pub base_rpm: f32,
    pub max_rpm: f32,
    pub voltage: f32,
    pub battery_kwh: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Design {
    Piston(Piston),
    Turbine(Turbine),
    Electric(Electric),
}

/// What [`model`] works out for an engine.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineModel {
    pub family: Family,
    /// Full-throttle torque at the crank (or motor shaft), `[rpm, N·m]`, rising rpm. Empty for
    /// jets.
    pub curve: Vec<[f32; 2]>,
    pub idle_rpm: f32,
    pub redline_rpm: f32,
    pub peak_power_w: f32,
    pub peak_power_rpm: f32,
    pub peak_torque_nm: f32,
    pub peak_torque_rpm: f32,
    /// The propeller's or screw's rpm at full power (after the reduction gear).
    pub output_rpm: f32,
    /// Static sea-level thrust (jets, wet with an afterburner), N.
    pub thrust_n: f32,
    /// Jets: thrust without the afterburner, N.
    pub dry_thrust_n: f32,
    /// Fuel at full power, kg/s.
    pub fuel_kg_s: f32,
    /// Shaft engines: g of fuel per kWh at peak power.
    pub bsfc_g_kwh: f32,
    /// Jets: g of fuel per kN of thrust per second (wet with an afterburner).
    pub tsfc_g_kn_s: f32,
    pub mass_kg: f32,
    /// Outside size: width across, height, length along the shaft, m.
    pub size: Vec3,
    pub litres: f32,
    pub cylinders: u32,
    /// Brake mean effective pressure at peak torque, bar.
    pub bmep_bar: f32,
    /// Mean piston speed at the redline, m/s.
    pub piston_speed: f32,
    pub opr: f32,
    pub battery_kwh: f32,
    /// What it sounds like.
    pub sound: EngineKind,
    pub turbo: bool,
    /// Things the designer should know (a propeller limiting rpm, knock, no thrust left).
    pub notes: Vec<String>,
}

impl Default for EngineModel {
    fn default() -> Self {
        Self {
            family: Family::Piston,
            curve: Vec::new(),
            idle_rpm: 0.0,
            redline_rpm: 0.0,
            peak_power_w: 0.0,
            peak_power_rpm: 0.0,
            peak_torque_nm: 0.0,
            peak_torque_rpm: 0.0,
            output_rpm: 0.0,
            thrust_n: 0.0,
            dry_thrust_n: 0.0,
            fuel_kg_s: 0.0,
            bsfc_g_kwh: 0.0,
            tsfc_g_kn_s: 0.0,
            mass_kg: 0.0,
            size: Vec3::ONE,
            litres: 0.0,
            cylinders: 0,
            bmep_bar: 0.0,
            piston_speed: 0.0,
            opr: 0.0,
            battery_kwh: 0.0,
            sound: EngineKind::Piston { cylinders: 4 },
            turbo: false,
            notes: Vec::new(),
        }
    }
}

impl EngineModel {
    /// Full-throttle torque at `rpm` (linear between curve points), N·m.
    pub fn torque_at(&self, rpm: f32) -> f32 {
        let c = &self.curve;
        if c.is_empty() {
            return 0.0;
        }
        if rpm <= c[0][0] {
            return c[0][1];
        }
        for w in c.windows(2) {
            if rpm <= w[1][0] {
                let t = (rpm - w[0][0]) / (w[1][0] - w[0][0]).max(1e-3);
                return w[0][1] + (w[1][1] - w[0][1]) * t;
            }
        }
        c[c.len() - 1][1]
    }

    /// A short name for the engine: "2.0 L inline-4 turbo petrol", "turbofan, bypass 5.1".
    pub fn describe(&self, d: &Design) -> String {
        match d {
            Design::Piston(p) => {
                let layout = match p.layout {
                    Layout::Inline => format!("inline-{}", p.cylinders),
                    Layout::Vee => format!("V{}", p.cylinders),
                    Layout::Flat => format!("flat-{}", p.cylinders),
                    Layout::Radial => {
                        if p.radial_rows() > 1 {
                            format!("{}-row radial {}", p.radial_rows(), p.cylinders)
                        } else {
                            format!("radial {}", p.cylinders)
                        }
                    }
                };
                let ind = match p.induction {
                    Induction::Natural => "",
                    Induction::Turbo => " turbo",
                    Induction::Supercharged => " supercharged",
                };
                let fuel = match p.fuel {
                    Fuel::Petrol => "petrol",
                    Fuel::Diesel => "diesel",
                    Fuel::HeavyFuel => "heavy-fuel",
                };
                let cycle = if p.two_stroke { " two-stroke" } else { "" };
                let l = self.litres;
                let size = if l >= 100.0 {
                    format!("{:.0} L", l)
                } else {
                    format!("{:.1} L", l)
                };
                format!("{size} {layout}{ind}{cycle} {fuel}")
            }
            Design::Turbine(t) => match t.kind {
                TurbineKind::Shaft => format!("gas turbine, pressure ratio {:.1}", self.opr),
                TurbineKind::Jet if t.bypass > 0.05 => format!(
                    "turbofan, bypass {:.1}{}",
                    t.bypass,
                    if t.afterburner { ", afterburner" } else { "" }
                ),
                TurbineKind::Jet => format!(
                    "turbojet{}",
                    if t.afterburner { ", afterburner" } else { "" }
                ),
            },
            Design::Electric(e) => format!("{:.0} kW electric, {:.0} V", e.power_kw, e.voltage),
        }
    }
}

/// The part's engine design from its params (`None` for parts without one).
pub fn design(kind: PartKind, p: &Params) -> Option<Design> {
    let family = match kind {
        PartKind::Jet => Family::Turbine,
        PartKind::Motor => match p.choice("family") {
            1 => Family::Electric,
            _ => Family::Piston,
        },
        PartKind::Propeller | PartKind::Screw => match p.choice("family") {
            1 => Family::Turbine,
            2 => Family::Electric,
            _ => Family::Piston,
        },
        _ => return None,
    };
    Some(match family {
        Family::Piston => Design::Piston(Piston {
            layout: match p.choice("layout") {
                1 => Layout::Vee,
                2 => Layout::Flat,
                3 => Layout::Radial,
                _ => Layout::Inline,
            },
            cylinders: p.get("cylinders").round().max(1.0) as u32,
            bore: p.get("bore_mm").max(10.0) * 1e-3,
            stroke: p.get("stroke_mm").max(10.0) * 1e-3,
            two_stroke: p.choice("strokes") == 1,
            fuel: match p.choice("fuel") {
                1 => Fuel::Diesel,
                2 => Fuel::HeavyFuel,
                _ => Fuel::Petrol,
            },
            induction: match p.choice("induction") {
                1 => Induction::Turbo,
                2 => Induction::Supercharged,
                _ => Induction::Natural,
            },
            boost_bar: p.get("boost_bar").max(0.0),
            compression: p.get("compression").max(4.0),
            air_cooled: p.choice("cooling") == 1,
            tune: p.get("tune").clamp(0.0, 1.0),
            bank_deg: p.get("bank_deg").clamp(30.0, 180.0),
        }),
        Family::Turbine => Design::Turbine(Turbine {
            kind: if kind == PartKind::Jet {
                TurbineKind::Jet
            } else {
                TurbineKind::Shaft
            },
            airflow: p.get("airflow").max(0.2),
            bypass: if kind == PartKind::Jet {
                p.get("bypass").max(0.0)
            } else {
                0.0
            },
            fan_pr: p.get("fan_pr").max(1.05),
            axial: p.get("axial").round().max(0.0) as u32,
            centrifugal: p.get("centrifugal").round().max(0.0) as u32,
            tit_k: p.get("tit_k").max(900.0),
            afterburner: kind == PartKind::Jet && p.flag("afterburner"),
        }),
        Family::Electric => Design::Electric(Electric {
            power_kw: p.get("motor_kw").max(0.5),
            base_rpm: p.get("base_rpm").max(100.0),
            max_rpm: p.get("max_rpm").max(p.get("base_rpm") + 100.0),
            voltage: p.get("voltage").max(6.0),
            battery_kwh: p.get("battery_kwh").max(0.0),
        }),
    })
}

/// The fastest the shaft may turn for what it drives (a propeller's or screw's tips), rpm at
/// the engine.
pub fn shaft_limit(kind: PartKind, p: &Params) -> Option<f32> {
    let d = p.get("diameter").max(0.05);
    let reduction = p.get("reduction").max(1.0);
    match kind {
        PartKind::Propeller => Some(PROP_TIP_MACH * SOUND_MS / (PI * d) * 60.0 * reduction),
        PartKind::Screw => Some(screw_tip_ms(d) / (PI * d) * 60.0 * reduction),
        _ => None,
    }
}

/// Everything about a part's engine (a default model for parts without one).
pub fn model(kind: PartKind, p: &Params) -> EngineModel {
    let Some(d) = design(kind, p) else {
        return EngineModel::default();
    };
    let limit = shaft_limit(kind, p);
    let reduction = p.get("reduction").max(1.0);
    let mut m = match d {
        Design::Piston(e) => piston(&e, limit),
        Design::Turbine(t) => turbine(&t, kind, limit.map(|l| l / reduction), reduction),
        Design::Electric(e) => electric(&e, limit),
    };
    if m.output_rpm == 0.0 {
        m.output_rpm = m.peak_power_rpm / reduction;
    }
    // A reduction gearbox (propeller and ship drives) weighs about 0.08 kg per kW it carries.
    if matches!(kind, PartKind::Propeller | PartKind::Screw)
        && reduction > 1.05
        && m.family != Family::Turbine
    {
        m.mass_kg += 0.08 * m.peak_power_w * 1e-3 + 4.0;
    }
    m
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The rpm a piston engine idles at for its redline (big slow engines idle at a larger share).
fn idle_for(redline: f32, diesel: bool) -> f32 {
    let share = 0.10 + 0.12 * (1.0 - (redline / 7_000.0).min(1.0));
    redline * share * if diesel { 1.1 } else { 1.0 }
}

fn round_rpm(r: f32) -> f32 {
    if r > 2_000.0 {
        (r / 50.0).round() * 50.0
    } else if r > 200.0 {
        (r / 10.0).round() * 10.0
    } else {
        r.round()
    }
}

/// One rpm's full-throttle numbers of a piston engine: (torque N·m, air kg/s, fuel kg/s, IMEP
/// Pa).
struct PistonPoint {
    torque: f32,
    fuel: f32,
    bmep: f32,
}

fn piston(e: &Piston, limit: Option<f32>) -> EngineModel {
    let diesel = e.fuel != Fuel::Petrol;
    let vd = e.displacement();
    let s = e.stroke;
    let mut notes = Vec::new();
    // Redline: the mean piston speed the build takes (petrol from 13 m/s for long-lived aero
    // and marine engines through 19-21 for road cars to 25 for racing; diesels slower, and the
    // bigger the slower: car 13.5, truck 12.8, medium-speed 10, slow two-stroke 9).
    let cm_max = if diesel {
        13.5 - 1.2 * (s.max(0.05) / 0.09).ln() + 2.0 * (e.tune - 0.5)
    } else {
        13.0 + 12.0 * e.tune
    };
    let mut redline = cm_max * 60.0 / (2.0 * s);
    if let Some(l) = limit
        && l < redline
    {
        notes.push(format!(
            "The propeller's tips hold the engine to {:.0} rpm (it could rev to {:.0}): a \
             higher reduction gear lets it make full power.",
            l,
            round_rpm(redline)
        ));
        redline = l;
    }
    let redline = round_rpm(redline);
    let idle = round_rpm(idle_for(redline, diesel));
    let (lhv, fa) = match e.fuel {
        Fuel::Petrol => (44.0e6, 0.074),
        Fuel::Diesel => (42.8e6, 0.050),
        Fuel::HeavyFuel => (40.5e6, 0.043),
    };
    // Gross indicated efficiency: the fuel-air Otto cycle at its compression ratio (petrol), or
    // the diesel cycle, better in big bores (less heat lost to the walls).
    let otto = 1.0 - e.compression.powf(-0.30);
    let mut eta_i = if diesel {
        0.77 * otto + 0.045 * (e.bore.max(0.085) / 0.085).ln()
    } else {
        0.80 * otto
    };
    let boost = if e.induction == Induction::Natural {
        0.0
    } else {
        e.boost_bar
    };
    let pr_max = (AMBIENT_BAR + boost) / AMBIENT_BAR;
    if !diesel {
        // Knock: the end gas's effective compression. Beyond the limit the spark is retarded.
        let r_eff = e.compression * pr_max.powf(0.77);
        if r_eff > 17.5 {
            eta_i *= (1.0 - 0.04 * (r_eff - 17.5)).max(0.6);
            notes.push(format!(
                "Compression {:.1} with {:.1} bar of boost knocks: the spark is retarded and \
                 it loses {:.0} % efficiency.",
                e.compression,
                boost,
                (1.0 - (1.0 - 0.04 * (r_eff - 17.5)).max(0.6)) * 100.0
            ));
        }
    } else if e.compression < 13.0 {
        notes.push("A diesel under compression 13 won't light reliably.".into());
    }
    // Volumetric efficiency peaks at the cam's tuned rpm.
    let tuned = redline
        * if e.two_stroke {
            0.6 + 0.2 * e.tune
        } else if diesel {
            0.40 + 0.20 * e.tune
        } else {
            0.45 + 0.30 * e.tune
        };
    let ev_max = if e.two_stroke {
        // Charge kept in the cylinder (big uniflow diesels scavenge better than ported petrol).
        if diesel { 0.62 } else { 0.55 }
    } else {
        0.86 + 0.08 * e.tune
    };
    let sharp = (0.6 + 0.8 * e.tune) * if e.two_stroke { 0.4 } else { 1.0 };
    let point = |n: f32| -> PistonPoint {
        let ev = ev_max * (1.0 - sharp * ((n - tuned) / redline).powi(2)).max(0.3);
        let b = match e.induction {
            Induction::Natural => 0.0,
            Induction::Supercharged => boost * (0.55 + 0.45 * n / redline),
            Induction::Turbo => {
                let full = redline * if diesel { 0.33 } else { 0.30 + 0.25 * e.tune };
                boost * (0.08 + 0.92 * smoothstep(idle * 1.1, full, n))
            }
        };
        let p_abs = AMBIENT_BAR + b;
        let pr = p_abs / AMBIENT_BAR;
        let t1 = 298.0;
        let t2 = t1 * (1.0 + (pr.powf(0.2857) - 1.0) / 0.70);
        let cooler = match e.induction {
            Induction::Turbo => 0.75,
            Induction::Supercharged => 0.4,
            Induction::Natural => 0.0,
        };
        let t_charge = t2 - cooler * (t2 - t1) + 12.0;
        let rho = p_abs * 1e5 / (AIR_R * t_charge);
        let imep = eta_i * ev * rho * fa * lhv;
        // Friction (Heywood's motored friction against piston speed, at a car's 86 mm
        // stroke): diesels' higher pressures add more, two-strokes have no valve train.
        let k = s * n / 0.086 / 1000.0;
        let mut fmep = 0.75 + 0.10 * k + 0.025 * k * k;
        if diesel {
            fmep += 0.4;
        }
        if e.two_stroke {
            fmep *= 0.75;
        }
        if e.air_cooled {
            fmep -= 0.08;
        }
        let bmep = (imep - fmep * 1e5).max(0.0);
        let per_rev = if e.two_stroke { 1.0 } else { 0.5 };
        let air = ev * rho * vd * n / 60.0 * per_rev;
        // Ported two-strokes lose some fresh charge (and its fuel) out of the exhaust.
        let fuel = air * fa / if e.two_stroke && !diesel { 0.7 } else { 1.0 };
        PistonPoint {
            torque: bmep * vd / (2.0 * PI) * per_rev,
            fuel,
            bmep,
        }
    };
    let samples = 16;
    let mut curve = Vec::with_capacity(samples + 1);
    let (mut pk_p, mut pk_p_rpm, mut pk_t, mut pk_t_rpm, mut fuel_pk, mut bmep_pk) =
        (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for i in 0..=samples {
        let n = idle + (redline - idle) * i as f32 / samples as f32;
        let pt = point(n);
        curve.push([n, pt.torque]);
        let pw = pt.torque * n * RPM_TO_RAD;
        if pw > pk_p {
            pk_p = pw;
            pk_p_rpm = n;
            fuel_pk = pt.fuel;
        }
        if pt.torque > pk_t {
            pk_t = pt.torque;
            pk_t_rpm = n;
            bmep_pk = pt.bmep;
        }
    }
    let litres = vd * 1e3;
    // Mass: alloy petrol blocks ≈ 62·L^0.7 kg (2.0 L ≈ 100 kg, 5.0 L V8 ≈ 190), air-cooled
    // aero engines lighter (O-360: 5.9 L, ≈ 120 kg; radials a little heavier for their
    // crankcase), diesels ≈ 85 kg per litre from cars (2.0 L ≈ 170 kg) to MAN's G95 (≈ 200 t
    // per cylinder).
    let mut mass = if diesel {
        85.0 * litres + 25.0
    } else if e.air_cooled {
        38.0 * litres.powf(0.7) * if e.layout == Layout::Radial { 1.3 } else { 1.0 }
    } else {
        62.0 * litres.powf(0.7)
    };
    if e.two_stroke && !diesel {
        mass *= 0.7;
    }
    mass *= match e.induction {
        Induction::Natural => 1.0,
        Induction::Turbo => 1.08,
        Induction::Supercharged => 1.1,
    };
    let size = piston_size(e);
    let cyl = e.cylinders.min(255) as u8;
    EngineModel {
        family: Family::Piston,
        curve,
        idle_rpm: idle,
        redline_rpm: redline,
        peak_power_w: pk_p,
        peak_power_rpm: pk_p_rpm,
        peak_torque_nm: pk_t,
        peak_torque_rpm: pk_t_rpm,
        output_rpm: 0.0,
        fuel_kg_s: fuel_pk,
        bsfc_g_kwh: if pk_p > 0.0 {
            fuel_pk / pk_p * 3.6e9
        } else {
            0.0
        },
        mass_kg: mass,
        size,
        litres,
        cylinders: e.cylinders,
        bmep_bar: bmep_pk * 1e-5,
        piston_speed: 2.0 * s * redline / 60.0,
        sound: EngineKind::Piston { cylinders: cyl },
        turbo: e.induction == Induction::Turbo,
        notes,
        ..Default::default()
    }
}

/// A piston engine's outside size (width, height, length along the crank), m.
pub fn piston_size(e: &Piston) -> Vec3 {
    let deck = e.deck_height();
    let head = e.bore * if e.air_cooled { 1.0 } else { 1.35 };
    let sump = e.stroke * 0.9 + 0.04;
    let rows = e.per_bank() as f32;
    let length = rows * e.pitch() + e.bore * 0.9 + 0.12;
    match e.layout {
        Layout::Inline => Vec3::new(
            e.bore * 2.6 + e.stroke * 0.6 + 0.08,
            deck + head + sump,
            length,
        ),
        Layout::Vee => {
            let a = (e.bank_deg * 0.5).to_radians();
            let reach = deck + head;
            Vec3::new(
                2.0 * reach * a.sin() + e.bore * 1.4,
                reach * a.cos() + sump + e.bore * 0.6,
                length,
            )
        }
        Layout::Flat => Vec3::new(2.0 * (deck + head), e.bore * 2.6 + sump * 0.6, length),
        Layout::Radial => {
            let d = 2.0 * (deck + head) + e.stroke;
            Vec3::new(
                d,
                d,
                e.radial_rows() as f32 * e.bore * 1.5 + e.stroke * 1.2 + 0.2,
            )
        }
    }
}

/// `tip_rpm`: the fastest its propeller or screw may turn; `reduction`: a ship drive's gear
/// (a turboprop's gearbox is sized for its propeller).
fn turbine(t: &Turbine, kind: PartKind, tip_rpm: Option<f32>, reduction: f32) -> EngineModel {
    let (cp_c, cp_h, g_h) = (1005.0f32, 1150.0f32, 1.333f32);
    // Small engines lose more to tip clearances and leakage (a PT6's compressor ≈ 0.80).
    let small = (1.0 - t.airflow.max(1.0).ln() / 50f32.ln()).clamp(0.0, 1.0);
    let (eta_c, eta_f, eta_t, eta_b, eta_n) =
        (0.86 - 0.09 * small, 0.88, 0.89 - 0.06 * small, 0.99, 0.97);
    let lhv = 43.0e6f32;
    let bpr = t.bypass;
    let fan = bpr > 0.05;
    let opr = t.opr();
    let core = t.airflow / (1.0 + bpr);
    let t0 = AMBIENT_K;
    let p0 = AMBIENT_BAR;
    let k_c = 0.2857;
    let k_h = (g_h - 1.0) / g_h;
    let mut notes = Vec::new();
    // Fan (bypass stream and the core's first boost).
    let fpr = if fan { t.fan_pr } else { 1.0 };
    let t13 = t0 * (1.0 + (fpr.powf(k_c) - 1.0) / eta_f);
    let v19 = if fan {
        (2.0 * cp_c * t13 * eta_n * (1.0 - fpr.powf(-k_c)))
            .max(0.0)
            .sqrt()
    } else {
        0.0
    };
    // Core compressor and burner.
    let t3 = t0 * (1.0 + (opr.powf(k_c) - 1.0) / eta_c);
    let t4 = t.tit_k.max(t3 + 100.0);
    let f = cp_h * (t4 - t3) / (eta_b * lhv - cp_h * t4);
    let p4 = p0 * opr * 0.95;
    // The turbine drives the compressor and the fan.
    let w_need = cp_c * (t3 - t13) + (1.0 + bpr) * cp_c * (t13 - t0);
    let t5 = t4 - w_need / 0.99 / ((1.0 + f) * cp_h);
    let t5s = t4 - (t4 - t5) / eta_t;
    let p5 = p4 * (t5s / t4).max(0.05).powf(1.0 / k_h);
    let (mut thrust, mut shaft_w) = (0.0f32, 0.0f32);
    match t.kind {
        TurbineKind::Jet => {
            let v9 = if p5 > p0 {
                (2.0 * cp_h * t5 * eta_n * (1.0 - (p0 / p5).powf(k_h))).sqrt()
            } else {
                notes.push(
                    "The fan takes all the core's work: no core jet is left. Raise the \
                     turbine temperature or lower the bypass or fan pressure ratio."
                        .into(),
                );
                0.0
            };
            thrust = core * ((1.0 + f) * v9 + bpr * v19);
        }
        TurbineKind::Shaft => {
            // A free power turbine expands to just over the atmosphere (a little jet left).
            let pe = p0 * 1.05;
            if p5 > pe {
                let w = (1.0 + f) * cp_h * eta_t * t5 * (1.0 - (pe / p5).powf(k_h));
                shaft_w = core * w * 0.98;
                let t_out = t5 - w / cp_h;
                let v9 = (2.0 * cp_h * t_out * eta_n * (1.0 - (p0 / pe).powf(k_h))).sqrt();
                thrust = core * (1.0 + f) * v9;
            }
        }
    }
    let dry = thrust;
    let mut fuel = core * f;
    if t.afterburner {
        // Reheat the mixed streams to 2 000 K.
        let tm = ((1.0 + f) * cp_h * t5 + bpr * cp_c * t13) / ((1.0 + f) * cp_h + bpr * cp_c);
        let t7 = 2_000.0f32.max(tm + 100.0);
        let total = core * (1.0 + f + bpr);
        fuel += total * cp_h * (t7 - tm) / (0.9 * lhv);
        thrust = dry * (t7 / tm).sqrt();
    }
    let face = t.face_diameter();
    // Mass: ≈ 20·ṁ^0.8 kg (CFM56-7: 355 kg/s, 2.4 t), heavier per kg/s for small cores and
    // low bypass; an afterburner adds a quarter; a turboprop's gearbox ≈ 0.12 kg per kW.
    let mut mass = 20.0 * t.airflow.powf(0.8) * if fan { 1.0 + 0.6 / (1.0 + bpr) } else { 1.0 };
    if t.afterburner {
        mass *= 1.25;
    }
    let stages = (t.axial + 2 * t.centrifugal) as f32;
    // A centrifugal impeller is about twice the inlet's diameter.
    let casing = face * if t.centrifugal > 0 && !fan { 2.3 } else { 1.18 };
    let mut length = face * (1.25 + 0.11 * stages);
    if fan {
        length += face * 0.35;
    }
    if t.afterburner {
        length += face * 1.6;
    }
    let mut size = Vec3::new(casing, casing, length);
    // Spool speed: compressor tips ≈ 450 m/s.
    let spool_rpm = 450.0 / (PI * face.max(0.1)) * 60.0;
    let mut output = spool_rpm;
    if t.kind == TurbineKind::Shaft {
        mass += 0.12 * shaft_w * 1e-3;
        // Power turbine, exhaust, reduction gearbox and accessories stretch it.
        size.x = casing * 1.35;
        size.y = casing * 1.45;
        size.z += size.x * 2.4;
        // The free power turbine runs at about a third of the gas generator's speed.
        let pt_rpm = spool_rpm * 0.35;
        output = if kind == PartKind::Screw {
            let shaft = pt_rpm.min(tip_rpm.unwrap_or(pt_rpm) * reduction);
            if shaft < pt_rpm * 0.95 {
                notes.push(format!(
                    "The screw's tips hold the power turbine to {:.0} of its {:.0} rpm: a higher \
                     reduction gear suits it better.",
                    shaft, pt_rpm
                ));
            }
            shaft / reduction
        } else {
            tip_rpm.unwrap_or(pt_rpm * 0.1).min(pt_rpm)
        };
    }
    let (curve, torque) = if shaft_w > 0.0 {
        let w = output * RPM_TO_RAD;
        let t_full = shaft_w / w.max(1.0);
        // A free turbine's torque falls with output speed at constant gas power (stalled
        // shaft ≈ twice its full-speed torque).
        let c: Vec<[f32; 2]> = (0..=8)
            .map(|i| {
                let n = output * i as f32 / 8.0;
                [n, t_full * (2.0 - n / output)]
            })
            .collect();
        (c, t_full * 2.0)
    } else {
        (Vec::new(), 0.0)
    };
    let tsfc = if thrust > 1.0 {
        fuel / (thrust * 1e-3) * 1e3
    } else {
        0.0
    };
    EngineModel {
        family: Family::Turbine,
        curve,
        idle_rpm: spool_rpm * 0.6,
        redline_rpm: spool_rpm,
        peak_power_w: shaft_w,
        peak_power_rpm: output,
        peak_torque_nm: torque,
        peak_torque_rpm: 0.0,
        output_rpm: output,
        thrust_n: thrust,
        dry_thrust_n: dry,
        fuel_kg_s: fuel,
        bsfc_g_kwh: if shaft_w > 0.0 {
            fuel / shaft_w * 3.6e9
        } else {
            0.0
        },
        tsfc_g_kn_s: tsfc,
        mass_kg: mass,
        size,
        opr,
        sound: EngineKind::Turbine,
        notes,
        ..Default::default()
    }
}

fn electric(e: &Electric, limit: Option<f32>) -> EngineModel {
    let mut notes = Vec::new();
    let mut max_rpm = e.max_rpm;
    if let Some(l) = limit
        && l < max_rpm
    {
        max_rpm = l.max(200.0);
        notes.push(format!(
            "The propeller's tips hold the motor to {:.0} rpm.",
            max_rpm
        ));
    }
    let base = e.base_rpm.min(max_rpm);
    let p = e.power_kw * 1e3;
    let t = p / (base * RPM_TO_RAD);
    let mut curve = vec![[0.0, t]];
    for i in 1..=10 {
        let n = max_rpm * i as f32 / 10.0;
        if n < base && (i == 1 || n + max_rpm / 10.0 > base) {
            curve.push([n, t]);
        }
        if n >= base {
            if curve.last().is_some_and(|c| c[0] < base) {
                curve.push([base, t]);
            }
            curve.push([n, p / (n * RPM_TO_RAD)]);
        }
    }
    curve.dedup_by(|a, b| (a[0] - b[0]).abs() < 1.0);
    // Motor ≈ 4 kW/kg with its housing, inverter ≈ 25 kW/kg, pack ≈ 6 kg per kWh; low
    // voltages need heavier copper.
    let motor = e.power_kw / 4.0 * (1.0 + 40.0 / e.voltage) + 3.0;
    let mass = motor + e.power_kw / 25.0 + 6.0 * e.battery_kwh;
    let d = 0.12 * (e.power_kw / 10.0).powf(0.3).max(0.6);
    if e.power_kw * 1e3 / e.voltage > 1_500.0 {
        notes.push(format!(
            "{:.0} A at {:.0} V: a higher voltage would need thinner cables.",
            e.power_kw * 1e3 / e.voltage,
            e.voltage
        ));
    }
    EngineModel {
        family: Family::Electric,
        curve,
        idle_rpm: 0.0,
        redline_rpm: max_rpm,
        peak_power_w: p,
        peak_power_rpm: base,
        peak_torque_nm: t,
        peak_torque_rpm: 0.0,
        output_rpm: 0.0,
        mass_kg: mass,
        size: Vec3::new(d * 1.3, d * 1.3, d * 1.6),
        battery_kwh: e.battery_kwh,
        sound: EngineKind::Electric,
        notes,
        ..Default::default()
    }
}

// ----------------------------------------------------------------------------------------
// Standard engines
// ----------------------------------------------------------------------------------------

/// A ready-made engine: a name and the params that differ from the part's defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standard {
    pub name: &'static str,
    pub blurb: &'static str,
    pub values: &'static [(&'static str, f32)],
}

/// Params that belong to the engine design (a standard sets all of them; propeller size,
/// blades, gears and the steerable drive are the vehicle's own).
pub fn is_engine_key(key: &str) -> bool {
    !matches!(key, "diameter" | "blades" | "drive" | "gears" | "cowl")
}

pub static CAR_STANDARDS: &[Standard] = &[
    Standard {
        name: "1.6 I4",
        blurb: "Small naturally aspirated petrol four: 86 kW, revs to 7 000.",
        values: &[
            ("layout", 0.0),
            ("cylinders", 4.0),
            ("bore_mm", 79.0),
            ("stroke_mm", 81.5),
            ("induction", 0.0),
            ("boost_bar", 0.0),
            ("compression", 11.0),
            ("tune", 0.5),
        ],
    },
    Standard {
        name: "2.0 I4 turbo",
        blurb: "Intercooled turbo petrol four: 190 kW, 375 N·m from 3 000 rpm.",
        values: &[],
    },
    Standard {
        name: "3.0 I6 turbo",
        blurb: "Smooth turbocharged straight six: 300 kW.",
        values: &[
            ("cylinders", 6.0),
            ("bore_mm", 84.0),
            ("stroke_mm", 89.6),
            ("boost_bar", 0.9),
            ("compression", 10.2),
            ("tune", 0.6),
        ],
    },
    Standard {
        name: "5.0 V8",
        blurb: "Naturally aspirated 90° V8: 310 kW at 7 000 rpm, crossplane rumble.",
        values: &[
            ("layout", 1.0),
            ("cylinders", 8.0),
            ("bore_mm", 93.0),
            ("stroke_mm", 92.7),
            ("induction", 0.0),
            ("boost_bar", 0.0),
            ("compression", 12.0),
            ("tune", 0.85),
            ("bank_deg", 90.0),
        ],
    },
    Standard {
        name: "6.5 V12",
        blurb: "Naturally aspirated 65° V12 for supercars: 460 kW, revs to 8 400.",
        values: &[
            ("layout", 1.0),
            ("cylinders", 12.0),
            ("bore_mm", 95.0),
            ("stroke_mm", 76.4),
            ("induction", 0.0),
            ("boost_bar", 0.0),
            ("compression", 13.5),
            ("tune", 0.7),
            ("bank_deg", 65.0),
        ],
    },
    Standard {
        name: "2.0 diesel",
        blurb: "Common-rail turbodiesel four: 113 kW, 360 N·m at 2 000 rpm.",
        values: &[
            ("bore_mm", 81.0),
            ("stroke_mm", 95.5),
            ("fuel", 1.0),
            ("boost_bar", 1.9),
            ("compression", 16.2),
            ("tune", 0.4),
        ],
    },
    Standard {
        name: "3.0 V6 diesel",
        blurb: "60° V6 turbodiesel for pickups: 177 kW, 540 N·m at 2 000 rpm.",
        values: &[
            ("layout", 1.0),
            ("cylinders", 6.0),
            ("bore_mm", 83.0),
            ("stroke_mm", 91.4),
            ("fuel", 1.0),
            ("boost_bar", 1.9),
            ("compression", 16.0),
            ("tune", 0.4),
            ("bank_deg", 60.0),
        ],
    },
    Standard {
        name: "150 kW electric",
        blurb: "Permanent-magnet motor, 60 kWh pack.",
        values: &[
            ("family", 1.0),
            ("motor_kw", 150.0),
            ("base_rpm", 4_500.0),
            ("max_rpm", 14_000.0),
            ("voltage", 400.0),
            ("battery_kwh", 60.0),
        ],
    },
    Standard {
        name: "350 kW electric",
        blurb: "Twin-motor performance drive on an 800 V, 90 kWh pack.",
        values: &[
            ("family", 1.0),
            ("motor_kw", 350.0),
            ("base_rpm", 5_500.0),
            ("max_rpm", 16_000.0),
            ("voltage", 800.0),
            ("battery_kwh", 90.0),
        ],
    },
];

pub static PROP_STANDARDS: &[Standard] = &[
    Standard {
        name: "Flat-4 air-cooled",
        blurb: "5.9 L opposed four of light trainers: 135 kW at 2 700 rpm, direct drive.",
        values: &[],
    },
    Standard {
        name: "Flat-6 air-cooled",
        blurb: "8.5 L opposed six for fast tourers, turbocharged for altitude.",
        values: &[
            ("cylinders", 6.0),
            ("bore_mm", 133.0),
            ("stroke_mm", 102.0),
            ("induction", 1.0),
            ("boost_bar", 0.45),
            ("compression", 7.5),
        ],
    },
    Standard {
        name: "Radial 9",
        blurb: "30 L nine-cylinder radial with a geared supercharger: 870 kW.",
        values: &[
            ("layout", 3.0),
            ("cylinders", 9.0),
            ("bore_mm", 155.6),
            ("stroke_mm", 174.6),
            ("induction", 2.0),
            ("boost_bar", 1.1),
            ("compression", 6.7),
            ("reduction", 1.45),
            ("tune", 0.1),
        ],
    },
    Standard {
        name: "Twin radial 18",
        blurb: "46 L two-row radial of heavy fighters and bombers: 1 550 kW.",
        values: &[
            ("layout", 3.0),
            ("cylinders", 18.0),
            ("bore_mm", 146.0),
            ("stroke_mm", 152.0),
            ("induction", 2.0),
            ("boost_bar", 1.25),
            ("compression", 6.65),
            ("reduction", 2.0),
            ("tune", 0.05),
        ],
    },
    Standard {
        name: "V12 liquid-cooled",
        blurb: "27 L 60° V12 with a two-stage supercharger: 1 000 kW.",
        values: &[
            ("layout", 1.0),
            ("cylinders", 12.0),
            ("bore_mm", 137.2),
            ("stroke_mm", 152.4),
            ("induction", 2.0),
            ("boost_bar", 1.4),
            ("compression", 6.0),
            ("cooling", 0.0),
            ("bank_deg", 60.0),
            ("reduction", 2.4),
            ("tune", 0.18),
        ],
    },
    Standard {
        name: "Turboprop 600 kW",
        blurb: "Free-turbine turboprop: 3 axial + 1 centrifugal stages, reverse flow.",
        values: &[
            ("family", 1.0),
            ("airflow", 3.0),
            ("axial", 3.0),
            ("centrifugal", 1.0),
            ("tit_k", 1_280.0),
        ],
    },
    Standard {
        name: "Turboprop 1 100 kW",
        blurb: "Bigger free-turbine turboprop for commuters and utility planes.",
        values: &[
            ("family", 1.0),
            ("airflow", 4.8),
            ("axial", 4.0),
            ("centrifugal", 1.0),
            ("tit_k", 1_330.0),
        ],
    },
    Standard {
        name: "Light electric",
        blurb: "60 kW motor for electric trainers, 25 kWh pack.",
        values: &[
            ("family", 2.0),
            ("motor_kw", 60.0),
            ("base_rpm", 2_000.0),
            ("max_rpm", 2_600.0),
            ("voltage", 400.0),
            ("battery_kwh", 25.0),
        ],
    },
];

pub static JET_STANDARDS: &[Standard] = &[
    Standard {
        name: "Small turbojet",
        blurb: "Single-spool turbojet of trainers and drones.",
        values: &[
            ("airflow", 20.0),
            ("bypass", 0.0),
            ("axial", 8.0),
            ("tit_k", 1_150.0),
        ],
    },
    Standard {
        name: "Business turbofan",
        blurb: "Bypass 4 fan for business jets: quiet and frugal.",
        values: &[
            ("airflow", 85.0),
            ("bypass", 4.2),
            ("fan_pr", 1.65),
            ("axial", 4.0),
            ("centrifugal", 1.0),
            ("tit_k", 1_450.0),
        ],
    },
    Standard {
        name: "Airliner turbofan",
        blurb: "High-bypass fan of narrow-body airliners: 110 kN.",
        values: &[],
    },
    Standard {
        name: "Fighter, afterburning",
        blurb: "Low-bypass fan with afterburner: 55 kN dry, 77 kN wet.",
        values: &[
            ("airflow", 66.0),
            ("bypass", 0.34),
            ("fan_pr", 3.4),
            ("axial", 7.0),
            ("tit_k", 1_640.0),
            ("afterburner", 1.0),
        ],
    },
    Standard {
        name: "Supersonic turbojet",
        blurb: "Big afterburning turbojet for supersonic cruise.",
        values: &[
            ("airflow", 190.0),
            ("bypass", 0.0),
            ("axial", 10.0),
            ("tit_k", 1_450.0),
            ("afterburner", 1.0),
        ],
    },
];

pub static SCREW_STANDARDS: &[Standard] = &[
    Standard {
        name: "Outboard two-stroke",
        blurb: "2.6 L V6 two-stroke outboard: 110 kW and loud.",
        values: &[
            ("layout", 1.0),
            ("cylinders", 6.0),
            ("bore_mm", 92.0),
            ("stroke_mm", 68.0),
            ("strokes", 1.0),
            ("fuel", 0.0),
            ("induction", 0.0),
            ("boost_bar", 0.0),
            ("compression", 7.0),
            ("tune", 0.0),
            ("bank_deg", 60.0),
            ("reduction", 1.9),
        ],
    },
    Standard {
        name: "Petrol V8 sterndrive",
        blurb: "6.1 L marine V8 on a sterndrive leg for fast runabouts.",
        values: &[
            ("layout", 1.0),
            ("cylinders", 8.0),
            ("bore_mm", 103.0),
            ("stroke_mm", 92.0),
            ("fuel", 0.0),
            ("induction", 0.0),
            ("boost_bar", 0.0),
            ("compression", 10.4),
            ("tune", 0.45),
            ("bank_deg", 90.0),
            ("reduction", 2.2),
        ],
    },
    Standard {
        name: "Inboard diesel",
        blurb: "8.3 L six-cylinder turbodiesel for workboats and cruisers: 340 kW.",
        values: &[],
    },
    Standard {
        name: "Medium-speed diesel",
        blurb: "Eight cylinders of 32 cm bore for ferries and tugs: 3.2 MW at 800 rpm.",
        values: &[
            ("cylinders", 8.0),
            ("bore_mm", 320.0),
            ("stroke_mm", 400.0),
            ("fuel", 2.0),
            ("boost_bar", 2.6),
            ("compression", 16.0),
            ("tune", 0.0),
            ("reduction", 5.0),
        ],
    },
    Standard {
        name: "Slow-speed two-stroke",
        blurb: "The biggest diesels: 95 cm bore, 3.46 m stroke, 6.5 MW a cylinder at 83 rpm.",
        values: &[
            ("cylinders", 6.0),
            ("bore_mm", 950.0),
            ("stroke_mm", 3_460.0),
            ("strokes", 1.0),
            ("fuel", 2.0),
            ("boost_bar", 2.45),
            ("compression", 22.0),
            ("tune", 0.7),
            ("reduction", 1.0),
        ],
    },
    Standard {
        name: "Marine gas turbine",
        blurb: "Aero-derived gas turbine of fast ferries and frigates: 25 MW.",
        values: &[
            ("family", 1.0),
            ("airflow", 70.0),
            ("axial", 11.0),
            ("tit_k", 1_500.0),
            ("reduction", 20.0),
        ],
    },
    Standard {
        name: "Electric pod",
        blurb: "Podded electric drive, battery-electric harbour ferry.",
        values: &[
            ("family", 2.0),
            ("motor_kw", 400.0),
            ("base_rpm", 900.0),
            ("max_rpm", 1_200.0),
            ("voltage", 1_000.0),
            ("battery_kwh", 1_500.0),
            ("reduction", 1.0),
        ],
    },
];

/// The standard engines for a part.
pub fn standards(kind: PartKind) -> &'static [Standard] {
    match kind {
        PartKind::Motor => CAR_STANDARDS,
        PartKind::Propeller => PROP_STANDARDS,
        PartKind::Jet => JET_STANDARDS,
        PartKind::Screw => SCREW_STANDARDS,
        _ => &[],
    }
}

/// A standard's value for one param (the part's default where the standard leaves it).
pub fn standard_value(kind: PartKind, s: &Standard, key: &str) -> Option<f32> {
    let spec = kind.def().param(key)?;
    Some(
        s.values
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(spec.default, |(_, v)| *v),
    )
}

/// Every engine param of a standard, ready for a part.
pub fn standard_params(kind: PartKind, name: &str) -> Vec<(&'static str, f32)> {
    let Some(s) = standards(kind).iter().find(|s| s.name == name) else {
        return Vec::new();
    };
    kind.def()
        .params
        .iter()
        .filter(|p| is_engine_key(p.key))
        .filter_map(|p| Some((p.key, standard_value(kind, s, p.key)?)))
        .collect()
}

/// Which standard the part's engine numbers are, if any.
pub fn which_standard(kind: PartKind, p: &Params) -> Option<usize> {
    standards(kind).iter().position(|s| {
        kind.def()
            .params
            .iter()
            .filter(|spec| is_engine_key(spec.key) && relevant(kind, p, spec.key))
            .all(|spec| {
                standard_value(kind, s, spec.key)
                    .is_some_and(|v| (v - p.get(spec.key)).abs() <= spec.step * 0.25 + 1e-4)
            })
    })
}

/// Whether a param matters for the part's engine as designed (the panel hides the others).
pub fn relevant(kind: PartKind, p: &Params, key: &str) -> bool {
    let Some(d) = design(kind, p) else {
        return true;
    };
    const PISTON: &[&str] = &[
        "layout",
        "cylinders",
        "bore_mm",
        "stroke_mm",
        "strokes",
        "fuel",
        "induction",
        "boost_bar",
        "compression",
        "cooling",
        "tune",
        "bank_deg",
    ];
    const TURBINE: &[&str] = &[
        "airflow",
        "bypass",
        "fan_pr",
        "axial",
        "centrifugal",
        "tit_k",
        "afterburner",
    ];
    const ELECTRIC: &[&str] = &["motor_kw", "base_rpm", "max_rpm", "voltage", "battery_kwh"];
    match d {
        Design::Piston(e) => {
            if TURBINE.contains(&key) || ELECTRIC.contains(&key) {
                return false;
            }
            match key {
                "boost_bar" => e.induction != Induction::Natural,
                "bank_deg" => e.layout == Layout::Vee,
                _ => true,
            }
        }
        Design::Turbine(t) => {
            if PISTON.contains(&key) || ELECTRIC.contains(&key) {
                return false;
            }
            match key {
                "fan_pr" => t.bypass > 0.05,
                // A turbine's reduction gear is sized for the propeller by itself.
                "reduction" => kind == PartKind::Screw,
                _ => true,
            }
        }
        Design::Electric(_) => !(PISTON.contains(&key) || TURBINE.contains(&key)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    fn params(kind: PartKind, name: &str) -> Params {
        let mut part = Part::new(kind);
        for (k, v) in standard_params(kind, name) {
            part.set(k, v);
        }
        part.all_params()
    }

    fn std_model(kind: PartKind, name: &str) -> EngineModel {
        model(kind, &params(kind, name))
    }

    fn within(v: f32, lo: f32, hi: f32, what: &str) {
        assert!((lo..=hi).contains(&v), "{what}: {v} not in {lo}..{hi}");
    }

    #[test]
    fn every_standard_is_recognised_and_defaults_are_a_standard() {
        for kind in [
            PartKind::Motor,
            PartKind::Propeller,
            PartKind::Jet,
            PartKind::Screw,
        ] {
            for (i, s) in standards(kind).iter().enumerate() {
                for (k, _) in s.values {
                    assert!(kind.def().param(k).is_some(), "{}: no param {k}", s.name);
                }
                let p = params(kind, s.name);
                assert_eq!(
                    which_standard(kind, &p),
                    Some(i),
                    "{} {}",
                    kind.def().id,
                    s.name
                );
                let m = model(kind, &p);
                assert!(
                    m.peak_power_w > 0.0 || m.thrust_n > 0.0,
                    "{} makes nothing",
                    s.name
                );
                assert!(m.mass_kg > 0.0 && m.mass_kg.is_finite());
            }
            let def = Part::new(kind).all_params();
            assert!(
                which_standard(kind, &def).is_some(),
                "{}'s defaults are no standard",
                kind.def().id
            );
        }
    }

    #[test]
    fn car_engines_match_road_cars() {
        // 1.6 NA: ≈ 85-95 kW, 150-165 N·m.
        let m = std_model(PartKind::Motor, "1.6 I4");
        within(m.peak_power_w / 1e3, 80.0, 100.0, "1.6 kW");
        within(m.peak_torque_nm, 140.0, 175.0, "1.6 N·m");
        within(m.bmep_bar, 10.5, 13.5, "NA petrol BMEP");
        within(m.bsfc_g_kwh, 235.0, 320.0, "petrol BSFC");
        // 2.0 turbo: ≈ 170-200 kW, 350-400 N·m (BMEP ≈ 22 bar).
        let m = std_model(PartKind::Motor, "2.0 I4 turbo");
        within(m.peak_power_w / 1e3, 160.0, 215.0, "2.0T kW");
        within(m.bmep_bar, 19.0, 25.0, "turbo petrol BMEP");
        within(m.litres, 1.95, 2.05, "2.0T litres");
        within(m.mass_kg, 90.0, 160.0, "2.0T mass");
        // 5.0 V8: ≈ 300-340 kW at 7 000+.
        let m = std_model(PartKind::Motor, "5.0 V8");
        within(m.peak_power_w / 1e3, 280.0, 360.0, "V8 kW");
        within(m.redline_rpm, 6_800.0, 8_000.0, "V8 redline");
        // Diesel: ≈ 110-140 kW, 320-400 N·m, BMEP ≈ 20, BSFC ≈ 200-230.
        let m = std_model(PartKind::Motor, "2.0 diesel");
        within(m.peak_power_w / 1e3, 100.0, 150.0, "diesel kW");
        within(m.bmep_bar, 18.0, 24.0, "car diesel BMEP");
        within(m.bsfc_g_kwh, 195.0, 240.0, "diesel BSFC");
        within(m.redline_rpm, 3_900.0, 5_000.0, "diesel redline");
        assert!(m.peak_torque_rpm < 2_800.0, "diesel torque low down");
    }

    #[test]
    fn slow_speed_two_stroke_matches_man_g95() {
        // MAN G95ME-C: 950 × 3 460 mm, 21 bar, 6.87 MW a cylinder at 80 rpm, 158-162 g/kWh.
        let m = std_model(PartKind::Screw, "Slow-speed two-stroke");
        let per_cyl = m.peak_power_w / m.cylinders as f32;
        within(per_cyl / 1e6, 5.6, 7.6, "MW per cylinder");
        within(m.redline_rpm, 70.0, 100.0, "G95 rpm");
        within(m.bmep_bar, 17.5, 23.0, "G95 BMEP");
        within(m.bsfc_g_kwh, 150.0, 180.0, "G95 SFOC");
        within(
            m.mass_kg / m.cylinders as f32 / 1e3,
            120.0,
            300.0,
            "t per cylinder",
        );
    }

    #[test]
    fn turboprop_matches_the_pt6_family() {
        // PT6A: 3-4 axial + 1 centrifugal, OPR 7-10.8, 430-1 450 kW, 330-408 g/kWh, 120-240 kg.
        for name in ["Turboprop 600 kW", "Turboprop 1 100 kW"] {
            // On a 2.4 m propeller, like a King Air's.
            let mut p = params(PartKind::Propeller, name);
            for v in p.values.iter_mut() {
                if v.0 == "diameter" {
                    v.1 = 2.4;
                }
            }
            let m = model(PartKind::Propeller, &p);
            within(m.opr, 7.0, 13.0, "PT6 OPR");
            within(m.peak_power_w / 1e3, 430.0, 1_450.0, "PT6 kW");
            within(m.bsfc_g_kwh, 280.0, 420.0, "PT6 SFC");
            within(m.mass_kg, 110.0, 300.0, "PT6 mass");
            within(m.output_rpm, 1_500.0, 2_600.0, "prop rpm");
        }
    }

    #[test]
    fn jets_match_real_engines() {
        // CFM56-7B: ≈ 120 kN, TSFC ≈ 9-11 g/(kN·s) static, ≈ 2.4 t.
        let m = std_model(PartKind::Jet, "Airliner turbofan");
        within(m.thrust_n / 1e3, 100.0, 145.0, "CFM56 kN");
        within(m.tsfc_g_kn_s, 8.0, 12.5, "high-bypass TSFC");
        within(m.mass_kg, 1_900.0, 3_000.0, "CFM56 mass");
        within(m.opr, 25.0, 45.0, "CFM56 OPR");
        // F404: ≈ 49 kN dry, 79 wet, ≈ 1 t.
        let m = std_model(PartKind::Jet, "Fighter, afterburning");
        within(m.dry_thrust_n / 1e3, 40.0, 62.0, "F404 dry");
        within(m.thrust_n / 1e3, 65.0, 95.0, "F404 wet");
        within(m.mass_kg, 700.0, 1_300.0, "F404 mass");
        assert!(
            m.tsfc_g_kn_s > 35.0,
            "afterburner thirst: {}",
            m.tsfc_g_kn_s
        );
        // A turbojet is thirstier than a turbofan dry.
        let tj = std_model(PartKind::Jet, "Small turbojet");
        assert!(tj.tsfc_g_kn_s > 22.0, "turbojet TSFC {}", tj.tsfc_g_kn_s);
    }

    #[test]
    fn propeller_tips_limit_a_direct_drive() {
        let mut p = params(PartKind::Propeller, "Flat-4 air-cooled");
        let m = model(PartKind::Propeller, &p);
        within(m.redline_rpm, 2_500.0, 3_100.0, "direct-drive flat four");
        within(m.peak_power_w / 1e3, 110.0, 165.0, "flat four kW");
        // A bigger propeller turns slower.
        for v in p.values.iter_mut() {
            if v.0 == "diameter" {
                v.1 = 3.0;
            }
        }
        let big = model(PartKind::Propeller, &p);
        assert!(big.redline_rpm < m.redline_rpm * 0.75);
        assert!(!big.notes.is_empty());
    }

    #[test]
    fn electric_holds_torque_then_power() {
        let m = std_model(PartKind::Motor, "150 kW electric");
        let t0 = m.torque_at(100.0);
        assert!((t0 - m.torque_at(4_000.0)).abs() < 1.0);
        let p_hi = m.torque_at(12_000.0) * 12_000.0 * RPM_TO_RAD;
        within(p_hi / 1e3, 145.0, 155.0, "constant power");
        within(m.mass_kg, 380.0, 520.0, "motor + pack");
    }

    #[test]
    fn bigger_boost_makes_more_torque_until_it_knocks() {
        let mut p = params(PartKind::Motor, "2.0 I4 turbo");
        let base = model(PartKind::Motor, &p).peak_torque_nm;
        for v in p.values.iter_mut() {
            if v.0 == "boost_bar" {
                v.1 = 2.2;
            }
        }
        let m = model(PartKind::Motor, &p);
        assert!(
            m.peak_torque_nm > base * 1.1,
            "{} vs {base}",
            m.peak_torque_nm
        );
        assert!(m.notes.iter().any(|n| n.contains("knock")));
    }
}

#[cfg(test)]
mod print {
    use super::*;
    use crate::craft::Part;

    /// `cargo test -p engine_vehicles --lib engine::print -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn print_standards() {
        for kind in [
            PartKind::Motor,
            PartKind::Propeller,
            PartKind::Jet,
            PartKind::Screw,
        ] {
            for s in standards(kind) {
                let mut part = Part::new(kind);
                for (k, v) in standard_params(kind, s.name) {
                    part.set(k, v);
                }
                let p = part.all_params();
                let m = model(kind, &p);
                println!(
                    "{:10} {:24} {:7.0} kW @{:6.0} | {:7.0} Nm @{:5.0} | red {:6.0} idle {:5.0} | \
                     L {:7.2} bmep {:5.1} Cm {:4.1} | bsfc {:5.0} | thr {:6.1} kN dry {:6.1} tsfc {:5.1} \
                     opr {:5.1} | {:8.0} kg | size {:.2} {:.2} {:.2} | out {:5.0} | {}",
                    kind.def().id,
                    s.name,
                    m.peak_power_w / 1e3,
                    m.peak_power_rpm,
                    m.peak_torque_nm,
                    m.peak_torque_rpm,
                    m.redline_rpm,
                    m.idle_rpm,
                    m.litres,
                    m.bmep_bar,
                    m.piston_speed,
                    m.bsfc_g_kwh,
                    m.thrust_n / 1e3,
                    m.dry_thrust_n / 1e3,
                    m.tsfc_g_kn_s,
                    m.opr,
                    m.mass_kg,
                    m.size.x,
                    m.size.y,
                    m.size.z,
                    m.output_rpm,
                    m.notes.join(" / ")
                );
            }
        }
    }
}
