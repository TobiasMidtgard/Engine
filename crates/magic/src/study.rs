//! Study (round-28-plan.md): how a caster comes to understand an effect.
//!
//! A common spell is taken up when its effects are known and its school's skill has reached
//! its level (`spellbook`). This module is where the effects come from, for a caster that
//! carries [`Study`]:
//!
//! * **Study.** Every effect has a level in its own school ([`study_level`]). When the
//!   school's skill reaches it the effect is understood: Evocation gives Fire at 1, Frost at
//!   12 and Storm at 20. The first effect of every school is at 1, and the second a little
//!   past the 10 a game's new character may begin with.
//! * **Witness.** Magic met in the world is a lesson. A spell of somebody else's that lands
//!   on the student and hurts is [`HIT_POINTS`] points of insight in each of its effects; a
//!   spell somebody else releases within [`SIGHT_M`] is [`SIGHT_POINTS`] (seen and then
//!   felt, it is one lesson). Each point takes [`POINT_LEVELS`] levels off what the effect
//!   asks. Living through it takes that down to nothing, so three bolts of lightning teach
//!   Storm to anyone (Final Fantasy's Blue Magic: you learn a monster's spell by surviving
//!   it). Watching stops teaching once the effect asks half its level or less: the rest is
//!   skill, or standing in its way.
//!
//! A game can still teach an effect outright (`magic.learn`: a book, a teacher). What is
//! understood goes into [`SpellsKnown`], and the spells follow as they always did.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use serde_json::{Value, json};

use crate::caster::{CastOutcome, MagicCaster, SpellCast};
use crate::effects::{EFFECTS, effect};
use crate::hits::SpellHit;
use crate::schools::Subclass;
use crate::spellbook::SpellsKnown;

/// Levels one point of insight takes off what an effect asks.
pub const POINT_LEVELS: u32 = 4;
/// Points for a spell that lands on the student and hurts, and for one released in sight.
pub const HIT_POINTS: u32 = 2;
pub const SIGHT_POINTS: u32 = 1;
/// Seconds before the same effect teaches again, by a hit and by sight.
pub const HIT_GAP_S: f32 = 2.0;
pub const SIGHT_GAP_S: f32 = 4.0;
/// How far a cast is seen, m.
pub const SIGHT_M: f64 = 15.0;

/// The level of its own school at which study alone gives each effect. An effect that is
/// not here is never studied (a game teaches it).
const LEVELS: &[(&str, u32)] = &[
    // Evocation.
    ("fire", 1),
    ("frost", 12),
    ("storm", 20),
    // Malefice.
    ("blood", 1),
    ("blight", 15),
    ("shadow", 25),
    // Vitalism.
    ("heal", 1),
    ("ward", 12),
    ("haste", 20),
    ("wilds", 30),
    // Necromancy.
    ("drain", 1),
    ("bone", 15),
    ("raise", 25),
    // Shaping.
    ("push", 1),
    ("pull", 8),
    ("wind", 10),
    ("lift", 15),
    ("grip", 20),
    ("stone", 25),
    ("blink", 30),
    ("slam", 35),
    ("blade", 40),
    ("recall", 45),
    ("portal", 55),
    // Pactbinding.
    ("chains", 1),
    ("slow", 12),
    ("shadow_step", 30),
    ("demon", 55),
    // Illusion.
    ("light", 1),
    ("veil", 15),
    ("calm", 20),
    ("phantasm", 35),
    // Domination.
    ("fear", 1),
    ("wrath", 20),
    ("command", 45),
];

/// The level of its school at which study gives `key`.
pub fn study_level(key: &str) -> Option<u32> {
    LEVELS.iter().find(|(k, _)| *k == key).map(|(_, l)| *l)
}

/// A school's effects in the order it teaches them, each with its level.
pub fn road(school: Subclass) -> Vec<(&'static str, u32)> {
    let mut out: Vec<(&'static str, u32)> = EFFECTS
        .iter()
        .filter(|e| e.subclass == school)
        .filter_map(|e| study_level(e.key).map(|l| (e.key, l)))
        .collect();
    out.sort_by_key(|(k, l)| (*l, *k));
    out
}

/// How an effect came to be understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Learnt {
    /// The school's skill reached the effect's level.
    Study,
    /// Insight brought the level down to the skill the student has.
    Witness,
}

/// A caster that learns effects by study and by what it meets. What it has met is kept
/// here (and saved with it).
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Study {
    /// Points of insight in each effect not yet understood.
    pub insight: BTreeMap<String, u32>,
    /// Seconds before each effect can teach again, and whether its last lesson was felt.
    #[serde(skip)]
    pub wait: BTreeMap<String, (f32, bool)>,
}

impl Study {
    pub fn points(&self, key: &str) -> u32 {
        self.insight.get(key).copied().unwrap_or(0)
    }

    /// The level of its school `key` asks of this student now.
    pub fn asks(&self, key: &str) -> Option<u32> {
        study_level(key).map(|l| l.saturating_sub(self.points(key) * POINT_LEVELS))
    }

    /// Lessons of `points` it still takes before `key` asks nothing.
    pub fn lessons_left(&self, key: &str, points: u32) -> u32 {
        let asks = self.asks(key).unwrap_or(0);
        asks.div_ceil((points * POINT_LEVELS).max(1))
    }

    /// A lesson in `key`: a spell that landed on the student (`felt`) or one it saw cast.
    /// False if the effect taught too lately, or if there is no more to learn of it by
    /// watching (it asks half its level or less). A spell seen and then felt is one lesson,
    /// felt.
    pub fn meet(&mut self, key: &str, felt: bool) -> bool {
        let Some(level) = study_level(key) else {
            return false;
        };
        if !felt && self.asks(key).unwrap_or(0) * 2 <= level {
            return false;
        }
        let lately = self.wait.get(key).filter(|(w, _)| *w > 0.0).map(|w| w.1);
        let points = match (lately, felt) {
            (Some(true), _) | (Some(false), false) => return false,
            (Some(false), true) => HIT_POINTS - SIGHT_POINTS,
            (None, true) => HIT_POINTS,
            (None, false) => SIGHT_POINTS,
        };
        *self.insight.entry(key.to_string()).or_insert(0) += points;
        let gap = if felt { HIT_GAP_S } else { SIGHT_GAP_S };
        self.wait.insert(key.to_string(), (gap, felt));
        true
    }
}

/// A student met an effect it does not understand yet (a toast, a line in the journal).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct Witnessed {
    pub student: Entity,
    pub effect: String,
    /// Whether it landed on the student (else it was seen).
    pub felt: bool,
    /// Its insight in the effect now.
    pub points: u32,
    /// The level of its school the effect asks of it now.
    pub asks: u32,
}

/// A student understood an effect.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct EffectLearnt {
    pub caster: Entity,
    pub effect: String,
    pub how: Learnt,
}

/// The student's level in `school` (a school it has no skill in: 0).
fn level_in(caster: &MagicCaster, school: Subclass) -> (f32, bool) {
    caster
        .skills
        .get(&school)
        .map_or((0.0, false), |s| (s.level, s.ascensions > 0))
}

/// Whether the student understands `key` now, and how.
pub fn understands(study: &Study, caster: &MagicCaster, key: &str) -> Option<Learnt> {
    let def = effect(key)?;
    let asks = study.asks(key)?;
    let (level, ascended) = level_in(caster, def.subclass);
    let witnessed = study.points(key) > 0;
    if asks == 0 || ascended || level + 1e-3 >= asks as f32 {
        Some(if witnessed && level + 1e-3 < study_level(key)? as f32 {
            Learnt::Witness
        } else {
            Learnt::Study
        })
    } else {
        None
    }
}

/// What students meet teaches them (`Update`): spells that land on them, spells cast in
/// their sight.
pub fn witness(
    time: Res<Time>,
    mut hits: MessageReader<SpellHit>,
    mut casts: MessageReader<SpellCast>,
    mut students: Query<(Entity, &mut Study, &SpellsKnown, &GlobalTransform)>,
    mut told: MessageWriter<Witnessed>,
) {
    let dt = time.delta_secs();
    for (_, mut study, _, _) in &mut students {
        if study.wait.is_empty() {
            continue;
        }
        for w in study.wait.values_mut() {
            w.0 -= dt;
        }
        study.wait.retain(|_, w| w.0 > 0.0);
    }
    for hit in hits.read() {
        let Some(target) = hit.target else { continue };
        if hit.caster == Some(target) || !(hit.damage > 0.0 || hit.status.is_some()) {
            continue;
        }
        let Ok((e, mut study, known, _)) = students.get_mut(target) else {
            continue;
        };
        for key in hit.spell.design.all_effects() {
            if known.effects.contains(&key) || !study.meet(&key, true) {
                continue;
            }
            told.write(Witnessed {
                student: e,
                points: study.points(&key),
                asks: study.asks(&key).unwrap_or(0),
                effect: key,
                felt: true,
            });
        }
    }
    for cast in casts.read() {
        if cast.outcome != CastOutcome::Released {
            continue;
        }
        let effects = cast.spell.design.all_effects();
        for (e, mut study, known, at) in &mut students {
            if e == cast.caster || at.translation().distance(cast.at) > SIGHT_M {
                continue;
            }
            for key in &effects {
                if known.effects.contains(key) || !study.meet(key, false) {
                    continue;
                }
                told.write(Witnessed {
                    student: e,
                    points: study.points(key),
                    asks: study.asks(key).unwrap_or(0),
                    effect: key.clone(),
                    felt: false,
                });
            }
        }
    }
}

/// Students understand what their skill and insight have opened (`Update`, before the
/// spellbook takes up the spells).
pub fn understand(
    mut students: Query<(Entity, &mut Study, &MagicCaster, &mut SpellsKnown)>,
    mut learnt: MessageWriter<EffectLearnt>,
) {
    for (e, mut study, caster, mut known) in &mut students {
        let new: Vec<(&'static str, Learnt)> = LEVELS
            .iter()
            .filter(|(k, _)| !known.effects.contains(*k))
            .filter_map(|(k, _)| understands(&study, caster, k).map(|how| (*k, how)))
            .collect();
        if new.is_empty() {
            continue;
        }
        known.learn(new.iter().map(|(k, _)| *k));
        for (k, how) in new {
            // What is understood needs no more insight.
            if study.insight.contains_key(k) {
                study.insight.remove(k);
            }
            learnt.write(EffectLearnt {
                caster: e,
                effect: k.to_string(),
                how,
            });
        }
    }
}

/// The road as a readout: every school, its effects in order, and where the student stands.
pub fn readout(study: Option<&Study>, caster: &MagicCaster, known: &SpellsKnown) -> Value {
    let none = Study::default();
    let study = study.unwrap_or(&none);
    let schools: Vec<Value> = Subclass::ALL
        .into_iter()
        .map(|school| {
            let (level, _) = level_in(caster, school);
            let effects: Vec<Value> = road(school)
                .into_iter()
                .map(|(k, at)| {
                    json!({
                        "effect": k,
                        "name": effect(k).map_or(k, |d| d.name),
                        "level": at,
                        "known": known.effects.contains(k),
                        "insight": study.points(k),
                        "asks": study.asks(k).unwrap_or(at),
                    })
                })
                .collect();
            json!({ "school": school, "name": school.name(), "skill": level, "effects": effects })
        })
        .collect();
    json!({ "schools": schools })
}

pub fn register(app: &mut App) {
    app.add_message::<Witnessed>()
        .add_message::<EffectLearnt>()
        .register_component::<Study>(
            "A caster that learns effects by study (its school's skill reaches the effect's \
             level) and by what it meets: insight per effect not yet understood, 2 points for \
             a spell that lands on it, 1 for one cast within 15 m (until the effect asks half \
             its level), each point 4 levels off.",
        )
        .add_systems(
            Update,
            (witness, understand)
                .chain()
                .before(crate::spellbook::take_up_spells),
        );
    app.register_api(
        "magic.study",
        "The road of a caster: every school, its skill there, and its effects in the order \
         study gives them, each with the level it asks (level), what it asks of this caster \
         now (asks, less by insight), the insight and whether it is known. With \
         {witness: effect, points} it adds insight as a met spell would.",
        r#"{"caster": 12}"#,
        |world, args| {
            let id = args.get("caster").ok_or("\"caster\" is required")?;
            let e = resolve_entity(world, id)?;
            if let Some(key) = args.get("witness").and_then(Value::as_str) {
                if study_level(key).is_none() {
                    return Err(format!("no effect \"{key}\" to study"));
                }
                let points = args.get("points").and_then(Value::as_u64).unwrap_or(1) as u32;
                let mut study = world.get::<Study>(e).cloned().unwrap_or_default();
                *study.insight.entry(key.to_string()).or_insert(0) += points;
                world.entity_mut(e).insert(study);
            }
            let caster = world
                .get::<MagicCaster>(e)
                .ok_or("that entity is no caster")?;
            let known = world.get::<SpellsKnown>(e).cloned().unwrap_or_default();
            Ok(readout(world.get::<Study>(e), caster, &known))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schools::Mastery;

    #[test]
    fn every_effect_has_a_level_and_every_school_starts_at_one() {
        for e in EFFECTS {
            assert!(study_level(e.key).is_some(), "{} has no study level", e.key);
        }
        for (k, _) in LEVELS {
            assert!(effect(k).is_some(), "{k} is no effect");
        }
        for school in Subclass::ALL {
            let road = road(school);
            assert_eq!(road.first().map(|r| r.1), Some(1), "{school:?}");
            assert!(
                road.windows(2).all(|w| w[0].1 < w[1].1),
                "{school:?}: {road:?}"
            );
        }
    }

    fn student(evocation: f32) -> MagicCaster {
        let mut c = MagicCaster::new(1.0, Mastery::Novice);
        for s in Subclass::ALL {
            c.skills.entry(s).or_default().level = 0.0;
        }
        c.skills.entry(Subclass::Evocation).or_default().level = evocation;
        c
    }

    #[test]
    fn skill_opens_effects_in_order() {
        let study = Study::default();
        assert_eq!(understands(&study, &student(0.0), "fire"), None);
        assert_eq!(
            understands(&study, &student(1.0), "fire"),
            Some(Learnt::Study)
        );
        assert_eq!(understands(&study, &student(11.0), "frost"), None);
        assert_eq!(
            understands(&study, &student(12.0), "frost"),
            Some(Learnt::Study)
        );
        assert_eq!(understands(&study, &student(19.0), "storm"), None);
        assert_eq!(
            understands(&study, &student(20.0), "storm"),
            Some(Learnt::Study)
        );
        // Another school's skill opens nothing here.
        assert_eq!(understands(&study, &student(100.0), "stone"), None);
    }

    #[test]
    fn insight_brings_the_level_down_to_nothing() {
        let mut study = Study::default();
        assert_eq!(study.asks("storm"), Some(20));
        assert_eq!(study.lessons_left("storm", HIT_POINTS), 3);
        assert!(study.meet("storm", true));
        // Too soon to learn from the same thing again.
        assert!(!study.meet("storm", true) && !study.meet("storm", false));
        assert_eq!(study.asks("storm"), Some(12));
        assert_eq!(understands(&study, &student(11.0), "storm"), None);
        assert_eq!(
            understands(&study, &student(12.0), "storm"),
            Some(Learnt::Witness)
        );
        study.wait.clear();
        assert!(study.meet("storm", true));
        study.wait.clear();
        assert!(study.meet("storm", true));
        assert_eq!(study.asks("storm"), Some(0));
        assert_eq!(study.lessons_left("storm", HIT_POINTS), 0);
        // Anyone who lived through it three times, mage or not.
        assert_eq!(
            understands(&study, &student(0.0), "storm"),
            Some(Learnt::Witness)
        );
        // Skill enough anyway: that is study.
        assert_eq!(
            understands(&study, &student(40.0), "storm"),
            Some(Learnt::Study)
        );
    }

    #[test]
    fn a_spell_seen_and_then_felt_is_one_lesson() {
        let mut study = Study::default();
        assert!(study.meet("frost", false));
        assert_eq!(study.points("frost"), SIGHT_POINTS);
        // It lands a moment later: the same spell, felt.
        assert!(study.meet("frost", true));
        assert_eq!(study.points("frost"), HIT_POINTS);
        assert!(!study.meet("frost", true));
    }

    #[test]
    fn watching_teaches_half_the_way() {
        // Frost asks 12: two sights take it to 4, and there watching has no more to give.
        let mut study = Study::default();
        for seen in 1..=2 {
            assert!(study.meet("frost", false));
            assert_eq!(study.points("frost"), seen * SIGHT_POINTS);
            study.wait.clear();
        }
        assert_eq!(study.asks("frost"), Some(4));
        assert!(!study.meet("frost", false));
        assert_eq!(understands(&study, &student(0.0), "frost"), None);
        // A little skill closes it, or the bolt itself.
        assert_eq!(
            understands(&study, &student(4.0), "frost"),
            Some(Learnt::Witness)
        );
        assert!(study.meet("frost", true));
        assert_eq!(study.asks("frost"), Some(0));
        // A school's first effect asks 1: seen once, it is understood.
        let mut study = Study::default();
        assert!(study.meet("heal", false));
        assert_eq!(study.asks("heal"), Some(0));
        // The high ones stay high: a Portal watched for an hour still asks 27.
        let mut study = Study::default();
        let mut sights = 0;
        while study.meet("portal", false) {
            study.wait.clear();
            sights += 1;
        }
        assert_eq!((sights, study.asks("portal")), (7, Some(27)));
    }

    #[test]
    fn nothing_that_is_no_effect_is_met() {
        let mut study = Study::default();
        assert!(!study.meet("plumbing", true));
        assert!(study.insight.is_empty());
    }
}
