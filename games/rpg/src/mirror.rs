//! The rules shown on the screens: the player's belongings as engine_ui's [`Inventory`] (and
//! what the inventory screen does to it back into the rules), the HUD's numbers, toasts for
//! skills, levels and things taken, and a look for things lying in the world.

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::interact::InteractTarget;
use engine_rpg::{
    Belongings, CharacterStats, Progress, RpgEvent, RpgRecords, Slot, Vitals, WorldItem,
};
use engine_ui::data::UiData;
use engine_ui::input::UiEvent;
use engine_ui::items::{EquipSlot, Inventory, ItemCategory, ItemDatabase, ItemStack};
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;
use crate::{Phase, stage};

/// What the inventory screen was last given, to tell its own changes apart.
#[derive(Resource, Debug, Clone, Default)]
pub struct InvMirror {
    /// The inventory as written from the belongings.
    pub written: Option<Inventory>,
    /// A fingerprint of the belongings it was written from (0: write again).
    pub from: u64,
    /// A fingerprint of the item records the database was made from.
    pub records: u64,
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h | 1
}

/// Where the inventory screen's paper doll shows what is worn in a rules slot (every rules slot
/// has one).
pub fn ui_slot(slot: Slot) -> EquipSlot {
    match slot {
        Slot::MainHand => EquipSlot::MainHand,
        Slot::OffHand => EquipSlot::OffHand,
        Slot::Head => EquipSlot::Head,
        Slot::Neck => EquipSlot::Amulet,
        Slot::Body => EquipSlot::Chest,
        Slot::Hands => EquipSlot::Hands,
        Slot::Feet => EquipSlot::Feet,
        Slot::Back => EquipSlot::Back,
        Slot::Ring => EquipSlot::Ring,
        Slot::Arms => EquipSlot::Arms,
        Slot::Legs => EquipSlot::Legs,
        Slot::Clothes => EquipSlot::Clothes,
    }
}

/// The icon for an item.
pub fn icon_for(def: &engine_rpg::ItemDef) -> &'static str {
    let id = def.id.as_str();
    if let Some(icon) = made_icon(id) {
        return icon;
    }
    match def.category.as_str() {
        "weapon" => match def.type_name.as_str() {
            "Axes" => "axe",
            "Bows" => "bow",
            "Daggers" => "dagger",
            "Firearms" if id.contains("pistol") => "pistol",
            "Firearms" => "rifle",
            "Great axes and hammers" if id.contains("axe") => "axe",
            "Great axes and hammers" | "Maces" => "hammer",
            "Spears" => "staff",
            "Torches" => "torch",
            "Two-handed blades" => "greatsword",
            "Unarmed" => "gloves",
            _ => "sword",
        },
        "shield" if id == "buckler" => "shield_small",
        "shield" => "shield",
        "focus" if id == "ring" => "ring",
        "focus" if id == "orb" => "gem_sapphire",
        "focus" => "staff",
        "ammo" if def.type_name == "Arrows" => "item_arrow",
        "ammo" => "item_powder_round",
        "armour" | "clothing" => match def.slots.first() {
            Some(Slot::Head) => "helmet",
            Some(Slot::Hands) | Some(Slot::Arms) => "gloves",
            Some(Slot::Feet) => "boots",
            Some(Slot::Back) => "cloak",
            Some(Slot::Neck) => "amulet",
            Some(Slot::Ring) => "ring",
            _ => "chest_armor",
        },
        "potion" => match def.use_.as_ref() {
            Some(u) if u.mana > 0.0 => "potion_mana",
            Some(u) if u.stamina > 0.0 && u.heal <= 0.0 => "potion_stamina",
            Some(u) if u.heal > 0.0 => "potion_health",
            _ => "elixir",
        },
        "poison" => "elixir",
        "food" => match (id, tag(def)) {
            ("apple" | "lamplight_cap", _) | (_, "fruit" | "root") => "herb",
            ("ale" | "wine" | "spirit", _) => "potion_stamina",
            (_, "fish" | "shellfish") => "fish",
            (_, "mushroom") => "mushroom_glow",
            (_, "meat") => "meat",
            (i, _)
                if ["ration", "jerky", "roast", "stew", "boar", "eel"]
                    .iter()
                    .any(|w| i.contains(w)) =>
            {
                "meat"
            }
            (i, _) if i.contains("fish") || i.contains("crab") => "fish",
            _ => "bread",
        },
        // What alchemy, cooking and the forge take: plants, beast parts and minerals.
        "ingredient" => match (id, tag(def)) {
            (_, "mushroom") => "mushroom_glow",
            (_, "fat") => "meat",
            (_, "flour" | "grain" | "pulse") => "bread",
            (_, "salt") | ("brimstone" | "grave_dust" | "guano" | "silver_filings", _) => {
                "crystal_glow"
            }
            ("mind_shards" | "wisp_light" | "glow_glands", _) => "crystal_glow",
            ("vampire_blood" | "leech_spit" | "venom_sacs" | "eel_oil", _) => "elixir",
            (i, _)
                if [
                    "horn", "antler", "fang", "beak", "shell", "tail", "ears", "whiskers",
                ]
                .iter()
                .any(|w| i.contains(w)) =>
            {
                "meat"
            }
            (i, _) if i.contains("feathers") => "cloak",
            _ => "herb",
        },
        "key" => "key",
        "document" => "scroll",
        "keepsake" => "star",
        "money" => "coins",
        "tool" => match id {
            "coil_of_rope" => "rope",
            "compass_and_maps" => "compass",
            "dark_lantern" | "candle" => "torch",
            i if i.contains("lockpick") || i.contains("pick") => "lockpick",
            i if i.contains("kit") => "medkit",
            _ => "backpack",
        },
        "material" => match (id, tag(def)) {
            (_, "ore") => "ore_iron",
            (_, "hide" | "fur" | "leather" | "cloth") => "cloak",
            (_, "fuel") => "wood_log",
            (_, "metal") => "ore_gold",
            (i, _) => material_icon(i),
        },
        _ => "backpack",
    }
}

/// Traps, locks, parts and tools with a drawn icon of their own (make_items.py).
fn made_icon(id: &str) -> Option<&'static str> {
    Some(match id {
        "spring_trap" => "item_trap",
        "snare" | "fishing_line_and_snares" => "item_snare",
        "cage_trap" => "item_cage",
        "tripwire_bell" | "small_bell" => "item_bell",
        "padlock" | "strongbox_lock" | "combination_lock" => "item_padlock",
        "door_lock" => "item_lock_plate",
        "smoke_mine" | "smoke_jar" => "item_smoke_jar",
        "powder_charge" => "item_powder_keg",
        "black_powder" => "item_powder_horn",
        "noisemaker" => "item_rattle",
        "clockwork_decoy" => "item_windup",
        "grapple" | "tether_bolts" | "raft_hook" => "item_grapple",
        "zipline_trolley" => "item_pulley",
        "springs_and_gears" => "item_gears",
        "wire" => "item_wire",
        "brass_fittings" => "item_fittings_brass",
        "iron_fittings" | "nails" => "item_fittings_iron",
        "iron_ingot" | "bog_iron" => "item_ingot_iron",
        "steel_ingot" => "item_ingot_steel",
        "brass" => "item_ingot_brass",
        "spyglass" => "item_spyglass",
        "dark_lantern" | "signal_lamp" | "lantern" => "item_lantern",
        "pry_bar" => "item_pry_bar",
        "whetstone" => "item_whetstone",
        "repair_kit" | "forgers_kit" | "tilers_kit" | "disguise_kit" | "key_blanks_and_files" => {
            "item_toolkit"
        }
        _ => return None,
    })
}

/// The first tag of an item (`""` when it has none).
fn tag(def: &engine_rpg::ItemDef) -> &str {
    def.tags.first().map_or("", String::as_str)
}

/// Materials without a telling tag, by name.
fn material_icon(id: &str) -> &'static str {
    match id {
        "herbs" | "marsh_fibre" | "lamplight_moss" | "marrowfruit" => "herb",
        "leather" | "fungal_cloth" => "cloak",
        "lamp_oil" | "cloudwater" | "blackwater_lacquer" => "elixir",
        "black_powder" | "embalming_salt" | "soul_gems" | "stormglass" => "crystal_glow",
        "iron_ingot" | "steel_ingot" | "nest_metal" => "ore_iron",
        "gold" | "silver" => "ore_gold",
        "avarren_heartwood" => "wood_log",
        "bone" => "meat",
        i if i.contains("glass") || i.contains("stone") || i.contains("glow") => "gem_emerald",
        _ => "wood_log",
    }
}

fn rarity(r: &str) -> u8 {
    match r.to_ascii_lowercase().as_str() {
        "uncommon" => 1,
        "rare" => 2,
        "very rare" | "epic" => 3,
        "unique" | "legendary" | "storied" => 4,
        _ => 0,
    }
}

fn category(def: &engine_rpg::ItemDef) -> ItemCategory {
    match def.category.as_str() {
        "weapon" | "shield" | "focus" | "ammo" => ItemCategory::Weapon,
        "armour" | "clothing" => ItemCategory::Armor,
        "potion" | "food" | "poison" => ItemCategory::Consumable,
        "key" | "document" | "keepsake" => ItemCategory::Quest,
        "tool" => ItemCategory::Gadget,
        _ => ItemCategory::Material,
    }
}

/// The inventory screen's entry for an item.
pub fn ui_item(def: &engine_rpg::ItemDef) -> engine_ui::items::ItemDef {
    let mut stats = BTreeMap::new();
    let mut stat = |k: &str, v: f32| {
        if v > 0.0 {
            stats.insert(k.to_string(), v);
        }
    };
    stat("damage", def.damage);
    stat("reach", def.reach_m);
    stat("block", def.block);
    stat("spell power", def.spell_power);
    if let Some(a) = &def.armour {
        stat("armour", a.rating);
        stat("poise", a.poise);
    }
    if let Some(u) = &def.use_ {
        stat("heal", u.heal);
        stat("stamina", u.stamina);
        stat("mana", u.mana);
    }
    stat("carry", def.carry_bonus_kg);
    let slot = def.slots.first().map(|s| ui_slot(*s));
    let description = [def.effect.as_str(), def.where_.as_str()]
        .into_iter()
        .find(|s| !s.is_empty())
        .map_or_else(|| def.type_name.clone(), str::to_string);
    engine_ui::items::ItemDef {
        name: def.name.clone(),
        icon: icon_for(def).into(),
        rarity: rarity(&def.rarity),
        category: category(def),
        description,
        value: def.value_chits,
        stack: def.stack.max(1),
        slot: if def.wearable() { slot } else { None },
        stats,
        weight: def.weight_kg,
    }
}

/// The inventory screen's item database, from the item records.
pub fn item_database(records: &RpgRecords) -> ItemDatabase {
    ItemDatabase {
        items: records
            .items
            .values()
            .map(|d| (d.id.clone(), ui_item(d)))
            .collect(),
    }
}

/// The belongings as the inventory screen shows them; things keep the bag places they had in
/// `template`.
pub fn inventory_of(
    records: &RpgRecords,
    db: &ItemDatabase,
    bag: &Belongings,
    carry_limit: f32,
    template: Option<&Inventory>,
) -> Inventory {
    let mut unworn: BTreeMap<String, u32> = BTreeMap::new();
    let mut inv = Inventory::with_capacity(40);
    inv.gold = bag.chits;
    inv.max_weight = carry_limit;
    for s in &bag.stacks {
        match s.worn {
            Some(slot) => {
                inv.equipment
                    .entry(ui_slot(slot))
                    .or_insert_with(|| ItemStack::new(&s.item, s.count));
            }
            None => *unworn.entry(s.item.clone()).or_default() += s.count,
        }
    }
    let stack_of = |id: &str| db.get(id).map_or(1, |d| d.stack.max(1));
    let need = unworn
        .iter()
        .map(|(id, n)| n.div_ceil(stack_of(id)) as usize)
        .sum::<usize>();
    if need > inv.slots.len() {
        inv.slots.resize(need.div_ceil(8) * 8, None);
    }
    // Where they were.
    if let Some(t) = template {
        for (i, s) in t.slots.iter().enumerate() {
            let Some(s) = s else { continue };
            let Some(left) = unworn.get_mut(&s.item) else {
                continue;
            };
            if *left == 0 || i >= inv.slots.len() {
                continue;
            }
            let n = (*left).min(stack_of(&s.item));
            inv.slots[i] = Some(ItemStack::new(&s.item, n));
            *left -= n;
        }
    }
    // The rest, weapons first, then armour, then by name.
    let mut rest: Vec<(String, u32)> = unworn.into_iter().filter(|(_, n)| *n > 0).collect();
    rest.sort_by_key(|(id, _)| {
        let d = records.items.get(id);
        (
            d.map_or(ItemCategory::Material, category),
            d.map_or(id.clone(), |d| d.name.clone()),
        )
    });
    for (id, mut n) in rest {
        while n > 0 {
            let take = n.min(stack_of(&id));
            match inv.slots.iter().position(Option::is_none) {
                Some(i) => inv.slots[i] = Some(ItemStack::new(&id, take)),
                None => inv.slots.push(Some(ItemStack::new(&id, take))),
            }
            n -= take;
        }
    }
    inv
}

fn totals(inv: &Inventory) -> BTreeMap<String, u32> {
    let mut out: BTreeMap<String, u32> = BTreeMap::new();
    for s in inv.slots.iter().flatten().chain(inv.equipment.values()) {
        *out.entry(s.item.clone()).or_default() += s.count;
    }
    out
}

fn rpg(world: &mut World, name: &str, hero: Entity, mut args: serde_json::Value) {
    args["who"] = json!(hero.to_bits());
    if let Err(e) = engine::core::registry::call_api(world, name, args) {
        toast::notify(world, ToastKind::Bad, "ui_info", "", &e, 2.6);
    }
}

/// What the inventory screen changed (worn, used, dropped), done by the rules.
fn apply_screen_changes(
    world: &mut World,
    hero: Entity,
    old: &Inventory,
    new: &Inventory,
    used: &[String],
) {
    for slot in EquipSlot::ALL {
        let (o, n) = (old.equipment.get(&slot), new.equipment.get(&slot));
        if let Some(n) = n
            && o.is_none_or(|o| o.item != n.item)
        {
            rpg(world, "rpg.equip", hero, json!({"item": n.item}));
        }
    }
    for slot in EquipSlot::ALL {
        let o = old.equipment.get(&slot);
        if let Some(o) = o
            && !new.equipment.values().any(|n| n.item == o.item)
        {
            rpg(world, "rpg.unequip", hero, json!({"item": o.item}));
        }
    }
    let (before, after) = (totals(old), totals(new));
    for (item, had) in before {
        let has = after.get(&item).copied().unwrap_or(0);
        if has >= had {
            continue;
        }
        let mut gone = had - has;
        for _ in used.iter().filter(|u| **u == item) {
            if gone == 0 {
                break;
            }
            rpg(world, "rpg.use_item", hero, json!({"item": item}));
            gone -= 1;
        }
        if gone > 0 {
            rpg(
                world,
                "rpg.drop",
                hero,
                json!({"item": item, "count": gone}),
            );
        }
    }
}

/// Keeps the player's [`Inventory`] (what the inventory screen shows) in step with their
/// [`Belongings`], and does what the screen changed (`Update`).
pub fn sync_inventory(world: &mut World, mut seen: Local<MessageCursor<UiEvent>>) {
    let events = engine_ui::input::read_events(world, &mut seen);
    let Some(h) = hero(world) else {
        return;
    };
    let Some(bag) = world.get::<Belongings>(h).cloned() else {
        return;
    };
    let records = world.resource::<RpgRecords>().clone();
    let rec_print = fnv(records
        .items
        .values()
        .map(|d| format!("{}{}{}", d.id, d.name, d.value_chits))
        .collect::<String>()
        .as_bytes());
    if world.resource::<InvMirror>().records != rec_print {
        world.insert_resource(item_database(&records));
        world.resource_mut::<InvMirror>().records = rec_print;
        world.resource_mut::<InvMirror>().from = 0;
    }
    let used: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            UiEvent::Action { action, .. } => {
                action.strip_prefix("inventory.used:").map(String::from)
            }
            _ => None,
        })
        .collect();
    let shown = world.get::<Inventory>(h).cloned();
    let written = world.resource::<InvMirror>().written.clone();
    if let (Some(shown), Some(written)) = (&shown, &written)
        && shown != written
    {
        apply_screen_changes(world, h, written, shown, &used);
        world.resource_mut::<InvMirror>().from = 0;
    }
    let Some(bag) = world.get::<Belongings>(h).cloned().or(Some(bag)) else {
        return;
    };
    let print = fnv(serde_json::to_string(&bag).unwrap_or_default().as_bytes());
    if world.resource::<InvMirror>().from == print && shown.is_some() {
        return;
    }
    let limit = world
        .get::<CharacterStats>(h)
        .map_or(80.0, |s| s.carry_limit_kg);
    let db = world.resource::<ItemDatabase>().clone();
    let template = world.get::<Inventory>(h).cloned();
    let inv = inventory_of(&records, &db, &bag, limit, template.as_ref());
    world.entity_mut(h).insert(inv.clone());
    let mut m = world.resource_mut::<InvMirror>();
    m.written = Some(inv);
    m.from = print;
}

/// "08:30"
pub fn clock_text(hour: f64) -> String {
    let m = (hour * 60.0).floor() as u64;
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}

/// The part of the day an hour is in.
pub fn day_part(hour: f64) -> &'static str {
    match hour {
        h if h < 5.0 => "Night",
        h if h < 8.0 => "Dawn",
        h if h < 12.0 => "Morning",
        h if h < 14.0 => "Midday",
        h if h < 18.0 => "Afternoon",
        h if h < 21.0 => "Evening",
        _ => "Night",
    }
}

/// The HUD's numbers, the prompt, the fighter's health from the rules (`Update`).
pub fn hud_data(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let (Some(v), Some(p)) = (
        world.get::<Vitals>(h).cloned(),
        world.get::<Progress>(h).cloned(),
    ) else {
        return;
    };
    if let Some(mut f) = world.get_mut::<engine_movement::combat::Fighter>(h) {
        f.track_health = false;
        f.max_health = v.max_health;
        f.health = v.health;
    }
    let chits = world.get::<Belongings>(h).map_or(0, |b| b.chits);
    let (carried, limit) = world
        .get::<CharacterStats>(h)
        .map_or((0.0, 0.0), |s| (s.carried_kg, s.carry_limit_kg));
    let clock = world.get_resource::<engine::world::GameClock>().copied();
    let target = world.get_resource::<InteractTarget>().cloned();
    let playtime = world.resource::<crate::saves::Playtime>().secs;
    let phase = *world.resource::<Phase>();
    let site = world
        .get_resource::<stage::Site>()
        .copied()
        .unwrap_or_default();
    let indoors = world
        .get::<GlobalTransform>(h)
        .map(|t| site.local(t.translation()))
        .is_some_and(stage::in_farmhouse);
    let story_place = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .and_then(place_label);
    // The quest the HUD follows: the tracked one, else the first going (main story first).
    let quest = world
        .get_resource::<engine_ui::quests::QuestLog>()
        .and_then(|log| {
            let q = log
                .tracked_quest()
                .or_else(|| log.listed(false).into_iter().next())?;
            let step = q
                .current()
                .and_then(|i| q.objectives.get(i))
                .map(|o| o.text.clone())
                .unwrap_or_default();
            Some((q.title.clone(), step))
        });
    let mut d = world.resource_mut::<UiData>();
    match quest {
        Some((title, step)) => {
            d.set("quest.title", title);
            d.set("quest.step", step);
            d.set("rpg.quest_on", 1.0);
        }
        None => {
            d.set("quest.title", "");
            d.set("quest.step", "");
            d.set("rpg.quest_on", 0.0);
        }
    }
    let name = if p.name.is_empty() {
        "Wren".to_string()
    } else {
        p.name.clone()
    };
    for (k, val) in [
        ("health", v.health),
        ("health_max", v.max_health),
        ("stamina", v.stamina),
        ("stamina_max", v.max_stamina),
        ("mana", v.mana),
        ("mana_max", v.max_mana),
    ] {
        d.set(&format!("rpg.{k}"), f64::from(val.max(0.0)));
        d.set(&format!("player.{k}"), f64::from(val.max(0.0)));
    }
    d.set("rpg.name", name.clone());
    d.set("player.name", name);
    d.set("rpg.level", p.level);
    d.set("player.level", p.level);
    d.set("rpg.xp_frac", p.fraction());
    d.set("rpg.chits", chits);
    d.set("player.gold", chits);
    d.set("rpg.carry", format!("{carried:.0} / {limit:.0} kg"));
    d.set("player.playtime_s", playtime);
    let place = match story_place {
        Some(p) => p,
        None if indoors => format!("Farmhouse, {}", stage::PLACE),
        None if site.valley => "The Valley".to_string(),
        None => stage::PLACE.to_string(),
    };
    d.set("rpg.place", place.clone());
    d.set("location.name", place);
    d.set("location.scene", "valley");
    if let Some(c) = clock {
        let hour = c.hour();
        d.set("rpg.time", clock_text(hour));
        d.set(
            "rpg.day",
            format!("{} · day {}", day_part(hour), c.day() + 1),
        );
    }
    let (verb, show) = match (&target, phase) {
        (Some(t), Phase::Play) if t.target.is_some() && !t.verb.is_empty() => (t.verb.clone(), 1.0),
        _ => (String::new(), 0.0),
    };
    d.set("rpg.prompt", verb);
    d.set("rpg.prompt_on", show);
}

/// Where the player is, from the story's places they are in (its place files name them): the
/// smallest, then the next larger one round it ("The common room, the tavern"). Spots under
/// 2.5 m (a door, the hearth, a well) are left out. `None` when they are in none.
fn place_label(story: &engine_script::quest_world::StoryWorld) -> Option<String> {
    let mut inside: Vec<(f64, String)> = story
        .inside
        .iter()
        .filter_map(|id| story.place(id))
        .filter(|p| p.radius_m() >= 2.5)
        .map(|p| (p.radius_m(), p.title()))
        .collect();
    inside.sort_by(|a, b| a.0.total_cmp(&b.0));
    inside.dedup_by(|a, b| a.1 == b.1);
    let mut it = inside.into_iter().map(|(_, t)| t);
    let first = it.next()?;
    let mut label = capitalize(&first);
    if let Some(around) = it.next() {
        label.push_str(", ");
        label.push_str(&around);
    }
    Some(label)
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn good_or_bad(good: bool) -> ToastKind {
    if good {
        ToastKind::Good
    } else {
        ToastKind::Bad
    }
}

/// Toasts for what the rules say happened to the player (`Update`).
pub fn events(world: &mut World, mut cursor: Local<MessageCursor<RpgEvent>>) {
    let evs: Vec<RpgEvent> = match world.get_resource::<Messages<RpgEvent>>() {
        Some(m) => cursor.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    let records = world.resource::<RpgRecords>().clone();
    for (i, ev) in evs.iter().enumerate().filter(|(_, e)| e.who() == h) {
        // A skill that rose several times at once shows one toast, at its last level.
        if let RpgEvent::SkillRaised { skill, .. } = ev
            && evs[i + 1..].iter().any(|later| {
                matches!(later, RpgEvent::SkillRaised { who, skill: s, .. } if *who == h && s == skill)
            })
        {
            continue;
        }
        let text = ev.text(&records);
        let (kind, icon, title, secs) = match ev {
            RpgEvent::SkillRaised { .. } => (ToastKind::Good, "star", "Skill increased", 3.0),
            RpgEvent::LevelUp { .. } => (ToastKind::Good, "star", "Level up", 4.5),
            RpgEvent::PerkGained { .. } => (ToastKind::Good, "spellbook", "Perk", 4.0),
            RpgEvent::PerkChoice { .. } => (ToastKind::Info, "spellbook", "A choice waits", 4.0),
            RpgEvent::Took { item, .. } => {
                let icon = records.items.get(item).map_or("backpack", icon_for);
                (ToastKind::Info, icon, "", 2.2)
            }
            RpgEvent::Stole { .. } => (ToastKind::Bad, "ui_lock", "Stolen", 3.0),
            RpgEvent::Locked { .. } => (ToastKind::Info, "lockpick", "", 2.4),
            RpgEvent::Unlocked { .. } => (ToastKind::Good, "key", "", 2.4),
            RpgEvent::PickBroke { .. } => (ToastKind::Bad, "lockpick", "", 2.4),
            RpgEvent::Caught { .. } => (ToastKind::Bad, "ui_lock", "Caught", 3.5),
            RpgEvent::Breakthrough { .. } => (ToastKind::Good, "star", "Breakthrough", 5.0),
            RpgEvent::Down { .. } => (ToastKind::Bad, "heart", "", 3.0),
            RpgEvent::Bought { .. } | RpgEvent::Sold { .. } => (ToastKind::Info, "coins", "", 2.4),
            RpgEvent::Trained { .. } => (ToastKind::Good, "spellbook", "Trained", 3.0),
            RpgEvent::Standing { rose, .. } => {
                (good_or_bad(*rose), "marker_npc", "Reputation", 4.5)
            }
            RpgEvent::Regard { rose, .. } => (good_or_bad(*rose), "marker_npc", "", 4.0),
            RpgEvent::Rank { .. } => (ToastKind::Good, "shield", "Rank", 5.0),
            RpgEvent::Fame { kind, rose, .. } if kind == "fame" => {
                (good_or_bad(*rose), "star", "Fame", 4.5)
            }
            RpgEvent::Fame { rose, .. } => (good_or_bad(!*rose), "dagger", "Infamy", 4.5),
            RpgEvent::Refused { .. } => (ToastKind::Bad, "coins", "", 3.5),
            RpgEvent::Crafted { item, .. } => {
                let icon = records.items.get(item).map_or("star", icon_for);
                (ToastKind::Good, icon, "Made", 3.5)
            }
            RpgEvent::Spoiled { .. } => (ToastKind::Bad, "ui_close", "Spoiled", 3.5),
            RpgEvent::Gathered { item, .. } => {
                let icon = records.items.get(item).map_or("herb", icon_for);
                (ToastKind::Info, icon, "", 2.4)
            }
            RpgEvent::Tasted { .. } => (ToastKind::Info, "herb", "Tasted", 3.5),
            RpgEvent::Disguised { item, .. } => {
                let icon = records.items.get(item).map_or("cloak", icon_for);
                (ToastKind::Info, icon, "In disguise", 4.5)
            }
            RpgEvent::Undisguised { item, .. } => {
                let icon = records.items.get(item).map_or("cloak", icon_for);
                (ToastKind::Info, icon, "Out of disguise", 3.0)
            }
            RpgEvent::Joined { .. } => (ToastKind::Good, "gilt_character", "Companion", 4.5),
            RpgEvent::Parted { why, .. } => {
                let kind = if why == "dismissed" {
                    ToastKind::Info
                } else {
                    ToastKind::Bad
                };
                (kind, "gilt_character", "Parted ways", 4.5)
            }
            RpgEvent::Approval { delta, .. } => (good_or_bad(*delta > 0), "heart", "", 4.0),
            RpgEvent::WageDue { .. } => (ToastKind::Bad, "coins", "Wages due", 5.0),
            RpgEvent::Discovered { .. } => (ToastKind::Good, "map_scroll", "Place found", 5.0),
            RpgEvent::Shut { .. } => (ToastKind::Info, "ui_lock", "Shut", 4.0),
            RpgEvent::Haggled { .. } => (ToastKind::Good, "coins", "A bargain", 4.0),
            RpgEvent::HomeBought { .. } => (ToastKind::Good, "scroll", "A place of your own", 5.0),
            RpgEvent::HomeBuilt { done: true, .. } => {
                (ToastKind::Good, "gilt_tick", "The house stands", 5.0)
            }
            RpgEvent::HomeBuilt { .. } => (ToastKind::Good, "hammer", "Building", 4.0),
            RpgEvent::Furnished { .. } => (ToastKind::Good, "ui_check", "Furnished", 3.5),
            RpgEvent::Barred { lifted: true, .. } => {
                (ToastKind::Info, "coins", "Trading again", 3.5)
            }
            RpgEvent::Barred { .. } => (ToastKind::Info, "ui_lock", "Barred", 4.5),
            RpgEvent::Slain { boss: true, .. } => {
                (ToastKind::Good, "gilt_tick", "Boss defeated", 6.0)
            }
            RpgEvent::Slain { first: true, .. } => (ToastKind::Good, "sword", "New foe", 4.0),
            RpgEvent::Need {
                need, worse: true, ..
            } => match need.as_str() {
                "chill" => (ToastKind::Bad, "gilt_spell_frost", "Cold", 4.5),
                "heat" => (ToastKind::Bad, "gilt_sun", "Heat", 4.5),
                "hunger" => (ToastKind::Bad, "bread", "Hunger", 4.5),
                _ => (ToastKind::Bad, "gilt_moon", "Weary", 4.5),
            },
            RpgEvent::Need { need, .. } => match need.as_str() {
                "chill" => (ToastKind::Good, "torch", "", 3.0),
                "hunger" => (ToastKind::Good, "bread", "", 3.0),
                _ => (ToastKind::Good, "gilt_moon", "", 3.0),
            },
            RpgEvent::WentOff { .. } => (ToastKind::Info, "meat", "Gone off", 4.0),
            RpgEvent::Poisoned { .. } => (ToastKind::Bad, "gilt_status_hurt", "Poisoned", 5.0),
            RpgEvent::Graded {
                quality: engine_rpg::Quality::Masterwork,
                ..
            } => (ToastKind::Good, "gilt_tick", "A clean kill", 5.0),
            RpgEvent::Graded { .. } => (ToastKind::Info, "bow", "Skinned", 4.0),
            // A new day: told on a market or rest day or a festival; any other day only the
            // story hears.
            RpgEvent::DayBegins {
                festivals,
                market,
                rest,
                ..
            } => {
                if !festivals.is_empty() {
                    (ToastKind::Good, "gilt_sun", "A feast day", 6.0)
                } else if *market {
                    (ToastKind::Info, "coins", "Market day", 5.0)
                } else if *rest {
                    (ToastKind::Info, "gilt_moon", "Rest day", 5.0)
                } else {
                    continue;
                }
            }
            RpgEvent::Poached { .. } => (ToastKind::Bad, "ui_lock", "Poaching", 6.0),
            RpgEvent::Woken { .. } => (ToastKind::Bad, "gilt_status_hurt", "Woken", 5.0),
            RpgEvent::RestRefused { .. } => (ToastKind::Bad, "ui_lock", "Can't rest", 3.5),
            RpgEvent::Lucky { .. } => (ToastKind::Good, "coins", "Lucky chit", 4.5),
            RpgEvent::Honed { .. } => (ToastKind::Good, "sword", "Honed", 4.0),
            RpgEvent::PassUsed { .. } => (ToastKind::Info, "scroll", "Forged pass", 4.5),
            RpgEvent::LetterOpened { .. } => (ToastKind::Info, "scroll", "The letter", 5.0),
            RpgEvent::DungeonFound { .. } => (ToastKind::Good, "map_scroll", "Dungeon found", 6.0),
            RpgEvent::Cleared { .. } => (ToastKind::Good, "gilt_tick", "Cleared", 6.5),
            RpgEvent::TrapFound { .. } => (ToastKind::Info, "lockpick", "Trap", 3.5),
            RpgEvent::TrapDisarmed { .. } => (ToastKind::Good, "lockpick", "Disarmed", 3.5),
            RpgEvent::TrapSprung { .. } => (ToastKind::Bad, "gilt_status_hurt", "Trap", 4.0),
            // A kind you have killed before: its experience shows on the bar, not a toast.
            RpgEvent::Slain { .. } => continue,
            // The trip's dark says where you are, and toasts it as it clears (`travel`).
            RpgEvent::Travelled { .. } => continue,
            // The going-down screen says these, and toasts them as it clears (`down`).
            RpgEvent::Defeated { .. } | RpgEvent::Woke { .. } | RpgEvent::Robbed { .. } => {
                continue;
            }
            RpgEvent::Used {
                stopped_bleeding: true,
                ..
            } => (ToastKind::Good, "heart", "", 2.4),
            // A book's pages are its own screen; what it taught comes as skill toasts.
            RpgEvent::OpenTrade { .. } | RpgEvent::Used { .. } | RpgEvent::Read { .. } => {
                continue;
            }
        };
        toast::notify(world, kind, icon, title, &text, secs);
    }
}

/// Things lying in the world without a look yet (lamps are dressed by [`crate::lamps`]).
type Unlooked = (Without<MeshRenderer>, Without<crate::lamps::LampBody>);

/// Things lying in the world get a look by what they are (`Update`).
pub fn item_looks(
    mut commands: Commands,
    records: Res<RpgRecords>,
    q: Query<(Entity, &WorldItem), Unlooked>,
) {
    for (e, w) in &q {
        // Lanterns, candles and torches are the fire module's lamps, unlit.
        if let Some(lamp) = crate::lamps::item_lamp(&w.item) {
            commands.entity(e).insert((lamp, crate::lamps::LampBody));
            continue;
        }
        let def = records.items.get(&w.item);
        let (shape, color, rough, metal) = match def.map(|d| (d.category.as_str(), d)) {
            Some(("weapon", d)) | Some(("focus", d)) => {
                let long = d.reach_m.clamp(0.5, 2.2);
                (
                    Shape::RoundedCuboid {
                        size: [0.05, 0.03, long],
                        radius: 0.01,
                        segments: 0,
                    },
                    0x9aa2a8,
                    0.35,
                    0.9,
                )
            }
            Some(("shield", _)) => (
                Shape::Cylinder {
                    radius: 0.32,
                    height: 0.05,
                    segments: 0,
                },
                0x6b4a2f,
                0.8,
                0.0,
            ),
            Some(("potion", _)) | Some(("poison", _)) | Some(("food", _))
                if w.item.contains("ale") || def.is_some_and(|d| d.category != "food") =>
            {
                (
                    Shape::Cylinder {
                        radius: 0.04,
                        height: 0.14,
                        segments: 0,
                    },
                    0x8a2a3a,
                    0.1,
                    0.0,
                )
            }
            Some(("food", _)) if w.item == "apple" => (
                Shape::Sphere {
                    radius: 0.045,
                    segments: 0,
                },
                0xb8322a,
                0.45,
                0.0,
            ),
            Some(("food", _)) => (
                Shape::RoundedCuboid {
                    size: [0.24, 0.1, 0.14],
                    radius: 0.04,
                    segments: 0,
                },
                0xb07a3c,
                0.9,
                0.0,
            ),
            Some(("material", _)) if w.item == "herbs" => (
                Shape::Sphere {
                    radius: 0.09,
                    segments: 0,
                },
                0x4f7a34,
                0.9,
                0.0,
            ),
            // A bound book in leather of its own colour; a letter, a sheet of paper.
            Some(("document", d)) if d.type_name == "Book" => (
                Shape::RoundedCuboid {
                    size: [0.17, 0.045, 0.24],
                    radius: 0.008,
                    segments: 0,
                },
                [0x6a2e22, 0x3e4a2e, 0x2e3a4a, 0x5a4a2a]
                    [w.item.bytes().map(usize::from).sum::<usize>() % 4],
                0.75,
                0.0,
            ),
            Some(("document", _)) => (
                Shape::Cuboid {
                    size: [0.15, 0.004, 0.21],
                },
                0xd8ccb0,
                0.95,
                0.0,
            ),
            Some(("tool", _)) if w.item == "coil_of_rope" => (
                Shape::Torus {
                    radius: 0.16,
                    tube: 0.04,
                    segments: 0,
                },
                0xa98b5c,
                0.95,
                0.0,
            ),
            _ => (
                Shape::RoundedCuboid {
                    size: [0.2, 0.12, 0.16],
                    radius: 0.02,
                    segments: 0,
                },
                0x8a7458,
                0.8,
                0.0,
            ),
        };
        commands.entity(e).insert(MeshRenderer::new(
            shape,
            StandardMaterial::hex(color)
                .with_roughness(rough)
                .with_metallic(metal),
        ));
    }
}

/// The movement module's pilot carries a sword and a sheath; the player shows them only in play
/// with a blade in hand, so a farmhand making their character holds no sword (`Update`).
pub fn weapon_look(world: &mut World) {
    use engine_movement::look::person::BodyPart;
    use engine_movement::look::rig::Bone;
    let Some(h) = hero(world) else { return };
    let playing = *world.resource::<Phase>() == Phase::Play;
    let blade = world.get::<Belongings>(h).is_some_and(|b| {
        let records = world.resource::<RpgRecords>();
        b.stacks.iter().any(|s| {
            s.worn == Some(Slot::MainHand)
                && records
                    .items
                    .get(&s.item)
                    .and_then(|d| d.skill.as_deref())
                    .is_some_and(|k| k.ends_with("blades") || k == "daggers")
        })
    });
    let show = playing && blade;
    let mut q = world.query::<(&BodyPart, &mut engine::render::MeshRenderer)>();
    for (p, mut r) in q.iter_mut(world) {
        if p.owner == h
            && matches!(p.bone, Bone::Sword | Bone::Blade | Bone::Sheath)
            && r.visible != show
        {
            r.visible = show;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_script::quest_world::{PlaceDef, StoryWorld};

    fn place(id: &str, name: &str, radius: f32) -> PlaceDef {
        PlaceDef {
            id: id.into(),
            name: name.into(),
            radius,
            ..Default::default()
        }
    }

    #[test]
    fn the_hud_names_the_room_and_the_house_round_it() {
        let mut story = StoryWorld::default();
        story.places = vec![
            place("village", "the village", 45.0),
            place("tavern", "the tavern", 10.0),
            place("tavern.common", "the common room", 5.0),
            place("tavern.hearth", "the hearth", 1.5),
        ];
        assert_eq!(place_label(&story), None, "in none");
        story.inside = vec!["village".into()];
        assert_eq!(place_label(&story).as_deref(), Some("The village"));
        story.inside = ["village", "tavern", "tavern.common", "tavern.hearth"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            place_label(&story).as_deref(),
            Some("The common room, the tavern"),
            "the hearth is a spot, not a place to name"
        );
    }
}
