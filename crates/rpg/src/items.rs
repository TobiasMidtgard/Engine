//! Items as records, and what a body carries and wears (wiki items/*.md).
//!
//! An item is a record ([`ItemDef`]); what a body has is a list of [`Stack`]s in its
//! [`Belongings`], with money kept apart in chits (10 chits a mark, 10 marks an ascent). A
//! stack that is worn says where ([`Slot`]); an item may take several slots (a two-handed
//! sword both hands, a mail coif head and neck, a whole set every armour slot). Equipping
//! takes off whatever shares a slot. What is worn sets, every frame:
//!
//! * the combat contract: `Loadout` (main and off hand class, two-handed) and `CombatSkills`
//!   (each class's skill / 100, off hand), which animation and the melee rules read;
//! * `Appearance` (when the body has one): the outfit's top and bottom and their colours, the
//!   headgear, and `hide` for regions a worn piece covers;
//! * [`CharacterStats`]: carried weight and limit, armour rating per piece, armour poise, the
//!   costs of the heaviest armour worn (stamina, sprint, sneak, fizzles), melee damage.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_world::combat::ItemClass;

use crate::RpgRecords;
use crate::craft::Quality;

/// Where a worn item sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    MainHand,
    OffHand,
    Head,
    Neck,
    Body,
    Arms,
    Hands,
    Legs,
    Feet,
    /// Clothes under armour.
    Clothes,
    /// Cloaks, harnesses, sacks.
    Back,
    Ring,
}

impl Slot {
    pub const ALL: [Slot; 12] = [
        Slot::MainHand,
        Slot::OffHand,
        Slot::Head,
        Slot::Neck,
        Slot::Body,
        Slot::Arms,
        Slot::Hands,
        Slot::Legs,
        Slot::Feet,
        Slot::Clothes,
        Slot::Back,
        Slot::Ring,
    ];

    /// The seven armour pieces (wiki items/armour.md).
    pub const PIECES: [Slot; 7] = [
        Slot::Head,
        Slot::Neck,
        Slot::Body,
        Slot::Arms,
        Slot::Hands,
        Slot::Legs,
        Slot::Feet,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Slot::MainHand => "main_hand",
            Slot::OffHand => "off_hand",
            Slot::Head => "head",
            Slot::Neck => "neck",
            Slot::Body => "body",
            Slot::Arms => "arms",
            Slot::Hands => "hands",
            Slot::Legs => "legs",
            Slot::Feet => "feet",
            Slot::Clothes => "clothes",
            Slot::Back => "back",
            Slot::Ring => "ring",
        }
    }

    pub fn parse(s: &str) -> Option<Slot> {
        Slot::ALL.into_iter().find(|x| x.name() == s)
    }

    /// The body regions (`Appearance::hide` ids) a piece in this slot covers.
    pub fn regions(self) -> &'static [&'static str] {
        match self {
            Slot::Head => &["head"],
            Slot::Neck => &["neck"],
            Slot::Body => &["torso"],
            Slot::Arms => &["upper_arms", "forearms"],
            Slot::Hands => &["hands"],
            Slot::Legs => &["hips", "thighs"],
            Slot::Feet => &["shins", "feet"],
            _ => &[],
        }
    }
}

/// Armour weight classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum ArmourWeight {
    #[default]
    Clothing,
    Light,
    Medium,
    Heavy,
}

impl ArmourWeight {
    /// Stamina recovery, sprint speed, sneak and spell-fizzle costs of wearing this weight
    /// (wiki items/armour.md, "What it costs you").
    pub fn costs(self) -> ArmourCosts {
        match self {
            ArmourWeight::Clothing => ArmourCosts::default(),
            ArmourWeight::Light => ArmourCosts {
                sneak: -5.0,
                ..Default::default()
            },
            ArmourWeight::Medium => ArmourCosts {
                stamina_regen: -0.15,
                sprint: -0.10,
                sneak: -20.0,
                fizzle: 0.05,
                climb: true,
                no_swim: true,
            },
            ArmourWeight::Heavy => ArmourCosts {
                stamina_regen: -0.30,
                sprint: -0.20,
                sneak: -50.0,
                fizzle: 0.15,
                climb: true,
                no_swim: true,
            },
        }
    }

    /// The skill that wearing it trains.
    pub fn skill(self) -> Option<&'static str> {
        match self {
            ArmourWeight::Clothing => None,
            ArmourWeight::Light => Some("light_armour"),
            ArmourWeight::Medium | ArmourWeight::Heavy => Some("heavy_armour"),
        }
    }
}

/// What wearing armour costs (fractions; sneak in skill points).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ArmourCosts {
    pub stamina_regen: f32,
    pub sprint: f32,
    pub sneak: f32,
    pub fizzle: f32,
    /// Climbing is slower (medium) or impossible (heavy, see `ArmourWeight`).
    pub climb: bool,
    pub no_swim: bool,
}

/// An armour piece's protection.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ArmourDef {
    pub weight: ArmourWeight,
    /// Rating on the piece (or on the body for a whole set).
    pub rating: f32,
    /// A set's rating on the other pieces (0: the same as `rating`).
    pub rating_elsewhere: f32,
    pub poise: f32,
}

/// What worn clothes and armour look like (`Appearance` outfit and headgear ids).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemLook {
    pub top: Option<String>,
    pub top_color: Option<[f32; 3]>,
    pub bottom: Option<String>,
    pub bottom_color: Option<[f32; 3]>,
    pub headgear: Option<String>,
    pub accent: Option<[f32; 3]>,
    pub accent_on: Option<String>,
    /// Regions this piece hides, for pieces another module draws over the body.
    pub hide: Vec<String>,
}

/// What using an item does (food, potions).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemUse {
    /// Health restored over `over_s` (at once when 0).
    pub heal: f32,
    pub over_s: f32,
    pub stamina: f32,
    pub mana: f32,
    /// Closes every bleeding wound (a bandage): the body's
    /// [`BodyInjuries`](engine_world::combat::BodyInjuries) stop bleeding.
    pub stops_bleeding: bool,
}

/// What a book teaches the first time a character reads it (a skill book, as in Daggerfall
/// and Skyrim): `levels` points of `skill`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Teaches {
    pub skill: String,
    pub levels: u32,
}

/// An item record (wiki items/*.md, made by data/from_wiki.py).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    /// weapon, shield, focus, ammo, armour, clothing, potion, poison, tool, material, food,
    /// money, keepsake, document, key, misc.
    pub category: String,
    /// The wiki's kind of item (One-handed blades, Light, Potion...).
    #[serde(rename = "type")]
    pub type_name: String,
    /// What a hand holding it holds (weapons, shields, foci, torches).
    pub class: ItemClass,
    /// The skill it trains and is judged by.
    pub skill: Option<String>,
    pub slots: Vec<Slot>,
    pub two_handed: bool,
    pub damage: f32,
    pub damage_kinds: Vec<engine_world::DamageKind>,
    pub fire_damage: f32,
    pub poise_damage: f32,
    /// Stamina a swing costs.
    pub stamina: f32,
    pub swing_s: f32,
    pub reach_m: f32,
    pub range_m: f32,
    pub draw_s: f32,
    pub reload_s: f32,
    pub thrown: bool,
    /// Shields: share of a blocked blow stopped, 0..1, and poise kept.
    pub block: f32,
    pub stability: f32,
    /// Foci: spell power and fizzle chance added.
    pub spell_power: f32,
    pub fizzle: f32,
    pub armour: Option<ArmourDef>,
    /// Resistances worn: "fire", "frost", "storm" → fraction taken off.
    pub resist: BTreeMap<String, f32>,
    pub sneak: f32,
    pub carry_bonus_kg: f32,
    pub weight_kg: f32,
    pub value_chits: u32,
    /// Common, Fine, Masterwork, Exotic, Storied.
    pub rarity: String,
    /// Most of a kind one stack holds.
    pub stack: u32,
    pub for_sale: bool,
    pub unique: bool,
    /// Quest items can't be dropped or sold.
    pub quest: bool,
    #[serde(rename = "use")]
    pub use_: Option<ItemUse>,
    /// A book: what reading it teaches, once (`rpg.read`).
    pub teaches: Option<Teaches>,
    pub look: Option<ItemLook>,
    /// What makes it special, where it comes from (the wiki's words).
    pub effect: String,
    #[serde(rename = "where")]
    pub where_: String,
    /// An alchemy ingredient's effects, the one you taste first (wiki crafting/alchemy.md).
    pub effects: Vec<String>,
    /// What a recipe may take it as (`#meat`, `#root`, `#salt`...).
    pub tags: Vec<String>,
    /// Clothes that pass the wearer off as someone else (wiki play/stealth.md, Disguises).
    pub disguise: Option<DisguiseDef>,
    /// How warm it is worn (0: from where it is worn and what it is made of,
    /// [`crate::survival::warmth_of`]).
    pub warmth: f32,
}

/// What a piece of clothing passes its wearer off as, and how well on its own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DisguiseDef {
    /// Who it passes you as, in NPC AI's words: `watch`, `guard`, `seal`, `priest`, `servant`,
    /// `hood` (no one in particular, only not you).
    pub what: String,
    /// How good it is on its own, 0 to 1: a whole uniform about half, a hood under a third.
    pub base: f32,
}

impl Default for ItemDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            category: "misc".into(),
            type_name: String::new(),
            class: ItemClass::None,
            skill: None,
            slots: Vec::new(),
            two_handed: false,
            damage: 0.0,
            damage_kinds: Vec::new(),
            fire_damage: 0.0,
            poise_damage: 0.0,
            stamina: 0.0,
            swing_s: 0.0,
            reach_m: 0.0,
            range_m: 0.0,
            draw_s: 0.0,
            reload_s: 0.0,
            thrown: false,
            block: 0.0,
            stability: 0.0,
            spell_power: 0.0,
            fizzle: 0.0,
            armour: None,
            resist: BTreeMap::new(),
            sneak: 0.0,
            carry_bonus_kg: 0.0,
            weight_kg: 0.0,
            value_chits: 0,
            rarity: "Common".into(),
            stack: 1,
            for_sale: true,
            unique: false,
            quest: false,
            use_: None,
            teaches: None,
            look: None,
            effect: String::new(),
            where_: String::new(),
            effects: Vec::new(),
            tags: Vec::new(),
            disguise: None,
            warmth: 0.0,
        }
    }
}

impl ItemDef {
    /// The slots it takes when worn (a two-handed item both hands).
    pub fn taken_slots(&self) -> Vec<Slot> {
        let mut s = self.slots.clone();
        if self.two_handed && s.contains(&Slot::MainHand) && !s.contains(&Slot::OffHand) {
            s.push(Slot::OffHand);
        }
        s
    }

    pub fn wearable(&self) -> bool {
        !self.slots.is_empty()
    }
}

/// Some of one item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stack {
    pub item: String,
    pub count: u32,
    /// 1 new .. 0 broken.
    pub condition: f32,
    /// Where it is worn (its first slot), if it is.
    pub worn: Option<Slot>,
    /// Whose it was, if it was taken without asking.
    pub stolen_from: Option<String>,
    /// How well it was made (Common unless someone made it better).
    #[serde(skip_serializing_if = "Quality::is_common")]
    pub quality: Quality,
    /// What is bound into it (`crate::enchanting`); an enchanted thing never stacks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enchant: Option<crate::enchanting::Enchant>,
}

impl Default for Stack {
    fn default() -> Self {
        Self {
            item: String::new(),
            count: 1,
            condition: 1.0,
            worn: None,
            stolen_from: None,
            quality: Quality::Common,
            enchant: None,
        }
    }
}

impl Stack {
    pub fn new(item: &str, count: u32) -> Self {
        Self {
            item: item.to_string(),
            count,
            ..Default::default()
        }
    }
}

/// What a body carries and wears, and its money. Registered and saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Belongings {
    pub stacks: Vec<Stack>,
    /// Money, in chits.
    pub chits: u64,
    /// Changed since equipment was last applied (set by every change here).
    #[serde(skip)]
    pub dirty: bool,
}

impl Belongings {
    pub fn count(&self, item: &str) -> u32 {
        self.stacks
            .iter()
            .filter(|s| s.item == item)
            .map(|s| s.count)
            .sum()
    }

    /// Adds `count` of `item` (money goes to the purse). Stolen goods stack apart.
    pub fn add(
        &mut self,
        records: &RpgRecords,
        item: &str,
        count: u32,
        stolen_from: Option<&str>,
    ) -> Result<(), String> {
        self.add_quality(records, item, count, Quality::Common, stolen_from)
    }

    /// How many of `item` at `quality` are carried.
    pub fn count_quality(&self, item: &str, quality: Quality) -> u32 {
        self.stacks
            .iter()
            .filter(|s| s.item == item && s.quality == quality)
            .map(|s| s.count)
            .sum()
    }

    /// [`Belongings::add`] of things made at `quality`: they stack only with their like.
    pub fn add_quality(
        &mut self,
        records: &RpgRecords,
        item: &str,
        count: u32,
        quality: Quality,
        stolen_from: Option<&str>,
    ) -> Result<(), String> {
        let def = records.item(item)?;
        if def.category == "money" {
            self.chits += u64::from(count) * u64::from(def.value_chits.max(1));
            self.dirty = true;
            return Ok(());
        }
        let mut left = count;
        let cap = def.stack.max(1);
        for s in self.stacks.iter_mut() {
            if left == 0 {
                break;
            }
            if s.item == item
                && s.worn.is_none()
                && s.enchant.is_none()
                && s.stolen_from.as_deref() == stolen_from
                && s.quality == quality
                && s.condition >= 1.0
                && s.count < cap
            {
                let n = left.min(cap - s.count);
                s.count += n;
                left -= n;
            }
        }
        while left > 0 {
            let n = left.min(cap);
            self.stacks.push(Stack {
                stolen_from: stolen_from.map(str::to_string),
                quality,
                ..Stack::new(item, n)
            });
            left -= n;
        }
        self.dirty = true;
        Ok(())
    }

    /// Takes away every stolen stack (worn ones too), or only those stolen from `owner`, and
    /// returns them: what a guard takes back.
    pub fn confiscate(&mut self, owner: Option<&str>) -> Vec<Stack> {
        let taken = |s: &Stack| {
            s.stolen_from
                .as_deref()
                .is_some_and(|from| owner.is_none_or(|o| o == from))
        };
        let (out, keep): (Vec<Stack>, Vec<Stack>) = self.stacks.drain(..).partition(taken);
        self.stacks = keep;
        if !out.is_empty() {
            self.dirty = true;
        }
        out
    }

    /// Takes one unworn `item` of the best quality carried away: its quality, `None` if none.
    /// Takes one of `item` from the stack that would go off first (food is eaten oldest
    /// first): its quality and freshness (`condition`).
    pub fn take_oldest(&mut self, item: &str) -> Option<(Quality, f32)> {
        let i = self
            .stacks
            .iter()
            .enumerate()
            .filter(|(_, s)| s.item == item && s.worn.is_none() && s.count > 0)
            .min_by(|(_, a), (_, b)| a.condition.total_cmp(&b.condition))
            .map(|(i, _)| i)?;
        let got = (self.stacks[i].quality, self.stacks[i].condition);
        self.stacks[i].count -= 1;
        if self.stacks[i].count == 0 {
            self.stacks.remove(i);
        }
        self.dirty = true;
        Some(got)
    }

    pub fn take_best(&mut self, item: &str) -> Option<Quality> {
        let i = self
            .stacks
            .iter()
            .enumerate()
            .filter(|(_, s)| s.item == item && s.worn.is_none() && s.count > 0)
            .max_by_key(|(i, s)| (s.quality, *i))
            .map(|(i, _)| i)?;
        let q = self.stacks[i].quality;
        self.stacks[i].count -= 1;
        if self.stacks[i].count == 0 {
            self.stacks.remove(i);
        }
        self.dirty = true;
        Some(q)
    }

    /// Takes `count` of `item` away, unworn stacks first. Fails (taking nothing) if there are
    /// fewer.
    pub fn remove(&mut self, item: &str, count: u32) -> Result<(), String> {
        let have = self.count(item);
        if have < count {
            return Err(format!("only {have} of '{item}' carried, not {count}"));
        }
        let mut left = count;
        // Unworn first, then worn; plain before enchanted; within each, last first.
        for (worn, enchanted) in [(false, false), (false, true), (true, false), (true, true)] {
            for i in (0..self.stacks.len()).rev() {
                if left == 0 {
                    break;
                }
                let s = &mut self.stacks[i];
                if s.item != item || s.worn.is_some() != worn || s.enchant.is_some() != enchanted {
                    continue;
                }
                let n = left.min(s.count);
                s.count -= n;
                left -= n;
                if s.count == 0 {
                    self.stacks.remove(i);
                }
            }
        }
        self.dirty = true;
        Ok(())
    }

    /// Pays `chits` from the purse.
    pub fn pay(&mut self, chits: u64) -> Result<(), String> {
        if self.chits < chits {
            return Err(format!(
                "costs {}, only {} carried",
                money_text(chits),
                money_text(self.chits)
            ));
        }
        self.chits -= chits;
        self.dirty = true;
        Ok(())
    }

    /// The stack worn in `slot` (taking it through a multi-slot item too).
    pub fn worn_in(&self, records: &RpgRecords, slot: Slot) -> Option<(usize, &Stack)> {
        self.stacks.iter().enumerate().find(|(_, s)| {
            s.worn.is_some()
                && records
                    .items
                    .get(&s.item)
                    .is_some_and(|d| d.taken_slots().contains(&slot))
        })
    }

    /// Worn stacks and their records.
    pub fn worn<'a>(
        &'a self,
        records: &'a RpgRecords,
    ) -> impl Iterator<Item = (&'a Stack, &'a ItemDef)> {
        self.stacks
            .iter()
            .filter(|s| s.worn.is_some())
            .filter_map(|s| records.items.get(&s.item).map(|d| (s, d)))
    }

    /// Wears one of `item` (from an unworn stack), taking off whatever shares its slots.
    /// Returns the items taken off.
    pub fn equip(&mut self, records: &RpgRecords, item: &str) -> Result<Vec<String>, String> {
        let def = records.item(item)?;
        if !def.wearable() {
            return Err(format!("{} can't be worn or held", def.name));
        }
        let unworn = |s: &Stack| s.item == item && s.worn.is_none();
        // Broken gear comes off and stays off until it is mended (crate::wounds).
        let wears = def.armour.is_some() || def.damage > 0.0;
        let usable = |s: &Stack| unworn(s) && (!wears || s.condition > 0.0);
        let Some(i) = self
            .stacks
            .iter()
            .position(|s| usable(s) && s.enchant.is_some())
            .or_else(|| self.stacks.iter().position(usable))
        else {
            return if self.stacks.iter().any(unworn) {
                Err(format!("{} is broken: have it mended", def.name))
            } else if self.stacks.iter().any(|s| s.item == item) {
                Err(format!("{} is already worn", def.name))
            } else {
                Err(format!("no {} carried", def.name))
            };
        };
        let taken = def.taken_slots();
        let clashes = |j: usize, s: &Stack| {
            j != i
                && s.worn.is_some()
                && records
                    .items
                    .get(&s.item)
                    .is_some_and(|d| d.taken_slots().iter().any(|t| taken.contains(t)))
        };
        if let Some(s) = self
            .stacks
            .iter()
            .enumerate()
            .find(|(j, s)| clashes(*j, s) && s.enchant.as_ref().is_some_and(|e| e.cursed))
            .map(|(_, s)| s)
        {
            let name = records.items.get(&s.item).map_or("It", |d| d.name.as_str());
            return Err(format!("{name} will not come off: it is cursed."));
        }
        let mut off = Vec::new();
        for j in 0..self.stacks.len() {
            if j == i || self.stacks[j].worn.is_none() {
                continue;
            }
            let other = self.stacks[j].item.clone();
            let clash = records
                .items
                .get(&other)
                .is_some_and(|d| d.taken_slots().iter().any(|s| taken.contains(s)));
            if clash {
                self.stacks[j].worn = None;
                off.push(other);
            }
        }
        // Thrown weapons and ammunition are worn as a whole stack; anything else one at a time.
        let whole = def.thrown || def.category == "ammo";
        if !whole && self.stacks[i].count > 1 {
            self.stacks[i].count -= 1;
            let mut one = self.stacks[i].clone();
            one.count = 1;
            one.worn = def.slots.first().copied();
            self.stacks.push(one);
        } else {
            self.stacks[i].worn = def.slots.first().copied();
        }
        self.merge_unworn(records);
        self.dirty = true;
        Ok(off)
    }

    /// Takes `item` off (or whatever is in `slot`).
    pub fn unequip(
        &mut self,
        records: &RpgRecords,
        item: Option<&str>,
        slot: Option<Slot>,
    ) -> Result<String, String> {
        let i = match (item, slot) {
            (Some(item), _) => self
                .stacks
                .iter()
                .position(|s| s.item == item && s.worn.is_some()),
            (None, Some(slot)) => self.worn_in(records, slot).map(|(i, _)| i),
            (None, None) => return Err("say which item or slot".into()),
        };
        let Some(i) = i else {
            return Err("nothing like that is worn".into());
        };
        if self.stacks[i].enchant.as_ref().is_some_and(|e| e.cursed) {
            let name = records
                .items
                .get(&self.stacks[i].item)
                .map_or("It", |d| d.name.as_str());
            return Err(format!("{name} will not come off: it is cursed."));
        }
        self.stacks[i].worn = None;
        let id = self.stacks[i].item.clone();
        self.merge_unworn(records);
        self.dirty = true;
        Ok(id)
    }

    /// Joins unworn stacks of the same item, condition and owner.
    fn merge_unworn(&mut self, records: &RpgRecords) {
        let mut out: Vec<Stack> = Vec::with_capacity(self.stacks.len());
        for s in self.stacks.drain(..) {
            let cap = records.items.get(&s.item).map_or(1, |d| d.stack.max(1));
            if s.worn.is_none()
                && let Some(t) = out.iter_mut().find(|t| {
                    t.worn.is_none()
                        && t.item == s.item
                        && t.enchant.is_none()
                        && s.enchant.is_none()
                        && t.quality == s.quality
                        && t.stolen_from == s.stolen_from
                        && (t.condition - s.condition).abs() < 1e-4
                        && t.count + s.count <= cap
                })
            {
                t.count += s.count;
                continue;
            }
            out.push(s);
        }
        self.stacks = out;
    }

    /// Everything carried, kg.
    pub fn weight(&self, records: &RpgRecords) -> f32 {
        self.stacks
            .iter()
            .map(|s| records.items.get(&s.item).map_or(0.0, |d| d.weight_kg) * s.count as f32)
            .sum()
    }

    /// The item in the main hand, if any.
    pub fn main_hand<'a>(&'a self, records: &'a RpgRecords) -> Option<&'a ItemDef> {
        self.worn_in(records, Slot::MainHand)
            .and_then(|(_, s)| records.items.get(&s.item))
    }

    /// The item in the off hand (not a two-handed main), if any.
    pub fn off_hand<'a>(&'a self, records: &'a RpgRecords) -> Option<&'a ItemDef> {
        self.worn_in(records, Slot::OffHand)
            .and_then(|(_, s)| records.items.get(&s.item))
            .filter(|d| d.slots.contains(&Slot::OffHand))
    }
}

/// "3 marks 4 chits", "1 ascent", "0 chits".
pub fn money_text(chits: u64) -> String {
    let (a, m, c) = (chits / 100, (chits / 10) % 10, chits % 10);
    let mut parts = Vec::new();
    if a > 0 {
        parts.push(format!("{a} ascent{}", if a == 1 { "" } else { "s" }));
    }
    if m > 0 {
        parts.push(format!("{m} mark{}", if m == 1 { "" } else { "s" }));
    }
    if c > 0 || parts.is_empty() {
        parts.push(format!("{c} chit{}", if c == 1 { "" } else { "s" }));
    }
    parts.join(" ")
}

/// Numbers that follow from a body's attributes, skills and what it wears, written every
/// frame for the HUD, the game and other modules (they never write it). Registered.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterStats {
    pub carried_kg: f32,
    pub carry_limit_kg: f32,
    /// Carrying more than the limit: walk only.
    pub overloaded: bool,
    /// Armour rating per piece (head, neck, body, arms, hands, legs, feet).
    pub armour: [f32; 7],
    /// The heaviest armour worn, and what it costs (Heavy armour skill takes a quarter off at
    /// Adept, half at Expert).
    pub armour_weight: ArmourWeight,
    pub costs: ArmourCosts,
    pub armour_poise: f32,
    /// Fire, frost and storm taken off by what is worn, 0..1.
    pub resist_fire: f32,
    pub resist_frost: f32,
    pub resist_storm: f32,
    /// Sneak points from worn gear (moss cloaks, night-silk).
    pub sneak_bonus: f32,
    /// Main-hand damage per hit: the weapon's (or fists'), by skill rank and Strength.
    pub melee_damage: f32,
    /// The main hand's skill and its rank's damage factor.
    pub weapon_skill: String,
    pub damage_mult: f32,
    pub swing_speed: f32,
    /// Spell power and fizzle chance added by foci and armour.
    pub spell_power: f32,
    pub fizzle: f32,
    pub followers: u32,
    pub safe_fall_m: f32,
}

/// Fists (wiki items/weapons.md): 4 Crush.
pub const FIST_DAMAGE: f32 = 4.0;

/// Which skill trains with a hand item of this class, when its record names none.
pub fn class_skill(class: ItemClass) -> &'static str {
    match class {
        ItemClass::None => "unarmed",
        ItemClass::OneHandedBlade => "one_handed_blades",
        ItemClass::Axe => "axes",
        ItemClass::Mace | ItemClass::Torch => "maces",
        ItemClass::Dagger => "daggers",
        ItemClass::Spear => "spears",
        ItemClass::TwoHandedBlade => "two_handed_blades",
        ItemClass::TwoHandedAxe => "great_axes_and_hammers",
        ItemClass::Shield => "shields",
        ItemClass::SpellFocus => "evocation",
        ItemClass::Bow => "bows",
        ItemClass::Firearm => "firearms",
    }
}

/// Every hand class, for writing `CombatSkills`.
pub const CLASSES: [ItemClass; 13] = [
    ItemClass::None,
    ItemClass::OneHandedBlade,
    ItemClass::Axe,
    ItemClass::Mace,
    ItemClass::Dagger,
    ItemClass::Spear,
    ItemClass::TwoHandedBlade,
    ItemClass::TwoHandedAxe,
    ItemClass::Shield,
    ItemClass::SpellFocus,
    ItemClass::Torch,
    ItemClass::Bow,
    ItemClass::Firearm,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_reads_like_the_wiki() {
        assert_eq!(money_text(0), "0 chits");
        assert_eq!(money_text(60), "6 marks");
        assert_eq!(money_text(134), "1 ascent 3 marks 4 chits");
    }

    #[test]
    fn equipping_takes_off_what_shares_a_slot() {
        let r = RpgRecords::base();
        let mut b = Belongings::default();
        b.add(&r, "arming_sword", 1, None).unwrap();
        b.add(&r, "round_shield", 1, None).unwrap();
        b.add(&r, "greatsword", 1, None).unwrap();
        b.add(&r, "chit", 25, None).unwrap();
        assert_eq!(b.chits, 25);
        b.equip(&r, "arming_sword").unwrap();
        b.equip(&r, "round_shield").unwrap();
        assert_eq!(b.main_hand(&r).unwrap().id, "arming_sword");
        assert_eq!(b.off_hand(&r).unwrap().id, "round_shield");
        let off = b.equip(&r, "greatsword").unwrap();
        assert_eq!(off.len(), 2, "{off:?}");
        assert_eq!(b.main_hand(&r).unwrap().id, "greatsword");
        assert!(b.off_hand(&r).is_none());
        // A mail coif covers head and neck.
        b.add(&r, "leather_cap", 1, None).unwrap();
        b.add(&r, "collar", 1, None).unwrap();
        b.add(&r, "mail_coif", 1, None).unwrap();
        b.equip(&r, "leather_cap").unwrap();
        b.equip(&r, "collar").unwrap();
        let off = b.equip(&r, "mail_coif").unwrap();
        assert_eq!(off, ["leather_cap", "collar"]);
    }

    #[test]
    fn stacks_fill_and_split() {
        let r = RpgRecords::base();
        let mut b = Belongings::default();
        b.add(&r, "apple", 30, None).unwrap();
        b.add(&r, "apple", 30, None).unwrap();
        assert_eq!(b.count("apple"), 60);
        assert_eq!(b.stacks.len(), 2, "apples stack 50 high");
        b.add(&r, "apple", 2, Some("Miller Ost")).unwrap();
        assert_eq!(b.stacks.len(), 3, "stolen apples stack apart");
        b.remove("apple", 55).unwrap();
        assert_eq!(b.count("apple"), 7);
        assert!(b.remove("apple", 8).is_err());
        assert!((b.weight(&r) - 7.0 * 0.15).abs() < 1e-4);
    }
}
