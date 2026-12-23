//! A meal at a table ([`crate::dining`] plays and eases these): sat at a table with the
//! forearms on it, eating stew with a spoon, drinking from a tankard, and two across a table
//! raising their tankards to each other, clinking them over the middle and drinking.
//!
//! * The game raises [`AT_TABLE`] (0 or 1) on someone seated (`sit`): [`DINING`] follows it,
//!   eased, laying the forearms on a table [`TABLE_HEIGHT`] high whose near edge is
//!   [`TABLE_NEAR`] ahead of the spot (the seat's middle is [`super::SEAT_BACK`] behind it).
//! * Fire [`EAT`], [`DRINK_SEATED`] or [`TOAST_SEATED`] to play it over the seated body (they
//!   key the trunk, arms and head only). A bowl stands at [`BOWL_AT`] and a tankard at
//!   [`TANKARD_AT`] on the table. The spoon is in the right hand from [`SPOON_TAKEN_AT`] to
//!   [`SPOON_LAID_AT`] of [`EAT`]; the tankard from [`TANKARD_TAKEN_AT`] to
//!   [`DRINK_SET_DOWN_AT`] or [`TOAST_SET_DOWN_AT`] (hide the table's while it is held). Two
//!   facing across a table [`TABLE_DEPTH`] deep fire [`TOAST_SEATED`] together; the tankards
//!   meet at [`CLINK_AT`].
//! * Character frame, a 1.8 m body.

use super::market::{UPPER, Waypoint};
use super::search::across;
use super::*;

/// The game's: sat at a table (0 or 1). Its eased weight.
pub const AT_TABLE: &str = "at_table";
pub const DINING: &str = "dining";
pub const EAT: &str = "eat";
pub const DRINK_SEATED: &str = "drink_seated";
pub const TOAST_SEATED: &str = "toast_seated";
pub const MEALS: [&str; 3] = [EAT, DRINK_SEATED, TOAST_SEATED];
pub const EAT_SECS: f32 = 5.4;
pub const DRINK_SEATED_SECS: f32 = 4.2;
pub const TOAST_SEATED_SECS: f32 = 5.4;
/// The table: its top's height, its near edge ahead of the spot, how deep it is (m).
pub const TABLE_HEIGHT: f32 = 0.74;
pub const TABLE_NEAR: f32 = 0.1;
pub const TABLE_DEPTH: f32 = 0.55;
/// Where the bowl and the tankard stand on the table (their bottoms' middles).
pub const BOWL_AT: Vec3 = Vec3::new(0.0, TABLE_HEIGHT, -0.14);
pub const TANKARD_AT: Vec3 = Vec3::new(0.25, TABLE_HEIGHT, -0.1);
/// The spoon in the right hand during [`EAT`] (s).
pub const SPOON_TAKEN_AT: f32 = 0.45;
pub const SPOON_LAID_AT: f32 = 4.95;
/// The tankard in the right hand from here (s) until it is set down again.
pub const TANKARD_TAKEN_AT: f32 = 0.6;
pub const DRINK_SET_DOWN_AT: f32 = 3.4;
pub const TOAST_SET_DOWN_AT: f32 = 4.4;
/// When the raised tankards touch in [`TOAST_SEATED`] (s).
pub const CLINK_AT: f32 = 1.5;
/// The spoon's bowl along the thumb from the fist's middle, and the tankard's middle across
/// the palm from it (m); the tankard is [`TANKARD_TALL`] high.
pub const SPOON_REACH: f32 = 0.16;
pub const TANKARD_OUT: f32 = 0.062;
pub const TANKARD_TALL: f32 = 0.13;
const FIST: f32 = 0.085;
const AT_TABLE_CLIP: &str = "seated_at_table";
/// How far the seated capture rolls the pelvis back (degrees, pitch up).
const SEAT_PITCH: f32 = 18.0;
const SIT_FEET: [Vec3; 2] = [Vec3::new(-0.12, 0.08, -0.04), Vec3::new(0.12, 0.08, -0.04)];
/// The lips seated, leaning over the table by `lean` of [`seat`]'s (found by the test).
const MOUTH_UPRIGHT: Vec3 = Vec3::new(0.0, 1.17, 0.23);
const MOUTH_LEANT: Vec3 = Vec3::new(0.0, 1.128, 0.166);
/// The tankards' middles at the clink, the raiser's own (across the table they meet).
const TOASTING: Vec3 = Vec3::new(-0.03, 1.1, -0.4);
/// The toast keys the hips as well as the upper body, to sit forward on the seat.
const TOAST_BONES: [&str; 13] = {
    let mut b = ["hips"; 13];
    let mut i = 0;
    while i < 12 {
        b[i + 1] = UPPER[i];
        i += 1;
    }
    b
};
/// How far the toast brings the hips forward and up on the seat to reach across.
const SCOOT: Vec3 = Vec3::new(0.0, 0.03, -0.12);

/// Seated, the trunk leant `lean` forward over the table and the head `nod` degrees down.
fn seat(at: f32, lean: f32, nod: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, SEAT_HEIGHT + 0.075, SEAT_BACK),
        // The pelvis rolled back as the seated capture has it, the back curved forward over it.
        pitch: SEAT_PITCH,
        spine: [
            -14.0 - 4.0 * lean,
            -14.0 - 4.0 * lean,
            -8.0 - 2.0 * lean,
            4.0 - 8.0 * lean - nod,
        ],
        leg: [[88.0, 5.0, 92.0, 2.0]; 2],
        plant: [None, None, Some(SIT_FEET[0]), Some(SIT_FEET[1])],
        knee: [Vec3::NEG_Z; 2],
        ..Key::STAND
    }
}

/// A forearm laid on the table (`side` −1 left, 1 right), the hand flat.
fn resting(t: f32, side: f32) -> Waypoint {
    let f = Vec3::new(-0.4 * side, -0.05, -1.0).normalize();
    (
        t,
        Vec3::new(0.15 * side, TABLE_HEIGHT + 0.035, -0.06),
        f,
        across(Vec3::NEG_Y, f),
    )
}

/// The right fist round a spoon's handle, its bowl at `bowl` pointing along `toward`, the
/// palm up under the handle.
fn spoon(t: f32, bowl: Vec3, toward: Vec3) -> Waypoint {
    let thumb = toward.normalize();
    let palm = across(Vec3::Y, thumb);
    let f = palm.cross(thumb);
    (t, bowl - f * FIST - thumb * SPOON_REACH, f, palm)
}

/// The right fist round a tankard's handle, the tankard's middle at `middle`, its top
/// toward `up`, the palm toward it from the right.
fn tankard(t: f32, middle: Vec3, up: Vec3) -> Waypoint {
    let up = up.normalize();
    let palm = across(Vec3::NEG_X, up);
    let f = palm.cross(up);
    (t, middle - f * FIST - palm * TANKARD_OUT, f, palm)
}

/// The tankard on the table where it stands.
fn tankard_down(t: f32) -> Waypoint {
    tankard(t, TANKARD_AT + Vec3::Y * (TANKARD_TALL * 0.5), Vec3::Y)
}

/// The tankard's rim at the lips, tipped back.
fn tankard_drunk(t: f32, mouth: Vec3) -> Waypoint {
    let up = Vec3::new(0.0, 0.6, 0.8).normalize();
    let rim = mouth + Vec3::new(0.0, -0.01, -0.035);
    tankard(t, rim - up * (TANKARD_TALL * 0.5), up)
}

/// The left hand flat on the table by the bowl, steadying it.
fn steadying(t: f32) -> Waypoint {
    let f = Vec3::new(0.7, -0.1, -1.0).normalize();
    (
        t,
        Vec3::new(-0.14, TABLE_HEIGHT + 0.03, -0.12),
        f,
        across(Vec3::NEG_Y, f),
    )
}

/// A curve of 1 between `from` and `to` (s), eased over 0.15 s either side.
fn held(secs: f32, from: f32, to: f32) -> impl Fn(f32) -> f32 {
    move |ph| {
        let t = ph * secs;
        let up = ((t - from + 0.15) / 0.3).clamp(0.0, 1.0);
        let down = ((to + 0.15 - t) / 0.3).clamp(0.0, 1.0);
        let u = up.min(down);
        u * u * (3.0 - 2.0 * u)
    }
}

fn clip(
    s: &Skeleton,
    name: &str,
    secs: f32,
    looping: bool,
    keys: Vec<Key>,
    paths: [Vec<Waypoint>; 2],
) -> AnimationClip {
    let [l, r] = paths;
    super::market::reach(
        s,
        name,
        secs,
        looping,
        keys,
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -1.0, 0.3), Vec3::new(0.6, -1.0, 0.3)],
        &UPPER,
    )
}

/// Forearms on the table, breathing.
fn at_table(s: &Skeleton) -> AnimationClip {
    let secs = 4.0;
    let breathe = |at: f32, w: f32| Key {
        spine: [-18.0, -18.0 - w, -10.0, -4.0 + w],
        ..seat(at, 1.0, 0.0)
    };
    clip(
        s,
        AT_TABLE_CLIP,
        secs,
        true,
        vec![breathe(0.0, 0.0), breathe(0.5, 1.0), breathe(1.0, 0.0)],
        [
            vec![resting(0.0, -1.0), resting(secs, -1.0)],
            vec![resting(0.0, 1.0), resting(secs, 1.0)],
        ],
    )
}

fn eat(s: &Skeleton) -> AnimationClip {
    let secs = EAT_SECS;
    let k = |t: f32| t / secs;
    let into_bowl = Vec3::new(-0.55, -0.45, -0.7);
    let dip = |t: f32| spoon(t, BOWL_AT + Vec3::new(0.01, 0.035, -0.01), into_bowl);
    let lifted = |t: f32| {
        spoon(
            t,
            BOWL_AT + Vec3::new(0.04, 0.16, 0.03),
            Vec3::new(-0.4, 0.3, 0.7),
        )
    };
    let mouthful = |t: f32| {
        spoon(
            t,
            MOUTH_LEANT + Vec3::new(0.0, -0.09, -0.05),
            Vec3::new(-0.3, 0.55, 0.8),
        )
    };
    let mut right = vec![resting(0.0, 1.0), dip(SPOON_TAKEN_AT), dip(0.85)];
    let mut keys = vec![seat(0.0, 1.0, 0.0), seat(k(0.8), 1.1, 1.0)];
    for bite in [1.6, 3.0, 4.2] {
        right.extend([
            lifted(bite - 0.4),
            mouthful(bite),
            mouthful(bite + 0.2),
            lifted(bite + 0.5),
        ]);
        if bite < 4.0 {
            right.push(dip(bite + 0.85));
        }
        keys.extend([
            seat(k(bite - 0.1), 1.0, -2.0),
            seat(k(bite + 0.3), 1.0, -2.0),
            seat(k(bite + 0.8), 1.1, 1.0),
        ]);
    }
    right.extend([
        dip(SPOON_LAID_AT - 0.05),
        dip(SPOON_LAID_AT),
        resting(secs, 1.0),
    ]);
    keys.push(seat(1.0, 1.0, 0.0));
    clip(
        s,
        EAT,
        secs,
        false,
        keys,
        [
            vec![
                resting(0.0, -1.0),
                steadying(0.5),
                steadying(secs - 0.5),
                resting(secs, -1.0),
            ],
            right,
        ],
    )
    .with_curve(
        "grip",
        (secs * 30.0) as usize + 1,
        held(secs, SPOON_TAKEN_AT, SPOON_LAID_AT),
    )
}

fn drink_seated(s: &Skeleton) -> AnimationClip {
    let secs = DRINK_SEATED_SECS;
    let k = |t: f32| t / secs;
    let lifted = |t: f32| tankard(t, Vec3::new(0.2, 0.98, -0.02), Vec3::new(0.0, 1.0, 0.2));
    let right = vec![
        resting(0.0, 1.0),
        tankard_down(TANKARD_TAKEN_AT - 0.1),
        tankard_down(TANKARD_TAKEN_AT),
        lifted(1.15),
        tankard_drunk(1.6, MOUTH_UPRIGHT),
        tankard_drunk(2.5, MOUTH_UPRIGHT),
        lifted(2.95),
        tankard_down(DRINK_SET_DOWN_AT),
        tankard_down(DRINK_SET_DOWN_AT + 0.1),
        resting(secs, 1.0),
    ];
    clip(
        s,
        DRINK_SEATED,
        secs,
        false,
        vec![
            seat(0.0, 1.0, 0.0),
            seat(k(0.7), 1.0, 4.0),
            seat(k(1.5), 0.0, -14.0),
            seat(k(2.5), 0.0, -16.0),
            seat(k(3.2), 1.0, 2.0),
            seat(1.0, 1.0, 0.0),
        ],
        [vec![resting(0.0, -1.0), resting(secs, -1.0)], right],
    )
    .with_curve(
        "grip",
        (secs * 30.0) as usize + 1,
        held(secs, TANKARD_TAKEN_AT, DRINK_SET_DOWN_AT),
    )
}

fn toast_seated(s: &Skeleton) -> AnimationClip {
    let secs = TOAST_SEATED_SECS;
    let k = |t: f32| t / secs;
    let raised = |t: f32, nudge: f32| {
        tankard(
            t,
            TOASTING + Vec3::new(0.0, 0.0, -nudge),
            Vec3::new(0.0, 1.0, -0.25),
        )
    };
    let right = vec![
        resting(0.0, 1.0),
        tankard_down(TANKARD_TAKEN_AT - 0.1),
        tankard_down(TANKARD_TAKEN_AT),
        raised(1.25, -0.03),
        raised(CLINK_AT, 0.0),
        raised(1.7, -0.03),
        raised(2.0, -0.03),
        tankard_drunk(2.7, MOUTH_UPRIGHT),
        tankard_drunk(3.5, MOUTH_UPRIGHT),
        tankard_down(TOAST_SET_DOWN_AT),
        tankard_down(TOAST_SET_DOWN_AT + 0.1),
        resting(secs, 1.0),
    ];
    // Leant in to reach across, the head up to the other's face.
    // Rather than fold over at the waist (an imported body ends up with its head on the
    // table), sit forward a little, lead with the right shoulder and reach it out.
    let leant = |at: f32| {
        let mut k = Key {
            spine: [-26.0, -26.0, -14.0, 26.0],
            turn: [-5.0, -5.0, -4.0, 12.0],
            ..seat(at, 1.0, 0.0)
        };
        // Up off the seat's back onto its front edge.
        k.hips += SCOOT;
        k.arm[1].protract = 22.0;
        k
    };
    let [l, r] = [vec![resting(0.0, -1.0), resting(secs, -1.0)], right];
    super::market::reach(
        s,
        TOAST_SEATED,
        secs,
        false,
        vec![
            seat(0.0, 1.0, 0.0),
            seat(k(0.7), 1.0, 4.0),
            leant(k(1.3)),
            leant(k(2.0)),
            seat(k(2.7), 0.0, -14.0),
            seat(k(3.5), 0.0, -16.0),
            seat(k(4.3), 1.0, 2.0),
            seat(1.0, 1.0, 0.0),
        ],
        [Some(l), Some(r)],
        [Vec3::new(-0.6, -1.0, 0.3), Vec3::new(0.6, -1.0, 0.3)],
        &TOAST_BONES,
    )
    .with_curve(
        "grip",
        (secs * 30.0) as usize + 1,
        held(secs, TANKARD_TAKEN_AT, TOAST_SET_DOWN_AT),
    )
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![at_table(s), eat(s), drink_seated(s), toast_seated(s)]
}

/// The seated body with its forearms on the table by [`DINING`].
pub(super) fn seated(base: NodeDef) -> NodeDef {
    super::water::layer(base, AT_TABLE_CLIP, &["spine"], DINING)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        // The legs and hips seated as the clip's keys have them (the clip keys the trunk).
        let keys = vec![seat(0.0, 1.0, 0.0), seat(1.0, 1.0, 0.0)];
        let ss = s.clone();
        let sat = AnimationClip::from_fn("sat", 1.0, 3, false, move |ph| {
            Key::sample(&ss, &keys, ph).1
        });
        sat.sample(0.5, &ClipBinding::new(&sat, s), &mut local);
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn the_spoon_and_the_tankard_reach_the_lips_and_the_tankards_meet() {
        let s = super::super::skeleton();
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let hand = |c: &AnimationClip, t: f32| {
            let m = posed(&s, c, t);
            (m[s.bone("hand_r")], m[s.bone("head")])
        };
        let mouth = |head: Xf| head.t + head.r * super::super::merry::MOUTH;
        // The grip point and the hand's axes as the waypoints posed them.
        let at = |w: Waypoint| w.1;
        // The wrist reaches each mark, and the marks put the spoon and the rim at the lips.
        for (c, t, want) in [
            (
                EAT,
                1.7,
                at(spoon(
                    0.0,
                    MOUTH_LEANT + Vec3::new(0.0, -0.09, -0.05),
                    Vec3::new(-0.3, 0.55, 0.8),
                )),
            ),
            (DRINK_SEATED, 2.0, at(tankard_drunk(0.0, MOUTH_UPRIGHT))),
            (
                TOAST_SEATED,
                CLINK_AT,
                at(tankard(0.0, TOASTING, Vec3::new(0.0, 1.0, -0.25))),
            ),
            (DRINK_SEATED, TANKARD_TAKEN_AT + 0.05, at(tankard_down(0.0))),
        ] {
            let (h, _) = hand(clip(c), t);
            assert!(h.t.distance(want) < 0.05, "{c} at {t}: {} for {want}", h.t);
        }
        let (_, head) = hand(clip(EAT), 1.7);
        assert!(
            mouth(head).distance(MOUTH_LEANT) < 0.05,
            "eating lips {}",
            mouth(head)
        );
        let (_, head) = hand(clip(DRINK_SEATED), 2.0);
        assert!(
            mouth(head).distance(MOUTH_UPRIGHT) < 0.06,
            "drinking lips {}",
            mouth(head)
        );
        // Reaching across to clink, the head stays well up off the table (leant far enough
        // to fold an imported body over onto it, it read as two asleep on the table).
        let (_, head) = hand(clip(TOAST_SEATED), CLINK_AT);
        let (_, sat) = hand(clip(TOAST_SEATED), 0.0);
        assert!(
            head.t.y > sat.t.y - 0.06,
            "the head dips to {} from {}",
            head.t.y,
            sat.t.y
        );
        // Across the table the other's tankard stands mirrored: the two meet.
        let other = Vec3::new(
            -TOASTING.x,
            TOASTING.y,
            -(2.0 * TABLE_NEAR + TABLE_DEPTH) - TOASTING.z,
        );
        let gap = TOASTING.distance(other);
        assert!((0.06..0.11).contains(&gap), "tankards {gap} apart");
        // The meals key the trunk, the arms and the head only (the toast the hips too, to sit
        // forward), so they play over the seat.
        for c in MEALS {
            assert!(
                clip(c)
                    .tracks
                    .iter()
                    .all(|t| UPPER.contains(&t.bone.as_str())
                        || (c == TOAST_SEATED && t.bone == "hips")),
                "{c}"
            );
        }
    }
}
