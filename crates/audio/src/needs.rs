//! The player's body in the weather (the RPG's survival needs, `survival.rs`: it tells each
//! stage of weariness, chill, heat and hunger as it worsens or eases, as story events `need`
//! with the stage's level, and `poisoned` when food made you ill):
//!
//! * **Cold**: from Chilly on, a shiver now and then, a trembling breath let out through the
//!   teeth; from Very cold the teeth chatter with it, and by Freezing and Numb it comes every few
//!   seconds. Warmed again (back to Comfortable), a long "ahh".
//! * **Heat**: from Sweltering, heavy breathing, faster as it worsens.
//! * **Weariness**: Tired yawns every minute or two, Exhausted twice as often.
//! * **Hunger** (the Survival option): from Hungry the stomach growls, oftener as it gets worse;
//!   eaten back to Satisfied, a contented breath.
//! * **Poisoned** by raw or turning food: a retch, a moment after it is eaten.
//!
//! As in Kingdom Come: Deliverance and The Long Dark, where the body's state is heard before it
//! is read off a meter. Each is heard on the player (within [`PLAYER_M`] of the ears), in their
//! own register (from their look), from recordings where there are takes and synthesized
//! otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// The player is the one within this of the ears, m (the camera a few steps behind).
pub const PLAYER_M: f64 = 8.0;
/// The synthesized breaths' gain (the Foley default is 1).
const BREATH_SYNTH: f32 = 6.0;
/// The body's gain, dB: the player's own breath and gut, a step from the camera, carry over
/// the night's wind.
const BODY_DB: f32 = 5.0;
/// The body's sounds are heard to this far, m.
const RANGE_M: f32 = 15.0;

/// Recorded takes: see the module doc.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/needs.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/needs.json: {e}");
                Vec::new()
            })
    })
}

/// One of the needs the RPG tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Weary,
    Chill,
    Heat,
    Hunger,
}

impl Need {
    pub const ALL: [Need; 4] = [Need::Weary, Need::Chill, Need::Heat, Need::Hunger];

    /// From a `need` story event's item (`need.chill`).
    pub fn of(item: &str) -> Option<Self> {
        match item.strip_prefix("need.")? {
            "weary" => Some(Self::Weary),
            "chill" => Some(Self::Chill),
            "heat" => Some(Self::Heat),
            "hunger" => Some(Self::Hunger),
            _ => None,
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    /// How long between its sounds at stage `level`, s (shortest, longest); `None` while it
    /// is not heard.
    pub fn every(self, level: u8) -> Option<(f64, f64)> {
        Some(match (self, level) {
            (Self::Weary, 1) => (70.0, 110.0),
            (Self::Weary, 2..) => (35.0, 60.0),
            (Self::Chill, 2) => (14.0, 24.0),
            (Self::Chill, 3) => (8.0, 14.0),
            (Self::Chill, 4..) => (5.0, 9.0),
            (Self::Heat, 2) => (10.0, 16.0),
            (Self::Heat, 3..) => (6.0, 10.0),
            (Self::Hunger, 3) => (45.0, 80.0),
            (Self::Hunger, 4) => (30.0, 50.0),
            (Self::Hunger, 5..) => (20.0, 35.0),
            _ => return None,
        })
    }

    /// Eased from `was` to `now`: worth a breath of relief (warmed through, fed).
    pub fn relieved(self, was: u8, now: u8) -> bool {
        match self {
            Self::Chill => was >= 2 && now <= 1,
            Self::Hunger => was >= 3 && now <= 2,
            Self::Heat => was >= 2 && now == 0,
            Self::Weary => false,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Self::Weary => "needs.yawn",
            Self::Chill => "needs.shiver",
            Self::Heat => "needs.pant",
            Self::Hunger => "needs.stomach",
        }
    }
}

/// What is known of each player's needs.
#[derive(Resource, Default)]
pub struct Bodies {
    held: HashMap<Entity, Body>,
}

#[derive(Default, Clone, Copy)]
struct Body {
    levels: [u8; 4],
    /// When each need is next heard, s (0: not yet scheduled).
    next: [f64; 4],
}

fn foley(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> (Foley, Rec<'_>, Noise) {
    // Breaths are soft noise through narrow bands: the synthesis brought up to be heard.
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4e45_4544));
    f.synth = BREATH_SYNTH;
    (
        f,
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x424f_4459),
        },
        Noise::new(seed | 1),
    )
}

/// A voiced take in the speaker's register: `base_m` or `base_f` first, then either.
fn voiced(
    f: &mut Foley,
    rec: &mut Rec,
    base: &str,
    male: bool,
    at: f32,
    rms: f32,
    max_s: f32,
) -> bool {
    let (own, other) = if male { ("_m", "_f") } else { ("_f", "_m") };
    rec.take(f, &format!("{base}{own}"), at, rms, max_s)
        || rec.take(f, base, at, rms, max_s)
        || rec.take(f, &format!("{base}{other}"), at, rms, max_s)
}

/// A breath through the mouth, synthesized: noise round `hz`, swelling over `attack`.
fn breath(
    f: &mut Foley,
    at: f32,
    len: f32,
    hz: f32,
    amp: f32,
    attack: f32,
) -> &mut crate::foley::Burst {
    let fs = f.fs;
    f.burst(at, len, Biquad::bandpass(fs, hz, 0.8), amp, attack)
}

/// A shiver: a trembling breath out through the teeth, the teeth chattering with it from
/// Very cold (`level` 3) on.
pub(crate) fn shiver_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    level: u8,
    male: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let hard = level >= 4;
    if !voiced(
        &mut f,
        &mut rec,
        "shiver",
        male,
        0.0,
        0.03,
        if hard { 2.6 } else { 1.8 },
    ) {
        // In, then out in shudders: the breath shaken at a few hertz by the jaw.
        breath(&mut f, 0.0, 0.45, 1_300.0, 0.05, 0.6);
        let s = breath(&mut f, 0.5, 1.3, 900.0, 0.07, 0.1);
        s.wobble = 0.8;
        s.glide = Some((1_000.0, 700.0, 0.8));
    }
    if level >= 3 {
        let at = 0.35 + rng.range(0.0, 0.3);
        if !rec.take(&mut f, "chatter", at, if hard { 0.025 } else { 0.015 }, 1.6) {
            // Teeth knocking, a dozen times a second.
            let n = if hard { 22 } else { 12 };
            for k in 0..n {
                let t = at + k as f32 / rng.range(11.0, 14.0);
                f.burst(
                    t,
                    0.012,
                    Biquad::bandpass(fs, rng.range(2_600.0, 3_400.0), 2.0),
                    0.08,
                    0.05,
                );
            }
        }
    }
    f.last(3.0);
    f
}

/// Breathing hard in the heat: a few heavy breaths in and out.
pub(crate) fn pant_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    level: u8,
    male: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !voiced(&mut f, &mut rec, "pant", male, 0.0, 0.02, 2.4) {
        let n = if level >= 3 { 5 } else { 3 };
        let pace = if level >= 3 { 0.42 } else { 0.55 };
        for k in 0..n {
            let t = k as f32 * pace * 2.0;
            breath(
                &mut f,
                t,
                pace * 0.8,
                rng.range(1_100.0, 1_400.0),
                0.035,
                0.5,
            );
            breath(
                &mut f,
                t + pace,
                pace * 0.9,
                rng.range(800.0, 1_000.0),
                0.05,
                0.2,
            );
        }
    }
    f.last(3.0);
    f
}

/// A yawn: the long voiced breath in, the jaw open, out with a sigh.
pub(crate) fn yawn_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    male: bool,
) -> Foley {
    let (mut f, mut rec, _) = foley(fs, seed, recordings, wait);
    if !voiced(&mut f, &mut rec, "yawn", male, 0.0, 0.03, 3.5) {
        let low = if male { 1.0 } else { 1.5 };
        let s = breath(&mut f, 0.0, 1.6, 500.0 * low, 0.05, 0.6);
        s.glide = Some((450.0 * low, 900.0 * low, 0.7));
        let s = breath(&mut f, 1.5, 1.2, 700.0 * low, 0.04, 0.15);
        s.glide = Some((800.0 * low, 400.0 * low, 0.6));
    }
    f.last(4.0);
    f
}

/// The stomach growling: a low gurgle rolling round the gut.
pub(crate) fn stomach_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    level: u8,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let rms = if level >= 5 { 0.03 } else { 0.02 };
    if !rec.take(&mut f, "stomach", 0.0, rms, 2.5) {
        let len = rng.range(0.9, 1.6);
        let s = f.burst(0.0, len, Biquad::bandpass(fs, 160.0, 1.4), 0.05, 0.3);
        s.grains = 0.6;
        s.glide = Some((140.0, rng.range(220.0, 320.0), 0.6));
    }
    f.last(3.0);
    f
}

/// Relief: warmed through or fed, a long breath out.
pub(crate) fn relief_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    male: bool,
) -> Foley {
    let (mut f, mut rec, _) = foley(fs, seed, recordings, wait);
    if !voiced(&mut f, &mut rec, "relief", male, 0.0, 0.025, 2.0) {
        let low = if male { 1.0 } else { 1.4 };
        let s = breath(&mut f, 0.0, 1.3, 800.0 * low, 0.05, 0.1);
        s.glide = Some((900.0 * low, 550.0 * low, 0.7));
    }
    f.last(2.5);
    f
}

/// Food that turned: a gag, then a retch.
pub(crate) fn retch_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    male: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !voiced(&mut f, &mut rec, "retch", male, 0.0, 0.035, 2.5) {
        let low = if male { 1.0 } else { 1.4 };
        for t in [0.0f32, 0.55] {
            let s = f.burst(
                t,
                rng.range(0.3, 0.45),
                Biquad::bandpass(fs, 380.0 * low, 1.0),
                0.04,
                0.15,
            );
            s.grains = 0.5;
            s.glide = Some((450.0 * low, 280.0 * low, 0.8));
        }
    }
    f.last(3.0);
    f
}

/// The sound of `need` at `level`.
fn need_sound(
    need: Need,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    level: u8,
    male: bool,
) -> Foley {
    match need {
        Need::Weary => yawn_sound(fs, seed, recordings, wait, male),
        Need::Chill => shiver_sound(fs, seed, recordings, wait, level, male),
        Need::Heat => pant_sound(fs, seed, recordings, wait, level, male),
        Need::Hunger => stomach_sound(fs, seed, recordings, wait, level),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn needs_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    looks: Looks,
    mut state: ResMut<Bodies>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.needs;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let near = |e: Entity| -> Option<DVec3> {
        let at = places.get(e).ok()?.translation();
        (at.distance(ears) < PLAYER_M).then_some(at)
    };
    let male =
        |e: Entity| look_of(&looks, e).map_or(e.to_bits().is_multiple_of(2), |(sex, _)| sex >= 0.5);
    let mut play = |audio: &mut Audio, f: Foley, e: Entity, at: DVec3, name: &str, delay: f32| {
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.5, RANGE_M)
                .follow(e)
                .delay(delay)
                .gain_db(BODY_DB)
                .reverb(0.15),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: 0.1,
            });
        }
        id
    };
    // Not from the mixer's seeds: drawing one every frame would reshuffle every other sound.
    let mut rng = Noise::new((now * 1_000.0) as u64 | 1);

    for s in stories.read() {
        let Some(who) = s.actor else {
            continue;
        };
        match s.kind.as_str() {
            "need" => {
                let Some(need) = Need::of(&s.item) else {
                    continue;
                };
                let level = s.amount.clamp(0.0, 9.0) as u8;
                let body = state.held.entry(who).or_default();
                let was = body.levels[need.index()];
                body.levels[need.index()] = level;
                // Worse: heard now (the moment it is felt), then every so often.
                body.next[need.index()] = match need.every(level) {
                    Some(_) if level > was => now,
                    Some((lo, hi)) => now + rng.range(lo as f32, hi as f32) as f64,
                    None => 0.0,
                };
                if running
                    && need.relieved(was, level)
                    && let Some(at) = near(who)
                {
                    let seed = audio.next_seed();
                    let f = relief_sound(fs, seed, &mut recordings, wait, male(who));
                    play(&mut audio, f, who, at, "needs.relief", 0.3);
                }
            }
            // The one poisoned: the target when a poisoner is the actor (a slipped drop, a
            // thrown brew), else the actor.
            "poisoned" => {
                let who = s.target.unwrap_or(who);
                if running && let Some(at) = near(who) {
                    let seed = audio.next_seed();
                    let f = retch_sound(fs, seed, &mut recordings, wait, male(who));
                    play(&mut audio, f, who, at, "needs.retch", 1.2);
                }
            }
            _ => {}
        }
    }

    // Each need heard when its time comes, on a player near the ears.
    state.held.retain(|e, _| places.get(*e).is_ok());
    let due: Vec<(Entity, Need, u8)> = state
        .held
        .iter()
        .flat_map(|(e, b)| {
            Need::ALL.into_iter().filter_map(move |n| {
                let i = n.index();
                (b.next[i] > 0.0 && b.next[i] <= now).then_some((*e, n, b.levels[i]))
            })
        })
        .collect();
    for (e, need, level) in due {
        let Some((lo, hi)) = need.every(level) else {
            continue;
        };
        if let Some(b) = state.held.get_mut(&e) {
            b.next[need.index()] = now + rng.range(lo as f32, hi as f32) as f64;
        }
        let Some(at) = near(e) else {
            continue;
        };
        if !running {
            continue;
        }
        let seed = audio.next_seed();
        let f = need_sound(need, fs, seed, &mut recordings, wait, level, male(e));
        let _: VoiceId = play(&mut audio, f, e, at, need.cue(), 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(mut f: Foley) -> Vec<f32> {
        let mut out = vec![0.0; (f.len as usize).max(1)];
        crate::Sound::fill(&mut f, &mut out);
        out
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn worse_needs_come_oftener_and_comfort_is_silent() {
        assert!(Need::Chill.every(1).is_none() && Need::Hunger.every(2).is_none());
        let (_, slow) = Need::Chill.every(2).unwrap();
        let (_, fast) = Need::Chill.every(4).unwrap();
        assert!(fast < slow);
        assert!(Need::Weary.every(2).unwrap().1 < Need::Weary.every(1).unwrap().0);
        assert!(Need::Chill.relieved(3, 1) && !Need::Chill.relieved(1, 0));
        assert!(Need::Hunger.relieved(4, 1) && !Need::Weary.relieved(2, 0));
        assert_eq!(Need::of("need.chill"), Some(Need::Chill));
        assert_eq!(Need::of("item.bread"), None);
    }

    #[test]
    fn every_body_sound_is_heard_synthesized() {
        let fs = 48_000.0;
        let mut rec = Recordings::with_root("/nonexistent");
        for (k, f) in [
            shiver_sound(fs, 1, &mut rec, false, 4, true),
            pant_sound(fs, 2, &mut rec, false, 3, false),
            yawn_sound(fs, 3, &mut rec, false, true),
            stomach_sound(fs, 4, &mut rec, false, 5),
            relief_sound(fs, 5, &mut rec, false, false),
            retch_sound(fs, 6, &mut rec, false, true),
        ]
        .into_iter()
        .enumerate()
        {
            let x = render(f);
            assert!(rms(&x) > 1e-3, "sound {k} is silent");
            assert!(x.iter().all(|v| v.abs() < 1.0), "sound {k} clips");
        }
    }
}
