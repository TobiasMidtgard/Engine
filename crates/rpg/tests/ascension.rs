//! Past the human limit in a running world: the Return awakened at sixty and stepping back from
//! death once a day; the Forbidden Change's blows that drink and the fire that knows it; an
//! Ascendant of Trespass whom no lock keeps out, and a Sovereignty that ends at dawn.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::ascension::{self, Beyond, BeyondMoment};
use engine_rpg::thievery::Lock;
use engine_rpg::*;
use engine_world::WorldPlugin;
use engine_world::{DamageEvent, DamageKind, GameClock, Interact, Interactor, StoryEvent};
use serde_json::json;

#[derive(Resource, Default)]
struct Heard {
    story: Vec<StoryEvent>,
    moments: Vec<BeyondMoment>,
    events: Vec<RpgEvent>,
}

fn hear(
    mut story: MessageReader<StoryEvent>,
    mut moments: MessageReader<BeyondMoment>,
    mut events: MessageReader<RpgEvent>,
    mut heard: ResMut<Heard>,
) {
    heard.story.extend(story.read().cloned());
    heard.moments.extend(moments.read().cloned());
    heard.events.extend(events.read().cloned());
}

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
    app.world.init_resource::<Heard>();
    app.add_systems(Last, hear);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app
}

fn hero(app: &mut App, level: u32) -> Entity {
    let e = app
        .world
        .spawn((
            Name::new("Wren"),
            Interactor,
            Transform::from_translation(DVec3::new(0.0, 1.0, 0.0)),
        ))
        .id();
    call_api(
        &mut app.world,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
               "keepsake": "nothing"}),
    )
    .unwrap();
    app.update();
    app.world.get_mut::<Progress>(e).unwrap().level = level;
    e
}

fn told(app: &App, kind: &str) -> usize {
    app.world
        .resource::<Heard>()
        .story
        .iter()
        .filter(|s| s.kind == kind)
        .count()
}

fn hurt(app: &mut App, target: Entity, amount: f32, kind: DamageKind, source: Option<Entity>) {
    app.world.write_message(DamageEvent {
        target,
        amount,
        kind,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source,
    });
    app.update_n(2);
}

#[test]
fn the_return_awakens_at_sixty_and_steps_back_from_death_once_a_day() {
    let mut app = app();
    app.world.insert_resource(GameClock::at(3, 14.0));
    app.update();
    let e = hero(&mut app, 59);
    let early = call_api(&mut app.world, "rpg.awaken", json!({"road": "the_return"})).unwrap();
    assert_eq!(early["ok"], false, "{early}");
    assert!(early["why"].as_str().unwrap().contains("60"), "{early}");
    app.world.get_mut::<Progress>(e).unwrap().level = 60;
    let r = call_api(&mut app.world, "rpg.awaken", json!({"road": "the_return"})).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["gift"], "Step back from death");
    app.update_n(3);
    assert_eq!(app.world.get::<Progress>(e).unwrap().being, Being::Awakened);
    let b = app.world.get::<Beyond>(e).unwrap().clone();
    assert_eq!(b.road, "the_return");
    assert!(b.has("cheat_death"), "{:?}", b.powers);
    assert_eq!(told(&app, "awakened"), 1);
    // The Choir's tithe: a tenth of the health an Awakened body of sixty would have.
    let a = *app.world.get::<Attributes>(e).unwrap();
    let full = stats::maxima(&a, 60, Being::Awakened, 0, 0.0)[0];
    let max = app.world.get::<Vitals>(e).unwrap().max_health;
    assert!((max - full * 0.9).abs() < 1.0, "{max} of {full}");
    // A blow past all health leaves a breath, and the story hears of it.
    let h = app.world.get::<Vitals>(e).unwrap().health;
    hurt(&mut app, e, h + 50.0, DamageKind::Slash, None);
    let v = app.world.get::<Vitals>(e).unwrap().clone();
    assert!(!v.down && (v.health - 1.0).abs() < 0.5, "{v:?}");
    assert_eq!(told(&app, "cheated_death"), 1);
    assert!(
        app.world
            .resource::<Heard>()
            .moments
            .iter()
            .any(|m| m.what == "cheated_death" && m.id == "the_return")
    );
    // Not twice the same day.
    hurt(&mut app, e, 500.0, DamageKind::Slash, None);
    let v = app.world.get::<Vitals>(e).unwrap();
    assert!(v.health <= 0.0, "{v:?}");
    assert_eq!(told(&app, "cheated_death"), 1);
}

#[test]
fn the_hunger_drinks_and_fire_burns_it_half_as_much_again() {
    let mut app = app();
    app.update();
    let e = hero(&mut app, 61);
    let r = call_api(
        &mut app.world,
        "rpg.awaken",
        json!({"road": "the_forbidden_change"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    app.update_n(2);
    let foe = app
        .world
        .spawn((
            Name::new("Bandit"),
            Vitals::default(),
            Transform::from_translation(DVec3::new(40.0, 0.0, 0.0)),
        ))
        .id();
    app.update();
    {
        let mut v = app.world.get_mut::<Vitals>(e).unwrap();
        v.health = v.max_health * 0.5;
        v.since_hurt_s = 0.0;
    }
    let before = app.world.get::<Vitals>(e).unwrap().health;
    let foe_before = app.world.get::<Vitals>(foe).unwrap().health;
    hurt(&mut app, foe, 20.0, DamageKind::Slash, Some(e));
    let dealt = foe_before - app.world.get::<Vitals>(foe).unwrap().health;
    assert!((dealt - 20.0).abs() < 0.5, "dealt {dealt}");
    let healed = app.world.get::<Vitals>(e).unwrap().health - before;
    assert!((healed - 4.0).abs() < 0.6, "drank {healed} of {dealt}");
    // Fire knows what you are: the Awakened's own resistance, then half as much again.
    let taken = app.world.get::<Beyond>(e).unwrap().taken(DamageKind::Fire);
    assert!(taken > 1.1 && taken < 1.25, "{taken}");
    app.world.get_mut::<Vitals>(e).unwrap().since_hurt_s = 0.0;
    let before = app.world.get::<Vitals>(e).unwrap().health;
    hurt(&mut app, e, 10.0, DamageKind::Fire, None);
    let lost = before - app.world.get::<Vitals>(e).unwrap().health;
    assert!((lost - 10.0 * taken).abs() < 0.5, "lost {lost}");
    // Cold only meets the resistance.
    let cold = app.world.get::<Beyond>(e).unwrap().taken(DamageKind::Cold);
    assert!(cold < 0.85, "{cold}");
}

#[test]
fn no_lock_keeps_trespass_out_and_its_sovereignty_ends_at_dawn() {
    let mut app = app();
    app.world.insert_resource(GameClock::at(5, 22.0));
    app.update();
    let e = hero(&mut app, 80);
    let human = call_api(&mut app.world, "rpg.ascend", json!({"domain": "trespass"})).unwrap();
    assert_eq!(human["why"], "Awaken first", "{human}");
    let r = call_api(&mut app.world, "rpg.awaken", json!({"road": "the_theft"})).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let r = call_api(
        &mut app.world,
        "rpg.ascend",
        json!({"domain": "trespass", "claim": "a city without borders"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    app.update_n(2);
    assert_eq!(
        app.world.get::<Progress>(e).unwrap().being,
        Being::Ascendant
    );
    assert!(ascension::has_power(&app.world, e, "opens_locks"));
    assert!(!ascension::has_power(&app.world, e, "no_trespass"), "late");
    assert_eq!(told(&app, "ascended"), 1);
    // A locked strongbox opens to the hand, with no key and no pick.
    let chest = app
        .world
        .spawn((
            Name::new("Strongbox"),
            Transform::from_translation(DVec3::new(1.0, 0.5, 0.0)),
            ItemContainer {
                label: "Strongbox".into(),
                stacks: vec![Stack::new("ring", 1)],
                owner: Some("Miller Ost".into()),
                lock: 90,
                rolled: true,
                ..Default::default()
            },
        ))
        .id();
    app.update();
    assert!(app.world.get::<Lock>(chest).unwrap().locked);
    app.world.write_message(Interact {
        actor: e,
        target: chest,
        from: DVec3::ZERO,
    });
    app.update_n(2);
    assert!(!app.world.get::<Lock>(chest).unwrap().locked);
    assert!(app.world.resource::<Heard>().events.iter().any(
        |ev| matches!(ev, RpgEvent::Unlocked { how, target, .. } if how == "trespass" && *target == chest)
    ));
    // The Sovereignty comes at the height of the domain, and holds until dawn.
    let early = call_api(&mut app.world, "rpg.sovereignty", json!({})).unwrap();
    assert_eq!(early["ok"], false, "{early}");
    app.world.get_mut::<Progress>(e).unwrap().level = 96;
    let s = call_api(&mut app.world, "rpg.sovereignty", json!({})).unwrap();
    assert_eq!(s["ok"], true, "{s}");
    let until = s["until_h"].as_f64().unwrap();
    assert!((until - (6.0 * 24.0 + 6.0)).abs() < 0.1, "{s}");
    app.update_n(2);
    let b = app.world.get::<Beyond>(e).unwrap().clone();
    assert!(
        b.has("no_trespass") && b.has("opens_seals"),
        "{:?}",
        b.powers
    );
    let again = call_api(&mut app.world, "rpg.sovereignty", json!({})).unwrap();
    assert_eq!(again["ok"], false);
    // Dawn.
    app.world.resource_mut::<GameClock>().seconds = (until + 0.01) * 3600.0;
    app.update_n(2);
    assert!(app.world.get::<Beyond>(e).unwrap().sovereignty.is_none());
    assert_eq!(told(&app, "sovereignty_ended"), 1);
    let view = call_api(&mut app.world, "rpg.beyond", json!({})).unwrap();
    assert_eq!(view["being"], "ascendant", "{view}");
    assert_eq!(view["domain"]["id"], "trespass");
    assert_eq!(view["roads"].as_array().unwrap().len(), 8);
}
