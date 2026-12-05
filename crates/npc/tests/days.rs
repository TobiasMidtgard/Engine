//! NPC days (RPG wave 1, G6): a smith's day in a small village on the game clock. Tobin sleeps
//! upstairs in his house, comes down the stairs for breakfast, goes out of his door (opening
//! it and shutting it behind him) to the anvil in the smithy across the lane, eats at home at
//! noon, sits in the inn in the evening and goes back up to bed. A save in the middle of the
//! day reloads him at work behind the smithy's door; a wait puts everyone where the new hour
//! puts them; rain sends the farmer in from her field; a farmhand climbs a ladder to sleep in
//! the loft; a villager far from everyone costs nothing and is where his day puts him when
//! someone comes near.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::{Activity, Block, Phase, Resident, ResidentState, Schedule};
use engine_npc::nav::{NavLink, NavLinkKind, NavLinks};
use engine_npc::roads::NavRoads;
use engine_npc::*;
use engine_world::animation::AnimationTrigger;
use engine_world::physics::Collider;
use engine_world::{
    GameClock, Portal, PortalKind, PrecipitationKind, Room, SaveRegistry, SimulationFocus,
    SpotKind, SpotTaken, UseSpot, WaitRequest, WeatherState, WorldPlugin,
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
    // Someone standing in the lane: residents near it live their days in full.
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 1.7, 10.0)),
        SimulationFocus::default(),
    ));
    app
}

/// Move the one focus.
fn focus_at(app: &mut App, p: DVec3) {
    let mut q = app
        .world
        .query_filtered::<&mut Transform, With<SimulationFocus>>();
    for mut t in q.iter_mut(&mut app.world) {
        t.translation = p;
    }
}

fn solid(app: &mut App, min: DVec3, max: DVec3) {
    app.world.spawn((
        Transform::from_translation((min + max) * 0.5),
        Collider::cuboid(((max - min) * 0.5).as_vec3()),
    ));
}

/// Walls 0.3 m thick round `min..max` (X/Z, from the ground up to `top`) with a door 1.4 m
/// wide in the front (+Z) wall at `door_x`, a roof, a room named `name` inside and a door
/// portal. Returns the door's entity.
fn building(app: &mut App, name: &str, min: DVec2, max: DVec2, top: f64, door_x: f64) -> Entity {
    building_door(app, name, min, max, top, door_x, 1.4)
}

/// [`building`] with a door `door_w` meters wide.
fn building_door(
    app: &mut App,
    name: &str,
    min: DVec2,
    max: DVec2,
    top: f64,
    door_x: f64,
    door_w: f64,
) -> Entity {
    let t = 0.3;
    let hw = door_w * 0.5;
    let w = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    solid(app, w(min.x, 0.0, min.y), w(max.x, top, min.y + t));
    solid(app, w(min.x, 0.0, min.y), w(min.x + t, top, max.y));
    solid(app, w(max.x - t, 0.0, min.y), w(max.x, top, max.y));
    solid(app, w(min.x, 0.0, max.y - t), w(door_x - hw, top, max.y));
    solid(app, w(door_x + hw, 0.0, max.y - t), w(max.x, top, max.y));
    solid(
        app,
        w(door_x - hw, 2.2, max.y - t),
        w(door_x + hw, top, max.y),
    );
    solid(app, w(min.x, top, min.y), w(max.x, top + 0.2, max.y));
    let center = (min + max) * 0.5;
    let half = (max - min) * 0.5 - DVec2::splat(t);
    app.world.spawn((
        Transform::from_translation(DVec3::new(center.x, top * 0.5, center.y)),
        Room::new(
            name,
            Vec3::new(half.x as f32, top as f32 * 0.5, half.y as f32),
        ),
    ));
    app.world
        .spawn((
            Transform::from_translation(DVec3::new(door_x, 1.1, max.y - t * 0.5)),
            Portal {
                kind: PortalKind::Door,
                half_size: Vec2::new(hw as f32, 1.1),
                back: name.to_string(),
                ..Default::default()
            },
        ))
        .id()
}

/// A spot where someone does something, facing `facing` (X/Z).
fn spot(app: &mut App, at: DVec3, facing: Vec3, s: UseSpot) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z))),
            s,
        ))
        .id()
}

struct Village {
    house_door: Entity,
    smithy_door: Entity,
    bed: Entity,
    kitchen: Entity,
    anvil: Entity,
    inn_chair: Entity,
}

/// Tobin's house of two floors (x -5..5, z -4..4: stairs along the back wall, his bed
/// upstairs, the kitchen table downstairs), the smithy across the lane (x 9..17, z -4..4,
/// its anvil inside), the inn (x -17..-7, z -4..4), all doors facing the lane (+Z).
fn village(app: &mut App) -> Village {
    let house_door = building(
        app,
        "village.tobin",
        DVec2::new(-5.0, -4.0),
        DVec2::new(5.0, 4.0),
        5.6,
        0.0,
    );
    // Upper floor round the stairwell (x -4.7..0.7, z -3.7..-2.4), and the stairs.
    solid(app, DVec3::new(-4.7, 2.8, -2.4), DVec3::new(4.7, 3.0, 3.7));
    solid(app, DVec3::new(0.7, 2.8, -3.7), DVec3::new(4.7, 3.0, -2.4));
    for k in 1..=15 {
        let x0 = -3.5 + (k - 1) as f64 * 0.28;
        solid(
            app,
            DVec3::new(x0, 0.0, -3.7),
            DVec3::new(x0 + 0.28, 0.2 * k as f64, -2.4),
        );
    }
    let smithy_door = building(
        app,
        "village.smithy",
        DVec2::new(9.0, -4.0),
        DVec2::new(17.0, 4.0),
        4.0,
        13.0,
    );
    building(
        app,
        "village.inn",
        DVec2::new(-17.0, -4.0),
        DVec2::new(-7.0, 4.0),
        4.0,
        -12.0,
    );
    let use_spot = |kind: SpotKind, owner: &str, action: &str, room: &str| UseSpot {
        kind,
        owner: owner.into(),
        action: action.into(),
        room: room.into(),
        ..Default::default()
    };
    let bed = spot(
        app,
        DVec3::new(3.0, 3.0, 1.5),
        Vec3::Z,
        use_spot(SpotKind::Bed, "npc.tobin", "sleep", "village.tobin").during(21.0, 7.0),
    );
    let kitchen = spot(
        app,
        DVec3::new(2.5, 0.0, 1.0),
        -Vec3::X,
        use_spot(SpotKind::Chair, "household.tobin", "sit", "village.tobin"),
    );
    let anvil = spot(
        app,
        DVec3::new(13.0, 0.0, -1.0),
        -Vec3::Z,
        use_spot(SpotKind::Anvil, "npc.tobin", "hammer", "village.smithy").during(6.0, 20.0),
    );
    let inn_chair = spot(
        app,
        DVec3::new(-12.0, 0.0, -1.0),
        Vec3::X,
        use_spot(SpotKind::Chair, "", "sit", "village.inn"),
    );
    Village {
        house_door,
        smithy_door,
        bed,
        kitchen,
        anvil,
        inn_chair,
    }
}

fn tobin() -> Resident {
    Resident::new(
        "npc.tobin",
        Schedule::villager("village.tobin", "village.inn"),
    )
    .of("household.tobin")
    .home("village.tobin")
}

fn set_hour(app: &mut App, day: u64, hour: f64) {
    let mut c = app.world.resource_mut::<GameClock>();
    *c = GameClock {
        timescale: c.timescale,
        ..GameClock::at(day, hour)
    };
}

fn state(app: &App, e: Entity) -> ResidentState {
    app.world.get::<ResidentState>(e).unwrap().clone()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn spot_at(app: &App, s: Entity) -> DVec3 {
    app.world.get::<Transform>(s).unwrap().translation
}

/// Run until `done` or `secs` of world time pass; returns the seconds taken and the path
/// walked (a point every half second).
fn run_until(
    app: &mut App,
    who: Entity,
    secs: f64,
    mut done: impl FnMut(&App) -> bool,
) -> (f64, Vec<DVec3>) {
    let mut trail = Vec::new();
    let steps = (secs * 60.0) as usize;
    for k in 0..steps {
        app.update();
        if std::env::var("TRACE").is_ok_and(|v| v == "2") && k < 60 {
            let st = state(app, who);
            let nav = app.world.get::<engine_npc::nav::NavAgent>(who).unwrap();
            eprintln!(
                "{k}: {:.2?} {:?} {:?} path {:.1?}",
                pos(app, who),
                st.phase,
                nav.status,
                nav.path
            );
        }
        if k % 30 == 0 {
            trail.push(pos(app, who));
        }
        if done(app) {
            return (k as f64 / 60.0, trail);
        }
    }
    (secs, trail)
}

fn trace(label: &str, trail: &[DVec3]) {
    if std::env::var("TRACE").is_ok() {
        let pts: Vec<String> = trail
            .iter()
            .map(|p| format!("({:.1} {:.1} {:.1})", p.x, p.y, p.z))
            .collect();
        eprintln!("{label}: {}", pts.join(" "));
    }
}

fn using(app: &App, who: Entity, s: Entity) -> bool {
    let st = state(app, who);
    st.phase == Phase::Using
        && st
            .target
            .is_some_and(|t| t.distance(spot_at(app, s)) < 0.05)
        && pos(app, who).distance(spot_at(app, s)) < 0.3
}

#[test]
fn a_smiths_day_takes_him_down_the_stairs_out_of_his_door_to_the_anvil_and_back_to_bed() {
    let mut app = app();
    let v = village(&mut app);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 5.5)
    });
    let tobin = app.world.spawn((Transform::default(), tobin())).id();
    for _ in 0..3 {
        app.update();
    }
    // Spawned at half past five: where his day puts him, asleep in his bed upstairs.
    let st = state(&app, tobin);
    assert_eq!(st.activity, Activity::Sleep);
    assert!(
        using(&app, tobin, v.bed),
        "in bed: {:?} {st:?}",
        pos(&app, tobin)
    );
    assert!(
        app.world
            .get::<SpotTaken>(v.bed)
            .is_some_and(|t| t.by == tobin)
    );
    let anim = app
        .world
        .get::<engine_world::animation::AnimationParams>(tobin)
        .unwrap();
    assert_eq!(anim.get("sleep"), 1.0);

    // Six: down the stairs to breakfast at the kitchen table.
    set_hour(&mut app, 0, 6.0);
    // On his feet all the way down: each step down is stepped, not fallen (the animation
    // module would play a fall and a landing on every stair).
    let mut fell_on_stairs = 0;
    let (secs, trail) = run_until(&mut app, tobin, 60.0, |a| {
        let p = pos(a, tobin);
        let on_stairs = p.z < -2.3 && p.x > -3.6 && p.x < 0.8 && p.y > 0.1;
        if on_stairs
            && !a
                .world
                .get::<engine_world::locomotion::LocomotionState>(tobin)
                .unwrap()
                .grounded
        {
            fell_on_stairs += 1;
        }
        using(a, tobin, v.kitchen)
    });
    trace("breakfast", &trail);
    assert_eq!(fell_on_stairs, 0, "steps of the stairs taken as falls");
    assert!(
        using(&app, tobin, v.kitchen),
        "at the table after {secs:.0} s"
    );
    assert!(
        trail.iter().any(|p| p.z < -2.3 && p.y > 0.5 && p.y < 2.5),
        "came down the stairs: {trail:?}"
    );
    assert!(app.world.get::<SpotTaken>(v.bed).is_none(), "left his bed");
    let anim = app
        .world
        .get::<engine_world::animation::AnimationParams>(tobin)
        .unwrap();
    assert_eq!((anim.get("sleep"), anim.get("sit")), (0.0, 1.0));

    // Seven: out of his door, across the lane, in at the smithy's door, to the anvil.
    set_hour(&mut app, 0, 7.0);
    let mut opened = [false, false];
    let doors = [v.house_door, v.smithy_door];
    let (secs, trail) = run_until(&mut app, tobin, 90.0, |a| {
        for (k, d) in doors.iter().enumerate() {
            opened[k] |= a.world.get::<Portal>(*d).unwrap().open > 0.5;
        }
        using(a, tobin, v.anvil)
    });
    trace("to work", &trail);
    assert!(
        using(&app, tobin, v.anvil),
        "at the anvil after {secs:.0} s"
    );
    assert_eq!(opened, [true, true], "opened both doors on his way");
    // And shut them behind him.
    for _ in 0..30 {
        app.update();
    }
    assert!(app.world.get::<Portal>(v.house_door).unwrap().open < 0.5);
    assert!(app.world.get::<Portal>(v.smithy_door).unwrap().open < 0.5);
    let out_of_door = trail.iter().any(|p| p.z > 4.5 && p.x > -1.0 && p.x < 14.0);
    assert!(out_of_door, "walked down the lane: {trail:?}");

    // Six in the evening: to the inn.
    set_hour(&mut app, 0, 18.0);
    let (secs, trail) = run_until(&mut app, tobin, 120.0, |a| using(a, tobin, v.inn_chair));
    trace("to the inn", &trail);
    assert!(
        using(&app, tobin, v.inn_chair),
        "at the inn after {secs:.0} s"
    );

    // Nine at night: home, and up the stairs to bed (the bed is his from nine).
    set_hour(&mut app, 0, 22.0);
    let (secs, trail) = run_until(&mut app, tobin, 120.0, |a| using(a, tobin, v.bed));
    trace("to bed", &trail);
    assert!(using(&app, tobin, v.bed), "in bed after {secs:.0} s");
    assert!(trail.iter().any(|p| p.z < -2.3 && p.y > 0.5 && p.y < 2.5));
}

#[test]
fn a_save_at_noon_on_the_second_day_reloads_him_at_his_anvil_behind_the_smithy_door() {
    let mut app = app();
    let v = village(&mut app);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(1, 9.0)
    });
    let tobin = app.world.spawn((Transform::default(), tobin())).id();
    for _ in 0..3 {
        app.update();
    }
    assert!(using(&app, tobin, v.anvil));
    // What a save keeps: the clock and the components the NPC plugin registered for saved
    // entities, read the way the engine's save plugin reads them (found by `PersistentId`).
    let clock = serde_json::to_value(*app.world.resource::<GameClock>()).unwrap();
    let registry = app.world.resource::<SaveRegistry>().clone();
    let kept: Vec<_> = registry
        .components
        .iter()
        .filter(|c| c.name == "Resident" || c.name == "ResidentState")
        .map(|c| (c.insert, (c.get)(&app.world, tobin).expect("saved")))
        .collect();
    assert_eq!(
        kept.len(),
        2,
        "the NPC plugin saves Resident and ResidentState"
    );
    let at = *app.world.get::<Transform>(tobin).unwrap();

    // A fresh world: the village spawns again, then he does, as he was saved.
    let mut app = app_fresh();
    let v = village(&mut app);
    app.insert_resource(serde_json::from_value::<GameClock>(clock).unwrap());
    let tobin = app.world.spawn(at).id();
    for (insert, value) in kept {
        insert(&mut app.world, tobin, value).unwrap();
    }
    app.update();
    assert!(
        using(&app, tobin, v.anvil),
        "back at work: {:?}",
        state(&app, tobin)
    );
    assert_eq!(
        app.world.get::<SpotTaken>(v.anvil).map(|t| t.by),
        Some(tobin)
    );
}

fn app_fresh() -> App {
    app()
}

#[test]
fn a_save_mid_walk_reloads_him_walking_on_from_where_he_was() {
    let mut app = app();
    let v = village(&mut app);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 6.5)
    });
    let tobin = app.world.spawn((Transform::default(), tobin())).id();
    for _ in 0..3 {
        app.update();
    }
    set_hour(&mut app, 0, 7.0);
    // Some way down the lane.
    run_until(&mut app, tobin, 30.0, |a| pos(a, tobin).x > 6.5);
    let at = *app.world.get::<Transform>(tobin).unwrap();
    assert_eq!(state(&app, tobin).phase, Phase::Going);
    let clock = *app.world.resource::<GameClock>();
    let st = state(&app, tobin);

    let mut app = app_fresh();
    let v2 = village(&mut app);
    app.insert_resource(clock);
    let tobin = app.world.spawn((at, tobin_resident(), st)).id();
    app.update();
    assert!(
        pos(&app, tobin).distance(at.translation) < 0.2,
        "not placed at the anvil but walking on from where he was"
    );
    let (secs, _) = run_until(&mut app, tobin, 60.0, |a| using(a, tobin, v2.anvil));
    assert!(
        using(&app, tobin, v2.anvil),
        "walked on to work, {secs:.0} s"
    );
    let _ = v;
}

fn tobin_resident() -> Resident {
    tobin()
}

#[test]
fn a_wait_puts_him_where_the_new_hour_puts_him() {
    let mut app = app();
    let v = village(&mut app);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 9.0)
    });
    let tobin = app.world.spawn((Transform::default(), tobin())).id();
    for _ in 0..3 {
        app.update();
    }
    assert!(using(&app, tobin, v.anvil));
    app.world.write_message(WaitRequest { hours: 10.0 });
    app.update();
    app.update();
    assert!(
        using(&app, tobin, v.inn_chair),
        "at the inn the moment the wait ends: {:?}",
        pos(&app, tobin)
    );
    assert!(app.world.get::<SpotTaken>(v.anvil).is_none());
    // Moved by the wait, his body goes straight into sitting, not through sitting down.
    let settled = app
        .world
        .resource_mut::<Messages<AnimationTrigger>>()
        .drain()
        .any(|t| t.entity == tobin && t.name == "settle");
    assert!(settled, "settled into the chair");
}

#[test]
fn a_wait_swaps_a_shared_bunk_at_once_whoever_is_seen_to_first() {
    let mut app = app();
    let v = village(&mut app);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 12.0)
    });
    // One bunk at the inn for two hands: the watchman sleeps by day, the potboy by night.
    let bunk = spot(
        &mut app,
        DVec3::new(-15.0, 0.0, 2.0),
        Vec3::Z,
        UseSpot {
            kind: SpotKind::Bed,
            owner: "household.bunk".into(),
            action: "sleep".into(),
            room: "village.inn".into(),
            ..Default::default()
        },
    );
    let hand = |id: &str, sleep: (f32, f32)| {
        Resident::new(
            id,
            Schedule {
                blocks: vec![
                    Block::new(sleep.0, sleep.1, Activity::Sleep).in_room("village.inn"),
                    Block::new(sleep.1, sleep.0, Activity::Inn).in_room("village.inn"),
                ],
                week: 7,
            },
        )
        .of("household.bunk")
    };
    // The potboy's turn comes first (by id), while the watchman still holds the bunk.
    let potboy = app
        .world
        .spawn((Transform::default(), hand("npc.a_potboy", (23.0, 8.0))))
        .id();
    let watchman = app
        .world
        .spawn((Transform::default(), hand("npc.b_watchman", (8.0, 23.0))))
        .id();
    app.update_n(3);
    assert!(using(&app, watchman, bunk), "the watchman sleeps by day");
    assert!(using(&app, potboy, v.inn_chair), "the potboy sits by day");
    app.world.write_message(WaitRequest { hours: 11.5 });
    app.update();
    app.update();
    assert!(using(&app, potboy, bunk), "the potboy in the bunk at once");
    assert!(
        using(&app, watchman, v.inn_chair),
        "the watchman up at once"
    );
    assert_eq!(app.world.get::<SpotTaken>(bunk).map(|t| t.by), Some(potboy));
    assert_eq!(
        app.world.get::<SpotTaken>(v.inn_chair).map(|t| t.by),
        Some(watchman)
    );
}

#[test]
fn rain_sends_the_farmer_in_from_her_field_to_her_kitchen() {
    let mut app = app();
    let v = village(&mut app);
    // Edda farms the field behind the lane and shares the house's table.
    let mut hoe = UseSpot::new(SpotKind::Field).owned_by("npc.edda");
    hoe.action = "hoe".into();
    let field = spot(&mut app, DVec3::new(4.0, 0.0, 14.0), Vec3::X, hoe);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 9.0)
    });
    let edda = Resident::new(
        "npc.edda",
        Schedule {
            blocks: vec![Block::new(6.0, 20.0, Activity::Work)],
            week: 7,
        },
    )
    .of("household.tobin")
    .home("village.tobin");
    let edda = app.world.spawn((Transform::default(), edda)).id();
    for _ in 0..3 {
        app.update();
    }
    assert!(using(&app, edda, field), "hoeing");
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.precipitation_mm_h = 6.0;
        w.precipitation_kind = PrecipitationKind::Rain;
    }
    let (secs, trail) = run_until(&mut app, edda, 60.0, |a| using(a, edda, v.kitchen));
    trace("in from the rain", &trail);
    let st = state(&app, edda);
    assert!(st.sheltering && st.activity == Activity::Shelter, "{st:?}");
    assert!(
        using(&app, edda, v.kitchen),
        "at the kitchen table, {secs:.0} s"
    );
    // The rain stops: back out to the field.
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 0.0;
    let (secs, _) = run_until(&mut app, edda, 60.0, |a| using(a, edda, field));
    assert!(using(&app, edda, field), "back to the field, {secs:.0} s");
}

#[test]
fn a_joiner_goes_in_single_file_through_a_real_cottage_door() {
    let mut app = app();
    // A cottage (x 20..26, z -4..4) with an old 0.8 m door: no wider than an agent's
    // clearance on the grid, so only the doorway's link joins the lane to the room.
    let door = building_door(
        &mut app,
        "lane.cottage",
        DVec2::new(20.0, -4.0),
        DVec2::new(26.0, 4.0),
        3.0,
        23.0,
        0.8,
    );
    let mut bench = UseSpot::new(SpotKind::Workbench).owned_by("npc.ola");
    bench.action = "saw".into();
    let bench = spot(&mut app, DVec3::new(23.0, 0.0, -1.5), -Vec3::Z, bench);
    let mut post = UseSpot::new(SpotKind::Lean);
    post.action = "lean".into();
    let yard = spot(&mut app, DVec3::new(23.0, 0.0, 11.0), Vec3::Z, post);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 5.0)
    });
    let ola = Resident::new(
        "npc.ola",
        Schedule {
            blocks: vec![
                Block::new(6.0, 20.0, Activity::Work),
                Block::new(20.0, 6.0, Activity::Wander),
            ],
            week: 7,
        },
    );
    let ola = app.world.spawn((Transform::default(), ola)).id();
    for _ in 0..3 {
        app.update();
    }
    assert!(using(&app, ola, yard), "leaning in the yard at five");
    assert!(
        app.world
            .resource::<NavLinks>()
            .doors
            .iter()
            .any(|l| l.kind == NavLinkKind::Door && (l.a.x - 23.0).abs() < 0.01),
        "the cottage door has its link"
    );
    set_hour(&mut app, 0, 7.0);
    let mut opened = false;
    let mut through = false;
    let (secs, trail) = run_until(&mut app, ola, 60.0, |a| {
        opened |= a.world.get::<Portal>(door).unwrap().open > 0.5;
        let p = pos(a, ola);
        through |= (p.z - 3.85).abs() < 0.2 && (p.x - 23.0).abs() < 0.2;
        using(a, ola, bench)
    });
    trace("through the cottage door", &trail);
    assert!(using(&app, ola, bench), "at the bench, {secs:.0} s");
    assert!(through, "single file through the middle of the doorway");
    assert!(opened, "the door was opened to go in");
    assert!(
        app.world.get::<Portal>(door).unwrap().open < 0.1,
        "and shut behind"
    );
}

#[test]
fn a_carter_takes_the_road_round_the_long_wall_to_the_next_hamlet() {
    let mut app = app();
    // Two hamlets 240 m apart with a long wall between them (a field boundary, a river bank),
    // open only past its east end, where the road goes round. Far past the grid's search
    // window: only the road says which way round it is.
    solid(
        &mut app,
        DVec3::new(-400.0, 0.0, 119.0),
        DVec3::new(170.0, 3.0, 121.0),
    );
    app.world.resource_mut::<NavRoads>().add_road(&[
        DVec2::new(0.0, 0.0),
        DVec2::new(180.0, 20.0),
        DVec2::new(185.0, 120.0),
        DVec2::new(180.0, 220.0),
        DVec2::new(0.0, 240.0),
    ]);
    let mut post = UseSpot::new(SpotKind::Lean);
    post.action = "lean".into();
    let home = spot(&mut app, DVec3::new(0.0, 0.0, -3.0), Vec3::Z, post);
    let mut stall = UseSpot::new(SpotKind::Stall).owned_by("npc.bryn");
    stall.action = "sell".into();
    let market = spot(&mut app, DVec3::new(2.0, 0.0, 243.0), -Vec3::Z, stall);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 5.0)
    });
    let bryn = Resident::new(
        "npc.bryn",
        Schedule {
            blocks: vec![
                Block::new(6.0, 20.0, Activity::Work),
                Block::new(20.0, 6.0, Activity::Wander),
            ],
            week: 7,
        },
    );
    let bryn = app.world.spawn((Transform::default(), bryn)).id();
    for _ in 0..3 {
        app.update();
    }
    assert!(using(&app, bryn, home), "at home at five");
    set_hour(&mut app, 0, 7.0);
    // Someone walks beside him all the way, so he is walked, never placed.
    let mut trail = Vec::new();
    let mut by_the_gap = false;
    let steps = 600 * 60;
    let mut k = 0;
    while k < steps && !using(&app, bryn, market) {
        let p = pos(&app, bryn);
        focus_at(&mut app, p + DVec3::new(0.0, 1.7, 0.0));
        app.update();
        assert!(
            app.world.get::<engine_npc::rest::Resting>(bryn).is_none(),
            "walked, not placed"
        );
        by_the_gap |= p.distance(DVec3::new(185.0, 0.0, 120.0)) < 12.0;
        if k % 60 == 0 {
            trail.push(p);
        }
        k += 1;
    }
    trace("by road round the wall", &trail);
    assert!(
        using(&app, bryn, market),
        "at his stall in the next hamlet after {:.0} s, at {:.1?}",
        k as f64 / 60.0,
        pos(&app, bryn)
    );
    assert!(by_the_gap, "round the wall's end where the road goes");
}

#[test]
fn a_farmhand_climbs_the_ladder_to_sleep_in_the_loft() {
    let mut app = app();
    // A loft 3 m up on solid stalls (x 20..26, z 10..16); a ladder up its front.
    solid(
        &mut app,
        DVec3::new(20.0, 0.0, 10.0),
        DVec3::new(26.0, 3.0, 16.0),
    );
    app.world.resource_mut::<NavLinks>().add(NavLink {
        a: DVec3::new(23.0, 0.0, 17.0),
        b: DVec3::new(23.0, 3.0, 15.5),
        both_ways: true,
        kind: NavLinkKind::Ladder,
        cost: 3.0,
    });
    let mut straw = UseSpot::new(SpotKind::Bed).owned_by("npc.wim");
    straw.action = "sleep".into();
    let loft = spot(&mut app, DVec3::new(24.0, 3.0, 12.0), Vec3::X, straw);
    let mut post = UseSpot::new(SpotKind::Lean);
    post.action = "lean".into();
    let yard = spot(&mut app, DVec3::new(18.0, 0.0, 22.0), Vec3::Z, post);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 20.0)
    });
    let wim = Resident::new(
        "npc.wim",
        Schedule {
            blocks: vec![
                Block::new(21.0, 6.0, Activity::Sleep),
                Block::new(6.0, 21.0, Activity::Wander),
            ],
            week: 7,
        },
    );
    let wim = app.world.spawn((Transform::default(), wim)).id();
    for _ in 0..3 {
        app.update();
    }
    assert!(using(&app, wim, yard), "leaning in the yard");
    set_hour(&mut app, 0, 21.0);
    let mut climbed = false;
    let (secs, trail) = run_until(&mut app, wim, 60.0, |a| {
        let p = pos(a, wim);
        climbed |= (p.z - 16.5).abs() < 1.0 && p.y > 0.8 && p.y < 2.2;
        using(a, wim, loft)
    });
    trace("up the ladder", &trail);
    assert!(using(&app, wim, loft), "in the straw, {secs:.0} s");
    assert!(climbed, "up the ladder: {trail:?}");
}

#[test]
fn far_from_everyone_he_rests_and_is_where_his_day_puts_him_when_someone_comes() {
    let mut app = app();
    let v = village(&mut app);
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 9.0)
    });
    let tobin = app.world.spawn((Transform::default(), tobin())).id();
    for _ in 0..3 {
        app.update();
    }
    assert!(using(&app, tobin, v.anvil));
    // Everyone walks off 2 km.
    focus_at(&mut app, DVec3::new(2000.0, 0.0, 0.0));
    for _ in 0..5 {
        app.update();
    }
    assert!(app.world.get::<engine_npc::rest::Resting>(tobin).is_some());
    // Evening comes (time passes, nobody waits): he does nothing while far.
    set_hour(&mut app, 0, 19.0);
    for _ in 0..5 {
        app.update();
    }
    // Someone comes back: he is at the inn, not on his way.
    focus_at(&mut app, DVec3::new(0.0, 1.7, 10.0));
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world.get::<engine_npc::rest::Resting>(tobin).is_none());
    assert!(
        using(&app, tobin, v.inn_chair),
        "at the inn: {:?}",
        pos(&app, tobin)
    );
}
