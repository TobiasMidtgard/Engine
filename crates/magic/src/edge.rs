//! Enchanted edges (round 25): an element drawn along a real weapon, and blows that carry it.
//!
//! [`crate::blades::Imbued`] is a spell that rides a weapon: magic's own rule, cast by a mage.
//! An [`Edge`] is only what is seen. Another module's rules (a game's enchanted sword, a
//! blacksmith's oil, a blessing) decide what the weapon does; magic draws the element on the
//! weapon itself and, when asked, lands the element on what was struck:
//!
//! * **`magic.imbue {holder, look, color, secs, off, blows, blow_power, blow_harm}`**
//!   ([`imbue`]): the body's weapon wears the element. Whoever owns a weapon's meshes marks
//!   them with the world's [`WeaponPiece`]; magic measures the weapon from those pieces (the
//!   longest is the blade, the end away from the hand its tip; a game that knows better says
//!   so with a [`BladeLine`]): the steel takes the element's glow, flames (or rime, or arcs)
//!   ride the length of the blade on three motes, a light rides its middle, and a fast swing
//!   leaves a ribbon of the element behind the edge. A body with no marked piece gets the glow
//!   at its hand. A sheathed (hidden) blade shows nothing. With `blows` the weapon's melee
//!   blows land that effect too ([`strike_edges`]).
//! * **`magic.strike {source, target, effect, power, at, look_only}`** ([`strike`]): the
//!   effect's blow on a body, with no cast: its impact look, its status (burning, chilled,
//!   shocked...) and so the reactions between elements. With `look_only` the blow deals no harm
//!   of magic's own: the caller's rules have dealt theirs.
//!
//! The swing's ribbon is the classic sword trail: the blade's line is sampled every frame, the
//! samples are joined by a Catmull-Rom curve so a fast swing bends instead of faceting, and
//! each cross-section fades with its age and toward the hilt.
//!
//! A mage's own Imbue ([`crate::blades::Imbued`]) wears an edge too when the body holds a
//! marked weapon: the spell rides the weapon and is seen on it.
//!
//! **The edge touches what it sweeps through** ([`swept`], [`strike_edges`]). A fast swing of
//! an edged blade through a body lands what rides the blade on it: the spell of an Imbue, or
//! the edge's own [`Blow`]. This is the element's touch, by the blade's real path, and needs
//! no melee rules: what the steel does is theirs. Where melee rules do send a blow (a
//! `DamageEvent` from the holder), the same touch lands by it, once.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use engine_assets::{Assets, Handle};
use engine_core::math::{Aabb, DVec3, Vec2, Vec3, Vec4};
use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_render::{
    MaterialRef, Mesh, MeshRef, MeshRenderer, NoVirtualGeometry, PointLight, Shape,
    StandardMaterial, Vertex,
};
use engine_world::combat::WeaponPiece;
use engine_world::{DamageEvent, DamageKind, Faction, Factions};
use serde_json::{Value, json};

use crate::blades::{IMBUE_EVERY, Imbued};
use crate::caster::{MagicCaster, Vitality};
use crate::compile::Spell;
use crate::design::{CastType, SpellDesign};
use crate::effects::effect;
use crate::looks::{LookCmd, Role};
use crate::runtime::{Allegiance, CastInfo, CreatureFilter, HitQueue, MagicQueue, PendingHit};
use crate::schools::{Element, Mastery};
use crate::wards::{glow_step, ward_material};

// ------------------------------------------------------------------------------- numbers

/// An edged weapon's glow, nits: bright enough to read in daylight, not so bright the steel
/// washes to white.
pub const EDGE_GLOW: f32 = 6_000.0;
/// The light the edge throws, lm.
pub const EDGE_LIGHT_LM: f32 = 650.0;
pub const EDGE_LIGHT_RANGE_M: f32 = 4.0;
/// Where along the blade (0 hilt .. 1 tip) the motes that carry the element's look ride, and
/// how large each is against the blade's length.
pub const MOTES_AT: [f32; 3] = [0.24, 0.54, 0.84];
pub const MOTE_SCALE: f32 = 0.2;
/// The light rides here along the blade.
pub const LIGHT_AT: f32 = 0.55;
/// A swing's ribbon: how long a cross-section lasts, s.
pub const TRAIL_SECS: f32 = 0.26;
/// The tip moves at least this fast in a swing, m/s (a walk carries it at 2 to 4).
pub const TRAIL_FAST_MPS: f32 = 6.5;
/// A ribbon stops being fed this long after the tip slows, s.
pub const TRAIL_COOL_SECS: f32 = 0.1;
/// The ribbon starts this far up the blade (0 hilt .. 1 tip): the outer part cuts.
pub const TRAIL_FROM: f32 = 0.3;
/// Curve steps between two samples.
pub const TRAIL_STEPS: usize = 5;
/// The ribbon's glow, nits.
pub const TRAIL_GLOW: f32 = 9_000.0;
/// A weapon that jumps further than this in a frame was moved, not swung, m.
pub const TRAIL_JUMP_M: f64 = 3.0;
/// A piece this near the blade's own line is part of the same weapon, m (a shield or a second
/// weapon in the other hand is not).
pub const ON_AXIS_M: f64 = 0.12;
/// Nothing shorter than this is a weapon, m.
pub const SHORTEST_M: f64 = 0.06;
/// A body struck by an edge's blow is not struck again by it for this long, s.
pub const BLOW_EVERY: f32 = 0.4;
/// A body is this wide to a blade's sweep, m, about its upright middle ...
pub const TOUCH_REACH_M: f64 = 0.42;
/// ... and reaches this far below and above its own origin, m (a body's origin is at its feet
/// or its middle, by its module).
pub const BODY_BELOW_M: f64 = 1.0;
pub const BODY_ABOVE_M: f64 = 1.9;
/// A sweep between two frames is tested at this many lines, each at this many points.
pub const SWEEP_LINES: usize = 4;
pub const SWEEP_POINTS: usize = 6;
/// Bodies further than this from the blade are not looked at, m.
pub const SWEEP_NEAR_M: f64 = 3.5;

// ------------------------------------------------------------------------------- parts

/// Where a weapon piece's striking part starts and ends in the piece's own frame, from a
/// game that knows its blade's shape. Without one the line is measured from the pieces'
/// meshes ([`measure`]).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BladeLine {
    pub base: Vec3,
    pub tip: Vec3,
}

/// What an edged weapon's melee blows land on the struck body.
#[derive(Debug, Clone, PartialEq)]
pub struct Blow {
    /// An effect's key (`fire`, `frost`, `storm`...).
    pub effect: String,
    /// Times a plain touch's strength.
    pub power: f32,
    /// Deals the effect's own harm too (else only its look, status and reactions).
    pub harm: bool,
}

/// An element drawn along a body's weapon. No spell rides on it.
#[derive(Component, Debug, Clone)]
pub struct Edge {
    /// The look's key: an element (`fire`, `frost`, `storm`...) or a domain (`light`, `life`).
    pub look: String,
    pub color: [f32; 3],
    /// How long it lasts, s (infinite until taken off).
    pub secs: f32,
    pub age: f32,
    /// What its blows land, if magic is to land anything.
    pub blow: Option<Blow>,
    /// Worn for a spell that rides the weapon ([`crate::blades::Imbued`]): gone with it.
    pub of_imbue: bool,
    /// Bodies struck lately, with seconds before they can be struck again.
    every: Vec<(Entity, f32)>,
    drawn: Option<Drawn>,
}

/// What an edge has put into the world.
#[derive(Debug, Clone)]
struct Drawn {
    /// The look and colour it was drawn with.
    look: String,
    color: [f32; 3],
    /// The body's weapon pieces when it was drawn.
    pieces: Vec<Entity>,
    riders: Vec<Entity>,
    /// At the hand: the body has no marked piece.
    hand: bool,
    /// The riders' looks are playing (a hidden blade's are not).
    shown: bool,
    /// The weapon as measured, once its pieces have been seen.
    blade: Option<Measured>,
    /// The visible pieces the last measuring saw (so a failed one is not tried every frame).
    tried: u64,
}

impl Edge {
    pub fn new(look: &str, color: [f32; 3], secs: f32) -> Self {
        Self {
            look: look.into(),
            color,
            secs: if secs > 0.0 { secs } else { f32::INFINITY },
            age: 0.0,
            blow: None,
            of_imbue: false,
            every: Vec::new(),
            drawn: None,
        }
    }

    pub fn with_blow(mut self, effect: &str, power: f32, harm: bool) -> Self {
        self.blow = Some(Blow {
            effect: effect.into(),
            power,
            harm,
        });
        self
    }

    pub fn left(&self) -> f32 {
        (self.secs - self.age).max(0.0)
    }

    /// The weapon pieces wearing its glow (the steel of the blade).
    pub fn pieces(&self) -> usize {
        self.steel().len()
    }

    /// The weapon pieces wearing its glow.
    pub fn steel(&self) -> &[Entity] {
        self.drawn
            .as_ref()
            .and_then(|d| d.blade.as_ref())
            .map_or(&[], |b| b.steel.as_slice())
    }

    /// The weapon as measured: the piece its line is kept on, and the line in that piece's
    /// own frame.
    pub fn blade(&self) -> Option<(Entity, Vec3, Vec3)> {
        let b = self.drawn.as_ref()?.blade.as_ref()?;
        Some((b.piece, b.base, b.tip))
    }

    /// Drawn at the hand (the body has no marked weapon piece).
    pub fn at_hand(&self) -> bool {
        self.drawn.as_ref().is_some_and(|d| d.hand)
    }

    /// What rides the weapon now: motes, the light and the ribbon.
    pub fn riders(&self) -> &[Entity] {
        self.drawn.as_ref().map_or(&[], |d| d.riders.as_slice())
    }
}

/// On a weapon piece wearing an edge's glow: whose, and the material it had.
#[derive(Component, Debug, Clone)]
pub struct EdgeWorn {
    pub holder: Entity,
    pub was: MaterialRef,
}

/// What rides an edged weapon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rides {
    /// A mote carrying the element's look, this far along the blade.
    Mote(f32),
    Light,
    Trail,
}

/// A thing that rides an edged weapon: placed on the blade after the pose is final.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct EdgeRider {
    pub holder: Entity,
    pub rides: Rides,
}

/// One cross-section of a swing's ribbon: the blade's line then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Seconds since the blade was here.
    pub age: f32,
    pub from: DVec3,
    pub tip: DVec3,
    /// How much of a swing it was part of, 0..1.
    pub lit: f32,
}

/// A swing's ribbon.
#[derive(Component, Debug, Clone)]
pub struct EdgeTrail {
    /// The ribbon's mesh (none where nothing is drawn: a server, a test).
    pub mesh: Option<Handle<Mesh>>,
    pub samples: VecDeque<Sample>,
    /// Seconds since the tip last moved fast.
    pub cool: f32,
}

/// A body an edged blade passed through in a swing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    pub holder: Entity,
    pub target: Entity,
    pub point: DVec3,
    /// The way the edge was moving.
    pub dir: Vec3,
}

/// Bodies edged blades passed through since the last step ([`ride_edges`] finds them,
/// [`strike_edges`] lands them).
#[derive(Resource, Debug, Default)]
pub struct EdgeTouches(pub Vec<Touch>);

/// The colour a look has when the caller names none.
pub fn color_of(look: &str) -> [f32; 3] {
    if let Some(e) = Element::from_key(look) {
        return e.color();
    }
    match look {
        "light" => [1.0, 0.9, 0.62],
        "life" => [0.92, 0.74, 0.3],
        "force" => [0.85, 0.82, 0.76],
        "bone" => [0.89, 0.84, 0.7],
        _ => [0.8, 0.85, 1.0],
    }
}

/// The steel of an edged blade: still steel, lit from within by the element.
pub fn edge_material(color: [f32; 3]) -> StandardMaterial {
    let tint = |c: f32| 0.55 + 0.45 * c;
    StandardMaterial::default()
        .with_tint(tint(color[0]), tint(color[1]), tint(color[2]))
        .with_metallic(0.9)
        .with_roughness(0.28)
        .with_emissive(color, glow_step(EDGE_GLOW))
}

// ------------------------------------------------------------------------------- the ribbon

/// A Catmull-Rom point between `p1` and `p2`.
pub fn curve(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * ((2.0 * p1)
        + (p2 - p0) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}

/// How bright a cross-section of this age is, 0..1: full when new, gone at [`TRAIL_SECS`].
pub fn fade(age_s: f32) -> f32 {
    let k = (1.0 - age_s / TRAIL_SECS).clamp(0.0, 1.0);
    k * k.sqrt()
}

/// The ribbon through `samples` (oldest first), about `origin`: two vertices a cross-section
/// (hilt side clear, tip side bright), curved between the samples. `None` when there is
/// nothing to see.
pub fn ribbon(samples: &[Sample], origin: DVec3) -> Option<Mesh> {
    if samples.len() < 2 || samples.iter().all(|s| s.lit * fade(s.age) < 0.02) {
        return None;
    }
    let rel = |p: DVec3| (p - origin).as_vec3();
    let at = |i: isize| samples[i.clamp(0, samples.len() as isize - 1) as usize];
    let mut m = Mesh::new(Vec::new(), Vec::new());
    let last = samples.len() - 1;
    for i in 0..last {
        let (a, b, c, d) = (
            at(i as isize - 1),
            at(i as isize),
            at(i as isize + 1),
            at(i as isize + 2),
        );
        let steps = if i + 1 == last {
            TRAIL_STEPS + 1
        } else {
            TRAIL_STEPS
        };
        for k in 0..steps {
            let t = k as f32 / TRAIL_STEPS as f32;
            let from = curve(rel(a.from), rel(b.from), rel(c.from), rel(d.from), t);
            let tip = curve(rel(a.tip), rel(b.tip), rel(c.tip), rel(d.tip), t);
            let age = b.age + (c.age - b.age) * t;
            let lit = b.lit + (c.lit - b.lit) * t;
            let alpha = lit * fade(age);
            let u = (age / TRAIL_SECS).clamp(0.0, 1.0);
            m.vertices.push(
                Vertex::new(from, Vec3::Y, Vec2::new(u, 0.0))
                    .with_color(Vec4::new(1.0, 1.0, 1.0, 0.0)),
            );
            m.vertices.push(
                Vertex::new(tip, Vec3::Y, Vec2::new(u, 1.0))
                    .with_color(Vec4::new(1.0, 1.0, 1.0, alpha)),
            );
        }
    }
    let sections = m.vertices.len() as u32 / 2;
    for s in 0..sections.saturating_sub(1) {
        let v = s * 2;
        m.indices.extend([v, v + 1, v + 3, v, v + 3, v + 2]);
    }
    Some(m)
}

/// The mesh a ribbon has while there is nothing to see: one hidden sliver.
fn sliver() -> Mesh {
    let v = |x: f32| {
        Vertex::new(Vec3::new(x, 0.0, 0.0), Vec3::Y, Vec2::ZERO)
            .with_color(Vec4::new(1.0, 1.0, 1.0, 0.0))
    };
    Mesh::new(vec![v(0.0), v(0.001), v(0.002)], vec![0, 1, 2])
}

/// Where a blade that moved from the line `prev` to the line `now` (each hilt end, tip)
/// passed through the body standing at `body`, if it did: the point of the sweep nearest the
/// body's upright middle.
pub fn swept(prev: (DVec3, DVec3), now: (DVec3, DVec3), body: DVec3) -> Option<DVec3> {
    let mut best: Option<(f64, DVec3)> = None;
    for i in 0..=SWEEP_LINES {
        let s = i as f64 / SWEEP_LINES as f64;
        let (a, b) = (prev.0.lerp(now.0, s), prev.1.lerp(now.1, s));
        for k in 0..=SWEEP_POINTS {
            let p = a.lerp(b, k as f64 / SWEEP_POINTS as f64);
            let up = p.y - body.y;
            if !(-BODY_BELOW_M..=BODY_ABOVE_M).contains(&up) {
                continue;
            }
            let flat = (p.x - body.x).hypot(p.z - body.z);
            if flat <= TOUCH_REACH_M && best.is_none_or(|(d, _)| flat < d) {
                best = Some((flat, p));
            }
        }
    }
    best.map(|b| b.1)
}

// ------------------------------------------------------------------------------- measuring

/// A weapon piece as measured: where it is, and its mesh's bounds in its own frame.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub entity: Entity,
    pub place: GlobalTransform,
    pub bounds: Aabb,
    pub line: Option<BladeLine>,
}

/// A weapon as measured from its pieces.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// The piece the line is kept on (the blade).
    pub piece: Entity,
    /// The striking part's start and end, in that piece's own frame.
    pub base: Vec3,
    pub tip: Vec3,
    /// The pieces along the striking part: the steel that glows.
    pub steel: Vec<Entity>,
}

impl Part {
    fn middle(&self) -> DVec3 {
        self.place
            .transform_point(((self.bounds.min + self.bounds.max) * 0.5).as_dvec3())
    }

    fn corners(&self) -> [DVec3; 8] {
        let (a, b) = (self.bounds.min, self.bounds.max);
        std::array::from_fn(|i| {
            let pick = |bit: usize, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
            self.place.transform_point(
                Vec3::new(pick(1, a.x, b.x), pick(2, a.y, b.y), pick(4, a.z, b.z)).as_dvec3(),
            )
        })
    }
}

/// The striking line of the weapon made of `parts`, held at `grip`. A piece with a
/// [`BladeLine`] says it outright (the longest wins). Otherwise the longest piece is the
/// blade and its long axis the weapon's; pieces along that axis lengthen it (a blade's point,
/// an axe's head); the end further from the grip is the tip, and the striking part runs from
/// the blade's own near end to it. The steel is every piece whose middle lies along that part.
pub fn measure(parts: &[Part], grip: DVec3) -> Option<Measured> {
    let said = parts
        .iter()
        .filter_map(|p| {
            let l = p.line?;
            Some((
                p,
                p.place.transform_point(l.base.as_dvec3()),
                p.place.transform_point(l.tip.as_dvec3()),
            ))
        })
        .max_by(|a, b| a.1.distance(a.2).total_cmp(&b.1.distance(b.2)));
    let (anchor, base, tip) = match said {
        Some(s) => s,
        None => {
            // The longest piece, by its longest side.
            let mut best: Option<(&Part, DVec3, f64)> = None;
            for p in parts {
                let half = (p.bounds.max - p.bounds.min) * 0.5;
                for axis in [Vec3::X * half.x, Vec3::Y * half.y, Vec3::Z * half.z] {
                    let v = p.place.transform_vector(axis).as_dvec3();
                    let h = v.length();
                    if h > best.map_or(0.0, |b| b.2) {
                        best = Some((p, v / h, h));
                    }
                }
            }
            let (anchor, u, h) = best?;
            let c = anchor.middle();
            let (mut lo, mut hi) = (-h, h);
            for p in parts {
                let rel = p.middle() - c;
                let t = rel.dot(u);
                if p.entity == anchor.entity || (rel - u * t).length() > ON_AXIS_M {
                    continue;
                }
                for corner in p.corners() {
                    let t = (corner - c).dot(u);
                    lo = lo.min(t);
                    hi = hi.max(t);
                }
            }
            let g = (grip - c).dot(u);
            if (hi - g).abs() >= (lo - g).abs() {
                (anchor, c - u * h, c + u * hi)
            } else {
                (anchor, c + u * h, c + u * lo)
            }
        }
    };
    let along = tip - base;
    let len = along.length();
    if len < SHORTEST_M {
        return None;
    }
    let u = along / len;
    let steel = parts
        .iter()
        .filter(|p| {
            let rel = p.middle() - base;
            let t = rel.dot(u);
            p.entity == anchor.entity || (t > 0.0 && t < len && (rel - u * t).length() <= ON_AXIS_M)
        })
        .map(|p| p.entity)
        .collect();
    let inv = anchor.place.inverse();
    Some(Measured {
        piece: anchor.entity,
        base: inv.transform_point3(base).as_vec3(),
        tip: inv.transform_point3(tip).as_vec3(),
        steel,
    })
}

/// A mesh's bounds in its own frame, if it is known yet.
fn bounds_of(mesh: &MeshRef, meshes: Option<&Assets<Mesh>>) -> Option<Aabb> {
    let b = match mesh {
        MeshRef::Handle(h) => meshes?.get(*h)?.aabb(),
        MeshRef::Shape(Shape::Cuboid { size }) => {
            Aabb::from_center_half_extents(Vec3::ZERO, Vec3::from(*size) * 0.5)
        }
        MeshRef::Shape(s) => s.mesh().aabb(),
        MeshRef::Asset(key) => {
            let meshes = meshes?;
            meshes.get(meshes.loaded_by_key(key)?)?.aabb()
        }
    };
    (b.min.is_finite() && b.max.is_finite() && b.min.cmple(b.max).all()).then_some(b)
}

// ------------------------------------------------------------------------------- systems

/// Edges are drawn, redrawn when their look or their weapon changes, and put out when they
/// end: the motes, the light and the ribbon are made here; [`ride_edges`] measures the weapon
/// and lights its steel once the pose is final. Steel no edge claims gets its own material
/// back.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn tend_edges(
    time: Res<Time>,
    mut commands: Commands,
    mut edges: Query<(Entity, &mut Edge, Has<crate::blades::Imbued>)>,
    pieces: Query<(Entity, &WeaponPiece)>,
    worn: Query<(Entity, &EdgeWorn)>,
    mut renderers: Query<&mut MeshRenderer>,
    riders: Query<(Entity, &EdgeRider, Option<&EdgeTrail>)>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut queue: ResMut<MagicQueue>,
) {
    let dt = time.delta_secs();
    let mut by_holder: HashMap<Entity, Vec<Entity>> = HashMap::new();
    for (e, p) in &pieces {
        by_holder.entry(p.holder).or_default().push(e);
    }
    for (e, mut edge, imbued) in &mut edges {
        edge.age += dt;
        edge.every.retain_mut(|(_, t)| {
            *t -= dt;
            *t > 0.0
        });
        let ended = edge.age >= edge.secs || (edge.of_imbue && !imbued);
        let mine = by_holder.get(&e).map(Vec::as_slice).unwrap_or(&[]);
        let stale = edge.drawn.as_ref().is_some_and(|d| {
            d.look != edge.look
                || d.color != edge.color
                || d.pieces.len() != mine.len()
                || d.pieces.iter().any(|p| !mine.contains(p))
        });
        if ended || stale {
            // Its riders are swept below, and its steel given back.
            edge.drawn = None;
        }
        if ended {
            commands.entity(e).try_remove::<Edge>();
            continue;
        }
        if edge.drawn.is_some() {
            continue;
        }
        let color = edge.color;
        let mut d = Drawn {
            look: edge.look.clone(),
            color,
            pieces: mine.to_vec(),
            riders: Vec::new(),
            hand: mine.is_empty(),
            shown: false,
            blade: None,
            tried: 0,
        };
        let mut rider = |name: &str, rides: Rides| {
            commands
                .spawn((
                    Name::new(format!("Edge: {name}")),
                    Transform::default(),
                    GlobalTransform::default(),
                    EdgeRider { holder: e, rides },
                ))
                .id()
        };
        let motes: &[f32] = if d.hand { &MOTES_AT[..1] } else { &MOTES_AT };
        for &along in motes {
            d.riders.push(rider("mote", Rides::Mote(along)));
        }
        let light = rider("light", Rides::Light);
        d.riders.push(light);
        let trail = (!d.hand).then(|| rider("trail", Rides::Trail));
        commands.entity(light).insert(PointLight {
            color,
            intensity_lm: 0.0,
            range: EDGE_LIGHT_RANGE_M,
            radius: 0.05,
        });
        if let Some(trail) = trail {
            let mesh = meshes.as_mut().map(|m| m.add(sliver()));
            commands.entity(trail).insert(EdgeTrail {
                mesh,
                samples: VecDeque::new(),
                cool: f32::INFINITY,
            });
            if let Some(mesh) = mesh {
                commands.entity(trail).insert((
                    MeshRenderer {
                        mesh: MeshRef::Handle(mesh),
                        material: MaterialRef::Inline(ward_material(color, glow_step(TRAIL_GLOW))),
                        cast_shadows: false,
                        visible: false,
                    },
                    NoVirtualGeometry,
                ));
            }
            d.riders.push(trail);
        }
        edge.drawn = Some(d);
    }
    // Riders whose edge is gone (it ended, was redrawn or taken off by hand, or its body fell).
    for (r, rider, trail) in &riders {
        let kept = edges
            .get(rider.holder)
            .is_ok_and(|(_, edge, _)| edge.riders().contains(&r));
        if !kept {
            queue.looks.push(LookCmd::Stop { entity: r });
            if let (Some(mesh), Some(meshes)) = (trail.and_then(|t| t.mesh), meshes.as_mut()) {
                meshes.remove(mesh);
            }
            commands.entity(r).try_despawn();
        }
    }
    // Steel no edge claims any more gets its own material back.
    for (p, w) in &worn {
        let claimed = edges
            .get(w.holder)
            .is_ok_and(|(_, edge, _)| edge.steel().contains(&p));
        if !claimed {
            if let Ok(mut r) = renderers.get_mut(p) {
                r.material = w.was.clone();
            }
            commands.entity(p).try_remove::<EdgeWorn>();
        }
    }
}

type Holders<'w, 's> = Query<
    'w,
    's,
    (
        &'static Transform,
        Option<&'static engine_world::animation::SkeletonPose>,
        Option<&'static MagicCaster>,
    ),
    Without<EdgeRider>,
>;

type Pieces<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static WeaponPiece,
        &'static GlobalTransform,
        &'static mut MeshRenderer,
        Option<&'static BladeLine>,
        Has<EdgeWorn>,
    ),
    Without<EdgeRider>,
>;

/// Where a measured blade is now (hilt end, tip), unless it is put away.
fn seen(blade: Option<&Measured>, pieces: &Pieces) -> Option<(DVec3, DVec3)> {
    let b = blade?;
    let (_, _, g, r, ..) = pieces.get(b.piece).ok()?;
    r.visible.then(|| {
        (
            g.transform_point(b.base.as_dvec3()),
            g.transform_point(b.tip.as_dvec3()),
        )
    })
}

/// Where a body's hand holds: the grip and the way it points.
fn grip_of(holder: Entity, holders: &Holders) -> Option<(DVec3, Vec3)> {
    let (t, pose, caster) = holders.get(holder).ok()?;
    let g = GlobalTransform::from(*t);
    let off = caster.is_some_and(|c| c.off_hand);
    Some(crate::blades::grip_of(&g, pose, caster, off))
}

/// The riders are put on the blade once the pose is final (`PostUpdate`, after the
/// transforms are propagated): the weapon is measured and its steel lit the first time its
/// pieces are seen, then motes ride along it, the light at its middle, and the swing's ribbon
/// behind it. A hidden blade's riders go dark.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn ride_edges(
    time: Res<Time>,
    mut commands: Commands,
    mut edges: Query<(Entity, &mut Edge)>,
    mut pieces: Pieces,
    holders: Holders,
    mut riders: Query<(
        &EdgeRider,
        &mut Transform,
        &mut GlobalTransform,
        Option<&mut PointLight>,
        Option<&mut EdgeTrail>,
        Option<&mut MeshRenderer>,
    )>,
    bodies: Query<
        (Entity, &GlobalTransform, Option<&Vitality>),
        (CreatureFilter, Without<EdgeRider>),
    >,
    mut touches: ResMut<EdgeTouches>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut queue: ResMut<MagicQueue>,
) {
    let dt = time.delta_secs();
    for (e, mut edge) in &mut edges {
        let Some(d) = edge.drawn.as_mut() else {
            continue;
        };
        let line = if d.hand {
            grip_of(e, &holders).map(|(grip, point)| (grip, grip + (point * 0.2).as_dvec3()))
        } else {
            let mut line = seen(d.blade.as_ref(), &pieces);
            if line.is_none() {
                // Not measured yet, or its blade was put away: measure what is in the hand now.
                let parts: Vec<Part> = pieces
                    .iter()
                    .filter(|(_, w, _, r, ..)| w.holder == e && r.visible)
                    .filter_map(|(p, _, g, r, l, _)| {
                        Some(Part {
                            entity: p,
                            place: *g,
                            bounds: bounds_of(&r.mesh, meshes.as_deref())?,
                            line: l.copied(),
                        })
                    })
                    .collect();
                let sign = parts.iter().fold(parts.len() as u64, |s, p| {
                    s.wrapping_add(p.entity.to_bits())
                });
                if !parts.is_empty() && sign != d.tried {
                    d.tried = sign;
                    let grip = grip_of(e, &holders).map_or(DVec3::ZERO, |g| g.0);
                    if let Some(m) = measure(&parts, grip) {
                        for &p in &m.steel {
                            let Ok((.., mut r, _, worn)) = pieces.get_mut(p) else {
                                continue;
                            };
                            if !worn {
                                commands.entity(p).insert(EdgeWorn {
                                    holder: e,
                                    was: r.material.clone(),
                                });
                            }
                            r.material = MaterialRef::Inline(edge_material(d.color));
                        }
                        d.blade = Some(m);
                        line = seen(d.blade.as_ref(), &pieces);
                    }
                }
            }
            line
        };
        // A blade put away (or drawn again): the looks stop (or start).
        let show = line.is_some();
        if show != d.shown {
            d.shown = show;
            for &r in &d.riders {
                let Ok((rider, ..)) = riders.get(r) else {
                    continue;
                };
                let Rides::Mote(_) = rider.rides else {
                    continue;
                };
                if show {
                    let len = line.map_or(0.5, |(a, b)| a.distance(b) as f32);
                    queue.looks.push(LookCmd::Attach {
                        entity: r,
                        look: d.look.clone(),
                        role: Role::Aura,
                        scale: if d.hand { 0.3 } else { len * MOTE_SCALE },
                        color: d.color,
                        power_j: 600.0,
                    });
                } else {
                    queue.looks.push(LookCmd::Stop { entity: r });
                }
            }
        }
        for &r in &d.riders {
            let Ok((rider, mut t, mut g, light, trail, renderer)) = riders.get_mut(r) else {
                continue;
            };
            if let Some(mut l) = light {
                l.intensity_lm = if show { EDGE_LIGHT_LM } else { 0.0 };
            }
            let Some((base, tip)) = line else {
                if let Some(mut tr) = trail {
                    tr.samples.clear();
                }
                if let Some(mut mr) = renderer
                    && mr.visible
                {
                    mr.visible = false;
                }
                continue;
            };
            let at = match rider.rides {
                Rides::Mote(_) if d.hand => base,
                Rides::Mote(k) => base.lerp(tip, f64::from(k)),
                Rides::Light => base.lerp(tip, f64::from(LIGHT_AT)),
                Rides::Trail => base,
            };
            t.translation = at;
            t.rotation = Quat::IDENTITY;
            *g = GlobalTransform::from(*t);
            let Some(mut tr) = trail else {
                continue;
            };
            // The ribbon: this frame's line joins the samples; a fast tip lights it.
            let from = base.lerp(tip, f64::from(TRAIL_FROM));
            let moved = tr.samples.back().map(|s| s.tip.distance(tip));
            if moved.is_some_and(|m| m > TRAIL_JUMP_M) {
                tr.samples.clear();
            }
            let speed = if dt > 0.0 {
                moved.map_or(0.0, |m| m as f32 / dt)
            } else {
                0.0
            };
            if speed >= TRAIL_FAST_MPS {
                tr.cool = 0.0;
                // The sample the swing started from is part of it.
                if let Some(s) = tr.samples.back_mut() {
                    s.lit = s.lit.max(0.6);
                }
                // What the edge passed through since then.
                if let Some(was) = tr.samples.back().copied() {
                    let dir = (tip - was.tip).as_vec3().normalize_or(Vec3::NEG_Z);
                    for (b, g, v) in &bodies {
                        let at = g.translation();
                        if b == e || v.is_some_and(|v| v.down()) || at.distance(base) > SWEEP_NEAR_M
                        {
                            continue;
                        }
                        if let Some(point) = swept((was.from, was.tip), (from, tip), at) {
                            touches.0.push(Touch {
                                holder: e,
                                target: b,
                                point,
                                dir,
                            });
                        }
                    }
                }
            } else {
                tr.cool += dt;
            }
            for s in tr.samples.iter_mut() {
                s.age += dt;
            }
            while tr.samples.front().is_some_and(|s| s.age > TRAIL_SECS) {
                tr.samples.pop_front();
            }
            if dt > 0.0 || tr.samples.is_empty() {
                let lit = (1.0 - tr.cool / TRAIL_COOL_SECS).clamp(0.0, 1.0);
                tr.samples.push_back(Sample {
                    age: 0.0,
                    from,
                    tip,
                    lit,
                });
            }
            // (Drawn only where there is something to draw with.)
            let (Some(mut mr), Some(handle), Some(meshes)) = (renderer, tr.mesh, meshes.as_mut())
            else {
                continue;
            };
            let list: Vec<Sample> = tr.samples.iter().copied().collect();
            match ribbon(&list, base) {
                Some(mesh) => {
                    meshes.set(handle, mesh);
                    mr.visible = true;
                }
                None => {
                    if mr.visible {
                        mr.visible = false;
                    }
                }
            }
        }
    }
}

/// What rides an edged blade lands on what the blade reaches, two ways. A melee blow the
/// rules send (a `DamageEvent` of kind Slash, Pierce or Blunt from the holder that no spell of
/// theirs made) lands the edge's [`Blow`]; an Imbue's spell lands by it in
/// [`crate::blades::strike_imbued`]. And a body the blade swept through ([`EdgeTouches`])
/// takes the Imbue's spell, or the edge's blow, by the blade's own touch: where the world
/// has sides only the holder's foes, so a swing in a crowd burns nobody by chance. Either
/// way a body takes it at most once every [`BLOW_EVERY`] seconds.
#[allow(clippy::too_many_arguments)]
pub fn strike_edges(
    mut damage: MessageReader<DamageEvent>,
    mut spells: MessageReader<crate::hits::SpellHit>,
    mut touches: ResMut<EdgeTouches>,
    mut edges: Query<(&mut Edge, Option<&mut Imbued>, Allegiance)>,
    bodies: Query<(Allegiance, Option<&Vitality>)>,
    factions: Option<Res<Factions>>,
    mut book: ResMut<StrikeSpells>,
    mut hits: ResMut<HitQueue>,
) {
    let factions = factions.as_deref();
    let by_spell: Vec<(Option<Entity>, Option<Entity>)> =
        spells.read().map(|h| (h.caster, h.target)).collect();
    for ev in damage.read() {
        let Some(src) = ev.source else { continue };
        if src == ev.target
            || !matches!(
                ev.kind,
                DamageKind::Slash | DamageKind::Pierce | DamageKind::Blunt
            )
            || by_spell.contains(&(Some(src), Some(ev.target)))
        {
            continue;
        }
        let Ok((mut edge, imbued, me)) = edges.get_mut(src) else {
            continue;
        };
        let Some(blow) = edge.blow.clone() else {
            continue;
        };
        if imbued.is_some() || edge.every.iter().any(|(t, _)| *t == ev.target) {
            continue;
        }
        let Ok(spell) = book.get(&blow.effect, !blow.harm) else {
            continue;
        };
        edge.every.push((ev.target, BLOW_EVERY));
        let dir = ev.impulse.normalize_or(Vec3::NEG_Z);
        hits.0.push(blow_hit(
            spell,
            Some(src),
            me.caster.map_or(0, |c| c.side),
            me.faction.copied(),
            ev.target,
            ev.point,
            dir,
            blow.power,
        ));
    }
    for t in touches.0.drain(..) {
        let Ok((mut edge, imbued, me)) = edges.get_mut(t.holder) else {
            continue;
        };
        let Ok((them, vitals)) = bodies.get(t.target) else {
            continue;
        };
        if vitals.is_some_and(|v| v.down()) {
            continue;
        }
        if let Some(mut im) = imbued {
            // The spell that rides the blade lands by the blade's own touch.
            if im.left() <= 0.0
                || im.every.iter().any(|(b, _)| *b == t.target)
                || !im.cast.picks(t.target, them.caster, them.faction, factions)
            {
                continue;
            }
            im.every.push((t.target, IMBUE_EVERY));
            hits.0.push(PendingHit {
                cast: CastInfo {
                    caster: Some(t.holder),
                    depth: 1,
                    ..im.cast.clone()
                },
                target: Some(t.target),
                point: t.point,
                normal: -t.dir,
                dir: t.dir,
                multi: true,
                impact: true,
                reacts: true,
                expire: false,
            });
            continue;
        }
        let Some(blow) = edge.blow.clone() else {
            continue;
        };
        if edge.every.iter().any(|(b, _)| *b == t.target) {
            continue;
        }
        let Ok(spell) = book.get(&blow.effect, !blow.harm) else {
            continue;
        };
        let hit = blow_hit(
            spell,
            Some(t.holder),
            me.caster.map_or(0, |c| c.side),
            me.faction.copied(),
            t.target,
            t.point,
            t.dir,
            blow.power,
        );
        if !hit
            .cast
            .picks(t.target, them.caster, them.faction, factions)
        {
            continue;
        }
        edge.every.push((t.target, BLOW_EVERY));
        hits.0.push(hit);
    }
}

// ------------------------------------------------------------------------------- by name

/// The element is drawn on `holder`'s weapon for `secs` (0: until taken off). A body that
/// already wears one takes the new look.
pub fn imbue(world: &mut World, holder: Entity, look: &str, color: Option<[f32; 3]>, secs: f32) {
    let color = color.unwrap_or_else(|| color_of(look));
    if let Some(mut e) = world.get_mut::<Edge>(holder) {
        e.look = look.into();
        e.color = color;
        e.secs = if secs > 0.0 { secs } else { f32::INFINITY };
        e.age = 0.0;
        e.of_imbue = false;
        return;
    }
    if let Ok(mut ec) = world.get_entity_mut(holder) {
        ec.insert(Edge::new(look, color, secs));
    }
}

/// The element comes off `holder`'s weapon (on the next step: its steel gets its own material
/// back).
pub fn unimbue(world: &mut World, holder: Entity) {
    if let Some(mut e) = world.get_mut::<Edge>(holder) {
        e.secs = 0.0;
    }
}

/// Spells made for [`strike`], by effect and whether they are for show.
#[derive(Resource, Debug, Default)]
pub struct StrikeSpells(HashMap<(String, bool), Arc<Spell>>);

impl StrikeSpells {
    /// The spell a strike of `key` lands, made once.
    pub fn get(&mut self, key: &str, look_only: bool) -> Result<Arc<Spell>, String> {
        if let Some(s) = self.0.get(&(key.to_string(), look_only)) {
            return Ok(s.clone());
        }
        let s = strike_spell(key, look_only)?;
        self.0.insert((key.to_string(), look_only), s.clone());
        Ok(s)
    }
}

/// The spell a strike of `key` lands: the effect as a touch, at a Master's hand; with
/// `look_only`, with no harm of its own.
pub fn strike_spell(key: &str, look_only: bool) -> Result<Arc<Spell>, String> {
    if effect(key).is_none() {
        return Err(format!("no effect \"{key}\" (magic.effects lists them)"));
    }
    let design = SpellDesign::new(&[key], CastType::Touch);
    let spell = MagicCaster::new(30.0, Mastery::Master)
        .compile(&design, 0.0)
        .map_err(|e| format!("{key}: {e:?}"))?;
    if !look_only {
        return Ok(spell);
    }
    let mut s = (*spell).clone();
    s.payload.damage = 0.0;
    s.payload.heal = 0.0;
    s.stages.clear();
    Ok(Arc::new(s))
}

/// A blow's hit, as the runtime applies it.
#[allow(clippy::too_many_arguments)]
fn blow_hit(
    spell: Arc<Spell>,
    source: Option<Entity>,
    side: u32,
    faction: Option<Faction>,
    target: Entity,
    point: DVec3,
    dir: Vec3,
    power: f32,
) -> PendingHit {
    let seed = (target.to_bits() as u32) ^ ((point.x * 97.0 + point.z * 31.0) as i64 as u32);
    PendingHit {
        cast: CastInfo {
            spell,
            caster: source,
            side,
            faction,
            depth: 1,
            scale: power.max(0.0),
            seed,
            reaction: false,
        },
        target: Some(target),
        point,
        normal: -dir,
        dir,
        multi: false,
        impact: true,
        reacts: true,
        expire: false,
    }
}

/// `effect`'s blow lands on `target` with no cast: its impact look, its status and the
/// reactions it sets off, at `power` times a plain touch's strength. `source` is whose blow it
/// is (its side decides friend and foe); `at` where it landed (else the target's middle).
pub fn strike(
    world: &mut World,
    source: Option<Entity>,
    target: Entity,
    key: &str,
    power: f32,
    at: Option<DVec3>,
    look_only: bool,
) -> Result<Arc<Spell>, String> {
    let spell = world
        .get_resource_or_insert_with(StrikeSpells::default)
        .get(key, look_only)?;
    let place = |e: Entity| world.get::<Transform>(e).map(|t| t.translation);
    let there = place(target).ok_or("the target has no place in the world")?;
    let point = at.unwrap_or(there + DVec3::Y * 1.0);
    let dir = source
        .and_then(place)
        .map(|s| (there - s).as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z))
        .unwrap_or(Vec3::NEG_Z);
    let side = source
        .and_then(|s| world.get::<MagicCaster>(s))
        .map_or(0, |c| c.side);
    let faction = source.and_then(|s| world.get::<Faction>(s)).copied();
    let hit = blow_hit(
        spell.clone(),
        source,
        side,
        faction,
        target,
        point,
        dir,
        power,
    );
    world
        .get_resource_or_insert_with(HitQueue::default)
        .0
        .push(hit);
    Ok(spell)
}

fn vec3_of(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ])
}

/// `magic.imbue` and `magic.strike`.
pub fn register(app: &mut App) {
    app.init_resource::<StrikeSpells>()
        .init_resource::<EdgeTouches>()
        .register_api(
            "magic.imbue",
            "Draw an element along a body's weapon, with no spell riding on it (the caller's \
             rules decide what the weapon does): the steel of the blade glows, the element's \
             look rides its length, a light rides its middle and a fast swing leaves a ribbon. \
             The weapon is found by engine_world::combat::WeaponPiece on its mesh pieces; a \
             body with none gets the look at its hand. `secs` 0 lasts until `off`. With \
             `blows` (an effect's key) the weapon's melee blows land that effect on what they \
             strike, `blow_power` times a plain touch: its look, status and reactions, and \
             with `blow_harm` its own harm too. The last call wins.",
            r#"{"holder": 42, "look": "fire", "color": [1.0, 0.42, 0.1], "secs": 0, "off": false, "blows": "fire", "blow_power": 1.0, "blow_harm": false}"#,
            |world, args| {
                let holder = resolve_entity(
                    world,
                    args.get("holder").ok_or("holder: whose weapon")?,
                )?;
                if args.get("off").and_then(Value::as_bool).unwrap_or(false) {
                    let had = world.get::<Edge>(holder).is_some();
                    unimbue(world, holder);
                    return Ok(json!({"ok": true, "off": had}));
                }
                let look = args
                    .get("look")
                    .and_then(Value::as_str)
                    .unwrap_or("fire")
                    .to_string();
                let color = args
                    .get("color")
                    .and_then(vec3_of)
                    .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]);
                let secs = args.get("secs").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let blow = match args.get("blows").and_then(Value::as_str) {
                    Some(key) if effect(key).is_none() => {
                        return Err(format!("blows: no effect \"{key}\" (magic.effects lists them)"));
                    }
                    Some(key) => Some(Blow {
                        effect: key.into(),
                        power: args.get("blow_power").and_then(Value::as_f64).unwrap_or(1.0)
                            as f32,
                        harm: args
                            .get("blow_harm")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    }),
                    None => None,
                };
                imbue(world, holder, &look, color, secs);
                if let Some(mut e) = world.get_mut::<Edge>(holder) {
                    e.blow = blow;
                }
                let mut q = world.query::<&WeaponPiece>();
                let pieces = q.iter(world).filter(|p| p.holder == holder).count();
                Ok(json!({"ok": true, "look": look, "pieces": pieces, "at_hand": pieces == 0}))
            },
        )
        .register_api(
            "magic.imbued",
            "What rides a body's weapon now: `spell` (an Imbue cast on it, with the seconds it \
             has left) and `edge` (the element drawn along it, by that spell or by \
             magic.imbue). Both null: a plain weapon.",
            r#"{"who": 42}"#,
            |world, args| {
                let who = resolve_entity(world, args.get("who").ok_or("who: whose weapon")?)?;
                let spell = world
                    .get::<Imbued>(who)
                    .filter(|i| i.left() > 0.0)
                    .map(|i| json!({"name": i.cast.spell.name, "secs_left": i.left()}));
                let edge = world.get::<Edge>(who).filter(|e| e.left() > 0.0).map(|e| {
                    json!({
                        "look": e.look, "of_spell": e.of_imbue, "pieces": e.pieces(),
                        "at_hand": e.at_hand(), "blows": e.blow.as_ref().map(|b| b.effect.clone()),
                    })
                });
                Ok(json!({"spell": spell, "edge": edge}))
            },
        )
        .register_api(
            "magic.strike",
            "Land an effect's blow on a body with no cast: its impact look, its status \
             (burning, chilled, shocked...) and the reactions between elements, at `power` \
             times a plain touch. `source` is whose blow it is. With `look_only` it deals no \
             harm of magic's own (the caller has dealt theirs).",
            r#"{"source": 42, "target": 77, "effect": "fire", "power": 1.0, "at": [0, 1, 0], "look_only": true}"#,
            |world, args| {
                let target = resolve_entity(
                    world,
                    args.get("target").ok_or("target: the body struck")?,
                )?;
                let source = match args.get("source") {
                    Some(v) if !v.is_null() => Some(resolve_entity(world, v)?),
                    _ => None,
                };
                let key = args
                    .get("effect")
                    .and_then(Value::as_str)
                    .ok_or("effect: a key from magic.effects")?
                    .to_string();
                let power = args.get("power").and_then(Value::as_f64).unwrap_or(1.0) as f32;
                let at = args
                    .get("at")
                    .and_then(vec3_of)
                    .map(|a| DVec3::new(a[0], a[1], a[2]));
                let look_only = args
                    .get("look_only")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let spell = strike(world, source, target, &key, power, at, look_only)?;
                Ok(json!({
                    "ok": true,
                    "spell": spell.name,
                    "status": spell.element().map(|e| format!("{:?}", e.status()).to_lowercase()),
                    "harm": spell.payload.damage * power,
                }))
            },
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::EulerRot;

    fn sample(age: f32, x: f64, lit: f32) -> Sample {
        Sample {
            age,
            from: DVec3::new(x, 1.0, 0.0),
            tip: DVec3::new(x, 1.0, -0.6),
            lit,
        }
    }

    #[test]
    fn a_curve_passes_through_its_middle_points() {
        let p = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.5, 0.0),
            Vec3::new(2.0, 0.4, 0.3),
            Vec3::new(3.0, 0.0, 0.9),
        ];
        assert!(curve(p[0], p[1], p[2], p[3], 0.0).distance(p[1]) < 1.0e-5);
        assert!(curve(p[0], p[1], p[2], p[3], 1.0).distance(p[2]) < 1.0e-5);
        let mid = curve(p[0], p[1], p[2], p[3], 0.5);
        assert!(mid.x > 1.3 && mid.x < 1.7, "{mid:?}");
    }

    #[test]
    fn a_swing_leaves_a_ribbon_that_fades_with_age_and_toward_the_hilt() {
        // Oldest first: 0.15 s ago to now.
        let samples: Vec<Sample> = (0..4)
            .map(|i| sample(0.15 - i as f32 * 0.05, f64::from(i) * 0.5, 1.0))
            .collect();
        let m = ribbon(&samples, samples[3].from).expect("a ribbon");
        assert_eq!(m.vertices.len(), (3 * TRAIL_STEPS + 1) * 2);
        assert_eq!(m.indices.len() % 3, 0);
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        // Hilt side clear, tip side lit; the newest cross-section brightest.
        let tips: Vec<f32> = m
            .vertices
            .iter()
            .skip(1)
            .step_by(2)
            .map(|v| v.color[3])
            .collect();
        assert!(m.vertices.iter().step_by(2).all(|v| v.color[3] == 0.0));
        assert!(tips.windows(2).all(|w| w[1] >= w[0] - 1.0e-4), "{tips:?}");
        assert!(*tips.last().unwrap() > 0.95);
        assert!(tips[0] < 0.4, "{}", tips[0]);
        // About its origin: the newest hilt-side point is at it.
        let newest = Vec3::from(m.vertices[m.vertices.len() - 2].position);
        assert!(newest.length() < 1.0e-4, "{newest:?}");
    }

    #[test]
    fn a_blade_that_is_only_carried_leaves_no_ribbon() {
        let samples: Vec<Sample> = (0..4)
            .map(|i| sample(0.15 - i as f32 * 0.05, f64::from(i) * 0.1, 0.0))
            .collect();
        assert!(ribbon(&samples, samples[3].from).is_none());
        // Nor one sample, nor a swing long over.
        assert!(ribbon(&samples[..1], DVec3::ZERO).is_none());
        let old: Vec<Sample> = (0..3)
            .map(|i| sample(2.0 - i as f32 * 0.05, 0.0, 1.0))
            .collect();
        assert!(ribbon(&old, DVec3::ZERO).is_none());
    }

    /// An arming sword as the animation module builds one: a blade in two pieces, a
    /// crossguard, a grip and a pommel along one axis, here +Y of a frame that is turned and
    /// moved.
    fn sword(world: &mut World, frame: Transform) -> Vec<Part> {
        let g = GlobalTransform::from(frame);
        let piece = |world: &mut World, at: f32, size: [f32; 3]| Part {
            entity: world.spawn_empty().id(),
            place: g.mul_transform(&Transform::from_translation(DVec3::new(
                0.0,
                f64::from(at),
                0.0,
            ))),
            bounds: Aabb::from_center_half_extents(Vec3::ZERO, Vec3::from(size) * 0.5),
            line: None,
        };
        vec![
            piece(world, -0.145, [0.054, 0.054, 0.054]),
            piece(world, -0.0575, [0.034, 0.115, 0.034]),
            piece(world, 0.038, [0.2, 0.024, 0.032]),
            piece(world, 0.05 + 0.3645, [0.045, 0.729, 0.007]),
            piece(world, 0.05 + 0.729 + 0.0405, [0.0225, 0.081, 0.006]),
        ]
    }

    #[test]
    fn a_sword_is_measured_from_its_pieces() {
        let mut world = World::new();
        let frame = Transform::from_translation(DVec3::new(40.0, 1.2, -7.0))
            .with_rotation(Quat::from_euler(EulerRot::YXZ, 0.7, -0.4, 0.2));
        let parts = sword(&mut world, frame);
        let g = GlobalTransform::from(frame);
        let hand = g.transform_point(DVec3::new(0.0, -0.05, 0.0));
        let m = measure(&parts, hand).expect("a blade");
        // The blade's body is the piece; the line runs from its start to the point's end.
        assert_eq!(m.piece, parts[3].entity);
        let base = parts[3].place.transform_point(m.base.as_dvec3());
        let tip = parts[3].place.transform_point(m.tip.as_dvec3());
        assert!(base.distance(g.transform_point(DVec3::new(0.0, 0.05, 0.0))) < 1.0e-3);
        assert!(tip.distance(g.transform_point(DVec3::new(0.0, 0.86, 0.0))) < 1.0e-3);
        // The steel is the blade and its point: not the guard, the grip or the pommel.
        assert_eq!(m.steel, vec![parts[3].entity, parts[4].entity]);
        // Held by the other end, the other end is the tip.
        let far = g.transform_point(DVec3::new(0.0, 0.9, 0.0));
        let back = measure(&parts, far).expect("a blade");
        let tip = parts[3].place.transform_point(back.tip.as_dvec3());
        assert!(tip.distance(g.transform_point(DVec3::new(0.0, -0.172, 0.0))) < 1.0e-3);
    }

    #[test]
    fn a_shield_on_the_other_arm_is_no_part_of_the_blade_and_a_said_line_wins() {
        let mut world = World::new();
        let frame = Transform::from_translation(DVec3::new(3.0, 1.0, 2.0));
        let mut parts = sword(&mut world, frame);
        // A shield half a metre to the side.
        parts.push(Part {
            entity: world.spawn_empty().id(),
            place: GlobalTransform::from(Transform::from_translation(DVec3::new(3.5, 1.2, 2.0))),
            bounds: Aabb::from_center_half_extents(Vec3::ZERO, Vec3::new(0.3, 0.3, 0.02)),
            line: None,
        });
        let m = measure(&parts, DVec3::new(3.0, 0.95, 2.0)).expect("a blade");
        assert_eq!(m.piece, parts[3].entity);
        assert_eq!(m.steel.len(), 2);
        // The game says where the pommel's spike is: that is the line.
        parts[0].line = Some(BladeLine {
            base: Vec3::ZERO,
            tip: Vec3::new(0.0, -0.1, 0.0),
        });
        let m = measure(&parts, DVec3::new(3.0, 0.95, 2.0)).expect("a line");
        assert_eq!(m.piece, parts[0].entity);
        assert_eq!(m.tip, Vec3::new(0.0, -0.1, 0.0));
        // Nothing to measure: no weapon.
        assert!(measure(&[], DVec3::ZERO).is_none());
    }

    #[test]
    fn a_swing_touches_the_body_it_passes_through_and_no_other() {
        // A level cut at chest height, from the right to the left, a step in front.
        let line = |x: f64| (DVec3::new(x * 0.3, 1.1, -0.5), DVec3::new(x, 1.1, -1.2));
        let (prev, now) = (line(0.8), line(-0.8));
        // A body in its path (origin at its feet), and one with its origin at its middle.
        let hit = swept(prev, now, DVec3::new(0.1, 0.0, -1.0)).expect("touched");
        assert!((hit.y - 1.1).abs() < 1.0e-6 && hit.z < -0.5, "{hit:?}");
        assert!(swept(prev, now, DVec3::new(0.0, 0.95, -0.9)).is_some());
        // One out of reach, one behind the swordsman, one on the floor below.
        assert!(swept(prev, now, DVec3::new(0.0, 0.0, -2.2)).is_none());
        assert!(swept(prev, now, DVec3::new(0.0, 0.0, 1.0)).is_none());
        assert!(swept(prev, now, DVec3::new(0.0, -3.0, -1.0)).is_none());
    }

    #[test]
    fn a_look_only_strike_keeps_the_status_and_drops_the_harm() {
        let real = strike_spell("fire", false).unwrap();
        let show = strike_spell("fire", true).unwrap();
        assert!(real.payload.damage > 0.0);
        assert_eq!(show.payload.damage, 0.0);
        assert_eq!(show.payload.statuses, real.payload.statuses);
        assert!(!show.payload.statuses.is_empty());
        assert_eq!(show.element(), Some(Element::Fire));
        assert!(strike_spell("no_such_effect", true).is_err());
        let mut book = StrikeSpells::default();
        let a = book.get("frost", true).unwrap();
        assert!(Arc::ptr_eq(&a, &book.get("frost", true).unwrap()));
        assert!(!Arc::ptr_eq(&a, &book.get("frost", false).unwrap()));
    }

    #[test]
    fn a_look_has_a_colour_of_its_own() {
        assert_eq!(color_of("fire"), Element::Fire.color());
        assert_ne!(color_of("light"), color_of("frost"));
        let m = edge_material([1.0, 0.42, 0.1]);
        assert!(m.emissive_strength > 1000.0);
    }
}
