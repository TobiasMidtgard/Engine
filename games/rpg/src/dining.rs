//! Sitting down, and a meal at a table (round 50, with the animation's meal at a table, its
//! round 93).
//!
//! * **A seat.** Before a free chair or bench place (a `UseSpot` of kind `Chair`, the places
//!   the villagers sit on), E sits the hero down on it: "Sit", or "Sit at the table" where a
//!   table stands in front. The hero is put on the place and sits (the animation's `sit`:
//!   sit_down, then seated), at a table with the forearms laid on it (`at_table`). The move
//!   keys, or E on "Get up", stand them up again (sit_up), a step back from the table.
//! * **At the inn.** Sat at a table in the tavern's common room with one of the house about
//!   (the innkeepers' household, awake, in the house), "Order stew and ale" pays
//!   [`MEAL_CHITS`] (for each at the table): the server comes over from the bar, sets a bowl of
//!   stew and a tankard of ale in front of each, says so and goes back to work. The hero's
//!   meal is theirs to eat (a Hunter's stew and a bottle of ale in the pack). Away from the
//!   inn, a meal in the pack is eaten out of a bowl the same way: "Eat your fish soup". At a
//!   household's supper out of doors the household sets a bowl of its pottage before the
//!   hero ("Eat the pottage", suppers.rs).
//! * **Eating and drinking.** "Eat the stew": spoonfuls from the bowl (eat, the spoon in the
//!   hand) and the stew is gone (the item used: health and stamina back, well fed). "Drink
//!   your ale": the tankard up to the lips (drink_seated; the one on the table hidden while it
//!   is in the hand), [`SIPS`] to a tankard.
//! * **Company.** A companion following the hero takes the place across the table when the
//!   hero sits at one: it walks there and sits (NPC AI's companion lets go of it while it sits
//!   and has it back when it stands). Their meal comes with the hero's and they eat and drink
//!   along. "Drink to Vessa Thorn": both raise their tankards, clink them over the middle of
//!   the table and drink (toast_seated, together); once a sitting it warms them to the hero
//!   (approval).
//! * **The village at table.** Anyone sat at a table by their day (the tavern's evening
//!   drinkers, a family at its supper) lays their forearms on it, has a tankard in front of
//!   them (and a bowl at meal hours), and now and then drinks or eats.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::render::{MeshRenderer, Shape, StandardMaterial};
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::Indoors;
use engine::world::physics::CharacterController;
use engine::world::{GameClock, MoveIntent, SpokenLine, SpotKind, SpotTaken, StoryEvent, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_anim::dining::TANKARD_IN_HAND;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::companion::Companion;
use engine_npc::{NpcBrain, NpcOrder};
use engine_rpg::Belongings;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;
use showcase::furniture::Kind;

use crate::builder::FurnitureLook;
use crate::flow::hero;

/// A free seat this near the hero's feet, and not behind them, is offered (m).
pub const SIT_REACH_M: f64 = 1.5;
/// Getting up takes this long before the hero walks again (the animation's sit_up, s).
pub const UP_S: f32 = 1.1;
/// A bowl of stew and a tankard of ale at the inn, chits (for each at the table).
pub const MEAL_CHITS: u64 = 12;
/// Drinks to a tankard.
pub const SIPS: u8 = 3;
/// The inn's meal: what the hero is given and eats.
pub const STEW: &str = "hunters_stew";
pub const ALE: &str = "ale";
/// Meals out of the pack that are eaten from a bowl (sat at a table away from the inn).
const BOWL_MEALS: [&str; 6] = [
    STEW,
    "fish_soup",
    "goat_and_barley",
    "porridge",
    "crab_boil",
    crate::suppers::POTTAGE,
];
/// Where the places across a table are: the animation's table, its near edges
/// [`clip::TABLE_NEAR`] ahead of each (m), give or take [`ACROSS_SLACK_M`].
pub const ACROSS_M: f64 = (clip::TABLE_DEPTH + 2.0 * clip::TABLE_NEAR) as f64;
const ACROSS_SLACK_M: f64 = 0.3;
/// What stands in front of one sat at a table, in their frame (ahead, right; m): the bowl a
/// little further in than the animation's spoon reaches for, the tankard by the right hand.
const BOWL_AHEAD: f32 = 0.16;
const TANKARD_AHEAD: f32 = 0.13;
const TANKARD_RIGHT: f32 = 0.25;
/// A bowl's radius and how far down in it the stew lies (m).
const BOWL_R: f32 = 0.07;
const STEW_UP: f32 = 0.036;
/// The server comes to the table; set down a moment after getting there, or after this long
/// anyway (s).
pub const SERVE_S: f32 = 14.0;
const SET_DOWN_S: f32 = 1.2;
const SERVER_AT_M: f64 = 0.7;
/// The server stays at the table this long once the meal is down (s).
const LINGER_S: f32 = 3.0;
/// The companion walks to the place across; put there when this near, or after this long
/// (m, s).
const JOIN_M: f64 = 0.45;
pub const JOIN_S: f32 = 10.0;
/// The move keys stand the hero up only once sat this long (s).
const SETTLE_S: f32 = 1.0;
/// A companion goes with the hero to a table from this far (m).
const COMPANY_M: f64 = 15.0;
/// A companion eats or drinks this long after the hero (s).
const ALONG_S: f32 = 0.7;
/// What a toast warms a companion to the hero (approval), once a sitting.
pub const TOAST_APPROVAL: i32 = 3;
/// The village at table: a drink every so often (s, between these), looked for this often.
const VILLAGE_EVERY_S: [f32; 2] = [9.0, 24.0];
const LOOK_EVERY_S: f32 = 0.5;
/// When the village has a bowl in front of it at table (hours of the day).
const MEAL_HOURS: [(f64, f64); 3] = [(7.0, 9.0), (12.0, 13.5), (18.0, 20.5)];
/// The bowl and tankard left on the table go after this long (s).
const LEFTOVER_S: f32 = 90.0;
const STEW_COLOUR: u32 = 0x6b3f1e;

/// One sat down by this module: the hero, a companion across the table, or one of the village
/// the game sat down (a tour's drinkers).
#[derive(Component, Debug, Clone)]
pub struct Seated {
    pub spot: Entity,
    /// The place (feet) and the way it faces.
    pub at: DVec3,
    pub facing: Vec3,
    /// The table in front, if one is.
    pub table: Option<Entity>,
    /// Since sitting, s.
    pub t: f32,
    /// Getting up: since it began, s.
    pub up: Option<f32>,
    /// On the hero: the companion across the table. On a companion: the hero.
    pub with: Option<Entity>,
    /// The hero's meal is ordered (once a sitting).
    pub ordered: bool,
    /// The hero has drunk to their companion (once a sitting).
    pub toasted: bool,
    controller: Option<CharacterController>,
    companion: Option<Companion>,
    active: Option<bool>,
    order: Option<NpcOrder>,
}

/// What stands on the table in front of one sat there.
#[derive(Component, Debug, Clone, Default)]
pub struct Place {
    pub bowl: Vec<Entity>,
    pub stew: Vec<Entity>,
    /// The bowl holds its stew yet.
    pub full: bool,
    /// What the stew is (the item the hero eats), if it is the hero's.
    pub item: String,
    pub tankard: Vec<Entity>,
    pub sips: u8,
    /// The hero's ale is drunk (its item used) once.
    pub drank: bool,
    /// The tankard is out of sight (in the hand).
    in_hand: bool,
}

/// A meal's clip playing on one sat at a table.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Dining {
    pub meal: Meal,
    pub t: f32,
}

/// A meal's clip to play on one sat at a table in a moment (a companion keeping the hero
/// company).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct DineSoon {
    pub meal: Meal,
    pub in_s: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meal {
    Eat,
    Drink,
    Toast,
}

impl Meal {
    pub fn clip(self) -> &'static str {
        match self {
            Meal::Eat => clip::EAT,
            Meal::Drink => clip::DRINK_SEATED,
            Meal::Toast => clip::TOAST_SEATED,
        }
    }

    pub fn secs(self) -> f32 {
        match self {
            Meal::Eat => clip::EAT_SECS,
            Meal::Drink => clip::DRINK_SEATED_SECS,
            Meal::Toast => clip::TOAST_SEATED_SECS,
        }
    }

    /// Whether the tankard is in the hand `t` s into the clip.
    pub fn holds_tankard(self, t: f32) -> bool {
        match self {
            Meal::Eat => false,
            Meal::Drink => (clip::TANKARD_TAKEN_AT..clip::DRINK_SET_DOWN_AT).contains(&t),
            Meal::Toast => (clip::TANKARD_TAKEN_AT..clip::TOAST_SET_DOWN_AT).contains(&t),
        }
    }

    fn of(name: &str) -> Option<Meal> {
        [Meal::Eat, Meal::Drink, Meal::Toast]
            .into_iter()
            .find(|m| m.clip() == name)
    }
}

/// One of the village sat at a table by their day, and when they next drink.
#[derive(Component, Debug, Clone, Copy)]
pub struct AtTable {
    pub spot: Entity,
    next: f32,
    n: u32,
}

/// A companion on its way to the place across the table from the hero.
#[derive(Component, Debug, Clone, Copy)]
pub struct Joining {
    pub spot: Entity,
    pub t: f32,
}

/// The meal on its way: who brings it, to whom, and where they stand at the table.
#[derive(Resource, Debug, Clone)]
pub struct Serving {
    pub server: Option<Entity>,
    pub to: Vec<Entity>,
    pub t: f32,
    pub at: DVec3,
    pub arrived: Option<f32>,
    /// The meal is on the table (s since the order); the server stays a moment, then goes.
    pub laid: Option<f32>,
}

/// A piece of a meal on a table (its bowl, its stew, its tankard).
#[derive(Component, Debug, Clone, Copy)]
pub struct MealProp {
    pub of: Entity,
}

/// A bowl or tankard left on the table by one gone, and how long it has stood.
#[derive(Component, Debug, Clone, Copy)]
pub struct Leftover {
    t: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Sit(Entity),
    GetUp,
    Order,
    Eat,
    EatOwn,
    Drink,
    Toast(Entity),
}

/// The use key's prompt for sitting and for the table (one, moved to where it is used).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
struct DinePrompt {
    act: Option<Act>,
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn get_param(world: &World, e: Entity, name: &str) -> f32 {
    world.get::<AnimationParams>(e).map_or(0.0, |p| p.get(name))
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

fn say(world: &mut World, who: Entity, to: Option<Entity>, line: &str) {
    let speaker = name_of(world, who);
    world.write_message(SpokenLine {
        to,
        ..SpokenLine::new(who, speaker, line)
    });
}

fn note(world: &mut World, kind: ToastKind, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(world, kind, icon, title, text, 4.0);
    }
}

fn story(world: &mut World, kind: &str, actor: Entity, target: Option<Entity>, item: &str) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target,
        item: item.into(),
        ..Default::default()
    });
}

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let p = world.get::<Transform>(e)?.translation;
    Some(if world.get::<crate::Hero>(e).is_some() {
        p - DVec3::Y * 0.95
    } else {
        p
    })
}

fn turn_to(facing: Vec3) -> Quat {
    let f = facing.with_y(0.0).normalize_or(Vec3::NEG_Z);
    Quat::from_rotation_y((-f.x).atan2(-f.z))
}

/// A small, steady number in 0..1 for `e`'s `n`th choice.
fn jitter(e: Entity, n: u32) -> f32 {
    let mut x = e.to_bits() ^ (u64::from(n) << 32) ^ 0x9e37_79b9_7f4a_7c15;
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    (x % 10_000) as f32 / 10_000.0
}

/// A place to sit's feet and the way it faces.
pub fn spot_frame(world: &World, spot: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(spot)?;
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    Some((t.translation, f))
}

fn is_seat(world: &World, spot: Entity) -> bool {
    world
        .get::<UseSpot>(spot)
        .is_some_and(|s| s.kind == SpotKind::Chair)
}

/// Whether nobody else sits at `spot` (or has it).
fn free_for(world: &World, spot: Entity, me: Entity) -> bool {
    let taken = world
        .get::<SpotTaken>(spot)
        .is_some_and(|t| t.by != me && world.get_entity(t.by).is_ok());
    let sat = {
        let mut q = world.try_query::<(Entity, &Seated)>();
        q.as_mut()
            .is_some_and(|q| q.iter(world).any(|(e, s)| e != me && s.spot == spot))
    };
    !taken && !sat
}

/// The table in front of one sat at `at` facing `facing`, if one is: a table's top at the
/// height of a table, over the point a little ahead of the place.
pub fn table_ahead(world: &World, at: DVec3, facing: Vec3) -> Option<Entity> {
    let probe = at + (facing * (clip::TABLE_NEAR + 0.12)).as_dvec3();
    let mut q = world.try_query::<(Entity, &FurnitureLook, &Transform)>()?;
    q.iter(world)
        .filter(|(_, f, _)| f.kind == Kind::Table)
        .find(|(_, f, t)| {
            let local = t.rotation.inverse() * (probe - t.translation).as_vec3();
            let top = t.translation.y + f64::from(f.size.y) * 0.5 - at.y;
            local.x.abs() <= f.size.x * 0.5 + 0.02
                && local.z.abs() <= f.size.z * 0.5 + 0.02
                && (0.55..0.95).contains(&top)
        })
        .map(|(e, _, _)| e)
}

/// The place across the table from `at` (facing back at it), if one is.
pub fn across(world: &World, at: DVec3, facing: Vec3) -> Option<Entity> {
    let want = at + (facing * ACROSS_M as f32).as_dvec3();
    let mut q = world.try_query::<(Entity, &UseSpot, &Transform)>()?;
    q.iter(world)
        .filter(|(_, s, _)| s.kind == SpotKind::Chair)
        .filter(|(_, _, t)| {
            let f = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();
            f.dot(facing) < -0.7
                && (t.translation - want).with_y(0.0).length() < ACROSS_SLACK_M
                && (t.translation.y - at.y).abs() < 0.3
        })
        .map(|(e, _, _)| e)
        .next()
}

/// Whether `e` is sat down by this module (and not getting up).
pub fn seated(world: &World, e: Entity) -> bool {
    world.get::<Seated>(e).is_some_and(|s| s.up.is_none())
}

fn busy(world: &World, h: Entity) -> bool {
    crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::bound::tying(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || world.get::<crate::riding::Mounted>(h).is_some()
        || crate::reactions::holding(world)
}

/// The free place to sit nearest the hero, within reach and not behind them.
pub fn seat_ahead(world: &mut World, h: Entity) -> Option<Entity> {
    let me = feet(world, h)?;
    let ahead = crate::flow::facing(world, h);
    let spots: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &UseSpot, &Transform)>()
        .iter(world)
        .filter(|(_, s, _)| s.kind == SpotKind::Chair)
        .map(|(e, _, t)| (e, t.translation))
        .collect();
    spots
        .into_iter()
        .filter(|(e, p)| {
            let d = (*p - me).with_y(0.0);
            let len = d.length();
            len <= SIT_REACH_M
                && (p.y - me.y).abs() < 0.6
                && (len < 0.5 || (d / len).as_vec3().dot(ahead) > 0.2)
                && free_for(world, *e, h)
        })
        .min_by(|a, b| {
            a.1.distance_squared(me)
                .partial_cmp(&b.1.distance_squared(me))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(e, _)| e)
}

/// `e` sits down at `spot` (the hero, or one of the people: a companion, a villager). False
/// if it can't (taken, not a place to sit, already sat).
pub fn sit(world: &mut World, e: Entity, spot: Entity) -> bool {
    if world.get::<Seated>(e).is_some() || !is_seat(world, spot) || !free_for(world, spot, e) {
        return false;
    }
    let Some((at, facing)) = spot_frame(world, spot) else {
        return false;
    };
    let is_hero = world.get::<crate::Hero>(e).is_some();
    if is_hero && busy(world, e) {
        return false;
    }
    let table = table_ahead(world, at, facing);
    clear_place(world, e, false);
    let mut seat = Seated {
        spot,
        at,
        facing,
        table,
        t: 0.0,
        up: None,
        with: None,
        ordered: false,
        toasted: false,
        controller: None,
        companion: None,
        active: None,
        order: None,
    };
    if is_hero {
        if world
            .get_resource::<crate::archery::Arms>()
            .is_some_and(|a| a.out)
        {
            let _ = call_api(world, "rpg.arms", json!({"out": false}));
        }
        let mut ent = world.entity_mut(e);
        seat.controller = ent.take::<CharacterController>();
        ent.remove::<PlayerControlled>();
        if let Some(mut m) = ent.get_mut::<Mover>() {
            m.disabled = true;
            m.reset_motion();
        }
        if let Some(mut i) = ent.get_mut::<MoveIntent>() {
            *i = MoveIntent::default();
        }
        crate::flow::place_hero(world, e, at, facing);
        crate::view::third_person(world);
    } else {
        seat.order = world.get::<NpcBrain>(e).and_then(|b| b.order);
        let mut ent = world.entity_mut(e);
        ent.remove::<(engine_npc::errands::Errand, Joining)>();
        seat.controller = ent.take::<CharacterController>();
        seat.companion = ent.take::<Companion>();
        seat.active = ent.get_mut::<engine_npc::Npc>().map(|mut n| {
            let was = n.active;
            n.active = false;
            was
        });
        if let Some(mut b) = ent.get_mut::<NpcBrain>() {
            b.order = None;
        }
        let t = Transform::from_translation(at).with_rotation(turn_to(facing));
        ent.insert((t, GlobalTransform::from(t)));
        param(world, e, "speed", 0.0);
    }
    world.entity_mut(spot).insert(SpotTaken { by: e });
    world.entity_mut(e).insert(seat);
    param(world, e, clip::SIT, 1.0);
    param(
        world,
        e,
        clip::AT_TABLE,
        if table.is_some() { 1.0 } else { 0.0 },
    );
    story(
        world,
        "sat",
        e,
        Some(spot),
        if table.is_some() { "table" } else { "" },
    );
    if is_hero && table.is_some() {
        company(world, e, at, facing);
    }
    true
}

/// A companion following the hero comes to the place across the table.
fn company(world: &mut World, h: Entity, at: DVec3, facing: Vec3) {
    let Some(place) = across(world, at, facing) else {
        return;
    };
    let all: Vec<Entity> = world
        .query_filtered::<Entity, With<Companion>>()
        .iter(world)
        .collect();
    let w: &World = world;
    let ids = w.get_resource::<engine::world::PersistentIds>();
    let chosen = all.into_iter().find(|&c| {
        w.get::<Companion>(c).and_then(|k| k.leader.resolve(ids)) == Some(h)
            && w.get::<Seated>(c).is_none()
            && w.get::<Joining>(c).is_none()
            && !w.get::<engine_npc::NpcVitals>(c).is_some_and(|v| v.downed)
            && feet(w, c).is_some_and(|p| p.distance(at) <= COMPANY_M)
            && free_for(w, place, c)
    });
    let Some(c) = chosen else { return };
    let Some((to, _)) = spot_frame(world, place) else {
        return;
    };
    let _ = call_api(
        world,
        "npc.companion",
        json!({"who": c.to_bits(), "leader": h.to_bits(), "command": "wait",
               "at": [to.x, to.y, to.z]}),
    );
    world.entity_mut(c).insert(Joining {
        spot: place,
        t: 0.0,
    });
}

/// `e` stands up from the table (the hero's companion with them).
pub fn get_up(world: &mut World, e: Entity) {
    let Some(s) = world.get::<Seated>(e).cloned() else {
        return;
    };
    if s.up.is_some() {
        return;
    }
    if let Some(mut st) = world.get_mut::<Seated>(e) {
        st.up = Some(0.0);
    }
    world.entity_mut(e).remove::<(Dining, DineSoon)>();
    param(world, e, clip::SIT, 0.0);
    param(world, e, clip::AT_TABLE, 0.0);
    story(world, "stood", e, Some(s.spot), "");
    if world.get::<crate::Hero>(e).is_some() {
        if let Some(c) = s.with {
            if world.get::<Seated>(c).is_some() {
                get_up(world, c);
            } else if world.get::<Joining>(c).is_some() {
                world.entity_mut(c).remove::<Joining>();
                follow(world, c, e);
            }
        }
        let joining: Vec<Entity> = world
            .query_filtered::<Entity, With<Joining>>()
            .iter(world)
            .collect();
        for c in joining {
            world.entity_mut(c).remove::<Joining>();
            follow(world, c, e);
        }
    }
}

fn follow(world: &mut World, c: Entity, h: Entity) {
    let _ = call_api(
        world,
        "npc.companion",
        json!({"who": c.to_bits(), "leader": h.to_bits(), "command": "follow"}),
    );
}

/// On their feet again: what was taken while they sat given back, the hero a step back from
/// the table.
fn stood(world: &mut World, e: Entity) {
    let Some(s) = world.get::<Seated>(e).cloned() else {
        return;
    };
    let mut ent = world.entity_mut(e);
    ent.remove::<Seated>();
    if let Some(c) = s.controller {
        ent.insert(c);
    }
    let is_hero = world.get::<crate::Hero>(e).is_some();
    if is_hero {
        let mut ent = world.entity_mut(e);
        ent.insert(PlayerControlled::default());
        if let Some(mut m) = ent.get_mut::<Mover>() {
            m.disabled = false;
            m.reset_motion();
        }
        let back = s.at - (s.facing * 0.28).as_dvec3();
        crate::flow::place_hero(world, e, back, s.facing);
    } else {
        let mut ent = world.entity_mut(e);
        if let Some(c) = s.companion {
            ent.insert(c);
        }
        if let (Some(was), Some(mut n)) = (s.active, ent.get_mut::<engine_npc::Npc>()) {
            n.active = was;
        }
        if let Some(mut b) = ent.get_mut::<NpcBrain>() {
            b.order = s.order;
        }
        if let Some(h) = s.with {
            follow(world, e, h);
        }
    }
    if world.get::<SpotTaken>(s.spot).is_some_and(|t| t.by == e) {
        world.entity_mut(s.spot).remove::<SpotTaken>();
    }
    clear_place(world, e, true);
}

/// The bowl and tankard in front of `e` taken away, or left standing on the table for a while.
fn clear_place(world: &mut World, e: Entity, leave: bool) {
    let Some(p) = world.get::<Place>(e).cloned() else {
        return;
    };
    world.entity_mut(e).remove::<Place>();
    for x in p.bowl.iter().chain(&p.stew).chain(&p.tankard) {
        if world.get_entity(*x).is_err() {
            continue;
        }
        if leave {
            world.entity_mut(*x).insert(Leftover { t: 0.0 });
            if let Some(mut r) = world.get_mut::<MeshRenderer>(*x) {
                r.visible = !p.stew.contains(x) || p.full;
            }
        } else {
            world.despawn(*x);
        }
    }
}

/// One piece of a meal at `at` turned `yaw`: in the village's materials where it has them
/// (else a bare marker, as in a test).
fn prop(world: &mut World, of: Entity, at: DVec3, yaw: f32, what: &str) -> Vec<Entity> {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit as rk;
    let t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw));
    let name = Name::new(format!("meal {what}"));
    if what == "stew" {
        let r = MeshRenderer::new(
            Shape::Cylinder {
                radius: BOWL_R * 0.8,
                height: 0.006,
                segments: 18,
            },
            StandardMaterial::hex(STEW_COLOUR).with_roughness(0.35),
        );
        let up = Transform::from_translation(at + DVec3::Y * f64::from(STEW_UP));
        return vec![
            world
                .spawn((name, MealProp { of }, up, GlobalTransform::from(up), r))
                .id(),
        ];
    }
    let Some(kit) = world
        .get_resource::<showcase::cottage::VillageKit>()
        .cloned()
    else {
        return vec![
            world
                .spawn((name, MealProp { of }, t, GlobalTransform::from(t)))
                .id(),
        ];
    };
    let mut k = Kit::new();
    k.place(ob::at(Vec3::ZERO, 0.0), |k| {
        if what == "bowl" {
            rk::bowl(k, BOWL_R);
        } else {
            rk::tankard(k);
        }
    });
    let look = showcase::cottage::CottageLook::default();
    let mut out = Vec::new();
    for (part, mesh) in k.finish() {
        let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let r = MeshRenderer::new(handle, look.material(&kit, part));
        out.push(
            world
                .spawn((
                    name.clone(),
                    MealProp { of },
                    t,
                    GlobalTransform::from(t),
                    r,
                ))
                .id(),
        );
    }
    out
}

/// Sets a meal in front of `e` sat at a table: a bowl (with stew, `item` the hero's) and a
/// tankard (`sips` to it); either left out with `bowl` false or `sips` 0.
fn lay(world: &mut World, e: Entity, bowl: bool, item: &str, sips: u8) {
    let Some(s) = world
        .get::<Seated>(e)
        .map(|s| (s.at, s.facing))
        .or_else(|| {
            let spot = world.get::<AtTable>(e)?.spot;
            spot_frame(world, spot)
        })
    else {
        return;
    };
    let (at, facing) = s;
    let right = facing.cross(Vec3::Y).normalize_or(Vec3::X);
    let top = at.y + f64::from(clip::TABLE_HEIGHT);
    let top = table_top(world, at, facing).unwrap_or(top);
    let yaw = (-facing.x).atan2(-facing.z);
    let mut place = world.get::<Place>(e).cloned().unwrap_or_default();
    if bowl && place.bowl.is_empty() {
        let p = at + (facing * BOWL_AHEAD).as_dvec3();
        let p = DVec3::new(p.x, top, p.z);
        place.bowl = prop(world, e, p, yaw, "bowl");
        place.stew = prop(world, e, p, yaw, "stew");
        place.full = true;
        place.item = item.to_string();
    }
    if sips > 0 && place.tankard.is_empty() {
        let p = at + (facing * TANKARD_AHEAD + right * TANKARD_RIGHT).as_dvec3();
        let p = DVec3::new(p.x, top, p.z);
        // Its handle toward the drinker's right hand.
        place.tankard = prop(world, e, p, yaw + std::f32::consts::FRAC_PI_2, "tankard");
        place.sips = sips;
    }
    world.entity_mut(e).insert(place);
}

/// The top of the table in front of a place, if one is there.
fn table_top(world: &World, at: DVec3, facing: Vec3) -> Option<f64> {
    let t = table_ahead(world, at, facing)?;
    let (f, tf) = (world.get::<FurnitureLook>(t)?, world.get::<Transform>(t)?);
    Some(tf.translation.y + f64::from(f.size.y) * 0.5)
}

/// One of the innkeepers' household to serve: awake, in the house and on their feet, nearest
/// the hero.
fn server(world: &mut World, h: Entity) -> Option<Entity> {
    let me = feet(world, h)?;
    let held: Vec<Entity> = world
        .get_resource::<engine_npc::minds::Sleepers>()
        .map(|s| s.out.iter().map(|x| x.0).collect())
        .unwrap_or_default();
    let folk: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &engine_npc::days::Resident, &Transform)>()
        .iter(world)
        .filter(|(_, r, _)| r.groups.iter().any(|g| g == crate::tavern::HOUSEHOLD))
        .map(|(e, _, t)| (e, t.translation))
        .collect();
    let indoors = world.get_resource::<Indoors>();
    folk.into_iter()
        .filter(|(e, p)| {
            !held.contains(e)
                && world.get::<Seated>(*e).is_none()
                && crate::bodies::body(world, *e).is_none()
                && !engine_rpg::takedowns::senseless(world, *e)
                && indoors
                    .and_then(|i| i.room_at(*p + DVec3::Y * 0.5))
                    .is_some_and(|r| r.name.starts_with(crate::tavern::TAVERN_NAME))
        })
        .min_by(|a, b| {
            a.1.distance_squared(me)
                .partial_cmp(&b.1.distance_squared(me))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(e, _)| e)
}

/// Whether the hero sits at a table in the tavern's common room.
fn at_the_inn(world: &World, s: &Seated) -> bool {
    s.table.is_some()
        && world
            .get::<UseSpot>(s.spot)
            .is_some_and(|u| u.room == crate::tavern::COMMON)
}

/// Where a server stands to set a meal down: at the end of the table nearest the place,
/// facing along it.
fn table_end(world: &World, table: Entity, at: DVec3) -> Option<(DVec3, Vec3)> {
    let (f, t) = (
        world.get::<FurnitureLook>(table)?,
        world.get::<Transform>(table)?,
    );
    let long = if f.size.x >= f.size.z {
        t.rotation * Vec3::X
    } else {
        t.rotation * Vec3::Z
    };
    let half = f.size.x.max(f.size.z) * 0.5;
    let side = if (at - t.translation).as_vec3().dot(long) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let p = t.translation + (long * side * (half + 0.42)).as_dvec3();
    Some((DVec3::new(p.x, at.y, p.z), -long * side))
}

/// The hero orders a meal for everyone at their table. False if they can't (not at the inn,
/// nobody to serve, ordered already, short of chits).
pub fn order(world: &mut World) -> bool {
    let Some(h) = hero(world) else { return false };
    let Some(s) = world.get::<Seated>(h).cloned() else {
        return false;
    };
    if s.up.is_some() || s.ordered || !at_the_inn(world, &s) || world.contains_resource::<Serving>()
    {
        return false;
    }
    let Some(server) = server(world, h) else {
        return false;
    };
    let Some((at, facing)) = s.table.and_then(|t| table_end(world, t, s.at)) else {
        return false;
    };
    let mut to = vec![h];
    if let Some(c) = s.with.filter(|c| seated(world, *c)) {
        to.push(c);
    }
    let price = MEAL_CHITS * to.len() as u64;
    let purse = world.get::<Belongings>(h).map_or(0, |b| b.chits);
    if purse < price {
        note(
            world,
            ToastKind::Bad,
            "coin",
            "Not enough chits",
            &format!("A meal here is {MEAL_CHITS} chits."),
        );
        return false;
    }
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.chits -= price;
        b.dirty = true;
    }
    if let Some(mut b) = world.get_mut::<Belongings>(server) {
        b.chits += price;
        b.dirty = true;
    }
    for item in [STEW, ALE] {
        let _ = call_api(
            world,
            "rpg.give",
            json!({"item": item, "count": 1, "who": h.to_bits()}),
        );
    }
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": server.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [facing.x, facing.y, facing.z], "name": "rpg.serve"}),
    );
    say(world, server, Some(h), "Stew and ale? Coming right up.");
    if let Some(mut st) = world.get_mut::<Seated>(h) {
        st.ordered = true;
    }
    note(
        world,
        ToastKind::Info,
        "coin",
        &format!("Paid {price} chits"),
        "Stew and ale, brought to your table.",
    );
    story(world, "ordered", h, Some(server), STEW);
    world.insert_resource(Serving {
        server: Some(server),
        to,
        t: 0.0,
        at,
        arrived: None,
        laid: None,
    });
    true
}

/// The meal on its way to the table: set down once the server is there, who goes back to
/// work a moment later (`Update`).
fn serving(world: &mut World) {
    let Some(mut s) = world.get_resource::<Serving>().cloned() else {
        return;
    };
    s.t += world.resource::<Time>().delta_secs();
    let server = s.server.filter(|e| world.get_entity(*e).is_ok());
    if let Some(laid) = s.laid {
        if s.t - laid < LINGER_S {
            world.insert_resource(s);
            return;
        }
        world.remove_resource::<Serving>();
        if let Some(v) = server {
            let ours = world
                .get::<engine_npc::errands::Errand>(v)
                .is_some_and(|e| e.name == "rpg.serve");
            if ours {
                world.entity_mut(v).remove::<engine_npc::errands::Errand>();
            }
        }
        return;
    }
    if s.arrived.is_none()
        && server
            .and_then(|e| feet(world, e))
            .is_some_and(|p| p.with_y(0.0).distance(s.at.with_y(0.0)) < SERVER_AT_M)
    {
        s.arrived = Some(s.t);
    }
    let down = s.arrived.is_some_and(|a| s.t - a >= SET_DOWN_S) || s.t >= SERVE_S;
    if !down {
        world.insert_resource(s);
        return;
    }
    for (i, e) in s.to.iter().enumerate() {
        if seated(world, *e) {
            let item = if i == 0 { STEW } else { "" };
            lay(world, *e, true, item, SIPS);
        }
    }
    if let Some(v) = server {
        let line = if s.to.len() > 1 {
            "Two stews, two ales. Mind the bowls, they're hot."
        } else {
            "There you are, love. Mind the bowl, it's hot."
        };
        say(world, v, s.to.first().copied(), line);
        if let Some(h) = s.to.first() {
            story(world, "served", v, Some(*h), STEW);
        }
    }
    s.laid = Some(s.t);
    world.insert_resource(s);
}

/// Companions on their way to a table sat down at once (a tour's).
pub fn hurry_joining(world: &mut World) {
    let mut q = world.query::<&mut Joining>();
    for mut j in q.iter_mut(world) {
        j.t = JOIN_S;
    }
}

fn start(world: &mut World, e: Entity, meal: Meal) {
    trigger(world, e, meal.clip());
    world.entity_mut(e).insert(Dining { meal, t: 0.0 });
}

fn free_to_dine(world: &World, e: Entity) -> bool {
    let sat = seated(world, e) || world.get::<AtTable>(e).is_some();
    sat && world.get::<Dining>(e).is_none()
}

/// The hero's companion across the table, sat and free, with a tankard that isn't dry.
fn company_at_table(world: &World, h: Entity) -> Option<Entity> {
    let c = world.get::<Seated>(h)?.with?;
    seated(world, c).then_some(c)
}

fn along(world: &mut World, h: Entity, meal: Meal) {
    let Some(c) = company_at_table(world, h) else {
        return;
    };
    let ready = match meal {
        Meal::Eat => world.get::<Place>(c).is_some_and(|p| p.full),
        _ => world.get::<Place>(c).is_some_and(|p| p.sips > 0),
    };
    if ready && free_to_dine(world, c) {
        world.entity_mut(c).insert(DineSoon {
            meal,
            in_s: ALONG_S,
        });
    }
}

/// `e` eats the stew in front of them. False without a full bowl.
pub fn eat(world: &mut World, e: Entity) -> bool {
    if !free_to_dine(world, e) || !world.get::<Place>(e).is_some_and(|p| p.full) {
        return false;
    }
    start(world, e, Meal::Eat);
    if world.get::<crate::Hero>(e).is_some() {
        along(world, e, Meal::Eat);
    }
    true
}

/// The hero takes a meal out of their pack and eats it from a bowl at the table.
pub fn eat_own(world: &mut World) -> bool {
    let Some(h) = hero(world) else { return false };
    let Some(item) = own_meal(world, h) else {
        return false;
    };
    if !seated(world, h) || world.get::<Place>(h).is_some_and(|p| !p.bowl.is_empty()) {
        return false;
    }
    lay(world, h, true, &item, 0);
    eat(world, h)
}

/// A bowl of `item` and a tankard of `sips` set before `e`, sat at a table, by another
/// module (a household's supper out of doors setting the hero a place, suppers.rs). `item`
/// is what the hero eats ("" for a companion's bowl).
pub fn serve(world: &mut World, e: Entity, item: &str, sips: u8) {
    lay(world, e, true, item, sips);
}

/// `e` drinks from the tankard in front of them. False without one with ale left.
pub fn drink(world: &mut World, e: Entity) -> bool {
    if !free_to_dine(world, e) || !world.get::<Place>(e).is_some_and(|p| p.sips > 0) {
        return false;
    }
    start(world, e, Meal::Drink);
    true
}

/// `a` and `b` across a table raise their tankards to each other, clink them and drink.
pub fn toast(world: &mut World, a: Entity, b: Entity) -> bool {
    if a == b || !can_toast(world, a) || !can_toast(world, b) {
        return false;
    }
    world.entity_mut(b).remove::<DineSoon>();
    start(world, a, Meal::Toast);
    start(world, b, Meal::Toast);
    say(
        world,
        b,
        Some(a),
        "To the road, and to whatever's at the end of it!",
    );
    let first = world.get::<Seated>(a).is_some_and(|s| !s.toasted);
    if let Some(mut s) = world.get_mut::<Seated>(a) {
        s.toasted = true;
    }
    if first && world.get::<crate::Hero>(a).is_some() {
        engine_rpg::party::approve(world, a, b, "a toast", Some(TOAST_APPROVAL));
    }
    story(world, "toast", a, Some(b), "");
    true
}

/// Sat, not eating or drinking already, ale in the tankard.
fn can_toast(world: &World, e: Entity) -> bool {
    seated(world, e)
        && world.get::<Dining>(e).is_none()
        && world.get::<Place>(e).is_some_and(|p| p.sips > 0)
}

/// The first meal in the hero's pack that is eaten from a bowl.
fn own_meal(world: &World, h: Entity) -> Option<String> {
    let b = world.get::<Belongings>(h)?;
    BOWL_MEALS
        .iter()
        .find(|m| b.count(m) > 0)
        .map(|m| m.to_string())
}

fn hero_has(world: &World, h: Entity, item: &str) -> bool {
    world
        .get::<Belongings>(h)
        .is_some_and(|b| b.count(item) > 0)
}

/// What a meal's clip leaves when it is over: the stew eaten, a sip gone, the item used.
fn done(world: &mut World, e: Entity, meal: Meal) {
    let is_hero = world.get::<crate::Hero>(e).is_some();
    let Some(mut p) = world.get::<Place>(e).cloned() else {
        return;
    };
    match meal {
        Meal::Eat => {
            p.full = false;
            for x in &p.stew {
                if let Some(mut r) = world.get_mut::<MeshRenderer>(*x) {
                    r.visible = false;
                }
            }
            if is_hero && !p.item.is_empty() && hero_has(world, e, &p.item) {
                let _ = call_api(
                    world,
                    "rpg.use_item",
                    json!({"item": p.item, "who": e.to_bits()}),
                );
            }
            story(world, "ate", e, None, &p.item);
        }
        Meal::Drink | Meal::Toast => {
            p.sips = p.sips.saturating_sub(1);
            if is_hero && !p.drank {
                p.drank = true;
                if hero_has(world, e, ALE) {
                    let _ = call_api(
                        world,
                        "rpg.use_item",
                        json!({"item": ALE, "who": e.to_bits()}),
                    );
                }
            }
        }
    }
    world.entity_mut(e).insert(p);
}

/// The meals' clips: counted out, what they leave when over, and the tankard hidden while it
/// is in the hand (`Update`).
fn meals(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let soon: Vec<(Entity, DineSoon)> = world
        .query::<(Entity, &DineSoon)>()
        .iter(world)
        .map(|(e, d)| (e, *d))
        .collect();
    for (e, mut d) in soon {
        d.in_s -= dt;
        if d.in_s > 0.0 {
            world.entity_mut(e).insert(d);
            continue;
        }
        world.entity_mut(e).remove::<DineSoon>();
        match d.meal {
            Meal::Eat => {
                eat(world, e);
            }
            _ => {
                drink(world, e);
            }
        }
    }
    let dining: Vec<(Entity, Dining)> = world
        .query::<(Entity, &Dining)>()
        .iter(world)
        .map(|(e, d)| (e, *d))
        .collect();
    for (e, mut d) in dining {
        d.t += dt;
        if d.t >= d.meal.secs() {
            world.entity_mut(e).remove::<Dining>();
            done(world, e, d.meal);
        } else {
            world.entity_mut(e).insert(d);
        }
    }
    // The tankard in the hand: the hero's by its acts' clip, the people's by the animation.
    let h = hero(world);
    let hero_clip = world
        .get_resource::<crate::acts::Acts>()
        .and_then(|a| a.overlay.clone());
    let places: Vec<(Entity, Place)> = world
        .query::<(Entity, &Place)>()
        .iter(world)
        .map(|(e, p)| (e, p.clone()))
        .collect();
    for (e, mut p) in places {
        let held = if Some(e) == h {
            hero_clip
                .as_ref()
                .and_then(|(n, t)| Meal::of(n).map(|m| m.holds_tankard(*t)))
                .unwrap_or(false)
        } else {
            get_param(world, e, TANKARD_IN_HAND) > 0.5
        };
        if held == p.in_hand {
            continue;
        }
        p.in_hand = held;
        for x in &p.tankard {
            if let Some(mut r) = world.get_mut::<MeshRenderer>(*x) {
                r.visible = !held;
            }
        }
        world.entity_mut(e).insert(p);
    }
}

/// Those sat down kept on their place; getting up counted out (`Update`).
fn hold_seated(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let sat: Vec<(Entity, Seated)> = world
        .query::<(Entity, &Seated)>()
        .iter(world)
        .map(|(e, s)| (e, s.clone()))
        .collect();
    for (e, mut s) in sat {
        s.t += dt;
        if let Some(u) = s.up.as_mut() {
            *u += dt;
            if *u >= UP_S {
                world.entity_mut(e).insert(s);
                stood(world, e);
                continue;
            }
        }
        let is_hero = world.get::<crate::Hero>(e).is_some();
        let at = if is_hero {
            s.at + DVec3::Y * 0.95
        } else {
            s.at
        };
        let q = turn_to(s.facing);
        if let Some(mut t) = world.get_mut::<Transform>(e)
            && (t.translation.distance(at) > 1e-4 || t.rotation.dot(q).abs() < 0.9999)
        {
            t.translation = at;
            t.rotation = q;
        }
        if is_hero && let Some(mut m) = world.get_mut::<Mover>(e) {
            m.facing = s.facing;
        }
        world.entity_mut(e).insert(s);
    }
}

/// The people sat down by the game kept out of their day where they sit (`FixedUpdate`, after
/// the NPC module's list for the step).
fn keep_seated(world: &mut World) {
    let held: Vec<Entity> = world
        .query_filtered::<Entity, (With<Seated>, Without<crate::Hero>)>()
        .iter(world)
        .collect();
    if held.is_empty() {
        return;
    }
    let Some(mut sleepers) = world.get_resource_mut::<engine_npc::minds::Sleepers>() else {
        return;
    };
    for e in held {
        if !sleepers.holds(e) {
            sleepers.out.push((e, false));
        }
    }
}

/// A companion on its way to the place across: sat down when there (`Update`).
fn joining(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else { return };
    let list: Vec<(Entity, Joining)> = world
        .query::<(Entity, &Joining)>()
        .iter(world)
        .map(|(e, j)| (e, *j))
        .collect();
    for (c, mut j) in list {
        if !seated(world, h) {
            world.entity_mut(c).remove::<Joining>();
            follow(world, c, h);
            continue;
        }
        j.t += dt;
        let there = spot_frame(world, j.spot)
            .zip(feet(world, c))
            .is_some_and(|((at, _), p)| p.with_y(0.0).distance(at.with_y(0.0)) < JOIN_M);
        if there || j.t >= JOIN_S {
            world.entity_mut(c).remove::<Joining>();
            if sit(world, c, j.spot) {
                if let Some(mut s) = world.get_mut::<Seated>(c) {
                    s.with = Some(h);
                }
                if let Some(mut s) = world.get_mut::<Seated>(h) {
                    s.with = Some(c);
                }
            } else {
                follow(world, c, h);
            }
        } else {
            world.entity_mut(c).insert(j);
        }
    }
}

/// The move keys stand the hero up (`Update`).
fn rise_on_move(world: &mut World) {
    let Some(h) = hero(world) else { return };
    if !seated(world, h) || world.get::<Dining>(h).is_some() {
        return;
    }
    let sat = world.get::<Seated>(h).map_or(0.0, |s| s.t);
    let moving = world
        .get_resource::<engine::input::ActionState>()
        .is_some_and(|a| a.axis("move").length() > 0.5);
    // Not on the keys still down from walking up to the seat.
    if moving && sat > SETTLE_S {
        get_up(world, h);
    }
}

fn in_meal_hours(world: &World) -> bool {
    let hour = world.get_resource::<GameClock>().map_or(12.0, |c| c.hour());
    MEAL_HOURS.iter().any(|(a, b)| (*a..*b).contains(&hour))
}

/// The village at table: whoever sits at one by their day (or sat by the game and not the
/// hero's company) has their tankard, and drinks now and then (`Update`).
fn village_at_table(world: &mut World, mut every: Local<f32>) {
    let dt = world.resource::<Time>().delta_secs();
    *every -= dt;
    if *every <= 0.0 {
        *every = LOOK_EVERY_S;
        look_for_diners(world);
    }
    let list: Vec<(Entity, AtTable)> = world
        .query::<(Entity, &AtTable)>()
        .iter(world)
        .map(|(e, a)| (e, *a))
        .collect();
    for (e, mut a) in list {
        if world.get::<Dining>(e).is_some() {
            continue;
        }
        a.next -= dt;
        if a.next <= 0.0 {
            a.n += 1;
            let j = jitter(e, a.n);
            a.next = VILLAGE_EVERY_S[0] + (VILLAGE_EVERY_S[1] - VILLAGE_EVERY_S[0]) * j;
            let full = world.get::<Place>(e).is_some_and(|p| p.full);
            let meal = if full && j < 0.6 {
                Meal::Eat
            } else {
                Meal::Drink
            };
            if let Some(mut p) = world.get_mut::<Place>(e) {
                p.sips = p.sips.max(1);
            }
            start(world, e, meal);
        }
        world.entity_mut(e).insert(a);
    }
}

/// New diners among the village, and those up from the table again.
fn look_for_diners(world: &mut World) {
    let h = hero(world);
    let seats: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &UseSpot, &Transform)>()
        .iter(world)
        .filter(|(_, s, _)| s.kind == SpotKind::Chair)
        .map(|(e, _, t)| (e, t.translation))
        .collect();
    if seats.is_empty() {
        return;
    }
    let sitting: Vec<(Entity, DVec3, bool)> = world
        .query_filtered::<(Entity, &AnimationParams, &Transform), With<engine_npc::days::Resident>>(
        )
        .iter(world)
        .map(|(e, p, t)| (e, t.translation, p.get(clip::SIT) > 0.5))
        .collect();
    let mut gone = Vec::new();
    let mut new = Vec::new();
    for (e, p, sits) in sitting {
        if Some(e) == h {
            continue;
        }
        let ours = world.get::<Seated>(e).cloned();
        let company = ours.as_ref().is_some_and(|s| s.with.is_some());
        let up = ours.as_ref().is_some_and(|s| s.up.is_some());
        let has = world.get::<AtTable>(e).is_some();
        let at_table = sits && !company && !up;
        if has && !at_table {
            gone.push(e);
        } else if !has && at_table {
            let spot = match &ours {
                Some(s) => Some(s.spot),
                None => seats
                    .iter()
                    .filter(|(_, sp)| sp.with_y(0.0).distance(p.with_y(0.0)) < 0.35)
                    .map(|(s, _)| *s)
                    .next(),
            };
            if let Some(spot) = spot {
                new.push((e, spot));
            }
        }
    }
    for e in gone {
        world.entity_mut(e).remove::<AtTable>();
        if world.get::<Seated>(e).is_none() {
            param(world, e, clip::AT_TABLE, 0.0);
            clear_place(world, e, true);
        }
    }
    let bowls = in_meal_hours(world);
    for (e, spot) in new {
        let Some((at, facing)) = spot_frame(world, spot) else {
            continue;
        };
        if table_ahead(world, at, facing).is_none() {
            continue;
        }
        let first = 2.0 + 6.0 * jitter(e, 0);
        world.entity_mut(e).insert(AtTable {
            spot,
            next: first,
            n: 0,
        });
        param(world, e, clip::AT_TABLE, 1.0);
        lay(world, e, bowls, "", u8::MAX);
    }
}

/// Bowls and tankards left on the tables taken away after a while (`Update`).
fn leftovers(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let list: Vec<(Entity, Leftover)> = world
        .query::<(Entity, &Leftover)>()
        .iter(world)
        .map(|(e, l)| (e, *l))
        .collect();
    for (e, mut l) in list {
        l.t += dt;
        if l.t >= LEFTOVER_S {
            world.despawn(e);
        } else {
            world.entity_mut(e).insert(l);
        }
    }
}

/// What the use key offers: a place to sit, and at the table the next thing to do there.
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let (act, spot) = match world.get::<Seated>(h).cloned() {
        Some(s) if s.up.is_none() => {
            let waiting = world
                .get_resource::<Serving>()
                .is_some_and(|v| v.laid.is_none());
            let act = if world.get::<Dining>(h).is_some() || waiting {
                None
            } else {
                let p = world.get::<Place>(h).cloned().unwrap_or_default();
                let empty = p.bowl.is_empty() && p.tankard.is_empty();
                let mate = company_at_table(world, h).filter(|c| {
                    world.get::<Place>(*c).is_some_and(|q| q.sips > 0)
                        && world.get::<Dining>(*c).is_none()
                });
                if p.full {
                    Some(Act::Eat)
                } else if let Some(c) = mate.filter(|_| p.sips > 0 && !s.toasted) {
                    Some(Act::Toast(c))
                } else if p.sips > 0 {
                    Some(Act::Drink)
                } else if empty && !s.ordered && at_the_inn(world, &s) && server(world, h).is_some()
                {
                    Some(Act::Order)
                } else if empty && s.table.is_some() && own_meal(world, h).is_some() {
                    Some(Act::EatOwn)
                } else {
                    Some(Act::GetUp)
                }
            };
            let p = s.at + (s.facing * 0.42).as_dvec3() + DVec3::Y * 0.85;
            (act, Some(p))
        }
        Some(_) => (None, None),
        None => {
            let seat = if busy(world, h) {
                None
            } else {
                seat_ahead(world, h)
            };
            let p = seat
                .and_then(|e| spot_frame(world, e))
                .map(|(at, _)| at + DVec3::Y * 0.5);
            (seat.map(Act::Sit), p)
        }
    };
    let verb = act.map(|a| match a {
        Act::Sit(e) => {
            let table = spot_frame(world, e)
                .and_then(|(at, f)| table_ahead(world, at, f))
                .is_some();
            if table {
                "Sit at the table".to_string()
            } else {
                "Sit".to_string()
            }
        }
        Act::GetUp => "Get up".to_string(),
        Act::Order => {
            let n = 1 + u64::from(company_at_table(world, h).is_some());
            format!("Order stew and ale ({} chits)", MEAL_CHITS * n)
        }
        Act::Eat => {
            // The inn's stew, or what else was set before them (a household's pottage).
            let item = world
                .get::<Place>(h)
                .map(|p| p.item.clone())
                .unwrap_or_default();
            let name = world
                .get_resource::<engine_rpg::RpgRecords>()
                .and_then(|r| r.items.get(&item).map(|d| d.name.to_lowercase()));
            match name {
                Some(name) if item != STEW => format!("Eat the {name}"),
                _ => "Eat the stew".to_string(),
            }
        }
        Act::EatOwn => {
            let item = own_meal(world, h).unwrap_or_default();
            let name = world
                .get_resource::<engine_rpg::RpgRecords>()
                .and_then(|r| r.items.get(&item).map(|d| d.name.to_lowercase()))
                .unwrap_or(item);
            format!("Eat your {name}")
        }
        Act::Drink => "Drink your ale".to_string(),
        Act::Toast(c) => format!("Drink to {}", name_of(world, c)),
    });
    let found = {
        let mut q = world.query::<(Entity, &DinePrompt)>();
        q.iter(world).next().map(|(e, r)| (e, *r))
    };
    let (pe, was) = match found {
        Some(f) => f,
        None => {
            let blank = DinePrompt { act: None };
            let e = world
                .spawn((
                    Name::new("dine"),
                    blank,
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "sit".into(),
                        reach_m: 2.2,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, blank)
        }
    };
    let now = DinePrompt { act };
    if now != was || verb.is_some() {
        if let Some(mut i) = world.get_mut::<Interactable>(pe) {
            i.enabled = verb.is_some();
            if let Some(v) = verb
                && i.verb != v
            {
                i.verb = v;
            }
        }
        world.entity_mut(pe).insert(now);
    }
    if let Some(p) = spot {
        let t = Transform::from_translation(p);
        world.entity_mut(pe).insert((t, GlobalTransform::from(t)));
    }
}

/// E at the prompt (`Update`).
fn use_prompt(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for u in uses {
        let Some(p) = world.get::<DinePrompt>(u.target).copied() else {
            continue;
        };
        match p.act {
            Some(Act::Sit(spot)) => {
                sit(world, h, spot);
            }
            Some(Act::GetUp) => get_up(world, h),
            Some(Act::Order) => {
                order(world);
            }
            Some(Act::Eat) => {
                eat(world, h);
            }
            Some(Act::EatOwn) => {
                eat_own(world);
            }
            Some(Act::Drink) => {
                drink(world, h);
                along(world, h, Meal::Drink);
            }
            Some(Act::Toast(c)) => {
                toast(world, h, c);
            }
            None => {}
        }
    }
}

/// What the tour logs.
pub fn summary(world: &mut World) -> String {
    let mut out = Vec::new();
    let list: Vec<(Entity, Seated)> = world
        .query::<(Entity, &Seated)>()
        .iter(world)
        .map(|(e, s)| (e, s.clone()))
        .collect();
    for (e, s) in list {
        let p = world.get::<Place>(e).cloned().unwrap_or_default();
        let d = world.get::<Dining>(e).map(|d| (d.meal, d.t));
        out.push(format!(
            "{} sat {:.1}s{} at table {}, bowl {} full {}, sips {}, dining {:?}, with {:?}, sit {:.2} at_table {:.2}",
            name_of(world, e),
            s.t,
            if s.up.is_some() { " (getting up)" } else { "" },
            s.table.is_some(),
            !p.bowl.is_empty(),
            p.full,
            p.sips,
            d,
            s.with.map(|c| name_of(world, c)),
            get_param(world, e, clip::SIT),
            get_param(world, e, clip::AT_TABLE),
        ));
    }
    let joining: Vec<(Entity, Joining)> = world
        .query::<(Entity, &Joining)>()
        .iter(world)
        .map(|(e, j)| (e, *j))
        .collect();
    for (e, j) in joining {
        out.push(format!("{} joining {:.1}s", name_of(world, e), j.t));
    }
    if let Some(s) = world.get_resource::<Serving>().cloned() {
        out.push(format!(
            "served by {:?} {:.1}s, there {:?}",
            s.server.map(|e| name_of(world, e)),
            s.t,
            s.arrived
        ));
    }
    let village = world.query::<&AtTable>().iter(world).count();
    out.push(format!("{village} of the village at table"));
    let mut q = world.query::<&MealProp>();
    let (mut set, mut left) = (0, 0);
    for m in q.iter(world) {
        if world.get::<Place>(m.of).is_some() {
            set += 1;
        } else {
            left += 1;
        }
    }
    out.push(format!("{set} meal things set, {left} left on the tables"));
    out.join("; ")
}

pub fn register(app: &mut App) {
    app.add_systems(FixedUpdate, keep_seated.after(engine_npc::NpcSet::Prepare));
    app.add_systems(
        Update,
        (
            offer,
            use_prompt,
            rise_on_move,
            joining,
            serving,
            meals,
            village_at_table,
            hold_seated,
            leftovers,
        )
            .chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_rpg::{RpgRecords, Stack};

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
        register(&mut app);
        app.world.insert_resource(crate::archery::Arms::default());
        app
    }

    /// The hero a step back from the place at the origin, facing it.
    fn hero(app: &mut App) -> Entity {
        let mut b = Belongings {
            chits: 50,
            ..Default::default()
        };
        b.stacks.push(Stack::new("fish_soup", 1));
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                engine_rpg::Vitals::default(),
                b,
                CharacterController::default(),
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.8)),
            ))
            .id()
    }

    /// A table 0.6 deep in front of a bench place at the origin facing −Z, and the place
    /// across it.
    fn table(app: &mut App) -> (Entity, Entity) {
        let t = Transform::from_translation(DVec3::new(0.0, 0.37, -0.375));
        app.world.spawn((
            Name::new("tavern table"),
            FurnitureLook {
                kind: Kind::Table,
                size: Vec3::new(1.6, 0.74, 0.6),
                seed: 0,
            },
            t,
            GlobalTransform::from(t),
        ));
        fn spot(app: &mut App, z: f64, facing: Vec3, name: &str) -> Entity {
            let t = Transform::from_translation(DVec3::new(-0.4, 0.0, z))
                .with_rotation(turn_to(facing));
            app.world
                .spawn((
                    Name::new(name.to_string()),
                    t,
                    GlobalTransform::from(t),
                    UseSpot {
                        kind: SpotKind::Chair,
                        action: "sit".into(),
                        ..Default::default()
                    },
                ))
                .id()
        }
        let near = spot(app, 0.0, Vec3::NEG_Z, "seat 0");
        let far = spot(app, -0.75, Vec3::Z, "seat 2");
        (near, far)
    }

    fn prompt(app: &mut App) -> Option<String> {
        let mut q = app
            .world
            .query_filtered::<&Interactable, With<DinePrompt>>();
        q.iter(&app.world)
            .next()
            .filter(|i| i.enabled)
            .map(|i| i.verb.clone())
    }

    fn p(app: &App, e: Entity, name: &str) -> f32 {
        app.world
            .get::<AnimationParams>(e)
            .map_or(0.0, |p| p.get(name))
    }

    /// Before a bench place at a table the hero sits down at it, the forearms on the table;
    /// a meal of their own is eaten from a bowl there; the move keys stand them up a step
    /// back from the table with their capsule back.
    #[test]
    fn the_hero_sits_at_a_table_eats_and_gets_up() {
        let mut app = app();
        let (near, far) = table(&mut app);
        let h = hero(&mut app);
        app.world
            .entity_mut(h)
            .insert(engine_movement::mover::Mover::default());
        crate::flow::face(&mut app.world, h, Vec3::NEG_Z);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(seat_ahead(&mut app.world, h), Some(near));
        assert_eq!(prompt(&mut app).as_deref(), Some("Sit at the table"));
        let place = DVec3::new(-0.4, 0.0, 0.0);
        assert_eq!(across(&app.world, place, Vec3::NEG_Z), Some(far));
        assert!(sit(&mut app.world, h, near));
        app.update();
        assert!(seated(&app.world, h));
        assert!(
            app.world.get::<CharacterController>(h).is_none(),
            "no capsule sat"
        );
        assert_eq!(p(&app, h, clip::SIT), 1.0);
        assert_eq!(p(&app, h, clip::AT_TABLE), 1.0);
        let at = app.world.get::<Transform>(h).unwrap().translation;
        assert!(
            at.distance(place + DVec3::Y * 0.95) < 1e-3,
            "on the place: {at}"
        );
        assert_eq!(prompt(&mut app).as_deref(), Some("Eat your fish soup"));
        assert!(eat_own(&mut app.world));
        let bowl = app.world.get::<Place>(h).unwrap().bowl.clone();
        assert!(!bowl.is_empty());
        let b = app.world.get::<Transform>(bowl[0]).unwrap().translation;
        assert!((b.y - 0.74).abs() < 0.01, "on the table top: {b}");
        assert!(b.z < -0.1 && b.z > -0.3, "in front: {b}");
        for _ in 0..((clip::EAT_SECS * 20.0) as usize + 4) {
            app.update();
        }
        let place = app.world.get::<Place>(h).unwrap();
        assert!(!place.full, "the soup is eaten");
        let left = app
            .world
            .get::<Belongings>(h)
            .unwrap()
            .stacks
            .iter()
            .any(|s| s.item == "fish_soup" && s.count > 0);
        assert!(!left, "out of the pack");
        assert_eq!(prompt(&mut app).as_deref(), Some("Get up"));
        app.world
            .resource_mut::<engine::input::ActionState>()
            .set_axis("move", Vec2::new(0.0, 1.0), Some(2));
        app.update();
        app.update();
        assert_eq!(p(&app, h, clip::SIT), 0.0);
        for _ in 0..((UP_S * 20.0) as usize + 3) {
            app.update();
        }
        assert!(app.world.get::<Seated>(h).is_none());
        assert!(
            app.world.get::<CharacterController>(h).is_some(),
            "the capsule back"
        );
        let at = app.world.get::<Transform>(h).unwrap().translation;
        assert!(at.z > 0.2, "a step back from the table: {at}");
        assert!(app.world.get::<SpotTaken>(near).is_none());
    }

    /// Two across a table, each with a tankard, drink to each other at once; the toast warms
    /// the companion once.
    #[test]
    fn two_across_a_table_drink_to_each_other() {
        let mut app = app();
        let (near, far) = table(&mut app);
        let h = hero(&mut app);
        let v = app
            .world
            .spawn((
                Name::new("Vessa Thorn"),
                Transform::from_translation(DVec3::new(-1.5, 0.0, -0.75)),
                engine_npc::NpcBrain::default(),
                CharacterController::default(),
            ))
            .id();
        app.update();
        assert!(sit(&mut app.world, h, near));
        assert!(sit(&mut app.world, v, far));
        assert!(app.world.get::<CharacterController>(v).is_none());
        let at = app.world.get::<Transform>(v).unwrap().translation;
        assert!(at.distance(DVec3::new(-0.4, 0.0, -0.75)) < 1e-3, "{at}");
        app.world.get_mut::<Seated>(h).unwrap().with = Some(v);
        app.world.get_mut::<Seated>(v).unwrap().with = Some(h);
        lay(&mut app.world, h, false, "", SIPS);
        lay(&mut app.world, v, false, "", SIPS);
        app.update();
        assert_eq!(prompt(&mut app).as_deref(), Some("Drink to Vessa Thorn"));
        assert!(toast(&mut app.world, h, v));
        assert!(!toast(&mut app.world, h, v), "not twice at once");
        for _ in 0..((clip::TOAST_SEATED_SECS * 20.0) as usize + 4) {
            app.update();
        }
        assert_eq!(app.world.get::<Place>(h).unwrap().sips, SIPS - 1);
        assert_eq!(app.world.get::<Place>(v).unwrap().sips, SIPS - 1);
        assert!(app.world.get::<Seated>(h).unwrap().toasted);
        assert_eq!(prompt(&mut app).as_deref(), Some("Drink your ale"));
        get_up(&mut app.world, h);
        for _ in 0..((UP_S * 20.0) as usize + 3) {
            app.update();
        }
        assert!(app.world.get::<Seated>(v).is_none(), "up with the hero");
        assert!(app.world.get::<CharacterController>(v).is_some());
        let left = app.world.query::<&Leftover>().iter(&app.world).count();
        assert!(left >= 2, "the tankards left on the table");
    }
}
