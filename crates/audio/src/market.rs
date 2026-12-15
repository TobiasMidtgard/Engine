//! Market day and the stocks, from the townsfolk's story events:
//!
//! * `bought` (the buyer the actor, `amount` pennies): the pennies counted into the
//!   stallholder's palm, a few or a handful, where the buyer stands.
//! * `stocks` (the one locked in the target, or the actor): the hinged board dropped over neck
//!   and wrists with a wooden clap, and the hasp's lock snapped shut.
//! * `pelt` (the thrower the actor, the one in the stocks the target, `item` what was thrown,
//!   `amount` 1 for a hit): an egg's shell cracking and the wet splat, a cabbage's or a
//!   turnip's thud, a slap of mud, a fish head's wet smack; a miss lands on the boards or the
//!   cobbles behind.
//! * `water` (a cup given): water poured and drunk.
//! * `freed`: the lock opened and the board heaved up.
//!
//! Recorded takes from the pack and crafting sets (coins, flesh, a lock opened, pours, sips)
//! play under the synthesis where they have loaded.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// What a market or stocks event is heard as.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stall {
    /// Pennies paid, this many.
    Paid(f32),
    LockedIn,
    /// Something thrown: what, and whether it hit.
    Pelt(Thrown, bool),
    Water,
    Freed,
}

/// What was thrown at the one in the stocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thrown {
    Egg,
    /// A cabbage, a turnip, a rotten apple: something solid and soft.
    Veg,
    Mud,
    Fish,
}

impl Thrown {
    pub fn of(item: &str) -> Thrown {
        let i = item.to_ascii_lowercase();
        if i.contains("egg") || i.contains("tomato") {
            Thrown::Egg
        } else if i.contains("mud") || i.contains("dung") || i.contains("muck") {
            Thrown::Mud
        } else if i.contains("fish") || i.contains("offal") {
            Thrown::Fish
        } else {
            Thrown::Veg
        }
    }

    fn name(self) -> &'static str {
        match self {
            Thrown::Egg => "egg",
            Thrown::Veg => "veg",
            Thrown::Mud => "mud",
            Thrown::Fish => "fish",
        }
    }
}

impl Stall {
    /// What a story event is heard as, if anything.
    pub fn of(kind: &str, item: &str, amount: f64) -> Option<Stall> {
        Some(match kind {
            "bought" => Stall::Paid(amount.max(1.0) as f32),
            "stocks" => Stall::LockedIn,
            "pelt" => Stall::Pelt(Thrown::of(item), amount > 0.5),
            "water" => Stall::Water,
            // Out of the stocks (the item the crime); a body let out of a tinker's trap is
            // the tinkering's (`tinker.rs`, item `item.<device>`).
            "freed" if !item.starts_with("item.") => Stall::Freed,
            _ => return None,
        })
    }

    pub fn name(self) -> String {
        match self {
            Stall::Paid(_) => "market.paid".into(),
            Stall::LockedIn => "stocks.locked".into(),
            Stall::Pelt(t, true) => format!("stocks.pelt.{}", t.name()),
            Stall::Pelt(t, false) => format!("stocks.miss.{}", t.name()),
            Stall::Water => "stocks.water".into(),
            Stall::Freed => "stocks.freed".into(),
        }
    }
}

/// Seasoned oak boards meeting: the stocks' clap.
fn clap(f: &mut Foley, at: f32, force: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.0012,
        force,
        modes(
            fs,
            rng.range(190.0, 230.0),
            &[
                (1.0, 0.09, 1.0),
                (2.27, 0.06, 0.6),
                (3.9, 0.04, 0.4),
                (6.1, 0.025, 0.25),
            ],
        ),
    );
    f.burst(
        at,
        0.04,
        Biquad::bandpass(fs, 1_600.0, 0.8),
        0.3 * force,
        0.05,
    );
}

/// An iron hasp and padlock snapped: a bright click with a ring.
fn hasp(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.0002,
        0.45,
        modes(
            fs,
            rng.range(1_700.0, 2_000.0),
            &[(1.0, 0.12, 1.0), (2.76, 0.07, 0.5), (5.4, 0.04, 0.3)],
        ),
    );
    f.strike(
        at + 0.004,
        0.0006,
        0.3,
        modes(
            fs,
            rng.range(650.0, 750.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.4)],
        ),
    );
}

/// A wet splat: a soft, low slap and the wet of it spreading.
pub(crate) fn splat(f: &mut Foley, at: f32, low: f32, wet: f32, rng: &mut Noise, rec: &mut Rec) {
    let fs = f.fs;
    f.strike(
        at,
        0.004,
        low * 1.6,
        modes(
            fs,
            rng.range(150.0, 190.0),
            &[(1.0, 0.05, 1.0), (1.9, 0.03, 0.4), (3.2, 0.015, 0.2)],
        ),
    );
    let b = f.burst(
        at,
        0.2,
        Biquad::bandpass(fs, rng.range(800.0, 1_100.0), 0.7),
        0.6 * wet,
        0.03,
    );
    b.grains = 0.35;
    let b = f.burst(
        at + 0.02,
        0.3,
        Biquad::bandpass(fs, 2_200.0, 0.9),
        0.15 * wet,
        0.1,
    );
    b.grains = 0.6;
    rec.take(f, "flesh", at, 0.03 * wet, 0.3);
}

/// The sound of a market or stocks moment.
pub(crate) fn sound(
    stall: Stall,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4D41_524B));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5354_4F43),
    };
    match stall {
        Stall::Paid(n) => {
            // Counted one by one into a palm: soft, dull clinks.
            let count = (n.round() as usize).clamp(1, 6);
            let mut t = 0.0;
            for _ in 0..count {
                f.strike(
                    t,
                    0.0003,
                    rng.range(0.2, 0.32),
                    modes(
                        fs,
                        rng.range(2_600.0, 3_800.0),
                        &[(1.0, 0.06, 1.0), (1.52, 0.04, 0.5), (2.4, 0.025, 0.3)],
                    ),
                );
                t += rng.range(0.16, 0.26);
            }
            if count >= 4 {
                rec.take(&mut f, "coins", t, 0.025, 0.6);
            }
            f.last(t + 0.5);
        }
        Stall::LockedIn => {
            // The board swung down, a clap over neck and wrists, the hasp snapped home.
            let b = f.burst(0.0, 0.25, Biquad::bandpass(fs, 500.0, 2.0), 0.08, 0.6);
            b.grains = 0.2;
            clap(&mut f, 0.26, 0.9, &mut rng);
            clap(&mut f, 0.31, 0.35, &mut rng);
            hasp(&mut f, 0.85, &mut rng);
            f.last(1.4);
        }
        Stall::Pelt(thrown, hit) => {
            // The throw's whoosh, then what it struck.
            f.whoosh(0.0, 0.18, 500.0, 1_400.0, 0.06);
            let at = 0.22;
            if hit {
                match thrown {
                    Thrown::Egg => {
                        f.strike(
                            at,
                            0.0002,
                            0.25,
                            modes(fs, rng.range(3_800.0, 4_600.0), &[(1.0, 0.012, 1.0)]),
                        );
                        splat(&mut f, at + 0.003, 0.15, 0.8, &mut rng, &mut rec);
                    }
                    Thrown::Veg => {
                        f.strike(
                            at,
                            0.004,
                            0.8,
                            modes(
                                fs,
                                rng.range(160.0, 220.0),
                                &[(1.0, 0.05, 1.0), (2.1, 0.025, 0.4)],
                            ),
                        );
                        let b = f.burst(at, 0.12, Biquad::bandpass(fs, 2_200.0, 0.7), 0.25, 0.05);
                        b.grains = 0.5;
                    }
                    Thrown::Mud => splat(&mut f, at, 0.5, 1.0, &mut rng, &mut rec),
                    Thrown::Fish => splat(&mut f, at, 0.35, 0.9, &mut rng, &mut rec),
                }
                // The board knocked as the head jerks.
                clap(&mut f, at + 0.06, 0.15, &mut rng);
            } else {
                // Past the head, onto the boards behind.
                match thrown {
                    Thrown::Egg => splat(&mut f, at + 0.1, 0.05, 0.4, &mut rng, &mut rec),
                    Thrown::Veg => {
                        f.strike(
                            at + 0.1,
                            0.003,
                            0.5,
                            modes(fs, rng.range(140.0, 180.0), &[(1.0, 0.05, 1.0)]),
                        );
                        f.strike(
                            at + 0.32,
                            0.003,
                            0.2,
                            modes(fs, rng.range(140.0, 180.0), &[(1.0, 0.05, 1.0)]),
                        );
                    }
                    _ => splat(&mut f, at + 0.1, 0.25, 0.5, &mut rng, &mut rec),
                }
            }
            f.last(0.9);
        }
        Stall::Water => {
            if !rec.take(&mut f, "pour", 0.0, 0.06, 1.2) {
                let b = f.burst(0.0, 1.0, Biquad::bandpass(fs, 900.0, 1.2), 0.2, 0.1);
                b.wobble = 11.0;
            }
            rec.take(&mut f, "sip", 1.3, 0.06, 1.0);
            f.last(2.6);
        }
        Stall::Freed => {
            if !rec.take(&mut f, "unlock", 0.0, 0.035, 1.0) {
                hasp(&mut f, 0.0, &mut rng);
            }
            // The board heaved up on its hinge, creaking.
            f.squeal(
                0.6,
                40,
                70.0,
                0.25,
                modes(
                    fs,
                    rng.range(300.0, 380.0),
                    &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.4)],
                ),
            );
            clap(&mut f, 1.25, 0.4, &mut rng);
            f.last(1.8);
        }
    }
    f
}

/// Plays market and stocks story events where they happen.
pub(crate) fn market_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.market {
        stories.clear();
        return;
    }
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for s in stories.read() {
        let Some(stall) = Stall::of(&s.kind, &s.item, s.amount) else {
            continue;
        };
        // Heard where it lands: pennies at the buyer, the stocks at whoever is in them.
        let who = match stall {
            Stall::Paid(_) => s.actor,
            _ => s.target.or(s.actor),
        };
        let at: DVec3 = who
            .and_then(|a| places.get(a).ok())
            .map(|t| t.translation())
            .unwrap_or(listener);
        let reach = match stall {
            Stall::Paid(_) => 18.0,
            _ => 40.0,
        };
        if at.distance(listener) > reach as f64 {
            continue;
        }
        let seed = audio.next_seed();
        let f = sound(stall, fs, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at).range(1.5, reach).reverb(0.2).gain_db(
                if matches!(stall, Stall::Pelt(..)) {
                    4.0
                } else {
                    0.0
                },
            ),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: stall.name(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn market_and_stocks_events_say_what_is_heard() {
        assert_eq!(Stall::of("bought", "bread", 3.0), Some(Stall::Paid(3.0)));
        assert_eq!(
            Stall::of("pelt", "rotten_egg", 1.0),
            Some(Stall::Pelt(Thrown::Egg, true))
        );
        assert_eq!(
            Stall::of("pelt", "cabbage", 0.0),
            Some(Stall::Pelt(Thrown::Veg, false))
        );
        assert_eq!(Thrown::of("fish_head"), Thrown::Fish);
        assert_eq!(Thrown::of("mud"), Thrown::Mud);
        assert_eq!(Stall::of("cry", "bread", 0.0), None);
        assert_eq!(Stall::of("freed", "theft", 2.0), Some(Stall::Freed));
        assert_eq!(Stall::of("freed", "item.spring_trap", 0.0), None);
    }

    #[test]
    fn every_stall_sound_is_short_and_not_clipping() {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        let all = [
            Stall::Paid(1.0),
            Stall::Paid(6.0),
            Stall::LockedIn,
            Stall::Pelt(Thrown::Egg, true),
            Stall::Pelt(Thrown::Veg, true),
            Stall::Pelt(Thrown::Mud, true),
            Stall::Pelt(Thrown::Fish, true),
            Stall::Pelt(Thrown::Veg, false),
            Stall::Water,
            Stall::Freed,
        ];
        for s in all {
            let mut f = sound(s, fs, 5, &mut recordings, false);
            let mut buf = vec![0.0; (fs * 4.0) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!((n as f32 / fs) < 3.0, "{s:?} lasts {} s", n as f32 / fs);
            assert!(peak > 0.01 && peak < 0.99, "{s:?} peak {peak}");
        }
    }
}
