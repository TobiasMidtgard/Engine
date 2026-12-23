//! What's mine (the wiki's Thievery: "Loot has weight, a look, an owner and a fence value";
//! Stealth, "Bodies and evidence": "empty cases"; Crime: "a crime is only a crime if someone
//! saw it, or can prove it").
//!
//! * **A home's chest is the household's.** A chest standing in someone's home (a room that is
//!   a villager's `home`) with no owner yet is their household's ([`adopt`]): taking from it is
//!   stealing ("Steal from Chest"), and in it, besides the coins, food and tools, is the
//!   household's one good coat ([`HOME_CHEST`]).
//! * **Missed.** Emptying a household's chest, or taking a thing of theirs from where it lay
//!   indoors, leaves a gap ([`Missing`], a trace of [`crate::traces`]). Only the household
//!   knows what should be there: one of them who comes within
//!   [`crate::traces::MISSING_SCALE`] of the bodies' reach of it and sees it notices
//!   ("Someone's been at our chest!"), goes to look, and the house knows it was robbed. Story
//!   event `theft_found` (actor the finder, target the chest, item the owner, amount what it
//!   was worth); the household watchful, the house locked up at night for a while
//!   ([`crate::watch::burgle`]), the place roused, and word of what was taken goes round the
//!   watch ([`StolenWord`], kept in saves) for [`WORD_H`] game hours. The watch is sent for, to
//!   turn out the pockets of everyone about ([`crate::blame`]).
//! * **Known on you.** A household knows its own things. One of them awake who sees the hero
//!   wearing or holding something stolen from them, within [`KNOW_M`] ([`HELD_M`] for a thing
//!   in the hand) and for [`KNOW_S`], says so ("That's our one good coat! Thief!") and takes it
//!   for the theft it is, as one who saw it done: the game's `crime` story event with them as
//!   its target (so the NPC module's law makes them its witness and raises the hue) and
//!   `goods_known` (actor them, target the hero, item the thing, place the owner). The watch
//!   knows it too while word of it is about, from nearer ([`WATCH_KNOW_M`]): "Where did you
//!   come by that coat?" Each of them once in [`AGAIN_H`] for a thing.
//!
//! As Kingdom Come: Deliverance, where stolen things stay marked as stolen and a search finds
//! them; The Dark Mod's absence markers, where the loot gone from its place is noticed by those
//! near enough who knew it was there, after a look; and every village, where the coat you took
//! is known on your back.

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::Room;
use engine::world::{SpokenLine, StoryEvent};
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_rpg::{Belongings, ItemContainer, RpgEvent, RpgRecords, Slot, WorldItem};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;
use crate::traces::{Trace, TraceKind};

/// The loot of a home's chest: the farm chest's, and the household's one good coat.
pub const HOME_CHEST: &str = "home_chest";
/// The list a home's chest is built with (the farm's), swapped for [`HOME_CHEST`] when it is
/// found to be someone's, before it is first opened.
const FARM_CHEST: &str = "valley_farm_chest";
/// How often unowned chests are looked over for whose home they stand in (s).
const ADOPT_EVERY_S: f32 = 2.0;
/// A household knows a thing of theirs worn on the hero this far off (m) ...
pub const KNOW_M: f64 = 9.0;
/// ... a thing in the hero's hand this far ...
pub const HELD_M: f64 = 6.0;
/// ... after looking at it this long (s).
pub const KNOW_S: f32 = 1.0;
/// The watch, who only heard what was taken, knows it this near (m).
pub const WATCH_KNOW_M: f64 = 5.0;
/// Each knows a thing again no sooner than this (game hours).
pub const AGAIN_H: f64 = 12.0;
/// Word of what was taken goes round the watch for this long (game hours).
pub const WORD_H: f64 = 48.0;
/// How often the household looks (s).
const LOOK_EVERY_S: f64 = 0.25;
/// The hero's hand in someone's things is watched this long for what went (s).
const PENDING_S: f64 = 2.0;
/// A gap goes after this long, noticed or not (game hours).
pub const MISSING_H: f64 = 72.0;

/// A gap where the hero took something of someone's: on a [`Trace`] of kind
/// [`TraceKind::Missing`].
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Missing {
    /// Whose it was (a person, a household, the watch).
    pub owner: String,
    /// What went: item and how many.
    pub what: Vec<(String, u32)>,
    pub chits: u64,
    /// From a chest (else a thing taken from where it lay).
    pub chest: bool,
}

/// Word going round the watch of things taken: (item, owner, until game hours). Kept in saves.
#[derive(Resource, Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct StolenWord {
    pub goods: Vec<(String, String, f64)>,
}

impl StolenWord {
    pub fn about(&self, item: &str, owner: &str, now_h: f64) -> bool {
        self.goods
            .iter()
            .any(|(i, o, until)| i == item && o == owner && now_h <= *until)
    }
}

/// The hero's hand in someone's things, waiting to see what went.
#[derive(Debug, Clone)]
struct Pending {
    target: Entity,
    owner: String,
    at: DVec3,
    since: f64,
    chest: bool,
    what: Vec<(String, u32)>,
    chits: u64,
}

/// Who has known what on the hero, and who is looking.
#[derive(Resource, Debug, Default)]
pub struct Owned {
    pending: Vec<Pending>,
    /// (knower, item) → when they knew it (game hours).
    known: HashMap<(Entity, String), f64>,
    /// (knower, item) → how long they have been looking at it (s).
    looking: HashMap<(Entity, String), f32>,
    next_look: f64,
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn secs(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn item_name(world: &World, item: &str) -> String {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item).map(|d| d.name.clone()))
        .unwrap_or_else(|| item.replace('_', " "))
}

fn item_value(world: &World, item: &str) -> u32 {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item).map(|d| d.value_chits))
        .unwrap_or(0)
}

/// A thing's name as said in a sentence ("One good coat" → "one good coat").
fn lower(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

fn toast_near(world: &mut World, kind: ToastKind, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, icon, title, text, 5.0);
    }
}

/// Whether `e` is of `owner`: the person, or one of the household or group it names.
pub fn is_of(world: &World, e: Entity, owner: &str) -> bool {
    if owner.is_empty() {
        return false;
    }
    world
        .get::<crate::people::Person>(e)
        .is_some_and(|p| p.id == owner)
        || world
            .get::<Resident>(e)
            .is_some_and(|r| r.id == owner || r.groups.iter().any(|g| g == owner))
}

/// Whether `owner` names a person (else a household, a group or a place).
fn one_person(world: &World, owner: &str, e: Entity) -> bool {
    world
        .get::<crate::people::Person>(e)
        .is_some_and(|p| p.id == owner)
        || world.get::<Resident>(e).is_some_and(|r| r.id == owner)
}

/// The room a world point stands in, by its name.
pub fn room_at(world: &mut World, p: DVec3) -> Option<String> {
    let mut q = world.query::<(&Room, &GlobalTransform)>();
    q.iter(world)
        .filter(|(r, g)| {
            let l = g.0.inverse().transform_point3(p).as_vec3();
            r.boxes
                .iter()
                .any(|b| ((l - b.center).abs() - b.half_extents).max_element() <= 0.0)
        })
        .map(|(r, _)| r.name.clone())
        .next()
}

// ---------------------------------------------------------------- whose

/// Gives every unowned chest that stands in someone's home to their household (`Update`).
fn adopt(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = ADOPT_EVERY_S;
    adopt_now(world);
}

/// Gives every unowned chest that stands in someone's home to their household, now. How many.
pub fn adopt_now(world: &mut World) -> usize {
    let mut homes: HashMap<String, String> = HashMap::new();
    {
        let mut q = world.query::<&Resident>();
        for r in q.iter(world) {
            if r.home.is_empty() {
                continue;
            }
            if let Some(g) = r.groups.iter().find(|g| g.starts_with("household.")) {
                homes.entry(r.home.clone()).or_insert_with(|| g.clone());
            }
        }
    }
    if homes.is_empty() {
        return 0;
    }
    let open: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &ItemContainer, &Transform)>()
        .iter(world)
        .filter(|(_, c, _)| c.owner.is_none() && c.label == "Chest")
        .map(|(e, _, t)| (e, t.translation))
        .collect();
    let mut n = 0;
    for (e, p) in open {
        let Some(owner) = room_at(world, p).and_then(|r| homes.get(&r).cloned()) else {
            continue;
        };
        let locked = world.get::<engine_rpg::thievery::Lock>(e).map(|l| l.locked);
        let Some(mut c) = world.get_mut::<ItemContainer>(e) else {
            continue;
        };
        c.owner = Some(owner);
        if !c.rolled && c.loot.as_deref() == Some(FARM_CHEST) {
            c.loot = Some(HOME_CHEST.into());
        }
        let locked = locked.unwrap_or(c.lock > 0);
        let verb = engine_rpg::world::container_verb(&c, locked);
        if let Some(mut i) = world.get_mut::<Interactable>(e) {
            i.verb = verb;
        }
        n += 1;
    }
    n
}

// ---------------------------------------------------------------- missed

/// Watches the hero's hand in someone's chest or things, and leaves a gap where something went
/// (`Update`).
fn watch_hands(
    world: &mut World,
    mut uses: Local<MessageCursor<Interact>>,
    mut took: Local<MessageCursor<RpgEvent>>,
) {
    let Some(h) = hero(world) else { return };
    let now = secs(world);
    let used: Vec<Interact> = world
        .get_resource::<Messages<Interact>>()
        .map(|m| uses.read(m).filter(|i| i.actor == h).copied().collect())
        .unwrap_or_default();
    for u in used {
        let chest = world.get::<ItemContainer>(u.target).and_then(|c| {
            let full = !c.rolled || !c.is_empty();
            c.owner.clone().filter(|_| full)
        });
        let item = world
            .get::<WorldItem>(u.target)
            .and_then(|w| w.owner.clone());
        let Some((owner, is_chest)) = chest.map(|o| (o, true)).or(item.map(|o| (o, false))) else {
            continue;
        };
        let Some(at) = pos(world, u.target) else {
            continue;
        };
        // Things go missing from rooms: a stolen thing dropped in the lane and picked up again
        // leaves no gap.
        if !is_chest && room_at(world, at).is_none() {
            continue;
        }
        let mut o = world.resource_mut::<Owned>();
        o.pending.retain(|p| p.target != u.target);
        o.pending.push(Pending {
            target: u.target,
            owner,
            at,
            since: now,
            chest: is_chest,
            what: Vec::new(),
            chits: 0,
        });
    }
    let evs: Vec<RpgEvent> = world
        .get_resource::<Messages<RpgEvent>>()
        .map(|m| took.read(m).cloned().collect())
        .unwrap_or_default();
    for ev in evs {
        match ev {
            RpgEvent::Stole {
                who,
                item,
                count,
                owner,
            } if who == h => {
                let mut o = world.resource_mut::<Owned>();
                if let Some(p) = o.pending.iter_mut().rev().find(|p| p.owner == owner) {
                    match p.what.iter_mut().find(|(i, _)| *i == item) {
                        Some(w) => w.1 += count,
                        None => p.what.push((item, count)),
                    }
                }
            }
            RpgEvent::Took {
                who, item, count, ..
            } if who == h && item == "chit" => {
                let mut o = world.resource_mut::<Owned>();
                if let Some(p) = o.pending.iter_mut().rev().find(|p| p.chest) {
                    p.chits += u64::from(count);
                }
            }
            _ => {}
        }
    }
    let pending = std::mem::take(&mut world.resource_mut::<Owned>().pending);
    let mut keep = Vec::new();
    for p in pending {
        let went = if p.chest {
            world
                .get::<ItemContainer>(p.target)
                .is_some_and(|c| c.rolled && c.is_empty())
                && (!p.what.is_empty() || p.chits > 0)
        } else {
            world.get::<WorldItem>(p.target).is_none() && !p.what.is_empty()
        };
        if went {
            leave_gap(world, &p);
        } else if now - p.since < PENDING_S {
            keep.push(p);
        }
    }
    world.resource_mut::<Owned>().pending.extend(keep);
}

/// The gap a theft leaves: a trace only those it was taken from can find.
fn leave_gap(world: &mut World, p: &Pending) {
    let now_h = hours(world);
    let missing = Missing {
        owner: p.owner.clone(),
        what: p.what.clone(),
        chits: p.chits,
        chest: p.chest,
    };
    let e = world
        .spawn((
            Name::new("trace: missing"),
            Transform::from_translation(p.at),
            missing,
        ))
        .id();
    // A chest's gap is the chest (a raised lid, a look inside); a thing's, the place it lay.
    let of = if p.chest && world.get_entity(p.target).is_ok() {
        p.target
    } else {
        e
    };
    // A chest's top (its drawn size, else its scale), else where the thing lay.
    let at = match world.get::<Transform>(p.target).filter(|_| p.chest) {
        Some(t) => {
            let half = world
                .get::<crate::builder::FurnitureLook>(p.target)
                .map_or(t.scale.y, |f| f.size.y)
                * 0.5;
            t.translation + DVec3::Y * f64::from(half)
        }
        None => p.at,
    };
    world.entity_mut(e).insert(Trace {
        kind: TraceKind::Missing,
        of,
        at,
        made_h: now_h,
        found: false,
    });
}

/// Whether `finder` would know what went from gap `trace` (only those it was taken from).
pub fn knows_gap(world: &World, finder: Entity, trace: Entity) -> bool {
    world
        .get::<Missing>(trace)
        .is_some_and(|m| is_of(world, finder, &m.owner))
}

/// A gap gone: unnoticed (or noticed and left) for [`MISSING_H`].
pub fn gap_gone(world: &World, trace: Entity, t: &Trace, now_h: f64) -> bool {
    world.get::<Missing>(trace).is_none() || now_h - t.made_h > MISSING_H
}

/// What a gap was worth (chits).
fn worth(world: &World, m: &Missing) -> u64 {
    m.what
        .iter()
        .map(|(i, n)| u64::from(item_value(world, i)) * u64::from(*n))
        .sum::<u64>()
        + m.chits
}

/// `finder` of the household notices the gap `trace` (from [`crate::traces`]).
pub(crate) fn missed(world: &mut World, finder: Entity, trace: Entity, t: Trace) {
    let Some(m) = world.get::<Missing>(trace).cloned() else {
        return;
    };
    let mine = one_person(world, &m.owner, finder);
    let whose = if mine { "my" } else { "our" };
    let first = m.what.first().map(|(i, _)| lower(&item_name(world, i)));
    let line = match (m.chest, first) {
        (true, _) => format!("Someone's been at {whose} chest!"),
        (false, Some(what)) => format!("{}'s gone! {} {what}!", cap(whose), cap(whose)),
        (false, None) => "Someone's been here!".to_string(),
    };
    let speaker = name_of(world, finder);
    world.write_message(SpokenLine {
        mood: "angry".into(),
        ..SpokenLine::new(finder, speaker.clone(), line)
    });
    let value = worth(world, &m);
    world.write_message(StoryEvent {
        kind: "theft_found".into(),
        actor: Some(finder),
        target: Some(t.of),
        item: m.owner.clone(),
        amount: value as f64,
        ..Default::default()
    });
    let now_h = hours(world);
    {
        let mut word = world.get_resource_or_insert_with(StolenWord::default);
        word.goods.retain(|(_, _, until)| *until >= now_h);
        for (i, _) in &m.what {
            word.goods
                .push((i.clone(), m.owner.clone(), now_h + WORD_H));
        }
    }
    crate::watch::watchful(world, finder, "robbed");
    // The household sends for the watch, who comes to turn out pockets (blame.rs).
    let room = room_at(world, t.at).unwrap_or_default();
    let goods: Vec<String> = m.what.iter().map(|(i, _)| i.clone()).collect();
    if !goods.is_empty() {
        let chest = m.chest.then_some(t.of);
        crate::blame::send_for_the_watch(world, &m.owner, goods, t.at, chest, &room);
    }
    world
        .get_resource_or_insert_with(crate::bodies::Roused::default)
        .areas
        .push((t.at, now_h + crate::bodies::ROUSED_HOURS * 0.25));
    let near = hero(world)
        .and_then(|h| pos(world, h))
        .is_some_and(|p| p.distance(t.at) <= 60.0);
    if near {
        let names: Vec<String> = m
            .what
            .iter()
            .map(|(i, _)| lower(&item_name(world, i)))
            .collect();
        let text = if names.is_empty() {
            "They know they were robbed. Word goes to the watch.".to_string()
        } else {
            format!(
                "They know they were robbed. Word of the {} goes to the watch.",
                names.join(", ")
            )
        };
        let title = if m.chest {
            format!("{speaker} found the chest emptied")
        } else {
            format!("{speaker} missed what you took")
        };
        toast_near(world, ToastKind::Bad, "ui_search", &title, &text);
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------- known on you

/// How far a thing worn in `slot` is known (m), if it shows at all.
fn shows(slot: Slot) -> Option<f64> {
    match slot {
        Slot::Ring | Slot::Neck => None,
        Slot::MainHand | Slot::OffHand => Some(HELD_M),
        _ => Some(KNOW_M),
    }
}

/// The stolen things the hero wears or holds where they show: (item, owner, how far known).
pub fn showing(world: &World, h: Entity) -> Vec<(String, String, f64)> {
    let Some(b) = world.get::<Belongings>(h) else {
        return Vec::new();
    };
    b.stacks
        .iter()
        .filter_map(|s| {
            let reach = shows(s.worn?)?;
            Some((s.item.clone(), s.stolen_from.clone()?, reach))
        })
        .collect()
}

/// The household (and the watch, with word of it) know their things on the hero (`Update`).
fn known_on_you(world: &mut World) {
    let now = secs(world);
    {
        let mut o = world.resource_mut::<Owned>();
        if now < o.next_look {
            return;
        }
        o.next_look = now + LOOK_EVERY_S;
    }
    let Some(h) = hero(world) else { return };
    let things = showing(world, h);
    if things.is_empty() || crate::hide::unseen(world, h) {
        world.resource_mut::<Owned>().looking.clear();
        return;
    }
    let Some(me) = pos(world, h) else { return };
    let chest_high = me + DVec3::Y * 1.0;
    let vis = crate::sneak::visibility({
        let (d, s, l) = crate::sneak::lux_at(world, chest_high, h);
        d + s + l
    });
    let now_h = hours(world);
    let word = world
        .get_resource::<StolenWord>()
        .cloned()
        .unwrap_or_default();
    let folk: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &Transform, &ResidentState)>()
        .iter(world)
        .filter(|(_, _, s)| s.activity != Activity::Sleep)
        .map(|(e, t, _)| (e, t.translation))
        .collect();
    let mut seen_now: Vec<(Entity, String)> = Vec::new();
    for (e, at) in folk {
        if !crate::hearing::can_look(world, e) && world.get::<crate::hearing::Curious>(e).is_none()
        {
            continue;
        }
        if crate::bodies::body(world, e).is_some() || crate::bodies::hidden(world, e) {
            continue;
        }
        for (item, owner, reach) in &things {
            let own = is_of(world, e, owner);
            let heard =
                !own && crate::patrols::is_guard(world, e) && word.about(item, owner, now_h);
            if !own && !heard {
                continue;
            }
            let reach = if own { *reach } else { WATCH_KNOW_M };
            if at.distance(me) > reach
                || !crate::bodies::sees(world, e, h, chest_high, vis, reach / crate::bodies::FIND_M)
            {
                continue;
            }
            let key = (e, item.clone());
            let o = world.resource::<Owned>();
            if o.known.get(&key).is_some_and(|&k| now_h - k < AGAIN_H) {
                continue;
            }
            seen_now.push(key.clone());
            let mut o = world.resource_mut::<Owned>();
            let t = o.looking.entry(key).or_insert(0.0);
            *t += LOOK_EVERY_S as f32;
            if *t >= KNOW_S {
                known(world, e, h, item, owner, own);
                break;
            }
        }
    }
    world
        .resource_mut::<Owned>()
        .looking
        .retain(|k, _| seen_now.contains(k));
}

/// `who` knows `item` (stolen from `owner`) on the hero: says so and takes it for the theft.
pub(crate) fn known(world: &mut World, who: Entity, h: Entity, item: &str, owner: &str, own: bool) {
    let now_h = hours(world);
    {
        let mut o = world.resource_mut::<Owned>();
        let key = (who, item.to_string());
        o.looking.remove(&key);
        o.known.insert(key, now_h);
    }
    let what = lower(&item_name(world, item));
    let short = what.trim_start_matches("one ").to_string();
    let line = if own {
        let whose = if one_person(world, owner, who) {
            "my"
        } else {
            "our"
        };
        format!("That's {whose} {what}! Thief!")
    } else {
        format!(
            "Where did you come by that {short}? That's {}'s. Hold there!",
            engine_rpg::owner_words(owner)
        )
    };
    if let (Some(me), Some(at)) = (pos(world, h), pos(world, who))
        && let Some(q) = crate::alarm::facing_turn((me - at).as_vec3())
        && let Some(mut t) = world.get_mut::<Transform>(who)
    {
        t.rotation = q;
    }
    let speaker = name_of(world, who);
    world.write_message(SpokenLine {
        mood: "shout".into(),
        to: Some(h),
        ..SpokenLine::new(who, speaker.clone(), line)
    });
    let value = item_value(world, item);
    // As one who saw it taken: the law's hue, with them its witness.
    world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(h),
        target: Some(who),
        item: item.into(),
        amount: f64::from(value),
        ..Default::default()
    });
    world.write_message(StoryEvent {
        kind: "goods_known".into(),
        actor: Some(who),
        target: Some(h),
        item: item.into(),
        place: owner.into(),
        ..Default::default()
    });
    crate::watch::watchful(world, who, "goods");
    toast_near(
        world,
        ToastKind::Bad,
        "ui_lock",
        &format!("{speaker} knows the {short} on you"),
        &format!(
            "Stolen from {}: a thing is known by its owners.",
            engine_rpg::owner_words(owner)
        ),
    );
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Owned>()
        .init_resource::<StolenWord>()
        .save_resource::<StolenWord>()
        .add_systems(Update, (adopt, watch_hands, known_on_you).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::interior::RoomBox;
    use engine::world::{Interactor, MoveIntent};
    use engine_npc::days::Schedule;
    use serde_json::json;

    #[derive(Resource, Default)]
    struct Heard(Vec<StoryEvent>, Vec<SpokenLine>);

    fn hear(
        mut s: MessageReader<StoryEvent>,
        mut l: MessageReader<SpokenLine>,
        mut heard: ResMut<Heard>,
    ) {
        heard.0.extend(s.read().cloned());
        heard.1.extend(l.read().cloned());
    }

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.insert_resource(crate::stage::Site::default());
        app.insert_resource(crate::Phase::Play);
        app.init_resource::<crate::view::View>();
        app.init_resource::<Heard>();
        crate::traces::register(&mut app);
        register(&mut app);
        app.add_systems(PostUpdate, hear);
        // A lamp over it all, so that eyes see.
        app.world.spawn((
            PointLight {
                color: [1.0, 0.9, 0.8],
                intensity_lm: 40_000.0,
                range: 40.0,
                radius: 0.1,
            },
            Transform::from_xyz(0.0, 4.0, 0.0),
            GlobalTransform::from(Transform::from_xyz(0.0, 4.0, 0.0)),
        ));
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(30.0, 0.95, 30.0)),
                engine::world::physics::CharacterController::default(),
                engine_movement::player::PlayerControlled::default(),
                engine::world::animation::AnimationParams::default(),
                MoveIntent::default(),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "lamplighter",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    fn tick(app: &mut App, s: f32) {
        for _ in 0..(s * 20.0).ceil() as usize {
            app.update();
        }
    }

    fn put(app: &mut App, e: Entity, at: DVec3, face: Vec3) {
        if let Some(mut t) = app.world.get_mut::<Transform>(e) {
            t.translation = at;
            if let Some(q) = crate::alarm::facing_turn(face) {
                t.rotation = q;
            }
        }
    }

    /// The Marshes' house: a room 6 x 3 x 5 round the origin, its chest by the front wall.
    fn house(app: &mut App) -> Entity {
        app.world.spawn((
            Room {
                name: "westend.marsh".into(),
                boxes: vec![RoomBox {
                    center: Vec3::new(0.0, 1.5, 0.0),
                    half_extents: Vec3::new(3.0, 1.5, 2.5),
                }],
                ..Default::default()
            },
            Transform::IDENTITY,
            GlobalTransform::default(),
        ));
        app.world
            .spawn((
                Name::new("westend marsh chest"),
                Transform::from_xyz(-2.5, 0.25, 2.0).with_scale(Vec3::new(0.9, 0.5, 0.55)),
                ItemContainer {
                    seed: 11,
                    ..ItemContainer::with_loot("Chest", FARM_CHEST)
                },
            ))
            .id()
    }

    fn villager(
        app: &mut App,
        id: &str,
        name: &str,
        household: &str,
        at: DVec3,
        face: Vec3,
    ) -> Entity {
        let home = household.replace("household.", "westend.");
        let r = Resident::new(format!("npc.{id}"), Schedule::default())
            .of(household.to_string())
            .home(home);
        let mut st = ResidentState::default();
        st.activity = Activity::Work;
        let e = app
            .world
            .spawn((
                Name::new(name.to_string()),
                crate::people::Person { id: id.into() },
                r,
                st,
                Transform::from_translation(at),
            ))
            .id();
        put(app, e, at, face);
        e
    }

    #[test]
    fn a_chest_in_a_home_is_the_households_and_holds_their_good_coat() {
        let (mut app, _) = app();
        let chest = house(&mut app);
        // Nobody lives there yet: nobody's.
        tick(&mut app, 2.5);
        assert_eq!(app.world.get::<ItemContainer>(chest).unwrap().owner, None);
        villager(
            &mut app,
            "cobb",
            "Cobb Marsh",
            "household.marsh",
            DVec3::new(30.0, 0.0, 0.0),
            Vec3::Z,
        );
        tick(&mut app, 2.5);
        let c = app.world.get::<ItemContainer>(chest).unwrap().clone();
        assert_eq!(c.owner.as_deref(), Some("household.marsh"));
        assert_eq!(c.loot.as_deref(), Some(HOME_CHEST));
        assert_eq!(
            app.world.get::<Interactable>(chest).unwrap().verb,
            "Steal from Chest"
        );
        let rolled = engine_rpg::loot::roll(app.world.resource::<RpgRecords>(), HOME_CHEST, 1, 11);
        assert!(
            rolled.iter().any(|(i, _)| i == "good_coat"),
            "the household's one good coat: {rolled:?}"
        );
    }

    #[test]
    fn an_emptied_chest_is_noticed_by_its_household_only_and_word_goes_to_the_watch() {
        let (mut app, h) = app();
        let chest = house(&mut app);
        // A neighbour, looking straight at it, knows nothing of what it held.
        villager(
            &mut app,
            "wat",
            "Wat Saddler",
            "household.saddler",
            DVec3::new(-2.5, 0.0, -0.5),
            Vec3::Z,
        );
        let cobb = villager(
            &mut app,
            "cobb",
            "Cobb Marsh",
            "household.marsh",
            DVec3::new(40.0, 0.0, 0.0),
            Vec3::Z,
        );
        tick(&mut app, 2.5);
        put(&mut app, h, DVec3::new(-2.5, 0.95, 0.8), Vec3::Z);
        tick(&mut app, 0.2);
        app.world.write_message(Interact {
            actor: h,
            target: chest,
            from: DVec3::new(-2.5, 0.95, 0.8),
        });
        tick(&mut app, 0.5);
        let c = app.world.get::<ItemContainer>(chest).unwrap().clone();
        assert!(c.rolled && c.is_empty(), "taken: {c:?}");
        let coat = app
            .world
            .get::<Belongings>(h)
            .unwrap()
            .stacks
            .iter()
            .find(|s| s.item == "good_coat")
            .cloned()
            .expect("the coat");
        assert_eq!(coat.stolen_from.as_deref(), Some("household.marsh"));
        let gaps: Vec<(Trace, Missing)> = app
            .world
            .query::<(&Trace, &Missing)>()
            .iter(&app.world)
            .map(|(t, m)| (*t, m.clone()))
            .collect();
        assert_eq!(gaps.len(), 1, "{gaps:?}");
        assert!(gaps[0].1.chest && gaps[0].1.what.iter().any(|(i, _)| i == "good_coat"));
        // The hero goes; the neighbour has stood looking at it all along.
        put(&mut app, h, DVec3::new(60.0, 0.95, 60.0), Vec3::Z);
        tick(&mut app, 2.0);
        assert!(
            !app.world
                .resource::<Heard>()
                .0
                .iter()
                .any(|e| e.kind == "theft_found"),
            "only the household knows"
        );
        // Cobb comes home and looks at it.
        put(
            &mut app,
            cobb,
            DVec3::new(-1.0, 0.0, 0.0),
            Vec3::new(-1.5, 0.0, 2.0),
        );
        tick(&mut app, 1.5);
        let heard = app.world.resource::<Heard>();
        let found = heard
            .0
            .iter()
            .find(|e| e.kind == "theft_found")
            .expect("found");
        assert_eq!(found.actor, Some(cobb));
        assert_eq!(found.item, "household.marsh");
        assert!(found.amount >= 120.0, "the coat's worth: {}", found.amount);
        assert!(
            heard
                .1
                .iter()
                .any(|l| l.text == "Someone's been at our chest!"),
            "{:?}",
            heard.1
        );
        let now_h = hours(&app.world);
        assert!(
            app.world
                .resource::<StolenWord>()
                .about("good_coat", "household.marsh", now_h)
        );
    }

    #[test]
    fn the_household_knows_its_coat_on_the_hero_and_cries_thief() {
        let (mut app, h) = app();
        put(&mut app, h, DVec3::new(0.0, 0.95, 0.0), Vec3::NEG_Z);
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .stacks
            .push(engine_rpg::Stack {
                item: "good_coat".into(),
                worn: Some(Slot::Clothes),
                stolen_from: Some("household.marsh".into()),
                ..Default::default()
            });
        // Lark has her back to them; a stranger in front doesn't know the coat.
        let lark = villager(
            &mut app,
            "lark",
            "Lark Marsh",
            "household.marsh",
            DVec3::new(0.0, 0.0, -6.0),
            Vec3::NEG_Z,
        );
        villager(
            &mut app,
            "wat",
            "Wat Saddler",
            "household.saddler",
            DVec3::new(2.0, 0.0, -4.0),
            Vec3::new(-2.0, 0.0, 4.0),
        );
        tick(&mut app, 2.0);
        assert!(
            !app.world
                .resource::<Heard>()
                .0
                .iter()
                .any(|e| e.kind == "goods_known"),
            "unseen, or unknown"
        );
        // She turns round.
        put(&mut app, lark, DVec3::new(0.0, 0.0, -6.0), Vec3::Z);
        tick(&mut app, 1.5);
        let heard = app.world.resource::<Heard>();
        let known: Vec<&StoryEvent> = heard.0.iter().filter(|e| e.kind == "goods_known").collect();
        assert_eq!(known.len(), 1, "{known:?}");
        assert_eq!(
            (known[0].actor, known[0].item.as_str()),
            (Some(lark), "good_coat")
        );
        let crime = heard
            .0
            .iter()
            .find(|e| e.kind == "crime")
            .expect("the theft, witnessed");
        assert_eq!((crime.actor, crime.target), (Some(h), Some(lark)));
        assert!(
            heard
                .1
                .iter()
                .any(|l| l.text == "That's our one good coat! Thief!"),
            "{:?}",
            heard.1
        );
        // Once, not every look.
        tick(&mut app, 3.0);
        let again = app
            .world
            .resource::<Heard>()
            .0
            .iter()
            .filter(|e| e.kind == "goods_known")
            .count();
        assert_eq!(again, 1);
    }

    #[test]
    fn the_watch_knows_stolen_goods_only_once_word_of_them_is_about() {
        let (mut app, h) = app();
        put(&mut app, h, DVec3::new(0.0, 0.95, 0.0), Vec3::NEG_Z);
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .stacks
            .push(engine_rpg::Stack {
                item: "good_coat".into(),
                worn: Some(Slot::Clothes),
                stolen_from: Some("household.marsh".into()),
                ..Default::default()
            });
        let harl = villager(
            &mut app,
            "harl",
            "Harl Brand",
            "faction.village_watch",
            DVec3::new(0.0, 0.0, -3.5),
            Vec3::Z,
        );
        tick(&mut app, 2.0);
        assert!(
            !app.world
                .resource::<Heard>()
                .0
                .iter()
                .any(|e| e.kind == "goods_known")
        );
        let now_h = hours(&app.world);
        app.world.resource_mut::<StolenWord>().goods.push((
            "good_coat".into(),
            "household.marsh".into(),
            now_h + WORD_H,
        ));
        tick(&mut app, 1.5);
        let heard = app.world.resource::<Heard>();
        let known = heard
            .0
            .iter()
            .find(|e| e.kind == "goods_known")
            .expect("known by word of it");
        assert_eq!(known.actor, Some(harl));
        assert!(
            heard.1.iter().any(|l| l.text
                == "Where did you come by that good coat? That's the Marsh household's. Hold there!"),
            "{:?}",
            heard.1
        );
    }

    #[test]
    fn owners_are_said_in_words() {
        assert_eq!(
            engine_rpg::owner_words("household.marsh"),
            "the Marsh household"
        );
        assert_eq!(
            engine_rpg::owner_words("faction.village_watch"),
            "the village watch"
        );
        assert_eq!(engine_rpg::owner_words("npc.brannoc"), "Brannoc");
        assert_eq!(engine_rpg::owner_words("imke_dunmore"), "Imke Dunmore");
        assert_eq!(engine_rpg::owner_words("Halfbell"), "Halfbell");
    }
}
