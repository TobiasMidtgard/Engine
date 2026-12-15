//! Enchanting: spells bound into things (wiki magic/enchanting.md).
//!
//! * **Vessels.** Every material holds only so much magic ([`VesselDef`], from the wiki's
//!   table: wood 1, iron 2, steel 3 .. basin glass 12; hushstone drinks it). A Masterwork item
//!   holds [`MASTERWORK_ROOM`] more. Some hold one kind only (bone: dark work; stormglass:
//!   storm) and some hold one kind best, for a quarter more strength. What an item is made of
//!   comes from its name and kind ([`vessel_of`]).
//! * **Enchantments** ([`EnchantmentDef`], from the wiki's tables): a rank whose size fills the
//!   vessel (Novice 1 .. Master 7), the kinds of item it goes into, and when it fires: weapons
//!   on hit, armour when worn or struck, clothing and jewellery worn, tools while carried, and a
//!   scroll (read once) or a wand (by its charge) fires a weapon enchantment's bolt.
//! * **Knowing one**: knowing its spell's effect (Magic's `magic.known`: fire for Ember edge),
//!   or having unmade an item that carried it (`rpg.unmake`: the item is gone, the enchantment
//!   is yours, as Skyrim's disenchanting), or being taught (the story's `rpg.learn_enchantment`).
//!   Your Enchanting rank caps the rank you can bind (Untrained: Novice work only).
//! * **Binding** at an enchanter's bench (a [`Station`] offering "enchanting", or an Ascendant
//!   of Making's hands): one item from the stack takes the enchantment, at a strength from your
//!   skill (half untrained, full at 50, a third more at Master), the vessel's best kind,
//!   Masterwork and the Wardwright (armour) and Charmer (worn) perks. Two in one item with the
//!   Expert perk Two spells, if both fit. Dark work needs a bone vessel or a soul gem.
//! * **Charge.** Weapons, tools and wands hold [`CHARGE_PER_ROOM`] charge for each point of
//!   their vessel; each enchantment that fires spends its size. Empty, it does nothing until
//!   recharged (`rpg.recharge`): at a bench from your own mana, at a Spillward Wardhouse for
//!   chits, at once from a soul gem, or slowly in sunlight while you carry glow-cloth. Worn
//!   work draws a trickle of the wearer's mana instead ([`WORN_DRAW`] a size; Charmer halves it).
//! * **The accent**: every piece carries its maker and a mark of their hand; a reader with
//!   enough Enchanting names the maker (`rpg.read_accent`). The Accent-free perk leaves none.
//! * **Dark work**: a hungry weapon drinks life from what it strikes and starves after its days
//!   unused, then feeds on whoever carries it; a cursed thing will not come off until a healer
//!   lifts the curse (`rpg.lift_curse`).
//!
//! What fires on a hit (a Slash, Pierce, Blunt or Ballistic blow from a body whose main hand
//! holds an enchanted weapon with charge): `fire_hit`, `cold_hit`, `storm_hit` (more damage of
//! that kind: Fire, Cold, Magic), `burn_dps`/`burn_s` (it burns on), `chill` (a stack; at
//! `freeze_at` stacks the body freezes for `freeze_s`: its time slowed to [`FROZEN_TIME`]),
//! `jump_m`/`jump_scale` (the storm jumps to the next body that near), `every_nth`/`glint_hit`
//! (every nth blow throws a blade at the nearest other foe), `armour_pierce` (that share of
//! the blow again, through armour), `rend_hit`/`rend_max` (shards lodge; a full set rips out),
//! `undead_hit` (against the undead and vampires), `heal_on_hit`, `drain` (dark: a share of
//! the blow back as health). Follow-up damage is never a physical kind, so it fires nothing.
//!
//! What worn work does: `resist_fire`, `resist_frost`, `resist_storm`, `spell_power`,
//! `safe_fall_m`, `sneak` (added to [`CharacterStats`]), `silent_armour` (no armour noise),
//! `carry_scale`, `mana_regen_scale`, `magic_harm_scale`, `fall_harm_scale`, `thorns` (damage
//! back at whoever strikes you), `second_wind` (once a day a killing blow leaves you
//! standing), `light` (the game lights you), `cursed`. Other keys are for other modules and the
//! story to read from `rpg.enchanting` (`speed_scale`, `knock_out`, `homing`, `returning`,
//! `block_soak`, `rebound`, `night_eyes`, `water_walking`, `truthsense`, `all_tongues`,
//! `silent_pick`, `patient_rope`, `dry_pocket`, `seekers_compass`, `lockward`, `warmth`).
//!
//! Story events: `enchanted` (item: the item id, place: the enchantments, amount: their size),
//! `unmade`, `recharged`, `second_wind`, `curse_lifted`, `scroll_read`, `wand_used`,
//! `enchantment_learned`.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::time::LocalTimeScale;
use engine_world::{DamageEvent, DamageKind, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, fail, who};
use crate::craft::Station;
use crate::items::Slot;
use crate::skills::Rank;
use crate::stats::Vitals;
use crate::{Belongings, CharacterStats, ItemDef, Quality, RpgRecords, SkillUse, Skills};

/// The skill.
pub const SKILL: &str = "enchanting";
/// More room in a Masterwork item, and in a Fine one.
pub const MASTERWORK_ROOM: u32 = 2;
pub const FINE_ROOM: u32 = 1;
/// Charge a weapon, tool or wand holds for each point of room in its vessel.
pub const CHARGE_PER_ROOM: f32 = 20.0;
/// The mana a worn enchantment draws, as a share of mana's return, for each point of its size.
pub const WORN_DRAW: f32 = 0.04;
/// How near a bench must be, m.
pub const BENCH_M: f64 = 3.5;
/// A burning body takes its burn every this many seconds.
pub const BURN_TICK_S: f32 = 1.0;
/// Chill stacks fade after this long without a cold blow, s.
pub const CHILL_FADES_S: f32 = 6.0;
/// A frozen body's time runs this fast.
pub const FROZEN_TIME: f32 = 0.12;
/// Mana a bench spends for each point of charge.
pub const MANA_PER_CHARGE: f32 = 0.5;
/// Chits a Spillward Wardhouse asks for each point of charge.
pub const WARDHOUSE_CHITS: f32 = 0.5;
/// Charge glow-cloth gives back in sunlight, each game hour.
pub const SUN_CHARGE_PER_H: f32 = 6.0;
/// What a healer asks to lift a curse, chits.
pub const LIFT_CURSE_CHITS: u64 = 80;
/// A scroll's or a wand's reach, m.
pub const BOLT_M: f64 = 25.0;
/// A starving weapon feeds on its holder this often, s.
pub const STARVE_TICK_S: f32 = 2.0;
/// Glow-cloth and soul gems (items).
pub const GLOW_CLOTH: &str = "glow_cloth";
pub const SOUL_GEM: &str = "soul_gems";
pub const BLANK_SCROLL: &str = "blank_scroll";

/// Keys whose number is a count or a flag, not scaled by strength.
const UNSCALED: [&str; 27] = [
    "light",
    "second_wind",
    "cursed",
    "silent_armour",
    "silent_pick",
    "night_eyes",
    "water_walking",
    "truthsense",
    "all_tongues",
    "patient_rope",
    "dry_pocket",
    "seekers_compass",
    "lockward",
    "knock_out",
    "homing",
    "returning",
    "block_soak",
    "rebound",
    "every_nth",
    "freeze_at",
    "freeze_s",
    "chill",
    "jump_m",
    "glint_m",
    "rend_max",
    "starve_days",
    "burn_s",
];

/// The marks an enchanter's hand leaves (STAND-IN words).
const ACCENTS: [&str; 10] = [
    "a tight spiral where the binding starts",
    "three short strokes, like a tally",
    "a hooked tail on every line",
    "a knot that doubles back on itself",
    "dots like rain between the lines",
    "a thin double ring",
    "a slanting cross at each turn",
    "a looped crown over the last line",
    "lines that never quite close",
    "a small eye drawn in the grain",
];

// ---------------------------------------------------------------- records

/// An enchantment (`enchantment` records, from the wiki's tables).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EnchantmentDef {
    pub id: String,
    pub name: String,
    /// novice, apprentice, adept, expert, master.
    pub rank: String,
    /// How much of a vessel it fills.
    pub size: u32,
    /// The kinds of item it goes into (weapon, armour, shield, clothing, jewellery, tool).
    pub items: Vec<String>,
    /// When it fires: hit, struck, worn.
    pub on: String,
    /// Its kind, for a vessel's best and only: fire, frost, storm, life, mind, clean, dark, none.
    pub element: String,
    /// The spell effect (Magic's key) whose knowing lets you bind it.
    pub needs: String,
    /// The wiki's words.
    pub does: String,
    pub powers: BTreeMap<String, f32>,
    /// What a scroll or a wand of it fires: fire, cold, storm, light (damage), burn_s, chill,
    /// jump_m, jump_scale, undead_scale.
    pub bolt: BTreeMap<String, f32>,
    pub dark: bool,
    /// Only other modules and the story read its keys.
    pub story: bool,
    pub colour: [f32; 3],
}

impl EnchantmentDef {
    pub fn power(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(0.0)
    }

    /// Its rank as a skill rank.
    pub fn skill_rank(&self) -> Rank {
        match self.rank.as_str() {
            "novice" => Rank::Novice,
            "apprentice" => Rank::Apprentice,
            "adept" => Rank::Adept,
            "expert" => Rank::Expert,
            _ => Rank::Master,
        }
    }
}

/// What a material holds (`vessel` records).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VesselDef {
    pub id: String,
    pub name: String,
    pub capacity: u32,
    /// The only kinds it holds (none: anything).
    pub only: Vec<String>,
    /// The kinds it holds best.
    pub best: Vec<String>,
    pub holds: String,
    /// It drinks enchantments (hushstone): nothing binds.
    pub drinks: bool,
}

pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    for (id, d) in &records.enchantments {
        if d.size == 0 {
            out.push(format!("enchantment {id}: size 0"));
        }
        if !matches!(d.on.as_str(), "hit" | "struck" | "worn") {
            out.push(format!("enchantment {id}: fires on {:?}", d.on));
        }
    }
    for v in [
        "wood", "iron", "steel", "silver", "cloth", "leather", "paper", "wand",
    ] {
        if !records.vessels.contains_key(v) {
            out.push(format!("vessel {v} missing"));
        }
    }
    out
}

// ---------------------------------------------------------------- on the item

/// What is bound into one item (on its [`Stack`](crate::Stack), saved with it).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Enchant {
    /// The enchantments bound (one, or two by an Expert's hand).
    pub ids: Vec<String>,
    /// Strength: 1 at an Adept's hand in a plain vessel.
    pub power: f32,
    /// Charge left and the most it holds (weapons, tools, wands; 0 for worn work and scrolls).
    pub charge: f32,
    pub max_charge: f32,
    /// Who made it, and the mark of their hand ("" when hidden).
    pub maker: String,
    pub accent: String,
    /// Dark work: it will not come off.
    pub cursed: bool,
    /// When a hungry thing last fed (game hours).
    pub fed_h: f64,
    /// Blows landed with it (Glint's count).
    pub blows: u32,
}

impl Enchant {
    pub fn has(&self, id: &str) -> bool {
        self.ids.iter().any(|i| i == id)
    }
}

/// The kind of item, for which enchantments go into it: weapon, shield, armour, clothing,
/// jewellery, tool, scroll, wand, or "" (nothing goes in).
pub fn item_kind(def: &ItemDef) -> &'static str {
    if def.id == BLANK_SCROLL || def.id.ends_with("_scroll") {
        return "scroll";
    }
    match def.category.as_str() {
        "weapon" | "ammo" => "weapon",
        "shield" => "shield",
        "armour" => "armour",
        "clothing" => {
            if def.slots.iter().any(|s| matches!(s, Slot::Neck)) || def.id.contains("circlet") {
                "jewellery"
            } else {
                "clothing"
            }
        }
        "focus" => {
            if def.id.contains("wand") {
                "wand"
            } else if def.id.contains("ring") || def.id.contains("orb") {
                "jewellery"
            } else {
                "weapon"
            }
        }
        "tool" => "tool",
        _ => "",
    }
}

/// What an item is made of, as a vessel id: a material in its name first (silver, bone,
/// stormglass ..), else by its kind (bows, staves, clubs and poles are wood; swords and
/// anything better made steel, common axes, maces and knives iron; mail and plate steel, leather leather; clothes cloth; rings silver;
/// a scroll paper; a wand a wand).
pub fn vessel_of(def: &ItemDef) -> &'static str {
    let words = format!("{} {}", def.id, def.name.to_lowercase());
    for (w, v) in [
        ("basin", "basin_glass"),
        ("stormglass", "stormglass"),
        ("heartwood", "avarren_heartwood"),
        ("avarren", "avarren_heartwood"),
        ("brinewing", "brinewing_scale"),
        ("pattern", "patternwork_tiles"),
        ("hushstone", "hushstone"),
        ("bone", "bone"),
        ("silver", "silver"),
        ("gold", "gold"),
        ("steel", "steel"),
        ("iron", "iron"),
    ] {
        if words.contains(w) {
            return v;
        }
    }
    let ty = def.type_name.to_lowercase();
    match item_kind(def) {
        "scroll" => "paper",
        "wand" => "wand",
        "jewellery" => "silver",
        "clothing" => "cloth",
        "armour" => match def.armour.map(|a| a.rating) {
            Some(r) if r >= 10.0 => "steel",
            _ if ty.contains("heavy") || ty.contains("medium") => "steel",
            _ => "leather",
        },
        "tool" => "iron",
        "weapon" | "shield" => {
            let wooden = [
                "bow", "staff", "stave", "club", "pole", "crook", "broom", "rod",
            ];
            // Swords are steel; common axes, maces, knives and spearheads iron; anything
            // better made, steel.
            if wooden.iter().any(|w| words.contains(w) || ty.contains(w)) {
                "wood"
            } else if ty.contains("blades") || def.rarity != "Common" {
                "steel"
            } else {
                "iron"
            }
        }
        _ => "",
    }
}

/// The room an item has: its vessel's capacity, more if well made.
pub fn room_of(records: &RpgRecords, def: &ItemDef, quality: Quality) -> u32 {
    let cap = records
        .vessels
        .get(vessel_of(def))
        .map_or(0, |v| v.capacity);
    if cap == 0 {
        return 0;
    }
    cap + match quality {
        Quality::Masterwork => MASTERWORK_ROOM,
        Quality::Fine => FINE_ROOM,
        Quality::Common => 0,
    }
}

/// How strong a binding is: half untrained, full at 50, a third more at 100; more in a vessel
/// that holds its kind best, in fine work and with the fitting perk.
pub fn strength(level: u32, best: bool, quality: Quality, perk: bool) -> f32 {
    let l = level.min(100) as f32;
    let base = if l <= 50.0 {
        0.5 + 0.5 * l / 50.0
    } else {
        1.0 + 0.33 * (l - 50.0) / 50.0
    };
    let q = match quality {
        Quality::Masterwork => 1.15,
        Quality::Fine => 1.05,
        Quality::Common => 1.0,
    };
    base * if best { 1.25 } else { 1.0 } * q * if perk { 1.25 } else { 1.0 }
}

/// The mark of a maker's hand.
pub fn accent_of(maker: &str) -> String {
    let i = (crate::foes::unit(&["accent", maker]) * ACCENTS.len() as f32) as usize;
    ACCENTS[i.min(ACCENTS.len() - 1)].to_string()
}

/// An item's name with what is bound in it ("Arming sword of Ember edge").
pub fn display_name(records: &RpgRecords, def: &ItemDef, e: &Enchant) -> String {
    let names: Vec<String> = e
        .ids
        .iter()
        .map(|i| {
            records
                .enchantments
                .get(i)
                .map_or(i.clone(), |d| d.name.clone())
        })
        .collect();
    if names.is_empty() {
        def.name.clone()
    } else {
        format!("{} of {}", def.name, names.join(" and "))
    }
}

/// An enchanted stack for others to show: {ids, names, power, charge, max_charge, cursed,
/// maker, accent, colour, element}.
pub fn enchant_json(records: &RpgRecords, e: &Enchant) -> Value {
    let first = e.ids.first().and_then(|i| records.enchantments.get(i));
    json!({
        "ids": e.ids,
        "names": e.ids.iter().map(|i| records.enchantments.get(i).map_or(i.clone(), |d| d.name.clone())).collect::<Vec<_>>(),
        "power": e.power,
        "charge": e.charge,
        "max_charge": e.max_charge,
        "cursed": e.cursed,
        "maker": e.maker,
        "accent": e.accent,
        "element": first.map_or(String::new(), |d| d.element.clone()),
        "colour": first.map_or([1.0, 1.0, 1.0], |d| d.colour),
    })
}

// ---------------------------------------------------------------- the enchanter and the wearer

/// What a body knows of enchanting (saved).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Enchanter {
    /// Enchantments learned by unmaking or being taught.
    pub known: BTreeSet<String>,
    pub made: u32,
    pub unmade: u32,
}

/// What the work a body wears and carries does to it now (set with its equipment each frame;
/// not saved but the day a second wind was spent).
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct Worn {
    /// `_scale` keys multiplied together, the rest added.
    pub powers: BTreeMap<String, f32>,
    /// Share of mana's return the worn work draws.
    pub draw: f32,
    /// The colour of a worn light, if one is worn.
    pub light: Option<[f32; 3]>,
    /// The game day a second wind was spent.
    pub second_wind_day: Option<u64>,
}

impl Worn {
    pub fn scale(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(1.0)
    }

    pub fn bonus(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(0.0)
    }

    pub fn has(&self, key: &str) -> bool {
        self.powers.get(key).is_some_and(|v| *v != 0.0)
    }

    /// The share of a blow of this kind that lands.
    pub fn taken(&self, kind: DamageKind) -> f32 {
        match kind {
            DamageKind::Magic => self.scale("magic_harm_scale"),
            DamageKind::Fall => self.scale("fall_harm_scale"),
            _ => 1.0,
        }
    }

    /// Puts what it does on the derived numbers.
    pub fn apply(&self, s: &mut CharacterStats) {
        s.resist_fire = (s.resist_fire + self.bonus("resist_fire")).min(0.9);
        s.resist_frost = (s.resist_frost + self.bonus("resist_frost")).min(0.9);
        s.resist_storm = (s.resist_storm + self.bonus("resist_storm")).min(0.9);
        s.spell_power += self.bonus("spell_power");
        s.safe_fall_m += self.bonus("safe_fall_m");
        s.sneak_bonus += self.bonus("sneak");
        if self.has("silent_armour") {
            s.costs.sneak = 0.0;
        }
        let carry = self.scale("carry_scale");
        if carry != 1.0 {
            s.carry_limit_kg *= carry;
            s.overloaded = s.carried_kg > s.carry_limit_kg;
        }
    }
}

fn scaled(key: &str, v: f32, p: f32) -> f32 {
    if UNSCALED.contains(&key) {
        v
    } else if key.ends_with("_scale") {
        1.0 + (v - 1.0) * p
    } else {
        v * p
    }
}

/// What the work a body wears (and the tools it carries) does to it.
pub fn worn_of(bag: &Belongings, records: &RpgRecords, skills: Option<&Skills>) -> Worn {
    let mut w = Worn::default();
    let charmer = skills.is_some_and(|s| s.has_perk(SKILL, "charmer"));
    for s in &bag.stacks {
        let Some(e) = &s.enchant else { continue };
        let Some(def) = records.items.get(&s.item) else {
            continue;
        };
        let kind = item_kind(def);
        if s.worn.is_none() && kind != "tool" {
            continue;
        }
        for id in &e.ids {
            let Some(d) = records.enchantments.get(id) else {
                continue;
            };
            if d.on == "hit" {
                continue;
            }
            for (k, v) in &d.powers {
                let v = scaled(k, *v, e.power);
                if k.ends_with("_scale") {
                    *w.powers.entry(k.clone()).or_insert(1.0) *= v;
                } else {
                    *w.powers.entry(k.clone()).or_insert(0.0) += v;
                }
            }
            if d.power("light") > 0.0 {
                w.light = Some(d.colour);
            }
            if kind != "tool" {
                w.draw += WORN_DRAW * d.size as f32 * if charmer { 0.5 } else { 1.0 };
            }
        }
    }
    w.draw = w.draw.min(0.8);
    w
}

/// A blow's mark on the body it struck: burning, chill, shards (not saved: it passes).
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct Struck {
    pub burn_s: f32,
    pub burn_dps: f32,
    pub burn_tick: f32,
    pub chill: u8,
    pub chill_s: f32,
    pub frozen_s: f32,
    pub shards: u8,
    pub by: Option<Entity>,
}

/// Something enchanting did, for the game to show: `what` is "hit" (an enchantment fired on a
/// blow: `id` which), "frozen", "arc" (`to`: where it jumped), "glint" (from `at` to `to`),
/// "rend", "radiant", "drink", "thorns", "empty" (out of charge), "starving", "bound",
/// "unmade", "recharged", "second_wind", "uncursed", "bolt" (from `at` to `to`), "learned".
#[derive(Message, Debug, Clone, PartialEq)]
pub struct EnchantMoment {
    pub who: Entity,
    pub what: String,
    pub id: String,
    pub at: DVec3,
    pub to: Option<DVec3>,
    pub target: Option<Entity>,
}

fn moment(world: &mut World, who: Entity, what: &str, id: &str, at: DVec3, to: Option<DVec3>) {
    world.write_message(EnchantMoment {
        who,
        what: what.into(),
        id: id.into(),
        at,
        to,
        target: None,
    });
}

fn story(world: &mut World, kind: &str, actor: Entity, item: &str, place: &str, amount: f64) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target: None,
        item: item.into(),
        place: place.into(),
        amount,
    });
}

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

fn physical(kind: DamageKind) -> bool {
    matches!(
        kind,
        DamageKind::Blunt | DamageKind::Slash | DamageKind::Pierce | DamageKind::Ballistic
    )
}

fn hurt(world: &mut World, target: Entity, kind: DamageKind, amount: f32, by: Entity) {
    if amount <= 0.0 {
        return;
    }
    let point = at_of(world, target) + DVec3::Y;
    world.write_message(DamageEvent {
        target,
        amount,
        kind,
        point,
        impulse: Vec3::ZERO,
        source: Some(by),
    });
}

/// The undead and vampires (Radiant's quarry).
fn undead(world: &World, records: &RpgRecords, e: Entity) -> bool {
    if world
        .get::<crate::afflictions::Afflicted>(e)
        .is_some_and(|a| a.has("vampirism"))
    {
        return true;
    }
    world.get::<crate::foes::FoeLevel>(e).is_some_and(|f| {
        records
            .foes
            .get(&f.kind)
            .is_some_and(|d| matches!(d.family.as_str(), "undead" | "vampire"))
    })
}

/// The nearest body (rules' or a foe's) to `from` within `reach`, other than those in `not`.
fn nearest_body(world: &mut World, from: DVec3, reach: f64, not: &[Entity]) -> Option<Entity> {
    let mut q = world
        .query_filtered::<(Entity, &Transform), Or<(With<Vitals>, With<crate::foes::FoeLevel>)>>();
    q.iter(world)
        .filter(|(e, _)| !not.contains(e))
        .filter(|(e, _)| world.get::<Vitals>(*e).is_none_or(|v| !v.down))
        .map(|(e, t)| (e, t.translation.distance(from)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// The main hand's enchanted stack: its index and enchant.
fn main_enchant(world: &World, who: Entity) -> Option<(usize, Enchant)> {
    let records = world.get_resource::<RpgRecords>()?;
    let bag = world.get::<Belongings>(who)?;
    let (i, s) = bag.worn_in(records, Slot::MainHand)?;
    s.enchant.clone().map(|e| (i, e))
}

fn set_enchant(world: &mut World, who: Entity, i: usize, e: Enchant) {
    if let Some(mut bag) = world.get_mut::<Belongings>(who)
        && let Some(s) = bag.stacks.get_mut(i)
        && s.enchant.as_ref() != Some(&e)
    {
        s.enchant = Some(e);
    }
}

// ---------------------------------------------------------------- systems

/// Enchanted blows land (`Update`): the struck body takes what the weapon carries, and thorns
/// strike back at whoever hit armour that bears them.
pub fn strike(world: &mut World, mut seen: Local<MessageCursor<DamageEvent>>) {
    let hits: Vec<DamageEvent> = {
        let Some(m) = world.get_resource::<Messages<DamageEvent>>() else {
            return;
        };
        seen.read(m)
            .filter(|h| physical(h.kind) && h.amount > 0.0)
            .cloned()
            .collect()
    };
    if hits.is_empty() {
        return;
    }
    let records = world.resource::<RpgRecords>().clone();
    for hit in hits {
        if let Some(src) = hit.source
            && src != hit.target
        {
            on_hit(world, &records, src, &hit);
            let thorns = world
                .get::<Worn>(hit.target)
                .map_or(0.0, |w| w.bonus("thorns"));
            if thorns > 0.0 {
                hurt(world, src, DamageKind::Magic, thorns, hit.target);
                let at = at_of(world, src) + DVec3::Y;
                moment(world, hit.target, "thorns", "bramble_mail", at, None);
            }
        }
    }
}

fn on_hit(world: &mut World, records: &RpgRecords, src: Entity, hit: &DamageEvent) {
    let Some((i, mut e)) = main_enchant(world, src) else {
        return;
    };
    let target = hit.target;
    let p = e.power;
    let now = crate::reputation::game_hours(world);
    let at = at_of(world, target) + DVec3::Y;
    let mut spent = 0.0;
    let had = e.charge;
    e.blows += 1;
    for id in e.ids.clone() {
        let Some(d) = records.enchantments.get(&id) else {
            continue;
        };
        if d.on != "hit" || d.story {
            continue;
        }
        let cost = d.size as f32;
        if e.max_charge > 0.0 && e.charge - spent < cost {
            continue;
        }
        spent += cost;
        let v = |k: &str| scaled(k, d.power(k), p);
        hurt(world, target, DamageKind::Fire, v("fire_hit"), src);
        hurt(world, target, DamageKind::Cold, v("cold_hit"), src);
        hurt(world, target, DamageKind::Magic, v("storm_hit"), src);
        hurt(
            world,
            target,
            DamageKind::Magic,
            hit.amount * v("armour_pierce"),
            src,
        );
        if d.power("burn_dps") > 0.0 || d.power("chill") > 0.0 || d.power("rend_hit") > 0.0 {
            let mut s = world.get::<Struck>(target).cloned().unwrap_or_default();
            s.by = Some(src);
            if d.power("burn_dps") > 0.0 {
                s.burn_s = s.burn_s.max(d.power("burn_s"));
                s.burn_dps = s.burn_dps.max(v("burn_dps"));
            }
            if d.power("chill") > 0.0 {
                s.chill = s.chill.saturating_add(d.power("chill") as u8);
                s.chill_s = CHILL_FADES_S;
                if s.chill as f32 >= d.power("freeze_at").max(1.0) {
                    s.chill = 0;
                    s.frozen_s = d.power("freeze_s").max(0.5);
                    moment(world, src, "frozen", &id, at, None);
                }
            }
            if d.power("rend_hit") > 0.0 {
                let most = d.power("rend_max").max(1.0) as u8;
                if s.shards >= most {
                    hurt(
                        world,
                        target,
                        DamageKind::Magic,
                        v("rend_hit") * s.shards as f32,
                        src,
                    );
                    s.shards = 0;
                    moment(world, src, "rend", &id, at, None);
                } else {
                    s.shards += 1;
                }
            }
            world.entity_mut(target).insert(s);
        }
        if d.power("jump_m") > 0.0
            && let Some(next) = nearest_body(
                world,
                at_of(world, target),
                f64::from(d.power("jump_m")),
                &[src, target],
            )
        {
            let amount = v("storm_hit") * d.power("jump_scale").max(0.1);
            hurt(world, next, DamageKind::Magic, amount, src);
            let to = at_of(world, next) + DVec3::Y;
            moment(world, src, "arc", &id, at, Some(to));
        }
        let nth = d.power("every_nth") as u32;
        if nth > 0
            && e.blows.is_multiple_of(nth)
            && let Some(foe) = nearest_body(
                world,
                at_of(world, src),
                f64::from(d.power("glint_m")),
                &[src, target],
            )
        {
            hurt(world, foe, DamageKind::Magic, v("glint_hit"), src);
            let from = at_of(world, src) + DVec3::Y * 1.6;
            let to = at_of(world, foe) + DVec3::Y;
            moment(world, src, "glint", &id, from, Some(to));
        }
        if d.power("undead_hit") > 0.0 && undead(world, records, target) {
            hurt(world, target, DamageKind::Magic, v("undead_hit"), src);
            moment(world, src, "radiant", &id, at, None);
        }
        let heal = v("heal_on_hit") + hit.amount * v("drain");
        if heal > 0.0
            && let Some(mut sv) = world.get_mut::<Vitals>(src)
            && !sv.down
        {
            sv.health = (sv.health + heal).min(sv.max_health);
        }
        if d.power("drain") > 0.0 {
            e.fed_h = now;
            moment(world, src, "drink", &id, at, None);
        }
        moment(world, src, "hit", &id, at, None);
    }
    if e.max_charge > 0.0 {
        e.charge = (e.charge - spent).max(0.0);
        let least = e
            .ids
            .iter()
            .filter_map(|i| records.enchantments.get(i))
            .filter(|d| d.on == "hit" && !d.story)
            .map(|d| d.size as f32)
            .fold(f32::MAX, f32::min);
        if had >= least && e.charge < least {
            let first = e.ids.first().cloned().unwrap_or_default();
            moment(world, src, "empty", &first, at, None);
        }
    }
    set_enchant(world, src, i, e);
}

/// What passes with time (`Update`): burning, chill fading, the frozen thawing, hungry work
/// starving and feeding on its holder, glow-cloth filling charge in the sun.
#[allow(clippy::type_complexity)]
pub fn tend(
    world: &mut World,
    mut last_h: Local<Option<f64>>,
    mut starve: Local<f32>,
    mut warned: Local<BTreeMap<Entity, u64>>,
) {
    let dt = world.resource::<Time>().delta_secs();
    let now = crate::reputation::game_hours(world);
    let game_dh = last_h.map_or(0.0, |l| (now - l).max(0.0)) as f32;
    *last_h = Some(now);
    // Burning, chill, frost.
    let struck: Vec<(Entity, Struck)> = world
        .query::<(Entity, &Struck)>()
        .iter(world)
        .map(|(e, s)| (e, s.clone()))
        .collect();
    for (e, mut s) in struck {
        if s.burn_s > 0.0 {
            s.burn_tick += dt;
            s.burn_s -= dt;
            if s.burn_tick >= BURN_TICK_S {
                s.burn_tick -= BURN_TICK_S;
                if let Some(by) = s.by {
                    hurt(world, e, DamageKind::Fire, s.burn_dps * BURN_TICK_S, by);
                }
            }
            if s.burn_s <= 0.0 {
                s.burn_s = 0.0;
                s.burn_dps = 0.0;
                s.burn_tick = 0.0;
            }
        }
        if s.chill > 0 {
            s.chill_s -= dt;
            if s.chill_s <= 0.0 {
                s.chill = 0;
            }
        }
        let was_frozen = s.frozen_s > 0.0;
        if was_frozen {
            // Frozen time runs slow: the thaw counts in the world's seconds, not its own.
            s.frozen_s -= dt;
            let slow = world
                .get::<LocalTimeScale>(e)
                .is_some_and(|t| (t.factor - FROZEN_TIME).abs() < 1e-4);
            if s.frozen_s > 0.0 && !slow {
                let t = world.get::<LocalTimeScale>(e).copied().unwrap_or_default();
                world.entity_mut(e).insert(LocalTimeScale {
                    factor: FROZEN_TIME,
                    ..t
                });
            } else if s.frozen_s <= 0.0 {
                s.frozen_s = 0.0;
                if slow && let Some(mut t) = world.get_mut::<LocalTimeScale>(e) {
                    t.factor = 1.0;
                }
            }
        }
        let done = s.burn_s <= 0.0 && s.chill == 0 && s.frozen_s <= 0.0 && s.shards == 0;
        if done {
            world.entity_mut(e).remove::<Struck>();
        } else if world.get::<Struck>(e) != Some(&s) {
            world.entity_mut(e).insert(s);
        }
    }
    // Hungry work and the sun's charge.
    *starve += dt;
    let feed = *starve >= STARVE_TICK_S;
    if feed {
        *starve = 0.0;
    }
    let records = world.resource::<RpgRecords>().clone();
    let today = (now / 24.0).floor() as u64;
    let holders: Vec<(Entity, f32)> = world
        .query::<(Entity, &Belongings, Option<&crate::survival::Surroundings>)>()
        .iter(world)
        .filter(|(_, b, _)| b.stacks.iter().any(|s| s.enchant.is_some()))
        .map(|(e, b, s)| {
            let sun = if b.count(GLOW_CLOTH) > 0 {
                s.map_or(0.0, |s| s.sun)
            } else {
                0.0
            };
            (e, sun)
        })
        .collect();
    for (e, sun) in holders {
        let mut hungry = 0.0f32;
        let mut hungry_id = String::new();
        if let Some(mut bag) = world.get_mut::<Belongings>(e) {
            for s in bag.stacks.iter_mut() {
                let Some(en) = s.enchant.as_mut() else {
                    continue;
                };
                if sun > 0.5 && en.max_charge > 0.0 && en.charge < en.max_charge && game_dh > 0.0 {
                    en.charge = (en.charge + SUN_CHARGE_PER_H * game_dh).min(en.max_charge);
                }
                for id in &en.ids {
                    let Some(d) = records.enchantments.get(id) else {
                        continue;
                    };
                    let days = d.power("starve_days");
                    if days > 0.0 && now - en.fed_h > f64::from(days) * 24.0 {
                        hungry += d.power("starve_dps");
                        hungry_id = id.clone();
                    }
                }
            }
        }
        if hungry > 0.0 {
            if feed {
                let point = at_of(world, e) + DVec3::Y;
                world.write_message(DamageEvent {
                    target: e,
                    amount: hungry * STARVE_TICK_S,
                    kind: DamageKind::Bleed,
                    point,
                    impulse: Vec3::ZERO,
                    source: Some(e),
                });
            }
            if warned.get(&e) != Some(&today) {
                warned.insert(e, today);
                let at = at_of(world, e) + DVec3::Y;
                moment(world, e, "starving", &hungry_id, at, None);
            }
        }
    }
}

// ---------------------------------------------------------------- binding and its kin

/// Whether `who` knows an enchantment: learned, or its spell's effect known to Magic.
pub fn knows(world: &mut World, who: Entity, d: &EnchantmentDef) -> bool {
    if world
        .get::<Enchanter>(who)
        .is_some_and(|k| k.known.contains(&d.id))
    {
        return true;
    }
    if d.needs.is_empty() || !world.contains_resource::<engine_core::registry::ApiRegistry>() {
        return false;
    }
    engine_core::registry::call_api(world, "magic.known", json!({"caster": who.to_bits()}))
        .ok()
        .and_then(|v| v.get("effects").cloned())
        .and_then(|v| v.as_array().cloned())
        .is_some_and(|fx| fx.iter().any(|f| f.as_str() == Some(d.needs.as_str())))
}

/// An enchanter's bench near `who` (or the one named), or an Ascendant of Making's hands.
fn bench(world: &mut World, who: Entity, args: &Value) -> Option<Station> {
    if let Some(at) = args.get("at")
        && let Ok(e) = engine_core::registry::resolve_entity(world, at)
    {
        return world.get::<Station>(e).filter(|s| s.offers(SKILL)).cloned();
    }
    let here = at_of(world, who);
    let mut q = world.query::<(&Station, &Transform)>();
    if let Some(s) = q
        .iter(world)
        .filter(|(s, t)| s.offers(SKILL) && t.translation.distance(here) <= BENCH_M)
        .map(|(s, _)| s.clone())
        .next()
    {
        return Some(s);
    }
    crate::craft::station_for(world, who, None).filter(|s| s.offers(SKILL))
}

fn enchant_ids(args: &Value) -> Vec<String> {
    match (args.get("enchantments"), args.get("enchantment")) {
        (Some(Value::Array(a)), _) => a
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        (_, Some(Value::String(s))) => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("someone".to_string(), |n| n.as_str().to_string())
}

/// Binds enchantments into one of an item: the checks of `rpg.enchant`, at a bench or not.
pub fn bind(
    world: &mut World,
    who: Entity,
    item: &str,
    ids: &[String],
) -> Result<(String, Enchant), String> {
    let records = world.resource::<RpgRecords>().clone();
    let def = records.item(item)?.clone();
    if ids.is_empty() {
        return Err("say which enchantment".into());
    }
    if ids.len() > 2 {
        return Err("No hand binds more than two spells into one thing.".into());
    }
    let skills = world.get::<Skills>(who).cloned().unwrap_or_default();
    if ids.len() == 2 && !skills.has_perk(SKILL, "two_spells") {
        return Err("Two spells in one thing is Expert work (the Two spells perk).".into());
    }
    let rank = skills.rank(SKILL).max(Rank::Novice);
    let kind = item_kind(&def);
    let mut defs = Vec::new();
    for id in ids {
        let d = records
            .enchantments
            .get(id)
            .ok_or_else(|| format!("no enchantment called {id}"))?
            .clone();
        if !knows(world, who, &d) {
            return Err(format!(
                "You don't know {}: unmake something that carries it, or learn its spell.",
                d.name
            ));
        }
        if d.skill_rank() > rank {
            return Err(format!(
                "{} is {} work; your hand is {}.",
                d.name,
                d.skill_rank().name(),
                rank.name()
            ));
        }
        let fits = d.items.iter().any(|k| k == kind)
            || (matches!(kind, "scroll" | "wand") && !d.bolt.is_empty());
        if !fits {
            return Err(format!("{} doesn't go into {}.", d.name, def.name));
        }
        defs.push(d);
    }
    let vessel_id = vessel_of(&def);
    let vessel = records
        .vessels
        .get(vessel_id)
        .cloned()
        .ok_or_else(|| format!("{} holds no magic.", def.name))?;
    if vessel.drinks {
        return Err(format!(
            "{} drinks enchantments: nothing binds to it.",
            vessel.name
        ));
    }
    if vessel.id == "basin_glass" && !skills.has_perk(SKILL, "great_work") {
        return Err("Basin glass is a master's vessel (the Great work perk).".into());
    }
    if let Some(d) = defs
        .iter()
        .find(|d| !vessel.only.is_empty() && !vessel.only.contains(&d.element))
    {
        return Err(format!(
            "{} holds {} work only; {} is not.",
            vessel.name,
            vessel.only.join(" and "),
            d.name
        ));
    }
    let bag = world
        .get::<Belongings>(who)
        .ok_or("nothing carried")?
        .clone();
    let Some(i) = bag
        .stacks
        .iter()
        .position(|s| s.item == item && s.enchant.is_none())
    else {
        return Err(format!("no plain {} carried", def.name));
    };
    let quality = bag.stacks[i].quality;
    let room = room_of(&records, &def, quality);
    let size: u32 = defs.iter().map(|d| d.size).sum();
    if size > room {
        return Err(format!(
            "{} ({}) holds {room}; {} {} {size}.",
            def.name,
            vessel.name.to_lowercase(),
            defs.iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>()
                .join(" and "),
            if defs.len() > 1 { "need" } else { "needs" }
        ));
    }
    let dark_without_bone = defs.iter().any(|d| d.dark) && vessel.id != "bone";
    if dark_without_bone && bag.count(SOUL_GEM) == 0 {
        return Err("Dark work wants a bone vessel, or a soul gem to bind it.".into());
    }
    let best = defs.iter().any(|d| vessel.best.contains(&d.element));
    let perk = match kind {
        "armour" | "shield" => skills.has_perk(SKILL, "wardwright"),
        "clothing" | "jewellery" => skills.has_perk(SKILL, "charmer"),
        _ => false,
    };
    let power = strength(skills.level(SKILL), best, quality, perk);
    let max_charge = if matches!(kind, "weapon" | "tool" | "wand") {
        room as f32 * CHARGE_PER_ROOM
    } else {
        0.0
    };
    let maker = name_of(world, who);
    let accent = if skills.has_perk(SKILL, "accent_free") {
        String::new()
    } else {
        accent_of(&maker)
    };
    let enchant = Enchant {
        ids: ids.to_vec(),
        power,
        charge: max_charge,
        max_charge,
        maker,
        accent,
        cursed: defs.iter().any(|d| d.power("cursed") > 0.0),
        fed_h: crate::reputation::game_hours(world),
        blows: 0,
    };
    let mut bag = world.get_mut::<Belongings>(who).ok_or("nothing carried")?;
    if dark_without_bone {
        let _ = bag.remove(SOUL_GEM, 1);
    }
    let Some(i) = bag
        .stacks
        .iter()
        .position(|s| s.item == item && s.enchant.is_none())
    else {
        return Err(format!("no plain {} carried", def.name));
    };
    if bag.stacks[i].count > 1 {
        bag.stacks[i].count -= 1;
        let mut one = bag.stacks[i].clone();
        one.count = 1;
        one.worn = None;
        one.enchant = Some(enchant.clone());
        bag.stacks.push(one);
    } else {
        bag.stacks[i].enchant = Some(enchant.clone());
    }
    bag.dirty = true;
    Ok((display_name(&records, &def, &enchant), enchant))
}

/// Gives `who` an enchanted item ready made (the story's, a chest's): `power` 1 unless said.
pub fn give(
    world: &mut World,
    who: Entity,
    item: &str,
    ids: &[String],
    power: f32,
    maker: &str,
    cursed: bool,
) -> Result<String, String> {
    let records = world.resource::<RpgRecords>().clone();
    let def = records.item(item)?.clone();
    for id in ids {
        if !records.enchantments.contains_key(id) {
            return Err(format!("no enchantment called {id}"));
        }
    }
    let kind = item_kind(&def);
    let room = room_of(&records, &def, Quality::Common).max(1);
    let max_charge = if matches!(kind, "weapon" | "tool" | "wand") {
        room as f32 * CHARGE_PER_ROOM
    } else {
        0.0
    };
    let enchant = Enchant {
        ids: ids.to_vec(),
        power,
        charge: max_charge,
        max_charge,
        maker: maker.to_string(),
        accent: accent_of(maker),
        cursed: cursed
            || ids
                .iter()
                .any(|i| records.enchantments[i].power("cursed") > 0.0),
        fed_h: crate::reputation::game_hours(world),
        blows: 0,
    };
    let name = display_name(&records, &def, &enchant);
    let mut bag = world.get_mut::<Belongings>(who).ok_or("nothing carried")?;
    bag.stacks.push(crate::Stack {
        enchant: Some(enchant),
        ..crate::Stack::new(item, 1)
    });
    bag.dirty = true;
    Ok(name)
}

/// The first enchanted stack of `item` `who` carries (unworn first, unless `worn_first`).
fn enchanted_stack(world: &World, who: Entity, item: &str, worn_first: bool) -> Option<usize> {
    let bag = world.get::<Belongings>(who)?;
    let mut found: Vec<usize> = bag
        .stacks
        .iter()
        .enumerate()
        .filter(|(_, s)| s.item == item && s.enchant.is_some())
        .map(|(i, _)| i)
        .collect();
    found.sort_by_key(|i| (bag.stacks[*i].worn.is_some()) != worn_first);
    found.first().copied()
}

fn teach(world: &mut World, who: Entity, xp: f32, on: &str) {
    if world.get::<Skills>(who).is_some() {
        crate::api::teach(world, who, SkillUse::new(who, SKILL, xp).on(on.to_string()));
    }
}

// ---------------------------------------------------------------- scrolls and wands

/// A scroll read or a wand used (`rpg.use_item`): fires its enchantment's bolt at the target
/// named, or the nearest body within [`BOLT_M`]. None if `item` is no enchanted scroll or wand
/// carried.
pub fn use_enchanted(
    world: &mut World,
    who: Entity,
    item: &str,
    args: &Value,
) -> Option<Result<Value, String>> {
    let records = world.resource::<RpgRecords>().clone();
    let def = records.items.get(item)?.clone();
    let kind = item_kind(&def);
    if !matches!(kind, "scroll" | "wand") {
        return None;
    }
    let i = enchanted_stack(world, who, item, true)?;
    let mut e = world.get::<Belongings>(who)?.stacks[i].enchant.clone()?;
    let d = e
        .ids
        .first()
        .and_then(|id| records.enchantments.get(id))?
        .clone();
    let cost = d.size as f32;
    if kind == "wand" && e.charge < cost {
        return Some(Ok(fail(format!(
            "The {} is spent.",
            def.name.to_lowercase()
        ))));
    }
    let target = match args.get("target") {
        Some(t) => match engine_core::registry::resolve_entity(world, t) {
            Ok(t) => t,
            Err(why) => return Some(Err(why)),
        },
        None => {
            let here = at_of(world, who);
            match nearest_body(world, here, BOLT_M, &[who]) {
                Some(t) => t,
                None => return Some(Ok(fail("Nothing near to loose it at."))),
            }
        }
    };
    let p = e.power;
    let b = |k: &str| d.bolt.get(k).copied().unwrap_or(0.0);
    let undead_scale = if undead(world, &records, target) {
        b("undead_scale").max(1.0)
    } else {
        1.0
    };
    hurt(world, target, DamageKind::Fire, b("fire") * p, who);
    hurt(world, target, DamageKind::Cold, b("cold") * p, who);
    hurt(
        world,
        target,
        DamageKind::Magic,
        (b("storm") + b("light") * undead_scale) * p,
        who,
    );
    if b("burn_s") > 0.0 || b("chill") > 0.0 {
        let mut s = world.get::<Struck>(target).cloned().unwrap_or_default();
        s.by = Some(who);
        if b("burn_s") > 0.0 {
            s.burn_s = s.burn_s.max(b("burn_s"));
            s.burn_dps = s.burn_dps.max(d.power("burn_dps").max(2.0) * p);
        }
        if b("chill") > 0.0 {
            s.chill = s.chill.saturating_add(b("chill") as u8);
            s.chill_s = CHILL_FADES_S;
        }
        world.entity_mut(target).insert(s);
    }
    let from = at_of(world, who) + DVec3::Y * 1.4;
    let to = at_of(world, target) + DVec3::Y;
    if b("jump_m") > 0.0
        && let Some(next) = nearest_body(world, to, f64::from(b("jump_m")), &[who, target])
    {
        hurt(
            world,
            next,
            DamageKind::Magic,
            b("storm") * p * b("jump_scale").max(0.1),
            who,
        );
        let there = at_of(world, next) + DVec3::Y;
        moment(world, who, "arc", &d.id, to, Some(there));
    }
    moment(world, who, "bolt", &d.id, from, Some(to));
    let mut bag = world.get_mut::<Belongings>(who)?;
    if kind == "scroll" {
        bag.stacks.remove(i);
        bag.dirty = true;
    } else {
        e.charge = (e.charge - cost).max(0.0);
        bag.stacks[i].enchant = Some(e.clone());
    }
    let what = if kind == "scroll" {
        "scroll_read"
    } else {
        "wand_used"
    };
    story(world, what, who, item, &d.id, 0.0);
    bump(world);
    Some(Ok(json!({
        "ok": true,
        "fired": d.id,
        "target": target.to_bits(),
        "charge": if kind == "wand" { e.charge } else { 0.0 },
    })))
}

// ---------------------------------------------------------------- APIs

fn api_enchanting(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let records = world.resource::<RpgRecords>().clone();
    let skills = world.get::<Skills>(e).cloned().unwrap_or_default();
    let mut known = Vec::new();
    let defs: Vec<EnchantmentDef> = records.enchantments.values().cloned().collect();
    for d in &defs {
        if knows(world, e, d) {
            known.push(json!({
                "id": d.id, "name": d.name, "rank": d.rank, "size": d.size, "on": d.on,
                "items": d.items, "does": d.does, "element": d.element, "colour": d.colour,
                "dark": d.dark,
            }));
        }
    }
    let mut items = Vec::new();
    if let Some(bag) = world.get::<Belongings>(e) {
        for s in &bag.stacks {
            let Some(def) = records.items.get(&s.item) else {
                continue;
            };
            let kind = item_kind(def);
            if kind.is_empty() {
                continue;
            }
            let vessel = records.vessels.get(vessel_of(def));
            items.push(json!({
                "item": s.item,
                "name": s.enchant.as_ref().map_or(def.name.clone(), |en| display_name(&records, def, en)),
                "kind": kind,
                "vessel": vessel.map_or(String::new(), |v| v.name.clone()),
                "room": room_of(&records, def, s.quality),
                "worn": s.worn.is_some(),
                "enchant": s.enchant.as_ref().map(|en| enchant_json(&records, en)),
            }));
        }
    }
    let worn = world.get::<Worn>(e).cloned().unwrap_or_default();
    let at_bench = bench(world, e, &args).is_some();
    let perks: Vec<&str> = [
        "bind",
        "wardwright",
        "charmer",
        "two_spells",
        "accent_free",
        "great_work",
    ]
    .into_iter()
    .filter(|p| skills.has_perk(SKILL, p))
    .collect();
    Ok(json!({
        "skill": skills.level(SKILL),
        "rank": skills.rank(SKILL).max(Rank::Novice).name(),
        "strength": strength(skills.level(SKILL), false, Quality::Common, false),
        "perks": perks,
        "at_bench": at_bench,
        "known": known,
        "items": items,
        "worn": worn.powers,
        "draw": worn.draw,
    }))
}

fn api_enchant(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    if bench(world, e, &args).is_none() {
        return Ok(fail("You need an enchanter's bench."));
    }
    let ids = enchant_ids(&args);
    let (name, en) = match bind(world, e, &item, &ids) {
        Ok(v) => v,
        Err(why) => return Ok(fail(why)),
    };
    let records = world.resource::<RpgRecords>().clone();
    let size: u32 = ids
        .iter()
        .filter_map(|i| records.enchantments.get(i))
        .map(|d| d.size)
        .sum();
    if let Some(mut k) = world.get_mut::<Enchanter>(e) {
        k.made += 1;
    } else {
        world.entity_mut(e).insert(Enchanter {
            made: 1,
            ..Default::default()
        });
    }
    teach(
        world,
        e,
        10.0 + 8.0 * size as f32,
        &format!("enchant:{}", ids.join("+")),
    );
    let at = at_of(world, e) + DVec3::Y;
    moment(world, e, "bound", &ids.join("+"), at, None);
    story(
        world,
        "enchanted",
        e,
        &item,
        &ids.join("+"),
        f64::from(size),
    );
    bump(world);
    let def = records.item(&item)?;
    Ok(json!({
        "ok": true,
        "name": name,
        "item": item,
        "room": room_of(&records, def, Quality::Common),
        "used": size,
        "enchant": enchant_json(&records, &en),
    }))
}

fn api_unmake(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    if bench(world, e, &args).is_none() {
        return Ok(fail("You need an enchanter's bench."));
    }
    let records = world.resource::<RpgRecords>().clone();
    let Some(i) = enchanted_stack(world, e, &item, false) else {
        return Ok(fail("Nothing enchanted like that is carried."));
    };
    let s = world.resource::<RpgRecords>().item(&item)?.name.clone();
    let stack = world.get::<Belongings>(e).ok_or("nothing carried")?.stacks[i].clone();
    let en = stack.enchant.clone().unwrap_or_default();
    if en.cursed && stack.worn.is_some() {
        return Ok(fail("It will not come off to be unmade."));
    }
    if let Some(mut bag) = world.get_mut::<Belongings>(e) {
        if bag.stacks[i].count > 1 {
            bag.stacks[i].count -= 1;
        } else {
            bag.stacks.remove(i);
        }
        bag.dirty = true;
    }
    if world.get::<Enchanter>(e).is_none() {
        world.entity_mut(e).insert(Enchanter::default());
    }
    let mut learned = Vec::new();
    let mut already = Vec::new();
    {
        let mut k = world.get_mut::<Enchanter>(e).expect("just inserted");
        k.unmade += 1;
        for id in &en.ids {
            if k.known.insert(id.clone()) {
                learned.push(id.clone());
            } else {
                already.push(id.clone());
            }
        }
    }
    let size: u32 = en
        .ids
        .iter()
        .filter_map(|i| records.enchantments.get(i))
        .map(|d| d.size)
        .sum();
    teach(
        world,
        e,
        15.0 * size.max(1) as f32,
        &format!("unmake:{item}"),
    );
    let at = at_of(world, e) + DVec3::Y;
    moment(world, e, "unmade", &en.ids.join("+"), at, None);
    story(
        world,
        "unmade",
        e,
        &item,
        &en.ids.join("+"),
        f64::from(size),
    );
    for id in &learned {
        moment(world, e, "learned", id, at, None);
        story(world, "enchantment_learned", e, &item, id, 0.0);
    }
    bump(world);
    Ok(json!({"ok": true, "unmade": s, "learned": learned, "already": already}))
}

fn api_recharge(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let how = args.get("how").and_then(Value::as_str).unwrap_or("bench");
    let Some(i) = enchanted_stack(world, e, &item, true) else {
        return Ok(fail("Nothing enchanted like that is carried."));
    };
    let mut en = world.get::<Belongings>(e).ok_or("nothing carried")?.stacks[i]
        .enchant
        .clone()
        .unwrap_or_default();
    if en.max_charge <= 0.0 {
        return Ok(fail("Worn work draws on you; it holds no charge."));
    }
    let want = en.max_charge - en.charge;
    if want <= 0.0 {
        return Ok(fail("It is full."));
    }
    let given = match how {
        "bench" => {
            if bench(world, e, &args).is_none() {
                return Ok(fail("You need an enchanter's bench."));
            }
            let Some(mut v) = world.get_mut::<Vitals>(e) else {
                return Ok(fail("No mana to pour into it."));
            };
            let pour = (v.mana / MANA_PER_CHARGE).min(want);
            if pour < 1.0 {
                return Ok(fail("Not enough mana to pour into it."));
            }
            v.mana -= pour * MANA_PER_CHARGE;
            pour
        }
        "wardhouse" => {
            let chits = (want * WARDHOUSE_CHITS).ceil() as u64;
            let mut bag = world.get_mut::<Belongings>(e).ok_or("nothing carried")?;
            if let Err(why) = bag.pay(chits) {
                return Ok(fail(why));
            }
            want
        }
        "soul" => {
            let mut bag = world.get_mut::<Belongings>(e).ok_or("nothing carried")?;
            if bag.remove(SOUL_GEM, 1).is_err() {
                return Ok(fail("No soul gem carried."));
            }
            want
        }
        other => {
            return Ok(fail(format!(
                "recharge how: bench, wardhouse or soul, not {other}"
            )));
        }
    };
    en.charge = (en.charge + given).min(en.max_charge);
    let charge = en.charge;
    set_enchant(world, e, i, en.clone());
    let at = at_of(world, e) + DVec3::Y;
    moment(world, e, "recharged", &en.ids.join("+"), at, None);
    story(world, "recharged", e, &item, how, f64::from(given));
    bump(world);
    Ok(json!({"ok": true, "charge": charge, "max_charge": en.max_charge, "given": given}))
}

fn api_read_accent(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let Some(i) = enchanted_stack(world, e, &item, true) else {
        return Ok(fail("Nothing enchanted like that is carried."));
    };
    let en = world.get::<Belongings>(e).ok_or("nothing carried")?.stacks[i]
        .enchant
        .clone()
        .unwrap_or_default();
    let me = name_of(world, e);
    let level = world.get::<Skills>(e).map_or(0, |s| s.level(SKILL));
    let (maker, says) = if en.accent.is_empty() {
        (
            None,
            "No accent at all: whoever made this hid their hand.".to_string(),
        )
    } else if en.maker == me {
        (Some(me.clone()), format!("Your own hand: {}.", en.accent))
    } else if level >= 50 {
        (
            Some(en.maker.clone()),
            format!("{}: {}.", en.maker, en.accent),
        )
    } else if level >= 25 {
        (None, format!("A hand you don't know: {}.", en.accent))
    } else {
        (
            None,
            "Some mark of a maker's hand, but you can't read it.".to_string(),
        )
    };
    Ok(json!({"ok": true, "maker": maker, "accent": en.accent, "says": says}))
}

fn api_lift_curse(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
    let healer = args
        .get("healer")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let Some(i) = enchanted_stack(world, e, &item, true) else {
        return Ok(fail("Nothing enchanted like that is carried."));
    };
    let mut en = world.get::<Belongings>(e).ok_or("nothing carried")?.stacks[i]
        .enchant
        .clone()
        .unwrap_or_default();
    if !en.cursed {
        return Ok(fail("There is no curse on it."));
    }
    if !force {
        if healer.is_empty() {
            return Ok(fail("A healer or a Spillward warden must lift it."));
        }
        let mut bag = world.get_mut::<Belongings>(e).ok_or("nothing carried")?;
        if let Err(why) = bag.pay(LIFT_CURSE_CHITS) {
            return Ok(fail(why));
        }
    }
    en.cursed = false;
    set_enchant(world, e, i, en.clone());
    let at = at_of(world, e) + DVec3::Y;
    moment(world, e, "uncursed", &en.ids.join("+"), at, None);
    story(world, "curse_lifted", e, &item, &healer, 0.0);
    bump(world);
    Ok(json!({"ok": true, "paid": if force { 0 } else { LIFT_CURSE_CHITS }}))
}

fn api_give(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let ids = enchant_ids(&args);
    let power = args.get("power").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let maker = args
        .get("maker")
        .and_then(Value::as_str)
        .unwrap_or("Someone long dead")
        .to_string();
    let cursed = args.get("cursed").and_then(Value::as_bool).unwrap_or(false);
    match give(world, e, &item, &ids, power, &maker, cursed) {
        Ok(name) => {
            bump(world);
            Ok(json!({"ok": true, "name": name}))
        }
        Err(why) => Ok(fail(why)),
    }
}

fn api_learn(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let id = arg_str(&args, "id")?.to_string();
    if !world
        .resource::<RpgRecords>()
        .enchantments
        .contains_key(&id)
    {
        return Ok(fail(format!("no enchantment called {id}")));
    }
    if world.get::<Enchanter>(e).is_none() {
        world.entity_mut(e).insert(Enchanter::default());
    }
    let new = world
        .get_mut::<Enchanter>(e)
        .expect("just inserted")
        .known
        .insert(id.clone());
    if new {
        let at = at_of(world, e) + DVec3::Y;
        moment(world, e, "learned", &id, at, None);
        story(world, "enchantment_learned", e, "", &id, 0.0);
    }
    bump(world);
    Ok(json!({"ok": true, "new": new}))
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<EnchantMoment>();
    app.register_component::<Enchanter>(
        "What a body knows of enchanting: the enchantments learned by unmaking or being taught, \
         and how many things it has made and unmade.",
    )
    .save_component::<Enchanter>();
    app.add_systems(Update, (strike, tend).chain());
    app.register_api(
        "rpg.enchanting",
        "What the player can enchant: {skill, rank, strength, perks, at_bench, known [{id, name, \
         rank, size, on, items, does, element, colour, dark}], items [{item, name, kind, vessel, \
         room, worn, enchant}], worn (the powers worn work gives), draw}.",
        "{}",
        api_enchanting,
    )
    .register_api(
        "rpg.enchant",
        "Binds an enchantment (or two, with the Two spells perk) into one of an item, at an \
         enchanter's bench: {item, enchantment | enchantments, at?}. The vessel must hold it, \
         you must know it and your rank must reach it.",
        r#"{"item": "arming_sword", "enchantment": "ember_edge"}"#,
        api_enchant,
    )
    .register_api(
        "rpg.unmake",
        "Unmakes an enchanted item at a bench, learning what it carried: {item}.",
        r#"{"item": "hatchet"}"#,
        api_unmake,
    )
    .register_api(
        "rpg.recharge",
        "Fills an enchanted weapon's, tool's or wand's charge: {item, how: bench (your mana) | \
         wardhouse (chits) | soul (a soul gem)}.",
        r#"{"item": "arming_sword", "how": "bench"}"#,
        api_recharge,
    )
    .register_api(
        "rpg.read_accent",
        "Reads the maker's accent in an enchanted item: {item} -> {maker?, accent, says}.",
        r#"{"item": "arming_sword"}"#,
        api_read_accent,
    )
    .register_api(
        "rpg.lift_curse",
        "A healer lifts the curse from an item so it can come off: {item, healer} (80 chits), or \
         {item, force: true} (the story's).",
        r#"{"item": "ring", "healer": "Una Vell"}"#,
        api_lift_curse,
    )
    .register_api(
        "rpg.give_enchanted",
        "Gives the player an enchanted item ready made: {item, enchantment | enchantments, \
         power?, maker?, cursed?}.",
        r#"{"item": "hatchet", "enchantment": "frostbite", "maker": "Edda Moor"}"#,
        api_give,
    )
    .register_api(
        "rpg.learn_enchantment",
        "Teaches the player an enchantment (a trainer's, a book's, the story's): {id}.",
        r#"{"id": "glow"}"#,
        api_learn,
    );
}
