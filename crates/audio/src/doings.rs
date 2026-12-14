//! What the wild animals do, rather than what they say (the NPC AI's warren and sounder,
//! sent as [`AnimalCall`]s that are not voices):
//!
//! * **A rabbit's thump** (`rabbit` / `thump`): the one that sees danger drums the ground with
//!   its hind feet, a dull thud felt more than heard, once to three times, and is off through
//!   the grass for its hole.
//! * **The others bolting** (`rabbit` / `bolt`): a quick scurry through the grass and the soft
//!   knock of the body going down the hole.
//! * **A boar in its wallow** (`boar` / `wallow`): it lies and rolls in the mud, squelching and
//!   sloshing, while it stays where it lay down.
//! * **The rub after** (`boar` / `rub`): its bristles dragged up and down the bark of its tree,
//!   the trunk now and then creaking under the weight, while it stays at the tree.
//!
//! A held doing (the wallow, the rub) lasts while that animal stays within [`STAY_M`] of where
//! it began. From recordings where there are takes (`assets/audio/doings.json`: `mud_squelch`,
//! `bark_rub`, `trunk_creak`, `ground_thump`, `grass_scurry`), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::AnimalCall;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A held doing ends once the animal is this far (m) from where it began.
pub const STAY_M: f64 = 1.5;
/// A wallow is given up after this long at most, s (the NPC AI's are minutes).
pub const WALLOW_MAX_S: f64 = 1_200.0;
/// A rub, s.
pub const RUB_MAX_S: f64 = 120.0;

/// Recorded takes: `mud_squelch`, `bark_rub`, `trunk_creak`, `ground_thump`, `grass_scurry`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/doings.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/doings.json: {e}");
                Vec::new()
            })
    })
}

/// One thing an animal does that is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Doing {
    Thump,
    Bolt,
    Wallow,
    Rub,
}

impl Doing {
    /// The doing an [`AnimalCall`] stands for, if it is one (the voices are `animal.rs`).
    pub fn of(species: &str, call: &str) -> Option<Self> {
        let s = species.to_ascii_lowercase();
        Some(match (s.as_str(), call.to_ascii_lowercase().as_str()) {
            ("rabbit" | "hare", "thump" | "stamp") => Doing::Thump,
            ("rabbit" | "hare", "bolt") => Doing::Bolt,
            (_, "wallow") => Doing::Wallow,
            (_, "rub") => Doing::Rub,
            _ => return None,
        })
    }

    /// Held while the animal stays put, and for at most this long (s).
    fn held(self) -> Option<f64> {
        match self {
            Doing::Wallow => Some(WALLOW_MAX_S),
            Doing::Rub => Some(RUB_MAX_S),
            Doing::Thump | Doing::Bolt => None,
        }
    }

    /// Heard within, m.
    pub fn reach(self) -> f32 {
        match self {
            Doing::Thump => 30.0,
            Doing::Bolt => 20.0,
            Doing::Wallow => 40.0,
            Doing::Rub => 30.0,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Doing::Thump => "doings.thump",
            Doing::Bolt => "doings.bolt",
            Doing::Wallow => "doings.wallow",
            Doing::Rub => "doings.rub",
        }
    }

    /// The gap to the next stroke of a held doing, s.
    fn gap(self, rng: &mut Noise) -> f64 {
        f64::from(match self {
            Doing::Wallow => rng.range(0.9, 2.6),
            _ => rng.range(0.8, 1.3),
        })
    }
}

/// A dull thud on turf: low, short, mostly felt.
fn thud(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.006,
        force,
        modes(fs, hz, &[(1.0, 0.07, 1.0), (2.3, 0.035, 0.35)]),
    );
    f.burst(
        at,
        0.03,
        Biquad::lowpass(fs, 380.0, 0.7),
        0.25 * force,
        0.004,
    );
}

/// A scurry through grass: quick light patters, close then gone.
fn scurry(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) -> f32 {
    if rec.take(f, "grass_scurry", at, 0.015, 0.7) {
        return at + 0.7;
    }
    let fs = f.fs;
    let n = rng.range(6.0, 11.0) as usize;
    let mut t = at;
    for k in 0..n {
        let fade = 1.0 - k as f32 / n as f32 * 0.7;
        let s = f.burst(
            t,
            rng.range(0.025, 0.05),
            Biquad::bandpass(fs, rng.range(2_500.0, 4_500.0), 0.7),
            0.06 * fade,
            0.004,
        );
        s.grains = 0.35;
        t += rng.range(0.04, 0.075);
    }
    t
}

/// One moment of a doing (for a held one, one stroke).
pub(crate) fn doing_sound(
    fs: f32,
    doing: Doing,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x444f_494e));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5741_4c4c),
    };
    let len = match doing {
        Doing::Thump => {
            // Once, or a quick two or three, then away for the hole.
            let n = 1 + (rng.next_u32() % 3) as usize;
            let mut t = 0.0;
            for _ in 0..n {
                if !rec.take(&mut f, "ground_thump", t, 0.05, 0.35) {
                    thud(&mut f, t, rng.range(55.0, 80.0), 1.0);
                }
                t += rng.range(0.16, 0.28);
            }
            scurry(&mut f, &mut rec, t + 0.05, &mut rng) + 0.1
        }
        Doing::Bolt => {
            let end = scurry(&mut f, &mut rec, 0.0, &mut rng);
            // Down the hole: the body knocks the earth of the run.
            thud(&mut f, end, rng.range(90.0, 130.0), 0.35);
            end + 0.3
        }
        Doing::Wallow => {
            // A shift in the mud; now and then a whole roll, longer and wetter.
            let roll = rng.chance(0.25);
            let max = if roll { 2.2 } else { 1.0 };
            if !rec.take(&mut f, "mud_squelch", 0.0, 0.03, max) {
                let len = if roll { 1.4 } else { 0.45 };
                let s = f.burst(
                    0.0,
                    len,
                    Biquad::bandpass(fs, rng.range(350.0, 650.0), 0.9),
                    0.12,
                    0.08,
                );
                s.grains = 0.25;
                s.wobble = 0.4;
                // The suck and pop of the mud letting go.
                for _ in 0..rng.range(2.0, 5.0) as usize {
                    let at = rng.range(0.05, len);
                    f.strike(
                        at,
                        0.002,
                        rng.range(0.1, 0.25),
                        modes(fs, rng.range(260.0, 520.0), &[(1.0, 0.025, 1.0)]),
                    );
                }
            }
            max + 0.1
        }
        Doing::Rub => {
            // Bristles up and down the bark, and the trunk taking the weight.
            if !rec.take(&mut f, "bark_rub", 0.0, 0.03, 1.0) {
                for k in 0..2 {
                    let at = k as f32 * rng.range(0.35, 0.5);
                    let s = f.burst(
                        at,
                        rng.range(0.3, 0.45),
                        Biquad::bandpass(fs, rng.range(1_400.0, 2_600.0), 0.6),
                        0.06,
                        0.1,
                    );
                    s.grains = 0.45;
                }
            }
            if rng.chance(0.3) {
                let at = rng.range(0.1, 0.6);
                if !rec.take(&mut f, "trunk_creak", at, 0.015, 1.2) {
                    let c = f.burst(at, 0.35, Biquad::bandpass(fs, 160.0, 3.0), 0.05, 0.1);
                    c.grains = 0.7;
                }
            }
            1.8
        }
    };
    f.last(len);
    f
}

struct Held {
    doing: Doing,
    at: DVec3,
    next: f64,
    until: f64,
}

/// The wallows and rubs going on, and the strokes played.
#[derive(Resource, Default)]
pub struct Doings {
    held: HashMap<Entity, Held>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn doing_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut calls: MessageReader<AnimalCall>,
    bodies: Query<&GlobalTransform>,
    mut state: ResMut<Doings>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.animals || !settings.doings {
        calls.clear();
        state.held.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let st = &mut *state;
    let mut moments: Vec<(Entity, Doing, DVec3)> = Vec::new();
    for c in calls.read() {
        let Some(d) = Doing::of(&c.species, &c.call) else {
            continue;
        };
        // On the ground under the animal (the call is placed at its head).
        let at = bodies.get(c.entity).map_or(c.position, |t| t.translation());
        match d.held() {
            Some(max) => {
                st.held.insert(
                    c.entity,
                    Held {
                        doing: d,
                        at,
                        next: now,
                        until: now + max,
                    },
                );
            }
            None => moments.push((c.entity, d, at)),
        }
    }
    st.held.retain(|e, h| {
        let Ok(t) = bodies.get(*e) else {
            return false;
        };
        let p = t.translation();
        if now > h.until || p.distance(h.at) > STAY_M {
            return false;
        }
        if now >= h.next {
            st.played += 1;
            let mut rng = Noise::new(e.to_bits() ^ st.played.wrapping_mul(0x9e37_79b9));
            h.next = now + h.doing.gap(&mut rng);
            moments.push((*e, h.doing, p));
        }
        true
    });
    for (who, doing, at) in moments {
        if at.distance(ears) > doing.reach() as f64 {
            continue;
        }
        st.played += 1;
        let seed = 0x444f_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let p = at + DVec3::Y * if doing == Doing::Rub { 0.6 } else { 0.15 };
        let f = doing_sound(fs, doing, seed, &mut recordings, wait);
        let mut opts = PlayOptions::at(p)
            .range(1.0, doing.reach())
            .gain_db(match doing {
                Doing::Wallow => 2.0,
                Doing::Rub => 5.0,
                _ => 0.0,
            })
            .reverb(0.2)
            .outdoors();
        if doing.held().is_none() {
            // The rabbit is off: the scurry goes with it.
            opts = opts.follow(who);
        }
        let id = audio.play_boxed(Box::new(f), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: doing.cue().into(),
                loudness: 0.1,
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
    fn doings_are_told_from_voices() {
        assert_eq!(Doing::of("rabbit", "thump"), Some(Doing::Thump));
        assert_eq!(Doing::of("Rabbit", "bolt"), Some(Doing::Bolt));
        assert_eq!(Doing::of("boar", "wallow"), Some(Doing::Wallow));
        assert_eq!(Doing::of("boar", "rub"), Some(Doing::Rub));
        assert_eq!(Doing::of("rabbit", "scream"), None);
        assert_eq!(Doing::of("boar", "grunt"), None);
        assert!(Doing::Wallow.held().is_some() && Doing::Thump.held().is_none());
    }

    #[test]
    fn synthesized_doings_are_heard_and_none_clip() {
        let mut rec = Recordings::default();
        for d in [Doing::Thump, Doing::Bolt, Doing::Wallow, Doing::Rub] {
            let mut f = doing_sound(FS, d, 9, &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{d:?} {peak}");
        }
    }
}
