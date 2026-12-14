//! People with a dog ([`crate::market`] plays them): tossing it a scrap underhand
//! ([`TOSS_SCRAP_CLIP`], trigger `toss_scrap`), the scrap let go at [`SCRAP_LET_GO`] from
//! [`SCRAP_FROM`] toward [`SCRAP_TO`], and crouching to pat its head ([`PAT_DOG_CLIP`],
//! trigger `pat_dog`) where [`PAT_DOG_AT`] puts it.

use super::busk::{ON_KNEE, crouch};
use super::market::{REST_L, REST_R, UPPER, Waypoint, at, lean, reach};
use super::town::ALL;
use super::*;

/// The toss: how long, when the scrap leaves the fingers, where the hand is then and where
/// the scrap is thrown to (character frame, a 1.8 m body's; scale with the height): a dog's
/// open mouth 1.6 m ahead.
pub const TOSS_SCRAP_CLIP: &str = "toss_scrap";
pub const TOSS_SECS: f32 = 1.2;
pub const SCRAP_LET_GO: f32 = 0.45;
pub const SCRAP_FROM: Vec3 = Vec3::new(0.12, 1.02, -0.42);
pub const SCRAP_TO: Vec3 = Vec3::new(0.0, 0.8, -1.6);
/// The scrap in the right hand from the trigger to the let-go (s), and the parameter that
/// says so (0 or 1, this crate's).
pub const SCRAP_HELD: (f32, f32) = (0.0, SCRAP_LET_GO);
pub const HOLDING_SCRAP: &str = "holding_scrap";
/// Patting a dog: how long, and the top of its head, where the hand pats (character frame, a
/// 1.8 m body's): a dog of 0.56 m at the withers standing facing the person with its own
/// origin 1.3 m ahead.
pub const PAT_DOG_CLIP: &str = "pat_dog";
pub const PAT_DOG_SECS: f32 = 3.2;
pub const PAT_DOG_AT: Vec3 = Vec3::new(0.06, 0.69, -0.84);

/// A hand placed by where its fist closes (the wrist back up the fingers).
fn fist(t: f32, p: Vec3, fingers: Vec3, palm: Vec3) -> Waypoint {
    let f = fingers.normalize();
    let p_ = (palm - f * palm.dot(f)).normalize();
    (t, p - f * 0.085, f, p_)
}

fn stand(at: f32) -> Key {
    Key { at, ..Key::STAND }
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![toss_scrap(s), pat_dog(s)]
}

/// Underhand: the hand back low beside the hip, swung forward and up, the fingers opening at
/// [`SCRAP_LET_GO`] as the hand comes up past the waist, following through; eyes on the dog.
fn toss_scrap(s: &Skeleton) -> AnimationClip {
    let secs = TOSS_SECS;
    let k = |t: f32| t / secs;
    let palm_up = |t: f32, p: Vec3, fingers: Vec3| fist(t, p, fingers, Vec3::new(0.0, 1.0, 0.3));
    reach(
        s,
        TOSS_SCRAP_CLIP,
        secs,
        false,
        vec![
            lean(0.0, [0.0; 4]),
            lean(k(0.25), [-6.0, -4.0, 0.0, -6.0]),
            lean(k(SCRAP_LET_GO), [-10.0, -6.0, 2.0, -2.0]),
            lean(k(0.75), [-4.0, -2.0, 2.0, 0.0]),
            lean(1.0, [0.0; 4]),
        ],
        [
            None,
            Some(vec![
                at(0.0, REST_R),
                palm_up(
                    0.12,
                    Vec3::new(0.2, 0.92, -0.12),
                    Vec3::new(0.0, -0.3, -1.0),
                ),
                palm_up(0.25, Vec3::new(0.22, 0.8, 0.1), Vec3::new(0.0, -0.9, -0.3)),
                palm_up(
                    SCRAP_LET_GO - 0.08,
                    Vec3::new(0.16, 0.9, -0.3),
                    Vec3::new(0.0, -0.3, -1.0),
                ),
                palm_up(SCRAP_LET_GO, SCRAP_FROM, Vec3::new(0.0, 0.2, -1.0)),
                palm_up(
                    SCRAP_LET_GO + 0.15,
                    Vec3::new(0.1, 1.2, -0.38),
                    Vec3::new(0.0, 0.7, -0.7),
                ),
                palm_up(
                    0.75,
                    Vec3::new(0.12, 1.15, -0.34),
                    Vec3::new(0.0, 0.6, -0.8),
                ),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.6, -0.8, 0.3), Vec3::new(0.6, -0.8, 0.3)],
        &UPPER,
    )
    .with_event(k(SCRAP_LET_GO), "scrap_let_go", Some("hand_r"))
    .with_curve("open", 31, |ph| {
        if ph * TOSS_SECS > SCRAP_LET_GO {
            1.0
        } else {
            0.0
        }
    })
}

/// Down to the dog: a crouch, the left hand on the knee, the right patting the top of its head
/// three times and rubbing behind the ear; up again.
fn pat_dog(s: &Skeleton) -> AnimationClip {
    let secs = PAT_DOG_SECS;
    let k = |t: f32| t / secs;
    let head = |t: f32, up: f32, dx: f32| {
        fist(
            t,
            PAT_DOG_AT + Vec3::new(dx, 0.04 + up, 0.04),
            Vec3::new(0.0, -0.35, -0.95),
            Vec3::NEG_Y,
        )
    };
    let knee = |t: f32| fist(t, ON_KNEE.0, ON_KNEE.1, ON_KNEE.2);
    // Squatting, the back less bent than over a hat on the ground, the head up on the dog.
    let down = |at: f32| Key {
        pitch: -40.0,
        spine: [-10.0, -6.0, 8.0, 14.0],
        ..crouch(at)
    };
    reach(
        s,
        PAT_DOG_CLIP,
        secs,
        false,
        vec![
            stand(0.0),
            down(k(0.7)),
            down(k(2.5)),
            stand(k(3.1)),
            stand(1.0),
        ],
        [
            Some(vec![
                at(0.0, REST_L),
                knee(0.7),
                knee(2.5),
                at(3.05, REST_L),
                at(secs, REST_L),
            ]),
            Some(vec![
                at(0.0, REST_R),
                head(0.75, 0.06, 0.0),
                head(0.95, 0.0, 0.0),
                head(1.15, 0.07, 0.0),
                head(1.35, 0.0, 0.0),
                head(1.55, 0.07, 0.0),
                head(1.75, 0.0, 0.0),
                // A rub behind the ear.
                head(2.0, -0.01, 0.05),
                head(2.2, -0.01, 0.02),
                head(2.4, -0.01, 0.05),
                at(3.0, REST_R),
                at(secs, REST_R),
            ]),
        ],
        [Vec3::new(-0.5, -0.8, 0.3), Vec3::new(0.5, -0.8, 0.3)],
        &ALL,
    )
    .with_curve("floor", 2, |_| 1.0)
    .with_curve("open", 2, |_| 1.0)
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

    fn fist_of(pose: &[Xf], s: &Skeleton, bone: &str) -> Vec3 {
        let h = pose[s.bone(bone)];
        h.t + h.r * Vec3::new(0.0, -0.085, 0.0)
    }

    fn clip(s: &Skeleton, name: &str) -> AnimationClip {
        clips(s).into_iter().find(|c| c.name == name).unwrap()
    }

    #[test]
    fn the_scrap_leaves_the_hand_ahead_and_the_pat_reaches_the_dog() {
        let s = super::super::skeleton();
        let pose = posed(&s, &clip(&s, TOSS_SCRAP_CLIP), SCRAP_LET_GO);
        let r = fist_of(&pose, &s, "hand_r");
        assert!(r.distance(SCRAP_FROM) < 0.1, "let go at {r}");
        let pose = posed(&s, &clip(&s, PAT_DOG_CLIP), 1.35);
        let r = fist_of(&pose, &s, "hand_r");
        assert!(r.distance(PAT_DOG_AT) < 0.12, "patting at {r}");
    }
}
