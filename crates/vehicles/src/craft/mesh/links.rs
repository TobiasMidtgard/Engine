//! Suspension links drawn on a car body (wishbones, coilovers, uprights, drive shafts) that
//! follow their wheel up and down: each piece hangs between two points of the craft frame,
//! and the ends that sit on the wheel's upright move with the wheel's travel.

use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;

use crate::wheels::Wheels;

/// A link between `a` and `b` (craft frame, at the design ride height).
#[derive(Component, Debug, Clone, Copy)]
pub struct SuspensionLink {
    pub a: Vec3,
    pub b: Vec3,
    /// How much of the wheel's rise each end takes (0 on the frame, 1 on the upright,
    /// between for a point along a wishbone).
    pub ride: [f32; 2],
    /// Stretch the pieces (built one metre long) to the link, or only turn them.
    pub stretch: bool,
    /// The wheel centre's design height (craft frame).
    pub hub_y: f32,
    /// The wheel it follows, found on first use (nearest mount to the moving end).
    pub wheel: Option<usize>,
}

impl SuspensionLink {
    /// The pose with the wheel `rise` metres above its design height.
    pub fn pose(&self, rise: f32) -> Transform {
        let a = self.a + Vec3::Y * (rise * self.ride[0]);
        let b = self.b + Vec3::Y * (rise * self.ride[1]);
        let along = b - a;
        let length = along.length().max(1e-4);
        Transform {
            translation: a.as_dvec3(),
            rotation: Quat::from_rotation_arc(Vec3::Y, along / length),
            scale: if self.stretch {
                Vec3::new(1.0, length, 1.0)
            } else {
                Vec3::ONE
            },
        }
    }

    /// The end that rides most with the wheel (the middle when both ride alike).
    fn wheel_end(&self) -> Vec3 {
        let [ra, rb] = self.ride;
        if (ra - rb).abs() < 1e-3 {
            (self.a + self.b) * 0.5
        } else if ra > rb {
            self.a
        } else {
            self.b
        }
    }
}

/// Move every link with its wheel: on the ground the wheel sits where its spring puts it,
/// in the air it hangs at full droop (as [`crate::visuals::wheel_visuals`] draws it).
pub fn suspension_links(
    vehicles: Query<&Wheels>,
    mut q: Query<(&ChildOf, &mut SuspensionLink, &mut Transform)>,
) {
    for (parent, mut link, mut t) in &mut q {
        let Ok(wheels) = vehicles.get(parent.parent()) else {
            continue;
        };
        if link.wheel.is_none() {
            let end = link.wheel_end();
            let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
            link.wheel = wheels
                .wheels
                .iter()
                .enumerate()
                .min_by(|(_, x), (_, y)| {
                    let dx = flat(x.mount - end).length_squared();
                    let dy = flat(y.mount - end).length_squared();
                    dx.total_cmp(&dy)
                })
                .map(|(i, _)| i);
        }
        let Some(w) = link.wheel.and_then(|i| wheels.wheels.get(i)) else {
            continue;
        };
        let st = &w.state;
        let travel = if st.grounded {
            st.spring_length
        } else {
            w.suspension.travel_m
        };
        let rise = w.mount.y - travel - link.hub_y;
        let new = link.pose(rise);
        if *t != new {
            *t = new;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_follows_its_moving_end() {
        let link = SuspensionLink {
            a: Vec3::new(0.4, 0.6, 0.0),
            b: Vec3::new(0.8, 0.5, 0.0),
            ride: [0.0, 1.0],
            stretch: true,
            hub_y: 0.4,
            wheel: None,
        };
        for rise in [-0.2f32, 0.0, 0.15] {
            let t = link.pose(rise);
            let tip = t.translation.as_vec3() + t.rotation * (t.scale * Vec3::Y);
            assert!((tip - (link.b + Vec3::Y * rise)).length() < 1e-4);
            assert!((t.translation.as_vec3() - link.a).length() < 1e-6);
        }
    }
}
