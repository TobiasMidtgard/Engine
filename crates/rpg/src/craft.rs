//! Crafting and gathering (wiki crafting/*.md): what is picked, mined and skinned in the
//! world, and what is brewed, forged, tanned and cooked from it at a station, with a quality
//! that comes from the maker's rank, the station and how well the heat was judged.
//!
//! * **Quality** ([`Quality`]): Common, Fine, Masterwork. Worn gear hits and stops 15% and 30%
//!   harder; potions and meals work a quarter and a half again as strongly; prices rise.
//! * **Stations** ([`Station`]): what can be done at a place ("fire", "kitchen", "bench",
//!   "smelter", "anvil", "workbench", "rack") and its [`Tier`]: a field kit or a campfire makes
//!   Common at best, a village's or a city's public bench or forge Fine, a guild's or a master's
//!   Masterwork. A field alchemy kit carried is a bench of the field anywhere.
//! * **Recipes** ([`RecipeDef`], records kind `recipe`, from the wiki's tables): inputs (an item,
//!   alternatives, or a `#tag` such as `#meat`), output, the rank and perk they need, the hours
//!   they take. Alchemy's named potions also say which effects their ingredients share.
//! * **Brewing** ([`brew_of`]): every ingredient carries up to four effects. Two that share an
//!   effect make a potion of it, a third sharing it makes it stronger; effects not shared are
//!   lost, unless one meets the opposite of a shared effect (Heal and Harm, Sleep and Quicken,
//!   Warmth and Cool): then they clash into a wild brew of one effect at random. The result is the named potion whose
//!   ingredients (or else whose shared effects) and base match, else a plain brew of the
//!   strongest effect (`brew_<effect>`).
//! * **The heat** ([`Timing`]): every brew, meal and blade has a window when it is ready. Inside
//!   it the thing is as good as the maker's rank allows ([`rank_cap`]); at its very centre one
//!   quality better, up to what the station allows; too early one worse; too late it spoils and
//!   the inputs are lost.
//! * **Knowing effects** ([`KnownEffects`]): an ingredient's first effect by tasting it
//!   (`rpg.taste`), the second at Apprentice, the third at Adept, the fourth at Expert, and all
//!   of them once it has gone into a brew.
//! * **Gathering** ([`Gatherable`]): a herb patch, an ore vein, a body to skin. Taking from it
//!   yields its items (a few more for an Adept), trains its skill, and it grows back after its
//!   days (or never, for a body).
//!
//! The `rpg.*` calls: `recipes`, `craft`, `brew`, `brew_preview`, `taste`, `known`, `gather`.
//! Story events: `craft` (item.<id>, the count), `gather`, `taste`.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, push_events, who};
use crate::items::{Belongings, ItemDef};
use crate::loot::{Dice, hash};
use crate::skills::{Rank, SkillUse, Skills};
use crate::{RpgEvent, RpgRecords};

// ---------------------------------------------------------------- quality

/// How well a thing was made (wiki crafting/smithing.md "Quality").
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum Quality {
    #[default]
    Common,
    Fine,
    Masterwork,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Common, Quality::Fine, Quality::Masterwork];

    pub fn name(self) -> &'static str {
        match self {
            Quality::Common => "Common",
            Quality::Fine => "Fine",
            Quality::Masterwork => "Masterwork",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|q| q.name().eq_ignore_ascii_case(s.trim()))
    }

    fn index(self) -> i32 {
        self as i32
    }

    fn from_index(i: i32) -> Self {
        Self::ALL[i.clamp(0, 2) as usize]
    }

    /// One step better or worse (`by` steps), within Common..Masterwork.
    pub fn step(self, by: i32) -> Self {
        Self::from_index(self.index() + by)
    }

    pub fn is_common(&self) -> bool {
        *self == Quality::Common
    }

    /// Damage and armour of worn gear: as listed, +15%, +30%.
    pub fn gear(self) -> f32 {
        [1.0, 1.15, 1.3][self as usize]
    }

    /// How strongly a potion or a meal works: ×1, ×1.25, ×1.5.
    pub fn potency(self) -> f32 {
        [1.0, 1.25, 1.5][self as usize]
    }

    /// What it is worth against Common: gear ×2 and ×6 (the wiki), the rest ×1.5 and ×2.5.
    pub fn value(self, gear: bool) -> f32 {
        if gear {
            [1.0, 2.0, 6.0][self as usize]
        } else {
            [1.0, 1.5, 2.5][self as usize]
        }
    }
}

/// Whether an item is gear (weapons, shields, armour), which quality makes stronger in use.
pub fn is_gear(def: &ItemDef) -> bool {
    matches!(
        def.category.as_str(),
        "weapon" | "shield" | "armour" | "ammo"
    )
}

/// What one of `def` at `quality` is worth, in chits.
pub fn value_of(def: &ItemDef, quality: Quality) -> u32 {
    (def.value_chits as f32 * quality.value(is_gear(def))).round() as u32
}

// ---------------------------------------------------------------- stations

/// How good a station is: the best quality made at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// A field kit, a campfire: Common at best.
    Field,
    /// A village or city bench, forge or kitchen: Fine.
    #[default]
    Public,
    /// A guild's or a master's: Masterwork.
    Guild,
}

impl Tier {
    pub fn cap(self) -> Quality {
        match self {
            Tier::Field => Quality::Common,
            Tier::Public => Quality::Fine,
            Tier::Guild => Quality::Masterwork,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Field => "field",
            Tier::Public => "public",
            Tier::Guild => "guild",
        }
    }
}

/// A place to make things: a hearth, a kitchen, an alchemist's bench, a smithy. Registered and
/// saved with the place.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    /// What it is called on the screen ("The smithy's forge").
    pub name: String,
    /// What can be done at it: "fire", "kitchen", "bench", "smelter", "anvil", "grindstone",
    /// "workbench", "rack", "enchanting".
    pub kinds: Vec<String>,
    pub tier: Tier,
}

impl Station {
    pub fn new(name: &str, tier: Tier, kinds: &[&str]) -> Self {
        Self {
            name: name.to_string(),
            kinds: kinds.iter().map(|k| k.to_string()).collect(),
            tier,
        }
    }

    pub fn offers(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == kind)
            // A kitchen has a fire in it.
            || (kind == "fire" && self.offers_exactly("kitchen"))
    }

    fn offers_exactly(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k == kind)
    }

    /// The crafts done here (alchemy, smithing, leatherwork, cooking), in that order.
    pub fn crafts(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.offers("bench") {
            out.push("alchemy");
        }
        if self.offers("smelter") || self.offers("anvil") {
            out.push("smithing");
        }
        if self.offers("workbench") || self.offers("rack") {
            out.push("leatherwork");
        }
        if self.offers("fire") {
            out.push("cooking");
        }
        if self.offers("enchanting") {
            out.push("enchanting");
        }
        if self.offers("tinker") {
            out.push("tinkering");
        }
        out
    }
}

/// The field alchemy kit (wiki items/tools.md): a bench of the field wherever you are.
pub const FIELD_KIT: &str = "field_alchemy_kit";

/// Every kind of station, for an Ascendant of Making.
const MAKING_KINDS: [&str; 10] = [
    "fire",
    "kitchen",
    "bench",
    "smelter",
    "anvil",
    "grindstone",
    "workbench",
    "rack",
    "enchanting",
    "tinker",
];

/// The station a call works at: the one named, else the field kit carried.
pub fn station_for(world: &World, who: Entity, at: Option<Entity>) -> Option<Station> {
    if let Some(s) = at.and_then(|e| world.get::<Station>(e)) {
        return Some(s.clone());
    }
    // An Ascendant of Making makes anywhere (late, or in its Sovereignty: as a guild's).
    if let Some(b) = world
        .get::<crate::ascension::Beyond>(who)
        .filter(|b| b.has("craft_anywhere"))
    {
        let tier = if b.has("making_tier") || b.has("self_mending") {
            Tier::Guild
        } else {
            Tier::Public
        };
        return Some(Station::new("Your own making", tier, &MAKING_KINDS));
    }
    world
        .get::<Belongings>(who)
        .filter(|b| b.count(FIELD_KIT) > 0)
        .map(|_| Station::new("Field alchemy kit", Tier::Field, &["bench"]))
}

// ---------------------------------------------------------------- recipes

/// One input of a recipe: an item, or any of its alternatives; `#tag` takes any item with that
/// tag (`#meat`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Input {
    pub item: String,
    pub or: Vec<String>,
    pub count: u32,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            item: String::new(),
            or: Vec::new(),
            count: 1,
        }
    }
}

impl Input {
    fn options(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.item).chain(self.or.iter())
    }

    /// Whether `id` does for this input.
    pub fn accepts(&self, records: &RpgRecords, id: &str) -> bool {
        self.options().any(|o| match o.strip_prefix('#') {
            Some(tag) => records
                .items
                .get(id)
                .is_some_and(|d| d.tags.iter().any(|t| t == tag)),
            None => o == id,
        })
    }

    /// "Leather strip", "Venison or boar", "any meat".
    pub fn label(&self, records: &RpgRecords) -> String {
        let one = |o: &String| match o.strip_prefix('#') {
            Some(tag) => format!("any {tag}"),
            None => records
                .items
                .get(o)
                .map_or_else(|| o.clone(), |d| d.name.clone()),
        };
        let names: Vec<String> = self.options().map(one).collect();
        let mut s = names.join(" or ");
        if let Some(f) = s.get(0..1) {
            s = f.to_uppercase() + &s[1..];
        }
        s
    }
}

/// A recipe (wiki crafting/*.md tables, made by data/from_wiki.py).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecipeDef {
    pub id: String,
    pub name: String,
    /// alchemy, smithing, leatherwork, cooking.
    pub craft: String,
    /// The station kind it is made at ("bench", "anvil", "fire", ...).
    pub station: String,
    pub inputs: Vec<Input>,
    pub output: String,
    pub count: u32,
    /// Novice .. Master.
    pub rank: String,
    /// A perk it needs as well (Weaponsmith, Armourer, Poisoner), by the skill's perk id.
    pub perk: Option<String>,
    /// Game hours one takes.
    pub hours: f32,
    /// Alchemy: the base it is brewed in (water, wine, spirit, oil, fat, smoke_jar, dust,
    /// cloudwater).
    pub base: String,
    /// Alchemy: the effects its ingredients share (any ingredients sharing them brew it).
    pub effects: Vec<String>,
    /// Followed exactly (alchemy's bench recipes), not by shared effects.
    pub exact: bool,
    /// The wiki's words for what it does.
    pub note: String,
}

impl Default for RecipeDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            craft: String::new(),
            station: String::new(),
            inputs: Vec::new(),
            output: String::new(),
            count: 1,
            rank: "Novice".into(),
            perk: None,
            hours: 1.0,
            base: String::new(),
            effects: Vec::new(),
            exact: false,
            note: String::new(),
        }
    }
}

impl RecipeDef {
    /// The rank it needs.
    pub fn needs(&self) -> Rank {
        rank_named(&self.rank)
    }
}

/// The skill a craft trains and is judged by.
pub fn craft_skill(craft: &str) -> &'static str {
    match craft {
        "alchemy" => "alchemy",
        "cooking" => "cooking",
        "tinkering" => "engineering",
        _ => "smithing",
    }
}

fn rank_named(s: &str) -> Rank {
    match s.trim().to_ascii_lowercase().as_str() {
        "apprentice" => Rank::Apprentice,
        "adept" => Rank::Adept,
        "expert" => Rank::Expert,
        "master" => Rank::Master,
        _ => Rank::Novice,
    }
}

/// A maker's rank in a craft (an untrained hand works as a Novice).
pub fn rank_in(skills: Option<&Skills>, craft: &str) -> Rank {
    let r = skills.map_or(Rank::Novice, |s| s.rank(craft_skill(craft)));
    r.max(Rank::Novice)
}

/// The item a base needs, if any (water and dust are to hand at any bench).
pub fn base_item(base: &str) -> Option<&'static str> {
    match base {
        "wine" => Some("wine"),
        "spirit" => Some("spirit"),
        "oil" => Some("lamp_oil"),
        "fat" => Some("bear_fat"),
        "smoke_jar" => Some("smoke_jar"),
        "cloudwater" => Some("cloudwater"),
        _ => None,
    }
}

/// The bases there are, for the screen: water first.
pub const BASES: [&str; 8] = [
    "water",
    "wine",
    "spirit",
    "oil",
    "fat",
    "smoke_jar",
    "dust",
    "cloudwater",
];

pub fn base_name(base: &str) -> &'static str {
    match base {
        "wine" => "Wine",
        "spirit" => "Spirit",
        "oil" => "Oil",
        "fat" => "Bear fat",
        "smoke_jar" => "Smoke jar",
        "dust" => "Dust",
        "cloudwater" => "Cloudwater",
        _ => "Water",
    }
}

/// What to take from a bag for `times` of `recipe`: the items and counts, cheapest first. Err:
/// "Missing 1 Leather strip".
pub fn choose_inputs(
    records: &RpgRecords,
    bag: &Belongings,
    recipe: &RecipeDef,
    times: u32,
) -> Result<Vec<(String, u32)>, String> {
    let mut taken: BTreeMap<String, u32> = BTreeMap::new();
    for input in &recipe.inputs {
        let mut need = input.count.max(1) * times.max(1);
        // What the bag holds that does, the plainest first.
        let mut have: Vec<(&str, u32, u32)> = Vec::new();
        for s in &bag.stacks {
            if s.worn.is_some() || !input.accepts(records, &s.item) {
                continue;
            }
            let value = records.items.get(&s.item).map_or(0, |d| d.value_chits);
            match have.iter_mut().find(|h| h.0 == s.item) {
                Some(h) => h.1 += s.count,
                None => have.push((&s.item, s.count, value)),
            }
        }
        have.sort_by_key(|h| (h.2, h.0));
        for (id, n, _) in have {
            let already = taken.get(id).copied().unwrap_or(0);
            let free = n.saturating_sub(already);
            let k = free.min(need);
            if k > 0 {
                *taken.entry(id.to_string()).or_default() += k;
                need -= k;
            }
            if need == 0 {
                break;
            }
        }
        if need > 0 {
            return Err(format!("Missing {need} {}", input.label(records)));
        }
    }
    if let Some(item) = base_item(&recipe.base) {
        let have = bag.count(item) - taken.get(item).copied().unwrap_or(0).min(bag.count(item));
        if have < times.max(1) {
            let name = records.items.get(item).map_or(item, |d| d.name.as_str());
            return Err(format!(
                "Missing {} {name} for the base",
                times.max(1) - have
            ));
        }
        *taken.entry(item.to_string()).or_default() += times.max(1);
    }
    Ok(taken.into_iter().collect())
}

// ---------------------------------------------------------------- the heat

/// When the thing came off the heat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Timing {
    /// Before the window: one quality worse.
    Early,
    /// Inside the window: as good as the maker's rank allows.
    Window,
    /// At the window's very centre: one better.
    Centre,
    /// After it: spoiled.
    Late,
}

impl Timing {
    /// Where `t` (0..1 along the heat) falls against `window`.
    pub fn of(t: f32, window: (f32, f32)) -> Self {
        let (lo, hi) = window;
        let mid = (lo + hi) * 0.5;
        let band = (hi - lo) * CENTRE_SHARE * 0.5;
        if t < lo {
            Timing::Early
        } else if t > hi {
            Timing::Late
        } else if (t - mid).abs() <= band {
            Timing::Centre
        } else {
            Timing::Window
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "early" => Some(Timing::Early),
            "window" | "inside" | "good" => Some(Timing::Window),
            "centre" | "center" | "perfect" => Some(Timing::Centre),
            "late" => Some(Timing::Late),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Timing::Early => "early",
            Timing::Window => "window",
            Timing::Centre => "centre",
            Timing::Late => "late",
        }
    }
}

/// The share of the window, about its middle, that counts as its centre.
pub const CENTRE_SHARE: f32 = 0.28;

/// The window on a 0..1 heat for a thing of rank `needs`, made by a maker at `level`: harder
/// things are ready for less long, and skill widens it.
pub fn window(needs: Rank, level: u32) -> (f32, f32) {
    let width = match needs {
        Rank::Untrained | Rank::Novice => 0.22,
        Rank::Apprentice => 0.19,
        Rank::Adept => 0.16,
        Rank::Expert => 0.13,
        _ => 0.11,
    } + 0.06 * (level.min(100) as f32 / 100.0);
    let lo = 0.56;
    (lo, (lo + width).min(0.97))
}

/// The best a maker of `rank` makes in a craft, at a station that allows it (wiki alchemy.md
/// "Strength and quality", smithing.md "Quality"). `rare`: an Expert alchemist with a rare
/// ingredient reaches Masterwork.
pub fn rank_cap(craft: &str, rank: Rank, rare: bool) -> Quality {
    match (craft, rank) {
        (_, Rank::Untrained | Rank::Novice) => Quality::Common,
        (_, Rank::Master | Rank::Ascended(_)) => Quality::Masterwork,
        ("alchemy", Rank::Expert) if rare => Quality::Masterwork,
        ("cooking", Rank::Expert) => Quality::Masterwork,
        _ => Quality::Fine,
    }
}

/// The quality made, or `None` when it spoiled. `masterpiece`: the smith's Masterpiece perk
/// lifts any station to Masterwork.
pub fn quality(
    craft: &str,
    rank: Rank,
    tier: Tier,
    timing: Timing,
    masterpiece: bool,
    rare: bool,
) -> Option<Quality> {
    let station = if masterpiece {
        Quality::Masterwork
    } else {
        tier.cap()
    };
    let skill = rank_cap(craft, rank, rare).min(station);
    match timing {
        Timing::Late => None,
        Timing::Early => Some(skill.step(-1)),
        Timing::Window => Some(skill),
        Timing::Centre => Some(skill.step(1).min(station)),
    }
}

/// What a maker would get inside the window and at its centre, for the screen.
pub fn forecast(
    craft: &str,
    rank: Rank,
    tier: Tier,
    masterpiece: bool,
    rare: bool,
) -> (Quality, Quality) {
    let q = |t| quality(craft, rank, tier, t, masterpiece, rare).unwrap_or_default();
    (q(Timing::Window), q(Timing::Centre))
}

// ---------------------------------------------------------------- brewing

/// Opposite effects: a shared one meeting its opposite in any ingredient makes a wild brew.
pub const CLASHES: [(&str, &str); 3] = [("Heal", "Harm"), ("Sleep", "Quicken"), ("Warmth", "Cool")];

/// What a brew of some ingredients in a base comes to.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Brew {
    /// The effects two or more ingredients share, strongest first, with how many share each.
    pub shared: Vec<(String, u32)>,
    /// A shared effect against its opposite carried by an ingredient: a wild brew.
    pub clashes: Vec<(String, String)>,
    /// The item it makes.
    pub item: String,
    /// The named potion's recipe, when it is one.
    pub recipe: Option<String>,
    /// A wild brew: one effect at random.
    pub wild: bool,
    /// The effect the brew is (a wild brew's random one).
    pub effect: String,
    /// The rank its named potion needs (Novice for a plain brew).
    pub needs: String,
}

/// The plain brew of an effect ("Heal" -> `brew_heal`).
pub fn brew_item(effect: &str) -> String {
    format!(
        "brew_{}",
        effect.to_ascii_lowercase().replace([' ', '-'], "_")
    )
}

/// What brewing `ingredients` (2 or 3 different ones) in `base` makes. `roll` (0..1) picks a
/// wild brew's effect. `rank`: a named potion beyond it comes out as the plain brew of its
/// strongest effect.
pub fn brew_of(
    records: &RpgRecords,
    ingredients: &[String],
    base: &str,
    rank: Rank,
    roll: f32,
) -> Result<Brew, String> {
    if ingredients.len() < 2 || ingredients.len() > 3 {
        return Err("A brew takes two or three ingredients.".into());
    }
    for (i, a) in ingredients.iter().enumerate() {
        if ingredients[..i].contains(a) {
            return Err("Each ingredient goes in once.".into());
        }
    }
    let mut order: Vec<String> = Vec::new();
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for id in ingredients {
        let def = records.item(id)?;
        if def.effects.is_empty() {
            return Err(format!("{} has nothing to give a brew.", def.name));
        }
        for e in &def.effects {
            if !order.contains(e) {
                order.push(e.clone());
            }
            *counts.entry(e.clone()).or_default() += 1;
        }
    }
    let mut shared: Vec<(String, u32)> = order
        .iter()
        .filter_map(|e| {
            let n = counts[e];
            (n >= 2).then(|| (e.clone(), n))
        })
        .collect();
    // Strongest first; among equals, the order the ingredients went in.
    shared.sort_by_key(|(e, n)| (std::cmp::Reverse(*n), order.iter().position(|o| o == e)));
    if shared.is_empty() {
        return Err("They share no effect: nothing would take.".into());
    }
    // A shared effect meets its opposite in any ingredient: the brew clashes instead of
    // losing the opposite (wiki crafting/alchemy.md "How brewing works").
    let shares = |e: &str| shared.iter().any(|(s, _)| s == e);
    let carries = |e: &str| counts.contains_key(e);
    let clashes: Vec<(String, String)> = CLASHES
        .iter()
        .filter(|(a, b)| (shares(a) && carries(b)) || (shares(b) && carries(a)))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let mut brew = Brew {
        shared: shared.clone(),
        clashes: clashes.clone(),
        needs: "Novice".into(),
        ..Default::default()
    };
    if !clashes.is_empty() {
        let pick = ((roll.clamp(0.0, 0.9999)) * order.len() as f32) as usize;
        let effect = order[pick.min(order.len() - 1)].clone();
        brew.item = brew_item(&effect);
        brew.effect = effect;
        brew.wild = true;
        return Ok(brew);
    }
    let mut want: Vec<&String> = ingredients.iter().collect();
    want.sort();
    let effects: Vec<&String> = {
        let mut v: Vec<&String> = shared.iter().map(|(e, _)| e).collect();
        v.sort();
        v
    };
    let alchemy = records
        .recipes
        .values()
        .filter(|r| r.craft == "alchemy" && !r.exact && r.base == base);
    let by_inputs = alchemy.clone().find(|r| {
        let mut ins: Vec<&String> = r.inputs.iter().map(|i| &i.item).collect();
        ins.sort();
        ins == want
    });
    let by_effects = || {
        alchemy.clone().find(|r| {
            let mut fx: Vec<&String> = r.effects.iter().collect();
            fx.sort();
            !fx.is_empty() && fx == effects
        })
    };
    let named = by_inputs.or_else(by_effects);
    brew.effect = shared[0].0.clone();
    match named {
        Some(r) if r.needs() <= rank.max(Rank::Novice) => {
            brew.item = r.output.clone();
            brew.recipe = Some(r.id.clone());
            brew.needs = r.rank.clone();
        }
        _ => brew.item = brew_item(&shared[0].0),
    }
    if !records.items.contains_key(&brew.item) {
        return Err(format!(
            "no item '{}' for a brew of {}",
            brew.item, brew.effect
        ));
    }
    Ok(brew)
}

/// Whether any ingredient is rare (worth a mark or more): an Expert's way to Masterwork.
fn rare(records: &RpgRecords, ingredients: &[String]) -> bool {
    ingredients
        .iter()
        .any(|i| records.items.get(i).is_some_and(|d| d.value_chits >= 10))
}

// ---------------------------------------------------------------- knowing effects

/// What a character has learned of ingredients' effects: how many of each one's effects (in
/// order) they know from tasting it or brewing with it. Registered and saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KnownEffects {
    pub learned: BTreeMap<String, u8>,
}

/// How many of an ingredient's effects a character of `rank` in alchemy knows.
pub fn known_count(known: Option<&KnownEffects>, rank: Rank, item: &str, total: usize) -> usize {
    let by_rank = match rank {
        Rank::Apprentice => 2,
        Rank::Adept => 3,
        Rank::Expert | Rank::Master | Rank::Ascended(_) => 4,
        _ => 0,
    };
    let learned = known
        .and_then(|k| k.learned.get(item))
        .map_or(0, |n| *n as usize);
    learned.max(by_rank).min(total)
}

/// An ingredient's effects as a character knows them: (effect, known).
pub fn effects_known(world: &World, who: Entity, item: &str) -> Vec<(String, bool)> {
    let records = world.resource::<RpgRecords>();
    let Some(def) = records.items.get(item) else {
        return Vec::new();
    };
    let rank = rank_in(world.get::<Skills>(who), "alchemy");
    let n = known_count(
        world.get::<KnownEffects>(who),
        rank,
        item,
        def.effects.len(),
    );
    def.effects
        .iter()
        .enumerate()
        .map(|(i, e)| (e.clone(), i < n))
        .collect()
}

fn learn(world: &mut World, who: Entity, item: &str, count: u8) {
    if world.get::<KnownEffects>(who).is_none() {
        world.entity_mut(who).insert(KnownEffects::default());
    }
    if let Some(mut k) = world.get_mut::<KnownEffects>(who) {
        let n = k.learned.entry(item.to_string()).or_default();
        if *n < count {
            *n = count;
        }
    }
}

/// Effects that hurt to taste: tasting one costs a little health.
const HURTS: [&str; 4] = ["Harm", "Paralyse", "Still heart", "Choke"];

// ---------------------------------------------------------------- gathering

/// What taking from a gatherable gives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Yield {
    pub item: String,
    pub min: u32,
    pub max: u32,
}

impl Default for Yield {
    fn default() -> Self {
        Self {
            item: String::new(),
            min: 1,
            max: 1,
        }
    }
}

/// A herb patch, an ore vein, a body to skin. Registered and saved (with the place's
/// `PersistentId`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gatherable {
    /// "Pick", "Mine", "Skin".
    pub verb: String,
    /// What it is ("woundwort", "the wolf"), for the prompt.
    pub name: String,
    pub yields: Vec<Yield>,
    /// The skill it trains (alchemy for herbs).
    pub skill: Option<String>,
    /// Days until it can be taken from again (0: once only).
    pub regrow_days: f32,
    /// When it was last taken from, game hours.
    pub taken_h: Option<f64>,
    /// How many times it has been taken from (for the rolls).
    pub times: u32,
    /// Whose it is: taking is stealing.
    pub owner: Option<String>,
    /// An item needed to take from it (a knife to skin, a pick to mine).
    pub tool: Option<String>,
    /// A body's pelt grade from how it died ([`crate::hunting::grade`]): its pelts and hides
    /// come out at this quality (none: Common, as anything gathered).
    pub quality: Option<Quality>,
    /// The share of the meat a body still gives (hacked about, less).
    pub keep: f32,
    /// Why the grade ("one clean blow", "hacked about").
    pub why: String,
    /// When the body died, game hours: it rots ([`crate::hunting::rot`]).
    pub died_h: Option<f64>,
}

impl Default for Gatherable {
    fn default() -> Self {
        Self {
            verb: "Pick".into(),
            name: String::new(),
            yields: Vec::new(),
            skill: None,
            regrow_days: 3.0,
            taken_h: None,
            times: 0,
            owner: None,
            tool: None,
            quality: None,
            keep: 1.0,
            why: String::new(),
            died_h: None,
        }
    }
}

impl Gatherable {
    /// A herb patch of `name` giving `min..=max` of `item`, back in `days`.
    pub fn herb(name: &str, item: &str, min: u32, max: u32, days: f32) -> Self {
        Self {
            verb: "Pick".into(),
            name: name.to_string(),
            yields: vec![Yield {
                item: item.to_string(),
                min,
                max,
            }],
            skill: Some("alchemy".into()),
            regrow_days: days,
            ..Default::default()
        }
    }

    /// A seam of ore called `name` giving `min..=max` of `item` to a pick, back in `days`;
    /// mining trains Smithing.
    pub fn vein(name: &str, item: &str, min: u32, max: u32, days: f32) -> Self {
        Self {
            verb: "Mine".into(),
            name: name.to_string(),
            yields: vec![Yield {
                item: item.to_string(),
                min,
                max,
            }],
            skill: Some("smithing".into()),
            regrow_days: days,
            tool: Some("pick".into()),
            ..Default::default()
        }
    }

    /// Whether there is anything to take at `now_h` game hours.
    pub fn ready(&self, now_h: f64) -> bool {
        match self.taken_h {
            None => true,
            Some(_) if self.regrow_days <= 0.0 => false,
            Some(t) => now_h - t >= f64::from(self.regrow_days) * 24.0,
        }
    }

    /// "Pick woundwort".
    pub fn prompt(&self) -> String {
        if self.name.is_empty() {
            self.verb.clone()
        } else {
            format!("{} {}", self.verb, self.name)
        }
    }
}

/// Tools that do for a tool a gatherable asks: any knife skins, any pick mines.
fn has_tool(records: &RpgRecords, bag: &Belongings, tool: &str) -> bool {
    bag.count(tool) > 0
        || bag.stacks.iter().any(|s| {
            records.items.get(&s.item).is_some_and(|d| match tool {
                "knife" => {
                    d.class == engine_world::combat::ItemClass::Dagger || d.id.contains("knife")
                }
                "pick" => d.id.contains("pick") && d.category != "tool",
                _ => false,
            })
        })
}

/// Takes from `target` for `who`: the items given. Err when there is nothing to take.
pub fn gather(
    world: &mut World,
    who: Entity,
    target: Entity,
) -> Result<Vec<(String, u32)>, String> {
    let now = crate::reputation::game_hours(world);
    let mut g = world
        .get::<Gatherable>(target)
        .cloned()
        .ok_or("nothing to gather there")?;
    if !g.ready(now) {
        return Err(if g.regrow_days > 0.0 {
            format!("Nothing left to {}; it grows back.", g.verb.to_lowercase())
        } else {
            "Nothing left to take.".into()
        });
    }
    let records = world.resource::<RpgRecords>().clone();
    let mut bag = world.get::<Belongings>(who).cloned().unwrap_or_default();
    if let Some(tool) = &g.tool
        && !has_tool(&records, &bag, tool)
    {
        return Err(format!("You need a {tool} for that."));
    }
    let level = g
        .skill
        .as_deref()
        .and_then(|s| world.get::<Skills>(who).map(|k| k.level(s)))
        .unwrap_or(0);
    let mut dice = Dice::new(
        hash(&g.prompt())
            ^ u64::from(g.times).wrapping_mul(0x9e37_79b9)
            ^ (now.floor() as u64).wrapping_mul(0x2545_f491),
    );
    // A body: graded by how it died, and by how long it has lain.
    let mut quality = g.quality.unwrap_or(Quality::Common);
    let mut keep = g.keep.clamp(0.0, 1.0);
    let mut why = g.why.clone();
    if let Some(died) = g.died_h {
        match crate::hunting::rot(now - died) {
            None => return Err("It has rotted; nothing worth taking.".into()),
            Some((cap, share)) => {
                if cap < quality {
                    quality = cap;
                    why = "it has begun to rot".into();
                }
                keep *= share;
            }
        }
    }
    let mut got = Vec::new();
    for y in &g.yields {
        let (lo, hi) = (y.min.min(y.max), y.min.max(y.max));
        let mut n = lo + (dice.roll() % u64::from(hi - lo + 1)) as u32;
        // A practised hand wastes less.
        if level >= 50 && hi > 0 {
            n += 1;
        }
        let food = records.item(&y.item).is_ok_and(|d| d.category == "food");
        if food && keep < 1.0 {
            n = (n as f32 * keep).round() as u32;
        }
        if n == 0 {
            continue;
        }
        // Pelts, hides, antlers and fangs carry the grade; meat is meat.
        let q = if food || g.quality.is_none() {
            Quality::Common
        } else {
            quality
        };
        bag.add_quality(&records, &y.item, n, q, g.owner.as_deref())?;
        got.push((y.item.clone(), n));
    }
    world.entity_mut(who).insert(bag);
    g.taken_h = Some(now);
    g.times += 1;
    world.entity_mut(target).insert(g.clone());
    let mut events: Vec<RpgEvent> = got
        .iter()
        .map(|(item, count)| RpgEvent::Gathered {
            who,
            item: item.clone(),
            count: *count,
        })
        .collect();
    if g.quality.is_some() {
        events.push(RpgEvent::Graded {
            who,
            name: g.name.clone(),
            quality,
            why,
        });
    }
    if let Some(owner) = &g.owner {
        events.extend(got.iter().map(|(item, count)| RpgEvent::Stole {
            who,
            item: item.clone(),
            count: *count,
            owner: owner.clone(),
        }));
    }
    push_events(world, events);
    if let Some(skill) = g.skill {
        world.write_message(
            SkillUse::new(who, &skill, 3.0)
                .on(format!("gather:{}", g.name))
                .difficulty(15.0),
        );
    }
    bump(world);
    Ok(got)
}

// ---------------------------------------------------------------- making

/// What a craft made.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Made {
    pub item: String,
    pub name: String,
    pub count: u32,
    /// `None`: it spoiled.
    pub quality: Option<Quality>,
    pub recipe: Option<String>,
    pub wild: bool,
    /// The effects of a brew, strongest first.
    pub effects: Vec<String>,
    pub timing: Timing,
    pub hours: f32,
}

impl Made {
    pub fn json(&self) -> Value {
        json!({
            "ok": true,
            "item": self.item,
            "name": self.name,
            "count": self.count,
            "quality": self.quality.map(Quality::name),
            "spoiled": self.quality.is_none(),
            "recipe": self.recipe,
            "wild": self.wild,
            "effects": self.effects,
            "timing": self.timing.name(),
            "hours": self.hours,
        })
    }
}

struct Plan<'a> {
    craft: &'a str,
    take: Vec<(String, u32)>,
    item: String,
    count: u32,
    quality: Option<Quality>,
    recipe: Option<String>,
    wild: bool,
    effects: Vec<String>,
    timing: Timing,
    hours: f32,
    /// The skill use's difficulty (the recipe's rank on 0..100).
    difficulty: f32,
}

/// Takes the inputs, gives the output (or nothing, spoiled), trains the skill and lets the
/// hours pass.
fn finish(world: &mut World, who: Entity, p: Plan) -> Result<Made, String> {
    let records = world.resource::<RpgRecords>().clone();
    let mut bag = world.get::<Belongings>(who).cloned().unwrap_or_default();
    for (item, n) in &p.take {
        bag.remove(item, *n)?;
    }
    let def = records.item(&p.item)?.clone();
    if let Some(q) = p.quality {
        bag.add_quality(&records, &p.item, p.count, q, None)?;
    }
    world.entity_mut(who).insert(bag);
    let skill = craft_skill(p.craft);
    // Experience by what it is worth, a little for a spoiled one.
    let worth = value_of(&def, p.quality.unwrap_or_default()) as f32 * p.count as f32;
    let xp = (4.0 + worth.sqrt() * 2.0).min(60.0) * if p.quality.is_some() { 1.0 } else { 0.3 };
    world.write_message(
        SkillUse::new(who, skill, xp)
            .on(format!("craft:{}", p.item))
            .difficulty(p.difficulty),
    );
    if p.hours > 0.0 && world.contains_resource::<engine_world::GameClock>() {
        world.write_message(engine_world::WaitRequest {
            hours: f64::from(p.hours),
        });
    }
    let event = match p.quality {
        Some(q) => RpgEvent::Crafted {
            who,
            item: p.item.clone(),
            count: p.count,
            quality: q.name().into(),
            craft: p.craft.into(),
            wild: p.wild,
            // The station kind it was made at, for the sound of the work (a brew without a
            // recipe is the bench's).
            station: p
                .recipe
                .as_ref()
                .and_then(|r| records.recipes.get(r))
                .map_or("bench".to_string(), |r| r.station.clone()),
        },
        None => RpgEvent::Spoiled {
            who,
            item: p.item.clone(),
            craft: p.craft.into(),
        },
    };
    push_events(world, vec![event]);
    bump(world);
    Ok(Made {
        name: def.name.clone(),
        item: p.item,
        count: p.count,
        quality: p.quality,
        recipe: p.recipe,
        wild: p.wild,
        effects: p.effects,
        timing: p.timing,
        hours: p.hours,
    })
}

fn rank_level(r: Rank) -> f32 {
    match r {
        Rank::Untrained | Rank::Novice => 10.0,
        Rank::Apprentice => 30.0,
        Rank::Adept => 55.0,
        Rank::Expert => 80.0,
        _ => 100.0,
    }
}

/// Why `who` can't make `recipe` at `station` (`None`: they can, with what they carry).
pub fn why_not(
    world: &World,
    who: Entity,
    recipe: &RecipeDef,
    station: Option<&Station>,
    times: u32,
) -> Option<String> {
    let records = world.resource::<RpgRecords>();
    let skills = world.get::<Skills>(who);
    let rank = rank_in(skills, &recipe.craft);
    if rank < recipe.needs() {
        return Some(format!(
            "Needs {} {}",
            recipe.rank,
            capital(craft_skill(&recipe.craft))
        ));
    }
    if !crate::tinkering::knows_pattern(world, who, recipe) {
        return Some("Needs its pattern".into());
    }
    if let Some(perk) = &recipe.perk
        && perk_known(records, craft_skill(&recipe.craft), perk)
        && !skills.is_some_and(|s| s.has_perk(craft_skill(&recipe.craft), perk))
    {
        return Some(format!("Needs the {} perk", perk_title(perk)));
    }
    match station {
        None => return Some("Not at a station".into()),
        Some(s) if !s.offers(&recipe.station) => {
            return Some(format!("Made at a {}", station_word(&recipe.station)));
        }
        _ => {}
    }
    let bag = world.get::<Belongings>(who).cloned().unwrap_or_default();
    choose_inputs(records, &bag, recipe, times).err()
}

fn perk_known(records: &RpgRecords, skill: &str, perk: &str) -> bool {
    records.skills.get(skill).is_some_and(|d| {
        let p = &d.perks;
        [&p.apprentice, &p.expert, &p.ascended]
            .into_iter()
            .chain(p.adept.iter())
            .chain(p.master.iter())
            .any(|x| x.id == perk)
    })
}

fn perk_title(perk: &str) -> String {
    capital(&perk.replace('_', " "))
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// "forge", "bench": what to call a station kind in a line.
pub fn station_word(kind: &str) -> &'static str {
    match kind {
        "bench" => "alchemist's bench",
        "smelter" => "smelter",
        "anvil" => "forge",
        "grindstone" => "grindstone",
        "workbench" => "workbench",
        "rack" => "tanning rack",
        "kitchen" => "kitchen",
        "tinker" => "tinker's table",
        _ => "fire",
    }
}

/// Makes `times` of `recipe` for `who` at `station`, judged by `timing`.
pub fn craft(
    world: &mut World,
    who: Entity,
    recipe_id: &str,
    station: Option<Entity>,
    timing: Timing,
    times: u32,
) -> Result<Made, String> {
    let records = world.resource::<RpgRecords>().clone();
    let recipe = records
        .recipes
        .get(recipe_id)
        .ok_or_else(|| format!("no recipe '{recipe_id}'"))?
        .clone();
    let st = station_for(world, who, station);
    if let Some(why) = why_not(world, who, &recipe, st.as_ref(), times) {
        return Err(why);
    }
    let st = st.ok_or("not at a station")?;
    let bag = world.get::<Belongings>(who).cloned().unwrap_or_default();
    let take = choose_inputs(&records, &bag, &recipe, times)?;
    let skills = world.get::<Skills>(who);
    let rank = rank_in(skills, &recipe.craft);
    let masterpiece =
        skills.is_some_and(|s| s.has_perk("smithing", "masterpiece")) && recipe.craft == "smithing";
    let q = quality(&recipe.craft, rank, st.tier, timing, masterpiece, false);
    finish(
        world,
        who,
        Plan {
            craft: &recipe.craft,
            take,
            item: recipe.output.clone(),
            count: recipe.count.max(1) * times.max(1),
            quality: q,
            recipe: Some(recipe.id.clone()),
            wild: false,
            effects: Vec::new(),
            timing,
            hours: recipe.hours * times.max(1) as f32,
            difficulty: rank_level(recipe.needs()),
        },
    )
}

/// Brews `ingredients` in `base` for `who` at `station`, judged by `timing`. `roll` (0..1)
/// picks a wild brew's effect.
pub fn brew(
    world: &mut World,
    who: Entity,
    ingredients: &[String],
    base: &str,
    station: Option<Entity>,
    timing: Timing,
    roll: f32,
) -> Result<Made, String> {
    let records = world.resource::<RpgRecords>().clone();
    let st = station_for(world, who, station).ok_or("Not at an alchemist's bench")?;
    if !st.offers("bench") {
        return Err("Brewing wants an alchemist's bench".into());
    }
    if st.tier == Tier::Field && matches!(base, "smoke_jar" | "oil" | "fat") {
        return Err("A field kit makes simple drinks only".into());
    }
    let rank = rank_in(world.get::<Skills>(who), "alchemy");
    let b = brew_of(&records, ingredients, base, rank, roll)?;
    let bag = world.get::<Belongings>(who).cloned().unwrap_or_default();
    let mut take: Vec<(String, u32)> = Vec::new();
    for i in ingredients {
        if bag.count(i) == 0 {
            let name = records.items.get(i).map_or(i.as_str(), |d| d.name.as_str());
            return Err(format!("Missing 1 {name}"));
        }
        take.push((i.clone(), 1));
    }
    if let Some(item) = base_item(base) {
        if bag.count(item) == 0 {
            let name = records.items.get(item).map_or(item, |d| d.name.as_str());
            return Err(format!("Missing 1 {name} for the base"));
        }
        take.push((item.to_string(), 1));
    }
    let strong = b.shared.first().is_some_and(|(_, n)| *n >= 3);
    let mut q = quality(
        "alchemy",
        rank,
        st.tier,
        timing,
        false,
        rare(&records, ingredients),
    );
    // A third ingredient sharing the effect: stronger, up to what the bench allows.
    if strong && let Some(x) = q {
        q = Some(x.step(1).min(st.tier.cap()));
    }
    // A wild brew is anyone's guess: sometimes better than anything made on purpose.
    if b.wild
        && let Some(x) = q
    {
        q = Some(if roll > 0.75 { x.step(1) } else { x });
    }
    let effects: Vec<String> = if b.wild {
        vec![b.effect.clone()]
    } else {
        b.shared.iter().map(|(e, _)| e.clone()).collect()
    };
    let made = finish(
        world,
        who,
        Plan {
            craft: "alchemy",
            take,
            item: b.item.clone(),
            count: 1,
            quality: q,
            recipe: b.recipe.clone(),
            wild: b.wild,
            effects,
            timing,
            hours: 0.5,
            difficulty: rank_level(rank_named(&b.needs)),
        },
    )?;
    // Every effect of every ingredient in it is known now.
    for i in ingredients {
        learn(world, who, i, 4);
    }
    Ok(made)
}

/// Tastes one of an ingredient: its first effect is known (and a poison hurts a little).
pub fn taste(world: &mut World, who: Entity, item: &str) -> Result<String, String> {
    let records = world.resource::<RpgRecords>().clone();
    let def = records.item(item)?;
    let first = def
        .effects
        .first()
        .cloned()
        .ok_or_else(|| format!("{} tastes of nothing useful", def.name))?;
    let mut bag = world
        .get::<Belongings>(who)
        .cloned()
        .ok_or("carries nothing")?;
    bag.remove(item, 1)?;
    world.entity_mut(who).insert(bag);
    learn(world, who, item, 1);
    if HURTS.contains(&first.as_str())
        && let Some(mut v) = world.get_mut::<crate::stats::Vitals>(who)
    {
        v.health = (v.health - 5.0).max(1.0);
    }
    world.write_message(SkillUse::new(who, "alchemy", 1.5).on(format!("taste:{item}")));
    push_events(
        world,
        vec![RpgEvent::Tasted {
            who,
            item: item.to_string(),
            effect: first.clone(),
        }],
    );
    bump(world);
    Ok(first)
}

// ---------------------------------------------------------------- the API

fn station_arg(world: &mut World, args: &Value) -> Result<Option<Entity>, String> {
    match args.get("station") {
        None | Some(Value::Null) => Ok(None),
        Some(sel) => resolve_entity(world, sel).map(Some),
    }
}

fn timing_arg(args: &Value) -> Result<Timing, String> {
    match args.get("timing") {
        None | Some(Value::Null) => Ok(Timing::Window),
        Some(Value::String(s)) => Timing::from_name(s)
            .ok_or_else(|| format!("timing '{s}': early, window, centre or late")),
        Some(v) => {
            let t = v.as_f64().ok_or("timing: a name or a number 0..1")? as f32;
            let w = args
                .get("window")
                .and_then(|w| serde_json::from_value::<(f32, f32)>(w.clone()).ok())
                .unwrap_or((0.56, 0.78));
            Ok(Timing::of(t, w))
        }
    }
}

fn strings(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn roll_arg(world: &World, args: &Value, ingredients: &[String]) -> f32 {
    args.get("roll")
        .and_then(Value::as_f64)
        .map(|r| r as f32)
        .unwrap_or_else(|| {
            let now = crate::reputation::game_hours(world);
            let mut d = Dice::new(hash(&ingredients.join("+")) ^ (now * 60.0) as u64);
            (d.roll() % 10_000) as f32 / 10_000.0
        })
}

/// A recipe as the screen and scripts see it, for `who` at `station`.
pub fn recipe_json(world: &World, who: Entity, r: &RecipeDef, station: Option<&Station>) -> Value {
    let records = world.resource::<RpgRecords>();
    let bag = world.get::<Belongings>(who).cloned().unwrap_or_default();
    let inputs: Vec<Value> = r
        .inputs
        .iter()
        .map(|i| {
            let have: u32 = bag
                .stacks
                .iter()
                .filter(|s| s.worn.is_none() && i.accepts(records, &s.item))
                .map(|s| s.count)
                .sum();
            json!({"label": i.label(records), "count": i.count.max(1), "have": have})
        })
        .collect();
    let skills = world.get::<Skills>(who);
    let rank = rank_in(skills, &r.craft);
    let (inside, centre) = station.map_or((Quality::Common, Quality::Common), |s| {
        let masterpiece =
            r.craft == "smithing" && skills.is_some_and(|k| k.has_perk("smithing", "masterpiece"));
        forecast(&r.craft, rank, s.tier, masterpiece, false)
    });
    let why = why_not(world, who, r, station, 1);
    let name = records
        .items
        .get(&r.output)
        .map_or(r.name.clone(), |d| d.name.clone());
    json!({
        "id": r.id, "name": name, "craft": r.craft, "station": r.station, "output": r.output,
        "count": r.count, "rank": r.rank, "perk": r.perk, "hours": r.hours, "base": r.base,
        "inputs": inputs, "can": why.is_none(), "why": why, "note": r.note,
        "quality": inside.name(), "best": centre.name(),
        "window": window(r.needs(), skills.map_or(0, |s| s.level(craft_skill(&r.craft)))),
    })
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<engine_world::WaitRequest>()
        .register_component::<Station>(
            "A place to make things: name, kinds (fire, kitchen, bench, smelter, anvil, \
             grindstone, workbench, rack) and tier (field: Common at best, public: Fine, \
             guild: Masterwork).",
        )
        .register_component::<Gatherable>(
            "A herb patch, ore vein or body to skin: verb, name, yields [{item, min, max}], \
             skill, regrow_days (0 once), taken_h, times, owner (taking is stealing), tool.",
        )
        .register_component::<KnownEffects>(
            "Ingredients' effects a character has learned by tasting or brewing: \
             {item: count known}.",
        )
        .save_component::<Station>()
        .save_component::<Gatherable>()
        .save_component::<KnownEffects>();
    app.register_api(
        "rpg.recipes",
        "Recipes for the player (or `who`), at `station` (an entity) if given, of one `craft` \
         (alchemy, smithing, leatherwork, cooking) if given: {id, name, inputs [{label, count, \
         have}], rank, hours, can, why, quality (inside the window), best (at its centre), \
         window [lo, hi]}.",
        r#"{"craft": "smithing", "station": "westend anvil"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let at = station_arg(world, &args)?;
            let st = station_for(world, e, at);
            let craft = args
                .get("craft")
                .and_then(Value::as_str)
                .map(str::to_string);
            let records = world.resource::<RpgRecords>().clone();
            let list: Vec<Value> = records
                .recipes
                .values()
                .filter(|r| craft.as_deref().is_none_or(|c| r.craft == c))
                .filter(|r| st.as_ref().is_none_or(|s| s.offers(&r.station)))
                .map(|r| recipe_json(world, e, r, st.as_ref()))
                .collect();
            Ok(
                json!({"station": st.map(|s| json!({"name": s.name, "tier": s.tier.name(),
                       "kinds": s.kinds})), "recipes": list}),
            )
        },
    )
    .register_api(
        "rpg.craft",
        "Makes a recipe at a station: {recipe, station (entity), timing: early|window|centre|\
         late or a number 0..1 with window [lo, hi], count}. Answers {ok, item, name, count, \
         quality, spoiled, hours} or {ok: false, why}. Takes the inputs, trains the skill, \
         lets the hours pass (story event craft).",
        r#"{"recipe": "dagger", "station": "westend anvil", "timing": "centre"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let recipe = arg_str(&args, "recipe")?.to_string();
            let at = station_arg(world, &args)?;
            let timing = timing_arg(&args)?;
            let times = crate::api::arg_u32(&args, "count", 1).max(1);
            Ok(match craft(world, e, &recipe, at, timing, times) {
                Ok(m) => m.json(),
                Err(why) => crate::api::fail(why),
            })
        },
    )
    .register_api(
        "rpg.brew",
        "Brews two or three ingredients in a base at an alchemist's bench (or with a field kit \
         carried): {ingredients: [ids], base: water|wine|spirit|oil|fat|smoke_jar|dust|\
         cloudwater, station, timing, roll 0..1 for a wild brew}. Answers {ok, item, name, \
         quality, effects, wild, recipe} or {ok: false, why}.",
        r#"{"ingredients": ["woundwort", "healing_moss"], "base": "water", "timing": "centre"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let ingredients = strings(&args, "ingredients");
            let base = args
                .get("base")
                .and_then(Value::as_str)
                .unwrap_or("water")
                .to_string();
            let at = station_arg(world, &args)?;
            let timing = timing_arg(&args)?;
            let roll = roll_arg(world, &args, &ingredients);
            Ok(
                match brew(world, e, &ingredients, &base, at, timing, roll) {
                    Ok(m) => m.json(),
                    Err(why) => crate::api::fail(why),
                },
            )
        },
    )
    .register_api(
        "rpg.brew_preview",
        "What a brew would make, without brewing: {ingredients, base} -> {ok, item, name, \
         shared [[effect, n]] (only those the brewer knows of are named), clashes, wild, \
         quality, best}.",
        r#"{"ingredients": ["woundwort", "healing_moss"], "base": "water"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let ingredients = strings(&args, "ingredients");
            let base = args.get("base").and_then(Value::as_str).unwrap_or("water");
            let rank = rank_in(world.get::<Skills>(e), "alchemy");
            let records = world.resource::<RpgRecords>().clone();
            Ok(match brew_of(&records, &ingredients, base, rank, 0.0) {
                Ok(b) => {
                    let at = station_arg(world, &args)?;
                    let tier = station_for(world, e, at).map_or(Tier::Field, |s| s.tier);
                    let (q, best) =
                        forecast("alchemy", rank, tier, false, rare(&records, &ingredients));
                    let name = records
                        .items
                        .get(&b.item)
                        .map_or(b.item.clone(), |d| d.name.clone());
                    json!({"ok": true, "item": if b.wild { "" } else { b.item.as_str() },
                           "name": if b.wild { "A wild brew" } else { name.as_str() },
                           "shared": b.shared, "clashes": b.clashes, "wild": b.wild,
                           "quality": q.name(), "best": best.name()})
                }
                Err(why) => crate::api::fail(why),
            })
        },
    )
    .register_api(
        "rpg.taste",
        "Tastes one of an ingredient: its first effect is known (`effect`). Poisons hurt a \
         little.",
        r#"{"item": "woundwort"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let item = arg_str(&args, "item")?.to_string();
            Ok(match taste(world, e, &item) {
                Ok(effect) => json!({"ok": true, "effect": effect}),
                Err(why) => crate::api::fail(why),
            })
        },
    )
    .register_api(
        "rpg.known",
        "An ingredient's effects as the player knows them: {item} -> {effects: [[effect, \
         known]]}; without an item, every ingredient learned of.",
        r#"{"item": "woundwort"}"#,
        |world, args| {
            let e = who(world, &args)?;
            if let Some(item) = args.get("item").and_then(Value::as_str) {
                return Ok(json!({"item": item, "effects": effects_known(world, e, item)}));
            }
            let learned = world
                .get::<KnownEffects>(e)
                .map(|k| k.learned.clone())
                .unwrap_or_default();
            Ok(json!({"learned": learned}))
        },
    )
    .register_api(
        "rpg.gather",
        "Picks, mines or skins `target` (an entity with a Gatherable): {ok, got: [[item, \
         count]]} or {ok: false, why} (nothing left, a tool needed).",
        r#"{"target": "woundwort by the gate"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let target = resolve_entity(
                world,
                args.get("target").ok_or("'target' (an entity) is needed")?,
            )?;
            Ok(match gather(world, e, target) {
                Ok(got) => json!({"ok": true, "got": got}),
                Err(why) => crate::api::fail(why),
            })
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_centre_of_the_window_is_one_better_up_to_the_station() {
        use Quality::*;
        let q = |rank, tier, t| quality("alchemy", rank, tier, t, false, false);
        assert_eq!(q(Rank::Novice, Tier::Public, Timing::Window), Some(Common));
        assert_eq!(q(Rank::Novice, Tier::Public, Timing::Centre), Some(Fine));
        assert_eq!(q(Rank::Novice, Tier::Field, Timing::Centre), Some(Common));
        assert_eq!(q(Rank::Adept, Tier::Public, Timing::Centre), Some(Fine));
        assert_eq!(
            q(Rank::Adept, Tier::Guild, Timing::Centre),
            Some(Masterwork)
        );
        assert_eq!(q(Rank::Master, Tier::Guild, Timing::Early), Some(Fine));
        assert_eq!(q(Rank::Master, Tier::Guild, Timing::Late), None);
        assert_eq!(
            quality(
                "smithing",
                Rank::Master,
                Tier::Public,
                Timing::Window,
                true,
                false
            ),
            Some(Masterwork)
        );
    }

    #[test]
    fn timing_falls_early_inside_centre_or_late() {
        let w = (0.5, 0.7);
        assert_eq!(Timing::of(0.4, w), Timing::Early);
        assert_eq!(Timing::of(0.52, w), Timing::Window);
        assert_eq!(Timing::of(0.6, w), Timing::Centre);
        assert_eq!(Timing::of(0.69, w), Timing::Window);
        assert_eq!(Timing::of(0.8, w), Timing::Late);
    }

    #[test]
    fn what_you_know_of_an_ingredient_grows_with_rank_and_tasting() {
        let mut k = KnownEffects::default();
        assert_eq!(known_count(Some(&k), Rank::Novice, "woundwort", 3), 0);
        k.learned.insert("woundwort".into(), 1);
        assert_eq!(known_count(Some(&k), Rank::Novice, "woundwort", 3), 1);
        assert_eq!(known_count(Some(&k), Rank::Adept, "woundwort", 3), 3);
        assert_eq!(known_count(None, Rank::Expert, "x", 2), 2);
    }
}
