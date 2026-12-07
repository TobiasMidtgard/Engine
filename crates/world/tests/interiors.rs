//! Rooms and portals gather into `Indoors`: which room a point is in, nested rooms, the roof,
//! the room the player stands in, and the doors of a room.

use engine_core::math::{DVec3, Quat, Vec2, Vec3};
use engine_core::prelude::*;
use engine_core::registry::{TypeRegistry, call_api};
use engine_world::*;

fn inn() -> App {
    let mut app = App::new();
    app.add_plugins(WorldPlugin);
    // A taproom 10 x 4 x 8 m, turned a quarter round, far from the origin.
    app.world.spawn((
        Transform::from_translation(DVec3::new(5000.0, 10.0, -300.0))
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        Room::new("valley.inn.taproom", Vec3::new(5.0, 2.0, 4.0)),
    ));
    // A pantry inside it.
    app.world.spawn((
        Transform::from_translation(DVec3::new(5002.0, 10.0, -303.0)),
        Room {
            reverb_s: 0.3,
            ..Room::new("valley.inn.pantry", Vec3::new(1.0, 2.0, 1.0))
        },
    ));
    // A roofless yard.
    app.world.spawn((
        Transform::from_translation(DVec3::new(5000.0, 10.0, -320.0)),
        Room {
            indoor: false,
            ..Room::new("valley.inn.yard", Vec3::new(6.0, 3.0, 6.0))
        },
    ));
    // The front door, from the yard into the taproom.
    app.world.spawn((
        Transform::from_translation(DVec3::new(5000.0, 9.0, -305.0)),
        Portal {
            open: 0.5,
            front: "valley.inn.taproom".into(),
            back: "valley.inn.yard".into(),
            ..Default::default()
        },
    ));
    // A shuttered window onto the street.
    app.world.spawn((
        Transform::from_translation(DVec3::new(5004.0, 11.0, -300.0)),
        Portal {
            kind: PortalKind::Window,
            half_size: Vec2::new(0.5, 0.5),
            glass: 0.0,
            front: "".into(),
            back: "valley.inn.taproom".into(),
            ..Default::default()
        },
    ));
    app
}

#[test]
fn points_find_their_room_and_nested_rooms_win() {
    let mut app = inn();
    app.update();
    let indoors = app.world.resource::<Indoors>();
    assert_eq!(indoors.rooms.len(), 3);
    // Turned a quarter: the taproom is 8 m along X and 10 m along Z.
    let name = |p: DVec3| indoors.room_at(p).map(|r| r.name.as_str());
    assert_eq!(
        name(DVec3::new(5003.5, 10.0, -296.0)),
        Some("valley.inn.taproom")
    );
    assert_eq!(name(DVec3::new(5004.5, 10.0, -300.0)), None);
    assert_eq!(
        name(DVec3::new(5002.2, 10.5, -303.4)),
        Some("valley.inn.pantry")
    );
    assert_eq!(
        name(DVec3::new(5000.0, 10.0, -320.0)),
        Some("valley.inn.yard")
    );
    assert!(indoors.sheltered(DVec3::new(5000.0, 10.0, -300.0)));
    assert!(!indoors.sheltered(DVec3::new(5000.0, 10.0, -320.0)));
    assert!(!indoors.sheltered(DVec3::new(0.0, 0.0, 0.0)));
}

#[test]
fn portals_know_their_rooms_and_let_light_through_as_they_open() {
    let mut app = inn();
    app.update();
    let indoors = app.world.resource::<Indoors>();
    let doors: Vec<_> = indoors.portals_of("valley.inn.taproom").collect();
    assert_eq!(doors.len(), 2);
    let outside: Vec<_> = indoors.portals_of("").collect();
    assert_eq!(outside.len(), 1);
    assert_eq!(outside[0].portal.kind, PortalKind::Window);
    assert_eq!(outside[0].portal.light(), 0.0);
    let door = indoors.portals_of("valley.inn.yard").next().unwrap();
    assert!((door.portal.light() - 0.5).abs() < 1e-6);
    assert!((door.normal - Vec3::Z).length() < 1e-5);
    assert!((door.axis_y.y - 1.05).abs() < 1e-5);
}

#[test]
fn the_player_room_follows_the_focus_and_the_api_reports_it() {
    let mut app = inn();
    let player = app.world.spawn((
        Transform::from_translation(DVec3::new(5000.0, 10.0, -318.0)),
        SimulationFocus::default(),
    ));
    let player = player.id();
    app.update();
    assert_eq!(
        app.world.resource::<Indoors>().focus_room,
        "valley.inn.yard"
    );
    app.world.get_mut::<Transform>(player).unwrap().translation = DVec3::new(5000.0, 10.0, -299.0);
    app.update();
    assert_eq!(
        app.world.resource::<Indoors>().focus_room,
        "valley.inn.taproom"
    );
    let r = call_api(
        &mut app.world,
        "indoors.at",
        serde_json::json!({"point": [5002.2, 10.5, -303.4]}),
    )
    .unwrap();
    assert_eq!(r["room"]["name"], "valley.inn.pantry");
    assert_eq!(r["player_room"], "valley.inn.taproom");
}

#[test]
fn a_building_loads_from_a_scene_by_name() {
    let mut app = App::new();
    app.add_plugins(WorldPlugin);
    let e = app.world.spawn_empty().id();
    let entry = app
        .world
        .resource::<TypeRegistry>()
        .component("Building")
        .expect("registered")
        .clone();
    let json = serde_json::json!({
        "place": "westend.brisk", "name": "Brisk bakery", "use": "Workshop",
        "household": "household.brisk"
    });
    (entry.insert)(&mut app.world, e, json.clone()).unwrap();
    let b = app.world.get::<Building>(e).unwrap();
    assert_eq!(b.use_, BuildingUse::Workshop);
    assert_eq!(b.household, "household.brisk");
    assert_eq!((entry.get)(&app.world, e).unwrap(), json);
    (entry.patch)(
        &mut app.world,
        e,
        serde_json::json!({"use": {"Other": "lighthouse"}}),
    )
    .unwrap();
    assert_eq!(
        app.world.get::<Building>(e).unwrap().use_,
        BuildingUse::Other("lighthouse".into())
    );
}
