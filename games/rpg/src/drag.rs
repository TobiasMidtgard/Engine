//! Dragging a body clear (the wiki's Stealth, "Bodies and evidence": "Hide bodies in shadows,
//! cupboards, water or crates"). The animation's drag (its round 77): the hero squats at the
//! head of a body lying on its face, gets both hands in under its armpits, lifts its chest
//! and walks backward bent low, the body sliding after it face down.
//!
//! * **Which bodies.** One lying on its face: a knockout's, a kill dropped from above (the
//!   animation's [`clip::DRAG_LIES`]). E at its head: "Drag Hob" (E at its hips still carries
//!   it, [`crate::bodies`]). One on its side is rolled onto its face first: E at its
//!   shoulder, "Roll Hob over" ([`crate::turn_over`]).
//! * **The drag.** Stood at [`clip::DRAG_FROM`] of the body, turned to it, the hero's
//!   `grab_to_drag` and the body's `grabbed_to_drag` on one frame ([`clip::GRAB_SECS`]); then
//!   the hero walks no faster than [`clip::DRAG_SPEED`], always facing the body, and the body
//!   trails at the clip's distance like a sledge on a rope, turned to the hero. E again lets
//!   go (`let_go_drag`, `dropped_from_drag`): it lies on its face where it is. By a chest or a
//!   crate that takes it, E lets go and hides it there.
//! * **What it costs.** Slower than a body on the shoulder, and it scrapes: a
//!   [`NoiseEvent`] of [`SCRAPE_M`] every [`SCRAPE_EVERY_S`] while it moves. A body knifed in
//!   the last [`BLEEDS_H`] hours leaves a smear of blood every [`SMEAR_EVERY_M`] along the
//!   way, found as blood is ([`crate::bodies::smear`]). What it buys: the body goes where it
//!   is dark, behind something, or into a box, low and with the hero's hands on it the whole
//!   way. Story event `dragged_body` (actor the hero, target the body, item `dead` or
//!   `out_cold`) when it is let go.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger, Ragdoll};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::CharacterController;
use engine::world::{MoveIntent, NoiseEvent, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_movement::MovementSet;
use engine_movement::profile::MovementProfile;
use engine_npc::{NpcBrain, NpcOrder};

use crate::flow::hero;

/// The hero gets a body's head this near (m) to drag it.
pub const DRAG_REACH_M: f64 = 1.5;
/// While it moves, the drag scrapes this loud (m) this often (s).
pub const SCRAPE_M: f32 = 6.0;
pub const SCRAPE_EVERY_S: f32 = 1.6;
/// A body knifed this many game hours ago or less smears blood, every this many metres.
pub const BLEEDS_H: f64 = 3.0;
pub const SMEAR_EVERY_M: f64 = 0.7;
/// Where the head of a body lying on its face is, in its frame (m, ×height/1.8): the prompt.
const HEAD_AT: Vec3 = Vec3::new(0.0, 0.3, -1.45);

/// Whether the animation has the drag clips (dragging is offered once it has).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct DragClips(pub bool);

/// Where a drag is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPhase {
    Grabbing,
    Holding,
    /// Lowering it; then into this chest, if one.
    LettingGo(Option<Entity>),
}

/// A body being dragged, and what was put by while it is.
#[derive(Resource, Debug, Clone)]
pub struct Dragging {
    pub body: Entity,
    pub phase: DragPhase,
    pub t: f32,
    profile: Option<MovementProfile>,
    controller: Option<CharacterController>,
    active: Option<bool>,
    /// Where the last smear was left (a body that bleeds), and the scrape's clock.
    smeared_at: Option<DVec3>,
    scrape: f32,
}

/// The body the hero is dragging (or grabbing, or letting go of).
pub fn dragging(world: &World) -> Option<Entity> {
    world.get_resource::<Dragging>().map(|d| d.body)
}

/// A body knifed: when (game hours). Its smears while it is fresh.
#[derive(Component, Debug, Clone, Copy)]
pub struct Bled {
    pub at_h: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Act {
    #[default]
    Drag,
    LetGo,
    Hide,
    Roll,
}

/// The drag prompt: at a body's head, or (dragging) at the hero.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct DragReach {
    body: Option<Entity>,
    chest: Option<Entity>,
    act: Act,
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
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

/// The body's frame: its root and the way its head points (−Z of its frame).
fn frame(world: &World, body: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(body)?;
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

fn hero_feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

/// Whether `body` lies on its face: as its animation lies (a knockout's, a kill from above),
/// else (no animation) as a knockout left it.
pub fn face_down(world: &World, body: Entity) -> bool {
    match world
        .get::<engine_anim::Animator>(body)
        .and_then(|a| a.graph())
    {
        Some(g) => g
            .active_states()
            .iter()
            .any(|s| clip::DRAG_LIES.contains(&s.as_str())),
        None => {
            world.get::<crate::turn_over::FaceDown>(body).is_some()
                || world
                    .get::<crate::takedown::TakenDown>(body)
                    .is_some_and(|t| t.lying && t.how == engine_rpg::takedowns::How::Knockout)
        }
    }
}

/// The hero's hands are full (or the body is spoken for) otherwise.
fn busy(world: &World) -> bool {
    crate::bodies::carrying(world).is_some()
        || crate::bodies::putting_away(world)
        || crate::takedown::busy(world)
        || crate::above::busy(world)
        || crate::bell::busy(world)
        || crate::turn_over::rolling(world)
        || crate::strip::stripping(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
}

/// The nearest body lying on its face whose head the hero is by.
pub fn draggable(world: &mut World, h: Entity) -> Option<Entity> {
    let me = hero_feet(world, h)?;
    let k = crate::takedown::scale(world, h);
    let mut q = world.query::<(Entity, &Transform)>();
    let all: Vec<Entity> = q.iter(world).map(|(e, _)| e).collect();
    all.into_iter()
        .filter(|&e| {
            e != h
                && crate::bodies::body(world, e).is_some()
                && !crate::bodies::hidden(world, e)
                && world.get::<engine_npc::Animal>(e).is_none()
                && face_down(world, e)
        })
        .filter_map(|e| {
            let (root, f) = frame(world, e)?;
            let head = in_frame(root, f, HEAD_AT * k);
            let d = head - me;
            let flat = DVec2::new(d.x, d.z).length();
            (flat <= DRAG_REACH_M && d.y.abs() < 1.2).then_some((e, flat))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// Grabs `body` by the armpits: the hero stood at its head turned to it, both clips on one
/// frame, the body's own walking put by, the hero slowed to the drag.
pub fn grab(world: &mut World, body: Entity) {
    let Some(h) = hero(world) else { return };
    if world.contains_resource::<Dragging>()
        || busy(world)
        || crate::bodies::hidden(world, body)
        || !face_down(world, body)
    {
        return;
    }
    let Some((root, f)) = frame(world, body) else {
        return;
    };
    let k = crate::takedown::scale(world, h);
    let feet = in_frame(root, f, clip::DRAG_FROM * k);
    let face = Quat::from_rotation_y(clip::DRAG_TURN.to_radians()) * f;
    crate::flow::place_hero(world, h, DVec3::new(feet.x, root.y, feet.z), face);
    trigger(world, h, clip::GRAB_TO_DRAG);
    trigger(world, body, clip::GRABBED_TO_DRAG);
    param(world, h, clip::DRAGGING_BODY, 1.0);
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
    let profile = world.get::<MovementProfile>(h).copied();
    if let Some(mut p) = world.get_mut::<MovementProfile>(h) {
        let top = clip::DRAG_SPEED * k;
        p.run_speed = p.run_speed.min(top);
        p.sprint_speed = p.sprint_speed.min(top);
        p.crouch_speed = p.crouch_speed.min(top);
        p.jump_height = 0.0;
        p.air_jumps = 0;
    }
    let bleeds = world
        .get::<Bled>(body)
        .is_some_and(|b| hours(world) - b.at_h <= BLEEDS_H);
    world.insert_resource(Dragging {
        body,
        phase: DragPhase::Grabbing,
        t: 0.0,
        profile,
        controller,
        active,
        smeared_at: bleeds.then_some(root),
        scrape: 0.0,
    });
}

/// Lets go: lowered where it is, then (`into`) tipped into a chest.
pub fn let_go(world: &mut World, into: Option<Entity>) {
    let Some(h) = hero(world) else { return };
    let Some(mut d) = world.get_resource::<Dragging>().cloned() else {
        return;
    };
    if d.phase != DragPhase::Holding {
        return;
    }
    trigger(world, h, clip::LET_GO_DRAG);
    trigger(world, d.body, clip::DROPPED_FROM_DRAG);
    param(world, h, clip::DRAGGING_BODY, 0.0);
    d.phase = DragPhase::LettingGo(into);
    d.t = 0.0;
    world.insert_resource(d);
}

/// Done: the hero's stride given back, the body's walking given back.
fn done(world: &mut World, h: Entity, d: &Dragging) {
    world.remove_resource::<Dragging>();
    param(world, h, clip::DRAGGING_BODY, 0.0);
    if let Some(p) = d.profile {
        world.entity_mut(h).insert(p);
    }
    if world.get_entity(d.body).is_err() {
        return;
    }
    let mut e = world.entity_mut(d.body);
    if let Some(ctl) = d.controller {
        e.insert(ctl);
    }
    if let (Some(a), Some(mut n)) = (d.active, e.get_mut::<engine_npc::Npc>()) {
        n.active = a;
    }
}

/// The body trails the hero; grabbing and letting go play out; a body that comes to or a hero
/// knocked off their feet ends it (`Update`).
fn drag(world: &mut World) {
    let Some(mut d) = world.get_resource::<Dragging>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<Dragging>();
        return;
    };
    if world.get_entity(d.body).is_err() {
        done(world, h, &d);
        return;
    }
    let dt = world.resource::<Time>().delta_secs();
    d.t += dt;
    let k = crate::takedown::scale(world, h);
    let (Some(me), Some((root, f))) = (hero_feet(world, h), frame(world, d.body)) else {
        return;
    };
    let body = d.body;
    let hold = |world: &mut World, at: DVec3, head: Vec3| {
        if let Some(mut t) = world.get_mut::<Transform>(body) {
            t.translation = at;
            if let Some(r) = engine::core::transform::look_rotation(head, Vec3::Y) {
                t.rotation = r;
            }
        }
        if let Some(mut b) = world.get_mut::<NpcBrain>(body) {
            b.order = Some(NpcOrder::Hold { at });
        }
    };
    // Come to under the hero's hands: they twist free (takedown.rs gets them up).
    if crate::bodies::body(world, d.body).is_none() && d.phase != DragPhase::Grabbing {
        trigger(world, d.body, clip::DROPPED_FROM_DRAG);
        done(world, h, &d);
        return;
    }
    match d.phase {
        DragPhase::Grabbing => {
            hold(world, root, f);
            if d.t >= clip::GRAB_SECS {
                d.phase = DragPhase::Holding;
                d.t = 0.0;
            }
        }
        DragPhase::Holding => {
            // The body on a rope behind the hero's hands: the clip's distance, its head to them.
            let reach = f64::from(clip::DRAG_FROM.length() * k);
            let away = (root - me).with_y(0.0);
            let dir = if away.length() > 1e-3 {
                away.normalize()
            } else {
                (-f).as_dvec3()
            };
            let at = me + dir * reach;
            let floor = world
                .get_resource::<engine::world::Ground>()
                .and_then(|g| g.0.height(DVec3::new(at.x, me.y + 1.0, at.z)))
                .filter(|y| (y - me.y).abs() < 0.6)
                .unwrap_or(me.y);
            let at = DVec3::new(at.x, floor, at.z);
            let moved = (at - root).with_y(0.0).length();
            hold(world, at, (-dir).as_vec3());
            if moved > 1e-3 {
                d.scrape -= dt;
                if d.scrape <= 0.0 {
                    d.scrape = SCRAPE_EVERY_S;
                    world.write_message(NoiseEvent {
                        position: at + DVec3::Y * 0.2,
                        radius: SCRAPE_M,
                        source: Some(h),
                    });
                }
            }
            // A smear where the chest drags (just behind the hands).
            if let Some(last) = d.smeared_at {
                let chest = in_frame(at, (-dir).as_vec3(), Vec3::new(0.0, 0.0, -k));
                if chest.distance(last) >= SMEAR_EVERY_M {
                    let along = (chest - last).as_vec3().with_y(0.0);
                    crate::bodies::smear(
                        world,
                        chest,
                        along,
                        d.body.to_bits() ^ d.t.to_bits() as u64,
                    );
                    d.smeared_at = Some(chest);
                }
            }
        }
        DragPhase::LettingGo(into) => {
            hold(world, root, f);
            if d.t >= clip::LET_GO_SECS {
                let kind = crate::bodies::body(world, d.body).unwrap_or("out_cold");
                world.write_message(StoryEvent {
                    kind: "dragged_body".into(),
                    actor: Some(h),
                    target: Some(d.body),
                    item: kind.into(),
                    ..Default::default()
                });
                let held = world.get::<crate::takedown::TakenDown>(d.body).is_some();
                if !held
                    && let Some(mut b) = world.get_mut::<NpcBrain>(d.body)
                    && matches!(b.order, Some(NpcOrder::Hold { .. }))
                {
                    b.order = None;
                }
                done(world, h, &d);
                if let Some(c) = into {
                    crate::bodies::start_hiding(world, d.body, c);
                }
                return;
            }
        }
    }
    world.insert_resource(d);
}

/// Dragging, the hero faces the body and neither runs, jumps, swings nor crouches; grabbing
/// and letting go it stands (`FixedUpdate`, between the movement's intent and its acting).
fn steer(world: &mut World) {
    let Some(d) = world.get_resource::<Dragging>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else { return };
    let (Some(me), Some(b)) = (
        hero_feet(world, h),
        world.get::<Transform>(d.body).map(|t| t.translation),
    ) else {
        return;
    };
    let to = (b - me).as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        if d.phase != DragPhase::Holding {
            i.direction = Vec3::ZERO;
        }
        i.look = Some(to);
        i.sprint = false;
        i.jump = false;
        i.crouch = false;
        i.dash_to = None;
        i.block = false;
        i.attack = None;
    }
}

/// Offers the drag at a body's head, and while dragging, letting go or hiding it in a chest
/// by the hero (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let reach = {
        let mut q = world.query::<(Entity, &DragReach)>();
        q.iter(world).next().map(|(e, r)| (e, *r))
    };
    let clips = world.get_resource::<DragClips>().is_some_and(|c| c.0);
    let now = match world.get_resource::<Dragging>().map(|d| (d.body, d.phase)) {
        Some((b, DragPhase::Holding)) => match crate::bodies::chest_near(world, h) {
            Some(c) => DragReach {
                body: Some(b),
                chest: Some(c),
                act: Act::Hide,
            },
            None => DragReach {
                body: Some(b),
                chest: None,
                act: Act::LetGo,
            },
        },
        Some(_) => DragReach::default(),
        None if !clips || busy(world) => DragReach::default(),
        None => match draggable(world, h) {
            Some(b) => DragReach {
                body: Some(b),
                chest: None,
                act: Act::Drag,
            },
            // One on its side: rolled onto its face first.
            None => match world
                .get_resource::<crate::turn_over::RollClips>()
                .is_some_and(|c| c.0)
                .then(|| crate::turn_over::rollable(world, h))
                .flatten()
            {
                Some(b) => DragReach {
                    body: Some(b),
                    chest: None,
                    act: Act::Roll,
                },
                None => DragReach::default(),
            },
        },
    };
    let (re, was) = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("drag body"),
                    DragReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Drag".into(),
                        reach_m: 2.0,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, DragReach::default())
        }
    };
    if now != was {
        let verb = now.body.map(|b| {
            let name = name_of(world, b);
            match (now.act, now.chest) {
                (Act::Hide, Some(c)) => crate::bodies::hide_verb(world, b, c),
                (Act::LetGo, _) => format!("Let go of {name}"),
                (Act::Roll, _) => format!("Roll {name} over"),
                _ => format!("Drag {name}"),
            }
        });
        if let Some(mut i) = world.get_mut::<Interactable>(re) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(re).insert(now);
    }
    let k = crate::takedown::scale(world, h);
    let spot = match now.act {
        Act::LetGo | Act::Hide => hero_feet(world, h).map(|p| p + DVec3::Y * 0.5),
        Act::Drag => now
            .body
            .and_then(|b| frame(world, b))
            .map(|(root, f)| in_frame(root, f, HEAD_AT * k)),
        Act::Roll => now.body.and_then(|b| crate::turn_over::prompt_at(world, b)),
    };
    if now.body.is_some()
        && let Some(p) = spot
    {
        let t = Transform::from_translation(p);
        world.entity_mut(re).insert((t, GlobalTransform::from(t)));
    }
}

/// E at the prompt (`Update`).
fn use_drag(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        let Some(r) = world.get::<DragReach>(u.target).copied() else {
            continue;
        };
        match (r.act, r.body) {
            (Act::Drag, Some(b)) => grab(world, b),
            (Act::LetGo, Some(_)) => let_go(world, None),
            (Act::Hide, Some(_)) => let_go(world, r.chest),
            (Act::Roll, Some(b)) => {
                crate::turn_over::roll(world, b);
            }
            _ => {}
        }
    }
}

/// Whether the animation has the drag clips yet (`Update`, now and then).
fn see_clips(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 2.0;
    let has = world
        .get_resource::<engine_anim::AnimationLibrary>()
        .is_some_and(|l| l.clip(clip::GRAB_TO_DRAG).is_some());
    if has && !world.get_resource::<DragClips>().is_some_and(|c| c.0) {
        world.insert_resource(DragClips(true));
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<DragClips>()
        .add_systems(Update, (see_clips, offer, use_drag, drag).chain())
        .add_systems(
            FixedUpdate,
            steer.after(MovementSet::Intent).before(MovementSet::Act),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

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
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        crate::lids::register(&mut app);
        crate::takedown::register(&mut app);
        crate::bodies::register(&mut app);
        register(&mut app);
        app.insert_resource(DragClips(true));
        app
    }

    fn hero_at(app: &mut App, p: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                MovementProfile::default(),
                Transform::from_translation(p + DVec3::Y * 0.95),
            ))
            .id()
    }

    /// Someone knocked out face down at `p`, their head toward `head`.
    fn knocked_out(
        app: &mut App,
        name: &str,
        p: DVec3,
        head: Vec3,
        how: engine_rpg::takedowns::How,
    ) -> Entity {
        let e = app
            .world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p)
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, head)),
                engine_rpg::Vitals::default(),
                NpcBrain::default(),
            ))
            .id();
        let b = engine_rpg::takedowns::brew("takedown.knockout").unwrap();
        engine_rpg::potions::give(
            &mut app.world,
            e,
            &b,
            engine_rpg::Quality::Common,
            None,
            0.0,
        );
        app.world.entity_mut(e).insert(crate::takedown::TakenDown {
            how,
            lying: true,
            in_bed: false,
            order: None,
            cold: true,
        });
        app.update_n(3);
        e
    }

    /// At the head of one knocked out on their face the hero grabs them (stood at the clip's
    /// spot, turned to them, slowed), drags them off backward with the body trailing head
    /// first at the clip's distance, and lets go: they lie there, the stride given back.
    /// One choked onto their side can't be dragged.
    #[test]
    fn a_body_on_its_face_is_dragged_off_by_the_armpits_and_let_go() {
        let mut app = app();
        let body = knocked_out(
            &mut app,
            "Hob",
            DVec3::ZERO,
            Vec3::NEG_Z,
            engine_rpg::takedowns::How::Knockout,
        );
        let side = knocked_out(
            &mut app,
            "Wat",
            DVec3::new(20.0, 0.0, 0.0),
            Vec3::NEG_Z,
            engine_rpg::takedowns::How::Choke,
        );
        let h = hero_at(&mut app, DVec3::new(0.3, 0.0, -2.2));
        let profile = *app.world.get::<MovementProfile>(h).unwrap();
        assert_eq!(draggable(&mut app.world, h), Some(body));
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(20.2, 0.95, -2.2);
        assert_eq!(draggable(&mut app.world, h), None, "on their side");
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(0.3, 0.95, -2.2);
        grab(&mut app.world, side);
        assert!(dragging(&app.world).is_none(), "not one on their side");
        grab(&mut app.world, body);
        // At the head (the clip's spot: 1.85 m beyond it), facing back along the body.
        let me = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        let want = DVec3::new(0.0, 0.0, -f64::from(clip::DRAG_FROM.length()));
        assert!(me.distance(want) < 0.01, "{me} not {want}");
        let facing = crate::flow::facing(&app.world, h);
        assert!(facing.dot(Vec3::Z) > 0.99, "turned to the body: {facing}");
        assert_eq!(
            app.world
                .get::<AnimationParams>(h)
                .unwrap()
                .get(clip::DRAGGING_BODY),
            1.0
        );
        let p = *app.world.get::<MovementProfile>(h).unwrap();
        assert!(p.run_speed <= clip::DRAG_SPEED + 1e-4 && p.jump_height == 0.0);
        app.update_n((clip::GRAB_SECS / 0.05) as usize + 2);
        assert_eq!(app.world.resource::<Dragging>().phase, DragPhase::Holding);
        // Backed off 4 m: the body trails at the clip's distance, its head to the hero.
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(0.0, 0.95, -6.0);
        app.update();
        let b = *app.world.get::<Transform>(body).unwrap();
        let me = DVec3::new(0.0, 0.0, -6.0);
        assert!(
            (b.translation.distance(me) - f64::from(clip::DRAG_FROM.length())).abs() < 0.05,
            "{}",
            b.translation
        );
        let head = (b.rotation * Vec3::NEG_Z).with_y(0.0).normalize();
        assert!(
            head.dot((me - b.translation).as_vec3().normalize()) > 0.99,
            "head to the hero"
        );
        let_go(&mut app.world, None);
        app.update_n((clip::LET_GO_SECS / 0.05) as usize + 2);
        assert!(dragging(&app.world).is_none());
        assert_eq!(*app.world.get::<MovementProfile>(h).unwrap(), profile);
        assert!(app.world.get::<Transform>(body).unwrap().translation.z < -3.0);
        assert!(engine_rpg::potions::has(&app.world, body, "out_cold"));
    }

    /// A body knifed lately leaves a smear of blood along the way; one long dead, none.
    #[test]
    fn a_fresh_kill_dragged_leaves_a_smear_of_blood() {
        let mut app = app();
        let body = knocked_out(
            &mut app,
            "Hob",
            DVec3::ZERO,
            Vec3::NEG_Z,
            engine_rpg::takedowns::How::Knockout,
        );
        let now = hours(&app.world);
        app.world.entity_mut(body).insert(Bled { at_h: now });
        let h = hero_at(&mut app, DVec3::new(0.0, 0.0, -2.0));
        grab(&mut app.world, body);
        app.update_n((clip::GRAB_SECS / 0.05) as usize + 2);
        let pools = |app: &mut App| {
            app.world
                .query::<&crate::bodies::Blood>()
                .iter(&app.world)
                .count()
        };
        let before = pools(&mut app);
        for i in 1..=8 {
            app.world.get_mut::<Transform>(h).unwrap().translation =
                DVec3::new(0.0, 0.95, -1.85 - 0.5 * f64::from(i));
            app.update();
        }
        let smears = pools(&mut app) - before;
        assert!((4..=8).contains(&smears), "{smears} smears over 4 m");
    }
}
