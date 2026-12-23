//! Open wounds heard close by: the combat module's [`BodyInjuries`] keep each part's bleeding
//! (0..1) until it clots, and a body that bleeds drips on the ground under it, faster the
//! more it bleeds; a limb cut off spurts with the heartbeat at first.
//!
//! * **Dripping**: single drops ticking on the ground at about [`DROPS_PER_BLEED`] a second
//!   for each fully bleeding part (at most [`MOST_DROPS`]), each a little "plip" of its own
//!   pitch, quiet, and heard only within [`BLEED_M`].
//! * **Spurting** (a severed part still bleeding past [`SPURT_FROM`]): a wet splash every
//!   [`SPURT_S`], fading as it clots.
//!
//! The nearest [`MOST_BLEEDING`] bodies are heard, each as one voice that follows it and fades
//! when the bleeding stops.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::combat::BodyInjuries;

use crate::animal_takes::TakeFile;
use crate::belongings::Held;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::mixer::{Sound, VoiceId};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes (`assets/audio/bleeding.json`): `blood_drip`, one drop landing on hard
/// ground, and `blood_spurt`, a wet squirt splattering.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/bleeding.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/bleeding.json: {e}");
                Vec::new()
            })
    })
}

/// How loud a recorded drop plays (RMS, a tenth of its peak), and at most how long (s); a
/// spurt at its hardest.
pub const DRIP: (f32, f32) = (0.012, 0.35);
pub const SPURT: (f32, f32) = (0.02, 0.6);

/// Drops a second for each fully bleeding part, and the most a second.
pub const DROPS_PER_BLEED: f32 = 5.0;
pub const MOST_DROPS: f32 = 14.0;
/// A cut-off part bleeding this much spurts.
pub const SPURT_FROM: f32 = 0.35;
/// Between spurts (s): a racing heart.
pub const SPURT_S: f32 = 0.7;
/// Bleeding below this in all is not heard.
pub const BLEED_FROM: f32 = 0.06;
/// Heard within this, m.
pub const BLEED_M: f32 = 7.0;
/// Bodies heard bleeding at once.
pub const MOST_BLEEDING: usize = 4;

/// How a body bleeds now: drops a second and how hard it spurts (0..1).
pub fn bleeding_of(inj: &BodyInjuries) -> (f32, f32) {
    let all: f32 = inj.zones.iter().map(|z| z.bleeding.clamp(0.0, 1.0)).sum();
    let spurt = inj
        .zones
        .iter()
        .filter(|z| z.severed)
        .map(|z| ((z.bleeding - SPURT_FROM) / (1.0 - SPURT_FROM)).clamp(0.0, 1.0))
        .fold(0.0f32, f32::max);
    if all < BLEED_FROM {
        return (0.0, 0.0);
    }
    ((all * DROPS_PER_BLEED).min(MOST_DROPS), spurt)
}

/// One body's drips and spurts, following params `rate` (drops a second), `spurt` (0..1) and
/// `end`.
pub struct DripSound {
    fs: f32,
    rng: Noise,
    rate: f32,
    spurt: f32,
    /// One ringing drop at a time per slot: the filter and its loudness.
    drops: [(Biquad, f32); 3],
    next_drop: usize,
    tick: Biquad,
    tick_env: f32,
    splash: Biquad,
    splash_env: f32,
    since_spurt: f32,
    level: f32,
    ending: bool,
    /// Recorded: the drops and spurts, played into `f` (whose clock runs with this sound's).
    drips: Held,
    spurts: Held,
    f: Foley,
    mix: Vec<f32>,
}

impl DripSound {
    pub fn new(fs: f32, seed: u64, rate: f32, spurt: f32) -> Self {
        let mut rng = Noise::new(seed | 1);
        let drops =
            std::array::from_fn(|_| (Biquad::bandpass(fs, rng.range(1_600.0, 3_800.0), 9.0), 0.0));
        Self {
            fs,
            rng,
            rate,
            spurt,
            drops,
            next_drop: 0,
            tick: Biquad::lowpass(fs, 1_800.0, 0.7),
            tick_env: 0.0,
            splash: Biquad::bandpass(fs, 1_300.0, 0.8),
            splash_env: 0.0,
            since_spurt: SPURT_S,
            level: 0.0,
            ending: false,
            drips: Held::default(),
            spurts: Held::default(),
            f: Foley::new(fs, Noise::new(seed ^ 0x6472_6970)),
            mix: Vec::new(),
        }
    }

    /// As [`DripSound::new`], dropping and spurting with recorded takes where there are any.
    pub fn recorded(fs: f32, seed: u64, rate: f32, spurt: f32, drips: Held, spurts: Held) -> Self {
        let mut s = Self::new(fs, seed, rate, spurt);
        s.drips = drips;
        s.spurts = spurts;
        s
    }

    /// Whether it drips with recorded drops.
    pub fn is_recorded(&self) -> bool {
        !self.drips.is_empty()
    }

    fn fill_recorded(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let dt = 1.0 / fs;
        let n = out.len();
        let t0 = self.f.t;
        // What lands in this block, at its sample.
        for i in 0..n {
            let at = (t0 + i as u32) as f32 / fs;
            if self.ending {
                break;
            }
            if self.rng.chance(self.rate * dt) {
                let loud = self.rng.range(0.5, 1.0);
                self.drips
                    .play(&mut self.f, &mut self.rng, at, DRIP.0 * loud, DRIP.1);
            }
            if self.spurt > 0.01 {
                self.since_spurt += dt;
                if self.since_spurt >= SPURT_S {
                    self.since_spurt = 0.0;
                    let hard = SPURT.0 * self.spurt;
                    if !self
                        .spurts
                        .play(&mut self.f, &mut self.rng, at, hard, SPURT.1)
                    {
                        self.splash_env = self.spurt;
                    }
                }
            }
        }
        // Let the finished takes go, so they don't pile up over a long bleed.
        let end = t0 + n as u32;
        self.f
            .takes
            .retain(|(start, t)| start + (t.secs(fs) * fs) as u32 + (0.1 * fs) as u32 > t0);
        self.f.last(end as f32 / fs + 1.0);
        self.mix.clear();
        self.mix.resize(n, 0.0);
        let got = self.f.fill(&mut self.mix);
        self.mix[got..].fill(0.0);
        if self.f.t < end {
            self.f.t = end;
        }
        let splash_fall = (-dt / 0.05).exp();
        for (i, o) in out.iter_mut().enumerate() {
            let target = if self.ending { 0.0 } else { 1.0 };
            self.level += (target - self.level) * (dt / 0.3);
            if self.ending && self.level < 1e-3 {
                return i;
            }
            // A modelled splash where there's no recorded spurt.
            let grain = if self.splash_env > 1e-4 && self.rng.chance(0.25) {
                self.rng.white()
            } else {
                0.0
            };
            let splash = self.splash.process(grain) * self.splash_env * 0.35;
            self.splash_env *= splash_fall;
            *o = (self.mix[i] + splash) * self.level;
        }
        n
    }
}

impl Sound for DripSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        if self.is_recorded() {
            return self.fill_recorded(out);
        }
        let fs = self.fs;
        let dt = 1.0 / fs;
        let tick_fall = (-dt / 0.004).exp();
        let splash_fall = (-dt / 0.05).exp();
        for (i, o) in out.iter_mut().enumerate() {
            let target = if self.ending { 0.0 } else { 1.0 };
            self.level += (target - self.level) * (dt / 0.3);
            if self.ending && self.level < 1e-3 {
                return i;
            }
            // A drop lands: a new pitch into the next slot, and a tick under it.
            if self.rng.chance(self.rate * dt) {
                let k = self.next_drop;
                self.next_drop = (k + 1) % self.drops.len();
                let hz = self.rng.range(1_600.0, 3_800.0);
                self.drops[k].0.retune(Biquad::bandpass(fs, hz, 9.0));
                self.drops[k].1 = self.rng.range(0.5, 1.0);
                self.tick_env = self.tick_env.max(self.rng.range(0.4, 0.8));
            }
            let mut x = 0.0;
            for (b, amp) in &mut self.drops {
                if *amp > 1e-4 {
                    // A short burst of noise into the resonance, dying in ~30 ms.
                    let kick = self.rng.white() * *amp;
                    x += b.process(kick) * 0.6;
                    *amp *= (-dt / 0.006).exp();
                } else {
                    x += b.process(0.0) * 0.6;
                }
            }
            x += self.tick.process(self.rng.white()) * self.tick_env * 0.25;
            self.tick_env *= tick_fall;
            // Spurts with the heartbeat.
            if self.spurt > 0.01 {
                self.since_spurt += dt;
                if self.since_spurt >= SPURT_S {
                    self.since_spurt = 0.0;
                    self.splash_env = self.spurt;
                }
            }
            let grain = if self.rng.chance(0.25) {
                self.rng.white()
            } else {
                0.0
            };
            x += self.splash.process(grain) * self.splash_env * 0.35;
            self.splash_env *= splash_fall;
            *o = x * self.level;
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "rate" => self.rate = value,
            "spurt" => self.spurt = value,
            "end" if value > 0.5 => self.ending = true,
            _ => {}
        }
    }
}

/// Bleeding bodies heard.
#[derive(Resource, Default)]
pub struct Bleedings {
    voices: HashMap<Entity, VoiceId>,
    played: u64,
}

impl Bleedings {
    /// Bodies heard bleeding now (tests).
    pub fn heard(&self) -> usize {
        self.voices.len()
    }
}

/// Open wounds dripping, heard (`Update`).
pub(crate) fn bleeding_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    bodies: Query<(Entity, &BodyInjuries, &GlobalTransform)>,
    mut state: ResMut<Bleedings>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let on = audio.is_running() && settings.combat;
    let ears = audio.listener_position();
    // The nearest bleeding bodies within reach.
    let mut near: Vec<(f64, Entity, DVec3, f32, f32)> = Vec::new();
    if on {
        for (e, inj, gt) in &bodies {
            let (rate, spurt) = bleeding_of(inj);
            let p = gt.translation();
            let d = p.distance(ears);
            if rate > 0.0 && d <= f64::from(BLEED_M) + 1.0 {
                near.push((d, e, p, rate, spurt));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(MOST_BLEEDING);
    }
    // Those no longer heard fade out.
    st.voices.retain(|e, id| {
        let keep = near.iter().any(|n| n.1 == *e) && audio.is_playing(*id);
        if !keep {
            audio.set_param(*id, "end", 1.0);
        }
        keep
    });
    let fs = audio.sample_rate();
    for (_, e, p, rate, spurt) in near {
        // Dripping off the wounds onto the ground under it.
        let at = p + DVec3::Y * 0.05;
        if let Some(&id) = st.voices.get(&e) {
            audio.set_position(id, at, Vec3::ZERO);
            audio.set_param(id, "rate", rate);
            audio.set_param(id, "spurt", spurt);
            continue;
        }
        st.played += 1;
        let seed = 0x424c_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let wait = audio.is_offline();
        let drips = Held::gather(&mut recordings, wait, "blood_drip");
        let spurts = Held::gather(&mut recordings, wait, "blood_spurt");
        let id = audio.play_boxed(
            Box::new(DripSound::recorded(fs, seed, rate, spurt, drips, spurts)),
            PlayOptions::at(at)
                .range(0.8, BLEED_M)
                .gain_db(-2.0)
                .reverb(0.1),
        );
        if !id.is_none() {
            st.voices.insert(e, id);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "bleeding.drips".into(),
                loudness: 0.02,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::combat::BodyZone;

    const FS: f32 = 48_000.0;

    fn render(rate: f32, spurt: f32) -> Vec<f32> {
        let mut s = DripSound::new(FS, 5, rate, spurt);
        let mut buf = vec![0.0f32; (3.0 * FS) as usize];
        s.fill(&mut buf);
        buf
    }

    #[test]
    fn more_bleeding_drips_faster_and_a_stump_spurts() {
        let rms = |b: &[f32]| (b.iter().map(|v| v * v).sum::<f32>() / b.len() as f32).sqrt();
        let slow = rms(&render(2.0, 0.0));
        let fast = rms(&render(12.0, 0.0));
        let stump = rms(&render(12.0, 1.0));
        assert!(slow > 1e-4, "{slow}");
        assert!(fast > slow * 1.5, "{slow} {fast}");
        assert!(stump > fast, "{fast} {stump}");
        let peak = render(14.0, 1.0).iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(peak < 0.99, "{peak}");
    }

    #[test]
    fn it_ends_when_told() {
        let mut s = DripSound::new(FS, 5, 6.0, 0.0);
        let mut buf = vec![0.0f32; FS as usize];
        assert_eq!(s.fill(&mut buf), buf.len());
        s.set_param("end", 1.0);
        let mut n = 0;
        for _ in 0..10 {
            n = s.fill(&mut buf);
            if n < buf.len() {
                break;
            }
        }
        assert!(n < buf.len());
    }

    #[test]
    fn a_scratch_is_not_heard_and_a_stump_spurts() {
        let mut inj = BodyInjuries::default();
        inj.get_mut(BodyZone::ForearmL).bleeding = 0.03;
        assert_eq!(bleeding_of(&inj), (0.0, 0.0));
        inj.get_mut(BodyZone::ShinR).severed = true;
        inj.get_mut(BodyZone::ShinR).bleeding = 1.0;
        let (rate, spurt) = bleeding_of(&inj);
        assert!(rate > 5.0 && spurt == 1.0, "{rate} {spurt}");
    }

    #[test]
    fn recorded_drops_and_spurts_follow_the_bleeding_and_end() {
        use std::path::PathBuf;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut rec = Recordings::with_root(root);
        let drips = Held::gather(&mut rec, true, "blood_drip");
        let spurts = Held::gather(&mut rec, true, "blood_spurt");
        if drips.is_empty() || spurts.is_empty() {
            // The fetched recordings aren't here (fetch-assets not run): nothing to hear.
            return;
        }
        let rms = |b: &[f32]| (b.iter().map(|v| v * v).sum::<f32>() / b.len() as f32).sqrt();
        let render = |rate: f32, spurt: f32| {
            let mut s = DripSound::recorded(FS, 5, rate, spurt, drips.clone(), spurts.clone());
            assert!(s.is_recorded());
            let mut buf = vec![0.0f32; (4.0 * FS) as usize];
            for b in buf.chunks_mut(512) {
                assert_eq!(s.fill(b), b.len());
            }
            buf
        };
        let slow = rms(&render(2.0, 0.0));
        let fast = rms(&render(12.0, 0.0));
        let stump = render(12.0, 1.0);
        assert!(slow > 1e-4 && fast > slow * 1.3, "{slow} {fast}");
        assert!(rms(&stump) > fast, "{fast} {}", rms(&stump));
        let peak = stump.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(peak < 0.99, "{peak}");
        let mut s = DripSound::recorded(FS, 5, 6.0, 0.0, drips, spurts);
        let mut buf = vec![0.0f32; 512];
        s.fill(&mut buf);
        s.set_param("end", 1.0);
        let mut ended = false;
        for _ in 0..400 {
            if s.fill(&mut buf) < buf.len() {
                ended = true;
                break;
            }
        }
        assert!(ended);
    }
}
