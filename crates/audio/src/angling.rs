//! The player's fishing (the RPG's rod and float): the cast, the bite, the fight and its end.
//!
//! * **The cast** (trigger `cast`): the rod whipped forward and the line whirring off after
//!   the float (the float's landing is the game's own [`engine_world::WaterSplash`]).
//! * **A bite** (trigger `bite`): out at the float, a bloop as it is pulled under and the water
//!   swirling, and the line twitching taut at the rod.
//! * **The fight** (params on the angler, each frame): while `reel` is up the reel's pawl
//!   clicks round as it is wound in; while `fish_run` is up the line is pulled off it in a fast
//!   ratchet; the more `line_strain` (0..1), the more the rod creaks and the line hisses through
//!   the water. Out where the fish is it now and then thrashes at the surface.
//! * **Landed** (story event `fish_caught`, its actor the angler, `amount` the kg): the fish
//!   comes splashing out of the water and thumps and flaps on the bank, longer and heavier the
//!   bigger it is.
//! * **Lost** (story event `fish_lost`): the line snaps with a crack, the rod springs back, and
//!   the slack line whispers down.
//!
//! From recordings where the takes are in (`assets/audio/angling.json`: `reel`, `drag`,
//! `cast`, `flap`, `fish_out`, `snap`, `plop`), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Fishing is heard within this, m.
pub const ANGLING_M: f32 = 30.0;
/// The float is about this far out, m (the line's sounds out there are placed here).
const FLOAT_OUT_M: f64 = 9.0;
/// One stretch of the fight's sound, s (the next follows on while it lasts).
const STRETCH_S: f32 = 0.5;

/// Recorded takes: `reel` (a reel wound in), `drag` (line pulled off it), `cast` (a rod cast),
/// `flap` (a fish flapping out of the water), `fish_out` (a fish splashing at the surface),
/// `snap` (a line snapping), `plop` (a float or pebble into still water).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/angling.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/angling.json: {e}");
                Vec::new()
            })
    })
}

/// One moment of fishing heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Angle {
    Cast,
    Bite,
    /// A stretch of the fight: reeling, the fish running, the strain on the line (0..1).
    Fight {
        reel: bool,
        run: bool,
        strain: f32,
    },
    /// The fish at the surface out at the float.
    Thrash,
    /// Landed, kg.
    Landed(f32),
    /// The line gone, kg.
    Lost(f32),
}

impl Angle {
    /// The moment an animation trigger stands for.
    pub fn of_trigger(name: &str) -> Option<Self> {
        match name {
            "cast" => Some(Angle::Cast),
            "bite" => Some(Angle::Bite),
            _ => None,
        }
    }

    /// The moment a story event stands for.
    pub fn of_story(kind: &str, kg: f64) -> Option<Self> {
        let kg = (kg as f32).clamp(0.05, 30.0);
        match kind {
            "fish_caught" => Some(Angle::Landed(kg)),
            "fish_lost" => Some(Angle::Lost(kg)),
            _ => None,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Angle::Cast => "angling.cast",
            Angle::Bite => "angling.bite",
            Angle::Fight { .. } => "angling.fight",
            Angle::Thrash => "angling.thrash",
            Angle::Landed(_) => "angling.landed",
            Angle::Lost(_) => "angling.lost",
        }
    }

    /// Out at the float, not at the angler's hands.
    fn out_there(self) -> bool {
        matches!(self, Angle::Bite | Angle::Thrash)
    }
}

/// Clicks of a reel's pawl, `per_s` of them from `at` for `len` s.
fn clicks(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, per_s: f32, amp: f32) {
    let fs = f.fs;
    let mut t = at;
    while t < at + len {
        f.strike(
            t,
            0.0005,
            amp * rng.range(0.8, 1.1),
            modes(
                fs,
                rng.range(3_000.0, 3_600.0),
                &[(1.0, 0.006, 1.0), (1.9, 0.004, 0.4)],
            ),
        );
        t += 1.0 / per_s * rng.range(0.9, 1.1);
    }
}

/// A splash at the surface: a slap and the water thrown.
fn splash(f: &mut Foley, rng: &mut Noise, at: f32, size: f32) {
    let fs = f.fs;
    f.burst(at, 0.06, Biquad::lowpass(fs, 500.0, 0.8), 0.2 * size, 0.003);
    let s = f.burst(
        at + 0.01,
        rng.range(0.25, 0.45),
        Biquad::bandpass(fs, rng.range(1_600.0, 2_600.0), 0.6),
        0.08 * size,
        0.01,
    );
    s.grains = 0.7;
}

/// One fishing moment, and how long it lasts (s).
pub(crate) fn angle_sound(
    fs: f32,
    angle: Angle,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x414e_474c));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x464c_4f41),
    };
    let len = match angle {
        Angle::Cast => {
            if !rec.take(&mut f, "cast", 0.0, 0.05, 1.6) {
                // The rod whipped forward ...
                f.whoosh(0.0, 0.3, 400.0, 1_400.0, 0.08);
                // ... and the line whirring off the reel after the float.
                clicks(&mut f, &mut rng, 0.2, 0.9, 28.0, 0.04);
                let s = f.burst(0.2, 0.9, Biquad::bandpass(fs, 3_200.0, 1.5), 0.02, 0.1);
                s.glide = Some((3_200.0, 2_200.0, 1.5));
            }
            1.6
        }
        Angle::Bite => {
            if !rec.take(&mut f, "plop", 0.0, 0.04, 0.6) {
                // The float pulled under: a bloop and a swirl.
                let a = rng.range(500.0, 700.0);
                let s = f.burst(0.0, 0.12, Biquad::bandpass(fs, a, 4.0), 0.12, 0.01);
                s.glide = Some((a, a * 2.2, 4.0));
            }
            let s = f.burst(0.1, 0.5, Biquad::bandpass(fs, 1_200.0, 0.8), 0.03, 0.1);
            s.grains = 0.5;
            0.8
        }
        Angle::Fight { reel, run, strain } => {
            let strain = strain.clamp(0.0, 1.0);
            if run {
                // Line pulled off the reel: a fast ratchet.
                if !rec.take(&mut f, "drag", 0.0, 0.05, STRETCH_S + 0.05) {
                    let per_s = rng.range(30.0, 45.0);
                    clicks(&mut f, &mut rng, 0.0, STRETCH_S, per_s, 0.06);
                }
            } else if reel {
                // The reel wound in, the pawl clicking round.
                if !rec.take(&mut f, "reel", 0.0, 0.04, STRETCH_S + 0.05) {
                    let per_s = rng.range(11.0, 15.0);
                    clicks(&mut f, &mut rng, 0.0, STRETCH_S, per_s, 0.05);
                }
            }
            if strain > 0.25 {
                // The rod creaking and the line hissing through the water.
                let c = f.burst(
                    rng.range(0.0, 0.2),
                    rng.range(0.15, 0.3),
                    Biquad::bandpass(fs, rng.range(220.0, 420.0), 3.0),
                    0.05 * strain,
                    0.05,
                );
                c.grains = 0.8;
                let s = f.burst(
                    0.0,
                    STRETCH_S,
                    Biquad::bandpass(fs, rng.range(3_500.0, 5_000.0), 2.0),
                    0.012 * strain,
                    0.15,
                );
                s.wobble = rng.range(3.0, 7.0);
            }
            STRETCH_S
        }
        Angle::Thrash => {
            if !rec.take(&mut f, "fish_out", 0.0, 0.05, 1.0) {
                let n = 2 + (rng.next_u32() % 3) as usize;
                for k in 0..n {
                    let at = k as f32 * rng.range(0.12, 0.2);
                    splash(&mut f, &mut rng, at, 0.7);
                }
            }
            1.0
        }
        Angle::Landed(kg) => {
            // Out of the water ...
            let size = (0.5 + kg.sqrt() * 0.35).min(1.6);
            if !rec.take(&mut f, "fish_out", 0.0, 0.05 * size.min(1.0), 0.9) {
                splash(&mut f, &mut rng, 0.0, size);
            }
            // ... and onto the bank, flapping, longer the bigger it is.
            let mut t = 0.8;
            let until = t + (1.2 + kg.sqrt() * 0.8).min(3.0);
            while t < until {
                if !rec.take(&mut f, "flap", t, 0.05 * size.min(1.0), 0.6) {
                    f.burst(
                        t,
                        0.04,
                        Biquad::lowpass(fs, 260.0 / size.sqrt(), 0.8),
                        0.25 * size,
                        0.003,
                    );
                    let s = f.burst(t, 0.06, Biquad::bandpass(fs, 1_500.0, 0.9), 0.08, 0.003);
                    s.grains = 0.4;
                }
                t += rng.range(0.25, 0.5);
            }
            until + 0.3
        }
        Angle::Lost(kg) => {
            // The line snaps ...
            if !rec.take(&mut f, "snap", 0.0, 0.06, 0.5) {
                f.strike(
                    0.0,
                    0.0004,
                    0.5,
                    modes(
                        fs,
                        rng.range(1_800.0, 2_400.0),
                        &[(1.0, 0.04, 1.0), (2.7, 0.02, 0.5)],
                    ),
                );
                f.burst(0.0, 0.02, Biquad::bandpass(fs, 4_000.0, 0.7), 0.3, 0.001);
            }
            // ... the rod springs back, and the slack line whispers down.
            f.whoosh(0.05, 0.25, 1_200.0, 500.0, 0.05);
            let s = f.burst(0.3, 0.6, Biquad::bandpass(fs, 3_800.0, 1.0), 0.012, 0.2);
            s.grains = 0.3;
            // A big one leaves a swirl out there.
            if kg > 2.0 {
                splash(&mut f, &mut rng, 0.15, 0.5);
            }
            1.0
        }
    };
    f.last(len + 0.1);
    (f, len)
}

/// An angler's fight, and when its next stretch or thrash is due.
struct Fighting {
    next: f64,
    thrash: f64,
}

/// The fights going on.
#[derive(Resource, Default)]
pub struct Angling {
    fights: HashMap<Entity, Fighting>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn angling_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<Angling>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let mut moments: Vec<(Entity, Angle)> = triggers
        .read()
        .filter_map(|t| Some((t.entity, Angle::of_trigger(&t.name)?)))
        .collect();
    moments.extend(
        stories
            .read()
            .filter_map(|s| Some((s.actor?, Angle::of_story(&s.kind, s.amount)?))),
    );
    if !audio.is_running() || !settings.angling {
        state.fights.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let st = &mut *state;

    // The fights: those with a strain on the line, reeling or a fish running.
    let mut on: Vec<Entity> = Vec::new();
    for (e, _, p) in &bodies {
        let Some(p) = p else { continue };
        let (reel, run, strain) = (
            p.get("reel") > 0.5,
            p.get("fish_run") > 0.5,
            p.get("line_strain"),
        );
        if !reel && !run && strain <= 0.05 {
            continue;
        }
        on.push(e);
        let fight = st.fights.entry(e).or_insert(Fighting {
            next: now,
            thrash: now + 1.5,
        });
        if now >= fight.next {
            fight.next = now + f64::from(STRETCH_S);
            moments.push((e, Angle::Fight { reel, run, strain }));
        }
        if run && now >= fight.thrash {
            let mut rng = Noise::new(e.to_bits() ^ st.played.wrapping_add(7));
            fight.thrash = now + f64::from(rng.range(2.5, 5.0));
            moments.push((e, Angle::Thrash));
        }
    }
    st.fights.retain(|e, _| on.contains(e));

    for (who, angle) in moments {
        let Ok((_, t, _)) = bodies.get(who) else {
            continue;
        };
        let mut ahead = t.forward().as_dvec3();
        ahead.y = 0.0;
        let ahead = ahead.normalize_or_zero();
        let feet = t.translation();
        let at = match angle {
            a if a.out_there() => feet + ahead * FLOAT_OUT_M - DVec3::Y * 0.5,
            Angle::Landed(_) => feet + ahead * 1.5,
            _ => feet + ahead * 0.4 + DVec3::Y * 1.1,
        };
        if at.distance(ears) > f64::from(ANGLING_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x414e_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = angle_sound(fs, angle, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.0, ANGLING_M)
                .gain_db(match angle {
                    Angle::Fight { .. } => 2.0,
                    _ => 4.0,
                })
                .reverb(0.15)
                .outdoors(),
        );
        if !id.is_none() && !matches!(angle, Angle::Fight { .. }) {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: angle.cue().into(),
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
    fn fishing_moments_are_told_from_triggers_and_stories() {
        assert_eq!(Angle::of_trigger("cast"), Some(Angle::Cast));
        assert_eq!(Angle::of_trigger("bite"), Some(Angle::Bite));
        assert_eq!(Angle::of_trigger("reel"), None);
        assert_eq!(
            Angle::of_story("fish_caught", 1.5),
            Some(Angle::Landed(1.5))
        );
        assert_eq!(Angle::of_story("fish_lost", 0.0), Some(Angle::Lost(0.05)));
        assert_eq!(Angle::of_story("catch", 1.0), None);
    }

    #[test]
    fn every_moment_is_heard_none_clip_and_a_big_fish_flaps_longer() {
        let mut rec = Recordings::default();
        let mut run = |a: Angle| {
            let (mut f, len) = angle_sound(FS, a, 3, &mut rec, false);
            let mut buf = vec![0.0f32; (5.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{a:?} {peak}");
            len
        };
        run(Angle::Cast);
        run(Angle::Bite);
        run(Angle::Fight {
            reel: true,
            run: false,
            strain: 0.6,
        });
        run(Angle::Fight {
            reel: false,
            run: true,
            strain: 0.9,
        });
        run(Angle::Thrash);
        run(Angle::Lost(4.0));
        assert!(run(Angle::Landed(6.0)) > run(Angle::Landed(0.3)));
    }
}
