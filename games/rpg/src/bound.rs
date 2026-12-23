//! Bound and brought in (the wiki's Crime: "Bounties"; Thievery: the bounty hunter; its
//! Stealth: "take your rope"; Titles: "leaving the guards tied up in a neat row").
//!
//! * **Tied.** E at the hips of someone lying out cold on their face (knocked out from behind,
//!   or rolled over, turn_over.rs) with a length of cord on you: "Tie Rook's wrists". The hero
//!   kneels at their right hip ([`clip::TIER_AT`], turned [`clip::TIE_TURN`]), draws their
//!   wrists up behind the back and winds the cord round them (`tie_wrists` and `wrists_tied`,
//!   [`clip::TIE_SECS`]); the knot is pulled tight at [`clip::BOUND_TIGHT_AT`] and they are
//!   [`Bound`]. A cord goes from the pack; with none, a coil of rope is cut into
//!   [`CORDS_IN_A_COIL`] and one used. Walking off before the knot leaves them untied.
//! * **Coming to tied.** They come to where they lie and lie on, tied face down (the
//!   animation's `tied_face_down`; takedown.rs leaves them be), and shout for help every
//!   [`CRY_S`], heard [`CRY_M`] round. Left [`WORK_FREE_H`] game hours, they work the knot
//!   loose and get up.
//! * **Cut free.** Anyone awake who sees one of their own lying tied (an outlaw for an
//!   outlaw, an honest soul for anyone honest) goes to them, kneels and cuts the cord
//!   ([`FREE_S`]); one found out cold is untied and shaken awake (bodies.rs). An honest soul who
//!   finds an outlaw tied leaves them be: "Serves you right."
//! * **Carried in.** One tied can be carried on the shoulder awake (bodies.rs), wriggling in
//!   vain. Carrying one tied, or a body, by one of the watch: "Hand Rook over to the watch". A
//!   bounty on the board that names them (a notice's `heads`, [`head_price`]) is paid there and
//!   then, more for them alive, each head once ([`HeadsPaid`]): the living are stood up and
//!   walked to Halfbell's lockup with the cord on (blame.rs), the dead taken off your hands
//!   (the bearers come, bearers.rs). Hand over someone nobody wants and the watch wants to know
//!   why: "What has Wenna Kell done to you?" (a crime, them its witness), and cuts them free.
//! * **Seen tying.** Anyone awake who sees the hero tying someone who isn't an outlaw cries out
//!   ("Let go of her!"): a crime (`kidnapping`), them its witness.
//!
//! * **Marched.** One tied and awake can be hauled up and walked in by the arm instead
//!   (escort.rs).
//!
//! Story events `bound` (actor the hero, target them), `cut_free` (actor whoever cut the cord,
//! none if they worked free, target them) and `bounty_head` (actor the hero, target them, item
//! `alive` or `dead`, amount the chits). As Red Dead Redemption's hog-tied bounties carried in
//! over the shoulder, and Kingdom Come's outlaws brought to the bailiff.

use std::collections::BTreeSet;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger, Ragdoll};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::CharacterController;
use engine::world::{NoiseEvent, SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_anim::tie::WRISTS_BOUND;
use engine_npc::{NpcBrain, NpcOrder};
use engine_rpg::{Belongings, Stack};
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::flow::hero;

/// What a pair of wrists is tied with.
pub const CORD: &str = "cord";
/// What a coil is cut into, with none: a coil of rope makes this many cords.
pub const COILS: [&str; 2] = ["coil_of_rope", "rope"];
pub const CORDS_IN_A_COIL: u32 = 6;
/// The hero gets this near a body's hips (m) to tie it.
pub const REACH_M: f64 = 1.6;
/// Walking this far from where the kneel began (m) before the knot leaves them untied.
const LEFT_M: f64 = 0.9;
/// Anyone awake who sees the hero tying someone this far in good light (m, less in the dark)
/// cries out.
pub const SEEN_M: f64 = 14.0;
/// One tied and awake shouts for help this often (s), heard this far (m).
pub const CRY_S: f32 = 14.0;
pub const CRY_M: f32 = 28.0;
/// Left alone this long tied and awake (game hours), they work free.
pub const WORK_FREE_H: f64 = 4.0;
/// Kneeling beside one tied this long cuts them free (s); one not reached in this long is
/// given up on.
pub const FREE_S: f32 = 4.0;
const FREE_GIVE_UP_S: f32 = 45.0;
/// One of the watch this near the hero (m) takes what is on the hero's shoulder.
pub const HAND_M: f64 = 4.0;
/// How often the tied and those who see them are looked to (s).
const EVERY_S: f32 = 0.5;

/// Someone lying with their wrists tied: since when, whether awake yet, how they lie, and what
/// was put by to hold them there (given back when they are cut free).
#[derive(Component, Debug, Clone, Copy)]
pub struct Bound {
    /// The game hour the knot was pulled tight.
    pub since_h: f64,
    /// The game hour they came to (tied), if they have.
    pub awake_h: Option<f64>,
    /// Face down (else on their side, put down off the shoulder).
    pub face_down: bool,
    /// On their feet, tied (hauled up, escort.rs).
    pub up: bool,
    cry: f32,
    cries: u32,
    controller: Option<CharacterController>,
    active: Option<bool>,
    order: Option<NpcOrder>,
}

/// The hero tying someone's wrists.
#[derive(Resource, Debug, Clone)]
pub struct Tying {
    pub body: Entity,
    pub t: f32,
    /// Where the hero knelt (feet).
    at: DVec3,
    tied: bool,
    cried: bool,
}

/// Someone going to cut one tied free: who, how long beside them, how long at it.
#[derive(Component, Debug, Clone, Copy)]
pub struct Freeing {
    pub captive: Entity,
    beside: f32,
    t: f32,
    errand: bool,
}

/// One the hero is handing to the watch, as they are put down.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Handing {
    pub captive: Entity,
    pub watch: Entity,
    t: f32,
}

/// The heads the watch has paid for, by who they were (kept in saves): each once.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadsPaid {
    pub paid: BTreeSet<String>,
}

/// A prompt: at the hips of the body the hero can tie (`watch` none), or at the one of the
/// watch who would take what is on the hero's shoulder (`body` the one carried).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct BoundPrompt {
    hand: bool,
    body: Option<Entity>,
    watch: Option<Entity>,
}

/// Whether `e` lies tied.
pub fn bound(world: &World, e: Entity) -> bool {
    world.get::<Bound>(e).is_some()
}

/// Whether `e` stands tied (hauled up, escort.rs).
pub fn standing(world: &World, e: Entity) -> bool {
    world.get::<Bound>(e).is_some_and(|b| b.up)
}

/// Whether `e` lies tied (to be lifted, carried, found).
pub fn lying_tied(world: &World, e: Entity) -> bool {
    world.get::<Bound>(e).is_some_and(|b| !b.up)
}

/// One tied is on their feet now (hauled up, escort.rs).
pub(crate) fn stand(world: &mut World, e: Entity) {
    if let Some(mut b) = world.get_mut::<Bound>(e) {
        b.up = true;
        b.face_down = false;
    }
}

/// One tied lies on their face now (rolled onto it to be hauled up, escort.rs).
pub(crate) fn lay_face_down(world: &mut World, e: Entity) {
    if let Some(mut b) = world.get_mut::<Bound>(e) {
        b.up = false;
        b.face_down = true;
    }
}

/// The body the hero is tying.
pub fn tying(world: &World) -> Option<Entity> {
    world.get_resource::<Tying>().map(|t| t.body)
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

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn at(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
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

/// "her", "him" or "them", by the body's look.
pub(crate) fn them(world: &World, e: Entity) -> &'static str {
    let def = world.get::<crate::people::Person>(e).and_then(|p| {
        world
            .get_resource::<crate::people::People>()
            .and_then(|people| people.0.get(&p.id).cloned())
    });
    match def.and_then(|d| d.look.sex) {
        Some(s) if s < 0.5 => "her",
        Some(_) => "him",
        None => "them",
    }
}

/// Whether `e` is an outlaw: a robber by their outlook or faction, or by their person record.
pub fn outlaw(world: &World, e: Entity) -> bool {
    if world
        .get::<engine_rpg::Opinion>(e)
        .is_some_and(|o| o.outlook == "bandits" || o.faction == "bandit" || o.faction == "outlaw")
    {
        return true;
    }
    let def = world.get::<crate::people::Person>(e).and_then(|p| {
        world
            .get_resource::<crate::people::People>()
            .and_then(|people| people.0.get(&p.id).cloned())
    });
    def.is_some_and(|d| d.faction == "bandit" || d.faction == "outlaw")
}

/// Who `e` is to the bounty board: their person record's id, else their name.
fn head_key(world: &World, e: Entity) -> String {
    match world.get::<crate::people::Person>(e) {
        Some(p) => p.id.clone(),
        None => format!("name.{}", name_of(world, e)),
    }
}

/// Whether a notice's `who` names `e`: their person id, or `faction.<f>` for their faction
/// (an outlaw's is `faction.bandit`).
fn names(world: &World, who: &str, e: Entity) -> bool {
    if let Some(p) = world.get::<crate::people::Person>(e)
        && p.id == who
    {
        return true;
    }
    let Some(f) = who.strip_prefix("faction.") else {
        return false;
    };
    let def_faction = world.get::<crate::people::Person>(e).and_then(|p| {
        world
            .get_resource::<crate::people::People>()
            .and_then(|people| people.0.get(&p.id).map(|d| d.faction.clone()))
    });
    def_faction.as_deref() == Some(f)
        || world
            .get::<engine_rpg::Opinion>(e)
            .is_some_and(|o| o.faction == f)
        || (f == "bandit" && outlaw(world, e))
}

/// What the board offers for `e` brought in (`alive` or dead), and the notice that offers
/// it: the best of the bounties naming them, a named head before a faction's. None if nobody
/// wants them, or they were paid for already.
pub fn head_price(world: &World, e: Entity, alive: bool) -> Option<(u32, String)> {
    let key = head_key(world, e);
    if world
        .get_resource::<HeadsPaid>()
        .is_some_and(|p| p.paid.contains(&key))
    {
        return None;
    }
    let mut best: Option<(bool, u32, String)> = None;
    for n in crate::notices::all_notices(world) {
        if n.sort != "bounty" {
            continue;
        }
        for h in &n.heads {
            if !names(world, &h.who, e) {
                continue;
            }
            let pay = if alive { h.alive } else { h.dead };
            let named = !h.who.starts_with("faction.");
            if best.as_ref().is_none_or(|b| (named, pay) > (b.0, b.1)) {
                best = Some((named, pay, n.title.clone()));
            }
        }
    }
    best.map(|(_, pay, title)| (pay, title))
}

/// What would stop the hero kneeling now.
fn busy(world: &World) -> bool {
    tying(world).is_some()
        || crate::frisk::frisking(world).is_some()
        || crate::strip::stripping(world).is_some()
        || crate::bodies::carrying(world).is_some()
        || crate::bodies::putting_away(world)
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::turn_over::rolling(world)
        || crate::takedown::busy(world)
        || crate::above::busy(world)
        || crate::bell::busy(world)
}

/// Whether `body` lies on its face: knocked out from behind, rolled over, or let go after a
/// drag.
pub fn on_face(world: &World, body: Entity) -> bool {
    crate::drag::face_down(world, body)
        || world
            .get::<crate::takedown::TakenDown>(body)
            .is_some_and(|t| t.lying && t.how == engine_rpg::takedowns::How::Knockout)
}

/// What the hero ties wrists with: a cord, else a coil to cut.
pub fn has_cord(world: &World, h: Entity) -> bool {
    world.get::<Belongings>(h).is_some_and(|b| {
        b.stacks
            .iter()
            .any(|s| s.item == CORD || COILS.contains(&s.item.as_str()))
    })
}

/// Uses a cord from the hero's pack (a coil cut into cords if there is none). Whether there
/// was one.
fn use_cord(world: &mut World, h: Entity) -> bool {
    let Some(mut b) = world.get_mut::<Belongings>(h) else {
        return false;
    };
    let pos = b
        .stacks
        .iter()
        .position(|s| s.item == CORD && s.worn.is_none())
        .or_else(|| {
            let coil = b
                .stacks
                .iter()
                .position(|s| COILS.contains(&s.item.as_str()) && s.worn.is_none())?;
            let stolen = b.stacks[coil].stolen_from.clone();
            b.stacks[coil].count -= 1;
            if b.stacks[coil].count == 0 {
                b.stacks.remove(coil);
            }
            b.stacks.push(Stack {
                stolen_from: stolen,
                ..Stack::new(CORD, CORDS_IN_A_COIL)
            });
            Some(b.stacks.len() - 1)
        });
    let Some(i) = pos else { return false };
    b.stacks[i].count -= 1;
    if b.stacks[i].count == 0 {
        b.stacks.remove(i);
    }
    b.dirty = true;
    true
}

/// Whether `body` can be tied now: one of the people, out cold (not dead), on their face, not
/// tied already, not hidden, carried, dragged or borne.
pub fn tieable(world: &World, body: Entity) -> bool {
    crate::bodies::body(world, body) == Some("out_cold")
        && !bound(world, body)
        && on_face(world, body)
        && !crate::bodies::hidden(world, body)
        && crate::bodies::carrying(world) != Some(body)
        && crate::drag::dragging(world) != Some(body)
        && !crate::bearers::borne(world, body)
        && world.get::<crate::frisk::OnBack>(body).is_none()
        && world.get::<engine_npc::Animal>(body).is_none()
        && world.get::<crate::Hero>(body).is_none()
        && (world.get::<crate::people::Person>(body).is_some()
            || world.get::<NpcBrain>(body).is_some())
}

/// The nearest body the hero can tie, its hips within [`REACH_M`] (with a cord to do it).
pub fn reachable(world: &mut World, h: Entity) -> Option<Entity> {
    if !has_cord(world, h) {
        return None;
    }
    let me = feet(world, h)?;
    let all: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<crate::people::Person>, With<NpcBrain>)>>()
        .iter(world)
        .collect();
    all.into_iter()
        .filter(|&e| e != h && tieable(world, e))
        .filter_map(|e| {
            let p = crate::frisk::hips(world, e)?;
            let d = (p - me).with_y(0.0).length();
            (d <= REACH_M && (p.y - me.y).abs() < 1.2).then_some((d, e))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

/// The hero kneels at `body`'s right hip and starts tying its wrists. False if it can't be.
pub fn begin(world: &mut World, body: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    if busy(world) || !tieable(world, body) || !has_cord(world, h) {
        return false;
    }
    let Some(t) = world.get::<Transform>(body).copied() else {
        return false;
    };
    // The body's frame flat (its head along −Z), the captor at its right hip, turned.
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let turn = Quat::from_rotation_arc(Vec3::NEG_Z, f);
    let k = crate::takedown::scale(world, h);
    let at = t.translation + (turn * (clip::TIER_AT * k)).as_dvec3();
    let face = turn * Quat::from_rotation_y(clip::TIE_TURN.to_radians()) * Vec3::NEG_Z;
    crate::flow::place_hero(world, h, DVec3::new(at.x, t.translation.y, at.z), face);
    trigger(world, h, clip::TIE_WRISTS);
    trigger(world, body, clip::WRISTS_TIED);
    world.insert_resource(Tying {
        body,
        t: 0.0,
        at,
        tied: false,
        cried: false,
    });
    true
}

/// The knot pulled tight on `body`: tied, held where they lie (their walking put by), a cord
/// gone from the hero's pack.
pub fn tie(world: &mut World, h: Option<Entity>, body: Entity) {
    if bound(world, body) {
        return;
    }
    if let Some(h) = h {
        use_cord(world, h);
    }
    let face_down = on_face(world, body);
    let now = hours(world);
    let order = world
        .get::<crate::takedown::TakenDown>(body)
        .and_then(|t| t.order);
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
    e.insert(Bound {
        since_h: now,
        awake_h: None,
        face_down,
        up: false,
        cry: 2.0,
        cries: 0,
        controller,
        active,
        order,
    });
    param(world, body, WRISTS_BOUND, 1.0);
    world.write_message(StoryEvent {
        kind: "bound".into(),
        actor: h,
        target: Some(body),
        ..Default::default()
    });
    if h.is_some() {
        let name = name_of(world, body);
        let wanted = head_price(world, body, true)
            .map(|(pay, _)| format!("Wanted: {pay} chits brought in alive."))
            .unwrap_or_else(|| "Nobody's offering a bounty on them.".into());
        note(
            world,
            ToastKind::Info,
            "rope",
            &format!("{name} is tied"),
            &wanted,
        );
    }
}

/// One tied comes to (takedown.rs): they lie on, tied, and will shout.
pub(crate) fn came_to(world: &mut World, e: Entity) {
    let now = hours(world);
    if let Some(mut b) = world.get_mut::<Bound>(e) {
        b.awake_h = Some(now);
        b.cry = 1.5;
    }
}

/// `finder` has come to one found tied and out cold (bodies.rs): cut free and shaken awake if
/// they would, else left so.
pub(crate) fn found_tied(world: &mut World, finder: Entity, e: Entity) {
    if would_free(world, finder, e) {
        cut_free(world, Some(finder), e);
        engine_rpg::potions::rouse(world, e, "out_cold");
        say(world, finder, Some(e), "", "Who did this to you?");
        crate::watch::watchful(world, e, "assault");
    } else {
        say(world, finder, Some(e), "", "Serves you right.");
    }
}

/// One tied, put down off the shoulder: they lie on their side now.
pub(crate) fn laid_on_side(world: &mut World, e: Entity) {
    if let Some(mut b) = world.get_mut::<Bound>(e) {
        b.face_down = false;
    }
}

/// Whether `e` lies tied on its face (lifted as one on its face is).
pub fn lies_on_face(world: &World, e: Entity) -> bool {
    world.get::<Bound>(e).is_some_and(|b| b.face_down)
}

/// Cuts `e` free (`by` whoever did; none if they worked free): the cord off, their walking
/// given back, and up if they are awake.
pub fn cut_free(world: &mut World, by: Option<Entity>, e: Entity) {
    let Some(b) = world.get::<Bound>(e).copied() else {
        return;
    };
    crate::escort::released(world, e);
    param(world, e, WRISTS_BOUND, 0.0);
    let mut ent = world.entity_mut(e);
    ent.remove::<Bound>();
    if let Some(c) = b.controller {
        ent.insert(c);
    }
    if let (Some(was), Some(mut n)) = (b.active, ent.get_mut::<engine_npc::Npc>()) {
        n.active = was;
    }
    let awake = crate::bodies::body(world, e).is_none();
    if awake {
        if !b.up {
            crate::takedown::get_up(world, e, b.face_down);
        }
        if let Some(mut brain) = world.get_mut::<NpcBrain>(e)
            && matches!(brain.order, Some(NpcOrder::Hold { .. }) | None)
        {
            brain.order = b.order;
        }
    }
    world.write_message(StoryEvent {
        kind: "cut_free".into(),
        actor: by,
        target: Some(e),
        ..Default::default()
    });
}

/// One standing tied runs for it (escort.rs): their walking given back, the cord still on.
pub(crate) fn slip(world: &mut World, e: Entity) {
    let Some(b) = world.get::<Bound>(e).copied() else {
        return;
    };
    let mut ent = world.entity_mut(e);
    ent.remove::<Bound>();
    if let Some(c) = b.controller {
        ent.insert(c);
    }
    if let (Some(was), Some(mut n)) = (b.active, ent.get_mut::<engine_npc::Npc>()) {
        n.active = was;
    }
    if let Some(mut brain) = world.get_mut::<NpcBrain>(e)
        && matches!(brain.order, Some(NpcOrder::Hold { .. }))
    {
        brain.order = None;
    }
}

/// Marched to the lockup's door by `watch` (escort.rs): walking again, the cord on, and in.
pub(crate) fn into_custody(world: &mut World, watch: Entity, captive: Entity) {
    if let Some(b) = world.get::<Bound>(captive).copied() {
        let mut ent = world.entity_mut(captive);
        ent.remove::<Bound>();
        if let Some(c) = b.controller {
            ent.insert(c);
        }
        if let (Some(was), Some(mut n)) = (b.active, ent.get_mut::<engine_npc::Npc>()) {
            n.active = was;
        }
    }
    crate::blame::walk_in(world, watch, captive);
}

/// Ends tying where it is.
fn done(world: &mut World) {
    world.remove_resource::<Tying>();
}

/// Whoever awake sees the hero tying someone who isn't an outlaw cries out: a crime, with them
/// its witness. Who did.
pub(crate) fn eyes_on(world: &mut World, h: Entity, body: Entity) -> Option<Entity> {
    if outlaw(world, body) {
        return None;
    }
    let me = world.get::<Transform>(h)?.translation;
    let vis = crate::sneak::light_on(world, h);
    let near: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform), With<crate::people::Person>>()
        .iter(world)
        .filter(|(e, t)| *e != body && *e != h && t.translation.distance(me) <= SEEN_M * 1.5)
        .map(|(e, _)| e)
        .collect();
    let who = near.into_iter().find(|&e| {
        crate::hearing::can_look(world, e)
            && !outlaw(world, e)
            && crate::bodies::sees(world, e, h, me, vis, SEEN_M / crate::bodies::FIND_M)
    })?;
    let line = format!("Let go of {}! Help! Watch!", them(world, body));
    say(world, who, Some(h), "shout", &line);
    world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(h),
        target: Some(who),
        item: "kidnapping".into(),
        amount: 40.0,
        ..Default::default()
    });
    crate::watch::watchful(world, who, "assault");
    let speaker = name_of(world, who);
    note(
        world,
        ToastKind::Bad,
        "ui_search",
        &format!("{speaker} saw you at it"),
        "Seen taking someone captive: the hue is up.",
    );
    Some(who)
}

/// Kneeling, the cord wound and knotted (`Update`).
fn tying_on(world: &mut World, mut look: Local<f32>) {
    let Some(mut t) = world.get_resource::<Tying>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        done(world);
        return;
    };
    let gone = world.get_entity(t.body).is_err()
        || crate::bodies::body(world, t.body) != Some("out_cold") && !bound(world, t.body)
        || feet(world, h).is_none_or(|p| (p - t.at).with_y(0.0).length() > LEFT_M);
    if gone && !t.tied {
        // Off before the knot: the cord slips off their wrists.
        param(world, t.body, WRISTS_BOUND, 0.0);
        done(world);
        return;
    }
    let dt = world.resource::<Time>().delta_secs();
    t.t += dt;
    *look -= dt;
    if !t.cried && *look <= 0.0 {
        *look = EVERY_S;
        t.cried = eyes_on(world, h, t.body).is_some();
    }
    if !t.tied && t.t >= clip::BOUND_TIGHT_AT {
        t.tied = true;
        tie(world, Some(h), t.body);
    }
    if t.t >= clip::TIE_SECS {
        done(world);
        return;
    }
    world.insert_resource(t);
}

/// What one tied and awake shouts: to the hero over them, on the shoulder, or to anyone.
fn cry_of(outlaw: bool, carried: bool, near_hero: bool, n: u32) -> &'static str {
    match (outlaw, carried, near_hero) {
        (_, true, _) => ["Put me down, you—!", "Help! I'm being carried off!"][n as usize % 2],
        (true, false, true) => [
            "Untie me and I'll forget your face.",
            "You'll hang for this, not me.",
        ][n as usize % 2],
        (false, false, true) => {
            ["Let me go! What do you want?", "Please, untie me!"][n as usize % 2]
        }
        (true, false, false) => [
            "Oi! Somebody! Cut me loose!",
            "Where are you lot? Get me out of this!",
        ][n as usize % 2],
        (false, false, false) => {
            ["Help! Somebody cut me loose!", "Help! I'm tied! Over here!"][n as usize % 2]
        }
    }
}

/// The tied and awake shout for help, and work free if left long enough (`Update`).
fn tied_up(world: &mut World, mut next: Local<f32>) {
    let dt = world.resource::<Time>().delta_secs();
    *next -= dt;
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S;
    let now = hours(world);
    let h = hero(world);
    let me = h.and_then(|h| at(world, h));
    let carried = crate::bodies::carrying(world);
    let all: Vec<(Entity, Bound)> = world
        .query::<(Entity, &Bound)>()
        .iter(world)
        .map(|(e, b)| (e, *b))
        .collect();
    for (e, mut b) in all {
        let Some(woke) = b.awake_h else { continue };
        // On their feet they talk as they are marched (escort.rs).
        if b.up || crate::bodies::body(world, e).is_some() || crate::bodies::hidden(world, e) {
            continue;
        }
        let on_shoulder = carried == Some(e);
        if !on_shoulder && now - woke >= WORK_FREE_H {
            cut_free(world, None, e);
            continue;
        }
        b.cry -= EVERY_S;
        if b.cry <= 0.0 {
            b.cry = CRY_S;
            let p = at(world, e).unwrap_or_default();
            let near_hero = me.is_some_and(|m| m.distance(p) <= 6.0);
            let line = cry_of(outlaw(world, e), on_shoulder, near_hero, b.cries);
            b.cries += 1;
            say(world, e, if near_hero { h } else { None }, "shout", line);
            world.write_message(NoiseEvent {
                position: p,
                radius: CRY_M,
                source: Some(e),
            });
        }
        world.entity_mut(e).insert(b);
    }
}

/// Whether `finder` would cut `captive` free: an outlaw their own, an honest soul anyone
/// honest.
fn would_free(world: &World, finder: Entity, captive: Entity) -> bool {
    outlaw(world, finder) == outlaw(world, captive)
}

/// Those awake who see one of their own lying tied go to cut them free; an honest soul who
/// sees an outlaw tied says so and leaves them be (`Update`).
fn see_the_tied(world: &mut World, mut next: Local<f32>, mut told: Local<Vec<(Entity, Entity)>>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S * 2.0;
    let carried = crate::bodies::carrying(world);
    let tied: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<Bound>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .filter(|(e, _)| {
            crate::bodies::body(world, *e).is_none()
                && !crate::bodies::hidden(world, *e)
                && carried != Some(*e)
                && !in_custody(world, *e)
                && !crate::escort::marched(world, *e)
        })
        .collect();
    if tied.is_empty() {
        return;
    }
    let going: Vec<Entity> = world
        .query::<&Freeing>()
        .iter(world)
        .map(|f| f.captive)
        .collect();
    let folk: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<crate::people::Person>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .filter(|(e, _)| {
            world.get::<Bound>(*e).is_none()
                && world.get::<Freeing>(*e).is_none()
                && world.get::<engine_npc::companion::Companion>(*e).is_none()
                && crate::hearing::can_look(world, *e)
        })
        .collect();
    for (c, cp) in tied {
        if going.contains(&c) {
            continue;
        }
        let point = cp + DVec3::Y * 0.3;
        let vis = crate::sneak::visibility({
            let (d, s, l) = crate::sneak::lux_at(world, point, c);
            d + s + l
        });
        let seen = folk.iter().find(|(f, fp)| {
            fp.distance(cp) <= crate::bodies::FIND_M + 1.0
                && !told.contains(&(*f, c))
                && crate::bodies::sees(world, *f, c, point, vis, 1.0)
        });
        let Some(&(f, fp)) = seen else { continue };
        if would_free(world, f, c) {
            go_free(world, f, c, fp, cp);
        } else {
            told.push((f, c));
            say(world, f, Some(c), "", "Serves you right.");
        }
    }
    told.retain(|(f, c)| world.get_entity(*f).is_ok() && world.get::<Bound>(*c).is_some());
}

/// `finder` goes to kneel beside `captive`.
fn go_free(world: &mut World, finder: Entity, captive: Entity, fp: DVec3, cp: DVec3) {
    let from = (fp - cp).with_y(0.0).normalize_or(DVec3::Z);
    let kneel = cp + from * crate::bodies::KNEEL_M;
    let errand = call_api(
        world,
        "npc.errand",
        json!({"who": finder.to_bits(), "task": "go_to", "at": [kneel.x, kneel.y, kneel.z],
               "facing": [cp.x, cp.y, cp.z], "run": true, "name": "rpg.cut_free"}),
    )
    .is_ok();
    if !errand && let Some(mut b) = world.get_mut::<NpcBrain>(finder) {
        b.order = Some(NpcOrder::MoveTo { at: kneel });
    }
    let line = if outlaw(world, finder) {
        "Hold still, I'll have you out of that."
    } else {
        "Hold on! I'm coming!"
    };
    say(world, finder, Some(captive), "shout", line);
    world.entity_mut(finder).insert(Freeing {
        captive,
        beside: 0.0,
        t: 0.0,
        errand,
    });
}

fn kneel(world: &mut World, e: Entity, on: bool) {
    param(world, e, "mourn", if on { 1.0 } else { 0.0 });
}

fn stop_freeing(world: &mut World, f: Entity, fr: Freeing) {
    world.entity_mut(f).remove::<Freeing>();
    kneel(world, f, false);
    if fr.errand {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": f.to_bits(), "off": true}),
        );
    }
    if let Some(mut b) = world.get_mut::<NpcBrain>(f)
        && matches!(
            b.order,
            Some(NpcOrder::MoveTo { .. } | NpcOrder::Hold { .. })
        )
    {
        b.order = None;
    }
}

/// `f` steps in behind `captive` standing tied, facing the way they face, and saws through the
/// cord at their wrists (the animation's `cut_rope` on `f`, `cut_free` on them).
fn behind_to_cut(world: &mut World, f: Entity, captive: Entity) {
    let Some(t) = world.get::<Transform>(captive).copied() else {
        return;
    };
    let ahead = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let right = ahead.cross(Vec3::Y);
    let k = crate::takedown::scale(world, captive);
    let c = clip::CUTTER_AT * k;
    let spot = t.translation + (right * c.x + Vec3::Y * c.y - ahead * c.z).as_dvec3();
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": f.to_bits(), "off": true}),
    );
    if let Some(mut ft) = world.get_mut::<Transform>(f) {
        ft.translation = spot;
        ft.rotation = t.rotation;
    }
    if let Some(mut b) = world.get_mut::<NpcBrain>(f) {
        b.order = Some(NpcOrder::Hold { at: spot });
    }
    for (e, name) in [(f, clip::CUT_ROPE), (captive, clip::CUT_FREE)] {
        trigger(world, e, name);
    }
}

/// Those who went to the tied kneel and cut the cord (`Update`).
fn freeing(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Freeing)> = world
        .query::<(Entity, &Freeing)>()
        .iter(world)
        .map(|(e, f)| (e, *f))
        .collect();
    for (f, mut fr) in all {
        fr.t += dt;
        let gone = !bound(world, fr.captive)
            || crate::bodies::carrying(world) == Some(fr.captive)
            || crate::bodies::body(world, f).is_some()
            || engine_rpg::takedowns::senseless(world, f);
        if gone || fr.t > FREE_GIVE_UP_S {
            stop_freeing(world, f, fr);
            continue;
        }
        let (Some(fp), Some(cp)) = (at(world, f), at(world, fr.captive)) else {
            stop_freeing(world, f, fr);
            continue;
        };
        let up = standing(world, fr.captive);
        if (fp - cp).with_y(0.0).length() < 1.3 {
            if fr.beside == 0.0 {
                if up {
                    behind_to_cut(world, f, fr.captive);
                } else {
                    kneel(world, f, true);
                }
            }
            fr.beside += dt;
        }
        if fr.beside >= if up { clip::FREE_SECS } else { FREE_S } {
            let c = fr.captive;
            stop_freeing(world, f, fr);
            cut_free(world, Some(f), c);
            let line = if outlaw(world, c) {
                "About time. Now let's find whoever did this."
            } else {
                "Thank you. Whoever did this will answer for it."
            };
            say(world, c, Some(f), "angry", line);
            if hero(world)
                .and_then(|h| at(world, h))
                .is_some_and(|m| m.distance(cp) <= 60.0)
            {
                let (who, whom) = (name_of(world, f), name_of(world, c));
                note(
                    world,
                    ToastKind::Bad,
                    "rope",
                    &format!("{who} cut {whom} free"),
                    "The cord is off. They'll be looking for whoever tied it.",
                );
            }
            crate::watch::watchful(world, c, "assault");
            continue;
        }
        world.entity_mut(f).insert(fr);
    }
}

/// One of the watch awake and about, nearest the hero within [`HAND_M`].
fn watch_near(world: &mut World, h: Entity) -> Option<Entity> {
    let me = at(world, h)?;
    let all: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), Or<(With<crate::people::Person>, With<NpcBrain>)>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    all.into_iter()
        .filter(|(e, p)| {
            *e != h
                && p.distance(me) <= HAND_M
                && crate::patrols::is_guard(world, *e)
                && crate::hearing::can_look(world, *e)
                && !bound(world, *e)
        })
        .min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)))
        .map(|(e, _)| e)
}

/// What is on the hero's shoulder that the watch would take: one tied, or a body.
fn captive_on_shoulder(world: &World) -> Option<Entity> {
    let c = world.get_resource::<crate::bodies::Carrying>()?;
    if c.phase != crate::bodies::CarryPhase::Holding {
        return None;
    }
    (bound(world, c.body) || crate::bodies::body(world, c.body).is_some()).then_some(c.body)
}

/// What the hero would hand the watch: on the shoulder, or marched by the arm.
fn captive_in_hand(world: &World) -> Option<Entity> {
    captive_on_shoulder(world).or_else(|| crate::escort::marching(world))
}

/// Hands what is on the hero's shoulder to `watch`: set down at their feet, and dealt with
/// once it lies there ([`handed`]). One marched by the arm is let go before them and dealt
/// with there and then.
pub fn hand_over(world: &mut World, watch: Entity) -> bool {
    let Some(captive) = captive_in_hand(world) else {
        return false;
    };
    let Some(h) = hero(world) else { return false };
    // Turned to them, to set it down at their feet.
    if let (Some(me), Some(w)) = (feet(world, h), at(world, watch)) {
        let to = (w - me).as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
        crate::flow::face(world, h, to);
    }
    if crate::escort::marching(world) == Some(captive) {
        crate::escort::let_go(world, captive, false);
        if let (Some(w), Some(c)) = (at(world, watch), at(world, captive)) {
            let to = (c - w).as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
            if let Some(mut t) = world.get_mut::<Transform>(watch)
                && let Some(q) = crate::alarm::facing_turn(to)
            {
                t.rotation = q;
            }
        }
        handed(world, captive, watch);
        return true;
    }
    crate::bodies::put_down(world, None);
    let stay = at(world, watch)
        .or_else(|| at(world, h))
        .unwrap_or_default();
    if let Some(mut b) = world.get_mut::<NpcBrain>(watch) {
        b.order = Some(NpcOrder::Hold { at: stay });
    }
    world.insert_resource(Handing {
        captive,
        watch,
        t: 0.0,
    });
    true
}

/// Put down before the watch: paid for and taken in, or questioned (`Update`).
fn handing(world: &mut World) {
    let Some(mut hd) = world.get_resource::<Handing>().copied() else {
        return;
    };
    hd.t += world.resource::<Time>().delta_secs();
    if crate::bodies::carrying(world) == Some(hd.captive) || hd.t < 0.3 {
        world.insert_resource(hd);
        return;
    }
    world.remove_resource::<Handing>();
    if world.get_entity(hd.captive).is_err() || world.get_entity(hd.watch).is_err() {
        return;
    }
    handed(world, hd.captive, hd.watch);
}

/// `captive` lies at `watch`'s feet: paid for if the board wants them (alive or dead), else
/// the hero is asked why.
pub fn handed(world: &mut World, captive: Entity, watch: Entity) {
    let Some(h) = hero(world) else { return };
    let dead = crate::bodies::body(world, captive) == Some("dead");
    let name = name_of(world, captive);
    match head_price(world, captive, !dead) {
        Some((pay, title)) => {
            let key = head_key(world, captive);
            world
                .get_resource_or_insert_with(HeadsPaid::default)
                .paid
                .insert(key);
            if let Some(mut b) = world.get_mut::<Belongings>(h) {
                b.chits += u64::from(pay);
                b.dirty = true;
            }
            let line = if dead {
                format!("{name}. Dead's half the price, but it'll do. Here.")
            } else if standing(world, captive) {
                format!("{name}, walked in on a rope! The board says {pay} chits. Here.")
            } else {
                format!("{name}, trussed like a goose! The board says {pay} chits. Here.")
            };
            say(world, watch, Some(h), "", &line);
            world.write_message(StoryEvent {
                kind: "bounty_head".into(),
                actor: Some(h),
                target: Some(captive),
                item: if dead { "dead" } else { "alive" }.into(),
                amount: f64::from(pay),
                ..Default::default()
            });
            note(
                world,
                ToastKind::Good,
                "coins",
                &format!("Bounty paid: {pay} chits"),
                &format!(
                    "{name}, brought in {}. ({title})",
                    if dead { "dead" } else { "alive" }
                ),
            );
            if dead {
                // Theirs to see to: the bearers come for it.
                world
                    .entity_mut(captive)
                    .insert(crate::bodies::Found { by: watch });
                world.write_message(StoryEvent {
                    kind: "found_body".into(),
                    actor: Some(captive),
                    target: Some(watch),
                    item: "dead".into(),
                    ..Default::default()
                });
            } else {
                take_in(world, watch, captive);
            }
        }
        None if outlaw(world, captive) => {
            // An outlaw nobody's offering for (or paid for once): the watch takes them anyway.
            say(
                world,
                watch,
                Some(h),
                "",
                "No price on this one, but we'll hold them.",
            );
            if !dead {
                take_in(world, watch, captive);
            }
        }
        None => {
            let line = format!(
                "What has {name} done to you? Untie {} this instant!",
                them(world, captive)
            );
            say(world, watch, Some(h), "angry", &line);
            world.write_message(StoryEvent {
                kind: "crime".into(),
                actor: Some(h),
                target: Some(watch),
                item: "kidnapping".into(),
                amount: 40.0,
                ..Default::default()
            });
            note(
                world,
                ToastKind::Bad,
                "ui_search",
                "Nobody wants them",
                &format!("{name} has done nothing the watch knows of: you are the one in trouble."),
            );
            if bound(world, captive) {
                cut_free(world, Some(watch), captive);
            }
        }
    }
}

/// One tied, stood up by the watch and marched to the lockup by the arm (escort.rs), the cord
/// on till let out.
fn take_in(world: &mut World, watch: Entity, captive: Entity) {
    // Out cold still: they wake to it.
    engine_rpg::potions::rouse(world, captive, "out_cold");
    if crate::escort::march_in(world, watch, captive) {
        return;
    }
    if let Some(b) = world.get::<Bound>(captive).copied() {
        let mut ent = world.entity_mut(captive);
        ent.remove::<Bound>();
        if let Some(c) = b.controller {
            ent.insert(c);
        }
        if let (Some(was), Some(mut n)) = (b.active, ent.get_mut::<engine_npc::Npc>()) {
            n.active = was;
        }
        if !b.up {
            crate::takedown::get_up(world, captive, b.face_down);
        }
    }
    crate::blame::take_in(world, watch, captive);
}

/// Whether `e` is the watch's: held in the lockup, or being walked there.
fn in_custody(world: &World, e: Entity) -> bool {
    let walking_in = world
        .get::<engine_npc::errands::Errand>(e)
        .is_some_and(|x| x.name.starts_with("blame."));
    walking_in
        || world.get_resource::<crate::blame::Held>().is_some_and(|h| {
            let name = name_of(world, e);
            h.held.iter().any(|(n, _)| *n == name)
        })
}

/// The cord comes off whoever isn't tied or held any more (`Update`, now and then).
fn cords_off(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 2.0;
    let taking = tying(world);
    let corded: Vec<Entity> = world
        .query_filtered::<(Entity, &AnimationParams), Without<Bound>>()
        .iter(world)
        .filter(|(_, p)| p.get(WRISTS_BOUND) > 0.5)
        .map(|(e, _)| e)
        .collect();
    for e in corded {
        if Some(e) == taking || in_custody(world, e) || crate::escort::loose(world, e) {
            continue;
        }
        param(world, e, WRISTS_BOUND, 0.0);
    }
}

/// The prompts: "Tie X's wrists" at a body's hips; "Hand X over to the watch" at one of the
/// watch while carrying one tied or a body (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let tie_now = BoundPrompt {
        hand: false,
        body: if busy(world) {
            None
        } else {
            reachable(world, h)
        },
        watch: None,
    };
    let hand_now = match captive_in_hand(world) {
        Some(c) if !world.contains_resource::<Handing>() => match watch_near(world, h) {
            Some(w) => BoundPrompt {
                hand: true,
                body: Some(c),
                watch: Some(w),
            },
            None => BoundPrompt {
                hand: true,
                ..Default::default()
            },
        },
        _ => BoundPrompt {
            hand: true,
            ..Default::default()
        },
    };
    let tie_verb = tie_now
        .body
        .map(|b| format!("Tie {}'s wrists", name_of(world, b)));
    let tie_spot = tie_now.body.and_then(|b| crate::frisk::hips(world, b));
    prompt(
        world,
        tie_now,
        tie_verb,
        tie_spot.map(|p| p + DVec3::Y * 0.35),
    );
    let hand_verb = hand_now
        .body
        .map(|c| format!("Hand {} over to the watch", name_of(world, c)));
    let hand_spot = hand_now.watch.and_then(|w| at(world, w));
    prompt(
        world,
        hand_now,
        hand_verb,
        hand_spot.map(|p| p + DVec3::Y * 0.3),
    );
}

/// Keeps one prompt where it should be, saying what it should.
fn prompt(world: &mut World, now: BoundPrompt, verb: Option<String>, spot: Option<DVec3>) {
    let found = {
        let mut q = world.query::<(Entity, &BoundPrompt)>();
        q.iter(world)
            .find(|(_, r)| r.hand == now.hand)
            .map(|(e, r)| (e, *r))
    };
    let label = if now.hand { "hand over" } else { "tie wrists" };
    let blank = BoundPrompt {
        hand: now.hand,
        ..Default::default()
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
        let Some(p) = world.get::<BoundPrompt>(u.target).copied() else {
            continue;
        };
        match (p.hand, p.body, p.watch) {
            (false, Some(b), _) => {
                begin(world, b);
            }
            (true, _, Some(w)) => {
                hand_over(world, w);
            }
            _ => {}
        }
    }
}

/// What the tour logs of the tied.
pub fn summary(world: &mut World) -> String {
    let all: Vec<(Entity, Bound)> = world
        .query::<(Entity, &Bound)>()
        .iter(world)
        .map(|(e, b)| (e, *b))
        .collect();
    let now = hours(world);
    let mut out: Vec<String> = all
        .into_iter()
        .map(|(e, b)| {
            format!(
                "{} tied {:.2} h{}{}",
                name_of(world, e),
                now - b.since_h,
                if b.awake_h.is_some() {
                    ", awake"
                } else {
                    ", out cold"
                },
                if b.up {
                    ", standing"
                } else if b.face_down {
                    ", face down"
                } else {
                    ", on side"
                }
            )
        })
        .collect();
    if let Some(t) = world.get_resource::<Tying>() {
        out.push(format!("tying {:.1}s", t.t));
    }
    if let Some(p) = world.get_resource::<HeadsPaid>() {
        out.push(format!("paid {:?}", p.paid));
    }
    out.join("; ")
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<HeadsPaid>()
        .save_resource::<HeadsPaid>()
        .add_systems(
            Update,
            (
                offer,
                use_prompts,
                tying_on,
                tied_up,
                see_the_tied,
                freeing,
                handing,
                cords_off,
            )
                .chain(),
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
        crate::lids::register(&mut app);
        crate::takedown::register(&mut app);
        crate::searches::register(&mut app);
        crate::watch::register(&mut app);
        crate::bodies::register(&mut app);
        crate::owned::register(&mut app);
        crate::frisk::register(&mut app);
        register(&mut app);
        let people = crate::people::records(&mut app.world);
        app.world.insert_resource(people);
        app
    }

    fn hero_with(app: &mut App, feet: DVec3, item: &str, n: u32) -> Entity {
        let mut b = Belongings::default();
        b.stacks.push(Stack::new(item, n));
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

    /// `id` out cold on their face where they stood (the head toward −Z).
    fn down(app: &mut App, name: &str, id: &str, at: DVec3) -> Entity {
        let v = app
            .world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(at),
                engine_rpg::Vitals::default(),
                engine_npc::NpcBrain::default(),
                crate::people::Person { id: id.into() },
                Belongings::default(),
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
        v
    }

    fn spoken(app: &App, cursor: &mut MessageCursor<SpokenLine>) -> Vec<String> {
        let m = app.world.resource::<Messages<SpokenLine>>();
        cursor.read(m).map(|l| l.text.clone()).collect()
    }

    fn rouse(app: &mut App, v: Entity) {
        engine_rpg::potions::end(&mut app.world, v, "out_cold");
        app.update_n(3);
    }

    /// E at the hips of one out cold on their face: the hero knelt at their right hip, the
    /// knot tight at its moment, a cord gone. They come to tied and lie on, shouting for help,
    /// and work free in the end.
    #[test]
    fn one_out_cold_is_tied_comes_to_tied_and_shouts_for_help() {
        let mut app = app();
        let v = down(&mut app, "Ostrow", "ostrow", DVec3::ZERO);
        let h = hero_with(&mut app, DVec3::new(0.6, 0.0, -0.6), CORD, 3);
        app.update_n(2);
        assert_eq!(reachable(&mut app.world, h), Some(v));
        assert!(begin(&mut app.world, v));
        // Knelt at his right hip, as the clip has it.
        let at = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        assert!(at.distance(clip::TIER_AT.as_dvec3()) < 0.05, "{at}");
        app.update_n((clip::BOUND_TIGHT_AT / 0.05) as usize - 4);
        assert!(!bound(&app.world, v), "not till the knot");
        app.update_n(8);
        assert!(bound(&app.world, v));
        let p = app.world.get::<AnimationParams>(v).unwrap();
        assert_eq!(p.get(WRISTS_BOUND), 1.0);
        let cords = app.world.get::<Belongings>(h).unwrap().stacks[0].count;
        assert_eq!(cords, 2, "a cord used");
        app.update_n(((clip::TIE_SECS - clip::BOUND_TIGHT_AT) / 0.05) as usize + 2);
        assert!(tying(&app.world).is_none());
        assert_eq!(reachable(&mut app.world, h), None, "tied already");
        // He comes to tied: he lies on (nothing gets him up) and shouts.
        let mut heard = MessageCursor::<SpokenLine>::default();
        spoken(&app, &mut heard);
        rouse(&mut app, v);
        assert!(app.world.get::<crate::takedown::TakenDown>(v).is_none());
        assert!(app.world.get::<Bound>(v).unwrap().awake_h.is_some());
        let mut lines = Vec::new();
        for _ in 0..60 {
            app.update();
            lines.extend(spoken(&app, &mut heard));
        }
        assert!(
            lines
                .iter()
                .any(|l| l.contains("untie") || l.contains("Let me go")),
            "{lines:?}"
        );
        // Left long enough, he works free.
        let now = hours(&app.world);
        app.world.get_mut::<Bound>(v).unwrap().awake_h = Some(now - WORK_FREE_H - 0.1);
        app.update_n(12);
        assert!(!bound(&app.world, v));
        assert_eq!(
            app.world
                .get::<AnimationParams>(v)
                .unwrap()
                .get(WRISTS_BOUND),
            0.0
        );
    }

    /// No cord but a coil: the coil is cut into six, one used.
    #[test]
    fn a_coil_of_rope_is_cut_into_cords() {
        let mut app = app();
        let v = down(&mut app, "Ostrow", "ostrow", DVec3::ZERO);
        let h = hero_with(&mut app, DVec3::new(0.6, 0.0, -0.6), "coil_of_rope", 1);
        app.update_n(2);
        assert!(begin(&mut app.world, v));
        app.update_n((clip::BOUND_TIGHT_AT / 0.05) as usize + 4);
        assert!(bound(&app.world, v));
        let bag = app.world.get::<Belongings>(h).unwrap();
        assert!(bag.stacks.iter().all(|s| s.item != "coil_of_rope"));
        let cords: u32 = bag
            .stacks
            .iter()
            .filter(|s| s.item == CORD)
            .map(|s| s.count)
            .sum();
        assert_eq!(cords, CORDS_IN_A_COIL - 1);
    }

    /// Walking off before the knot leaves them untied, the cord kept.
    #[test]
    fn walking_off_before_the_knot_leaves_them_untied() {
        let mut app = app();
        let v = down(&mut app, "Ostrow", "ostrow", DVec3::ZERO);
        let h = hero_with(&mut app, DVec3::new(0.6, 0.0, -0.6), CORD, 1);
        app.update_n(2);
        assert!(begin(&mut app.world, v));
        app.update_n(30);
        crate::flow::place_hero(&mut app.world, h, DVec3::new(4.0, 0.0, 0.0), Vec3::X);
        app.update_n(4);
        assert!(tying(&app.world).is_none());
        assert!(!bound(&app.world, v));
        assert_eq!(app.world.get::<Belongings>(h).unwrap().stacks[0].count, 1);
    }

    /// The board's price: Old Sorrel by name, any outlaw by the faction's; the watch pays for
    /// her once and walks her to the lockup. An honest woman handed over is the hero's crime,
    /// and she is cut free.
    #[test]
    fn the_watch_pays_for_an_outlaw_tied_and_not_for_an_honest_one() {
        let mut app = app();
        let h = hero_with(&mut app, DVec3::new(5.0, 0.0, 5.0), CORD, 4);
        let watch = app
            .world
            .spawn((
                Name::new("Edda Brand"),
                Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)),
                engine_npc::NpcBrain::default(),
            ))
            .id();
        let sorrel = down(&mut app, "Old Sorrel", "old_sorrel", DVec3::ZERO);
        assert!(outlaw(&app.world, sorrel));
        assert_eq!(head_price(&app.world, sorrel, true).map(|p| p.0), Some(60));
        assert_eq!(head_price(&app.world, sorrel, false).map(|p| p.0), Some(25));
        // Any of the gang, by their outlook.
        let robber = app
            .world
            .spawn((
                Name::new("Bandit 2"),
                Transform::default(),
                engine_rpg::Opinion::new("bandit", "bandits", "burnt_mill"),
            ))
            .id();
        assert_eq!(head_price(&app.world, robber, true).map(|p| p.0), Some(15));
        tie(&mut app.world, Some(h), sorrel);
        let mut events = MessageCursor::<StoryEvent>::default();
        {
            let m = app.world.resource::<Messages<StoryEvent>>();
            events.read(m).count();
        }
        handed(&mut app.world, sorrel, watch);
        let paid = {
            let m = app.world.resource::<Messages<StoryEvent>>();
            events
                .read(m)
                .any(|e| e.kind == "bounty_head" && e.item == "alive" && e.amount == 60.0)
        };
        assert!(paid);
        app.update_n(2);
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 60);
        assert!(
            app.world
                .resource::<HeadsPaid>()
                .paid
                .contains("old_sorrel")
        );
        assert_eq!(head_price(&app.world, sorrel, true), None, "once");
        assert!(
            crate::escort::marched(&app.world, sorrel),
            "marched to the lockup by the arm"
        );
        assert_eq!(
            app.world
                .get::<AnimationParams>(sorrel)
                .unwrap()
                .get(WRISTS_BOUND),
            1.0,
            "the cord on her still"
        );
        // Wenna Kell, who has done nothing.
        let wenna = down(&mut app, "Wenna Kell", "wenna", DVec3::new(0.0, 0.0, 3.0));
        assert!(!outlaw(&app.world, wenna));
        assert_eq!(head_price(&app.world, wenna, true), None);
        tie(&mut app.world, Some(h), wenna);
        {
            let m = app.world.resource::<Messages<StoryEvent>>();
            events.read(m).count();
        }
        handed(&mut app.world, wenna, watch);
        let crime = {
            let m = app.world.resource::<Messages<StoryEvent>>();
            events
                .read(m)
                .any(|e| e.kind == "crime" && e.item == "kidnapping")
        };
        assert!(crime);
        app.update_n(2);
        assert!(!bound(&app.world, wenna), "cut free");
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 60);
    }

    /// One found tied and out cold: an honest finder unties and wakes one of their own, and
    /// leaves an outlaw as they lie.
    #[test]
    fn the_honest_untie_their_own_and_leave_an_outlaw() {
        let mut app = app();
        let finder = app
            .world
            .spawn((
                Name::new("Hild Saddler"),
                Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)),
                crate::people::Person { id: "hild".into() },
                engine_npc::NpcBrain::default(),
            ))
            .id();
        let wenna = down(&mut app, "Wenna Kell", "wenna", DVec3::ZERO);
        let sorrel = down(
            &mut app,
            "Old Sorrel",
            "old_sorrel",
            DVec3::new(0.0, 0.0, 4.0),
        );
        tie(&mut app.world, None, wenna);
        tie(&mut app.world, None, sorrel);
        found_tied(&mut app.world, finder, sorrel);
        assert!(bound(&app.world, sorrel), "serves her right");
        found_tied(&mut app.world, finder, wenna);
        assert!(!bound(&app.world, wenna));
        app.update_n(3);
        assert_eq!(
            app.world
                .get::<AnimationParams>(wenna)
                .unwrap()
                .get(WRISTS_BOUND),
            0.0
        );
    }
}
