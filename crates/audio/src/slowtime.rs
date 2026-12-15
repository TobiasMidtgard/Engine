//! Time slowing and catching up, heard (core's `TimeDilation`, through `Time::scale`): the
//! world's own sounds already slow and darken with it (the mixer's world clock); this is the
//! moment itself, on the real clock.
//!
//! * **Slowing** (the world's time falls under [`IN_BELOW`]): the air sucked away in a falling
//!   rush that lands as a deep, soft boom under everything.
//! * **While slowed**: the heart heard, a slow, low lub-dub, and a faint high ring in the ears.
//! * **Catching up** (back over [`OUT_ABOVE`]): a rising rush that snaps back into the world.
//! * **A breakthrough** (the RPG's `breakthrough` dilation): a limit broken rings out over the
//!   boom, bright bell partials climbing and a shimmer of air above them.
//!
//! Movement's perception and cinematic slow motion, a parry's pulse and the RPG's
//! breakthroughs all come through here alike; a dip shorter than [`SHORTEST_S`], or one that
//! is already easing back before then (a hit-stop), is not voiced.

use engine_core::prelude::*;
use engine_core::time::TimeDilation;

use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Time is slowed under this scale, and caught up over this one.
pub const IN_BELOW: f32 = 0.6;
pub const OUT_ABOVE: f32 = 0.85;
/// A dip must hold this long (real s) before it is heard as slowing (hit-stops are shorter).
pub const SHORTEST_S: f64 = 0.06;
/// The heart beats this often while slowed (real s).
pub const HEART_S: f64 = 1.05;
/// The dilation key the RPG's breakthroughs use.
pub const BREAKTHROUGH_KEY: &str = "breakthrough";

/// A moment of slowed time heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slowing {
    In,
    Heart,
    Out,
    Breakthrough,
}

impl Slowing {
    pub const ALL: [Slowing; 4] = [
        Slowing::In,
        Slowing::Heart,
        Slowing::Out,
        Slowing::Breakthrough,
    ];

    fn cue(self) -> &'static str {
        match self {
            Slowing::In => "slowtime.in",
            Slowing::Heart => "slowtime.heart",
            Slowing::Out => "slowtime.out",
            Slowing::Breakthrough => "slowtime.breakthrough",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Slowing::In => -4.0,
            Slowing::Heart => -4.0,
            Slowing::Out => -3.0,
            Slowing::Breakthrough => -7.0,
        }
    }
}

/// One moment, synthesized.
pub(crate) fn slowing_sound(fs: f32, what: Slowing, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x534c_4f57));
    let len = match what {
        Slowing::In => {
            // The air sucked away, falling ...
            let b = f.burst(0.0, 0.62, Biquad::bandpass(fs, 1_800.0, 0.9), 0.09, 0.55);
            b.glide = Some((2_400.0, 160.0, 0.9));
            let b = f.burst(0.0, 0.6, Biquad::lowpass(fs, 500.0, 0.8), 0.06, 0.6);
            b.wobble = 1.5;
            // ... landing as a deep, soft boom.
            f.strike(
                0.58,
                0.02,
                0.9,
                modes(
                    fs,
                    rng.range(44.0, 50.0),
                    &[(1.0, 1.4, 1.0), (1.51, 0.8, 0.35), (2.02, 0.5, 0.2)],
                ),
            );
            let b = f.burst(0.58, 1.2, Biquad::lowpass(fs, 220.0, 0.7), 0.05, 0.01);
            b.wobble = 0.8;
            // The ring in the ears beginning.
            let b = f.burst(0.6, 1.6, Biquad::bandpass(fs, 6_200.0, 18.0), 0.012, 0.6);
            b.wobble = 0.3;
            2.4
        }
        Slowing::Heart => {
            // Lub-dub, low and slow.
            for (t, force) in [(0.0, 0.7), (0.27, 0.5)] {
                f.strike(
                    t,
                    0.012,
                    force,
                    modes(
                        fs,
                        rng.range(48.0, 56.0),
                        &[(1.0, 0.16, 1.0), (1.8, 0.09, 0.4), (3.1, 0.05, 0.15)],
                    ),
                );
            }
            // A thread of the ring under it.
            f.burst(
                0.0,
                HEART_S as f32,
                Biquad::bandpass(fs, 6_200.0, 18.0),
                0.006,
                0.3,
            );
            0.9
        }
        Slowing::Out => {
            // A rising rush ...
            let b = f.burst(0.0, 0.42, Biquad::bandpass(fs, 600.0, 0.9), 0.08, 0.7);
            b.glide = Some((180.0, 2_800.0, 0.9));
            // ... snapping back into the world.
            let b = f.burst(0.4, 0.06, Biquad::bandpass(fs, 2_000.0, 0.7), 0.12, 0.003);
            b.grains = 0.2;
            f.strike(
                0.4,
                0.004,
                0.35,
                modes(fs, 90.0, &[(1.0, 0.12, 1.0), (2.3, 0.05, 0.3)]),
            );
            0.8
        }
        Slowing::Breakthrough => {
            // Bell partials climbing, each ringing on ...
            let root = rng.range(520.0, 600.0);
            for (k, step) in [1.0f32, 1.25, 1.5, 2.0, 2.5].iter().enumerate() {
                f.strike(
                    0.62 + k as f32 * 0.11,
                    0.0008,
                    0.18,
                    modes(
                        fs,
                        root * step,
                        &[(1.0, 2.2, 1.0), (2.76, 1.2, 0.35), (5.4, 0.6, 0.15)],
                    ),
                );
            }
            // ... and a shimmer of air above them.
            let b = f.burst(0.6, 2.2, Biquad::bandpass(fs, 7_000.0, 1.2), 0.025, 0.5);
            b.grains = 0.15;
            b.glide = Some((5_000.0, 9_000.0, 1.2));
            3.2
        }
    };
    f.last(len);
    f
}

/// Whether time is slowed now, since when, and when the heart next beats.
#[derive(Resource, Default)]
pub struct SlowTime {
    /// Under [`IN_BELOW`] since (real s), not yet heard.
    dipping: Option<f64>,
    /// The dip eased back before it was heard: a hit-stop, quiet until time is up again.
    passing: bool,
    last_scale: f32,
    slowed: bool,
    next_heart: f64,
    breakthrough: bool,
    played: u64,
}

impl SlowTime {
    pub fn is_slowed(&self) -> bool {
        self.slowed
    }
}

pub(crate) fn slowtime_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    dilation: Option<Res<TimeDilation>>,
    mut state: ResMut<SlowTime>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.real_elapsed_secs_f64();
    // A pause is not slowed time.
    let scale = if time.is_paused() { 1.0 } else { time.scale() };
    let breaking = dilation
        .as_ref()
        .is_some_and(|d| d.is_active(BREAKTHROUGH_KEY));
    let st = &mut *state;
    let mut moments: Vec<Slowing> = Vec::new();
    if st.slowed {
        if scale > OUT_ABOVE {
            st.slowed = false;
            st.breakthrough = false;
            moments.push(Slowing::Out);
        } else if now >= st.next_heart {
            st.next_heart = now + HEART_S;
            moments.push(Slowing::Heart);
        }
        if breaking && !st.breakthrough {
            st.breakthrough = true;
            moments.push(Slowing::Breakthrough);
        }
    } else if scale < IN_BELOW && !st.passing {
        let easing_back = st.dipping.is_some() && scale > st.last_scale + 0.01;
        let since = *st.dipping.get_or_insert(now);
        if easing_back {
            // Already catching up: a hit-stop, not a slowing.
            st.dipping = None;
            st.passing = true;
        } else if now - since >= SHORTEST_S {
            st.dipping = None;
            st.slowed = true;
            st.next_heart = now + 0.9;
            moments.push(Slowing::In);
            if breaking {
                st.breakthrough = true;
                moments.push(Slowing::Breakthrough);
            }
        }
    } else if scale >= IN_BELOW {
        st.dipping = None;
        st.passing = false;
    }
    st.last_scale = scale;
    if !audio.is_running() || !settings.slow_time {
        return;
    }
    let fs = audio.sample_rate();
    for what in moments {
        st.played += 1;
        let seed = 0x534c_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = slowing_sound(fs, what, seed);
        let id = audio.play_boxed(Box::new(f), PlayOptions::ui().gain_db(what.gain_db()));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: None,
                name: what.cue().into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_moment_of_slowed_time_is_heard_and_none_clip() {
        for what in Slowing::ALL {
            let mut f = slowing_sound(FS, what, 7);
            let mut buf = vec![0.0f32; (4.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{what:?} {peak}");
        }
    }

    #[test]
    fn the_boom_lands_after_the_rush_falls() {
        let mut f = slowing_sound(FS, Slowing::In, 3);
        let mut buf = vec![0.0f32; (3.0 * FS) as usize];
        let n = f.fill(&mut buf);
        let at = buf[..n]
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map_or(0, |(i, _)| i) as f32
            / FS;
        assert!((0.5..1.0).contains(&at), "{at}");
    }
}
