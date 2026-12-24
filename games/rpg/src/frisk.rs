//! Searching the fallen (the wiki's Thievery, "Loot has weight, a look, an owner and a fence
//! value"; its Stealth, "Bodies and evidence").
//!
//! * **Purses.** Everyone who carries money wears it in a purse at the left hip (the
//!   animation's `purse_on_belt`, its round 85); it goes when the money does.
//! * **Searched.** E at the hips of someone lying dead or out cold: "Search Aldo Wren". The
//!   body is laid on its back ([`lay_on_back`]) and the hero kneels at its right hip
//!   ([`clip::FRISKER_AT`]) and pats it down (`pat_down` and `patted_down`,
//!   [`clip::PAT_DOWN_SECS`]): chest, under the coat, the hips, and the purse tugged off the
//!   belt at [`clip::PURSE_TAKEN_AT`]: their money is the hero's, the purse in the hero's hand
//!   till they stand. Then what they carry is on the screen ([`SEARCHED_SCREEN`]): Take each,
//!   or Take all. Walking off before the purse comes leaves it on them.
//! * **Whose.** A villager's things stay their household's (stolen from them, known by them,
//!   owned.rs), the watch's the watch's; a bandit's are nobody's ([`owner_of`]).
//! * **Seen at it.** Anyone awake who sees the hero kneeling over a body with a hand in its
//!   coat ([`SEEN_M`] in good light, less in the dark, as a body is seen) cries thief ("Robbing
//!   the dead! Thief!", "Hands off! Thief!"): the law's hue, with them its witness (a `crime`).
//! * **Coming to.** One searched while out cold misses the purse when they come to: "My purse!
//!   Someone's had my purse!" (story event `theft_found`, item their owner), and word of what
//!   was taken goes round the watch ([`crate::owned::StolenWord`]).
//!
//! Story event `searched_body` (actor the hero, target the body, item `dead` or `out_cold`,
//! amount the chits in the purse). As in Skyrim, where the dead are searched kneeling, and as
//! in Kingdom Come, where the purse is the first thing a thief's hand goes to.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger, Ragdoll};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::CharacterController;
use engine::world::{SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_anim::frisk::{HOLDING_PURSE, PURSE_ON_BELT};
use engine_rpg::{Belongings, RpgRecords, Slot};
use engine_ui::el::El;
use engine_ui::kit::meridian::Colors;
use engine_ui::node::Screen;
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Pick};
use engine_ui::text::{BOOK_FONT, TITLE_FONT};
use engine_ui::toast::{self, ToastKind};
use engine_ui::widgets;
use serde_json::{Value, json};

use crate::flow::hero;

/// The screen of what a searched body carries.
pub const SEARCHED_SCREEN: &str = "rpg_searched";
/// The hero gets this near a body's hips (m) to search it.
pub const REACH_M: f64 = 1.6;
/// Lying in a takedown's pose or limp, the hips are this far along from the root toward the
/// head (m, × height / 1.8; the coat-taking's chest is 1.1).
pub const HIPS_AHEAD: f32 = 0.6;
/// Walking this far from where the kneel began (m) before the purse comes leaves it on them.
const LEFT_M: f64 = 0.9;
/// Anyone awake who sees the hero at a body this far in good light (m, less in the dark)
/// cries thief.
pub const SEEN_M: f64 = 14.0;
/// How often the purses and the eyes are looked to (s).
const EVERY_S: f32 = 0.5;
/// The most rows on the screen.
const ROWS: usize = 8;

/// A body laid on its back to be searched or stripped: what was put by to lay it so (given
/// back when one out cold comes to).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct OnBack {
    controller: Option<CharacterController>,
    active: Option<bool>,
}

/// A body the hero has searched: its purse (chits) and the things taken from it, whose they
/// were, and whether its owner has missed them yet.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Searched {
    pub chits: u64,
    pub taken: Vec<String>,
    pub owner: Option<String>,
    pub missed: bool,
}

/// The hero patting a body down.
#[derive(Resource, Debug, Clone)]
pub struct Frisking {
    pub body: Entity,
    pub t: f32,
    /// Where the hero knelt (feet).
    at: DVec3,
    purse: bool,
    cried: bool,
}

/// What a searched body carries, on the screen.
#[derive(Resource, Debug, Clone)]
pub struct Rifling {
    pub body: Entity,
    pub name: String,
}

/// The prompt, at the hips of the body the hero can search.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct SearchReach {
    body: Option<Entity>,
}

/// The body the hero is patting down.
pub fn frisking(world: &World) -> Option<Entity> {
    world.get_resource::<Frisking>().map(|f| f.body)
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

/// The body's root and the way its head points (+X right, −Z ahead: the takedown poses lie
/// along −Z).
fn frame(world: &World, body: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(body)?;
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    Some((t.translation, f))
}

/// Where `body`'s hips are: at its root once on its back, else along toward its head.
pub fn hips(world: &World, body: Entity) -> Option<DVec3> {
    let (root, f) = frame(world, body)?;
    if world.get::<OnBack>(body).is_some() {
        return Some(root);
    }
    let k = crate::takedown::scale(world, body);
    Some(root + (f * HIPS_AHEAD * k).as_dvec3())
}

/// Whose a body's things are: a villager's household (`household.marsh`), the watch's, a
/// person's own; a bandit's or a beast's, nobody's.
pub fn owner_of(world: &World, body: Entity) -> Option<String> {
    let p = world.get::<crate::people::Person>(body)?;
    let def = world
        .get_resource::<crate::people::People>()
        .and_then(|people| people.0.get(&p.id).cloned());
    let Some(def) = def else {
        return Some(p.id.clone());
    };
    if def.faction == "bandit" || def.faction == "outlaw" {
        return None;
    }
    if crate::people::is_the_law(&def) {
        return Some("faction.village_watch".into());
    }
    if !def.household.is_empty() {
        return Some(def.household.clone());
    }
    Some(p.id.clone())
}

/// What would stop the hero kneeling now.
fn busy(world: &World) -> bool {
    frisking(world).is_some()
        || crate::strip::stripping(world).is_some()
        || crate::bodies::carrying(world).is_some()
        || crate::bodies::putting_away(world)
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::takedown::busy(world)
        || crate::above::busy(world)
        || crate::bell::busy(world)
}

/// Whether `body` lies where it can be searched: down, not hidden, carried or dragged, one of
/// the people (not a beast, not the hero), carrying something, not searched yet.
pub fn searchable(world: &World, body: Entity) -> bool {
    crate::bodies::body(world, body).is_some()
        && !crate::bodies::hidden(world, body)
        && crate::bodies::carrying(world) != Some(body)
        && crate::drag::dragging(world) != Some(body)
        && !crate::bearers::borne(world, body)
        && world.get::<Searched>(body).is_none()
        && world.get::<engine_npc::Animal>(body).is_none()
        && world.get::<crate::Hero>(body).is_none()
        && world.get::<Belongings>(body).is_some()
}

/// The nearest body the hero can search, its hips within [`REACH_M`].
pub fn reachable(world: &mut World, h: Entity) -> Option<Entity> {
    let me = feet(world, h)?;
    let all: Vec<Entity> = world
        .query_filtered::<Entity, With<Belongings>>()
        .iter(world)
        .collect();
    all.into_iter()
        .filter(|&e| e != h && searchable(world, e))
        .filter_map(|e| {
            let p = hips(world, e)?;
            let d = (p - me).with_y(0.0).length();
            (d <= REACH_M && (p.y - me.y).abs() < 1.2).then_some((d, e))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

/// Lays `body` on its back where its hips are, its head the way it lay (the animation's
/// `on_stretcher` pose, the frame its pat-down, its cloak-taking and its first aid are seen
/// from): its root moved to the hips and turned so the head lies toward +Z, its ragdoll let
/// go, its walking put by. Its root and turn.
pub fn lay_on_back(world: &mut World, body: Entity) -> Option<(DVec3, Quat)> {
    if world.get::<OnBack>(body).is_some() {
        let t = world.get::<Transform>(body)?;
        return Some((t.translation, t.rotation));
    }
    let at = hips(world, body)?;
    let (_, f) = frame(world, body)?;
    let turn = crate::alarm::facing_turn(-f).unwrap_or_default();
    let mut e = world.entity_mut(body);
    let controller = e.take::<CharacterController>();
    let active = e.get_mut::<engine_npc::Npc>().map(|mut n| {
        let was = n.active;
        n.active = false;
        was
    });
    if let Some(mut r) = e.get_mut::<Ragdoll>() {
        r.weight = 0.0;
    }
    let t = Transform::from_translation(at).with_rotation(turn);
    e.insert((t, GlobalTransform::from(t), OnBack { controller, active }));
    trigger(world, body, clip::ON_STRETCHER);
    Some((at, turn))
}

/// One laid on its back who is up again (come to): its walking given back.
fn back_up(world: &mut World) {
    let up: Vec<(Entity, OnBack)> = world
        .query::<(Entity, &OnBack)>()
        .iter(world)
        .map(|(e, o)| (e, *o))
        .collect();
    for (e, o) in up {
        if crate::bodies::body(world, e).is_some() {
            continue;
        }
        let mut ent = world.entity_mut(e);
        ent.remove::<OnBack>();
        if let Some(c) = o.controller {
            ent.insert(c);
        }
        if let (Some(was), Some(mut n)) = (o.active, ent.get_mut::<engine_npc::Npc>()) {
            n.active = was;
        }
    }
}

/// The hero kneels at `body`'s right hip and starts patting it down. False if it can't be.
pub fn begin(world: &mut World, body: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    if busy(world) || !searchable(world, body) {
        return false;
    }
    let Some((root, turn)) = lay_on_back(world, body) else {
        return false;
    };
    let k = crate::takedown::scale(world, h);
    let at = root + (turn * (clip::FRISKER_AT * k)).as_dvec3();
    let face = turn * Quat::from_rotation_y(clip::FRISK_TURN.to_radians()) * Vec3::NEG_Z;
    crate::flow::place_hero(world, h, at, face);
    trigger(world, h, clip::PAT_DOWN);
    trigger(world, body, clip::PATTED_DOWN);
    world.insert_resource(Frisking {
        body,
        t: 0.0,
        at,
        purse: false,
        cried: false,
    });
    true
}

/// Ends a pat-down where it is: the purse out of the hand.
fn done(world: &mut World) {
    world.remove_resource::<Frisking>();
    if let Some(h) = hero(world) {
        param(world, h, HOLDING_PURSE, 0.0);
    }
}

/// The purse off `body`'s belt: their money the hero's. The chits.
pub fn take_purse(world: &mut World, h: Entity, body: Entity) -> u64 {
    let chits = world.get::<Belongings>(body).map_or(0, |b| b.chits);
    if let Some(mut b) = world.get_mut::<Belongings>(body) {
        b.chits = 0;
        b.dirty = true;
    }
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.chits += chits;
        b.dirty = true;
    }
    param(world, body, PURSE_ON_BELT, 0.0);
    if chits > 0 {
        param(world, h, HOLDING_PURSE, 1.0);
    }
    let owner = owner_of(world, body);
    let how = crate::bodies::body(world, body).unwrap_or("dead");
    world.entity_mut(body).insert(Searched {
        chits,
        taken: Vec::new(),
        owner,
        missed: how == "dead",
    });
    world.write_message(StoryEvent {
        kind: "searched_body".into(),
        actor: Some(h),
        target: Some(body),
        item: how.into(),
        amount: chits as f64,
        ..Default::default()
    });
    if world.contains_resource::<engine_ui::Theme>() {
        let name = name_of(world, body);
        let (title, text) = if chits > 0 {
            (
                format!("{name}'s purse"),
                engine_rpg::items::money_text(chits),
            )
        } else {
            (format!("{name}'s purse"), "Empty.".to_string())
        };
        toast::notify(world, ToastKind::Info, "coins", &title, &text, 4.0);
    }
    chits
}

/// What `body` carries that the hero can take: loose things and what is in its hands, one row
/// per stack (not its clothes or armour: the coat comes off another way, strip.rs).
pub fn on_them(world: &World, body: Entity) -> Vec<(usize, String, u32)> {
    let Some(b) = world.get::<Belongings>(body) else {
        return Vec::new();
    };
    b.stacks
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.worn, None | Some(Slot::MainHand | Slot::OffHand)))
        .map(|(i, s)| (i, s.item.clone(), s.count))
        .collect()
}

/// Takes the `item` stacks off `body` into the hero's pack: their owner's still (stolen from
/// them) unless nobody's. How many.
pub fn take(world: &mut World, h: Entity, body: Entity, item: &str) -> u32 {
    let owner = world
        .get::<Searched>(body)
        .map_or_else(|| owner_of(world, body), |s| s.owner.clone());
    let moved: Vec<engine_rpg::Stack> = {
        let Some(mut b) = world.get_mut::<Belongings>(body) else {
            return 0;
        };
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.stacks.len() {
            let s = &b.stacks[i];
            if s.item == item && matches!(s.worn, None | Some(Slot::MainHand | Slot::OffHand)) {
                out.push(b.stacks.remove(i));
            } else {
                i += 1;
            }
        }
        b.dirty = true;
        out
    };
    let n: u32 = moved.iter().map(|s| s.count).sum();
    if n == 0 {
        return 0;
    }
    if let Some(mut bag) = world.get_mut::<Belongings>(h) {
        for mut s in moved {
            s.worn = None;
            if s.stolen_from.is_none() {
                s.stolen_from = owner.clone();
            }
            match bag.stacks.iter_mut().find(|x| {
                x.item == s.item
                    && x.worn.is_none()
                    && x.stolen_from == s.stolen_from
                    && x.quality == s.quality
                    && x.enchant.is_none()
                    && s.enchant.is_none()
                    && (x.condition - s.condition).abs() < 1e-3
            }) {
                Some(x) => x.count += s.count,
                None => bag.stacks.push(s),
            }
        }
        bag.dirty = true;
    }
    if let Some(mut s) = world.get_mut::<Searched>(body) {
        s.taken.push(item.to_string());
    }
    n
}

/// Whoever awake sees the hero at `body` cries thief: the law's hue, with them its witness.
/// Who did.
fn eyes_on(world: &mut World, h: Entity, body: Entity) -> Option<Entity> {
    let me = world.get::<Transform>(h)?.translation;
    let vis = crate::sneak::light_on(world, h);
    let near: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform), With<crate::people::Person>>()
        .iter(world)
        .filter(|(e, t)| *e != body && *e != h && t.translation.distance(me) <= SEEN_M * 1.5)
        .map(|(e, _)| e)
        .collect();
    let who = near.into_iter().find(|&e| {
        crate::bodies::body(world, e).is_none()
            && !crate::bodies::hidden(world, e)
            && crate::hearing::can_look(world, e)
            && crate::bodies::sees(world, e, h, me, vis, SEEN_M / crate::bodies::FIND_M)
    })?;
    let dead = crate::bodies::body(world, body) == Some("dead");
    let line = if dead {
        "Robbing the dead! Thief!"
    } else {
        "Hands off! Thief!"
    };
    let speaker = name_of(world, who);
    world.write_message(SpokenLine {
        mood: "shout".into(),
        to: Some(h),
        ..SpokenLine::new(who, speaker.clone(), line)
    });
    world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(h),
        target: Some(who),
        item: "robbing_the_fallen".into(),
        amount: world.get::<Belongings>(body).map_or(0, |b| b.chits) as f64 + 5.0,
        ..Default::default()
    });
    crate::watch::watchful(world, who, "robbed");
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(
            world,
            ToastKind::Bad,
            "ui_search",
            &format!("{speaker} saw you at the body"),
            "Seen with your hand in their coat: the hue is up.",
            4.5,
        );
    }
    Some(who)
}

/// Kneeling, the purse coming off, the screen of what they carry (`Update`).
fn frisk(world: &mut World, mut look: Local<f32>) {
    let Some(mut f) = world.get_resource::<Frisking>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        done(world);
        return;
    };
    let gone = world.get_entity(f.body).is_err()
        || crate::bodies::body(world, f.body).is_none()
        || feet(world, h).is_none_or(|p| (p - f.at).with_y(0.0).length() > LEFT_M);
    if gone && !f.purse {
        done(world);
        return;
    }
    let dt = world.resource::<Time>().delta_secs();
    f.t += dt;
    *look -= dt;
    if !f.cried && *look <= 0.0 {
        *look = EVERY_S;
        f.cried = eyes_on(world, h, f.body).is_some();
    }
    if !f.purse && f.t >= clip::PURSE_TAKEN_AT {
        f.purse = true;
        take_purse(world, h, f.body);
    }
    if f.t >= clip::PAT_DOWN_SECS {
        let body = f.body;
        done(world);
        if !on_them(world, body).is_empty() && world.contains_resource::<ScreenRegistry>() {
            let _ = open(world, body);
        }
        return;
    }
    world.insert_resource(f);
}

/// Everyone who carries money wears a purse at the belt; none when it's gone (`Update`).
fn purses(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S * 2.0;
    let all: Vec<(Entity, bool, f32)> = world
        .query_filtered::<(Entity, &Belongings, Option<&AnimationParams>), With<crate::people::Person>>()
        .iter(world)
        .map(|(e, b, p)| (e, b.chits > 0, p.map_or(0.0, |p| p.get(PURSE_ON_BELT))))
        .collect();
    for (e, has, on) in all {
        let want = if has { 1.0 } else { 0.0 };
        if on != want {
            param(world, e, PURSE_ON_BELT, want);
        }
    }
}

/// One searched while out cold misses the purse when they come to; word of what went goes to
/// the watch (`Update`).
fn came_to(world: &mut World) {
    let up: Vec<(Entity, Searched)> = world
        .query::<(Entity, &Searched)>()
        .iter(world)
        .filter(|(_, s)| !s.missed)
        .map(|(e, s)| (e, s.clone()))
        .collect();
    for (e, s) in up {
        if crate::bodies::body(world, e).is_some() {
            continue;
        }
        if let Some(mut x) = world.get_mut::<Searched>(e) {
            x.missed = true;
        }
        if s.chits == 0 && s.taken.is_empty() {
            continue;
        }
        let speaker = name_of(world, e);
        let line = if s.chits > 0 {
            "My purse! Someone's had my purse!"
        } else {
            "My things! Someone's been through my things!"
        };
        world.write_message(SpokenLine {
            mood: "angry".into(),
            ..SpokenLine::new(e, speaker, line)
        });
        let owner = s.owner.clone().unwrap_or_default();
        world.write_message(StoryEvent {
            kind: "theft_found".into(),
            actor: Some(e),
            target: Some(e),
            item: owner.clone(),
            amount: s.chits as f64,
            ..Default::default()
        });
        if !owner.is_empty() && !s.taken.is_empty() {
            let now_h = hours(world);
            let mut word = world.get_resource_or_insert_with(crate::owned::StolenWord::default);
            word.goods.retain(|(_, _, until)| *until >= now_h);
            for i in &s.taken {
                word.goods
                    .push((i.clone(), owner.clone(), now_h + crate::owned::WORD_H));
            }
        }
        crate::watch::watchful(world, e, "robbed");
    }
}

/// The prompt at the hips of a body the hero can search (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let now = if busy(world) {
        SearchReach::default()
    } else {
        SearchReach {
            body: reachable(world, h),
        }
    };
    let reach = {
        let mut q = world.query::<(Entity, &SearchReach)>();
        q.iter(world).next().map(|(e, r)| (e, *r))
    };
    let (re, was) = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("search body"),
                    SearchReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Search".into(),
                        reach_m: 2.0,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, SearchReach::default())
        }
    };
    if now != was {
        let verb = now.body.map(|b| format!("Search {}", name_of(world, b)));
        if let Some(mut i) = world.get_mut::<Interactable>(re) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(re).insert(now);
    }
    if let Some(p) = now.body.and_then(|b| hips(world, b)) {
        let t = Transform::from_translation(p + DVec3::Y * 0.2);
        world.entity_mut(re).insert((t, GlobalTransform::from(t)));
    }
}

/// E at the prompt (`Update`).
fn use_search(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        if let Some(b) = world.get::<SearchReach>(u.target).and_then(|r| r.body) {
            begin(world, b);
        }
    }
}

/// Puts what `body` carries on the screen.
pub fn open(world: &mut World, body: Entity) -> Result<(), String> {
    let name = name_of(world, body);
    world.insert_resource(Rifling { body, name });
    if let Some(e) = screens::find_screen(world, SEARCHED_SCREEN) {
        screens::close_screen(world, e, true);
    }
    screens::show(world, SEARCHED_SCREEN, &json!({})).map(|_| ())
}

/// Take from the body on the screen (`rpg.searched.take:<item>`, `all` for everything).
pub fn take_on_screen(world: &mut World, item: &str) -> Result<(), String> {
    let r = world
        .get_resource::<Rifling>()
        .cloned()
        .ok_or("no body open")?;
    let h = hero(world).ok_or("no player")?;
    let items: Vec<String> = if item == "all" {
        let mut v: Vec<String> = on_them(world, r.body)
            .into_iter()
            .map(|(_, i, _)| i)
            .collect();
        v.sort();
        v.dedup();
        v
    } else {
        vec![item.to_string()]
    };
    let mut got = Vec::new();
    for i in items {
        let n = take(world, h, r.body, &i);
        if n > 0 {
            got.push((i, n));
        }
    }
    if world.contains_resource::<engine_ui::Theme>() && !got.is_empty() {
        let names: Vec<String> = got
            .iter()
            .map(|(i, n)| {
                let name = item_name(world, i);
                if *n > 1 {
                    format!("{name} ×{n}")
                } else {
                    name
                }
            })
            .collect();
        let owner = world.get::<Searched>(r.body).and_then(|s| s.owner.clone());
        let text = match owner {
            Some(o) => format!(
                "Still {}'s: known to them on you.",
                engine_rpg::owner_words(&o)
            ),
            None => "Nobody's now.".to_string(),
        };
        toast::notify(
            world,
            ToastKind::Info,
            "gilt_character",
            &names.join(", "),
            &text,
            4.0,
        );
    }
    if let Some(e) = screens::find_screen(world, SEARCHED_SCREEN) {
        screens::close_screen(world, e, true);
    }
    if on_them(world, r.body).is_empty() {
        world.remove_resource::<Rifling>();
        Ok(())
    } else {
        screens::show(world, SEARCHED_SCREEN, &json!({})).map(|_| ())
    }
}

fn item_name(world: &World, item: &str) -> String {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item))
        .map_or(item.replace('_', " "), |d| d.name.clone())
}

/// One thing on the body: its icon, name and count, whose, its weight, Take.
fn row(world: &World, r: &Rifling, item: &str, count: u32) -> El {
    let records = world.resource::<RpgRecords>();
    let def = records.items.get(item);
    let icon = def.map_or("backpack", crate::mirror::icon_for);
    let name = item_name(world, item);
    let name = if count > 1 {
        format!("{name} ×{count}")
    } else {
        name
    };
    let kg = def.map_or(0.0, |d| d.weight_kg) * count as f32;
    let whose = world
        .get::<Searched>(r.body)
        .and_then(|s| s.owner.clone())
        .or_else(|| owner_of(world, r.body))
        .map_or("nobody's  ·  yours to keep".to_string(), |o| {
            format!("{}'s  ·  stolen if taken", engine_rpg::owner_words(&o))
        });
    El::new()
        .class("row m_tile")
        .with_style(|s| {
            s.width(560.0)
                .gap(14.0)
                .padding([10.0, 14.0, 10.0, 14.0])
                .align_items(Align::Center)
        })
        .child(
            El::icon(icon)
                .with_style(|s| s.size(34.0, 34.0))
                .pick_ignore(),
        )
        .child(
            El::new()
                .class("col")
                .with_style(|s| s.grow(1.0).gap(2.0))
                .child(
                    El::text(name)
                        .text_style(|t| t.bold().nowrap())
                        .with_style(|s| {
                            s.font_size(19.0)
                                .font_family(BOOK_FONT)
                                .color(engine_ui::gilt::ivory())
                        })
                        .pick_ignore(),
                )
                .child(
                    El::text(format!("{whose}  ·  {kg:.1} kg"))
                        .text_style(|t| t.nowrap())
                        .with_style(|s| s.font_size(13.0).color(Colors::text_dim()))
                        .pick_ignore(),
                ),
        )
        .child(
            El::new()
                .class("m_button_dark")
                .id(format!("take_{item}"))
                .on_click(format!("rpg.searched.take:{item}"))
                .focusable(true)
                .child(
                    El::text("Take")
                        .text_style(|t| t.semibold().nowrap())
                        .pick_ignore(),
                ),
        )
}

fn searched_content(world: &World, r: &Rifling) -> El {
    let how = match crate::bodies::body(world, r.body) {
        Some("dead") => "DEAD",
        Some(_) => "OUT COLD",
        None => "SEARCHED",
    };
    let purse = world.get::<Searched>(r.body).map_or(0, |s| s.chits);
    let purse_line = if purse > 0 {
        format!(
            "Their purse is in your hand: {}",
            engine_rpg::items::money_text(purse)
        )
    } else {
        "No money on them.".to_string()
    };
    let mut rows = El::new().class("col").with_style(|s| s.gap(8.0));
    let list = on_them(world, r.body);
    for (_, item, count) in list.iter().take(ROWS) {
        rows = rows.child(row(world, r, item, *count));
    }
    let plate = engine_ui::kit::meridian::plate()
        .class("col")
        .with_style(|s| {
            s.padding([26.0, 32.0, 26.0, 32.0])
                .gap(6.0)
                .align_items(Align::Center)
        })
        .child(
            El::text(how)
                .text_style(|t| t.nowrap().caps(0.3).shadow())
                .with_style(|s| {
                    s.font_size(13.0)
                        .font_family(BOOK_FONT)
                        .color(engine_ui::gilt::gold_light())
                })
                .pick_ignore(),
        )
        .child(
            El::text(r.name.clone())
                .text_style(|t| t.bold().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(34.0)
                        .font_family(TITLE_FONT)
                        .color(engine_ui::color::Color::hex(0xf2e2b6))
                })
                .pick_ignore(),
        )
        .child(
            El::text(purse_line)
                .text_style(|t| t.italic().nowrap().shadow())
                .with_style(|s| {
                    s.font_size(17.0)
                        .font_family(BOOK_FONT)
                        .color(engine_ui::gilt::tan())
                })
                .pick_ignore(),
        )
        .child(
            El::icon("gilt_flourish")
                .with_style(|s| s.size(320.0, 40.0).margin([0.0, 0.0, 8.0, 0.0]))
                .pick_ignore(),
        )
        .child(rows)
        .child(
            El::new()
                .class("m_button_dark")
                .id("take_all")
                .on_click("rpg.searched.take:all")
                .focusable(true)
                .with_style(|s| s.margin([10.0, 0.0, 0.0, 0.0]))
                .child(
                    El::text("Take all")
                        .text_style(|t| t.semibold().nowrap())
                        .pick_ignore(),
                ),
        );
    El::new()
        .with_style(|s| {
            s.fill_parent()
                .column()
                .center()
                .gap(14.0)
                .pick(Pick::Ignore)
        })
        .child(El::new().with_style(|_| widgets::scrim(0.6)))
        .child(plate)
        // On a smoked strip, so the hint reads over a bright floor or bed.
        .child(
            El::new()
                .with_style(|s| {
                    s.padding([6.0, 14.0])
                        .background(engine_ui::style::Fill::Solid(
                            engine_ui::color::Color::hexa(0x0b0906d8),
                        ))
                        .radius(4.0)
                        .pick(Pick::Ignore)
                })
                .child(widgets::key_hint("Esc", "", "Leave the rest")),
        )
}

/// `rpg_searched {}` (the body in [`Rifling`]).
pub fn build_searched_screen(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let r = world
        .get_resource::<Rifling>()
        .cloned()
        .ok_or("no body open")?;
    let content = searched_content(world, &r);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: SEARCHED_SCREEN.into(),
            modal: true,
            layer: 22,
            closable: true,
            ..Default::default()
        },
        &El::new().class("screen").child(content),
    )?;
    sp.root.ok_or_else(|| "the searched screen is empty".into())
}

pub fn register(app: &mut App) {
    if let Some(mut reg) = app.world.get_resource_mut::<ScreenRegistry>() {
        reg.add(
            SEARCHED_SCREEN,
            "A searched body: whether dead or out cold, its purse, and what it carries, Take \
             each or Take all; whose each thing stays.",
            "{}",
            build_searched_screen,
        );
    }
    app.add_systems(
        Update,
        (offer, use_search, frisk, purses, came_to, back_up).chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app() -> App {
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
        crate::lids::register(&mut app);
        crate::takedown::register(&mut app);
        crate::searches::register(&mut app);
        crate::watch::register(&mut app);
        crate::bodies::register(&mut app);
        crate::owned::register(&mut app);
        register(&mut app);
        app
    }

    fn hero_at(app: &mut App, feet: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Belongings::default(),
                Transform::from_translation(feet + DVec3::Y * 0.95),
            ))
            .id()
    }

    /// Ostrow the farmer out cold on his face (the head toward −Z), his purse and his hatchet
    /// on him.
    fn ostrow_down(app: &mut App) -> Entity {
        let mut b = Belongings {
            chits: 18,
            ..Default::default()
        };
        {
            let records = app.world.resource::<RpgRecords>().clone();
            b.add(&records, "hatchet", 1, None).unwrap();
            b.add(&records, "apple", 2, None).unwrap();
        }
        let v = app
            .world
            .spawn((
                Name::new("Ostrow"),
                Transform::default(),
                engine_rpg::Vitals::default(),
                engine_npc::NpcBrain::default(),
                crate::people::Person {
                    id: "ostrow".into(),
                },
                b,
            ))
            .id();
        let brew = engine_rpg::takedowns::brew("takedown.knockout").unwrap();
        engine_rpg::potions::give(
            &mut app.world,
            v,
            &brew,
            engine_rpg::Quality::Common,
            None,
            0.0,
        );
        app.world.entity_mut(v).insert(crate::takedown::TakenDown {
            how: engine_rpg::takedowns::How::Knockout,
            lying: true,
            in_bed: false,
            order: None,
            cold: true,
        });
        let people = crate::people::records(&mut app.world);
        app.world.insert_resource(people);
        app.update_n(3);
        v
    }

    /// E at the hips: the body laid on its back where its hips were, the hero knelt at its
    /// right hip; the purse comes at the tug, its money the hero's; what he carries is taken,
    /// still his household's. Coming to, he misses it, and word of it goes to the watch.
    #[test]
    fn a_body_is_patted_down_and_its_purse_and_things_taken() {
        let mut app = app();
        let v = ostrow_down(&mut app);
        assert_eq!(
            app.world
                .get::<AnimationParams>(v)
                .map(|p| p.get(PURSE_ON_BELT)),
            Some(1.0),
            "a purse at the belt"
        );
        let h = hero_at(&mut app, DVec3::new(0.6, 0.0, -0.4));
        app.update_n(2);
        assert_eq!(reachable(&mut app.world, h), Some(v));
        assert_eq!(owner_of(&app.world, v).as_deref(), Some("household.ostrow"));
        assert!(begin(&mut app.world, v));
        // On his back where his hips were (0.6 along −Z), his head the way it lay.
        let t = *app.world.get::<Transform>(v).unwrap();
        assert!(t.translation.distance(DVec3::new(0.0, 0.0, -0.6)) < 0.01);
        let head = t.rotation * Vec3::Z;
        assert!(head.dot(Vec3::NEG_Z) > 0.99, "{head}");
        assert!(app.world.get::<OnBack>(v).is_some());
        // Knelt at his right hip.
        let at = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        let want = t.translation + (t.rotation * clip::FRISKER_AT).as_dvec3();
        assert!(at.distance(want) < 0.05, "{at} not {want}");
        app.update_n((clip::PURSE_TAKEN_AT / 0.05) as usize + 2);
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 18);
        assert_eq!(app.world.get::<Belongings>(v).unwrap().chits, 0);
        assert_eq!(
            app.world
                .get::<AnimationParams>(h)
                .unwrap()
                .get(HOLDING_PURSE),
            1.0
        );
        app.update_n(((clip::PAT_DOWN_SECS - clip::PURSE_TAKEN_AT) / 0.05) as usize + 2);
        assert!(frisking(&app.world).is_none());
        assert_eq!(
            app.world
                .get::<AnimationParams>(h)
                .unwrap()
                .get(HOLDING_PURSE),
            0.0,
            "stowed as they stand"
        );
        assert!(!searchable(&app.world, v), "only once");
        assert_eq!(on_them(&app.world, v).len(), 2);
        assert_eq!(take(&mut app.world, h, v, "hatchet"), 1);
        assert_eq!(take(&mut app.world, h, v, "apple"), 2);
        let bag = app.world.get::<Belongings>(h).unwrap();
        let hatchet = bag.stacks.iter().find(|s| s.item == "hatchet").unwrap();
        assert_eq!(hatchet.stolen_from.as_deref(), Some("household.ostrow"));
        assert!(on_them(&app.world, v).is_empty());
        // He comes to: the purse missed, the hatchet's word gone round.
        engine_rpg::potions::end(&mut app.world, v, "out_cold");
        app.world
            .entity_mut(v)
            .remove::<crate::takedown::TakenDown>();
        app.update_n(3);
        assert!(app.world.get::<Searched>(v).unwrap().missed);
        let now = hours(&app.world);
        assert!(app.world.resource::<crate::owned::StolenWord>().about(
            "hatchet",
            "household.ostrow",
            now
        ));
        assert!(app.world.get::<OnBack>(v).is_none(), "up again");
    }

    /// Walking off before the tug leaves the purse on them.
    #[test]
    fn walking_off_leaves_the_purse() {
        let mut app = app();
        let v = ostrow_down(&mut app);
        let h = hero_at(&mut app, DVec3::new(0.6, 0.0, -0.4));
        app.update_n(2);
        assert!(begin(&mut app.world, v));
        app.update_n(20);
        crate::flow::place_hero(&mut app.world, h, DVec3::new(4.0, 0.0, 0.0), Vec3::X);
        app.update_n(2);
        assert!(frisking(&app.world).is_none());
        assert_eq!(app.world.get::<Belongings>(v).unwrap().chits, 18);
        assert!(searchable(&app.world, v), "can be searched again");
    }
}
