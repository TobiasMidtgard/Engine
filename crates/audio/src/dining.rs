//! A meal at a table, heard move by move: Animation's `eat`, `drink_seated` and
//! `toast_seated` (`build/humanoid/dining.rs`), fired on someone sat at a table. The
//! household's meal as a whole, heard from the street, is `table.rs`; these are one person's
//! spoon and tankard, in time with the clip, for an inn's yard or a table close by.
//!
//! * **Eating** ([`EAT_S`]): the spoon taken up with a knock on the bowl, dipped and scraped
//!   ([`DIPS`]), each mouthful slurped off it ([`BITES`]) and chewed, laid back in the bowl.
//! * **Drinking** ([`DRINK_S`]): the tankard lifted off the boards, three swallows, a breath
//!   let out after, and set down with a knock.
//! * **A toast** ([`TOAST_S`]), two across a table in the same frame, heard once for the pair:
//!   both tankards lifted, raised and knocked together over the middle ([`CLINK_AT`]) with
//!   the ale slopping, both drunk and set down.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::table::{bowl_down, spoonful};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's triggers and times in its clips (s, `build/humanoid/dining.rs`).
pub const EAT: &str = "eat";
pub const DRINK_SEATED: &str = "drink_seated";
pub const TOAST_SEATED: &str = "toast_seated";
pub const EAT_S: f32 = 5.4;
pub const DRINK_S: f32 = 4.2;
pub const TOAST_S: f32 = 5.4;
pub const SPOON_TAKEN_AT: f32 = 0.45;
pub const SPOON_LAID_AT: f32 = 4.95;
/// The spoon in the bowl, and at the mouth.
pub const DIPS: [f32; 3] = [0.85, 2.45, 3.85];
pub const BITES: [f32; 3] = [1.6, 3.0, 4.2];
pub const TANKARD_TAKEN_AT: f32 = 0.6;
pub const DRINK_SET_DOWN_AT: f32 = 3.4;
pub const TOAST_SET_DOWN_AT: f32 = 4.4;
pub const CLINK_AT: f32 = 1.5;
/// The tankard at the lips: drinking, and in a toast.
const DRINK_AT: f32 = 1.65;
const TOAST_DRINK_AT: f32 = 2.75;
/// Two toasting this close in the same frame are one toast (m).
const PAIR_M: f64 = 1.6;
/// Heard within this, m.
pub const DINING_M: f32 = 12.0;

/// A move at table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dining {
    Eat,
    Drink,
    /// A toast; `pair` when two raised them together.
    Toast {
        pair: bool,
    },
}

impl Dining {
    pub fn of(name: &str) -> Option<Self> {
        match name {
            EAT => Some(Self::Eat),
            DRINK_SEATED => Some(Self::Drink),
            TOAST_SEATED => Some(Self::Toast { pair: false }),
            _ => None,
        }
    }

    pub fn cue(self) -> &'static str {
        match self {
            Self::Eat => "dining.eat",
            Self::Drink => "dining.drink",
            Self::Toast { .. } => "dining.toast",
        }
    }
}

/// A tankard (wood bound with iron, or pewter) on the boards or knocked on another.
fn tankard_knock(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0015,
        force,
        modes(
            fs,
            rng.range(380.0, 520.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5), (3.9, 0.02, 0.3)],
        ),
    );
    f.strike(
        at + 0.001,
        0.001,
        0.4 * force,
        modes(
            fs,
            rng.range(1_700.0, 2_300.0),
            &[(1.0, 0.06, 1.0), (2.6, 0.03, 0.4)],
        ),
    );
}

/// Ale slopping in a tankard.
fn slop(f: &mut Foley, at: f32, amp: f32) {
    let fs = f.fs;
    let s = f.burst(at, 0.22, Biquad::lowpass(fs, 900.0, 0.9), amp, 0.12);
    s.wobble = 11.0;
}

/// Swallows from the tankard at the lips.
fn swallows(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32) {
    if rec.take(f, "gulp", at, 0.012, 0.9) {
        return;
    }
    let fs = f.fs;
    for k in 0..3 {
        let t = at + 0.28 * k as f32 + rng.range(0.0, 0.04);
        f.strike(
            t,
            0.006,
            0.03,
            modes(fs, rng.range(140.0, 190.0), &[(1.0, 0.04, 1.0)]),
        );
        let s = f.burst(t, 0.12, Biquad::bandpass(fs, 600.0, 1.0), 0.008, 0.03);
        s.glide = Some((500.0, 900.0, 0.12));
    }
}

/// One move at table.
pub(crate) fn dining_sound(
    fs: f32,
    what: Dining,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4449_4e45),
    };
    m.len = match what {
        Dining::Eat => {
            // The spoon taken up out of the bowl.
            let bowl = rng.range(650.0, 1_000.0);
            m.foley.strike(
                SPOON_TAKEN_AT,
                0.001,
                0.07,
                modes(fs, bowl, &[(1.0, 0.05, 1.0), (2.1, 0.03, 0.4)]),
            );
            for at in DIPS {
                spoonful(&mut m.foley, &mut rec, at, &mut rng);
            }
            for at in BITES {
                if !rec.take(&mut m.foley, "slurp", at - 0.05, 0.008, 0.5) {
                    let s = m.foley.burst(
                        at - 0.05,
                        0.18,
                        Biquad::bandpass(fs, 1_500.0, 1.2),
                        0.012,
                        0.04,
                    );
                    s.glide = Some((1_100.0, 2_300.0, 0.18));
                    s.grains = 0.4;
                }
                for k in 0..2 {
                    rec.take(
                        &mut m.foley,
                        "chew",
                        at + 0.35 + 0.4 * k as f32,
                        0.004,
                        0.35,
                    );
                }
            }
            // Laid back in the bowl.
            m.foley.strike(
                SPOON_LAID_AT,
                0.001,
                0.06,
                modes(fs, bowl, &[(1.0, 0.05, 1.0), (2.1, 0.03, 0.4)]),
            );
            EAT_S
        }
        Dining::Drink => {
            tankard_knock(&mut m.foley, &mut rng, TANKARD_TAKEN_AT, 0.05);
            slop(&mut m.foley, TANKARD_TAKEN_AT + 0.25, 0.01);
            swallows(&mut m.foley, &mut rec, &mut rng, DRINK_AT);
            // A breath let out after.
            if !rec.take(&mut m.foley, "exhale", 2.75, 0.008, 0.6) {
                let s = m
                    .foley
                    .burst(2.75, 0.4, Biquad::bandpass(fs, 1_000.0, 0.8), 0.01, 0.1);
                s.glide = Some((1_100.0, 800.0, 0.4));
            }
            if !rec.take(&mut m.foley, "mug", DRINK_SET_DOWN_AT, 0.03, 0.6) {
                bowl_down(&mut m.foley, &mut rec, DRINK_SET_DOWN_AT, &mut rng);
            }
            DRINK_S
        }
        Dining::Toast { pair } => {
            let hands = if pair { 2 } else { 1 };
            for k in 0..hands {
                let dt = 0.06 * k as f32;
                tankard_knock(&mut m.foley, &mut rng, TANKARD_TAKEN_AT + dt, 0.05);
                slop(&mut m.foley, 1.2 + dt, 0.012);
            }
            if pair {
                // Knocked together over the middle, the ale slopping.
                tankard_knock(&mut m.foley, &mut rng, CLINK_AT, 0.45);
                tankard_knock(&mut m.foley, &mut rng, CLINK_AT + 0.004, 0.3);
                slop(&mut m.foley, CLINK_AT + 0.03, 0.03);
            }
            for k in 0..hands {
                let dt = 0.15 * k as f32;
                swallows(&mut m.foley, &mut rec, &mut rng, TOAST_DRINK_AT + dt);
                let at = TOAST_SET_DOWN_AT + 0.08 * k as f32;
                tankard_knock(&mut m.foley, &mut rng, at, 0.12);
            }
            TOAST_S
        }
    } + 0.3;
    m
}

/// Moves at table, heard.
#[derive(Resource, Default)]
pub struct Dinings {
    played: u64,
    heard: Vec<Dining>,
}

impl Dinings {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Dining] {
        &self.heard
    }
}

/// Spoons and tankards at table (`Update`).
pub(crate) fn dining_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Dinings>,
    mut cues: MessageWriter<AudioCue>,
) {
    // This frame's moves, a toast's pair joined.
    let mut found: Vec<(Dining, DVec3)> = Vec::new();
    for t in triggers.read() {
        let Some(what) = Dining::of(&t.name) else {
            continue;
        };
        let Ok(gt) = bodies.get(t.entity) else {
            continue;
        };
        let p = gt.translation();
        if what == (Dining::Toast { pair: false })
            && let Some(f) = found
                .iter_mut()
                .find(|(w, at)| *w == what && at.distance(p) <= PAIR_M)
        {
            *f = (Dining::Toast { pair: true }, (f.1 + p) * 0.5);
            continue;
        }
        found.push((what, p));
    }
    if found.is_empty() || !audio.is_running() || !settings.tables {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (what, feet) in found {
        if feet.distance(ears) > f64::from(DINING_M) {
            continue;
        }
        state.played += 1;
        let seed = 0x4449_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = dining_sound(fs, what, seed, &mut recordings, wait);
        let at = feet + DVec3::Y * 0.85;
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, DINING_M)
                .gain_db(4.0)
                .reverb(0.12),
        );
        if !id.is_none() {
            state.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.02,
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
    fn spoon_tankard_and_toast_land_on_the_clip_and_end() {
        let mut rec = Recordings::default();
        for (what, at) in [
            (Dining::Eat, DIPS[0]),
            (Dining::Drink, DRINK_SET_DOWN_AT),
            (Dining::Toast { pair: true }, CLINK_AT),
        ] {
            let mut m = dining_sound(FS, what, 6, &mut rec, false);
            let mut buf = vec![0.0f32; (7.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} never ends");
            let peak = |a: f32, b: f32| {
                buf[(a * FS) as usize..(b * FS) as usize]
                    .iter()
                    .fold(0.0f32, |x, v| x.max(v.abs()))
            };
            let all = peak(0.0, n as f32 / FS);
            assert!(all > 0.003 && all < 0.99, "{what:?} {all}");
            assert!(peak(at, at + 0.1) > 0.2 * all, "{what:?} quiet at {at}");
        }
    }
}
