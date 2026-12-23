//! The dead carried off (the animation's stretcher, its round 79). A body found dead isn't
//! left lying where it fell:
//!
//! * **Sent for.** Once a dead body has been found (`found_body`, or a guard's view of it,
//!   `viewed`), after [`AFTER_S`] (the alarm over it done) the two nearest of the watch who
//!   are free within [`CALL_M`] are sent with the stretcher kept by the shrine ([`RACK_AT`]);
//!   with fewer than two of the watch about, the shrine's sexton and his lad come
//!   ([`SEXTONS`]). No shrine near, nobody comes.
//! * **Fetched.** The two walk to it and take an end each (the front one ahead, the back one
//!   [`clip::BEARER_SPAN`] behind, facing the way they will go), lift it together
//!   (`lift_stretcher`, `carrying_stretcher`) and carry it to the body at a slow walk
//!   ([`PACE`]), the back one in the front one's steps.
//! * **Laid on.** They come in alongside the body and set the stretcher down on its left, go
//!   round to its right (the one ahead round its feet to its knees, the one behind round its
//!   head to its shoulders) and lay it on together, the animation's loading clips
//!   (`load_stretcher`, [`LAY_S`]): down on their heels, hands slid under its back and knees,
//!   up with it to the waist, a step in over the poles and down onto the bed
//!   (`laid_on_stretcher`, then `on_stretcher`). Back round to their ends, up again, and it is
//!   carried to the shrine and laid before the altar ([`BIER_AT`]).
//! * **Buried.** Those laid out at the shrine are buried at [`BURY_HOUR`] the next morning
//!   (gone; the stretcher back by the shrine). A villager of the town is the town's to bury
//!   (`npc::funeral`, from their home); they are taken from the shrine then.
//!
//! The body moved, hidden or carried before they come, or a bearer struck down, and they set
//! it down where they are and go back to what they were doing. Story events `carried_off`
//! (actor the body, target the front bearer), `laid_out` (actor the body, place the shrine),
//! `buried` (actor the body, item its name).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::StoryEvent;
use engine::world::animation::{AnimationParams, AnimationTrigger, Ragdoll};
use engine::world::physics::CharacterController;
use engine_anim::build::humanoid as clip;
use engine_anim::stretcher::{Stretcher, spawn_stretcher};
use engine_npc::{NpcBrain, NpcMotor, NpcOrder};
use serde_json::json;

/// After a body is found dead, the bearers are sent this long after (s).
pub const AFTER_S: f32 = 45.0;
/// The watch this near the body (m) are sent; the shrine must be this near too.
pub const CALL_M: f64 = 220.0;
/// They carry it at this pace (m/s, × height / 1.8).
pub const PACE: f32 = 1.0;
/// Laying it on the stretcher together (s): the animation's loading clips.
pub const LAY_S: f32 = clip::LOAD_SECS;
/// The laid-out are buried at this hour the next morning.
pub const BURY_HOUR: f64 = 10.0;
/// Where the stretcher is kept, in the shrine's frame (its altar's: the front toward +Z, the
/// benches): on the grass to its east side, its front toward the lane.
pub const RACK_AT: Vec3 = Vec3::new(2.4, 0.0, 0.4);
/// Where the dead are laid, in the same frame: before the altar, between it and the benches,
/// across the way.
pub const BIER_AT: Vec3 = Vec3::new(0.0, 0.0, 1.9);
/// The shrine's sexton and his lad (person records), when the watch are too few.
pub const SEXTONS: [&str; 2] = ["sexton", "sexton_lad"];
/// The altar's middle over the ground (village.rs builds it 0.18–1.0 m up).
const ALTAR_MID_Y: f64 = 0.59;
/// A walk to a spot ends this near it (m); a leg not done in this long is ended where it is (s).
const THERE_M: f64 = 0.7;
const LEG_S: f32 = 90.0;
/// The front bearer comes in along the body's line from this far back (m): the back one follows
/// straight in behind.
const RUN_IN_M: f64 = 3.0;
/// A walk-in snapped onto the spot if this near (m).
const SNAP_M: f64 = 1.6;
/// Going round the body, each passes this far beyond its end of the stretcher, and this far
/// out on the body's right (m, × height / 1.8), so as not to step over it.
const ROUND_PAST_M: f64 = 0.35;
const ROUND_OUT_M: f64 = 0.55;
/// Walking round at this pace (m/s, × height / 1.8); a walk round not done in this long is
/// ended on its spot (s).
const ROUND_PACE: f64 = 1.1;
const ROUND_S: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leg {
    /// To the stretcher, then with it empty to the body.
    Fetch,
    /// With the body on it to the shrine.
    Bear,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BearPhase {
    /// Both walking to their ends of the stretcher where it lies.
    ToEnds,
    /// Lifting it together.
    Lifting(Leg),
    /// Carrying it: the front one toward `waypoint` (then the spot).
    Carrying(Leg, bool),
    /// Setting it down.
    Setting(Leg),
    /// Walking round the body: to its right side to lay it on (`true`), or back to their ends
    /// of the stretcher to lift it (`false`).
    Round(bool),
    /// Laying it on together.
    Laying,
}

/// Two carrying a body off (a resource per job is one at a time; the watch carry one at once).
#[derive(Component, Debug, Clone)]
pub struct Bearing {
    pub body: Entity,
    pub front: Entity,
    pub back: Entity,
    pub stretcher: Entity,
    pub phase: BearPhase,
    pub t: f32,
    /// Where the body lay when they were sent (feet), and the head's way.
    pub lay: (DVec3, Vec3),
    /// The shrine's frame: its altar's ground point and rotation.
    pub shrine: (DVec3, Quat),
    /// The front one's walked way (feet), for the back one to walk in.
    trail: Vec<DVec3>,
    /// How far along its way round each one is (0 the turn, 1 the spot, 2 there).
    way: [usize; 2],
    hired: [bool; 2],
    put_by: [PutBy; 2],
    body_put_by: PutBy,
}

/// What a bearer (or the body) had before, given back after.
#[derive(Debug, Clone, Copy, Default)]
struct PutBy {
    order: Option<NpcOrder>,
    motor: Option<NpcMotor>,
    controller: Option<CharacterController>,
    active: Option<bool>,
}

/// The back bearer of a job (the job is on the front one).
#[derive(Component, Debug, Clone, Copy)]
pub struct BackBearer {
    pub front: Entity,
}

/// A body on a stretcher being carried.
#[derive(Component, Debug, Clone, Copy)]
pub struct OnStretcher;

/// A body found dead, waiting for its bearers: since when (s of the game's time).
#[derive(Component, Debug, Clone, Copy)]
pub struct AwaitsBearers {
    pub since: f64,
}

/// A body laid out at the shrine: since when (game hours).
#[derive(Component, Debug, Clone, Copy)]
pub struct LaidOut {
    pub at_h: f64,
    pub stretcher: Entity,
}

/// One of the shrine's sexton pair, brought in for a job: sent off when it ends.
#[derive(Component, Debug, Clone, Copy)]
struct Hired {
    gone_at: Option<f64>,
}

/// Whether `e` is carrying a body off.
pub fn bearing(world: &World, e: Entity) -> bool {
    world.get::<Bearing>(e).is_some()
        || world
            .get::<BackBearer>(e)
            .is_some_and(|b| world.get::<Bearing>(b.front).is_some())
}

/// Whether `body` is on a stretcher, or laid out.
pub fn borne(world: &World, body: Entity) -> bool {
    world.get::<LaidOut>(body).is_some() || world.get::<OnStretcher>(body).is_some()
}

fn now_s(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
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

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn facing(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::NEG_Z, |t| {
        (t.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z)
    })
}

fn place(world: &mut World, e: Entity, at: DVec3, face: Vec3) {
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation = at;
        if let Some(r) = engine::core::transform::look_rotation(face, Vec3::Y) {
            t.rotation = r;
        }
    }
}

fn hold(world: &mut World, e: Entity, at: DVec3) {
    if let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(NpcOrder::Hold { at });
    }
}

/// Sends `e` walking to `at`, facing `face` there.
fn walk(world: &mut World, e: Entity, at: DVec3, face: Vec3) {
    let ok = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [at.x + f64::from(face.x), at.y, at.z + f64::from(face.z)],
               "run": false, "name": "rpg.bear"}),
    )
    .is_ok();
    if !ok && let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(NpcOrder::MoveTo { at });
    }
}

fn errand_off(world: &mut World, e: Entity) {
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "off": true}),
    );
}

/// The shrine's frame: its altar's ground point and rotation (front toward +Z).
fn shrine(world: &mut World) -> Option<(DVec3, Quat)> {
    let mut q = world.query::<(&Name, &Transform)>();
    q.iter(world)
        .find(|(n, _)| n.as_str() == "westend shrine altar")
        .map(|(_, t)| (t.translation - DVec3::Y * ALTAR_MID_Y, t.rotation))
}

/// Where the stretcher lies by the shrine (its middle on the ground), if there is a shrine.
pub(crate) fn rack_at(world: &mut World) -> Option<DVec3> {
    shrine(world).map(|s| rack(s).translation)
}

fn in_shrine(s: (DVec3, Quat), local: Vec3) -> DVec3 {
    s.0 + (s.1 * local).as_dvec3()
}

/// The stretcher at the rack: its transform (lying, the front toward the lane).
fn rack(s: (DVec3, Quat)) -> Transform {
    Transform::from_translation(in_shrine(s, RACK_AT)).with_rotation(s.1)
}

/// The bier before the altar: the stretcher across the way, the front toward the east side.
fn bier(s: (DVec3, Quat)) -> Transform {
    Transform::from_translation(in_shrine(s, BIER_AT))
        .with_rotation(s.1 * Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2))
}

/// Where the front and back bearers stand to take a stretcher lying at `t` (feet), and their
/// facing (its front).
fn ends(t: &Transform, k: f32) -> (DVec3, DVec3, Vec3) {
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let ahead = f64::from((clip::STRETCHER_LENGTH * 0.5 + clip::GRIP_Z[0]) * k);
    let behind = f64::from((clip::STRETCHER_LENGTH * 0.5 - clip::GRIP_Z[1]) * k);
    let g = DVec3::new(t.translation.x, t.translation.y, t.translation.z);
    (g + f.as_dvec3() * ahead, g - f.as_dvec3() * behind, f)
}

/// The frame of a body lying at `lay` that the loading clips are made in: its middle on the
/// ground (its root at the feet, the head ~1.5 m on) and +Z toward the head, as
/// `on_stretcher` lays it.
fn body_frame(lay: (DVec3, Vec3)) -> (DVec3, Quat) {
    let (root, head) = lay;
    let mid = root + head.as_dvec3() * 0.8;
    let r = engine::core::transform::look_rotation(-head, Vec3::Y).unwrap_or_default();
    (mid, r)
}

/// A point in a body's frame (m, × `k`) in the world.
fn in_body(f: (DVec3, Quat), local: Vec3, k: f32) -> DVec3 {
    f.0 + (f.1 * (local * k)).as_dvec3()
}

/// Where the stretcher comes down for `body` lying at `lay`: on its left, where the loading
/// clips lay it on ([`clip::LOAD_MOVE`]), its front toward the body's feet.
fn beside(lay: (DVec3, Vec3), k: f32) -> Transform {
    let f = body_frame(lay);
    Transform::from_translation(in_body(f, clip::LOAD_MOVE.with_y(0.0), k)).with_rotation(f.1)
}

/// Where each bearer stands to lay the body on (in end order: the front one at its knees, the
/// back one at its shoulders, on its right) and the way both face (across it, toward the
/// stretcher).
fn loaders(lay: (DVec3, Vec3), k: f32) -> ([DVec3; 2], Vec3) {
    let f = body_frame(lay);
    let spots = [0, 1].map(|i| in_body(f, clip::LOADER_AT[i], k));
    let turn = Quat::from_rotation_y(clip::LOADER_TURN.to_radians());
    let face = (f.1 * turn * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_X);
    (spots, face)
}

/// Each bearer's way round the body (a turn past its end of the stretcher, out on the body's
/// right, then the spot): to where they lay it on (`to_side`), or back to their ends.
fn way_round(b: &Bearing, to_side: bool, k: f32) -> [[DVec3; 2]; 2] {
    let f = body_frame(b.lay);
    let (fa, ba, _) = ends(&beside(b.lay, k), k);
    let (spots, _) = loaders(b.lay, k);
    let kk = f64::from(k);
    let out = f64::from(clip::LOADER_AT[0].x.max(clip::LOADER_AT[1].x) * k).max(ROUND_OUT_M * kk);
    let ends = [fa, ba];
    [0, 1].map(|i| {
        let z = f64::from((f.1.inverse() * (ends[i] - f.0).as_vec3()).z);
        let turn = DVec3::new(out, 0.0, z + z.signum() * ROUND_PAST_M * kk);
        let turn = f.0 + (f.1 * turn.as_vec3()).as_dvec3();
        [turn, if to_side { spots[i] } else { ends[i] }]
    })
}

/// Walks `e` (its own walking put by) toward `to` at the round pace, facing the way, its legs
/// walking; whether it is there.
fn step_round(world: &mut World, e: Entity, to: DVec3, dt: f32, k: f32) -> bool {
    let Some(p) = feet(world, e) else { return true };
    let d = to - p;
    let flat = d.with_y(0.0).length();
    let step = ROUND_PACE * f64::from(k) * f64::from(dt);
    if flat <= step.max(1e-3) {
        let face = facing(world, e);
        place(world, e, to, face);
        hold(world, e, to);
        return true;
    }
    let at = p + d * (step / flat);
    let face = d.with_y(0.0).as_vec3().normalize_or(facing(world, e));
    place(world, e, at, face);
    hold(world, e, at);
    param(world, e, "speed", (ROUND_PACE * f64::from(k)) as f32);
    false
}

/// Down, out of it, or gone.
fn out_of_it(world: &World, e: Entity) -> bool {
    world.get::<Transform>(e).is_none()
        || crate::bodies::body(world, e).is_some()
        || crate::bodies::hidden(world, e)
        || engine_rpg::takedowns::senseless(world, e)
}

/// Taken up with something of the game's.
fn busy(world: &World, e: Entity) -> bool {
    bearing(world, e)
        || crate::helped::helping(world, e)
        || world.get::<crate::searches::Searching>(e).is_some()
        || world.get::<crate::searches::Rousing>(e).is_some()
        || world.get::<crate::alarm::Alarming>(e).is_some()
        || world.get::<crate::bell::Ringing>(e).is_some()
        || world.get::<crate::bodies::Waking>(e).is_some()
}

/// The two nearest free of the watch to `p` within [`CALL_M`].
fn free_watch(world: &mut World, p: DVec3) -> Vec<Entity> {
    let mut q = world.query::<(Entity, &Transform)>();
    let all: Vec<(Entity, DVec3)> = q.iter(world).map(|(e, t)| (e, t.translation)).collect();
    let mut near: Vec<(f64, Entity)> = all
        .into_iter()
        .filter(|(e, at)| {
            at.distance(p) <= CALL_M
                && crate::patrols::is_guard(world, *e)
                && !out_of_it(world, *e)
                && !busy(world, *e)
                && !crate::takedown::asleep_in_bed(world, *e)
        })
        .map(|(e, at)| (at.distance(p), e))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().take(2).map(|(_, e)| e).collect()
}

/// Brings in one of the shrine's sexton pair at `at`.
fn hire(world: &mut World, id: &str, at: DVec3) -> Option<Entity> {
    let def = crate::people::records(world).0.get(id).cloned()?;
    let e = crate::people::spawn(world, &def, Some(at)).ok()?;
    world.entity_mut(e).insert(Hired { gone_at: None });
    Some(e)
}

/// Sends `front` and `back` for `body` with the stretcher. Returns the job's entity (on the
/// front bearer), or none if it can't be done.
pub fn send(world: &mut World, body: Entity, front: Entity, back: Entity) -> bool {
    let Some(s) = shrine(world) else { return false };
    send_with(world, body, front, back, s, [false, false])
}

fn send_with(
    world: &mut World,
    body: Entity,
    front: Entity,
    back: Entity,
    s: (DVec3, Quat),
    hired: [bool; 2],
) -> bool {
    let Some(bt) = world.get::<Transform>(body).copied() else {
        return false;
    };
    if front == back || bearing(world, front) || bearing(world, back) || borne(world, body) {
        return false;
    }
    let head = (bt.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let rack = rack(s);
    let stretcher = spawn_stretcher(world, rack, front, back, None);
    let k = crate::takedown::scale(world, front);
    let (fa, ba, f) = ends(&rack, k);
    let mut put_by = [PutBy::default(); 2];
    for (i, e) in [front, back].into_iter().enumerate() {
        put_by[i].order = world.get::<NpcBrain>(e).and_then(|b| b.order);
        put_by[i].motor = world.get::<NpcMotor>(e).copied();
        param(world, e, clip::STRETCHER_END, i as f32);
    }
    walk(world, front, fa, f);
    walk(world, back, ba, f);
    world.entity_mut(body).remove::<AwaitsBearers>();
    world.entity_mut(back).insert(BackBearer { front });
    world.entity_mut(front).insert(Bearing {
        body,
        front,
        back,
        stretcher,
        phase: BearPhase::ToEnds,
        t: 0.0,
        lay: (bt.translation, head),
        shrine: s,
        trail: Vec::new(),
        way: [0, 0],
        hired,
        put_by,
        body_put_by: PutBy::default(),
    });
    true
}

/// A found dead body waits for its bearers ([`AwaitsBearers`]) (`Update`).
fn heard_found(world: &mut World, mut seen: Local<MessageCursor<StoryEvent>>) {
    let found: Vec<Entity> = match world.get_resource::<Messages<StoryEvent>>() {
        Some(m) => seen
            .read(m)
            .filter(|e| {
                (e.kind == "found_body" && e.item == "dead")
                    || e.kind == "viewed"
                    || e.kind == "found_dead"
            })
            .filter_map(|e| e.actor)
            .collect(),
        None => return,
    };
    let now = now_s(world);
    for b in found {
        if world.get_entity(b).is_ok()
            && world.get::<AwaitsBearers>(b).is_none()
            && !borne(world, b)
            && world.get::<crate::Hero>(b).is_none()
        {
            world.entity_mut(b).insert(AwaitsBearers { since: now });
        }
    }
}

/// Sends for the bearers once a found body has waited long enough (`Update`, now and then).
fn send_for(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 1.0;
    let now = now_s(world);
    let due: Vec<Entity> = world
        .query::<(Entity, &AwaitsBearers)>()
        .iter(world)
        .filter(|(_, a)| now - a.since >= f64::from(AFTER_S))
        .map(|(e, _)| e)
        .collect();
    for body in due {
        let gone = world.get_entity(body).is_err()
            || crate::bodies::body(world, body) != Some("dead")
            || crate::bodies::hidden(world, body)
            || crate::bodies::carrying(world) == Some(body)
            || crate::drag::dragging(world) == Some(body);
        if gone {
            if world.get_entity(body).is_ok() {
                world.entity_mut(body).remove::<AwaitsBearers>();
            }
            continue;
        }
        let Some(bp) = feet(world, body) else {
            continue;
        };
        let Some(s) = shrine(world).filter(|s| s.0.distance(bp) <= CALL_M) else {
            world.entity_mut(body).remove::<AwaitsBearers>();
            continue;
        };
        let mut two = free_watch(world, bp);
        let mut hired = [false, false];
        let rack_at = rack(s).translation;
        for id in SEXTONS {
            if two.len() >= 2 {
                break;
            }
            let at = rack_at + DVec3::new(two.len() as f64 * 0.8 + 1.0, 0.0, 0.6);
            if let Some(e) = hire(world, id, at) {
                hired[two.len()] = true;
                two.push(e);
            }
        }
        if two.len() == 2 {
            send_with(world, body, two[0], two[1], s, hired);
        } else {
            // Nobody to carry it: they'll try again in a while.
            world.entity_mut(body).insert(AwaitsBearers { since: now });
        }
    }
}

/// Lays the stretcher's carry on both: the lift (or set-down) on one frame.
fn both(world: &mut World, b: &Bearing, name: &str, carrying: f32) {
    for e in [b.front, b.back] {
        trigger(world, e, name);
        param(world, e, clip::CARRYING_STRETCHER, carrying);
    }
}

/// The back bearer walks off the front one's own feet: put by while it does.
fn take_back(world: &mut World, b: &mut Bearing) {
    take(world, b, 1);
}

/// A bearer's own walking put by (`i` in end order), while the job moves it.
fn take(world: &mut World, b: &mut Bearing, i: usize) {
    let who = [b.front, b.back][i];
    let mut e = world.entity_mut(who);
    if b.put_by[i].controller.is_none() {
        b.put_by[i].controller = e.take::<CharacterController>();
    }
    if b.put_by[i].active.is_none() {
        b.put_by[i].active = e.get_mut::<engine_npc::Npc>().map(|mut n| {
            let was = n.active;
            n.active = false;
            was
        });
    }
}

/// The front bearer's own walking given back (it leads the way with the stretcher).
fn give_front(world: &mut World, b: &mut Bearing) {
    let mut p = PutBy {
        controller: b.put_by[0].controller.take(),
        active: b.put_by[0].active.take(),
        ..Default::default()
    };
    give_back(world, b.front, &mut p, false);
}

fn give_back(world: &mut World, e: Entity, p: &mut PutBy, order: bool) {
    let Ok(mut m) = world.get_entity_mut(e) else {
        return;
    };
    if let Some(c) = p.controller.take() {
        m.insert(c);
    }
    if let (Some(a), Some(mut n)) = (p.active.take(), m.get_mut::<engine_npc::Npc>()) {
        n.active = a;
    }
    if let Some(mo) = p.motor.take() {
        m.insert(mo);
    }
    if order && let Some(mut br) = m.get_mut::<NpcBrain>() {
        br.order = p.order;
    }
}

/// Slows the front bearer to the pace of two with a stretcher.
fn slow(world: &mut World, e: Entity) {
    let k = crate::takedown::scale(world, e);
    if let Some(mut m) = world.get_mut::<NpcMotor>(e) {
        let pace = PACE * k;
        m.walk_speed = m.walk_speed.min(pace);
        m.run_speed = m.run_speed.min(pace);
        m.sprint_speed = m.sprint_speed.min(pace);
    }
}

/// Keeps the back bearer on the front one's walked way, the span behind (`k` its size), and
/// its legs walking as fast as it moves.
fn follow(world: &mut World, b: &mut Bearing, dt: f32) {
    let Some(fp) = feet(world, b.front) else {
        return;
    };
    if b.trail.last().is_none_or(|l| l.distance(fp) > 0.04) {
        b.trail.push(fp);
    }
    let span = f64::from(clip::BEARER_SPAN * crate::takedown::scale(world, b.front));
    // Back along the trail from the front's feet.
    let mut left = span;
    let mut at = None;
    let mut toward = fp;
    for w in b.trail.windows(2).rev() {
        let (a, c) = (w[0], w[1]);
        let seg = a.distance(c);
        if seg >= left {
            at = Some(c + (a - c) * (left / seg.max(1e-6)));
            toward = c;
            break;
        }
        left -= seg;
    }
    let Some(at) = at else { return };
    // The trail behind that point is walked: drop it.
    let keep = b
        .trail
        .iter()
        .rposition(|p| p.distance(at) >= span * 0.5 && p.distance(fp) > span)
        .unwrap_or(0);
    if keep > 0 {
        b.trail.drain(..keep);
    }
    let was = feet(world, b.back).unwrap_or(at);
    let face = (toward - at)
        .with_y(0.0)
        .as_vec3()
        .normalize_or(facing(world, b.front));
    place(world, b.back, at, face);
    hold(world, b.back, at);
    let speed = if dt > 0.0 {
        ((at - was).with_y(0.0).length() / f64::from(dt)) as f32
    } else {
        0.0
    };
    param(world, b.back, "speed", speed);
}

/// Ends a job where it is: the stretcher left where it lies (the body on it, if it is), the
/// bearers back to what they were doing, the hired sent off.
fn end(world: &mut World, b: Bearing, laid: bool) {
    if world.get_entity(b.front).is_ok() {
        world.entity_mut(b.front).remove::<Bearing>();
    }
    if world.get_entity(b.back).is_ok() {
        world.entity_mut(b.back).remove::<BackBearer>();
    }
    if world.get_entity(b.body).is_ok() {
        world.entity_mut(b.body).remove::<OnStretcher>();
    }
    for (i, e) in [b.front, b.back].into_iter().enumerate() {
        if world.get_entity(e).is_err() {
            continue;
        }
        param(world, e, clip::CARRYING_STRETCHER, 0.0);
        param(world, e, "mourn", 0.0);
        if i == 1 {
            param(world, e, "speed", 0.0);
        }
        errand_off(world, e);
        let mut p = b.put_by[i];
        give_back(world, e, &mut p, true);
        let gone = now_s(world);
        if b.hired[i]
            && let Some(mut h) = world.get_mut::<Hired>(e)
        {
            h.gone_at = Some(gone);
        }
    }
    if !laid && world.get_entity(b.body).is_ok() && b.body_put_by.controller.is_some() {
        // Left on the stretcher where it was set down: it lies there.
        let mut p = b.body_put_by;
        give_back(world, b.body, &mut p, false);
    }
    if laid && let Some(mut s) = world.get_mut::<Stretcher>(b.stretcher) {
        s.body = Some(b.body);
    }
}

/// The bearers fetch the stretcher, lay the body on it and carry it to the shrine (`Update`).
fn bear(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let jobs: Vec<Bearing> = world.query::<&Bearing>().iter(world).cloned().collect();
    for mut b in jobs {
        b.t += dt;
        let laden = matches!(
            b.phase,
            BearPhase::Lifting(Leg::Bear)
                | BearPhase::Carrying(Leg::Bear, _)
                | BearPhase::Setting(Leg::Bear)
        );
        // A bearer struck down; the body gone, hidden, carried off or moved before it is on.
        let body_lost = world.get_entity(b.body).is_err()
            || (!laden
                && !matches!(b.phase, BearPhase::Laying | BearPhase::Round(false))
                && (crate::bodies::hidden(world, b.body)
                    || crate::bodies::carrying(world) == Some(b.body)
                    || crate::drag::dragging(world) == Some(b.body)
                    || feet(world, b.body).is_none_or(|p| p.distance(b.lay.0) > 1.5)));
        if out_of_it(world, b.front) || out_of_it(world, b.back) || body_lost {
            if !matches!(
                b.phase,
                BearPhase::ToEnds | BearPhase::Setting(_) | BearPhase::Round(_) | BearPhase::Laying
            ) {
                both(world, &b, clip::SET_DOWN_STRETCHER, 0.0);
            }
            end(world, b, false);
            continue;
        }
        let k = crate::takedown::scale(world, b.front);
        match b.phase {
            BearPhase::ToEnds => {
                let (fa, ba, f) = ends(&rack(b.shrine), k);
                let fp = feet(world, b.front).unwrap_or(fa);
                let bp = feet(world, b.back).unwrap_or(ba);
                let near = |p: DVec3, q: DVec3| (p - q).with_y(0.0).length();
                let both_there = near(fp, fa) <= THERE_M && near(bp, ba) <= THERE_M;
                if both_there
                    || b.t > LEG_S
                    || (b.t > 20.0 && near(fp, fa) < SNAP_M && near(bp, ba) < SNAP_M)
                {
                    for (e, at) in [(b.front, fa), (b.back, ba)] {
                        errand_off(world, e);
                        place(world, e, at, f);
                        hold(world, e, at);
                    }
                    both(world, &b, clip::LIFT_STRETCHER, 1.0);
                    take_back(world, &mut b);
                    b.trail = vec![ba, fa];
                    b.phase = BearPhase::Lifting(Leg::Fetch);
                    b.t = 0.0;
                }
            }
            BearPhase::Lifting(leg) => {
                follow(world, &mut b, dt);
                if b.t >= clip::LIFT_STRETCHER_SECS {
                    slow(world, b.front);
                    let (wp, _, f) = target(&b, leg, k);
                    walk(world, b.front, wp, f);
                    b.phase = BearPhase::Carrying(leg, false);
                    b.t = 0.0;
                }
            }
            BearPhase::Carrying(leg, on_line) => {
                follow(world, &mut b, dt);
                let (wp, spot, f) = target(&b, leg, k);
                let fp = feet(world, b.front).unwrap_or(spot);
                let flat = |p: DVec3, q: DVec3| (p - q).with_y(0.0).length();
                if !on_line && (flat(fp, wp) <= THERE_M * 1.5 || b.t > LEG_S) {
                    walk(world, b.front, spot, f);
                    b.phase = BearPhase::Carrying(leg, true);
                    b.t = 0.0;
                } else if on_line && (flat(fp, spot) <= THERE_M || b.t > LEG_S * 0.5) {
                    errand_off(world, b.front);
                    if flat(fp, spot) < SNAP_M {
                        place(world, b.front, spot, f);
                        follow(world, &mut b, 0.0);
                    }
                    hold(world, b.front, feet(world, b.front).unwrap_or(spot));
                    param(world, b.back, "speed", 0.0);
                    both(world, &b, clip::SET_DOWN_STRETCHER, 0.0);
                    b.phase = BearPhase::Setting(leg);
                    b.t = 0.0;
                }
            }
            BearPhase::Setting(leg) => {
                if b.t >= clip::SET_DOWN_STRETCHER_SECS {
                    // Where it was put down (the animation's fists left it about there).
                    let st = match leg {
                        Leg::Fetch => beside(b.lay, k),
                        Leg::Bear => bier(b.shrine),
                    };
                    let placed = Transform {
                        translation: st.translation + DVec3::Y * f64::from(clip::POLE_DOWN),
                        ..st
                    };
                    if let Some(mut t) = world.get_mut::<Transform>(b.stretcher) {
                        *t = placed;
                    }
                    if leg == Leg::Bear
                        && let Some(mut t) = world.get_mut::<Transform>(b.body)
                    {
                        *t = placed;
                    }
                    match leg {
                        Leg::Fetch => {
                            // Round the body on foot (the front one's walking put by too).
                            take(world, &mut b, 0);
                            b.way = [0, 0];
                            b.phase = BearPhase::Round(true);
                            b.t = 0.0;
                        }
                        Leg::Bear => {
                            laid_out(world, &b);
                            end(world, b, true);
                            continue;
                        }
                    }
                }
            }
            BearPhase::Round(to_side) => {
                let ways = way_round(&b, to_side, k);
                for (i, e) in [b.front, b.back].into_iter().enumerate() {
                    if b.way[i] < 2 && step_round(world, e, ways[i][b.way[i]], dt, k) {
                        b.way[i] += 1;
                    }
                }
                if b.way.iter().all(|&w| w >= 2) || b.t > ROUND_S {
                    for e in [b.front, b.back] {
                        param(world, e, "speed", 0.0);
                    }
                    if to_side {
                        let (spots, face) = loaders(b.lay, k);
                        for (e, at) in [(b.front, spots[0]), (b.back, spots[1])] {
                            place(world, e, at, face);
                            hold(world, e, at);
                        }
                        lay_on(world, &mut b);
                        b.phase = BearPhase::Laying;
                    } else {
                        let (fa, ba, f) = ends(&beside(b.lay, k), k);
                        for (e, at) in [(b.front, fa), (b.back, ba)] {
                            place(world, e, at, f);
                            hold(world, e, at);
                        }
                        // The front one walks the way to the shrine on its own feet again.
                        give_front(world, &mut b);
                        b.trail = vec![ba, fa];
                        both(world, &b, clip::LIFT_STRETCHER, 1.0);
                        world.write_message(StoryEvent {
                            kind: "carried_off".into(),
                            actor: Some(b.body),
                            target: Some(b.front),
                            ..Default::default()
                        });
                        b.phase = BearPhase::Lifting(Leg::Bear);
                    }
                    b.t = 0.0;
                }
            }
            BearPhase::Laying => {
                if b.t >= LAY_S {
                    // On the bed: the stretcher carries it from here.
                    if let Some(mut s) = world.get_mut::<Stretcher>(b.stretcher) {
                        s.body = Some(b.body);
                    }
                    b.way = [0, 0];
                    b.phase = BearPhase::Round(false);
                    b.t = 0.0;
                }
            }
        }
        world.entity_mut(b.front).insert(b);
    }
}

/// Where the front bearer walks on this leg: the way in, the spot, and the facing there.
fn target(b: &Bearing, leg: Leg, k: f32) -> (DVec3, DVec3, Vec3) {
    let st = match leg {
        Leg::Fetch => beside(b.lay, k),
        Leg::Bear => bier(b.shrine),
    };
    let (fa, _, f) = ends(&st, k);
    let wp = fa - f.as_dvec3() * (RUN_IN_M + f64::from(clip::BEARER_SPAN * k));
    (wp, fa, f)
}

/// Both lay the body on together: the loading clips on the bearers and the body (its root moved
/// onto the stretcher's bed the same frame, where its clip is seen from), its walking put by.
fn lay_on(world: &mut World, b: &mut Bearing) {
    let Some(st) = world.get::<Transform>(b.stretcher).copied() else {
        return;
    };
    let mut e = world.entity_mut(b.body);
    b.body_put_by.controller = e.take::<CharacterController>();
    b.body_put_by.active = Some(
        e.get_mut::<engine_npc::Npc>()
            .map(|mut n| {
                let was = n.active;
                n.active = false;
                was
            })
            .unwrap_or(false),
    );
    if let Some(mut r) = e.get_mut::<Ragdoll>() {
        r.weight = 0.0;
    }
    if let Some(mut t) = e.get_mut::<Transform>() {
        t.translation = st.translation;
        t.rotation = st.rotation;
    }
    world.entity_mut(b.body).insert(OnStretcher);
    trigger(world, b.body, clip::LAID_ON_STRETCHER);
    for e in [b.front, b.back] {
        trigger(world, e, clip::LOAD_STRETCHER);
    }
}

/// The body laid before the altar.
fn laid_out(world: &mut World, b: &Bearing) {
    let at = hours(world);
    world.entity_mut(b.body).insert(LaidOut {
        at_h: at,
        stretcher: b.stretcher,
    });
    world.write_message(StoryEvent {
        kind: "laid_out".into(),
        actor: Some(b.body),
        place: "westend_shrine".into(),
        ..Default::default()
    });
}

/// The hired go home once their job is done (out of the way after a while), and those laid
/// out are buried the next morning (`Update`, now and then).
fn after(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 2.0;
    let now = now_s(world);
    let hired: Vec<(Entity, Option<f64>)> = world
        .query::<(Entity, &Hired)>()
        .iter(world)
        .map(|(e, h)| (e, h.gone_at))
        .collect();
    let s = shrine(world);
    for (e, gone) in hired {
        match gone {
            Some(t) if now - t > 40.0 => {
                world.despawn(e);
            }
            Some(t) if now - t < 2.5 => {
                if let Some(s) = s {
                    let away = rack(s).translation + DVec3::new(0.0, 0.0, 12.0);
                    walk(world, e, away, Vec3::Z);
                }
            }
            _ => {}
        }
    }
    let h = hours(world);
    let laid: Vec<(Entity, LaidOut)> = world
        .query::<(Entity, &LaidOut)>()
        .iter(world)
        .map(|(e, l)| (e, *l))
        .collect();
    for (e, l) in laid {
        // The morning after: the first BURY_HOUR after the day it was laid out.
        let due = ((l.at_h - BURY_HOUR) / 24.0).floor() * 24.0 + 24.0 + BURY_HOUR;
        let villager = world.get::<engine_npc::days::Resident>(e).is_some();
        // The town buries its own then; any still lying here an hour on, and everyone else,
        // are buried by the shrine.
        if h >= due + if villager { 1.0 } else { 0.0 } {
            bury(world, e, l, s);
        }
    }
}

fn bury(world: &mut World, body: Entity, l: LaidOut, s: Option<(DVec3, Quat)>) {
    let name = world
        .get::<Name>(body)
        .map_or(String::new(), |n| n.as_str().to_string());
    world.write_message(StoryEvent {
        kind: "buried".into(),
        actor: Some(body),
        item: name,
        place: "westend_shrine".into(),
        ..Default::default()
    });
    if let Some(mut st) = world.get_mut::<Stretcher>(l.stretcher) {
        st.body = None;
    }
    // The stretcher back in its place (one at a time: the rest are taken away).
    if let (Some(s), Ok(_)) = (s, world.get_entity(l.stretcher)) {
        let r = rack(s);
        let taken = world
            .query::<(Entity, &Stretcher, &Transform)>()
            .iter(world)
            .any(|(e, _, t)| e != l.stretcher && t.translation.distance(r.translation) < 1.0);
        if taken {
            despawn_stretcher(world, l.stretcher);
        } else if let Some(mut t) = world.get_mut::<Transform>(l.stretcher) {
            *t = Transform {
                translation: r.translation + DVec3::Y * f64::from(clip::POLE_DOWN),
                ..r
            };
        }
    }
    if world.get_entity(body).is_ok() {
        world.despawn(body);
    }
}

/// A stretcher and its pieces gone.
fn despawn_stretcher(world: &mut World, s: Entity) {
    let parts: Vec<Entity> = world
        .query::<(Entity, &engine_anim::stretcher::StretcherPart)>()
        .iter(world)
        .filter(|(_, p)| p.stretcher == s)
        .map(|(e, _)| e)
        .collect();
    for p in parts {
        world.despawn(p);
    }
    world.despawn(s);
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (heard_found, send_for, bear, after).chain());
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
        crate::searches::register(&mut app);
        crate::watch::register(&mut app);
        crate::bodies::register(&mut app);
        register(&mut app);
        app
    }

    fn watchman(app: &mut App, name: &str, p: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p),
                engine_rpg::Vitals::default(),
                NpcBrain::default(),
                NpcMotor::default(),
                crate::people::Person {
                    id: name.to_lowercase(),
                },
            ))
            .id()
    }

    fn altar(app: &mut App) -> (DVec3, Quat) {
        let at = DVec3::new(20.0, ALTAR_MID_Y, 0.0);
        app.world.spawn((
            Name::new("westend shrine altar"),
            Transform::from_translation(at),
            GlobalTransform::default(),
        ));
        (DVec3::new(20.0, 0.0, 0.0), Quat::IDENTITY)
    }

    /// Walks `e` straight toward its errand's spot (no NPC AI here) at `pace`.
    fn step_to(app: &mut App, e: Entity, to: DVec3, pace: f64) {
        let mut t = app.world.get_mut::<Transform>(e).unwrap();
        let d = to - t.translation;
        let step = pace * 0.05;
        t.translation += if d.length() <= step {
            d
        } else {
            d.normalize() * step
        };
    }

    /// Two of the watch fetch the stretcher from beside the shrine, carry it to the dead,
    /// set it down on its left, go round to its right and lay it on together, and carry it
    /// back to lie before the altar; the back one walks in the front one's steps the span
    /// behind.
    #[test]
    fn two_of_the_watch_carry_the_dead_to_the_shrine() {
        let mut app = app();
        let s = altar(&mut app);
        let body = app
            .world
            .spawn((
                Name::new("Hob"),
                Transform::default(),
                engine_rpg::Vitals {
                    health: 0.0,
                    ..Default::default()
                },
                NpcBrain::default(),
            ))
            .id();
        let front = watchman(&mut app, "Harl", DVec3::new(10.0, 0.0, 6.0));
        let back = watchman(&mut app, "Edda", DVec3::new(11.0, 0.0, 6.0));
        assert!(send(&mut app.world, body, front, back));
        let b = app.world.get::<Bearing>(front).unwrap().clone();
        assert_eq!(b.phase, BearPhase::ToEnds);
        let rack_t = app.world.get::<Transform>(b.stretcher).unwrap().translation;
        assert!(rack_t.distance(in_shrine(s, RACK_AT)) < 0.3, "{rack_t}");
        // Walk them (no NPC AI here): to their ends, then along each leg.
        let mut loaded = false;
        let mut round_back = false;
        for _ in 0..6000 {
            let Some(b) = app.world.get::<Bearing>(front).cloned() else {
                break;
            };
            let k = 1.0;
            match b.phase {
                BearPhase::ToEnds => {
                    let (fa, ba, _) = ends(&rack(b.shrine), k);
                    step_to(&mut app, front, fa, 1.5);
                    step_to(&mut app, back, ba, 1.5);
                }
                BearPhase::Carrying(leg, on_line) => {
                    let (wp, spot, _) = target(&b, leg, k);
                    step_to(&mut app, front, if on_line { spot } else { wp }, 1.0);
                }
                _ => {}
            }
            app.update();
            // Set down, the back one the span behind the front one, in line.
            if let Some(b) = app.world.get::<Bearing>(front)
                && matches!(b.phase, BearPhase::Setting(_))
                && b.t < 0.06
            {
                let gap = app
                    .world
                    .get::<Transform>(front)
                    .unwrap()
                    .translation
                    .distance(app.world.get::<Transform>(back).unwrap().translation);
                assert!(
                    (gap - f64::from(clip::BEARER_SPAN)).abs() < 0.25,
                    "span {gap}"
                );
            }
            // Laying it on: both on the body's far side from the stretcher, across from it,
            // the front one by the knees (toward the feet), facing it.
            if let Some(b) = app.world.get::<Bearing>(front).cloned()
                && b.phase == BearPhase::Laying
                && !loaded
            {
                loaded = true;
                let st = app.world.get::<Transform>(b.stretcher).unwrap().translation;
                let (mid, _) = body_frame(b.lay);
                for e in [front, back] {
                    let t = app.world.get::<Transform>(e).unwrap();
                    let across = (t.translation - mid).with_y(0.0);
                    assert!(across.dot((st - mid).with_y(0.0)) < 0.0, "on the far side");
                    let face = (t.rotation * Vec3::NEG_Z).as_dvec3();
                    assert!(face.dot((st - t.translation).with_y(0.0).normalize()) > 0.7);
                }
                let fp = app.world.get::<Transform>(front).unwrap().translation;
                let bp = app.world.get::<Transform>(back).unwrap().translation;
                assert!(
                    (fp - bp).dot(-b.lay.1.as_dvec3()) > 0.5,
                    "front at the knees"
                );
                assert_eq!(app.world.get::<Stretcher>(b.stretcher).unwrap().body, None);
                assert!(borne(&app.world, body));
                let bt = app.world.get::<Transform>(body).unwrap().translation;
                assert!((bt - st).length() < 0.01, "its root on the bed: {bt} {st}");
            }
            if let Some(b) = app.world.get::<Bearing>(front).cloned()
                && b.phase == BearPhase::Round(false)
                && !round_back
            {
                round_back = true;
                assert_eq!(
                    app.world.get::<Stretcher>(b.stretcher).unwrap().body,
                    Some(body)
                );
            }
        }
        assert!(loaded && round_back, "laid on, and round to the ends");
        assert!(app.world.get::<Bearing>(front).is_none(), "done");
        let l = *app.world.get::<LaidOut>(body).expect("laid out");
        let bt = app.world.get::<Transform>(body).unwrap().translation;
        assert!(
            bt.distance(in_shrine(s, BIER_AT)) < 0.5,
            "before the altar: {bt}"
        );
        assert_eq!(
            app.world.get::<Stretcher>(l.stretcher).unwrap().body,
            Some(body)
        );
        assert!(!bearing(&app.world, front) && !bearing(&app.world, back));
        assert_eq!(
            app.world
                .get::<AnimationParams>(back)
                .unwrap()
                .get(clip::CARRYING_STRETCHER),
            0.0
        );
    }

    /// The body carried off by the hero before they come: they set it down and go back.
    #[test]
    fn a_body_taken_before_they_come_ends_it() {
        let mut app = app();
        altar(&mut app);
        let body = app
            .world
            .spawn((
                Name::new("Hob"),
                Transform::default(),
                engine_rpg::Vitals {
                    health: 0.0,
                    ..Default::default()
                },
                NpcBrain::default(),
            ))
            .id();
        let front = watchman(&mut app, "Harl", DVec3::new(10.0, 0.0, 6.0));
        let back = watchman(&mut app, "Edda", DVec3::new(11.0, 0.0, 6.0));
        assert!(send(&mut app.world, body, front, back));
        app.update_n(3);
        app.world.get_mut::<Transform>(body).unwrap().translation = DVec3::new(-5.0, 0.0, 0.0);
        app.update_n(2);
        assert!(app.world.get::<Bearing>(front).is_none());
        assert!(app.world.get::<LaidOut>(body).is_none());
    }
}
