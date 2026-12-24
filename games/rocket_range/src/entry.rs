//! Lifting entry: a capsule coming home flies its lift, rolling it to land at a chosen spot,
//! the way Apollo's command module did. The capsule's centre of mass sits off its axis, so the
//! air trims it about 18° off the wind with a lift-to-drag of 0.3
//! (`engine_vehicles::rocket::shield`); turning the lift about the wind (the bank angle) is
//! the only control. Lift up holds the capsule high and stretches the flight; lift down
//! shortens it; sideways steers.
//!
//! The guidance is a predictor-corrector, as entry guidance has been since Apollo's (R-532,
//! MIT Instrumentation Laboratory 1966) grew into the numerical ones of today (Lu, "Entry
//! guidance: a unified method", JGCD 2014): every second it flies the rest of the entry in
//! its head, from where the capsule is, with gravity, Earth's turning and the air (the same
//! air the world has, sampled once into a table), and searches the bank that lands the
//! prediction on the target. What the capsule really feels corrects the model as it goes:
//! drag and lift are measured from the change in its velocity each second. Bank reversals
//! keep the target inside a corridor that narrows as the capsule slows. As on Apollo, the
//! capsule first holds its lift straight up through the steep plunge (the "initial roll"),
//! and guidance takes over once it has pulled out of the dive.
//!
//! Everything is worked in Earth-fixed axes (Earth's own, north +Y), which the world's
//! re-homing and turning never change: the target is a fixed point there.

use engine::prelude::*;
use engine::world::{Atmospheres, Gravity, GravityBody, WeatherState, WindField};
use engine_space::{SpaceState, dir_from_lat_lon};
use engine_vehicles::HeatShield;
use engine_vehicles::VehicleForces;
use engine_vehicles::rocket::{Rocket, Steer, blunt_cd, flight::piece_mass, shield};

const G0: f64 = 9.80665;

/// Guidance thinks again this often, s.
const CYCLE_S: f64 = 1.0;
/// The air counts once it pushes this hard, m/s² (Apollo's 0.05 g).
const AIR_ON: f64 = 0.05 * G0;
/// A prebanked entry starts steering its range once the air pushes this hard, m/s² (MSL's
/// 0.2 g).
const PREBANK_END_DRAG: f64 = 0.2 * G0;
/// The initial roll ends when the capsule has pulled out of the plunge: climbing or sinking
/// slower than this, m/s (Apollo's 700 ft/s).
const PULLED_OUT_MPS: f64 = 213.0;
/// The predictions end this high, m: where the drogues open and the flight is all but down.
const PREDICT_END_M: f64 = 4_000.0;
/// The planned bank reaches its last value at this speed, m/s ...
const PLAN_END_MPS: f64 = 1_500.0;
/// ... which is this, radians.
const PLAN_LAST_RAD: f64 = 0.7;
/// A skip entry's plan reaches its last bank by this speed, m/s: the skip's top.
const SKIP_PLAN_END_MPS: f64 = 7_600.0;
/// Below this speed against the air the lift's side is chosen by where it lands, m/s.
const LATE_MPS: f64 = 2_000.0;
/// ... and turned over only to land at least this much nearer, m ...
const LATE_FLIP_M: f64 = 1_000.0;
/// Below this speed the bank, side and all, is the one whose landing is nearest, m/s.
const FINAL_MPS: f64 = 600.0;
/// Within this of the target, over and short are told along the track, m.
const NEAR_M: f64 = 60_000.0;
/// Fastest roll, degrees per second (Apollo's command module rolled at up to 20°/s).
const ROLL_RATE_DEG_S: f64 = 15.0;
/// The parachutes are armed this low, m (they open themselves at their own height).
const ARM_CHUTES_M: f64 = 12_000.0;

/// The world's air along a line straight up from sea level: density and the speed of sound
/// every `step` meters, sampled once from the world's [`Atmospheres`].
#[derive(Debug, Clone)]
pub struct AirTable {
    step: f64,
    ln_rho: Vec<f64>,
    sound: Vec<f64>,
}

impl AirTable {
    /// Up to 160 km every 200 m, over a body of `radius` with gravity `mu` (the world's
    /// atmospheres answer for a body by its gravity).
    pub fn sample(atmospheres: &Atmospheres, weather: &WeatherState, radius: f64, mu: f64) -> Self {
        let gravity = Gravity {
            bodies: vec![GravityBody {
                center: DVec3::ZERO,
                mu,
                radius,
            }],
            ..Default::default()
        };
        let step = 200.0;
        let n = (160_000.0 / step) as usize + 1;
        let (mut ln_rho, mut sound) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for i in 0..n {
            let s = atmospheres.sample(
                weather,
                &gravity,
                &WindField::default(),
                DVec3::new(0.0, radius + i as f64 * step, 0.0),
            );
            ln_rho.push((s.density as f64).max(1e-30).ln());
            sound.push((s.speed_of_sound as f64).max(1.0));
        }
        Self {
            step,
            ln_rho,
            sound,
        }
    }

    /// Density (kg/m³) and speed of sound (m/s) at an altitude.
    pub fn at(&self, altitude: f64) -> (f64, f64) {
        let x = (altitude.max(0.0) / self.step).min((self.ln_rho.len() - 1) as f64);
        let i = (x as usize).min(self.ln_rho.len() - 2);
        let f = x - i as f64;
        let ln = self.ln_rho[i] + (self.ln_rho[i + 1] - self.ln_rho[i]) * f;
        let a = self.sound[i] + (self.sound[i + 1] - self.sound[i]) * f;
        if x >= (self.ln_rho.len() - 1) as f64 {
            return (0.0, a);
        }
        (ln.exp(), a)
    }
}

/// What guidance knows of the planet and the capsule, in Earth-fixed axes.
#[derive(Debug, Clone)]
pub struct EntryModel {
    pub mu: f64,
    pub radius: f64,
    /// The planet's spin in its own axes, rad/s.
    pub omega: DVec3,
    pub air: AirTable,
    pub mass_kg: f64,
    /// Reference area (the heat shield's disc), m².
    pub area_m2: f64,
    /// Drag at trim over the capsule's drag straight on (`shield::Trim::drag_ratio`).
    pub drag_ratio: f64,
    /// Measured drag over the model's (starts at 1).
    pub kd: f64,
    pub lift_to_drag: f64,
    /// The predictions end this high, m ([`PREDICT_END_M`] unless set) ...
    pub end_m: f64,
    /// ... or once slower than this Mach number (0: never), where a Mars lander's supersonic
    /// parachute opens and its guidance hands over.
    pub end_mach: f64,
}

/// The rest of a flight as guidance foresees it.
#[derive(Debug, Clone, Copy)]
pub struct Prediction {
    /// Where it ends (at [`PREDICT_END_M`]), Earth-fixed.
    pub end: DVec3,
    pub seconds: f64,
    /// Highest deceleration on the way, g.
    pub peak_g: f64,
    /// It skipped back out of the air.
    pub skipped: bool,
}

impl EntryModel {
    /// Drag deceleration (m/s²) at a state, Earth-fixed.
    pub fn drag(&self, r: DVec3, v: DVec3) -> f64 {
        let (rho, sound) = self.air.at(r.length() - self.radius);
        let speed = v.length();
        if rho <= 0.0 || speed < 1e-3 {
            return 0.0;
        }
        let cd = blunt_cd((speed / sound) as f32) as f64 * self.drag_ratio * self.kd;
        0.5 * rho * speed * speed * cd * self.area_m2 / self.mass_kg
    }

    /// Gravity and the turning frame's pulls (Coriolis, centrifugal), m/s².
    pub fn non_aero(&self, r: DVec3, v: DVec3) -> DVec3 {
        let rl = r.length();
        -r * (self.mu / (rl * rl * rl))
            - 2.0 * self.omega.cross(v)
            - self.omega.cross(self.omega.cross(r))
    }

    /// Everything, with the lift banked `bank` radians (positive to the right).
    pub fn accel(&self, r: DVec3, v: DVec3, bank: f64) -> DVec3 {
        self.accel_lateral(r, v, bank, 1.0)
    }

    /// As [`Self::accel`], with the sideways part of the lift scaled by `lateral`.
    fn accel_lateral(&self, r: DVec3, v: DVec3, bank: f64, lateral: f64) -> DVec3 {
        let d = self.drag(r, v);
        let mut a = self.non_aero(r, v);
        if d > 0.0 {
            let (up, side) = lift_axes(r, v);
            let vh = v.normalize();
            a += -vh * d
                + (up * bank.cos() + side * (bank.sin() * lateral)) * (d * self.lift_to_drag);
        }
        a
    }

    /// Mach number at an altitude and velocity.
    pub fn mach(&self, altitude: f64, v: DVec3) -> f64 {
        v.length() / self.air.at(altitude).1
    }

    /// Fly from `(r, v)` with the bank on `plan` until [`Self::end_m`] (or
    /// [`Self::end_mach`]).
    pub fn predict(&self, r: DVec3, v: DVec3, plan: BankPlan) -> Prediction {
        self.predict_lateral(r, v, plan, 1.0)
    }

    /// As [`Self::predict`], with the sideways part of the lift scaled by `lateral` (0: the
    /// path the capsule would fly with its lift split evenly to both sides).
    pub fn predict_lateral(&self, r: DVec3, v: DVec3, plan: BankPlan, lateral: f64) -> Prediction {
        let (mut r, mut v) = (r, v);
        let mut t = 0.0;
        let mut peak: f64 = 0.0;
        let f = |r: DVec3, v: DVec3| (v, self.accel_lateral(r, v, plan.at(v.length()), lateral));
        loop {
            let h = r.length() - self.radius;
            let d = self.drag(r, v);
            peak = peak.max(d * (1.0 + self.lift_to_drag * self.lift_to_drag).sqrt() / G0);
            if h > 200_000.0 && r.dot(v) > 0.0 || t > 4_000.0 {
                return Prediction {
                    end: r,
                    seconds: t,
                    peak_g: peak,
                    skipped: true,
                };
            }
            // Big steps in the vacuum above the air, 1 s in it.
            let dt = if d < 0.01 && h > 100_000.0 { 5.0 } else { 1.0 };
            let (k1r, k1v) = f(r, v);
            let (k2r, k2v) = f(r + k1r * (dt / 2.0), v + k1v * (dt / 2.0));
            let (k3r, k3v) = f(r + k2r * (dt / 2.0), v + k2v * (dt / 2.0));
            let (k4r, k4v) = f(r + k3r * dt, v + k3v * dt);
            let r1 = r + (k1r + k2r * 2.0 + k3r * 2.0 + k4r) * (dt / 6.0);
            let v1 = v + (k1v + k2v * 2.0 + k3v * 2.0 + k4v) * (dt / 6.0);
            let h1 = r1.length() - self.radius;
            if h1 <= self.end_m {
                // Where it crossed the end height, between the two steps.
                let s = ((h - self.end_m) / (h - h1).max(1e-9)).clamp(0.0, 1.0);
                return Prediction {
                    end: r.lerp(r1, s),
                    seconds: t + dt * s,
                    peak_g: peak,
                    skipped: false,
                };
            }
            if self.end_mach > 0.0 {
                let (m0, m1) = (self.mach(h, v), self.mach(h1, v1));
                if m1 <= self.end_mach && r.dot(v) < 0.0 {
                    let s = ((m0 - self.end_mach) / (m0 - m1).max(1e-9)).clamp(0.0, 1.0);
                    return Prediction {
                        end: r.lerp(r1, s),
                        seconds: t + dt * s,
                        peak_g: peak,
                        skipped: false,
                    };
                }
            }
            (r, v, t) = (r1, v1, t + dt);
        }
    }
}

/// The bank over the rest of an entry, as guidance plans it: `now` (radians, positive right)
/// at the speed `speed` it has now, easing linearly with speed to `last` (same side) by
/// [`PLAN_END_MPS`] and held from there (Lu's numerical predictor-corrector flies its bank
/// linear in energy the same way). Lift turned further up at the end keeps the last plunge
/// shallow: a capsule that falls through the thick air steeply feels a second peak of g
/// higher than the first.
#[derive(Debug, Clone, Copy)]
pub struct BankPlan {
    pub now: f64,
    pub last: f64,
    pub speed: f64,
    /// The speed where `last` is reached, m/s ([`PLAN_END_MPS`] unless the guide says).
    pub end: f64,
}

impl BankPlan {
    /// The same bank all the way.
    pub fn hold(bank: f64) -> Self {
        Self {
            now: bank,
            last: bank.abs(),
            speed: 0.0,
            end: PLAN_END_MPS,
        }
    }

    /// The bank at a speed.
    pub fn at(&self, speed: f64) -> f64 {
        if self.speed <= self.end {
            return self.now;
        }
        let s = ((self.speed - speed) / (self.speed - self.end)).clamp(0.0, 1.0);
        let side = if self.now < 0.0 { -1.0 } else { 1.0 };
        side * (self.now.abs() + (self.last - self.now.abs()) * s)
    }
}

/// The lift's axes for a state: straight up off the velocity, and to its right.
fn lift_axes(r: DVec3, v: DVec3) -> (DVec3, DVec3) {
    let vh = v.normalize_or(DVec3::X);
    let rh = r.normalize_or(DVec3::Y);
    let up = (rh - vh * rh.dot(vh)).normalize_or(rh);
    (up, vh.cross(up))
}

/// How far along the great circle from `from` toward `target` a point lies, radians.
fn downrange(from: DVec3, target: DVec3, p: DVec3) -> f64 {
    let n = from.cross(target).normalize_or(DVec3::Y);
    let a = from.normalize();
    let b = p.normalize();
    a.cross(b).dot(n).atan2(a.dot(b))
}

/// Great-circle angle between two directions, radians.
fn angle(a: DVec3, b: DVec3) -> f64 {
    let (a, b) = (a.normalize(), b.normalize());
    a.cross(b).length().atan2(a.dot(b))
}

/// The bank guidance would fly now, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EntryPhase {
    /// Above the air, lift up, waiting for it to push.
    #[default]
    Coast,
    /// Lift straight up through the plunge.
    InitialRoll,
    /// Banking to land on the target.
    Guided,
    /// Under parachutes.
    Chutes,
    Down,
}

/// One second of an entry, for the HUD, tests and charts.
#[derive(Debug, Clone, Copy, Default)]
pub struct EntrySample {
    pub t: f64,
    pub altitude_m: f64,
    /// Against the air (Earth's surface), m/s.
    pub speed_mps: f64,
    /// Deceleration from the air (lift and drag), g.
    pub g: f64,
    pub bank_deg: f64,
    pub range_to_go_m: f64,
    /// The target off the capsule's path, m (positive to the left).
    pub crossrange_m: f64,
    /// Heating at the shield's nose, W/m².
    pub flux_w_m2: f64,
    /// Where the last prediction landed past (+) or short of the target, m.
    pub predicted_over_m: f64,
}

/// Where and how it came down.
#[derive(Debug, Clone, Copy)]
pub struct Landing {
    pub t: f64,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub miss_m: f64,
    /// How fast it came down, m/s, and its height over sea level when it stopped, m.
    pub speed_mps: f64,
    pub altitude_m: f64,
}

/// The core of the guidance, free of the world: give it the state each cycle, it answers the
/// bank to fly. Earth-fixed axes.
#[derive(Debug, Clone)]
pub struct BankGuide {
    pub model: EntryModel,
    /// Target, Earth-fixed (on the surface).
    pub target: DVec3,
    pub phase: EntryPhase,
    /// Bank asked for (radians, positive right) and flown (slewed at the roll rate).
    pub bank_target: f64,
    pub bank: f64,
    /// Which side the lift is turned to (+1 right).
    pub side: f64,
    pub reversals: u32,
    pub predicted_over_m: f64,
    /// Seconds to go to the end of the predictions (the last one's).
    pub t_go: f64,
    /// The target off the foreseen path, radians (positive to the left).
    pub cross: f64,
    last: Option<(f64, DVec3, DVec3)>,
    /// Last measured air deceleration, m/s².
    pub measured: f64,
    /// The bank held before guidance starts, radians (0: lift up, as Apollo flew; MSL rolled
    /// to 80° before the air so its plunge would not loft it).
    pub prebank: f64,
    /// Widens the crossrange corridor (1: Apollo's from the Moon). A slower entry from Mars
    /// orbit gets a narrow one by speed alone and reverses too often: MSL flew three.
    pub corridor_scale: f64,
    /// Steer the range from the first touch of the air, as Orion's guidance does (a 1.5 s
    /// initial roll, then energy management down through the first dip) instead of holding
    /// lift up until the plunge is over as Apollo did. A skip entry needs it: held lift up,
    /// Orion pulled out at 63 km still at 10.7 km/s, and no bank afterwards kept it in.
    pub steer_from_air: bool,
}

impl BankGuide {
    pub fn new(model: EntryModel, target: DVec3) -> Self {
        Self {
            model,
            target,
            phase: EntryPhase::Coast,
            bank_target: 0.0,
            bank: 0.0,
            side: 1.0,
            reversals: 0,
            predicted_over_m: 0.0,
            t_go: 500.0,
            cross: 0.0,
            last: None,
            measured: 0.0,
            prebank: 0.0,
            corridor_scale: 1.0,
            steer_from_air: false,
        }
    }

    /// Range to go (radians, over the ground) and how far the target lies off the path
    /// (radians, positive to the left; as of the last guidance cycle).
    pub fn geometry(&self, r: DVec3, _v: DVec3) -> (f64, f64) {
        (angle(r, self.target), self.cross)
    }

    /// How far the target lies to the left (radians) of where the capsule would come down
    /// with its lift banked `bank` but split evenly to both sides: the path over the turning
    /// ground with Earth's turning in it (which bends a lunar return's track by a few degrees
    /// against the line it starts along), and what the sideways lift has to make up.
    fn off_path(&self, r: DVec3, v: DVec3, bank: f64) -> f64 {
        let p = self.model.predict_lateral(r, v, self.plan(r, v, bank), 0.0);
        let n = r.cross(p.end).normalize_or_zero();
        if n == DVec3::ZERO || p.skipped {
            // Down already, or no landing foreseen: the line it flies along now.
            let n = r.cross(v).normalize_or(DVec3::Y);
            return self.target.normalize().dot(n).clamp(-1.0, 1.0).asin();
        }
        self.target.normalize().dot(n).clamp(-1.0, 1.0).asin()
    }

    /// The crossrange corridor at a speed, radians: wide when fast (a reversal costs little
    /// then and there is time to fix it), narrow when slow (Lu 2014: linear in speed).
    fn corridor(&self, speed: f64) -> f64 {
        (0.01 + 0.5 * (speed / 11_000.0).powi(2)).to_radians() * self.corridor_scale
    }

    /// Range left over (+) or short (−) of the target with `bank` held, m.
    /// The plan from a bank now (radians, signed).
    fn plan(&self, _r: DVec3, v: DVec3, bank: f64) -> BankPlan {
        BankPlan {
            now: bank,
            last: PLAN_LAST_RAD,
            speed: v.length(),
            // A skip's plan: the bank in the first dip sets the range, and the final entry,
            // from the top of the skip at about 7.5 km/s, is planned with the lift well up
            // (planned at the end of the whole entry, the bank held through the second
            // plunge came out at 115° and the capsule felt 11 g).
            end: if self.steer_from_air {
                SKIP_PLAN_END_MPS
            } else {
                PLAN_END_MPS
            },
        }
    }

    fn over(&self, r: DVec3, v: DVec3, bank: f64) -> (f64, f64) {
        let p = self.model.predict(r, v, self.plan(r, v, bank));
        if p.skipped {
            return (1e7, p.seconds);
        }
        (self.past(r, v, p.end), p.seconds)
    }

    /// How far a landing point lies past the target (+) or short of it, m: along the great
    /// circle toward the target, or near it, along the way the capsule flies over the ground
    /// (which still holds once it is over the target or past it).
    fn past(&self, r: DVec3, v: DVec3, end: DVec3) -> f64 {
        let to_go = angle(r, self.target) * self.model.radius;
        if to_go > NEAR_M {
            return (downrange(r, self.target, end) - angle(r, self.target)) * self.model.radius;
        }
        let up = r.normalize();
        let along = (v - up * v.dot(up)).normalize_or(DVec3::X);
        let flat = |p: DVec3| p.normalize() * self.model.radius;
        (flat(end) - flat(self.target)).dot(along)
    }

    /// The bank magnitude (0..π) that lands the prediction on the target, how far past it
    /// (+) or short the best prediction came down (m), and the time it took (s).
    fn solve(&self, r: DVec3, v: DVec3) -> (f64, f64, f64) {
        let s = self.side;
        let f = |b: f64| self.over(r, v, b * s);
        let pi = std::f64::consts::PI;
        let (mut a, (mut fa, ta)) = (0.0, f(0.0));
        if fa <= 0.0 {
            return (0.0, fa, ta);
        }
        let (mut b, (mut fb, tb)) = (pi, f(pi));
        if fb >= 0.0 {
            return (pi, fb, tb);
        }
        // Illinois false position: the range falls steadily as the lift turns down.
        let mut kept = 0;
        let (mut x, mut fx, mut tx) = (0.5 * pi, 0.0, ta);
        for _ in 0..16 {
            x = (a * fb - b * fa) / (fb - fa);
            (fx, tx) = f(x);
            if fx.abs() < 30.0 || (b - a) < 1e-4 {
                break;
            }
            if fx > 0.0 {
                (a, fa) = (x, fx);
                if kept == 1 {
                    fb *= 0.5;
                }
                kept = 1;
            } else {
                (b, fb) = (x, fx);
                if kept == -1 {
                    fa *= 0.5;
                }
                kept = -1;
            }
        }
        (x, fx, tx)
    }

    /// The bank (signed, through lift up: −π..π) whose landing is nearest the target, and
    /// how far off that landing is, m: the last minutes, when the lift has little reach left
    /// and both its range and its side count.
    fn nearest(&self, r: DVec3, v: DVec3) -> (f64, f64) {
        let miss = |b: f64| {
            let p = self.model.predict(r, v, BankPlan::hold(b));
            angle(p.end, self.target) * self.model.radius
        };
        let pi = std::f64::consts::PI;
        // A coarse look all round, then golden-section search about the best.
        let (mut best, mut best_m) = (self.bank_target, miss(self.bank_target));
        for i in 0..=16 {
            let b = -pi + i as f64 * pi / 8.0;
            let m = miss(b);
            if m < best_m {
                (best, best_m) = (b, m);
            }
        }
        let (mut a, mut c) = ((best - pi / 8.0).max(-pi), (best + pi / 8.0).min(pi));
        let k = 0.5 * (5f64.sqrt() - 1.0);
        for _ in 0..14 {
            let (x1, x2) = (c - k * (c - a), a + k * (c - a));
            if miss(x1) < miss(x2) {
                c = x2;
            } else {
                a = x1;
            }
        }
        let b = 0.5 * (a + c);
        let m = miss(b);
        if m < best_m { (b, m) } else { (best, best_m) }
    }

    /// Learn the capsule's drag and lift from how its velocity changed since the last cycle.
    fn measure(&mut self, t: f64, r: DVec3, v: DVec3) {
        if let Some((t0, r0, v0)) = self.last {
            let dt = t - t0;
            if dt > 0.2 {
                let m = &self.model;
                let a = (v - v0) / dt - (m.non_aero(r0, v0) + m.non_aero(r, v)) * 0.5;
                if a.length() > 40.0 * G0 {
                    // Not flight: the capsule was put somewhere new (a spawn, a reset).
                    self.last = Some((t, r, v));
                    return;
                }
                let vm = ((v + v0) * 0.5).normalize_or(DVec3::X);
                let drag = -a.dot(vm);
                let lift = (a + vm * drag).length();
                let unit = EntryModel {
                    kd: 1.0,
                    ..m.clone()
                };
                let model = 0.5 * (unit.drag(r0, v0) + unit.drag(r, v));
                self.measured = a.length();
                if model > 3.0 * AIR_ON && drag > 0.0 && v.length() > 1_000.0 {
                    let gain = 0.3;
                    let kd = (drag / model).clamp(0.5, 2.0);
                    self.model.kd += gain * (kd - self.model.kd);
                    let lod = (lift / drag).clamp(0.0, 0.6);
                    self.model.lift_to_drag += gain * (lod - self.model.lift_to_drag);
                }
            }
        }
        self.last = Some((t, r, v));
    }

    /// A guidance cycle at time `t` (s) with the capsule at `(r, v)` against the planet.
    pub fn cycle(&mut self, t: f64, r: DVec3, v: DVec3) {
        self.measure(t, r, v);
        let speed = v.length();
        let climb = r.normalize().dot(v);
        self.cross = self.off_path(r, v, self.bank_target.abs());
        let cross = self.cross;
        match self.phase {
            EntryPhase::Coast => {
                self.bank_target = self.prebank;
                if self.model.drag(r, v) >= AIR_ON {
                    self.phase = EntryPhase::InitialRoll;
                }
            }
            EntryPhase::InitialRoll => {
                self.bank_target = self.prebank;
                // Apollo held lift up until it pulled out of the plunge; MSL held its prebank
                // only until the air pushed at 0.2 g, then steered its range from there.
                let begun = if self.steer_from_air {
                    true
                } else if self.prebank != 0.0 {
                    self.model.drag(r, v) >= PREBANK_END_DRAG
                } else {
                    climb > -PULLED_OUT_MPS
                };
                if begun {
                    self.phase = EntryPhase::Guided;
                    // Turn the lift toward the target first.
                    self.side = if cross > 0.0 { -1.0 } else { 1.0 };
                }
            }
            EntryPhase::Guided => {
                if speed > LATE_MPS {
                    // Reverse when the target drifts out of the corridor on the far side.
                    let gate = self.corridor(speed);
                    if (self.side > 0.0 && cross > gate) || (self.side < 0.0 && cross < -gate) {
                        self.side = -self.side;
                        self.reversals += 1;
                    }
                } else if speed > FINAL_MPS {
                    // Slow, the sideways lift has little left to do: turn it to whichever
                    // side lands nearer the target, held to the end.
                    let b = self.bank_target.abs();
                    let miss = |side: f64| {
                        let p = self.model.predict(r, v, self.plan(r, v, b * side));
                        angle(p.end, self.target) * self.model.radius
                    };
                    if miss(-self.side) < miss(self.side) - LATE_FLIP_M {
                        self.side = -self.side;
                        self.reversals += 1;
                    }
                }
                if speed > FINAL_MPS {
                    let (bank, over, t_go) = self.solve(r, v);
                    self.bank_target = self.side * bank;
                    self.predicted_over_m = over;
                    self.t_go = t_go;
                } else {
                    let (bank, over) = self.nearest(r, v);
                    if bank * self.side < 0.0 {
                        self.side = -self.side;
                        self.reversals += 1;
                    }
                    self.bank_target = bank;
                    self.predicted_over_m = over;
                }
            }
            EntryPhase::Chutes | EntryPhase::Down => {}
        }
    }

    /// Roll toward the bank asked for at the roll rate, always through lift up (as Apollo
    /// reversed: rolling through lift down would dive the capsule into thicker air).
    pub fn slew(&mut self, dt: f64) {
        let step = ROLL_RATE_DEG_S.to_radians() * dt;
        self.bank += (self.bank_target - self.bank).clamp(-step, step);
    }
}

/// Fly a capsule's entry to a landing point by banking its lift. Put it on the capsule's
/// rocket body before the air (at the entry interface, or anywhere above it).
#[derive(Component, Debug, Clone)]
pub struct EntryGuidance {
    /// The body coming home to (its air and spin).
    pub body: String,
    pub target_lat_deg: f64,
    pub target_lon_deg: f64,
    /// Arm the parachutes (one staging press) low down.
    pub arm_chutes: bool,
    /// Coming down on land: the landing is the flight's to note (it is not taken as down 30 m
    /// over the sea), and the parachutes stay on until it is.
    pub on_land: bool,
    /// Guidance gives way to the parachutes below this altitude, m ([`ARM_CHUTES_M`]); a Mars
    /// lander's own sequence opens its parachute by Mach number instead (`f64::MIN` here).
    pub chutes_below_m: f64,
    /// The predictions end this high (m) or once slower than this Mach number (0: never):
    /// where the landing point is aimed at from (copied to the model).
    pub end_m: f64,
    pub end_mach: f64,
    /// The bank held until the plunge is over, radians ([`BankGuide::prebank`]).
    pub prebank: f64,
    /// [`BankGuide::corridor_scale`].
    pub corridor_scale: f64,
    /// [`BankGuide::steer_from_air`].
    pub steer_from_air: bool,
    /// Seconds since guidance started.
    pub t: f64,
    pub guide: Option<BankGuide>,
    /// One sample a second.
    pub log: Vec<EntrySample>,
    pub landed: Option<Landing>,
    /// The capsule's trim (its own axes) and its part's turn in the body.
    trim: Option<(shield::Trim, Quat)>,
    descent_mps: f64,
    still_s: f64,
    next_cycle: f64,
    armed: bool,
}

impl EntryGuidance {
    pub fn new(body: &str, target_lat_deg: f64, target_lon_deg: f64) -> Self {
        Self {
            body: body.into(),
            target_lat_deg,
            target_lon_deg,
            arm_chutes: true,
            on_land: false,
            chutes_below_m: ARM_CHUTES_M,
            end_m: PREDICT_END_M,
            end_mach: 0.0,
            prebank: 0.0,
            corridor_scale: 1.0,
            steer_from_air: false,
            t: 0.0,
            guide: None,
            log: Vec::new(),
            landed: None,
            trim: None,
            descent_mps: 0.0,
            still_s: 0.0,
            next_cycle: 0.0,
            armed: false,
        }
    }

    pub fn phase(&self) -> EntryPhase {
        self.guide.as_ref().map_or(EntryPhase::Coast, |g| g.phase)
    }

    pub fn peak_g(&self) -> f64 {
        self.log.iter().map(|s| s.g).fold(0.0, f64::max)
    }
}

/// The guidance's model for a capsule (`parts` of `rocket`): its trim from the shape of its
/// heat shield and where its centre of mass is, its mass, and the planet's air.
pub fn model_for(
    rocket: &Rocket,
    parts: &[usize],
    space: &SpaceState,
    body: &str,
    atmospheres: &Atmospheres,
    weather: &WeatherState,
) -> Option<(EntryModel, shield::Trim, Quat)> {
    let design = &rocket.design;
    let (i, _, panels) = shield::of_piece(design, parts)?;
    let p = &design.parts[i];
    let (mass, com, _) = piece_mass(design, parts, &rocket.fuel);
    let com_part = p.rotation.inverse() * (com - p.position);
    let trim = shield::trim(&panels, com_part)?;
    let b = space.body(body)?;
    let model = EntryModel {
        mu: b.mu,
        radius: b.radius_m,
        omega: b.orientation.inverse() * b.spin,
        air: AirTable::sample(atmospheres, weather, b.radius_m, b.mu),
        mass_kg: mass as f64,
        area_m2: std::f64::consts::PI * (shield::base_radius(p) as f64).powi(2),
        drag_ratio: trim.drag_ratio as f64,
        kd: 1.0,
        lift_to_drag: trim.lift_to_drag as f64,
        end_m: PREDICT_END_M,
        end_mach: 0.0,
    };
    Some((model, trim, p.rotation))
}

/// Entry guidance's system, in the fixed step with the vehicle controls.
pub struct EntryPlugin;

impl Plugin for EntryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            entry_system.in_set(engine_vehicles::VehicleSet::Controls),
        );
    }
}

/// Flies every [`EntryGuidance`] capsule: guidance each second, the roll every step, the
/// parachutes armed low down, and the landing noted (fixed step, with the vehicle controls).
#[allow(clippy::type_complexity)]
pub fn entry_system(
    space: Option<Res<SpaceState>>,
    gravity: Res<Gravity>,
    atmospheres: Option<Res<Atmospheres>>,
    weather: Option<Res<WeatherState>>,
    mut q: Query<(
        &mut EntryGuidance,
        &mut Rocket,
        &VehicleForces,
        Option<&HeatShield>,
    )>,
) {
    let (Some(space), Some(atmospheres)) = (space, atmospheres) else {
        return;
    };
    let weather = weather.map(|w| w.clone()).unwrap_or_default();
    for (mut eg, mut rocket, forces, shield_state) in &mut q {
        if eg.landed.is_some() {
            continue;
        }
        let Some(b) = space.body(&eg.body) else {
            continue;
        };
        let f = &forces.frame;
        let dt = f.dt as f64;
        if dt <= 0.0 {
            continue;
        }
        eg.t += dt;
        // The state against the planet, in its own axes.
        let to_body = (b.world_rotation.inverse()).normalize();
        let spin_w = space.world_from_inertial.0 * b.spin;
        let v_world =
            gravity.inertial_velocity(f.com, f.linear) - spin_w.cross(f.com - b.world_position);
        let r = to_body * (f.com - b.world_position);
        let v = to_body * v_world;
        if eg.guide.is_none() {
            let target = dir_from_lat_lon(eg.target_lat_deg, eg.target_lon_deg) * b.radius_m;
            let Some((mut model, trim, part_rot)) = model_for(
                &rocket,
                &rocket.parts,
                &space,
                &eg.body,
                &atmospheres,
                &weather,
            ) else {
                continue;
            };
            model.end_m = eg.end_m;
            model.end_mach = eg.end_mach;
            let mut guide = BankGuide::new(model, target);
            guide.side = 1.0;
            guide.prebank = eg.prebank;
            guide.steer_from_air = eg.steer_from_air;
            guide.corridor_scale = eg.corridor_scale;
            eg.guide = Some(guide);
            rocket.max_rate_deg_s = rocket.max_rate_deg_s.max(20.0);
            eg.trim = Some((trim, part_rot));
        }
        let altitude = r.length() - b.radius_m;
        let t = eg.t;
        let eg_chutes_below = eg.chutes_below_m;
        let cycle = t >= eg.next_cycle;
        let guide = eg.guide.as_mut().expect("guide");
        if cycle {
            guide.cycle(t, r, v);
        }
        guide.slew(dt);
        // Parachutes: armed low and slow; once open, the canopies fly the capsule.
        if guide.phase == EntryPhase::Guided && altitude < eg_chutes_below {
            guide.phase = EntryPhase::Chutes;
        }
        let phase = guide.phase;
        let bank = guide.bank;
        let (range, cross) = guide.geometry(r, v);
        let over = guide.predicted_over_m;
        let measured = guide.measured;
        if phase == EntryPhase::Chutes && eg.arm_chutes && !eg.armed {
            rocket.stage_requests += 1;
            eg.armed = true;
        }
        if rocket.chutes.iter().any(|c| c.open > 0.0) {
            rocket.steer = Steer::Free;
        } else if let Some((trim, part_rot)) = eg.trim {
            // Point the capsule so the wind meets it at its trim with the lift turned `bank`
            // about the wind.
            let (up, side) = lift_axes(r, v);
            let lift = up * bank.cos() + side * bank.sin();
            let to_world = b.world_rotation;
            let wind = (to_world * v.normalize()).as_vec3();
            let lift = (to_world * lift).as_vec3();
            let from =
                Mat3::from_cols(trim.moving, trim.lift_dir, trim.moving.cross(trim.lift_dir));
            let to = Mat3::from_cols(wind, lift, wind.cross(lift));
            let body_rot =
                Quat::from_mat3(&(to * from.transpose())).normalize() * part_rot.inverse();
            rocket.steer = Steer::Point {
                direction: body_rot * Vec3::Y,
                up: body_rot * Vec3::Z,
            };
            rocket.sas = false;
        }
        if cycle {
            eg.next_cycle = t + CYCLE_S;
            let sample = EntrySample {
                t,
                altitude_m: altitude,
                speed_mps: v.length(),
                g: measured / G0,
                bank_deg: bank.to_degrees(),
                range_to_go_m: range * b.radius_m,
                crossrange_m: cross * b.radius_m,
                flux_w_m2: shield_state.map_or(0.0, |s| s.heat_flux_w_m2 as f64),
                predicted_over_m: over,
            };
            eg.log.push(sample);
        }
        // Down at the sea (or stopped by whatever ground is there, under its parachutes).
        let speed = v.length();
        if speed > 1.0 {
            eg.descent_mps = speed;
            eg.still_s = 0.0;
        } else if phase == EntryPhase::Chutes {
            eg.still_s += dt;
        }
        if eg.on_land {
            // The flight notes the landing on the ground (crew_return).
        } else if altitude < 30.0 || eg.still_s > 3.0 {
            let d = r.normalize();
            let (lat, lon) = (
                d.y.clamp(-1.0, 1.0).asin().to_degrees(),
                d.x.atan2(d.z).to_degrees(),
            );
            let target = dir_from_lat_lon(eg.target_lat_deg, eg.target_lon_deg);
            eg.landed = Some(Landing {
                t,
                lat_deg: lat,
                lon_deg: lon,
                miss_m: angle(d, target) * b.radius_m,
                speed_mps: eg.descent_mps,
                altitude_m: altitude,
            });
            if let Some(g) = eg.guide.as_mut() {
                g.phase = EntryPhase::Down;
            }
            // The crew let the mains go in the water (Apollo's did, so the wind would not
            // drag the capsule over).
            for c in rocket.chutes.iter_mut().filter(|c| c.open > 0.0) {
                c.open = 0.0;
                c.armed = false;
                c.cut = true;
            }
        }
    }
}

/// An Apollo command module's entry from the Moon, as flown (NASA SP-4029, "Entry,
/// Splashdown, and Recovery"): the entry interface 400 000 ft up, the splashdown, and what
/// the crew felt.
#[derive(Debug, Clone, Copy)]
pub struct ApolloEntry {
    pub name: &'static str,
    /// Geodetic latitude and longitude at the entry interface, degrees.
    pub lat_deg: f64,
    pub lon_deg: f64,
    /// Against the stars, ft/s; degrees.
    pub speed_ft_s: f64,
    pub gamma_deg: f64,
    pub heading_deg: f64,
    pub splash: (f64, f64),
    pub max_g: f64,
    pub range_nmi: f64,
    /// Entry interface to splashdown, s.
    pub duration_s: f64,
    /// Splashdown to the target, nmi.
    pub miss_nmi: f64,
}

/// Apollo 10 (May 1969): the cleanest lunar return in the table; Apollo 8's figures match
/// it within a percent, but Apollo 8's listed entry point lies 1 153 nmi from its splashdown
/// and 8° off its heading, not the 1 292 nmi it flew, so it can't be flown from them.
pub const APOLLO_10: ApolloEntry = ApolloEntry {
    name: "Apollo 10",
    lat_deg: -23.60,
    lon_deg: 174.39,
    speed_ft_s: 36_314.0,
    gamma_deg: -6.54,
    heading_deg: 71.89,
    splash: (-15.07, -164.65),
    max_g: 6.78,
    range_nmi: 1_295.0,
    duration_s: 868.5,
    miss_nmi: 1.3,
};

/// Apollo 11 (July 1969): retargeted 215 nmi further out round a storm, so it flew a long
/// range with its lift held up longer.
pub const APOLLO_11: ApolloEntry = ApolloEntry {
    name: "Apollo 11",
    lat_deg: -3.19,
    lon_deg: 171.96,
    speed_ft_s: 36_194.4,
    gamma_deg: -6.48,
    heading_deg: 50.18,
    splash: (13.30, -169.15),
    max_g: 6.56,
    range_nmi: 1_497.0,
    duration_s: 929.3,
    miss_nmi: 1.7,
};

impl ApolloEntry {
    /// The entry interface as Earth-fixed position and velocity (against the ground), for a
    /// planet of `radius` spinning `omega` (its own axes).
    pub fn state(&self, radius: f64, omega: DVec3) -> (DVec3, DVec3) {
        let up = dir_from_lat_lon(self.lat_deg, self.lon_deg);
        let east = DVec3::Y.cross(up).normalize();
        let north = up.cross(east);
        let r = up * (radius + 121_920.0);
        let (gamma, heading) = (self.gamma_deg.to_radians(), self.heading_deg.to_radians());
        let v_inertial = (east * (gamma.cos() * heading.sin())
            + north * (gamma.cos() * heading.cos())
            + up * gamma.sin())
            * (self.speed_ft_s * 0.3048);
        (r, v_inertial - omega.cross(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The world's Earth and air, and the reference capsule's trim.
    fn model() -> EntryModel {
        let app = crate::sim_app();
        let space = app.world.resource::<SpaceState>();
        let e = space.body("Earth").unwrap();
        let cm = engine_vehicles::rocket::presets::heavy_reference()
            .parts
            .into_iter()
            .find(|p| p.heat_shield.is_some())
            .unwrap();
        let trim = shield::trim(
            &shield::panels(&cm, cm.heat_shield.as_ref().unwrap()),
            cm.mass_offset_m,
        )
        .unwrap();
        EntryModel {
            mu: e.mu,
            radius: e.radius_m,
            omega: e.orientation.inverse() * e.spin,
            air: AirTable::sample(
                app.world.resource::<Atmospheres>(),
                &app.world
                    .get_resource::<WeatherState>()
                    .cloned()
                    .unwrap_or_default(),
                e.radius_m,
                e.mu,
            ),
            mass_kg: 4_979.0,
            area_m2: std::f64::consts::PI * (cm.radius_m as f64).powi(2),
            drag_ratio: trim.drag_ratio as f64,
            kd: 1.0,
            lift_to_drag: trim.lift_to_drag as f64,
            end_m: PREDICT_END_M,
            end_mach: 0.0,
        }
    }

    /// Fly a point-mass capsule (`truth`, which guidance does not know exactly) under the
    /// guidance from Apollo 8's entry interface; the miss, peak g and time.
    fn fly(truth: &EntryModel, guide_model: EntryModel, a: &ApolloEntry) -> (f64, f64, f64, u32) {
        let (mut r, mut v) = a.state(truth.radius, truth.omega);
        let target = dir_from_lat_lon(a.splash.0, a.splash.1) * truth.radius;
        let mut g = BankGuide::new(guide_model, target);
        let dt = 0.05;
        let mut t = 0.0;
        let mut next = 0.0;
        let mut peak: f64 = 0.0;
        while r.length() - truth.radius > PREDICT_END_M && t < 2_000.0 {
            if t >= next {
                g.cycle(t, r, v);
                next += CYCLE_S;
                if t as i64 % 10 == 0 {
                    let (range, cross) = g.geometry(r, v);
                    println!(
                        "t {t:5.0} {:?} {:4.1} g h {:6.1} km v {:6.0} bank {:6.1}° range {:6.0} km cross {:6.1} km over {:7.1} km kd {:.3} L/D {:.3}",
                        g.phase,
                        g.measured / G0,
                        (r.length() - truth.radius) / 1e3,
                        v.length(),
                        g.bank.to_degrees(),
                        range * truth.radius / 1e3,
                        cross * truth.radius / 1e3,
                        g.predicted_over_m / 1e3,
                        g.model.kd,
                        g.model.lift_to_drag
                    );
                }
            }
            g.slew(dt);
            let bank = g.bank;
            let f = |r: DVec3, v: DVec3| (v, truth.accel(r, v, bank));
            let (k1r, k1v) = f(r, v);
            let (k2r, k2v) = f(r + k1r * (dt / 2.0), v + k1v * (dt / 2.0));
            let (k3r, k3v) = f(r + k2r * (dt / 2.0), v + k2v * (dt / 2.0));
            let (k4r, k4v) = f(r + k3r * dt, v + k3v * dt);
            r += (k1r + k2r * 2.0 + k3r * 2.0 + k4r) * (dt / 6.0);
            v += (k1v + k2v * 2.0 + k3v * 2.0 + k4v) * (dt / 6.0);
            t += dt;
            peak = peak.max(
                truth.drag(r, v) * (1.0 + truth.lift_to_drag * truth.lift_to_drag).sqrt() / G0,
            );
        }
        let miss = angle(r, target) * truth.radius;
        (miss, peak, t, g.reversals)
    }

    /// The guidance alone, on a point-mass capsule whose drag and lift are off from what it
    /// was told by 7%: Apollo 10's and 11's entries land on their splash points.
    #[test]
    fn guidance_lands_apollo_entries_with_a_capsule_it_does_not_know() {
        let m = model();
        for (kd, lod) in [(1.07, 0.28), (0.94, 0.32)] {
            let truth = EntryModel {
                kd,
                lift_to_drag: lod,
                ..m.clone()
            };
            for a in [APOLLO_10, APOLLO_11] {
                let (miss, peak, t, reversals) = fly(&truth, m.clone(), &a);
                println!(
                    "{} (drag ×{kd}, L/D {lod}): miss {:.2} km, peak {peak:.2} g ({}), {t:.0} s to {:.0} km, {reversals} reversals",
                    a.name,
                    miss / 1e3,
                    a.max_g,
                    PREDICT_END_M / 1e3
                );
                assert!(miss < 3_000.0, "{} missed by {:.1} km", a.name, miss / 1e3);
            }
        }
    }
}
