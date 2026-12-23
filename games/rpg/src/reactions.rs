//! Companions answering what the hero does, and greeting them (round 51, with the animation's
//! greetings and gestures, its rounds 91 and 92).
//!
//! * **A nod or a look.** When one of the party approves of something the hero did (the
//!   rules' `Approval`), they nod (`nod_yes`); when they disapprove, they shake their head
//!   (`shake_head`), and over a deed they mind ([`FOLD_AT`] or worse: theft, a lock picked,
//!   murder) they fold their arms (`cross_arms`) for [`FOLD_S`] and say so. What they like
//!   they mention now and then ([`REMARK_EVERY_S`]). One answer each per [`EVERY_S`].
//! * **A look before it's done.** A deed they mind under way where they can see it (a lock
//!   being picked, a hand in someone's pockets, a knife out at someone) gets a shake of the
//!   head and a word ("Leave that lock be."), once each time; the approval moves only when it
//!   is done.
//! * **Shaking on it.** Hired (`Joined`) by a hero standing near ([`HIRED_NEAR_M`]), the new
//!   one steps up face to face and they shake hands on it (`shake_hands` on both,
//!   `SHAKE_APART` apart): the hero held still, the companion let go by NPC AI's companion
//!   meanwhile; then they fall in.
//! * **Back again.** One of the party left behind (told to wait, or far off) for
//!   [`APART_H`] game hours greets the hero when they are together again: "There you are."
//!   and a nod, or, one who is Loyal or more ([`LOYAL_AT`]), an embrace (`embrace`,
//!   `EMBRACE_APART`).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::core::schedule::UpdateSet;
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::{MoveIntent, SpokenLine};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::companion::Companion;
use engine_rpg::{Party, RpgEvent};
use serde_json::json;

use crate::flow::hero;

/// One answer (a nod, a shake of the head) each this often at most (s).
pub const EVERY_S: f32 = 2.5;
/// A liked deed mentioned at most this often by each (s).
pub const REMARK_EVERY_S: f32 = 20.0;
/// An approval change this low or lower (a disliked deed) folds the arms ...
pub const FOLD_AT: i32 = -5;
/// ... for this long (s).
pub const FOLD_S: f32 = 7.0;
/// Hired by a hero this near, they shake on it (m).
pub const HIRED_NEAR_M: f64 = 5.0;
/// Stepping up to greet: put on the spot when this near, or after this long walking (m, s).
const SNAP_M: f64 = 0.25;
const WALK_S: f32 = 5.0;
/// Apart further than this (m) ...
pub const APART_M: f64 = 25.0;
/// ... for this long (game hours), they greet the hero when back this near (m).
pub const APART_H: f64 = 1.0;
pub const BACK_M: f64 = 3.0;
/// From this approval up (Loyal) a greeting after time apart is an embrace.
pub const LOYAL_AT: i32 = 50;
/// The party's whereabouts looked at this often (s).
const LOOK_EVERY_S: f32 = 0.5;

/// What they say of a deed (the rules' deed keys): liked, minded.
const REMARKS: &[(&str, &str, &str)] = &[
    (
        "theft",
        "Quick hands. Just don't make a habit of it.",
        "Put it back. I'm no thief's friend.",
    ),
    (
        "lockpicking",
        "Neat work on that lock.",
        "I don't hold with picking locks.",
    ),
    (
        "trespass",
        "In and out. Good.",
        "We've no business in here.",
    ),
    (
        "violence",
        "They had it coming.",
        "There was no call for that.",
    ),
    (
        "murder",
        "Done is done.",
        "That was murder, plain and simple.",
    ),
    (
        "bandits",
        "That's the road a little safer.",
        "We could have gone round them.",
    ),
    (
        "paid",
        "Coin on the nail. Good.",
        "That's short of what we said.",
    ),
    ("job", "Job done. I like that.", "You call that done?"),
    ("drink", "Now that's an ale.", "Steady on the drink."),
    ("deceit", "Smoothly told.", "Lies come back to bite."),
    ("a toast", "And to you.", ""),
];
/// What they say to a deed they mind while it is under way.
const WARNINGS: [(&str, &str); 3] = [
    ("lockpicking", "Leave that lock be."),
    ("theft", "Hands out of their pockets."),
    ("violence", "Put the knife away."),
];

/// When one of the party last answered with a gesture, and last said something (world s).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Answered {
    pub gesture: &'static str,
    pub at: f32,
    pub said_at: Option<f32>,
}

/// Arms folded at the hero, this long yet (s).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Folded {
    pub left: f32,
}

/// Far from the hero since this game hour.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Apart {
    pub since_h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Greet {
    Shake,
    Embrace,
}

impl Greet {
    pub fn clip(self) -> &'static str {
        match self {
            Greet::Shake => clip::SHAKE_HANDS,
            Greet::Embrace => clip::EMBRACE,
        }
    }

    pub fn secs(self) -> f32 {
        match self {
            Greet::Shake => clip::HANDSHAKE_SECS,
            Greet::Embrace => clip::EMBRACE_SECS,
        }
    }

    /// How far apart they stand for it, root to root, at the clips' 1.8 m.
    pub fn apart(self) -> f32 {
        match self {
            Greet::Shake => clip::SHAKE_APART,
            Greet::Embrace => clip::EMBRACE_APART,
        }
    }

    fn line(self) -> &'static str {
        match self {
            Greet::Shake => "Done, then. Lead on.",
            Greet::Embrace => "There you are! I was starting to think you weren't coming back.",
        }
    }
}

/// One of the party greeting the hero: stepping up (since `t` s), then the clip (since
/// `started` s). What was taken from them meanwhile.
#[derive(Component, Debug, Clone)]
pub struct Greeting {
    pub kind: Greet,
    pub t: f32,
    pub started: Option<f32>,
    /// Where they stand for the clip and the way from the hero to them, once it began.
    pub spot: Option<(DVec3, Vec3)>,
    companion: Option<Companion>,
    active: Option<bool>,
}

/// The hero held still for a greeting, and whether the player had them before.
#[derive(Resource, Debug, Clone, Copy)]
struct HeroHeld {
    controlled: bool,
}

/// Hires not shaken on for the next updates' worth of events (a scene that hires someone far
/// off, or the story's own business).
#[derive(Resource, Debug, Clone, Copy)]
struct Hush {
    left: u32,
}

/// The deeds under way already looked at, by whom they are done to (once each).
#[derive(Resource, Debug, Clone, Default)]
struct Warned {
    seen: Vec<(&'static str, Entity)>,
}

fn now(world: &World) -> f32 {
    world.resource::<Time>().elapsed_secs()
}

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let p = world.get::<Transform>(e)?.translation;
    Some(if world.get::<crate::Hero>(e).is_some() {
        p - DVec3::Y * 0.95
    } else {
        p
    })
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

fn say(world: &mut World, who: Entity, to: Entity, line: &str) {
    let speaker = world
        .get::<Name>(who)
        .map_or("Someone".to_string(), |n| n.as_str().to_string());
    world.write_message(SpokenLine {
        to: Some(to),
        ..SpokenLine::new(who, speaker, line)
    });
}

fn turn_to(facing: Vec3) -> Quat {
    let f = facing.with_y(0.0).normalize_or(Vec3::NEG_Z);
    Quat::from_rotation_y((-f.x).atan2(-f.z))
}

/// What one of the party says of `deed` (liked or minded); a word for any other.
pub fn remark(deed: &str, liked: bool) -> &'static str {
    match REMARKS.iter().find(|(d, _, _)| *d == deed) {
        Some(&(_, good, bad)) => {
            if liked {
                good
            } else {
                bad
            }
        }
        None if liked => "Good.",
        None => "I don't like that.",
    }
}

/// The hero's party, as they stand now: (body, approval, dislikes).
fn party(world: &World, h: Entity) -> Vec<(Entity, i32, Vec<String>)> {
    world.get::<Party>(h).map_or_else(Vec::new, |p| {
        p.members
            .iter()
            .filter_map(|m| {
                let e = m.who?;
                world
                    .get_entity(e)
                    .is_ok()
                    .then(|| (e, m.approval, m.dislikes.clone()))
            })
            .collect()
    })
}

/// Whether `e` can answer now: on their feet, near enough to have seen, not greeting.
fn able(world: &World, h: Entity, e: Entity) -> bool {
    let downed = world
        .get::<engine_npc::NpcVitals>(e)
        .is_some_and(|v| v.downed);
    let near = feet(world, e)
        .zip(feet(world, h))
        .is_some_and(|(a, b)| a.distance(b) <= engine_rpg::party::SEE_M);
    !downed && near && world.get::<Greeting>(e).is_none()
}

/// `e` answers a change of `delta` in what they think of the hero, over `deed`.
fn react(world: &mut World, h: Entity, e: Entity, delta: i32, deed: &str) {
    if delta == 0 || !able(world, h, e) {
        return;
    }
    let t = now(world);
    let last = world.get::<Answered>(e).copied();
    if last.is_some_and(|a| t - a.at < EVERY_S) {
        return;
    }
    let gesture = if delta > 0 {
        clip::NOD_YES
    } else {
        clip::SHAKE_HEAD
    };
    trigger(world, e, gesture);
    let minded = delta <= FOLD_AT;
    if minded {
        world.entity_mut(e).insert(Folded { left: FOLD_S });
        param(world, e, clip::CROSS_ARMS, 1.0);
    }
    let quiet = last
        .and_then(|a| a.said_at)
        .is_some_and(|s| t - s < REMARK_EVERY_S);
    let line = remark(deed, delta > 0);
    let said = (minded || (delta.abs() >= 3 && !quiet)) && !line.is_empty();
    if said {
        say(world, e, h, line);
    }
    world.entity_mut(e).insert(Answered {
        gesture,
        at: t,
        said_at: if said {
            Some(t)
        } else {
            last.and_then(|a| a.said_at)
        },
    });
}

/// The rules' word on the party: approval answered, the newly hired shaking on it (`Update`).
fn answer(world: &mut World, mut cursor: Local<MessageCursor<RpgEvent>>) {
    let evs: Vec<RpgEvent> = match world.get_resource::<Messages<RpgEvent>>() {
        Some(m) => cursor.read(m).cloned().collect(),
        None => return,
    };
    let hushed = match world.get_resource::<Hush>().copied() {
        Some(x) if x.left > 1 => {
            world.insert_resource(Hush { left: x.left - 1 });
            true
        }
        Some(_) => {
            world.remove_resource::<Hush>();
            true
        }
        None => false,
    };
    let Some(h) = hero(world) else { return };
    // Several changes at once (a deed told twice, two members): one answer each, by the sum.
    let mut moved: Vec<(Entity, i32, String, i32)> = Vec::new();
    for ev in evs {
        match ev {
            RpgEvent::Approval {
                who,
                member,
                delta,
                deed,
                ..
            } if who == h => match moved.iter_mut().find(|m| m.0 == member) {
                Some(m) => {
                    m.1 += delta;
                    if delta.abs() > m.3 {
                        m.2 = deed;
                        m.3 = delta.abs();
                    }
                }
                None => moved.push((member, delta, deed, delta.abs())),
            },
            RpgEvent::Joined { who, member, .. } if who == h && !hushed => {
                let near = feet(world, member)
                    .zip(feet(world, h))
                    .is_some_and(|(a, b)| a.distance(b) <= HIRED_NEAR_M);
                if near {
                    begin(world, member, Greet::Shake);
                }
            }
            _ => {}
        }
    }
    for (e, delta, deed, _) in moved {
        react(world, h, e, delta, &deed);
    }
}

/// Arms folded so long, then down again; at once in a fight (`Update`).
fn folds(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let fight = crate::rest::fight_on(world);
    let list: Vec<(Entity, Folded)> = world
        .query::<(Entity, &Folded)>()
        .iter(world)
        .map(|(e, f)| (e, *f))
        .collect();
    for (e, mut f) in list {
        f.left -= dt;
        if f.left <= 0.0 || fight {
            world.entity_mut(e).remove::<Folded>();
            param(world, e, clip::CROSS_ARMS, 0.0);
        } else {
            world.entity_mut(e).insert(f);
        }
    }
}

/// The deeds under way now: (deed, done to).
fn under_way(world: &World) -> Vec<(&'static str, Entity)> {
    let mut out = Vec::new();
    if let Some(p) = world.get_resource::<crate::thief::Picking>() {
        out.push(("lockpicking", p.target));
    }
    if let Some(p) = world.get_resource::<crate::thief::Pocketing>() {
        out.push(("theft", p.victim));
    }
    if let Some(v) = crate::threaten::menacing(world) {
        out.push(("violence", v));
    }
    out
}

/// A look at a deed they mind, while it is under way (`Update`).
fn warn(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let now_on = under_way(world);
    let mut warned = world.remove_resource::<Warned>().unwrap_or_default();
    warned.seen.retain(|s| now_on.contains(s));
    for (deed, to) in now_on {
        if warned.seen.contains(&(deed, to)) {
            continue;
        }
        warned.seen.push((deed, to));
        let line = WARNINGS
            .iter()
            .find(|(d, _)| *d == deed)
            .map_or("Don't.", |(_, l)| *l);
        for (e, _, dislikes) in party(world, h) {
            if !dislikes.iter().any(|d| d == deed) || !able(world, h, e) {
                continue;
            }
            trigger(world, e, clip::SHAKE_HEAD);
            say(world, e, h, line);
            let t = now(world);
            world.entity_mut(e).insert(Answered {
                gesture: clip::SHAKE_HEAD,
                at: t,
                said_at: Some(t),
            });
        }
    }
    world.insert_resource(warned);
}

/// Where `e` stands to greet the hero `kind`'s way: before them, toward where `e` is now.
fn meeting(world: &World, h: Entity, e: Entity, kind: Greet) -> Option<(DVec3, Vec3)> {
    let (me, them) = (feet(world, h)?, feet(world, e)?);
    let toward = (them - me).with_y(0.0);
    let dir = if toward.length() > 0.05 {
        toward.normalize().as_vec3()
    } else {
        crate::flow::facing(world, h)
    };
    let scale = (crate::takedown::scale(world, h) + crate::takedown::scale(world, e)) * 0.5;
    let at = me + (dir * kind.apart() * scale).as_dvec3();
    Some((DVec3::new(at.x, them.y, at.z), dir))
}

/// `e` of the party comes up to greet the hero `kind`'s way. False if not now (someone
/// greeting already, the hero sat or busy, a fight on).
pub fn begin(world: &mut World, e: Entity, kind: Greet) -> bool {
    let Some(h) = hero(world) else { return false };
    let busy = world.contains_resource::<HeroHeld>()
        || world.get::<crate::dining::Seated>(h).is_some()
        || world.get::<crate::riding::Mounted>(h).is_some()
        || crate::bodies::carrying(world).is_some()
        || crate::rest::fight_on(world);
    if busy || !able(world, h, e) {
        return false;
    }
    let Some((at, dir)) = meeting(world, h, e, kind) else {
        return false;
    };
    if world.entity_mut(e).take::<Folded>().is_some() {
        param(world, e, clip::CROSS_ARMS, 0.0);
    }
    let mut ent = world.entity_mut(e);
    let companion = ent.take::<Companion>();
    let active = ent.get_mut::<engine_npc::Npc>().map(|mut n| {
        let was = n.active;
        n.active = false;
        was
    });
    ent.insert((
        Greeting {
            kind,
            t: 0.0,
            started: None,
            spot: None,
            companion,
            active,
        },
        engine_npc::errands::Errand::new(engine_npc::errands::Task::GoTo {
            at,
            facing: Some(-dir),
            action: String::new(),
        })
        .named("rpg.greet"),
    ));
    // The hero stands still for it, turned to them.
    let mut hero_e = world.entity_mut(h);
    let controlled = hero_e.take::<PlayerControlled>().is_some();
    if let Some(mut m) = hero_e.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = hero_e.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
    crate::flow::face(world, h, dir);
    world.insert_resource(HeroHeld { controlled });
    true
}

/// The greeting over: what was taken given back, the companion falling in.
fn end(world: &mut World, e: Entity) {
    let Some(g) = world.get::<Greeting>(e).cloned() else {
        return;
    };
    let ours = world
        .get::<engine_npc::errands::Errand>(e)
        .is_some_and(|x| x.name == "rpg.greet");
    let mut ent = world.entity_mut(e);
    ent.remove::<Greeting>();
    if ours {
        ent.remove::<engine_npc::errands::Errand>();
    }
    if let Some(c) = g.companion {
        ent.insert(c);
    }
    if let (Some(was), Some(mut n)) = (g.active, ent.get_mut::<engine_npc::Npc>()) {
        n.active = was;
    }
    if let Some(h) = hero(world) {
        let seated = world.get::<crate::dining::Seated>(h).is_some();
        if let Some(held) = world.remove_resource::<HeroHeld>()
            && !seated
        {
            let mut hero_e = world.entity_mut(h);
            if held.controlled {
                hero_e.insert(PlayerControlled::default());
            }
            if let Some(mut m) = hero_e.get_mut::<Mover>() {
                m.disabled = false;
                m.reset_motion();
            }
        }
        let _ = call_api(
            world,
            "npc.companion",
            json!({"who": e.to_bits(), "leader": h.to_bits(), "command": "follow"}),
        );
    }
}

/// Every greeting over at once, and a hire just made not shaken on (a scene's fresh start).
pub fn cancel(world: &mut World) {
    let list: Vec<Entity> = world
        .query_filtered::<Entity, With<Greeting>>()
        .iter(world)
        .collect();
    for e in list {
        end(world, e);
    }
    world.remove_resource::<HeroHeld>();
    world.insert_resource(Hush { left: 3 });
}

/// Whether the hero stands held for a greeting.
pub fn holding(world: &World) -> bool {
    world.contains_resource::<HeroHeld>()
}

/// Greetings stepped up to, played and ended (`Update`).
fn greetings(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let list: Vec<(Entity, Greeting)> = world
        .query::<(Entity, &Greeting)>()
        .iter(world)
        .map(|(e, g)| (e, g.clone()))
        .collect();
    let Some(h) = hero(world) else {
        for (e, _) in list {
            end(world, e);
        }
        return;
    };
    let fight = crate::rest::fight_on(world);
    for (e, mut g) in list {
        if fight || world.get_entity(e).is_err() {
            end(world, e);
            continue;
        }
        match (g.started, g.spot) {
            (Some(s), Some((at, dir))) => {
                let s = s + dt;
                if s >= g.kind.secs() + 0.2 {
                    end(world, e);
                    continue;
                }
                // Both kept where the clip has them, face to face.
                hold(world, h, e, at, dir);
                if let Some(mut x) = world.get_mut::<Greeting>(e) {
                    x.started = Some(s);
                }
            }
            _ => {
                let Some((at, dir)) = meeting(world, h, e, g.kind) else {
                    end(world, e);
                    continue;
                };
                g.t += dt;
                let there = feet(world, e).is_some_and(|p| p.distance(at) < SNAP_M);
                if there || g.t >= WALK_S {
                    hold(world, h, e, at, dir);
                    // Their day holds them on the spot itself now, not short of it.
                    world.entity_mut(e).insert(
                        engine_npc::errands::Errand::new(engine_npc::errands::Task::GoTo {
                            at,
                            facing: Some(-dir),
                            action: String::new(),
                        })
                        .named("rpg.greet"),
                    );
                    trigger(world, h, g.kind.clip());
                    trigger(world, e, g.kind.clip());
                    say(world, e, h, g.kind.line());
                    g.started = Some(0.0);
                    g.spot = Some((at, dir));
                }
                if let Some(mut x) = world.get_mut::<Greeting>(e) {
                    x.t = g.t;
                    x.started = g.started;
                    x.spot = g.spot;
                }
            }
        }
    }
}

/// `e` put at `at` facing the hero, the hero turned to them.
fn hold(world: &mut World, h: Entity, e: Entity, at: DVec3, dir: Vec3) {
    let q = turn_to(-dir);
    if let Some(mut t) = world.get_mut::<Transform>(e)
        && (t.translation.distance(at) > 1e-4 || t.rotation.dot(q).abs() < 0.9999)
    {
        t.translation = at;
        t.rotation = q;
    }
    crate::flow::face(world, h, dir);
}

/// The party's whereabouts: apart a while, and together again (`Update`).
fn apart(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = LOOK_EVERY_S;
    let Some(h) = hero(world) else { return };
    let Some(me) = feet(world, h) else { return };
    let hours = engine_rpg::reputation::game_hours(world);
    for (e, approval, _) in party(world, h) {
        let Some(p) = feet(world, e) else { continue };
        let d = p.distance(me);
        let away = world.get::<Apart>(e).copied();
        match away {
            None if d > APART_M => {
                world.entity_mut(e).insert(Apart { since_h: hours });
            }
            Some(a) if d <= BACK_M => {
                world.entity_mut(e).remove::<Apart>();
                if hours - a.since_h < APART_H || !able(world, h, e) {
                    continue;
                }
                if approval >= LOYAL_AT && begin(world, e, Greet::Embrace) {
                    continue;
                }
                trigger(world, e, clip::NOD_YES);
                say(world, e, h, "There you are.");
                let t = now(world);
                world.entity_mut(e).insert(Answered {
                    gesture: clip::NOD_YES,
                    at: t,
                    said_at: Some(t),
                });
            }
            _ => {}
        }
    }
}

/// What the tour logs: each of the party's answer, arms, greeting and time apart.
pub fn summary(world: &mut World) -> String {
    let Some(h) = hero(world) else {
        return "no hero".into();
    };
    let mut out = Vec::new();
    for (e, approval, _) in party(world, h) {
        let name = world
            .get::<Name>(e)
            .map_or("?".to_string(), |n| n.as_str().to_string());
        let a = world.get::<Answered>(e).map(|a| a.gesture);
        let folded = world.get::<Folded>(e).map(|f| f.left);
        let g = world.get::<Greeting>(e).map(|g| (g.kind, g.t, g.started));
        let away = world.get::<Apart>(e).map(|a| a.since_h);
        let d = feet(world, e)
            .zip(feet(world, h))
            .map(|(a, b)| a.distance(b));
        out.push(format!(
            "{name}: approval {approval}, answered {a:?}, folded {folded:?}, greeting {g:?}, \
             apart since {away:?}, {d:.2?} m from the hero"
        ));
    }
    out.join("; ")
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (answer, warn, folds, apart, greetings)
            .chain()
            // After the rules' events of the frame are out, and the hired handed across.
            .after(UpdateSet::Logic)
            .after(crate::party::hand_across),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_rpg::RpgRecords;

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
        app
    }

    /// The hero, and Hob Garrow taken on beside them (liking pay, minding picked locks).
    fn hero_and_hob(app: &mut App, hob_at: DVec3) -> (Entity, Entity) {
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                Transform::from_translation(DVec3::Y * 0.95),
            ))
            .id();
        let hob = app
            .world
            .spawn((
                Name::new("Hob Garrow"),
                Transform::from_translation(hob_at),
                engine_npc::Npc::default(),
            ))
            .id();
        let party = Party {
            members: vec![engine_rpg::party::Member {
                who: Some(hob),
                name: "Hob Garrow".into(),
                likes: vec!["paid".into(), "drink".into()],
                dislikes: vec!["lockpicking".into()],
                ..Default::default()
            }],
        };
        app.world.entity_mut(h).insert(party);
        (h, hob)
    }

    fn cross(app: &App, e: Entity) -> f32 {
        app.world
            .get::<AnimationParams>(e)
            .map_or(0.0, |p| p.get(clip::CROSS_ARMS))
    }

    /// Paid, Hob nods; a lock picked in front of him, he shakes his head and folds his arms,
    /// and lets them down after a while.
    #[test]
    fn a_companion_nods_at_what_they_like_and_folds_their_arms_at_what_they_mind() {
        let mut app = app();
        let (h, hob) = hero_and_hob(&mut app, DVec3::new(2.0, 0.0, 0.0));
        app.update();
        engine_rpg::party::approve(&mut app.world, h, hob, "paid", None);
        app.update();
        app.update();
        let a = app.world.get::<Answered>(hob).copied().expect("answered");
        assert_eq!(a.gesture, clip::NOD_YES);
        assert!(a.said_at.is_some(), "a liked deed mentioned");
        assert_eq!(cross(&app, hob), 0.0);
        // Too soon after: no second answer.
        engine_rpg::party::approve(&mut app.world, h, hob, "drink", None);
        app.update();
        app.update();
        assert_eq!(app.world.get::<Answered>(hob).unwrap().at, a.at);
        for _ in 0..((EVERY_S * 20.0) as usize + 2) {
            app.update();
        }
        engine_rpg::party::approve(&mut app.world, h, hob, "lockpicking", None);
        app.update();
        app.update();
        let b = app.world.get::<Answered>(hob).copied().unwrap();
        assert_eq!(b.gesture, clip::SHAKE_HEAD);
        assert_eq!(cross(&app, hob), 1.0, "arms folded");
        for _ in 0..((FOLD_S * 20.0) as usize + 2) {
            app.update();
        }
        assert_eq!(cross(&app, hob), 0.0, "arms down again");
        assert!(app.world.get::<Folded>(hob).is_none());
    }

    /// Hired standing near, he steps up and they shake on it: the hero held still the while,
    /// then let go.
    #[test]
    fn hired_near_they_shake_on_it() {
        let mut app = app();
        let (h, hob) = hero_and_hob(&mut app, DVec3::new(0.0, 0.0, -1.1));
        app.update();
        app.world.write_message(RpgEvent::Joined {
            who: h,
            member: hob,
            name: "Hob Garrow".into(),
            wage: 10,
            days: 1,
        });
        app.update();
        assert!(app.world.get::<Greeting>(hob).is_some());
        assert!(
            app.world.get::<PlayerControlled>(h).is_none(),
            "the hero held"
        );
        // Near enough already: put on the spot and the clip begins.
        app.update();
        let g = app.world.get::<Greeting>(hob).unwrap();
        assert!(g.started.is_some(), "{g:?}");
        let p = app.world.get::<Transform>(hob).unwrap().translation;
        assert!(
            (p.with_y(0.0).length() - f64::from(clip::SHAKE_APART)).abs() < 0.02,
            "face to face: {p}"
        );
        for _ in 0..((clip::HANDSHAKE_SECS * 20.0) as usize + 8) {
            app.update();
        }
        assert!(app.world.get::<Greeting>(hob).is_none());
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the hero let go"
        );
        assert!(!app.world.get::<Mover>(h).unwrap().disabled);
    }

    /// Apart for hours, a Loyal one embraces the hero when they are together again; one
    /// less fond only nods.
    #[test]
    fn back_after_hours_a_loyal_one_embraces_the_hero() {
        let mut app = app();
        let (h, hob) = hero_and_hob(&mut app, DVec3::new(0.0, 0.0, -2.0));
        app.world.get_mut::<Party>(h).unwrap().members[0].approval = 60;
        app.world.entity_mut(hob).insert(Apart { since_h: -5.0 });
        for _ in 0..12 {
            app.update();
        }
        let g = app.world.get::<Greeting>(hob).expect("greeting");
        assert_eq!(g.kind, Greet::Embrace);
        assert!(app.world.get::<Apart>(hob).is_none());
    }
}
