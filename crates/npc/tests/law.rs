//! Villagers and the law in a small town (`engine_npc::law`): someone walking into a house is
//! told to get out by those who live there, and is watched off the doorstep when they go; one
//! who stays is told again and then the hue and cry is raised. A theft nobody sees is no crime;
//! one seen in the market has the witnesses shouting, the watchman coming to stop the thief,
//! the grown folk closing in round them and the children keeping well back. With the watchman
//! out of earshot a witness runs to fetch him. A thief who gets out of everyone's sight gets
//! away, a blow struck at a villager is an assault, and once the game has settled with the
//! culprit everyone goes back to their day.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_npc::law::{self, HueRole, KEEP_M, LOSE_S, RING_M, TALK_M};
use engine_npc::trades::MARKET_DAY;
use engine_npc::*;
use engine_world::physics::Collider;
use engine_world::{
    DamageEvent, DamageKind, GameClock, Portal, PortalKind, Room, SimulationFocus, SpotKind,
    StoryEvent, UseSpot, WaitRequest, WorldPlugin,
};

#[derive(Resource, Default)]
struct Told(Vec<StoryEvent>);

fn listen(mut r: MessageReader<StoryEvent>, mut told: ResMut<Told>) {
    told.0.extend(r.read().cloned());
}

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    app.init_resource::<Told>();
    app.add_systems(Last, listen);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn solid(app: &mut App, min: DVec3, max: DVec3) {
    app.world.spawn((
        Transform::from_translation((min + max) * 0.5),
        Collider::cuboid(((max - min) * 0.5).as_vec3()),
    ));
}

/// A one-room building on `x0..x1`, z -4..4, roofed, its door in the front (+Z) wall.
fn building(app: &mut App, name: &str, x0: f64, x1: f64) {
    let (t, top) = (0.3, 3.2);
    let door = (x0 + x1) * 0.5;
    let w = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    solid(app, w(x0, 0.0, -4.0), w(x1, top, -4.0 + t));
    solid(app, w(x0, 0.0, -4.0), w(x0 + t, top, 4.0));
    solid(app, w(x1 - t, 0.0, -4.0), w(x1, top, 4.0));
    solid(app, w(x0, 0.0, 4.0 - t), w(door - 0.7, top, 4.0));
    solid(app, w(door + 0.7, 0.0, 4.0 - t), w(x1, top, 4.0));
    solid(app, w(x0, top, -4.0), w(x1, top + 0.2, 4.0));
    app.world.spawn((
        Transform::from_translation(DVec3::new(door, top * 0.5, 0.0)),
        Room::new(
            name,
            Vec3::new(((x1 - x0) * 0.5 - t) as f32, top as f32 * 0.5, 3.7),
        ),
    ));
    app.world.spawn((
        Transform::from_translation(DVec3::new(door, 1.1, 4.0 - t * 0.5)),
        Portal {
            kind: PortalKind::Door,
            half_size: Vec2::new(0.7, 1.1),
            back: name.to_string(),
            ..Default::default()
        },
    ));
}

/// An open yard (the market, the fields): a room with no walls.
fn yard(app: &mut App, name: &str, center: DVec3, half: Vec3) {
    app.world
        .spawn((Transform::from_translation(center), Room::new(name, half)));
}

fn spot(app: &mut App, at: DVec3, kind: SpotKind, owner: &str, room: &str) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            UseSpot {
                kind,
                owner: owner.into(),
                room: room.into(),
                ..Default::default()
            },
        ))
        .id()
}

/// The town along a lane (z 6): the chapel, the smith's house, the farmer's house, the
/// smithy, the bakery and the inn, the market yard across the lane, the fields beyond the
/// inn, and the watchman's post at `post` (his lodging beside it).
fn town(app: &mut App, post: DVec3) {
    use SpotKind::*;
    let at = |x: f64, z: f64| DVec3::new(x, 0.0, z);
    building(app, "town.chapel", -36.0, -28.0);
    spot(app, at(-32.0, -2.5), Altar, "", "town.chapel");
    for k in 0..6 {
        let x = -34.5 + (k % 3) as f64 * 2.0;
        let z = if k < 3 { 0.0 } else { 1.8 };
        spot(app, at(x, z), Chair, "", "town.chapel");
    }
    spot(app, at(-29.5, -2.5), Bed, "npc.priest", "town.chapel");
    building(app, "town.ward", -24.0, -16.0);
    spot(app, at(-23.0, -3.0), Bed, "household.ward", "town.ward");
    spot(app, at(-21.0, -3.0), Bed, "household.ward", "town.ward");
    spot(app, at(-18.0, -3.0), Hearth, "household.ward", "town.ward");
    spot(
        app,
        at(-17.5, 0.0),
        Workbench,
        "household.ward",
        "town.ward",
    );
    spot(app, at(-21.0, 1.0), Chair, "household.ward", "town.ward");
    spot(app, at(-19.5, 1.0), Chair, "household.ward", "town.ward");
    building(app, "town.miller", -12.0, -4.0);
    spot(app, at(-11.0, -3.0), Bed, "household.miller", "town.miller");
    spot(app, at(-9.0, -3.0), Bed, "household.miller", "town.miller");
    spot(
        app,
        at(-6.0, -3.0),
        Hearth,
        "household.miller",
        "town.miller",
    );
    spot(app, at(-9.0, 1.0), Chair, "household.miller", "town.miller");
    spot(app, at(-7.5, 1.0), Chair, "household.miller", "town.miller");
    building(app, "town.smithy", 0.0, 8.0);
    spot(app, at(4.0, -1.0), Anvil, "npc.smith", "town.smithy");
    building(app, "town.bakery", 12.0, 20.0);
    spot(app, at(13.0, -3.0), Bed, "npc.baker", "town.bakery");
    spot(app, at(18.0, -3.0), Hearth, "npc.baker", "town.bakery");
    spot(app, at(16.0, 2.5), Counter, "npc.baker", "town.bakery");
    spot(app, at(14.0, 0.5), Chair, "npc.baker", "town.bakery");
    building(app, "town.inn", 24.0, 34.0);
    spot(app, at(25.0, -3.0), Bed, "npc.innkeeper", "town.inn");
    spot(app, at(27.0, -3.0), Bed, "npc.merchant", "town.inn");
    spot(app, at(32.0, -2.0), Counter, "npc.innkeeper", "town.inn");
    for k in 0..6 {
        let x = 26.0 + (k % 3) as f64 * 2.0;
        let z = if k < 3 { 0.5 } else { 2.3 };
        spot(app, at(x, z), Chair, "", "town.inn");
    }
    yard(
        app,
        "market",
        DVec3::new(2.0, 1.5, 14.0),
        Vec3::new(6.0, 1.5, 4.0),
    );
    spot(app, at(0.0, 12.0), Stall, "npc.merchant", "market");
    for k in 0..4 {
        spot(app, at(-2.0 + k as f64 * 2.5, 16.5), Lean, "", "market");
    }
    yard(
        app,
        "town.fields",
        DVec3::new(48.0, 1.5, 0.0),
        Vec3::new(8.0, 1.5, 8.0),
    );
    for k in 0..3 {
        spot(
            app,
            at(44.0 + k as f64 * 4.0, 0.0),
            Field,
            "household.miller",
            "town.fields",
        );
    }
    yard(
        app,
        "town.watch",
        post + DVec3::new(0.0, 1.5, 0.0),
        Vec3::new(3.0, 1.5, 3.0),
    );
    spot(app, post, Post, "npc.watchman", "town.watch");
    spot(
        app,
        post + DVec3::new(2.0, 0.0, 0.0),
        Bed,
        "npc.watchman",
        "town.watch",
    );
}

/// The townsfolk: id, role, home, work, household.
const FOLK: [(&str, &str, &str, &str, &str); 9] = [
    (
        "smith",
        "blacksmith",
        "town.ward",
        "town.smithy",
        "household.ward",
    ),
    (
        "wife",
        "the smith's wife",
        "town.ward",
        "",
        "household.ward",
    ),
    (
        "farmer",
        "farmer",
        "town.miller",
        "town.fields",
        "household.miller",
    ),
    (
        "girl",
        "the farmer's daughter",
        "town.miller",
        "",
        "household.miller",
    ),
    ("baker", "baker", "town.bakery", "town.bakery", ""),
    ("innkeeper", "innkeeper", "town.inn", "town.inn", ""),
    ("merchant", "cloth merchant", "town.inn", "market", ""),
    ("priest", "priest", "town.chapel", "town.chapel", ""),
    ("watchman", "town guard", "town.watch", "town.watch", ""),
];

/// A town at `day`, `hour` (the clock stopped there), its watchman's post at `post`, with
/// everyone where their day puts them and the player (the focus) out in the lane.
fn settled_town(day: u64, hour: f64, post: DVec3) -> (App, Vec<Entity>, Entity) {
    let mut app = app();
    town(&mut app, post);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 1.0)
    });
    let people: Vec<Entity> = FOLK
        .iter()
        .enumerate()
        .map(|(k, &(id, role, home, work, household))| {
            let mut r = Resident::living(format!("npc.{id}"), role, home, work);
            if !household.is_empty() {
                r = r.of(household);
            }
            let at = DVec3::new(-30.0 + k as f64 * 7.0, 0.0, 7.0);
            app.world.spawn((Transform::from_translation(at), r)).id()
        })
        .collect();
    let player = app
        .world
        .spawn((
            Transform::from_translation(DVec3::new(-10.0, 0.0, 30.0)),
            SimulationFocus::default(),
        ))
        .id();
    for _ in 0..3 {
        app.update();
    }
    app.world.write_message(WaitRequest {
        hours: day as f64 * 24.0 + hour - 1.0,
    });
    for _ in 0..3 {
        app.update();
    }
    (app, people, player)
}

fn who(people: &[Entity], id: &str) -> Entity {
    people[FOLK.iter().position(|f| f.0 == id).unwrap()]
}

fn seconds(app: &mut App, s: f64) {
    for _ in 0..(s * 60.0).round() as usize {
        app.update();
    }
}

fn told(app: &App, kind: &str) -> Vec<StoryEvent> {
    app.world
        .resource::<Told>()
        .0
        .iter()
        .filter(|e| e.kind == kind)
        .cloned()
        .collect()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn put(app: &mut App, e: Entity, at: DVec3) {
    app.world.get_mut::<Transform>(e).unwrap().translation = at;
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn hue_of(app: &App, e: Entity) -> Option<law::Hue> {
    app.world.get::<ResidentState>(e)?.hue
}

fn theft(app: &mut App, thief: Entity) {
    app.world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(thief),
        item: "item.bolt_of_cloth".into(),
        amount: 1.0,
        ..Default::default()
    });
}

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

#[test]
fn someone_in_a_house_is_told_to_get_out_and_watched_off_the_doorstep() {
    // Noon: the smith and his wife are at their table.
    let (mut app, people, player) = settled_town(0, 12.5, POST);
    let (smith, wife) = (who(&people, "smith"), who(&people, "wife"));
    // In at their door and a step into the room.
    put(&mut app, player, DVec3::new(-20.0, 0.05, 1.5));
    seconds(&mut app, 5.0);
    let warned = told(&app, "trespass");
    eprintln!("told: {warned:?}");
    assert!(!warned.is_empty(), "nobody told the trespasser to go");
    let teller = warned[0].target.unwrap();
    assert!(teller == smith || teller == wife);
    assert_eq!(warned[0].actor, Some(player));
    assert_eq!(warned[0].amount, 1.0);
    assert_eq!(warned[0].place, "town.ward");
    let d = flat(pos(&app, teller), pos(&app, player));
    eprintln!("the teller stands {d:.2} m from the trespasser");
    assert!(d <= TALK_M + 0.6, "told from {d:.2} m");
    // Out they go: watched off, then back to the day.
    put(&mut app, player, DVec3::new(-20.0, 0.05, 9.0));
    seconds(&mut app, 2.0);
    assert_eq!(told(&app, "left").len(), 1);
    assert!(
        told(&app, "hue").is_empty(),
        "a trespasser who went was chased"
    );
    seconds(&mut app, law::LEFT_WATCH_S + 4.0);
    for e in [smith, wife] {
        assert!(hue_of(&app, e).is_none());
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_ne!(st.activity, Activity::Hue);
    }
    // The open houses are open: the inn of an evening, the bakery while it is kept.
    let n = told(&app, "trespass").len();
    put(&mut app, player, DVec3::new(19.0, 0.05, 1.0));
    seconds(&mut app, 4.0);
    assert_eq!(
        told(&app, "trespass").len(),
        n,
        "the baker turned out a customer"
    );
}

#[test]
fn one_who_stays_is_told_twice_then_the_hue_is_raised_and_the_watch_comes() {
    let (mut app, people, player) = settled_town(0, 12.5, POST);
    let watchman = who(&people, "watchman");
    put(&mut app, player, DVec3::new(-20.0, 0.05, 1.5));
    seconds(&mut app, 4.0 + 2.0 * law::WARN_S);
    let warned = told(&app, "trespass");
    let hue = told(&app, "hue");
    eprintln!(
        "warnings {:?}, hue {:?}",
        warned.iter().map(|e| e.amount).collect::<Vec<_>>(),
        hue
    );
    assert!(warned.iter().any(|e| e.amount == 2.0), "not told twice");
    assert_eq!(hue.len(), 1, "the hue was not raised");
    assert_eq!(hue[0].item, "trespass");
    seconds(&mut app, 25.0);
    let accost = told(&app, "accost");
    eprintln!(
        "accost {accost:?}; the watchman {:.1} m from the trespasser",
        flat(pos(&app, watchman), pos(&app, player))
    );
    assert_eq!(accost.len(), 1, "the watch never came");
    assert_eq!(accost[0].target, Some(watchman));
    assert!(flat(pos(&app, watchman), pos(&app, player)) <= TALK_M + 0.8);
}

#[test]
fn a_theft_nobody_sees_is_no_crime() {
    // Three in the morning: the town asleep but for the baker at his oven.
    let (mut app, people, player) = settled_town(0, 3.0, POST);
    put(&mut app, player, DVec3::new(0.5, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 5.0);
    assert!(
        told(&app, "witnessed").is_empty(),
        "{:?}",
        told(&app, "witnessed")
    );
    assert!(told(&app, "hue").is_empty());
    assert!(people.iter().all(|&e| hue_of(&app, e).is_none()));
}

#[test]
fn a_theft_seen_at_market_has_the_town_shout_close_in_and_the_watch_stop_the_thief() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    // At the cloth stall, among the market folk.
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 1.0);
    let seen: Vec<Entity> = told(&app, "witnessed")
        .iter()
        .filter_map(|e| e.target)
        .collect();
    eprintln!("witnesses: {}", seen.len());
    assert!(seen.len() >= 2, "{seen:?}");
    assert_eq!(told(&app, "hue").len(), 1);
    let barks = app.world.resource::<bark::Barks>();
    assert!(
        barks
            .said
            .iter()
            .any(|b| b.line == bark::BarkLine::HueAndCry),
        "nobody shouted"
    );
    seconds(&mut app, 20.0);
    let watchman = who(&people, "watchman");
    assert_eq!(told(&app, "accost").len(), 1, "the watch never came");
    assert!(flat(pos(&app, watchman), pos(&app, player)) <= TALK_M + 0.8);
    // The grown folk round the thief, the girl well back.
    let thief = pos(&app, player);
    let mut ring = 0;
    for &e in &people {
        let Some(h) = hue_of(&app, e) else { continue };
        let d = flat(pos(&app, e), thief);
        eprintln!(
            "{}: {:?} {d:.1} m",
            app.world.get::<Resident>(e).unwrap().id,
            h.role
        );
        match h.role {
            HueRole::Chase => {
                assert!(d <= RING_M[1] + 0.8, "a chaser {d:.1} m off");
                ring += 1;
            }
            HueRole::Keep => assert!(d >= KEEP_M[0] - 1.0, "a child {d:.1} m off"),
            _ => {}
        }
    }
    assert!(ring >= 2, "nobody closed in");
    let girl = who(&people, "girl");
    assert_eq!(hue_of(&app, girl).map(|h| h.role), Some(HueRole::Keep));
    // The game settles: everyone back to their day.
    app.world.write_message(StoryEvent {
        kind: "settled".into(),
        actor: Some(player),
        ..Default::default()
    });
    seconds(&mut app, 1.0);
    assert!(people.iter().all(|&e| hue_of(&app, e).is_none()));
    assert!(app.world.resource::<law::Crimes>().hues.is_empty());
}

#[test]
fn with_the_watch_out_of_earshot_a_witness_runs_to_fetch_him() {
    // The watchman's post far down the lane.
    let post = DVec3::new(-75.0, 0.0, 9.0);
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, post);
    let watchman = who(&people, "watchman");
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 2.0);
    let runner = people
        .iter()
        .find(|&&e| matches!(hue_of(&app, e).map(|h| h.role), Some(HueRole::Fetch(_))))
        .copied();
    assert!(runner.is_some(), "nobody ran for the watch");
    seconds(&mut app, 40.0);
    let report = told(&app, "report");
    eprintln!("report {report:?}");
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].target, Some(watchman));
    seconds(&mut app, 40.0);
    let accost = told(&app, "accost");
    assert_eq!(accost.len(), 1, "the watchman fetched never came");
    let _ = runner;
}

#[test]
fn a_thief_who_gets_out_of_sight_gets_away() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 1.0);
    assert!(!told(&app, "witnessed").is_empty());
    // Gone over the hill.
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    seconds(&mut app, LOSE_S + 3.0);
    assert_eq!(told(&app, "lost").len(), 1);
    assert!(people.iter().all(|&e| hue_of(&app, e).is_none()));
    assert!(app.world.resource::<law::Crimes>().hues.is_empty());
}

#[test]
fn a_blow_at_a_villager_is_an_assault() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let wife = who(&people, "wife");
    let at = pos(&app, wife);
    put(&mut app, player, at + DVec3::new(1.0, 0.0, 0.0));
    seconds(&mut app, 0.5);
    app.world.write_message(DamageEvent {
        target: wife,
        amount: 4.0,
        kind: DamageKind::Blunt,
        point: at + DVec3::Y,
        impulse: Vec3::ZERO,
        source: Some(player),
    });
    seconds(&mut app, 1.0);
    let seen = told(&app, "witnessed");
    assert!(!seen.is_empty());
    assert!(
        seen.iter()
            .all(|e| e.item == "assault" && e.actor == Some(player))
    );
}
