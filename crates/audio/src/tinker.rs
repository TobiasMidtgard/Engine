//! Tinkering (the RPG's `tinkering.rs`): traps, bells, noisemakers, powder charges and
//! clockwork decoys set down, sprung and let go, and locks built. From its story words, each
//! with item `item.<id>`:
//!
//! * **Set** (`device_set`, the device the target): a snare's cord drawn tight and its peg
//!   knocked in; a spring trap's iron set down, its jaws forced open against the spring and the
//!   catch clicking home; a cage set down and its door propped up on a creaking hinge; a
//!   tripwire strung with a thin twang and its bell's tinkle; a smoke mine's pot pressed into
//!   the ground; a noisemaker or a decoy wound with a key's ratchet; a powder charge's keg set
//!   down and its fuse struck alight, the fuse then fizzing until it blows (the blast itself is
//!   the world's impulse, `systems.rs`). A noisemaker set and waiting ticks faintly.
//! * **Sprung** (`device_sprung`, the body caught the target): a snare's noose whipping tight
//!   and the bent sapling thrashing; a spring trap's iron jaws slamming shut with a clang and
//!   its chain rattling; a cage's door dropping shut with a latch; a smoke mine's plate clicking
//!   and popping (its cloud is the brews', `brews.rs`).
//! * **A bell rung** (`bell_rang`, at whoever crossed the wire): a small bell jangling.
//! * **A noisemaker going off** (`noisemaker`, the device the target): a wooden ratchet
//!   rattling for its eight seconds.
//! * **A clockwork decoy walking** (`decoy_walked`, the decoy the target): gears whirring and
//!   little wheels ticking while it walks, a cough out of it every five seconds.
//! * **A decoy running down** (`decoy_down`, where the walking decoy was last): its gears'
//!   whine sinking, the ticks coming slower and slower, the last turn of the spring and the
//!   clunk as it tips over.
//! * **Freed** (`freed`, the body let go): a spring trap's jaws prised apart, a cage's door
//!   creaked open, a snare's cord worked loose.
//! * **A lock blown** (`lock_blown`, the lock the target): the lock's iron clanking off.
//! * **A lock fitted** (`lock_fitted`, the door or chest the target): screws driven, then the
//!   bolt tried with a click.
//! * **Taken apart** (`taken_apart`, at the tinker): springs and gears tipped out onto the
//!   table.
//!
//! Recorded takes (a watchman's rattle, a handbell, a cough, hinges, chains, a gate's slam,
//! rope, pegs, a struck flint, a sizzle) play where they have loaded.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A noisemaker rattles this long, s (the RPG's devices.json `secs`).
pub const RATTLE_S: f64 = 8.0;
/// A decoy coughs this often, s (the RPG's `COUGH_EVERY_S`).
pub const COUGH_EVERY_S: f64 = 5.0;
/// A burning fuse is heard a stretch this long at a time, s.
const FUSE_STRETCH_S: f64 = 1.0;
/// A walking decoy's gears are heard a stretch this long at a time, s.
const WHIRR_STRETCH_S: f64 = 1.2;
/// A waiting noisemaker ticks this often, s.
const TICK_EVERY_S: f64 = 1.0;
/// Nothing keeps going longer than this, s (a fuse that never blew, a lost decoy).
const MOST_S: f64 = 120.0;

/// What a device is (the RPG's devices.json `type`, by its id).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Snare,
    SpringTrap,
    Cage,
    Bell,
    SmokeMine,
    Noisemaker,
    Charge,
    Decoy,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Snare,
        Kind::SpringTrap,
        Kind::Cage,
        Kind::Bell,
        Kind::SmokeMine,
        Kind::Noisemaker,
        Kind::Charge,
        Kind::Decoy,
    ];

    /// From a story's item, `item.<id>`.
    pub fn of(item: &str) -> Option<Kind> {
        Some(match item.strip_prefix("item.").unwrap_or(item) {
            "snare" => Kind::Snare,
            "spring_trap" => Kind::SpringTrap,
            "cage_trap" => Kind::Cage,
            "tripwire_bell" => Kind::Bell,
            "smoke_mine" => Kind::SmokeMine,
            "noisemaker" => Kind::Noisemaker,
            "powder_charge" => Kind::Charge,
            "clockwork_decoy" => Kind::Decoy,
            _ => return None,
        })
    }
}

/// A moment heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tinker {
    Set(Kind),
    Sprung(Kind),
    Bell,
    Freed(Kind),
    LockBlown,
    LockFitted,
    TakenApart,
    /// A stretch of a burning fuse.
    Fuse,
    /// The noisemaker's whole rattle.
    Rattle,
    /// A stretch of a decoy's gears.
    Whirr,
    /// The decoy's cough.
    Cough,
    /// A waiting noisemaker's tick.
    Tick,
    /// A decoy's spring running down: its gears slowing, the ticks coming further apart, the
    /// last turn and the clunk as it tips over.
    RunDown,
}

impl Tinker {
    pub fn cue(self) -> &'static str {
        match self {
            Tinker::Set(_) => "tinker.set",
            Tinker::Sprung(Kind::SpringTrap) => "tinker.sprung.spring_trap",
            Tinker::Sprung(_) => "tinker.sprung",
            Tinker::Bell => "tinker.bell",
            Tinker::Freed(_) => "tinker.freed",
            Tinker::LockBlown => "tinker.lock_blown",
            Tinker::LockFitted => "tinker.lock_fitted",
            Tinker::TakenApart => "tinker.taken_apart",
            Tinker::Fuse => "tinker.fuse",
            Tinker::Rattle => "tinker.rattle",
            Tinker::Whirr => "tinker.whirr",
            Tinker::Cough => "tinker.cough",
            Tinker::Tick => "tinker.tick",
            Tinker::RunDown => "tinker.run_down",
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Tinker::Rattle => 45.0,
            Tinker::Bell => 30.0,
            Tinker::Sprung(Kind::SpringTrap | Kind::Cage) | Tinker::LockBlown => 30.0,
            Tinker::Sprung(_) | Tinker::Cough => 22.0,
            Tinker::Whirr | Tinker::Fuse => 14.0,
            Tinker::Tick => 5.0,
            _ => 14.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Tinker::Sprung(Kind::SpringTrap) => 2.0,
            Tinker::Tick => 0.0,
            Tinker::Rattle => 2.0,
            Tinker::Set(_) | Tinker::Bell => 8.0,
            Tinker::Fuse | Tinker::Freed(_) => 6.0,
            _ => 4.0,
        }
    }

    /// Above the spot, m.
    fn height(self) -> f64 {
        match self {
            Tinker::Bell => 0.3,
            Tinker::Cough | Tinker::Rattle => 0.5,
            Tinker::LockFitted | Tinker::LockBlown | Tinker::TakenApart => 0.9,
            Tinker::Freed(_) => 0.3,
            _ => 0.15,
        }
    }
}

/// A short knock of iron: a set-down, a jaw shut.
pub(crate) fn iron(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    let hz = rng.range(380.0, 520.0);
    f.strike(
        at,
        0.0015,
        force,
        modes(
            fs,
            hz,
            &[
                (1.0, 0.35, 1.0),
                (2.76, 0.22, 0.6),
                (5.4, 0.12, 0.35),
                (8.9, 0.06, 0.2),
            ],
        ),
    );
}

/// A dull knock of wood.
fn wood(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.003,
        force,
        modes(
            fs,
            rng.range(180.0, 300.0),
            &[(1.0, 0.07, 1.0), (2.4, 0.04, 0.5), (4.1, 0.02, 0.25)],
        ),
    );
}

/// A tiny click of a catch or a pawl.
pub(crate) fn click(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        amp,
        modes(
            fs,
            rng.range(2_600.0, 3_800.0),
            &[(1.0, 0.012, 1.0), (1.7, 0.008, 0.5)],
        ),
    );
}

/// A spring stretched or let go: a metallic creak gliding.
pub(crate) fn spring(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let rate = rng.range(60.0, 110.0);
    f.squeal(
        at,
        (len * rate) as u32,
        rate,
        amp,
        modes(
            fs,
            rng.range(900.0, 1_300.0),
            &[(1.0, 0.06, 1.0), (2.3, 0.04, 0.5), (3.7, 0.03, 0.3)],
        ),
    );
}

/// A key wound: the ratchet's pawl ticking over, `n` turns.
fn wind(f: &mut Foley, rng: &mut Noise, at: f32, n: usize) {
    for k in 0..n {
        let t = at + k as f32 * rng.range(0.07, 0.1);
        click(f, rng, t, 0.05);
    }
}

/// A rope or cord drawn through the hand and pulled tight.
fn cord(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if !rec.take(f, "rope_tie", at, 0.02, 0.6) {
        let fs = f.fs;
        let b = f.burst(at, 0.35, Biquad::bandpass(fs, 1_800.0, 0.9), 0.03, 0.3);
        b.grains = 0.7;
        b.glide = Some((1_500.0, 2_400.0, 0.9));
        let _ = rng;
    }
}

/// A small bell's jangle, `n` strokes.
fn little_bell(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, n: usize, amp: f32) {
    if rec.take(f, "handbell", at, 0.03 * amp, 0.25 * n as f32 + 0.3) {
        return;
    }
    let fs = f.fs;
    let hz = rng.range(1_900.0, 2_400.0);
    for k in 0..n {
        f.strike(
            at + k as f32 * rng.range(0.08, 0.14),
            0.0004,
            0.06 * amp,
            modes(
                fs,
                hz * rng.range(0.99, 1.01),
                &[
                    (1.0, 0.7, 1.0),
                    (2.32, 0.45, 0.5),
                    (4.25, 0.25, 0.3),
                    (6.63, 0.12, 0.2),
                ],
            ),
        );
    }
}

/// One moment's sound and its length (s).
pub(crate) fn tinker_sound(
    fs: f32,
    what: Tinker,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5449_4e4b));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4445_5649),
    };
    let len = match what {
        Tinker::Set(kind) => match kind {
            Kind::Snare => {
                // The noose laid, the cord drawn tight, the peg knocked in twice.
                cord(&mut f, &mut rng, &mut rec, 0.0);
                for (k, at) in [0.8f32, 1.15].into_iter().enumerate() {
                    if !rec.take(&mut f, "peg", at, 0.03, 0.3) {
                        wood(&mut f, &mut rng, at, 0.1 + 0.04 * k as f32);
                    }
                }
                1.5
            }
            Kind::SpringTrap => {
                // The iron set down, the jaws forced open against the spring, the catch set.
                iron(&mut f, &mut rng, 0.0, 0.08);
                spring(&mut f, &mut rng, 0.35, 0.9, 0.035);
                click(&mut f, &mut rng, 1.3, 0.12);
                iron(&mut f, &mut rng, 1.32, 0.02);
                1.8
            }
            Kind::Cage => {
                if !rec.take(&mut f, "crate_down", 0.0, 0.04, 0.6) {
                    wood(&mut f, &mut rng, 0.0, 0.2);
                }
                if !rec.take(&mut f, "hinge", 0.5, 0.025, 0.9) {
                    spring(&mut f, &mut rng, 0.5, 0.6, 0.02);
                }
                wood(&mut f, &mut rng, 1.35, 0.06);
                click(&mut f, &mut rng, 1.38, 0.06);
                1.8
            }
            Kind::Bell => {
                // The wire strung taut and plucked, the bell's tinkle as it is hung.
                let hz = rng.range(520.0, 700.0);
                f.strike(
                    0.3,
                    0.0005,
                    0.05,
                    modes(
                        fs,
                        hz,
                        &[(1.0, 0.5, 1.0), (2.0, 0.35, 0.4), (3.0, 0.2, 0.2)],
                    ),
                );
                little_bell(&mut f, &mut rng, &mut rec, 0.8, 2, 0.35);
                1.6
            }
            Kind::SmokeMine => {
                if !rec.take(&mut f, "pots", 0.0, 0.025, 0.4) {
                    wood(&mut f, &mut rng, 0.0, 0.08);
                }
                let b = f.burst(0.2, 0.35, Biquad::bandpass(fs, 2_000.0, 0.8), 0.03, 0.2);
                b.grains = 0.8;
                click(&mut f, &mut rng, 0.7, 0.06);
                1.0
            }
            Kind::Noisemaker => {
                wood(&mut f, &mut rng, 0.0, 0.1);
                wind(&mut f, &mut rng, 0.35, 7);
                1.2
            }
            Kind::Charge => {
                // The keg set down, then a flint struck and the fuse catching.
                if !rec.take(&mut f, "barrel", 0.0, 0.03, 0.5) {
                    wood(&mut f, &mut rng, 0.0, 0.2);
                }
                if !rec.take(&mut f, "wick_light", 0.7, 0.03, 0.8) {
                    click(&mut f, &mut rng, 0.7, 0.1);
                    click(&mut f, &mut rng, 0.85, 0.1);
                }
                let b = f.burst(1.0, 0.5, Biquad::highpass(fs, 2_500.0, 0.7), 0.04, 0.1);
                b.grains = 0.9;
                1.5
            }
            Kind::Decoy => {
                iron(&mut f, &mut rng, 0.0, 0.03);
                wind(&mut f, &mut rng, 0.3, 10);
                1.4
            }
        },
        Tinker::Sprung(kind) => match kind {
            Kind::Snare => {
                // The bent sapling let go: a whip of air, the noose rasping tight, leaves.
                let b = f.burst(0.0, 0.25, Biquad::bandpass(fs, 900.0, 0.8), 0.12, 0.4);
                b.glide = Some((600.0, 1_800.0, 0.8));
                cord(&mut f, &mut rng, &mut rec, 0.12);
                if !rec.take(&mut f, "bush", 0.2, 0.03, 0.8) {
                    let b = f.burst(0.2, 0.6, Biquad::bandpass(fs, 3_000.0, 0.6), 0.04, 0.1);
                    b.grains = 0.9;
                }
                1.0
            }
            Kind::SpringTrap => {
                // The jaws slam shut, ringing, and the chain jerks taut.
                iron(&mut f, &mut rng, 0.0, 0.5);
                iron(&mut f, &mut rng, 0.004, 0.3);
                spring(&mut f, &mut rng, 0.0, 0.12, 0.05);
                if !rec.take(&mut f, "gate_chain", 0.12, 0.03, 0.6) {
                    for k in 0..5 {
                        iron(&mut f, &mut rng, 0.12 + k as f32 * 0.05, 0.03);
                    }
                }
                1.2
            }
            Kind::Cage => {
                if !rec.take(&mut f, "gate_slam", 0.0, 0.05, 0.9) {
                    wood(&mut f, &mut rng, 0.0, 0.35);
                    iron(&mut f, &mut rng, 0.01, 0.06);
                }
                click(&mut f, &mut rng, 0.25, 0.1);
                1.1
            }
            Kind::SmokeMine => {
                click(&mut f, &mut rng, 0.0, 0.1);
                let b = f.burst(0.08, 0.12, Biquad::lowpass(fs, 500.0, 0.7), 0.4, 0.05);
                b.grains = 0.2;
                0.5
            }
            // Only traps spring; these go off their own ways.
            _ => {
                click(&mut f, &mut rng, 0.0, 0.08);
                0.3
            }
        },
        Tinker::Bell => {
            little_bell(&mut f, &mut rng, &mut rec, 0.0, 5, 1.0);
            1.4
        }
        Tinker::Freed(kind) => match kind {
            Kind::SpringTrap => {
                spring(&mut f, &mut rng, 0.0, 0.9, 0.04);
                iron(&mut f, &mut rng, 0.95, 0.06);
                1.4
            }
            Kind::Cage => {
                click(&mut f, &mut rng, 0.0, 0.08);
                if !rec.take(&mut f, "hinge", 0.2, 0.025, 0.9) {
                    spring(&mut f, &mut rng, 0.2, 0.7, 0.02);
                }
                1.2
            }
            _ => {
                cord(&mut f, &mut rng, &mut rec, 0.0);
                0.7
            }
        },
        Tinker::LockBlown => {
            iron(&mut f, &mut rng, 0.0, 0.15);
            for k in 0..4 {
                let at = 0.25 + k as f32 * rng.range(0.07, 0.15);
                click(&mut f, &mut rng, at, 0.07);
            }
            1.0
        }
        Tinker::LockFitted => {
            for k in 0..3 {
                let at = k as f32 * 0.45;
                if !rec.take(&mut f, "hammer_nail", at, 0.025, 0.35) {
                    iron(&mut f, &mut rng, at, 0.04);
                }
            }
            if !rec.take(&mut f, "lock", 1.6, 0.03, 0.6) {
                click(&mut f, &mut rng, 1.6, 0.12);
                click(&mut f, &mut rng, 1.75, 0.08);
            }
            2.2
        }
        Tinker::TakenApart => {
            // Springs and gears tipped out onto the table.
            let mut at = 0.0;
            for _ in 0..rng.range(9.0, 13.0) as usize {
                at += rng.range(0.03, 0.1);
                f.strike(
                    at,
                    0.0004,
                    rng.range(0.03, 0.08),
                    modes(
                        fs,
                        rng.range(2_200.0, 4_200.0),
                        &[(1.0, 0.06, 1.0), (2.7, 0.03, 0.4)],
                    ),
                );
            }
            spring(&mut f, &mut rng, at + 0.1, 0.25, 0.02);
            wood(&mut f, &mut rng, at + 0.2, 0.05);
            at + 0.6
        }
        Tinker::Fuse => {
            if !rec.take(&mut f, "sizzle", 0.0, 0.012, FUSE_STRETCH_S as f32) {
                let b = f.burst(
                    0.0,
                    FUSE_STRETCH_S as f32,
                    Biquad::highpass(fs, 3_000.0, 0.7),
                    0.025,
                    0.05,
                );
                b.grains = 0.85;
                b.wobble = 6.0;
            }
            // A spark spitting now and then.
            for _ in 0..2 {
                let at = rng.range(0.1, 0.9);
                click(&mut f, &mut rng, at, 0.04);
            }
            FUSE_STRETCH_S as f32
        }
        Tinker::Rattle => {
            // A watchman's ratchet swung, a turn after a turn.
            let mut at = 0.0;
            while at < RATTLE_S as f32 - 0.3 {
                if !rec.take(&mut f, "rattle", at, 0.05, 0.7) {
                    let rate = rng.range(16.0, 22.0);
                    for k in 0..(0.6 * rate) as usize {
                        wood(&mut f, &mut rng, at + k as f32 / rate, 0.06);
                    }
                }
                at += rng.range(0.55, 0.7);
            }
            RATTLE_S as f32
        }
        Tinker::Whirr => {
            let len = WHIRR_STRETCH_S as f32;
            let b = f.burst(0.0, len, Biquad::bandpass(fs, 2_600.0, 1.5), 0.012, 0.1);
            b.wobble = 24.0;
            b.grains = 0.3;
            // Its little wheels and the escapement ticking.
            let mut at = 0.03;
            while at < len {
                click(&mut f, &mut rng, at, 0.025);
                at += rng.range(0.11, 0.14);
            }
            len
        }
        Tinker::Cough => {
            if !rec.take(&mut f, "cough", 0.0, 0.03, 0.9) {
                let b = f.burst(0.0, 0.25, Biquad::bandpass(fs, 600.0, 0.6), 0.15, 0.05);
                b.grains = 0.2;
            }
            1.0
        }
        Tinker::Tick => {
            click(&mut f, &mut rng, 0.0, 0.03);
            0.2
        }
        Tinker::RunDown => {
            // The gears' whine sinking as the spring gives out, in three fading stretches.
            for (k, (from, to)) in [(2_600.0, 1_900.0), (1_900.0, 1_200.0), (1_200.0, 700.0)]
                .into_iter()
                .enumerate()
            {
                let at = k as f32 * 0.5;
                let b = f.burst(
                    at,
                    0.6,
                    Biquad::bandpass(fs, from, 1.5),
                    0.012 * (1.0 - 0.3 * k as f32),
                    0.15,
                );
                b.wobble = 24.0 - 7.0 * k as f32;
                b.grains = 0.3;
                b.glide = Some((from, to, 1.5));
            }
            // The escapement ticking slower and slower, a last stagger of a step.
            let mut at = 0.03;
            let mut every = 0.12;
            while at < 1.75 {
                click(&mut f, &mut rng, at, 0.03 - 0.009 * at);
                at += every;
                every *= 1.16;
            }
            // The last turn of the spring, and over it goes.
            spring(&mut f, &mut rng, 1.8, 0.12, 0.012);
            wood(&mut f, &mut rng, 2.0, 0.09);
            iron(&mut f, &mut rng, 2.02, 0.025);
            click(&mut f, &mut rng, 2.12, 0.02);
            2.3
        }
    };
    f.last(len + 0.3);
    (f, len)
}

/// Something heard over and over while it lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Going {
    /// A charge's fuse, until the charge is gone.
    Fuse,
    /// A noisemaker waiting to go off.
    Waiting,
    /// A decoy walking.
    Walking,
}

#[derive(Clone, Copy, Debug)]
struct Run {
    going: Going,
    since: f64,
    next: f64,
    next_cough: f64,
    /// Where it was last seen.
    at: Option<DVec3>,
}

/// A walking decoy gone and the RPG's word that one ran down are the same within this, s.
const RUN_DOWN_PAIR_S: f64 = 0.6;

/// Devices going.
#[derive(Resource, Default)]
pub struct Tinkering {
    runs: HashMap<Entity, Run>,
    /// Walking decoys just gone (where, when), and `decoy_down` words just told (when).
    gone: Vec<(DVec3, f64)>,
    downs: Vec<f64>,
    played: u64,
    /// Hands that set a spring trap (`false`) or wound a decoy or noisemaker (`true`), when.
    set_by: HashMap<Entity, (f64, bool)>,
}

impl Tinkering {
    /// Whether these hands' trap (or decoy) was just heard set.
    pub(crate) fn set_by(&self, who: Entity, decoy: bool, now: f64) -> bool {
        self.set_by
            .get(&who)
            .is_some_and(|&(t, d)| d == decoy && now - t < 1.0)
    }
}

/// Tinkering heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tinker_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Tinkering>,
    snaring: Res<crate::snared::Snaring>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.set_by.retain(|_, (t, _)| now - *t < 1.0);
    let pos = |e: Option<Entity>| e.and_then(|e| places.get(e).ok().map(|t| t.translation()));
    let mut moments: Vec<(DVec3, Tinker, Option<Entity>)> = Vec::new();
    for ev in stories.read() {
        let kind = Kind::of(&ev.item);
        let (who, what) = match (ev.kind.as_str(), kind) {
            ("device_set", Some(k)) => {
                if let Some(d) = ev.target {
                    let going = match k {
                        Kind::Charge => Some(Going::Fuse),
                        Kind::Noisemaker => Some(Going::Waiting),
                        _ => None,
                    };
                    if let Some(going) = going {
                        st.runs.insert(
                            d,
                            Run {
                                going,
                                since: now,
                                next: now + 1.4,
                                next_cough: f64::INFINITY,
                                at: None,
                            },
                        );
                    }
                }
                // A trap laid or a decoy wound by a clip: its works are the clip's.
                let decoy = matches!(k, Kind::Decoy | Kind::Noisemaker);
                if (decoy || k == Kind::SpringTrap)
                    && let Some(a) = ev.actor
                {
                    let laid = snaring
                        .laying
                        .get(&a)
                        .is_some_and(|&(t, d)| d == decoy && now - t < crate::snared::SAME_SET_S);
                    if laid {
                        continue;
                    }
                    st.set_by.insert(a, (now, decoy));
                }
                (ev.target.or(ev.actor), Tinker::Set(k))
            }
            ("device_sprung", Some(k)) => (ev.target, Tinker::Sprung(k)),
            ("bell_rang", _) => (ev.target, Tinker::Bell),
            ("noisemaker", _) => {
                if let Some(d) = ev.target {
                    st.runs.remove(&d);
                }
                (ev.target, Tinker::Rattle)
            }
            ("decoy_walked", _) => {
                if let Some(d) = ev.target {
                    st.runs.insert(
                        d,
                        Run {
                            going: Going::Walking,
                            since: now,
                            next: now,
                            next_cough: now + 0.5,
                            at: None,
                        },
                    );
                }
                continue;
            }
            ("freed", Some(k)) => (ev.actor, Tinker::Freed(k)),
            ("lock_blown", _) => (ev.target, Tinker::LockBlown),
            ("lock_fitted", _) => (ev.target.or(ev.actor), Tinker::LockFitted),
            ("taken_apart", _) => (ev.actor, Tinker::TakenApart),
            ("decoy_down", _) => {
                st.downs.push(now);
                continue;
            }
            _ => continue,
        };
        if let Some(p) = pos(who) {
            moments.push((p, what, who));
        }
    }
    // What is going: its next stretch, while it is there.
    let gone = &mut st.gone;
    st.runs.retain(|e, r| {
        let here = places.contains(*e);
        if !here
            && r.going == Going::Walking
            && let Some(at) = r.at
        {
            gone.push((at, now));
        }
        here && now - r.since < MOST_S
    });
    // A decoy run down (or smashed): its gears give out where it last walked.
    st.gone.retain(|g| now - g.1 < RUN_DOWN_PAIR_S);
    st.downs.retain(|d| now - d < RUN_DOWN_PAIR_S);
    while !st.gone.is_empty() && !st.downs.is_empty() {
        let (p, _) = st.gone.remove(0);
        st.downs.remove(0);
        moments.push((p, Tinker::RunDown, None));
    }
    for (e, r) in st.runs.iter_mut() {
        let Some(p) = pos(Some(*e)) else { continue };
        r.at = Some(p);
        if now >= r.next {
            let (what, every) = match r.going {
                Going::Fuse => (Tinker::Fuse, FUSE_STRETCH_S),
                Going::Waiting => (Tinker::Tick, TICK_EVERY_S),
                Going::Walking => (Tinker::Whirr, WHIRR_STRETCH_S),
            };
            r.next = now + every;
            moments.push((p, what, Some(*e)));
        }
        if r.going == Going::Walking && now >= r.next_cough {
            r.next_cough = now + COUGH_EVERY_S;
            moments.push((p, Tinker::Cough, Some(*e)));
        }
    }
    if !audio.is_running() || !settings.tinkering {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    for (p, what, who) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x544b_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = tinker_sound(fs, what, seed, &mut recordings, wait);
        let at = p + DVec3::Y * what.height();
        let mut opts = PlayOptions::at(at)
            .range(1.0, what.reach())
            .gain_db(what.gain_db())
            .reverb(0.2);
        if let Some(e) = who {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(f), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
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
    fn every_tinkering_moment_sounds_ends_and_none_clip() {
        let mut rec = Recordings::default();
        let mut all = vec![
            Tinker::Bell,
            Tinker::LockBlown,
            Tinker::LockFitted,
            Tinker::TakenApart,
            Tinker::Fuse,
            Tinker::Rattle,
            Tinker::Whirr,
            Tinker::Cough,
            Tinker::Tick,
            Tinker::RunDown,
        ];
        for k in Kind::ALL {
            all.extend([Tinker::Set(k), Tinker::Sprung(k), Tinker::Freed(k)]);
        }
        for what in all {
            for seed in [3, 8, 21] {
                let (mut f, _) = tinker_sound(FS, what, seed, &mut rec, false);
                let mut buf = vec![0.0f32; (10.0 * FS) as usize];
                let n = f.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.002 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn devices_are_known_by_their_items() {
        assert_eq!(Kind::of("item.spring_trap"), Some(Kind::SpringTrap));
        assert_eq!(Kind::of("item.cage_trap"), Some(Kind::Cage));
        assert_eq!(Kind::of("item.padlock"), None);
    }
}
