//! Fog by the sea: the harbour's fog signals sounding through it.
//!
//! * **The foghorn**: a diaphone on the far headland, a long low "beee" that drops to a grunt
//!   ("-ohh"), every [`HORN_EVERY_S`], heard kilometres off and soft with distance.
//! * **The bell buoy**: a bell on a buoy out in the fairway, rung by the swell: its clappers
//!   swing as it rolls, a strike or two (now and then three) at each roll, harder the rougher
//!   the sea.
//!
//! Both sound while the fog is thick ([`WeatherState::fog`] over [`FOG_ON`]) and the listener
//! is by open water (enough of the ring round it, out to a few hundred metres, is deep water).
//! The fog's drip under the trees is in `woods.rs`; the birds keep quieter in fog
//! (`nature.rs`).
//!
//! As on the coasts of the 19th and 20th centuries: Trinity House's diaphones and the
//! wave-rung bell buoys marking the fairways.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Env;

use crate::animal_takes::TakeFile;
use crate::bells::{Bell, BellKind, BellSound, Ringing};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::mixer::Sound;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Fog this thick sets the signals going (and below [`FOG_OFF`] they stop).
pub const FOG_ON: f32 = 0.45;
const FOG_OFF: f32 = 0.3;
/// The foghorn sounds every this long, s.
pub const HORN_EVERY_S: f64 = 30.0;
/// This share of the ring round the listener must be open water for the sea to be near.
const SEA_SHARE: f32 = 0.2;
/// The ring sampled for the sea: these radii, m, in [`SEA_DIRS`] directions.
const SEA_RADII: [f64; 3] = [120.0, 250.0, 400.0];
const SEA_DIRS: usize = 16;
/// Open water: at least this deep, m.
const DEEP_M: f32 = 2.0;
/// The buoy rides this far out, m; the horn stands this far off, m.
const BUOY_M: f64 = 330.0;
const HORN_M: f64 = 900.0;
/// The signals are placed again once the listener has gone this far, m.
const REPLACE_M: f64 = 250.0;
/// The sea is looked for every this long, s.
const LOOK_EVERY_S: f64 = 4.0;

/// Recorded takes: `foghorn` (lighthouse diaphones' blasts heard from the shore).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/fog.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/fog.json: {e}");
                Vec::new()
            })
    })
}

/// A foghorn's blast: a recorded one where the takes are in, else [`FoghornSound`].
pub(crate) fn horn_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Box<dyn Sound> {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x484f_524e));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x464f_4748),
    };
    if rec.take(&mut f, "foghorn", 0.0, 0.08, 9.0) {
        f.last(9.5);
        Box::new(f)
    } else {
        Box::new(FoghornSound::new(fs, seed))
    }
}

/// A diaphone foghorn's blast: a long low tone that drops to a grunt. Mono, one-shot.
pub struct FoghornSound {
    fs: f32,
    t: f32,
    phase: f32,
    len: f32,
    rng: Noise,
    body: Biquad,
    air: Biquad,
    rasp: f32,
}

impl FoghornSound {
    /// The blast's tone, Hz, and how long it lasts, s (the grunt after it included).
    pub const HZ: f32 = 165.0;
    pub const LEN_S: f32 = 3.4;

    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            t: 0.0,
            phase: 0.0,
            len: Self::LEN_S,
            rng: Noise::new(seed ^ 0x4449_4150),
            body: Biquad::bandpass(fs, 420.0, 0.9),
            air: Biquad::lowpass(fs, 2_400.0, 0.7),
            rasp: 0.0,
        }
    }

    /// Pitch (Hz) and loudness (0..1) `t` s into the blast.
    fn shape(t: f32) -> (f32, f32) {
        let blast = 2.5;
        if t < blast {
            // Builds up as the air comes through, settles, sags a little before the drop.
            let on = (t / 0.25).min(1.0).powf(1.5);
            let hz = Self::HZ * (0.96 + 0.04 * (t / 0.4).min(1.0));
            (hz, on)
        } else {
            // The grunt: the piston's last stroke, a fourth or so lower, dying away.
            let k = ((t - blast) / (Self::LEN_S - blast)).clamp(0.0, 1.0);
            let hz = Self::HZ * (0.74 - 0.08 * k);
            let a = 0.85 * (1.0 - k).powf(1.4) * (1.0 - (-(t - blast) / 0.03).exp());
            (hz, a)
        }
    }
}

impl Sound for FoghornSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            let (hz, a) = Self::shape(self.t);
            self.phase = (self.phase + hz * dt).fract();
            // A reed-like pulse rich in harmonics: a narrow pulse, softened.
            let p = self.phase;
            let pulse = if p < 0.18 { 1.0 - p / 0.18 } else { 0.0 } - 0.09;
            self.rasp += (self.rng.white() - self.rasp) * 0.02;
            let x = pulse * (1.0 + 0.25 * self.rasp);
            let y = self.air.process(0.6 * x + 0.8 * self.body.process(x));
            *o = (y * a * 1.6).tanh() * 0.5;
            self.t += dt;
        }
        out.len()
    }
}

/// A bell buoy rung by the swell: a ship-size bell struck one to three times at each roll.
/// Mono. Param `swell` (0..1): how rough the sea is (harder, more strikes).
pub struct BuoySound {
    bell: BellSound,
    rng: Noise,
    fs: f32,
    swell: f32,
    /// Samples to the next strike, and strikes left in this roll.
    wait: u32,
    left: u32,
}

impl BuoySound {
    /// The buoy's bell, kg (a fairway buoy's bell is a few hundredweight).
    pub const BELL_KG: f32 = 90.0;

    pub fn new(fs: f32, seed: u64) -> Self {
        let bell = Bell {
            kind: BellKind::Ship,
            mass_kg: Self::BELL_KG,
            hours: false,
        };
        let mut rng = Noise::new(seed ^ 0x4255_4f59);
        let wait = (rng.range(0.5, 2.5) * fs) as u32;
        Self {
            // Struck once as it starts; the swell rings it from then on.
            bell: BellSound::new(fs, bell, Ringing::Once, seed),
            rng,
            fs,
            swell: 0.4,
            wait,
            left: 0,
        }
    }

    fn next(&mut self) {
        if self.left > 0 {
            // Another clapper on the same roll, a beat after the first.
            self.left -= 1;
            self.wait = (self.rng.range(0.18, 0.5) * self.fs) as u32;
        } else {
            // The next roll: the swell's period, a few seconds, never quite regular.
            let roll = self.rng.range(2.5, 6.5) * (1.2 - 0.4 * self.swell);
            self.wait = (roll * self.fs) as u32;
            let r = self.rng.uniform();
            self.left = if r < 0.15 + 0.3 * self.swell {
                1 + u32::from(r < 0.08 + 0.12 * self.swell)
            } else {
                0
            };
        }
    }
}

impl Sound for BuoySound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let mut i = 0;
        while i < out.len() {
            let n = (out.len() - i).min(self.wait.max(1) as usize);
            // (A bell that has rung out fills nothing more until struck again.)
            out[i..i + n].fill(0.0);
            self.bell.fill(&mut out[i..i + n]);
            i += n;
            self.wait = self.wait.saturating_sub(n as u32);
            if self.wait == 0 {
                let hard = (0.35 + 0.55 * self.swell) * self.rng.range(0.6, 1.0);
                self.bell.strike(hard);
                self.next();
            }
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "swell" {
            self.swell = value.clamp(0.0, 1.0);
        }
    }
}

/// Where the sea is round `at`: the direction (unit, XZ) of the most open water and the share
/// of the ring that is open water.
pub fn sea_round(env: &Env, at: DVec3) -> (DVec3, f32) {
    let mut open = 0usize;
    let mut best = (0.0f32, DVec3::X);
    for k in 0..SEA_DIRS {
        let a = k as f64 * std::f64::consts::TAU / SEA_DIRS as f64;
        let dir = DVec3::new(a.cos(), 0.0, a.sin());
        let mut wet = 0;
        let mut depth = 0.0;
        for r in SEA_RADII {
            if let Some(w) = env.water(at + dir * r)
                && w.depth >= DEEP_M
            {
                wet += 1;
                depth += w.depth;
            }
        }
        if wet >= 2 {
            open += 1;
            if depth > best.0 {
                best = (depth, dir);
            }
        }
    }
    (best.1, open as f32 / SEA_DIRS as f32)
}

/// The harbour's fog signals: where they are and what is sounding.
#[derive(Resource, Default)]
pub struct FogSignals {
    /// Placed from here: (listener then, buoy, horn).
    placed: Option<(DVec3, DVec3, DVec3)>,
    buoy: VoiceId,
    horns: Vec<VoiceId>,
    next_horn: f64,
    next_look: f64,
    on: bool,
    by_sea: bool,
}

/// The foghorn and the bell buoy, while the fog lies thick by open water.
pub(crate) fn fog_signals(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    mut state: ResMut<FogSignals>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.fog_signals && settings.weather_ambience;
    let ears = audio.listener_position();
    let fog = env.weather.fog;
    let state = &mut *state;
    state.on = if state.on {
        fog > FOG_OFF
    } else {
        fog > FOG_ON
    };
    state.horns.retain(|v| audio.is_playing(*v));
    if running && state.on && now >= state.next_look {
        state.next_look = now + LOOK_EVERY_S;
        let (dir, share) = sea_round(&env, ears);
        state.by_sea = share >= SEA_SHARE;
        let far = state
            .placed
            .is_none_or(|(from, _, _)| from.distance(ears) > REPLACE_M);
        if state.by_sea && far {
            // The buoy out in the fairway, the horn on the headland off to one side.
            let side = DVec3::new(-dir.z, 0.0, dir.x);
            let flat = DVec3::new(ears.x, ears.y - 1.0, ears.z);
            let buoy = flat + dir * BUOY_M;
            let horn = flat + (dir * 0.6 + side * 0.8).normalize() * HORN_M + DVec3::Y * 25.0;
            state.placed = Some((ears, buoy, horn));
            if !state.buoy.is_none() {
                audio.stop(state.buoy, 4.0);
                state.buoy = VoiceId::NONE;
            }
        }
    }
    let sounding = running && state.on && state.by_sea;
    let Some((_, buoy, horn)) = state.placed.filter(|_| sounding) else {
        if !state.buoy.is_none() {
            audio.stop(state.buoy, 6.0);
            state.buoy = VoiceId::NONE;
        }
        // The horn starts its cycle a few seconds after the fog closes in.
        state.next_horn = now + 4.0;
        return;
    };
    let fs = audio.sample_rate();
    let swell = (0.25 + env.weather.wind.length() / 16.0).clamp(0.0, 1.0);
    if !audio.is_playing(state.buoy) {
        let seed = audio.next_seed();
        state.buoy = audio.play(
            BuoySound::new(fs, seed),
            PlayOptions::at(buoy)
                .range(25.0, 1_600.0)
                .gain_db(-3.0)
                .reverb(0.35)
                .fade_in(3.0)
                .outdoors(),
        );
        if !state.buoy.is_none() {
            cues.write(AudioCue {
                voice: state.buoy,
                position: Some(buoy),
                name: "fog.buoy".into(),
                loudness: 0.1,
            });
        }
    }
    audio.set_param(state.buoy, "swell", swell);
    if now >= state.next_horn {
        state.next_horn = now + HORN_EVERY_S;
        let seed = audio.next_seed();
        let horn_s = horn_sound(fs, seed, &mut recordings, audio.is_offline());
        let id = audio.play_boxed(
            horn_s,
            PlayOptions::at(horn)
                .range(60.0, 6_000.0)
                .gain_db(10.0)
                .reverb(0.5)
                .outdoors(),
        );
        if !id.is_none() {
            state.horns.push(id);
            cues.write(AudioCue {
                voice: id,
                position: Some(horn),
                name: "fog.horn".into(),
                loudness: 0.4,
            });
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
    fn the_horn_drops_to_a_grunt_and_the_buoy_rings_with_the_swell() {
        let fs = 48_000.0;
        let mut horn = FoghornSound::new(fs, 7);
        let mut out = vec![0.0; (fs * 4.0) as usize];
        let n = horn.fill(&mut out);
        assert!((n as f32 / fs - FoghornSound::LEN_S).abs() < 0.05, "{n}");
        let s = |a: f32, b: f32| rms(&out[(a * fs) as usize..(b * fs) as usize]);
        assert!(s(0.5, 2.0) > 0.05, "{}", s(0.5, 2.0));
        assert!(s(3.2, 3.4) < 0.5 * s(0.5, 2.0), "the grunt dies away");
        assert!(
            FoghornSound::shape(2.7).0 < 0.8 * FoghornSound::shape(1.0).0,
            "it drops"
        );

        let ring = |swell: f32| {
            let mut b = BuoySound::new(fs, 3);
            b.set_param("swell", swell);
            let mut x = vec![0.0; (fs * 40.0) as usize];
            b.fill(&mut x);
            assert!(x.iter().all(|v| v.is_finite()));
            rms(&x)
        };
        let (calm, rough) = (ring(0.0), ring(1.0));
        assert!(calm > 1e-3, "{calm}");
        assert!(rough > calm, "{rough} vs {calm}");
    }
}
