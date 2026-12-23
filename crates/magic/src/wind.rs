//! Wind (round 29, engine-design/magic/round-29-plan.md, research-wind.md): the air itself,
//! moved by will. Wind does little harm of its own. It carries: bodies, other magic, and the
//! caster.
//!
//! One effect (`wind`, Shaping) and the cast type makes it:
//!
//! * a cone: a **gust**, a hard blow of air. The cone itself is a force field like any push;
//!   this module adds what only wind does: the world's wind is written
//!   (`WindField::add_gust`, so grass, trees, cloth and smoke lean), and standing clouds of
//!   magic in the cone drift off downwind ([`Drift`]).
//! * on self: a **leap**. The caster is thrown up and along their look ([`leap_velocity`])
//!   and lands soft.
//! * an area: an **updraft**, a rising column that carries whoever steps in, and loose
//!   things.
//! * an aura: a **windride**. For its seconds the caster falls no faster than a walk and is
//!   carried along their look; in rising air they climb.
//! * a wall: a **wind wall**. Thrown spells turn aside at it, and whoever walks in is thrown
//!   back.
//! * a lob or a summon: a **cyclone** that walks where it was thrown, pulls bodies in, lifts
//!   and turns them and flings them when it ends. A spell thrown into it makes it that
//!   spell (Spellbreak's tornado): fire a fire whirl that burns what it holds and lights what
//!   it crosses, storm a whirl of lightning, frost a blizzard.
//!
//! Who moves whom. Magic cannot see a game's mover, so a body whose mover is its game's
//! carries [`WindRider`], and magic only tells it: [`Lofted`] (a launch) and [`Windborne`]
//! (how fast it may fall, how fast the air under it rises, how fast it is carried). Every
//! other creature magic moves itself, rooted, as a grip holds one (kinesis.rs), and lets go
//! as [`Tossed`]. Loose bodies get impulses.
//!
//! Rising air is rising air whoever made it: [`Windborne::lift_m_s`] is this module's
//! updrafts plus the wind field's own local rise, so a windrider climbs over a burning
//! haystack as over an Updraft (the fire module writes its heat into the same grid).

use std::f32::consts::TAU;

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{
    ApplyImpulse, BodyKind, CharacterController, PhysicsQueries, QueryFilter, RigidBody,
};
use engine_world::{
    DamageEvent, DamageKind, Factions, Gravity, IgniteRequest, Water, WaterDisturbance, WindField,
    WorldShift,
};
use serde::Serialize;

use crate::caster::{Living, Vitality};
use crate::looks::{LookCmd, Role};
use crate::runtime::{
    Allegiance, CastInfo, CreatureFilter, Field, FieldKind, HitQueue, MagicQueue, Missile,
    PendingHit, SpellPos, ground_below,
};
use crate::schools::Element;
use crate::status::Afflictions;
use crate::wind_art;

// ------------------------------------------------------------------------------ numbers

/// A leap's speed is this share of the spell's wind upward, and this share along the look.
pub const LEAP_UP: f32 = 0.74;
pub const LEAP_ALONG: f32 = 0.5;
/// A leap lands soft for this long after it (a fall past it is the caster's own affair).
pub const LEAP_SOFT_SECS: f32 = 8.0;
/// A windrider sinks this fast, m/s (a paraglider's 1.1 and a little), and is carried this
/// fast along their look.
pub const RIDE_SINK: f32 = 1.4;
pub const RIDE_DRIVE: f32 = 9.5;
/// A rider who flies into one of this module's columns is held in it while its air still
/// rises this fast under them, m/s, and goes on along their look from its top: a soaring bird
/// circling up a thermal. (At a rider's pace a column four metres across is crossed in half
/// a second, and gave two metres of height.)
pub const RIDE_CAUGHT: f32 = 2.0;
/// An updraft is this many radii high, and rises at this share of the spell's wind at its
/// heart.
pub const UPDRAFT_TALL: f32 = 5.0;
pub const UPDRAFT_RISE: f32 = 0.4;
/// The world's own rising air (a fire's heat in the wind field) carries a rider at this share
/// of its speed, once it rises faster than [`THERMAL_MIN`], m/s.
pub const THERMAL_SHARE: f32 = 0.8;
pub const THERMAL_MIN: f32 = 1.0;
/// A cyclone walks this fast, m/s, pulls from this many radii, holds this many bodies and
/// turns them at this rate, rad/s.
pub const CYCLONE_WALK: f32 = 2.2;
pub const CYCLONE_PULL_RADII: f32 = 2.6;
pub const CYCLONE_HOLDS: usize = 6;
pub const CYCLONE_TURN: f32 = 3.4;
/// What it has taken up ticks on what it holds this often, s.
pub const CYCLONE_TICK: f32 = 0.5;
/// A cyclone starts this far in front of its caster, m, and walks on from there.
pub const CYCLONE_OUT: f32 = 5.0;
/// A body it lets go flies off at this speed along its turning, m/s, and this fast upward.
pub const FLING_SPEED: f32 = 8.0;
pub const FLING_UP: f32 = 4.5;
/// A wind wall stands this high, m, and throws back whoever is within this of its plane.
pub const WALL_HIGH: f32 = 3.6;
pub const WALL_THICK: f32 = 0.8;
/// A body it threw back is left alone for this long, s.
pub const WALL_AGAIN: f32 = 0.7;
/// ...at this speed back and up, m/s, for a wind of [`WIND_PLAIN`] (magic flies the body: a
/// blow's impulse alone does not move a creature that walks by its own module's mover).
pub const WALL_THROW: f32 = 6.5;
pub const WALL_THROW_UP: f32 = 3.6;
/// A gust throws whoever stands in its cone this fast back and up at the hand, m/s, and
/// softer toward the cone's end.
pub const GUST_THROW: f32 = 11.5;
pub const GUST_THROW_UP: f32 = 4.2;
/// The wind a journeyman's spell blows, m/s: throws are scaled by the caster's wind over it.
pub const WIND_PLAIN: f32 = 17.0;
/// A gust blows for this long, s: its push is one blow, its wind a breath.
pub const GUST_SECS: f32 = 0.4;
/// A cloud sent off by a gust loses this share of its speed each second.
pub const DRIFT_FADE: f32 = 0.55;
/// A landing faster than this, m/s, hurts a body magic let fall: this much a m/s past it.
pub const FALL_SAFE: f32 = 7.0;
pub const FALL_HARM: f32 = 4.0;
/// The most a tossed body may fly, s (then it is simply let be).
pub const TOSS_SECS: f32 = 6.0;
/// A wind wall's look stands in pieces this wide, m.
pub const WALL_PIECE_M: f32 = 1.5;
/// A work that ended keeps its entity this long, s, while its dust thins out.
pub const FADE_SECS: f32 = 2.5;

// ------------------------------------------------------------------------------- shapes

/// What a wind spell's cast type makes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WindShape {
    Gust,
    Leap,
    Updraft,
    Ride,
    Wall,
    Cyclone,
}

impl WindShape {
    /// The shape a cast type gives a wind spell, if it gives one.
    pub fn of(cast: crate::design::CastType) -> Option<Self> {
        use crate::design::CastType as C;
        Some(match cast {
            C::Cone => Self::Gust,
            C::OnSelf => Self::Leap,
            C::Area => Self::Updraft,
            C::Aura => Self::Ride,
            C::Wall => Self::Wall,
            C::Lob | C::Summon => Self::Cyclone,
            _ => return None,
        })
    }

    /// The cast's usual carrier still flies (a gust's cone pushes like any push).
    pub fn keeps_carrier(self) -> bool {
        self == Self::Gust
    }
}

/// A wind spell let go (from `runtime::release`).
#[derive(Debug, Clone)]
pub struct NewWind {
    pub cast: CastInfo,
    pub shape: WindShape,
    pub hand: DVec3,
    pub body: DVec3,
    /// The way of the look, unit.
    pub dir: Vec3,
    pub aim: DVec3,
}

// ----------------------------------------------------------------------- what games read

/// This body's mover is its game's, and listens to magic's wind: [`Lofted`] and
/// [`Windborne`]. Magic never moves a body that carries it: a gust or a wall of wind that
/// throws it says so with a [`Lofted`].
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindRider;

/// A launch: add `velocity` to the body's own (world m/s) and let it leave the ground.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Lofted {
    pub who: Entity,
    pub velocity: Vec3,
}

/// In magic's air. A game's mover reads it each step: fall no faster than `sink_m_s`, rise
/// toward `lift_m_s` while it is above zero, and while `drive_m_s` is above zero be carried
/// that fast along the look. `soft`: a landing does no harm.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Windborne {
    pub sink_m_s: f32,
    pub drive_m_s: f32,
    /// How fast the air under the body rises now, m/s (kept by [`keep_windborne`]).
    pub lift_m_s: f32,
    pub soft: bool,
    /// Seconds of the spell left (the lift of a column the body stands in outlasts it).
    pub left_s: f32,
    /// Seconds a windride has left (0: not riding; the fall is not held).
    pub ride_s: f32,
    /// It has left the ground since the wind took it (kept by [`keep_windborne`], which
    /// says the landing).
    pub flown: bool,
}

impl Default for Windborne {
    fn default() -> Self {
        Self {
            sink_m_s: f32::INFINITY,
            drive_m_s: 0.0,
            lift_m_s: 0.0,
            soft: true,
            left_s: 0.0,
            ride_s: 0.0,
            flown: false,
        }
    }
}

impl Windborne {
    pub fn riding(&self) -> bool {
        self.ride_s > 0.0
    }
}

// ------------------------------------------------------------------------------- works

/// A rising column of air.
#[derive(Component, Debug, Clone)]
pub struct Updraft {
    pub cast: CastInfo,
    /// Its foot, on the ground.
    pub at: DVec3,
    pub radius: f32,
    pub height: f32,
    /// m/s at its heart.
    pub rise: f32,
    pub age: f32,
    pub duration: f32,
    /// It stands on water: spray goes up it, not dust.
    pub wet: bool,
}

impl Updraft {
    /// How fast the air rises at `p`, m/s (0 outside): full at the axis, half at the rim,
    /// fading over the top fifth.
    pub fn rise_at(&self, p: DVec3) -> f32 {
        let d = p - self.at;
        let h = d.y as f32;
        if h < -0.5 || h > self.height {
            return 0.0;
        }
        let r = (d.x * d.x + d.z * d.z).sqrt() as f32;
        if r > self.radius {
            return 0.0;
        }
        let across = 1.0 - 0.5 * (r / self.radius.max(0.1));
        let top = ((self.height - h) / (self.height * 0.2).max(0.1)).clamp(0.0, 1.0);
        let life = ((self.duration - self.age) / 0.6).clamp(0.0, 1.0);
        self.rise * across * top * life
    }
}

/// One body a cyclone holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub who: Entity,
    /// Round the axis, rad.
    pub angle: f32,
    /// Over the foot, m (it rises to its seat).
    pub height: f32,
}

/// A whirlwind walking the ground.
#[derive(Component, Debug, Clone)]
pub struct Cyclone {
    pub cast: CastInfo,
    /// Its foot.
    pub at: DVec3,
    pub to: DVec3,
    pub radius: f32,
    pub age: f32,
    pub duration: f32,
    pub held: Vec<Held>,
    /// The spell thrown into it, which it now is.
    pub element: Option<CastInfo>,
    /// Its foot is on water now: a waterspout.
    pub wet: bool,
    next_tick: f32,
    /// The look it wears (`wind_art`), changed when it takes an element up.
    look: &'static str,
}

impl Cyclone {
    /// How high a cyclone of this radius stands, m.
    pub fn height(&self) -> f32 {
        self.radius * 3.2
    }

    /// Where the `i`th held body rides: its distance from the axis and its height.
    pub fn seat(&self, i: usize) -> (f32, f32) {
        (
            self.radius * (0.45 + 0.1 * (i % 3) as f32),
            (1.5 + 0.75 * i as f32).min(self.height() * 0.7),
        )
    }

    /// The element it has taken up.
    pub fn element(&self) -> Option<Element> {
        self.element
            .as_ref()
            .and_then(|c| c.spell.weave.elements.first().copied())
    }

    /// The look of a cyclone that took `element` up: fire, storm and frost have their own.
    /// With none, over water (`wet`) it is a waterspout.
    pub fn look_of(element: Option<Element>, wet: bool) -> &'static str {
        match element {
            Some(Element::Fire) => wind_art::WHIRL_FIRE,
            Some(Element::Storm) => wind_art::WHIRL_STORM,
            Some(Element::Frost) => wind_art::WHIRL_FROST,
            _ if wet => wind_art::WHIRL_WET,
            _ => wind_art::WHIRL,
        }
    }
}

/// A curtain of air.
#[derive(Component, Debug, Clone)]
pub struct WindWall {
    pub cast: CastInfo,
    /// The middle of its foot.
    pub at: DVec3,
    /// Along it, unit and level.
    pub along: Vec3,
    pub half: f32,
    pub age: f32,
    pub duration: f32,
    /// Missiles it has turned, and bodies it threw back with the seconds until it may again.
    turned: Vec<Entity>,
    thrown: Vec<(Entity, f32)>,
    /// The pieces its look stands in.
    pieces: Vec<Entity>,
}

impl WindWall {
    /// Its face's normal, level.
    pub fn normal(&self) -> Vec3 {
        Vec3::new(-self.along.z, 0.0, self.along.x)
    }

    /// `p` against the wall: how far before its face (signed, m), and whether `p` is within
    /// its length and height.
    pub fn against(&self, p: DVec3) -> (f32, bool) {
        let d = (p - self.at).as_vec3();
        let within = d.dot(self.along).abs() <= self.half && d.y >= -0.5 && d.y <= WALL_HIGH + 0.5;
        (d.dot(self.normal()), within)
    }
}

/// A work that ended: its look has stopped, and its entity goes when the dust has thinned.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Fading(pub f32);

/// A gust's breath: the world's wind along its cone for a moment.
#[derive(Component, Debug, Clone)]
pub struct GustBreath {
    pub cast: CastInfo,
    pub from: DVec3,
    pub dir: Vec3,
    pub reach: f32,
    pub speed: f32,
    pub age: f32,
    /// It has thrown back who stood in it ([`carry_bodies`], once).
    pub thrown: bool,
}

/// A standing cloud of magic sent off by wind: its field moves at `vel` and slows.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Drift {
    pub vel: Vec3,
}

/// A creature magic let go of in the air: it flies an arc magic moves until it lands.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Tossed {
    pub vel: Vec3,
    pub age: f32,
    pub by: Option<Entity>,
    /// It lands unhurt (a leap of its own).
    pub soft: bool,
}

/// The air a windrider trails: an entity of its own that keeps to the rider and wears the
/// ride's look (the rider's own entity may be wearing another spell's). Its up is the way
/// the rider came, so the look's streaks stream off behind.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct RideWake {
    pub of: Entity,
}

/// On a creature the wind is carrying this step (lifted, turned in a funnel, thrown). A body
/// that walks by another module's mover is put back on the ground by it every step, so a
/// game hands such a body over while it wears this: magic keeps the mark up as long as it
/// moves the body, and it lapses [`ALOFT_KEEP`] after magic lets go.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Aloft {
    pub left_s: f32,
}

/// A soft landing: within this far of the ground (m) the air under a body that leapt holds
/// its fall to [`CUSHION_SINK`] m/s, which nobody's knees mind.
pub const CUSHION_M: f32 = 3.2;
pub const CUSHION_SINK: f32 = 3.5;

/// How long [`Aloft`] outlasts the last step the wind moved its body, s.
pub const ALOFT_KEEP: f32 = 0.12;
/// How far a body in a funnel leans back from upright, rad, and how fast one let go rights
/// itself, 1/s.
const FUNNEL_LEAN: f32 = 1.05;
const RIGHTING: f32 = 2.6;

// -------------------------------------------------------------------------------- rules

/// The velocity a leap gives, m/s, for a spell's wind and the caster's look: mostly up, the
/// rest along the look's level heading; a look upward trades some of the going for height.
pub fn leap_velocity(wind: f32, look: Vec3) -> Vec3 {
    let level = Vec3::new(look.x, 0.0, look.z).normalize_or_zero();
    let up = look.y.clamp(0.0, 1.0);
    Vec3::Y * wind * (LEAP_UP + 0.18 * up) + level * wind * LEAP_ALONG * (1.0 - 0.5 * up)
}

/// How high a launch of `v_up` m/s rises under `g`, m.
pub fn rise_of(v_up: f32, g: f32) -> f32 {
    v_up * v_up / (2.0 * g.max(0.1))
}

/// Does a body going from `s0` to `s1` (signed distances before a wall's face) cross it?
pub fn crosses(s0: f32, s1: f32) -> bool {
    (s0 > 0.0) != (s1 > 0.0) || s0.abs() < 0.05
}

/// A missile's velocity after a wind wall turned it: along the wall the way it leaned, and
/// up, at seven tenths of its speed.
pub fn turned_aside(vel: Vec3, along: Vec3, normal: Vec3) -> Vec3 {
    let speed = vel.length();
    let side = if vel.dot(along) >= 0.0 { along } else { -along };
    let back = -normal * vel.dot(normal).signum();
    (side * 0.75 + Vec3::Y * 0.55 + back * 0.15).normalize_or(Vec3::Y) * speed * 0.7
}

/// Is a standing field a cloud wind can move? Lasting, free of any body, and made of
/// something that hangs in air: steam, a plague's or blight's miasma, shadow.
pub fn is_cloud(f: &Field) -> bool {
    f.kind == FieldKind::Lasting
        && f.spent.is_none()
        && f.follow.is_none()
        && f.wall.is_none()
        && f.wave.is_none()
        && f.cone.is_none()
        && matches!(
            f.cast.spell.weave.key.as_str(),
            "steam" | "plague" | "blight" | "shadow"
        )
}

/// Is `p` in a gust's cone, for a thing `radius` wide? The cone opens at about 24 degrees
/// to a side from `from` along `dir`, `reach` long.
pub fn in_gust(from: DVec3, dir: Vec3, reach: f32, p: DVec3, radius: f32) -> bool {
    let d = (p - from).as_vec3();
    let along = d.dot(dir);
    if along < -radius || along > reach + radius {
        return false;
    }
    (d - dir * along).length() <= radius + along.max(0.0) * 0.45 + 1.0
}

/// The harm of landing at `speed` m/s.
pub fn fall_harm(speed: f32) -> f32 {
    (speed - FALL_SAFE).max(0.0) * FALL_HARM
}

fn level(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// The ground under `p`, and not the head of whoever stands there: a physics ray stops at a
/// creature's capsule, so bodies `skip` names are looked through. (A column whose foot sat
/// on its victim's head would rise over them and carry nobody.)
pub fn floor_below(
    queries: &PhysicsQueries,
    p: DVec3,
    mut filter: QueryFilter,
    skip: impl Fn(Entity) -> bool,
) -> DVec3 {
    for _ in 0..6 {
        match queries.raycast(p + DVec3::Y * 2.0, Vec3::NEG_Y, 30.0, &filter) {
            Some(h) if skip(h.entity) => filter.exclude.push(h.entity),
            Some(h) => return h.point,
            None => break,
        }
    }
    p
}

/// Water under this deep is a puddle: a work of wind stands on the ground in it, m.
const WADE_M: f32 = 0.3;
/// A work over water pushes the surface this often, s.
const RIPPLE_EVERY: f32 = 0.3;

/// The water's surface over `p`, where `p` is under it and the water is more than a puddle:
/// a work of wind stands on the water, not on the bed under it.
pub fn on_water(water: Option<&Water>, p: DVec3) -> Option<DVec3> {
    let w = water?.sample(p)?;
    (w.depth >= WADE_M && w.surface_height > p.y + 0.05)
        .then(|| DVec3::new(p.x, w.surface_height, p.z))
}

/// Where a work of wind stands over `p`: the ground (looking through creatures), or the
/// water over it; and whether that is water.
pub fn footing(
    queries: &PhysicsQueries,
    water: Option<&Water>,
    p: DVec3,
    filter: QueryFilter,
    skip: impl Fn(Entity) -> bool,
) -> (DVec3, bool) {
    let ground = floor_below(queries, p, filter, skip);
    match on_water(water, ground) {
        Some(surface) => (surface, true),
        None => (ground, false),
    }
}

// ------------------------------------------------------------------------------ spawning

/// Wind spells let go this step become their works.
#[allow(clippy::too_many_arguments)]
pub fn spawn_winds(
    mut queue: ResMut<MagicQueue>,
    queries: Res<PhysicsQueries>,
    gravity: Res<Gravity>,
    water: Option<Res<Water>>,
    mut wind: Option<ResMut<WindField>>,
    mut riders: Query<&mut Windborne>,
    movers: Query<(), With<WindRider>>,
    creatures: Query<(), CreatureFilter>,
    mut lofted: MessageWriter<Lofted>,
    mut commands: Commands,
) {
    let stand = |p: DVec3, filter: &QueryFilter| {
        footing(&queries, water.as_deref(), p, filter.clone(), |e| {
            creatures.contains(e)
        })
    };
    let floor = |p: DVec3, filter: &QueryFilter| stand(p, filter).0;
    for w in std::mem::take(&mut queue.winds) {
        let spell = w.cast.spell.clone();
        let c = &spell.carrier;
        let strength = spell.payload.wind * w.cast.scale;
        let exclude = w
            .cast
            .caster
            .map(QueryFilter::excluding)
            .unwrap_or_default();
        match w.shape {
            WindShape::Gust => {
                let dir = w.dir.normalize_or(Vec3::NEG_Z);
                commands.spawn((
                    Name::new("Gust"),
                    Transform::from_translation(w.hand),
                    GustBreath {
                        cast: w.cast.clone(),
                        from: w.hand,
                        dir,
                        reach: c.range.max(4.0),
                        speed: strength,
                        age: 0.0,
                        thrown: false,
                    },
                ));
                queue.looks.push(LookCmd::Effect {
                    name: "wind.gust",
                    at: w.hand,
                    up: dir,
                    scale: (c.range / 8.0).clamp(0.6, 2.5),
                });
                // The ground under a level gust shows where it went: dust torn off it and
                // streaming away, at three places along the cone.
                let along = level(dir);
                if along.length() > 0.7 {
                    let along = along.normalize();
                    for k in [0.2_f32, 0.45, 0.7] {
                        let (p, wet) =
                            stand(w.hand + (along * c.range.max(4.0) * k).as_dvec3(), &exclude);
                        if !wet && (w.hand.y - p.y).abs() < 3.0 {
                            queue.looks.push(LookCmd::Effect {
                                name: "wind.sweep",
                                at: p + DVec3::Y * 0.2,
                                up: along,
                                scale: 0.8 + k,
                            });
                        }
                    }
                }
            }
            WindShape::Leap => {
                let Some(me) = w.cast.caster else { continue };
                let v = leap_velocity(strength, w.dir);
                if movers.contains(me) {
                    // Its game moves it: told the launch, and that it lands soft.
                    lofted.write(Lofted {
                        who: me,
                        velocity: v,
                    });
                    match riders.get_mut(me) {
                        Ok(mut r) => {
                            r.soft = true;
                            r.left_s = r.left_s.max(LEAP_SOFT_SECS);
                        }
                        Err(_) => {
                            commands.entity(me).insert(Windborne {
                                left_s: LEAP_SOFT_SECS,
                                ..Default::default()
                            });
                        }
                    }
                } else {
                    // Anyone else magic carries through the arc itself.
                    commands.entity(me).insert(Tossed {
                        vel: v,
                        age: 0.0,
                        by: None,
                        soft: true,
                    });
                }
                let feet = ground_below(&queries, w.body, &exclude);
                if let Some(wind) = wind.as_deref_mut() {
                    wind.add_gust(feet + DVec3::Y * 0.5, 7.0, strength * 0.8, None);
                }
                queue.looks.push(LookCmd::Effect {
                    name: "wind.leap",
                    at: feet,
                    up: Vec3::Y,
                    scale: (rise_of(v.y, gravity.at(feet).length()) / 6.0).clamp(0.6, 2.0),
                });
            }
            WindShape::Ride => {
                let Some(me) = w.cast.caster else { continue };
                let secs = c.duration.max(4.0);
                match riders.get_mut(me) {
                    Ok(mut r) => {
                        r.sink_m_s = RIDE_SINK;
                        r.drive_m_s = RIDE_DRIVE;
                        r.soft = true;
                        r.left_s = r.left_s.max(secs);
                        r.ride_s = secs;
                    }
                    Err(_) => {
                        commands.entity(me).insert(Windborne {
                            sink_m_s: RIDE_SINK,
                            drive_m_s: RIDE_DRIVE,
                            left_s: secs,
                            ride_s: secs,
                            ..Default::default()
                        });
                    }
                }
                queue.looks.push(LookCmd::Effect {
                    name: "wind.ride",
                    at: w.body + DVec3::Y,
                    up: Vec3::Y,
                    scale: 1.0,
                });
            }
            WindShape::Updraft => {
                let (at, wet) = stand(w.aim + DVec3::Y * 0.5, &exclude);
                let radius = c.radius.max(1.6);
                let id = commands
                    .spawn((
                        Name::new("Updraft"),
                        Transform::from_translation(at),
                        SpellPos {
                            pos: at,
                            up: Vec3::Y,
                        },
                        Updraft {
                            cast: w.cast.clone(),
                            at,
                            radius,
                            height: radius * UPDRAFT_TALL,
                            rise: strength * UPDRAFT_RISE,
                            age: 0.0,
                            duration: c.duration.max(4.0),
                            wet,
                        },
                    ))
                    .id();
                let look = if wet {
                    wind_art::UPDRAFT_WET
                } else {
                    wind_art::UPDRAFT
                };
                queue.looks.push(worn(id, look, radius / 2.0));
            }
            WindShape::Wall => {
                let at = floor(w.aim + DVec3::Y * 0.5, &exclude);
                let facing = level(w.dir).normalize_or(Vec3::NEG_Z);
                let along = Vec3::new(-facing.z, 0.0, facing.x);
                let half = (c.radius * 2.5).clamp(2.5, 9.0);
                // Its look stands along it in pieces, each on the ground under it.
                let n = ((half * 2.0 / WALL_PIECE_M).round() as usize).max(2);
                let mut pieces = Vec::with_capacity(n);
                for i in 0..n {
                    let k = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                    let p = floor(
                        at + (along * half * k).as_dvec3() + DVec3::Y * 0.5,
                        &exclude,
                    );
                    let id = commands
                        .spawn((
                            Name::new("Wind wall piece"),
                            // Lying along the wall: its look is a sheet along this axis.
                            Transform::from_translation(p)
                                .with_rotation(Quat::from_rotation_arc(Vec3::Y, along)),
                            SpellPos { pos: p, up: along },
                        ))
                        .id();
                    queue.looks.push(LookCmd::Attach {
                        entity: id,
                        look: wind_art::WALL.into(),
                        role: Role::Wall,
                        scale: 1.0,
                        color: wind_art::AIR,
                        power_j: 0.0,
                    });
                    pieces.push(id);
                }
                commands.spawn((
                    Name::new("Wind wall"),
                    Transform::from_translation(at),
                    WindWall {
                        cast: w.cast.clone(),
                        at,
                        along,
                        half,
                        age: 0.0,
                        duration: c.duration.max(4.0),
                        turned: Vec::new(),
                        thrown: Vec::new(),
                        pieces,
                    },
                ));
            }
            WindShape::Cyclone => {
                let facing = level(w.dir).normalize_or(Vec3::NEG_Z);
                // It starts well clear of its caster and never comes back toward them: a
                // look that stopped on a body three metres off put a funnel at the
                // caster's feet, and a fire bolt into it burnt them to death.
                let (from, wet) = stand(
                    w.body + (facing * CYCLONE_OUT).as_dvec3() + DVec3::Y * 0.5,
                    &exclude,
                );
                let near = level((w.aim - w.body).as_vec3()).length() < CYCLONE_OUT + 1.0;
                let to = if near {
                    from
                } else {
                    floor(w.aim + DVec3::Y * 0.5, &exclude)
                };
                let radius = c.radius.max(1.8);
                // Wind woven with an element is that whirl from the start.
                let element = (!spell.weave.elements.is_empty()).then(|| w.cast.clone());
                let look = Cyclone::look_of(spell.weave.elements.first().copied(), wet);
                let id = commands
                    .spawn((
                        Name::new("Cyclone"),
                        Transform::from_translation(from),
                        SpellPos {
                            pos: from,
                            up: Vec3::Y,
                        },
                        Cyclone {
                            cast: w.cast.clone(),
                            at: from,
                            to,
                            radius,
                            age: 0.0,
                            duration: c.duration.max(4.0),
                            held: Vec::new(),
                            element,
                            wet,
                            next_tick: CYCLONE_TICK,
                            look,
                        },
                    ))
                    .id();
                queue.looks.push(worn(id, look, radius / 2.0));
            }
        }
    }
}

/// The look a work of wind wears, on its own entity.
fn worn(entity: Entity, look: &'static str, scale: f32) -> LookCmd {
    LookCmd::Attach {
        entity,
        look: look.into(),
        role: Role::Field,
        scale: scale.clamp(0.5, 4.0),
        color: wind_art::AIR,
        power_j: 0.0,
    }
}

// --------------------------------------------------------------------- moving bodies

/// The winds that move bodies, in the step's Gameplay part (a body moved after the physics
/// step is put back by its write-back; kinesis.rs): updrafts and cyclones carry creatures
/// and shove loose things, wind walls throw back, tossed bodies fly and land.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn carry_bodies(
    time: Res<Time>,
    queries: Res<PhysicsQueries>,
    gravity: Res<Gravity>,
    water: Option<Res<Water>>,
    factions: Option<Res<Factions>>,
    mut updrafts: Query<&mut Updraft>,
    mut cyclones: Query<(Entity, &mut Cyclone, &mut SpellPos)>,
    mut walls: Query<&mut WindWall>,
    mut gusts: Query<&mut GustBreath>,
    mut creatures: Query<
        (
            Entity,
            &mut Transform,
            Allegiance,
            (Option<&Vitality>, Option<&Living>),
            Has<WindRider>,
            Option<&mut Afflictions>,
            Option<&mut Tossed>,
        ),
        CreatureFilter,
    >,
    loose: Query<(Entity, &GlobalTransform, &RigidBody), Without<CharacterController>>,
    (mut impulses, mut damage, mut lofted): (
        MessageWriter<ApplyImpulse>,
        MessageWriter<DamageEvent>,
        MessageWriter<Lofted>,
    ),
    mut queue: ResMut<MagicQueue>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let factions = factions.as_deref();

    // ---- tossed bodies fly and land
    // What stops a flying body is the world, not another creature: two bandits one behind
    // the other were thrown by one gust, and the front one dropped where it stood because
    // the one behind was "a wall in the way". Nor does a body land on another's head.
    let past_bodies = QueryFilter {
        exclude: creatures.iter().map(|c| c.0).collect(),
        ..Default::default()
    };
    for (e, mut tf, _, health, _, aff, tossed) in &mut creatures {
        let Some(mut t) = tossed else { continue };
        // A body another module keeps that died in the air: what is seen of it is that
        // module's to drop (a limp body). This is only where it lies, straight down.
        let dead = health.1.is_some_and(|l| l.down);
        if dead {
            t.vel.x = 0.0;
            t.vel.z = 0.0;
        }
        t.age += dt;
        let feet = tf.translation;
        t.vel += gravity.at(feet) * dt;
        let step = t.vel * dt;
        let filter = &past_bodies;
        root(e, aff, &mut queue);
        aloft(e, &mut commands);
        // It comes round to its feet as it flies.
        let standing = upright(tf.rotation);
        if !dead {
            tf.rotation = tf.rotation.slerp(standing, (RIGHTING * dt).min(1.0));
        }
        // A wall in the way ends the going: it drops from there.
        let going = level(step);
        let far = going.length();
        if far > 1.0e-4
            && queries
                .raycast(feet + DVec3::Y * 0.9, going / far, far + 0.45, filter)
                .is_some()
        {
            t.vel.x = 0.0;
            t.vel.z = 0.0;
        } else {
            tf.translation += going.as_dvec3();
        }
        // The ground under it, once it comes down: found from above the feet, so a fast or
        // a flat fall cannot pass through it.
        let fall = (-step.y).max(0.0);
        let ground = (t.vel.y <= 0.0)
            .then(|| queries.raycast(feet + DVec3::Y * 1.2, Vec3::NEG_Y, 1.25 + fall, filter))
            .flatten();
        match ground {
            Some(h) => {
                tf.translation.y = h.point.y;
                if !dead {
                    tf.rotation = standing;
                }
                let harm = fall_harm(t.vel.length());
                if harm > 0.0 && !t.soft && !dead {
                    damage.write(DamageEvent {
                        target: e,
                        amount: harm,
                        kind: DamageKind::Fall,
                        point: h.point,
                        impulse: Vec3::ZERO,
                        source: t.by,
                    });
                }
                queue.looks.push(LookCmd::Effect {
                    name: "wind.land",
                    at: h.point,
                    up: h.normal,
                    scale: 1.0,
                });
                commands.entity(e).remove::<Tossed>();
            }
            None if t.age > TOSS_SECS => {
                commands.entity(e).remove::<Tossed>();
            }
            None => tf.translation.y += f64::from(step.y),
        }
    }

    // ---- updrafts
    for mut u in &mut updrafts {
        u.age += dt;
        let ending = u.age >= u.duration;
        for (e, mut tf, side, vit, rider, aff, tossed) in &mut creatures {
            if rider || tossed.is_some() || down(vit) {
                continue;
            }
            // A friend is steadied, not carried off: only a rider chooses to go up.
            if u.cast.friend(e, side.caster, side.faction, factions) {
                continue;
            }
            let p = tf.translation + DVec3::Y * 0.9;
            let rise = u.rise_at(p);
            if rise <= 0.2 && !(ending && (p - u.at).y > 1.5 && near_axis(&u, p)) {
                continue;
            }
            if ending {
                commands.entity(e).insert(Tossed {
                    vel: Vec3::ZERO,
                    age: 0.0,
                    by: u.cast.caster,
                    soft: false,
                });
                continue;
            }
            root(e, aff, &mut queue);
            aloft(e, &mut commands);
            // Up the column to a little under its top, and there it bobs.
            let top = u.at.y + f64::from(u.height * 0.8);
            let want = if tf.translation.y < top { rise } else { 0.0 };
            tf.translation.y += f64::from(want * dt);
        }
        for (e, gt, body) in &loose {
            if body.kind != BodyKind::Dynamic {
                continue;
            }
            let p = gt.translation();
            let rise = u.rise_at(p);
            if rise <= 0.2 {
                continue;
            }
            let mass = body.mass_kg.unwrap_or(40.0).max(1.0);
            let g = gravity.at(p).length().max(1.0);
            impulses.write(ApplyImpulse {
                entity: e,
                impulse: Vec3::Y * mass * (g + rise * 1.5) * dt,
                at: None,
                angular: Vec3::ZERO,
            });
        }
    }

    // ---- cyclones
    for (ce, mut cy, mut pos) in &mut cyclones {
        cy.age += dt;
        // It walks to where it was thrown, over the ground.
        let gap = level((cy.to - cy.at).as_vec3());
        let reach = gap.length();
        if reach > 0.2 {
            let step = gap / reach * (CYCLONE_WALK * dt).min(reach);
            let next = cy.at + step.as_dvec3();
            (cy.at, cy.wet) = footing(
                &queries,
                water.as_deref(),
                next + DVec3::Y * 0.5,
                QueryFilter::default(),
                |e| creatures.contains(e),
            );
            pos.pos = cy.at;
        }
        let ending = cy.age >= cy.duration;
        let pull = cy.radius * CYCLONE_PULL_RADII;
        // Take up who is in reach, while there is room.
        for (e, tf, side, vit, rider, _, tossed) in &mut creatures {
            if cy.held.len() >= CYCLONE_HOLDS {
                break;
            }
            if ending
                || rider
                || tossed.is_some()
                || down(vit)
                || cy.held.iter().any(|h| h.who == e)
                || Some(e) == cy.cast.caster
                || cy.cast.friend(e, side.caster, side.faction, factions)
            {
                continue;
            }
            let d = level((tf.translation - cy.at).as_vec3());
            if d.length() <= pull && (tf.translation.y - cy.at.y).abs() < f64::from(cy.height()) {
                let angle = d.z.atan2(d.x);
                let height = (tf.translation.y - cy.at.y).max(0.0) as f32;
                cy.held.push(Held {
                    who: e,
                    angle,
                    height,
                });
            }
        }
        // Turn what it holds; let go at the end.
        let at = cy.at;
        let radius = cy.radius;
        let by = cy.cast.caster;
        cy.held.retain_mut(|h| {
            let Ok((e, _, _, vit, _, aff, _)) = creatures.get_mut(h.who) else {
                return false;
            };
            if down(vit) {
                // Dead in the funnel: let go, and it comes down where it is.
                commands.entity(e).insert(Tossed {
                    vel: Vec3::ZERO,
                    age: 0.0,
                    by,
                    soft: true,
                });
                return false;
            }
            h.angle = (h.angle + CYCLONE_TURN * dt) % TAU;
            if ending {
                let out = Vec3::new(h.angle.cos(), 0.0, h.angle.sin());
                let tangent = Vec3::new(-out.z, 0.0, out.x);
                commands.entity(e).insert(Tossed {
                    vel: tangent * FLING_SPEED + out * 2.5 + Vec3::Y * FLING_UP,
                    age: 0.0,
                    by,
                    soft: false,
                });
                return false;
            }
            root(e, aff, &mut queue);
            aloft(e, &mut commands);
            true
        });
        // (Seats by place in the list: a body's seat changes as others are let go.)
        for i in 0..cy.held.len() {
            let (seat_r, seat_h) = cy.seat(i);
            let h = &mut cy.held[i];
            h.height += (seat_h - h.height).clamp(-3.0 * dt, 2.2 * dt);
            let Ok((_, mut tf, ..)) = creatures.get_mut(h.who) else {
                continue;
            };
            let want = at
                + DVec3::new(
                    f64::from(h.angle.cos() * seat_r),
                    f64::from(h.height),
                    f64::from(h.angle.sin() * seat_r),
                );
            // It is drawn in over a moment, not snatched.
            let gap = (want - tf.translation).as_vec3();
            let step = gap.clamp_length_max(14.0 * dt);
            tf.translation += step.as_dvec3();
            // Feet out and leaning back, face to the way it is carried: nobody stands in a
            // funnel.
            let (sin, cos) = h.angle.sin_cos();
            let tangent = Vec3::new(-sin, 0.0, cos);
            let lean = FUNNEL_LEAN * (h.height / seat_h.max(0.5)).clamp(0.0, 1.0);
            let carried =
                Quat::from_rotation_y((-tangent.x).atan2(-tangent.z)) * Quat::from_rotation_x(lean);
            tf.rotation = tf.rotation.slerp(carried, (4.0 * dt).min(1.0));
        }
        // Loose things in reach are swept round and up.
        for (e, gt, body) in &loose {
            if body.kind != BodyKind::Dynamic {
                continue;
            }
            let d = (gt.translation() - at).as_vec3();
            let flat = level(d);
            let r = flat.length();
            if r > pull || d.y < -1.0 || d.y > cy.height() {
                continue;
            }
            let mass = body.mass_kg.unwrap_or(40.0).max(1.0);
            let out = flat.normalize_or(Vec3::X);
            let tangent = Vec3::new(-out.z, 0.0, out.x);
            let g = gravity.at(gt.translation()).length().max(1.0);
            let near = 1.0 - (r / pull).clamp(0.0, 1.0);
            impulses.write(ApplyImpulse {
                entity: e,
                impulse: (tangent * 9.0 - out * 6.0 + Vec3::Y * (g * 0.9 + 4.0 * near)) * mass * dt,
                at: None,
                // (No spin of magic's own: a limp body's parts are loose things too, and a
                // turn forced on each of them every step tears it.)
                angular: Vec3::ZERO,
            });
        }
        if ending {
            queue.looks.push(LookCmd::Effect {
                name: "wind.burst",
                at: at + DVec3::Y * 1.5,
                up: Vec3::Y,
                scale: (radius / 2.0).clamp(0.6, 2.5),
            });
            queue.looks.push(LookCmd::Stop { entity: ce });
            commands
                .entity(ce)
                .remove::<Cyclone>()
                .insert(Fading(FADE_SECS));
        }
    }

    // ---- wind walls throw back who walks in
    for mut w in &mut walls {
        for t in &mut w.thrown {
            t.1 -= dt;
        }
        w.thrown.retain(|t| t.1 > 0.0);
        let n = w.normal();
        for (e, tf, side, vit, rider, _, tossed) in &mut creatures {
            if tossed.is_some()
                || down(vit)
                || w.thrown.iter().any(|t| t.0 == e)
                || w.cast.friend(e, side.caster, side.faction, factions)
            {
                continue;
            }
            // (A rider's origin is its middle already.)
            let chest = if rider { 0.0 } else { 0.9 };
            let (s, within) = w.against(tf.translation + DVec3::Y * chest);
            if !within || s.abs() > WALL_THICK {
                continue;
            }
            let back = if s >= 0.0 { n } else { -n };
            let hard = hardness(w.cast.spell.payload.wind * w.cast.scale);
            damage.write(DamageEvent {
                target: e,
                amount: w.cast.spell.payload.damage.max(1.0),
                kind: DamageKind::Blunt,
                point: tf.translation + DVec3::Y * 1.1,
                impulse: Vec3::ZERO,
                source: w.cast.caster,
            });
            let vel = level(back).normalize_or_zero() * WALL_THROW * hard + Vec3::Y * WALL_THROW_UP;
            if rider {
                // Its game moves it: told the throw.
                lofted.write(Lofted {
                    who: e,
                    velocity: vel,
                });
            } else {
                commands.entity(e).insert(Tossed {
                    vel,
                    age: 0.0,
                    by: w.cast.caster,
                    soft: false,
                });
            }
            w.thrown.push((e, WALL_AGAIN));
        }
    }

    // ---- a gust throws back whoever stands in it, once
    let held: Vec<Entity> = cyclones
        .iter()
        .flat_map(|(_, c, _)| c.held.iter().map(|h| h.who))
        .collect();
    for mut g in &mut gusts {
        if std::mem::replace(&mut g.thrown, true) {
            continue;
        }
        let way = level(g.dir).normalize_or_zero();
        let hard = hardness(g.speed);
        for (e, tf, side, vit, rider, _, tossed) in &mut creatures {
            if tossed.is_some()
                || down(vit)
                || held.contains(&e)
                || g.cast.friend(e, side.caster, side.faction, factions)
            {
                continue;
            }
            // (A rider's origin is its middle already.)
            let p = tf.translation + DVec3::Y * if rider { 0.0 } else { 0.9 };
            if !in_gust(g.from, g.dir, g.reach, p, 0.4) {
                continue;
            }
            // Hardest at the hand, softer toward the cone's end.
            let along = ((p - g.from).as_vec3().dot(g.dir) / g.reach.max(0.1)).clamp(0.0, 1.0);
            let near = 1.0 - 0.4 * along;
            let vel = way * GUST_THROW * hard * near + Vec3::Y * GUST_THROW_UP * near.max(0.7);
            if rider {
                // Its game moves it: told the throw, as a leap is.
                lofted.write(Lofted {
                    who: e,
                    velocity: vel,
                });
                continue;
            }
            commands.entity(e).insert(Tossed {
                vel,
                age: 0.0,
                by: g.cast.caster,
                soft: false,
            });
        }
    }
}

/// How hard a wind of `strength` m/s throws, against a journeyman's.
fn hardness(strength: f32) -> f32 {
    (strength / WIND_PLAIN).clamp(0.6, 1.5)
}

/// A rotation with its lean taken out: the same heading, standing.
pub fn upright(q: Quat) -> Quat {
    let f = level(q * Vec3::NEG_Z);
    if f.length_squared() < 1.0e-6 {
        return Quat::IDENTITY;
    }
    Quat::from_rotation_y((-f.x).atan2(-f.z))
}

fn aloft(e: Entity, commands: &mut Commands) {
    commands.entity(e).try_insert(Aloft { left_s: ALOFT_KEEP });
}

/// The marks of bodies the wind no longer moves lapse (before the winds move bodies, which
/// renews the marks of those they still carry).
pub fn settle_aloft(time: Res<Time>, mut q: Query<(Entity, &mut Aloft)>, mut commands: Commands) {
    let dt = time.delta_secs();
    for (e, mut a) in &mut q {
        a.left_s -= dt;
        if a.left_s <= 0.0 {
            commands.entity(e).try_remove::<Aloft>();
        }
    }
}

/// Dead or out cold, by magic's own health or by its own module's.
fn down(health: (Option<&Vitality>, Option<&Living>)) -> bool {
    health.0.is_some_and(|v| v.down()) || health.1.is_some_and(|l| l.down)
}

fn near_axis(u: &Updraft, p: DVec3) -> bool {
    let d = p - u.at;
    ((d.x * d.x + d.z * d.z).sqrt() as f32) <= u.radius
}

/// Held by magic: it cannot walk off (as a grip holds a creature).
fn root(e: Entity, aff: Option<Mut<Afflictions>>, queue: &mut MagicQueue) {
    match aff {
        Some(mut a) => a.rooted = a.rooted.max(crate::status::CARRIED_SECS),
        None => {
            let mut a = Afflictions::default();
            a.rooted = crate::status::CARRIED_SECS;
            queue.afflict.push((e, a));
        }
    }
}

// ------------------------------------------------------------------ air and other magic

/// The winds' work on the air and on other magic, after the step's physics: the world's wind
/// is written, standing clouds drift, missiles turn at wind walls, cyclones take up what is
/// thrown into them and tick it on what they hold, and every work is drawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn blow_winds(
    time: Res<Time>,
    mut wind: Option<ResMut<WindField>>,
    mut gusts: Query<(Entity, &mut GustBreath)>,
    updrafts: Query<(Entity, &Updraft)>,
    mut cyclones: Query<(Entity, &mut Cyclone)>,
    mut walls: Query<(Entity, &mut WindWall)>,
    mut fading: Query<(Entity, &mut Fading)>,
    mut missiles: Query<(Entity, &mut Missile, &SpellPos)>,
    mut fields: Query<(Entity, &mut Field, &mut SpellPos, Option<&mut Drift>), Without<Missile>>,
    creatures: Query<&GlobalTransform, CreatureFilter>,
    mut ignite: MessageWriter<IgniteRequest>,
    mut ripples: MessageWriter<WaterDisturbance>,
    mut hits: ResMut<HitQueue>,
    mut queue: ResMut<MagicQueue>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    // The grid forgets at 1.5 a second (engine_world), so a steady wind is fed that fast.
    let feed = 1.5 * dt;
    // A work over water draws the surface up under it, and the water shows it.
    let mut ripple = |age: f32, at: DVec3, radius: f32, source: Entity| {
        if (age / RIPPLE_EVERY).floor() != ((age - dt) / RIPPLE_EVERY).floor() {
            ripples.write(WaterDisturbance {
                position: at,
                velocity: Vec3::Y * 2.5,
                radius: radius * 0.7,
                mass_kg: 60.0,
                source: Some(source),
            });
        }
    };

    // ---- gusts: a breath along the cone, and clouds in it sent off
    for (e, mut g) in &mut gusts {
        g.age += dt;
        if let Some(wind) = wind.as_deref_mut() {
            for k in 1..=3 {
                let at = g.from + (g.dir * g.reach * k as f32 / 3.5).as_dvec3();
                wind.add_gust(at, g.reach * 0.45, g.speed * feed * 2.0, Some(g.dir));
            }
        }
        if g.age <= dt * 1.5 {
            for (fe, mut f, pos, drift) in &mut fields {
                if !is_cloud(&f) || !in_gust(g.from, g.dir, g.reach, pos.pos, f.radius) {
                    continue;
                }
                // The wind is its caster's, and so is what it carries: the cloud spares
                // them and theirs from now on, and not whoever made it.
                f.cast.caster = g.cast.caster;
                f.cast.side = g.cast.side;
                f.cast.faction = g.cast.faction;
                let vel = level(g.dir).normalize_or_zero() * (g.speed * 0.3).min(8.0);
                match drift {
                    Some(mut dr) => dr.vel = vel,
                    None => {
                        commands.entity(fe).insert(Drift { vel });
                    }
                }
            }
        }
        if g.age >= GUST_SECS {
            commands.entity(e).despawn();
        }
    }

    // ---- clouds drift and slow
    for (fe, _, mut pos, drift) in &mut fields {
        let Some(mut dr) = drift else { continue };
        pos.pos += (dr.vel * dt).as_dvec3();
        dr.vel *= (-DRIFT_FADE * dt).exp();
        if dr.vel.length() < 0.15 {
            commands.entity(fe).remove::<Drift>();
        }
    }

    // ---- works that ended go once their dust has thinned
    for (e, mut f) in &mut fading {
        f.0 -= dt;
        if f.0 <= 0.0 {
            commands.entity(e).despawn();
        }
    }

    // ---- updrafts: rising air in the world's wind
    for (e, u) in &updrafts {
        if u.age >= u.duration {
            queue.looks.push(LookCmd::Stop { entity: e });
            commands
                .entity(e)
                .remove::<Updraft>()
                .insert(Fading(FADE_SECS));
            continue;
        }
        if u.wet {
            ripple(u.age, u.at, u.radius, e);
        }
        if let Some(wind) = wind.as_deref_mut() {
            let mut h = 2.0;
            while h < u.height {
                wind.add_gust(
                    u.at + DVec3::Y * f64::from(h),
                    u.radius.max(4.0),
                    u.rise * feed,
                    Some(Vec3::Y),
                );
                h += 4.0;
            }
        }
    }

    // ---- wind walls: thrown spells turn aside
    for (e, mut w) in &mut walls {
        w.age += dt;
        if w.age >= w.duration {
            for &piece in &w.pieces {
                queue.looks.push(LookCmd::Stop { entity: piece });
                commands.entity(piece).insert(Fading(FADE_SECS));
            }
            commands.entity(e).despawn();
            continue;
        }
        let (along, n) = (w.along, w.normal());
        for (me, mut m, pos) in &mut missiles {
            if m.spent.is_some() || m.orbit.is_some() || w.turned.contains(&me) {
                continue;
            }
            if m.cast.caster == w.cast.caster || m.cast.side == w.cast.side {
                continue;
            }
            let (s0, within) = w.against(pos.pos);
            let s1 = s0 + m.vel.dot(n) * dt;
            if within && crosses(s0, s1) {
                m.vel = turned_aside(m.vel, along, n);
                m.target = None;
                w.turned.push(me);
                queue.looks.push(LookCmd::Effect {
                    name: "wind.turn",
                    at: pos.pos,
                    up: m.vel.normalize_or(Vec3::Y),
                    scale: 1.0,
                });
            }
        }
        if let Some(wind) = wind.as_deref_mut() {
            wind.add_gust(
                w.at + DVec3::Y * 1.5,
                w.half.max(4.0),
                w.cast.spell.payload.wind * 0.3 * feed,
                Some(Vec3::Y),
            );
        }
    }

    // ---- cyclones: what is thrown in, what they hold, their look and their wind
    for (ce, mut cy) in &mut cyclones {
        let (at, radius, tall) = (cy.at, cy.radius, cy.height());
        // A spell of an element thrown into it: it is that spell now.
        for (me, mut m, pos) in &mut missiles {
            if m.spent.is_some() || m.orbit.is_some() {
                continue;
            }
            let d = (pos.pos - at).as_vec3();
            if level(d).length() > radius + 0.6 || d.y < -0.5 || d.y > tall {
                continue;
            }
            if m.cast.spell.weave.elements.is_empty() || m.cast.spell.payload.wind > 0.0 {
                continue;
            }
            cy.element = Some(CastInfo {
                scale: m.cast.scale * 0.5,
                ..m.cast.clone()
            });
            cy.duration = cy.duration.max(cy.age + 3.0);
            m.spent = Some(0.0);
            queue.looks.push(LookCmd::Stop { entity: me });
            queue.looks.push(LookCmd::Effect {
                name: "wind.takes",
                at: pos.pos,
                up: Vec3::Y,
                scale: (radius / 2.0).clamp(0.6, 2.0),
            });
        }
        // A burning field it walks over does the same.
        if cy.element.is_none() {
            for (_, f, pos, _) in &fields {
                if f.kind != FieldKind::Lasting
                    || f.spent.is_some()
                    || f.cast.spell.weave.elements.is_empty()
                {
                    continue;
                }
                if level((pos.pos - at).as_vec3()).length() <= radius + f.radius * 0.5 {
                    cy.element = Some(CastInfo {
                        scale: f.cast.scale * 0.5,
                        ..f.cast.clone()
                    });
                    break;
                }
            }
        }
        cy.next_tick -= dt;
        if cy.next_tick <= 0.0 {
            cy.next_tick = CYCLONE_TICK;
            if let Some(el) = cy.element.clone() {
                for h in &cy.held {
                    let Ok(gt) = creatures.get(h.who) else {
                        continue;
                    };
                    hits.0.push(PendingHit {
                        cast: el.clone(),
                        target: Some(h.who),
                        point: gt.translation() + DVec3::Y,
                        normal: Vec3::Y,
                        dir: Vec3::Y,
                        multi: true,
                        impact: false,
                        reacts: false,
                        expire: false,
                    });
                }
                if el.spell.payload.ignite_c > 0.0 {
                    ignite.write(IgniteRequest {
                        position: at,
                        radius: radius * 0.5,
                        temperature_c: el.spell.payload.ignite_c,
                        source: cy.cast.caster,
                    });
                }
            }
        }
        if let Some(wind) = wind.as_deref_mut() {
            let s = cy.cast.spell.payload.wind * cy.cast.scale;
            wind.add_gust(at + DVec3::Y * 2.0, radius * 3.0, -s * 0.5 * feed, None);
            wind.add_gust(
                at + DVec3::Y * 4.0,
                radius * 2.0,
                s * 0.6 * feed,
                Some(Vec3::Y),
            );
        }
        if cy.wet {
            ripple(cy.age, at, radius, ce);
        }
        // It wears what it has taken up, or the water it stands on.
        let look = Cyclone::look_of(cy.element(), cy.wet);
        if look != cy.look {
            cy.look = look;
            queue.looks.push(worn(ce, look, radius / 2.0));
        }
    }
}

// ------------------------------------------------------------------------------ riders

/// Keep each [`Windborne`] body's lift current (this module's updrafts and the world's own
/// rising air), count its seconds down, and put riders who stand in a column in the air.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn keep_windborne(
    time: Res<Time>,
    wind: Option<Res<WindField>>,
    queries: Res<PhysicsQueries>,
    updrafts: Query<&Updraft>,
    mut borne: Query<(
        Entity,
        &mut Windborne,
        &GlobalTransform,
        Option<&CharacterController>,
    )>,
    riders: Query<(Entity, &GlobalTransform), (With<WindRider>, Without<Windborne>)>,
    mut wakes: Query<(Entity, &RideWake, &mut SpellPos)>,
    mut queue: ResMut<MagicQueue>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let lift_at = |p: DVec3| {
        let own = updrafts.iter().map(|u| u.rise_at(p)).fold(0.0, f32::max);
        let world = wind
            .as_deref()
            .map_or(0.0, |w| w.local.sample(p).y)
            .max(0.0);
        own.max(if world > THERMAL_MIN {
            world * THERMAL_SHARE
        } else {
            0.0
        })
    };
    for (e, mut b, gt, body) in &mut borne {
        b.left_s = (b.left_s - dt).max(0.0);
        // How far its feet are off the ground (a mover's body has its middle at its origin).
        let half = body.map_or(0.0, |c| c.height * 0.5);
        let under = queries.raycast(
            gt.translation(),
            Vec3::NEG_Y,
            half + CUSHION_M + 1.0,
            &QueryFilter::excluding(e),
        );
        let clear = under.as_ref().map_or(f32::INFINITY, |h| h.distance - half);
        if clear > 0.6 {
            b.flown = true;
        } else if b.flown && clear < 0.15 {
            // Down again: the air it came down on knocks the dust out of the ground.
            b.flown = false;
            if let Some(h) = &under {
                queue.looks.push(LookCmd::Effect {
                    name: "wind.land",
                    at: h.point,
                    up: h.normal,
                    scale: 1.0,
                });
            }
            // A leap is over when it lands (a ride goes on: the next jump glides).
            if !b.riding() {
                b.left_s = 0.0;
            }
        }
        b.ride_s = (b.ride_s - dt).max(0.0);
        if b.ride_s <= 0.0 {
            // Not riding: the fall is its own, but for the cushion a soft landing comes
            // down on.
            b.sink_m_s = if b.soft && b.flown && clear < CUSHION_M {
                CUSHION_SINK
            } else {
                f32::INFINITY
            };
            b.drive_m_s = 0.0;
        }
        let p = gt.translation() + DVec3::Y * 0.9;
        let own = updrafts.iter().map(|u| u.rise_at(p)).fold(0.0, f32::max);
        // The world's thermals carry only a rider: nobody is lifted off a campfire.
        b.lift_m_s = if b.riding() { lift_at(p) } else { own };
        if b.riding() {
            b.drive_m_s = if own >= RIDE_CAUGHT { 0.0 } else { RIDE_DRIVE };
        }
        if b.left_s <= 0.0 && b.lift_m_s <= 0.0 {
            commands.entity(e).remove::<Windborne>();
        }
    }
    // A rider's air keeps to them and streams off the way they came; it thins out when the
    // ride ends, and a rider without one is given one.
    let mut have: Vec<Entity> = Vec::new();
    for (we, wake, mut pos) in &mut wakes {
        match borne.get(wake.of) {
            Ok((_, b, gt, _)) if b.riding() => {
                let at = gt.translation();
                let v = (at - pos.pos).as_vec3() / dt.max(1.0e-4);
                if v.length() > 1.5 {
                    pos.up = -v.normalize();
                }
                pos.pos = at;
                have.push(wake.of);
            }
            _ => {
                queue.looks.push(LookCmd::Stop { entity: we });
                commands
                    .entity(we)
                    .remove::<RideWake>()
                    .insert(Fading(FADE_SECS));
            }
        }
    }
    for (e, b, gt, _) in &borne {
        if b.riding() && !have.contains(&e) {
            let at = gt.translation();
            let id = commands
                .spawn((
                    Name::new("Windride"),
                    Transform::from_translation(at),
                    SpellPos {
                        pos: at,
                        up: Vec3::Y,
                    },
                    RideWake { of: e },
                ))
                .id();
            queue.looks.push(worn(id, wind_art::RIDE, 1.0));
        }
    }
    // A rider who steps into a column goes up it, with a soft landing after.
    for (e, gt) in &riders {
        let p = gt.translation() + DVec3::Y * 0.9;
        let own = updrafts.iter().map(|u| u.rise_at(p)).fold(0.0, f32::max);
        if own > 0.2 {
            commands.entity(e).insert(Windborne {
                lift_m_s: own,
                left_s: LEAP_SOFT_SECS,
                ..Default::default()
            });
        }
    }
}

/// The works keep world positions of their own; move them when the world re-anchors.
#[allow(clippy::type_complexity)]
pub fn follow_world_shift(
    mut shifts: MessageReader<WorldShift>,
    mut q: ParamSet<(
        Query<&mut Updraft>,
        Query<&mut Cyclone>,
        Query<&mut WindWall>,
        Query<&mut GustBreath>,
    )>,
) {
    let Some(s) = shifts.read().copied().reduce(|a, b| a.then(&b)) else {
        return;
    };
    for mut u in &mut q.p0() {
        u.at = s.point(u.at);
    }
    for mut c in &mut q.p1() {
        c.at = s.point(c.at);
        c.to = s.point(c.to);
    }
    for mut w in &mut q.p2() {
        w.at = s.point(w.at);
        w.along = s.direction(w.along);
    }
    for mut g in &mut q.p3() {
        g.from = s.point(g.from);
        g.dir = s.direction(g.dir);
    }
}

/// Every wind standing now, for films, tests and `magic.wind`.
pub fn told(world: &mut World) -> serde_json::Value {
    use serde_json::json;
    let v3 = |p: DVec3| json!([p.x, p.y, p.z]);
    let mut q = world.query::<(Entity, &Updraft)>();
    let updrafts: Vec<_> = q
        .iter(world)
        .map(|(e, u)| {
            json!({ "id": e.to_bits(), "at": v3(u.at), "radius_m": u.radius,
                    "height_m": u.height, "rise_m_s": u.rise, "left_s": u.duration - u.age,
                    "wet": u.wet })
        })
        .collect();
    let mut q = world.query::<(Entity, &Cyclone)>();
    let cyclones: Vec<_> = q
        .iter(world)
        .map(|(e, c)| {
            json!({ "id": e.to_bits(), "at": v3(c.at), "to": v3(c.to), "radius_m": c.radius,
                    "left_s": c.duration - c.age,
                    "holds": c.held.iter().map(|h| h.who.to_bits()).collect::<Vec<_>>(),
                    "element": c.element.as_ref().map(|el| el.spell.weave.key.clone()),
                    "wet": c.wet })
        })
        .collect();
    let mut q = world.query::<(Entity, &WindWall)>();
    let walls: Vec<_> = q
        .iter(world)
        .map(|(e, w)| {
            json!({ "id": e.to_bits(), "at": v3(w.at), "half_m": w.half,
                    "left_s": w.duration - w.age, "turned": w.turned.len() })
        })
        .collect();
    let mut q = world.query::<(Entity, &Windborne)>();
    let borne: Vec<_> = q
        .iter(world)
        .map(|(e, b)| {
            json!({ "id": e.to_bits(), "riding": b.riding(), "lift_m_s": b.lift_m_s,
                    "sink_m_s": if b.sink_m_s.is_finite() { json!(b.sink_m_s) } else { json!(null) },
                    "drive_m_s": b.drive_m_s, "soft": b.soft, "left_s": b.left_s })
        })
        .collect();
    let mut q = world.query::<(Entity, &Tossed)>();
    let tossed: Vec<_> = q.iter(world).map(|(e, _)| e.to_bits()).collect();
    let mut q = world.query::<(Entity, &Drift)>();
    let drifting: Vec<_> = q
        .iter(world)
        .map(|(e, d)| json!({ "id": e.to_bits(), "vel": [d.vel.x, d.vel.y, d.vel.z] }))
        .collect();
    json!({ "updrafts": updrafts, "cyclones": cyclones, "walls": walls, "windborne": borne,
            "tossed": tossed, "drifting": drifting })
}

pub fn register(app: &mut App) {
    app.add_message::<Lofted>().register_api(
        "magic.wind",
        "The winds magic has standing now: updrafts (where, how wide and high, how fast they \
         rise), cyclones (where, whom they hold, the element they took up), wind walls, the \
         bodies in magic's air (riding or not, the lift under them), bodies let fall, and \
         standing clouds sent drifting.",
        "{}",
        |world, _args| Ok(told(world)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leap_is_mostly_up_and_a_look_upward_trades_going_for_height() {
        let level_look = leap_velocity(14.0, Vec3::NEG_Z);
        assert!(level_look.y > level_look.z.abs());
        assert!(level_look.z < -6.0);
        // About a roof's height and more under the world's gravity.
        let h = rise_of(level_look.y, 9.81);
        assert!((4.5..7.0).contains(&h), "{h}");
        let up_look = leap_velocity(14.0, Vec3::new(0.0, 0.8, -0.6));
        assert!(up_look.y > level_look.y);
        assert!(level(up_look).length() < level(level_look).length());
        // Straight down is a level leap with nowhere to go: all height.
        let down = leap_velocity(14.0, Vec3::NEG_Y);
        assert!(level(down).length() < 1.0e-3 && down.y > 9.0);
    }

    #[test]
    fn a_wall_turns_what_crosses_it() {
        assert!(crosses(0.6, -0.2));
        assert!(crosses(-0.3, 0.1));
        assert!(!crosses(2.0, 1.2));
        let (along, normal) = (Vec3::X, Vec3::NEG_Z);
        // Flying at the wall's face, leaning to +x.
        let v = turned_aside(Vec3::new(3.0, 0.0, 20.0), along, normal);
        assert!(v.x > 0.0 && v.y > 0.0, "{v}");
        assert!(v.z < 5.0, "it no longer goes through: {v}");
        assert!((v.length() - Vec3::new(3.0, 0.0, 20.0).length() * 0.7).abs() < 0.01);
    }

    #[test]
    fn a_work_stands_on_the_water_and_not_on_the_bed_under_it() {
        struct Pond;
        impl engine_world::WaterQuery for Pond {
            fn sample(&self, p: DVec3) -> Option<engine_world::WaterSample> {
                (p.x >= 0.0).then_some(engine_world::WaterSample {
                    surface_height: 2.0,
                    depth: if p.x >= 5.0 { 3.0 } else { 0.1 },
                    velocity: Vec3::ZERO,
                    normal: Vec3::Y,
                })
            }
        }
        let water = Water(std::sync::Arc::new(Pond));
        let bed = DVec3::new(8.0, -1.0, 0.0);
        assert_eq!(on_water(Some(&water), bed), Some(DVec3::new(8.0, 2.0, 0.0)));
        // A puddle, dry land, a point over the surface, and no water at all: where it is.
        assert_eq!(on_water(Some(&water), DVec3::new(2.0, 1.9, 0.0)), None);
        assert_eq!(on_water(Some(&water), DVec3::new(-3.0, 0.0, 0.0)), None);
        assert_eq!(on_water(Some(&water), DVec3::new(8.0, 4.0, 0.0)), None);
        assert_eq!(on_water(None, bed), None);
        // Over water a cyclone is a waterspout, unless it has taken an element up.
        assert_eq!(Cyclone::look_of(None, true), wind_art::WHIRL_WET);
        assert_eq!(Cyclone::look_of(None, false), wind_art::WHIRL);
        assert_eq!(
            Cyclone::look_of(Some(Element::Fire), true),
            wind_art::WHIRL_FIRE
        );
    }

    #[test]
    fn a_leaning_body_is_stood_up_facing_the_way_it_faced() {
        let yaw = Quat::from_rotation_y(0.7);
        let leaning = yaw * Quat::from_rotation_x(1.0);
        let stood = upright(leaning);
        assert!((stood * Vec3::Y - Vec3::Y).length() < 1.0e-4);
        // Leaning back keeps the heading (the nose only goes up).
        assert!(((stood * Vec3::NEG_Z) - (yaw * Vec3::NEG_Z)).length() < 1.0e-3);
        // Flat on its back, looking straight up: any heading will do, as long as it stands.
        let flat = upright(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
        assert!((flat * Vec3::Y - Vec3::Y).length() < 1.0e-4);
    }

    #[test]
    fn a_fall_from_a_roof_stings_and_a_step_does_not() {
        assert_eq!(fall_harm(5.0), 0.0);
        assert!(fall_harm(12.0) > 15.0);
    }
}
