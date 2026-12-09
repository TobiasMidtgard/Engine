//! Crash damage for cars: a hard hit dents the body where it struck (the drawn body's
//! vertices pushed in along the blow, by a depth from the crash energy against the body's
//! crush stiffness, with crumple folds), knocks small pieces off near the impact (mirrors,
//! plates, grille, lamps, exhaust tips, spoilers) as loose debris, bends the suspension of a
//! wheel it lands near (toe and camber the car then pulls with), and holes the radiator in
//! a frontal hit, so the engine overheats and loses power.
//!
//! Crush stiffness: a car crumples ≈ 0.5 m into a barrier at 50 km/h, ½·m·v² = ½·k·d²,
//! so k ≈ 1.2 MN/m for a 1.5 t car.

use engine_assets::Assets;
use engine_core::math::{DVec3, Vec3, smoothstep};
use engine_core::prelude::*;
use engine_render::{Mesh, MeshRef, MeshRenderer, StandardMaterial};
use engine_world::physics::{Collider, ColliderShape, RigidBody, Velocity};
use engine_world::{DamageEvent, DamageKind};

use crate::chassis::VehicleForces;
use crate::craft::mesh::CraftVisual;
use crate::drivetrain::Drivetrain;
use crate::wheels::Wheels;

/// One dent, in the car's frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dent {
    pub at: Vec3,
    /// Unit direction the panel was pushed (into the car).
    pub dir: Vec3,
    pub depth: f32,
    pub radius: f32,
}

/// What a car has suffered. Put it on a car to make it take crash damage.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CarDamage {
    /// Crush stiffness, N/m.
    pub stiffness: f32,
    pub dents: Vec<Dent>,
    /// Radiator damage 0..1 (1 = no cooling left) and coolant temperature, °C.
    pub radiator: f32,
    pub coolant_c: f32,
    /// Engine damage 0..1 from the hit itself.
    pub engine: f32,
    /// Crash energy taken, J, and the number of hits.
    pub energy_j: f32,
    pub hits: u32,
    /// Pieces knocked off.
    pub detached: u32,
    /// Front and rear of the car (z, its frame), for frontal hits.
    pub front_z: f32,
    pub rear_z: f32,
    /// Bumped on every change, so the visuals know to re-dent.
    pub version: u32,
}

impl Default for CarDamage {
    fn default() -> Self {
        Self {
            stiffness: 1.2e6,
            dents: Vec::new(),
            radiator: 0.0,
            coolant_c: 85.0,
            engine: 0.0,
            energy_j: 0.0,
            hits: 0,
            detached: 0,
            front_z: -2.2,
            rear_z: 2.2,
            version: 0,
        }
    }
}

impl CarDamage {
    /// A car of `mass` kg between `front_z` and `rear_z`.
    pub fn for_car(mass: f32, front_z: f32, rear_z: f32) -> Self {
        Self {
            stiffness: 1.2e6 * (mass / 1_500.0).clamp(0.3, 4.0),
            front_z,
            rear_z,
            ..Default::default()
        }
    }

    /// How far a panel is pushed in at a point of the car's frame, and which way.
    pub fn offset(&self, p: Vec3) -> Vec3 {
        let mut off = Vec3::ZERO;
        for d in &self.dents {
            let r = (p - d.at).length() / d.radius;
            if r >= 1.0 {
                continue;
            }
            let w = (1.0 - r * r).powi(2);
            // Crumple folds across the blow: sheet metal buckles, it doesn't stay smooth.
            let side = d.dir.any_orthonormal_vector();
            let fold = ((p - d.at).dot(side) * 38.0).sin()
                * ((p - d.at).dot(d.dir.cross(side)) * 23.0).cos();
            off += d.dir * d.depth * w * (1.0 + 0.18 * fold);
        }
        off
    }

    /// Engine power left: a holed radiator lets the coolant boil and the engine pull back.
    pub fn power(&self) -> f32 {
        (1.0 - 0.55 * smoothstep(108.0, 128.0, self.coolant_c)) * (1.0 - 0.6 * self.engine)
    }
}

/// Turn crashes into dents, bent wheels and a holed radiator.
pub fn crash_damage_system(
    mut events: MessageReader<DamageEvent>,
    mut cars: Query<(&mut CarDamage, &VehicleForces, Option<&mut Wheels>)>,
) {
    for ev in events.read() {
        if ev.kind != DamageKind::Blunt {
            continue;
        }
        let Ok((mut dmg, forces, wheels)) = cars.get_mut(ev.target) else {
            continue;
        };
        let f = &forces.frame;
        let inv = f.rotation.inverse();
        let at = inv * (ev.point - f.position).as_vec3();
        let push = inv * ev.impulse;
        let energy = ev.amount * 2_000.0;
        if energy < 2_000.0 || push.length_squared() < 1e-6 {
            continue;
        }
        let dir = push.normalize();
        let depth = (2.0 * energy / dmg.stiffness).sqrt().min(0.7);
        let radius = 0.28 + depth * 1.4;
        dmg.dents.push(Dent {
            at,
            dir,
            depth,
            radius,
        });
        if dmg.dents.len() > 48 {
            dmg.dents.remove(0);
        }
        dmg.energy_j += energy;
        dmg.hits += 1;
        // A frontal hit reaches the radiator and, harder, the engine behind it.
        let length = (dmg.rear_z - dmg.front_z).max(1.0);
        let from_front = (at.z - dmg.front_z) / length;
        if from_front < 0.25 && dir.z > 0.3 {
            dmg.radiator = (dmg.radiator + depth / 0.25).min(1.0);
            dmg.engine = (dmg.engine + ((depth - 0.35) / 0.4).max(0.0)).min(1.0);
        }
        // A blow near a wheel bends its suspension: the wheel toes and cambers off line.
        if let Some(mut wheels) = wheels {
            for w in wheels.wheels.iter_mut() {
                let hub = w.mount - Vec3::Y * w.suspension.travel_m * 0.6;
                let near = (at - hub).length();
                if near > w.radius + 0.45 {
                    continue;
                }
                let bend = (depth * (1.0 - near / (w.radius + 0.45)) * 18.0).min(6.0);
                if bend < 0.2 {
                    continue;
                }
                let side = if w.mount.x >= 0.0 { 1.0 } else { -1.0 };
                // Pushed back from the front: toe-out; pushed in from the side: the top
                // folds in (negative camber) and the toe goes with the blow.
                let back = dir.z.clamp(-1.0, 1.0);
                let inward = (-dir.x * side).clamp(-1.0, 1.0);
                w.state.bent_toe_deg += -bend * (0.6 * back + 0.5 * inward);
                w.state.bent_camber_deg += -bend * 0.7 * inward.abs().max(0.3);
            }
        }
        dmg.version += 1;
    }
}

/// Coolant heats when the radiator can't shed the engine's heat; the engine loses power.
pub fn engine_heat_system(
    mut cars: Query<(&mut CarDamage, &VehicleForces, Option<&mut Drivetrain>)>,
) {
    for (mut dmg, forces, drivetrain) in &mut cars {
        let dt = forces.frame.dt;
        if dt <= 0.0 {
            continue;
        }
        let Some(mut d) = drivetrain else {
            continue;
        };
        let load = (d.state.throttle * d.state.rpm / d.engine.redline_rpm.max(1.0)).clamp(0.0, 1.0);
        let speed = forces.frame.linear.length();
        // A thermostat holds 90 °C while the radiator works; heat in grows with load.
        let cooling = (1.0 - dmg.radiator) * (1.4 + speed * 0.04);
        let heat = 0.25 + 1.8 * load;
        let c = dmg.coolant_c;
        let mut next = c + (heat - cooling * ((c - 30.0) / 60.0).max(0.0)) * dt;
        if dmg.radiator < 0.05 {
            next = next.min(92.0);
        }
        dmg.coolant_c = next.clamp(20.0, 140.0);
        let power = dmg.power();
        if (d.state.health - power).abs() > 1e-4 {
            d.state.health = power;
        }
    }
}

/// A drawn piece already dented: the undented mesh it came from.
#[derive(Component, Debug, Clone)]
pub struct Dented {
    pub original: String,
    pub version: u32,
}

/// Knocked off a car: loose debris (removed after a while).
#[derive(Component, Debug, Clone, Copy)]
pub struct Debris {
    pub age: f32,
}

/// Dent the drawn body pieces of damaged cars and knock small pieces near a fresh hit off.
#[allow(clippy::type_complexity)]
pub fn dent_visuals(
    mut commands: Commands,
    mut cars: Query<(&mut CarDamage, &VehicleForces, Option<&Velocity>)>,
    mut pieces: Query<(
        Entity,
        &ChildOf,
        &CraftVisual,
        &Transform,
        &mut MeshRenderer,
        Option<&Dented>,
    )>,
    meshes: Option<ResMut<Assets<Mesh>>>,
) {
    let Some(mut meshes) = meshes else {
        return;
    };
    for (e, parent, _, tf, mut r, dented) in &mut pieces {
        let Ok((mut dmg, forces, vel)) = cars.get_mut(parent.parent()) else {
            continue;
        };
        if dmg.version == 0 || dented.is_some_and(|d| d.version == dmg.version) {
            continue;
        }
        let original = match (dented, &r.mesh) {
            (Some(d), _) => d.original.clone(),
            (None, MeshRef::Asset(k)) => k.clone(),
            _ => continue,
        };
        let Some(src) = meshes.by_key(&original).and_then(|h| meshes.get(h)) else {
            continue;
        };
        let to_car = |p: Vec3| tf.translation.as_vec3() + tf.rotation * (p * tf.scale);
        // The piece's extent and centre (car frame).
        let (lo, hi) = src.vertices.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(a, b), v| {
                let p = to_car(Vec3::from(v.position));
                (a.min(p), b.max(p))
            },
        );
        let centre = (lo + hi) * 0.5;
        let size = (hi - lo).max_element();
        // Small pieces right at the last hit come off.
        if let Some(last) = dmg.dents.last()
            && size < 0.7
            && last.depth > 0.06
            && (centre - last.at).length() < last.radius * 0.75
            && (centre - last.at).dot(last.dir) < last.depth + 0.12
        {
            let f = &forces.frame;
            let world_tf = Transform {
                translation: f.position + (f.rotation * centre).as_dvec3(),
                rotation: f.rotation * tf.rotation,
                scale: tf.scale,
            };
            let mut mesh = src.clone();
            for v in &mut mesh.vertices {
                let p = to_car(Vec3::from(v.position)) - centre;
                v.position = (tf.rotation.inverse() * p / tf.scale).into();
            }
            let key = format!("{original}#debris{}", e.to_bits());
            meshes.insert_keyed(&key, mesh);
            let mut renderer = r.clone();
            renderer.mesh = MeshRef::Asset(key);
            let base = vel.map_or(f.linear, |v| v.linear);
            let kick = (-last.dir + Vec3::Y * 0.6) * (1.5 + last.depth * 6.0);
            commands.spawn((
                world_tf,
                renderer,
                RigidBody::dynamic().with_mass((size * 8.0).clamp(0.3, 12.0)),
                Collider {
                    shape: ColliderShape::Cuboid {
                        half_extents: ((hi - lo) * 0.5).max(Vec3::splat(0.02)),
                    },
                    ..Default::default()
                },
                Velocity {
                    linear: base + f.rotation * kick,
                    angular: Vec3::new(3.0, 5.0, -2.0) * last.depth * 10.0,
                },
                Debris { age: 0.0 },
            ));
            commands.entity(e).despawn();
            dmg.detached += 1;
            continue;
        }
        // Dent the piece: push each vertex in along the blows, then fix its normals.
        let mut mesh = src.clone();
        let inv = tf.rotation.inverse();
        let mut moved = false;
        for v in &mut mesh.vertices {
            let p = to_car(Vec3::from(v.position));
            let off = dmg.offset(p);
            if off != Vec3::ZERO {
                moved = true;
                v.position = (Vec3::from(v.position) + inv * off / tf.scale).into();
            }
        }
        if !moved {
            commands.entity(e).insert(Dented {
                original,
                version: dmg.version,
            });
            continue;
        }
        recompute_normals(&mut mesh);
        let key = format!("{original}#dent{}", e.to_bits());
        meshes.insert_keyed(&key, mesh);
        r.mesh = MeshRef::Asset(key);
        commands.entity(e).insert(Dented {
            original,
            version: dmg.version,
        });
    }
}

/// Smooth normals from the triangles (vertices shared by position get one normal).
fn recompute_normals(mesh: &mut Mesh) {
    let n = mesh.vertices.len();
    let mut acc = vec![Vec3::ZERO; n];
    for t in mesh.indices.as_chunks::<3>().0 {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        let pa = Vec3::from(mesh.vertices[a].position);
        let pb = Vec3::from(mesh.vertices[b].position);
        let pc = Vec3::from(mesh.vertices[c].position);
        let fnrm = (pb - pa).cross(pc - pa);
        for i in [a, b, c] {
            acc[i] += fnrm;
        }
    }
    for (v, a) in mesh.vertices.iter_mut().zip(acc) {
        let old = Vec3::from(v.normal);
        let nn = a.normalize_or(old);
        // Keep hard edges hard: only follow the new normal where it stays close.
        v.normal = if nn.dot(old) > 0.2 {
            nn.into()
        } else {
            old.into()
        };
    }
}

/// Debris fades out of the world after a minute.
pub fn debris_system(
    mut commands: Commands,
    time: Option<Res<Time>>,
    mut q: Query<(Entity, &mut Debris)>,
) {
    let Some(time) = time else {
        return;
    };
    let dt = time.delta_secs();
    for (e, mut d) in &mut q {
        d.age += dt;
        if d.age > 60.0 {
            commands.entity(e).despawn();
        }
    }
}

/// Where a point of the car's frame is in the world.
pub fn to_world(forces: &VehicleForces, p: Vec3) -> DVec3 {
    forces.frame.position + (forces.frame.rotation * p).as_dvec3()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fifty_kmh_barrier_hit_crumples_half_a_metre() {
        let d = CarDamage::for_car(1_500.0, -2.2, 2.2);
        let v: f32 = 50.0 / 3.6;
        let e = 0.5 * 1_500.0 * v * v;
        let depth = (2.0 * e / d.stiffness).sqrt();
        assert!((0.4..0.6).contains(&depth), "{depth}");
    }

    #[test]
    fn dents_push_in_and_fade_out() {
        let mut d = CarDamage::default();
        d.dents.push(Dent {
            at: Vec3::new(0.0, 0.5, -2.2),
            dir: Vec3::Z,
            depth: 0.3,
            radius: 0.7,
        });
        let at = d.offset(Vec3::new(0.0, 0.5, -2.2));
        assert!(at.z > 0.2, "{at}");
        assert_eq!(d.offset(Vec3::new(0.0, 0.5, 0.0)), Vec3::ZERO);
    }

    #[test]
    fn a_holed_radiator_cooks_the_engine() {
        let mut d = CarDamage {
            radiator: 1.0,
            ..Default::default()
        };
        assert!((d.power() - 1.0).abs() < 1e-3);
        d.coolant_c = 130.0;
        assert!(d.power() < 0.5);
    }
}

/// A brake disc that glows with its temperature (a dull red from about 700 °C, plain to see
/// in daylight past 900 °C, as race discs run), read from the car's [`Wheels`] brake state.
#[derive(Component, Debug, Clone)]
pub struct DiscGlow {
    pub car: Entity,
    /// The wheel's index in the car's [`Wheels`].
    pub index: usize,
    pub base: StandardMaterial,
    /// Quantized glow level currently shown.
    pub level: u8,
}

/// Brake discs glowing with heat: blackbody colour and brightness, a few dozen levels so the
/// materials stay few.
pub fn disc_glow_visuals(cars: Query<&Wheels>, mut q: Query<(&mut DiscGlow, &mut MeshRenderer)>) {
    for (mut glow, mut r) in &mut q {
        let Some(w) = cars
            .get(glow.car)
            .ok()
            .and_then(|c| c.wheels.get(glow.index))
        else {
            continue;
        };
        let (level, color, strength) = disc_glow(w.state.brake.disc_c);
        if level == glow.level {
            continue;
        }
        glow.level = level;
        let mut m = glow.base;
        if level > 0 {
            m = m.with_emissive(color, strength);
        }
        r.material = m.into();
    }
}

/// Glow level (0 = none), colour and emissive strength of a disc at `disc_c` °C.
pub fn disc_glow(disc_c: f32) -> (u8, [f32; 3], f32) {
    const STEPS: f32 = 24.0;
    const MAX_LOG: f32 = 5.0;
    let (color, strength) = crate::ship::blackbody(disc_c + 273.15);
    let level = ((strength + 1.0).log10() / MAX_LOG * STEPS).clamp(0.0, STEPS) as u8;
    let s = 10f32.powf(level as f32 / STEPS * MAX_LOG) - 1.0;
    (level, color, s)
}
