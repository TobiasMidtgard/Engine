//! A home of your own, heard (the RPG's homes: `engine_rpg::homes`). Buying, building and
//! furnishing are done from the plans by the plot, and a stage's hours pass in a moment, so
//! each is heard as a short scene on the interface bus, the way the toast names it:
//!
//! * **Bought** (`home_bought`): the deed unfolded, the price counted out, the keys handed over.
//! * **Built** (`home_built`, `amount` the stage): the work of the stage in a few seconds:
//!   footings (picks in the ground, stones set, the floor's planks laid and nailed), the frame
//!   (a saw, a beam dropped, pegs driven with the mallet, walls nailed), the roof (rafters
//!   nailed, thatch laid and beaten down), the door and hearth.
//! * **Standing** (`home_standing`): the hearth's stones set, the door hung and shut on its
//!   latch, the first fire catching.
//! * **Furnished** (`furnished`, `item` the upgrade): a bed, a chest, an herb table, a cooking
//!   hearth, a weapon rack, a lock and bar, a garden bed, each put in.
//!
//! As Skyrim's Hearthfire and Kingdom Come: Deliverance 2's homes: a house you raise and fill
//! is heard going up, not just counted.

use std::sync::OnceLock;

use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The one building counts as the player within this of the ears, m.
const YOURS_M: f64 = 8.0;

/// Recorded takes: `hammer_nail`, `hand_saw`, `key_jingle`, `stone_set`, `wood_plank`,
/// `mallet` (with the pack's, the work's and the farm's takes).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/homes.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/homes.json: {e}");
                Vec::new()
            })
    })
}

/// What happened to the home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeMoment {
    Bought,
    /// A stage built (1 the footings, 2 the frame, 3 the roof, 4 or more the door and hearth).
    Built(u32),
    Standing,
    Furnished(Upgrade),
}

/// The things a home is furnished with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upgrade {
    Bed,
    Chest,
    HerbTable,
    CookHearth,
    WeaponRack,
    Lock,
    Garden,
    Other,
}

impl HomeMoment {
    pub fn of(kind: &str, amount: f64, item: &str) -> Option<Self> {
        Some(match kind {
            "home_bought" => Self::Bought,
            "home_built" => Self::Built(amount.max(1.0) as u32),
            "home_standing" => Self::Standing,
            "furnished" => Self::Furnished(match item {
                "bed" => Upgrade::Bed,
                "chest" => Upgrade::Chest,
                "herb_table" => Upgrade::HerbTable,
                "cook_hearth" => Upgrade::CookHearth,
                "weapon_rack" => Upgrade::WeaponRack,
                "lock_and_bar" => Upgrade::Lock,
                "garden" => Upgrade::Garden,
                _ => Upgrade::Other,
            }),
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Bought => "home.bought",
            Self::Built(_) => "home.built",
            Self::Standing => "home.standing",
            Self::Furnished(_) => "home.furnished",
        }
    }
}

// --------------------------------------------------------------------------- the pieces

struct Work<'r> {
    f: Foley,
    rec: Rec<'r>,
    rng: Noise,
}

impl Work<'_> {
    fn fs(&self) -> f32 {
        self.f.fs
    }

    /// A nail driven: a few blows, ringing higher as it goes home, the last one flat on wood.
    fn nail(&mut self, at: f32, blows: usize) -> f32 {
        let mut t = at;
        for k in 0..blows {
            let last = k + 1 == blows;
            if !self.rec.take(&mut self.f, "hammer_nail", t, 0.05, 0.3) {
                let fs = self.fs();
                let hz = 2_600.0 + 500.0 * k as f32 + self.rng.range(-150.0, 150.0);
                if !last {
                    self.f.strike(
                        t,
                        0.0003,
                        0.25,
                        modes(fs, hz, &[(1.0, 0.09, 1.0), (2.7, 0.05, 0.4)]),
                    );
                }
                let wood = self.rng.range(380.0, 520.0);
                self.f.strike(
                    t,
                    0.0009,
                    if last { 0.7 } else { 0.4 },
                    modes(
                        fs,
                        wood,
                        &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.5), (4.6, 0.02, 0.3)],
                    ),
                );
            }
            t += self.rng.range(0.24, 0.32);
        }
        t
    }

    /// A stone set down on stones: the knock and grind.
    fn stone(&mut self, at: f32) {
        if self.rec.take(&mut self.f, "stone_set", at, 0.06, 0.8) {
            return;
        }
        let fs = self.fs();
        let hz = self.rng.range(700.0, 1_100.0);
        self.f.strike(
            at,
            0.0015,
            0.8,
            modes(
                fs,
                hz,
                &[(1.0, 0.025, 1.0), (1.7, 0.02, 0.6), (2.9, 0.015, 0.4)],
            ),
        );
        self.f
            .burst(at, 0.08, Biquad::lowpass(fs, 180.0, 0.8), 0.4, 0.05);
        let s = self.f.burst(
            at + 0.03,
            0.25,
            Biquad::bandpass(fs, 2_400.0, 0.9),
            0.05,
            0.2,
        );
        s.grains = 0.7;
    }

    /// A plank or beam laid or dropped.
    fn plank(&mut self, at: f32, heavy: f32) {
        if self
            .rec
            .take(&mut self.f, "wood_plank", at, 0.035 * heavy, 0.9)
        {
            return;
        }
        let fs = self.fs();
        let hz = self.rng.range(140.0, 200.0) / heavy.sqrt();
        self.f.strike(
            at,
            0.002,
            0.9 * heavy,
            modes(
                fs,
                hz,
                &[(1.0, 0.12, 1.0), (2.76, 0.07, 0.5), (5.4, 0.04, 0.3)],
            ),
        );
        // The other end coming down.
        self.f.strike(
            at + self.rng.range(0.07, 0.12),
            0.002,
            0.5 * heavy,
            modes(fs, hz * 1.1, &[(1.0, 0.1, 1.0), (2.76, 0.06, 0.4)]),
        );
    }

    /// A few strokes of the hand saw through a board.
    fn saw(&mut self, at: f32, strokes: usize) -> f32 {
        let fs = self.fs();
        let len = strokes as f32 * 0.42;
        if self.rec.take(&mut self.f, "hand_saw", at, 0.06, len) {
            return at + len;
        }
        let mut t = at;
        for k in 0..strokes {
            let push = k % 2 == 0;
            let d = self.rng.range(0.34, 0.42);
            let s = self.f.burst(
                t,
                d,
                Biquad::bandpass(fs, if push { 3_400.0 } else { 2_600.0 }, 1.6),
                if push { 0.12 } else { 0.07 },
                0.3,
            );
            s.grains = 0.35;
            s.wobble = 1.0 / d;
            t += d + 0.03;
        }
        t
    }

    /// The mallet on a peg: a dull, hollow knock.
    fn mallet(&mut self, at: f32) {
        if self.rec.take(&mut self.f, "mallet", at, 0.06, 0.5) {
            return;
        }
        let fs = self.fs();
        let hz = self.rng.range(240.0, 320.0);
        self.f.strike(
            at,
            0.003,
            0.8,
            modes(
                fs,
                hz,
                &[(1.0, 0.06, 1.0), (2.2, 0.035, 0.4), (3.9, 0.02, 0.2)],
            ),
        );
    }

    /// Straw or thatch laid, rustled and beaten down.
    fn thatch(&mut self, at: f32) {
        if !(self.rec.take(&mut self.f, "sheaf_drop", at, 0.06, 0.8)
            || self.rec.take(&mut self.f, "straw", at, 0.05, 0.8))
        {
            let fs = self.fs();
            let s = self
                .f
                .burst(at, 0.4, Biquad::bandpass(fs, 3_000.0, 0.8), 0.09, 0.15);
            s.grains = 0.8;
        }
    }

    /// Iron keys on a ring, handed over.
    fn keys(&mut self, at: f32) {
        if self.rec.take(&mut self.f, "key_jingle", at, 0.05, 1.0) {
            return;
        }
        let fs = self.fs();
        for _ in 0..9 {
            let t = at + self.rng.range(0.0, 0.5);
            let hz = self.rng.range(2_800.0, 5_200.0);
            self.f.strike(
                t,
                0.0002,
                self.rng.range(0.05, 0.12),
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.22, 1.0), (2.4, 0.12, 0.5), (4.1, 0.06, 0.3)],
                ),
            );
        }
    }

    /// The price counted out on the board.
    fn coins(&mut self, at: f32, n: usize) {
        if self.rec.take(&mut self.f, "coins", at, 0.05, 1.2) {
            return;
        }
        let fs = self.fs();
        let mut t = at;
        for _ in 0..n {
            let hz = self.rng.range(3_400.0, 4_600.0);
            self.f.strike(
                t,
                0.0002,
                0.12,
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.25, 1.0), (1.48, 0.2, 0.6), (2.3, 0.12, 0.4)],
                ),
            );
            t += self.rng.range(0.12, 0.2);
        }
    }

    /// A wooden door swung on new hinges and shut on its latch.
    fn door(&mut self, at: f32) {
        let fs = self.fs();
        let hz = self.rng.range(500.0, 700.0);
        let rate = self.rng.range(40.0, 60.0);
        self.f.squeal(
            at,
            (0.6 * rate) as u32,
            rate,
            0.04,
            modes(
                fs,
                hz,
                &[(1.0, 0.04, 1.0), (2.1, 0.03, 0.5), (3.5, 0.02, 0.3)],
            ),
        );
        let shut = at + 0.8;
        self.f.strike(
            shut,
            0.003,
            0.9,
            modes(
                fs,
                120.0,
                &[(1.0, 0.1, 1.0), (2.3, 0.06, 0.5), (3.8, 0.04, 0.3)],
            ),
        );
        // The latch dropping into its keeper.
        self.f.strike(
            shut + 0.03,
            0.0004,
            0.2,
            modes(fs, 2_300.0, &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.4)]),
        );
    }

    /// A fire caught: the kindling's crackle, the draw up the new chimney.
    fn fire(&mut self, at: f32, len: f32) {
        let fs = self.fs();
        self.f.whoosh(at, 0.7, 200.0, 900.0, 0.05);
        let s = self
            .f
            .burst(at + 0.2, len, Biquad::bandpass(fs, 2_800.0, 0.8), 0.08, 0.3);
        s.grains = 0.93;
        let s = self
            .f
            .burst(at + 0.3, len, Biquad::lowpass(fs, 300.0, 0.7), 0.06, 0.4);
        s.wobble = 2.0;
    }

    /// Paper or parchment unfolded.
    fn deed(&mut self, at: f32) {
        if !(self.rec.take(&mut self.f, "scroll", at, 0.05, 1.0)
            || self.rec.take(&mut self.f, "page", at, 0.05, 1.0))
        {
            let fs = self.fs();
            let s = self
                .f
                .burst(at, 0.5, Biquad::bandpass(fs, 3_800.0, 0.7), 0.08, 0.2);
            s.grains = 0.75;
        }
    }

    /// Small things set down: glass jars, pots.
    fn jars(&mut self, at: f32, n: usize) {
        let fs = self.fs();
        let mut t = at;
        for _ in 0..n {
            let hz = self.rng.range(1_800.0, 3_000.0);
            self.f.strike(
                t,
                0.0004,
                0.15,
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.15, 1.0), (2.3, 0.08, 0.4), (3.9, 0.05, 0.2)],
                ),
            );
            t += self.rng.range(0.2, 0.35);
        }
    }

    /// Iron hung or set down: a pot hook, a griddle, a blade on its pegs.
    fn iron(&mut self, at: f32, hz: f32, force: f32) {
        let fs = self.fs();
        self.f.strike(
            at,
            0.0006,
            force,
            modes(
                fs,
                hz,
                &[
                    (1.0, 0.5, 1.0),
                    (2.76, 0.3, 0.5),
                    (5.4, 0.18, 0.3),
                    (8.9, 0.1, 0.2),
                ],
            ),
        );
    }

    /// Ground dug with a spade.
    fn dig(&mut self, at: f32) {
        if self.rec.take(&mut self.f, "hoe", at, 0.08, 0.6) {
            return;
        }
        let fs = self.fs();
        self.f
            .burst(at, 0.12, Biquad::lowpass(fs, 400.0, 0.8), 0.3, 0.05);
        let s = self.f.burst(
            at + 0.05,
            0.3,
            Biquad::bandpass(fs, 1_500.0, 0.8),
            0.06,
            0.1,
        );
        s.grains = 0.7;
    }
}

/// The scene for `m`, a few seconds long.
pub(crate) fn home_sound(
    m: HomeMoment,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut w = Work {
        f: Foley::new(fs, Noise::new(seed ^ 0x484f_4d45)),
        rec: Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x4255_494c),
        },
        rng: Noise::new(seed | 1),
    };
    let end = match m {
        HomeMoment::Bought => {
            w.deed(0.0);
            w.coins(1.0, 6);
            w.keys(2.4);
            3.6
        }
        HomeMoment::Built(1) => {
            // Footings: the ground cut, the stones set, the floor laid and nailed.
            w.dig(0.0);
            w.dig(0.45);
            for k in 0..4 {
                w.stone(1.1 + 0.42 * k as f32);
            }
            w.plank(3.0, 1.0);
            w.plank(3.5, 0.9);
            let t = w.nail(4.1, 3);
            w.nail(t + 0.15, 3) + 0.5
        }
        HomeMoment::Built(2) => {
            // The frame: a beam sawn and dropped, pegged, walls nailed on.
            let t = w.saw(0.0, 6);
            w.plank(t + 0.2, 1.6);
            for k in 0..3 {
                w.mallet(t + 0.9 + 0.38 * k as f32);
            }
            let mut t = t + 2.2;
            for _ in 0..3 {
                t = w.nail(t, 3) + 0.12;
            }
            t + 0.4
        }
        HomeMoment::Built(3) => {
            // The roof: rafters nailed, thatch laid and beaten down with the legget.
            let mut t = w.nail(0.0, 4) + 0.1;
            t = w.nail(t, 3) + 0.3;
            for k in 0..3 {
                w.thatch(t + 0.55 * k as f32);
            }
            t += 1.8;
            for k in 0..4 {
                w.mallet(t + 0.3 * k as f32);
            }
            t + 1.6
        }
        HomeMoment::Built(_) | HomeMoment::Standing => {
            // The door and hearth: the hearth's stones, the door hung, the first fire.
            for k in 0..3 {
                w.stone(0.4 * k as f32);
            }
            let t = w.nail(1.4, 3);
            w.door(t + 0.3);
            if m == HomeMoment::Standing {
                w.fire(t + 1.8, 2.4);
                t + 4.4
            } else {
                t + 1.6
            }
        }
        HomeMoment::Furnished(u) => match u {
            Upgrade::Bed => {
                w.plank(0.0, 1.0);
                w.plank(0.5, 0.8);
                let t = w.nail(1.0, 3);
                w.thatch(t + 0.2);
                t + 1.3
            }
            Upgrade::Chest => {
                w.plank(0.0, 1.3);
                // The lid lifted and let fall.
                w.door(0.7);
                1.9
            }
            Upgrade::HerbTable => {
                w.plank(0.0, 1.5);
                w.jars(0.8, 5);
                2.4
            }
            Upgrade::CookHearth => {
                w.iron(0.0, 380.0, 0.5);
                w.iron(0.6, 260.0, 0.7);
                w.fire(1.2, 1.6);
                3.0
            }
            Upgrade::WeaponRack => {
                let t = w.nail(0.0, 3);
                w.iron(t + 0.3, 1_400.0, 0.25);
                w.iron(t + 0.9, 1_100.0, 0.25);
                w.plank(t + 1.4, 0.5);
                t + 2.1
            }
            Upgrade::Lock => {
                let t = w.nail(0.0, 2);
                if !w.rec.take(&mut w.f, "lock", t + 0.3, 0.06, 0.8) {
                    w.iron(t + 0.3, 2_200.0, 0.2);
                }
                w.keys(t + 1.0);
                // The bar dropped into its brackets.
                w.plank(t + 1.9, 1.2);
                t + 2.6
            }
            Upgrade::Garden => {
                for k in 0..3 {
                    w.dig(0.55 * k as f32);
                }
                if !w.rec.take(&mut w.f, "seed_handful", 1.9, 0.02, 0.5) {
                    w.thatch(1.9);
                }
                2.6
            }
            Upgrade::Other => {
                w.plank(0.0, 1.0);
                w.nail(0.5, 3) + 0.4
            }
        },
    };
    w.f.last(end);
    w.f
}

// --------------------------------------------------------------------------- the system

pub(crate) fn home_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.homes {
        stories.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for s in stories.read() {
        let Some(m) = HomeMoment::of(&s.kind, s.amount, &s.item) else {
            continue;
        };
        // Yours: the one building is the player (an actor with no place is taken to be).
        let yours = s
            .actor
            .and_then(|a| places.get(a).ok())
            .is_none_or(|t| t.translation().distance(ears) < YOURS_M);
        if !yours {
            continue;
        }
        let seed = audio.next_seed();
        let sound = home_sound(m, fs, seed, &mut recordings, wait);
        let id = audio.play_boxed(Box::new(sound), PlayOptions::ui().gain_db(-4.0));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: None,
                name: m.name().into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(m: HomeMoment, seed: u64) -> Vec<f32> {
        let mut rec = Recordings::default();
        let mut f = home_sound(m, FS, seed, &mut rec, false);
        let mut out = vec![0.0; (12.0 * FS) as usize];
        let n = f.fill(&mut out);
        out.truncate(n);
        out
    }

    #[test]
    fn every_moment_is_a_short_audible_scene_that_never_clips() {
        let all = [
            HomeMoment::Bought,
            HomeMoment::Built(1),
            HomeMoment::Built(2),
            HomeMoment::Built(3),
            HomeMoment::Built(4),
            HomeMoment::Standing,
            HomeMoment::Furnished(Upgrade::Bed),
            HomeMoment::Furnished(Upgrade::Chest),
            HomeMoment::Furnished(Upgrade::HerbTable),
            HomeMoment::Furnished(Upgrade::CookHearth),
            HomeMoment::Furnished(Upgrade::WeaponRack),
            HomeMoment::Furnished(Upgrade::Lock),
            HomeMoment::Furnished(Upgrade::Garden),
            HomeMoment::Furnished(Upgrade::Other),
        ];
        for (k, m) in all.into_iter().enumerate() {
            let x = render(m, k as u64 + 1);
            let secs = x.len() as f32 / FS;
            assert!((1.5..9.0).contains(&secs), "{m:?}: {secs} s");
            let peak = x.iter().fold(0.0f32, |p, v| p.max(v.abs()));
            assert!(peak > 0.05 && peak < 1.0, "{m:?}: peak {peak}");
        }
    }

    #[test]
    fn the_stages_are_told_apart_by_their_work() {
        assert_eq!(
            HomeMoment::of("home_built", 2.0, ""),
            Some(HomeMoment::Built(2))
        );
        assert_eq!(
            HomeMoment::of("furnished", 0.0, "lock_and_bar"),
            Some(HomeMoment::Furnished(Upgrade::Lock))
        );
        assert_eq!(HomeMoment::of("buy", 1.0, ""), None);
        // The frame is mostly sawing and nailing: busier than the bed going in.
        let frame = render(HomeMoment::Built(2), 3);
        let bed = render(HomeMoment::Furnished(Upgrade::Bed), 3);
        assert!(frame.len() > bed.len());
    }
}
