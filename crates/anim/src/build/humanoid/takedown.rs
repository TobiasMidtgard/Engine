//! Stealth takedowns from behind ([`crate::takedown`] plays the attacker's side): paired
//! clips, the attacker's and its victim's, made together on one clock so the hands land on
//! the body: each attacker hand is solved onto the victim's posed neck, head, mouth, ribs or
//! shoulder, and each victim hand onto the attacker's posed forearm.
//!
//! * The pair: the victim stands [`TAKEDOWN_BEHIND`] ahead of the attacker (× height / 1.8),
//!   both facing the same way; the game puts them there and starts both on the same frame.
//! * Attacker triggers (whole-body overlays, ending standing where it started):
//!   - `takedown_choke` ([`CHOKE_SECS`]): steps in, the right forearm round the throat and
//!     the left hand behind the head; squeezes while the victim claws at the arm and kicks,
//!     (event `choke_limp` at [`CHOKE_LIMP_AT`]), sinks onto the right knee lowering the
//!     limp body, lays it on its left side (event `choke_down` at [`CHOKE_DOWN_AT`]), stands.
//!   - `takedown_knockout` ([`KO_SECS`]): steps in, the left hand on the victim's shoulder,
//!     the right fist raised and brought down on the back of the head (event `ko_hit` at
//!     [`KO_HIT_AT`]); the victim crumples forward onto its face (event `ko_down` at
//!     [`KO_DOWN_AT`]).
//!   - `takedown_lethal` ([`LETHAL_SECS`]): the left hand clamped over the mouth, the
//!     head pulled back, a dagger driven in under the right ribs (event `stab` at
//!     [`STAB_AT`]); held while it struggles and sags, lowered onto its right side (event
//!     `lethal_down` at [`LETHAL_DOWN_AT`]); the dagger is wiped back to the belt
//!     ([`DAGGER_SHEATHED_AT`]).
//! * Victim triggers (graph states: the body stays down afterwards in the clip's lying
//!   pose until the game triggers `get_up_back` or `get_up_front`): [`CHOKED`] (then
//!   [`OUT_COLD_SIDE`], breathing), [`KNOCKED_OUT_FROM_BEHIND`] (then [`OUT_COLD_FRONT`],
//!   breathing; its hips lie at [`KO_LIES_AT`]) and [`STABBED_FROM_BEHIND`] (then
//!   [`DEAD_ON_SIDE`], still).
//! * Character frame, a 1.8 m body.

use super::market::{REST_L, REST_R, Waypoint, at};
use super::merry::HandGoal;
use super::water::{hand_along, with_hands};
use super::*;

/// How far ahead of the attacker the victim stands (m, ×height/1.8), both facing the same way.
pub const TAKEDOWN_BEHIND: f32 = 0.45;

/// The choke: the attacker's clip, the victim's, and what the victim lies in after.
pub const TAKEDOWN_CHOKE: &str = "takedown_choke";
pub const CHOKED: &str = "choked";
pub const OUT_COLD_SIDE: &str = "out_cold_side";
pub const CHOKE_SECS: f32 = 4.2;
/// The victim goes limp (event `choke_limp`), and lies on its side (event `choke_down`), s.
pub const CHOKE_LIMP_AT: f32 = 2.8;
pub const CHOKE_DOWN_AT: f32 = 3.6;

/// The blow to the back of the head.
pub const TAKEDOWN_KNOCKOUT: &str = "takedown_knockout";
pub const KNOCKED_OUT_FROM_BEHIND: &str = "knocked_out_from_behind";
pub const OUT_COLD_FRONT: &str = "out_cold_front";
pub const KO_SECS: f32 = 1.6;
/// The fist lands (event `ko_hit`), and the body lies on its face (event `ko_down`), s.
pub const KO_HIT_AT: f32 = 0.45;
pub const KO_DOWN_AT: f32 = 1.2;
/// Where the knocked-out body's hips lie, its frame (m): ahead of where it stood, so a
/// `get_up_front` (which starts with the hips at
/// [`GET_UP_FRONT_HIPS`](super::GET_UP_FRONT_HIPS)) wants the root moved ahead by the
/// difference first.
pub const KO_LIES_AT: Vec3 = Vec3::new(0.0, 0.13, -0.8);

/// The knife from behind.
pub const TAKEDOWN_LETHAL: &str = "takedown_lethal";
pub const STABBED_FROM_BEHIND: &str = "stabbed_from_behind";
pub const DEAD_ON_SIDE: &str = "dead_on_side";
pub const LETHAL_SECS: f32 = 2.6;
/// The blade goes in (event `stab`), the body lies on its side (event `lethal_down`), and
/// the dagger is back at the belt, s.
pub const STAB_AT: f32 = 0.6;
pub const LETHAL_DOWN_AT: f32 = 2.0;
pub const DAGGER_SHEATHED_AT: f32 = 2.35;
/// The dagger's blade, from the fist's grip along the thumb (m).
pub const DAGGER_BLADE: f32 = 0.2;

/// A takedown, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takedown {
    Choke,
    Knockout,
    Lethal,
}

impl Takedown {
    pub const ALL: [Takedown; 3] = [Takedown::Choke, Takedown::Knockout, Takedown::Lethal];

    /// The attacker's clip (and its trigger).
    pub fn attacker_clip(self) -> &'static str {
        match self {
            Takedown::Choke => TAKEDOWN_CHOKE,
            Takedown::Knockout => TAKEDOWN_KNOCKOUT,
            Takedown::Lethal => TAKEDOWN_LETHAL,
        }
    }

    /// The victim's clip (and its trigger).
    pub fn victim_clip(self) -> &'static str {
        match self {
            Takedown::Choke => CHOKED,
            Takedown::Knockout => KNOCKED_OUT_FROM_BEHIND,
            Takedown::Lethal => STABBED_FROM_BEHIND,
        }
    }

    /// What the victim lies in after.
    pub fn lying_clip(self) -> &'static str {
        match self {
            Takedown::Choke => OUT_COLD_SIDE,
            Takedown::Knockout => OUT_COLD_FRONT,
            Takedown::Lethal => DEAD_ON_SIDE,
        }
    }

    pub fn secs(self) -> f32 {
        match self {
            Takedown::Choke => CHOKE_SECS,
            Takedown::Knockout => KO_SECS,
            Takedown::Lethal => LETHAL_SECS,
        }
    }

    /// When the victim is down.
    pub fn down_at(self) -> f32 {
        match self {
            Takedown::Choke => CHOKE_DOWN_AT,
            Takedown::Knockout => KO_DOWN_AT,
            Takedown::Lethal => LETHAL_DOWN_AT,
        }
    }

    fn pair(self) -> Pair {
        match self {
            Takedown::Choke => choke(),
            Takedown::Knockout => knockout(),
            Takedown::Lethal => lethal(),
        }
    }
}

/// Where a hand goes on the other body: wrist, fingers, palm, given the other body's model
/// frames (moved into this one's frame) and the clip's time.
pub(super) type Grip = fn(&Skeleton, &[Xf], f32) -> (Vec3, Vec3, Vec3);

/// One hand of a pair's clip: its own way (character frame; `None` leaves the arm as the
/// keys pose it), its grip on the other body and how much the grip has it over time
/// ((s, weight), eased between), and its elbow's pole.
pub(super) struct Hand {
    pub(super) own: Option<Vec<Waypoint>>,
    pub(super) grip: Option<Grip>,
    pub(super) hold: Vec<(f32, f32)>,
    pub(super) elbow: Vec3,
}

impl Hand {
    pub(super) fn free() -> Hand {
        Hand {
            own: None,
            grip: None,
            hold: vec![],
            elbow: Vec3::NEG_Y,
        }
    }
}

/// Both bodies of a takedown: keys by phase, each one's hands, their floor curves
/// ((s, 0..1)).
pub(super) struct Pair {
    pub(super) secs: f32,
    pub(super) attacker: Vec<Key>,
    pub(super) victim: Vec<Key>,
    pub(super) attacker_hands: [Hand; 2],
    pub(super) victim_hands: [Hand; 2],
    pub(super) attacker_floor: Vec<(f32, f32)>,
    pub(super) victim_floor: Vec<(f32, f32)>,
    pub(super) events: Vec<(f32, &'static str)>,
    /// The victim's root in the attacker's frame: turned this many degrees about up, this far
    /// (m, × height / 1.8).
    pub(super) victim_at: (f32, Vec3),
}

/// Behind the victim, both facing the same way.
pub(super) const BEHIND: (f32, Vec3) = (0.0, Vec3::new(0.0, 0.0, -TAKEDOWN_BEHIND));

/// `keys` (s, value) at `t`, eased between.
pub(super) fn eased_at(t: f32, keys: &[(f32, f32)]) -> f32 {
    let Some(first) = keys.first() else {
        return 0.0;
    };
    if t <= first.0 {
        return first.1;
    }
    for w in keys.windows(2) {
        if t <= w[1].0 {
            let u = ((t - w[0].0) / (w[1].0 - w[0].0).max(1e-6)).clamp(0.0, 1.0);
            return w[0].1 + (w[1].1 - w[0].1) * smooth01(u);
        }
    }
    keys[keys.len() - 1].1
}

/// The model frames of a pose (local transforms of the bones it names).
pub(super) fn model_of(s: &Skeleton, posed: &[(&'static str, Xf)]) -> Vec<Xf> {
    let mut local = s.rest.clone();
    for (b, x) in posed {
        let i = s.bone(b);
        local[i].r = x.r;
        if *b == "hips" {
            local[i].t = x.t;
        }
    }
    let mut model = s.rest_model.clone();
    s.to_model(&local, &mut model);
    model
}

/// `m` moved `dz` along Z (into the other body's frame).
#[cfg(test)]
fn moved(mut m: Vec<Xf>, dz: f32) -> Vec<Xf> {
    for x in &mut m {
        x.t.z += dz;
    }
    m
}

/// The victim's model frames `m` in the attacker's frame (`back`: the attacker's in the
/// victim's).
fn placed(s: &Skeleton, mut m: Vec<Xf>, at: (f32, Vec3), back: bool) -> Vec<Xf> {
    let r = Quat::from_rotation_y(at.0.to_radians());
    let d = at.1 * body_scale(s);
    for x in &mut m {
        if back {
            x.t = r.inverse() * (x.t - d);
            x.r = r.inverse() * x.r;
        } else {
            x.t = r * x.t + d;
            x.r = r * x.r;
        }
    }
    m
}

/// A point `off` (character frame, m, as at rest) from `bone`, as the bone is now.
pub(super) fn on(s: &Skeleton, m: &[Xf], bone: &str, off: Vec3) -> Vec3 {
    let b = s.bone(bone);
    m[b].t + turned(s, m, bone, off) * body_scale(s)
}

/// A direction `d` (character frame, as at rest) on `bone`, as the bone is now.
pub(super) fn turned(s: &Skeleton, m: &[Xf], bone: &str, d: Vec3) -> Vec3 {
    let b = s.bone(bone);
    (m[b].r * s.rest_model[b].r.inverse()) * d
}

/// A point `u` of the way from `from`'s joint to `to`'s (a forearm, from the elbow).
pub(super) fn along(s: &Skeleton, m: &[Xf], from: &str, to: &str, u: f32) -> Vec3 {
    m[s.bone(from)].t.lerp(m[s.bone(to)].t, u)
}

/// Where the hand already is in `m` (its wrist, fingers and palm).
fn as_posed(s: &Skeleton, m: &[Xf], side: usize) -> (Vec3, Vec3, Vec3) {
    let h = m[s.bone(HAND[side])];
    let palm = if side == 0 { Vec3::X } else { Vec3::NEG_X };
    (h.t, h.r * Vec3::NEG_Y, h.r * palm)
}

/// The hand's goal at `t`: its own way, or the pose's, eased onto its grip on `other`.
pub(super) fn goal(
    s: &Skeleton,
    side: usize,
    hand: &Hand,
    own: &[Xf],
    other: &[Xf],
    t: f32,
) -> Option<HandGoal> {
    let w = eased_at(t, &hand.hold);
    let k = body_scale(s);
    let base = match &hand.own {
        Some(path) => {
            let (wrist, fingers, palm) = hand_along(path, t);
            (wrist * k, fingers, palm)
        }
        None if w <= 0.0 => return None,
        None => as_posed(s, own, side),
    };
    let (wrist, fingers, palm) = match hand.grip {
        Some(grip) if w > 0.0 => {
            let (gw, gf, gp) = grip(s, other, t);
            (
                base.0.lerp(gw, w),
                base.1.lerp(gf, w).normalize_or(gf),
                base.2.lerp(gp, w).normalize_or(gp),
            )
        }
        _ => base,
    };
    Some(HandGoal {
        wrist,
        fingers,
        palm,
        elbow: hand.elbow.normalize(),
    })
}

/// The victim's body (keys alone, no hands) at `t`.
fn victim_body(s: &Skeleton, p: &Pair, t: f32) -> Vec<(&'static str, Xf)> {
    Key::sample(s, &p.victim, t / p.secs).1
}

/// The attacker's pose at `t`, its hands on the victim.
fn attacker_pose(s: &Skeleton, p: &Pair, t: f32) -> Vec<(&'static str, Xf)> {
    let victim = placed(s, model_of(s, &victim_body(s, p, t)), p.victim_at, false);
    let body = Key::sample(s, &p.attacker, t / p.secs).1;
    with_hands(s, body, |own| {
        [0, 1].map(|side| goal(s, side, &p.attacker_hands[side], own, &victim, t))
    })
}

/// The victim's pose at `t`, its hands on the attacker.
fn victim_pose(s: &Skeleton, p: &Pair, t: f32) -> Vec<(&'static str, Xf)> {
    let attacker = placed(s, model_of(s, &attacker_pose(s, p, t)), p.victim_at, true);
    with_hands(s, victim_body(s, p, t), |own| {
        [0, 1].map(|side| goal(s, side, &p.victim_hands[side], own, &attacker, t))
    })
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = Vec::new();
    for kind in Takedown::ALL {
        out.extend(pair_clips(
            s,
            &kind.pair(),
            kind.attacker_clip(),
            kind.victim_clip(),
        ));
    }
    out.extend(lying_clips(s));
    out
}

/// A pair's two clips, the attacker's and the victim's, made on one clock.
pub(super) fn pair_clips(
    s: &Skeleton,
    p: &Pair,
    attacker_name: &str,
    victim_name: &str,
) -> [AnimationClip; 2] {
    pair_clips_rerooted(s, p, attacker_name, victim_name, (0.0, Vec3::ZERO))
}

/// A pose (as [`Key::sample`] gives it) seen from a root turned `turn` degrees about up and
/// moved `by` (the old root's frame, m, × height / 1.8).
pub(super) fn rerooted(
    s: &Skeleton,
    mut pose: Vec<(&'static str, Xf)>,
    (turn, by): (f32, Vec3),
) -> Vec<(&'static str, Xf)> {
    if turn == 0.0 && by == Vec3::ZERO {
        return pose;
    }
    let r = Quat::from_rotation_y(-turn.to_radians());
    let by = by * body_scale(s);
    for (b, x) in &mut pose {
        if *b == "hips" {
            x.r = (r * x.r).normalize();
            x.t = r * (x.t - by);
        }
    }
    pose
}

/// [`pair_clips`], the victim's clip seen from its root as the game turns and moves it with
/// the trigger (`reroot`, as [`rerooted`] takes it): the victim's keys are in its old frame.
pub(super) fn pair_clips_rerooted(
    s: &Skeleton,
    p: &Pair,
    attacker_name: &str,
    victim_name: &str,
    reroot: (f32, Vec3),
) -> [AnimationClip; 2] {
    {
        let samples = (p.secs * 30.0) as usize + 1;
        let attacker = AnimationClip::from_fn(attacker_name, p.secs, samples, false, |ph| {
            attacker_pose(s, p, ph * p.secs)
        })
        .with_curve("effort", samples, |ph| {
            Key::sample(s, &p.attacker, ph).0.effort
        })
        .with_curve("floor", samples, |ph| {
            eased_at(ph * p.secs, &p.attacker_floor)
        });
        let victim = AnimationClip::from_fn(victim_name, p.secs, samples, false, |ph| {
            rerooted(s, victim_pose(s, p, ph * p.secs), reroot)
        })
        .with_curve("effort", samples, |ph| {
            Key::sample(s, &p.victim, ph).0.effort
        })
        .with_curve("floor", samples, |ph| {
            eased_at(ph * p.secs, &p.victim_floor)
        });
        let (mut attacker, mut victim) = (attacker, victim);
        for &(t, name) in &p.events {
            attacker = attacker.with_event(t / p.secs, name, Some("hand_r"));
            victim = victim.with_event(t / p.secs, name, Some("head"));
        }
        [attacker, victim]
    }
}

/// The three lying loops, in [`super::carry::LIES`] order.
pub(super) fn lying_clips(s: &Skeleton) -> [AnimationClip; 3] {
    [
        lying(s, OUT_COLD_SIDE, side_lying(0, 1.0, 0.08), true),
        lying(s, OUT_COLD_FRONT, face_down(1.0), true),
        lying(s, DEAD_ON_SIDE, side_lying(1, 1.0, 0.08), false),
    ]
}

/// Lying still in `key`, breathing slowly unless dead.
pub(super) fn lying(s: &Skeleton, name: &str, key: Key, breathing: bool) -> AnimationClip {
    const SECS: f32 = 4.0;
    let samples = if breathing { 41 } else { 2 };
    AnimationClip::from_fn(name, SECS, samples, true, |ph| {
        let b = if breathing {
            (1.0 - (ph * std::f32::consts::TAU).cos()) * 0.5
        } else {
            0.0
        };
        let mut k = key;
        k.spine[0] += 1.5 * b;
        k.spine[1] += 2.0 * b;
        Key::sample(s, &[Key { at: 0.0, ..k }, Key { at: 1.0, ..k }], 0.0).1
    })
    .with_curve("floor", 2, |_| 1.0)
}

/// The victims' graph states (each clip, then lying in its end pose).
pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    Takedown::ALL
        .iter()
        .flat_map(|k| {
            [
                state(k.victim_clip(), NodeDef::one_shot(k.victim_clip())),
                state(k.lying_clip(), NodeDef::clip(k.lying_clip())),
            ]
        })
        .collect()
}

/// Taken from wherever the body is on the victim's trigger; down in its lying pose after.
pub(super) fn transitions() -> Vec<TransitionDef> {
    Takedown::ALL
        .iter()
        .flat_map(|k| {
            [
                TransitionDef::new(
                    "*",
                    k.victim_clip(),
                    Condition::trigger(k.victim_clip()),
                    0.1,
                ),
                TransitionDef::new(k.victim_clip(), k.lying_clip(), Condition::Finished, 0.0),
            ]
        })
        .collect()
}

// ------------------------------------------------------------------------------- poses

/// Lying on the left side (`side` 0, the head to the left) or the right (1), the knees drawn
/// up, the hands on the floor before the chest; the hips `z` behind the spot.
pub(super) fn side_lying(side: usize, at: f32, z: f32) -> Key {
    let m = if side == 0 { 1.0 } else { -1.0 };
    let flip = |v: Vec3| Vec3::new(v.x * m, v.y, v.z);
    // The bottom leg less bent than the top, which lies on it.
    let (bottom, top) = ([38.0, 0.0, 52.0, 12.0], [62.0, -8.0, 78.0, 12.0]);
    let limp = Arm {
        flex: 50.0,
        abduct: -10.0,
        elbow: 40.0,
        ..Arm::HANG
    };
    let mut arm = [limp, limp];
    // The bottom arm out ahead along the floor.
    arm[side] = Arm {
        flex: 80.0,
        elbow: 30.0,
        ..limp
    };
    let mut leg = [top, top];
    leg[side] = bottom;
    let mut plant = [None; 4];
    plant[side] = Some(flip(Vec3::new(-0.52, 0.06, z - 0.36)));
    plant[1 - side] = Some(flip(Vec3::new(-0.28, 0.065, z - 0.3)));
    Key {
        at,
        hips: Vec3::new(0.0, 0.14, z),
        pitch: 0.0,
        yaw: 0.0,
        roll: 92.0 * m,
        spine: [-6.0, -6.0, -8.0, -6.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm,
        leg,
        plant,
        knee: [Vec3::NEG_Z; 2],
        elbow: [Vec3::new(0.0, -1.0, 0.3); 2],
        effort: 0.0,
    }
}

/// Lying on the face where a knocked-out body falls: the arms limp along the sides.
pub(super) fn face_down(at: f32) -> Key {
    Key {
        at,
        hips: KO_LIES_AT,
        pitch: -90.0,
        yaw: 0.0,
        roll: 0.0,
        spine: [2.0, 2.0, 12.0, 8.0],
        turn: [0.0; 4],
        tilt: [0.0; 4],
        arm: [Arm {
            flex: 6.0,
            abduct: -6.0,
            elbow: 8.0,
            twist: 30.0,
            ..Arm::HANG
        }; 2],
        leg: [[0.0, 6.0, 10.0, -40.0], [2.0, 8.0, 14.0, -40.0]],
        plant: [None; 4],
        knee: [Vec3::NEG_Y; 2],
        elbow: Key::ELBOWS_BACK,
        effort: 0.0,
    }
}

/// Sitting on the floor slumped, the legs out ahead (being lowered).
fn sitting(at: f32, z: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.14, z),
        pitch: 8.0,
        spine: [-6.0, -8.0, -14.0, -16.0],
        arm: [Arm {
            flex: 10.0,
            elbow: 20.0,
            ..Arm::HANG
        }; 2],
        leg: [[108.0, 6.0, 96.0, 10.0], [100.0, 8.0, 88.0, 10.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.14, 0.07, z - 0.62)),
            Some(Vec3::new(0.16, 0.07, z - 0.68)),
        ],
        knee: [Vec3::new(0.0, 1.0, -0.6); 2],
        effort: 0.0,
        ..Key::STAND
    }
}

/// Down on the right knee behind a body on the floor, the left foot planted ahead and to the
/// left (attacker's frame).
pub(super) fn kneeling(at: f32, effort: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.06, 0.55, -0.02),
        pitch: -16.0,
        roll: -3.0,
        spine: [-8.0, -8.0, -10.0, -8.0],
        leg: [[96.0, 6.0, 92.0, 2.0], [-6.0, 4.0, 98.0, -40.0]],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.22, 0.08, -0.12)),
            Some(Vec3::new(0.22, 0.12, 0.42)),
        ],
        knee: [Vec3::NEG_Z, Vec3::new(0.0, -1.0, -0.4)],
        effort,
        ..Key::STAND
    }
}

/// Standing braced with the feet at `l` and `r` (attacker's frame), the trunk leant `roll`
/// (negative: the head to the right, beside the victim's).
pub(super) fn braced(
    at: f32,
    hips: Vec3,
    pitch: f32,
    roll: f32,
    [l, r]: [Vec3; 2],
    effort: f32,
) -> Key {
    Key {
        at,
        hips,
        pitch,
        roll,
        spine: [-3.0, -3.0, -6.0, -4.0],
        leg: [[10.0, 4.0, 18.0, 6.0], [-2.0, 4.0, 16.0, 6.0]],
        plant: [None, None, Some(l), Some(r)],
        knee: [Vec3::NEG_Z; 2],
        effort,
        ..Key::STAND
    }
}

/// An open hand's goal, its fingers and palm along the given directions.
pub(super) fn hand(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    (t, p, fingers.normalize(), palm.normalize())
}

// ------------------------------------------------------------------------------- choke

/// The rear choke: the right forearm across the throat to the left side of the neck, the
/// left hand behind the head; the victim claws at the forearm, kicks, goes limp, and is let
/// down onto its left side.
fn choke() -> Pair {
    let secs = CHOKE_SECS;
    let ph = |t: f32| t / secs;
    // The victim, pulled back off balance onto its heels, the feet scrabbling ahead.
    let pulled = |t: f32, wob: f32, kick: Option<usize>, effort: f32| {
        let mut plant = [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, -0.14)),
            Some(Vec3::new(0.12, 0.08, -0.08)),
        ];
        let mut leg = [[-6.0, 4.0, 22.0, 8.0], [-2.0, 4.0, 18.0, 6.0]];
        if let Some(i) = kick {
            plant[2 + i] = None;
            leg[i] = [38.0, 6.0, 64.0, 10.0];
        }
        Key {
            at: ph(t),
            hips: Vec3::new(0.02 * wob, 0.9, 0.05),
            pitch: 7.0,
            roll: 3.0 * wob,
            spine: [3.0, 3.0, -8.0 + 4.0 * wob, -6.0],
            leg,
            plant,
            effort,
            ..Key::STAND
        }
    };
    let victim = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        Key {
            at: ph(0.25),
            hips: Vec3::new(0.0, 0.97, 0.01),
            spine: [0.0, 2.0, 4.0, 8.0],
            effort: 0.6,
            ..Key::STAND
        },
        pulled(0.55, 1.0, None, 1.0),
        pulled(0.95, -1.0, Some(0), 1.0),
        pulled(1.35, 1.0, None, 1.0),
        pulled(1.75, -1.0, Some(1), 0.9),
        pulled(2.15, 0.6, None, 0.7),
        pulled(2.5, -0.3, None, 0.4),
        // Limp in the arm: the knees soft, the head down onto the forearm.
        Key {
            at: ph(CHOKE_LIMP_AT),
            hips: Vec3::new(0.0, 0.84, 0.1),
            pitch: 14.0,
            spine: [-4.0, -6.0, -16.0, -18.0],
            arm: [Arm::HANG; 2],
            leg: [[0.0, 4.0, 34.0, 12.0], [2.0, 4.0, 30.0, 10.0]],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.12, 0.08, -0.16)),
                Some(Vec3::new(0.12, 0.08, -0.12)),
            ],
            effort: 0.0,
            ..Key::STAND
        },
        sitting(ph(3.25), 0.12),
        side_lying(0, ph(CHOKE_DOWN_AT), 0.08),
        side_lying(0, 1.0, 0.08),
    ];
    // Turned left, the right shoulder in against the victim's back so the forearm reaches
    // across the front of the throat, the head beside and behind the victim's.
    let wide = |t: f32, hips: Vec3, pitch: f32, effort: f32| Key {
        yaw: 28.0,
        spine: [-2.0, -2.0, 10.0, 8.0],
        ..braced(
            ph(t),
            hips,
            pitch,
            -3.0,
            [Vec3::new(-0.2, 0.08, -0.2), Vec3::new(0.26, 0.08, 0.14)],
            effort,
        )
    };
    let attacker = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        wide(0.3, Vec3::new(0.09, 0.92, -0.06), -8.0, 0.8),
        wide(0.6, Vec3::new(0.09, 0.88, -0.05), -6.0, 1.0),
        wide(1.4, Vec3::new(0.1, 0.87, -0.04), -4.0, 1.0),
        wide(2.2, Vec3::new(0.08, 0.87, -0.05), -6.0, 1.0),
        wide(CHOKE_LIMP_AT, Vec3::new(0.09, 0.85, -0.06), -8.0, 0.8),
        kneeling(ph(3.3), 0.7),
        kneeling(ph(CHOKE_DOWN_AT), 0.4),
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ];
    // The right forearm round the throat, the hand at the left side of the neck.
    fn throat(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
        (
            on(s, v, "neck", Vec3::new(-0.09, 0.05, -0.03)),
            turned(s, v, "neck", Vec3::new(-0.2, 0.0, 1.0)),
            turned(s, v, "neck", Vec3::new(1.0, 0.0, 0.2)),
        )
    }
    // The left hand on the back of the head, pressing it forward.
    fn behind_head(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
        (
            on(s, v, "head", Vec3::new(-0.02, -0.02, 0.13)),
            turned(s, v, "head", Vec3::new(0.1, 1.0, 0.1)),
            turned(s, v, "head", Vec3::NEG_Z),
        )
    }
    // The victim's hands clawing down on the attacker's forearm (left near the wrist, right
    // near the elbow), tugging.
    fn on_forearm(s: &Skeleton, a: &[Xf], t: f32, u: f32) -> (Vec3, Vec3, Vec3) {
        let k = body_scale(s);
        let tug = (t * 9.0 + u * 4.0).sin() * 0.015;
        (
            along(s, a, "lower_arm_r", "hand_r", u) + Vec3::new(0.0, -0.05 + tug, -0.05) * k,
            Vec3::new(0.0, 1.0, 0.4),
            Vec3::new(0.0, -0.4, 1.0),
        )
    }
    fn claw_l(s: &Skeleton, a: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
        on_forearm(s, a, t, 0.7)
    }
    fn claw_r(s: &Skeleton, a: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
        on_forearm(s, a, t, 0.25)
    }
    let thigh_l = (
        Vec3::new(-0.16, 0.66, -0.24),
        Vec3::new(0.0, -1.0, -0.3),
        Vec3::X,
    );
    let thigh_r = (
        Vec3::new(0.2, 0.6, -0.1),
        Vec3::new(0.0, -1.0, -0.3),
        Vec3::NEG_X,
    );
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [
            Hand {
                own: Some(vec![
                    at(0.0, REST_L),
                    at(0.15, REST_L),
                    at(3.5, thigh_l),
                    at(3.75, thigh_l),
                    at(secs, REST_L),
                ]),
                grip: Some(behind_head),
                hold: vec![(0.15, 0.0), (0.45, 1.0), (3.25, 1.0), (3.5, 0.0)],
                elbow: Vec3::new(-1.0, -0.6, 0.2),
            },
            Hand {
                own: Some(vec![
                    at(0.0, REST_R),
                    at(0.05, REST_R),
                    at(3.55, thigh_r),
                    at(3.75, thigh_r),
                    at(secs, REST_R),
                ]),
                grip: Some(throat),
                hold: vec![(0.05, 0.0), (0.35, 1.0), (3.3, 1.0), (3.55, 0.0)],
                elbow: Vec3::new(0.2, -0.3, -1.0),
            },
        ],
        victim_hands: [
            Hand {
                grip: Some(claw_l),
                hold: vec![(0.15, 0.0), (0.4, 1.0), (2.6, 1.0), (2.95, 0.0)],
                elbow: Vec3::new(-1.0, -1.0, 0.0),
                ..Hand::free()
            },
            Hand {
                grip: Some(claw_r),
                hold: vec![(0.2, 0.0), (0.45, 1.0), (2.4, 1.0), (2.85, 0.0)],
                elbow: Vec3::new(1.0, -1.0, 0.0),
                ..Hand::free()
            },
        ],
        attacker_floor: vec![(3.0, 0.0), (3.15, 1.0), (3.7, 1.0), (3.85, 0.0)],
        victim_floor: vec![(3.05, 0.0), (3.2, 1.0)],
        events: vec![(CHOKE_LIMP_AT, "choke_limp"), (CHOKE_DOWN_AT, "choke_down")],
        victim_at: BEHIND,
    }
}

// ---------------------------------------------------------------------------- knockout

/// A hammer fist to the back of the head: the left hand on the shoulder, the right fist
/// raised and brought down; the body crumples to its knees and onto its face.
fn knockout() -> Pair {
    let secs = KO_SECS;
    let ph = |t: f32| t / secs;
    let kneel_feet = [
        Some(Vec3::new(-0.11, 0.07, 0.05)),
        Some(Vec3::new(0.11, 0.07, 0.07)),
    ];
    let victim = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        Key {
            at: ph(KO_HIT_AT),
            spine: [-1.0, 0.0, 2.0, 2.0],
            ..Key::STAND
        },
        // The head snapped forward, the knees going.
        Key {
            at: ph(0.56),
            hips: Vec3::new(0.0, 0.93, -0.02),
            pitch: -6.0,
            spine: [-4.0, -4.0, -18.0, -24.0],
            leg: [[8.0, 2.0, 16.0, 0.0], [8.0, 2.0, 16.0, 0.0]],
            effort: 0.2,
            ..Key::STAND
        },
        // On the knees, slumping.
        Key {
            at: ph(0.82),
            hips: Vec3::new(0.0, 0.5, -0.21),
            pitch: -16.0,
            spine: [-8.0, -8.0, -14.0, -20.0],
            arm: [Arm {
                flex: 8.0,
                elbow: 14.0,
                ..Arm::HANG
            }; 2],
            leg: [[-4.0, 6.0, 98.0, -40.0]; 2],
            plant: [None, None, kneel_feet[0], kneel_feet[1]],
            knee: [Vec3::new(0.0, -1.0, -0.3); 2],
            effort: 0.0,
            ..Key::STAND
        },
        // Toppling over the knees.
        Key {
            at: ph(1.0),
            hips: Vec3::new(0.0, 0.34, -0.47),
            pitch: -56.0,
            spine: [-4.0, -4.0, -6.0, -6.0],
            arm: [Arm {
                flex: 30.0,
                elbow: 20.0,
                ..Arm::HANG
            }; 2],
            leg: [[40.0, 6.0, 70.0, -40.0]; 2],
            plant: [None, None, kneel_feet[0], kneel_feet[1]],
            knee: [Vec3::new(0.0, -1.0, -0.3); 2],
            effort: 0.0,
            ..Key::STAND
        },
        face_down(ph(KO_DOWN_AT)),
        face_down(1.0),
    ];
    let feet = |l: Vec3, r: Vec3| [None, None, Some(l), Some(r)];
    let attacker = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        // In, wound up: the weight back, the fist high.
        Key {
            at: ph(0.3),
            hips: Vec3::new(0.04, 0.94, -0.08),
            pitch: 4.0,
            spine: [2.0, 4.0, 0.0, -2.0],
            leg: [[14.0, 4.0, 20.0, 6.0], [-4.0, 4.0, 12.0, 4.0]],
            plant: feet(Vec3::new(-0.28, 0.08, 0.06), Vec3::new(0.18, 0.08, 0.16)),
            effort: 0.7,
            ..Key::STAND
        },
        // The blow, the trunk coming down with it.
        Key {
            at: ph(KO_HIT_AT),
            hips: Vec3::new(0.04, 0.91, -0.15),
            pitch: -12.0,
            spine: [-6.0, -8.0, -4.0, -6.0],
            leg: [[18.0, 4.0, 26.0, 8.0], [-6.0, 4.0, 14.0, 4.0]],
            plant: feet(Vec3::new(-0.28, 0.08, 0.06), Vec3::new(0.18, 0.08, 0.16)),
            effort: 1.0,
            ..Key::STAND
        },
        Key {
            at: ph(0.7),
            hips: Vec3::new(0.03, 0.92, -0.12),
            pitch: -10.0,
            spine: [-4.0, -6.0, -8.0, -10.0],
            leg: [[18.0, 4.0, 26.0, 8.0], [-6.0, 4.0, 14.0, 4.0]],
            plant: feet(Vec3::new(-0.28, 0.08, 0.06), Vec3::new(0.18, 0.08, 0.16)),
            effort: 0.5,
            ..Key::STAND
        },
        // Watching it drop.
        Key {
            at: ph(1.1),
            hips: Vec3::new(0.0, 0.95, -0.04),
            pitch: -4.0,
            spine: [-2.0, -2.0, -8.0, -12.0],
            effort: 0.2,
            ..Key::STAND
        },
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ];
    // The bottom of the right fist on the back of the head.
    fn skull(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
        (
            on(s, v, "head", Vec3::new(0.02, 0.15, 0.16)),
            turned(s, v, "head", Vec3::new(0.0, -0.3, -1.0)),
            turned(s, v, "head", Vec3::NEG_X),
        )
    }
    // The left hand on top of the left shoulder.
    fn shoulder(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
        (
            on(s, v, "upper_arm_l", Vec3::new(0.02, 0.08, 0.07)),
            turned(s, v, "chest", Vec3::new(0.0, -0.5, -1.0)),
            turned(s, v, "chest", Vec3::NEG_Y),
        )
    }
    let fist = |t: f32, p: Vec3, f: Vec3| hand(t, p, f, Vec3::NEG_X);
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [
            Hand {
                own: Some(vec![at(0.0, REST_L), at(0.2, REST_L), at(secs, REST_L)]),
                grip: Some(shoulder),
                hold: vec![(0.15, 0.0), (0.35, 1.0), (0.66, 1.0), (0.9, 0.0)],
                elbow: Vec3::new(-0.8, -1.0, 0.3),
            },
            Hand {
                own: Some(vec![
                    at(0.0, REST_R),
                    fist(0.3, Vec3::new(0.24, 1.72, 0.02), Vec3::new(0.0, 0.3, -1.0)),
                    fist(0.62, Vec3::new(0.1, 1.2, -0.34), Vec3::new(0.0, -0.6, -0.8)),
                    fist(1.0, Vec3::new(0.2, 0.98, -0.12), Vec3::new(0.0, -1.0, -0.3)),
                    at(secs, REST_R),
                ]),
                grip: Some(skull),
                hold: vec![(0.3, 0.0), (KO_HIT_AT, 1.0), (0.5, 1.0), (0.64, 0.0)],
                elbow: Vec3::new(0.6, -0.4, 0.6),
            },
        ],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![],
        victim_floor: vec![(0.66, 0.0), (0.78, 1.0)],
        events: vec![(KO_HIT_AT, "ko_hit"), (KO_DOWN_AT, "ko_down")],
        victim_at: BEHIND,
    }
}

// ------------------------------------------------------------------------------ lethal

/// The blade's line as it goes in (victim's chest frame, as at rest): forward, in and a
/// little up under the ribs.
pub(super) const STAB_LINE: Vec3 = Vec3::new(-0.45, 0.12, -0.88);

/// A hand over the mouth and a dagger under the right ribs from behind: held while it arches
/// and struggles, then sagging; let down to sit and laid on its right side.
fn lethal() -> Pair {
    let secs = LETHAL_SECS;
    let ph = |t: f32| t / secs;
    let planted = [
        Some(Vec3::new(-0.11, 0.08, -0.04)),
        Some(Vec3::new(0.11, 0.08, -0.02)),
    ];
    let victim = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        // Grabbed: the head pulled back by the mouth.
        Key {
            at: ph(0.4),
            hips: Vec3::new(0.0, 0.96, 0.03),
            pitch: 4.0,
            spine: [2.0, 2.0, 4.0, 6.0],
            plant: [None, None, planted[0], planted[1]],
            effort: 0.8,
            ..Key::STAND
        },
        Key {
            at: ph(STAB_AT),
            hips: Vec3::new(0.0, 0.96, 0.03),
            pitch: 4.0,
            spine: [2.0, 2.0, 4.0, 6.0],
            plant: [None, None, planted[0], planted[1]],
            effort: 0.9,
            ..Key::STAND
        },
        // The blade in: the back arched, up on the toes.
        Key {
            at: ph(0.72),
            hips: Vec3::new(0.0, 0.99, 0.03),
            pitch: 10.0,
            spine: [8.0, 8.0, 6.0, 10.0],
            leg: [[2.0, 2.0, 2.0, -14.0]; 2],
            effort: 1.0,
            ..Key::STAND
        },
        Key {
            at: ph(1.0),
            hips: Vec3::new(0.0, 0.93, 0.05),
            pitch: 8.0,
            spine: [0.0, 0.0, 2.0, 6.0],
            plant: [None, None, planted[0], planted[1]],
            effort: 0.6,
            ..Key::STAND
        },
        // Sagging, the knees going.
        Key {
            at: ph(1.3),
            hips: Vec3::new(0.0, 0.8, 0.1),
            pitch: 6.0,
            spine: [-8.0, -8.0, -6.0, -4.0],
            arm: [Arm::HANG; 2],
            leg: [[24.0, 4.0, 44.0, 10.0]; 2],
            plant: [None, None, planted[0], planted[1]],
            knee: [Vec3::NEG_Z; 2],
            effort: 0.1,
            ..Key::STAND
        },
        Key {
            at: ph(1.55),
            hips: Vec3::new(0.0, 0.46, 0.12),
            pitch: 4.0,
            spine: [-10.0, -10.0, -10.0, -10.0],
            arm: [Arm::HANG; 2],
            leg: [[82.0, 8.0, 112.0, 20.0]; 2],
            plant: [None, None, planted[0], planted[1]],
            knee: [Vec3::NEG_Z; 2],
            effort: 0.0,
            ..Key::STAND
        },
        sitting(ph(1.75), 0.12),
        side_lying(1, ph(LETHAL_DOWN_AT), 0.08),
        side_lying(1, 1.0, 0.08),
    ];
    // Turned a little right, the left shoulder in so the hand reaches round to the mouth.
    let wide = |t: f32, hips: Vec3, pitch: f32, effort: f32| Key {
        yaw: -12.0,
        ..braced(
            ph(t),
            hips,
            pitch,
            -8.0,
            [Vec3::new(-0.14, 0.08, -0.28), Vec3::new(0.28, 0.08, 0.08)],
            effort,
        )
    };
    let attacker = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        wide(0.3, Vec3::new(0.1, 0.93, -0.15), -6.0, 0.8),
        wide(STAB_AT, Vec3::new(0.11, 0.9, -0.14), -4.0, 1.0),
        wide(0.95, Vec3::new(0.1, 0.9, -0.11), 0.0, 0.9),
        wide(1.25, Vec3::new(0.05, 0.8, -0.1), -10.0, 0.7),
        kneeling(ph(1.7), 0.6),
        kneeling(ph(LETHAL_DOWN_AT), 0.3),
        Key {
            at: 1.0,
            ..Key::STAND
        },
    ];
    // The blade's line, and a fist that drives it: the thumb (and the blade) along it.
    fn dagger_fist(d: Vec3) -> (Vec3, Vec3) {
        let d = d.normalize();
        let palm = (Vec3::NEG_X - d * d.dot(Vec3::NEG_X)).normalize();
        (palm.cross(d), palm)
    }
    // The dagger in under the right ribs; then the right hand on the right shoulder,
    // lowering.
    fn ribs(s: &Skeleton, v: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
        if t < 1.35 {
            let d = turned(s, v, "spine", STAB_LINE).normalize();
            let tip = on(s, v, "spine", Vec3::new(0.07, 0.14, -0.02));
            let (fingers, palm) = dagger_fist(d);
            let wrist = tip - (d * (DAGGER_BLADE + 0.03) + fingers * 0.085) * body_scale(s);
            (wrist, fingers, palm)
        } else {
            (
                on(s, v, "upper_arm_r", Vec3::new(0.0, 0.06, 0.09)),
                turned(s, v, "chest", Vec3::new(0.0, -1.0, -0.4)),
                turned(s, v, "chest", Vec3::new(-0.3, 0.0, -1.0)),
            )
        }
    }
    // The left hand clamped over the mouth from the left, the fingers across it.
    fn mouth(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
        (
            on(s, v, "head", Vec3::new(-0.04, 0.02, -0.17)),
            turned(s, v, "head", Vec3::new(1.0, 0.0, 0.45)),
            turned(s, v, "head", Vec3::new(0.0, 0.0, 1.0)),
        )
    }
    // The victim's left hand tearing at the forearm over its mouth, its right at the arm
    // with the knife.
    fn at_mouth_arm(s: &Skeleton, a: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
        let k = body_scale(s);
        (
            along(s, a, "lower_arm_l", "hand_l", 0.3) + Vec3::new(0.0, -0.05, -0.04) * k,
            Vec3::new(0.3, 1.0, 0.3),
            Vec3::new(0.0, -0.3, 1.0),
        )
    }
    fn at_knife_arm(s: &Skeleton, a: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
        let k = body_scale(s);
        (
            along(s, a, "lower_arm_r", "hand_r", 0.6) + Vec3::new(0.06, 0.03, -0.03) * k,
            Vec3::new(-0.2, -0.4, 1.0),
            Vec3::new(-1.0, 0.0, 0.0),
        )
    }
    let (drawn_f, drawn_p) = dagger_fist(Vec3::new(-0.1, 0.1, -1.0));
    let knee_l = (
        Vec3::new(-0.16, 0.66, -0.24),
        Vec3::new(0.0, -1.0, -0.3),
        Vec3::X,
    );
    let knee_r = (Vec3::new(0.22, 0.62, -0.12), drawn_f, drawn_p);
    // The dagger back into its sheath at the right hip, point down.
    let (sheath_f, sheath_p) = dagger_fist(Vec3::new(0.0, -1.0, 0.1));
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [
            Hand {
                own: Some(vec![
                    at(0.0, REST_L),
                    at(0.12, REST_L),
                    at(1.95, knee_l),
                    at(2.1, knee_l),
                    at(secs, REST_L),
                ]),
                grip: Some(mouth),
                hold: vec![(0.12, 0.0), (0.32, 1.0), (1.75, 1.0), (1.95, 0.0)],
                elbow: Vec3::new(-1.0, -0.4, 0.2),
            },
            Hand {
                own: Some(vec![
                    at(0.0, REST_R),
                    hand(0.38, Vec3::new(0.26, 1.0, 0.1), drawn_f, drawn_p),
                    hand(1.35, Vec3::new(0.27, 0.95, -0.02), drawn_f, drawn_p),
                    (2.1, knee_r.0, knee_r.1, knee_r.2),
                    hand(
                        DAGGER_SHEATHED_AT,
                        Vec3::new(0.2, 1.0, 0.06),
                        sheath_f,
                        sheath_p,
                    ),
                    at(secs, REST_R),
                ]),
                grip: Some(ribs),
                hold: vec![
                    (0.42, 0.0),
                    (STAB_AT, 1.0),
                    (1.12, 1.0),
                    (1.32, 0.0),
                    (1.42, 0.0),
                    (1.6, 1.0),
                    (1.92, 1.0),
                    (2.1, 0.0),
                ],
                elbow: Vec3::new(0.8, -0.6, 0.4),
            },
        ],
        victim_hands: [
            Hand {
                grip: Some(at_mouth_arm),
                hold: vec![(0.18, 0.0), (0.38, 1.0), (1.05, 1.0), (1.3, 0.0)],
                elbow: Vec3::new(-1.0, -0.8, 0.0),
                ..Hand::free()
            },
            Hand {
                grip: Some(at_knife_arm),
                hold: vec![(0.62, 0.0), (0.8, 1.0), (1.05, 1.0), (1.28, 0.0)],
                elbow: Vec3::new(0.5, -1.0, 0.3),
                ..Hand::free()
            },
        ],
        attacker_floor: vec![(1.45, 0.0), (1.6, 1.0), (2.1, 1.0), (2.25, 0.0)],
        victim_floor: vec![(1.5, 0.0), (1.65, 1.0)],
        events: vec![(STAB_AT, "stab"), (LETHAL_DOWN_AT, "lethal_down")],
        victim_at: BEHIND,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, secs: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(secs, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    /// Both bodies at `t`, the victim moved into the attacker's frame.
    fn both(s: &Skeleton, kind: Takedown, t: f32) -> (Vec<Xf>, Vec<Xf>) {
        let a = posed(s, &clip(s, kind.attacker_clip()), t);
        let v = moved(posed(s, &clip(s, kind.victim_clip()), t), -TAKEDOWN_BEHIND);
        (a, v)
    }

    fn at(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        m[s.bone(bone)].t
    }

    /// The shortest way from `p` to the segment `a`..`b`.
    fn to_segment(p: Vec3, a: Vec3, b: Vec3) -> f32 {
        let ab = b - a;
        let u = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        p.distance(a + ab * u)
    }

    #[test]
    fn the_arm_round_the_throat_the_fist_on_the_skull_the_blade_in_the_ribs() {
        let s = super::super::skeleton();
        // Choke: the right forearm against the throat and the heads apart while it squeezes.
        for t in [0.5, 1.0, 1.6, 2.2, 2.8] {
            let (a, v) = both(&s, Takedown::Choke, t);
            let throat = on(&s, &v, "neck", Vec3::new(0.0, 0.05, -0.06));
            let (elbow, wrist) = (at(&s, &a, "lower_arm_r"), at(&s, &a, "hand_r"));
            let d = to_segment(throat, elbow, wrist);
            assert!(d < 0.07, "choke forearm {d} from the throat at {t}");
            // Across the front of the neck, not through it.
            let neck = on(&s, &v, "neck", Vec3::new(0.0, 0.05, 0.0));
            let inside = to_segment(neck, elbow, wrist);
            assert!(inside > 0.05, "choke forearm {inside} into the neck at {t}");
            let heads = at(&s, &a, "head").distance(at(&s, &v, "head"));
            assert!(heads > 0.16, "choke heads {heads} apart at {t}");
            let back =
                at(&s, &a, "hand_l").distance(on(&s, &v, "head", Vec3::new(-0.02, -0.02, 0.13)));
            assert!(back < 0.05, "choke left hand {back} off the head at {t}");
        }
        // Knockout: the fist on the back of the head as it lands.
        let (a, v) = both(&s, Takedown::Knockout, KO_HIT_AT);
        let fist = at(&s, &a, "hand_r");
        let skull = on(&s, &v, "head", Vec3::new(0.0, 0.1, 0.1));
        assert!(fist.distance(skull) < 0.12, "ko fist {fist} skull {skull}");
        // Lethal: the blade's point inside the trunk, the hand over the mouth.
        for t in [STAB_AT, 0.9] {
            let (a, v) = both(&s, Takedown::Lethal, t);
            let h = a[s.bone("hand_r")];
            let tip = h.t + h.r * Vec3::new(0.0, -0.085, -(DAGGER_BLADE + 0.03));
            let spine = on(&s, &v, "spine", Vec3::ZERO);
            let local = (v[s.bone("spine")].r * s.rest_model[s.bone("spine")].r.inverse())
                .inverse()
                * (tip - spine);
            assert!(
                local.x.abs() < 0.14 && local.z.abs() < 0.11 && local.y.abs() < 0.2,
                "lethal tip {local} from the spine at {t}"
            );
            let heads = at(&s, &a, "head").distance(at(&s, &v, "head"));
            assert!(heads > 0.17, "lethal heads {heads} apart at {t}");
            let mouth =
                at(&s, &a, "hand_l").distance(on(&s, &v, "head", Vec3::new(-0.04, 0.02, -0.17)));
            assert!(mouth < 0.05, "lethal hand {mouth} off the mouth at {t}");
        }
    }

    #[test]
    fn down_on_the_floor_in_the_lying_pose() {
        let s = super::super::skeleton();
        for kind in Takedown::ALL {
            let end = posed(&s, &clip(&s, kind.victim_clip()), kind.secs());
            let lie = posed(&s, &clip(&s, kind.lying_clip()), 0.0);
            for b in ["hips", "head", "hand_l", "hand_r", "foot_l", "foot_r"] {
                let (p, q) = (at(&s, &end, b), at(&s, &lie, b));
                assert!(p.distance(q) < 0.02, "{kind:?} {b} {p} vs {q}");
                assert!(p.y < 0.36, "{kind:?} {b} off the floor at {p}");
            }
            // Clear of the attacker standing behind.
            let a = posed(&s, &clip(&s, kind.attacker_clip()), kind.secs());
            let v = moved(end, -TAKEDOWN_BEHIND);
            for b in ["foot_l", "foot_r"] {
                let foot = at(&s, &a, b);
                for vb in [
                    "hips",
                    "head",
                    "foot_l",
                    "foot_r",
                    "lower_leg_l",
                    "lower_leg_r",
                ] {
                    let d = foot.distance(at(&s, &v, vb));
                    assert!(d > 0.12, "{kind:?} attacker {b} {d} from the victim's {vb}");
                }
            }
        }
    }
}
