//! Making and gathering things: a story event `craft` (something made at a station), `gather`
//! (herbs picked, a kill skinned, ore broken off) or `taste` (a brew or food tasted), its actor
//! the one doing it, is heard there once as a short piece of work:
//!
//! * at the anvil, hammer blows ringing on it, and a blade quenched with a hiss; armour ends
//!   with its rings and plates settling;
//! * at the smelter, the bellows pumped, the fire roaring up and the metal poured into the
//!   mould;
//! * at the alchemist's bench, the pestle grinding round the mortar, the brew poured into a
//!   vial rising in pitch as it fills, the cork pushed home and the glass set down;
//! * at the fire or the kitchen, a pan sizzling, the pot's lid and the spoon;
//! * at the tanner's rack, a hide scraped and stretched; at the workbench, the awl punched
//!   through leather and the thread drawn;
//! * herbs torn from their stems, a kill cut and its hide pulled, ore broken from the rock;
//! * a taste: a sip, a swallow, a breath out.
//!
//! What was made says where: the game can name the station or the craft in the event's
//! `place` ("anvil", "smelter", "bench", "fire", "kitchen", "rack", "workbench"; or
//! "smithing", "alchemy", "cooking", "leatherwork"), else the item's name is read
//! ("arming_sword" at the anvil, "fish_soup" at the fire, an unknown brew at the bench).
//! Recorded takes (`assets/audio/crafting.json`, and the anvil from `work.json`) play under the
//! synthesis where they have loaded.

use std::sync::OnceLock;

use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// What is being done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// A blade forged and quenched.
    Blade,
    /// Armour or a blunt thing forged.
    Armour,
    Smelt,
    Brew,
    Cook,
    Tan,
    Leather,
    Herb,
    Skin,
    Ore,
    Taste,
}

/// Whole words of an item's id ("boiled_leather_cuirass" → boiled, leather, cuirass).
fn words(item: &str) -> Vec<String> {
    item.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn any(words: &[String], of: &[&str]) -> bool {
    words
        .iter()
        .any(|w| of.iter().any(|o| w == o || w.trim_end_matches('s') == *o))
}

impl Work {
    /// The work a story event is heard as, if any.
    pub fn of(kind: &str, place: &str, item: &str) -> Option<Work> {
        let w = words(item);
        match kind {
            "taste" => Some(Work::Taste),
            "gather" => Some(
                if any(
                    &w,
                    &[
                        "pelt", "meat", "fang", "antler", "hide", "fur", "horn", "tusk",
                    ],
                ) {
                    Work::Skin
                } else if any(
                    &w,
                    &["ore", "stone", "iron", "copper", "tin", "coal", "salt"],
                ) {
                    Work::Ore
                } else {
                    Work::Herb
                },
            ),
            "craft" => Some(Self::made(place, &w)),
            _ => None,
        }
    }

    fn made(place: &str, w: &[String]) -> Work {
        let blade = any(
            w,
            &[
                "sword",
                "greatsword",
                "axe",
                "dagger",
                "dirk",
                "cutlass",
                "knife",
                "spear",
                "hatchet",
                "blade",
                "falchion",
                "sabre",
                "saber",
                "glaive",
                "halberd",
                "pick",
                "arrowhead",
                "scythe",
                "sickle",
            ],
        );
        let forge = |blade: bool| if blade { Work::Blade } else { Work::Armour };
        match place.to_ascii_lowercase().as_str() {
            "anvil" | "forge" | "smithy" => return forge(blade),
            "smelter" | "furnace" => return Work::Smelt,
            "bench" | "alchemy" | "herb_table" | "alembic" => return Work::Brew,
            "fire" | "kitchen" | "cooking" | "hearth" | "campfire" => return Work::Cook,
            "rack" | "tanning" => return Work::Tan,
            "workbench" | "leatherwork" => return Work::Leather,
            "smithing" => {
                return if any(w, &["ingot", "silver", "gold", "steel", "bar"]) {
                    Work::Smelt
                } else {
                    forge(blade)
                };
            }
            _ => {}
        }
        if w.len() <= 2 && any(w, &["leather", "fur", "hide"]) && !any(w, &["strip"]) {
            Work::Tan
        } else if any(
            w,
            &[
                "leather", "jerkin", "coat", "jack", "padding", "strap", "belt", "boot", "glove",
            ],
        ) {
            Work::Leather
        } else if any(w, &["ingot", "silver", "gold", "nugget"]) {
            Work::Smelt
        } else if blade {
            Work::Blade
        } else if any(
            w,
            &[
                "mace",
                "helm",
                "cuirass",
                "gauntlet",
                "brigandine",
                "mail",
                "plate",
                "shield",
                "hammer",
                "greave",
                "vambrace",
                "nail",
                "horseshoe",
                "hauberk",
                "coif",
            ],
        ) {
            Work::Armour
        } else if any(
            w,
            &[
                "bread", "flour", "ration", "pie", "boar", "stew", "soup", "fish", "roast",
                "jerky", "porridge", "eel", "crab", "barley", "meat", "boil", "cake", "pottage",
                "grilled", "smoked", "egg", "sausage",
            ],
        ) {
            Work::Cook
        } else {
            Work::Brew
        }
    }

    fn name(self) -> &'static str {
        match self {
            Work::Blade => "blade",
            Work::Armour => "armour",
            Work::Smelt => "smelt",
            Work::Brew => "brew",
            Work::Cook => "cook",
            Work::Tan => "tan",
            Work::Leather => "leather",
            Work::Herb => "herb",
            Work::Skin => "skin",
            Work::Ore => "ore",
            Work::Taste => "taste",
        }
    }
}

/// Recorded crafting takes (`assets/audio/crafting.json`), by species.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/crafting.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/crafting.json: {e}");
                Vec::new()
            })
    })
}

/// Recorded takes for the work, laid under the synthesis as it goes.
struct Rec<'a> {
    recordings: &'a mut Recordings,
    wait: bool,
    rng: Noise,
}

impl Rec<'_> {
    /// A recorded `species` take at `at` s, `rms` loud (from the crafting takes, or the work
    /// takes for the anvil). Whether one played.
    fn take(&mut self, f: &mut Foley, species: &str, at: f32, rms: f32, max_s: f32) -> bool {
        let all: Vec<(&'static TakeFile, Cut)> = takes()
            .iter()
            .chain(crate::work::takes().iter())
            .filter(|t| t.species == species)
            .flat_map(|t| t.cuts.iter().map(move |c| (t, *c)))
            .collect();
        if all.is_empty() {
            return false;
        }
        for (t, _) in &all {
            self.recordings.get(&t.path());
        }
        let (file, mut cut) = all[self.rng.next_u32() as usize % all.len()];
        let Some(rec) = (if self.wait {
            self.recordings.wait(&file.path(), 5.0)
        } else {
            self.recordings.loaded(&file.path())
        }) else {
            return false;
        };
        cut.end = cut.end.min(cut.start + max_s);
        let pitch = self.rng.range(0.96, 1.04);
        match TakeSound::filtered(
            f.fs,
            &rec,
            cut,
            pitch,
            rms / cut.rms.max(1e-5),
            file.highpass_hz,
        ) {
            Some(t) => {
                f.take(at, t);
                true
            }
            None => false,
        }
    }
}

/// A hammer blow on the anvil at `at` s, for others (the smithy's forging loop).
pub(crate) fn anvil_blow(
    f: &mut Foley,
    rng: &mut Noise,
    at: f32,
    recordings: &mut Recordings,
    wait: bool,
    hz: f32,
) {
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(rng.next_u32() as u64 | 1),
    };
    blow(f, rng, at, &mut rec, hz);
}

/// A hammer blow on the anvil at `at` s.
fn blow(f: &mut Foley, rng: &mut Noise, at: f32, rec: &mut Rec, hz: f32) {
    let fs = f.fs;
    if !rec.take(f, "anvil", at, 0.08, 1.0) {
        f.strike(
            at,
            0.0004,
            0.8,
            modes(
                fs,
                hz * rng.range(0.99, 1.01),
                &[
                    (1.0, 0.6, 1.0),
                    (2.76, 0.4, 0.6),
                    (5.4, 0.25, 0.4),
                    (8.9, 0.15, 0.25),
                ],
            ),
        );
    }
    // The hot iron under the hammer: a dull thud with the ring.
    f.strike(
        at,
        0.002,
        0.3,
        modes(fs, rng.range(180.0, 260.0), &[(1.0, 0.05, 1.0)]),
    );
}

/// The work as one piece of foley.
pub(crate) fn sound(
    work: Work,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed ^ 0x00C2_AF75);
    let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64 | 1));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(rng.next_u32() as u64 | 1),
    };
    match work {
        Work::Blade | Work::Armour => {
            let hz = rng.range(780.0, 900.0);
            let n = if work == Work::Blade { 4 } else { 5 };
            let mut at = 0.0;
            for _ in 0..n {
                blow(&mut f, &mut rng, at, &mut rec, hz);
                at += rng.range(0.42, 0.55);
            }
            if work == Work::Blade {
                // Into the trough: the water boils off the steel.
                let q = at + 0.4;
                f.burst(q, 0.1, Biquad::lowpass(fs, 700.0, 0.7), 0.3, 0.05);
                if !rec.take(&mut f, "quench", q, 0.1, 3.0) {
                    let h = f.burst(q, 2.2, Biquad::highpass(fs, 2_400.0, 0.7), 0.16, 0.02);
                    h.glide = Some((2_400.0, 4_200.0, 0.7));
                    h.grains = 0.15;
                    f.burst(q + 0.05, 1.6, Biquad::bandpass(fs, 800.0, 1.0), 0.12, 0.05)
                        .grains = 0.8;
                }
                f.last(q + 2.6);
            } else {
                // The piece set down: rings and plates settling.
                let d = at + 0.3;
                for _ in 0..rng.range(6.0, 12.0) as u32 {
                    f.strike(
                        d + rng.range(0.0, 0.45),
                        0.0003,
                        rng.range(0.1, 0.3),
                        modes(
                            fs,
                            rng.range(2_000.0, 5_000.0),
                            &[(1.0, 0.12, 1.0), (1.7, 0.08, 0.5)],
                        ),
                    );
                }
                f.strike(
                    d,
                    0.003,
                    0.4,
                    modes(
                        fs,
                        rng.range(300.0, 420.0),
                        &[(1.0, 0.15, 1.0), (2.3, 0.1, 0.4)],
                    ),
                );
                f.last(d + 1.2);
            }
        }
        Work::Smelt => {
            // The bellows, twice, the fire roaring up with each.
            for k in 0..2 {
                let at = k as f32 * 0.9;
                if !rec.take(&mut f, "bellows", at, 0.08, 0.9) {
                    f.burst(at, 0.7, Biquad::lowpass(fs, 420.0, 0.7), 0.35, 0.45);
                    f.squeal(
                        at + 0.05,
                        rng.range(8.0, 14.0) as u32,
                        20.0,
                        0.06,
                        modes(fs, rng.range(260.0, 340.0), &[(1.0, 0.05, 1.0)]),
                    );
                }
                f.burst(at + 0.2, 0.8, Biquad::bandpass(fs, 900.0, 0.6), 0.12, 0.4)
                    .grains = 0.3;
            }
            // Poured: the metal hisses into the mould; the mould knocked.
            let p = 2.0;
            let h = f.burst(p, 1.4, Biquad::bandpass(fs, 1_600.0, 0.7), 0.12, 0.2);
            h.grains = 0.6;
            f.strike(
                p + 1.6,
                0.0008,
                0.5,
                modes(
                    fs,
                    rng.range(1_400.0, 1_900.0),
                    &[(1.0, 0.4, 1.0), (2.4, 0.25, 0.5)],
                ),
            );
            f.last(p + 2.4);
        }
        Work::Brew => {
            // The pestle round the mortar, three turns, knocking at the bottom.
            let mut at = 0.0;
            for _ in 0..3 {
                if !rec.take(&mut f, "mortar", at, 0.07, 0.6) {
                    let g = f.burst(at, 0.45, Biquad::bandpass(fs, 1_900.0, 1.0), 0.18, 0.3);
                    g.grains = 0.6;
                    g.wobble = 3.0;
                }
                f.strike(
                    at + 0.42,
                    0.002,
                    0.3,
                    modes(
                        fs,
                        rng.range(800.0, 1_000.0),
                        &[(1.0, 0.06, 1.0), (2.2, 0.04, 0.4)],
                    ),
                );
                at += rng.range(0.5, 0.62);
            }
            // Poured into the vial: the note rises as it fills.
            let p = at + 0.25;
            if !rec.take(&mut f, "pour", p, 0.06, 1.4) {
                let b = f.burst(p, 1.2, Biquad::bandpass(fs, 700.0, 3.0), 0.16, 0.1);
                b.glide = Some((650.0, 1_500.0, 3.0));
                b.grains = 0.3;
            }
            // Corked and set down.
            let c = p + 1.4;
            if !rec.take(&mut f, "cork", c, 0.08, 0.6) {
                f.squeal(
                    c,
                    6,
                    90.0,
                    0.08,
                    modes(fs, rng.range(1_900.0, 2_500.0), &[(1.0, 0.02, 1.0)]),
                );
                f.strike(
                    c + 0.08,
                    0.001,
                    0.35,
                    modes(fs, rng.range(380.0, 460.0), &[(1.0, 0.04, 1.0)]),
                );
            }
            f.strike(
                c + 0.5,
                0.0003,
                0.35,
                modes(
                    fs,
                    rng.range(2_800.0, 3_600.0),
                    &[(1.0, 0.3, 1.0), (2.3, 0.2, 0.4)],
                ),
            );
            f.last(c + 1.2);
        }
        Work::Cook => {
            if !rec.take(&mut f, "sizzle", 0.0, 0.06, 3.0) {
                let s = f.burst(0.0, 3.0, Biquad::bandpass(fs, 4_200.0, 0.8), 0.07, 0.05);
                s.grains = 0.9;
                f.burst(0.0, 3.0, Biquad::bandpass(fs, 1_200.0, 0.8), 0.04, 0.1)
                    .grains = 0.7;
            }
            // Crackle of the fat, the spoon, the lid.
            for _ in 0..rng.range(6.0, 12.0) as u32 {
                f.strike(
                    rng.range(0.1, 2.8),
                    0.0002,
                    rng.range(0.05, 0.15),
                    modes(fs, rng.range(2_500.0, 5_000.0), &[(1.0, 0.01, 1.0)]),
                );
            }
            for k in 0..3 {
                f.strike(
                    0.8 + k as f32 * 0.35,
                    0.002,
                    0.2,
                    modes(
                        fs,
                        rng.range(500.0, 700.0),
                        &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.3)],
                    ),
                );
            }
            f.strike(
                2.9,
                0.0006,
                0.5,
                modes(
                    fs,
                    rng.range(1_000.0, 1_300.0),
                    &[(1.0, 0.5, 1.0), (2.1, 0.3, 0.6), (3.5, 0.2, 0.3)],
                ),
            );
            f.last(3.8);
        }
        Work::Tan => {
            let mut at = 0.0;
            for _ in 0..4 {
                if !rec.take(&mut f, "scrape", at, 0.07, 0.6) {
                    let b = f.burst(at, 0.5, Biquad::bandpass(fs, 950.0, 1.2), 0.2, 0.3);
                    b.glide = Some((800.0, 1_200.0, 1.2));
                    b.grains = 0.4;
                }
                at += rng.range(0.55, 0.7);
            }
            // Stretched on the frame: the hide creaks, the lacing knocks.
            f.squeal(
                at,
                rng.range(20.0, 35.0) as u32,
                rng.range(30.0, 45.0),
                0.12,
                modes(
                    fs,
                    rng.range(220.0, 300.0),
                    &[(1.0, 0.06, 1.0), (2.5, 0.04, 0.4)],
                ),
            );
            f.strike(
                at + 0.8,
                0.003,
                0.3,
                modes(fs, rng.range(180.0, 240.0), &[(1.0, 0.08, 1.0)]),
            );
            f.last(at + 1.4);
        }
        Work::Leather => {
            let mut at = 0.0;
            for _ in 0..4 {
                // The awl through the leather, then the waxed thread drawn tight.
                f.strike(
                    at,
                    0.003,
                    0.8,
                    modes(
                        fs,
                        rng.range(260.0, 340.0),
                        &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.4)],
                    ),
                );
                f.burst(at, 0.04, Biquad::bandpass(fs, 1_800.0, 1.0), 0.3, 0.1);
                f.whoosh(at + 0.2, 0.3, 1_800.0, 3_200.0, 0.16);
                f.squeal(
                    at + 0.42,
                    8,
                    60.0,
                    0.12,
                    modes(fs, rng.range(500.0, 700.0), &[(1.0, 0.03, 1.0)]),
                );
                at += rng.range(0.6, 0.75);
            }
            f.last(at + 0.5);
        }
        Work::Herb => {
            for k in 0..2 {
                let at = k as f32 * rng.range(0.45, 0.6);
                if !rec.take(&mut f, "pick", at, 0.06, 0.6) {
                    f.burst(at, 0.25, Biquad::bandpass(fs, 2_200.0, 0.9), 0.14, 0.2)
                        .grains = 0.8;
                    f.strike(
                        at + 0.2,
                        0.0004,
                        0.25,
                        modes(fs, rng.range(1_200.0, 1_800.0), &[(1.0, 0.02, 1.0)]),
                    );
                }
                f.burst(at, 0.5, Biquad::bandpass(fs, 4_500.0, 0.9), 0.04, 0.3)
                    .grains = 0.5;
            }
            f.last(1.6);
        }
        Work::Skin => {
            let mut at = 0.0;
            for _ in 0..3 {
                if !rec.take(&mut f, "flesh", at, 0.07, 0.8) {
                    f.burst(at, 0.3, Biquad::bandpass(fs, 1_200.0, 1.0), 0.14, 0.2)
                        .grains = 0.3;
                    let w = f.burst(at + 0.05, 0.3, Biquad::bandpass(fs, 500.0, 2.0), 0.16, 0.3);
                    w.glide = Some((450.0, 750.0, 2.0));
                    w.grains = 0.2;
                }
                at += rng.range(0.45, 0.6);
            }
            // The hide pulled off.
            f.burst(at, 0.7, Biquad::lowpass(fs, 900.0, 0.7), 0.16, 0.5)
                .grains = 0.7;
            f.last(at + 1.0);
        }
        Work::Ore => {
            for k in 0..3 {
                let at = k as f32 * rng.range(0.6, 0.75);
                f.strike(
                    at,
                    0.0005,
                    0.7,
                    modes(
                        fs,
                        rng.range(650.0, 800.0),
                        &[(1.0, 0.06, 1.0), (2.6, 0.05, 0.6), (4.3, 0.03, 0.3)],
                    ),
                );
                f.burst(at, 0.05, Biquad::highpass(fs, 2_000.0, 0.7), 0.2, 0.05);
            }
            // The broken ore falling, pebbles after.
            for _ in 0..rng.range(6.0, 10.0) as u32 {
                f.strike(
                    rng.range(1.5, 2.4),
                    0.001,
                    rng.range(0.1, 0.3),
                    modes(fs, rng.range(900.0, 2_500.0), &[(1.0, 0.03, 1.0)]),
                );
            }
            f.last(2.8);
        }
        Work::Taste => {
            if !rec.take(&mut f, "sip", 0.0, 0.05, 1.6) {
                let s = f.burst(0.0, 0.35, Biquad::bandpass(fs, 1_500.0, 2.0), 0.14, 0.4);
                s.glide = Some((1_200.0, 2_400.0, 2.0));
                s.grains = 0.4;
                f.strike(
                    0.55,
                    0.004,
                    0.35,
                    modes(fs, rng.range(140.0, 190.0), &[(1.0, 0.06, 1.0)]),
                );
                f.burst(0.55, 0.1, Biquad::lowpass(fs, 320.0, 0.7), 0.2, 0.1);
            }
            f.burst(0.9, 0.45, Biquad::bandpass(fs, 900.0, 0.8), 0.05, 0.3);
            f.last(1.6);
        }
    }
    f
}

/// Craft, gather and taste story events near enough are heard once, where the actor is.
pub(crate) fn craft_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.crafting {
        stories.clear();
        return;
    }
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for s in stories.read() {
        let Some(work) = Work::of(&s.kind, &s.place, &s.item) else {
            continue;
        };
        let at = s
            .actor
            .and_then(|a| places.get(a).ok())
            .map(|t| t.translation())
            .unwrap_or(listener);
        if at.distance(listener) > 30.0 {
            continue;
        }
        let seed = audio.next_seed();
        let f = sound(work, fs, seed, &mut recordings, wait);
        let mut opts = PlayOptions::at(at).range(2.0, 30.0).reverb(0.25);
        if let Some(a) = s.actor
            && places.contains(a)
        {
            opts = opts.follow(a);
        }
        let id = audio.play_boxed(Box::new(f), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: format!("craft.{}", work.name()),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_made_says_how_it_sounds() {
        let c = |place: &str, item: &str| Work::of("craft", place, item);
        assert_eq!(c("", "arming_sword"), Some(Work::Blade));
        assert_eq!(c("", "cuirass"), Some(Work::Armour));
        assert_eq!(c("", "boiled_leather_cuirass"), Some(Work::Leather));
        assert_eq!(c("", "heavy_leather"), Some(Work::Tan));
        assert_eq!(c("", "leather_strip"), Some(Work::Leather));
        assert_eq!(c("", "steel_ingot"), Some(Work::Smelt));
        assert_eq!(c("", "fish_soup"), Some(Work::Cook));
        assert_eq!(c("", "deaths_door"), Some(Work::Brew));
        assert_eq!(c("anvil", "flanged_mace"), Some(Work::Armour));
        assert_eq!(c("kitchen", "clarity"), Some(Work::Cook));
        assert_eq!(Work::of("gather", "", "pelt"), Some(Work::Skin));
        assert_eq!(Work::of("gather", "", "woundwort"), Some(Work::Herb));
        assert_eq!(Work::of("gather", "", "iron_ore"), Some(Work::Ore));
        assert_eq!(Work::of("taste", "", "bread"), Some(Work::Taste));
        assert_eq!(Work::of("catch", "", "fish"), None);
    }

    #[test]
    fn every_work_is_a_few_seconds_and_not_clipping() {
        let fs = 48_000.0;
        let mut rec = Recordings::with_root("/nonexistent");
        for w in [
            Work::Blade,
            Work::Armour,
            Work::Smelt,
            Work::Brew,
            Work::Cook,
            Work::Tan,
            Work::Leather,
            Work::Herb,
            Work::Skin,
            Work::Ore,
            Work::Taste,
        ] {
            let mut f = sound(w, fs, 7, &mut rec, false);
            let mut out = vec![0.0; (8.0 * fs) as usize];
            let n = crate::Sound::fill(&mut f, &mut out);
            let secs = n as f32 / fs;
            assert!((1.0..6.0).contains(&secs), "{w:?} lasts {secs}");
            let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((0.03..1.0).contains(&peak), "{w:?} peaks {peak}");
        }
    }
}
