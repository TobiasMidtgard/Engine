//! Titles in a running world: Light Fingers earned by the hundredth pocket picked unfelt (and
//! a mark noticing less once it is worn), slots that hold two titles at first, and Army of One
//! earned by putting down a large force alone, then cutting the blows while foes crowd in.

use bevy_ecs::message::Messages;
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::foes::FoeLevel;
use engine_rpg::thievery::{self, Moment};
use engine_rpg::titles::{self, Deeds, TitleEarned, TitleGuard, Titles};
use engine_rpg::*;
use engine_world::{DamageEvent, DamageKind, Interactor, StoryEvent, WorldPlugin};
use serde_json::json;

fn app() -> App {
    let mut app = App::new();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.add_plugins((
        WorldPlugin,
        RpgPlugin {
            records: Some(RpgRecords::base()),
        },
    ));
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn player(app: &mut App) -> Entity {
    app.world
        .spawn((
            Name::new("Wren"),
            Interactor,
            Progress::default(),
            Vitals::default(),
            Belongings::default(),
            Transform::from_translation(DVec3::ZERO),
        ))
        .id()
}

#[test]
fn the_hundredth_pocket_makes_light_fingers_and_marks_notice_less() {
    let mut app = app();
    app.update();
    let p = player(&mut app);
    let mark = app
        .world
        .spawn((
            Name::new("Garr Holm"),
            Belongings {
                chits: 40,
                ..Default::default()
            },
        ))
        .id();
    let r = call_api(
        &mut app.world,
        "rpg.title_deed",
        json!({"deed": "pockets", "n": 99}),
    )
    .unwrap();
    assert_eq!(r["done"], 99.0, "{r}");
    assert_eq!(r["earned"], json!([]));
    let watchful = Moment {
        aware: 0.6,
        ..Default::default()
    };
    let lifted = thievery::pickpocket(
        &mut app.world,
        p,
        mark,
        "chit",
        Moment::default(),
        Some(0.0),
    )
    .unwrap();
    assert_eq!(lifted["lifted"], true, "{lifted}");
    let t = app.world.get::<Titles>(p).unwrap().clone();
    assert!(t.has("light_fingers"), "{t:?}");
    assert!(t.wears("light_fingers"), "worn at once: a slot was free");
    assert!((t.scale("mark_aware_scale") - 0.7).abs() < 1e-6);
    let earned: Vec<TitleEarned> = app
        .world
        .resource::<Messages<TitleEarned>>()
        .iter_current_update_messages()
        .cloned()
        .collect();
    assert!(
        earned.iter().any(|e| e.id == "light_fingers" && e.worn),
        "{earned:?}"
    );
    let story: Vec<String> = app
        .world
        .resource::<Messages<StoryEvent>>()
        .iter_current_update_messages()
        .filter(|e| e.kind == "title")
        .map(|e| e.item.clone())
        .collect();
    assert_eq!(story, vec!["light_fingers".to_string()]);
    // The mark has chits again; a watchful one notices a hand less with Light Fingers worn
    // (the same lift with it off, at the skill the player has now).
    app.world.get_mut::<Belongings>(mark).unwrap().chits = 40;
    let with = thievery::pockets(&app.world, p, mark, watchful)[0].chance;
    let t0 = app.world.entity_mut(p).take::<Titles>().unwrap();
    let without = thievery::pockets(&app.world, p, mark, watchful)[0].chance;
    app.world.entity_mut(p).insert(t0);
    assert!(with > without + 0.03, "{without} -> {with}");
    // The journal's view.
    let all = call_api(&mut app.world, "rpg.titles", json!({})).unwrap();
    assert_eq!(all["slots"], 2);
    let lf = all["titles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "light_fingers")
        .unwrap();
    assert_eq!(lf["earned"], true);
    assert_eq!(lf["done"], 100.0);
}

#[test]
fn two_slots_at_first_and_a_third_title_waits_its_turn() {
    let mut app = app();
    app.update();
    let p = player(&mut app);
    for id in ["light_fingers", "ten_faces", "army_of_one"] {
        let r = call_api(&mut app.world, "rpg.grant_title", json!({"id": id})).unwrap();
        assert_eq!(r["new"], true);
    }
    let again = call_api(
        &mut app.world,
        "rpg.grant_title",
        json!({"id": "ten_faces"}),
    )
    .unwrap();
    assert_eq!(again["new"], false);
    let t = app.world.get::<Titles>(p).unwrap().clone();
    assert_eq!(t.earned.len(), 3);
    assert_eq!(
        t.worn,
        vec!["light_fingers".to_string(), "ten_faces".to_string()]
    );
    let full = call_api(
        &mut app.world,
        "rpg.wear_title",
        json!({"id": "army_of_one"}),
    )
    .unwrap();
    assert_eq!(full["ok"], false);
    assert!(
        full["why"].as_str().unwrap().contains("take one off"),
        "{full}"
    );
    call_api(
        &mut app.world,
        "rpg.wear_title",
        json!({"id": "light_fingers", "on": false}),
    )
    .unwrap();
    let r = call_api(
        &mut app.world,
        "rpg.wear_title",
        json!({"id": "army_of_one"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let t = app.world.get::<Titles>(p).unwrap();
    assert!(t.wears("army_of_one") && !t.wears("light_fingers"));
    assert_eq!(t.scale("mark_aware_scale"), 1.0);
    let not_mine = titles::wear(&mut app.world, p, "godslayer", true).unwrap_err();
    assert!(not_mine.contains("isn't yours"), "{not_mine}");
    // Twenty levels on, a third slot.
    app.world.get_mut::<Progress>(p).unwrap().level = 20;
    assert!(titles::wear(&mut app.world, p, "light_fingers", true).is_ok());
}

#[test]
fn a_large_force_put_down_alone_makes_army_of_one_and_crowding_foes_hit_softer() {
    let mut app = app();
    app.update();
    let p = player(&mut app);
    for k in 0..titles::ARMY {
        app.world.resource_mut::<RpgEvents>().push(RpgEvent::Slain {
            who: p,
            foe: "bandit".into(),
            name: format!("Bandit {k}"),
            level: 3,
            xp: 10.0,
            first: k == 0,
            boss: false,
        });
        app.update();
    }
    app.update();
    let t = app.world.get::<Titles>(p).cloned().unwrap_or_default();
    assert!(
        t.has("army_of_one"),
        "{t:?} {:?}",
        app.world.get::<Deeds>(p)
    );
    // Four foes within six metres: two past the second, a fifth off each blow.
    for k in 0..4 {
        let a = k as f64 * 1.5;
        app.world.spawn((
            FoeLevel {
                kind: "bandit".into(),
                ..Default::default()
            },
            Vitals::default(),
            Transform::from_translation(DVec3::new(a.cos() * 3.0, 0.0, a.sin() * 3.0)),
        ));
    }
    app.update();
    let g = app.world.get::<TitleGuard>(p).copied();
    assert_eq!(g.map(|g| (g.taken * 100.0).round()), Some(80.0), "{g:?}");
    let before = app.world.get::<Vitals>(p).unwrap().health;
    app.world.write_message(DamageEvent {
        target: p,
        amount: 10.0,
        kind: DamageKind::Slash,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: None,
    });
    app.update_n(3);
    let lost = before - app.world.get::<Vitals>(p).unwrap().health;
    assert!((lost - 8.0).abs() < 0.3, "took {lost} of 10");
    // Taken off, the guard goes.
    titles::wear(&mut app.world, p, "army_of_one", false).unwrap();
    app.update_n(2);
    assert!(app.world.get::<TitleGuard>(p).is_none());
}
