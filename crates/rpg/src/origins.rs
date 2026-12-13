//! Origins and keepsakes (wiki play/character-creation.md).
//!
//! Every attribute starts at 4; the origin raises two to 5 and gives two skills 10; two more
//! points go anywhere, up to 6 in one. The origin's kit is carried and worn, its marks in the
//! purse; the keepsake adds its item (or 10 marks, for "Nothing"). Level 1, about 100 health,
//! nobody's chosen one.

use engine_core::prelude::*;

use crate::RpgRecords;
use crate::items::Belongings;
use crate::skills::Skills;
use crate::stats::{Attributes, Progress, Vitals};

/// An item and how many, in a kit.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KitItem {
    pub item: String,
    pub count: u32,
}

/// An origin record.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OriginDef {
    pub id: String,
    pub name: String,
    /// The home city or region.
    pub home: String,
    /// The two attributes it raises.
    pub attributes: Vec<String>,
    /// The two skills it starts at 10.
    pub skills: Vec<String>,
    pub kit: Vec<KitItem>,
    pub marks: u32,
    /// What the origin was, in the wiki's words.
    pub story: String,
    /// The origin's own starting quest (filled by the story).
    pub quest: Option<String>,
    /// Where its game begins: a story place id (the Valley hand: `sheepfold`). None: wherever
    /// the game puts a new character.
    pub start_at: Option<String>,
    /// The hour its game begins (the Valley hand: 5.6, before light). None: the game's own.
    pub start_hour: Option<f64>,
    /// Begins at the season's "first_bell" or "dusk" instead of `start_hour`.
    pub start_bell: Option<String>,
    /// Begins on the next "market" or "rest" day (the calendar's).
    pub start_day: Option<String>,
    /// How it arrives, which the game builds: "cell" (locked in Halfbell's cell with picks in
    /// the boot), "waylaid" (robbers on the road ahead), "wolves" (wolves coming), "game" (a
    /// hind ahead in a preserve). None: on foot.
    pub arrive: Option<String>,
    /// Why it came to the Valley, in a line (STAND-IN until the story is written).
    pub why_here: String,
    /// One thing of its home city it knows, marked on the map from the start (wiki: local
    /// knowledge).
    pub knows: String,
    /// Someone at home who remembers you, for the origin quest the first time you go home
    /// (wiki: old ties).
    pub tie: String,
}

/// A keepsake record.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeepsakeDef {
    pub id: String,
    pub name: String,
    pub text: String,
    pub item: Option<String>,
    pub marks: u32,
}

/// Skill points an origin gives each of its two skills.
pub const ORIGIN_SKILL: u32 = 10;
/// Free attribute points at creation, and the most one attribute may reach with them.
pub const FREE_POINTS: i32 = 2;
pub const CREATION_CAP: i32 = 6;

/// A new character's choices (`rpg.new_character`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Creation {
    pub name: String,
    pub origin: String,
    /// Where the two free points go (attribute names; the same one twice is fine).
    pub points: Vec<String>,
    pub keepsake: String,
}

/// A new character's components.
#[derive(Debug, Clone, PartialEq)]
pub struct NewCharacter {
    pub attributes: Attributes,
    pub skills: Skills,
    pub progress: Progress,
    pub belongings: Belongings,
    pub vitals: Vitals,
}

/// Makes a level 1 character from `c`, or says what is wrong with the choices.
pub fn create(records: &RpgRecords, c: &Creation) -> Result<NewCharacter, String> {
    let origin = records.origins.get(&c.origin).ok_or_else(|| {
        format!(
            "no origin '{}'; origins are {:?}",
            c.origin,
            records.origins.keys().collect::<Vec<_>>()
        )
    })?;
    let mut attributes = Attributes::default();
    for a in &origin.attributes {
        *attributes
            .get_mut(a)
            .ok_or_else(|| format!("origin '{}' names no attribute '{a}'", origin.id))? += 1;
    }
    if c.points.len() as i32 > FREE_POINTS {
        return Err(format!("{FREE_POINTS} free points, not {}", c.points.len()));
    }
    for a in &c.points {
        let v = attributes
            .get_mut(a)
            .ok_or_else(|| format!("no attribute '{a}'; they are {:?}", Attributes::NAMES))?;
        if *v >= CREATION_CAP {
            return Err(format!("{a} can't pass {CREATION_CAP} at the start"));
        }
        *v += 1;
    }
    let mut skills = Skills::default();
    for s in &origin.skills {
        records.skill(s)?;
        skills.skills.entry(s.clone()).or_default().level = ORIGIN_SKILL;
    }
    let mut belongings = Belongings {
        chits: u64::from(origin.marks) * 10,
        ..Default::default()
    };
    for k in &origin.kit {
        belongings.add(records, &k.item, k.count, None)?;
    }
    let mut keepsake = String::new();
    if !c.keepsake.is_empty() {
        let k = records.keepsakes.get(&c.keepsake).ok_or_else(|| {
            format!(
                "no keepsake '{}'; keepsakes are {:?}",
                c.keepsake,
                records.keepsakes.keys().collect::<Vec<_>>()
            )
        })?;
        if let Some(item) = &k.item {
            belongings.add(records, item, 1, None)?;
        }
        belongings.chits += u64::from(k.marks) * 10;
        keepsake = k.id.clone();
    }
    // Wear the kit: clothes first, then the first weapon, shield or focus, then the rest.
    let kit: Vec<String> = origin.kit.iter().map(|k| k.item.clone()).collect();
    let mut hands_full = false;
    for id in &kit {
        let Ok(def) = records.item(id) else { continue };
        if !def.wearable() || def.category == "keepsake" {
            continue;
        }
        let hand = matches!(def.category.as_str(), "weapon" | "shield" | "focus");
        if hand && hands_full {
            continue;
        }
        if belongings.equip(records, id).is_ok() && hand && def.taken_slots().len() > 1 {
            hands_full = true;
        }
        if hand && def.category == "weapon" {
            hands_full = true;
        }
    }
    let progress = Progress {
        name: c.name.clone(),
        origin: origin.id.clone(),
        keepsake,
        ..Default::default()
    };
    let max = crate::stats::maxima(
        &attributes,
        1,
        progress.being,
        skills.best_magic(records),
        0.0,
    );
    let vitals = Vitals {
        health: max[0],
        stamina: max[1],
        mana: max[2],
        poise: max[3],
        max_health: max[0],
        max_stamina: max[1],
        max_mana: max[2],
        max_poise: max[3],
        ..Default::default()
    };
    Ok(NewCharacter {
        attributes,
        skills,
        progress,
        belongings,
        vitals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_origin_makes_a_character() {
        let r = RpgRecords::base();
        for (id, o) in &r.origins {
            let c = create(
                &r,
                &Creation {
                    name: "Test".into(),
                    origin: id.clone(),
                    points: {
                        let free = Attributes::NAMES
                            .into_iter()
                            .find(|a| !o.attributes.iter().any(|x| x == a))
                            .unwrap();
                        vec![free.into(), free.into()]
                    },
                    keepsake: "nothing".into(),
                },
            )
            .unwrap_or_else(|e| panic!("{id}: {e}"));
            for a in &o.attributes {
                assert!(c.attributes.get(a).unwrap() >= 5, "{id}: {a}");
            }
            for s in &o.skills {
                assert_eq!(c.skills.level(s), ORIGIN_SKILL, "{id}: {s}");
            }
            assert_eq!(c.belongings.chits, u64::from(o.marks) * 10 + 100, "{id}");
            assert!(
                c.belongings
                    .stacks
                    .iter()
                    .any(|s| s.worn == Some(crate::items::Slot::Clothes)),
                "{id} starts dressed"
            );
            assert!(
                c.vitals.max_health >= 100.0 && c.vitals.max_health <= 122.0,
                "{id}"
            );
        }
    }

    #[test]
    fn the_valley_hand_starts_with_a_pitchfork_in_hand() {
        let r = RpgRecords::base();
        let c = create(
            &r,
            &Creation {
                origin: "valley_hand".into(),
                keepsake: "mothers_whetstone".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(c.belongings.main_hand(&r).unwrap().id, "pitchfork");
        assert_eq!(c.belongings.count("mothers_whetstone"), 1);
        assert_eq!(c.attributes.strength, 5);
        assert_eq!(c.attributes.endurance, 5);
        // Health = 60 + 10·5 + 2·1.
        assert_eq!(c.vitals.max_health, 112.0);
    }

    #[test]
    fn creation_rules_hold() {
        let r = RpgRecords::base();
        let bad = |points: &[&str]| {
            create(
                &r,
                &Creation {
                    origin: "valley_hand".into(),
                    points: points.iter().map(|s| s.to_string()).collect(),
                    ..Default::default()
                },
            )
        };
        assert!(bad(&["strength", "strength"]).is_err(), "5 + 2 passes 6");
        assert!(
            bad(&["agility", "agility", "agility"]).is_err(),
            "only two points"
        );
        assert!(bad(&["luck"]).is_err());
        assert!(bad(&["agility", "agility"]).is_ok());
    }
}
