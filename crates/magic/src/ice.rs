//! Still water (round 27): frost freezes water into ice that carries you, fire melts it, and
//! a storm spell that lands in water shocks whoever stands in it.
//!
//! `engine_world::FreezeRequest` is the contract ("freeze open water into walkable ice"; a
//! negative `secs` thaws). Magic has sent it from frost that lands since its first rounds and
//! nothing answered. Here magic answers it itself with floes of its own: plates of ice at
//! the surface `engine_world::Water` reports, solid for the request's seconds. [`Ice::own`]
//! turns that off in a world whose water module makes the ice (never both).
//!
//! What the round adds to the senders:
//!
//! * frost and storm missiles land on the surface and fire goes out on it (they used to dive
//!   to the lake's bed): [`meet_water`];
//! * a frost wave lays a road as it runs out over water, a frost aura freezes the water
//!   under its caster, an area freezes its ground: [`fields_on_water`];
//! * fire that lands on a floe melts it, and storm that lands in water is carried to every
//!   body wading or swimming near (a body on ice is not in the water):
//!   [`melt_and_conduct`].
//!
//! Zelda's Cryonis (ice from any water, the oldest block breaks for the new one), Genshin's
//! frozen lakes (strike ahead of your feet to cross) and Divinity's surfaces (fire melts,
//! lightning runs through water) are where the rules come from; round-27-plan.md.

use std::collections::HashMap;

use engine_assets::{Assets, Handle};
use engine_core::math::{DVec3, Quat, Vec2, Vec3, Vec4};
use engine_core::prelude::*;
use engine_render::{
    AlphaMode, MaterialRef, Mesh, MeshRef, MeshRenderer, NoVirtualGeometry, Shape,
    StandardMaterial, Vertex,
};
use engine_world::physics::{BodyKind, Collider, ColliderShape, RigidBody};
use engine_world::{DamageEvent, DamageKind, FreezeRequest, Water};

use crate::caster::{MagicCaster, Vitality};
use crate::design::CastType;
use crate::hits::SpellHit;
use crate::looks::{LookCmd, Role};
use crate::runtime::{Field, FieldKind, HitQueue, MagicQueue, Missile, PendingHit, SpellPos, roll};
use crate::schools::{Element, Mastery, Subclass};

// ------------------------------------------------------------------------------- numbers

/// Water shallower than this does not freeze into a floe, m.
pub const MIN_DEPTH_M: f32 = 0.3;
/// A floe's thickness, m ...
pub const THICK_M: f32 = 0.45;
/// ... and how far its top stands over the water.
pub const RISE_M: f32 = 0.08;
/// The smallest and the largest floe, m (radius): a stepping stone, a place to fight.
pub const RADIUS_M: (f32, f32) = (1.1, 6.0);
/// A freeze asked for further than this above the water is not about the water, m.
pub const ABOVE_M: f64 = 0.6;
/// A floe grows out to its size in this long, s.
pub const GROW_SECS: f32 = 0.35;
/// In its last seconds a floe cracks, to say it is going.
pub const TELL_SECS: f32 = 4.0;
/// It takes this long to break up and sink, s. It carries nobody from the first moment.
pub const BREAK_SECS: f32 = 1.4;
/// A freeze whose middle is within this share of a floe's radius of that floe's middle
/// renews the floe in place of laying another on it.
pub const MERGE: f64 = 0.45;
/// ... and only a lying floe at least this share as wide as the one asked for.
pub const LIES_SHARE: f32 = 0.8;
/// While it snows a floe lasts this many times as long (round 24's sky).
pub const SNOW_LIFE: f32 = 2.0;
/// Storm that lands in water reaches bodies in the water this far off, m ...
pub const CONDUCT_M: f64 = 6.0;
/// ... with this share of its blow ...
pub const CONDUCT_SHARE: f32 = 0.4;
/// ... and one caster's storm is carried at most this often, s.
pub const CONDUCT_EVERY: f32 = 0.5;
/// A body counts as in the water when its origin is no higher than this over the surface, m
/// (wading to the waist, swimming), and no floe is under it.
pub const WADING_M: f32 = 0.2;
/// A frost aura lays no ice once its caster's origin is this far under the surface, m: they
/// are swimming, and ice over a swimmer's head helps nobody.
pub const SWIMMING_M: f64 = 0.25;
/// A wave lays a floe every this share of its width as it runs, and an aura every this many
/// meters its caster moves (and again after [`AURA_AGAIN_SECS`] where they stand).
const ROAD_STEP: f32 = 0.9;
const AURA_STEP_M: f64 = 0.9;
const AURA_AGAIN_SECS: f32 = 3.0;
/// An aura's floe, m (radius): room for two feet and a step.
const AURA_FLOE_M: f32 = 1.4;
/// A floe lasts this long at a plain cast, s (what lands asks for it in hits.rs, and the
/// fields here): time to cross what one cast froze, not to make camp on it.
pub const FLOE_SECS: f32 = 40.0;
/// The ice's own light: pale blue.
pub const ICE: [f32; 3] = [0.62, 0.84, 1.0];
/// Steam off melting ice and quenched fire.
const STEAM: [f32; 3] = [0.9, 0.93, 0.96];

/// How many floes one source holds; a new one past that breaks its oldest.
pub fn most(mastery: Mastery) -> usize {
    match mastery {
        Mastery::Novice => 12,
        Mastery::Apprentice => 20,
        Mastery::Adept => 30,
        Mastery::Expert => 45,
        _ => 60,
    }
}

// ------------------------------------------------------------------------------- pieces

/// A plate of ice on water: solid (a static cylinder), until its seconds run out.
#[derive(Component, Debug, Clone)]
pub struct Floe {
    /// Who froze it (the request's source).
    pub owner: Option<Entity>,
    /// Meters.
    pub radius: f32,
    pub age: f32,
    pub life: f32,
    /// Its place in line: among one owner's the lowest breaks first.
    pub order: u64,
    /// Seconds since it began to break up. Its body is gone from then; the plate sinks.
    pub breaking: Option<f32>,
    /// The drawn plate.
    pub plate: Entity,
    /// The middle of its top.
    pub top: DVec3,
    crack_in: f32,
    seed: u64,
    /// The plate's turn about the upright, radians.
    spin: f32,
    /// How dull its ice has been painted.
    dull: f32,
}

impl Floe {
    /// Where its plate is drawn: grown to `r` m, `sunk` m down and tilted `tilt` radians.
    fn drawn(&self, r: f32, sunk: f32, tilt: f32) -> Transform {
        let axis = Vec3::new(roll(self.seed, 3) - 0.5, 0.0, roll(self.seed, 4) - 0.5)
            .normalize_or(Vec3::X);
        let middle = self.top - DVec3::Y * f64::from(THICK_M * 0.5 + sunk);
        Transform::from_translation(middle)
            .with_rotation(Quat::from_axis_angle(axis, tilt) * Quat::from_rotation_y(self.spin))
            .with_scale(Vec3::new(r, THICK_M, r))
    }

    /// Seconds it still carries.
    pub fn left(&self) -> f32 {
        if self.breaking.is_some() {
            0.0
        } else {
            (self.life - self.age).max(0.0)
        }
    }

    /// It carries: not breaking.
    pub fn holds(&self) -> bool {
        self.breaking.is_none()
    }

    /// `p` is over it (flat), within `slack` of its rim.
    pub fn under(&self, p: DVec3, slack: f64) -> bool {
        let d = DVec3::new(p.x - self.top.x, 0.0, p.z - self.top.z).length();
        d <= f64::from(self.radius) + slack
    }
}

/// A floe's drawn plate (the floe itself is the body).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FloePlate;

/// Magic's ice on water.
#[derive(Resource, Debug)]
pub struct Ice {
    /// Magic answers `FreezeRequest` with floes of its own. Off: something else makes the
    /// ice (a water module that implements the request); the senders here go on sending.
    pub own: bool,
    next: u64,
    /// When each caster's storm was last carried through water (seconds of the fixed clock).
    conducted: Vec<(Option<Entity>, f32)>,
    clock: f32,
    /// The plates' meshes (a few shapes, made on first use).
    plates: Vec<Handle<Mesh>>,
}

impl Default for Ice {
    fn default() -> Self {
        Self {
            own: true,
            next: 0,
            conducted: Vec::new(),
            clock: 0.0,
            plates: Vec::new(),
        }
    }
}

/// A plate of ice in its own frame, one meter in radius and one thick (its top at y 0.5, its
/// foot at -0.5 under the water): a broken outline of broad lobes, a top that swells a little
/// and falls to a frosted rim, snow lying on it in patches, white cracks run through it from
/// near the middle, and shards pushed up along the edge where it broke.
pub fn plate_mesh(seed: u64) -> Mesh {
    const SIDES: usize = 19;
    const RINGS: [f32; 3] = [0.42, 0.78, 1.0];
    let clear = Vec4::new(0.50, 0.74, 0.96, 1.0);
    let frost = Vec4::new(0.96, 0.98, 1.0, 1.0);
    let deep = Vec4::new(0.26, 0.50, 0.78, 1.0);
    // The outline: lobes three corners broad with a broken edge on them, the same on every
    // ring (never past the unit circle).
    let reach = |k: usize| {
        let k = k % SIDES;
        0.76 + 0.12 * roll(seed, 300 + (k / 3) as u64) + 0.12 * roll(seed, 100 + k as u64)
    };
    let bearing = |k: usize| {
        let k = k % SIDES;
        std::f32::consts::TAU * (k as f32 + 0.5 * (roll(seed, 200 + k as u64) - 0.5)) / SIDES as f32
    };
    // The top is not level: low swells, falling to the rim (never over 0.5: feet stand there).
    let turn = roll(seed, 7) * 6.0;
    let lift = move |p: Vec2| {
        0.48 + 0.02 * (p.x * 3.1 + turn).sin() * (p.y * 2.7 - turn).cos()
            - 0.07 * p.length_squared()
    };
    let at = |k: usize, ring: f32| {
        let a = bearing(k);
        let p = Vec2::new(a.cos(), a.sin()) * reach(k) * ring;
        Vec3::new(p.x, lift(p), p.y)
    };
    let uv = |p: Vec3| Vec2::new(0.5 + p.x * 0.5, 0.5 + p.z * 0.5);
    // The top: a middle and three rings, their normals from the faces round each corner.
    let mut top: Vec<(Vec3, Vec4)> = vec![(Vec3::new(0.0, lift(Vec2::ZERO), 0.0), clear)];
    for (r, ring) in RINGS.iter().enumerate() {
        for k in 0..SIDES {
            let patch = roll(seed, 400 + (r * SIDES + k) as u64);
            let snow = match r {
                0 => 0.5 * patch * patch,
                1 => 0.2 + 0.6 * patch,
                _ => 1.0,
            };
            top.push((at(k, *ring), clear.lerp(frost, snow)));
        }
    }
    let mut idx: Vec<u32> = Vec::new();
    let sides = SIDES as u32;
    for k in 0..sides {
        let n = (k + 1) % sides;
        idx.extend([0, 1 + n, 1 + k]);
        for r in 0..2 {
            let (a, b) = (1 + r * sides, 1 + (r + 1) * sides);
            idx.extend([a + k, a + n, b + n]);
            idx.extend([a + k, b + n, b + k]);
        }
    }
    let mut normals = vec![Vec3::ZERO; top.len()];
    for t in idx.as_chunks::<3>().0 {
        let (a, b, c) = (
            top[t[0] as usize].0,
            top[t[1] as usize].0,
            top[t[2] as usize].0,
        );
        let n = (b - a).cross(c - a);
        // (Wound so the faces look up.)
        let n = if n.y < 0.0 { -n } else { n };
        for i in t {
            normals[*i as usize] += n;
        }
    }
    let mut v: Vec<Vertex> = top
        .iter()
        .zip(&normals)
        .map(|((p, c), n)| Vertex::new(*p, n.normalize_or(Vec3::Y), uv(*p)).with_color(*c))
        .collect();
    // The side: the rim down to the foot (under water).
    let side = v.len() as u32;
    for k in 0..SIDES {
        let top = at(k, 1.0);
        let out = top.with_y(0.0).normalize_or_zero();
        let foot = (top * 0.9).with_y(-0.5);
        let u = k as f32 / SIDES as f32;
        v.push(Vertex::new(top, out, Vec2::new(u, 0.0)).with_color(frost));
        v.push(Vertex::new(foot, out, Vec2::new(u, 1.0)).with_color(deep));
    }
    for k in 0..sides {
        let n = (k + 1) % sides;
        let (a, b, c, d) = (
            side + 2 * k,
            side + 2 * k + 1,
            side + 2 * n,
            side + 2 * n + 1,
        );
        idx.extend([a, c, b]);
        idx.extend([b, c, d]);
    }
    // Cracks: white lines a hair over the top, from near the middle out toward the edge,
    // wandering, thinning as they go.
    for j in 0..4u64 {
        let mut a = std::f32::consts::TAU * roll(seed, 500 + j);
        let from = Vec2::new(a.cos(), a.sin()) * 0.06;
        let mut p = from;
        let mut wide = 0.014;
        for i in 0..5u64 {
            a += 0.7 * (roll(seed, 510 + j * 8 + i) - 0.5);
            let q = p + Vec2::new(a.cos(), a.sin()) * 0.14;
            if q.length() > 0.7 {
                break;
            }
            let across = Vec2::new(-(q - p).y, (q - p).x).normalize_or_zero();
            let thin = wide * 0.62;
            let base = v.len() as u32;
            for (m, w) in [(p, wide), (q, thin)] {
                for s in [-1.0, 1.0] {
                    let e = m + across * w * s;
                    let e = Vec3::new(e.x, lift(e) + 0.012, e.y);
                    v.push(Vertex::new(e, Vec3::Y, uv(e)).with_color(frost));
                }
            }
            idx.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
            (p, wide) = (q, thin);
        }
    }
    // Shards along the rim, where the ice broke and rode up: flat-faced, a hand or two high.
    for j in 0..6u64 {
        let k = (roll(seed, 600 + j) * SIDES as f32) as usize;
        let (a, b) = (at(k, 1.0), at(k + 1, 1.0));
        let back = (at(k, 0.84) + at(k + 1, 0.84)) * 0.5;
        let peak = (a + b) * 0.485 + Vec3::Y * (0.12 + 0.2 * roll(seed, 610 + j));
        for (p, q) in [(a, b), (b, back), (back, a)] {
            let n = (q - p).cross(peak - p).normalize_or(Vec3::Y);
            let n = if n.y < 0.0 { -n } else { n };
            let base = v.len() as u32;
            v.push(Vertex::new(p, n, uv(p)).with_color(clear.lerp(frost, 0.5)));
            v.push(Vertex::new(q, n, uv(q)).with_color(clear.lerp(frost, 0.5)));
            v.push(Vertex::new(peak, n, uv(peak)).with_color(frost));
            // (Seen from both sides: a shard is a blade of ice.)
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 1]);
        }
    }
    Mesh::new(v, idx)
}

/// The ice: clear enough to see the water's dark through, bright at the edge, with a cold
/// light of its own that fades as it goes (`going`: 0 fresh .. 1 about to break).
pub fn ice_material(going: f32) -> StandardMaterial {
    let g = going.clamp(0.0, 1.0);
    StandardMaterial {
        base_color: [0.80 - 0.18 * g, 0.92 - 0.14 * g, 1.0 - 0.08 * g, 0.9],
        emissive: ICE,
        emissive_strength: 0.16 * (1.0 - g) + 0.03,
        perceptual_roughness: 0.2 + 0.3 * g,
        reflectance: 0.6,
        alpha_mode: AlphaMode::Blend,
        ..Default::default()
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// The water's surface over `p` where it is deep enough to freeze, and `p` is at it or
/// under it.
pub fn freezable(water: &Water, p: DVec3) -> Option<f64> {
    let w = water.sample(p)?;
    (w.depth >= MIN_DEPTH_M && p.y <= w.surface_height + ABOVE_M).then_some(w.surface_height)
}

// ------------------------------------------------------------------------------- making

/// Answers `FreezeRequest` with floes (`MagicSet::Carriers`): a floe where one is asked for
/// over water, a renewed floe where one lies there already, a thaw where `secs` is negative,
/// and the oldest of a source's floes broken when it holds more than [`most`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn freeze_water(
    mut ice: ResMut<Ice>,
    water: Option<Res<Water>>,
    sky: Option<Res<crate::sky::Sky>>,
    mut asks: MessageReader<FreezeRequest>,
    mut floes: Query<(Entity, &mut Floe)>,
    casters: Query<&MagicCaster>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut queue: ResMut<MagicQueue>,
    mut commands: Commands,
) {
    let (Some(water), true) = (water, ice.own) else {
        asks.clear();
        return;
    };
    let snow = sky.as_ref().is_some_and(|s| s.present && s.snow);
    // (Floes made this step, which the query does not see yet: middle, radius, owner.)
    let mut fresh: Vec<(DVec3, f32, Option<Entity>)> = Vec::new();
    for ask in asks.read() {
        if ask.secs < 0.0 {
            for (_, mut f) in &mut floes {
                if f.holds() && f.under(ask.center, f64::from(ask.radius_m) * 0.5) {
                    melt(&mut f, &mut queue);
                }
            }
            continue;
        }
        let Some(level) = freezable(&water, ask.center) else {
            continue;
        };
        let top = DVec3::new(ask.center.x, level + f64::from(RISE_M), ask.center.z);
        let radius = ask.radius_m.clamp(RADIUS_M.0, RADIUS_M.1);
        let life = ask.secs.max(1.0) * if snow { SNOW_LIFE } else { 1.0 };
        // One about as wide lies there already: it is made new. (A wider one asked for over
        // a small one is laid: a thrown floe is not swallowed by a stepping stone under it.)
        let lies =
            |at: DVec3, r: f32| r >= radius * LIES_SHARE && flat(at, top) <= f64::from(r) * MERGE;
        let mut renewed = false;
        for (_, mut f) in &mut floes {
            if f.holds() && lies(f.top, f.radius) {
                f.life = f.life.max(f.age + life);
                f.crack_in = 0.0;
                if f.dull > 0.0 {
                    f.dull = 0.0;
                    commands.entity(f.plate).try_insert(FloeDull(0.0));
                }
                renewed = true;
                break;
            }
        }
        if renewed || fresh.iter().any(|(at, r, _)| lies(*at, *r)) {
            continue;
        }
        let order = ice.next;
        ice.next += 1;
        let seed = top.x.to_bits() ^ top.z.to_bits().rotate_left(21) ^ order;
        let spin = roll(seed, 7) * std::f32::consts::TAU;
        let mesh = match meshes.as_mut() {
            Some(m) => {
                if ice.plates.is_empty() {
                    ice.plates = (0..4).map(|k| m.add(plate_mesh(0x1ce + k))).collect();
                }
                MeshRef::Handle(ice.plates[(seed % 4) as usize])
            }
            None => MeshRef::Shape(Shape::Cylinder {
                radius: 1.0,
                height: 1.0,
                segments: 11,
            }),
        };
        let middle = top - DVec3::Y * f64::from(THICK_M) * 0.5;
        let plate = commands
            .spawn((
                Name::new("Ice floe plate"),
                Transform::from_translation(middle)
                    .with_rotation(Quat::from_rotation_y(spin))
                    .with_scale(Vec3::new(radius * 0.3, THICK_M, radius * 0.3)),
                MeshRenderer {
                    mesh,
                    material: MaterialRef::Inline(ice_material(0.0)),
                    cast_shadows: false,
                    visible: true,
                },
                NoVirtualGeometry,
                FloePlate,
            ))
            .id();
        commands.spawn((
            Name::new("Ice floe"),
            Transform::from_translation(middle),
            Collider {
                shape: ColliderShape::Cylinder {
                    radius: radius * 0.94,
                    half_height: THICK_M * 0.5,
                },
                ..Default::default()
            },
            RigidBody {
                kind: BodyKind::Static,
                ..Default::default()
            },
            Floe {
                owner: ask.source,
                radius,
                age: 0.0,
                life,
                order,
                breaking: None,
                plate,
                top,
                crack_in: 0.0,
                seed,
                spin,
                dull: 0.0,
            },
        ));
        queue.looks.push(LookCmd::Burst {
            at: top,
            up: Vec3::Y,
            look: "frost".into(),
            role: Role::Impact,
            scale: (radius * 0.5).clamp(0.4, 1.6),
            color: ICE,
        });
        fresh.push((top, radius, ask.source));
        // More than its source holds: the oldest goes.
        let Some(owner) = ask.source else { continue };
        let holds = most(
            casters
                .get(owner)
                .map_or(Mastery::Adept, |c| c.mastery(Subclass::Evocation)),
        );
        let mine = floes
            .iter()
            .filter(|(_, f)| f.holds() && f.owner == Some(owner))
            .count()
            + fresh.iter().filter(|f| f.2 == Some(owner)).count();
        if mine > holds {
            let oldest = floes
                .iter()
                .filter(|(_, f)| f.holds() && f.owner == Some(owner))
                .min_by_key(|(_, f)| f.order)
                .map(|(e, _)| e);
            if let Some((_, mut f)) = oldest.and_then(|e| floes.get_mut(e).ok()) {
                shatter(&mut f, &mut queue);
            }
        }
    }
}

/// It breaks up: from now it carries nobody.
fn shatter(f: &mut Floe, queue: &mut MagicQueue) {
    if f.breaking.is_some() {
        return;
    }
    f.breaking = Some(0.0);
    queue.looks.push(LookCmd::Burst {
        at: f.top,
        up: Vec3::Y,
        look: "frost".into(),
        role: Role::Impact,
        scale: (f.radius * 0.6).clamp(0.5, 2.0),
        color: ICE,
    });
}

/// Fire has it: it breaks up in steam.
fn melt(f: &mut Floe, queue: &mut MagicQueue) {
    if f.breaking.is_some() {
        return;
    }
    f.breaking = Some(0.0);
    queue.looks.push(LookCmd::Burst {
        at: f.top + DVec3::Y * 0.2,
        up: Vec3::Y,
        look: "steam".into(),
        role: Role::Impact,
        scale: (f.radius * 0.7).clamp(0.6, 2.4),
        color: STEAM,
    });
}

// ------------------------------------------------------------------------------- tending

/// Floes grow out, tell before they go, break up and sink (`MagicSet::Hits`). A plate moves
/// only while it grows or breaks, so it is written through commands (no `Transform` access:
/// AGENTS.md, performance rules).
pub fn tend_floes(
    time: Res<Time>,
    mut floes: Query<(Entity, &mut Floe)>,
    mut queue: ResMut<MagicQueue>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    for (e, mut f) in &mut floes {
        f.age += dt;
        if let Some(t) = f.breaking {
            let t = t + dt;
            f.breaking = Some(t);
            if t - dt <= 0.0 {
                // Its body goes at once: broken ice carries nobody.
                commands.entity(e).try_remove::<(Collider, RigidBody)>();
            }
            if t >= BREAK_SECS {
                commands.entity(f.plate).try_despawn();
                commands.entity(e).try_despawn();
                continue;
            }
            let k = t / BREAK_SECS;
            let drawn = f.drawn(f.radius * (1.0 - 0.35 * k), 0.7 * k * k, 0.4 * k);
            commands.entity(f.plate).try_insert(drawn);
            continue;
        }
        if f.age >= f.life {
            shatter(&mut f, &mut queue);
            continue;
        }
        if f.age <= GROW_SECS + dt {
            let k = (f.age / GROW_SECS).clamp(0.0, 1.0);
            // (Out fast, then settling: an ease.)
            let r = f.radius * (0.3 + 0.7 * (1.0 - (1.0 - k) * (1.0 - k)));
            let drawn = f.drawn(r, 0.0, 0.0);
            commands.entity(f.plate).try_insert(drawn);
        }
        let left = f.life - f.age;
        if left < TELL_SECS {
            f.crack_in -= dt;
            if f.crack_in <= 0.0 {
                // Cracks come faster as it goes, and the ice dulls in four steps.
                let going = 1.0 - left / TELL_SECS;
                f.crack_in = 0.9 - 0.6 * going;
                let n = (f.age * 10.0) as u64;
                let off = DVec3::new(
                    f64::from((roll(f.seed, n) - 0.5) * f.radius),
                    0.05,
                    f64::from((roll(f.seed, n + 1) - 0.5) * f.radius),
                );
                queue.looks.push(LookCmd::Burst {
                    at: f.top + off,
                    up: Vec3::Y,
                    look: "frost".into(),
                    role: Role::Impact,
                    scale: 0.3,
                    color: ICE,
                });
                let step = ((going * 4.0).ceil() / 4.0).clamp(0.25, 1.0);
                if (step - f.dull).abs() > 1e-3 {
                    f.dull = step;
                    commands.entity(f.plate).try_insert(FloeDull(step));
                }
            }
        }
    }
}

/// How far a plate's ice has dulled (0 fresh .. 1 about to break): [`dull_plates`] repaints
/// it.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct FloeDull(pub f32);

/// Repaints the plates whose ice has dulled a step (`Update`).
pub fn dull_plates(mut plates: Query<(&FloeDull, &mut MeshRenderer), Changed<FloeDull>>) {
    for (d, mut drawn) in &mut plates {
        drawn.material = MaterialRef::Inline(ice_material(d.0));
    }
}

// ------------------------------------------------------------------------------- senders

/// The elements meet the water's surface (`MagicSet::Carriers`, before the missiles fly; they
/// used to dive to the lake's bed). Frost lands there, and the landing asks for the freeze
/// (hits.rs). Storm lands there, and the water carries it ([`melt_and_conduct`]). Fire goes
/// out in a puff of steam and lands nowhere, unless ice lies there: on a floe all three land
/// (whether or not the world's physics stopped them on its body first). Anything else goes
/// on down.
pub fn meet_water(
    water: Option<Res<Water>>,
    floes: Query<&Floe>,
    mut missiles: Query<(Entity, &mut Missile, &SpellPos)>,
    mut hits: ResMut<HitQueue>,
    mut queue: ResMut<MagicQueue>,
) {
    let Some(water) = water else { return };
    for (e, mut m, sp) in &mut missiles {
        if m.spent.is_some() || m.orbit.is_some() {
            continue;
        }
        let element = m.cast.spell.element();
        if !matches!(
            element,
            Some(Element::Frost | Element::Storm | Element::Fire)
        ) {
            continue;
        }
        let Some(w) = water.sample(sp.pos) else {
            continue;
        };
        if w.depth < MIN_DEPTH_M || sp.pos.y > w.surface_height {
            continue;
        }
        let at = DVec3::new(sp.pos.x, w.surface_height, sp.pos.z);
        let on_ice = floes.iter().any(|f| f.holds() && f.under(at, 0.0));
        if element == Some(Element::Fire) && !on_ice {
            queue.looks.push(LookCmd::Burst {
                at,
                up: Vec3::Y,
                look: "steam".into(),
                role: Role::Impact,
                scale: 0.6,
                color: STEAM,
            });
        } else {
            hits.0.push(PendingHit {
                cast: m.cast.clone(),
                target: None,
                point: at,
                normal: Vec3::Y,
                dir: m.vel.normalize_or(Vec3::NEG_Y),
                multi: false,
                impact: true,
                reacts: false,
                expire: false,
            });
        }
        m.spent = Some(0.0);
        queue.looks.push(LookCmd::Stop { entity: e });
    }
}

/// Frost fields over water ask for their ice (`MagicSet::Carriers`, after the fields run): a
/// wave a floe every [`ROAD_STEP`] of its width as it runs out (a road), an aura under its
/// caster as they move, an area once over its ground. A wave over water rides the surface.
pub fn fields_on_water(
    water: Option<Res<Water>>,
    mut fields: Query<(Entity, &Field, &mut SpellPos)>,
    mut laid: Local<HashMap<Entity, (DVec3, f32)>>,
    mut asks: MessageWriter<FreezeRequest>,
) {
    let Some(water) = water else { return };
    laid.retain(|e, _| fields.contains(*e));
    for (e, f, mut sp) in &mut fields {
        if f.spent.is_some()
            || f.cone.is_some()
            || f.wall.is_some()
            || f.cast.spell.element() != Some(Element::Frost)
        {
            continue;
        }
        let Some(w) = water.sample(sp.pos) else {
            continue;
        };
        if w.depth < MIN_DEPTH_M {
            continue;
        }
        let secs = FLOE_SECS * f.cast.scale.max(0.5);
        let at = DVec3::new(sp.pos.x, w.surface_height, sp.pos.z);
        let mut ask = |radius_m: f32| {
            asks.write(FreezeRequest {
                center: at,
                radius_m,
                secs,
                source: f.cast.caster,
            });
        };
        if f.wave.is_some() {
            if sp.pos.y < w.surface_height {
                sp.pos.y = w.surface_height;
            }
            let width = f.radius.clamp(1.0, 3.0);
            let due = laid
                .get(&e)
                .is_none_or(|(last, _)| flat(*last, at) >= f64::from(width * ROAD_STEP));
            if due {
                ask(width);
                laid.insert(e, (at, f.age));
            }
        } else if f.follow.is_some() {
            // Only where its caster is down at the water (not on a bridge over it) and on
            // their feet: no ice forms over a swimmer's head.
            if sp.pos.y > w.surface_height + 1.5 || sp.pos.y < w.surface_height - SWIMMING_M {
                continue;
            }
            let due = laid.get(&e).is_none_or(|(last, when)| {
                flat(*last, at) >= AURA_STEP_M || f.age - *when >= AURA_AGAIN_SECS
            });
            if due {
                ask(AURA_FLOE_M);
                laid.insert(e, (at, f.age));
            }
        } else if matches!(f.kind, FieldKind::Burst | FieldKind::Lasting)
            && !laid.contains_key(&e)
            && sp.pos.y <= w.surface_height + ABOVE_M
        {
            ask(f.radius);
            laid.insert(e, (at, f.age));
        }
    }
}

/// Fire melts the ice it lands on, and storm that lands in water runs through it
/// (`MagicSet::Carriers`, after hits are applied): every body in the water within
/// [`CONDUCT_M`] takes [`CONDUCT_SHARE`] of the blow, the caster's friends and the caster
/// too. A body on ice is not in the water.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn melt_and_conduct(
    time: Res<Time>,
    mut ice: ResMut<Ice>,
    water: Option<Res<Water>>,
    mut landed: MessageReader<SpellHit>,
    mut floes: Query<&mut Floe>,
    bodies: Query<
        (Entity, &GlobalTransform),
        Or<(
            With<Vitality>,
            With<engine_world::Faction>,
            With<MagicCaster>,
        )>,
    >,
    mut harm: MessageWriter<DamageEvent>,
    mut queue: ResMut<MagicQueue>,
) {
    let dt = time.delta_secs();
    ice.clock += dt;
    let now = ice.clock;
    ice.conducted.retain(|(_, at)| now - *at < CONDUCT_EVERY);
    for hit in landed.read() {
        match hit.spell.element() {
            Some(Element::Fire) => {
                // What bursts melts as wide as it bursts (hits.rs: a burst's own radius, a
                // missile's splash four times its own).
                let wide = if hit.spell.cast == CastType::Area {
                    1.0
                } else {
                    4.0
                };
                let reach = f64::from((hit.spell.carrier.radius * wide).max(0.4));
                for mut f in &mut floes {
                    if f.holds() && f.under(hit.point, reach) && (hit.point.y - f.top.y).abs() < 1.5
                    {
                        melt(&mut f, &mut queue);
                    }
                }
            }
            Some(Element::Storm) => {
                let Some(water) = water.as_ref() else {
                    continue;
                };
                let in_water = |p: DVec3| {
                    water.sample(p).is_some_and(|w| w.depth >= 0.2)
                        && water.submersion(p) > -WADING_M
                        && !floes.iter().any(|f| f.holds() && f.under(p, 0.0))
                };
                // (A body struck stands in the water or does not; a bolt that struck nobody
                // landed in it or did not.)
                let from = hit
                    .target
                    .and_then(|t| bodies.get(t).ok())
                    .map_or(hit.point, |(_, g)| g.translation());
                // (What struck nobody carries what it would have dealt.)
                let blow = if hit.target.is_some() {
                    hit.damage
                } else {
                    hit.spell.payload.damage
                };
                if !in_water(from)
                    || blow <= 0.0
                    || ice.conducted.iter().any(|(c, _)| *c == hit.caster)
                {
                    continue;
                }
                let mut carried = false;
                for (b, g) in &bodies {
                    let p = g.translation();
                    if Some(b) == hit.target || flat(p, from) > CONDUCT_M || !in_water(p) {
                        continue;
                    }
                    carried = true;
                    harm.write(DamageEvent {
                        target: b,
                        amount: blow * CONDUCT_SHARE,
                        kind: DamageKind::Magic,
                        point: p,
                        impulse: Vec3::ZERO,
                        source: hit.caster,
                    });
                    queue.looks.push(LookCmd::Beam {
                        from: DVec3::new(from.x, p.y + 0.3, from.z),
                        to: p + DVec3::Y * 0.3,
                        look: hit.spell.weave.key.clone(),
                        color: hit.spell.weave.color,
                        width: 0.04,
                        secs: 0.25,
                    });
                }
                if carried {
                    ice.conducted.push((hit.caster, now));
                }
            }
            _ => {}
        }
    }
}

// ------------------------------------------------------------------------------- by name

/// `magic.ice` and `magic.floes`.
pub fn register(app: &mut App) {
    use serde_json::{Value, json};
    app.register_api(
        "magic.ice",
        "Freezes water: {at: [x, y, z], radius: 1.6?, secs: 20?, source?: id}. It writes the \
         world's FreezeRequest, which magic answers with a floe at the water's surface over \
         `at` where the water is 0.3 m deep or more (secs below 0 thaws the ice there). \
         {own: bool} alone says whether magic makes the ice itself (off where a water module \
         does). For quests, films and tests.",
        r#"{"at": [10.0, 0.0, -4.0], "radius": 2.0, "secs": 30.0}"#,
        |world, args| {
            if let Some(own) = args.get("own").and_then(Value::as_bool) {
                world.resource_mut::<Ice>().own = own;
            }
            let Some(a) = args
                .get("at")
                .and_then(Value::as_array)
                .filter(|a| a.len() == 3)
            else {
                return Ok(json!({ "own": world.resource::<Ice>().own }));
            };
            let center = DVec3::new(
                a[0].as_f64().unwrap_or(0.0),
                a[1].as_f64().unwrap_or(0.0),
                a[2].as_f64().unwrap_or(0.0),
            );
            let source = match args.get("source") {
                Some(v) if !v.is_null() => Some(
                    engine_core::registry::resolve_entity(world, v).map_err(|e| e.to_string())?,
                ),
                _ => None,
            };
            let water = world
                .get_resource::<Water>()
                .and_then(|w| freezable(w, center));
            world.write_message(FreezeRequest {
                center,
                radius_m: args.get("radius").and_then(Value::as_f64).unwrap_or(1.6) as f32,
                secs: args
                    .get("secs")
                    .and_then(Value::as_f64)
                    .unwrap_or(f64::from(FLOE_SECS)) as f32,
                source,
            });
            Ok(json!({ "water": water.is_some(), "surface": water }))
        },
    )
    .register_api(
        "magic.floes",
        "The ice magic has laid on water: where each floe's top is, its radius, the seconds \
         it still carries (0: breaking up) and whose it is.",
        "{}",
        |world, _| {
            let mut q = world.query::<(Entity, &Floe)>();
            let floes: Vec<Value> = q
                .iter(world)
                .map(|(e, f)| {
                    json!({
                        "id": e.to_bits(), "top": [f.top.x, f.top.y, f.top.z],
                        "radius": f.radius, "left_s": f.left(),
                        "owner": f.owner.map(|o| o.to_bits()),
                    })
                })
                .collect();
            Ok(json!({ "floes": floes, "own": world.resource::<Ice>().own }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_is_a_closed_rim_of_frost_round_clear_ice() {
        let m = plate_mesh(7);
        let b = m.aabb();
        // (Its top is never over 0.5 but for the shards on its rim.)
        assert!(b.max.y <= 0.85 && b.min.y >= -0.5 - 1e-4);
        assert!(b.max.x <= 1.0 + 1e-4 && b.min.x >= -1.0 - 1e-4);
        // No two plates alike, and every one the same plate each time.
        assert_ne!(plate_mesh(7).aabb().max.x, plate_mesh(8).aabb().max.x);
        assert_eq!(plate_mesh(7).aabb().max.x, plate_mesh(7).aabb().max.x);
    }

    #[test]
    fn more_skill_holds_more_ice() {
        assert!(most(Mastery::Novice) < most(Mastery::Adept));
        assert!(most(Mastery::Adept) < most(Mastery::Master));
        assert_eq!(most(Mastery::God), most(Mastery::Master));
    }

    #[test]
    fn a_floe_knows_what_is_over_it() {
        let f = Floe {
            owner: None,
            radius: 2.0,
            age: 0.0,
            life: 20.0,
            order: 0,
            breaking: None,
            plate: Entity::PLACEHOLDER,
            top: DVec3::new(10.0, 3.0, 0.0),
            crack_in: 0.0,
            seed: 1,
            spin: 0.0,
            dull: 0.0,
        };
        assert!(f.under(DVec3::new(11.5, 9.0, 0.0), 0.0));
        assert!(!f.under(DVec3::new(12.5, 3.0, 0.0), 0.0));
        assert!(f.under(DVec3::new(12.3, 3.0, 0.0), 0.4));
        assert_eq!(f.left(), 20.0);
        let gone = Floe {
            breaking: Some(0.1),
            ..f
        };
        assert!(!gone.holds() && gone.left() == 0.0);
    }
}
