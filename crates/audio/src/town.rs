//! A town heard from a strategy camera, after Anno's soundscape: zoomed in to the streets you
//! hear each workshop at its trade, the harbour, the market and the houses; zoomed out the
//! detail falls away under the town's murmur, then the wind and the sea from on high.
//!
//! * [`OverheadListener`] on a strategy camera puts the ears on the line from the ground it
//!   looks at back up to the camera, [`OverheadListener::ears`] of the way (so zooming out
//!   lifts the ears and the streets fade by distance, as they would).
//! * Every [`engine_world::Building`] is heard by its trade ([`Trade::of`], from its use and
//!   its name): axes in the woodcutter's, the saw's strokes, the smith's anvil, the windmill's
//!   sails and creaking cap, the bakery's oven, the brewery's vats and barrels, gulls over
//!   the fishery, sheep, scythes in the fields, looms clacking, picks in the pit, the kiln
//!   and the glass furnace roaring, ropes and water at the harbour, hammers and saws in the
//!   shipyard, a market's and a tavern's crowd, the chapel's bell, dogs and doors among the
//!   houses. A workshop works in runs and rests between, each to its own rhythm.
//! * The town's bustle (a recorded medieval street crowd, [`crate::crowd`]) surrounds the
//!   ground in view, as busy as the houses there; from higher up an air layer carries the
//!   wind at height, the sea's wash by how much of the view is water, and a distant town's hum.
//!
//! The nearest [`MAX_BUSY`] buildings in reach are heard working; [`MAX_LOOPS`] of those keep
//! a sound going (an oven, the harbour's water).

use std::collections::{HashMap, HashSet};

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{AnimalCall, Building, BuildingUse, Env};

use crate::ambience::FireSound;
use crate::bells::{Bell, BellSound, RingBell, Ringing};
use crate::crowd::Crowd;
use crate::dsp::{Biquad, Noise, OnePole};
use crate::foley::{Foley, modes};
use crate::moorings::MooringSound;
use crate::recordings::Recordings;
use crate::work::{Blow, PotSound, WorkSound, WorkVoice};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Buildings heard at work at once, the nearest.
pub const MAX_BUSY: usize = 14;
/// Buildings keeping a sound going at once, the nearest.
pub const MAX_LOOPS: usize = 6;
/// The town around the ground in view, for its bustle, m.
const BUSTLE_M: f64 = 140.0;
/// The recorded street crowd the bustle loops.
const BUSTLE_BED: &str = "fetched/audio/ambience/crowd/ogsoundfx_medieval_city_423119.ogg";

/// Makes a trade's steady loop from its gain and a seed.
type MakeBed = fn(f32, u64) -> Box<dyn Sound>;

/// Ears for a strategy camera: put it on the camera and keep `focus` on the ground point the
/// view looks at (world meters). The ears sit `ears` of the way from the focus back up to the
/// camera, so the closer the view, the closer the streets.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct OverheadListener {
    pub focus: DVec3,
    /// 0 at the focus .. 1 at the camera.
    pub ears: f32,
}

impl Default for OverheadListener {
    fn default() -> Self {
        Self {
            focus: DVec3::ZERO,
            ears: 0.3,
        }
    }
}

impl OverheadListener {
    /// Where the ears are for a camera at `camera`.
    pub fn ears_at(&self, camera: DVec3) -> DVec3 {
        self.focus + (camera - self.focus) * self.ears.clamp(0.0, 1.0) as f64
    }
}

/// What a building is heard doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trade {
    /// Axes on trunks.
    Woodcutter,
    /// Saw strokes through logs.
    Sawmill,
    /// Hammer on the anvil.
    Smith,
    /// Small taps and ticks: a clockmaker, a lamp maker, a goldsmith.
    Fine,
    /// A windmill: sails sweeping, the cap creaking, the stones grinding.
    Mill,
    /// An oven roaring, trays and dough.
    Bakery,
    /// Vats bubbling, barrels knocked and rolled.
    Brewery,
    /// Gulls, nets, water.
    Fishery,
    Sheep,
    /// Scythes swishing through a crop.
    Field,
    /// A loom: the shuttle thrown, the beater thudding.
    Weaver,
    /// Picks and shovels in a pit or a mine.
    Quarry,
    /// A kiln roaring, bricks clinking.
    Kiln,
    /// A glass furnace, glass clinking.
    Glass,
    /// Water against the quay, ropes, gulls, a ship's bell.
    Harbour,
    /// Mallets on timber, saws and adzes.
    Shipyard,
    /// A crowd and coins.
    Market,
    /// A crowd inside.
    Tavern,
    /// A bell.
    Chapel,
    /// Doors, dogs, kindling split.
    House,
    /// Ropes and canvas in the wind.
    Mast,
    /// Heard only in the town's bustle.
    Quiet,
}

impl Trade {
    /// The trade of a building, by its name's words, else by its use.
    pub fn of(b: &Building) -> Trade {
        let n = format!("{} {}", b.name, b.place).to_ascii_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
        if has(&["sawmill", "saw mill", "lumber mill"]) {
            Trade::Sawmill
        } else if has(&["woodcutter", "lumberjack", "forester", "logging"]) {
            Trade::Woodcutter
        } else if has(&["goldsmith", "clock", "lamp", "jewel", "watch maker"]) {
            Trade::Fine
        } else if has(&[
            "smith", "iron", "forge", "foundry", "armour", "armor", "weapon",
        ]) {
            Trade::Smith
        } else if has(&["shipyard", "dockyard", "slipway"]) {
            Trade::Shipyard
        } else if has(&[
            "harbour",
            "harbor",
            "port",
            "quay",
            "wharf",
            "dock",
            "trading union",
        ]) {
            Trade::Harbour
        } else if has(&["fish", "saltery", "salt works", "saltworks", "whal"]) {
            Trade::Fishery
        } else if has(&["mill", "grind"]) {
            Trade::Mill
        } else if has(&[
            "bake",
            "bakery",
            "confection",
            "chocolat",
            "roast",
            "pastry",
        ]) {
            Trade::Bakery
        } else if has(&[
            "brew",
            "distill",
            "oil works",
            "oilworks",
            "winery",
            "press",
        ]) {
            Trade::Brewery
        } else if has(&["sheep", "goat", "cattle", "pig", "dairy"]) {
            Trade::Sheep
        } else if has(&[
            "weav",
            "couturier",
            "tailor",
            "furrier",
            "loom",
            "spinner",
            "silk mill",
        ]) {
            Trade::Weaver
        } else if has(&["brick", "kiln", "potter", "charcoal"]) {
            Trade::Kiln
        } else if has(&["glass"]) {
            Trade::Glass
        } else if has(&["clay pit", "claypit", "mine", "quarry", "pit"]) {
            Trade::Quarry
        } else if has(&[
            "farm",
            "grove",
            "plantation",
            "field",
            "orchard",
            "vineyard",
            "garden",
        ]) {
            Trade::Field
        } else if has(&["market", "bazaar", "fair"]) {
            Trade::Market
        } else if has(&["tavern", "inn", "pub", "alehouse", "theatre", "theater"]) {
            Trade::Tavern
        } else if has(&["chapel", "church", "shrine", "temple", "cathedral"]) {
            Trade::Chapel
        } else if has(&["mast", "airship"]) {
            Trade::Mast
        } else {
            match &b.use_ {
                BuildingUse::Home => Trade::House,
                BuildingUse::Tavern => Trade::Tavern,
                BuildingUse::Shrine => Trade::Chapel,
                BuildingUse::Farm => Trade::Field,
                BuildingUse::Yard | BuildingUse::Shop => Trade::Market,
                BuildingUse::Workshop => Trade::Smith,
                _ => Trade::Quiet,
            }
        }
    }

    /// How far its work is heard, m.
    pub fn reach_m(self) -> f32 {
        match self {
            Trade::Smith | Trade::Shipyard => 80.0,
            Trade::Woodcutter | Trade::Quarry | Trade::Harbour | Trade::Mill => 60.0,
            Trade::Sawmill | Trade::Kiln | Trade::Glass | Trade::Sheep | Trade::Fishery => 50.0,
            Trade::Weaver | Trade::Brewery | Trade::Bakery | Trade::Mast => 40.0,
            Trade::Field => 45.0,
            Trade::House | Trade::Fine => 30.0,
            // Their crowds and bells are heard by their own modules.
            Trade::Market | Trade::Tavern | Trade::Chapel | Trade::Quiet => 0.0,
        }
    }

    /// The sound it keeps going while near.
    fn bed(self) -> Option<MakeBed> {
        match self {
            Trade::Bakery => Some(|fs, seed| fire(fs, seed, 0.8, 0.5)),
            Trade::Kiln => Some(|fs, seed| fire(fs, seed, 3.0, 0.7)),
            Trade::Glass => Some(|fs, seed| fire(fs, seed, 2.0, 0.7)),
            Trade::Brewery => {
                Some(|fs, seed| Box::new(PotSound::new(fs, &WorkVoice::of(seed), seed)))
            }
            Trade::Harbour | Trade::Fishery => Some(|fs, seed| {
                Box::new(Scaled(Box::new(MooringSound::new(fs, 0.5, 0.0, seed)), 2.5))
            }),
            Trade::Mill => Some(|fs, seed| Box::new(Grind::new(fs, seed))),
            _ => None,
        }
    }
}

fn fire(fs: f32, seed: u64, size: f32, gain: f32) -> Box<dyn Sound> {
    let mut f = FireSound::new(fs, seed);
    f.set_param("size", size);
    Box::new(Scaled(Box::new(f), gain))
}

/// A sound at a fixed gain.
struct Scaled(Box<dyn Sound>, f32);

impl Sound for Scaled {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.0.fill(out);
        for o in &mut out[..n] {
            *o *= self.1;
        }
        n
    }
}

/// A windmill's stones grinding and its gearing rumbling. Mono, endless.
pub struct Grind {
    rng: Noise,
    low: OnePole,
    grit: Biquad,
    t: f32,
    fs: f32,
}

impl Grind {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            rng: Noise::new(seed ^ 0x6A1_4D00),
            low: OnePole::new(fs, 70.0),
            grit: Biquad::bandpass(fs, 1_400.0, 0.7),
            t: 0.0,
            fs,
        }
    }
}

impl Sound for Grind {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for o in out.iter_mut() {
            self.t += 1.0 / self.fs;
            // The stones turn about once a second; the gearing knocks with it.
            let turn = 0.75 + 0.25 * (std::f32::consts::TAU * 0.9 * self.t).sin();
            let n = self.rng.white();
            *o = self.low.process(n) * 0.9 * turn + self.grit.process(n) * 0.015 * turn;
        }
        out.len()
    }
}

/// One moment of a trade's work (a blow, a stroke, a call), and when the next comes.
struct Work {
    sound: Option<Box<dyn Sound>>,
    /// An animal's call instead (sheep, dogs, gulls): species, call.
    call: Option<(&'static str, &'static str)>,
    /// A bell instead.
    bell: Option<Ringing>,
}

impl Work {
    fn sound(s: impl Sound + 'static) -> Self {
        Self {
            sound: Some(Box::new(s)),
            call: None,
            bell: None,
        }
    }
    fn call(species: &'static str, call: &'static str) -> Self {
        Self {
            sound: None,
            call: Some((species, call)),
            bell: None,
        }
    }
}

/// A building's rhythm: the gap to its next moment, s, and how long a run lasts before a rest.
struct Rhythm {
    /// Seconds between moments in a run.
    beat: f32,
    /// Moments in a run (min, max).
    run: (u32, u32),
    /// Rest between runs, s (min, max).
    rest: (f32, f32),
}

impl Trade {
    fn rhythm(self) -> Rhythm {
        let r = |beat, run, rest| Rhythm { beat, run, rest };
        match self {
            Trade::Woodcutter => r(1.5, (5, 10), (5.0, 12.0)),
            Trade::Sawmill => r(0.62, (10, 24), (3.0, 7.0)),
            Trade::Smith => r(1.0, (4, 9), (3.0, 7.0)),
            Trade::Fine => r(0.6, (3, 8), (2.0, 6.0)),
            Trade::Mill => r(1.6, (1000, 1000), (0.0, 0.0)),
            Trade::Bakery => r(4.0, (1, 3), (4.0, 10.0)),
            Trade::Brewery => r(6.0, (1, 2), (5.0, 14.0)),
            Trade::Fishery => r(2.5, (1, 4), (5.0, 15.0)),
            Trade::Sheep => r(2.0, (1, 3), (4.0, 12.0)),
            Trade::Field => r(1.4, (6, 14), (4.0, 10.0)),
            Trade::Weaver => r(1.3, (10, 22), (3.0, 8.0)),
            Trade::Quarry => r(1.2, (5, 12), (3.0, 8.0)),
            Trade::Kiln => r(2.5, (1, 4), (3.0, 9.0)),
            Trade::Glass => r(1.8, (1, 4), (3.0, 8.0)),
            Trade::Harbour => r(3.0, (1, 3), (4.0, 12.0)),
            Trade::Shipyard => r(0.7, (6, 16), (2.0, 6.0)),
            Trade::House => r(1.0, (1, 1), (25.0, 70.0)),
            Trade::Mast => r(3.0, (1, 2), (4.0, 10.0)),
            Trade::Chapel => r(1.0, (1, 1), (150.0, 260.0)),
            Trade::Market | Trade::Tavern | Trade::Quiet => r(1.0, (1, 1), (1e9, 1e9)),
        }
    }

    /// The next moment of work, `k` into its run (0 first).
    fn work(
        self,
        fs: f32,
        rng: &mut Noise,
        voice: &WorkVoice,
        k: u32,
        recordings: &mut Recordings,
        wait: bool,
    ) -> Option<Work> {
        let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64));
        match self {
            Trade::Woodcutter => {
                // The axe biting: a knock in the trunk, the bite, chips.
                let hz = (voice.board_hz * 0.25).clamp(140.0, 260.0);
                f.strike(
                    0.0,
                    0.0015,
                    0.7,
                    modes(
                        fs,
                        hz,
                        &[(1.0, 0.07, 1.0), (2.6, 0.05, 0.5), (5.1, 0.03, 0.3)],
                    ),
                );
                f.burst(0.0, 0.025, Biquad::lowpass(fs, 2_500.0, 0.7), 0.5, 0.05);
                let c = f.burst(0.01, 0.15, Biquad::bandpass(fs, 3_000.0, 0.7), 0.06, 0.05);
                c.grains = 0.3;
                f.last(0.4);
            }
            Trade::Sawmill => {
                // One stroke of a pit saw, push and pull a little apart in pitch.
                let up = k.is_multiple_of(2);
                let hz = if up { 2_300.0 } else { 1_900.0 } * rng.range(0.95, 1.05);
                let s = f.burst(0.0, 0.55, Biquad::bandpass(fs, hz, 1.6), 0.13, 0.35);
                s.grains = 0.04;
                s.wobble = 22.0;
                if rng.chance(0.06) {
                    // A plank thrown on the stack.
                    f.strike(
                        0.6,
                        0.003,
                        0.5,
                        modes(fs, 240.0, &[(1.0, 0.12, 1.0), (2.7, 0.08, 0.5)]),
                    );
                }
                f.last(1.0);
            }
            Trade::Smith => {
                let blow = WorkSound::new(fs, Blow::Hammer, voice, rng.next_u32() as u64)
                    .recorded(voice, recordings, wait);
                return Some(Work::sound(blow));
            }
            Trade::Fine => {
                let hz = rng.range(2_400.0, 4_200.0);
                f.strike(
                    0.0,
                    0.0003,
                    0.12,
                    modes(fs, hz, &[(1.0, 0.25, 1.0), (2.76, 0.12, 0.4)]),
                );
                f.last(0.4);
            }
            Trade::Mill => {
                // A sail sweeping past; every fourth, the cap and shaft creak round.
                f.whoosh(0.0, 1.2, 180.0, 520.0, 0.2);
                if k.is_multiple_of(4) {
                    f.squeal(
                        0.3,
                        rng.range(20.0, 40.0) as u32,
                        rng.range(18.0, 30.0),
                        0.05,
                        modes(
                            fs,
                            rng.range(260.0, 380.0),
                            &[(1.0, 0.08, 1.0), (2.4, 0.06, 0.5)],
                        ),
                    );
                }
                f.last(1.4);
            }
            Trade::Bakery => {
                // The peel on the oven's floor, a tray set down, dough slapped.
                match rng.next_u32() % 3 {
                    0 => f.strike(
                        0.0,
                        0.002,
                        0.35,
                        modes(
                            fs,
                            voice.board_hz * 0.6,
                            &[(1.0, 0.06, 1.0), (2.3, 0.04, 0.4)],
                        ),
                    ),
                    1 => f.strike(
                        0.0,
                        0.001,
                        0.2,
                        modes(
                            fs,
                            rng.range(700.0, 1_100.0),
                            &[(1.0, 0.5, 1.0), (2.9, 0.3, 0.5)],
                        ),
                    ),
                    _ => {
                        f.burst(0.0, 0.05, Biquad::lowpass(fs, 500.0, 0.7), 0.5, 0.1);
                    }
                }
                f.last(0.8);
            }
            Trade::Brewery => {
                // A barrel knocked, then rolled off over the yard.
                let hz = rng.range(110.0, 150.0);
                f.strike(
                    0.0,
                    0.004,
                    0.6,
                    modes(
                        fs,
                        hz,
                        &[(1.0, 0.25, 1.0), (2.2, 0.15, 0.5), (3.9, 0.08, 0.3)],
                    ),
                );
                let r = f.burst(0.2, 1.4, Biquad::lowpass(fs, 400.0, 0.7), 0.25, 0.3);
                r.wobble = 6.0;
                r.grains = 0.05;
                f.last(1.8);
            }
            Trade::Fishery => {
                if rng.chance(0.6) {
                    return Some(Work::call("gull", "kek"));
                }
                // A net or a crate slapped down wet.
                let s = f.burst(0.0, 0.15, Biquad::bandpass(fs, 900.0, 0.7), 0.4, 0.1);
                s.grains = 0.15;
                f.last(0.4);
            }
            Trade::Sheep => return Some(Work::call("sheep", "bleat")),
            Trade::Field => {
                // A scythe through the crop.
                f.whoosh(0.0, 0.4, 3_000.0, 1_400.0, 0.12);
                let c = f.burst(0.15, 0.2, Biquad::bandpass(fs, 4_000.0, 0.7), 0.05, 0.1);
                c.grains = 0.4;
                f.last(0.6);
            }
            Trade::Weaver => {
                // The shuttle thrown across, the beater thudding the weft home.
                let s = f.burst(0.0, 0.08, Biquad::bandpass(fs, 2_400.0, 1.0), 0.15, 0.2);
                s.glide = Some((2_400.0, 3_200.0, 1.0));
                f.strike(
                    0.08,
                    0.0008,
                    0.15,
                    modes(fs, 1_300.0, &[(1.0, 0.04, 1.0), (2.2, 0.03, 0.5)]),
                );
                f.strike(
                    0.42,
                    0.003,
                    0.45,
                    modes(
                        fs,
                        210.0,
                        &[(1.0, 0.09, 1.0), (2.5, 0.06, 0.5), (4.4, 0.03, 0.3)],
                    ),
                );
                f.last(0.7);
            }
            Trade::Quarry => {
                if rng.chance(0.25) {
                    // A shovel scraped and thrown.
                    let s = f.burst(0.0, 0.5, Biquad::bandpass(fs, 1_500.0, 0.6), 0.15, 0.2);
                    s.grains = 0.3;
                } else {
                    // A pick into rock.
                    let hz = rng.range(900.0, 1_600.0);
                    f.strike(
                        0.0,
                        0.0006,
                        0.45,
                        modes(
                            fs,
                            hz,
                            &[(1.0, 0.04, 1.0), (1.8, 0.03, 0.6), (3.1, 0.02, 0.3)],
                        ),
                    );
                    let c = f.burst(0.0, 0.2, Biquad::lowpass(fs, 1_800.0, 0.7), 0.25, 0.05);
                    c.grains = 0.25;
                }
                f.last(0.7);
            }
            Trade::Kiln | Trade::Glass => {
                // Bricks set on a stack, or glass knocked on glass.
                let (lo, hi, t60) = if self == Trade::Kiln {
                    (1_500.0, 2_600.0, 0.08)
                } else {
                    (3_000.0, 5_500.0, 0.6)
                };
                for i in 0..rng.range(1.0, 3.5) as u32 {
                    f.strike(
                        i as f32 * rng.range(0.12, 0.25),
                        0.0004,
                        0.15,
                        modes(
                            fs,
                            rng.range(lo, hi),
                            &[(1.0, t60, 1.0), (2.4, t60 * 0.6, 0.4)],
                        ),
                    );
                }
                f.last(1.0);
            }
            Trade::Harbour => match rng.next_u32() % 4 {
                0 | 1 => return Some(Work::call("gull", "kek")),
                2 => {
                    return Some(Work {
                        sound: None,
                        call: None,
                        bell: Some(Ringing::Once),
                    });
                }
                _ => {
                    // A hawser creaking taut on a bollard.
                    f.squeal(
                        0.0,
                        rng.range(15.0, 35.0) as u32,
                        rng.range(30.0, 60.0),
                        0.04,
                        modes(
                            fs,
                            rng.range(400.0, 700.0),
                            &[(1.0, 0.05, 1.0), (2.1, 0.04, 0.5)],
                        ),
                    );
                    f.last(1.2);
                }
            },
            Trade::Shipyard => {
                if k % 7 == 6 {
                    let s = f.burst(0.0, 0.5, Biquad::bandpass(fs, 2_000.0, 1.6), 0.25, 0.35);
                    s.wobble = 20.0;
                    s.grains = 0.04;
                } else {
                    // A mallet on a treenail, a knock through the hull timbers.
                    let hz = rng.range(320.0, 520.0);
                    f.strike(
                        0.0,
                        0.002,
                        0.55,
                        modes(
                            fs,
                            hz,
                            &[(1.0, 0.1, 1.0), (2.3, 0.07, 0.5), (4.2, 0.04, 0.3)],
                        ),
                    );
                    f.strike(0.0, 0.004, 0.25, modes(fs, 95.0, &[(1.0, 0.25, 1.0)]));
                }
                f.last(0.8);
            }
            Trade::House => match rng.next_u32() % 4 {
                0 => return Some(Work::call("dog", "bark")),
                1 => {
                    // A door shut.
                    f.strike(
                        0.0,
                        0.006,
                        0.5,
                        modes(
                            fs,
                            rng.range(90.0, 140.0),
                            &[(1.0, 0.15, 1.0), (2.4, 0.08, 0.4)],
                        ),
                    );
                    f.burst(0.0, 0.03, Biquad::lowpass(fs, 1_500.0, 0.7), 0.3, 0.05);
                    f.last(0.6);
                }
                2 => {
                    // Kindling split on the block, two or three blows.
                    for i in 0..rng.range(2.0, 4.0) as u32 {
                        let at = i as f32 * rng.range(0.7, 1.1);
                        f.strike(
                            at,
                            0.0012,
                            0.35,
                            modes(
                                fs,
                                rng.range(300.0, 450.0),
                                &[(1.0, 0.05, 1.0), (2.7, 0.03, 0.4)],
                            ),
                        );
                    }
                    f.last(3.5);
                }
                _ => {
                    // A bucket set down, its handle rattling.
                    f.strike(
                        0.0,
                        0.002,
                        0.2,
                        modes(
                            fs,
                            rng.range(500.0, 800.0),
                            &[(1.0, 0.3, 1.0), (2.6, 0.2, 0.4)],
                        ),
                    );
                    f.last(0.6);
                }
            },
            Trade::Mast => {
                // Canvas filling and the stays creaking.
                let c = f.burst(0.0, 0.5, Biquad::bandpass(fs, 600.0, 0.7), 0.25, 0.1);
                c.wobble = 9.0;
                f.squeal(0.2, 20, 35.0, 0.03, modes(fs, 520.0, &[(1.0, 0.05, 1.0)]));
                f.last(1.0);
            }
            Trade::Chapel => {
                return Some(Work {
                    sound: None,
                    call: None,
                    bell: Some(Ringing::Toll(3)),
                });
            }
            Trade::Market | Trade::Tavern | Trade::Quiet => return None,
        }
        Some(Work::sound(f))
    }
}

/// A building heard: where, its voice, its rhythm's place.
struct Place {
    trade: Trade,
    at: DVec3,
    voice: WorkVoice,
    rng: Noise,
    next: f64,
    /// Moments left in this run, and how far into it.
    left: u32,
    k: u32,
    bed: Option<VoiceId>,
}

/// The air from on high: the wind at height, the sea's wash below, a town's distant hum.
/// Mono, unpositioned, endless. Params `"wind"`, `"sea"` and `"town"` (levels, 0..1).
pub struct HighAir {
    fs: f32,
    rng: Noise,
    wind: [f32; 3],
    target: [f32; 3],
    gust: OnePole,
    wind_band: Biquad,
    sea: OnePole,
    sea_hi: Biquad,
    hum: OnePole,
    t: f32,
}

impl HighAir {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed ^ 0x41_6A1E),
            wind: [0.0; 3],
            target: [0.0; 3],
            gust: OnePole::new(fs, 0.3),
            wind_band: Biquad::bandpass(fs, 380.0, 0.6),
            sea: OnePole::new(fs, 500.0),
            sea_hi: Biquad::bandpass(fs, 1_200.0, 0.5),
            hum: OnePole::new(fs, 250.0),
            t: 0.0,
        }
    }
}

impl Sound for HighAir {
    fn set_param(&mut self, name: &str, value: f32) {
        let i = match name {
            "wind" => 0,
            "sea" => 1,
            "town" => 2,
            _ => return,
        };
        self.target[i] = value.clamp(0.0, 1.0);
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let k = 1.0 / (0.5 * self.fs);
        for o in out.iter_mut() {
            self.t += 1.0 / self.fs;
            for i in 0..3 {
                self.wind[i] += (self.target[i] - self.wind[i]) * k;
            }
            let n = self.rng.white();
            // Gusts: a slow random swell of the wind.
            let g = 0.6 + 2.5 * self.gust.process(self.rng.white()).abs();
            let wind = self.wind_band.process(n) * 0.12 * g * self.wind[0];
            // Surf breaking all along the shores below: a slow swell of wash.
            let swell = 0.6 + 0.4 * (std::f32::consts::TAU * 0.11 * self.t).sin();
            let sea =
                (self.sea.process(n) * 1.2 + self.sea_hi.process(n) * 0.03) * swell * self.wind[1];
            // A town far below: murmur with no words in it.
            let hum = self.hum.process(self.rng.white())
                * 0.8
                * self.wind[2]
                * (0.8 + 0.2 * (std::f32::consts::TAU * 0.37 * self.t).sin());
            *o = (wind + sea + hum) * 0.4;
        }
        out.len()
    }
}

/// The town's bustle entity (a [`Crowd`] the town moves with the view).
#[derive(Component)]
pub(crate) struct TownBustle;

#[derive(Default)]
pub(crate) struct TownState {
    places: HashMap<Entity, Place>,
    crowded: HashSet<Entity>,
    bustle: Option<Entity>,
    air: Option<VoiceId>,
}

/// How the town is heard from where the ears are: the ground in view and the ears' height
/// over it.
pub fn view(
    listener: DVec3,
    overhead: Option<&OverheadListener>,
    ground: Option<f64>,
) -> (DVec3, f64) {
    match overhead {
        Some(o) => (o.focus, listener.distance(o.focus)),
        None => {
            let g = ground.unwrap_or(listener.y - 1.7);
            (
                DVec3::new(listener.x, g, listener.z),
                (listener.y - g).max(0.0),
            )
        }
    }
}

/// The air layer's levels at `height` m over the ground in view, `sea` of it water and
/// `buildings` within sight below.
pub fn high_air(height: f64, sea: f32, buildings: usize) -> (f32, f32, f32) {
    let h = height as f32;
    let rise = |a: f32, b: f32| ((h.max(1.0).ln() - a.ln()) / (b.ln() - a.ln())).clamp(0.0, 1.0);
    let wind = 0.15 + 0.6 * rise(60.0, 3_000.0);
    // The sea's wash grows as more shore comes into view, then fades into the height.
    let sea = sea * rise(25.0, 250.0) * (1.0 - rise(4_000.0, 40_000.0));
    let town =
        (buildings as f32 / 120.0).min(1.0) * rise(80.0, 300.0) * (1.0 - rise(1_500.0, 6_000.0));
    (wind, sea, town)
}

/// Every building in reach heard at its trade, the bustle round the ground in view, the air
/// from on high.
#[allow(clippy::too_many_arguments)]
pub(crate) fn town_sounds(
    mut commands: Commands,
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    buildings: Query<(Entity, &Building, &GlobalTransform)>,
    overhead: Query<&OverheadListener>,
    mut bustle: Query<(&mut Crowd, &mut Transform), With<TownBustle>>,
    mut calls: MessageWriter<AnimalCall>,
    mut rings: MessageWriter<RingBell>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<TownState>,
) {
    let enabled = audio.is_running() && settings.town;
    if !enabled || buildings.is_empty() {
        for p in state.places.values_mut() {
            if let Some(id) = p.bed.take() {
                audio.stop(id, 0.5);
            }
        }
        state.places.clear();
        if let Some(id) = state.air.take() {
            audio.stop(id, 1.0);
        }
        if let Some(e) = state.bustle.take() {
            commands.entity(e).despawn();
        }
        return;
    }
    let listener = audio.listener_position();
    let ears_entity = audio.listener_entity;
    let over = ears_entity.and_then(|e| overhead.get(e).ok());
    let (ground, height) = view(listener, over, env.ground(listener).map(|g| g.height));
    let now = time.elapsed_secs_f64();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();

    // Who is near: places kept for buildings within reach of the ground in view.
    let mut near: Vec<(Entity, f64)> = Vec::new();
    let mut houses = 0usize;
    let mut below = 0usize;
    let sight = (height * 1.5).max(BUSTLE_M);
    for (e, b, t) in &buildings {
        let at = t.translation();
        let g = at.distance(ground);
        if g < sight {
            below += 1;
        }
        let trade = state
            .places
            .get(&e)
            .map_or_else(|| Trade::of(b), |p| p.trade);
        if g < BUSTLE_M && matches!(trade, Trade::House | Trade::Market | Trade::Tavern) {
            houses += 1;
        }
        // A market's and a tavern's crowd is the crowd module's.
        if matches!(trade, Trade::Market | Trade::Tavern) && state.crowded.insert(e) {
            let crowd = if trade == Trade::Market {
                Crowd {
                    people: 16,
                    half_extents: Vec3::new(10.0, 2.0, 10.0),
                    bed: BUSTLE_BED.into(),
                    gain_db: -2.0,
                    ..Default::default()
                }
            } else {
                Crowd {
                    people: 18,
                    half_extents: Vec3::new(5.0, 2.0, 5.0),
                    gain_db: -2.0,
                    ..Default::default()
                }
            };
            commands.entity(e).insert(crowd);
        }
        let d = at.distance(listener);
        let reach = trade.reach_m() as f64;
        if trade == Trade::Chapel && d < 400.0 || d < reach {
            let p = state.places.entry(e).or_insert_with(|| {
                let seed = e.to_bits() ^ 0x70_3A11;
                let mut rng = Noise::new(seed);
                // Heard at work as soon as it comes into reach, mid-run.
                let first = rng.range(0.0, (trade.rhythm().beat * 1.5).min(2.0));
                Place {
                    trade,
                    at,
                    voice: WorkVoice::of(seed),
                    rng,
                    next: now + first as f64,
                    left: 0,
                    k: 0,
                    bed: None,
                }
            });
            p.at = at;
            near.push((e, d));
        }
    }
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    let busy: Vec<Entity> = near.iter().take(MAX_BUSY).map(|n| n.0).collect();
    let beds: Vec<Entity> = near
        .iter()
        .filter(|n| state.places[&n.0].trade.bed().is_some())
        .take(MAX_LOOPS)
        .map(|n| n.0)
        .collect();
    state.places.retain(|e, p| {
        let keep = busy.contains(e) || p.trade == Trade::Chapel && near.iter().any(|n| n.0 == *e);
        if (!keep || !beds.contains(e))
            && let Some(id) = p.bed.take()
        {
            audio.stop(id, 0.8);
        }
        keep
    });
    state.crowded.retain(|e| buildings.contains(*e));

    for e in &busy {
        let Some(p) = state.places.get_mut(e) else {
            continue;
        };
        if beds.contains(e)
            && p.bed.is_none_or(|id| !audio.is_playing(id))
            && let Some(make) = p.trade.bed()
        {
            let reach = p.trade.reach_m();
            let seed = audio.next_seed();
            let id = audio.play_boxed(
                make(fs, seed),
                PlayOptions::at(p.at)
                    .range(4.0, reach)
                    .reverb(0.2)
                    .fade_in(1.0),
            );
            p.bed = (!id.is_none()).then_some(id);
        }
        if now < p.next {
            continue;
        }
        let rhythm = p.trade.rhythm();
        if p.left == 0 {
            p.left = (p.rng.range(rhythm.run.0 as f32, rhythm.run.1 as f32 + 1.0) as u32).max(1);
            p.k = 0;
        }
        let work = p
            .trade
            .work(fs, &mut p.rng, &p.voice, p.k, &mut recordings, wait);
        p.k += 1;
        p.left -= 1;
        let gap = if p.left == 0 {
            p.rng.range(rhythm.rest.0, rhythm.rest.1)
        } else {
            rhythm.beat * p.rng.range(0.9, 1.12)
        };
        p.next = now + gap as f64;
        let Some(work) = work else { continue };
        let reach = p.trade.reach_m();
        if let Some(s) = work.sound {
            let near_m = match p.trade {
                Trade::Smith | Trade::Shipyard => 4.0,
                _ => 2.5,
            };
            let id = audio.play_boxed(s, PlayOptions::at(p.at).range(near_m, reach).reverb(0.3));
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(p.at),
                    name: format!("town.{:?}", p.trade).to_ascii_lowercase(),
                    loudness: 0.4,
                });
            }
        }
        if let Some((species, call)) = work.call {
            calls.write(AnimalCall {
                entity: *e,
                position: p.at + DVec3::new(0.0, 3.0, 0.0),
                species: species.into(),
                call: call.into(),
                urgency: 0.1,
            });
        }
        if let Some(ringing) = work.bell {
            let kind = if p.trade == Trade::Chapel {
                Bell::CHAPEL
            } else {
                Bell::SHIP
            };
            rings.write(RingBell {
                bell: None,
                position: p.at + DVec3::new(0.0, 8.0, 0.0),
                kind: Some(kind),
                ringing,
            });
        }
    }

    // The bustle round the ground in view, as busy as the houses there.
    let people = (houses as f32 * 1.2).min(45.0) as u32;
    match state.bustle {
        Some(b) => {
            if let Ok((mut c, mut t)) = bustle.get_mut(b) {
                c.people = people;
                t.translation = ground + DVec3::new(0.0, 2.0, 0.0);
            }
        }
        None => {
            let e = commands
                .spawn((
                    TownBustle,
                    Crowd {
                        people,
                        half_extents: Vec3::new(BUSTLE_M as f32 * 0.5, 4.0, BUSTLE_M as f32 * 0.5),
                        bed: BUSTLE_BED.into(),
                        gain_db: 1.0,
                        ..Default::default()
                    },
                    Transform::from_translation(ground + DVec3::new(0.0, 2.0, 0.0)),
                ))
                .id();
            state.bustle = Some(e);
        }
    }

    // The air from on high: how much of the view below is sea.
    let up = env.up(ground).as_dvec3();
    let side = up.cross(DVec3::X).try_normalize().unwrap_or(DVec3::Z);
    let fwd = up.cross(side);
    let r = height.max(30.0);
    let mut wet = 0;
    let probes = 9;
    for i in 0..probes {
        let p = if i == 0 {
            ground
        } else {
            let a = i as f64 / (probes - 1) as f64 * std::f64::consts::TAU;
            ground + (side * a.cos() + fwd * a.sin()) * r
        };
        let water = env.water(p + up * 50.0);
        let land = env.ground(p + up * 50.0).map(|g| g.height);
        if water.is_some_and(|w| land.is_none_or(|g| w.surface_height > g)) {
            wet += 1;
        }
    }
    let sea = wet as f32 / probes as f32;
    let (wind, sea, town) = high_air(height, sea, below);
    let id = match state.air {
        Some(id) if audio.is_playing(id) => id,
        _ => {
            let seed = audio.next_seed();
            let id = audio.play(
                HighAir::new(fs, seed),
                PlayOptions {
                    at: None,
                    reverb: 0.0,
                    ..PlayOptions::at(DVec3::ZERO)
                }
                .fade_in(2.0),
            );
            state.air = Some(id);
            id
        }
    };
    audio.set_param(id, "wind", wind);
    audio.set_param(id, "sea", sea);
    audio.set_param(id, "town", town);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(name: &str, use_: BuildingUse) -> Building {
        Building {
            name: name.into(),
            use_,
            ..Default::default()
        }
    }

    #[test]
    fn trades_are_known_by_name_then_use() {
        assert_eq!(
            Trade::of(&b("Sawmill", BuildingUse::Workshop)),
            Trade::Sawmill
        );
        assert_eq!(
            Trade::of(&b("Woodcutter", BuildingUse::Workshop)),
            Trade::Woodcutter
        );
        assert_eq!(
            Trade::of(&b("Grain Mill", BuildingUse::Workshop)),
            Trade::Mill
        );
        assert_eq!(
            Trade::of(&b("Goldsmith", BuildingUse::Workshop)),
            Trade::Fine
        );
        assert_eq!(
            Trade::of(&b("Ironworks", BuildingUse::Workshop)),
            Trade::Smith
        );
        assert_eq!(
            Trade::of(&b("Harbour Office", BuildingUse::Other("x".into()))),
            Trade::Harbour
        );
        assert_eq!(Trade::of(&b("Sheep Farm", BuildingUse::Farm)), Trade::Sheep);
        assert_eq!(Trade::of(&b("Hop Farm", BuildingUse::Farm)), Trade::Field);
        assert_eq!(
            Trade::of(&b("Clay Pit", BuildingUse::Workshop)),
            Trade::Quarry
        );
        assert_eq!(
            Trade::of(&b("Brickworks", BuildingUse::Workshop)),
            Trade::Kiln
        );
        assert_eq!(
            Trade::of(&b("Weaver", BuildingUse::Workshop)),
            Trade::Weaver
        );
        assert_eq!(Trade::of(&b("Residence", BuildingUse::Home)), Trade::House);
        assert_eq!(Trade::of(&b("Chapel", BuildingUse::Shrine)), Trade::Chapel);
        assert_eq!(
            Trade::of(&b("Town Hall", BuildingUse::Other("hall".into()))),
            Trade::Quiet
        );
    }

    #[test]
    fn the_air_takes_over_as_the_view_rises() {
        let street = high_air(8.0, 0.5, 60);
        let isle = high_air(600.0, 0.5, 300);
        let isles = high_air(2_600.0, 0.6, 2_000);
        assert!(street.1 < 0.01 && street.2 < 0.01);
        assert!(isle.1 > 0.2 && isle.2 > 0.5);
        assert!(isles.0 > isle.0 && isles.2 < isle.2);
    }

    #[test]
    fn every_trade_makes_its_moments() {
        let fs = 48_000.0;
        let mut rng = Noise::new(3);
        let v = WorkVoice::of(9);
        let mut rec = Recordings::default();
        for t in [
            Trade::Woodcutter,
            Trade::Sawmill,
            Trade::Smith,
            Trade::Fine,
            Trade::Mill,
            Trade::Bakery,
            Trade::Brewery,
            Trade::Field,
            Trade::Weaver,
            Trade::Quarry,
            Trade::Kiln,
            Trade::Glass,
            Trade::Shipyard,
            Trade::Mast,
        ] {
            let mut heard = false;
            for k in 0..8 {
                if let Some(Work {
                    sound: Some(mut s), ..
                }) = t.work(fs, &mut rng, &v, k, &mut rec, false)
                {
                    let mut out = vec![0.0; 96_000];
                    let n = s.fill(&mut out);
                    let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    assert!(peak < 1.5, "{t:?} peaks at {peak}");
                    heard |= peak > 1e-3;
                }
            }
            assert!(heard, "{t:?} silent");
        }
    }
}

/// The player picked a building: its trade is heard close up for a moment, unpositioned, as
/// if leaning in at the door (Anno's selection sounds). `building` is the entity carrying the
/// [`engine_world::Building`].
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Inspect {
    pub building: Entity,
}

impl Trade {
    /// A close-up's level, dB: about as loud as a menu click at its busiest.
    fn closeup_db(self) -> f32 {
        match self {
            Trade::Chapel => -8.0,
            Trade::Bakery => 10.0,
            Trade::Mill | Trade::Kiln | Trade::Glass => 6.0,
            _ => 4.0,
        }
    }
}

/// How long a close-up lasts, s.
const INSPECT_S: f64 = 3.2;

/// The close-up playing now.
pub(crate) struct Closeup {
    building: Entity,
    trade: Trade,
    voice: WorkVoice,
    rng: Noise,
    until: f64,
    next: f64,
    k: u32,
    bed: Option<VoiceId>,
}

#[derive(Default)]
pub(crate) struct InspectState {
    now: Option<Closeup>,
}

/// A picked building's trade, close up.
#[allow(clippy::too_many_arguments)]
pub(crate) fn inspect_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut picks: MessageReader<Inspect>,
    buildings: Query<&Building>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<InspectState>,
) {
    let now = time.real_elapsed_secs_f64();
    let enabled = audio.is_running() && settings.town;
    let fs = audio.sample_rate();
    let close = |audio: &mut Audio, c: &mut Closeup| {
        if let Some(id) = c.bed.take() {
            audio.stop(id, 0.6);
        }
    };
    for pick in picks.read() {
        if !enabled {
            continue;
        }
        let Ok(b) = buildings.get(pick.building) else {
            continue;
        };
        // Picking the same building again while it plays changes nothing.
        if state
            .now
            .as_ref()
            .is_some_and(|c| c.building == pick.building)
        {
            continue;
        }
        if let Some(mut c) = state.now.take() {
            close(&mut audio, &mut c);
        }
        let trade = Trade::of(b);
        let seed = pick.building.to_bits() ^ 0x70_3A11;
        let mut c = Closeup {
            building: pick.building,
            trade,
            voice: WorkVoice::of(seed),
            rng: Noise::new(seed ^ now.to_bits()),
            until: now + INSPECT_S,
            next: now + 0.05,
            k: 0,
            bed: None,
        };
        if let Some(make) = trade.bed() {
            let bed_seed = audio.next_seed();
            let id = audio.play_boxed(
                make(fs, bed_seed),
                PlayOptions::ui()
                    .gain_db(trade.closeup_db() + 2.0)
                    .fade_in(0.25),
            );
            c.bed = (!id.is_none()).then_some(id);
        }
        cues.write(AudioCue {
            voice: c.bed.unwrap_or(VoiceId::NONE),
            position: None,
            name: format!("inspect.{trade:?}").to_ascii_lowercase(),
            loudness: 0.0,
        });
        state.now = Some(c);
    }
    let Some(c) = state.now.as_mut() else {
        return;
    };
    if !enabled || now >= c.until {
        close(&mut audio, c);
        state.now = None;
        return;
    }
    if now < c.next {
        return;
    }
    // Busy the whole while: its moments on the beat, no rests.
    let beat = c.trade.rhythm().beat.clamp(0.35, 1.4);
    c.next = now + (beat * c.rng.range(0.92, 1.08)) as f64;
    let opts = PlayOptions::ui().gain_db(c.trade.closeup_db());
    let seed = audio.next_seed();
    let sound: Option<Box<dyn Sound>> = match c.trade {
        Trade::Market => Some(Box::new(crate::interface::sound(
            fs,
            crate::UiSound::Coins { amount: 20.0 },
            seed,
            &mut recordings,
            audio.is_offline(),
        ))),
        Trade::Tavern => Some(Box::new(
            WorkSound::new(fs, Blow::Mug, &c.voice, seed).recorded(
                &c.voice,
                &mut recordings,
                audio.is_offline(),
            ),
        )),
        Trade::Chapel => {
            // One stroke of its bell, once.
            (c.k == 0).then(|| {
                Box::new(BellSound::new(fs, Bell::CHAPEL, Ringing::Once, seed)) as Box<dyn Sound>
            })
        }
        trade => {
            let wait = audio.is_offline();
            let work = trade.work(fs, &mut c.rng, &c.voice, c.k, &mut recordings, wait);
            match work {
                Some(w) => match w.call {
                    // Its animals close by the ears, on the same bus as the rest.
                    Some((species, call)) => Some(crate::animal::close_call(
                        fs,
                        species,
                        call,
                        seed,
                        &mut recordings,
                        wait,
                    )),
                    None => w.sound,
                },
                None => None,
            }
        }
    };
    c.k += 1;
    if let Some(s) = sound {
        audio.play_boxed(s, opts);
    }
}
