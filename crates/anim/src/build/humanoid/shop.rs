//! Shop fronts ([`crate::shop`] plays them): a shopkeeper at the window board outside the
//! shop, and buyers carrying home what they bought.
//!
//! The keeper stands [`KEEPER_OUT`] out from the wall facing the street, just past the near
//! end of the board, which runs [`BOARD_LENGTH`] along the wall to the keeper's right, its top
//! [`BOARD_TOP`] high and [`BOARD_DEPTH`] deep. Closed, the board is the shutter, stood up
//! against the wall on its hinge at the board's height.
//!
//! * `open_shutter` turns to the shutter, takes its top edge and pulls it down and out onto
//!   its brackets ([`SHUTTER_SECS`]); `close_shutter` lifts it back up.
//! * `lay_out` sets a piece from the arms onto the board ([`LAY_SECS`]), at the next of
//!   [`BOARD_SPOTS`] each time; `take_in_ware` takes them back up into the arms, the last first.
//! * `serve_board` takes the last piece laid (the farthest out along the board) off it and
//!   holds it out to a buyer standing [`BUYER_OUT`] out from the wall before the board ([`SERVE_BOARD_SECS`], handed at
//!   [`BOARD_HANDED`], the `ware_handed` event).
//! * `carry_loaf` (the game's) carries a loaf under the left arm, `carry_parcel` a small
//!   parcel held before the chest in both hands ([`CARRYING_LOAF`], [`CARRYING_PARCEL`]).

use super::market::{REST_R, Waypoint, at, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The board: its top's height, its length along the wall and its depth out from it (m,
/// before a 1.8 m keeper).
pub const BOARD_TOP: f32 = 0.86;
pub const BOARD_LENGTH: f32 = 1.5;
pub const BOARD_DEPTH: f32 = 0.4;
/// How far out from the wall the keeper stands, and where the board's near end is (to the
/// keeper's right, m).
pub const KEEPER_OUT: f32 = 0.55;
pub const BOARD_FROM: f32 = 0.2;
/// Where the pieces are set on the board, in the keeper's frame (+X right, -Z ahead, so the
/// wall is at +Z [`KEEPER_OUT`]): the first nearest.
pub const BOARD_SPOTS: [Vec3; 3] = [
    Vec3::new(0.36, BOARD_TOP, 0.32),
    Vec3::new(0.58, BOARD_TOP, 0.33),
    Vec3::new(0.8, BOARD_TOP, 0.34),
];
/// Where the buyer stands: out from the wall, before the board.
pub const BUYER_OUT: f32 = 1.05;
pub const SHUTTER_CLIPS: [&str; 2] = ["open_shutter", "close_shutter"];
pub const SHUTTER_SECS: f32 = 1.4;
/// When the shutter is down on its brackets (opening) or up against the wall (closing), s.
pub const SHUTTER_DONE: f32 = 1.0;
/// Setting a piece down at each spot, and taking each back up.
pub const LAY_CLIPS: [&str; 3] = ["lay_out_0", "lay_out_1", "lay_out_2"];
pub const TAKE_CLIPS: [&str; 3] = ["take_in_0", "take_in_1", "take_in_2"];
pub const LAY_SECS: f32 = 2.0;
/// When a piece leaves the hand onto the board, or leaves the board into the hand (s).
pub const LAID: f32 = 1.05;
/// Serving the piece at each spot.
pub const SERVE_BOARD_CLIPS: [&str; 3] = ["serve_board_0", "serve_board_1", "serve_board_2"];
pub const SERVE_BOARD_SECS: f32 = 4.5;
pub const BOARD_HANDED: f32 = 2.7;
/// When the piece is in the keeper's right hand while serving (s).
pub const BOARD_PIECE_HELD: (f32, f32) = (0.95, 2.85);
/// The game's: carrying a loaf home under the arm, a parcel before the chest.
pub const CARRY_LOAF: &str = "carry_loaf";
pub const CARRY_PARCEL: &str = "carry_parcel";
pub const CARRYING_LOAF: &str = "carrying_loaf";
pub const CARRYING_PARCEL: &str = "carrying_parcel";
const LOAF_CLIP: &str = "carry_loaf_held";
const PARCEL_CLIP: &str = "carry_parcel_held";

static LEFT_ARM: [&str; 4] = ["clavicle_l", "upper_arm_l", "lower_arm_l", "hand_l"];
static ARMS: [&str; 8] = [
    "clavicle_l",
    "upper_arm_l",
    "lower_arm_l",
    "hand_l",
    "clavicle_r",
    "upper_arm_r",
    "lower_arm_r",
    "hand_r",
];

/// An open hand placed by where its fist would close.
fn hand(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let palm = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, palm)
}

/// Standing at the board, turned `yaw` degrees (negative to the right, toward the board),
/// bent `bow` forward, the feet planted where they stand.
fn turned(at: f32, yaw: f32, bow: f32) -> Key {
    Key {
        at,
        yaw,
        spine: [-bow * 0.5, -bow * 0.3, 0.0, -bow * 0.2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.12, 0.08, 0.0)),
            Some(Vec3::new(0.12, 0.08, 0.0)),
        ],
        ..Key::STAND
    }
}

/// Over toward spot `k` along the board: the right foot stepped out that way and the
/// weight on it, lower.
fn toward(key: Key, k: usize) -> Key {
    let k = k as f32;
    let mut plant = key.plant;
    plant[3] = Some(Vec3::new(0.12 + 0.15 * k, 0.08, 0.02 * k));
    Key {
        hips: Key::STAND.hips + Vec3::new(0.09 * k, -0.03 * k, 0.0),
        plant,
        ..key
    }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    let mut v = vec![shutter(s, true), shutter(s, false), loaf(s), parcel(s)];
    for k in 0..3 {
        v.push(lay(s, k, true));
        v.push(lay(s, k, false));
        v.push(serve_board(s, k));
    }
    v
}

/// The shutter's top edge `down` of the way from up against the wall to out on its brackets
/// (it swings on its hinge at the board's top by the wall), where the right hand takes it.
fn shutter_edge(down: f32) -> Vec3 {
    let a = down * std::f32::consts::FRAC_PI_2;
    Vec3::new(
        BOARD_FROM + 0.12,
        BOARD_TOP + BOARD_DEPTH * a.cos(),
        KEEPER_OUT - BOARD_DEPTH * a.sin(),
    )
}

/// Opening (pulled down onto the brackets) or closing (lifted back up against the wall).
fn shutter(s: &Skeleton, open: bool) -> AnimationClip {
    let secs = SHUTTER_SECS;
    let k = |t: f32| t / secs;
    let (from, to) = if open { (0.0, 1.0) } else { (1.0, 0.0) };
    // The hand over the edge, fingers over it toward the wall, palm toward the board.
    let grip = |t: f32, down: f32| {
        let a = down * std::f32::consts::FRAC_PI_2;
        let toward_wall = Vec3::new(0.0, -a.sin() * 0.6, a.cos()) + Vec3::new(0.0, -0.4, 0.0);
        hand(
            t,
            shutter_edge(down) + Vec3::new(0.0, 0.02, -0.02),
            toward_wall,
            Vec3::new(0.0, -a.cos(), -a.sin()) * -1.0 + Vec3::new(-0.3, 0.0, 0.0),
        )
    };
    let right = vec![
        at(0.0, REST_R),
        grip(0.4, from),
        grip(0.7, from + (to - from) * 0.5),
        grip(SHUTTER_DONE, to),
        at(secs, REST_R),
    ];
    reach(
        s,
        SHUTTER_CLIPS[!open as usize],
        secs,
        false,
        vec![
            turned(0.0, 0.0, 0.0),
            turned(k(0.4), -58.0, 6.0),
            turned(k(0.7), -50.0, 10.0),
            turned(k(SHUTTER_DONE), -40.0, 12.0),
            turned(1.0, 0.0, 0.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.8, -0.5, 0.2)],
        &ALL,
    )
    .with_curve("open_r", 2, |_| 1.0)
    .with_event(
        k(SHUTTER_DONE),
        ["shutter_down", "shutter_up"][!open as usize],
        Some("hand_r"),
    )
}

/// The wares held in both arms before the waist, palms up under them.
fn armful(t: f32, right: bool) -> Waypoint {
    let x = if right { 0.1 } else { -0.1 };
    hand(
        t,
        Vec3::new(x, 1.02, -0.27),
        Vec3::new(-x * 3.0, 0.0, -1.0),
        Vec3::Y,
    )
}

/// Setting a piece from the arms down at spot `k` (`lay`), or taking it from there up into
/// the arms (not).
fn lay(s: &Skeleton, k: usize, lay: bool) -> AnimationClip {
    let secs = LAY_SECS;
    let kt = |t: f32| t / secs;
    let spot = BOARD_SPOTS[k];
    // The hand down on the piece at the spot, fingers ahead along the board, palm down.
    let on_spot = |t: f32| {
        hand(
            t,
            spot + Vec3::new(0.0, 0.06, 0.0),
            Vec3::new(0.3, -0.35, -0.6),
            Vec3::NEG_Y,
        )
    };
    let lifted = |t: f32| {
        hand(
            t,
            spot.lerp(Vec3::new(0.12, 1.06, -0.24), 0.5) + Vec3::Y * 0.12,
            Vec3::new(0.3, -0.2, -0.8),
            Vec3::NEG_Y,
        )
    };
    let right = if lay {
        vec![
            armful(0.0, true),
            armful(0.25, true),
            lifted(0.65),
            on_spot(LAID - 0.1),
            on_spot(LAID + 0.1),
            lifted(1.4),
            armful(1.75, true),
            armful(secs, true),
        ]
    } else {
        vec![
            armful(0.0, true),
            lifted(0.45),
            on_spot(LAID - 0.15),
            on_spot(LAID + 0.05),
            lifted(1.35),
            armful(1.7, true),
            armful(secs, true),
        ]
    };
    // Farther along the board: turned further, bent lower, the weight over toward it.
    let yaw = -40.0 - 20.0 * k as f32;
    let over = |key: Key| toward(key, k);
    let name = if lay { LAY_CLIPS[k] } else { TAKE_CLIPS[k] };
    reach(
        s,
        name,
        secs,
        false,
        vec![
            turned(0.0, 0.0, 0.0),
            turned(kt(0.6), yaw * 0.7, 8.0),
            over(turned(kt(LAID), yaw, 18.0 + 10.0 * k as f32)),
            turned(kt(1.45), yaw * 0.6, 8.0),
            turned(1.0, 0.0, 0.0),
        ],
        [
            Some(vec![armful(0.0, false), armful(secs, false)]),
            Some(right),
        ],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.8, -0.5, 0.3)],
        &ALL,
    )
    .with_curve("open_r", 2, |_| 1.0)
    .with_curve("open_l", 2, |_| 1.0)
    .with_event(
        kt(LAID),
        if lay { "ware_laid" } else { "ware_taken" },
        Some("hand_r"),
    )
}

/// Serving over the board: the piece at spot `n` taken up, held out on the palm to the buyer
/// before the board, held while it is taken, and back.
fn serve_board(s: &Skeleton, n: usize) -> AnimationClip {
    let secs = SERVE_BOARD_SECS;
    let k = |t: f32| t / secs;
    let spot = BOARD_SPOTS[n];
    let on_spot = |t: f32| {
        hand(
            t,
            spot + Vec3::new(0.0, 0.06, 0.0),
            Vec3::new(0.3, -0.35, -0.6),
            Vec3::NEG_Y,
        )
    };
    // Out toward the buyer, before the board and the keeper's right.
    let out = |t: f32| {
        hand(
            t,
            Vec3::new(0.44, 1.14, -0.3),
            Vec3::new(0.45, 0.05, -0.9),
            Vec3::Y,
        )
    };
    let right = vec![
        at(0.0, REST_R),
        on_spot(0.75),
        on_spot(1.0),
        hand(
            1.4,
            spot + Vec3::new(-0.04, 0.22, -0.12),
            Vec3::new(0.3, 0.0, -0.9),
            Vec3::Y,
        ),
        out(2.2),
        out(BOARD_HANDED + 0.15),
        at(3.7, REST_R),
        at(secs, REST_R),
    ];
    reach(
        s,
        SERVE_BOARD_CLIPS[n],
        secs,
        false,
        vec![
            turned(0.0, 0.0, 0.0),
            toward(
                turned(k(0.9), -40.0 - 20.0 * n as f32, 18.0 + 10.0 * n as f32),
                n,
            ),
            turned(k(1.4), -32.0, 6.0),
            turned(k(2.2), -26.0, 2.0),
            turned(k(BOARD_HANDED + 0.2), -26.0, 2.0),
            turned(k(3.8), 0.0, 0.0),
            turned(1.0, 0.0, 0.0),
        ],
        [None, Some(right)],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.8, -0.5, 0.3)],
        &ALL,
    )
    .with_curve("open_r", 2, |_| 1.0)
    .with_event(k(BOARD_HANDED), "ware_handed", Some("hand_r"))
}

/// A loaf under the left arm: the forearm across before the waist, the loaf along it and
/// pressed to the side.
fn loaf(s: &Skeleton) -> AnimationClip {
    let held = |t: f32| {
        hand(
            t,
            Vec3::new(-0.05, 1.0, -0.24),
            Vec3::new(0.55, -0.15, -0.8),
            Vec3::new(0.3, 1.0, 0.1),
        )
    };
    reach(
        s,
        LOAF_CLIP,
        2.0,
        true,
        vec![
            Key::STAND,
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [Some(vec![held(0.0), held(2.0)]), None],
        [Vec3::new(-0.7, -0.8, 0.2), Vec3::new(0.6, -1.0, 0.3)],
        &LEFT_ARM,
    )
}

/// A parcel held before the chest in both hands at its sides.
fn parcel(s: &Skeleton) -> AnimationClip {
    let side = |t: f32, right: bool| {
        let x = if right { 1.0 } else { -1.0 };
        hand(
            t,
            Vec3::new(0.1 * x, 1.1, -0.3),
            Vec3::new(-0.2 * x, -0.2, -1.0),
            Vec3::new(-x, 0.0, 0.0),
        )
    };
    reach(
        s,
        PARCEL_CLIP,
        2.0,
        true,
        vec![
            Key::STAND,
            Key {
                at: 1.0,
                ..Key::STAND
            },
        ],
        [
            Some(vec![side(0.0, false), side(2.0, false)]),
            Some(vec![side(0.0, true), side(2.0, true)]),
        ],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.6, -0.8, 0.3)],
        &ARMS,
    )
}

/// Carrying home: the loaf on the left arm alone, the parcel on both.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, LOAF_CLIP, &["clavicle_l"], CARRYING_LOAF);
    layer(
        base,
        PARCEL_CLIP,
        &["clavicle_l", "clavicle_r"],
        CARRYING_PARCEL,
    )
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
    fn the_keeper_reaches_the_shutter_the_board_and_the_buyer() {
        let s = super::super::skeleton();
        let grip = Vec3::new(0.0, -0.085, 0.0);
        let fist = |p: &[Xf], b: &str| {
            let h = p[s.bone(b)];
            h.t + h.r * grip
        };
        // The shutter's top edge taken, and pulled down onto the brackets.
        let p = posed(&s, &clip(&s, SHUTTER_CLIPS[0]), 0.4);
        let r = fist(&p, "hand_r");
        assert!(r.distance(shutter_edge(0.0)) < 0.12, "at the top edge: {r}");
        let p = posed(&s, &clip(&s, SHUTTER_CLIPS[0]), SHUTTER_DONE);
        let r = fist(&p, "hand_r");
        assert!(r.distance(shutter_edge(1.0)) < 0.12, "on the brackets: {r}");
        // Each piece set down at its spot.
        for k in 0..3 {
            let p = posed(&s, &clip(&s, LAY_CLIPS[k]), LAID);
            let r = fist(&p, "hand_r");
            let spot = BOARD_SPOTS[k] + Vec3::Y * 0.06;
            assert!(r.distance(spot) < 0.12, "spot {k}: the hand at {r}");
        }
        // The piece held out to the buyer as it is taken.
        for n in 0..3 {
            let c = clip(&s, SERVE_BOARD_CLIPS[n]);
            let r = fist(&posed(&s, &c, 1.0), "hand_r");
            let spot = BOARD_SPOTS[n] + Vec3::Y * 0.06;
            assert!(r.distance(spot) < 0.12, "serve {n}: taken at {r}");
            let r = fist(&posed(&s, &c, BOARD_HANDED), "hand_r");
            assert!(r.z < -0.2 && r.y > 1.0 && r.x > 0.3, "held out at {r}");
        }
        // The loaf's hand before the waist, the parcel's hands either side of it.
        let p = posed(&s, &clip(&s, PARCEL_CLIP), 1.0);
        let (l, r) = (fist(&p, "hand_l"), fist(&p, "hand_r"));
        assert!((l.distance(r) - 0.2).abs() < 0.08 && l.z < -0.2, "{l} {r}");
    }
}
