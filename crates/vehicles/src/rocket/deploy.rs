//! Folding parts seen moving: a booster's landing legs swinging down on their telescoping
//! struts and its grid fins swinging out, following [`Rocket::legs`] and [`Rocket::fins`].
//!
//! The drawn pieces are spawned by the vehicle creator's meshes (`craft::mesh`) with a
//! [`DeploySwing`] or [`DeployStrut`] on them; [`deploy_visuals`] turns them every frame. A
//! craft that isn't flying (shown in the creator) is drawn folded, or as its
//! [`DeployPreview`] says.

use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;

use super::flight::Rocket;

/// What a folding piece follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Deployable {
    Legs,
    Fins,
}

/// A piece that swings about a hinge as its craft's legs or fins come out. It sits at the
/// hinge; `base` is its rotation folded, and it turns by `angle` (radians) about `axis` (in
/// its own folded axes) on the way out.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct DeploySwing {
    pub what: Deployable,
    pub axis: Vec3,
    pub angle: f32,
    pub base: Quat,
}

/// A telescoping strut from a fixed point to a point on a swinging piece: drawn one metre
/// long along its +Y, it is stretched and aimed from `anchor` to where `tip` has swung to.
/// All points are in the part's axes; `origin` and `base` are the part's place in the strut's
/// parent.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct DeployStrut {
    pub what: Deployable,
    pub origin: Vec3,
    pub base: Quat,
    pub anchor: Vec3,
    /// The hinge the tip swings about, its axis and the full swing (radians).
    pub pivot: Vec3,
    pub axis: Vec3,
    pub angle: f32,
    /// Where the strut meets the swinging piece while folded.
    pub tip: Vec3,
}

/// How far out to draw the folding parts of a craft that has no [`Rocket`] on it (0 folded,
/// 1 out). Put it on the body.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeployPreview {
    pub legs: f32,
    pub fins: f32,
}

/// Ease in and out, so a leg starts and locks gently.
fn eased(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Swing every folding piece to where its craft's legs and fins are.
#[allow(clippy::type_complexity)]
pub fn deploy_visuals(
    rockets: Query<&Rocket>,
    previews: Query<&DeployPreview>,
    parents: Query<&ChildOf>,
    mut swings: Query<(&ChildOf, &DeploySwing, &mut Transform), Without<DeployStrut>>,
    mut struts: Query<(&ChildOf, &DeployStrut, &mut Transform), Without<DeploySwing>>,
) {
    // The piece hangs on its part's entity (a child of the body) or on the body itself.
    let out = |parent: Entity, what: Deployable| -> f32 {
        let mut e = parent;
        for _ in 0..3 {
            if let Ok(r) = rockets.get(e) {
                return eased(match what {
                    Deployable::Legs => r.legs,
                    Deployable::Fins => r.fins,
                });
            }
            if let Ok(p) = previews.get(e) {
                return eased(match what {
                    Deployable::Legs => p.legs,
                    Deployable::Fins => p.fins,
                });
            }
            match parents.get(e) {
                Ok(c) => e = c.parent(),
                Err(_) => break,
            }
        }
        0.0
    };
    for (parent, swing, mut t) in &mut swings {
        let k = out(parent.parent(), swing.what);
        let rotation = swing.base * Quat::from_axis_angle(swing.axis, swing.angle * k);
        if t.rotation.angle_between(rotation) > 1e-4 {
            t.rotation = rotation;
        }
    }
    for (parent, strut, mut t) in &mut struts {
        let k = out(parent.parent(), strut.what);
        let turned = Quat::from_axis_angle(strut.axis, strut.angle * k);
        let tip = strut.pivot + turned * (strut.tip - strut.pivot);
        let along = tip - strut.anchor;
        let length = along.length().max(1e-3);
        let rotation = strut.base * Quat::from_rotation_arc(Vec3::Y, along / length);
        if (t.scale.y - length).abs() > 1e-4 || t.rotation.angle_between(rotation) > 1e-4 {
            t.translation = (strut.origin + strut.base * strut.anchor).as_dvec3();
            t.rotation = rotation;
            t.scale = Vec3::new(1.0, length, 1.0);
        }
    }
}
