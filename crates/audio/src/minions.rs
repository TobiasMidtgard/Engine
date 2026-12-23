//! The magic system's summoned creatures heard (magic's `summon.rs`, `demons.rs`, `undead.rs`,
//! `dragon.rs`). They fought in silence: now each is heard by what it is made of.
//!
//! * **Coming**: a golem, a treant or the dead climb out of the floor, the earth breaking
//!   open round them (stone grinding up through it, roots tearing, bones rattling free).
//! * **Walking**: a golem's stone feet thud down heavily, a bone golem's rattle, a treant's
//!   are a log's knock and a trunk's creak, the dead click and clatter over the floor, a
//!   hellhound's paws drum at the trot with its stone claws ticking.
//! * **A hellgate** heaves up out of the ground, its rim catching fire; the fire roars over the
//!   membrane's slow deep churning while it stands, and it sucks shut with a whump as the stones
//!   fall in. A torch's bowl crackles on its pillar.
//! * **Being there**: an imp's bat wings beat (magic's `IMP_FLAP_HZ`); a hellhound's mane of
//!   flame roars softly round it and it growls now and then; a wisp hums in a soft chord, an
//!   elemental's shards in a low drone; the bone dragon's great wings beat slow while it flies.
//! * **Going**: a golem crumbles into rubble, the dead fall into a heap of bones, a treant
//!   splits and groans down, a demon flares and hisses away to ash, a wisp's chord falls and
//!   fades, an elemental's shards drop and tinkle.
//!
//! A creature is known by its name (magic names each one's root: "Summoned golem", "Imp", ...)
//! and heard from its movement. From recordings where there are takes (`stone_set`, `grit`,
//! `log_clunk`, `trunk_creak`, `paws`, `wood_split`, and `bone_rattle`, `wing_flap`,
//! `stone_grind`, `rock_crumble`, `earth_break` in `assets/audio/minions.json`), synthesized
//! otherwise.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::ambience::FireSound;
use crate::animal::AnimalCallSound;
use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// An imp's wingbeats a second (magic's `demons::IMP_FLAP_HZ`).
pub const IMP_FLAP_HZ: f32 = 5.5;
/// The bone dragon's, flying.
pub const DRAGON_FLAP_HZ: f32 = 1.1;
/// Walkers climb out of the floor for this long (magic's `RISE_SECS`, the dead's 1.2 s).
pub const RISE_S: f64 = 1.8;
/// Heard within, m: steps and loops; a big creature's coming and going carries further.
pub const NEAR_M: f32 = 45.0;
pub const FAR_M: f32 = 90.0;

/// Recorded takes: `bone_rattle`, `wing_flap`, `stone_grind`, `rock_crumble`, `earth_break`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/minions.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/minions.json: {e}");
                Vec::new()
            })
    })
}

/// A summoned creature, by what it is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Golem,
    BoneGolem,
    Treant,
    Elemental,
    Wisp,
    Skeleton,
    Imp,
    Hellhound,
    BoneDragon,
    /// A pact's gate of horned stone with its churning membrane and rim of fire.
    Hellgate,
    /// A torch's bowl of fire on its pillar.
    Torch,
    /// One of the RPG barrow's dead, up from the bones in its alcove ("Barrow soldier …"):
    /// heard as a skeleton, but rising out of a heap of bones on stone, not out of the earth.
    BarrowDead,
}

impl Kind {
    /// A creature from the name magic gives its root.
    pub fn of_name(name: &str) -> Option<Self> {
        Some(match name {
            "Summoned golem" => Kind::Golem,
            "Bone golem" => Kind::BoneGolem,
            "Treant" => Kind::Treant,
            "Summoned elemental" => Kind::Elemental,
            "Summoned wisp" => Kind::Wisp,
            "Skeleton warrior" | "Skeletal mage" => Kind::Skeleton,
            "Imp" => Kind::Imp,
            "Hellhound" => Kind::Hellhound,
            "Bone dragon" => Kind::BoneDragon,
            "Hellgate" => Kind::Hellgate,
            "Torch bowl" => Kind::Torch,
            n if n.starts_with("Barrow soldier") => Kind::BarrowDead,
            _ => return None,
        })
    }

    /// It climbs out of the floor, and how deep it starts, m.
    fn rises(self) -> Option<f64> {
        match self {
            Kind::Golem | Kind::BoneGolem | Kind::Treant => Some(2.9),
            Kind::Skeleton => Some(1.95),
            _ => None,
        }
    }

    /// Ground covered from one footfall to the next, m (none: it does not walk).
    fn stride(self) -> Option<f64> {
        match self {
            Kind::Golem | Kind::BoneGolem | Kind::Treant => Some(0.75),
            Kind::Skeleton | Kind::BarrowDead => Some(0.6),
            Kind::Hellhound => Some(0.85),
            _ => None,
        }
    }

    fn big(self) -> bool {
        matches!(
            self,
            Kind::Golem | Kind::BoneGolem | Kind::Treant | Kind::BoneDragon | Kind::Hellgate
        )
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Golem => "golem",
            Kind::BoneGolem => "bone_golem",
            Kind::Treant => "treant",
            Kind::Elemental => "elemental",
            Kind::Wisp => "wisp",
            Kind::Skeleton => "skeleton",
            Kind::Imp => "imp",
            Kind::Hellhound => "hellhound",
            Kind::BoneDragon => "bone_dragon",
            Kind::Hellgate => "hellgate",
            Kind::Torch => "torch",
            Kind::BarrowDead => "barrow_dead",
        }
    }
}

/// A moment of a creature's life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Rise,
    Step,
    /// One beat of the bone dragon's wings.
    Flap,
    Death,
}

/// Rock knocked on rock: a golem's foot, rubble settling.
fn rock(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.004,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.06, 1.0), (2.1, 0.04, 0.6), (3.7, 0.025, 0.3)],
        ),
    );
}

/// A heavy foot or body landing: a low thud.
fn thud(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.008,
        force,
        modes(fs, hz, &[(1.0, 0.09, 1.0), (2.4, 0.04, 0.3)]),
    );
    f.burst(
        at,
        0.05,
        Biquad::lowpass(fs, 300.0, 0.7),
        0.3 * force,
        0.005,
    );
}

/// Bone on bone: dry, hollow, quick.
fn bones(f: &mut Foley, rec: &mut Rec, at: f32, n: usize, rng: &mut Noise, max_s: f32) {
    if rec.take(f, "bone_rattle", at, 0.04, max_s) {
        return;
    }
    let fs = f.fs;
    let mut t = at;
    for _ in 0..n {
        f.strike(
            t,
            0.0015,
            rng.range(0.15, 0.4),
            modes(
                fs,
                rng.range(900.0, 1_900.0),
                &[(1.0, 0.03, 1.0), (2.7, 0.015, 0.4)],
            ),
        );
        t += rng.range(0.02, 0.07);
    }
}

/// Earth breaking open as something climbs out of it.
fn earth(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise, len: f32) {
    if !rec.take(f, "earth_break", at, 0.05, len) {
        let fs = f.fs;
        let s = f.burst(at, len, Biquad::lowpass(fs, 700.0, 0.7), 0.15, 0.2);
        s.grains = 0.3;
        s.wobble = 0.3;
    }
    // Clods and grit falling back off it.
    if !rec.take(f, "grit", at + len * 0.5, 0.02, len * 0.6) {
        for _ in 0..rng.range(4.0, 9.0) as usize {
            let t = at + rng.range(0.2, len);
            rock(f, t, rng.range(500.0, 1_100.0), rng.range(0.05, 0.15));
        }
    }
}

/// One moment of a creature's.
pub(crate) fn moment_sound(
    fs: f32,
    kind: Kind,
    moment: Moment,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4d49_4e49));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4f4e_5321),
    };
    let len = match (kind, moment) {
        // ---- coming up out of the floor
        (Kind::Golem | Kind::BoneGolem | Kind::Treant | Kind::Skeleton, Moment::Rise) => {
            let secs = if kind == Kind::Skeleton { 1.2 } else { 1.8 };
            earth(&mut f, &mut rec, 0.0, &mut rng, secs);
            match kind {
                Kind::Golem => {
                    if !rec.take(&mut f, "stone_grind", 0.1, 0.05, secs) {
                        let s = f.burst(0.1, secs, Biquad::bandpass(fs, 220.0, 1.2), 0.12, 0.3);
                        s.grains = 0.5;
                    }
                }
                Kind::Treant => {
                    if !rec.take(&mut f, "trunk_creak", 0.3, 0.03, secs) {
                        let s = f.burst(0.3, 1.0, Biquad::bandpass(fs, 180.0, 3.0), 0.08, 0.2);
                        s.grains = 0.7;
                    }
                }
                _ => bones(&mut f, &mut rec, 0.4, 10, &mut rng, 1.0),
            }
            // Out, and its weight comes down on the floor.
            thud(&mut f, secs, if kind.big() { 55.0 } else { 110.0 }, 0.8);
            secs + 0.6
        }
        (Kind::BarrowDead, Moment::Rise) => {
            // The heap of bones in the alcove stirring, rattling together as it stands, a
            // blade and a shield dragged up off the stone, and its feet set down.
            bones(&mut f, &mut rec, 0.0, 6, &mut rng, 0.5);
            bones(&mut f, &mut rec, 0.45, 12, &mut rng, 0.8);
            let s = f.burst(0.6, 0.35, Biquad::bandpass(fs, 2_800.0, 1.5), 0.025, 0.08);
            s.glide = Some((2_200.0, 3_600.0, 1.5));
            rock(&mut f, 0.95, rng.range(380.0, 520.0), 0.25);
            bones(&mut f, &mut rec, 1.1, 5, &mut rng, 0.4);
            thud(&mut f, 1.3, 120.0, 0.5);
            thud(&mut f, 1.55, 110.0, 0.4);
            2.1
        }
        (Kind::Hellgate, Moment::Rise) => {
            // The horned stones heave up out of the ground and the fire catches round the rim.
            if !rec.take(&mut f, "stone_grind", 0.0, 0.06, 1.6) {
                let s = f.burst(0.0, 1.4, Biquad::bandpass(fs, 200.0, 1.2), 0.12, 0.3);
                s.grains = 0.5;
            }
            thud(&mut f, 0.0, 40.0, 1.0);
            rec.take(&mut f, "rock_crumble", 0.2, 0.03, 1.5);
            f.whoosh(0.9, 0.9, 150.0, 900.0, 0.15);
            2.2
        }
        (_, Moment::Rise) => 0.1,
        // ---- footfalls
        (Kind::Golem, Moment::Step) => {
            thud(&mut f, 0.0, rng.range(40.0, 60.0), 1.0);
            if !rec.take(&mut f, "stone_set", 0.0, 0.05, 0.5) {
                rock(&mut f, 0.0, rng.range(160.0, 240.0), 0.5);
            }
            if rng.chance(0.25) && !rec.take(&mut f, "stone_grind", 0.05, 0.025, 0.6) {
                let s = f.burst(0.05, 0.4, Biquad::bandpass(fs, 260.0, 1.2), 0.05, 0.1);
                s.grains = 0.5;
            }
            0.8
        }
        (Kind::BoneGolem, Moment::Step) => {
            thud(&mut f, 0.0, rng.range(55.0, 75.0), 0.8);
            bones(&mut f, &mut rec, 0.02, 4, &mut rng, 0.4);
            0.6
        }
        (Kind::Treant, Moment::Step) => {
            thud(&mut f, 0.0, rng.range(45.0, 65.0), 0.9);
            if !rec.take(&mut f, "log_clunk", 0.0, 0.03, 0.4) {
                rock(&mut f, 0.0, rng.range(300.0, 450.0), 0.3);
            }
            if rng.chance(0.3) {
                rec.take(&mut f, "trunk_creak", 0.1, 0.012, 0.8);
            }
            0.9
        }
        (Kind::Skeleton | Kind::BarrowDead, Moment::Step) => {
            // A foot bone clicking down, and the rest of it shaking with the step.
            f.strike(
                0.0,
                0.001,
                0.3,
                modes(
                    fs,
                    rng.range(1_100.0, 1_600.0),
                    &[(1.0, 0.025, 1.0), (2.3, 0.012, 0.4)],
                ),
            );
            if rng.chance(0.4) {
                bones(&mut f, &mut rec, 0.03, 3, &mut rng, 0.3);
            }
            0.4
        }
        (Kind::Hellhound, Moment::Step) => {
            // A diagonal pair of paws, and stone claws ticking.
            for k in 0..2 {
                let at = k as f32 * rng.range(0.03, 0.06);
                if !rec.take(&mut f, "paws", at, 0.02, 0.25) {
                    thud(&mut f, at, rng.range(90.0, 130.0), 0.3);
                }
                f.strike(
                    at + 0.01,
                    0.001,
                    0.12,
                    modes(fs, rng.range(2_400.0, 3_400.0), &[(1.0, 0.012, 1.0)]),
                );
            }
            0.35
        }
        (_, Moment::Step) => 0.1,
        // ---- the great wings: a slow heavy beat, the air pushed down
        (_, Moment::Flap) => {
            if !rec.take(&mut f, "wing_flap", 0.0, 0.06, 0.9) {
                f.whoosh(0.0, 0.5, 200.0, 700.0, 0.12);
            }
            let w = f.burst(0.1, 0.25, Biquad::lowpass(fs, 120.0, 0.7), 0.5, 0.08);
            w.wobble = 0.2;
            1.0
        }
        // ---- going
        (Kind::Golem, Moment::Death) => {
            if !rec.take(&mut f, "rock_crumble", 0.0, 0.045, 2.5) {
                let s = f.burst(0.0, 1.6, Biquad::lowpass(fs, 900.0, 0.7), 0.2, 0.02);
                s.grains = 0.4;
            }
            thud(&mut f, 0.05, 45.0, 1.0);
            for _ in 0..rng.range(6.0, 11.0) as usize {
                rock(
                    &mut f,
                    rng.range(0.1, 1.8),
                    rng.range(150.0, 500.0),
                    rng.range(0.2, 0.6),
                );
            }
            2.6
        }
        (Kind::BoneGolem | Kind::Skeleton | Kind::BarrowDead | Kind::BoneDragon, Moment::Death) => {
            let big = !matches!(kind, Kind::Skeleton | Kind::BarrowDead);
            if big {
                thud(&mut f, 0.0, 50.0, 1.0);
            }
            bones(&mut f, &mut rec, 0.05, 18, &mut rng, 1.6);
            if big {
                bones(&mut f, &mut rec, 0.5, 12, &mut rng, 1.2);
            }
            thud(&mut f, 0.35, if big { 70.0 } else { 140.0 }, 0.4);
            2.0
        }
        (Kind::Treant, Moment::Death) => {
            if !rec.take(&mut f, "wood_split", 0.0, 0.06, 1.0) {
                rock(&mut f, 0.0, 260.0, 1.0);
            }
            rec.take(&mut f, "trunk_creak", 0.15, 0.03, 1.4);
            thud(&mut f, 1.3, 45.0, 1.0);
            if !rec.take(&mut f, "log_clunk", 1.35, 0.03, 0.5) {
                rock(&mut f, 1.35, 350.0, 0.4);
            }
            2.3
        }
        (Kind::Imp | Kind::Hellhound, Moment::Death) => {
            // A flare of the fire in it, then a long hiss down to ash.
            f.whoosh(0.0, 0.5, 300.0, 1_400.0, 0.12);
            let s = f.burst(0.1, 1.4, Biquad::highpass(fs, 2_500.0, 0.7), 0.06, 0.05);
            s.grains = 0.15;
            if kind == Kind::Hellhound && !rec.take(&mut f, "grit", 0.3, 0.02, 1.0) {
                for _ in 0..6 {
                    rock(&mut f, rng.range(0.3, 1.2), rng.range(600.0, 1_200.0), 0.1);
                }
            }
            1.7
        }
        (Kind::Hellgate, Moment::Death) => {
            // The membrane sucked shut with a deep whump, the stones falling in.
            f.whoosh(0.0, 0.7, 900.0, 90.0, 0.2);
            thud(&mut f, 0.6, 38.0, 1.0);
            if !rec.take(&mut f, "rock_crumble", 0.65, 0.06, 2.0) {
                for _ in 0..8 {
                    rock(
                        &mut f,
                        rng.range(0.65, 2.0),
                        rng.range(150.0, 400.0),
                        rng.range(0.3, 0.6),
                    );
                }
            }
            2.8
        }
        (Kind::Torch, Moment::Death) => {
            // Put out: a soft breath of flame.
            f.whoosh(0.0, 0.35, 900.0, 300.0, 0.04);
            0.5
        }
        (Kind::Wisp, Moment::Death) => {
            // Its chord falling and fading.
            for (k, hz) in [880.0, 1_320.0, 1_760.0].into_iter().enumerate() {
                f.strike(
                    k as f32 * 0.08,
                    0.002,
                    0.15,
                    modes(fs, hz * rng.range(0.98, 1.02), &[(1.0, 0.9, 1.0)]),
                );
            }
            f.whoosh(0.0, 1.2, 2_400.0, 500.0, 0.03);
            1.8
        }
        (Kind::Elemental, Moment::Death) => {
            thud(&mut f, 0.0, 80.0, 0.6);
            for _ in 0..12 {
                f.strike(
                    rng.range(0.05, 0.9),
                    0.001,
                    rng.range(0.08, 0.25),
                    modes(
                        fs,
                        rng.range(2_000.0, 4_500.0),
                        &[(1.0, 0.12, 1.0), (2.6, 0.06, 0.4)],
                    ),
                );
            }
            1.4
        }
    };
    f.last(len);
    f
}

/// Wings beating: each downstroke a push of air through membrane or feathers, the large
/// ones with a deep whump. `amount` (param) 0..1 eases the beats in and out.
pub struct Wings {
    fs: f32,
    hz: f32,
    phase: f32,
    amount: f32,
    target: f32,
    rng: Noise,
    air: Biquad,
    whump: Biquad,
    big: bool,
    gain: f32,
}

impl Wings {
    pub fn new(fs: f32, hz: f32, big: bool, seed: u64) -> Self {
        let (fc, q) = if big { (420.0, 0.6) } else { (1_300.0, 0.8) };
        Self {
            fs,
            hz,
            phase: 0.0,
            amount: 0.0,
            target: 1.0,
            rng: Noise::new(seed | 1),
            air: Biquad::bandpass(fs, fc, q),
            whump: Biquad::lowpass(fs, 140.0, 0.7),
            big,
            gain: 1.0,
        }
    }
}

impl Sound for Wings {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "amount" {
            self.target = value.clamp(0.0, 1.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let ease = 1.0 - (-1.0 / (0.3 * self.fs)).exp();
        for o in out.iter_mut() {
            self.amount += (self.target - self.amount) * ease;
            let before = self.phase;
            self.phase = (self.phase + self.hz / self.fs).fract();
            if self.phase < before {
                // A new beat, a little stronger or weaker than the last.
                self.gain = self.rng.range(0.75, 1.15);
            }
            // The downstroke is the first 40% of the beat, loudest in its middle.
            let p = self.phase / 0.4;
            let env = if p < 1.0 {
                (p * std::f32::consts::PI).sin()
            } else {
                0.0
            };
            let n = self.rng.white();
            let mut s = self.air.process(n) * env * 0.5;
            if self.big {
                s += self.whump.process(n) * env * 2.5;
            }
            *o = s * self.amount * self.gain;
        }
        out.len()
    }
}

/// A soft held chord (a wisp) or a low drone with a shimmer (an elemental's shards), slowly
/// breathing.
pub struct Hum {
    fs: f32,
    partials: Vec<(f32, f32, f32)>,
    t: f32,
    rng: Noise,
    shimmer: Biquad,
    shimmer_amp: f32,
}

impl Hum {
    pub fn wisp(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            partials: vec![
                (660.0, 0.0, 0.05),
                (990.0, 1.3, 0.035),
                (1_320.0, 2.1, 0.025),
                (1_985.0, 0.4, 0.012),
            ],
            t: 0.0,
            rng: Noise::new(seed | 1),
            shimmer: Biquad::bandpass(fs, 6_000.0, 2.0),
            shimmer_amp: 0.01,
        }
    }

    pub fn elemental(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            partials: vec![(82.0, 0.0, 0.08), (123.5, 0.7, 0.04), (165.0, 1.9, 0.03)],
            t: 0.0,
            rng: Noise::new(seed | 1),
            shimmer: Biquad::bandpass(fs, 3_200.0, 3.0),
            shimmer_amp: 0.04,
        }
    }
}

impl Sound for Hum {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        for o in out.iter_mut() {
            self.t += dt;
            let mut s = 0.0;
            for (i, &(hz, ph, amp)) in self.partials.iter().enumerate() {
                // Each partial breathes at its own slow rate.
                let lfo = 0.65 + 0.35 * (TAU * (0.21 + 0.07 * i as f32) * self.t + ph).sin();
                s += (TAU * hz * self.t + ph).sin() * amp * lfo;
            }
            let sparkle =
                self.shimmer.process(self.rng.white()) * (0.5 + 0.5 * (TAU * 0.37 * self.t).sin());
            *o = s + sparkle * self.shimmer_amp;
        }
        self.t %= 1_000.0;
        out.len()
    }
}

/// A hellgate: a big fire's roar round the rim over the membrane's slow deep churning.
pub struct Churn {
    fire: FireSound,
    rng: Noise,
    low: Biquad,
    gurgle: Biquad,
    t: f32,
    fs: f32,
    buf: Vec<f32>,
}

impl Churn {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut fire = FireSound::new(fs, seed);
        fire.set_param("size", 12.0);
        Self {
            fire,
            rng: Noise::new(seed ^ 0x4348_5552),
            low: Biquad::lowpass(fs, 110.0, 0.8),
            gurgle: Biquad::bandpass(fs, 320.0, 2.0),
            t: 0.0,
            fs,
            buf: Vec::new(),
        }
    }
}

impl Sound for Churn {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        self.buf.resize(out.len(), 0.0);
        self.fire.fill(&mut self.buf);
        let dt = 1.0 / self.fs;
        for (o, fire) in out.iter_mut().zip(&self.buf) {
            self.t += dt;
            let n = self.rng.white();
            // Swelling and sinking, never quite still.
            let swell = 0.6 + 0.4 * (TAU * 0.13 * self.t).sin() * (TAU * 0.31 * self.t).cos();
            let gurgle = self.gurgle.process(n) * (0.5 + 0.5 * (TAU * 2.7 * self.t).sin()).powi(3);
            *o = fire * 0.6 + self.low.process(n) * 1.6 * swell + gurgle * 0.08;
        }
        self.t %= 1_000.0;
        out.len()
    }
}

struct Tracked {
    kind: Kind,
    last: Option<DVec3>,
    born: f64,
    ground_y: Option<f64>,
    walked: f64,
    loop_voice: VoiceId,
    growl_at: f64,
    next_flap: f64,
}

/// The summoned creatures being heard.
#[derive(Resource, Default)]
pub struct Minions {
    tracked: HashMap<Entity, Tracked>,
    last_now: Option<f64>,
    played: u64,
}

impl Minions {
    fn seed(&mut self) -> u64 {
        self.played += 1;
        0x4d49_0000 ^ self.played.wrapping_mul(0x9e37_79b9_7f4a_7c15)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn minion_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    named: Query<(Entity, &Name), Added<Name>>,
    bodies: Query<(&GlobalTransform, &Transform)>,
    mut state: ResMut<Minions>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !audio.is_running() || !settings.minions {
        for t in st.tracked.values_mut() {
            if !t.loop_voice.is_none() {
                audio.stop(t.loop_voice, 0.2);
                t.loop_voice = VoiceId::NONE;
            }
        }
        return;
    }
    let now = time.elapsed_secs_f64();
    let dt = st.last_now.map_or(0.0, |l| (now - l).max(0.0));
    st.last_now = Some(now);
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, name) in &named {
        if let Some(kind) = Kind::of_name(name.as_str()) {
            st.tracked.insert(
                e,
                Tracked {
                    kind,
                    last: None,
                    born: now,
                    ground_y: None,
                    walked: 0.0,
                    loop_voice: VoiceId::NONE,
                    growl_at: now + 2.0,
                    next_flap: now,
                },
            );
        }
    }
    let mut moments: Vec<(Entity, Kind, Moment, DVec3)> = Vec::new();
    let mut gone = Vec::new();
    let mut growls: Vec<(Entity, DVec3)> = Vec::new();
    for (&e, t) in st.tracked.iter_mut() {
        let Ok((at, local)) = bodies.get(e) else {
            // Fallen (or its time up): heard where it last was.
            if let Some(p) = t.last {
                moments.push((e, t.kind, Moment::Death, p));
            }
            if !t.loop_voice.is_none() {
                audio.stop(t.loop_voice, 0.3);
            }
            gone.push(e);
            continue;
        };
        let Some(last) = t.last else {
            // First seen where it is (its own transform: the world one may not be worked out
            // yet), a walker still down in the floor.
            let p = local.translation;
            t.last = Some(p);
            let floor = p.y + t.kind.rises().unwrap_or(0.0);
            t.ground_y = Some(floor);
            if t.kind == Kind::BarrowDead {
                // Spawned standing (its root at the hips): up from the bones under it.
                moments.push((e, t.kind, Moment::Rise, p - DVec3::Y * 0.6));
            } else if t.kind.rises().is_some() || t.kind == Kind::Hellgate {
                moments.push((e, t.kind, Moment::Rise, DVec3::new(p.x, floor, p.z)));
            }
            continue;
        };
        let p = at.translation();
        t.last = Some(p);
        let d = p.distance(ears);
        let step = p - last;
        let flat = DVec3::new(step.x, 0.0, step.z).length();
        let (speed, climb) = if dt > 0.0 {
            (flat / dt, step.y / dt)
        } else {
            (0.0, 0.0)
        };
        // Footfalls from the ground it covers, once it is out of the floor.
        if let Some(stride) = t.kind.stride()
            && now - t.born > RISE_S
            && speed > 0.25
            && speed < 30.0
        {
            t.walked += flat;
            if t.walked >= stride {
                t.walked -= stride;
                moments.push((e, t.kind, Moment::Step, p));
            }
        }
        // What it sounds like while it is there.
        let loops = matches!(
            t.kind,
            Kind::Imp
                | Kind::Hellhound
                | Kind::Wisp
                | Kind::Elemental
                | Kind::Hellgate
                | Kind::Torch
        );
        if loops {
            let reach = match t.kind {
                Kind::Hellgate => NEAR_M,
                Kind::Torch => NEAR_M * 0.3,
                _ => NEAR_M * 0.6,
            };
            if t.loop_voice.is_none() && d < reach as f64 {
                st.played += 1;
                let seed = 0x4c4f_4f50 ^ st.played.wrapping_mul(0x9e37_79b9);
                let (sound, gain): (Box<dyn Sound>, f32) = match t.kind {
                    Kind::Imp => (Box::new(Wings::new(fs, IMP_FLAP_HZ, false, seed)), -6.0),
                    Kind::Hellhound => {
                        let mut fire = FireSound::new(fs, seed);
                        fire.set_param("size", 3.0);
                        (Box::new(fire), -4.0)
                    }
                    Kind::Wisp => (Box::new(Hum::wisp(fs, seed)), -8.0),
                    Kind::Hellgate => (Box::new(Churn::new(fs, seed)), 0.0),
                    Kind::Torch => {
                        let mut fire = FireSound::new(fs, seed);
                        fire.set_param("size", 0.6);
                        (Box::new(fire), -2.0)
                    }
                    _ => (Box::new(Hum::elemental(fs, seed)), -4.0),
                };
                t.loop_voice = audio.play_boxed(
                    sound,
                    PlayOptions::at(p)
                        .range(1.0, reach)
                        .gain_db(gain)
                        .reverb(0.25)
                        .follow(e),
                );
            } else if !t.loop_voice.is_none() && d > reach as f64 + 5.0 {
                audio.stop(t.loop_voice, 0.5);
                t.loop_voice = VoiceId::NONE;
            }
        }
        // The dragon's wings beat only while it flies: going at speed, or climbing.
        if t.kind == Kind::BoneDragon && (speed > 3.0 || climb > 0.8) {
            if now >= t.next_flap {
                let jitter = Noise::new(e.to_bits() ^ now.to_bits()).range(0.92, 1.08);
                t.next_flap = now + f64::from(jitter / DRAGON_FLAP_HZ);
                moments.push((e, t.kind, Moment::Flap, p));
            }
        } else {
            t.next_flap = now;
        }
        if t.kind == Kind::Hellhound && now >= t.growl_at {
            let mut rng = Noise::new(e.to_bits() ^ now.to_bits());
            t.growl_at = now + f64::from(rng.range(3.5, 8.0));
            if d < NEAR_M as f64 * 0.6 {
                growls.push((e, p));
            }
        }
    }
    for e in gone {
        st.tracked.remove(&e);
    }
    for (e, p) in growls {
        // A deep, rough growl: a dog's, lower.
        let seed = st.seed();
        let id = audio.play_boxed(
            Box::new(AnimalCallSound::new(fs, "dog", "growl", 0.6, 1.35, seed)),
            PlayOptions::at(p + DVec3::Y * 0.6)
                .range(1.0, NEAR_M * 0.6)
                .gain_db(-9.0)
                .reverb(0.25)
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: "minion.hellhound.growl".into(),
                loudness: 0.2,
            });
        }
    }
    for (who, kind, moment, at) in moments {
        let reach = match moment {
            Moment::Step if !kind.big() => NEAR_M * 0.6,
            Moment::Step => NEAR_M,
            Moment::Flap | Moment::Rise | Moment::Death => FAR_M,
        };
        if at.distance(ears) > reach as f64 {
            continue;
        }
        let seed = st.seed();
        let f = moment_sound(fs, kind, moment, seed, &mut recordings, wait);
        let gain = match (moment, kind.big()) {
            // The barrow's dead walk on their own boots too (the NPC module's footfalls): the
            // bones are only the clatter over them, and a whole hall of them rises at once.
            (Moment::Step, _) if kind == Kind::BarrowDead => -12.0,
            (Moment::Rise, _) if kind == Kind::BarrowDead => -8.0,
            (Moment::Step, true) => -2.0,
            (Moment::Step, false) => 0.0,
            (Moment::Flap, _) => 3.0,
            (_, true) => -1.0,
            (_, false) => -4.0,
        };
        let mut opts = PlayOptions::at(at + DVec3::Y * 0.1)
            .range(1.5, reach)
            .gain_db(gain)
            .reverb(0.3);
        if matches!(moment, Moment::Step | Moment::Flap) {
            opts = opts.follow(who);
        }
        let id = audio.play_boxed(Box::new(f), opts);
        if !id.is_none() {
            let m = match moment {
                Moment::Rise => "rise",
                Moment::Step => "step",
                Moment::Flap => "flap",
                Moment::Death => "death",
            };
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: format!("minion.{}.{m}", kind.name()),
                loudness: if moment == Moment::Step { 0.15 } else { 0.4 },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    #[test]
    fn creatures_are_known_by_the_names_magic_gives_them() {
        assert_eq!(Kind::of_name("Summoned golem"), Some(Kind::Golem));
        assert_eq!(Kind::of_name("Skeletal mage"), Some(Kind::Skeleton));
        assert_eq!(Kind::of_name("Imp"), Some(Kind::Imp));
        assert_eq!(Kind::of_name("Minion piece"), None);
        assert_eq!(Kind::of_name("Fallen"), None);
        assert_eq!(Kind::of_name("Barrow soldier 7"), Some(Kind::BarrowDead));
        assert_eq!(Kind::of_name("Barrow back door"), None);
        assert!(Kind::Golem.rises().is_some() && Kind::Imp.rises().is_none());
        assert!(Kind::Hellhound.stride().is_some() && Kind::Wisp.stride().is_none());
    }

    #[test]
    fn every_moment_is_heard_and_none_clip() {
        let mut rec = Recordings::default();
        let kinds = [
            Kind::Golem,
            Kind::BoneGolem,
            Kind::Treant,
            Kind::Elemental,
            Kind::Wisp,
            Kind::Skeleton,
            Kind::Imp,
            Kind::Hellhound,
            Kind::BoneDragon,
            Kind::Hellgate,
            Kind::Torch,
            Kind::BarrowDead,
        ];
        for k in kinds {
            let mut ms = vec![Moment::Death];
            if k == Kind::BoneDragon {
                ms.push(Moment::Flap);
            }
            if k.rises().is_some() || matches!(k, Kind::Hellgate | Kind::BarrowDead) {
                ms.push(Moment::Rise);
            }
            if k.stride().is_some() {
                ms.push(Moment::Step);
            }
            for m in ms {
                let mut f = moment_sound(FS, k, m, 3, &mut rec, false);
                let mut buf = vec![0.0f32; (3.0 * FS) as usize];
                let n = f.fill(&mut buf);
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.01 && peak < 0.99, "{k:?} {m:?} {peak}");
            }
        }
    }

    #[test]
    fn wings_beat_at_their_rate_and_the_hums_are_soft() {
        let mut w = Wings::new(FS, IMP_FLAP_HZ, false, 1);
        let mut buf = vec![0.0f32; FS as usize];
        w.fill(&mut buf);
        // Loud and quiet halves of each beat: the envelope is there.
        let peak = buf.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(peak > 0.01 && peak < 0.9, "{peak}");
        for mut h in [Hum::wisp(FS, 1), Hum::elemental(FS, 2)] {
            h.fill(&mut buf);
            let peak = buf.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.5, "{peak}");
        }
    }
}
