//! Takedowns from behind as the hero does them (the rules in `engine_rpg::takedowns`).
//!
//! Crouched at someone's back (or by a sleeper), E opens the screen behind them (thief.rs's
//! pockets screen, with the three takedowns over the pockets). Picking one plays the animation
//! module's paired clips (`engine_anim::build::humanoid::Takedown`): the victim stands
//! [`TAKEDOWN_BEHIND`] ahead of the hero (× the hero's height / 1.8), both facing the same way,
//! held where they stand, and both clips start on the same frame.
//!
//! * The move lands at the clip's moment: the choke when the body goes limp (`choke_limp`),
//!   the knockout when the fist comes down (`ko_hit`), the knife when the body is down on its
//!   side (`lethal_down`, so the death's limp body takes over a body already lying), each with
//!   its clip time as the fallback.
//! * Out cold, the body stays in the clip's lying pose ([`TakenDown`]; brews.rs lays limp only
//!   the other senseless), held where it lies, for its hours; when it comes to it gets up
//!   (`get_up_back` from the choke's side, `get_up_front` from the knockout's face, the root
//!   first moved under the hips) and goes back to what it was doing. Killed, it dies as any
//!   body does.
//! * A miss: the knockout's blow still comes down (and glances off); a choke or a knife that
//!   fails plays nothing; either way they are struck at once and turn on the hero.
//! * A sleeper (no back to come at): the hero turns to them and it lands at once, no clips;
//!   the body stays limp where it lies.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationEvent, AnimationTrigger, BodyRequest};
use engine::world::{MindEffect, MindKind};
use engine_anim::build::humanoid::{
    CHOKE_LIMP_AT, GET_UP_FRONT_HIPS, KO_HIT_AT, KO_LIES_AT, LETHAL_DOWN_AT, TAKEDOWN_BEHIND,
    Takedown,
};
use engine_npc::{NpcBrain, NpcOrder, NpcVitals};
use engine_rpg::takedowns::{self, How, Outcome};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;
use crate::thief::{POCKETS_SCREEN, Pocketing};

/// The animation's takedown for the rules'.
pub fn clip_of(how: How) -> Takedown {
    match how {
        How::Choke => Takedown::Choke,
        How::Knockout => Takedown::Knockout,
        How::Lethal => Takedown::Lethal,
    }
}

/// A body's height over the clips' 1.8 m.
pub(crate) fn scale(world: &World, e: Entity) -> f32 {
    world
        .get::<BodyRequest>(e)
        .and_then(|b| b.height)
        .map_or(1.0, |h| (h / 1.8).clamp(0.5, 1.5))
}

/// Where the hero's feet stand behind theirs, m (the clips' pair spacing, the hero's size).
pub fn behind_m(world: &World, h: Entity) -> f64 {
    f64::from(TAKEDOWN_BEHIND * scale(world, h))
}

/// The clip's moment the move lands at, and its time in the clip, s.
pub fn land_at(how: How) -> (&'static str, f32) {
    match how {
        How::Choke => ("choke_limp", CHOKE_LIMP_AT),
        How::Knockout => ("ko_hit", KO_HIT_AT),
        How::Lethal => ("lethal_down", LETHAL_DOWN_AT),
    }
}

/// A miss without a clip lands this soon, s.
const MISS_AT: f32 = 0.25;

/// A body a takedown left lying in the clip's pose (or limp, a sleeper), held where it lies
/// until it comes to; then it gets up and goes back to its order.
#[derive(Component, Debug, Clone, Copy)]
pub struct TakenDown {
    pub how: How,
    /// In the clip's lying pose (else limp, the brews' way).
    pub lying: bool,
    /// The order they had before they were held.
    pub order: Option<NpcOrder>,
    /// Out cold has taken hold (the potions begin it a tick late).
    pub cold: bool,
}

/// Whether `e` lies in a takedown clip's pose (brews.rs leaves those be).
pub fn lying(world: &World, e: Entity) -> bool {
    world.get::<TakenDown>(e).is_some_and(|t| t.lying)
}

/// A takedown playing.
#[derive(Resource, Debug, Clone)]
pub struct TakingDown {
    pub victim: Entity,
    pub out: Outcome,
    pub t: f32,
    pub landed: bool,
    /// The clips are playing (not for a sleeper, nor a missed choke or knife).
    pub clips: bool,
    /// The order the victim had before they were held.
    pub order: Option<NpcOrder>,
}

impl TakingDown {
    /// The clip's moment it lands at (if the clips play), and when, s.
    fn lands(&self) -> (Option<&'static str>, f32) {
        if self.clips {
            let (cue, at) = land_at(self.out.how);
            (Some(cue), at)
        } else {
            (None, MISS_AT)
        }
    }

    /// When it lets go, s.
    fn ends(&self) -> f32 {
        if self.clips {
            clip_of(self.out.how).secs() + 0.3
        } else {
            MISS_AT + 0.3
        }
    }
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "dagger", title, text, 4.5);
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// The screen's choice (`rpg.takedown:<how>`): the takedown on whoever's back the screen is at.
pub fn choose(world: &mut World, how: &str) -> Result<(), String> {
    let how = How::parse(how).ok_or("no such takedown")?;
    let p = world
        .get_resource::<Pocketing>()
        .cloned()
        .ok_or("nobody before you")?;
    let h = hero(world).ok_or("no player")?;
    let out = takedowns::resolve(world, h, p.victim, how, p.moment, None)?;
    world.remove_resource::<Pocketing>();
    screens::hide(world, POCKETS_SCREEN, false);
    start(world, h, p.victim, out);
    Ok(())
}

/// Starts a decided takedown: the hero at their back, the victim held, the clips.
pub fn start(world: &mut World, h: Entity, victim: Entity, out: Outcome) {
    if world.contains_resource::<TakingDown>() {
        return;
    }
    let Some(vt) = world.get::<Transform>(victim).copied() else {
        return;
    };
    let face = (vt.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let sleeper = takedowns::senseless(world, victim);
    if sleeper {
        // A sleeper: no back to come at; only turned to them.
        let me = world
            .get::<Transform>(h)
            .map_or(vt.translation, |t| t.translation);
        let to = (vt.translation - me).as_vec3().with_y(0.0);
        crate::flow::face(world, h, to.normalize_or(face));
    } else {
        let feet = vt.translation - (face * behind_m(world, h) as f32).as_dvec3();
        crate::flow::place_hero(world, h, feet, face);
    }
    // The pair: both clips on this frame (a missed knockout's blow still falls; a missed
    // choke or knife has no clip to play).
    let clips = !sleeper && (out.worked || out.how == How::Knockout);
    let kind = clip_of(out.how);
    // Held where they stand, too slow to turn (until it lands).
    let order = world.get::<NpcBrain>(victim).and_then(|b| b.order);
    if let Some(mut b) = world.get_mut::<NpcBrain>(victim) {
        b.order = Some(NpcOrder::Hold { at: vt.translation });
    }
    world.write_message(MindEffect {
        target: victim,
        kind: MindKind::Calm,
        secs: kind.secs() + 0.5,
        source: Some(h),
    });
    if clips {
        trigger(world, h, kind.attacker_clip());
        if out.worked {
            trigger(world, victim, kind.victim_clip());
        }
    }
    world.insert_resource(TakingDown {
        victim,
        out,
        t: 0.0,
        landed: false,
        clips,
        order,
    });
}

/// Lands it: the rules' consequences, and the word.
fn land(world: &mut World, h: Entity, td: &TakingDown) {
    takedowns::land(world, h, td.victim, &td.out);
    let name = name_of(world, td.victim);
    let o = &td.out.odds;
    let heard = match o.noise {
        "quiet" => "Nobody heard it.".to_string(),
        n => format!(
            "{} carried {} m.",
            crate::thief::first_up(n.to_string()),
            o.noise_m
        ),
    };
    if td.out.worked {
        match td.out.how {
            How::Lethal => note(
                world,
                ToastKind::Bad,
                &format!("{name} is dead"),
                &format!("Killed with {}. {heard}", o.with),
            ),
            how => {
                let hours = td.out.hours.round().max(1.0);
                let what = if how == How::Choke {
                    "Choked".to_string()
                } else {
                    format!("Struck down with {}", o.with)
                };
                note(
                    world,
                    ToastKind::Good,
                    &format!("{name} is out cold"),
                    &format!("{what}: out for about {hours} hours. {heard}"),
                )
            }
        }
    } else {
        let title = match td.out.how {
            How::Choke => format!("{name} broke your hold"),
            How::Knockout => "The blow glanced off".to_string(),
            How::Lethal => format!("{name} twisted away"),
        };
        note(world, ToastKind::Bad, &title, "They know it was you.");
    }
}

/// The move playing: lands at the clip's moment or its time, then lets go; a body left out
/// cold stays held where it lies (`Update`).
fn play(world: &mut World, mut seen: Local<MessageCursor<AnimationEvent>>) {
    let evs: Vec<AnimationEvent> = world
        .get_resource::<Messages<AnimationEvent>>()
        .map(|m| seen.read(m).cloned().collect())
        .unwrap_or_default();
    let Some(mut td) = world.get_resource::<TakingDown>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<TakingDown>();
        return;
    };
    td.t += world.resource::<Time>().delta_secs();
    let (cue, at) = td.lands();
    let cued = cue.is_some_and(|c| {
        evs.iter()
            .any(|e| (e.entity == h || e.entity == td.victim) && e.name == c)
    });
    if !td.landed && (cued || td.t >= at) {
        td.landed = true;
        land(world, h, &td);
        if td.out.worked && td.out.how != How::Lethal {
            let sleeper = !td.clips;
            if let Ok(mut v) = world.get_entity_mut(td.victim) {
                v.insert(TakenDown {
                    how: td.out.how,
                    lying: !sleeper,
                    order: td.order,
                    cold: false,
                });
            }
        }
    }
    if td.t >= td.ends() || world.get_entity(td.victim).is_err() {
        // Out cold: held where they lie until they come to (see `come_to`).
        if world.get::<TakenDown>(td.victim).is_none()
            && let Some(mut b) = world.get_mut::<NpcBrain>(td.victim)
            && matches!(b.order, Some(NpcOrder::Hold { .. }))
        {
            b.order = td.order;
        }
        world.remove_resource::<TakingDown>();
        return;
    }
    world.insert_resource(td);
}

/// Whether `e` is down for good (dead, or out of the fight).
fn dead(world: &World, e: Entity) -> bool {
    world.get::<NpcVitals>(e).is_some_and(|v| v.downed)
        || world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
}

/// Bodies a takedown left out cold come to when the hours are up (or a blow wakes them): up
/// from the clip's lying pose, and back to their order (`Update`).
pub(crate) fn come_to(world: &mut World) {
    let bodies: Vec<(Entity, TakenDown)> = world
        .query::<(Entity, &TakenDown)>()
        .iter(world)
        .map(|(e, t)| (e, *t))
        .collect();
    for (e, mut td) in bodies {
        let cold = engine_rpg::potions::has(world, e, "out_cold");
        if cold && !td.cold {
            td.cold = true;
            world.entity_mut(e).insert(td);
            continue;
        }
        if cold || !td.cold || world.contains_resource::<TakingDown>() {
            continue;
        }
        world.entity_mut(e).remove::<TakenDown>();
        if dead(world, e) {
            continue;
        }
        if td.lying {
            let up = if td.how == How::Knockout {
                // Face down with the hips ahead of the feet: the root moved under them first.
                let s = scale(world, e);
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    let ahead = Vec3::new(0.0, 0.0, KO_LIES_AT.z - GET_UP_FRONT_HIPS.z) * s;
                    let d = (t.rotation * ahead).with_y(0.0);
                    t.translation += d.as_dvec3();
                }
                "get_up_front"
            } else {
                "get_up_back"
            };
            trigger(world, e, up);
        }
        if let Some(mut b) = world.get_mut::<NpcBrain>(e)
            && matches!(b.order, Some(NpcOrder::Hold { .. }))
        {
            b.order = td.order;
        }
    }
}

/// The tour's takedown on `victim`: from behind, and sure to work.
pub fn tour(world: &mut World, victim: Entity, how: How) {
    let Some(h) = hero(world) else { return };
    let m = engine_rpg::thievery::Moment {
        behind: true,
        ..crate::thief::moment(world, h, victim)
    };
    match takedowns::resolve(world, h, victim, how, m, Some(0.0)) {
        Ok(out) => start(world, h, victim, out),
        Err(why) => tracing::warn!("tour: takedown: {why}"),
    }
}

/// Whether a takedown is playing (the hands busy).
pub fn busy(world: &World) -> bool {
    world.contains_resource::<TakingDown>()
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (play, come_to).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;
    use engine_rpg::thievery::Moment;
    use serde_json::json;

    fn app() -> (App, Entity, Entity) {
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
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(2.0, 0.95, 2.0)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["strength", "agility"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        // Facing +X (their -Z turned to +X).
        let v = app
            .world
            .spawn((
                Name::new("Joss"),
                Transform::from_translation(DVec3::new(0.0, 0.0, 0.0))
                    .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
                engine_rpg::Vitals::default(),
                engine_rpg::Belongings::default(),
                NpcBrain::default(),
            ))
            .id();
        app.update();
        (app, h, v)
    }

    fn triggers(app: &App) -> Vec<(Entity, String)> {
        let m = app.world.resource::<Messages<AnimationTrigger>>();
        m.get_cursor()
            .read(m)
            .map(|t| (t.entity, t.name.clone()))
            .collect()
    }

    fn sure(app: &App, h: Entity, v: Entity, how: How, roll: f32) -> Outcome {
        let m = Moment {
            aware: 0.1,
            asleep: false,
            behind: true,
            light: 0.2,
        };
        takedowns::resolve(&app.world, h, v, how, m, Some(roll)).unwrap()
    }

    /// A choke steps the hero in at their back (the clips' spacing) facing the way they face,
    /// starts both clips on one frame, holds them, and leaves them out cold in the clip's
    /// lying pose when the body goes limp; held there until they come to, then up from their
    /// back and free.
    #[test]
    fn a_choke_from_behind_holds_them_and_puts_them_out() {
        let (mut app, h, v) = app();
        let out = sure(&app, h, v, How::Choke, 0.0);
        start(&mut app.world, h, v, out);
        let t = triggers(&app);
        assert!(t.contains(&(h, "takedown_choke".into())), "{t:?}");
        assert!(t.contains(&(v, "choked".into())), "{t:?}");
        app.update();
        let feet = app.world.get::<Transform>(h).unwrap().translation - DVec3::Y * 0.95;
        assert!(
            (feet - DVec3::new(-f64::from(TAKEDOWN_BEHIND), 0.0, 0.0)).length() < 0.05,
            "{feet}"
        );
        let f = crate::flow::facing(&app.world, h);
        assert!(f.dot(Vec3::X) > 0.99, "{f}");
        assert!(matches!(
            app.world.get::<NpcBrain>(v).unwrap().order,
            Some(NpcOrder::Hold { .. })
        ));
        assert!(!engine_rpg::potions::has(&app.world, v, "out_cold"));
        let at = land_at(How::Choke).1;
        app.update_n((at / 0.05) as usize + 2);
        assert!(engine_rpg::potions::has(&app.world, v, "out_cold"));
        assert!(lying(&app.world, v));
        app.update_n(((How::Choke.secs() - at) / 0.05) as usize + 10);
        assert!(!busy(&app.world));
        // Still held where they lie while out cold.
        assert!(matches!(
            app.world.get::<NpcBrain>(v).unwrap().order,
            Some(NpcOrder::Hold { .. })
        ));
        engine_rpg::potions::end(&mut app.world, v, "out_cold");
        app.update();
        app.update();
        assert!(app.world.get::<TakenDown>(v).is_none());
        assert!(app.world.get::<NpcBrain>(v).unwrap().order.is_none());
    }

    /// A knockout that glances off still brings the blow down (the hero's clip, not theirs)
    /// and lands at the blow; a failed choke plays nothing and lands at once. Neither leaves
    /// a body down, and both let them go.
    #[test]
    fn a_miss_lands_at_once_and_lets_them_go() {
        let (mut app, h, v) = app();
        let out = sure(&app, h, v, How::Knockout, 0.999);
        assert!(!out.worked);
        start(&mut app.world, h, v, out);
        let t = triggers(&app);
        assert!(t.contains(&(h, "takedown_knockout".into())), "{t:?}");
        assert!(!t.iter().any(|(e, _)| *e == v), "{t:?}");
        app.update_n((KO_HIT_AT / 0.05) as usize + 2);
        assert!(app.world.resource::<TakingDown>().landed);
        app.update_n(40);
        assert!(!busy(&app.world));
        assert!(app.world.get::<TakenDown>(v).is_none());
        assert!(app.world.get::<NpcBrain>(v).unwrap().order.is_none());

        let out = sure(&app, h, v, How::Choke, 0.999);
        start(&mut app.world, h, v, out);
        assert!(!triggers(&app).iter().any(|(_, n)| n == "takedown_choke"));
        app.update_n((MISS_AT / 0.05) as usize + 2);
        assert!(app.world.resource::<TakingDown>().landed);
        assert!(!engine_rpg::potions::has(&app.world, v, "out_cold"));
    }
}
