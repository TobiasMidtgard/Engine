//! A town's firework show, heard. Brightsund's Town Hall puts one on with its Fireworks item
//! (`games/archipelago/src/effects.rs`): an entity named `fireworks` standing on the square
//! with the `isle.fireworks` particle effect, which burns [`SHOW_S`] and is gone when done.
//! The effect fires shells up from the square at about [`SHELLS_PER_S`] a second and bursts
//! four colours of stars over the roofs on a fixed beat (each colour every few seconds from
//! its own start, [`BURSTS`]). This plays the same show from the moment the entity appears:
//!
//! * **Each shell** leaving its tube: a hollow thump and the hiss of its spark tail climbing.
//! * **Each burst** on the effect's own beat, so the bangs come with the stars (late by the
//!   sound's flight from up there, as they should be): a sharp report, a boom rolling off
//!   the roofs, and the stars crackling as they burn out; gold and blue crackle longest.
//!
//! It stops when the show's entity is gone. Heard across the island ([`SHOW_M`]).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::dsp::{Biquad, Noise, decay_coef, soft_clip};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// The show's entity is named this.
pub const SHOW_NAME: &str = "fireworks";
/// How long the show burns, s (Brightsund's `effects::SHOW_S`).
pub const SHOW_S: f32 = 90.0;
/// Shells sent up a second (the effect's `shells` emitter rate).
pub const SHELLS_PER_S: f32 = 1.6;
/// How long a shell climbs on its tail, s (the `shells` lifetime).
const SHELL_CLIMB_S: (f32, f32) = (1.0, 1.3);
/// The star bursts: (colour, height m, first at s, every s), the effect's `stars` emitters.
pub const BURSTS: [(&str, f32, f32, f32); 4] = [
    ("gold", 40.0, 0.0, 2.3),
    ("red", 48.0, 0.3, 2.9),
    ("green", 34.0, 0.6, 3.4),
    ("blue", 54.0, 0.9, 3.8),
];
/// How long the stars burn, s (the `stars` lifetime).
const STARS_S: (f32, f32) = (1.6, 2.4);
/// Heard within this, m.
pub const SHOW_M: f32 = 1_500.0;
/// The bursts are heard from this high over the square, m (the middle of [`BURSTS`]).
pub const BURST_Y: f64 = 44.0;

/// Every burst of a show `secs` long: (when, which of [`BURSTS`]), in time order.
pub fn burst_times(secs: f32) -> Vec<(f32, usize)> {
    let mut out = Vec::new();
    for (k, &(_, _, first, every)) in BURSTS.iter().enumerate() {
        let cycles = (secs / every).max(1.0) as u32;
        for c in 0..cycles {
            let t = first + c as f32 * every;
            if t < secs {
                out.push((t, k));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// One thing sounding in the show.
enum Piece {
    /// A shell leaving the tube: thump, then the tail's hiss climbing for `climb` samples.
    Shell {
        t: u32,
        climb: u32,
        thump: f32,
        hz: f32,
        phase: f32,
        hiss: Biquad,
        low: Biquad,
        loud: f32,
    },
    /// A burst: report, boom, and the stars' crackle for `burn` samples.
    Burst {
        t: u32,
        burn: u32,
        report: Biquad,
        boom_hz: f32,
        phase: f32,
        crackle: f32,
        loud: f32,
        pops: Vec<(u32, f32, Biquad)>,
    },
}

/// The whole show: shells at random, bursts on the effect's beat.
pub struct ShowSound {
    fs: f32,
    rng: Noise,
    t: u32,
    end: u32,
    /// Next shell, samples.
    next_shell: u32,
    bursts: Vec<(u32, usize)>,
    next_burst: usize,
    pieces: Vec<Piece>,
    fade: f32,
    stopping: bool,
}

impl ShowSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let first = (rng.range(0.05, 0.4) * fs) as u32;
        Self {
            fs,
            rng,
            t: 0,
            end: ((SHOW_S + STARS_S.1 + 1.0) * fs) as u32,
            next_shell: first,
            bursts: burst_times(SHOW_S)
                .into_iter()
                .map(|(t, k)| ((t * fs) as u32, k))
                .collect(),
            next_burst: 0,
            pieces: Vec::new(),
            fade: 1.0,
            stopping: false,
        }
    }

    fn shell(&mut self) -> Piece {
        let fs = self.fs;
        let r = &mut self.rng;
        Piece::Shell {
            t: 0,
            climb: (r.range(SHELL_CLIMB_S.0, SHELL_CLIMB_S.1) * fs) as u32,
            thump: decay_coef(fs, 0.18),
            hz: r.range(70.0, 95.0),
            phase: 0.0,
            hiss: Biquad::bandpass(fs, r.range(2_400.0, 3_400.0), 1.2),
            low: Biquad::lowpass(fs, 500.0, 0.7),
            loud: r.range(0.7, 1.0),
        }
    }

    fn burst(&mut self, k: usize) -> Piece {
        let fs = self.fs;
        let r = &mut self.rng;
        // Gold and blue crackle long; red and green mostly bang.
        let crackle = match k {
            0 => 1.0,
            3 => 0.8,
            1 => 0.35,
            _ => 0.2,
        };
        let burn = (r.range(STARS_S.0, STARS_S.1) * fs) as u32;
        let n = (60.0 * crackle) as usize;
        let mut pops: Vec<(u32, f32, Biquad)> = (0..n)
            .map(|_| {
                // Most stars burn out late, a few early.
                let at = (r.range(0.35, 1.0).sqrt() * burn as f32) as u32;
                let hz = r.range(2_500.0, 6_500.0);
                (at, r.range(0.3, 1.0), Biquad::bandpass(fs, hz, 2.0))
            })
            .collect();
        pops.sort_by_key(|p| p.0);
        Piece::Burst {
            t: 0,
            burn,
            report: Biquad::lowpass(fs, r.range(2_200.0, 3_200.0), 0.7),
            boom_hz: r.range(42.0, 58.0),
            phase: 0.0,
            crackle,
            loud: r.range(0.8, 1.0) * if k == 3 { 1.1 } else { 1.0 },
            pops,
        }
    }
}

impl Sound for ShowSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let tau = std::f32::consts::TAU;
        let mut n = 0;
        for o in out.iter_mut() {
            if self.t >= self.end || self.fade <= 0.0 {
                break;
            }
            let showing = (self.t as f32) < SHOW_S * fs && !self.stopping;
            if showing && self.t >= self.next_shell {
                let p = self.shell();
                self.pieces.push(p);
                let wait = self.rng.exp_interval(SHELLS_PER_S).clamp(0.12, 2.5);
                self.next_shell = self.t + (wait * fs) as u32;
            }
            while showing
                && self.next_burst < self.bursts.len()
                && self.t >= self.bursts[self.next_burst].0
            {
                let k = self.bursts[self.next_burst].1;
                let p = self.burst(k);
                self.pieces.push(p);
                self.next_burst += 1;
            }
            let mut y = 0.0;
            for p in &mut self.pieces {
                match p {
                    Piece::Shell {
                        t,
                        climb,
                        thump,
                        hz,
                        phase,
                        hiss,
                        low,
                        loud,
                    } => {
                        let s = *t as f32 / fs;
                        // The thump out of the tube.
                        let env = thump.powf(*t as f32);
                        *phase += tau * *hz * (1.0 - 0.3 * s.min(0.2)) / fs;
                        let w = self.rng.white();
                        y += (phase.sin() * 0.5 + low.process(w) * 0.6) * env * *loud * 0.35;
                        // The tail's hiss, swelling then fading as it climbs away.
                        let c = s / (*climb as f32 / fs);
                        if c < 1.0 {
                            let e = (c * 6.0).min(1.0) * (1.0 - c).powf(1.5);
                            y += hiss.process(self.rng.white()) * e * *loud * 0.05;
                        }
                        *t += 1;
                    }
                    Piece::Burst {
                        t,
                        burn,
                        report,
                        boom_hz,
                        phase,
                        crackle,
                        loud,
                        pops,
                    } => {
                        let s = *t as f32 / fs;
                        // The report: a sharp crack of noise, fast down.
                        let crack = (-s / 0.03).exp() + 0.25 * (-s / 0.25).exp();
                        y += report.process(self.rng.white()) * crack * *loud * 0.9;
                        // The boom under it, rolling off the roofs.
                        *phase += tau * *boom_hz / fs;
                        let boom = (s / 0.01).min(1.0) * (-s / 0.45).exp();
                        y += phase.sin() * boom * *loud * 0.5;
                        // The stars crackling as they burn out: short bright pops.
                        let burning = (*t as f32 / *burn as f32).min(1.0);
                        if burning < 1.0 && self.rng.chance(*crackle * 900.0 * (1.0 - burning) / fs)
                        {
                            y += self.rng.white() * 0.12 * *crackle * *loud;
                        }
                        for (at, amp, bp) in pops.iter_mut() {
                            if *t >= *at && *t < *at + (0.004 * fs) as u32 {
                                let k = (*t - *at) as f32 / (0.004 * fs);
                                y += bp.process(self.rng.white()) * *amp * (1.0 - k) * 0.5 * *loud;
                            }
                        }
                        *t += 1;
                    }
                }
            }
            if self.t.is_multiple_of(4_096) {
                let fs = self.fs;
                self.pieces.retain(|p| match p {
                    Piece::Shell { t, climb, .. } => *t < climb + (0.3 * fs) as u32,
                    Piece::Burst { t, burn, .. } => (*t as f32) < (*burn as f32).max(1.5 * fs),
                });
            }
            if self.stopping {
                self.fade -= 1.0 / (3.0 * fs);
            }
            *o = soft_clip(y) * self.fade.max(0.0);
            self.t += 1;
            n += 1;
        }
        n
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "end" && value > 0.5 {
            self.stopping = true;
        }
    }
}

/// The shows being heard, by their entity.
#[derive(Resource, Default)]
pub struct Shows {
    playing: HashMap<Entity, VoiceId>,
}

impl Shows {
    /// How many shows are being heard.
    pub fn heard(&self) -> usize {
        self.playing.len()
    }
}

pub(crate) fn show_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    started: Query<(Entity, &Name, &GlobalTransform), Added<Name>>,
    alive: Query<(), With<Name>>,
    mut state: ResMut<Shows>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.happenings;
    state.playing.retain(|e, id| {
        let on = running && alive.contains(*e);
        if !on {
            audio.set_param(*id, "end", 1.0);
        }
        on && audio.is_playing(*id)
    });
    if !running {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    for (e, name, at) in &started {
        if name.as_str() != SHOW_NAME {
            continue;
        }
        let p = at.translation() + DVec3::Y * BURST_Y;
        if p.distance(ears) > f64::from(SHOW_M) {
            continue;
        }
        let seed = audio.next_seed();
        let id = audio.play(
            ShowSound::new(fs, seed),
            PlayOptions::at(p).range(40.0, SHOW_M).reverb(0.35),
        );
        if !id.is_none() {
            state.playing.insert(e, id);
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: "fireworks.show".into(),
                loudness: 1.0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bursts_keep_each_colours_beat_for_the_whole_show() {
        let all = burst_times(SHOW_S);
        for (k, &(_, _, first, every)) in BURSTS.iter().enumerate() {
            let mine: Vec<f32> = all.iter().filter(|b| b.1 == k).map(|b| b.0).collect();
            assert!((mine[0] - first).abs() < 1e-6);
            assert!(mine.windows(2).all(|w| (w[1] - w[0] - every).abs() < 1e-4));
            assert!(*mine.last().unwrap() < SHOW_S);
            assert_eq!(mine.len(), (SHOW_S / every) as usize);
        }
        assert!(all.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    #[test]
    fn a_show_bangs_and_ends_and_stops_when_told() {
        let fs = 48_000.0;
        let mut s = ShowSound::new(fs, 3);
        let mut buf = vec![0.0; (fs * 6.0) as usize];
        let n = s.fill(&mut buf);
        assert_eq!(n, buf.len());
        let peak = buf.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        let rms = (buf.iter().map(|x| x * x).sum::<f32>() / buf.len() as f32).sqrt();
        assert!(peak > 0.2 && peak <= 1.0 && rms > 0.01, "{peak} {rms}");
        s.set_param("end", 1.0);
        let mut tail = vec![0.0; (fs * 4.0) as usize];
        assert!(s.fill(&mut tail) < tail.len());
    }
}
