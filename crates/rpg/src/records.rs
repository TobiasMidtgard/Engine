//! The RPG's records, typed: items, skills, origins, keepsakes and leveled loot lists
//! ([`RpgRecords`]), read from the engine's records (`engine_world::records::Records`).
//!
//! The base records are `assets/records/rpg/*.json`, made from the player wiki by
//! `crates/rpg/data/from_wiki.py`. They load with every other record at startup, then the
//! plugins in `plugins/load_order.txt` change them field by field (the Creation Kit's master
//! and plugin model; `records.get`, `records.list` and `records.conflicts` show who changed
//! what). This module rebuilds its typed view whenever `RecordsChanged` says they changed. The
//! same files are built into the crate too ([`RpgRecords::base`]), for tests and tools that run
//! without the asset folder, and as the fallback when no rpg records were loaded.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_world::records::Records;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::craft::RecipeDef;
use crate::foes::{FoeDef, ZoneDef};
use crate::homes::{HomeDef, UpgradeDef};
use crate::items::ItemDef;
use crate::loot::LootList;
use crate::market::MarketDef;
use crate::origins::{KeepsakeDef, OriginDef};
use crate::reputation::{FactionDef, OutlookDef};
use crate::skills::SkillDef;

const BASE_FILES: [(&str, &str); 28] = [
    (
        "records/rpg/skills.json",
        include_str!("../../../assets/records/rpg/skills.json"),
    ),
    (
        "records/rpg/items.json",
        include_str!("../../../assets/records/rpg/items.json"),
    ),
    (
        "records/rpg/survival.json",
        include_str!("../../../assets/records/rpg/survival.json"),
    ),
    (
        "records/rpg/recipes.json",
        include_str!("../../../assets/records/rpg/recipes.json"),
    ),
    (
        "records/rpg/origins.json",
        include_str!("../../../assets/records/rpg/origins.json"),
    ),
    (
        "records/rpg/keepsakes.json",
        include_str!("../../../assets/records/rpg/keepsakes.json"),
    ),
    (
        "records/rpg/loot.json",
        include_str!("../../../assets/records/rpg/loot.json"),
    ),
    (
        "records/rpg/factions.json",
        include_str!("../../../assets/records/rpg/factions.json"),
    ),
    (
        "records/rpg/outlooks.json",
        include_str!("../../../assets/records/rpg/outlooks.json"),
    ),
    (
        "records/rpg/markets.json",
        include_str!("../../../assets/records/rpg/markets.json"),
    ),
    (
        "records/rpg/homes.json",
        include_str!("../../../assets/records/rpg/homes.json"),
    ),
    (
        "records/rpg/foes.json",
        include_str!("../../../assets/records/rpg/foes.json"),
    ),
    (
        "records/rpg/calendar.json",
        include_str!("../../../assets/records/rpg/calendar.json"),
    ),
    (
        "records/rpg/festivals.json",
        include_str!("../../../assets/records/rpg/festivals.json"),
    ),
    (
        "records/rpg/preserves.json",
        include_str!("../../../assets/records/rpg/preserves.json"),
    ),
    (
        "records/rpg/dungeons.json",
        include_str!("../../../assets/records/rpg/dungeons.json"),
    ),
    (
        "records/rpg/fish.json",
        include_str!("../../../assets/records/rpg/fish.json"),
    ),
    (
        "records/rpg/dice.json",
        include_str!("../../../assets/records/rpg/dice.json"),
    ),
    (
        "records/rpg/horses.json",
        include_str!("../../../assets/records/rpg/horses.json"),
    ),
    (
        "records/rpg/titles.json",
        include_str!("../../../assets/records/rpg/titles.json"),
    ),
    (
        "records/rpg/awakening.json",
        include_str!("../../../assets/records/rpg/awakening.json"),
    ),
    (
        "records/rpg/domains.json",
        include_str!("../../../assets/records/rpg/domains.json"),
    ),
    (
        "records/rpg/afflictions.json",
        include_str!("../../../assets/records/rpg/afflictions.json"),
    ),
    (
        "records/rpg/corruption.json",
        include_str!("../../../assets/records/rpg/corruption.json"),
    ),
    (
        "records/rpg/enchantments.json",
        include_str!("../../../assets/records/rpg/enchantments.json"),
    ),
    (
        "records/rpg/vessels.json",
        include_str!("../../../assets/records/rpg/vessels.json"),
    ),
    (
        "records/rpg/brews.json",
        include_str!("../../../assets/records/rpg/brews.json"),
    ),
    (
        "records/rpg/devices.json",
        include_str!("../../../assets/records/rpg/devices.json"),
    ),
];

/// The record kinds this module reads.
pub const KINDS: [&str; 29] = [
    "item",
    "skill",
    "recipe",
    "origin",
    "keepsake",
    "loot",
    "faction",
    "outlook",
    "market",
    "home",
    "home_upgrade",
    "foe",
    "zone",
    "calendar",
    "festival",
    "preserve",
    "dungeon",
    "fish",
    "dice_player",
    "horse",
    "title",
    "awakening_road",
    "domain",
    "affliction",
    "corruption_stage",
    "enchantment",
    "vessel",
    "brew",
    "device",
];

/// The RPG's records, typed. A resource; not saved (it is data, rebuilt from the records).
#[derive(Resource, Debug, Clone, Default)]
pub struct RpgRecords {
    pub items: BTreeMap<String, ItemDef>,
    pub skills: BTreeMap<String, SkillDef>,
    /// What can be made from what, where (crafting/*.md).
    pub recipes: BTreeMap<String, RecipeDef>,
    pub origins: BTreeMap<String, OriginDef>,
    pub keepsakes: BTreeMap<String, KeepsakeDef>,
    pub loot: BTreeMap<String, LootList>,
    /// Guilds and local groups, with their ranks.
    pub factions: BTreeMap<String, FactionDef>,
    /// How kinds of people weigh deeds.
    pub outlooks: BTreeMap<String, OutlookDef>,
    /// What goods are worth in each region (by the region's name).
    pub markets: BTreeMap<String, MarketDef>,
    /// Homes to buy and build (G16).
    pub homes: BTreeMap<String, HomeDef>,
    /// What a home can be furnished with.
    pub home_upgrades: BTreeMap<String, UpgradeDef>,
    /// Creatures, enemies and bosses on the bestiary's numbers (G7).
    pub foes: BTreeMap<String, FoeDef>,
    /// Regions and dungeons and the levels of what lives there.
    pub zones: BTreeMap<String, ZoneDef>,
    /// The calendar the game keeps (the wiki's merchants' calendar).
    pub calendars: BTreeMap<String, crate::calendar::CalendarDef>,
    /// Festivals by the calendar.
    pub festivals: BTreeMap<String, crate::calendar::FestivalDef>,
    /// Game preserves: hunting in them is poaching.
    pub preserves: BTreeMap<String, crate::hunting::PreserveDef>,
    /// Dungeons: their zone, boss, boss chest and when they fill again.
    pub dungeons: BTreeMap<String, crate::dungeons::DungeonDef>,
    /// Fish: the waters they live in, when they feed, how they fight.
    pub fish: BTreeMap<String, crate::fishing::FishDef>,
    /// Who plays Bones (the tavern dice game), where, for how much and how boldly.
    pub dice_players: BTreeMap<String, crate::dice::DicePlayer>,
    /// Horses: to buy at stables, or lent; their gaits, wind and saddlebags.
    pub horses: BTreeMap<String, crate::horses::HorseDef>,
    pub titles: BTreeMap<String, crate::titles::TitleDef>,
    /// The roads past the human limit, and the Ascendant's domains (`crate::ascension`).
    pub roads: BTreeMap<String, crate::ascension::RoadDef>,
    pub domains: BTreeMap<String, crate::ascension::DomainDef>,
    /// Diseases, venom and the afflictions of the blood, and corruption's stages
    /// (`crate::afflictions`).
    pub afflictions: BTreeMap<String, crate::afflictions::AfflictionDef>,
    pub corruption: BTreeMap<String, crate::afflictions::CorruptionStage>,
    /// Enchantments and the vessels that hold them (`crate::enchanting`).
    pub enchantments: BTreeMap<String, crate::enchanting::EnchantmentDef>,
    pub vessels: BTreeMap<String, crate::enchanting::VesselDef>,
    /// What every potion, salve, smoke, coating and draught does (`crate::potions`), by item.
    pub brews: BTreeMap<String, crate::potions::BrewDef>,
    /// How every trap, bell, clockwork, charge and lock behaves once set (`crate::tinkering`).
    pub devices: BTreeMap<String, crate::tinkering::DeviceDef>,
    /// Skill ids in the wiki's order (combat, body, stealth, social, craft, piloting, magic).
    pub skill_order: Vec<String>,
    /// Records that didn't fit their kind, and references that point nowhere.
    pub problems: Vec<String>,
}

impl RpgRecords {
    /// The built-in records only (the same files as `assets/records/rpg`).
    pub fn base() -> Self {
        let mut records = Records::default();
        for (name, text) in BASE_FILES {
            match serde_json::from_str::<Value>(text) {
                Ok(v) => records.apply(name, v),
                Err(e) => records.errors.push(format!("{name}: {e}")),
            }
        }
        Self::from_records(&records)
    }

    /// The typed view of the engine's records.
    pub fn from_records(records: &Records) -> Self {
        let mut r = Self {
            problems: records.errors.clone(),
            ..Default::default()
        };
        r.items = typed(records, "item", &mut r.problems);
        r.skills = typed(records, "skill", &mut r.problems);
        r.recipes = typed(records, "recipe", &mut r.problems);
        r.origins = typed(records, "origin", &mut r.problems);
        r.keepsakes = typed(records, "keepsake", &mut r.problems);
        r.loot = typed(records, "loot", &mut r.problems);
        r.factions = typed(records, "faction", &mut r.problems);
        r.outlooks = typed(records, "outlook", &mut r.problems);
        r.markets = typed(records, "market", &mut r.problems);
        r.homes = typed(records, "home", &mut r.problems);
        r.home_upgrades = typed(records, "home_upgrade", &mut r.problems);
        r.foes = typed(records, "foe", &mut r.problems);
        r.zones = typed(records, "zone", &mut r.problems);
        r.calendars = typed(records, "calendar", &mut r.problems);
        r.festivals = typed(records, "festival", &mut r.problems);
        r.preserves = typed(records, "preserve", &mut r.problems);
        r.dungeons = typed(records, "dungeon", &mut r.problems);
        r.fish = typed(records, "fish", &mut r.problems);
        r.dice_players = typed(records, "dice_player", &mut r.problems);
        r.horses = typed(records, "horse", &mut r.problems);
        r.titles = typed(records, "title", &mut r.problems);
        r.roads = typed(records, "awakening_road", &mut r.problems);
        r.domains = typed(records, "domain", &mut r.problems);
        r.afflictions = typed(records, "affliction", &mut r.problems);
        r.corruption = typed(records, "corruption_stage", &mut r.problems);
        r.enchantments = typed(records, "enchantment", &mut r.problems);
        r.vessels = typed(records, "vessel", &mut r.problems);
        r.brews = typed(records, "brew", &mut r.problems);
        r.devices = typed(records, "device", &mut r.problems);
        // A dungeon with its own levels and no zone record makes its zone (named by its id).
        for d in r.dungeons.values_mut() {
            if d.zone.is_empty() {
                d.zone = d.id.clone();
            }
            if let Some(levels) = d.levels {
                r.zones
                    .entry(d.zone.clone())
                    .or_insert_with(|| crate::foes::ZoneDef {
                        id: d.zone.clone(),
                        name: d.name.clone(),
                        kind: "dungeon".into(),
                        levels,
                        region: None,
                        boss: (!d.boss.is_empty()).then(|| d.boss.clone()),
                        page: d.page.clone(),
                    });
            }
        }
        let mut order: Vec<(i64, String)> = records
            .of_kind("skill")
            .map(|rec| {
                let n = rec.get("order").and_then(Value::as_i64).unwrap_or(i64::MAX);
                (n, rec.id.clone())
            })
            .filter(|(_, id)| r.skills.contains_key(id))
            .collect();
        order.sort();
        r.skill_order = order.into_iter().map(|(_, id)| id).collect();
        let problems = r.check();
        r.problems.extend(problems);
        r
    }

    /// A dungeon's cave and what it holds: chambers named once, passages between chambers it
    /// has (or out, with a mouth), and its foes, chests, lights and traps in chambers it has.
    fn check_dungeon_places(&self, d: &crate::dungeons::DungeonDef) -> Vec<String> {
        let mut out = Vec::new();
        let chambers: Vec<&str> = d
            .cave
            .iter()
            .flat_map(|c| c.chambers.iter().map(|c| c.id.as_str()))
            .collect();
        let known = |id: &str| chambers.contains(&id);
        if let Some(cave) = &d.cave {
            for (i, c) in cave.chambers.iter().enumerate() {
                if c.id.is_empty() || chambers[..i].contains(&c.id.as_str()) {
                    out.push(format!(
                        "dungeon '{}': chamber '{}' named twice",
                        d.id, c.id
                    ));
                }
                if c.size.iter().any(|s| *s < 1.0) || c.height < 1.8 {
                    out.push(format!("dungeon '{}': chamber '{}' too small", d.id, c.id));
                }
            }
            for p in &cave.passages {
                if !known(&p.from) {
                    out.push(format!("dungeon '{}': passage from '{}'", d.id, p.from));
                }
                if p.is_mouth() {
                    if p.out.is_none() {
                        out.push(format!(
                            "dungeon '{}': a mouth from '{}' with no out",
                            d.id, p.from
                        ));
                    }
                } else if !p.is_shaft() && !known(&p.to) {
                    out.push(format!("dungeon '{}': passage to '{}'", d.id, p.to));
                }
                if !p.is_shaft() && (p.width < 1.0 || p.height < 1.4) {
                    out.push(format!(
                        "dungeon '{}': passage '{}'-'{}' too tight",
                        d.id, p.from, p.to
                    ));
                }
            }
            if !cave.passages.iter().any(|p| p.is_mouth()) {
                out.push(format!("dungeon '{}': a cave with no way in", d.id));
            }
            for p in cave.passages.iter().filter(|p| p.hidden) {
                if p.is_mouth() || p.is_shaft() {
                    out.push(format!(
                        "dungeon '{}': only a passage between chambers can be hidden ('{}'-'{}')",
                        d.id, p.from, p.to
                    ));
                }
            }
            for g in &d.gates {
                let between = |p: &&crate::dungeons::Passage| {
                    (p.from == g.from && p.to == g.to) || (p.from == g.to && p.to == g.from)
                };
                if !cave.passages.iter().any(|p| between(&p)) {
                    out.push(format!(
                        "dungeon '{}': a gate on no passage '{}'-'{}'",
                        d.id, g.from, g.to
                    ));
                }
                if let Some(l) = &g.lever
                    && !known(&l.at)
                {
                    out.push(format!(
                        "dungeon '{}': a lever in no chamber '{}'",
                        d.id, l.at
                    ));
                }
                if !g.key.is_empty() && !self.items.contains_key(&g.key) {
                    out.push(format!(
                        "dungeon '{}': a gate's key is no item '{}'",
                        d.id, g.key
                    ));
                }
                if g.lever.is_none() && g.key.is_empty() {
                    out.push(format!(
                        "dungeon '{}': the gate '{}'-'{}' has no lever and no key",
                        d.id, g.from, g.to
                    ));
                }
            }
        }
        if d.cave.is_none() {
            return out;
        }
        for f in &d.foes {
            if !self.foes.contains_key(&f.foe) {
                out.push(format!("dungeon '{}': no foe '{}'", d.id, f.foe));
            }
            if !known(&f.at) {
                out.push(format!("dungeon '{}': foes in no chamber '{}'", d.id, f.at));
            }
        }
        for c in &d.chests {
            if !self.loot.contains_key(&c.loot) {
                out.push(format!("dungeon '{}': no loot list '{}'", d.id, c.loot));
            }
            if !known(&c.at) {
                out.push(format!(
                    "dungeon '{}': a chest in no chamber '{}'",
                    d.id, c.at
                ));
            }
        }
        for i in &d.items {
            if !self.items.contains_key(&i.item) {
                out.push(format!("dungeon '{}': no item '{}'", d.id, i.item));
            }
        }
        for v in &d.veins {
            if !self.items.contains_key(&v.ore) {
                out.push(format!("dungeon '{}': a vein of no item '{}'", d.id, v.ore));
            }
            if v.min > v.max || v.max == 0 {
                out.push(format!(
                    "dungeon '{}': a vein of '{}' gives nothing",
                    d.id, v.ore
                ));
            }
        }
        for at in d
            .lights
            .iter()
            .map(|l| &l.at)
            .chain(d.traps.iter().map(|t| &t.at))
            .chain(d.items.iter().map(|i| &i.at))
            .chain(d.veins.iter().map(|v| &v.at))
        {
            if !known(at) {
                out.push(format!("dungeon '{}': no chamber '{at}'", d.id));
            }
        }
        out
    }

    /// Whether the engine's records hold this module's data (else the built-in records stand).
    pub fn present_in(records: &Records) -> bool {
        records.of_kind("skill").next().is_some() && records.of_kind("item").next().is_some()
    }

    /// References that point nowhere (an origin's kit item, a loot list's entry).
    fn check(&self) -> Vec<String> {
        let mut out = Vec::new();
        for o in self.origins.values() {
            for k in &o.kit {
                if !self.items.contains_key(&k.item) {
                    out.push(format!("origin '{}': no item '{}'", o.id, k.item));
                }
            }
            for s in &o.skills {
                if !self.skills.contains_key(s) {
                    out.push(format!("origin '{}': no skill '{s}'", o.id));
                }
            }
        }
        for k in self.keepsakes.values() {
            if let Some(i) = &k.item
                && !self.items.contains_key(i)
            {
                out.push(format!("keepsake '{}': no item '{i}'", k.id));
            }
        }
        for l in self.loot.values() {
            for e in &l.entries {
                match (&e.item, &e.list) {
                    (Some(i), _) if !self.items.contains_key(i) => {
                        out.push(format!("loot '{}': no item '{i}'", l.id))
                    }
                    (_, Some(s)) if !self.loot.contains_key(s) => {
                        out.push(format!("loot '{}': no list '{s}'", l.id))
                    }
                    _ => {}
                }
            }
        }
        for f in self.factions.values() {
            if !f.outlook.is_empty() && !self.outlooks.contains_key(&f.outlook) {
                out.push(format!("faction '{}': no outlook '{}'", f.id, f.outlook));
            }
        }
        for h in self.homes.values() {
            if !h.deed.is_empty() && !self.items.contains_key(&h.deed) {
                out.push(format!("home '{}': no item '{}'", h.id, h.deed));
            }
            for s in &h.stages {
                for i in s.needs.keys() {
                    if !self.items.contains_key(i) {
                        out.push(format!("home '{}' stage '{}': no item '{i}'", h.id, s.id));
                    }
                }
            }
            for u in &h.upgrades {
                if !self.home_upgrades.contains_key(u) {
                    out.push(format!("home '{}': no upgrade '{u}'", h.id));
                }
            }
        }
        for d in self.dungeons.values() {
            if !self.zones.contains_key(&d.zone) {
                out.push(format!("dungeon '{}': no zone '{}'", d.id, d.zone));
            }
            if !d.boss.is_empty() && !self.foes.contains_key(&d.boss) {
                out.push(format!("dungeon '{}': no foe '{}'", d.id, d.boss));
            }
            if !d.boss_chest.is_empty() && !self.loot.contains_key(&d.boss_chest) {
                out.push(format!(
                    "dungeon '{}': no loot list '{}'",
                    d.id, d.boss_chest
                ));
            }
            out.extend(Self::check_dungeon_places(self, d));
        }
        out.extend(crate::fishing::check(self));
        out.extend(crate::dice::check(self));
        out.extend(crate::horses::check(self));
        out.extend(crate::titles::check(self));
        out.extend(crate::ascension::check(self));
        out.extend(crate::afflictions::check(self));
        out.extend(crate::enchanting::check(self));
        out.extend(crate::potions::check(self));
        out.extend(crate::tinkering::check(self));
        for u in self.home_upgrades.values() {
            if let Some(i) = &u.gives
                && !self.items.contains_key(i)
            {
                out.push(format!("home upgrade '{}': no item '{i}'", u.id));
            }
        }
        for f in self.foes.values() {
            if f.level[0] > f.level[1] || f.level[0] == 0 {
                out.push(format!("foe '{}': levels {:?}", f.id, f.level));
            }
            if f.health[0] <= 0.0 && !f.unharmable {
                out.push(format!("foe '{}': no health", f.id));
            }
        }
        for z in self.zones.values() {
            if z.levels[0] > z.levels[1] || z.levels[0] == 0 {
                out.push(format!("zone '{}': levels {:?}", z.id, z.levels));
            }
        }
        for r in self.recipes.values() {
            if !self.items.contains_key(&r.output) {
                out.push(format!("recipe '{}': no item '{}'", r.id, r.output));
            }
            for i in &r.inputs {
                for o in std::iter::once(&i.item).chain(i.or.iter()) {
                    if !o.starts_with('#') && !self.items.contains_key(o) {
                        out.push(format!("recipe '{}': no item '{o}'", r.id));
                    }
                }
            }
        }
        out
    }

    /// The item `id`, or an error naming it.
    pub fn item(&self, id: &str) -> Result<&ItemDef, String> {
        self.items.get(id).ok_or_else(|| {
            format!("no item '{id}' (records.list {{\"kind\": \"item\"}} lists them)")
        })
    }

    /// The skill `id`, or an error naming it.
    pub fn skill(&self, id: &str) -> Result<&SkillDef, String> {
        self.skills.get(id).ok_or_else(|| {
            format!("no skill '{id}' (records.list {{\"kind\": \"skill\"}} lists them)")
        })
    }
}

fn typed<T: DeserializeOwned>(
    records: &Records,
    kind: &str,
    problems: &mut Vec<String>,
) -> BTreeMap<String, T> {
    let mut out = BTreeMap::new();
    for rec in records.of_kind(kind) {
        let mut data = rec.data.clone();
        data.insert("id".into(), Value::String(rec.id.clone()));
        match serde_json::from_value::<T>(Value::Object(data)) {
            Ok(t) => {
                out.insert(rec.id.clone(), t);
            }
            Err(e) => problems.push(format!("{kind}.{}: {e}", rec.id)),
        }
    }
    out
}

/// Rebuilds the typed records when the engine's records change (and once at the start).
pub fn refresh(world: &mut World) {
    let Some(records) = world.get_resource::<Records>() else {
        return;
    };
    if !RpgRecords::present_in(records) {
        return;
    }
    let typed = RpgRecords::from_records(records);
    for p in &typed.problems {
        tracing::warn!("rpg records: {p}");
    }
    world.insert_resource(typed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn base_records_load_whole() {
        let r = RpgRecords::base();
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        assert_eq!(r.skills.len(), 42);
        assert_eq!(r.origins.len(), 13);
        assert_eq!(r.keepsakes.len(), 6);
        assert!(r.items.len() > 150);
        assert_eq!(r.skill_order.len(), 42);
        assert_eq!(r.skill_order[0], "one_handed_blades");
        assert_eq!(r.skill_order.last().unwrap(), "domination");
        assert_eq!(r.items["arming_sword"].id, "arming_sword");
        assert_eq!(r.items["arming_sword"].type_name, "One-handed blades");
        assert_eq!(r.factions.len(), 14);
        let tangle = &r.factions["thieves_guild"];
        assert_eq!(tangle.outlook, "thieves");
        assert_eq!(tangle.ranks.first().unwrap().standing, 0.0);
        assert_eq!(tangle.ranks.last().unwrap().standing, 90.0);
        assert!(r.outlooks["watch"].weigh("theft") > 1.0);
        assert!(r.outlooks["thieves"].weigh("theft") < 0.0);
    }

    #[test]
    fn plugins_change_records_field_by_field() {
        let mut records = Records::default();
        for (name, text) in BASE_FILES {
            records.apply(name, serde_json::from_str(text).unwrap());
        }
        let before = RpgRecords::from_records(&records).items["arming_sword"].clone();
        records.apply(
            "plugins/better_swords.json",
            json!([{"kind": "item", "id": "arming_sword", "damage": 20}]),
        );
        records.apply(
            "plugins/new.json",
            json!([{"kind": "item", "id": "spoon", "name": "Spoon"},
                   {"kind": "loot", "id": "cellar_crate", "delete": true}]),
        );
        let r = RpgRecords::from_records(&records);
        let after = &r.items["arming_sword"];
        assert_eq!(after.damage, 20.0);
        assert_eq!(after.name, before.name);
        assert_eq!(after.value_chits, before.value_chits);
        assert!(r.items.contains_key("spoon"));
        assert!(!r.loot.contains_key("cellar_crate"));
    }
}
