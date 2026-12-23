//! Animals heard eating and drinking. The deer, sheep, goats and horses graze head down most
//! of the day and the boars root about, but it was silent: only their heads went down. Now a
//! grazing animal close by is heard at it, a mouthful at a time: the grass torn off with a jerk
//! of the head, then chewed, then the next. A horse's tear is a loud rip and its chewing a slow
//! heavy grind; a sheep's or a deer's are quicker and lighter; a rabbit only nibbles, heard
//! close. A boar snuffles and snorts with its snout in the earth. At the water's edge the same
//! head-down is drinking: a horse or a deer sucks and gulps, a dog, a wolf or a fox laps.
//!
//! An animal eats while its `graze` animation param is up (the NPC AI's head down: grazing,
//! drinking, a wolf at a kill); it drinks when there is water under its muzzle. A mouthful
//! once begun is finished (it chews on with its head up). What it is comes from its
//! [`BodyRequest`]'s kind (or breed), else from the species it last called as.
//!
//! From recordings where the takes are in (`assets/audio/grazing.json`: `graze_big`,
//! `graze_small`, `nibble`, `snuffle`, `lap`, `slurp`), synthesized otherwise. Only the
//! nearest few are heard ([`MAX_EATERS`]), each within its own reach ([`Eater::reach`]).

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::{AnimalCall, Env, StoryEvent};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animals heard eating at once, the nearest.
pub const MAX_EATERS: usize = 6;
/// Water this deep under the muzzle makes head-down drinking, m.
const DRINK_DEPTH_M: f32 = 0.02;

/// Recorded takes: `graze_big` (a horse or cow tearing grass and chewing), `graze_small` (sheep
/// and goats), `nibble` (a rabbit), `snuffle` (a pig rooting), `lap` (a dog drinking), `slurp`
/// (a horse or cow drinking).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/grazing.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/grazing.json: {e}");
                Vec::new()
            })
    })
}

/// How an animal eats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Eater {
    /// Horses, ponies, cattle: a loud rip, a slow heavy grind.
    Big,
    /// Deer, sheep, goats, ibex, chamois: quicker, lighter.
    Small,
    /// Rabbits and hares: a nibble.
    Nibbler,
    /// Boars and pigs: the snout in the earth.
    Rooter,
    /// Dogs, wolves, foxes, bears: only heard drinking, lapping.
    Lapper,
}

impl Eater {
    /// How a body kind, breed or species eats (`None`: not heard).
    pub fn of(kind: &str) -> Option<Self> {
        let k = kind.to_ascii_lowercase();
        Some(match k.as_str() {
            "horse" | "pony" | "wild_horse" | "cow" | "ox" | "cattle" | "bull" | "donkey"
            | "mule" | "moose" | "elk" => Eater::Big,
            k if crate::riding::rideable(k) => Eater::Big,
            "deer" | "stag" | "hind" | "reindeer" | "sheep" | "ram" | "goat" | "ibex"
            | "steinbock" | "chamois" => Eater::Small,
            "rabbit" | "hare" => Eater::Nibbler,
            "boar" | "pig" | "sow" => Eater::Rooter,
            "dog" | "wolf" | "fox" | "bear" | "cat" => Eater::Lapper,
            _ => return None,
        })
    }

    /// Heard within, m.
    pub fn reach(self) -> f32 {
        match self {
            Eater::Big => 20.0,
            Eater::Small => 14.0,
            Eater::Nibbler => 5.0,
            Eater::Rooter => 22.0,
            Eater::Lapper => 12.0,
        }
    }

    /// The muzzle, head down, ahead of the feet, m.
    fn muzzle(self) -> f64 {
        match self {
            Eater::Big => 1.0,
            Eater::Small | Eater::Rooter | Eater::Lapper => 0.6,
            Eater::Nibbler => 0.15,
        }
    }

    /// Whether it is heard eating (not only drinking).
    fn grazes(self) -> bool {
        self != Eater::Lapper
    }
}

/// One thing heard: a mouthful eaten, or a draught drunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouthful {
    Eat(Eater),
    Drink(Eater),
    /// A horse taking a treat from the hand: `crunchy` an apple, a turnip, a carrot; else oats.
    FromHand {
        crunchy: bool,
    },
}

impl Mouthful {
    fn cue(self) -> &'static str {
        match self {
            Mouthful::Eat(Eater::Rooter) => "grazing.snuffle",
            Mouthful::Eat(_) => "grazing.graze",
            Mouthful::Drink(Eater::Lapper) => "grazing.lap",
            Mouthful::Drink(_) => "grazing.drink",
            Mouthful::FromHand { .. } => "grazing.from_hand",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Mouthful::Eat(Eater::Big) => 0.0,
            Mouthful::Eat(Eater::Small) => -3.0,
            Mouthful::Eat(Eater::Nibbler) => -9.0,
            Mouthful::Eat(Eater::Rooter) => -1.0,
            Mouthful::Eat(Eater::Lapper) => -6.0,
            Mouthful::Drink(Eater::Lapper) => -3.0,
            Mouthful::Drink(_) => -4.0,
            Mouthful::FromHand { .. } => 0.0,
        }
    }
}

/// Grass torn off: a quick rip of many little snaps.
fn tear(f: &mut Foley, at: f32, big: bool, rng: &mut Noise) -> f32 {
    let fs = f.fs;
    let len = if big {
        rng.range(0.14, 0.24)
    } else {
        rng.range(0.07, 0.13)
    };
    let s = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(2_200.0, 3_800.0), 0.8),
        if big { 0.16 } else { 0.1 },
        0.01,
    );
    s.grains = 0.7;
    let snaps = if big { 9 } else { 5 };
    for _ in 0..snaps {
        f.strike(
            at + rng.range(0.0, len),
            0.0008,
            rng.range(0.05, 0.12),
            modes(fs, rng.range(2_500.0, 5_000.0), &[(1.0, 0.008, 1.0)]),
        );
    }
    at + len
}

/// One chew: the molars grinding the cud, a soft wet crunch.
fn chew(f: &mut Foley, at: f32, big: bool, rng: &mut Noise) {
    let fs = f.fs;
    let len = if big {
        rng.range(0.16, 0.24)
    } else {
        rng.range(0.08, 0.13)
    };
    let s = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(700.0, 1_400.0), 0.7),
        if big { 0.09 } else { 0.06 },
        0.25 * len,
    );
    s.grains = 0.55;
    // The jaw closing.
    f.strike(
        at + 0.4 * len,
        0.003,
        if big { 0.12 } else { 0.07 },
        modes(fs, rng.range(160.0, 240.0), &[(1.0, 0.03, 1.0)]),
    );
}

/// A mouthful of grass: torn off, then chewed. Ends at.
fn graze(f: &mut Foley, rec: &mut Rec, eater: Eater, rng: &mut Noise) -> f32 {
    let (take, rms, max) = match eater {
        Eater::Big => ("graze_big", 0.05, rng.range(2.5, 4.0)),
        Eater::Nibbler => ("nibble", 0.03, rng.range(1.2, 2.2)),
        _ => ("graze_small", 0.04, rng.range(1.8, 3.0)),
    };
    if rec.take(f, take, 0.0, rms, max) {
        return max;
    }
    let big = eater == Eater::Big;
    let (period, chews) = match eater {
        Eater::Big => (rng.range(0.7, 0.85), rng.range(3.0, 5.0)),
        Eater::Nibbler => (rng.range(0.18, 0.24), rng.range(5.0, 9.0)),
        _ => (rng.range(0.42, 0.55), rng.range(3.0, 6.0)),
    };
    let mut t = 0.0;
    // A bite or two torn off, the head jerked up a little.
    let bites = if eater == Eater::Nibbler {
        0
    } else {
        1 + (rng.next_u32() % 2)
    };
    for _ in 0..bites {
        t = tear(f, t, big, rng) + rng.range(0.15, 0.3);
    }
    for _ in 0..chews as usize {
        chew(f, t, big, rng);
        t += period * rng.range(0.92, 1.08);
    }
    t
}

/// A boar's snout in the earth: snuffling huffs, the soil pushed about, now and then a snort.
fn snuffle(f: &mut Foley, rec: &mut Rec, rng: &mut Noise) -> f32 {
    let max = rng.range(1.6, 2.8);
    if rec.take(f, "snuffle", 0.0, 0.05, max) {
        return max;
    }
    let fs = f.fs;
    let mut t = 0.0;
    while t < max {
        let len = rng.range(0.08, 0.2);
        let s = f.burst(
            t,
            len,
            Biquad::bandpass(fs, rng.range(450.0, 900.0), 1.1),
            rng.range(0.06, 0.12),
            0.3 * len,
        );
        s.wobble = rng.range(18.0, 30.0);
        s.grains = 0.2;
        t += len + rng.range(0.04, 0.14);
    }
    // Soil pushed about.
    let s = f.burst(
        0.1,
        max - 0.2,
        Biquad::bandpass(fs, 1_800.0, 0.6),
        0.03,
        0.3,
    );
    s.grains = 0.6;
    if rng.chance(0.4) {
        let at = rng.range(0.2, max - 0.4);
        let s = f.burst(at, 0.25, Biquad::bandpass(fs, 320.0, 1.5), 0.16, 0.02);
        s.wobble = 40.0;
    }
    max
}

/// A dog, wolf or fox lapping: quick wet tongue strokes, three or four a second.
fn lap(f: &mut Foley, rec: &mut Rec, rng: &mut Noise) -> f32 {
    let max = rng.range(1.5, 3.0);
    if rec.take(f, "lap", 0.0, 0.04, max) {
        return max;
    }
    let fs = f.fs;
    let period = rng.range(0.24, 0.32);
    let mut t = 0.0;
    while t < max {
        f.strike(
            t,
            0.002,
            rng.range(0.08, 0.14),
            modes(
                fs,
                rng.range(900.0, 1_500.0),
                &[(1.0, 0.025, 1.0), (1.7, 0.015, 0.4)],
            ),
        );
        let s = f.burst(
            t + 0.01,
            0.05,
            Biquad::bandpass(fs, rng.range(1_600.0, 2_600.0), 1.0),
            0.05,
            0.005,
        );
        s.grains = 0.3;
        t += period * rng.range(0.9, 1.1);
    }
    max
}

/// A horse, deer or sheep drinking: lips sucking at the surface, a gulp or two.
fn slurp(f: &mut Foley, rec: &mut Rec, rng: &mut Noise) -> f32 {
    let max = rng.range(1.8, 3.2);
    if rec.take(f, "slurp", 0.0, 0.04, max) {
        return max;
    }
    let fs = f.fs;
    let mut t = 0.0;
    while t < max {
        let len = rng.range(0.35, 0.7);
        let a = rng.range(500.0, 800.0);
        let s = f.burst(t, len, Biquad::bandpass(fs, a, 2.0), 0.05, 0.3 * len);
        s.glide = Some((a, a * 1.6, 2.0));
        s.grains = 0.15;
        // The gulp, felt in the throat.
        f.strike(
            t + len + 0.05,
            0.006,
            0.14,
            modes(fs, rng.range(140.0, 200.0), &[(1.0, 0.06, 1.0)]),
        );
        t += len + rng.range(0.3, 0.5);
    }
    max
}

/// A treat taken off the palm: the lips whiffling over it, an apple crunched in two or oats
/// gathered up, slow heavy chewing, and a soft blow through the nose after. Ends at.
fn from_hand(f: &mut Foley, rec: &mut Rec, crunchy: bool, rng: &mut Noise) -> f32 {
    let fs = f.fs;
    // The muzzle's breath and lips working over the hand.
    let lips = if crunchy { 0.45 } else { 1.0 };
    let mut t = 0.0;
    while t < lips {
        let w = f.burst(
            t,
            rng.range(0.06, 0.12),
            Biquad::bandpass(fs, rng.range(500.0, 1_100.0), 0.8),
            0.035,
            0.02,
        );
        w.grains = 0.3;
        t += rng.range(0.08, 0.16);
    }
    let mut t = lips + 0.05;
    if crunchy {
        // Bitten through: a wet crack, and the halves crunched.
        if !rec.take(f, "bite", t, 0.035, 0.6) {
            for _ in 0..7 {
                f.strike(
                    t + rng.range(0.0, 0.08),
                    0.001,
                    rng.range(0.08, 0.16),
                    modes(fs, rng.range(1_200.0, 2_400.0), &[(1.0, 0.01, 1.0)]),
                );
            }
            f.burst(t, 0.12, Biquad::bandpass(fs, 1_600.0, 0.7), 0.1, 0.004);
        }
        t += 0.55;
    }
    // Slow heavy chews, crunching at first if it was an apple.
    for k in 0..rng.range(5.0, 7.0) as usize {
        if crunchy && k < 3 && rec.take(f, "chew", t, 0.03 / (k + 1) as f32, 0.4) {
            // The recording's crunch carries the jaw too.
        } else {
            chew(f, t, true, rng);
        }
        t += rng.range(0.62, 0.78);
    }
    // A soft, contented blow.
    if !rec.take(f, "horse_snort", t, 0.012, 1.2) {
        let b = f.burst(t, 0.5, Biquad::bandpass(fs, 380.0, 0.9), 0.05, 0.08);
        b.wobble = 20.0;
    }
    t + 0.9
}

/// One mouthful (or draught) heard.
pub(crate) fn mouthful_sound(
    fs: f32,
    m: Mouthful,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4752_415a));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4d4f_5554),
    };
    let len = match m {
        Mouthful::Eat(Eater::Rooter) => snuffle(&mut f, &mut rec, &mut rng),
        Mouthful::Eat(e) => graze(&mut f, &mut rec, e, &mut rng),
        Mouthful::Drink(Eater::Lapper) => lap(&mut f, &mut rec, &mut rng),
        Mouthful::Drink(_) => slurp(&mut f, &mut rec, &mut rng),
        Mouthful::FromHand { crunchy } => from_hand(&mut f, &mut rec, crunchy, &mut rng),
    };
    f.last(len + 0.1);
    (f, len)
}

struct Eating {
    /// When the next mouthful may begin, s.
    next: f64,
}

/// The animals heard eating, and what each last called as.
#[derive(Resource, Default)]
pub struct Grazing {
    eating: HashMap<Entity, Eating>,
    called_as: HashMap<Entity, String>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn grazing_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    mut calls: MessageReader<AnimalCall>,
    bodies: Query<(
        Entity,
        &AnimationParams,
        &GlobalTransform,
        Option<&BodyRequest>,
    )>,
    mut state: ResMut<Grazing>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    for c in calls.read() {
        st.called_as
            .entry(c.entity)
            .or_insert_with(|| c.species.clone());
    }
    if !audio.is_running() || !settings.animals || !settings.grazing {
        st.eating.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();

    // The nearest heads down within their reach.
    let mut heads: Vec<(f64, Entity, Eater, DVec3)> = bodies
        .iter()
        .filter(|(_, p, ..)| p.get("graze") > 0.5)
        .filter_map(|(e, _, t, body)| {
            let eater = body
                .and_then(|b| Eater::of(&b.kind))
                .or_else(|| st.called_as.get(&e).and_then(|s| Eater::of(s)))?;
            let mut ahead = t.forward().as_dvec3();
            ahead.y = 0.0;
            let ahead = ahead.normalize_or_zero();
            let muzzle = t.translation() + ahead * eater.muzzle() + DVec3::Y * 0.2;
            let d = muzzle.distance(ears);
            (d < f64::from(eater.reach())).then_some((d, e, eater, muzzle))
        })
        .collect();
    heads.sort_by(|a, b| a.0.total_cmp(&b.0));
    heads.truncate(MAX_EATERS);
    st.eating.retain(|e, _| heads.iter().any(|h| h.1 == *e));
    st.called_as.retain(|e, _| bodies.contains(*e));

    for (_, who, eater, muzzle) in heads {
        let eating = st.eating.entry(who).or_insert_with(|| {
            // Not all heads go down on the same beat.
            let mut rng = Noise::new(who.to_bits() | 1);
            Eating {
                next: now + f64::from(rng.range(0.0, 1.2)),
            }
        });
        if now < eating.next {
            continue;
        }
        let drinking = env
            .water(muzzle + DVec3::Y * 2.0)
            .is_some_and(|w| w.depth > DRINK_DEPTH_M && w.surface_height > muzzle.y - 0.6);
        let m = if drinking {
            Mouthful::Drink(eater)
        } else if eater.grazes() {
            Mouthful::Eat(eater)
        } else {
            // A wolf head down, not at the water: sniffing about, or at a kill (not voiced).
            eating.next = now + 1.0;
            continue;
        };
        st.played += 1;
        let seed = 0x4752_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ who.to_bits();
        let (f, len) = mouthful_sound(fs, m, seed, &mut recordings, wait);
        let mut rng = Noise::new(seed ^ 0x4741_5053);
        eating.next = now + f64::from(len) + f64::from(rng.range(0.3, 1.4));
        let at = if drinking {
            muzzle - DVec3::Y * 0.1
        } else {
            muzzle
        };
        let opts = PlayOptions::at(at)
            .range(1.0, eater.reach())
            .gain_db(m.gain_db())
            .reverb(0.15)
            .outdoors();
        let id = audio.play_boxed(Box::new(f), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: m.cue().into(),
                loudness: 0.05,
            });
        }
    }
}

/// A horse fed from the hand heard within, m.
pub const FED_M: f32 = 12.0;

/// A horse fed from the hand (the RPG's story event `horse_fed`, the horse the target, the
/// treat the item): heard at its muzzle, head up at the hand.
pub(crate) fn fed_from_hand(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut played: Local<u64>,
) {
    if !audio.is_running() || !settings.animals || !settings.grazing {
        stories.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for s in stories.read() {
        if s.kind != "horse_fed" {
            continue;
        }
        let Some(t) = s.target.and_then(|e| places.get(e).ok()) else {
            continue;
        };
        let mut ahead = t.forward().as_dvec3();
        ahead.y = 0.0;
        let muzzle = t.translation() + ahead.normalize_or_zero() * 1.0 + DVec3::Y * 1.3;
        if muzzle.distance(ears) >= f64::from(FED_M) {
            continue;
        }
        let m = Mouthful::FromHand {
            crunchy: !s.item.to_ascii_lowercase().contains("oat"),
        };
        *played += 1;
        let seed = 0x4645_0000 ^ played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = mouthful_sound(fs, m, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(muzzle)
                .range(1.0, FED_M)
                .gain_db(m.gain_db())
                .reverb(0.2),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(muzzle),
                name: m.cue().into(),
                loudness: 0.05,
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
    fn eaters_are_told_from_their_bodies_and_calls() {
        assert_eq!(Eater::of("horse"), Some(Eater::Big));
        assert_eq!(Eater::of("wild_horse"), Some(Eater::Big));
        assert_eq!(Eater::of("Sheep"), Some(Eater::Small));
        assert_eq!(Eater::of("steinbock"), Some(Eater::Small));
        assert_eq!(Eater::of("rabbit"), Some(Eater::Nibbler));
        assert_eq!(Eater::of("boar"), Some(Eater::Rooter));
        assert_eq!(Eater::of("wolf"), Some(Eater::Lapper));
        assert_eq!(Eater::of("rat"), None);
        assert_eq!(Eater::of("human"), None);
        assert!(!Eater::Lapper.grazes() && Eater::Rooter.grazes());
        assert!(Eater::Nibbler.reach() < Eater::Small.reach());
    }

    #[test]
    fn every_mouthful_is_heard_and_none_clip_and_a_horse_outdoes_a_rabbit() {
        let mut rec = Recordings::default();
        let mut peak_of = |m: Mouthful| {
            let (mut f, len) = mouthful_sound(FS, m, 11, &mut rec, false);
            assert!(len > 0.5 && len < 5.0, "{m:?} {len}");
            let mut buf = vec![0.0f32; (5.5 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{m:?} {peak}");
            peak
        };
        let horse = peak_of(Mouthful::Eat(Eater::Big));
        peak_of(Mouthful::Eat(Eater::Small));
        let rabbit = peak_of(Mouthful::Eat(Eater::Nibbler));
        peak_of(Mouthful::Eat(Eater::Rooter));
        peak_of(Mouthful::Drink(Eater::Lapper));
        peak_of(Mouthful::Drink(Eater::Big));
        assert!(horse > rabbit, "{horse} {rabbit}");
    }

    #[test]
    fn a_treat_from_the_hand_is_crunched_and_chewed_or_gathered_up() {
        let mut rec = Recordings::default();
        for crunchy in [true, false] {
            let (mut f, len) =
                mouthful_sound(FS, Mouthful::FromHand { crunchy }, 3, &mut rec, false);
            assert!(len > 4.0 && len < 8.0, "{crunchy} {len}");
            let mut buf = vec![0.0f32; (9.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{crunchy} {peak}");
        }
    }
}
