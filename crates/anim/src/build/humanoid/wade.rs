//! Wading through water ([`crate::wade`] eases it): walking through a ford or into a lake
//! on the bed, the steps getting shorter and the knees higher as the water rises, the trunk
//! leaning into the push, and the arms lifted clear of the water and held out for balance
//! once it is past the hips.
//!
//! * The game sets [`WADE`]: the water's depth at the feet over the body's height (0 dry,
//!   [`KNEE_DEEP`] about at the knees, [`WAIST_DEEP`] at the waist). The module eases it into
//!   [`WADING`], which the walk blends by (from [`WADE_FROM`]; walking straight ahead only,
//!   so sidesteps and backing away keep their own steps), and into [`WADE_ARMS`], the arms'
//!   layer, which rises from [`ARMS_FROM`] to [`ARMS_UP`].
//! * The game slows its waders itself: the knee-deep steps fit [`KNEE_WADE_SPEED`] and
//!   [`KNEE_WADE_FAST`], the waist-deep ones [`WAIST_WADE_SPEED`] and [`WAIST_WADE_FAST`]
//!   (m/s; faster than those slides).
//! * Character frame, a 1.8 m body.

use super::*;
use crate::graph::Blend1dChild;

/// The water's depth at the feet over the body's height (the game's).
pub const WADE: &str = "wade";
/// [`WADE`] eased, and leaning out of a walk that isn't straight ahead (this module's).
pub const WADING: &str = "wading";
/// The arms' layer, 0..1 (this module's).
pub const WADE_ARMS: &str = "wade_arms";
pub const KNEE_DEEP: f32 = 0.27;
pub const WAIST_DEEP: f32 = 0.5;
/// Shallower than this the walk is the dry one.
pub const WADE_FROM: f32 = 0.06;
/// The arms lift between these depths.
pub const ARMS_FROM: f32 = 0.3;
pub const ARMS_UP: f32 = 0.45;
pub const KNEE_WADE_SPEED: f32 = 0.8;
pub const KNEE_WADE_FAST: f32 = 1.3;
pub const WAIST_WADE_SPEED: f32 = 0.5;
pub const WAIST_WADE_FAST: f32 = 0.95;
pub const WADE_KNEE_SLOW: &str = "wade_knee_slow";
pub const WADE_KNEE: &str = "wade_knee";
pub const WADE_WAIST_SLOW: &str = "wade_waist_slow";
pub const WADE_WAIST: &str = "wade_waist";
pub const WADE_ARMS_CLIP: &str = "wade_arms_up";
const ARMS_SECS: f32 = 2.6;

/// Steps through water: short, the swing foot lifted high and clear, the trunk leant
/// forward to push through, the hips a little lower.
fn wading(speed: f32, secs: f32, lift: f32, lean: f32, sink: f32) -> Gait {
    Gait {
        dir: Vec2::Y,
        speed,
        secs,
        stance: 0.6,
        lift,
        lean,
        sink,
        ..Gait::STILL
    }
}

/// The arms held out of the water: the upper arms out and forward, the elbows bent, the
/// forearms ahead and the hands a little above the waist, swaying for balance.
fn arms_up(s: &Skeleton) -> AnimationClip {
    AnimationClip::from_fn(WADE_ARMS_CLIP, ARMS_SECS, 27, true, |ph| {
        let mut p = PoseBuilder::new(s);
        let sway = (ph * std::f32::consts::TAU).sin();
        for (side, sign) in S.into_iter().enumerate() {
            let w = sway * sign;
            arm(
                &mut p,
                side,
                Arm {
                    flex: 26.0 + 3.0 * w,
                    twist: -10.0,
                    abduct: 24.0 + 5.0 * w,
                    elbow: 62.0 - 4.0 * w,
                    wrist: -12.0,
                    protract: 6.0,
                    elevate: 8.0 + 2.0 * w,
                },
            );
        }
        p.take()
    })
}

pub(super) fn clips(s: &Skeleton) -> Vec<AnimationClip> {
    vec![
        step_cycle(
            s,
            WADE_KNEE_SLOW,
            wading(KNEE_WADE_SPEED, 1.3, 0.22, 7.0, 0.015),
        ),
        step_cycle(s, WADE_KNEE, wading(KNEE_WADE_FAST, 1.05, 0.24, 9.0, 0.015)),
        step_cycle(
            s,
            WADE_WAIST_SLOW,
            wading(WAIST_WADE_SPEED, 1.6, 0.3, 15.0, 0.03),
        ),
        step_cycle(
            s,
            WADE_WAIST,
            wading(WAIST_WADE_FAST, 1.3, 0.32, 18.0, 0.03),
        ),
        arms_up(s),
    ]
}

/// The walk `dry`, blended by [`WADING`] into the wading steps (still: `idle`), with the
/// arms' layer over it.
pub(super) fn through_water(
    dry: NodeDef,
    idle: &str,
    by_speed: impl Fn(&[(f32, &str)]) -> NodeDef,
) -> NodeDef {
    let walk = NodeDef::Blend1d {
        param: WADING.into(),
        children: vec![
            (WADE_FROM, dry),
            (
                KNEE_DEEP,
                by_speed(&[
                    (0.0, idle),
                    (KNEE_WADE_SPEED, WADE_KNEE_SLOW),
                    (KNEE_WADE_FAST, WADE_KNEE),
                ]),
            ),
            (
                WAIST_DEEP,
                by_speed(&[
                    (0.0, idle),
                    (WAIST_WADE_SPEED, WADE_WAIST_SLOW),
                    (WAIST_WADE_FAST, WADE_WAIST),
                ]),
            ),
        ]
        .into_iter()
        .map(|(at, node)| Blend1dChild { at, node })
        .collect(),
        sync: true,
        match_speed: false,
    };
    NodeDef::Layer {
        base: Box::new(walk),
        overlay: Box::new(NodeDef::clip(WADE_ARMS_CLIP)),
        mask: BoneMaskDef {
            bones: CLAVICLE.iter().map(|b| b.to_string()).collect(),
            include_children: true,
        },
        weight: Weight::param(WADE_ARMS),
        additive: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::ClipBinding;
    use crate::xform::Xf;

    fn posed(s: &Skeleton, clip: &AnimationClip, t: f32) -> Vec<Xf> {
        let mut local = s.rest.clone();
        clip.sample(t, &ClipBinding::new(clip, s), &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        model
    }

    #[test]
    fn deeper_the_knees_come_higher_the_steps_shorter_and_the_hands_clear_the_water() {
        let s = super::super::skeleton();
        let cs = clips(&s);
        let clip = |n: &str| cs.iter().find(|c| c.name == n).unwrap();
        let k = super::super::body_scale(&s);
        // How high a swinging foot gets, and the lean, over a stride.
        let swing = |c: &AnimationClip| {
            (0..40)
                .map(|i| posed(&s, c, c.duration * i as f32 / 40.0))
                .map(|m| (m[s.bone("foot_l")].t.y.max(m[s.bone("foot_r")].t.y), m))
                .fold(
                    (0.0f32, None),
                    |a, (y, m)| {
                        if y > a.0 { (y, Some(m)) } else { a }
                    },
                )
        };
        let lifted = |n: &str| swing(clip(n)).0 / k;
        let (knee, waist) = (lifted(WADE_KNEE_SLOW), lifted(WADE_WAIST_SLOW));
        assert!(knee > 0.25 && waist > knee + 0.05, "feet up {knee} {waist}");
        // Lifted well past a dry walk's swing.
        let walk_lift = {
            let walk = step_cycle(&s, "w", Gait::walk(Vec2::Y, 1.4, 1.0));
            swing(&walk).0 / k
        };
        assert!(knee > walk_lift + 0.1, "{knee} vs a walk's {walk_lift}");
        // The trunk leans into it: the head ahead of the hips.
        let m = posed(&s, clip(WADE_WAIST_SLOW), 0.3);
        let ahead = m[s.bone("hips")].t.z - m[s.bone("head")].t.z;
        assert!(ahead > 0.09 * k, "lean {ahead}");
        // Steps: a stride's length is speed × time.
        for (n, speed, secs) in [
            (WADE_KNEE_SLOW, KNEE_WADE_SPEED, 1.3),
            (WADE_WAIST_SLOW, WAIST_WADE_SPEED, 1.6),
        ] {
            assert!((clip(n).duration - secs).abs() < 1e-4, "{n}");
            assert!(speed * secs * 0.5 < 0.55, "{n} step");
        }
        // The hands held up above the waist-deep water, out to the sides.
        let up = posed(&s, clip(WADE_ARMS_CLIP), 0.0);
        for (side, hand) in ["hand_l", "hand_r"].into_iter().enumerate() {
            let h = up[s.bone(hand)].t;
            assert!(h.y > (WAIST_DEEP * 1.8 + 0.08) * k, "{hand} {h}");
            assert!(h.x * S[side] > 0.25 * k, "{hand} out {h}");
        }
    }
}
