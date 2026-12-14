//! Street players ([`crate::busk`]): a juggler keeping three balls going in a cascade
//! (`juggle`), a puppeteer inside its booth working a glove puppet on each hand over its head
//! (`puppets`), and the set's moments: setting the hat down ([`LAY_HAT_CLIP`], trigger
//! `lay_hat`), a performer's bow ([`TAKE_A_BOW_CLIP`], trigger `bow`), a giver tossing a coin
//! into the hat ([`TOSS_COIN_CLIP`], trigger `toss_coin`), picking the hat up
//! ([`LIFT_HAT_CLIP`], trigger `lift_hat`), and the crowd laughing and gasping
//! ([`LAUGH_CLIP`], [`GASP_CLIP`], triggers `laugh` and `gasp`). The crowd's clapping is the
//! dance's `clap`.
//!
//! The juggling hands keep the cascade's beat ([`JUGGLE_BEAT`]): the right hand throws on the
//! even beats from the inside and catches on the odd ones at the outside, the left the other
//! way round; each throw fires an event ([`JUGGLE_THROWS`]) the balls are timed by.

use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::town::ALL;
use super::water::layer;
use super::*;

/// The game's: juggling, working the puppets (0 or 1).
pub const JUGGLE: &str = "juggle";
pub const PUPPETS: &str = "puppets";
/// The eased layers (this module's, 0..1).
pub const JUGGLING: &str = "juggling";
pub const PUPPETEERING: &str = "puppeteering";

/// The cascade: a beat (s), the hands' inside and outside (m out from the middle), their
/// height and reach forward (character frame), and how high a ball goes over them: in the air
/// two beats, so as high as falling for one beat takes (g t^2 / 2).
pub const JUGGLE_BEAT: f32 = 0.23;
pub const JUGGLE_INSIDE: f32 = 0.1;
pub const JUGGLE_OUTSIDE: f32 = 0.24;
pub const JUGGLE_HANDS: Vec2 = Vec2::new(1.08, -0.32);
pub const JUGGLE_PEAK: f32 = 0.26;
/// The events fired as the right and the left hand throw.
pub const JUGGLE_THROWS: [&str; 2] = ["juggle_throw_r", "juggle_throw_l"];
/// Into the beat each throw's event fires (beats).
pub const THROW_EVENT_BEAT: f32 = 0.02;

/// Overlays ([`crate::busk`] plays them on the game's triggers) and how long each is (s).
pub const LAY_HAT_CLIP: &str = "lay_hat_down";
pub const TAKE_A_BOW_CLIP: &str = "take_a_bow";
pub const TOSS_COIN_CLIP: &str = "toss_a_coin";
pub const LIFT_HAT_CLIP: &str = "lift_hat_up";
pub const LAUGH_CLIP: &str = "laugh_out";
pub const GASP_CLIP: &str = "gasp_in";
/// (trigger, clip) for each.
pub const BUSK_TRIGGERS: [(&str, &str); 6] = [
    ("lay_hat", LAY_HAT_CLIP),
    ("bow", TAKE_A_BOW_CLIP),
    ("toss_coin", TOSS_COIN_CLIP),
    ("lift_hat", LIFT_HAT_CLIP),
    ("laugh", LAUGH_CLIP),
    ("gasp", GASP_CLIP),
];
/// The coin leaves the giver's hand this far into the toss (s), landing in the hat a moment
/// later; the hat comes off the ground this far into picking it up (s).
pub const COIN_LET_GO: f32 = 0.45;
pub const HAT_UP: f32 = 0.9;

const JUGGLE_CLIP: &str = "juggle_cascade";
const PUPPETS_CLIP: &str = "puppets_worked";
/// The puppets' loop (s), and where the hands work them (character frame): up over the head,
/// the arms near straight, so the puppets show whole over a playboard a little higher than
/// the head; the hands this far out and forward.
pub const PUPPETS_SECS: f32 = 10.0;
/// The event the puppets' loop fires this far in (s), its clock set right by.
pub const PUPPETS_EVENT: &str = "puppets_loop";
pub const PUPPETS_EVENT_AT: f32 = 0.1;
pub const PUPPET_HANDS: Vec3 = Vec3::new(0.25, 2.0, -0.3);

/// A hand placed by where its fist closes (the wrist back up the fingers).
fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let p_ = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, p_)
}

fn mirror(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

/// Where the right fist is `phase` beats into its two-beat round (the left's is the same a
/// beat later, mirrored): thrown from the inside at 0, out to catch at the outside at 1,
/// carried under and in again.
pub fn juggling_fist(phase: f32) -> Vec3 {
    let (y, z) = (JUGGLE_HANDS.x, JUGGLE_HANDS.y);
    let keys = [
        (0.0, Vec3::new(JUGGLE_INSIDE, y, z)),
        (0.25, Vec3::new(JUGGLE_INSIDE + 0.02, y + 0.05, z - 0.01)),
        (0.65, Vec3::new(0.2, y + 0.04, z - 0.01)),
        (1.0, Vec3::new(JUGGLE_OUTSIDE, y, z)),
        (1.5, Vec3::new(0.17, y - 0.07, z + 0.01)),
        (2.0, Vec3::new(JUGGLE_INSIDE, y, z)),
    ];
    let p = phase.rem_euclid(2.0);
    for w in keys.windows(2) {
        let ((a, pa), (b, pb)) = (w[0], w[1]);
        if p <= b {
            let s = (p - a) / (b - a);
            let s = s * s * (3.0 - 2.0 * s);
            return pa.lerp(pb, s);
        }
    }
    keys[0].1
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        juggle(s),
        puppets(s),
        lay_hat(s),
        take_a_bow(s),
        toss_coin(s),
        lift_hat(s),
        laugh(s),
        gasp(s),
    ]
}

/// Palm up, fingers ahead: the juggling hand.
const PALM_UP: (Vec3, Vec3) = (Vec3::new(0.0, 0.2, -1.0), Vec3::new(0.0, 1.0, 0.2));

/// The cascade's two beats, looping: each hand's round, the eyes up on the balls.
fn juggle(s: &Skeleton) -> AnimationClip {
    let secs = 2.0 * JUGGLE_BEAT;
    let steps = 12;
    let (f, p) = PALM_UP;
    let right: Vec<Waypoint> = (0..=steps)
        .map(|i| {
            let ph = 2.0 * i as f32 / steps as f32;
            fist(ph * JUGGLE_BEAT, juggling_fist(ph), f, p)
        })
        .collect();
    let left: Vec<Waypoint> = (0..=steps)
        .map(|i| {
            let ph = 2.0 * i as f32 / steps as f32;
            fist(ph * JUGGLE_BEAT, mirror(juggling_fist(ph - 1.0)), f, p)
        })
        .collect();
    let look = [0.0, 0.0, 6.0, 9.0];
    reach(
        s,
        JUGGLE_CLIP,
        secs,
        true,
        vec![lean(0.0, look), lean(1.0, look)],
        [Some(left), Some(right)],
        [Vec3::new(-0.3, -1.0, 0.4), Vec3::new(0.3, -1.0, 0.4)],
        &UPPER,
    )
    .with_event(
        THROW_EVENT_BEAT * JUGGLE_BEAT / secs,
        JUGGLE_THROWS[0],
        Some("hand_r"),
    )
    .with_event(
        (1.0 + THROW_EVENT_BEAT) * JUGGLE_BEAT / secs,
        JUGGLE_THROWS[1],
        Some("hand_l"),
    )
    .with_curve("grip", 2, |_| 0.35)
}

/// Where each glove puppet's hand is `t` s into the show's loop, and how it leans (toward
/// +x): the left's puppet scurrying and bobbing and now and then thwacking the other; the
/// right's ducking out of sight below the playboard and popping up again.
pub fn puppet_hand(right: bool, t: f32) -> (Vec3, f32) {
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    let bump = |from: f32, len: f32| {
        let u = (t - from) / len;
        if (0.0..1.0).contains(&u) {
            (u * pi).sin()
        } else {
            0.0
        }
    };
    let (y0, z) = (PUPPET_HANDS.y, PUPPET_HANDS.z);
    if !right {
        let thwack = bump(3.0, 0.7) + bump(8.0, 0.7);
        let x = -PUPPET_HANDS.x + 0.1 * (tau * t / PUPPETS_SECS + 0.3).sin() + 0.2 * thwack;
        let y = y0 + 0.04 * (pi * t * 2.0).sin().abs();
        let lean = 0.15 * (tau * t / 2.5).sin() + 0.6 * thwack;
        (Vec3::new(x, y, z), lean)
    } else {
        let hit = bump(3.25, 0.6) + bump(8.25, 0.6);
        let duck = bump(5.4, 1.8);
        let x = PUPPET_HANDS.x + 0.1 * (tau * t / PUPPETS_SECS + 2.1).sin() + 0.07 * hit;
        let y = y0 + 0.04 * (pi * t * 2.0 + 1.0).sin().abs() - 0.45 * (duck / 0.7).min(1.0)
            + 0.04 * bump(7.0, 0.3);
        let lean = 0.15 * (tau * t / 3.0 + 1.0).sin() + 0.45 * hit;
        (Vec3::new(x, y, z), lean)
    }
}

/// The puppets worked over the head, the eyes up on them through the booth's scrim.
fn puppets(s: &Skeleton) -> AnimationClip {
    let secs = PUPPETS_SECS;
    let steps = 50;
    let path = |right: bool| -> Vec<Waypoint> {
        (0..=steps)
            .map(|i| {
                let t = secs * i as f32 / steps as f32;
                let (at, lean) = puppet_hand(right, t);
                // Fingers up in the puppet, leaning; the palm toward the crowd.
                fist(t, at, Vec3::new(lean, 1.0, -0.12), Vec3::NEG_Z)
            })
            .collect()
    };
    let look = [1.0, 1.0, 8.0, 12.0];
    reach(
        s,
        PUPPETS_CLIP,
        secs,
        true,
        vec![lean(0.0, look), lean(1.0, look)],
        [Some(path(false)), Some(path(true))],
        [Vec3::new(-0.8, -0.4, 0.4), Vec3::new(0.8, -0.4, 0.4)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.5)
    .with_event(PUPPETS_EVENT_AT / secs, PUPPETS_EVENT, None)
}

/// Squatting to the ground ahead, the back over the knees.
pub(super) fn crouch(at: f32) -> Key {
    Key {
        at,
        hips: Vec3::new(0.0, 0.52, 0.06),
        pitch: -56.0,
        spine: [-16.0, -12.0, 6.0, 8.0],
        leg: [[95.0, 14.0, 120.0, 0.0]; 2],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.2, 0.08, 0.0)),
            Some(Vec3::new(0.2, 0.08, 0.0)),
        ],
        knee: [Vec3::new(-0.5, 0.0, -1.0), Vec3::new(0.5, 0.0, -1.0)],
        ..Key::STAND
    }
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

/// The hat on the ground ahead, the right fist at its brim.
const AT_HAT: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.06, 0.1, -0.5),
    Vec3::new(0.0, -0.25, -0.97),
    Vec3::NEG_Y,
);
/// The hat held before the chest.
const HAT_HELD: (Vec3, Vec3, Vec3) = (
    Vec3::new(0.1, 1.08, -0.3),
    Vec3::new(-0.3, 0.0, -0.95),
    Vec3::NEG_Y,
);

fn fist_at(t: f32, (p, f, palm): (Vec3, Vec3, Vec3)) -> Waypoint {
    fist(t, p, f, palm)
}

/// The left hand on its knee while squatting.
pub(super) const ON_KNEE: (Vec3, Vec3, Vec3) = (
    Vec3::new(-0.2, 0.52, -0.36),
    Vec3::new(0.1, -0.6, -0.8),
    Vec3::new(0.0, -0.8, 0.6),
);

/// Setting the hat down: from before the chest down into a crouch, the hat on the ground, up.
fn lay_hat(s: &Skeleton) -> AnimationClip {
    let secs = 2.0;
    let k = |t: f32| t / secs;
    reach(
        s,
        LAY_HAT_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            crouch(k(0.8)),
            crouch(k(1.05)),
            stand(k(1.75)),
            stand(1.0),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                fist_at(0.8, ON_KNEE),
                fist_at(1.05, ON_KNEE),
                at(1.75, REST_L),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                fist_at(0.35, HAT_HELD),
                fist_at(0.8, AT_HAT),
                fist_at(1.05, AT_HAT),
                at(1.7, REST_R),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.5, -0.8, 0.3), Vec3::new(0.5, -0.8, 0.3)],
        &ALL,
    )
    .with_event(k(1.0), "hat_down", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
}

/// A performer's bow: the right arm swept out and in to the belly as the trunk bends deep
/// from the hips, the left arm out behind; held, and up again.
fn take_a_bow(s: &Skeleton) -> AnimationClip {
    let secs = 2.4;
    let k = |t: f32| t / secs;
    let bowed = |at: f32| Key {
        at,
        pitch: -38.0,
        hips: Vec3::new(0.0, Key::STAND.hips.y - 0.02, 0.07),
        spine: [-12.0, -8.0, -4.0, -12.0],
        plant: [
            None,
            None,
            Some(Vec3::new(-0.1, 0.08, 0.0)),
            Some(Vec3::new(0.1, 0.08, 0.0)),
        ],
        ..Key::STAND
    };
    let flourish = (
        Vec3::new(0.48, 1.42, -0.22),
        Vec3::new(0.6, 0.6, -0.5),
        Vec3::new(0.0, 0.3, -1.0),
    );
    let belly = (
        Vec3::new(-0.02, 1.0, -0.2),
        Vec3::new(-1.0, 0.0, -0.1),
        Vec3::Z,
    );
    let behind = (
        Vec3::new(-0.38, 0.92, 0.22),
        Vec3::new(-0.3, -0.6, 0.7),
        Vec3::NEG_Y,
    );
    reach(
        s,
        TAKE_A_BOW_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            Key {
                at: k(0.5),
                spine: [2.0, 2.0, 2.0, 4.0],
                ..Key::STAND
            },
            bowed(k(1.05)),
            bowed(k(1.5)),
            stand(k(2.1)),
            stand(1.0),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                fist_at(0.5, (mirror(flourish.0), mirror(flourish.1), flourish.2)),
                fist_at(1.05, behind),
                fist_at(1.5, behind),
                at(2.2, REST_L),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                fist_at(0.5, flourish),
                fist_at(1.05, belly),
                fist_at(1.5, belly),
                at(2.2, REST_R),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.6, -0.6, 0.3), Vec3::new(0.6, -0.6, 0.3)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
}

/// Tossing a coin into the hat: the hand to the purse at the belt, out and down toward the
/// hat, the fingers opening at [`COIN_LET_GO`], back.
fn toss_coin(s: &Skeleton) -> AnimationClip {
    let secs = 1.3;
    let k = |t: f32| t / secs;
    let purse = (
        Vec3::new(0.16, 0.92, -0.1),
        Vec3::new(0.0, -1.0, -0.2),
        Vec3::NEG_X,
    );
    let out = (
        Vec3::new(0.1, 0.84, -0.5),
        Vec3::new(0.0, -0.5, -0.86),
        Vec3::NEG_Y,
    );
    let flick = (
        Vec3::new(0.08, 0.74, -0.56),
        Vec3::new(0.0, -0.8, -0.6),
        Vec3::NEG_Y,
    );
    reach(
        s,
        TOSS_COIN_CLIP,
        secs,
        false,
        vec![
            lean(0.0, [0.0; 4]),
            lean(k(COIN_LET_GO), [-14.0, -10.0, -2.0, -12.0]),
            lean(k(0.8), [-10.0, -7.0, 0.0, -10.0]),
            lean(1.0, [0.0; 4]),
        ],
        [
            None,
            Some(vec![
                at(0.0, REST_R),
                fist_at(0.2, purse),
                fist_at(COIN_LET_GO - 0.08, out),
                fist_at(COIN_LET_GO + 0.08, flick),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.5, -0.8, 0.3), Vec3::new(0.5, -0.8, 0.3)],
        &UPPER,
    )
    .with_event(k(COIN_LET_GO), "coin_tossed", Some("hand_r"))
    .with_curve("grip", 31, move |ph| {
        let t = ph * secs;
        if t < COIN_LET_GO {
            (t / 0.15).min(1.0)
        } else {
            (1.0 - (t - COIN_LET_GO) / 0.1).max(0.0)
        }
    })
}

/// Picking the hat up: down into a crouch, the hat off the ground at [`HAT_UP`], up with it
/// before the chest, a look into it, and the arm down.
fn lift_hat(s: &Skeleton) -> AnimationClip {
    let secs = 2.4;
    let k = |t: f32| t / secs;
    let peek = Key {
        at: k(1.9),
        spine: [-2.0, -2.0, -6.0, -14.0],
        ..Key::STAND
    };
    reach(
        s,
        LIFT_HAT_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            crouch(k(0.75)),
            crouch(k(HAT_UP)),
            stand(k(1.55)),
            peek,
            stand(1.0),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                fist_at(0.75, ON_KNEE),
                fist_at(HAT_UP, ON_KNEE),
                at(1.55, REST_L),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                fist_at(0.75, AT_HAT),
                fist_at(HAT_UP, AT_HAT),
                fist_at(1.55, HAT_HELD),
                fist_at(2.0, HAT_HELD),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.5, -0.8, 0.3), Vec3::new(0.5, -0.8, 0.3)],
        &ALL,
    )
    .with_event(k(HAT_UP), "hat_up", Some("hand_r"))
    .with_curve("floor", 2, |_| 1.0)
}

/// A laugh: the head thrown back, the shoulders shaking with each peal, a hand on the belly
/// and the other slapping the thigh; doubled over at the end, and up.
fn laugh(s: &Skeleton) -> AnimationClip {
    let secs = 1.8;
    let mut keys = vec![lean(0.0, [0.0; 4])];
    let n = 10;
    for i in 1..n {
        let t = 0.12 + 1.0 * i as f32 / n as f32;
        let up = if i % 2 == 0 { 1.0 } else { 0.35 };
        keys.push(lean(
            t / secs,
            [
                4.0 * up + 2.0,
                5.0 * up + 2.0,
                8.0 * up + 4.0,
                14.0 * up + 6.0,
            ],
        ));
    }
    keys.push(lean(1.4 / secs, [-12.0, -9.0, -4.0, -6.0]));
    keys.push(lean(1.55 / secs, [-10.0, -8.0, -2.0, -2.0]));
    keys.push(lean(1.0, [0.0; 4]));
    let belly = (
        Vec3::new(0.02, 1.02, -0.17),
        Vec3::new(-1.0, -0.2, 0.0),
        Vec3::Z,
    );
    let thigh = |lift: f32| {
        (
            Vec3::new(-0.2, 0.78 + lift, -0.12),
            Vec3::new(0.0, -0.9, -0.4),
            Vec3::X,
        )
    };
    reach(
        s,
        LAUGH_CLIP,
        secs,
        false,
        keys,
        [
            Some(vec![
                at(0.0, REST_L),
                fist_at(0.4, thigh(0.12)),
                fist_at(0.55, thigh(0.0)),
                fist_at(0.8, thigh(0.12)),
                fist_at(0.95, thigh(0.0)),
                fist_at(1.4, thigh(0.0)),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                fist_at(0.35, belly),
                fist_at(1.4, belly),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.6, -0.8, 0.2)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.1)
    .with_curve("laugh", 37, |ph| {
        let t = ph * secs;
        // Opening with each peal, closing as it ends.
        let on = (t / 0.2).min(1.0) * ((secs - t) / 0.4).clamp(0.0, 1.0);
        on * (0.7 + 0.3 * (t * std::f32::consts::TAU / 0.2).sin())
    })
}

/// A gasp: both hands up to the mouth, the head drawn back; held a moment, and down.
fn gasp(s: &Skeleton) -> AnimationClip {
    let secs = 1.5;
    let k = |t: f32| t / secs;
    let mouth = (
        Vec3::new(0.04, 1.58, -0.15),
        Vec3::new(-0.25, 1.0, 0.0),
        Vec3::Z,
    );
    reach(
        s,
        GASP_CLIP,
        secs,
        false,
        vec![
            lean(0.0, [0.0; 4]),
            lean(k(0.25), [5.0, 4.0, 4.0, 8.0]),
            lean(k(0.95), [4.0, 3.0, 3.0, 6.0]),
            lean(1.0, [0.0; 4]),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                fist_at(
                    0.25,
                    (
                        mirror(mouth.0) + Vec3::new(0.0, -0.03, 0.0),
                        mirror(mouth.1),
                        mouth.2,
                    ),
                ),
                fist_at(
                    0.95,
                    (
                        mirror(mouth.0) + Vec3::new(0.0, -0.03, 0.0),
                        mirror(mouth.1),
                        mouth.2,
                    ),
                ),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                fist_at(0.25, mouth),
                fist_at(0.95, mouth),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.2), Vec3::new(0.6, -0.8, 0.2)],
        &UPPER,
    )
    .with_curve("grip", 2, |_| 0.0)
    .with_curve("fear", 16, move |ph| {
        let t = ph * secs;
        (t / 0.15).min(1.0) * ((secs - t) / 0.4).clamp(0.0, 1.0)
    })
}

/// The juggling and the puppets over the upper body.
pub(super) fn layers(base: NodeDef) -> NodeDef {
    let base = layer(base, JUGGLE_CLIP, &["spine"], JUGGLING);
    layer(base, PUPPETS_CLIP, &["spine"], PUPPETEERING)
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

    fn fist_of(pose: &[Xf], s: &Skeleton, bone: &str) -> Vec3 {
        let h = pose[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    #[test]
    fn the_juggling_hands_throw_from_inside_and_catch_outside() {
        let s = super::super::skeleton();
        let c = clip(&s, JUGGLE_CLIP);
        let at = |beat: f32| posed(&s, &c, beat * JUGGLE_BEAT);
        // The right throws on the even beat from the inside, catches on the odd at the
        // outside; the left the other way round.
        let r0 = fist_of(&at(0.0), &s, "hand_r");
        let r1 = fist_of(&at(1.0), &s, "hand_r");
        let l0 = fist_of(&at(0.0), &s, "hand_l");
        let l1 = fist_of(&at(1.0), &s, "hand_l");
        let near = |a: Vec3, x: f32| (a.x - x).abs() < 0.05 && (a.y - JUGGLE_HANDS.x).abs() < 0.06;
        assert!(near(r0, JUGGLE_INSIDE), "right throws inside: {r0}");
        assert!(near(r1, JUGGLE_OUTSIDE), "right catches outside: {r1}");
        assert!(near(l0, -JUGGLE_OUTSIDE), "left catches outside: {l0}");
        assert!(near(l1, -JUGGLE_INSIDE), "left throws inside: {l1}");
        let names: Vec<_> = c.events.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, JUGGLE_THROWS);
    }

    #[test]
    fn the_puppets_are_worked_over_the_head() {
        let s = super::super::skeleton();
        let c = clip(&s, PUPPETS_CLIP);
        for t in [0.5, 3.35, 6.3] {
            let pose = posed(&s, &c, t);
            for (bone, right) in [("hand_l", false), ("hand_r", true)] {
                let got = fist_of(&pose, &s, bone);
                let (want, _) = puppet_hand(right, t);
                assert!(
                    got.distance(want) < 0.1,
                    "{bone} at {t}: {got} wants {want}"
                );
            }
        }
    }

    #[test]
    fn the_hat_is_reached_on_the_ground() {
        let s = super::super::skeleton();
        for (name, t) in [(LAY_HAT_CLIP, 1.0), (LIFT_HAT_CLIP, HAT_UP)] {
            let pose = posed(&s, &clip(&s, name), t);
            let r = fist_of(&pose, &s, "hand_r");
            assert!(r.distance(AT_HAT.0) < 0.06, "{name}: {r}");
            // Squatting on both feet.
            for foot in ["foot_l", "foot_r"] {
                let f = pose[s.bone(foot)].t;
                assert!(f.y < 0.2, "{name}: {foot} at {f}");
            }
        }
    }
}
