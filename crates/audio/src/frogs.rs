//! Frogs calling from still water at dusk and through warm nights: tree frogs' fast
//! "krek-krek-krek", marsh frogs' laughing rattle and the low purr of pool frogs, each frog
//! its own voice in a chorus that swells after rain and falls quiet in the cold, by day and
//! out of season ([`FrogChorus`]).
//!
//! The choruses sit at the water nearest the listener (ponds, ditches, marsh and the swamp
//! between a city's rafts), found by sampling the water around the listener; flowing water
//! has none. A recording of a frog chorus plays under each, as loud as its frogs are many.
//!
//! The calls follow published field descriptions: the European tree frog (Hyla arborea) calls
//! in bursts of notes, three to seven a second, each a train of pulses with its energy near
//! 2 to 2.6 kHz; the marsh frog (Pelophylax ridibundus) laughs in rattling notes with its
//! energy near 1 to 1.6 kHz; pool and common frogs purr low, a pulse train near 400 to 700 Hz.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{PhysicsQueries, QueryFilter};
use engine_world::{Env, PrecipitationKind, WorldShift};

use crate::dsp::{Biquad, Noise, Resonator};
use crate::layers::{HighPassed, Layer, Layered};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A recording of a frog chorus in a ditch at dusk, under each chorus.
pub const FROG_BED: &str = "fetched/audio/ambience/swamp/oliver1206_frogs_233404.ogg";

/// A kind of frog and how it calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frog {
    /// Tree frog: loud bursts of short "krek" notes, high.
    Tree,
    /// Marsh frog: a laughing rattle of notes, middle.
    Marsh,
    /// Pool or common frog: a low purr.
    Pool,
}

impl Frog {
    /// The call: fundamental (Hz) and the harmonics' levels (the second carries a tree
    /// frog's call, a marsh frog's spreads over the first four), pulse rate in a note (/s),
    /// note length (s), notes a second, notes in a call (fewest, most), seconds between calls
    /// (least, most) and level.
    fn call(self) -> Call {
        match self {
            Frog::Tree => Call {
                f0: 1_150.0,
                harmonics: [0.5, 1.0, 0.25, 0.06],
                pulse_hz: 160.0,
                note_s: 0.05,
                notes_per_s: 4.5,
                notes: (5, 18),
                rest_s: (4.0, 14.0),
                level: 0.9,
            },
            Frog::Marsh => Call {
                f0: 620.0,
                harmonics: [0.55, 1.0, 0.7, 0.3],
                pulse_hz: 75.0,
                note_s: 0.13,
                notes_per_s: 5.5,
                notes: (4, 11),
                rest_s: (4.0, 15.0),
                level: 1.0,
            },
            Frog::Pool => Call {
                f0: 310.0,
                harmonics: [0.35, 1.0, 0.7, 0.35],
                pulse_hz: 28.0,
                note_s: 0.55,
                notes_per_s: 1.1,
                notes: (1, 3),
                rest_s: (3.0, 12.0),
                level: 0.45,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Call {
    f0: f32,
    harmonics: [f32; 4],
    pulse_hz: f32,
    note_s: f32,
    notes_per_s: f32,
    notes: (u32, u32),
    rest_s: (f32, f32),
    level: f32,
}

/// One frog: its voice and where it is in its calling. Each pulse of a note is a click of
/// the vocal cords ringing the throat's harmonics briefly (pulsed, harmonic, as frog calls
/// are on a spectrogram), the vocal sac swelling the note in and out.
struct Caller {
    kind: Frog,
    call: Call,
    f0: f32,
    pulse_hz: f32,
    note_s: f32,
    note_gap_s: f32,
    level: f32,
    /// Samples to the next note, notes left in this call.
    wait: u32,
    notes_left: u32,
    /// In a note: samples into it and its length.
    t: u32,
    len: u32,
    pulse_phase: f32,
    /// In a call (between its notes too).
    in_call: bool,
    modes: [Resonator; 4],
}

impl Caller {
    fn new(fs: f32, kind: Frog, rng: &mut Noise) -> Self {
        let call = kind.call();
        // Bigger frogs call lower and slower.
        let size = rng.range(0.88, 1.14);
        let f0 = call.f0 / size;
        let modes = Self::tune(fs, f0, rng);
        Self {
            kind,
            call,
            f0,
            pulse_hz: call.pulse_hz * rng.range(0.85, 1.15) / size.sqrt(),
            note_s: call.note_s * rng.range(0.8, 1.2) * size,
            note_gap_s: 1.0 / (call.notes_per_s * rng.range(0.8, 1.2)),
            level: call.level * rng.range(0.4, 1.0),
            wait: (rng.range(0.0, 8.0) * fs) as u32,
            notes_left: 0,
            t: 0,
            len: 0,
            pulse_phase: 1.0,
            in_call: false,
            modes,
        }
    }

    fn tune(fs: f32, f0: f32, rng: &mut Noise) -> [Resonator; 4] {
        std::array::from_fn(|k| {
            let f = f0 * (k + 1) as f32 * rng.range(0.99, 1.01);
            Resonator::new(fs, f.min(fs * 0.45), rng.range(0.006, 0.012))
        })
    }

    #[inline]
    fn next(&mut self, fs: f32, rng: &mut Noise, activity: f32, quiet: bool) -> f32 {
        if self.len == 0 {
            if self.wait > 0 {
                self.wait -= 1;
                return self.ring(0.0);
            }
            if self.notes_left == 0 {
                if self.in_call {
                    // A call just ended: rest, longer when few are calling.
                    self.in_call = false;
                    let (lo, hi) = self.call.rest_s;
                    let eager = 0.35 + 0.9 * activity;
                    self.wait = (rng.range(lo, hi) / eager * fs) as u32;
                } else if quiet || activity <= 0.05 {
                    // Rested, but the neighbours are in full voice (frogs take turns):
                    // wait for a gap.
                    self.wait = (rng.range(0.2, 0.9) * fs) as u32;
                } else {
                    let (a, b) = self.call.notes;
                    self.notes_left = a + (rng.uniform() * (b - a + 1) as f32) as u32;
                    self.in_call = true;
                    // Each call a touch higher or lower.
                    let f = self.f0 * rng.range(0.97, 1.03);
                    self.modes = Self::tune(fs, f, rng);
                }
                return self.ring(0.0);
            }
            self.notes_left -= 1;
            self.t = 0;
            self.len = (self.note_s * rng.range(0.85, 1.15) * fs) as u32;
            self.wait =
                ((self.note_gap_s - self.note_s).max(0.015) * rng.range(0.85, 1.15) * fs) as u32;
            self.pulse_phase = 1.0;
        }
        let p = self.t as f32 / self.len as f32;
        // The note swells in and dies away.
        let env = (p / 0.2).min(1.0).min((1.0 - p) / 0.35).max(0.0);
        // Pulses: faster through the note.
        self.pulse_phase += self.pulse_hz * (0.9 + 0.2 * p) / fs;
        let kick = if self.pulse_phase >= 1.0 {
            self.pulse_phase -= 1.0;
            env * rng.range(0.8, 1.2)
        } else {
            0.0
        };
        self.t += 1;
        if self.t >= self.len {
            self.len = 0;
        }
        self.ring(kick) + rng.white() * env * 0.01
    }

    #[inline]
    fn ring(&mut self, kick: f32) -> f32 {
        let h = self.call.harmonics;
        let mut y = 0.0;
        for (m, a) in self.modes.iter_mut().zip(h) {
            y += m.process(kick * a);
        }
        y * self.level
    }

    fn calling(&self) -> bool {
        self.in_call
    }
}

/// A chorus of frogs at one stretch of water. Mono. Param `"activity"` (0 none calling ..
/// 1 a warm wet night in spring, every frog in full voice).
pub struct FrogChorus {
    fs: f32,
    rng: Noise,
    frogs: Vec<Caller>,
    activity: f32,
    /// The pulses' low thump and top fizz cut: a chorus heard across water sits in the
    /// 0.5..3 kHz the calls carry (as the recordings do).
    band: [Biquad; 3],
}

/// Frogs in a chorus at most.
const FROGS: usize = 9;
/// Level of the chorus synthesis.
const CHORUS_GAIN: f32 = 0.16;

impl FrogChorus {
    pub fn new(fs: f32, activity: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0xF706_C0A5);
        // Each water has its own mix: mostly one kind, a few of the others.
        let main = match (rng.uniform() * 6.0) as u32 {
            0 | 1 => Frog::Tree,
            5 => Frog::Pool,
            _ => Frog::Marsh,
        };
        let frogs = (0..FROGS)
            .map(|_| {
                let kind = if rng.chance(0.6) {
                    main
                } else {
                    match (rng.uniform() * 5.0) as u32 {
                        0 | 1 => Frog::Tree,
                        2 | 3 => Frog::Marsh,
                        _ => Frog::Pool,
                    }
                };
                Caller::new(fs, kind, &mut rng)
            })
            .collect();
        Self {
            fs,
            rng,
            frogs,
            activity: activity.clamp(0.0, 1.0),
            band: [
                Biquad::highpass(fs, 380.0, 0.54),
                Biquad::highpass(fs, 380.0, 1.31),
                Biquad::lowpass(fs, 3_000.0, 0.7),
            ],
        }
    }

    /// The kinds of frog in it.
    pub fn kinds(&self) -> Vec<Frog> {
        self.frogs.iter().map(|f| f.kind).collect()
    }
}

impl Sound for FrogChorus {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        // How many may call: a few on a cool evening, all of them on a warm wet night.
        let calling = (self.activity * FROGS as f32).ceil() as usize;
        for o in out.iter_mut() {
            let mut y = 0.0;
            let loud = self.frogs.iter().filter(|f| f.calling()).count();
            // Frogs leave gaps for each other: two calling on a cool evening, four on a
            // warm wet night.
            let room = 2 + (2.0 * self.activity).round() as usize;
            for (i, f) in self.frogs.iter_mut().enumerate() {
                let off = i >= calling;
                // Too many at once and the rest hold off.
                let quiet = off || loud >= room;
                y += f.next(fs, &mut self.rng, self.activity, quiet);
            }
            let y = self.band.iter_mut().fold(y, |y, f| f.process(y));
            *o = (y * CHORUS_GAIN).tanh();
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "activity" {
            self.activity = value.clamp(0.0, 1.0);
        }
    }
}

/// How eagerly frogs call: 0 none .. 1 a warm, wet spring night. `sun` is the sine of the
/// sun's height, `day_of_year` 0..365 (northern seasons; breeding in spring, calling on
/// into summer).
pub fn frog_activity(
    sun: f32,
    celsius: f32,
    rain_mm_h: f32,
    snowing: bool,
    day_of_year: f32,
) -> f32 {
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // Dusk and night; a few still call by day.
    let dark = 1.0 - smooth(-0.05, 0.15, sun);
    let hours = 0.12 + 0.88 * dark;
    let warm = smooth(7.0, 15.0, celsius);
    // Rain brings them out; a downpour drowns them out.
    let wet = 1.0 + 0.4 * smooth(0.1, 1.5, rain_mm_h) - 0.6 * smooth(6.0, 20.0, rain_mm_h);
    let season = smooth(70.0, 105.0, day_of_year) * (1.0 - smooth(215.0, 265.0, day_of_year));
    let snow = if snowing { 0.0 } else { 1.0 };
    (hours * warm * wet * season * snow).clamp(0.0, 1.0)
}

/// Most choruses heard at once, how far apart they are, and where they may be.
const MAX_CHORUSES: usize = 3;
const APART_M: f64 = 18.0;
const NEAREST_M: f64 = 6.0;
const FARTHEST_M: f64 = 45.0;
/// How far a chorus is heard, m.
const REACH_M: f32 = 90.0;
/// Seconds between looks for water.
const LOOK_S: f64 = 2.0;

#[derive(Default, Clone, Copy)]
struct Spot {
    id: VoiceId,
    at: DVec3,
}

#[derive(Default)]
pub(crate) struct Frogs {
    spots: [Spot; MAX_CHORUSES],
    next_look: f64,
}

/// Whether the water at `p` is open for a few metres round (not under a deck or a raft, nor
/// a crack between two).
fn open(physics: Option<&PhysicsQueries>, p: DVec3, surface: f64) -> bool {
    let Some(q) = physics else {
        return true;
    };
    [(0.0, 0.0), (2.0, 0.0), (-2.0, 0.0), (0.0, 2.0), (0.0, -2.0)]
        .iter()
        .all(|(dx, dz)| {
            let from = DVec3::new(p.x + dx, surface + 3.0, p.z + dz);
            q.raycast(from, -Vec3::Y, 3.2, &QueryFilter::default())
                .is_none()
        })
}

/// Still water around `listener`: points on rings out from it where there is open water (no
/// deck or raft over it) that is not flowing, nearest first.
fn still_water(env: &Env, physics: Option<&PhysicsQueries>, listener: DVec3) -> Vec<DVec3> {
    let mut found = Vec::new();
    for ring in [NEAREST_M, 12.0, 20.0, 30.0, FARTHEST_M] {
        let n = (ring * 0.6).clamp(8.0, 24.0) as usize;
        for k in 0..n {
            let a = (k as f64 + 0.5 * (ring / 7.0).fract()) / n as f64 * std::f64::consts::TAU;
            let p = listener + DVec3::new(a.cos() * ring, 0.0, a.sin() * ring);
            let Some(w) = env.water(DVec3::new(p.x, p.y + 50.0, p.z)) else {
                continue;
            };
            if w.depth > 0.05 && w.velocity.length() < 0.35 && open(physics, p, w.surface_height) {
                found.push(DVec3::new(p.x, w.surface_height + 0.05, p.z));
            }
        }
    }
    found
}

/// Play frog choruses at the still water near the listener when frogs are calling.
#[allow(clippy::too_many_arguments)]
pub(crate) fn frog_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    physics: Option<Res<PhysicsQueries>>,
    time: Res<Time>,
    mut recordings: ResMut<Recordings>,
    mut shifts: MessageReader<WorldShift>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<Frogs>,
) {
    let st = &mut *state;
    for s in shifts.read() {
        for spot in &mut st.spots {
            spot.at = s.point(spot.at);
        }
    }
    let listener = audio.listener_position();
    let up = env.up(listener);
    let w = &env.weather;
    let sun = w.sun_direction.dot(up);
    let celsius = env.temperature(listener);
    let snowing = w.precipitation_kind == PrecipitationKind::Snow && w.precipitation_mm_h > 0.2;
    let rain = if snowing { 0.0 } else { w.precipitation_mm_h };
    let activity = frog_activity(sun, celsius, rain, snowing, w.day_of_year);
    let enabled = audio.is_running() && settings.frogs && settings.nature;
    if !enabled || activity < 0.02 {
        for spot in &mut st.spots {
            if !spot.id.is_none() {
                audio.stop(spot.id, 4.0);
            }
            *spot = Spot::default();
        }
        return;
    }
    let now = time.real_elapsed_secs_f64();
    for spot in &st.spots {
        if !spot.id.is_none() {
            audio.set_param(spot.id, "activity", activity);
        }
    }
    if now < st.next_look {
        return;
    }
    st.next_look = now + LOOK_S;
    let water = still_water(&env, physics.as_deref(), listener);
    let mut chosen: Vec<DVec3> = Vec::new();
    // Keep the choruses that are still by water and near enough.
    for spot in &mut st.spots {
        if spot.id.is_none() {
            continue;
        }
        let keep = audio.is_playing(spot.id)
            && spot.at.distance(listener) < FARTHEST_M * 1.6
            && env
                .water(spot.at + DVec3::Y * 50.0)
                .is_some_and(|w| w.depth > 0.05 && w.velocity.length() < 0.35);
        if keep {
            chosen.push(spot.at);
        } else {
            audio.stop(spot.id, 4.0);
            *spot = Spot::default();
        }
    }
    let bed = recordings.get(FROG_BED).flatten();
    let fs = audio.sample_rate();
    for p in water {
        if chosen.len() >= MAX_CHORUSES {
            break;
        }
        if chosen.iter().any(|c| c.distance(p) < APART_M) {
            continue;
        }
        let Some(slot) = st.spots.iter_mut().find(|s| s.id.is_none()) else {
            break;
        };
        let seed = audio.next_seed();
        let synth = FrogChorus::new(fs, activity, seed);
        let sound: Box<dyn Sound> = match bed.as_ref().and_then(|rec| {
            let from = (seed % 991) as f32 / 991.0 * rec.secs * 0.8;
            rec.open(fs, from, Some(0.0))
                .map(|s| (HighPassed::new(s, fs, 180.0), rec.gain_for(0.03)))
        }) {
            Some((stream, gain)) => Box::new(
                Layered::new(synth, fs).with(
                    Layer::new(stream)
                        .gain(gain)
                        .follow("activity", |a| a.clamp(0.0, 1.0).sqrt()),
                ),
            ),
            None => Box::new(synth),
        };
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(p)
                .range(4.0, REACH_M)
                .reverb(0.35)
                .fade_in(4.0),
        );
        if id.is_none() {
            continue;
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(p),
            name: "frogs".into(),
            loudness: 0.5 * activity,
        });
        *slot = Spot { id, at: p };
        chosen.push(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        for c in out.chunks_mut(512) {
            s.fill(c);
        }
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn frogs_call_on_warm_spring_nights_not_by_cold_day_or_winter() {
        let night = -0.3;
        let noon = 0.8;
        let spring_night = frog_activity(night, 16.0, 0.0, false, 130.0);
        assert!(spring_night > 0.8, "{spring_night}");
        assert!(frog_activity(noon, 16.0, 0.0, false, 130.0) < spring_night * 0.25);
        assert!(frog_activity(night, 3.0, 0.0, false, 130.0) < 0.02);
        assert!(frog_activity(night, 16.0, 0.0, false, 340.0) < 0.02);
        // A shower brings them out (up to the cap), a cloudburst quiets them.
        let warm_evening = frog_activity(0.0, 12.0, 0.0, false, 130.0);
        assert!(frog_activity(0.0, 12.0, 1.5, false, 130.0) > warm_evening);
        assert!(frog_activity(0.0, 12.0, 25.0, false, 130.0) < warm_evening);
    }

    #[test]
    fn a_chorus_calls_in_bursts_and_more_frogs_call_when_eager() {
        let busy = render(&mut FrogChorus::new(FS, 1.0, 5), 30.0);
        let few = render(&mut FrogChorus::new(FS, 0.15, 5), 30.0);
        assert!(busy.iter().all(|v| v.is_finite()));
        assert!(busy.iter().fold(0.0f32, |m, v| m.max(v.abs())) < 0.95);
        assert!(rms(&busy) > rms(&few) * 1.3, "{} {}", rms(&busy), rms(&few));
        // Calls come and go: some quarter seconds are loud, some nearly silent.
        let blocks: Vec<f32> = busy.chunks((0.25 * FS) as usize).map(rms).collect();
        let max = blocks.iter().cloned().fold(0.0, f32::max);
        let min = blocks.iter().cloned().fold(f32::MAX, f32::min);
        assert!(max > min * 4.0, "{max} {min}");
    }
}
