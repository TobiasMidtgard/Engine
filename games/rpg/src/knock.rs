//! Knocking at a door (the animation's `knock_door`, round 89). At the shut door of a house
//! whose household is at home and awake, E knocks instead of walking in: "Knock". The hero
//! steps up square to it and raps three times; a moment later one of them comes to the door
//! from inside, opens it, stands in the doorway on its latch side and answers:
//!
//! * by day: "Yes? What is it?" (and they can be talked to there);
//! * late: "It's late. What do you want?", arms folded in the doorway;
//! * to one who knows the hero and thinks well enough of them (`rpg.opinion`, Known or
//!   better): "Come in, come in!" with a beckon, a step back to let them by, and the hero
//!   welcome in the house for [`WELCOME_H`] game hours (NPC AI's `npc.welcome`: nobody there
//!   tells them to get out); the door stays open while they are inside;
//! * to one the hue is up for, or one they are wary of or think ill of: they don't open, and
//!   say so through it with a shake of the head ("I know who you are. Get away from my
//!   door!").
//!
//! Nobody home, or all asleep: no answer ("Nobody comes to the door"), and E opens the door
//! (or tries its lock) as before. Walk off ([`LEAVE_M`]) or stand there long enough
//! ([`OPEN_S`]) and they shut it again (and lock it, if it was locked) and go back to their
//! day.
//!
//! Story events `knocked` (actor the hero, place the house's room, item who answered or
//! empty) and `answered` (actor them, target the hero, item `open` or `refused`).

use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::Interactable;
use engine::world::interior::{Indoors, Portal};
use engine::world::{GameClock, SpokenLine, StoryEvent};
use engine_anim::build::humanoid as clip;
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::doors::Hinged;
use crate::flow::hero;

/// The hero within this of a door (m) is offered to knock.
pub const NEAR_M: f64 = 3.0;
/// After the knocks, one at home comes this long after (s) ...
pub const ANSWER_S: f32 = 1.2;
/// ... and is put at the door if they haven't got there in this long (s).
const COME_GIVE_UP_S: f32 = 14.0;
/// At the door: within this of their spot (m) they open it.
const THERE_M: f64 = 0.45;
/// Open, they shut it again once the hero is this far off (m) ...
pub const LEAVE_M: f64 = 6.0;
/// ... or after this long (s).
pub const OPEN_S: f32 = 40.0;
/// Where the one answering stands inside: in from the door, and toward its latch (m).
const IN_M: f64 = 0.55;
const LATCH_M: f64 = 0.62;
/// From this hour of the evening, and before this one in the morning, it's late.
const LATE_FROM: f64 = 20.5;
const LATE_TO: f64 = 6.5;
/// How often the doors near the hero are looked at (s).
const EVERY_S: f32 = 0.25;
/// Asked in, the hero is welcome this long (game hours).
pub const WELCOME_H: f64 = 2.0;
/// Asking them in, they step this far back from the door (m).
const BACK_M: f64 = 1.5;

/// On a door: E knocks here (someone of `home` is in and awake).
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct KnockHere {
    pub home: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The hero's knuckles on the door.
    Knocking,
    /// Coming to the door from inside.
    Coming,
    /// The door open, them in it.
    Open,
}

/// The hero at a door, knocking or answered.
#[derive(Resource, Debug, Clone)]
pub struct Knocking {
    pub door: Entity,
    pub home: String,
    pub phase: Phase,
    pub t: f32,
    /// Who comes to the door.
    pub answer: Option<Entity>,
    /// It was locked: locked again when they shut it.
    relock: bool,
    /// The hero was asked in.
    pub welcomed: bool,
}

/// Whose door the hero is at.
pub fn knocking(world: &World) -> Option<Entity> {
    world.get_resource::<Knocking>().map(|k| k.door)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn say(world: &mut World, who: Entity, to: Option<Entity>, line: &str) {
    let speaker = name_of(world, who);
    world.write_message(SpokenLine {
        to,
        ..SpokenLine::new(who, speaker, line)
    });
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(world, kind, "door", title, text, 4.0);
    }
}

fn feet(world: &World, e: Entity) -> Option<DVec3> {
    let p = world.get::<Transform>(e)?.translation;
    Some(if world.get::<crate::Hero>(e).is_some() {
        p - DVec3::Y * 0.95
    } else {
        p
    })
}

fn hour(world: &World) -> f64 {
    world.get_resource::<GameClock>().map_or(12.0, |c| c.hour())
}

/// The home behind `door` (a house room on one side, the outside on the other), and which way
/// is out of it (the door's front normal, or its back's).
pub fn home_of(world: &World, door: Entity) -> Option<(String, DVec3)> {
    let p = world.get::<Portal>(door)?;
    let t = world.get::<Transform>(door)?;
    let n = (t.rotation * Vec3::Z)
        .with_y(0.0)
        .normalize_or(Vec3::Z)
        .as_dvec3();
    let (room, out) = match (p.front.is_empty(), p.back.is_empty()) {
        (true, false) => (p.back.clone(), n),
        (false, true) => (p.front.clone(), -n),
        _ => return None,
    };
    (!engine_npc::law::public_room(&room)).then_some((room, out))
}

/// Who of `home` is in it now: (them, awake).
pub fn at_home(world: &mut World, home: &str) -> Vec<(Entity, bool)> {
    let folk: Vec<(Entity, DVec3, String, bool)> = world
        .query::<(Entity, &Resident, &Transform, Option<&ResidentState>)>()
        .iter(world)
        .filter(|(_, r, _, _)| engine_npc::law::in_home(home, &r.home))
        .map(|(e, r, t, s)| {
            let asleep = s.is_some_and(|s| s.activity == Activity::Sleep);
            (e, t.translation, r.home.clone(), asleep)
        })
        .collect();
    let sleepers = world.get_resource::<engine_npc::minds::Sleepers>();
    let held: Vec<Entity> = sleepers
        .map(|s| s.out.iter().map(|x| x.0).collect())
        .unwrap_or_default();
    let indoors = world.get_resource::<Indoors>();
    folk.into_iter()
        .filter(|(e, p, _, _)| {
            crate::bodies::body(world, *e).is_none()
                && !engine_rpg::takedowns::senseless(world, *e)
                && indoors
                    .and_then(|i| i.room_at(*p + DVec3::Y * 0.5))
                    .is_some_and(|r| engine_npc::law::in_home(&r.name, home))
        })
        .map(|(e, _, _, asleep)| (e, !asleep && !held.contains(&e)))
        .collect()
}

/// Whether the hero is outside `door` (on the side away from its home) within [`NEAR_M`].
fn outside(world: &World, door: Entity, out: DVec3, me: DVec3) -> bool {
    let Some(t) = world.get::<Transform>(door) else {
        return false;
    };
    let d = (me - t.translation).with_y(0.0);
    d.length() <= NEAR_M && d.dot(out) > 0.1
}

/// Which doors near the hero are knocked at now (`Update`, after the doors and their locks).
fn mark(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S;
    let Some(h) = hero(world) else { return };
    let Some(me) = feet(world, h) else { return };
    let doors: Vec<(Entity, DVec3, f32, bool, Option<String>)> = world
        .query::<(Entity, &Transform, &Hinged, Option<&KnockHere>)>()
        .iter(world)
        .map(|(e, t, hg, k)| {
            (
                e,
                t.translation,
                hg.angle,
                hg.locked,
                k.map(|k| k.home.clone()),
            )
        })
        .collect();
    for (door, at, angle, _locked, was) in doors {
        let near = (at - me).with_y(0.0).length() <= NEAR_M + 1.0;
        let mut now: Option<String> = None;
        if near
            && angle < 0.05
            && knocking(world) != Some(door)
            && let Some((home, out)) = home_of(world, door)
            && outside(world, door, out, me)
            && at_home(world, &home).iter().any(|(_, awake)| *awake)
        {
            now = Some(home);
        }
        if now == was {
            continue;
        }
        match now {
            Some(home) => {
                world.entity_mut(door).insert(KnockHere { home });
                if let Some(mut i) = world.get_mut::<Interactable>(door) {
                    i.verb = "Knock".into();
                    i.enabled = true;
                }
            }
            None => {
                world.entity_mut(door).remove::<KnockHere>();
                // The door's own word again (its lock's, if it has one, next frame).
                if let Some(mut i) = world.get_mut::<Interactable>(door)
                    && i.verb == "Knock"
                {
                    i.verb = "Open".into();
                }
            }
        }
    }
}

/// The hero knocks at `door` (a house's with its household in): square to it, three raps.
/// False if they can't.
pub fn knock(world: &mut World, door: Entity) -> bool {
    let Some(h) = hero(world) else { return false };
    if knocking(world).is_some() {
        return false;
    }
    let Some((home, _)) = home_of(world, door) else {
        return false;
    };
    let k = crate::takedown::scale(world, h);
    let Some(me) = feet(world, h) else {
        return false;
    };
    if let Some((spot, face, _)) = crate::doors::door_spot(world, door, me, k) {
        crate::flow::place_hero(world, h, spot, face);
    }
    world.write_message(AnimationTrigger {
        entity: h,
        name: clip::KNOCK_DOOR.into(),
    });
    let relock = world.get::<Hinged>(door).is_some_and(|hg| hg.locked);
    world.insert_resource(Knocking {
        door,
        home,
        phase: Phase::Knocking,
        t: 0.0,
        answer: None,
        relock,
        welcomed: false,
    });
    true
}

fn gesture(world: &mut World, e: Entity, name: &str) {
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

/// What `who` thinks of the player, as `rpg.opinion`'s tier index (0 doesn't know them, 1
/// knows them, up to 4 reveres them; −1 distrusts, −2 hates).
fn regard(world: &mut World, who: Entity) -> i64 {
    call_api(world, "rpg.opinion", json!({"of": who.to_bits()}))
        .ok()
        .and_then(|v| v["index"].as_i64())
        .unwrap_or(0)
}

/// What one at the door says on opening, and whether they ask the hero in.
pub fn answer_line(late: bool, regard: i64) -> (&'static str, bool) {
    match (late, regard >= 1) {
        (false, true) => ("Come in, come in! Mind the step.", true),
        (true, true) => ("At this hour? Well... come in, then.", true),
        (true, false) => ("It's late. What do you want?", false),
        (false, false) => ("Yes? What is it?", false),
    }
}

/// Whether `p` (feet) is in `home`.
fn in_house(world: &World, p: DVec3, home: &str) -> bool {
    world
        .get_resource::<Indoors>()
        .and_then(|i| i.room_at(p + DVec3::Y * 0.5))
        .is_some_and(|r| engine_npc::law::in_home(&r.name, home))
}

/// Where the one answering stands: inside the door, on its latch side, and which way they face.
fn answer_spot(world: &World, door: Entity) -> Option<(DVec3, DVec3)> {
    let (_, out) = home_of(world, door)?;
    let t = world.get::<Transform>(door)?;
    let p = world.get::<Portal>(door)?;
    let across = (t.rotation * Vec3::X)
        .with_y(0.0)
        .normalize_or(Vec3::X)
        .as_dvec3();
    let floor = t.translation.y - f64::from(p.half_size.y);
    let mut at = t.translation - out * IN_M + across * LATCH_M;
    at.y = floor;
    let look = t.translation + out * 2.0;
    Some((at, look))
}

/// What `who` says through the door if they won't open to the hero: the hue up for them, wary
/// of strangers, or thinking ill of them.
fn refusal(world: &mut World, who: Entity, h: Entity) -> Option<&'static str> {
    if world
        .get_resource::<engine_npc::law::Crimes>()
        .is_some_and(|c| c.hue(h).is_some())
        || crate::watch::is_watchful(world, who)
    {
        return Some("I know who you are. Get away from my door!");
    }
    (regard(world, who) <= -1).then_some("Not you. I've nothing to say to you. Go away.")
}

/// After the knocks: someone comes, opens and answers, or nobody does (`Update`).
fn answering(world: &mut World) {
    let Some(mut k) = world.get_resource::<Knocking>().cloned() else {
        return;
    };
    let dt = world.resource::<Time>().delta_secs();
    k.t += dt;
    let Some(h) = hero(world) else {
        world.remove_resource::<Knocking>();
        return;
    };
    match k.phase {
        Phase::Knocking => {
            if k.t < clip::KNOCK_SECS + ANSWER_S {
                world.insert_resource(k);
                return;
            }
            let home = at_home(world, &k.home);
            let me = feet(world, h).unwrap_or_default();
            let who = home
                .iter()
                .filter(|(_, awake)| *awake)
                .map(|(e, _)| *e)
                .min_by(|a, b| {
                    let da = feet(world, *a).map_or(f64::MAX, |p| p.distance(me));
                    let db = feet(world, *b).map_or(f64::MAX, |p| p.distance(me));
                    da.total_cmp(&db)
                });
            let answered = who.map(|e| name_of(world, e)).unwrap_or_default();
            world.write_message(StoryEvent {
                kind: "knocked".into(),
                actor: Some(h),
                place: k.home.clone(),
                item: answered,
                ..Default::default()
            });
            let Some(who) = who else {
                world.remove_resource::<Knocking>();
                note(
                    world,
                    ToastKind::Info,
                    "No answer",
                    "Nobody comes to the door.",
                );
                return;
            };
            if let Some(line) = refusal(world, who, h) {
                world.remove_resource::<Knocking>();
                say(world, who, Some(h), line);
                gesture(world, who, clip::SHAKE_HEAD);
                world.write_message(StoryEvent {
                    kind: "answered".into(),
                    actor: Some(who),
                    target: Some(h),
                    item: "refused".into(),
                    ..Default::default()
                });
                return;
            }
            if let Some((at, look)) = answer_spot(world, k.door) {
                let ok = call_api(
                    world,
                    "npc.errand",
                    json!({"who": who.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
                           "facing": [look.x - at.x, 0.0, look.z - at.z], "run": false,
                           "name": "rpg.answer_door"}),
                )
                .is_ok();
                if !ok && let Some(mut t) = world.get_mut::<Transform>(who) {
                    t.translation = at;
                }
            }
            k.phase = Phase::Coming;
            k.t = 0.0;
            k.answer = Some(who);
            say(world, who, None, "Coming! Coming...");
            world.insert_resource(k);
        }
        Phase::Coming => {
            let Some(who) = k.answer else {
                world.remove_resource::<Knocking>();
                return;
            };
            let Some((at, look)) = answer_spot(world, k.door) else {
                world.remove_resource::<Knocking>();
                return;
            };
            let there =
                feet(world, who).is_some_and(|p| p.with_y(0.0).distance(at.with_y(0.0)) <= THERE_M);
            if !there && k.t < COME_GIVE_UP_S {
                world.insert_resource(k);
                return;
            }
            if !there && let Some(mut t) = world.get_mut::<Transform>(who) {
                tracing::debug!("knock: {who:?} put at the door");
                t.translation = at;
            }
            if let Some(q) = crate::alarm::facing_turn((look - at).as_vec3())
                && let Some(mut t) = world.get_mut::<Transform>(who)
            {
                t.rotation = q;
            }
            // Unlocked from inside and opened.
            if let Some(mut hg) = world.get_mut::<Hinged>(k.door) {
                hg.locked = false;
            }
            if let Some(mut l) = world.get_mut::<engine_rpg::Lock>(k.door) {
                l.locked = false;
            }
            if let Some(mut p) = world.get_mut::<Portal>(k.door) {
                p.open = 1.0;
            }
            world.entity_mut(k.door).remove::<KnockHere>();
            let late = !(LATE_TO..LATE_FROM).contains(&hour(world));
            let thinks = regard(world, who);
            let (line, welcome) = answer_line(late, thinks);
            say(world, who, Some(h), line);
            if welcome {
                let _ = call_api(
                    world,
                    "npc.welcome",
                    json!({"who": h.to_bits(), "home": k.home, "hours": WELCOME_H}),
                );
                gesture(world, who, clip::BECKON);
                // Back from the doorway to let the hero by.
                let out = home_of(world, k.door).map_or(DVec3::Z, |(_, o)| o);
                let back = at - out * BACK_M;
                let _ = call_api(
                    world,
                    "npc.errand",
                    json!({"who": who.to_bits(), "task": "go_to", "at": [back.x, back.y, back.z],
                           "facing": [out.x, 0.0, out.z], "run": false,
                           "name": "rpg.answer_door"}),
                );
                k.welcomed = true;
            } else if late {
                param(world, who, clip::CROSS_ARMS, 1.0);
            }
            world.write_message(StoryEvent {
                kind: "answered".into(),
                actor: Some(who),
                target: Some(h),
                item: if welcome { "welcome" } else { "open" }.into(),
                ..Default::default()
            });
            k.phase = Phase::Open;
            k.t = 0.0;
            world.insert_resource(k);
        }
        Phase::Open => {
            let gone = match (feet(world, h), world.get::<Transform>(k.door)) {
                (Some(me), Some(t)) => (me - t.translation).with_y(0.0).length() > LEAVE_M,
                _ => true,
            };
            let shut_by_hero = world.get::<Portal>(k.door).is_some_and(|p| p.open < 0.5);
            // Asked in and inside: the door stays open behind them.
            if k.welcomed && feet(world, h).is_some_and(|p| in_house(world, p, &k.home)) {
                k.t = 0.0;
                world.insert_resource(k);
                return;
            }
            if !gone && !shut_by_hero && k.t < OPEN_S {
                world.insert_resource(k);
                return;
            }
            shut(world, &k);
            world.remove_resource::<Knocking>();
        }
    }
}

/// They shut the door again (locked, if it was) and go back to their day.
fn shut(world: &mut World, k: &Knocking) {
    if let Some(mut p) = world.get_mut::<Portal>(k.door) {
        p.open = 0.0;
    }
    if k.relock {
        if let Some(mut hg) = world.get_mut::<Hinged>(k.door) {
            hg.locked = true;
        }
        if let Some(mut l) = world.get_mut::<engine_rpg::Lock>(k.door) {
            l.locked = true;
        }
    }
    if let Some(who) = k.answer {
        param(world, who, clip::CROSS_ARMS, 0.0);
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": who.to_bits(), "off": true}),
        );
    }
}

/// What the tour logs.
pub fn summary(world: &World) -> String {
    match world.get_resource::<Knocking>() {
        Some(k) => format!(
            "at {:?} ({}) {:?} {:.1}s answer {:?}",
            k.door,
            k.home,
            k.phase,
            k.t,
            k.answer.map(|e| name_of(world, e))
        ),
        None => "no knocking".into(),
    }
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (mark, answering)
            .chain()
            .after(crate::thief::door_verbs)
            .after(crate::doors::swing_doors),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::interact::Interact;
    use engine::world::interior::{Room, RoomBox};
    use engine_rpg::RpgRecords;

    const HOME: &str = "westend.lowe";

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
                records: Some(RpgRecords::base()),
            },
        ));
        crate::doors::register(&mut app);
        register(&mut app);
        app
    }

    /// A house: its room behind (−Z of) a door in the origin, the door's front the street.
    fn house(app: &mut App) -> Entity {
        app.world.spawn((
            Room {
                name: HOME.into(),
                boxes: vec![RoomBox {
                    center: Vec3::new(0.0, 1.2, -3.0),
                    half_extents: Vec3::new(3.0, 1.3, 2.9),
                }],
                indoor: true,
                ..Default::default()
            },
            Transform::default(),
            GlobalTransform::default(),
        ));
        let at = Transform::from_xyz(0.0, 1.05, 0.0);
        let door = app
            .world
            .spawn((
                Name::new("westend lowe door"),
                Portal {
                    half_size: Vec2::new(0.5, 1.05),
                    front: String::new(),
                    back: HOME.into(),
                    ..Default::default()
                },
                at,
                GlobalTransform::from(at),
            ))
            .id();
        {
            let mut commands = app.world.commands();
            crate::doors::hang(
                &mut commands,
                door,
                &at,
                Vec2::new(0.5, 1.05),
                -100.0,
                StandardMaterial::color(0.4, 0.3, 0.2),
                false,
            );
        }
        app.world.flush();
        door
    }

    fn tobb(app: &mut App, asleep: bool) -> Entity {
        let mut st = ResidentState::default();
        if asleep {
            st.activity = Activity::Sleep;
        }
        app.world
            .spawn((
                Name::new("Tobb Lowe"),
                Resident::new("npc.tobb", Default::default()).home(HOME),
                st,
                Transform::from_xyz(1.5, 0.0, -4.0),
            ))
            .id()
    }

    fn hero(app: &mut App) -> Entity {
        app.world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_xyz(0.2, 0.95, 1.8),
            ))
            .id()
    }

    fn verb(app: &App, door: Entity) -> String {
        app.world.get::<Interactable>(door).unwrap().verb.clone()
    }

    fn heard(app: &App, cursor: &mut bevy_ecs::message::MessageCursor<SpokenLine>) -> Vec<String> {
        let m = app
            .world
            .resource::<bevy_ecs::message::Messages<SpokenLine>>();
        cursor.read(m).map(|l| l.text.clone()).collect()
    }

    /// Someone in and awake: E knocks; he comes to the door, opens it and answers, and shuts
    /// it again when the hero walks off.
    #[test]
    fn a_knock_brings_him_to_the_door() {
        let mut app = app();
        let door = house(&mut app);
        let t = tobb(&mut app, false);
        let h = hero(&mut app);
        app.update_n(8);
        assert!(app.world.get::<KnockHere>(door).is_some());
        assert_eq!(verb(&app, door), "Knock");
        let mut said = bevy_ecs::message::MessageCursor::<SpokenLine>::default();
        app.world.write_message(Interact {
            actor: h,
            target: door,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        assert_eq!(knocking(&app.world), Some(door));
        assert!(
            app.world.get::<Portal>(door).unwrap().open < 0.5,
            "a knock, not walking in"
        );
        let mut lines = Vec::new();
        for _ in 0..(((clip::KNOCK_SECS + ANSWER_S) / 0.05) as usize + 6) {
            app.update();
            lines.extend(heard(&app, &mut said));
        }
        // (No NPC module here to walk him: put at the door.)
        assert_eq!(app.world.resource::<Knocking>().answer, Some(t));
        for _ in 0..((COME_GIVE_UP_S / 0.05) as usize + 4) {
            app.update();
            lines.extend(heard(&app, &mut said));
        }
        assert_eq!(app.world.resource::<Knocking>().phase, Phase::Open);
        assert!(app.world.get::<Portal>(door).unwrap().open > 0.5);
        assert!(lines.iter().any(|l| l.contains("What is it?")), "{lines:?}");
        // Inside, on the latch side of the doorway.
        let p = app.world.get::<Transform>(t).unwrap().translation;
        assert!(p.z < 0.0 && p.x > 0.3, "{p:?}");
        crate::flow::place_hero(&mut app.world, h, DVec3::new(0.0, 0.0, 9.0), Vec3::Z);
        app.update_n(3);
        assert_eq!(knocking(&app.world), None);
        assert!(
            app.world.get::<Portal>(door).unwrap().open < 0.5,
            "shut again"
        );
    }

    /// A stranger by day is asked what they want; one they know is asked in, late or not.
    #[test]
    fn friends_are_asked_in() {
        assert_eq!(answer_line(false, 0), ("Yes? What is it?", false));
        assert!(!answer_line(true, 0).1);
        assert!(answer_line(false, 1).1);
        assert!(answer_line(true, 2).1);
        assert!(answer_line(false, 1).0.starts_with("Come in"));
    }

    /// All asleep, or nobody in: no knock (the door opens, or is tried, as before).
    #[test]
    fn nobody_awake_no_knock() {
        let mut app = app();
        let door = house(&mut app);
        tobb(&mut app, true);
        hero(&mut app);
        app.update_n(8);
        assert!(app.world.get::<KnockHere>(door).is_none());
        assert_eq!(verb(&app, door), "Open");
    }

    /// The street door opens inward, so the hero pushes it open by hand from outside.
    #[test]
    fn an_empty_house_door_is_pushed_open_by_hand() {
        let mut app = app();
        let door = house(&mut app);
        let h = hero(&mut app);
        app.update_n(4);
        app.world.write_message(Interact {
            actor: h,
            target: door,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        assert!(app.world.get::<crate::doors::Pushed>(door).is_some());
        // Square to it, facing in.
        let me = app.world.get::<Transform>(h).unwrap().translation;
        assert!(me.x.abs() < 0.01 && me.z > 0.3 && me.z < 0.6, "{me:?}");
        app.update_n(((clip::PUSH_FROM + 0.1) / 0.05) as usize);
        assert!(app.world.get::<Portal>(door).unwrap().open > 0.5);
        app.update_n(((clip::OPEN_DOOR_SECS + 1.0) / 0.05) as usize);
        assert!(app.world.get::<crate::doors::Pushed>(door).is_none());
        assert!(app.world.get::<Hinged>(door).unwrap().angle > 0.99);
        assert_eq!(verb(&app, door), "Shut");
    }
}
