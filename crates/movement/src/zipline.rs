//! Zip lines, after Titanfall 2's and Apex Legends': a steel cable strung between two anchors.
//! Jump into one and the free hand catches it; the rider slides along hanging below it, faster
//! downhill, and lets go near the far end to fly on with the speed.
//!
//! * **A line** is an entity with a [`Zipline`] and a `Transform` at its near anchor; `to`
//!   reaches the far anchor in the entity's frame, so a line moves and turns with its transform
//!   (and follows world shifts). The cable sags [`Zipline::sag`] at mid-span and dips a little
//!   more under a rider ([`Cable::dip`]). [`crate::look::zipline`] draws it.
//! * **Catching it.** An airborne character with
//!   [`zipline`](MovementProfile::zipline) whose hand (just above its head, see [`GRIP_ABOVE`])
//!   comes within [`GRAB_RADIUS`] of a cable catches it, away from the anchors and where a
//!   body has room to hang under it. It rides the way it was going along the line (or, barely
//!   moving, the way it faces), down the line unless it brings a run's speed up it, and gets
//!   its air jump back.
//! * **Jumping at it** ([`hop_to`]). A cable over the head (on a crow's nest) is caught with
//!   the jump from where the body stands; one a hop off is hopped to; one that leaves low
//!   over what the body stands on (made fast to the roof at its feet) is leapt out to, the
//!   hands coming down onto it past the eaves, where a body can hang under it.
//! * **Riding.** The speed eases toward [`zip_speed`](MovementProfile::zip_speed), plus what
//!   the slope gives downhill (minus uphill); holding forward rides up to a quarter faster,
//!   holding back as much slower. The rider faces along the line.
//! * **Letting go.** Jump lets go with a jump, crouch drops off, and [`Zipline::end_clear`]
//!   before an anchor the rider lets go with a small hop ([`Zipline::exit_hop`]) and flies
//!   on. A rider held back by something on the way (it falls behind the cable) or standing
//!   on the ground lets go too; feet that only brush a ridge at speed are lifted over it. A
//!   line let go of isn't caught again before the feet touch the ground.
//! * **Arriving.** A line that ends over a small floor (a crow's nest, a platform on a post:
//!   a floor under the end that doesn't go on past it) brakes its rider on the last meters
//!   and sets it down on that floor with a hop off the line; over open ground, or a roof to
//!   run on along, the rider keeps its speed. A line that runs into something (the roof it
//!   is made fast to, the wall under that roof's eaves, a house in its way) brakes for that:
//!   onto a roof the legs meet the rider rides on down, a roof's edge at the shins is hopped
//!   onto, a higher one pulled up onto, and a bare wall taken hold of.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;

use crate::locomotion::{Body, Outputs, Probe};
use crate::mover::{Mover, Zip, ZipLanding, flat};
use crate::profile::MovementProfile;

/// How close the hand must come to a cable to catch it, m.
pub const GRAB_RADIUS: f32 = 0.6;
/// The hand rides this far above the body's center, as a fraction of the capsule's height
/// (a 1.8 m pilot hangs with its feet 1.95 m below the cable).
pub const GRIP_ABOVE: f32 = 0.58;
/// No catching a line within this of either anchor, m.
const ANCHOR_CLEAR: f32 = 0.8;
/// How fast the rider's speed eases toward the line's speed, 1/s.
const SPEED_PULL: f32 = 1.0;
/// Slowest and fastest ride, m/s.
const MIN_SPEED: f32 = 2.0;
const MAX_SPEED: f32 = 30.0;
/// A rider starts at least this fast, m/s.
const ENTRY_SPEED: f32 = 4.0;
/// Fastest pull of the body under the cable after a catch, m/s.
const SNAP_SPEED: f32 = 6.0;
/// Held this far off where it should hang (something is in the way): let go, m.
const TORN_OFF: f32 = 1.2;
/// After letting go, no catching a line for this long, s.
const REGRAB_SECS: f32 = 0.4;
/// Deepest dip of the cable under a rider at mid-span, m (short lines dip less).
const LOAD_DIP: f32 = 0.35;
/// A jump from a standstill reaches a cable this far off (level), m, and a run this much
/// more at most (a sprint's jump meets the line as far on as it would have flown).
const HOP_REACH: f32 = 2.6;
const HOP_RUN: f32 = 3.5;
/// Half-angle of the cone round the stick a cable to hop to is looked for in, rad.
const HOP_CONE: f32 = 0.9;
/// A cable this far under the raised hands is still hopped to, m.
const HOP_UNDER: f32 = 0.3;
/// A jump from the ground catches a cable this close to the raised hands at once, m, and
/// has this long more to get the feet off the floor, s.
const JUMP_GRAB: f32 = 1.0;
/// A cable is jumped at beside a line to walk when it lies along the stick within this
/// (of the cosine) as well as the line does.
const ALIGN_SLACK: f32 = 0.0005;
/// A cable a leap away is jumped at beside a line to walk in reach of the hands only when it
/// lies along the stick this much better (of the cosine).
const LEAP_ALIGN: f32 = 0.02;
const JUMP_GRAB_SECS: f32 = 0.25;
/// A line is caught out of the air by a body this long off the ground, s.
const AIR_BEFORE_CATCH: f32 = 0.05;
/// Of cables in reach of a jump, one that lies along the stick is taken over one this much
/// nearer the hand that lies square to it, m.
const ALIGN_WEIGHT: f32 = 2.0;
/// A cable caught from where the body stands has room to hang under it within this far on
/// (the edge of a crow's nest's floor), m: over a roof that goes on under it, it is leapt to.
const JUMP_GRAB_DRAG: f32 = 1.6;
/// A cable that leaves low over what the body stands on (made fast to the roof at its
/// feet) is leapt out to and caught where a body can hang under it: this far off (level)
/// and this far under the raised hands at most, m.
const LEAP_REACH: f32 = 7.5;
const LEAP_DROP: f32 = 4.5;
/// A line is ridden down: one that rises this much per meter the other way is not taken
/// that way.
const UPHILL: f32 = 0.02;
/// ... unless the body moves that way along it at this much, m/s.
const UPHILL_PACE: f32 = 6.5;
/// Feet that brush what the line passes low over (a ridge, a nest's rail) let go only after
/// this long, s, or slower than this, m/s: a rider at speed lifts them over it.
const DRAG_SECS: f32 = 0.2;
const DRAG_SPEED: f32 = 6.0;
/// A floor under a line's end is looked for this far before its anchor, m (and a little
/// farther back and at the anchor, where a post or a rail is in the way).
const ARRIVE_BACK: [f32; 3] = [0.5, 0.9, 0.0];
/// It is a floor to be set down on when it is at most this far under the hanging feet, or
/// this far over them, m.
const ARRIVE_DROP: f32 = 1.2;
const ARRIVE_RISE: f32 = 0.9;
/// With a floor at about its height this far past the anchor too, the landing is open:
/// the rider flies on and runs, m.
const ARRIVE_ROOM: f32 = 3.0;
/// Over a small landing the ride brakes at this much, m/s², down to this speed, m/s, and
/// lets go this far (level) before the spot it is set down on, m.
const ARRIVE_BRAKE: f32 = 14.0;
const ARRIVE_SPEED: f32 = 3.5;
const ARRIVE_HOP: f32 = 1.5;

/// A zip line from this entity's translation (the near anchor) to `to` (the far anchor).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct Zipline {
    /// The far anchor, from the near one, in the entity's frame (its rotation applies, its
    /// scale doesn't), m.
    pub to: Vec3,
    /// How far the cable sags below the straight line at mid-span, m.
    pub sag: f32,
    /// Riders let go this far before either anchor, m (room for the hardware and to land).
    pub end_clear: f32,
    /// Letting go at an end lifts the rider at this speed, m/s (over a ledge at the end, say).
    pub exit_hop: f32,
}

impl Default for Zipline {
    fn default() -> Self {
        Self {
            to: Vec3::new(20.0, -5.0, 0.0),
            sag: 0.4,
            end_clear: 1.5,
            exit_hop: 2.0,
        }
    }
}

/// A line's cable in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cable {
    /// Near and far anchors.
    pub a: DVec3,
    pub b: DVec3,
    /// Up (opposite gravity) the cable sags against.
    pub up: Vec3,
    pub sag: f32,
    pub end_clear: f32,
    pub exit_hop: f32,
}

impl Cable {
    pub fn new(t: &Transform, line: &Zipline, up: Vec3) -> Self {
        Self {
            a: t.translation,
            b: t.translation + (t.rotation * line.to).as_dvec3(),
            up,
            sag: line.sag.max(0.0),
            end_clear: line.end_clear.max(0.0),
            exit_hop: line.exit_hop,
        }
    }

    /// Anchor to anchor, m.
    pub fn span(&self) -> f32 {
        (self.b - self.a).length() as f32
    }

    /// The unloaded cable at `s` (0 = near anchor, 1 = far).
    pub fn at(&self, s: f32) -> DVec3 {
        let s = s.clamp(0.0, 1.0);
        self.a + (self.b - self.a) * s as f64
            - (self.up * (4.0 * self.sag * s * (1.0 - s))).as_dvec3()
    }

    /// d[`at`](Self::at)/ds: along the cable toward the far anchor, its length the meters per
    /// unit of `s`.
    pub fn tangent(&self, s: f32) -> Vec3 {
        (self.b - self.a).as_vec3() - self.up * (4.0 * self.sag * (1.0 - 2.0 * s))
    }

    /// How far a rider's weight at `s` pulls the cable down there, m.
    pub fn dip(&self, s: f32) -> f32 {
        let s = s.clamp(0.0, 1.0);
        LOAD_DIP.min(0.012 * self.span()) * 4.0 * s * (1.0 - s)
    }

    /// Where a rider's hand is at `s`: on the cable, pulled down by the rider.
    pub fn grip(&self, s: f32) -> DVec3 {
        self.at(s) - (self.up * self.dip(s)).as_dvec3()
    }

    /// The point of the unloaded cable closest to `p`: its `s` and the distance, m.
    pub fn closest(&self, p: DVec3) -> (f32, f32) {
        let n = ((self.span() / 0.5).ceil() as usize).clamp(8, 256);
        let mut best = (0.0, f64::MAX);
        let mut prev = self.at(0.0);
        for i in 1..=n {
            let (s0, s1) = ((i - 1) as f32 / n as f32, i as f32 / n as f32);
            let next = self.at(s1);
            let seg = next - prev;
            let len2 = seg.length_squared().max(1e-12);
            let k = ((p - prev).dot(seg) / len2).clamp(0.0, 1.0);
            let d = (prev + seg * k - p).length_squared();
            if d < best.1 {
                best = (s0 + (s1 - s0) * k as f32, d);
            }
            prev = next;
        }
        (best.0, best.1.sqrt() as f32)
    }
}

/// The hand that catches and holds a line: centered over the body (`pos`), `height` the
/// capsule's.
pub fn hand(pos: DVec3, up: Vec3, height: f32) -> DVec3 {
    pos + (up * (height * GRIP_ABOVE)).as_dvec3()
}

/// Where the body's center hangs from a hand at `grip`.
pub fn hanging(grip: DVec3, up: Vec3, height: f32) -> DVec3 {
    grip - (up * (height * GRIP_ABOVE)).as_dvec3()
}

/// Rides the line held, or catches one in reach. Returns the velocity to move with when the
/// character rode (or just let go of) a line this step; `None` leaves the step to the rest of
/// the locomotion.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    jump_pressed: bool,
    crouch_pressed: bool,
    grounded: bool,
    dt: f32,
    out: &mut Outputs,
) -> Option<Vec3> {
    m.zip_cooldown = (m.zip_cooldown - dt).max(0.0);
    if grounded {
        m.zip_last = None;
    }
    if m.zip.is_none() {
        if !p.zipline || grounded || m.zip_cooldown > 0.0 || m.grapple.is_some_and(|g| g.attached) {
            return None;
        }
        // (Out of the air: not in the moment a body put down on a floor takes to stand on
        // it, under a line at the height of its hands.)
        if m.air_secs < AIR_BEFORE_CATCH {
            return None;
        }
        catch(m, p, b, probe, v, out)?;
    }
    Some(ride(
        m,
        p,
        b,
        probe,
        v,
        wish,
        jump_pressed,
        crouch_pressed,
        grounded,
        dt,
        out,
    ))
}

/// Catches the nearest line in reach of the hand. Returns `None` when there is none.
fn catch(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    out: &mut Outputs,
) -> Option<()> {
    grab(m, p, b, probe, v, GRAB_RADIUS, None, 0.0, out)
}

/// How well the best line to walk in reach of the hands lies along `dir` (0 with none): a
/// jump along a tightrope that leaves a crow's nest beside a zip line is meant for the rope.
fn rival(b: &Body, probe: &Probe, dir: Vec3) -> f32 {
    let at = hand(b.pos, b.up, b.height);
    probe
        .elements_near(at, JUMP_GRAB + 2.0)
        .filter(|e| e.kind.is_walkable_line())
        .filter(|e| {
            let (on, _) = crate::traverse::nearest_on_segment(e.a, e.b, at);
            ((on - at).length() as f32) < JUMP_GRAB + 1.0
        })
        .map(|e| {
            flat((e.b - e.a).as_vec3(), b.up)
                .normalize_or_zero()
                .dot(dir)
                .abs()
        })
        .fold(0.0, f32::max)
}

/// Catches the nearest line within `radius` of the hand, to ride it the way `toward` points
/// (else the way the body moves or faces); with `toward`, only a line that lies along it as
/// well as `rival` does. Returns `None` when there is none.
#[allow(clippy::too_many_arguments)]
fn grab(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    radius: f32,
    toward: Option<Vec3>,
    rival: f32,
    out: &mut Outputs,
) -> Option<()> {
    let (line, cable, s, dir) = in_reach(m, b, probe, v, radius, toward, rival)?;
    let along = cable.tangent(s).normalize_or_zero();
    m.zip = Some(Zip {
        line: Some(line),
        s,
        dir,
        speed: (v.dot(along) * dir).max(ENTRY_SPEED),
        heading: along * dir,
        secs: 0.0,
        landing: ZipLanding::Unknown,
        dragged: 0.0,
    });
    m.air_jumps_left = p.air_jumps;
    m.set_mode(engine_world::LocomotionMode::Air);
    out.trigger(b.entity, "zip_grab");
    out.noise(b.entity, hand(b.pos, b.up, b.height), 4.0);
    Some(())
}

/// The line [`grab`] catches, where along it (0..1) and the way it is ridden from there.
fn in_reach(
    m: &Mover,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    radius: f32,
    toward: Option<Vec3>,
    rival: f32,
) -> Option<(Entity, Cable, f32, f32)> {
    let at = hand(b.pos, b.up, b.height);
    let way = |along: Vec3| match toward {
        Some(dir) if dir.dot(along.normalize_or_zero()).abs() > 0.2 => dir.dot(along).signum(),
        _ => ride_dir(m, v, along),
    };
    let mut best: Option<(Entity, Cable, f32, f32)> = None;
    for (line, cable) in probe.cables(b.up) {
        if m.zip_last == Some(line) {
            continue;
        }
        let span = cable.span();
        if span < 2.0 * ANCHOR_CLEAR {
            continue;
        }
        let (mut s, mut d) = cable.closest(at);
        if toward.is_some() {
            // A jump at it by an anchor takes hold a hand's reach along from the anchor.
            let ends = (ANCHOR_CLEAR + 0.05) / span;
            s = s.clamp(ends, 1.0 - ends);
            d = (cable.at(s) - at).length() as f32;
        }
        let from_a = s * span;
        let from_b = (1.0 - s) * span;
        let clear = ANCHOR_CLEAR.max(cable.end_clear);
        // Away from the anchors (and from where a rider would let go at once).
        if d > radius || from_a < ANCHOR_CLEAR || from_b < ANCHOR_CLEAR {
            continue;
        }
        let dir = downhill(&cable, s, way(cable.tangent(s)), v);
        let left = if dir > 0.0 { from_b } else { from_a };
        if left < clear + 0.5 {
            continue;
        }
        // Room to hang under it: where it is caught out of the air, or soon after where it
        // is caught off a floor (a crow's nest's edge).
        let room = |s: f32| probe.hang_room(hanging(cable.grip(s), b.up, b.height), b.up, b.height);
        let on = if toward.is_some() {
            let step = 0.4 / span * dir;
            (0..=(JUMP_GRAB_DRAG / 0.4) as usize).any(|i| room(s + step * i as f32))
        } else {
            room(s)
        };
        if !on {
            continue;
        }
        if let Some(toward) = toward
            && flat(cable.tangent(s), b.up)
                .normalize_or_zero()
                .dot(toward)
                .abs()
                + ALIGN_SLACK
                < rival
        {
            continue;
        }
        // The nearest; of lines jumped at from one place (two from a mast's top), the one
        // that lies along the stick.
        let d = d + toward.map_or(0.0, |t| {
            let along = flat(cable.tangent(s) * dir, b.up).normalize_or_zero();
            (1.0 - along.dot(t)) * ALIGN_WEIGHT
        });
        if best.is_none_or(|(_, _, _, bd)| d < bd) {
            best = Some((line, cable, s, d));
        }
    }
    let (line, cable, s, _) = best?;
    let dir = downhill(&cable, s, way(cable.tangent(s).normalize_or_zero()), v);
    Some((line, cable, s, dir))
}

/// A jump meant for a zip line: with a cable in a hop's reach the way `dir` points (over the
/// head on a crow's nest, out past a roof's edge), the launch that brings the hands onto it,
/// instead of a leap at something else that way or a jump that passes under it. `None`
/// with no cable in reach.
pub(crate) fn hop_to(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    dir: Vec3,
    out: &mut Outputs,
) -> Option<Vec3> {
    if !p.zipline || m.zip_cooldown > 0.0 {
        return None;
    }
    let up = b.up;
    // A cable in arm's reach of the raised hands (over the head on a crow's nest): caught
    // with the jump, from where the body stands.
    let rival = rival(b, probe, dir);
    if grab(m, p, b, probe, v, JUMP_GRAB, Some(dir), rival, out).is_some() {
        m.jump_buffer = 0.0;
        m.coyote = 0.0;
        m.jumping = false;
        let z = m.zip.as_mut()?;
        // (A moment more than a catch in the air has to get the feet off the floor.)
        z.secs = -JUMP_GRAB_SECS;
        return Some(z.heading * z.speed * 0.5 + up * 1.5);
    }
    let (v0, _) = hop_arc(m, p, b, probe, v, dir, rival)?;
    m.jump_buffer = 0.0;
    m.coyote = 0.0;
    m.jumping = false;
    m.air_cap = flat(v0, up).length();
    m.set_mode(engine_world::LocomotionMode::Air);
    out.trigger(b.entity, "jump");
    Some(v0)
}

/// The way a line is ridden that a jump here the way `dir` points goes up into (see
/// [`hop_to`]), if there is one: a free run takes a line that goes its way.
pub(crate) fn hop_way(
    m: &Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    dir: Vec3,
) -> Option<Vec3> {
    if !p.zipline || m.zip_cooldown > 0.0 {
        return None;
    }
    let rival = rival(b, probe, dir);
    in_reach(m, b, probe, v, JUMP_GRAB, Some(dir), rival)
        .map(|(_, cable, s, way)| cable.tangent(s).normalize_or_zero() * way)
        .or_else(|| hop_arc(m, p, b, probe, v, dir, rival).map(|(_, way)| way))
}

/// The launch of a hop at a line in reach the way `dir` points, and the way the line is
/// ridden from where it is caught.
fn hop_arc(
    m: &Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    dir: Vec3,
    rival: f32,
) -> Option<(Vec3, Vec3)> {
    let up = b.up;
    let at = hand(b.pos, up, b.height);
    let speed = flat(v, up).length();
    let reach = HOP_REACH + (speed * 0.4).min(HOP_RUN);
    let (g_up, g_down) = (b.g * p.rise_gravity, b.g * p.fall_gravity);
    let fastest = speed.max(p.run_speed) * 1.15;
    let highest = p.held_jump_speed(p.jump_height * 1.35, b.g);
    let mut best: Option<(f32, Vec3, Vec3)> = None;
    for (line, cable) in probe.cables(up) {
        let span = cable.span();
        if m.zip_last == Some(line) || span < 2.0 * ANCHOR_CLEAR + 1.0 {
            continue;
        }
        let clear = ANCHOR_CLEAR.max(cable.end_clear) + 0.6;
        let n = ((span / 0.4).ceil() as usize).clamp(8, 400);
        for i in 0..=n {
            let s = i as f32 / n as f32;
            let on = cable.at(s);
            let rel = (on - at).as_vec3();
            let dy = rel.dot(up);
            let dh = rel - up * dy;
            let dist = dh.length();
            // In a hop's reach: from just under the raised hands (they come down onto it)
            // to a jump over them.
            if dist > reach || dy < -HOP_UNDER || dy > p.jump_height + 0.3 {
                continue;
            }
            let toward = dh.try_normalize().unwrap_or(dir);
            if dist > 0.4 && toward.dot(dir) < HOP_CONE.cos() {
                continue;
            }
            // Room to ride on from there, the way the jump goes along it.
            let along = cable.tangent(s).normalize_or_zero();
            let (from_a, from_b) = (s * span, (1.0 - s) * span);
            let way = if dir.dot(along).abs() > 0.2 {
                dir.dot(along).signum()
            } else {
                ride_dir(m, v, along)
            };
            // (No hop at a line to go up it from a stand.)
            if downhill(&cable, s, way, v) != way {
                continue;
            }
            let (behind, ahead) = if way > 0.0 {
                (from_a, from_b)
            } else {
                (from_b, from_a)
            };
            if behind < ANCHOR_CLEAR + 0.3
                || ahead < clear
                || flat(along, up).normalize_or_zero().dot(dir).abs() + ALIGN_SLACK < rival
            {
                continue;
            }
            let to = b.pos + rel.as_dvec3();
            if !probe.hang_room(to, up, b.height) {
                continue;
            }
            let arc = crate::target::solve(b.pos, to, up, g_up, g_down, 0.12);
            let pace = flat(arc.v0, up).length();
            if pace > fastest || arc.v0.dot(up) > highest {
                continue;
            }
            // The nearest, the way the stick points, at the pace the body has: a run's jump
            // keeps its speed onto the line.
            let cost = dist + dy.abs() * 0.5 - toward.dot(dir) + (pace - speed).abs();
            if best.is_none_or(|(c, _, _)| cost < c) {
                best = Some((cost, arc.v0, along * way));
            }
        }
    }
    // A line that leaves low over what the body stands on (made fast to the roof at its
    // feet, its first meters on or in the roof): a leap out along it, the hands coming
    // down onto it where a body can hang under it and ride on.
    if best.is_none() {
        for (line, cable) in probe.cables(up) {
            let span = cable.span();
            if m.zip_last == Some(line) || span < 2.0 * ANCHOR_CLEAR + 1.0 {
                continue;
            }
            let clear = ANCHOR_CLEAR.max(cable.end_clear) + 0.6;
            let n = ((span / 0.4).ceil() as usize).clamp(8, 400);
            for i in 0..=n {
                let s = i as f32 / n as f32;
                let on = cable.grip(s);
                let rel = (on - at).as_vec3();
                let dy = rel.dot(up);
                let dh = rel - up * dy;
                let dist = dh.length();
                if !(0.8..=LEAP_REACH).contains(&dist) || dy > -HOP_UNDER || dy < -LEAP_DROP {
                    continue;
                }
                let toward = dh / dist;
                let along = cable.tangent(s).normalize_or_zero();
                let way = downhill(&cable, s, dir.dot(along).signum(), v);
                // Out along the line, the way it is ridden (and not beside a line to walk
                // that lies along the stick as well: that one is at the hands, this one a
                // leap away).
                if toward.dot(dir) < HOP_CONE.cos()
                    || flat(along * way, up).normalize_or_zero().dot(toward) < 0.7
                    || flat(along, up).normalize_or_zero().dot(dir).abs() < rival + LEAP_ALIGN
                {
                    continue;
                }
                let (from_a, from_b) = (s * span, (1.0 - s) * span);
                let (behind, ahead) = if way > 0.0 {
                    (from_a, from_b)
                } else {
                    (from_b, from_a)
                };
                if behind < ANCHOR_CLEAR + 0.3 || ahead < clear + 1.0 {
                    continue;
                }
                // Room to hang there, and a meter on.
                let to = b.pos + rel.as_dvec3();
                let on_1 = hanging(cable.grip(s + way / span), up, b.height);
                if !probe.hang_room(to, up, b.height) || !probe.hang_room(on_1, up, b.height) {
                    continue;
                }
                let extra = crate::target::extra_for(dist, dy);
                let arc = [0.0, 0.3, 0.6, 1.0].into_iter().find_map(|raise| {
                    let arc = crate::target::solve(b.pos, to, up, g_up, g_down, extra + raise);
                    let ok = flat(arc.v0, up).length() <= fastest
                        && arc.v0.dot(up) <= highest
                        && crate::target::clears(probe, b.pos, arc, up, g_up, g_down);
                    ok.then_some(arc)
                });
                let Some(arc) = arc else {
                    continue;
                };
                // The nearest place it can be caught.
                if best.is_none_or(|(c, _, _)| dist < c) {
                    best = Some((dist, arc.v0, along * way));
                }
            }
        }
    }
    best.map(|(_, v0, way)| (v0, way))
}

/// The way a ride goes at `s` of `cable` when `dir` is asked for by a body moving at `v`:
/// that way, unless the line rises that way and the body brings no speed up it (a line is
/// ridden down; a run's jump into one carries up it).
fn downhill(cable: &Cable, s: f32, dir: f32, v: Vec3) -> f32 {
    // (To the anchor it would go to: the sag alone makes no way up of the last meters.)
    let to = if dir > 0.0 { cable.b } else { cable.a } - cable.at(s);
    let rise = to.as_vec3().dot(cable.up) / (to.length() as f32).max(0.5);
    let pace = v.dot(cable.tangent(s).normalize_or_zero()) * dir;
    if rise > UPHILL && pace < UPHILL_PACE {
        -dir
    } else {
        dir
    }
}

/// Which way a catch rides along `along`: the way the character moves, or barely moving, the
/// way it faces (+1 toward the far anchor).
fn ride_dir(m: &Mover, v: Vec3, along: Vec3) -> f32 {
    let along = along.normalize_or_zero();
    if v.dot(along).abs() > 1.0 {
        v.dot(along).signum()
    } else if m.facing.dot(along).abs() > 0.1 {
        m.facing.dot(along).signum()
    } else {
        1.0
    }
}

/// One step on the line held: let go, or slide along it. Returns the velocity.
#[allow(clippy::too_many_arguments)]
fn ride(
    m: &mut Mover,
    p: &MovementProfile,
    b: &Body,
    probe: &Probe,
    v: Vec3,
    wish: Vec3,
    jump_pressed: bool,
    crouch_pressed: bool,
    grounded: bool,
    dt: f32,
    out: &mut Outputs,
) -> Vec3 {
    let up = b.up;
    let Some(mut z) = m.zip else {
        return v;
    };
    let Some(cable) = z.line.and_then(|l| probe.cable(l, up)) else {
        // The line is gone: fall.
        let_go(m, b, out, "zip_release");
        return v;
    };
    let span = cable.span().max(1e-3);
    let tangent = cable.tangent(z.s);
    let per_s = tangent.length().max(1e-3);
    let heading = tangent / per_s * z.dir;
    let moving = heading * z.speed;

    if jump_pressed {
        let_go(m, b, out, "jump");
        // A jump off the line, like one off the ground: the speed along it stays.
        let launch = p.jump_speed(p.jump_height, b.g);
        return flat(moving, up) + up * launch.max(moving.dot(up));
    }
    if crouch_pressed {
        let_go(m, b, out, "zip_release");
        return moving;
    }
    // Held back by something, or the feet on the ground: the hand slips off. (Feet that
    // only brush what the line passes low over are lifted over it.)
    let hang = hanging(cable.grip(z.s), up, b.height);
    z.dragged = if grounded { z.dragged + dt } else { 0.0 };
    let stands = grounded && (z.speed < DRAG_SPEED || z.dragged > DRAG_SECS);
    if z.secs > 0.25 && ((b.pos - hang).length() as f32 > TORN_OFF || stands) {
        let_go(m, b, out, "zip_release");
        return v;
    }

    // Faster downhill, slower uphill; the stick asks for a little more or less.
    let downhill = -b.g * heading.dot(up);
    let ask = flat(heading, up)
        .try_normalize()
        .map_or(0.0, |h| wish.dot(h).clamp(-1.0, 1.0));
    let target = p.zip_speed * (1.0 + 0.25 * ask);
    z.speed =
        (z.speed + (downhill + (target - z.speed) * SPEED_PULL) * dt).clamp(MIN_SPEED, MAX_SPEED);
    z.s = (z.s + z.dir * z.speed * dt / per_s).clamp(0.0, 1.0);
    z.secs += dt;
    z.heading = heading;

    // A small floor under the far end (a crow's nest): the ride brakes for it, and a hop
    // off the line sets the rider down on it.
    if z.landing == ZipLanding::Unknown {
        z.landing = landing(&cable, z.dir, probe, b);
    }
    if let ZipLanding::Small(spot) = z.landing {
        let feet = b.pos - (up * (b.height * 0.5)).as_dvec3();
        let off = flat((spot - feet).as_vec3(), up).length();
        let brake =
            (ARRIVE_SPEED * ARRIVE_SPEED + 2.0 * ARRIVE_BRAKE * (off - ARRIVE_HOP).max(0.0)).sqrt();
        z.speed = z.speed.min(brake);
        if off <= ARRIVE_HOP {
            let_go(m, b, out, "zip_release");
            let (g_up, g_down) = (b.g * p.rise_gravity, b.g * p.fall_gravity);
            let arc = crate::target::solve(feet, spot, up, g_up, g_down, 0.25);
            m.jumping = false;
            m.air_cap = flat(arc.v0, up).length();
            return arc.v0;
        }
    }
    // The cable runs into something (the roof it is made fast to, the wall under that
    // roof's eaves, a chimney, a house it was strung through): the ride brakes for that
    // too, and there the rider pulls up onto what is over it, takes hold of it, or is set
    // down on it.
    let left = if z.dir > 0.0 { 1.0 - z.s } else { z.s } * span;
    if !matches!(z.landing, ZipLanding::Small(_)) && z.secs > 0.25 {
        let stop = b.radius + 0.3;
        let slowing =
            (z.speed * z.speed - ARRIVE_SPEED * ARRIVE_SPEED).max(0.0) / (2.0 * ARRIVE_BRAKE);
        let look = slowing + stop + z.speed * dt + 0.5;
        // (From the shins up to the hands on the cable.)
        let met = [
            0.0,
            0.25 - b.height * 0.5,
            b.height * 0.5 - 0.2,
            b.height * GRIP_ABOVE - 0.08,
        ]
        .into_iter()
        .filter_map(|h| Some((h, probe.ray(b.pos + (up * h).as_dvec3(), heading, look)?)))
        .filter(|(_, h)| h.distance > 0.0 && h.normal.dot(heading) < -0.2)
        .min_by(|a, c| a.1.distance.total_cmp(&c.1.distance));
        if let Some((height, hit)) = met {
            // A roof the body walks, met with the legs: it rides on down onto it, slowly,
            // and the feet take it.
            let floor = if probe.built(&hit) {
                p.max_slope_deg.to_radians().cos() + 0.007
            } else {
                b.stands()
            };
            let roof = hit.normal.dot(up) >= floor && height <= 0.0;
            let stop = if roof { 0.0 } else { stop };
            let brake = (ARRIVE_SPEED * ARRIVE_SPEED
                + 2.0 * ARRIVE_BRAKE * (hit.distance - stop).max(0.0))
            .sqrt();
            z.speed = z.speed.min(brake);
            if hit.distance <= stop {
                let slow = heading * z.speed;
                let_go(m, b, out, "zip_release");
                m.jumping = false;
                m.air_cap = flat(slow, up).length();
                let toward = flat(heading, up).normalize_or_zero();
                // Set down on its top, pulled up onto it, or holding on to it.
                return crate::locomotion::onto_met(m, p, b, probe, &hit, toward, slow, out)
                    .unwrap_or(slow);
            }
        }
    }
    let moving = heading * z.speed;

    // Near the far end: let go with a hop and fly on.
    if left <= cable.end_clear.max(ANCHOR_CLEAR * 0.5) {
        let_go(m, b, out, "zip_release");
        return moving + up * cable.exit_hop;
    }
    m.zip = Some(z);
    m.set_mode(engine_world::LocomotionMode::Air);

    // Hang under the cable: move along it, and close what gap is left after the catch (or
    // after a bump) at up to SNAP_SPEED.
    let want = hanging(cable.grip(z.s), up, b.height);
    let free = b.pos + (moving * dt).as_dvec3();
    let fix = (want - free).as_vec3().clamp_length_max(SNAP_SPEED * dt);
    moving + fix / dt
}

/// What the end a rider goes to hangs over.
fn landing(cable: &Cable, dir: f32, probe: &Probe, b: &Body) -> ZipLanding {
    let up = b.up;
    let (end, s) = if dir > 0.0 {
        (cable.b, 1.0)
    } else {
        (cable.a, 0.0)
    };
    let Some(ahead) = flat(cable.tangent(s) * dir, up).try_normalize() else {
        return ZipLanding::Open;
    };
    // From just under the cable down to as far as a drop off it goes.
    let feet = b.height * (GRIP_ABOVE + 0.5);
    let floor = |off: f32| {
        probe
            .ray(
                end + (ahead * off - up * 0.1).as_dvec3(),
                -up,
                feet + ARRIVE_DROP,
            )
            .filter(|h| h.normal.dot(up) > 0.7)
    };
    let Some(hit) = ARRIVE_BACK.iter().find_map(|&back| floor(-back)) else {
        return ZipLanding::Open;
    };
    if hit.distance + 0.1 < feet - ARRIVE_RISE {
        return ZipLanding::Open;
    }
    let goes_on =
        floor(ARRIVE_ROOM).is_some_and(|far| (far.point - hit.point).as_vec3().dot(up).abs() < 0.8);
    if goes_on {
        ZipLanding::Open
    } else {
        ZipLanding::Small(hit.point)
    }
}

pub(crate) fn let_go(m: &mut Mover, b: &Body, out: &mut Outputs, trigger: &str) {
    m.zip_last = m.zip.take().and_then(|z| z.line);
    m.zip_cooldown = REGRAB_SECS;
    m.set_mode(engine_world::LocomotionMode::Air);
    out.trigger(b.entity, trigger);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cable() -> Cable {
        Cable {
            a: DVec3::new(0.0, 10.0, 0.0),
            b: DVec3::new(20.0, 2.0, 0.0),
            up: Vec3::Y,
            sag: 0.5,
            end_clear: 1.5,
            exit_hop: 2.0,
        }
    }

    #[test]
    fn the_cable_sags_between_its_anchors() {
        let c = cable();
        assert_eq!(c.at(0.0), c.a);
        assert_eq!(c.at(1.0), c.b);
        // Mid-span: half way down, plus the sag.
        assert!((c.at(0.5).y - 5.5).abs() < 1e-6);
        // A rider dips it a little more, never at the anchors.
        assert!(c.grip(0.5).y < c.at(0.5).y - 0.2);
        assert_eq!(c.grip(0.0), c.a);
    }

    #[test]
    fn closest_point_finds_the_cable_under_a_hand() {
        let c = cable();
        let on = c.at(0.3);
        let (s, d) = c.closest(on + DVec3::new(0.0, -0.4, 0.2));
        assert!((s - 0.3).abs() < 0.02, "s {s}");
        assert!(
            (d - (0.4f32 * 0.4 + 0.2 * 0.2).sqrt()).abs() < 0.05,
            "d {d}"
        );
    }

    #[test]
    fn tangent_points_down_the_line() {
        let c = cable();
        let t = c.tangent(0.5).normalize();
        assert!(t.x > 0.9 && t.y < -0.3);
        // Steeper near the top than near the bottom (the sag).
        assert!(c.tangent(0.1).normalize().y < c.tangent(0.9).normalize().y);
    }
}
