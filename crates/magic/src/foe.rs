//! Whatever casts at you (round-21-plan.md, "enemies that cast"): the part of an enemy caster
//! that is magic's.
//!
//! Where it stands, when it attacks and when it guards are its body's own AI (an archer's
//! footwork with spells for arrows). This module answers what is left: which spell
//! ([`choose`]: by rank, by range, and by what the target already carries, the way the hall's
//! duelists combo), how steady the hand is ([`nerve`]: a hedge caster panics when hurt, so its
//! casts fizzle more and some go off at its own feet), and what a foe of a level is
//! ([`Rank`], [`FoeCaster::caster`]). Breaking a cast in its hands is the runtime's
//! ([`crate::runtime::break_casts`]), for everyone who casts.
//!
//! What other games do, and what is taken from each, is in the plan: every Skyrim mage carries
//! a ward; Pillars of Eternity's enemy casters felt weak because any hit broke their casts and
//! their own blasts hit their friends; a tell must be honest.
//!
//! Round 30 (round-30-plan.md) adds the **magus** ([`Vocation::Magus`]): the calling that uses
//! the high spells and the wind. It answers what its foe does (a rush with a gust or a wall of
//! fire, a long gathering with the quickest bolt it has, one who stands still with a prison of
//! bone, one who keeps far with a meteor), each great spell takes as long to gather as it is
//! heavy ([`Choice::gather`]) and is shown on the ground while it gathers ([`crate::tells`]),
//! and of several casters at one target only one throws a great spell at a time ([`Turns`]).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use serde::{Deserialize, Serialize};

use crate::caster::MagicCaster;
use crate::design::{CastType, Modifier, SpellDesign, TargetFilter};
use crate::schools::{Element, Mastery, Status};
use crate::status::Afflictions;

/// What the attacker sees of a target.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TargetState {
    pub frozen: bool,
    pub chill: f32,
    pub frost_aura: bool,
    pub fire: bool,
    pub storm: bool,
}

impl TargetState {
    pub fn of(a: Option<&Afflictions>) -> Self {
        let Some(a) = a else {
            return Self::default();
        };
        Self {
            frozen: a.has(Status::Frozen),
            chill: a.chill,
            frost_aura: a.has_aura(Element::Frost),
            fire: a.has(Status::Burning) || a.has_aura(Element::Fire),
            storm: a.has(Status::Shocked) || a.has_aura(Element::Storm),
        }
    }
}

fn d(fx: &[&str], cast: CastType) -> SpellDesign {
    SpellDesign::new(fx, cast)
}

/// The spell to throw at a target in `state`: the one that reacts with what it carries.
/// `roll` (0..1) breaks ties so a duel doesn't repeat itself.
pub fn pick_attack(state: TargetState, master: bool, roll: f32) -> SpellDesign {
    let frost = || {
        if master {
            d(&["frost"], CastType::Bolt)
                .with(Modifier::Split { count: 3 })
                .with(Modifier::Seek)
        } else {
            d(&["frost"], CastType::Bolt)
        }
    };
    let fire = || {
        if master {
            d(&["fire"], CastType::Bolt).with(Modifier::Blast { radius_m: 2.5 })
        } else {
            d(&["fire"], CastType::Bolt)
        }
    };
    let storm = || {
        if master {
            d(&["storm"], CastType::Chain)
        } else {
            d(&["storm"], CastType::Bolt)
        }
    };
    if state.frozen {
        // A heavy blow shatters ice: force in the bolt makes it heavy.
        return d(&["push", "storm"], CastType::Bolt);
    }
    if state.chill >= 2.0 {
        // Two more and it freezes.
        return frost();
    }
    if state.frost_aura {
        // Fire on frost: steam.
        return if roll < 0.7 { fire() } else { frost() };
    }
    if state.fire {
        // Frost on fire is steam too (the weaker order); storm on fire is plasma.
        return if roll < 0.5 { storm() } else { frost() };
    }
    if state.storm {
        return fire();
    }
    if roll < 0.45 {
        frost()
    } else if roll < 0.8 {
        fire()
    } else {
        storm()
    }
}

// ------------------------------------------------------------------------------- foes

/// How much of the craft a foe has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    /// A hedge caster: a robber's hexer, a village witch. Three spells and a shaky nerve.
    #[default]
    Hedge,
    /// Guild-trained (the bestiary's unlicensed mage at its low end).
    Journeyman,
    /// A master: the hall's own list.
    Master,
}

impl Rank {
    /// By the level a foe is met at: hedge to 14, journeyman to 34, master above.
    pub fn of_level(level: u32) -> Self {
        match level {
            0..=14 => Rank::Hedge,
            15..=34 => Rank::Journeyman,
            _ => Rank::Master,
        }
    }

    /// The mastery its hands have in every school. (A hedge caster is an Apprentice: a
    /// Novice's one cast in three that fizzles would make it a joke, not a foe.)
    pub fn mastery(self) -> Mastery {
        match self {
            Rank::Hedge => Mastery::Apprentice,
            Rank::Journeyman => Mastery::Adept,
            Rank::Master => Mastery::Master,
        }
    }

    /// How long it gathers a bolt, seconds: long enough that whoever watches the light grow
    /// can answer it. A hedge caster's 1.6 s leaves a beginner time to step aside, to raise a
    /// ward (0.7 s for an Apprentice) or to throw a jolt that lands first (a moment to see
    /// it, 0.7 s to gather, half a second in the air); a master has to be read ahead.
    pub fn gather_secs(self) -> f32 {
        match self {
            Rank::Hedge => 1.6,
            Rank::Journeyman => 1.2,
            Rank::Master => 0.85,
        }
    }

    /// How well it fights, 0 (a raw recruit) to 1 (a master), for the module that moves its
    /// body: how fast it reacts, how often it guards, whether it reads its foe. A hedge
    /// caster is under an average soldier, so it finishes the spell it began where a
    /// trained fighter would drop it to guard, and a blow lands on it mid-gathering.
    pub fn skill(self) -> f32 {
        match self {
            Rank::Hedge => 0.3,
            Rank::Journeyman => 0.6,
            Rank::Master => 0.88,
        }
    }

    /// How long the ward it raises to guard stands, s. A hedge caster's covers the one bolt
    /// it saw coming and is down again before the next (so the answer to its ward is to
    /// wait a breath); a master holds a full ward and weaves behind it.
    pub fn ward_secs(self) -> f32 {
        match self {
            Rank::Hedge => 1.2,
            Rank::Journeyman => 2.5,
            Rank::Master => 4.0,
        }
    }

    /// Does a ward it raises just as a missile arrives throw that missile back (a perfect
    /// block, `wards::PERFECT_SECS`)? Its body raises the ward on its own reading of the
    /// shot, which is often that late, so a hedge caster would send back every third bolt
    /// by accident: its ward only stops them.
    pub fn throws_back(self) -> bool {
        !matches!(self, Rank::Hedge)
    }

    /// The health share under which its nerve goes (a master's never does).
    pub fn nerve(self) -> f32 {
        match self {
            Rank::Hedge => 0.4,
            Rank::Journeyman => 0.2,
            Rank::Master => 0.0,
        }
    }
}

/// Inside this range of its target a caster is crowded: it throws what pushes the target
/// off, not a bolt it would have to gather under a sword, m.
pub const CROWDED_M: f32 = 4.0;
/// A frightened caster's extra chance to fizzle ...
pub const PANIC_FIZZLE: f32 = 0.25;
/// ... and a fizzle's chance to spill at its feet.
pub const PANIC_SPILL: f32 = 0.34;

/// A foe that casts: beside its [`MagicCaster`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FoeCaster {
    pub rank: Rank,
    /// Salts its rolls, so two hexers do not throw the same list.
    pub seed: u32,
    /// Spells chosen so far.
    pub chosen: u32,
    /// Which list it throws ([`choose_for`]).
    pub calling: Vocation,
}

impl FoeCaster {
    /// A hexer (round 21's caster of elements).
    pub fn new(rank: Rank, seed: u32) -> Self {
        Self::of(Vocation::Hexer, rank, seed)
    }

    pub fn of(calling: Vocation, rank: Rank, seed: u32) -> Self {
        Self {
            rank,
            seed,
            chosen: 0,
            calling,
        }
    }

    /// The caster such a foe is at `level` (the game's 1 to 100), on `side`. It does not
    /// learn from its casts, and its mana never runs dry in a fight (a foe that stops to
    /// count mana is a foe that stands and watches).
    pub fn caster(&self, level: u32, side: u32) -> MagicCaster {
        let mut c = MagicCaster::new((level as f32).clamp(1.0, 100.0), self.rank.mastery());
        c.side = side;
        c.learns = false;
        c.mana_regen = c.max_mana;
        c.seed = 0x9e37_79b9 ^ self.seed as u64;
        c
    }

    /// The next roll, 0..1.
    pub fn roll(&mut self) -> f32 {
        self.chosen = self.chosen.wrapping_add(1);
        let mut x = self
            .seed
            .wrapping_mul(0x9e37_79b9)
            .wrapping_add(self.chosen.wrapping_mul(0x85eb_ca6b));
        x ^= x >> 15;
        x = x.wrapping_mul(0x2c1b_3c6d);
        x ^= x >> 12;
        (x & 0xFFFF) as f32 / 65535.0
    }
}

/// What a foe sees when it picks a spell.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sight {
    /// How far its target is, m.
    pub range_m: f32,
    pub target: TargetState,
    /// One of its own stands within a blast of the target.
    pub friend_near: bool,
    /// The share of its own health it has lost, 0..1.
    pub hurt: f32,
    /// The dead it keeps standing, with its fallen that lie waiting to knit.
    pub dead: u32,
    /// A fallen body lies where a raise would reach it.
    pub corpse_near: bool,
    /// Open sky over the fight and a weather that answers: a storm can be called.
    pub open_sky: bool,
    /// How much of a storm is overhead now, 0..1.
    pub storm: f32,
    /// Its target is soaked through.
    pub soaked: bool,
    /// There is clear ground behind it to blink to, and it has not blinked lately.
    pub can_blink: bool,
    /// How long its target has been gathering a spell, s (0: it gathers none) ...
    pub target_gathers: f32,
    /// ... and how long until that spell leaves its hand, s (the light at the hand says so).
    pub target_gather_left: f32,
    /// How long its target has stood where it stands, s.
    pub target_still: f32,
    /// How fast its target comes at it, m/s (0 or less: it stands off or backs away).
    pub closing: f32,
    /// Its target cannot leave where it stands (held by bone, frozen, thrown down).
    pub target_held: bool,
    /// It threw a great spell lately ([`GREAT_AGAIN_SECS`]): bolts until it has its breath.
    pub spent: bool,
    /// It threw a gust lately ([`GUST_AGAIN_SECS`]).
    pub gusted: bool,
    /// It raised a wall of fire lately ([`WALL_AGAIN_SECS`]).
    pub walled: bool,
    /// Its mirror images stand, or it has used them in this fight.
    pub imaged: bool,
    /// Another of its side gathers a great spell at the same target, or one has just
    /// landed: it waits its turn ([`Turns`]).
    pub waits: bool,
}

/// The spell a foe of `rank` throws at what it sees. `roll` (0..1) breaks ties.
///
/// * Crowded ([`CROWDED_M`]): a gust that shoves the target back (a hedge caster), a frost
///   cone that slows it (the trained).
/// * Else the bolt that reacts with what the target carries ([`pick_attack`]). A hedge caster
///   has no storm, and nobody throws a blast or a chain where a friend would be caught.
pub fn choose(rank: Rank, sight: &Sight, roll: f32) -> SpellDesign {
    if sight.range_m < CROWDED_M && !sight.target.frozen {
        return match rank {
            Rank::Hedge => d(&["push"], CastType::Cone),
            _ => d(&["frost"], CastType::Cone),
        };
    }
    match rank {
        Rank::Hedge => {
            let s = sight.target;
            let frost = || d(&["frost"], CastType::Bolt);
            let fire = || d(&["fire"], CastType::Bolt);
            if s.frozen || s.frost_aura {
                fire()
            } else if s.chill >= 2.0 || s.fire {
                frost()
            } else if roll < 0.7 {
                fire()
            } else {
                frost()
            }
        }
        Rank::Journeyman | Rank::Master => {
            let design = pick_attack(sight.target, rank == Rank::Master, roll);
            let wide = design.cast == CastType::Chain
                || design
                    .modifiers
                    .iter()
                    .any(|m| matches!(m, Modifier::Blast { .. }));
            if sight.friend_near && wide {
                // The same element as one plain bolt.
                d(&[design.effects[0].as_str()], CastType::Bolt)
            } else {
                design
            }
        }
    }
}

/// A held ward's own seconds (`compile`: 4 s by the duration dial).
const WARD_SECS: f32 = 4.0;

/// The ward a foe of `rank` raises when its body guards: held before it, up at once, for
/// [`Rank::ward_secs`].
pub fn ward(rank: Rank) -> SpellDesign {
    let design = d(&["ward"], CastType::Cone);
    let factor = rank.ward_secs() / WARD_SECS;
    if (factor - 1.0).abs() < 0.01 {
        design
    } else {
        design.with(Modifier::Duration { factor })
    }
}

/// What that ward costs `caster`, mana (0 if it cannot weave one).
pub fn ward_cost(caster: &MagicCaster, rank: Rank) -> f32 {
    caster
        .compile(&ward(rank), 0.0)
        .map_or(0.0, |s| s.cost.mana)
}

/// How its nerve moves its hands at `health` (its share left, 0..1): what to add to its
/// chance to fizzle, and a fizzle's chance to spill ([`MagicCaster::fizzle_add`],
/// [`MagicCaster::spill`]).
pub fn nerve(rank: Rank, health: f32) -> (f32, f32) {
    if health < rank.nerve() {
        (PANIC_FIZZLE, PANIC_SPILL)
    } else {
        (0.0, 0.0)
    }
}

// ------------------------------------------------------------------------------- callings

/// A foe caster's calling: which list it throws (round-26-plan.md). Its [`Rank`] says how
/// well. (Named `Vocation` because [`crate::sky::Calling`] is what a spell calls from the
/// sky.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vocation {
    /// Elements, picked by what the target carries (round 21).
    #[default]
    Hexer,
    /// Raises the dead and stands behind them; its fallen dead knit and stand again while
    /// it lives, and all of them fall when it does.
    Necromancer,
    /// Calls the storm over the fight, then throws lightning at whoever it has soaked.
    Stormcaller,
    /// The high spells and the wind, each in answer to what its foe does ([`choose_for`]).
    Magus,
}

/// Inside this range a hurt necromancer drinks its foe's life, m.
pub const DRAIN_M: f32 = 7.0;
/// ... once it has lost this share of its own.
pub const DRAIN_HURT: f32 = 0.35;
/// A raise is put this share of the way from the necromancer to its foe: its dead stand
/// between the two.
pub const RAISE_AT: f32 = 0.4;
/// A trained caster's blink carries it this far from a foe that crowds it, m.
pub const BLINK_M: f32 = 7.0;
/// A storm this strong overhead is a storm already: a stormcaller does not call another.
pub const STORM_UP: f32 = 0.3;
/// From this far a magus throws what falls from the sky, m.
pub const FAR_M: f32 = 11.0;
/// A foe that comes at a magus this fast is closing on it, m/s (a brisk walk): a wall of
/// fire across its way ...
pub const RUSH_MPS: f32 = 1.5;
/// ... no more often than this, s.
pub const WALL_AGAIN_SECS: f64 = 8.0;
/// A foe that comes this fast is charging it, m/s: no wall is up in time for a runner, so
/// a trained magus blows it back at once ([`rushed`]) ...
pub const CHARGE_MPS: f32 = 3.0;
/// ... once it is inside a gust's reach, m (the cone's own reach is 7 m; a body at the far
/// end of it is barely moved).
pub const GUST_REACH_M: f32 = 5.5;
/// A foe that has stood this long where it stands is closed in bone, s.
pub const STILL_SECS: f32 = 1.5;
/// A gathering this old is one a trained magus has read, s: it breaks it with a jolt ...
pub const READ_SECS: f32 = 0.35;
/// ... from no farther than this, m.
pub const JOLT_M: f32 = 18.0;
/// A jolt flies about this fast, m/s (the storm bolt's carrier). A spell that leaves its
/// caster's hand before the jolt would land is not worth the jolt: a magus lets it come.
pub const JOLT_MPS: f32 = 35.0;
/// A trained magus that sees a rock fall on it moves this long after, s: a guild-trained
/// one, and a master (as a fighter reads a swing).
pub const DODGE_REACT_SECS: [f32; 2] = [0.45, 0.25];
/// It steps out no more often than this, s (a guild-trained magus, a master): a second rock
/// inside that time lands. Nor does it step out while it is held (rooted, caged, frozen) or
/// staggered: whoever wants to drop the sky on a master holds it first.
pub const DODGE_AGAIN_SECS: [f64; 2] = [6.0, 3.5];
/// It leaves a falling rock's ring with this much to spare, m ...
pub const DODGE_SPARE_M: f32 = 1.5;
/// ... and only when its blink would leave this long before the rock lands, s.
pub const DODGE_LATE_SECS: f32 = 0.12;
/// A magus breaks a gathering it has read no more often than this, s.
pub const READ_AGAIN_SECS: f64 = 4.0;
/// A master magus that has lost this share of its health steps into its mirror images.
pub const IMAGE_HURT: f32 = 0.45;
/// A magus throws one great spell, then bolts for this long, s.
pub const GREAT_AGAIN_SECS: f64 = 5.0;
/// ... and gusts no more often than this, s (crowded again sooner, it blinks).
pub const GUST_AGAIN_SECS: f64 = 6.0;
/// What a magus throws quickly (the gust, the jolt, its images) takes this share of its
/// rank's gathering ([`Rank::gather_secs`]): half a second in a master's hands.
pub const QUICK_K: f32 = 0.6;
/// How long each great spell is gathered, s, whoever throws it: long enough to read the
/// ground ([`crate::tells`]) and leave it, or to break the cast. A wall of fire ...
pub const WALL_SECS: f32 = 1.4;
/// ... a prison of bone ...
pub const PRISON_SECS: f32 = 1.6;
/// ... a cyclone ...
pub const CYCLONE_SECS: f32 = 1.6;
/// ... a rain of fire ...
pub const RAIN_SECS: f32 = 2.0;
/// ... a meteor.
pub const METEOR_SECS: f32 = 2.4;
/// A spell put on the ground under its target ([`Put::Ground`]) follows the target for this
/// share of its gathering, then stays where it is: whoever walks on is missed.
pub const GROUND_FOLLOWS: f32 = 0.6;

impl Vocation {
    pub const ALL: [Vocation; 4] = [
        Vocation::Hexer,
        Vocation::Necromancer,
        Vocation::Stormcaller,
        Vocation::Magus,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Vocation::Hexer => "hexer",
            Vocation::Necromancer => "necromancer",
            Vocation::Stormcaller => "stormcaller",
            Vocation::Magus => "magus",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    /// How many dead a necromancer of `rank` keeps standing: fewer than its mastery could
    /// (a Master's six would be a wall, not a fight), and none for the other callings.
    pub fn keeps(self, rank: Rank) -> u32 {
        match (self, rank) {
            (Vocation::Necromancer, Rank::Hedge) => 2,
            (Vocation::Necromancer, Rank::Journeyman) => 3,
            (Vocation::Necromancer, Rank::Master) => 4,
            _ => 0,
        }
    }

    /// Its gathers against its rank's ([`Rank::gather_secs`]): raising the dead is slow,
    /// heavy work, and the long tell is the chance to break it.
    pub fn gather_k(self) -> f32 {
        match self {
            Vocation::Necromancer => 1.35,
            _ => 1.0,
        }
    }

    /// Its fallen dead knit and stand again while it lives ([`crate::undead::Knitter`]).
    pub fn knits(self) -> bool {
        self == Vocation::Necromancer
    }
}

/// Where a foe's spell is put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    /// At its target.
    Target,
    /// On the ground between itself and its target, [`RAISE_AT`] of the way.
    Between,
    /// On the fallen body near it.
    Corpse,
    /// On clear ground [`BLINK_M`] behind itself, away from its target.
    Away,
    /// Up into the sky over its target.
    Sky,
    /// On the ground under its target: the place follows the target for the first
    /// [`GROUND_FOLLOWS`] of the gathering, then stays.
    Ground,
}

/// What a foe casts next, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub design: SpellDesign,
    pub put: Put,
    /// How long it gathers this spell, s. `None`: its rank's own time
    /// ([`Rank::gather_secs`] by [`Vocation::gather_k`]).
    pub gather: Option<f32>,
    /// A great spell: gathered long, thrown one at a time among several casters
    /// ([`Turns`]), and followed by bolts ([`GREAT_AGAIN_SECS`]).
    pub great: bool,
}

impl Choice {
    fn at(design: SpellDesign, put: Put) -> Self {
        Self {
            design,
            put,
            gather: None,
            great: false,
        }
    }

    /// Thrown fast: [`QUICK_K`] of the rank's gathering.
    fn quick(design: SpellDesign, put: Put, rank: Rank) -> Self {
        Self {
            gather: Some(rank.gather_secs() * QUICK_K),
            ..Self::at(design, put)
        }
    }

    /// A great spell, gathered for `secs`.
    fn great(design: SpellDesign, put: Put, secs: f32) -> Self {
        Self {
            gather: Some(secs),
            great: true,
            ..Self::at(design, put)
        }
    }

    /// How long a foe of `calling` and `rank` gathers it, s.
    pub fn gather_secs(&self, calling: Vocation, rank: Rank) -> f32 {
        self.gather
            .unwrap_or(rank.gather_secs() * calling.gather_k())
    }
}

/// The spell a foe of `calling` and `rank` casts at what it sees. `roll` (0..1) breaks ties.
///
/// * Anyone trained (not a hedge caster) who is crowded and has room blinks back and
///   gathers there, in place of the cone that makes room.
/// * A **hexer** is [`choose`].
/// * A **necromancer**: crowded, it frightens its foe off (a hedge one only shoves). While it
///   keeps fewer dead than [`Vocation::keeps`] it raises one: the fallen body near it if there
///   is one, else bones out of the ground between itself and its foe. Hurt, with its foe
///   inside [`DRAIN_M`], it drinks the foe's life. Otherwise it throws a spear of bone.
/// * A **stormcaller** under open sky calls the storm first; in it, lightning (a chain from a
///   journeyman up, unless a friend would be caught), and frost on a soaked foe now and then,
///   since a soaked body freezes in half the hits. Under a roof it is a storm hexer.
/// * A **magus** answers what its foe does, the first of these that holds:
///   1. crowded, a gust that throws the foe back (and, crowded again within
///      [`GUST_AGAIN_SECS`], the blink of the trained);
///   2. its foe gathers a spell and the magus is trained: a jolt, thrown fast, to break it;
///   3. a master that has lost [`IMAGE_HURT`] of its health: mirror images, once;
///   4. when it is its turn ([`Sight::waits`]) and it has its breath ([`Sight::spent`]), one
///      great spell: a meteor on a foe that is held or far (a master), a rain of fire on one
///      that is far (the trained), a wall of fire across the way of one that rushes it, a
///      prison of bone round one that stands still (the trained), now and then a cyclone
///      (a master). None of the blasts where one of its own would be caught;
///   5. else a hexer's bolt.
pub fn choose_for(calling: Vocation, rank: Rank, sight: &Sight, roll: f32) -> Choice {
    let crowded = sight.range_m < CROWDED_M && !sight.target.frozen;
    if calling == Vocation::Magus && crowded && !sight.gusted {
        return Choice::quick(d(&["wind"], CastType::Cone), Put::Target, rank);
    }
    if crowded && rank != Rank::Hedge && sight.can_blink {
        return Choice::at(d(&["blink"], CastType::OnSelf), Put::Away);
    }
    match calling {
        Vocation::Hexer => Choice::at(choose(rank, sight, roll), Put::Target),
        Vocation::Necromancer => {
            if crowded {
                let design = match rank {
                    Rank::Hedge => d(&["push"], CastType::Cone),
                    _ => d(&["fear"], CastType::Cone),
                };
                return Choice::at(design, Put::Target);
            }
            if sight.dead < calling.keeps(rank) {
                let put = if sight.corpse_near {
                    Put::Corpse
                } else {
                    Put::Between
                };
                return Choice::at(d(&["raise"], CastType::Summon), put);
            }
            if sight.hurt >= DRAIN_HURT && sight.range_m <= DRAIN_M {
                return Choice::at(d(&["drain"], CastType::Tether), Put::Target);
            }
            // (Thrown past its own dead, which stand between it and its foe.)
            let spear = d(&["bone"], CastType::Bolt).with(Modifier::Filter {
                who: TargetFilter::Enemies,
            });
            let design = if rank == Rank::Master && !sight.friend_near {
                spear.with(Modifier::Split { count: 3 })
            } else {
                spear
            };
            Choice::at(design, Put::Target)
        }
        Vocation::Stormcaller => {
            if crowded {
                let design = match rank {
                    Rank::Hedge => d(&["push"], CastType::Cone),
                    _ => d(&["storm"], CastType::Cone),
                };
                return Choice::at(design, Put::Target);
            }
            if sight.open_sky && sight.storm < STORM_UP {
                return Choice::at(d(&["storm"], CastType::Rain), Put::Sky);
            }
            if sight.soaked && roll >= 0.7 {
                return Choice::at(d(&["frost"], CastType::Bolt), Put::Target);
            }
            let design = if rank != Rank::Hedge && !sight.friend_near {
                d(&["storm"], CastType::Chain)
            } else {
                d(&["storm"], CastType::Bolt)
            };
            Choice::at(design, Put::Target)
        }
        Vocation::Magus => magus(rank, sight, roll, crowded),
    }
}

/// What a trained magus throws at a foe it sees gathering a spell ([`READ_SECS`] into it,
/// within [`JOLT_M`]): the quickest bolt it has, to break the gathering. Only where the jolt
/// would land before the spell leaves ([`JOLT_MPS`]): a quick spell it lets come, and
/// answers otherwise ([`steps_out`], its ward). Whoever runs the magus may throw the jolt at
/// once, outside its body's attacks, no more often than [`READ_AGAIN_SECS`]: so a long spell
/// is gathered behind a ward, out of its sight, or after its jolt has been drawn.
pub fn reads(rank: Rank, sight: &Sight) -> Option<Choice> {
    let lands_in = rank.gather_secs() * QUICK_K + sight.range_m / JOLT_MPS;
    (rank != Rank::Hedge
        && sight.target_gathers >= READ_SECS
        && sight.range_m <= JOLT_M
        && sight.target_gather_left >= lands_in)
        .then(|| Choice::quick(d(&["storm"], CastType::Bolt), Put::Target, rank))
}

/// What a trained magus does to a foe that charges it ([`CHARGE_MPS`]) or stands on its toes
/// ([`CROWDED_M`]) inside a gust's reach ([`GUST_REACH_M`]): the gust, quick, to blow it
/// back. Whoever runs the magus may throw it at once, outside its body's attacks, like
/// [`reads`]; no more often than [`GUST_AGAIN_SECS`].
pub fn rushed(rank: Rank, sight: &Sight) -> Option<Choice> {
    (rank != Rank::Hedge
        && !sight.gusted
        && !sight.target.frozen
        && sight.range_m <= GUST_REACH_M
        && (sight.closing >= CHARGE_MPS || sight.range_m < CROWDED_M))
        .then(|| Choice::quick(d(&["wind"], CastType::Cone), Put::Target, rank))
}

/// Something that falls where a foe stands: where it lands, how wide it harms, how soon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Falling {
    pub ground: DVec3,
    pub radius: f32,
    pub eta: f32,
}

/// How long a magus of `rank` looks at a rock that falls on it before it moves, s (`None`:
/// a hedge magus has not learnt to look up).
pub fn dodge_react_secs(rank: Rank) -> Option<f32> {
    match rank {
        Rank::Hedge => None,
        Rank::Journeyman => Some(DODGE_REACT_SECS[0]),
        Rank::Master => Some(DODGE_REACT_SECS[1]),
    }
}

/// How long after it stepped out from under a rock a magus of `rank` can do it again, s.
pub fn dodge_again_secs(rank: Rank) -> f64 {
    match rank {
        Rank::Master => DODGE_AGAIN_SECS[1],
        _ => DODGE_AGAIN_SECS[0],
    }
}

/// A trained magus under a falling rock blinks out of its ring: the quick blink and where
/// to, for one of `rank` at `me` whose foe stands at `foe`. It leaves across the ring's edge
/// the short way; standing in the middle it goes to the side of its foe that `roll` picks,
/// and a little back. `None` for a hedge magus, for one that does not stand in the ring,
/// when the rock would land before the blink left, and when the ring is wider than a blink
/// carries ([`BLINK_M`]): then it stands and wards.
pub fn steps_out(
    rank: Rank,
    me: DVec3,
    foe: DVec3,
    falling: &Falling,
    roll: f32,
) -> Option<(Choice, DVec3)> {
    dodge_react_secs(rank)?;
    let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
    let off = flat(me - falling.ground);
    let from_middle = off.length();
    let choice = Choice::quick(d(&["blink"], CastType::OnSelf), Put::Away, rank);
    let secs = choice.gather_secs(Vocation::Magus, rank);
    if from_middle >= f64::from(falling.radius) || falling.eta < secs + DODGE_LATE_SECS {
        return None;
    }
    let out = if from_middle > 1.0 {
        off / from_middle
    } else {
        let back = flat(me - foe).try_normalize().unwrap_or(DVec3::Z);
        let side = DVec3::new(-back.z, 0.0, back.x) * if roll < 0.5 { -1.0 } else { 1.0 };
        (side + back * 0.5).normalize()
    };
    // (From the middle the way out is not along `off`: the whole radius, to be sure.)
    let inside = if from_middle > 1.0 { from_middle } else { 0.0 };
    let far = f64::from(falling.radius + DODGE_SPARE_M) - inside;
    (far <= f64::from(BLINK_M)).then(|| (choice, me + out * far.max(3.0)))
}

/// A magus's choice once it is not making room with its first gust ([`choose_for`]).
fn magus(rank: Rank, sight: &Sight, roll: f32, crowded: bool) -> Choice {
    let trained = rank != Rank::Hedge;
    let master = rank == Rank::Master;
    if crowded {
        // (It gusted a moment ago and has no room to blink: the cone again.)
        return Choice::quick(d(&["wind"], CastType::Cone), Put::Target, rank);
    }
    if let Some(jolt) = reads(rank, sight) {
        return jolt;
    }
    if master && sight.hurt >= IMAGE_HURT && !sight.imaged {
        return Choice::quick(d(&["phantasm"], CastType::OnSelf), Put::Target, rank);
    }
    let far = sight.range_m >= FAR_M;
    // A foe that charges it is too quick for a wall: the gust, begun so that it leaves as
    // the foe comes into its reach (and thrown at once by whoever runs it when its hands are
    // free: `rushed`).
    let charged = sight.closing >= CHARGE_MPS;
    let quick = rank.gather_secs() * QUICK_K;
    if trained && charged && !sight.gusted && sight.range_m <= GUST_REACH_M + sight.closing * quick
    {
        return Choice::quick(d(&["wind"], CastType::Cone), Put::Target, rank);
    }
    // A foe that walks at it: a wall of fire across the way. (It is no sky spell: a magus
    // that has just thrown one still has this in hand.)
    let walked_at = sight.closing >= RUSH_MPS && (!charged || !trained);
    if !sight.waits && !far && walked_at && !sight.walled {
        return Choice::great(d(&["fire"], CastType::Wall), Put::Between, WALL_SECS);
    }
    if !sight.waits && !sight.spent {
        let clear = !sight.friend_near;
        let meteor = || {
            Choice::great(
                d(&["stone", "fire"], CastType::Rain),
                Put::Ground,
                METEOR_SECS,
            )
        };
        // A foe that cannot leave the ring gets the heaviest thing there is.
        if master && clear && sight.target_held {
            return meteor();
        }
        if far && clear {
            if master && roll < 0.65 {
                return meteor();
            }
            if trained {
                return Choice::great(d(&["fire"], CastType::Rain), Put::Ground, RAIN_SECS);
            }
        }
        if trained && clear && sight.target_still >= STILL_SECS && !sight.target_held {
            return Choice::great(d(&["bone"], CastType::Area), Put::Ground, PRISON_SECS);
        }
        if master && !far && clear && roll < 0.3 {
            return Choice::great(d(&["wind"], CastType::Lob), Put::Target, CYCLONE_SECS);
        }
    }
    Choice::at(choose(rank, sight, roll), Put::Target)
}

// ------------------------------------------------------------------------------- turns

/// After a great spell has landed, nobody of that side begins another at the same target
/// for this long, s.
pub const TURN_GAP_SECS: f64 = 1.2;

/// Whose turn it is. Three casters who each drop a meteor on the same foe in the same second
/// are not a fight anyone can read, so of the casters that share a target only one gathers a
/// great spell ([`Choice::great`]) at a time, and the next begins [`TURN_GAP_SECS`] after
/// that one has landed (FromSoftware's and Capcom's groups attack by the same token). The
/// others throw bolts meanwhile. Whoever runs the casters keeps one of these and one clock.
#[derive(Resource, Debug, Clone, Default)]
pub struct Turns {
    /// By target: who holds the turn, and when its spell will have landed.
    held: HashMap<Entity, (Entity, f64)>,
}

impl Turns {
    /// Must `who` wait before it begins a great spell at `target`?
    pub fn waits(&self, target: Entity, who: Entity, now: f64) -> bool {
        self.held
            .get(&target)
            .is_some_and(|&(by, until)| by != who && now < until + TURN_GAP_SECS)
    }

    /// `who` begins a great spell at `target` that will have landed at `lands_at`.
    pub fn take(&mut self, target: Entity, who: Entity, lands_at: f64) {
        self.held.insert(target, (who, lands_at));
    }

    /// `who`'s great spell broke in its hands (or it fell): its turn ends now, so the next
    /// may begin after the gap.
    pub fn drop_of(&mut self, who: Entity, now: f64) {
        for (by, until) in self.held.values_mut() {
            if *by == who && *until > now {
                *until = now;
            }
        }
    }

    /// Forget turns long over.
    pub fn tidy(&mut self, now: f64) {
        self.held
            .retain(|_, (_, until)| now < *until + TURN_GAP_SECS);
    }
}

/// Where a [`Put`] is in the world, for a foe at `me` whose target is at `target` (feet):
/// `None` for [`Put::Target`], [`Put::Corpse`] and [`Put::Ground`], which follow a body.
pub fn put_at(put: Put, me: DVec3, target: DVec3) -> Option<DVec3> {
    let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
    match put {
        Put::Target | Put::Corpse | Put::Ground => None,
        Put::Between => Some(me.lerp(target, f64::from(RAISE_AT))),
        Put::Away => {
            let away = flat(me - target).try_normalize().unwrap_or(DVec3::Z);
            Some(me + away * f64::from(BLINK_M))
        }
        Put::Sky => Some(target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    trait HasEffect {
        fn has_effect(&self, key: &str) -> bool;
    }

    impl HasEffect for SpellDesign {
        fn has_effect(&self, key: &str) -> bool {
            self.effects.iter().any(|e| e == key)
        }
    }

    #[test]
    fn a_crowded_caster_makes_room_and_a_far_one_throws_bolts() {
        let near = Sight {
            range_m: 2.5,
            ..Default::default()
        };
        let far = Sight {
            range_m: 14.0,
            ..Default::default()
        };
        let gust = choose(Rank::Hedge, &near, 0.1);
        assert!(gust.has_effect("push") && gust.cast == CastType::Cone);
        let cone = choose(Rank::Journeyman, &near, 0.1);
        assert!(cone.has_effect("frost") && cone.cast == CastType::Cone);
        for roll in [0.0, 0.3, 0.69, 0.71, 0.99] {
            let bolt = choose(Rank::Hedge, &far, roll);
            assert_eq!(bolt.cast, CastType::Bolt);
            assert!(bolt.has_effect("fire") || bolt.has_effect("frost"));
            assert!(
                bolt.modifiers.is_empty(),
                "a hedge caster's bolts are plain"
            );
        }
    }

    #[test]
    fn a_hedge_caster_combos_with_what_the_target_carries() {
        let at = |target: TargetState| Sight {
            range_m: 12.0,
            target,
            ..Default::default()
        };
        let frosted = at(TargetState {
            frost_aura: true,
            ..Default::default()
        });
        assert!(choose(Rank::Hedge, &frosted, 0.9).has_effect("fire"));
        let burning = at(TargetState {
            fire: true,
            ..Default::default()
        });
        assert!(choose(Rank::Hedge, &burning, 0.1).has_effect("frost"));
    }

    #[test]
    fn nobody_throws_a_blast_into_their_own_gang() {
        // A master's fire is a blast, its storm a chain; with a friend beside the target both
        // become one plain bolt.
        for roll in [0.0, 0.2, 0.5, 0.7, 0.9, 0.99] {
            let clear = Sight {
                range_m: 15.0,
                ..Default::default()
            };
            let crowded = Sight {
                friend_near: true,
                ..clear
            };
            let open = choose(Rank::Master, &clear, roll);
            let held = choose(Rank::Master, &crowded, roll);
            assert_eq!(open.effects[0], held.effects[0]);
            assert_ne!(held.cast, CastType::Chain);
            assert!(
                !held
                    .modifiers
                    .iter()
                    .any(|m| matches!(m, Modifier::Blast { .. }))
            );
        }
    }

    #[test]
    fn a_hedge_casters_nerve_goes_when_it_is_hurt_and_a_masters_never() {
        assert_eq!(nerve(Rank::Hedge, 0.8), (0.0, 0.0));
        assert_eq!(nerve(Rank::Hedge, 0.3), (PANIC_FIZZLE, PANIC_SPILL));
        assert_eq!(nerve(Rank::Journeyman, 0.3), (0.0, 0.0));
        assert_eq!(nerve(Rank::Master, 0.01), (0.0, 0.0));
        assert_eq!(Rank::of_level(4), Rank::Hedge);
        assert_eq!(Rank::of_level(20), Rank::Journeyman);
        assert_eq!(Rank::of_level(60), Rank::Master);
        // The less craft, the longer the tell.
        assert!(Rank::Hedge.gather_secs() > Rank::Journeyman.gather_secs());
        assert!(Rank::Journeyman.gather_secs() > Rank::Master.gather_secs());
    }

    #[test]
    fn a_hedge_casters_ward_is_brief_and_only_stops_a_bolt() {
        for (rank, level) in [(Rank::Hedge, 4), (Rank::Journeyman, 20), (Rank::Master, 60)] {
            let c = FoeCaster::new(rank, 1).caster(level, 3);
            let spell = c.compile(&ward(rank), 0.0).expect("it can weave its ward");
            assert!(
                (spell.payload.shield_secs - rank.ward_secs()).abs() < 0.01,
                "{rank:?}: its ward stands {} s",
                spell.payload.shield_secs
            );
            assert!(ward_cost(&c, rank) > 0.0);
        }
        assert!(Rank::Hedge.ward_secs() < Rank::Journeyman.ward_secs());
        assert!(!Rank::Hedge.throws_back());
        assert!(Rank::Journeyman.throws_back() && Rank::Master.throws_back());
    }

    #[test]
    fn a_foes_caster_can_cast_its_whole_list() {
        for (rank, level) in [(Rank::Hedge, 4), (Rank::Journeyman, 20), (Rank::Master, 60)] {
            let foe = FoeCaster::new(rank, 7);
            let c = foe.caster(level, 3);
            assert_eq!(c.side, 3);
            let mut designs = vec![ward(rank)];
            for range_m in [2.0, 12.0] {
                for roll in [0.1, 0.5, 0.9] {
                    designs.push(choose(
                        rank,
                        &Sight {
                            range_m,
                            ..Default::default()
                        },
                        roll,
                    ));
                }
            }
            for design in designs {
                let spell = c.compile(&design, 0.0);
                assert!(spell.is_ok(), "{rank:?} {design:?}: {:?}", spell.err());
                assert!(spell.unwrap().cost.mana <= c.max_mana);
            }
        }
    }

    #[test]
    fn a_necromancer_raises_until_it_has_its_dead_then_throws_bone() {
        let far = Sight {
            range_m: 14.0,
            ..Default::default()
        };
        for (rank, keeps) in [(Rank::Hedge, 2), (Rank::Journeyman, 3), (Rank::Master, 4)] {
            assert_eq!(Vocation::Necromancer.keeps(rank), keeps);
            for dead in 0..keeps {
                let c = choose_for(Vocation::Necromancer, rank, &Sight { dead, ..far }, 0.5);
                assert!(c.design.has_effect("raise") && c.design.cast == CastType::Summon);
                assert_eq!(c.put, Put::Between, "its dead stand between it and its foe");
            }
            let full = Sight { dead: keeps, ..far };
            let spear = choose_for(Vocation::Necromancer, rank, &full, 0.5);
            assert!(spear.design.has_effect("bone") && spear.design.cast == CastType::Bolt);
            assert_eq!(spear.put, Put::Target);
        }
        // A body lying near is raised where it lies.
        let corpse = Sight {
            corpse_near: true,
            ..far
        };
        assert_eq!(
            choose_for(Vocation::Necromancer, Rank::Hedge, &corpse, 0.5).put,
            Put::Corpse
        );
        // The others keep no dead and never raise.
        for calling in [Vocation::Hexer, Vocation::Stormcaller] {
            assert_eq!(calling.keeps(Rank::Master), 0);
            assert!(!calling.knits());
            for roll in [0.1, 0.5, 0.9] {
                assert!(
                    !choose_for(calling, Rank::Master, &far, roll)
                        .design
                        .has_effect("raise")
                );
            }
        }
        assert!(Vocation::Necromancer.knits());
        assert!(Vocation::Necromancer.gather_k() > 1.0);
    }

    #[test]
    fn a_hurt_necromancer_drinks_a_near_foe_and_a_crowded_one_frightens_it_off() {
        let full = |range_m: f32, hurt: f32| Sight {
            range_m,
            hurt,
            dead: 4,
            ..Default::default()
        };
        let drain = choose_for(
            Vocation::Necromancer,
            Rank::Journeyman,
            &full(6.0, 0.5),
            0.5,
        );
        assert!(drain.design.has_effect("drain") && drain.design.cast == CastType::Tether);
        // Unhurt, or too far, it is the spear.
        for sight in [full(6.0, 0.1), full(12.0, 0.5)] {
            let c = choose_for(Vocation::Necromancer, Rank::Journeyman, &sight, 0.5);
            assert!(c.design.has_effect("bone"));
        }
        let fear = choose_for(
            Vocation::Necromancer,
            Rank::Journeyman,
            &full(2.5, 0.0),
            0.5,
        );
        assert!(fear.design.has_effect("fear") && fear.design.cast == CastType::Cone);
        let shove = choose_for(Vocation::Necromancer, Rank::Hedge, &full(2.5, 0.0), 0.5);
        assert!(shove.design.has_effect("push"));
    }

    #[test]
    fn a_stormcaller_calls_the_storm_first_and_only_under_open_sky() {
        let open = Sight {
            range_m: 14.0,
            open_sky: true,
            ..Default::default()
        };
        let call = choose_for(Vocation::Stormcaller, Rank::Journeyman, &open, 0.5);
        assert!(call.design.has_effect("storm") && call.design.cast == CastType::Rain);
        assert_eq!(call.put, Put::Sky);
        // With the storm up it throws lightning: a chain when trained and no friend is near.
        let up = Sight { storm: 0.8, ..open };
        let chain = choose_for(Vocation::Stormcaller, Rank::Journeyman, &up, 0.5);
        assert_eq!(chain.design.cast, CastType::Chain);
        let held = Sight {
            friend_near: true,
            ..up
        };
        assert_eq!(
            choose_for(Vocation::Stormcaller, Rank::Journeyman, &held, 0.5)
                .design
                .cast,
            CastType::Bolt
        );
        assert_eq!(
            choose_for(Vocation::Stormcaller, Rank::Hedge, &up, 0.5)
                .design
                .cast,
            CastType::Bolt
        );
        // A soaked foe freezes in half the hits: frost now and then.
        let soaked = Sight { soaked: true, ..up };
        assert!(
            choose_for(Vocation::Stormcaller, Rank::Journeyman, &soaked, 0.9)
                .design
                .has_effect("frost")
        );
        // Under a roof it never calls.
        let roof = Sight {
            open_sky: false,
            ..open
        };
        for roll in [0.1, 0.5, 0.9] {
            let c = choose_for(Vocation::Stormcaller, Rank::Master, &roof, roll);
            assert_ne!(c.design.cast, CastType::Rain);
        }
    }

    #[test]
    fn the_trained_blink_out_of_a_crowd_and_a_hedge_caster_cannot() {
        let crowded = Sight {
            range_m: 2.5,
            can_blink: true,
            dead: 4,
            ..Default::default()
        };
        for calling in Vocation::ALL {
            // (A magus gusts first; crowded again, it is as the others.)
            let crowded = Sight {
                gusted: calling == Vocation::Magus,
                ..crowded
            };
            for rank in [Rank::Journeyman, Rank::Master] {
                let c = choose_for(calling, rank, &crowded, 0.5);
                assert!(c.design.has_effect("blink"), "{calling:?} {rank:?}");
                assert_eq!(c.put, Put::Away);
                // No room, no blink: the cone that makes room.
                let boxed = Sight {
                    can_blink: false,
                    ..crowded
                };
                let cone = choose_for(calling, rank, &boxed, 0.5);
                assert_eq!(cone.design.cast, CastType::Cone);
            }
            let hedge = choose_for(calling, Rank::Hedge, &crowded, 0.5);
            let shove = if calling == Vocation::Magus {
                "wind"
            } else {
                "push"
            };
            assert!(hedge.design.has_effect(shove), "{calling:?}");
        }
        // Away is straight back from the foe, on the flat.
        let me = DVec3::new(0.0, 1.0, 0.0);
        let foe = DVec3::new(0.0, 0.0, -3.0);
        let to = put_at(Put::Away, me, foe).unwrap();
        assert!((to - DVec3::new(0.0, 1.0, f64::from(BLINK_M))).length() < 1e-6);
        let between = put_at(Put::Between, DVec3::ZERO, DVec3::new(10.0, 0.0, 0.0)).unwrap();
        assert!((between.x - 10.0 * f64::from(RAISE_AT)).abs() < 1e-6);
        assert_eq!(put_at(Put::Target, me, foe), None);
    }

    #[test]
    fn every_calling_can_cast_its_whole_list_at_every_rank() {
        for calling in Vocation::ALL {
            assert_eq!(Vocation::from_key(calling.key()), Some(calling));
            for (rank, level) in [(Rank::Hedge, 4), (Rank::Journeyman, 20), (Rank::Master, 60)] {
                let c = FoeCaster::of(calling, rank, 7).caster(level, 3);
                let sights = [2.0f32, 6.0, 14.0].into_iter().flat_map(|range_m| {
                    [0u32, 9].into_iter().flat_map(move |dead| {
                        [false, true].into_iter().flat_map(move |open| {
                            [0.0f32, 0.9].into_iter().map(move |storm| Sight {
                                range_m,
                                dead,
                                hurt: 0.6,
                                open_sky: open,
                                storm,
                                soaked: storm > 0.5,
                                can_blink: open,
                                ..Default::default()
                            })
                        })
                    })
                });
                // What a magus answers: a rush, a long gathering, a foe that stands or is
                // held, its own gust and images behind it.
                let sights = sights.flat_map(|s| {
                    [
                        s,
                        Sight { closing: 4.0, ..s },
                        Sight {
                            target_gathers: 1.0,
                            target_gather_left: 2.0,
                            ..s
                        },
                        Sight {
                            target_still: 3.0,
                            hurt: 0.1,
                            ..s
                        },
                        Sight {
                            target_held: true,
                            imaged: true,
                            gusted: true,
                            ..s
                        },
                        Sight {
                            imaged: true,
                            gusted: true,
                            ..s
                        },
                    ]
                });
                for sight in sights {
                    for roll in [0.1, 0.5, 0.9] {
                        let choice = choose_for(calling, rank, &sight, roll);
                        let spell = c.compile(&choice.design, 0.0);
                        assert!(
                            spell.is_ok(),
                            "{calling:?} {rank:?} {:?}: {:?}",
                            choice.design,
                            spell.err()
                        );
                        assert!(spell.unwrap().cost.mana <= c.max_mana);
                    }
                }
            }
        }
    }

    /// What a magus at `rank` does about `sight`, by the spell's effects and cast.
    fn magus_does(rank: Rank, sight: &Sight, roll: f32) -> Choice {
        choose_for(Vocation::Magus, rank, sight, roll)
    }

    #[test]
    fn a_magus_answers_what_its_foe_does() {
        let mid = Sight {
            range_m: 8.0,
            ..Default::default()
        };
        let far = Sight {
            range_m: 15.0,
            ..Default::default()
        };
        // One who walks at it: a wall of fire across the way, between the two. (A hedge
        // magus has nothing better for one who runs either.)
        for (rank, closing) in [
            (Rank::Hedge, 2.0),
            (Rank::Hedge, 4.0),
            (Rank::Journeyman, 2.0),
            (Rank::Master, 2.0),
        ] {
            let c = magus_does(rank, &Sight { closing, ..mid }, 0.9);
            assert!(c.design.has_effect("fire") && c.design.cast == CastType::Wall);
            assert_eq!(
                (c.put, c.gather, c.great),
                (Put::Between, Some(WALL_SECS), true)
            );
        }
        // One who stands still: closed in bone, by the trained.
        let still = Sight {
            target_still: 2.0,
            ..mid
        };
        for rank in [Rank::Journeyman, Rank::Master] {
            let c = magus_does(rank, &still, 0.9);
            assert!(c.design.has_effect("bone") && c.design.cast == CastType::Area);
            assert_eq!((c.put, c.gather), (Put::Ground, Some(PRISON_SECS)));
        }
        assert!(!magus_does(Rank::Hedge, &still, 0.9).great);
        // One who is held gets a master's meteor, and is not closed in twice.
        let held = Sight {
            target_held: true,
            ..still
        };
        let c = magus_does(Rank::Master, &held, 0.9);
        assert!(c.design.has_effect("stone") && c.design.cast == CastType::Rain);
        assert_eq!((c.put, c.gather), (Put::Ground, Some(METEOR_SECS)));
        assert!(
            !magus_does(Rank::Journeyman, &held, 0.9)
                .design
                .has_effect("bone")
        );
        // One who keeps far: a master's meteor most times, else (and from a journeyman) a
        // rain of fire. A hedge magus has only its bolts for that.
        let c = magus_does(Rank::Master, &far, 0.2);
        assert!(c.design.has_effect("stone") && c.design.cast == CastType::Rain);
        for (rank, roll) in [(Rank::Master, 0.9), (Rank::Journeyman, 0.2)] {
            let c = magus_does(rank, &far, roll);
            assert!(!c.design.has_effect("stone") && c.design.cast == CastType::Rain);
            assert_eq!(
                (c.put, c.gather, c.great),
                (Put::Ground, Some(RAIN_SECS), true)
            );
        }
        let c = magus_does(Rank::Hedge, &far, 0.2);
        assert_eq!(
            (c.design.cast, c.great, c.gather),
            (CastType::Bolt, false, None)
        );
        // Now and then a master sends a cyclone at one who stands off in the middle.
        let c = magus_does(Rank::Master, &mid, 0.1);
        assert!(c.design.has_effect("wind") && c.design.cast == CastType::Lob);
        assert_eq!((c.gather, c.great), (Some(CYCLONE_SECS), true));
        assert!(!magus_does(Rank::Master, &mid, 0.5).great);
    }

    #[test]
    fn a_trained_magus_blows_back_a_foe_that_charges_it() {
        let charge = Sight {
            range_m: 5.0,
            closing: 4.5,
            ..Default::default()
        };
        for rank in [Rank::Journeyman, Rank::Master] {
            let c = rushed(rank, &charge).expect("a gust");
            assert!(c.design.has_effect("wind") && c.design.cast == CastType::Cone);
            assert!(!c.great && c.gather_secs(Vocation::Magus, rank) < rank.gather_secs());
        }
        // Not from beyond the cone, not at a walk (that is a wall's work), not twice in a
        // breath, not by a hedge magus; and one that stands on its toes is blown back too.
        assert_eq!(
            rushed(
                Rank::Master,
                &Sight {
                    range_m: 7.0,
                    ..charge
                }
            ),
            None
        );
        let walks = Sight {
            closing: 1.8,
            ..charge
        };
        assert_eq!(rushed(Rank::Master, &walks), None);
        assert_eq!(
            magus_does(Rank::Master, &walks, 0.5).design.cast,
            CastType::Wall
        );
        assert_eq!(
            rushed(
                Rank::Master,
                &Sight {
                    gusted: true,
                    ..charge
                }
            ),
            None
        );
        assert_eq!(rushed(Rank::Hedge, &charge), None);
        let close = Sight {
            range_m: 3.0,
            ..Default::default()
        };
        assert!(rushed(Rank::Journeyman, &close).is_some());
        // Its body begins the same gust when the runner is still a little out: the gust
        // leaves as the runner comes into reach. No wall is begun against a runner.
        let coming = Sight {
            range_m: 7.0,
            ..charge
        };
        let c = magus_does(Rank::Master, &coming, 0.5);
        assert!(c.design.has_effect("wind") && c.design.cast == CastType::Cone && !c.great);
        let out = Sight {
            range_m: 9.5,
            ..charge
        };
        assert!(!magus_does(Rank::Master, &out, 0.9).great);
        // A wall is in hand right after a sky spell, and not again while one burns.
        let after = Sight {
            range_m: 8.0,
            spent: true,
            ..walks
        };
        assert_eq!(
            magus_does(Rank::Master, &after, 0.5).design.cast,
            CastType::Wall
        );
        let burning = Sight {
            walled: true,
            ..after
        };
        assert!(!magus_does(Rank::Master, &burning, 0.5).great);
    }

    #[test]
    fn a_trained_magus_steps_out_from_under_a_falling_rock() {
        let me = DVec3::new(0.0, 0.0, 0.0);
        let foe = DVec3::new(0.0, 0.0, -12.0);
        let rock = Falling {
            ground: me,
            radius: 3.9,
            eta: 1.2,
        };
        // In the middle of the ring: out to one side of its foe and a little back, past the
        // edge with room to spare, on a quick blink.
        for (roll, side) in [(0.2, 1.0), (0.8, -1.0)] {
            let (c, to) = steps_out(Rank::Master, me, foe, &rock, roll).expect("it goes");
            assert!(c.design.has_effect("blink") && c.put == Put::Away && !c.great);
            assert!(c.gather_secs(Vocation::Magus, Rank::Master) < 0.6);
            let out = to.distance(rock.ground) as f32;
            assert!(
                out >= rock.radius + DODGE_SPARE_M - 1e-3 && out <= BLINK_M,
                "{out}"
            );
            assert!(to.x * side > 3.0 && to.z > 1.0, "{to}");
        }
        // Near the edge: the short way out, straight across it.
        let near_edge = DVec3::new(3.0, 0.0, 0.0);
        let (_, to) = steps_out(Rank::Master, near_edge, foe, &rock, 0.2).unwrap();
        assert!(to.x > f64::from(rock.radius + DODGE_SPARE_M) - 1e-3 && to.z.abs() < 1e-6);
        // Not in the ring, a hedge magus, a rock about to land, a ring too wide to leave.
        let outside = DVec3::new(4.5, 0.0, 0.0);
        assert_eq!(steps_out(Rank::Master, outside, foe, &rock, 0.2), None);
        assert_eq!(steps_out(Rank::Hedge, me, foe, &rock, 0.2), None);
        let late = Falling { eta: 0.5, ..rock };
        assert_eq!(steps_out(Rank::Master, me, foe, &late, 0.2), None);
        // (A guild-trained magus gathers its blink for 0.72 s: the same rock, seen 0.4 s
        // later, is too late for it and not for a master.)
        let later = Falling { eta: 0.8, ..rock };
        assert!(steps_out(Rank::Master, me, foe, &later, 0.2).is_some());
        assert_eq!(steps_out(Rank::Journeyman, me, foe, &later, 0.2), None);
        let wide = Falling {
            radius: 7.0,
            ..rock
        };
        assert_eq!(steps_out(Rank::Master, me, foe, &wide, 0.2), None);
        assert_eq!(dodge_react_secs(Rank::Hedge), None);
        assert!(dodge_again_secs(Rank::Master) < dodge_again_secs(Rank::Journeyman));
        assert!(dodge_react_secs(Rank::Master) < dodge_react_secs(Rank::Journeyman));
    }

    #[test]
    fn a_magus_reads_a_gathering_and_breaks_it_fast() {
        let gathers = Sight {
            range_m: 9.0,
            target_gathers: 0.6,
            target_gather_left: 1.4,
            closing: 2.0,
            ..Default::default()
        };
        for rank in [Rank::Journeyman, Rank::Master] {
            let c = magus_does(rank, &gathers, 0.5);
            assert!(c.design.has_effect("storm") && c.design.cast == CastType::Bolt);
            // Faster than its own bolts, and a master's in about half a second.
            let secs = c.gather_secs(Vocation::Magus, rank);
            assert!(secs < rank.gather_secs() && !c.great);
            if rank == Rank::Master {
                assert!((0.4..=0.6).contains(&secs), "{secs}");
            }
        }
        // A gathering it has had no time to read, one too far off, and a hedge magus: no.
        let fresh = Sight {
            target_gathers: 0.1,
            ..gathers
        };
        assert_eq!(
            magus_does(Rank::Master, &fresh, 0.5).design.cast,
            CastType::Wall
        );
        let c = magus_does(Rank::Hedge, &gathers, 0.5);
        assert_eq!(c.design.cast, CastType::Wall);
        // A spell that leaves before the jolt would land is let come: no jolt is wasted on
        // it (a master's lands 0.51 + 9 / 35 s after it is thrown).
        let quick = Sight {
            target_gather_left: 0.6,
            ..gathers
        };
        assert_eq!(reads(Rank::Master, &quick), None);
        assert!(
            reads(
                Rank::Master,
                &Sight {
                    target_gather_left: 0.8,
                    ..gathers
                }
            )
            .is_some()
        );
        assert_eq!(
            reads(
                Rank::Journeyman,
                &Sight {
                    target_gather_left: 0.8,
                    ..gathers
                }
            ),
            None
        );
        // A plain choice is gathered for the rank's own time.
        let bolt = magus_does(
            Rank::Master,
            &Sight {
                range_m: 8.0,
                ..Default::default()
            },
            0.9,
        );
        assert_eq!(
            bolt.gather_secs(Vocation::Magus, Rank::Master),
            Rank::Master.gather_secs()
        );
    }

    #[test]
    fn a_magus_gusts_whoever_crowds_it_then_leaves() {
        let crowded = Sight {
            range_m: 2.5,
            can_blink: true,
            ..Default::default()
        };
        for rank in [Rank::Hedge, Rank::Journeyman, Rank::Master] {
            let c = magus_does(rank, &crowded, 0.5);
            assert!(c.design.has_effect("wind") && c.design.cast == CastType::Cone);
            assert!(c.gather.is_some_and(|g| g < rank.gather_secs()) && !c.great);
        }
        let again = Sight {
            gusted: true,
            ..crowded
        };
        assert!(
            magus_does(Rank::Master, &again, 0.5)
                .design
                .has_effect("blink")
        );
        assert!(
            magus_does(Rank::Hedge, &again, 0.5)
                .design
                .has_effect("wind")
        );
    }

    #[test]
    fn a_hurt_master_steps_into_its_images_once() {
        let hurt = Sight {
            range_m: 9.0,
            hurt: 0.5,
            ..Default::default()
        };
        let c = magus_does(Rank::Master, &hurt, 0.5);
        assert!(c.design.has_effect("phantasm") && c.design.cast == CastType::OnSelf);
        let after = Sight {
            imaged: true,
            ..hurt
        };
        assert!(
            !magus_does(Rank::Master, &after, 0.5)
                .design
                .has_effect("phantasm")
        );
        assert!(
            !magus_does(Rank::Journeyman, &hurt, 0.5)
                .design
                .has_effect("phantasm")
        );
    }

    #[test]
    fn a_magus_throws_one_great_spell_then_bolts_and_never_a_blast_on_its_own() {
        let far = Sight {
            range_m: 15.0,
            target_still: 3.0,
            closing: 0.0,
            ..Default::default()
        };
        for (spent, waits) in [(true, false), (false, true), (true, true)] {
            for roll in [0.1, 0.5, 0.9] {
                let c = magus_does(
                    Rank::Master,
                    &Sight {
                        spent,
                        waits,
                        ..far
                    },
                    roll,
                );
                assert!(!c.great && c.gather.is_none(), "{spent} {waits} {roll}");
            }
        }
        // One of its own by the target: no meteor, no rain, no prison there.
        let own = Sight {
            friend_near: true,
            ..far
        };
        for roll in [0.1, 0.5, 0.9] {
            assert!(!magus_does(Rank::Master, &own, roll).great);
        }
        // (A wall across a rush stands between the two, away from whoever is at the foe.)
        let rush = Sight {
            range_m: 8.0,
            closing: 2.5,
            friend_near: true,
            ..Default::default()
        };
        assert_eq!(
            magus_does(Rank::Master, &rush, 0.5).design.cast,
            CastType::Wall
        );
    }

    #[test]
    fn casters_at_one_target_take_turns_with_their_great_spells() {
        let [hero, friend, a, b] = [1, 2, 3, 4].map(|i| Entity::from_raw_u32(i).unwrap());
        let mut turns = Turns::default();
        assert!(!turns.waits(hero, a, 0.0));
        // A begins a meteor that lands at 3.6: B waits until the gap after it is over.
        turns.take(hero, a, 3.6);
        assert!(!turns.waits(hero, a, 1.0), "its own turn does not hold it");
        assert!(turns.waits(hero, b, 1.0));
        assert!(turns.waits(hero, b, 3.6 + TURN_GAP_SECS - 0.01));
        assert!(!turns.waits(hero, b, 3.6 + TURN_GAP_SECS));
        // Another target is another turn.
        assert!(!turns.waits(friend, b, 1.0));
        // A's cast breaks at 1.5: B may begin a gap after that, not after 3.6.
        turns.drop_of(a, 1.5);
        assert!(turns.waits(hero, b, 1.5 + TURN_GAP_SECS - 0.01));
        assert!(!turns.waits(hero, b, 1.5 + TURN_GAP_SECS));
        // A turn already over is not made longer by dropping it.
        turns.take(friend, b, 2.0);
        turns.drop_of(b, 5.0);
        assert!(!turns.waits(friend, a, 2.0 + TURN_GAP_SECS));
        turns.tidy(100.0);
        assert!(turns.held.is_empty());
    }

    #[test]
    fn two_foes_roll_differently_and_each_repeats() {
        let mut a = FoeCaster::new(Rank::Hedge, 1);
        let mut b = FoeCaster::new(Rank::Hedge, 2);
        let mut a2 = FoeCaster::new(Rank::Hedge, 1);
        let ra: Vec<f32> = (0..8).map(|_| a.roll()).collect();
        let rb: Vec<f32> = (0..8).map(|_| b.roll()).collect();
        let ra2: Vec<f32> = (0..8).map(|_| a2.roll()).collect();
        assert_eq!(ra, ra2);
        assert_ne!(ra, rb);
        assert!(ra.iter().all(|r| (0.0..=1.0).contains(r)));
    }
}
