//! Sickness and the blood, heard: the role-playing game's afflictions (rot lung, venom, the
//! fevers that turn into vampirism and lycanthropy, corruption), from its story words.
//!
//! * **Falling ill** (`fell_ill`): teeth chattering, a shaky breath out, a low miserable
//!   groan.
//! * **The blood turning** (`afflicted`): to vampirism, the heart slowing beat by beat to
//!   stillness under a low drone and a breath of whispers; to lycanthropy, the heart quickening
//!   until a wolf howls far off.
//! * **Cured, or recovered** (`cured`, `recovered`): a long breath out, two soft warm bells.
//! * **Thirst** (`thirst`, its stage): the heart loud in the ears and a dry swallow, harder
//!   with each stage.
//! * **Feeding** (`fed`, at the one fed on): the bite, a gasp, the drinking in slurps and
//!   gulps, a weak moan, a sated breath.
//! * **The change** (`change`): a groan rising, bones cracking one after another, cloth
//!   tearing, the groan breaking into a roar and a growl, then the howl. **Changing back**
//!   (`change_end`): panting, the last bones settling, a man's groan.
//! * **Corruption** (`corruption`, its stage): whispers swelling over a low drone, more with
//!   each stage.
//!
//! The thirst, the turning, the cure and corruption are the player's own and play on the UI
//! bus; the body's sounds are heard in the world where they happen.

use std::sync::OnceLock;

use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::animal::close_call;
use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The body's sounds are heard this far, m (a change's howl further).
pub const BODY_M: f32 = 30.0;
pub const HOWL_M: f32 = 400.0;
/// Loudness of the recorded takes (rms) at full force: a heartbeat, a bone cracking,
/// whispers (times the moment's whisper level), a man's groan, a slurp of blood.
const HEART_RMS: f32 = 0.08;
const CRACK_RMS: f32 = 0.02;
const WHISPER_RMS: f32 = 0.6;
const GROAN_RMS: f32 = 0.05;
const SLURP_RMS: f32 = 0.015;

/// A moment of the blood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blood {
    FellIll,
    TurnedVampire,
    TurnedBeast,
    Cured,
    /// The thirst's stage, 1..4.
    Thirst(u8),
    Fed,
    Change,
    ChangeEnd,
    /// Corruption's stage, 1..5.
    Corruption(u8),
}

impl Blood {
    /// The moment a story event names.
    pub fn of_story(kind: &str, item: &str, amount: f64) -> Option<Self> {
        let stage = |hi: u8| (amount.round().max(1.0) as u8).min(hi);
        Some(match kind {
            "fell_ill" => Blood::FellIll,
            "afflicted" if item.contains("lycan") || item.contains("wolf") => Blood::TurnedBeast,
            "afflicted" => Blood::TurnedVampire,
            "cured" | "recovered" => Blood::Cured,
            "thirst" => Blood::Thirst(stage(4)),
            "fed" => Blood::Fed,
            "change" => Blood::Change,
            "change_end" => Blood::ChangeEnd,
            "corruption" => Blood::Corruption(stage(5)),
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Blood::FellIll => "blood.fell_ill",
            Blood::TurnedVampire => "blood.turned_vampire",
            Blood::TurnedBeast => "blood.turned_beast",
            Blood::Cured => "blood.cured",
            Blood::Thirst(_) => "blood.thirst",
            Blood::Fed => "blood.fed",
            Blood::Change => "blood.change",
            Blood::ChangeEnd => "blood.change_end",
            Blood::Corruption(_) => "blood.corruption",
        }
    }

    /// The player's own, unplaced on the UI bus.
    fn felt(self) -> bool {
        matches!(
            self,
            Blood::TurnedVampire
                | Blood::TurnedBeast
                | Blood::Cured
                | Blood::Thirst(_)
                | Blood::Corruption(_)
        )
    }

    fn gain_db(self) -> f32 {
        match self {
            Blood::FellIll => 3.0,
            Blood::TurnedVampire | Blood::TurnedBeast => -4.0,
            Blood::Cured => 3.0,
            Blood::Thirst(_) => -4.0,
            Blood::Fed => 5.0,
            Blood::Change => -5.0,
            Blood::ChangeEnd => 5.0,
            Blood::Corruption(_) => 2.0,
        }
    }
}

/// A man's throat, pressed and rough by `strain` (0..1).
fn throat(strain: f32) -> Throat {
    Throat {
        tract: 0.97,
        breath: 0.3,
        rough: 0.2 + 0.8 * strain,
        press: 0.3 + 0.6 * strain,
    }
}

/// A breath in or out: noise through the mouth's band, gliding.
fn breath(f: &mut Foley, at: f32, len: f32, inhale: bool, amp: f32) {
    let fs = f.fs;
    let (a, b) = if inhale {
        (900.0, 1_700.0)
    } else {
        (1_500.0, 700.0)
    };
    let x = f.burst(
        at,
        len,
        Biquad::bandpass(fs, a, 0.9),
        amp,
        if inhale { 0.6 } else { 0.15 },
    );
    x.glide = Some((a, b, 0.9));
    f.burst(
        at,
        len,
        Biquad::highpass(fs, 3_000.0, 0.7),
        amp * 0.25,
        if inhale { 0.6 } else { 0.15 },
    );
}

/// One lub-dub, `force` hard: a recorded heart, else made.
fn heartbeat(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, force: f32) {
    if rec.take(f, "heartbeat", at, HEART_RMS * force, 0.62) {
        return;
    }
    let fs = f.fs;
    for (t, k) in [(0.0, 1.0), (0.24, 0.65)] {
        f.strike(
            at + t,
            0.012,
            force * k,
            modes(
                fs,
                rng.range(46.0, 54.0),
                &[(1.0, 0.18, 1.0), (1.8, 0.09, 0.4), (3.1, 0.05, 0.15)],
            ),
        );
    }
}

/// A bone cracking: a recorded snap with a thud through the body under it, else a snap made.
fn crack(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, force: f32) {
    let fs = f.fs;
    if rec.take(f, "bone_crack", at, CRACK_RMS * force, 0.4) {
        f.strike(
            at + 0.004,
            0.01,
            0.15 * force,
            modes(fs, rng.range(90.0, 130.0), &[(1.0, 0.07, 1.0)]),
        );
        return;
    }
    let b = f.burst(
        at,
        0.035,
        Biquad::bandpass(fs, rng.range(2_000.0, 3_500.0), 1.2),
        0.25 * force,
        0.05,
    );
    b.grains = 0.4;
    f.strike(
        at,
        0.0008,
        0.18 * force,
        modes(
            fs,
            rng.range(1_400.0, 2_200.0),
            &[(1.0, 0.02, 1.0), (2.3, 0.012, 0.4)],
        ),
    );
    f.strike(
        at + 0.004,
        0.01,
        0.3 * force,
        modes(fs, rng.range(90.0, 130.0), &[(1.0, 0.07, 1.0)]),
    );
}

/// Whispers: recorded voices whispering, else many short hisses and breaths in the voice's
/// upper band, swelling.
fn whispers(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, len: f32, amp: f32) {
    if rec.take(f, "whisper", at, amp * WHISPER_RMS, len) {
        return;
    }
    let fs = f.fs;
    let n = (len * 6.0) as usize;
    for k in 0..n {
        let t = at + len * (k as f32 + rng.uniform()) / n as f32;
        let swell = (std::f32::consts::PI * (t - at) / len).sin().max(0.0);
        let b = f.burst(
            t,
            rng.range(0.12, 0.35),
            Biquad::bandpass(fs, rng.range(2_500.0, 6_000.0), rng.range(2.0, 5.0)),
            amp * swell * rng.range(0.5, 1.0),
            0.4,
        );
        b.grains = 0.2;
        b.wobble = rng.range(4.0, 9.0);
    }
}

/// One moment of the blood.
pub(crate) fn blood_sound(
    fs: f32,
    what: Blood,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    fn rec_of(recordings: &mut Recordings, wait: bool, seed: u64) -> Rec<'_> {
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x5245_4342),
        }
    }
    let mut r = rec_of(recordings, wait, seed);
    m.len = match what {
        Blood::FellIll => {
            // Teeth chattering ...
            for k in 0..9 {
                let t = k as f32 * 0.075 + rng.range(0.0, 0.015);
                m.foley.strike(
                    t,
                    0.0005,
                    rng.range(0.05, 0.09),
                    modes(
                        fs,
                        rng.range(2_600.0, 3_400.0),
                        &[(1.0, 0.012, 1.0), (1.9, 0.008, 0.4)],
                    ),
                );
            }
            // ... a shaky breath out ...
            breath(&mut m.foley, 0.7, 1.0, false, 0.05);
            let b = m
                .foley
                .burst(0.7, 1.0, Biquad::bandpass(fs, 1_000.0, 1.0), 0.03, 0.1);
            b.wobble = 7.0;
            // ... and a low, miserable groan: a man's recorded, else voiced.
            let hz = rng.range(105.0, 118.0);
            if !r.take(&mut m.foley, "groan_m", 1.7, GROAN_RMS, 1.2) {
                m.voice(
                    throat(0.4),
                    hz,
                    Some(hz * 0.82),
                    "uh",
                    0.5,
                    1.7,
                    0.15,
                    2.6,
                    0.3,
                    0.6,
                );
            }
            // A rot lung's cough after it, where one is recorded.
            if r.take(&mut m.foley, "cough", 3.0, 0.03, 1.4) {
                4.6
            } else {
                3.2
            }
        }
        Blood::TurnedVampire => {
            // The heart slowing to stillness ...
            let mut t = 0.0;
            for gap in [0.8f32, 0.95, 1.2, 1.6] {
                heartbeat(&mut m.foley, &mut rng, &mut r, t, 0.9);
                t += gap;
            }
            heartbeat(&mut m.foley, &mut rng, &mut r, t, 0.5);
            // ... under a low drone and a breath of whispers ...
            m.horn(rng.range(52.0, 56.0), 0.3, 1.6, 4.8, 1.6, 0.06, 0.2);
            m.horn(rng.range(77.0, 80.0), 1.2, 1.6, 4.8, 1.6, 0.03, 0.2);
            whispers(&mut m.foley, &mut rng, &mut r, 1.0, 4.2, 0.03);
            // ... and a cold ring at the end.
            m.foley.strike(
                t + 0.6,
                0.0008,
                0.1,
                modes(
                    fs,
                    rng.range(1_500.0, 1_700.0),
                    &[(1.0, 2.0, 1.0), (2.76, 1.1, 0.3), (5.4, 0.5, 0.1)],
                ),
            );
            7.0
        }
        Blood::TurnedBeast => {
            // The heart quickening ...
            let mut t = 0.0;
            let mut gap = 0.75f32;
            while t < 3.2 {
                heartbeat(&mut m.foley, &mut rng, &mut r, t, 0.6 + 0.12 * t);
                t += gap;
                gap = (gap * 0.82).max(0.32);
            }
            m.horn(rng.range(55.0, 60.0), 0.5, 2.0, 4.0, 1.2, 0.05, 0.35);
            // ... until a wolf howls far off.
            m.lay(
                3.3,
                0.5,
                close_call(fs, "wolf", "howl", seed ^ 0x48, r.recordings, wait),
            );
            let b = m
                .foley
                .burst(3.0, 3.5, Biquad::bandpass(fs, 400.0, 0.7), 0.02, 0.4);
            b.glide = Some((300.0, 600.0, 0.7));
            7.5
        }
        Blood::Cured => {
            if !r.take(&mut m.foley, "breath", 0.0, 0.03, 1.8) {
                breath(&mut m.foley, 0.0, 1.6, false, 0.06);
            }
            for (t, hz) in [
                (0.5, rng.range(880.0, 940.0)),
                (0.9, rng.range(1_170.0, 1_250.0)),
            ] {
                m.foley.strike(
                    t,
                    0.0008,
                    0.12,
                    modes(
                        fs,
                        hz,
                        &[(1.0, 1.8, 1.0), (2.0, 1.1, 0.3), (3.0, 0.6, 0.15)],
                    ),
                );
            }
            3.0
        }
        Blood::Thirst(stage) => {
            let s = stage as f32;
            for k in 0..2 {
                heartbeat(
                    &mut m.foley,
                    &mut rng,
                    &mut r,
                    k as f32 * 1.05,
                    0.6 + 0.15 * s,
                );
            }
            // A dry swallow: the click of the tongue, the gulp low in the throat.
            m.foley.strike(
                2.2,
                0.0006,
                0.08,
                modes(fs, rng.range(1_800.0, 2_300.0), &[(1.0, 0.015, 1.0)]),
            );
            m.foley.strike(
                2.28,
                0.015,
                0.25,
                modes(
                    fs,
                    rng.range(160.0, 200.0),
                    &[(1.0, 0.06, 1.0), (2.1, 0.03, 0.3)],
                ),
            );
            // The ears ringing, louder the thirstier.
            m.foley.burst(
                0.0,
                3.0,
                Biquad::bandpass(fs, 4_200.0, 20.0),
                0.004 * s,
                0.3,
            );
            if stage >= 3 {
                whispers(&mut m.foley, &mut rng, &mut r, 0.4, 2.6, 0.01 * s);
            }
            3.4
        }
        Blood::Fed => {
            // The bite ...
            m.foley.strike(
                0.0,
                0.006,
                0.4,
                modes(
                    fs,
                    rng.range(220.0, 280.0),
                    &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.3)],
                ),
            );
            let b = m
                .foley
                .burst(0.0, 0.12, Biquad::bandpass(fs, 1_600.0, 1.0), 0.12, 0.05);
            b.grains = 0.5;
            // ... the gasp ...
            breath(&mut m.foley, 0.02, 0.3, true, 0.07);
            let hz = rng.range(190.0, 230.0);
            m.voice(
                Throat {
                    tract: 1.15,
                    breath: 0.6,
                    rough: 0.3,
                    press: 0.4,
                },
                hz,
                Some(hz * 1.2),
                "ah",
                0.5,
                0.05,
                0.03,
                0.3,
                0.1,
                0.5,
            );
            // ... the drinking ...
            let mut t = 0.6;
            for _ in 0..4 {
                if !r.take(&mut m.foley, "slurp", t, SLURP_RMS, 0.6) {
                    let b = m.foley.burst(
                        t,
                        0.28,
                        Biquad::bandpass(fs, rng.range(500.0, 800.0), 1.4),
                        0.05,
                        0.3,
                    );
                    b.glide = Some((700.0, 350.0, 1.4));
                    b.grains = 0.15;
                }
                m.foley.strike(
                    t + 0.36,
                    0.02,
                    0.3,
                    modes(
                        fs,
                        rng.range(140.0, 180.0),
                        &[(1.0, 0.08, 1.0), (1.9, 0.04, 0.3)],
                    ),
                );
                t += rng.range(0.55, 0.7);
            }
            // ... a weak moan, and a sated breath.
            let hz = rng.range(160.0, 190.0);
            m.voice(
                Throat {
                    tract: 1.15,
                    breath: 0.7,
                    rough: 0.3,
                    press: 0.2,
                },
                hz,
                Some(hz * 0.75),
                "oh",
                0.25,
                1.6,
                0.3,
                2.4,
                0.4,
                0.5,
            );
            breath(&mut m.foley, t + 0.2, 1.0, false, 0.05);
            t + 1.4
        }
        Blood::Change => {
            // A groan rising ...
            let hz = rng.range(110.0, 120.0);
            m.voice(
                throat(0.5),
                hz,
                Some(hz * 1.35),
                "uh",
                0.6,
                0.0,
                0.2,
                1.4,
                0.2,
                0.7,
            );
            // ... bones cracking one after another ...
            for (t, k) in [
                (0.6, 0.8),
                (1.05, 1.0),
                (1.35, 0.7),
                (1.9, 1.0),
                (2.2, 0.9),
                (2.45, 0.6),
                (2.85, 1.0),
                (3.15, 0.8),
                (3.4, 0.6),
            ] {
                let at = t + rng.range(-0.04, 0.04);
                crack(&mut m.foley, &mut rng, &mut r, at, k);
            }
            // ... cloth tearing ...
            let b = m
                .foley
                .burst(2.3, 0.55, Biquad::bandpass(fs, 2_600.0, 1.0), 0.08, 0.2);
            b.grains = 0.6;
            b.glide = Some((1_800.0, 3_400.0, 1.0));
            // ... the groan breaking into a roar ...
            let hz = rng.range(130.0, 145.0);
            m.voice(
                throat(1.0),
                hz,
                Some(hz * 0.6),
                "ah",
                0.9,
                1.6,
                0.25,
                3.3,
                0.3,
                0.8,
            );
            // ... a growl, and the howl.
            m.lay(
                3.4,
                1.4,
                close_call(fs, "wolf", "growl", seed ^ 0x47, r.recordings, wait),
            );
            m.lay(
                4.7,
                1.2,
                close_call(fs, "wolf", "howl", seed ^ 0x48, r.recordings, wait),
            );
            8.6
        }
        Blood::ChangeEnd => {
            // Panting: a recorded man's, else breaths made.
            let mut t = 0.0;
            if r.take(&mut m.foley, "pant_m", 0.0, 0.03, 3.0) {
                t = 3.0;
            } else {
                for k in 0..8 {
                    let inhale = k % 2 == 0;
                    let len = if inhale { 0.28 } else { 0.34 };
                    breath(&mut m.foley, t, len, inhale, 0.06 - 0.004 * k as f32);
                    t += len + 0.04 + 0.02 * k as f32;
                }
            }
            // ... the last bones settling ...
            crack(&mut m.foley, &mut rng, &mut r, 0.5, 0.5);
            crack(&mut m.foley, &mut rng, &mut r, 1.3, 0.4);
            // ... a man's groan.
            let hz = rng.range(105.0, 115.0);
            if !r.take(&mut m.foley, "groan_m", t, GROAN_RMS * 0.8, 1.2) {
                m.voice(
                    throat(0.3),
                    hz,
                    Some(hz * 0.85),
                    "oh",
                    0.45,
                    t,
                    0.15,
                    t + 0.8,
                    0.3,
                    0.6,
                );
            }
            t + 1.4
        }
        Blood::Corruption(stage) => {
            let s = stage as f32;
            m.horn(
                rng.range(48.0, 52.0),
                0.0,
                1.2,
                2.6,
                1.2,
                0.02 + 0.008 * s,
                0.25,
            );
            whispers(&mut m.foley, &mut rng, &mut r, 0.2, 3.2, 0.008 + 0.006 * s);
            4.0
        }
    };
    m.foley.last(m.len);
    m
}

/// Recorded takes: `heartbeat`, `bone_crack`, `whisper`, `groan_m`, `slurp`, `gong`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/blood.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/blood.json: {e}");
                Vec::new()
            })
    })
}

/// Moments of the blood lately heard.
#[derive(Resource, Default)]
pub struct Bloods {
    played: u64,
}

/// The story's sickness and blood, heard (`Update`).
pub(crate) fn blood_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Bloods>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.blood {
        stories.clear();
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    let mut heard: Vec<Blood> = Vec::new();
    for ev in stories.read() {
        let Some(what) = Blood::of_story(&ev.kind, &ev.item, ev.amount) else {
            continue;
        };
        if heard.contains(&what) {
            continue;
        }
        let (opts, position) = if what.felt() {
            (PlayOptions::ui().gain_db(what.gain_db()), None)
        } else {
            // Feeding is heard at the one fed on; the rest at the body it happens to.
            let who = if what == Blood::Fed {
                ev.target.or(ev.actor)
            } else {
                ev.actor
            };
            let Some(at) = who
                .and_then(|e| places.get(e).ok())
                .map(|t| t.translation())
            else {
                continue;
            };
            let reach = if what == Blood::Change {
                HOWL_M
            } else {
                BODY_M
            };
            if at.distance(ears) > reach as f64 {
                continue;
            }
            (
                PlayOptions::at(at + engine_core::math::DVec3::Y * 1.5)
                    .range(2.0, reach)
                    .gain_db(what.gain_db())
                    .reverb(0.25),
                Some(at),
            )
        };
        heard.push(what);
        state.played += 1;
        let seed = 0x424c_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let sound = blood_sound(fs, what, seed, &mut recordings, wait);
        let id = audio.play_boxed(Box::new(sound), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position,
                name: what.cue().into(),
                loudness: 0.6,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_moment_of_the_blood_sounds_and_ends_and_stays_in_range() {
        let mut recordings = Recordings::default();
        for what in [
            Blood::FellIll,
            Blood::TurnedVampire,
            Blood::TurnedBeast,
            Blood::Cured,
            Blood::Thirst(1),
            Blood::Thirst(4),
            Blood::Fed,
            Blood::Change,
            Blood::ChangeEnd,
            Blood::Corruption(1),
            Blood::Corruption(5),
        ] {
            let mut s = blood_sound(48_000.0, what, 5, &mut recordings, false);
            let mut x = Vec::new();
            let mut buf = vec![0.0; 1024];
            loop {
                let n = s.fill(&mut buf);
                x.extend_from_slice(&buf[..n]);
                if n < buf.len() {
                    break;
                }
            }
            let secs = x.len() as f32 / 48_000.0;
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
            if std::env::var("BLOOD_LEVELS").is_ok() {
                eprintln!("L {what:?} {secs:.1}s peak {peak:.3} rms {rms:.4}");
            }
            assert!((2.0..10.0).contains(&secs), "{what:?} {secs}");
            assert!(peak < 1.0 && peak.is_finite(), "{what:?} peak {peak}");
            assert!(rms > 0.002, "{what:?} rms {rms}");
        }
    }

    #[test]
    fn the_story_words_name_the_moments() {
        assert_eq!(
            Blood::of_story("afflicted", "lycanthropy", 0.0),
            Some(Blood::TurnedBeast)
        );
        assert_eq!(
            Blood::of_story("afflicted", "vampirism", 0.0),
            Some(Blood::TurnedVampire)
        );
        assert_eq!(Blood::of_story("thirst", "", 9.0), Some(Blood::Thirst(4)));
        assert_eq!(Blood::of_story("caught", "rot_lung", 0.0), None);
    }
}
