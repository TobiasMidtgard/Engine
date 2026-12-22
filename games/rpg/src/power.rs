//! Power you can see, in the game (wiki play/combat.md, "Power you can see"; how much each blow
//! does is `engine_rpg::power`): the stronger the striker, the more the world around a blow
//! moves.
//!
//! * **Felt** (a human from level 25): a swing pushes the grass flat around where it falls and
//!   lifts a little dust, then the grass springs back.
//! * **Awakened**: the ground cracks where the blow falls (the particles module's chip mark,
//!   cracks reaching out), chips and clods fly, a ring of air runs out across the ground, the
//!   grass stays down for a few seconds, saplings are stripped or felled and loose things are
//!   thrown. The view shakes and the world all but stops for a heartbeat.
//! * **Ascendant**: a crater (a `TerrainEdit` taken out of the land), longer cracks round it,
//!   grown trees within a couple of metres topple, dust hangs; and the grass parts round the
//!   Ascendant wherever they walk.
//!
//! The air, the breaking and the felling are one `WorldImpulse` from the blow: the physics,
//! foliage, smoke, water, weather, vfx and audio modules each answer it as they answer a blast
//! (a blow with energy is an explosion to them, heard as one). What is the game's own: the
//! grass pushed flat (a growing and fading `GrassBender`), the ring, the chips, the crater
//! and the marks, the camera's shake and the hit-stop.
//!
//! Blows come from the hero's swings ([`Swung`], written by `strikes`), from strong foes' swings
//! (an `AttackEvent` from a body whose level makes it Felt or more lands when its windup ends)
//! and from an Awakened body's hard landing.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::physics::{PhysicsQueries, QueryFilter};
use engine::world::{
    AttackEvent, AttackKind, EditOp, EditShape, LocomotionState, NoiseEvent, SmokeEmission,
    StoryEvent, TerrainEdit, WorldImpulse,
};
use engine_movement::CameraFx;
use engine_movement::mover::Mover;
use engine_rpg::power::{self, Blow, Might};
use serde_json::{Value, json};

use crate::flow::hero;

/// The most grass benders a blow keeps at once (the renderer draws the 16 nearest the camera,
/// and feet need some).
const BENDS_MAX: usize = 6;
/// The most chips lying about at once.
const CHIPS_MAX: usize = 160;
/// Chips lie this long before they sink away, s (Awakened; an Ascendant's twice as long).
const CHIP_LIE_S: f32 = 90.0;
/// The cracks stay this long, s (Awakened; an Ascendant's four times as long).
const MARK_LIFE_S: f32 = 180.0;
/// A blow shakes the view at full strength this near the camera's character, and not at all
/// past [`SHAKE_GONE_M`].
const SHAKE_FULL_M: f64 = 6.0;
const SHAKE_GONE_M: f64 = 45.0;
/// How long the ring of air takes to run out, s.
const RING_S: f32 = 0.42;
/// The ring's look: a dusty pale air, this see-through at first.
const RING_RGB: u32 = 0xe2d8c6;
const RING_ALPHA: f32 = 0.38;
/// How far a hard landing is felt below the feet: the hero's transform is the capsule's
/// middle, m.
const HERO_MID_M: f64 = 0.95;

/// A blow struck somewhere: the hero's swing (written by `strikes`), a strong foe's, or a hard
/// landing (`fall_mps` > 0).
#[derive(Message, Debug, Clone, Copy)]
pub struct Swung {
    pub who: Entity,
    /// Where it falls (on the ground below this point).
    pub at: DVec3,
    /// Which way the swing went (horizontal).
    pub dir: Vec3,
    /// The swing's heft (`power::swing_weight`).
    pub weight: f32,
    /// It struck someone, who took half of it.
    pub landed: bool,
    /// A landing at this fall speed, m/s (0: a swing).
    pub fall_mps: f32,
}

/// Grass pushed flat around a blow: the radius grows fast, holds, and lets go slowly.
#[derive(Component, Debug, Clone, Copy)]
struct Bend {
    t: f32,
    max_m: f32,
    hold_s: f32,
    ground: f64,
}

/// How fast a bend rises and lets go, s.
const BEND_RISE_S: f32 = 0.12;
const BEND_FALL_S: f32 = 0.9;

/// The ring of air running out from an Awakened or Ascendant blow.
#[derive(Component, Debug, Clone, Copy)]
struct Ring {
    t: f32,
    reach_m: f32,
    at: DVec3,
}

/// A chip of stone or a clod thrown by a blow.
#[derive(Component, Debug, Clone, Copy)]
struct Chip {
    vel: Vec3,
    spin: Vec3,
    bounced: bool,
    resting: bool,
    t: f32,
    lie_s: f32,
    scale: f32,
}

/// The grass parted round an Ascendant.
#[derive(Component, Debug, Clone, Copy)]
struct Aura {
    of: Entity,
}

/// Strong foes' swings on their way down: who, seconds until the blow lands, struck someone.
#[derive(Resource, Debug, Default)]
struct Windups(Vec<(Entity, f32, bool)>);

/// What the last blow did, for the tour and scripts (`rpg.unleash`).
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct LastBlow {
    pub blow: Blow,
    pub at: DVec3,
    pub who: Option<Entity>,
}

/// The ground under `p`: the land, or anything solid the physics knows above it.
fn ground_at(world: &World, p: DVec3) -> f64 {
    let land = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(p + DVec3::Y * 1.5));
    let hit = world.get_resource::<PhysicsQueries>().and_then(|q| {
        q.0.raycast(
            p + DVec3::Y * 1.5,
            Vec3::NEG_Y,
            4.0,
            &QueryFilter::default(),
        )
        .filter(|h| h.normal.y > 0.6)
        .map(|h| h.point.y)
    });
    match (land, hit) {
        (Some(l), Some(h)) => l.max(h),
        (l, h) => l.or(h).unwrap_or(p.y),
    }
}

/// Whether the ground at `p` is earth (clods fly) rather than stone (chips do).
fn earthy(world: &World, p: DVec3) -> bool {
    let Some(sample) = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.sample(p + DVec3::Y * 1.5))
    else {
        return true;
    };
    let name = world
        .get_resource::<SurfaceMaterials>()
        .map_or(String::new(), |m| m.get(sample.surface).name.clone());
    !matches!(
        name.as_str(),
        "rock" | "concrete" | "metal" | "ice" | "glass"
    )
}

/// Turns each blow into what it does to the world (`Update`).
fn unleash(world: &mut World, mut seen: Local<MessageCursor<Swung>>) {
    let swings: Vec<Swung> = match world.get_resource::<Messages<Swung>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for s in swings {
        let (might, level) = power::might_of(world, s.who);
        let blow = if s.fall_mps > 0.0 {
            power::landing(might, level, s.fall_mps)
        } else {
            power::blow(might, level, s.weight, s.landed)
        };
        if blow.is_nothing() {
            continue;
        }
        let gy = ground_at(world, s.at);
        let p = DVec3::new(s.at.x, gy, s.at.z);
        strike_the_world(world, s.who, p, s.dir, &blow);
        world.insert_resource(LastBlow {
            blow,
            at: p,
            who: Some(s.who),
        });
    }
}

/// Everything one blow at `p` (on the ground) does.
fn strike_the_world(world: &mut World, who: Entity, p: DVec3, dir: Vec3, blow: &Blow) {
    // The air, the breaking and the felling, for every module that answers a blast.
    let impulse = WorldImpulse {
        center: p + DVec3::Y * 0.3,
        radius: blow.reach_m,
        strength: blow.air_mps,
        energy_j: blow.energy_j,
        heat_c: 0.0,
        source: Some(who),
    };
    world.write_message(impulse);
    if let Some(noise) = impulse.noise() {
        world.write_message(noise);
    } else {
        // A felt swing is only a whoosh: heard close by.
        world.write_message(NoiseEvent {
            position: p,
            radius: blow.bend_m * 2.0,
            source: Some(who),
        });
    }
    // The grass pushed flat.
    let hold = blow.flat_s;
    let mut bends: Vec<(Entity, f32)> = world
        .query::<(Entity, &Bend)>()
        .iter(world)
        .map(|(e, b)| (e, b.t))
        .collect();
    if bends.len() >= BENDS_MAX {
        bends.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (e, _) in bends.iter().take(bends.len() + 1 - BENDS_MAX) {
            world.despawn(*e);
        }
    }
    world.spawn((
        Name::new("blow bend"),
        Transform::from_translation(p + DVec3::Y * f64::from(blow.bend_m) * 0.4),
        engine::render::GrassBender { radius: 0.05 },
        Bend {
            t: 0.0,
            max_m: blow.bend_m,
            hold_s: hold,
            ground: p.y,
        },
    ));
    let ascendant = blow.might == Might::Ascendant;
    // The cracks: the particles module's chip mark, a pock with cracks reaching out.
    if blow.crack_m > 0.0 {
        let life = MARK_LIFE_S * if ascendant { 4.0 } else { 1.0 };
        mark(world, p, blow.crack_m, life);
        if ascendant {
            // Broken ground round the rim, so the cracks run on past the crater.
            let n = 6;
            for i in 0..n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU + 0.4 * (i % 2) as f32;
                let off = Vec3::new(a.cos(), 0.0, a.sin()) * blow.crack_m * 0.75;
                let q = p + off.as_dvec3();
                let q = DVec3::new(q.x, ground_at(world, q), q.z);
                mark(world, q, blow.crack_m * 0.4, life);
            }
        }
    }
    // The crater: a bowl taken out of the land, its floor turned to raw earth.
    if blow.crater_m > 0.0 && blow.crater_depth_m > 0.0 {
        let (r, below) = power::crater_sphere(blow.crater_m, blow.crater_depth_m);
        world.write_message(TerrainEdit {
            center: p - DVec3::Y * f64::from(below),
            shape: EditShape::Sphere { radius: r },
            op: EditOp::Remove,
            surface: None,
            source: Some(who),
        });
        let dirt = world
            .get_resource::<SurfaceMaterials>()
            .and_then(|m| m.id("dirt"));
        if dirt.is_some() {
            world.write_message(TerrainEdit {
                center: p,
                shape: EditShape::Sphere {
                    radius: blow.crater_m * 1.2,
                },
                op: EditOp::Paint,
                surface: dirt,
                source: Some(who),
            });
        }
    }
    // Chips and clods.
    if blow.chips > 0 {
        throw_chips(world, p, dir, blow);
    }
    // The ring of air.
    if blow.ring {
        world.spawn((
            Name::new("blow ring"),
            Transform::from_translation(p + DVec3::Y * 0.12).with_scale(Vec3::new(0.3, 0.5, 0.3)),
            MeshRenderer::new(
                Shape::Torus {
                    radius: 1.0,
                    tube: 0.05,
                    segments: 48,
                },
                ring_look(RING_ALPHA),
            )
            .without_shadows(),
            Ring {
                t: 0.0,
                reach_m: blow.reach_m,
                at: p,
            },
        ));
    }
    // Dust that hangs after an Ascendant's blow.
    if ascendant {
        world.write_message(SmokeEmission {
            position: p + DVec3::Y * 0.4,
            velocity: Vec3::new(0.0, 0.9, 0.0),
            radius: blow.crater_m.max(1.0),
            mass_kg: 2.5,
            temperature_c: 18.0,
            darkness: 0.25,
        });
    }
    // The view shakes, by how near the blow fell.
    shake(world, p, blow.trauma);
    // The world all but stops for a heartbeat.
    if blow.stop_s > 0.0
        && let Some(mut d) = world.get_resource_mut::<TimeDilation>()
    {
        d.pulse("power", 0.12, blow.stop_s);
    }
    if blow.might >= Might::Awakened {
        world.write_message(StoryEvent {
            kind: "power_seen".into(),
            actor: Some(who),
            item: blow.might.id().into(),
            amount: f64::from(blow.energy_j),
            ..Default::default()
        });
    }
}

/// The ring of air's look, this see-through.
fn ring_look(alpha: f32) -> StandardMaterial {
    StandardMaterial::hex(RING_RGB)
        .with_roughness(1.0)
        .with_alpha(alpha)
}

/// A chip mark (a pock with cracks) on the ground at `p`.
fn mark(world: &mut World, p: DVec3, radius: f32, life: f32) {
    let _ = engine::core::registry::call_api(
        world,
        "vfx.mark",
        json!({
            "kind": "chip",
            "position": [p.x, p.y + 0.02, p.z],
            "normal": [0.0, 1.0, 0.0],
            "radius": radius,
            "life": life,
        }),
    );
}

/// Shakes the camera following the hero by `trauma`, less the further `p` is from them.
fn shake(world: &mut World, p: DVec3, trauma: f32) {
    if trauma <= 0.0 {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(hp) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let d = hp.distance(p);
    let k = (1.0 - ((d - SHAKE_FULL_M) / (SHAKE_GONE_M - SHAKE_FULL_M)).clamp(0.0, 1.0)) as f32;
    if k <= 0.0 {
        return;
    }
    let mut q = world.query::<&mut CameraFx>();
    for mut fx in q.iter_mut(world) {
        if fx.target.is_none() || fx.target == Some(h) {
            fx.trauma = fx.trauma.max(trauma * k).min(1.0);
        }
    }
}

/// A little hash for the chips' spread, so a blow throws the same way each run.
fn jitter(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0
}

/// Throws `blow.chips` chips (or clods, on earth) out from `p`, mostly away from the swing's
/// start.
fn throw_chips(world: &mut World, p: DVec3, dir: Vec3, blow: &Blow) {
    let mut lying: Vec<(Entity, f32)> = world
        .query::<(Entity, &Chip)>()
        .iter(world)
        .map(|(e, c)| (e, c.t))
        .collect();
    let n = blow.chips as usize;
    if lying.len() + n > CHIPS_MAX {
        lying.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (e, _) in lying.iter().take(lying.len() + n - CHIPS_MAX) {
            world.despawn(*e);
        }
    }
    let earth = earthy(world, p);
    let (rgb, rough) = if earth {
        (0x5b4a38, 1.0)
    } else {
        (0x7a766e, 0.85)
    };
    let salt = (p.x * 13.0 + p.z * 7.0).abs() as u32;
    let lie = CHIP_LIE_S
        * if blow.might == Might::Ascendant {
            2.0
        } else {
            1.0
        };
    let fwd = if dir.length_squared() > 0.5 {
        dir.normalize()
    } else {
        Vec3::Z
    };
    for i in 0..n as u32 {
        let a = jitter(i, salt) * std::f32::consts::TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        // Half again as many fly on along the swing.
        let out = (out + fwd * 0.6).normalize_or_zero();
        let speed = blow.chip_mps * (0.5 + jitter(i, salt ^ 0x51) * 0.8);
        let up = blow.chip_mps * (0.55 + jitter(i, salt ^ 0xa3) * 0.7);
        let size = 0.035 + jitter(i, salt ^ 0x77) * 0.09;
        let size = if blow.might == Might::Ascendant {
            size * 1.6
        } else {
            size
        };
        world.spawn((
            Name::new("blow chip"),
            Transform::from_translation(p + DVec3::Y * 0.08)
                .with_rotation(Quat::from_rotation_y(a)),
            MeshRenderer::new(
                Shape::Rock {
                    size: [size, size * 0.7, size * 0.85],
                    seed: salt.wrapping_add(i),
                    detail: 1,
                },
                StandardMaterial::hex(rgb).with_roughness(rough),
            ),
            Chip {
                vel: out * speed + Vec3::Y * up,
                spin: Vec3::new(
                    jitter(i, 3) * 14.0 - 7.0,
                    jitter(i, 5) * 14.0 - 7.0,
                    jitter(i, 9) * 14.0 - 7.0,
                ),
                bounced: false,
                resting: false,
                t: 0.0,
                lie_s: lie,
                scale: 1.0,
            },
        ));
    }
}

/// Grass pushed flat grows, holds and lets go (`Update`).
fn bends(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let live: Vec<(Entity, Bend)> = world
        .query::<(Entity, &Bend)>()
        .iter(world)
        .map(|(e, b)| (e, *b))
        .collect();
    for (e, mut b) in live {
        b.t += dt;
        let end = BEND_RISE_S + b.hold_s + BEND_FALL_S;
        if b.t >= end {
            world.despawn(e);
            continue;
        }
        let k = if b.t < BEND_RISE_S {
            b.t / BEND_RISE_S
        } else if b.t < BEND_RISE_S + b.hold_s {
            1.0
        } else {
            1.0 - (b.t - BEND_RISE_S - b.hold_s) / BEND_FALL_S
        };
        let k = k * k * (3.0 - 2.0 * k);
        let r = (b.max_m * k).max(0.02);
        if let Some(mut g) = world.get_mut::<engine::render::GrassBender>(e) {
            g.radius = r;
        }
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation.y = b.ground + f64::from(r) * 0.4;
        }
        world.entity_mut(e).insert(b);
    }
}

/// The ring of air runs out across the ground and thins away (`Update`).
fn rings(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let live: Vec<(Entity, Ring)> = world
        .query::<(Entity, &Ring)>()
        .iter(world)
        .map(|(e, r)| (e, *r))
        .collect();
    for (e, mut ring) in live {
        ring.t += dt;
        let k = ring.t / RING_S;
        if k >= 1.0 {
            world.despawn(e);
            continue;
        }
        let ease = 1.0 - (1.0 - k).powi(3);
        let r = 0.3 + (ring.reach_m * 0.85 - 0.3) * ease;
        let rise = 0.12 + 0.25 * k as f64;
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = ring.at + DVec3::Y * rise;
            t.scale = Vec3::new(r, 0.5 + 0.8 * k, r);
        }
        if let Some(mut m) = world.get_mut::<MeshRenderer>(e) {
            m.material = ring_look(RING_ALPHA * (1.0 - k).powf(1.5)).into();
        }
        world.entity_mut(e).insert(ring);
    }
}

/// Chips fly, bounce once, lie, and sink away (`Update`).
fn chips(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    if dt <= 0.0 {
        return;
    }
    let live: Vec<(Entity, Chip, Transform)> = world
        .query::<(Entity, &Chip, &Transform)>()
        .iter(world)
        .map(|(e, c, t)| (e, *c, *t))
        .collect();
    for (e, mut c, mut t) in live {
        c.t += dt;
        if c.resting {
            if c.t > c.lie_s {
                c.scale -= dt / 4.0;
                if c.scale <= 0.05 {
                    world.despawn(e);
                    continue;
                }
                t.scale = Vec3::splat(c.scale);
                t.translation.y -= f64::from(dt) * 0.01;
            }
        } else {
            c.vel.y -= 9.81 * dt;
            t.translation += (c.vel * dt).as_dvec3();
            t.rotation = (Quat::from_scaled_axis(c.spin * dt) * t.rotation).normalize();
            let g = world
                .get_resource::<engine::world::Ground>()
                .and_then(|g| g.0.height(t.translation + DVec3::Y))
                .unwrap_or(t.translation.y - 1.0);
            if t.translation.y <= g && c.vel.y < 0.0 {
                t.translation.y = g;
                if c.bounced || c.vel.length() < 1.5 {
                    c.resting = true;
                    c.t = 0.0;
                } else {
                    c.bounced = true;
                    c.vel = Vec3::new(c.vel.x * 0.35, -c.vel.y * 0.3, c.vel.z * 0.35);
                    c.spin *= 0.4;
                }
            }
        }
        world.entity_mut(e).insert((c, t));
    }
}

/// Strong foes' swings land when their windup ends (`Update`).
fn foe_swings(world: &mut World, mut seen: Local<MessageCursor<AttackEvent>>) {
    let h = hero(world);
    let new: Vec<AttackEvent> = match world.get_resource::<Messages<AttackEvent>>() {
        Some(m) => seen
            .read(m)
            .copied()
            .filter(|a| matches!(a.kind, AttackKind::Melee | AttackKind::Dash))
            .filter(|a| Some(a.attacker) != h)
            .collect(),
        None => Vec::new(),
    };
    let dt = world.resource::<Time>().delta_secs();
    let mut windups = std::mem::take(&mut world.resource_mut::<Windups>().0);
    for a in new {
        if power::might_of(world, a.attacker).0 > Might::Ordinary {
            windups.push((a.attacker, a.windup_secs.max(0.0), a.target.is_some()));
        }
    }
    let mut left = Vec::new();
    for (who, secs, landed) in windups {
        let secs = secs - dt;
        if secs > 0.0 {
            left.push((who, secs, landed));
            continue;
        }
        let Some(t) = world.get::<Transform>(who).copied() else {
            continue;
        };
        let dir = world
            .get::<Mover>(who)
            .map(|m| m.facing)
            .unwrap_or_else(|| (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero());
        world.write_message(Swung {
            who,
            at: t.translation + dir.as_dvec3() * 1.4,
            dir,
            weight: 1.0,
            landed,
            fall_mps: 0.0,
        });
    }
    world.resource_mut::<Windups>().0 = left;
}

/// A hard landing by the hero strikes the ground, once they are Awakened (`Update`).
fn landings(world: &mut World, mut was: Local<(bool, f32)>) {
    let Some(h) = hero(world) else { return };
    let Some(loco) = world.get::<LocomotionState>(h).cloned() else {
        return;
    };
    let (was_grounded, fall) = *was;
    *was = (loco.grounded, (-loco.velocity.y).max(0.0));
    if loco.grounded && !was_grounded && fall >= power::LANDING_FROM_MPS {
        let Some(mid) = world.get::<Transform>(h).map(|t| t.translation) else {
            return;
        };
        world.write_message(Swung {
            who: h,
            at: mid - DVec3::Y * HERO_MID_M,
            dir: Vec3::ZERO,
            weight: 1.0,
            landed: false,
            fall_mps: fall,
        });
    }
}

/// The grass parts round an Ascendant hero wherever they go (`Update`).
fn aura(world: &mut World) {
    let h = hero(world);
    let reach = h.map_or(0.0, |h| power::might_of(world, h).0.aura_m());
    let mut q = world.query::<(Entity, &Aura)>();
    let have: Vec<(Entity, Entity)> = q.iter(world).map(|(e, a)| (e, a.of)).collect();
    let Some(h) = h.filter(|_| reach > 0.0) else {
        for (e, _) in have {
            world.despawn(e);
        }
        return;
    };
    let Some(mid) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let at = mid - DVec3::Y * HERO_MID_M + DVec3::Y * f64::from(reach) * 0.4;
    match have.iter().find(|(_, of)| *of == h) {
        Some(&(e, _)) => {
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = at;
            }
        }
        None => {
            world.spawn((
                Name::new("ascendant aura"),
                Transform::from_translation(at),
                engine::render::GrassBender { radius: reach },
                Aura { of: h },
            ));
        }
    }
}

pub fn register(app: &mut App) {
    app.add_message::<Swung>()
        .add_message::<AttackEvent>()
        .add_message::<WorldImpulse>()
        .add_message::<TerrainEdit>()
        .add_message::<SmokeEmission>()
        .init_resource::<Windups>()
        .init_resource::<LastBlow>()
        .add_systems(
            Update,
            (foe_swings, landings, unleash, bends, rings, chips, aura).chain(),
        );
    app.register_api(
        "rpg.last_blow",
        "What the last blow did to the world: {who, at, blow}.",
        "{}",
        |world, _args: Value| {
            let last = *world.resource::<LastBlow>();
            Ok(json!({
                "who": last.who.map(|e| e.to_bits()),
                "at": [last.at.x, last.at.y, last.at.z],
                "blow": last.blow,
            }))
        },
    );
    app.register_api(
        "rpg.unleash",
        "A blow from the player as their might makes it (wiki combat.md, Power you can see), \
         without a swing: {at? [x, y, z] (default where a swing would fall), weight? (0.6 to \
         1.6), landed?, fall_mps? (a landing instead)} -> what it did.",
        r#"{"weight": 1.2}"#,
        |world, args: Value| {
            let h = hero(world).ok_or("no hero")?;
            let mid = world
                .get::<Transform>(h)
                .map(|t| t.translation)
                .ok_or("no hero")?;
            let facing = crate::flow::facing(world, h);
            let at = match args.get("at").and_then(Value::as_array) {
                Some(a) if a.len() == 3 => DVec3::new(
                    a[0].as_f64().unwrap_or(0.0),
                    a[1].as_f64().unwrap_or(0.0),
                    a[2].as_f64().unwrap_or(0.0),
                ),
                _ => mid - DVec3::Y * HERO_MID_M + facing.as_dvec3() * 1.6,
            };
            let weight = args.get("weight").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            let landed = args.get("landed").and_then(Value::as_bool).unwrap_or(false);
            let fall = args.get("fall_mps").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let (might, level) = power::might_of(world, h);
            world.write_message(Swung {
                who: h,
                at,
                dir: facing,
                weight,
                landed,
                fall_mps: fall,
            });
            Ok(json!({
                "might": might.id(),
                "level": level,
                "at": [at.x, at.y, at.z],
                "blow": if fall > 0.0 {
                    power::landing(might, level, fall)
                } else {
                    power::blow(might, level, weight, landed)
                },
            }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_rpg::stats::{Being, Progress};
    use engine_rpg::{RpgPlugin, RpgRecords};

    fn app_with(level: u32, being: Being) -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_xyz(0.0, 0.95, 0.0),
                Progress {
                    level,
                    being,
                    ..Default::default()
                },
            ))
            .id();
        app.update();
        (app, h)
    }

    fn swing(app: &mut App, h: Entity) {
        app.world.write_message(Swung {
            who: h,
            at: DVec3::new(0.0, 0.0, -1.5),
            dir: Vec3::NEG_Z,
            weight: 1.0,
            landed: false,
            fall_mps: 0.0,
        });
        app.update();
    }

    fn count<C: Component>(app: &mut App) -> usize {
        app.world.query::<&C>().iter(&app.world).count()
    }

    /// An ordinary swing leaves the world alone; a felt one pushes the grass; an Awakened one
    /// throws the air with energy to break things, chips fly and a ring runs out.
    #[test]
    fn the_world_answers_a_blow_as_the_striker_has_grown() {
        let (mut app, h) = app_with(8, Being::Human);
        swing(&mut app, h);
        assert_eq!(count::<Bend>(&mut app), 0);
        assert!(app.world.resource::<LastBlow>().who.is_none());

        let (mut app, h) = app_with(45, Being::Human);
        swing(&mut app, h);
        assert_eq!(count::<Bend>(&mut app), 1);
        assert_eq!(count::<Chip>(&mut app), 0, "a human breaks nothing");
        let last = *app.world.resource::<LastBlow>();
        assert_eq!(last.blow.energy_j, 0.0);

        let (mut app, h) = app_with(70, Being::Awakened);
        let mut cursor = app.world.resource::<Messages<WorldImpulse>>().get_cursor();
        swing(&mut app, h);
        let blasts: Vec<WorldImpulse> = cursor
            .read(app.world.resource::<Messages<WorldImpulse>>())
            .copied()
            .collect();
        assert_eq!(blasts.len(), 1);
        assert!(blasts[0].energy_j > 50e3 && blasts[0].strength > 7.0);
        assert_eq!(blasts[0].source, Some(h));
        assert!(count::<Chip>(&mut app) >= 5);
        assert_eq!(count::<Ring>(&mut app), 1);
        assert_eq!(count::<Bend>(&mut app), 1);
        // A second blow adds its own grass bend; the oldest go past six.
        for _ in 0..7 {
            swing(&mut app, h);
        }
        assert_eq!(count::<Bend>(&mut app), BENDS_MAX);
    }

    #[test]
    fn chips_spread_the_same_way_every_run_and_all_round() {
        let a: Vec<f32> = (0..24).map(|i| jitter(i, 7)).collect();
        let b: Vec<f32> = (0..24).map(|i| jitter(i, 7)).collect();
        assert_eq!(a, b);
        assert!(a.iter().all(|v| (0.0..=1.0).contains(v)));
        // Spread: some in each quarter.
        for q in 0..4 {
            let lo = q as f32 * 0.25;
            assert!(a.iter().any(|v| *v >= lo && *v < lo + 0.25), "quarter {q}");
        }
    }
}
