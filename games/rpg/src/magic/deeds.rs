//! Magic's deeds for the rules' titles (`engine_rpg::titles`): what the hero has done with
//! spells is counted there, and the powers of the titles they wear are honoured here.
//!
//! | deed              | counted when                                         | title, power            |
//! |-------------------|------------------------------------------------------|-------------------------|
//! | `wounds_healed`   | a heal of the hero's gives a hurt body health        | Lightbringer, `heal_scale` |
//! | `storm_lightning` | the hero looses a storm spell in a real thunderstorm | Stormcaller, `storm_cost_scale` |
//! | `dead_raised`     | a body stands up as the hero's thrall                | Grave-friend            |
//! | `spills`          | a spell goes off in the hero's hands and they live   | Spill-walker, `spill_harm_scale` |
//!
//! `heal_scale` multiplies what the hero's heals offer ([`super::mend`]). `storm_cost_scale`
//! gives back that share of a storm spell's mana when it is loosed in a real storm.
//! `spill_harm_scale` gives back that share of the health a spill took. `memories_erased`
//! (Unwritten) waits for a spell that erases a memory: there is none yet.
//!
//! A heal that lands is also a treatment of the body's wounds, which the rules keep until
//! they are treated (`engine_rpg::wounds`, `rpg.treat`): an Adept of Vitalism mends every
//! wound at once and leaves no scar, a lesser healer closes the worst of them to a scratch
//! ([`treatment`]), and a Master's heal gives a cut-off limb back (the rules' `regrow`, as
//! their master healer does). A graft of bone stays the rules' own to offer: it corrupts, and
//! nobody should get one by being healed.

use std::collections::{HashMap, HashSet};

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::WeatherState;
use engine::world::combat::BodyInjuries;
use engine_magic::schools::Subclass;
use engine_magic::undead::Thrall;
use engine_magic::{CastOutcome, MagicCaster, Mastery, Mended, SpellCast};
use engine_rpg::Vitals;
use engine_rpg::afflictions::Afflicted;
use engine_rpg::titles::{self, Titles};

use crate::flow::hero;

/// Thunderstorm activity (0..1) from which a storm is a real one.
pub const STORM_AT: f32 = 0.3;
/// A channelled heal counts one wound a body this often, s.
pub const WOUND_EVERY_S: f64 = 1.0;
/// A heal treats a body's wounds this often at most, s (a healing circle ticks).
pub const TREAT_EVERY_S: f64 = 6.0;
/// A spill's harm is measured over this long after the cast, s, and the hero has survived it
/// if they stand at the end.
pub const SPILL_SECS: f64 = 0.6;

/// A power of the titles `who` wears that multiplies (1: none).
pub fn scale(world: &World, who: Entity, key: &str) -> f32 {
    world.get::<Titles>(who).map_or(1.0, |t| t.scale(key))
}

/// The power of an affliction that scales what blood spells cost (`rpg.afflictions`).
pub const BLOOD_SPELLS: &str = "blood_spells_scale";
/// The power of an affliction that takes casting away (a werebeast in its changed shape).
pub const NO_CASTING: &str = "no_casting";

/// A power of what ails `who` that multiplies (1: none).
pub fn ailing_scale(world: &World, who: Entity, key: &str) -> f32 {
    world.get::<Afflicted>(who).map_or(1.0, |a| a.scale(key))
}

/// A spell with blood in it: any of its effects is of the blood element (Drain is).
pub fn is_blood(effects: &[String]) -> bool {
    effects.iter().any(|e| {
        engine_magic::effects::effect(e).and_then(|d| d.element())
            == Some(engine_magic::Element::Blood)
    })
}

/// A thunderstorm is over the world now.
pub fn real_storm(world: &World) -> bool {
    world
        .get_resource::<WeatherState>()
        .is_some_and(|w| w.storm >= STORM_AT)
}

/// The share of `lost` a power that scales harm (0.5: half of it) gives back.
pub fn given_back(lost: f32, harm_scale: f32) -> f32 {
    (lost.max(0.0) * (1.0 - harm_scale.clamp(0.0, 1.0))).max(0.0)
}

/// How a heal by a healer of this mastery in Vitalism treats wounds (the `how` of the rules'
/// `rpg.treat`): a Master gives a cut-off limb back (and mends the rest), an Adept mends
/// every wound, a lesser hand (or no hand: a shrine, a crystal) closes the worst to a
/// scratch, as a strong potion does.
pub fn treatment(mastery: Option<Mastery>, severed: bool) -> &'static str {
    match mastery {
        Some(m) if m >= Mastery::Master && severed => "regrow",
        Some(m) if m >= Mastery::Adept => "mend",
        _ => "potion",
    }
}

/// Whether a body has a wound a heal could close (a cut-off limb is not one: see [`lost`]).
pub fn wounded(inj: &BodyInjuries) -> bool {
    inj.zones
        .iter()
        .any(|z| !z.severed && (z.wound > 0.005 || z.bleeding > 0.0 || z.joint_locked))
}

/// Whether a body has lost a limb (only a Master's heal gives it back).
pub fn lost(inj: &BodyInjuries) -> bool {
    inj.zones.iter().any(|z| z.severed)
}

/// What [`count_deeds`] remembers between frames.
#[derive(Default)]
pub struct Seen {
    mended: MessageCursor<Mended>,
    casts: MessageCursor<SpellCast>,
    /// When a heal last counted a wound on each body.
    wounds: HashMap<Entity, f64>,
    /// When a heal last treated each body's wounds.
    treated: HashMap<Entity, f64>,
    /// The hero's health a frame ago.
    health: Option<f32>,
    /// Spills still being lived through: when the cast went off, the health before it.
    spills: Vec<(f64, f32)>,
    /// The hero's thralls that have been counted.
    thralls: HashSet<Entity>,
}

/// Counts the hero's deeds with magic and gives back what their titles spare them (`Update`,
/// after the heals have reached the rules' health).
pub fn count_deeds(world: &mut World, mut seen: Local<Seen>) {
    let Some(h) = hero(world) else { return };
    let now = world.resource::<Time>().elapsed_secs_f64();
    let health_before = seen.health;
    let vitals = world.get::<Vitals>(h).map(|v| (v.health, v.down));
    seen.health = vitals.map(|v| v.0);

    // Wounds healed: a heal that gave health, once a second a body at most.
    let mended: Vec<Mended> = match world.get_resource::<Messages<Mended>>() {
        Some(m) => seen.mended.read(m).copied().collect(),
        None => Vec::new(),
    };
    // A heal that lands treats the body's wounds, whoever cast it.
    let mut treat: Vec<(Entity, &'static str)> = Vec::new();
    for m in &mended {
        if m.given <= 0.0 && m.offered <= 0.0 {
            continue;
        }
        let mastery = m
            .caster
            .and_then(|c| world.get::<MagicCaster>(c))
            .map(|c| c.mastery(Subclass::Vitalism));
        let Some((hurt, limb)) = world
            .get::<BodyInjuries>(m.target)
            .map(|i| (wounded(i), lost(i)))
        else {
            continue;
        };
        let how = treatment(mastery, limb);
        if seen
            .treated
            .get(&m.target)
            .is_some_and(|t| now - t < TREAT_EVERY_S)
            || !(hurt || how == "regrow")
        {
            continue;
        }
        seen.treated.insert(m.target, now);
        treat.push((m.target, how));
    }
    seen.treated.retain(|_, t| now - *t < 60.0);
    for (who, how) in treat {
        // The rules say it with a WoundMoment, which the game shows as a card.
        let _ = engine::core::registry::call_api(
            world,
            "rpg.treat",
            serde_json::json!({"who": who.to_bits(), "how": how}),
        );
    }

    let mut wounds = 0.0;
    for m in mended {
        if m.caster != Some(h) || m.given <= 0.0 {
            continue;
        }
        let last = seen.wounds.get(&m.target).copied();
        if last.is_none_or(|t| now - t >= WOUND_EVERY_S) {
            seen.wounds.insert(m.target, now);
            wounds += 1.0;
        }
    }
    seen.wounds.retain(|_, t| now - *t < 60.0);
    if wounds > 0.0 {
        titles::count(world, h, "wounds_healed", wounds);
    }

    // Casts: lightning called in a storm, and spells that went off in the hands.
    let casts: Vec<SpellCast> = match world.get_resource::<Messages<SpellCast>>() {
        Some(m) => seen
            .casts
            .read(m)
            .filter(|c| c.caster == h)
            .cloned()
            .collect(),
        None => Vec::new(),
    };
    let storm = real_storm(world);
    for c in casts {
        match c.outcome {
            CastOutcome::Released => {
                let effects = c.spell.design.all_effects();
                let mut back = 0.0;
                if storm && effects.iter().any(|e| e == "storm") {
                    titles::count(world, h, "storm_lightning", 1.0);
                    back += given_back(c.spell.cost.mana, scale(world, h, "storm_cost_scale"));
                }
                // What ails the hero may make blood spells cheaper (vampirism).
                if is_blood(&effects) {
                    back += given_back(c.spell.cost.mana, ailing_scale(world, h, BLOOD_SPELLS));
                }
                if back > 0.0
                    && let Some(mut v) = world.get_mut::<Vitals>(h)
                {
                    v.mana = (v.mana + back).min(v.max_mana);
                }
            }
            CastOutcome::Backfired => {
                // The health before the spill: the harm may land this frame or the next.
                let before = health_before.or(vitals.map(|v| v.0)).unwrap_or(0.0);
                seen.spills.push((now, before));
            }
            _ => {}
        }
    }

    // Spills lived through.
    let due: Vec<(f64, f32)> = seen
        .spills
        .iter()
        .copied()
        .filter(|(at, _)| now - at >= SPILL_SECS)
        .collect();
    seen.spills.retain(|(at, _)| now - at < SPILL_SECS);
    for (_, before) in due {
        let Some((health, down)) = world.get::<Vitals>(h).map(|v| (v.health, v.down)) else {
            continue;
        };
        if down || health <= 0.0 {
            continue;
        }
        let back = given_back(before - health, scale(world, h, "spill_harm_scale"));
        if back > 0.0
            && let Some(mut v) = world.get_mut::<Vitals>(h)
        {
            v.health = (v.health + back).min(v.max_health);
        }
        titles::count(world, h, "spills", 1.0);
    }

    // The dead raised: a body that has just stood up as the hero's.
    let mut q = world.query::<(Entity, &Thrall)>();
    let mine: HashSet<Entity> = q
        .iter(world)
        .filter(|(_, t)| t.cast.caster == Some(h))
        .map(|(e, _)| e)
        .collect();
    let new = mine.difference(&seen.thralls).count();
    seen.thralls = mine;
    if new > 0 {
        titles::count(world, h, "dead_raised", new as f64);
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, count_deeds.after(super::mend));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_adept_mends_every_wound_and_a_lesser_healer_the_worst() {
        assert_eq!(treatment(Some(Mastery::Master), false), "mend");
        assert_eq!(treatment(Some(Mastery::Adept), false), "mend");
        assert_eq!(treatment(Some(Mastery::Apprentice), false), "potion");
        assert_eq!(treatment(None, false), "potion");
        // A limb comes back under a Master's hand, and under no other.
        assert_eq!(treatment(Some(Mastery::Master), true), "regrow");
        assert_eq!(treatment(Some(Mastery::Expert), true), "mend");
        assert_eq!(treatment(None, true), "potion");
        let mut inj = BodyInjuries::default();
        assert!(!wounded(&inj) && !lost(&inj));
        inj.zones[3].severed = true;
        inj.zones[3].wound = 1.0;
        assert!(!wounded(&inj), "a stump is no wound a lesser heal closes");
        assert!(lost(&inj));
        inj.zones[5].bleeding = 0.2;
        assert!(wounded(&inj));
    }

    #[test]
    fn a_spell_with_drain_in_it_is_a_blood_spell() {
        assert!(is_blood(&["drain".to_string()]));
        assert!(is_blood(&["frost".to_string(), "blood".to_string()]));
        assert!(!is_blood(&["fire".to_string(), "heal".to_string()]));
        // A fifth off the cost: a 40 mana spell gives 8 back.
        assert!((given_back(40.0, 0.8) - 8.0).abs() < 1e-4);
    }

    #[test]
    fn a_power_that_halves_harm_gives_half_of_it_back() {
        assert_eq!(given_back(20.0, 0.5), 10.0);
        // No title worn: nothing comes back; nothing lost: nothing to give.
        assert_eq!(given_back(20.0, 1.0), 0.0);
        assert_eq!(given_back(-3.0, 0.5), 0.0);
        // A storm spell of 12 mana at three quarters cost gives 3 back.
        assert!((given_back(12.0, 0.75) - 3.0).abs() < 1e-6);
    }
}
