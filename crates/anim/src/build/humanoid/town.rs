//! Wash day and the town crier ([`crate::town`]): a washer kneeling at the water or a tub,
//! rubbing the linen on the board with one hand, a battledore in the other (`wash`), beating
//! it flat (`beat`), carrying the washing on the left hip with the arm over the basket
//! (`laundry`, or `basket` on one who has been washing), pegging a piece out on the line
//! (`hang`) and taking one down into the basket (`take_in`); a crier ringing a handbell held
//! up (`bell`), unrolling the proclamation (`unroll`), reading it out held at the chest
//! (`read`) and rolling it up again (`roll_up`).
//!
//! The game raises [`WASH`], [`LAUNDRY`], [`BELL`] and [`READ`] (0 or 1); the module eases its
//! own copies and says what is in hand.

use super::market::{ELBOWS, Path, REST_L, REST_R, UPPER, Waypoint, at, lean, reach, reach_then};
use super::water::layer;
use super::*;

/// Washing, carrying the washing, ringing the bell, reading out (the game's, 0 or 1).
pub const WASH: &str = "wash";
pub const LAUNDRY: &str = "laundry";
pub const BELL: &str = "bell";
pub const READ: &str = "read";

/// The eased copies and layer weights (this module's, 0..1).
pub const WASHING: &str = "washing";
pub const CARRYING_LAUNDRY: &str = "carrying_laundry";
pub const RINGING: &str = "ringing";
pub const READING: &str = "reading";
/// One who has been at the washing lately (this module's, 0 or 1): a `basket` they carry is
/// the washing, on the hip.
pub const WASHER: &str = "washer";
/// In hand (this module's, 0 or 1): a piece of linen between the hands, the proclamation
/// open between them, rolled in the left fist.
pub const HOLDING_LINEN: &str = "holding_linen";
pub const SCROLL_OPEN: &str = "scroll_open";
pub const HOLDING_SCROLL: &str = "holding_scroll";

/// The game's parameters and the eased copies the module keeps itself.
pub const TOWN: [(&str, &str); 3] = [(WASH, WASHING), (BELL, RINGING), (READ, READING)];

/// Overlays ([`crate::town`] plays them on the game's triggers).
pub const BEAT_CLIP: &str = "wash_beat";
pub const HANG_CLIP: &str = "washing_hang";
pub const TAKE_IN_CLIP: &str = "washing_take_in";
pub const UNROLL_CLIP: &str = "scroll_unroll";
pub const ROLL_UP_CLIP: &str = "scroll_roll_up";

pub const BEAT_SECS: f32 = 1.4;
pub const HANG_SECS: f32 = 2.6;
pub const TAKE_IN_SECS: f32 = 1.8;
pub const UNROLL_SECS: f32 = 1.2;
pub const ROLL_UP_SECS: f32 = 1.2;
/// The linen is in the hands from and to these times (s) into [`HANG_CLIP`] and
/// [`TAKE_IN_CLIP`]; hung out, it is on the line from the first's end.
pub const HANG_LINEN: (f32, f32) = (0.6, 1.95);
pub const TAKE_IN_LINEN: (f32, f32) = (0.5, 1.3);
/// The proclamation opens this far into [`UNROLL_CLIP`] and closes this far into
/// [`ROLL_UP_CLIP`] (s).
pub const SCROLL_OPENS: f32 = 0.6;
pub const SCROLL_CLOSES: f32 = 0.7;

/// The washing line ahead of one pegging out (character frame, m: the laundry's 1.82 m line,
/// stood 0.45 m from it), and where the linen lies on the board or stone ahead of a washer
/// kneeling (its top).
pub const LINE_HIGH: f32 = 1.82;
pub const LINE_AHEAD: f32 = 0.45;
pub const BOARD: Vec3 = Vec3::new(0.0, 0.24, -0.52);
/// Where the basket waits at the feet while the washing goes up or comes down (character
/// frame, m: its middle on the ground).
pub const BASKET_AT_FEET: Vec3 = Vec3::new(-0.42, 0.0, -0.2);
/// The washing basket on the hip: its size (out from the hip, high, along the side) and its
/// middle in the hips' frame (m).
pub const LAUNDRY_BASKET: Vec3 = Vec3::new(0.36, 0.24, 0.54);
pub const LAUNDRY_ON_HIP: Vec3 = Vec3::new(-0.36, 0.07, -0.03);

const WASH_CLIP: &str = "wash_kneel";
const LAUNDRY_CLIP: &str = "laundry_on_hip";
const BELL_CLIP: &str = "crier_bell";
const READ_CLIP: &str = "crier_read";

/// Every bone a whole-body overlay keys.
pub(super) const ALL: [&str; 21] = [
    "hips",
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_l",
    "clavicle_r",
    "upper_arm_l",
    "upper_arm_r",
    "lower_arm_l",
    "lower_arm_r",
    "hand_l",
    "hand_r",
    "upper_leg_l",
    "upper_leg_r",
    "lower_leg_l",
    "lower_leg_r",
    "foot_l",
    "foot_r",
    "toe_l",
    "toe_r",
];
const LEFT_ARM: [&str; 4] = ["clavicle_l", "upper_arm_l", "lower_arm_l", "hand_l"];

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        wash(s),
        beat(s),
        laundry(s),
        hang(s),
        take_in(s),
        bell(s),
        read(s),
        unroll(s, UNROLL_CLIP, false),
        unroll(s, ROLL_UP_CLIP, true),
    ]
}

/// Kneeling up at the water or the tub, the shins flat behind, leaned over the board (`rub`
/// rocks the hips a little with the scrubbing, + back).
pub(super) fn kneeling(at: f32, rub: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.53, 0.17 + 0.02 * rub),
        pitch: -44.0 - 3.0 * rub,
        spine: [-10.0, -8.0, 4.0, -12.0],
        leg: [[24.0, 6.0, 110.0, -40.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.13, 0.08, 0.6)),
            Some(Vec3::new(0.13, 0.08, 0.6)),
        ],
        knee: [Vec3::new(0.0, -1.0, -0.4); 2],
        ..Key::STAND
    }
}

/// The battledore resting on the linen (right hand): fingers down, the bat out ahead flat.
const BAT_DOWN: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.19, 0.36, -0.36),
    Vec3::new(0.0, -1.0, -0.15),
    Vec3::NEG_X,
);
/// The battledore raised to beat: up at the shoulder, the bat pointing up.
const BAT_UP: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.29, 0.9, -0.3),
    Vec3::new(0.0, 0.3, -0.95),
    Vec3::NEG_X,
);
/// The left hand on the linen, palm down.
const ON_LINEN: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.09, 0.3, -0.48),
    Vec3::new(0.3, -0.5, -0.8),
    Vec3::NEG_Y,
);

/// Washing: kneeling over the board, the left hand rubbing the linen to and fro on it, the
/// battledore resting in the right.
fn wash(s: &Skeleton) -> AnimationClip {
    let secs = 2.4;
    let rub = |dz: f32, dx: f32| ON_LINEN.0 + Vec3::new(dx, 0.0, dz);
    let left: Vec<Waypoint> = vec![
        (0.0, rub(0.0, 0.0), ON_LINEN.1, ON_LINEN.2),
        (0.6, rub(-0.11, 0.02), ON_LINEN.1, ON_LINEN.2),
        (1.2, rub(0.0, 0.0), ON_LINEN.1, ON_LINEN.2),
        (1.8, rub(-0.1, -0.02), ON_LINEN.1, ON_LINEN.2),
        (secs, rub(0.0, 0.0), ON_LINEN.1, ON_LINEN.2),
    ];
    let right: Vec<Waypoint> = vec![at(0.0, BAT_DOWN), at(secs, BAT_DOWN)];
    reach(
        s,
        WASH_CLIP,
        secs,
        true,
        vec![
            kneeling(0.0, 0.0),
            kneeling(0.25, -1.0),
            kneeling(0.5, 0.0),
            kneeling(0.75, -1.0),
            kneeling(1.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.6, 0.5), Vec3::new(0.7, -0.5, 0.5)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.35)
    .with_curve("grip", 2, |_| 1.0)
}

/// Beating the linen: the battledore swung up to the shoulder and brought down flat on it,
/// twice (`battledore_hit` as it lands), the left hand holding the linen still.
fn beat(s: &Skeleton) -> AnimationClip {
    let secs = BEAT_SECS;
    let k_at = |t: f32| t / secs;
    let hit = (
        BAT_DOWN.0 + Vec3::new(-0.01, -0.03, -0.04),
        BAT_DOWN.1,
        BAT_DOWN.2,
    );
    let right: Vec<Waypoint> = vec![
        at(0.0, BAT_DOWN),
        at(0.3, BAT_UP),
        at(0.45, hit),
        (0.7, BAT_UP.0 - Vec3::Y * 0.05, BAT_UP.1, BAT_UP.2),
        at(0.95, hit),
        at(1.05, hit),
        at(secs, BAT_DOWN),
    ];
    let hold = (
        ON_LINEN.0 + Vec3::new(-0.02, 0.0, 0.03),
        ON_LINEN.1,
        ON_LINEN.2,
    );
    let left: Vec<Waypoint> = vec![
        at(0.0, ON_LINEN),
        at(0.25, hold),
        at(1.1, hold),
        at(secs, ON_LINEN),
    ];
    let swing = |at: f32, up: f32| Key {
        spine: [-10.0 + 6.0 * up, -8.0 + 4.0 * up, 4.0, -12.0 + 4.0 * up],
        ..kneeling(at, -0.5 * up)
    };
    reach(
        s,
        BEAT_CLIP,
        secs,
        false,
        vec![
            swing(0.0, 0.0),
            swing(k_at(0.3), 1.0),
            swing(k_at(0.45), -0.4),
            swing(k_at(0.7), 0.9),
            swing(k_at(0.95), -0.4),
            swing(1.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.6, 0.5), Vec3::new(0.8, -0.3, 0.5)],
        &UPPER,
    )
    .with_event(k_at(0.45), "battledore_hit", Some("hand_r"))
    .with_event(k_at(0.95), "battledore_hit", Some("hand_r"))
    .with_curve("effort", 43, move |ph| {
        0.4 + 0.5 * (bump(ph, k_at(0.4), 0.1) + bump(ph, k_at(0.9), 0.1)).min(1.0)
    })
    .with_curve("grip", 2, |_| 1.0)
}

/// The washing on the left hip: the left arm over the basket's top, the hand curled over its
/// front rim.
fn laundry(s: &Skeleton) -> AnimationClip {
    let secs = 2.0;
    let hand = (
        Vec3::new(-0.37, 1.19, -0.27),
        Vec3::new(0.05, -0.75, -0.66),
        Vec3::new(0.6, 0.0, -0.8),
    );
    let left: Vec<Waypoint> = vec![at(0.0, hand), at(secs, hand)];
    reach(
        s,
        LAUNDRY_CLIP,
        secs,
        true,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), None],
        [Vec3::new(-0.7, -0.2, 0.7), ELBOWS[1]],
        &LEFT_ARM,
    )
    .with_curve("grip", 2, |_| 0.8)
}

/// A path for the right hand mirrored onto the left.
pub(super) fn mirrored(path: &Path) -> Vec<Waypoint> {
    let m = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
    path.iter()
        .map(|&(t, w, f, p)| (t, m(w), m(f), m(p)))
        .collect()
}

/// Both hands in the basket at the feet (right hand; the left mirrored about the basket).
const IN_BASKET: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.3, 0.36, -0.36),
    Vec3::new(0.1, -0.95, -0.2),
    Vec3::new(-0.7, 0.0, 0.7),
);
/// The right hand at the line, holding a corner of the linen up to it to peg.
const AT_LINE: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.27, LINE_HIGH - 0.1, -LINE_AHEAD + 0.06),
    Vec3::new(0.0, 0.92, -0.38),
    Vec3::new(0.0, 0.35, -0.94),
);
/// The hands at the chest, the linen gathered in front.
const AT_CHEST: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.13, 1.16, -0.3),
    Vec3::new(-0.2, 0.6, -0.77),
    Vec3::new(-0.5, 0.0, -0.87),
);

/// The left hand's twin of a right-hand point in the basket (the basket is off to the left,
/// so the left hand goes a little further out than the mirror).
fn basket_left(h: (Vec3, Vec3, Vec3)) -> (Vec3, Vec3, Vec3) {
    (
        h.0 + Vec3::new(-0.2, 0.0, 0.03),
        h.1,
        Vec3::new(-h.2.x, h.2.y, h.2.z),
    )
}

/// Stooped over the basket at the feet, knees bent.
fn stoop(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.02, HIPS_HEIGHT - 0.34, 0.14),
        pitch: -44.0,
        yaw: 12.0,
        spine: [-16.0, -12.0, 0.0, -8.0],
        leg: [[75.0, 8.0, 110.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.14, 0.08, 0.0)),
            Some(Vec3::new(0.14, 0.08, 0.0)),
        ],
        knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
        ..Key::STAND
    }
}

/// Stretched up tall to the line, the head up.
fn stretch(at: f32) -> Key {
    Key {
        at,
        spine: [4.0, 4.0, 3.0, 10.0],
        ..Key::STAND
    }
}

/// Pegging out a piece: stoop to the basket at the feet, take up the linen in both hands,
/// stretch up and hold two corners to the line, peg them (the right hand pinching twice) and
/// let go.
fn hang(s: &Skeleton) -> AnimationClip {
    let secs = HANG_SECS;
    let k_at = |t: f32| t / secs;
    let peg = |dy: f32| (AT_LINE.0 + Vec3::new(0.0, dy, 0.0), AT_LINE.1, AT_LINE.2);
    let right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        at(0.55, IN_BASKET),
        at(0.7, IN_BASKET),
        at(1.05, AT_CHEST),
        at(1.4, peg(0.0)),
        at(1.6, peg(0.03)),
        at(1.75, peg(0.0)),
        at(1.9, peg(0.03)),
        at(2.0, peg(0.0)),
        at(secs, REST_R),
    ];
    let left: Vec<Waypoint> = mirrored(&[
        at(0.0, REST_R),
        at(0.0, REST_R),
        at(1.05, AT_CHEST),
        at(1.4, AT_LINE),
        at(2.05, AT_LINE),
        at(secs, REST_R),
    ])
    .into_iter()
    .enumerate()
    .map(|(i, w)| match i {
        1 => {
            let b = basket_left(IN_BASKET);
            (0.6, b.0, b.1, b.2)
        }
        _ => w,
    })
    .collect();
    reach(
        s,
        HANG_CLIP,
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            stoop(k_at(0.55)),
            stoop(k_at(0.7)),
            stretch(k_at(1.4)),
            stretch(k_at(2.0)),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.6, -0.8, 0.3)],
        &ALL,
    )
    .with_event(k_at(HANG_LINEN.1), "washing_pegged", Some("hand_r"))
    .with_curve("effort", 41, move |ph| {
        0.2 + 0.4 * bump(ph, k_at(0.65), 0.15)
    })
    .with_curve("grip", 41, move |ph| holding(ph * secs, HANG_LINEN))
}

/// Taking a piece in: reach up and unpeg it, gather it to the chest, stoop and drop it in the
/// basket at the feet.
fn take_in(s: &Skeleton) -> AnimationClip {
    let secs = TAKE_IN_SECS;
    let k_at = |t: f32| t / secs;
    let right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        at(0.4, AT_LINE),
        (
            0.55,
            AT_LINE.0 + Vec3::new(0.0, 0.03, 0.0),
            AT_LINE.1,
            AT_LINE.2,
        ),
        at(0.85, AT_CHEST),
        at(1.25, IN_BASKET),
        at(1.35, IN_BASKET),
        at(secs, REST_R),
    ];
    let b = basket_left(IN_BASKET);
    let left: Vec<Waypoint> = mirrored(&[
        at(0.0, REST_R),
        at(0.45, AT_LINE),
        at(0.55, AT_LINE),
        at(0.85, AT_CHEST),
    ])
    .into_iter()
    .chain([
        (1.28, b.0, b.1, b.2),
        (1.35, b.0, b.1, b.2),
        at(secs, REST_L),
    ])
    .collect();
    reach(
        s,
        TAKE_IN_CLIP,
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            stretch(k_at(0.45)),
            stretch(k_at(0.6)),
            stoop(k_at(1.25)),
            stoop(k_at(1.35)),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.6, -0.8, 0.3)],
        &ALL,
    )
    .with_event(k_at(TAKE_IN_LINEN.1), "washing_in_basket", Some("hand_r"))
    .with_curve("grip", 31, move |ph| holding(ph * secs, TAKE_IN_LINEN))
}

/// How closed the hands are holding the linen `t` s into a clip that holds it `(from, to)`.
pub(super) fn holding(t: f32, (from, to): (f32, f32)) -> f32 {
    smooth01((t - from + 0.1) / 0.15) * (1.0 - smooth01((t - to) / 0.15))
}

/// The bell up, swung back (right hand: fingers tipped up, so the bell hangs back) ...
const BELL_BACK: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.3, 1.55, -0.2),
    Vec3::new(0.0, 0.5, -0.87),
    Vec3::NEG_X,
);
/// ... and forward.
const BELL_FORE: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.3, 1.6, -0.31),
    Vec3::new(0.0, -0.45, -0.89),
    Vec3::NEG_X,
);
/// The rolled proclamation in the left fist at the side, pointing ahead.
const SCROLL_HELD: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.22, 0.92, -0.1),
    Vec3::new(0.05, -1.0, -0.15),
    Vec3::X,
);

/// Ringing the handbell: held up at the head's height out to the right and swung to and fro
/// on the wrist (`bell_ring` at each end), the rolled proclamation in the left hand, the head
/// up and calling.
fn bell(s: &Skeleton) -> AnimationClip {
    let secs = 1.6;
    let right: Vec<Waypoint> = vec![
        at(0.0, BELL_BACK),
        at(0.4, BELL_FORE),
        at(0.8, BELL_BACK),
        at(1.2, BELL_FORE),
        at(secs, BELL_BACK),
    ];
    let left: Vec<Waypoint> = vec![at(0.0, SCROLL_HELD), at(secs, SCROLL_HELD)];
    let k_at = |t: f32| t / secs;
    let mut clip = reach(
        s,
        BELL_CLIP,
        secs,
        true,
        vec![
            lean(0.0, [2.0, 3.0, 1.0, 9.0]),
            lean(0.25, [2.5, 3.5, 1.0, 10.0]),
            lean(0.5, [2.0, 3.0, 1.0, 9.0]),
            lean(0.75, [2.5, 3.5, 1.0, 10.0]),
            lean(1.0, [2.0, 3.0, 1.0, 9.0]),
        ],
        [Some(left), Some(right)],
        [ELBOWS[0], Vec3::new(0.9, -0.4, 0.2)],
        &UPPER,
    );
    for t in [0.0, 0.4, 0.8, 1.2] {
        clip = clip.with_event(k_at(t), "bell_ring", Some("hand_r"));
    }
    clip.with_curve("grip", 2, |_| 1.0)
        .with_curve("shout", 49, |ph| {
            0.35 + 0.5 * (bump(ph, 0.2, 0.12) + bump(ph, 0.7, 0.12)).min(1.0)
        })
}

/// The right hand holding the proclamation's top corner, fingers up, the palm toward the
/// reader (the left mirrored).
const READ_HAND: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.16, 1.3, -0.36),
    Vec3::new(0.15, 0.85, -0.5),
    Vec3::new(-0.3, 0.45, 0.84),
);

/// Reading out: the proclamation held open at the chest in both hands, the head bowed over
/// it and talking, looking up now and then.
fn read(s: &Skeleton) -> AnimationClip {
    let secs = 4.0;
    let right: Vec<Waypoint> = vec![
        at(0.0, READ_HAND),
        (
            2.0,
            READ_HAND.0 + Vec3::new(0.0, 0.02, -0.01),
            READ_HAND.1,
            READ_HAND.2,
        ),
        at(secs, READ_HAND),
    ];
    let left = mirrored(&right);
    reach(
        s,
        READ_CLIP,
        secs,
        true,
        vec![
            lean(0.0, [1.0, 1.0, -6.0, -12.0]),
            lean(0.55, [1.0, 1.0, -6.0, -13.0]),
            lean(0.7, [1.0, 2.0, 0.0, 6.0]),
            lean(0.82, [1.0, 1.0, -6.0, -12.0]),
            lean(1.0, [1.0, 1.0, -6.0, -12.0]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("shout", 81, |ph| {
        // Speaking: the mouth working, loudest when looking up.
        let words = 0.5 + 0.5 * (ph * std::f32::consts::TAU * 9.0).sin();
        0.22 + 0.25 * words + 0.3 * bump(ph, 0.7, 0.08)
    })
}

/// Unrolling the proclamation: the rolled paper brought up in the left hand to the right in
/// front of the chest, then the hands drawn apart to hold it open (`roll_up` runs it back to
/// the left fist at the side).
fn unroll(s: &Skeleton, name: &str, back: bool) -> AnimationClip {
    let secs = UNROLL_SECS;
    let met_r = (Vec3::new(0.04, 1.27, -0.33), READ_HAND.1, READ_HAND.2);
    let met_l = (
        Vec3::new(-0.04, 1.25, -0.33),
        Vec3::new(-READ_HAND.1.x, READ_HAND.1.y, READ_HAND.1.z),
        Vec3::new(-READ_HAND.2.x, READ_HAND.2.y, READ_HAND.2.z),
    );
    let read_l = (
        Vec3::new(-READ_HAND.0.x, READ_HAND.0.y, READ_HAND.0.z),
        met_l.1,
        met_l.2,
    );
    let mut right: Vec<Waypoint> = vec![
        at(0.0, REST_R),
        at(0.45, met_r),
        at(0.55, met_r),
        at(1.0, READ_HAND),
        at(secs, READ_HAND),
    ];
    let mut left: Vec<Waypoint> = vec![
        at(0.0, SCROLL_HELD),
        at(0.4, met_l),
        at(0.55, met_l),
        at(1.0, read_l),
        at(secs, read_l),
    ];
    let mut keys = vec![
        Key {
            at: 0.0,
            ..Key::STAND
        },
        lean(0.5, [1.0, 1.0, -4.0, -8.0]),
        lean(1.0, [1.0, 1.0, -6.0, -12.0]),
    ];
    if back {
        for p in [&mut right, &mut left] {
            p.reverse();
            for w in p.iter_mut() {
                w.0 = secs - w.0;
            }
        }
        keys.reverse();
        for k in keys.iter_mut() {
            k.at = 1.0 - k.at;
        }
    }
    let event = if back {
        "scroll_closed"
    } else {
        "scroll_opened"
    };
    let when = if back { SCROLL_CLOSES } else { SCROLL_OPENS };
    reach_then(
        s,
        name,
        secs,
        false,
        keys,
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.7, 0.2), Vec3::new(0.7, -0.7, 0.2)],
        &UPPER,
        |pose| pose,
    )
    .with_event(when / secs, event, Some("hand_l"))
    .with_curve("grip", 2, |_| 1.0)
}

/// The town's layers over `base`: washing over the whole body, the washing on the hip over
/// the left arm, the bell and the reading over the upper body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, WASH_CLIP, &["hips"], WASHING);
    let base = layer(base, LAUNDRY_CLIP, &["clavicle_l"], CARRYING_LAUNDRY);
    let base = layer(base, BELL_CLIP, &["spine"], RINGING);
    layer(base, READ_CLIP, &["spine"], READING)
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

    #[test]
    fn a_washer_kneels_with_the_hands_down_on_the_board_and_beats_from_the_shoulder() {
        let s = super::super::skeleton();
        let m = posed(&s, &clip(&s, WASH_CLIP), 0.5);
        let hips = m[s.bone("hips")].t;
        assert!(hips.y < 0.7, "kneeling: hips {hips}");
        for hand in ["hand_l", "hand_r"] {
            let w = m[s.bone(hand)].t;
            assert!(
                w.y < 0.45 && w.z < -0.25,
                "{hand} down ahead on the board: {w}"
            );
        }
        let beat = clip(&s, BEAT_CLIP);
        let up = posed(&s, &beat, 0.3)[s.bone("hand_r")].t;
        let down = posed(&s, &beat, 0.45)[s.bone("hand_r")].t;
        // (Keyed over the trunk only: sampled alone the hips stand, so measure the swing.)
        assert!(
            up.distance(down) > 0.4,
            "the bat swung up {up} and down {down}"
        );
    }

    #[test]
    fn pegging_out_reaches_the_line_and_taking_in_stoops_to_the_basket() {
        let s = super::super::skeleton();
        let m = posed(&s, &clip(&s, HANG_CLIP), 1.5);
        for hand in ["hand_l", "hand_r"] {
            let w = m[s.bone(hand)].t;
            assert!(w.y > 1.55 && w.z < -0.25, "{hand} up at the line: {w}");
        }
        let (l, r) = (m[s.bone("hand_l")].t, m[s.bone("hand_r")].t);
        assert!(r.x - l.x > 0.35, "two corners apart: {l} {r}");
        let m = posed(&s, &clip(&s, TAKE_IN_CLIP), 1.3);
        let w = m[s.bone("hand_r")].t;
        assert!(
            w.y < 0.6 && w.x < 0.0,
            "into the basket at the left foot: {w}"
        );
    }

    #[test]
    fn the_crier_rings_high_and_reads_at_the_chest() {
        let s = super::super::skeleton();
        let bell = clip(&s, BELL_CLIP);
        let head = posed(&s, &bell, 0.0)[s.bone("head")].t;
        for t in [0.0, 0.4] {
            let w = posed(&s, &bell, t)[s.bone("hand_r")].t;
            assert!(
                w.y > head.y - 0.25 && w.x > 0.15,
                "the bell up by the head: {w}"
            );
        }
        let m = posed(&s, &clip(&s, READ_CLIP), 1.0);
        let (l, r) = (m[s.bone("hand_l")].t, m[s.bone("hand_r")].t);
        assert!(
            (1.1..1.45).contains(&l.y) && (1.1..1.45).contains(&r.y),
            "held at the chest: {l} {r}"
        );
        assert!(
            r.x - l.x > 0.22 && l.z < -0.2,
            "open between the hands, out ahead"
        );
        let up = clip(&s, UNROLL_CLIP);
        let met = posed(&s, &up, 0.5);
        let gap = met[s.bone("hand_r")].t.x - met[s.bone("hand_l")].t.x;
        assert!(gap < 0.15, "the hands meet to unroll it: {gap}");
    }
}
