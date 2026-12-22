//! Takedowns that go wrong, and takedowns on sleepers ([`crate::takedown`] plays the
//! attacker's side): paired clips made like [`super::takedown`]'s, each hand solved onto the
//! other body as it is posed.
//!
//! * **Missed** (the pair stands as for a takedown from behind, [`TAKEDOWN_BEHIND`] apart):
//!   - `takedown_choke_broken` ([`CHOKE_BROKEN_SECS`]) on the attacker with `broke_choke` on
//!     the victim: the forearm round the throat, the victim tucks its chin, hauls the arm down
//!     and drives its right elbow back into the attacker's belly (event `elbowed` at
//!     [`ELBOWED_AT`]), ducks out (event `broke_free` at [`CHOKE_BROKE_FREE_AT`]), steps away
//!     and turns to face it, fists up. The attacker doubles over, staggers back, straightens.
//!   - `takedown_knife_twisted` ([`KNIFE_TWISTED_SECS`]) with `twisted_knife_away`: the hand
//!     over the mouth, the dagger coming round; the victim catches the knife wrist in both
//!     hands short of its ribs, twists it out until the dagger drops (event `dagger_dropped`
//!     at [`DAGGER_DROPPED_AT`]: the game drops one from the attacker's right fist), shoves
//!     free (event `broke_free` at [`KNIFE_BROKE_FREE_AT`]) and turns to face it.
//!   - The victim ends [`ESCAPED_TO`] from where it stood, turned round ([`ESCAPED_TURN`]
//!     degrees): when its clip ends the game moves its root there (its graph goes back to
//!     moving on the same frame). The attacker ends standing where it began.
//! * **Sleepers** (the victim `asleep` on its back in bed; the attacker stands at
//!   [`SLEEPER_FROM`] in the sleeper's frame, turned [`SLEEPER_TURN`], facing the bed):
//!   - `takedown_smother` ([`SMOTHER_SECS`]) with `smothered`: bent over the bed, the left
//!     hand clamped over the mouth and the right on the chest; the sleeper wakes, claws at the
//!     arm and kicks, weakens and goes limp (event `smother_limp` at [`SMOTHER_LIMP_AT`]),
//!     then lies [`OUT_COLD_IN_BED`], breathing, until `sleep` goes down or the game triggers
//!     [`WOKE_IN_BED`]: then it gets out of bed as a sleeper does.
//!   - `takedown_sleeper_lethal` ([`SLEEPER_LETHAL_SECS`]) with `stabbed_asleep`: the hand
//!     over the mouth, the dagger driven down into the chest (event `stab` at
//!     [`SLEEPER_STAB_AT`]); the body jerks, grabs at the arm, sags and lies [`DEAD_IN_BED`];
//!     the dagger is drawn out and sheathed ([`SLEEPER_SHEATHED_AT`]).
//! * Character frame, a 1.8 m body (the game scales positions by height / 1.8).

use super::chores::{ASLEEP, GET_OUT_OF_BED, MATTRESS_HEIGHT, SLEEP};
use super::market::{REST_L, REST_R, Waypoint, at};
use super::takedown::{BEHIND, Hand, Pair, STAB_LINE, along, braced, hand, on, pair_clips, turned};
use super::*;

pub const TAKEDOWN_CHOKE_BROKEN: &str = "takedown_choke_broken";
pub const BROKE_CHOKE: &str = "broke_choke";
pub const CHOKE_BROKEN_SECS: f32 = 2.8;
pub const ELBOWED_AT: f32 = 1.15;
pub const CHOKE_BROKE_FREE_AT: f32 = 1.5;

pub const TAKEDOWN_KNIFE_TWISTED: &str = "takedown_knife_twisted";
pub const TWISTED_KNIFE_AWAY: &str = "twisted_knife_away";
pub const KNIFE_TWISTED_SECS: f32 = 2.8;
pub const DAGGER_DROPPED_AT: f32 = 1.05;
pub const KNIFE_BROKE_FREE_AT: f32 = 1.35;

/// Where an escaped victim ends, from where it stood (m, its frame), and how far it has
/// turned (degrees, to face the attacker).
pub const ESCAPED_TO: Vec3 = Vec3::new(0.0, 0.0, -0.8);
pub const ESCAPED_TURN: f32 = 180.0;

pub const TAKEDOWN_SMOTHER: &str = "takedown_smother";
pub const SMOTHERED: &str = "smothered";
pub const SMOTHER_SECS: f32 = 4.0;
pub const SMOTHER_LIMP_AT: f32 = 2.9;
pub const OUT_COLD_IN_BED: &str = "out_cold_in_bed";
/// The game's: wakes one lying in bed, asleep or out cold, and gets them up (as `sleep` going
/// down does).
pub const WOKE_IN_BED: &str = "woke_in_bed";

pub const TAKEDOWN_SLEEPER_LETHAL: &str = "takedown_sleeper_lethal";
pub const STABBED_ASLEEP: &str = "stabbed_asleep";
pub const SLEEPER_LETHAL_SECS: f32 = 3.2;
pub const SLEEPER_STAB_AT: f32 = 0.75;
pub const SLEEPER_SHEATHED_AT: f32 = 2.75;
pub const DEAD_IN_BED: &str = "dead_in_bed";

/// Where the attacker stands for a sleeper (the sleeper's frame: its head toward +Z, its
/// hips over the bed's spot), and how it is turned from the sleeper (degrees about up, +
/// to the left): beside the bed at the shoulders, facing it.
pub const SLEEPER_FROM: Vec3 = Vec3::new(0.62, 0.0, 0.42);
pub const SLEEPER_TURN: f32 = 90.0;

/// The pairs here: (attacker clip, victim clip, length).
pub const PAIRS: [(&str, &str, f32); 4] = [
    (TAKEDOWN_CHOKE_BROKEN, BROKE_CHOKE, CHOKE_BROKEN_SECS),
    (
        TAKEDOWN_KNIFE_TWISTED,
        TWISTED_KNIFE_AWAY,
        KNIFE_TWISTED_SECS,
    ),
    (TAKEDOWN_SMOTHER, SMOTHERED, SMOTHER_SECS),
    (TAKEDOWN_SLEEPER_LETHAL, STABBED_ASLEEP, SLEEPER_LETHAL_SECS),
];

/// The victim's root in the attacker's frame, for a sleeper.
fn sleeper_at() -> (f32, Vec3) {
    let r = Quat::from_rotation_y(-SLEEPER_TURN.to_radians());
    (-SLEEPER_TURN, r * -SLEEPER_FROM)
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// Fists up before the face, the elbows in.
const GUARD: Arm = Arm {
    flex: 48.0,
    twist: 10.0,
    abduct: 12.0,
    elbow: 112.0,
    wrist: 0.0,
    protract: 6.0,
    elevate: 4.0,
};

/// A hand of a body standing turned `yaw` (degrees) about up at `hips`, in the model frame:
/// `h` as given for one standing at the origin (wrist, fingers, palm), turned and moved.
fn turned_hand(t: f32, yaw: f32, hips: Vec3, h: (Vec3, Vec3, Vec3)) -> Waypoint {
    let r = Quat::from_rotation_y(yaw.to_radians());
    (
        t,
        r * h.0 + Vec3::new(hips.x, 0.0, hips.z),
        r * h.1,
        r * h.2,
    )
}

/// A fist up before the chin in a guard (`side` 0 left, 1 right), its body turned `yaw`
/// with its hips at `hips`.
fn guard(t: f32, side: usize, yaw: f32, hips: Vec3) -> Waypoint {
    let x = if side == 0 { -1.0 } else { 1.0 };
    turned_hand(
        t,
        yaw,
        hips,
        (
            Vec3::new(0.15 * x, hips.y + 0.4, -0.27),
            Vec3::new(-0.15 * x, 0.8, -0.5),
            Vec3::new(-0.9 * x, 0.0, 0.2),
        ),
    )
}

/// A hand hanging at its side, its body turned `yaw` and moved to `hips`.
fn rest(t: f32, side: usize, yaw: f32, hips: Vec3) -> Waypoint {
    turned_hand(t, yaw, hips, if side == 0 { REST_L } else { REST_R })
}

/// The blade's line and a fist driving it: the thumb (and the blade) along it.
fn dagger_fist(d: Vec3) -> (Vec3, Vec3) {
    let d = d.normalize();
    let palm = (Vec3::NEG_X - d * d.dot(Vec3::NEG_X)).normalize();
    (palm.cross(d), palm)
}

// --------------------------------------------------------------------- grips on bodies

/// The right forearm round the throat, the hand at the left side of the neck.
fn throat(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, v, "neck", Vec3::new(-0.09, 0.05, -0.03)),
        turned(s, v, "neck", Vec3::new(-0.2, 0.0, 1.0)),
        turned(s, v, "neck", Vec3::new(1.0, 0.0, 0.2)),
    )
}

fn behind_head(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, v, "head", Vec3::new(-0.02, -0.02, 0.13)),
        turned(s, v, "head", Vec3::new(0.1, 1.0, 0.1)),
        turned(s, v, "head", Vec3::NEG_Z),
    )
}

/// The left hand clamped over the mouth, the fingers across it.
fn mouth(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, v, "head", Vec3::new(-0.04, 0.02, -0.17)),
        turned(s, v, "head", Vec3::new(1.0, 0.0, 0.45)),
        turned(s, v, "head", Vec3::new(0.0, 0.0, 1.0)),
    )
}

/// Both of the victim's hands hauling down on the forearm round its throat.
fn haul_arm(s: &Skeleton, a: &[Xf], t: f32, u: f32) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    let tug = (t * 8.0 + u * 3.0).sin() * 0.012;
    (
        along(s, a, "lower_arm_r", "hand_r", u) + Vec3::new(0.0, -0.05 + tug, -0.05) * k,
        Vec3::new(0.0, 1.0, 0.4),
        Vec3::new(0.0, -0.4, 1.0),
    )
}

fn haul_l(s: &Skeleton, a: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    haul_arm(s, a, t, 0.7)
}

fn haul_r(s: &Skeleton, a: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
    haul_arm(s, a, t, 0.3)
}

/// The victim's hands round the attacker's knife wrist: the right from outside, the left
/// across from inside.
fn wrist_r(s: &Skeleton, a: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    (
        along(s, a, "lower_arm_r", "hand_r", 0.8) + Vec3::new(0.05, 0.04, 0.0) * k,
        Vec3::new(-0.3, -0.6, 0.7),
        Vec3::new(-1.0, 0.0, 0.0),
    )
}

fn wrist_l(s: &Skeleton, a: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    (
        along(s, a, "lower_arm_r", "hand_r", 0.55) + Vec3::new(-0.04, 0.04, 0.0) * k,
        Vec3::new(0.4, -0.6, 0.6),
        Vec3::new(1.0, 0.0, 0.0),
    )
}

/// The left hand at the forearm over the mouth.
fn at_mouth_arm(s: &Skeleton, a: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    (
        along(s, a, "lower_arm_l", "hand_l", 0.3) + Vec3::new(0.0, -0.05, -0.04) * k,
        Vec3::new(0.3, 1.0, 0.3),
        Vec3::new(0.0, -0.3, 1.0),
    )
}

// ----------------------------------------------------------------------- choke broken

fn choke_broken() -> Pair {
    let secs = CHOKE_BROKEN_SECS;
    let ph = |t: f32| t / secs;
    let feet = [
        Some(Vec3::new(-0.12, 0.08, -0.14)),
        Some(Vec3::new(0.12, 0.08, -0.08)),
    ];
    let held = |t: f32, hips: Vec3, pitch: f32, spine: [f32; 4], feet: [Option<Vec3>; 2]| Key {
        at: ph(t),
        hips,
        pitch,
        spine,
        leg: [[-4.0, 4.0, 24.0, 8.0], [-2.0, 4.0, 20.0, 6.0]],
        plant: [None, None, feet[0], feet[1]],
        effort: 1.0,
        ..Key::STAND
    };
    let victim = vec![
        stand(0.0),
        held(
            0.45,
            Vec3::new(0.0, 0.92, 0.05),
            6.0,
            [3.0, 3.0, -6.0, -6.0],
            feet,
        ),
        // The chin tucked, the arm hauled down, the weight dropped.
        held(
            0.95,
            Vec3::new(0.02, 0.84, 0.02),
            0.0,
            [-6.0, -6.0, -12.0, -16.0],
            feet,
        ),
        // The right elbow driven back: turned a little right into it.
        Key {
            yaw: -16.0,
            roll: 4.0,
            ..held(
                ELBOWED_AT,
                Vec3::new(0.04, 0.84, 0.02),
                -4.0,
                [-6.0, -6.0, -8.0, -14.0],
                feet,
            )
        },
        // Ducking out forward under the arm.
        Key {
            yaw: 10.0,
            ..held(
                CHOKE_BROKE_FREE_AT,
                Vec3::new(-0.06, 0.82, -0.3),
                -24.0,
                [-10.0, -10.0, -10.0, -12.0],
                [Some(Vec3::new(-0.16, 0.08, -0.48)), feet[1]],
            )
        },
        Key {
            at: ph(1.9),
            hips: Vec3::new(-0.06, 0.9, -0.62),
            pitch: -8.0,
            yaw: 90.0,
            arm: [GUARD; 2],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.12, 0.08, -0.58)),
                Some(Vec3::new(0.06, 0.08, -0.84)),
            ],
            effort: 0.8,
            ..Key::STAND
        },
        // Round to face the attacker, fists up.
        Key {
            at: ph(2.4),
            hips: Vec3::new(0.0, 0.94, -0.8),
            pitch: -6.0,
            yaw: ESCAPED_TURN,
            spine: [-2.0, -2.0, -2.0, -4.0],
            arm: [GUARD; 2],
            leg: [[14.0, 6.0, 24.0, 6.0], [10.0, 6.0, 20.0, 6.0]],
            plant: [
                None,
                None,
                Some(Vec3::new(0.13, 0.08, -0.68)),
                Some(Vec3::new(-0.13, 0.08, -0.9)),
            ],
            effort: 0.7,
            ..Key::STAND
        },
        Key {
            at: 1.0,
            hips: Vec3::new(0.0, HIPS_HEIGHT, -0.8),
            yaw: ESCAPED_TURN,
            plant: [
                None,
                None,
                Some(Vec3::new(0.11, 0.08, -0.8)),
                Some(Vec3::new(-0.11, 0.08, -0.8)),
            ],
            ..Key::STAND
        },
    ];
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
    // Doubled over the blow, then a step back.
    let winded = |t: f32, over: f32, back: f32| Key {
        yaw: 18.0 * (1.0 - back),
        spine: [-6.0 * over, -8.0 * over, -10.0 * over, -6.0 * over],
        ..braced(
            ph(t),
            Vec3::new(0.06, 0.9 - 0.06 * over, 0.02 + 0.14 * back),
            -6.0 - 24.0 * over,
            0.0,
            [
                Vec3::new(-0.16, 0.08, -0.12 + 0.2 * back),
                Vec3::new(0.2, 0.08, 0.16 + 0.12 * back),
            ],
            0.6,
        )
    };
    let attacker = vec![
        stand(0.0),
        wide(0.3, Vec3::new(0.09, 0.92, -0.06), -8.0, 0.8),
        wide(0.95, Vec3::new(0.09, 0.87, -0.05), -6.0, 1.0),
        wide(ELBOWED_AT - 0.03, Vec3::new(0.09, 0.86, -0.05), -6.0, 1.0),
        winded(1.35, 1.0, 0.3),
        winded(1.85, 0.8, 1.0),
        winded(2.3, 0.3, 0.6),
        stand(1.0),
    ];
    // The victim's fists up as it ducks out, steps away and turns (with its keys), down
    // again at the end where it stands turned round.
    let choke_guard = |side: usize, before: Waypoint| {
        let mut path = vec![at(0.0, if side == 0 { REST_L } else { REST_R })];
        if before.0 > 0.0 {
            path.push(before);
        }
        path.extend([
            guard(1.55, side, 10.0, Vec3::new(-0.06, 0.82, -0.3)),
            guard(1.9, side, 90.0, Vec3::new(-0.06, 0.9, -0.62)),
            guard(2.4, side, ESCAPED_TURN, Vec3::new(0.0, 0.94, -0.8)),
            guard(2.55, side, ESCAPED_TURN, Vec3::new(0.0, 0.94, -0.8)),
            rest(secs, side, ESCAPED_TURN, Vec3::new(0.0, HIPS_HEIGHT, -0.8)),
        ]);
        path
    };
    // Clutching the belly where the elbow went in.
    let belly_l = (
        Vec3::new(0.0, 1.0, -0.16),
        Vec3::new(1.0, -0.2, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
    );
    let belly_r = (
        Vec3::new(0.12, 0.94, -0.14),
        Vec3::new(-1.0, -0.3, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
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
                    at(1.2, REST_L),
                    at(1.45, belly_l),
                    at(2.0, belly_l),
                    at(secs, REST_L),
                ]),
                grip: Some(behind_head),
                hold: vec![(0.15, 0.0), (0.45, 1.0), (0.95, 1.0), (1.2, 0.0)],
                elbow: Vec3::new(-1.0, -0.6, 0.2),
            },
            Hand {
                own: Some(vec![
                    at(0.0, REST_R),
                    at(0.05, REST_R),
                    at(1.3, REST_R),
                    at(1.5, belly_r),
                    at(2.0, belly_r),
                    at(secs, REST_R),
                ]),
                grip: Some(throat),
                hold: vec![(0.05, 0.0), (0.35, 1.0), (ELBOWED_AT, 1.0), (1.4, 0.0)],
                elbow: Vec3::new(0.2, -0.3, -1.0),
            },
        ],
        victim_hands: [
            Hand {
                own: Some(choke_guard(0, at(0.0, REST_L))),
                grip: Some(haul_l),
                hold: vec![(0.15, 0.0), (0.4, 1.0), (1.35, 1.0), (1.6, 0.0)],
                elbow: Vec3::new(-1.0, -1.0, 0.0),
            },
            Hand {
                // Off the arm to drive the elbow back, then the guard.
                own: Some(choke_guard(
                    1,
                    hand(
                        ELBOWED_AT,
                        Vec3::new(0.2, 1.08, -0.06),
                        Vec3::new(-0.6, 0.2, -0.6),
                        Vec3::new(-0.2, -1.0, 0.0),
                    ),
                )),
                grip: Some(haul_r),
                hold: vec![(0.2, 0.0), (0.45, 1.0), (0.95, 1.0), (1.1, 0.0)],
                elbow: Vec3::new(0.5, -0.2, 1.0),
            },
        ],
        attacker_floor: vec![],
        victim_floor: vec![],
        events: vec![(ELBOWED_AT, "elbowed"), (CHOKE_BROKE_FREE_AT, "broke_free")],
        victim_at: BEHIND,
    }
}

// ----------------------------------------------------------------------- knife twisted

fn knife_twisted() -> Pair {
    let secs = KNIFE_TWISTED_SECS;
    let ph = |t: f32| t / secs;
    let planted = [
        Some(Vec3::new(-0.11, 0.08, -0.04)),
        Some(Vec3::new(0.11, 0.08, -0.02)),
    ];
    let victim = vec![
        stand(0.0),
        Key {
            at: ph(0.35),
            hips: Vec3::new(0.0, 0.96, 0.03),
            pitch: 4.0,
            spine: [2.0, 2.0, 4.0, 6.0],
            plant: [None, None, planted[0], planted[1]],
            effort: 0.8,
            ..Key::STAND
        },
        // Hunched over the knife arm, catching it.
        Key {
            at: ph(0.6),
            hips: Vec3::new(0.02, 0.9, 0.02),
            pitch: -6.0,
            yaw: -8.0,
            spine: [-4.0, -6.0, -6.0, -4.0],
            leg: [[8.0, 4.0, 22.0, 6.0]; 2],
            plant: [None, None, planted[0], planted[1]],
            effort: 1.0,
            ..Key::STAND
        },
        // Twisting it out to the right.
        Key {
            at: ph(DAGGER_DROPPED_AT),
            hips: Vec3::new(0.06, 0.88, -0.02),
            pitch: -10.0,
            yaw: -30.0,
            roll: 6.0,
            spine: [-4.0, -6.0, -10.0, -6.0],
            leg: [[12.0, 4.0, 28.0, 6.0]; 2],
            plant: [None, None, Some(Vec3::new(-0.14, 0.08, -0.12)), planted[1]],
            effort: 1.0,
            ..Key::STAND
        },
        // Shoved free, stepping away.
        Key {
            at: ph(KNIFE_BROKE_FREE_AT),
            hips: Vec3::new(0.0, 0.9, -0.32),
            pitch: -14.0,
            yaw: -50.0,
            spine: [-6.0, -6.0, -6.0, -6.0],
            arm: [GUARD; 2],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.16, 0.08, -0.46)),
                Some(Vec3::new(0.12, 0.08, -0.12)),
            ],
            effort: 0.9,
            ..Key::STAND
        },
        Key {
            at: ph(1.85),
            hips: Vec3::new(0.04, 0.92, -0.66),
            pitch: -6.0,
            yaw: -110.0,
            arm: [GUARD; 2],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.08, 0.08, -0.62)),
                Some(Vec3::new(0.16, 0.08, -0.8)),
            ],
            effort: 0.8,
            ..Key::STAND
        },
        Key {
            at: ph(2.35),
            hips: Vec3::new(0.0, 0.94, -0.8),
            pitch: -6.0,
            yaw: -ESCAPED_TURN,
            spine: [-2.0, -2.0, -2.0, -4.0],
            arm: [GUARD; 2],
            leg: [[14.0, 6.0, 24.0, 6.0], [10.0, 6.0, 20.0, 6.0]],
            plant: [
                None,
                None,
                Some(Vec3::new(0.13, 0.08, -0.68)),
                Some(Vec3::new(-0.13, 0.08, -0.9)),
            ],
            effort: 0.7,
            ..Key::STAND
        },
        Key {
            at: 1.0,
            hips: Vec3::new(0.0, HIPS_HEIGHT, -0.8),
            yaw: -ESCAPED_TURN,
            plant: [
                None,
                None,
                Some(Vec3::new(0.11, 0.08, -0.8)),
                Some(Vec3::new(-0.11, 0.08, -0.8)),
            ],
            ..Key::STAND
        },
    ];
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
    // Shoved back off balance, then a step to catch itself.
    let shoved = |t: f32, back: f32| Key {
        yaw: -12.0 * (1.0 - back),
        ..braced(
            ph(t),
            Vec3::new(0.06, 0.9, -0.1 + 0.26 * back),
            -2.0 + 6.0 * back,
            -4.0,
            [
                Vec3::new(-0.14, 0.08, -0.24 + 0.3 * back),
                Vec3::new(0.24, 0.08, 0.1 + 0.2 * back),
            ],
            0.7,
        )
    };
    let attacker = vec![
        stand(0.0),
        wide(0.3, Vec3::new(0.1, 0.93, -0.15), -6.0, 0.8),
        wide(0.6, Vec3::new(0.11, 0.9, -0.14), -4.0, 1.0),
        wide(DAGGER_DROPPED_AT, Vec3::new(0.1, 0.9, -0.12), -2.0, 1.0),
        shoved(1.5, 0.6),
        shoved(1.9, 1.0),
        shoved(2.3, 0.5),
        stand(1.0),
    ];
    // The knife coming round for the ribs, caught short of them and twisted out and up to
    // the right, the palm turned up, until it drops.
    fn knife(s: &Skeleton, v: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
        let k = body_scale(s);
        let d = turned(s, v, "spine", STAB_LINE).normalize();
        let tip = on(s, v, "spine", Vec3::new(0.07, 0.14, -0.02));
        let (fingers, palm) = dagger_fist(d);
        let short = tip - (d * (DAGGER_BLADE + 0.17) + fingers * 0.085) * k;
        let u = ((t - 0.6) / (DAGGER_DROPPED_AT - 0.6)).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u);
        let out = on(s, v, "spine", Vec3::new(0.34, 0.22, 0.06));
        let twisted_f = turned(s, v, "spine", Vec3::new(0.6, 0.6, -0.5)).normalize();
        let twisted_p = turned(s, v, "spine", Vec3::new(-0.2, 0.5, 0.8)).normalize();
        (
            short.lerp(out, u),
            fingers.lerp(twisted_f, u).normalize(),
            palm.lerp(twisted_p, u).normalize(),
        )
    }
    // The victim's fists up once free, through the turn, down again at the end.
    let knife_guard = |side: usize| {
        vec![
            at(0.0, if side == 0 { REST_L } else { REST_R }),
            guard(KNIFE_BROKE_FREE_AT, side, -50.0, Vec3::new(0.0, 0.9, -0.32)),
            guard(1.85, side, -110.0, Vec3::new(0.04, 0.92, -0.66)),
            guard(2.35, side, -ESCAPED_TURN, Vec3::new(0.0, 0.94, -0.8)),
            guard(2.55, side, -ESCAPED_TURN, Vec3::new(0.0, 0.94, -0.8)),
            rest(secs, side, -ESCAPED_TURN, Vec3::new(0.0, HIPS_HEIGHT, -0.8)),
        ]
    };
    let (drawn_f, drawn_p) = dagger_fist(Vec3::new(-0.1, 0.1, -1.0));
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [
            Hand {
                own: Some(vec![
                    at(0.0, REST_L),
                    at(0.12, REST_L),
                    at(1.5, REST_L),
                    at(secs, REST_L),
                ]),
                grip: Some(mouth),
                hold: vec![(0.12, 0.0), (0.32, 1.0), (1.0, 1.0), (1.25, 0.0)],
                elbow: Vec3::new(-1.0, -0.4, 0.2),
            },
            Hand {
                own: Some(vec![
                    at(0.0, REST_R),
                    hand(0.38, Vec3::new(0.26, 1.0, 0.1), drawn_f, drawn_p),
                    at(1.7, REST_R),
                    at(secs, REST_R),
                ]),
                grip: Some(knife),
                hold: vec![(0.4, 0.0), (0.55, 1.0), (1.2, 1.0), (1.45, 0.0)],
                elbow: Vec3::new(0.8, -0.6, 0.4),
            },
        ],
        victim_hands: [
            Hand {
                own: Some(knife_guard(0)),
                grip: Some(wrist_l),
                hold: vec![(0.35, 0.0), (0.55, 1.0), (1.2, 1.0), (1.4, 0.0)],
                elbow: Vec3::new(-0.6, -1.0, 0.2),
            },
            Hand {
                own: Some(knife_guard(1)),
                grip: Some(wrist_r),
                hold: vec![(0.3, 0.0), (0.5, 1.0), (1.25, 1.0), (1.45, 0.0)],
                elbow: Vec3::new(1.0, -0.8, 0.0),
            },
        ],
        attacker_floor: vec![],
        victim_floor: vec![],
        events: vec![
            (DAGGER_DROPPED_AT, "dagger_dropped"),
            (KNIFE_BROKE_FREE_AT, "broke_free"),
        ],
        victim_at: BEHIND,
    }
}

// --------------------------------------------------------------------------- sleepers

/// Asleep on its back in bed (as `asleep` lies), `wake` (0..1) stirring it: the knees
/// coming up, the back arching, `kick` (−1..1) one leg or the other.
pub(super) fn in_bed(at: f32, wake: f32, kick: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, MATTRESS_HEIGHT + 0.1 + 0.03 * wake, 0.0),
        pitch: 90.0 - 6.0 * wake,
        roll: 4.0 * kick * wake,
        spine: [
            1.0 + 6.0 * wake,
            4.0 * wake,
            -14.0 + 4.0 * wake,
            -10.0 + 8.0 * wake,
        ],
        arm: [Arm {
            flex: -2.0,
            twist: -10.0,
            abduct: -22.0,
            elbow: 8.0,
            wrist: 0.0,
            protract: 0.0,
            elevate: 0.0,
        }; 2],
        leg: [
            [
                4.0 + 40.0 * wake * (0.5 + 0.5 * kick),
                5.0,
                8.0 + 70.0 * wake * (0.5 + 0.5 * kick),
                -30.0,
            ],
            [
                2.0 + 40.0 * wake * (0.5 - 0.5 * kick),
                7.0,
                12.0 + 70.0 * wake * (0.5 - 0.5 * kick),
                -30.0,
            ],
        ],
        plant: [None; 4],
        knee: [Vec3::Y; 2],
        effort: wake,
        ..Key::STAND
    }
}

/// Limp in bed: the arms fallen anyhow, the head turned aside.
fn limp_in_bed(at: f32) -> Key {
    Key {
        spine: [1.0, 0.0, -16.0, -6.0],
        arm: [
            Arm {
                flex: -6.0,
                abduct: -40.0,
                elbow: 12.0,
                ..Arm::HANG
            },
            Arm {
                flex: -8.0,
                abduct: -14.0,
                elbow: 8.0,
                ..Arm::HANG
            },
        ],
        leg: [[8.0, 8.0, 14.0, -30.0], [4.0, 10.0, 10.0, -30.0]],
        ..in_bed(at, 0.0, 0.0)
    }
}

/// Bent over the bed from beside it, pressing down by `press` (0..1).
fn over_bed(at: f32, press: f32, effort: f32) -> Key {
    Key {
        yaw: 6.0,
        spine: [-8.0, -8.0, -10.0, -10.0 - 4.0 * press],
        ..braced(
            at,
            Vec3::new(0.02, 0.86 - 0.04 * press, 0.12 + 0.02 * press),
            -40.0 - 6.0 * press,
            -4.0,
            [Vec3::new(-0.16, 0.08, -0.06), Vec3::new(0.16, 0.08, 0.1)],
            effort,
        )
    }
}

fn chest(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    (
        on(s, v, "chest", Vec3::new(0.06, 0.02, -0.15)),
        turned(s, v, "chest", Vec3::new(-0.3, 1.0, 0.0)),
        turned(s, v, "chest", Vec3::new(0.0, 0.0, 1.0)),
    )
}

fn smother() -> Pair {
    let secs = SMOTHER_SECS;
    let ph = |t: f32| t / secs;
    let victim = vec![
        in_bed(0.0, 0.0, 0.0),
        in_bed(ph(0.35), 0.0, 0.0),
        in_bed(ph(0.65), 1.0, 1.0),
        in_bed(ph(1.0), 0.9, -1.0),
        in_bed(ph(1.4), 1.0, 0.8),
        in_bed(ph(1.8), 0.7, -0.8),
        in_bed(ph(2.2), 0.5, 0.5),
        in_bed(ph(2.6), 0.25, -0.3),
        limp_in_bed(ph(SMOTHER_LIMP_AT)),
        limp_in_bed(1.0),
    ];
    let attacker = vec![
        stand(0.0),
        over_bed(ph(0.3), 0.3, 0.8),
        over_bed(ph(1.0), 1.0, 1.0),
        over_bed(ph(2.2), 1.0, 1.0),
        over_bed(ph(3.2), 0.6, 0.6),
        over_bed(ph(3.45), 0.2, 0.4),
        stand(1.0),
    ];
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [
            Hand {
                own: Some(vec![at(0.0, REST_L), at(secs, REST_L)]),
                grip: Some(mouth),
                hold: vec![(0.05, 0.0), (0.32, 1.0), (3.25, 1.0), (3.6, 0.0)],
                elbow: Vec3::new(-0.6, -0.6, 0.4),
            },
            Hand {
                own: Some(vec![at(0.0, REST_R), at(secs, REST_R)]),
                grip: Some(chest),
                hold: vec![(0.15, 0.0), (0.45, 1.0), (3.2, 1.0), (3.55, 0.0)],
                elbow: Vec3::new(0.8, -0.4, 0.3),
            },
        ],
        victim_hands: [
            Hand {
                grip: Some(at_mouth_arm),
                hold: vec![(0.45, 0.0), (0.7, 1.0), (2.5, 1.0), (2.85, 0.0)],
                elbow: Vec3::new(-1.0, 0.0, 0.0),
                ..Hand::free()
            },
            Hand {
                grip: Some(|s: &Skeleton, a: &[Xf], _t: f32| {
                    let k = body_scale(s);
                    (
                        along(s, a, "lower_arm_l", "hand_l", 0.65) + Vec3::new(0.0, 0.05, 0.0) * k,
                        Vec3::new(-0.3, 1.0, 0.0),
                        Vec3::new(0.0, -0.3, 1.0),
                    )
                }),
                hold: vec![(0.55, 0.0), (0.8, 1.0), (2.3, 1.0), (2.75, 0.0)],
                elbow: Vec3::new(1.0, 0.0, 0.0),
                ..Hand::free()
            },
        ],
        attacker_floor: vec![],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(SMOTHER_LIMP_AT, "smother_limp")],
        victim_at: sleeper_at(),
    }
}

fn sleeper_lethal() -> Pair {
    let secs = SLEEPER_LETHAL_SECS;
    let ph = |t: f32| t / secs;
    let victim = vec![
        in_bed(0.0, 0.0, 0.0),
        in_bed(ph(0.5), 0.2, 0.0),
        in_bed(ph(SLEEPER_STAB_AT), 0.4, 0.3),
        // The jerk as the blade goes in.
        in_bed(ph(0.95), 1.0, 0.6),
        in_bed(ph(1.3), 0.6, -0.5),
        in_bed(ph(1.6), 0.25, 0.2),
        limp_in_bed(ph(1.9)),
        limp_in_bed(1.0),
    ];
    let attacker = vec![
        stand(0.0),
        over_bed(ph(0.3), 0.3, 0.8),
        over_bed(ph(SLEEPER_STAB_AT), 1.0, 1.0),
        over_bed(ph(1.6), 0.9, 0.9),
        over_bed(ph(2.1), 0.4, 0.5),
        stand(ph(2.6)),
        stand(1.0),
    ];
    // Down into the left of the chest, the blade along the line into it.
    fn heart(s: &Skeleton, v: &[Xf], t: f32) -> (Vec3, Vec3, Vec3) {
        let k = body_scale(s);
        let d = turned(s, v, "chest", Vec3::new(0.15, -0.1, 1.0)).normalize();
        let tip = on(s, v, "chest", Vec3::new(-0.06, 0.02, -0.02));
        let (fingers, palm) = dagger_fist(d);
        // In by the stab, out again from 1.8.
        let out = ((t - 1.8) / 0.3).clamp(0.0, 1.0) * 0.18;
        let wrist = tip - (d * (DAGGER_BLADE + 0.03 + out) + fingers * 0.085) * k;
        (wrist, fingers, palm)
    }
    let (drawn_f, drawn_p) = dagger_fist(Vec3::new(-0.3, -0.6, -0.7));
    let (sheath_f, sheath_p) = dagger_fist(Vec3::new(0.0, -1.0, 0.1));
    Pair {
        secs,
        attacker,
        victim,
        attacker_hands: [
            Hand {
                own: Some(vec![at(0.0, REST_L), at(secs, REST_L)]),
                grip: Some(mouth),
                hold: vec![(0.05, 0.0), (0.28, 1.0), (1.95, 1.0), (2.25, 0.0)],
                elbow: Vec3::new(-0.6, -0.6, 0.4),
            },
            Hand {
                own: Some(vec![
                    at(0.0, REST_R),
                    hand(0.4, Vec3::new(0.2, 1.15, -0.2), drawn_f, drawn_p),
                    hand(2.25, Vec3::new(0.2, 1.1, -0.25), drawn_f, drawn_p),
                    hand(
                        SLEEPER_SHEATHED_AT,
                        Vec3::new(0.2, 1.0, 0.06),
                        sheath_f,
                        sheath_p,
                    ),
                    at(secs, REST_R),
                ]),
                grip: Some(heart),
                hold: vec![
                    (0.45, 0.0),
                    (SLEEPER_STAB_AT, 1.0),
                    (2.05, 1.0),
                    (2.25, 0.0),
                ],
                elbow: Vec3::new(0.8, -0.2, 0.5),
            },
        ],
        victim_hands: [
            Hand::free(),
            Hand {
                grip: Some(|s: &Skeleton, a: &[Xf], _t: f32| {
                    let k = body_scale(s);
                    (
                        along(s, a, "lower_arm_r", "hand_r", 0.5) + Vec3::new(0.0, 0.04, 0.0) * k,
                        Vec3::new(-0.3, 1.0, 0.0),
                        Vec3::new(0.0, -0.3, 1.0),
                    )
                }),
                hold: vec![(0.8, 0.0), (1.0, 1.0), (1.45, 1.0), (1.8, 0.0)],
                elbow: Vec3::new(1.0, 0.0, 0.0),
                ..Hand::free()
            },
        ],
        attacker_floor: vec![],
        victim_floor: vec![(0.0, 1.0)],
        events: vec![(SLEEPER_STAB_AT, "stab")],
        victim_at: sleeper_at(),
    }
}

// ------------------------------------------------------------------------------ graph

fn pairs() -> [Pair; 4] {
    [choke_broken(), knife_twisted(), smother(), sleeper_lethal()]
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out: Vec<AnimationClip> = pairs()
        .iter()
        .zip(PAIRS)
        .flat_map(|(p, (a, v, _))| pair_clips(s, p, a, v))
        .collect();
    for (name, breathing) in [(OUT_COLD_IN_BED, true), (DEAD_IN_BED, false)] {
        let samples = if breathing { 41 } else { 2 };
        out.push(
            AnimationClip::from_fn(name, 4.0, samples, true, move |ph| {
                let mut k = limp_in_bed(0.0);
                if breathing {
                    let b = (1.0 - (ph * std::f32::consts::TAU).cos()) * 0.5;
                    k.spine[0] += 1.5 * b;
                    k.spine[1] += 2.0 * b;
                }
                Key::sample(s, &[k, Key { at: 1.0, ..k }], 0.0).1
            })
            .with_curve("floor", 2, |_| 1.0),
        );
    }
    out
}

/// The victims' graph states: each clip; the sleepers lying after, the escaped moving.
pub(super) fn states() -> Vec<StateDef> {
    let state = |name: &str, node: NodeDef| StateDef {
        name: name.into(),
        node,
        speed: 1.0,
        speed_param: None,
    };
    PAIRS
        .iter()
        .map(|&(_, v, _)| state(v, NodeDef::one_shot(v)))
        .chain([OUT_COLD_IN_BED, DEAD_IN_BED].map(|n| state(n, NodeDef::clip(n))))
        .collect()
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    let after = [MOVE_STATE, MOVE_STATE, OUT_COLD_IN_BED, DEAD_IN_BED];
    let woken = Condition::param(SLEEP, Cmp::Lt, 0.5);
    PAIRS
        .iter()
        .zip(after)
        .flat_map(|(&(_, v, _), then)| {
            [
                TransitionDef::new("*", v, Condition::trigger(v), 0.1),
                TransitionDef::new(v, then, Condition::Finished, 0.0),
            ]
        })
        .chain([
            // Out cold until the night ends, or until shaken awake: up as a sleeper gets up.
            TransitionDef::new(OUT_COLD_IN_BED, GET_OUT_OF_BED, woken, 0.5),
            TransitionDef::new(
                OUT_COLD_IN_BED,
                GET_OUT_OF_BED,
                Condition::trigger(WOKE_IN_BED),
                0.5,
            ),
            TransitionDef::new(ASLEEP, GET_OUT_OF_BED, Condition::trigger(WOKE_IN_BED), 0.4),
        ])
        .collect()
}

/// The graph's moving state, which an escaped victim goes back to.
const MOVE_STATE: &str = "move";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, name: &str, t: f32) -> Vec<Xf> {
        let clip = clips(s).into_iter().find(|c| c.name == name).unwrap();
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(&clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    fn fist(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        let h = m[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    /// The victim's model frames in the attacker's frame.
    fn in_attacker(s: &Skeleton, m: Vec<Xf>, at: (f32, Vec3)) -> Vec<Xf> {
        let r = Quat::from_rotation_y(at.0.to_radians());
        m.into_iter()
            .map(|x| Xf::from_tr(r * x.t + at.1 * body_scale(s), r * x.r))
            .collect()
    }

    #[test]
    fn the_holds_land_on_the_other_body() {
        let s = super::super::skeleton();
        // (attacker clip, victim clip, where the victim is, t, attacker hand, victim point)
        type Case<'a> = (&'a str, &'a str, (f32, Vec3), f32, &'a str, &'a str, Vec3);
        let cases: [Case; 5] = [
            (
                TAKEDOWN_CHOKE_BROKEN,
                BROKE_CHOKE,
                BEHIND,
                0.8,
                "hand_r",
                "neck",
                Vec3::new(-0.09, 0.05, -0.03),
            ),
            (
                TAKEDOWN_KNIFE_TWISTED,
                TWISTED_KNIFE_AWAY,
                BEHIND,
                0.7,
                "hand_l",
                "head",
                Vec3::new(-0.04, 0.02, -0.17),
            ),
            (
                TAKEDOWN_SMOTHER,
                SMOTHERED,
                sleeper_at(),
                1.5,
                "hand_l",
                "head",
                Vec3::new(-0.04, 0.02, -0.17),
            ),
            (
                TAKEDOWN_SMOTHER,
                SMOTHERED,
                sleeper_at(),
                1.5,
                "hand_r",
                "chest",
                Vec3::new(0.06, 0.02, -0.15),
            ),
            (
                TAKEDOWN_SLEEPER_LETHAL,
                STABBED_ASLEEP,
                sleeper_at(),
                1.2,
                "hand_l",
                "head",
                Vec3::new(-0.04, 0.02, -0.17),
            ),
        ];
        for (a, v, rel, t, side, bone, off) in cases {
            let att = posed(&s, a, t);
            let vic = in_attacker(&s, posed(&s, v, t), rel);
            let want = on(&s, &vic, bone, off);
            let got = att[s.bone(side)].t;
            // The wrist goal is the point less the fingers' reach: within a hand's length.
            let d = got.distance(want);
            assert!(d < 0.14, "{a} {side} {d} from the {bone}");
        }
        // The escaped victims end turned round at ESCAPED_TO, standing.
        for v in [BROKE_CHOKE, TWISTED_KNIFE_AWAY] {
            let end = posed(&s, v, CHOKE_BROKEN_SECS);
            let hips = end[s.bone("hips")].t;
            assert!(
                hips.distance(ESCAPED_TO + Vec3::Y * HIPS_HEIGHT) < 0.06,
                "{v} hips {hips}"
            );
            let fwd = end[s.bone("hips")].r * Vec3::NEG_Z;
            assert!(fwd.z > 0.9, "{v} faces {fwd}");
        }
        // The victim's hands on the knife wrist while it is twisted.
        let att = posed(&s, TAKEDOWN_KNIFE_TWISTED, 0.9);
        let vic = in_attacker(&s, posed(&s, TWISTED_KNIFE_AWAY, 0.9), BEHIND);
        let wrist = att[s.bone("hand_r")].t;
        for side in ["hand_l", "hand_r"] {
            let d = fist(&s, &vic, side).distance(wrist);
            assert!(d < 0.22, "{side} {d} off the knife wrist");
        }
        // The sleepers stay on the mattress.
        for v in [SMOTHERED, STABBED_ASLEEP, OUT_COLD_IN_BED, DEAD_IN_BED] {
            let m = posed(&s, v, 0.9);
            let y = m[s.bone("hips")].t.y;
            assert!((y - MATTRESS_HEIGHT - 0.1).abs() < 0.06, "{v} hips at {y}");
        }
        let _ = TAKEDOWN_BEHIND;
    }

    #[test]
    fn one_out_cold_in_bed_gets_up_when_the_night_ends_or_it_is_woken() {
        let t = transitions();
        let ups = t
            .iter()
            .filter(|t| t.from == OUT_COLD_IN_BED && t.to == GET_OUT_OF_BED)
            .count();
        assert_eq!(ups, 2, "out cold in bed: {ups} ways up");
        assert!(
            t.iter().any(|t| t.from == ASLEEP
                && t.to == GET_OUT_OF_BED
                && t.when == Condition::trigger(WOKE_IN_BED)),
            "a sleeper woken by the trigger"
        );
        assert!(
            !t.iter().any(|t| t.from == DEAD_IN_BED),
            "the dead stay down"
        );
    }
}
