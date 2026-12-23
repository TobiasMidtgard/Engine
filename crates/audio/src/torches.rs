//! Torches heard: every burning torch near the ears (the hero's pitch torch in the off hand, a
//! guard's, one stuck in a wall bracket) burns with the soft roar, flutter and resin crackle of
//! an open flame; carried it draws air and roars up, swung it tears through the air with a
//! "woomph", and a torch catching flame goes up with a whoomp.
//!
//! The fire module's lamps (and the RPG's builder props) light a torch's flame with a
//! [`PointLight`] flickering with [`LampFlicker::torch`]: that light is what is followed. Its
//! brightness against the lamp's lumens says how hard the flame burns (a still torch burns
//! low, a carried one flares; the fire module sets the light's range to 0.6 x the square root
//! of the lumens, so the range gives them), and how fast the light moves is how fast the flame
//! goes through the air. A torch's light rising from dark is one catching. A brazier's flame (also lit with the torch flicker) is the hearths'
//! (`hearths.rs`).
//!
//! Recorded takes (`assets/audio/torches.json`): `torch_burn` (a torch burning, close) plays
//! as a crossfaded bed under the synthesis, `torch_swing` as each swing, `torch_light` as a
//! torch catches.
//!
//! A torch going out (its light dark, or gone: burned down, or put out and away) gutters in a
//! few sputters and a resin pop, goes with a breathy fwump (`snuff`) and its embers hiss a
//! moment. A torch thrust into a beast or a man (the RPG's story event `torch_burned`, the
//! one burned the target) flares with a whoomp and sizzles on hair and hide (`sizzle`).

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_render::{LampFlicker, PointLight};

use crate::animal_takes::TakeFile;
use crate::belongings::{Bed, Held, Rec};
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Torches heard within this, m.
pub const REACH_M: f64 = 12.0;
/// At most this many torches heard at once (the nearest).
pub const MAX_HEARD: usize = 6;
/// A torch's flame going faster than this through the air is swung, m/s.
pub const SWING_MPS: f32 = 3.5;
/// A swing heard at most this often per torch, s.
const SWING_GAP_S: f64 = 0.35;
/// How loud a torch burns at 1 m, held still (RMS).
const BURN_RMS: f32 = 0.03;
/// The recorded bed under the synthesis (RMS at full burn), and the synthesis then.
const BED_RMS: f32 = 0.028;
const SYNTH_UNDER: f32 = 0.45;
/// A swing's recorded whoosh, RMS at a full swing.
const SWING_RMS: f32 = 0.04;
/// A torch catching, RMS.
const LIGHT_RMS: f32 = 0.06;
/// A torch going out, its last fwump (RMS).
const OUT_RMS: f32 = 0.03;
/// Hair and hide singed by a torch (RMS).
const SINGE_RMS: f32 = 0.04;

/// Recorded takes (`assets/audio/torches.json`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/torches.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/torches.json: {e}");
                Vec::new()
            })
    })
}

/// Whether a light flickers as a torch's flame does ([`LampFlicker::torch`]).
pub fn is_torch(f: &LampFlicker) -> bool {
    let t = LampFlicker::torch();
    (f.depth - t.depth).abs() < 0.03 && (f.speed - t.speed).abs() < 0.4
}

/// A torch burning. Params: `vigor` (0 out, about 0.6 burning still, 1.1 flaring as it is
/// carried or swung), `speed` (the flame through the air, m/s).
pub struct TorchSound {
    fs: f32,
    rng: Noise,
    vigor: f32,
    s_vigor: f32,
    speed: f32,
    s_speed: f32,
    roar: Biquad,
    body: Biquad,
    swell: Biquad,
    tear: Biquad,
    hiss: Biquad,
    flutter: f32,
    pop_env: f32,
    pop_band: Biquad,
    bed: Option<Bed>,
    scratch: Vec<f32>,
}

impl TorchSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed ^ 0x544f_5243),
            vigor: 0.6,
            s_vigor: 0.6,
            speed: 0.0,
            s_speed: 0.0,
            roar: Biquad::lowpass(fs, 260.0, 0.7),
            body: Biquad::bandpass(fs, 520.0, 0.8),
            swell: Biquad::lowpass(fs, 3.0, 0.7),
            tear: Biquad::bandpass(fs, 300.0, 0.9),
            hiss: Biquad::bandpass(fs, 3_500.0, 0.7),
            flutter: 0.0,
            pop_env: 0.0,
            pop_band: Biquad::bandpass(fs, 3_000.0, 1.2),
            bed: None,
            scratch: Vec::new(),
        }
    }

    /// With recorded burning under the synthesis, where there are takes.
    pub fn with_takes(mut self, burn: Held, seed: u64) -> Self {
        if !burn.is_empty() {
            self.bed = Some(Bed::new(self.fs, burn, 1.2, seed ^ 0x4245_4421));
        }
        self
    }
}

impl Sound for TorchSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "vigor" => self.vigor = value.clamp(0.0, 1.3),
            "speed" => self.speed = value.clamp(0.0, 40.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.06 * fs)).exp();
        let synth = if self.bed.is_some() { SYNTH_UNDER } else { 1.0 };
        for o in out.iter_mut() {
            self.s_vigor += k * (self.vigor - self.s_vigor);
            self.s_speed += k * (self.speed - self.s_speed);
            let g = self.s_vigor;
            let v = self.s_speed;
            // The flame's own breath: a low roar that surges raggedly.
            let swell = 0.6 + self.swell.process(self.rng.white() * 3.0).abs();
            let n = self.rng.white();
            let mut y = (self.roar.process(n) * 1.6 + self.body.process(n) * 0.5) * swell * g;
            y += self.hiss.process(n) * 0.05 * g;
            // Resin popping and spitting.
            if self.rng.chance(5.0 * g / fs) {
                self.pop_env = self.rng.range(0.1, 0.4);
                let hz = self.rng.range(1_800.0, 5_500.0);
                self.pop_band.retune(Biquad::bandpass(fs, hz, 1.4));
            }
            if self.pop_env > 1e-4 {
                y += self.pop_band.process(self.rng.white()) * self.pop_env;
                self.pop_env *= 0.992;
            }
            // Carried and swung, the air tears it into a fluttering roar.
            let rush = ((v - 0.5) / 5.0).clamp(0.0, 1.6).powf(1.5);
            if rush > 1e-4 {
                self.flutter += (11.0 + 1.5 * v) / fs;
                if self.flutter >= 1.0 {
                    self.flutter -= 1.0;
                }
                let am = 0.5 + 0.5 * (self.flutter * std::f32::consts::TAU).sin();
                y += self.tear.process(self.rng.white()) * rush * 1.4 * am * g.max(0.3);
            }
            *o = y * BURN_RMS * 18.0 * synth;
        }
        if let Some(bed) = &mut self.bed {
            let gain = BED_RMS * self.s_vigor * (1.0 + 0.6 * (self.s_speed / 5.0).min(1.0));
            self.scratch.resize(out.len(), 0.0);
            self.scratch.fill(0.0);
            bed.fill(&mut self.scratch, gain);
            for (o, b) in out.iter_mut().zip(&self.scratch) {
                *o += b;
            }
        }
        out.len()
    }
}

/// A torch swung (`full`: 0..1 how hard): the flame tearing past.
pub(crate) fn swing_sound(fs: f32, seed: u64, full: f32, rec: &mut Rec) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5357_4e47));
    if !rec.take(&mut f, "torch_swing", 0.0, SWING_RMS * full, 0.9) {
        f.whoosh(0.0, 0.4, 420.0, 180.0, 0.35 * full);
        f.burst(0.03, 0.3, Biquad::lowpass(fs, 600.0, 0.7), 0.25 * full, 0.3);
    }
    f.last(0.9);
    f
}

/// A torch catching flame: a soft whoomp as the resin takes.
pub(crate) fn light_sound(fs: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4c49_4748));
    if !rec.take(&mut f, "torch_light", 0.0, LIGHT_RMS, 1.5) {
        f.whoosh(0.0, 0.6, 200.0, 520.0, 0.3);
        f.burst(0.05, 0.8, Biquad::lowpass(fs, 400.0, 0.7), 0.2, 0.2);
    }
    f.last(1.5);
    f
}

/// A torch going out: the flame guttering in sputters and a resin pop, a breathy fwump as it
/// goes, the embers hissing a moment.
pub(crate) fn out_sound(fs: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4f55_5447));
    let mut t = 0.0;
    let sputters = rng.range(3.0, 5.0) as usize;
    for k in 0..sputters {
        f.burst(
            t,
            rng.range(0.05, 0.1),
            Biquad::lowpass(fs, rng.range(500.0, 900.0), 0.7),
            0.12 * (1.0 - 0.15 * k as f32),
            0.01,
        );
        t += rng.range(0.07, 0.16);
    }
    f.strike(
        rng.range(0.05, t),
        0.0008,
        0.1,
        crate::foley::modes(fs, rng.range(1_100.0, 1_600.0), &[(1.0, 0.01, 1.0)]),
    );
    if !rec.take(&mut f, "snuff", t, OUT_RMS, 0.8) {
        f.whoosh(t, 0.35, 320.0, 120.0, 0.2);
    }
    let h = f.burst(t + 0.1, 0.7, Biquad::highpass(fs, 3_000.0, 0.7), 0.015, 0.2);
    h.grains = 0.3;
    f.last(t + 1.0);
    f
}

/// A torch thrust into a body: the flame flaring with a whoomp, hair and hide sizzling.
pub(crate) fn burn_sound(fs: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4255_524e));
    if !rec.take(&mut f, "torch_swing", 0.0, SWING_RMS * 0.6, 0.5) {
        f.whoosh(0.0, 0.3, 260.0, 480.0, 0.25);
    }
    if !rec.take(&mut f, "sizzle", 0.05, SINGE_RMS, 0.9) {
        let s = f.burst(0.05, 0.8, Biquad::highpass(fs, 2_500.0, 0.7), 0.05, 0.02);
        s.grains = 0.6;
    }
    f.last(1.1);
    f
}

/// One torch heard.
struct Heard {
    id: VoiceId,
    last: DVec3,
    /// The brightest its light has been, lm.
    brightest: f32,
    last_swing: f64,
    /// Whether it burns with the recordings.
    recorded: bool,
}

#[derive(Default)]
pub(crate) struct Torches {
    heard: HashMap<Entity, Heard>,
    /// Every torch light lately seen: lit, when.
    lit: HashMap<Entity, (bool, f64)>,
    /// When torches burning modelled next look for the recordings, s.
    next_takes: f64,
}

/// Burning torches heard (`PostUpdate`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn torch_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    lights: Query<(
        Entity,
        &GlobalTransform,
        &PointLight,
        &LampFlicker,
        Option<&Name>,
    )>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<Torches>,
) {
    let enabled = audio.is_running() && settings.torches;
    if !enabled {
        for (_, h) in state.heard.drain() {
            audio.stop(h.id, 0.3);
        }
        state.lit.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().max(1e-4) as f64;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let named_brazier = |e: Entity| {
        let mut at = Some(e);
        for _ in 0..3 {
            let Some(x) = at else { break };
            if names
                .get(x)
                .is_ok_and(|n| n.as_str().to_ascii_lowercase().contains("brazier"))
            {
                return true;
            }
            at = parents.get(x).ok().map(|p| p.parent());
        }
        false
    };
    // Every torch light: one rising from dark near the ears is catching.
    let mut caught: Vec<DVec3> = Vec::new();
    let mut outs: Vec<DVec3> = Vec::new();
    let mut near: Vec<(f64, Entity, DVec3, f32)> = Vec::new();
    for (e, t, l, f, n) in &lights {
        let brazier = n.is_some_and(|n| n.as_str().to_ascii_lowercase().contains("brazier"));
        if !is_torch(f) || brazier {
            continue;
        }
        let at = t.translation();
        let d = at.distance(ears);
        let lit = l.intensity_lm > 1.0;
        let was = state.lit.insert(e, (lit, now));
        if !lit && d < REACH_M && was.is_some_and(|w| w.0) {
            outs.push(at);
        }
        if !lit || d >= REACH_M {
            continue;
        }
        // The lamp's lumens from the light's range (unclamped below 14 m); unknown, the
        // light's lumens go in negated.
        let lumens = if l.range < 13.9 {
            (l.range / 0.6).powi(2)
        } else {
            0.0
        };
        let burn = if lumens > 1.0 {
            l.intensity_lm / lumens
        } else {
            -l.intensity_lm
        };
        // Lit since it was last seen dark, or a new light still barely burning.
        let rising = match was {
            Some(w) => !w.0,
            None => (0.0..0.15).contains(&burn),
        };
        if rising {
            caught.push(at);
        }
        near.push((d, e, at, burn));
    }
    state.lit.retain(|_, w| now - w.1 < 1.0);
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MAX_HEARD);
    near.retain(|x| !named_brazier(x.1));

    // Torches lit before the recordings loaded hand over to recorded ones once they have.
    if now >= state.next_takes && state.heard.values().any(|h| !h.recorded) {
        state.next_takes = now + 2.0;
        if !Held::gather(&mut recordings, wait, "torch_burn").is_empty() {
            state.heard.retain(|_, h| {
                if !h.recorded {
                    audio.stop(h.id, 0.6);
                }
                h.recorded
            });
        }
    }
    let mut swings: Vec<(DVec3, f32)> = Vec::new();
    let keep: Vec<Entity> = near.iter().map(|x| x.1).collect();
    // `burn`: the flame's vigor where the lumens are known, else minus the light's lumens.
    for &(_, e, at, burn) in &near {
        let h = match state.heard.get_mut(&e) {
            Some(h) => h,
            None => {
                let seed = audio.next_seed();
                let takes = Held::gather(&mut recordings, wait, "torch_burn");
                let recorded = !takes.is_empty();
                let id = audio.play_boxed(
                    Box::new(TorchSound::new(fs, seed).with_takes(takes, seed)),
                    PlayOptions::at(at)
                        .range(1.0, REACH_M as f32)
                        .follow(e)
                        .reverb(0.15)
                        .fade_in(0.6),
                );
                if id.is_none() {
                    continue;
                }
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: "torch.burn".into(),
                    loudness: 0.05,
                });
                state.heard.entry(e).or_insert(Heard {
                    id,
                    last: at,
                    brightest: burn.abs(),
                    last_swing: f64::NEG_INFINITY,
                    recorded,
                })
            }
        };
        let speed = ((at - h.last).length() / dt) as f32;
        // A jump (a teleport, a torch handed over) is not a swing.
        let speed = if speed > 40.0 { 0.0 } else { speed };
        h.last = at;
        let vigor = if burn >= 0.0 {
            burn.min(1.2)
        } else {
            // Unknown lumens: the brightest it has been is a flaring torch, about 1.1 of them.
            h.brightest = (h.brightest * (1.0 - 0.02 * dt as f32)).max(-burn);
            (-1.1 * burn / h.brightest.max(1.0)).clamp(0.0, 1.2)
        };
        audio.set_param(h.id, "vigor", vigor);
        audio.set_param(h.id, "speed", speed);
        if speed > SWING_MPS && now - h.last_swing > SWING_GAP_S {
            h.last_swing = now;
            swings.push((at, ((speed - SWING_MPS) / 6.0 + 0.4).min(1.0)));
        }
    }
    state.heard.retain(|e, h| {
        if keep.contains(e) {
            return true;
        }
        // Gone while burning near the ears: burned down, or put out and away.
        if lights.get(*e).is_err() && h.last.distance(ears) < REACH_M {
            outs.push(h.last);
        }
        audio.stop(h.id, 0.4);
        false
    });
    for (at, full, name, loud) in swings
        .into_iter()
        .map(|(at, full)| (at, full, "torch.swing", 0.1))
        .chain(caught.into_iter().map(|at| (at, 1.0, "torch.light", 0.1)))
        .chain(outs.into_iter().map(|at| (at, 1.0, "torch.out", 0.05)))
    {
        let seed = audio.next_seed();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait,
            rng: Noise::new(seed ^ 0x5245_4321),
        };
        let f = match name {
            "torch.swing" => swing_sound(fs, seed, full, &mut rec),
            "torch.out" => out_sound(fs, seed, &mut rec),
            _ => light_sound(fs, seed, &mut rec),
        };
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at).range(1.0, REACH_M as f32).reverb(0.15),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: loud,
            });
        }
    }
}

/// Torches thrust into beasts and men heard (the RPG's `torch_burned`).
pub(crate) fn torch_burns(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<engine_world::StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.torches {
        stories.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for s in stories.read() {
        if s.kind != "torch_burned" {
            continue;
        }
        let Some(at) = s
            .target
            .or(s.actor)
            .and_then(|e| places.get(e).ok())
            .map(|t| t.translation() + DVec3::Y * 1.0)
        else {
            continue;
        };
        if at.distance(ears) >= REACH_M * 2.0 {
            continue;
        }
        let seed = audio.next_seed();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait,
            rng: Noise::new(seed ^ 0x5349_5a5a),
        };
        let f = burn_sound(fs, seed, &mut rec);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.0, 2.0 * REACH_M as f32)
                .reverb(0.15),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "torch.burned".into(),
                loudness: 0.15,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    fn render(s: &mut TorchSound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        s.fill(&mut out);
        out
    }

    #[test]
    fn a_torch_roars_up_as_it_flares_and_is_swung() {
        let mut still = TorchSound::new(FS, 3);
        still.set_param("vigor", 0.6);
        let quiet = rms(&render(&mut still, 2.0)[(FS as usize)..]);
        let mut swung = TorchSound::new(FS, 3);
        swung.set_param("vigor", 1.1);
        swung.set_param("speed", 7.0);
        let loud = rms(&render(&mut swung, 2.0)[(FS as usize)..]);
        assert!(quiet > 0.004 && quiet < 0.08, "{quiet}");
        assert!(loud > quiet * 2.0, "{quiet} {loud}");
        let mut out = TorchSound::new(FS, 3);
        out.set_param("vigor", 0.0);
        let gone = rms(&render(&mut out, 2.0)[(FS as usize)..]);
        assert!(gone < quiet * 0.05, "{gone}");
    }

    #[test]
    fn a_torch_going_out_and_one_burning_a_beast_are_heard_and_none_clip() {
        let mut recordings = Recordings::default();
        for k in 0..2 {
            let mut rec = Rec {
                recordings: &mut recordings,
                wait: false,
                rng: Noise::new(5),
            };
            let mut f = if k == 0 {
                out_sound(FS, 7, &mut rec)
            } else {
                burn_sound(FS, 7, &mut rec)
            };
            let mut buf = vec![0.0f32; (2.5 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(
                n > (0.5 * FS) as usize && peak > 0.01 && peak < 0.99,
                "{k}: {n} {peak}"
            );
        }
    }

    #[test]
    fn only_a_torch_flicker_is_a_torch() {
        assert!(is_torch(&LampFlicker::torch().with_seed(9)));
        assert!(!is_torch(&LampFlicker::lantern()));
        assert!(!is_torch(&LampFlicker::candle()));
        assert!(!is_torch(&LampFlicker::hearth()));
    }
}
