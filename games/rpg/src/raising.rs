//! A house raising in the West End: the neighbours put up a timber frame in a morning, and the
//! hero can haul on a rope.
//!
//! * **The plot.** NPC AI raises a frame on a building plot (a spot of its `plot` kind): the
//!   household and its nearest neighbours carry the posts, tie beams and rafters from the stack
//!   in teams, hew on the log, heave each bent upright with pike poles while two haul on ropes
//!   from the far side, peg it, set the wall plates and the ridge, fix a green bough at the
//!   gable, cheer and drink to it; the frame stays. The West End had no plot, so none was ever
//!   raised. [`build`] marks one by the east road past the bakery ([`PLOT_AT`], its front gable
//!   to the lane): the house for Corwen and Lark after their wedding (STAND-IN), the Marshes'
//!   to raise ([`OWNER`]) with whoever lives nearest. Its sills on their pads and the stack of
//!   timbers lie there from the start.
//! * **The day.** NPC AI's own: the first fair working morning it may (from eight to noon).
//!   Here not before the morning after the hero first comes near it ([`SEEN_M`]), since a
//!   raising with nobody near to see it is done all at once. Raised, it is kept in the save
//!   ([`Raised`]) and stood up again on a load (NPC AI keeps it while the game runs), and a
//!   load from before it takes it down again.
//! * **The hero.** While a bent is being raised, "Take a rope" by the haulers on its far side:
//!   the hero stands with them ([`ROPE_SIDE_M`], [`ROPE_BACK_M`]) with a rope from their hands
//!   to the bent's tie beam and hauls hand over hand through every heave (the animation's
//!   `haul`) until it stands; then the one leading thanks them, and a companion who likes a
//!   helping hand thinks the better of it. "Let go of the rope" to stop.
//!
//! Frame raisings were neighbourhood work across northern Europe and America (the
//! *Richtfest*'s bough is still fixed at the gable): the joints cut beforehand, the bents
//! shoved up with pike poles in a few hours while ropes from the far side kept them coming
//! and stopped them going over, then pegged, and the day ended with food and drink at the new
//! frame.

use engine::prelude::*;
use engine::render::{MeshRenderer, Shape, StandardMaterial};
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, MoveIntent, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_movement::MovementSet;
use engine_npc::raising::{
    BAY_M, BENTS, PLOT_KIND, POST_H_M, Phase, Plot, RISE_M, Raising, SILL_Y_M,
};
use engine_rpg::Party;
use serde::{Deserialize, Serialize};

use crate::flow::hero;
use crate::stage::Site;
use crate::village::{LANE, lane};

/// The plot's middle, the lane's frame: past the bakery by the east road, its front gable to
/// the lane (NPC AI's [`engine_npc::raising::ROOM_M`] about it clear of the bakery, the lane
/// and the road).
pub const PLOT_AT: [f64; 2] = [34.5, 12.5];
/// Whose it is: the household that raises it first (Lark's, for her and Corwen).
pub const OWNER: &str = "westend.marsh";
/// The hero this near the plot opens the raising from the next morning (m).
pub const SEEN_M: f64 = 80.0;
/// "Take a rope" from this near the hero's place on the ropes (m).
pub const TAKE_M: f64 = 7.0;
/// The hero's place on the ropes: this far to the side of the frame's middle line (away from
/// the stack) and back from the bent's foot (frame-local, m), a step outside NPC AI's two
/// haulers (theirs 0.9 to the side, 4.2 back).
pub const ROPE_SIDE_M: f64 = -1.9;
pub const ROPE_BACK_M: f64 = 3.9;
/// The rope's thickness (m), and how far ahead of the feet it leaves the hands (m): they pull
/// it hand over hand at the animation's rope height, a little to the right (`haul`'s
/// [`clip::ROPE_X`], [`clip::ROPE_HEIGHT`], for a ferry's rope).
const ROPE_R: f32 = 0.018;
const HANDS_AHEAD_M: f64 = 0.15;
/// The use point's reach on the rope, to let go (m).
const LET_GO_M: f64 = 2.5;
const PROMPT_TAKE: &str = "Take a rope";
const PROMPT_LET_GO: &str = "Let go of the rope";
/// What the one leading says when the bent stands.
const THANKS: [&str; 3] = [
    "Well pulled!",
    "That's the way. Thank you, friend.",
    "Good hands on a rope, you.",
];
/// The companions' deed for it.
const DEED: &str = "help";

/// The raising's record, saved: the day the hero first came near the plot, the frames raised
/// (their owner, the day) and the bents the hero hauled up.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct Raised {
    pub seen: Option<u64>,
    pub done: Vec<(String, u64)>,
    pub hands: u32,
}

/// The frames this run of the game has seen raised (not saved: one raised here but missing
/// from [`Raised`] after a load was raised after that save).
#[derive(Resource, Debug, Clone, Default)]
struct Known(Vec<String>);

/// The West End's frame taken down after a load from before it was raised: its plot marked
/// again once NPC AI has cleared it.
#[derive(Resource, Debug, Clone, Copy)]
struct Unbuilt;

/// The plot, world (set by [`build`]).
#[derive(Resource, Debug, Clone)]
pub struct ThePlot(pub Plot);

/// The raising as the hero's part in it sees it: NPC AI's run read each frame (tests set it).
#[derive(Resource, Debug, Clone, Default)]
pub struct Works(pub Option<Work>);

#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub plot: Plot,
    /// The bent being raised (its crew to their places, or heaving), if one is.
    pub bent: Option<usize>,
    /// Heaving now: the ropes hauled on.
    pub heaving: bool,
    /// Each bent's lean from upright (degrees; 90 lying flat).
    pub lean: [f64; BENTS],
    /// The one leading.
    pub master: Entity,
}

/// The hero on a rope at a bent: which, the rope drawn, whether they have hauled on it.
#[derive(Resource, Debug, Clone, Copy)]
pub struct OnRope {
    pub bent: usize,
    pub rope: Entity,
    pub hauled: bool,
}

/// The use point: take a rope at a bent (its place) or let go.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
enum Aim {
    #[default]
    None,
    Take,
    LetGo,
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

/// `at` on the ground, if the ground is known.
fn ground(world: &World, at: DVec3) -> DVec3 {
    let y = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(at.x, at.y + 2.0, at.z)));
    y.map_or(at, |y| DVec3::new(at.x, y, at.z))
}

/// The plot, world: its middle on the ground and the way its front faces (toward the lane).
pub fn plot_of(world: &World) -> Plot {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let at = ground(world, site.at(lane(PLOT_AT[0], PLOT_AT[1])));
    let toward =
        site.at(lane(PLOT_AT[0], PLOT_AT[1] - 1.0)) - site.at(lane(PLOT_AT[0], PLOT_AT[1]));
    Plot {
        at,
        fwd: toward.with_y(0.0).normalize_or(DVec3::NEG_Z),
        owner: OWNER.into(),
    }
}

/// A bent's line along the frame (frame-local), as NPC AI lays them out.
pub fn bent_z(k: usize) -> f64 {
    (k as f64 - (BENTS - 1) as f64 * 0.5) * BAY_M
}

/// The hero's place on the ropes for bent `k`, on the ground of the plot (world).
pub fn rope_place(plot: &Plot, k: usize) -> DVec3 {
    plot.world(DVec3::new(ROPE_SIDE_M, 0.0, bent_z(k) - ROPE_BACK_M))
}

/// Where the ropes are made fast on bent `k` leaning `lean` degrees (world), as NPC AI ties
/// its own.
pub fn tie(plot: &Plot, k: usize, lean: f64) -> DVec3 {
    let l = lean.to_radians();
    let top = SILL_Y_M + POST_H_M + 0.24 + RISE_M * 0.6;
    plot.world(DVec3::new(
        0.0,
        SILL_Y_M + top * l.cos(),
        bent_z(k) + top * l.sin(),
    ))
}

/// The plot's spot for NPC AI, facing the way the plot's front does.
fn mark(world: &mut World, plot: &Plot) {
    let f = plot.fwd.as_vec3();
    let t = Transform::from_translation(plot.at)
        .with_rotation(Quat::from_rotation_y((-f.x).atan2(-f.z)));
    world.spawn((
        Name::new("westend building plot"),
        t,
        GlobalTransform::from(t),
        UseSpot {
            kind: SpotKind::Other(PLOT_KIND.into()),
            owner: OWNER.into(),
            hours: [0.0, 0.0],
            action: "raise".into(),
            room: LANE.into(),
        },
    ));
}

/// The building plot (its spot for NPC AI), and the raising held back until the hero has been
/// by (from [`crate::stage::build`]).
pub fn build(world: &mut World) {
    let plot = plot_of(world);
    let marked = world
        .query::<&UseSpot>()
        .iter(world)
        .any(|s| matches!(&s.kind, SpotKind::Other(k) if k == PLOT_KIND));
    if !marked {
        mark(world, &plot);
    }
    if let Some(mut r) = world.get_resource_mut::<Raising>()
        && r.runs.is_empty()
    {
        r.quiet = true;
    }
    world.insert_resource(ThePlot(plot));
}

/// The raising let go on from the morning after the hero first came near the plot (one under
/// way goes on) (`Update`).
fn gate(world: &mut World) {
    let Some(at) = world.get_resource::<ThePlot>().map(|p| p.0.at) else {
        return;
    };
    let today = world.get_resource::<GameClock>().map_or(0, |c| c.day());
    let near = hero(world)
        .and_then(|h| feet(world, h))
        .is_some_and(|f| flat(f, at) < SEEN_M);
    let open = {
        let mut r = world.resource_mut::<Raised>();
        if near && r.seen.is_none() {
            r.seen = Some(today);
        }
        r.seen.is_some_and(|d| today > d)
    };
    if let Some(mut raising) = world.get_resource_mut::<Raising>() {
        let quiet = !open && raising.runs.is_empty();
        if raising.quiet != quiet {
            raising.quiet = quiet;
        }
    }
}

/// A frame raised goes into the record; after a load, one the save has raised stands again,
/// and one it hasn't comes down: its plot is taken away until NPC AI has cleared the frame, then
/// marked again, bare ([`Unbuilt`]) (`Update`).
fn keep(world: &mut World) {
    if world.contains_resource::<Unbuilt>() {
        let cleared = world
            .get_resource::<Raising>()
            .is_none_or(|r| r.frames.iter().all(|f| f.plot.owner != OWNER));
        if cleared {
            world.remove_resource::<Unbuilt>();
            if let Some(plot) = world.get_resource::<ThePlot>().map(|p| p.0.clone()) {
                mark(world, &plot);
            }
        }
        return;
    }
    let Some(raising) = world.get_resource::<Raising>() else {
        return;
    };
    let running: Vec<usize> = raising.runs.iter().map(|r| r.frame).collect();
    let frames: Vec<(String, Option<u64>)> = raising
        .frames
        .iter()
        .map(|f| (f.plot.owner.clone(), f.finished))
        .collect();
    let today = world.get_resource::<GameClock>().map_or(0, |c| c.day());
    let mut up = Vec::new();
    let mut down = Vec::new();
    for (i, (owner, finished)) in frames.into_iter().enumerate() {
        if running.contains(&i) {
            continue;
        }
        let saved = world
            .resource::<Raised>()
            .done
            .iter()
            .find(|d| d.0 == owner)
            .map(|d| d.1);
        let known = world.resource::<Known>().0.contains(&owner);
        match (finished, saved) {
            (None, Some(day)) => up.push((i, day)),
            (Some(day), None) if !known => {
                world
                    .resource_mut::<Raised>()
                    .done
                    .push((owner.clone(), day));
                world.resource_mut::<Known>().0.push(owner);
            }
            (Some(_), None) => down.push(owner),
            (Some(_), Some(_)) if !known => world.resource_mut::<Known>().0.push(owner),
            _ => {}
        }
    }
    if !up.is_empty() {
        let mut raising = world.resource_mut::<Raising>();
        for (i, day) in up {
            let f = &mut raising.frames[i];
            f.done.iter_mut().for_each(|d| *d = true);
            f.lean = [0.0; BENTS];
            f.bough = true;
            f.finished = Some(day.min(today));
        }
    }
    if down.is_empty() {
        return;
    }
    world
        .resource_mut::<Known>()
        .0
        .retain(|o| !down.contains(o));
    let spots: Vec<Entity> = world
        .query::<(Entity, &UseSpot)>()
        .iter(world)
        .filter(|(_, s)| {
            matches!(&s.kind, SpotKind::Other(k) if k == PLOT_KIND) && down.contains(&s.owner)
        })
        .map(|(e, _)| e)
        .collect();
    for e in spots {
        world.despawn(e);
    }
    if down.iter().any(|o| o == OWNER) {
        world.insert_resource(Unbuilt);
    }
}

/// Takes the West End's frame down to its bare plot, to be raised again (the tour's shots of a
/// raising, after its earlier days may have raised it). False while it is being raised.
pub fn unbuild(world: &mut World) -> bool {
    let busy = world
        .get_resource::<Raising>()
        .is_some_and(|r| !r.runs.is_empty());
    if !busy {
        world.resource_mut::<Raised>().done.retain(|d| d.0 != OWNER);
    }
    !busy
}

/// The West End's plot bare: its sills down and its timbers stacked, nothing raised.
pub fn bare(world: &World) -> bool {
    !world.contains_resource::<Unbuilt>()
        && world.get_resource::<Raising>().is_some_and(|r| {
            r.frames
                .iter()
                .any(|f| f.plot.owner == OWNER && f.finished.is_none() && !f.done.contains(&true))
        })
}

/// NPC AI's raising as the hero's part in it sees it (`Update`; left alone without NPC AI).
fn read(world: &mut World) {
    let Some(raising) = world.get_resource::<Raising>() else {
        return;
    };
    let work = raising.runs.first().and_then(|r| {
        let f = raising.frames.get(r.frame)?;
        let bent = match r.phase {
            Phase::Ready(k) | Phase::Heave(k) => Some(k),
            _ => None,
        };
        Some(Work {
            plot: f.plot.clone(),
            bent,
            heaving: matches!(r.phase, Phase::Heave(_)),
            lean: f.lean,
            master: r.master,
        })
    });
    if world.resource::<Works>().0 != work {
        world.resource_mut::<Works>().0 = work;
    }
}

/// What has the hero busy elsewhere.
fn busy(world: &World, h: Entity) -> bool {
    world.get::<crate::dining::Seated>(h).is_some()
        || world.contains_resource::<crate::suppers::Guest>()
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::wells::at_it(world)
        || crate::stocks::at_it(world)
        || crate::street::at_it(world)
        || crate::dancing::at_it(world)
        || crate::chapel::at_it(world)
        || crate::wedding::at_it(world)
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

/// The bent the hero could take a rope at: one being raised, the hero free and near their
/// place on its ropes.
pub fn offer(world: &World, h: Entity) -> Option<usize> {
    if world.contains_resource::<OnRope>() || busy(world, h) {
        return None;
    }
    let w = world.get_resource::<Works>()?.0.as_ref()?;
    let k = w.bent?;
    let me = feet(world, h)?;
    (flat(me, rope_place(&w.plot, k)) <= TAKE_M).then_some(k)
}

fn hemp() -> StandardMaterial {
    StandardMaterial::hex(0x8a7650).with_roughness(0.95)
}

/// The hero takes a rope at the bent being raised: stood in their place with the haulers,
/// facing it, the rope in their hands. False if there is none to take.
pub fn take_rope(world: &mut World, h: Entity) -> bool {
    let Some(k) = offer(world, h) else {
        return false;
    };
    let Some(w) = world.get_resource::<Works>().and_then(|w| w.0.clone()) else {
        return false;
    };
    let at = ground(world, rope_place(&w.plot, k));
    crate::flow::place_hero(world, h, at, w.plot.fwd.as_vec3());
    let rope = world
        .spawn((
            Name::new("hero's raising rope"),
            Transform::from_translation(at),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: ROPE_R,
                    height: 1.0,
                    segments: 6,
                },
                hemp(),
            ),
        ))
        .id();
    world.insert_resource(OnRope {
        bent: k,
        rope,
        hauled: false,
    });
    world.write_message(StoryEvent {
        kind: "took_a_rope".into(),
        actor: Some(h),
        target: Some(w.master),
        place: w.plot.owner.clone(),
        amount: k as f64,
        ..Default::default()
    });
    true
}

/// The hero lets go of the rope; `stood` when the bent they hauled on is up (thanked for it).
pub fn let_go(world: &mut World, stood: bool) {
    let Some(r) = world.remove_resource::<OnRope>() else {
        return;
    };
    if world.get_entity(r.rope).is_ok() {
        world.despawn(r.rope);
    }
    let Some(h) = hero(world) else { return };
    param(world, h, clip::HAUL, 0.0);
    let master = world
        .get_resource::<Works>()
        .and_then(|w| w.0.as_ref().map(|w| (w.master, w.plot.owner.clone())));
    if !(stood && r.hauled) {
        return;
    }
    world.resource_mut::<Raised>().hands += 1;
    let Some((master, owner)) = master else {
        return;
    };
    if world.get_entity(master).is_ok() {
        let k = world.resource::<Raised>().hands as usize;
        let name = name_of(world, master);
        world.write_message(SpokenLine {
            kind: LineKind::Bark,
            to: Some(h),
            ..SpokenLine::new(master, name, THANKS[k % THANKS.len()])
        });
    }
    world.write_message(StoryEvent {
        kind: "lent_a_hand".into(),
        actor: Some(h),
        target: Some(master),
        item: "raising".into(),
        place: owner,
        amount: r.bent as f64,
    });
    let members: Vec<Entity> = world
        .get::<Party>(h)
        .map(|p| p.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    for m in members {
        engine_rpg::party::approve(world, h, m, DEED, None);
    }
}

/// Where the rope leaves the hero's hands (world).
fn hands(world: &World, h: Entity, plot: &Plot) -> Option<DVec3> {
    let k = f64::from(crate::takedown::scale(world, h));
    let right = DVec3::new(-plot.fwd.z, 0.0, plot.fwd.x);
    Some(
        feet(world, h)?
            + (right * f64::from(clip::ROPE_X)
                + DVec3::Y * f64::from(clip::ROPE_HEIGHT)
                + plot.fwd * HANDS_AHEAD_M)
                * k,
    )
}

/// On the rope: hauling through each heave, the rope from the hands to the tie beam, let go
/// once the bent stands (`Update`).
fn on_rope(world: &mut World) {
    let Some(r) = world.get_resource::<OnRope>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        let_go(world, false);
        return;
    };
    let work = world.get_resource::<Works>().and_then(|w| w.0.clone());
    let Some(w) = work.filter(|w| w.bent == Some(r.bent)) else {
        // Up and pegging, or the next bent under way: this one stands.
        let_go(world, true);
        return;
    };
    param(world, h, clip::HAUL, if w.heaving { 1.0 } else { 0.0 });
    if w.heaving && !r.hauled {
        world.resource_mut::<OnRope>().hauled = true;
    }
    let Some(from) = hands(world, h, &w.plot) else {
        return;
    };
    let d = tie(&w.plot, r.bent, w.lean[r.bent]) - from;
    let len = d.length();
    if len < 0.2 {
        return;
    }
    let t = Transform {
        translation: from + d * 0.5,
        rotation: Quat::from_rotation_arc(Vec3::Y, (d / len).as_vec3()),
        scale: Vec3::new(1.0, len as f32, 1.0),
    };
    if let Ok(mut e) = world.get_entity_mut(r.rope) {
        e.insert((t, GlobalTransform::from(t)));
    }
}

/// On the rope the hero stands and hauls: no walking off, running, jumping or fighting (only
/// letting go) (`FixedUpdate`, between the movement's intent and its acting).
fn steer(world: &mut World) {
    if !world.contains_resource::<OnRope>() {
        return;
    }
    let Some(h) = hero(world) else { return };
    let face = world
        .get_resource::<Works>()
        .and_then(|w| w.0.as_ref().map(|w| w.plot.fwd.as_vec3()));
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        i.direction = Vec3::ZERO;
        i.look = face;
        i.sprint = false;
        i.jump = false;
        i.crouch = false;
        i.dash_to = None;
        i.block = false;
        i.attack = None;
    }
}

/// The use point: "Take a rope" at the hero's place by a bent being raised, "Let go of the
/// rope" on it (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let on = world.contains_resource::<OnRope>();
    let offered = h.and_then(|h| offer(world, h));
    let work = world.get_resource::<Works>().and_then(|w| w.0.clone());
    let want = match (on, offered, &work, h) {
        (true, _, _, Some(h)) => feet(world, h).map(|f| (Aim::LetGo, f + DVec3::Y * 1.0)),
        (false, Some(k), Some(w), _) => Some((Aim::Take, rope_place(&w.plot, k) + DVec3::Y * 1.0)),
        _ => None,
    };
    let found = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let e = match (found, want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("raising use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::None,
                Interactable {
                    enabled: false,
                    ..Interactable::new(PROMPT_TAKE).reach(TAKE_M as f32)
                },
            ))
            .id(),
        (None, None) => return,
    };
    let (aim, at) = want.unwrap_or((Aim::None, DVec3::ZERO));
    if aim != Aim::None {
        let t = Transform::from_translation(at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if world.get::<Aim>(e) != Some(&aim) {
        world.entity_mut(e).insert(aim);
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let enabled = aim != Aim::None;
        if i.enabled != enabled {
            i.enabled = enabled;
        }
        let (verb, reach) = match aim {
            Aim::LetGo => (PROMPT_LET_GO, LET_GO_M),
            _ => (PROMPT_TAKE, TAKE_M),
        };
        if i.verb != verb {
            i.verb = verb.into();
            i.reach_m = reach as f32;
        }
    }
}

/// The use key on the raising's use point (`Update`).
fn use_aim(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(&aim) = aims.get(u.target) else {
            continue;
        };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            match aim {
                Aim::Take => {
                    if !take_rope(world, actor) {
                        tracing::debug!("raising: no rope to take");
                    }
                }
                Aim::LetGo => let_go(world, false),
                Aim::None => {}
            }
        });
    }
}

/// The plot, the frame, the day's raising and the hero on a rope, for the tour's log.
pub fn summary(world: &World) -> String {
    let plot = world.get_resource::<ThePlot>().map(|p| p.0.at);
    let r = world.get_resource::<Raising>();
    let frames: Vec<String> = r.map_or(Vec::new(), |r| {
        r.frames
            .iter()
            .map(|f| {
                format!(
                    "{} done {}/{} lean {:?} bough {} finished {:?}",
                    f.plot.owner,
                    f.done.iter().filter(|d| **d).count(),
                    f.done.len(),
                    f.lean.map(|l| l.round()),
                    f.bough,
                    f.finished
                )
            })
            .collect()
    });
    let runs: Vec<String> = r.map_or(Vec::new(), |r| {
        r.runs
            .iter()
            .map(|run| {
                format!(
                    "{:?} crew {} watchers {} carries {} heaves {} ropes {} pushers {} knots {}",
                    run.phase,
                    run.crew.len(),
                    run.watchers.len(),
                    run.carries.len(),
                    run.heaves,
                    run.ropes.len(),
                    run.pushers.len(),
                    run.knots.len()
                )
            })
            .collect()
    });
    let rope = world
        .get_resource::<OnRope>()
        .map(|o| format!("bent {} hauled {}", o.bent, o.hauled));
    let rec = world.get_resource::<Raised>().cloned().unwrap_or_default();
    format!(
        "plot {plot:?} quiet {:?} frames [{}] runs [{}] hero on rope {rope:?} seen {:?} raised {:?} \
         hands {}",
        r.map(|r| r.quiet),
        frames.join("; "),
        runs.join("; "),
        rec.seen,
        rec.done,
        rec.hands
    )
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Raised>()
        .init_resource::<Known>()
        .init_resource::<Works>()
        .save_resource::<Raised>()
        .add_systems(
            Update,
            (gate, keep, read, on_rope, prompts, use_aim).chain(),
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
    use engine::world::physics::CharacterController;
    use engine_movement::mover::Mover;
    use engine_movement::player::PlayerControlled;
    use engine_npc::raising::ROOM_M;
    use engine_rpg::{Belongings, RpgRecords};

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
        app.add_message::<StoryEvent>().add_message::<SpokenLine>();
        app.insert_resource(Site::default());
        app.world.insert_resource(crate::archery::Arms::default());
        register(&mut app);
        build(&mut app.world);
        app
    }

    /// The plot's frame, its stack, its hewing log and its crew's room (NPC AI's [`ROOM_M`]) lie
    /// clear of every West End building and garden, of the lane, and of the road on from it;
    /// the hero's places on the ropes are outside the frame.
    #[test]
    fn the_plot_has_room_by_the_east_road() {
        let mut app = app();
        let spots = app
            .world
            .query::<&UseSpot>()
            .iter(&app.world)
            .filter(|s| matches!(&s.kind, SpotKind::Other(k) if k == PLOT_KIND))
            .count();
        assert_eq!(spots, 1);
        // In the lane's frame: the plot's front toward −Z, its side (Y × front) toward −X.
        let (x0, x1) = (PLOT_AT[0] - ROOM_M[1], PLOT_AT[0] - ROOM_M[0]);
        let (z0, z1) = (PLOT_AT[1] - ROOM_M[3], PLOT_AT[1] - ROOM_M[2]);
        // The lane and the road on from its mouth, with a margin.
        assert!(z0 > 2.2 + 1.5, "{z0}");
        for o in crate::village::built_over() {
            if o.kind == "path" {
                continue;
            }
            // The other's corners and middle, back in the lane's frame.
            let (s, c) = o.yaw.sin_cos();
            let corners = [
                (-1.0, -1.0),
                (1.0, -1.0),
                (1.0, 1.0),
                (-1.0, 1.0),
                (0.0, 0.0),
            ];
            for (a, b) in corners {
                let (lx, lz) = (a * o.half[0], b * o.half[1]);
                // Over's yaw is as Quat::from_rotation_y: x' = x cos + z sin, z' = −x sin + z cos.
                let p = DVec3::new(
                    o.center[0] + lx * c + lz * s,
                    0.0,
                    o.center[1] - lx * s + lz * c,
                );
                let l = crate::village::lane(0.0, 0.0);
                let back = Quat::from_rotation_y(-crate::village::LANE_YAW.to_radians())
                    * (p - l).as_vec3();
                let inside = back.x as f64 > x0 - 0.3
                    && (back.x as f64) < x1 + 0.3
                    && back.z as f64 > z0 - 0.3
                    && (back.z as f64) < z1 + 0.3;
                assert!(!inside, "{} in the plot's room: {back}", o.id);
            }
        }
        let plot = app.world.resource::<ThePlot>().0.clone();
        for k in 0..BENTS {
            let p = rope_place(&plot, k);
            let along = (p - plot.at).dot(plot.fwd);
            assert!(along < bent_z(k) - 3.0, "bent {k}: {along}");
            assert!(
                flat(
                    tie(&plot, k, 0.0),
                    plot.world(DVec3::new(0.0, 0.0, bent_z(k)))
                ) < 0.01
            );
        }
        // Held back until the hero has been by, and opened the morning after.
        assert_eq!(app.world.resource::<Raised>().seen, None);
    }

    /// While a bent is being raised the hero can take a rope by its haulers: stood in their
    /// place facing it, the rope from their hands to the tie beam, hauling through the heaves;
    /// when it stands they let go, thanked by the one leading.
    #[test]
    fn the_hero_hauls_on_a_rope_while_a_bent_goes_up() {
        let mut app = app();
        let plot = app.world.resource::<ThePlot>().0.clone();
        let master = app.world.spawn(Name::new("Corin Wainer")).id();
        app.world.resource_mut::<Works>().0 = Some(Work {
            plot: plot.clone(),
            bent: Some(1),
            heaving: false,
            lean: [0.0, 90.0, 90.0],
            master,
        });
        let start = rope_place(&plot, 1) - plot.fwd * 2.0 + DVec3::Y * 0.95;
        let t = Transform::from_translation(start);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                Belongings::default(),
                CharacterController::default(),
                PlayerControlled::default(),
                Mover::default(),
                MoveIntent::default(),
                t,
                GlobalTransform::from(t),
            ))
            .id();
        app.update();
        // Near the plot: seen today, so not raised before tomorrow.
        assert!(app.world.resource::<Raised>().seen.is_some());
        assert_eq!(offer(&app.world, h), Some(1));
        let verb = app
            .world
            .query::<(&Aim, &Interactable)>()
            .iter(&app.world)
            .find(|(_, i)| i.enabled)
            .map(|(_, i)| i.verb.clone());
        assert_eq!(verb.as_deref(), Some(PROMPT_TAKE));
        assert!(take_rope(&mut app.world, h));
        assert!(offer(&app.world, h).is_none());
        let me = feet(&app.world, h).unwrap();
        assert!(flat(me, rope_place(&plot, 1)) < 0.3, "{me}");
        // Heaving: hauling, the rope from the hands to the tie beam.
        if let Some(w) = app.world.resource_mut::<Works>().0.as_mut() {
            w.heaving = true;
            w.lean[1] = 50.0;
        }
        app.update();
        let haul = app
            .world
            .get::<AnimationParams>(h)
            .map_or(0.0, |p| p.get(clip::HAUL));
        assert_eq!(haul, 1.0);
        let rope = app.world.resource::<OnRope>().rope;
        let rt = *app.world.get::<Transform>(rope).unwrap();
        let from = hands(&app.world, h, &plot).unwrap();
        let to = tie(&plot, 1, 50.0);
        assert!(rt.translation.distance((from + to) * 0.5) < 0.05);
        assert!((f64::from(rt.scale.y) - from.distance(to)).abs() < 0.05);
        steer(&mut app.world);
        assert_eq!(
            app.world.get::<MoveIntent>(h).unwrap().direction,
            Vec3::ZERO
        );
        let verb = app
            .world
            .query::<(&Aim, &Interactable)>()
            .iter(&app.world)
            .find(|(_, i)| i.enabled)
            .map(|(_, i)| i.verb.clone());
        assert_eq!(verb.as_deref(), Some(PROMPT_LET_GO));
        // Up: pegging (no bent being raised).
        if let Some(w) = app.world.resource_mut::<Works>().0.as_mut() {
            w.bent = None;
            w.heaving = false;
            w.lean[1] = 0.0;
        }
        app.update();
        assert!(!app.world.contains_resource::<OnRope>());
        assert!(app.world.get_entity(rope).is_err());
        let haul = app
            .world
            .get::<AnimationParams>(h)
            .map_or(0.0, |p| p.get(clip::HAUL));
        assert_eq!(haul, 0.0);
        assert_eq!(app.world.resource::<Raised>().hands, 1);
        // Let go early (never hauled): no thanks.
        if let Some(w) = app.world.resource_mut::<Works>().0.as_mut() {
            w.bent = Some(2);
        }
        let near = rope_place(&plot, 2) + DVec3::Y * 0.95;
        crate::flow::place_hero(
            &mut app.world,
            h,
            near - DVec3::Y * 0.95,
            plot.fwd.as_vec3(),
        );
        app.update();
        assert!(take_rope(&mut app.world, h));
        let_go(&mut app.world, false);
        assert!(!app.world.contains_resource::<OnRope>());
        assert_eq!(app.world.resource::<Raised>().hands, 1);
    }
}
