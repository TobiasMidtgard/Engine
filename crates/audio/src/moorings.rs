//! Decks over water: jetties, piers, pontoons, rafts and boats made fast. Where planks lie
//! on or just over the water near the listener, small waves run in under them and slap the
//! timbers with a hollow knock, slosh about in the dark under the boards and drip off the
//! beams, and the lashings and mooring lines creak and the timbers groan as the water lifts
//! them ([`MooringSound`]). On a deck, the water is under your feet.
//!
//! Nothing has to be marked: the decks are found by casting rays down onto the water around
//! the listener ([`PhysicsQueries`]): a cell where something solid lies from just under the
//! water's surface to [`DECK_MAX_M`] over it is a deck, and a deck cell beside open water is
//! an edge, where the waves come in. The nearest edges are heard where they are; a recording
//! of water sloshing under a wharf plays under each, starting somewhere else in it.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{PhysicsQueries, QueryFilter};
use engine_world::{Env, WorldShift};

use crate::dsp::{Biquad, Bubble, Noise, OnePole, Resonator, decay_coef};
use crate::layers::{HighPassed, Layer, Layered};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A recording of small waves sloshing under a wharf, under each edge's synthesis.
pub const UNDER_WHARF: &str =
    "fetched/audio/ambience/water/travesia_sonora_hollow_wharf_332268.ogg";
/// A recording of a floating pier grinding and squeaking on the swell, now and then.
pub const PIER_CREAKS: &str = "fetched/audio/ambience/moorings/amabok_floating_pier_41307.ogg";

/// Highest a deck lies over the water to count (a jetty, a raft, a boat's side), m.
pub const DECK_MAX_M: f64 = 2.5;
/// Cells of the search grid, m.
const CELL_M: f64 = 3.0;
/// Cells out from the listener the grid reaches (25 by 25 cells, 72 m across).
const REACH_CELLS: i32 = 12;
/// Rays cast a frame (the whole grid is renewed every couple of seconds).
const RAYS_PER_FRAME: usize = 48;
/// Seconds between choosing which edges are heard.
const SCAN_S: f64 = 1.0;
/// Most edges heard at once, and how far apart they must be.
const MAX_EDGES: usize = 3;
const EDGE_APART_M: f64 = 9.0;
/// How far an edge is heard, m.
const EDGE_REACH_M: f32 = 32.0;

/// Level of the synthesis.
const GAIN: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Unknown,
    /// Dry land, or no water at all.
    Land,
    Open,
    Deck,
}

/// Lapping and creaking under a deck. Mono. Params `"waves"` (0 calm .. 1 choppy) and
/// `"under"` (0 at an edge .. 1 heard through the boards underfoot: duller, closer).
pub struct MooringSound {
    fs: f32,
    rng: Noise,
    waves: f32,
    under: f32,
    next_wave: u32,
    next_creak: u32,
    next_drip: u32,
    /// A wave in under the boards: its slap, the knock it rings out of the timbers, and the
    /// slosh after.
    slap: f32,
    slap_decay: f32,
    slap_band: Biquad,
    cavity: [Resonator; 2],
    knock: [Resonator; 2],
    slosh: f32,
    slosh_decay: f32,
    slosh_band: Biquad,
    gurgle: OnePole,
    drips: Vec<Bubble>,
    creak: Option<Creak>,
    dull: Biquad,
    t: u32,
}

/// A mooring line or a lashing creaking (stick-slip pulses gliding in rate through the
/// rope's and the post's modes), or a timber groaning (slower pulses, lower modes).
struct Creak {
    t: u32,
    len: u32,
    phase: f32,
    rate: (f32, f32),
    modes: [Resonator; 3],
    amp: f32,
}

impl MooringSound {
    pub fn new(fs: f32, waves: f32, under: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x3007_1265);
        // Each deck's own hollow: the air under it and its timbers.
        let cavity_hz = rng.range(110.0, 220.0);
        let knock_hz = rng.range(320.0, 620.0);
        let mut me = Self {
            fs,
            waves: waves.clamp(0.0, 1.0),
            under: under.clamp(0.0, 1.0),
            next_wave: (rng.range(0.2, 1.5) * fs) as u32,
            next_creak: (rng.range(2.0, 9.0) * fs) as u32,
            next_drip: (rng.range(0.5, 3.0) * fs) as u32,
            slap: 0.0,
            slap_decay: decay_coef(fs, 0.03),
            slap_band: Biquad::bandpass(fs, 450.0, 0.8),
            cavity: [
                Resonator::new(fs, cavity_hz, 0.12),
                Resonator::new(fs, cavity_hz * rng.range(1.9, 2.4), 0.08),
            ],
            knock: [
                Resonator::new(fs, knock_hz, 0.05),
                Resonator::new(fs, knock_hz * rng.range(2.2, 2.9), 0.03),
            ],
            slosh: 0.0,
            slosh_decay: decay_coef(fs, 0.5),
            slosh_band: Biquad::bandpass(fs, 900.0, 0.6),
            gurgle: OnePole::new(fs, 0.04),
            drips: Vec::new(),
            creak: None,
            dull: Biquad::lowpass(fs, 20_000.0, 0.7),
            t: 0,
            rng,
        };
        me.set_under(under);
        me
    }

    fn set_under(&mut self, under: f32) {
        self.under = under.clamp(0.0, 1.0);
        // Through the boards the slaps lose their top.
        let hz = 12_000.0 * (1.0 - self.under) + 600.0 * self.under;
        self.dull = Biquad::lowpass(self.fs, hz, 0.7);
    }

    /// Seconds to the next wave in under the deck: every few seconds on a calm day, about
    /// one a second when it is choppy.
    fn wave_gap(&mut self) -> u32 {
        let mean = 3.2 - 2.2 * self.waves;
        ((mean * self.rng.range(0.4, 1.6)).max(0.25) * self.fs) as u32
    }

    fn start_creak(&mut self) {
        let fs = self.fs;
        let r = &mut self.rng;
        // Two in three are ropes and lashings; the rest a timber's groan.
        let rope = r.chance(0.66);
        let (base, rate, secs) = if rope {
            (
                r.range(500.0, 1_100.0),
                r.range(35.0, 90.0),
                r.range(0.4, 1.3),
            )
        } else {
            (
                r.range(140.0, 300.0),
                r.range(12.0, 28.0),
                r.range(0.7, 2.0),
            )
        };
        let modes = [
            Resonator::new(fs, base, 0.05),
            Resonator::new(fs, base * r.range(1.6, 2.1), 0.04),
            Resonator::new(fs, base * r.range(2.7, 3.5), 0.03),
        ];
        self.creak = Some(Creak {
            t: 0,
            len: (secs * fs) as u32,
            phase: 0.0,
            rate: (rate, rate * r.range(0.6, 1.8)),
            modes,
            amp: r.range(0.5, 1.0) * if rope { 0.10 } else { 0.16 },
        });
    }
}

impl Sound for MooringSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        for o in out.iter_mut() {
            self.t = self.t.wrapping_add(1);
            // A wave arrives.
            if self.next_wave == 0 {
                self.next_wave = self.wave_gap();
                let size = (0.35 + 0.65 * self.waves) * self.rng.range(0.4, 1.0);
                self.slap = size;
                self.slap_decay = decay_coef(fs, self.rng.range(0.015, 0.045));
                self.slap_band = Biquad::bandpass(fs, self.rng.range(700.0, 1_800.0), 0.6);
                self.slosh = self.slosh.max(size * self.rng.range(0.5, 1.0));
                self.slosh_decay = decay_coef(fs, self.rng.range(0.3, 0.9));
                self.slosh_band = Biquad::bandpass(fs, self.rng.range(600.0, 1_500.0), 0.6);
                // A drip or two off the beams after a big one.
                if size > 0.5 && self.drips.len() < 8 {
                    self.next_drip = self.next_drip.min((self.rng.range(0.2, 0.6) * fs) as u32);
                }
            } else {
                self.next_wave -= 1;
            }
            if self.next_creak == 0 {
                // The lines work harder in a chop.
                let mean = 9.0 - 6.0 * self.waves;
                self.next_creak = (mean * self.rng.range(0.5, 1.8) * fs) as u32;
                if self.creak.is_none() {
                    self.start_creak();
                }
            } else {
                self.next_creak -= 1;
            }
            if self.next_drip == 0 {
                self.next_drip = (self.rng.range(1.5, 6.0) * fs) as u32;
                if self.drips.len() < 8 {
                    let radius = self.rng.range(0.0015, 0.004);
                    let amp = self.rng.range(0.05, 0.15);
                    self.drips
                        .push(Bubble::new(fs, radius, amp, self.rng.range(0.4, 1.2), 0.0));
                }
            } else {
                self.next_drip -= 1;
            }

            let n = self.rng.white();
            let mut y = 0.0;
            // Slap: water hitting a beam, ringing the hollow under the deck and knocking the
            // timbers.
            if self.slap > 1e-4 {
                let s = self.slap_band.process(n) * self.slap;
                y += s * 1.2;
                let x = s * 0.6;
                y += (self.cavity[0].process(x) + 0.5 * self.cavity[1].process(x)) * 0.2;
                y += (self.knock[0].process(x) + 0.4 * self.knock[1].process(x)) * 0.25;
                self.slap *= self.slap_decay;
            } else {
                y += (self.cavity[0].process(0.0) + 0.5 * self.cavity[1].process(0.0)) * 0.2;
                y += (self.knock[0].process(0.0) + 0.4 * self.knock[1].process(0.0)) * 0.25;
            }
            // Slosh: the water running back out, gurgling.
            if self.slosh > 1e-4 {
                let g = 0.4 + 6.0 * self.gurgle.process(self.rng.white()).abs();
                y += self.slosh_band.process(self.rng.white()) * self.slosh * g * 0.5;
                self.slosh *= self.slosh_decay;
            }
            for d in &mut self.drips {
                y += d.process();
            }
            if let Some(c) = &mut self.creak {
                let p = c.t as f32 / c.len as f32;
                let rate = c.rate.0 + (c.rate.1 - c.rate.0) * p;
                c.phase += rate / fs;
                let pulse = if c.phase >= 1.0 {
                    c.phase -= 1.0;
                    1.0
                } else {
                    0.0
                };
                // Swells and fades.
                let env = (std::f32::consts::PI * p).sin().powf(0.7);
                let x = pulse * env * c.amp;
                y += c.modes[0].process(x)
                    + 0.6 * c.modes[1].process(x)
                    + 0.3 * c.modes[2].process(x);
                c.t += 1;
                if c.t >= c.len {
                    self.creak = None;
                }
            }
            *o = (self.dull.process(y) * GAIN * (1.0 + 0.3 * self.under)).tanh();
        }
        self.drips.retain(|d| !d.done());
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "waves" => self.waves = value.clamp(0.0, 1.0),
            "under" if (value - self.under).abs() > 0.05 => self.set_under(value),
            _ => {}
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Slot {
    id: VoiceId,
    at: DVec3,
}

/// The grid of cells around the listener and the voices at the edges.
pub(crate) struct Moorings {
    origin: (i64, i64),
    cells: Vec<(Cell, f64)>,
    next_cell: usize,
    next_scan: f64,
    edges: [Slot; MAX_EDGES],
    under: Slot,
}

impl Default for Moorings {
    fn default() -> Self {
        let side = (2 * REACH_CELLS + 1) as usize;
        Self {
            origin: (i64::MIN, i64::MIN),
            cells: vec![(Cell::Unknown, 0.0); side * side],
            next_cell: 0,
            next_scan: 0.0,
            edges: Default::default(),
            under: Slot::default(),
        }
    }
}

impl Moorings {
    fn side() -> i32 {
        2 * REACH_CELLS + 1
    }

    fn world(&self, i: i32, j: i32) -> DVec3 {
        DVec3::new(
            (self.origin.0 + (i - REACH_CELLS) as i64) as f64 * CELL_M,
            0.0,
            (self.origin.1 + (j - REACH_CELLS) as i64) as f64 * CELL_M,
        )
    }

    fn get(&self, i: i32, j: i32) -> Option<(Cell, f64)> {
        let s = Self::side();
        (i >= 0 && j >= 0 && i < s && j < s).then(|| self.cells[(j * s + i) as usize])
    }
}

/// What lies at `p` (x, z): open water, a deck over water (and the deck's height), or land.
fn classify(physics: &PhysicsQueries, env: &Env, p: DVec3) -> (Cell, f64) {
    let Some(w) = env.water(DVec3::new(p.x, p.y + 50.0, p.z)) else {
        return (Cell::Land, 0.0);
    };
    if w.depth < 0.3 {
        return (Cell::Land, 0.0);
    }
    let top = w.surface_height + DECK_MAX_M;
    let from = DVec3::new(p.x, top + 0.5, p.z);
    match physics.raycast(
        from,
        -Vec3::Y,
        (DECK_MAX_M + 0.9) as f32,
        &QueryFilter::default(),
    ) {
        Some(h) if h.point.y >= w.surface_height - 0.3 => (Cell::Deck, h.point.y),
        _ => (Cell::Open, w.surface_height),
    }
}

/// Find the decks over water around the listener and play their water and their creaks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mooring_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    physics: Option<Res<PhysicsQueries>>,
    time: Res<Time>,
    mut recordings: ResMut<Recordings>,
    mut shifts: MessageReader<WorldShift>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<Moorings>,
) {
    let st = &mut *state;
    let mut shifted = false;
    for s in shifts.read() {
        shifted = true;
        for slot in st.edges.iter_mut().chain(std::iter::once(&mut st.under)) {
            slot.at = s.point(slot.at);
        }
    }
    let enabled = audio.is_running() && settings.water && settings.moorings;
    let Some(physics) = physics.filter(|_| enabled) else {
        for slot in st.edges.iter_mut().chain(std::iter::once(&mut st.under)) {
            if !slot.id.is_none() {
                audio.stop(slot.id, 1.5);
            }
            *slot = Slot::default();
        }
        return;
    };
    let listener = audio.listener_position();
    let origin = (
        (listener.x / CELL_M).round() as i64,
        (listener.z / CELL_M).round() as i64,
    );
    if shifted || origin != st.origin {
        // Keep what is still in the grid after the move.
        let side = Moorings::side();
        let (dx, dz) = (
            origin.0.wrapping_sub(st.origin.0),
            origin.1.wrapping_sub(st.origin.1),
        );
        let old = std::mem::take(&mut st.cells);
        st.cells = vec![(Cell::Unknown, 0.0); (side * side) as usize];
        let fresh = st.origin == (i64::MIN, i64::MIN);
        if !shifted && !fresh && dx.unsigned_abs() < side as u64 && dz.unsigned_abs() < side as u64
        {
            for j in 0..side {
                for i in 0..side {
                    let (oi, oj) = (i as i64 + dx, j as i64 + dz);
                    if oi >= 0 && oj >= 0 && oi < side as i64 && oj < side as i64 {
                        st.cells[(j * side + i) as usize] =
                            old[(oj as i32 * side + oi as i32) as usize];
                    }
                }
            }
        }
        st.origin = origin;
    }
    // Renew a few cells a frame, going round the grid.
    let side = Moorings::side();
    let total = (side * side) as usize;
    let mut cast = 0;
    for k in 0..total {
        if cast >= RAYS_PER_FRAME {
            break;
        }
        let idx = (st.next_cell + k) % total;
        let (i, j) = ((idx as i32) % side, (idx as i32) / side);
        let p = st.world(i, j);
        st.cells[idx] = classify(&physics, &env, DVec3::new(p.x, listener.y, p.z));
        cast += 1;
    }
    st.next_cell = (st.next_cell + cast) % total;

    let now = time.real_elapsed_secs_f64();
    if now < st.next_scan {
        return;
    }
    st.next_scan = now + SCAN_S;
    // Edges: deck cells with open water beside them.
    let mut edges: Vec<DVec3> = Vec::new();
    for j in 0..side {
        for i in 0..side {
            let Some((Cell::Deck, h)) = st.get(i, j) else {
                continue;
            };
            let open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .find_map(|(di, dj)| match st.get(i + di, j + dj) {
                    Some((Cell::Open, w)) => Some((st.world(i + di, j + dj), w)),
                    _ => None,
                });
            if let Some((q, w)) = open {
                let p = st.world(i, j);
                // At the edge, between the deck and the water, at the waterline.
                edges.push(DVec3::new((p.x + q.x) * 0.5, w.min(h), (p.z + q.z) * 0.5));
            }
        }
    }
    edges.sort_by(|a, b| a.distance(listener).total_cmp(&b.distance(listener)));
    let mut chosen: Vec<DVec3> = Vec::new();
    for e in edges {
        if e.distance(listener) > EDGE_REACH_M as f64 {
            break;
        }
        if chosen.iter().all(|c| c.distance(e) > EDGE_APART_M) {
            chosen.push(e);
            if chosen.len() == MAX_EDGES {
                break;
            }
        }
    }
    let wind = env.wind(listener).length();
    let waves = (0.15 + wind / 12.0).clamp(0.0, 1.0);
    // Standing on a deck over water: the water is underfoot.
    let below = classify(&physics, &env, listener);
    let on_deck = below.0 == Cell::Deck && listener.y - below.1 < 2.5;

    let bed = recordings.get(UNDER_WHARF).flatten();
    let grind = recordings.get(PIER_CREAKS).flatten();
    let fs = audio.sample_rate();
    let mut start = |audio: &mut Audio, at: DVec3, under: f32| -> VoiceId {
        let seed = audio.next_seed();
        let synth = MooringSound::new(fs, waves, under, seed);
        let mut layered = Layered::new(synth, fs);
        if let Some((stream, gain)) = bed.as_ref().and_then(|rec| {
            let from = (seed % 997) as f32 / 997.0 * rec.secs * 0.85;
            rec.open(fs, from, Some(0.0))
                .map(|s| (s, rec.gain_for(0.05 * (0.5 + waves))))
        }) {
            layered = layered.with(Layer::new(stream).gain(gain));
        }
        // On a deck the rafts and pontoons lashed together grind against each other as the
        // water lifts them, harder in a chop.
        if under > 0.5
            && let Some((stream, gain)) = grind.as_ref().and_then(|rec| {
                let from = (seed % 983) as f32 / 983.0 * rec.secs * 0.8;
                rec.open(fs, from, Some(0.0))
                    .map(|s| (HighPassed::new(s, fs, 120.0), rec.gain_for(0.012)))
            })
        {
            layered = layered.with(
                Layer::new(stream)
                    .gain(gain)
                    .follow("waves", |w| 0.3 + 0.9 * w.clamp(0.0, 1.0)),
            );
        }
        let sound: Box<dyn Sound> = Box::new(layered);
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(at)
                .range(1.5, EDGE_REACH_M)
                .reverb(0.25)
                .fade_in(2.0),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "moorings".into(),
                loudness: 0.4,
            });
        }
        id
    };
    // Keep edges that are still chosen (or close to one), start the new ones.
    for slot in &mut st.edges {
        if slot.id.is_none() {
            continue;
        }
        let keep = audio.is_playing(slot.id)
            && chosen
                .iter()
                .any(|c| c.distance(slot.at) < EDGE_APART_M * 0.5);
        if keep {
            audio.set_param(slot.id, "waves", waves);
        } else {
            audio.stop(slot.id, 2.0);
            *slot = Slot::default();
        }
    }
    for c in chosen {
        if st
            .edges
            .iter()
            .any(|s| !s.id.is_none() && s.at.distance(c) < EDGE_APART_M * 0.5)
        {
            continue;
        }
        if let Some(slot) = st.edges.iter_mut().find(|s| s.id.is_none()) {
            let id = start(&mut audio, c, 0.0);
            *slot = Slot { id, at: c };
        }
    }
    let underfoot = DVec3::new(listener.x, below.1 - 0.4, listener.z);
    if on_deck {
        if st.under.id.is_none() || !audio.is_playing(st.under.id) {
            let id = start(&mut audio, underfoot, 1.0);
            st.under = Slot { id, at: underfoot };
        } else {
            audio.set_position(st.under.id, underfoot, Vec3::ZERO);
            audio.set_param(st.under.id, "waves", waves);
            st.under.at = underfoot;
        }
    } else if !st.under.id.is_none() {
        audio.stop(st.under.id, 1.5);
        st.under = Slot::default();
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
    fn waves_slap_under_the_deck_more_often_in_a_chop() {
        let count = |waves: f32| {
            let x = render(&mut MooringSound::new(FS, waves, 0.0, 4), 30.0);
            assert!(x.iter().all(|v| v.is_finite()));
            assert!(x.iter().fold(0.0f32, |m, v| m.max(v.abs())) < 1.0);
            let h = (0.02 * FS) as usize;
            let env: Vec<f32> = x.chunks(h).map(rms).collect();
            let mut n = 0;
            let mut last = 0;
            for i in 1..env.len() {
                if env[i] > env[i - 1] * 2.0 && env[i] > 0.01 && i - last > 10 {
                    n += 1;
                    last = i;
                }
            }
            (n, rms(&x))
        };
        let (calm, calm_rms) = count(0.1);
        let (chop, chop_rms) = count(0.9);
        assert!(calm >= 5, "calm {calm}");
        // (Drips and creaks count too.)
        assert!(chop as f32 > calm as f32 * 1.5, "calm {calm} chop {chop}");
        assert!(chop_rms > calm_rms);
    }

    #[test]
    fn under_the_boards_it_is_duller() {
        let bright = |x: &[f32]| {
            let e: f32 = x.iter().map(|v| v * v).sum();
            let d: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
            (d / e.max(1e-12)).sqrt()
        };
        let edge = render(&mut MooringSound::new(FS, 0.5, 0.0, 9), 20.0);
        let under = render(&mut MooringSound::new(FS, 0.5, 1.0, 9), 20.0);
        assert!(bright(&under) < bright(&edge) * 0.7);
    }
}
