//! Takedowns from above, as the hero does them (the stealth page's "from behind or above,
//! unseen").
//!
//! Perched, hanging, on a beam or a rope, or in the air, with someone below who has not seen
//! the hero (their feet [`DROP_MIN`] to [`DROP_MAX`] under the hero's, within [`REACH`]
//! across, ahead or nearly straight down), E drops onto them (`Drop on Joss`). The hero leaps
//! (an arc over [`HOP`], following them if they move) down over their back, and the
//! animation's drop pairs carry the last of the fall ([`crate::takedown::start_above`]): the
//! knees onto their back, or the knife down into the shoulder with a blade in the main hand;
//! block held spares them (the knees, even with a blade). The leap ends with the hero's hips
//! [`DROP_HEIGHT`] over where they will hit, as the clip's first frame has them. The rules are `engine_rpg::takedowns`', seen from above: nobody looks up, so it is
//! from behind, but the landing is a thud however quiet the knife. One that fails, they
//! heard the hero coming: it lands where it comes down and they know.
//!
//! The movement module's own leap onto enemies is for its fighters; the people the NPC module
//! moves are the game's.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::input::ActionState;
use engine::prelude::*;
use engine::world::DamageKind;
use engine::world::interact::{Interact, Interactable};
use engine_anim::build::humanoid::DROP_HEIGHT;
use engine_movement::mover::Mover;
use engine_npc::companion::Companion;
use engine_rpg::takedowns::{self, How, ON_GUARD, Outcome};
use engine_rpg::thievery::Moment;
use engine_rpg::{Belongings, RpgRecords};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;
use crate::people::{Fallen, Person};

/// Their feet this far under the hero's at least and at most, m.
pub const DROP_MIN: f64 = 1.6;
pub const DROP_MAX: f64 = 8.0;
/// Across to them at most, m; further than [`STRAIGHT_DOWN`] across they must be ahead.
pub const REACH: f64 = 3.5;
const STRAIGHT_DOWN: f64 = 1.0;
/// How far ahead (the cosine off the hero's facing) one further out must be.
const AHEAD: f32 = 0.2;
/// The leap's rise over the straight line, m, and its time: so long plus so long a metre.
pub const HOP: f64 = 0.45;
const LEAP_S: f32 = 0.3;
const LEAP_S_PER_M: f32 = 0.08;
/// The landing heard this far at least, m.
const THUD_M: f32 = 10.0;
/// The hero's centre over its feet, m (the pilot's, as `flow::place_hero` puts it).
const CENTRE: f64 = 0.95;

/// The prompt over whoever is below.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct DropReach {
    pub victim: Option<Entity>,
}

/// A leap from above under way.
#[derive(Resource, Debug, Clone)]
pub struct Dropping {
    pub victim: Entity,
    pub out: Outcome,
    /// The hero's centre when it leapt.
    from: DVec3,
    pub t: f32,
    pub total: f32,
}

/// Whether someone with feet at `them` can be dropped onto from feet at `me`, the hero facing
/// `facing`: how far across if so.
pub fn below(me: DVec3, facing: Vec3, them: DVec3) -> Option<f64> {
    let d = them - me;
    let drop = -d.y;
    let across = DVec2::new(d.x, d.z);
    let dist = across.length();
    if !(DROP_MIN..=DROP_MAX).contains(&drop) || dist > REACH {
        return None;
    }
    if dist > STRAIGHT_DOWN {
        let to = (across / dist).as_vec2();
        let f = Vec2::new(facing.x, facing.z).normalize_or_zero();
        if to.dot(f) < AHEAD {
            return None;
        }
    }
    Some(dist)
}

/// The leap's point at `s` (0..1) from centre `from` to centre `to`: the line raised by an arc.
pub fn arc(from: DVec3, to: DVec3, s: f32) -> DVec3 {
    let s = f64::from(s.clamp(0.0, 1.0));
    from.lerp(to, s) + DVec3::Y * (HOP * 4.0 * s * (1.0 - s))
}

/// How long a leap of `length` m takes, s.
pub fn leap_secs(length: f64) -> f32 {
    (LEAP_S + LEAP_S_PER_M * length as f32).clamp(0.35, 1.0)
}

/// Whether the hero is up off the ground: perched, hanging, on a beam, pole, bar or rope, or
/// in the air.
fn high(world: &World, h: Entity) -> bool {
    world.get::<Mover>(h).is_some_and(|m| {
        !m.grounded
            || m.perch.is_some()
            || m.hang.is_some()
            || m.pole.is_some()
            || m.bar.is_some()
            || m.line.is_some()
    })
}

fn feet_of(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * CENTRE)
}

fn facing(world: &World, h: Entity) -> Vec3 {
    crate::flow::facing(world, h)
}

/// A blade in the hero's main hand.
fn blade_in_hand(world: &World, h: Entity) -> bool {
    let Some(records) = world.get_resource::<RpgRecords>() else {
        return false;
    };
    world
        .get::<Belongings>(h)
        .and_then(|b| b.main_hand(records))
        .is_some_and(|d| {
            d.category == "weapon"
                && !d.thrown
                && d.range_m <= 0.0
                && d.damage_kinds
                    .iter()
                    .any(|k| matches!(k, DamageKind::Slash | DamageKind::Pierce))
        })
}

/// How the hero takes them down from above: the knife with a blade, unless block is held.
fn how_for(world: &World, h: Entity) -> How {
    let spare = world
        .get_resource::<ActionState>()
        .is_some_and(|a| a.pressed("block"));
    if blade_in_hand(world, h) && !spare {
        How::Lethal
    } else {
        How::Knockout
    }
}

/// The moment from above: as from behind (nobody looks up), as aware and lit as they are.
fn moment(world: &World, h: Entity, victim: Entity) -> Moment {
    Moment {
        behind: true,
        ..crate::thief::moment(world, h, victim)
    }
}

/// Whoever the hero could drop onto now, nearest first.
pub fn target(world: &mut World, h: Entity) -> Option<Entity> {
    if !high(world, h) || world.contains_resource::<Dropping>() || crate::takedown::busy(world) {
        return None;
    }
    let me = feet_of(world, h)?;
    let f = facing(world, h);
    let mut q = world.query_filtered::<(Entity, &Transform), (
        Or<(With<Person>, With<engine_npc::NpcBrain>)>,
        Without<Fallen>,
        Without<crate::Hero>,
        Without<Companion>,
    )>();
    let near: Vec<(Entity, f64)> = q
        .iter(world)
        .filter_map(|(e, t)| below(me, f, t.translation).map(|d| (e, d)))
        .collect();
    near.into_iter()
        .filter(|&(e, _)| {
            let m = moment(world, h, e);
            !(m.aware >= ON_GUARD && !m.asleep)
                && !crate::takedown::lying(world, e)
                && !crate::bodies::hidden(world, e)
                && !world
                    .get::<engine_rpg::Vitals>(e)
                    .is_some_and(|v| v.down || v.health <= 0.0)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

fn note(world: &mut World, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, ToastKind::Bad, "dagger", title, text, 4.0);
    }
}

/// Where the leap ends (the hero's centre): over their back, as high as the drop's clip
/// starts the hips if it is to play (`clips`), or on the hero's side of them with no room
/// there.
fn landing(world: &World, h: Entity, victim: Entity, clips: bool) -> Option<DVec3> {
    let vt = world.get::<Transform>(victim)?;
    let back = crate::takedown::drop_feet(world, h, vt);
    if crate::takedown::room_at(world, back, [h, victim]) {
        let high = if clips {
            f64::from(DROP_HEIGHT * crate::takedown::scale(world, h))
        } else {
            0.0
        };
        return Some(back + DVec3::Y * (CENTRE + high));
    }
    let me = feet_of(world, h)?;
    let d = (me - vt.translation).with_y(0.0);
    let side = d.try_normalize().unwrap_or(DVec3::Z);
    let feet = vt.translation + side * crate::takedown::behind_m(world, h);
    Some(feet + DVec3::Y * CENTRE)
}

/// Drops onto `victim`: the rules decide it now, the leap starts.
pub fn drop_on(world: &mut World, h: Entity, victim: Entity) -> Result<(), String> {
    let how = how_for(world, h);
    let m = moment(world, h, victim);
    let mut out = takedowns::resolve(world, h, victim, how, m, None)?;
    leap(world, h, victim, &mut out);
    Ok(())
}

/// The leap toward a decided takedown from above (the landing's thud added to its noise).
fn leap(world: &mut World, h: Entity, victim: Entity, out: &mut Outcome) {
    if out.odds.noise == "quiet" {
        out.odds.noise = "a thud";
    }
    out.odds.noise_m = out.odds.noise_m.max(THUD_M);
    let Some(from) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let to = landing(world, h, victim, out.worked).unwrap_or(from);
    if let Some(mut m) = world.get_mut::<Mover>(h) {
        m.reset_motion();
        m.perch = None;
        m.grounded = false;
    }
    world.insert_resource(Dropping {
        victim,
        out: out.clone(),
        from,
        t: 0.0,
        total: leap_secs(from.distance(to)),
    });
}

/// The prompt over whoever is below, and E on it drops onto them (`Update`).
pub fn offer(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = world
        .get_resource::<Messages<Interact>>()
        .map(|m| seen.read(m).copied().collect())
        .unwrap_or_default();
    let Some(h) = hero(world) else { return };
    let mut q = world.query::<(Entity, &DropReach)>();
    let reach = q.iter(world).next().map(|(e, r)| (e, *r));
    let reach = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("drop from above"),
                    DropReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Drop on them".into(),
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, DropReach::default())
        }
    };
    let (pe, was) = reach;
    if uses.iter().any(|u| u.target == pe)
        && let Some(v) = was.victim
        && let Err(why) = drop_on(world, h, v)
    {
        note(world, "Can't drop on them", &why);
    }
    let victim = target(world, h);
    let head = victim.and_then(|v| {
        let s = crate::takedown::scale(world, v);
        world
            .get::<Transform>(v)
            .map(|t| t.translation + DVec3::Y * f64::from(1.75 * s))
    });
    let me = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    let verb = victim.map_or_else(
        || "Drop on them".to_string(),
        |v| match world.get::<Name>(v) {
            Some(n) => format!("Drop on {}", n.as_str()),
            None => "Drop on them".to_string(),
        },
    );
    if let Some(mut t) = world.get_mut::<Transform>(pe)
        && let Some(at) = head
    {
        t.translation = at;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(pe) {
        let on = victim.is_some();
        // Reached from wherever the hero hangs over them.
        let reach_m = head.map_or(1.0, |at| (at.distance(me) + 0.5) as f32);
        if i.enabled != on || (on && (i.verb != verb || (i.reach_m - reach_m).abs() > 0.05)) {
            i.enabled = on;
            i.verb = verb;
            i.reach_m = reach_m;
        }
    }
    if let Some(mut r) = world.get_mut::<DropReach>(pe)
        && r.victim != victim
    {
        r.victim = victim;
    }
}

/// The leap: the hero flown along its arc to their back (following them), the takedown begun
/// as it lands (`Update`).
pub fn fly(world: &mut World) {
    let Some(mut d) = world.get_resource::<Dropping>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<Dropping>();
        return;
    };
    if world.get_entity(d.victim).is_err() {
        world.remove_resource::<Dropping>();
        return;
    }
    d.t += world.resource::<Time>().delta_secs();
    let s = d.t / d.total.max(0.05);
    let to = landing(world, h, d.victim, d.out.worked).unwrap_or(d.from);
    if s >= 1.0 {
        world.remove_resource::<Dropping>();
        crate::takedown::start_above(world, h, d.victim, d.out);
        return;
    }
    let at = arc(d.from, to, s);
    let toward = world
        .get::<Transform>(d.victim)
        .map(|t| (t.translation - at).as_vec3().with_y(0.0))
        .unwrap_or(Vec3::ZERO);
    if let Some(mut t) = world.get_mut::<Transform>(h) {
        t.translation = at;
    }
    if let Some(mut m) = world.get_mut::<Mover>(h) {
        m.reset_motion();
        m.grounded = false;
    }
    if toward.length_squared() > 1e-4 {
        crate::flow::face(world, h, toward.normalize());
    }
    world.insert_resource(d);
}

/// Whether a leap from above is under way (the hands busy).
pub fn busy(world: &World) -> bool {
    world.contains_resource::<Dropping>()
}

/// The tour's drop onto `victim`: from where the hero is, unseen, and sure to work.
pub fn tour(world: &mut World, victim: Entity, how: How) {
    let Some(h) = hero(world) else { return };
    let m = Moment {
        aware: 0.0,
        ..moment(world, h, victim)
    };
    match takedowns::resolve(world, h, victim, how, m, Some(0.0)) {
        Ok(mut out) => leap(world, h, victim, &mut out),
        Err(why) => tracing::warn!("tour: drop: {why}"),
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (offer, fly).chain().before(crate::takedown::play));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn someone_below_ahead_or_straight_down_can_be_dropped_on() {
        let me = DVec3::new(0.0, 4.0, 0.0);
        let ahead = Vec3::NEG_Z;
        assert!(
            below(me, ahead, DVec3::new(0.0, 0.0, -2.5)).is_some(),
            "ahead"
        );
        assert!(
            below(me, ahead, DVec3::new(0.3, 0.0, 0.4)).is_some(),
            "under"
        );
        assert!(
            below(me, ahead, DVec3::new(0.0, 0.0, 2.5)).is_none(),
            "behind and out"
        );
        assert!(
            below(me, ahead, DVec3::new(0.0, 3.0, -1.0)).is_none(),
            "too near under"
        );
        assert!(
            below(me, ahead, DVec3::new(0.0, -6.0, -1.0)).is_none(),
            "too far down"
        );
        assert!(
            below(me, ahead, DVec3::new(0.0, 0.0, -4.0)).is_none(),
            "too far across"
        );
        let d = below(me, ahead, DVec3::new(0.0, 1.0, -3.0)).unwrap();
        assert!((d - 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_leap_rises_over_the_line_and_ends_where_it_lands() {
        let from = DVec3::new(0.0, 4.95, 0.0);
        let to = DVec3::new(0.0, 0.95, -2.0);
        assert!((arc(from, to, 0.0) - from).length() < 1e-9);
        assert!((arc(from, to, 1.0) - to).length() < 1e-9);
        let mid = arc(from, to, 0.5);
        assert!((mid.y - (2.95 + HOP)).abs() < 1e-6, "{mid}");
        let t = leap_secs(from.distance(to));
        assert!((0.35..=1.0).contains(&t), "{t}");
        assert!(leap_secs(1.0) < leap_secs(5.0));
    }
}
