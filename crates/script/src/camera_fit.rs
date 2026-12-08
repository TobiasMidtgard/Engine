//! Where a camera may stand (scripting-research.md §43): the place a shot wants its camera,
//! fitted to the room its subject is in and to what is solid round it, the way Cinemachine's
//! Confiner keeps a camera inside a volume and Unreal's spring arm pulls a camera in front of
//! whatever comes between it and what it looks at.
//!
//! - **The room.** When the shot's anchor (whoever speaks, the middle of a two-shot, the
//!   player) is in a roofed room of [`Indoors`], the camera is kept in that room: inside one of
//!   its boxes, [`SIDE_M`] from the walls, [`TOP_M`] under the ceiling and [`FLOOR_M`] over the
//!   floor. A shot that wants its camera behind a wall, in the room next door or up on the roof
//!   gets the nearest place inside instead. A room open to the sky (a courtyard, a yard) is
//!   outdoors here.
//! - **The arm.** From the anchor to the camera a ball of [`PROBE_M`] is swept
//!   ([`PhysicsQuery::shapecast`]): the camera stops in front of the first solid thing (a wall,
//!   a beam, the bar, the hill behind) and before the first place along the way that is in
//!   another roofed room than the anchor's, or outdoors when the anchor isn't (out through a
//!   door, into a house whose walls have no colliders).
//! - **Not in anything.** A camera nearer its anchor than [`MIN_ARM_M`] (in someone's face) or
//!   within [`CLEAR_M`] of something solid ([`PhysicsQuery::closest_point`]: half in a beam)
//!   doesn't fit; it is still the nearest place, for when nothing fits.
//!
//! How far the camera was moved, against the arm's length, is the fit's `pulled`: the film's
//! director takes the shot that needed the least moving of those that show their subject.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Quat};
use engine_world::Indoors;
use engine_world::interior::RoomEntry;
use engine_world::physics::{ColliderShape, PhysicsQueries, QueryFilter};

/// The ball swept along the arm: the camera's near plane and a hand's room round it.
pub const PROBE_M: f64 = 0.25;
/// How far in from a room's walls the camera stays.
pub const SIDE_M: f64 = 0.35;
/// How far under a roofed room's ceiling.
pub const TOP_M: f64 = 0.3;
/// How far over its floor.
pub const FLOOR_M: f64 = 0.6;
/// Nearer its anchor than this, a camera is in someone's face.
pub const MIN_ARM_M: f64 = 1.0;
/// Nearer anything solid than this, a camera is in it (its near plane is 5 cm).
pub const CLEAR_M: f64 = 0.15;
/// Steps along the arm at which the room is looked at.
const STEP_M: f64 = 0.25;

/// Where a camera fits.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub from: DVec3,
    /// How far it was moved from where the shot wanted it, against the arm's length: 0 not at
    /// all, 1 all the way in to the anchor.
    pub pulled: f64,
    /// The roofed room it was kept in ("": none, outdoors).
    pub room: String,
    /// It stands clear and far enough from its anchor; else it is only the nearest place.
    pub fits: bool,
    /// Why it doesn't fit ("" when it does): "too near its subject" or "against something
    /// solid".
    pub why: &'static str,
}

/// The place nearest `want` that a camera looking at `anchor` may stand in: in the anchor's
/// room, in front of anything solid between the two, clear of everything (`ignore`: the
/// shot's own people, whose bodies the camera may look past).
pub fn fit(world: &World, anchor: DVec3, want: DVec3, ignore: &[Entity]) -> Fit {
    let indoors = world.get_resource::<Indoors>();
    let room = indoors.and_then(|i| roofed(i, anchor));
    let to = room.map_or(want, |r| keep_in(r, want));
    let name = room.map(|r| r.name.clone()).unwrap_or_default();
    let len = anchor.distance(to);
    let wanted = anchor.distance(want).max(0.1);
    if len < 1e-3 {
        return Fit {
            from: anchor,
            pulled: 1.0,
            room: name,
            fits: false,
            why: "too near its subject",
        };
    }
    let dir = (to - anchor) / len;
    let mut arm = len;
    if let Some(i) = indoors {
        arm = arm.min(same_room_for(i, anchor, dir, len, &name));
    }
    let filter = QueryFilter {
        exclude: ignore.to_vec(),
        ..Default::default()
    };
    let physics = world.get_resource::<PhysicsQueries>();
    if let Some(q) = physics
        && arm > 1e-3
    {
        let ball = ColliderShape::Sphere {
            radius: PROBE_M as f32,
        };
        let stop = match q.0.shapecast(
            &ball,
            anchor,
            Quat::IDENTITY,
            dir.as_vec3(),
            arm as f32,
            &filter,
        ) {
            Some(h) if h.distance > 0.02 => Some(f64::from(h.distance) - 0.02),
            // The ball begins against something (the bar the two lean on): a ray, the ball's
            // width short of what it hits.
            Some(_) => {
                q.0.raycast(anchor, dir.as_vec3(), arm as f32, &filter)
                    .map(|h| f64::from(h.distance) - PROBE_M)
            }
            None => None,
        };
        if let Some(s) = stop {
            arm = arm.min(s.max(0.0));
        }
    }
    let from = anchor + dir * arm;
    let clear = physics.is_none_or(|q| q.0.closest_point(from, CLEAR_M as f32, &filter).is_none());
    let why = if arm < MIN_ARM_M {
        "too near its subject"
    } else if !clear {
        "against something solid"
    } else {
        ""
    };
    Fit {
        from,
        pulled: (want.distance(from) / wanted).min(1.0),
        room: name,
        fits: why.is_empty(),
        why,
    }
}

/// Whether a camera at `from` still fits where [`fit`] put one for `anchor`: in the same room
/// (`room`, "" outdoors) and seeing the anchor past anything solid (a camera easing from one
/// place to another mustn't pass through a wall on the way).
pub fn still_fits(
    world: &World,
    anchor: DVec3,
    from: DVec3,
    room: &str,
    ignore: &[Entity],
) -> bool {
    let here = world
        .get_resource::<Indoors>()
        .and_then(|i| roofed(i, from))
        .map_or("", |r| r.name.as_str());
    here == room && crate::quest_sight::clear(world, from, anchor, ignore)
}

/// The roofed room `p` is in (`None`: outdoors, or a room open to the sky).
fn roofed(i: &Indoors, p: DVec3) -> Option<&RoomEntry> {
    i.room_at(p).filter(|r| r.indoor)
}

/// `p` moved into the nearest of the room's boxes, in from its walls, floor and ceiling (in the
/// room's frame: an upright room, not scaled).
fn keep_in(r: &RoomEntry, p: DVec3) -> DVec3 {
    let l = r.to_local.transform_point3(p);
    let mut best: Option<(f64, DVec3)> = None;
    for b in &r.boxes {
        let c = b.center.as_dvec3();
        let h = b.half_extents.as_dvec3().abs();
        let lo = c - h + DVec3::new(SIDE_M, FLOOR_M, SIDE_M);
        let hi = c + h - DVec3::new(SIDE_M, TOP_M, SIDE_M);
        // A room too small for the margins: its middle, that way.
        let room_for = lo.cmple(hi);
        let q = l.clamp(
            DVec3::select(room_for, lo, c),
            DVec3::select(room_for, hi, c),
        );
        let d = q.distance_squared(l);
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, q));
        }
    }
    best.map_or(p, |(_, q)| r.to_local.inverse().transform_point3(q))
}

/// How far from `anchor` along `dir` (up to `len`) every point is in the roofed room `room`
/// ("": outdoors), less [`SIDE_M`] where it isn't.
fn same_room_for(i: &Indoors, anchor: DVec3, dir: DVec3, len: f64, room: &str) -> f64 {
    let is_in = |d: f64| roofed(i, anchor + dir * d).map_or("", |r| r.name.as_str()) == room;
    let steps = (len / STEP_M).ceil() as usize;
    let mut inside = 0.0;
    for k in 1..=steps {
        let d = (k as f64 * STEP_M).min(len);
        if is_in(d) {
            inside = d;
            continue;
        }
        // Where between the last step in and this one it leaves the room.
        let (mut a, mut b) = (inside, d);
        for _ in 0..6 {
            let m = (a + b) * 0.5;
            if is_in(m) {
                a = m;
            } else {
                b = m;
            }
        }
        return (a - SIDE_M).max(0.0);
    }
    len
}
