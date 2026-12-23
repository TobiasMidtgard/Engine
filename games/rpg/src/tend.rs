//! Bled white, and bound up (the wiki's Injuries: "Bleeding and treatment" and "Your enemies
//! have bodies too"). A wound that bleeds (a wolf's bite in the fold, a blade's cut; the
//! combat module bleeds it) can put someone on the ground before it kills them:
//!
//! * **Fainted.** One of the people bleeding with [`FAINT_SHARE`] of their health or less goes
//!   down: the legs give and they lie on their back (the animation's `collapse_back`), their
//!   walking put by ([`Fainted`]). Lying still they bleed slower ([`STILL_BLEED`]) but they
//!   still bleed, and a wound that doesn't clot in time kills them where they lie. Senseless,
//!   they count as one out cold (bodies.rs), but nobody shakes them awake.
//! * **Bound up.** E at the right thigh of one fainted with a bandage (or a healer's satchel)
//!   in the pack: "Bind Garr's wound". The hero kneels at [`clip::BINDER_AT_DOWNED`] turned
//!   [`clip::AID_TURN`], presses on the wound, lifts the knee and winds the linen round the
//!   thigh, and ties it off (the animation's `bind_leg` and `leg_bound_downed`, the body
//!   tended where it lies,
//!   [`clip::BIND_LEG_SECS`]): at [`clip::BOUND_AT`] the bleeding stops and the bandage stays
//!   on (`bandaged_leg`), a bandage gone from the pack (a satchel's are its own).
//! * **A drink.** Then at the head with a waterskin or a bottle of ale: "Give Garr a drink"
//!   (`give_drink` and `drink_given_downed`, [`clip::DRINK_SECS`]). At [`clip::DRANK_AT`] they come
//!   round with [`UP_SHARE`] of their health; they get up off their back, thank the hero and
//!   go on (story event `tended`).
//! * **Their own see to them.** Anyone awake who sees one of their own lying fainted (an
//!   outlaw for an outlaw, an honest soul for anyone honest) runs to them ([`SEEN_M`]),
//!   binds the wound and gives them water, and gets them up.
//! * **Left.** One whose bleeding has stopped (bound or clotted) comes round alone after
//!   [`COME_ROUND_S`] lying, weak ([`WEAK_SHARE`]).
//!
//! Story events `fainted` (actor them), `bound_up` (actor whoever bound it, target them) and
//! `tended` (actor whoever gave the drink, target them). As Kingdom Come: Deliverance's
//! bandaging and The Witcher 3's wounded met on the road.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger, Ragdoll};
use engine::world::combat::{BodyHealth, BodyInjuries, BodyZone};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::CharacterController;
use engine::world::{MoveIntent, SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_anim::first_aid::BANDAGED_LEG;
use engine_movement::MovementSet;
use engine_npc::agent::NpcVitals;
use engine_npc::{NpcBrain, NpcOrder};
use engine_rpg::Belongings;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;

/// At this share of their health or less, one bleeding faints.
pub const FAINT_SHARE: f32 = 0.3;
/// Bleeding this much (all their wounds together, 0..) counts.
const BLEEDING: f32 = 0.05;
/// Fainted, their wounds bleed this much of what they did.
pub const STILL_BLEED: f32 = 0.5;
/// From the spot where the hero would kneel, m.
pub const REACH_M: f64 = 1.6;
/// The hero kneeling leaves before the moment if they go this far from the spot, m.
const LEFT_M: f64 = 0.9;
/// The drink brings them round with this share of their health, at least.
pub const UP_SHARE: f32 = 0.45;
/// Their bleeding stopped, they come round alone after lying this long, with this share.
pub const COME_ROUND_S: f32 = 90.0;
pub const WEAK_SHARE: f32 = 0.35;
/// Folk this near who see one of their own fainted go to them, m.
pub const SEEN_M: f64 = 14.0;
/// A helper still not there after this long gives up, s.
const GIVE_UP_S: f32 = 45.0;
/// The slow checks run this often, s.
const EVERY_S: f32 = 0.5;
/// What binds a wound: a bandage (used up) or a healer's satchel (kept).
pub const BANDAGE: &str = "bandage";
pub const SATCHEL: &str = "healers_satchel";
/// What can be given to drink: a waterskin (kept), a bottle of ale (drunk).
pub const DRINKS: [&str; 2] = ["waterskin", "ale"];
const ANIM_DOWNED: &str = "downed";

/// Someone lying fainted from loss of blood: how long, what has been done for them, and what
/// was put by to hold them there.
#[derive(Component, Debug, Clone, Copy)]
pub struct Fainted {
    /// Seconds lain.
    pub lain: f32,
    /// The wound bound.
    pub bound: bool,
    controller: Option<CharacterController>,
    active: Option<bool>,
    order: Option<NpcOrder>,
}

/// First aid: binding the wound, or the drink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aid {
    Bind,
    Drink,
}

impl Aid {
    fn spot(self) -> Vec3 {
        match self {
            Aid::Bind => clip::BINDER_AT_DOWNED,
            Aid::Drink => clip::WATERER_AT_DOWNED,
        }
    }

    fn secs(self) -> f32 {
        match self {
            Aid::Bind => clip::BIND_LEG_SECS,
            Aid::Drink => clip::DRINK_SECS,
        }
    }

    /// The moment it is done for: the knot tied, the flask at the lips.
    fn moment(self) -> f32 {
        match self {
            Aid::Bind => clip::BOUND_AT,
            Aid::Drink => clip::DRANK_AT,
        }
    }

    fn triggers(self) -> (&'static str, &'static str) {
        match self {
            Aid::Bind => (clip::BIND_LEG, clip::LEG_BOUND_DOWNED),
            Aid::Drink => (clip::GIVE_DRINK, clip::DRINK_GIVEN_DOWNED),
        }
    }
}

/// The hero kneeling over one fainted.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Tending {
    pub patient: Entity,
    pub aid: Aid,
    pub t: f32,
    at: DVec3,
    done: bool,
}

/// One of the people going to see to one fainted, or at it.
#[derive(Component, Debug, Clone, Copy)]
pub struct Tender {
    pub patient: Entity,
    /// What they are at (none: walking there).
    pub aid: Option<Aid>,
    t: f32,
    done: bool,
    errand: bool,
}

/// A prompt by one fainted: the thigh to bind it, the head to give a drink.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
struct TendPrompt {
    aid: Aid,
    patient: Option<Entity>,
}

/// Whether `e` lies fainted.
pub fn fainted(world: &World, e: Entity) -> bool {
    world.get::<Fainted>(e).is_some()
}

/// A companion down in a fight (NPC AI's essential companions: down, not dead), not fainted:
/// the hero can give them water where they lie and get them up at once (held down meanwhile,
/// `npc.hold_down`, then `npc.revive`).
pub fn fallen(world: &World, e: Entity) -> bool {
    world.get::<Fainted>(e).is_none()
        && world.get::<NpcVitals>(e).is_some_and(|v| v.downed)
        && world
            .get::<engine_npc::companion::Companion>(e)
            .is_some_and(|c| c.essential)
}

/// Fainted, or a companion fallen.
fn laid_low(world: &World, e: Entity) -> bool {
    fainted(world, e) || fallen(world, e)
}

/// One NPC AI's own hurt flow has (knocked flat, being tended or walked home, or the one
/// tending): left to it.
fn hurt_busy(world: &World, e: Entity) -> bool {
    world
        .get_resource::<engine_npc::hurt::Hurt>()
        .is_some_and(|h| h.busy(e))
}

/// Lets a fallen companion's usual ways up back (the hero no longer at them).
fn release(world: &mut World, e: Entity) {
    if fallen(world, e) {
        let _ = call_api(
            world,
            "npc.hold_down",
            json!({"who": e.to_bits(), "off": true}),
        );
    }
}

/// Whom the hero is tending.
pub fn tending(world: &World) -> Option<Entity> {
    world.get_resource::<Tending>().map(|t| t.patient)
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

fn at(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn is_hero(world: &World, e: Entity) -> bool {
    world.get::<crate::Hero>(e).is_some()
}

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let p = at(world, e)?;
    Some(if is_hero(world, e) {
        p - DVec3::Y * 0.95
    } else {
        p
    })
}

/// "his", "her" or "their", by the body's look.
fn their(world: &World, e: Entity) -> &'static str {
    match crate::bound::them(world, e) {
        "her" => "her",
        "him" => "his",
        _ => "their",
    }
}

/// Their health as a share of full health: the NPC module's, the rules', or what the body
/// says.
pub fn share(world: &World, e: Entity) -> f32 {
    if let Some(v) = world.get::<NpcVitals>(e) {
        return v.fraction();
    }
    if let Some(v) = world.get::<engine_rpg::Vitals>(e)
        && v.max_health > 0.0
    {
        return (v.health / v.max_health).clamp(0.0, 1.0);
    }
    world.get::<BodyHealth>(e).map_or(1.0, |b| b.share)
}

/// Gives `e` back at least `to` of their health.
fn restore(world: &mut World, e: Entity, to: f32) {
    if let Some(mut v) = world.get_mut::<NpcVitals>(e) {
        v.health = v.health.max(v.max_health * to);
    }
    if let Some(mut v) = world.get_mut::<engine_rpg::Vitals>(e) {
        v.health = v.health.max(v.max_health * to);
    }
}

/// How hard they bleed, all their wounds together.
pub fn bleeding(world: &World, e: Entity) -> f32 {
    world.get::<BodyInjuries>(e).map_or(0.0, |inj| {
        BodyZone::ALL
            .iter()
            .map(|&z| inj.get(z).bleeding.max(0.0))
            .sum()
    })
}

/// Every wound of theirs stops bleeding.
fn stanch(world: &mut World, e: Entity) {
    if let Some(mut inj) = world.get_mut::<BodyInjuries>(e) {
        for z in BodyZone::ALL {
            inj.get_mut(z).bleeding = 0.0;
        }
    }
}

/// The flat frame of one lying where they fell on their back, as the animation's first aid on
/// the downed has it (`downed_back`, head toward +Z): their root and facing.
fn frame(world: &World, e: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(e)?;
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    Some((t.translation, f))
}

/// A point in a frame (+X right, −Z ahead).
fn in_frame(root: DVec3, f: Vec3, local: Vec3) -> DVec3 {
    let right = f.cross(Vec3::Y);
    root + (right * local.x + Vec3::Y * local.y - f * local.z).as_dvec3()
}

/// Where the helper kneels for `aid` by `patient`, and which way they face.
fn kneel_spot(world: &World, helper: Entity, patient: Entity, aid: Aid) -> Option<(DVec3, Vec3)> {
    let (root, f) = frame(world, patient)?;
    let k = crate::takedown::scale(world, helper);
    let at = in_frame(root, f, aid.spot() * k);
    let face = Quat::from_rotation_y(clip::AID_TURN.to_radians()) * f;
    Some((DVec3::new(at.x, root.y, at.z), face))
}

/// Whether `e` could faint now: one of the people, awake and about, bleeding and low.
fn could_faint(world: &World, e: Entity) -> bool {
    !fainted(world, e)
        && world.get::<crate::Hero>(e).is_none()
        && world.get::<engine_npc::Animal>(e).is_none()
        && crate::bodies::body(world, e).is_none()
        && !crate::bodies::hidden(world, e)
        && !crate::bound::bound(world, e)
        && !crate::escort::marched(world, e)
        && crate::bodies::carrying(world) != Some(e)
        && !hurt_busy(world, e)
        && bleeding(world, e) >= BLEEDING
        && {
            let s = share(world, e);
            s > 0.0 && s <= FAINT_SHARE
        }
}

/// `e` faints where they stand: down on their back, held there, bleeding slower.
pub fn faint(world: &mut World, e: Entity) {
    if fainted(world, e) {
        return;
    }
    let order = world.get::<NpcBrain>(e).and_then(|b| b.order);
    let mut ent = world.entity_mut(e);
    // Whatever they were about is dropped where they fall.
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
    if let Some(mut inj) = ent.get_mut::<BodyInjuries>() {
        for z in BodyZone::ALL {
            inj.get_mut(z).bleeding *= STILL_BLEED;
        }
    }
    ent.insert(Fainted {
        lain: 0.0,
        bound: false,
        controller,
        active,
        order,
    });
    if let Some(p) = at(world, e)
        && let Some(mut b) = world.get_mut::<NpcBrain>(e)
    {
        b.order = Some(NpcOrder::Hold { at: p });
    }
    param(world, e, ANIM_DOWNED, 1.0);
    world.write_message(StoryEvent {
        kind: "fainted".into(),
        actor: Some(e),
        ..Default::default()
    });
    let near = hero(world)
        .and_then(|h| at(world, h))
        .zip(at(world, e))
        .is_some_and(|(a, b)| a.distance(b) <= 40.0);
    if near {
        let name = name_of(world, e);
        note(
            world,
            ToastKind::Bad,
            "heart",
            &format!("{name} has fainted"),
            "Bleeding still: bind the wound before it is too late.",
        );
    }
}

/// The wound bound (`by` whoever did): the bleeding stopped and the bandage on.
fn bound_up(world: &mut World, by: Entity, e: Entity) {
    stanch(world, e);
    param(world, e, BANDAGED_LEG, 1.0);
    if let Some(mut f) = world.get_mut::<Fainted>(e) {
        f.bound = true;
    }
    world.write_message(StoryEvent {
        kind: "bound_up".into(),
        actor: Some(by),
        target: Some(e),
        ..Default::default()
    });
}

/// They come round (`by` whoever gave them a drink, none if alone) with `to` of their health:
/// up off their back and their walking given back.
pub fn come_round(world: &mut World, by: Option<Entity>, e: Entity, to: f32) {
    let Some(f) = world.get::<Fainted>(e).copied() else {
        return;
    };
    restore(world, e, to);
    // First aid leaves them lying as they fell (`downed_back`): the get-up plays as `downed`
    // is let go.
    let mut ent = world.entity_mut(e);
    ent.remove::<Fainted>();
    if let Some(c) = f.controller {
        ent.insert(c);
    }
    if let (Some(was), Some(mut n)) = (f.active, ent.get_mut::<engine_npc::Npc>()) {
        n.active = was;
    }
    if let Some(mut b) = world.get_mut::<NpcBrain>(e)
        && matches!(b.order, Some(NpcOrder::Hold { .. }) | None)
    {
        b.order = f.order;
    }
    param(world, e, ANIM_DOWNED, 0.0);
    if let Some(by) = by {
        world.write_message(StoryEvent {
            kind: "tended".into(),
            actor: Some(by),
            target: Some(e),
            ..Default::default()
        });
    }
}

/// Where `helper` kneels to give `patient` `aid`, and which way they face (the tour's).
pub fn spot_for(world: &World, helper: Entity, patient: Entity, aid: Aid) -> Option<(DVec3, Vec3)> {
    kneel_spot(world, helper, patient, aid)
}

/// `e` cut in the right thigh, bleeding `bleed` (0..1), with `health` of their health left
/// (the tour's: as a blade or a bite leaves them).
pub fn wound(world: &mut World, e: Entity, health: f32, bleed: f32) {
    let mut inj = world.get::<BodyInjuries>(e).copied().unwrap_or_default();
    let z = inj.get_mut(BodyZone::ThighR);
    z.wound = z.wound.max(0.45);
    z.bleeding = z.bleeding.max(bleed);
    world.entity_mut(e).insert(inj);
    if let Some(mut v) = world.get_mut::<NpcVitals>(e) {
        v.health = v.max_health * health;
    }
    if let Some(mut v) = world.get_mut::<engine_rpg::Vitals>(e) {
        v.health = v.max_health * health;
    }
}

/// What the hero could bind with: a satchel (kept) or a bandage (used).
fn binding(world: &World, h: Entity) -> Option<&'static str> {
    let b = world.get::<Belongings>(h)?;
    if b.count(SATCHEL) > 0 {
        Some(SATCHEL)
    } else if b.count(BANDAGE) > 0 {
        Some(BANDAGE)
    } else {
        None
    }
}

/// What the hero could give to drink.
fn drink(world: &World, h: Entity) -> Option<&'static str> {
    let b = world.get::<Belongings>(h)?;
    DRINKS.into_iter().find(|d| b.count(d) > 0)
}

/// Takes one of `item` from the hero's pack.
fn use_one(world: &mut World, h: Entity, item: &str) {
    if let Some(mut b) = world.get_mut::<Belongings>(h)
        && let Some(i) = b
            .stacks
            .iter()
            .position(|s| s.item == item && s.worn.is_none())
    {
        b.stacks[i].count -= 1;
        if b.stacks[i].count == 0 {
            b.stacks.remove(i);
        }
        b.dirty = true;
    }
}

/// What `aid` the one fainted needs next: the wound bound while it bleeds, then a drink.
pub fn needs(world: &World, e: Entity) -> Option<Aid> {
    if fallen(world, e) {
        return Some(if bleeding(world, e) > 0.0 {
            Aid::Bind
        } else {
            Aid::Drink
        });
    }
    let f = world.get::<Fainted>(e)?;
    if !f.bound && bleeding(world, e) > 0.0 {
        Some(Aid::Bind)
    } else {
        Some(Aid::Drink)
    }
}

/// Whether anyone (the hero, a helper) is at `e` already.
fn seen_to(world: &mut World, e: Entity) -> bool {
    tending(world) == Some(e) || world.query::<&Tender>().iter(world).any(|t| t.patient == e)
}

/// What would stop the hero kneeling now.
fn busy(world: &World) -> bool {
    tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::bound::tying(world).is_some()
        || crate::escort::escorting(world).is_some()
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

/// The one fainted the hero could see to now, and how, its kneeling spot within
/// [`REACH_M`] (with what it takes in the pack).
pub fn reachable(world: &mut World, h: Entity) -> Option<(Entity, Aid)> {
    if busy(world) {
        return None;
    }
    let me = feet(world, h)?;
    let mut all: Vec<Entity> = world
        .query_filtered::<Entity, With<Fainted>>()
        .iter(world)
        .collect();
    let companions: Vec<Entity> = world
        .query_filtered::<Entity, With<engine_npc::companion::Companion>>()
        .iter(world)
        .collect();
    all.extend(companions.into_iter().filter(|e| fallen(world, *e)));
    let mut best: Option<(f64, Entity, Aid)> = None;
    for e in all {
        // A companion fallen in a fight lies as the dead do (NPC AI's `downed`), but isn't.
        if (crate::bodies::body(world, e) == Some("dead") && !fallen(world, e)) || seen_to(world, e)
        {
            continue;
        }
        let Some(aid) = needs(world, e) else { continue };
        let ok = match aid {
            Aid::Bind => binding(world, h).is_some(),
            Aid::Drink => drink(world, h).is_some(),
        };
        if !ok {
            continue;
        }
        let Some((spot, _)) = kneel_spot(world, h, e, aid) else {
            continue;
        };
        let d = (spot - me).with_y(0.0).length();
        if d <= REACH_M && (spot.y - me.y).abs() < 1.2 && best.is_none_or(|b| d < b.0) {
            best = Some((d, e, aid));
        }
    }
    best.map(|(_, e, a)| (e, a))
}

/// The hero kneels by `patient` for `aid`. False if they can't.
pub fn begin(world: &mut World, patient: Entity, aid: Aid) -> bool {
    let Some(h) = hero(world) else { return false };
    if busy(world) || !laid_low(world, patient) {
        return false;
    }
    let Some((spot, face)) = kneel_spot(world, h, patient, aid) else {
        return false;
    };
    if fallen(world, patient) {
        let _ = call_api(world, "npc.hold_down", json!({"who": patient.to_bits()}));
    }
    crate::flow::place_hero(world, h, spot, face);
    let (mine, theirs) = aid.triggers();
    trigger(world, h, mine);
    trigger(world, patient, theirs);
    world.insert_resource(Tending {
        patient,
        aid,
        t: 0.0,
        at: spot,
        done: false,
    });
    true
}

/// The hero at it: the moment, then up (`Update`).
fn tending_on(world: &mut World) {
    let Some(mut t) = world.get_resource::<Tending>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<Tending>();
        return;
    };
    let gone = world.get_entity(t.patient).is_err()
        || !laid_low(world, t.patient)
        || feet(world, h).is_none_or(|p| (p - t.at).with_y(0.0).length() > LEFT_M);
    if gone && !t.done {
        world.remove_resource::<Tending>();
        release(world, t.patient);
        return;
    }
    t.t += world.resource::<Time>().delta_secs();
    if !t.done && t.t >= t.aid.moment() {
        t.done = true;
        match t.aid {
            Aid::Bind => {
                if binding(world, h) == Some(BANDAGE) {
                    use_one(world, h, BANDAGE);
                }
                bound_up(world, h, t.patient);
                let name = name_of(world, t.patient);
                note(
                    world,
                    ToastKind::Good,
                    "heart",
                    &format!("{name}'s wound is bound"),
                    "The bleeding has stopped. Something to drink will bring them round.",
                );
            }
            Aid::Drink => {
                if drink(world, h) == Some("ale") {
                    use_one(world, h, "ale");
                }
            }
        }
    }
    if t.t >= t.aid.secs() {
        world.remove_resource::<Tending>();
        if t.aid == Aid::Drink && fainted(world, t.patient) {
            let p = t.patient;
            come_round(world, Some(h), p, UP_SHARE);
            say(
                world,
                p,
                Some(h),
                "",
                "I'd have bled out there. I won't forget this.",
            );
            let name = name_of(world, p);
            note(
                world,
                ToastKind::Good,
                "heart",
                &format!("{name} is on {} feet", their(world, p)),
                "They won't forget who saw to them.",
            );
        } else if fallen(world, t.patient) {
            let p = t.patient;
            if t.aid == Aid::Drink {
                let _ = call_api(
                    world,
                    "npc.revive",
                    json!({"who": p.to_bits(), "health": UP_SHARE}),
                );
                say(
                    world,
                    p,
                    Some(h),
                    "",
                    "Ugh... my thanks. I owe you that one.",
                );
            } else {
                release(world, p);
            }
        }
        return;
    }
    world.insert_resource(t);
}

/// Kneeling, the hero stays put (`FixedUpdate`, between the movement's intent and its acting).
fn steer(world: &mut World) {
    if !world.contains_resource::<Tending>() {
        return;
    }
    let Some(h) = hero(world) else { return };
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        i.direction = Vec3::ZERO;
        i.sprint = false;
        i.jump = false;
        i.crouch = false;
        i.dash_to = None;
        i.block = false;
        i.attack = None;
    }
}

/// Those bleeding and low faint (`Update`, now and then).
fn faint_now(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S * 0.5;
    let people: Vec<Entity> = world
        .query_filtered::<Entity, (With<crate::people::Person>, With<BodyInjuries>)>()
        .iter(world)
        .collect();
    for e in people {
        if could_faint(world, e) {
            faint(world, e);
        }
    }
}

/// The fainted lie on: dead of it, or come round alone once the bleeding stops (`Update`).
fn lying(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Fainted)> = world
        .query::<(Entity, &Fainted)>()
        .iter(world)
        .map(|(e, f)| (e, *f))
        .collect();
    for (e, mut f) in all {
        if crate::bodies::body(world, e) == Some("dead") || share(world, e) <= 0.0 {
            // Bled out: the body is the dead's now.
            world.entity_mut(e).remove::<Fainted>();
            continue;
        }
        f.lain += dt;
        if f.lain >= COME_ROUND_S && bleeding(world, e) <= 0.0 && !seen_to(world, e) {
            world.entity_mut(e).insert(f);
            come_round(world, None, e, WEAK_SHARE);
            say(world, e, None, "", "Where... what happened to me?");
            continue;
        }
        world.entity_mut(e).insert(f);
    }
}

/// Whether `helper` would see to `patient`: an outlaw their own, an honest soul anyone honest.
fn would_tend(world: &World, helper: Entity, patient: Entity) -> bool {
    crate::bound::outlaw(world, helper) == crate::bound::outlaw(world, patient)
        && !hurt_busy(world, helper)
}

/// Those awake who see one of their own lying fainted run to them (`Update`, now and then).
fn see_the_fainted(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S * 2.0;
    let lying: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<Fainted>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    for (c, cp) in lying {
        if crate::bodies::body(world, c) == Some("dead")
            || crate::bodies::hidden(world, c)
            || seen_to(world, c)
        {
            continue;
        }
        let folk: Vec<(Entity, DVec3)> = world
            .query_filtered::<(Entity, &Transform), With<crate::people::Person>>()
            .iter(world)
            .map(|(e, t)| (e, t.translation))
            .filter(|(e, p)| *e != c && p.distance(cp) <= SEEN_M)
            .collect();
        let point = cp + DVec3::Y * 0.3;
        let vis = crate::sneak::visibility({
            let (d, s, l) = crate::sneak::lux_at(world, point, c);
            d + s + l
        });
        let helper = folk.into_iter().find(|(f, _)| {
            crate::hearing::can_look(world, *f)
                && !fainted(world, *f)
                && crate::bodies::body(world, *f).is_none()
                && world.get::<Tender>(*f).is_none()
                && world.get::<engine_npc::companion::Companion>(*f).is_none()
                && world.get::<crate::bound::Freeing>(*f).is_none()
                && !crate::bound::bound(world, *f)
                && !crate::escort::marched(world, *f)
                && would_tend(world, *f, c)
                && crate::bodies::sees(world, *f, c, point, vis, SEEN_M / crate::bodies::FIND_M)
        });
        if let Some((f, _)) = helper {
            go_tend(world, f, c);
        }
    }
}

/// `helper` runs to kneel by `patient`.
pub(crate) fn go_tend(world: &mut World, helper: Entity, patient: Entity) {
    let aid = needs(world, patient).unwrap_or(Aid::Bind);
    let Some((spot, face)) = kneel_spot(world, helper, patient, aid) else {
        return;
    };
    let look = spot + face.as_dvec3();
    let errand = call_api(
        world,
        "npc.errand",
        json!({"who": helper.to_bits(), "task": "go_to", "at": [spot.x, spot.y, spot.z],
               "facing": [look.x, look.y, look.z], "run": true, "name": "rpg.tend"}),
    )
    .is_ok();
    if !errand && let Some(mut b) = world.get_mut::<NpcBrain>(helper) {
        b.order = Some(NpcOrder::MoveTo { at: spot });
    }
    let name = name_of(world, patient);
    let first = name.split(' ').next().unwrap_or("you").to_string();
    say(
        world,
        helper,
        Some(patient),
        "shout",
        &format!("{first}! Hold on, I've got you!"),
    );
    world.entity_mut(helper).insert(Tender {
        patient,
        aid: None,
        t: 0.0,
        done: false,
        errand,
    });
}

fn stop_tending(world: &mut World, helper: Entity, t: Tender) {
    world.entity_mut(helper).remove::<Tender>();
    if t.errand {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": helper.to_bits(), "off": true}),
        );
    }
    if let Some(mut b) = world.get_mut::<NpcBrain>(helper)
        && matches!(
            b.order,
            Some(NpcOrder::MoveTo { .. } | NpcOrder::Hold { .. })
        )
    {
        b.order = None;
    }
}

/// Starts `aid` by a helper at their spot: snapped to it, both clips on one frame.
fn kneel_to(world: &mut World, helper: Entity, patient: Entity, aid: Aid) {
    if let Some((spot, face)) = kneel_spot(world, helper, patient, aid) {
        if let Some(mut tr) = world.get_mut::<Transform>(helper) {
            tr.translation = spot;
            if let Some(q) = crate::alarm::facing_turn(face) {
                tr.rotation = q;
            }
        }
        if let Some(mut b) = world.get_mut::<NpcBrain>(helper) {
            b.order = Some(NpcOrder::Hold { at: spot });
        }
    }
    world
        .entity_mut(helper)
        .remove::<engine_npc::errands::Errand>();
    let (mine, theirs) = aid.triggers();
    trigger(world, helper, mine);
    trigger(world, patient, theirs);
}

/// Helpers get there, bind the wound, give water and get them up (`Update`).
fn tenders(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Tender)> = world
        .query::<(Entity, &Tender)>()
        .iter(world)
        .map(|(e, t)| (e, *t))
        .collect();
    for (f, mut t) in all {
        t.t += dt;
        let gone = !fainted(world, t.patient)
            || crate::bodies::body(world, t.patient) == Some("dead")
            || crate::bodies::carrying(world) == Some(t.patient)
            || crate::bodies::body(world, f).is_some()
            || engine_rpg::takedowns::senseless(world, f);
        if gone || (t.aid.is_none() && t.t > GIVE_UP_S) {
            stop_tending(world, f, t);
            continue;
        }
        match t.aid {
            None => {
                let need = needs(world, t.patient).unwrap_or(Aid::Bind);
                let (Some(me), Some((spot, _))) =
                    (feet(world, f), kneel_spot(world, f, t.patient, need))
                else {
                    stop_tending(world, f, t);
                    continue;
                };
                let off = (spot - me).with_y(0.0).length();
                let walking = world
                    .get::<engine_npc::errands::Errand>(f)
                    .is_some_and(|e| e.name == "rpg.tend");
                if off <= 0.6 || (off <= 1.4 && !walking) {
                    kneel_to(world, f, t.patient, need);
                    t.aid = Some(need);
                    t.t = 0.0;
                    t.done = false;
                }
            }
            Some(aid) => {
                if !t.done && t.t >= aid.moment() {
                    t.done = true;
                    if aid == Aid::Bind {
                        bound_up(world, f, t.patient);
                    }
                }
                if t.t >= aid.secs() {
                    if aid == Aid::Bind {
                        // On round to the head for the water.
                        kneel_to(world, f, t.patient, Aid::Drink);
                        t.aid = Some(Aid::Drink);
                        t.t = 0.0;
                        t.done = false;
                    } else {
                        let p = t.patient;
                        stop_tending(world, f, t);
                        come_round(world, Some(f), p, UP_SHARE);
                        say(
                            world,
                            f,
                            Some(p),
                            "",
                            "Easy now. Lean on me if you need to.",
                        );
                        say(
                            world,
                            p,
                            Some(f),
                            "",
                            "Thank you. I thought I was done for.",
                        );
                        continue;
                    }
                }
            }
        }
        world.entity_mut(f).insert(t);
    }
}

/// The prompts: "Bind X's wound" at the thigh, "Give X a drink" at the head (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let now = reachable(world, h);
    for aid in [Aid::Bind, Aid::Drink] {
        let patient = now.filter(|n| n.1 == aid).map(|n| n.0);
        let verb = patient.map(|p| {
            let name = name_of(world, p);
            match aid {
                Aid::Bind => format!("Bind {name}'s wound"),
                Aid::Drink => format!("Give {name} a drink"),
            }
        });
        let spot = patient.and_then(|p| {
            let (root, f) = frame(world, p)?;
            let local = match aid {
                // Over the thigh, and over the head.
                Aid::Bind => Vec3::new(0.0, 0.35, -0.4),
                Aid::Drink => Vec3::new(0.0, 0.35, 0.75),
            };
            Some(in_frame(root, f, local))
        });
        prompt(world, TendPrompt { aid, patient }, verb, spot);
    }
}

/// Keeps one prompt where it should be, saying what it should.
fn prompt(world: &mut World, now: TendPrompt, verb: Option<String>, spot: Option<DVec3>) {
    let found = {
        let mut q = world.query::<(Entity, &TendPrompt)>();
        q.iter(world)
            .find(|(_, r)| r.aid == now.aid)
            .map(|(e, r)| (e, *r))
    };
    let label = match now.aid {
        Aid::Bind => "bind the wound",
        Aid::Drink => "give a drink",
    };
    let blank = TendPrompt {
        aid: now.aid,
        patient: None,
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
    if now != was {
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
    for u in uses {
        let Some(p) = world.get::<TendPrompt>(u.target).copied() else {
            continue;
        };
        if let Some(e) = p.patient {
            begin(world, e, p.aid);
        }
    }
}

/// What the tour logs of the fainted.
pub fn summary(world: &mut World) -> String {
    let all: Vec<(Entity, Fainted)> = world
        .query::<(Entity, &Fainted)>()
        .iter(world)
        .map(|(e, f)| (e, *f))
        .collect();
    let mut out: Vec<String> = all
        .into_iter()
        .map(|(e, f)| {
            format!(
                "{} fainted {:.1}s, health {:.2}, bleeding {:.2}{}",
                name_of(world, e),
                f.lain,
                share(world, e),
                bleeding(world, e),
                if f.bound { ", bound" } else { "" }
            )
        })
        .collect();
    let helpers: Vec<(Entity, Tender)> = world
        .query::<(Entity, &Tender)>()
        .iter(world)
        .map(|(e, t)| (e, *t))
        .collect();
    for (f, t) in helpers {
        out.push(format!(
            "{} tending {} ({:?}, {:.1}s)",
            name_of(world, f),
            name_of(world, t.patient),
            t.aid,
            t.t
        ));
    }
    if let Some(t) = world.get_resource::<Tending>() {
        out.push(format!("hero {:?} {:.1}s", t.aid, t.t));
    }
    out.join("; ")
}

/// The game's held bodies stay where it holds them: the fainted, the tied and the cowed are
/// told to the residents' days as the NPC module's sleepers are (held where they lie, no walk
/// of their day), once the NPC module has made its list for the step (`FixedUpdate`, after
/// `NpcSet::Prepare`). Without it a resident whose fighter mind the game puts to rest
/// (`Npc::active` off) is walked off on their day where they lie.
pub(crate) fn keep_still(world: &mut World) {
    let mut held: Vec<(Entity, bool)> = world
        .query_filtered::<Entity, With<Fainted>>()
        .iter(world)
        .map(|e| (e, true))
        .collect();
    held.extend(
        world
            .query_filtered::<Entity, Or<(With<crate::bound::Bound>, With<crate::threaten::Cowed>)>>()
            .iter(world)
            .map(|e| (e, false)),
    );
    if held.is_empty() {
        return;
    }
    let Some(mut sleepers) = world.get_resource_mut::<engine_npc::minds::Sleepers>() else {
        return;
    };
    for (e, asleep) in held {
        if !sleepers.holds(e) {
            sleepers.out.push((e, asleep));
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(FixedUpdate, keep_still.after(engine_npc::NpcSet::Prepare));
    app.add_systems(
        Update,
        (
            faint_now,
            offer,
            use_prompts,
            tending_on,
            lying,
            see_the_fainted,
            tenders,
        )
            .chain(),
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
        crate::bound::register(&mut app);
        register(&mut app);
        let people = crate::people::records(&mut app.world);
        app.world.insert_resource(people);
        app
    }

    /// `id` standing at `at` (facing −Z) with a fifth of their health and a cut thigh bleeding.
    fn bitten(app: &mut App, name: &str, id: &str, at: DVec3) -> Entity {
        let mut inj = BodyInjuries::default();
        inj.get_mut(BodyZone::ThighR).bleeding = 0.6;
        let mut v = engine_rpg::Vitals::default();
        v.health = v.max_health * 0.2;
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(at),
                v,
                inj,
                engine_npc::NpcBrain::default(),
                crate::people::Person { id: id.into() },
            ))
            .id()
    }

    fn hero_at(app: &mut App, feet: DVec3, kit: &[(&str, u32)]) -> Entity {
        let mut b = Belongings::default();
        for (item, n) in kit {
            b.stacks.push(Stack::new(item, *n));
        }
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

    fn root(app: &App, e: Entity) -> DVec3 {
        app.world.get::<Transform>(e).unwrap().translation
    }

    fn downed(app: &App, e: Entity) -> f32 {
        app.world
            .get::<AnimationParams>(e)
            .map_or(0.0, |p| p.get(ANIM_DOWNED))
    }

    /// The fainted (and the tied, and the cowed) are held where they lie by the residents'
    /// days, as the NPC module's sleepers are.
    #[test]
    fn the_fainted_are_held_from_their_day() {
        let mut app = app();
        app.world
            .insert_resource(engine_npc::minds::Sleepers::default());
        let v = bitten(&mut app, "Tobb Lowe", "tobb", DVec3::ZERO);
        let w = bitten(&mut app, "Lark Marsh", "lark", DVec3::X * 4.0);
        faint(&mut app.world, v);
        keep_still(&mut app.world);
        let s = app.world.resource::<engine_npc::minds::Sleepers>();
        assert!(s.asleep(v));
        assert!(!s.holds(w));
    }

    /// Runs `n` frames, and what the story was told meanwhile.
    fn run(app: &mut App, n: usize, cursor: &mut MessageCursor<StoryEvent>) -> Vec<StoryEvent> {
        let mut out = Vec::new();
        for _ in 0..n {
            app.update();
            let m = app.world.resource::<Messages<StoryEvent>>();
            out.extend(cursor.read(m).cloned());
        }
        out
    }

    fn told(events: &[StoryEvent], kind: &str, actor: Option<Entity>, target: Entity) -> bool {
        events.iter().any(|s| {
            s.kind == kind && (actor.is_none() || s.actor == actor) && s.target == Some(target)
        })
    }

    fn frames(secs: f32) -> usize {
        (secs / 0.05) as usize + 2
    }

    /// Bleeding with a fifth of her health she goes down on her back; the hero binds the
    /// thigh (a bandage gone, the bleeding stopped, the linen left on) and gives her the
    /// waterskin (kept): she comes round with near half her health and gets up where she lay.
    #[test]
    fn one_bled_white_faints_is_bound_up_and_brought_round_with_a_drink() {
        let mut app = app();
        let mut seen = MessageCursor::<StoryEvent>::default();
        let v = bitten(&mut app, "Wenna Kell", "wenna", DVec3::ZERO);
        let events = run(&mut app, 3, &mut seen);
        assert!(fainted(&app.world, v));
        assert_eq!(downed(&app, v), 1.0);
        assert!((bleeding(&app.world, v) - 0.6 * STILL_BLEED).abs() < 1e-4);
        assert!(
            events
                .iter()
                .any(|s| s.kind == "fainted" && s.actor == Some(v))
        );
        // Nothing in the pack to bind it with: no prompt.
        let h = hero_at(&mut app, DVec3::new(0.6, 0.0, 0.3), &[("waterskin", 1)]);
        app.update();
        assert_eq!(reachable(&mut app.world, h), None);
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .stacks
            .push(Stack::new(BANDAGE, 1));
        assert_eq!(reachable(&mut app.world, h), Some((v, Aid::Bind)));
        assert!(begin(&mut app.world, v, Aid::Bind));
        assert_eq!(tending(&app.world), Some(v));
        // Tended where she lies (no slide), the hero at the thigh.
        let lies = DVec3::ZERO;
        assert!(root(&app, v).distance(lies) < 1e-3, "{}", root(&app, v));
        let at = in_frame(lies, Vec3::NEG_Z, clip::BINDER_AT_DOWNED);
        let feet = root(&app, h) - DVec3::Y * 0.95;
        assert!(feet.distance(at) < 1e-3, "{feet} {at}");
        app.update_n(frames(clip::BOUND_AT) - 4);
        assert!(bleeding(&app.world, v) > 0.0, "not before the knot");
        let events = run(&mut app, 6, &mut seen);
        assert_eq!(bleeding(&app.world, v), 0.0);
        assert_eq!(
            app.world
                .get::<AnimationParams>(v)
                .unwrap()
                .get(BANDAGED_LEG),
            1.0
        );
        assert_eq!(app.world.get::<Belongings>(h).unwrap().count(BANDAGE), 0);
        assert!(told(&events, "bound_up", Some(h), v));
        app.update_n(frames(clip::BIND_LEG_SECS - clip::BOUND_AT));
        assert_eq!(tending(&app.world), None);
        assert!(fainted(&app.world, v), "still out");
        assert_eq!(reachable(&mut app.world, h), Some((v, Aid::Drink)));
        assert!(begin(&mut app.world, v, Aid::Drink));
        let events = run(&mut app, frames(clip::DRINK_SECS), &mut seen);
        assert!(!fainted(&app.world, v));
        assert!(share(&app.world, v) >= UP_SHARE - 1e-4);
        assert_eq!(downed(&app, v), 0.0);
        assert!(
            root(&app, v).distance(DVec3::ZERO) < 1e-3,
            "got up where she lay"
        );
        assert_eq!(
            app.world.get::<Belongings>(h).unwrap().count("waterskin"),
            1
        );
        assert!(told(&events, "tended", Some(h), v));
    }

    /// A companion down in a fight (not fainted, NPC AI's essential one) is given water where
    /// she lies.
    #[test]
    fn a_fallen_companion_is_given_water() {
        let mut app = app();
        let v = app
            .world
            .spawn((
                Name::new("Vessa Thorn"),
                Transform::from_translation(DVec3::ZERO),
                NpcVitals {
                    downed: true,
                    ..Default::default()
                },
                engine_npc::companion::Companion {
                    essential: true,
                    ..Default::default()
                },
            ))
            .id();
        let h = hero_at(&mut app, DVec3::new(4.0, 0.0, 0.0), &[("waterskin", 1)]);
        app.update();
        assert!(fallen(&app.world, v));
        assert_eq!(reachable(&mut app.world, h), None, "too far");
        let (spot, _) = kneel_spot(&app.world, h, v, Aid::Drink).unwrap();
        app.world.get_mut::<Transform>(h).unwrap().translation = spot + DVec3::Y * 0.95;
        assert_eq!(reachable(&mut app.world, h), Some((v, Aid::Drink)));
        assert!(begin(&mut app.world, v, Aid::Drink));
        assert_eq!(tending(&app.world), Some(v));
    }

    /// One of her own sees her down, runs to her, binds the thigh and gives her water.
    #[test]
    fn their_own_kneel_by_them_bind_the_wound_and_bring_them_round() {
        let mut app = app();
        let mut seen = MessageCursor::<StoryEvent>::default();
        let v = bitten(&mut app, "Wenna Kell", "wenna", DVec3::ZERO);
        app.update_n(3);
        let hild = app
            .world
            .spawn((
                Name::new("Hild Saddler"),
                Transform::from_translation(DVec3::new(6.0, 0.0, 0.0)),
                crate::people::Person { id: "hild".into() },
                engine_npc::NpcBrain::default(),
            ))
            .id();
        assert!(would_tend(&app.world, hild, v));
        go_tend(&mut app.world, hild, v);
        assert!(seen_to(&mut app.world, v));
        // Walked there (the test has no legs for her).
        let (spot, _) = kneel_spot(&app.world, hild, v, Aid::Bind).unwrap();
        app.world.get_mut::<Transform>(hild).unwrap().translation = spot;
        app.update_n(2);
        assert_eq!(app.world.get::<Tender>(hild).unwrap().aid, Some(Aid::Bind));
        let events = run(&mut app, frames(clip::BIND_LEG_SECS), &mut seen);
        assert!(told(&events, "bound_up", Some(hild), v));
        assert_eq!(bleeding(&app.world, v), 0.0);
        assert_eq!(app.world.get::<Tender>(hild).unwrap().aid, Some(Aid::Drink));
        let (head, _) = kneel_spot(&app.world, hild, v, Aid::Drink).unwrap();
        assert!(root(&app, hild).distance(head) < 1e-3, "round at the head");
        let events = run(&mut app, frames(clip::DRINK_SECS), &mut seen);
        assert!(!fainted(&app.world, v));
        assert!(app.world.get::<Tender>(hild).is_none());
        assert!(told(&events, "tended", Some(hild), v));
    }

    /// Left lying, she comes round alone once the bleeding has stopped, weak; one who bleeds
    /// to nothing is the dead's.
    #[test]
    fn left_alone_they_come_round_or_bleed_out() {
        let mut app = app();
        let v = bitten(&mut app, "Wenna Kell", "wenna", DVec3::ZERO);
        let tam = bitten(&mut app, "Tam Kell", "tam", DVec3::new(5.0, 0.0, 0.0));
        app.update_n(3);
        assert!(fainted(&app.world, v) && fainted(&app.world, tam));
        app.world.get_mut::<Fainted>(v).unwrap().lain = COME_ROUND_S - 0.5;
        app.update_n(20);
        assert!(fainted(&app.world, v), "not while it bleeds");
        stanch(&mut app.world, v);
        app.update_n(3);
        assert!(!fainted(&app.world, v));
        assert!(share(&app.world, v) >= WEAK_SHARE - 1e-4);
        assert_eq!(downed(&app, v), 0.0);
        app.world.get_mut::<engine_rpg::Vitals>(tam).unwrap().health = 0.0;
        app.update_n(2);
        assert!(!fainted(&app.world, tam));
        assert_eq!(crate::bodies::body(&app.world, tam), Some("dead"));
    }
}
