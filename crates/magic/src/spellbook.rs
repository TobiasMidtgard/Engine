//! The spellbook (magic round 20, engine-design/magic/round-20-plan.md): the common spells as
//! records, and what a caster has learnt.
//!
//! Spells are built from effects (`design`), and a game decides who learns which effect: an
//! origin, a book, a teacher. This module holds what both sides share:
//!
//! * [`SpellRecord`]: a common spell as data (`assets/records/magic/spells.json`, kind
//!   `spell`, changed by plugins like every other record): its design, the growth path it
//!   follows as mastery rises, the skill level its school asks, an icon and its words.
//! * [`Spellbook`]: every record, rebuilt when the records change.
//! * [`SpellsKnown`]: the effects a caster has learnt and the common spells taken up from
//!   them. [`take_up_spells`] puts a spell in the grimoire and on the first free slot of the
//!   bar the moment its effects are known and its school's skill has reached its level, and
//!   says so with [`SpellLearnt`]. So a game only adds effects (`magic.learn`) and keeps the
//!   caster's skills.
//! * [`bar_view`]: the bar as a game's HUD wants it: name, icon, cost, whether the pool is
//!   short, the cooldown.

use std::collections::BTreeSet;

use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_world::records::{Records, RecordsChanged};
use serde_json::{Value, json};

use crate::caster::{KnownSpell, MagicCaster};
use crate::design::SpellDesign;
use crate::effects::effect;
use crate::growth::Growth;
use crate::player::{Hold, SLOTS, SpellBar, icon_of};
use crate::schools::{Mastery, Subclass};

/// The record kind.
pub const KIND: &str = "spell";

/// The built-in records (the same file as `assets/records/magic/spells.json`), for tests and
/// for games that run without the asset folder.
const BASE: &str = include_str!("../../../assets/records/magic/spells.json");

/// A common spell.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SpellRecord {
    #[serde(skip_deserializing)]
    pub id: String,
    /// Name, effects, cast type, modifiers, stages.
    #[serde(flatten)]
    pub design: SpellDesign,
    /// How it grows with mastery (damage bolts), if it does.
    pub growth: Option<Growth>,
    /// The HUD icon (empty: one from its effects).
    pub icon: String,
    /// The skill level its school asks before it can be taken up.
    pub level: u32,
    /// Where it sorts on a spells page.
    pub order: u32,
    /// What it does, in a sentence.
    pub words: String,
}

impl SpellRecord {
    /// The subclass it belongs to and trains.
    pub fn school(&self) -> Subclass {
        MagicCaster::subclass_of(&self.design)
    }

    /// The HUD icon.
    pub fn icon(&self) -> &str {
        if self.icon.is_empty() {
            icon_of(&self.design)
        } else {
            &self.icon
        }
    }

    /// As a grimoire entry.
    pub fn known(&self) -> KnownSpell {
        KnownSpell {
            design: self.design.clone(),
            growth: self.growth,
            woven: false,
        }
    }
}

/// Every common spell, in page order.
#[derive(Resource, Debug, Clone, Default)]
pub struct Spellbook {
    pub spells: Vec<SpellRecord>,
    /// Records that didn't fit, effects that don't exist, spells their own level can't cast.
    pub problems: Vec<String>,
}

impl Spellbook {
    /// The built-in records only.
    pub fn base() -> Self {
        let mut records = Records::default();
        match serde_json::from_str::<Value>(BASE) {
            Ok(v) => records.apply("records/magic/spells.json", v),
            Err(e) => {
                return Self {
                    spells: Vec::new(),
                    problems: vec![format!("records/magic/spells.json: {e}")],
                };
            }
        }
        Self::from_records(&records)
    }

    /// The spells among the engine's records (after the load order).
    pub fn from_records(records: &Records) -> Self {
        let mut book = Spellbook::default();
        for r in records.of_kind(KIND) {
            match r.parse::<SpellRecord>() {
                Ok(mut s) => {
                    s.id = r.id.clone();
                    if s.design.name.is_empty() {
                        s.design.name = s.id.replace('_', " ");
                    }
                    if let Some(why) = problem(&s) {
                        book.problems.push(format!("spell.{}: {why}", s.id));
                    } else {
                        book.spells.push(s);
                    }
                }
                Err(e) => book.problems.push(e),
            }
        }
        book.spells
            .sort_by(|a, b| (a.order, &a.id).cmp(&(b.order, &b.id)));
        book
    }

    pub fn get(&self, id: &str) -> Option<&SpellRecord> {
        self.spells.iter().find(|s| s.id == id)
    }

    /// The record a grimoire spell came from, by its name.
    pub fn named(&self, name: &str) -> Option<&SpellRecord> {
        self.spells.iter().find(|s| s.design.name == name)
    }
}

/// What is wrong with a record, if anything: an effect that doesn't exist, or a spell that a
/// caster at exactly its level could not cast.
/// The other subclasses a record's design draws on. Casting it takes Apprentice in each
/// ([`MagicCaster::compile`]; a push is anybody's), so that is what opens it too.
fn other_schools(s: &SpellRecord) -> BTreeSet<Subclass> {
    let own = s.school();
    s.design
        .all_effects()
        .iter()
        .filter(|k| k.as_str() != "push")
        .filter_map(|k| effect(k))
        .map(|e| e.subclass)
        .filter(|&sub| sub != own)
        .collect()
}

fn problem(s: &SpellRecord) -> Option<String> {
    for k in s.design.all_effects() {
        if effect(&k).is_none() {
            return Some(format!("no effect \"{k}\""));
        }
    }
    let mut c = MagicCaster::new(1.0, Mastery::Novice);
    c.skills.entry(s.school()).or_default().level = s.level as f32;
    // (A spell of two schools is sound for one who has Apprentice in the second, which is
    // what it takes to cast it, and what opens it.)
    for other in other_schools(s) {
        c.skills.entry(other).or_default().level = Mastery::Apprentice.skill();
    }
    let design = match s.growth {
        Some(g) => crate::growth::grow(&s.design, g, c.mastery(s.school())),
        None => s.design.clone(),
    };
    c.compile(&design, 0.0).err().map(|e| e.to_string())
}

/// What a caster has learnt. A game's rules add effects; the spells follow.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SpellsKnown {
    /// Effect keys (`fire`, `heal`).
    pub effects: BTreeSet<String>,
    /// Common spells taken up (record ids), in the order they came. Each is in the grimoire.
    pub spells: Vec<String>,
}

impl SpellsKnown {
    /// Learns effects; the ones that were new.
    pub fn learn<'a>(&mut self, effects: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        effects
            .into_iter()
            .filter(|k| effect(k).is_some() && self.effects.insert(k.to_string()))
            .map(str::to_string)
            .collect()
    }
}

/// A caster took up a common spell (a toast, a line in the journal).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct SpellLearnt {
    pub caster: Entity,
    pub spell: String,
    pub name: String,
    /// The bar slot it went on, if one was free.
    pub slot: Option<usize>,
}

/// The common spells `known` and the caster's skills open that it hasn't taken up yet.
pub fn open_spells<'a>(
    book: &'a Spellbook,
    known: &SpellsKnown,
    caster: &MagicCaster,
) -> Vec<&'a SpellRecord> {
    book.spells
        .iter()
        .filter(|s| !known.spells.contains(&s.id))
        .filter(|s| {
            s.design
                .all_effects()
                .iter()
                .all(|k| known.effects.contains(k))
        })
        .filter(|s| {
            let skill = caster.skills.get(&s.school()).copied().unwrap_or_default();
            skill.ascensions > 0 || skill.level + 1e-3 >= s.level as f32
        })
        .filter(|s| {
            other_schools(s)
                .into_iter()
                .all(|sub| caster.mastery(sub) >= Mastery::Apprentice)
        })
        .collect()
}

/// Takes up every spell now open: into the grimoire, and onto the first free slot of the bar.
pub fn take_up(
    book: &Spellbook,
    known: &mut SpellsKnown,
    caster: &mut MagicCaster,
    mut bar: Option<&mut SpellBar>,
) -> Vec<(String, String, Option<usize>)> {
    let open: Vec<SpellRecord> = open_spells(book, known, caster)
        .into_iter()
        .cloned()
        .collect();
    let mut out = Vec::new();
    for s in open {
        // A save made before this spell's record changed its name keeps its old entry.
        let at = caster
            .grimoire
            .iter()
            .position(|k| k.design.name == s.design.name)
            .unwrap_or_else(|| {
                caster.grimoire.push(s.known());
                caster.grimoire.len() - 1
            });
        let slot = bar.as_deref_mut().and_then(|bar| {
            bar.slots.resize(SLOTS, None);
            if let Some(i) = bar.slots.iter().position(|g| *g == Some(at)) {
                return Some(i);
            }
            let free = bar.slots.iter().position(Option::is_none)?;
            bar.slots[free] = Some(at);
            Some(free)
        });
        known.spells.push(s.id.clone());
        out.push((s.id, s.design.name, slot));
    }
    out
}

/// A bar for a caster who learns its spells: every slot empty.
pub fn empty_bar() -> SpellBar {
    SpellBar {
        slots: vec![None; SLOTS],
        ..Default::default()
    }
}

/// Keeps [`Spellbook`] the records' (`Update`).
pub fn follow_records(
    mut changed: MessageReader<RecordsChanged>,
    records: Option<Res<Records>>,
    mut book: ResMut<Spellbook>,
) {
    if changed.read().count() == 0 {
        return;
    }
    let Some(records) = records else { return };
    let next = Spellbook::from_records(&records);
    for p in &next.problems {
        tracing::warn!("spellbook: {p}");
    }
    // No spell records loaded (a game without the asset folder): the built-in ones stand.
    if !next.spells.is_empty() {
        *book = next;
    }
}

/// Casters take up the spells their effects and skills open (`Update`).
pub fn take_up_spells(
    book: Res<Spellbook>,
    mut casters: Query<(
        Entity,
        &mut SpellsKnown,
        &mut MagicCaster,
        Option<&mut SpellBar>,
    )>,
    mut learnt: MessageWriter<SpellLearnt>,
) {
    for (e, mut known, mut caster, mut bar) in &mut casters {
        if open_spells(&book, &known, &caster).is_empty() {
            continue;
        }
        let got = take_up(&book, &mut known, &mut caster, bar.as_deref_mut());
        for (spell, name, slot) in got {
            learnt.write(SpellLearnt {
                caster: e,
                spell,
                name,
                slot,
            });
        }
    }
}

/// One slot of a bar, as a HUD draws it.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SlotView {
    /// The key's numeral.
    pub key: String,
    /// Empty: nothing on the slot.
    pub name: String,
    pub icon: String,
    pub cooldown: f32,
    pub total: f32,
    /// It just refused (cooling down, pool short).
    pub flash: bool,
    /// The pool is too low for it.
    pub short: bool,
    /// Its key is down (charging, channelling, placing).
    pub held: bool,
    /// Mana it costs now.
    pub cost: f32,
    /// How it is held: tap, charge, channel, place.
    pub hold: Option<Hold>,
}

/// The bar as a HUD draws it: one entry a slot.
pub fn bar_view(bar: &SpellBar, caster: &MagicCaster, book: Option<&Spellbook>) -> Vec<SlotView> {
    (0..SLOTS)
        .map(|i| {
            let key = (i + 1).to_string();
            let Some(design) = bar
                .slots
                .get(i)
                .copied()
                .flatten()
                .and_then(|g| caster.grown(g))
            else {
                return SlotView {
                    key,
                    ..Default::default()
                };
            };
            let cost = caster.compile(&design, 0.0).map_or(0.0, |s| s.cost.mana);
            let icon = book
                .and_then(|b| b.named(&design.name))
                .map_or_else(|| icon_of(&design).to_string(), |r| r.icon().to_string());
            SlotView {
                key,
                icon,
                cooldown: bar.cooldown.get(i).copied().unwrap_or(0.0),
                total: bar.cooldown_total.get(i).copied().unwrap_or(0.0),
                flash: bar.flash.get(i).copied().unwrap_or(0.0) > 0.0,
                short: caster.mana + 1e-3 < cost,
                held: bar.held.is_some_and(|h| h.slot == i),
                cost,
                hold: Some(Hold::of(&design)),
                name: design.name,
            }
        })
        .collect()
}

fn caster_arg(world: &mut World, args: &Value) -> Result<Entity, String> {
    let id = args.get("caster").ok_or("\"caster\" is required")?;
    resolve_entity(world, id)
}

pub fn register(app: &mut App) {
    app.add_message::<SpellLearnt>()
        .add_message::<RecordsChanged>()
        .register_component::<SpellsKnown>(
            "What a caster has learnt: effects (keys), and the common spells taken up from \
             them (record ids, each in the grimoire). magic.learn adds effects.",
        )
        .add_systems(Update, (follow_records, take_up_spells).chain());
    let book = Spellbook::base();
    for p in &book.problems {
        tracing::warn!("spellbook: {p}");
    }
    app.world.insert_resource(book);
    app.register_api(
        "magic.spellbook",
        "The common spells (records of kind spell): id, name, school, level asked, effects, \
         cast, growth, icon, words.",
        "{}",
        |world, _| {
            let book = world.resource::<Spellbook>();
            let spells: Vec<Value> = book
                .spells
                .iter()
                .map(|s| {
                    json!({
                        "id": s.id, "name": s.design.name, "school": s.school(),
                        "level": s.level, "effects": s.design.all_effects(),
                        "cast": s.design.cast, "growth": s.growth, "icon": s.icon(),
                        "words": s.words,
                    })
                })
                .collect();
            Ok(json!({ "spells": spells, "problems": book.problems }))
        },
    )
    .register_api(
        "magic.learn",
        "Teaches a caster effects: {caster, effects: [keys]}. The common spells those effects \
         open (at the caster's skills) join its grimoire and bar. Answers the effects that \
         were new and the spells taken up.",
        r#"{"caster": 12, "effects": ["fire", "heal"]}"#,
        |world, args| {
            let e = caster_arg(world, &args)?;
            let keys: Vec<String> = args
                .get("effects")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if let Some(bad) = keys.iter().find(|k| effect(k).is_none()) {
                return Err(format!("no effect \"{bad}\""));
            }
            let mut known = world.get::<SpellsKnown>(e).cloned().unwrap_or_default();
            let new = known.learn(keys.iter().map(String::as_str));
            let book = world.resource::<Spellbook>().clone();
            let mut caster = world
                .get::<MagicCaster>(e)
                .cloned()
                .ok_or("not a caster (no MagicCaster)")?;
            let mut bar = world.get::<SpellBar>(e).cloned();
            let got = take_up(&book, &mut known, &mut caster, bar.as_mut());
            let mut ec = world.entity_mut(e);
            ec.insert((known, caster));
            if let Some(bar) = bar {
                ec.insert(bar);
            }
            for (spell, name, slot) in &got {
                world.write_message(SpellLearnt {
                    caster: e,
                    spell: spell.clone(),
                    name: name.clone(),
                    slot: *slot,
                });
            }
            Ok(json!({
                "new_effects": new,
                "spells": got.iter().map(|g| g.0.clone()).collect::<Vec<_>>(),
            }))
        },
    )
    .register_api(
        "magic.known",
        "What a caster has learnt and what its bar holds: {caster} -> {effects, spells, bar: \
         [{key, name, icon, cost, short, cooldown, total, hold}]}.",
        r#"{"caster": 12}"#,
        |world, args| {
            let e = caster_arg(world, &args)?;
            let known = world.get::<SpellsKnown>(e).cloned().unwrap_or_default();
            let caster = world
                .get::<MagicCaster>(e)
                .ok_or("not a caster (no MagicCaster)")?;
            let bar = world
                .get::<SpellBar>(e)
                .map(|b| bar_view(b, caster, world.get_resource::<Spellbook>()));
            Ok(json!({ "effects": known.effects, "spells": known.spells, "bar": bar }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caster::Skill;

    #[test]
    fn every_common_spell_is_sound_and_castable_at_the_level_it_asks() {
        let book = Spellbook::base();
        assert!(book.problems.is_empty(), "{:?}", book.problems);
        assert!(book.spells.len() >= 12, "{} spells", book.spells.len());
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for s in &book.spells {
            assert!(ids.insert(s.id.clone()), "two spells with id {}", s.id);
            assert!(
                names.insert(s.design.name.clone()),
                "two spells named {}",
                s.design.name
            );
            assert!(!s.words.is_empty(), "{} has no words", s.id);
            assert!(s.level <= 100, "{}", s.id);
        }
    }

    /// A new character (level 1) with exactly the skill each spell asks: what it costs
    /// against the rules' first pools (44 to 75 mana).
    #[test]
    fn the_first_spells_fit_a_new_characters_pool() {
        let book = Spellbook::base();
        for s in &book.spells {
            let mut c = MagicCaster::new(1.0, Mastery::Novice);
            for sub in Subclass::ALL {
                c.skills.entry(sub).or_default().level = s.level as f32;
            }
            let mastery = c.mastery(MagicCaster::subclass_of(&s.design));
            let design = match s.growth {
                Some(path) => crate::growth::grow(&s.design, path, mastery),
                None => s.design.clone(),
            };
            let spell = c
                .compile(&design, 0.0)
                .unwrap_or_else(|e| panic!("{}: {e:?}", s.id));
            println!(
                "{:16} lvl {:3} {:9?} mana {:5.1} dmg {:5.1} heal {:5.1} fizzle {:.2} cast {:.2}s range {:.0}",
                s.id,
                s.level,
                design.cast,
                spell.cost.mana,
                spell.payload.damage,
                spell.payload.heal,
                spell.fizzle,
                spell.cast_secs,
                spell.carrier.range,
            );
            if s.level == 0 {
                assert!(
                    spell.cost.mana <= 22.0,
                    "{} costs {}",
                    s.id,
                    spell.cost.mana
                );
            }
        }
    }

    #[test]
    fn the_free_hearths_cantrips_are_open_to_anyone_who_knows_their_effects() {
        let book = Spellbook::base();
        let mut known = SpellsKnown::default();
        let mut c = MagicCaster::new(1.0, Mastery::Novice);
        for s in Subclass::ALL {
            c.skills.insert(
                s,
                Skill {
                    level: 0.0,
                    ..Default::default()
                },
            );
        }
        assert!(open_spells(&book, &known, &c).is_empty());
        let new = known.learn(["frost", "fire", "ward", "light", "push", "nonsense"]);
        assert_eq!(new.len(), 5, "an effect that doesn't exist is not learnt");
        let mut bar = empty_bar();
        let got = take_up(&book, &mut known, &mut c, Some(&mut bar));
        let ids: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
        for want in [
            "rime",
            "spark",
            "kitchen_ward",
            "candle",
            "breeze",
            "warmth",
        ] {
            assert!(ids.contains(&want), "{want} not among {ids:?}");
        }
        // Each went on its own slot, in page order, and compiles for this novice.
        for (i, (_, name, slot)) in got.iter().enumerate() {
            assert_eq!(*slot, Some(i), "{name}");
            let d = c.grown(bar.slots[i].unwrap()).unwrap();
            assert_eq!(&d.name, name);
            assert!(c.compile(&d, 0.0).is_ok(), "{name}");
        }
        // Nothing is taken up twice.
        assert!(take_up(&book, &mut known, &mut c, Some(&mut bar)).is_empty());
        assert_eq!(c.grimoire.len(), got.len());
    }

    #[test]
    fn a_spell_waits_for_its_schools_skill() {
        let book = Spellbook::base();
        let jet = book.get("flame_jet").expect("flame_jet");
        assert!(jet.level > 0);
        let mut known = SpellsKnown::default();
        known.learn(["fire"]);
        let mut c = MagicCaster::new(1.0, Mastery::Novice);
        c.skills.entry(Subclass::Evocation).or_default().level = (jet.level - 1) as f32;
        let ids = |b: &Spellbook, k: &SpellsKnown, c: &MagicCaster| -> Vec<String> {
            open_spells(b, k, c).iter().map(|s| s.id.clone()).collect()
        };
        assert!(!ids(&book, &known, &c).contains(&"flame_jet".to_string()));
        c.skills.entry(Subclass::Evocation).or_default().level = jet.level as f32;
        assert!(ids(&book, &known, &c).contains(&"flame_jet".to_string()));
    }

    #[test]
    fn a_spell_of_two_schools_waits_for_apprentice_in_the_second() {
        let book = Spellbook::base();
        let meteor = book.get("meteor").expect("meteor");
        assert_eq!(meteor.school(), Subclass::Shaping);
        let mut known = SpellsKnown::default();
        known.learn(["stone", "fire"]);
        let mut c = MagicCaster::new(1.0, Mastery::Novice);
        c.skills.entry(Subclass::Shaping).or_default().level = meteor.level as f32;
        let open = |c: &MagicCaster| {
            open_spells(&book, &known, c)
                .iter()
                .any(|s| s.id == "meteor")
        };
        // A master of stone who never learnt to burn: the rock is not theirs to light.
        assert!(!open(&c));
        c.skills.entry(Subclass::Evocation).or_default().level = Mastery::Apprentice.skill();
        assert!(open(&c));
        assert!(c.compile(&meteor.design, 0.0).is_ok());
    }

    #[test]
    fn the_bar_view_says_what_a_hud_needs() {
        let book = Spellbook::base();
        let mut known = SpellsKnown::default();
        known.learn(["fire", "heal"]);
        let mut c = MagicCaster::new(1.0, Mastery::Novice);
        let mut bar = empty_bar();
        take_up(&book, &mut known, &mut c, Some(&mut bar));
        let v = bar_view(&bar, &c, Some(&book));
        assert_eq!(v.len(), SLOTS);
        assert_eq!(v[0].name, "Spark");
        assert_eq!(v[0].key, "1");
        assert!(v[0].cost > 0.0 && !v[0].short);
        assert_eq!(v[0].hold, Some(Hold::Tap));
        let last = v.iter().rposition(|s| !s.name.is_empty()).unwrap();
        assert!(
            v[last + 1..]
                .iter()
                .all(|s| s.name.is_empty() && s.icon.is_empty())
        );
        // An empty pool: every spell is short.
        c.mana = 0.0;
        let v = bar_view(&bar, &c, Some(&book));
        assert!(v[0].short);
    }
}
