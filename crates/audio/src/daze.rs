//! Going down: when the player is beaten (the RPG's `defeated` story event, its target near
//! the ears), the world they hear goes with them. The body hits the ground; then the world
//! drains away to a dull murmur, far off, while a high ringing fills the ears and the heart is
//! heard thudding, slowing. When they come to, a sharp breath in and the world returns. A death
//! leaves the world muffled, the heart slowing to nothing, until the game moves on (the ears
//! jump elsewhere: a save loaded) or [`DEAD_HOLD_S`] passes.
//!
//! Coming round robbed (`robbed`) and woken sleeping rough (`woken`) are heard here too.
//!
//! The timing follows the game's own (`games/rpg` `down.rs`): the screen darkens over
//! [`DARKEN_S`], holds dark on where they woke for [`HOLD_S`], and clears over [`CLEAR_S`].
//! The muffling is the mixer's daze ([`Audio::set_daze`]: world buses only, so the ringing,
//! the heart, music and voices stay clear).

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::aftermath::Aftermath;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// The screen darkens this long, seconds.
pub const DARKEN_S: f64 = 2.2;
/// It holds dark this long, seconds.
pub const HOLD_S: f64 = 3.4;
/// It clears this long, seconds.
pub const CLEAR_S: f64 = 1.8;
/// A death's muffling holds at most this long, seconds.
pub const DEAD_HOLD_S: f64 = 120.0;
/// The one beaten is the player if this near the ears, meters (a third-person camera).
const PLAYER_M: f64 = 8.0;
/// Ears moving further than this in a frame were moved by the game (a save loaded), meters.
const JUMP_M: f64 = 15.0;
/// How dazed at the deepest: a knock-out, a death.
const DEEP: f32 = 0.9;

/// How dazed `t` s after going down: in as the screen darkens, held, out as it clears.
pub fn daze_at(t: f64, death: bool) -> f32 {
    let smooth = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        (x * x * (3.0 - 2.0 * x)) as f32
    };
    let deep = if death { 1.0 } else { DEEP };
    let into = smooth(t / DARKEN_S) * deep;
    if death {
        return into;
    }
    let clear = DARKEN_S + HOLD_S;
    into * (1.0 - smooth((t - clear) / (CLEAR_S + 0.6)))
}

/// The ears' own sounds while down: the ringing, the heart, the breath on coming to.
pub struct Dazed {
    fs: f32,
    t: f32,
    end: f32,
    death: bool,
    phase: [f32; 3],
    beats: Vec<f32>,
    breath: Biquad,
    rng: Noise,
}

impl Dazed {
    pub fn new(fs: f32, seed: u64, death: bool) -> Self {
        let mut rng = Noise::new(seed | 1);
        // The heart: a steady thud slowing, and for a death slowing to nothing.
        let mut beats = Vec::new();
        let mut at = 0.6;
        let mut gap = rng.range(0.78, 0.9);
        let until = if death { 9.0 } else { 7.2 };
        while at < until {
            beats.push(at);
            at += gap;
            gap *= if death { 1.16 } else { 1.04 };
        }
        Self {
            fs,
            t: 0.0,
            end: if death {
                11.0
            } else {
                (DARKEN_S + HOLD_S + CLEAR_S) as f32 + 0.6
            },
            death,
            phase: [0.0; 3],
            beats,
            breath: Biquad::bandpass(fs, 1_600.0, 1.2),
            rng,
        }
    }

    fn ring(&mut self) -> f32 {
        let t = self.t;
        let a = (t / 0.4).min(1.0) * (-t / if self.death { 5.0 } else { 3.2 }).exp() * 0.05;
        let mut s = 0.0;
        for (k, hz) in [4_100.0f32, 4_113.0, 8_200.0].into_iter().enumerate() {
            self.phase[k] = (self.phase[k] + hz / self.fs).fract();
            s += (self.phase[k] * std::f32::consts::TAU).sin() * if k == 2 { 0.15 } else { 0.5 };
        }
        s * a
    }

    fn heartbeat(&mut self) -> f32 {
        let t = self.t;
        let fade = (1.0 - t / self.end).max(0.0);
        let mut s = 0.0;
        for &b in &self.beats {
            // "Lub" and, a little after, a softer "dub".
            for (dt, hz, w) in [(0.0, 52.0, 1.0), (0.26, 44.0, 0.6)] {
                let x = t - b - dt;
                if (0.0..0.25).contains(&x) {
                    let env = (x / 0.012).min(1.0) * (-x / 0.06).exp();
                    s += (x * hz * std::f32::consts::TAU).sin() * env * w;
                }
            }
        }
        s * 0.45 * fade
    }

    fn gasp(&mut self) -> f32 {
        if self.death {
            return 0.0;
        }
        let at = (DARKEN_S + HOLD_S) as f32;
        let x = self.t - at;
        if !(0.0..0.6).contains(&x) {
            return 0.0;
        }
        // A sharp breath in: rising, then caught.
        let f = 1_200.0 + 2_400.0 * (x / 0.5).min(1.0);
        self.breath.retune(Biquad::bandpass(self.fs, f, 1.2));
        let env = (x / 0.08).min(1.0) * (1.0 - (x / 0.6)).max(0.0).powf(0.7);
        self.breath.process(self.rng.uniform() * 2.0 - 1.0) * env * 0.3
    }
}

impl Sound for Dazed {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.end {
                return i;
            }
            *o = self.ring() + self.heartbeat() + self.gasp();
            self.t += dt;
        }
        out.len()
    }
}

/// The player down: since when (real time), a death, where the ears were last frame.
#[derive(Debug, Clone, Copy)]
struct Down {
    since: f64,
    death: bool,
}

#[derive(Resource, Default)]
pub(crate) struct Daze {
    down: Option<Down>,
    ears: Option<DVec3>,
    sent: f32,
    /// Another muffling of the world asked for this frame (a trip's dark screen, `road.rs`),
    /// 0..1; the deeper of the two is heard.
    pub(crate) veil: f32,
    /// The world muffled from inside a hiding place (`hiding.rs`), 0..1.
    pub(crate) hidden: f32,
}

#[allow(clippy::too_many_arguments)]
/// Coming round robbed: a hand to the belt where the purse hung, once and again, the empty
/// pouch, and a breath let out.
pub(crate) fn robbed_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x524f_4242));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5055_5253),
    };
    // Pats on the belt: cloth and leather over the hip.
    for at in [0.0f32, 0.32] {
        f.burst(at, 0.05, Biquad::lowpass(fs, 380.0, 0.8), 0.35, 0.05);
        let s = f.burst(at, 0.09, Biquad::bandpass(fs, 1_700.0, 0.9), 0.06, 0.1);
        s.grains = 0.5;
    }
    // The cut strings, the pouch gone; the empty bag of a belt felt round.
    if !rec.take(&mut f, "bag", 0.75, 0.03, 0.6) {
        let s = f.burst(0.75, 0.4, Biquad::bandpass(fs, 2_400.0, 0.8), 0.05, 0.3);
        s.grains = 0.7;
    }
    if !rec.take(&mut f, "exhale", 1.5, 0.03, 1.4) {
        let s = f.burst(
            1.5,
            rng.range(0.9, 1.2),
            Biquad::bandpass(fs, 900.0, 0.7),
            0.04,
            0.15,
        );
        s.glide = Some((1_100.0, 700.0, 0.7));
    }
    f.last(2.8);
    f
}

/// Woken sleeping rough (the RPG's `woken`, `item` what came): for robbers a twig snapping
/// out in the dark first, then a sharp breath in, the blanket thrown off, scrambling up off
/// the ground, a blade drawn and quick breaths (the wolves and the robbers are their own).
pub(crate) fn woken_sound(
    fs: f32,
    seed: u64,
    by: &str,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x574f_4b45));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5355_5254),
    };
    let by = by.to_ascii_lowercase();
    let mut t = 0.25;
    if ["bandit", "robber", "outlaw", "thie", "brigand", "highway"]
        .iter()
        .any(|w| by.contains(w))
    {
        // A dry stick under a boot, a few strides off, and the crackle after it.
        f.strike(
            0.0,
            0.002,
            0.35,
            modes(
                fs,
                rng.range(1_900.0, 2_500.0),
                &[(1.0, 0.012, 1.0), (2.6, 0.008, 0.5), (4.1, 0.005, 0.3)],
            ),
        );
        let c = f.burst(0.01, 0.12, Biquad::bandpass(fs, 3_200.0, 0.8), 0.05, 0.003);
        c.grains = 0.8;
        t = 1.0;
    }
    // The start: a sharp breath in, rising, caught.
    let g = f.burst(t, 0.32, Biquad::bandpass(fs, 1_400.0, 1.1), 0.2, 0.03);
    g.glide = Some((1_300.0, 3_300.0, 0.28));
    // The blanket thrown off.
    if !rec.take(&mut f, "cloth", t + 0.35, 0.05, 0.9) {
        let b = f.burst(
            t + 0.35,
            0.5,
            Biquad::bandpass(fs, 1_900.0, 0.7),
            0.12,
            0.08,
        );
        b.grains = 0.6;
    }
    // Up off the ground: a knee, a hand, a foot planted.
    for k in 0..3 {
        let at = t + 0.85 + k as f32 * rng.range(0.18, 0.26);
        f.burst(at, 0.07, Biquad::lowpass(fs, 320.0, 0.8), 0.45, 0.005);
        let grit = f.burst(at, 0.1, Biquad::bandpass(fs, 2_600.0, 0.9), 0.03, 0.01);
        grit.grains = 0.5;
    }
    // The blade out.
    if !rec.take(&mut f, "draw", t + 1.7, 0.03, 1.2) {
        let b = f.burst(
            t + 1.7,
            0.45,
            Biquad::bandpass(fs, 4_500.0, 2.0),
            0.05,
            0.05,
        );
        b.glide = Some((3_800.0, 5_200.0, 0.4));
    }
    // Quick breaths, in and out, settling.
    let mut at = t + 2.3;
    for k in 0..5 {
        let amp = 0.28 * (1.0 - 0.12 * k as f32);
        let i = f.burst(at, 0.22, Biquad::bandpass(fs, 1_250.0, 0.9), amp, 0.05);
        i.glide = Some((1_100.0, 1_500.0, 0.2));
        let o = f.burst(
            at + 0.26,
            0.3,
            Biquad::bandpass(fs, 950.0, 0.8),
            amp * 1.2,
            0.04,
        );
        o.glide = Some((1_050.0, 800.0, 0.3));
        at += rng.range(0.6, 0.75) + 0.08 * k as f32;
    }
    f.last(at + 0.4);
    f
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn daze_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Daze>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.real_elapsed_secs_f64();
    let ears = audio.listener_position();
    let jumped = state.ears.is_some_and(|e| e.distance(ears) > JUMP_M);
    state.ears = Some(ears);
    let running = audio.is_running() && settings.daze;
    for s in stories.read() {
        // (A purse handed over at knifepoint is the one threatened's, `knifepoint.rs`.)
        if s.kind == "robbed" && s.item != "purse" {
            // You, robbed while down: heard as you come round (the game wakes you in the dark).
            let you = s
                .target
                .and_then(|e| places.get(e).ok())
                .is_some_and(|t| t.translation().distance(ears) < PLAYER_M);
            if you && running {
                let (fs, seed, wait) = (audio.sample_rate(), audio.next_seed(), audio.is_offline());
                let id = audio.play_boxed(
                    Box::new(robbed_sound(fs, seed, &mut recordings, wait)),
                    PlayOptions::ui().gain_db(-3.0).delay(0.6),
                );
                if !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: None,
                        name: "daze.robbed".into(),
                        loudness: 0.2,
                    });
                }
            }
            continue;
        }
        if s.kind == "woken" {
            // You, woken sleeping rough by what came for you (`item`: wolves, bandits).
            let you = s
                .actor
                .and_then(|e| places.get(e).ok())
                .is_some_and(|t| t.translation().distance(ears) < PLAYER_M);
            if you && running {
                let (fs, seed, wait) = (audio.sample_rate(), audio.next_seed(), audio.is_offline());
                let id = audio.play_boxed(
                    Box::new(woken_sound(fs, seed, &s.item, &mut recordings, wait)),
                    PlayOptions::ui().gain_db(4.0).delay(0.3),
                );
                if !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: None,
                        name: "daze.woken".into(),
                        loudness: 0.2,
                    });
                }
            }
            continue;
        }
        if s.kind != "defeated" {
            continue;
        }
        let Some(at) = s
            .target
            .and_then(|e| places.get(e).ok())
            .map(|t| t.translation())
        else {
            continue;
        };
        if at.distance(ears) > PLAYER_M {
            continue;
        }
        let death = s.item.ends_with("death");
        state.down = Some(Down { since: now, death });
        if !running {
            continue;
        }
        let fs = audio.sample_rate();
        let seed = audio.next_seed();
        let wait = audio.is_offline();
        // The body hits the ground.
        let fall = Aftermath::Fell.sound(fs, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(fall),
            PlayOptions::at(at).range(2.0, 30.0).delay(0.35),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "daze.fall".into(),
                loudness: 0.4,
            });
        }
        let id = audio.play_boxed(Box::new(Dazed::new(fs, seed ^ 7, death)), PlayOptions::ui());
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: None,
                name: if death { "daze.death" } else { "daze.down" }.into(),
                loudness: 0.3,
            });
        }
    }
    let amount = match state.down {
        Some(d) => {
            let t = now - d.since;
            let over = if d.death {
                // A death holds until the game moves the ears (a save loaded), or long.
                (jumped && t > DARKEN_S) || t > DEAD_HOLD_S
            } else {
                t > DARKEN_S + HOLD_S + CLEAR_S + 0.6
            };
            if over {
                state.down = None;
                0.0
            } else {
                daze_at(t, d.death)
            }
        }
        None => 0.0,
    };
    let amount = if running { amount } else { 0.0 }
        .max(state.veil)
        .max(state.hidden);
    if (amount - state.sent).abs() > 0.004 || (amount == 0.0 && state.sent != 0.0) {
        audio.set_daze(amount);
        state.sent = amount;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coming_round_robbed_is_a_hand_to_an_empty_belt_and_a_sigh() {
        let fs = 48_000.0;
        let mut rec = Recordings::default();
        let mut f = robbed_sound(fs, 3, &mut rec, false);
        let mut out = vec![0.0; (fs * 4.0) as usize];
        let n = f.fill(&mut out);
        assert!((n as f32 / fs - 2.8).abs() < 0.2, "{}", n as f32 / fs);
        let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.05 && peak < 1.0, "{peak}");
    }

    #[test]
    fn woken_rough_is_a_start_a_scramble_and_quick_breaths_and_robbers_snap_a_stick_first() {
        let fs = 48_000.0;
        let mut rec = Recordings::default();
        let len = |by: &str, rec: &mut Recordings| {
            let mut f = woken_sound(fs, 5, by, rec, false);
            let mut out = vec![0.0; (fs * 9.0) as usize];
            let n = f.fill(&mut out);
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.03 && peak < 1.0, "{by} {peak}");
            // The first 0.2 s: the stick, or nothing yet.
            let first = out[..(0.2 * fs) as usize]
                .iter()
                .fold(0.0f32, |m, v| m.max(v.abs()));
            (n as f32 / fs, first)
        };
        let (robbers, snap) = len("bandits", &mut rec);
        let (wolves, quiet) = len("wolves", &mut rec);
        assert!(
            robbers > wolves && (4.0..8.0).contains(&wolves),
            "{robbers} {wolves}"
        );
        assert!(snap > 0.01 && quiet < 1e-4, "{snap} {quiet}");
    }

    #[test]
    fn the_daze_follows_the_screen_in_held_and_out() {
        assert_eq!(daze_at(0.0, false), 0.0);
        assert!((daze_at(DARKEN_S, false) - DEEP).abs() < 1e-6);
        assert!((daze_at(DARKEN_S + HOLD_S * 0.5, false) - DEEP).abs() < 1e-6);
        assert!(daze_at(DARKEN_S + HOLD_S + CLEAR_S + 0.6, false) < 1e-6);
        assert!((daze_at(60.0, true) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_ears_ring_and_the_heart_thuds_and_it_ends() {
        let fs = 48_000.0;
        for death in [false, true] {
            let mut s = Dazed::new(fs, 3, death);
            let mut out = vec![0.0; (fs * 14.0) as usize];
            let n = s.fill(&mut out);
            let secs = n as f32 / fs;
            assert!(secs > 7.0 && secs < 12.0, "{secs}");
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.05 && peak < 1.0, "{peak}");
        }
    }
}
