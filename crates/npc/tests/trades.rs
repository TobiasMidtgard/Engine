//! A town whose people have only a home, a workplace and a trade (as an editor-built town's
//! person records have) lives its days: [`Resident::living`] gives each a day from their
//! trade. The baker is at the oven at three in the morning while the smith sleeps; at nine
//! the smith is at the anvil, the farmer in the field, the merchant at the market stall, the
//! priest at the altar and the smith's wife at her own hearth; everyone eats at home at noon;
//! the smith sits in the inn of an evening while the innkeeper keeps the counter; the women
//! and children go to market on market day and everyone to the chapel on the rest day. And
//! not everyone keeps the hour to the minute.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::{Phase, Resident, ResidentState};
use engine_npc::trades::{self, MARKET_DAY, REST_DAY, STAGGER_H, Trade};
use engine_npc::*;
use engine_world::physics::Collider;
use engine_world::{
    GameClock, Portal, PortalKind, Room, SimulationFocus, SpotKind, UseSpot, WaitRequest,
    WorldPlugin,
};

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((WorldPlugin, NpcPlugin));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 1.7, 8.0)),
        SimulationFocus::default(),
    ));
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
/// smithy, the bakery and the inn, the market yard across the lane and the fields beyond the
/// inn.
fn town(app: &mut App) {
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
}

/// The townsfolk: id, role, home, work, household.
const FOLK: [(&str, &str, &str, &str, &str); 8] = [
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
];

fn folk(app: &mut App) -> Vec<Entity> {
    FOLK.iter()
        .enumerate()
        .map(|(k, &(id, role, home, work, household))| {
            let mut r = Resident::living(format!("npc.{id}"), role, home, work);
            if !household.is_empty() {
                r = r.of(household);
            }
            let at = DVec3::new(-30.0 + k as f64 * 8.0, 0.0, 7.0);
            app.world.spawn((Transform::from_translation(at), r)).id()
        })
        .collect()
}

/// The kind and room of the spot `who` is at (placed and using it).
fn doing(app: &App, who: Entity) -> Option<(SpotKind, String)> {
    let st = app.world.get::<ResidentState>(who)?;
    if st.phase != Phase::Using {
        return None;
    }
    let s = app.world.get::<UseSpot>(st.spot?)?;
    Some((s.kind.clone(), s.room.clone()))
}

/// Day `day`, `hour`: everyone placed where their day puts them (a wait to it).
fn at(app: &mut App, day: u64, hour: f64) {
    let now = {
        let c = app.world.resource::<GameClock>();
        c.day() as f64 * 24.0 + c.hour()
    };
    let hours = day as f64 * 24.0 + hour - now;
    assert!(hours > 0.0);
    app.world.write_message(WaitRequest { hours });
    for _ in 0..3 {
        app.update();
    }
}

#[test]
fn a_town_of_homes_and_workplaces_lives_its_days_from_its_peoples_trades() {
    let mut app = app();
    town(&mut app);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 1.0)
    });
    let people = folk(&mut app);
    for _ in 0..3 {
        app.update();
    }
    let who = |id: &str| people[FOLK.iter().position(|f| f.0 == id).unwrap()];
    let mut report = Vec::new();
    let mut check = |app: &App, when: &str, id: &str, kinds: &[SpotKind], room: &str| {
        let d = doing(app, who(id));
        let ok = d
            .as_ref()
            .is_some_and(|(k, r)| kinds.contains(k) && r == room);
        report.push(format!(
            "{when} {id}: {d:?}{}",
            if ok { "" } else { "  <- WRONG" }
        ));
        ok
    };
    use SpotKind::*;
    let mut ok = true;
    at(&mut app, 0, 3.0);
    ok &= check(&app, "3:00", "baker", &[Hearth], "town.bakery");
    ok &= check(&app, "3:00", "smith", &[Bed], "town.ward");
    ok &= check(&app, "3:00", "innkeeper", &[Bed], "town.inn");
    at(&mut app, 0, 9.0);
    ok &= check(&app, "9:00", "smith", &[Anvil], "town.smithy");
    ok &= check(&app, "9:00", "farmer", &[Field], "town.fields");
    // Day 0 is wash day: the housewife may be at the washing (tests/laundry.rs).
    let washing = app
        .world
        .resource::<engine_npc::laundry::Laundry>()
        .busy(who("wife"));
    ok &= washing || check(&app, "9:00", "wife", &[Hearth, Workbench], "town.ward");
    ok &= check(&app, "9:00", "merchant", &[Stall], "market");
    ok &= check(&app, "9:00", "priest", &[Altar], "town.chapel");
    ok &= check(&app, "9:00", "innkeeper", &[Counter], "town.inn");
    at(&mut app, 0, 10.0);
    ok &= check(&app, "10:00", "baker", &[Hearth, Counter], "town.bakery");
    at(&mut app, 0, 12.5);
    ok &= check(&app, "12:30", "smith", &[Chair, Hearth], "town.ward");
    ok &= check(&app, "12:30", "farmer", &[Chair, Hearth], "town.miller");
    at(&mut app, 0, 14.5);
    ok &= check(&app, "14:30", "baker", &[Bed], "town.bakery");
    at(&mut app, 0, 19.75);
    ok &= check(&app, "19:45", "smith", &[Chair], "town.inn");
    ok &= check(&app, "19:45", "innkeeper", &[Counter], "town.inn");
    at(&mut app, MARKET_DAY as u64, 9.5);
    // The housewife and the girl go round the stalls (tests/market.rs), or stand about.
    for id in ["wife", "girl"] {
        let shopping = app
            .world
            .resource::<engine_npc::market::Markets>()
            .shopping(who(id));
        ok &= shopping || check(&app, "market 9:30", id, &[Lean, Stall], "market");
    }
    ok &= check(&app, "market 9:30", "merchant", &[Stall], "market");
    at(&mut app, REST_DAY as u64, 10.0);
    for id in ["smith", "wife", "farmer", "girl", "merchant"] {
        ok &= check(&app, "rest day 10:00", id, &[Altar, Chair], "town.chapel");
    }
    eprintln!("{}", report.join("\n"));
    assert!(ok, "someone is not where their trade puts them");
}

#[test]
fn not_everyone_keeps_the_hour_to_the_minute() {
    let people: Vec<Resident> = (0..40)
        .map(|k| Resident::living(format!("npc.f{k}"), "farmer", "h", "f"))
        .collect();
    let off = |r: &Resident, day: u64| {
        let d = r.own_hour(6.0, day) - 6.0;
        assert!(d.abs() <= STAGGER_H as f64 + 1e-9, "{d}");
        d
    };
    let today: Vec<f64> = people.iter().map(|r| off(r, 4)).collect();
    let spread = today.iter().cloned().fold(f64::MIN, f64::max)
        - today.iter().cloned().fold(f64::MAX, f64::min);
    eprintln!("40 farmers' hours spread over {:.0} minutes", spread * 60.0);
    assert!(spread > STAGGER_H as f64, "spread {spread:.2} h");
    // The same each time it is asked, another tomorrow.
    assert!(people.iter().all(|r| off(r, 4) == off(r, 4)));
    let changed = people.iter().filter(|r| off(r, 4) != off(r, 5)).count();
    assert!(changed > 35);
    // A resident given its own day keeps it exactly.
    let exact = Resident::new("npc.x", trades::day("farmer", "h", "f"));
    assert_eq!(exact.own_hour(6.0, 4), 6.0);
    assert_eq!(Trade::of("farmer"), Trade::Farmer);
}
