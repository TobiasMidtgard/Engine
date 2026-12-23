//! Melee combat, heard: blows landing on flesh, cloth, padding, mail and plate, on shields and
//! on blades that parry, on wooden and stone things; swings that cut the air by what swings;
//! and the jingle of mail and the knock of a sheathed blade as people walk.
//!
//! Each hit is two sides layered, the way fighting games build them: the striker's own sound
//! (a blade's ring and tick, an axe head's chock, a mace's thud, a fist's slap) and the struck
//! side's (a body's punch and the wet of a cut, the cloth rip, the rings of mail settling, a
//! plate's inharmonic clang, a shield's hollow wooden boom, two blades ringing and scraping).
//! Everything is synthesized from resonators (modal synthesis) and filtered noise bursts, so
//! every blow differs a little; how hard it landed scales the level and the low end, a clean
//! cut gets a longer tear, a glancing edge on metal scrapes.
//!
//! What was struck comes from the combat events: a [`BodyHit`] names the body part and
//! whether a guard took it, [`MeleeContact`] names the striking item, and the struck body's
//! [`Appearance`] says what it wears there (`mail` shirts and coifs ring, `gambeson` thuds,
//! helms clang). Without a judge, the struck part is guessed from the blow's height. A blade
//! turned aside by a guard (a deflection, which deals no damage) is heard from the attacker's
//! [`AttackWindow`] snapping from its active phase into a cancel with no blow landed.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::animation::BodyRequest;
use engine_world::physics::Collider;
use engine_world::{
    Appearance, AttackPhase, AttackWindow, BodyHit, BodyZone, DamageEvent, DamageKind, Env,
    GroundContact, ItemClass, Loadout, MeleeContact, MeleeJudge,
};

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Noise, Resonator, soft_clip};
use crate::mixer::Sound;
use crate::recordings::Recordings;
use crate::systems::clock_for;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Overall level of a hit at strength 1 (relative to the shapes below).
const HIT_GAIN: f32 = 0.5;
/// Hits started per frame; a melee of twenty still sounds like one.
const MAX_HITS_PER_FRAME: usize = 8;
/// How far a blow carries, m.
const HIT_RANGE_M: f32 = 120.0;

/// How long a bite's snarl lasts, s: one rasp through the teeth, not a whole growl.
const SNARL_S: f32 = 0.7;

/// The first `secs` of a mono sound, faded out over its last `fade` seconds.
pub struct Clipped<S: Sound> {
    inner: S,
    at: u32,
    len: u32,
    fade: u32,
}

impl<S: Sound> Clipped<S> {
    pub fn new(inner: S, fs: f32, secs: f32, fade: f32) -> Self {
        let len = (secs * fs) as u32;
        Self {
            inner,
            at: 0,
            len,
            fade: ((fade * fs) as u32).clamp(1, len.max(1)),
        }
    }
}

impl<S: Sound> Sound for Clipped<S> {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let want = out.len().min((self.len - self.at) as usize);
        let n = self.inner.fill(&mut out[..want]);
        for (i, v) in out[..n].iter_mut().enumerate() {
            let left = self.len - (self.at + i as u32);
            *v *= (left as f32 / self.fade as f32).min(1.0);
        }
        self.at += n as u32;
        n
    }
}

/// What struck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Striker {
    Fist,
    Dagger,
    Blade,
    GreatBlade,
    Axe,
    GreatAxe,
    Mace,
    Spear,
    /// A shield's face or rim driven into someone.
    ShieldBash,
    Torch,
    Arrow,
    Bullet,
    /// A wolf's or a dog's jaws.
    Bite,
    /// A boar's tusks, a stag's antlers: a heavy head driven in.
    Tusk,
}

impl Striker {
    /// The striker for an item class and the blow's kind.
    pub fn of(item: ItemClass, kind: DamageKind) -> Self {
        match item {
            ItemClass::Dagger => Striker::Dagger,
            ItemClass::OneHandedBlade => Striker::Blade,
            ItemClass::TwoHandedBlade => Striker::GreatBlade,
            ItemClass::Axe => Striker::Axe,
            ItemClass::TwoHandedAxe => Striker::GreatAxe,
            ItemClass::Mace => Striker::Mace,
            ItemClass::Spear => Striker::Spear,
            ItemClass::Shield => Striker::ShieldBash,
            ItemClass::Torch | ItemClass::SpellFocus => Striker::Torch,
            ItemClass::Bow => Striker::Arrow,
            ItemClass::Firearm => Striker::Bullet,
            ItemClass::None => match kind {
                DamageKind::Slash => Striker::Blade,
                DamageKind::Pierce => Striker::Spear,
                DamageKind::Ballistic => Striker::Bullet,
                _ => Striker::Fist,
            },
        }
    }

    /// An animal's blow, from the body it asked for (`BodyRequest::kind`): a boar's or a
    /// deer's head, else jaws.
    pub fn animal(body: Option<&str>) -> Self {
        match body {
            Some("boar" | "deer") => Striker::Tusk,
            _ => Striker::Bite,
        }
    }

    /// Mass behind the blow, kg (the weapon, or the fist and forearm).
    pub fn mass_kg(self) -> f32 {
        match self {
            Striker::Fist => 0.8,
            Striker::Bite => 1.5,
            Striker::Tusk => 6.0,
            Striker::Dagger => 0.4,
            Striker::Blade => 1.2,
            Striker::GreatBlade => 2.4,
            Striker::Axe => 1.4,
            Striker::GreatAxe => 3.0,
            Striker::Mace => 1.8,
            Striker::Spear => 1.8,
            Striker::ShieldBash => 5.0,
            Striker::Torch => 0.8,
            Striker::Arrow => 0.06,
            Striker::Bullet => 0.03,
        }
    }

    /// A steel edge or point (rings, ticks and scrapes on metal).
    pub fn steel(self) -> bool {
        !matches!(
            self,
            Striker::Fist
                | Striker::ShieldBash
                | Striker::Torch
                | Striker::Arrow
                | Striker::Bite
                | Striker::Tusk
        )
    }

    /// The pitch the striking steel rings at, Hz (thin and short rings higher).
    fn ring_hz(self) -> f32 {
        match self {
            Striker::Dagger => 3_400.0,
            Striker::Blade => 2_300.0,
            Striker::GreatBlade => 1_700.0,
            Striker::Axe => 1_500.0,
            Striker::GreatAxe => 1_100.0,
            Striker::Mace => 900.0,
            Striker::Spear => 2_600.0,
            Striker::Bullet => 4_000.0,
            _ => 0.0,
        }
    }

    /// Long, thin blades ring on; heads on hafts (axes, maces) are damped by the wood.
    fn ring_t60(self) -> f32 {
        match self {
            Striker::Dagger => 0.25,
            Striker::Blade | Striker::Spear => 0.7,
            Striker::GreatBlade => 0.9,
            Striker::Axe | Striker::GreatAxe => 0.12,
            Striker::Mace => 0.1,
            _ => 0.05,
        }
    }

    /// Edged, so a clean blow cuts (tears cloth and flesh) rather than thumps.
    fn edged(self) -> bool {
        matches!(
            self,
            Striker::Dagger
                | Striker::Blade
                | Striker::GreatBlade
                | Striker::Axe
                | Striker::GreatAxe
                | Striker::Spear
                | Striker::Arrow
                | Striker::Tusk
        )
    }

    /// Name in cues (`melee.blade.mail`).
    pub fn name(self) -> &'static str {
        match self {
            Striker::Fist => "fist",
            Striker::Dagger => "dagger",
            Striker::Blade => "blade",
            Striker::GreatBlade => "greatblade",
            Striker::Axe => "axe",
            Striker::GreatAxe => "greataxe",
            Striker::Mace => "mace",
            Striker::Spear => "spear",
            Striker::ShieldBash => "shield",
            Striker::Torch => "torch",
            Striker::Arrow => "arrow",
            Striker::Bullet => "bullet",
            Striker::Bite => "bite",
            Striker::Tusk => "tusk",
        }
    }
}

/// What took the blow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Struck {
    /// Bare skin, or an animal's hide and fur.
    Flesh,
    /// A shirt, hood or trousers over flesh.
    Cloth,
    /// Quilted padding (a gambeson, a jack).
    Padded,
    /// Riveted rings over padding.
    Mail,
    /// Plate or a helm.
    Plate,
    /// A wooden shield with an iron boss.
    Shield,
    /// A blade or haft that parried.
    Steel,
    Wood,
    Stone,
    Metal,
}

impl Struck {
    pub fn name(self) -> &'static str {
        match self {
            Struck::Flesh => "flesh",
            Struck::Cloth => "cloth",
            Struck::Padded => "padded",
            Struck::Mail => "mail",
            Struck::Plate => "plate",
            Struck::Shield => "shield",
            Struck::Steel => "steel",
            Struck::Wood => "wood",
            Struck::Stone => "stone",
            Struck::Metal => "metal",
        }
    }

    /// What `look` wears on `zone`: helms and coifs on the head and neck, the top on the
    /// trunk and arms, the bottom on the legs. Hands are bare.
    pub fn worn(look: &Appearance, zone: BodyZone) -> Struck {
        use BodyZone::*;
        let of = |id: &str| -> Struck {
            let id = id.to_ascii_lowercase();
            if id.contains("helm") || id.contains("plate") || id.contains("cuirass") {
                Struck::Plate
            } else if id.contains("mail") || id.contains("coif") || id.contains("hauberk") {
                Struck::Mail
            } else if id.contains("gambeson")
                || id.contains("jack")
                || id.contains("brigandine")
                || id.contains("padded")
            {
                Struck::Padded
            } else if id.is_empty() || id == "none" {
                Struck::Flesh
            } else {
                Struck::Cloth
            }
        };
        match zone {
            Head => of(&look.headgear),
            Neck => match of(&look.headgear) {
                Struck::Plate if look.headgear.contains("open") => of(&look.outfit.top),
                s @ (Struck::Mail | Struck::Plate) => s,
                _ => of(&look.outfit.top),
            },
            Chest | Belly | UpperArmL | UpperArmR | ForearmL | ForearmR => {
                match of(&look.outfit.top) {
                    // A t-shirt leaves the forearms bare.
                    Struck::Cloth
                        if matches!(zone, ForearmL | ForearmR)
                            && look.outfit.top.contains("tshirt") =>
                    {
                        Struck::Flesh
                    }
                    s => s,
                }
            }
            HandL | HandR => Struck::Flesh,
            ThighL | ThighR | KneeL | KneeR | ShinL | ShinR => match of(&look.outfit.bottom) {
                Struck::Cloth
                    if matches!(zone, KneeL | KneeR | ShinL | ShinR)
                        && look.outfit.bottom.contains("shorts") =>
                {
                    Struck::Flesh
                }
                s => s,
            },
        }
    }

    /// A body zone from a point's height above the body's feet, m (when no judge names it).
    pub fn zone_at_height(h: f32) -> BodyZone {
        if h > 1.5 {
            BodyZone::Head
        } else if h > 1.4 {
            BodyZone::Neck
        } else if h > 1.15 {
            BodyZone::Chest
        } else if h > 0.9 {
            BodyZone::Belly
        } else if h > 0.6 {
            BodyZone::ThighR
        } else {
            BodyZone::ShinR
        }
    }

    /// A struck prop's material by its surface name.
    pub fn of_material(name: &str) -> Option<Struck> {
        let n = name.to_ascii_lowercase();
        if ["wood", "plank", "log", "bark", "timber", "barrel", "crate"]
            .iter()
            .any(|k| n.contains(k))
        {
            Some(Struck::Wood)
        } else if [
            "stone", "rock", "brick", "concrete", "granite", "cobble", "gravel",
        ]
        .iter()
        .any(|k| n.contains(k))
        {
            Some(Struck::Stone)
        } else if ["metal", "iron", "steel", "tin", "copper"]
            .iter()
            .any(|k| n.contains(k))
        {
            Some(Struck::Metal)
        } else {
            None
        }
    }
}

/// One blow, as the sound needs it.
#[derive(Debug, Clone, Copy)]
pub struct Blow {
    pub striker: Striker,
    pub struck: Struck,
    /// How hard, ~0.4 (a tap) .. 1 (a full swing) .. 1.8 (a heavy blow).
    pub strength: f32,
    /// 0..1: how clean the cut was (edge alignment, follow-through); low glances.
    pub clean: f32,
    pub kind: DamageKind,
}

impl Blow {
    pub fn new(striker: Striker, struck: Struck, strength: f32) -> Self {
        Self {
            striker,
            struck,
            strength,
            clean: 0.7,
            kind: if striker.edged() {
                DamageKind::Slash
            } else {
                DamageKind::Blunt
            },
        }
    }

    pub fn clean(mut self, clean: f32) -> Self {
        self.clean = clean.clamp(0.0, 1.0);
        self
    }

    pub fn kind(mut self, kind: DamageKind) -> Self {
        self.kind = kind;
        self
    }
}

/// A ringing mode struck at a moment.
#[derive(Clone, Copy)]
struct Mode {
    res: Resonator,
    amp: f32,
    at: u32,
}

/// A band of noise with an attack and an exponential fall: a thump's air, a cut's tear, a
/// scrape (with a moving band and stick-slip roughness).
#[derive(Clone, Copy)]
struct Burst {
    at: u32,
    attack: u32,
    len: u32,
    fall: f32,
    env: f32,
    amp: f32,
    filter: Biquad,
    /// Second filter in series (a high-pass under a band).
    shape: Option<Biquad>,
    /// Sweep of the band (start Hz, end Hz, Q) across `len`.
    sweep: Option<(f32, f32, f32)>,
    /// Stick-slip roughness 0..1: the amplitude chatters.
    grit: f32,
    chatter: f32,
}

/// A falling sine: the punch of a blow into a body.
#[derive(Clone, Copy, Default)]
struct Thump {
    amp: f32,
    f0: f32,
    f1: f32,
    glide: f32,
    fall: f32,
    phase: f32,
    env: f32,
    bend: f32,
}

/// A melee hit: modes, bursts, a thump and grains (the rings of mail settling), all started
/// at once or scheduled within the first few tens of milliseconds.
pub struct MeleeHitSound {
    fs: f32,
    rng: Noise,
    t: u32,
    len: u32,
    gain: f32,
    modes: Vec<Mode>,
    bursts: Vec<Burst>,
    thump: Thump,
    /// Mail rings: (sample, Hz, amplitude, t60), sorted by time; played on a small pool.
    grains: Vec<(u32, f32, f32, f32)>,
    next_grain: usize,
    pool: [Resonator; 8],
    pool_next: usize,
    blow: Blow,
    /// Recorded layers (`recorded`), each from a sample.
    takes: Vec<(u32, TakeSound)>,
    scratch: Vec<f32>,
}

impl MeleeHitSound {
    pub fn new(fs: f32, blow: Blow, seed: u64) -> Self {
        let mut s = Self {
            fs,
            rng: Noise::new(seed ^ 0x6d65_6c65),
            t: 0,
            len: 0,
            gain: HIT_GAIN * blow.strength.clamp(0.2, 2.0).powf(0.8),
            modes: Vec::new(),
            bursts: Vec::new(),
            thump: Thump::default(),
            grains: Vec::new(),
            next_grain: 0,
            pool: [Resonator::default(); 8],
            pool_next: 0,
            blow,
            takes: Vec::new(),
            scratch: Vec::new(),
        };
        s.build();
        s.len = s.len.max((0.1 * fs) as u32);
        s
    }

    pub fn blow(&self) -> Blow {
        self.blow
    }

    /// Length, s.
    pub fn secs(&self) -> f32 {
        self.len as f32 / self.fs
    }

    fn secs_to(&self, s: f32) -> u32 {
        (s.max(0.0) * self.fs) as u32
    }

    fn end_at(&mut self, s: f32) {
        self.len = self.len.max(self.secs_to(s));
    }

    fn vary(&mut self, x: f32, by: f32) -> f32 {
        x * self.rng.range(1.0 - by, 1.0 + by)
    }

    fn mode(&mut self, hz: f32, t60: f32, amp: f32, at_s: f32) {
        let hz = self.vary(hz, 0.03);
        let t60 = self.vary(t60, 0.15);
        let amp = self.vary(amp, 0.2);
        self.modes.push(Mode {
            res: Resonator::new(self.fs, hz, t60),
            amp,
            at: self.secs_to(at_s),
        });
        self.end_at(at_s + t60 * 0.8);
    }

    /// Modes in `ratios` of `base`, higher ones shorter and quieter.
    fn modes(&mut self, base: f32, ratios: &[f32], t60: f32, amp: f32, at_s: f32) {
        for (i, r) in ratios.iter().enumerate() {
            let a = amp / (1.0 + i as f32 * 0.35) * self.rng.range(0.5, 1.0);
            self.mode(base * r, t60 / r.sqrt(), a, at_s);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn burst(&mut self, at_s: f32, attack_s: f32, t60: f32, filter: Biquad, amp: f32) -> usize {
        let fs = self.fs;
        let t60 = self.vary(t60, 0.15);
        let amp = self.vary(amp, 0.2);
        self.bursts.push(Burst {
            at: self.secs_to(at_s),
            attack: self.secs_to(attack_s).max(1),
            len: self.secs_to(attack_s + t60),
            fall: crate::dsp::decay_coef(fs, t60),
            env: 0.0,
            amp,
            filter,
            shape: None,
            sweep: None,
            grit: 0.0,
            chatter: 1.0,
        });
        self.end_at(at_s + attack_s + t60);
        self.bursts.len() - 1
    }

    fn band(&mut self, hz: f32, q: f32) -> Biquad {
        let hz = self.vary(hz, 0.08);
        Biquad::bandpass(self.fs, hz, q)
    }

    /// A body's punch: a sine falling from `f0` toward `f1` Hz.
    fn punch(&mut self, f0: f32, f1: f32, t60: f32, amp: f32) {
        let fs = self.fs;
        self.thump = Thump {
            amp: self.vary(amp, 0.15),
            f0: self.vary(f0, 0.08),
            f1,
            glide: crate::dsp::decay_coef(fs, 0.05),
            fall: crate::dsp::decay_coef(fs, t60),
            phase: 0.0,
            env: 1.0,
            bend: 1.0,
        };
        self.end_at(t60 * 0.8);
    }

    /// The edge sliding along metal: a band sweeping down with chatter.
    fn scrape(&mut self, at_s: f32, secs: f32, from: f32, to: f32, amp: f32) {
        let i = self.burst(at_s, 0.01, secs, Biquad::bandpass(self.fs, from, 6.0), amp);
        let b = &mut self.bursts[i];
        b.sweep = Some((from, to, 6.0));
        b.grit = 0.7;
        b.shape = Some(Biquad::highpass(self.fs, 1_500.0, 0.7));
    }

    /// Mail rings settling after a blow: `count` tiny high rings, densest at first.
    fn rings(&mut self, count: usize, over_s: f32, amp: f32) {
        for _ in 0..count {
            let at = -self.rng.uniform().max(1e-4).ln() * over_s * 0.3;
            if at > over_s {
                continue;
            }
            let hz = self.rng.range(3_200.0, 9_500.0);
            let t60 = self.rng.range(0.015, 0.06);
            let a = amp * self.rng.range(0.3, 1.0) * (1.0 - at / over_s).max(0.2);
            self.grains.push((self.secs_to(at), hz, a, t60));
            self.end_at(at + t60);
        }
        self.grains.sort_by_key(|g| g.0);
    }

    /// The striker's own steel: a tick and a ring.
    fn steel_tick(&mut self, amp: f32, ring_t60_scale: f32) {
        let st = self.blow.striker;
        if !st.steel() {
            return;
        }
        let ring = st.ring_hz();
        let t60 = st.ring_t60() * ring_t60_scale;
        // A blade's bending modes are far from harmonic.
        self.modes(ring, &[1.0, 1.37, 1.83, 2.61], t60, amp, 0.0);
        let hp = Biquad::highpass(self.fs, 3_000.0, 0.7);
        self.burst(0.0, 0.0005, 0.006, hp, amp * 1.5);
    }

    /// Jaws closing on what they caught: the teeth snap, the head shakes and the grip tears
    /// cloth and skin; on mail or plate the teeth grate and clack.
    fn bite(&mut self, s: f32) {
        let b = self.blow;
        let fs = self.fs;
        // The snap: teeth meeting, twice (upper on lower, then the grip).
        let snap = self.band(2_900.0, 1.4);
        self.burst(0.0, 0.0004, 0.01, snap, 1.3);
        let snap = self.band(2_300.0, 1.4);
        self.burst(0.014, 0.0004, 0.008, snap, 0.7);
        // The head's weight behind it.
        self.punch(120.0, 60.0, 0.08, 0.18 * s.min(1.5));
        match b.struck {
            Struck::Flesh | Struck::Cloth => {
                let meat = self.band(420.0, 0.8);
                self.burst(0.006, 0.002, 0.06, meat, 2.2);
                // The shake: a wet tear in two pulls.
                for (k, at) in [0.03f32, 0.14].into_iter().enumerate() {
                    let wet = self.band(950.0, 1.1);
                    let i = self.burst(at, 0.01, 0.09, wet, 1.3 - 0.4 * k as f32);
                    self.bursts[i].grit = 0.55;
                    self.bursts[i].sweep = Some((1_300.0, 650.0, 1.1));
                    if b.struck == Struck::Cloth {
                        let rip = self.band(3_300.0, 0.9);
                        let i = self.burst(at + 0.01, 0.006, 0.12, rip, 0.9 - 0.3 * k as f32);
                        self.bursts[i].grit = 0.65;
                        self.bursts[i].sweep = Some((3_900.0, 2_400.0, 0.9));
                    }
                }
                // Crunch: small grains as the teeth sink in.
                let n = 3 + (self.rng.uniform() * 3.0) as usize;
                for k in 0..n {
                    let at = 0.01 + k as f32 * self.rng.range(0.006, 0.014);
                    let f = Biquad::bandpass(fs, self.rng.range(1_400.0, 2_800.0), 0.9);
                    self.burst(at, 0.0003, 0.006, f, 0.6);
                }
            }
            Struck::Padded => {
                let meat = self.band(300.0, 0.7);
                self.burst(0.006, 0.002, 0.05, meat, 1.6);
                let f = self.band(1_700.0, 1.0);
                let i = self.burst(0.03, 0.006, 0.1, f, 0.8);
                self.bursts[i].grit = 0.55;
            }
            Struck::Mail => {
                self.rings(14, 0.25, 0.08);
                let hp = Biquad::highpass(fs, 3_500.0, 0.7);
                let i = self.burst(0.02, 0.004, 0.08, hp, 0.6);
                self.bursts[i].grit = 0.85;
            }
            _ => {
                // Teeth on something hard: a clack and a grate.
                let f = self.band(2_100.0, 1.6);
                self.burst(0.004, 0.0003, 0.02, f, 1.1);
                let hp = Biquad::highpass(fs, 3_000.0, 0.7);
                let i = self.burst(0.02, 0.004, 0.05, hp, 0.4);
                self.bursts[i].grit = 0.8;
            }
        }
    }

    fn build(&mut self) {
        let b = self.blow;
        let st = b.striker;
        let mass = st.mass_kg();
        let heavy = (mass / 1.2).powf(0.25).clamp(0.6, 1.5);
        let s = b.strength.clamp(0.2, 2.0);
        let cut = st.edged() && b.kind != DamageKind::Blunt;
        let stab = matches!(b.kind, DamageKind::Pierce | DamageKind::Ballistic);
        let fs = self.fs;
        if st == Striker::Bite {
            self.bite(s);
            return;
        }
        match b.struck {
            Struck::Flesh | Struck::Cloth | Struck::Padded => {
                let padded = b.struck == Struck::Padded;
                // The punch into the body: lower for heavier blows.
                let f0 = 150.0 / heavy;
                let t60 = if padded { 0.09 } else { 0.13 };
                let body = match st {
                    Striker::Arrow | Striker::Bullet => 0.2,
                    Striker::Dagger => 0.22,
                    _ => 0.32,
                };
                self.punch(f0, 55.0 / heavy, t60, body * heavy.min(1.2));
                // The meat of it: a damped mid thud, and the smack on top.
                let meat = self.band(if padded { 260.0 } else { 380.0 }, 0.7);
                self.burst(0.0, 0.001, 0.06, meat, 3.5);
                let lp = Biquad::lowpass(fs, if padded { 600.0 } else { 1_200.0 }, 0.8);
                self.burst(0.0, 0.001, 0.035, lp, 1.0);
                let smack = self.band(if padded { 900.0 } else { 1_800.0 }, 0.8);
                self.burst(0.0, 0.0006, 0.02, smack, if padded { 0.6 } else { 1.1 });
                if b.struck == Struck::Cloth {
                    let f = self.band(2_400.0, 0.8);
                    self.burst(0.0, 0.002, 0.05, f, 0.8);
                }
                if b.struck == Struck::Flesh && st == Striker::Fist {
                    // Skin on skin.
                    let f = self.band(2_200.0, 0.9);
                    self.burst(0.0, 0.0008, 0.025, f, 1.0);
                }
                if cut && !padded {
                    // The cut: a wet tear, longer for a clean follow-through.
                    let clean = b.clean;
                    let wet = self.band(1_100.0, 1.2);
                    let at = 0.004;
                    let i = self.burst(at, 0.004, 0.06 + 0.1 * clean, wet, 1.4 + 0.9 * clean);
                    self.bursts[i].grit = 0.45;
                    self.bursts[i].sweep = Some((1_500.0, 700.0, 1.2));
                    let tear_hz = if b.struck == Struck::Cloth {
                        3_000.0
                    } else {
                        3_600.0
                    };
                    let tear = self.band(tear_hz, 0.9);
                    let i = self.burst(at, 0.003, 0.05 + 0.12 * clean, tear, 0.25 + 0.5 * clean);
                    self.bursts[i].grit = 0.3;
                    if stab {
                        // A point going in and out: a short suck.
                        let f = self.band(600.0, 1.4);
                        self.burst(0.05, 0.02, 0.07, f, 1.0);
                    }
                } else if cut && padded {
                    // An edge biting quilting: a dull rip.
                    let f = self.band(1_700.0, 1.0);
                    let i = self.burst(0.003, 0.004, 0.06 * (0.5 + b.clean), f, 0.8);
                    self.bursts[i].grit = 0.5;
                }
                // Bone: a heavy blunt or chopping blow cracks.
                if (s * mass > 2.6 && !cut) || (st == Striker::GreatAxe && s > 1.2) {
                    let n = 2 + (self.rng.uniform() * 3.0) as usize;
                    for k in 0..n {
                        let at = 0.003 + k as f32 * self.rng.range(0.003, 0.007);
                        let hp = Biquad::bandpass(fs, self.rng.range(1_500.0, 3_000.0), 0.8);
                        self.burst(at, 0.0003, 0.008, hp, 1.5);
                    }
                }
                self.steel_tick(0.03, 0.2);
            }
            Struck::Mail => {
                // Padding under the rings takes the punch.
                self.punch(130.0 / heavy, 55.0, 0.09, 0.28 * heavy.min(1.2));
                let meat = self.band(300.0, 0.7);
                self.burst(0.0, 0.001, 0.05, meat, 1.8);
                let lp = Biquad::lowpass(fs, 600.0, 0.8);
                self.burst(0.0, 0.002, 0.04, lp, 0.8);
                // Rings jingle and settle; a blade's edge grinds links.
                let count = (25.0 + 35.0 * s) as usize;
                self.rings(count, 0.3 + 0.1 * s, 0.11);
                let hp = Biquad::highpass(fs, 4_500.0, 0.7);
                let i = self.burst(0.0, 0.001, 0.03, hp, if cut { 1.0 } else { 0.6 });
                self.bursts[i].grit = 0.8;
                self.steel_tick(0.06, 0.5);
            }
            Struck::Plate | Struck::Metal => {
                let worn = b.struck == Struck::Plate;
                // A curved plate's inharmonic partials; a body under it damps them.
                let base = if st.steel() && st != Striker::Mace {
                    self.rng.range(850.0, 1_150.0)
                } else {
                    self.rng.range(550.0, 800.0)
                };
                let t60 = if worn { 0.45 } else { 0.9 };
                self.modes(
                    base,
                    &[1.0, 1.59, 2.14, 2.30, 2.65, 2.92, 3.50, 4.16],
                    t60,
                    0.17,
                    0.0,
                );
                if worn {
                    self.punch(120.0 / heavy, 60.0, 0.08, 0.35 * heavy.min(1.2));
                }
                let hp = Biquad::highpass(fs, 2_000.0, 0.7);
                self.burst(0.0, 0.0004, 0.01, hp, 0.6);
                self.steel_tick(0.08, 0.6);
                if cut && b.clean < 0.6 {
                    // The edge skids off: a scrape.
                    let secs = 0.08 + 0.12 * (1.0 - b.clean);
                    self.scrape(0.004, secs, 5_500.0, 2_600.0, 0.22);
                }
            }
            Struck::Shield => {
                // A wooden round's hollow boom, then the planks.
                let lp = Biquad::lowpass(fs, 800.0, 0.8);
                self.burst(0.0, 0.002, 0.05, lp, 1.5);
                let base = self.rng.range(120.0, 160.0);
                self.modes(base, &[1.0, 1.7, 2.9, 4.4, 6.8], 0.22, 0.33, 0.0);
                if st.edged() {
                    // An edge biting the face: a chock.
                    let f = self.band(1_600.0, 1.2);
                    self.burst(0.0, 0.0008, 0.03, f, 1.5);
                }
                if matches!(st, Striker::Mace | Striker::GreatAxe) || self.rng.chance(0.25) {
                    // The iron boss or rim catches it.
                    let base = self.rng.range(1_100.0, 1_400.0);
                    self.modes(base, &[1.0, 1.59, 2.14, 2.65], 0.35, 0.07, 0.0);
                }
                if s * mass > 3.0 {
                    // Splinters.
                    let n = 3 + (self.rng.uniform() * 4.0) as usize;
                    for _ in 0..n {
                        let at = self.rng.range(0.002, 0.04);
                        let f = Biquad::highpass(fs, 2_000.0, 0.7);
                        self.burst(at, 0.0003, 0.006, f, 0.8);
                    }
                }
                self.steel_tick(0.05, 0.5);
            }
            Struck::Steel => {
                // Two blades meet: both ring, bright and long, and one slides on the other.
                let hp = Biquad::highpass(fs, 2_500.0, 0.7);
                self.burst(0.0, 0.0003, 0.008, hp, 0.6);
                let base = self.rng.range(1_900.0, 2_500.0);
                self.modes(base, &[1.0, 1.31, 1.77, 2.43, 3.1], 1.0, 0.16, 0.0);
                // The parrying blade's low clang.
                let low = self.rng.range(520.0, 680.0);
                self.mode(low, 0.5, 0.08, 0.0);
                self.steel_tick(0.12, 1.0);
                let secs = 0.1 + 0.15 * (1.0 - b.clean);
                self.scrape(0.006, secs, 6_000.0, 3_000.0, 0.18);
            }
            Struck::Wood => {
                let lp = Biquad::lowpass(fs, 1_200.0, 0.8);
                self.burst(0.0, 0.001, 0.03, lp, 0.6);
                let base = self.rng.range(180.0, 260.0);
                self.modes(base, &[1.0, 1.9, 2.8, 4.6], 0.12, 0.3, 0.0);
                if st.edged() {
                    let f = self.band(1_300.0, 1.2);
                    self.burst(0.0, 0.0008, 0.035, f, 1.6);
                }
                self.steel_tick(0.05, 0.4);
            }
            Struck::Stone => {
                let click = self.band(2_500.0, 0.7);
                self.burst(0.0, 0.0003, 0.012, click, 1.0);
                let f = self.band(900.0, 0.8);
                let i = self.burst(0.002, 0.002, 0.05, f, 1.0);
                self.bursts[i].grit = 0.8;
                // Steel on stone rings high and grates.
                self.steel_tick(0.12, 0.8);
                if st.steel() {
                    self.scrape(0.003, 0.06, 4_500.0, 3_000.0, 0.2);
                }
            }
        }
    }
}

impl MeleeHitSound {
    /// Lays real recordings (`assets/audio/combat.json`) under the synthesis: blades
    /// clashing, a shield's face, punches into meat and the wet of a cut, chains for mail,
    /// struck steel for plate, an axe in wood. The synthesis is turned down under them.
    pub fn recorded(mut self, recordings: &mut Recordings, wait: bool) -> Self {
        let b = self.blow;
        let edged = b.striker.edged();
        let hard = b.strength.clamp(0.3, 1.4).powf(0.7);
        let mut layers: Vec<(&str, f32, f32)> = Vec::new();
        match b.struck {
            Struck::Steel => layers.push(("clash", 0.055, 0.9)),
            Struck::Shield => {
                layers.push(("shield", 0.045, 0.8));
                layers.push(("wood", 0.04, 0.5));
            }
            Struck::Wood => {
                if matches!(b.striker, Striker::Axe | Striker::GreatAxe) {
                    layers.push(("chop", 0.11, 0.7));
                } else {
                    layers.push(("wood", 0.07, 0.5));
                }
            }
            Struck::Plate | Struck::Metal => layers.push(("plate", 0.035, 0.9)),
            Struck::Mail => {
                layers.push(("rings", 0.03, 0.7));
                layers.push(("punch", 0.035, 0.4));
            }
            Struck::Flesh | Struck::Cloth | Struck::Padded => {
                let soft = if b.struck == Struck::Padded { 0.7 } else { 1.0 };
                layers.push(("punch", 0.07 * soft, 0.4));
                if edged
                    && b.clean > 0.4
                    && matches!(b.kind, DamageKind::Slash | DamageKind::Pierce)
                {
                    layers.push(("cut", 0.045 * b.clean, 0.5));
                }
            }
            Struck::Stone => {}
        }
        let mut rng = Noise::new(self.rng.next_u32() as u64 | 1);
        let mut played = false;
        for (species, rms, most) in layers {
            if let Some(t) = take(
                self.fs,
                species,
                rms * hard,
                most,
                recordings,
                wait,
                &mut rng,
            ) {
                let end = (t.secs(self.fs) * self.fs) as u32 + 1;
                self.len = self.len.max(end);
                self.takes.push((0, t));
                played = true;
            }
        }
        if played {
            self.gain *= 0.7;
        }
        self
    }
}

/// Recorded combat takes (`assets/audio/combat.json`), by species.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/combat.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/combat.json: {e}");
                Vec::new()
            })
    })
}

/// A recorded `species` take, `rms` loud and at most `most` s long (from the combat takes,
/// or the work takes for an axe in wood); none if it isn't loaded.
pub fn take(
    fs: f32,
    species: &str,
    rms: f32,
    most: f32,
    recordings: &mut Recordings,
    wait: bool,
    rng: &mut Noise,
) -> Option<TakeSound> {
    let all: Vec<(&'static TakeFile, Cut)> = takes()
        .iter()
        .chain(crate::work::takes().iter())
        .filter(|t| t.species == species)
        .flat_map(|t| t.cuts.iter().map(move |c| (t, *c)))
        .collect();
    if all.is_empty() {
        return None;
    }
    for (t, _) in &all {
        recordings.get(&t.path());
    }
    let (file, mut cut) = all[rng.next_u32() as usize % all.len()];
    let rec = if wait {
        recordings.wait(&file.path(), 5.0)
    } else {
        recordings.loaded(&file.path())
    }?;
    cut.end = cut.end.min(cut.start + most);
    TakeSound::filtered(
        fs,
        &rec,
        cut,
        rng.range(0.94, 1.06),
        (rms / cut.rms.max(1e-5)).min(10.0),
        file.highpass_hz,
    )
}

impl Sound for MeleeHitSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.synth(out);
        let t0 = self.t - n as u32;
        for (start, take) in &mut self.takes {
            let from = start.saturating_sub(t0) as usize;
            if from < n {
                self.scratch.clear();
                self.scratch.resize(n - from, 0.0);
                let got = take.fill(&mut self.scratch);
                for (o, v) in out[from..from + got].iter_mut().zip(&self.scratch) {
                    *o += v;
                }
            }
        }
        n
    }
}

impl MeleeHitSound {
    fn synth(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            let t = self.t;
            let mut y = 0.0;
            for m in &mut self.modes {
                let x = if t == m.at { 1.0 } else { 0.0 };
                if t >= m.at {
                    y += m.res.process(x) * m.amp;
                }
            }
            for b in &mut self.bursts {
                if t < b.at || t >= b.at + b.len {
                    continue;
                }
                let k = t - b.at;
                if k < b.attack {
                    b.env = (k + 1) as f32 / b.attack as f32;
                } else {
                    b.env *= b.fall;
                }
                if let Some((f0, f1, q)) = b.sweep
                    && k.is_multiple_of(32)
                {
                    let x = k as f32 / b.len.max(1) as f32;
                    b.filter.retune(Biquad::bandpass(fs, f0 + (f1 - f0) * x, q));
                }
                if b.grit > 0.0 && k.is_multiple_of(64) {
                    b.chatter = 1.0 - b.grit * self.rng.uniform();
                }
                let n = self.rng.white();
                let mut v = b.filter.process(n);
                if let Some(h) = &mut b.shape {
                    v = h.process(v);
                }
                y += v * b.env * b.amp * b.chatter;
            }
            if self.thump.env > 1e-4 {
                let th = &mut self.thump;
                let f = th.f1 + (th.f0 - th.f1) * th.bend;
                th.bend *= th.glide;
                th.phase += std::f32::consts::TAU * f / fs;
                if th.phase > std::f32::consts::TAU {
                    th.phase -= std::f32::consts::TAU;
                }
                // A short rise avoids a click.
                let rise = (t as f32 / (0.0015 * fs)).min(1.0);
                y += th.phase.sin() * th.env * th.amp * rise;
                th.env *= th.fall;
            }
            while self.next_grain < self.grains.len() && self.grains[self.next_grain].0 <= t {
                let (_, hz, a, t60) = self.grains[self.next_grain];
                let slot = self.pool_next % self.pool.len();
                self.pool[slot] = Resonator::new(fs, hz, t60);
                // The impulse goes in scaled by the grain's amplitude.
                self.pool[slot].process(a);
                self.pool_next += 1;
                self.next_grain += 1;
            }
            if self.pool_next > 0 {
                for r in &mut self.pool {
                    y += r.process(0.0);
                }
            }
            *o = soft_clip(y * self.gain);
            self.t += 1;
        }
        out.len()
    }
}

/// The air cut by a swing: a band of noise sweeping up and down with the swing's speed; a
/// thin blade adds a whistle, a heavy head a low push of air.
pub struct SwingSound {
    fs: f32,
    rng: Noise,
    t: u32,
    len: u32,
    peak_hz: f32,
    whistle: f32,
    push: f32,
    amp: f32,
    band: Biquad,
    tone: Biquad,
    low: Biquad,
    /// The made air turned down under a recording.
    synth: f32,
    /// The swing's own length (`len` may run on for a recording's tail), samples.
    swing: u32,
    /// A recorded swish (from its sample), and scratch for mixing it.
    takes: Vec<(u32, TakeSound)>,
    scratch: Vec<f32>,
    striker: Striker,
    strength: f32,
}

impl SwingSound {
    pub fn new(fs: f32, striker: Striker, secs: f32, strength: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x7377_696e);
        let mass = striker.mass_kg();
        let (peak, whistle, push) = match striker {
            Striker::Dagger => (2_600.0, 0.25, 0.0),
            Striker::Blade | Striker::Spear => (1_900.0, 0.35, 0.15),
            Striker::GreatBlade => (1_300.0, 0.3, 0.45),
            Striker::Axe | Striker::Mace => (900.0, 0.0, 0.5),
            Striker::GreatAxe => (650.0, 0.0, 0.8),
            Striker::ShieldBash => (500.0, 0.0, 0.9),
            Striker::Torch => (800.0, 0.0, 0.6),
            _ => (1_200.0, 0.0, 0.3),
        };
        let peak = peak * rng.range(0.85, 1.15) * (0.85 + 0.15 * strength.min(2.0));
        Self {
            fs,
            t: 0,
            len: (secs.clamp(0.08, 1.2) * fs) as u32,
            peak_hz: peak,
            whistle,
            push,
            amp: 0.5 * strength.clamp(0.2, 2.0) * (mass / 1.2).powf(0.2),
            band: Biquad::bandpass(fs, peak * 0.3, 1.3),
            tone: Biquad::bandpass(fs, peak * 1.6, 9.0),
            low: Biquad::lowpass(fs, 250.0, 0.7),
            rng,
            synth: 1.0,
            swing: (secs.clamp(0.08, 1.2) * fs) as u32,
            takes: Vec::new(),
            scratch: Vec::new(),
            striker,
            strength,
        }
    }

    /// Lays a real swish under the made air (`assets/audio/combat.json`: `swish_light` for
    /// daggers, blades, spears and torches, `swish_heavy` for great blades, axes, maces and
    /// a shield bash), its loudest point on the swing's fastest; the made air (and a thin
    /// blade's whistle) is turned down under it. Fists and bites keep the made air.
    pub fn recorded(mut self, recordings: &mut Recordings, wait: bool) -> Self {
        let species = match self.striker {
            Striker::Dagger | Striker::Blade | Striker::Spear | Striker::Torch => "swish_light",
            Striker::GreatBlade
            | Striker::Axe
            | Striker::GreatAxe
            | Striker::Mace
            | Striker::ShieldBash => "swish_heavy",
            _ => return self,
        };
        let mass = self.striker.mass_kg();
        let rms = 0.06 * self.strength.clamp(0.3, 1.6) * (mass / 1.2).powf(0.15);
        let mut rng = Noise::new(self.rng.next_u32() as u64 | 1);
        let most = (self.len as f32 / self.fs + 0.25).min(0.8);
        if let Some(take) = take(self.fs, species, rms, most, recordings, wait, &mut rng) {
            // The swing is fastest about 60% in; a swish's loudest about 40% into its cut.
            let secs = take.secs(self.fs);
            let at = (0.6 * self.len as f32 / self.fs - 0.4 * secs).max(0.0);
            let start = (at * self.fs) as u32;
            self.len = self.len.max(start + (secs * self.fs) as u32 + 1);
            self.takes.push((start, take));
            self.synth = 0.35;
        }
        self
    }
}

impl SwingSound {
    /// The swing itself (without a recording's tail), samples.
    fn swing_len(&self) -> u32 {
        self.swing
    }

    fn air(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            if self.t >= self.swing {
                *o = 0.0;
                self.t += 1;
                continue;
            }
            let x = self.t as f32 / self.swing_len() as f32;
            // The swing accelerates to its peak a little past the middle, then brakes.
            let speed = (x.powf(0.7) * std::f32::consts::PI).sin().max(0.0);
            if self.t.is_multiple_of(32) {
                let f = self.peak_hz * (0.25 + 0.75 * speed);
                self.band.retune(Biquad::bandpass(fs, f, 1.3));
                self.tone.retune(Biquad::bandpass(fs, f * 1.6, 9.0));
            }
            let n = self.rng.white();
            let y = self.band.process(n)
                + self.tone.process(n) * self.whistle * 3.0
                + self.low.process(n) * self.push;
            *o = y * speed * speed * speed * self.amp * self.synth;
            self.t += 1;
        }
        out.len()
    }
}

impl Sound for SwingSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let t0 = self.t;
        let n = self.air(out);
        for (start, take) in &mut self.takes {
            let from = start.saturating_sub(t0) as usize;
            if from < n {
                self.scratch.clear();
                self.scratch.resize(n - from, 0.0);
                let got = take.fill(&mut self.scratch);
                for (o, v) in out[from..from + got].iter_mut().zip(&self.scratch) {
                    *o += v;
                }
            }
        }
        n
    }
}

/// Mail shifting with a step: a few rings, and for a sheathed blade, a knock.
pub struct GearSound {
    inner: MeleeHitSound,
}

impl GearSound {
    /// `mail` 0..1 (how much mail is worn), `scabbard` (a sheathed blade knocks).
    pub fn new(fs: f32, mail: f32, scabbard: bool, pace: f32, seed: u64) -> Self {
        let blow = Blow::new(Striker::Fist, Struck::Mail, 0.2);
        let mut inner = MeleeHitSound::new(fs, blow, seed);
        inner.modes.clear();
        inner.bursts.clear();
        inner.thump = Thump::default();
        inner.grains.clear();
        inner.len = 0;
        inner.gain = 1.0;
        let pace = pace.clamp(0.3, 2.5);
        if mail > 0.0 {
            let count = (4.0 + 10.0 * pace * mail) as usize;
            inner.rings(count, 0.12 + 0.05 * pace, 0.05 * mail * pace.sqrt());
        }
        // A scabbard swings and knocks the thigh now and then, not on every other step: a
        // tick at the walker's hip that keeps time with the feet soon grates (Tobias, 12-09).
        if scabbard && inner.rng.chance(0.22 * pace.min(1.0)) {
            // Leather and wood knocking a thigh: soft and low, never twice alike.
            let hz = inner.rng.range(380.0, 640.0);
            let f = inner.band(hz, 0.9);
            let at = inner.rng.range(0.02, 0.09);
            inner.burst(at, 0.004, 0.04, f, 0.07 * pace.sqrt());
            // Seldom the chape or the hilt taps metal.
            if inner.rng.chance(0.2) {
                let hilt = inner.rng.range(2_300.0, 3_900.0);
                inner.mode(hilt, 0.04, 0.008, at + 0.004);
            }
        }
        inner.len = inner.len.max((0.05 * fs) as u32);
        Self { inner }
    }

    pub fn secs(&self) -> f32 {
        self.inner.secs()
    }
}

impl Sound for GearSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        self.inner.fill(out)
    }
}

/// How hard a blow landed, ~0.4..1.8, from its damage and the attacker's move.
pub fn strength_of(amount: f32, heavy_move: bool) -> f32 {
    let s = (amount.max(0.0) / 20.0).powf(0.35).clamp(0.45, 1.6);
    if heavy_move { s * 1.25 } else { s }
}

#[derive(Default)]
pub(crate) struct CombatAudio {
    /// Each fighter's attack phase last frame.
    phases: HashMap<Entity, AttackPhase>,
    /// When each attacker last landed a blow, and each body was last struck (world s).
    landed: HashMap<Entity, f64>,
    struck: HashMap<Entity, f64>,
    /// When a (target, attacker) pair was last heard, to drop doubles.
    pairs: HashMap<(Entity, Option<Entity>), f64>,
}

type BodyItem<'a> = (
    Option<&'a Appearance>,
    Option<&'a Loadout>,
    Option<&'a GlobalTransform>,
    Option<&'a AttackWindow>,
);

/// What a guard is made of: a shield in either hand, else the weapon held.
fn guard_of(load: Option<&Loadout>) -> Option<Struck> {
    let l = load?;
    if l.off == ItemClass::Shield || l.main == ItemClass::Shield {
        Some(Struck::Shield)
    } else if matches!(
        l.main,
        ItemClass::None | ItemClass::SpellFocus | ItemClass::Bow | ItemClass::Firearm
    ) {
        None
    } else {
        Some(Struck::Steel)
    }
}

/// Melee blows, parries and swings.
#[allow(clippy::too_many_arguments)]
pub(crate) fn melee_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut damage: MessageReader<DamageEvent>,
    mut contacts: MessageReader<MeleeContact>,
    mut hits: MessageReader<BodyHit>,
    judge: Option<Res<MeleeJudge>>,
    bodies: Query<BodyItem>,
    animals: Query<Option<&BodyRequest>, (Without<Appearance>, Without<Loadout>)>,
    windows: Query<(Entity, &AttackWindow, Option<&Loadout>, &GlobalTransform)>,
    fighters: Query<(Entity, &GlobalTransform, &Loadout)>,
    colliders: Query<&Collider>,
    scales: Query<&LocalTimeScale>,
    env: Env,
    (time, mut recordings): (Res<Time>, ResMut<Recordings>),
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<CombatAudio>,
) {
    let wait = audio.is_offline();
    if !audio.is_running() || !settings.combat {
        damage.clear();
        contacts.clear();
        hits.clear();
        return;
    }
    let fs = audio.sample_rate();
    let now = time.elapsed_secs_f64();
    let listener = audio.listener;
    let by_item: HashMap<(Entity, Option<Entity>), (ItemClass, Option<Vec3>)> = contacts
        .read()
        .map(|c| ((c.blow.target, c.blow.source), (c.item, c.edge_dir)))
        .collect();
    let body_hits: HashMap<(Entity, Option<Entity>), BodyHit> = hits
        .read()
        .map(|h| ((h.target, h.attacker), h.clone()))
        .collect();
    let mut played = 0;
    for d in damage.read() {
        if !matches!(
            d.kind,
            DamageKind::Slash | DamageKind::Pierce | DamageKind::Blunt | DamageKind::Ballistic
        ) {
            continue;
        }
        let key = (d.target, d.source);
        if let Some(src) = d.source {
            state.landed.insert(src, now);
        }
        state.struck.insert(d.target, now);
        if played >= MAX_HITS_PER_FRAME
            || d.point.distance(listener) > HIT_RANGE_M as f64
            || state.pairs.get(&key).is_some_and(|t| now - t < 0.02)
        {
            continue;
        }
        state.pairs.insert(key, now);
        let contact = by_item.get(&key);
        let (look, tload, tpos, _) = bodies.get(d.target).unwrap_or((None, None, None, None));
        let (_, aload, _, awindow) = d
            .source
            .and_then(|s| bodies.get(s).ok())
            .unwrap_or((None, None, None, None));
        let item = contact
            .map(|c| c.0)
            .or_else(|| aload.map(|l| l.main))
            .unwrap_or_default();
        // Something with neither a person's look nor a loadout that strikes bare: an animal.
        let animal = match (contact, d.source.map(|s| animals.get(s))) {
            (None, Some(Ok(body))) => Some(body.map(|b| b.kind.as_str())),
            _ => None,
        };
        let striker = match animal {
            Some(body) => Striker::animal(body),
            None => Striker::of(item, d.kind),
        };
        let hit = body_hits.get(&key);
        let zone_here = || {
            let h = tpos.map_or(1.2, |t| (d.point.y - t.translation().y) as f32);
            Struck::zone_at_height(h)
        };
        let struck = match hit {
            Some(h) if h.blocked_by.is_some() => guard_of(tload).unwrap_or(Struck::Shield),
            Some(h) => look.map_or(Struck::Flesh, |l| Struck::worn(l, h.zone)),
            // A judge saw the contact and wrote no body hit: a guard took it.
            None if judge.is_some() && contact.is_some() && tload.is_some() => {
                guard_of(tload).unwrap_or(Struck::Cloth)
            }
            None => match look {
                Some(l) => Struck::worn(l, zone_here()),
                None => colliders
                    .get(d.target)
                    .ok()
                    .and_then(|c| Struck::of_material(&env.material(c.surface).name))
                    .unwrap_or(Struck::Flesh),
            },
        };
        let heavy = awindow.is_some_and(|w| w.name.contains("heavy"));
        let blow = Blow::new(striker, struck, strength_of(d.amount, heavy))
            .kind(d.kind)
            .clean(hit.map_or(0.6, |h| h.cut_quality));
        let seed = audio.next_seed();
        let voice = audio.play(
            MeleeHitSound::new(fs, blow, seed).recorded(&mut recordings, wait),
            PlayOptions::at(d.point)
                .range(2.0, HIT_RANGE_M)
                .clock(clock_for(Some(d.target), &scales))
                .source(d.source)
                .reverb(0.35),
        );
        if !voice.is_none() {
            played += 1;
            cues.write(AudioCue {
                voice,
                position: Some(d.point),
                name: format!("melee.{}.{}", striker.name(), struck.name()),
                loudness: (0.5 * blow.strength).min(1.0),
            });
        }
        // Most bites come with a snarl through the teeth.
        if striker == Striker::Bite && seed % 10 < 6 {
            let species = match animal.flatten() {
                Some(kind) if kind != "human" => kind.to_string(),
                _ => "wolf".to_string(),
            };
            let snarl = crate::animal::AnimalCallSound::new(fs, &species, "snarl", 0.8, 1.0, seed);
            audio.play(
                Clipped::new(snarl, fs, SNARL_S, 0.15),
                PlayOptions::at(d.point)
                    .range(1.0, 60.0)
                    .clock(clock_for(d.source, &scales))
                    .source(d.source)
                    .reverb(0.3),
            );
        }
    }

    // Swings, and blades turned aside by a guard.
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, w, load, t) in &windows {
        seen.insert(e);
        let Some(phase) = w.phase else {
            state.phases.remove(&e);
            continue;
        };
        let before = state.phases.insert(e, phase);
        if before == Some(phase) {
            continue;
        }
        let at = t.translation() + DVec3::Y * 1.2;
        if at.distance(listener) > 60.0 {
            continue;
        }
        let striker = Striker::of(load.map_or(ItemClass::None, |l| l.main), DamageKind::Slash);
        let striker = if load.is_none_or(|l| l.main == ItemClass::None) {
            Striker::Fist
        } else {
            striker
        };
        if phase == AttackPhase::Active {
            let heavy = w.name.contains("heavy");
            let secs = (w.phase_length_secs * 2.0 + 0.15).clamp(0.18, 0.7);
            let seed = audio.next_seed();
            let strength = if heavy { 1.3 } else { 1.0 };
            let voice = audio.play(
                SwingSound::new(fs, striker, secs, strength, seed).recorded(&mut recordings, wait),
                PlayOptions::at(at)
                    .range(1.5, 40.0)
                    .clock(clock_for(Some(e), &scales))
                    .follow(e),
            );
            if !voice.is_none() {
                cues.write(AudioCue {
                    voice,
                    position: Some(at),
                    name: format!("swing.{}", striker.name()),
                    loudness: 0.3 * strength,
                });
            }
        } else if phase == AttackPhase::Cancel
            && before == Some(AttackPhase::Active)
            && striker != Striker::Fist
            && !state.landed.get(&e).is_some_and(|l| now - l < 0.25)
            && !state.struck.get(&e).is_some_and(|l| now - l < 0.25)
        {
            // Snapped out of the strike with nothing landed and unhurt: a guard turned it.
            let fwd = t.rotation() * Vec3::NEG_Z;
            let guard = fighters
                .iter()
                .filter(|(o, _, _)| *o != e)
                .filter_map(|(_, ot, ol)| {
                    let to = ot.translation() - t.translation();
                    let d = to.length();
                    (d < 3.5 && fwd.as_dvec3().dot(to) > 0.0).then_some((d, ot, ol))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, ot, ol)) = guard
                && let Some(struck) = guard_of(Some(ol))
            {
                let point = (t.translation() + ot.translation()) * 0.5 + DVec3::Y * 1.3;
                let blow = Blow::new(striker, struck, 1.0).clean(0.3);
                let seed = audio.next_seed();
                let voice = audio.play(
                    MeleeHitSound::new(fs, blow, seed).recorded(&mut recordings, wait),
                    PlayOptions::at(point)
                        .range(2.0, HIT_RANGE_M)
                        .clock(clock_for(Some(e), &scales))
                        .reverb(0.35),
                );
                if !voice.is_none() {
                    cues.write(AudioCue {
                        voice,
                        position: Some(point),
                        name: format!("parry.{}.{}", striker.name(), struck.name()),
                        loudness: 0.5,
                    });
                }
            }
        }
    }
    if state.phases.len() > seen.len() {
        state.phases.retain(|e, _| seen.contains(e));
    }
    if state.pairs.len() > 256 {
        state.pairs.retain(|_, t| now - *t < 1.0);
        state.landed.retain(|_, t| now - *t < 1.0);
        state.struck.retain(|_, t| now - *t < 1.0);
    }
}

/// Mail and a sheathed blade, heard with each step of whoever wears them.
pub(crate) fn gear_foley(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut steps: MessageReader<GroundContact>,
    gear: Query<(Option<&Appearance>, Option<&Loadout>)>,
    scales: Query<&LocalTimeScale>,
) {
    if !audio.is_running() || !settings.combat {
        steps.clear();
        return;
    }
    let fs = audio.sample_rate();
    let listener = audio.listener;
    let mut played = 0;
    for c in steps.read() {
        let Some(e) = c.entity else { continue };
        if played >= 8 || c.position.distance(listener) > 30.0 {
            continue;
        }
        let Ok((look, load)) = gear.get(e) else {
            continue;
        };
        let mail = look.map_or(0.0, |l| {
            let top = Struck::worn(l, BodyZone::Chest) == Struck::Mail;
            let coif = Struck::worn(l, BodyZone::Head) == Struck::Mail;
            let legs = Struck::worn(l, BodyZone::ThighL) == Struck::Mail;
            0.6 * top as u8 as f32 + 0.2 * coif as u8 as f32 + 0.3 * legs as u8 as f32
        });
        let scabbard = load.is_some_and(|l| {
            matches!(
                l.main,
                ItemClass::OneHandedBlade | ItemClass::Dagger | ItemClass::TwoHandedBlade
            )
        });
        if mail <= 0.0 && !scabbard {
            continue;
        }
        let pace = (c.speed / 1.5).max(0.3);
        let seed = audio.next_seed();
        let at = c.position + DVec3::Y * 1.0;
        let voice = audio.play(
            GearSound::new(fs, mail, scabbard, pace, seed),
            PlayOptions::at(at)
                .range(1.0, 30.0)
                .clock(clock_for(Some(e), &scales))
                .source(Some(e))
                .reverb(0.2),
        );
        if !voice.is_none() {
            played += 1;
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

    /// Share of energy above `hz` (one-pole split).
    fn bright(x: &[f32], hz: f32) -> f32 {
        let mut hp = Biquad::highpass(FS, hz, 0.7);
        let h: Vec<f32> = x.iter().map(|v| hp.process(*v)).collect();
        rms(&h) / rms(x).max(1e-9)
    }

    #[test]
    fn every_pairing_sounds_ends_and_stays_in_range() {
        let strikers = [
            Striker::Fist,
            Striker::Dagger,
            Striker::Blade,
            Striker::GreatBlade,
            Striker::Axe,
            Striker::GreatAxe,
            Striker::Mace,
            Striker::Spear,
            Striker::ShieldBash,
            Striker::Arrow,
        ];
        let struck = [
            Struck::Flesh,
            Struck::Cloth,
            Struck::Padded,
            Struck::Mail,
            Struck::Plate,
            Struck::Shield,
            Struck::Steel,
            Struck::Wood,
            Struck::Stone,
            Struck::Metal,
        ];
        for (i, st) in strikers.iter().enumerate() {
            for (j, sk) in struck.iter().enumerate() {
                for strength in [0.5, 1.0, 1.7] {
                    let blow = Blow::new(*st, *sk, strength);
                    let mut s = MeleeHitSound::new(FS, blow, (i * 31 + j) as u64);
                    let x = render(&mut s, 4.0);
                    assert!(x.len() < (3.0 * FS) as usize, "{st:?} on {sk:?} ends");
                    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                    assert!(peak <= 1.0 && peak > 0.05, "{st:?} on {sk:?}: peak {peak}");
                    assert!(x.iter().all(|v| v.is_finite()));
                }
            }
        }
    }

    #[test]
    fn plate_and_parries_ring_on_while_flesh_is_short_and_dull() {
        let tail = |sk: Struck| {
            let x = render(
                &mut MeleeHitSound::new(FS, Blow::new(Striker::Blade, sk, 1.0), 7),
                3.0,
            );
            let from = (0.25 * FS) as usize;
            rms(x.get(from..).unwrap_or(&[])) / rms(&x[..from.min(x.len())])
        };
        assert!(tail(Struck::Steel) > 3.0 * tail(Struck::Flesh));
        assert!(tail(Struck::Plate) > 2.0 * tail(Struck::Padded));
        let b = |sk: Struck| {
            let x = render(
                &mut MeleeHitSound::new(FS, Blow::new(Striker::Mace, sk, 1.0), 3),
                3.0,
            );
            bright(&x, 3_000.0)
        };
        assert!(
            b(Struck::Mail) > 2.0 * b(Struck::Padded),
            "mail rings: {} vs {}",
            b(Struck::Mail),
            b(Struck::Padded)
        );
    }

    #[test]
    fn harder_blows_are_louder_and_heavier_weapons_lower() {
        let level = |st: Striker, s: f32| {
            rms(&render(
                &mut MeleeHitSound::new(FS, Blow::new(st, Struck::Cloth, s), 11),
                1.0,
            ))
        };
        assert!(level(Striker::Blade, 1.6) > 1.4 * level(Striker::Blade, 0.5));
        let low = |st: Striker| {
            let x = render(
                &mut MeleeHitSound::new(FS, Blow::new(st, Struck::Padded, 1.0), 5),
                1.0,
            );
            1.0 - bright(&x, 400.0)
        };
        assert!(low(Striker::GreatAxe) > low(Striker::Dagger));
    }

    #[test]
    fn what_is_worn_decides_what_is_struck() {
        let mut look = Appearance::default();
        look.outfit.top = "mail".into();
        look.headgear = "mail_coif".into();
        look.outfit.bottom = "hose".into();
        assert_eq!(Struck::worn(&look, BodyZone::Chest), Struck::Mail);
        assert_eq!(Struck::worn(&look, BodyZone::Neck), Struck::Mail);
        assert_eq!(Struck::worn(&look, BodyZone::ShinL), Struck::Cloth);
        assert_eq!(Struck::worn(&look, BodyZone::HandL), Struck::Flesh);
        look.headgear = "closed_helm".into();
        look.outfit.top = "gambeson".into();
        assert_eq!(Struck::worn(&look, BodyZone::Head), Struck::Plate);
        assert_eq!(Struck::worn(&look, BodyZone::Belly), Struck::Padded);
        look.headgear = "none".into();
        assert_eq!(Struck::worn(&look, BodyZone::Head), Struck::Flesh);
        assert_eq!(Struck::of_material("Oak planks"), Some(Struck::Wood));
        assert_eq!(Struck::of_material("grass"), None);
    }

    #[test]
    fn swings_and_gear_are_quiet_beside_a_hit() {
        let swing = render(&mut SwingSound::new(FS, Striker::Blade, 0.35, 1.0, 1), 1.0);
        let hit = render(
            &mut MeleeHitSound::new(FS, Blow::new(Striker::Blade, Struck::Mail, 1.0), 1),
            1.0,
        );
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak(&swing) > 0.02 && peak(&swing) < peak(&hit));
        let gear = render(&mut GearSound::new(FS, 0.9, true, 1.0, 2), 1.0);
        assert!(peak(&gear) > 0.002 && peak(&gear) < 0.5 * peak(&hit));
    }

    /// A sword at the hip knocks on about one step in five of a walk, never alike, and taps
    /// metal seldom: not a tick on every other step (Tobias, 12-09: "very annoying").
    #[test]
    fn a_scabbard_knocks_now_and_then_not_every_other_step() {
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let steps = 400;
        let mut knocks = Vec::new();
        for seed in 0..steps {
            let x = render(&mut GearSound::new(FS, 0.0, true, 1.0, seed), 0.5);
            if peak(&x) > 1e-4 {
                knocks.push(x);
            }
        }
        let share = knocks.len() as f32 / steps as f32;
        assert!((0.12..0.32).contains(&share), "{share}");
        // Bright metal (above 2 kHz) in few of them.
        let metal = knocks.iter().filter(|x| bright(x, 2_000.0) > 0.5).count();
        assert!(metal * 3 < knocks.len(), "{metal} of {}", knocks.len());
        // No two alike in loudness.
        let mut levels: Vec<f32> = knocks.iter().map(|x| rms(x)).collect();
        levels.sort_by(f32::total_cmp);
        assert!(levels[levels.len() - 1] > levels[0] * 1.3);
    }
}
#[cfg(test)]
mod calib {
    use super::*;
    #[test]
    #[ignore]
    fn peaks() {
        use Struck::*;
        for sk in [
            Flesh, Cloth, Padded, Mail, Plate, Shield, Steel, Wood, Stone, Metal,
        ] {
            for st in [
                Striker::Blade,
                Striker::Mace,
                Striker::Fist,
                Striker::Dagger,
            ] {
                let mut p = 0.0f32;
                let mut e = 0.0f32;
                for seed in 0..8 {
                    let mut s = MeleeHitSound::new(48_000.0, Blow::new(st, sk, 1.0), seed);
                    let mut b = vec![0.0; 144_000];
                    let n = s.fill(&mut b);
                    p = p.max(b[..n].iter().fold(0.0f32, |m, v| m.max(v.abs())));
                    e += (b[..(n.min(4800))].iter().map(|v| v * v).sum::<f32>() / 4800.0).sqrt()
                        / 8.0;
                }
                println!(
                    "{:>8} on {:>7}: peak {:.3} rms100ms {:.3}",
                    st.name(),
                    sk.name(),
                    p,
                    e
                );
                if let Ok(dir) = std::env::var("ENGINE_AUDIO_CLIPS") {
                    let mut s = MeleeHitSound::new(48_000.0, Blow::new(st, sk, 1.0), 1);
                    let mut b = vec![0.0; 144_000];
                    let n = s.fill(&mut b);
                    let st2: Vec<f32> = b[..n].iter().flat_map(|v| [*v, *v]).collect();
                    let path = std::path::Path::new(&dir).join(format!(
                        "hit_{}_{}.wav",
                        st.name(),
                        sk.name()
                    ));
                    crate::save_wav(&path, &st2, 48_000.0).unwrap();
                }
            }
        }
    }
}
