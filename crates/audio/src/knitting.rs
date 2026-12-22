//! Bones that knit (the magic module's necromancers, `crates/magic/src/undead.rs`): a raised
//! skeleton that falls while its raiser lives lies as a pile of bones (an entity named
//! "Bone pile" with a grave light), and after [`KNIT_AFTER`] s a thread from the raiser's
//! hand draws the bones together and it climbs up again over [`KNIT_SECS`].
//!
//! * **Lying**: now and then a bone ticks against another, and a low breath of the grave
//!   hangs over the pile.
//! * **Knitting**: the bones rattle and scrape together, faster and faster, under a rising
//!   whine as the thread takes them (real rattles where there are takes, `minions.rs`'s
//!   `bone_rattle`).
//! * **Standing**: the last bones clack into place and its feet come down.
//!
//! A pile scattered before it stands (a spell in the bones, daylight) goes quiet at once: the
//! scattering's own burst is the spell's (`spells.rs`).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::belongings::{Held, Rec};
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// The magic module's knitting times (`undead.rs` `KNIT_AFTER`, `KNIT_SECS`), s.
pub const KNIT_AFTER: f32 = 5.0;
pub const KNIT_SECS: f32 = 2.0;
/// What a pile is named.
pub const PILE_NAME: &str = "Bone pile";
/// Piles heard within this, m.
const REACH_M: f32 = 40.0;
/// How loud a recorded rattle plays while knitting (RMS).
const RATTLE_RMS: f32 = 0.045;

/// A pile of bones lying and knitting. Params: `knit` (0 lying to 1 stood up), `end` (1:
/// scattered, it stops).
pub struct PileSound {
    fs: f32,
    t: f32,
    rng: Noise,
    knit: f32,
    ending: bool,
    gone: f32,
    level: f32,
    next_tick: f32,
    next_rattle: f32,
    moments: Vec<Foley>,
    breath: Biquad,
    thread: Biquad,
    rattles: Held,
}

impl PileSound {
    pub fn new(fs: f32, seed: u64, rattles: Held) -> Self {
        let mut rng = Noise::new(seed ^ 0x4B4E_4954);
        Self {
            fs,
            t: 0.0,
            next_tick: rng.range(0.3, 1.2),
            next_rattle: 0.0,
            rng,
            knit: 0.0,
            ending: false,
            gone: 0.0,
            level: 0.0,
            moments: Vec::new(),
            breath: Biquad::lowpass(fs, 220.0, 0.9),
            thread: Biquad::bandpass(fs, 300.0, 6.0),
            rattles,
        }
    }

    /// A bone knocking on bone: dry, short, high.
    fn tick(&mut self, loud: f32) -> Foley {
        let fs = self.fs;
        let mut f = Foley::new(fs, Noise::new(self.rng.next_u32() as u64 | 1));
        let r = &mut self.rng;
        let n = if loud > 0.5 {
            3
        } else {
            1 + (r.uniform() * 2.0) as usize
        };
        for k in 0..n {
            f.strike(
                k as f32 * r.range(0.02, 0.07),
                0.0002,
                loud * r.range(0.5, 1.0),
                modes(
                    fs,
                    r.range(1_700.0, 3_200.0),
                    &[(1.0, 0.025, 1.0), (2.3, 0.015, 0.5), (4.6, 0.008, 0.3)],
                ),
            );
        }
        f.last(0.4);
        f
    }

    /// A rattle of bones drawn together, recorded where there is a take.
    fn rattle(&mut self) -> Foley {
        let fs = self.fs;
        let mut f = Foley::new(fs, Noise::new(self.rng.next_u32() as u64 | 1));
        if !self.rattles.play(
            &mut f,
            &mut self.rng,
            0.0,
            RATTLE_RMS * (0.6 + 0.6 * self.knit),
            0.7,
        ) {
            let r = &mut self.rng;
            for _ in 0..8 {
                f.strike(
                    r.range(0.0, 0.35),
                    0.0002,
                    r.range(0.2, 0.5),
                    modes(
                        fs,
                        r.range(1_400.0, 3_400.0),
                        &[(1.0, 0.03, 1.0), (2.4, 0.015, 0.4)],
                    ),
                );
            }
            // Bone scraped over bone and stone.
            f.burst(0.0, 0.35, Biquad::bandpass(fs, 2_200.0, 1.2), 0.08, 0.3)
                .grains = 0.5;
        }
        f.last(0.8);
        f
    }
}

impl Sound for PileSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "knit" => self.knit = value.clamp(0.0, 1.0),
            "end" if value > 0.5 => self.ending = true,
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        let knit = self.knit;
        if !self.ending && self.t >= self.next_tick {
            let s = self.tick(0.35 + 0.4 * knit);
            self.moments.push(s);
            // Lying, a bone settles now and then; knitting, they knock all the time.
            self.next_tick = self.t
                + if knit > 0.0 {
                    self.rng.range(0.03, 0.12) / (0.4 + knit)
                } else {
                    self.rng.range(1.5, 4.0)
                };
        }
        if !self.ending && knit > 0.05 && self.t >= self.next_rattle {
            let s = self.rattle();
            self.moments.push(s);
            self.next_rattle = self.t + self.rng.range(0.25, 0.45) * (1.3 - 0.6 * knit);
        }
        let mut scratch = vec![0.0; out.len()];
        out.fill(0.0);
        for m in &mut self.moments {
            let n = m.fill(&mut scratch);
            for (o, v) in out.iter_mut().zip(&scratch[..n]) {
                *o += v;
            }
        }
        self.moments.retain(|m| m.t < m.len);
        // The thread's whine climbs as it draws the bones up.
        self.thread = Biquad::bandpass(self.fs, 260.0 + 900.0 * knit * knit, 6.0);
        for o in out.iter_mut() {
            let target = if self.ending { 0.0 } else { 1.0 };
            let ease = if self.ending { 0.08 } else { 0.6 };
            self.level += (target - self.level) * dt / ease;
            let n = self.rng.white();
            let breath = self.breath.process(n) * (0.12 + 0.1 * knit);
            let whine = self.thread.process(n) * 0.5 * knit * knit;
            *o = (*o + breath + whine) * self.level;
            self.t += dt;
        }
        if self.ending {
            self.gone += out.len() as f32 * dt;
            if self.gone > 0.4 {
                return 0;
            }
        }
        out.len()
    }
}

/// The skeleton stands: the last bones clack into place, its feet come down.
pub(crate) fn stood(fs: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut r = Noise::new(seed ^ 0x5354_4f4f);
    let mut f = Foley::new(fs, Noise::new(r.next_u32() as u64 | 1));
    rec.take(&mut f, "bone_rattle", 0.0, 0.06, 0.6);
    for (k, at) in [0.05, 0.11, 0.16, 0.3].into_iter().enumerate() {
        f.strike(
            at,
            0.0002,
            if k == 3 { 0.4 } else { 0.7 },
            modes(
                fs,
                r.range(1_500.0, 2_600.0),
                &[(1.0, 0.04, 1.0), (2.3, 0.02, 0.5), (4.4, 0.01, 0.3)],
            ),
        );
    }
    // Two bony feet set down on the ground.
    for at in [0.45, 0.75] {
        f.strike(
            at,
            0.003,
            0.35,
            modes(
                fs,
                r.range(140.0, 190.0),
                &[(1.0, 0.05, 1.0), (2.6, 0.03, 0.4)],
            ),
        );
        f.strike(
            at + 0.004,
            0.0002,
            0.2,
            modes(fs, r.range(2_000.0, 2_800.0), &[(1.0, 0.02, 1.0)]),
        );
    }
    f.last(1.2);
    f
}

/// A pile being heard.
struct Heard {
    id: VoiceId,
    at: DVec3,
    born: f64,
}

/// The piles now lying, by entity.
#[derive(Default)]
pub(crate) struct Piles {
    heard: HashMap<Entity, Heard>,
}

/// Piles of bones near the listener heard lying and knitting; a skeleton standing again.
#[allow(clippy::too_many_arguments)]
pub(crate) fn knitting_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    new_names: Query<(Entity, &Name, &GlobalTransform), Added<Name>>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<Piles>,
) {
    let enabled = audio.is_running() && settings.bones_knit;
    let now = time.elapsed_secs_f64();
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    if enabled {
        for (e, name, t) in &new_names {
            if name.as_str() != PILE_NAME || t.translation().distance(listener) > REACH_M as f64 {
                continue;
            }
            let rattles = Held::gather(&mut recordings, wait, "bone_rattle");
            let seed = audio.next_seed();
            let at = t.translation();
            let id = audio.play_boxed(
                Box::new(PileSound::new(fs, seed, rattles)),
                PlayOptions::at(at)
                    .range(1.5, REACH_M)
                    .reverb(0.3)
                    .fade_in(0.5),
            );
            if !id.is_none() {
                state.heard.insert(e, Heard { id, at, born: now });
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: "bones.lying".into(),
                    loudness: 0.15,
                });
            }
        }
    }
    let mut stands = Vec::new();
    state.heard.retain(|e, h| {
        let age = (now - h.born) as f32;
        let here = places.get(*e).ok().map(|t| t.translation());
        if let (Some(at), true) = (here, enabled) {
            h.at = at;
            let knit = ((age - KNIT_AFTER) / KNIT_SECS).clamp(0.0, 1.0);
            audio.set_param(h.id, "knit", knit);
            return true;
        }
        audio.set_param(h.id, "end", 1.0);
        // Gone when its time was up: it stood. Gone sooner: scattered.
        if enabled && age >= KNIT_AFTER + KNIT_SECS - 0.4 {
            stands.push(h.at);
        }
        false
    });
    for at in stands {
        let seed = audio.next_seed();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait,
            rng: Noise::new(seed ^ 0x424f_4e45),
        };
        let id = audio.play_boxed(
            Box::new(stood(fs, seed, &mut rec)),
            PlayOptions::at(at).range(1.5, REACH_M).reverb(0.3),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "bones.stood".into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn rms(s: &mut dyn Sound, secs: f32) -> f32 {
        let mut out = vec![0.0; (secs * FS) as usize];
        let n = s.fill(&mut out);
        (out[..n].iter().map(|v| v * v).sum::<f32>() / n.max(1) as f32).sqrt()
    }

    #[test]
    fn knitting_bones_are_louder_than_lying_ones_and_stop_when_scattered() {
        let mut s = PileSound::new(FS, 3, Held::default());
        let lying = rms(&mut s, 3.0);
        s.set_param("knit", 0.8);
        let knitting = rms(&mut s, 1.0);
        assert!(lying > 0.001, "lying {lying}");
        assert!(knitting > 2.0 * lying, "{knitting} vs {lying}");
        assert!(knitting < 0.5, "knitting {knitting}");
        s.set_param("end", 1.0);
        let mut buf = vec![0.0; 4_800];
        assert!((0..20).any(|_| s.fill(&mut buf) == 0));
        let mut recordings = Recordings::default();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait: false,
            rng: Noise::new(1),
        };
        let mut f = stood(FS, 4, &mut rec);
        let r = rms(&mut f, 2.0);
        assert!(r > 0.005 && r < 0.5, "stood {r}");
    }
}
