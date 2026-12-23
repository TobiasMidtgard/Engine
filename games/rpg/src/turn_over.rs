//! Turning the fallen over (the animation's roll, its round 80). A body lying on its side (out
//! cold after a choke, put down off the shoulder, or dead after a knife from behind) can't be
//! dragged by the armpits ([`crate::drag`]); rolled onto its face it can, and it lifts and gets
//! up as one knocked down on its face does.
//!
//! * **Where.** E at the shoulder on its head's side: "Roll Hob over". The hero is stood at
//!   [`clip::ROLL_FROM`] behind its back, facing the way it faces, and goes down on one knee,
//!   a hand on the top shoulder and one on the hip, and shoves (`roll_over`,
//!   [`clip::ROLL_OVER_SECS`]); the body's `rolled_over` on the same frame, its root turned
//!   [`clip::ROLLED_TURN`] and moved [`clip::ROLLED_MOVE`] with it, so the clip ends face down
//!   with the head where it lay.
//! * **After.** One out cold lies as a knockout does ([`FaceDown`], and the takedown's `how`
//!   with it: it comes to face down and gets up from it); one dead lies on its face. Either is
//!   ready to be dragged or lifted. Quiet: the roll makes no noise worth the name. Story event
//!   `rolled_body` (actor the hero, target the body, item `dead` or `out_cold`).

use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::{MoveIntent, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_movement::MovementSet;
use engine_npc::{NpcBrain, NpcOrder};

use crate::flow::hero;

/// The hero gets this near (m) the shoulder of a body on its side to roll it.
pub const ROLL_REACH_M: f64 = 1.4;
/// The shoulder on the head's side, in the body's frame (m, × height / 1.8; `x` mirrored for
/// one on its right side): where the prompt is.
const SHOULDER_AT: Vec3 = Vec3::new(-0.5, 0.28, 0.05);

/// A body rolled onto its face (one dead; one out cold lies as a knockout's too).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FaceDown;

/// Whether the animation has the roll clips (rolling is offered once it has).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct RollClips(pub bool);

/// A roll playing.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Rolling {
    pub body: Entity,
    pub t: f32,
}

/// Whether the hero is rolling someone over (the hands busy).
pub fn rolling(world: &World) -> bool {
    world.contains_resource::<Rolling>()
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn frame(world: &World, e: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(e)?;
    let f = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    Some((t.translation, f))
}

/// A point in a frame (+X right, −Z ahead).
fn in_frame(root: DVec3, f: Vec3, local: Vec3) -> DVec3 {
    let right = f.cross(Vec3::Y);
    root + (right * local.x + Vec3::Y * local.y - f * local.z).as_dvec3()
}

fn hero_feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

/// Which side `body` lies on, as the roll counts ([`clip::ROLL_LIES`]: 0 out cold on its
/// side, 1 dead on its side): as its animation lies, else (no animation) as the takedown or
/// the carry left it.
pub fn side_of(world: &World, body: Entity) -> Option<usize> {
    if crate::bodies::body(world, body).is_none() || world.get::<FaceDown>(body).is_some() {
        return None;
    }
    if let Some(g) = world
        .get::<engine_anim::Animator>(body)
        .and_then(|a| a.graph())
    {
        return g
            .active_states()
            .iter()
            .find_map(|s| clip::ROLL_LIES.iter().position(|l| *l == s.as_str()));
    }
    if crate::bodies::body(world, body) == Some("dead") {
        // A knife from behind leaves them on the side; one dropped on from above lies on its
        // face (its animation says which; with none, the takedown does).
        let above = world
            .get::<crate::takedown::TakenDown>(body)
            .is_some_and(|t| t.how == engine_rpg::takedowns::How::Knockout);
        return (!above).then_some(1);
    }
    world
        .get::<crate::takedown::TakenDown>(body)
        .is_some_and(|t| t.lying && t.how != engine_rpg::takedowns::How::Knockout)
        .then_some(0)
}

/// Where the shoulder on the head's side of `body` (lying on `side`) is.
fn shoulder(world: &World, body: Entity, side: usize) -> Option<DVec3> {
    let (root, f) = frame(world, body)?;
    let k = crate::takedown::scale(world, body);
    let mut s = SHOULDER_AT;
    if side == 1 {
        s.x = -s.x;
    }
    Some(in_frame(root, f, s * k))
}

/// The prompt's spot: the shoulder of a body on its side.
pub fn prompt_at(world: &World, body: Entity) -> Option<DVec3> {
    shoulder(world, body, side_of(world, body)?)
}

/// The nearest body lying on its side whose shoulder the hero is by.
pub fn rollable(world: &mut World, h: Entity) -> Option<Entity> {
    let me = hero_feet(world, h)?;
    let mut q = world.query::<(Entity, &Transform)>();
    let all: Vec<Entity> = q.iter(world).map(|(e, _)| e).collect();
    all.into_iter()
        .filter(|&e| {
            e != h
                && world.get::<engine_npc::Animal>(e).is_none()
                && !crate::bodies::hidden(world, e)
                && crate::bodies::carrying(world) != Some(e)
                && crate::drag::dragging(world) != Some(e)
        })
        .filter_map(|e| {
            let at = shoulder(world, e, side_of(world, e)?)?;
            let d = at - me;
            let flat = DVec2::new(d.x, d.z).length();
            (flat <= ROLL_REACH_M && d.y.abs() < 1.2).then_some((e, flat))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// Rolls `body` over onto its face: the hero stood behind its back facing its way, both
/// clips on one frame, the body's root turned and moved as the clip is made from. Whether it
/// began.
pub fn roll(world: &mut World, body: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    if rolling(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::takedown::busy(world)
        || crate::bodies::hidden(world, body)
    {
        return false;
    }
    let Some(side) = side_of(world, body) else {
        return false;
    };
    let Some((root, f)) = frame(world, body) else {
        return false;
    };
    let k = crate::takedown::scale(world, h);
    let kb = crate::takedown::scale(world, body);
    let feet = in_frame(root, f, clip::ROLL_FROM[side] * k);
    crate::flow::place_hero(world, h, DVec3::new(feet.x, root.y, feet.z), f);
    param(world, h, clip::ROLL_FROM_PARAM, side as f32);
    trigger(world, h, clip::ROLL_OVER);
    trigger(world, body, clip::ROLLED_OVER);
    // The root turned about up and moved (its old frame) on the trigger's frame.
    let at = in_frame(root, f, clip::ROLLED_MOVE[side] * kb);
    let turn = Quat::from_rotation_y(clip::ROLLED_TURN[side].to_radians());
    if let Some(mut t) = world.get_mut::<Transform>(body) {
        t.translation = at;
        t.rotation = (turn * t.rotation).normalize();
    }
    if let Some(mut b) = world.get_mut::<NpcBrain>(body)
        && matches!(b.order, Some(NpcOrder::Hold { .. }))
    {
        b.order = Some(NpcOrder::Hold { at });
    }
    // On its face now: lifted, dragged and got up from as a knockout's.
    let dead = crate::bodies::body(world, body) == Some("dead");
    world.entity_mut(body).insert(FaceDown);
    if !dead && let Some(mut td) = world.get_mut::<crate::takedown::TakenDown>(body) {
        td.how = engine_rpg::takedowns::How::Knockout;
    }
    world.insert_resource(Rolling { body, t: 0.0 });
    true
}

/// The roll plays out; the body held where it lies (`Update`).
fn turn(world: &mut World) {
    let Some(mut r) = world.get_resource::<Rolling>().copied() else {
        return;
    };
    r.t += world.resource::<Time>().delta_secs();
    let gone = world.get_entity(r.body).is_err();
    if !gone
        && let Some(at) = world.get::<Transform>(r.body).map(|t| t.translation)
        && let Some(mut b) = world.get_mut::<NpcBrain>(r.body)
    {
        b.order = Some(NpcOrder::Hold { at });
    }
    if gone || r.t >= clip::ROLL_OVER_SECS {
        world.remove_resource::<Rolling>();
        if !gone {
            let actor = hero(world);
            let kind = crate::bodies::body(world, r.body).unwrap_or("out_cold");
            world.write_message(StoryEvent {
                kind: "rolled_body".into(),
                actor,
                target: Some(r.body),
                item: kind.into(),
                ..Default::default()
            });
        }
        return;
    }
    world.insert_resource(r);
}

/// Rolling, the hero kneels where they are (`FixedUpdate`, between the movement's intent and
/// its acting).
fn kneel(world: &mut World) {
    let Some(r) = world.get_resource::<Rolling>().copied() else {
        return;
    };
    let Some(h) = hero(world) else { return };
    let (Some(me), Some(b)) = (
        hero_feet(world, h),
        world.get::<Transform>(r.body).map(|t| t.translation),
    ) else {
        return;
    };
    let to = (b - me).as_vec3().with_y(0.0).normalize_or(Vec3::NEG_Z);
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        i.direction = Vec3::ZERO;
        i.look = Some(to);
        i.sprint = false;
        i.jump = false;
        i.crouch = false;
        i.dash_to = None;
        i.block = false;
        i.attack = None;
    }
}

/// Whether the animation has the roll clips yet (`Update`, now and then).
fn see_clips(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 2.0;
    let has = world
        .get_resource::<engine_anim::AnimationLibrary>()
        .is_some_and(|l| l.clip(clip::ROLL_OVER_CLIPS[0]).is_some());
    if has && !world.get_resource::<RollClips>().is_some_and(|c| c.0) {
        world.insert_resource(RollClips(true));
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<RollClips>()
        .add_systems(Update, (see_clips, turn).chain())
        .add_systems(
            FixedUpdate,
            kneel.after(MovementSet::Intent).before(MovementSet::Act),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_rpg::takedowns::How;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        crate::lids::register(&mut app);
        crate::takedown::register(&mut app);
        crate::bodies::register(&mut app);
        crate::drag::register(&mut app);
        register(&mut app);
        app.insert_resource(crate::drag::DragClips(true));
        app.insert_resource(RollClips(true));
        app
    }

    fn hero_at(app: &mut App, p: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                engine_movement::profile::MovementProfile::default(),
                Transform::from_translation(p + DVec3::Y * 0.95),
            ))
            .id()
    }

    /// Someone choked out on their side at `p`, facing `facing`.
    fn choked(app: &mut App, name: &str, p: DVec3, facing: Vec3) -> Entity {
        let e = app
            .world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p)
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, facing)),
                engine_rpg::Vitals::default(),
                NpcBrain::default(),
            ))
            .id();
        app.world.get_mut::<NpcBrain>(e).unwrap().order = Some(NpcOrder::Hold { at: p });
        let b = engine_rpg::takedowns::brew("takedown.choke").unwrap();
        engine_rpg::potions::give(
            &mut app.world,
            e,
            &b,
            engine_rpg::Quality::Common,
            None,
            0.0,
        );
        app.world.entity_mut(e).insert(crate::takedown::TakenDown {
            how: How::Choke,
            lying: true,
            in_bed: false,
            order: None,
            cold: true,
        });
        app.update_n(3);
        e
    }

    /// At the shoulder of one choked onto their side, the hero rolls them over: stood behind
    /// their back facing their way, both clips fired, the body's root turned a quarter and
    /// moved as the clip says; after, they lie on their face as a knockout's, and can be
    /// dragged.
    #[test]
    fn one_on_their_side_is_rolled_onto_their_face_and_then_can_be_dragged() {
        let mut app = app();
        let body = choked(&mut app, "Hob", DVec3::ZERO, Vec3::NEG_Z);
        assert_eq!(side_of(&app.world, body), Some(0));
        let sh = shoulder(&app.world, body, 0).unwrap();
        assert!(sh.x < -0.4, "the head to its left: {sh}");
        let h = hero_at(&mut app, DVec3::new(-0.9, 0.0, 0.8));
        assert_eq!(rollable(&mut app.world, h), Some(body));
        assert_eq!(crate::drag::draggable(&mut app.world, h), None);
        assert!(roll(&mut app.world, body));
        // Behind its back, facing the same way.
        let me = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        let want = clip::ROLL_FROM[0].as_dvec3();
        assert!(me.distance(want) < 0.01, "{me} not {want}");
        assert!(crate::flow::facing(&app.world, h).dot(Vec3::NEG_Z) > 0.99);
        assert_eq!(
            app.world
                .get::<AnimationParams>(h)
                .unwrap()
                .get(clip::ROLL_FROM_PARAM),
            0.0
        );
        // Turned a quarter to the left about up (the head where it lay: to −X), moved.
        let t = *app.world.get::<Transform>(body).unwrap();
        let ahead = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize();
        assert!(ahead.dot(Vec3::NEG_X) > 0.99, "{ahead}");
        let moved = in_frame(DVec3::ZERO, Vec3::NEG_Z, clip::ROLLED_MOVE[0]);
        assert!(t.translation.distance(moved) < 0.01, "{}", t.translation);
        assert!(!roll(&mut app.world, body), "one roll at a time");
        app.update_n((clip::ROLL_OVER_SECS / 0.05) as usize + 2);
        assert!(!rolling(&app.world));
        assert!(app.world.get::<FaceDown>(body).is_some());
        assert_eq!(
            app.world
                .get::<crate::takedown::TakenDown>(body)
                .unwrap()
                .how,
            How::Knockout
        );
        assert_eq!(side_of(&app.world, body), None);
        assert!(crate::drag::face_down(&app.world, body));
        // At its head now, it can be dragged.
        let head = in_frame(t.translation, ahead, Vec3::new(0.0, 0.0, -1.45));
        app.world.get_mut::<Transform>(h).unwrap().translation = head + DVec3::Y * 0.95;
        assert_eq!(crate::drag::draggable(&mut app.world, h), Some(body));
    }

    /// The dead on their side roll too (the other way, the head to their right); a knockout
    /// already on its face, or one standing, does not.
    #[test]
    fn the_dead_roll_and_the_face_down_and_the_standing_do_not() {
        let mut app = app();
        let dead = app
            .world
            .spawn((
                Name::new("Wat"),
                Transform::from_translation(DVec3::new(5.0, 0.0, 0.0)),
                engine_rpg::Vitals {
                    health: 0.0,
                    ..Default::default()
                },
            ))
            .id();
        let standing = app
            .world
            .spawn((
                Name::new("Ned"),
                Transform::from_translation(DVec3::new(-5.0, 0.0, 0.0)),
                engine_rpg::Vitals::default(),
            ))
            .id();
        assert_eq!(side_of(&app.world, dead), Some(1));
        assert_eq!(side_of(&app.world, standing), None);
        let h = hero_at(&mut app, DVec3::new(5.0, 0.0, 2.0));
        assert!(roll(&mut app.world, dead));
        let t = *app.world.get::<Transform>(dead).unwrap();
        let ahead = (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize();
        assert!(ahead.dot(Vec3::X) > 0.99, "turned right: {ahead}");
        app.update_n((clip::ROLL_OVER_SECS / 0.05) as usize + 2);
        assert!(app.world.get::<FaceDown>(dead).is_some());
        assert!(crate::drag::face_down(&app.world, dead));
        let _ = h;
    }
}
