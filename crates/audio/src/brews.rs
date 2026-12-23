//! Potions and poisons (the RPG's `potions.rs`), heard from the story and the things a brew
//! leaves in the world:
//!
//! * **Drunk** (story `drank`): the cork pulled, two or three gulps and a breath out. When the
//!   same body's item `use` was told a moment before, its own cork and gulp (`belongings.rs`)
//!   already said it.
//! * **A blade coated** (story `coated`): the cork, the oil dribbled on and worked along the
//!   steel with a cloth in long strokes.
//! * **A drop slipped into a cup** (story `slipped`): heard only close, a tiny plop.
//! * **Seen at it** (story `slip_seen`, the one who saw it the target): a sharp gasp.
//! * **A flask thrown** (story `threw`, and the brew's cloud: an entity named "… cloud"): the
//!   glass smashing where it lands with a puff, then the low hiss of the cloud settling while
//!   it lives, [`CLOUD_EVERY_S`] at a time.
//! * **Lock acid** (story `acid`, the lock the target, and the "Lock acid" entity while it
//!   eats): the vial poured on with a glug and a sizzle, then a fizz and spit while it eats;
//!   the lock giving (story `lock_eaten`) is a clunk and its shackle dropping.
//! * **Sleep** (story `fell_asleep`): the body slumping with a rustle and a thump and a long
//!   breath out; waking (story `woke`) a gasp.
//! * **Blackroot** (story `blackroot_death`): a choking gasp, a last groan and the fall.
//!
//! "poisoned" is the needs' (`needs.rs`: a retch on the one poisoned).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// A cloud's or an acid's hiss, heard a stretch this long at a time (s).
pub const CLOUD_EVERY_S: f64 = 3.0;
/// A `drank` this soon after the same body's `use` was already heard (s).
const SAME_DRINK_S: f64 = 1.5;
/// Clouds and acids heard at once, the nearest.
const MOST_HISSING: usize = 3;

/// A moment of a brew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brew {
    Drank,
    Coated,
    Slipped,
    SlipSeen,
    Smash,
    CloudHiss,
    AcidPoured,
    AcidFizz,
    LockEaten,
    FellAsleep,
    Woke,
    Blackroot,
}

impl Brew {
    /// Every one, for tests and tools.
    pub const ALL: [Brew; 12] = [
        Brew::Drank,
        Brew::Coated,
        Brew::Slipped,
        Brew::SlipSeen,
        Brew::Smash,
        Brew::CloudHiss,
        Brew::AcidPoured,
        Brew::AcidFizz,
        Brew::LockEaten,
        Brew::FellAsleep,
        Brew::Woke,
        Brew::Blackroot,
    ];

    fn cue(self) -> &'static str {
        match self {
            Brew::Drank => "brews.drank",
            Brew::Coated => "brews.coated",
            Brew::Slipped => "brews.slipped",
            Brew::SlipSeen => "brews.slip_seen",
            Brew::Smash => "brews.smash",
            Brew::CloudHiss => "brews.cloud",
            Brew::AcidPoured => "brews.acid",
            Brew::AcidFizz => "brews.fizz",
            Brew::LockEaten => "brews.lock_eaten",
            Brew::FellAsleep => "brews.fell_asleep",
            Brew::Woke => "brews.woke",
            Brew::Blackroot => "brews.blackroot",
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Brew::Slipped => 5.0,
            Brew::Smash => 30.0,
            Brew::AcidPoured | Brew::AcidFizz | Brew::LockEaten => 18.0,
            Brew::CloudHiss => 16.0,
            _ => 12.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Brew::Smash => 6.0,
            Brew::CloudHiss => 12.0,
            Brew::FellAsleep => 10.0,
            Brew::Slipped => 8.0,
            Brew::Coated => 7.0,
            _ => 4.0,
        }
    }

    /// Up from the body's feet (m).
    fn height(self) -> f64 {
        match self {
            Brew::Smash | Brew::CloudHiss => 0.2,
            Brew::AcidPoured | Brew::AcidFizz | Brew::LockEaten => 0.0,
            Brew::Slipped | Brew::Coated => 1.0,
            Brew::FellAsleep => 0.4,
            _ => 1.55,
        }
    }
}

/// Fizzing: tiny bubbles bursting, `len` s.
fn fizz(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(at, len, Biquad::highpass(fs, 2_500.0, 0.7), amp, len * 0.2);
    b.grains = 0.92;
    b.wobble = 4.0;
    let pops = (len * 12.0) as usize;
    for _ in 0..pops {
        let t = at + rng.range(0.0, len);
        f.strike(
            t,
            0.0002,
            amp * 0.5,
            modes(fs, rng.range(1_800.0, 4_000.0), &[(1.0, 0.004, 1.0)]),
        );
    }
}

/// A cork pulled with a squeak and a pop.
fn cork(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if rec.take(f, "cork", at, 0.02, 0.5) {
        return;
    }
    let fs = f.fs;
    f.strike(
        at,
        0.0004,
        0.06,
        modes(fs, rng.range(500.0, 700.0), &[(1.0, 0.02, 1.0)]),
    );
}

/// One moment; `look` the body's (sex, age).
pub(crate) fn brew_sound(
    fs: f32,
    what: Brew,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(100.0, 125.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4252_4557),
    };
    m.len = match what {
        Brew::Drank => {
            cork(&mut m.foley, &mut rng, &mut rec, 0.0);
            for k in 0..(2 + (rng.next_u32() % 2) as usize) {
                let at = 0.6 + 0.42 * k as f32;
                if !rec.take(&mut m.foley, "gulp", at, 0.03, 0.4) {
                    let fs = m.foley.fs;
                    m.foley.strike(
                        at,
                        0.002,
                        0.1,
                        modes(fs, rng.range(160.0, 220.0), &[(1.0, 0.05, 1.0)]),
                    );
                }
            }
            if !rec.take(&mut m.foley, "exhale", 1.9, 0.025, 0.9) {
                m.voice(
                    throat,
                    base * 0.9,
                    Some(base * 0.75),
                    "ah",
                    0.2,
                    1.9,
                    0.05,
                    2.5,
                    0.2,
                    0.4,
                );
            }
            2.9
        }
        Brew::Coated => {
            cork(&mut m.foley, &mut rng, &mut rec, 0.0);
            let fs = m.foley.fs;
            // The oil dribbled on.
            let b = m
                .foley
                .burst(0.4, 0.4, Biquad::lowpass(fs, 900.0, 0.8), 0.02, 0.1);
            b.wobble = 8.0;
            // Worked along the blade with a cloth: long strokes, the steel singing faintly.
            for k in 0..3 {
                let at = 1.0 + 0.7 * k as f32;
                let b = m.foley.burst(
                    at,
                    0.5,
                    Biquad::bandpass(fs, rng.range(2_200.0, 2_800.0), 0.8),
                    0.025,
                    0.2,
                );
                b.grains = 0.6;
                b.glide = Some((2_000.0, 3_000.0, 0.8));
                m.foley.strike(
                    at + 0.45,
                    0.0005,
                    0.01,
                    modes(
                        fs,
                        rng.range(3_200.0, 3_800.0),
                        &[(1.0, 0.3, 1.0), (2.7, 0.2, 0.4)],
                    ),
                );
            }
            3.4
        }
        Brew::Slipped => {
            if !rec.take(&mut m.foley, "plop", 0.0, 0.01, 0.4) {
                let fs = m.foley.fs;
                m.foley.strike(
                    0.0,
                    0.0003,
                    0.03,
                    modes(fs, rng.range(900.0, 1_300.0), &[(1.0, 0.03, 1.0)]),
                );
            }
            0.6
        }
        Brew::SlipSeen | Brew::Woke => {
            if !rec.take(&mut m.foley, "gasp", 0.0, 0.05, 0.8) {
                let fs = m.foley.fs;
                let b = m
                    .foley
                    .burst(0.0, 0.3, Biquad::bandpass(fs, 1_300.0, 1.2), 0.08, 0.5);
                b.glide = Some((1_000.0, 1_800.0, 1.2));
            }
            0.9
        }
        Brew::Smash => {
            if !rec.take(&mut m.foley, "glass", 0.0, 0.07, 1.0) {
                let fs = m.foley.fs;
                for _ in 0..8 {
                    let at = rng.range(0.0, 0.25);
                    m.foley.strike(
                        at,
                        0.0002,
                        rng.range(0.05, 0.15),
                        modes(
                            fs,
                            rng.range(2_500.0, 6_000.0),
                            &[(1.0, 0.08, 1.0), (1.7, 0.05, 0.5)],
                        ),
                    );
                }
            }
            // The brew bursting out in a puff.
            let fs = m.foley.fs;
            let b = m
                .foley
                .burst(0.02, 0.7, Biquad::lowpass(fs, 1_200.0, 0.7), 0.06, 0.05);
            b.glide = Some((1_400.0, 400.0, 0.7));
            1.2
        }
        Brew::CloudHiss => {
            let fs = m.foley.fs;
            let b = m.foley.burst(
                0.0,
                CLOUD_EVERY_S as f32 + 0.6,
                Biquad::bandpass(fs, rng.range(1_800.0, 2_600.0), 0.5),
                0.015,
                0.8,
            );
            b.wobble = 3.0;
            b.grains = 0.3;
            CLOUD_EVERY_S as f32 + 0.6
        }
        Brew::AcidPoured => {
            if !rec.take(&mut m.foley, "pour", 0.0, 0.02, 0.7) {
                let fs = m.foley.fs;
                let b = m
                    .foley
                    .burst(0.0, 0.5, Biquad::lowpass(fs, 1_000.0, 0.8), 0.03, 0.1);
                b.wobble = 10.0;
            }
            if !rec.take(&mut m.foley, "sizzle", 0.35, 0.03, 1.6) {
                fizz(&mut m.foley, &mut rng, 0.35, 1.5, 0.04);
            }
            2.0
        }
        Brew::AcidFizz => {
            fizz(
                &mut m.foley,
                &mut rng,
                0.0,
                CLOUD_EVERY_S as f32 + 0.5,
                0.025,
            );
            if rng.range(0.0, 1.0) < 0.5 {
                rec.take(&mut m.foley, "sizzle", rng.range(0.2, 1.5), 0.015, 1.2);
            }
            CLOUD_EVERY_S as f32 + 0.5
        }
        Brew::LockEaten => {
            let fs = m.foley.fs;
            // The bolt giving with a clunk, the shackle dropping and ringing on the stone.
            m.foley.strike(
                0.0,
                0.002,
                0.3,
                modes(
                    fs,
                    rng.range(320.0, 420.0),
                    &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.5), (4.1, 0.03, 0.3)],
                ),
            );
            for (k, at) in [0.35, 0.52, 0.62].into_iter().enumerate() {
                m.foley.strike(
                    at,
                    0.0004,
                    0.12 / (k + 1) as f32,
                    modes(
                        fs,
                        rng.range(1_700.0, 2_300.0),
                        &[(1.0, 0.25, 1.0), (2.4, 0.15, 0.5), (3.9, 0.08, 0.3)],
                    ),
                );
            }
            1.5
        }
        Brew::FellAsleep => {
            let fs = m.foley.fs;
            let b = m
                .foley
                .burst(0.0, 0.5, Biquad::bandpass(fs, 1_000.0, 0.6), 0.03, 0.2);
            b.grains = 0.5;
            m.foley.strike(
                0.45,
                0.006,
                0.25,
                modes(
                    fs,
                    rng.range(80.0, 110.0),
                    &[(1.0, 0.08, 1.0), (2.2, 0.04, 0.3)],
                ),
            );
            if !rec.take(&mut m.foley, "exhale", 0.9, 0.02, 1.2) {
                m.voice(
                    throat,
                    base * 0.85,
                    Some(base * 0.7),
                    "hm",
                    0.15,
                    0.9,
                    0.1,
                    1.8,
                    0.3,
                    0.4,
                );
            }
            let species = "snore_light";
            rec.take(&mut m.foley, species, 2.6, 0.012, 1.8);
            4.5
        }
        Brew::Blackroot => {
            if !rec.take(&mut m.foley, "gasp", 0.0, 0.05, 0.8) {
                let fs = m.foley.fs;
                let b = m
                    .foley
                    .burst(0.0, 0.4, Biquad::bandpass(fs, 1_100.0, 1.2), 0.07, 0.3);
                b.glide = Some((900.0, 1_500.0, 1.2));
            }
            let groan = if high { "winded_f" } else { "groan_m" };
            if !rec.take(&mut m.foley, groan, 0.9, 0.04, 1.4) {
                m.voice(
                    throat,
                    base,
                    Some(base * 0.7),
                    "uh",
                    0.4,
                    0.9,
                    0.1,
                    2.0,
                    0.3,
                    0.6,
                );
            }
            let fs = m.foley.fs;
            m.foley.strike(
                2.5,
                0.008,
                0.35,
                modes(
                    fs,
                    rng.range(70.0, 95.0),
                    &[(1.0, 0.1, 1.0), (2.1, 0.05, 0.3)],
                ),
            );
            3.4
        }
    };
    m.foley.last(m.len);
    m
}

/// Clouds and acids alive, and recent drinks.
#[derive(Resource, Default)]
pub struct Brewing {
    /// A cloud or acid's next stretch of hiss (s), and the one playing.
    next: HashMap<Entity, f64>,
    playing: HashMap<Entity, VoiceId>,
    /// Bodies whose item `use` was just heard (s).
    used: HashMap<Entity, f64>,
    played: u64,
}

/// What a named entity is, if a brew left it.
fn left_by_brew(name: &str) -> Option<Brew> {
    if name == "Lock acid" {
        Some(Brew::AcidFizz)
    } else if name.ends_with(" cloud") && !name.contains("storm") && !name.contains("rain") {
        Some(Brew::CloudHiss)
    } else {
        None
    }
}

/// Potions and poisons heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn brew_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    named: Query<(Entity, &Name, &GlobalTransform)>,
    added: Query<(Entity, &Name), Added<Name>>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Brewing>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.used.retain(|_, t| now - *t < SAME_DRINK_S);
    // Where, what, the body (followed when it is one) and its look.
    let mut moments: Vec<(DVec3, Brew, Option<Entity>)> = Vec::new();
    let pos = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
    for ev in stories.read() {
        let (who, what) = match ev.kind.as_str() {
            "use" => {
                if let Some(a) = ev.actor {
                    st.used.insert(a, now);
                }
                continue;
            }
            "drank" => {
                if ev.actor.is_some_and(|a| st.used.contains_key(&a)) {
                    continue;
                }
                (ev.actor, Brew::Drank)
            }
            "coated" => (ev.actor, Brew::Coated),
            "slipped" => (ev.target.or(ev.actor), Brew::Slipped),
            "slip_seen" => (ev.target, Brew::SlipSeen),
            "acid" => (ev.target.or(ev.actor), Brew::AcidPoured),
            "lock_eaten" => (ev.target.or(ev.actor), Brew::LockEaten),
            "fell_asleep" => (ev.actor, Brew::FellAsleep),
            // Shaken awake in bed, the actor the waker: sleepers.rs hears it getting up.
            "woke" if ev.item != "shaken" => (ev.actor, Brew::Woke),
            "blackroot_death" => (ev.actor, Brew::Blackroot),
            _ => continue,
        };
        if let Some(p) = pos(who) {
            moments.push((p, what, who));
        }
    }
    // A thrown flask's cloud: the smash where it appears.
    for (e, name) in &added {
        if left_by_brew(name.as_str()) == Some(Brew::CloudHiss)
            && let Some(p) = pos(Some(e))
        {
            moments.push((p, Brew::Smash, None));
        }
    }
    // The hiss of clouds and acids while they live, the nearest few.
    let ears = audio.listener_position();
    let mut alive: Vec<(f64, Entity, DVec3, Brew)> = named
        .iter()
        .filter_map(|(e, n, t)| {
            let what = left_by_brew(n.as_str())?;
            let p = t.translation();
            Some((p.distance(ears), e, p, what))
        })
        .collect();
    alive.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let live: Vec<Entity> = alive.iter().map(|a| a.1).collect();
    st.next.retain(|e, _| live.contains(e));
    st.playing.retain(|e, id| {
        let on = live.contains(e);
        if !on {
            audio.stop(*id, 0.4);
        }
        on
    });
    for (_, e, p, what) in alive.into_iter().take(MOST_HISSING) {
        // A new cloud's hiss starts as its puff dies down; an acid's after its pour.
        let first = if what == Brew::CloudHiss { 0.8 } else { 1.8 };
        let next = st.next.entry(e).or_insert(now + first);
        if now >= *next {
            *next = now + CLOUD_EVERY_S;
            moments.push((p, what, Some(e)));
        }
    }
    if !audio.is_running() || !settings.brews {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, what, who) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x4252_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = who.and_then(|e| look_of(&looks, e));
        let m = brew_sound(fs, what, seed, look, &mut recordings, wait);
        let at = p + DVec3::Y * what.height();
        let mut opts = PlayOptions::at(at)
            .range(1.0, what.reach())
            .gain_db(what.gain_db())
            .reverb(0.2);
        if let Some(e) = who {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(m), opts);
        if let Some(e) = who
            && matches!(what, Brew::CloudHiss | Brew::AcidFizz)
            && !id.is_none()
        {
            st.playing.insert(e, id);
        }
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.08,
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
    fn every_brew_moment_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in Brew::ALL {
            for (seed, look) in [(3, None), (8, Some((0.0, 0.4))), (21, Some((1.0, 0.7)))] {
                let mut m = brew_sound(FS, what, seed, look, &mut rec, false);
                let mut buf = vec![0.0f32; (8.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn a_brews_cloud_and_acid_are_known_by_name_and_weather_is_not() {
        assert_eq!(left_by_brew("sleep draught cloud"), Some(Brew::CloudHiss));
        assert_eq!(left_by_brew("Lock acid"), Some(Brew::AcidFizz));
        assert_eq!(left_by_brew("storm cloud"), None);
        assert_eq!(left_by_brew("tavern hearth"), None);
    }
}
