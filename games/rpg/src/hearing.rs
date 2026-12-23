//! Being heard (wiki play/stealth.md, "Being heard"; the rules are `engine_rpg::stealth`): what
//! the player's footsteps, a creak of the boards and a thrown stone do to the people about.
//!
//! * **Footsteps.** Every step the hero puts down (the animation's foot contacts) is heard by
//!   the villagers within its reach ([`Loudness`]: gait, floor, armour, boots, Sneak, and the
//!   rain, a crowd or a mill wheel covering it). Each step heard makes them surer ([`Ears`]);
//!   sure enough, they turn, walk to where they heard it, stand looking a while, and go back
//!   to what they were doing ([`Curious`]). A noise is heard as a place, not a person. Guards
//!   and fighters hear with their own minds: the reach is handed to the engine as the hero's
//!   [`StepNoise`], which the footstep writers put on the noise they hear.
//!   They get up for it only at night or indoors in a room that isn't public ([`quiet_time`]),
//!   unless they are watchful ([`crate::watch`]), and not for steps from someone they can see.
//! * **Boards** creak the moment a walk stops on them.
//! * **Stones** (N, or `rpg.throw_stone {at?}`): a stone lobbed where the camera looks, up to
//!   [`STONE_MAX_M`]; where it lands is a noise ([`engine_rpg::stealth::stone_m`]: loud on
//!   boards and flagstones, nothing in snow), and the nearest who hear it go and look there.
//!   Outdoors on earth or gravel there is always a stone to pick up; indoors, carry pebbles.
//!   Story events `heard_noise` (actor the listener, item footstep / creak / stone) and
//!   `stone_landed` (actor the thrower, item the floor, amount how far it was heard).
//! * [`go_look`] is how anyone in the game is sent to look at something (a trace, a lamp gone
//!   out): when they have looked, [`Looked`] says so, with what they meant to do about it.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::render::Camera;
use engine::world::animation::AnimationTrigger;
use engine::world::interior::Indoors;
use engine::world::physics::{PhysicsQueries, QueryFilter};
use engine::world::{
    ContactKind, Ground, GroundContact, NoiseEvent, StepNoise, StoryEvent, SurfaceMaterials,
};
use engine_npc::{Animal, NpcBrain, NpcOrder};
use engine_rpg::stealth::{self, Floor, Loudness};
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde_json::{Value, json};

use crate::flow::hero;
use crate::people::Person;

/// How much surer one step heard makes a listener, and how much more for a near one.
pub const SURE_PER_STEP: f32 = 0.35;
pub const SURE_NEAR: f32 = 0.4;
/// How fast a listener stops wondering, a second.
pub const SURE_FADE_S: f32 = 0.12;
/// How long someone stands looking where they went, s.
pub const LOOK_S: f32 = 4.0;
/// How long they try to get there before looking from where they are, s.
pub const GIVE_UP_S: f32 = 30.0;
/// How far short of the spot they stop, m.
pub const STAND_M: f64 = 1.1;
/// The farthest a stone is thrown, m.
pub const STONE_MAX_M: f64 = 18.0;
/// The pebbles' item.
pub const STONE_ITEM: &str = "pebble";
/// How many stones a stoop gathers.
pub const STONE_GATHER: u32 = 3;
/// How long a thrown stone lies about, s.
const STONE_LIES_S: f32 = 25.0;
/// When the stone leaves the hand, s into the throw (the animation's stone-skipping clip, a low
/// sidearm throw).
pub const STONE_RELEASE_S: f32 = engine_anim::build::humanoid::SKIP_RELEASE;
const THROW_CLIP: &str = engine_anim::build::humanoid::SKIP_THROW_CLIP;
/// At most one "heard you" toast in this many seconds.
const TOAST_EVERY_S: f32 = 6.0;

/// What someone sent to look means to do once they have looked.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Then {
    #[default]
    Nothing,
    /// Light the lamp again.
    Relight(Entity),
    /// Shut the door.
    ShutDoor(Entity),
    /// Follow the trail of prints from this one on.
    Follow(Entity),
}

/// Someone gone to look at something: a noise, a trace, a lamp out.
#[derive(Component, Debug, Clone, Copy)]
pub struct Curious {
    /// What they look at.
    pub at: DVec3,
    /// Where they stand to look.
    pub stand: DVec3,
    pub what: &'static str,
    pub t: f32,
    /// Seconds stood looking.
    pub there_s: f32,
    /// Sent on an errand (else ordered to walk there).
    pub errand: bool,
    pub then: Then,
    /// How long they stand looking once there, s.
    pub look_s: f32,
}

/// Someone has looked where they were sent ([`go_look`]).
#[derive(Message, Debug, Clone, Copy)]
pub struct Looked {
    pub who: Entity,
    pub at: DVec3,
    pub then: Then,
}

/// How sure each listener is that they heard someone.
#[derive(Resource, Debug, Default)]
pub struct Ears {
    pub sure: Vec<(Entity, f32)>,
    toast_s: f32,
}

/// The hero mid-throw.
#[derive(Resource, Debug, Clone, Copy)]
struct Throwing {
    t: f32,
    at: DVec3,
}

/// A thrown stone in the air, then lying where it fell.
#[derive(Component, Debug, Clone, Copy)]
pub struct Stone {
    pub from: DVec3,
    pub to: DVec3,
    pub t: f32,
    pub secs: f32,
    pub apex: f64,
    pub landed: bool,
    pub lie_s: f32,
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn note(world: &mut World, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, ToastKind::Bad, "ui_search", title, text, 4.0);
    }
}

/// Whether `e` is someone who could hear or look: a person (not an animal, not the hero),
/// awake, about, and not already busy looking or waking someone.
pub fn can_look(world: &World, e: Entity) -> bool {
    (world.get::<Person>(e).is_some() || world.get::<NpcBrain>(e).is_some())
        && world.get::<Animal>(e).is_none()
        && world.get::<crate::Hero>(e).is_none()
        && crate::bodies::body(world, e).is_none()
        && !crate::bodies::hidden(world, e)
        && !engine_rpg::takedowns::senseless(world, e)
        && world.get::<engine_npc::companion::Companion>(e).is_none()
        && world.get::<crate::bodies::Waking>(e).is_none()
        && world.get::<Curious>(e).is_none()
}

/// The villagers who hear with the game's ears (fighters hear with their own minds).
fn listeners(world: &mut World) -> Vec<(Entity, DVec3)> {
    let mut q = world.query_filtered::<(Entity, &Transform), With<Person>>();
    let all: Vec<(Entity, DVec3)> = q.iter(world).map(|(e, t)| (e, t.translation)).collect();
    all.into_iter()
        .filter(|(e, _)| world.get::<NpcBrain>(*e).is_none() && can_look(world, *e))
        .collect()
}

/// Sends `who` to look at `at` (walking), to stand there a while and then do `then`.
pub fn go_look(world: &mut World, who: Entity, at: DVec3, what: &'static str, then: Then) {
    go_look_for(world, who, at, what, then, LOOK_S);
}

/// [`go_look`], standing there `look_s` seconds.
pub fn go_look_for(
    world: &mut World,
    who: Entity,
    at: DVec3,
    what: &'static str,
    then: Then,
    look_s: f32,
) {
    let Some(p) = pos(world, who) else { return };
    let back = (p - at).with_y(0.0).normalize_or(DVec3::Z);
    let stand = at + back * STAND_M;
    let errand = call_api(
        world,
        "npc.errand",
        json!({"who": who.to_bits(), "task": "go_to", "at": [stand.x, stand.y, stand.z],
               "facing": [at.x, at.y, at.z], "run": false, "name": "rpg.look"}),
    )
    .is_ok();
    if !errand && let Some(mut b) = world.get_mut::<NpcBrain>(who) {
        b.order = Some(NpcOrder::MoveTo { at: stand });
    }
    world.entity_mut(who).insert(Curious {
        at,
        stand,
        what,
        t: 0.0,
        there_s: 0.0,
        errand,
        then,
        look_s,
    });
}

/// Lets someone sent to look go about their business again.
pub fn stop_looking(world: &mut World, who: Entity) {
    let Some(c) = world.entity_mut(who).take::<Curious>() else {
        return;
    };
    if c.errand {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": who.to_bits(), "off": true}),
        );
    } else if let Some(mut b) = world.get_mut::<NpcBrain>(who)
        && matches!(b.order, Some(NpcOrder::MoveTo { .. }))
    {
        b.order = None;
    }
}

/// Those sent to look walk there, stand looking a while, and say they have (`Update`).
fn look_about(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let looking: Vec<(Entity, Curious)> = world
        .query::<(Entity, &Curious)>()
        .iter(world)
        .map(|(e, c)| (e, *c))
        .collect();
    for (e, mut c) in looking {
        let Some(p) = pos(world, e) else {
            world.entity_mut(e).remove::<Curious>();
            continue;
        };
        if crate::bodies::body(world, e).is_some() || engine_rpg::takedowns::senseless(world, e) {
            stop_looking(world, e);
            continue;
        }
        c.t += dt;
        let there = p.with_y(0.0).distance(c.stand.with_y(0.0)) < 1.4;
        if there || c.t > GIVE_UP_S {
            c.there_s += dt;
        }
        if c.there_s >= c.look_s {
            world.write_message(Looked {
                who: e,
                at: c.at,
                then: c.then,
            });
            if c.then == Then::Nothing {
                // Nothing to put right: the story hears that they looked and found no one.
                let target = hero(world);
                world.write_message(StoryEvent {
                    kind: "looked_about".into(),
                    actor: Some(e),
                    target,
                    item: c.what.into(),
                    ..Default::default()
                });
            }
            stop_looking(world, e);
            continue;
        }
        world.entity_mut(e).insert(c);
    }
}

/// The story's word that `who` heard `what` and went to look.
fn heard(world: &mut World, who: Entity, what: &'static str) {
    let target = hero(world);
    world.write_message(StoryEvent {
        kind: "heard_noise".into(),
        actor: Some(who),
        target,
        item: what.into(),
        ..Default::default()
    });
    let mut ears = world.resource_mut::<Ears>();
    if ears.toast_s > 0.0 {
        return;
    }
    ears.toast_s = TOAST_EVERY_S;
    let name = name_of(world, who);
    let (title, text) = match what {
        "stone" => (
            format!("{name} heard the stone"),
            "They go to look where it fell.",
        ),
        "creak" => (
            format!("{name} heard the boards creak"),
            "They come to look.",
        ),
        "arrow" => (
            format!("{name} heard something strike"),
            "They go to look where it struck.",
        ),
        "whistle" => (
            format!("{name} heard the arrow shriek"),
            "They go to look where it came down.",
        ),
        "shot" => (
            format!("{name} heard a shot"),
            "They come to see who fired.",
        ),
        _ => (
            format!("{name} heard footsteps"),
            "They come to look where they heard them.",
        ),
    };
    note(world, &title, text);
}

/// Footsteps and creaks heard by the villagers about (`Update`).
fn listen(world: &mut World, mut seen: Local<MessageCursor<GroundContact>>) {
    let contacts: Vec<GroundContact> = match world.get_resource::<Messages<GroundContact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let dt = world.resource::<Time>().delta_secs();
    {
        let mut ears = world.resource_mut::<Ears>();
        ears.toast_s = (ears.toast_s - dt).max(0.0);
        for s in &mut ears.sure {
            s.1 -= SURE_FADE_S * dt;
        }
        ears.sure.retain(|s| s.1 > 0.0);
    }
    let Some(h) = hero(world) else { return };
    let loud = world.get::<Loudness>(h).copied().unwrap_or_default();
    let mut noises: Vec<(DVec3, f32, &'static str)> = contacts
        .iter()
        .filter(|c| c.entity == Some(h) && c.kind == ContactKind::Foot)
        .map(|c| (c.position, loud.reach_m, "footstep"))
        .collect();
    if loud.creak_m > 0.0
        && let Some(p) = pos(world, h)
    {
        let feet = p - DVec3::Y * 0.95;
        world.write_message(NoiseEvent {
            position: feet,
            radius: loud.creak_m,
            source: Some(h),
        });
        noises.push((feet, loud.creak_m, "creak"));
    }
    noises.retain(|n| n.1 > 0.05);
    if noises.is_empty() {
        return;
    }
    // Out of the quiet hours only the watchful (watch.rs) get up for a step.
    let quiet = quiet_time(world);
    let me = pos(world, h).unwrap_or_default();
    let lit = crate::sneak::light_on(world, h);
    for (e, ep) in listeners(world) {
        if !quiet && !crate::watch::is_watchful(world, e) {
            continue;
        }
        // Steps from someone they can see tell them nothing: it's only you.
        if ep.distance(me) <= crate::bodies::FIND_M + 1.0
            && crate::bodies::sees(world, e, h, me + DVec3::Y * 0.3, lit, 1.0)
        {
            continue;
        }
        let mut sure = world
            .resource::<Ears>()
            .sure
            .iter()
            .find(|s| s.0 == e)
            .map_or(0.0, |s| s.1);
        let mut at = None;
        for &(p, reach, what) in &noises {
            let d = ep.distance(p) as f32;
            if d <= reach {
                sure += SURE_PER_STEP + SURE_NEAR * (1.0 - d / reach);
                at = Some((p, what));
            }
        }
        let Some((p, what)) = at else { continue };
        let mut ears = world.resource_mut::<Ears>();
        ears.sure.retain(|s| s.0 != e);
        if sure < 1.0 {
            ears.sure.push((e, sure));
            continue;
        }
        go_look(world, e, p, what, Then::Nothing);
        heard(world, e, what);
    }
}

/// Whether a step heard is worth getting up for: at night, when the house is abed (from
/// [`NIGHT_FROM`] to [`NIGHT_TO`]), or anywhere indoors but a public room (a tavern's, a hall,
/// a shop). By day in the lanes and yards footsteps are only people going about.
pub fn quiet_time(world: &World) -> bool {
    let hour = world
        .get_resource::<engine::world::GameClock>()
        .map_or(12.0, |c| c.hour());
    if !engine::world::hour_in(hour, NIGHT_TO, NIGHT_FROM) {
        return true;
    }
    let room = world
        .get_resource::<Indoors>()
        .map_or(String::new(), |i| i.focus_room.clone());
    !room.is_empty()
        && ![
            "common", "tavern", "hall", "shop", "inn", "smithy", "taproom",
        ]
        .iter()
        .any(|w| room.contains(w))
}

/// The night, for being heard (hours).
pub const NIGHT_FROM: f64 = 21.5;
pub const NIGHT_TO: f64 = 5.5;

/// The hero's footsteps as far as the rules say they carry, for the engine's footstep noise
/// (`Update`).
fn step_noise(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let Some(l) = world.get::<Loudness>(h).copied() else {
        return;
    };
    // Tenths of a metre are as near as anyone hears; hidden in a chest or the hay, none.
    let radius_m = if crate::hide::hiding(world) {
        0.0
    } else {
        (l.reach_m * 10.0).round() / 10.0
    };
    if world.get::<StepNoise>(h).map(|s| s.radius_m) != Some(radius_m) {
        world.entity_mut(h).insert(StepNoise { radius_m });
    }
}

// ---------------------------------------------------------------- stones

/// Where the camera looks, as far as a stone goes: the first thing its middle ray meets, else
/// that far along the ground ahead.
fn aim(world: &mut World, h: Entity) -> Option<DVec3> {
    let hp = pos(world, h)?;
    let cam = world
        .query::<(&Camera, &GlobalTransform)>()
        .iter(world)
        .filter(|(c, _)| c.active)
        .max_by_key(|(c, _)| c.order)
        .map(|(_, g)| (g.translation(), g.forward()));
    let (o, dir) = cam.unwrap_or((hp, crate::flow::facing(world, h)));
    let filter = QueryFilter {
        exclude: vec![h],
        ..Default::default()
    };
    let hit = world
        .get_resource::<PhysicsQueries>()
        .and_then(|q| q.0.raycast(o, dir, 60.0, &filter))
        .map(|hit| hit.point);
    let flat = dir.with_y(0.0).normalize_or(Vec3::NEG_Z).as_dvec3();
    let spot = hit.unwrap_or(hp + flat * 12.0);
    let d = (spot - hp).with_y(0.0);
    let spot = if d.length() > STONE_MAX_M {
        let p = hp + d.normalize() * STONE_MAX_M;
        let y = world
            .get_resource::<Ground>()
            .and_then(|g| g.sample(p))
            .map_or(hp.y - 0.95, |s| s.height);
        DVec3::new(p.x, y, p.z)
    } else {
        spot
    };
    Some(spot)
}

/// Throws a stone at `at` (else where the camera looks): the hero's throw, then the stone in
/// the air; heard where it lands.
pub fn throw_stone(world: &mut World, at: Option<DVec3>) -> Result<Value, String> {
    if world.contains_resource::<Throwing>() {
        return Ok(json!({"ok": false, "why": "Already throwing."}));
    }
    let h = hero(world).ok_or("no hero")?;
    let have = world
        .get::<Belongings>(h)
        .map_or(0, |b| b.count(STONE_ITEM));
    let mut gathered = false;
    if have == 0 {
        let outdoors = world
            .get_resource::<Indoors>()
            .is_none_or(|i| i.focus_room.is_empty());
        // A stone is found underfoot anywhere out of doors but on water, snow or boards.
        let ground = !matches!(
            stealth::floor_under(world, h),
            Floor::Water | Floor::Snow | Floor::Boards
        );
        if !(outdoors && ground) {
            return Ok(json!({"ok": false, "why": "No stones to throw."}));
        }
        world.resource_scope(|world, records: Mut<RpgRecords>| {
            world.get_mut::<Belongings>(h).map_or(Ok(()), |mut bag| {
                bag.add(&records, STONE_ITEM, STONE_GATHER, None)
            })
        })?;
        gathered = true;
    }
    if let Some(mut bag) = world.get_mut::<Belongings>(h) {
        bag.remove(STONE_ITEM, 1)?;
    }
    let spot = match at {
        Some(p) => p,
        None => aim(world, h).ok_or("nowhere to throw")?,
    };
    if let Some(hp) = pos(world, h) {
        crate::flow::face(world, h, (spot - hp).as_vec3());
    }
    world.write_message(AnimationTrigger {
        entity: h,
        name: THROW_CLIP.into(),
    });
    world.insert_resource(Throwing { t: 0.0, at: spot });
    if gathered {
        note_good(
            world,
            "A few stones",
            "You pick some up off the ground to throw.",
        );
    }
    Ok(json!({"ok": true, "at": [spot.x, spot.y, spot.z], "gathered": gathered}))
}

fn note_good(world: &mut World, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, ToastKind::Good, "ui_search", title, text, 3.0);
    }
}

/// The stone leaves the hand (`Update`).
fn throwing(world: &mut World) {
    let Some(mut th) = world.get_resource::<Throwing>().copied() else {
        return;
    };
    th.t += world.resource::<Time>().delta_secs();
    if th.t < STONE_RELEASE_S {
        world.insert_resource(th);
        return;
    }
    world.remove_resource::<Throwing>();
    let Some(h) = hero(world) else { return };
    let Some(hp) = pos(world, h) else { return };
    let fwd = crate::flow::facing(world, h);
    let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
    let from = hp + DVec3::Y * 0.35 + (right * 0.3 + fwd * 0.25).as_dvec3();
    let d = (th.at - from).length();
    world.spawn((
        Name::new("thrown stone"),
        Stone {
            from,
            to: th.at + DVec3::Y * 0.03,
            t: 0.0,
            secs: (d / 11.0).clamp(0.45, 1.5) as f32,
            apex: 0.6 + d * 0.18,
            landed: false,
            lie_s: 0.0,
        },
        Transform::from_translation(from),
        GlobalTransform::default(),
        MeshRenderer {
            cast_shadows: true,
            ..MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.035,
                    segments: 8,
                },
                StandardMaterial::hex(0x77736b).with_roughness(0.9),
            )
        },
    ));
}

/// The floor where a stone lands (the thing under it, by the surface it was tagged with).
fn floor_at(world: &World, p: DVec3) -> Floor {
    let filter = QueryFilter::default();
    let hit = world
        .get_resource::<PhysicsQueries>()
        .and_then(|q| q.0.raycast(p + DVec3::Y * 0.5, Vec3::NEG_Y, 1.5, &filter));
    let name = match (hit, world.get_resource::<SurfaceMaterials>()) {
        (Some(h), Some(t)) => t.get(h.surface).name.clone(),
        _ => world
            .get_resource::<Ground>()
            .and_then(|g| g.sample(p))
            .zip(world.get_resource::<SurfaceMaterials>())
            .map_or_else(
                || "dirt".to_string(),
                |(s, t)| t.get(s.surface).name.clone(),
            ),
    };
    Floor::of(&name)
}

/// Stones fly, land with a noise, and lie a while (`Update`).
fn stones(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let list: Vec<(Entity, Stone)> = world
        .query::<(Entity, &Stone)>()
        .iter(world)
        .map(|(e, s)| (e, *s))
        .collect();
    for (e, mut s) in list {
        if s.landed {
            s.lie_s += dt;
            if s.lie_s > STONE_LIES_S {
                world.despawn(e);
            } else {
                world.entity_mut(e).insert(s);
            }
            continue;
        }
        s.t += dt;
        let u = f64::from((s.t / s.secs).min(1.0));
        let p = s.from.lerp(s.to, u) + DVec3::Y * (s.apex * 4.0 * u * (1.0 - u));
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = p;
        }
        if u >= 1.0 {
            s.landed = true;
            landed(world, s.to);
        }
        world.entity_mut(e).insert(s);
    }
}

/// A stone lands at `at`: heard round about; the nearest villagers who hear it go to look.
fn landed(world: &mut World, at: DVec3) {
    let floor = floor_at(world, at);
    let heard_m = stealth::stone_m(floor);
    world.write_message(NoiseEvent {
        position: at,
        radius: heard_m,
        // Heard as a place, not a person.
        source: None,
    });
    let actor = hero(world);
    world.write_message(StoryEvent {
        kind: "stone_landed".into(),
        actor,
        item: floor.id().into(),
        amount: f64::from(heard_m),
        ..Default::default()
    });
    send_to_look(world, at, heard_m, "stone");
}

/// Something landed at `at`, heard `heard_m` away: the nearest two villagers who hear it go
/// to look where it fell (a stone, an arrow striking home).
pub fn send_to_look(world: &mut World, at: DVec3, heard_m: f32, what: &'static str) {
    if !world.contains_resource::<Ears>() {
        return;
    }
    let mut near: Vec<(Entity, f64)> = listeners(world)
        .into_iter()
        .map(|(e, p)| (e, p.distance(at)))
        .filter(|(_, d)| *d <= f64::from(heard_m))
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (e, _) in near.into_iter().take(2) {
        world.resource_mut::<Ears>().sure.retain(|s| s.0 != e);
        go_look(world, e, at, what, Then::Nothing);
        heard(world, e, what);
    }
}

/// N throws a stone where the camera looks (`Update`).
fn throw_key(world: &mut World) {
    let playing = *world.resource::<crate::Phase>() == crate::Phase::Play;
    let pressed = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::N));
    if !playing || !pressed || crate::flow::menu_open(world) {
        return;
    }
    match throw_stone(world, None) {
        Ok(v) if v.get("ok") == Some(&json!(false)) => {
            let why = v
                .get("why")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            note(world, "Can't throw", &why);
        }
        Err(e) => tracing::warn!("throw: {e}"),
        _ => {}
    }
}

pub fn register(app: &mut App) {
    app.add_message::<Looked>()
        .init_resource::<Ears>()
        .add_systems(
            Update,
            (step_noise, throw_key, throwing, stones, listen, look_about).chain(),
        );
    app.register_api(
        "rpg.throw_stone",
        "Throws a stone from the player: {at?: [x, y, z]} (else where the camera looks, up to \
         18 m) -> {ok, at, gathered}. Heard where it lands; the nearest who hear it go to \
         look. Takes a pebble (outdoors on earth or gravel, a few are picked up first).",
        r#"{"at": [10.0, 0.0, 4.0]}"#,
        |world, args: Value| {
            let at = args.get("at").and_then(|v| {
                let a = v.as_array()?;
                Some(DVec3::new(
                    a.first()?.as_f64()?,
                    a.get(1)?.as_f64()?,
                    a.get(2)?.as_f64()?,
                ))
            });
            throw_stone(world, at)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stone_arcs_from_the_hand_to_where_it_lands() {
        let s = Stone {
            from: DVec3::new(0.0, 1.5, 0.0),
            to: DVec3::new(10.0, 0.0, 0.0),
            t: 0.0,
            secs: 1.0,
            apex: 2.4,
            landed: false,
            lie_s: 0.0,
        };
        let at = |u: f64| s.from.lerp(s.to, u) + DVec3::Y * (s.apex * 4.0 * u * (1.0 - u));
        assert!((at(0.0) - s.from).length() < 1e-9 && (at(1.0) - s.to).length() < 1e-9);
        assert!(at(0.5).y > 2.4, "it goes up first: {}", at(0.5).y);
    }
}
