//! Light (round 22, `engine-design/magic/round-22-plan.md`): light you carry, light you throw,
//! and light the dead and the dark cannot stand.
//!
//! * **Candle** (light on the caster): a mote of warm light floats over its caster's left
//!   shoulder and follows, easing after them and bobbing ([`CANDLE_LM`], [`CANDLE_SECS`]). Cast
//!   again and it goes out. Both hands stay free.
//! * **Firefly** (light as a bolt or a lob): a ball of light that harms nothing and sticks
//!   where it strikes: rock, a roof, the floor, or a body, which then carries it
//!   ([`FIREFLY_LM`], [`FIREFLY_SECS`]). A caster has [`MAX_FIREFLIES`] at once; one more puts
//!   out the oldest.
//! * **Daybreak** (light as an area): a burst of daylight where the caster points, within
//!   [`DAYBREAK_REACH_M`] ([`DAYBREAK_LM`], gone in [`DAYBREAK_SECS`]). Of those it falls on
//!   within [`DAYBREAK_SPREAD`] times its area, the [`Lightshy`] (a game's beasts) run from its
//!   caster for [`SHY_SECS`], and the [`Deathly`] (a game's dead, and magic's own skeletons)
//!   are burned and run for [`TURN_SECS`] (the steadfast among them burn and stand). A wall
//!   between spares them; the living who fight with open eyes are not touched.
//! * **Nothing hides in a light**: a veiled body within [`SHOWS_M`] of a light is shown. A veil
//!   puts its wearer's own candle out instead.
//!
//! Every light is a real light (a `PointLight`, so it throws the renderer's lamp shadows), a
//! glowing mote, and a few sparks circling it. A game reads [`SpellLight`]s to let light find
//! what its dark hides (a trap within [`SpellLight::reach_m`]).

use std::f32::consts::TAU;
use std::sync::Arc;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_render::{MaterialRef, MeshRef, MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_world::DamageKind;
use engine_world::animation::SkeletonPose;
use engine_world::physics::{PhysicsQueries, QueryFilter};

use crate::caster::Vitality;
use crate::compile::{Payload, Spell};
use crate::design::CastType;
use crate::looks::{LookCmd, Role};
use crate::runtime::{CastInfo, CreatureFilter, HitQueue, MagicQueue, PendingHit, SpellPos, roll};
use crate::status::Afflictions;
use crate::summon::Minion;

/// A candle's light at ordinary power, lumens: four of the lanterns a traveller carries. (All
/// three lights go with the square root of a spell's size, so a novice's candle, at a quarter
/// of the size, is still two lanterns.)
pub const CANDLE_LM: f32 = 1000.0;
/// How long a candle burns, s.
pub const CANDLE_SECS: f32 = 180.0;
/// A thrown light's, lumens: a bonfire's worth, to light a cavern from its roof (and to
/// show at the far end of a tunnel past the candle at the caster's own shoulder).
pub const FIREFLY_LM: f32 = 4000.0;
/// How long a thrown light stays, s.
pub const FIREFLY_SECS: f32 = 90.0;
/// Thrown lights a caster has at once.
pub const MAX_FIREFLIES: usize = 3;
/// A daybreak's burst, lumens: a floodlight for a breath, in a dark that eyes had got used
/// to. (At 30,000 it was a pale ball over a field a candle already lit: the third trial.)
pub const DAYBREAK_LM: f32 = 100_000.0;
/// How long the burst takes to fade, s: long enough to see by it what it did.
pub const DAYBREAK_SECS: f32 = 3.0;
/// How far from its caster a daybreak can be set off, m.
pub const DAYBREAK_REACH_M: f32 = 12.0;
/// A daybreak falls on bodies within this many times its area's radius (10 m at ordinary
/// power).
pub const DAYBREAK_SPREAD: f32 = 3.3;
/// How high over the floor a daybreak bursts, m (lower under a low roof).
pub const DAYBREAK_HEIGHT_M: f32 = 1.7;
/// What a daybreak burns the dead by, in heals: twice a mend's worth.
pub const DAYBREAK_BURN: f32 = 2.4;
/// How long a beast shies from a daybreak, s.
pub const SHY_SECS: f32 = 4.0;
/// How long the dead are turned by one, s.
pub const TURN_SECS: f32 = 6.0;
/// A veiled body this near a light is shown, m.
pub const SHOWS_M: f32 = 3.0;
/// A light swells on over this long, s.
pub const SWELL_SECS: f32 = 0.33;
/// A candle kindles over this long, s, doubling and doubling ([`KINDLE_STOPS`] times): about as
/// fast as an eye used to the dark opens to it (the renderer's auto exposure follows 2 EV a
/// second). Lit at once, a candle whites the whole dark cave out for a second.
pub const KINDLE_SECS: f32 = 2.5;
/// How many times a kindling candle doubles.
pub const KINDLE_STOPS: f32 = 5.0;
/// And fades out over its last, s.
pub const FADE_SECS: f32 = 2.0;
/// A light put out (a second cast, one firefly too many) is gone in this, s.
pub const OUT_SECS: f32 = 0.6;
/// How fast a candle catches up with its owner, 1/s.
const FOLLOW_RATE: f32 = 5.0;
/// How bright the mote itself is (the renderer's emissive strength).
const ORB_NITS: f32 = 6_000.0;

/// A body that shies from a sudden light: a game puts it on its beasts (wolves, bats).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lightshy;

/// A body that is dead and walks. Daylight burns and turns it, and healing burns it (hits.rs),
/// as they do magic's own skeletons. A game puts it on its dead.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deathly {
    /// Burned by daylight but not turned by it (a king of the dead does not run).
    pub steadfast: bool,
}

/// The three lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    Candle,
    Firefly,
    Daybreak,
}

impl LightKind {
    pub fn name(self) -> &'static str {
        match self {
            LightKind::Candle => "Candle light",
            LightKind::Firefly => "Firefly light",
            LightKind::Daybreak => "Daybreak",
        }
    }

    /// Linear RGB: a candle is warm, a firefly the yellow-green of the insect, day is white.
    pub fn color(self) -> [f32; 3] {
        match self {
            LightKind::Candle => [1.0, 0.87, 0.68],
            LightKind::Firefly => [0.84, 1.0, 0.52],
            LightKind::Daybreak => [1.0, 0.96, 0.86],
        }
    }

    /// The mote's radius, m.
    pub fn orb_m(self) -> f32 {
        match self {
            LightKind::Candle => 0.045,
            LightKind::Firefly => 0.06,
            LightKind::Daybreak => 0.4,
        }
    }

    /// How far its light carries at all, m.
    pub fn range_m(self) -> f32 {
        match self {
            LightKind::Candle => 14.0,
            LightKind::Firefly => 20.0,
            LightKind::Daybreak => 45.0,
        }
    }

    /// How far it is bright enough to find what hides, m.
    pub fn reach_m(self) -> f32 {
        match self {
            LightKind::Candle => 4.0,
            LightKind::Firefly => 6.0,
            LightKind::Daybreak => 10.0,
        }
    }

    fn sparks(self) -> u32 {
        match self {
            LightKind::Candle => 3,
            LightKind::Firefly => 4,
            LightKind::Daybreak => 0,
        }
    }
}

/// The lumens a light spell cast as `cast` has at ordinary power (compile.rs).
pub fn lumens(cast: CastType) -> f32 {
    match cast {
        CastType::OnSelf => CANDLE_LM,
        CastType::Bolt | CastType::Lob => FIREFLY_LM,
        CastType::Area => DAYBREAK_LM,
        _ => 4000.0,
    }
}

/// How long its light lasts before any Duration, s (compile.rs).
pub fn secs(cast: CastType) -> f32 {
    match cast {
        CastType::OnSelf => CANDLE_SECS,
        CastType::Bolt | CastType::Lob => FIREFLY_SECS,
        CastType::Area => DAYBREAK_SECS,
        _ => 0.0,
    }
}

/// A spell that is light and nothing else.
pub fn pure(spell: &Spell) -> bool {
    spell.payload.light_lm > 0.0 && spell.weave.ingredients.iter().all(|k| k == "light")
}

/// Where a light is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Floating by its owner's shoulder.
    Follows(Entity),
    /// Where it struck, or where it burst.
    At,
    /// Stuck on a body: where on it, in the body's own frame.
    On(Entity, Vec3),
}

/// A light made by a spell.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct SpellLight {
    pub kind: LightKind,
    /// Who cast it.
    pub owner: Option<Entity>,
    pub place: Place,
    /// Lumens at its brightest.
    pub lm: f32,
    pub age: f32,
    /// When it is gone.
    pub secs: f32,
    /// How long its going out takes.
    pub fade: f32,
    /// How far it finds what hides, m.
    pub reach_m: f32,
    pub seed: u32,
    /// Counted up as lights are made, so a caster's oldest can be told.
    pub order: u64,
    /// How bright it is now, 0..1.
    pub shine: f32,
}

impl SpellLight {
    /// Seconds it has left.
    pub fn left(&self) -> f32 {
        (self.secs - self.age).max(0.0)
    }

    /// Fading already.
    pub fn going_out(&self) -> bool {
        self.left() <= self.fade + 1e-3
    }

    /// It goes out now, over [`OUT_SECS`].
    pub fn put_out(&mut self) {
        if self.left() > OUT_SECS {
            self.secs = self.age + OUT_SECS;
            self.fade = OUT_SECS;
        }
    }

    /// How bright it is at its age, 0..1: a candle and a firefly swell on and fade out; a
    /// daybreak is there at once, holds for a breath and falls away.
    pub fn shine_now(&self) -> f32 {
        match self.kind {
            LightKind::Daybreak => {
                let hold = 0.2_f32.min(self.secs * 0.3);
                let on = (self.age / 0.05).clamp(0.0, 1.0);
                let off = ((self.age - hold) / (self.secs - hold).max(1e-3)).clamp(0.0, 1.0);
                on * (1.0 - off) * (1.0 - off)
            }
            LightKind::Candle => {
                catch(self.age / KINDLE_SECS) * smooth(self.left() / self.fade.max(1e-3))
            }
            LightKind::Firefly => {
                smooth(self.age / SWELL_SECS) * smooth(self.left() / self.fade.max(1e-3))
            }
        }
    }

    /// Whether it is bright enough at `p` to find what hides there: within its reach and
    /// mostly lit.
    pub fn finds(&self, at: DVec3, p: DVec3) -> bool {
        self.shine > 0.5 && at.distance_squared(p) <= (self.reach_m as f64).powi(2)
    }
}

/// A spark circling a light.
#[derive(Component, Debug, Clone, Copy)]
pub struct Spark {
    pub light: Entity,
    phase: f32,
    radius: f32,
    speed: f32,
    /// Two axes of its circle.
    u: Vec3,
    v: Vec3,
    size: f32,
}

/// A light to make (the queue's work for [`spawn_lights`]).
#[derive(Debug, Clone)]
pub enum NewLight {
    /// A candle for the cast's caster, or their candle put out.
    Candle(CastInfo),
    /// A thrown light that struck at `at`, on `on` when that is a body.
    Stuck {
        cast: CastInfo,
        at: DVec3,
        normal: Vec3,
        on: Option<Entity>,
    },
    /// A burst of day over the floor at `at`.
    Burst { cast: CastInfo, at: DVec3 },
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A flame catching, 0..1 over `t` 0..1: it doubles [`KINDLE_STOPS`] times at a steady pace.
fn catch(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    ((KINDLE_STOPS * t).exp2() - 1.0) / (KINDLE_STOPS.exp2() - 1.0)
}

fn orb(color: [f32; 3]) -> MeshRenderer {
    MeshRenderer::new(
        MeshRef::Shape(Shape::Sphere {
            radius: 1.0,
            segments: 16,
        }),
        MaterialRef::Inline(
            StandardMaterial::default()
                .with_tint(color[0], color[1], color[2])
                .with_emissive(color, ORB_NITS),
        ),
    )
    .without_shadows()
}

/// Where a candle floats for a body at `t`: over its left shoulder, a forearm ahead of it and
/// well over its head, so the light falls on what it faces and does not burn its hair white
/// (light falls off with the square of the distance: at a hand's width it would).
pub fn shoulder(t: &GlobalTransform, pose: Option<&SkeletonPose>) -> DVec3 {
    let head = pose
        .and_then(|p| p.index_of("head").and_then(|i| p.bone_world(t, i)))
        .map_or_else(|| t.translation() + DVec3::Y * 1.6, |(at, _)| at);
    head + (t.rotation() * Vec3::new(-0.32, 0.5, -0.3)).as_dvec3()
}

/// Whether light from `from` falls on `to`: nothing of the world stands between. Bodies do not
/// shade one another from a burst this wide.
pub fn falls_on(
    queries: &PhysicsQueries,
    from: DVec3,
    to: DVec3,
    body: &dyn Fn(Entity) -> bool,
) -> bool {
    let d = to - from;
    let dist = d.length() as f32;
    if dist < 0.6 {
        return true;
    }
    let dir = d.as_vec3() / dist;
    let mut filter = QueryFilter::default();
    for _ in 0..8 {
        match queries.raycast(from, dir, dist - 0.4, &filter) {
            None => return true,
            Some(h) if body(h.entity) => filter.exclude.push(h.entity),
            Some(_) => return false,
        }
    }
    false
}

/// The floor a daybreak aimed at `aim` goes off over: within [`DAYBREAK_REACH_M`] of `body`,
/// and a step back toward its caster from whatever the aim struck, so one aimed at a wall or
/// a roof bursts in the room before it and not in the rock.
pub fn burst_floor(
    queries: &PhysicsQueries,
    body: DVec3,
    aim: DVec3,
    filter: &QueryFilter,
) -> DVec3 {
    let spot = crate::space::within(body, aim, DAYBREAK_REACH_M);
    let back = body - spot;
    let back = DVec3::new(back.x, 0.0, back.z);
    let len = back.length();
    let from = if len > 0.8 {
        spot + back * (0.4 / len)
    } else {
        spot
    };
    queries
        .raycast(from + DVec3::Y * 0.3, Vec3::NEG_Y, 30.0, filter)
        .map_or(from, |h| h.point)
}

#[allow(clippy::too_many_arguments)]
fn kindle(
    commands: &mut Commands,
    kind: LightKind,
    owner: Option<Entity>,
    place: Place,
    at: DVec3,
    lm: f32,
    secs: f32,
    seed: u32,
    order: u64,
) -> Entity {
    let color = kind.color();
    let secs = secs.max(0.3);
    let id = commands
        .spawn((
            Name::new(kind.name()),
            Transform::from_translation(at).with_scale(Vec3::ZERO),
            SpellPos {
                pos: at,
                up: Vec3::Y,
            },
            orb(color),
            PointLight {
                color,
                intensity_lm: 0.0,
                range: kind.range_m(),
                radius: kind.orb_m(),
            },
            SpellLight {
                kind,
                owner,
                place,
                lm,
                age: 0.0,
                secs,
                fade: FADE_SECS.min(secs * 0.5),
                reach_m: kind.reach_m(),
                seed,
                order,
                shine: 0.0,
            },
        ))
        .id();
    for i in 0..kind.sparks() {
        let r = |s: u64| roll(seed as u64 ^ (i as u64 * 977 + 13), s);
        let axis = Vec3::new(r(4) - 0.5, 0.9, r(6) - 0.5).normalize_or(Vec3::Y);
        let u = axis.cross(Vec3::X).normalize_or(Vec3::Z);
        commands.spawn((
            Name::new("Spark of light"),
            Transform::from_translation(at).with_scale(Vec3::ZERO),
            orb(color),
            Spark {
                light: id,
                phase: r(1) * TAU,
                radius: kind.orb_m() * (2.4 + 2.2 * r(2)),
                speed: (1.3 + 1.7 * r(3)) * if i % 2 == 0 { 1.0 } else { -1.0 },
                u,
                v: axis.cross(u),
                size: kind.orb_m() * (0.14 + 0.12 * r(5)),
            },
        ));
    }
    id
}

/// A copy of `cast` whose spell does only what `with` gives it (a daybreak's fear, its burn).
fn only(cast: &CastInfo, with: impl FnOnce(&mut Payload)) -> CastInfo {
    let mut spell = (*cast.spell).clone();
    with(&mut spell.payload);
    CastInfo {
        spell: Arc::new(spell),
        ..cast.clone()
    }
}

/// Makes this step's lights (`MagicSet::Carriers`): candles kindled or put out, thrown lights
/// stuck where they struck, daybreaks set off and those they fall on found.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn spawn_lights(
    mut queue: ResMut<MagicQueue>,
    mut hits: ResMut<HitQueue>,
    queries: Res<PhysicsQueries>,
    mut lights: Query<(Entity, &mut SpellLight)>,
    bodies: Query<(&GlobalTransform, Option<&SkeletonPose>)>,
    creatures: Query<
        (
            Entity,
            &GlobalTransform,
            Has<Lightshy>,
            Option<&Deathly>,
            Option<&Minion>,
            Option<&Vitality>,
        ),
        CreatureFilter,
    >,
    mut order: Local<u64>,
    mut commands: Commands,
) {
    let new = std::mem::take(&mut queue.lights);
    if new.is_empty() {
        return;
    }
    // (Lights made this step are not in the world yet: thrown ones are counted here.)
    let mut thrown: Vec<Option<Entity>> = Vec::new();
    for n in new {
        *order += 1;
        match n {
            NewLight::Candle(cast) => {
                let Some(me) = cast.caster else { continue };
                let mut had = false;
                for (_, mut l) in &mut lights {
                    if l.kind == LightKind::Candle && l.owner == Some(me) && !l.going_out() {
                        l.put_out();
                        had = true;
                    }
                }
                if had {
                    continue;
                }
                let Ok((t, pose)) = bodies.get(me) else {
                    continue;
                };
                let p = &cast.spell.payload;
                kindle(
                    &mut commands,
                    LightKind::Candle,
                    Some(me),
                    Place::Follows(me),
                    shoulder(t, pose),
                    p.light_lm * cast.scale,
                    p.light_secs,
                    cast.seed,
                    *order,
                );
            }
            NewLight::Stuck {
                cast,
                at,
                normal,
                on,
            } => {
                let owner = cast.caster;
                // One more than a caster may have puts out the oldest.
                let mut mine: Vec<(u64, Entity)> = lights
                    .iter()
                    .filter(|(_, l)| {
                        l.kind == LightKind::Firefly && l.owner == owner && !l.going_out()
                    })
                    .map(|(e, l)| (l.order, e))
                    .collect();
                mine.sort_unstable();
                let fresh = thrown.iter().filter(|o| **o == owner).count();
                let over = (mine.len() + fresh + 1).saturating_sub(MAX_FIREFLIES);
                for &(_, e) in mine.iter().take(over) {
                    if let Ok((_, mut l)) = lights.get_mut(e) {
                        l.put_out();
                    }
                }
                thrown.push(owner);
                let at = at + (normal.normalize_or(Vec3::Y) * 0.12).as_dvec3();
                let place = match on.and_then(|b| bodies.get(b).ok().map(|(g, _)| (b, g))) {
                    Some((b, g)) => {
                        Place::On(b, g.rotation().inverse() * (at - g.translation()).as_vec3())
                    }
                    None => Place::At,
                };
                let p = &cast.spell.payload;
                kindle(
                    &mut commands,
                    LightKind::Firefly,
                    owner,
                    place,
                    at,
                    p.light_lm * cast.scale,
                    p.light_secs,
                    cast.seed,
                    *order,
                );
            }
            NewLight::Burst { cast, at } => {
                let p = &cast.spell.payload;
                let filter = cast.caster.map(QueryFilter::excluding).unwrap_or_default();
                // Head high over the floor, lower under a low roof.
                let room = queries
                    .raycast(
                        at + DVec3::Y * 0.2,
                        Vec3::Y,
                        DAYBREAK_HEIGHT_M + 0.2,
                        &filter,
                    )
                    .map_or(DAYBREAK_HEIGHT_M, |h| (h.distance - 0.2).max(0.2));
                let center = at + DVec3::Y * (0.2 + room.min(DAYBREAK_HEIGHT_M)) as f64;
                kindle(
                    &mut commands,
                    LightKind::Daybreak,
                    cast.caster,
                    Place::At,
                    center,
                    p.light_lm * cast.scale,
                    p.light_secs,
                    cast.seed,
                    *order,
                );
                queue.looks.push(LookCmd::Burst {
                    at: center,
                    up: Vec3::Y,
                    look: cast.spell.weave.key.clone(),
                    role: Role::Impact,
                    scale: 1.6,
                    color: LightKind::Daybreak.color(),
                });
                let reach = cast.spell.carrier.radius * DAYBREAK_SPREAD;
                let burn = p.light_burn;
                if burn > 0.0 {
                    queue.daylights.push((center, reach));
                }
                let shy = only(&cast, |pl| pl.fear_secs = SHY_SECS);
                let turn = only(&cast, |pl| pl.fear_secs = TURN_SECS);
                let sear = only(&cast, |pl| {
                    pl.damage = burn;
                    pl.damage_kind = DamageKind::Magic;
                });
                let body = |e: Entity| creatures.contains(e);
                for (e, g, lightshy, deathly, minion, vitality) in &creatures {
                    if Some(e) == cast.caster || vitality.is_some_and(|v| v.down()) {
                        continue;
                    }
                    let dead = deathly.is_some() || minion.is_some_and(crate::life::burns);
                    if !dead && !lightshy {
                        continue;
                    }
                    let steadfast = deathly.is_some_and(|d| d.steadfast);
                    let chest = g.translation() + DVec3::Y * 0.6;
                    let d = chest - center;
                    if d.length() as f32 > reach || !falls_on(&queries, center, chest, &body) {
                        continue;
                    }
                    let dir = d.as_vec3().normalize_or(Vec3::Y);
                    let hit = |c: &CastInfo| PendingHit {
                        cast: c.clone(),
                        target: Some(e),
                        point: chest,
                        normal: -dir,
                        dir,
                        multi: false,
                        impact: false,
                        reacts: false,
                        expire: false,
                    };
                    if dead {
                        if burn > 0.0 {
                            hits.0.push(hit(&sear));
                            // Gold fire off the bones, as a heal burns them (life.rs).
                            queue.looks.push(LookCmd::Burst {
                                at: g.translation() + DVec3::Y,
                                up: Vec3::Y,
                                look: "radiance".into(),
                                role: Role::Impact,
                                scale: 0.8,
                                color: crate::life::LIFE,
                            });
                        }
                        if !steadfast {
                            hits.0.push(hit(&turn));
                        }
                    } else {
                        hits.0.push(hit(&shy));
                    }
                }
            }
        }
    }
}

/// Lights age, follow, shine and go out; their sparks circle; what hides near one is shown
/// (`MagicSet::Carriers`, after [`spawn_lights`]).
#[allow(clippy::type_complexity)]
pub fn run_lights(
    time: Res<Time>,
    mut lights: Query<
        (
            Entity,
            &mut SpellLight,
            &mut SpellPos,
            &mut Transform,
            &mut PointLight,
        ),
        Without<Spark>,
    >,
    mut sparks: Query<(Entity, &Spark, &mut Transform), Without<SpellLight>>,
    bodies: Query<(&GlobalTransform, Option<&SkeletonPose>), Without<SpellLight>>,
    mut veiled: Query<(Entity, &GlobalTransform, &mut Afflictions)>,
    mut now: Local<Vec<(Entity, DVec3, f32, f32, Option<Entity>)>>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    now.clear();
    for (e, mut l, mut sp, mut tf, mut light) in &mut lights {
        l.age += dt;
        let mut carried = None;
        match l.place {
            Place::Follows(o) => match bodies.get(o) {
                Ok((t, pose)) => {
                    // A veil puts its wearer's candle out (and is not undone by it).
                    if veiled.get(o).is_ok_and(|(_, _, a)| a.veiled > 0.0) {
                        l.put_out();
                    }
                    carried = Some(o);
                    let bob = (l.age * 1.3 + (l.seed % 7) as f32).sin() * 0.035;
                    let goal = shoulder(t, pose) + DVec3::Y * bob as f64;
                    let d = goal - sp.pos;
                    // (A blink or a door between two places: it comes along at once.)
                    sp.pos = if d.length_squared() > 36.0 {
                        goal
                    } else {
                        sp.pos + d * (1.0 - (-FOLLOW_RATE * dt).exp()) as f64
                    };
                }
                Err(_) => l.put_out(),
            },
            Place::On(b, off) => match bodies.get(b) {
                Ok((t, _)) => sp.pos = t.translation() + (t.rotation() * off).as_dvec3(),
                // Its body is gone: it hangs where it was.
                Err(_) => l.place = Place::At,
            },
            Place::At => {}
        }
        let shine = l.shine_now();
        l.shine = shine;
        let lm = l.lm * shine;
        // (In steps, so the renderer is not handed a new light every tick.)
        if (light.intensity_lm - lm).abs() >= 0.04 * light.intensity_lm.max(l.lm * 0.02) {
            light.intensity_lm = lm;
        }
        let size = l.kind.orb_m()
            * match l.kind {
                // The ball of day swells as its light falls away.
                LightKind::Daybreak => (0.35 + 0.65 * (l.age / l.secs).min(1.0)) * shine.sqrt(),
                _ => (0.35 + 0.65 * shine) * (1.0 + 0.06 * (l.age * 2.1).sin()),
            };
        let scale = Vec3::splat(if shine > 0.0 { size } else { 0.0 });
        if tf.scale != scale {
            tf.scale = scale;
        }
        now.push((e, sp.pos, shine, l.age, carried));
        if l.age >= l.secs {
            commands.entity(e).despawn();
        }
    }
    for (e, s, mut tf) in &mut sparks {
        let Some(&(_, at, shine, age, _)) = now.iter().find(|n| n.0 == s.light) else {
            commands.entity(e).despawn();
            continue;
        };
        let a = s.phase + age * s.speed;
        let r = s.radius * (0.85 + 0.15 * (age * 0.7 + s.phase).sin());
        tf.translation = at + ((s.u * a.cos() + s.v * a.sin()) * r).as_dvec3();
        tf.scale = Vec3::splat(s.size * shine);
    }
    if now.is_empty() {
        return;
    }
    let near = (SHOWS_M * SHOWS_M) as f64;
    for (e, g, mut a) in &mut veiled {
        if a.veiled <= 0.0 {
            continue;
        }
        let p = g.translation() + DVec3::Y;
        if now.iter().any(|&(_, at, shine, _, carried)| {
            shine > 0.5 && carried != Some(e) && at.distance_squared(p) < near
        }) {
            a.veiled = 0.0;
        }
    }
}

/// Every light goes (the hall's restart).
pub fn clear(world: &mut World) {
    let mut q = world.query_filtered::<Entity, Or<(With<SpellLight>, With<Spark>)>>();
    let gone: Vec<Entity> = q.iter(world).collect();
    for e in gone {
        if let Ok(ec) = world.get_entity_mut(e) {
            ec.despawn();
        }
    }
}

/// `magic.lights`: the lights spells have made.
pub fn register(app: &mut App) {
    app.register_component::<Lightshy>(
        "A body that shies from a sudden light (a game's beasts): a Daybreak makes it run.",
    )
    .register_component::<Deathly>(
        "A body that is dead and walks (a game's dead): daylight burns and turns it, healing \
         burns it.",
    );
    app.register_api(
        "magic.lights",
        "The lights spells have made: kind (Candle, Firefly, Daybreak), owner, where, lumens \
         now, seconds left, how far it finds what hides, and the body it is stuck on.",
        "{}",
        |world, _args| {
            let mut q = world.query::<(Entity, &SpellLight, &SpellPos)>();
            let lights: Vec<serde_json::Value> = q
                .iter(world)
                .map(|(e, l, sp)| {
                    serde_json::json!({
                        "id": e.to_bits(),
                        "kind": format!("{:?}", l.kind),
                        "owner": l.owner.map(|o| o.to_bits()),
                        "at": [sp.pos.x, sp.pos.y, sp.pos.z],
                        "lumens": l.lm * l.shine,
                        "left_s": l.left(),
                        "reach_m": l.reach_m,
                        "on": match l.place {
                            Place::On(b, _) => Some(b.to_bits()),
                            _ => None,
                        },
                    })
                })
                .collect();
            Ok(serde_json::json!({ "lights": lights }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(kind: LightKind, secs: f32) -> SpellLight {
        SpellLight {
            kind,
            owner: None,
            place: Place::At,
            lm: 100.0,
            age: 0.0,
            secs,
            fade: FADE_SECS.min(secs * 0.5),
            reach_m: kind.reach_m(),
            seed: 1,
            order: 1,
            shine: 0.0,
        }
    }

    #[test]
    fn a_candle_swells_on_burns_steady_and_fades_out() {
        let mut l = light(LightKind::Candle, CANDLE_SECS);
        assert_eq!(l.shine_now(), 0.0);
        // It kindles by doubling: a stop from full, it is half as bright.
        l.age = KINDLE_SECS * 0.5;
        assert!(l.shine_now() > 0.1 && l.shine_now() < 0.2, "slow at first");
        l.age = KINDLE_SECS * (1.0 - 1.0 / KINDLE_STOPS);
        assert!((l.shine_now() - 0.5).abs() < 0.02, "a stop from full");
        l.age = 60.0;
        assert_eq!(l.shine_now(), 1.0);
        assert!(!l.going_out());
        l.age = CANDLE_SECS - FADE_SECS * 0.5;
        assert!(l.going_out());
        assert!((l.shine_now() - 0.5).abs() < 0.01, "half way out");
        l.age = CANDLE_SECS;
        assert_eq!(l.shine_now(), 0.0);
    }

    #[test]
    fn a_light_put_out_fades_from_full_in_a_moment() {
        let mut l = light(LightKind::Firefly, FIREFLY_SECS);
        l.age = 20.0;
        l.put_out();
        assert_eq!(l.shine_now(), 1.0, "no jump as it is put out");
        assert!(l.going_out());
        assert!((l.left() - OUT_SECS).abs() < 1e-4);
        l.age += OUT_SECS * 0.5;
        assert!((l.shine_now() - 0.5).abs() < 0.01);
        // Putting it out again does not start the fade over.
        l.put_out();
        assert!(l.left() < OUT_SECS * 0.6);
    }

    #[test]
    fn a_daybreak_is_there_at_once_and_falls_away() {
        let mut l = light(LightKind::Daybreak, DAYBREAK_SECS);
        l.age = 0.06;
        assert_eq!(l.shine_now(), 1.0);
        l.age = 0.2;
        assert_eq!(l.shine_now(), 1.0);
        l.age = DAYBREAK_SECS * 0.57;
        let mid = l.shine_now();
        assert!(mid > 0.15 && mid < 0.4, "falls fast, {mid}");
        l.age = DAYBREAK_SECS;
        assert_eq!(l.shine_now(), 0.0);
    }

    #[test]
    fn a_light_finds_only_within_its_reach_and_while_it_is_bright() {
        let mut l = light(LightKind::Candle, CANDLE_SECS);
        l.shine = 1.0;
        let at = DVec3::new(0.0, 1.8, 0.0);
        assert!(l.finds(at, DVec3::new(3.0, 0.0, 0.0)));
        assert!(!l.finds(at, DVec3::new(5.0, 0.0, 0.0)));
        l.shine = 0.3;
        assert!(!l.finds(at, DVec3::new(1.0, 0.0, 0.0)));
    }

    #[test]
    fn each_cast_of_light_has_its_lumens_and_its_time() {
        assert_eq!(lumens(CastType::OnSelf), CANDLE_LM);
        assert_eq!(lumens(CastType::Bolt), FIREFLY_LM);
        assert_eq!(lumens(CastType::Lob), FIREFLY_LM);
        assert_eq!(lumens(CastType::Area), DAYBREAK_LM);
        assert_eq!(secs(CastType::OnSelf), CANDLE_SECS);
        assert_eq!(secs(CastType::Area), DAYBREAK_SECS);
        assert!(lumens(CastType::Bolt) > lumens(CastType::OnSelf));
        assert!(lumens(CastType::Area) > 10.0 * lumens(CastType::Bolt));
    }
}
