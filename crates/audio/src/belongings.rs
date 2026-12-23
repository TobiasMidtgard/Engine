//! The pack and the hands, heard on the UI bus: what a role-playing game's player does with
//! their things and what the rules tell them, each as a short piece of foley.
//!
//! * **Taken**: the thing itself (a blade's ring, mail's rings, a bottle's clink, a book's
//!   thump, cloth, leather, herbs, coins) and then the pack's flap and thud.
//! * **Put on, taken off**: a blade drawn ringing from its scabbard and sheathed; mail
//!   shrugged on, plate buckled, leather creaking, cloth pulled over.
//! * **Used**: bread and apples bitten and chewed, a cork pulled and a draught gulped, a
//!   bandage torn and wound, a book opened and its pages turned.
//! * **Getting better**: a skill, two bells rising over a soft drum; a level, a deep drum and
//!   a rising run of bells ringing on; a perk, two bells an octave apart; a rank, three
//!   strokes of a bell; standing lost, a low bell falling.
//! * **A lock under the pick**: the pick sliding along the pins, a loose pin's spring, the
//!   binding pin's grind, the click of a pin setting, every pin dropping on an overset, a pick
//!   snapping, the plug turning and the bolt drawing back; a locked door's latch rattled.
//! * **Crime**: something taken that wasn't yours, a dark low bell; being caught, a hand bell
//!   struck twice over a drum.
//!
//! What a thing is made of is read from its record (`category`, `type`, `id`): see
//! [`Handled::of`]. Recorded takes (`assets/audio/belongings.json`, the crafting takes'
//! corks and sips, the work takes' coins) play under the synthesis where they have loaded.

use std::sync::OnceLock;

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::mixer::Sound;
use crate::recordings::{Recording, Recordings};

/// What a thing in the pack is made of, as far as its sound goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handled {
    Coins,
    /// Swords, daggers, axes, spears: an edge in a scabbard or a sling.
    Blade,
    /// Maces, hammers, clubs, knuckles.
    Blunt,
    /// Bows and arrows.
    Bow,
    Shield,
    Mail,
    Plate,
    Leather,
    Cloth,
    /// Bottles and vials: potions, brews, poisons, oils.
    Glass,
    Herb,
    Food,
    /// Letters, notes, maps, scrolls.
    Paper,
    Book,
    /// Tools, keys, ingots, small iron things.
    Metal,
    Stone,
    Wood,
    Other,
}

/// Whole words of an id ("boiled_leather_cuirass" → boiled, leather, cuirass).
fn words(s: &str) -> Vec<String> {
    s.to_ascii_lowercase()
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

impl Handled {
    /// What a thing is made of from its record: its `category` (weapon, armour, clothing,
    /// potion, food, document...), its `kind` (the record's type: "One-handed blades",
    /// "Heavy", "Book"...) and its `id`.
    pub fn of(category: &str, kind: &str, id: &str) -> Handled {
        let w = words(id);
        let k = words(kind);
        let has = |of: &[&str]| any(&w, of);
        match category.to_ascii_lowercase().as_str() {
            "money" => Handled::Coins,
            "weapon" | "ammo" => {
                if any(&k, &["bow", "arrow"]) || has(&["bow", "arrow", "bolt"]) {
                    Handled::Bow
                } else if any(&k, &["mace", "hammer", "unarmed", "torche", "torch"])
                    || has(&["mace", "maul", "hammer", "club", "knuckle", "torch"])
                {
                    if has(&["torch", "club", "staff", "cudgel"]) {
                        Handled::Wood
                    } else {
                        Handled::Blunt
                    }
                } else if any(&k, &["firearm"]) {
                    Handled::Metal
                } else {
                    Handled::Blade
                }
            }
            "shield" => Handled::Shield,
            "armour" | "armor" | "clothing" => {
                if has(&["mail", "hauberk", "coif", "chain", "byrnie", "ring"]) {
                    Handled::Mail
                } else if has(&[
                    "plate",
                    "cuirass",
                    "breastplate",
                    "helm",
                    "greave",
                    "gauntlet",
                    "pauldron",
                    "vambrace",
                ]) && !has(&["leather", "boiled"])
                    || any(&k, &["heavy"])
                {
                    Handled::Plate
                } else if any(&k, &["medium"]) {
                    Handled::Mail
                } else if has(&[
                    "leather", "boot", "belt", "glove", "jack", "harness", "collar", "bracer",
                    "boiled", "hide", "fur", "pelt", "shell",
                ]) || any(&k, &["light"]) && !has(&["cloak", "coat", "robe", "hood"])
                {
                    Handled::Leather
                } else {
                    Handled::Cloth
                }
            }
            "potion" | "poison" => Handled::Glass,
            "food" => Handled::Food,
            "document" => {
                if any(&k, &["book"]) || has(&["book", "herbal", "tome", "manual", "almanac"]) {
                    Handled::Book
                } else {
                    Handled::Paper
                }
            }
            "focus" => {
                if has(&["orb", "crystal", "stone", "gem"]) {
                    Handled::Stone
                } else {
                    Handled::Wood
                }
            }
            "key" => Handled::Metal,
            "ingredient" => {
                if has(&["oil", "venom", "blood", "water", "vinegar", "tincture"]) {
                    Handled::Glass
                } else if has(&["root", "leaf", "flower", "petal", "moss", "bark", "seed"]) {
                    Handled::Herb
                } else if has(&["shell", "bone", "horn", "tooth", "fang", "claw", "salt"]) {
                    Handled::Stone
                } else if any(&k, &["cooking"]) {
                    Handled::Food
                } else {
                    Handled::Herb
                }
            }
            _ => {
                if has(&["pelt", "hide", "leather", "fur", "strap"]) {
                    Handled::Leather
                } else if has(&[
                    "iron", "steel", "brass", "copper", "tin", "silver", "gold", "ingot", "nail",
                    "pick", "lockpick", "kit", "tong", "hammer", "chisel", "knife", "key", "chain",
                    "bell", "lantern", "mirror", "needle", "scissor", "shear",
                ]) {
                    Handled::Metal
                } else if has(&["stone", "tile", "ore", "flint", "whetstone", "coal", "gem"]) {
                    Handled::Stone
                } else if has(&["cloth", "linen", "wool", "silk", "thread", "rag", "bandage"]) {
                    Handled::Cloth
                } else if has(&["bottle", "vial", "jar", "flask", "oil"]) {
                    Handled::Glass
                } else if has(&["letter", "note", "map", "scroll", "paper", "deed"]) {
                    Handled::Paper
                } else if has(&["wood", "plank", "stick", "staff", "candle", "pipe", "rod"]) {
                    Handled::Wood
                } else if has(&["herb", "flower", "root", "leaf", "moss", "mushroom"]) {
                    Handled::Herb
                } else {
                    Handled::Other
                }
            }
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Handled::Coins => "coins",
            Handled::Blade => "blade",
            Handled::Blunt => "blunt",
            Handled::Bow => "bow",
            Handled::Shield => "shield",
            Handled::Mail => "mail",
            Handled::Plate => "plate",
            Handled::Leather => "leather",
            Handled::Cloth => "cloth",
            Handled::Glass => "glass",
            Handled::Herb => "herb",
            Handled::Food => "food",
            Handled::Paper => "paper",
            Handled::Book => "book",
            Handled::Metal => "metal",
            Handled::Stone => "stone",
            Handled::Wood => "wood",
            Handled::Other => "other",
        }
    }
}

/// Getting better (or worse) at something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rise {
    Skill,
    Level,
    Perk,
    Rank,
    /// Standing or regard lost.
    Fall,
}

impl Rise {
    pub fn name(self) -> &'static str {
        match self {
            Rise::Skill => "skill",
            Rise::Level => "level",
            Rise::Perk => "perk",
            Rise::Rank => "rank",
            Rise::Fall => "fall",
        }
    }
}

/// What the pick felt in a pin-tumbler lock, or the latch of a locked door.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tumbler {
    /// The pick moved along to another pin.
    Slide,
    /// A loose pin lifted against its spring.
    Spring,
    /// The binding pin lifting stiffly.
    Bind,
    /// The binding pin at the shear line: the plug gives a hair.
    Give,
    /// A pin set.
    Set,
    /// Pushed too far: every set pin dropped.
    Drop,
    /// The pick snapped.
    Snap,
    /// Every pin set: the plug turns and the bolt draws back.
    Turn,
    /// A locked door or lid tried.
    Rattle,
}

impl Tumbler {
    pub fn name(self) -> &'static str {
        match self {
            Tumbler::Slide => "slide",
            Tumbler::Spring => "spring",
            Tumbler::Bind => "bind",
            Tumbler::Give => "give",
            Tumbler::Set => "set",
            Tumbler::Drop => "drop",
            Tumbler::Snap => "snap",
            Tumbler::Turn => "turn",
            Tumbler::Rattle => "rattle",
        }
    }
}

/// Recorded belongings takes (`assets/audio/belongings.json`), by species.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/belongings.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/belongings.json: {e}");
                Vec::new()
            })
    })
}

/// Every take file these sounds may play from.
pub(crate) fn all_files() -> impl Iterator<Item = &'static TakeFile> {
    // One flat list rather than a chain of chains: a chain this deep overflows the compiler.
    let all: [&'static [TakeFile]; 77] = [
        takes(),
        crate::bleeding::takes(),
        crate::pondlife::takes(),
        crate::canisters::takes(),
        crate::rats::takes(),
        crate::fireworks::takes(),
        crate::crafting::takes(),
        crate::fight_voices::takes(),
        crate::work::takes(),
        crate::play::takes(),
        crate::laundry::takes(),
        crate::hunt::takes(),
        crate::wolves::takes(),
        crate::crier::takes(),
        crate::farming::takes(),
        crate::well::takes(),
        crate::homes::takes(),
        crate::hollow::takes(),
        crate::sleepers::takes(),
        crate::troubles::takes(),
        crate::table::takes(),
        crate::haul::takes(),
        crate::lamps::takes(),
        crate::barge::takes(),
        crate::shots::takes(),
        crate::needs::takes(),
        crate::buskers::takes(),
        crate::fog::takes(),
        crate::farmyard::takes(),
        crate::town_dog::takes(),
        crate::underground::takes(),
        crate::winded::takes(),
        crate::roofs::takes(),
        crate::chores::takes(),
        crate::doings::takes(),
        crate::minions::takes(),
        crate::gates::takes(),
        crate::grazing::takes(),
        crate::angling::takes(),
        crate::dice::takes(),
        crate::wings::takes(),
        crate::riding::takes(),
        crate::shops::takes(),
        crate::trades::takes(),
        crate::limewash::takes(),
        crate::fright::takes(),
        crate::blood::takes(),
        crate::mourning::takes(),
        crate::afield::takes(),
        crate::tending::takes(),
        crate::outcast::takes(),
        crate::trifles::takes(),
        crate::trifles::moment_takes(),
        crate::snowday::takes(),
        crate::quay::takes(),
        crate::soaked::takes(),
        crate::feeding::takes(),
        crate::snared::takes(),
        crate::stealthy::takes(),
        crate::felled::takes(),
        crate::rowing::takes(),
        crate::alarm::takes(),
        crate::happenings::takes(),
        crate::woods::takes(),
        crate::torches::takes(),
        crate::ambience::water_takes(),
        crate::floes::takes(),
        crate::merry::takes(),
        crate::thunder::takes(),
        crate::arrows::takes(),
        crate::traffic::takes(),
        crate::roof::takes(),
        crate::bells::takes(),
        crate::ambience::wind_takes(),
        crate::ambience::fire_takes(),
        crate::nature::bird_takes(),
        crate::rescue::takes(),
    ];
    all.into_iter().flatten()
}

/// Asks for every recording these sounds use, so they are in memory before the first click.
pub(crate) fn preload(recordings: &mut Recordings) {
    for t in all_files() {
        recordings.get(&t.path());
    }
}

/// Recorded takes of one species, held by a long-running sound (a rowed boat, a knitting
/// pile of bones): picked up as it starts, since its moments are made later, away from the
/// recordings.
#[derive(Clone, Default)]
pub struct Held {
    takes: Vec<(Recording, Cut, f32)>,
}

impl Held {
    /// The `species` takes loaded so far (`wait`: offline, load them now).
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool, species: &str) -> Self {
        let mut takes = Vec::new();
        for t in all_files().filter(|t| t.species == species) {
            let rec = if wait {
                recordings.wait(&t.path(), 5.0)
            } else {
                recordings.loaded(&t.path())
            };
            match rec {
                Some(r) => takes.extend(t.cuts.iter().map(|c| (r.clone(), *c, t.highpass_hz))),
                None => {
                    recordings.get(&t.path());
                }
            }
        }
        Self { takes }
    }

    /// One take at `at` s, `rms` loud, at most `max_s` long. Whether one played.
    pub(crate) fn play(
        &self,
        f: &mut Foley,
        rng: &mut Noise,
        at: f32,
        rms: f32,
        max_s: f32,
    ) -> bool {
        if self.takes.is_empty() {
            return false;
        }
        let (rec, cut, hp) = &self.takes[rng.next_u32() as usize % self.takes.len()];
        let mut cut = *cut;
        cut.end = cut.end.min(cut.start + max_s);
        let gain = (rms / cut.rms.max(1e-5)).min(10.0);
        match TakeSound::filtered(f.fs, rec, cut, rng.range(0.96, 1.04), gain, *hp) {
            Some(t) => {
                f.take(at, t);
                true
            }
            None => false,
        }
    }
}

impl Held {
    /// Whether there are any takes.
    pub(crate) fn is_empty(&self) -> bool {
        self.takes.is_empty()
    }

    /// One whole cut as a sound, at an RMS of 1, and its length, s. Beds are quiet
    /// recordings (wind in leaves far from the microphone) brought up a long way.
    fn whole(&self, fs: f32, rng: &mut Noise) -> Option<(TakeSound, f32)> {
        if self.takes.is_empty() {
            return None;
        }
        let (rec, cut, hp) = &self.takes[rng.next_u32() as usize % self.takes.len()];
        let gain = 1.0 / cut.rms.max(1e-3);
        let t = TakeSound::filtered(fs, rec, *cut, rng.range(0.98, 1.02), gain, *hp)?;
        Some((t, cut.end - cut.start))
    }
}

/// A bed of recorded takes played end to end with long crossfades, for a sound that goes on
/// (wind in the leaves): one take after another, picked at random, at an RMS of about 1.
/// Takes are decoded only while [`Bed::fill`] is asked for sound above silence.
pub(crate) struct Bed {
    takes: Held,
    fs: f32,
    rng: Noise,
    fade: f32,
    /// Playing: the take, samples into it, its length in samples.
    playing: Vec<(TakeSound, u32, u32)>,
    scratch: Vec<f32>,
}

impl Bed {
    /// `fade`: the crossfade between takes, s.
    pub(crate) fn new(fs: f32, takes: Held, fade: f32, seed: u64) -> Self {
        Self {
            takes,
            fs,
            rng: Noise::new(seed | 1),
            fade,
            playing: Vec::new(),
            scratch: Vec::new(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.takes.is_empty()
    }

    /// Add the bed into `out` at `gain` (held for the block). At 0 gain it lets its takes go
    /// and decodes nothing.
    pub(crate) fn fill(&mut self, out: &mut [f32], gain: f32) {
        if gain <= 1e-5 || self.takes.is_empty() {
            self.playing.clear();
            return;
        }
        let fade = (self.fade * self.fs) as u32;
        // The next take comes in as the last one starts to fade out.
        let due = self
            .playing
            .last()
            .is_none_or(|(_, at, len)| *at + fade >= *len);
        if due && let Some((t, secs)) = self.takes.whole(self.fs, &mut self.rng) {
            let len = (secs * self.fs) as u32;
            if len > 2 * fade {
                self.playing.push((t, 0, len));
            }
        }
        self.scratch.resize(out.len(), 0.0);
        for (t, at, len) in &mut self.playing {
            let n = t.fill(&mut self.scratch);
            for (k, (o, v)) in out.iter_mut().zip(&self.scratch[..n]).enumerate() {
                let i = *at + k as u32;
                let edge = (i.min(len.saturating_sub(i)) as f32 / fade.max(1) as f32).min(1.0);
                // Equal power: a raised sine in and out.
                let env = (edge * std::f32::consts::FRAC_PI_2).sin();
                *o += v * env * gain;
            }
            *at += n as u32;
            if n < out.len() {
                *at = *len;
            }
        }
        self.playing.retain(|(_, at, len)| at < len);
    }
}

/// Recorded takes, picked at random by species.
pub(crate) struct Rec<'a> {
    pub recordings: &'a mut Recordings,
    pub wait: bool,
    pub rng: Noise,
}

impl Rec<'_> {
    /// A recorded `species` take at `at` s, `rms` loud, at most `max_s` long. Whether one
    /// played.
    pub(crate) fn take(
        &mut self,
        f: &mut Foley,
        species: &str,
        at: f32,
        rms: f32,
        max_s: f32,
    ) -> bool {
        self.take_pitched(all_files(), f, species, at, rms, max_s, 1.0)
    }

    /// As [`Rec::take`], from `files` (a module's own takes not among [`all_files`]).
    pub(crate) fn take_in(
        &mut self,
        files: &'static [TakeFile],
        f: &mut Foley,
        species: &str,
        at: f32,
        rms: f32,
        max_s: f32,
    ) -> bool {
        self.take_pitched(files.iter(), f, species, at, rms, max_s, 1.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn take_pitched(
        &mut self,
        files: impl Iterator<Item = &'static TakeFile>,
        f: &mut Foley,
        species: &str,
        at: f32,
        rms: f32,
        max_s: f32,
        pitch: f32,
    ) -> bool {
        let all: Vec<(&'static TakeFile, Cut)> = files
            .filter(|t| t.species == species)
            .flat_map(|t| t.cuts.iter().map(move |c| (t, *c)))
            .collect();
        if all.is_empty() {
            return false;
        }
        let (file, mut cut) = all[self.rng.next_u32() as usize % all.len()];
        let Some(rec) = (if self.wait {
            self.recordings.wait(&file.path(), 5.0)
        } else {
            self.recordings.loaded(&file.path())
        }) else {
            self.recordings.get(&file.path());
            return false;
        };
        cut.end = cut.end.min(cut.start + max_s);
        let pitch = pitch * self.rng.range(0.96, 1.04);
        match TakeSound::filtered(
            f.fs,
            &rec,
            cut,
            pitch,
            // A quiet take isn't pushed up into a loud one: its noise would come up with it.
            (rms / cut.rms.max(1e-5)).min(10.0),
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

// --------------------------------------------------------------------------- the pieces

/// Hard wood knocked.
fn knock(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0004,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.05, 1.0), (2.32, 0.03, 0.5), (4.1, 0.015, 0.25)],
        ),
    );
}

/// A small steel tick (a pin, a buckle's tongue).
fn tick(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.00012,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.04, 1.0), (2.76, 0.025, 0.5), (5.4, 0.012, 0.25)],
        ),
    );
}

/// An edge ringing: a struck bar's inharmonic modes, long.
fn ring(f: &mut Foley, at: f32, hz: f32, force: f32, secs: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0002,
        force,
        modes(
            fs,
            hz,
            &[
                (1.0, secs, 1.0),
                (2.76, secs * 0.7, 0.6),
                (5.40, secs * 0.45, 0.35),
                (8.93, secs * 0.3, 0.2),
            ],
        ),
    );
}

/// A hand bell (hum, prime, tierce, quint, nominal), `ring` seconds-ish.
fn bell(f: &mut Foley, at: f32, hz: f32, force: f32, ring: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        force,
        modes(
            fs,
            hz,
            &[
                (0.5, 1.6 * ring, 0.3),
                (1.0, 1.2 * ring, 1.0),
                (1.19, 0.9 * ring, 0.35),
                (1.5, 0.7 * ring, 0.3),
                (2.0, 0.5 * ring, 0.45),
                (2.97, 0.3 * ring, 0.15),
            ],
        ),
    );
}

/// A frame drum struck: a skin's low modes.
fn drum(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.004,
        force,
        modes(
            fs,
            hz,
            &[
                (1.0, 0.55, 1.0),
                (1.59, 0.3, 0.45),
                (2.14, 0.2, 0.3),
                (2.65, 0.12, 0.2),
            ],
        ),
    );
    f.burst(at, 0.05, Biquad::lowpass(fs, 900.0, 0.7), 0.25, 0.05);
}

/// Cloth moved: a soft swish, `len` s.
fn swish(f: &mut Foley, at: f32, len: f32, amp: f32, rng: &mut Noise) {
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(1_400.0, 2_200.0), 0.7),
        amp,
        0.4,
    );
    b.grains = 0.05;
    b.wobble = rng.range(2.0, 4.0) / len.max(0.1);
}

/// Leather creaking: a slow stick-slip in the leather's own modes.
fn creak(f: &mut Foley, at: f32, len: f32, force: f32, rng: &mut Noise) {
    let fs = f.fs;
    let hz = rng.range(420.0, 650.0);
    let rate = rng.range(60.0, 110.0);
    f.squeal(
        at,
        (len * rate) as u32,
        rate,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.03, 1.0), (1.8, 0.02, 0.5), (3.1, 0.012, 0.3)],
        ),
    );
}

/// Mail rings shifting: many little rings struck at once.
fn rings(f: &mut Foley, at: f32, len: f32, force: f32, rng: &mut Noise) {
    let n = (len * 70.0) as usize;
    for _ in 0..n {
        let t = at + rng.range(0.0, len) * rng.range(0.3, 1.0);
        let hz = rng.range(3_000.0, 7_500.0);
        tick(f, t, hz, force * rng.range(0.1, 0.35));
    }
    let fs = f.fs;
    let b = f.burst(at, len, Biquad::bandpass(fs, 6_000.0, 0.8), 0.05, 0.2);
    b.grains = 0.3;
}

/// The pack's flap lifted and the thing set in it: a soft leather thud.
fn into_pack(f: &mut Foley, at: f32, rec: &mut Rec, rng: &mut Noise) {
    if !rec.take(f, "bag", at, 0.05, 0.5) {
        let fs = f.fs;
        f.burst(at, 0.12, Biquad::lowpass(fs, 700.0, 0.7), 0.35, 0.15);
        f.strike(
            at + 0.02,
            0.004,
            0.5,
            modes(
                fs,
                rng.range(110.0, 140.0),
                &[(1.0, 0.07, 1.0), (2.3, 0.03, 0.3)],
            ),
        );
        creak(f, at, 0.08, 0.15, rng);
    }
}

/// The thing itself handled: what it sounds like in the hand.
fn handle(f: &mut Foley, h: Handled, at: f32, rec: &mut Rec, rng: &mut Noise) {
    let fs = f.fs;
    match h {
        Handled::Coins => {
            if !rec.take(f, "coins", at, 0.06, 0.7) {
                for k in 0..5 {
                    let t = at + k as f32 * rng.range(0.03, 0.08);
                    let fs = f.fs;
                    f.strike(
                        t,
                        0.0002,
                        rng.range(0.25, 0.45),
                        modes(
                            fs,
                            rng.range(3_600.0, 6_000.0),
                            &[(1.0, 0.22, 1.0), (1.47, 0.15, 0.6), (2.31, 0.1, 0.35)],
                        ),
                    );
                }
            }
        }
        Handled::Blade => {
            ring(f, at, rng.range(1_900.0, 2_500.0), 0.22, 0.6);
            creak(f, at + 0.03, 0.12, 0.15, rng);
        }
        Handled::Blunt => {
            knock(f, at, rng.range(380.0, 460.0), 0.55);
            ring(f, at + 0.002, rng.range(900.0, 1_100.0), 0.18, 0.25);
        }
        Handled::Bow => {
            knock(f, at, rng.range(650.0, 800.0), 0.4);
            f.strike(
                at + 0.01,
                0.002,
                0.35,
                modes(
                    fs,
                    rng.range(95.0, 120.0),
                    &[(1.0, 0.35, 1.0), (2.0, 0.25, 0.5), (3.0, 0.15, 0.3)],
                ),
            );
        }
        Handled::Shield => {
            f.strike(
                at,
                0.002,
                0.7,
                modes(
                    fs,
                    rng.range(170.0, 210.0),
                    &[(1.0, 0.12, 1.0), (1.59, 0.08, 0.6), (2.6, 0.05, 0.35)],
                ),
            );
            creak(f, at + 0.05, 0.12, 0.18, rng);
        }
        Handled::Mail => {
            if !rec.take(f, "mail", at, 0.07, 0.6) {
                rings(f, at, 0.4, 0.5, rng);
            }
        }
        Handled::Plate => {
            for k in 0..2 {
                let fs = f.fs;
                f.strike(
                    at + k as f32 * rng.range(0.07, 0.12),
                    0.0004,
                    0.45 - 0.15 * k as f32,
                    modes(
                        fs,
                        rng.range(650.0, 950.0),
                        &[
                            (1.0, 0.25, 1.0),
                            (1.83, 0.18, 0.6),
                            (2.91, 0.12, 0.45),
                            (4.37, 0.08, 0.3),
                        ],
                    ),
                );
            }
        }
        Handled::Leather => {
            if !rec.take(f, "leather", at, 0.05, 0.5) && !rec.take(f, "scrape", at, 0.04, 0.4) {
                creak(f, at, 0.25, 0.3, rng);
            }
        }
        Handled::Cloth => {
            if !rec.take(f, "cloth", at, 0.05, 0.5) {
                swish(f, at, 0.3, 0.35, rng);
            }
        }
        Handled::Glass => {
            for k in 0..2 {
                let fs = f.fs;
                f.strike(
                    at + k as f32 * 0.06,
                    0.00015,
                    0.25 - 0.08 * k as f32,
                    modes(
                        fs,
                        rng.range(2_100.0, 2_700.0),
                        &[(1.0, 0.3, 1.0), (2.32, 0.2, 0.4), (4.25, 0.1, 0.2)],
                    ),
                );
            }
            let fs = f.fs;
            let b = f.burst(at + 0.02, 0.2, Biquad::bandpass(fs, 900.0, 1.5), 0.12, 0.3);
            b.wobble = 9.0;
        }
        Handled::Herb => {
            if !rec.take(f, "herb", at, 0.04, 0.4) {
                let b = f.burst(at, 0.2, Biquad::bandpass(fs, 4_200.0, 0.8), 0.25, 0.2);
                b.grains = 0.25;
            }
        }
        Handled::Food => {
            f.burst(at, 0.1, Biquad::lowpass(fs, 600.0, 0.7), 0.4, 0.1);
            let b = f.burst(
                at + 0.02,
                0.15,
                Biquad::bandpass(fs, 3_000.0, 0.9),
                0.12,
                0.2,
            );
            b.grains = 0.3;
        }
        Handled::Paper => {
            if !rec.take(f, "page", at, 0.04, 0.4) {
                let b = f.burst(at, 0.18, Biquad::bandpass(fs, 3_200.0, 0.9), 0.3, 0.2);
                b.grains = 0.4;
            }
        }
        Handled::Book => {
            f.strike(
                at + 0.04,
                0.003,
                0.6,
                modes(
                    fs,
                    rng.range(180.0, 230.0),
                    &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.4)],
                ),
            );
            let b = f.burst(at, 0.06, Biquad::bandpass(fs, 2_600.0, 0.9), 0.2, 0.3);
            b.grains = 0.3;
        }
        Handled::Metal => {
            ring(f, at, rng.range(1_300.0, 1_800.0), 0.25, 0.18);
            tick(
                f,
                at + rng.range(0.04, 0.08),
                rng.range(2_500.0, 3_500.0),
                0.15,
            );
        }
        Handled::Stone => {
            f.strike(
                at,
                0.0003,
                0.5,
                modes(
                    fs,
                    rng.range(1_000.0, 1_400.0),
                    &[(1.0, 0.018, 1.0), (2.2, 0.01, 0.6), (3.7, 0.006, 0.4)],
                ),
            );
        }
        Handled::Wood => {
            knock(f, at, rng.range(600.0, 800.0), 0.5);
        }
        Handled::Other => {}
    }
}

/// Something taken into the pack.
pub(crate) fn taken(f: &mut Foley, h: Handled, rec: &mut Rec, rng: &mut Noise) {
    handle(f, h, 0.0, rec, rng);
    let settle = match h {
        Handled::Coins | Handled::Other => 0.04,
        Handled::Mail | Handled::Cloth | Handled::Leather => 0.22,
        _ => 0.12,
    };
    into_pack(f, settle, rec, rng);
    f.last(settle + 0.4);
}

/// Something put on, or taken in hand.
pub(crate) fn equipped(f: &mut Foley, h: Handled, rec: &mut Rec, rng: &mut Noise) {
    match h {
        Handled::Blade => {
            if !rec.take(f, "draw", 0.0, 0.09, 1.2) {
                // The blade drawn: its edge along the throat of the scabbard, rising, and the
                // ring as it comes free.
                let fs = f.fs;
                let b = f.burst(0.0, 0.32, Biquad::bandpass(fs, 1_800.0, 3.0), 0.3, 0.6);
                b.glide = Some((1_800.0, 5_200.0, 3.0));
                b.grains = 0.1;
                ring(f, 0.3, rng.range(2_000.0, 2_400.0), 0.35, 0.9);
            }
            f.last(1.0);
        }
        Handled::Mail => {
            if !rec.take(f, "mail", 0.0, 0.08, 1.0) {
                rings(f, 0.0, 0.7, 0.6, rng);
            }
            swish(f, 0.05, 0.4, 0.15, rng);
            f.last(1.0);
        }
        Handled::Plate => {
            handle(f, h, 0.0, rec, rng);
            // Straps drawn and buckled.
            creak(f, 0.25, 0.15, 0.25, rng);
            tick(f, 0.45, rng.range(2_200.0, 2_800.0), 0.35);
            tick(f, 0.62, rng.range(2_200.0, 2_800.0), 0.3);
            f.last(1.0);
        }
        Handled::Leather => {
            if !rec.take(f, "leather", 0.0, 0.06, 0.8) {
                creak(f, 0.0, 0.4, 0.35, rng);
            }
            tick(f, 0.5, rng.range(2_200.0, 2_800.0), 0.3);
            f.last(0.9);
        }
        Handled::Cloth => {
            if !rec.take(f, "cloth", 0.0, 0.06, 0.9) {
                swish(f, 0.0, 0.5, 0.4, rng);
                swish(f, 0.35, 0.3, 0.25, rng);
            }
            f.last(0.9);
        }
        Handled::Blunt | Handled::Bow | Handled::Shield | Handled::Wood => {
            handle(f, h, 0.0, rec, rng);
            creak(f, 0.12, 0.18, 0.25, rng);
            f.last(0.6);
        }
        _ => {
            handle(f, h, 0.0, rec, rng);
            f.last(0.5);
        }
    }
}

/// Something taken off or put away.
pub(crate) fn unequipped(f: &mut Foley, h: Handled, rec: &mut Rec, rng: &mut Noise) {
    match h {
        Handled::Blade => {
            if !rec.take(f, "sheath", 0.0, 0.06, 1.0) {
                // Down into the scabbard, falling, and home with a knock.
                let fs = f.fs;
                let b = f.burst(0.0, 0.28, Biquad::bandpass(fs, 4_500.0, 3.0), 0.25, 0.3);
                b.glide = Some((4_500.0, 1_600.0, 3.0));
                b.grains = 0.1;
                knock(f, 0.28, rng.range(500.0, 650.0), 0.5);
                tick(f, 0.282, rng.range(2_200.0, 2_600.0), 0.2);
            }
            f.last(0.7);
        }
        Handled::Plate => {
            tick(f, 0.0, rng.range(2_200.0, 2_800.0), 0.3);
            creak(f, 0.08, 0.12, 0.2, rng);
            handle(f, h, 0.3, rec, rng);
            f.last(0.9);
        }
        Handled::Mail | Handled::Cloth | Handled::Leather => {
            swish(f, 0.0, 0.3, 0.25, rng);
            handle(f, h, 0.15, rec, rng);
            f.last(0.8);
        }
        _ => {
            handle(f, h, 0.0, rec, rng);
            f.last(0.5);
        }
    }
}

/// Something used up: eaten, drunk, bound on, read.
pub(crate) fn used(f: &mut Foley, h: Handled, rec: &mut Rec, rng: &mut Noise) {
    let fs = f.fs;
    match h {
        Handled::Food | Handled::Herb => {
            if !rec.take(f, "bite", 0.0, 0.045, 0.5) {
                // A bite: a crisp crack and the crumbs of it.
                let b = f.burst(0.0, 0.08, Biquad::bandpass(fs, 2_500.0, 0.7), 0.6, 0.05);
                b.grains = 0.5;
            }
            let mut t = 0.45;
            for _ in 0..3 {
                if !rec.take(f, "chew", t, 0.05, 0.45) {
                    let b = f.burst(t, 0.18, Biquad::bandpass(fs, 1_200.0, 0.8), 0.25, 0.3);
                    b.grains = 0.3;
                }
                t += rng.range(0.4, 0.5);
            }
            f.last(t + 0.2);
        }
        Handled::Glass => {
            if !rec.take(f, "cork", 0.0, 0.1, 0.4) {
                // The cork drawn: a squeak and the pop.
                let b = f.burst(0.0, 0.15, Biquad::bandpass(fs, 1_700.0, 4.0), 0.15, 0.8);
                b.grains = 0.4;
                f.strike(
                    0.16,
                    0.0006,
                    0.7,
                    modes(fs, 620.0, &[(1.0, 0.03, 1.0), (2.1, 0.015, 0.3)]),
                );
            }
            let mut t = 0.45;
            for _ in 0..2 {
                if !rec.take(f, "gulp", t, 0.08, 0.6) && !rec.take(f, "sip", t, 0.06, 0.6) {
                    f.strike(
                        t + 0.1,
                        0.01,
                        0.5,
                        modes(fs, 180.0, &[(1.0, 0.05, 1.0), (1.7, 0.03, 0.3)]),
                    );
                }
                t += 0.55;
            }
            // The breath out after.
            f.burst(t + 0.1, 0.35, Biquad::bandpass(fs, 1_100.0, 0.6), 0.1, 0.15);
            f.last(t + 0.5);
        }
        Handled::Cloth | Handled::Leather => {
            // A bandage: torn, then wound round.
            if !rec.take(f, "tear", 0.0, 0.1, 0.7) {
                let b = f.burst(0.0, 0.4, Biquad::bandpass(fs, 2_300.0, 0.9), 0.5, 0.1);
                b.grains = 0.6;
            }
            let mut t = 0.75;
            for _ in 0..2 {
                if !rec.take(f, "wrap", t, 0.05, 0.6) {
                    swish(f, t, 0.45, 0.3, rng);
                }
                t += 0.55;
            }
            f.last(t + 0.3);
        }
        Handled::Paper | Handled::Book => {
            if h == Handled::Book && !rec.take(f, "book", 0.0, 0.05, 0.6) {
                f.strike(
                    0.05,
                    0.003,
                    0.5,
                    modes(fs, 200.0, &[(1.0, 0.04, 1.0), (2.4, 0.02, 0.3)]),
                );
            }
            let mut t = if h == Handled::Book { 0.45 } else { 0.0 };
            for _ in 0..2 {
                if !rec.take(f, "page", t, 0.06, 0.6) {
                    let b = f.burst(t, 0.25, Biquad::bandpass(fs, 3_000.0, 0.8), 0.3, 0.35);
                    b.grains = 0.35;
                }
                t += rng.range(0.45, 0.6);
            }
            f.last(t + 0.3);
        }
        _ => {
            handle(f, h, 0.0, rec, rng);
            f.last(0.5);
        }
    }
}

/// Getting better at something, or standing lost.
pub(crate) fn rise(f: &mut Foley, r: Rise, rng: &mut Noise) {
    // D major, low: bells in the key the scores are mostly in.
    const D: f32 = 587.33;
    let fifth = 1.5;
    let third = 1.26;
    match r {
        Rise::Skill => {
            drum(f, 0.0, 78.0, 0.5);
            bell(f, 0.0, D, 0.45, 0.9);
            bell(f, 0.14, D * fifth, 0.5, 1.1);
            f.last(2.0);
        }
        Rise::Level => {
            // A deep drum, a second answering it, and bells rising up the chord and ringing on.
            drum(f, 0.0, 55.0, 0.95);
            drum(f, 0.32, 73.4, 0.6);
            let run = [1.0, third, fifth, 2.0, 2.0 * third];
            for (k, r) in run.iter().enumerate() {
                bell(
                    f,
                    0.08 + k as f32 * 0.11,
                    D * 0.5 * r,
                    0.35 + 0.04 * k as f32,
                    1.6,
                );
            }
            bell(f, 0.7, D * 2.0, 0.3, 2.0);
            for k in 0..8 {
                tick(
                    f,
                    0.75 + k as f32 * rng.range(0.05, 0.09),
                    rng.range(5_500.0, 8_000.0),
                    0.06,
                );
            }
            f.last(3.4);
        }
        Rise::Perk => {
            bell(f, 0.0, D * 0.5, 0.5, 1.6);
            bell(f, 0.0, D, 0.35, 1.4);
            bell(f, 0.22, D * fifth, 0.3, 1.4);
            f.last(2.6);
        }
        Rise::Rank => {
            drum(f, 0.0, 65.0, 0.7);
            for k in 0..3 {
                bell(f, k as f32 * 0.42, D * 0.75, 0.5, 1.3);
            }
            f.last(2.8);
        }
        Rise::Fall => {
            bell(f, 0.0, D * 0.5 * third, 0.35, 0.8);
            bell(f, 0.2, D * 0.5, 0.3, 0.9);
            f.last(1.8);
        }
    }
}

/// The pick in the lock, or a locked latch tried.
pub(crate) fn tumbler(f: &mut Foley, t: Tumbler, rec: &mut Rec, rng: &mut Noise) {
    let fs = f.fs;
    match t {
        Tumbler::Slide => {
            let b = f.burst(0.0, 0.05, Biquad::bandpass(fs, 5_500.0, 1.5), 0.15, 0.3);
            b.grains = 0.4;
            tick(f, 0.045, rng.range(5_000.0, 6_500.0), 0.08);
            f.last(0.12);
        }
        Tumbler::Spring => {
            tick(f, 0.0, rng.range(4_200.0, 5_000.0), 0.15);
            // The spring: a short, bright, wobbling coil.
            f.strike(
                0.01,
                0.0005,
                0.2,
                modes(
                    fs,
                    rng.range(1_500.0, 1_900.0),
                    &[(1.0, 0.09, 1.0), (1.04, 0.09, 0.8), (2.9, 0.04, 0.3)],
                ),
            );
            tick(f, 0.12, rng.range(3_800.0, 4_400.0), 0.12);
            f.last(0.3);
        }
        Tumbler::Bind => {
            // Steel grinding stiffly on steel.
            f.squeal(
                0.0,
                24,
                rng.range(140.0, 180.0),
                0.3,
                modes(
                    fs,
                    rng.range(2_600.0, 3_100.0),
                    &[(1.0, 0.02, 1.0), (1.7, 0.012, 0.5)],
                ),
            );
            f.last(0.25);
        }
        Tumbler::Give => {
            tick(f, 0.0, rng.range(2_000.0, 2_300.0), 0.25);
            f.last(0.12);
        }
        Tumbler::Set => {
            if !rec.take(f, "lock", 0.0, 0.08, 0.25) {
                tick(f, 0.0, rng.range(3_000.0, 3_400.0), 0.6);
            }
            // The plug rotating a hair against the wrench.
            knock(f, 0.012, rng.range(1_300.0, 1_500.0), 0.3);
            f.last(0.3);
        }
        Tumbler::Drop => {
            // The plug slips back and the pins fall to the keyway, one after another.
            knock(f, 0.0, 1_100.0, 0.35);
            for k in 0..5 {
                tick(
                    f,
                    0.03 + k as f32 * rng.range(0.018, 0.035),
                    rng.range(3_500.0, 5_000.0),
                    0.3,
                );
            }
            f.last(0.4);
        }
        Tumbler::Snap => {
            if !rec.take(f, "snap", 0.0, 0.1, 0.4) {
                let b = f.burst(0.0, 0.015, Biquad::highpass(fs, 2_000.0, 0.7), 0.9, 0.05);
                b.grains = 0.0;
                ring(f, 0.0, rng.range(2_700.0, 3_200.0), 0.35, 0.12);
            }
            // The broken tip falling and bouncing.
            let mut t = 0.18;
            for k in 0..3 {
                tick(f, t, rng.range(6_000.0, 7_500.0), 0.2 / (k + 1) as f32);
                t += 0.09 * 0.6f32.powi(k);
            }
            f.last(0.6);
        }
        Tumbler::Turn => {
            if !rec.take(f, "unlock", 0.0, 0.045, 1.2) {
                let b = f.burst(0.0, 0.25, Biquad::bandpass(fs, 1_800.0, 1.5), 0.15, 0.5);
                b.grains = 0.2;
                // The bolt drawn back.
                f.strike(
                    0.27,
                    0.0015,
                    0.7,
                    modes(
                        fs,
                        rng.range(240.0, 280.0),
                        &[(1.0, 0.08, 1.0), (2.6, 0.04, 0.5), (4.3, 0.03, 0.3)],
                    ),
                );
                tick(f, 0.272, 1_900.0, 0.3);
            }
            f.last(0.8);
        }
        Tumbler::Rattle => {
            // The latch lifted against the locked bolt, twice, the door knocking in its frame.
            for k in 0..2 {
                let t = k as f32 * rng.range(0.22, 0.3);
                tick(f, t, rng.range(1_500.0, 1_800.0), 0.35);
                f.strike(
                    t + 0.01,
                    0.002,
                    0.5,
                    modes(
                        fs,
                        rng.range(150.0, 190.0),
                        &[(1.0, 0.06, 1.0), (2.3, 0.03, 0.4)],
                    ),
                );
                tick(f, t + 0.04, rng.range(1_200.0, 1_400.0), 0.25);
            }
            f.last(0.7);
        }
    }
}

/// A crime done (`seen` false: something taken that wasn't yours) or seen.
pub(crate) fn crime(f: &mut Foley, seen: bool, rng: &mut Noise) {
    if seen {
        drum(f, 0.0, 60.0, 0.8);
        for k in 0..2 {
            bell(f, k as f32 * 0.26, rng.range(1_150.0, 1_250.0), 0.45, 0.5);
        }
        f.last(1.6);
    } else {
        // A low bell and the tritone over it, soft.
        bell(f, 0.0, 220.0, 0.35, 1.0);
        bell(f, 0.06, 220.0 * 1.414, 0.22, 0.9);
        f.last(1.8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every recorded cut played as `Rec::take` plays it, at the level its `rms` asks for: one
    /// line per file (species, file, channels, cuts, median and worst level against asked, dB)
    /// into `ENGINE_AUDIO_AUDIT` (a CSV path). Needs the recordings fetched.
    ///
    /// A cut's `rms` is of the file folded to mono as `TakeSound` folds it, the mean of its
    /// channels. Measuring through ffmpeg's `-ac 1` instead ((L+R)/sqrt 2) puts a stereo file
    /// 3 dB over what plays, and `-ac 2` on a mono one 3 dB under; this audit shows such a set
    /// as its stereo and mono files sitting 3 dB apart. (Cuts that store a peak-based level, as
    /// strikes and crackles do, spread wider by design.)
    #[test]
    #[ignore]
    fn audit_take_levels() {
        use crate::animal_takes::TakeSound;
        let root =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fetched");
        let out = std::env::var("ENGINE_AUDIO_AUDIT").unwrap_or_else(|_| "audit.csv".into());
        let mut lines = vec!["species,file,channels,cuts,median_db,worst_db".to_string()];
        let mut seen = std::collections::HashSet::new();
        let files = all_files().chain(crate::animal_takes::all().iter());
        for f in files {
            if !seen.insert((f.species.clone(), f.file.clone())) {
                continue;
            }
            let Ok(bytes) = std::fs::read(root.join(&f.file)) else {
                continue;
            };
            let Some(rec) = crate::recordings::Recording::from_bytes(bytes.into()) else {
                lines.push(format!("{},{},bad,0,0,0", f.species, f.file));
                continue;
            };
            let mut db: Vec<f32> = Vec::new();
            for c in f.cuts.iter().take(6) {
                let Some(mut t) =
                    TakeSound::filtered(48_000.0, &rec, *c, 1.0, 0.1 / c.rms, f.highpass_hz)
                else {
                    continue;
                };
                let mut buf = vec![0.0; (t.secs(48_000.0) * 48_000.0) as usize];
                let n = t.fill(&mut buf);
                if n == 0 {
                    continue;
                }
                let rms = (buf[..n].iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt();
                db.push(20.0 * (rms / 0.1).max(1e-6).log10());
            }
            if db.is_empty() {
                continue;
            }
            db.sort_by(f32::total_cmp);
            let worst = if db[0].abs() > db[db.len() - 1].abs() {
                db[0]
            } else {
                db[db.len() - 1]
            };
            lines.push(format!(
                "{},{},{},{},{:.1},{:.1}",
                f.species,
                f.file,
                rec.channels,
                db.len(),
                db[db.len() / 2],
                worst
            ));
        }
        std::fs::write(&out, lines.join("\n") + "\n").unwrap();
    }

    #[test]
    fn a_things_record_says_what_it_is_made_of() {
        let h = Handled::of;
        assert_eq!(
            h("weapon", "One-handed blades", "arming_sword"),
            Handled::Blade
        );
        assert_eq!(h("weapon", "Daggers", "dirk"), Handled::Blade);
        assert_eq!(
            h("weapon", "Great axes and hammers", "maul"),
            Handled::Blunt
        );
        assert_eq!(h("weapon", "Bows", "hunting_bow"), Handled::Bow);
        assert_eq!(h("weapon", "Unarmed", "brass_knuckles"), Handled::Blunt);
        assert_eq!(h("weapon", "Torches", "torch"), Handled::Wood);
        assert_eq!(h("ammo", "Arrows", "bodkin_arrow"), Handled::Bow);
        assert_eq!(h("shield", "Shields", "tower_shield"), Handled::Shield);
        assert_eq!(h("armour", "Medium", "mail_sleeves"), Handled::Mail);
        assert_eq!(h("armour", "Heavy", "cuirass"), Handled::Plate);
        assert_eq!(h("armour", "Light", "crawler_shell_jack"), Handled::Leather);
        assert_eq!(h("armour", "Light", "frost_lynx_cloak"), Handled::Cloth);
        assert_eq!(h("clothing", "Clothing", "outrider_coat"), Handled::Cloth);
        assert_eq!(
            h("clothing", "Clothing", "porters_harness"),
            Handled::Leather
        );
        assert_eq!(h("potion", "Brew", "brew_glow"), Handled::Glass);
        assert_eq!(h("food", "Ration", "smoked_eel"), Handled::Food);
        assert_eq!(h("document", "Book", "a_hedge_herbal"), Handled::Book);
        assert_eq!(h("document", "Document", "a_letter"), Handled::Paper);
        assert_eq!(
            h("ingredient", "Alchemy ingredient", "eel_oil"),
            Handled::Glass
        );
        assert_eq!(
            h("ingredient", "Alchemy ingredient", "bulls_horn_root"),
            Handled::Herb
        );
        assert_eq!(
            h("ingredient", "Alchemy ingredient", "salt_crab_shell"),
            Handled::Stone
        );
        assert_eq!(h("material", "Material", "wolf_pelt"), Handled::Leather);
        assert_eq!(h("material", "Material", "brass"), Handled::Metal);
        assert_eq!(
            h("material", "Material", "cracked_pattern_tile"),
            Handled::Stone
        );
        assert_eq!(h("tool", "Tool", "forgers_kit"), Handled::Metal);
        assert_eq!(h("money", "Money", "chits"), Handled::Coins);
        assert_eq!(h("misc", "Misc", "candle"), Handled::Wood);
    }
}
