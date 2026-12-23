//! The kit's rope ferries (a raft punt that runs along a rope from landing to landing by
//! itself when somebody steps aboard or calls it). The punt is a body named `"Ferry punt"`;
//! nothing else says what it is doing, so it is followed by where it moves:
//!
//! * **Moored**: wavelets cluck and slap under its boards and now and then a timber creaks.
//! * **Setting off** (it starts to move): the rope comes up taut out of the water with a
//!   splash and a run of drips, and groans through the forks.
//! * **Under way**: water chuckles and rushes along the sides and under the bow, louder with
//!   speed; the wet rope runs through the two forks with a creak every metre or two and
//!   drips off ahead of the punt.
//! * **Coming in** (it comes to rest): its side knocks the landing's timbers, the boards creak
//!   under the jolt and the slackened rope drops back into the water.
//!
//! Recorded hull laps, rowlock and rope creaks, hull knocks and rope splashes where there are
//! takes (the rowing, quay, barge and climbing recordings), synthesis under them.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::belongings::{Bed, Held};
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// What the kit names a ferry's punt.
pub const PUNT_NAME: &str = "Ferry punt";
/// The kit's ferry pace, m/s (`kit::ferry::PACE`).
const PACE: f32 = 1.9;
/// Punts heard at once, and how far.
const MOST: usize = 2;
const REACH_M: f64 = 40.0;
/// The whole punt's level (as the rowing boats').
const GAIN: f32 = 3.0;
/// Recorded levels (RMS): the laps under the boards at rest and at the ferry's pace, a
/// creak of the rope in a fork, the side knocking a landing.
const LAP_REST: f32 = 0.004;
const LAP_PACE: f32 = 0.009;
const CREAK_RMS: f32 = 0.0045;
const KNOCK_RMS: f32 = 0.008;
/// Speeds it counts as under way and as at rest, m/s.
const MOVING: f32 = 0.12;
const RESTING: f32 = 0.03;

/// The punt's recordings, gathered when its voice starts.
#[derive(Clone, Default)]
pub struct PuntTakes {
    pub laps: Held,
    pub creaks: Held,
    pub knocks: Held,
    pub ropes: Held,
}

impl PuntTakes {
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool) -> Self {
        let creaks = Held::gather(recordings, wait, "oar_creak");
        Self {
            laps: Held::gather(recordings, wait, "hull_lap"),
            creaks: if creaks.is_empty() {
                Held::gather(recordings, wait, "rope")
            } else {
                creaks
            },
            knocks: Held::gather(recordings, wait, "hull_knock"),
            ropes: Held::gather(recordings, wait, "rope_handle"),
        }
    }
}

/// A ferry punt, moored or under way. Params: `speed` (m/s), `start` and `moor` (1 = it has
/// just set off, or come to rest), `end` (1 fades it out).
pub struct PuntSound {
    fs: f32,
    rng: Noise,
    takes: PuntTakes,
    laps: Bed,
    events: Vec<Foley>,
    scratch: Vec<f32>,
    bed: Vec<f32>,
    /// Water along the sides and under the bow, and the rope running through the forks.
    lap: Biquad,
    chuckle: Biquad,
    rush: Biquad,
    hiss: Biquad,
    speed: f32,
    way: f32,
    /// Rope run since the last creak, m; drips owed.
    run: f32,
    next_creak: f32,
    drips: f32,
    next_board: f32,
    rope_hz: f32,
    board_hz: f32,
    level: f32,
    ending: bool,
    gone: f32,
}

impl PuntSound {
    pub fn new(fs: f32, seed: u64, takes: PuntTakes) -> Self {
        let mut rng = Noise::new(seed | 1);
        // The laps are short slaps (about a second each): crossfaded quickly.
        let laps = Bed::new(fs, takes.laps.clone(), 0.3, seed ^ 0x5055_4e54);
        let rope_hz = rng.range(480.0, 700.0);
        let board_hz = rng.range(150.0, 220.0);
        let next_creak = rng.range(0.3, 0.6);
        let next_board = rng.range(2.0, 6.0);
        Self {
            fs,
            takes,
            laps,
            events: Vec::new(),
            scratch: Vec::new(),
            bed: Vec::new(),
            lap: Biquad::bandpass(fs, 420.0, 0.9),
            chuckle: Biquad::bandpass(fs, 1_300.0, 1.4),
            rush: Biquad::lowpass(fs, 700.0, 0.7),
            hiss: Biquad::bandpass(fs, 2_400.0, 1.2),
            speed: 0.0,
            way: 0.0,
            run: 0.0,
            next_creak,
            drips: 0.0,
            next_board,
            rope_hz,
            board_hz,
            level: 0.0,
            ending: false,
            gone: 0.0,
            rng,
        }
    }

    fn foley(&mut self) -> Foley {
        let seed = (self.rng.uniform() * 1e9) as u64;
        Foley::new(self.fs, Noise::new(seed | 1))
    }

    /// The rope through a fork: a recorded creak, or a stick-slip squeal through the timber.
    fn creak(&mut self, amp: f32) {
        let mut f = self.foley();
        let r = &mut self.rng;
        if !self.takes.creaks.play(&mut f, r, 0.0, CREAK_RMS * amp, 0.7) {
            f.squeal(
                0.0,
                r.range(10.0, 24.0) as u32,
                r.range(60.0, 95.0),
                0.1 * amp,
                modes(
                    self.fs,
                    self.rope_hz * r.range(0.93, 1.07),
                    &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5), (3.9, 0.02, 0.25)],
                ),
            );
        }
        f.last(0.8);
        self.events.push(f);
    }

    /// A drop falling off the rope ahead.
    fn drip(&mut self) {
        let mut f = self.foley();
        let r = &mut self.rng;
        let hz = r.range(900.0, 2_400.0);
        f.strike(
            0.0,
            0.0006,
            r.range(0.04, 0.12),
            modes(self.fs, hz, &[(1.0, 0.03, 1.0)]),
        );
        f.last(0.15);
        self.events.push(f);
    }

    /// A timber of the punt giving under the water's push.
    fn board(&mut self, amp: f32) {
        let mut f = self.foley();
        let r = &mut self.rng;
        f.squeal(
            0.0,
            r.range(6.0, 14.0) as u32,
            r.range(35.0, 60.0),
            0.08 * amp,
            modes(
                self.fs,
                self.board_hz * r.range(1.6, 2.4),
                &[(1.0, 0.06, 1.0), (2.6, 0.03, 0.4)],
            ),
        );
        f.last(0.6);
        self.events.push(f);
    }

    /// Setting off: the rope lifts taut out of the water, groans through the forks.
    fn start(&mut self) {
        let mut f = self.foley();
        let fs = self.fs;
        let r = &mut self.rng;
        if !self.takes.ropes.play(&mut f, r, 0.0, 0.008, 0.6) {
            let s = f.burst(0.0, 0.25, Biquad::bandpass(fs, 900.0, 0.8), 0.07, 0.08);
            s.grains = 0.25;
        }
        let s = f.burst(0.05, 0.5, Biquad::bandpass(fs, 1_500.0, 0.7), 0.05, 0.1);
        s.grains = 0.6;
        f.squeal(
            0.15,
            r.range(24.0, 40.0) as u32,
            r.range(45.0, 70.0),
            0.06,
            modes(
                fs,
                self.rope_hz * 0.7,
                &[(1.0, 0.06, 1.0), (2.2, 0.04, 0.5), (3.7, 0.02, 0.2)],
            ),
        );
        for _ in 0..8 {
            let at = r.range(0.2, 1.4);
            f.strike(
                at,
                0.0006,
                r.range(0.05, 0.14),
                modes(fs, r.range(900.0, 2_200.0), &[(1.0, 0.03, 1.0)]),
            );
        }
        f.last(1.5);
        self.events.push(f);
    }

    /// Coming in: the side knocks the landing, the boards creak, the slack rope drops in.
    fn moor(&mut self) {
        let mut f = self.foley();
        let fs = self.fs;
        let r = &mut self.rng;
        if !self.takes.knocks.play(&mut f, r, 0.0, KNOCK_RMS, 0.6) {
            f.strike(
                0.0,
                0.004,
                0.15,
                modes(
                    fs,
                    self.board_hz * 0.6,
                    &[(1.0, 0.09, 1.0), (2.4, 0.05, 0.5), (4.1, 0.02, 0.2)],
                ),
            );
        }
        f.squeal(
            0.12,
            r.range(8.0, 16.0) as u32,
            r.range(35.0, 55.0),
            0.05,
            modes(fs, self.board_hz * 2.0, &[(1.0, 0.06, 1.0)]),
        );
        let b = f.burst(0.5, 0.35, Biquad::bandpass(fs, 650.0, 0.7), 0.06, 0.15);
        b.grains = 0.15;
        f.last(1.2);
        self.events.push(f);
    }
}

impl Sound for PuntSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len();
        let dt = 1.0 / self.fs;
        let secs = n as f32 * dt;
        let pace = (self.speed / PACE).clamp(0.0, 1.5);
        // The rope through the forks: a creak every metre or two it runs.
        if !self.ending {
            self.run += self.speed * secs;
            if self.speed > MOVING && self.run >= self.next_creak {
                self.run = 0.0;
                self.next_creak = self.rng.range(1.2, 2.8);
                self.creak(0.6 + 0.5 * pace.min(1.0));
            }
            self.drips += 9.0 * pace * secs;
            while self.drips >= 1.0 {
                self.drips -= 1.0;
                if self.rng.chance(0.8) {
                    self.drip();
                }
            }
            self.next_board -= secs;
            if self.next_board <= 0.0 {
                self.next_board = self.rng.range(2.5, 7.0) / (1.0 + 2.0 * pace);
                let amp = 0.5 + 0.5 * self.rng.uniform();
                self.board(amp);
            }
        }
        out.fill(0.0);
        self.scratch.resize(n, 0.0);
        for e in &mut self.events {
            let m = e.fill(&mut self.scratch);
            for (o, v) in out.iter_mut().zip(&self.scratch[..m]) {
                *o += v;
            }
        }
        self.events.retain(|e| e.t < e.len);
        self.bed.resize(n, 0.0);
        self.bed.fill(0.0);
        let lap = LAP_REST + (LAP_PACE - LAP_REST) * pace.min(1.0);
        self.laps.fill(&mut self.bed, lap);
        let recorded = !self.laps.is_empty();
        for (o, b) in out.iter_mut().zip(&self.bed) {
            self.way += (pace - self.way) * dt / 0.8;
            let target = if self.ending { 0.0 } else { 1.0 };
            self.level += (target - self.level) * dt / 0.4;
            let w = self.rng.white();
            let way = self.way.min(1.2);
            // Clucks at rest, a chuckle and a rush under way; the rope hissing through.
            let still = if recorded { 0.3 } else { 1.0 };
            let water = self.lap.process(w) * (0.012 * still + 0.016 * way)
                + self.chuckle.process(w) * 0.013 * way
                + self.rush.process(w) * 0.016 * way * way
                + self.hiss.process(w) * 0.005 * way;
            *o = (*o + b + water) * self.level * GAIN;
        }
        if self.ending {
            self.gone += secs;
            if self.gone > 1.5 {
                return 0;
            }
        }
        n
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "speed" => self.speed = value.abs(),
            "start" if value > 0.5 => self.start(),
            "moor" if value > 0.5 => self.moor(),
            "end" if value > 0.5 => self.ending = true,
            _ => {}
        }
    }
}

/// One punt followed.
struct Punt {
    at: DVec3,
    speed: f32,
    moving: bool,
    voice: VoiceId,
}

/// The punts known and their voices.
#[derive(Default)]
pub(crate) struct Punts {
    known: HashMap<Entity, Punt>,
    /// The recordings, once any have loaded; frames until they are looked for again.
    takes: Option<PuntTakes>,
    look_in: u32,
}

/// Punts near the listener are heard, following them (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn punt_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    named: Query<(Entity, &Name), Added<Name>>,
    bodies: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<Punts>,
) {
    let st = &mut *state;
    for (e, name) in &named {
        if name.as_str() == PUNT_NAME {
            st.known.entry(e).or_insert(Punt {
                at: DVec3::ZERO,
                speed: 0.0,
                moving: false,
                voice: VoiceId::NONE,
            });
        }
    }
    let dt = time.delta_secs();
    let enabled = audio.is_running() && settings.ferries;
    let ears = audio.listener_position();
    // Where each is and how fast it goes.
    let mut near: Vec<(Entity, f64)> = Vec::new();
    st.known.retain(|&e, p| {
        let Ok(t) = bodies.get(e) else {
            if !p.voice.is_none() {
                audio.set_param(p.voice, "end", 1.0);
            }
            return false;
        };
        let at = t.translation();
        if p.at != DVec3::ZERO && dt > 0.0 {
            let v = (at.distance(p.at) / f64::from(dt)) as f32;
            // A jump (the world shifted, or it was put somewhere) is not speed.
            let v = if v > 8.0 { p.speed } else { v };
            p.speed += (v - p.speed) * (dt / 0.15).min(1.0);
        }
        p.at = at;
        let d = at.distance(ears);
        if enabled && d < REACH_M {
            near.push((e, d));
        }
        true
    });
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    near.truncate(MOST);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // Punts that started before the recordings loaded hand over to recorded ones once they
    // have.
    if st.takes.is_none() {
        st.look_in = st.look_in.saturating_sub(1);
        if st.look_in == 0 {
            st.look_in = 30;
            let t = PuntTakes::gather(&mut recordings, wait);
            if !t.laps.is_empty() {
                st.takes = Some(t);
                for p in st.known.values_mut() {
                    if !p.voice.is_none() {
                        audio.stop(p.voice, 1.0);
                        p.voice = VoiceId::NONE;
                    }
                }
            }
        }
    }
    let takes = st.takes.clone().unwrap_or_default();
    for (&e, p) in st.known.iter_mut() {
        let heard = near.iter().any(|n| n.0 == e);
        if !heard {
            if !p.voice.is_none() {
                audio.set_param(p.voice, "end", 1.0);
                p.voice = VoiceId::NONE;
            }
            p.moving = p.speed > MOVING;
            continue;
        }
        if p.voice.is_none() || !audio.is_playing(p.voice) {
            let t = takes.clone();
            p.voice = audio.play_boxed(
                Box::new(PuntSound::new(fs, e.to_bits(), t)),
                PlayOptions::at(p.at)
                    .follow(e)
                    .range(2.0, REACH_M as f32)
                    .reverb(0.12)
                    .fade_in(1.0),
            );
            p.moving = p.speed > MOVING;
            if !p.voice.is_none() {
                cues.write(AudioCue {
                    voice: p.voice,
                    position: Some(p.at),
                    name: "ferry.punt".into(),
                    loudness: 0.15,
                });
            }
        }
        audio.set_param(p.voice, "speed", p.speed);
        if !p.moving && p.speed > MOVING {
            p.moving = true;
            audio.set_param(p.voice, "start", 1.0);
        } else if p.moving && p.speed < RESTING {
            p.moving = false;
            audio.set_param(p.voice, "moor", 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn a_punt_under_way_is_louder_than_moored_and_ends_when_told() {
        let fs = 48_000.0;
        let mut s = PuntSound::new(fs, 7, PuntTakes::default());
        let mut buf = vec![0.0; 480];
        let mut run = |s: &mut PuntSound, secs: f32| {
            let mut all = Vec::new();
            for _ in 0..(secs * fs / 480.0) as usize {
                assert_eq!(s.fill(&mut buf), 480);
                all.extend_from_slice(&buf);
            }
            all
        };
        let moored = run(&mut s, 3.0);
        s.set_param("start", 1.0);
        s.set_param("speed", PACE);
        let going = run(&mut s, 6.0);
        s.set_param("speed", 0.0);
        s.set_param("moor", 1.0);
        let landed = run(&mut s, 1.0);
        let (a, b) = (rms(&moored[fs as usize..]), rms(&going[3 * fs as usize..]));
        assert!(a > 1e-4 && b > 2.0 * a, "moored {a}, under way {b}");
        let peak = landed.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let knock = rms(&landed[..fs as usize / 2]);
        assert!(
            peak < 1.0 && knock > 1e-3,
            "landing peak {peak}, rms {knock}"
        );
        s.set_param("end", 1.0);
        assert!((0..400).any(|_| s.fill(&mut buf) == 0));
    }
}
