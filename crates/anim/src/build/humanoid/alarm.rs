//! Raising the alarm ([`crate::alarm`] plays it): a guard who spots an intruder points and
//! shouts, blows a horn or hauls on the alarm bell's rope; a sleeper is shaken awake, or
//! jolted awake by the noise, and scrambles out of bed; the watch carries its lantern.
//!
//! * Triggers on the guard (overlays, standing where it is):
//!   - `spot` ([`SPOT_SECS`]): a start back, then the right arm flung out pointing ahead (the
//!     game turns the body to the intruder first) and the left hand cupped at the mouth to
//!     shout; events `spotted` at [`SPOTTED_AT`], `shout` at [`SPOT_SHOUT_AT`]. With a torch
//!     carried its `_torch` version leaves the left arm to it.
//!   - `blow_horn` ([`HORN_SECS`]): the horn taken from the belt in the right fist and put to
//!     the lips, the head back, a long blast (events `horn` at [`HORN_BLAST`].0 and `horn_end`
//!     at [`HORN_BLAST`].1), and back to the belt. The horn is drawn in the fist over
//!     [`HORN_SHOWN`] (with a torch still in the left).
//!   - `ring_alarm` ([`RING_ALARM_SECS`]): both hands up on the bell's rope hanging at
//!     [`BELL_ROPE_AT`], three hauls down with the knees and the weight (event `bell` at each
//!     of [`BELL_PULLS`]), and let go. The rope is drawn from [`BELL_ROPE_TOP`] down through
//!     the fists while it plays (the game hides its own). Both hands: a torch is not drawn
//!     meanwhile.
//! * Sleepers (`asleep` in bed; set `sleep` 0 with the trigger):
//!   - `wake_sleeper` ([`WAKE_SECS`]) on one standing at [`SLEEPER_FROM`] in the sleeper's
//!     frame, turned [`SLEEPER_TURN`] (as for a sleeper's takedown), with `roused` on the
//!     sleeper on the same frame: bent over the bed, both hands on the near shoulder rocking
//!     it (event `shook` at [`SHOOK_AT`]); the sleeper jolts up onto its elbows (event `woke`
//!     at [`WOKE_AT`]), sits up staring at the waker, swings its legs out over the far side
//!     and gets up; the waker straightens and waves it on, shouting.
//!   - `rouse` ([`ROUSE_SECS`]) on a sleeper alone (woken by the bell, a horn, a crash): the
//!     same jolt awake, a look round, and out of bed.
//!   - Both leave the sleeper standing [`ROUSED_TO`] from the bed's spot (its frame), turned
//!     [`ROUSED_TURN`] degrees: when the clip ends the game moves its root there (its graph
//!     goes back to moving on the same frame).
//! * The game's `lantern` ([`HAND_LANTERN`], 0..1) eases [`LANTERN_HELD`]: the right arm
//!   carrying a lantern a little forward and out, over whatever the rest does; the lantern
//!   hangs from the fist by its bail ([`crate::tools`]).
//! * Character frame, a 1.8 m body (the game scales by height / 1.8).

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, only, reach};
use super::merry::{HandGoal, MOUTH, from_head, head_dir};
use super::missed::{SLEEPER_FROM, SLEEPER_TURN, in_bed};
use super::search::{BUT_LEFT_ARM, FEET, across, open, stand};
use super::takedown::{Hand, Pair, braced, on, pair_clips};
use super::town::ALL;
use super::water::{layer, with_hands};
use super::*;

pub const SPOT_CLIP: &str = "spot";
pub const SPOT_SECS: f32 = 2.6;
pub const SPOTTED_AT: f32 = 0.15;
pub const SPOT_SHOUT_AT: f32 = 0.75;

pub const HORN_CLIP: &str = "blow_horn";
pub const HORN_SECS: f32 = 3.4;
/// The blast: from, to (s into the clip).
pub const HORN_BLAST: (f32, f32) = (0.85, 2.6);
/// The horn in the fist: from, to (s).
pub const HORN_SHOWN: (f32, f32) = (0.28, 3.1);
/// The horn's line in the head's frame at the lips (out and up), how far from the lips the
/// fist holds it, and its length (m).
pub const HORN_DIR: Vec3 = Vec3::new(0.0, 0.34, -0.94);
pub const HORN_HELD: f32 = 0.12;
pub const HORN_LENGTH: f32 = 0.5;

pub const RING_ALARM_CLIP: &str = "ring_alarm";
pub const RING_ALARM_SECS: f32 = 4.2;
pub const BELL_PULLS: [f32; 3] = [1.05, 2.15, 3.25];
/// Where the bell's rope hangs (character frame: x, z; it runs straight up), and how high it
/// is drawn up to (m).
pub const BELL_ROPE_AT: Vec3 = Vec3::new(0.0, 0.0, -0.28);
pub const BELL_ROPE_TOP: f32 = 4.2;

pub const WAKE_SLEEPER: &str = "wake_sleeper";
pub const ROUSED: &str = "roused";
pub const WAKE_SECS: f32 = 4.1;
pub const SHOOK_AT: f32 = 0.4;
pub const WOKE_AT: f32 = 0.9;
pub const ROUSE: &str = "rouse";
pub const ROUSE_SECS: f32 = 4.1;
/// Where a roused sleeper ends, from the bed's spot (its frame: out over its left side), and
/// how far it has turned (degrees, to its left).
pub const ROUSED_TO: Vec3 = Vec3::new(-0.78, 0.0, 0.0);
pub const ROUSED_TURN: f32 = 90.0;

/// The game's, and this module's eased weight of the lantern arm.
pub const HAND_LANTERN: &str = "lantern";
pub const LANTERN_HELD: &str = "lantern_held";
pub const LANTERN_CLIP: &str = "carry_lantern";
/// The fist on the lantern's bail (character frame, m).
pub const LANTERN_FIST: Vec3 = Vec3::new(0.22, 0.95, -0.27);

/// The guard's overlays by trigger, and whether each has a `_torch` version.
pub const ALARM_TRIGGERS: [(&str, &str, bool); 4] = [
    ("spot", SPOT_CLIP, true),
    ("blow_horn", HORN_CLIP, false),
    ("ring_alarm", RING_ALARM_CLIP, false),
    (WAKE_SLEEPER, WAKE_SLEEPER, false),
];

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut out = vec![
        spot(s, false),
        spot(s, true),
        blow_horn(s),
        ring_alarm(s),
        carry_lantern(s),
        rouse(s),
    ];
    out.extend(wake_pair(s));
    out
}

/// A fist closed at `p` round something along `thumb` (out of the thumb side), the fingers
/// toward `fingers` (made square to it): its wrist waypoint.
fn fist(t: f32, p: Vec3, thumb: Vec3, fingers: Vec3, right: bool) -> Waypoint {
    let u = thumb.normalize();
    let f = across(fingers, u);
    let palm = if right { u.cross(f) } else { f.cross(u) };
    (t, p - f * 0.085, f, palm)
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

// ----------------------------------------------------------------------------------- spot

/// Spotting an intruder: a start back on the heels, the hands jumping up, then the right arm
/// flung out to point and the left hand cupped at the mouth to shout; held, and back.
fn spot(s: &Skeleton, torch: bool) -> AnimationClip {
    let secs = SPOT_SECS;
    let k = |t: f32| t / secs;
    let start = |at: f32, w: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.04 * w, 0.06 * w),
        pitch: 6.0 * w,
        spine: [2.0 * w, 3.0 * w, 2.0 * w, 8.0 * w],
        leg: [[8.0 * w + 4.0, 1.5, 14.0 * w + 4.0, 0.0]; 2],
        plant: FEET,
        effort: 0.7 * w,
        ..Key::STAND
    };
    let point = |at: f32, w: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.03, -0.04 * w),
        pitch: -4.0 * w,
        yaw: 6.0 * w,
        spine: [-w, -2.0 * w, 1.0, 3.0 * w],
        turn: [0.0, -2.0 * w, -2.0 * w, -4.0 * w],
        leg: [[6.0, 1.5, 9.0, 0.0]; 2],
        plant: FEET,
        effort: 0.5 + 0.3 * w,
        ..Key::STAND
    };
    // Flung out at the shoulder's height, the finger pointing, the palm in and down.
    let aim = open(
        0.0,
        Vec3::new(0.19, 1.43, -0.52),
        Vec3::new(-0.02, 0.04, -1.0),
        Vec3::new(-0.7, -0.7, 0.0),
    );
    let right = vec![
        at(0.0, REST_R),
        open(
            0.18,
            Vec3::new(0.26, 1.0, -0.16),
            Vec3::new(0.1, 0.4, -1.0),
            Vec3::new(-1.0, 0.0, 0.0),
        ),
        (0.55, aim.1, aim.2, aim.3),
        (2.0, aim.1, aim.2, aim.3),
        at(secs, REST_R),
    ];
    // Cupped beside the mouth, the fingers up the cheek and the palm toward the face.
    let cup = open(
        0.0,
        Vec3::new(-0.075, 1.47, -0.1),
        Vec3::new(0.12, 1.0, -0.25),
        Vec3::new(1.0, 0.0, -0.45),
    );
    let left = vec![
        at(0.0, REST_L),
        open(
            0.18,
            Vec3::new(-0.26, 1.0, -0.14),
            Vec3::new(-0.1, 0.4, -1.0),
            Vec3::new(1.0, 0.0, 0.0),
        ),
        (0.6, cup.1, cup.2, cup.3),
        (1.95, cup.1, cup.2, cup.3),
        at(secs, REST_L),
    ];
    let name = if torch {
        format!("{SPOT_CLIP}{}", super::search::TORCH_SUFFIX)
    } else {
        SPOT_CLIP.to_string()
    };
    reach(
        s,
        &name,
        secs,
        false,
        vec![
            stand(0.0),
            start(k(0.14), 1.0),
            start(k(0.3), 0.8),
            point(k(0.6), 1.0),
            point(k(2.0), 1.0),
            stand(1.0),
        ],
        [(!torch).then_some(left), Some(right)],
        [Vec3::new(-0.8, -0.6, 0.0), Vec3::new(0.7, -0.6, 0.2)],
        if torch { &BUT_LEFT_ARM } else { &ALL },
    )
    .with_event(k(SPOTTED_AT), "spotted", Some("head"))
    .with_event(k(SPOT_SHOUT_AT), "shout", Some("head"))
    .with_curve("fear", 31, move |ph| {
        let t = ph * secs;
        smooth(t / 0.12) * (1.0 - 0.7 * smooth((t - 0.3) / 0.4))
    })
    .with_curve("shout", 31, move |ph| {
        let t = ph * secs;
        0.9 * smooth((t - 0.65) / 0.15) * (1.0 - smooth((t - 1.9) / 0.3))
    })
    .with_curve("point_r", 31, move |ph| {
        let t = ph * secs;
        smooth((t - 0.35) / 0.2) * (1.0 - smooth((t - 2.0) / 0.3))
    })
}

// ----------------------------------------------------------------------------------- horn

/// Blowing a horn: the right fist takes it from the belt and puts it to the lips, the head
/// and chest up, one long blast, and down again. The left arm is left to the graph.
fn blow_horn(s: &Skeleton) -> AnimationClip {
    let secs = HORN_SECS;
    let (b0, b1) = HORN_BLAST;
    let blow = |at: f32, w: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.01, 0.02 * w),
        pitch: 4.0 * w,
        spine: [1.0 + 2.0 * w, 2.0 + 3.0 * w, 2.0 * w, 8.0 * w],
        leg: [[4.0, 1.5, 6.0, 0.0]; 2],
        plant: FEET,
        effort: 0.4 + 0.5 * w,
        ..Key::STAND
    };
    let keys = vec![
        stand(0.0),
        blow(0.3 / secs, 0.2),
        blow(0.8 / secs, 0.9),
        blow(1.7 / secs, 1.0),
        blow(b1 / secs, 1.0),
        blow(3.0 / secs, 0.2),
        stand(1.0),
    ];
    let samples = (secs * 30.0) as usize + 1;
    let effort_keys = keys.clone();
    AnimationClip::from_fn(HORN_CLIP, secs, samples, false, move |ph| {
        let t = ph * secs;
        let pose = Key::sample(s, &keys, ph).1;
        let posed = with_hands(s, pose, |model| [None, Some(horn_hand(s, model, t))]);
        only(posed, &BUT_LEFT_ARM)
    })
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &effort_keys, ph).0.effort
    })
    .with_curve("grip", 2, |_| 1.0)
    .with_event(b0 / secs, "horn", Some("head"))
    .with_event(b1 / secs, "horn_end", Some("head"))
}

/// The right hand through a horn's blowing: at its side, on the horn at the belt, up at the
/// lips (the horn along [`HORN_DIR`] from the mouth, the fist [`HORN_HELD`] out on it, the
/// thumb back toward the lips), and down again.
fn horn_hand(s: &Skeleton, model: &[Xf], t: f32) -> HandGoal {
    let k = body_scale(s);
    let lips = from_head(s, model, MOUTH);
    let dir = head_dir(s, model, HORN_DIR).normalize();
    let to_lips = fist(
        0.0,
        lips + dir * HORN_HELD * k,
        -dir,
        Vec3::new(-0.45, -0.85, 0.1),
        true,
    );
    let at_belt = fist(
        0.0,
        Vec3::new(0.21, 0.93, -0.03) * k,
        Vec3::new(0.0, 1.0, 0.25),
        Vec3::new(-0.3, 0.0, -1.0),
        true,
    );
    let side = (REST_R.0 * k, REST_R.1, REST_R.2);
    let belt = (at_belt.1, at_belt.2, at_belt.3);
    let lips = (to_lips.1, to_lips.2, to_lips.3);
    let ways = [
        (0.0, side),
        (0.3, belt),
        (0.8, lips),
        (HORN_BLAST.1, lips),
        (3.0, belt),
        (HORN_SECS, side),
    ];
    let i = ways
        .windows(2)
        .position(|w| t <= w[1].0)
        .unwrap_or(ways.len() - 2);
    let (a, b) = (ways[i], ways[i + 1]);
    let u = smooth((t - a.0) / (b.0 - a.0).max(1e-3));
    let mix = |p: Vec3, q: Vec3| p.lerp(q, u).normalize_or(q);
    HandGoal {
        wrist: a.1.0.lerp(b.1.0, u),
        fingers: mix(a.1.1, b.1.1),
        palm: mix(a.1.2, b.1.2),
        elbow: Vec3::new(0.85, -0.45, 0.25).normalize(),
    }
}

// ----------------------------------------------------------------------------------- bell

/// Ringing the alarm bell: both hands up the rope (the right above), three hauls down from
/// the knees with the weight behind them, the rope taking the hands back up between, and let
/// go.
fn ring_alarm(s: &Skeleton) -> AnimationClip {
    let secs = RING_ALARM_SECS;
    let k = |t: f32| t / secs;
    let reach_up = |at: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT + 0.01, 0.03),
        pitch: 3.0,
        spine: [1.0, 2.0, 3.0, 6.0],
        leg: [[3.0, 1.5, 3.0, 0.0]; 2],
        plant: FEET,
        effort: 0.4,
        ..Key::STAND
    };
    let haul = |at: f32| Key {
        at,
        hips: Vec3::new(0.0, HIPS_HEIGHT - 0.17, 0.08),
        pitch: -12.0,
        spine: [-4.0, -4.0, -2.0, 2.0],
        leg: [[34.0, 3.0, 52.0, 0.0]; 2],
        plant: FEET,
        effort: 1.0,
        ..Key::STAND
    };
    // The fists on the rope: thumbs up it, the fingers round it from the outside.
    let on_rope = |t: f32, y: f32, right: bool| {
        let x = if right { 1.0 } else { -1.0 };
        fist(
            t,
            Vec3::new(BELL_ROPE_AT.x, y, BELL_ROPE_AT.z),
            Vec3::Y,
            Vec3::new(x, 0.0, 0.35),
            right,
        )
    };
    let (top_r, top_l, low_r, low_l) = (1.84, 1.64, 1.3, 1.1);
    let mut right = vec![at(0.0, REST_R), on_rope(0.5, top_r, true)];
    let mut left = vec![at(0.0, REST_L), on_rope(0.55, top_l, false)];
    let mut keys = vec![stand(0.0), reach_up(k(0.5))];
    for (j, &p) in BELL_PULLS.iter().enumerate() {
        right.push(on_rope(p, low_r, true));
        left.push(on_rope(p, low_l, false));
        keys.push(haul(k(p)));
        let up = p + 0.55;
        let (yr, yl) = if j + 1 < BELL_PULLS.len() {
            (top_r, top_l)
        } else {
            (top_r - 0.12, top_l - 0.12)
        };
        right.push(on_rope(up, yr, true));
        left.push(on_rope(up, yl, false));
        keys.push(reach_up(k(up)));
    }
    right.push(at(secs, REST_R));
    left.push(at(secs, REST_L));
    keys.push(stand(1.0));
    reach(
        s,
        RING_ALARM_CLIP,
        secs,
        false,
        keys,
        [Some(left), Some(right)],
        [Vec3::new(-0.8, -0.5, 0.2), Vec3::new(0.8, -0.5, 0.2)],
        &ALL,
    )
    .with_event(k(BELL_PULLS[0]), "bell", Some("hand_r"))
    .with_event(k(BELL_PULLS[1]), "bell", Some("hand_r"))
    .with_event(k(BELL_PULLS[2]), "bell", Some("hand_r"))
    .with_curve("grip", 2, |_| 1.0)
}

// -------------------------------------------------------------------------------- lantern

/// Carrying a lantern: the right fist a little forward and out on its bail, rocking a touch.
fn carry_lantern(s: &Skeleton) -> AnimationClip {
    let secs = 1.2;
    let held = |t: f32, bob: f32| {
        fist(
            t,
            LANTERN_FIST + Vec3::new(0.0, bob, 0.0),
            Vec3::new(-0.15, 0.1, -1.0),
            Vec3::new(-0.4, -1.0, 0.0),
            true,
        )
    };
    reach(
        s,
        LANTERN_CLIP,
        secs,
        true,
        vec![stand(0.0), stand(1.0)],
        [
            None,
            Some(vec![held(0.0, 0.0), held(0.6, 0.01), held(secs, 0.0)]),
        ],
        [Vec3::new(-0.6, -0.8, 0.1), Vec3::new(0.5, -0.8, 0.3)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
}

/// The lantern arm over whatever the rest of the body does.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    layer(base, LANTERN_CLIP, &["clavicle_r"], LANTERN_HELD)
}

// ------------------------------------------------------------------------------- sleepers

/// A sleeper's keys from asleep to standing beside the bed: shaken from `shaken.0` to
/// `shaken.1` (rocked on the mattress), jolted awake onto the elbows at `woke`, sat up
/// (looking round first if `look`), the legs swung out over its left side and up.
fn rising(secs: f32, shaken: Option<(f32, f32)>, woke: f32, look: bool) -> Vec<Key> {
    let m = super::chores::MATTRESS_HEIGHT;
    let ph = |t: f32| t / secs;
    let mut keys = vec![in_bed(0.0, 0.0, 0.0)];
    if let Some((a, b)) = shaken {
        keys.push(in_bed(ph(a), 0.0, 0.0));
        let n = ((b - a) / 0.12).round() as usize;
        for j in 1..=n {
            let t = a + (b - a) * j as f32 / n as f32;
            let side = if j % 2 == 0 { -1.0 } else { 1.0 };
            keys.push(Key {
                roll: 6.0 * side,
                spine: [1.0, 0.0, -14.0, -10.0 + 4.0 * side],
                ..in_bed(ph(t), 0.0, 0.0)
            });
        }
    }
    let elbows = Arm {
        flex: -80.0,
        twist: 0.0,
        abduct: -10.0,
        elbow: 85.0,
        wrist: -40.0,
        protract: -6.0,
        elevate: 10.0,
    };
    // Jolted up onto the elbows, the head up staring.
    keys.push(Key {
        at: ph(woke),
        hips: Vec3::new(0.0, m + 0.11, 0.01),
        pitch: 48.0,
        spine: [-4.0, -8.0, -12.0, -16.0],
        arm: [elbows; 2],
        leg: [[30.0, 5.0, 40.0, -25.0], [24.0, 7.0, 30.0, -25.0]],
        plant: [None; 4],
        knee: [Vec3::Y; 2],
        effort: 1.0,
        ..Key::STAND
    });
    // Sat bolt upright, the legs along the bed, the hands on the mattress beside the hips.
    let sat = |at: f32, look: f32| Key {
        at: ph(at),
        hips: Vec3::new(0.0, m + 0.1, 0.03),
        pitch: -2.0,
        spine: [-3.0, -2.0, 0.0, 2.0],
        turn: [0.0, 4.0 * look, 10.0 * look, 34.0 * look],
        leg: [[88.0, 4.0, 8.0, -20.0], [85.0, 6.0, 12.0, -20.0]],
        plant: [
            Some(Vec3::new(-0.25, m + 0.03, 0.08)),
            Some(Vec3::new(0.25, m + 0.03, 0.08)),
            None,
            None,
        ],
        knee: [Vec3::Y; 2],
        effort: 0.6,
        ..Key::STAND
    };
    let mut t = woke + 0.45;
    if look {
        // Round to the left, to the right, and ahead.
        keys.push(sat(t, 1.0));
        keys.push(sat(t + 0.35, 1.0));
        keys.push(sat(t + 0.75, -1.0));
        keys.push(sat(t + 1.0, -1.0));
        t += 1.2;
    } else {
        // Staring round at the one at its right shoulder.
        keys.push(sat(t, -1.0));
        keys.push(sat(t + 0.35, -1.0));
        t += 0.45;
    }
    // Swinging the legs round over its left side.
    keys.push(Key {
        at: ph(t + 0.3),
        hips: Vec3::new(-0.14, m + 0.1, 0.02),
        yaw: 45.0,
        spine: [-3.0, -2.0, 0.0, 0.0],
        leg: [[78.0, 6.0, 50.0, -10.0], [74.0, 6.0, 56.0, -10.0]],
        plant: [None; 4],
        knee: [Vec3::Y; 2],
        effort: 0.7,
        ..Key::STAND
    });
    // On its edge, the feet on the floor, the hands either side.
    let edge = |at: f32, lean: f32| Key {
        at: ph(at),
        hips: Vec3::new(-0.3 - 0.06 * lean, m + 0.08, 0.0),
        yaw: 90.0,
        roll: 12.0 + 14.0 * lean,
        spine: [-4.0, -4.0, -2.0, 4.0],
        leg: [[82.0, 4.0, 86.0, 0.0]; 2],
        plant: [
            Some(Vec3::new(-0.28, m + 0.03, -0.24)),
            Some(Vec3::new(-0.28, m + 0.03, 0.24)),
            Some(Vec3::new(-0.78, 0.08, 0.11)),
            Some(Vec3::new(-0.78, 0.08, -0.11)),
        ],
        knee: [Vec3::new(-1.0, 0.3, 0.0); 2],
        effort: 0.6 + 0.3 * lean,
        ..Key::STAND
    };
    keys.push(edge(t + 0.7, 0.0));
    keys.push(edge(t + 1.0, 1.0));
    // Pushing up off the edge over the feet.
    keys.push(Key {
        at: ph(t + 1.4),
        hips: Vec3::new(-0.6, 0.74, 0.0),
        yaw: 90.0,
        roll: 26.0,
        spine: [-6.0, -6.0, -2.0, 6.0],
        leg: [[70.0, 4.0, 90.0, 10.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.78, 0.08, 0.11)),
            Some(Vec3::new(-0.78, 0.08, -0.11)),
        ],
        knee: [Vec3::new(-1.0, 0.3, 0.0); 2],
        effort: 1.0,
        ..Key::STAND
    });
    let up = |at: f32| Key {
        at,
        hips: Vec3::new(ROUSED_TO.x, HIPS_HEIGHT, ROUSED_TO.z),
        yaw: ROUSED_TURN,
        plant: [
            None,
            None,
            Some(Vec3::new(ROUSED_TO.x, 0.08, 0.1)),
            Some(Vec3::new(ROUSED_TO.x, 0.08, -0.1)),
        ],
        effort: 0.3,
        ..Key::STAND
    };
    keys.push(up(ph(t + 1.9)));
    keys.push(Key {
        plant: [None; 4],
        effort: 0.0,
        ..up(1.0)
    });
    keys
}

/// Wide eyes from the jolt awake, and (when `standing` is given) the feet let down onto the
/// floor from then.
fn awake_curves(clip: AnimationClip, secs: f32, woke: f32, standing: Option<f32>) -> AnimationClip {
    let clip = clip.with_curve("fear", 31, move |ph| {
        let t = ph * secs;
        smooth((t - woke + 0.08) / 0.15) * (1.0 - 0.6 * smooth((t - woke - 0.8) / 0.8))
    });
    match standing {
        Some(at) => clip.with_curve("floor", 31, move |ph| 1.0 - smooth((ph * secs - at) / 0.3)),
        None => clip,
    }
}

/// Woken by a noise: jolted up, a look round, and out of bed.
fn rouse(s: &Skeleton) -> AnimationClip {
    let secs = ROUSE_SECS;
    let keys = rising(secs, None, 0.18, true);
    let samples = (secs * 30.0) as usize + 1;
    let effort_keys = keys.clone();
    let clip = AnimationClip::from_fn(ROUSE, secs, samples, false, move |ph| {
        Key::sample(s, &keys, ph).1
    })
    .with_curve("effort", samples, move |ph| {
        Key::sample(s, &effort_keys, ph).0.effort
    })
    .with_event(0.18 / secs, "woke", Some("head"));
    awake_curves(clip, secs, 0.18, Some(3.4))
}

/// The near shoulder of the sleeper (its right, toward the waker): the palm over its front.
fn shoulder(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    let fingers = Vec3::new(0.0, -0.45, -1.0).normalize();
    let p = on(s, v, "upper_arm_r", Vec3::new(0.0, 0.0, -0.06)) + Vec3::Y * 0.03 * k;
    (
        p - fingers * 0.075 * k,
        fingers,
        across(Vec3::NEG_Y, fingers),
    )
}

/// Its upper arm, halfway to the elbow.
fn upper_arm(s: &Skeleton, v: &[Xf], _t: f32) -> (Vec3, Vec3, Vec3) {
    let k = body_scale(s);
    let fingers = Vec3::new(0.0, -0.5, -1.0).normalize();
    let p = v[s.bone("upper_arm_r")]
        .t
        .lerp(v[s.bone("lower_arm_r")].t, 0.5)
        + Vec3::Y * 0.05 * k;
    (
        p - fingers * 0.075 * k,
        fingers,
        across(Vec3::NEG_Y, fingers),
    )
}

/// Shaking a sleeper awake, and the sleeper's waking: one clip each on one clock.
fn wake_pair(s: &Skeleton) -> [AnimationClip; 2] {
    let secs = WAKE_SECS;
    let ph = |t: f32| t / secs;
    // Bent over the bed from beside it, rocking the sleeper by `rock` (−1..1).
    let over = |at: f32, rock: f32, effort: f32| Key {
        yaw: 4.0,
        roll: 2.5 * rock,
        spine: [-8.0, -8.0, -8.0, -6.0],
        ..braced(
            ph(at),
            Vec3::new(0.02, 0.86, 0.12),
            -38.0,
            0.0,
            [Vec3::new(-0.16, 0.08, -0.04), Vec3::new(0.16, 0.08, 0.08)],
            effort,
        )
    };
    let upright = |at: f32, call: f32| Key {
        at: ph(at),
        pitch: -3.0 * call,
        yaw: -8.0 * call,
        spine: [0.0, -1.0, 1.0, 4.0 * call],
        turn: [0.0, -4.0 * call, -6.0 * call, -10.0 * call],
        plant: FEET,
        effort: 0.5 * call,
        ..Key::STAND
    };
    let mut waker = vec![stand(0.0), over(0.32, 0.0, 0.5)];
    let n = 5;
    for j in 1..=n {
        let t = SHOOK_AT + (WOKE_AT - SHOOK_AT) * j as f32 / n as f32;
        waker.push(over(t, if j % 2 == 0 { -1.0 } else { 1.0 }, 0.8));
    }
    waker.extend([
        upright(1.35, 0.4),
        upright(1.7, 1.0),
        upright(2.5, 1.0),
        upright(3.0, 0.3),
        stand(1.0),
    ]);
    // An urgent wave on: the right hand up by the shoulder, swept back over it, twice.
    let wave = |t: f32, back: f32| {
        open(
            t,
            Vec3::new(0.34 + 0.05 * back, 1.48 + 0.06 * back, -0.24 + 0.3 * back),
            Vec3::new(0.1 + 0.15 * back, 1.0, -0.3 + 0.6 * back),
            Vec3::new(-0.2, -0.2 * back, 1.0),
        )
    };
    let right_own = vec![
        at(0.0, REST_R),
        at(1.15, REST_R),
        wave(1.55, 0.0),
        wave(1.8, 1.0),
        wave(2.05, 0.0),
        wave(2.3, 1.0),
        wave(2.5, 0.2),
        at(3.05, REST_R),
        at(secs, REST_R),
    ];
    let pair = Pair {
        secs,
        attacker: waker,
        victim: rising(secs, Some((SHOOK_AT, WOKE_AT - 0.05)), WOKE_AT, false),
        attacker_hands: [
            Hand {
                own: Some(vec![at(0.0, REST_L), at(secs, REST_L)]),
                grip: Some(shoulder),
                hold: vec![(0.1, 0.0), (0.32, 1.0), (WOKE_AT + 0.05, 1.0), (1.3, 0.0)],
                elbow: Vec3::new(-0.6, -0.6, 0.4),
            },
            Hand {
                own: Some(right_own),
                grip: Some(upper_arm),
                hold: vec![(0.14, 0.0), (0.36, 1.0), (WOKE_AT, 1.0), (1.2, 0.0)],
                elbow: Vec3::new(0.8, -0.5, 0.3),
            },
        ],
        victim_hands: [Hand::free(), Hand::free()],
        attacker_floor: vec![],
        victim_floor: vec![(0.0, 1.0), (3.35, 1.0), (3.7, 0.0)],
        events: vec![(SHOOK_AT, "shook"), (WOKE_AT, "woke")],
        victim_at: sleeper_at(),
    };
    let [waker, sleeper] = pair_clips(s, &pair, WAKE_SLEEPER, ROUSED);
    let waker = waker.with_curve("shout", 31, move |ph| {
        let t = ph * secs;
        0.4 * smooth((t - 0.35) / 0.1) * (1.0 - smooth((t - 0.9) / 0.1))
            + 0.9 * smooth((t - 1.5) / 0.12) * (1.0 - smooth((t - 2.5) / 0.2))
    });
    [waker, awake_curves(sleeper, secs, WOKE_AT, None)]
}

/// The sleeper's root in the waker's frame (the waker at [`SLEEPER_FROM`] in the sleeper's,
/// turned [`SLEEPER_TURN`]).
fn sleeper_at() -> (f32, Vec3) {
    let r = Quat::from_rotation_y(-SLEEPER_TURN.to_radians());
    (-SLEEPER_TURN, r * -SLEEPER_FROM)
}

/// The sleeper's graph states and their way in and out.
pub(super) fn states() -> Vec<StateDef> {
    [ROUSED, ROUSE]
        .map(|n| StateDef {
            name: n.into(),
            node: NodeDef::one_shot(n),
            speed: 1.0,
            speed_param: None,
        })
        .to_vec()
}

pub(super) fn transitions() -> Vec<TransitionDef> {
    [ROUSED, ROUSE]
        .into_iter()
        .flat_map(|n| {
            [
                TransitionDef::new("*", n, Condition::trigger(n), 0.1),
                TransitionDef::new(n, "move", Condition::Finished, 0.0),
            ]
        })
        .collect()
}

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

    fn grip_of(s: &Skeleton, m: &[Xf], bone: &str) -> Vec3 {
        let h = m[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    #[test]
    fn the_alarm_reaches_where_it_says() {
        let s = super::super::skeleton();
        let k = body_scale(&s);
        // The fists on the rope at the top and the bottom of a haul.
        for (t, lo) in [(0.5, false), (BELL_PULLS[1], true)] {
            let m = posed(&s, RING_ALARM_CLIP, t);
            for (bone, top, low) in [("hand_r", 1.84, 1.3), ("hand_l", 1.64, 1.1)] {
                let f = grip_of(&s, &m, bone);
                let want =
                    Vec3::new(BELL_ROPE_AT.x, if lo { low } else { top }, BELL_ROPE_AT.z) * k;
                assert!(f.distance(want) < 0.09, "{bone} at {t}: {f} not {want}");
            }
        }
        // The horn's fist by the lips while it blows.
        let m = posed(&s, HORN_CLIP, 1.7);
        let lips = from_head(&s, &m, MOUTH);
        let f = grip_of(&s, &m, "hand_r");
        let d = f.distance(lips);
        assert!(
            (d - HORN_HELD * k).abs() < 0.06,
            "horn fist {d} from the lips"
        );
        // The pointing hand out ahead at the shoulder's height.
        let m = posed(&s, SPOT_CLIP, 1.2);
        let w = m[s.bone("hand_r")].t;
        assert!(w.z < -0.4 * k && w.y > 1.3 * k, "pointing wrist {w}");
        // Both sleepers end standing turned out over the bed's side at ROUSED_TO.
        for (name, secs) in [(ROUSED, WAKE_SECS), (ROUSE, ROUSE_SECS)] {
            let m = posed(&s, name, secs);
            let hips = m[s.bone("hips")].t;
            let want = (ROUSED_TO + Vec3::Y * HIPS_HEIGHT) * k;
            assert!(hips.distance(want) < 0.08, "{name} hips {hips} not {want}");
            let fwd = m[s.bone("hips")].r * Vec3::NEG_Z;
            assert!(fwd.x < -0.9, "{name} faces {fwd}");
            // And start lying on the mattress.
            let m = posed(&s, name, 0.05);
            let y = m[s.bone("hips")].t.y;
            assert!((y - (super::super::chores::MATTRESS_HEIGHT + 0.1) * k).abs() < 0.08);
        }
    }

    #[test]
    fn the_waker_shakes_the_near_shoulder() {
        let s = super::super::skeleton();
        let waker = posed(&s, WAKE_SLEEPER, 0.6);
        let (turn, at) = sleeper_at();
        let r = Quat::from_rotation_y(turn.to_radians());
        let k = body_scale(&s);
        let v: Vec<Xf> = posed(&s, ROUSED, 0.6)
            .into_iter()
            .map(|x| Xf::from_tr(r * x.t + at * k, r * x.r))
            .collect();
        let shoulder = v[s.bone("upper_arm_r")].t;
        let d = grip_of(&s, &waker, "hand_l").distance(shoulder);
        assert!(d < 0.16, "left hand {d} from the shoulder");
    }
}
