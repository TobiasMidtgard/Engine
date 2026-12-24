//! They don't forget (the stealth page's "Awareness": "People who lose you don't forget. A guard
//! who searched for you stays watchful for the rest of the night, and tells the next shift. A
//! house that was burgled locks its windows next time." and "Bodies and evidence": "a guard who
//! doesn't report on time").
//!
//! * **Watchful.** One who searched and found nothing (NPC AI's `gave_up`, a hunt's searchers,
//!   a search of the hiding places, [`crate::searches`]), one who found a body, blood or a
//!   trace, one roused from sleep, one who raised the alarm: watchful ([`Watchful`]) until their
//!   watch ends ([`ends_at`]: dawn for the night, dusk for the day). They see a body further and
//!   wider ([`FIND_SCALE`], [`FIND_CONE`]), and make out the living as far and as wide, looking
//!   up too (the NPC module's `Wary`, [`WARY_CONE_DEG`]), get up for footsteps at any hour
//!   (hearing.rs), are harder to come up behind ([`AWARE`], thief.rs), and standing they look
//!   all round every [`LOOK_EVERY_S`] or so (the animation's `look_round`: the trunk wound far
//!   round to the left and to the right, [`LOOKING_AWARE`] more while it plays: take them
//!   between looks).
//! * **The handover.** At the change of the watch ([`Shift`]: the West End's night watch, Edda
//!   Brand, to the day watch, Harl Brand, at six at the post at the lane's mouth) the one coming
//!   on walks to the post and the one going off meets them there. A watchful one tells the next
//!   ("Someone was about in the night. Keep your eyes open."), and the next is watchful all
//!   their watch; a quiet night is said to be quiet. Story event `handover` (actor the one going
//!   off, target the one coming on, item `watchful` or `quiet`).
//! * **One who never came.** If the one going off isn't at the post within [`WAIT_S`] (out cold,
//!   dead, hidden in a chest, gone), the one coming on asks after them and goes looking along the
//!   beat: everywhere in the open, and in every box within [`BEAT_M`] of the post
//!   ([`crate::searches::begin`]). A body found is found as any is; nothing anywhere, they say
//!   so, ring the alarm if a bell is near, and the story hears `watch_missing` (actor the missing
//!   one, target the searcher). A watchman's tell-tale clock did this for the night watch of
//!   the 1800s: a round not punched on time was a round not walked.
//! * **A burgled house.** A home found stolen from ([`crate::owned`]), a body found in it, a
//!   sleeper there woken by a stranger or a door of it found open that was shut ([`burgle`]):
//!   for [`BURGLED_DAYS`] its
//!   outer doors are locked at night (a [`Lock`] fitted, [`BURGLED_LOCK`], picked like any), its
//!   casements shut and latched, and its lamps kept burning all night. Houses burgled once are
//!   burgled again soonest (four times the risk in the weeks after, the Kirkholt study: Forrester,
//!   Chatterton and Pease 1988), and the burgled are the ones who fit the locks.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::interior::{Indoors, Portal, PortalKind};
use engine::world::{GameClock, StoryEvent};
use engine_anim::build::humanoid::{LOOK_ROUND_CLIP, LOOK_ROUND_SECS};
use engine_npc::days::Resident;
use engine_npc::{Animal, NpcBrain};
use engine_rpg::Lock;
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};

use crate::doors::Hinged;
use crate::flow::hero;
use crate::lamps::LitHours;
use crate::people::Person;
use crate::searches::{first, let_go, say};

/// The night's watch ends at dawn, the day's at dusk (hours).
pub const DAWN: f64 = 6.0;
pub const DUSK: f64 = 20.0;
/// A watchful one finds a body this much further, and this far round (the cos of the angle off
/// ahead; bodies.rs's is 0.35).
pub const FIND_SCALE: f64 = 1.4;
pub const FIND_CONE: f32 = -0.1;
/// The watchful's eye for the living (the NPC module's notice) this much wider either side,
/// degrees, and [`FIND_SCALE`] as far.
pub const WARY_CONE_DEG: f32 = 25.0;

/// The NPC module's mark for one on their guard, as the watchful are.
fn wary() -> engine_npc::notice::Wary {
    engine_npc::notice::Wary {
        sight_mul: FIND_SCALE as f32,
        cone_add_deg: WARY_CONE_DEG,
        look_up: true,
    }
}
/// How much harder to come up behind (thief.rs's alertness), and more while looking round.
pub const AWARE: f32 = 0.2;
pub const LOOKING_AWARE: f32 = 0.6;
/// Seconds between looks round, about (each one's own: 0.8 to 1.3 times this).
pub const LOOK_EVERY_S: f32 = 22.0;
/// Standing still: moved less than this a second, m.
const STILL_MPS: f64 = 0.25;
/// The one coming on waits this long at the post for the one going off, s.
pub const WAIT_S: f32 = 30.0;
/// The one coming on gives the handover up if not at the post in this long, s.
const GATHER_FOR_S: f32 = 150.0;
/// At the post: this near it, m (flat).
const AT_POST_M: f64 = 1.3;
/// The handover's words: the one going off speaks, the other answers, done (s).
const ANSWER_AT_S: f32 = 4.0;
const DONE_AT_S: f32 = 7.0;
/// The two stand this far apart at the post, m.
const APART_M: f32 = 1.3;
/// Boxes within this of the post are looked in for a missing watch, m.
pub const BEAT_M: f64 = 30.0;
/// A burgled house keeps locked up this many days.
pub const BURGLED_DAYS: f64 = 10.0;
/// The lock a burgled house fits on its doors.
pub const BURGLED_LOCK: u32 = 35;
/// A burgled house is locked up between these hours (to [`LOCK_TO`]).
pub const LOCK_FROM: f64 = 21.0;
pub const LOCK_TO: f64 = 6.5;
/// Seconds between looks at the burgled houses.
const LOCK_EVERY_S: f32 = 1.5;

/// One who doesn't forget: watchful until `until` (game hours), and why.
#[derive(Component, Debug, Clone, Copy)]
pub struct Watchful {
    pub until: f64,
    pub why: &'static str,
    next_look: f32,
    /// Seconds left of a look round.
    pub looking: f32,
    last: Option<DVec3>,
}

/// A change of the watch: who goes off, who comes on, where and when.
#[derive(Debug, Clone)]
pub struct Shift {
    pub outgoing: Entity,
    pub incoming: Entity,
    /// The post (feet, world) and the way it looks out.
    pub post: DVec3,
    pub face: Vec3,
    pub hour: f64,
    /// How long the one coming on waits at the post, s ([`WAIT_S`]).
    pub wait_s: f32,
    state: Handing,
    /// The day it last ran.
    pub done_day: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Handing {
    Idle,
    Gathering { t: f32, waited: f32 },
    Talking { t: f32, told: bool },
}

impl Shift {
    pub fn new(outgoing: Entity, incoming: Entity, post: DVec3, face: Vec3, hour: f64) -> Self {
        Self {
            outgoing,
            incoming,
            post,
            face,
            hour,
            wait_s: WAIT_S,
            state: Handing::Idle,
            done_day: None,
        }
    }

    /// Where the one going off stands (at the post) and the one coming on (beside, facing them).
    pub fn spots(&self) -> (DVec3, DVec3) {
        let side = self.face.cross(Vec3::Y).normalize_or(Vec3::X);
        (self.post, self.post + (side * APART_M).as_dvec3())
    }

    /// Mid-handover?
    #[cfg(test)]
    pub fn running(&self) -> bool {
        self.state != Handing::Idle
    }
}

/// The changes of the watch, and whether the Valley's are found yet.
#[derive(Resource, Debug, Clone, Default)]
pub struct Shifts {
    pub all: Vec<Shift>,
    bound: bool,
}

/// What a burgled house changed, to put back when it lets its guard down.
#[derive(Debug, Clone)]
enum Kept {
    Lamp(Entity, Option<LitHours>),
    Door(Entity),
    Window(Entity),
}

/// The burgled homes (room names) and until when (game hours), and what they changed. Kept in
/// saves (the rooms; the doors' locks are known again by [`ours`], and the lamps and casements
/// are set again at night).
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Burgled {
    pub rooms: Vec<(String, f64)>,
    #[serde(skip)]
    kept: Vec<(String, Kept)>,
}

/// Whether `lock` is the one a burglary of `room` fitted (it comes off again when the house
/// lets its guard down; a lock of the house's own stays).
fn ours(lock: &Lock, room: &str) -> bool {
    lock.level == BURGLED_LOCK && lock.key.is_none() && lock.owner.as_deref() == Some(room)
}

fn now(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn hour(world: &World) -> f64 {
    world.get_resource::<GameClock>().map_or(12.0, |c| c.hour())
}

fn day(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

/// When a watch kept at `total` (game hours) ends: the next dawn at night, the next dusk by day.
pub fn ends_at(total: f64) -> f64 {
    let h = total.rem_euclid(24.0);
    let to = if engine::world::hour_in(h, DAWN, DUSK) {
        DUSK
    } else {
        DAWN
    };
    total + (to - h).rem_euclid(24.0).max(0.25)
}

/// Whether `e` is one of the village's people who can be watchful (not an animal, the hero, a
/// companion).
fn keeps_watch(world: &World, e: Entity) -> bool {
    (world.get::<Person>(e).is_some() || world.get::<NpcBrain>(e).is_some())
        && world.get::<Animal>(e).is_none()
        && world.get::<crate::Hero>(e).is_none()
        && world.get::<engine_npc::companion::Companion>(e).is_none()
}

/// `e` is watchful till their watch ends (`why`: `searched`, `found`, `roused`, `trace`,
/// `alarm`, `told`, `taken`, `robbed`, `goods`, `poster`).
pub fn watchful(world: &mut World, e: Entity, why: &'static str) {
    if !keeps_watch(world, e) || world.get_entity(e).is_err() {
        return;
    }
    let until = ends_at(now(world));
    let seed = (e.to_bits() % 997) as f32 / 997.0;
    let w = match world.get::<Watchful>(e).copied() {
        Some(mut w) => {
            w.until = w.until.max(until);
            // A fresher reason tells more (`told` keeps what they were told).
            if why != "told" {
                w.why = why;
            }
            w
        }
        None => Watchful {
            until,
            why,
            next_look: LOOK_EVERY_S * (0.3 + 0.5 * seed),
            looking: 0.0,
            last: None,
        },
    };
    world.entity_mut(e).insert((w, wary()));
}

/// `e` (watchful) looks round at the next chance (the tour's).
pub fn look_now(world: &mut World, e: Entity) {
    if let Some(mut w) = world.get_mut::<Watchful>(e) {
        w.next_look = 0.0;
    }
}

/// Is `e` watchful now?
pub fn is_watchful(world: &World, e: Entity) -> bool {
    world
        .get::<Watchful>(e)
        .is_some_and(|w| now(world) < w.until)
}

/// How much harder `e` is to come up behind for being watchful (and looking round), 0..1.
pub fn aware(world: &World, e: Entity) -> f32 {
    match world.get::<Watchful>(e) {
        Some(w) if now(world) < w.until => {
            AWARE + if w.looking > 0.0 { LOOKING_AWARE } else { 0.0 }
        }
        _ => 0.0,
    }
}

/// How much further `e` finds a body (and how far round): 1 and bodies.rs's cone unless
/// watchful.
pub fn find_reach(world: &World, e: Entity) -> Option<(f64, f32)> {
    is_watchful(world, e).then_some((FIND_SCALE, FIND_CONE))
}

fn busy(world: &World, e: Entity) -> bool {
    world.get::<crate::searches::Searching>(e).is_some()
        || world.get::<crate::searches::Rousing>(e).is_some()
        || world.get::<crate::alarm::Alarming>(e).is_some()
        || world.get::<crate::bell::Ringing>(e).is_some()
        || world.get::<crate::bodies::Waking>(e).is_some()
        || crate::helped::helping(world, e)
        || crate::bearers::bearing(world, e)
        || crate::bodies::body(world, e).is_some()
        || engine_rpg::takedowns::senseless(world, e)
        || crate::takedown::asleep_in_bed(world, e)
}

/// The watchful look round when they stand, and are watchful no more when their watch ends
/// (`Update`).
fn look_about(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let t = now(world);
    let all: Vec<(Entity, Watchful, DVec3)> = world
        .query::<(Entity, &Watchful, &Transform)>()
        .iter(world)
        .map(|(e, w, tr)| (e, *w, tr.translation))
        .collect();
    for (e, mut w, p) in all {
        if t >= w.until {
            world
                .entity_mut(e)
                .remove::<(Watchful, engine_npc::notice::Wary)>();
            continue;
        }
        // (Kept on through a load, which brings back only the watch.)
        if world.get::<engine_npc::notice::Wary>(e).is_none() {
            world.entity_mut(e).insert(wary());
        }
        let speed = w.last.map_or(0.0, |l| {
            (p - l).with_y(0.0).length() / f64::from(dt.max(1e-3))
        });
        w.last = Some(p);
        w.looking = (w.looking - dt).max(0.0);
        w.next_look -= dt;
        if w.next_look <= 0.0 {
            if speed < STILL_MPS && !busy(world, e) {
                world.write_message(AnimationTrigger {
                    entity: e,
                    name: LOOK_ROUND_CLIP.into(),
                });
                w.looking = LOOK_ROUND_SECS;
                let k = ((e.to_bits().wrapping_mul(2_654_435_761) >> 7) % 1000) as f32 / 1000.0;
                w.next_look = LOOK_EVERY_S * (0.8 + 0.5 * k);
            } else {
                w.next_look = 2.0;
            }
        }
        world.entity_mut(e).insert(w);
    }
}

// ---------------------------------------------------------------- what they hear of

/// The room a point is in, if a home: someone's [`Resident::home`].
fn home_at(world: &World, p: DVec3) -> Option<String> {
    let room = world.get_resource::<Indoors>()?.room_at(p)?.name.clone();
    let mut q = world.try_query::<&Resident>()?;
    q.iter(world).any(|r| r.home == room).then_some(room)
}

fn at(world: &World, e: Option<Entity>) -> Option<DVec3> {
    world.get::<Transform>(e?).map(|t| t.translation)
}

/// What the village sees and hears that leaves them watchful, a search to make, or a house to
/// lock up (`Update`).
fn hear(world: &mut World, mut stories: Local<MessageCursor<StoryEvent>>) {
    let evs: Vec<StoryEvent> = world
        .get_resource::<Messages<StoryEvent>>()
        .map(|m| stories.read(m).cloned().collect())
        .unwrap_or_default();
    for ev in evs {
        match ev.kind.as_str() {
            // Searched and found nothing: the hiding places near, by difficulty.
            "gave_up" | "hunt" => {
                if let Some(e) = ev.target {
                    watchful(world, e, "searched");
                    if ev.kind == "gave_up" {
                        crate::searches::after_nothing(world, e);
                    }
                }
            }
            "roused" => {
                if let Some(e) = ev.target {
                    watchful(world, e, "roused");
                }
            }
            "found_body" => {
                if let Some(e) = ev.target {
                    watchful(world, e, "found");
                }
                if let Some(room) = at(world, ev.actor).and_then(|p| home_at(world, p)) {
                    burgle(world, &room);
                }
            }
            // A household that finds its chest emptied knows it was burgled.
            "theft_found" => {
                if let Some(room) = at(world, ev.target).and_then(|p| home_at(world, p)) {
                    burgle(world, &room);
                }
            }
            "trace_found" => {
                if let Some(e) = ev.actor {
                    watchful(world, e, "trace");
                }
                if ev.item == "door"
                    && let Some(room) = at(world, ev.target).and_then(|p| home_at(world, p))
                {
                    burgle(world, &room);
                }
            }
            "alarm_raised" | "bell_rung" => {
                if let Some(e) = ev.actor {
                    watchful(world, e, "alarm");
                }
            }
            "woke" => {
                if let Some(e) = ev.target {
                    watchful(world, e, "roused");
                }
                let by_hero = ev
                    .actor
                    .is_some_and(|a| world.get::<crate::Hero>(a).is_some());
                if by_hero && let Some(room) = at(world, ev.target).and_then(|p| home_at(world, p))
                {
                    burgle(world, &room);
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- the handover

/// Finds the Valley's changes of the watch once its people are about (`Update`).
fn bind_shifts(world: &mut World, mut next: Local<f32>) {
    if world.get_resource::<Shifts>().is_some_and(|s| s.bound) {
        return;
    }
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 3.0;
    let person = |world: &mut World, id: &str| {
        world
            .query::<(Entity, &Person)>()
            .iter(world)
            .find(|(_, p)| p.id == id)
            .map(|(e, _)| e)
    };
    let post = world
        .query::<(&Name, &Transform)>()
        .iter(world)
        .find(|(n, _)| n.as_str() == "westend watch post")
        .map(|(_, t)| (t.translation, t.rotation * Vec3::NEG_Z));
    let (Some(edda), Some(harl), Some((p, f))) =
        (person(world, "edda"), person(world, "harl"), post)
    else {
        return;
    };
    let mut s = world.get_resource_or_insert_with(Shifts::default);
    s.bound = true;
    s.all.push(Shift::new(
        edda,
        harl,
        p,
        f.with_y(0.0).normalize_or(Vec3::NEG_Z),
        DAWN,
    ));
}

/// Adds a change of the watch (the tour's, a story's), to run at `hour`.
pub fn add_shift(world: &mut World, shift: Shift) {
    let mut s = world.get_resource_or_insert_with(Shifts::default);
    s.all
        .retain(|x| x.outgoing != shift.outgoing || x.incoming != shift.incoming);
    s.all.push(shift);
}

/// Whether `e` can't come to hand over: down, out cold, dead, hidden or gone.
fn missing(world: &World, e: Entity) -> bool {
    world.get::<Transform>(e).is_none()
        || crate::bodies::body(world, e).is_some()
        || crate::bodies::hidden(world, e)
        || engine_rpg::takedowns::senseless(world, e)
        || world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
}

fn near(world: &World, e: Entity, p: DVec3, within: f64) -> bool {
    world
        .get::<Transform>(e)
        .is_some_and(|t| (t.translation - p).with_y(0.0).length() <= within)
}

fn errand(world: &mut World, e: Entity, at: DVec3, look: DVec3) {
    let ok = engine::core::registry::call_api(
        world,
        "npc.errand",
        serde_json::json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [look.x, look.y, look.z], "run": false, "name": "rpg.handover"}),
    )
    .is_ok();
    if !ok && let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::MoveTo { at });
    }
}

fn errand_off(world: &mut World, e: Entity) {
    let _ = engine::core::registry::call_api(
        world,
        "npc.errand",
        serde_json::json!({"who": e.to_bits(), "off": true}),
    );
    let_go(world, e, None);
}

fn face_to(world: &mut World, e: Entity, toward: DVec3) {
    if let Some(mut t) = world.get_mut::<Transform>(e)
        && let Some(r) = crate::alarm::facing_turn((toward - t.translation).as_vec3())
    {
        t.rotation = r;
    }
}

/// What the one going off tells the next, by why they are watchful.
pub fn told_words(why: &str) -> &'static str {
    match why {
        "searched" => "I heard someone in the night and never found them. Keep your eyes open.",
        "found" => "There was a body found in the night. Whoever did it may be about yet.",
        "roused" => "Something woke the houses in the night. Watch the doors.",
        "trace" => "Doors open in the night that I'd shut. Someone was about. Keep your eyes open.",
        "taken" => "Someone took me from behind in the night. Keep your eyes open.",
        "alarm" => "The alarm went in the night. Watch yourself.",
        _ => "Someone was about in the night. Keep your eyes open.",
    }
}

/// The changes of the watch (`Update`).
fn hand_over(world: &mut World) {
    let Some(mut shifts) = world.get_resource::<Shifts>().cloned() else {
        return;
    };
    if shifts.all.is_empty() {
        return;
    }
    let dt = world.resource::<Time>().delta_secs();
    let (h, d) = (hour(world), day(world));
    for s in &mut shifts.all {
        let (out_at, in_at) = s.spots();
        match s.state {
            Handing::Idle => {
                let due = engine::world::hour_in(h, s.hour, s.hour + 0.75);
                if due && s.done_day != Some(d) && world.get_entity(s.incoming).is_ok() {
                    s.done_day = Some(d);
                    if missing(world, s.incoming) || busy(world, s.incoming) {
                        continue;
                    }
                    errand(world, s.incoming, in_at, out_at + DVec3::Y * 1.5);
                    if !missing(world, s.outgoing) && !busy(world, s.outgoing) {
                        errand(world, s.outgoing, out_at, in_at + DVec3::Y * 1.5);
                    }
                    s.state = Handing::Gathering {
                        t: 0.0,
                        waited: 0.0,
                    };
                }
            }
            Handing::Gathering { t, waited } => {
                let t = t + dt;
                let inc_there = near(world, s.incoming, in_at, AT_POST_M);
                let out_there =
                    !missing(world, s.outgoing) && near(world, s.outgoing, out_at, AT_POST_M + 0.4);
                if missing(world, s.incoming) || busy(world, s.incoming) || t > GATHER_FOR_S {
                    errand_off(world, s.incoming);
                    errand_off(world, s.outgoing);
                    s.state = Handing::Idle;
                } else if inc_there && out_there {
                    face_to(world, s.incoming, out_at);
                    face_to(world, s.outgoing, in_at);
                    let words = match world.get::<Watchful>(s.outgoing) {
                        Some(w) if now(world) < w.until => told_words(w.why),
                        _ => "A quiet night.",
                    };
                    say(world, s.outgoing, Some(s.incoming), words);
                    s.state = Handing::Talking {
                        t: 0.0,
                        told: false,
                    };
                } else if inc_there {
                    let waited = waited + dt;
                    if waited >= s.wait_s {
                        // Never came: asked after, and looked for along the beat.
                        let who = first(world, s.outgoing);
                        say(
                            world,
                            s.incoming,
                            None,
                            &format!("{who}? Where's {who}? Never late, that one."),
                        );
                        errand_off(world, s.incoming);
                        errand_off(world, s.outgoing);
                        let looking = crate::searches::begin(
                            world,
                            s.incoming,
                            s.post,
                            12,
                            Some(s.outgoing),
                            false,
                        );
                        if !looking {
                            // Nowhere along the beat to look: missed at once.
                            watchful(world, s.incoming, "searched");
                            not_found(world, s.incoming, s.outgoing);
                        }
                        s.state = Handing::Idle;
                    } else {
                        s.state = Handing::Gathering { t, waited };
                    }
                } else {
                    s.state = Handing::Gathering { t, waited };
                }
            }
            Handing::Talking { t, told } => {
                // One of the two gone (killed and taken away, say): the handover ends there.
                if world.get_entity(s.outgoing).is_err() || world.get_entity(s.incoming).is_err() {
                    if world.get_entity(s.incoming).is_ok() {
                        errand_off(world, s.incoming);
                    }
                    if world.get_entity(s.outgoing).is_ok() {
                        errand_off(world, s.outgoing);
                    }
                    s.state = Handing::Idle;
                    continue;
                }
                let t = t + dt;
                let watchful_out = world
                    .get::<Watchful>(s.outgoing)
                    .is_some_and(|w| now(world) < w.until);
                if !told && t >= ANSWER_AT_S {
                    let answer = if watchful_out {
                        "I will. Get some sleep."
                    } else {
                        "Good. Get some sleep."
                    };
                    say(world, s.incoming, Some(s.outgoing), answer);
                }
                if t >= DONE_AT_S {
                    world.write_message(StoryEvent {
                        kind: "handover".into(),
                        actor: Some(s.outgoing),
                        target: Some(s.incoming),
                        item: if watchful_out { "watchful" } else { "quiet" }.into(),
                        ..Default::default()
                    });
                    if watchful_out {
                        let why = world.get::<Watchful>(s.outgoing).map_or("told", |w| w.why);
                        watchful(world, s.incoming, "told");
                        if let Some(mut w) = world.get_mut::<Watchful>(s.incoming) {
                            w.why = why;
                        }
                    }
                    // Off watch: going home to sleep.
                    world
                        .entity_mut(s.outgoing)
                        .remove::<(Watchful, engine_npc::notice::Wary)>();
                    errand_off(world, s.incoming);
                    errand_off(world, s.outgoing);
                    s.state = Handing::Idle;
                } else {
                    s.state = Handing::Talking {
                        t,
                        told: told || t >= ANSWER_AT_S,
                    };
                }
            }
        }
    }
    world.insert_resource(shifts);
}

/// The search for a missing watch found nothing: said, the alarm rung if a bell is near, and
/// the story told (`watch_missing`).
pub fn not_found(world: &mut World, searcher: Entity, missing_one: Entity) {
    let who = first(world, missing_one);
    say(
        world,
        searcher,
        None,
        &format!("Not a sign of {who}. Something's wrong."),
    );
    world.write_message(StoryEvent {
        kind: "watch_missing".into(),
        actor: Some(missing_one),
        target: Some(searcher),
        ..Default::default()
    });
    let Some(p) = world.get::<Transform>(searcher).map(|t| t.translation) else {
        return;
    };
    let bell = (!crate::bell::outlaw(world, searcher))
        .then(|| crate::bell::nearest(world, p, crate::bell::NEAR_M))
        .flatten();
    if let Some(b) = bell {
        let order = world.get::<NpcBrain>(searcher).and_then(|b| b.order);
        crate::bell::send(world, searcher, b, None, order);
    } else {
        let me = hero(world).and_then(|h| world.get::<Transform>(h).map(|t| t.translation));
        if me.is_some_and(|m| m.distance(p) <= 60.0) && world.contains_resource::<ScreenRegistry>()
        {
            let name = crate::searches::name_of(world, searcher);
            toast::notify(
                world,
                ToastKind::Bad,
                "ui_search",
                &format!("{name} can't find {who}"),
                "The watch is a man short. The village will hear of it.",
                5.0,
            );
        }
    }
}

// ---------------------------------------------------------------- burgled houses

/// The home `room` was burgled: locked up at night for [`BURGLED_DAYS`].
pub fn burgle(world: &mut World, room: &str) {
    let until = now(world) + BURGLED_DAYS * 24.0;
    guard_until(world, room, until);
}

/// `room` keeps its guard up as a burgled home does (locked at night, its lamps burning) until
/// `until` (game hours), or longer if it was already (onguard.rs: thieves about).
pub fn guard_until(world: &mut World, room: &str, until: f64) {
    let mut b = world.get_resource_or_insert_with(Burgled::default);
    if let Some(r) = b.rooms.iter_mut().find(|(r, _)| r == room) {
        r.1 = r.1.max(until);
    } else {
        b.rooms.push((room.to_string(), until));
    }
}

/// The burgled homes lock up at night and burn their lamps; open again by day; put back as
/// they were when they let their guard down (`Update`).
fn lock_up(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = LOCK_EVERY_S;
    let Some(mut b) = world.get_resource::<Burgled>().cloned() else {
        return;
    };
    let t = now(world);
    // Over: everything put back.
    let over: Vec<String> = b
        .rooms
        .iter()
        .filter(|(_, until)| t >= *until)
        .map(|(r, _)| r.clone())
        .collect();
    for room in &over {
        // The fitted locks off, found by their make (a load forgets which doors had them).
        let doors: Vec<Entity> = world
            .get_resource::<Indoors>()
            .map(|i| i.portals_of(room).map(|p| p.entity).collect())
            .unwrap_or_default();
        for d in doors {
            if world.get::<Lock>(d).is_some_and(|l| ours(l, room))
                && let Ok(mut em) = world.get_entity_mut(d)
            {
                em.remove::<Lock>();
            }
        }
        for (_, k) in b.kept.iter().filter(|(r, _)| r == room) {
            match k {
                Kept::Lamp(e, was) => {
                    if let Ok(mut em) = world.get_entity_mut(*e) {
                        match was {
                            Some(l) => {
                                em.insert(l.clone());
                            }
                            None => {
                                em.remove::<LitHours>();
                            }
                        }
                    }
                }
                Kept::Door(e) => {
                    if world.get::<Lock>(*e).is_some_and(|l| ours(l, room))
                        && let Ok(mut em) = world.get_entity_mut(*e)
                    {
                        em.remove::<Lock>();
                    }
                    if let Some(mut hg) = world.get_mut::<Hinged>(*e) {
                        hg.locked = false;
                    }
                }
                Kept::Window(e) => {
                    if let Some(mut hg) = world.get_mut::<Hinged>(*e) {
                        hg.locked = false;
                    }
                }
            }
        }
        b.kept.retain(|(r, _)| r != room);
    }
    b.rooms.retain(|(r, _)| !over.contains(r));
    let night = engine::world::hour_in(hour(world), LOCK_FROM, LOCK_TO);
    let me = hero(world).and_then(|h| world.get::<Transform>(h).map(|t| t.translation));
    for (room, _) in b.rooms.clone() {
        let Some(indoors) = world.get_resource::<Indoors>() else {
            break;
        };
        // Never locked in: the hero inside keeps the doors as they are.
        let hero_in = me.is_some_and(|m| indoors.room_at(m).is_some_and(|r| r.name == room));
        let room_entry = indoors.room(&room).cloned();
        let openings: Vec<(Entity, PortalKind, bool)> = indoors
            .portals_of(&room)
            .map(|p| {
                let outside = p.portal.front.is_empty() || p.portal.back.is_empty();
                (p.entity, p.portal.kind, outside)
            })
            .collect();
        for (e, kind, outside) in openings {
            if world.get::<Hinged>(e).is_none() {
                continue;
            }
            match kind {
                PortalKind::Door if outside => {
                    if !b
                        .kept
                        .iter()
                        .any(|(_, k)| matches!(k, Kept::Door(d) if *d == e))
                    {
                        match world.get::<Lock>(e) {
                            // Its own lock: theirs to keep.
                            Some(l) if !ours(l, &room) => continue,
                            Some(_) => {}
                            None => {
                                world.entity_mut(e).insert(Lock {
                                    level: BURGLED_LOCK,
                                    key: None,
                                    owner: Some(room.clone()),
                                    locked: false,
                                });
                            }
                        }
                        b.kept.push((room.clone(), Kept::Door(e)));
                    }
                    let lock = night && !hero_in;
                    if let Some(mut l) = world.get_mut::<Lock>(e)
                        && l.locked != lock
                    {
                        l.locked = lock;
                    }
                }
                PortalKind::Window => {
                    if !b
                        .kept
                        .iter()
                        .any(|(_, k)| matches!(k, Kept::Window(d) if *d == e))
                    {
                        b.kept.push((room.clone(), Kept::Window(e)));
                    }
                    let latch = night && !hero_in;
                    if latch
                        && let Some(mut p) = world.get_mut::<Portal>(e)
                        && p.open > 0.0
                    {
                        p.open = 0.0;
                    }
                    if let Some(mut hg) = world.get_mut::<Hinged>(e)
                        && hg.locked != latch
                    {
                        hg.locked = latch;
                    }
                }
                _ => {}
            }
        }
        // Its lamps burn all night.
        let Some(inside) = room_entry else { continue };
        let lamps: Vec<(Entity, Option<LitHours>)> = {
            let mut q = world.query_filtered::<
                (Entity, &GlobalTransform, Option<&LitHours>),
                With<engine_fire::lamps::Lamp>,
            >();
            q.iter(world)
                .filter(|(_, t, _)| inside.contains(t.translation()))
                .map(|(e, _, l)| (e, l.cloned()))
                .collect()
        };
        for (e, was) in lamps {
            if b.kept
                .iter()
                .any(|(_, k)| matches!(k, Kept::Lamp(l, _) if *l == e))
            {
                continue;
            }
            b.kept.push((room.clone(), Kept::Lamp(e, was)));
            world.entity_mut(e).insert(LitHours::always());
        }
    }
    world.insert_resource(b);
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Shifts>()
        .init_resource::<Burgled>()
        .save_resource::<Burgled>()
        .add_systems(
            Update,
            (hear, look_about, bind_shifts, hand_over, lock_up).chain(),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app(hour: f64) -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        app.world.insert_resource(GameClock::at(3, hour));
        crate::searches::register(&mut app);
        register(&mut app);
        app
    }

    fn person(app: &mut App, name: &str, at: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(at),
                GlobalTransform::default(),
                Person {
                    id: name.to_lowercase(),
                },
            ))
            .id()
    }

    #[test]
    fn a_watch_ends_at_dawn_by_night_and_at_dusk_by_day() {
        let h = |d: f64, hr: f64| d * 24.0 + hr;
        assert!((ends_at(h(2.0, 23.0)) - h(3.0, DAWN)).abs() < 1e-9);
        assert!((ends_at(h(2.0, 3.0)) - h(2.0, DAWN)).abs() < 1e-9);
        assert!((ends_at(h(2.0, 9.0)) - h(2.0, DUSK)).abs() < 1e-9);
        // Found just before dawn: a quarter hour at the least.
        assert!(ends_at(h(2.0, 5.99)) - h(2.0, 5.99) >= 0.25 - 1e-9);
    }

    #[test]
    fn one_who_gave_up_a_search_stays_watchful_and_looks_round_standing() {
        let mut app = app(2.0);
        let edda = person(&mut app, "Edda", DVec3::ZERO);
        app.update();
        app.world.write_message(StoryEvent {
            kind: "gave_up".into(),
            target: Some(edda),
            ..Default::default()
        });
        app.update();
        assert!(is_watchful(&app.world, edda));
        assert!(aware(&app.world, edda) >= AWARE);
        assert!(find_reach(&app.world, edda).is_some());
        let w = *app.world.get::<Watchful>(edda).unwrap();
        assert_eq!(w.why, "searched");
        let mut looked = false;
        for _ in 0..(LOOK_EVERY_S as usize * 2 * 30) {
            app.update();
            if app.world.get::<Watchful>(edda).unwrap().looking > 0.0 {
                looked = true;
                assert!(aware(&app.world, edda) >= AWARE + LOOKING_AWARE - 1e-6);
                break;
            }
        }
        assert!(looked, "standing, they look round");
        // Dawn: their watch is over.
        app.world.resource_mut::<GameClock>().set_hour(7.0);
        app.update();
        assert!(!is_watchful(&app.world, edda));
    }

    #[test]
    fn the_night_watch_tells_the_day_watch_and_the_day_watch_is_watchful() {
        let mut app = app(DAWN - 0.01);
        let edda = person(&mut app, "Edda Brand", DVec3::ZERO);
        let harl = person(&mut app, "Harl Brand", DVec3::new(0.0, 0.0, 9.0));
        watchful(&mut app.world, edda, "searched");
        let shift = Shift::new(edda, harl, DVec3::ZERO, Vec3::NEG_Z, DAWN);
        let (_, in_at) = shift.spots();
        add_shift(&mut app.world, shift);
        app.world.resource_mut::<GameClock>().set_hour(DAWN + 0.01);
        app.update();
        assert!(app.world.resource::<Shifts>().all[0].running());
        // Walked to the post (no NPC AI here).
        app.world.get_mut::<Transform>(harl).unwrap().translation = in_at;
        for _ in 0..((DONE_AT_S + 1.0) * 30.0) as usize {
            app.update();
        }
        assert!(!app.world.resource::<Shifts>().all[0].running());
        assert!(is_watchful(&app.world, harl), "told, and watchful");
        assert_eq!(app.world.get::<Watchful>(harl).unwrap().why, "searched");
        assert!(app.world.get::<Watchful>(edda).is_none(), "off watch");
    }

    /// One of the two taken away mid-word (killed and carried off, say): the handover ends
    /// there, and nothing is asked of the one gone.
    #[test]
    fn a_handover_ends_when_one_of_the_two_is_gone() {
        let mut app = app(DAWN - 0.01);
        let edda = person(&mut app, "Edda Brand", DVec3::ZERO);
        let harl = person(&mut app, "Harl Brand", DVec3::new(0.0, 0.0, 9.0));
        watchful(&mut app.world, edda, "searched");
        let shift = Shift::new(edda, harl, DVec3::ZERO, Vec3::NEG_Z, DAWN);
        let (_, in_at) = shift.spots();
        add_shift(&mut app.world, shift);
        app.world.resource_mut::<GameClock>().set_hour(DAWN + 0.01);
        app.update();
        app.world.get_mut::<Transform>(harl).unwrap().translation = in_at;
        for _ in 0..30 {
            app.update();
            if matches!(
                app.world.resource::<Shifts>().all[0].state,
                Handing::Talking { .. }
            ) {
                break;
            }
        }
        assert!(matches!(
            app.world.resource::<Shifts>().all[0].state,
            Handing::Talking { .. }
        ));
        app.world.despawn(edda);
        for _ in 0..((DONE_AT_S + 1.0) * 30.0) as usize {
            app.update();
        }
        assert!(!app.world.resource::<Shifts>().all[0].running());
    }

    #[test]
    fn a_watch_who_never_comes_is_looked_for() {
        let mut app = app(DAWN - 0.01);
        let edda = person(&mut app, "Edda Brand", DVec3::new(2.0, 0.0, 0.0));
        let harl = person(&mut app, "Harl Brand", DVec3::new(0.0, 0.0, 9.0));
        app.world
            .entity_mut(edda)
            .insert(crate::people::Fallen::default());
        let shift = Shift::new(edda, harl, DVec3::ZERO, Vec3::NEG_Z, DAWN);
        let (_, in_at) = shift.spots();
        add_shift(&mut app.world, shift);
        app.world.resource_mut::<GameClock>().set_hour(DAWN + 0.01);
        app.update();
        app.world.get_mut::<Transform>(harl).unwrap().translation = in_at;
        let mut asked = false;
        for _ in 0..((WAIT_S + 2.0) * 30.0) as usize {
            app.update();
            if !app.world.resource::<Shifts>().all[0].running() {
                asked = true;
                break;
            }
        }
        assert!(asked, "he gave up waiting");
        // No box near: nothing to look in, so he is missed at once and watchful for it.
        assert!(app.world.get::<crate::searches::Searching>(harl).is_none());
        assert!(is_watchful(&app.world, harl));
    }

    #[test]
    fn a_burgled_house_locks_its_doors_at_night_and_opens_them_by_day() {
        let mut app = app(22.0);
        let door = app
            .world
            .spawn((
                Name::new("cottage door"),
                Transform::default(),
                GlobalTransform::default(),
                Portal {
                    kind: PortalKind::Door,
                    back: "westend.brand".into(),
                    ..Default::default()
                },
                Hinged {
                    leaf: Entity::PLACEHOLDER,
                    blocker: Entity::PLACEHOLDER,
                    swing_deg: 90.0,
                    size: Vec3::ONE,
                    angle: 0.0,
                    locked: false,
                },
            ))
            .id();
        let mut indoors = Indoors::default();
        indoors.portals.push(engine::world::interior::PortalEntry {
            entity: door,
            portal: app.world.get::<Portal>(door).unwrap().clone(),
            center: DVec3::ZERO,
            normal: Vec3::Z,
            axis_x: Vec3::X,
            axis_y: Vec3::Y,
        });
        app.world.insert_resource(indoors);
        burgle(&mut app.world, "westend.brand");
        for _ in 0..60 {
            app.update();
        }
        let l = app.world.get::<Lock>(door).expect("a lock fitted");
        assert!(l.locked, "locked at night");
        assert_eq!(l.level, BURGLED_LOCK);
        app.world.resource_mut::<GameClock>().set_hour(12.0);
        for _ in 0..60 {
            app.update();
        }
        assert!(!app.world.get::<Lock>(door).unwrap().locked, "open by day");
    }
}
