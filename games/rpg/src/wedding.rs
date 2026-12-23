//! Weddings at the West End chapel: the story's couple wed at its door on the rest day after
//! their banns, the bell pealing over them, grain thrown as they walk out between the guests
//! and their health drunk on the green; the hero a guest among them.
//!
//! * **Why.** NPC AI weds two of the town every rest day afternoon (`engine_npc::wedding`), and
//!   since round 58 the West End has a church door to be wed at: any two grown, at leisure and
//!   of different households, picked by the day. The valley's grown folk are mostly married
//!   already, so Garr Holm the smith could have been wed to Ilse Tull with Hesse and Brannoc
//!   looking on. Here the game says who marries: the town's own pick is kept quiet
//!   ([`Weddings::quiet`], opened only for a `wed` story event, [`guard`]), and the story's
//!   couple ([`COUPLE`]) is wed by one, which NPC AI then holds as its own.
//! * **The banns.** Until they are wed their banns hang on Halfbell's board: who, where, and
//!   that any who know cause why not should tell Mother Agnet; after, the news that they were
//!   ([`Banns`]).
//! * **The day.** The first rest day [`BANNS_DAYS`] after the banns went up, at [`WED_H`] (a
//!   little before the town would pick its own): NPC AI gathers their households and the
//!   neighbours at leisure before the church door (the lychgate), the vows, the ring, the
//!   grain, the green. The chapel's bell swings high for the peal (`crate::chapel`).
//! * **The grain.** NPC AI throws it but draws nothing: here each handful is a spray of pale
//!   wheat out of the hand, opening as it flies and falling over the couple, and where it
//!   falls it lies, strewn on the path until the next morning ([`Grain`]).
//! * **The hero.** While the couple walk out and they are near: "Throw grain over the couple"
//!   (two handfuls, the animation module's `grain_cast`), and the one it falls on thanks them.
//!   At the feast on the green: "Drink to Corwen and Lark" (its `toast_once`, a tankard in
//!   hand). The party sees both (`merry`).
//!
//! The banns were read three Sundays before a wedding so that any impediment could be told
//! (the Fourth Lateran Council, 1215); the couple were wed at the church door and the guests
//! threw wheat over them for plenty (Cressy, *Birth, Marriage and Death*, 1997).

use engine::core::math::hash01;
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::render::{InstanceRow, MeshInstances, MeshRenderer, Shape, StandardMaterial};
use engine::world::animation::{AnimationTrigger, SkeletonPose};
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, MoveIntent, SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::funeral::Way;
use engine_npc::wedding::{FLIGHT_S, Toss, UNTIL_H, Weddings};
use engine_rpg::Party;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::flow::hero;

/// The story's couple (person ids), the first and the second as NPC AI weds them.
pub const COUPLE: [&str; 2] = ["corwen", "lark"];
/// Their banns, then the news that they were wed: one notice on Halfbell's board.
pub const BANNS_ID: &str = "banns_corwen_lark";
const BOARD: &str = "halfbell";
const BANNS_TITLE: &str = "Banns of marriage";
const BANNS_TEXT: &str = "STAND-IN. Corwen, coppersmith and fiddler of the West End, and Lark \
     Marsh of the same are to be wed at the door of the West End chapel on a rest day, after \
     dinner. If any know cause why they may not be joined together, let them tell Mother \
     Agnet.";
const BANNS_FROM: &str = "Mother Agnet, for the West End chapel";
const WED_TITLE: &str = "Wed at the West End";
const WED_TEXT: &str = "STAND-IN. Corwen and Lark Marsh were wed at the door of the West End \
     chapel on the rest day, under a shower of grain, and their health was drunk on the green. \
     Joy to them both.";

/// The wedding is held on the first rest day this many days after the banns went up, from
/// this hour (a little before NPC AI's own `FROM_H`) until its `UNTIL_H`.
pub const BANNS_DAYS: u64 = 2;
pub const WED_H: f64 = 13.2;
/// A `wed` heard opens the town to a wedding for this long (s); one the game asked for that
/// never began is asked for again after this long (s).
const OPEN_S: f64 = 6.0;
const RETRY_S: f64 = 30.0;

/// Grains to a handful; a grain's size (m: a wheat kernel made big enough to see from a few
/// meters) and colour.
const GRAINS: usize = 24;
const GRAIN_SIZE: [f32; 3] = [0.013, 0.008, 0.008];
const WHEAT: u32 = 0xd6b36a;
/// The spray: how wide it has opened by the end of its flight (m), how far the last grains
/// trail the first out of the hand (s), how long they take to fall from the head they were
/// thrown at to the ground (s), how far they bounce (m).
const SPREAD_M: f64 = 0.55;
const LAG_S: f64 = 0.16;
const FALL_S: f64 = 0.35;
const BOUNCE_M: f64 = 0.35;
/// A handful drawn is kept in mind this long (s) so it is drawn once; the most grains left
/// lying.
const SEEN_S: f64 = 10.0;
const STREWN_MOST: usize = 1400;

/// The hero throws while the couple walk out within this of them (m), this many handfuls;
/// drinks to them at the feast from this near (m); the use point's reach; the thanks this
/// long after the grain leaves the hand or the cup goes up (s).
const THROW_NEAR_M: f64 = 5.5;
const HANDFULS: u8 = 2;
const TOAST_NEAR_M: f64 = 6.5;
const REACH_M: f32 = 7.0;
const THANKS_AFTER_S: f32 = 0.6;
/// The hero's triggers (`crate::acts` plays the animation module's clips for them).
pub const GRAIN_TRIGGER: &str = "cast_grain";
pub const TOAST_TRIGGER: &str = "toast_couple";
/// The party's deed for a handful of grain or a cup raised (engine_rpg's `party::DEEDS`).
const DEED: &str = "merry";
const GRAIN_PROMPT: &str = "Throw grain over the couple";
const THANKS: [&str; 3] = [
    "Ha! Thank you!",
    "It's in my hair! Bless you.",
    "Thank you, friend!",
];
const TOASTED: [&str; 2] = ["And to you, friend!", "Drink up, there's more!"];

/// The banns and who has been wed (kept in saves).
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Banns {
    /// The game day the banns went up.
    pub posted: Option<u64>,
    /// The story's couples wed, as NPC AI names them in `wedded` ("corwen lark").
    pub wed: Vec<String>,
    /// The news that they were is up.
    pub told: bool,
}

/// When the town may hold a wedding, and when the game last asked for its own.
#[derive(Resource, Debug, Default)]
struct Guard {
    /// A `wed` heard: open until then (world s).
    open_until: f64,
    asked: Option<f64>,
}

/// A wedding's parts, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Gathering,
    Vows,
    Walking,
    Feast,
}

/// The wedding under way: the couple (the first, the second), the way from the church door to
/// the green, its part, the couple's ids.
#[derive(Debug, Clone)]
pub struct Under {
    pub couple: [Entity; 2],
    pub way: Way,
    pub part: Part,
    pub ids: String,
}

/// The wedding as the game follows it: whose, its part and since when (world s), and what the
/// hero has done at it.
#[derive(Resource, Debug, Clone, Default)]
pub struct Following {
    pub ids: String,
    pub part: Option<Part>,
    pub since: f64,
    pub handfuls: u8,
    pub toasted: bool,
}

/// The grain at a wedding: handfuls in the air (NPC AI's and the hero's) and the grains they
/// left lying, each drawn as one set of instances; the ground is swept each morning.
#[derive(Resource, Default)]
pub struct Grain {
    /// Each handful and the ground's height where it falls.
    flying: Vec<(Toss, f64)>,
    /// Handfuls already drawn: who, when (its bits), and when seen (world s).
    seen: Vec<(Entity, u64, f64)>,
    /// The grains lying: where, their handful's seed, which grain.
    strewn: Vec<(DVec3, (i64, u64), usize)>,
    /// Grains in the air this frame.
    aloft: usize,
    anchor: Option<DVec3>,
    day: u64,
    air: Option<Entity>,
    ground: Option<Entity>,
    dirty: bool,
}

/// What the hero does at the wedding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Grain,
    Toast,
}

/// The hero at it, held still: for which of the couple, how far in (s).
#[derive(Resource, Debug, Clone)]
struct AtWedding {
    act: Act,
    to: Entity,
    t: f32,
    done: bool,
    thanked: bool,
    place: String,
}

/// What E does at the wedding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Grain,
    Toast,
}

/// The hero's use point at the wedding.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
    pick: Option<Pick>,
}

fn now(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn couple_key() -> String {
    COUPLE.join(" ")
}

/// One of the valley's people by their record's id.
fn person(world: &mut World, id: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &crate::people::Person)>();
    q.iter(world).find(|(_, p)| p.id == id).map(|(e, _)| e)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn first_name(world: &World, e: Entity) -> String {
    let n = name_of(world, e);
    n.split_whitespace().next().unwrap_or("them").to_string()
}

/// The ground under `at`, near `near`'s height.
fn floor(world: &World, at: DVec3, near: f64) -> f64 {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(at.x, near + 1.0, at.z)))
        .filter(|y| (y - near).abs() < 0.8)
        .unwrap_or(near)
}

/// The way's length (m).
fn way_len(w: &Way) -> f64 {
    w.points.windows(2).map(|p| flat(p[0], p[1])).sum()
}

/// The wedding under way, if any.
pub fn current(world: &World) -> Option<Under> {
    let w = world.get_resource::<Weddings>()?.weddings().first()?;
    let c = w.couple();
    if c.len() < 2 {
        return None;
    }
    let part = if w.vows() {
        Part::Vows
    } else if w.walking() {
        Part::Walking
    } else if w.feasting() {
        Part::Feast
    } else {
        Part::Gathering
    };
    Some(Under {
        couple: [c[0], c[1]],
        way: w.way.clone(),
        part,
        ids: w.ids.join(" "),
    })
}

/// The wedding's part now and how far into it (s).
pub fn part(world: &World) -> Option<(Part, f64)> {
    let f = world.get_resource::<Following>()?;
    f.part.map(|p| (p, now(world) - f.since))
}

/// Has the wedding come to `part` and been at it `secs` (or gone on past it)?
pub fn reached(world: &World, part: Part, secs: f64) -> bool {
    self::part(world).is_some_and(|(p, t)| p > part || (p == part && t >= secs))
}

/// Handfuls the hero has thrown at the wedding under way, and whether they drank to it.
pub fn handfuls(world: &World) -> u8 {
    world.get_resource::<Following>().map_or(0, |f| f.handfuls)
}

pub fn toasted(world: &World) -> bool {
    world.get_resource::<Following>().is_some_and(|f| f.toasted)
}

/// The middle between the two of the couple (feet).
fn middle(world: &World, couple: [Entity; 2]) -> Option<DVec3> {
    let a = world.get::<Transform>(couple[0])?.translation;
    let b = world.get::<Transform>(couple[1])?.translation;
    Some((a + b) * 0.5)
}

/// The one of the couple nearer the hero, and where they stand.
fn nearer(world: &World, h: Entity, couple: [Entity; 2]) -> Option<(Entity, DVec3)> {
    let me = feet(world, h)?;
    couple
        .iter()
        .filter_map(|&e| world.get::<Transform>(e).map(|t| (e, t.translation)))
        .min_by(|a, b| flat(a.1, me).total_cmp(&flat(b.1, me)))
}

/// Is it the day and the hour for the story's couple to be wed: the banns up long enough, the
/// rest day, after dinner, and not wed yet?
pub fn due(banns: &Banns, day: u64, weekday: u64, hour: f64) -> bool {
    !banns.wed.contains(&couple_key())
        && banns.posted.is_some_and(|p| day >= p + BANNS_DAYS)
        && weekday == u64::from(engine_npc::trades::REST_DAY)
        && (WED_H..UNTIL_H).contains(&hour)
}

/// The story's couple wed now ([`the_day`]; the tour): NPC AI's `wed` for them, if both are in
/// the world.
pub fn wed_now(world: &mut World) -> bool {
    let t = now(world);
    world.get_resource_or_insert_with(Guard::default).asked = Some(t);
    let (Some(a), Some(b)) = (person(world, COUPLE[0]), person(world, COUPLE[1])) else {
        return false;
    };
    world.write_message(StoryEvent {
        kind: "wed".into(),
        actor: Some(a),
        target: Some(b),
        item: couple_key(),
        place: crate::chapel::CHAPEL.into(),
        amount: 0.0,
    });
    true
}

/// Keeps NPC AI's own pick quiet: the town holds a wedding only for a `wed` the game or the
/// story sends, and goes on with one under way (`FixedUpdate`, before NPC AI's days, so a
/// `wed` is let through before it is heard and nothing slips in between two weddings).
fn guard(
    mut heard: MessageReader<StoryEvent>,
    time: Res<Time>,
    mut g: ResMut<Guard>,
    weddings: Option<ResMut<Weddings>>,
) {
    let now = time.elapsed_secs_f64();
    for e in heard.read() {
        if e.kind == "wed" && e.actor.is_some() && e.target.is_some() {
            g.open_until = now + OPEN_S;
        }
    }
    let Some(mut w) = weddings else { return };
    let quiet = w.weddings().is_empty() && now >= g.open_until;
    if w.quiet != quiet {
        w.quiet = quiet;
    }
}

/// Follows the wedding under way: its part and since when (`Update`).
fn track(world: &mut World) {
    let t = now(world);
    let under = current(world);
    let mut f = world.get_resource_or_insert_with(Following::default);
    match under {
        Some(u) if f.ids != u.ids => {
            *f = Following {
                ids: u.ids,
                part: Some(u.part),
                since: t,
                handfuls: 0,
                toasted: false,
            };
        }
        Some(u) if f.part != Some(u.part) => {
            f.part = Some(u.part);
            f.since = t;
        }
        Some(_) => {}
        None if f.part.is_some() => f.part = None,
        None => {}
    }
}

/// The day comes: the story's couple wed (`Update`).
fn the_day(world: &mut World) {
    let Some((day, weekday, hour)) = world
        .get_resource::<GameClock>()
        .map(|c| (c.day(), c.weekday(7), c.hour()))
    else {
        return;
    };
    if !world
        .get_resource::<Banns>()
        .is_some_and(|b| due(b, day, weekday, hour))
    {
        return;
    }
    let t = now(world);
    if world
        .get_resource::<Guard>()
        .and_then(|g| g.asked)
        .is_some_and(|a| t - a < RETRY_S)
        || world
            .get_resource::<Weddings>()
            .is_none_or(|w| !w.weddings().is_empty())
    {
        return;
    }
    if wed_now(world) {
        tracing::info!("wedding: the banns read, {} to be wed", couple_key());
    }
}

/// The vows made: the story's couple wed (`Update`).
fn heard(mut events: MessageReader<StoryEvent>, mut banns: ResMut<Banns>) {
    let mut ours = COUPLE.to_vec();
    ours.sort_unstable();
    for e in events.read() {
        if e.kind != "wedded" {
            continue;
        }
        let mut ids: Vec<&str> = e.item.split_whitespace().collect();
        ids.sort_unstable();
        if ids == ours && !banns.wed.contains(&couple_key()) {
            banns.wed.push(couple_key());
            banns.told = false;
        }
    }
}

/// The banns go up on Halfbell's board until they are wed, and then the news (`Update`).
fn banns(world: &mut World) {
    if !world.contains_resource::<crate::notices::Notices>() {
        return;
    }
    let day = world.get_resource::<GameClock>().map_or(0, |c| c.day());
    let Some(b) = world.get_resource::<Banns>() else {
        return;
    };
    let wed = b.wed.contains(&couple_key());
    let (posted, told) = (b.posted, b.told);
    if wed && !told {
        pin(world, "news", WED_TITLE, WED_TEXT);
        world.resource_mut::<Banns>().told = true;
    } else if !wed && posted.is_none() && pin(world, "notice", BANNS_TITLE, BANNS_TEXT) {
        world.resource_mut::<Banns>().posted = Some(day);
    }
}

fn pin(world: &mut World, sort: &str, title: &str, text: &str) -> bool {
    let r = call_api(
        world,
        "game.notice",
        json!({"board": BOARD, "id": BANNS_ID, "sort": sort, "title": title, "text": text,
               "from": BANNS_FROM}),
    );
    if let Err(e) = &r {
        tracing::warn!("wedding: the banns: {e}");
    }
    r.is_ok()
}

fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::wells::at_it(world)
        || crate::stocks::at_it(world)
        || crate::street::at_it(world)
        || crate::dancing::at_it(world)
        || crate::chapel::at_it(world)
        || crate::firepit::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// Whether the hero is throwing grain or raising a cup.
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<AtWedding>()
}

fn hold_still(world: &mut World, h: Entity) {
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
}

fn let_go(world: &mut World, h: Entity) {
    let mut ent = world.entity_mut(h);
    ent.insert(PlayerControlled::default());
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = false;
        m.reset_motion();
    }
}

fn judged(world: &mut World, h: Entity) {
    let members: Vec<Entity> = world
        .get::<Party>(h)
        .map(|p| p.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    for m in members {
        engine_rpg::party::approve(world, h, m, DEED, None);
    }
}

/// The hero turns to `at` and starts the act.
fn begin(world: &mut World, h: Entity, act: Act, to: Entity, at: DVec3, place: &str) {
    let Some(me) = feet(world, h) else { return };
    hold_still(world, h);
    crate::flow::face(world, h, (at - me).with_y(0.0).as_vec3());
    let name = match act {
        Act::Grain => GRAIN_TRIGGER,
        Act::Toast => TOAST_TRIGGER,
    };
    world.write_message(AnimationTrigger {
        entity: h,
        name: name.into(),
    });
    world.insert_resource(AtWedding {
        act,
        to,
        t: 0.0,
        done: false,
        thanked: false,
        place: place.to_string(),
    });
    judged(world, h);
}

/// The hero throws a handful of grain over the nearer of the couple as they walk out between
/// the guests. False if busy, at it, the couple not walking out, too far, or two thrown.
pub fn throw_grain(world: &mut World, h: Entity) -> bool {
    if at_it(world) || busy(world, h) || handfuls(world) >= HANDFULS {
        return false;
    }
    let Some(u) = current(world).filter(|u| u.part == Part::Walking) else {
        return false;
    };
    let (Some((to, at)), Some(me)) = (nearer(world, h, u.couple), feet(world, h)) else {
        return false;
    };
    if flat(me, at) > THROW_NEAR_M {
        return false;
    }
    begin(world, h, Act::Grain, to, at, &u.way.place);
    world.resource_mut::<Following>().handfuls += 1;
    true
}

/// The hero drinks to the couple at their feast. False if busy, at it, no feast, too far, or
/// done.
pub fn toast(world: &mut World, h: Entity) -> bool {
    if at_it(world) || busy(world, h) || toasted(world) {
        return false;
    }
    let Some(u) = current(world).filter(|u| u.part == Part::Feast) else {
        return false;
    };
    let (Some(mid), Some(me)) = (middle(world, u.couple), feet(world, h)) else {
        return false;
    };
    if flat(me, mid) > TOAST_NEAR_M {
        return false;
    }
    let to = nearer(world, h, u.couple).map_or(u.couple[0], |n| n.0);
    begin(world, h, Act::Toast, to, mid, &u.way.place);
    world.resource_mut::<Following>().toasted = true;
    true
}

/// The hero's right fist (world), else about where it is.
fn right_fist(world: &World, h: Entity) -> Option<DVec3> {
    let g = world.get::<GlobalTransform>(h)?;
    let fallback = {
        let f = (g.rotation() * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        let right = f.cross(Vec3::Y);
        g.translation() + (Vec3::Y * 0.7 + right * 0.22 + f * 0.15).as_dvec3()
    };
    let fist = world.get::<SkeletonPose>(h).and_then(|pose| {
        let (p, r) = pose.bone_world(g, pose.index_of("hand_r")?)?;
        Some(p + (r * Vec3::new(0.0, -0.085, 0.0)).as_dvec3())
    });
    Some(fist.unwrap_or(fallback))
}

/// The handful leaves the hero's hand: NPC AI's own kind of toss (drawn with theirs) at the
/// head of `at`, and the shower heard.
fn release_grain(world: &mut World, h: Entity, at: Entity, place: &str) {
    let Some(from) = right_fist(world, h) else {
        return;
    };
    let Some(head) = world
        .get::<Transform>(at)
        .map(|t| t.translation + DVec3::Y * 1.7)
    else {
        return;
    };
    let t = now(world);
    if let Some(mut w) = world.get_resource_mut::<Weddings>() {
        w.throws.push(Toss {
            by: h,
            from,
            to: head,
            at: t,
        });
    }
    world.write_message(StoryEvent {
        kind: "shower".into(),
        actor: Some(h),
        target: Some(at),
        item: "grain".into(),
        place: place.to_string(),
        amount: 1.0,
    });
}

/// The one it was for says something back.
fn thanks(world: &mut World, who: Entity, h: Entity, act: Act) {
    let k = (now(world) * 10.0) as usize;
    let line = match act {
        Act::Grain => THANKS[k % THANKS.len()],
        Act::Toast => TOASTED[k % TOASTED.len()],
    };
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(who, name, line)
    });
}

/// The hero's act: the grain let go at the clip's release, the thanks, the keys given back at
/// its end (`Update`).
fn acting(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(mut a) = world.get_resource::<AtWedding>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<AtWedding>();
        return;
    };
    a.t += dt;
    let (release, end) = match a.act {
        Act::Grain => (clip::GRAIN_RELEASE, clip::GRAIN_SECS),
        Act::Toast => (clip::TOAST_SECS * 0.45, clip::TOAST_SECS),
    };
    if !a.done && a.t >= release {
        a.done = true;
        if a.act == Act::Grain {
            release_grain(world, h, a.to, &a.place);
        }
    }
    if a.done && !a.thanked && a.t >= release + THANKS_AFTER_S {
        a.thanked = true;
        thanks(world, a.to, h, a.act);
    }
    if a.t >= end {
        world.remove_resource::<AtWedding>();
        let_go(world, h);
        return;
    }
    world.insert_resource(a);
}

/// The use point over the couple: "Throw grain over the couple" while they walk out near the
/// hero, "Drink to …" at their feast (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let me = h.and_then(|h| feet(world, h));
    let free = h.is_some_and(|h| !at_it(world) && !busy(world, h));
    let mut pick = None;
    let mut point = None;
    let mut verb = GRAIN_PROMPT.to_string();
    if let Some(me) = me
        && free
        && let Some(u) = current(world)
        && let Some(mid) = middle(world, u.couple)
    {
        let near = flat(me, mid);
        if u.part == Part::Walking && handfuls(world) < HANDFULS && near < THROW_NEAR_M {
            pick = Some(Pick::Grain);
        } else if u.part == Part::Feast && !toasted(world) && near < TOAST_NEAR_M {
            pick = Some(Pick::Toast);
            verb = format!(
                "Drink to {} and {}",
                first_name(world, u.couple[0]),
                first_name(world, u.couple[1])
            );
        }
        if pick.is_some() {
            point = Some(mid + DVec3::Y * 1.2);
        }
    }
    let aim = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let aim = match (aim, pick) {
        (Some(a), _) => a,
        (None, Some(_)) => world
            .spawn((
                Name::new("at the wedding"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::default(),
                Interactable {
                    enabled: false,
                    ..Interactable::new(GRAIN_PROMPT).reach(REACH_M)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some(p) = point {
        let t = Transform::from_translation(p);
        world.entity_mut(aim).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut a) = world.get_mut::<Aim>(aim) {
        a.pick = pick;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(aim) {
        if i.enabled != pick.is_some() {
            i.enabled = pick.is_some();
        }
        if i.verb != verb {
            i.verb = verb;
        }
    }
}

/// The use key at the wedding (`Update`).
fn use_aim(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(a) = aims.get(u.target) else { continue };
        let Some(pick) = a.pick else { continue };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            match pick {
                Pick::Grain => {
                    throw_grain(world, actor);
                }
                Pick::Toast => {
                    toast(world, actor);
                }
            }
        });
    }
}

/// A handful's seed: who threw it and when.
fn seed_of(t: &Toss) -> (i64, u64) {
    (t.at.to_bits() as i64, t.by.to_bits())
}

/// Where grain `i` of handful `t` is at `now` (world), and whether it has come to rest: in the
/// hand until it leaves it (each a little after the first), out on the handful's arc in a
/// spray that opens as it flies, over the head it was thrown at, then down to the ground
/// (`ground` its height there) about the couple's feet.
fn grain_at(t: &Toss, i: usize, now: f64, ground: f64) -> (DVec3, bool) {
    let seed = seed_of(t);
    let u = |k: i64| f64::from(hash01(seed.0, i as i64, k, seed.1));
    let turn = std::f64::consts::TAU * u(1);
    let r = u(2).sqrt();
    let spread = DVec3::new(turn.cos() * r, 0.0, turn.sin() * r);
    let age = now - t.at - LAG_S * u(3);
    if age <= 0.0 {
        return (t.from + spread * 0.04, false);
    }
    let k = (age / FLIGHT_S).min(1.0);
    let lift = DVec3::Y * (u(4) - 0.5) * 0.15 * k;
    let p = t.position(t.at + k * FLIGHT_S) + spread * SPREAD_M * k + lift;
    if age <= FLIGHT_S {
        return (p, false);
    }
    let bounce = std::f64::consts::TAU * u(5);
    let off = DVec3::new(bounce.cos(), 0.0, bounce.sin()) * BOUNCE_M * u(9);
    let end = DVec3::new(p.x + off.x, ground + 0.004, p.z + off.z);
    let f = ((age - FLIGHT_S) / FALL_S).min(1.0);
    if f >= 1.0 {
        return (end, true);
    }
    (p.lerp(end, f * f), false)
}

/// One grain drawn: where, turned and sized and shaded a little its own way.
fn grain_row(anchor: DVec3, at: DVec3, seed: (i64, u64), i: usize) -> InstanceRow {
    let u = |k: i64| hash01(seed.0, i as i64, k, seed.1);
    let shade = 0.85 + 0.3 * u(8);
    InstanceRow {
        position: (at - anchor).as_vec3(),
        yaw: std::f32::consts::TAU * u(6),
        scale: 0.8 + 0.4 * u(7),
        tint: [shade, shade, shade * 0.95],
    }
}

/// A set of grains, spawned at `at` the first time, its rows replaced after; gone when empty.
fn spray(
    world: &mut World,
    e: Option<Entity>,
    name: &'static str,
    at: DVec3,
    rows: Vec<InstanceRow>,
) -> Option<Entity> {
    let live = e.filter(|e| world.get_entity(*e).is_ok());
    if rows.is_empty() {
        if let Some(e) = live {
            world.despawn(e);
        }
        return None;
    }
    if let Some(e) = live {
        world.entity_mut(e).insert(MeshInstances::new(rows));
        return Some(e);
    }
    let t = Transform::from_translation(at);
    let wheat = StandardMaterial::hex(WHEAT).with_roughness(0.65);
    let id = world
        .spawn((
            Name::new(name),
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(Shape::Cuboid { size: GRAIN_SIZE }, wheat).without_shadows(),
            MeshInstances::new(rows),
        ))
        .id();
    Some(id)
}

/// The grain: each new handful (NPC AI's or the hero's) drawn flying, then left lying where it
/// fell; swept up when the day turns (`Update`).
fn grain(world: &mut World) {
    let t = now(world);
    let day = world.get_resource::<GameClock>().map_or(0, |c| c.day());
    let throws: Vec<Toss> = world
        .get_resource::<Weddings>()
        .map(|w| w.throws.clone())
        .unwrap_or_default();
    let Some(mut g) = world.remove_resource::<Grain>() else {
        return;
    };
    if g.day != day {
        g.day = day;
        if !g.strewn.is_empty() {
            g.strewn.clear();
            g.dirty = true;
        }
    }
    for toss in throws {
        let key = toss.at.to_bits();
        if g.seen.iter().any(|s| s.0 == toss.by && s.1 == key) {
            continue;
        }
        g.seen.push((toss.by, key, t));
        let ground = floor(world, toss.to, toss.to.y - 1.7);
        if g.anchor.is_none() {
            g.anchor = Some(toss.to.with_y(ground));
        }
        g.flying.push((toss, ground));
    }
    g.seen.retain(|s| t - s.2 < SEEN_S);
    let Some(anchor) = g.anchor else {
        world.insert_resource(g);
        return;
    };
    let mut air = Vec::new();
    let mut fell = Vec::new();
    g.flying.retain(|(toss, ground)| {
        let seed = seed_of(toss);
        let grains: Vec<(DVec3, bool)> =
            (0..GRAINS).map(|i| grain_at(toss, i, t, *ground)).collect();
        if grains.iter().all(|g| g.1) {
            fell.extend(grains.iter().enumerate().map(|(i, g)| (g.0, seed, i)));
            false
        } else {
            air.extend(
                grains
                    .iter()
                    .enumerate()
                    .map(|(i, g)| grain_row(anchor, g.0, seed, i)),
            );
            true
        }
    });
    g.aloft = air.len();
    if !fell.is_empty() {
        g.strewn.extend(fell);
        let over = g.strewn.len().saturating_sub(STREWN_MOST);
        g.strewn.drain(..over);
        g.dirty = true;
    }
    g.air = spray(world, g.air, "grain in the air", anchor, air);
    if g.dirty {
        g.dirty = false;
        let rows = g
            .strewn
            .iter()
            .map(|(p, seed, i)| grain_row(anchor, *p, *seed, *i))
            .collect();
        g.ground = spray(world, g.ground, "grain on the ground", anchor, rows);
    }
    if g.flying.is_empty() && g.strewn.is_empty() {
        g.anchor = None;
    }
    world.insert_resource(g);
}

/// The wedding, the banns, the grain, the bell and the hero, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let town = world
        .get_resource::<Weddings>()
        .map(|w| (w.quiet, w.weddings().len(), w.throws.len()));
    let guests = world
        .get_resource::<Weddings>()
        .and_then(|w| w.weddings().first().map(|w| w.guests()));
    let under = current(world).map(|u| {
        let names = format!(
            "{} and {}",
            name_of(world, u.couple[0]),
            name_of(world, u.couple[1])
        );
        let mid = middle(world, u.couple);
        let from_door = mid.map(|m| flat(m, u.way.from));
        format!(
            "{names}: {:?}, {guests:?} guests, way {:.1} m, the couple {from_door:.1?} m out",
            u.part,
            way_len(&u.way)
        )
    });
    let at = part(world);
    let f = world
        .get_resource::<Following>()
        .map(|f| (f.handfuls, f.toasted));
    let g = world
        .get_resource::<Grain>()
        .map(|g| (g.aloft, g.strewn.len()));
    let b = world.get_resource::<Banns>().cloned();
    let swing = crate::chapel::bell_swing(world);
    let act = world.get_resource::<AtWedding>().map(|a| (a.act, a.t));
    format!(
        "town (quiet, weddings, handfuls) {town:?}; {under:?}; part {at:?}; hero (handfuls, \
         toasted) {f:?}, acting {act:?}; grain (aloft, lying) {g:?}; banns {b:?}; bell \
         {swing:.2}"
    )
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Banns>()
        .init_resource::<Guard>()
        .init_resource::<Following>()
        .init_resource::<Grain>()
        .save_resource::<Banns>()
        .add_systems(FixedUpdate, guard.before(engine_npc::NpcSet::Prepare))
        .add_systems(
            Update,
            (
                track, the_day, heard, banns, prompts, use_aim, acting, grain,
            )
                .chain(),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::{MessageCursor, Messages};
    use engine::core::time::TimeSource;
    use engine_rpg::RpgRecords;

    use crate::stage::Site;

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
        app.add_message::<AnimationTrigger>()
            .add_message::<SpokenLine>()
            .add_message::<StoryEvent>();
        app.init_resource::<Weddings>();
        register(&mut app);
        app
    }

    fn run(app: &mut App, secs: f64) {
        for _ in 0..(secs * 20.0).round() as usize {
            app.update();
        }
    }

    fn quiet(app: &App) -> bool {
        app.world.resource::<Weddings>().quiet
    }

    /// The town weds nobody of its own choosing: NPC AI's own pick is kept quiet, opened for a
    /// `wed` the story sends for as long as it takes to begin, and quiet again if it never
    /// does.
    #[test]
    fn the_town_weds_only_whom_the_story_names() {
        let mut app = app();
        run(&mut app, 0.2);
        assert!(quiet(&app), "the town's own pick kept quiet");
        let a = app.world.spawn(Name::new("Corwen")).id();
        let b = app.world.spawn(Name::new("Lark Marsh")).id();
        app.world.write_message(StoryEvent {
            kind: "wed".into(),
            actor: Some(a),
            target: Some(b),
            ..Default::default()
        });
        run(&mut app, 0.2);
        assert!(!quiet(&app), "open for the story's wedding");
        // Nobody began it (no NPC AI here): quiet again.
        run(&mut app, OPEN_S + 0.5);
        assert!(quiet(&app));
    }

    /// The story's couple are wed on the first rest day two days after the banns go up, after
    /// dinner, and once.
    #[test]
    fn the_wedding_day_follows_the_banns() {
        let rest = u64::from(engine_npc::trades::REST_DAY);
        let mut b = Banns::default();
        assert!(!due(&b, 13, rest, 13.5), "no banns, no wedding");
        b.posted = Some(10);
        assert!(!due(&b, 11, rest, 13.5), "the banns up a day only");
        assert!(due(&b, 13, rest, 13.5));
        assert!(due(&b, 13, rest, WED_H));
        assert!(!due(&b, 13, (rest + 1) % 7, 13.5), "only on the rest day");
        assert!(!due(&b, 13, rest, 12.0), "after dinner");
        assert!(!due(&b, 13, rest, UNTIL_H + 0.1), "not too late");
        b.wed.push(couple_key());
        assert!(!due(&b, 20, rest, 13.5), "once");
    }

    /// A handful leaves the hand together, opens into a spray as it flies up over the head it
    /// was thrown at, and comes down to lie on the ground about the couple's feet.
    #[test]
    fn grain_flies_in_a_spray_and_lies_where_it_fell() {
        let t = Toss {
            by: Entity::PLACEHOLDER,
            from: DVec3::new(0.0, 1.5, 0.0),
            to: DVec3::new(0.0, 1.7, 2.6),
            at: 10.0,
        };
        let ground = 0.05;
        for i in 0..GRAINS {
            let (p, down) = grain_at(&t, i, 10.0, ground);
            assert!(!down && p.distance(t.from) < 0.1, "in the hand: {p}");
        }
        let mid: Vec<DVec3> = (0..GRAINS)
            .map(|i| grain_at(&t, i, 10.0 + LAG_S + FLIGHT_S * 0.5, ground).0)
            .collect();
        let c = mid.iter().copied().sum::<DVec3>() / GRAINS as f64;
        assert!(c.y > 2.0, "thrown up: {c}");
        let wide = mid.iter().map(|p| flat(*p, c)).fold(0.0, f64::max);
        assert!(wide > 0.1 && wide < 1.0, "a spray: {wide}");
        let rest = 10.0 + LAG_S + FLIGHT_S + FALL_S + 0.01;
        for i in 0..GRAINS {
            let (p, down) = grain_at(&t, i, rest, ground);
            assert!(down, "grain {i} down");
            assert!((p.y - ground).abs() < 0.01, "on the ground: {p}");
            assert!(
                flat(p, t.to) <= SPREAD_M + BOUNCE_M + 1e-6,
                "about them: {p}"
            );
        }
    }

    /// The hero's handful goes up with NPC AI's own: the shower heard, the grain drawn in the
    /// air, then left lying on the ground.
    #[test]
    fn the_heros_grain_is_drawn_flying_and_left_lying() {
        let mut app = app();
        let site = Site::default();
        let groom = app
            .world
            .spawn((
                Name::new("Corwen"),
                Transform::from_translation(site.at(DVec3::new(0.0, 0.0, 2.0))),
            ))
            .id();
        let t = Transform::from_translation(site.at(DVec3::ZERO) + DVec3::Y * 0.95);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                t,
                GlobalTransform::from(t),
            ))
            .id();
        let mut cursor = MessageCursor::<StoryEvent>::default();
        release_grain(&mut app.world, h, groom, "the green");
        assert_eq!(app.world.resource::<Weddings>().throws.len(), 1);
        app.update();
        let heard: Vec<StoryEvent> = cursor
            .read(app.world.resource::<Messages<StoryEvent>>())
            .cloned()
            .collect();
        assert!(
            heard
                .iter()
                .any(|e| e.kind == "shower" && e.actor == Some(h) && e.target == Some(groom)),
            "{heard:?}"
        );
        let g = app.world.resource::<Grain>();
        assert_eq!((g.aloft, g.strewn.len()), (GRAINS, 0));
        let air = g.air.expect("grain in the air");
        assert_eq!(
            app.world.get::<MeshInstances>(air).map(|m| m.rows.len()),
            Some(GRAINS)
        );
        run(&mut app, LAG_S + FLIGHT_S + FALL_S + 0.2);
        let g = app.world.resource::<Grain>();
        assert_eq!((g.aloft, g.strewn.len()), (0, GRAINS));
        assert!(g.air.is_none(), "none left in the air");
        let lying = g.ground.expect("grain on the ground");
        assert_eq!(
            app.world.get::<MeshInstances>(lying).map(|m| m.rows.len()),
            Some(GRAINS)
        );
    }

    /// The chapel's bell swings high for the length of the wedding's peal and comes to rest; for
    /// a knell it is struck, left to die away and struck again a toll later, until the dead are
    /// buried.
    #[test]
    fn the_bell_peals_for_a_wedding_and_tolls_for_the_dead() {
        let mut app = app();
        app.world.insert_resource(Site::default());
        app.init_resource::<engine_npc::service::Service>();
        crate::chapel::register(&mut app);
        crate::chapel::build(&mut app.world);
        app.update();
        let swing = |app: &mut App, secs: f64| {
            let mut most = 0.0_f32;
            for _ in 0..(secs * 20.0).round() as usize {
                app.update();
                most = most.max(crate::chapel::bell_swing(&mut app.world));
            }
            most
        };
        assert!(swing(&mut app, 1.0) < 1e-6, "at rest");
        app.world.write_message(StoryEvent {
            kind: "wedded".into(),
            ..Default::default()
        });
        let up = swing(&mut app, 3.0);
        assert!(up > 1.0, "swung up high: {up}");
        run(&mut app, f64::from(engine_audio::wedding::PEAL_S) - 6.0);
        let late = swing(&mut app, 2.0);
        assert!(late > 1.0, "still pealing: {late}");
        run(&mut app, 18.0);
        assert!(
            crate::chapel::bell_swing(&mut app.world) < 1e-6,
            "at rest after"
        );
        app.world.write_message(StoryEvent {
            kind: "knell".into(),
            ..Default::default()
        });
        let struck = swing(&mut app, 1.5);
        assert!(struck > 0.4, "struck: {struck}");
        run(&mut app, 4.5);
        let between = swing(&mut app, 1.5);
        assert!(between < 0.15, "dying away: {between}");
        let again = swing(&mut app, 2.0);
        assert!(again > 0.4, "struck again: {again}");
        app.world.write_message(StoryEvent {
            kind: "buried".into(),
            ..Default::default()
        });
        run(&mut app, 16.0);
        assert!(
            crate::chapel::bell_swing(&mut app.world) < 1e-6,
            "the knell over"
        );
    }
}
