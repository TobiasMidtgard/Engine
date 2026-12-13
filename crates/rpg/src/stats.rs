//! Attributes, vitals, character levels (wiki play/attributes.md, play/progression.md).
//!
//! * Six [`Attributes`] from 1 to 10 for humans (15 once Awakened); everyone starts at 4.
//!   Each level gives one point; raising costs 1 up to 7, 2 to reach 8 and 9, 3 to reach 10,
//!   4 a point past 10 ([`raise_cost`]).
//! * Four [`Vitals`]: health = 60 + 10·Endurance + 2·level, stamina = 40 + 6·(Endurance +
//!   Agility), mana = 20 + 8·Attunement + the best magic skill, poise = 20 + 5·Strength + the
//!   armour's poise. Awakening multiplies all four, more with every level toward 80.
//! * [`Progress`]: level 1 to 60 as a human (61 to 80 Awakened, 81 to 100 Ascendant); a level
//!   needs `25 · (level + 3)` character experience (Skyrim's curve), which comes from skill
//!   points (each gives its new level) and deeds (`rpg.grant_xp`). Each level gives one
//!   attribute point and five training points.

use engine_core::prelude::*;

use crate::RpgEvent;

/// The six attributes. Registered and saved.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attributes {
    pub strength: i32,
    pub agility: i32,
    pub endurance: i32,
    pub perception: i32,
    pub presence: i32,
    pub attunement: i32,
}

impl Default for Attributes {
    fn default() -> Self {
        Self::all(4)
    }
}

impl Attributes {
    pub const NAMES: [&'static str; 6] = [
        "strength",
        "agility",
        "endurance",
        "perception",
        "presence",
        "attunement",
    ];

    pub fn all(v: i32) -> Self {
        Self {
            strength: v,
            agility: v,
            endurance: v,
            perception: v,
            presence: v,
            attunement: v,
        }
    }

    pub fn get(&self, name: &str) -> Option<i32> {
        Some(match name {
            "strength" => self.strength,
            "agility" => self.agility,
            "endurance" => self.endurance,
            "perception" => self.perception,
            "presence" => self.presence,
            "attunement" => self.attunement,
            _ => return None,
        })
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut i32> {
        Some(match name {
            "strength" => &mut self.strength,
            "agility" => &mut self.agility,
            "endurance" => &mut self.endurance,
            "perception" => &mut self.perception,
            "presence" => &mut self.presence,
            "attunement" => &mut self.attunement,
            _ => return None,
        })
    }
}

/// Points it costs to raise an attribute from `from` to `from + 1`, up to `cap`.
pub fn raise_cost(from: i32, cap: i32) -> Option<u32> {
    if from >= cap {
        return None;
    }
    Some(match from {
        ..=6 => 1,
        7 | 8 => 2,
        9 => 3,
        _ => 4,
    })
}

/// What a body has become (wiki play/progression.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Being {
    #[default]
    Human,
    Awakened,
    Ascendant,
}

impl Being {
    /// Highest character level of this state.
    pub fn level_cap(self) -> u32 {
        match self {
            Being::Human => 60,
            Being::Awakened => 80,
            Being::Ascendant => 100,
        }
    }

    /// Highest attribute value of this state.
    pub fn attribute_cap(self) -> i32 {
        match self {
            Being::Human => 10,
            _ => 15,
        }
    }
}

/// A breakthrough proven through play (`rpg.breakthrough`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BreakthroughNote {
    pub skill: String,
    pub what: String,
    pub from: u32,
    pub to: u32,
    pub level: u32,
}

/// Character level, experience and what is left to spend. Registered and saved.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub level: u32,
    /// Character experience toward the next level.
    pub xp: f32,
    pub being: Being,
    /// Attribute points not yet placed.
    pub attribute_points: u32,
    /// Training points left at this level (five a level).
    pub training_points: u32,
    /// Seconds of the rested bonus left (game time).
    pub rested_s: f32,
    /// The rest was rough (a bedroll, hay, the ground): half the bonus (Skyrim's Rested, not
    /// Well Rested).
    pub rested_rough: bool,
    pub breakthroughs: Vec<BreakthroughNote>,
    /// Who: the name the player chose, the origin and keepsake ids.
    pub name: String,
    pub origin: String,
    pub keepsake: String,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            level: 1,
            xp: 0.0,
            being: Being::Human,
            attribute_points: 0,
            training_points: TRAINING_PER_LEVEL,
            rested_s: 0.0,
            rested_rough: false,
            breakthroughs: Vec::new(),
            name: String::new(),
            origin: String::new(),
            keepsake: String::new(),
        }
    }
}

/// Training points each level gives.
pub const TRAINING_PER_LEVEL: u32 = 5;

/// Character experience to go from `level` to `level + 1`.
pub fn level_cost(level: u32) -> f32 {
    25.0 * (level + 3) as f32
}

impl Progress {
    /// Adds character experience; levels up as far as it pays for, up to the state's cap.
    pub fn gain_xp(&mut self, who: Entity, xp: f32, events: &mut Vec<RpgEvent>) {
        let cap = self.being.level_cap();
        if self.level >= cap {
            self.xp = self.xp.min(level_cost(self.level));
            return;
        }
        self.xp += xp.max(0.0);
        while self.level < cap && self.xp >= level_cost(self.level) {
            self.xp -= level_cost(self.level);
            self.level += 1;
            // Ascendant levels deepen a law instead of numbers.
            if self.being != Being::Ascendant {
                self.attribute_points += 1;
            }
            self.training_points = TRAINING_PER_LEVEL;
            events.push(RpgEvent::LevelUp {
                who,
                level: self.level,
            });
        }
        if self.level >= cap {
            // At the ceiling: experience stops, and the bar shows it full.
            self.xp = level_cost(self.level);
        }
    }

    /// 0..1 of the way to the next level.
    pub fn fraction(&self) -> f32 {
        (self.xp / level_cost(self.level)).clamp(0.0, 1.0)
    }
}

/// Health, stamina, mana and poise, now and at most. Maxima follow the attributes, the level,
/// magic skill and armour every frame; the module takes `DamageEvent`s from health when
/// `owns_health`, and writes `Died` once. Registered and saved.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vitals {
    pub health: f32,
    pub stamina: f32,
    pub mana: f32,
    pub poise: f32,
    pub max_health: f32,
    pub max_stamina: f32,
    pub max_mana: f32,
    pub max_poise: f32,
    /// Take damage from `DamageEvent`s and send `Died` (off when another module keeps this
    /// body's health and only mirrors it here).
    pub owns_health: bool,
    /// Health reached 0.
    pub down: bool,
    /// Seconds since the last hurt (regeneration waits).
    pub since_hurt_s: f32,
    /// Healing still to come from food and potions, and its rate (health a second).
    pub healing: f32,
    pub healing_rate: f32,
}

impl Default for Vitals {
    fn default() -> Self {
        let max = maxima(&Attributes::default(), 1, Being::Human, 0, 0.0);
        Self {
            health: max[0],
            stamina: max[1],
            mana: max[2],
            poise: max[3],
            max_health: max[0],
            max_stamina: max[1],
            max_mana: max[2],
            max_poise: max[3],
            owns_health: true,
            down: false,
            since_hurt_s: 1e3,
            healing: 0.0,
            healing_rate: 0.0,
        }
    }
}

/// Health, stamina, mana and poise maxima.
pub fn maxima(
    a: &Attributes,
    level: u32,
    being: Being,
    best_magic: u32,
    armour_poise: f32,
) -> [f32; 4] {
    let health = 60.0 + 10.0 * a.endurance as f32 + 2.0 * level as f32;
    let stamina = 40.0 + 6.0 * (a.endurance + a.agility) as f32;
    let mana = 20.0 + 8.0 * a.attunement as f32 + best_magic as f32;
    let poise = 20.0 + 5.0 * a.strength as f32 + armour_poise;
    let k = awakened_mult(level, being);
    [health * k, stamina * k, mana * k, poise * k]
}

/// Awakening multiplies the vitals, more with every level toward 80 (×1.5 at 61, ×4 at 80;
/// ×6 at 100).
pub fn awakened_mult(level: u32, being: Being) -> f32 {
    match being {
        Being::Human => 1.0,
        Being::Awakened => 1.5 + 2.5 * (level.saturating_sub(61) as f32 / 19.0).min(1.0),
        Being::Ascendant => 4.0 + 2.0 * (level.saturating_sub(81) as f32 / 19.0).min(1.0),
    }
}

/// Carry limit, kg: 30 + 5 per Strength.
pub fn carry_limit(a: &Attributes) -> f32 {
    30.0 + 5.0 * a.strength as f32
}

/// Followers a body can keep: 1, one more at Presence 7 and at 10.
pub fn followers(a: &Attributes) -> u32 {
    1 + u32::from(a.presence >= 7) + u32::from(a.presence >= 10)
}

/// Melee damage factor from Strength: 5% a point above or below 5.
pub fn strength_mult(a: &Attributes) -> f32 {
    (1.0 + 0.05 * (a.strength - 5) as f32).max(0.25)
}

/// Safe fall height, m: 3, plus Acrobatics and Endurance (6 at the human apex).
pub fn safe_fall_m(a: &Attributes, acrobatics: u32, being: Being) -> f32 {
    let human = 3.0 + 1.5 * (acrobatics as f32 / 100.0) + 0.25 * (a.endurance - 4).max(0) as f32;
    if being == Being::Human {
        human.min(6.0)
    } else {
        15.0
    }
}
