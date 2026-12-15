//! The dead found and mourned, heard. NPC AI's villagers find someone killed in the village
//! (`engine_npc::dead`): the finder cries out (a bark, [`crate::speech`]), the household comes
//! running and kneels over the body, a ring of neighbours stands round it aghast, and the
//! household keeps vigil. Its story words and poses are heard:
//!
//! * **found_dead** (the dead the actor, the finder the target): the finder's sharp gasp, a
//!   moment before the cry.
//! * **The ring aghast** (param `aghast` on three or more standing together): a hushed murmur
//!   among them, coming and going.
//! * **The household weeping** (param `mourn` on one NPC AI has named a mourner of the dead,
//!   story `mourn` with the mourner the target): sobs, sniffs and shaky breaths, now and then,
//!   in the mourner's own register (a woman's, a man's). The watch and the finder kneel too
//!   (the same pose), but they don't weep.
//!
//! Recorded weeping where there are takes (`assets/audio/mourning.json`: `sob_f`, `sob_m`,
//! `sniff`); made breaths and voice otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Weeping is heard this far, m.
pub const WEEP_M: f32 = 22.0;
/// A ring's murmur this far.
pub const MURMUR_M: f32 = 35.0;
/// A mourner named weeps over the dead for this long after NPC AI says so (s, real).
const MOURNER_S: f64 = 900.0;
/// Most weepers heard at once.
const MOST_WEEPING: usize = 3;
/// Those aghast within this of one another stand in one ring (m).
const RING_M: f64 = 12.0;

/// Recorded takes: `sob_f`, `sob_m` (a woman's and a man's weeping), `sniff`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/mourning.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/mourning.json: {e}");
                Vec::new()
            })
    })
}

/// A moment of mourning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grief {
    /// The finder's gasp.
    Gasp,
    /// A bout of weeping: sobs.
    Sobs,
    /// A sniff, a shaky breath.
    Sniff,
    /// The ring's murmur, `n` standing in it.
    Murmur(u8),
}

impl Grief {
    fn cue(self) -> &'static str {
        match self {
            Grief::Gasp => "mourning.gasp",
            Grief::Sobs => "mourning.sobs",
            Grief::Sniff => "mourning.sniff",
            Grief::Murmur(_) => "mourning.murmur",
        }
    }
}

/// A breath through a tight throat: noise in the voice's band, wavering.
fn shaky_breath(m: &mut MomentSound, rng: &mut Noise, at: f32, len: f32, inhale: bool, amp: f32) {
    let fs = m.fs;
    let b = m.foley.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(900.0, 1_500.0), 1.2),
        amp,
        if inhale { 0.5 } else { 0.15 },
    );
    b.wobble = rng.range(6.0, 11.0);
    b.grains = 0.15;
    m.foley.burst(
        at,
        len,
        Biquad::highpass(fs, 3_000.0, 0.7),
        amp * 0.3,
        if inhale { 0.5 } else { 0.15 },
    );
}

/// A sniff: a short sharp breath in through the nose.
fn sniff(m: &mut MomentSound, rng: &mut Noise, at: f32, amp: f32) {
    let fs = m.fs;
    let b = m.foley.burst(
        at,
        rng.range(0.12, 0.2),
        Biquad::bandpass(fs, rng.range(2_200.0, 3_400.0), 1.5),
        amp,
        0.6,
    );
    b.glide = Some((2_000.0, 3_600.0, 1.5));
}

/// One moment; `look` the mourner's (sex 0 female .. 1 male, age).
pub(crate) fn grief_sound(
    fs: f32,
    what: Grief,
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
        rng: Noise::new(seed ^ 0x4d4f_5552),
    };
    let (mut throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(300.0, 360.0)
    } else {
        rng.range(140.0, 180.0)
    };
    m.len = match what {
        Grief::Gasp => {
            if !rec.take(&mut m.foley, "gasp", 0.0, 0.06, 0.8) {
                shaky_breath(&mut m, &mut rng, 0.0, 0.3, true, 0.08);
            }
            0.9
        }
        Grief::Sobs => {
            let species = if high { "sob_f" } else { "sob_m" };
            if rec.take(&mut m.foley, species, 0.0, 0.035, 4.0) {
                4.2
            } else {
                // Two or three catches of the breath with a cry in them ...
                throat.breath = 0.8;
                throat.press = 0.3;
                let mut t = 0.0;
                for _ in 0..rng.range(2.0, 4.0) as usize {
                    shaky_breath(&mut m, &mut rng, t, 0.14, true, 0.05);
                    let hz = base * rng.range(1.0, 1.15);
                    m.voice(
                        throat,
                        hz,
                        Some(hz * 0.85),
                        "uh",
                        0.25,
                        t + 0.08,
                        0.03,
                        t + rng.range(0.25, 0.4),
                        0.1,
                        0.35,
                    );
                    t += rng.range(0.4, 0.6);
                }
                // ... and a long shaky breath out with a moan in it.
                shaky_breath(&mut m, &mut rng, t, 1.1, false, 0.05);
                m.voice(
                    throat,
                    base,
                    Some(base * 0.8),
                    "oh",
                    0.2,
                    t + 0.1,
                    0.2,
                    t + 0.9,
                    0.3,
                    0.3,
                );
                t + 1.5
            }
        }
        Grief::Sniff => {
            if !rec.take(&mut m.foley, "sniff", 0.0, 0.02, 1.0) {
                sniff(&mut m, &mut rng, 0.0, 0.05);
                if rng.chance(0.5) {
                    sniff(&mut m, &mut rng, 0.3, 0.035);
                }
            }
            shaky_breath(&mut m, &mut rng, 0.6, 0.9, false, 0.025);
            1.6
        }
        Grief::Murmur(n) => {
            let rms = (0.01 + 0.002 * n as f32).min(0.03);
            if !rec.take(&mut m.foley, "crowd_murmur", 0.0, rms, 5.0) {
                // Low voices, hushed: a few soft sighs.
                for k in 0..n.min(6) {
                    let at = k as f32 * 0.7 + rng.range(0.0, 0.3);
                    shaky_breath(&mut m, &mut rng, at, 0.8, false, 0.015);
                }
            }
            5.0
        }
    };
    m.foley.last(m.len);
    m
}

/// Mourning lately heard.
#[derive(Resource, Default)]
pub struct Mourners {
    /// Mourners NPC AI has named (real s when).
    named: HashMap<Entity, f64>,
    /// When each weeper weeps next (real s).
    next: HashMap<Entity, f64>,
    /// When the next murmur may come (real s).
    murmur_next: f64,
    rng: Option<Noise>,
    played: u64,
}

/// The dead found and mourned, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn mourning_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<(Entity, &GlobalTransform, &AnimationParams)>,
    places: Query<&GlobalTransform>,
    looks: crate::speech::Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Mourners>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.real_elapsed_secs_f64();
    let st = &mut *state;
    let rng = st.rng.get_or_insert_with(|| Noise::new(0x4d4f_524e));
    // (where, what, who)
    let mut moments: Vec<(DVec3, Grief, Option<Entity>)> = Vec::new();
    for ev in stories.read() {
        match ev.kind.as_str() {
            "mourn" => {
                if let Some(who) = ev.target {
                    st.named.insert(who, now);
                }
            }
            "found_dead" => {
                if let Some(finder) = ev.target
                    && let Ok(t) = places.get(finder)
                {
                    moments.push((t.translation(), Grief::Gasp, Some(finder)));
                }
            }
            _ => {}
        }
    }
    st.named.retain(|_, t| now - *t < MOURNER_S);
    // The household weeping.
    let mut weepers: Vec<(Entity, DVec3)> = Vec::new();
    let mut aghast: Vec<DVec3> = Vec::new();
    for (e, t, p) in bodies.iter() {
        if p.get("aghast") > 0.5 {
            aghast.push(t.translation());
        }
        if p.get("mourn") > 0.5 && st.named.contains_key(&e) {
            weepers.push((e, t.translation()));
        } else {
            st.next.remove(&e);
        }
    }
    if !audio.is_running() || !settings.mourning {
        return;
    }
    let ears = audio.listener_position();
    weepers.sort_by(|a, b| {
        a.1.distance(ears)
            .partial_cmp(&b.1.distance(ears))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (e, at) in weepers.into_iter().take(MOST_WEEPING) {
        if at.distance(ears) > WEEP_M as f64 {
            continue;
        }
        let next = st.next.entry(e).or_insert(now + rng.range(0.5, 2.0) as f64);
        if now < *next {
            continue;
        }
        let what = if rng.chance(0.55) {
            Grief::Sobs
        } else {
            Grief::Sniff
        };
        *next = now
            + if what == Grief::Sobs {
                rng.range(6.0, 11.0)
            } else {
                rng.range(3.5, 6.0)
            } as f64;
        moments.push((at, what, Some(e)));
    }
    // The ring aghast: the biggest group standing together.
    if now >= st.murmur_next && aghast.len() >= 3 {
        let (centre, n) = aghast
            .iter()
            .map(|a| {
                let near: Vec<&DVec3> = aghast.iter().filter(|b| b.distance(*a) < RING_M).collect();
                let c = near.iter().fold(DVec3::ZERO, |s, b| s + **b) / near.len() as f64;
                (c, near.len())
            })
            .max_by_key(|(_, n)| *n)
            .unwrap_or((DVec3::ZERO, 0));
        if n >= 3 && centre.distance(ears) < MURMUR_M as f64 {
            st.murmur_next = now + rng.range(4.5, 7.0) as f64;
            moments.push((centre, Grief::Murmur(n.min(255) as u8), None));
        }
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (at, what, who) in moments {
        let reach = if matches!(what, Grief::Murmur(_)) {
            MURMUR_M
        } else {
            WEEP_M
        };
        if at.distance(ears) > reach as f64 {
            continue;
        }
        st.played += 1;
        let seed = who.map_or(0x4d55_524d ^ st.played, |e| {
            e.to_bits() ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        });
        let look = who.and_then(|e| crate::speech::look_of(&looks, e));
        let sound = grief_sound(fs, what, seed, look, &mut recordings, wait);
        // A kneeling mourner's head is low; a ring's voices at head height.
        let lift = match what {
            Grief::Sobs | Grief::Sniff => 1.0,
            _ => 1.55,
        };
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(at + DVec3::Y * lift)
                .range(2.5, reach)
                .gain_db(if matches!(what, Grief::Sobs | Grief::Sniff) {
                    4.0
                } else {
                    0.0
                })
                .reverb(0.25)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.4,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_moment_of_grief_sounds_and_ends() {
        let mut recordings = Recordings::default();
        for what in [Grief::Gasp, Grief::Sobs, Grief::Sniff, Grief::Murmur(5)] {
            for look in [Some((0.0, 40.0)), Some((1.0, 50.0)), None] {
                let mut s = grief_sound(48_000.0, what, 21, look, &mut recordings, false);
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
                if std::env::var("GRIEF_LEVELS").is_ok() {
                    eprintln!("L {what:?} {look:?} {secs:.1}s peak {peak:.3}");
                }
                assert!((0.5..8.0).contains(&secs), "{what:?} {secs}");
                assert!(peak > 0.005 && peak < 1.0, "{what:?} {look:?} peak {peak}");
            }
        }
    }
}
