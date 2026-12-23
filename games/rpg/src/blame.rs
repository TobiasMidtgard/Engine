//! Who gets the blame (the wiki's Thievery: "Do the job: steal, copy, swap, plant, destroy" and
//! "What happens next depends on witnesses, evidence and who gets the blame"; Crime: "a crime is
//! only a crime if someone saw it, or can prove it").
//!
//! * **Slipped in.** Crouched behind someone, the pockets screen offers what you carry loose to
//!   slip into theirs as well as what they carry to lift ([`engine_rpg::thievery::plant`],
//!   [`crate::thief::plant`]): a little easier than a lift, and a stolen thing stays its
//!   owner's wherever it goes.
//! * **The watch asks about.** A household that finds itself robbed ([`crate::owned`]'s
//!   `theft_found`) sends for the watch ([`send_for_the_watch`]): the nearest of the watch who
//!   is about and awake, within [`SEND_M`], walks to where the gap is (an NPC errand), and there
//!   turns out the pockets of everyone within [`ASK_M`], nearest first, the hero too: goes up to
//!   each, holds them while he looks ([`SEARCH_S`]) and says what he found. Walk off before
//!   your turn and the watch remembers your face as one who would not be searched.
//! * **Found on them.** The household's things on someone not of it are the theft. On the hero
//!   the watch takes it for the theft it is ([`crate::owned`]'s "Where did you come by that…?":
//!   the law's hue). On anyone else: "What's this?"; the goods go back in the household's chest,
//!   word of them stops going round the watch (it has its thief), and they are walked to
//!   Halfbell's lockup and held there [`HELD_H`] game hours ([`Held`], kept in saves). Story
//!   events `searched_by` (actor the watch, target who, item the household, amount 1 found, 0
//!   clean) and `blamed` (actor who, target the watch, item the household, place the room the
//!   goods went from). Nothing on anyone: "Whoever it was is long gone."
//!
//! As Skyrim's reverse pickpocketing and Hitman's planted evidence, and the township turned out
//! and searched after a theft in the hue and cry.

use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::{SpokenLine, StoryEvent};
use engine_anim::build::humanoid::{DOUBLE_TAKE, PLACATE};
use engine_npc::days::Resident;
use engine_npc::errands::{Errand, Task, Whom};
use engine_rpg::{Belongings, ItemContainer, RpgRecords};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;

/// How far off the watch is sent for (m).
pub const SEND_M: f64 = 600.0;
/// Whose pockets the watch turns out: everyone this near him where the goods went (m).
pub const ASK_M: f64 = 14.0;
/// How long a search takes, once he is beside them (s).
pub const SEARCH_S: f64 = 2.5;
/// Beside them (m).
const BESIDE_M: f64 = 2.4;
/// Where the goods went from, as near as he comes (m).
const THERE_M: f64 = 3.5;
/// Someone he can't get to in this long is passed over (s).
const PASS_S: f64 = 25.0;
/// A walk there that takes longer than this ends where he is, if he is near (s).
const COME_S: f64 = 300.0;
/// Walked off: the hero this far from where the watch asks, before their turn (m).
const WALKED_OFF_M: f64 = ASK_M * 1.8;
/// A walk to the lockup that takes longer than this ends in the cell (s).
const TAKE_S: f64 = 240.0;
/// In the cell (m from its middle).
const IN_CELL_M: f64 = 1.1;
/// How long the watch holds whoever had the goods (game hours).
pub const HELD_H: f64 = 24.0;
/// How long the one taken protests, hands up and open (s).
const PROTEST_S: f64 = 4.0;
/// How often an inquiry is looked at (s).
const EVERY_S: f64 = 0.25;
/// The middle of Halfbell's cell, in Halfbell's frame (behind the bars, [`crate::halfbell`]).
pub const CELL_AT: DVec3 = DVec3::new(2.2, 0.0, -10.0);
/// The errand names (the story events' `item`).
const COME: &str = "blame.come";
const ASK: &str = "blame.ask";
const HOLD: &str = "blame.hold";
const WALK: &str = "blame.walk";
const TAKEN: &str = "blame.taken";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    /// On his way to where the goods went.
    Coming,
    /// Going up to `who`; beside them since `beside`.
    Asking {
        who: Entity,
        since: f64,
        beside: Option<f64>,
    },
    /// Walking `who` to the lockup.
    Taking {
        who: Entity,
        since: f64,
    },
    Done,
}

/// One household's theft the watch is asking about.
#[derive(Debug, Clone)]
pub struct Inquiry {
    /// Whose (a household, a person).
    pub owner: String,
    /// What went.
    pub goods: Vec<String>,
    /// Where it went from.
    pub at: DVec3,
    /// The chest it went from, to put it back in.
    pub chest: Option<Entity>,
    /// The room it went from.
    pub room: String,
    /// The one of the watch asking.
    pub watch: Entity,
    step: Step,
    since: f64,
    queue: Vec<Entity>,
}

/// The thefts the watch is asking about.
#[derive(Resource, Debug, Default)]
pub struct Inquiries {
    pub open: Vec<Inquiry>,
    next: f64,
}

/// Who the watch holds in the lockup, by name, and till when (game hours). Kept in saves.
#[derive(Resource, Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Held {
    pub held: Vec<(String, f64)>,
}

fn secs(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (a - b).with_y(0.0).length()
}

fn say(world: &mut World, who: Entity, to: Option<Entity>, mood: &str, line: String) {
    let speaker = name_of(world, who);
    world.write_message(SpokenLine {
        mood: mood.into(),
        to,
        ..SpokenLine::new(who, speaker, line)
    });
}

fn toast_near(world: &mut World, at: DVec3, kind: ToastKind, title: &str, text: &str) {
    let near = hero(world)
        .and_then(|h| pos(world, h))
        .is_some_and(|p| p.distance(at) <= 60.0);
    if near && world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "ui_search", title, text, 5.0);
    }
}

fn face(world: &mut World, who: Entity, at: DVec3) {
    if let Some(me) = pos(world, who)
        && let Some(q) = crate::alarm::facing_turn((at - me).as_vec3())
        && let Some(mut t) = world.get_mut::<Transform>(who)
    {
        t.rotation = q;
    }
}

fn errand(world: &mut World, who: Entity, task: Task, name: &str) {
    if world.get_entity(who).is_ok() {
        world.entity_mut(who).insert(Errand::new(task).named(name));
    }
}

/// Takes off an errand of ours (not the story's).
fn end_errand(world: &mut World, who: Entity) {
    let ours = world
        .get::<Errand>(who)
        .is_some_and(|e| e.name.starts_with("blame."));
    if ours {
        world.entity_mut(who).remove::<Errand>();
    }
}

/// Where Halfbell's cell is in the world.
pub fn cell_at(world: &World) -> DVec3 {
    world
        .get_resource::<crate::stage::Site>()
        .copied()
        .unwrap_or_default()
        .at(crate::halfbell::HALFBELL + CELL_AT)
}

fn cell_door(world: &mut World, open: bool) {
    let args = json!({"name": crate::halfbell::CELL_DOOR, "open": open, "locked": !open});
    if let Err(e) = engine::core::registry::call_api(world, "game.door", args) {
        tracing::debug!("blame: cell door: {e}");
    }
}

/// Whether `e` can be sent for or searched: here, up and about.
fn about(world: &World, e: Entity) -> bool {
    world.get::<Transform>(e).is_some()
        && crate::bodies::body(world, e).is_none()
        && !crate::bodies::hidden(world, e)
        && !engine_rpg::takedowns::senseless(world, e)
        && !crate::takedown::asleep_in_bed(world, e)
        && !world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
}

/// The things of `owner`'s `e` carries (item ids, once each).
pub fn goods_on(world: &World, e: Entity, owner: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(b) = world.get::<Belongings>(e) {
        for s in &b.stacks {
            if s.stolen_from.as_deref() == Some(owner) && !out.contains(&s.item) {
                out.push(s.item.clone());
            }
        }
    }
    out
}

/// "the Marsh household's good coat".
fn whose_thing(world: &World, owner: &str, item: &str) -> String {
    let whose = engine_rpg::owner_words(owner);
    let name = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item))
        .map_or(item.replace('_', " "), |d| d.name.clone());
    let name = name.trim_start_matches("One ").to_lowercase();
    let s = if whose.ends_with('s') { "'" } else { "'s" };
    format!("{whose}{s} {name}")
}

/// A household robbed of `goods` at `at` (the `chest` or the `room`) sends for the watch
/// ([`crate::owned`]). Nobody of the watch about: nothing.
pub fn send_for_the_watch(
    world: &mut World,
    owner: &str,
    goods: Vec<String>,
    at: DVec3,
    chest: Option<Entity>,
    room: &str,
) {
    let now = secs(world);
    // Already asking about this household: these goods too.
    let merged = world.get_resource_mut::<Inquiries>().is_some_and(|mut q| {
        match q
            .open
            .iter_mut()
            .find(|i| i.owner == owner && i.step != Step::Done)
        {
            Some(i) => {
                for g in &goods {
                    if !i.goods.contains(g) {
                        i.goods.push(g.clone());
                    }
                }
                true
            }
            None => false,
        }
    });
    if merged {
        return;
    }
    let busy: Vec<Entity> = world
        .get_resource::<Inquiries>()
        .map(|q| q.open.iter().map(|i| i.watch).collect())
        .unwrap_or_default();
    let watch = world
        .query::<(Entity, &Resident, &Transform)>()
        .iter(world)
        .filter(|(e, _, t)| {
            !busy.contains(e)
                && flat(t.translation, at) <= SEND_M
                && crate::patrols::is_guard(world, *e)
                && !crate::owned::is_of(world, *e, owner)
        })
        .map(|(e, _, t)| (e, flat(t.translation, at)))
        .filter(|(e, _)| about(world, *e) && world.get::<Errand>(*e).is_none())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e);
    let Some(watch) = watch else {
        tracing::info!("blame: nobody of the watch to send to {owner}");
        return;
    };
    errand(
        world,
        watch,
        Task::GoTo {
            at,
            facing: None,
            action: String::new(),
        },
        COME,
    );
    let names: Vec<String> = goods.iter().map(|g| whose_thing(world, owner, g)).collect();
    let watchman = name_of(world, watch);
    toast_near(
        world,
        at,
        ToastKind::Info,
        &format!("{watchman} is sent for"),
        &format!(
            "The watch will turn out the pockets of everyone about, looking for {}.",
            names.join(", ")
        ),
    );
    world
        .get_resource_or_insert_with(Inquiries::default)
        .open
        .push(Inquiry {
            owner: owner.into(),
            goods,
            at,
            chest,
            room: room.into(),
            watch,
            step: Step::Coming,
            since: now,
            queue: Vec::new(),
        });
}

/// Moves each inquiry on (`Update`).
fn inquire(world: &mut World) {
    let now = secs(world);
    let Some(mut q) = world.get_resource_mut::<Inquiries>() else {
        return;
    };
    if now < q.next {
        return;
    }
    q.next = now + EVERY_S;
    let mut open = std::mem::take(&mut q.open);
    for i in &mut open {
        step(world, i, now);
    }
    open.retain(|i| i.step != Step::Done);
    let mut q = world.resource_mut::<Inquiries>();
    open.append(&mut q.open);
    q.open = open;
}

fn step(world: &mut World, i: &mut Inquiry, now: f64) {
    if !about(world, i.watch) {
        end(world, i);
        return;
    }
    let Some(here) = pos(world, i.watch) else {
        end(world, i);
        return;
    };
    match i.step {
        Step::Coming => {
            let there = flat(here, i.at) <= THERE_M;
            let late = now - i.since > COME_S && flat(here, i.at) <= ASK_M;
            if now - i.since > COME_S * 2.0 {
                end(world, i);
            } else if there || late {
                arrive(world, i, here, now);
            }
        }
        Step::Asking { who, since, beside } => ask(world, i, who, since, beside, here, now),
        Step::Taking { who, since } => {
            let cell = cell_at(world);
            let gone = pos(world, who).is_none();
            let inside = pos(world, who).is_some_and(|p| flat(p, cell) <= IN_CELL_M);
            if now - since > PROTEST_S {
                placate(world, who, 0.0);
            }
            if gone {
                end(world, i);
            } else if inside || (now - since > TAKE_S && !crate::escort::marched(world, who)) {
                lock_up(world, i, who);
            }
        }
        Step::Done => {}
    }
}

/// He is where the goods went from: everyone about is to be searched.
fn arrive(world: &mut World, i: &mut Inquiry, here: DVec3, now: f64) {
    let h = hero(world);
    let mut near: Vec<(Entity, f64)> = world
        .query::<(Entity, &crate::people::Person, &Transform)>()
        .iter(world)
        .filter(|(e, _, _)| *e != i.watch)
        .map(|(e, _, t)| (e, flat(t.translation, here)))
        .filter(|(_, d)| *d <= ASK_M)
        .collect();
    if let Some(h) = h
        && let Some(p) = pos(world, h)
        && flat(p, here) <= ASK_M
    {
        near.push((h, flat(p, here)));
    }
    near.retain(|(e, _)| {
        about(world, *e) && (Some(*e) == h || !crate::patrols::is_guard(world, *e))
    });
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    i.queue = near.into_iter().map(|(e, _)| e).rev().collect();
    if i.queue.is_empty() {
        say(
            world,
            i.watch,
            None,
            "neutral",
            "Nobody about. Whoever it was is long gone.".into(),
        );
        end(world, i);
        return;
    }
    say(
        world,
        i.watch,
        None,
        "stern",
        "Nobody leaves. I'll see what's in your pockets, all of you.".into(),
    );
    next(world, i, now);
}

/// On to the next to search, or done.
fn next(world: &mut World, i: &mut Inquiry, now: f64) {
    let Some(who) = i.queue.pop() else {
        say(
            world,
            i.watch,
            None,
            "neutral",
            "Nothing on any of you. Whoever it was is long gone.".into(),
        );
        end(world, i);
        return;
    };
    errand(
        world,
        i.watch,
        Task::Ask {
            whom: Whom::entity(who),
        },
        ASK,
    );
    i.step = Step::Asking {
        who,
        since: now,
        beside: None,
    };
}

#[allow(clippy::too_many_arguments)]
fn ask(
    world: &mut World,
    i: &mut Inquiry,
    who: Entity,
    since: f64,
    beside: Option<f64>,
    here: DVec3,
    now: f64,
) {
    let h = hero(world);
    let is_hero = Some(who) == h;
    let Some(them) = pos(world, who).filter(|_| about(world, who)) else {
        next(world, i, now);
        return;
    };
    if is_hero && flat(them, i.at) > WALKED_OFF_M && beside.is_none() {
        // Walked off before their turn: remembered.
        say(
            world,
            i.watch,
            h,
            "shout",
            "Oi! Back here! ... Gone. I'll know that face.".into(),
        );
        crate::watch::watchful(world, i.watch, "fled");
        world.write_message(StoryEvent {
            kind: "searched_by".into(),
            actor: Some(i.watch),
            target: Some(who),
            item: i.owner.clone(),
            amount: -1.0,
            ..Default::default()
        });
        toast_near(
            world,
            i.at,
            ToastKind::Bad,
            "You walked off before your turn",
            "The watch will know your face as one who would not be searched.",
        );
        next(world, i, now);
        return;
    }
    match beside {
        None if flat(here, them) <= BESIDE_M => {
            face(world, i.watch, them);
            face(world, who, here);
            if !is_hero && world.get::<Errand>(who).is_none() {
                // Held where they stand while he looks.
                let facing = (here - them).with_y(0.0).as_vec3().normalize_or_zero();
                errand(
                    world,
                    who,
                    Task::GoTo {
                        at: them,
                        facing: Some(facing),
                        action: String::new(),
                    },
                    HOLD,
                );
            }
            say(
                world,
                i.watch,
                Some(who),
                "stern",
                "Turn out your pockets.".into(),
            );
            i.step = Step::Asking {
                who,
                since,
                beside: Some(now),
            };
        }
        None if now - since > PASS_S => next(world, i, now),
        None => {}
        Some(t) if now - t >= SEARCH_S => searched(world, i, who, now),
        Some(_) => {}
    }
}

/// He has looked: what he found on `who`.
fn searched(world: &mut World, i: &mut Inquiry, who: Entity, now: f64) {
    let found = goods_on(world, who, &i.owner);
    let h = hero(world);
    world.write_message(StoryEvent {
        kind: "searched_by".into(),
        actor: Some(i.watch),
        target: Some(who),
        item: i.owner.clone(),
        amount: if found.is_empty() { 0.0 } else { 1.0 },
        ..Default::default()
    });
    if found.is_empty() {
        let line = if Some(who) == h {
            "Nothing on you. Go on."
        } else {
            "Nothing. Go on with you."
        };
        say(world, i.watch, Some(who), "neutral", line.into());
        if Some(who) == h {
            toast_near(
                world,
                i.at,
                ToastKind::Info,
                "Searched: nothing found",
                "The watch turned out your pockets and found nothing of theirs.",
            );
        } else {
            end_errand(world, who);
        }
        next(world, i, now);
        return;
    }
    if let Some(h) = h.filter(|h| *h == who) {
        // The hero: the theft it is (owned.rs), and the law takes it from here.
        crate::owned::known(world, i.watch, h, &found[0], &i.owner, false);
        end(world, i);
        return;
    }
    blame(world, i, who, &found, now);
}

/// `who` had the goods: they go back, and `who` is taken to the lockup.
fn blame(world: &mut World, i: &mut Inquiry, who: Entity, found: &[String], now: f64) {
    let what = whose_thing(world, &i.owner, &found[0]);
    // He looks twice at what came out of the pocket; they put their hands up, open.
    world.write_message(AnimationTrigger {
        entity: i.watch,
        name: DOUBLE_TAKE.into(),
    });
    placate(world, who, 1.0);
    say(
        world,
        i.watch,
        Some(who),
        "shout",
        format!("What's this? {}! You're coming with me.", cap(&what)),
    );
    say(
        world,
        who,
        Some(i.watch),
        "afraid",
        "That's not mine! I never touched it! Someone's put it there!".into(),
    );
    // The goods go back where they were taken from (theirs again: not stolen in their own chest).
    let mut back = Vec::new();
    if let Some(mut b) = world.get_mut::<Belongings>(who) {
        let owner = i.owner.clone();
        let mut k = 0;
        while k < b.stacks.len() {
            if b.stacks[k].stolen_from.as_deref() == Some(owner.as_str()) {
                let mut s = b.stacks.remove(k);
                s.stolen_from = None;
                s.worn = None;
                back.push(s);
            } else {
                k += 1;
            }
        }
        b.dirty = true;
    }
    if let Some(c) = i.chest
        && let Some(mut box_) = world.get_mut::<ItemContainer>(c)
    {
        box_.stacks.extend(back);
    }
    // The watch has its thief: word of the goods stops going round.
    if let Some(mut w) = world.get_resource_mut::<crate::owned::StolenWord>() {
        let owner = i.owner.clone();
        w.goods.retain(|(_, o, _)| *o != owner);
    }
    world.write_message(StoryEvent {
        kind: "blamed".into(),
        actor: Some(who),
        target: Some(i.watch),
        item: i.owner.clone(),
        place: i.room.clone(),
        ..Default::default()
    });
    // Walked to the lockup, the watch at their back.
    let cell = cell_at(world);
    cell_door(world, true);
    errand(
        world,
        who,
        Task::GoTo {
            at: cell,
            facing: None,
            action: String::new(),
        },
        TAKEN,
    );
    errand(
        world,
        i.watch,
        Task::Follow {
            whom: Whom::entity(who),
            gap: 1.8,
        },
        WALK,
    );
    let name = name_of(world, who);
    toast_near(
        world,
        i.at,
        ToastKind::Bad,
        &format!("{name} is taken for the theft"),
        &format!(
            "The watch found {what} on them. They will be held in Halfbell's lockup for a day."
        ),
    );
    i.step = Step::Taking { who, since: now };
}

/// The watch walks `who` to Halfbell's lockup without a search: one brought in tied for a
/// bounty (bound.rs). Held there [`HELD_H`] as the rest are.
pub fn take_in(world: &mut World, watch: Entity, who: Entity) {
    open_taking(world, watch, who);
    walk_in(world, watch, who);
}

/// The watch has `who` to take to the lockup (the door opened for them): locked in once
/// inside. They are walked there by [`walk_in`], or marched by the arm first (escort.rs).
pub fn open_taking(world: &mut World, watch: Entity, who: Entity) {
    let now = secs(world);
    let at = pos(world, who).unwrap_or_default();
    cell_door(world, true);
    world
        .get_resource_or_insert_with(Inquiries::default)
        .open
        .push(Inquiry {
            owner: String::new(),
            goods: Vec::new(),
            at,
            chest: None,
            room: String::new(),
            watch,
            step: Step::Taking { who, since: now },
            since: now,
            queue: Vec::new(),
        });
}

/// `who` walks into the lockup, the watch at their back (the time to get there counted from
/// now).
pub fn walk_in(world: &mut World, watch: Entity, who: Entity) {
    let now = secs(world);
    let cell = cell_at(world);
    cell_door(world, true);
    errand(
        world,
        who,
        Task::GoTo {
            at: cell,
            facing: None,
            action: String::new(),
        },
        TAKEN,
    );
    errand(
        world,
        watch,
        Task::Follow {
            whom: Whom::entity(who),
            gap: 1.8,
        },
        WALK,
    );
    if let Some(mut q) = world.get_resource_mut::<Inquiries>() {
        for i in q.open.iter_mut() {
            if let Step::Taking { who: w, since } = &mut i.step
                && *w == who
            {
                *since = now;
            }
        }
    }
}

/// Hands up and open before the chest, patting the air (animation's `placate`), or not.
fn placate(world: &mut World, who: Entity, on: f32) {
    if let Some(mut p) = world.get_mut::<AnimationParams>(who) {
        p.set(PLACATE, on);
    }
}

/// `who` is in the cell (or put there): the door shut and locked on them, held a day.
fn lock_up(world: &mut World, i: &mut Inquiry, who: Entity) {
    placate(world, who, 0.0);
    let cell = cell_at(world);
    let far = pos(world, who).is_some_and(|p| flat(p, cell) > IN_CELL_M);
    if far && let Some(mut t) = world.get_mut::<Transform>(who) {
        t.translation = cell;
    }
    // Kept there by the errand till let out.
    errand(
        world,
        who,
        Task::GoTo {
            at: cell,
            facing: None,
            action: String::new(),
        },
        TAKEN,
    );
    cell_door(world, false);
    let name = name_of(world, who);
    let until = hours(world) + HELD_H;
    world
        .get_resource_or_insert_with(Held::default)
        .held
        .push((name, until));
    end(world, i);
}

/// The inquiry is over: the watch back to his day.
fn end(world: &mut World, i: &mut Inquiry) {
    end_errand(world, i.watch);
    if let Step::Asking { who, .. } = i.step
        && world.get::<Errand>(who).is_some_and(|e| e.name == HOLD)
    {
        end_errand(world, who);
    }
    i.step = Step::Done;
}

/// Lets out whoever has been held long enough (`Update`).
fn let_out(world: &mut World, mut next: Local<f64>) {
    let now = secs(world);
    if now < *next {
        return;
    }
    *next = now + 2.0;
    let now_h = hours(world);
    let due: Vec<String> = world
        .get_resource::<Held>()
        .map(|h| {
            h.held
                .iter()
                .filter(|(_, until)| now_h >= *until)
                .map(|(n, _)| n.clone())
                .collect()
        })
        .unwrap_or_default();
    if due.is_empty() {
        return;
    }
    for name in &due {
        let who = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e);
        if let Some(who) = who {
            end_errand(world, who);
        }
    }
    cell_door(world, true);
    if let Some(mut h) = world.get_resource_mut::<Held>() {
        h.held.retain(|(n, _)| !due.contains(n));
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The tour's: the watch's legs hurried (it is put where it is walking: beside whom it is
/// going up to, or where the goods went from).
pub fn hurry(world: &mut World) {
    let steps: Vec<(Entity, Step, DVec3)> = world
        .get_resource::<Inquiries>()
        .map(|q| q.open.iter().map(|i| (i.watch, i.step, i.at)).collect())
        .unwrap_or_default();
    for (watch, step, at) in steps {
        let Some(here) = pos(world, watch) else {
            continue;
        };
        let to = match step {
            Step::Coming => Some(at + (here - at).with_y(0.0).normalize_or(DVec3::X) * 1.5),
            Step::Asking {
                who, beside: None, ..
            } => pos(world, who).map(|p| p + (here - p).with_y(0.0).normalize_or(DVec3::X) * 1.4),
            _ => None,
        };
        if let Some(to) = to
            && let Some(mut t) = world.get_mut::<Transform>(watch)
        {
            t.translation = DVec3::new(to.x, t.translation.y, to.z);
        }
    }
}

/// The tour's: the watch of the open inquiry asks `who`, in this order, from now on.
pub fn ask_in_order(world: &mut World, who: &[Entity]) {
    let now = secs(world);
    let Some(mut i) = world
        .get_resource_mut::<Inquiries>()
        .and_then(|mut q| q.open.pop())
    else {
        return;
    };
    if let Step::Asking { who: was, .. } = i.step
        && world.get::<Errand>(was).is_some_and(|e| e.name == HOLD)
    {
        end_errand(world, was);
    }
    i.queue = who.iter().rev().copied().collect();
    next(world, &mut i, now);
    world.resource_mut::<Inquiries>().open.push(i);
}

/// The tour's: whoever is being walked to the lockup is there.
pub fn in_the_cell_now(world: &mut World) {
    let cell = cell_at(world);
    let taking: Vec<Entity> = world
        .get_resource::<Inquiries>()
        .map(|q| {
            q.open
                .iter()
                .filter_map(|i| match i.step {
                    Step::Taking { who, .. } => Some(who),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    for who in taking {
        crate::escort::deliver_now(world, who);
        if let Some(mut t) = world.get_mut::<Transform>(who) {
            t.translation = cell;
        }
    }
}

/// What the watch is asking about and who it holds, for the tour's log.
pub fn summary(world: &World) -> String {
    let open: Vec<String> = world
        .get_resource::<Inquiries>()
        .map(|q| {
            q.open
                .iter()
                .map(|i| {
                    format!(
                        "{} asking for {} ({:?}, {} to go)",
                        name_of(world, i.watch),
                        i.owner,
                        i.step,
                        i.queue.len()
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let held: Vec<String> = world
        .get_resource::<Held>()
        .map(|h| {
            h.held
                .iter()
                .map(|(n, u)| format!("{n} till {u:.1}h"))
                .collect()
        })
        .unwrap_or_default();
    format!("open [{}]; held [{}]", open.join("; "), held.join(", "))
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Inquiries>()
        .init_resource::<Held>()
        .save_resource::<Held>()
        .add_systems(Update, (inquire, let_out));
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::{Interactor, MoveIntent};
    use engine_npc::days::{Activity, ResidentState, Schedule};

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
        app.init_resource::<Heard>();
        crate::owned::register(&mut app);
        register(&mut app);
        app.add_systems(PostUpdate, hear);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(3.0, 0.95, 0.0)),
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

    fn put(app: &mut App, e: Entity, at: DVec3) {
        if let Some(mut t) = app.world.get_mut::<Transform>(e) {
            t.translation = at;
        }
    }

    fn villager(app: &mut App, name: &str, groups: &[&str], at: DVec3) -> Entity {
        let mut r = Resident::new(format!("npc.{name}"), Schedule::default());
        for g in groups {
            r = r.of(g.to_string());
        }
        let mut st = ResidentState::default();
        st.activity = Activity::Work;
        app.world
            .spawn((
                Name::new(name.to_string()),
                crate::people::Person {
                    id: name.to_lowercase(),
                },
                r,
                st,
                Belongings::default(),
                Transform::from_translation(at),
            ))
            .id()
    }

    /// The watch walks up to `who` (the errand's legs stand in for).
    fn beside(app: &mut App, watch: Entity, who: Entity) {
        let p = app.world.get::<Transform>(who).unwrap().translation;
        put(app, watch, p + DVec3::new(1.2, 0.0, 0.0));
    }

    #[test]
    fn the_watch_turns_out_pockets_and_takes_whoever_has_the_goods() {
        let (mut app, h) = app();
        let chest = app
            .world
            .spawn((
                ItemContainer {
                    label: "Chest".into(),
                    owner: Some("household.marsh".into()),
                    rolled: true,
                    ..Default::default()
                },
                Transform::from_xyz(0.0, 0.25, 0.0),
            ))
            .id();
        let edda = villager(
            &mut app,
            "Edda Brand",
            &["household.brand", "faction.village_watch"],
            DVec3::new(80.0, 0.0, 0.0),
        );
        let cobb = villager(&mut app, "Cobb Marsh", &["household.marsh"], DVec3::X);
        let orm = villager(
            &mut app,
            "Orm Saddler",
            &["household.saddler"],
            DVec3::new(6.0, 0.0, 1.0),
        );
        let far = villager(
            &mut app,
            "Hild Saddler",
            &["household.saddler"],
            DVec3::new(40.0, 0.0, 0.0),
        );
        // The coat slipped into Orm's pockets.
        let records = app.world.resource::<RpgRecords>().clone();
        app.world
            .get_mut::<Belongings>(orm)
            .unwrap()
            .add(&records, "good_coat", 1, Some("household.marsh"))
            .unwrap();
        app.world
            .resource_mut::<crate::owned::StolenWord>()
            .goods
            .push(("good_coat".into(), "household.marsh".into(), 1e9));

        send_for_the_watch(
            &mut app.world,
            "household.marsh",
            vec!["good_coat".into()],
            DVec3::ZERO,
            Some(chest),
            "westend.marsh",
        );
        assert_eq!(
            app.world.get::<Errand>(edda).map(|e| e.name.clone()),
            Some(COME.to_string()),
            "the nearest of the watch is sent"
        );
        assert!(app.world.get::<Errand>(cobb).is_none());
        // He comes: Cobb nearest, then the hero, then Orm; Hild is too far to be asked.
        put(&mut app, edda, DVec3::new(0.5, 0.0, 0.5));
        tick(&mut app, 0.5);
        let order: Vec<Entity> = {
            let q = app.world.resource::<Inquiries>();
            q.open[0].queue.iter().rev().copied().collect()
        };
        assert_eq!(
            order,
            vec![h, orm],
            "everyone about after Cobb, nearest first"
        );
        assert!(!order.contains(&far));
        // Cobb: clean.
        beside(&mut app, edda, cobb);
        tick(&mut app, SEARCH_S as f32 + 1.0);
        // The hero: clean.
        beside(&mut app, edda, h);
        tick(&mut app, SEARCH_S as f32 + 1.0);
        // Orm: the coat.
        beside(&mut app, edda, orm);
        tick(&mut app, SEARCH_S as f32 + 1.0);
        let heard = app.world.resource::<Heard>();
        let searched: Vec<(Entity, f64)> = heard
            .0
            .iter()
            .filter(|e| e.kind == "searched_by")
            .map(|e| (e.target.unwrap(), e.amount))
            .collect();
        assert_eq!(searched, vec![(cobb, 0.0), (h, 0.0), (orm, 1.0)]);
        assert!(
            heard
                .1
                .iter()
                .any(|l| l.text.contains("What's this?") && l.text.contains("good coat")),
            "{:?}",
            heard.1.iter().map(|l| l.text.clone()).collect::<Vec<_>>()
        );
        assert!(
            heard
                .0
                .iter()
                .any(|e| e.kind == "blamed" && e.actor == Some(orm))
        );
        // The coat back in the chest, the Marshes' own again; word of it stops.
        assert_eq!(
            app.world.get::<Belongings>(orm).unwrap().count("good_coat"),
            0
        );
        let c = app.world.get::<ItemContainer>(chest).unwrap();
        assert!(
            c.stacks
                .iter()
                .any(|s| s.item == "good_coat" && s.stolen_from.is_none())
        );
        assert!(
            app.world
                .resource::<crate::owned::StolenWord>()
                .goods
                .is_empty()
        );
        // Walked to the lockup, the watch at his back.
        assert_eq!(
            app.world.get::<Errand>(orm).map(|e| e.name.clone()),
            Some(TAKEN.to_string())
        );
        assert_eq!(
            app.world.get::<Errand>(edda).map(|e| e.name.clone()),
            Some(WALK.to_string())
        );
        // In the cell: held a day, the watch back to his day.
        let cell = cell_at(&app.world);
        put(&mut app, orm, cell);
        tick(&mut app, 0.5);
        assert!(app.world.get::<Errand>(edda).is_none());
        assert_eq!(app.world.resource::<Held>().held.len(), 1);
        assert!(app.world.resource::<Inquiries>().open.is_empty());
    }

    #[test]
    fn the_goods_on_the_hero_are_the_theft_and_nothing_on_anyone_ends_it() {
        let (mut app, h) = app();
        let edda = villager(
            &mut app,
            "Edda Brand",
            &["household.brand", "faction.village_watch"],
            DVec3::new(20.0, 0.0, 0.0),
        );
        let records = app.world.resource::<RpgRecords>().clone();
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .add(&records, "good_coat", 1, Some("household.marsh"))
            .unwrap();
        send_for_the_watch(
            &mut app.world,
            "household.marsh",
            vec!["good_coat".into()],
            DVec3::ZERO,
            None,
            "westend.marsh",
        );
        put(&mut app, edda, DVec3::new(0.5, 0.0, 0.5));
        tick(&mut app, 0.5);
        beside(&mut app, edda, h);
        tick(&mut app, SEARCH_S as f32 + 1.0);
        let heard = app.world.resource::<Heard>();
        assert!(
            heard
                .0
                .iter()
                .any(|e| e.kind == "crime" && e.actor == Some(h) && e.target == Some(edda)),
            "the watch takes it for the theft"
        );
        assert!(app.world.resource::<Inquiries>().open.is_empty());
        assert!(app.world.get::<Errand>(edda).is_none());

        // Another theft, nobody about with the goods: it ends.
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .remove("good_coat", 1)
            .unwrap();
        send_for_the_watch(
            &mut app.world,
            "household.marsh",
            vec!["good_coat".into()],
            DVec3::ZERO,
            None,
            "westend.marsh",
        );
        put(&mut app, edda, DVec3::new(0.5, 0.0, 0.5));
        tick(&mut app, 0.5);
        beside(&mut app, edda, h);
        tick(&mut app, SEARCH_S as f32 + 1.0);
        assert!(app.world.resource::<Inquiries>().open.is_empty());
        assert!(
            app.world
                .resource::<Heard>()
                .1
                .iter()
                .any(|l| l.text.contains("long gone"))
        );
    }
}
