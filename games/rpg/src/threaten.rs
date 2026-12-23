//! Your purse or your life (the wiki's Thievery, "Take control: ... threaten", and the
//! Intimidation skill: "the weak back down", "threats make people pay"). With your weapons out
//! and a blade on you, step up to someone face to face and E: "Threaten Merrit Penn". The hero
//! leans in with the knife held out low (the animation's `menace`, the dagger in the fist) and
//! they answer by who they are:
//!
//! * **The watch** won't be cowed: "Put that away! You're under arrest!" Their hue is up at
//!   once (a `crime`, assault, with them its witness).
//! * **An outlaw** draws on you: "You picked the wrong mark."
//! * **Anyone else** is tried (Intimidation against their nerve, [`difficulty`]; a smith, a
//!   woodcutter or a guard of the caravans has more of it). Cowed, they go down on their knees
//!   with their hands up ([`Cowed`], the animation's `surrender`): "Please! Don't hurt me!"
//!   Not cowed, they back off with their hands up ("Easy, friend... there's no need for
//!   that."), then turn and run for the watch.
//!
//! Over one cowed: "Take X's purse" (their chits are yours, the purse gone from their belt),
//! then "Warn X to keep quiet" (Intimidation again, harder: they swear it and keep it, or swear
//! it and don't), and "Let X go". Walking off, or letting them go, they get up; a moment later
//! one robbed cries thief and runs for the watch (a `crime` with them its witness, and the
//! knife's assault before the court) unless the warning held, and one only threatened cries
//! the knife. Anyone else who sees the knife out at someone shouts for the watch.
//!
//! Story events: `threatened` (actor the hero, target them, item `cowed`, `backed_off`,
//! `fought` or `arrest`), `robbed` (amount the chits), `kept_quiet`.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::{AnimationParams, Ragdoll};
use engine::world::combat::ItemClass;
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::CharacterController;
use engine::world::{DamageKind, MindEffect, MindKind, MoveIntent, SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_anim::frisk::PURSE_ON_BELT;
use engine_movement::MovementSet;
use engine_npc::{NpcBrain, NpcOrder};
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;

/// Face to face within this (m) and this far in front (the dot of the hero's facing).
pub const REACH_M: f64 = 2.4;
const AHEAD_DOT: f32 = 0.5;
/// Further than this from them (m), the knife comes down.
pub const LEFT_M: f64 = 4.5;
/// One not cowed backs off with their hands up this long (s), this far (m), then runs.
pub const BACK_OFF_S: f32 = 2.6;
const BACK_OFF_M: f64 = 3.0;
/// Up again, one robbed or threatened cries out after this (s).
pub const CRY_AFTER_S: f32 = 3.0;
/// How long the fright lasts (s).
const AFRAID_S: f32 = 40.0;
/// Folk this near who see the knife out shout for the watch (m).
pub const SEEN_M: f64 = 14.0;
/// The warning is this much harder than the threat.
pub const WARN_HARDER: f32 = 20.0;
/// How often the slow looks run (s).
const EVERY_S: f32 = 0.5;
/// The animation's: kneeling with the hands up while up.
const SURRENDER: &str = "surrender";
/// The trades whose people have more nerve (a role containing one of these).
const STEADY: [&str; 8] = [
    "smith",
    "woodcutter",
    "farmer",
    "field hand",
    "carpenter",
    "guard",
    "stable",
    "farrier",
];

/// The hero with the knife out at someone.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Menacing {
    pub victim: Entity,
    pub t: f32,
    /// Someone else has seen it and cried out.
    seen: bool,
}

/// What came of being warned to keep quiet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warned {
    Held,
    WillTalk,
}

/// One on their knees with their hands up before the hero's knife.
#[derive(Component, Debug, Clone, Copy)]
pub struct Cowed {
    pub by: Entity,
    pub t: f32,
    /// Their purse taken (its chits).
    pub robbed: Option<u64>,
    pub warned: Option<Warned>,
    controller: Option<CharacterController>,
    active: Option<bool>,
    order: Option<NpcOrder>,
}

/// One backing off with their hands up, about to run.
#[derive(Component, Debug, Clone, Copy)]
pub struct BackingOff {
    pub by: Entity,
    pub t: f32,
}

/// Up again after the knife: what they will do about it, and when.
#[derive(Component, Debug, Clone, Copy)]
pub struct Shaken {
    pub by: Entity,
    pub t: f32,
    pub robbed: Option<u64>,
    pub quiet: bool,
}

/// The prompt by whoever the hero could threaten, or is threatening.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct ThreatPrompt {
    act: Act,
    who: Option<Entity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Threaten,
    TakePurse,
    Warn,
    LetGo,
}

/// Whom the hero has the knife out at.
pub fn menacing(world: &World) -> Option<Entity> {
    world.get_resource::<Menacing>().map(|m| m.victim)
}

/// Whether `e` kneels cowed.
pub fn cowed(world: &World, e: Entity) -> bool {
    world.get::<Cowed>(e).is_some()
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn say(world: &mut World, who: Entity, to: Option<Entity>, mood: &str, line: &str) {
    let speaker = name_of(world, who);
    world.write_message(SpokenLine {
        mood: mood.into(),
        to,
        ..SpokenLine::new(who, speaker, line)
    });
}

fn note(world: &mut World, kind: ToastKind, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(world, kind, icon, title, text, 4.5);
    }
}

fn story(world: &mut World, kind: &str, actor: Entity, target: Entity, item: &str, amount: f64) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target: Some(target),
        item: item.into(),
        amount,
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

/// A blade on the hero: one in the main hand, or a dagger in the pack.
pub fn blade_on(world: &World, h: Entity) -> bool {
    let (Some(records), Some(b)) = (
        world.get_resource::<RpgRecords>(),
        world.get::<Belongings>(h),
    ) else {
        return false;
    };
    let in_hand = b.main_hand(records).is_some_and(|d| {
        d.category == "weapon"
            && !d.thrown
            && d.range_m <= 0.0
            && d.damage_kinds
                .iter()
                .any(|k| matches!(k, DamageKind::Slash | DamageKind::Pierce))
    });
    in_hand
        || b.stacks.iter().any(|s| {
            records
                .items
                .get(&s.item)
                .is_some_and(|d| d.class == ItemClass::Dagger)
        })
}

/// The hero's weapons are out.
fn arms_out(world: &World) -> bool {
    world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
}

/// What would stop the hero threatening anyone now.
fn busy(world: &World) -> bool {
    crate::tend::tending(world).is_some()
        || crate::bound::tying(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::frisk::frisking(world).is_some()
        || crate::strip::stripping(world).is_some()
        || crate::bodies::carrying(world).is_some()
        || crate::bodies::putting_away(world)
        || crate::drag::dragging(world).is_some()
        || crate::turn_over::rolling(world)
        || crate::takedown::busy(world)
        || crate::above::busy(world)
        || crate::bell::busy(world)
}

/// Whether `e` is someone to threaten: one of the people, awake, on their feet and free.
fn threatenable(world: &World, e: Entity) -> bool {
    world.get::<crate::people::Person>(e).is_some()
        && world.get::<crate::Hero>(e).is_none()
        && world.get::<engine_npc::companion::Companion>(e).is_none()
        && crate::bodies::body(world, e).is_none()
        && !crate::bodies::hidden(world, e)
        && !crate::bound::bound(world, e)
        && !crate::escort::marched(world, e)
        && !crate::tend::fainted(world, e)
        && !engine_rpg::takedowns::senseless(world, e)
        && world.get::<crate::bodies::Waking>(e).is_none()
        && world.get::<Shaken>(e).is_none()
        && world.get::<BackingOff>(e).is_none()
}

/// The one face to face with the hero, to threaten now.
pub fn reachable(world: &mut World, h: Entity) -> Option<Entity> {
    if busy(world) || menacing(world).is_some() || !arms_out(world) || !blade_on(world, h) {
        return None;
    }
    let me = feet(world, h)?;
    let ahead = crate::flow::facing(world, h);
    let near: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<crate::people::Person>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    near.into_iter()
        .filter(|(e, p)| {
            let d = (*p - me).with_y(0.0);
            d.length() <= REACH_M
                && (p.y - me.y).abs() < 1.0
                && ahead.dot(d.as_vec3().normalize_or_zero()) >= AHEAD_DOT
                && threatenable(world, *e)
        })
        .min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)))
        .map(|(e, _)| e)
}

/// Their nerve against the hero's Intimidation (the rules' difficulty, 0 = anyone's).
pub fn difficulty(world: &World, e: Entity) -> f32 {
    let role = world
        .get::<crate::people::Person>(e)
        .and_then(|p| {
            world
                .get_resource::<crate::people::People>()
                .and_then(|people| people.0.get(&p.id).map(|d| d.role.to_lowercase()))
        })
        .unwrap_or_default();
    let steady = STEADY.iter().any(|s| role.contains(s));
    5.0 + if steady { 25.0 } else { 0.0 }
}

/// The hero's Intimidation tried against `difficulty` (the rules' roll, which teaches it).
fn roll(world: &mut World, e: Entity, difficulty: f32) -> bool {
    let t = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64());
    let seed = e.to_bits() ^ (t * 1000.0) as u64;
    call_api(
        world,
        "rpg.roll_check",
        json!({"skill": "intimidation", "difficulty": difficulty, "seed": seed,
               "subject": "threat"}),
    )
    .ok()
    .and_then(|v| v["passed"].as_bool())
    .unwrap_or(false)
}

/// Turns `e` to face `to`.
fn face(world: &mut World, e: Entity, to: DVec3) {
    let Some(at) = feet(world, e) else { return };
    if let Some(q) = crate::alarm::facing_turn((to - at).as_vec3())
        && let Some(mut t) = world.get_mut::<Transform>(e)
    {
        t.rotation = q;
    }
}

/// The hero draws on `victim`: `cow` forces how it goes (the tour's), else it is rolled. False
/// if they can't.
pub fn threaten(world: &mut World, victim: Entity, cow: Option<bool>) -> bool {
    let Some(h) = hero(world) else { return false };
    if busy(world) || menacing(world).is_some() || !threatenable(world, victim) {
        return false;
    }
    let (Some(me), Some(them)) = (feet(world, h), feet(world, victim)) else {
        return false;
    };
    // The weapon put up, the knife out and held low at them.
    if arms_out(world) {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    crate::flow::face(world, h, (them - me).as_vec3());
    param(world, h, clip::MENACE, 1.0);
    world.insert_resource(Menacing {
        victim,
        t: 0.0,
        seen: false,
    });
    face(world, victim, me);
    let name = name_of(world, victim);
    if crate::patrols::is_guard(world, victim) {
        say(
            world,
            victim,
            Some(h),
            "shout",
            "Put that away! You're under arrest!",
        );
        story(world, "threatened", h, victim, "arrest", 0.0);
        story(world, "crime", h, victim, "assault", 1.0);
        story(world, "witnessed", h, victim, "assault", 1.0);
        crate::watch::watchful(world, victim, "threatened");
        put_away(world);
        note(
            world,
            ToastKind::Bad,
            "dagger",
            &format!("You drew on {name}"),
            "A knife at the watch: the hue is up.",
        );
        return true;
    }
    if crate::bound::outlaw(world, victim) {
        say(
            world,
            victim,
            Some(h),
            "shout",
            "You picked the wrong mark.",
        );
        if let Some(mut b) = world.get_mut::<NpcBrain>(victim) {
            b.order = Some(NpcOrder::Attack {
                target: h.to_bits(),
            });
        }
        story(world, "threatened", h, victim, "fought", 0.0);
        put_away(world);
        return true;
    }
    let cowed_now = cow.unwrap_or_else(|| {
        let d = difficulty(world, victim);
        roll(world, victim, d)
    });
    if cowed_now {
        kneel(world, victim, h);
        say(
            world,
            victim,
            Some(h),
            "",
            "Please! Don't hurt me! Take what you want!",
        );
        story(world, "threatened", h, victim, "cowed", 0.0);
    } else {
        back_off(world, victim, h);
        story(world, "threatened", h, victim, "backed_off", 0.0);
    }
    true
}

/// `victim` goes down on their knees with their hands up, held there.
fn kneel(world: &mut World, victim: Entity, h: Entity) {
    let order = world.get::<NpcBrain>(victim).and_then(|b| b.order);
    let mut ent = world.entity_mut(victim);
    ent.remove::<engine_npc::errands::Errand>();
    let controller = ent.take::<CharacterController>();
    let active = ent.get_mut::<engine_npc::Npc>().map(|mut n| {
        let was = n.active;
        n.active = false;
        was
    });
    if let Some(mut r) = ent.get_mut::<Ragdoll>() {
        r.weight = 0.0;
    }
    ent.insert(Cowed {
        by: h,
        t: 0.0,
        robbed: None,
        warned: None,
        controller,
        active,
        order,
    });
    if let Some(p) = feet(world, victim)
        && let Some(mut b) = world.get_mut::<NpcBrain>(victim)
    {
        b.order = Some(NpcOrder::Hold { at: p });
    }
    param(world, victim, "speed", 0.0);
    param(world, victim, SURRENDER, 1.0);
}

/// `victim` backs off with their hands up, about to run.
fn back_off(world: &mut World, victim: Entity, h: Entity) {
    let (Some(vp), Some(hp)) = (feet(world, victim), feet(world, h)) else {
        return;
    };
    let away = (vp - hp).with_y(0.0).normalize_or(DVec3::X);
    let to = vp + away * BACK_OFF_M;
    let errand = call_api(
        world,
        "npc.errand",
        json!({"who": victim.to_bits(), "task": "go_to", "at": [to.x, to.y, to.z],
               "facing": [hp.x, hp.y, hp.z], "run": false, "name": "rpg.back_off"}),
    )
    .is_ok();
    if !errand && let Some(mut b) = world.get_mut::<NpcBrain>(victim) {
        b.order = Some(NpcOrder::MoveTo { at: to });
    }
    param(world, victim, clip::PLACATE, 1.0);
    world
        .entity_mut(victim)
        .insert(BackingOff { by: h, t: 0.0 });
    say(
        world,
        victim,
        Some(h),
        "",
        "Easy, friend... there's no need for that.",
    );
}

/// The knife comes down: one cowed gets up and is shaken (they will cry out, or keep quiet).
pub fn put_away(world: &mut World) {
    let Some(m) = world.remove_resource::<Menacing>() else {
        return;
    };
    if let Some(h) = hero(world) {
        param(world, h, clip::MENACE, 0.0);
    }
    release(world, m.victim);
}

/// One cowed is let up: their walking back, and shaken.
fn release(world: &mut World, e: Entity) {
    let Some(c) = world.get::<Cowed>(e).copied() else {
        return;
    };
    let mut ent = world.entity_mut(e);
    ent.remove::<Cowed>();
    if let Some(ctrl) = c.controller {
        ent.insert(ctrl);
    }
    if let (Some(was), Some(mut n)) = (c.active, ent.get_mut::<engine_npc::Npc>()) {
        n.active = was;
    }
    ent.insert(Shaken {
        by: c.by,
        t: 0.0,
        robbed: c.robbed,
        quiet: c.warned == Some(Warned::Held),
    });
    if let Some(mut b) = world.get_mut::<NpcBrain>(e)
        && matches!(b.order, Some(NpcOrder::Hold { .. }) | None)
    {
        b.order = c.order;
    }
    param(world, e, SURRENDER, 0.0);
}

/// The hero takes the purse of the one cowed: their chits are the hero's.
pub fn take_purse(world: &mut World, victim: Entity) -> u64 {
    let Some(h) = hero(world) else { return 0 };
    if world
        .get::<Cowed>(victim)
        .is_none_or(|c| c.robbed.is_some())
    {
        return 0;
    }
    let chits = world.get::<Belongings>(victim).map_or(0, |b| b.chits);
    if let Some(mut b) = world.get_mut::<Belongings>(victim) {
        b.chits = 0;
        b.dirty = true;
    }
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.chits += chits;
        b.dirty = true;
    }
    param(world, victim, PURSE_ON_BELT, 0.0);
    if let Some(mut c) = world.get_mut::<Cowed>(victim) {
        c.robbed = Some(chits);
    }
    say(world, victim, Some(h), "", "Take it! Just take it!");
    story(world, "robbed", h, victim, "purse", chits as f64);
    let name = name_of(world, victim);
    note(
        world,
        ToastKind::Info,
        "coins",
        &format!("{name}'s purse"),
        &if chits > 0 {
            engine_rpg::items::money_text(chits)
        } else {
            "Empty.".to_string()
        },
    );
    chits
}

/// The hero warns the one cowed to keep quiet: `held` forces how it goes (the tour's).
pub fn warn(world: &mut World, victim: Entity, held: Option<bool>) -> Option<Warned> {
    let h = hero(world)?;
    if world
        .get::<Cowed>(victim)
        .is_none_or(|c| c.warned.is_some())
    {
        return None;
    }
    let kept = held.unwrap_or_else(|| {
        let d = difficulty(world, victim) + WARN_HARDER;
        roll(world, victim, d)
    });
    let w = if kept { Warned::Held } else { Warned::WillTalk };
    if let Some(mut c) = world.get_mut::<Cowed>(victim) {
        c.warned = Some(w);
    }
    let name = name_of(world, victim);
    if kept {
        say(
            world,
            victim,
            Some(h),
            "",
            "Not a word. Not to anyone, I swear it.",
        );
        note(
            world,
            ToastKind::Good,
            "dagger",
            &format!("{name} will keep quiet"),
            "Frightened enough to hold their tongue.",
        );
    } else {
        say(world, victim, Some(h), "", "Y-yes. Not a word.");
        note(
            world,
            ToastKind::Bad,
            "dagger",
            &format!("{name} won't keep quiet"),
            "They swear it, but their eyes say otherwise.",
        );
    }
    Some(w)
}

/// The knife out: it comes down when the hero walks off (`Update`).
fn menace_on(world: &mut World) {
    let Some(mut m) = world.get_resource::<Menacing>().copied() else {
        return;
    };
    m.t += world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else {
        world.remove_resource::<Menacing>();
        return;
    };
    let gone = world.get_entity(m.victim).is_err()
        || crate::bodies::body(world, m.victim).is_some()
        || feet(world, h)
            .zip(feet(world, m.victim))
            .is_none_or(|(a, b)| a.distance(b) > LEFT_M);
    // Their back turned and walking off, or out of reach: it's over.
    if gone || (world.get::<BackingOff>(m.victim).is_none() && !cowed(world, m.victim)) {
        put_away(world);
        return;
    }
    world.insert_resource(m);
}

/// The hero stays a walk while the knife is out (`FixedUpdate`, between the movement's intent
/// and its acting).
fn steer(world: &mut World) {
    if !world.contains_resource::<Menacing>() {
        return;
    }
    let Some(h) = hero(world) else { return };
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        i.sprint = false;
        i.jump = false;
        i.dash_to = None;
        i.attack = None;
    }
}

/// The cowed count their time; those backing off turn and run; those up again cry out
/// (`Update`).
fn after(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let cowed: Vec<Entity> = world
        .query_filtered::<Entity, With<Cowed>>()
        .iter(world)
        .collect();
    for e in cowed {
        if let Some(mut c) = world.get_mut::<Cowed>(e) {
            c.t += dt;
        }
        if menacing(world) != Some(e) {
            release(world, e);
        }
    }
    let backing: Vec<(Entity, BackingOff)> = world
        .query::<(Entity, &BackingOff)>()
        .iter(world)
        .map(|(e, b)| (e, *b))
        .collect();
    for (e, mut b) in backing {
        b.t += dt;
        if b.t < BACK_OFF_S {
            world.entity_mut(e).insert(b);
            continue;
        }
        world.entity_mut(e).remove::<BackingOff>();
        param(world, e, clip::PLACATE, 0.0);
        if menacing(world) == Some(e) {
            world.remove_resource::<Menacing>();
            if let Some(h) = hero(world) {
                param(world, h, clip::MENACE, 0.0);
            }
        }
        cry_knife(world, e, b.by);
    }
    let shaken: Vec<(Entity, Shaken)> = world
        .query::<(Entity, &Shaken)>()
        .iter(world)
        .map(|(e, s)| (e, *s))
        .collect();
    for (e, mut s) in shaken {
        s.t += dt;
        if s.t < CRY_AFTER_S {
            world.entity_mut(e).insert(s);
            continue;
        }
        world.entity_mut(e).remove::<Shaken>();
        if s.quiet {
            story(
                world,
                "kept_quiet",
                e,
                s.by,
                "",
                s.robbed.unwrap_or(0) as f64,
            );
            world.write_message(MindEffect {
                target: e,
                kind: MindKind::Fear,
                secs: AFRAID_S,
                source: Some(s.by),
            });
            continue;
        }
        match s.robbed {
            Some(n) => {
                say(
                    world,
                    e,
                    Some(s.by),
                    "shout",
                    "Thief! I've been robbed! Watch! Watch!",
                );
                story(world, "crime", s.by, e, "chit", n.max(1) as f64);
                story(world, "witnessed", s.by, e, "assault", 1.0);
                crate::watch::watchful(world, e, "robbed");
                world.write_message(MindEffect {
                    target: e,
                    kind: MindKind::Fear,
                    secs: AFRAID_S,
                    source: Some(s.by),
                });
            }
            None => cry_knife(world, e, s.by),
        }
    }
}

/// `e` runs, crying that the hero drew a knife on them.
fn cry_knife(world: &mut World, e: Entity, by: Entity) {
    say(
        world,
        e,
        Some(by),
        "shout",
        "Help! Watch! They've got a knife!",
    );
    story(world, "witnessed", by, e, "assault", 1.0);
    crate::watch::watchful(world, e, "threatened");
    world.write_message(MindEffect {
        target: e,
        kind: MindKind::Fear,
        secs: AFRAID_S,
        source: Some(by),
    });
}

/// Whoever else sees the knife out at someone shouts for the watch (`Update`, now and then).
fn witnesses(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S;
    let Some(m) = world.get_resource::<Menacing>().copied() else {
        return;
    };
    if m.seen {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(me) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let vis = crate::sneak::light_on(world, h);
    let near: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform), With<crate::people::Person>>()
        .iter(world)
        .filter(|(e, t)| *e != m.victim && *e != h && t.translation.distance(me) <= SEEN_M)
        .map(|(e, _)| e)
        .collect();
    let who = near.into_iter().find(|&e| {
        threatenable(world, e)
            && !crate::bound::outlaw(world, e)
            && crate::bodies::sees(world, e, h, me, vis, SEEN_M / crate::bodies::FIND_M)
    });
    let Some(who) = who else { return };
    if let Some(mut m) = world.get_resource_mut::<Menacing>() {
        m.seen = true;
    }
    let victim = name_of(world, m.victim);
    let first = victim.split(' ').next().unwrap_or("them").to_string();
    say(
        world,
        who,
        Some(h),
        "shout",
        &format!("Leave {first} be! Watch! Watch!"),
    );
    story(world, "crime", h, who, "assault", 1.0);
    story(world, "witnessed", h, who, "assault", 1.0);
    crate::watch::watchful(world, who, "threatened");
    let speaker = name_of(world, who);
    note(
        world,
        ToastKind::Bad,
        "dagger",
        &format!("{speaker} saw the knife"),
        &format!("Seen drawing on {victim}: the hue is up."),
    );
}

/// The prompt: "Threaten X" face to face, then over one cowed "Take X's purse", "Warn X to
/// keep quiet" and "Let X go" (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let now = match world.get_resource::<Menacing>().copied() {
        Some(m) => match world.get::<Cowed>(m.victim).copied() {
            Some(c) => {
                let purse = world
                    .get::<Belongings>(m.victim)
                    .is_some_and(|b| b.chits > 0);
                let act = if c.robbed.is_none() && purse {
                    Act::TakePurse
                } else if c.robbed.is_some() && c.warned.is_none() {
                    Act::Warn
                } else {
                    Act::LetGo
                };
                ThreatPrompt {
                    act,
                    who: Some(m.victim),
                }
            }
            None => ThreatPrompt {
                act: Act::Threaten,
                who: None,
            },
        },
        None => ThreatPrompt {
            act: Act::Threaten,
            who: reachable(world, h),
        },
    };
    let verb = now.who.map(|e| {
        let name = name_of(world, e);
        match now.act {
            Act::Threaten => format!("Threaten {name}"),
            Act::TakePurse => format!("Take {name}'s purse"),
            Act::Warn => format!("Warn {name} to keep quiet"),
            Act::LetGo => format!("Let {name} go"),
        }
    });
    // Before their chest, a little toward the hero (so it, not their talk, is picked).
    let spot = now.who.and_then(|e| {
        let (them, me) = (feet(world, e)?, feet(world, h)?);
        let toward = (me - them).with_y(0.0).normalize_or(DVec3::Z);
        Some(them + toward * 0.5 + DVec3::Y * 1.1)
    });
    let found = {
        let mut q = world.query::<(Entity, &ThreatPrompt)>();
        q.iter(world).next().map(|(e, r)| (e, *r))
    };
    let (pe, was) = match found {
        Some(f) => f,
        None => {
            let blank = ThreatPrompt {
                act: Act::Threaten,
                who: None,
            };
            let e = world
                .spawn((
                    Name::new("threaten"),
                    blank,
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "threaten".into(),
                        reach_m: 3.0,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, blank)
        }
    };
    if now != was {
        if let Some(mut i) = world.get_mut::<Interactable>(pe) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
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
    for u in uses {
        let Some(p) = world.get::<ThreatPrompt>(u.target).copied() else {
            continue;
        };
        let Some(e) = p.who else { continue };
        match p.act {
            Act::Threaten => {
                threaten(world, e, None);
            }
            Act::TakePurse => {
                take_purse(world, e);
            }
            Act::Warn => {
                warn(world, e, None);
            }
            Act::LetGo => put_away(world),
        }
    }
}

/// What the tour logs.
pub fn summary(world: &mut World) -> String {
    let mut out = Vec::new();
    if let Some(m) = world.get_resource::<Menacing>().copied() {
        out.push(format!(
            "knife out at {} {:.1}s",
            name_of(world, m.victim),
            m.t
        ));
    }
    let cowed: Vec<(Entity, Cowed)> = world
        .query::<(Entity, &Cowed)>()
        .iter(world)
        .map(|(e, c)| (e, *c))
        .collect();
    for (e, c) in cowed {
        out.push(format!(
            "{} cowed {:.1}s robbed {:?} warned {:?}",
            name_of(world, e),
            c.t,
            c.robbed,
            c.warned
        ));
    }
    let backing: Vec<Entity> = world
        .query_filtered::<Entity, With<BackingOff>>()
        .iter(world)
        .collect();
    for e in backing {
        out.push(format!("{} backing off", name_of(world, e)));
    }
    let shaken: Vec<(Entity, Shaken)> = world
        .query::<(Entity, &Shaken)>()
        .iter(world)
        .map(|(e, s)| (e, *s))
        .collect();
    for (e, s) in shaken {
        out.push(format!(
            "{} shaken {:.1}s quiet {}",
            name_of(world, e),
            s.t,
            s.quiet
        ));
    }
    out.join("; ")
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (offer, use_prompt, menace_on, after, witnesses).chain(),
    )
    .add_systems(
        FixedUpdate,
        steer.after(MovementSet::Intent).before(MovementSet::Act),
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
        crate::lids::register(&mut app);
        crate::takedown::register(&mut app);
        crate::bodies::register(&mut app);
        register(&mut app);
        let people = crate::people::records(&mut app.world);
        app.world.insert_resource(people);
        app.world.insert_resource(crate::archery::Arms::default());
        app.world.resource_mut::<crate::archery::Arms>().out = true;
        app
    }

    /// The hero at the origin facing −Z with a dirk in the pack.
    fn hero(app: &mut App) -> Entity {
        let mut b = Belongings::default();
        b.stacks.push(Stack::new("dirk", 1));
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                b,
                Transform::from_translation(DVec3::Y * 0.95),
            ))
            .id()
    }

    /// `id` a step and a half ahead of the hero, facing them, with `chits`.
    fn before(app: &mut App, name: &str, id: &str, chits: u64) -> Entity {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(DVec3::new(0.0, 0.0, -1.5))
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                engine_rpg::Vitals::default(),
                engine_npc::NpcBrain::default(),
                crate::people::Person { id: id.into() },
                Belongings {
                    chits,
                    ..Default::default()
                },
            ))
            .id()
    }

    fn run(app: &mut App, n: usize, cursor: &mut MessageCursor<StoryEvent>) -> Vec<StoryEvent> {
        let mut out = Vec::new();
        for _ in 0..n {
            app.update();
            let m = app.world.resource::<Messages<StoryEvent>>();
            out.extend(cursor.read(m).cloned());
        }
        out
    }

    fn told(events: &[StoryEvent], kind: &str, item: &str, target: Entity) -> bool {
        events
            .iter()
            .any(|s| s.kind == kind && s.item == item && s.target == Some(target))
    }

    fn p(app: &App, e: Entity, name: &str) -> f32 {
        app.world
            .get::<AnimationParams>(e)
            .map_or(0.0, |p| p.get(name))
    }

    fn prompt(app: &mut App) -> Option<String> {
        let mut q = app
            .world
            .query_filtered::<&Interactable, With<ThreatPrompt>>();
        q.iter(&app.world)
            .next()
            .filter(|i| i.enabled)
            .map(|i| i.verb.clone())
    }

    /// Cowed, he kneels with his hands up; his purse is the hero's, he swears to keep quiet
    /// and, let go, keeps it.
    #[test]
    fn one_cowed_kneels_gives_up_his_purse_and_keeps_quiet() {
        let mut app = app();
        let mut seen = MessageCursor::<StoryEvent>::default();
        let h = hero(&mut app);
        let v = before(&mut app, "Merrit Penn", "merrit", 90);
        app.update();
        assert_eq!(reachable(&mut app.world, h), Some(v));
        assert_eq!(prompt(&mut app).as_deref(), Some("Threaten Merrit Penn"));
        // Weapons put away, no threat.
        app.world.resource_mut::<crate::archery::Arms>().out = false;
        assert_eq!(reachable(&mut app.world, h), None);
        app.world.resource_mut::<crate::archery::Arms>().out = true;
        assert!(threaten(&mut app.world, v, Some(true)));
        let events = run(&mut app, 2, &mut seen);
        assert!(told(&events, "threatened", "cowed", v));
        assert_eq!(menacing(&app.world), Some(v));
        assert!(cowed(&app.world, v));
        assert_eq!(p(&app, v, SURRENDER), 1.0);
        assert_eq!(p(&app, h, clip::MENACE), 1.0);
        assert_eq!(
            prompt(&mut app).as_deref(),
            Some("Take Merrit Penn's purse")
        );
        assert_eq!(take_purse(&mut app.world, v), 90);
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 90);
        assert_eq!(app.world.get::<Belongings>(v).unwrap().chits, 0);
        app.update();
        assert_eq!(
            prompt(&mut app).as_deref(),
            Some("Warn Merrit Penn to keep quiet")
        );
        assert_eq!(warn(&mut app.world, v, Some(true)), Some(Warned::Held));
        app.update();
        assert_eq!(prompt(&mut app).as_deref(), Some("Let Merrit Penn go"));
        put_away(&mut app.world);
        assert!(!cowed(&app.world, v));
        assert_eq!(p(&app, v, SURRENDER), 0.0);
        assert_eq!(p(&app, h, clip::MENACE), 0.0);
        let events = run(&mut app, (CRY_AFTER_S / 0.05) as usize + 3, &mut seen);
        assert!(events.iter().any(|s| s.kind == "kept_quiet"));
        assert!(
            !events
                .iter()
                .any(|s| s.kind == "crime" || s.kind == "witnessed")
        );
    }

    /// Robbed and only half frightened, he cries thief once the hero walks off.
    #[test]
    fn robbed_and_left_he_cries_thief() {
        let mut app = app();
        let mut seen = MessageCursor::<StoryEvent>::default();
        let h = hero(&mut app);
        let v = before(&mut app, "Merrit Penn", "merrit", 90);
        app.update();
        assert!(threaten(&mut app.world, v, Some(true)));
        app.update();
        take_purse(&mut app.world, v);
        assert_eq!(warn(&mut app.world, v, Some(false)), Some(Warned::WillTalk));
        // Walked off: the knife comes down and he gets up.
        crate::flow::place_hero(&mut app.world, h, DVec3::new(0.0, 0.0, 6.0), Vec3::Z);
        let events = run(&mut app, (CRY_AFTER_S / 0.05) as usize + 4, &mut seen);
        assert_eq!(menacing(&app.world), None);
        assert!(!cowed(&app.world, v));
        assert!(told(&events, "crime", "chit", v));
        assert!(told(&events, "witnessed", "assault", v));
    }

    /// Not cowed, she backs off with her hands up, then runs crying the knife.
    #[test]
    fn not_cowed_she_backs_off_and_runs() {
        let mut app = app();
        let mut seen = MessageCursor::<StoryEvent>::default();
        let h = hero(&mut app);
        let v = before(&mut app, "Hild Saddler", "hild", 10);
        app.update();
        assert!(threaten(&mut app.world, v, Some(false)));
        let events = run(&mut app, 2, &mut seen);
        assert!(told(&events, "threatened", "backed_off", v));
        assert!(app.world.get::<BackingOff>(v).is_some());
        assert_eq!(p(&app, v, clip::PLACATE), 1.0);
        assert_eq!(prompt(&mut app), None, "nothing to take from her");
        let events = run(&mut app, (BACK_OFF_S / 0.05) as usize + 3, &mut seen);
        assert_eq!(p(&app, v, clip::PLACATE), 0.0);
        assert_eq!(menacing(&app.world), None);
        assert_eq!(p(&app, h, clip::MENACE), 0.0);
        assert!(told(&events, "witnessed", "assault", v));
    }

    /// An outlaw draws on the hero; the watch won't be cowed and the hue is up.
    #[test]
    fn an_outlaw_fights_and_the_watch_arrests() {
        let mut app = app();
        let mut seen = MessageCursor::<StoryEvent>::default();
        let h = hero(&mut app);
        let sorrel = before(&mut app, "Old Sorrel", "old_sorrel", 40);
        app.update();
        assert!(threaten(&mut app.world, sorrel, None));
        assert_eq!(menacing(&app.world), None);
        assert_eq!(
            app.world.get::<NpcBrain>(sorrel).unwrap().order,
            Some(NpcOrder::Attack {
                target: h.to_bits()
            })
        );
        app.world.despawn(sorrel);
        let edda = before(&mut app, "Edda Brand", "edda", 5);
        app.world.entity_mut(edda).insert(
            engine_npc::days::Resident::new("npc.edda", Default::default())
                .of("faction.village_watch"),
        );
        app.update();
        assert!(threaten(&mut app.world, edda, None));
        let events = run(&mut app, 2, &mut seen);
        assert!(told(&events, "threatened", "arrest", edda));
        assert!(told(&events, "crime", "assault", edda));
        assert!(!cowed(&app.world, edda));
    }
}
