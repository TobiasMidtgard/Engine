//! Spells heard. Magic writes what a spell looks like to the engine's spell contracts
//! (`engine_world::magic`): a [`SpellLook`] on each carrier (a bolt in flight, a field, a wall
//! piece, an aura, a charge gathering in a caster's hands, a status on a body) and a
//! [`SpellCue`] for each moment (an impact, a cone breathed, a beam, a fizzle). Each is heard
//! by the look's family ([`Family`]):
//!
//! * fire roars and crackles, and bursts with a whoomp;
//! * frost shimmers and tinkles, and shatters;
//! * storm buzzes and sparks, and cracks like close lightning;
//! * light rings in a soft chord, and strikes like a bell;
//! * shadow drones low with whispering breath, and booms;
//! * stone grinds, and crunches down in debris;
//! * water bubbles (steam hisses), and splashes;
//! * air (magic's wind: a cyclone, an updraft, a wind wall, a windride, a gust) has no voice
//!   of its own, only what moving air does: a cyclone roars low and howls as it turns, with
//!   grit rattling round in it; an updraft rushes upward in rising sweeps; a wall of wind is
//!   a curtain of hiss that flaps like a torn sail; a rider is buffeted, wind whistling past
//!   the ears; a gust leaves the hands with a push and a whoosh, and lands with a whump;
//! * anything else (force, portals, the mind, arcane weaves) hums and swirls, and thumps.
//!
//! A weave of two (a "black_flame", "steam", "acid_storm") is heard as both. Carriers loop
//! while they last and follow their entity (a bolt's flight is heard passing); a charge
//! swells as it gathers; bigger and stronger spells are louder and heard further. The nearest
//! [`MAX_LOOPS`] carriers play; the pieces of one wall of wind are a voice or two, not ten.
//! A gust is a moment magic shows only as a picture, so it is heard from the `Gust` it
//! spawns (by name: [`gust_sounds`]). A cyclone that takes up a bolt is heard as both: a fire
//! whirl roars with flame, a lightning whirl crackles, a blizzard tinkles; over water the
//! spray hisses.
//!
//! Recorded sounds (`assets/audio/spells.json`) play under the impacts where they load.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{SpellCue, SpellLook, SpellRole};

use crate::ambience::FireSound;
use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Bubble, Noise, OnePole, Resonator};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Spell carriers heard at once, the nearest.
pub const MAX_LOOPS: usize = 10;

/// How a look sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Fire,
    Frost,
    Storm,
    Light,
    Shadow,
    Stone,
    Water,
    /// Moving air: magic's wind (`magic::wind`, round 29).
    Air,
    Arcane,
}

impl Family {
    /// The families a look is heard as: its own, and a second for a weave ("black_flame" is
    /// fire and shadow; "steam" water and fire; "acid_storm" storm and water).
    pub fn of(look: &str) -> (Family, Option<Family>) {
        let l = look.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
        let mut found: Vec<Family> = Vec::new();
        let mut add = |f: Family| {
            if !found.contains(&f) {
                found.push(f);
            }
        };
        // Air first: a cyclone that took up fire is a whirl that burns, not a fire that turns.
        if has(&[
            "wind", "whirl", "updraft", "gust", "cyclone", "tornado", "gale",
        ]) {
            add(Family::Air);
        }
        if has(&[
            "steam", "boil", "mist", "acid", "water", "wave", "tide", "rain",
        ]) {
            add(Family::Water);
        }
        if has(&[
            "storm",
            "tempest",
            "aether",
            "lightning",
            "thunder",
            "shock",
            "spark",
            "plasma",
        ]) {
            add(Family::Storm);
        }
        if has(&[
            "fire", "flame", "burn", "hell", "ember", "ash", "inferno", "plasma", "rocket",
            "energy", "steam", "boil",
        ]) {
            add(Family::Fire);
        }
        if has(&[
            "frost", "ice", "freez", "frozen", "chill", "snow", "shard", "cold",
        ]) {
            add(Family::Frost);
        }
        if has(&["stone", "rock", "earth", "raise", "bone", "quake", "sand"]) {
            add(Family::Stone);
        }
        if has(&[
            "shadow", "doom", "void", "blight", "plague", "night", "wither", "rot", "dread",
            "ghost", "black", "dark", "death", "terror", "blood", "bleed",
        ]) {
            add(Family::Shadow);
        }
        if has(&[
            "light", "radian", "holy", "life", "heal", "sun", "transfer", "dawn", "lumen",
            "candle", "firefly", "daybreak",
        ]) {
            add(Family::Light);
        }
        // A plasma is more fire than storm to the ear; steam more water than fire.
        match found.as_slice() {
            [] => (Family::Arcane, None),
            [a] => (*a, None),
            [a, b, ..] => (*a, Some(*b)),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Family::Fire => "fire",
            Family::Frost => "frost",
            Family::Storm => "storm",
            Family::Light => "light",
            Family::Shadow => "shadow",
            Family::Stone => "stone",
            Family::Water => "water",
            Family::Air => "air",
            Family::Arcane => "arcane",
        }
    }
}

/// How loud a spell of `scale` and `power_j` is against its look's default, and how far it is
/// heard, m.
pub fn loudness(role: SpellRole, scale: f32, power_j: f32) -> (f32, f32) {
    let size = scale.clamp(0.1, 20.0).sqrt();
    // A spark of a few hundred joules is a whisper; a sun of megajoules is not much louder
    // than a big fireball (the look's size carries most of it).
    let power = if power_j > 0.0 {
        ((power_j / 5_000.0).log10() * 0.15 + 1.0).clamp(0.5, 1.6)
    } else {
        1.0
    };
    let role_k = match role {
        SpellRole::Bolt => 1.0,
        SpellRole::Field | SpellRole::Wall => 0.8,
        SpellRole::Aura => 0.5,
        SpellRole::Charge => 0.7,
        SpellRole::Status => 0.45,
    };
    let level = (size * power * role_k).clamp(0.1, 3.0);
    let reach = (30.0 * size * power).clamp(12.0, 90.0);
    (level, reach)
}

/// One family's sound going on: its voice and its state.
enum Bed {
    Fire(Box<FireSound>),
    Frost {
        bells: Vec<Resonator>,
        hiss: Biquad,
        next: u32,
        crack: Foley,
    },
    Storm {
        phase: f32,
        hz: f32,
        buzz: Biquad,
        spark: Biquad,
        burst: u32,
        zap: Foley,
        next_zap: u32,
    },
    Light {
        phases: [f32; 5],
        hz: f32,
        shimmer: Biquad,
    },
    Shadow {
        phase: f32,
        hz: f32,
        breath: Biquad,
        sweep: f32,
        low: OnePole,
    },
    Stone {
        rumble: OnePole,
        grit: Biquad,
        ticks: Foley,
        next: u32,
    },
    Water {
        bubbles: Vec<Bubble>,
        next: u32,
        hiss: Biquad,
        steam: bool,
    },
    Arcane {
        phase: f32,
        hz: f32,
        swirl: Biquad,
        t: f32,
    },
    Air(Box<AirBed>),
    /// Bleeding: drops falling from the body.
    Drips {
        drops: Vec<Bubble>,
        next: u32,
    },
    /// Rot: flies circling the body.
    Flies {
        flies: Vec<Fly>,
    },
}

/// A fly circling: its wings' buzz, coming close and going off.
struct Fly {
    phase: f32,
    hz: f32,
    band: Biquad,
    t: f32,
    rate: f32,
    off: f32,
}

/// What a work of wind is, to the ear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirKind {
    /// A cyclone (a whirl): a low roar that swells as it turns, a howl, grit rattling round.
    Whirl,
    /// A rising column: air rushing up in sweeps that climb and climb.
    Updraft,
    /// A curtain of wind: a hiss that flaps like a torn sail.
    Wall,
    /// The air round a windrider: buffets, and a whistle past the ears.
    Ride,
    /// Wind gathering in the hands, or a gust's breath: a swirling whoosh.
    Gust,
}

impl AirKind {
    pub fn of(look: &str, role: SpellRole) -> AirKind {
        let l = look.to_ascii_lowercase();
        if l.contains("whirl") || l.contains("cyclone") || l.contains("tornado") {
            AirKind::Whirl
        } else if l.contains("updraft") {
            AirKind::Updraft
        } else if l.contains("wall") || role == SpellRole::Wall {
            AirKind::Wall
        } else if l.contains("ride") {
            AirKind::Ride
        } else {
            AirKind::Gust
        }
    }
}

/// How fast a cyclone turns, rad/s (magic's `CYCLONE_TURN`): its roar swells once a turn.
const WHIRL_TURN: f32 = 3.4;
/// How fast an updraft's sweeps climb, octaves/s, and how many octaves one climbs.
const SWEEP_OCT_S: f32 = 0.9;
const SWEEP_OCT: f32 = 2.6;

/// A work of wind going on.
pub struct AirBed {
    kind: AirKind,
    /// Spray torn off water (a waterspout, an updraft over the sea).
    wet: bool,
    t: f32,
    /// Bigger works sit lower.
    low: f32,
    roar: OnePole,
    roar2: OnePole,
    howl: [Biquad; 2],
    hiss: Biquad,
    /// The gusting: where it is and where it is going, 0..1.
    gust: f32,
    gust_to: f32,
    /// Updraft sweeps' places in their climb, 0..1.
    sweeps: [f32; 3],
    /// A flap of the wall's sail, and a rider's buffet.
    flap: f32,
    flap_hz: f32,
    flap_ph: f32,
    grit: Foley,
    next_grit: u32,
    spray: Biquad,
}

impl AirBed {
    fn new(fs: f32, look: &str, role: SpellRole, low: f32, rng: &mut Noise) -> Self {
        let kind = AirKind::of(look, role);
        let l = look.to_ascii_lowercase();
        Self {
            kind,
            wet: l.contains("wet") || l.contains("spout") || l.contains("spray"),
            t: rng.uniform() * 10.0,
            low,
            roar: OnePole::new(fs, 180.0 * low),
            roar2: OnePole::new(fs, 180.0 * low),
            howl: [
                Biquad::bandpass(fs, 420.0 * low, 7.0),
                Biquad::bandpass(fs, 690.0 * low, 9.0),
            ],
            hiss: Biquad::highpass(fs, 1_400.0, 0.6),
            gust: 0.7,
            gust_to: 0.7,
            sweeps: [0.0, 0.33, 0.67],
            flap: 0.0,
            flap_hz: rng.range(9.0, 13.0),
            flap_ph: 0.0,
            grit: Foley::new(fs, Noise::new(rng.next_u32() as u64)),
            next_grit: (rng.range(0.05, 0.3) * fs) as u32,
            spray: Biquad::bandpass(fs, 3_200.0, 0.5),
        }
    }

    #[inline]
    fn next(&mut self, fs: f32, rng: &mut Noise) -> f32 {
        self.t += 1.0 / fs;
        let t = self.t;
        let step = ((t * fs) as u32).is_multiple_of(64);
        // The gusting wanders: a new aim now and then, eased toward.
        if step {
            let rate = if self.kind == AirKind::Ride { 2.5 } else { 0.8 };
            if rng.chance(rate * 64.0 / fs) {
                self.gust_to = rng.range(0.35, 1.0);
            }
            self.gust += (self.gust_to - self.gust) * (64.0 / fs) * 3.0;
        }
        let n = rng.white();
        let mut grit = [0.0f32; 1];
        let y = match self.kind {
            AirKind::Whirl => {
                // A roar swelling as the funnel turns, a howl bending with it, grit rattling.
                let turn = 0.65 + 0.35 * (WHIRL_TURN * t).sin();
                if step {
                    let bend = (1.0 + 0.22 * (TAU * 0.11 * t).sin())
                        * (1.0 + 0.07 * (WHIRL_TURN * t).sin());
                    self.howl[0].retune(Biquad::bandpass(fs, 420.0 * self.low * bend, 7.0));
                    self.howl[1].retune(Biquad::bandpass(fs, 690.0 * self.low * bend, 9.0));
                }
                self.grits(fs, rng, 7.0);
                self.grit.fill(&mut grit);
                let rumble = self.roar2.process(self.roar.process(n)) * 2.6;
                rumble * turn * (0.6 + 0.4 * self.gust)
                    + (self.howl[0].process(n) * 2.0 + self.howl[1].process(n) * 1.1)
                        * turn
                        * self.gust
                    + self.hiss.process(n) * 0.006 * turn
                    + grit[0]
            }
            AirKind::Updraft => {
                // Three sweeps of rushing air, each climbing two and a half octaves and
                // fading in and out on the way, so the column always seems to rise.
                let mut y = 0.0;
                for k in 0..3 {
                    self.sweeps[k] += SWEEP_OCT_S / SWEEP_OCT / fs;
                    self.sweeps[k] -= self.sweeps[k].floor();
                    let p = self.sweeps[k];
                    if step {
                        let f = 220.0 * self.low * 2f32.powf(SWEEP_OCT * p);
                        if k == 0 {
                            self.howl[0].retune(Biquad::bandpass(fs, f, 2.2));
                        } else if k == 1 {
                            self.howl[1].retune(Biquad::bandpass(fs, f, 2.2));
                        } else {
                            self.spray.retune(Biquad::bandpass(fs, f, 2.2));
                        }
                    }
                    let w = (std::f32::consts::PI * p).sin().powi(2);
                    let band = match k {
                        0 => self.howl[0].process(n),
                        1 => self.howl[1].process(rng.white()),
                        _ => self.spray.process(rng.white()),
                    };
                    y += band * w * 1.3;
                }
                let rumble = self.roar2.process(self.roar.process(n)) * 1.5;
                y + rumble * (0.5 + 0.5 * self.gust) + self.hiss.process(n) * 0.004
            }
            AirKind::Wall => {
                // A hiss beaten by flapping, like canvas torn in a gale, over a low push.
                self.flap_ph += self.flap_hz * rng.range(0.85, 1.15) / fs;
                if self.flap_ph >= 1.0 {
                    self.flap_ph -= 1.0;
                    self.flap = rng.range(0.3, 1.0);
                }
                let beat = self.flap * (1.0 - self.flap_ph).powi(3);
                if step && self.flap_ph < 0.02 {
                    let f = 380.0 * self.low * rng.range(0.8, 1.25);
                    self.howl[0].retune(Biquad::bandpass(fs, f, 1.2));
                }
                let rumble = self.roar2.process(self.roar.process(n)) * 2.6;
                self.hiss.process(n) * (0.008 + 0.03 * beat) * (0.6 + 0.4 * self.gust)
                    + self.howl[0].process(n) * 0.35 * beat
                    + self.howl[1].process(n) * 0.3 * self.gust
                    + rumble * (0.5 + 0.5 * self.gust)
            }
            AirKind::Ride => {
                // Buffets at the ears and a whistle that wavers with them.
                if step {
                    let f = 900.0 * (0.8 + 0.4 * self.gust);
                    self.howl[0].retune(Biquad::bandpass(fs, f, 10.0));
                }
                let rumble = self.roar2.process(self.roar.process(n)) * 3.0;
                rumble * self.gust * self.gust
                    + self.howl[0].process(n) * 1.1 * self.gust
                    + self.hiss.process(n) * 0.008 * self.gust
            }
            AirKind::Gust => {
                // Air going round in the hands: a band swirling up and down, a low push.
                if step {
                    let f = 380.0 * self.low * 2f32.powf(1.3 * (TAU * 1.4 * t).sin());
                    self.howl[0].retune(Biquad::bandpass(fs, f, 3.0));
                }
                let rumble = self.roar2.process(self.roar.process(n)) * 1.2;
                self.howl[0].process(n) * 0.4 * (0.6 + 0.4 * self.gust)
                    + rumble * self.gust
                    + self.hiss.process(n) * 0.004
            }
        };
        // Spray torn off the water: a hiss, and drops pattering back.
        let spray = if self.wet {
            let d = if rng.chance(0.004) { 5.0 } else { 0.4 };
            self.spray.process(rng.white() * d) * 0.04 * (0.5 + 0.5 * self.gust)
        } else {
            0.0
        };
        y + spray
    }

    /// Grit and twigs knocked about in a funnel, `rate` a second.
    fn grits(&mut self, fs: f32, rng: &mut Noise, rate: f32) {
        if self.next_grit > 0 {
            self.next_grit -= 1;
            return;
        }
        self.next_grit = (rng.exp_interval(rate) * fs) as u32;
        if self.grit.t < self.grit.len {
            return;
        }
        self.grit = Foley::new(fs, Noise::new(rng.next_u32() as u64));
        for i in 0..rng.range(1.0, 4.0) as usize {
            let f0 = rng.range(1_200.0, 3_800.0);
            self.grit.strike(
                i as f32 * rng.range(0.01, 0.04),
                0.0004,
                rng.range(0.01, 0.035),
                modes(fs, f0, &[(1.0, 0.025, 1.0), (1.9, 0.015, 0.4)]),
            );
        }
        self.grit.last(0.15);
    }
}

impl Bed {
    fn new(fs: f32, fam: Family, look: &str, role: SpellRole, scale: f32, rng: &mut Noise) -> Bed {
        // Bigger spells sit lower.
        let low = scale.clamp(0.3, 10.0).powf(-0.15);
        // Two statuses aren't a spell's element to the ear: a bleeding body drips, a rotting
        // one draws flies.
        if role == SpellRole::Status {
            let l = look.to_ascii_lowercase();
            if l.contains("bleed") || l.contains("blood") {
                return Bed::Drips {
                    drops: Vec::new(),
                    next: (rng.range(0.1, 0.5) * fs) as u32,
                };
            }
            if l.contains("rot") || l.contains("blight") || l.contains("plague") {
                return Bed::Flies {
                    flies: (0..3)
                        .map(|_| Fly {
                            phase: rng.uniform(),
                            hz: rng.range(170.0, 240.0),
                            band: Biquad::bandpass(fs, 600.0, 1.2),
                            t: rng.uniform() * 20.0,
                            rate: rng.range(0.15, 0.4),
                            off: rng.uniform() * TAU,
                        })
                        .collect(),
                };
            }
        }
        match fam {
            Family::Fire => {
                let mut f = FireSound::new(fs, rng.next_u32() as u64);
                let size = match role {
                    SpellRole::Bolt | SpellRole::Charge | SpellRole::Status => 2.0,
                    _ => 6.0,
                } * scale.clamp(0.2, 10.0);
                f.set_param("size", size);
                Bed::Fire(Box::new(f))
            }
            Family::Frost => Bed::Frost {
                bells: (0..6)
                    .map(|_| {
                        Resonator::new(fs, rng.range(2_400.0, 7_500.0) * low, rng.range(0.15, 0.5))
                    })
                    .collect(),
                hiss: Biquad::highpass(fs, 4_500.0, 0.7),
                next: 0,
                crack: Foley::new(fs, Noise::new(rng.next_u32() as u64)),
            },
            Family::Storm => Bed::Storm {
                phase: 0.0,
                hz: rng.range(55.0, 110.0) * low,
                buzz: Biquad::bandpass(fs, 900.0, 0.8),
                spark: Biquad::bandpass(fs, 3_500.0, 0.7),
                burst: 0,
                zap: Foley::new(fs, Noise::new(rng.next_u32() as u64)),
                next_zap: (rng.range(0.1, 0.6) * fs) as u32,
            },
            Family::Light => Bed::Light {
                phases: [0.0; 5],
                hz: rng.range(440.0, 660.0) * low,
                shimmer: Biquad::bandpass(fs, 6_000.0, 1.0),
            },
            Family::Shadow => Bed::Shadow {
                phase: 0.0,
                hz: rng.range(42.0, 62.0) * low,
                breath: Biquad::bandpass(fs, 700.0, 2.0),
                sweep: rng.uniform(),
                low: OnePole::new(fs, 90.0),
            },
            Family::Stone => Bed::Stone {
                rumble: OnePole::new(fs, 140.0 * low),
                grit: Biquad::bandpass(fs, 1_800.0, 0.6),
                ticks: Foley::new(fs, Noise::new(rng.next_u32() as u64)),
                next: 0,
            },
            Family::Water => Bed::Water {
                bubbles: Vec::new(),
                next: 0,
                hiss: Biquad::highpass(fs, 2_200.0, 0.6),
                steam: look.contains("steam") || look.contains("boil") || look.contains("mist"),
            },
            Family::Air => Bed::Air(Box::new(AirBed::new(fs, look, role, low, rng))),
            Family::Arcane => Bed::Arcane {
                phase: 0.0,
                hz: rng.range(180.0, 300.0) * low,
                swirl: Biquad::bandpass(fs, 800.0, 3.0),
                t: rng.uniform() * 10.0,
            },
        }
    }

    /// The next sample (`speed` the carrier's, m/s).
    #[inline]
    fn next(&mut self, fs: f32, rng: &mut Noise, scratch: &mut [f32; 1]) -> f32 {
        match self {
            Bed::Fire(f) => {
                f.fill(scratch);
                scratch[0] * 1.6
            }
            Bed::Frost {
                bells,
                hiss,
                next,
                crack,
            } => {
                let mut kick = 0.0;
                if *next == 0 {
                    *next = (rng.exp_interval(18.0) * fs) as u32;
                    kick = rng.range(0.004, 0.02);
                    if rng.chance(0.03) && crack.t >= crack.len {
                        *crack = Foley::new(fs, Noise::new(rng.next_u32() as u64));
                        let b =
                            crack.burst(0.0, 0.03, Biquad::bandpass(fs, 3_000.0, 0.7), 0.3, 0.05);
                        b.grains = 0.3;
                        crack.last(0.05);
                    }
                } else {
                    *next -= 1;
                }
                let i = (rng.next_u32() as usize) % bells.len();
                let mut y = 0.0;
                for (k, b) in bells.iter_mut().enumerate() {
                    y += b.process(if k == i { kick } else { 0.0 });
                }
                crack.fill(scratch);
                y + hiss.process(rng.white()) * 0.012 + scratch[0]
            }
            Bed::Storm {
                phase,
                hz,
                buzz,
                spark,
                burst,
                zap,
                next_zap,
            } => {
                // A mains-like buzz with jitter, sparks crackling in bursts, now and then a zap.
                *phase += *hz * rng.range(0.97, 1.03) / fs;
                *phase -= phase.floor();
                let saw = 2.0 * *phase - 1.0;
                let mut y = buzz.process(saw) * 0.12;
                if *burst == 0 {
                    if rng.chance(12.0 / fs) {
                        *burst = (rng.range(0.02, 0.12) * fs) as u32;
                    }
                } else {
                    *burst -= 1;
                    let n = rng.white() * if rng.chance(0.08) { 6.0 } else { 0.3 };
                    y += spark.process(n) * 0.08;
                }
                if *next_zap == 0 {
                    *next_zap = (rng.range(0.4, 1.6) * fs) as u32;
                    *zap = Foley::new(fs, Noise::new(rng.next_u32() as u64));
                    let b = zap.burst(0.0, 0.06, Biquad::bandpass(fs, 4_000.0, 0.8), 0.35, 0.05);
                    b.glide = Some((5_000.0, 1_200.0, 0.8));
                    b.grains = 0.2;
                    zap.last(0.08);
                } else {
                    *next_zap -= 1;
                }
                zap.fill(scratch);
                y + scratch[0]
            }
            Bed::Light {
                phases,
                hz,
                shimmer,
            } => {
                // A soft major chord, each partial beating slowly against its neighbour.
                let ratios = [1.0, 1.25, 1.5, 2.0, 3.0];
                let amps = [0.05, 0.035, 0.04, 0.025, 0.012];
                let mut y = 0.0;
                for k in 0..5 {
                    phases[k] += *hz * ratios[k] * (1.0 + 0.0015 * k as f32) / fs;
                    phases[k] -= phases[k].floor();
                    y += (TAU * phases[k]).sin() * amps[k];
                }
                y + shimmer.process(rng.white()) * 0.01
            }
            Bed::Shadow {
                phase,
                hz,
                breath,
                sweep,
                low,
            } => {
                // A drone that slowly bends, a breath through a mouth that keeps changing.
                *sweep += 0.07 / fs;
                let bend = 1.0 + 0.04 * (TAU * *sweep).sin();
                *phase += *hz * bend / fs;
                *phase -= phase.floor();
                let drone = (TAU * *phase).sin() * 0.1 + (TAU * 2.0 * *phase).sin() * 0.03;
                if ((*sweep * fs) as u32).is_multiple_of(64) {
                    let f = 450.0 + 700.0 * (0.5 + 0.5 * (TAU * *sweep * 3.1).sin());
                    breath.retune(Biquad::bandpass(fs, f, 2.0));
                }
                let air = breath.process(rng.white()) * (0.04 + 0.03 * (TAU * *sweep * 5.3).sin());
                drone + air + low.process(rng.white()) * 0.15
            }
            Bed::Stone {
                rumble,
                grit,
                ticks,
                next,
            } => {
                if *next == 0 {
                    *next = (rng.exp_interval(6.0) * fs) as u32;
                    if ticks.t >= ticks.len {
                        *ticks = Foley::new(fs, Noise::new(rng.next_u32() as u64));
                        let f0 = rng.range(1_500.0, 3_500.0);
                        ticks.strike(
                            0.0,
                            0.0004,
                            0.06,
                            modes(fs, f0, &[(1.0, 0.04, 1.0), (1.7, 0.03, 0.5)]),
                        );
                        ticks.last(0.08);
                    }
                } else {
                    *next -= 1;
                }
                ticks.fill(scratch);
                let n = rng.white();
                rumble.process(n) * 0.5
                    + grit.process(n * if rng.chance(0.05) { 4.0 } else { 0.3 }) * 0.04
                    + scratch[0]
            }
            Bed::Water {
                bubbles,
                next,
                hiss,
                steam,
            } => {
                let rate = if *steam { 4.0 } else { 25.0 };
                if *next == 0 {
                    *next = (rng.exp_interval(rate) * fs) as u32;
                    let r = rng.range(1.0e-3, 4.0e-3);
                    bubbles.push(Bubble::new(fs, r, rng.range(0.01, 0.04), 0.2, 0.0));
                } else {
                    *next -= 1;
                }
                let mut y = 0.0;
                for b in bubbles.iter_mut() {
                    y += b.process();
                }
                if bubbles.len() > 48 {
                    bubbles.retain(|b| !b.done());
                }
                let h = if *steam { 0.05 } else { 0.006 };
                y + hiss.process(rng.white()) * h
            }
            Bed::Arcane {
                phase,
                hz,
                swirl,
                t,
            } => {
                // A hum with a slow tremolo, and air swirling round through a moving band.
                *t += 1.0 / fs;
                *phase += *hz / fs;
                *phase -= phase.floor();
                let trem = 0.6 + 0.4 * (TAU * 3.0 * *t).sin();
                let hum = ((TAU * *phase).sin() * 0.05 + (TAU * 2.0 * *phase).sin() * 0.02) * trem;
                if ((*t * fs) as u32).is_multiple_of(64) {
                    let f = 500.0 * 2f32.powf(1.5 * (TAU * 0.4 * *t).sin());
                    swirl.retune(Biquad::bandpass(fs, f, 3.0));
                }
                hum + swirl.process(rng.white()) * 0.05
            }
            Bed::Air(a) => a.next(fs, rng),
            Bed::Drips { drops, next } => {
                // A drop every half second or so, heavier now and then, onto the ground.
                if *next == 0 {
                    *next = (rng.exp_interval(2.2) * fs) as u32;
                    let r = rng.range(1.6e-3, 3.2e-3);
                    drops.push(Bubble::new(fs, r, rng.range(0.03, 0.08), 0.6, 0.0));
                } else {
                    *next -= 1;
                }
                let mut y = 0.0;
                for d in drops.iter_mut() {
                    y += d.process();
                }
                if drops.len() > 8 {
                    drops.retain(|d| !d.done());
                }
                y
            }
            Bed::Flies { flies } => {
                let mut y = 0.0;
                for f in flies.iter_mut() {
                    f.t += 1.0 / fs;
                    // Circling: the buzz bends up coming close and down going off, and swells.
                    let c = (TAU * f.rate * f.t + f.off).sin();
                    let hz = f.hz * (1.0 + 0.06 * c) * (1.0 + 0.01 * (TAU * 9.0 * f.t).sin());
                    f.phase += hz / fs;
                    f.phase -= f.phase.floor();
                    if ((f.t * fs) as u32).is_multiple_of(64) {
                        f.band
                            .retune(Biquad::bandpass(fs, 500.0 + 500.0 * (0.5 + 0.5 * c), 1.2));
                    }
                    let saw = 2.0 * f.phase - 1.0;
                    let amp = 0.02 + 0.03 * (0.5 + 0.5 * c).powi(2);
                    y += f.band.process(saw) * amp;
                }
                y
            }
        }
    }
}

/// A spell carrier's sound while it lasts: its families' beds, shaped by its role (a charge
/// swells, a bolt rushes through the air with its speed). Mono; params `"speed"` (m/s) and
/// `"level"`. Plays until stopped.
pub struct SpellSound {
    fs: f32,
    rng: Noise,
    beds: Vec<(Bed, f32)>,
    role: SpellRole,
    level: f32,
    gain: f32,
    speed: f32,
    rush: Biquad,
    age: f32,
    /// How hard an aura is being swung (an enchanted blade's edge), 0 to 1, eased.
    swing: f32,
}

impl SpellSound {
    pub fn new(fs: f32, look: &SpellLook, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x5DE1_1500);
        let (a, b) = Family::of(&look.look);
        let mut beds = vec![(
            Bed::new(fs, a, &look.look, look.role, look.scale, &mut rng),
            1.0,
        )];
        if let Some(b) = b {
            beds.push((
                Bed::new(fs, b, &look.look, look.role, look.scale, &mut rng),
                0.6,
            ));
        }
        let (level, _) = loudness(look.role, look.scale, look.power_j);
        Self {
            fs,
            rng,
            beds,
            role: look.role,
            level,
            gain: 0.0,
            speed: 0.0,
            rush: Biquad::bandpass(fs, 700.0, 0.7),
            age: 0.0,
            swing: 0.0,
        }
    }
}

impl Sound for SpellSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "speed" => self.speed = value.max(0.0),
            "level" => self.level = value.max(0.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.08 * fs)).exp();
        // An aura swung through the air (the element riding a blade): it flares with the
        // swing, quick to come and slower to settle, and the air tears round it.
        let swung = if self.role == SpellRole::Aura {
            ((self.speed - SWING_FROM_MPS) / SWING_FULL_MPS).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (rise, fall) = (
            1.0 - (-1.0 / (0.03 * fs)).exp(),
            1.0 - (-1.0 / (0.25 * fs)).exp(),
        );
        let mut s = [0.0f32; 1];
        for o in out.iter_mut() {
            self.age += 1.0 / fs;
            // A charge swells over its first second and a half.
            let want = match self.role {
                SpellRole::Charge => self.level * (0.2 + 0.8 * (self.age / 1.5).min(1.0)),
                _ => self.level,
            };
            self.gain += (want - self.gain) * k;
            self.swing += (swung - self.swing) * if swung > self.swing { rise } else { fall };
            let mut y = 0.0;
            for (bed, w) in &mut self.beds {
                y += bed.next(fs, &mut self.rng, &mut s) * *w;
            }
            y *= 1.0 + SWING_FLARE * self.swing;
            // Air torn by a bolt in flight, or by a swung blade's edge.
            if self.role == SpellRole::Aura {
                y += self.rush.process(self.rng.white()) * 0.25 * self.swing;
            } else if self.speed > 3.0 {
                let r = ((self.speed - 3.0) / 30.0).min(1.0);
                y += self.rush.process(self.rng.white()) * 0.08 * r;
            }
            *o = (2.5 * y * self.gain).tanh();
        }
        out.len()
    }
}

/// A spell moment: an impact, a cone breathed, a beam, a fizzle. Mono.
pub struct SpellBurst {
    f: Foley,
    beds: Vec<(Bed, f32)>,
    /// When the beds (a cone's breath, a beam's crackle) play, samples, and their fade.
    bed_len: u32,
    bed_t: u32,
    rng: Noise,
    level: f32,
}

/// The kind of spell moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Impact,
    Cone,
    Beam,
    Fizzle,
}

impl SpellBurst {
    pub fn new(fs: f32, look: &str, moment: Moment, scale: f32, secs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0xB0_0575);
        let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64));
        let (a, b) = Family::of(look);
        let big = scale.clamp(0.2, 10.0);
        let low = big.powf(-0.2);
        let (level, _) = loudness(SpellRole::Bolt, scale, 0.0);
        let mut bed_len = 0;
        let mut beds = Vec::new();
        match moment {
            Moment::Impact => {
                impact(&mut f, a, low, &mut rng, 1.0);
                if let Some(b) = b {
                    impact(&mut f, b, low, &mut rng, 0.5);
                }
            }
            Moment::Cone | Moment::Beam => {
                let secs = if moment == Moment::Cone {
                    1.2
                } else {
                    secs.clamp(0.1, 6.0)
                };
                bed_len = (secs * fs) as u32;
                let role = SpellRole::Field;
                beds.push((Bed::new(fs, a, look, role, scale, &mut rng), 1.0));
                if let Some(b) = b {
                    beds.push((Bed::new(fs, b, look, role, scale, &mut rng), 0.6));
                }
                // The rush of it leaving (faint for a spark).
                let rush = 0.15 * (secs / 0.4).clamp(0.15, 1.0);
                f.whoosh(0.0, secs.min(0.6), 300.0 * low, 1_500.0 * low, rush);
                if a == Family::Air {
                    // A gust is all rush: the push of it leaving the hands, its roar going
                    // off down the cone, and what it tore loose flapping after it.
                    f.burst(0.0, 0.45, Biquad::lowpass(fs, 260.0 * low, 0.7), 0.9, 0.04);
                    f.whoosh(0.02, 1.1, 250.0 * low, 1_800.0 * low, 0.45);
                    f.whoosh(0.3, 0.9, 2_200.0, 600.0, 0.12);
                    for i in 0..5 {
                        let b = f.burst(
                            0.2 + i as f32 * rng.range(0.07, 0.12),
                            0.06,
                            Biquad::bandpass(fs, rng.range(500.0, 900.0), 1.0),
                            0.12,
                            0.2,
                        );
                        b.grains = 0.2;
                    }
                }
                f.last(secs + 0.3);
            }
            Moment::Fizzle => {
                for i in 0..4 {
                    let at = i as f32 * rng.range(0.05, 0.12);
                    let b = f.burst(
                        at,
                        0.04,
                        Biquad::bandpass(fs, rng.range(1_500.0, 4_000.0), 0.8),
                        0.12,
                        0.1,
                    );
                    b.grains = 0.3;
                }
                f.whoosh(0.0, 0.5, 1_200.0, 300.0, 0.08);
                f.last(0.7);
            }
        }
        Self {
            f,
            beds,
            bed_len,
            bed_t: 0,
            rng,
            level,
        }
    }

    /// Its beam or cone held on until stopped: magic redraws a held beam, a breath or a body's
    /// sparks every fraction of a second, and they are heard as one sound going on.
    pub fn held(mut self) -> Self {
        if self.bed_len > 0 {
            self.bed_len = u32::MAX;
        }
        self
    }

    /// Recordings under the synthesis, where they have loaded (`wait` for tools and tests):
    /// for an impact ice shattering, an electric arc, a fire whoomp, stone falling, a splash;
    /// for a cone or a beam a longer piece (an arc crackling, a torch's roar, steam, whispers)
    /// laid end to end for `secs`.
    pub fn recorded(
        mut self,
        look: &str,
        moment: Moment,
        secs: f32,
        recordings: &mut Recordings,
        wait: bool,
    ) -> Self {
        let (a, _) = Family::of(look);
        let (kind, span, rms) = match moment {
            Moment::Impact => (a.key().to_string(), 0.0, 0.18),
            Moment::Cone => (format!("{}_long", a.key()), 1.2, 0.1),
            Moment::Beam => (format!("{}_long", a.key()), secs.clamp(0.1, 6.0), 0.1),
            Moment::Fizzle => return self,
        };
        let all = cuts(&kind);
        if all.is_empty() {
            return self;
        }
        for (f, _) in &all {
            recordings.get(&f.path());
        }
        let mut at = 0.0;
        loop {
            let (file, mut cut) = all[self.rng.next_u32() as usize % all.len()];
            let rec = if wait {
                recordings.wait(&file.path(), 5.0)
            } else {
                recordings.loaded(&file.path())
            };
            let Some(rec) = rec else { return self };
            if span > 0.0 {
                cut.end = cut.end.min(cut.start + span - at + 0.25);
            }
            let pitch = self.rng.range(0.92, 1.08);
            let rms = rms * self.level.min(2.0) * self.rng.range(0.85, 1.1);
            let Some(take) = TakeSound::filtered(
                self.f.fs,
                &rec,
                cut,
                pitch,
                rms / cut.rms.max(1e-5),
                file.highpass_hz,
            ) else {
                return self;
            };
            let len = take.secs(self.f.fs);
            self.f.take(at, take);
            self.f.synth = 0.5;
            // Pieces overlap by their fades until the beam is over.
            at += (len - 0.2).max(0.3);
            if at >= span {
                return self;
            }
        }
    }
}

/// An impact of family `fam` into `f`, at `k` of full strength.
pub(crate) fn impact(f: &mut Foley, fam: Family, low: f32, rng: &mut Noise, k: f32) {
    let fs = f.fs;
    match fam {
        Family::Fire => {
            // The whoomp of air catching, then flames crackling out.
            f.burst(
                0.0,
                0.35,
                Biquad::lowpass(fs, 500.0 * low, 0.7),
                0.9 * k,
                0.15,
            );
            f.strike(
                0.0,
                0.01,
                0.6 * k,
                modes(fs, 55.0 * low, &[(1.0, 0.25, 1.0), (2.1, 0.15, 0.4)]),
            );
            let b = f.burst(
                0.05,
                0.9,
                Biquad::bandpass(fs, 2_500.0, 0.6),
                0.12 * k,
                0.05,
            );
            b.grains = 0.08;
            f.last(1.1);
        }
        Family::Frost => {
            // A crack, then shards tinkling down.
            let b = f.burst(0.0, 0.03, Biquad::bandpass(fs, 3_500.0, 0.7), 0.6 * k, 0.05);
            b.grains = 0.4;
            for _ in 0..14 {
                let at = rng.range(0.0, 0.5);
                let hz = rng.range(2_500.0, 8_000.0) * low;
                f.strike(
                    at,
                    0.0002,
                    rng.range(0.03, 0.09) * k,
                    modes(
                        fs,
                        hz,
                        &[(1.0, rng.range(0.1, 0.35), 1.0), (2.37, 0.1, 0.4)],
                    ),
                );
            }
            f.last(0.9);
        }
        Family::Storm => {
            // The crack of a close strike, its rumble rolling off, the air sizzling.
            f.burst(0.0, 0.008, Biquad::highpass(fs, 800.0, 0.7), 1.2 * k, 0.05);
            f.strike(
                0.0,
                0.002,
                0.5 * k,
                modes(fs, 70.0 * low, &[(1.0, 0.6, 1.0), (1.6, 0.4, 0.6)]),
            );
            let r = f.burst(
                0.01,
                1.4,
                Biquad::lowpass(fs, 220.0 * low, 0.7),
                1.2 * k,
                0.05,
            );
            r.wobble = 2.5;
            let s = f.burst(0.0, 0.5, Biquad::bandpass(fs, 4_000.0, 0.7), 0.15 * k, 0.05);
            s.grains = 0.15;
            f.last(1.6);
        }
        Family::Light => {
            // A bell-like strike in the chord, rising air.
            let hz = rng.range(520.0, 700.0) * low;
            f.strike(
                0.0,
                0.0008,
                0.25 * k,
                modes(
                    fs,
                    hz,
                    &[
                        (1.0, 1.5, 1.0),
                        (1.5, 1.2, 0.7),
                        (2.0, 1.0, 0.5),
                        (3.0, 0.6, 0.3),
                    ],
                ),
            );
            f.whoosh(0.0, 0.6, 800.0, 4_000.0, 0.08 * k);
            f.last(1.8);
        }
        Family::Shadow => {
            // A deep boom, then a hiss drawing back in.
            f.strike(
                0.0,
                0.015,
                0.9 * k,
                modes(fs, 38.0 * low, &[(1.0, 0.7, 1.0), (2.0, 0.4, 0.3)]),
            );
            f.burst(0.0, 0.2, Biquad::lowpass(fs, 300.0, 0.7), 0.6 * k, 0.1);
            let b = f.burst(0.1, 0.9, Biquad::bandpass(fs, 900.0, 1.5), 0.12 * k, 0.8);
            b.glide = Some((1_400.0, 500.0, 1.5));
            f.last(1.2);
        }
        Family::Stone => {
            f.strike(
                0.0,
                0.008,
                0.8 * k,
                modes(fs, 70.0 * low, &[(1.0, 0.2, 1.0), (2.4, 0.1, 0.5)]),
            );
            f.burst(0.0, 0.05, Biquad::lowpass(fs, 1_200.0, 0.7), 0.6 * k, 0.1);
            for _ in 0..10 {
                let at = rng.range(0.05, 0.8);
                let hz = rng.range(900.0, 3_000.0);
                f.strike(
                    at,
                    0.0005,
                    rng.range(0.04, 0.1) * k,
                    modes(fs, hz, &[(1.0, 0.05, 1.0), (1.8, 0.03, 0.5)]),
                );
            }
            let g = f.burst(0.03, 0.8, Biquad::bandpass(fs, 1_500.0, 0.6), 0.1 * k, 0.05);
            g.grains = 0.1;
            f.last(1.0);
        }
        Family::Water => {
            f.burst(0.0, 0.05, Biquad::lowpass(fs, 600.0, 0.7), 0.6 * k, 0.1);
            let s = f.burst(0.0, 0.5, Biquad::bandpass(fs, 1_800.0, 0.6), 0.25 * k, 0.05);
            s.grains = 0.1;
            let d = f.burst(0.2, 0.6, Biquad::bandpass(fs, 3_000.0, 0.8), 0.06 * k, 0.1);
            d.grains = 0.2;
            f.last(0.9);
        }
        Family::Air => {
            // A whump of air, no body to it, and the dust it threw pattering down.
            f.burst(
                0.0,
                0.3,
                Biquad::lowpass(fs, 320.0 * low, 0.7),
                1.5 * k,
                0.08,
            );
            f.whoosh(0.0, 0.8, 1_100.0 * low, 260.0 * low, 0.35 * k);
            let d = f.burst(0.15, 0.6, Biquad::bandpass(fs, 2_600.0, 0.6), 0.05 * k, 0.2);
            d.grains = 0.1;
            f.last(1.1);
        }
        Family::Arcane => {
            f.strike(
                0.0,
                0.012,
                0.6 * k,
                modes(fs, 80.0 * low, &[(1.0, 0.3, 1.0), (1.5, 0.2, 0.5)]),
            );
            f.whoosh(0.0, 0.5, 2_000.0, 400.0, 0.12 * k);
            let hz = rng.range(300.0, 500.0);
            f.strike(
                0.0,
                0.001,
                0.1 * k,
                modes(fs, hz, &[(1.0, 0.8, 1.0), (2.01, 0.6, 0.5)]),
            );
            f.last(1.0);
        }
    }
}

impl Sound for SpellBurst {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let mut n = self.f.fill(out);
        if self.bed_t < self.bed_len {
            let left = (self.bed_len - self.bed_t).min(out.len() as u32) as usize;
            if left > n {
                out[n..left].fill(0.0);
                n = left;
            }
            let fs = self.f.fs;
            let mut s = [0.0f32; 1];
            let fade = (0.15 * fs) as u32;
            for o in out[..n].iter_mut() {
                if self.bed_t >= self.bed_len {
                    break;
                }
                let t = self.bed_t;
                let env = (t.min(self.bed_len - t) as f32 / fade.max(1) as f32).min(1.0);
                let mut y = 0.0;
                for (bed, w) in &mut self.beds {
                    y += bed.next(fs, &mut self.rng, &mut s) * *w;
                }
                *o += (2.5 * y * self.level * env).tanh();
                self.bed_t += 1;
            }
        }
        n
    }
}

/// Recorded spell sounds (`assets/audio/spells.json`), by family.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/spells.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/spells.json: {e}");
                Vec::new()
            })
    })
}

pub(crate) fn cuts(kind: &str) -> Vec<(&'static TakeFile, Cut)> {
    takes()
        .iter()
        .filter(|f| f.species == kind)
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

struct Playing {
    id: VoiceId,
    look: SpellLook,
    last: DVec3,
}

/// A beam or a cone going on: magic's repeated cues for it are heard as one sound.
struct Stream {
    id: VoiceId,
    look: String,
    moment: Moment,
    /// Where it comes from (a beam's start, a cone's mouth), to know its next cue.
    from: DVec3,
    /// Heard until, s of game time.
    until: f64,
}

/// A repeated beam or cone cue within this far of a stream's start is the same stream, m.
const STREAM_JOIN_M: f64 = 2.0;
/// Carriers of one look and role this close together are heard as one voice (the motes
/// riding an enchanted blade, a ring of aura pieces), m.
const CARRIER_JOIN_M: f64 = 1.2;
/// Pieces of one wall of wind this close are one voice, m.
const AIR_WALL_JOIN_M: f64 = 6.0;
/// What magic names a gust while it breathes (`magic::wind`, `GustBreath`).
pub const GUST_NAME: &str = "Gust";
/// How far a gust is heard, m, and its size to the ear (a cone 8 m long is 2).
const GUST_REACH_M: f32 = 60.0;
const GUST_SCALE: f32 = 2.0;
/// An aura swung faster than this flares (a blade's swing), m/s; fully at this much more.
const SWING_FROM_MPS: f32 = 1.5;
const SWING_FULL_MPS: f32 = 5.0;
/// How much louder an aura's own sound comes at a full swing (x(1 + this)).
const SWING_FLARE: f32 = 1.6;

#[derive(Default)]
pub(crate) struct SpellState {
    playing: HashMap<Entity, Playing>,
    streams: Vec<Stream>,
}

/// Every spell carrier near the listener heard while it lasts, and every spell moment.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spell_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    carriers: Query<(Entity, &SpellLook, &GlobalTransform)>,
    mut moments: MessageReader<SpellCue>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<SpellState>,
) {
    let enabled = audio.is_running() && settings.spells;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let dt = time.delta_secs().max(1e-4);
    // The nearest carriers in reach.
    let mut near: Vec<(Entity, &SpellLook, DVec3, f64)> = carriers
        .iter()
        .filter(|(_, l, _)| !l.look.is_empty())
        .map(|(e, l, t)| (e, l, t.translation(), t.translation().distance(listener)))
        .filter(|(_, l, _, d)| *d < loudness(l.role, l.scale, l.power_j).1 as f64)
        .collect();
    near.sort_by(|a, b| a.3.total_cmp(&b.3));
    // Close carriers of one look are one voice: the one already heard keeps it.
    near.sort_by_key(|n| !state.playing.contains_key(&n.0));
    let mut joined: Vec<(Entity, &SpellLook, DVec3, f64)> = Vec::with_capacity(near.len());
    for n in near {
        // A wall of wind stands in pieces a metre and a half apart: a voice every few metres.
        let join = if n.1.role == SpellRole::Wall && Family::of(&n.1.look).0 == Family::Air {
            AIR_WALL_JOIN_M
        } else {
            CARRIER_JOIN_M
        };
        let same = |k: &(Entity, &SpellLook, DVec3, f64)| {
            k.1.look == n.1.look && k.1.role == n.1.role && k.2.distance(n.2) < join
        };
        if !joined.iter().any(same) {
            joined.push(n);
        }
    }
    let mut near = joined;
    near.sort_by(|a, b| a.3.total_cmp(&b.3));
    near.truncate(MAX_LOOPS);
    state.playing.retain(|e, p| {
        let keep = enabled
            && audio.is_playing(p.id)
            && near
                .iter()
                .any(|n| n.0 == *e && n.1.look == p.look.look && n.1.role == p.look.role);
        if !keep {
            audio.stop(p.id, 0.25);
        }
        keep
    });
    if enabled {
        for (e, look, at, _) in near {
            if let Some(p) = state.playing.get_mut(&e) {
                let speed = (at.distance(p.last) as f32 / dt).min(200.0);
                audio.set_param(p.id, "speed", speed);
                if p.look.scale != look.scale || p.look.power_j != look.power_j {
                    audio.set_param(
                        p.id,
                        "level",
                        loudness(look.role, look.scale, look.power_j).0,
                    );
                    p.look = look.clone();
                }
                p.last = at;
                continue;
            }
            let (_, reach) = loudness(look.role, look.scale, look.power_j);
            let sound = SpellSound::new(fs, look, audio.next_seed());
            let id = audio.play(
                sound,
                PlayOptions::at(at)
                    .follow(e)
                    .range(2.0, reach)
                    .reverb(0.35)
                    .fade_in(0.08),
            );
            if id.is_none() {
                continue;
            }
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: format!("spell.{}", Family::of(&look.look).0.key()),
                loudness: 0.5,
            });
            state.playing.insert(
                e,
                Playing {
                    id,
                    look: look.clone(),
                    last: at,
                },
            );
        }
    }
    let now = time.elapsed_secs_f64();
    state.streams.retain(|st| {
        let keep = enabled && now <= st.until && audio.is_playing(st.id);
        if !keep {
            audio.stop(st.id, 0.2);
        }
        keep
    });
    for cue in moments.read() {
        if !enabled {
            continue;
        }
        let from = match cue {
            SpellCue::Beam { from, .. } => *from,
            SpellCue::Cone { at, .. } => *at,
            _ => DVec3::ZERO,
        };
        let (at, look, moment, scale, secs) = match cue {
            SpellCue::Impact {
                at, look, scale, ..
            } => (*at, look, Moment::Impact, *scale, 0.0),
            SpellCue::Cone {
                at, look, range_m, ..
            } => (*at, look, Moment::Cone, range_m / 4.0, 0.0),
            SpellCue::Beam {
                from,
                to,
                look,
                secs,
                ..
            } => {
                // Heard along it, where it passes nearest.
                let d = *to - *from;
                let len = d.length().max(1e-6);
                let s = ((listener - *from).dot(d) / (len * len)).clamp(0.0, 1.0);
                (*from + d * s, look, Moment::Beam, 1.0, *secs)
            }
            SpellCue::Fizzle { at, look } => (*at, look, Moment::Fizzle, 0.5, 0.0),
            SpellCue::Mark { .. } => continue,
        };
        let (_, reach) = loudness(SpellRole::Bolt, scale, 0.0);
        let reach = reach * 1.5;
        if at.distance(listener) > reach as f64 {
            continue;
        }
        let stream = matches!(moment, Moment::Beam | Moment::Cone);
        // Seconds a beam or cone cue keeps its stream going.
        let hold = if moment == Moment::Cone {
            1.2
        } else {
            secs.max(0.05)
        } as f64
            + 0.05;
        if stream
            && let Some(st) = state.streams.iter_mut().find(|st| {
                st.moment == moment && st.look == *look && st.from.distance(from) < STREAM_JOIN_M
            })
        {
            st.until = st.until.max(now + hold);
            st.from = from;
            audio.set_position(st.id, at, Vec3::ZERO);
            continue;
        }
        let mut sound = SpellBurst::new(fs, look, moment, scale, secs, audio.next_seed()).recorded(
            look,
            moment,
            secs,
            &mut recordings,
            audio.is_offline(),
        );
        if stream {
            sound = sound.held();
        }
        let id = audio.play(sound, PlayOptions::at(at).range(3.0, reach).reverb(0.45));
        if stream && !id.is_none() {
            state.streams.push(Stream {
                id,
                look: look.clone(),
                moment,
                from,
                until: now + hold,
            });
        }
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: format!(
                    "spell.{}.{}",
                    Family::of(look).0.key(),
                    match moment {
                        Moment::Impact => "impact",
                        Moment::Cone => "cone",
                        Moment::Beam => "beam",
                        Moment::Fizzle => "fizzle",
                    }
                ),
                loudness: 0.8,
            });
        }
    }
}

/// A gust: magic shows its breath only as a picture (`wind.gust`), so it is heard from the
/// `Gust` it spawns at the caster's hands for the breath's moment.
pub(crate) fn gust_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    gusts: Query<(&Name, Option<&GlobalTransform>, &Transform), Added<Name>>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.spells {
        return;
    }
    let listener = audio.listener_position();
    for (name, g, t) in &gusts {
        if name.as_str() != GUST_NAME {
            continue;
        }
        let at = g.map(|g| g.translation()).unwrap_or(t.translation);
        if at.distance(listener) > GUST_REACH_M as f64 {
            continue;
        }
        let fs = audio.sample_rate();
        let sound = SpellBurst::new(fs, "wind", Moment::Cone, GUST_SCALE, 0.0, audio.next_seed());
        let id = audio.play(
            sound,
            PlayOptions::at(at).range(3.0, GUST_REACH_M).reverb(0.4),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "spell.air.gust".into(),
                loudness: 0.8,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn looks_are_heard_by_family_and_weaves_as_two() {
        assert_eq!(Family::of("fire"), (Family::Fire, None));
        assert_eq!(Family::of("frozen_veins"), (Family::Frost, None));
        assert_eq!(
            Family::of("black_flame"),
            (Family::Fire, Some(Family::Shadow))
        );
        assert_eq!(Family::of("steam"), (Family::Water, Some(Family::Fire)));
        assert_eq!(
            Family::of("acid_storm"),
            (Family::Water, Some(Family::Storm))
        );
        assert_eq!(Family::of("portal"), (Family::Arcane, None));
        assert_eq!(Family::of("heal"), (Family::Light, None));
        // Light alone (magic's light_art: Candle, Firefly, Daybreak) is its own look.
        assert_eq!(Family::of("lumen"), (Family::Light, None));
        // Magic's wind (wind_art): air, and a cyclone that took up a bolt is both.
        for l in [
            "wind",
            "whirl",
            "updraft",
            "windwall",
            "windride",
            "whirl_wet",
        ] {
            assert_eq!(Family::of(l), (Family::Air, None), "{l}");
        }
        assert_eq!(Family::of("whirl_fire"), (Family::Air, Some(Family::Fire)));
        assert_eq!(
            Family::of("whirl_storm"),
            (Family::Air, Some(Family::Storm))
        );
        assert_eq!(
            Family::of("whirl_frost"),
            (Family::Air, Some(Family::Frost))
        );
        assert_eq!(AirKind::of("whirl_fire", SpellRole::Field), AirKind::Whirl);
        assert_eq!(
            AirKind::of("updraft_wet", SpellRole::Field),
            AirKind::Updraft
        );
        assert_eq!(AirKind::of("windwall", SpellRole::Wall), AirKind::Wall);
        assert_eq!(AirKind::of("windride", SpellRole::Field), AirKind::Ride);
        assert_eq!(AirKind::of("wind", SpellRole::Charge), AirKind::Gust);
    }

    #[test]
    fn every_work_of_wind_is_heard_and_none_hums() {
        for (look, role) in [
            ("wind", SpellRole::Charge),
            ("whirl", SpellRole::Field),
            ("whirl_fire", SpellRole::Field),
            ("whirl_wet", SpellRole::Field),
            ("updraft", SpellRole::Field),
            ("windwall", SpellRole::Wall),
            ("windride", SpellRole::Field),
        ] {
            let l = SpellLook {
                look: look.into(),
                role,
                ..Default::default()
            };
            let x = render(&mut SpellSound::new(FS, &l, 3), 4.0);
            let level = rms(&x[48_000..]);
            let peak = x.iter().fold(0.0f32, |p, v| p.max(v.abs()));
            assert!(
                level > 0.02 && peak < 0.99,
                "{look} rms {level} peak {peak}"
            );
        }
        // A gust is a push and a rush, gone in a second and a half.
        let x = render(
            &mut SpellBurst::new(FS, "wind", Moment::Cone, 2.0, 0.0, 4),
            4.0,
        );
        let peak = x.iter().fold(0.0f32, |p, v| p.max(v.abs()));
        assert!(
            x.len() < (2.0 * FS) as usize && peak > 0.2 && peak < 1.0,
            "{peak}"
        );
    }

    #[test]
    fn every_family_loops_and_bursts() {
        for look in [
            "fire", "frost", "storm", "light", "shadow", "stone", "water", "steam", "force",
        ] {
            let l = SpellLook {
                look: look.into(),
                ..Default::default()
            };
            let x = render(&mut SpellSound::new(FS, &l, 1), 1.5);
            let level = rms(&x[24_000..]);
            assert!(level > 0.005 && level < 0.5, "{look} loop {level}");
            for m in [Moment::Impact, Moment::Cone, Moment::Beam, Moment::Fizzle] {
                let x = render(&mut SpellBurst::new(FS, look, m, 1.0, 1.0, 2), 4.0);
                assert!(x.len() < (3.0 * FS) as usize, "{look} {m:?} {}", x.len());
                let peak = x.iter().fold(0.0f32, |p, v| p.max(v.abs()));
                assert!(peak > 0.01 && peak < 1.0, "{look} {m:?} {peak}");
            }
        }
    }

    #[test]
    fn a_charge_swells_and_bigger_spells_are_louder_and_heard_further() {
        let l = SpellLook {
            look: "arcane".into(),
            role: SpellRole::Charge,
            ..Default::default()
        };
        let x = render(&mut SpellSound::new(FS, &l, 1), 2.0);
        assert!(rms(&x[72_000..]) > rms(&x[4_800..14_400]) * 2.0);
        let (a, ra) = loudness(SpellRole::Bolt, 1.0, 0.0);
        let (b, rb) = loudness(SpellRole::Bolt, 4.0, 0.0);
        assert!(b > a * 1.5 && rb > ra);
    }
}
