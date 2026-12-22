//! The hurt helped up (the animation's support, its round 78). One the hero choked or knocked
//! out and a mate shook awake ([`crate::bodies`]) doesn't spring up as if nothing happened:
//!
//! * **Dazed.** Lying out cold in a takedown's pose, they come to sitting where they lie,
//!   slumped with a hand to the head (the animation's `come_to_sitting`, its round 80, from
//!   their side or their face); one not lying so gets up off the ground ([`RISE_S`]) and sits
//!   straight back down (`slumped`).
//! * **Helped up.** The one who woke them squats at their right side ([`clip::HELPER_AT`],
//!   facing the same way), draws their arm over his shoulders and gets them up
//!   (`help_up` and `helped_up` on one frame, [`clip::HELP_UP_SECS`]).
//! * **Walked on.** The two walk on together, the hurt one leaning on the helper (its root
//!   kept at [`clip::SUPPORTED_AT`] of his, the helper slowed to [`clip::SUPPORT_SPEED`]), to
//!   the watch post if one is within [`TO_POST_M`], else a few steps on to the side; there he
//!   lets go, and both keep watch the rest of the night ([`crate::watch`], `roused`). Story
//!   event `helped_up` (actor the helper, target the hurt one).
//!
//! A blow to either, or either going down again, ends it where they stand.

use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::StoryEvent;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::physics::CharacterController;
use engine_anim::build::humanoid as clip;
use engine_npc::{NpcBrain, NpcMotor, NpcOrder};
use serde_json::json;

/// Getting up off the ground takes this long (the get-up clips, 2.4 s, and their fades).
pub const RISE_S: f32 = 2.7;
/// Sitting down slumped takes this long (the animation's `slump_down`, 1.8 s, and its fade).
pub const SIT_S: f32 = 2.2;
/// They sit this long, dazed, before the helper gets them up.
pub const DAZED_S: f32 = 1.5;
/// A watch post this near is where they are walked to (m) ...
pub const TO_POST_M: f64 = 40.0;
/// ... else this far on (m).
pub const ON_M: f64 = 6.0;
/// Arrived this near (m); a walk not done in this long is given up where it is (s).
const THERE_M: f64 = 1.4;
const WALK_FOR_S: f32 = 70.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpPhase {
    /// Getting up off the ground.
    Rising,
    /// Sitting down slumped, and sitting.
    Sitting,
    /// The helper getting them up.
    HelpingUp,
    /// Walking on together.
    Walking,
}

/// A helper getting someone dazed up and walking them on (on the helper).
#[derive(Component, Debug, Clone)]
pub struct Helping {
    pub hurt: Entity,
    pub phase: HelpPhase,
    pub t: f32,
    /// Where they are walked to (feet).
    pub to: DVec3,
    /// The hurt one's order before they were taken down (given back at the end).
    order: Option<NpcOrder>,
    motor: Option<NpcMotor>,
    controller: Option<CharacterController>,
    active: Option<bool>,
}

/// One being helped (on the hurt one): by whom.
#[derive(Component, Debug, Clone, Copy)]
pub struct Helped {
    pub by: Entity,
}

/// Whether `e`, lying out cold, comes to sitting when they come round (a mate is helping
/// them, and the animation has the clips): takedown.rs sits them up instead of standing them.
pub fn sits_up(world: &World, e: Entity) -> bool {
    world.get::<Helped>(e).is_some()
        && world
            .get_resource::<engine_anim::AnimationLibrary>()
            .is_none_or(|l| l.clip(clip::SIT_UP_CLIPS[0]).is_some())
}

/// Whether `e` is helping someone or being helped.
pub fn helping(world: &World, e: Entity) -> bool {
    world.get::<Helping>(e).is_some() || world.get::<Helped>(e).is_some()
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

fn hold(world: &mut World, e: Entity, at: DVec3) {
    if let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(NpcOrder::Hold { at });
    }
}

fn place(world: &mut World, e: Entity, at: DVec3, face: Vec3) {
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation = at;
        if let Some(r) = engine::core::transform::look_rotation(face, Vec3::Y) {
            t.rotation = r;
        }
    }
}

/// The nearest watch post to `p` within [`TO_POST_M`] (feet).
fn post_near(world: &mut World, p: DVec3) -> Option<DVec3> {
    let mut q = world.query::<(&Name, &Transform)>();
    q.iter(world)
        .filter(|(n, _)| n.as_str().ends_with("watch post"))
        .map(|(_, t)| t.translation)
        .filter(|t| t.distance(p) <= TO_POST_M)
        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
}

/// `helper` has just shaken `hurt` awake: they will sit down dazed and be helped up.
pub fn begin(world: &mut World, helper: Entity, hurt: Entity) {
    if world.get_entity(helper).is_err() || world.get_entity(hurt).is_err() {
        return;
    }
    let (Some(hp), Some(fp)) = (frame(world, hurt), frame(world, helper)) else {
        return;
    };
    let order = world
        .get::<crate::takedown::TakenDown>(hurt)
        .and_then(|t| t.order);
    let to = post_near(world, hp.0).unwrap_or_else(|| {
        // On to the side the helper came from.
        let away = (fp.0 - hp.0).with_y(0.0).normalize_or(hp.1.as_dvec3());
        hp.0 + away * ON_M
    });
    hold(world, helper, fp.0);
    hold(world, hurt, hp.0);
    world.entity_mut(hurt).insert(Helped { by: helper });
    world.entity_mut(helper).insert(Helping {
        hurt,
        phase: HelpPhase::Rising,
        t: 0.0,
        to,
        order,
        motor: None,
        controller: None,
        active: None,
    });
}

/// Ends a help where they stand: both let go, the hurt one's walking and order given back.
fn end(world: &mut World, helper: Entity, h: &Helping, arrived: bool) {
    world.entity_mut(helper).remove::<Helping>();
    for (e, p) in [(helper, clip::SUPPORTING), (h.hurt, clip::SUPPORTED)] {
        if world.get_entity(e).is_ok() {
            param(world, e, p, 0.0);
        }
    }
    if world.get_entity(h.hurt).is_ok() {
        param(world, h.hurt, clip::SLUMPED, 0.0);
        let mut e = world.entity_mut(h.hurt);
        // (Only this helper's hold on them: another may have taken them up since.)
        if e.get::<Helped>().is_some_and(|w| w.by == helper) {
            e.remove::<Helped>();
        }
        if let Some(c) = h.controller {
            e.insert(c);
        }
        if let (Some(a), Some(mut n)) = (h.active, e.get_mut::<engine_npc::Npc>()) {
            n.active = a;
        }
        if let Some(mut b) = e.get_mut::<NpcBrain>() {
            b.order = h.order;
        }
    }
    if world.get_entity(helper).is_ok() {
        if let Some(m) = h.motor {
            world.entity_mut(helper).insert(m);
        }
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": helper.to_bits(), "off": true}),
        );
        if let Some(mut b) = world.get_mut::<NpcBrain>(helper)
            && matches!(
                b.order,
                Some(NpcOrder::Hold { .. } | NpcOrder::MoveTo { .. })
            )
        {
            b.order = None;
        }
    }
    if arrived {
        world.write_message(StoryEvent {
            kind: "helped_up".into(),
            actor: Some(helper),
            target: Some(h.hurt),
            ..Default::default()
        });
    }
    for e in [helper, h.hurt] {
        if world.get_entity(e).is_ok() {
            crate::watch::watchful(world, e, "roused");
        }
    }
}

/// Down, out cold or dead again, or carried off.
fn out_of_it(world: &World, e: Entity) -> bool {
    world.get::<Transform>(e).is_none()
        || crate::bodies::body(world, e).is_some()
        || crate::bodies::hidden(world, e)
        || crate::bodies::carrying(world) == Some(e)
        || crate::drag::dragging(world) == Some(e)
        || engine_rpg::takedowns::senseless(world, e)
}

/// The dazed sit down, are helped up and walked on (`Update`, after takedown's `come_to`).
fn help(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Helping)> = world
        .query::<(Entity, &Helping)>()
        .iter(world)
        .map(|(e, h)| (e, h.clone()))
        .collect();
    for (helper, mut h) in all {
        h.t += dt;
        let rising = h.phase == HelpPhase::Rising;
        // Down again (a blow, a takedown): it ends where they are. Still coming to is not that.
        if out_of_it(world, helper) || (!rising && out_of_it(world, h.hurt)) {
            end(world, helper, &h, false);
            continue;
        }
        let (Some(hurt_at), Some(help_at)) = (frame(world, h.hurt), frame(world, helper)) else {
            end(world, helper, &h, false);
            continue;
        };
        let k = crate::takedown::scale(world, h.hurt);
        match h.phase {
            HelpPhase::Rising => {
                hold(world, h.hurt, hurt_at.0);
                hold(world, helper, help_at.0);
                let sat = world
                    .get::<AnimationParams>(h.hurt)
                    .is_some_and(|p| p.get(clip::SLUMPED) >= 0.5);
                if sat && crate::bodies::body(world, h.hurt).is_none() {
                    // Come to sitting where they lay (takedown.rs): slumped as they sit up.
                    h.phase = HelpPhase::Sitting;
                    h.t = SIT_S - clip::SIT_UP_SECS;
                } else if h.t >= RISE_S && crate::bodies::body(world, h.hurt).is_none() {
                    param(world, h.hurt, clip::SLUMPED, 1.0);
                    h.phase = HelpPhase::Sitting;
                    h.t = 0.0;
                } else if h.t > RISE_S + 20.0 {
                    end(world, helper, &h, false);
                    continue;
                }
            }
            HelpPhase::Sitting => {
                hold(world, h.hurt, hurt_at.0);
                if h.t >= SIT_S + DAZED_S {
                    // At their right side facing the same way; their walking put by.
                    let at = in_frame(hurt_at.0, hurt_at.1, clip::HELPER_AT * k);
                    place(world, helper, at, hurt_at.1);
                    hold(world, helper, at);
                    trigger(world, helper, clip::HELP_UP);
                    trigger(world, h.hurt, clip::HELPED_UP);
                    param(world, h.hurt, clip::SLUMPED, 0.0);
                    param(world, h.hurt, clip::SUPPORTED, 1.0);
                    param(world, helper, clip::SUPPORTING, 1.0);
                    let mut e = world.entity_mut(h.hurt);
                    h.controller = e.take::<CharacterController>();
                    h.active = e.get_mut::<engine_npc::Npc>().map(|mut n| {
                        let was = n.active;
                        n.active = false;
                        was
                    });
                    h.phase = HelpPhase::HelpingUp;
                    h.t = 0.0;
                }
            }
            HelpPhase::HelpingUp => {
                let at = in_frame(help_at.0, help_at.1, clip::SUPPORTED_AT * k);
                place(world, h.hurt, at, help_at.1);
                if h.t >= clip::HELP_UP_SECS {
                    // Slowed to the pace of two, and off.
                    h.motor = world.get::<NpcMotor>(helper).copied();
                    if let Some(mut m) = world.get_mut::<NpcMotor>(helper) {
                        let pace = clip::SUPPORT_SPEED * k;
                        m.walk_speed = m.walk_speed.min(pace);
                        m.run_speed = m.run_speed.min(pace);
                        m.sprint_speed = m.sprint_speed.min(pace);
                    }
                    let face = (h.to - help_at.0)
                        .with_y(0.0)
                        .normalize_or(help_at.1.as_dvec3());
                    let ok = call_api(
                        world,
                        "npc.errand",
                        json!({"who": helper.to_bits(), "task": "go_to",
                               "at": [h.to.x, h.to.y, h.to.z],
                               "facing": [h.to.x + face.x, h.to.y, h.to.z + face.z],
                               "run": false, "name": "rpg.help_along"}),
                    )
                    .is_ok();
                    if !ok && let Some(mut b) = world.get_mut::<NpcBrain>(helper) {
                        b.order = Some(NpcOrder::MoveTo { at: h.to });
                    }
                    h.phase = HelpPhase::Walking;
                    h.t = 0.0;
                }
            }
            HelpPhase::Walking => {
                let at = in_frame(help_at.0, help_at.1, clip::SUPPORTED_AT * k);
                place(world, h.hurt, at, help_at.1);
                hold(world, h.hurt, at);
                let there = (help_at.0 - h.to).with_y(0.0).length() <= THERE_M;
                if there || h.t > WALK_FOR_S {
                    end(world, helper, &h, there);
                    continue;
                }
            }
        }
        world.entity_mut(helper).insert(h);
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, help.after(crate::takedown::come_to));
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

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
        crate::searches::register(&mut app);
        crate::watch::register(&mut app);
        crate::bodies::register(&mut app);
        register(&mut app);
        app
    }

    fn fighter(app: &mut App, name: &str, p: DVec3, facing: Vec3) -> Entity {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p)
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, facing)),
                engine_rpg::Vitals::default(),
                NpcBrain::default(),
                NpcMotor::default(),
                crate::people::Person {
                    id: name.to_lowercase(),
                },
            ))
            .id()
    }

    fn params(app: &App, e: Entity, n: &str) -> f32 {
        app.world
            .get::<AnimationParams>(e)
            .map_or(0.0, |p| p.get(n))
    }

    /// Shaken awake, the hurt one gets up and sits down slumped; the helper gets them up at
    /// their side, and they walk on together to the watch post, the hurt one at the helper's
    /// side; there both let go and keep watch.
    #[test]
    fn one_shaken_awake_sits_down_dazed_and_is_helped_up_and_walked_to_the_post() {
        let mut app = app();
        app.world.spawn((
            Name::new("westend watch post"),
            Transform::from_translation(DVec3::new(12.0, 0.0, 0.0)),
            GlobalTransform::default(),
        ));
        let hurt = fighter(&mut app, "Aldo", DVec3::ZERO, Vec3::NEG_Z);
        let helper = fighter(&mut app, "Brannoc", DVec3::new(0.8, 0.0, 0.4), Vec3::NEG_Z);
        let motor = *app.world.get::<NpcMotor>(helper).unwrap();
        begin(&mut app.world, helper, hurt);
        assert_eq!(
            app.world.get::<Helping>(helper).unwrap().to,
            DVec3::new(12.0, 0.0, 0.0),
            "to the post"
        );
        app.update_n((RISE_S / 0.05) as usize + 2);
        assert_eq!(params(&app, hurt, clip::SLUMPED), 1.0, "sat down dazed");
        app.update_n(((SIT_S + DAZED_S) / 0.05) as usize + 2);
        assert_eq!(
            app.world.get::<Helping>(helper).unwrap().phase,
            HelpPhase::HelpingUp
        );
        // At the hurt one's right side, facing the same way.
        let at = app.world.get::<Transform>(helper).unwrap().translation;
        let want = clip::HELPER_AT.as_dvec3();
        assert!(at.distance(want) < 0.01, "{at} not {want}");
        assert_eq!(params(&app, hurt, clip::SUPPORTED), 1.0);
        assert_eq!(params(&app, helper, clip::SUPPORTING), 1.0);
        assert_eq!(params(&app, hurt, clip::SLUMPED), 0.0);
        app.update_n((clip::HELP_UP_SECS / 0.05) as usize + 2);
        assert_eq!(
            app.world.get::<Helping>(helper).unwrap().phase,
            HelpPhase::Walking
        );
        assert!(app.world.get::<NpcMotor>(helper).unwrap().walk_speed <= clip::SUPPORT_SPEED);
        // Walked on (no NPC AI here: put on the way): the hurt one rides at the helper's side.
        app.world.get_mut::<Transform>(helper).unwrap().translation = DVec3::new(6.0, 0.0, 0.0);
        app.update();
        let b = app.world.get::<Transform>(hurt).unwrap().translation;
        let f = crate::flow::facing(&app.world, helper);
        let want = in_frame(DVec3::new(6.0, 0.0, 0.0), f, clip::SUPPORTED_AT);
        assert!(b.distance(want) < 0.01, "{b} not {want}");
        // At the post they let go.
        app.world.get_mut::<Transform>(helper).unwrap().translation = DVec3::new(11.5, 0.0, 0.0);
        app.update_n(2);
        assert!(!helping(&app.world, helper) && !helping(&app.world, hurt));
        assert_eq!(params(&app, hurt, clip::SUPPORTED), 0.0);
        assert_eq!(*app.world.get::<NpcMotor>(helper).unwrap(), motor);
        assert!(crate::watch::is_watchful(&app.world, hurt));
        assert!(crate::watch::is_watchful(&app.world, helper));
    }

    /// One knocked out on their face and shaken awake comes to sitting where they lay (no
    /// getting up first): slumped at once, sat back where the chest was, then helped up.
    #[test]
    fn one_out_cold_on_their_face_comes_to_sitting_and_is_helped_up() {
        let mut app = app();
        let hurt = fighter(&mut app, "Aldo", DVec3::ZERO, Vec3::NEG_Z);
        app.world
            .entity_mut(hurt)
            .insert(crate::takedown::TakenDown {
                how: engine_rpg::takedowns::How::Knockout,
                lying: true,
                in_bed: false,
                order: None,
                cold: true,
            });
        let helper = fighter(&mut app, "Brannoc", DVec3::new(0.8, 0.0, 0.4), Vec3::NEG_Z);
        begin(&mut app.world, helper, hurt);
        assert!(sits_up(&app.world, hurt));
        app.update_n(2);
        assert!(
            app.world.get::<crate::takedown::TakenDown>(hurt).is_none(),
            "come to"
        );
        assert_eq!(params(&app, hurt, clip::SLUMPED), 1.0, "sat up slumped");
        assert_eq!(
            app.world.get::<Helping>(helper).unwrap().phase,
            HelpPhase::Sitting
        );
        let at = app.world.get::<Transform>(hurt).unwrap().translation;
        let want = in_frame(DVec3::ZERO, Vec3::NEG_Z, clip::SIT_UP_MOVE[1]);
        assert!(at.distance(want) < 0.01, "{at} not {want}");
        app.update_n(((clip::SIT_UP_SECS + DAZED_S) / 0.05) as usize + 2);
        assert_eq!(
            app.world.get::<Helping>(helper).unwrap().phase,
            HelpPhase::HelpingUp
        );
    }

    /// Knocked down again on the way, the help ends where they are.
    #[test]
    fn a_blow_on_the_way_ends_the_help() {
        let mut app = app();
        let hurt = fighter(&mut app, "Aldo", DVec3::ZERO, Vec3::NEG_Z);
        let helper = fighter(&mut app, "Brannoc", DVec3::new(0.8, 0.0, 0.4), Vec3::NEG_Z);
        begin(&mut app.world, helper, hurt);
        app.update_n(((RISE_S + SIT_S + DAZED_S) / 0.05) as usize + 4);
        assert!(app.world.get::<Helping>(helper).is_some());
        app.world
            .get_mut::<engine_rpg::Vitals>(helper)
            .unwrap()
            .health = 0.0;
        app.update();
        assert!(app.world.get::<Helping>(helper).is_none());
        assert_eq!(params(&app, hurt, clip::SUPPORTED), 0.0);
    }
}
