//! Climbing free: Assassin's Creed's "any wall is a way up", on whatever has no holds marked
//! ([`crate::face`] climbs the marked rock and ice faces).
//!
//! Any surface too steep to walk on, of a body that stands still and is not slick (metal,
//! glass, ice), takes hands and feet anywhere: a house's wall, a gable, a roof too steep to
//! stand on. It is never caught in passing: the climber means it, by jumping at the wall
//! with the stick held into it, or by keeping the stick into the wall when a run up it runs
//! out. On it the stick is the way to go (into the wall up, back down, sideways across), a
//! hand and the opposite foot reaching together ([`STEP`] a reach, [`REACH_SECS`] each, faster
//! with sprint: a storey in about a second and a half).
//!
//! The climber follows the surface as it is found, reach by reach: over an edge where it
//! bends away (a wall's top onto a steep roof), round a corner, and where something stands
//! out overhead (eaves, a jetty, a porch's roof) out from under it and up round its edge
//! ([`Round`]). Where the top can be stood on it climbs onto it; on a ridge it stands up.
//! Jump with the stick up is a leap up the wall, jump otherwise kicks off it (or leaps to
//! what is in reach), crouch lets go.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::LocomotionMode;
use engine_world::physics::Hit;

use crate::face::{FaceClimb, LimbMove};
use crate::impact::ImpactKind;
use crate::locomotion::{Body, Outputs, Probe};
use crate::mover::{Mantle, Mover, flat};
use crate::profile::MovementProfile;
use crate::traverse::{Input, follow};

/// How far the hands' middle moves with one reach up or down, m, and with one sideways.
pub const STEP: f32 = 0.4;
pub const SIDE_STEP: f32 = 0.3;
/// How long a reach takes, s, and how much faster with sprint held.
pub const REACH_SECS: f32 = 0.2;
pub const HURRY: f32 = 1.45;
/// A leap up the wall (jump with the stick up): how far the hands go, m, and how long, s.
pub const LEAP: f32 = 1.3;
pub const LEAP_SECS: f32 = 0.32;
/// The hands hold this far apart, the feet this far, m; the feet this far under the hands.
const HANDS_APART: f32 = 0.48;
const FEET_APART: f32 = 0.4;
const FEET_BELOW: f32 = 1.05;
/// What is climbed: too steep for the climber to stand on ([`Body::stands`]: what is flatter
/// is stood on) and the up part of its normal over [`OVERHANG`] (it hangs over by no more
/// than 30°).
pub const OVERHANG: f32 = -0.5;
/// A fall this long is caught on a wall like a jump at it.
const FALL_SECS: f32 = 0.35;
/// So is a step off an edge with this much air under the feet, m (off a roof at the next
/// house's wall).
const OVER_A_DROP: f32 = 1.6;
/// What leans back more than this (the normal's rise) is scrambled up from a run; what is
/// more upright is run up ([`crate::locomotion`]'s run-up takes walls up to 0.1).
const SCRAMBLE_LEAN: f32 = 0.1;
/// What stands out over the head this far ahead of the body stops a run-up, m (as far as
/// the run-up looks for the wall at the head).
const JETTY_REACH: f32 = 0.6;
/// Clear this far over a top for one to crouch on it.
const CROUCH_ROOM: f32 = 1.0;
/// A hold stands at most this far out of the surface where the climber is, m, and is set
/// at most this far back.
const DEPTH: f32 = 0.3;
const SET_BACK: f32 = 0.45;
/// Holds are looked for from this far out of the surface, m.
const OUT: f32 = 0.6;
/// The hands catch the wall this far above the body's middle, m.
const HANDS_UP: f32 = 0.6;
/// The body's middle is this far off the surface, m, and this much more for each part of
/// the surface's lean (a capsule stays upright: on a roof its foot would be in the tiles).
const OFF: f32 = 0.42;
const OFF_LEAN: f32 = 0.55;
/// A jump at a wall catches it within this of the chest, m, once it rises no faster and
/// falls no faster than this, m/s.
const CATCH_REACH: f32 = 0.6;
/// Faster than this along the ground, m/s, only a wall met square on is caught (a wall met
/// at a slant is run along).
const SQUARE_SPEED: f32 = 4.0;
const CATCH_RISE: f32 = 1.5;
const CATCH_FALL: f32 = 11.0;
/// What stands out overhead is gone round when its edge is at most this far out of the wall,
/// m, and what is held next at most this far above the body's middle.
pub const ROUND_OUT: f32 = 1.5;
pub const ROUND_UP: f32 = 2.4;
/// How fast the body goes round, m/s, and how long it may take, s.
const ROUND_SPEED: f32 = 3.2;
const ROUND_SECS: f32 = 1.6;
/// Stopped on the way round for this long, s, the climber lets go.
const ROUND_HELD_UP: f32 = 0.3;

/// The surface a free climber is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    /// Between the hands.
    pub at: DVec3,
    /// Out of the wall as the climber is on it: the mean of what its hands hold.
    pub normal: Vec3,
    /// What each hand holds: its surface's normal.
    pub normals: [Vec3; 2],
    /// What the hand reaching will hold: its normal and body.
    pub next: Option<(Vec3, Entity)>,
    /// Going round what stands out overhead.
    pub round: Option<Round>,
    /// A held stick keeps its meaning where the surface turns under the climber (round a
    /// corner, over eaves onto a roof that faces another way): the stick's direction when
    /// it turned, and what that meant (across, up). Until the stick is let go or turned
    /// well away.
    pub carry: Option<(Vec3, f32, f32)>,
}

/// Going round what stands out over the climber (eaves, a jetty): out from under it, up
/// past its edge, and onto what is there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round {
    /// Where the body's middle goes: out to the first, then up to the second.
    pub via: [DVec3; 2],
    /// 0 going out, 1 going up.
    pub stage: u8,
    pub secs: f32,
    /// Where the hands hold meanwhile (the edge gone round), and on what is past it.
    pub hands: [DVec3; 2],
    pub grip: [DVec3; 2],
    /// What is there: a surface to climb on (a point of it, its normal, its body), or with
    /// `floor` a top to climb onto (its edge).
    pub to: (DVec3, Vec3, Entity),
    pub floor: bool,
    /// How long the body has been held up on the way, s.
    pub held_up: f32,
}

/// Up the surface with outward normal `n`, and across it (to the right of one facing it).
fn frame(n: Vec3, up: Vec3) -> (Vec3, Vec3) {
    let fu = (up - n * up.dot(n)).normalize_or(up);
    (fu, fu.cross(n).normalize_or(Vec3::X))
}

/// What the stick asks for on `w`: across it (to the right) and up it. Into the wall is up,
/// sideways across, pulled back down; a meaning carried from before a turn holds (and
/// turns with the stick).
fn stick(w: &Wall, wish: Vec3, up: Vec3) -> (f32, f32) {
    let level = flat(w.normal, up).normalize_or_zero();
    let (_, across) = frame(w.normal, up);
    match w.carry {
        Some((came, cx, cy)) => {
            let (a, b) = (wish.dot(came), wish.dot(up.cross(came)));
            (a * cx - b * cy, a * cy + b * cx)
        }
        None => (wish.dot(across), wish.dot(-level)),
    }
}

/// Keeps the stick's meaning (`before`, from [`stick`]) through a turn of the surface.
fn keep(w: &mut Wall, wish: Vec3, before: (f32, f32)) {
    let len = (before.0 * before.0 + before.1 * before.1).sqrt();
    if let (None, Some(dir)) = (w.carry, wish.try_normalize())
        && wish.length() > 0.3
        && len > 0.1
    {
        w.carry = Some((dir, before.0 / len, before.1 / len));
    }
}

/// Whether what `hit` struck is steep enough to climb, not hanging over too far, and takes
/// hands.
pub(crate) fn steep(b: &Body, probe: &Probe, hit: &Hit) -> bool {
    let y = hit.normal.dot(b.up);
    y < b.stands() && y > OVERHANG && probe.climbable(hit)
}

/// What a hand reaching for a spot finds there.
#[derive(Debug, Clone, Copy)]
enum Found {
    /// The surface, to hold: where, its normal, its body.
    Hold(DVec3, Vec3, Entity),
    /// Something that stands out before the spot (or cannot be held: it hangs over, it is
    /// slick).
    Out(Hit),
    /// A top flat enough to stand on.
    Floor,
    /// Nothing: the surface ends, or is set far back.
    Gone,
}

/// What is at `at`, a spot about on the climber's surface (out of which is `n`).
fn look(b: &Body, probe: &Probe, at: DVec3, n: Vec3) -> Found {
    let Some(hit) = probe.ray(at + (n * OUT).as_dvec3(), -n, OUT + SET_BACK) else {
        return Found::Gone;
    };
    let y = hit.normal.dot(b.up);
    let stands_out = hit.distance < OUT - DEPTH;
    if y >= b.stands() && !stands_out {
        if standable(b, probe, hit.point, n) {
            return Found::Floor;
        }
        // A ledge too narrow or too low under what is over it to stand on (a string
        // course, a sill): the wall just over it is what the hand takes.
        let (fu, _) = frame(n, b.up);
        let over = at + (fu * 0.35).as_dvec3();
        return probe
            .ray(over + (n * OUT).as_dvec3(), -n, OUT + SET_BACK)
            .filter(|h| {
                let y = h.normal.dot(b.up);
                h.distance >= OUT - DEPTH
                    && y < b.stands()
                    && y > OVERHANG
                    && probe.climbable(h)
                    && h.normal.dot(n) >= 0.5
            })
            .map_or(Found::Out(hit), |h| {
                Found::Hold(h.point, h.normal, h.entity)
            });
    }
    if stands_out || y <= OVERHANG || !probe.climbable(&hit) || hit.normal.dot(n) < 0.5 {
        Found::Out(hit)
    } else {
        Found::Hold(hit.point, hit.normal, hit.entity)
    }
}

/// Whether the top at `at` (near its edge, over a wall out of which is `n`) can be stood on
/// a step in from there: it goes on that far, flat enough, with a body's height over it.
fn standable(b: &Body, probe: &Probe, at: DVec3, n: Vec3) -> bool {
    let up = b.up;
    let upd = up.as_dvec3();
    let level = flat(n, up).normalize_or_zero();
    let inside = at - (level * 0.3).as_dvec3();
    probe
        .ray(inside + upd * 0.8, -up, 1.2)
        .filter(|h| h.distance > 0.0 && h.normal.dot(up) >= b.stands())
        .is_some_and(|h| probe.ray(h.point + upd * 0.1, up, b.height - 0.1).is_none())
}

/// The surface at `at` to hold (see [`look`]): where exactly, its normal and its body.
fn wall_at(b: &Body, probe: &Probe, at: DVec3, n: Vec3) -> Option<(DVec3, Vec3, Entity)> {
    match look(b, probe, at, n) {
        Found::Hold(at, normal, body) => Some((at, normal, body)),
        _ => None,
    }
}

/// Where the body's middle belongs for the climber's holds on a surface with normal `n`.
fn rest(f: &FaceClimb, n: Vec3, up: Vec3) -> DVec3 {
    let off = OFF - crate::face::OFF_FACE + OFF_LEAN * n.dot(up).abs();
    f.rest_center(n, up) + (n * off).as_dvec3()
}

/// Takes hold of the surface at `at` (normal `n`, body `wall`) where the body is. `None`
/// when it does not go on as high as the hands.
#[allow(clippy::too_many_arguments)]
pub(crate) fn catch(
    m: &mut Mover,
    b: &Body,
    probe: &Probe,
    at: DVec3,
    n: Vec3,
    wall: Entity,
    v: Vec3,
    out: &mut Outputs,
) -> Option<Vec3> {
    let hands = grip(b, probe, at, n)?;
    Some(take(m, b, probe, hands, n, wall, v, out))
}

/// Where the hands would hold the surface at `at` (normal `n`) from where the body is.
fn grip(b: &Body, probe: &Probe, at: DVec3, n: Vec3) -> Option<[DVec3; 2]> {
    let (fu, across) = frame(n, b.up);
    let nd = n.as_dvec3();
    // The body's middle, on the surface.
    let c = b.pos - nd * (b.pos - at).dot(nd);
    let hm = c + (fu * HANDS_UP).as_dvec3();
    let hold = |p: DVec3| wall_at(b, probe, p, n).map(|w| w.0);
    let half = across * (HANDS_APART * 0.5);
    Some([
        hold(hm - half.as_dvec3() - (fu * STEP * 0.5).as_dvec3())?,
        hold(hm + half.as_dvec3() + (fu * STEP * 0.5).as_dvec3())?,
    ])
}

/// Holds the surface with normal `n` (body `wall`) with the hands at `hands`, the feet
/// under them.
#[allow(clippy::too_many_arguments)]
fn take(
    m: &mut Mover,
    b: &Body,
    probe: &Probe,
    hands: [DVec3; 2],
    n: Vec3,
    wall: Entity,
    v: Vec3,
    out: &mut Outputs,
) -> Vec3 {
    let (fu, across) = frame(n, b.up);
    let hm = (hands[0] + hands[1]) * 0.5;
    let fm = hm - (fu * FEET_BELOW).as_dvec3();
    let half = across * (FEET_APART * 0.5);
    let foot = |p: DVec3| wall_at(b, probe, p, n).map_or(p, |w| w.0);
    let feet = [
        foot(fm - half.as_dvec3() + (fu * STEP * 0.5).as_dvec3()),
        foot(fm + half.as_dvec3()),
    ];
    m.leave_elements();
    m.face = Some(FaceClimb {
        element: wall,
        ice: false,
        hands,
        feet,
        moving: None,
        last_hand: 1,
        hand_moves: 0,
        secs: 0.0,
        center: b.pos,
        wall: Some(Wall {
            at: hm,
            normal: n,
            normals: [n; 2],
            next: None,
            round: None,
            carry: None,
        }),
    });
    m.air_jumps_left = 0;
    m.wall_slide = 0.0;
    m.jump_buffer = 0.0;
    m.set_mode(LocomotionMode::Climb);
    out.trigger(b.entity, "face_grab");
    out.impact(b.entity, ImpactKind::Catch, hands[1], n, v.length());
    out.noise(b.entity, b.pos, 3.0);
    Vec3::ZERO
}

/// In the air, head-on at a wall with the stick held into it: takes hold of it.
pub(crate) fn capture(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    out: &mut Outputs,
) -> Option<Vec3> {
    // (A run up the wall that ran out goes straight on to hands and feet.)
    if !p.wall_climb || (m.grab_cooldown > 0.0 && m.wall_slide <= 0.0) {
        return None;
    }
    // Meant: out of a jump, off a run up the wall or a hold lost, well into a fall or off an
    // edge over a drop (not off a bump in a run at a bank).
    let up = b.up;
    if !m.jumped
        && m.wall_slide <= 0.0
        && m.air_secs < FALL_SECS
        && probe.ray(b.feet(), -up, OVER_A_DROP).is_some()
    {
        return None;
    }
    if !(-CATCH_FALL..=CATCH_RISE).contains(&v.dot(up)) {
        return None;
    }
    let (hit, hands) = ahead(m, b, probe, v, wish, &[0.25, 0.0, 0.42], |_| true)?;
    Some(take(m, b, probe, hands, hit.normal, hit.entity, v, out))
}

/// On foot, sprinting at something built that leans back too little to stand on and too
/// much to run up (a steep roof, a buttress), or at a wall with a jetty over the head: onto
/// it with hands and feet, without a jump. (Steep ground is not climbed from a run: playtest
/// #30. An upright wall is run up.)
pub(crate) fn scramble(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    out: &mut Outputs,
) -> Option<Vec3> {
    if !p.wall_climb || m.grab_cooldown > 0.0 {
        return None;
    }
    let up = b.up;
    // An upright wall that is not run up for what stands out of it over the head (a jetty,
    // eaves low over a catwalk's end): hands on it too.
    let jetty = flat(wish, up).try_normalize().is_some_and(|dir| {
        let head = b.pos + (up * (b.height * 0.45)).as_dvec3();
        probe
            .ray(head, dir, b.radius + JETTY_REACH)
            .is_some_and(|h| h.distance > 0.0 && h.normal.dot(up) < -SCRAMBLE_LEAN)
    });
    // (What leans back is met by the shins and the knees first.)
    let heights = [-0.36, -0.2, 0.0, 0.25, 0.42];
    let found = met(m, b, probe, v, wish, &heights, |hit| {
        // (The wall the jetty stands out of, at the chest: not what is back under it.)
        let chest = (hit.point - b.pos).as_vec3().dot(up) > -0.1;
        (hit.normal.dot(up) > SCRAMBLE_LEAN || (jetty && chest)) && probe.built(hit)
    });
    if let Some((hit, hands)) = held(b, probe, &found) {
        return Some(take(m, b, probe, hands, hit.normal, hit.entity, v, out));
    }
    // A step in a roof too steep to walk and too short to climb, a top to stand on over
    // it: up onto that.
    let mt = crate::locomotion::find_ledge(p, b, probe, v, wish)
        .filter(|_| p.mantle && m.mantle_cooldown <= 0.0 && !found.is_empty())?;
    m.mantle = Some(mt);
    m.set_mode(LocomotionMode::Mantle);
    m.mode_secs = 0.0;
    out.trigger(b.entity, "mantle");
    Some(up * p.mantle_speed)
}

/// What is in front of the body at `heights` (of its height, from its middle: the chest, the
/// hips and the head, since a plinth holds the feet off a wall and a porch's roof is met by
/// the head first), there and a shoulder's width to each side (a corner post is met by the
/// chest alone): the nearest that is met head-on, that `fits` and that both hands can hold.
fn ahead(
    m: &Mover,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    heights: &[f32],
    fits: impl Fn(&Hit) -> bool,
) -> Option<(Hit, [DVec3; 2])> {
    held(b, probe, &met(m, b, probe, v, wish, heights, fits))
}

/// The first of `found` that both hands can hold, and where they would.
fn held(b: &Body, probe: &Probe, found: &[Hit]) -> Option<(Hit, [DVec3; 2])> {
    found
        .iter()
        .find_map(|hit| Some((*hit, grip(b, probe, hit.point, hit.normal)?)))
}

/// What [`ahead`] chooses from: all that is met head-on and `fits`, nearest first.
fn met(
    m: &Mover,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    heights: &[f32],
    fits: impl Fn(&Hit) -> bool,
) -> Vec<Hit> {
    let up = b.up;
    let wish = flat(wish, up);
    let Some(dir) = wish.try_normalize().filter(|_| wish.length() > 0.5) else {
        return Vec::new();
    };
    // Head-on: at a run within 45° of it, from a standing jump within 70°.
    let head_on = if flat(v, up).length() > SQUARE_SPEED {
        -0.7
    } else {
        -0.35
    };
    let side = up.cross(dir) * 0.3;
    let mut found: Vec<Hit> = [Vec3::ZERO, side, -side]
        .into_iter()
        .flat_map(|s| heights.iter().map(move |h| s + up * (b.height * h)))
        .filter_map(|off| probe.ray(b.pos + off.as_dvec3(), dir, b.radius + CATCH_REACH))
        .filter(|hit| {
            let level = flat(hit.normal, up).normalize_or_zero();
            hit.distance > 0.0
                && steep(b, probe, hit)
                && level.dot(dir) <= head_on
                && v.dot(level) <= 1.0
                && Some(hit.entity) != m.elem_last
                && fits(hit)
        })
        .collect();
    found.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    found
}

/// One step on the wall.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    input: &Input,
    v: Vec3,
    grounded: bool,
    dt: f32,
    out: &mut Outputs,
) -> Vec3 {
    let up = b.up;
    let upd = up.as_dvec3();
    let Some(mut f) = m.face else {
        return v;
    };
    let Some(mut w) = f.wall else {
        return v;
    };
    f.secs += dt;
    if input.knocked || (input.crouch_pressed && f.secs > 0.2) {
        crate::traverse::let_go(m, Some(f.element), 0.5);
        out.trigger(b.entity, "let_go");
        return flat(w.normal, up).normalize_or_zero() * 1.0;
    }
    if let Some(r) = w.round {
        return go_round(m, p, b, probe, f, w, r, v, dt, out);
    }
    let rate = if input.sprint { HURRY } else { 1.0 };
    let wish = flat(input.wish, up);
    // (Let go of, or turned well away: the stick means what the surface says again.)
    if w.carry
        .is_some_and(|(came, ..)| wish.length() < 0.3 || wish.normalize_or_zero().dot(came) < 0.5)
    {
        w.carry = None;
        f.wall = Some(w);
    }

    // The reach under way; at its end the hand and the foot are on the wall.
    if let Some(mut mv) = f.moving {
        mv.t += dt * rate / mv.secs;
        if mv.t >= 1.0 {
            f.moving = None;
            let n = w.normal;
            match mv.limb {
                4 => {
                    f.hands = mv.to;
                    if let Some((normal, body)) = w.next.take() {
                        // Round a corner: the feet come round under the hands.
                        w.normals = [normal; 2];
                        f.element = body;
                        let (fu2, across2) = frame(normal, up);
                        let fm = (f.hands[0] + f.hands[1]) * 0.5 - (fu2 * FEET_BELOW).as_dvec3();
                        for (j, side) in [(0, -0.5), (1, 0.5)] {
                            let at = fm + (across2 * (FEET_APART * side)).as_dvec3();
                            f.feet[j] = wall_at(b, probe, at, normal).map_or(at, |w| w.0);
                        }
                    } else {
                        for k in 0..2 {
                            if let Some((_, normal, body)) = wall_at(b, probe, f.hands[k], n) {
                                w.normals[k] = normal;
                                f.element = body;
                            }
                        }
                    }
                    out.impact(b.entity, ImpactKind::Catch, mv.to[0], n, 5.0);
                    out.trigger(b.entity, "face_grab");
                }
                2 | 3 => {
                    f.feet[mv.limb as usize - 2] = mv.to[0];
                    out.trigger(b.entity, "foothold");
                }
                l => {
                    let (hand, foot) = pair(l);
                    f.hands[hand] = mv.to[0];
                    f.feet[foot] = mv.to[1];
                    f.last_hand = hand as u8;
                    if let Some((normal, body)) = w.next.take() {
                        w.normals[hand] = normal;
                        f.element = body;
                    }
                    out.impact(b.entity, ImpactKind::Hold, mv.to[0], n, 2.0);
                    out.trigger(b.entity, "hold");
                }
            }
            // Out of the wall is the mean of what the hands hold (it turns and leans).
            let before = stick(&w, wish, up);
            let old = flat(w.normal, up).normalize_or_zero();
            w.at = (f.hands[0] + f.hands[1]) * 0.5;
            w.normal = (w.normals[0] + w.normals[1]).normalize_or(w.normal);
            if flat(w.normal, up).normalize_or_zero().dot(old) < 0.995 {
                keep(&mut w, wish, before);
            }
            f.wall = Some(w);
        } else {
            f.moving = Some(mv);
        }
    }
    let n = w.normal;
    let level = flat(n, up).normalize_or_zero();
    let (fu, across) = frame(n, up);

    // The stick on the wall: into it is up, sideways across, pulled back down.
    let (sx, sy) = stick(&w, wish, up);
    let dir = if (sx * sx + sy * sy).sqrt() > 0.3 {
        (across * sx + fu * sy).normalize_or_zero()
    } else {
        Vec3::ZERO
    };

    // (A press during a reach is not lost: it waits for the reach's end, a kick does not.)
    let jump = input.jump_pressed || m.jump_buffer > 0.0;
    if jump && (f.moving.is_none() || dir.dot(fu) <= 0.6) {
        m.jump_buffer = 0.0;
        if dir.dot(fu) > 0.6 {
            // A leap up the wall: both hands at once, as far as the wall goes on.
            let to = |hand: DVec3| wall_at(b, probe, hand + (fu * LEAP).as_dvec3(), n);
            if let (Some(l), Some(r)) = (to(f.hands[0]), to(f.hands[1])) {
                f.moving = Some(LimbMove {
                    limb: 4,
                    from: f.hands,
                    to: [l.0, r.0],
                    t: 0.0,
                    secs: LEAP_SECS,
                });
                m.face = Some(f);
                out.trigger(b.entity, "dyno");
                out.impact(b.entity, ImpactKind::Kick, f.feet[0], n, 3.0);
                return fu * 4.0;
            }
            // (No wall up there: the reach below finds its top or what stands out.)
        } else {
            // Kick off the wall (or leap to something in reach).
            let push = level * 4.5 + up * p.jump_speed(0.9, b.g) + dir * 1.5;
            out.impact(b.entity, ImpactKind::Kick, f.feet[0], n, 4.0);
            return crate::target::jump_off(
                m,
                p,
                b,
                probe,
                input,
                Some(f.element),
                push,
                push,
                out,
            );
        }
    }

    let hm = (f.hands[0] + f.hands[1]) * 0.5;
    let fm = (f.feet[0] + f.feet[1]) * 0.5;
    if f.moving.is_none() && dir.dot(fu) < -0.5 {
        // Down at the ground (or a roof to stand on): step off.
        let soles = b.feet() + (level * 0.1).as_dvec3();
        if (grounded && f.secs > 0.4)
            || probe
                .ray(soles + upd * 0.3, -up, 0.6)
                .is_some_and(|h| h.normal.dot(up) > b.stands())
        {
            crate::traverse::let_go(m, Some(f.element), 0.6);
            m.set_mode(LocomotionMode::Idle);
            return level * 1.0;
        }
    }

    if f.moving.is_none() && dir != Vec3::ZERO {
        let span = (hm - fm).as_vec3().dot(fu);
        // A foot goes where the hands' middle `new_hm` wants it, on what is really there:
        // the surface, else whatever is between the body and that spot (an edge just come
        // over), else the spot itself (it hangs).
        let step_to = |new_hm: DVec3, side: f32, below: f32| {
            let spot = new_hm - (fu * below).as_dvec3() + (across * (FEET_APART * side)).as_dvec3();
            wall_at(b, probe, spot, n).map_or_else(
                || {
                    let from = new_hm + (n * OUT).as_dvec3();
                    let way = (spot - from).as_vec3();
                    probe
                        .ray(from, way.normalize_or_zero(), way.length() + 0.3)
                        .map_or(spot, |h| h.point)
                },
                |w| w.0,
            )
        };
        if dir.dot(fu).abs() > 0.5 {
            let rising = dir.dot(fu) > 0.0;
            if (rising && span > FEET_BELOW + STEP * 1.6) || (!rising && span < FEET_BELOW - STEP) {
                // After a leap: the feet catch up, one at a time.
                let low = (f.feet[0].dot(upd) < f.feet[1].dot(upd)) == rising;
                let j = if low { 0 } else { 1 };
                let side = if j == 0 { -0.5 } else { 0.5 };
                f.moving = Some(LimbMove {
                    limb: 2 + j as u8,
                    from: [f.feet[j]; 2],
                    to: [step_to(hm, side, FEET_BELOW - 0.1); 2],
                    t: 0.0,
                    secs: REACH_SECS * 0.6,
                });
            } else {
                // The lower hand (going up) reaches past the other, the opposite foot with it.
                let i = if (f.hands[0].dot(upd) < f.hands[1].dot(upd)) == rising {
                    0
                } else {
                    1
                };
                let other = f.hands[1 - i];
                let side = if i == 0 { -1.0 } else { 1.0 };
                let want = other
                    + (across * (side * HANDS_APART + nudge(other, 0.05)) + dir * STEP).as_dvec3();
                let below = FEET_BELOW - if rising { 0.5 } else { -0.5 } * STEP;
                // The hand `i` reaches to `to` on a surface with normal `normal`.
                let mut reach =
                    |f: &mut FaceClimb, to: DVec3, normal: Vec3, body: Entity, slow: f32| {
                        w.next = Some((normal, body));
                        f.wall = Some(w);
                        f.moving = Some(LimbMove {
                            limb: pair_of(i, 1 - i),
                            from: [f.hands[i], f.feet[1 - i]],
                            to: [to, step_to((to + other) * 0.5, -0.5 * side, below)],
                            t: 0.0,
                            secs: REACH_SECS * slow,
                        });
                    };
                // (What is over the hands comes before what is past it: eaves, a soffit.)
                let overhead = rising
                    .then_some(hm + (n * 0.3).as_dvec3())
                    .and_then(|from| probe.ray(from, fu, (want - hm).as_vec3().dot(fu) + 0.35));
                let mut found = overhead.map_or_else(|| look(b, probe, want, n), Found::Out);
                if overhead.is_none() && !matches!(found, Found::Hold(..)) {
                    // (No hold just there, a window's reveal, a gap between timbers: one
                    // beside it.)
                    let near = [-0.25, 0.25, -0.5]
                        .into_iter()
                        .map(|d| look(b, probe, want + (across * (side * d)).as_dvec3(), n))
                        .find(|f| matches!(f, Found::Hold(..)));
                    found = near.unwrap_or(found);
                }
                match found {
                    Found::Hold(to, normal, body) => reach(&mut f, to, normal, body, 1.0),
                    _ if !rising => {}
                    Found::Out(hit) => {
                        // What stands out is itself to climb (a wall over a porch's roof, a
                        // buttress, a rib): the hand goes up onto it. Else round it.
                        let onto = Some(hit)
                            .filter(|h| {
                                h.distance > 0.02 && steep(b, probe, h) && h.normal.dot(level) > 0.5
                            })
                            .and_then(|h| {
                                let (fu2, _) = frame(h.normal, up);
                                wall_at(b, probe, h.point + (fu2 * 0.2).as_dvec3(), h.normal)
                            });
                        // A wall that meets this one from a side (an inner corner going up
                        // at a slant): both hands onto it.
                        let meets = Some(hit)
                            .filter(|h| {
                                overhead.is_none()
                                    && h.normal.dot(across).abs() > 0.5
                                    && steep(b, probe, h)
                            })
                            .and_then(|h| {
                                let s = -h.normal.dot(across).signum();
                                Some((h, swing(b, probe, &f, &h, s)?))
                            });
                        if let Some((to, normal, body)) = onto {
                            reach(&mut f, to, normal, body, 1.2);
                        } else if let Some((h, (to, body))) = meets {
                            w.next = Some((h.normal, body));
                            keep(&mut w, wish, (sx, sy));
                            f.wall = Some(w);
                            f.moving = Some(LimbMove {
                                limb: 4,
                                from: f.hands,
                                to,
                                t: 0.0,
                                secs: REACH_SECS * 1.8,
                            });
                            out.trigger(b.entity, "ledge_corner");
                        } else {
                            if let Some(r) = round_out(b, probe, &w) {
                                keep(&mut w, wish, (sx, sy));
                                start_round(&mut f, &mut w, r);
                                out.trigger(b.entity, "dyno");
                            } else if overhead.is_none()
                                && let Some(top) = summit(b, probe, hm, n)
                            {
                                // (Nothing to hold on up there, nothing over it: its top.)
                                let body = f.element;
                                let v = crate::perch::top_out(m, b, body, top, out);
                                m.elem_last = Some(body);
                                m.elem_cooldown = 0.5;
                                return v;
                            } else if overhead.is_none()
                                && hit.normal.dot(up) >= b.stands()
                                && let Some(r) = over_ledge(b, probe, &w, hit.point)
                            {
                                // A jetty's sloped top under a wall that leans out over it:
                                // no room on it, the wall behind it is set too far back for
                                // the hand. Past it, up that wall.
                                keep(&mut w, wish, (sx, sy));
                                start_round(&mut f, &mut w, r);
                                out.trigger(b.entity, "dyno");
                            }
                        }
                    }
                    Found::Floor | Found::Gone => {
                        // (Onto what the wall carries: not back onto what is behind, the
                        // eaves of the house across a crack between two.)
                        if let Some(v) =
                            crate::locomotion::step_onto(m, p, b, probe, &[-level], out)
                        {
                            // A top to stand on.
                            m.face = None;
                            m.elem_last = Some(f.element);
                            m.elem_cooldown = 0.5;
                            return v;
                        }
                        // What is over the edge, seen from above it.
                        let over = want - (level * 0.3).as_dvec3() + upd * 0.6;
                        let beyond = probe.ray(over, -up, 1.5);
                        match beyond {
                            Some(h) if h.distance <= 0.05 => {
                                // (Something solid there after all: round it if it can be.)
                                if let Some(r) = round_out(b, probe, &w) {
                                    keep(&mut w, wish, (sx, sy));
                                    start_round(&mut f, &mut w, r);
                                    out.trigger(b.entity, "dyno");
                                }
                            }
                            Some(h) if steep(b, probe, &h) && h.normal.dot(level) > 0.2 => {
                                // A steeper roof, a wall set back: on over the edge.
                                if let Some((to, normal, body)) =
                                    wall_at(b, probe, h.point, h.normal)
                                {
                                    reach(&mut f, to, normal, body, 1.3);
                                }
                            }
                            Some(h)
                                if h.normal.dot(up) >= b.stands()
                                    && standable(
                                        b,
                                        probe,
                                        h.point + (level * 0.3).as_dvec3(),
                                        n,
                                    ) =>
                            {
                                // A top to stand on that slopes (a low roof): up over its
                                // edge.
                                let edge = hm + upd * (h.point - hm).dot(upd);
                                m.face = None;
                                m.elem_last = Some(f.element);
                                m.elem_cooldown = 0.5;
                                m.mantle = Some(Mantle {
                                    top: edge,
                                    forward: -level,
                                    rising: true,
                                    exit_speed: p.run_speed * 0.5,
                                    on: probe.pin(h.entity, edge, -level),
                                });
                                m.set_mode(LocomotionMode::Mantle);
                                m.mode_secs = 0.0;
                                out.trigger(b.entity, "mantle");
                                return up * p.mantle_speed;
                            }
                            Some(h)
                                if h.normal.dot(up) >= b.stands()
                                    && let Some(r) = over_ledge(b, probe, &w, h.point) =>
                            {
                                // A ledge with no room to stand under what is over it (a
                                // skirt roof, a string course): past it, up the wall behind.
                                keep(&mut w, wish, (sx, sy));
                                start_round(&mut f, &mut w, r);
                                out.trigger(b.entity, "dyno");
                            }
                            _ => {
                                // A ridge, a wall's bare top: up onto its highest line.
                                // (Or under something after all: round it.)
                                let top = summit(b, probe, hm, n);
                                if top.is_none()
                                    && let Some(r) = round_out(b, probe, &w)
                                {
                                    keep(&mut w, wish, (sx, sy));
                                    start_round(&mut f, &mut w, r);
                                    out.trigger(b.entity, "dyno");
                                } else if let Some(top) = top {
                                    let body = f.element;
                                    let v = crate::perch::top_out(m, b, body, top, out);
                                    m.elem_last = Some(body);
                                    m.elem_cooldown = 0.5;
                                    return v;
                                }
                            }
                        }
                    }
                }
            }
        } else {
            // Sideways: the leading hand and foot reach out, then the others close up.
            let s = dir.dot(across).signum();
            let lead = if s > 0.0 { 1 } else { 0 };
            let gap = (f.hands[1] - f.hands[0]).as_vec3().dot(across);
            let lift = fu * (dir.dot(fu) * SIDE_STEP);
            let level_with = |a: DVec3, to: DVec3| a + (fu * (to - a).as_vec3().dot(fu)).as_dvec3();
            let (i, hand, foot) = if gap < HANDS_APART + 0.15 {
                let reach = (across * (s * SIDE_STEP * 2.0) + lift).as_dvec3();
                (lead, f.hands[lead] + reach, f.feet[lead] + reach)
            } else {
                let trail = 1 - lead;
                (
                    trail,
                    level_with(
                        f.hands[lead] - (across * (s * HANDS_APART)).as_dvec3(),
                        f.hands[trail],
                    ),
                    level_with(
                        f.feet[lead] - (across * (s * FEET_APART)).as_dvec3(),
                        f.feet[trail],
                    ),
                )
            };
            let foot_on = |p: DVec3, n: Vec3| wall_at(b, probe, p, n).map_or(p, |w| w.0);
            if let Some((to, normal, body)) = wall_at(b, probe, hand, n) {
                w.next = Some((normal, body));
                f.wall = Some(w);
                f.moving = Some(LimbMove {
                    limb: pair_of(i, i),
                    from: [f.hands[i], f.feet[i]],
                    to: [to, foot_on(foot, n)],
                    t: 0.0,
                    secs: REACH_SECS,
                });
            } else if i == lead {
                // The wall ends that way or another meets it: round the corner.
                let side = across * s;
                let inner = probe
                    .ray(
                        f.hands[lead] + (n * 0.3).as_dvec3(),
                        side,
                        SIDE_STEP * 2.0 + 0.4,
                    )
                    .filter(|h| h.normal.dot(side) < -0.5);
                let outer = || {
                    probe
                        .ray(hand - (n * 0.35).as_dvec3(), -side, SIDE_STEP * 2.0 + 0.5)
                        .filter(|h| h.distance > 0.0 && h.normal.dot(side) > 0.5)
                };
                if let Some(h) = inner.or_else(outer).filter(|h| steep(b, probe, h))
                    && let Some((to, body)) = swing(b, probe, &f, &h, s)
                {
                    w.next = Some((h.normal, body));
                    keep(&mut w, wish, (sx, sy));
                    f.wall = Some(w);
                    f.moving = Some(LimbMove {
                        limb: 4,
                        from: f.hands,
                        to,
                        t: 0.0,
                        secs: REACH_SECS * 1.8,
                    });
                    out.trigger(b.entity, "ledge_corner");
                }
            }
        }
    }

    m.face = Some(f);
    m.trav_face = Some(-level);
    m.set_mode(LocomotionMode::Climb);
    let want = rest(&f, n, up);
    // The body eased toward where the holds put it (the hips lag the hands: weight).
    let k = 1.0 - (-9.0 * rate * dt).exp();
    let target = f.center + (want - f.center) * k as f64;
    let moving = (target - f.center).as_vec3() / dt.max(1e-4);
    if let Some(face) = &mut m.face {
        face.center = target;
    }
    follow(b.pos, target, moving, 6.0, dt)
}

/// Where both hands go round a corner onto the wall at `h` that the climber meets going to
/// side `s` (1 right, -1 left): far enough along it for the body to hang clear of the
/// corner. With the body of what the leading hand will hold.
fn swing(b: &Body, probe: &Probe, f: &FaceClimb, h: &Hit, s: f32) -> Option<([DVec3; 2], Entity)> {
    let upd = b.up.as_dvec3();
    let (_, across2) = frame(h.normal, b.up);
    let along = across2 * s;
    let lead = if s > 0.0 { 1 } else { 0 };
    let on = |far: f32, like: DVec3| {
        let at = h.point + (along * far).as_dvec3();
        let at = at + upd * (like - at).dot(upd);
        wall_at(b, probe, at, h.normal)
    };
    let near = on(0.15, f.hands[1 - lead])?;
    let far = on(0.15 + HANDS_APART, f.hands[lead])?;
    let mut to = [near.0; 2];
    to[lead] = far.0;
    Some((to, far.2))
}

/// Starts round what stands out: the hands to its edge.
fn start_round(f: &mut FaceClimb, w: &mut Wall, r: Round) {
    w.round = Some(r);
    f.wall = Some(*w);
    f.moving = Some(LimbMove {
        limb: 4,
        from: f.hands,
        to: r.hands,
        t: 0.0,
        secs: 0.3,
    });
}

/// What stands out over the climber on `w`, and the way round it: out from under it to
/// where nothing is overhead, and up to the lowest thing past its edge that can be held (or
/// stood on). `None` when its edge is too far out, or there is nothing past it in reach.
fn round_out(b: &Body, probe: &Probe, w: &Wall) -> Option<Round> {
    let up = b.up;
    let n = w.normal;
    let level = flat(n, up).normalize_or_zero();
    let across = up.cross(level);
    let upd = up.as_dvec3();
    let c = b.pos;
    for k in 1..=(ROUND_OUT / 0.15) as usize {
        let out = k as f32 * 0.15;
        // (Room behind to go out into.)
        if probe.ray(c, level, out + b.radius * 2.0 + 0.15).is_some() {
            return None;
        }
        let o = c + (level * out).as_dvec3();
        if probe.ray(o, up, ROUND_UP).is_some() {
            continue;
        }
        // (Its edge is within a probe's step of `o`: the body clears it from here.)
        let beside = o + (level * (b.radius + 0.12)).as_dvec3();
        let floor = |at: DVec3, body: Entity| Round {
            // (Up to hang from its edge by straight arms before the pull over it.)
            via: [
                beside,
                beside + upd * ((at - c).dot(upd) - (HANDS_UP + 0.25) as f64).max(0.0),
            ],
            stage: 0,
            secs: 0.0,
            hands: [
                at - (across * (HANDS_APART * 0.5)).as_dvec3(),
                at + (across * (HANDS_APART * 0.5)).as_dvec3(),
            ],
            grip: [at; 2],
            to: (at, up, body),
            floor: true,
            held_up: 0.0,
        };
        // Both hands hold a little up the steep thing at `hit`: beside it, then up it.
        let onto = |hit: &Hit| {
            if !steep(b, probe, hit) || hit.normal.dot(level) < 0.2 {
                return None;
            }
            let (fu2, across2) = frame(hit.normal, up);
            let at = hit.point + (fu2 * 0.3).as_dvec3();
            let half = (across2 * (HANDS_APART * 0.5)).as_dvec3();
            let l = wall_at(b, probe, at - half, hit.normal)?;
            let r = wall_at(b, probe, at + half + (fu2 * STEP).as_dvec3(), hit.normal)?;
            // The body comes up beside it, its hands' height where they will hold.
            let rise = (at - c).dot(upd) as f32 + STEP * 0.5 - HANDS_UP;
            Some(Round {
                via: [beside, beside + upd * rise.max(0.0) as f64],
                stage: 0,
                secs: 0.0,
                hands: [l.0, r.0 - (fu2 * STEP).as_dvec3()],
                grip: [l.0, r.0],
                to: (at, hit.normal, hit.entity),
                floor: false,
                held_up: 0.0,
            })
        };
        // Clear overhead from here: the lowest thing past the edge, looking back in.
        let reach = out + OFF + 0.4;
        for j in 1..=(ROUND_UP / 0.15) as usize {
            let from = o + upd * (j as f32 * 0.15) as f64;
            // (What stands out of the wall climbed or is another face, not that wall.)
            let Some(hit) = probe
                .ray(from, -level, reach)
                .filter(|hit| (hit.point - w.at).as_vec3().dot(n) > 0.2 || hit.normal.dot(n) < 0.9)
            else {
                continue;
            };
            if hit.normal.dot(up) >= b.stands() && standable(b, probe, hit.point, n) {
                return Some(floor(hit.point, hit.entity));
            }
            if let Some(r) = onto(&hit) {
                return Some(r);
            }
        }
        // Seen from above: the first thing inside the edge (a roof over thick eaves, a top).
        for j in 1..=6 {
            let over = o - (level * (j as f32 * 0.15)).as_dvec3() + upd * ROUND_UP as f64;
            let Some(top) = probe.ray(over, -up, ROUND_UP).filter(|t| t.distance > 0.0) else {
                continue;
            };
            if top.normal.dot(up) >= b.stands() && standable(b, probe, top.point, n) {
                return Some(floor(top.point, top.entity));
            }
            if let Some(r) = onto(&top) {
                return Some(r);
            }
        }
        // (Nothing past the edge from the first place clear overhead: none further out.)
        return None;
    }
    None
}

/// The top a climber whose hands are about `hands` (on a surface out of which is `n`) is
/// just under: the highest point within a reach over and to the sides of them, with nothing
/// between it and the hands and room to crouch on it.
fn summit(b: &Body, probe: &Probe, hands: DVec3, n: Vec3) -> Option<DVec3> {
    let up = b.up;
    let upd = up.as_dvec3();
    let level = flat(n, up).normalize_or_zero();
    let across = up.cross(level);
    let mut best: Option<DVec3> = None;
    for d in 0..=6 {
        for s in [0.0, -0.3, 0.3] {
            let over = hands - (level * (d as f32 * 0.15 - 0.1)).as_dvec3()
                + (across * s).as_dvec3()
                + upd * 1.2;
            let Some(h) = probe.ray(over, -up, 1.6).filter(|h| h.distance > 0.05) else {
                continue;
            };
            if best.is_none_or(|p| h.point.dot(upd) > p.dot(upd)) {
                best = Some(h.point);
            }
        }
    }
    let top = best?;
    let top = crate::perch::crest(b, probe, top, level, 0.09).unwrap_or(top);
    // (Seen from the hands, and clear over it.)
    let from = hands + (n * 0.3).as_dvec3() + upd * ((top - hands).dot(upd) + 0.25).max(0.25);
    let to = top + upd * 0.25;
    let way = (to - from).as_vec3();
    (probe
        .ray(from, way.normalize_or_zero(), way.length())
        .is_none()
        && probe.ray(to, up, CROUCH_ROOM).is_none())
    .then_some(top)
}

/// Past a ledge at `ledge` over the climber on `w` (a top with no room to stand on it), the
/// wall behind it and the way there: up until the feet clear the ledge, then in to it.
fn over_ledge(b: &Body, probe: &Probe, w: &Wall, ledge: DVec3) -> Option<Round> {
    let up = b.up;
    let upd = up.as_dvec3();
    let level = flat(w.normal, up).normalize_or_zero();
    let across = up.cross(level);
    let from = ledge + (level * 0.4).as_dvec3();
    let behind = [1.0, 1.5, 0.6].into_iter().find_map(|h| {
        probe
            .ray(from + upd * h, -level, 2.0)
            .filter(|hit| hit.distance > 0.0 && steep(b, probe, hit) && hit.normal.dot(level) > 0.5)
    })?;
    // Where the body hangs on it, over what part of the ledge.
    let out2 = flat(behind.normal, up).normalize_or_zero();
    let off = OFF + OFF_LEAN * behind.normal.dot(up).abs() + 0.05;
    let stand = behind.point + (out2 * off).as_dvec3();
    let under = probe
        .ray(stand + upd * 0.5, -up, 2.5)
        .map_or(ledge, |h| h.point);
    let rise = ((under - b.pos).dot(upd) as f32 + b.height * 0.5 + 0.12).max(0.0);
    let c = b.pos + upd * rise as f64;
    let to = stand + upd * (c - stand).dot(upd);
    // (Room to rise and to go in; the hands hold it there.)
    if probe.ray(b.pos, up, rise + b.height * 0.5).is_some()
        || probe
            .ray(
                c,
                (to - c).as_vec3().normalize_or_zero(),
                (to - c).length() as f32,
            )
            .is_some()
    {
        return None;
    }
    let (fu2, across2) = frame(behind.normal, up);
    let nd = behind.normal.as_dvec3();
    let on = to - nd * (to - behind.point).dot(nd) + (fu2 * HANDS_UP).as_dvec3();
    let half = (across2 * (HANDS_APART * 0.5)).as_dvec3();
    let l = wall_at(
        b,
        probe,
        on - half - (fu2 * STEP * 0.5).as_dvec3(),
        behind.normal,
    )?;
    let r = wall_at(
        b,
        probe,
        on + half + (fu2 * STEP * 0.5).as_dvec3(),
        behind.normal,
    )?;
    let edge = ledge + (level * 0.3).as_dvec3();
    Some(Round {
        via: [c, to],
        stage: 0,
        secs: 0.0,
        hands: [
            edge - (across * (HANDS_APART * 0.5)).as_dvec3(),
            edge + (across * (HANDS_APART * 0.5)).as_dvec3(),
        ],
        grip: [l.0, r.0],
        to: (on, behind.normal, behind.entity),
        floor: false,
        held_up: 0.0,
    })
}

/// One step going round what stands out (see [`Round`]).
#[allow(clippy::too_many_arguments)]
fn go_round(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    mut f: FaceClimb,
    mut w: Wall,
    mut r: Round,
    v: Vec3,
    dt: f32,
    out: &mut Outputs,
) -> Vec3 {
    let up = b.up;
    let level = flat(w.normal, up).normalize_or_zero();
    let across = up.cross(level);
    r.secs += dt;
    // The hands go to the edge; the legs hang under the body.
    if let Some(mut mv) = f.moving {
        mv.t += dt / mv.secs;
        if mv.t >= 1.0 {
            f.hands = mv.to;
            f.moving = None;
            out.impact(b.entity, ImpactKind::Catch, mv.to[0], w.normal, 4.0);
            out.trigger(b.entity, "face_grab");
        } else {
            f.moving = Some(mv);
        }
    }
    let under = b.pos - (up * (b.height * 0.5 - 0.12)).as_dvec3() - (level * 0.1).as_dvec3();
    let k = (1.0 - (-10.0 * dt).exp()) as f64;
    for (j, side) in [(0, -0.5), (1, 0.5)] {
        let hang = under + (across * (FEET_APART * side)).as_dvec3();
        f.feet[j] += (hang - f.feet[j]) * k;
    }
    let goal = r.via[r.stage as usize];
    let gap = (goal - b.pos).as_vec3();
    if gap.length() < 0.08 {
        if r.floor && r.stage == 1 {
            // Out from under it: up onto its top.
            let top = r.to.0;
            m.face = None;
            m.elem_last = Some(f.element);
            m.elem_cooldown = 0.5;
            m.mantle = Some(Mantle {
                top,
                forward: -level,
                rising: true,
                exit_speed: p.run_speed * 0.5,
                on: probe.pin(r.to.2, top, -level),
            });
            m.set_mode(LocomotionMode::Mantle);
            m.mode_secs = 0.0;
            out.trigger(b.entity, "mantle");
            return up * p.mantle_speed;
        }
        if r.stage == 0 {
            r.stage = 1;
        } else {
            // Beside what is past the edge: onto it.
            let (_, normal, body) = r.to;
            let v = take(m, b, probe, r.grip, normal, body, v, out);
            if let Some(wall) = m.face.as_mut().and_then(|f| f.wall.as_mut()) {
                wall.carry = w.carry;
            }
            return v;
        }
    }
    // (How far the body got since the last step: something in the way stops it.)
    let moved = (b.pos - f.center).length() as f32;
    r.held_up = if moved < ROUND_SPEED * dt * 0.3 {
        r.held_up + dt
    } else {
        0.0
    };
    if r.stage == 0 && r.held_up > ROUND_HELD_UP * 0.5 {
        // Stopped short on the way out (a stall, the house across an alley): from as far
        // as it got, where the body's inner side is clear of what is overhead, up.
        let rise = (r.via[1] - r.via[0]).dot(up.as_dvec3());
        let inner = b.pos - (level * b.radius).as_dvec3();
        if probe.ray(inner, up, rise as f32 + b.height * 0.5).is_none() {
            r.via[1] = b.pos + up.as_dvec3() * rise;
            r.stage = 1;
            r.held_up = 0.0;
        }
    }
    if r.secs > ROUND_SECS || r.held_up > ROUND_HELD_UP {
        // Held up on the way: let go.
        crate::traverse::let_go(m, Some(f.element), 0.4);
        return level * 0.5;
    }
    w.round = Some(r);
    f.wall = Some(w);
    f.center = b.pos;
    m.face = Some(f);
    m.trav_face = Some(-level);
    m.set_mode(LocomotionMode::Climb);
    let goal = r.via[r.stage as usize];
    let gap = (goal - b.pos).as_vec3();
    gap.clamp_length_max(ROUND_SPEED * dt) / dt.max(1e-4)
}

/// The limb code of hand `hand` and foot `foot` reaching together (0 left, 1 right).
fn pair_of(hand: usize, foot: usize) -> u8 {
    5 + hand as u8 + 2 * foot as u8
}

/// The hand and the foot of a pair's limb code.
pub(crate) fn pair(limb: u8) -> (usize, usize) {
    let k = limb.saturating_sub(5);
    ((k & 1) as usize, ((k >> 1) & 1) as usize)
}

/// A small offset that depends only on where `p` is (holds are not on a grid), ±`size`.
fn nudge(p: DVec3, size: f32) -> f32 {
    let h = ((p.x * 12.9898 + p.y * 78.233 + p.z * 37.719).sin() * 43758.5453).fract();
    (h as f32).clamp(-1.0, 1.0) * size
}
