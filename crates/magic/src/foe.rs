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

use engine_core::prelude::*;
use serde::{Deserialize, Serialize};

use crate::caster::MagicCaster;
use crate::design::{CastType, Modifier, SpellDesign};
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
}

impl FoeCaster {
    pub fn new(rank: Rank, seed: u32) -> Self {
        Self {
            rank,
            seed,
            chosen: 0,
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
