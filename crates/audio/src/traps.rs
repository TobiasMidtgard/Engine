//! Traps in the RPG's dungeons: found, disarmed or set off.
//!
//! * **Found** (story event `trap_found`): the faint tick of the mechanism under the plate as
//!   you see it, and a breath held.
//! * **Disarmed** (`trap_disarmed`): a pick probing the plate's edge, the catch found, the
//!   spring let go with a twang, the darts tipped out with a rattle.
//! * **Sprung** (`trap_sprung`): the plate sinks under the foot with a stone clunk, the
//!   mechanism twangs, and the darts whistle out of the wall; with damage (`amount` > 0) some
//!   thud into you and you gasp, otherwise they tick off the stone around you.
//!
//! The trap is the story event's target (its place), else the one who found it; the trap's
//! kind is its item ("darts"). From recordings where there are takes (the arrows' `arrow_by`
//! and `arrow_hit`, the locks' `lock`, the hunt's `breath`), synthesized otherwise.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A trap is heard within this of the ears, m.
pub const TRAP_M: f32 = 30.0;

/// What happened with a trap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moment {
    Found,
    Disarmed,
    /// Set off, with this much damage done (0: every dart missed).
    Sprung(f32),
}

impl Moment {
    /// From a story event's kind and amount.
    pub fn of(kind: &str, amount: f64) -> Option<Self> {
        Some(match kind {
            "trap_found" => Moment::Found,
            "trap_disarmed" => Moment::Disarmed,
            "trap_sprung" => Moment::Sprung(amount.max(0.0) as f32),
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Moment::Found => "trap.found",
            Moment::Disarmed => "trap.disarmed",
            Moment::Sprung(d) if d > 0.0 => "trap.sprung.hit",
            Moment::Sprung(_) => "trap.sprung",
        }
    }
}

/// Iron ringing short: the catch, the spring's arm.
fn tick(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0008,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.06, 1.0), (2.76, 0.04, 0.5), (5.4, 0.03, 0.3)],
        ),
    );
}

/// A coiled spring let go: a bright twang that rings down and wobbles.
fn twang(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.45, 1.0), (2.02, 0.3, 0.45), (3.1, 0.2, 0.25)],
        ),
    );
    f.burst(at, 0.04, Biquad::bandpass(fs, hz * 4.0, 1.5), 0.05, 0.05);
}

/// Stone on stone: a plate dropping into its seat.
fn clunk(f: &mut Foley, at: f32, force: f32) {
    let fs = f.fs;
    f.burst(
        at,
        0.09,
        Biquad::lowpass(fs, 500.0, 0.7),
        0.35 * force,
        0.03,
    );
    f.strike(
        at,
        0.004,
        force,
        modes(
            fs,
            180.0,
            &[(1.0, 0.07, 1.0), (2.3, 0.05, 0.5), (4.1, 0.03, 0.3)],
        ),
    );
    let g = f.burst(at, 0.15, Biquad::highpass(fs, 2_500.0, 0.7), 0.03, 0.05);
    g.grains = 0.1;
}

/// What a trap moment sounds like. `hits` of the darts strike the body (sprung only).
pub(crate) fn trap_sound(
    fs: f32,
    moment: Moment,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5452_4150));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4441_5254),
    };
    let len = match moment {
        Moment::Found => {
            // The catch under the plate shifts a hair as the weight comes near.
            tick(&mut f, 0.0, rng.range(2_800.0, 3_600.0), 0.12);
            tick(
                &mut f,
                rng.range(0.05, 0.09),
                rng.range(2_600.0, 3_200.0),
                0.06,
            );
            if !rec.take(&mut f, "breath", 0.2, 0.012, 0.8) {
                f.burst(0.2, 0.35, Biquad::bandpass(fs, 1_300.0, 0.8), 0.02, 0.4);
            }
            1.1
        }
        Moment::Disarmed => {
            // The pick feeling round the plate's edge for the catch ...
            let mut t = 0.0;
            for _ in 0..rng.range(5.0, 8.0) as usize {
                let s = f.burst(
                    t,
                    rng.range(0.05, 0.12),
                    Biquad::bandpass(fs, 3_800.0, 1.2),
                    0.02,
                    0.3,
                );
                s.grains = 0.15;
                tick(&mut f, t + 0.02, rng.range(3_000.0, 4_500.0), 0.05);
                t += rng.range(0.12, 0.25);
            }
            // ... found and lifted: the spring let go, then the darts tipped out.
            if !rec.take(&mut f, "lock", t, 0.015, 0.5) {
                tick(&mut f, t, 2_400.0, 0.3);
            }
            twang(&mut f, t + 0.12, rng.range(380.0, 460.0), 0.22);
            for k in 0..rng.range(4.0, 7.0) as usize {
                tick(
                    &mut f,
                    t + 0.7 + k as f32 * rng.range(0.03, 0.07),
                    rng.range(2_000.0, 3_400.0),
                    0.06,
                );
            }
            t + 1.4
        }
        Moment::Sprung(damage) => {
            // The plate sinks under the foot, the catch lets go, the spring throws the darts.
            clunk(&mut f, 0.0, 1.0);
            twang(&mut f, 0.09, rng.range(300.0, 380.0), 0.7);
            let darts = rng.range(3.0, 6.0) as usize;
            let hits = if damage > 0.0 {
                (1.0 + damage / 8.0).clamp(1.0, darts as f32) as usize
            } else {
                0
            };
            let mut last = 0.0f32;
            for k in 0..darts {
                let at = 0.12 + k as f32 * rng.range(0.025, 0.06);
                if !rec.take(&mut f, "arrow_by", at, 0.035, 0.35) {
                    f.whoosh(at, 0.16, rng.range(1_800.0, 2_600.0), 900.0, 0.08);
                }
                let land = at + rng.range(0.1, 0.2);
                if k < hits {
                    if !rec.take(&mut f, "arrow_hit", land, 0.03, 0.4) {
                        f.burst(land, 0.06, Biquad::lowpass(fs, 700.0, 0.7), 0.3, 0.02);
                    }
                } else {
                    // Off the stone: a tick and the dart skittering.
                    tick(&mut f, land, rng.range(2_200.0, 3_000.0), 0.3);
                    tick(
                        &mut f,
                        land + rng.range(0.06, 0.12),
                        rng.range(2_500.0, 3_500.0),
                        0.1,
                    );
                }
                last = land;
            }
            if hits > 0 {
                // A sharp breath in at the sting.
                let g = f.burst(
                    last + 0.05,
                    0.25,
                    Biquad::bandpass(fs, 1_500.0, 0.8),
                    0.07,
                    0.5,
                );
                g.glide = Some((1_300.0, 1_900.0, 0.8));
            }
            last + 0.8
        }
    };
    f.last(len);
    f
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn trap_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut played: Local<u64>,
) {
    if !audio.is_running() || !settings.traps {
        stories.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for s in stories.read() {
        let Some(moment) = Moment::of(&s.kind, s.amount) else {
            continue;
        };
        let at = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
        let Some(p) = at(s.target)
            .or_else(|| at(s.actor))
            .filter(|p| p.distance(ears) < TRAP_M as f64)
        else {
            continue;
        };
        *played += 1;
        let seed = 0x5452_0000 ^ played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let p = p + DVec3::Y * 0.1;
        let f = trap_sound(fs, moment, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p)
                .range(1.5, TRAP_M)
                .reverb(0.4)
                // A trap going off is as loud as anything down there.
                .gain_db(if matches!(moment, Moment::Sprung(_)) {
                    5.0
                } else {
                    0.0
                }),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: moment.cue().into(),
                loudness: if matches!(moment, Moment::Sprung(_)) {
                    0.5
                } else {
                    0.1
                },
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
    fn trap_moments_are_read_from_story_events() {
        assert_eq!(Moment::of("trap_found", 1.0), Some(Moment::Found));
        assert_eq!(Moment::of("trap_sprung", 6.0), Some(Moment::Sprung(6.0)));
        assert_eq!(Moment::of("trap_sprung", 0.0).unwrap().cue(), "trap.sprung");
        assert_eq!(
            Moment::of("trap_sprung", 6.0).unwrap().cue(),
            "trap.sprung.hit"
        );
        assert_eq!(Moment::of("dungeon_cleared", 1.0), None);
    }

    #[test]
    fn a_sprung_trap_is_loud_and_a_found_one_is_faint() {
        let mut rec = Recordings::default();
        let mut level = |m: Moment| {
            let mut f = trap_sound(FS, m, 9, &mut rec, false);
            let mut buf = vec![0.0f32; (4.0 * FS) as usize];
            let n = f.fill(&mut buf);
            buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()))
        };
        let found = level(Moment::Found);
        let disarmed = level(Moment::Disarmed);
        let sprung = level(Moment::Sprung(10.0));
        assert!(found > 0.005 && found < sprung, "{found} {sprung}");
        assert!(disarmed > 0.01 && sprung < 0.99, "{disarmed} {sprung}");
    }
}
