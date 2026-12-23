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
//!
//! And the fidgets of people standing about (Animation's `idles.rs`: the game's `fidget` up,
//! each one counted in `fidget_count` and named by `fidget_last`, or fired as a trigger):
//!
//! * **Looking around** (`look_around`): the collar as the head turns one way and the other,
//!   and now and then the feet shifting.
//! * **Rolling the shoulders** (`roll_shoulders`): the coat hitched up and back twice; one in
//!   three a joint clicks, and some let a breath go after.
//! * **Rubbing the hands** (`rub_hands`): the palms meeting and rubbed six strokes
//!   ([`RUB_FROM`]), then parting.
//! * **Shading the eyes** (`shade_eyes`): the sleeve up to the brow and down again.
//! * **Brushing off a sleeve** (`brush_sleeve`): the arm across, the palm landing and swept
//!   down the forearm twice ([`BRUSH_AT`]) with a flick off the end.
//!
//! The yawn among the fidgets is the hunter's, heard by [`crate::afield`].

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

/// Animation's fidgets (`build/humanoid/idles.rs`), in its `FIDGETS` order, and the params its
/// `idles.rs` keeps on the body: how many have played and which was last.
pub const FIDGETS: [&str; 6] = [
    "look_around",
    "roll_shoulders",
    "rub_hands",
    "shade_eyes",
    "brush_sleeve",
    "yawn",
];
pub const FIDGET_COUNT: &str = "fidget_count";
pub const FIDGET_LAST: &str = "fidget_last";
pub const LOOK_AROUND_SECS: f32 = 4.2;
pub const ROLL_SHOULDERS_SECS: f32 = 2.8;
pub const RUB_HANDS_SECS: f32 = 3.0;
pub const SHADE_EYES_SECS: f32 = 4.0;
pub const BRUSH_SLEEVE_SECS: f32 = 3.0;
/// The palms meet, and the first of six rubbing strokes 0.25 s apart.
pub const PALMS_MEET: f32 = 0.55;
pub const RUB_FROM: f32 = 0.75;
/// The two shoulder rolls start; the brushing palm's two sweeps start (it lands 0.1 s on).
const ROLLS: [f32; 2] = [0.2, 1.2];
pub const BRUSH_AT: [f32; 2] = [0.6, 1.35];
/// The head's turns: to its left (held to 1.6 s), to its right, and back.
const LOOKS: [f32; 3] = [0.35, 1.9, 3.4];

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
    LookAround,
    RollShoulders,
    RubHands,
    ShadeEyes,
    BrushSleeve,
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
            _ => return Self::fidget(name),
        })
    }

    /// One of Animation's fidgets (not the yawn, which [`crate::afield`] hears).
    pub fn fidget(name: &str) -> Option<Self> {
        Some(match FIDGETS.iter().position(|f| *f == name)? {
            0 => Self::LookAround,
            1 => Self::RollShoulders,
            2 => Self::RubHands,
            3 => Self::ShadeEyes,
            4 => Self::BrushSleeve,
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
            Self::LookAround => "fidget.look_around",
            Self::RollShoulders => "fidget.roll_shoulders",
            Self::RubHands => "fidget.rub_hands",
            Self::ShadeEyes => "fidget.shade_eyes",
            Self::BrushSleeve => "fidget.brush_sleeve",
        }
    }

    /// How loud it plays: a fidget is idler and softer than a gesture made at someone.
    fn gain_db(self) -> f32 {
        match self {
            Self::LookAround
            | Self::RollShoulders
            | Self::RubHands
            | Self::ShadeEyes
            | Self::BrushSleeve => -1.0,
            _ => 4.0,
        }
    }

    /// Where on the body it is heard from (m above the feet).
    fn height(self) -> f64 {
        match self {
            Self::Nod | Self::HeadShake | Self::Scratch | Self::Shrug => 1.55,
            Self::LookAround | Self::ShadeEyes => 1.55,
            Self::RollShoulders => 1.45,
            Self::HandsOnHips | Self::RubHands => 1.05,
            Self::BrushSleeve => 1.15,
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
        Gesture::Scratch | Gesture::RollShoulders => 0.5,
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
        Gesture::LookAround => {
            // The collar against the neck as the head turns.
            for at in LOOKS {
                rasp(&mut m.foley, at, 0.4, rng.range(1_200.0, 1_600.0), 0.005);
            }
            rec.take(&mut m.foley, "cloth", LOOKS[1], 0.006, 0.4);
            if rng.chance(0.5) {
                // The weight shifted from foot to foot.
                crate::rescue::scuff(&mut m.foley, &mut rec, LOOKS[1] + 0.2, 0.35);
            }
            LOOK_AROUND_SECS
        }
        Gesture::RollShoulders => {
            for at in ROLLS {
                rec.take(&mut m.foley, "cloth", at + 0.1, 0.01, 0.7);
                rasp(
                    &mut m.foley,
                    at + 0.2,
                    0.5,
                    rng.range(1_300.0, 1_700.0),
                    0.008,
                );
            }
            if rng.chance(0.34) {
                // A joint clicking at the top of a roll.
                let at = ROLLS[(rng.next_u32() % 2) as usize] + 0.55;
                m.foley.strike(
                    at,
                    0.0005,
                    0.012,
                    modes(
                        fs,
                        rng.range(1_500.0, 2_300.0),
                        &[(1.0, 0.006, 1.0), (2.7, 0.004, 0.4)],
                    ),
                );
            }
            if voiced {
                // The breath let go after.
                let b = m
                    .foley
                    .burst(2.1, 0.45, Biquad::bandpass(fs, 1_100.0, 0.7), 0.01, 0.1);
                b.glide = Some((1_200.0, 800.0, 0.7));
            }
            ROLL_SHOULDERS_SECS
        }
        Gesture::RubHands => {
            palm(&mut m.foley, &mut rng, PALMS_MEET, 0.018);
            let len = 6.0 * 0.25;
            if !rec.take(&mut m.foley, "rub_hands", RUB_FROM - 0.03, 0.02, len) {
                let k = rng.range(0.9, 1.1);
                for i in 0..6 {
                    let (a, b) = if i % 2 == 0 {
                        (2_400.0, 3_200.0)
                    } else {
                        (3_100.0, 2_400.0)
                    };
                    let w = m.foley.burst(
                        RUB_FROM + i as f32 * 0.25,
                        0.22,
                        Biquad::bandpass(fs, a * k, 0.6),
                        0.04,
                        0.35,
                    );
                    w.grains = 0.25;
                    w.glide = Some((a * k, b * k, 0.6));
                }
            }
            rasp(&mut m.foley, 2.35, 0.15, 2_000.0, 0.006);
            sleeve(&mut m.foley, &mut rec, 2.5);
            RUB_HANDS_SECS
        }
        Gesture::ShadeEyes => {
            sleeve(&mut m.foley, &mut rec, 0.05);
            sleeve(&mut m.foley, &mut rec, 3.3);
            SHADE_EYES_SECS
        }
        Gesture::BrushSleeve => {
            sleeve(&mut m.foley, &mut rec, 0.0);
            for at in BRUSH_AT {
                palm(&mut m.foley, &mut rng, at + 0.1, 0.012);
                // The palm swept down the forearm's cloth...
                let b = m.foley.burst(
                    at + 0.1,
                    0.32,
                    Biquad::bandpass(fs, 2_000.0, 0.7),
                    0.022,
                    0.15,
                );
                b.grains = 0.6;
                b.glide = Some((1_800.0, 3_000.0, 0.7));
                // ... and flicked off the end.
                rasp(&mut m.foley, at + 0.48, 0.06, 3_800.0, 0.01);
            }
            sleeve(&mut m.foley, &mut rec, 2.2);
            BRUSH_SLEEVE_SECS
        }
    } + 0.3;
    m
}

/// Gestures heard.
#[derive(Resource, Default)]
pub struct Gestures {
    /// Each person's `cross_arms`, `hands_on_hips` and `fidget_count` last frame.
    stances: HashMap<Entity, (f32, f32, f32)>,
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
        let v = (
            params.get(CROSS_ARMS),
            params.get(HANDS_ON_HIPS),
            params.get(FIDGET_COUNT),
        );
        let was = st.stances.insert(e, v).unwrap_or(v);
        if !st.running {
            continue;
        }
        if v.2 > was.2
            && let Some(g) = FIDGETS
                .get(params.get(FIDGET_LAST) as usize)
                .and_then(|n| Gesture::fidget(n))
        {
            found.push((e, g));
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
                .gain_db(what.gain_db())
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
            (Gesture::RubHands, RUB_FROM),
            (Gesture::BrushSleeve, BRUSH_AT[0] + 0.1),
            (Gesture::RollShoulders, ROLLS[0] + 0.15),
            (Gesture::LookAround, LOOKS[0] + 0.1),
            (Gesture::ShadeEyes, 0.1),
        ] {
            let mut m = gesture_sound(FS, what, 5, Some((0.0, 30.0)), &mut rec, false);
            let mut buf = vec![0.0f32; (5.0 * FS) as usize];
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
