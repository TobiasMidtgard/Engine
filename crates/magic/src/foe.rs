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

impl Vocation {
    pub const ALL: [Vocation; 3] = [
        Vocation::Hexer,
        Vocation::Necromancer,
        Vocation::Stormcaller,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Vocation::Hexer => "hexer",
            Vocation::Necromancer => "necromancer",
            Vocation::Stormcaller => "stormcaller",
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
}

/// What a foe casts next, and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub design: SpellDesign,
    pub put: Put,
}

impl Choice {
    fn at(design: SpellDesign, put: Put) -> Self {
        Self { design, put }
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
pub fn choose_for(calling: Vocation, rank: Rank, sight: &Sight, roll: f32) -> Choice {
    let crowded = sight.range_m < CROWDED_M && !sight.target.frozen;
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
    }
}

/// Where a [`Put`] is in the world, for a foe at `me` whose target is at `target` (feet):
/// `None` for [`Put::Target`] and [`Put::Corpse`], which follow a body.
pub fn put_at(put: Put, me: DVec3, target: DVec3) -> Option<DVec3> {
    let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
    match put {
        Put::Target | Put::Corpse => None,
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
            assert!(hedge.design.has_effect("push"));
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
