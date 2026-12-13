//! The farming year and fetching water ([`crate::fields`]): a sower walking the land with the
//! seed-lip on the belly, casting a handful out to the right at each pass (`sow`); a reaper
//! stooped in the standing corn, the left hand gathering a handful and the sickle drawn
//! through under it, the cut laid aside (`reap`); a binder stooped behind, sweeping the cut
//! together (`bind`) and tying each sheaf with a band of straw and laying it down (trigger
//! `bind`); the reapers and binders keep their stoop through the short step on, and a hoer
//! keeps the hoe; one winding the bucket up at the well, both hands on the windlass handle
//! (`draw`); one kneeling at the water's edge dipping a pail in each hand in turn (`dip`);
//! the full pails carried home at arm's length (`carry_water`) and set down at the door
//! (trigger `set_down_pails`).
//!
//! The game raises [`SOW`], [`REAP`], [`BIND`], [`DRAW`], [`DIP`] and [`CARRY_WATER`] (0 or
//! 1, and the chores' `hoe`); the module eases its own copies and says what is in hand.

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::town::{ALL, holding, kneeling, mirrored};
use super::water::layer;
use super::*;

/// Sowing, reaping, binding, drawing at the well, dipping at the water, carrying the water
/// (the game's, 0 or 1).
pub const SOW: &str = "sow";
pub const REAP: &str = "reap";
pub const BIND: &str = "bind";
pub const DRAW: &str = "draw";
pub const DIP: &str = "dip";
pub const CARRY_WATER: &str = "carry_water";

/// The eased copies and layer weights (this module's, 0..1).
pub const SOWING: &str = "sowing";
pub const REAPING: &str = "reaping";
pub const BINDING: &str = "binding";
pub const DRAWING: &str = "drawing";
pub const DIPPING: &str = "dipping";
pub const CARRYING_WATER: &str = "carrying_water";
/// Stooped still through the step on between bouts of reaping or binding (0..1).
pub const STOOPED_STEP: &str = "stooped_step";
/// At the work lately, through the steps (this module's, 0 or 1): the sickle, the hoe kept.
pub const REAP_HELD: &str = "reap_held";
pub const BIND_HELD: &str = "bind_held";
pub const HOE_HELD: &str = "hoe_held";
/// In hand (this module's, 0 or 1): a sheaf being bound, the pails and whether they are full.
pub const HOLDING_SHEAF: &str = "holding_sheaf";
pub const HOLDING_PAILS: &str = "holding_pails";
pub const PAILS_FULL: &str = "pails_full";

/// The game's parameters and the eased copies (the reaping and binding ease quicker, so the
/// legs step on promptly).
pub const FIELDS: [(&str, &str); 4] = [
    (SOW, SOWING),
    (DRAW, DRAWING),
    (DIP, DIPPING),
    (CARRY_WATER, CARRYING_WATER),
];
pub const FIELDS_QUICK: [(&str, &str); 2] = [(REAP, REAPING), (BIND, BINDING)];

/// Overlays ([`crate::fields`] plays them on the game's triggers).
pub const BIND_CLIP: &str = "bind_sheaf";
pub const SET_DOWN_PAILS_CLIP: &str = "set_down_pails";
pub const BIND_SECS: f32 = 2.6;
pub const SET_DOWN_PAILS_SECS: f32 = 1.6;
/// The sheaf is in the hands from and to these times into [`BIND_CLIP`] (s); the pails are let
/// go this far into [`SET_DOWN_PAILS_CLIP`].
pub const BIND_SHEAF: (f32, f32) = (0.4, 2.15);
pub const PAILS_LET_GO: f32 = 1.0;

/// The seed-lip on the belly: its size (across, high, front to back) and its middle in the
/// hips' frame (m).
pub const SEED_LIP: Vec3 = Vec3::new(0.42, 0.13, 0.27);
pub const SEED_LIP_ON_HIPS: Vec3 = Vec3::new(-0.05, -0.01, -0.27);
/// The well's windlass before one drawing (character frame, m): where its crank arm turns on
/// the axle (the axle runs on ahead, over the well), the arm's length, and how far the handle
/// stands out from the arm toward the winder.
pub const WINDLASS: Vec3 = Vec3::new(0.08, 1.0, -0.5);
pub const CRANK_ARM: f32 = 0.2;
pub const CRANK_HANDLE: f32 = 0.26;
/// Dipping at the water's edge: the water this far below the bank, the pail going in this far
/// ahead (m).
pub const DIP_WATER_BELOW: f32 = 0.05;
pub const DIP_AHEAD: f32 = 0.66;
/// A pail (m): radius, height, and its top this far below the fist on the bail.
pub const PAIL_RADIUS: f32 = 0.13;
pub const PAIL_HEIGHT: f32 = 0.24;
pub const PAIL_BELOW_FIST: f32 = 0.1;

const SOW_CLIP: &str = "sow_cast";
const REAP_CLIP: &str = "reap_sickle";
const BIND_LOOP: &str = "bind_gather";
const STEP_CLIP: &str = "field_step";
const DRAW_CLIP: &str = "draw_windlass";
const DIP_CLIP: &str = "dip_pails";
const CARRY_CLIP: &str = "carry_pails";

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        sow(s),
        reap(s),
        gather(s),
        bind(s),
        step(s),
        draw(s),
        dip(s),
        carry(s),
        set_down(s),
    ]
}

// ---------------------------------------------------------------------------------- sowing

const SOW_SECS: f32 = 1.2;
/// The right hand in the seed-lip, taking up a handful; the left on the lip's left rim.
const IN_LIP: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.02, 1.05, -0.29),
    Vec3::new(0.0, -1.0, -0.1),
    Vec3::NEG_X,
);
const LIP_RIM: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.27, 1.07, -0.28),
    Vec3::new(0.1, -0.9, -0.4),
    Vec3::X,
);

/// Broadcast sowing over the walk: the right hand from the seed-lip, swept up and out to the
/// right, the handful flung wide as it opens (`seed_cast`), and back for the next; the left
/// steadying the lip.
fn sow(s: &Skeleton) -> AnimationClip {
    let secs = SOW_SECS;
    let k_at = |t: f32| t / secs;
    let right: Vec<Waypoint> = vec![
        at(0.0, IN_LIP),
        (
            0.28,
            Vec3::new(0.12, 1.12, -0.33),
            Vec3::new(0.4, -0.5, -0.75),
            Vec3::new(-0.6, -0.2, 0.2),
        ),
        (
            0.5,
            Vec3::new(0.45, 1.2, -0.42),
            Vec3::new(0.85, 0.1, -0.5),
            Vec3::new(0.0, -0.6, -0.8),
        ),
        (
            0.75,
            Vec3::new(0.52, 1.12, -0.24),
            Vec3::new(0.9, -0.2, 0.1),
            Vec3::new(0.0, -1.0, 0.0),
        ),
        (
            1.0,
            Vec3::new(0.14, 1.08, -0.3),
            Vec3::new(-0.2, -0.9, -0.3),
            Vec3::NEG_X,
        ),
        at(secs, IN_LIP),
    ];
    let left: Vec<Waypoint> = vec![at(0.0, LIP_RIM), at(secs, LIP_RIM)];
    reach(
        s,
        SOW_CLIP,
        secs,
        true,
        vec![
            lean(0.0, [0.0, 1.0, 0.0, -8.0]),
            lean(k_at(0.5), [1.0, 2.0, 1.0, -3.0]),
            lean(1.0, [0.0, 1.0, 0.0, -8.0]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.8, -0.5, 0.3)],
        &UPPER,
    )
    .with_event(k_at(0.5), "seed_cast", Some("hand_r"))
    .with_curve("grip", 37, move |ph| {
        // A handful closed in the fist, flung open at the cast, taken again in the lip.
        1.0 - smooth01((ph - k_at(0.4)) / k_at(0.12)) + smooth01((ph - k_at(0.95)) / k_at(0.2))
    })
}

// ------------------------------------------------------------------- reaping and binding

const REAP_SECS: f32 = 2.0;
const GATHER_SECS: f32 = 2.4;

/// Stooped low in the corn, the left foot forward, knees bent (`dip` lower still).
fn field_stoop(at: f32, dip: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.76 - 0.05 * dip, 0.13 + 0.02 * dip),
        pitch: -52.0 - 6.0 * dip,
        spine: [-10.0 - 3.0 * dip, -8.0 - 2.0 * dip, 8.0, 6.0],
        leg: [[50.0, 10.0, 55.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.18, 0.08, -0.08)),
            Some(Vec3::new(0.19, 0.08, 0.1)),
        ],
        knee: [Vec3::new(-0.3, 0.0, -1.0), Vec3::new(0.3, 0.0, -1.0)],
        effort: 0.3,
        ..Key::STAND
    }
}

/// The sickle in the right fist, the hand down, its handle pointing ahead and to the left so
/// the blade's curve lies flat under the left hand's handful.
const SICKLE_HAND: (Vec3, Vec3) = (Vec3::new(0.1, -0.95, -0.2), Vec3::new(-0.8, -0.2, 0.5));
/// The left hand closing on the standing corn, and laying the cut aside.
const GRASP: (Vec3, Vec3) = (Vec3::new(0.1, -0.75, -0.65), Vec3::X);

/// Reaping: the left hand reaches into the standing corn and closes on a handful, the sickle
/// is drawn through under it from the right (`sickle_cut`), and the cut handful is laid aside
/// to the left.
fn reap(s: &Skeleton) -> AnimationClip {
    let secs = REAP_SECS;
    let k_at = |t: f32| t / secs;
    let r = |t: f32, w: Vec3| (t, w, SICKLE_HAND.0, SICKLE_HAND.1);
    let l = |t: f32, w: Vec3| (t, w, GRASP.0, GRASP.1);
    let right: Vec<Waypoint> = vec![
        r(0.0, Vec3::new(0.36, 0.52, -0.42)),
        r(0.45, Vec3::new(0.42, 0.47, -0.5)),
        r(0.8, Vec3::new(0.0, 0.42, -0.52)),
        r(1.1, Vec3::new(0.14, 0.56, -0.42)),
        r(secs, Vec3::new(0.36, 0.52, -0.42)),
    ];
    let lay = (
        Vec3::new(-0.46, 0.4, -0.34),
        Vec3::new(-0.3, -0.9, -0.2),
        Vec3::X,
    );
    let left: Vec<Waypoint> = vec![
        l(0.0, Vec3::new(-0.12, 0.52, -0.6)),
        l(0.35, Vec3::new(-0.1, 0.45, -0.64)),
        l(0.9, Vec3::new(-0.1, 0.46, -0.63)),
        l(1.15, Vec3::new(-0.22, 0.62, -0.5)),
        at(1.5, lay),
        at(1.7, lay),
        l(secs, Vec3::new(-0.12, 0.52, -0.6)),
    ];
    reach(
        s,
        REAP_CLIP,
        secs,
        true,
        vec![
            field_stoop(0.0, 0.0),
            field_stoop(k_at(0.45), 0.4),
            field_stoop(k_at(0.8), 1.0),
            field_stoop(k_at(1.5), 0.3),
            field_stoop(1.0, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.8, -0.5, 0.3)],
        &ALL,
    )
    .with_event(k_at(0.7), "sickle_cut", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("effort", 41, move |ph| {
        0.3 + 0.45 * bump(ph, k_at(0.7), 0.12)
    })
    .with_curve("grip", 41, move |ph| {
        1.0 - 0.6 * bump(ph, k_at(1.6), 0.08) - 0.3 * bump(ph, k_at(0.05), 0.08)
    })
}

/// A binder's hand in the cut corn on the ground: fingers down and ahead, palm inward.
fn sweep(t: f32, x: f32, y: f32, z: f32) -> Waypoint {
    (
        t,
        Vec3::new(x, y, z),
        Vec3::new(0.15, -0.8, -0.5),
        Vec3::NEG_X,
    )
}

/// Binding: stooped behind the reapers, sweeping the cut corn together into an armful with
/// both hands and pressing it.
fn gather(s: &Skeleton) -> AnimationClip {
    let secs = GATHER_SECS;
    let k_at = |t: f32| t / secs;
    let right: Vec<Waypoint> = vec![
        sweep(0.0, 0.38, 0.32, -0.5),
        sweep(0.9, 0.11, 0.33, -0.46),
        sweep(1.2, 0.12, 0.29, -0.47),
        sweep(1.6, 0.2, 0.38, -0.44),
        sweep(secs, 0.38, 0.32, -0.5),
    ];
    let left = mirrored(&right);
    reach(
        s,
        BIND_LOOP,
        secs,
        true,
        vec![
            field_stoop(0.0, 0.6),
            field_stoop(k_at(0.9), 1.0),
            field_stoop(k_at(1.2), 1.0),
            field_stoop(1.0, 0.6),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 0.3)
}

/// Half up from the stoop, the armful held across against the thighs to tie.
fn half_up(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.86, 0.08),
        pitch: -26.0,
        spine: [-8.0, -6.0, 4.0, -6.0],
        leg: [[30.0, 8.0, 35.0, 0.0]; 2],
        plant: field_stoop(0.0, 0.0).plant,
        knee: field_stoop(0.0, 0.0).knee,
        effort: 0.35,
        ..Key::STAND
    }
}

/// Tying a sheaf: the armful gathered up off the ground in both hands, held across against
/// the thighs, the band of straw passed round it by the right hand, twisted and tucked
/// (`sheaf_bound`), and the sheaf laid down ahead (`sheaf_laid`).
fn bind(s: &Skeleton) -> AnimationClip {
    let secs = BIND_SECS;
    let k_at = |t: f32| t / secs;
    let hold_l = (
        Vec3::new(-0.22, 0.79, -0.34),
        Vec3::new(0.3, -0.6, -0.75),
        Vec3::X,
    );
    let tie = |t: f32, w: Vec3| (t, w, Vec3::new(-0.2, -0.6, -0.75), Vec3::NEG_X);
    let right: Vec<Waypoint> = vec![
        sweep(0.0, 0.3, 0.32, -0.5),
        sweep(0.4, 0.14, 0.27, -0.5),
        tie(0.85, Vec3::new(0.12, 0.8, -0.36)),
        tie(1.1, Vec3::new(0.16, 0.68, -0.27)),
        tie(1.3, Vec3::new(0.06, 0.9, -0.43)),
        tie(1.5, Vec3::new(-0.02, 0.8, -0.37)),
        tie(1.6, Vec3::new(0.03, 0.83, -0.39)),
        tie(1.75, Vec3::new(-0.02, 0.8, -0.37)),
        sweep(2.05, 0.15, 0.31, -0.56),
        sweep(2.2, 0.15, 0.31, -0.56),
        sweep(secs, 0.3, 0.32, -0.5),
    ];
    let left: Vec<Waypoint> =
        mirrored(&[sweep(0.0, 0.3, 0.32, -0.5), sweep(0.4, 0.14, 0.27, -0.5)])
            .into_iter()
            .chain([at(0.85, hold_l), at(1.8, hold_l)])
            .chain(mirrored(&[
                sweep(2.05, 0.15, 0.31, -0.56),
                sweep(2.2, 0.15, 0.31, -0.56),
                sweep(secs, 0.3, 0.32, -0.5),
            ]))
            .collect();
    reach(
        s,
        BIND_CLIP,
        secs,
        false,
        vec![
            field_stoop(0.0, 0.6),
            field_stoop(k_at(0.4), 1.0),
            half_up(k_at(0.85)),
            half_up(k_at(1.8)),
            field_stoop(k_at(2.05), 1.0),
            field_stoop(k_at(2.2), 1.0),
            field_stoop(1.0, 0.6),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.7, -0.6, 0.3)],
        &ALL,
    )
    .with_event(k_at(1.75), "sheaf_bound", Some("hand_r"))
    .with_event(k_at(BIND_SHEAF.1), "sheaf_laid", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("effort", 41, move |ph| {
        0.3 + 0.4 * bump(ph, k_at(0.6), 0.1) + 0.3 * bump(ph, k_at(1.6), 0.08)
    })
    .with_curve("grip", 41, move |ph| {
        0.3 + 0.7 * holding(ph * secs, (BIND_SHEAF.0 - 0.05, BIND_SHEAF.1))
    })
}

/// Stepping on through the corn still stooped (over the legs' walk), the sickle and the
/// handful low.
fn step(s: &Skeleton) -> AnimationClip {
    let secs = 1.0;
    let right: Vec<Waypoint> = vec![
        (
            0.0,
            Vec3::new(0.28, 0.68, -0.32),
            SICKLE_HAND.0,
            SICKLE_HAND.1,
        ),
        (
            secs,
            Vec3::new(0.28, 0.68, -0.32),
            SICKLE_HAND.0,
            SICKLE_HAND.1,
        ),
    ];
    let left: Vec<Waypoint> = vec![
        (0.0, Vec3::new(-0.22, 0.72, -0.33), GRASP.0, GRASP.1),
        (secs, Vec3::new(-0.22, 0.72, -0.33), GRASP.0, GRASP.1),
    ];
    reach(
        s,
        STEP_CLIP,
        secs,
        true,
        vec![
            lean(0.0, [-18.0, -16.0, 6.0, 8.0]),
            lean(1.0, [-18.0, -16.0, 6.0, 8.0]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.6, 0.3), Vec3::new(0.8, -0.5, 0.3)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.9)
}

// ------------------------------------------------------------------------ fetching water

const DRAW_TURN_SECS: f32 = 1.6;

/// Where a hand is on the windlass handle (character frame), the crank turned to `angle`
/// (radians from pointing right, the winder turning it clockwise as they see it), `out` along
/// the handle from the arm.
pub fn crank_handle(angle: f32, out: f32) -> Vec3 {
    WINDLASS + Vec3::new(angle.cos(), angle.sin(), 0.0) * CRANK_ARM + Vec3::Z * out
}

/// Winding at the well: both hands on the windlass handle (the right at its end, the left
/// inboard), turned round clockwise as the winder sees it, a turn each
/// [`DRAW_TURN_SECS`], the body heaving with it.
fn draw(s: &Skeleton) -> AnimationClip {
    let secs = DRAW_TURN_SECS;
    let steps = 12;
    let hand = |out: f32, palm: Vec3| -> Vec<Waypoint> {
        (0..=steps)
            .map(|i| {
                let ph = i as f32 / steps as f32;
                let angle = std::f32::consts::FRAC_PI_2 - ph * std::f32::consts::TAU;
                (
                    ph * secs,
                    crank_handle(angle, out) + Vec3::Y * 0.085,
                    Vec3::new(0.0, -1.0, -0.05),
                    palm,
                )
            })
            .collect()
    };
    let heave = |ph: f32| {
        // Down on the far side of the turn (the arm going down on the right), pulling back as
        // it comes up toward the body.
        let angle = std::f32::consts::FRAC_PI_2 - ph * std::f32::consts::TAU;
        Key {
            at: ph,
            hips: Vec3::new(0.0, 0.94 + 0.02 * angle.sin(), 0.05 + 0.02 * angle.cos()),
            pitch: -10.0 + 4.0 * angle.cos(),
            spine: [-4.0, -3.0 + 2.0 * angle.sin(), 4.0, -10.0],
            leg: [[12.0, 5.0, 16.0, 0.0]; 2],
            plant: [
                None,
                None,
                Some(Vec3::new(-0.15, 0.08, -0.02)),
                Some(Vec3::new(0.17, 0.08, 0.08)),
            ],
            knee: [Vec3::new(-0.2, 0.0, -1.0), Vec3::new(0.2, 0.0, -1.0)],
            effort: 0.45 + 0.2 * (-angle.sin()).max(0.0),
            ..Key::STAND
        }
    };
    let keys = (0..=8).map(|i| heave(i as f32 / 8.0)).collect();
    reach(
        s,
        DRAW_CLIP,
        secs,
        true,
        keys,
        [
            Some(hand(CRANK_HANDLE * 0.42, Vec3::X)),
            Some(hand(CRANK_HANDLE * 0.85, Vec3::NEG_X)),
        ],
        [Vec3::new(-0.6, -0.8, 0.4), Vec3::new(0.7, -0.7, 0.3)],
        &ALL,
    )
    .with_event(0.0, "windlass_turn", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 33, move |ph| heave(ph).effort)
}

/// A pail stood on the ground at the right side by its bail (the wrist, fingers, palm).
const PAIL_BY_R: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.34, PAIL_HEIGHT + PAIL_BELOW_FIST + 0.085, -0.14),
    Vec3::new(0.0, -1.0, 0.0),
    Vec3::NEG_X,
);

/// Kneeling on the bank, leaned out over the water.
fn at_the_edge(at: f32, out: f32) -> Key {
    Key {
        pitch: -50.0 - 12.0 * out,
        spine: [-10.0 - 6.0 * out, -8.0 - 6.0 * out, 6.0, -8.0],
        hips: Vec3::new(0.0, 0.54, 0.15 - 0.04 * out),
        ..kneeling(at, 0.0)
    }
}

/// One pail's dip, from `t0` (right hand: the left is mirrored): taken up from the side,
/// leaned out and tipped into the water ahead, held as it fills, lifted out and stood back.
fn dip_one(t0: f32) -> Vec<Waypoint> {
    let water = Vec3::new(
        0.12,
        -DIP_WATER_BELOW + 0.12 + PAIL_BELOW_FIST + 0.085,
        -DIP_AHEAD,
    );
    let tipped = Vec3::new(0.0, -0.8, -0.6);
    vec![
        at(t0, PAIL_BY_R),
        (
            t0 + 0.5,
            Vec3::new(0.2, 0.5, -0.5),
            Vec3::new(0.0, -1.0, -0.1),
            Vec3::NEG_X,
        ),
        (t0 + 1.0, water, tipped, Vec3::NEG_X),
        (
            t0 + 1.7,
            water + Vec3::new(0.0, -0.02, 0.0),
            Vec3::new(0.0, -1.0, -0.1),
            Vec3::NEG_X,
        ),
        (
            t0 + 2.2,
            Vec3::new(0.2, 0.52, -0.48),
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::NEG_X,
        ),
        at(t0 + 2.8, PAIL_BY_R),
    ]
}

/// Dipping at the water's edge: kneeling, a pail in each hand by its bail, the right dipped
/// and filled and stood back, then the left (`pail_dipped` as each goes in).
fn dip(s: &Skeleton) -> AnimationClip {
    let secs = 6.0;
    let k_at = |t: f32| t / secs;
    let mut right = dip_one(0.0);
    right.push(at(secs, PAIL_BY_R));
    let mut left = vec![at(0.0, PAIL_BY_R)];
    left.extend(dip_one(3.0));
    left.push(at(secs, PAIL_BY_R));
    let left = mirrored(&left);
    let out = |t: f32, o: f32| at_the_edge(k_at(t), o);
    reach(
        s,
        DIP_CLIP,
        secs,
        true,
        vec![
            out(0.0, 0.0),
            out(1.0, 1.0),
            out(1.7, 1.0),
            out(2.6, 0.0),
            out(3.0, 0.0),
            out(4.0, 1.0),
            out(4.7, 1.0),
            out(5.6, 0.0),
            out(secs, 0.0),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.7, -0.4, 0.5), Vec3::new(0.7, -0.4, 0.5)],
        &ALL,
    )
    .with_event(k_at(1.0), "pail_dipped", Some("hand_r"))
    .with_event(k_at(4.0), "pail_dipped", Some("hand_l"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 61, move |ph| {
        0.25 + 0.35 * (bump(ph, k_at(2.0), 0.06) + bump(ph, k_at(5.0), 0.06)).min(1.0)
    })
}

/// A full pail hanging at arm's length at the right side.
const PAIL_CARRIED: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.26, 0.9, -0.02),
    Vec3::new(0.06, -1.0, 0.0),
    Vec3::NEG_X,
);

/// Carrying the water home over the walk: a full pail at arm's length in each hand, the arms
/// straight and a little out, swinging only a little.
fn carry(s: &Skeleton) -> AnimationClip {
    let secs = 1.0;
    let swing = |t: f32, dz: f32| {
        (
            t,
            PAIL_CARRIED.0 + Vec3::new(0.0, 0.0, dz),
            PAIL_CARRIED.1,
            PAIL_CARRIED.2,
        )
    };
    let right: Vec<Waypoint> = vec![swing(0.0, 0.015), swing(0.5, -0.015), swing(secs, 0.015)];
    let left = mirrored(&[swing(0.0, -0.015), swing(0.5, 0.015), swing(secs, -0.015)]);
    reach(
        s,
        CARRY_CLIP,
        secs,
        true,
        vec![
            lean(0.0, [1.5, 1.0, 0.0, -2.0]),
            lean(1.0, [1.5, 1.0, 0.0, -2.0]),
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.4, -0.3, 1.0), Vec3::new(0.4, -0.3, 1.0)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 1.0)
    .with_curve("effort", 2, |_| 0.3)
}

/// Squatting with the knees apart to stand the pails down at the sides.
fn squat(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.58, 0.12),
        pitch: -30.0,
        spine: [-8.0, -6.0, 4.0, -8.0],
        leg: [[85.0, 12.0, 115.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.17, 0.08, -0.02)),
            Some(Vec3::new(0.17, 0.08, -0.02)),
        ],
        knee: [Vec3::new(-0.4, 0.0, -1.0), Vec3::new(0.4, 0.0, -1.0)],
        effort: 0.4,
        ..Key::STAND
    }
}

/// Setting the pails down at the door: a squat, the pails stood on the ground at the sides
/// (`pails_set_down`), let go, and up.
fn set_down(s: &Skeleton) -> AnimationClip {
    let secs = SET_DOWN_PAILS_SECS;
    let k_at = |t: f32| t / secs;
    let down = (
        Vec3::new(0.3, PAIL_BY_R.0.y, -0.08),
        PAIL_BY_R.1,
        PAIL_BY_R.2,
    );
    let right: Vec<Waypoint> = vec![
        at(0.0, PAIL_CARRIED),
        at(0.75, down),
        at(PAILS_LET_GO, down),
        at(secs, REST_R),
    ];
    let left = mirrored(&[
        at(0.0, PAIL_CARRIED),
        at(0.75, down),
        at(PAILS_LET_GO, down),
    ])
    .into_iter()
    .chain([at(secs, REST_L)])
    .collect();
    reach(
        s,
        SET_DOWN_PAILS_CLIP,
        secs,
        false,
        vec![
            Key {
                at: 0.0,
                ..Key::STAND
            },
            squat(k_at(0.75)),
            squat(k_at(PAILS_LET_GO)),
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(left), Some(right)],
        [Vec3::new(-0.6, -0.4, 0.6), Vec3::new(0.6, -0.4, 0.6)],
        &ALL,
    )
    .with_event(k_at(0.78), "pails_set_down", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("grip", 31, move |ph| {
        1.0 - smooth01((ph * secs - PAILS_LET_GO + 0.05) / 0.15)
    })
}

/// The fields' and the well's layers over `base`: reaping, binding, drawing and dipping over
/// the whole body; the stooped step, sowing and carrying water over the upper body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, REAP_CLIP, &["hips"], REAPING);
    let base = layer(base, BIND_LOOP, &["hips"], BINDING);
    let base = layer(base, STEP_CLIP, &["spine"], STOOPED_STEP);
    let base = layer(base, SOW_CLIP, &["spine"], SOWING);
    let base = layer(base, DRAW_CLIP, &["hips"], DRAWING);
    let base = layer(base, DIP_CLIP, &["hips"], DIPPING);
    layer(base, CARRY_CLIP, &["spine"], CARRYING_WATER)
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
    fn a_reaper_stoops_low_and_draws_the_sickle_across_under_the_handful() {
        let s = super::super::skeleton();
        let reap = clip(&s, REAP_CLIP);
        let m = posed(&s, &reap, 0.8);
        let hips = m[s.bone("hips")].t;
        assert!(hips.y < 0.8, "stooped: hips {hips}");
        let (l, r) = (m[s.bone("hand_l")].t, m[s.bone("hand_r")].t);
        assert!(
            l.y < 0.6 && r.y < 0.6,
            "both hands low in the corn: {l} {r}"
        );
        let start = posed(&s, &reap, 0.45)[s.bone("hand_r")].t;
        assert!(
            start.x - r.x > 0.3,
            "the cut sweeps right to left: {start} {r}"
        );
        // The binder lifts the sheaf up off the ground to tie it.
        let bind = clip(&s, BIND_CLIP);
        let low = posed(&s, &bind, 0.4)[s.bone("hand_l")].t;
        let tying = posed(&s, &bind, 1.2)[s.bone("hand_l")].t;
        assert!(tying.y - low.y > 0.35, "lifted to tie: {low} {tying}");
    }

    #[test]
    fn the_windlass_handle_goes_round_and_the_dipper_reaches_the_water() {
        let s = super::super::skeleton();
        let draw = clip(&s, DRAW_CLIP);
        let ys: Vec<f32> = (0..8)
            .map(|i| {
                posed(&s, &draw, i as f32 * DRAW_TURN_SECS / 8.0)[s.bone("hand_r")]
                    .t
                    .y
            })
            .collect();
        let (lo, hi) = ys
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), &y| (a.min(y), b.max(y)));
        assert!(
            hi - lo > 0.3,
            "the handle goes up and down a whole turn: {ys:?}"
        );
        let dip = clip(&s, DIP_CLIP);
        let m = posed(&s, &dip, 1.3);
        let r = m[s.bone("hand_r")].t;
        assert!(
            r.z < -0.6 && r.y < 0.4,
            "the right pail out ahead and down at the water: {r}"
        );
        let l = m[s.bone("hand_l")].t;
        assert!(l.x < -0.25 && l.z > -0.3, "the left pail stood by: {l}");
    }

    #[test]
    fn the_sower_flings_out_to_the_right_and_the_carrier_holds_the_pails_low() {
        let s = super::super::skeleton();
        let sow = clip(&s, SOW_CLIP);
        let lip = posed(&s, &sow, 0.0)[s.bone("hand_r")].t;
        let cast = posed(&s, &sow, 0.5)[s.bone("hand_r")].t;
        assert!(cast.x - lip.x > 0.3, "cast out wide: {lip} {cast}");
        let m = posed(&s, &clip(&s, CARRY_CLIP), 0.0);
        let (l, r) = (m[s.bone("hand_l")].t, m[s.bone("hand_r")].t);
        assert!(
            l.y < 0.95 && r.y < 0.95 && r.x - l.x > 0.4,
            "at arm's length: {l} {r}"
        );
        let down = posed(&s, &clip(&s, SET_DOWN_PAILS_CLIP), 0.85);
        let w = down[s.bone("hand_r")].t;
        assert!(w.y < 0.5, "the pail stood on the ground: {w}");
    }
}
