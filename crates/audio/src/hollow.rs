//! Hollow boards: a step on timber with air or water under it booms through the boards, and
//! a creaky board creaks under the weight, the same board the same way each time. Outdoors,
//! over a long drop (a rope bridge, a pier on stilts, a gangway), the ropes and joints groan
//! and the planks knock as they shift.
//!
//! What lies under a board comes from the physics world: the first collider under the foot,
//! then the next thing below it (another collider, the terrain or water). A board with
//! less than [`HOLLOW_FROM_M`] under it is laid on something and stays silent here.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::Env;
use engine_world::physics::{PhysicsQueries, QueryFilter};

use std::sync::OnceLock;

use serde::Deserialize;

use crate::Sound;
use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Noise, Resonator};
use crate::recordings::Recordings;

/// Air under a board from which it starts to sound hollow, m.
pub const HOLLOW_FROM_M: f32 = 0.25;
/// Drop under an open-air walkway from which it is hung or on stilts (ropes and joints), m.
pub const SPAN_FROM_M: f32 = 1.2;
/// Size of a board for creaks: a step within the same 0.5 m on the same walkway lands on
/// the same board.
const BOARD_M: f64 = 0.5;
/// Boards that creak.
const CREAKY: f32 = 0.35;

/// What is under a step on timber.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Underfoot {
    /// Air (or water) between the board and whatever is under it, m.
    pub gap_m: f32,
    /// Nothing over it (open sky): a walkway, a pier, a bridge, not an upper floor.
    pub open: bool,
    /// The board: same walkway and place, same board.
    pub board: u64,
}

impl Underfoot {
    /// 0 laid on the ground .. 1 a full hollow under it.
    pub fn hollow(&self) -> f32 {
        smooth(HOLLOW_FROM_M, 1.2, self.gap_m)
    }

    /// Hung over a drop in the open: ropes and joints that groan.
    pub fn span(&self) -> bool {
        self.open && self.gap_m >= SPAN_FROM_M
    }
}

/// Timber surfaces that sound hollow over air.
pub fn timber(material: &str) -> bool {
    let m = material.to_ascii_lowercase();
    ["wood", "plank", "board", "timber", "deck", "bamboo"]
        .iter()
        .any(|k| m.contains(k))
}

/// What lies under a step at `at` (the foot's contact point), or `None` when the foot is on
/// no collider (the terrain itself).
pub fn underfoot(
    physics: &PhysicsQueries,
    env: &Env,
    at: DVec3,
    walker: Option<Entity>,
) -> Option<Underfoot> {
    let mut filter = walker.map_or_else(QueryFilter::default, QueryFilter::excluding);
    let top = physics.raycast(at + DVec3::Y * 0.3, -Vec3::Y, 0.8, &filter)?;
    filter.exclude.push(top.entity);
    let below = physics
        .raycast(top.point - DVec3::Y * 0.01, -Vec3::Y, 8.0, &filter)
        .map_or(f64::NEG_INFINITY, |h| h.point.y);
    let ground = env.ground(at).map_or(f64::NEG_INFINITY, |g| g.height);
    let water = env
        .water(at)
        .map_or(f64::NEG_INFINITY, |w| w.surface_height);
    let floor = below.max(ground).max(water);
    let gap = if floor.is_finite() {
        (top.point.y - floor).clamp(0.0, 8.0) as f32
    } else {
        8.0
    };
    if gap < HOLLOW_FROM_M {
        return Some(Underfoot {
            gap_m: gap,
            open: false,
            board: 0,
        });
    }
    // An upper floor has a ceiling or a roof over it; a walkway has the sky.
    filter.exclude.pop();
    let open = physics
        .raycast(top.point + DVec3::Y * 2.2, Vec3::Y, 12.0, &filter)
        .is_none();
    let cell = |v: f64| (v / BOARD_M).floor() as i64 as u64;
    let board = hash(top.entity.to_bits() ^ cell(at.x).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        ^ hash(cell(at.z).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    Some(Underfoot {
        gap_m: gap,
        open,
        board,
    })
}

fn hash(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    x ^ (x >> 33)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Deserialize)]
struct TakesJson {
    files: Vec<TakeFile>,
}

/// Recorded creaks (`assets/audio/creaks.json`): single creaks cut from floorboard
/// recordings (`species` "floorboard") and a mooring rope's (`"rope"`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str::<TakesJson>(include_str!("../../../assets/audio/creaks.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/creaks.json: {e}");
                Vec::new()
            })
    })
}

/// Every cut of `kind` ("floorboard", "rope").
fn cuts(kind: &str) -> Vec<(&'static TakeFile, Cut)> {
    takes()
        .iter()
        .filter(|f| f.species == kind)
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

/// A creak: stick-slip pulses gliding in rate, ringing a board's (or a rope's) modes; or a
/// recorded creak in its place.
struct Creak {
    start: u32,
    len: u32,
    phase: f32,
    rate: (f32, f32),
    modes: [Resonator; 3],
    amp: f32,
    /// A rope's, not a board's.
    rope: bool,
    /// The recorded creak playing instead, and its loudness to aim for (RMS).
    take: Option<TakeSound>,
    take_rms: f32,
}

impl Creak {
    fn new(fs: f32, start_s: f32, secs: f32, base: f32, rate: (f32, f32), amp: f32) -> Self {
        Self {
            rope: false,
            take: None,
            take_rms: 0.0,
            start: (start_s * fs) as u32,
            len: (secs * fs).max(1.0) as u32,
            phase: 0.0,
            rate,
            modes: [
                Resonator::new(fs, base, 0.035),
                Resonator::new(fs, base * 1.83, 0.028),
                Resonator::new(fs, base * 3.07, 0.02),
            ],
            amp,
        }
    }

    fn end(&self) -> u32 {
        self.start + self.len
    }

    #[inline]
    fn next(&mut self, t: u32, fs: f32, rng: &mut Noise) -> f32 {
        let mut kick = 0.0;
        if self.take.is_none() && t >= self.start && t < self.end() {
            let x = (t - self.start) as f32 / self.len as f32;
            // The weight comes on and the slip speeds up, then eases off.
            let rate = self.rate.0 + (self.rate.1 - self.rate.0) * (x * std::f32::consts::PI).sin();
            self.phase += rate * rng.range(0.85, 1.15) / fs;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                let env = (x * std::f32::consts::PI).sin().powf(0.6);
                kick = env * rng.range(0.5, 1.0) * self.amp;
            }
        }
        self.modes.iter_mut().map(|m| m.process(kick)).sum()
    }
}

/// The boards' part of a step on hollow timber: the boom of the boards and the air under
/// them, a creak if the board creaks, and on a span the ropes and the planks shifting. Mono;
/// plays beside the footstep itself.
pub struct HollowStep {
    fs: f32,
    t: u32,
    len: u32,
    rng: Noise,
    /// Heel then toe: sample, strength.
    kicks: [(u32, f32); 2],
    boards: [Resonator; 3],
    air: Resonator,
    boom: f32,
    air_level: f32,
    dull: Biquad,
    creaks: Vec<Creak>,
    /// A plank knocking against its neighbour as it shifts.
    knock: Option<(u32, Resonator, f32)>,
    board: u64,
    scratch: Vec<f32>,
}

impl HollowStep {
    /// `intensity` as the footstep's (0..~1.5), `load` the walker's weight over 75 kg,
    /// `roll_s` heel to toe.
    pub fn new(
        fs: f32,
        under: &Underfoot,
        intensity: f32,
        load: f32,
        roll_s: f32,
        seed: u64,
    ) -> Self {
        let mut rng = Noise::new(seed ^ 0x4807_70B0);
        // The board's own voice: fixed by the board, so it creaks the same way each time.
        let mut board = Noise::new(under.board | 1);
        let hollow = under.hollow();
        let load = load.clamp(0.3, 2.0);
        let hit = intensity.clamp(0.0, 1.6);
        // Short planks hung across a bridge ring higher than a floor's long boards.
        let f1 = if under.span() {
            board.range(170.0, 300.0)
        } else {
            board.range(85.0, 165.0)
        };
        // Bending modes of a free board: 1, 2.76, 5.40.
        let boards = [
            Resonator::new(fs, f1, board.range(0.07, 0.13)),
            Resonator::new(fs, f1 * 2.76, 0.06),
            Resonator::new(fs, f1 * 5.40, 0.035),
        ];
        // The air under it: a quarter wave over the gap, a low thud.
        let air_hz = (343.0 / (4.0 * under.gap_m.max(0.3))).clamp(45.0, 200.0);
        let air = Resonator::new(fs, air_hz, 0.16);
        let mut creaks = Vec::new();
        let mut end_s: f32 = roll_s + 0.35;
        // A creaky board creaks under most steps, harder under a heavier walker.
        if board.chance(CREAKY) && rng.chance((0.55 + 0.25 * load).min(0.95)) {
            let base = board.range(380.0, 1_250.0);
            let r0 = board.range(70.0, 260.0);
            let r1 = r0 * board.range(1.4, 3.2);
            let start = rng.range(0.03, 0.06) + roll_s * rng.range(0.2, 0.7);
            let secs = board.range(0.12, 0.45) * rng.range(0.8, 1.2);
            let amp = 0.16 * hollow.max(0.3) * load.sqrt() * rng.range(0.7, 1.1);
            end_s = end_s.max(start + secs + 0.1);
            let mut c = Creak::new(fs, start, secs, base, (r0, r1), amp);
            c.take_rms = 0.05 * hollow.max(0.3) * load.sqrt() * rng.range(0.7, 1.1);
            creaks.push(c);
        }
        let mut knock = None;
        if under.span() {
            // The ropes and lashings take the weight.
            if rng.chance(0.45 * load.min(1.4)) {
                let start = rng.range(0.08, 0.3);
                let secs = rng.range(0.35, 0.9);
                let base = rng.range(480.0, 1_000.0);
                let r = rng.range(30.0, 80.0);
                end_s = end_s.max(start + secs + 0.1);
                let mut c = Creak::new(
                    fs,
                    start,
                    secs,
                    base,
                    (r, r * rng.range(0.6, 1.8)),
                    0.09 * rng.range(0.6, 1.0),
                );
                c.rope = true;
                c.take_rms = 0.03 * rng.range(0.6, 1.0);
                creaks.push(c);
            }
            if rng.chance(0.35) {
                let at = rng.range(0.05, roll_s + 0.15);
                knock = Some((
                    (at * fs) as u32,
                    Resonator::new(fs, rng.range(550.0, 950.0), 0.03),
                    0.25 * rng.range(0.5, 1.0),
                ));
            }
        }
        Self {
            fs,
            t: 0,
            len: (end_s * fs) as u32,
            kicks: [(0, hit), ((roll_s * fs) as u32, hit * 0.45)],
            boards,
            air,
            boom: 0.22 * hollow,
            air_level: 0.35 * hollow * smooth(0.3, 1.5, under.gap_m),
            dull: Biquad::lowpass(fs, 1_400.0, 0.7),
            creaks,
            knock,
            board: under.board,
            scratch: Vec::new(),
            rng,
        }
    }

    /// Recorded creaks in place of the synthesized ones, where they have loaded (`wait`:
    /// wait for them, for tools and tests). The same board plays the same creak each time,
    /// at its own pitch; ropes pick any.
    pub fn recorded(mut self, recordings: &mut Recordings, wait: bool) -> Self {
        let fs = self.fs;
        for c in &mut self.creaks {
            let kind = if c.rope { "rope" } else { "floorboard" };
            let all = cuts(kind);
            if all.is_empty() {
                continue;
            }
            // Have every file loading, so the next creak has its pick.
            for (f, _) in &all {
                recordings.get(&f.path());
            }
            let mut voice = Noise::new(self.board ^ 0xC4EA_C0DE);
            let pick = if c.rope {
                (self.rng.uniform() * all.len() as f32) as usize
            } else {
                (self.board % all.len() as u64) as usize
            }
            .min(all.len() - 1);
            let (file, cut) = all[pick];
            let rec = if wait {
                recordings.wait(&file.path(), 5.0)
            } else {
                recordings.loaded(&file.path())
            };
            let Some(rec) = rec else {
                continue;
            };
            let pitch = voice.range(0.88, 1.12) * self.rng.range(0.97, 1.03);
            let gain = c.take_rms / cut.rms.max(1e-5);
            if let Some(take) = TakeSound::filtered(fs, &rec, cut, pitch, gain, file.highpass_hz) {
                let end = c.start + (take.secs(fs) * fs) as u32;
                self.len = self.len.max(end + (0.05 * fs) as u32);
                c.take = Some(take);
            }
        }
        self
    }

    /// Whether this step creaks (a creaky board, or the ropes of a span).
    pub fn creaks(&self) -> bool {
        !self.creaks.is_empty()
    }
}

impl Sound for HollowStep {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.synth(out);
        // The recorded creaks, each from its start.
        let t0 = self.t - n as u32;
        for c in &mut self.creaks {
            let Some(take) = &mut c.take else {
                continue;
            };
            let from = c.start.saturating_sub(t0) as usize;
            if from >= n {
                continue;
            }
            self.scratch.clear();
            self.scratch.resize(n - from, 0.0);
            let got = take.fill(&mut self.scratch);
            for (o, v) in out[from..from + got].iter_mut().zip(&self.scratch) {
                *o += v;
            }
        }
        n
    }
}

impl HollowStep {
    fn synth(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            let t = self.t;
            // The heel's blow is a few ms of force, not a click: a short half sine.
            let mut force = 0.0;
            for (at, s) in self.kicks {
                let w = (0.006 * fs) as u32;
                if t >= at && t < at + w {
                    let x = (t - at) as f32 / w as f32;
                    force += s * (x * std::f32::consts::PI).sin() * std::f32::consts::FRAC_PI_2
                        / w as f32;
                }
            }
            let b: f32 = self.boards.iter_mut().map(|m| m.process(force)).sum();
            let a = self.air.process(force);
            let mut y = self.dull.process(b * self.boom + a * self.air_level);
            for c in &mut self.creaks {
                y += c.next(t, fs, &mut self.rng);
            }
            if let Some((at, m, amp)) = &mut self.knock {
                let k = if t == *at { *amp } else { 0.0 };
                y += m.process(k);
            }
            *o = y.tanh();
            self.t += 1;
        }
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(s: &mut HollowStep) -> Vec<f32> {
        let mut out = vec![0.0; 48_000 * 2];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn band(x: &[f32], lo: f32, hi: f32) -> f32 {
        let fs = 48_000.0;
        let mut f = [Biquad::highpass(fs, lo, 0.7), Biquad::lowpass(fs, hi, 0.7)];
        let e: f32 = x
            .iter()
            .map(|v| {
                let h = f[0].process(*v);
                let y = f[1].process(h);
                y * y
            })
            .sum();
        (e / x.len().max(1) as f32).sqrt()
    }

    fn under(gap: f32, open: bool, board: u64) -> Underfoot {
        Underfoot {
            gap_m: gap,
            open,
            board,
        }
    }

    #[test]
    fn more_air_under_booms_more() {
        let low = band(
            &render(&mut HollowStep::new(
                48_000.0,
                &under(0.3, false, 2),
                1.0,
                1.0,
                0.15,
                1,
            )),
            40.0,
            400.0,
        );
        let high = band(
            &render(&mut HollowStep::new(
                48_000.0,
                &under(2.0, false, 2),
                1.0,
                1.0,
                0.15,
                1,
            )),
            40.0,
            400.0,
        );
        assert!(high > low * 2.0, "{high} vs {low}");
    }

    #[test]
    fn the_same_board_creaks_each_time_and_others_do_not() {
        let creaky = (1..400u64)
            .filter(|b| {
                HollowStep::new(48_000.0, &under(1.0, false, *b), 1.0, 1.0, 0.15, 3).creaks()
            })
            .count();
        // About a third of boards creak.
        assert!((90..200).contains(&creaky), "{creaky}");
        // A creaky board creaks under most steps.
        let board = (1..400u64)
            .find(|b| HollowStep::new(48_000.0, &under(1.0, false, *b), 1.0, 1.0, 0.15, 3).creaks())
            .unwrap();
        let steps = (0..40u64)
            .filter(|s| {
                HollowStep::new(48_000.0, &under(1.0, false, board), 1.0, 1.0, 0.15, *s).creaks()
            })
            .count();
        assert!(steps >= 24, "{steps}");
        // A solid board never does.
        let quiet = (1..400u64).find(|b| {
            (0..20u64).all(|s| {
                !HollowStep::new(48_000.0, &under(1.0, false, *b), 1.0, 1.0, 0.15, s).creaks()
            })
        });
        assert!(quiet.is_some());
    }

    #[test]
    fn a_span_groans_on_its_ropes() {
        let n = (0..60u64)
            .filter(|s| {
                HollowStep::new(48_000.0, &under(3.0, true, 7_000 + s), 1.0, 1.0, 0.15, *s).creaks()
            })
            .count();
        let floor = (0..60u64)
            .filter(|s| {
                HollowStep::new(48_000.0, &under(3.0, false, 7_000 + s), 1.0, 1.0, 0.15, *s)
                    .creaks()
            })
            .count();
        assert!(n > floor + 10, "{n} vs {floor}");
        let peak = render(&mut HollowStep::new(
            48_000.0,
            &under(3.0, true, 9),
            1.5,
            2.0,
            0.15,
            4,
        ))
        .iter()
        .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak < 1.0 && peak > 0.01, "{peak}");
    }
}
