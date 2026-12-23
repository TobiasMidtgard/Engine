//! Marched in (the wiki's Crime: "Bounties"; Thievery: the bounty hunter; Travel: the
//! notices' bounties), after bound.rs: one tied and awake is hauled to their feet and walked
//! in by the arm instead of carried.
//!
//! * **Hauled up.** E by the right shoulder of one lying tied and awake on their face: "Haul
//!   Old Sorrel up". The hero stands at [`clip::HAULER_AT`] turned [`clip::HAUL_TURN`], takes
//!   the collar and the cord at the wrists and hauls them onto their knees and up (the
//!   animation's `haul_up` and `hauled_up`, [`clip::HAUL_SECS`]), turns them by the rope to
//!   face the way the hero faces and takes their right arm above the elbow.
//! * **Marched.** They walk ahead and a little to the left ([`clip::ESCORT_AT`]) with their
//!   wrists tied behind them (the animation's `hands_bound`), at the hero's pace held to a
//!   walk ([`clip::ESCORT_SPEED`]): no running, jumping, crouching or fighting. They complain
//!   on the way ([`TALK_S`]), and an outlaw with chits in their purse offers it to be let go
//!   ([`BRIBE_AFTER_S`]): "Take Old Sorrel's purse and let her go". Folk who see an outlaw
//!   marched say so ([`STARE_M`]); anyone who sees the hero march an honest soul cries out
//!   (bound.rs: a crime, them its witness).
//! * **Handed in.** By one of the watch: "Hand Old Sorrel over to the watch" (bound.rs). Paid,
//!   and the watch walks round behind them, takes their arm (or hauls them up, off their face)
//!   and marches them to Halfbell's lockup, letting go at the door ([`RELEASE_M`]); blame.rs
//!   locks them in.
//! * **Let go.** "Let go of Old Sorrel": they stand where they are, tied. An honest soul pleads
//!   to be untied (and anyone honest who sees them does it, bound.rs); an outlaw bolts after
//!   [`BOLT_S`], wrists still tied behind, running at [`LOOSE_PACE`] of their stride
//!   ([`Loose`]): catch them up ("Grab Old Sorrel") or knock them down, and they are still
//!   tied when they come to. Loose [`LOOSE_S`], they work the cord off.
//! * **Cut free.** By one standing tied and held by nobody, with a blade on you: "Cut Old
//!   Sorrel free". The hero steps in behind them ([`clip::CUTTER_AT`]), takes the cord at the
//!   wrists and saws through it with a knife (the animation's `cut_rope` over the hero and
//!   `cut_free` on them, [`clip::FREE_SECS`]). A purse taken to let them go is paid the same
//!   way.
//!
//! Story events `hauled_up` (actor the captor, target them), `bolted` (actor them, target the
//! hero) and `took_bribe` (actor the hero, target them, amount the chits). As Red Dead
//! Redemption 2's bounties brought in alive, walked in rather than carried.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::{Interact, Interactable};
use engine::world::{MindEffect, MindKind, MoveIntent, SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_anim::tie::WRISTS_BOUND;
use engine_movement::MovementSet;
use engine_movement::profile::MovementProfile;
use engine_npc::{NpcBrain, NpcMotor, NpcOrder};
use engine_rpg::Belongings;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;

/// From where the hero would stand to haul one up, or from one standing tied, m.
pub const UP_REACH_M: f64 = 1.8;
/// One loose within this of the hero can be grabbed, m.
pub const GRAB_M: f64 = 1.4;
/// The hero's top speed marching one, × [`clip::ESCORT_SPEED`] (their size).
pub const TOP_SPEED: f32 = 1.1;
/// An outlaw let go stands this long, then bolts, s.
pub const BOLT_S: f32 = 1.6;
/// Running with their wrists tied: this share of their stride, this long before the cord
/// comes off, s.
pub const LOOSE_PACE: f32 = 0.6;
pub const LOOSE_S: f32 = 90.0;
/// How long a bolter keeps running from the hero, s.
const FEAR_S: f32 = 30.0;
/// The marched complain every so often, s (the first sooner).
pub const TALK_S: f32 = 8.0;
const FIRST_TALK_S: f32 = 3.0;
/// An outlaw marched this long offers their purse; the offer stands so long, s.
pub const BRIBE_AFTER_S: f32 = 9.0;
pub const BRIBE_S: f32 = 25.0;
/// The fewest chits worth offering.
const BRIBE_MIN: u64 = 5;
/// Folk this near who see one marched say something, at most one of them so often, m and s.
pub const STARE_M: f64 = 12.0;
const REMARK_GAP_S: f32 = 2.5;
/// The watch takes hold within this of their spot (or this near, their errand done), or after
/// so long walking to it anyway.
const COME_M: f64 = 0.5;
const COME_CLOSE_M: f64 = 1.3;
const COME_GIVE_UP_S: f32 = 30.0;
/// The watch lets go this near the lockup and the captive walks in; walking longer than
/// this, they are put in.
pub const RELEASE_M: f64 = 2.4;
const MARCH_GIVE_UP_S: f32 = 180.0;
/// How often the slow checks run, s.
const EVERY_S: f32 = 0.5;
/// The hero within this of one standing tied (m) can cut them free.
pub const CUT_M: f64 = 1.8;

/// How far along being marched someone is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The captor (one of the watch) walking round to where they take hold.
    Coming,
    /// Being hauled up off their face.
    Hauling,
    /// On their feet, walked by the arm.
    Walking,
}

/// Someone tied, held by the arm (or about to be): by whom, how far along, and what they
/// have said.
#[derive(Component, Debug, Clone, Copy)]
pub struct Marched {
    pub by: Entity,
    pub phase: Phase,
    /// Seconds in this phase.
    pub t: f32,
    /// Seconds walked.
    pub walked: f32,
    /// Where they were stood up (hauling): root and facing.
    at: DVec3,
    face: Vec3,
    /// The captor's feet last frame, and their pace (smoothed), m/s.
    last: Option<DVec3>,
    speed: f32,
    talk: f32,
    lines: u32,
    /// The chits offered to be let go, and how long ago.
    pub offered: Option<(u64, f32)>,
    /// Marched by the watch to the lockup.
    pub to_cell: bool,
    /// Someone cried out at the hero marching them (an honest soul).
    cried: bool,
}

impl Marched {
    fn new(by: Entity, phase: Phase, to_cell: bool) -> Self {
        Self {
            by,
            phase,
            t: 0.0,
            walked: 0.0,
            at: DVec3::ZERO,
            face: Vec3::NEG_Z,
            last: None,
            speed: 0.0,
            talk: FIRST_TALK_S,
            lines: 0,
            offered: None,
            to_cell,
            cried: false,
        }
    }
}

/// The one the hero is marching, and the hero's stride as it was.
#[derive(Resource, Debug, Clone, Copy)]
pub struct HeroEscort {
    pub captive: Entity,
    profile: Option<MovementProfile>,
}

/// The hero behind one standing tied, cutting the cord (the animation's `cut_rope` over the
/// hero and `cut_free` on them).
#[derive(Resource, Debug, Clone, Copy)]
pub struct HeroCut {
    pub captive: Entity,
    pub t: f32,
    /// Paid to let them go (their purse taken).
    bribed: bool,
}

/// One let go standing tied, how long since.
#[derive(Component, Debug, Clone, Copy)]
pub struct LetGo {
    pub t: f32,
    pleas: u32,
}

/// One running with their wrists tied: how long, and their stride as it was.
#[derive(Component, Debug, Clone, Copy)]
pub struct Loose {
    pub t: f32,
    motor: Option<NpcMotor>,
}

/// What a prompt offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Act {
    /// Haul up, take by the arm, grab.
    #[default]
    Up,
    LetGo,
    Bribe,
    /// Cut the cord of one standing tied.
    Cut,
}

#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct EscortPrompt {
    act: Act,
    captive: Option<Entity>,
}

/// Whom the hero is marching (or hauling up).
pub fn escorting(world: &World) -> Option<Entity> {
    world.get_resource::<HeroEscort>().map(|e| e.captive)
}

/// Whose cord the hero is cutting.
pub fn cutting(world: &World) -> Option<Entity> {
    world.get_resource::<HeroCut>().map(|c| c.captive)
}

/// Whom the hero has by the arm, walking.
pub fn marching(world: &World) -> Option<Entity> {
    let c = escorting(world)?;
    (world.get::<Marched>(c)?.phase == Phase::Walking).then_some(c)
}

/// Whether `e` is held by the arm (or about to be), by anyone.
pub fn marched(world: &World, e: Entity) -> bool {
    world.get::<Marched>(e).is_some()
}

/// Whether `e` is running with their wrists tied.
pub fn loose(world: &World, e: Entity) -> bool {
    world.get::<Loose>(e).is_some()
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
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

fn is_hero(world: &World, e: Entity) -> bool {
    world.get::<crate::Hero>(e).is_some()
}

/// Where `e` stands (the hero's body is held at its middle, everyone else's at the feet).
fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let t = world.get::<Transform>(e)?;
    Some(if is_hero(world, e) {
        t.translation - DVec3::Y * 0.95
    } else {
        t.translation
    })
}

/// Which way `e` faces, flat.
fn facing(world: &World, e: Entity) -> Vec3 {
    if is_hero(world, e) {
        return crate::flow::facing(world, e);
    }
    world.get::<Transform>(e).map_or(Vec3::NEG_Z, |t| {
        (t.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z)
    })
}

/// A point in a frame (+X right, −Z ahead).
fn in_frame(root: DVec3, f: Vec3, local: Vec3) -> DVec3 {
    let right = f.cross(Vec3::Y);
    root + (right * local.x + Vec3::Y * local.y - f * local.z).as_dvec3()
}

/// The ground under `at`, near `near`'s height.
fn floor(world: &World, at: DVec3, near: f64) -> f64 {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(at.x, near + 1.0, at.z)))
        .filter(|y| (y - near).abs() < 0.6)
        .unwrap_or(near)
}

/// Stands `e` at `feet`, facing `face` (the hero by its mover, anyone else by their root).
fn put(world: &mut World, e: Entity, at: DVec3, face: Vec3) {
    if is_hero(world, e) {
        crate::flow::place_hero(world, e, at, face);
        return;
    }
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation = at;
        if let Some(q) = crate::alarm::facing_turn(face) {
            t.rotation = q;
        }
    }
}

/// Holds one tied where they are put.
fn hold(world: &mut World, e: Entity, at: DVec3, face: Vec3) {
    put(world, e, at, face);
    if let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(NpcOrder::Hold { at });
    }
}

/// What would stop the hero taking hold of one now.
fn busy(world: &World) -> bool {
    escorting(world).is_some()
        || cutting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::bound::tying(world).is_some()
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

/// Whether `e` lies tied, awake and on their face, free to be hauled up.
pub fn haulable(world: &World, e: Entity) -> bool {
    crate::bound::lies_on_face(world, e)
        && crate::bodies::body(world, e).is_none()
        && !marched(world, e)
        && !crate::bodies::hidden(world, e)
        && crate::bodies::carrying(world) != Some(e)
        && crate::drag::dragging(world) != Some(e)
}

/// Whether `e` stands tied and nobody has hold of them.
pub fn standing_free(world: &World, e: Entity) -> bool {
    crate::bound::standing(world, e) && !marched(world, e)
}

/// The flat frame of one lying (their head along −Z), scaled by `k`: where the captor stands
/// to haul them up, and the way they face.
fn haul_spot(root: DVec3, f: Vec3, k: f32) -> (DVec3, Vec3) {
    let at = in_frame(root, f, clip::HAULER_AT * k);
    let face = Quat::from_rotation_y(clip::HAUL_TURN.to_radians()) * f;
    (at, face)
}

/// Where the captor stands to take the arm of one standing at `root` facing `f`.
fn arm_spot(root: DVec3, f: Vec3, k: f32) -> DVec3 {
    let right = f.cross(Vec3::Y);
    let off = (right * clip::ESCORT_AT.x - f * clip::ESCORT_AT.z) * k;
    root - off.as_dvec3()
}

/// Whom the hero could take hold of now: one lying tied awake on their face (their haul spot
/// in reach), one standing tied, or one loose and near.
pub fn reachable(world: &mut World, h: Entity) -> Option<Entity> {
    if busy(world) {
        return None;
    }
    let me = feet(world, h)?;
    let k = crate::takedown::scale(world, h);
    let all: Vec<(Entity, DVec3, Vec3)> = world
        .query_filtered::<(Entity, &Transform), Or<(With<crate::bound::Bound>, With<Loose>)>>()
        .iter(world)
        .map(|(e, t)| {
            let f = (t.rotation * Vec3::NEG_Z)
                .with_y(0.0)
                .normalize_or(Vec3::NEG_Z);
            (e, t.translation, f)
        })
        .collect();
    all.into_iter()
        .filter_map(|(e, root, f)| {
            let spot = if haulable(world, e) {
                haul_spot(root, f, k).0
            } else if standing_free(world, e) {
                arm_spot(root, f, k)
            } else if loose(world, e) && crate::bodies::body(world, e).is_none() {
                let d = (root - me).with_y(0.0).length();
                return (d <= GRAB_M).then_some((d, e));
            } else {
                return None;
            };
            let d = (spot - me).with_y(0.0).length();
            (d <= UP_REACH_M && (spot.y - me.y).abs() < 1.2).then_some((d, e))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

/// The hero's stride held to a walk while marching one.
fn slow_hero(world: &mut World, h: Entity, captive: Entity) {
    let profile = world.get::<MovementProfile>(h).copied();
    let k = crate::takedown::scale(world, h);
    if let Some(mut p) = world.get_mut::<MovementProfile>(h) {
        let top = clip::ESCORT_SPEED * k * TOP_SPEED;
        let mut slow = *p;
        slow.run_speed = slow.run_speed.min(top);
        slow.sprint_speed = slow.sprint_speed.min(top);
        slow.crouch_speed = slow.crouch_speed.min(top);
        slow.jump_height = 0.0;
        slow.air_jumps = 0;
        *p = slow;
    }
    world.insert_resource(HeroEscort { captive, profile });
}

/// `captor` hauls `captive` up off their face: both clips on one frame, the captive's root
/// moved and turned with them. False if they can't be.
pub fn haul_up(world: &mut World, captor: Entity, captive: Entity) -> bool {
    if !crate::bound::lies_on_face(world, captive) || crate::bodies::body(world, captive).is_some()
    {
        return false;
    }
    if is_hero(world, captor) && busy(world) {
        return false;
    }
    let Some(t) = world.get::<Transform>(captive).copied() else {
        return false;
    };
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let k = crate::takedown::scale(world, captor);
    let (spot, face) = haul_spot(t.translation, f, k);
    let at = DVec3::new(spot.x, floor(world, spot, t.translation.y), spot.z);
    put(world, captor, at, face);
    trigger(world, captor, clip::HAUL_UP);
    trigger(world, captive, clip::HAULED_UP);
    param(world, captor, clip::ESCORTING, 1.0);
    // The captive's clip is made from its root moved and turned with the trigger.
    let to = in_frame(t.translation, f, clip::HAULED_TO * k);
    let turned = Quat::from_rotation_y(clip::HAULED_TURN.to_radians()) * f;
    hold(world, captive, to, turned);
    crate::bound::stand(world, captive);
    if is_hero(world, captor) {
        slow_hero(world, captor, captive);
    }
    let was = world.get::<Marched>(captive).copied();
    let mut m = Marched::new(captor, Phase::Hauling, was.is_some_and(|m| m.to_cell));
    m.at = to;
    m.face = turned;
    world.entity_mut(captive).insert(m);
    world.write_message(StoryEvent {
        kind: "hauled_up".into(),
        actor: Some(captor),
        target: Some(captive),
        ..Default::default()
    });
    true
}

/// `captor` takes the arm of `captive`, standing tied (or loose and caught): the hero by
/// pulling them in before it, one of the watch from where they stand behind them.
pub fn take_arm(world: &mut World, captor: Entity, captive: Entity) -> bool {
    if is_hero(world, captor) && busy(world) {
        return false;
    }
    if loose(world, captive) {
        if crate::bodies::body(world, captive).is_some() {
            return false;
        }
        caught(world, captive);
        say(
            world,
            captive,
            Some(captor),
            "shout",
            "Get your hands off me!",
        );
    }
    if !crate::bound::standing(world, captive) {
        return false;
    }
    let (Some(me), Some(them)) = (feet(world, captor), feet(world, captive)) else {
        return false;
    };
    let k = crate::takedown::scale(world, captor);
    let was = world.get::<Marched>(captive).copied();
    if is_hero(world, captor) {
        // Pulled in by the arm before the hero, facing on.
        let f = (them - me)
            .as_vec3()
            .with_y(0.0)
            .normalize_or(facing(world, captor));
        crate::flow::face(world, captor, f);
        let at = in_frame(me, f, clip::ESCORT_AT * k);
        let at = DVec3::new(at.x, floor(world, at, me.y), at.z);
        hold(world, captive, at, f);
        slow_hero(world, captor, captive);
    } else {
        let f = facing(world, captive);
        put(world, captor, arm_spot(them, f, k), f);
    }
    world.entity_mut(captive).remove::<LetGo>();
    param(world, captor, clip::ESCORTING, 1.0);
    let mut m = Marched::new(captor, Phase::Walking, was.is_some_and(|m| m.to_cell));
    m.talk = FIRST_TALK_S;
    world.entity_mut(captive).insert(m);
    true
}

/// The captor lets go where they stand: the hold off, the hero's stride given back. They
/// stand tied (`left` if let go for good: an outlaw bolts).
pub fn let_go(world: &mut World, captive: Entity, left: bool) {
    let Some(m) = world.get::<Marched>(captive).copied() else {
        return;
    };
    world.entity_mut(captive).remove::<Marched>();
    param(world, m.by, clip::ESCORTING, 0.0);
    param(world, captive, "speed", 0.0);
    if let Some(e) = world.get_resource::<HeroEscort>().copied()
        && e.captive == captive
    {
        world.remove_resource::<HeroEscort>();
        if let Some(p) = e.profile
            && world.get_entity(m.by).is_ok()
        {
            world.entity_mut(m.by).insert(p);
        }
    }
    if left && crate::bound::bound(world, captive) {
        world.entity_mut(captive).insert(LetGo { t: 0.0, pleas: 0 });
    }
}

/// One tied is cut free or taken off: whoever had their arm lets go (bound.rs).
pub(crate) fn released(world: &mut World, e: Entity) {
    let_go(world, e, false);
    world.entity_mut(e).remove::<LetGo>();
}

/// One of the watch takes `captive` in on foot (bound.rs, handed over): walks round to take
/// their arm, or to haul them up off their face (rolled onto it first if they lie on their
/// side), and marches them to the lockup. False if they aren't tied.
pub(crate) fn march_in(world: &mut World, watch: Entity, captive: Entity) -> bool {
    if !crate::bound::bound(world, captive) {
        return false;
    }
    if !crate::bound::standing(world, captive) && !crate::bound::lies_on_face(world, captive) {
        trigger(world, captive, clip::TIED_FACE_DOWN);
        crate::bound::lay_face_down(world, captive);
    }
    world.entity_mut(captive).remove::<LetGo>();
    world
        .entity_mut(captive)
        .insert(Marched::new(watch, Phase::Coming, true));
    crate::blame::open_taking(world, watch, captive);
    true
}

/// Put in the lockup now (the tour): the watch lets go at once and in they go.
pub(crate) fn deliver_now(world: &mut World, captive: Entity) {
    let Some(m) = world.get::<Marched>(captive).copied() else {
        return;
    };
    let_go(world, captive, false);
    crate::bound::into_custody(world, m.by, captive);
}

/// Caught again running: tied as they were, their stride given back.
fn caught(world: &mut World, e: Entity) {
    let Some(l) = world.get::<Loose>(e).copied() else {
        return;
    };
    let mut ent = world.entity_mut(e);
    ent.remove::<Loose>();
    if let Some(m) = l.motor {
        ent.insert(m);
    }
    crate::bound::tie(world, None, e);
    if crate::bodies::body(world, e).is_none() {
        crate::bound::came_to(world, e);
        crate::bound::stand(world, e);
    }
}

/// An outlaw let go runs for it, wrists tied.
fn bolt(world: &mut World, e: Entity) {
    let h = hero(world);
    crate::bound::slip(world, e);
    let motor = world.get::<NpcMotor>(e).copied();
    if let Some(mut m) = world.get_mut::<NpcMotor>(e) {
        m.run_speed *= LOOSE_PACE;
        m.sprint_speed *= LOOSE_PACE;
    }
    world.entity_mut(e).insert(Loose { t: 0.0, motor });
    world.write_message(MindEffect {
        target: e,
        kind: MindKind::Fear,
        secs: FEAR_S,
        source: h,
    });
    say(world, e, h, "shout", "Not today!");
    world.write_message(StoryEvent {
        kind: "bolted".into(),
        actor: Some(e),
        target: h,
        ..Default::default()
    });
    let name = name_of(world, e);
    let them = crate::bound::them(world, e);
    let their = match them {
        "her" => "Her",
        "him" => "His",
        _ => "Their",
    };
    note(
        world,
        ToastKind::Bad,
        "rope",
        &format!("{name} bolted"),
        &format!("{their} wrists are still tied: run {them} down."),
    );
}

/// What one marched says on the way.
fn march_line(outlaw: bool, by_watch: bool, n: u32) -> &'static str {
    let i = n as usize;
    match (outlaw, by_watch) {
        (true, false) => [
            "Ease off! You'll have my arm out.",
            "My lads will hear of this. Every one of them.",
            "You think the watch will thank you? They'll laugh.",
        ][i % 3],
        (true, true) => [
            "I want the reeve. I know my rights.",
            "Mind the rope, you great lump.",
            "I'll be out by harvest.",
        ][i % 3],
        (false, false) => [
            "Please! I've done nothing!",
            "Help! Somebody fetch the watch!",
            "Where are you taking me?",
        ][i % 3],
        (false, true) => [
            "This is a mistake, I swear it!",
            "Ask anyone! I've done nothing!",
        ][i % 2],
    }
}

/// What one who sees them marched says.
fn remark(outlaw: bool, by_watch: bool, name: &str, them: &str, n: usize) -> Option<String> {
    match (outlaw, by_watch) {
        (true, false) => Some(
            [
                format!("Is that {name}? Somebody's earned the bounty."),
                format!("They've caught {name}!"),
            ][n % 2]
                .clone(),
        ),
        (true, true) => Some(format!("{name}! About time the watch had {them}.")),
        (false, true) => Some(format!("What's {name} done?")),
        // The hero marching an honest soul: a crime (bound.rs).
        (false, false) => None,
    }
}

/// Whether the hero could cut `c`'s cord: they stand tied, held by nobody and not running, and
/// the hero has a blade.
fn cuttable(world: &World, h: Entity, c: Entity) -> bool {
    crate::bound::standing(world, c)
        && !marched(world, c)
        && !loose(world, c)
        && crate::threaten::blade_on(world, h)
}

/// The hero steps behind `captive` (standing tied, held by nobody) and cuts the cord: the
/// animation's `cut_rope` over the hero and `cut_free` on them, the cord parting at
/// [`clip::CUT_THROUGH_AT`] and the rope off them at [`clip::FREE_SECS`]. False if they can't.
pub fn cut_loose(world: &mut World, h: Entity, captive: Entity) -> bool {
    if cutting(world).is_some() || !cuttable(world, h, captive) {
        return false;
    }
    let Some(t) = world.get::<Transform>(captive).copied() else {
        return false;
    };
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let k = crate::takedown::scale(world, captive);
    put(world, h, in_frame(t.translation, f, clip::CUTTER_AT * k), f);
    world.entity_mut(captive).remove::<LetGo>();
    if let Some(mut b) = world.get_mut::<NpcBrain>(captive) {
        b.order = Some(NpcOrder::Hold { at: t.translation });
    }
    trigger(world, h, clip::CUT_ROPE);
    trigger(world, captive, clip::CUT_FREE);
    world.insert_resource(HeroCut {
        captive,
        t: 0.0,
        bribed: false,
    });
    true
}

/// The hero's knife at the cord: off at [`clip::FREE_SECS`] (`Update`).
fn cut_on(world: &mut World) {
    let Some(mut c) = world.get_resource::<HeroCut>().copied() else {
        return;
    };
    c.t += world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else {
        world.remove_resource::<HeroCut>();
        return;
    };
    if !crate::bound::bound(world, c.captive) {
        world.remove_resource::<HeroCut>();
        return;
    }
    if c.t < clip::FREE_SECS {
        world.insert_resource(c);
        return;
    }
    world.remove_resource::<HeroCut>();
    crate::bound::cut_free(world, Some(h), c.captive);
    if c.bribed {
        return;
    }
    let line = if crate::bound::outlaw(world, c.captive) {
        "Much obliged. You won't see me again."
    } else {
        "Thank you. I won't forget it."
    };
    say(world, c.captive, Some(h), "", line);
}

/// The chits one marched could offer: their purse.
fn purse(world: &World, e: Entity) -> u64 {
    world.get::<Belongings>(e).map_or(0, |b| b.chits)
}

/// Takes the purse offered and lets them go: theirs the hero's, the cord cut (with a knife,
/// [`cut_loose`]; else at once).
pub fn take_bribe(world: &mut World, captive: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    let Some((offer, _)) = world.get::<Marched>(captive).and_then(|m| m.offered) else {
        return false;
    };
    let chits = purse(world, captive).min(offer);
    if let Some(mut b) = world.get_mut::<Belongings>(captive) {
        b.chits -= chits;
        b.dirty = true;
    }
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.chits += chits;
        b.dirty = true;
    }
    let_go(world, captive, false);
    if cut_loose(world, h, captive) {
        if let Some(mut c) = world.get_resource_mut::<HeroCut>() {
            c.bribed = true;
        }
    } else {
        crate::bound::cut_free(world, Some(h), captive);
    }
    say(world, captive, Some(h), "", "Pleasure doing business.");
    world.write_message(StoryEvent {
        kind: "took_bribe".into(),
        actor: Some(h),
        target: Some(captive),
        amount: chits as f64,
        ..Default::default()
    });
    let name = name_of(world, captive);
    let them = crate::bound::them(world, captive);
    note(
        world,
        ToastKind::Info,
        "coins",
        &format!("Took {}", engine_rpg::items::money_text(chits)),
        &format!("{name} walks free. The board still wants {them}."),
    );
    true
}

/// The marched held by the arm: the watch walking round to take hold, the haul playing out,
/// the march (`Update`).
fn march(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Marched)> = world
        .query::<(Entity, &Marched)>()
        .iter(world)
        .map(|(e, m)| (e, *m))
        .collect();
    for (c, mut m) in all {
        let gone = world.get_entity(m.by).is_err()
            || !crate::bound::bound(world, c)
            || crate::bodies::body(world, m.by).is_some();
        if gone {
            let_go(world, c, true);
            continue;
        }
        m.t += dt;
        let k = crate::takedown::scale(world, m.by);
        match m.phase {
            Phase::Coming => {
                let (Some(them), Some(me)) = (feet(world, c), feet(world, m.by)) else {
                    continue;
                };
                let f = facing(world, c);
                let lying = !crate::bound::standing(world, c);
                let (spot, face) = if lying {
                    haul_spot(them, f, k)
                } else {
                    (arm_spot(them, f, k), f)
                };
                let off = (spot - me).with_y(0.0).length();
                let going = world
                    .get::<engine_npc::errands::Errand>(m.by)
                    .is_some_and(|e| e.name == "blame.walk");
                let near = off <= COME_M || (off <= COME_CLOSE_M && !going);
                let awake = crate::bodies::body(world, c).is_none();
                if (near || m.t >= COME_GIVE_UP_S) && awake {
                    end_errand(world, m.by);
                    world.entity_mut(c).insert(m);
                    let ok = if lying {
                        haul_up(world, m.by, c)
                    } else {
                        take_arm(world, m.by, c)
                    };
                    if !ok {
                        let_go(world, c, false);
                    }
                    continue;
                }
                if !near && !going {
                    walk_to(
                        world,
                        m.by,
                        spot,
                        Some(spot + face.as_dvec3()),
                        "blame.walk",
                    );
                }
            }
            Phase::Hauling => {
                hold(world, c, m.at, m.face);
                if !is_hero(world, m.by)
                    && let Some(me) = feet(world, m.by)
                    && let Some(mut b) = world.get_mut::<NpcBrain>(m.by)
                {
                    b.order = Some(NpcOrder::Hold { at: me });
                }
                if m.t >= clip::HAUL_SECS {
                    m.phase = Phase::Walking;
                    m.t = 0.0;
                    m.last = None;
                }
            }
            Phase::Walking => {
                let Some(me) = feet(world, m.by) else {
                    continue;
                };
                let f = facing(world, m.by);
                let at = in_frame(me, f, clip::ESCORT_AT * k);
                let at = DVec3::new(at.x, floor(world, at, me.y), at.z);
                hold(world, c, at, f);
                // Their legs at the captor's pace.
                let raw = m.last.map_or(0.0, |l| {
                    ((me - l).with_y(0.0).length() / f64::from(dt.max(1e-3))) as f32
                });
                m.speed += (raw.min(4.0) - m.speed) * (dt * 8.0).min(1.0);
                m.last = Some(me);
                param(
                    world,
                    c,
                    "speed",
                    if m.speed < 0.08 { 0.0 } else { m.speed },
                );
                param(world, c, "direction", 0.0);
                if m.speed > 0.2 {
                    m.walked += dt;
                }
                if let Some((n, since)) = m.offered {
                    m.offered = Some((n, since + dt));
                }
                if m.to_cell && !is_hero(world, m.by) {
                    let cell = crate::blame::cell_at(world);
                    if (cell - me).with_y(0.0).length() <= RELEASE_M || m.t >= MARCH_GIVE_UP_S {
                        let watch = m.by;
                        let_go(world, c, false);
                        crate::bound::into_custody(world, watch, c);
                        continue;
                    }
                    let going = world
                        .get::<engine_npc::errands::Errand>(m.by)
                        .is_some_and(|e| e.name == "blame.walk");
                    if !going {
                        walk_to(world, m.by, cell, None, "blame.walk");
                    }
                }
                talk(world, c, &mut m, dt);
            }
        }
        world.entity_mut(c).insert(m);
    }
}

/// The marched complain, and an outlaw marched by the hero offers their purse.
fn talk(world: &mut World, c: Entity, m: &mut Marched, dt: f32) {
    let outlaw = crate::bound::outlaw(world, c);
    let by_watch = !is_hero(world, m.by);
    let to = Some(m.by);
    if outlaw && !by_watch && m.offered.is_none() && m.walked >= BRIBE_AFTER_S {
        let chits = purse(world, c);
        if chits >= BRIBE_MIN {
            let pays = crate::bound::head_price(world, c, true).map_or(0, |(p, _)| u64::from(p));
            let line = if chits >= pays {
                format!("Let me go and my purse is yours. {chits} chits: more than the board pays.")
            } else {
                format!("Let me go and my purse is yours. {chits} chits, and nobody need know.")
            };
            say(world, c, to, "", &line);
            m.offered = Some((chits, 0.0));
            m.talk = TALK_S;
            return;
        }
    }
    m.talk -= dt;
    if m.talk <= 0.0 {
        m.talk = TALK_S;
        let line = march_line(outlaw, by_watch, m.lines);
        m.lines += 1;
        say(world, c, to, if outlaw { "" } else { "shout" }, line);
    }
}

/// Sends `who` walking to `at` (an errand of the watch's while marching).
fn walk_to(world: &mut World, who: Entity, at: DVec3, facing: Option<DVec3>, name: &str) {
    let mut args = json!({"who": who.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
                          "name": name});
    if let Some(f) = facing {
        args["facing"] = json!([f.x, f.y, f.z]);
    }
    if call_api(world, "npc.errand", args).is_err()
        && let Some(mut b) = world.get_mut::<NpcBrain>(who)
    {
        b.order = Some(NpcOrder::MoveTo { at });
    }
}

fn end_errand(world: &mut World, who: Entity) {
    let ours = world
        .get::<engine_npc::errands::Errand>(who)
        .is_some_and(|e| e.name.starts_with("blame."));
    if ours {
        world
            .entity_mut(who)
            .remove::<engine_npc::errands::Errand>();
    }
    if let Some(me) = feet(world, who)
        && let Some(mut b) = world.get_mut::<NpcBrain>(who)
        && matches!(b.order, Some(NpcOrder::MoveTo { .. }))
    {
        b.order = Some(NpcOrder::Hold { at: me });
    }
}

/// Let go standing: an outlaw bolts, an honest soul pleads; loose, they run, are caught or
/// knocked down tied, or work free (`Update`).
fn left_and_loose(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let h = hero(world);
    let left: Vec<(Entity, LetGo)> = world
        .query::<(Entity, &LetGo)>()
        .iter(world)
        .map(|(e, l)| (e, *l))
        .collect();
    for (e, mut l) in left {
        if !crate::bound::standing(world, e) || marched(world, e) {
            world.entity_mut(e).remove::<LetGo>();
            continue;
        }
        l.t += dt;
        if crate::bound::outlaw(world, e) {
            if l.t >= BOLT_S {
                world.entity_mut(e).remove::<LetGo>();
                bolt(world, e);
                continue;
            }
        } else if l.t >= FIRST_TALK_S * (l.pleas as f32 * 3.0 + 1.0) {
            let line =
                ["Please, untie me!", "Don't just leave me like this!"][l.pleas as usize % 2];
            l.pleas += 1;
            say(world, e, h, "", line);
        }
        world.entity_mut(e).insert(l);
    }
    let loose: Vec<(Entity, Loose)> = world
        .query::<(Entity, &Loose)>()
        .iter(world)
        .map(|(e, l)| (e, *l))
        .collect();
    for (e, mut l) in loose {
        l.t += dt;
        let down = crate::bodies::body(world, e);
        if down == Some("out_cold") {
            // Knocked down running: still tied.
            caught(world, e);
            continue;
        }
        if down.is_some() || l.t >= LOOSE_S {
            let mut ent = world.entity_mut(e);
            ent.remove::<Loose>();
            if let Some(m) = l.motor {
                ent.insert(m);
            }
            param(world, e, WRISTS_BOUND, 0.0);
            continue;
        }
        world.entity_mut(e).insert(l);
    }
}

/// Folk who see one marched say so: an outlaw's capture, or the watch's prisoner; the hero
/// marching an honest soul is cried out at (`Update`, now and then).
fn onlookers(
    world: &mut World,
    mut next: Local<f32>,
    mut gap: Local<f32>,
    mut said: Local<Vec<(Entity, Entity)>>,
) {
    let dt = world.resource::<Time>().delta_secs();
    *gap -= dt;
    *next -= dt;
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S;
    let walking: Vec<(Entity, Marched, DVec3)> = world
        .query::<(Entity, &Marched, &Transform)>()
        .iter(world)
        .filter(|(_, m, _)| m.phase == Phase::Walking)
        .map(|(e, m, t)| (e, *m, t.translation))
        .collect();
    let h = hero(world);
    for (c, mut m, cp) in walking {
        let outlaw = crate::bound::outlaw(world, c);
        let by_hero = Some(m.by) == h;
        if by_hero && !outlaw {
            if !m.cried
                && let Some(h) = h
                && crate::bound::eyes_on(world, h, c).is_some()
            {
                m.cried = true;
                world.entity_mut(c).insert(m);
            }
            continue;
        }
        if *gap > 0.0 {
            continue;
        }
        let point = cp + DVec3::Y * 1.2;
        let vis = crate::sneak::visibility({
            let (d, s, l) = crate::sneak::lux_at(world, point, c);
            d + s + l
        });
        let folk: Vec<(Entity, DVec3)> = world
            .query_filtered::<(Entity, &Transform), With<crate::people::Person>>()
            .iter(world)
            .map(|(e, t)| (e, t.translation))
            .filter(|(e, p)| {
                *e != c && *e != m.by && p.distance(cp) <= STARE_M && !said.contains(&(*e, c))
            })
            .collect();
        let who = folk.into_iter().find(|(e, _)| {
            crate::hearing::can_look(world, *e)
                && !crate::bound::bound(world, *e)
                && !marched(world, *e)
                && !(outlaw && crate::bound::outlaw(world, *e))
                && crate::bodies::sees(world, *e, c, point, vis, STARE_M / crate::bodies::FIND_M)
        });
        let Some((who, _)) = who else { continue };
        said.push((who, c));
        let name = name_of(world, c);
        let them = crate::bound::them(world, c);
        if let Some(line) = remark(outlaw, !by_hero, &name, them, said.len()) {
            say(world, who, Some(c), "", &line);
            *gap = REMARK_GAP_S;
        }
    }
    said.retain(|(w, c)| world.get_entity(*w).is_ok() && world.get::<Marched>(*c).is_some());
}

/// Marching, the hero walks and does nothing else; hauling, they stand (`FixedUpdate`,
/// between the movement's intent and its acting).
fn steer(world: &mut World) {
    let held = world
        .get_resource::<HeroEscort>()
        .map(|e| e.captive)
        .or_else(|| cutting(world));
    let Some(captive) = held else {
        return;
    };
    let Some(h) = hero(world) else { return };
    let walking = cutting(world).is_none()
        && world
            .get::<Marched>(captive)
            .is_some_and(|m| m.phase == Phase::Walking);
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        if !walking {
            i.direction = Vec3::ZERO;
        }
        i.sprint = false;
        i.jump = false;
        i.crouch = false;
        i.dash_to = None;
        i.block = false;
        i.attack = None;
    }
}

/// The prompts: take hold ("Haul X up", "Take X by the arm", "Grab X"), and while marching
/// "Let go of X" and an offered purse (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let up = reachable(world, h);
    let up_verb = up.map(|c| {
        let name = name_of(world, c);
        if haulable(world, c) {
            format!("Haul {name} up")
        } else if loose(world, c) {
            format!("Grab {name}")
        } else {
            format!("Take {name} by the arm")
        }
    });
    let up_spot = up.and_then(|c| {
        let t = world.get::<Transform>(c)?;
        let f = (t.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        Some(if haulable(world, c) {
            t.translation + (f * 1.0).as_dvec3() + DVec3::Y * 0.4
        } else {
            t.translation + DVec3::Y * 1.2
        })
    });
    prompt(
        world,
        EscortPrompt {
            act: Act::Up,
            captive: up,
        },
        up_verb,
        up_spot,
    );
    let held = marching(world);
    let let_go_verb = held.map(|c| format!("Let go of {}", name_of(world, c)));
    let at_of = |world: &World, c: Option<Entity>, y: f64| {
        c.and_then(|c| world.get::<Transform>(c))
            .map(|t| t.translation + DVec3::Y * y)
    };
    let let_go_spot = at_of(world, held, 0.9);
    prompt(
        world,
        EscortPrompt {
            act: Act::LetGo,
            captive: held,
        },
        let_go_verb,
        let_go_spot,
    );
    let bribe = held.and_then(|c| {
        let (n, since) = world.get::<Marched>(c)?.offered?;
        (since <= BRIBE_S && purse(world, c) >= BRIBE_MIN).then_some((c, n))
    });
    let bribe_verb = bribe.map(|(c, n)| {
        format!(
            "Take {}'s purse and let {} go ({})",
            name_of(world, c),
            crate::bound::them(world, c),
            engine_rpg::items::money_text(n)
        )
    });
    let bribe_spot = at_of(world, bribe.map(|b| b.0), 1.7);
    prompt(
        world,
        EscortPrompt {
            act: Act::Bribe,
            captive: bribe.map(|b| b.0),
        },
        bribe_verb,
        bribe_spot,
    );
    // Behind one standing tied, at their wrists: "Cut X free".
    let cut = cut_reachable(world, h);
    let cut_verb = cut.map(|c| format!("Cut {} free", name_of(world, c)));
    let cut_spot = cut.and_then(|c| {
        let t = world.get::<Transform>(c)?;
        let f = (t.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        Some(t.translation - (f * 0.25).as_dvec3() + DVec3::Y * 1.0)
    });
    prompt(
        world,
        EscortPrompt {
            act: Act::Cut,
            captive: cut,
        },
        cut_verb,
        cut_spot,
    );
}

/// The one standing tied whose cord the hero could cut now, within [`CUT_M`].
fn cut_reachable(world: &mut World, h: Entity) -> Option<Entity> {
    if busy(world) {
        return None;
    }
    let me = world.get::<Transform>(h)?.translation - DVec3::Y * 0.95;
    let all: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<crate::bound::Bound>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    all.into_iter()
        .filter(|(e, p)| (*p - me).with_y(0.0).length() <= CUT_M && cuttable(world, h, *e))
        .min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)))
        .map(|(e, _)| e)
}

/// Keeps one prompt where it should be, saying what it should.
fn prompt(world: &mut World, now: EscortPrompt, verb: Option<String>, spot: Option<DVec3>) {
    let found = {
        let mut q = world.query::<(Entity, &EscortPrompt)>();
        q.iter(world)
            .find(|(_, r)| r.act == now.act)
            .map(|(e, r)| (e, *r))
    };
    let label = match now.act {
        Act::Up => "take hold",
        Act::LetGo => "let go",
        Act::Bribe => "take the purse",
        Act::Cut => "cut free",
    };
    let blank = EscortPrompt {
        act: now.act,
        captive: None,
    };
    let (re, was) = match found {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new(label),
                    blank,
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: label.into(),
                        reach_m: 2.4,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, blank)
        }
    };
    let verb_now = world.get::<Interactable>(re).map(|i| i.verb.clone());
    if now != was || (verb.is_some() && verb != verb_now) {
        if let Some(mut i) = world.get_mut::<Interactable>(re) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(re).insert(now);
    }
    if let Some(p) = spot {
        let t = Transform::from_translation(p);
        world.entity_mut(re).insert((t, GlobalTransform::from(t)));
    }
}

/// E at a prompt (`Update`).
fn use_prompts(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for u in uses {
        let Some(p) = world.get::<EscortPrompt>(u.target).copied() else {
            continue;
        };
        let Some(c) = p.captive else { continue };
        match p.act {
            Act::Up if haulable(world, c) => {
                haul_up(world, h, c);
            }
            Act::Up => {
                take_arm(world, h, c);
            }
            Act::LetGo => let_go(world, c, true),
            Act::Bribe => {
                take_bribe(world, c);
            }
            Act::Cut => {
                cut_loose(world, h, c);
            }
        }
    }
}

/// What the tour logs of the marched.
pub fn summary(world: &mut World) -> String {
    let all: Vec<(Entity, Marched)> = world
        .query::<(Entity, &Marched)>()
        .iter(world)
        .map(|(e, m)| (e, *m))
        .collect();
    let mut out: Vec<String> = all
        .into_iter()
        .map(|(e, m)| {
            format!(
                "{} marched by {} {:?} {:.1}s (walked {:.1}s{}{})",
                name_of(world, e),
                name_of(world, m.by),
                m.phase,
                m.t,
                m.walked,
                m.offered
                    .map(|(n, _)| format!(", offered {n}"))
                    .unwrap_or_default(),
                if m.to_cell { ", to the cell" } else { "" },
            )
        })
        .collect();
    let loose: Vec<(Entity, f32)> = world
        .query::<(Entity, &Loose)>()
        .iter(world)
        .map(|(e, l)| (e, l.t))
        .collect();
    for (e, t) in loose {
        out.push(format!("{} loose {t:.1}s", name_of(world, e)));
    }
    let left: Vec<(Entity, f32)> = world
        .query::<(Entity, &LetGo)>()
        .iter(world)
        .map(|(e, l)| (e, l.t))
        .collect();
    for (e, t) in left {
        out.push(format!("{} let go {t:.1}s", name_of(world, e)));
    }
    out.join("; ")
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (offer, use_prompts, march, cut_on, left_and_loose, onlookers).chain(),
    )
    .add_systems(
        FixedUpdate,
        steer.after(MovementSet::Intent).before(MovementSet::Act),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bound::{Bound, CORD, bound, standing, tie};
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
        crate::searches::register(&mut app);
        crate::watch::register(&mut app);
        crate::bodies::register(&mut app);
        crate::owned::register(&mut app);
        crate::frisk::register(&mut app);
        crate::bound::register(&mut app);
        register(&mut app);
        let people = crate::people::records(&mut app.world);
        app.world.insert_resource(people);
        app
    }

    fn hero_at(app: &mut App, feet: DVec3) -> Entity {
        let mut b = Belongings::default();
        b.stacks.push(Stack::new(CORD, 2));
        b.stacks.push(Stack::new("dirk", 1));
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                b,
                Transform::from_translation(feet + DVec3::Y * 0.95),
            ))
            .id()
    }

    /// `id` tied on their face where they lie (the head toward −Z), come to.
    fn tied(app: &mut App, name: &str, id: &str, at: DVec3, chits: u64) -> Entity {
        let v = app
            .world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(at),
                engine_rpg::Vitals::default(),
                engine_npc::NpcBrain::default(),
                crate::people::Person { id: id.into() },
                Belongings {
                    chits,
                    ..Default::default()
                },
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
        app.update_n(3);
        tie(&mut app.world, None, v);
        engine_rpg::potions::end(&mut app.world, v, "out_cold");
        app.update_n(3);
        assert!(crate::bound::lies_on_face(&app.world, v));
        assert!(app.world.get::<Bound>(v).unwrap().awake_h.is_some());
        v
    }

    fn root(app: &App, e: Entity) -> DVec3 {
        app.world.get::<Transform>(e).unwrap().translation
    }

    fn hero_feet(app: &App, h: Entity) -> DVec3 {
        root(app, h) - DVec3::Y * 0.95
    }

    fn spoken(app: &App, cursor: &mut MessageCursor<SpokenLine>) -> Vec<String> {
        let m = app.world.resource::<Messages<SpokenLine>>();
        cursor.read(m).map(|l| l.text.clone()).collect()
    }

    /// Walks the hero `steps` frames along `dir` at a marching pace.
    fn walk(app: &mut App, h: Entity, dir: Vec3, steps: usize) {
        for _ in 0..steps {
            let at = hero_feet(app, h) + (dir * clip::ESCORT_SPEED * 0.05).as_dvec3();
            crate::flow::place_hero(&mut app.world, h, at, dir);
            app.update();
        }
    }

    /// By her shoulder: hauled up as the clip has it (the hero at its spot, she moved and
    /// turned with the trigger to stand where the march holds her), then walked at the hero's
    /// side with her legs at the hero's pace.
    #[test]
    fn one_tied_is_hauled_up_and_marched_at_the_heros_side() {
        let mut app = app();
        let v = tied(&mut app, "Old Sorrel", "old_sorrel", DVec3::ZERO, 0);
        let h = hero_at(&mut app, DVec3::new(1.0, 0.0, -1.3));
        app.update_n(2);
        assert_eq!(reachable(&mut app.world, h), Some(v));
        assert!(haul_up(&mut app.world, h, v));
        assert!(
            hero_feet(&app, h).distance(clip::HAULER_AT.as_dvec3()) < 0.05,
            "{}",
            hero_feet(&app, h)
        );
        let to = DVec3::new(
            f64::from(clip::HAULED_TO.x),
            0.0,
            f64::from(clip::HAULED_TO.z),
        );
        assert!(root(&app, v).distance(to) < 0.05, "{}", root(&app, v));
        assert!(standing(&app.world, v));
        assert_eq!(escorting(&app.world), Some(v));
        assert_eq!(marching(&app.world), None, "not till she's up");
        app.update_n((clip::HAUL_SECS / 0.05) as usize + 2);
        assert_eq!(marching(&app.world), Some(v));
        // Where the haul left her is where the march holds her: no jump.
        assert!(root(&app, v).distance(to) < 0.05, "{}", root(&app, v));
        // Marched off along the hero's way (−X after the haul's turn).
        walk(&mut app, h, Vec3::NEG_X, 40);
        let me = hero_feet(&app, h);
        let want = in_frame(me, Vec3::NEG_X, clip::ESCORT_AT);
        assert!(root(&app, v).distance(want) < 0.05, "{}", root(&app, v));
        let speed = app.world.get::<AnimationParams>(v).unwrap().get("speed");
        assert!((speed - clip::ESCORT_SPEED).abs() < 0.2, "{speed}");
        let hold = app
            .world
            .get::<AnimationParams>(h)
            .unwrap()
            .get(clip::ESCORTING);
        assert_eq!(hold, 1.0);
        assert!(app.world.get::<Marched>(v).unwrap().walked > 1.5);
    }

    /// Let go, an outlaw bolts with her wrists still tied, slowed; caught, she is held again;
    /// knocked down running, she is tied when she comes to.
    /// Let go standing tied, an honest soul pleads; the hero steps in behind her and cuts the
    /// cord with a knife (the animation's cut_rope and cut_free), and she thanks them.
    #[test]
    fn one_let_go_standing_tied_is_cut_free_from_behind() {
        let mut app = app();
        let v = tied(&mut app, "Wenna Kell", "innkeeper", DVec3::ZERO, 0);
        let h = hero_at(&mut app, DVec3::new(1.0, 0.0, -1.3));
        app.update_n(2);
        assert!(haul_up(&mut app.world, h, v));
        app.update_n((clip::HAUL_SECS / 0.05) as usize + 2);
        let_go(&mut app.world, v, true);
        app.update_n(2);
        assert!(standing(&app.world, v));
        let verb = {
            let mut q = app.world.query::<(&EscortPrompt, &Interactable)>();
            q.iter(&app.world)
                .find(|(p, i)| p.act == Act::Cut && i.enabled)
                .map(|(_, i)| i.verb.clone())
        };
        assert_eq!(verb.as_deref(), Some("Cut Wenna Kell free"));
        assert!(cut_loose(&mut app.world, h, v));
        assert_eq!(cutting(&app.world), Some(v));
        // Behind her, facing the way she faces.
        let t = *app.world.get::<Transform>(v).unwrap();
        let f = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize();
        let k = crate::takedown::scale(&app.world, v);
        let want = in_frame(t.translation, f, clip::CUTTER_AT * k);
        assert!(hero_feet(&app, h).distance(want) < 0.05);
        let mut heard = MessageCursor::<SpokenLine>::default();
        spoken(&app, &mut heard);
        let mut lines = Vec::new();
        for _ in 0..((clip::FREE_SECS / 0.05) as usize - 4) {
            app.update();
            lines.extend(spoken(&app, &mut heard));
        }
        assert!(bound(&app.world, v), "the cord not through yet");
        for _ in 0..8 {
            app.update();
            lines.extend(spoken(&app, &mut heard));
        }
        assert!(!bound(&app.world, v));
        assert_eq!(cutting(&app.world), None);
        assert!(lines.iter().any(|l| l.contains("Thank you")), "{lines:?}");
    }

    #[test]
    fn an_outlaw_let_go_bolts_tied_and_is_caught_again() {
        let mut app = app();
        let v = tied(&mut app, "Old Sorrel", "old_sorrel", DVec3::ZERO, 0);
        app.world.entity_mut(v).insert(NpcMotor {
            run_speed: 4.0,
            sprint_speed: 6.0,
            ..Default::default()
        });
        let h = hero_at(&mut app, DVec3::new(1.0, 0.0, -1.3));
        app.update_n(2);
        assert!(haul_up(&mut app.world, h, v));
        app.update_n((clip::HAUL_SECS / 0.05) as usize + 2);
        let_go(&mut app.world, v, true);
        assert_eq!(escorting(&app.world), None);
        assert_eq!(
            app.world
                .get::<AnimationParams>(h)
                .unwrap()
                .get(clip::ESCORTING),
            0.0
        );
        app.update_n(4);
        assert!(bound(&app.world, v), "stands a moment");
        app.update_n((BOLT_S / 0.05) as usize + 2);
        assert!(!bound(&app.world, v), "bolted");
        assert!(loose(&app.world, v));
        let p = app.world.get::<AnimationParams>(v).unwrap();
        assert_eq!(p.get(WRISTS_BOUND), 1.0, "the cord still on");
        let m = app.world.get::<NpcMotor>(v).unwrap();
        assert!((m.run_speed - 4.0 * LOOSE_PACE).abs() < 1e-4);
        // Caught up with: held by the arm again, her stride back.
        let near = root(&app, v) + DVec3::X;
        crate::flow::place_hero(&mut app.world, h, near, Vec3::NEG_X);
        app.update();
        assert_eq!(reachable(&mut app.world, h), Some(v));
        assert!(take_arm(&mut app.world, h, v));
        assert!(standing(&app.world, v));
        assert_eq!(marching(&app.world), Some(v));
        assert_eq!(app.world.get::<NpcMotor>(v).unwrap().run_speed, 4.0);
        // Let go again: she bolts; knocked down running, she lies tied.
        let_go(&mut app.world, v, true);
        app.update_n((BOLT_S / 0.05) as usize + 4);
        assert!(loose(&app.world, v));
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
        app.update_n(3);
        assert!(!loose(&app.world, v));
        assert!(crate::bound::lying_tied(&app.world, v));
        assert!(crate::bound::lies_on_face(&app.world, v));
    }

    /// Handed over on foot: paid, and the watch takes her arm where she stands and marches her
    /// to the lockup's door, where she is let go to walk in with the cord on.
    #[test]
    fn the_watch_marches_one_handed_over_to_the_lockup() {
        let mut app = app();
        let v = tied(&mut app, "Old Sorrel", "old_sorrel", DVec3::ZERO, 0);
        let h = hero_at(&mut app, DVec3::new(1.0, 0.0, -1.3));
        let watch = app
            .world
            .spawn((
                Name::new("Edda Brand"),
                Transform::from_translation(DVec3::new(-3.0, 0.0, 0.0)),
                engine_npc::NpcBrain::default(),
            ))
            .id();
        app.update_n(2);
        assert!(haul_up(&mut app.world, h, v));
        app.update_n((clip::HAUL_SECS / 0.05) as usize + 2);
        assert!(crate::bound::hand_over(&mut app.world, watch));
        app.update();
        assert_eq!(escorting(&app.world), None, "the hero let go");
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 60, "paid");
        let m = *app.world.get::<Marched>(v).unwrap();
        assert_eq!((m.by, m.phase, m.to_cell), (watch, Phase::Coming, true));
        // Edda at her back: she takes the arm.
        let f = facing(&app.world, v);
        let spot = arm_spot(root(&app, v), f, 1.0);
        put(&mut app.world, watch, spot, f);
        app.update_n(2);
        let m = *app.world.get::<Marched>(v).unwrap();
        assert_eq!(m.phase, Phase::Walking);
        assert_eq!(
            app.world
                .get::<AnimationParams>(watch)
                .unwrap()
                .get(clip::ESCORTING),
            1.0
        );
        // At the lockup's door: let go, and in she walks with the cord on.
        let cell = crate::blame::cell_at(&app.world);
        put(&mut app.world, watch, cell + DVec3::X * 1.5, Vec3::NEG_X);
        app.update_n(2);
        assert!(!marched(&app.world, v));
        assert!(!bound(&app.world, v));
        assert!(
            app.world
                .get::<engine_npc::errands::Errand>(v)
                .is_some_and(|e| e.name == "blame.taken"),
            "walked in"
        );
        let p = app.world.get::<AnimationParams>(v).unwrap();
        assert_eq!(p.get(WRISTS_BOUND), 1.0);
        let p = app.world.get::<AnimationParams>(watch).unwrap();
        assert_eq!(p.get(clip::ESCORTING), 0.0);
    }

    /// Marched a while, an outlaw with a purse offers it to be let go; taken, the chits are
    /// the hero's and she walks free.
    #[test]
    fn an_outlaw_marched_offers_her_purse_to_be_let_go() {
        let mut app = app();
        let v = tied(&mut app, "Old Sorrel", "old_sorrel", DVec3::ZERO, 40);
        let h = hero_at(&mut app, DVec3::new(1.0, 0.0, -1.3));
        app.update_n(2);
        assert!(haul_up(&mut app.world, h, v));
        app.update_n((clip::HAUL_SECS / 0.05) as usize + 2);
        let mut heard = MessageCursor::<SpokenLine>::default();
        spoken(&app, &mut heard);
        let mut lines = Vec::new();
        for _ in 0..((BRIBE_AFTER_S / 0.05) as usize + 10) {
            walk(&mut app, h, Vec3::NEG_X, 1);
            lines.extend(spoken(&app, &mut heard));
        }
        assert!(lines.iter().any(|l| l.contains("purse")), "{lines:?}");
        assert_eq!(app.world.get::<Marched>(v).unwrap().offered.unwrap().0, 40);
        assert!(take_bribe(&mut app.world, v));
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 40);
        assert_eq!(app.world.get::<Belongings>(v).unwrap().chits, 0);
        // The hero behind her with the knife at the cord, then it parts.
        assert_eq!(cutting(&app.world), Some(v));
        assert!(bound(&app.world, v));
        app.update_n((clip::FREE_SECS / 0.05) as usize + 2);
        assert_eq!(cutting(&app.world), None);
        assert!(!bound(&app.world, v));
        assert_eq!(escorting(&app.world), None);
        app.update_n(4);
        assert!(!loose(&app.world, v), "let go, not bolted");
    }
}
