//! A hand with the limewash: the hero takes up a brush beside a neighbour whitewashing their
//! house front.
//!
//! Now and then of a fair evening a West End household limewashes the wall beside its door
//! ([`engine_npc::limewash`]): out with the bucket and the long brush, a fresh band growing
//! white along the wall. The hero could only watch. Now, beside one at it:
//!
//! * **"Take up a brush with ..."**: the hero works the wall behind them (param `limewash`, the
//!   long brush up and down), going over the fresh lime as it goes on; two at it, the band
//!   grows twice as fast ([`engine_npc::limewash::WASH_S`] a wall each). The hero keeps to the
//!   fresh edge as it moves.
//! * **Done.** When the wall is white (or the worker packs up, after [`LEAST_S`] of work):
//!   thanks, a chit for the morning's ale, and the story word `lent_a_hand` (`limewash`: a good
//!   turn the Valley remembers, [`crate::goodturns`]). Walked off, the hero stops.
//!
//! Limewash was a neighbourly job, two at a wall with a brush each (the Weald & Downland
//! museum's notes), and helping at a chore is how Kingdom Come: Deliverance's villagers come to
//! like you.

use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::{LineKind, SpokenLine, StoryEvent};
use engine_npc::limewash::{Job, Limewash, STAND_OUT_M, Stage, WASH_FROM_M, WASH_S, Wall};
use engine_rpg::Belongings;

use crate::flow::hero;

/// The worker within this of the hero is offered help (m).
pub const NEAR_M: f64 = 2.6;
/// The hero works this far behind the fresh edge (m), and is moved up to it again once it
/// has gone this far on (m).
pub const BEHIND_M: f64 = 0.75;
pub const STEP_ON_M: f64 = 0.35;
/// Walked this far off their place, the hero has stopped (m).
pub const OFF_M: f64 = 1.1;
/// Work this long (s) earns the thanks if the worker packs up first.
pub const LEAST_S: f32 = 12.0;
/// The brush's animation param.
pub const PARAM: &str = "limewash";
const VERB: &str = "Take up a brush with";
const THANKS: [&str; 3] = [
    "Look at that! Done in half the time. Here, a chit for your ale.",
    "Two brushes beat one. That's a wall to be proud of. Take this for your trouble.",
    "There. White as a gull. My thanks to you, and here's a little something.",
];
const WELCOME: &str = "Grab the other brush, then. Thin coats, mind.";

/// The hero at a wall: whose home, the worker, where the hero was put and for how long.
#[derive(Debug, Clone, PartialEq)]
pub struct Helping {
    pub home: String,
    pub worker: Entity,
    pub at: DVec3,
    pub t: f32,
}

/// The hero's limewashing.
#[derive(Resource, Debug, Clone, Default)]
pub struct Limewashing {
    pub helping: Option<Helping>,
    /// Walls the hero helped finish: (home, how long the hero worked, s).
    pub helped: Vec<(String, f32)>,
}

/// The use point by the wall.
#[derive(Component, Debug, Clone, Copy)]
struct WallPoint;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn first_name(world: &World, e: Entity) -> String {
    crate::rumours::called(&name_of(world, e))
}

fn set_param(world: &mut World, e: Entity, v: f32) {
    if let Some(mut p) = world.get_mut::<AnimationParams>(e)
        && p.get(PARAM) != v
    {
        p.set(PARAM, v);
    }
}

fn say(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

/// Where the hero works the wall with `done` of it washed: behind the fresh edge, out from the
/// wall where the worker stands, and the way to the wall.
pub fn place(wall: &Wall, done: f64) -> (DVec3, DVec3) {
    let along = (wall.edge(done) - BEHIND_M).max(WASH_FROM_M + 0.15);
    (
        Wall::at(wall.door, wall.out, wall.side, along, STAND_OUT_M),
        wall.face(),
    )
}

/// The walls being washed now, each with its job and how much is done.
pub fn at_it(world: &World) -> Vec<(Job, Wall, f64)> {
    let Some(l) = world.get_resource::<Limewash>() else {
        return Vec::new();
    };
    l.jobs
        .iter()
        .filter(|j| matches!(j.stage, Stage::Washing { .. }))
        .filter_map(|j| {
            let w = l.walls.get(&j.home)?.clone()?;
            Some((j.clone(), w, l.done(&j.home)))
        })
        .collect()
}

fn near(world: &World, me: DVec3) -> Option<(Job, Wall, f64)> {
    at_it(world)
        .into_iter()
        .filter(|(j, ..)| pos(world, j.worker).is_some_and(|p| flat(p, me) <= NEAR_M))
        .min_by(|a, b| {
            let d = |j: &Job| pos(world, j.worker).map_or(f64::MAX, |p| flat(p, me));
            d(&a.0).total_cmp(&d(&b.0))
        })
}

/// The hero takes up a brush beside the one limewashing near them. False with nobody at it
/// near, or the hero already at it.
pub fn take_up(world: &mut World, h: Entity) -> bool {
    if world.resource::<Limewashing>().helping.is_some() {
        return false;
    }
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((job, wall, done)) = near(world, me) else {
        return false;
    };
    let (at, face) = place(&wall, done);
    crate::flow::place_hero(world, h, at, face.as_vec3());
    crate::flow::face(world, h, face.as_vec3());
    set_param(world, h, 1.0);
    say(world, job.worker, h, WELCOME);
    world.resource_mut::<Limewashing>().helping = Some(Helping {
        home: job.home,
        worker: job.worker,
        at,
        t: 0.0,
    });
    true
}

/// The hero at the wall: the band on twice as fast, the hero kept to the fresh edge; done,
/// thanks; walked off, or the worker gone, stopped (`Update`).
fn work(world: &mut World) {
    let Some(mut s) = world.resource::<Limewashing>().helping.clone() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.resource_mut::<Limewashing>().helping = None;
        return;
    };
    let stop = |world: &mut World| {
        set_param(world, h, 0.0);
        world.resource_mut::<Limewashing>().helping = None;
    };
    if pos(world, h).is_none_or(|me| flat(me, s.at) > OFF_M) {
        stop(world);
        return;
    }
    let job = at_it(world).into_iter().find(|(j, ..)| j.home == s.home);
    let dt = world.resource::<Time>().delta_secs();
    let Some((_, wall, done)) = job else {
        // Packed up (the wall done, or the worker called off): thanked for a fair stint.
        let full = world
            .get_resource::<Limewash>()
            .is_some_and(|l| l.done(&s.home) >= 1.0);
        stop(world);
        if full || s.t >= LEAST_S {
            thank(world, h, &s);
        }
        return;
    };
    s.t += dt;
    if let Some(mut l) = world.get_resource_mut::<Limewash>()
        && let Some(e) = l.washed.get_mut(&s.home)
    {
        e.0 = (e.0 + f64::from(dt) / WASH_S).min(1.0);
    }
    let (at, face) = place(&wall, done);
    if flat(at, s.at) > STEP_ON_M {
        crate::flow::place_hero(world, h, at, face.as_vec3());
        s.at = at;
    }
    world.resource_mut::<Limewashing>().helping = Some(s);
}

fn thank(world: &mut World, h: Entity, s: &Helping) {
    let n = {
        let mut l = world.resource_mut::<Limewashing>();
        l.helped.push((s.home.clone(), s.t));
        l.helped.len()
    };
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.chits += 1;
        b.dirty = true;
    }
    say(world, s.worker, h, THANKS[(n - 1) % THANKS.len()]);
    world.write_message(StoryEvent {
        kind: "lent_a_hand".into(),
        actor: Some(h),
        target: Some(s.worker),
        item: "limewash".into(),
        place: s.home.clone(),
        ..Default::default()
    });
}

/// What the hero may do now; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(String, DVec3)> {
    if world.resource::<Limewashing>().helping.is_some() {
        return None;
    }
    let h = hero(world)?;
    let me = pos(world, h)?;
    let (job, ..) = near(world, me)?;
    let at = pos(world, job.worker)?;
    Some((
        format!("{VERB} {}", first_name(world, job.worker)),
        at + DVec3::Y * 1.1,
    ))
}

/// The use point by the wall being washed (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<WallPoint>>()
        .iter(world)
        .next();
    let e = match (found, &want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("limewash use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                WallPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new(VERB).reach(NEAR_M as f32 + 0.4)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some((_, at)) = &want {
        let t = Transform::from_translation(*at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let on = want.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
        if let Some((verb, _)) = want
            && i.verb != verb
        {
            i.verb = verb;
        }
    }
}

/// The use key on the wall's use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<(), With<WallPoint>>,
) {
    for u in used.read() {
        if points.get(u.target).is_err() {
            continue;
        }
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) == Some(actor) && !take_up(world, actor) {
                tracing::debug!("limewashing: not taken up");
            }
        });
    }
}

/// The walls being washed and the hero's part, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let walls: Vec<String> = at_it(world)
        .iter()
        .map(|(j, _, done)| format!("{} {:.2} by {}", j.home, done, name_of(world, j.worker)))
        .collect();
    let known = world
        .get_resource::<Limewash>()
        .map_or(0, |l| l.walls.values().filter(|w| w.is_some()).count());
    let jobs: Vec<String> = world
        .get_resource::<Limewash>()
        .map(|l| {
            l.jobs
                .iter()
                .map(|j| format!("{} {:?}", j.home, j.stage))
                .collect()
        })
        .unwrap_or_default();
    let l = world.resource::<Limewashing>().clone();
    let offered = offer(world).map(|o| o.0);
    format!(
        "{known} walls known, jobs {jobs:?}, washing {walls:?}; hero at {:?}, helped {:?}; \
         offered {offered:?}",
        l.helping.as_ref().map(|s| (&s.home, s.t)),
        l.helped
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Limewashing>()
        .add_systems(Update, (prompts, use_point, work).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hero works behind the fresh edge, out where the worker stands, facing the wall; at
    /// the start, no farther back than the stretch's beginning.
    #[test]
    fn the_hero_works_behind_the_fresh_edge() {
        let wall = Wall {
            home: "westend.holm".into(),
            door: DVec3::ZERO,
            out: DVec3::Z,
            side: 1.0,
            len: 2.6,
        };
        let (start, face) = place(&wall, 0.0);
        assert_eq!(face, -DVec3::Z);
        let first = Wall::at(
            wall.door,
            wall.out,
            wall.side,
            WASH_FROM_M + 0.15,
            STAND_OUT_M,
        );
        assert!((start - first).length() < 1e-9);
        let (half, _) = place(&wall, 0.5);
        let edge = Wall::at(wall.door, wall.out, wall.side, wall.edge(0.5), STAND_OUT_M);
        assert!(
            ((half - edge).length() - BEHIND_M).abs() < 1e-6,
            "{half:?} {edge:?}"
        );
    }
}
