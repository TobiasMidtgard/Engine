//! Errands and fire (RPG wave 2): the Seal Wardens of the opening walk up to the hand and ask,
//! search the tavern room by room and find the one hiding behind the bar only from beside it,
//! and tail the hand down the road at a distance; villagers run out of a burning house, a third
//! of them fetch water from the well and throw it, and the rest stand back and watch, the
//! children further off; a beam falling or a room flashing over is heard, and everyone near
//! takes the alarm at once.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_npc::days::{Activity, Block, Phase, Resident, ResidentState, Schedule};
use engine_npc::errands::{self, Errand, FireRole, Task, Whom};
use engine_npc::*;
use engine_world::physics::Collider;
use engine_world::{
    GameClock, HeatField, PersistentId, Portal, PortalKind, Room, SimulationFocus, SpotKind,
    StoryEvent, UseSpot, WorldPlugin,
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
    app.insert_resource(GameClock {
        timescale: 0.0,
        ..GameClock::at(0, 20.0)
    });
    app
}

fn solid(app: &mut App, min: DVec3, max: DVec3) {
    app.world.spawn((
        Transform::from_translation((min + max) * 0.5),
        Collider::cuboid(((max - min) * 0.5).as_vec3()),
    ));
}

/// Walls round `min..max` (X/Z, up to 3 m) with a door 1.4 m wide in the front (+Z) wall at
/// `door_x`, a roof, a room `name` and the door's portal.
fn building(app: &mut App, name: &str, min: DVec2, max: DVec2, door_x: f64) {
    let (t, top, hw) = (0.3, 3.0, 0.7);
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
    let c = (min + max) * 0.5;
    let half = (max - min) * 0.5 - DVec2::splat(t);
    app.world.spawn((
        Transform::from_translation(DVec3::new(c.x, top * 0.5, c.y)),
        Room::new(
            name,
            Vec3::new(half.x as f32, top as f32 * 0.5, half.y as f32),
        ),
    ));
    app.world.spawn((
        Transform::from_translation(DVec3::new(door_x, 1.1, max.y - t * 0.5)),
        Portal {
            kind: PortalKind::Door,
            half_size: Vec2::new(hw as f32, 1.1),
            back: name.to_string(),
            ..Default::default()
        },
    ));
}

fn spot(app: &mut App, at: DVec3, kind: SpotKind) -> Entity {
    app.world
        .spawn((Transform::from_translation(at), UseSpot::new(kind)))
        .id()
}

fn pos(app: &App, e: Entity) -> DVec3 {
    app.world.get::<Transform>(e).unwrap().translation
}

fn state(app: &App, e: Entity) -> ResidentState {
    app.world.get::<ResidentState>(e).unwrap().clone()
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

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// The hand (the player's body: something with a persistent id that walks where it is put).
fn hand(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            PersistentId(77),
            SimulationFocus::default(),
        ))
        .id()
}

/// A Seal Warden: a resident with nothing in its day, sent on `errand`.
fn warden(app: &mut App, name: &str, at: DVec3, errand: Errand) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Resident::new(format!("npc.{name}"), Schedule::default()),
            errand,
        ))
        .id()
}

fn steps(app: &mut App, secs: f64) {
    for _ in 0..(secs * 60.0) as usize {
        app.update();
    }
}

#[test]
fn a_warden_walks_up_to_the_hand_asks_once_and_goes_after_him_when_he_walks_off() {
    let mut app = app();
    let me = hand(&mut app, DVec3::new(0.0, 0.0, 0.0));
    let ask = Errand::new(Task::Ask {
        whom: Whom::id(PersistentId(77)),
    })
    .named("wardens.ask");
    let w = warden(&mut app, "warden_a", DVec3::new(3.0, 0.0, 24.0), ask);
    steps(&mut app, 25.0);
    let asked = told(&app, "ask");
    assert_eq!(asked.len(), 1, "asked once: {asked:?}");
    assert_eq!(asked[0].item, "wardens.ask");
    assert_eq!(asked[0].target, Some(me));
    let d = flat(pos(&app, w), pos(&app, me));
    assert!((1.0..2.0).contains(&d), "at talking distance: {d:.2}");
    let st = state(&app, w);
    assert_eq!(st.activity, Activity::Errand);
    let face = (app.world.get::<Transform>(w).unwrap().rotation * Vec3::NEG_Z).with_y(0.0);
    let to = (pos(&app, me) - pos(&app, w))
        .as_vec3()
        .with_y(0.0)
        .normalize();
    assert!(face.normalize().dot(to) > 0.9, "facing the hand");
    // The hand walks off 10 m: the warden comes after him, and does not ask again.
    app.world.get_mut::<Transform>(me).unwrap().translation = DVec3::new(-10.0, 0.0, 0.0);
    steps(&mut app, 12.0);
    let d = flat(pos(&app, w), pos(&app, me));
    assert!(d < 2.5, "caught up: {d:.2}");
    assert_eq!(told(&app, "ask").len(), 1);
    // Off the errand, it goes back to its day.
    app.world.entity_mut(w).remove::<Errand>();
    steps(&mut app, 1.0);
    assert_ne!(state(&app, w).activity, Activity::Errand);
}

/// The tavern: the taproom (x -8..0) and the kitchen behind it (x 0..8), each with a door to
/// the lane (+Z), a hiding place behind the bar and one in the kitchen's coal store.
fn tavern(app: &mut App) -> (DVec3, DVec3) {
    building(
        app,
        "valley.inn.taproom",
        DVec2::new(-8.0, -5.0),
        DVec2::new(0.0, 5.0),
        -4.0,
    );
    building(
        app,
        "valley.inn.kitchen",
        DVec2::new(0.0, -5.0),
        DVec2::new(8.0, 5.0),
        4.0,
    );
    let bar = DVec3::new(-6.5, 0.0, -3.5);
    let coal = DVec3::new(6.5, 0.0, -3.5);
    spot(app, bar, errands::hide_kind());
    spot(app, coal, errands::hide_kind());
    (bar, coal)
}

#[test]
fn wardens_search_the_tavern_room_by_room_and_find_the_hand_in_the_coal_store_only_from_beside_it()
{
    let mut app = app();
    let (_bar, coal) = tavern(&mut app);
    // The hand tucked into the coal store in the kitchen, in the room's far corner.
    let me = hand(&mut app, coal);
    let search = Errand::new(Task::Search {
        rooms: vec!["valley.inn.taproom".into(), "valley.inn.kitchen".into()],
        whom: Whom::id(PersistentId(77)),
    })
    .named("wardens.search");
    let w = warden(&mut app, "warden_b", DVec3::new(-4.0, 0.0, 9.0), search);
    let mut kitchen_at = None;
    let mut closest_before = f64::MAX;
    for k in 0..(120 * 60) {
        app.update();
        let p = pos(&app, w);
        if k % 60 == 0 && std::env::var("TRACE").is_ok() {
            let st = state(&app, w);
            eprintln!("{k}: {p:.1?} {:?} stop {}", st.phase, st.errand.stop);
        }
        if p.x > 0.3 && p.z < 4.5 && kitchen_at.is_none() {
            kitchen_at = Some(k);
        }
        if told(&app, "found").is_empty() {
            closest_before = closest_before.min(flat(p, coal));
        } else {
            break;
        }
    }
    let found = told(&app, "found");
    assert_eq!(found.len(), 1, "found the hand");
    assert_eq!(found[0].target, Some(me));
    assert_eq!(found[0].place, "valley.inn.kitchen");
    assert!(kitchen_at.is_some(), "it went through to the kitchen");
    assert!(
        flat(pos(&app, w), coal) <= errands::CHECK_HIDE_M + 0.2,
        "from beside the coal store: {:.2}",
        flat(pos(&app, w), coal)
    );
    assert!(told(&app, "searched").is_empty());
    let _ = closest_before;
}

#[test]
fn with_nobody_there_the_search_ends_searched_after_every_room_and_hiding_place() {
    let mut app = app();
    let (bar, coal) = tavern(&mut app);
    let _me = hand(&mut app, DVec3::new(40.0, 0.0, 40.0));
    let search = Errand::new(Task::Search {
        rooms: vec!["valley.inn".into()],
        whom: Whom::id(PersistentId(77)),
    });
    let w = warden(&mut app, "warden_c", DVec3::new(-4.0, 0.0, 9.0), search);
    let (mut near_bar, mut near_coal) = (false, false);
    for _ in 0..(150 * 60) {
        app.update();
        let p = pos(&app, w);
        near_bar |= flat(p, bar) < 0.9;
        near_coal |= flat(p, coal) < 0.9;
        if !told(&app, "searched").is_empty() {
            break;
        }
    }
    assert_eq!(told(&app, "searched").len(), 1, "searched everywhere");
    assert!(
        near_bar && near_coal,
        "looked behind the bar and in the coal store"
    );
    assert!(told(&app, "found").is_empty());
}

#[test]
fn a_warden_tails_the_hand_down_the_road_keeping_his_distance() {
    let mut app = app();
    let me = hand(&mut app, DVec3::new(0.0, 0.0, 0.0));
    let follow = Errand::new(Task::Follow {
        whom: Whom::id(PersistentId(77)),
        gap: 20.0,
    });
    let w = warden(&mut app, "warden_d", DVec3::new(0.0, 0.0, 30.0), follow);
    // The hand walks east at a walk for a minute and a half, then stops.
    let mut gaps = Vec::new();
    for k in 0..(100 * 60) {
        if k < 90 * 60 {
            app.world.get_mut::<Transform>(me).unwrap().translation.x += 1.3 / 60.0;
            // The one focus goes with him.
        }
        app.update();
        if k > 30 * 60 && k % 60 == 0 {
            gaps.push(flat(pos(&app, w), pos(&app, me)));
        }
    }
    let lo = gaps.iter().copied().fold(f64::MAX, f64::min);
    let hi = gaps.iter().copied().fold(0.0, f64::max);
    assert!(lo > 17.0, "never closer than the gap: {lo:.1} {gaps:.1?}");
    assert!(hi < 34.0, "never far behind: {hi:.1} {gaps:.1?}");
    // Stopped: it stops too, at the gap.
    let end = flat(pos(&app, w), pos(&app, me));
    assert!((18.0..24.0).contains(&end), "{end:.1}");
    assert_eq!(state(&app, w).phase, Phase::Idle);
}

/// Heat round `at` (°C over the air), as the fire module writes it.
fn burn(app: &mut App, at: DVec3, radius: f64, c: f32) {
    let mut heat = app.world.resource_mut::<HeatField>();
    let r = radius.ceil() as i32;
    let center = heat.grid.cell_at(at);
    for dx in -r..=r {
        for dz in -r..=r {
            let cell = center + IVec2::new(dx, dz);
            let p = heat.grid.cell_center(cell);
            let d = DVec2::new(p.x - at.x, p.y - at.z).length();
            if d <= radius {
                heat.grid
                    .set(cell, c * (1.0 - (d / (radius + 1.0)) as f32 * 0.5));
            }
        }
    }
}

#[test]
fn villagers_run_out_of_a_burning_house_fetch_water_from_the_well_and_the_rest_stand_back_and_watch()
 {
    let mut app = app();
    building(
        &mut app,
        "valley.home",
        DVec2::new(-6.0, -5.0),
        DVec2::new(6.0, 5.0),
        0.0,
    );
    let well = spot(&mut app, DVec3::new(0.0, 0.0, 30.0), errands::well_kind());
    let _ = well;
    let _focus = hand(&mut app, DVec3::new(0.0, 0.0, 20.0));
    // Twelve villagers at supper inside, two of them children.
    let mut folk = Vec::new();
    for k in 0..12 {
        let at = DVec3::new(
            -4.0 + (k % 4) as f64 * 2.6,
            0.0,
            -3.0 + (k / 4) as f64 * 2.5,
        );
        let mut r = Resident::new(
            format!("npc.villager{k}"),
            Schedule {
                blocks: vec![Block::new(0.0, 0.0, Activity::Wander).in_room("valley.home")],
                week: 7,
            },
        );
        if k < 2 {
            r = r.of("child");
        }
        folk.push(app.world.spawn((Transform::from_translation(at), r)).id());
    }
    steps(&mut app, 2.0);
    // The house catches.
    let fire = DVec3::new(0.0, 0.0, 0.0);
    burn(&mut app, fire, 6.0, 400.0);
    let mut out_at = vec![None; folk.len()];
    let mut carried = false;
    let (mut smoke, mut drew, mut aghast) = (false, false, false);
    let cough_cursor = app
        .world
        .resource::<Messages<engine_world::animation::AnimationTrigger>>()
        .get_cursor();
    let mut cough_cursor = cough_cursor;
    let mut coughs = 0;
    let mut douse_cursor = app
        .world
        .resource::<Messages<engine_world::Douse>>()
        .get_cursor();
    let mut douses: Vec<engine_world::Douse> = Vec::new();
    for k in 0..(90 * 60) {
        app.update();
        coughs += cough_cursor
            .read(
                app.world
                    .resource::<Messages<engine_world::animation::AnimationTrigger>>(),
            )
            .filter(|t| t.name == "cough")
            .count();
        douses.extend(
            douse_cursor
                .read(app.world.resource::<Messages<engine_world::Douse>>())
                .copied(),
        );
        let param = |e: Entity, p: &str| {
            app.world
                .get::<engine_world::animation::AnimationParams>(e)
                .is_some_and(|a| a.get(p) > 0.5)
        };
        smoke |= folk.iter().any(|&e| param(e, "smoke"));
        drew |= folk.iter().any(|&e| param(e, "draw_water"));
        aghast |= folk.iter().any(|&e| param(e, "aghast"));
        for (i, &e) in folk.iter().enumerate() {
            if out_at[i].is_none() && flat(pos(&app, e), fire) >= errands::CLEAR_M - 1.0 {
                out_at[i] = Some(k);
            }
        }
        carried |= folk.iter().any(|&e| {
            app.world
                .get::<engine_world::animation::AnimationParams>(e)
                .is_some_and(|a| a.get("carry") > 0.5)
        });
    }
    for (i, &e) in folk.iter().enumerate() {
        let st = state(&app, e);
        assert_eq!(
            st.activity,
            Activity::Fire,
            "villager {i} knows of the fire"
        );
        assert!(
            out_at[i].is_some(),
            "villager {i} got out: {:?}",
            pos(&app, e)
        );
    }
    let roles: Vec<FireRole> = folk
        .iter()
        .map(|&e| state(&app, e).alarm.unwrap().role)
        .collect();
    let fetchers = roles.iter().filter(|r| **r == FireRole::Water).count();
    assert!((2..=6).contains(&fetchers), "{roles:?}");
    assert!(carried, "buckets carried");
    assert!(
        smoke && coughs >= 3,
        "out through the smoke, coughing: {coughs}"
    );
    assert!(drew, "water drawn at the well");
    assert!(aghast, "the watchers aghast");
    let thrown: u32 = folk
        .iter()
        .map(|&e| state(&app, e).alarm.unwrap().throws)
        .sum();
    assert!(thrown >= 2, "water thrown: {thrown}");
    // Each bucket lands on the fire's edge, going at it, for the fire to quench.
    assert_eq!(
        douses.len() as u32,
        thrown,
        "a douse for each bucket thrown"
    );
    for d in &douses {
        let at = flat(d.at, fire);
        let toward = DVec2::new(fire.x - d.at.x, fire.z - d.at.z).normalize();
        let going = DVec2::new(d.velocity.x as f64, d.velocity.z as f64).normalize();
        // (The house burns 6 m round its middle; each thrower aims at the flames nearest it.)
        assert!(
            (2.0..7.0).contains(&at),
            "the water lands on the flames' edge: {at:.1} m from the middle"
        );
        assert!(going.dot(toward) > 0.5, "thrown at the fire");
        assert!(d.velocity.y < 0.0 && d.water_kg >= 8.0 && d.source.is_some());
    }
    for (i, &e) in folk.iter().enumerate() {
        let st = state(&app, e);
        if st.alarm.unwrap().role != FireRole::Watch {
            continue;
        }
        let d = flat(pos(&app, e), fire);
        let [lo, hi] = if i < 2 {
            errands::WATCH_FAR_M
        } else {
            errands::WATCH_M
        };
        assert!(d > lo - 3.0 && d < hi + 3.0, "watcher {i} at {d:.1}");
        let face = (app.world.get::<Transform>(e).unwrap().rotation * Vec3::NEG_Z).with_y(0.0);
        let to = (fire - pos(&app, e)).as_vec3().with_y(0.0).normalize();
        assert!(
            face.normalize().dot(to) > 0.8,
            "watcher {i} watches the fire"
        );
    }
    // The fire goes out: after a while they go back to their day.
    app.world.resource_mut::<HeatField>().grid.fill(0.0);
    steps(&mut app, errands::ALARM_END_S + 3.0);
    assert!(folk.iter().all(|&e| state(&app, e).alarm.is_none()));
}

#[derive(Resource, Default)]
struct Heard(Vec<(DVec3, f32)>);

fn hear(mut r: MessageReader<engine_world::NoiseEvent>, mut heard: ResMut<Heard>) {
    heard.0.extend(r.read().map(|n| (n.position, n.radius)));
}

#[test]
fn a_falling_beam_or_a_flashover_is_heard_and_everyone_near_takes_the_alarm_at_once() {
    let mut app = app();
    app.init_resource::<Heard>();
    app.add_systems(Last, hear);
    let _focus = hand(&mut app, DVec3::new(0.0, 0.0, 30.0));
    let beam = app
        .world
        .spawn(Transform::from_translation(DVec3::new(0.0, 3.0, 0.0)))
        .id();
    app.world.spawn((
        Transform::from_translation(DVec3::new(100.0, 0.0, 0.0)),
        Room {
            name: "valley.barn".into(),
            boxes: vec![engine_world::RoomBox {
                center: Vec3::new(0.0, 2.0, 0.0),
                half_extents: Vec3::new(5.0, 2.0, 4.0),
            }],
            ..Default::default()
        },
    ));
    let folk = |app: &mut App, name: &str, at: DVec3| {
        app.world
            .spawn((
                Transform::from_translation(at),
                Resident::new(format!("npc.{name}"), Schedule::default()),
            ))
            .id()
    };
    let near = folk(&mut app, "near", DVec3::new(8.0, 0.0, 6.0));
    let far = folk(&mut app, "far", DVec3::new(-50.0, 0.0, 10.0));
    let barn = folk(&mut app, "barn", DVec3::new(112.0, 0.0, 10.0));
    // One right under the beam drops and covers its head before it runs.
    let under = folk(&mut app, "under", DVec3::new(2.5, 0.0, 1.5));
    app.world
        .entity_mut(under)
        .insert(engine_world::animation::AnimationParams::default());
    steps(&mut app, 1.0);
    assert!(state(&app, near).alarm.is_none(), "no heat, no alarm");
    app.world.write_message(StoryEvent {
        kind: "beam_falls".into(),
        target: Some(beam),
        place: "valley.home".into(),
        ..Default::default()
    });
    steps(&mut app, 0.2);
    let a = state(&app, near)
        .alarm
        .expect("the one near takes the alarm at once");
    assert!(
        a.fire.distance(DVec3::new(0.0, 3.0, 0.0)) < 1e-6,
        "from the beam"
    );
    assert!(
        state(&app, far).alarm.is_none(),
        "50 m off it is only a noise"
    );
    assert!(state(&app, barn).alarm.is_none());
    let cower = |app: &App, e: Entity| {
        app.world
            .get::<engine_world::animation::AnimationParams>(e)
            .unwrap()
            .get("cower")
    };
    assert_eq!(cower(&app, under), 1.0, "the one under it cowers");
    let start = pos(&app, under);
    steps(&mut app, 1.5);
    assert_eq!(cower(&app, under), 1.0);
    assert!(
        flat(pos(&app, under), start) < 0.3,
        "where it stands: {:.2?}",
        pos(&app, under)
    );
    assert!(
        state(&app, near).alarm.unwrap().cower_until == 0.0,
        "10 m off it runs at once"
    );
    let heard = &app.world.resource::<Heard>().0;
    assert!(
        heard
            .iter()
            .any(|(p, r)| p.distance(DVec3::new(0.0, 3.0, 0.0)) < 1e-6 && *r > 50.0),
        "the crash is a noise: {heard:?}"
    );
    // A room flashing over has no thing to point at: the room's middle.
    app.world.write_message(StoryEvent {
        kind: "room_flashover".into(),
        place: "valley.barn".into(),
        ..Default::default()
    });
    steps(&mut app, 0.2);
    let a = state(&app, barn)
        .alarm
        .expect("the barn's neighbour takes it");
    assert!(a.fire.distance(DVec3::new(100.0, 2.0, 0.0)) < 1e-6);
    // The one near gets away from it.
    steps(&mut app, 8.0);
    assert!(
        flat(pos(&app, near), DVec3::ZERO) > 14.0,
        "it moves off: {:.1?}",
        pos(&app, near)
    );
    assert_eq!(cower(&app, under), 0.0, "then it is up");
    assert!(
        flat(pos(&app, under), DVec3::ZERO) > 10.0,
        "and away: {:.1?}",
        pos(&app, under)
    );
}

#[test]
fn npc_errand_sends_anyone_named_and_takes_it_off_again() {
    let mut app = app();
    let _focus = hand(&mut app, DVec3::new(0.0, 0.0, 30.0));
    let coat = app
        .world
        .spawn((Transform::default(), Name::new("grey_coat")))
        .id();
    let call = |app: &mut App, args: serde_json::Value| {
        engine_core::registry::call_api(&mut app.world, "npc.errand", args)
    };
    call(
        &mut app,
        serde_json::json!({"who": "grey_coat", "task": "go_to", "at": [10, 0, 0], "name": "wardens.door", "run": true}),
    )
    .unwrap();
    assert!(app.world.get::<Resident>(coat).is_some(), "made a resident");
    steps(&mut app, 8.0);
    assert!(flat(pos(&app, coat), DVec3::new(10.0, 0.0, 0.0)) < 0.6);
    assert!(
        told(&app, "arrive")
            .iter()
            .any(|e| e.item == "wardens.door")
    );
    // Ask the player (the focus, by its persistent id).
    let r = call(
        &mut app,
        serde_json::json!({"who": "grey_coat", "task": "ask"}),
    )
    .unwrap();
    assert_eq!(r["errand"]["task"]["whom"]["id"], 77);
    steps(&mut app, 30.0);
    assert!(
        flat(pos(&app, coat), DVec3::new(0.0, 0.0, 30.0)) < 2.5,
        "{:.1?}",
        pos(&app, coat)
    );
    assert!(!told(&app, "ask").is_empty());
    let r = call(
        &mut app,
        serde_json::json!({"who": "grey_coat", "off": true}),
    )
    .unwrap();
    assert_eq!(r["off"], true);
    assert!(app.world.get::<Errand>(coat).is_none());
    assert!(
        call(
            &mut app,
            serde_json::json!({"who": "grey_coat", "task": "dance"})
        )
        .is_err()
    );
}

#[test]
fn a_fighter_struck_while_on_an_errand_breaks_off_and_thinks_for_itself() {
    let mut app = app();
    let hand = hand(&mut app, DVec3::new(0.0, 0.0, 12.0));
    let call = |app: &mut App, name: &str, args: serde_json::Value| {
        engine_core::registry::call_api(&mut app.world, name, args).unwrap()
    };
    let w = call(
        &mut app,
        "npc.spawn",
        serde_json::json!({"position": [0, 0, 0], "faction": "enemy", "weapon": "sword", "name": "warden"}),
    );
    let warden = Entity::try_from_bits(w["id"].as_u64().unwrap()).unwrap();
    call(
        &mut app,
        "npc.errand",
        serde_json::json!({"who": "warden", "task": "follow", "gap": 5, "name": "wardens.tail"}),
    );
    steps(&mut app, 2.0);
    assert!(
        !app.world.get::<Npc>(warden).unwrap().active,
        "its mind waits"
    );
    app.world.write_message(engine_world::DamageEvent {
        target: warden,
        amount: 10.0,
        kind: engine_world::DamageKind::Slash,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: Some(hand),
    });
    steps(&mut app, 0.5);
    assert!(
        app.world.get::<Npc>(warden).unwrap().active,
        "it fights back"
    );
    let broke = told(&app, "broke_off");
    assert_eq!(broke.len(), 1);
    assert_eq!(broke[0].item, "wardens.tail");
    assert_eq!(broke[0].actor, Some(hand));
}
