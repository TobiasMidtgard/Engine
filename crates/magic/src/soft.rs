//! Bodies the physics world doesn't know: a wolf or a villager the NPC module walks by itself
//! has a skeleton and health but no collider, so a bolt, a touch, a beam or the player's aim
//! (all physics queries) would pass straight through it. Each step this module takes a
//! snapshot of those bodies as spheres along their bones ([`SoftBodies`], kept on
//! [`MagicQueue::soft`]), and the queries that look for a body take the nearer of the physics
//! hit and the snapshot's ([`SoftBodies::nearer`]).
//!
//! Only bodies with a `SkeletonPose` and no collider, rigid body or character controller of
//! their own are in it; a body another module gives a collider leaves it by itself. A body
//! that has died (`Died`) is out of it, so a bolt aimed past a carcass isn't stopped by it,
//! until something gives it health again (a raised thrall).

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::Died;
use engine_world::animation::SkeletonPose;
use engine_world::physical::SurfaceId;
use engine_world::physics::{CharacterController, Collider, Hit, QueryFilter, RigidBody};

use crate::caster::{Casting, Vitality};
use crate::runtime::{BeamCast, MagicQueue, Missile, SpellPos, Walker};

/// Bodies farther than this from every caster, missile and beam are left out of the snapshot,
/// m (the longest bolt's reach and a body's own size).
pub const NEAR_M: f64 = 90.0;
/// A bone this close to its parent gets no sphere of its own (finger joints), m.
const SMALL_BONE_M: f32 = 0.06;
/// A body's spheres are this share of its bounding radius thick, within the two limits (a
/// person about 0.19 m, a wolf about 0.14 m).
const THICKNESS: f32 = 0.2;
const THIN_M: f32 = 0.08;
const THICK_M: f32 = 0.3;
/// A body without a single posed bone is one sphere this big at chest height, m.
const BARE_RADIUS_M: f32 = 0.4;

/// One body as spheres along its bones.
#[derive(Debug, Clone, PartialEq)]
pub struct SoftBody {
    pub entity: Entity,
    /// A sphere round all of it (for the quick test).
    pub center: DVec3,
    pub radius: f32,
    pub spheres: Vec<(DVec3, f32)>,
}

impl SoftBody {
    /// A body from its bones' world positions and their parents: a sphere at each bone and
    /// along each bone to its parent.
    pub fn from_bones(entity: Entity, at: DVec3, bones: &[DVec3], parents: &[Option<u16>]) -> Self {
        if bones.is_empty() {
            let center = at + DVec3::Y * 0.9;
            return Self {
                entity,
                center,
                radius: BARE_RADIUS_M,
                spheres: vec![(center, BARE_RADIUS_M)],
            };
        }
        let center = bones.iter().sum::<DVec3>() / bones.len() as f64;
        let reach = bones
            .iter()
            .map(|b| b.distance(center) as f32)
            .fold(0.0, f32::max);
        let r = (reach * THICKNESS).clamp(THIN_M, THICK_M);
        let mut spheres = Vec::with_capacity(bones.len() * 2);
        for (i, b) in bones.iter().enumerate() {
            let parent = parents
                .get(i)
                .copied()
                .flatten()
                .and_then(|p| bones.get(p as usize));
            let Some(p) = parent else {
                spheres.push((*b, r));
                continue;
            };
            let d = b.distance(*p) as f32;
            if d < SMALL_BONE_M {
                continue;
            }
            spheres.push((*b, r));
            // Along the bone, a sphere every radius, so a limb has no gaps a thin bolt slips
            // through.
            let n = (d / r).floor() as usize;
            for k in 1..n {
                spheres.push((p.lerp(*b, k as f64 / n as f64), r));
            }
        }
        if spheres.is_empty() {
            spheres.push((center, r));
        }
        Self {
            entity,
            center,
            radius: reach + r,
            spheres,
        }
    }

    /// How far along a sweep of a ball of `radius` this body is first touched, with the sphere
    /// touched.
    fn first_touch(
        &self,
        from: DVec3,
        dir: Vec3,
        len: f32,
        radius: f32,
    ) -> Option<(f32, DVec3, f32)> {
        along(from, dir, len, self.center, self.radius + radius)?;
        self.spheres
            .iter()
            .filter_map(|(c, r)| along(from, dir, len, *c, r + radius).map(|t| (t, *c, *r)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// How far along a ray (`dir` normalized, `len` long) it first enters a sphere: 0 when it
/// starts inside.
fn along(from: DVec3, dir: Vec3, len: f32, center: DVec3, radius: f32) -> Option<f32> {
    let m = (from - center).as_vec3();
    let c = m.length_squared() - radius * radius;
    if c <= 0.0 {
        return Some(0.0);
    }
    let b = m.dot(dir);
    if b > 0.0 {
        return None;
    }
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t <= len).then_some(t.max(0.0))
}

/// This step's bodies without colliders.
#[derive(Debug, Clone, Default)]
pub struct SoftBodies {
    pub bodies: Vec<SoftBody>,
}

impl SoftBodies {
    /// The first body a ball of `radius` swept from `from` along `dir` (normalized) for `len`
    /// touches, leaving out the filter's excluded ones. A ray is a ball of radius 0.
    pub fn sweep(
        &self,
        from: DVec3,
        dir: Vec3,
        len: f32,
        radius: f32,
        filter: &QueryFilter,
    ) -> Option<Hit> {
        self.bodies
            .iter()
            .filter(|b| !filter.exclude.contains(&b.entity))
            .filter_map(|b| {
                b.first_touch(from, dir, len, radius)
                    .map(|(t, c, r)| (b.entity, t, c, r))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(entity, t, c, r)| {
                let ball = from + (dir * t).as_dvec3();
                let normal = (ball - c).as_vec3().normalize_or(-dir);
                Hit {
                    entity,
                    point: c + (normal * r).as_dvec3(),
                    normal,
                    distance: t,
                    surface: SurfaceId::default(),
                }
            })
    }

    /// The nearer of a physics hit and this snapshot's along the same sweep.
    pub fn nearer(
        &self,
        hit: Option<Hit>,
        from: DVec3,
        dir: Vec3,
        len: f32,
        radius: f32,
        filter: &QueryFilter,
    ) -> Option<Hit> {
        if self.bodies.is_empty() {
            return hit;
        }
        let reach = hit.map_or(len, |h| h.distance.min(len));
        self.sweep(from, dir, reach, radius, filter).or(hit)
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.bodies.iter().any(|b| b.entity == e)
    }

    /// The middle of body `e`, where a spell aimed at it should go.
    pub fn center(&self, e: Entity) -> Option<DVec3> {
        self.bodies.iter().find(|b| b.entity == e).map(|b| b.center)
    }
}

/// Take this step's snapshot: every living skeleton without a collider near a caster, a
/// missile or a beam.
#[allow(clippy::type_complexity)]
pub fn snapshot(
    mut queue: ResMut<MagicQueue>,
    mut died: MessageReader<Died>,
    mut fallen: Local<Vec<Entity>>,
    bodies: Query<
        (Entity, &GlobalTransform, &SkeletonPose, Option<&Vitality>),
        (
            Without<Collider>,
            Without<CharacterController>,
            Without<RigidBody>,
        ),
    >,
    casters: Query<&GlobalTransform, Or<(With<Casting>, With<crate::player::SpellBar>)>>,
    carriers: Query<&SpellPos, Or<(With<Missile>, With<BeamCast>)>>,
    walkers: Query<(Entity, &CharacterController)>,
) {
    fallen.extend(died.read().map(|d| d.entity));
    fallen.retain(|e| bodies.contains(*e));
    queue.soft.bodies.clear();
    queue.walkers.clear();
    queue
        .walkers
        .extend(walkers.iter().map(|(entity, c)| Walker {
            entity,
            height: c.height,
        }));
    let near: Vec<DVec3> = casters
        .iter()
        .map(|g| g.translation())
        .chain(carriers.iter().map(|p| p.pos))
        .collect();
    if near.is_empty() {
        return;
    }
    let mut bones = Vec::new();
    for (e, gt, pose, vitality) in &bodies {
        let at = gt.translation();
        if !near
            .iter()
            .any(|p| p.distance_squared(at) < NEAR_M * NEAR_M)
        {
            continue;
        }
        // Its own health says whether it is up; without any, whether it has died.
        let down = match vitality {
            Some(v) => v.down(),
            None => fallen.contains(&e),
        };
        if down {
            continue;
        }
        bones.clear();
        bones.extend((0..pose.bones.len()).filter_map(|i| pose.bone_world(gt, i).map(|b| b.0)));
        queue
            .soft
            .bodies
            .push(SoftBody::from_bones(e, at, &bones, &pose.parents));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(e: Entity, at: DVec3) -> SoftBody {
        // A spine a metre long with a head, standing at `at`.
        let bones = [
            at + DVec3::Y * 0.2,
            at + DVec3::Y * 0.7,
            at + DVec3::Y * 1.2,
            at + DVec3::Y * 1.5,
        ];
        SoftBody::from_bones(e, at, &bones, &[None, Some(0), Some(1), Some(2)])
    }

    #[test]
    fn a_sweep_stops_at_the_first_body_in_its_way() {
        let (a, b) = (
            Entity::from_raw_u32(1).unwrap(),
            Entity::from_raw_u32(2).unwrap(),
        );
        let soft = SoftBodies {
            bodies: vec![
                body(b, DVec3::new(0.0, 0.0, -9.0)),
                body(a, DVec3::new(0.0, 0.0, -5.0)),
            ],
        };
        let from = DVec3::new(0.0, 1.0, 0.0);
        let hit = soft
            .sweep(from, Vec3::NEG_Z, 30.0, 0.1, &QueryFilter::default())
            .expect("a body in the way");
        assert_eq!(hit.entity, a);
        assert!(hit.distance > 4.0 && hit.distance < 5.0, "{}", hit.distance);
        assert!(
            hit.normal.z > 0.5,
            "the face toward the caster: {:?}",
            hit.normal
        );
        // Excluded (already pierced), the one behind it is next.
        let next = soft
            .sweep(from, Vec3::NEG_Z, 30.0, 0.1, &QueryFilter::excluding(a))
            .expect("the body behind");
        assert_eq!(next.entity, b);
        // Short of both, over both and off to the side, nothing.
        assert!(
            soft.sweep(from, Vec3::NEG_Z, 3.0, 0.1, &QueryFilter::default())
                .is_none()
        );
        let high = DVec3::new(0.0, 2.6, 0.0);
        assert!(
            soft.sweep(high, Vec3::NEG_Z, 30.0, 0.1, &QueryFilter::default())
                .is_none()
        );
        assert!(
            soft.sweep(from, Vec3::X, 30.0, 0.1, &QueryFilter::default())
                .is_none()
        );
    }

    #[test]
    fn the_nearer_of_a_wall_and_a_body_wins() {
        let a = Entity::from_raw_u32(1).unwrap();
        let wall = Entity::from_raw_u32(7).unwrap();
        let soft = SoftBodies {
            bodies: vec![body(a, DVec3::new(0.0, 0.0, -5.0))],
        };
        let from = DVec3::new(0.0, 1.0, 0.0);
        let at = |d: f32| {
            Some(Hit {
                entity: wall,
                point: from + DVec3::NEG_Z * d as f64,
                normal: Vec3::Z,
                distance: d,
                surface: SurfaceId::default(),
            })
        };
        let f = QueryFilter::default();
        // A wall behind the body: the body. A wall in front of it: the wall.
        assert_eq!(
            soft.nearer(at(8.0), from, Vec3::NEG_Z, 30.0, 0.1, &f)
                .unwrap()
                .entity,
            a
        );
        assert_eq!(
            soft.nearer(at(2.0), from, Vec3::NEG_Z, 30.0, 0.1, &f)
                .unwrap()
                .entity,
            wall
        );
        assert_eq!(
            soft.nearer(None, from, Vec3::NEG_Z, 30.0, 0.1, &f)
                .unwrap()
                .entity,
            a
        );
    }

    #[test]
    fn small_bones_add_no_spheres_and_long_ones_are_filled() {
        let e = Entity::from_raw_u32(1).unwrap();
        // A forearm 0.5 m long with three finger joints 2 cm apart at its end.
        let bones = [
            DVec3::ZERO,
            DVec3::X * 0.5,
            DVec3::X * 0.52,
            DVec3::X * 0.54,
            DVec3::X * 0.56,
        ];
        let b = SoftBody::from_bones(
            e,
            DVec3::ZERO,
            &bones,
            &[None, Some(0), Some(1), Some(2), Some(3)],
        );
        let r = b.spheres[0].1;
        assert!((THIN_M..=THICK_M).contains(&r));
        // Root, the forearm's end and its fill; no finger spheres.
        assert!(
            b.spheres.iter().all(|(c, _)| c.x <= 0.5 + 1e-9),
            "{:?}",
            b.spheres
        );
        let gaps = b.spheres.len();
        assert!(gaps >= 3, "the forearm is filled: {gaps}");
    }
}
