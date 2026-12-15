//! Pike poles ([`crate::build::humanoid`]'s pike clips): the game's `pike_push` and
//! `pike_angle` params and its `heave` trigger.
//!
//! * `pike_push` (0..1) eases [`PIKE_HELD`] (the pole held from the spine up) and, while the
//!   body is standing still (`speed` under [`STILL_SPEED`]), [`PIKE_BRACED`] (the whole
//!   body's stance). The pole is drawn while it is held ([`PIKE_IN_HAND`]).
//! * `pike_angle` (degrees above level) eases [`PIKE_TILT`], which the clips blend on;
//!   unset (0) holds it at [`PIKE_ANGLE_DEFAULT`].
//! * `heave` runs [`PIKE_THRUST`] through [`HEAVE_THRUST`] over [`HEAVE_SECS`].

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::Animator;
use crate::build::humanoid::{
    HEAVE, HEAVE_SECS, HEAVE_THRUST, PIKE_ANGLE, PIKE_ANGLE_DEFAULT, PIKE_ANGLE_RANGE, PIKE_BRACED,
    PIKE_HELD, PIKE_PUSH, PIKE_THRUST, PIKE_TILT,
};
use crate::crafts::eased;

/// This module's: the pole drawn (0 or 1), and how long a heave has run plus 1 (s; 0 when
/// none runs).
pub const PIKE_IN_HAND: &str = "pike_in_hand";
pub const HEAVE_T: &str = "heave_t";
/// Under this (m/s) the body counts as standing and takes the braced stance.
pub const STILL_SPEED: f32 = 0.25;

/// Start a heave's clock on the game's trigger.
pub(crate) fn play_pike(
    mut triggers: MessageReader<AnimationTrigger>,
    mut q: Query<&mut AnimationParams, With<Animator>>,
) {
    for t in triggers.read() {
        if t.name != HEAVE {
            continue;
        }
        if let Ok(mut params) = q.get_mut(t.entity) {
            params.set(HEAVE_T, 1.0);
        }
    }
}

/// The thrust `t` s into a heave.
pub fn heave_thrust(t: f32) -> f32 {
    let keys = HEAVE_THRUST;
    if t <= keys[0].0 {
        return keys[0].1;
    }
    for w in keys.windows(2) {
        let ((t0, a), (t1, b)) = (w[0], w[1]);
        if t <= t1 {
            let u = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return a + (b - a) * u * u * (3.0 - 2.0 * u);
        }
    }
    keys[keys.len() - 1].1
}

/// Ease the weights and the angle, run the heave.
pub(crate) fn ease_pike(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let push = params.get(PIKE_PUSH).clamp(0.0, 1.0);
        let held = params.get(PIKE_HELD);
        if push == 0.0 && held == 0.0 && params.get(PIKE_BRACED) == 0.0 {
            continue;
        }
        let dt = time.delta_for(local);
        let still = if params.get("speed") < STILL_SPEED {
            1.0
        } else {
            0.0
        };
        for (weight, want) in [(PIKE_HELD, push), (PIKE_BRACED, push * still)] {
            let now = params.get(weight);
            if now != want {
                params.set(weight, eased(now, want, dt));
            }
        }
        let set_angle = params.get(PIKE_ANGLE);
        let angle = if set_angle == 0.0 {
            PIKE_ANGLE_DEFAULT
        } else {
            set_angle.clamp(PIKE_ANGLE_RANGE[0], PIKE_ANGLE_RANGE[1])
        };
        let tilt = params.get(PIKE_TILT);
        if tilt == 0.0 {
            params.set(PIKE_TILT, angle);
        } else if tilt != angle {
            params.set(PIKE_TILT, tilt + (angle - tilt) * (dt * 4.0).min(1.0));
        }
        let clock = params.get(HEAVE_T);
        let thrust = if clock > 0.0 {
            let t = clock - 1.0 + dt;
            params.set(HEAVE_T, if t < HEAVE_SECS { t + 1.0 } else { 0.0 });
            heave_thrust(t.min(HEAVE_SECS))
        } else {
            0.0
        };
        params.set(PIKE_THRUST, thrust);
        let drawn = if params.get(PIKE_HELD) > 0.3 {
            1.0
        } else {
            0.0
        };
        if params.get(PIKE_IN_HAND) != drawn {
            params.set(PIKE_IN_HAND, drawn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heave_gathers_drives_home_and_eases_back() {
        assert_eq!(heave_thrust(0.0), 0.0);
        assert!((heave_thrust(0.3) + 0.4).abs() < 1e-5);
        assert!((heave_thrust(crate::build::humanoid::HEAVE_AT) - 1.0).abs() < 1e-5);
        assert!(heave_thrust(HEAVE_SECS).abs() < 1e-5);
        assert!(heave_thrust(HEAVE_SECS + 1.0).abs() < 1e-5);
    }
}
