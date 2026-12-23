//! Saves, on the engine's save games (`engine::save`, E2): what the rules keep is registered
//! by `engine_rpg` (progress, skills, attributes, vitals, belongings; things lying in the
//! world, containers, merchants), the game adds the face, the journal and the play time, and
//! marks what is kept: the player and everything in the yard that can be taken or emptied, by
//! [`PersistentId`]. The engine writes one file per save (quick and auto saves rotate through
//! three slots each) and puts it all back on a load, taken things gone and dropped ones there.
//!
//! The game turns the files into the save menu's cards (engine_ui's [`SaveSlots`]): the engine's
//! header (slot, kind, day and hour) plus a card of its own per slot in `cards.json` (who, which
//! level, where, how long played). Quicksave F5, quickload F9, an autosave when a new game
//! begins and every five minutes of play.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::save::{SaveConfig, list_saves};
use engine::world::{
    GameClock, GameLoaded, LoadRequest, PersistentId, SaveAppExt, SaveFinished, SaveKind,
    SaveRequest, Saved,
};
use engine_rpg::{Belongings, ItemContainer, Merchant, WorldItem};
use engine_ui::quests::QuestLog;
use engine_ui::saves::{SaveSlot, SaveSlots};
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};

use crate::flow::{self, hero};
use crate::{GameArgs, Phase, stage};

/// The game's name in its saves (a showcase save won't load here).
pub const GAME: &str = "rpg";
/// The game's save version; raise it with a migration step when what is saved changes shape.
pub const VERSION: u32 = 1;
/// Seconds of play between autosaves.
pub const AUTOSAVE_EVERY_S: f64 = 300.0;
/// Height of the player's body center over their feet (the movement module's capsule).
const CENTER_OVER_FEET: f64 = 0.95;

/// The player's id in every save.
pub fn hero_id() -> PersistentId {
    stage::stage_id("hero")
}

/// Play time (saved), and when to autosave.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playtime {
    pub secs: f64,
    /// Seconds until a one-off autosave (0: none due).
    #[serde(skip)]
    pub autosave_in: f64,
    #[serde(skip)]
    pub since_autosave: f64,
}

/// What the save menu shows for a save beyond the engine's header.
#[derive(Resource, Debug, Clone, Default)]
pub struct PendingCards(pub Vec<SaveSlot>);

/// A load was asked for; the game finishes it when the engine says it is back.
#[derive(Resource, Debug, Clone, Default)]
pub struct Loading(pub Option<String>);

/// Something lying in the world.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyingItem {
    pub id: Option<u64>,
    pub name: String,
    pub at: Transform,
    pub item: WorldItem,
}

/// The world's changeable state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldState {
    pub items: Vec<LyingItem>,
    /// By persistent id (as a string, for JSON).
    pub containers: BTreeMap<String, ItemContainer>,
    pub merchants: BTreeMap<String, Merchant>,
}

/// The world as the yard was built, for a new game after quitting to the title.
#[derive(Resource, Debug, Clone, Default)]
pub struct InitialWorld(pub WorldState, pub Option<GameClock>);

/// The world's changeable state now.
pub fn world_state(world: &mut World) -> WorldState {
    let mut out = WorldState::default();
    let mut q = world.query::<(&WorldItem, &Transform, Option<&PersistentId>, Option<&Name>)>();
    for (w, t, id, name) in q.iter(world) {
        out.items.push(LyingItem {
            id: id.map(|p| p.0),
            name: name.map_or_else(|| w.item.clone(), |n| n.as_str().to_string()),
            at: *t,
            item: w.clone(),
        });
    }
    out.items
        .sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let mut q = world.query::<(&ItemContainer, &PersistentId)>();
    for (c, id) in q.iter(world) {
        out.containers.insert(id.0.to_string(), c.clone());
    }
    let mut q = world.query::<(&Merchant, &PersistentId)>();
    for (m, id) in q.iter(world) {
        out.merchants.insert(id.0.to_string(), m.clone());
    }
    out
}

/// Puts the world's changeable state back.
pub fn apply_world_state(world: &mut World, s: &WorldState) {
    let lying: Vec<Entity> = world
        .query_filtered::<Entity, With<WorldItem>>()
        .iter(world)
        .collect();
    for e in lying {
        world.despawn(e);
    }
    for it in &s.items {
        let mut e = world.spawn((Name::new(it.name.clone()), it.at, it.item.clone()));
        if let Some(id) = it.id {
            e.insert((PersistentId(id), Saved));
        }
    }
    let mut q = world.query::<(Entity, &PersistentId, Has<ItemContainer>, Has<Merchant>)>();
    let found: Vec<(Entity, u64, bool, bool)> =
        q.iter(world).map(|(e, id, c, m)| (e, id.0, c, m)).collect();
    for (e, id, c, m) in found {
        let key = id.to_string();
        if c && let Some(saved) = s.containers.get(&key) {
            world.entity_mut(e).insert(saved.clone());
        }
        if m && let Some(saved) = s.merchants.get(&key) {
            world.entity_mut(e).insert(saved.clone());
        }
    }
}

/// Remembers the yard as built (Startup, after it is built).
pub fn remember_initial(world: &mut World) {
    let s = world_state(world);
    let clock = world.get_resource::<GameClock>().copied();
    world.insert_resource(InitialWorld(s, clock));
}

/// The yard as it was built, and the morning (a new game after quitting to the title).
pub fn reset_world(world: &mut World) {
    let Some(InitialWorld(s, clock)) = world.get_resource::<InitialWorld>().cloned() else {
        return;
    };
    apply_world_state(world, &s);
    if let Some(c) = clock {
        world.insert_resource(c);
    }
    world.insert_resource(QuestLog::default());
    *world.resource_mut::<Playtime>() = Playtime::default();
}

fn dir(world: &World) -> PathBuf {
    let app = world
        .get_resource::<EngineConfig>()
        .map_or_else(|| "RPG".to_string(), |c| c.app_name.clone());
    world
        .get_resource::<SaveConfig>()
        .cloned()
        .unwrap_or_default()
        .folder(&app)
}

fn cards_path(world: &World) -> PathBuf {
    dir(world).join("cards.json")
}

fn read_cards(world: &World) -> BTreeMap<String, SaveSlot> {
    std::fs::read_to_string(cards_path(world))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn ui_kind(k: SaveKind) -> engine_ui::saves::SaveKind {
    match k {
        SaveKind::Manual => engine_ui::saves::SaveKind::Manual,
        SaveKind::Quick => engine_ui::saves::SaveKind::Quick,
        SaveKind::Auto => engine_ui::saves::SaveKind::Auto,
    }
}

/// The saves on disk as the menu's cards, newest first.
pub fn slots(world: &World) -> SaveSlots {
    let cards = read_cards(world);
    let mut out = SaveSlots::default();
    for s in list_saves(&dir(world)) {
        if s.meta["game"].as_str() != Some(GAME) {
            continue;
        }
        let mut slot = cards.get(&s.slot).cloned().unwrap_or_default();
        slot.id = s.slot.clone();
        slot.kind = ui_kind(s.kind());
        if let (Some(d), Some(h)) = (s.meta["day"].as_u64(), s.meta["hour"].as_f64()) {
            slot.saved_at = format!("Day {}, {}", d + 1, crate::mirror::clock_text(h));
        }
        if slot.location.is_empty() {
            slot.location = stage::PLACE.into();
        }
        slot.seed = (s.saved_unix() * 0.37).fract() as f32 * 10.0;
        out.slots.push(slot);
    }
    out
}

fn refresh_slots(world: &mut World) {
    let s = slots(world);
    world.insert_resource(s);
}

/// The engine's save settings for the game, what the game keeps, the slots on disk.
pub fn register(app: &mut App) {
    let custom = app.world.resource::<GameArgs>().saves.clone();
    app.insert_resource(SaveConfig {
        dir: custom,
        game: GAME.into(),
        version: VERSION,
        ..Default::default()
    })
    .save_component::<engine_character::Appearance>()
    // Doors the player or a villager opened or shut.
    .save_component::<engine::world::interior::Portal>()
    // The story's dead stay dead.
    .save_component::<crate::people::Fallen>()
    // The beam in the mill wheel's spokes.
    .save_component::<crate::mill::WheelBeam>()
    .save_resource::<QuestLog>()
    .save_resource::<Playtime>()
    .init_resource::<PendingCards>()
    .init_resource::<Moments>()
    .init_resource::<Loading>();
    let s = slots(&app.world);
    app.world.insert_resource(s);
}

fn kind_of(id: &str) -> SaveKind {
    match id {
        "autosave" | "auto" => SaveKind::Auto,
        "quicksave" | "quick" => SaveKind::Quick,
        _ => SaveKind::Manual,
    }
}

/// Saves the game: `quicksave`, `autosave` or a slot name. Written at the end of the frame.
pub fn write(world: &mut World, id: &str) -> Result<(), String> {
    let h = hero(world).ok_or("nothing to save yet: no character")?;
    if world.get::<Belongings>(h).is_none() {
        return Err("nothing to save yet: the character isn't made".into());
    }
    let kind = kind_of(id);
    // You can save anywhere outside a fight (wiki play/difficulty.md, "Saving"); an autosave
    // waits for the fight to end (`tick`). One life keeps one save, made by the game.
    if engine_rpg::defeat::in_fight(world, h) {
        let down = world
            .get::<engine_rpg::Defeats>(h)
            .is_some_and(|d| d.down.is_some());
        let why = if down {
            "You can't save now"
        } else {
            "You can't save during a fight"
        };
        if kind != SaveKind::Auto {
            toast::notify(world, ToastKind::Warn, "sword", why, "", 2.4);
        }
        return Err(why.into());
    }
    // Not from a hiding place: a load would stand the hero up inside it.
    if crate::hide::hiding(world) {
        let why = "You can't save while hiding";
        if kind != SaveKind::Auto {
            toast::notify(world, ToastKind::Warn, "ui_info", why, "", 2.4);
        }
        return Err(why.into());
    }
    if kind != SaveKind::Auto && one_life(world) {
        let why = "One life: the game keeps your save";
        toast::notify(world, ToastKind::Warn, "heart", why, "", 2.4);
        return Err(why.into());
    }
    // The story's copy of the rules (skill_*, level, has_*, ...) is refreshed only while time
    // runs; a save made in a menu after a level up would keep the old one.
    if world.contains_resource::<engine_script::story::StoryFacts>() {
        engine_script::quest_world::pull_rpg_facts(world);
    }
    let mut card = engine_ui::saves::current_slot(world, id);
    card.kind = ui_kind(kind);
    if card.chapter.is_empty() {
        card.chapter = "The Valley".into();
    }
    if card.objective.is_empty() {
        card.objective = "Look around the farm".into();
    }
    // A picture of the moment for the card (engine_ui hides the UI for it).
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let picture = dir(world).join("pictures").join(format!(
        "{}-{stamp}.jpg",
        if id.is_empty() { "save" } else { id }
    ));
    card.picture = picture.to_string_lossy().into_owned();
    engine_ui::saves::snap(world, picture);
    world.resource_mut::<PendingCards>().0.push(card);
    world.write_message(SaveRequest {
        kind,
        slot: if kind == SaveKind::Manual {
            id.into()
        } else {
            String::new()
        },
    });
    world.resource_mut::<Playtime>().since_autosave = 0.0;
    Ok(())
}

/// Loads `quicksave` (the newest quick), `autosave`, `latest` or a slot. From the title or the
/// creation screen the player's body is made first, so the save finds it.
pub fn load(world: &mut World, id: &str) -> Result<(), String> {
    let slot = match id {
        "quicksave" => "quick",
        "autosave" => "auto",
        s => s,
    };
    if !exists(world, slot) {
        return Err(format!("there is no save \"{id}\""));
    }
    engine_ui::screens::hide_all(world, &[], true);
    // Off the horse and out of hiding first: the load puts the player where the save has
    // them.
    crate::riding::off_at_once(world);
    crate::hide::out_at_once(world);
    if hero(world).is_none() {
        let feet = world.resource::<stage::Site>().at(stage::SPAWN);
        flow::spawn_hero(world, feet)?;
    }
    // What happened since the last frame belongs to the play being thrown away: the story
    // must not hear it after the load (an item given a moment before a quickload would count
    // as taken in the loaded game).
    if let Some(mut e) = world.get_resource_mut::<engine_rpg::RpgEvents>() {
        e.0.clear();
    }
    if let Some(mut m) = world.get_resource_mut::<Messages<engine::world::StoryEvent>>() {
        m.clear();
    }
    if let Some(mut m) = world.get_resource_mut::<Messages<engine::world::Died>>() {
        m.clear();
    }
    world.resource_mut::<Loading>().0 = Some(slot.into());
    world.write_message(LoadRequest { slot: slot.into() });
    Ok(())
}

/// The newest save of this game, if any.
pub fn newest(world: &World) -> Option<String> {
    list_saves(&dir(world))
        .into_iter()
        .find(|s| s.meta["game"].as_str() == Some(GAME))
        .map(|s| s.slot)
}

/// Whether a load of `slot` ("quick", "auto", "latest" or a name) finds a save.
pub fn exists(world: &World, slot: &str) -> bool {
    let saves: Vec<_> = list_saves(&dir(world))
        .into_iter()
        .filter(|s| s.meta["game"].as_str() == Some(GAME))
        .collect();
    match slot {
        "quick" | "quicksave" => saves.iter().any(|s| s.kind() == SaveKind::Quick),
        "auto" | "autosave" => saves.iter().any(|s| s.kind() == SaveKind::Auto),
        "latest" | "" => !saves.is_empty(),
        other => saves.iter().any(|s| s.slot == other),
    }
}

pub fn delete_file(world: &mut World, id: &str) {
    if id
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        let _ = std::fs::remove_file(dir(world).join(format!("{id}.sav")));
        let mut cards = read_cards(world);
        if cards.remove(id).is_some()
            && let Ok(t) = serde_json::to_string_pretty(&cards)
        {
            let _ = std::fs::write(cards_path(world), t);
        }
    }
    refresh_slots(world);
}

/// After a load: the player's body where it was saved, its look and inventory again, play on.
fn finish_load(world: &mut World) {
    let Some(h) = hero(world) else {
        tracing::warn!("load: no player in the save");
        flow::show_title(world);
        return;
    };
    let t = world.get::<Transform>(h).copied().unwrap_or_default();
    let feet = t.translation - DVec3::Y * CENTER_OVER_FEET;
    if let Err(e) = flow::spawn_hero(world, feet) {
        tracing::warn!("load: {e}");
    }
    world
        .entity_mut(h)
        .insert(engine_movement::player::PlayerControlled::default());
    flow::face(world, h, t.rotation * Vec3::NEG_Z);
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.dirty = true;
    }
    // The inventory screen is written again from the loaded belongings.
    world.entity_mut(h).remove::<engine_ui::items::Inventory>();
    *world.resource_mut::<crate::mirror::InvMirror>() = Default::default();
    let cams: Vec<Entity> = world
        .query_filtered::<Entity, With<flow::CreateCamera>>()
        .iter(world)
        .collect();
    for c in cams {
        world.despawn(c);
    }
    {
        let mut p = world.resource_mut::<Playtime>();
        p.autosave_in = 0.0;
        p.since_autosave = 0.0;
    }
    world.resource_mut::<Moments>().0 = None;
    flow::start_play(world);
}

/// Whether a card waiting for a save is the one for the file `slot` (a manual save's own name,
/// or one of the rotating `quick-N` and `auto-N`); saves written on a worker can finish out of
/// order.
fn card_for(card: &SaveSlot, slot: &str) -> bool {
    match card.kind {
        engine_ui::saves::SaveKind::Quick => slot.starts_with("quick"),
        engine_ui::saves::SaveKind::Auto => slot.starts_with("auto"),
        engine_ui::saves::SaveKind::Manual => card.id == slot,
    }
}

/// The body of a save on disk (`quick`, `auto`, `latest` or a slot), as the engine reads it:
/// `resources`, `entities` (id and components), `cell_memory`, `meta`. For checks.
pub fn read_body(world: &World, slot: &str) -> Result<serde_json::Value, String> {
    use std::io::{BufRead, Read};
    let saves: Vec<_> = list_saves(&dir(world))
        .into_iter()
        .filter(|s| s.meta["game"].as_str() == Some(GAME))
        .collect();
    let info = match slot {
        "quick" | "quicksave" => saves.iter().find(|s| s.kind() == SaveKind::Quick),
        "auto" | "autosave" => saves.iter().find(|s| s.kind() == SaveKind::Auto),
        "latest" | "" => saves.first(),
        other => saves.iter().find(|s| s.slot == other),
    }
    .ok_or_else(|| format!("there is no save \"{slot}\""))?;
    let file = std::fs::File::open(&info.path).map_err(|e| e.to_string())?;
    let mut r = std::io::BufReader::new(file);
    let mut line = String::new();
    for _ in 0..2 {
        line.clear();
        r.read_line(&mut line).map_err(|e| e.to_string())?;
    }
    let mut text = String::new();
    flate2::read::GzDecoder::new(r)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let mut body: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    body["meta"] = info.meta.clone();
    Ok(body)
}

/// Whether two saved values are the same, numbers to a part in 10^12 (JSON text read back can
/// land one step off the number written).
pub fn same_value(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    use serde_json::Value as V;
    match (a, b) {
        (V::Number(x), V::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => x == y || (x - y).abs() <= 1e-12 * x.abs().max(y.abs()),
            _ => x == y,
        },
        (V::Array(x), V::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_value(x, y))
        }
        (V::Object(x), V::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| same_value(v, w)))
        }
        _ => a == b,
    }
}

/// Answers from the engine's saves: cards for saves written, the game back after a load
/// (`Update`).
pub fn answers(
    world: &mut World,
    mut saved: Local<MessageCursor<SaveFinished>>,
    mut loaded: Local<MessageCursor<GameLoaded>>,
) {
    let done: Vec<SaveFinished> = world
        .get_resource::<Messages<SaveFinished>>()
        .map(|m| saved.read(m).cloned().collect())
        .unwrap_or_default();
    let back: Vec<GameLoaded> = world
        .get_resource::<Messages<GameLoaded>>()
        .map(|m| loaded.read(m).cloned().collect())
        .unwrap_or_default();
    for d in done {
        let card = {
            let mut p = world.resource_mut::<PendingCards>();
            p.0.iter()
                .position(|c| card_for(c, &d.slot))
                .map(|i| p.0.remove(i))
        };
        match d.result {
            Ok(()) => {
                if let Some(mut card) = card {
                    card.id = d.slot.clone();
                    let kind = card.kind;
                    let mut cards = read_cards(world);
                    // The card it replaces takes its picture with it.
                    if let Some(old) = cards.insert(d.slot.clone(), card.clone())
                        && !old.picture.is_empty()
                        && old.picture != card.picture
                    {
                        let _ = std::fs::remove_file(&old.picture);
                    }
                    if let Ok(t) = serde_json::to_string_pretty(&cards) {
                        let _ = std::fs::write(cards_path(world), t);
                    }
                    let when = world
                        .get_resource::<GameClock>()
                        .map(|c| {
                            format!(
                                "Day {}, {}",
                                c.day() + 1,
                                crate::mirror::clock_text(c.hour())
                            )
                        })
                        .unwrap_or_default();
                    match kind {
                        engine_ui::saves::SaveKind::Quick => toast::notify(
                            world,
                            ToastKind::Good,
                            "scroll",
                            "Quicksaved",
                            &when,
                            2.0,
                        ),
                        engine_ui::saves::SaveKind::Auto => {
                            toast::notify(world, ToastKind::Info, "scroll", "Autosaved", &when, 1.6)
                        }
                        engine_ui::saves::SaveKind::Manual => {}
                    }
                }
                refresh_slots(world);
            }
            Err(e) => toast::notify(world, ToastKind::Bad, "ui_info", "Not saved", &e, 3.0),
        }
    }
    for b in back {
        world.resource_mut::<Loading>().0 = None;
        match b.result {
            Ok(()) => {
                finish_load(world);
                // The slot as the save screen names it: "quick" is the quicksave.
                let what = match b.slot.as_str() {
                    s if s.starts_with("quick") => "Quicksave".to_string(),
                    s if s.starts_with("auto") => "Autosave".to_string(),
                    s => s.replace('_', " "),
                };
                toast::notify(world, ToastKind::Info, "map_scroll", "Loaded", &what, 2.0);
            }
            Err(e) => {
                toast::notify(world, ToastKind::Bad, "ui_info", "Not loaded", &e, 3.5);
                if *world.resource::<Phase>() != Phase::Play {
                    flow::show_title(world);
                }
            }
        }
    }
}

/// Play time and autosaves (`Update`).
pub fn tick(world: &mut World) {
    if *world.resource::<Phase>() != Phase::Play {
        return;
    }
    let dt = f64::from(world.resource::<Time>().delta_secs());
    if dt <= 0.0 {
        return;
    }
    let menu = flow::menu_open(world);
    let (due, periodic) = {
        let mut p = world.resource_mut::<Playtime>();
        p.secs += dt;
        p.since_autosave += dt;
        let mut due = false;
        if p.autosave_in > 0.0 {
            p.autosave_in -= dt;
            if p.autosave_in <= 0.0 {
                p.autosave_in = 0.0;
                due = true;
            }
        }
        (due, p.since_autosave >= AUTOSAVE_EVERY_S)
    };
    // A fight puts an autosave off until it is over.
    let fighting = hero(world).is_some_and(|h| engine_rpg::defeat::in_fight(world, h));
    if due && (menu || fighting) {
        world.resource_mut::<Playtime>().autosave_in = 1.0;
        return;
    }
    if (due || periodic)
        && !menu
        && !fighting
        && let Err(e) = write(world, "autosave")
    {
        tracing::warn!("autosave: {e}");
        world.resource_mut::<Playtime>().since_autosave = 0.0;
    }
}

/// The hero plays one life (Extreme's choice): no quicksaves or saves of their own, and death
/// ends the story.
pub fn one_life(world: &World) -> bool {
    let mut q = world.try_query_filtered::<&engine_rpg::Defeats, With<crate::Hero>>();
    q.as_mut()
        .and_then(|q| q.iter(world).next())
        .is_some_and(|d| d.one_life)
}

/// An autosave in a moment (a night's sleep, a town entered, a quest begun or ended): it waits
/// for menus and fights to close.
pub fn autosave_soon(world: &mut World) {
    if *world.resource::<Phase>() == Phase::Play {
        world.resource_mut::<Playtime>().autosave_in = 1.0;
    }
}

/// The game saves when you enter a town and when a quest begins or ends (`Update`; the first
/// look after a load or a new game only learns what is there).
pub fn autosave_moments(world: &mut World) {
    if *world.resource::<Phase>() != Phase::Play {
        world.resource_mut::<Moments>().0 = None;
        return;
    }
    let towns: Vec<String> = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|sw| {
            sw.inside
                .iter()
                .filter_map(|id| sw.place(id))
                .filter(|p| p.kind == "town")
                .map(|p| p.id.clone())
                .collect()
        })
        .unwrap_or_default();
    let quests: BTreeMap<String, u8> = world
        .get_resource::<QuestLog>()
        .map(|log| {
            log.quests
                .iter()
                .map(|q| (q.id.clone(), q.state as u8))
                .collect()
        })
        .unwrap_or_default();
    let seen = world.resource::<Moments>().0.clone();
    let Some((old_towns, old_quests)) = seen.as_ref() else {
        world.resource_mut::<Moments>().0 = Some((towns, quests));
        return;
    };
    let entered = towns.iter().any(|t| !old_towns.contains(t));
    let moved = quests.iter().any(|(id, st)| {
        let begun_or_ended = *st != engine_ui::quests::QuestState::Offered as u8;
        begun_or_ended && old_quests.get(id) != Some(st)
    });
    if entered || moved {
        autosave_soon(world);
    }
    world.resource_mut::<Moments>().0 = Some((towns, quests));
}

/// The towns the player was in and the quests' states, last frame (a load forgets them, so
/// what it brings back is not news).
#[derive(Resource, Debug, Default)]
pub struct Moments(pub Option<(Vec<String>, BTreeMap<String, u8>)>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hero;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;
    use engine::save::SavePlugin;
    use engine::stream::StreamingPlugin;
    use engine_rpg::{RpgPlugin, RpgRecords};
    use serde_json::{Value, json};

    fn app(dir: &std::path::Path) -> App {
        app_with(dir, false)
    }

    /// `living`: with the NPC module (the farmer lives his day) and scripting (the game's
    /// quests, from assets/rpg/scripts).
    fn app_with(dir: &std::path::Path, living: bool) -> App {
        app_at(dir, living, None)
    }

    /// `site`: build the farm there (`Site::VALLEY`: where the places files have the tavern
    /// and the rest), with the fire module (the story's burning tavern).
    fn app_at(dir: &std::path::Path, living: bool, site: Option<stage::Site>) -> App {
        let _ = std::fs::remove_dir_all(dir);
        let mut app = App::new();
        // Headless: saves and loads happen in the frame they are asked for.
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            StreamingPlugin,
            SavePlugin,
            RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        if living {
            app.insert_resource(engine_script::ScriptSettings {
                folder: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/rpg/scripts").into(),
                hot_reload: false,
                ..Default::default()
            });
            app.add_plugins((engine_npc::NpcPlugin, engine_script::ScriptPlugin));
        }
        if let Some(site) = site {
            app.insert_resource(site);
            app.add_plugins(engine_fire::FirePlugin);
        }
        app.insert_resource(GameArgs {
            saves: Some(dir.to_path_buf()),
            ..Default::default()
        })
        .insert_resource(GameClock {
            timescale: 0.0,
            ..GameClock::at(0, 8.5)
        })
        .init_resource::<Playtime>()
        .init_resource::<Phase>()
        .add_systems(Startup, (stage::build, crate::people::spawn_all).chain());
        register(&mut app);
        crate::people::register(&mut app);
        crate::doors::register(&mut app);
        app.update();
        remember_initial(&mut app.world);
        app
    }

    fn named(world: &mut World, name: &str) -> Option<Entity> {
        let mut q = world.query::<(Entity, &Name)>();
        q.iter(world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
    }

    /// The player: a body marked as the hero, made into Wren the lamplighter, with a sword.
    fn player(world: &mut World) -> Entity {
        let e = world
            .spawn((
                Name::new("Pilot"),
                Transform::from_translation(DVec3::new(3.0, CENTER_OVER_FEET, 4.0)),
                Hero,
                Saved,
                hero_id(),
            ))
            .id();
        let who = e.to_bits();
        for (api, args) in [
            (
                "rpg.new_character",
                json!({"who": who, "name": "Wren", "origin": "lamplighter", "points": ["agility", "presence"], "keepsake": "lucky_chit"}),
            ),
            ("rpg.give", json!({"who": who, "item": "arming_sword"})),
            ("rpg.equip", json!({"who": who, "item": "arming_sword"})),
            ("rpg.give", json!({"who": who, "item": "apple", "count": 3})),
            (
                "rpg.use_skill",
                json!({"who": who, "skill": "athletics", "xp": 40.0, "difficulty": 30}),
            ),
        ] {
            call_api(world, api, args).unwrap_or_else(|e| panic!("{api}: {e}"));
        }
        e
    }

    /// What the player is, as the save keeps it.
    fn parts(world: &World, e: Entity) -> BTreeMap<String, Value> {
        let reg = world.resource::<engine::world::SaveRegistry>().clone();
        reg.components
            .iter()
            .filter_map(|c| Some((c.name.clone(), (c.get)(world, e)?)))
            .collect()
    }

    #[test]
    fn the_yard_comes_back_as_built_for_a_new_game() {
        let dir = std::env::temp_dir().join(format!("rpg_new_{}", std::process::id()));
        let mut app = app(&dir);
        let w = &mut app.world;
        let built = world_state(w);
        let records = w.resource::<RpgRecords>().clone();
        // Take the sword over the hearth, empty the chest, let five hours pass.
        let sword = named(w, "hearth sword").expect("the sword is placed");
        w.despawn(sword);
        let chest = named(w, "farmhouse chest").expect("the chest is placed");
        {
            let id = w.get::<PersistentId>(chest).copied();
            let mut c = w.get_mut::<ItemContainer>(chest).unwrap();
            let seed = engine_rpg::world::container_seed(&c, id.as_ref(), None);
            engine_rpg::world::fill(&mut c, &records, 1, seed);
            assert!(c.rolled);
            c.stacks.truncate(1);
        }
        w.resource_mut::<GameClock>().seconds += 5.0 * 3600.0;
        assert_ne!(world_state(w), built);

        reset_world(w);
        assert!(named(w, "hearth sword").is_some(), "the sword is back");
        let c = w.get::<ItemContainer>(chest).unwrap();
        assert!(!c.rolled && c.stacks.is_empty());
        assert!((w.resource::<GameClock>().hour() - 8.5).abs() < 1e-9);
        assert_eq!(world_state(w), built);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_rules_and_the_game_keep_the_player_in_saves() {
        let dir = std::env::temp_dir().join(format!("rpg_kept_{}", std::process::id()));
        let app = app(&dir);
        let reg = app.world.resource::<engine::world::SaveRegistry>();
        let names: Vec<&str> = reg.components.iter().map(|c| c.name.as_str()).collect();
        for kept in [
            "Transform",
            "Name",
            "Appearance",
            "Attributes",
            "Vitals",
            "Skills",
            "Progress",
            "Belongings",
            "WorldItem",
            "ItemContainer",
            "Defeats",
        ] {
            assert!(names.contains(&kept), "{kept} is not kept: {names:?}");
        }
        let res: Vec<&str> = reg.resources.iter().map(|r| r.name.as_str()).collect();
        for kept in ["GameClock", "QuestLog", "Playtime"] {
            assert!(res.contains(&kept), "{kept} is not kept: {res:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn no_saving_in_a_fight_or_while_down() {
        let dir = std::env::temp_dir().join(format!("rpg_fight_{}", std::process::id()));
        let mut app = app(&dir);
        // The refusals say so on a toast.
        app.world.init_resource::<engine_ui::theme::Theme>();
        *app.world.resource_mut::<Phase>() = Phase::Play;
        let h = player(&mut app.world);
        assert!(app.world.get::<engine_rpg::Defeats>(h).is_some());
        let brawler = app.world.spawn(Name::new("Tam Holm")).id();
        app.world.write_message(engine::world::DamageEvent {
            target: h,
            amount: 2.0,
            kind: engine::world::DamageKind::Blunt,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(brawler),
        });
        app.update();
        let refused = write(&mut app.world, "quicksave");
        assert_eq!(refused, Err("You can't save during a fight".to_string()));
        // An autosave due waits for the fight.
        app.world.resource_mut::<Playtime>().autosave_in = 0.01;
        app.update();
        assert!(
            app.world.resource::<Playtime>().autosave_in > 0.0,
            "put off"
        );
        // The fight over (fifteen quiet seconds), saving works again.
        app.world
            .get_mut::<engine_rpg::Defeats>(h)
            .unwrap()
            .fight
            .last_s -= 100.0;
        app.update();
        assert!(write(&mut app.world, "quicksave").is_ok());
        // One life: only the game's own saves.
        app.world
            .get_mut::<engine_rpg::Defeats>(h)
            .unwrap()
            .one_life = true;
        assert!(write(&mut app.world, "quicksave").is_err());
        assert!(write(&mut app.world, "autosave").is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_save_in_the_yard_reloads_exactly() {
        let dir = std::env::temp_dir().join(format!("rpg_load_{}", std::process::id()));
        let mut app = app(&dir);
        let hero = player(&mut app.world);
        let records = app.world.resource::<RpgRecords>().clone();
        {
            // Before saving: the sword over the hearth taken, the chest opened and half
            // emptied, an apple dropped, two hours on, ten minutes played.
            let w = &mut app.world;
            let sword = named(w, "hearth sword").unwrap();
            w.despawn(sword);
            let chest = named(w, "farmhouse chest").unwrap();
            let id = w.get::<PersistentId>(chest).copied();
            let mut c = w.get_mut::<ItemContainer>(chest).unwrap();
            let seed = engine_rpg::world::container_seed(&c, id.as_ref(), None);
            engine_rpg::world::fill(&mut c, &records, 1, seed);
            let keep = c.stacks.len().div_ceil(2);
            c.stacks.truncate(keep);
            call_api(
                w,
                "rpg.drop",
                json!({"who": hero.to_bits(), "item": "apple"}),
            )
            .unwrap();
            w.resource_mut::<GameClock>().seconds += 2.0 * 3600.0;
            w.resource_mut::<Playtime>().secs = 600.0;
        }
        app.update();
        let w = &mut app.world;
        let saved_world = world_state(w);
        let saved_clock = *w.resource::<GameClock>();
        let saved_parts = parts(w, hero);
        let saved_at = w.get::<Transform>(hero).copied().unwrap();
        assert!(saved_world.items.iter().any(|i| i.item.item == "apple"));
        write(w, "save_1").unwrap();
        app.update();
        assert!(dir.join("save_1.sav").exists(), "the save is written");
        let body = read_body(&app.world, "save_1").unwrap();
        assert_eq!(body["meta"]["game"], json!(GAME));

        {
            // After saving: the bread taken, another apple dropped, the chest emptied, a great
            // axe and 500 xp given, three hours on, the player walked off.
            let w = &mut app.world;
            let bread = named(w, "table bread").expect("bread on the table");
            w.despawn(bread);
            call_api(
                w,
                "rpg.drop",
                json!({"who": hero.to_bits(), "item": "apple"}),
            )
            .unwrap();
            for mut c in w.query::<&mut ItemContainer>().iter_mut(w) {
                c.rolled = true;
                c.stacks.clear();
            }
            call_api(
                w,
                "rpg.give",
                json!({"who": hero.to_bits(), "item": "great_axe"}),
            )
            .unwrap();
            call_api(w, "rpg.grant_xp", json!({"who": hero.to_bits(), "xp": 500})).unwrap();
            w.resource_mut::<GameClock>().seconds += 3.0 * 3600.0;
            w.get_mut::<Transform>(hero).unwrap().translation = DVec3::new(9.0, 1.0, 2.0);
            assert_ne!(world_state(w), saved_world);
            assert_ne!(parts(w, hero), saved_parts);
            w.write_message(LoadRequest {
                slot: "save_1".into(),
            });
        }
        app.update();
        let w = &mut app.world;
        let loaded: Vec<GameLoaded> = MessageCursor::<GameLoaded>::default()
            .read(w.resource::<Messages<GameLoaded>>())
            .cloned()
            .collect();
        assert!(
            matches!(loaded.as_slice(), [GameLoaded { result: Ok(()), .. }]),
            "{loaded:?}"
        );
        assert_eq!(hero_entity(w), Some(hero), "the same body, found by its id");
        assert_eq!(world_state(w), saved_world, "the yard as it was saved");
        assert_eq!(*w.resource::<GameClock>(), saved_clock);
        assert_eq!(w.resource::<Playtime>().secs, 600.0);
        // The rules tick the player every frame (time since last hurt), so the player is
        // compared with the file rather than with the frame before it was written.
        let in_file: BTreeMap<String, Value> = body["entities"]
            .as_array()
            .and_then(|l| l.iter().find(|e| e["id"] == json!(hero_id().0)))
            .and_then(|e| serde_json::from_value(e["components"].clone()).ok())
            .expect("the player is in the save");
        let now = parts(w, hero);
        assert!(
            same_value(&json!(now), &json!(in_file)),
            "the player as they were saved: {now:?}"
        );
        assert_eq!(in_file["Belongings"], saved_parts["Belongings"]);
        assert_eq!(in_file["Skills"], saved_parts["Skills"]);
        assert_eq!(in_file["Progress"], saved_parts["Progress"]);
        assert_eq!(w.get::<Transform>(hero).copied(), Some(saved_at));
        assert!(
            named(w, "table bread").is_some(),
            "bread taken after the save is back"
        );
        assert!(
            named(w, "hearth sword").is_none(),
            "the sword taken before it is not"
        );
        let apples = world_state(w)
            .items
            .iter()
            .filter(|i| i.item.item == "apple" && i.name != "table apples")
            .count();
        assert_eq!(apples, 1, "the apple dropped after the save is gone");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn hero_entity(world: &mut World) -> Option<Entity> {
        world
            .resource::<engine::world::PersistentIds>()
            .get(hero_id())
    }

    #[test]
    fn cards_match_their_files_whatever_order_saves_finish_in() {
        let card = |kind, id: &str| SaveSlot {
            id: id.into(),
            kind,
            ..Default::default()
        };
        use engine_ui::saves::SaveKind as K;
        assert!(card_for(&card(K::Quick, "quicksave"), "quick-2"));
        assert!(!card_for(&card(K::Quick, "quicksave"), "save_1"));
        assert!(card_for(&card(K::Manual, "save_1"), "save_1"));
        assert!(!card_for(&card(K::Manual, "save_1"), "auto-1"));
        assert!(card_for(&card(K::Auto, "autosave"), "auto-3"));
    }
    /// The tour's quickload: levels gained in a menu (the game paused) and a quicksave made
    /// there, then more play and the load in one frame, then a second of play. The player's
    /// rules state and the story are as saved (only what ticks by itself runs on).
    #[test]
    fn a_quickload_in_the_middle_of_play_stays_as_saved() {
        let dir = std::env::temp_dir().join(format!("rpg_quick_{}", std::process::id()));
        let mut app = app_with(&dir, true);
        let hero = player(&mut app.world);
        app.world.entity_mut(hero).insert((
            engine::world::SimulationFocus::default(),
            engine::world::interact::Interactor,
        ));
        flow::start_story(&mut app.world);
        for _ in 0..90 {
            app.update();
        }
        let step = |app: &mut App, secs: f64| {
            app.world
                .resource_mut::<Time>()
                .set_source(TimeSource::Manual { step_secs: secs });
        };
        // Paused, as in a menu: the levels come from the skill uses below.
        step(&mut app, 0.0);
        let before = app
            .world
            .get::<engine_rpg::Vitals>(hero)
            .unwrap()
            .max_health;
        for i in 0..40 {
            call_api(
                &mut app.world,
                "rpg.use_skill",
                json!({"who": hero.to_bits(), "skill": "athletics", "xp": 30.0, "difficulty": 30, "subject": format!("t{i}")}),
            )
            .unwrap();
        }
        for _ in 0..10 {
            app.update();
        }
        let after = app
            .world
            .get::<engine_rpg::Vitals>(hero)
            .unwrap()
            .max_health;
        assert!(
            after > before,
            "the new level's health shows while paused: {before} {after}"
        );
        write(&mut app.world, "quicksave").unwrap();
        app.update();
        step(&mut app, 1.0 / 60.0);
        let body = read_body(&app.world, "quick").unwrap();
        {
            let w = &mut app.world;
            call_api(
                w,
                "rpg.give",
                json!({"who": hero.to_bits(), "item": "great_axe"}),
            )
            .unwrap();
            call_api(w, "rpg.grant_xp", json!({"who": hero.to_bits(), "xp": 500})).unwrap();
            call_api(
                w,
                "rpg.drop",
                json!({"who": hero.to_bits(), "item": "apple"}),
            )
            .unwrap();
            w.resource_mut::<GameClock>().seconds += 3.0 * 3600.0;
            load(w, "quicksave").unwrap();
        }
        for _ in 0..30 {
            app.update();
        }
        let w = &mut app.world;
        let (_, now) = engine::save::capture(w, "check", engine::world::SaveKind::Manual);
        let pick = |b: &Value| -> Value {
            b["entities"]
                .as_array()
                .and_then(|l| l.iter().find(|e| e["id"] == json!(hero_id().0)))
                .map(|e| e["components"].clone())
                .unwrap_or(Value::Null)
        };
        let (then, here) = (pick(&body), pick(&now));
        for k in ["Progress", "Attributes", "Belongings"] {
            assert!(
                same_value(&then[k], &here[k]),
                "{k}: {} then, {} now",
                then[k],
                here[k]
            );
        }
        // Everything but the time since last hurt, which runs on like the clock.
        let mut v = here["Vitals"].clone();
        v["since_hurt_s"] = then["Vitals"]["since_hurt_s"].clone();
        assert!(
            same_value(&then["Vitals"], &v),
            "{} then, {v} now",
            then["Vitals"]
        );
        let (a, b) = (&body["resources"]["Story"], &now["resources"]["Story"]);
        assert!(
            a["facts"]["values"]["level"].as_u64().unwrap_or(0) >= 2,
            "{a}"
        );
        // The half second of play after the load may add what happened in it (people
        // arriving on their errands): all that had happened still has, and the rest is as
        // saved.
        let mut b = b.clone();
        let was = &a["world"]["happened"];
        let is = b["world"]["happened"].take();
        for h in was.as_array().into_iter().flatten() {
            assert!(
                is.as_array().is_some_and(|l| l.contains(h)),
                "{h} happened before the save"
            );
        }
        b["world"]["happened"] = was.clone();
        assert!(same_value(a, &b), "the story as saved: {a} then, {b} now");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Wave 1's bar: a save made in the farmhouse comes back exactly, with the farmer at work
    /// at his bench behind the door the player walked through (no load), the first quest at
    /// the stage it had reached and the time of day; after more play (the quest finished, the
    /// clock on to the afternoon, the farmer gone out to his rows).
    #[test]
    fn a_save_behind_the_farmhouse_door_keeps_the_farmer_at_work_and_the_quest_stage() {
        use engine_npc::days::{Phase as Doing, ResidentState};
        let dir = std::env::temp_dir().join(format!("rpg_wave1_{}", std::process::id()));
        let mut app = app_with(&dir, true);
        let hero = player(&mut app.world);
        app.world.entity_mut(hero).insert((
            engine::world::SimulationFocus::default(),
            engine::world::interact::Interactor,
        ));
        let quest = |w: &mut World| -> Value {
            let all = call_api(w, "story.quests", json!({})).unwrap();
            all.as_array()
                .and_then(|l| l.iter().find(|q| q["id"] == flow::FIRST_QUEST))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let farmer = named(&mut app.world, crate::farmer::FARMER).expect("Ostrow is there");
        let bench = named(&mut app.world, "Ostrow's bench").unwrap();
        flow::start_story(&mut app.world);
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(quest(&mut app.world)["active"], json!(["find"]));
        // Through the door and up to him at his bench.
        app.world.get_mut::<Transform>(hero).unwrap().translation =
            DVec3::new(-6.4, 0.2 + CENTER_OVER_FEET, -7.6);
        for _ in 0..20 {
            app.update();
        }
        let w = &mut app.world;
        let at_work = |w: &World| {
            let st = w.get::<ResidentState>(farmer).unwrap();
            let t = w.get::<Transform>(farmer).unwrap().translation;
            st.phase == Doing::Using
                && st.action == "hammer"
                && t.distance(crate::farmer::BENCH_SPOT) < 0.1
        };
        assert!(
            at_work(w),
            "at his bench: {:?}",
            w.get::<ResidentState>(farmer)
        );
        assert_eq!(quest(w)["active"], json!(["hatchet"]), "found him");
        let room = w
            .resource::<engine::world::interior::Indoors>()
            .room_at(w.get::<Transform>(hero).unwrap().translation)
            .map(|r| r.name.clone());
        assert_eq!(room.as_deref(), Some(stage::FARMHOUSE), "inside, no load");
        let clock = *w.resource::<GameClock>();
        write(w, "save_1").unwrap();
        app.update();

        // More play: the hatchet taken (the quest done), the afternoon come, the farmer gone
        // out to his rows.
        let w = &mut app.world;
        let hatchet = named(w, "block hatchet").unwrap();
        let from = w.get::<Transform>(hatchet).unwrap().translation;
        w.write_message(engine::world::Interact {
            actor: hero,
            target: hatchet,
            from,
        });
        app.update();
        let w = &mut app.world;
        assert!(named(w, "block hatchet").is_none(), "taken");
        w.resource_mut::<GameClock>().seconds += 5.0 * 3600.0;
        for _ in 0..240 {
            app.update();
        }
        let w = &mut app.world;
        assert_eq!(quest(w)["state"], json!("completed"));
        assert!(
            !at_work(w),
            "off to the rows: {:?}",
            w.get::<ResidentState>(farmer)
        );

        w.write_message(LoadRequest {
            slot: "save_1".into(),
        });
        app.update();
        app.update();
        let w = &mut app.world;
        assert_eq!(*w.resource::<GameClock>(), clock, "the time of day");
        assert_eq!(quest(w)["state"], json!("active"));
        assert_eq!(
            quest(w)["active"],
            json!(["hatchet"]),
            "the stage it had reached"
        );
        assert!(
            named(w, "block hatchet").is_some(),
            "the hatchet back on the block"
        );
        assert_eq!(
            named(w, crate::farmer::FARMER),
            Some(farmer),
            "the same farmer"
        );
        assert!(
            at_work(w),
            "back at work: {:?}",
            w.get::<ResidentState>(farmer)
        );
        assert_eq!(
            w.get::<engine::world::SpotTaken>(bench).map(|t| t.by),
            Some(farmer)
        );
    }
    /// Ostrow gets to every spot of his day on foot: out of the door to his rows after
    /// dinner, along the house wall in the evening, up onto his bed at night, back at his
    /// bench in the morning.
    #[test]
    fn ostrow_walks_to_every_spot_of_his_day() {
        use engine_npc::days::{Phase as Doing, ResidentState};
        let dir = std::env::temp_dir().join(format!("rpg_day_{}", std::process::id()));
        let mut app = app_with(&dir, true);
        app.world.spawn((
            Transform::from_translation(DVec3::new(0.0, 1.7, 0.0)),
            engine::world::SimulationFocus::default(),
        ));
        let farmer = named(&mut app.world, crate::farmer::FARMER).unwrap();
        for (hour, action, at) in [
            (13.5, "hoe", crate::farmer::ROWS_SPOT),
            (19.5, "lean", crate::farmer::WALL_SPOT),
            (23.0, "sleep", crate::farmer::BED_SPOT),
            (8.0, "hammer", crate::farmer::BENCH_SPOT),
        ] {
            {
                let mut c = app.world.resource_mut::<GameClock>();
                let day = (c.seconds / 86_400.0).floor() + if hour < 12.0 { 1.0 } else { 0.0 };
                c.seconds = day * 86_400.0 + hour * 3600.0;
            }
            let mut secs = 0.0;
            loop {
                app.update();
                secs += 1.0 / 60.0;
                let st = app.world.get::<ResidentState>(farmer).unwrap().clone();
                let t = app.world.get::<Transform>(farmer).unwrap().translation;
                if st.phase == Doing::Using && st.action == action {
                    // Settled onto the spot over a moment.
                    for _ in 0..120 {
                        app.update();
                    }
                    let t = app.world.get::<Transform>(farmer).unwrap().translation;
                    assert!(t.distance(at) < 0.1, "{action}: at {t:.2?}, not {at:.2?}");
                    break;
                }
                assert!(
                    secs < 90.0,
                    "{action}: still {st:?} at {t:.2?} after {secs:.0} s"
                );
            }
        }
    }

    /// In the Valley a wait from the morning to eleven at night finds Ostrow asleep in his
    /// bed (the tour waits so from the yard and shoots him there).
    #[test]
    fn ostrow_is_asleep_in_his_bed_after_a_wait_to_night() {
        use engine_npc::days::ResidentState;
        let dir = std::env::temp_dir().join(format!("rpg_bedwait_{}", std::process::id()));
        let site = stage::Site::VALLEY;
        let mut app = app_at(&dir, true, Some(site));
        let h = player(&mut app.world);
        let yard = site.at(crate::farmer::WALL_SPOT + DVec3::new(0.0, 0.0, 3.0));
        app.world.get_mut::<Transform>(h).unwrap().translation = yard + DVec3::Y * CENTER_OVER_FEET;
        app.world.spawn((
            Transform::from_translation(yard + DVec3::Y * 1.7),
            engine::world::SimulationFocus::default(),
        ));
        app.update_n(120);
        let farmer = named(&mut app.world, crate::farmer::FARMER).unwrap();
        let now = app.world.resource::<GameClock>().hour();
        let hours = (23.0 - now).rem_euclid(24.0);
        app.world
            .write_message(engine::world::WaitRequest { hours });
        let bed = site.at(crate::farmer::BED_SPOT);
        for i in 0..240 {
            app.update();
            if i % 20 == 19 {
                let st = app.world.get::<ResidentState>(farmer).unwrap();
                let t = app.world.get::<Transform>(farmer).unwrap().translation;
                eprintln!(
                    "{i}: {:?} {:?} {:?} at {t:.2?} ({:.2} m off the bed)",
                    st.activity,
                    st.phase,
                    st.action,
                    (t - bed).length()
                );
            }
        }
        let st = app.world.get::<ResidentState>(farmer).unwrap().clone();
        let t = app.world.get::<Transform>(farmer).unwrap().translation;
        assert!(
            crate::takedown::asleep_in_bed(&app.world, farmer),
            "{st:?} at {t:.2?}, the bed {bed:.2?}"
        );
        // The hero put at his bedside (the tour's waking shot): he sleeps on.
        let side = site.at(DVec3::new(-9.3, 0.0, -9.6));
        app.world.get_mut::<Transform>(h).unwrap().translation = side + DVec3::Y * CENTER_OVER_FEET;
        app.update_n(90);
        let st = app.world.get::<ResidentState>(farmer).unwrap().clone();
        let t = app.world.get::<Transform>(farmer).unwrap().translation;
        assert!(
            crate::takedown::asleep_in_bed(&app.world, farmer),
            "woken by the hero at the bedside: {st:?} at {t:.2?}"
        );
    }

    /// The innkeepers can walk from the kitchen down the stone stair under the trap door into
    /// the cellar (the fire scene's way out runs them there): the stair is a link of the NPCs'
    /// walking grid, too narrow for it as it stands.
    #[test]
    fn the_innkeepers_can_walk_down_to_the_cellar() {
        use crate::tavern::TAVERN;
        use engine::world::{Ground, Water};
        use engine_npc::nav::{NavGrid, NavLinks, PathStatus};
        use engine_npc::world_model::TacticalWorld;
        let dir = std::env::temp_dir().join(format!("rpg_cellar_{}", std::process::id()));
        let mut app = app_at(&dir, true, Some(stage::Site::VALLEY));
        app.update_n(5);
        let site = stage::Site::VALLEY;
        let kitchen = site.at(TAVERN + DVec3::new(4.5, 2.5, -2.0));
        let cellar = site.at(TAVERN + DVec3::new(1.0, 0.0, 0.0));
        for (from, to) in [(kitchen, cellar), (cellar, kitchen)] {
            let (status, path) = app.world.resource_scope(|world, mut grid: Mut<NavGrid>| {
                let mut path = Vec::new();
                let links = world.get_resource::<NavLinks>();
                let mut ctx = grid
                    .ctx(
                        world.resource::<TacticalWorld>(),
                        world.resource::<Ground>(),
                        world.resource::<Water>(),
                    )
                    .linked(links);
                let status = ctx.find_path(from, to, &mut |_| 0.0, &mut path);
                (status, path)
            });
            assert_eq!(
                status,
                PathStatus::Complete,
                "{from:.1?} -> {to:.1?}: {path:.1?}"
            );
            let end = *path.last().unwrap();
            assert!(end.distance(to) < 1.0, "ends at {end:.1?}, not {to:.1?}");
        }
    }

    /// Wave 2's bar: a save in the middle of the Valley opening (the cellar rat dead, Kit Fenn
    /// dead on the floor and his case in the pack, the tavern on fire) comes back as it was
    /// after more play (out on the river road, the outrider's coat given): the quest at the
    /// fire, the dead still dead, the case kept, the coat not yet given, the house burning again
    /// (after the fire was put out).
    #[test]
    fn a_save_in_the_burning_tavern_comes_back_burning() {
        use engine_fire::rooms::RoomFires;
        let dir = std::env::temp_dir().join(format!("rpg_wave2_{}", std::process::id()));
        let mut app = app_at(&dir, true, Some(stage::Site::VALLEY));
        app.world.resource_mut::<EngineConfig>().asset_root =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into();
        let hero = player(&mut app.world);
        app.world.entity_mut(hero).insert((
            engine::world::SimulationFocus::default(),
            engine::world::interact::Interactor,
        ));
        const Q: &str = "a_rat_in_the_cellar";
        let quest = |w: &mut World| -> Value {
            let all = call_api(w, "story.quests", json!({})).unwrap();
            all.as_array()
                .and_then(|l| l.iter().find(|q| q["id"] == Q))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let stand = |w: &mut World, place: &str| {
            let feet = flow::story_place(w, place).unwrap();
            w.get_mut::<Transform>(hero).unwrap().translation = feet + DVec3::Y * CENTER_OVER_FEET;
        };
        let has = |w: &World, item: &str| {
            w.get::<Belongings>(hero)
                .is_some_and(|b| b.stacks.iter().any(|s| s.item == item))
        };
        // Down in the cellar with the rat, and the rat killed.
        stand(&mut app.world, "tavern.cellar");
        call_api(&mut app.world, "story.quests", json!({"start": Q})).unwrap();
        call_api(
            &mut app.world,
            "story.quests",
            json!({"id": Q, "stage": "cellar"}),
        )
        .unwrap();
        app.update_n(10);
        let rat = named(&mut app.world, "Cellar rat").expect("the rat is in the cellar");
        call_api(
            &mut app.world,
            "rpg.kill",
            json!({"who": "Cellar rat", "cause": "pitchfork"}),
        )
        .unwrap();
        app.update_n(10);
        assert!(
            quest(&mut app.world)["passed"]
                .as_array()
                .is_some_and(|p| p.contains(&json!("killed"))),
            "{}",
            quest(&mut app.world)
        );
        // Supper: Kit Fenn comes in with the bolt in his side and dies; his case is mine.
        call_api(
            &mut app.world,
            "story.quests",
            json!({"id": Q, "stage": "courier"}),
        )
        .unwrap();
        app.update_n(10);
        let kit = named(&mut app.world, "Kit Fenn").expect("Kit comes in");
        call_api(
            &mut app.world,
            "rpg.kill",
            json!({"who": "Kit Fenn", "cause": "bolt"}),
        )
        .unwrap();
        if !has(&app.world, "kits_case") {
            call_api(
                &mut app.world,
                "rpg.give",
                json!({"who": hero.to_bits(), "item": "kits_case"}),
            )
            .unwrap();
        }
        // Hidden in the cellar from the grey coats at the door; they set the house alight
        // going.
        app.update_n(30);
        let q = quest(&mut app.world);
        assert_eq!(q["active"], json!(["hiding"]), "{q}");
        // The wardens' search ("wardens.search") ends; NPC AI says so after walking the rooms.
        app.world.write_message(engine::world::StoryEvent {
            kind: "searched".into(),
            item: "wardens.search".into(),
            ..Default::default()
        });
        app.update_n(10);
        let q = quest(&mut app.world);
        assert_eq!(q["active"], json!(["fire"]), "{q}");
        for went in ["door", "hidden"] {
            assert!(
                q["passed"].as_array().unwrap().contains(&json!(went)),
                "{q}"
            );
        }
        let alight = |w: &World| {
            w.resource::<RoomFires>()
                .room(crate::tavern::COMMON)
                .is_some_and(|r| r.alight)
        };
        for _ in 0..600 {
            if alight(&app.world) {
                break;
            }
            app.update();
        }
        assert!(alight(&app.world), "the common room burns");
        write(&mut app.world, "mid_opening").unwrap();
        app.update();

        // More play: out by the river, onto the road; the outrider's coat given.
        stand(&mut app.world, "river_bank");
        app.update_n(30);
        assert_eq!(quest(&mut app.world)["active"], json!(["road"]));
        assert!(has(&app.world, "outrider_coat"));
        // And the fire put out (as if it had burnt out by now).
        call_api(&mut app.world, "fire.reset", json!({})).unwrap();
        app.update_n(5);
        assert!(!alight(&app.world), "out");

        app.world.write_message(LoadRequest {
            slot: "mid_opening".into(),
        });
        app.update_n(3);
        let w = &mut app.world;
        assert_eq!(quest(w)["active"], json!(["fire"]), "back in the fire");
        assert!(has(w, "kits_case"), "the case kept");
        assert!(!has(w, "outrider_coat"), "the coat not given yet");
        for _ in 0..300 {
            if alight(&app.world) {
                break;
            }
            app.update();
        }
        assert!(alight(&app.world), "the common room burns again, as saved");
        let w = &mut app.world;
        assert_eq!(named(w, "Kit Fenn"), Some(kit), "the same Kit");
        assert_eq!(w.get::<crate::people::Fallen>(kit).unwrap().cause, "bolt");
        app.update_n(5);
        let w = &mut app.world;
        assert_eq!(
            w.get::<engine::world::animation::AnimationParams>(kit)
                .map_or(0.0, |p| p.get("dying")),
            1.0,
            "Kit stays down"
        );
        assert!(
            w.get_entity(rat).is_err() || w.get::<engine::world::animation::Ragdoll>(rat).is_some(),
            "the rat stays dead"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
