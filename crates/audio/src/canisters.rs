//! Smoke canisters heard. A squad's medic throws one between a downed mate and the enemy
//! watching the spot (`engine_npc::smoke`); where a smoke module is installed the canister
//! gives off its gas as [`SmokeEmission`]s for its first few seconds on the ground, and that
//! is all the world is told of it. Its emissions have a shape of their own ([`is_canister`]:
//! a 0.6 m source of light grey gas at 60 °C rising at 0.6 m/s, `smoke.rs` in the NPC
//! module), so a new one where none was is a canister landing:
//!
//! * **It lands**: a tin can clanking down and bouncing twice, then the fuse's pop.
//! * **It burns**: a hard hiss of gas jetting out, sputtering, for as long as the emissions
//!   come, and dying away when they stop.
//!
//! Heard within [`CANISTER_M`]; the nearest [`MOST_CANISTERS`]. Recorded where the takes
//! have loaded ([`takes`]): a tin can dropped on hard ground for the landing, and a canister's
//! gas jetting out, played end to end, for the hiss; the fuse's pop and the sputter stay
//! modelled over them.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::SmokeEmission;

use crate::animal_takes::TakeFile;
use crate::belongings::{Bed, Held};
use crate::dsp::{Biquad, Noise, decay_coef};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Recorded takes (`assets/audio/canisters.json`): `canister_hiss`, gas jetting out of a
/// small canister, and `can_drop`, a tin can landing on hard ground and bouncing.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/canisters.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/canisters.json: {e}");
                Vec::new()
            })
    })
}

/// How loud the recorded hiss plays at its full, RMS.
pub const HISS_RMS: f32 = 0.11;
/// How loud the recorded landing plays, RMS; and at most how long, s.
pub const DROP: (f32, f32) = (0.04, 0.9);

/// Heard within this, m.
pub const CANISTER_M: f32 = 70.0;
/// The nearest this many burning at once are heard.
pub const MOST_CANISTERS: usize = 3;
/// Emissions within this of a burning canister are its own, m.
const SAME_M: f64 = 1.5;
/// A canister no longer emitting for this long has burnt out, s.
const OUT_S: f64 = 0.25;

/// Whether an emission is a smoke canister's (the NPC module's: radius 0.6 m, 60 °C, a
/// quarter dark, rising at 0.6 m/s).
pub fn is_canister(e: &SmokeEmission) -> bool {
    (e.radius - 0.6).abs() < 1e-3
        && (e.temperature_c - 60.0).abs() < 1e-3
        && (e.darkness - 0.25).abs() < 1e-3
        && (e.velocity.y - 0.6).abs() < 1e-3
        && e.velocity.x.abs() < 1e-3
        && e.velocity.z.abs() < 1e-3
}

/// A canister landing and burning: clank, bounces, pop, then the hiss until told `end`.
pub struct CanisterSound {
    fs: f32,
    rng: Noise,
    t: u32,
    /// The clank and its bounces: (sample, strength, ringing bank).
    hits: Vec<(u32, f32)>,
    rings: Vec<(Biquad, f32)>,
    ring_env: f32,
    ring_fall: f32,
    pop_at: u32,
    pop: Biquad,
    hiss: Biquad,
    hiss_low: Biquad,
    hiss_level: f32,
    sputter: f32,
    ending: bool,
    gone: f32,
    /// Recorded: the landing take, and the hiss played end to end.
    landing: Option<Foley>,
    recorded_landing: bool,
    hissing: Option<Bed>,
    land_buf: Vec<f32>,
    hiss_buf: Vec<f32>,
}

impl CanisterSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let base = rng.range(950.0, 1_350.0);
        let rings = [(1.0, 1.0), (2.76, 0.6), (5.4, 0.35), (8.9, 0.2)]
            .iter()
            .map(|&(r, w)| (Biquad::bandpass(fs, base * r, 18.0), w))
            .collect();
        let s = |x: f32| (x * fs) as u32;
        let first = rng.range(0.25, 0.4);
        let second = first + rng.range(0.16, 0.22);
        Self {
            fs,
            hits: vec![(0, 1.0), (s(first), 0.45), (s(second), 0.2)],
            rings,
            ring_env: 0.0,
            ring_fall: decay_coef(fs, 0.35),
            pop_at: s(second + rng.range(0.15, 0.3)),
            pop: Biquad::bandpass(fs, 700.0, 0.9),
            hiss: Biquad::bandpass(fs, rng.range(3_200.0, 4_200.0), 0.5),
            hiss_low: Biquad::lowpass(fs, 1_600.0, 0.7),
            hiss_level: 0.0,
            sputter: 1.0,
            ending: false,
            gone: 1.0,
            t: 0,
            rng,
            landing: None,
            recorded_landing: false,
            hissing: None,
            land_buf: Vec::new(),
            hiss_buf: Vec::new(),
        }
    }

    /// As [`CanisterSound::new`], landing with a `drops` take and hissing with the `hisses`
    /// played end to end, where there are any.
    pub fn recorded(fs: f32, seed: u64, drops: &Held, hisses: Held) -> Self {
        let mut s = Self::new(fs, seed);
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x9e37));
        let mut rng = Noise::new(seed ^ 0x51);
        if drops.play(&mut f, &mut rng, 0.0, DROP.0, DROP.1) {
            s.landing = Some(f);
            s.recorded_landing = true;
        }
        if !hisses.is_empty() {
            s.hissing = Some(Bed::new(fs, hisses, 0.4, seed ^ 0x77));
        }
        s
    }

    /// Whether it plays recorded takes.
    pub fn is_recorded(&self) -> bool {
        self.recorded_landing || self.hissing.is_some()
    }
}

impl Sound for CanisterSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let len = out.len();
        // The recorded landing and hiss for this block.
        self.land_buf.clear();
        self.land_buf.resize(len, 0.0);
        if let Some(f) = &mut self.landing {
            let got = f.fill(&mut self.land_buf);
            self.land_buf[got..].fill(0.0);
            if got < len {
                self.landing = None;
            }
        }
        self.hiss_buf.clear();
        self.hiss_buf.resize(len, 0.0);
        let recorded_hiss = self.hissing.is_some();
        if let Some(bed) = &mut self.hissing {
            // Its level and sputter are put on below, sample by sample.
            let lit = self.t + len as u32 >= self.pop_at;
            bed.fill(&mut self.hiss_buf, if lit { HISS_RMS } else { 0.0 });
        }
        let mut n = 0;
        for (i, o) in out.iter_mut().enumerate() {
            if self.gone <= 0.0 {
                break;
            }
            let t = self.t;
            let mut x = self.land_buf[i];
            // Clank: an impulse into the can's rings at each hit (modelled, where there's no
            // recorded landing).
            for &(at, strength) in &self.hits {
                if t == at && !self.recorded_landing {
                    self.ring_env = self.ring_env.max(strength);
                }
            }
            let kick = if self.hits.iter().any(|&(at, _)| t >= at && t < at + 40) {
                self.rng.white()
            } else {
                0.0
            };
            let mut ring = 0.0;
            for (b, w) in &mut self.rings {
                ring += b.process(kick * 6.0) * *w;
            }
            x += ring * self.ring_env * 0.6;
            self.ring_env *= self.ring_fall;
            // The fuse's pop, then the hiss swelling up.
            if t >= self.pop_at {
                let s = (t - self.pop_at) as f32 / fs;
                let pop = (-s / 0.02).exp();
                x += self.pop.process(self.rng.white()) * pop * 0.5;
                let target = if self.ending { 0.0 } else { 1.0 };
                let k = if self.ending {
                    1.0 / (0.5 * fs)
                } else {
                    1.0 / (0.15 * fs)
                };
                self.hiss_level += (target - self.hiss_level) * k * 4.0;
                // Sputtering: the jet catching and choking a little.
                if self.rng.chance(12.0 / fs) {
                    self.sputter = self.rng.range(0.55, 0.85);
                }
                self.sputter += (1.0 - self.sputter) * (1.0 / (0.08 * fs));
                let jet = if recorded_hiss {
                    self.hiss_buf[i]
                } else {
                    let w = self.rng.white();
                    (self.hiss.process(w) * 0.8 + self.hiss_low.process(w) * 0.25) * 0.35
                };
                x += jet * self.hiss_level * self.sputter;
                if self.ending
                    && self.hiss_level < 1e-3
                    && self.ring_env < 1e-3
                    && self.landing.is_none()
                {
                    self.gone = 0.0;
                }
            }
            *o = x;
            self.t += 1;
            n += 1;
        }
        n
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "end" && value > 0.5 {
            self.ending = true;
        }
    }
}

struct Burning {
    at: DVec3,
    last: f64,
    voice: VoiceId,
}

/// The canisters burning near the listener.
#[derive(Resource, Default)]
pub struct Canisters {
    burning: Vec<Burning>,
    /// Whether the recordings have been asked for.
    asked: bool,
}

impl Canisters {
    /// How many are being heard.
    pub fn heard(&self) -> usize {
        self.burning.len()
    }
}

pub(crate) fn canister_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut emissions: MessageReader<SmokeEmission>,
    mut state: ResMut<Canisters>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.combat;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // Start loading the takes before the first canister, so that it is heard recorded.
    if running && !state.asked && !wait {
        state.asked = true;
        Held::gather(&mut recordings, false, "can_drop");
        Held::gather(&mut recordings, false, "canister_hiss");
    }
    for e in emissions.read() {
        if !running || !is_canister(e) {
            continue;
        }
        if let Some(b) = state
            .burning
            .iter_mut()
            .find(|b| b.at.distance(e.position) < SAME_M)
        {
            b.last = now;
            continue;
        }
        if e.position.distance(ears) > f64::from(CANISTER_M)
            || state.burning.len() >= MOST_CANISTERS
        {
            continue;
        }
        let seed = audio.next_seed();
        let drops = Held::gather(&mut recordings, wait, "can_drop");
        let hisses = Held::gather(&mut recordings, wait, "canister_hiss");
        let voice = audio.play(
            CanisterSound::recorded(fs, seed, &drops, hisses),
            PlayOptions::at(e.position)
                .range(2.0, CANISTER_M)
                .reverb(0.2),
        );
        if !voice.is_none() {
            cues.write(AudioCue {
                voice,
                position: Some(e.position),
                name: "smoke.canister".into(),
                loudness: 0.6,
            });
        }
        state.burning.push(Burning {
            at: e.position,
            last: now,
            voice,
        });
    }
    state.burning.retain(|b| {
        let out = !running || now - b.last > OUT_S;
        if out {
            audio.set_param(b.voice, "end", 1.0);
        }
        !out
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::Vec3;

    fn canister(at: DVec3) -> SmokeEmission {
        SmokeEmission {
            position: at,
            velocity: Vec3::Y * 0.6,
            radius: 0.6,
            mass_kg: 0.08 / 60.0,
            temperature_c: 60.0,
            darkness: 0.25,
        }
    }

    #[test]
    fn only_a_canisters_gas_is_taken_for_one() {
        assert!(is_canister(&canister(DVec3::ZERO)));
        let mut chimney = canister(DVec3::ZERO);
        chimney.radius = 0.15;
        assert!(!is_canister(&chimney));
        let mut fire = canister(DVec3::ZERO);
        fire.temperature_c = 600.0;
        assert!(!is_canister(&fire));
    }

    #[test]
    fn a_canister_clanks_hisses_and_dies_away_when_told() {
        let fs = 48_000.0;
        let mut s = CanisterSound::new(fs, 5);
        let mut buf = vec![0.0; (fs * 2.0) as usize];
        assert_eq!(s.fill(&mut buf), buf.len());
        let rms = |b: &[f32]| (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt();
        let clank = rms(&buf[..(0.1 * fs) as usize]);
        let hiss = rms(&buf[(1.5 * fs) as usize..]);
        assert!(clank > 1e-3 && hiss > 1e-3, "{clank} {hiss}");
        let peak = buf.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        assert!(peak < 1.0, "{peak}");
        s.set_param("end", 1.0);
        let mut tail = vec![0.0; (fs * 3.0) as usize];
        assert!(s.fill(&mut tail) < tail.len());
    }

    #[test]
    fn a_recorded_canister_lands_with_a_take_and_hisses_until_told_to_end() {
        use std::path::PathBuf;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut rec = Recordings::with_root(root);
        let fs = 48_000.0;
        let drops = Held::gather(&mut rec, true, "can_drop");
        let hisses = Held::gather(&mut rec, true, "canister_hiss");
        if drops.is_empty() || hisses.is_empty() {
            // The fetched recordings aren't here (fetch-assets not run): nothing to hear.
            return;
        }
        let kinds: Vec<&str> = takes().iter().map(|t| t.species.as_str()).collect();
        assert!(kinds.contains(&"can_drop") && kinds.contains(&"canister_hiss"));
        let mut s = CanisterSound::recorded(fs, 3, &drops, hisses);
        assert!(s.is_recorded());
        // In blocks, as the mixer asks for it.
        let mut buf = vec![0.0; (fs * 3.0) as usize];
        for b in buf.chunks_mut(512) {
            assert_eq!(s.fill(b), b.len());
        }
        let rms = |b: &[f32]| (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt();
        let landing = rms(&buf[..(0.3 * fs) as usize]);
        let hiss = rms(&buf[(1.5 * fs) as usize..]);
        assert!(landing > 1e-3, "{landing}");
        assert!(hiss > 0.02 && hiss < 0.3, "{hiss}");
        let peak = buf.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        assert!(peak < 1.0, "{peak}");
        s.set_param("end", 1.0);
        let mut tail = vec![0.0; (fs * 3.0) as usize];
        assert!(s.fill(&mut tail) < tail.len());
    }
}
