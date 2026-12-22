//! The RPG's special arrows, heard (its `archery`: the plain shot, the draw and the landing
//! are `shots.rs`'s):
//!
//! * **Whistling**: its hollow head howls as it flies, a rising, wavering whistle louder and
//!   higher the faster it goes (pitched up and down by its speed past you), and stops dead
//!   where it lands.
//! * **Fire**: its burning head flutters and roars as the wind tears at it in flight, and
//!   crackles softly where it sticks until it burns out.
//! * **Water**: its bulb bursts where it hits with a pop, a splash and drops pattering down.
//!
//! The game tells them apart only by name (its arrows are `"<kind> arrows arrow"`, a fire
//! arrow's flame a child with a `PointLight`), so they are followed by their transforms: a
//! whistling arrow howls while it moves, a fire arrow burns while its light lasts, and a water
//! arrow that vanishes while still flying has burst.

use std::collections::HashMap;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_render::PointLight;

use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Faster than this an arrow is flying, m/s.
const FLYING_MPS: f32 = 4.0;
/// Most special arrows followed at once.
const MOST: usize = 12;
/// A whistling arrow heard within this, m.
pub const WHISTLE_M: f32 = 220.0;
/// A fire arrow heard within this, m.
pub const FLAME_M: f32 = 35.0;
/// A water arrow's burst heard within this, m.
pub const BURST_M: f32 = 40.0;

/// Which special arrow, by the game's name for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    Whistling,
    Fire,
    Water,
}

impl Special {
    pub fn of(name: &str) -> Option<Special> {
        if !name.ends_with("arrow") {
            return None;
        }
        let first = name.split_whitespace().next()?;
        Some(match first {
            "Whistling" => Special::Whistling,
            "Fire" => Special::Fire,
            "Water" => Special::Water,
            _ => return None,
        })
    }
}

/// A whistling arrow's howl: a hollow head's tone that rises with the speed, wavering as the
/// shaft flexes, with the breath of the air through it. Live (`speed`, m/s).
pub struct WhistleSound {
    fs: f32,
    rng: Noise,
    speed: f32,
    s_speed: f32,
    phase: f32,
    wobble: f32,
    wobble_hz: f32,
    breath: Biquad,
    retune_in: u32,
    pitch: f32,
}

impl WhistleSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x5748_4953);
        Self {
            fs,
            speed: 0.0,
            s_speed: 0.0,
            phase: 0.0,
            wobble: 0.0,
            wobble_hz: rng.range(6.0, 10.0),
            breath: Biquad::bandpass(fs, 2_000.0, 7.0),
            retune_in: 0,
            pitch: rng.range(0.92, 1.08),
            rng,
        }
    }

    fn hz(&self) -> f32 {
        (650.0 + 30.0 * self.s_speed) * self.pitch
    }
}

impl Sound for WhistleSound {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.speed = value.clamp(0.0, 150.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.03 * fs)).exp();
        for o in out.iter_mut() {
            self.s_speed += k * (self.speed - self.s_speed);
            if self.retune_in == 0 {
                self.breath.retune(Biquad::bandpass(fs, self.hz(), 7.0));
                self.retune_in = 128;
            }
            self.retune_in -= 1;
            self.wobble += self.wobble_hz / fs;
            if self.wobble >= 1.0 {
                self.wobble -= 1.0;
            }
            let vib = 1.0 + 0.025 * (self.wobble * std::f32::consts::TAU).sin();
            self.phase += self.hz() * vib / fs;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let loud = ((self.s_speed - 8.0).max(0.0) / 35.0).powi(2).min(1.4);
            let p = self.phase * std::f32::consts::TAU;
            let tone = p.sin() + 0.18 * (2.0 * p).sin();
            let breath = self.breath.process(self.rng.white()) * 2.5;
            *o = loud * (0.22 * tone * (0.85 + 0.15 * vib) + 0.12 * breath);
        }
        out.len()
    }
}

/// A fire arrow's flame: a soft breath and crackle, torn into a fluttering roar by the wind
/// while it flies. Live (`speed`, m/s).
pub struct FlameSound {
    fs: f32,
    rng: Noise,
    speed: f32,
    s_speed: f32,
    breath: Biquad,
    swell: Biquad,
    tear: Biquad,
    flutter: f32,
    pop_env: f32,
    pop_band: Biquad,
}

impl FlameSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed ^ 0x464c_414d),
            speed: 0.0,
            s_speed: 0.0,
            breath: Biquad::lowpass(fs, 320.0, 0.7),
            swell: Biquad::lowpass(fs, 3.0, 0.7),
            tear: Biquad::bandpass(fs, 260.0, 0.9),
            flutter: 0.0,
            pop_env: 0.0,
            pop_band: Biquad::bandpass(fs, 3_000.0, 1.2),
        }
    }
}

impl Sound for FlameSound {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.speed = value.clamp(0.0, 150.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.05 * fs)).exp();
        for o in out.iter_mut() {
            self.s_speed += k * (self.speed - self.s_speed);
            let v = self.s_speed;
            let swell = 0.7 + self.swell.process(self.rng.white() * 3.0).abs();
            let mut y = self.breath.process(self.rng.white()) * 0.5 * swell;
            // Crackling.
            if self.rng.chance(7.0 / fs) {
                self.pop_env = self.rng.range(0.06, 0.24);
                let hz = self.rng.range(1_500.0, 5_000.0);
                self.pop_band.retune(Biquad::bandpass(fs, hz, 1.2));
            }
            if self.pop_env > 1e-4 {
                y += self.pop_band.process(self.rng.white()) * self.pop_env;
                self.pop_env *= 0.993;
            }
            // Torn by the wind in flight.
            let rush = (v / 35.0).powi(2).min(1.5);
            if rush > 1e-4 {
                self.flutter += (14.0 + 0.25 * v) / fs;
                if self.flutter >= 1.0 {
                    self.flutter -= 1.0;
                }
                let am = 0.55 + 0.45 * (self.flutter * std::f32::consts::TAU).sin();
                y += self.tear.process(self.rng.white()) * rush * 0.9 * am;
            }
            *o = y;
        }
        out.len()
    }
}

/// A water arrow's bulb bursting: a pop, a splash and drops pattering down.
pub(crate) fn burst_sound(fs: f32, seed: u64) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4255_5253));
    let mut rng = Noise::new(seed | 1);
    f.burst(0.0, 0.008, Biquad::highpass(fs, 2_200.0, 0.7), 0.35, 0.05);
    f.strike(
        0.0,
        0.0008,
        0.3,
        modes(
            fs,
            rng.range(800.0, 1_100.0),
            &[(1.0, 0.03, 1.0), (2.2, 0.015, 0.4)],
        ),
    );
    f.burst(0.003, 0.12, Biquad::lowpass(fs, 450.0, 0.7), 0.25, 0.08);
    let b = f.burst(0.005, 0.28, Biquad::bandpass(fs, 1_800.0, 0.6), 0.3, 0.06);
    b.grains = 0.5;
    for _ in 0..12 {
        let at = rng.range(0.08, 0.65);
        let a = rng.range(0.03, 0.09);
        let hz = rng.range(2_500.0, 5_500.0);
        f.burst(at, 0.006, Biquad::bandpass(fs, hz, 1.5), a, 0.1);
        f.strike(
            at,
            0.0005,
            a * 0.5,
            modes(fs, rng.range(900.0, 1_600.0), &[(1.0, 0.02, 1.0)]),
        );
    }
    f.last(0.8);
    f
}

struct Followed {
    kind: Special,
    at: DVec3,
    vel: Vec3,
    voice: Option<VoiceId>,
    flew: bool,
}

/// Special arrows being followed.
#[derive(Resource, Default)]
pub struct Arrows {
    followed: HashMap<Entity, Followed>,
    played: u64,
}

/// Special arrows, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn arrow_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    named: Query<(Entity, &Name), Added<Name>>,
    bodies: Query<&Transform>,
    flames: Query<&ChildOf, With<PointLight>>,
    mut state: ResMut<Arrows>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !settings.special_arrows || !audio.is_running() {
        for (_, f) in st.followed.drain() {
            if let Some(v) = f.voice {
                audio.stop(v, 0.05);
            }
        }
        return;
    }
    for (e, name) in &named {
        if st.followed.len() >= MOST {
            break;
        }
        let (Some(kind), Ok(t)) = (Special::of(name.as_str()), bodies.get(e)) else {
            continue;
        };
        st.followed.insert(
            e,
            Followed {
                kind,
                at: t.translation,
                vel: Vec3::ZERO,
                voice: None,
                flew: false,
            },
        );
    }
    let dt = time.delta_secs();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let burning: Vec<Entity> = flames.iter().map(|c| c.parent()).collect();
    let mut bursts: Vec<DVec3> = Vec::new();
    let mut started: Vec<(VoiceId, DVec3, &'static str, f32)> = Vec::new();
    st.followed.retain(|e, f| {
        let Ok(t) = bodies.get(*e) else {
            if let Some(v) = f.voice {
                audio.stop(v, 0.03);
            }
            // A water arrow gone in flight: its bulb burst where it hit.
            if f.kind == Special::Water && f.vel.length() > FLYING_MPS {
                bursts.push(f.at + (f.vel * dt.max(1.0 / 60.0)).as_dvec3());
            }
            return false;
        };
        if dt > 0.0 {
            let v = ((t.translation - f.at) / f64::from(dt)).as_vec3();
            f.vel = f.vel.lerp(v, 0.6);
        }
        f.at = t.translation;
        let speed = f.vel.length();
        let flying = speed > FLYING_MPS;
        f.flew |= flying;
        let near = f.at.distance(ears);
        match f.kind {
            Special::Whistling => {
                if flying && f.voice.is_none() && near < f64::from(WHISTLE_M) {
                    st.played += 1;
                    let v = audio.play(
                        WhistleSound::new(fs, st.played),
                        PlayOptions::at(f.at).range(4.0, WHISTLE_M).outdoors(),
                    );
                    if !v.is_none() {
                        f.voice = Some(v);
                        started.push((v, f.at, "arrow.whistle", 0.5));
                    }
                }
                if let Some(v) = f.voice {
                    audio.set_param(v, "speed", speed);
                    audio.set_position(v, f.at, f.vel);
                    if !flying {
                        audio.stop(v, 0.03);
                        f.voice = None;
                        return false;
                    }
                }
                // Lying still and never heard flying: nothing to follow.
                !(f.flew && !flying)
            }
            Special::Fire => {
                let lit = burning.contains(e);
                if lit && f.voice.is_none() && near < f64::from(FLAME_M) {
                    st.played += 1;
                    let v = audio.play(
                        FlameSound::new(fs, st.played),
                        PlayOptions::at(f.at).range(2.0, FLAME_M).outdoors(),
                    );
                    if !v.is_none() {
                        f.voice = Some(v);
                        started.push((v, f.at, "arrow.flame", 0.2));
                    }
                }
                if let Some(v) = f.voice {
                    audio.set_param(v, "speed", speed);
                    audio.set_position(v, f.at, f.vel);
                    if !lit || near > f64::from(FLAME_M) * 1.2 {
                        audio.stop(v, 0.4);
                        f.voice = None;
                    }
                }
                lit
            }
            Special::Water => true,
        }
    });
    for at in bursts {
        if at.distance(ears) > f64::from(BURST_M) {
            continue;
        }
        st.played += 1;
        let v = audio.play(
            burst_sound(fs, st.played),
            PlayOptions::at(at).range(1.5, BURST_M).reverb(0.25),
        );
        if !v.is_none() {
            started.push((v, at, "arrow.burst", 0.3));
        }
    }
    for (voice, at, name, loudness) in started {
        cues.write(AudioCue {
            voice,
            position: Some(at),
            name: name.into(),
            loudness,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn arrows_are_known_by_their_names() {
        assert_eq!(
            Special::of("Whistling arrows arrow"),
            Some(Special::Whistling)
        );
        assert_eq!(Special::of("Fire arrows arrow"), Some(Special::Fire));
        assert_eq!(Special::of("Water arrows arrow"), Some(Special::Water));
        assert_eq!(Special::of("Arrows arrow"), None);
        assert_eq!(Special::of("Fire pit"), None);
    }

    #[test]
    fn a_whistle_howls_only_in_flight_and_a_flame_roars_in_the_wind() {
        let mut w = WhistleSound::new(48_000.0, 1);
        let mut buf = vec![0.0f32; 12_000];
        w.set_param("speed", 0.0);
        w.fill(&mut buf);
        assert!(rms(&buf) < 1e-4);
        w.set_param("speed", 55.0);
        w.fill(&mut buf);
        w.fill(&mut buf);
        let loud = rms(&buf);
        assert!(loud > 0.05 && loud < 0.5, "{loud}");
        let mut f = FlameSound::new(48_000.0, 2);
        f.fill(&mut buf);
        let still = rms(&buf);
        f.set_param("speed", 50.0);
        f.fill(&mut buf);
        f.fill(&mut buf);
        let flying = rms(&buf);
        assert!(still > 1e-3 && flying > still * 2.0, "{still} {flying}");
        let mut b = burst_sound(48_000.0, 3);
        let mut out = vec![0.0f32; 48_000];
        let n = b.fill(&mut out);
        assert!(n < out.len());
        let p = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(p > 0.05 && p < 1.2, "{p}");
    }
}
