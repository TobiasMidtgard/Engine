//! A great spell's tell on the ground, heard (magic's `tells.rs`: the marks a magus draws
//! where a meteor, a rain of fire, a prison or a wall will land while it still gathers it).
//!
//! The eye has the ring the size of the harm and the count growing to meet it, beating
//! faster as it nears. The ear now has the same where the marks lie: a low thrum under the
//! marked ground that climbs as the count grows, beating with it ([`BEAT_HZ`], as the marks
//! do), and a thin rising shimmer over it in the last of the gathering, so a magus's meteor
//! is heard coming from behind as well as seen. When the cast leaves (the marks flash out)
//! the thrum stops dead under what lands, which has its own sound; when it breaks in the
//! caster's hands it sags and fizzles out.
//!
//! The marks are found by name ("Spell tell"): the pieces of one tell are spawned together
//! on one spot. How far the gathering is comes from the pieces' sizes: the count's scale is
//! the share gathered (`tells::count_at`), the edge's is 1 and the ground's and curtain's are
//! the footprint's (at least `tells::MIN_M`, 1.2 m), so the smallest is the count.
//!
//! Setting `spells`; heard within [`TELL_M`]; the nearest [`MOST_TELLS`].

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::dsp::{Biquad, Noise};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// The marks' beat when the gathering starts and when the spell leaves, Hz (magic's
/// `tells::BEAT_HZ`).
pub const BEAT_HZ: [f32; 2] = [1.5, 7.0];
/// Pieces this near each other, spawned in one frame, are one tell, m.
pub const ONE_TELL_M: f64 = 0.6;
/// A count that has met the edge: the spell has left.
pub const LEFT_FROM: f32 = 0.97;
/// A count that stops growing for this long has broken, s.
pub const STALLED_S: f64 = 0.2;
/// Heard within, m; the nearest this many.
pub const TELL_M: f32 = 40.0;
pub const MOST_TELLS: usize = 4;

/// The thrum of one tell: params `done` (0..1, the share gathered) and `end` (1: the spell
/// left, gone at once; 2: it broke, sagging away).
pub struct TellSound {
    fs: f32,
    rng: Noise,
    done: f32,
    shown: f32,
    end: f32,
    since_end: f32,
    phase: [f32; 3],
    beat: f32,
    rumble: Biquad,
    shimmer: Biquad,
    gain: f32,
}

impl TellSound {
    pub fn new(fs: f32, seed: u64, done: f32) -> Self {
        Self {
            fs,
            rng: Noise::new(seed | 1),
            done,
            shown: done,
            end: 0.0,
            since_end: 0.0,
            phase: [0.0; 3],
            beat: 0.0,
            rumble: Biquad::lowpass(fs, 180.0, 0.7),
            shimmer: Biquad::bandpass(fs, 3_200.0, 2.0),
            gain: 0.0,
        }
    }
}

impl Sound for TellSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "done" => self.done = value.clamp(0.0, 1.0),
            "end" => self.end = value,
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let ease = 1.0 - (-1.0 / (0.06 * fs)).exp();
        let rise = 1.0 - (-1.0 / (0.15 * fs)).exp();
        for (i, o) in out.iter_mut().enumerate() {
            self.shown += (self.done - self.shown) * ease;
            let k = self.shown;
            // Gone: at once when it left (a few ms so it doesn't click), sagging when it broke.
            let (fade, sag) = if self.end >= 2.0 {
                self.since_end += 1.0 / fs;
                (
                    1.0 - self.since_end / 0.45,
                    1.0 - 0.5 * (self.since_end / 0.45),
                )
            } else if self.end >= 1.0 {
                self.since_end += 1.0 / fs;
                (1.0 - self.since_end / 0.03, 1.0)
            } else {
                (1.0, 1.0)
            };
            if fade <= 0.0 {
                return i;
            }
            self.gain += (fade - self.gain) * rise;
            // The thrum: two low tones a fifth apart climbing an octave over the gathering.
            let hz = (55.0 + 55.0 * k * k) * sag;
            let mut y = 0.0;
            for (j, (mult, amp)) in [(1.0, 0.5), (1.5, 0.25), (2.01, 0.15)].iter().enumerate() {
                self.phase[j] = (self.phase[j] + hz * mult / fs).fract();
                y += (self.phase[j] * std::f32::consts::TAU).sin() * amp;
            }
            y += self.rumble.process(self.rng.white()) * (0.6 + 0.8 * k);
            // Beating with the marks: each beat swells and falls.
            let bhz = BEAT_HZ[0] + (BEAT_HZ[1] - BEAT_HZ[0]) * k * k;
            self.beat = (self.beat + bhz / fs).fract();
            let pulse = (-self.beat * 6.0).exp();
            y *= 0.35 + 0.65 * pulse;
            // The shimmer over the last of it.
            let hi = ((k - 0.55) / 0.45).clamp(0.0, 1.0);
            y += self.shimmer.process(self.rng.white()) * 0.25 * hi * hi * (0.6 + 0.4 * pulse);
            *o = (1.6 * y * (0.45 + 0.55 * k)).tanh() * 0.4 * self.gain;
        }
        out.len()
    }
}

#[derive(Debug, Clone)]
struct Tell {
    parts: Vec<Entity>,
    at: DVec3,
    done: f32,
    grew_at: f64,
    voice: VoiceId,
}

/// The tells on the ground now.
#[derive(Resource, Default)]
pub struct Tells {
    tells: Vec<Tell>,
    played: u64,
}

impl Tells {
    /// How many tells are heard now, and their shares gathered (tests).
    pub fn heard(&self) -> Vec<f32> {
        self.tells
            .iter()
            .filter(|t| !t.voice.is_none())
            .map(|t| t.done)
            .collect()
    }
}

/// Tells found, followed and heard (`Update`).
pub(crate) fn tell_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    named: Query<(Entity, &Name), Added<Name>>,
    pieces: Query<&Transform>,
    mut state: ResMut<Tells>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    // New pieces: with a tell begun this frame on their spot, or a new one.
    let mut fresh: Vec<usize> = Vec::new();
    for (e, n) in &named {
        if n.as_str() != "Spell tell" {
            continue;
        }
        let Ok(t) = pieces.get(e) else { continue };
        let p = t.translation;
        match fresh
            .iter()
            .copied()
            .find(|&i| st.tells[i].at.with_y(p.y).distance(p) < ONE_TELL_M)
        {
            Some(i) => st.tells[i].parts.push(e),
            None => {
                st.tells.push(Tell {
                    parts: vec![e],
                    at: p,
                    done: 0.0,
                    grew_at: now,
                    voice: VoiceId::NONE,
                });
                fresh.push(st.tells.len() - 1);
            }
        }
    }
    let running = audio.is_running() && settings.spells;
    let ears = audio.listener_position();
    // Follow each: where it lies, how far gathered; gone, left or broken.
    let mut ended: Vec<(VoiceId, f32)> = Vec::new();
    st.tells.retain_mut(|t| {
        let live: Vec<&Transform> = t.parts.iter().filter_map(|&e| pieces.get(e).ok()).collect();
        let Some(first) = live.first() else {
            // All gone: it left if it had nearly met the edge, else it broke.
            ended.push((t.voice, if t.done >= 0.9 { 1.0 } else { 2.0 }));
            return false;
        };
        t.at = first.translation;
        let done = live
            .iter()
            .map(|p| p.scale.x)
            .fold(f32::INFINITY, f32::min)
            .clamp(0.0, 1.0);
        if done > t.done + 1e-4 {
            t.grew_at = now;
        }
        t.done = t.done.max(done);
        if t.done >= LEFT_FROM {
            ended.push((t.voice, 1.0));
            return false;
        }
        if now - t.grew_at > STALLED_S && !t.voice.is_none() {
            // Not growing: broken (its marks thin where they lie).
            ended.push((t.voice, 2.0));
            t.voice = VoiceId::NONE;
        }
        true
    });
    for (v, how) in ended {
        if !v.is_none() {
            audio.set_param(v, "end", how);
        }
    }
    if !running {
        for t in &mut st.tells {
            if !t.voice.is_none() {
                audio.stop(t.voice, 0.1);
                t.voice = VoiceId::NONE;
            }
        }
        return;
    }
    // The nearest growing ones are heard.
    let mut order: Vec<(f64, usize)> = st
        .tells
        .iter()
        .enumerate()
        .filter(|(_, t)| now - t.grew_at <= STALLED_S)
        .map(|(i, t)| (t.at.distance(ears), i))
        .filter(|(d, _)| *d < f64::from(TELL_M))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let heard: Vec<usize> = order.iter().take(MOST_TELLS).map(|o| o.1).collect();
    let fs = audio.sample_rate();
    for (i, t) in st.tells.iter_mut().enumerate() {
        if heard.contains(&i) {
            if t.voice.is_none() {
                st.played += 1;
                let seed = 0x5445_4c4c ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let s = TellSound::new(fs, seed, t.done);
                t.voice = audio.play(
                    s,
                    PlayOptions::at(t.at + DVec3::Y * 0.3)
                        .range(3.0, TELL_M)
                        .reverb(0.2)
                        .fade_in(0.1),
                );
                if !t.voice.is_none() {
                    cues.write(AudioCue {
                        voice: t.voice,
                        position: Some(t.at),
                        name: "spell.tell".into(),
                        loudness: 0.5,
                    });
                }
            } else {
                audio.set_param(t.voice, "done", t.done);
                audio.set_position(t.voice, t.at + DVec3::Y * 0.3, Vec3::ZERO);
            }
        } else if !t.voice.is_none() {
            audio.stop(t.voice, 0.2);
            t.voice = VoiceId::NONE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(ends: Option<f32>) -> Vec<f32> {
        let fs = 48_000.0;
        let mut s = TellSound::new(fs, 3, 0.0);
        let mut all = Vec::new();
        for k in 0..40 {
            s.set_param("done", k as f32 / 40.0);
            let mut buf = vec![0.0; 2_400];
            let n = s.fill(&mut buf);
            all.extend_from_slice(&buf[..n]);
        }
        if let Some(e) = ends {
            s.set_param("end", e);
            let mut buf = vec![0.0; 48_000];
            let n = s.fill(&mut buf);
            assert!(n < 48_000, "it ends");
            all.extend_from_slice(&buf[..n]);
        }
        all
    }

    #[test]
    fn a_tell_grows_louder_as_it_gathers_and_ends_when_told() {
        let x = render(None);
        let rms = |a: &[f32]| (a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32).sqrt();
        let (early, late) = (rms(&x[..12_000]), rms(&x[x.len() - 12_000..]));
        assert!(early > 1e-3 && late > early * 1.5, "{early} {late}");
        assert!(x.iter().all(|v| v.abs() < 0.9));
        let left = render(Some(1.0)).len();
        let broke = render(Some(2.0)).len();
        assert!(left < broke, "{left} {broke}");
    }
}
