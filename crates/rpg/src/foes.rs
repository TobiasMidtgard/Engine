//! Foes on the bestiary's numbers (G7, wiki creatures/*.md, creatures/human-enemies.md,
//! creatures/bosses.md, world/regions and world/dungeons; engine-design/rpg-gap-plan/
//! foes-rpg.md).
//!
//! * **FoeLevel records** ([`FoeDef`], kind `foe`, generated from the wiki by
//!   `crates/rpg/data/foes_from_wiki.py`): every creature's, enemy's and boss's level, health,
//!   poise, damage a hit and experience. A range ("a bandit: levels 3 to 12, health 80 to
//!   160") is a line: met at level 7, a bandit has the health at the same point of its range.
//! * **Zones** ([`ZoneDef`], kind `zone`): a region's or dungeon's levels ("the Valley: 1 to
//!   5", "the Burnt Mill: 3 to 6"). The first time the player enters a zone its level is fixed
//!   to theirs, inside the zone's range ([`Zones`], saved): Skyrim's encounter zones, so a
//!   place you left at level 2 is still level 2 when you come back stronger, and the Valley
//!   never holds a level-40 wolf.
//! * **A foe** ([`FoeLevel`], on the body): its record, its level (the zone's, inside the record's
//!   own range; a boss keeps its own) and what follows from it. The game gives NPC AI's body
//!   the health; the rules rescale every blow the foe lands to its damage a hit (and the
//!   difficulty's: Easy hits softer, Hard and up harder), whatever the module that swung it.
//! * **Experience** ([`Bestiary`], saved): a kill is worth the foe's experience, more for the
//!   first of its kind, falling each time you kill the same kind at the same level (wiki play/
//!   progression.md, "Experience"). Bosses are told apart (the story's `slain` event and facts).

use std::collections::{BTreeMap, BTreeSet};

use engine_core::prelude::*;
use engine_world::combat::{CombatDifficulty, DifficultyTier};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::{arg_str, arg_u32, bump, who};
use crate::stats::Progress;
use crate::{RpgEvent, RpgRecords};

/// The first kill of a kind is worth this much more.
pub const FIRST_KIND_BONUS: f32 = 0.5;
/// Each kill of the same kind at the same level is worth this much of the one before ...
pub const REPEAT_FALLOFF: f32 = 0.8;
/// ... down to this much of a first.
pub const REPEAT_FLOOR: f32 = 0.2;
/// A foe's blows land within this much of its damage a hit, either way, when its record gives
/// one number for a range of levels.
pub const HIT_SPREAD: f32 = 0.12;

/// A creature, enemy or boss as the wiki gives it. Every number is `[lo, hi]` over the levels
/// `level`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoeDef {
    pub id: String,
    pub name: String,
    /// The page or table it comes from (wolf, house_rat, outlaws, law, boss).
    pub family: String,
    /// Beast, vermin, people, boss, ...
    #[serde(rename = "type")]
    pub kind: String,
    pub level: [u32; 2],
    pub health: [f32; 2],
    pub poise: [f32; 2],
    /// Damage a hit.
    pub damage: [f32; 2],
    pub xp: [f32; 2],
    /// 1..5.
    pub danger: Option<u8>,
    /// Item ids it leaves (skinning and its pockets decide what you get).
    pub drops: Vec<String>,
    pub boss: bool,
    /// none, light, medium, heavy.
    pub armour: String,
    pub tactics: String,
    /// The quest it belongs to, if a quest's own (the cellar rat).
    pub quest: Option<String>,
    /// A boss nothing harms (it is answered, not beaten).
    pub unharmable: bool,
    #[serde(rename = "where")]
    pub found: String,
    pub beat_with: String,
    pub note: String,
    pub page: String,
}

/// A region or dungeon and the levels of what lives there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoneDef {
    pub id: String,
    pub name: String,
    /// region or dungeon.
    #[serde(rename = "type")]
    pub kind: String,
    pub levels: [u32; 2],
    /// A dungeon's region.
    pub region: Option<String>,
    pub boss: Option<String>,
    pub page: String,
}

/// What a foe is at one level.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoeStats {
    pub kind: String,
    pub name: String,
    pub level: u32,
    pub health: f32,
    pub poise: f32,
    /// Damage a hit, `[lo, hi]`.
    pub hit: [f32; 2],
    pub xp: f32,
    pub boss: bool,
}

fn lerp(r: [f32; 2], t: f32) -> f32 {
    r[0] + (r[1] - r[0]) * t
}

impl FoeDef {
    /// Its numbers met at `level` (kept inside its own levels; a boss is always its own).
    pub fn at(&self, level: u32) -> FoeStats {
        let [lo, hi] = self.level;
        let level = if self.boss {
            lo
        } else {
            level.clamp(lo, hi.max(lo))
        };
        let t = if hi > lo {
            (level - lo) as f32 / (hi - lo) as f32
        } else {
            0.0
        };
        // One level: the damage is a hit's spread. A range of levels: the damage grows with
        // them, and a hit lands a little either side of it.
        let hit = if hi > lo {
            let mid = lerp(self.damage, t);
            [mid * (1.0 - HIT_SPREAD), mid * (1.0 + HIT_SPREAD)]
        } else {
            self.damage
        };
        FoeStats {
            kind: self.id.clone(),
            name: self.name.clone(),
            level,
            health: lerp(self.health, t),
            poise: lerp(self.poise, t),
            hit,
            xp: lerp(self.xp, t),
            boss: self.boss,
        }
    }
}

/// A foe's body: its record and level, and what its blows do. The game fits NPC AI's body to
/// it ([`fit`]); [`crate::hooks::take_damage`] rescales what it lands.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FoeLevel {
    /// Its `foe` record.
    pub kind: String,
    pub name: String,
    pub level: u32,
    /// Its health at that level (what the game gave its body).
    pub health: f32,
    /// Damage a hit, `[lo, hi]` (Medium).
    pub hit: [f32; 2],
    pub xp: f32,
    pub boss: bool,
    /// What its own module's plain blow does before the rules rescale it (its weapon's
    /// damage, a beast's bite); 0: learned from its first blow.
    pub raw: f32,
    /// Blows landed (each rolls its own point in `hit`).
    pub blows: u32,
}

impl FoeLevel {
    pub fn from_stats(s: &FoeStats, raw: f32) -> Self {
        Self {
            kind: s.kind.clone(),
            name: s.name.clone(),
            level: s.level,
            health: s.health,
            hit: s.hit,
            xp: s.xp,
            boss: s.boss,
            raw,
            blows: 0,
        }
    }

    /// What a blow its module made `amount` of does: a roll in its damage a hit, as heavy
    /// against its plain blow as the module made it, by the difficulty.
    pub fn rescale(&mut self, amount: f32, tier: DifficultyTier) -> f32 {
        if self.hit[1] <= 0.0 {
            return amount * tier_damage(tier);
        }
        if self.raw <= 0.0 {
            self.raw = amount;
        }
        self.blows += 1;
        let roll = unit(&[&self.kind, &self.blows.to_string(), &self.level.to_string()]);
        let hit = lerp(self.hit, roll);
        hit * (amount / self.raw) * tier_damage(tier)
    }
}

/// How much harder foes hit on a difficulty (the wiki gives Medium; Easy lowers it, Hard and
/// up raise it, creatures/index.md, "Numbers").
pub fn tier_damage(tier: DifficultyTier) -> f32 {
    match tier {
        DifficultyTier::Easy => 0.7,
        DifficultyTier::Medium => 1.0,
        DifficultyTier::Hard => 1.15,
        DifficultyTier::VeryHard => 1.3,
        DifficultyTier::Extreme => 1.5,
    }
}

pub(crate) fn unit(parts: &[&str]) -> f32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in p.bytes().chain([0xff]) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The zones the player has been in and the level each was fixed at. Saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Zones {
    pub fixed: BTreeMap<String, u32>,
}

/// What the player has killed: by kind, and by kind at a level. Saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bestiary {
    /// Kind -> kills.
    pub kinds: BTreeMap<String, u32>,
    /// "kind@level" -> kills (what the next one at that level is worth).
    pub at_level: BTreeMap<String, u32>,
    /// Bosses beaten, in the order beaten.
    pub bosses: Vec<String>,
}

impl Bestiary {
    /// What killing `stats` is worth now, and whether it is the first of its kind.
    pub fn worth(&self, kind: &str, level: u32, xp: f32) -> (f32, bool) {
        let first = !self.kinds.contains_key(kind);
        let n = self
            .at_level
            .get(&format!("{kind}@{level}"))
            .copied()
            .unwrap_or(0);
        let falls = REPEAT_FALLOFF.powi(n as i32).max(REPEAT_FLOOR);
        let bonus = if first { 1.0 + FIRST_KIND_BONUS } else { 1.0 };
        (xp * falls * bonus, first)
    }

    pub fn count(&mut self, kind: &str, level: u32, boss: bool) {
        *self.kinds.entry(kind.to_string()).or_default() += 1;
        *self.at_level.entry(format!("{kind}@{level}")).or_default() += 1;
        if boss && !self.bosses.iter().any(|b| b == kind) {
            self.bosses.push(kind.to_string());
        }
    }
}

/// The level `zone` is met at by the player: fixed the first time they are there, to theirs
/// inside the zone's levels. An unknown zone is the player's own level.
pub fn zone_level(world: &mut World, player: Option<Entity>, zone: &str) -> u32 {
    let level = player
        .and_then(|p| world.get::<Progress>(p))
        .map_or(1, |p| p.level);
    let Some(def) = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.zones.get(zone).cloned())
    else {
        return level;
    };
    let Some(p) = player else {
        return level.clamp(def.levels[0], def.levels[1].max(def.levels[0]));
    };
    if let Some(&l) = world.get::<Zones>(p).and_then(|z| z.fixed.get(zone)) {
        return l;
    }
    let fixed = level.clamp(def.levels[0], def.levels[1].max(def.levels[0]));
    let mut z = world.get::<Zones>(p).cloned().unwrap_or_default();
    z.fixed.insert(zone.to_string(), fixed);
    world.entity_mut(p).insert(z);
    fixed
}

/// Makes `e` the foe `kind` met in `zone` (its level the zone's, or `level` if given): the
/// [`FoeLevel`] on it, and its numbers back for the game to give the body. `raw` is what its own
/// module's plain blow does (0: learned from its first).
pub fn fit(
    world: &mut World,
    e: Entity,
    kind: &str,
    zone: Option<&str>,
    level: Option<u32>,
    raw: f32,
) -> Result<FoeStats, String> {
    let def = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.foes.get(kind).cloned())
        .ok_or_else(|| format!("no foe '{kind}'"))?;
    let player = crate::api::player(world);
    let level = match (level, zone) {
        (Some(l), _) => l,
        (None, Some(z)) => zone_level(world, player, z),
        (None, None) => player
            .and_then(|p| world.get::<Progress>(p))
            .map_or(1, |p| p.level),
    };
    let stats = def.at(level);
    world
        .entity_mut(e)
        .insert(FoeLevel::from_stats(&stats, raw));
    Ok(stats)
}

/// A kill of `foe` by `killer`: its experience (first of a kind, falling with repeats) onto
/// their progress, counted in their book, and the event. Returns the experience.
pub fn credit(
    killer: Entity,
    foe: &FoeLevel,
    book: &mut Bestiary,
    progress: &mut Progress,
    events: &mut Vec<RpgEvent>,
) -> f32 {
    let (xp, first) = book.worth(&foe.kind, foe.level, foe.xp);
    book.count(&foe.kind, foe.level, foe.boss);
    progress.gain_xp(killer, xp, events);
    events.push(RpgEvent::Slain {
        who: killer,
        foe: foe.kind.clone(),
        name: foe.name.clone(),
        level: foe.level,
        xp,
        first,
        boss: foe.boss,
    });
    xp
}

/// One foe for the story and the HUD: {kind, name, level, health, hit, xp, boss, danger}.
pub fn foe_json(world: &World, e: Entity) -> Value {
    let Some(f) = world.get::<FoeLevel>(e) else {
        return json!({"foe": false});
    };
    let danger = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.foes.get(&f.kind))
        .and_then(|d| d.danger);
    json!({"foe": true, "kind": f.kind, "name": f.name, "level": f.level, "health": f.health,
           "hit": f.hit, "xp": f.xp, "boss": f.boss, "danger": danger})
}

/// Facts: slain_<kind>, slain (all), bosses_slain, boss_<kind>, zone_<id> (its fixed level).
pub fn facts(world: &World, player: Entity, f: &mut Map<String, Value>) {
    if let Some(b) = world.get::<Bestiary>(player) {
        for (k, n) in &b.kinds {
            f.insert(format!("slain_{k}"), json!(n));
        }
        f.insert("slain".into(), json!(b.kinds.values().sum::<u32>()));
        f.insert("bosses_slain".into(), json!(b.bosses.len()));
        for k in &b.bosses {
            f.insert(format!("boss_{k}"), json!(1));
        }
    }
    if let Some(z) = world.get::<Zones>(player) {
        for (k, l) in &z.fixed {
            f.insert(format!("zone_{k}"), json!(l));
        }
    }
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<FoeLevel>(
        "A foe on the bestiary's numbers: kind (its foe record), name, level, health, hit [lo, \
         hi] (damage a blow, Medium), xp, boss, raw (its module's own blow, which the rules \
         rescale to hit).",
    )
    .register_component::<Zones>("The zones the player has been in: zone id -> fixed level.")
    .register_component::<Bestiary>(
        "What the player has killed: kinds (kind -> kills), at_level (\"kind@level\" -> \
         kills), bosses.",
    )
    .save_component::<FoeLevel>()
    .save_component::<Zones>()
    .save_component::<Bestiary>();
    app.register_api(
        "rpg.foe",
        "A body's foe numbers: {of} -> {foe, kind, name, level, health, hit [lo, hi], xp, \
         boss, danger}. {kind, level?, zone?} without `of`: a foe record's numbers at that \
         level (or the zone's) without a body.",
        r#"{"kind": "wolf", "zone": "valley"}"#,
        |world, args| {
            if let Some(sel) = args.get("of") {
                let e = engine_core::registry::resolve_entity(world, sel)?;
                return Ok(foe_json(world, e));
            }
            let kind = arg_str(&args, "kind")?.to_string();
            let def = world
                .resource::<RpgRecords>()
                .foes
                .get(&kind)
                .cloned()
                .ok_or_else(|| format!("no foe '{kind}'"))?;
            let level = match args.get("zone").and_then(Value::as_str) {
                Some(z) => {
                    let p = crate::api::player(world);
                    zone_level(world, p, z)
                }
                None => arg_u32(&args, "level", def.level[0]),
            };
            Ok(json!(def.at(level)))
        },
    )
    .register_api(
        "rpg.make_foe",
        "Makes a body a foe on the bestiary's numbers: {of, kind (a foe record), zone? (its \
         level the zone's, fixed at the player's first visit), level?, raw? (its own plain \
         blow's damage, which the rules rescale; 0: learned from its first)}. Returns its \
         numbers; the game gives the body the health.",
        r#"{"of": 123, "kind": "bandit", "zone": "burnt_mill"}"#,
        |world, args| {
            let sel = args.get("of").ok_or("'of' (the body) is needed")?;
            let e = engine_core::registry::resolve_entity(world, sel)?;
            let kind = arg_str(&args, "kind")?.to_string();
            let zone = args.get("zone").and_then(Value::as_str).map(str::to_string);
            let level = args.get("level").and_then(Value::as_u64).map(|l| l as u32);
            let raw = args.get("raw").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let stats = fit(world, e, &kind, zone.as_deref(), level, raw)?;
            bump(world);
            Ok(json!(stats))
        },
    )
    .register_api(
        "rpg.zone",
        "A zone's levels and the level it is met at by the player (fixed at their first visit, \
         which this call counts as): {id} -> {id, name, type, levels [lo, hi], level}.",
        r#"{"id": "valley"}"#,
        |world, args| {
            let id = arg_str(&args, "id")?.to_string();
            let def = world
                .resource::<RpgRecords>()
                .zones
                .get(&id)
                .cloned()
                .ok_or_else(|| format!("no zone '{id}'"))?;
            let p = crate::api::player(world);
            let level = zone_level(world, p, &id);
            Ok(
                json!({"id": def.id, "name": def.name, "type": def.kind, "levels": def.levels,
                      "level": level}),
            )
        },
    )
    .register_api(
        "rpg.bestiary",
        "What the player has killed: {kinds {kind: kills}, bosses [kind], zones {id: level}}.",
        "{}",
        |world, args| {
            let e = who(world, &args)?;
            let b = world.get::<Bestiary>(e).cloned().unwrap_or_default();
            let z = world.get::<Zones>(e).cloned().unwrap_or_default();
            Ok(json!({"kinds": b.kinds, "bosses": b.bosses, "zones": z.fixed}))
        },
    );
}

/// Kinds of foe a body can't be (the record ids), for checks: every `foe` the people records
/// name must be one.
pub fn unknown_kinds<'a>(
    records: &RpgRecords,
    kinds: impl Iterator<Item = &'a str>,
) -> Vec<String> {
    let mut out = BTreeSet::new();
    for k in kinds {
        if !records.foes.contains_key(k) {
            out.insert(k.to_string());
        }
    }
    out.into_iter().collect()
}

/// The difficulty now.
pub fn tier(world: &World) -> DifficultyTier {
    world
        .get_resource::<CombatDifficulty>()
        .map_or(DifficultyTier::Medium, |c| c.tier)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bandit() -> FoeDef {
        FoeDef {
            id: "bandit".into(),
            name: "Bandit".into(),
            level: [3, 12],
            health: [80.0, 160.0],
            poise: [40.0, 40.0],
            damage: [8.0, 16.0],
            xp: [30.0, 120.0],
            ..Default::default()
        }
    }

    #[test]
    fn a_foe_has_the_numbers_at_its_level_and_a_kill_falls_with_repeats() {
        let b = bandit();
        let low = b.at(1);
        assert_eq!(low.level, 3, "never under its own levels");
        assert_eq!(low.health, 80.0);
        let mid = b.at(7);
        assert!((mid.health - (80.0 + 80.0 * 4.0 / 9.0)).abs() < 1e-3);
        assert!(mid.hit[0] < mid.hit[1]);
        assert_eq!(b.at(40).level, 12);
        let wolf = FoeDef {
            id: "wolf".into(),
            level: [3, 3],
            health: [60.0, 60.0],
            damage: [8.0, 10.0],
            xp: [30.0, 30.0],
            ..Default::default()
        };
        assert_eq!(
            wolf.at(9).hit,
            [8.0, 10.0],
            "one level: the hit's own spread"
        );

        let mut book = Bestiary::default();
        let (first, is_first) = book.worth("wolf", 3, 30.0);
        assert!(is_first);
        assert_eq!(first, 45.0);
        book.count("wolf", 3, false);
        let (second, _) = book.worth("wolf", 3, 30.0);
        assert_eq!(second, 24.0);
        for _ in 0..20 {
            book.count("wolf", 3, false);
        }
        assert_eq!(book.worth("wolf", 3, 30.0).0, 6.0, "never under a fifth");
        assert_eq!(
            book.worth("wolf", 4, 30.0).0,
            30.0,
            "a level up is a new fight"
        );

        let mut f = FoeLevel::from_stats(&wolf.at(3), 20.0);
        for _ in 0..50 {
            let d = f.rescale(20.0, DifficultyTier::Medium);
            assert!((8.0..=10.0).contains(&d), "{d}");
            let heavy = f.rescale(32.0, DifficultyTier::Medium);
            assert!((12.8..=16.0).contains(&heavy), "{heavy}");
        }
        let easy = f.rescale(20.0, DifficultyTier::Easy);
        assert!(easy <= 7.0 + 1e-3);
    }
}
