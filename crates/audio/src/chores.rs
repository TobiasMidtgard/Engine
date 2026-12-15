//! Chores out of doors (the NPC AI's `chores`): the step swept in the morning, the cloth shaken
//! out after dinner, the firewood split at the block before supper.
//!
//! * **Sweeping** (param `sweep` held): the broom's stiff twigs pushed over the stones, a
//!   stroke every [`STROKE_S`] or so, now and then a bit of grit flicked into the street.
//!   In lying snow ([`SNOW_SWEPT_M`] where the broom's head is: a front cleared after a fall)
//!   the snow is shoved along with a soft packing hiss and crunch, a broomful now and then
//!   tossed aside to land in a puff.
//! * **Shaking the cloth** (trigger `shake_cloth`): the cloth snapped out twice at the door.
//! * **Splitting firewood** (trigger `chop` from one holding the `axe`): the axe biting, the
//!   log cracking apart, the halves knocking down off the block. It carries down the street.
//! * **Gathering the logs** (trigger `gather_logs`): the split pieces picked up one on another
//!   into the arms.
//!
//! And two things the street does to people:
//!
//! * **Shaking off the rain** (trigger `shake_off`, the NPC AI's showers: in under a doorway out
//!   of a sudden shower): the cloak shaken out hard, the water flicked off it pattering on the
//!   step, a wet foot stamped.
//! * **A stumble** (trigger `stumble`, the NPC AI's crowd: jostled in a press): a boot
//!   scuffing the cobbles, a quick stagger step, clothes rustling, now and then a grunt.
//!
//! From recordings where there are takes (`assets/audio/chores.json`: `broom_sweep`,
//! `cloth_shake`, `wood_split`, `log_clunk`), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A broom is heard within this, m.
pub const SWEEP_M: f32 = 22.0;
/// A cloth shaken out, m.
pub const SHAKE_M: f32 = 25.0;
/// An axe splitting logs carries down the street, m.
pub const CHOP_M: f32 = 70.0;
/// Rain shaken off or a stumble, m.
pub const BODY_M: f32 = 16.0;
/// About this long from one broom stroke to the next, s.
pub const STROKE_S: f32 = 0.75;
/// Snow lying at least this deep where the broom's head is (0.7 m ahead) is snow swept (m).
pub const SNOW_SWEPT_M: f32 = 0.015;

/// Recorded takes: `broom_sweep`, `cloth_shake`, `wood_split`, `log_clunk`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/chores.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/chores.json: {e}");
                Vec::new()
            })
    })
}

/// A chore's moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chore {
    Sweep,
    /// The broom pushing lying snow off the way (snow at the feet).
    SweepSnow,
    Shake,
    Chop,
    Gather,
    ShakeOff,
    Stumble,
}

impl Chore {
    /// A chore trigger's moment (`chop` only from one holding the axe: a cook's chop is
    /// the kitchen's).
    pub fn of_trigger(name: &str, axe: bool) -> Option<Self> {
        Some(match name {
            "shake_cloth" => Chore::Shake,
            "chop" if axe => Chore::Chop,
            "gather_logs" => Chore::Gather,
            "shake_off" => Chore::ShakeOff,
            "stumble" => Chore::Stumble,
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Chore::Sweep => "chores.sweep",
            Chore::SweepSnow => "chores.sweep_snow",
            Chore::Shake => "chores.shake",
            Chore::Chop => "chores.chop",
            Chore::Gather => "chores.gather",
            Chore::ShakeOff => "chores.shake_off",
            Chore::Stumble => "chores.stumble",
        }
    }

    /// Its gain, dB: an axe on a block is the loudest thing in a quiet street.
    fn gain_db(self) -> f32 {
        match self {
            Chore::Sweep | Chore::SweepSnow => 5.0,
            Chore::Shake | Chore::Gather | Chore::Chop => 3.0,
            Chore::ShakeOff | Chore::Stumble => 1.0,
        }
    }

    fn reach(self) -> f32 {
        match self {
            Chore::Sweep | Chore::SweepSnow => SWEEP_M,
            Chore::Shake => SHAKE_M,
            Chore::Chop => CHOP_M,
            Chore::Gather => SHAKE_M,
            Chore::ShakeOff | Chore::Stumble => BODY_M,
        }
    }
}

/// Seasoned wood knocked: a split piece landing, a log on a log.
fn knock(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.003,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.05, 1.0), (2.4, 0.035, 0.5), (4.3, 0.02, 0.25)],
        ),
    );
}

/// One chore moment.
pub(crate) fn chore_sound(
    fs: f32,
    chore: Chore,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4348_4f52));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5357_4550),
    };
    let len = match chore {
        Chore::Sweep => {
            if !rec.take(&mut f, "broom_sweep", 0.0, 0.02, 0.6) {
                // The twigs dragged hard over the stones, then lifted.
                let s = f.burst(
                    0.0,
                    rng.range(0.25, 0.4),
                    Biquad::bandpass(fs, rng.range(3_500.0, 5_000.0), 0.6),
                    0.05,
                    0.25,
                );
                s.grains = 0.06;
                f.burst(0.0, 0.3, Biquad::bandpass(fs, 1_400.0, 0.8), 0.015, 0.3);
            }
            if rng.chance(0.2) {
                // Grit flicked off the step.
                for k in 0..rng.range(2.0, 5.0) as usize {
                    knock(
                        &mut f,
                        0.25 + k as f32 * rng.range(0.03, 0.08),
                        rng.range(2_800.0, 4_500.0),
                        0.05,
                    );
                }
            }
            0.7
        }
        Chore::SweepSnow => {
            // The twigs shoving the snow along: a soft packing hiss sliding down in pitch,
            // the snow crunching under it, and a broomful tossed aside to land in a puff.
            let s = f.burst(
                0.0,
                rng.range(0.3, 0.45),
                Biquad::bandpass(fs, 1_600.0, 0.7),
                0.06,
                0.12,
            );
            s.grains = 0.85;
            s.glide = Some((2_000.0, 1_100.0, 0.7));
            crate::snowday::crunch(&mut f, &mut rec, &mut rng, 0.05, 0.006, 0.35);
            if rng.chance(0.4) {
                let p = f.burst(0.5, 0.2, Biquad::lowpass(fs, 2_000.0, 0.7), 0.04, 0.01);
                p.grains = 0.9;
                f.strike(
                    0.5,
                    0.006,
                    0.04,
                    modes(fs, rng.range(90.0, 130.0), &[(1.0, 0.04, 1.0)]),
                );
            }
            0.8
        }
        Chore::Shake => {
            // Gathered up and snapped out, twice.
            for k in 0..2 {
                let at = k as f32 * rng.range(0.45, 0.6);
                if !rec.take(&mut f, "cloth_shake", at, 0.05, 0.7) {
                    f.whoosh(at, 0.25, 500.0, 1_100.0, 0.04);
                    let s = f.burst(
                        at + 0.22,
                        0.05,
                        Biquad::bandpass(fs, 1_800.0, 0.7),
                        0.25,
                        0.02,
                    );
                    s.grains = 0.2;
                }
            }
            1.6
        }
        Chore::Chop => {
            if !rec.take(&mut f, "wood_split", 0.0, 0.06, 1.2) {
                // The axe bites, the log cracks apart ...
                knock(&mut f, 0.0, rng.range(220.0, 300.0), 1.0);
                f.burst(0.0, 0.03, Biquad::bandpass(fs, 1_200.0, 0.7), 0.35, 0.01);
                let c = f.burst(0.02, 0.09, Biquad::bandpass(fs, 2_600.0, 0.6), 0.25, 0.02);
                c.grains = 0.3;
            }
            // ... and the halves knock down off the block.
            knock(&mut f, rng.range(0.3, 0.42), rng.range(380.0, 620.0), 0.35);
            knock(&mut f, rng.range(0.45, 0.6), rng.range(380.0, 620.0), 0.25);
            1.3
        }
        Chore::Gather => {
            // The split pieces picked up one on another into the arms.
            let mut t = 0.3;
            for _ in 0..rng.range(5.0, 8.0) as usize {
                if !rec.take(&mut f, "log_clunk", t, 0.025, 0.5) {
                    knock(&mut f, t, rng.range(350.0, 700.0), rng.range(0.2, 0.4));
                }
                t += rng.range(0.3, 0.45);
            }
            2.8
        }
        Chore::ShakeOff => {
            // The cloak shaken out hard, once or twice ...
            let n = 1 + (rng.next_u32() % 2) as usize;
            let mut t = 0.0;
            for _ in 0..n {
                if !rec.take(&mut f, "cloth_shake", t, 0.045, 0.5) {
                    f.whoosh(t, 0.2, 600.0, 1_300.0, 0.04);
                    let s = f.burst(
                        t + 0.18,
                        0.05,
                        Biquad::bandpass(fs, 1_800.0, 0.7),
                        0.2,
                        0.02,
                    );
                    s.grains = 0.2;
                }
                // ... the water flicked off it pattering on the step.
                for _ in 0..rng.range(14.0, 24.0) as usize {
                    let at = t + rng.range(0.15, 0.55);
                    f.strike(
                        at,
                        0.0006,
                        rng.range(0.03, 0.09),
                        modes(fs, rng.range(2_500.0, 6_000.0), &[(1.0, 0.006, 1.0)]),
                    );
                }
                let s = f.burst(
                    t + 0.15,
                    0.4,
                    Biquad::bandpass(fs, 4_200.0, 0.7),
                    0.025,
                    0.05,
                );
                s.grains = 0.85;
                t += rng.range(0.5, 0.65);
            }
            // A wet foot stamped on the step.
            let stamp = t + rng.range(0.1, 0.25);
            f.burst(stamp, 0.06, Biquad::lowpass(fs, 300.0, 0.8), 0.3, 0.004);
            let s = f.burst(stamp, 0.12, Biquad::bandpass(fs, 1_600.0, 0.8), 0.06, 0.004);
            s.grains = 0.5;
            stamp + 0.4
        }
        Chore::Stumble => {
            // A boot catching on the cobbles and scuffing ...
            let s = f.burst(
                0.0,
                rng.range(0.15, 0.25),
                Biquad::bandpass(fs, 2_400.0, 0.7),
                0.08,
                0.01,
            );
            s.grains = 0.8;
            // ... a quick stagger step or two, clothes rustling ...
            let mut t = rng.range(0.18, 0.26);
            for _ in 0..1 + (rng.next_u32() % 2) {
                f.burst(t, 0.05, Biquad::lowpass(fs, 280.0, 0.8), 0.35, 0.004);
                let s = f.burst(t, 0.06, Biquad::bandpass(fs, 1_400.0, 0.8), 0.07, 0.003);
                s.grains = 0.5;
                t += rng.range(0.16, 0.24);
            }
            if !rec.take(&mut f, "cloth", 0.05, 0.035, 0.45) {
                let s = f.burst(0.05, 0.3, Biquad::bandpass(fs, 1_800.0, 0.8), 0.05, 0.05);
                s.grains = 0.6;
            }
            // ... and now and then a grunt.
            if rng.chance(0.45) {
                rec.take(&mut f, "effort", 0.06, 0.03, 0.5);
            }
            t + 0.35
        }
    };
    f.last(len);
    f
}

/// Who is sweeping, and when their next stroke is due.
#[derive(Resource, Default)]
pub struct ChoreSounds {
    sweeping: HashMap<Entity, f64>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn chore_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    surface: Option<Res<engine_world::SurfaceLayers>>,
    mut state: ResMut<ChoreSounds>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.chores {
        triggers.clear();
        state.sweeping.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let st = &mut *state;
    let mut moments: Vec<(Entity, Chore, DVec3)> = Vec::new();
    for t in triggers.read() {
        let Ok((_, params, at)) = bodies.get(t.entity) else {
            continue;
        };
        if let Some(c) = Chore::of_trigger(&t.name, params.get("axe") > 0.5) {
            moments.push((t.entity, c, at.translation()));
        }
    }
    // The brooms: a stroke at a time while the sweeping pose is held.
    let mut held = Vec::new();
    for (e, params, at) in &bodies {
        if params.get("sweep") <= 0.5 || at.translation().distance(ears) > SWEEP_M as f64 {
            continue;
        }
        held.push(e);
        let next = st.sweeping.entry(e).or_insert(now);
        if now >= *next {
            st.played += 1;
            let jitter = Noise::new(e.to_bits() ^ st.played).range(0.8, 1.25);
            *next = now + f64::from(STROKE_S * jitter);
            let p = at.translation();
            let mut ahead = at.forward().as_dvec3();
            ahead.y = 0.0;
            let head = p + ahead.normalize_or_zero() * 0.7;
            let snowy = surface
                .as_ref()
                .is_some_and(|s| s.sample(head).snow_m >= SNOW_SWEPT_M);
            moments.push((
                e,
                if snowy {
                    Chore::SweepSnow
                } else {
                    Chore::Sweep
                },
                p,
            ));
        }
    }
    st.sweeping.retain(|e, _| held.contains(e));
    for (who, chore, at) in moments {
        if at.distance(ears) > chore.reach() as f64 {
            continue;
        }
        st.played += 1;
        let seed = 0x4348_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        // The broom's head and the block are at the feet; a cloth is held up at the door.
        let p = at
            + DVec3::Y
                * match chore {
                    Chore::Shake | Chore::ShakeOff => 1.2,
                    Chore::Stumble => 0.6,
                    _ => 0.2,
                };
        let f = chore_sound(fs, chore, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p)
                .range(1.5, chore.reach())
                .gain_db(chore.gain_db())
                .reverb(0.25)
                .outdoors()
                .follow(who),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: chore.cue().into(),
                loudness: if chore == Chore::Chop { 0.5 } else { 0.15 },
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
    fn a_chop_is_the_axes_only_with_the_axe_in_hand() {
        assert_eq!(Chore::of_trigger("chop", true), Some(Chore::Chop));
        assert_eq!(Chore::of_trigger("chop", false), None);
        assert_eq!(Chore::of_trigger("shake_cloth", false), Some(Chore::Shake));
        assert_eq!(Chore::of_trigger("gather_logs", false), Some(Chore::Gather));
        assert_eq!(Chore::of_trigger("shake_off", false), Some(Chore::ShakeOff));
        assert_eq!(Chore::of_trigger("stumble", false), Some(Chore::Stumble));
        assert_eq!(Chore::of_trigger("wave", false), None);
    }

    #[test]
    fn synthesized_chores_are_heard_and_the_axe_loudest() {
        let mut rec = Recordings::default();
        let mut peak = |c: Chore| {
            let mut f = chore_sound(FS, c, 5, &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = f.fill(&mut buf);
            buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()))
        };
        let sweep = peak(Chore::Sweep);
        let snow = peak(Chore::SweepSnow);
        let shake = peak(Chore::Shake);
        let chop = peak(Chore::Chop);
        let gather = peak(Chore::Gather);
        let rain = peak(Chore::ShakeOff);
        let stumble = peak(Chore::Stumble);
        for (n, p) in [
            ("sweep", sweep),
            ("sweep_snow", snow),
            ("shake", shake),
            ("gather", gather),
            ("shake_off", rain),
            ("stumble", stumble),
        ] {
            assert!(p > 0.01 && p < chop, "{n} {p} vs chop {chop}");
        }
        assert!(chop < 0.99);
    }
}
