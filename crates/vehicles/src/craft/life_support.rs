//! Life support run over time: the cabin's air minute by minute through two days, and the
//! supplies day by day through a whole mission, breakdowns included.
//!
//! - The crew follow a day aboard: 8.5 hours asleep (CO₂ and oxygen at 0.7 of the average),
//!   two hours of exercise (2.5 times), work the rest; 1.04 kg of CO₂ and 0.82 kg of oxygen
//!   per person per day on average (NASA BVAD 2022).
//! - CO₂ removal pulls cabin air through at 0.22 m³/min per person the system is sized for:
//!   enough to hold about 2,500 ppm with its rated crew. LiOH canisters are changed every
//!   12 hours and lose grip as they fill; a regenerative system swaps between two beds every
//!   144 minutes like the ISS's CDRA, losing grip toward the end of each half cycle; a
//!   greenhouse's plants take CO₂ only while their lights are on (16 hours a day) and
//!   breathe a little out at night, when a small backup scrubber carries on. NASA keeps the
//!   ISS under about 3,000 ppm; crews report headaches above that, and 5,000 ppm is the
//!   limit.
//! - Oxygen is bled from tanks, made by electrolysis, or made by the plants, each switched on
//!   below 20.5 kPa and off above 21.5 kPa (plants can't be switched off).
//! - Mass flows per person per day: water 2.5 kg drunk and in food, 1.5 kg for hygiene, 0.35
//!   kg made by the body; out as 1.6 kg of urine, 1.25 kg of sweat and breath condensed from
//!   the air, 1.5 kg of grey water. A Sabatier reactor turns half the CO₂ into water
//!   (CO₂ + 4 H₂ → CH₄ + 2 H₂O) with the hydrogen left from electrolysis; the methane is
//!   vented. Water processing gets 98 % back; the rest leaves as brine.

use super::catalog::PartKind;
use super::resolve::Placed;
use super::systems::{CO2_KG_DAY, FOOD_KG_DAY, O2_KG_DAY};

/// Molar volume at cabin conditions (101.3 kPa, 22 °C), m³/mol.
const MOLAR_M3: f32 = 0.024_2;
/// Scrubber flow per person it is sized for, m³/min, and its best grip.
const SCRUB_M3_MIN: f32 = 0.22;
/// Cabin pressure, kPa.
const CABIN_KPA: f32 = 101.3;
pub const CO2_HEADACHE_PPM: f32 = 3_000.0;
pub const CO2_LIMIT_PPM: f32 = 5_000.0;
/// Water per person per day: drunk and in food, hygiene, made by the body; and out.
pub const WATER_DRINK: f32 = 2.5;
pub const WATER_HYGIENE: f32 = 1.5;
pub const WATER_METABOLIC: f32 = 0.35;
pub const URINE: f32 = 1.6;
pub const CONDENSATE: f32 = 1.25;
/// Days the oxygen generator's backup (tanks and candles) lasts, for a regenerative system.
pub const O2_RESERVE_DAYS: f32 = 30.0;

/// The life support aboard, added up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Setup {
    /// Crew aboard (seats and berths).
    pub crew: f32,
    /// Crew the racks are sized for.
    pub rated: f32,
    /// The system that serves most of them: 0 open loop, 1 regenerative, 2 greenhouse.
    pub kind: usize,
    /// Days of supplies the racks carry for the crew they're sized for.
    pub days: f32,
    /// Free air in the pressurised volume, m³.
    pub air_m3: f32,
}

impl Setup {
    pub fn of(placed: &[Placed]) -> Option<Self> {
        let mut s = Setup {
            crew: 0.0,
            rated: 0.0,
            kind: 0,
            days: 0.0,
            air_m3: 0.0,
        };
        let mut best = (0.0f32, 0usize);
        let mut person_days = 0.0;
        let mut capsule = false;
        for p in placed {
            if !p.params.enabled {
                continue;
            }
            let ps = super::systems::part_systems(p.kind, &p.params);
            s.crew += ps.crew;
            s.air_m3 += ps.pressurized_m3 * 0.6;
            capsule |= p.kind == PartKind::Capsule;
            if let Some((kind, crew, days)) = ps.eclss {
                s.rated += crew;
                person_days += crew * days;
                if crew > best.0 {
                    best = (crew, kind);
                }
            }
        }
        if s.crew <= 0.0 {
            return None;
        }
        if s.rated <= 0.0 && capsule {
            // A capsule's own open-loop kit: a week for its seats.
            s.rated = s.crew;
            person_days = s.crew * super::systems::CAPSULE_DAYS;
        }
        s.kind = best.1;
        s.days = if s.rated > 0.0 {
            person_days / s.rated
        } else {
            0.0
        };
        s.air_m3 = s.air_m3.max(s.crew * 2.0);
        Some(s)
    }
}

/// What the crew are doing, by hour of the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Sleep,
    Work,
    Exercise,
}

impl Activity {
    pub fn at(hour: f32) -> Self {
        let h = hour.rem_euclid(24.0);
        if !(6.5..22.0).contains(&h) {
            Activity::Sleep
        } else if (8.0..9.0).contains(&h) || (17.0..18.0).contains(&h) {
            Activity::Exercise
        } else {
            Activity::Work
        }
    }

    /// Breathing against the daily average.
    pub fn rate(self) -> f32 {
        match self {
            Activity::Sleep => 0.7,
            Activity::Exercise => 2.5,
            // What's left so the day averages 1: (24 - 8.5·0.7 - 2·2.5) / 13.5.
            Activity::Work => (24.0 - 8.5 * 0.7 - 2.0 * 2.5) / 13.5,
        }
    }
}

/// One minute of the cabin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirSample {
    pub hour: f32,
    pub co2_ppm: f32,
    pub o2_kpa: f32,
    pub activity: Activity,
    /// The greenhouse lights (or the oxygen maker) on.
    pub lights: bool,
    pub o2_on: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CabinAir {
    pub samples: Vec<AirSample>,
    pub co2_range: (f32, f32),
    pub o2_range: (f32, f32),
    /// Minutes over the headache level and over the limit.
    pub over_headache_min: f32,
    pub over_limit_min: f32,
}

/// The cabin's air over two days, from a settled start.
pub fn cabin_air(s: &Setup) -> CabinAir {
    let mol = s.air_m3 / MOLAR_M3;
    let mut co2_mol = mol * 2_500e-6;
    let mut o2_mol = mol * 21.0 / CABIN_KPA;
    let co2_kg_min = CO2_KG_DAY / 1_440.0;
    let o2_kg_min = O2_KG_DAY / 1_440.0;
    let mut o2_on = false;
    let mut out = CabinAir {
        samples: Vec::new(),
        co2_range: (f32::MAX, 0.0),
        o2_range: (f32::MAX, 0.0),
        over_headache_min: 0.0,
        over_limit_min: 0.0,
    };
    // A day to settle, then two recorded.
    for minute in 0..(3 * 1_440) {
        let hour = minute as f32 / 60.0;
        let act = Activity::at(hour);
        let breath = s.crew * act.rate();
        co2_mol += breath * co2_kg_min * 1_000.0 / 44.0;
        o2_mol -= breath * o2_kg_min * 1_000.0 / 32.0;
        let frac = co2_mol / mol;
        let lights = (hour.rem_euclid(24.0) - 5.0).rem_euclid(24.0) < 16.0;
        // CO₂ removal.
        let grip = match s.kind {
            0 => {
                // A fresh canister grips well, a full one barely.
                let age = (hour % 12.0) / 12.0;
                0.95 - 0.55 * age * age
            }
            1 => {
                let phase = (minute % 144) as f32 / 144.0;
                0.92 - 0.3 * phase.powi(3)
            }
            // Plants under their lights; at night a small backup scrubber (40 % of the
            // flow) keeps the air breathable.
            _ => {
                if lights {
                    0.95
                } else {
                    0.4 * 0.9
                }
            }
        };
        let flow_mol = s.rated * SCRUB_M3_MIN / MOLAR_M3;
        let removed = flow_mol * frac * grip;
        co2_mol = (co2_mol - removed).max(0.0);
        if s.kind == 2 && !lights {
            // Plants breathe out a little at night.
            co2_mol += s.rated * 0.1 * co2_kg_min * 1_000.0 / 44.0;
        }
        // Oxygen.
        let kpa = o2_mol / mol * CABIN_KPA;
        if s.kind == 2 {
            // Plants make oxygen with the light, sized to the rated crew.
            o2_on = lights;
            if lights {
                o2_mol += s.rated * 1.5 * o2_kg_min * 1_000.0 / 32.0;
            }
            // A small electrolyser trims it when it sags.
            if kpa < 20.5 {
                o2_mol += s.rated * 0.5 * o2_kg_min * 1_000.0 / 32.0;
            }
            // Excess is vented to keep the mix.
            if kpa > 22.0 {
                o2_mol = mol * 22.0 / CABIN_KPA;
            }
        } else {
            if kpa < 20.5 {
                o2_on = true;
            } else if kpa > 21.5 {
                o2_on = false;
            }
            if o2_on {
                o2_mol += s.rated * 2.0 * o2_kg_min * 1_000.0 / 32.0;
            }
        }
        if minute >= 1_440 {
            let ppm = co2_mol / mol * 1e6;
            let kpa = o2_mol / mol * CABIN_KPA;
            out.co2_range = (out.co2_range.0.min(ppm), out.co2_range.1.max(ppm));
            out.o2_range = (out.o2_range.0.min(kpa), out.o2_range.1.max(kpa));
            if ppm > CO2_HEADACHE_PPM {
                out.over_headache_min += 1.0;
            }
            if ppm > CO2_LIMIT_PPM {
                out.over_limit_min += 1.0;
            }
            out.samples.push(AirSample {
                hour: hour - 24.0,
                co2_ppm: ppm,
                o2_kpa: kpa,
                activity: act,
                lights: s.kind == 2 && lights,
                o2_on,
            });
        }
    }
    out
}

/// The day's flows, kg per day, for the crew aboard (stores to crew, crew to processing...).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flows {
    pub food: f32,
    pub food_grown: f32,
    pub water_to_crew: f32,
    pub o2_to_crew: f32,
    pub co2_out: f32,
    pub wastewater: f32,
    /// CO₂ to the Sabatier reactor, to the plants, to canisters, overboard.
    pub co2_sabatier: f32,
    pub co2_plants: f32,
    pub co2_canisters: f32,
    pub co2_vented: f32,
    pub sabatier_water: f32,
    pub methane_vented: f32,
    pub electrolysis_water: f32,
    pub hydrogen: f32,
    pub recovered: f32,
    pub brine: f32,
    /// What comes out of the stores: water, oxygen, LiOH, food.
    pub makeup_water: f32,
    pub stored_o2: f32,
    pub lioh: f32,
}

impl Flows {
    pub fn makeup_kg(&self) -> f32 {
        self.makeup_water + self.stored_o2 + self.lioh + self.food
    }
}

/// The flows with water recovery and oxygen making working (or not).
pub fn flows(kind: usize, crew: f32, water_ok: bool, o2_ok: bool) -> Flows {
    let n = crew;
    let mut f = Flows {
        water_to_crew: (WATER_DRINK + WATER_HYGIENE) * n,
        o2_to_crew: O2_KG_DAY * n,
        co2_out: CO2_KG_DAY * n,
        wastewater: (URINE + CONDENSATE + WATER_HYGIENE) * n,
        ..Default::default()
    };
    match kind {
        0 => {
            f.food = FOOD_KG_DAY * n;
            f.co2_canisters = f.co2_out;
            f.lioh = 1.3 * f.co2_out;
            f.stored_o2 = f.o2_to_crew;
            f.makeup_water = f.water_to_crew;
            // Wastewater is stored or vented.
            f.brine = f.wastewater;
        }
        _ => {
            let plants = kind == 2;
            f.food = FOOD_KG_DAY * n * if plants { 0.5 } else { 1.0 };
            f.food_grown = if plants { FOOD_KG_DAY * n * 0.5 } else { 0.0 };
            if plants {
                f.co2_plants = f.co2_out;
            } else if o2_ok {
                f.co2_sabatier = 0.5 * f.co2_out;
                f.co2_vented = f.co2_out - f.co2_sabatier;
                f.sabatier_water = f.co2_sabatier * 36.0 / 44.0;
                f.methane_vented = f.co2_sabatier * 16.0 / 44.0;
            } else {
                f.co2_vented = f.co2_out;
            }
            if o2_ok && !plants {
                f.electrolysis_water = f.o2_to_crew * 18.0 / 16.0;
                f.hydrogen = f.electrolysis_water - f.o2_to_crew;
            } else if !o2_ok {
                f.stored_o2 = f.o2_to_crew;
            }
            let into = f.wastewater + f.sabatier_water;
            f.recovered = if water_ok { 0.98 * into } else { 0.0 };
            f.brine = into - f.recovered;
            let need = f.water_to_crew + f.electrolysis_water;
            f.makeup_water = (need - f.recovered).max(0.0);
        }
    }
    f
}

/// A breakdown during the mission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    None,
    /// The water processor is down from day 30 for 20 days.
    Water,
    /// The oxygen generator (electrolysis, or the greenhouse lights) is down from day 30 for
    /// 20 days.
    Oxygen,
}

impl Fault {
    pub const ALL: [Fault; 3] = [Fault::None, Fault::Water, Fault::Oxygen];
    pub fn name(self) -> &'static str {
        match self {
            Fault::None => "Everything works",
            Fault::Water => "Water processor fails",
            Fault::Oxygen => "Oxygen generator fails",
        }
    }
}

pub const FAULT_DAY: f32 = 30.0;
pub const REPAIR_DAYS: f32 = 20.0;
pub const MISSIONS: [f32; 4] = [30.0, 180.0, 365.0, 900.0];

/// Supplies over the mission: (day, water, oxygen, food and LiOH) as shares of what was
/// loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct Supplies {
    pub days: f32,
    pub samples: Vec<(f32, f32, f32, f32)>,
    /// The day each runs out: water, oxygen, food.
    pub out_day: [Option<f32>; 3],
    pub loaded_kg: f32,
}

/// Supplies sized for `s.days` of the rated crew's nominal use (oxygen backup for 30 days on
/// a regenerative system), run for `days` with the crew aboard.
pub fn supplies(s: &Setup, days: f32, fault: Fault) -> Supplies {
    let nominal = flows(s.kind, s.rated, true, true);
    let w0 = nominal.makeup_water * s.days;
    let o0 = if s.kind == 0 {
        nominal.stored_o2 * s.days
    } else {
        O2_KG_DAY * s.rated * O2_RESERVE_DAYS
    };
    let f0 = (nominal.food + nominal.lioh) * s.days;
    let (mut w, mut o, mut f) = (w0, o0, f0);
    let mut out = Supplies {
        days,
        samples: Vec::new(),
        out_day: [None; 3],
        loaded_kg: w0 + o0 + f0,
    };
    let steps = (days.ceil() as usize).max(1);
    for d in 0..=steps {
        let day = d as f32;
        let broken = fault != Fault::None && (FAULT_DAY..FAULT_DAY + REPAIR_DAYS).contains(&day);
        let fl = flows(
            s.kind,
            s.crew,
            !(broken && fault == Fault::Water),
            !(broken && fault == Fault::Oxygen),
        );
        out.samples.push((
            day,
            (w / w0.max(1e-3)).clamp(0.0, 1.0),
            (o / o0.max(1e-3)).clamp(0.0, 1.0),
            (f / f0.max(1e-3)).clamp(0.0, 1.0),
        ));
        if d == steps {
            break;
        }
        w -= fl.makeup_water;
        o -= fl.stored_o2;
        f -= fl.food + fl.lioh;
        for (i, v) in [w, o, f].into_iter().enumerate() {
            let needed = [fl.makeup_water, fl.stored_o2, fl.food + fl.lioh][i] > 0.0;
            if v < 0.0 && needed && out.out_day[i].is_none() {
                out.out_day[i] = Some(day + 1.0);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(kind: usize, crew: f32, rated: f32) -> Setup {
        Setup {
            crew,
            rated,
            kind,
            days: 180.0,
            air_m3: 100.0 * crew / 4.0,
        }
    }

    #[test]
    fn a_rated_crew_breathes_easy_and_a_crowded_one_does_not() {
        let ok = cabin_air(&setup(1, 4.0, 4.0));
        assert!(
            ok.co2_range.0 > 1_200.0 && ok.co2_range.1 < CO2_LIMIT_PPM,
            "{:?}",
            ok.co2_range
        );
        assert!(
            ok.o2_range.0 > 19.5 && ok.o2_range.1 < 22.5,
            "{:?}",
            ok.o2_range
        );
        let crowded = cabin_air(&setup(1, 8.0, 4.0));
        assert!(crowded.co2_range.1 > ok.co2_range.1 * 1.5);
        assert!(crowded.over_headache_min > ok.over_headache_min);
        // Plants: CO₂ climbs every night with the lights off.
        let green = cabin_air(&setup(2, 4.0, 4.0));
        let night = green
            .samples
            .iter()
            .filter(|s| !s.lights)
            .map(|s| s.co2_ppm)
            .fold(0.0, f32::max);
        let day = green
            .samples
            .iter()
            .filter(|s| s.lights)
            .map(|s| s.co2_ppm)
            .fold(f32::MAX, f32::min);
        assert!(night > day * 1.6, "night {night} day {day}");
    }

    #[test]
    fn flows_balance_and_regeneration_saves_mass() {
        let open = flows(0, 4.0, true, true);
        let regen = flows(1, 4.0, true, true);
        // Open loop: about 8 kg a person a day; ISS-like: about 2.
        assert!(
            (open.makeup_kg() / 4.0 - 8.0).abs() < 0.5,
            "{}",
            open.makeup_kg()
        );
        assert!(regen.makeup_kg() / 4.0 < 2.5, "{}", regen.makeup_kg());
        // Oxygen atoms balance through electrolysis.
        assert!((regen.electrolysis_water - regen.hydrogen - regen.o2_to_crew).abs() < 1e-4);
        // Water in = water out, within the brine.
        let into = regen.wastewater + regen.sabatier_water;
        assert!((regen.recovered + regen.brine - into).abs() < 1e-4);
    }

    #[test]
    fn a_broken_water_processor_drains_the_tanks() {
        let s = setup(1, 4.0, 4.0);
        let fine = supplies(&s, 180.0, Fault::None);
        assert!(
            fine.out_day.iter().all(|d| d.is_none()),
            "{:?}",
            fine.out_day
        );
        let broken = supplies(&s, 180.0, Fault::Water);
        assert!(broken.out_day[0].is_some(), "{:?}", broken.out_day);
        assert!(broken.out_day[0].unwrap() < 60.0);
        // Supplies for 180 days last half as long with twice the crew.
        let doubled = supplies(&setup(1, 8.0, 4.0), 180.0, Fault::None);
        let food_out = doubled.out_day[2].expect("food runs out");
        assert!((food_out - 90.0).abs() < 2.0, "{food_out}");
    }
}
