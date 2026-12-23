//! Searchers who look where a body could be hidden (the stealth page's "on the harder
//! difficulties, searches are organised: guards split up, check the obvious hiding places
//! first"), and a villager who finds something wrong at night waking the house first.
//!
//! * **Hiding places.** Someone searching ([`begin`]) goes round the chests and crates near the
//!   place, nearest first: kneels at each, heaves the lid up (the animation's `open_chest`, the
//!   lid on its hinges, lids.rs) and looks in; at a bed or a table they get down on their knees
//!   and look under it (`check_under`); at a hay heap they drive a hand into it twice (`prod`).
//!   The hero hiding in a box or the hay is found there ([`crate::hide`]). A body hidden in a
//!   box is found when the lid is up ([`LOOK_IN_AT`]): hauled out onto the floor beside it
//!   ([`crate::bodies::haul_out`]) and found as any body is (the cry, someone out cold shaken
//!   awake, the dead raising the alarm). Nothing anywhere: a shrug (`give_up_search`), and
//!   they stay watchful ([`crate::watch`]).
//! * **Who searches them.** One whose search for a noise or a glimpse came to nothing (NPC AI's
//!   `gave_up`, a hunt's searchers), by difficulty ([`places_for`]: none on Easy, the nearest
//!   on Medium, two on Hard, four above), beds and tables among them; and the watch looking
//!   for one of its own who never came to hand over ([`crate::watch`]): every box along the
//!   beat. The search was organised in the old towns the same way: the constable's hue went
//!   house to house and opened what could hide a man.
//! * **The house woken.** A villager who finds blood or the dead at night ([`dark`]) with their
//!   own household asleep near ([`HOUSE_M`]) goes to each sleeper's bedside and shakes them
//!   awake ([`rouse`]: `wake_sleeper`; they come up out of bed with `woke_in_bed` and look about
//!   as one roused by a noise, NPC AI's `Night`) before raising the alarm. Story event `woke`
//!   (actor the waker, target the sleeper, item `shaken`).

use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::combat::{CombatDifficulty, DifficultyTier};
use engine::world::{GameClock, SpokenLine};
use engine_anim::build::humanoid::{
    CHECK_UNDER_CLIP, CHECK_UNDER_SECS, GIVE_UP_CLIP, GIVE_UP_SECS, OPEN_CHEST_SECS, PROD_AT,
    PROD_CLIP, PROD_SECS, PRODS, UNDER_AHEAD, WAKE_SECS,
};
use engine_npc::days::Resident;
use engine_npc::{NpcBrain, NpcOrder};
use serde_json::json;

use crate::builder::FurnitureLook;
use showcase::furniture::Kind;

/// Hiding places this near the place a search gave up are looked in, m.
pub const SEARCH_M: f64 = 9.0;
/// A body hidden in a box is seen this far into the heave of its lid, s (the lid up).
pub const LOOK_IN_AT: f32 = OPEN_CHEST_SECS * 0.72;
/// Close enough to a place to look in it, m (flat).
const THERE_M: f64 = 0.55;
/// A place not reached in this long is passed over, s.
const GO_FOR_S: f32 = 30.0;
/// A villager wakes their own household asleep this near, m.
pub const HOUSE_M: f64 = 30.0;
/// How far a sleeper's bedside is walked to before the shake, s at most.
const BEDSIDE_FOR_S: f32 = 25.0;
/// The night, for waking the house first (hours).
pub const NIGHT_FROM: f64 = 21.5;
pub const NIGHT_TO: f64 = 5.5;

/// What kind of hiding place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceKind {
    /// A chest or a crate: the lid lifted and looked into.
    Box,
    /// A bed or a table: looked under.
    Under,
    /// A hay heap: a hand driven into it (the animation's `prod`).
    Hay,
}

/// A hiding place to look in: what, where to stand (feet, world) and which way to face.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub e: Entity,
    pub kind: PlaceKind,
    pub stand: DVec3,
    pub face: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Going,
    Looking,
    Shrug,
}

/// Someone going round the hiding places.
#[derive(Component, Debug, Clone)]
pub struct Searching {
    pub places: Vec<Place>,
    pub at: usize,
    step: Step,
    t: f32,
    errand: bool,
    order: Option<NpcOrder>,
    looked: bool,
    /// Whom they look for (the watch's missing one), if anyone.
    pub for_whom: Option<Entity>,
}

/// A villager waking their household before the alarm: the sleepers in turn, and what they
/// found.
#[derive(Component, Debug, Clone)]
pub struct Rousing {
    pub sleepers: Vec<Entity>,
    pub at: usize,
    shaking: bool,
    t: f32,
    errand: bool,
    order: Option<NpcOrder>,
    /// The body (or blood) found, where, and whether a horn is owed (the dead).
    pub then: Option<(Entity, DVec3, bool)>,
}

/// How many hiding places a search that came to nothing looks in, by difficulty.
pub fn places_for(tier: DifficultyTier) -> usize {
    match tier {
        DifficultyTier::Easy => 0,
        DifficultyTier::Medium => 1,
        DifficultyTier::Hard => 2,
        DifficultyTier::VeryHard | DifficultyTier::Extreme => 4,
    }
}

/// At night, for waking the house first?
pub fn dark(hour: f64) -> bool {
    !engine::world::hour_in(hour, NIGHT_TO, NIGHT_FROM)
}

fn hour(world: &World) -> f64 {
    world.get_resource::<GameClock>().map_or(12.0, |c| c.hour())
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn feet_of(world: &World, e: Entity) -> Option<DVec3> {
    let t = world.get::<Transform>(e)?;
    Some(if world.get::<crate::Hero>(e).is_some() {
        t.translation - DVec3::Y * 0.95
    } else {
        t.translation
    })
}

pub(crate) fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// The first word of a name ("Edda" of "Edda Brand").
pub(crate) fn first(world: &World, e: Entity) -> String {
    name_of(world, e)
        .split_whitespace()
        .next()
        .unwrap_or("Someone")
        .trim_end_matches(',')
        .to_string()
}

/// `who` says `text` (to `to`).
pub(crate) fn say(world: &mut World, who: Entity, to: Option<Entity>, text: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        to,
        ..SpokenLine::new(who, name, text)
    });
}

fn send(world: &mut World, e: Entity, at: DVec3, face: DVec3, run: bool, name: &str) -> bool {
    let errand = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [face.x, face.y, face.z], "run": run, "name": name}),
    )
    .is_ok();
    if !errand && let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(NpcOrder::MoveTo { at });
    }
    errand
}

fn off(world: &mut World, e: Entity) {
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "off": true}),
    );
}

fn hold(world: &mut World, e: Entity, at: DVec3) {
    if let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(NpcOrder::Hold { at });
    }
}

pub(crate) fn let_go(world: &mut World, e: Entity, order: Option<NpcOrder>) {
    if let Some(mut b) = world.get_mut::<NpcBrain>(e)
        && matches!(
            b.order,
            Some(NpcOrder::Hold { .. } | NpcOrder::MoveTo { .. })
        )
    {
        b.order = order;
    }
}

/// Puts `e` at `feet` facing `face` (snapped, the clip's spot).
fn snap(world: &mut World, e: Entity, feet: DVec3, face: Vec3) {
    if world.get::<crate::Hero>(e).is_some() {
        crate::flow::place_hero(world, e, feet, face);
        return;
    }
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation = DVec3::new(feet.x, t.translation.y, feet.z);
        if let Some(q) = crate::alarm::facing_turn(face) {
            t.rotation = q;
        }
    }
}

/// Whether `e` is down, out cold, asleep or taken up with something else already.
fn taken_up(world: &World, e: Entity) -> bool {
    world
        .get::<engine_rpg::Vitals>(e)
        .is_some_and(|v| v.down || v.health <= 0.0)
        || engine_rpg::takedowns::senseless(world, e)
        || crate::bodies::body(world, e).is_some()
        || crate::takedown::asleep_in_bed(world, e)
        || world.get::<crate::alarm::Alarming>(e).is_some()
        || world.get::<crate::bell::Ringing>(e).is_some()
        || world.get::<crate::bodies::Waking>(e).is_some()
}

// ---------------------------------------------------------------- hiding places

/// Where one stands to look in a box (`side` +1 its front, −1 its back): kneeling at its rim,
/// as the lid's clip has it.
fn box_stand(t: &Transform, size: Vec3, side: f32) -> (DVec3, Vec3) {
    use engine_anim::build::humanoid::{CHEST_AHEAD, CHEST_DEPTH};
    let front = (t.rotation * Vec3::Z * side)
        .with_y(0.0)
        .normalize_or(Vec3::Z);
    let ahead = size.z * 0.5 + CHEST_AHEAD - CHEST_DEPTH * 0.5;
    let floor = t.translation.y - f64::from(size.y * 0.5);
    let at = t.translation + (front * ahead).as_dvec3();
    (DVec3::new(at.x, floor, at.z), -front)
}

/// Where one kneels to look under a bed or a table (the side nearest `from`).
fn under_stand(t: &Transform, size: Vec3, from: DVec3) -> (DVec3, Vec3) {
    // Along its short side's axis: a bed is looked under from its long side.
    let (axis, half) = if size.x >= size.z {
        (t.rotation * Vec3::Z, size.z * 0.5)
    } else {
        (t.rotation * Vec3::X, size.x * 0.5)
    };
    let axis = axis.with_y(0.0).normalize_or(Vec3::Z);
    let to = (from - t.translation).as_vec3().with_y(0.0);
    let side = if to.dot(axis) >= 0.0 { axis } else { -axis };
    let floor = t.translation.y - f64::from(size.y * 0.5);
    let at = t.translation + (side * (half + UNDER_AHEAD)).as_dvec3();
    (DVec3::new(at.x, floor, at.z), -side)
}

/// Where one stands to drive a hand into a hay heap (middle `c`, radii `r`), the side nearest
/// `from`: the fist [`HAY_IN_M`] into it at the `prod`'s height.
fn hay_stand(t: &Transform, from: DVec3) -> (DVec3, Vec3) {
    let c = t.translation;
    let to = (from - c).with_y(0.0);
    let out = if to.length() > 1e-6 {
        to.normalize()
    } else {
        DVec3::X
    };
    let floor = from.y;
    let edge = crate::hide::hay_edge(t, out, floor + f64::from(PROD_AT.y));
    let back = edge + f64::from(-PROD_AT.z) - HAY_IN_M;
    let at = DVec3::new(c.x, floor, c.z) + out * back;
    (at, (-out).as_vec3())
}

/// A searcher's fist goes this far into a hay heap, m.
const HAY_IN_M: f64 = 0.55;

/// The hiding places within `within` of `around`, nearest first: boxes that hold things and,
/// with `under`, beds and tables and hay heaps. `from` is where the searcher comes from (which side of each
/// they kneel at).
pub fn places_near(
    world: &mut World,
    around: DVec3,
    within: f64,
    from: DVec3,
    under: bool,
) -> Vec<Place> {
    let mut out: Vec<(f64, Place)> = Vec::new();
    let all: Vec<(Entity, Transform, Option<FurnitureLook>, bool, bool)> = {
        let mut q = world.query::<(
            Entity,
            &Transform,
            Option<&FurnitureLook>,
            Has<engine_rpg::ItemContainer>,
            Has<crate::hide::Hay>,
        )>();
        q.iter(world)
            .filter(|(_, t, ..)| t.translation.distance(around) <= within)
            .map(|(e, t, f, c, hay)| (e, *t, f.cloned(), c, hay))
            .collect()
    };
    for (e, t, look, holds, hay) in all {
        if hay {
            if under {
                let (stand, face) = hay_stand(&t, from);
                out.push((
                    t.translation.distance(around),
                    Place {
                        e,
                        kind: PlaceKind::Hay,
                        stand,
                        face,
                    },
                ));
            }
            continue;
        }
        let d = t.translation.distance(around);
        if holds && let Some(size) = crate::bodies::box_size(world, e) {
            // The side toward whoever comes: the lid's clip turns the box to them anyway.
            let to = (from - t.translation).as_vec3().with_y(0.0);
            let side = if to.dot(t.rotation * Vec3::Z) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let (stand, face) = box_stand(&t, size, side);
            out.push((
                d,
                Place {
                    e,
                    kind: PlaceKind::Box,
                    stand,
                    face,
                },
            ));
        } else if under
            && let Some(f) = &look
            && matches!(f.kind, Kind::Bed | Kind::Table)
        {
            let (stand, face) = under_stand(&t, f.size, from);
            out.push((
                d,
                Place {
                    e,
                    kind: PlaceKind::Under,
                    stand,
                    face,
                },
            ));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, p)| p).collect()
}

/// `who` goes round up to `max` hiding places near `around` (beds and tables too with
/// `under`), looking for whoever is hidden there (`for_whom`: the one they miss). Whether
/// there was anywhere to look.
pub fn begin(
    world: &mut World,
    who: Entity,
    around: DVec3,
    max: usize,
    for_whom: Option<Entity>,
    under: bool,
) -> bool {
    if max == 0
        || world.get::<Searching>(who).is_some()
        || world.get::<Rousing>(who).is_some()
        || world.get::<crate::Hero>(who).is_some()
        || taken_up(world, who)
    {
        return false;
    }
    let Some(from) = feet_of(world, who) else {
        return false;
    };
    let within = if for_whom.is_some() {
        crate::watch::BEAT_M
    } else {
        SEARCH_M
    };
    let mut places = places_near(world, around, within, from, under);
    places.truncate(max);
    let Some(first) = places.first().copied() else {
        return false;
    };
    let order = world.get::<NpcBrain>(who).and_then(|b| b.order);
    let look = first.stand + first.face.as_dvec3() + DVec3::Y * 0.5;
    let errand = send(world, who, first.stand, look, false, "rpg.search_place");
    world.entity_mut(who).insert(Searching {
        places,
        at: 0,
        step: Step::Going,
        t: 0.0,
        errand,
        order,
        looked: false,
        for_whom,
    });
    true
}

/// Looks into the box at `place`: a body hidden there is hauled out and found, and the hero
/// hiding there is found ([`crate::hide::found`]).
fn look_in(world: &mut World, who: Entity, place: Place) -> Option<Entity> {
    if crate::hide::place(world) == Some(place.e) {
        crate::hide::found(world, who);
        return crate::flow::hero(world);
    }
    let body = world
        .query::<(Entity, &crate::bodies::HiddenIn)>()
        .iter(world)
        .find(|(_, h)| h.chest == place.e)
        .map(|(e, _)| e)?;
    let kind = crate::bodies::body(world, body).unwrap_or("out_cold");
    crate::bodies::haul_out(world, body, who)?;
    crate::bodies::found(world, who, body, kind);
    Some(body)
}

fn end(world: &mut World, e: Entity, s: &Searching, found: bool) {
    world.entity_mut(e).remove::<Searching>();
    if s.errand {
        off(world, e);
    }
    let_go(world, e, s.order);
    if !found {
        crate::watch::watchful(world, e, "searched");
        if let Some(m) = s.for_whom {
            crate::watch::not_found(world, e, m);
        }
    }
}

/// The searchers go round their places (`Update`).
fn search(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Searching)> = world
        .query::<(Entity, &Searching)>()
        .iter(world)
        .map(|(e, s)| (e, s.clone()))
        .collect();
    for (e, mut s) in all {
        // Down, or off after something they found or heard: the search is theirs no more (an
        // errand of someone else's they keep).
        if taken_up(world, e) {
            world.entity_mut(e).remove::<Searching>();
            continue;
        }
        s.t += dt;
        let Some(place) = s.places.get(s.at).copied() else {
            end(world, e, &s, false);
            continue;
        };
        let gone = world.get::<Transform>(place.e).is_none();
        match s.step {
            Step::Going => {
                let near = feet_of(world, e)
                    .is_some_and(|f| (f - place.stand).with_y(0.0).length() < THERE_M);
                if gone || (!near && s.t > GO_FOR_S) {
                    next(world, e, &mut s);
                } else if near {
                    if s.errand {
                        off(world, e);
                        s.errand = false;
                    }
                    let (stand, face) = match place.kind {
                        PlaceKind::Box => crate::lids::open(world, place.e, e)
                            .unwrap_or((place.stand, place.face)),
                        PlaceKind::Under | PlaceKind::Hay => (place.stand, place.face),
                    };
                    snap(world, e, stand, face);
                    hold(world, e, stand);
                    if let Some(p) = s.places.get_mut(s.at) {
                        p.stand = stand;
                        p.face = face;
                    }
                    trigger(
                        world,
                        e,
                        match place.kind {
                            PlaceKind::Box => "open_chest",
                            PlaceKind::Under => CHECK_UNDER_CLIP,
                            PlaceKind::Hay => PROD_CLIP,
                        },
                    );
                    s.step = Step::Looking;
                    s.t = 0.0;
                    s.looked = false;
                }
            }
            Step::Looking => {
                if place.kind == PlaceKind::Box && !s.looked && s.t >= LOOK_IN_AT {
                    s.looked = true;
                    // Their order back before the find takes them (the alarm keeps it).
                    let_go(world, e, s.order);
                    if look_in(world, e, place).is_some() {
                        world.entity_mut(e).remove::<Searching>();
                        continue;
                    }
                    hold(world, e, place.stand);
                }
                // The second thrust into the hay finds whoever lies in it.
                if place.kind == PlaceKind::Hay && !s.looked && s.t >= PRODS[1] {
                    s.looked = true;
                    if crate::hide::place(world) == Some(place.e) {
                        let_go(world, e, s.order);
                        crate::hide::found(world, e);
                        world.entity_mut(e).remove::<Searching>();
                        continue;
                    }
                }
                let secs = match place.kind {
                    PlaceKind::Box => OPEN_CHEST_SECS + 0.3,
                    PlaceKind::Under => CHECK_UNDER_SECS,
                    PlaceKind::Hay => PROD_SECS,
                };
                if s.t >= secs {
                    next(world, e, &mut s);
                }
            }
            Step::Shrug => {
                if s.t >= GIVE_UP_SECS {
                    end(world, e, &s, false);
                    continue;
                }
            }
        }
        if world.get::<Searching>(e).is_some() {
            world.entity_mut(e).insert(s);
        }
    }
}

/// On to the next place, or the shrug after the last.
fn next(world: &mut World, e: Entity, s: &mut Searching) {
    s.at += 1;
    s.t = 0.0;
    if let Some(p) = s.places.get(s.at).copied() {
        let look = p.stand + p.face.as_dvec3() + DVec3::Y * 0.5;
        s.errand = send(world, e, p.stand, look, false, "rpg.search_place");
        s.step = Step::Going;
    } else {
        if let Some(at) = feet_of(world, e) {
            hold(world, e, at);
        }
        trigger(world, e, GIVE_UP_CLIP);
        s.step = Step::Shrug;
    }
}

// ---------------------------------------------------------------- the house woken

/// Whether `e` belongs to household `of` (a group of theirs).
fn household_of(world: &World, e: Entity) -> Option<String> {
    world
        .get::<Resident>(e)?
        .groups
        .iter()
        .find(|g| g.starts_with("household."))
        .cloned()
}

/// `finder`'s household asleep near them, nearest first.
pub fn sleepers_of(world: &mut World, finder: Entity) -> Vec<Entity> {
    let Some(house) = household_of(world, finder) else {
        return Vec::new();
    };
    let Some(me) = feet_of(world, finder) else {
        return Vec::new();
    };
    let near: Vec<(Entity, f64)> = {
        let mut q = world.query::<(Entity, &Transform, &Resident)>();
        q.iter(world)
            .filter(|(e, _, r)| *e != finder && r.groups.contains(&house))
            .map(|(e, t, _)| (e, t.translation.distance(me)))
            .filter(|&(_, d)| d <= HOUSE_M)
            .collect()
    };
    let mut near: Vec<(Entity, f64)> = near
        .into_iter()
        .filter(|&(e, _)| crate::takedown::asleep_in_bed(world, e))
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    near.into_iter().map(|(e, _)| e).collect()
}

/// A villager who found `body` (dead, or blood) at night wakes their household first: whether
/// there was anyone to wake (the alarm follows, raised by [`rouse`]).
pub fn rouse_house(
    world: &mut World,
    finder: Entity,
    body: Entity,
    toward: DVec3,
    horn: bool,
) -> bool {
    if !dark(hour(world)) || world.get::<crate::Hero>(finder).is_some() {
        return false;
    }
    let sleepers = sleepers_of(world, finder);
    if sleepers.is_empty() {
        return false;
    }
    rouse(world, finder, sleepers, Some((body, toward, horn)))
}

/// `waker` goes to each of `sleepers` in their beds in turn and shakes them awake; then raises
/// the alarm over `then`'s body, if any. Whether they set off.
pub fn rouse(
    world: &mut World,
    waker: Entity,
    sleepers: Vec<Entity>,
    then: Option<(Entity, DVec3, bool)>,
) -> bool {
    let Some(first) = sleepers.first().copied() else {
        return false;
    };
    if world.get::<Rousing>(waker).is_some() || taken_up(world, waker) {
        return false;
    }
    let order = world.get::<NpcBrain>(waker).and_then(|b| b.order);
    let errand = go_bedside(world, waker, first);
    world.entity_mut(waker).insert(Rousing {
        sleepers,
        at: 0,
        shaking: false,
        t: 0.0,
        errand,
        order,
        then,
    });
    true
}

fn bedside(world: &World, waker: Entity, sleeper: Entity) -> Option<(DVec3, Vec3)> {
    let vt = world.get::<Transform>(sleeper).copied()?;
    Some(crate::takedown::bedside(world, waker, &vt))
}

fn go_bedside(world: &mut World, waker: Entity, sleeper: Entity) -> bool {
    let Some((spot, _)) = bedside(world, waker, sleeper) else {
        return false;
    };
    let look = world
        .get::<Transform>(sleeper)
        .map_or(spot, |t| t.translation);
    send(world, waker, spot, look, true, "rpg.wake_house")
}

/// The wakers go bed to bed (`Update`).
fn rousing(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Rousing)> = world
        .query::<(Entity, &Rousing)>()
        .iter(world)
        .map(|(e, r)| (e, r.clone()))
        .collect();
    for (e, mut r) in all {
        let down = world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
            || engine_rpg::takedowns::senseless(world, e)
            || crate::bodies::body(world, e).is_some();
        if down {
            world.entity_mut(e).remove::<Rousing>();
            if r.errand {
                off(world, e);
            }
            continue;
        }
        r.t += dt;
        let sleeper = r.sleepers.get(r.at).copied();
        let done = match sleeper {
            None => true,
            Some(s) if !r.shaking => {
                let spot = bedside(world, e, s);
                let near = spot.is_some_and(|(p, _)| {
                    feet_of(world, e).is_some_and(|f| (f - p).with_y(0.0).length() < THERE_M)
                });
                let still_asleep = crate::takedown::asleep_in_bed(world, s);
                if !still_asleep || spot.is_none() || (!near && r.t > BEDSIDE_FOR_S) {
                    r.at += 1;
                    r.t = 0.0;
                    if let Some(n) = r.sleepers.get(r.at).copied() {
                        r.errand = go_bedside(world, e, n);
                    }
                    r.at >= r.sleepers.len()
                } else if near {
                    if r.errand {
                        off(world, e);
                        r.errand = false;
                    }
                    if let Some((p, _)) = spot {
                        hold(world, e, p);
                    }
                    crate::bell::wake(world, e, s);
                    let text = if r.then.is_some() {
                        "Up! Get up! Someone's been about."
                    } else {
                        "Up! Get up!"
                    };
                    say(world, e, Some(s), text);
                    r.shaking = true;
                    r.t = 0.0;
                    false
                } else {
                    false
                }
            }
            Some(_) => {
                if r.t >= WAKE_SECS {
                    r.shaking = false;
                    r.at += 1;
                    r.t = 0.0;
                    if let Some(n) = r.sleepers.get(r.at).copied() {
                        r.errand = go_bedside(world, e, n);
                    }
                    r.at >= r.sleepers.len()
                } else {
                    false
                }
            }
        };
        if done {
            world.entity_mut(e).remove::<Rousing>();
            if r.errand {
                off(world, e);
            }
            let_go(world, e, r.order);
            if let Some((body, toward, horn)) = r.then {
                crate::alarm::raise(world, e, body, toward, horn);
            }
        } else {
            world.entity_mut(e).insert(r);
        }
    }
}

/// The search an NPC AI searcher's coming to nothing leads to, by difficulty (`gave_up` and
/// the like, through [`crate::watch`]).
pub fn after_nothing(world: &mut World, who: Entity) {
    let tier = world
        .get_resource::<CombatDifficulty>()
        .map_or(DifficultyTier::Medium, |d| d.tier);
    if let Some(at) = feet_of(world, who) {
        begin(world, who, at, places_for(tier), None, true);
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (search, rousing).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lids::Lidded;
    use engine::core::time::TimeSource;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 30.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        crate::lids::register(&mut app);
        register(&mut app);
        app
    }

    fn chest(app: &mut App, at: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new("watch chest"),
                Transform::from_translation(at),
                GlobalTransform::default(),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [1.0, 0.55, 0.55],
                    },
                    StandardMaterial::default(),
                ),
                FurnitureLook {
                    kind: Kind::Chest,
                    size: Vec3::new(1.0, 0.55, 0.55),
                    seed: 1,
                },
                engine_rpg::ItemContainer::with_loot("Watch chest", "watch_box"),
            ))
            .id()
    }

    #[test]
    fn the_difficulty_says_how_many_places_are_looked_in() {
        assert_eq!(places_for(DifficultyTier::Easy), 0);
        assert_eq!(places_for(DifficultyTier::Medium), 1);
        assert!(places_for(DifficultyTier::Hard) > places_for(DifficultyTier::Medium));
        assert!(places_for(DifficultyTier::Extreme) >= places_for(DifficultyTier::Hard));
        assert!(dark(23.0) && dark(3.0) && !dark(12.0));
    }

    #[test]
    fn a_searcher_kneels_at_the_nearest_box_and_hauls_out_the_body_hidden_in_it() {
        let mut app = app();
        let near = chest(&mut app, DVec3::new(3.0, 0.275, 0.0));
        let far = chest(&mut app, DVec3::new(-6.0, 0.275, 0.0));
        app.update();
        app.update();
        assert!(
            app.world.get::<Lidded>(near).is_some(),
            "the chest got its lid"
        );
        let body = app
            .world
            .spawn((
                Name::new("Aldo Wren"),
                Transform::from_translation(DVec3::new(1.0, 0.0, 1.0)),
                GlobalTransform::default(),
                crate::people::Person { id: "aldo".into() },
                crate::people::Fallen::default(),
            ))
            .id();
        crate::bodies::hide(&mut app.world, body, near);
        assert!(crate::bodies::hidden(&app.world, body));
        let who = app
            .world
            .spawn((
                Name::new("Brannoc"),
                Transform::from_translation(DVec3::new(0.0, 0.0, 2.0)),
                GlobalTransform::default(),
                crate::people::Person {
                    id: "brannoc".into(),
                },
            ))
            .id();
        assert!(begin(
            &mut app.world,
            who,
            DVec3::ZERO,
            4,
            Some(body),
            false
        ));
        let s = app.world.get::<Searching>(who).unwrap().clone();
        assert_eq!(s.places[0].e, near, "nearest first");
        assert!(s.places.iter().any(|p| p.e == far));
        // Walked there (no NPC AI here): put at the place.
        let stand = s.places[0].stand;
        app.world.get_mut::<Transform>(who).unwrap().translation = stand;
        app.update();
        let lid = app.world.get::<Lidded>(near).unwrap().hinge;
        assert!(
            app.world
                .get::<crate::lids::Lid>(lid)
                .unwrap()
                .opening
                .is_some(),
            "the lid is heaved up"
        );
        let mut found = false;
        for _ in 0..((LOOK_IN_AT + 0.5) * 30.0) as usize {
            app.update();
            if !crate::bodies::hidden(&app.world, body) {
                found = true;
                break;
            }
        }
        assert!(found, "the body is found when the lid is up");
        assert!(app.world.get::<Searching>(who).is_none());
        assert_eq!(
            app.world.get::<crate::bodies::Found>(body).map(|f| f.by),
            Some(who)
        );
        let bp = app.world.get::<Transform>(body).unwrap().translation;
        let cp = app.world.get::<Transform>(near).unwrap().translation;
        let d = (bp - cp).with_y(0.0).length();
        assert!(d > 0.5 && d < 2.0, "laid out beside the chest ({d:.2} m)");
    }

    #[test]
    fn a_search_with_nothing_found_ends_in_a_shrug_and_watchfulness() {
        let mut app = app();
        let c = chest(&mut app, DVec3::new(2.0, 0.275, 0.0));
        app.update();
        let who = app
            .world
            .spawn((
                Name::new("Brannoc"),
                Transform::from_translation(DVec3::new(0.0, 0.0, 2.0)),
                GlobalTransform::default(),
                crate::people::Person {
                    id: "brannoc".into(),
                },
            ))
            .id();
        assert!(begin(&mut app.world, who, DVec3::ZERO, 1, None, false));
        let stand = app.world.get::<Searching>(who).unwrap().places[0].stand;
        assert_eq!(app.world.get::<Searching>(who).unwrap().places[0].e, c);
        app.world.get_mut::<Transform>(who).unwrap().translation = stand;
        for _ in 0..((OPEN_CHEST_SECS + GIVE_UP_SECS + 1.0) * 30.0) as usize {
            app.update();
        }
        assert!(app.world.get::<Searching>(who).is_none(), "done");
        assert!(crate::watch::is_watchful(&app.world, who));
    }
}
