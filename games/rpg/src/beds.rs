//! Beds the player sleeps in. E on a [`Bed`] rests eight hours (the clock jumps and vitals come
//! back) and leaves you rested for half a day (skills learn a tenth faster, the quests'
//! `$rested`). An inn's bed asks its price first (`rpg.rent_room`); a bed of your own or one
//! nobody keeps is free. Villagers sleep on the same beds through their `UseSpot`s.
//!
//! * **To bed.** A bed with a place to lie in (its `UseSpot`, action `sleep`, nobody in it)
//!   takes the hero there: they stand at it and lie down (the animation's `lie_down`,
//!   [`LIE_S`]), and the sleep screen opens over them lying there. Closed without sleeping,
//!   they get up again.
//! * **The night.** As the dial's hand sweeps round, the room goes dark under it
//!   ([`VEIL_SCREEN`]); the hours pass, and the dark holds a moment and clears ([`HOLD_S`],
//!   [`CLEAR_S`]) on the hero still asleep in the morning. Then they get out of bed
//!   (`get_out_of_bed`) and the player has them back at the bed's foot.
//! * **The party turns in.** Those travelling with the hero take a free bed near theirs
//!   ([`PARTY_BED_M`]) and lie down in it, or, with none free, sit up on a seat by it ("I'll
//!   keep watch."). They wake a moment after the hero ([`WAKE_LAG_S`]), get up, say good morning
//!   by what they think of the hero, and fall in.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::CharacterController;
use engine::world::{MoveIntent, SpokenLine, SpotKind, SpotTaken, TimeSkipped, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::companion::Companion;
use engine_npc::{NpcBrain, NpcOrder};
use engine_rpg::Party;
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::node::{Node, Screen};
use engine_ui::screens;
use serde_json::json;

use crate::flow::hero;

/// A bed the player can sleep in: `rent` chits a night, 0 for nothing.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct Bed {
    pub rent: u32,
    /// The inn's place id (the story's places), where a night paid for here says you lodge: the
    /// story's `lodging` fact, that the night watch's "who goes there?" can be answered with.
    pub inn: &'static str,
}

/// Hours a night's sleep takes.
const NIGHT_HOURS: f64 = 8.0;
/// Lying down, before the sleep screen opens (s): the clip (2.4 s) and a breath.
pub const LIE_S: f32 = 2.7;
/// The dark falls over this long as the dial's hand sweeps round (s: the wait screen's sweep).
pub const DARKEN_S: f32 = 1.4;
/// The night gone, the dark holds this long (s) ...
pub const HOLD_S: f32 = 0.7;
/// ... and clears over this long (s).
pub const CLEAR_S: f32 = 2.2;
/// From the night's end the hero sleeps on this long before getting up (s).
pub const ASLEEP_S: f32 = 3.6;
/// Getting out of bed, and a breath after (s).
pub const OUT_S: f32 = clip::OUT_OF_BED_SECS + 0.3;
/// Getting up off a seat (s).
const SIT_UP_S: f32 = 1.2;
/// The party wake this long after the hero (s).
pub const WAKE_LAG_S: f32 = 1.2;
/// A bed for one of the party this near the hero's (m).
pub const PARTY_BED_M: f64 = 10.0;
/// A seat to keep watch from this near (m).
const WATCH_SEAT_M: f64 = 6.0;
/// The party this near the hero turn in with them (m).
const PARTY_NEAR_M: f64 = 20.0;
/// A bed's place to lie this near the bed (m, over the ground).
const SPOT_M: f64 = 1.6;
/// One of the party lies down this near their place (m), or after [`WALK_S`].
const THERE_M: f64 = 0.35;
const WALK_S: f32 = 8.0;
/// The screen closed after the hand went round: the night's jump looked for this long (s).
const JUMP_WAIT_S: f32 = 1.5;
/// The hero is given back this far past the place, toward the bed's foot (m: half a bed and
/// a step).
const FOOT_M: f32 = 1.3;
/// The dark over the world while the night passes (under the wait screen's dial).
pub const VEIL_SCREEN: &str = "rpg_night";
const VEIL_LAYER: i32 = 20;
/// The errand that takes one of the party to their bed.
const TO_BED: &str = "rpg.to_bed";

/// What the use key says on a bed.
fn verb(bed: &Bed) -> String {
    if bed.rent > 0 {
        format!("Rent a bed ({} chits)", bed.rent)
    } else {
        "Sleep".into()
    }
}

/// Where one gone to bed is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Lying down (one of the party: going to it first).
    Lying,
    /// The sleep screen open over the hero lying there.
    Choosing,
    /// The night gone: the dark clearing, still asleep.
    Night,
    /// Getting out of bed (or up off the seat).
    Waking,
}

/// One gone to bed by this module: the hero, or one of the party in a bed by theirs.
#[derive(Component, Debug, Clone)]
pub struct Abed {
    pub spot: Entity,
    /// The place (feet) and the way it faces.
    pub at: DVec3,
    pub facing: Vec3,
    pub stage: Stage,
    /// Since the stage began (s).
    pub t: f32,
    /// The night slept through.
    pub slept: bool,
    /// One of the party sat up on a seat (no bed free), keeping watch.
    pub watch: bool,
    /// One of the party still on the way to it.
    pub walking: bool,
    controller: Option<CharacterController>,
    companion: Option<Companion>,
    active: Option<bool>,
    order: Option<NpcOrder>,
}

impl Abed {
    fn new(spot: Entity, at: DVec3, facing: Vec3) -> Self {
        Self {
            spot,
            at,
            facing,
            stage: Stage::Lying,
            t: 0.0,
            slept: false,
            watch: false,
            walking: false,
            controller: None,
            companion: None,
            active: None,
            order: None,
        }
    }
}

/// The hero's night: the bed and its rent, the dark, and what the sleep screen did.
#[derive(Resource, Debug, Clone, Copy)]
struct Night {
    bed: Bed,
    bed_e: Entity,
    veil: Option<Entity>,
    /// The dial's hand went round (the night was asked for).
    swept: bool,
    /// The clock jumped.
    jumped: bool,
    /// The screen shut this long (s).
    shut: f32,
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn say(world: &mut World, who: Entity, to: Option<Entity>, line: &str) {
    let speaker = world
        .get::<Name>(who)
        .map_or("Someone".to_string(), |n| n.as_str().to_string());
    world.write_message(SpokenLine {
        to,
        ..SpokenLine::new(who, speaker, line)
    });
}

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let p = world.get::<Transform>(e)?.translation;
    Some(if world.get::<crate::Hero>(e).is_some() {
        p - DVec3::Y * 0.95
    } else {
        p
    })
}

fn turn_to(facing: Vec3) -> Quat {
    let f = facing.with_y(0.0).normalize_or(Vec3::NEG_Z);
    Quat::from_rotation_y((-f.x).atan2(-f.z))
}

fn follow(world: &mut World, c: Entity, h: Entity) {
    let _ = call_api(
        world,
        "npc.companion",
        json!({"who": c.to_bits(), "leader": h.to_bits(), "command": "follow"}),
    );
}

/// Whether `e` lies in a bed (or sits up by one) for the night, by this module.
pub fn abed(world: &World, e: Entity) -> bool {
    world.get::<Abed>(e).is_some()
}

/// A bed's place to lie: the `sleep` spot nearest it.
pub fn spot_of(world: &mut World, bed: Entity) -> Option<Entity> {
    let at = world
        .get::<GlobalTransform>(bed)
        .map(|g| g.translation())
        .or_else(|| world.get::<Transform>(bed).map(|t| t.translation))?;
    let mut q = world.query::<(Entity, &Transform, &UseSpot)>();
    q.iter(world)
        .filter(|(_, _, s)| s.kind == SpotKind::Bed && s.action == clip::SLEEP)
        .map(|(e, t, _)| {
            let d = t.translation - at;
            (e, DVec2::new(d.x, d.z).length())
        })
        .filter(|(_, d)| *d <= SPOT_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// Whether nobody but `me` lies at `spot` (or has it).
fn free_for(world: &World, spot: Entity, me: Entity) -> bool {
    let taken = world
        .get::<SpotTaken>(spot)
        .is_some_and(|t| t.by != me && world.get_entity(t.by).is_ok());
    let abed = {
        let mut q = world.try_query::<(Entity, &Abed)>();
        q.as_mut()
            .is_some_and(|q| q.iter(world).any(|(e, a)| e != me && a.spot == spot))
    };
    !taken && !abed
}

/// The free place of `kind` (a bed, or a seat) nearest `at` within `within`, kept by nobody.
fn free_near(
    world: &mut World,
    me: Entity,
    at: DVec3,
    kind: SpotKind,
    within: f64,
) -> Option<Entity> {
    let action = if kind == SpotKind::Bed {
        clip::SLEEP
    } else {
        clip::SIT
    };
    let list: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &Transform, &UseSpot)>()
        .iter(world)
        .filter(|(_, _, s)| s.kind == kind && s.action == action && s.owner.is_empty())
        .map(|(e, t, _)| (e, t.translation))
        .collect();
    let w: &World = world;
    list.into_iter()
        .filter(|(e, p)| {
            p.distance(at) <= within && (p.y - at.y).abs() < 1.0 && free_for(w, *e, me)
        })
        .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
        .map(|(e, _)| e)
}

/// Whether the hero's hands or feet are taken (a body carried, sat at a table, a fight on).
fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// The hero goes to bed in `bed_e`: stood at its place and lying down, the sleep screen after
/// ([`LIE_S`]). False if it has no free place to lie or the hero is busy (the caller opens the
/// screen at once then).
pub fn go_to_bed(world: &mut World, h: Entity, bed_e: Entity) -> bool {
    let Some(bed) = world.get::<Bed>(bed_e).copied() else {
        return false;
    };
    if world.get::<Abed>(h).is_some() || busy(world, h) {
        return false;
    }
    let Some(spot) = spot_of(world, bed_e) else {
        return false;
    };
    if !free_for(world, spot, h) {
        return false;
    }
    let Some((at, facing)) = crate::dining::spot_frame(world, spot) else {
        return false;
    };
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    let controller = ent.take::<CharacterController>();
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
    crate::flow::place_hero(world, h, at, facing);
    crate::view::third_person(world);
    world.entity_mut(spot).insert(SpotTaken { by: h });
    world.entity_mut(h).insert(Abed {
        controller,
        ..Abed::new(spot, at, facing)
    });
    param(world, h, clip::SLEEP, 1.0);
    if let Some(mut i) = world.get_mut::<Interactable>(bed_e) {
        i.enabled = false;
    }
    world.insert_resource(Night {
        bed,
        bed_e,
        veil: None,
        swept: false,
        jumped: false,
        shut: 0.0,
    });
    turn_in(world, h, at);
    true
}

/// Those travelling with the hero go to a free bed near theirs, or a seat to watch from.
fn turn_in(world: &mut World, h: Entity, at: DVec3) {
    let members: Vec<Entity> = world
        .get::<Party>(h)
        .map(|p| p.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    for c in members {
        if world.get_entity(c).is_err() || world.get::<Abed>(c).is_some() {
            continue;
        }
        let downed = world
            .get::<engine_npc::NpcVitals>(c)
            .is_some_and(|v| v.downed);
        let near = feet(world, c).is_some_and(|p| p.distance(at) <= PARTY_NEAR_M);
        if downed || !near || crate::dining::seated(world, c) {
            continue;
        }
        let (spot, watch) = match free_near(world, c, at, SpotKind::Bed, PARTY_BED_M) {
            Some(s) => (s, false),
            None => match free_near(world, c, at, SpotKind::Chair, WATCH_SEAT_M) {
                Some(s) => (s, true),
                None => continue,
            },
        };
        let Some((place, facing)) = crate::dining::spot_frame(world, spot) else {
            continue;
        };
        let order = world.get::<NpcBrain>(c).and_then(|b| b.order);
        let mut ent = world.entity_mut(c);
        let companion = ent.take::<Companion>();
        let active = ent.get_mut::<engine_npc::Npc>().map(|mut n| {
            let was = n.active;
            n.active = false;
            was
        });
        if let Some(mut b) = ent.get_mut::<NpcBrain>() {
            b.order = None;
        }
        ent.insert((
            Abed {
                watch,
                walking: true,
                companion,
                active,
                order,
                ..Abed::new(spot, place, facing)
            },
            engine_npc::errands::Errand::new(engine_npc::errands::Task::GoTo {
                at: place,
                facing: Some(facing),
                action: String::new(),
            })
            .named(TO_BED),
        ));
        world.entity_mut(spot).insert(SpotTaken { by: c });
        if watch {
            say(world, c, Some(h), "No bed for me. I'll keep watch.");
        }
    }
}

/// One of the party at their place: held there, lying down (or sitting up to watch).
fn lie_there(world: &mut World, c: Entity, a: &mut Abed) {
    let mut ent = world.entity_mut(c);
    if ent
        .get::<engine_npc::errands::Errand>()
        .is_some_and(|x| x.name == TO_BED)
    {
        ent.remove::<engine_npc::errands::Errand>();
    }
    a.controller = ent.take::<CharacterController>();
    a.walking = false;
    a.t = 0.0;
    let t = Transform::from_translation(a.at).with_rotation(turn_to(a.facing));
    ent.insert((t, GlobalTransform::from(t)));
    param(world, c, "speed", 0.0);
    param(world, c, if a.watch { clip::SIT } else { clip::SLEEP }, 1.0);
}

/// Up again: what was taken given back; the hero at the bed's foot, one of the party falling
/// in behind `h`.
fn release(world: &mut World, e: Entity, h: Option<Entity>) {
    let Some(a) = world.get::<Abed>(e).cloned() else {
        return;
    };
    let is_hero = world.get::<crate::Hero>(e).is_some();
    let mut ent = world.entity_mut(e);
    ent.remove::<Abed>();
    if ent
        .get::<engine_npc::errands::Errand>()
        .is_some_and(|x| x.name == TO_BED)
    {
        ent.remove::<engine_npc::errands::Errand>();
    }
    if let Some(c) = a.controller {
        ent.insert(c);
    }
    if is_hero {
        ent.insert(PlayerControlled::default());
        if let Some(mut m) = ent.get_mut::<Mover>() {
            m.disabled = false;
            m.reset_motion();
        }
        let foot = a.at + (a.facing * FOOT_M).as_dvec3();
        crate::flow::place_hero(world, e, foot, a.facing);
        param(world, e, clip::SLEEP, 0.0);
        if let Some(n) = world.remove_resource::<Night>() {
            close_veil(world, n.veil);
            if let Some(mut i) = world.get_mut::<Interactable>(n.bed_e) {
                i.enabled = true;
            }
        }
    } else {
        if let Some(c) = a.companion {
            ent.insert(c);
        }
        if let (Some(was), Some(mut n)) = (a.active, ent.get_mut::<engine_npc::Npc>()) {
            n.active = was;
        }
        if let Some(mut b) = ent.get_mut::<NpcBrain>() {
            b.order = a.order;
        }
        param(world, e, clip::SLEEP, 0.0);
        param(world, e, clip::SIT, 0.0);
        if let Some(h) = h {
            follow(world, e, h);
        }
    }
    if world.get::<SpotTaken>(a.spot).is_some_and(|t| t.by == e) {
        world.entity_mut(a.spot).remove::<SpotTaken>();
    }
}

/// What one of the party says, up in the morning, by what they think of the hero.
pub fn good_morning(approval: i32, watched: bool) -> &'static str {
    if watched {
        return "A quiet night. Nothing came near.";
    }
    match engine_rpg::party::tier(approval) {
        "Devoted" => "Morning. You slept like the dead; I hadn't the heart to wake you.",
        "Loyal" => "Morning. Sleep well?",
        "Friendly" => "Morning. Ready when you are.",
        "Neutral" => "Up, then. Let's be off.",
        _ => "About time.",
    }
}

fn morning(world: &mut World, c: Entity, h: Option<Entity>, watched: bool) {
    let approval = h
        .and_then(|h| world.get::<Party>(h))
        .and_then(|p| p.members.iter().find(|m| m.who == Some(c)))
        .map_or(0, |m| m.approval);
    say(world, c, h, good_morning(approval, watched));
}

fn veil(world: &mut World) -> Option<Entity> {
    let el = El::new()
        .class("screen")
        .with_style(|s| s.bg(Color::hex(0x030305)).opacity(0.0));
    screens::spawn_screen(
        world,
        Screen {
            key: VEIL_SCREEN.into(),
            modal: false,
            layer: VEIL_LAYER,
            closable: false,
            ..Default::default()
        },
        &el,
    )
    .ok()
    .and_then(|s| s.root)
}

fn set_alpha(world: &mut World, e: Option<Entity>, alpha: f32) {
    if let Some(e) = e
        && let Some(mut n) = world.get_mut::<Node>(e)
        && n.style.opacity != Some(alpha)
    {
        n.style.opacity = Some(alpha);
    }
}

fn close_veil(world: &mut World, e: Option<Entity>) {
    if let Some(e) = e
        && world.get_entity(e).is_ok()
    {
        screens::close_screen(world, e, true);
    }
}

/// `e` kept at their place, turned as it faces.
fn hold(world: &mut World, e: Entity, a: &Abed) {
    let is_hero = world.get::<crate::Hero>(e).is_some();
    let at = if is_hero {
        a.at + DVec3::Y * 0.95
    } else {
        a.at
    };
    let q = turn_to(a.facing);
    if let Some(mut t) = world.get_mut::<Transform>(e)
        && (t.translation.distance(at) > 1e-4 || t.rotation.dot(q).abs() < 0.9999)
    {
        t.translation = at;
        t.rotation = q;
    }
    if is_hero && let Some(mut m) = world.get_mut::<Mover>(e) {
        m.facing = a.facing;
    }
}

/// The hero's night: lying down, the screen, the dark and the morning, getting up (`Update`).
fn hero_night(world: &mut World, mut skipped: Local<MessageCursor<TimeSkipped>>) {
    let jumped = match world.get_resource::<Messages<TimeSkipped>>() {
        Some(m) => skipped.read(m).any(|t| t.hours > 0.25),
        None => false,
    };
    let dt = world.resource::<Time>().delta_secs();
    let h = hero(world);
    let Some(mut a) = h.and_then(|h| world.get::<Abed>(h).cloned()) else {
        // Gone to bed no more (or no hero): no dark left behind.
        if let Some(n) = world.remove_resource::<Night>() {
            close_veil(world, n.veil);
        }
        return;
    };
    let Some(h) = h else { return };
    let Some(mut n) = world.get_resource::<Night>().copied() else {
        // Put to bed without a night (a load): up again.
        if a.stage != Stage::Waking {
            a.stage = Stage::Waking;
            a.t = 0.0;
            param(world, h, clip::SLEEP, 0.0);
        }
        a.t += dt;
        if a.t >= OUT_S {
            world.entity_mut(h).insert(a);
            release(world, h, None);
        } else {
            hold(world, h, &a);
            world.entity_mut(h).insert(a);
        }
        return;
    };
    n.jumped |= jumped;
    a.t += dt;
    match a.stage {
        Stage::Lying => {
            if a.t >= LIE_S {
                if world.contains_resource::<crate::hud::wait::WaitState>() {
                    crate::hud::wait::open_sleep(world, n.bed);
                }
                a.stage = Stage::Choosing;
                a.t = 0.0;
            }
        }
        Stage::Choosing => {
            let open = screens::find_screen(world, crate::hud::wait::SCREEN).is_some();
            let sweep = world
                .get_resource::<crate::hud::wait::WaitState>()
                .and_then(|w| w.sweep);
            n.swept |= sweep.is_some();
            n.shut = if open { 0.0 } else { n.shut + dt };
            let dark = match sweep {
                Some(s) => (s / DARKEN_S).clamp(0.0, 1.0),
                None if n.swept => 1.0,
                None => 0.0,
            };
            if dark > 0.0 && n.veil.is_none() {
                n.veil = veil(world);
            }
            set_alpha(world, n.veil, dark);
            if n.jumped {
                a.stage = Stage::Night;
                a.t = 0.0;
                a.slept = true;
                set_alpha(world, n.veil, 1.0);
            } else if !open && a.t > 0.2 && (!n.swept || n.shut >= JUMP_WAIT_S) {
                // Not slept after all (closed, or the bed not paid for): up again.
                a.stage = Stage::Waking;
                a.t = 0.0;
                param(world, h, clip::SLEEP, 0.0);
                close_veil(world, n.veil.take());
            }
        }
        Stage::Night => {
            let alpha = if a.t < HOLD_S {
                1.0
            } else {
                (1.0 - (a.t - HOLD_S) / CLEAR_S).max(0.0)
            };
            set_alpha(world, n.veil, alpha);
            if alpha <= 0.0 {
                close_veil(world, n.veil.take());
            }
            if a.t >= ASLEEP_S {
                a.stage = Stage::Waking;
                a.t = 0.0;
                param(world, h, clip::SLEEP, 0.0);
            }
        }
        Stage::Waking => {
            if a.t >= OUT_S {
                world.insert_resource(n);
                world.entity_mut(h).insert(a);
                release(world, h, None);
                return;
            }
        }
    }
    hold(world, h, &a);
    world.insert_resource(n);
    world.entity_mut(h).insert(a);
}

/// The party's night: to their beds, asleep with the hero, up a moment after (`Update`).
fn party_night(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let h = hero(world);
    let (stage, ht) = h
        .and_then(|h| world.get::<Abed>(h))
        .map_or((None, f32::MAX), |a| (Some(a.stage), a.t));
    let list: Vec<(Entity, Abed)> = world
        .query_filtered::<(Entity, &Abed), Without<crate::Hero>>()
        .iter(world)
        .map(|(e, a)| (e, a.clone()))
        .collect();
    for (c, mut a) in list {
        a.t += dt;
        let night = stage == Some(Stage::Night);
        if a.walking {
            let there = feet(world, c).is_some_and(|p| p.distance(a.at) <= THERE_M);
            if there || a.t >= WALK_S || night {
                lie_there(world, c, &mut a);
            }
        }
        a.slept |= night;
        let up_s = if a.watch { SIT_UP_S } else { OUT_S };
        let hero_up = match stage {
            None => true,
            Some(Stage::Waking) => ht >= WAKE_LAG_S,
            _ => false,
        };
        if a.stage != Stage::Waking && hero_up {
            if a.walking {
                world.entity_mut(c).insert(a);
                release(world, c, h);
                continue;
            }
            a.stage = Stage::Waking;
            a.t = 0.0;
            param(world, c, if a.watch { clip::SIT } else { clip::SLEEP }, 0.0);
        } else if a.stage == Stage::Waking && a.t >= up_s {
            let (slept, watched) = (a.slept, a.watch);
            world.entity_mut(c).insert(a);
            release(world, c, h);
            if slept {
                morning(world, c, h, watched);
            }
            continue;
        }
        if !a.walking {
            hold(world, c, &a);
        }
        world.entity_mut(c).insert(a);
    }
}

/// The party put to bed kept out of their day where they lie (`FixedUpdate`, after the NPC
/// module's list for the step).
fn keep_abed(world: &mut World) {
    let held: Vec<Entity> = world
        .query_filtered::<(Entity, &Abed), Without<crate::Hero>>()
        .iter(world)
        .filter(|(_, a)| !a.walking)
        .map(|(e, _)| e)
        .collect();
    if held.is_empty() {
        return;
    }
    let Some(mut sleepers) = world.get_resource_mut::<engine_npc::minds::Sleepers>() else {
        return;
    };
    for e in held {
        if !sleepers.holds(e) {
            sleepers.out.push((e, false));
        }
    }
}

/// New beds get their prompt.
pub fn prompt_beds(mut commands: Commands, beds: Query<(Entity, &Bed), Without<Interactable>>) {
    for (e, bed) in &beds {
        commands
            .entity(e)
            .insert(Interactable::new(verb(bed)).reach(2.0));
    }
}

/// The use key on a bed: the hero goes to bed in it (the sleep screen once they lie there; at
/// once if it has no place to lie).
pub fn use_beds(mut commands: Commands, mut used: MessageReader<Interact>, beds: Query<&Bed>) {
    for u in used.read() {
        let Ok(bed) = beds.get(u.target).copied() else {
            continue;
        };
        let (actor, target) = (u.actor, u.target);
        commands.queue(move |world: &mut World| {
            if crate::flow::hero(world) != Some(actor) || abed(world, actor) {
                return;
            }
            if !go_to_bed(world, actor, target) {
                // The sleep screen: how long, and what it gives (it sleeps through `sleep`).
                crate::hud::wait::open_sleep(world, bed);
            }
        });
    }
}

/// The player sleeps in `bed`: pays its rent, then the night passes.
pub fn sleep(world: &mut World, bed: Bed) {
    let call =
        |world: &mut World, api: &str, args| engine::core::registry::call_api(world, api, args);
    let out = if bed.rent > 0 {
        call(world, "rpg.rent_room", json!({"price": bed.rent}))
    } else {
        call(
            world,
            "rpg.rest",
            json!({"hours": NIGHT_HOURS, "bed": true}),
        )
    };
    let (title, kind) = match &out {
        Ok(v) if v["ok"] == false => (
            format!(
                "You can't pay for the bed: {}",
                v["why"].as_str().unwrap_or("no money")
            ),
            "warn",
        ),
        Ok(_) => {
            if bed.rent > 0 && !bed.inn.is_empty() {
                let _ = call(world, "story.facts", json!({"set": {"lodging": bed.inn}}));
            }
            // The game saves when you sleep (wiki play/difficulty.md, "Saving").
            crate::saves::autosave_soon(world);
            ("You sleep the night through".to_string(), "good")
        }
        Err(e) => (format!("You can't sleep here: {e}"), "bad"),
    };
    let _ = call(world, "ui.notify", json!({"title": title, "kind": kind}));
}

/// What the tour logs: who is abed, at what stage, and the dark.
pub fn summary(world: &mut World) -> String {
    let night = world
        .get_resource::<Night>()
        .map(|n| (n.swept, n.jumped, n.veil.is_some()));
    let alpha = world
        .get_resource::<Night>()
        .and_then(|n| n.veil)
        .and_then(|v| world.get::<Node>(v))
        .and_then(|n| n.style.opacity);
    let mut out = Vec::new();
    let list: Vec<(Entity, Abed)> = world
        .query::<(Entity, &Abed)>()
        .iter(world)
        .map(|(e, a)| (e, a.clone()))
        .collect();
    for (e, a) in list {
        let name = world
            .get::<Name>(e)
            .map_or("?".to_string(), |n| n.as_str().to_string());
        let p = world.get::<AnimationParams>(e);
        let (sleep, sit) = (
            p.map_or(0.0, |p| p.get(clip::SLEEP)),
            p.map_or(0.0, |p| p.get(clip::SIT)),
        );
        let d = feet(world, e).map(|f| f.distance(a.at));
        out.push(format!(
            "{name}: {:?} {:.1}s slept {} watch {} walking {} sleep {sleep} sit {sit} {d:.2?} m off",
            a.stage, a.t, a.slept, a.watch, a.walking
        ));
    }
    format!(
        "night (swept, jumped, veil) {night:?} alpha {alpha:?}; {}",
        out.join("; ")
    )
}

/// The bed systems.
pub fn register(app: &mut App) {
    app.add_systems(FixedUpdate, keep_abed.after(engine_npc::NpcSet::Prepare));
    app.add_systems(
        Update,
        (prompt_beds, use_beds, hero_night, party_night).chain(),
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
        app.add_plugins((engine::input::InputPlugin, engine::world::WorldPlugin));
        register(&mut app);
        app
    }

    /// A bed 2 m long along Z at `x`, its place to lie at its middle facing −Z.
    fn bed(app: &mut App, x: f64, name: &str) -> (Entity, Entity) {
        let b = app
            .world
            .spawn((
                Name::new(format!("{name} bed")),
                Bed::default(),
                Transform::from_translation(DVec3::new(x, 0.15, 0.0)),
            ))
            .id();
        let s = app
            .world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(DVec3::new(x, 0.0, 0.0)),
                UseSpot {
                    kind: SpotKind::Bed,
                    action: clip::SLEEP.into(),
                    ..Default::default()
                },
            ))
            .id();
        (b, s)
    }

    fn hero(app: &mut App, at: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                Transform::from_translation(at + DVec3::Y * 0.95),
            ))
            .id()
    }

    fn sleep_of(app: &App, e: Entity) -> f32 {
        app.world
            .get::<AnimationParams>(e)
            .map_or(0.0, |p| p.get(clip::SLEEP))
    }

    /// To bed: put at its place lying down, the hero's keys taken; the screen not opened (none
    /// here, as if closed) they get up again and are given back at the bed's foot.
    #[test]
    fn to_bed_they_lie_down_and_not_sleeping_get_up_again() {
        let mut app = app();
        let (b, s) = bed(&mut app, 0.0, "bed 1");
        let h = hero(&mut app, DVec3::new(0.0, 0.0, -1.6));
        app.update();
        assert_eq!(spot_of(&mut app.world, b), Some(s));
        assert!(go_to_bed(&mut app.world, h, b));
        assert!(!go_to_bed(&mut app.world, h, b), "once");
        let p = app.world.get::<Transform>(h).unwrap().translation;
        assert!((p - DVec3::Y * 0.95).length() < 1e-6, "at the place: {p}");
        assert!(app.world.get::<PlayerControlled>(h).is_none());
        assert_eq!(sleep_of(&app, h), 1.0);
        for _ in 0..((LIE_S * 20.0) as usize + 2) {
            app.update();
        }
        assert_eq!(app.world.get::<Abed>(h).unwrap().stage, Stage::Choosing);
        for _ in 0..6 {
            app.update();
        }
        let a = app.world.get::<Abed>(h).expect("still abed");
        assert_eq!(a.stage, Stage::Waking, "nothing slept: up again");
        assert_eq!(sleep_of(&app, h), 0.0);
        for _ in 0..((OUT_S * 20.0) as usize + 2) {
            app.update();
        }
        assert!(app.world.get::<Abed>(h).is_none());
        assert!(app.world.get::<PlayerControlled>(h).is_some());
        let p = app.world.get::<Transform>(h).unwrap().translation;
        assert!(
            (p.z - f64::from(-FOOT_M)).abs() < 1e-3,
            "at the bed's foot: {p}"
        );
        assert!(app.world.get::<SpotTaken>(s).is_none(), "the bed free");
    }

    /// The night: one of the party takes the next bed; the clock jumps, the dark clears on the
    /// hero still asleep, then they get up, and their companion a moment after, with a word.
    #[test]
    fn the_party_takes_the_next_bed_and_wakes_after_the_hero() {
        let mut app = app();
        let (b, _) = bed(&mut app, 0.0, "bed 1");
        let (_, s2) = bed(&mut app, 1.4, "bed 2");
        let h = hero(&mut app, DVec3::new(0.0, 0.0, -1.6));
        let v = app
            .world
            .spawn((
                Name::new("Vessa Thorn"),
                Transform::from_translation(DVec3::new(1.4, 0.0, -0.2)),
                engine_npc::Npc::default(),
            ))
            .id();
        app.world.entity_mut(h).insert(Party {
            members: vec![engine_rpg::party::Member {
                who: Some(v),
                name: "Vessa Thorn".into(),
                approval: 30,
                ..Default::default()
            }],
        });
        app.update();
        assert!(go_to_bed(&mut app.world, h, b));
        let a = app.world.get::<Abed>(v).expect("turned in").clone();
        assert_eq!(a.spot, s2);
        assert!(a.walking && !a.watch);
        app.update();
        assert!(
            !app.world.get::<Abed>(v).unwrap().walking,
            "near: lying down"
        );
        assert_eq!(sleep_of(&app, v), 1.0);
        for _ in 0..((LIE_S * 20.0) as usize + 2) {
            app.update();
        }
        // The hand went round and the clock jumped.
        app.world.resource_mut::<Night>().swept = true;
        app.world.write_message(TimeSkipped {
            hours: 8.0,
            from_s: 0.0,
            to_s: 8.0 * 3600.0,
        });
        app.update();
        assert_eq!(app.world.get::<Abed>(h).unwrap().stage, Stage::Night);
        for _ in 0..((ASLEEP_S * 20.0) as usize + 2) {
            app.update();
        }
        assert_eq!(app.world.get::<Abed>(h).unwrap().stage, Stage::Waking);
        assert_eq!(sleep_of(&app, v), 1.0, "she sleeps on a moment");
        for _ in 0..((WAKE_LAG_S * 20.0) as usize + 2) {
            app.update();
        }
        assert_eq!(sleep_of(&app, v), 0.0, "and gets up");
        for _ in 0..((OUT_S * 20.0) as usize + 4) {
            app.update();
        }
        assert!(app.world.get::<Abed>(h).is_none());
        assert!(app.world.get::<Abed>(v).is_none());
        assert!(app.world.get::<SpotTaken>(s2).is_none());
        assert_eq!(good_morning(30, false), "Morning. Ready when you are.");
    }
}
