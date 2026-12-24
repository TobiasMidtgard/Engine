//! The cutpurse of the market square, and the hero who sees him at it.
//!
//! * **Col Fenner** (STAND-IN), who calls himself a tinker, lodges at the tavern (a straw
//!   pallet by the common room's hearth, his after the house shuts) and idles by the oak at the
//!   square's south-east corner ([`LEAN`]). He is NPC AI's cutpurse ([`engine_npc::cutpurse`],
//!   group `trade.cutpurse`): once a street player's crowd is rapt he sidles up behind someone
//!   at the back of the ring, waits for a laugh or a gasp, cuts the purse from their belt and
//!   strolls off. The strollers of the square ([`crate::busking`]) are marks too.
//! * **Seen.** A lift the hero sees ([`SEE_M`], within their view, or close by whatever way
//!   they face) is theirs to cry: "Cry 'Stop, thief!'" over the cutpurse while he slips away
//!   ([`SEEN_FOR_S`]). The cry raises the hue and cry after him (the law's, with the hero's
//!   shout for whoever is near to take up, the one robbed told), and he runs.
//! * **Seized.** Close enough to lay a hand on him ([`SEIZE_M`]) while he slips off or runs,
//!   "Seize the cutpurse": his hands go up ("I'll come quiet!"), and held a while the town
//!   gives him an afternoon in the stocks (NPC AI's justice, [`crate::stocks`]). The one robbed
//!   has their purse back and thanks the hero with a few chits ([`REWARD`]); the party hears
//!   of it (`thief_caught`, the rules' `justice`).
//!
//! As Robert Greene's "nip" of 1590s London, working the crowd round a juggler or a puppet
//! booth while every eye was on the show, and the cry of "Stop thief!" that went up when one
//! was taken in the act.

use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::interact::{Interact, Interactable};
use engine::world::{LineKind, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_npc::cutpurse::{Cutpurses, Job};
use engine_npc::law::{Crime, Crimes, HueAndCry, Told};
use engine_rpg::Belongings;
use serde::{Deserialize, Serialize};

use crate::flow::hero;
use crate::stage::Site;

/// His record.
pub const THIEF: &str = "col";
/// Where he idles between lifts: leaning on the planter of the oak at the square's
/// south-east corner (the square's angle, degrees; distance from the fountain, m), facing in.
pub const LEAN: (f64, f64) = (45.0, 19.75);
pub const LEAN_ROOM: &str = "market.oak";
/// A lift is seen this near (m) within the hero's view (the cosine of its half angle), or
/// this near whatever way they face.
pub const SEE_M: f64 = 15.0;
const SEE_COS: f32 = 0.34;
const CLOSE_M: f64 = 5.0;
/// The cry is the hero's this long after the lift (s), from this far (m).
pub const SEEN_FOR_S: f64 = 30.0;
const CRY_M: f32 = 30.0;
/// A hand on him from this near (m).
pub const SEIZE_M: f64 = 1.8;
/// The chits the one robbed gives the hero for their purse back.
pub const REWARD: u64 = 3;
const CRY: &str = "Cry \"Stop, thief!\"";
const SEIZE: &str = "Seize the cutpurse";
const HERO_CRIES: [&str; 2] = ["Stop, thief! He's cut that purse!", "Thief! Stop that man!"];
const COME_QUIET: &str = "All right, all right! I'll come quiet!";
const THANKS: &str = "My purse! Bless you, friend. Here, for your trouble.";
const GIVE_UP: &str = "give_up";

/// A lift the hero saw: who did it, to whom, when (the world's seconds), and whether they have
/// cried it.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Witnessed {
    pub thief: Entity,
    pub mark: Entity,
    pub at: f64,
    pub cried: bool,
}

/// The thieves the hero has laid hands on, saved.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct Collared {
    pub thieves: u32,
}

/// The use point over the cutpurse.
#[derive(Component, Debug, Clone, Copy)]
struct ThiefPoint;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn now(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn job(world: &World, thief: Entity) -> Option<Job> {
    world.get_resource::<Cutpurses>()?.job(thief)
}

/// Off with the purse: strolling away, or running from the hue.
fn away(job: Option<Job>) -> bool {
    matches!(job, Some(Job::Slipping { .. } | Job::Fleeing { .. }))
}

fn hue_up(world: &World, thief: Entity) -> bool {
    world
        .get_resource::<Crimes>()
        .is_some_and(|c| c.hue(thief).is_some())
}

/// The lift the hero saw, while it is still theirs to cry or act on.
fn seen(world: &World) -> Option<Witnessed> {
    let w = world.get_resource::<Witnessed>().copied()?;
    (now(world) - w.at < SEEN_FOR_S && (job(world, w.thief).is_some() || w.cried)).then_some(w)
}

/// His place by the oak (world frame, after the market).
pub fn build(world: &mut World) {
    let built = world
        .query::<&UseSpot>()
        .iter(world)
        .any(|s| s.room == LEAN_ROOM);
    if built {
        return;
    }
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let (a, r) = LEAN;
    let at = crate::busking::round(&site, a, r);
    let rad = a.to_radians();
    let facing = DVec3::new(-rad.cos(), 0.0, -rad.sin());
    let t = Transform::from_translation(at)
        .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z) as f32));
    world.spawn((
        Name::new("market oak lean"),
        t,
        GlobalTransform::from(t),
        UseSpot {
            kind: SpotKind::Lean,
            owner: format!("npc.{THIEF}"),
            hours: [0.0, 0.0],
            action: "lean".into(),
            room: LEAN_ROOM.into(),
        },
    ));
}

/// The lifts NPC AI's cutpurses make (story `cut_purse`): seen by the hero or not (`Update`).
fn witness(mut events: MessageReader<StoryEvent>, mut commands: Commands) {
    for ev in events.read() {
        if ev.kind != "cut_purse" {
            continue;
        }
        let (Some(thief), Some(mark)) = (ev.actor, ev.target) else {
            continue;
        };
        commands.queue(move |world: &mut World| {
            if saw(world, thief, mark) {
                tracing::info!("cutpurse: the hero saw {thief:?} cut a purse");
            }
        });
    }
}

/// Did the hero see `thief` cut `mark`'s purse just now? Remembered if so.
pub fn saw(world: &mut World, thief: Entity, mark: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    let (Some(me), Some(at)) = (pos(world, h), pos(world, thief)) else {
        return false;
    };
    let d = flat(me, at);
    let to = (at - me).with_y(0.0).normalize_or(DVec3::Z).as_vec3();
    let looking = crate::flow::facing(world, h).dot(to) >= SEE_COS;
    if d > SEE_M || (!looking && d > CLOSE_M) {
        return false;
    }
    let at = now(world);
    world.insert_resource(Witnessed {
        thief,
        mark,
        at,
        cried: false,
    });
    true
}

/// The hue and cry after `thief` (raised if it isn't), with a shout from `from` for whoever
/// is near to take up, and the one robbed told.
fn raise(world: &mut World, thief: Entity, mark: Entity, from: DVec3) {
    let Some(at) = pos(world, thief) else { return };
    let t = now(world);
    let mut c = world.resource_mut::<Crimes>();
    match c.hues.iter_mut().find(|x| x.culprit == thief) {
        Some(x) => {
            x.last_seen = (at, t);
            x.shouts.push((from, t));
        }
        None => c.hues.push(HueAndCry {
            culprit: thief,
            crime: Crime::Theft,
            place: String::new(),
            began: t,
            last_seen: (at, t),
            shouts: vec![(from, t)],
            fetching: None,
            accosted: false,
            resisted: false,
            sanctuary: false,
            search: Vec::new(),
            rings: 0,
        }),
    }
    c.told.push(Told {
        culprit: thief,
        crime: Crime::Theft,
        item: "purse".into(),
        felt: Some(mark),
    });
}

/// The hero cries the lift they saw: the hue raised after the cutpurse. False with no lift
/// seen, or cried already.
pub fn cry(world: &mut World, h: Entity) -> bool {
    let Some(w) = seen(world).filter(|w| !w.cried) else {
        return false;
    };
    let Some(me) = pos(world, h) else {
        return false;
    };
    world.init_resource::<Crimes>();
    raise(world, w.thief, w.mark, me);
    let name = name_of(world, h);
    let line = HERO_CRIES[(w.at as usize) % HERO_CRIES.len()];
    world.write_message(SpokenLine {
        kind: LineKind::Shout,
        ..SpokenLine::new(h, name, line)
    });
    world.write_message(StoryEvent {
        kind: "cried_thief".into(),
        actor: Some(h),
        target: Some(w.thief),
        item: "purse".into(),
        ..Default::default()
    });
    world.insert_resource(Witnessed { cried: true, ..w });
    true
}

/// The hero lays hands on the cutpurse, close by while he gets away with a purse they saw him
/// cut or the hue is after him: hands up, held for the town's justice, the purse back. False
/// otherwise.
pub fn seize(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let w = seen(world);
    let Some((thief, at)) = world
        .get_resource::<Cutpurses>()
        .map(|c| {
            c.at_work
                .iter()
                .filter(|x| away(x.job))
                .map(|x| x.who)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .into_iter()
        .filter(|&t| w.is_some_and(|w| w.thief == t) || hue_up(world, t))
        .filter_map(|t| pos(world, t).map(|p| (t, p)))
        .filter(|(_, p)| flat(*p, me) <= SEIZE_M)
        .min_by(|a, b| flat(a.1, me).total_cmp(&flat(b.1, me)))
    else {
        return false;
    };
    let mark = w.filter(|w| w.thief == thief).map(|w| w.mark).or_else(|| {
        world
            .get_resource::<Cutpurses>()
            .and_then(|c| c.lifted.iter().rev().find(|l| l.0 == thief).map(|l| l.1))
    });
    world.init_resource::<Crimes>();
    if !hue_up(world, thief) {
        raise(world, thief, mark.unwrap_or(h), me);
    }
    let t = now(world);
    let haul = world
        .get_resource_mut::<Cutpurses>()
        .and_then(|mut c| {
            let x = c.at_work.iter_mut().find(|x| x.who == thief)?;
            x.job = Some(Job::Caught {
                since: t,
                at,
                by: Some(h),
            });
            Some(x.haul)
        })
        .unwrap_or(0);
    let name = name_of(world, thief);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(thief, name, COME_QUIET)
    });
    world.write_message(AnimationTrigger {
        entity: thief,
        name: GIVE_UP.into(),
    });
    for (kind, actor, target) in [("seized", thief, h), ("thief_caught", h, thief)] {
        world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target: Some(target),
            item: "purse".into(),
            amount: f64::from(haul),
            ..Default::default()
        });
    }
    // The purse back to the one robbed, who thanks the hero for it.
    if let Some(m) = mark.filter(|&m| m != h && world.get_entity(m).is_ok()) {
        let name = name_of(world, m);
        world.write_message(SpokenLine {
            kind: LineKind::Bark,
            to: Some(h),
            ..SpokenLine::new(m, name, THANKS)
        });
        if let Some(mut b) = world.get_mut::<Belongings>(h) {
            b.chits += REWARD;
            b.dirty = true;
        }
    }
    world.resource_mut::<Collared>().thieves += 1;
    world.remove_resource::<Witnessed>();
    true
}

/// What the hero may do about a cutpurse now: seize him (close by as he gets away) or cry the
/// lift they saw; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(&'static str, DVec3, f32)> {
    let h = hero(world)?;
    let me = pos(world, h)?;
    let w = seen(world);
    let thieves: Vec<Entity> = world
        .get_resource::<Cutpurses>()
        .map(|c| {
            c.at_work
                .iter()
                .filter(|x| away(x.job))
                .map(|x| x.who)
                .collect()
        })
        .unwrap_or_default();
    for t in thieves {
        let known = w.is_some_and(|w| w.thief == t) || hue_up(world, t);
        if let Some(p) = pos(world, t)
            && known
            && flat(p, me) <= SEIZE_M + 0.6
        {
            return Some((SEIZE, p + DVec3::Y * 0.4, (SEIZE_M + 0.6) as f32));
        }
    }
    let w = w.filter(|w| !w.cried)?;
    let p = pos(world, w.thief)?;
    Some((CRY, p + DVec3::Y * 0.4, CRY_M))
}

/// The use point over the cutpurse: one prompt at a time (`Update`).
fn prompts(world: &mut World) {
    if world
        .get_resource::<Witnessed>()
        .is_some_and(|w| now(world) - w.at >= SEEN_FOR_S)
    {
        world.remove_resource::<Witnessed>();
    }
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<ThiefPoint>>()
        .iter(world)
        .next();
    let e = match (found, want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("cutpurse use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                ThiefPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new(CRY).reach(CRY_M)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some((_, at, _)) = want {
        let t = Transform::from_translation(at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let on = want.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
        if let Some((verb, _, reach)) = want {
            if i.verb != verb {
                i.verb = verb.to_string();
            }
            if i.reach_m != reach {
                i.reach_m = reach;
            }
        }
    }
}

/// The use key on the cutpurse's use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<&Interactable, With<ThiefPoint>>,
) {
    for u in used.read() {
        let Ok(i) = points.get(u.target) else {
            continue;
        };
        let (actor, seizing) = (u.actor, i.verb == SEIZE);
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            let done = if seizing {
                seize(world, actor)
            } else {
                cry(world, actor)
            };
            if !done {
                tracing::debug!("cutpurse: nothing to cry or seize");
            }
        });
    }
}

/// The cutpurses at work and what they do, the hue, what the hero saw and has done, for the
/// tour's log.
pub fn summary(world: &mut World) -> String {
    let jobs: Vec<String> = world
        .get_resource::<Cutpurses>()
        .map(|c| {
            c.at_work
                .iter()
                .map(|x| {
                    let job = match x.job {
                        None => "about his day",
                        Some(Job::Going { .. }) => "going to a mark",
                        Some(Job::Lingering { .. }) => "lingering",
                        Some(Job::Lifting { .. }) => "lifting",
                        Some(Job::Slipping { .. }) => "slipping off",
                        Some(Job::Fleeing { .. }) => "fleeing",
                        Some(Job::Caught { .. }) => "caught",
                    };
                    format!("{} {job}, lifts {} haul {}", x.id, x.lifts, x.haul)
                })
                .collect()
        })
        .unwrap_or_default();
    let hues = world.get_resource::<Crimes>().map_or(0, |c| c.hues.len());
    let seen = world.get_resource::<Witnessed>().copied();
    let collared = world.resource::<Collared>().thieves;
    let h = hero(world);
    let chits = h.and_then(|h| world.get::<Belongings>(h).map(|b| b.chits));
    let offered = offer(world).map(|o| o.0);
    format!(
        "cutpurses {jobs:?}, hues {hues}, seen {seen:?}, offered {offered:?}, collared \
         {collared}, chits {chits:?}"
    )
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Collared>()
        .init_resource::<Cutpurses>()
        .init_resource::<Crimes>()
        .save_resource::<Collared>()
        .add_systems(Update, (witness, prompts, use_point).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_npc::cutpurse::Work;
    use std::f32::consts::PI;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        app.add_message::<StoryEvent>()
            .add_message::<SpokenLine>()
            .add_message::<AnimationTrigger>();
        app.insert_resource(Site::VALLEY);
        register(&mut app);
        build(&mut app.world);
        app
    }

    fn verb(app: &mut App) -> Option<String> {
        app.world
            .query::<(&ThiefPoint, &Interactable)>()
            .iter(&app.world)
            .find(|(_, i)| i.enabled)
            .map(|(_, i)| i.verb.clone())
    }

    fn set_job(app: &mut App, thief: Entity, job: Job) {
        let mut c = app.world.resource_mut::<Cutpurses>();
        match c.at_work.iter_mut().find(|x| x.who == thief) {
            Some(x) => x.job = Some(job),
            None => c.at_work.push(Work {
                who: thief,
                id: format!("npc.{THIEF}"),
                job: Some(job),
                day: 0,
                lifts: 1,
                marks: Vec::new(),
                next_try: 0.0,
                low: false,
                haul: 4,
            }),
        }
    }

    /// His lean by the oak is his, at the square's corner facing in; his record keeps a
    /// cutpurse's day about the market and the tavern, with a bed of his own there.
    #[test]
    fn the_cutpurse_idles_by_the_oak_and_lodges_at_the_tavern() {
        let mut app = app();
        let spots: Vec<UseSpot> = app
            .world
            .query::<&UseSpot>()
            .iter(&app.world)
            .cloned()
            .collect();
        assert_eq!(spots.len(), 1);
        assert_eq!(spots[0].kind, SpotKind::Lean);
        assert_eq!(spots[0].owner, format!("npc.{THIEF}"));
        build(&mut app.world);
        assert_eq!(app.world.query::<&UseSpot>().iter(&app.world).count(), 1);
        let file: serde_json::Value = serde_json::from_str(crate::people::BASE).unwrap();
        let p = file["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == THIEF)
            .expect("his record");
        let groups = p["groups"].as_array().unwrap();
        assert!(groups.iter().any(|g| g == engine_npc::cutpurse::GROUP));
        let blocks = p["day"]["blocks"].as_array().unwrap();
        assert!(
            blocks
                .iter()
                .any(|b| b["activity"] == "wander" && b["room"] == LEAN_ROOM)
        );
        assert!(
            blocks
                .iter()
                .any(|b| b["activity"] == "sleep" && b["room"] == crate::tavern::COMMON)
        );
    }

    /// A lift the hero sees: "Cry 'Stop, thief!'" raises the hue with their shout and tells
    /// the one robbed; caught up with as he runs, "Seize the cutpurse": hands up, held by the
    /// hero, and the one robbed pays the hero for the purse back. One not seen is no business of
    /// theirs, and nothing is offered.
    #[test]
    fn a_lift_seen_is_cried_and_the_cutpurse_seized() {
        let mut app = app();
        let site = Site::VALLEY;
        let at = crate::busking::round(&site, 90.0, 9.0);
        let thief = app
            .world
            .spawn((Name::new("Col Fenner"), Transform::from_translation(at)))
            .id();
        let mark = app
            .world
            .spawn((
                Name::new("Garr Holm"),
                Transform::from_translation(at + DVec3::X * 0.6),
            ))
            .id();
        // The hero 8 m off, looking the other way: not seen.
        let me = at + DVec3::Z * 8.0;
        let t = Transform::from_translation(me).with_rotation(Quat::from_rotation_y(PI));
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                Belongings {
                    chits: 2,
                    ..Default::default()
                },
                t,
                GlobalTransform::from(t),
            ))
            .id();
        set_job(
            &mut app,
            thief,
            Job::Slipping {
                to: at + DVec3::X * 30.0,
                since: 0.0,
            },
        );
        let lift = StoryEvent {
            kind: "cut_purse".into(),
            actor: Some(thief),
            target: Some(mark),
            item: "purse".into(),
            amount: 4.0,
            ..Default::default()
        };
        app.world.write_message(lift.clone());
        app.update();
        assert!(!app.world.contains_resource::<Witnessed>(), "behind them");
        assert_eq!(verb(&mut app), None);
        // Facing it (−Z from the hero is toward the thief): seen.
        let t = Transform::from_translation(me);
        app.world
            .entity_mut(h)
            .insert((t, GlobalTransform::from(t)));
        app.world.write_message(lift);
        app.update();
        let w = *app.world.resource::<Witnessed>();
        assert_eq!((w.thief, w.mark, w.cried), (thief, mark, false));
        assert_eq!(verb(&mut app).as_deref(), Some(CRY));
        assert!(cry(&mut app.world, h));
        assert!(!cry(&mut app.world, h), "cried once");
        let crimes = app.world.resource::<Crimes>();
        let hue = crimes.hue(thief).expect("the hue up");
        assert_eq!(hue.crime, Crime::Theft);
        assert_eq!(hue.shouts.len(), 1);
        assert!(flat(hue.shouts[0].0, me) < 0.01);
        assert!(crimes.told.iter().any(|t| t.felt == Some(mark)));
        app.update();
        assert_eq!(verb(&mut app), None, "too far to lay hands on him");
        // Running; the hero at his heels.
        set_job(
            &mut app,
            thief,
            Job::Fleeing {
                to: at + DVec3::X * 30.0,
                since: 0.0,
                picked: 0.0,
                close_since: None,
                hide: false,
            },
        );
        let t = Transform::from_translation(at + DVec3::Z * 1.2);
        app.world
            .entity_mut(h)
            .insert((t, GlobalTransform::from(t)));
        app.update();
        assert_eq!(verb(&mut app).as_deref(), Some(SEIZE));
        assert!(seize(&mut app.world, h));
        match app.world.resource::<Cutpurses>().job(thief) {
            Some(Job::Caught { by, .. }) => assert_eq!(by, Some(h)),
            other => panic!("{other:?}"),
        }
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 2 + REWARD);
        assert_eq!(app.world.resource::<Collared>().thieves, 1);
        assert!(!seize(&mut app.world, h), "caught already");
        app.update();
        assert_eq!(verb(&mut app), None);
    }
}
