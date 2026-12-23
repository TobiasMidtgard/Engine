//! Tells on the ground (round-30-plan.md): where a great spell will land, drawn while its
//! caster still gathers it.
//!
//! The light that grows at a caster's hand says *when* a spell leaves. For a bolt that is
//! the whole tell. For what is put on the ground (a meteor, a rain of fire, a prison of
//! bone, a wall of fire) it is half of one: whoever stands under it also has to know
//! *where*. A caster that carries [`ShowsTells`] draws that while it gathers:
//!
//! * the **edge**: a ring the size of what will land (for a wall, a bar as long as the
//!   wall), in the spell's colour, from the first moment of the gathering;
//! * the **count**: a second ring that grows from the middle and meets the edge at the
//!   moment the spell leaves (a wall's bar fills from its middle to its ends), brighter and
//!   beating faster as it nears;
//! * the **ground**: a wash of the colour over the place, heaviest just inside the edge and
//!   nearly clear in the middle (the figure standing in it stays readable);
//! * the **curtain**: a low sheet of light standing on the edge, fading upward, thin when the
//!   gathering starts and nearly solid when the spell leaves. Marks that lie flat are lost in
//!   grass and seen edge-on from a low camera; the curtain is what shows across a meadow.
//!
//! The marks stand where the spell would land if it left now ([`place`]): on an aimed body
//! they follow it, on an aimed point they stay. When the cast leaves they flash and are gone
//! (what lands has its own look, and a meteor its own ring for the fall,
//! [`crate::cataclysm`]); when it breaks in the caster's hands they thin out at once, so a
//! broken cast is seen on the ground as well as at the hand.
//!
//! What other games do, and what is taken from each, is in the plan: the ring is the size
//! of the harm and nothing glows where it is safe (Final Fantasy XIV's markers), the count
//! fills toward the edge (WildStar's telegraphs), and the colour is the element's.

use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::sync::Arc;

use engine_assets::{Assets, Handle};
use engine_core::math::{DVec3, Quat, Vec3, Vec4};
use engine_core::prelude::*;
use engine_render::{MaterialRef, Mesh, MeshRef, MeshRenderer, Shape, StandardMaterial, Vertex};

use engine_world::physics::PhysicsQueries;

use crate::caster::{Aim, Casting};
use crate::cataclysm::{MARK_COLOR, blast_radius};
use crate::compile::Spell;
use crate::design::CastType;
use crate::runtime::MagicQueue;
use crate::wards::{Paint, ward_material};

/// The marks lie this far over the ground, m (over short grass, under a knee).
pub const LIFT: f64 = 0.09;
/// No mark is smaller than this, m.
pub const MIN_M: f32 = 1.2;
/// The edge ring's tube, m ...
pub const EDGE_TUBE: f32 = 0.06;
/// ... and the count's.
pub const COUNT_TUBE: f32 = 0.04;
/// A wall's bar is this wide, m.
pub const BAR_WIDE: f32 = 0.16;
/// The marks swell in over this long, s.
pub const SWELL_SECS: f32 = 0.18;
/// A mark whose cast left flashes out over this long, s ...
pub const FLASH_SECS: f32 = 0.3;
/// ... and one whose cast broke thins out over this.
pub const BROKEN_SECS: f32 = 0.22;
/// A cast last seen this far gathered has left (not broken) when it is gone.
pub const LEFT_AT: f32 = 0.9;
/// The edge's glow, nits (ward lattices use 11 000, a meteor's own ring 6 000 to 28 000).
pub const EDGE_GLOW: f32 = 9_000.0;
/// The count's glow when it starts and when it meets the edge, nits.
pub const COUNT_GLOW: [f32; 2] = [8_000.0, 26_000.0];
/// The wash over the ground: its glow, nits, and how much of it shows at the start and at
/// the end of the gathering.
pub const GROUND_GLOW: f32 = 6_000.0;
pub const GROUND_COVER: [f32; 2] = [0.16, 0.42];
/// The wash across the place, middle to edge: how far out (share of the radius) and how
/// much of the cover shows there.
pub const WASH: [(f32, f32); 4] = [(0.0, 0.1), (0.5, 0.16), (0.82, 0.5), (1.0, 1.0)];
/// The curtain stands this high, m ...
pub const CURTAIN_HIGH: f32 = 0.7;
/// ... its glow, nits, and how much of it shows at the start and at the end of the gathering.
pub const CURTAIN_GLOW: f32 = 8_000.0;
pub const CURTAIN_COVER: [f32; 2] = [0.22, 0.62];
/// The curtain bottom to top: how high (share of its height; it starts under the ground, for
/// ground that is not level) and how much of the cover shows there.
pub const CURTAIN: [(f32, f32); 4] = [(-0.35, 1.0), (0.1, 0.85), (0.42, 0.3), (1.0, 0.0)];
/// The marks beat this often when the gathering starts and when it ends, a second.
pub const BEAT_HZ: [f32; 2] = [1.5, 7.0];

/// A caster with this shows on the ground where its great spells will land ([`footprint`])
/// while it gathers them.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShowsTells;

/// What a spell covers where it lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Footprint {
    /// A round place of this radius, m.
    Round { radius: f32 },
    /// A line across the caster's aim, this long to each side, m.
    Line { half: f32 },
}

/// The ground a spell will cover, if it is one that is put on the ground and harms or holds
/// whoever stands there: what falls from the sky (as wide as it scatters; one meteor as
/// wide as its blast), an area, a wall. Wards, light and mending have none: nobody has to
/// leave them.
pub fn footprint(spell: &Spell) -> Option<Footprint> {
    let p = &spell.payload;
    let c = &spell.carrier;
    let harms = p.damage > 0.0 || p.prison_secs > 0.0 || p.force.is_some();
    if p.ward > 0.0 || !harms {
        return None;
    }
    match spell.cast {
        CastType::Rain => {
            let radius = if p.meteor_m > 0.0 {
                // (The first rock lands on the aim, the rest of a swarm within the reach.)
                let swarm = if c.count > 1 { c.radius } else { 0.0 };
                blast_radius(p.meteor_m.max(0.3)) + swarm
            } else {
                c.radius
            };
            Some(Footprint::Round {
                radius: radius.max(MIN_M),
            })
        }
        CastType::Area => Some(Footprint::Round {
            radius: c.radius.max(MIN_M),
        }),
        CastType::Wall => Some(Footprint::Line {
            half: c.radius.max(MIN_M),
        }),
        _ => None,
    }
}

/// The colour a spell's marks are drawn in: a meteor's own ring colour (the fall carries
/// the same ring on), else the spell's, as bright as it goes.
pub fn color(spell: &Spell) -> [f32; 3] {
    if spell.payload.meteor_m > 0.0 {
        return MARK_COLOR;
    }
    let c = spell.weave.color;
    let top = c[0].max(c[1]).max(c[2]);
    if top < 0.05 {
        return MARK_COLOR;
    }
    [c[0] / top, c[1] / top, c[2] / top]
}

/// Where a cast would land if it left now, for a caster at `me`: the point (a body's feet,
/// or the aimed point) and the level direction from the caster to it. `None` for a cast
/// aimed only by a direction.
pub fn place(
    casting: &Casting,
    me: DVec3,
    feet_of: impl Fn(Entity) -> Option<DVec3>,
) -> Option<(DVec3, Vec3)> {
    let at = match casting.aim {
        Aim::Point(p) => p,
        // (`seen_at` is a body's middle, a metre over its feet.)
        Aim::Entity(t) => feet_of(t).or(casting.seen_at.map(|p| p - DVec3::Y))?,
        Aim::Direction(_) => return None,
    };
    let to = (at - me).as_vec3();
    let level = Vec3::new(to.x, 0.0, to.z).normalize_or(Vec3::NEG_Z);
    Some((at, level))
}

/// How often the marks beat when `done` (0 to 1) of the gathering is over, a second.
pub fn beat_hz(done: f32) -> f32 {
    let k = done.clamp(0.0, 1.0);
    BEAT_HZ[0] + (BEAT_HZ[1] - BEAT_HZ[0]) * k * k
}

/// How far out the count stands, as a share of the edge: at the middle when the gathering
/// starts, on the edge when the spell leaves, and at an even pace between (the eye reads
/// the closing gap as time left).
pub fn count_at(done: f32) -> f32 {
    done.clamp(0.0, 1.0).max(0.03)
}

/// Which mark a piece is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TellRole {
    Edge,
    Count,
    Ground,
    Curtain,
}

/// One mark of a tell.
#[derive(Component, Debug, Clone)]
pub struct TellPart {
    pub caster: Entity,
    /// The cast it marks (a caster's next cast is another spell).
    spell: Arc<Spell>,
    pub role: TellRole,
    pub footprint: Footprint,
    pub color: [f32; 3],
    pub age: f32,
    /// How much of the gathering was over when the cast was last seen, 0 to 1.
    pub done: f32,
    /// The beat's phase, turns.
    beat: f32,
    /// Seconds since its cast was gone.
    pub fading: Option<f32>,
}

/// A piece's glow (nits), how much of it shows (0 to 1) and its size against its mesh, while
/// its cast gathers.
pub fn live_look(role: TellRole, age: f32, done: f32, beat: f32) -> (f32, f32, f32) {
    let swell = (age / SWELL_SECS).clamp(0.0, 1.0);
    let pulse = 0.5 + 0.5 * (beat * TAU).sin();
    let k = done.clamp(0.0, 1.0);
    match role {
        TellRole::Edge => (EDGE_GLOW * (0.7 + 0.3 * pulse), swell, 1.0),
        TellRole::Count => (
            (COUNT_GLOW[0] + (COUNT_GLOW[1] - COUNT_GLOW[0]) * k) * (0.75 + 0.25 * pulse),
            swell,
            count_at(k),
        ),
        TellRole::Ground => (
            GROUND_GLOW * (0.8 + 0.2 * pulse),
            swell * (GROUND_COVER[0] + (GROUND_COVER[1] - GROUND_COVER[0]) * k),
            1.0,
        ),
        TellRole::Curtain => (
            CURTAIN_GLOW * (0.75 + 0.25 * pulse),
            swell * (CURTAIN_COVER[0] + (CURTAIN_COVER[1] - CURTAIN_COVER[0]) * k),
            1.0,
        ),
    }
}

/// The same once the cast is gone, `f` seconds ago: `None` when the piece is done. A cast
/// that left ([`LEFT_AT`]) flashes outward; one that broke thins where it lies.
pub fn gone_look(role: TellRole, done: f32, f: f32) -> Option<(f32, f32, f32)> {
    if done >= LEFT_AT {
        if f > FLASH_SECS {
            return None;
        }
        let k = 1.0 - f / FLASH_SECS;
        Some(match role {
            TellRole::Edge | TellRole::Count => (30_000.0 * k, k, 1.0 + 0.12 * (1.0 - k)),
            TellRole::Ground => (GROUND_GLOW * 2.0 * k, GROUND_COVER[1] * k, 1.0),
            TellRole::Curtain => (24_000.0 * k, CURTAIN_COVER[1] * k, 1.0 + 0.12 * (1.0 - k)),
        })
    } else {
        if f > BROKEN_SECS {
            return None;
        }
        let k = 1.0 - f / BROKEN_SECS;
        let (glow, cover, size) = live_look(role, SWELL_SECS, done, 0.25);
        Some((glow * k, cover * k, size))
    }
}

/// A vertex of a mark: what its glow shows of itself there.
fn vert(p: Vec3, normal: Vec3, show: f32) -> Vertex {
    Vertex::new(p, normal, Default::default()).with_color(Vec4::new(1.0, 1.0, 1.0, show))
}

/// The wash's mesh: a disc of radius 1 on the ground, showing as [`WASH`] says.
pub fn wash_mesh(segments: u32) -> Mesh {
    let mut m = Mesh::new(Vec::new(), Vec::new());
    m.vertices.push(vert(Vec3::ZERO, Vec3::Y, WASH[0].1));
    for &(r, show) in &WASH[1..] {
        for k in 0..segments {
            let a = k as f32 / segments as f32 * TAU;
            m.vertices.push(vert(
                Vec3::new(a.cos() * r, 0.0, a.sin() * r),
                Vec3::Y,
                show,
            ));
        }
    }
    for k in 0..segments {
        let k2 = (k + 1) % segments;
        m.indices.extend([0, 1 + k2, 1 + k]);
        for ring in 0..WASH.len() as u32 - 2 {
            let (i, o) = (1 + ring * segments, 1 + (ring + 1) * segments);
            m.indices
                .extend([i + k, i + k2, o + k2, i + k, o + k2, o + k]);
        }
    }
    m
}

/// A curtain's mesh, 1 high, showing as [`CURTAIN`] says: standing on a circle of radius 1
/// (`round`), or 1 long along X.
pub fn curtain_mesh(round: bool, segments: u32) -> Mesh {
    let mut m = Mesh::new(Vec::new(), Vec::new());
    let rows = CURTAIN.len() as u32;
    for k in 0..=segments {
        let f = k as f32 / segments as f32;
        let (foot, out) = if round {
            let a = f * TAU;
            (
                Vec3::new(a.cos(), 0.0, a.sin()),
                Vec3::new(a.cos(), 0.0, a.sin()),
            )
        } else {
            (Vec3::new(f - 0.5, 0.0, 0.0), Vec3::Z)
        };
        for &(y, show) in &CURTAIN {
            m.vertices.push(vert(foot + Vec3::Y * y, out, show));
        }
    }
    for k in 0..segments {
        for row in 0..rows - 1 {
            let (a, b) = (k * rows + row, (k + 1) * rows + row);
            m.indices.extend([a, b, b + 1, a, b + 1, a + 1]);
        }
    }
    m
}

/// The marks' own meshes, made once.
#[derive(Default)]
pub struct TellMeshes {
    made: Option<[Handle<Mesh>; 3]>,
}

impl TellMeshes {
    /// The wash, the round curtain and the straight one.
    fn ready(&mut self, meshes: &mut Assets<Mesh>) -> [Handle<Mesh>; 3] {
        *self.made.get_or_insert_with(|| {
            [
                meshes.add(wash_mesh(64)),
                meshes.add(curtain_mesh(true, 96)),
                meshes.add(curtain_mesh(false, 8)),
            ]
        })
    }
}

/// A piece's mesh. The edge and the count are as large as the place; the wash and the
/// curtain are of size 1 and scaled to it ([`scale`]). `made`: the marks' own meshes, where
/// there is a renderer to draw them.
fn piece(
    role: TellRole,
    footprint: Footprint,
    color: [f32; 3],
    made: Option<[Handle<Mesh>; 3]>,
) -> MeshRenderer {
    let mesh = match (footprint, role, made) {
        (Footprint::Round { .. }, TellRole::Ground, Some(m)) => MeshRef::Handle(m[0]),
        (Footprint::Round { .. }, TellRole::Curtain, Some(m)) => MeshRef::Handle(m[1]),
        (Footprint::Line { .. }, TellRole::Curtain, Some(m)) => MeshRef::Handle(m[2]),
        (Footprint::Round { .. }, TellRole::Ground | TellRole::Curtain, None) => {
            MeshRef::Shape(Shape::Cylinder {
                radius: 1.0,
                height: 0.02,
                segments: 48,
            })
        }
        (Footprint::Round { radius }, _, _) => MeshRef::Shape(Shape::Torus {
            radius,
            tube: if role == TellRole::Edge {
                EDGE_TUBE
            } else {
                COUNT_TUBE
            },
            segments: if radius > 4.0 { 96 } else { 64 },
        }),
        // (A bar lies along its own X.)
        (Footprint::Line { half }, TellRole::Edge, _) => MeshRef::Shape(Shape::Cuboid {
            size: [half * 2.0, 0.03, BAR_WIDE],
        }),
        (Footprint::Line { half }, TellRole::Count, _) => MeshRef::Shape(Shape::Cuboid {
            size: [half * 2.0, 0.05, BAR_WIDE * 0.45],
        }),
        (Footprint::Line { .. }, _, _) => MeshRef::Shape(Shape::Cuboid {
            size: [1.0, 0.02, 0.02],
        }),
    };
    MeshRenderer {
        mesh,
        material: MaterialRef::Inline(ward_material(color, 0.0)),
        cast_shadows: false,
        // (Shown once it is painted: a ward mesh is black under its glow.)
        visible: false,
    }
}

/// Which pieces a footprint is drawn with.
fn roles(footprint: Footprint) -> &'static [TellRole] {
    match footprint {
        Footprint::Round { .. } => &[
            TellRole::Edge,
            TellRole::Count,
            TellRole::Ground,
            TellRole::Curtain,
        ],
        Footprint::Line { .. } => &[TellRole::Edge, TellRole::Count, TellRole::Curtain],
    }
}

/// A piece's scale when it shows `size` of itself (the count grows, a flash swells): the
/// edge and the count are meshes of the place's own size, the wash and the curtain of size 1.
fn scale(role: TellRole, footprint: Footprint, size: f32) -> Vec3 {
    match (footprint, role) {
        (Footprint::Round { radius }, TellRole::Ground) => {
            Vec3::new(size * radius, 1.0, size * radius)
        }
        (Footprint::Round { radius }, TellRole::Curtain) => {
            Vec3::new(size * radius, CURTAIN_HIGH, size * radius)
        }
        (Footprint::Round { .. }, _) => Vec3::new(size, 1.0, size),
        (Footprint::Line { half }, TellRole::Curtain) => {
            Vec3::new(size * half * 2.0, CURTAIN_HIGH, 1.0)
        }
        (Footprint::Line { .. }, _) => Vec3::new(size, 1.0, 1.0),
    }
}

/// Where a piece lies and how it is turned and sized, for a tell at `at` whose caster looks
/// along `level`.
fn seat(role: TellRole, footprint: Footprint, at: DVec3, level: Vec3, size: f32) -> Transform {
    let lift = match role {
        TellRole::Ground => LIFT - 0.03,
        TellRole::Edge | TellRole::Curtain => LIFT,
        TellRole::Count => LIFT + 0.02,
    };
    let mut t = Transform::from_translation(at + DVec3::Y * lift);
    if let Footprint::Line { .. } = footprint {
        // A wall stands across the aim (runtime.rs: along = (-z, 0, x) of the aim).
        let along = Vec3::new(-level.z, 0.0, level.x);
        t.rotation = Quat::from_rotation_arc(Vec3::X, along);
    }
    t.scale = scale(role, footprint, size);
    t
}

/// Draw the tells (`FixedUpdate`, after the casts have moved on): new marks for a cast that
/// has a [`footprint`], each mark kept on its cast's place and count, and the marks of
/// casts that are gone flashed or thinned out.
#[allow(clippy::type_complexity)]
pub fn tend_tells(
    time: Res<Time>,
    casters: Query<(Entity, &Casting, &GlobalTransform), With<ShowsTells>>,
    bodies: Query<&GlobalTransform>,
    (queue, queries): (Res<MagicQueue>, Option<Res<PhysicsQueries>>),
    mut parts: Query<(
        Entity,
        &mut TellPart,
        &mut Transform,
        Option<&mut MeshRenderer>,
    )>,
    (mut materials, mut painted, mut meshes, mut made): (
        Option<ResMut<Assets<StandardMaterial>>>,
        Local<HashMap<Entity, Handle<StandardMaterial>>>,
        Option<ResMut<Assets<Mesh>>>,
        Local<TellMeshes>,
    ),
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let made = meshes.as_deref_mut().map(|m| made.ready(m));
    if let Some(mats) = materials.as_deref_mut() {
        painted.retain(|&e, h| {
            let live = parts.contains(e);
            if !live {
                mats.remove(*h);
            }
            live
        });
    }
    let mut paint = Paint::new(materials.as_deref_mut(), &mut painted);
    // (A body with a character controller has its origin at its middle.)
    let feet_of = |e: Entity| {
        bodies
            .get(e)
            .map(|g| g.translation() - DVec3::Y * queue.feet_down(e))
            .ok()
    };
    // The marks lie on the ground under the place, whoever stands there.
    let on_ground = |caster: Entity, casting: &Casting, at: DVec3| {
        let Some(q) = queries.as_deref() else {
            return at;
        };
        let aimed = match casting.aim {
            Aim::Entity(t) => Some(t),
            _ => None,
        };
        let floor = queue.floor_filter(Some(caster), aimed);
        q.raycast(at + DVec3::Y * 2.5, Vec3::NEG_Y, 30.0, &floor)
            .map_or(at, |h| h.point)
    };
    // Casters whose present cast has its marks already.
    let mut told: HashSet<Entity> = HashSet::new();
    for (e, mut part, mut tf, r) in &mut parts {
        part.age += dt;
        let live = if part.fading.is_some() {
            None
        } else {
            casters
                .get(part.caster)
                .ok()
                .filter(|(_, casting, _)| {
                    Arc::ptr_eq(&casting.spell, &part.spell) && casting.echo_in.is_none()
                })
                .and_then(|(_, casting, g)| {
                    let done = casting.t / casting.release_at.max(1e-3);
                    place(casting, g.translation(), feet_of)
                        .map(|(at, level)| (done, on_ground(part.caster, casting, at), level))
                })
        };
        let (glow, cover, _) = match live {
            Some((done, at, level)) => {
                told.insert(part.caster);
                part.done = done.clamp(0.0, 1.0);
                part.beat = (part.beat + beat_hz(part.done) * dt).fract();
                let look = live_look(part.role, part.age, part.done, part.beat);
                *tf = seat(part.role, part.footprint, at, level, look.2);
                look
            }
            None => {
                let f = part.fading.map_or(0.0, |f| f + dt);
                part.fading = Some(f);
                let Some(look) = gone_look(part.role, part.done, f) else {
                    commands.entity(e).try_despawn();
                    continue;
                };
                tf.scale = scale(part.role, part.footprint, look.2);
                look
            }
        };
        if let Some(mut r) = r {
            paint.glow_clear(e, &mut r, part.color, glow, cover);
            if !r.visible {
                r.visible = true;
            }
        }
    }
    for (e, casting, g) in &casters {
        if told.contains(&e) || casting.echo_in.is_some() || casting.t >= casting.release_at {
            continue;
        }
        let Some(footprint) = footprint(&casting.spell) else {
            continue;
        };
        let Some((at, level)) = place(casting, g.translation(), feet_of) else {
            continue;
        };
        let at = on_ground(e, casting, at);
        let color = color(&casting.spell);
        let done = (casting.t / casting.release_at.max(1e-3)).clamp(0.0, 1.0);
        for &role in roles(footprint) {
            let (_, _, size) = live_look(role, 0.0, done, 0.0);
            commands.spawn((
                Name::new("Spell tell"),
                seat(role, footprint, at, level, size),
                piece(role, footprint, color, made),
                TellPart {
                    caster: e,
                    spell: casting.spell.clone(),
                    role,
                    footprint,
                    color,
                    age: 0.0,
                    done,
                    beat: 0.0,
                    fading: None,
                },
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caster::MagicCaster;
    use crate::design::{Modifier, SpellDesign};
    use crate::schools::Mastery;

    fn spell(fx: &[&str], cast: CastType) -> Arc<Spell> {
        MagicCaster::new(60.0, Mastery::Master)
            .compile(&SpellDesign::new(fx, cast), 0.0)
            .expect("a master weaves it")
    }

    #[test]
    fn what_is_put_on_the_ground_to_harm_has_a_footprint_and_nothing_else_has() {
        let meteor = spell(&["stone", "fire"], CastType::Rain);
        let Some(Footprint::Round { radius }) = footprint(&meteor) else {
            panic!("a meteor marks a round place");
        };
        assert!(radius >= blast_radius(meteor.payload.meteor_m));
        assert_eq!(color(&meteor), MARK_COLOR);
        let rain = spell(&["fire"], CastType::Rain);
        assert_eq!(
            footprint(&rain),
            Some(Footprint::Round {
                radius: rain.carrier.radius.max(MIN_M)
            })
        );
        let wall = spell(&["fire"], CastType::Wall);
        assert!(matches!(footprint(&wall), Some(Footprint::Line { half }) if half >= MIN_M));
        let prison = spell(&["bone"], CastType::Area);
        assert!(prison.payload.prison_secs > 0.0);
        assert!(matches!(footprint(&prison), Some(Footprint::Round { .. })));
        // Nobody has to leave a ward or a mending, and a bolt is told at the hand.
        for (fx, cast) in [
            (&["ward"][..], CastType::Area),
            (&["ward"][..], CastType::Wall),
            (&["heal"][..], CastType::Area),
            (&["fire"][..], CastType::Bolt),
            (&["wind"][..], CastType::Cone),
            (&["blink"][..], CastType::OnSelf),
        ] {
            let s = MagicCaster::new(60.0, Mastery::Master)
                .compile(&SpellDesign::new(fx, cast), 0.0)
                .unwrap_or_else(|e| panic!("{fx:?} {cast:?}: {e:?}"));
            assert_eq!(footprint(&s), None, "{fx:?} {cast:?}");
        }
        // A bigger spell marks a bigger place.
        let big = MagicCaster::new(60.0, Mastery::Master)
            .compile(
                &SpellDesign::new(&["fire"], CastType::Rain).with(Modifier::Size { factor: 1.6 }),
                0.0,
            )
            .unwrap();
        let (Some(Footprint::Round { radius: a }), Some(Footprint::Round { radius: b })) =
            (footprint(&rain), footprint(&big))
        else {
            panic!("both are round");
        };
        assert!(b > a);
    }

    #[test]
    fn a_tells_colour_is_the_spells_at_its_brightest() {
        for (fx, cast) in [
            (&["fire"][..], CastType::Rain),
            (&["bone"][..], CastType::Area),
        ] {
            let c = color(&spell(fx, cast));
            let top = c[0].max(c[1]).max(c[2]);
            assert!((top - 1.0).abs() < 1e-4, "{fx:?}: {c:?}");
            assert!(c.iter().all(|x| (0.0..=1.0).contains(x)));
        }
    }

    #[test]
    fn the_count_reaches_the_edge_as_the_spell_leaves_and_beats_faster_on_the_way() {
        assert!(count_at(0.0) < 0.05);
        assert!((count_at(1.0) - 1.0).abs() < 1e-6);
        let mut last = (0.0, 0.0, 0.0);
        for i in 0..=20 {
            let k = i as f32 / 20.0;
            let now = (
                count_at(k),
                beat_hz(k),
                live_look(TellRole::Count, 1.0, k, 0.25).0,
            );
            assert!(now.0 >= last.0 && now.1 >= last.1 && now.2 >= last.2, "{k}");
            last = now;
        }
        assert!((beat_hz(0.0) - BEAT_HZ[0]).abs() < 1e-6);
        assert!((beat_hz(1.0) - BEAT_HZ[1]).abs() < 1e-6);
        // The edge is the size of the harm from the first moment, and the wash stays faint.
        for k in [0.0, 0.5, 1.0] {
            assert_eq!(live_look(TellRole::Edge, 1.0, k, 0.0).2, 1.0);
            assert!(live_look(TellRole::Ground, 1.0, k, 0.25).1 <= GROUND_COVER[1] + 1e-6);
        }
        // Nothing shows at the very start: the marks swell in.
        assert_eq!(live_look(TellRole::Edge, 0.0, 0.0, 0.0).1, 0.0);
    }

    #[test]
    fn a_cast_that_left_flashes_and_one_that_broke_thins_where_it_lies() {
        // Left: brighter than it ever was while gathering, a little wider, soon gone.
        let (glow, cover, size) = gone_look(TellRole::Edge, 1.0, 0.0).unwrap();
        assert!(glow > EDGE_GLOW && cover > 0.99 && (size - 1.0).abs() < 1e-6);
        let (_, _, wider) = gone_look(TellRole::Edge, 1.0, FLASH_SECS * 0.5).unwrap();
        assert!(wider > 1.0);
        assert_eq!(gone_look(TellRole::Edge, 1.0, FLASH_SECS + 0.01), None);
        // Broken at a third: never brighter than it was, no wider, gone sooner.
        let was = live_look(TellRole::Count, SWELL_SECS, 0.33, 0.25);
        let (glow, cover, size) = gone_look(TellRole::Count, 0.33, 0.0).unwrap();
        assert!(glow <= was.0 + 1e-3 && cover <= was.1 + 1e-6);
        assert!((size - was.2).abs() < 1e-6);
        let later = gone_look(TellRole::Count, 0.33, BROKEN_SECS * 0.5).unwrap();
        assert!(later.0 < glow && later.1 < cover);
        assert_eq!(gone_look(TellRole::Count, 0.33, BROKEN_SECS + 0.01), None);
    }

    #[test]
    fn a_tell_stands_under_an_aimed_body_and_a_wall_lies_across_the_aim() {
        let me = DVec3::new(0.0, 0.0, 0.0);
        let body = Entity::from_raw_u32(7).expect("an id");
        let spell = spell(&["fire"], CastType::Wall);
        let casting = |aim| Casting {
            spell: spell.clone(),
            aim,
            t: 0.5,
            release_at: 1.4,
            echo_in: None,
            off_hand: false,
            seen_at: Some(DVec3::new(3.0, 1.0, -4.0)),
            charge_scale: 1.0,
            late: 0.0,
            gutter: 1.0,
            gathered: false,
        };
        let feet = DVec3::new(6.0, 0.2, -8.0);
        // A body that is there: its feet. One that is gone: where it was last seen.
        let (at, level) = place(&casting(Aim::Entity(body)), me, |_| Some(feet)).unwrap();
        assert_eq!(at, feet);
        assert!((level - Vec3::new(0.6, 0.0, -0.8)).length() < 1e-5);
        let (at, _) = place(&casting(Aim::Entity(body)), me, |_| None).unwrap();
        assert_eq!(at, DVec3::new(3.0, 0.0, -4.0));
        let point = DVec3::new(0.0, 0.0, -5.0);
        assert_eq!(
            place(&casting(Aim::Point(point)), me, |_| None).unwrap().0,
            point
        );
        assert_eq!(place(&casting(Aim::Direction(Vec3::X)), me, |_| None), None);
        // The bar of a wall thrown down the -Z way lies along X, lifted off the ground.
        let t = seat(
            TellRole::Edge,
            Footprint::Line { half: 3.0 },
            point,
            Vec3::NEG_Z,
            1.0,
        );
        let along = t.rotation * Vec3::X;
        assert!(along.x.abs() > 0.999 && along.z.abs() < 1e-3);
        assert!((t.translation.y - LIFT).abs() < 1e-9);
        // A round count scales on the ground only.
        let t = seat(
            TellRole::Count,
            Footprint::Round { radius: 4.0 },
            point,
            Vec3::NEG_Z,
            0.5,
        );
        assert_eq!(t.scale, Vec3::new(0.5, 1.0, 0.5));
        // The wash and the curtain are of size 1, scaled to the place; the curtain stands.
        let round = Footprint::Round { radius: 4.0 };
        assert_eq!(
            scale(TellRole::Ground, round, 1.0),
            Vec3::new(4.0, 1.0, 4.0)
        );
        assert_eq!(
            scale(TellRole::Curtain, round, 1.0),
            Vec3::new(4.0, CURTAIN_HIGH, 4.0)
        );
        assert_eq!(
            scale(TellRole::Curtain, Footprint::Line { half: 3.0 }, 1.0),
            Vec3::new(6.0, CURTAIN_HIGH, 1.0)
        );
    }

    #[test]
    fn the_wash_is_heaviest_at_the_edge_and_the_curtain_fades_upward() {
        let wash = wash_mesh(32);
        assert_eq!(wash.vertices.len(), 1 + 3 * 32);
        assert_eq!(wash.indices.len(), (32 + 2 * 32 * 2) * 3);
        assert!(
            wash.indices
                .iter()
                .all(|&i| (i as usize) < wash.vertices.len())
        );
        assert!(WASH.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
        assert_eq!(WASH[3], (1.0, 1.0));
        for round in [true, false] {
            let c = curtain_mesh(round, 16);
            assert_eq!(c.vertices.len(), 17 * 4);
            assert_eq!(c.indices.len(), 16 * 3 * 6);
            assert!(c.indices.iter().all(|&i| (i as usize) < c.vertices.len()));
        }
        // Its foot is under the ground and shows whole; its top shows nothing.
        assert!(CURTAIN[0].0 < 0.0 && CURTAIN[0].1 == 1.0);
        assert_eq!(CURTAIN[3], (1.0, 0.0));
        assert!(
            CURTAIN
                .windows(2)
                .all(|w| w[0].0 < w[1].0 && w[0].1 > w[1].1)
        );
        // It grows more solid as the spell nears.
        let (early, late) = (
            live_look(TellRole::Curtain, 1.0, 0.1, 0.25).1,
            live_look(TellRole::Curtain, 1.0, 0.95, 0.25).1,
        );
        assert!(early < late && late <= CURTAIN_COVER[1] + 1e-6);
    }
}
