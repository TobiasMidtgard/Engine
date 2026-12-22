//! Raising the alarm over a body (the stealth page's "an unconscious or dead guard who is found
//! raises the alarm"), played with the animation module's alarm clips.
//!
//! * Whoever finds the dead (or blood) turns to it, starts back, flings an arm out at it and
//!   shouts (`spot`); the cry is [`crate::bodies::found`]'s. Held where they stand meanwhile.
//! * One of the village's with an alarm bell near then runs to it and rings it
//!   ([`crate::bell`]). Else one who is armed takes the horn from the belt and blows it
//!   (`blow_horn`): a long blast heard [`HORN_M`] round (a `NoiseEvent` at the horn's blast, so
//!   sleepers near wake and the watch comes), story event `alarm_raised` (actor the finder,
//!   target the body, item `horn`). Then they go about the search.
//! * Someone found out cold is run to and shaken awake instead (bodies.rs).

use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::{NoiseEvent, StoryEvent};
use engine_anim::build::humanoid::{HORN_BLAST, HORN_CLIP, HORN_SECS, SPOT_CLIP, SPOT_SECS};
use engine_npc::{NpcBrain, NpcOrder, NpcWeapon};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;

/// The horn is heard this far, m.
pub const HORN_M: f32 = 70.0;
/// The hero hears of it this near, m.
const TOLD_M: f64 = 90.0;

/// Someone raising the alarm over a body.
#[derive(Component, Debug, Clone, Copy)]
pub struct Alarming {
    pub body: Entity,
    /// What they point at (world).
    pub toward: DVec3,
    pub t: f32,
    /// They blow a horn after the shout.
    pub horn: bool,
    pub blown: bool,
    /// The bell they run to after the shout, instead.
    pub bell: Option<Entity>,
    /// Where they stand, and the order they had.
    at: DVec3,
    order: Option<NpcOrder>,
}

impl Alarming {
    /// How long it all takes, s.
    pub fn secs(&self) -> f32 {
        SPOT_SECS + if self.horn { HORN_SECS } else { 0.0 } + 0.2
    }
}

/// The turn that faces `dir` (flat).
pub fn facing_turn(dir: Vec3) -> Option<Quat> {
    let d = dir.with_y(0.0);
    (d.length_squared() > 1e-6).then(|| Quat::from_rotation_y((-d.x).atan2(-d.z)))
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn turn_to(world: &mut World, e: Entity, toward: DVec3) {
    if let Some(mut t) = world.get_mut::<Transform>(e)
        && let Some(r) = facing_turn((toward - t.translation).as_vec3())
        && t.rotation.angle_between(r) > 1e-3
    {
        t.rotation = r;
    }
}

/// `finder` raises the alarm over `body` at `toward`: the shout, and the horn if armed and
/// `horn` (a body dead, not blood or one out cold).
pub fn raise(world: &mut World, finder: Entity, body: Entity, toward: DVec3, horn: bool) {
    if world.get::<Alarming>(finder).is_some()
        || world.get::<crate::bell::Ringing>(finder).is_some()
    {
        return;
    }
    let Some(at) = world.get::<Transform>(finder).map(|t| t.translation) else {
        return;
    };
    // A bell near rings louder than any horn, for those it belongs to.
    let bell = (horn && !crate::bell::outlaw(world, finder))
        .then(|| crate::bell::nearest(world, at, crate::bell::NEAR_M))
        .flatten();
    let horn = horn && bell.is_none() && world.get::<NpcWeapon>(finder).is_some();
    let order = world.get::<NpcBrain>(finder).and_then(|b| b.order);
    if let Some(mut b) = world.get_mut::<NpcBrain>(finder) {
        b.order = Some(NpcOrder::Hold { at });
    }
    turn_to(world, finder, toward);
    trigger(world, finder, SPOT_CLIP);
    world.entity_mut(finder).insert(Alarming {
        body,
        toward,
        t: 0.0,
        horn,
        blown: false,
        bell,
        at,
        order,
    });
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// The shout, the horn and its blast, then back to the search (`Update`).
pub fn sound(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Alarming)> = world
        .query::<(Entity, &Alarming)>()
        .iter(world)
        .map(|(e, a)| (e, *a))
        .collect();
    for (e, mut a) in all {
        let was = a.t;
        a.t += dt;
        let down = world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
            || engine_rpg::takedowns::senseless(world, e);
        if !down
            && a.t >= a.secs()
            && let Some(bell) = a.bell
        {
            // Off to the bell, the order kept for after.
            world.entity_mut(e).remove::<Alarming>();
            crate::bell::send(world, e, bell, Some(a.body), a.order);
            continue;
        }
        if down || a.t >= a.secs() {
            world.entity_mut(e).remove::<Alarming>();
            if let Some(mut b) = world.get_mut::<NpcBrain>(e)
                && matches!(b.order, Some(NpcOrder::Hold { .. }))
            {
                b.order = a.order;
            }
            continue;
        }
        // Kept facing it (and held) while it plays.
        turn_to(world, e, a.toward);
        if a.horn && was < SPOT_SECS && a.t >= SPOT_SECS {
            trigger(world, e, HORN_CLIP);
        }
        if a.horn && !a.blown && a.t >= SPOT_SECS + HORN_BLAST.0 {
            a.blown = true;
            world.write_message(NoiseEvent {
                position: a.at + DVec3::Y * 1.7,
                radius: HORN_M,
                source: Some(e),
            });
            world.write_message(StoryEvent {
                kind: "alarm_raised".into(),
                actor: Some(e),
                target: Some(a.body),
                item: "horn".into(),
                ..Default::default()
            });
            let near = hero(world)
                .and_then(|h| world.get::<Transform>(h))
                .is_some_and(|t| t.translation.distance(a.at) <= TOLD_M);
            if near && world.contains_resource::<ScreenRegistry>() {
                let who = name_of(world, e);
                toast::notify(
                    world,
                    ToastKind::Bad,
                    "ui_search",
                    &format!("{who} sounds the horn"),
                    "The alarm is up. Everyone near is looking.",
                    5.0,
                );
            }
        }
        world.entity_mut(e).insert(a);
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, sound);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::{Message, Messages};
    use engine::core::time::TimeSource;

    #[test]
    fn the_turn_faces_where_it_points() {
        for dir in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Z,
            Vec3::NEG_Z,
            Vec3::new(1.0, 0.3, -2.0),
        ] {
            let r = facing_turn(dir).unwrap();
            let f = r * Vec3::NEG_Z;
            assert!(f.dot(dir.with_y(0.0).normalize()) > 0.999, "{dir} -> {f}");
        }
        assert!(facing_turn(Vec3::Y).is_none());
    }

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        register(&mut app);
        app
    }

    fn sent<M: Message + Clone>(app: &App) -> Vec<M> {
        let m = app.world.resource::<Messages<M>>();
        m.get_cursor().read(m).cloned().collect()
    }

    /// An armed finder turns to the body, shouts, then blows the horn, heard far off, and
    /// goes back to its order; one unarmed only shouts.
    #[test]
    fn an_armed_finder_shouts_then_sounds_the_horn() {
        let mut app = app();
        let body = app.world.spawn(Transform::from_xyz(4.0, 0.0, 0.0)).id();
        let guard = app
            .world
            .spawn((
                Transform::default(),
                NpcBrain::default(),
                NpcWeapon::default(),
            ))
            .id();
        raise(&mut app.world, guard, body, DVec3::new(4.0, 0.0, 0.0), true);
        let t: Vec<AnimationTrigger> = sent(&app);
        assert!(t.iter().any(|t| t.entity == guard && t.name == SPOT_CLIP));
        let f = app.world.get::<Transform>(guard).unwrap().rotation * Vec3::NEG_Z;
        assert!(f.dot(Vec3::X) > 0.99, "turned to it: {f}");
        assert!(matches!(
            app.world.get::<NpcBrain>(guard).unwrap().order,
            Some(NpcOrder::Hold { .. })
        ));
        let mut horn = false;
        let mut heard = false;
        for _ in 0..((SPOT_SECS + HORN_SECS) / 0.05) as usize + 10 {
            app.update();
            let t: Vec<AnimationTrigger> = sent(&app);
            horn |= t.iter().any(|t| t.entity == guard && t.name == HORN_CLIP);
            let n: Vec<NoiseEvent> = sent(&app);
            heard |= n
                .iter()
                .any(|n| n.source == Some(guard) && n.radius >= HORN_M);
        }
        assert!(horn && heard, "horn {horn} heard {heard}");
        assert!(app.world.get::<Alarming>(guard).is_none());
        assert!(app.world.get::<NpcBrain>(guard).unwrap().order.is_none());

        let shopkeep = app
            .world
            .spawn((Transform::default(), NpcBrain::default()))
            .id();
        raise(
            &mut app.world,
            shopkeep,
            body,
            DVec3::new(4.0, 0.0, 0.0),
            true,
        );
        assert!(
            !app.world.get::<Alarming>(shopkeep).unwrap().horn,
            "no horn"
        );
    }
}
