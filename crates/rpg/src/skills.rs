//! Forty-two skills that rise by use (wiki play/skills.md).
//!
//! Anything that uses a skill sends a [`SkillUse`] (this crate's own hooks do for blows,
//! wounds taken, sprinting, climbing and falls; scripts and other systems call `rpg.use_skill`).
//! Experience for one use is its base amount times:
//!
//! * the skill's own rate (`use_mult` on its record) and [`RpgSettings::skill_rate`];
//! * **challenge**: `2^((difficulty − level) / 25)`, 0.1 to 2: a lock far above you teaches
//!   twice as much, one far below almost nothing;
//! * **novelty**: `1 / (1 + 0.15 · heat)`, where each use on the same subject (that lock, that
//!   opponent) adds one heat that halves every [`RpgSettings::novelty_half_life_s`]; a subject
//!   never met before teaches double (Skyrim's skill use model, with Kingdom Come's "a hundred
//!   easy repeats teach less each time");
//! * a failure teaches a quarter; being **rested** (a bed in the last half day) a tenth more.
//!
//! A skill's next point costs `(level + 1)^1.95` experience (Skyrim's improve curve); each
//! point raised gives the character its new level in character experience. Perks open at
//! Apprentice (25) and Expert (75); at Adept (50) and Master (100) the player picks one of two
//! (`rpg.choose_perk`). Past 100 a skill ascends three times, through breakthroughs only.

use std::collections::BTreeMap;

use engine_core::prelude::*;

use crate::{Progress, RpgEvent, RpgRecords, RpgSettings};

/// One perk on a skill's tree.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PerkDef {
    pub id: String,
    pub name: String,
    pub text: String,
}

/// A skill's tree: one perk at Apprentice, Expert and Ascended, a choice of two at Adept and
/// Master (magic skills have none: their branches are their tree).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PerkTree {
    pub apprentice: PerkDef,
    pub adept: Vec<PerkDef>,
    pub expert: PerkDef,
    pub master: Vec<PerkDef>,
    pub ascended: PerkDef,
}

/// A skill record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillDef {
    pub id: String,
    pub name: String,
    /// combat, body, stealth, social, craft, piloting, magic.
    pub group: String,
    /// The attribute it leans on.
    pub attribute: String,
    /// Experience rate against the others (1 = the default).
    pub use_mult: f32,
    /// Magic: dark or clean, and its four branches.
    pub dark: bool,
    pub branches: Vec<String>,
    pub perks: PerkTree,
}

impl Default for SkillDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            group: String::new(),
            attribute: String::new(),
            use_mult: 1.0,
            dark: false,
            branches: Vec::new(),
            perks: PerkTree::default(),
        }
    }
}

/// The ranks of a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rank {
    Untrained,
    Novice,
    Apprentice,
    Adept,
    Expert,
    Master,
    Ascended(u8),
}

impl Rank {
    pub fn of(level: u32, ascended: u8) -> Self {
        match (level, ascended) {
            (_, a) if a > 0 => Rank::Ascended(a.min(3)),
            (0, _) => Rank::Untrained,
            (1..=24, _) => Rank::Novice,
            (25..=49, _) => Rank::Apprentice,
            (50..=74, _) => Rank::Adept,
            (75..=99, _) => Rank::Expert,
            _ => Rank::Master,
        }
    }

    pub fn name(self) -> String {
        match self {
            Rank::Ascended(n) => format!(
                "Ascended {}",
                ["I", "II", "III"][(n.clamp(1, 3) - 1) as usize]
            ),
            r => format!("{r:?}"),
        }
    }

    /// Weapon damage by rank (wiki items/weapons.md).
    pub fn damage_mult(self) -> f32 {
        match self {
            Rank::Untrained => 0.75,
            Rank::Novice => 1.0,
            Rank::Apprentice => 1.15,
            Rank::Adept => 1.3,
            Rank::Expert => 1.5,
            Rank::Master => 1.75,
            Rank::Ascended(n) => [2.0, 2.5, 3.0][(n.clamp(1, 3) - 1) as usize],
        }
    }

    /// Swing speed bonus by rank.
    pub fn speed_bonus(self) -> f32 {
        match self {
            Rank::Untrained => -0.1,
            Rank::Novice => 0.0,
            Rank::Apprentice => 0.05,
            Rank::Adept => 0.1,
            Rank::Expert => 0.15,
            Rank::Master => 0.2,
            Rank::Ascended(n) => 0.2 + 0.05 * n as f32,
        }
    }
}

/// Where one skill stands.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillState {
    /// 0..100.
    pub level: u32,
    /// Experience toward the next point.
    pub xp: f32,
    /// Ascensions past 100 (0..3).
    pub ascended: u8,
    /// Perks taken, by id.
    pub perks: Vec<String>,
    /// Uses counted (for the journal and breakthrough checks).
    pub uses: u32,
}

/// A body's skills, by skill id (missing: 0, untrained). Registered and saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Skills {
    pub skills: BTreeMap<String, SkillState>,
    /// Heat per subject used lately (novelty): each use adds 1, halving over time.
    pub heat: BTreeMap<String, f32>,
    /// Subjects met before, newest last (at most [`SEEN_CAP`]).
    pub seen: Vec<String>,
    /// Books read whose lesson was learned (item ids): a book teaches once.
    pub read: Vec<String>,
}

/// How many subjects a body remembers having met.
pub const SEEN_CAP: usize = 256;

impl Skills {
    pub fn level(&self, id: &str) -> u32 {
        self.skills.get(id).map_or(0, |s| s.level)
    }

    pub fn rank(&self, id: &str) -> Rank {
        self.skills
            .get(id)
            .map_or(Rank::Untrained, |s| Rank::of(s.level, s.ascended))
    }

    pub fn has_perk(&self, skill: &str, perk: &str) -> bool {
        self.skills
            .get(skill)
            .is_some_and(|s| s.perks.iter().any(|p| p == perk))
    }

    /// The best of the eight magic skills (for mana).
    pub fn best_magic(&self, records: &RpgRecords) -> u32 {
        records
            .skills
            .values()
            .filter(|d| d.group == "magic")
            .map(|d| self.level(&d.id))
            .max()
            .unwrap_or(0)
    }

    /// Choices waiting at Adept and Master: (skill, "adept" | "master", options).
    pub fn pending_choices<'a>(
        &self,
        records: &'a RpgRecords,
    ) -> Vec<(String, &'static str, &'a [PerkDef])> {
        let mut out = Vec::new();
        for id in &records.skill_order {
            let Some(def) = records.skills.get(id) else {
                continue;
            };
            let level = self.level(id);
            for (rank, at, options) in [
                ("adept", 50, def.perks.adept.as_slice()),
                ("master", 100, def.perks.master.as_slice()),
            ] {
                if level >= at
                    && !options.is_empty()
                    && !options.iter().any(|p| self.has_perk(id, &p.id))
                {
                    out.push((id.clone(), rank, options));
                }
            }
        }
        out
    }
}

/// Experience to raise a skill from `level` to `level + 1`.
pub fn cost(level: u32, settings: &RpgSettings) -> f32 {
    settings.improve_mult * ((level + 1) as f32).powf(1.95) + settings.improve_offset
}

/// Challenge factor: harder than your level teaches more, easier less.
pub fn challenge(level: u32, difficulty: Option<f32>) -> f32 {
    match difficulty {
        Some(d) => 2f32.powf((d - level as f32) / 25.0).clamp(0.1, 2.0),
        None => 1.0,
    }
}

/// Novelty factor for one more use with `heat` on the subject.
pub fn novelty(heat: f32) -> f32 {
    1.0 / (1.0 + 0.15 * heat.max(0.0))
}

/// A skill was used. Send it for anything that should teach: a blow landed, a lock picked, a
/// lie told. `xp` is the use's base experience (a blow's damage, a lock's 10 to 40).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct SkillUse {
    pub who: Entity,
    pub skill: String,
    pub xp: f32,
    /// How hard it was on the skill's 0..100 scale (`None`: as hard as your level).
    pub difficulty: Option<f32>,
    /// What it was used on, for novelty ("lock:cellar door", "foe:Bandit").
    pub subject: Option<String>,
    pub success: bool,
}

impl SkillUse {
    pub fn new(who: Entity, skill: &str, xp: f32) -> Self {
        Self {
            who,
            skill: skill.to_string(),
            xp,
            difficulty: None,
            subject: None,
            success: true,
        }
    }

    pub fn on(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    pub fn difficulty(mut self, d: f32) -> Self {
        self.difficulty = Some(d);
        self
    }
}

/// What one use gave: experience, the levels raised, and the factors, for the API's answer.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct UseResult {
    pub xp: f32,
    pub challenge: f32,
    pub novelty: f32,
    pub first_time: bool,
    pub raised_to: Option<u32>,
}

/// Highest skill level reachable by use or training: 100.
pub const SKILL_MAX: u32 = 100;

/// Applies one use to a body's skills and progress. Events go to `events`.
pub fn apply_use(
    who: Entity,
    skills: &mut Skills,
    progress: Option<&mut Progress>,
    u: &SkillUse,
    records: &RpgRecords,
    settings: &RpgSettings,
    events: &mut Vec<RpgEvent>,
) -> UseResult {
    let Some(def) = records.skills.get(&u.skill) else {
        return UseResult::default();
    };
    let level = skills.level(&u.skill);
    let ch = challenge(level, u.difficulty);
    let (nov, first) = match &u.subject {
        Some(s) => {
            let key = format!("{}|{s}", u.skill);
            let first = !skills.seen.contains(&key);
            if first {
                skills.seen.push(key.clone());
                if skills.seen.len() > SEEN_CAP {
                    let extra = skills.seen.len() - SEEN_CAP;
                    skills.seen.drain(..extra);
                }
            }
            let heat = skills.heat.entry(key).or_default();
            let n = novelty(*heat);
            *heat += 1.0;
            (if first { 2.0 } else { n }, first)
        }
        None => (1.0, false),
    };
    let rested = progress.as_ref().is_some_and(|p| p.rested_s > 0.0);
    let rough = progress.as_ref().is_some_and(|p| p.rested_rough);
    let mut xp = u.xp.max(0.0) * def.use_mult * settings.skill_rate * ch * nov;
    if !u.success {
        xp *= 0.25;
    }
    if rested {
        xp *= if rough { 1.05 } else { 1.1 };
    }
    let state = skills.skills.entry(u.skill.clone()).or_default();
    state.uses += 1;
    let raised = add_xp(
        who, &u.skill, state, xp, progress, records, settings, events,
    );
    UseResult {
        xp,
        challenge: ch,
        novelty: nov,
        first_time: first,
        raised_to: raised,
    }
}

/// Adds experience to one skill, raising it as far as it pays for. Returns the new level if
/// it rose.
#[allow(clippy::too_many_arguments)]
pub fn add_xp(
    who: Entity,
    skill: &str,
    state: &mut SkillState,
    xp: f32,
    mut progress: Option<&mut Progress>,
    records: &RpgRecords,
    settings: &RpgSettings,
    events: &mut Vec<RpgEvent>,
) -> Option<u32> {
    if state.level >= SKILL_MAX {
        state.xp = 0.0;
        return None;
    }
    state.xp += xp;
    let before = state.level;
    while state.level < SKILL_MAX && state.xp >= cost(state.level, settings) {
        state.xp -= cost(state.level, settings);
        raise(who, skill, state, progress.as_deref_mut(), records, events);
    }
    if state.level >= SKILL_MAX {
        state.xp = 0.0;
    }
    (state.level > before).then_some(state.level)
}

/// Raises a skill one point: perks that open on their own, choices that wait, character
/// experience (the new level).
pub fn raise(
    who: Entity,
    skill: &str,
    state: &mut SkillState,
    progress: Option<&mut Progress>,
    records: &RpgRecords,
    events: &mut Vec<RpgEvent>,
) {
    state.level += 1;
    events.push(RpgEvent::SkillRaised {
        who,
        skill: skill.to_string(),
        level: state.level,
    });
    if let Some(def) = records.skills.get(skill) {
        for (at, perk) in [(25, &def.perks.apprentice), (75, &def.perks.expert)] {
            if state.level == at && !perk.id.is_empty() && !state.perks.contains(&perk.id) {
                state.perks.push(perk.id.clone());
                events.push(RpgEvent::PerkGained {
                    who,
                    skill: skill.to_string(),
                    perk: perk.id.clone(),
                });
            }
        }
        for (at, options) in [(50, &def.perks.adept), (100, &def.perks.master)] {
            if state.level == at && !options.is_empty() {
                events.push(RpgEvent::PerkChoice {
                    who,
                    skill: skill.to_string(),
                    options: options.iter().map(|p| p.id.clone()).collect(),
                });
            }
        }
    }
    if let Some(p) = progress {
        p.gain_xp(who, state.level as f32, events);
    }
}

/// Takes the perk `perk` of `skill` if it is open to the body now.
pub fn choose_perk(
    skills: &mut Skills,
    records: &RpgRecords,
    skill: &str,
    perk: &str,
) -> Result<(), String> {
    let def = records.skill(skill)?;
    let level = skills.level(skill);
    let (rank, at, options) = if def.perks.adept.iter().any(|p| p.id == perk) {
        ("Adept", 50, &def.perks.adept)
    } else if def.perks.master.iter().any(|p| p.id == perk) {
        ("Master", 100, &def.perks.master)
    } else {
        let all: Vec<&str> = def
            .perks
            .adept
            .iter()
            .chain(&def.perks.master)
            .map(|p| p.id.as_str())
            .collect();
        return Err(format!(
            "{} has no choice '{perk}'; the choices are {all:?}",
            def.name
        ));
    };
    if level < at {
        return Err(format!(
            "{} is {level}; the {rank} choice opens at {at}",
            def.name
        ));
    }
    let state = skills.skills.entry(skill.to_string()).or_default();
    if let Some(taken) = options.iter().find(|p| state.perks.contains(&p.id)) {
        return Err(format!(
            "the {rank} choice of {} is taken ({}); the other opens only through a breakthrough",
            def.name, taken.name
        ));
    }
    state.perks.push(perk.to_string());
    Ok(())
}

/// Cools the novelty heat of every subject by `dt` seconds.
pub fn cool(skills: &mut Skills, dt: f32, half_life_s: f32) {
    if skills.heat.is_empty() {
        return;
    }
    let k = 0.5f32.powf(dt / half_life_s.max(1.0));
    skills.heat.retain(|_, h| {
        *h *= k;
        *h > 0.05
    });
}
