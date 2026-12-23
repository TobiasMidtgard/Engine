//! Traces (wiki play/stealth.md, "Bodies and evidence"): what the player leaves behind that the
//! people about may notice, besides bodies and blood ([`crate::bodies`]).
//!
//! * **A door left open** ([`TraceKind::Door`]): one the player opened that was shut, still
//!   standing open.
//! * **A lamp out** ([`TraceKind::Lamp`]): a kept lamp the player put out while it should burn
//!   ([`crate::lamps::douse`]).
//! * **Footprints** ([`TraceKind::Prints`]): the player's prints where the ground keeps them
//!   (snow, mud; the terrain presses them in) and, for [`SOILED_STEPS`] steps after walking
//!   through spilt flour ([`FlourSpill`]) or mud, on any floor: drawn, white for flour and brown
//!   for mud, fainter step by step. They go after [`PRINT_HOURS`]. Sneak's Ghost leaves none.
//! * **Found**: every half second the people about look round, as for bodies: within their
//!   eyes' cone, nothing in the way, sooner in the light. A lamp gone dark is seen from
//!   [`FIND_M`] x [`LAMP_SCALE`], an open door from x [`DOOR_SCALE`], prints from x
//!   [`PRINT_SCALE`] (prints only at night or indoors in a private room: by day in the lanes
//!   everyone leaves them). One finder each.
//! * **Then**: they go over and look ([`crate::hearing::go_look`]) and put it right: shut the
//!   door, light the lamp. Prints they follow, a few at a time, to the last one, where the
//!   place is roused as a found body rouses it, for a quarter of the time.
//! * **Things missing** ([`TraceKind::Missing`]): a household's chest emptied, a thing of
//!   theirs gone from where it lay ([`crate::owned`]). Only those it was taken from know
//!   anything is missing, and only from near ([`MISSING_SCALE`]), at any hour; what they do
//!   then is [`crate::owned`]'s.
//! * Story event `trace_found` (actor the finder, target the door, lamp or print; item door,
//!   lamp, prints or missing); a toast when it is near you.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::interact::Interact;
use engine::world::interior::Portal;
use engine::world::{ContactKind, GroundContact, StoryEvent};
use engine_fire::lamps::{Lamp, LampKind};
use engine_rpg::Skills;
use engine_rpg::stealth::Floor;
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};

use crate::bodies::{FIND_M, ROUSED_HOURS};
use crate::doors::Hinged;
use crate::flow::hero;
use crate::hearing::{Curious, Looked, Then, can_look, go_look_for};
use crate::lamps::Doused;

/// How long a print lasts, game hours.
pub const PRINT_HOURS: f64 = 2.0;
/// How many steps after flour or mud still leave a print.
pub const SOILED_STEPS: u32 = 14;
/// The most prints kept (the oldest go).
pub const PRINTS_MAX: usize = 160;
/// A new trail starts after a gap this long, m.
const TRAIL_GAP_M: f64 = 6.0;
/// How many prints a follower goes on at a time.
pub const FOLLOW_AHEAD: u32 = 4;
/// How long a follower looks at each print, s.
const FOLLOW_LOOK_S: f32 = 0.5;
/// How far, as a share of [`FIND_M`], each kind of trace is noticed.
pub const LAMP_SCALE: f64 = 1.2;
pub const DOOR_SCALE: f64 = 0.9;
pub const PRINT_SCALE: f64 = 0.45;
/// A gap where something was is seen only from near: a quarter of the bodies' reach.
pub const MISSING_SCALE: f64 = 0.25;
/// How often the people about look round, s.
const LOOK_EVERY_S: f32 = 0.5;
/// How many of the newest prints are looked for each time.
const PRINTS_LOOKED_FOR: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceKind {
    Door,
    Lamp,
    Prints,
    Missing,
}

impl TraceKind {
    pub fn id(self) -> &'static str {
        match self {
            TraceKind::Door => "door",
            TraceKind::Lamp => "lamp",
            TraceKind::Prints => "prints",
            TraceKind::Missing => "missing",
        }
    }

    fn scale(self) -> f64 {
        match self {
            TraceKind::Door => DOOR_SCALE,
            TraceKind::Lamp => LAMP_SCALE,
            TraceKind::Prints => PRINT_SCALE,
            TraceKind::Missing => MISSING_SCALE,
        }
    }
}

/// Something the player left that could be noticed.
#[derive(Component, Debug, Clone, Copy)]
pub struct Trace {
    pub kind: TraceKind,
    /// The door, the lamp, or the print itself.
    pub of: Entity,
    pub at: DVec3,
    /// Game hours when it was made.
    pub made_h: f64,
    pub found: bool,
}

/// What made a print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Soil {
    Flour,
    Mud,
    Snow,
}

/// One of the player's footprints, in a trail.
#[derive(Component, Debug, Clone, Copy)]
pub struct Print {
    pub trail: u32,
    pub n: u32,
    pub with: Soil,
}

/// A door the player opened (it is a trace while it stands open).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Touched;

/// Spilt flour on a floor: walk through it and your feet leave white prints.
#[derive(Component, Debug, Clone, Copy)]
pub struct FlourSpill {
    pub radius: f32,
}

/// The player's feet, floury or muddy, for a few more steps.
#[derive(Component, Debug, Clone, Copy)]
pub struct Soiled {
    pub steps: u32,
    pub with: Soil,
}

/// The trail being laid.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Trail {
    pub trail: u32,
    pub n: u32,
    pub last: Option<DVec3>,
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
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
        toast::notify(world, ToastKind::Bad, "ui_search", title, text, 5.0);
    }
}

/// Whether the hero is near enough `p` to be told what happens there.
fn near_me(world: &mut World, p: DVec3) -> bool {
    hero(world)
        .and_then(|h| pos(world, h))
        .is_some_and(|m| m.distance(p) <= 60.0)
}

// ---------------------------------------------------------------- made

/// A door the player opens is marked (`Update`).
fn touch_doors(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for u in uses {
        if u.actor == h && world.get::<Hinged>(u.target).is_some() {
            world.entity_mut(u.target).insert(Touched);
        }
    }
}

fn print_look(with: Soil, strength: f32) -> StandardMaterial {
    let (rgb, a) = match with {
        Soil::Flour => (0xf1ede2, 0.9),
        Soil::Mud => (0x3b2a1c, 0.85),
        Soil::Snow => (0xffffff, 0.5),
    };
    StandardMaterial::hex(rgb)
        .with_roughness(0.95)
        .with_alpha(a * (0.35 + 0.65 * strength.clamp(0.0, 1.0)))
}

/// Lays a print at `at` (turned `yaw`), drawn when `drawn`.
fn lay_print(world: &mut World, at: DVec3, yaw: f32, with: Soil, strength: f32, drawn: bool) {
    let made_h = hours(world);
    let mut trail = world.get_resource::<Trail>().copied().unwrap_or_default();
    if trail.last.is_none_or(|l| l.distance(at) > TRAIL_GAP_M) {
        trail.trail += 1;
        trail.n = 0;
    }
    trail.n += 1;
    trail.last = Some(at);
    world.insert_resource(trail);
    let t = Transform::from_translation(at + DVec3::Y * 0.004)
        .with_rotation(Quat::from_rotation_y(yaw))
        .with_scale(Vec3::new(0.05, 1.0, 0.125));
    let mut e = world.spawn((
        Name::new("footprint"),
        Print {
            trail: trail.trail,
            n: trail.n,
            with,
        },
        t,
        GlobalTransform::from(t),
    ));
    if drawn {
        e.insert(MeshRenderer {
            cast_shadows: false,
            ..MeshRenderer::new(
                Shape::Cylinder {
                    radius: 1.0,
                    height: 0.003,
                    segments: 14,
                },
                print_look(with, strength),
            )
        });
    }
    let id = e.id();
    world.entity_mut(id).insert(Trace {
        kind: TraceKind::Prints,
        of: id,
        at,
        made_h,
        found: false,
    });
    // The oldest go.
    let mut all: Vec<(Entity, f64)> = world
        .query::<(Entity, &Trace, &Print)>()
        .iter(world)
        .map(|(e, t, _)| (e, t.made_h))
        .collect();
    if all.len() > PRINTS_MAX {
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        let extra = all.len() - PRINTS_MAX;
        for (old, _) in all.into_iter().take(extra) {
            world.despawn(old);
        }
    }
}

/// The player's steps leave prints in snow and mud, and on any floor after flour or mud
/// (`Update`).
fn step_prints(world: &mut World, mut seen: Local<MessageCursor<GroundContact>>) {
    let steps: Vec<GroundContact> = match world.get_resource::<Messages<GroundContact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    let steps: Vec<GroundContact> = steps
        .into_iter()
        .filter(|c| c.entity == Some(h) && c.kind == ContactKind::Foot)
        .collect();
    if steps.is_empty() {
        return;
    }
    let ghost = world
        .get::<Skills>(h)
        .is_some_and(|s| s.has_perk("sneak", "ghost"));
    let spills: Vec<(DVec3, f32)> = world
        .query::<(&Transform, &FlourSpill)>()
        .iter(world)
        .map(|(t, f)| (t.translation, f.radius))
        .collect();
    // What the feet stand on (the floor's own surface, not the ground under the house).
    let floor = engine_rpg::stealth::floor_under(world, h);
    for c in steps {
        let in_flour = spills.iter().any(|(p, r)| {
            (c.position - *p).with_y(0.0).length() <= f64::from(*r)
                && (c.position.y - p.y).abs() < 0.4
        });
        if in_flour {
            world.entity_mut(h).insert(Soiled {
                steps: SOILED_STEPS,
                with: Soil::Flour,
            });
            continue;
        }
        if ghost {
            continue;
        }
        match floor {
            Floor::Snow => lay_print(world, c.position, c.yaw, Soil::Snow, 1.0, false),
            Floor::Mud => {
                lay_print(world, c.position, c.yaw, Soil::Mud, 1.0, false);
                world.entity_mut(h).insert(Soiled {
                    steps: SOILED_STEPS,
                    with: Soil::Mud,
                });
            }
            _ => {
                let Some(mut s) = world.get::<Soiled>(h).copied() else {
                    continue;
                };
                let strength = s.steps as f32 / SOILED_STEPS as f32;
                lay_print(world, c.position, c.yaw, s.with, strength, true);
                s.steps -= 1;
                if s.steps == 0 {
                    world.entity_mut(h).remove::<Soiled>();
                } else {
                    world.entity_mut(h).insert(s);
                }
            }
        }
    }
}

/// Doors left open and lamps left out become traces; put right, they stop being ones; old
/// prints go (`Update`, every [`LOOK_EVERY_S`]).
fn keep_traces(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = LOOK_EVERY_S;
    let now = hours(world);
    let h = hero(world);
    let traces: Vec<(Entity, Trace)> = world
        .query::<(Entity, &Trace)>()
        .iter(world)
        .map(|(e, t)| (e, *t))
        .collect();
    let has = |of: Entity| traces.iter().any(|(_, t)| t.of == of);
    // Doors.
    let doors: Vec<(Entity, f32, DVec3)> = world
        .query_filtered::<(Entity, &Portal, &Transform), With<Touched>>()
        .iter(world)
        .map(|(e, p, t)| (e, p.open, t.translation))
        .collect();
    for (d, open, at) in doors {
        if open > 0.5 {
            if !has(d) {
                world.spawn((
                    Name::new("trace: door"),
                    Trace {
                        kind: TraceKind::Door,
                        of: d,
                        at,
                        made_h: now,
                        found: false,
                    },
                ));
            }
        } else {
            world.entity_mut(d).remove::<Touched>();
        }
    }
    // Lamps the hero put out.
    let lamps: Vec<Entity> = world
        .query::<(Entity, &Doused)>()
        .iter(world)
        .filter(|(_, d)| d.by.is_some() && d.by == h)
        .map(|(e, _)| e)
        .collect();
    for l in lamps {
        if !has(l)
            && crate::lamps::out_when_it_should_burn(world, l)
            && let Some(at) = crate::lamps::flame_at(world, l)
        {
            world.spawn((
                Name::new("trace: lamp"),
                Trace {
                    kind: TraceKind::Lamp,
                    of: l,
                    at,
                    made_h: now,
                    found: false,
                },
            ));
        }
    }
    // Put right, or gone.
    for (e, t) in traces {
        let gone = match t.kind {
            TraceKind::Door => world.get::<Portal>(t.of).is_none_or(|p| p.open <= 0.5),
            TraceKind::Lamp => world.get::<Doused>(t.of).is_none(),
            TraceKind::Prints => now - t.made_h > PRINT_HOURS,
            TraceKind::Missing => crate::owned::gap_gone(world, e, &t, now),
        };
        if gone && world.get_entity(e).is_ok() {
            world.despawn(e);
        }
    }
}

// ---------------------------------------------------------------- found

/// Who notices which trace this look (`Update`, every [`LOOK_EVERY_S`]).
fn look_for_traces(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = LOOK_EVERY_S;
    let mut traces: Vec<(Entity, Trace)> = world
        .query::<(Entity, &Trace)>()
        .iter(world)
        .filter(|(_, t)| !t.found)
        .map(|(e, t)| (e, *t))
        .collect();
    if traces.is_empty() {
        return;
    }
    // Of the prints, the newest few; and only when prints are anything to wonder at (by day
    // in the lanes everyone leaves them).
    let quiet = crate::hearing::quiet_time(world);
    traces.sort_by(|a, b| b.1.made_h.total_cmp(&a.1.made_h));
    let mut prints = 0;
    traces.retain(|(_, t)| {
        if t.kind != TraceKind::Prints {
            return true;
        }
        prints += 1;
        quiet && prints <= PRINTS_LOOKED_FOR
    });
    let people: Vec<(Entity, DVec3)> = {
        let mut q = world.query_filtered::<(Entity, &Transform), Or<(
            With<crate::people::Person>,
            With<engine_npc::NpcBrain>,
        )>>();
        q.iter(world).map(|(e, t)| (e, t.translation)).collect()
    };
    let finders: Vec<(Entity, DVec3)> = people
        .into_iter()
        .filter(|(e, _)| can_look(world, *e))
        .collect();
    if finders.is_empty() {
        return;
    }
    for (e, t) in traces {
        if world.get::<Trace>(e).is_none_or(|t| t.found) {
            continue;
        }
        let scale = t.kind.scale();
        let point = t.at
            + DVec3::Y
                * if t.kind == TraceKind::Prints {
                    0.02
                } else {
                    0.0
                };
        let near: Vec<Entity> = finders
            .iter()
            .filter(|(_, fp)| fp.distance(point) <= FIND_M * scale + 1.0)
            .map(|(f, _)| *f)
            .filter(|f| world.get::<Curious>(*f).is_none())
            // What is missing is known only to those it was taken from.
            .filter(|f| t.kind != TraceKind::Missing || crate::owned::knows_gap(world, *f, e))
            .collect();
        if near.is_empty() {
            continue;
        }
        // A dark lamp shows by being dark; the rest by the light on them.
        let vis = if t.kind == TraceKind::Lamp {
            1.0
        } else {
            crate::sneak::visibility({
                let (d, s, l) = crate::sneak::lux_at(world, point, t.of);
                d + s + l
            })
        };
        if let Some(f) = near
            .into_iter()
            .find(|f| crate::bodies::sees(world, *f, t.of, point, vis, scale))
        {
            found(world, f, e, t);
        }
    }
}

/// `finder` has noticed trace `e`.
fn found(world: &mut World, finder: Entity, e: Entity, t: Trace) {
    match t.kind {
        TraceKind::Prints => {
            let trail = world.get::<Print>(e).map(|p| p.trail);
            let all: Vec<Entity> = world
                .query::<(Entity, &Print)>()
                .iter(world)
                .filter(|(_, p)| Some(p.trail) == trail)
                .map(|(e, _)| e)
                .collect();
            for p in all {
                if let Some(mut tr) = world.get_mut::<Trace>(p) {
                    tr.found = true;
                }
            }
        }
        _ => {
            if let Some(mut tr) = world.get_mut::<Trace>(e) {
                tr.found = true;
            }
        }
    }
    world.write_message(StoryEvent {
        kind: "trace_found".into(),
        actor: Some(finder),
        target: Some(t.of),
        item: t.kind.id().into(),
        ..Default::default()
    });
    if t.kind == TraceKind::Missing {
        go_look_for(
            world,
            finder,
            t.at,
            "missing",
            Then::Nothing,
            crate::hearing::LOOK_S,
        );
        crate::owned::missed(world, finder, e, t);
        return;
    }
    let then = match t.kind {
        TraceKind::Door => Then::ShutDoor(t.of),
        TraceKind::Lamp => Then::Relight(t.of),
        TraceKind::Prints | TraceKind::Missing => Then::Follow(e),
    };
    let look_s = if t.kind == TraceKind::Prints {
        FOLLOW_LOOK_S
    } else {
        crate::hearing::LOOK_S
    };
    go_look_for(world, finder, t.at, t.kind.id(), then, look_s);
    if !near_me(world, t.at) {
        return;
    }
    let who = name_of(world, finder);
    let (title, text) = match t.kind {
        TraceKind::Door => (
            format!("{who} noticed {} open", door_words(world, t.of)),
            "They go to shut it.".to_string(),
        ),
        TraceKind::Lamp => (
            format!("{who} noticed the {} out", lamp_word(world, t.of)),
            "They go to light it again.".to_string(),
        ),
        TraceKind::Prints => {
            let what = match world.get::<Print>(e).map(|p| p.with) {
                Some(Soil::Flour) => "floury footprints",
                Some(Soil::Mud) => "muddy footprints",
                _ => "footprints",
            };
            (
                format!("{who} found your {what}"),
                "They are following them.".to_string(),
            )
        }
        // Said by crate::owned.
        TraceKind::Missing => return,
    };
    note(world, &title, &text);
}

fn door_words(world: &World, door: Entity) -> String {
    match world.get::<Name>(door).map(|n| n.as_str().to_lowercase()) {
        Some(n) if n.contains("door") => format!("the {n}"),
        _ => "a door".to_string(),
    }
}

fn lamp_word(world: &World, lamp: Entity) -> &'static str {
    match world.get::<Lamp>(lamp).map(|l| l.kind) {
        Some(LampKind::Candle) => "candle",
        Some(LampKind::Torch) => "torch",
        _ => "lantern",
    }
}

/// The word that `who` lit a lamp the player had put out (from [`crate::lamps`]).
pub fn said_relit(world: &mut World, who: Entity, lamp: Entity) {
    let Some(at) = crate::lamps::flame_at(world, lamp) else {
        return;
    };
    if near_me(world, at) {
        let name = name_of(world, who);
        let what = lamp_word(world, lamp);
        note(
            world,
            &format!("{name} lit the {what} again"),
            "Someone has been here, and they know it.",
        );
    }
}

/// The next print to go to from `print` in its trail: a few on, or the last.
pub fn next_print(world: &mut World, print: Entity) -> Option<Entity> {
    let p = *world.get::<Print>(print)?;
    let mut q = world.query::<(Entity, &Print)>();
    let later: Vec<(Entity, u32)> = q
        .iter(world)
        .filter(|(_, o)| o.trail == p.trail && o.n > p.n)
        .map(|(e, o)| (e, o.n))
        .collect();
    let within = later
        .iter()
        .filter(|(_, n)| *n <= p.n + FOLLOW_AHEAD)
        .max_by_key(|(_, n)| *n);
    within
        .or_else(|| later.iter().min_by_key(|(_, n)| *n))
        .map(|(e, _)| *e)
}

/// Those sent to look put right what they found, or follow the prints on (`Update`).
fn put_right(world: &mut World, mut seen: Local<MessageCursor<Looked>>) {
    let looked: Vec<Looked> = match world.get_resource::<Messages<Looked>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for l in looked {
        match l.then {
            Then::ShutDoor(d) => {
                if let Some(mut p) = world.get_mut::<Portal>(d) {
                    p.open = 0.0;
                }
                world.entity_mut(d).remove::<Touched>();
            }
            Then::Follow(print) => match next_print(world, print) {
                Some(n) => {
                    if let Some(at) = world.get::<Trace>(n).map(|t| t.at) {
                        go_look_for(world, l.who, at, "prints", Then::Follow(n), FOLLOW_LOOK_S);
                    }
                }
                None => {
                    // The end of the trail: they look about here, on their guard.
                    let until = hours(world) + ROUSED_HOURS * 0.25;
                    world
                        .get_resource_or_insert_with(crate::bodies::Roused::default)
                        .areas
                        .push((l.at, until));
                    go_look_for(
                        world,
                        l.who,
                        l.at,
                        "prints",
                        Then::Nothing,
                        crate::hearing::LOOK_S,
                    );
                    if near_me(world, l.at) {
                        let who = name_of(world, l.who);
                        note(
                            world,
                            &format!("{who} followed your prints here"),
                            "They are on their guard now.",
                        );
                    }
                }
            },
            _ => {}
        }
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Trail>().add_systems(
        Update,
        (
            touch_doors,
            step_prints,
            keep_traces,
            look_for_traces,
            put_right,
        )
            .chain(),
    );
}
