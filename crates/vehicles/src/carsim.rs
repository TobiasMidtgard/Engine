//! The parts of a car that heat up, wear out and bend: tire compounds with a three-node
//! temperature model (tread surface, carcass, inflation gas), tread wear and aquaplaning;
//! brake discs that heat, fade and boil their fluid; dampers that fade when hot; suspension
//! geometry (camber, toe, caster) and the springs' preload, progression and bump stops.
//!
//! Numbers come from tire and brake engineering references:
//! - peak friction per compound on dry, wet, snow and ice (studded / studless winter tire
//!   studies: on ice a summer tire grips ≈ 0.1–0.15, a studless winter tire ≈ 0.2, a
//!   studded one ≈ 0.3; on packed snow 0.15–0.2 against ≈ 0.35 for winter tires);
//! - Horne's hydroplaning speed, v ≈ 6.36·√p km/h with p in kPa (≈ 94 km/h at 2.2 bar),
//!   lower on worn tread and deep water;
//! - brake pads' friction against temperature (street pads fade above ≈ 450 °C, race pads
//!   work from ≈ 200 to 750 °C) and DOT 4 fluid's ≈ 260 °C dry boiling point.

use engine_core::math::smoothstep;
use engine_core::prelude::*;
use engine_world::{Deformation, SurfaceCell, SurfaceMaterial};

use crate::tire::{REFERENCE_SURFACE_FRICTION, TireModel};

/// Absolute zero offset, K.
const KELVIN: f32 = 273.15;
/// Atmospheric pressure, bar.
const ATM: f32 = 1.013;

// ------------------------------------------------------------------------ tires

/// A tire's rubber and tread pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Compound {
    /// Everyday summer tire: long life, works from cold.
    #[default]
    Street,
    /// Ultra-high-performance summer tire.
    Performance,
    /// Track-day semi-slick (shallow tread).
    SemiSlick,
    /// Racing slick: no tread, the most dry grip, useless in the wet.
    Slick,
    /// All-season: a compromise for mild winters.
    AllSeason,
    /// Studless winter tire: soft, siped, for snow and ice.
    Winter,
    /// Studded winter tire: steel studs bite into ice.
    Studded,
}

/// What a compound does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompoundData {
    pub name: &'static str,
    /// Peak friction on dry asphalt, wet asphalt, packed snow and ice.
    pub dry: f32,
    pub wet: f32,
    pub snow: f32,
    pub ice: f32,
    /// Grip window: the tread works best at `optimum_c`, within ± `window_c`.
    pub optimum_c: f32,
    pub window_c: f32,
    /// Grip lost at the window's edges (0.1 = 10 %).
    pub sensitivity: f32,
    /// Tread worn per joule of sliding energy, mm/J.
    pub wear_mm_per_j: f32,
    /// New tread depth, mm.
    pub tread_mm: f32,
}

impl Compound {
    pub const ALL: [Compound; 7] = [
        Compound::Street,
        Compound::Performance,
        Compound::SemiSlick,
        Compound::Slick,
        Compound::AllSeason,
        Compound::Winter,
        Compound::Studded,
    ];

    pub fn data(self) -> CompoundData {
        let c = |name, dry, wet, snow, ice, optimum_c, window_c, sensitivity, wear, tread_mm| {
            CompoundData {
                name,
                dry,
                wet,
                snow,
                ice,
                optimum_c,
                window_c,
                sensitivity,
                wear_mm_per_j: wear,
                tread_mm,
            }
        };
        match self {
            Compound::Street => c(
                "street", 0.95, 0.70, 0.18, 0.14, 40.0, 50.0, 0.04, 3.0e-8, 8.0,
            ),
            Compound::Performance => c(
                "performance",
                1.05,
                0.75,
                0.15,
                0.13,
                70.0,
                45.0,
                0.12,
                5.0e-8,
                7.5,
            ),
            Compound::SemiSlick => c(
                "semi-slick",
                1.25,
                0.62,
                0.10,
                0.10,
                85.0,
                32.0,
                0.22,
                1.0e-7,
                4.0,
            ),
            Compound::Slick => c(
                "slick", 1.45, 0.35, 0.08, 0.07, 95.0, 25.0, 0.35, 2.0e-7, 0.0,
            ),
            Compound::AllSeason => c(
                "all-season",
                0.92,
                0.68,
                0.28,
                0.16,
                35.0,
                45.0,
                0.08,
                4.0e-8,
                8.5,
            ),
            Compound::Winter => c(
                "winter", 0.85, 0.62, 0.36, 0.22, 5.0, 35.0, 0.12, 6.0e-8, 9.0,
            ),
            Compound::Studded => c(
                "studded", 0.80, 0.55, 0.37, 0.32, 5.0, 35.0, 0.12, 6.0e-8, 9.5,
            ),
        }
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i.min(Self::ALL.len() - 1)]
    }
}

/// A tire's temperatures, pressure and tread (written every step).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TireState {
    /// Set once the state has been started from the air temperature.
    pub ready: bool,
    /// Tread surface, carcass and inflation gas temperatures, °C.
    pub surface_c: f32,
    pub carcass_c: f32,
    pub gas_c: f32,
    /// Hot inflation pressure, bar (gauge).
    pub pressure_bar: f32,
    /// Tread left, mm, and the new depth.
    pub tread_mm: f32,
    pub new_tread_mm: f32,
    /// Distance rolled, m, and tread worn over it, mm.
    pub distance_m: f32,
    pub worn_mm: f32,
    /// Grip factor from temperature, pressure and wear last step (1 = at its best).
    pub condition: f32,
    /// Aquaplaning now: 0 none .. 1 floating on water.
    pub aquaplaning: f32,
}

impl TireState {
    /// Start from the air temperature (a cold tire on a new tread).
    pub fn start(&mut self, tire: &TireModel, air_c: f32) {
        let d = tire.compound.data();
        *self = Self {
            ready: true,
            surface_c: air_c,
            carcass_c: air_c,
            gas_c: air_c,
            pressure_bar: tire.pressure_bar,
            tread_mm: d.tread_mm,
            new_tread_mm: d.tread_mm,
            condition: 1.0,
            ..Default::default()
        };
    }

    /// Kilometres the tread would last at the wear rate so far (None before any wear).
    pub fn life_km(&self) -> Option<f32> {
        if self.worn_mm < 1e-6 || self.distance_m < 50.0 {
            return None;
        }
        let legal = (self.tread_mm - 1.6).max(0.0);
        Some(legal / (self.worn_mm / (self.distance_m / 1000.0)))
    }
}

/// The road under a tire: its material's own friction (off-road tires lose less on loose
/// ground), the water on it, snow cover and ice.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Condition {
    /// Material friction relative to dry asphalt.
    pub base: f32,
    /// Wet 0..1, water film depth mm, snow cover 0..1, ice 0..1.
    pub wet: f32,
    pub water_mm: f32,
    pub snow: f32,
    pub ice: f32,
    /// Air (and road) temperature, °C.
    pub air_c: f32,
}

/// Read the road under a tire.
pub fn condition(
    material: &SurfaceMaterial,
    cell: &SurfaceCell,
    sensitivity: f32,
    air_c: f32,
) -> Condition {
    let base = material.friction / REFERENCE_SURFACE_FRICTION;
    let icy_material = material.friction < 0.15;
    let base = if icy_material {
        1.0
    } else if base < 1.0 && material.friction > 0.2 {
        1.0 - (1.0 - base) * sensitivity
    } else {
        base
    };
    let wet = cell.wetness.clamp(0.0, 1.0) * (1.0 - material.absorbency * 0.5);
    // Wet roads freeze into black ice below zero.
    let black_ice = wet * smoothstep(0.5, -2.0, air_c) * (1.0 - material.absorbency);
    let snow = if matches!(material.deformation, Deformation::Snow) {
        1.0
    } else {
        (cell.snow_m / 0.03).clamp(0.0, 1.0)
    };
    Condition {
        base,
        wet: wet * (1.0 - black_ice),
        water_mm: wet * 0.4 + cell.puddle_m.max(0.0) * 1000.0,
        snow,
        ice: if icy_material { 1.0 } else { black_ice },
        air_c,
    }
}

/// Horne's hydroplaning speed (m/s) for a pressure (bar), tread left / new (0..1, slicks 0)
/// and water depth (mm).
pub fn aquaplaning_speed(pressure_bar: f32, tread: f32, water_mm: f32) -> f32 {
    let kpa = (pressure_bar * 100.0).max(50.0);
    let tread_factor = 0.42 + 0.58 * tread.clamp(0.0, 1.0);
    let depth = (2.5 / water_mm.max(0.3)).powf(0.25);
    6.36 * kpa.sqrt() * tread_factor * depth / 3.6
}

/// The tire's grip multiplier on this road (applied to [`TireModel::grip`]): the compound's
/// friction for the condition, its temperature window, pressure, wear and aquaplaning.
/// `speed` is the forward speed, m/s; `state` gets the grip and aquaplaning factors.
pub fn tire_grip(tire: &TireModel, road: &Condition, state: &mut TireState, speed: f32) -> f32 {
    let d = tire.compound.data();
    let tread = if d.tread_mm > 0.0 {
        (state.tread_mm / d.tread_mm).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let siping = 0.55 + 0.45 * tread.sqrt();
    let wet = d.wet / d.dry * siping;
    let snow = d.snow / d.dry * (0.5 + 0.5 * tread.sqrt());
    let ice = d.ice / d.dry
        * if tire.compound == Compound::Studded {
            1.0
        } else {
            0.7 + 0.3 * tread
        };
    let mut g = road.base * (1.0 + (wet - 1.0) * road.wet);
    if snow < g {
        g += (snow - g) * road.snow;
    }
    g += (ice - g) * road.ice;
    // Temperature window (the tread surface matters most).
    let t = 0.65 * state.surface_c + 0.35 * state.carcass_c;
    let x = (t - d.optimum_c) / d.window_c;
    let temp =
        1.0 - d.sensitivity * x.powi(2).min(1.0) - d.sensitivity * 0.4 * (x.abs() - 1.0).max(0.0);
    // Pressure away from the hot target squashes or crowns the contact patch.
    let target = tire.pressure_bar * 1.12;
    let dp = (state.pressure_bar - target) / target.max(0.5);
    let pressure = 1.0 - 0.6 * dp * dp;
    // Aquaplaning: above Horne's speed the tire rides up on the water.
    let mut aqua = 0.0;
    if road.water_mm > 0.3 && road.ice < 0.5 {
        let tread_eff = if d.tread_mm > 0.0 { tread } else { 0.0 };
        let vc = aquaplaning_speed(state.pressure_bar.max(0.8), tread_eff, road.water_mm);
        aqua = smoothstep(0.85 * vc, 1.15 * vc, speed.abs()) * (road.water_mm / 1.5).min(1.0);
    }
    state.aquaplaning = aqua;
    state.condition = (temp * pressure).clamp(0.4, 1.05);
    (g * state.condition * (1.0 - 0.88 * aqua)).clamp(0.02, 2.0)
}

/// What heats a tire this step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TireLoad {
    /// Sliding power in the contact patch, W.
    pub slip_w: f32,
    /// Rolling (hysteresis) power, W.
    pub rolling_w: f32,
    /// Forward speed, m/s, and the tire's load, N.
    pub speed: f32,
    pub load_n: f32,
}

/// Step a tire's three temperatures, pressure and tread.
pub fn tire_step(tire: &TireModel, st: &mut TireState, input: TireLoad, air_c: f32, dt: f32) {
    let d = tire.compound.data();
    let v = input.speed.abs();
    let air = v.powf(0.8);
    // Heat capacities (J/K) and conductances (W/K) for a ≈ 225/45 R17 tire.
    let (c_s, c_c, c_g) = (2_000.0, 14_000.0, 2_500.0);
    let g_sc = 25.0;
    let g_cg = 35.0;
    let g_s_air = (6.0 + 3.2 * air) * 0.5;
    let g_c_air = (4.0 + 2.5 * air) * 0.35;
    let g_g_out = 3.0 + 0.15 * v;
    let g_road = 12.0 * (input.load_n / 4_000.0).clamp(0.0, 3.0);
    let q_s = 0.65 * input.slip_w
        - g_sc * (st.surface_c - st.carcass_c)
        - g_s_air * (st.surface_c - air_c)
        - g_road * (st.surface_c - air_c);
    let q_c = 0.2 * input.slip_w + 0.8 * input.rolling_w + g_sc * (st.surface_c - st.carcass_c)
        - g_cg * (st.carcass_c - st.gas_c)
        - g_c_air * (st.carcass_c - air_c);
    let q_g = g_cg * (st.carcass_c - st.gas_c) - g_g_out * (st.gas_c - air_c);
    // Implicit-enough for the stiff surface node: cap each step's change.
    let step = |t: f32, q: f32, c: f32, g: f32| t + q * dt / (c + g * dt);
    st.surface_c = step(st.surface_c, q_s, c_s, g_sc + g_s_air + g_road);
    st.carcass_c = step(st.carcass_c, q_c, c_c, g_sc + g_cg + g_c_air);
    st.gas_c = step(st.gas_c, q_g, c_g, g_cg + g_g_out);
    // The gas is set to its pressure cold, at 20 °C.
    st.pressure_bar = (tire.pressure_bar + ATM) * (st.gas_c + KELVIN) / (20.0 + KELVIN) - ATM;
    // Wear: sliding energy against the tread, much faster once overheated.
    let over = ((st.surface_c - d.optimum_c - d.window_c) / 30.0).clamp(0.0, 4.0);
    let worn = d.wear_mm_per_j * 0.65 * input.slip_w * dt * over.exp();
    if d.tread_mm > 0.0 {
        st.tread_mm = (st.tread_mm - worn).max(0.0);
    } else {
        // A slick has no tread to lose: count it against a nominal 3 mm of rubber.
        st.tread_mm = (st.tread_mm - worn).max(-3.0);
    }
    st.worn_mm += worn;
    st.distance_m += v * dt;
}

// ------------------------------------------------------------------------ brakes

/// Brake pad compound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Pad {
    /// Organic street pads: bite from cold, fade above ≈ 450 °C.
    #[default]
    Street,
    /// Fast-road / track-day pads.
    Sport,
    /// Racing pads: weak cold, strong from 200 to 750 °C.
    Race,
    /// Carbon-ceramic discs and pads: light, steady to ≈ 1000 °C.
    CarbonCeramic,
}

impl Pad {
    pub const ALL: [Pad; 4] = [Pad::Street, Pad::Sport, Pad::Race, Pad::CarbonCeramic];

    pub fn from_index(i: usize) -> Self {
        Self::ALL[i.min(Self::ALL.len() - 1)]
    }

    pub fn name(self) -> &'static str {
        match self {
            Pad::Street => "street",
            Pad::Sport => "sport",
            Pad::Race => "race",
            Pad::CarbonCeramic => "carbon-ceramic",
        }
    }

    /// Friction relative to the rated torque at a disc temperature, °C.
    pub fn mu(self, t: f32) -> f32 {
        let table: &[(f32, f32)] = match self {
            Pad::Street => &[
                (0.0, 0.88),
                (100.0, 1.0),
                (350.0, 1.0),
                (450.0, 0.9),
                (550.0, 0.68),
                (650.0, 0.5),
                (800.0, 0.35),
            ],
            Pad::Sport => &[
                (0.0, 0.82),
                (150.0, 1.0),
                (500.0, 1.02),
                (600.0, 0.92),
                (700.0, 0.72),
                (850.0, 0.5),
            ],
            Pad::Race => &[
                (0.0, 0.62),
                (100.0, 0.75),
                (200.0, 0.95),
                (250.0, 1.0),
                (700.0, 1.03),
                (780.0, 0.9),
                (900.0, 0.65),
            ],
            Pad::CarbonCeramic => &[
                (0.0, 0.8),
                (150.0, 1.0),
                (900.0, 1.0),
                (1_000.0, 0.85),
                (1_100.0, 0.7),
            ],
        };
        piecewise(table, t)
    }

    /// Pad wear per joule absorbed, mm/J (at working temperature).
    fn wear(self) -> f32 {
        match self {
            Pad::Street => 5.0e-9,
            Pad::Sport => 6.0e-9,
            Pad::Race => 8.0e-9,
            Pad::CarbonCeramic => 1.5e-9,
        }
    }

    /// Where wear speeds up, °C.
    fn hot(self) -> f32 {
        match self {
            Pad::Street => 350.0,
            Pad::Sport => 450.0,
            Pad::Race => 600.0,
            Pad::CarbonCeramic => 800.0,
        }
    }
}

fn piecewise(table: &[(f32, f32)], x: f32) -> f32 {
    if x <= table[0].0 {
        return table[0].1;
    }
    for w in table.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x <= x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    table[table.len() - 1].1
}

/// A wheel's brake hardware.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrakeSpec {
    pub pad: Pad,
    /// Disc mass, kg (0 = from the brake's torque).
    pub disc_kg: f32,
    /// Ventilated (internally vaned) disc: cools ≈ 1.6× faster.
    pub vented: bool,
    /// Fluid boiling point, °C (DOT 4 dry ≈ 260, racing fluid ≈ 310).
    pub fluid_boil_c: f32,
    /// New pad thickness, mm.
    pub pad_mm: f32,
}

impl Default for BrakeSpec {
    fn default() -> Self {
        Self {
            pad: Pad::Street,
            disc_kg: 0.0,
            vented: true,
            fluid_boil_c: 260.0,
            pad_mm: 11.0,
        }
    }
}

/// A brake's temperatures and pad (written every step).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrakeState {
    pub ready: bool,
    pub disc_c: f32,
    pub fluid_c: f32,
    pub pad_mm: f32,
    /// Torque factor last step (pad friction × fluid), 1 = as rated.
    pub factor: f32,
    /// Hottest the disc has been, °C.
    pub peak_c: f32,
}

impl BrakeState {
    pub fn start(&mut self, spec: &BrakeSpec, air_c: f32) {
        *self = Self {
            ready: true,
            disc_c: air_c,
            fluid_c: air_c,
            pad_mm: spec.pad_mm,
            factor: 1.0,
            peak_c: air_c,
        };
    }

    /// The brake's torque factor now: pad friction at the disc's temperature, a spongy
    /// pedal once the fluid boils, nothing left once the pads are gone.
    pub fn torque_factor(&self, spec: &BrakeSpec) -> f32 {
        let boil =
            1.0 - 0.55 * smoothstep(spec.fluid_boil_c, spec.fluid_boil_c + 25.0, self.fluid_c);
        let pads = smoothstep(0.0, 1.0, self.pad_mm);
        spec.pad.mu(self.disc_c) * boil * (0.25 + 0.75 * pads)
    }
}

/// Step a brake: `power_w` is the braking power going into it, `speed` the car's speed.
pub fn brake_step(
    spec: &BrakeSpec,
    st: &mut BrakeState,
    brake_nm: f32,
    power_w: f32,
    speed: f32,
    air_c: f32,
    dt: f32,
) {
    let mass = if spec.disc_kg > 0.0 {
        spec.disc_kg
    } else {
        (brake_nm / 260.0).clamp(3.0, 20.0)
    };
    // Carbon-ceramic discs hold about as much heat per kilogram, in half the mass.
    let cp = if spec.pad == Pad::CarbonCeramic {
        800.0
    } else {
        460.0
    };
    let c = mass * cp;
    let area = 0.035 * mass.powf(0.67) * if spec.vented { 1.6 } else { 1.0 };
    let h = 15.0 + 9.0 * speed.abs().powf(0.8);
    let t_k = st.disc_c + KELVIN;
    let a_k = air_c + KELVIN;
    let radiate = 0.55 * 5.67e-8 * area * 0.45 * (t_k.powi(4) - a_k.powi(4));
    let q = 0.9 * power_w - h * area * (st.disc_c - air_c) - radiate;
    st.disc_c += q * dt / c;
    st.peak_c = st.peak_c.max(st.disc_c);
    // The caliper and fluid follow the disc slowly, at about 40 % of its rise.
    let target = air_c + 0.42 * (st.disc_c - air_c);
    st.fluid_c += (target - st.fluid_c) * (dt / 45.0).min(1.0);
    let hot = ((st.disc_c - spec.pad.hot()) / 120.0).clamp(0.0, 4.0).exp();
    st.pad_mm = (st.pad_mm - spec.pad.wear() * power_w * dt * hot).max(0.0);
    st.factor = st.torque_factor(spec);
}

// ------------------------------------------------------------------------ suspension

/// Wheel alignment and the suspension's geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alignment {
    /// Static camber, degrees (negative = top leaning in).
    pub camber_deg: f32,
    /// Static toe, degrees (positive = toe-in, the front of the wheel pointing in).
    pub toe_deg: f32,
    /// Caster, degrees: leans the steered wheels into the turn as they steer.
    pub caster_deg: f32,
    /// Camber change per metre of compression, degrees/m (double wishbones ≈ −20 … −40).
    pub camber_gain: f32,
}

impl Default for Alignment {
    fn default() -> Self {
        Self {
            camber_deg: 0.0,
            toe_deg: 0.0,
            caster_deg: 0.0,
            camber_gain: 0.0,
        }
    }
}

/// How the tire's top leans toward the wheel's right (rad): static camber with its gain,
/// caster with steer, body roll and any bend from a crash. `side` is +1 on the right.
pub fn lean_right(
    a: &Alignment,
    side: f32,
    compression_from_static: f32,
    steer: f32,
    body_roll_right: f32,
    bent_camber_deg: f32,
) -> f32 {
    let camber =
        (a.camber_deg + a.camber_gain * compression_from_static + bent_camber_deg).to_radians();
    camber * side + a.caster_deg.to_radians().sin() * steer.sin() + body_roll_right
}

/// Camber thrust as an equivalent slip angle (rad): a tire leaning right pushes right, as
/// if its contact patch slid left (≈ 1 × load per radian against ≈ 18 for slip).
pub fn camber_slip(lean_right: f32) -> f32 {
    -0.055 * lean_right
}

/// Grip lost to camber far past what the tire likes (≈ 3°).
pub fn camber_grip(lean_right: f32) -> f32 {
    let over = (lean_right.abs() - 0.07).max(0.0);
    (1.0 - 4.0 * over * over).max(0.6)
}

/// Spring force with preload, a progressive rate and a bump stop in the last 15 % of
/// travel (N, compression in metres).
pub fn spring_force(stiffness: f32, preload_n: f32, progression: f32, travel: f32, x: f32) -> f32 {
    let u = (x / travel.max(1e-3)).clamp(0.0, 1.2);
    let mut f = preload_n + stiffness * x * (1.0 + progression * u * u);
    let stop = travel * 0.85;
    if x > stop {
        let s = (x - stop) / (travel * 0.15);
        f += stiffness * travel * 0.15 * 6.0 * s * s * s;
    }
    f
}

/// Damper force: linear up to `knee` m/s, then digressive (`high` × the low-speed rate),
/// faded by heat (`fade` 0..1 of the force lost).
pub fn damper_force(rate: f32, knee: f32, high: f32, speed: f32, fade: f32) -> f32 {
    let v = speed.abs();
    let f = if knee > 0.0 && v > knee {
        rate * (knee + (v - knee) * high)
    } else {
        rate * v
    };
    f * speed.signum() * (1.0 - fade)
}

/// Step a damper's oil temperature (°C) for the power it soaks up; returns the fade.
pub fn damper_step(temp_c: &mut f32, power_w: f32, speed: f32, air_c: f32, dt: f32) -> f32 {
    let g = 3.0 + 0.25 * speed.abs();
    *temp_c += (power_w - g * (*temp_c - air_c)) * dt / 900.0;
    0.35 * smoothstep(90.0, 150.0, *temp_c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dry() -> Condition {
        Condition {
            base: 1.0,
            air_c: 20.0,
            ..Default::default()
        }
    }

    fn warm(tire: &TireModel) -> TireState {
        let mut s = TireState::default();
        s.start(tire, 20.0);
        let opt = tire.compound.data().optimum_c;
        s.surface_c = opt;
        s.carcass_c = opt;
        s.gas_c = 45.0;
        s.pressure_bar = tire.pressure_bar * 1.12;
        s
    }

    fn tire(c: Compound) -> TireModel {
        TireModel {
            grip: c.data().dry,
            compound: c,
            ..Default::default()
        }
    }

    /// Stopping distance goes as 1/µ: wet roads stop 1.3–1.5× longer.
    #[test]
    fn wet_stops_one_and_a_half_times_longer() {
        for c in [Compound::Street, Compound::Performance, Compound::AllSeason] {
            let t = tire(c);
            let mut s = warm(&t);
            let d = tire_grip(&t, &dry(), &mut s, 20.0);
            let wet = Condition {
                wet: 1.0,
                water_mm: 0.4,
                ..dry()
            };
            let w = tire_grip(&t, &wet, &mut s, 20.0);
            let ratio = d / w;
            println!("{c:?}: wet stops {ratio:.2}x longer");
            assert!(
                (1.3..=1.55).contains(&ratio),
                "{c:?}: wet/dry stopping {ratio:.2}"
            );
        }
    }

    /// On ice summer tires stop 5–8× longer than on dry, studded ones 2–3×.
    #[test]
    fn ice_needs_winter_tires() {
        let ice = Condition {
            ice: 1.0,
            air_c: -5.0,
            ..dry()
        };
        let ratio = |c: Compound| {
            let t = tire(c);
            let mut s = warm(&t);
            tire_grip(&t, &dry(), &mut s, 15.0) / tire_grip(&t, &ice, &mut s, 15.0)
        };
        let summer = ratio(Compound::Street);
        let studded = ratio(Compound::Studded);
        let winter = ratio(Compound::Winter);
        println!(
            "ice/dry stopping: summer {summer:.1}x, winter {winter:.1}x, studded {studded:.1}x"
        );
        assert!((5.0..=8.5).contains(&summer), "summer {summer:.1}×");
        assert!((2.0..=3.2).contains(&studded), "studded {studded:.1}×");
        assert!(winter < summer && winter > studded, "winter {winter:.1}×");
    }

    /// Horne: ≈ 90 km/h at 2.2 bar on new tread in deep-ish water; worn tread and slicks
    /// float much sooner.
    #[test]
    fn aquaplaning_follows_horne() {
        let new = aquaplaning_speed(2.2, 1.0, 2.5) * 3.6;
        assert!((85.0..=100.0).contains(&new), "new tread {new:.0} km/h");
        let worn = aquaplaning_speed(2.2, 0.2, 2.5) * 3.6;
        assert!(worn < new * 0.7, "worn {worn:.0} km/h");
        let slick = aquaplaning_speed(2.2, 0.0, 2.5) * 3.6;
        println!("aquaplaning: new {new:.0}, worn {worn:.0}, slick {slick:.0} km/h");
        assert!(slick < 50.0, "slick {slick:.0} km/h");
        let t = tire(Compound::Street);
        let mut s = warm(&t);
        let puddle = Condition {
            wet: 1.0,
            water_mm: 3.0,
            ..dry()
        };
        let slow = tire_grip(&t, &puddle, &mut s, 50.0 / 3.6);
        let fast = tire_grip(&t, &puddle, &mut s, 120.0 / 3.6);
        assert!(fast < slow * 0.3, "{fast} vs {slow}");
    }

    /// Three hard laps warm the tread into its window and the gas (and its pressure) up; a
    /// cold semi-slick grips clearly less than a warm one.
    #[test]
    fn tires_warm_up_over_a_lap() {
        let t = tire(Compound::SemiSlick);
        let mut s = TireState::default();
        s.start(&t, 15.0);
        let cold = tire_grip(&t, &dry(), &mut s.clone(), 30.0);
        for _ in 0..(270 * 60) {
            tire_step(
                &t,
                &mut s,
                TireLoad {
                    slip_w: 5_000.0,
                    rolling_w: 500.0,
                    speed: 35.0,
                    load_n: 4_000.0,
                },
                15.0,
                1.0 / 60.0,
            );
        }
        let warm = tire_grip(&t, &dry(), &mut s.clone(), 30.0);
        println!(
            "after three laps: surface {:.0} °C, carcass {:.0} °C, gas {:.0} °C, {:.2} bar; grip {cold:.3} → {warm:.3}",
            s.surface_c, s.carcass_c, s.gas_c, s.pressure_bar
        );
        assert!(
            s.surface_c > 60.0 && s.surface_c < 130.0,
            "surface {}",
            s.surface_c
        );
        assert!(s.pressure_bar > t.pressure_bar + 0.1);
        assert!(warm > cold * 1.08);
        assert!(s.worn_mm > 0.0 && s.tread_mm < 4.0);
    }

    /// Repeated stops from 200 km/h fade street pads; race pads hold on.
    #[test]
    fn street_pads_fade_on_repeated_stops() {
        let run = |pad: Pad| {
            let spec = BrakeSpec {
                pad,
                ..Default::default()
            };
            let mut st = BrakeState::default();
            st.start(&spec, 20.0);
            let brake_nm = 2_400.0;
            let (m, r) = (1_500.0f32, 0.33f32);
            let mut factors = Vec::new();
            for _ in 0..6 {
                // Stop from 200 km/h at 1 g with the front brakes doing 70 %.
                let mut v = 200.0 / 3.6;
                while v > 0.5 {
                    let dt = 0.02;
                    let decel = 9.0;
                    let power = m * decel * v * 0.35;
                    brake_step(&spec, &mut st, brake_nm, power, v, 20.0, dt);
                    v -= decel * dt;
                    let _ = r;
                }
                factors.push(st.factor);
                // Accelerate back up for 20 s while cooling.
                for i in 0..1_000 {
                    let v = 200.0 / 3.6 * i as f32 / 1_000.0;
                    brake_step(&spec, &mut st, brake_nm, 0.0, v, 20.0, 0.02);
                }
            }
            (factors, st)
        };
        let (street, st) = run(Pad::Street);
        let (race, rt) = run(Pad::Race);
        println!(
            "street {street:.2?} peak {:.0} °C fluid {:.0} °C; race {race:.2?}",
            st.peak_c, st.fluid_c
        );
        assert!(st.peak_c > 500.0, "discs barely warmed: {:.0}", st.peak_c);
        assert!(street.last().unwrap() < &0.8, "street pads never faded");
        assert!(race.last().unwrap() > &0.9, "race pads faded");
        assert!(rt.pad_mm < 11.0);
    }

    #[test]
    fn bump_stops_and_digressive_dampers() {
        let k = 40_000.0;
        let lin = spring_force(k, 0.0, 0.0, 0.2, 0.1);
        assert!((lin - 4_000.0).abs() < 1.0);
        let prog = spring_force(k, 0.0, 0.5, 0.2, 0.15);
        assert!(prog > k * 0.15 * 1.2);
        let stop = spring_force(k, 0.0, 0.0, 0.2, 0.2);
        assert!(stop > k * 0.2 * 1.5, "bump stop {stop}");
        let slow = damper_force(3_000.0, 0.1, 0.4, 0.1, 0.0);
        let fast = damper_force(3_000.0, 0.1, 0.4, 0.5, 0.0);
        assert!(fast < 3_000.0 * 0.5 * 0.6 && fast > slow);
        let mut t = 20.0;
        for _ in 0..6_000 {
            damper_step(&mut t, 900.0, 20.0, 20.0, 0.05);
        }
        assert!(t > 100.0, "damper at {t}");
    }

    #[test]
    fn camber_leans_and_thrusts() {
        let a = Alignment {
            camber_deg: -2.0,
            caster_deg: 6.0,
            camber_gain: -25.0,
            ..Default::default()
        };
        // Right wheel, negative camber: the top leans left (toward the car's centre).
        assert!(lean_right(&a, 1.0, 0.0, 0.0, 0.0, 0.0) < 0.0);
        // Steering right with caster leans the wheel right, into the turn.
        let base = lean_right(&a, -1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(lean_right(&a, -1.0, 0.0, 0.3, 0.0, 0.0) > base);
        // A wheel leaning right pushes right: the same force as sliding left.
        assert!(camber_slip(0.05) < 0.0);
        assert!(camber_grip(0.2) < camber_grip(0.03));
    }
}
