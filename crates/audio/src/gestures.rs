//! Talking gestures heard: Animation's one-shots (`build/humanoid/gestures.rs`, fired as
//! triggers over whatever the body does) and its two stances (the game's `cross_arms` and
//! `hands_on_hips`), close by, under the talk.
//!
//! * **Pointing** (`point_at`): the sleeve as the arm goes out, the cuff flicking on the jab
//!   ([`JAB_AT`]), the sleeve back.
//! * **Beckoning** (`beckon`): the sleeve up, the fingers rubbing as they curl in three times
//!   ([`CURLS`]), and down.
//! * **A shrug** (`shrug`): the coat lifting on the shoulders and settling, the forearms' sleeves,
//!   and often a puff of breath with a "hm".
//! * **A nod** (`nod_yes`) and **a head shake** (`shake_head`): the collar, and more often than
//!   not a closed-mouth "mm-hm" or "mm-mm" in time with the head.
//! * **Scratching the head** (`scratch_head`): the sleeve up, the nails rasping in the hair
//!   five times ([`SCRATCH_AT`]), sometimes a thinking "hmm", the sleeve down.
//! * **Arms folded** (`cross_arms` up): the sleeves crossing and rubbing as they fold; let go,
//!   the sleeves. **Hands on hips** (`hands_on_hips` up): the palms landing on the hips through
//!   the cloth; let go, the sleeves.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, AppearanceRequest};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::rescue::sleeve;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's triggers, parameters and times (s) in its clips (`build/humanoid/gestures.rs`).
pub const POINT_AT: &str = "point_at";
pub const BECKON: &str = "beckon";
pub const SHRUG: &str = "shrug";
pub const NOD_YES: &str = "nod_yes";
pub const SHAKE_HEAD: &str = "shake_head";
pub const SCRATCH_HEAD: &str = "scratch_head";
pub const CROSS_ARMS: &str = "cross_arms";
pub const HANDS_ON_HIPS: &str = "hands_on_hips";
pub const POINT_AT_SECS: f32 = 2.4;
pub const BECKON_SECS: f32 = 2.2;
pub const SHRUG_SECS: f32 = 1.7;
pub const NOD_SECS: f32 = 1.2;
pub const SHAKE_HEAD_SECS: f32 = 1.4;
pub const SCRATCH_SECS: f32 = 2.4;
/// The pointing hand's jab.
pub const JAB_AT: f32 = 1.1;
/// The beckoning fingers curled in.
pub const CURLS: [f32; 3] = [0.75, 1.15, 1.55];
/// The nails' first stroke; five down-and-up strokes 0.18 s apart.
pub const SCRATCH_AT: f32 = 0.75;
/// The head down in a nod, and turned in a shake (s).
const NOD_DOWN: [f32; 2] = [0.3, 0.84];
const SHAKE_TURNS: [f32; 2] = [0.28, 0.63];
/// Heard within this, m.
pub const GESTURE_M: f32 = 10.0;

/// A gesture heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Point,
    Beckon,
    Shrug,
    Nod,
    HeadShake,
    Scratch,
    ArmsFolded,
    HandsOnHips,
    /// Arms unfolded or hands off the hips.
    LetGo,
}

impl Gesture {
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            POINT_AT => Self::Point,
            BECKON => Self::Beckon,
            SHRUG => Self::Shrug,
            NOD_YES => Self::Nod,
            SHAKE_HEAD => Self::HeadShake,
            SCRATCH_HEAD => Self::Scratch,
            _ => return None,
        })
    }

    pub fn cue(self) -> &'static str {
        match self {
            Self::Point => "gesture.point",
            Self::Beckon => "gesture.beckon",
            Self::Shrug => "gesture.shrug",
            Self::Nod => "gesture.nod",
            Self::HeadShake => "gesture.head_shake",
            Self::Scratch => "gesture.scratch",
            Self::ArmsFolded => "gesture.arms_folded",
            Self::HandsOnHips => "gesture.hands_on_hips",
            Self::LetGo => "gesture.let_go",
        }
    }

    /// Where on the body it is heard from (m above the feet).
    fn height(self) -> f64 {
        match self {
            Self::Nod | Self::HeadShake | Self::Scratch | Self::Shrug => 1.55,
            Self::HandsOnHips => 1.0,
            _ => 1.25,
        }
    }
}

/// Fingers or nails on skin, cloth or hair: a short grainy hiss.
fn rasp(f: &mut Foley, at: f32, len: f32, hz: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(at, len, Biquad::bandpass(fs, hz, 0.9), amp, 0.25 * len);
    b.grains = 0.9;
}

/// A palm landing on cloth.
fn palm(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.003,
        force,
        modes(
            fs,
            rng.range(150.0, 210.0),
            &[(1.0, 0.04, 1.0), (2.4, 0.02, 0.35)],
        ),
    );
    let b = f.burst(
        at,
        0.06,
        Biquad::lowpass(fs, 1_300.0, 0.7),
        0.45 * force,
        0.003,
    );
    b.grains = 0.35;
}

/// One gesture.
pub(crate) fn gesture_sound(
    fs: f32,
    what: Gesture,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4745_5354),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(195.0, 230.0)
    } else {
        rng.range(100.0, 125.0)
    };
    // Not every nod or shrug is voiced: a listener's nods come every turn or two of the talk
    // (NPC AI's chat), so only some get an "mm-hm" over the speaker.
    let chance = match what {
        Gesture::Nod | Gesture::HeadShake => 0.35,
        Gesture::Scratch => 0.5,
        _ => 0.6,
    };
    let voiced = rng.range(0.0, 1.0) < chance;
    // A closed-mouth syllable: (pitch, bent to, start, length).
    let hum = |m: &mut MomentSound, hz: f32, to: f32, at: f32, len: f32, loud: f32| {
        m.voice(
            throat,
            hz,
            Some(to),
            "mm",
            loud,
            at,
            0.04,
            at + len,
            0.08,
            0.4,
        );
    };
    m.len = match what {
        Gesture::Point => {
            sleeve(&mut m.foley, &mut rec, 0.1);
            rasp(&mut m.foley, JAB_AT - 0.02, 0.07, 2_300.0, 0.02);
            sleeve(&mut m.foley, &mut rec, 1.8);
            POINT_AT_SECS
        }
        Gesture::Beckon => {
            sleeve(&mut m.foley, &mut rec, 0.15);
            for at in CURLS {
                rasp(&mut m.foley, at - 0.12, 0.14, 3_200.0, 0.006);
            }
            sleeve(&mut m.foley, &mut rec, 1.8);
            BECKON_SECS
        }
        Gesture::Shrug => {
            // The coat lifting on the shoulders, the forearms out.
            rec.take(&mut m.foley, "cloth", 0.05, 0.012, 0.5);
            rasp(&mut m.foley, 0.1, 0.3, 1_500.0, 0.012);
            if voiced {
                // A puff through the lips, and a "hm" that doesn't know.
                let b = m
                    .foley
                    .burst(0.35, 0.18, Biquad::bandpass(fs, 1_200.0, 0.8), 0.012, 0.02);
                b.glide = Some((1_300.0, 900.0, 0.18));
                m.voice(
                    throat,
                    base * 1.15,
                    Some(base * 0.9),
                    "hm",
                    0.3,
                    0.45,
                    0.04,
                    0.75,
                    0.12,
                    0.4,
                );
            }
            // Settling.
            rasp(&mut m.foley, 1.2, 0.3, 1_300.0, 0.01);
            SHRUG_SECS
        }
        Gesture::Nod => {
            rasp(&mut m.foley, NOD_DOWN[0] - 0.12, 0.2, 1_400.0, 0.004);
            if voiced {
                // "Mm-hm": low, then up.
                hum(&mut m, base, base * 0.95, NOD_DOWN[0] - 0.1, 0.16, 0.3);
                m.voice(
                    throat,
                    base * 1.12,
                    Some(base * 1.3),
                    "hm",
                    0.3,
                    NOD_DOWN[1] - 0.15,
                    0.03,
                    NOD_DOWN[1] + 0.05,
                    0.1,
                    0.4,
                );
            }
            NOD_SECS
        }
        Gesture::HeadShake => {
            for at in SHAKE_TURNS {
                rasp(&mut m.foley, at - 0.1, 0.18, 1_400.0, 0.004);
            }
            if voiced {
                // "Mm-mm": up, then down.
                hum(
                    &mut m,
                    base * 1.15,
                    base * 1.1,
                    SHAKE_TURNS[0] - 0.1,
                    0.16,
                    0.3,
                );
                hum(
                    &mut m,
                    base * 1.0,
                    base * 0.85,
                    SHAKE_TURNS[1] - 0.08,
                    0.2,
                    0.3,
                );
            }
            SHAKE_HEAD_SECS
        }
        Gesture::Scratch => {
            sleeve(&mut m.foley, &mut rec, 0.2);
            for i in 0..5 {
                let at = SCRATCH_AT + i as f32 * 0.18;
                let hz = rng.range(4_200.0, 5_600.0);
                rasp(&mut m.foley, at - 0.02, 0.08, hz, 0.014);
                rasp(&mut m.foley, at + 0.07, 0.07, hz * 0.9, 0.01);
            }
            if voiced {
                // "Hmm", thinking it over.
                hum(&mut m, base * 0.95, base * 0.88, 0.95, 0.7, 0.25);
            }
            sleeve(&mut m.foley, &mut rec, 1.95);
            SCRATCH_SECS
        }
        Gesture::ArmsFolded => {
            sleeve(&mut m.foley, &mut rec, 0.0);
            // The forearms crossing over each other and settling.
            rasp(&mut m.foley, 0.2, 0.35, 1_600.0, 0.018);
            rec.take(&mut m.foley, "cloth", 0.3, 0.012, 0.5);
            rasp(&mut m.foley, 0.6, 0.15, 1_300.0, 0.01);
            1.0
        }
        Gesture::HandsOnHips => {
            sleeve(&mut m.foley, &mut rec, 0.0);
            palm(&mut m.foley, &mut rng, 0.42, 0.04);
            palm(&mut m.foley, &mut rng, 0.45, 0.035);
            0.9
        }
        Gesture::LetGo => {
            sleeve(&mut m.foley, &mut rec, 0.0);
            0.7
        }
    } + 0.3;
    m
}

/// Gestures heard.
#[derive(Resource, Default)]
pub struct Gestures {
    /// Each person's `cross_arms` and `hands_on_hips` last frame.
    stances: HashMap<Entity, (f32, f32)>,
    running: bool,
    played: u64,
    heard: Vec<Gesture>,
}

impl Gestures {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Gesture] {
        &self.heard
    }
}

type People<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static AnimationParams),
    Or<(With<Appearance>, With<AppearanceRequest>)>,
>;

/// Talking gestures, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn gesture_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: People,
    bodies: Query<&GlobalTransform>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Gestures>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let mut found: Vec<(Entity, Gesture)> = triggers
        .read()
        .filter_map(|t| Gesture::of(&t.name).map(|g| (t.entity, g)))
        .collect();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, params) in &people {
        seen.insert(e);
        let v = (params.get(CROSS_ARMS), params.get(HANDS_ON_HIPS));
        let was = st.stances.insert(e, v).unwrap_or(v);
        if !st.running {
            continue;
        }
        for (a, b, on) in [
            (was.0, v.0, Gesture::ArmsFolded),
            (was.1, v.1, Gesture::HandsOnHips),
        ] {
            if a <= 0.5 && b > 0.5 {
                found.push((e, on));
            } else if a > 0.5 && b <= 0.5 {
                found.push((e, Gesture::LetGo));
            }
        }
    }
    st.running = true;
    st.stances.retain(|e, _| seen.contains(e));
    if found.is_empty() || !audio.is_running() || !settings.talk {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what) in found {
        let Ok(gt) = bodies.get(who) else {
            continue;
        };
        let feet = gt.translation();
        if feet.distance(ears) > f64::from(GESTURE_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x4745_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let m = gesture_sound(fs, what, seed, look, &mut recordings, wait);
        let at = feet + DVec3::Y * what.height();
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, GESTURE_M)
                .gain_db(4.0)
                .reverb(0.12),
        );
        if !id.is_none() {
            st.heard.push(what);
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
    fn each_gesture_is_heard_at_its_moment_and_ends() {
        let mut rec = Recordings::default();
        for (what, at) in [
            (Gesture::Point, JAB_AT - 0.02),
            (Gesture::Scratch, SCRATCH_AT),
            (Gesture::HandsOnHips, 0.42),
            (Gesture::ArmsFolded, 0.2),
            (Gesture::Shrug, 0.1),
        ] {
            let mut m = gesture_sound(FS, what, 5, Some((0.0, 30.0)), &mut rec, false);
            let mut buf = vec![0.0f32; (4.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} never ends");
            let peak = |a: f32, b: f32| {
                buf[(a * FS) as usize..(b * FS) as usize]
                    .iter()
                    .fold(0.0f32, |x, v| x.max(v.abs()))
            };
            let all = peak(0.0, n as f32 / FS);
            assert!(all > 0.002 && all < 0.99, "{what:?} {all}");
            assert!(peak(at, at + 0.1) > 0.001, "{what:?} nothing at {at}");
        }
    }
}
