//! Sickness and the blood in a running world: rot lung from a rat's bites, waiting, showing
//! and cured by a tonic; a healer finding a fever before it shows, and not touching the blood;
//! a vampire burning in the sun, thirsting at each dawn and feeding at night; the full moon
//! forcing the change; corruption's stages, held by the blood.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::afflictions::{self, Afflicted, AfflictionMoment};
use engine_rpg::survival::Surroundings;
use engine_rpg::*;
use engine_world::{
    DamageEvent, DamageKind, GameClock, Interactor, MindEffect, StoryEvent, WorldPlugin,
};
use serde_json::json;

#[derive(Resource, Default)]
struct Heard {
    story: Vec<StoryEvent>,
    moments: Vec<AfflictionMoment>,
    minds: Vec<MindEffect>,
}

fn hear(
    mut story: MessageReader<StoryEvent>,
    mut moments: MessageReader<AfflictionMoment>,
    mut minds: MessageReader<MindEffect>,
    mut heard: ResMut<Heard>,
) {
    heard.story.extend(story.read().cloned());
    heard.moments.extend(moments.read().cloned());
    heard.minds.extend(minds.read().copied());
}

fn app(day: u64, hour: f64) -> App {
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
    app.world.insert_resource(GameClock::at(day, hour));
    app.world.init_resource::<Heard>();
    app.add_systems(Last, hear);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    app.update();
    app
}

fn hero(app: &mut App) -> Entity {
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
    e
}

fn told(app: &App, kind: &str) -> Vec<StoryEvent> {
    app.world
        .resource::<Heard>()
        .story
        .iter()
        .filter(|s| s.kind == kind)
        .cloned()
        .collect()
}

fn set_hour(app: &mut App, day: u64, hour: f64) {
    app.world.resource_mut::<GameClock>().seconds = (day as f64 * 24.0 + hour) * 3600.0;
}

fn held(app: &App, e: Entity) -> Vec<(String, bool)> {
    app.world
        .get::<Afflicted>(e)
        .map(|a| a.held.iter().map(|h| (h.id.clone(), h.shown)).collect())
        .unwrap_or_default()
}

#[test]
fn a_rats_bites_give_rot_lung_which_waits_shows_and_a_tonic_cures() {
    let mut app = app(2, 10.0);
    let e = hero(&mut app);
    let stamina = app.world.get::<Vitals>(e).unwrap().max_stamina;
    let rat = app
        .world
        .spawn((
            Name::new("The cellar rat"),
            foes::FoeLevel {
                kind: "cellar_rat".into(),
                ..Default::default()
            },
            Vitals::default(),
            Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)),
        ))
        .id();
    app.update();
    // A cellar full of bites: one of them passes it on.
    for _ in 0..200 {
        app.world.write_message(DamageEvent {
            target: e,
            amount: 0.01,
            kind: DamageKind::Pierce,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(rat),
        });
    }
    app.update_n(2);
    assert_eq!(held(&app, e), vec![("rot_lung".to_string(), false)]);
    assert_eq!(told(&app, "caught").len(), 1);
    assert!(told(&app, "fell_ill").is_empty(), "it waits first");
    // Eight hours on, it shows: the cough and the short breath.
    set_hour(&mut app, 2, 18.5);
    app.update_n(3);
    assert_eq!(held(&app, e), vec![("rot_lung".to_string(), true)]);
    assert_eq!(told(&app, "fell_ill").len(), 1);
    assert!(
        app.world
            .resource::<Heard>()
            .moments
            .iter()
            .any(|m| m.what == "shows" && m.id == "rot_lung")
    );
    let sick = app.world.get::<Vitals>(e).unwrap().max_stamina;
    assert!((sick - stamina * 0.75).abs() < 1.0, "{sick} of {stamina}");
    let view = call_api(&mut app.world, "rpg.afflictions", json!({})).unwrap();
    assert_eq!(view["held"][0]["name"], "Rot lung", "{view}");
    assert!(
        view["held"][0]["symptoms"]
            .as_str()
            .unwrap()
            .contains("cough")
    );
    // A clean-blood tonic.
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "clean_blood_tonic", "count": 1}),
    )
    .unwrap();
    let r = call_api(
        &mut app.world,
        "rpg.use_item",
        json!({"item": "clean_blood_tonic"}),
    )
    .unwrap();
    assert_eq!(r["cured"], json!(["rot_lung"]), "{r}");
    app.update_n(2);
    assert!(held(&app, e).is_empty());
    assert_eq!(told(&app, "cured")[0].place, "clean_blood_tonic");
    let well = app.world.get::<Vitals>(e).unwrap().max_stamina;
    assert!((well - stamina).abs() < 1.0, "{well} of {stamina}");
}

#[test]
fn a_healer_finds_a_fever_and_cures_it_for_chits_but_not_the_blood() {
    let mut app = app(1, 9.0);
    let e = hero(&mut app);
    let una = app
        .world
        .spawn((
            Name::new("Una Vell"),
            Belongings::default(),
            Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)),
        ))
        .id();
    call_api(
        &mut app.world,
        "rpg.afflict",
        json!({"id": "sanguine_fever"}),
    )
    .unwrap();
    app.update();
    let asked = call_api(
        &mut app.world,
        "rpg.cure",
        json!({"healer": "Una Vell", "ask": true}),
    )
    .unwrap();
    assert_eq!(asked["price"], 60, "{asked}");
    assert_eq!(asked["can"][0]["id"], "sanguine_fever");
    app.world.get_mut::<Belongings>(e).unwrap().chits = 100;
    let r = call_api(&mut app.world, "rpg.cure", json!({"healer": "Una Vell"})).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(app.world.get::<Belongings>(e).unwrap().chits, 40);
    assert_eq!(app.world.get::<Belongings>(una).unwrap().chits, 60);
    assert!(held(&app, e).is_empty());
    // Caught again and left three days: the blood.
    call_api(
        &mut app.world,
        "rpg.afflict",
        json!({"id": "sanguine_fever"}),
    )
    .unwrap();
    app.update();
    set_hour(&mut app, 4, 10.0);
    app.update_n(3);
    assert_eq!(held(&app, e), vec![("vampirism".to_string(), true)]);
    assert_eq!(told(&app, "afflicted")[0].item, "vampirism");
    let no = call_api(&mut app.world, "rpg.cure", json!({"healer": "Una Vell"})).unwrap();
    assert_eq!(no["ok"], false, "{no}");
    assert_eq!(no["cannot"][0]["id"], "vampirism");
}

#[test]
fn a_vampire_burns_in_the_sun_thirsts_at_each_dawn_and_feeds_at_night() {
    let mut app = app(3, 12.0);
    let e = hero(&mut app);
    call_api(
        &mut app.world,
        "rpg.afflict",
        json!({"id": "vampirism", "at_once": true}),
    )
    .unwrap();
    app.world.entity_mut(e).insert(Surroundings {
        sun: 1.0,
        ..Default::default()
    });
    app.update_n(2);
    let before = app.world.get::<Vitals>(e).unwrap().health;
    app.update_n(90);
    let burnt = before - app.world.get::<Vitals>(e).unwrap().health;
    assert!(burnt > 1.0, "the noon sun burns: {burnt}");
    assert!(
        app.world
            .resource::<Heard>()
            .moments
            .iter()
            .any(|m| m.what == "sunburn")
    );
    // Under a roof, nothing.
    app.world.entity_mut(e).insert(Surroundings {
        sun: 1.0,
        sheltered: true,
        ..Default::default()
    });
    app.update_n(3);
    let roofed = app.world.get::<Vitals>(e).unwrap().health;
    app.update_n(90);
    let more = roofed - app.world.get::<Vitals>(e).unwrap().health;
    assert!(more < 0.2, "sheltered: {more}");
    // Dawns without blood: thirstier.
    set_hour(&mut app, 4, 7.0);
    app.update_n(2);
    set_hour(&mut app, 5, 7.0);
    app.update_n(2);
    let stage = |app: &App| {
        app.world
            .get::<Afflicted>(e)
            .and_then(|a| a.showing("vampirism").map(|h| h.stage))
            .unwrap()
    };
    assert_eq!(stage(&app), 1);
    assert_eq!(told(&app, "thirst").len(), 1);
    // Night: stronger, and a sleeper to feed on, with someone watching.
    set_hour(&mut app, 5, 23.0);
    app.update_n(2);
    let a = app.world.get::<Afflicted>(e).unwrap();
    assert!(a.scale("hit_scale") > 1.15, "{:?}", a.powers);
    let sleeper = app
        .world
        .spawn((
            Name::new("Ostrow"),
            Vitals::default(),
            Transform::from_translation(DVec3::new(1.2, 1.0, 0.0)),
        ))
        .id();
    app.world.spawn((
        Name::new("Imke"),
        Vitals::default(),
        Transform::from_translation(DVec3::new(9.0, 1.0, 0.0)),
    ));
    let day = call_api(&mut app.world, "rpg.feed", json!({"target": "Ostrow"})).unwrap();
    assert_eq!(day["ok"], true, "{day}");
    assert_eq!(day["seen_by"], 1);
    assert_eq!(stage(&app), 0);
    assert!(
        app.world.get::<Vitals>(sleeper).unwrap().health
            < app.world.get::<Vitals>(sleeper).unwrap().max_health
    );
    app.update();
    let w = told(&app, "witnessed");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].item, "assault");
    assert_eq!(told(&app, "fed").len(), 1);
}

#[test]
fn the_full_moon_forces_the_change_and_people_fear_the_beast() {
    let mut app = app(6, 21.0);
    let e = hero(&mut app);
    call_api(
        &mut app.world,
        "rpg.afflict",
        json!({"id": "lycanthropy", "at_once": true}),
    )
    .unwrap();
    let villager = app
        .world
        .spawn((
            Name::new("Imke"),
            Vitals::default(),
            Transform::from_translation(DVec3::new(6.0, 1.0, 0.0)),
        ))
        .id();
    app.world.entity_mut(e).insert(Surroundings {
        moon: 0.5,
        ..Default::default()
    });
    app.update_n(3);
    let a = app.world.get::<Afflicted>(e).unwrap().clone();
    let now = 6.0 * 24.0 + 21.0;
    assert!(a.changed(now) && a.forced, "{a:?}");
    assert!(
        a.scale("hit_scale") >= 1.8 && a.has("no_tools"),
        "{:?}",
        a.powers
    );
    assert_eq!(told(&app, "change")[0].amount, 1.0);
    let seen = told(&app, "beast_seen");
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].amount, 1.0);
    assert!(
        app.world
            .resource::<Heard>()
            .minds
            .iter()
            .any(|m| m.target == villager)
    );
    let held_on = call_api(&mut app.world, "rpg.change", json!({"end": true})).unwrap();
    assert_eq!(held_on["ok"], false, "{held_on}");
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "healing_potion", "count": 1}),
    )
    .unwrap();
    let paws = call_api(
        &mut app.world,
        "rpg.use_item",
        json!({"item": "healing_potion"}),
    )
    .unwrap();
    assert_eq!(paws["why"], "Not with those hands.", "{paws}");
    // Dawn: yourself again; then once at will that day, and not twice.
    set_hour(&mut app, 7, 6.2);
    app.update_n(2);
    assert_eq!(told(&app, "change_end").len(), 1);
    app.world.entity_mut(e).insert(Surroundings::default());
    let r = call_api(&mut app.world, "rpg.change", json!({})).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let end = call_api(&mut app.world, "rpg.change", json!({"end": true})).unwrap();
    assert_eq!(end["ok"], true, "{end}");
    app.update_n(2);
    let again = call_api(&mut app.world, "rpg.change", json!({})).unwrap();
    assert_eq!(again["ok"], false, "{again}");
}

#[test]
fn corruption_stages_from_the_number_and_the_blood_holds_it_at_marked() {
    let mut app = app(1, 12.0);
    let e = hero(&mut app);
    call_api(&mut app.world, "rpg.corruption", json!({"set": 45})).unwrap();
    app.update_n(2);
    let a = app.world.get::<Afflicted>(e).unwrap().clone();
    assert_eq!(a.stage, 3, "Tainted");
    assert!((a.scale("healed_scale") - 0.5).abs() < 1e-6);
    assert!(
        a.look.get("pupil").copied().unwrap_or(0.0) > 0.3,
        "{:?}",
        a.look
    );
    assert_eq!(told(&app, "corruption")[0].item, "tainted");
    // Hollowed: clean healers won't touch you.
    call_api(&mut app.world, "rpg.corruption", json!({"set": 70})).unwrap();
    app.update_n(2);
    app.world
        .spawn((Name::new("Una Vell"), Belongings::default()));
    call_api(
        &mut app.world,
        "rpg.afflict",
        json!({"id": "rot_lung", "at_once": true}),
    )
    .unwrap();
    let no = call_api(&mut app.world, "rpg.cure", json!({"healer": "Una Vell"})).unwrap();
    assert_eq!(no["ok"], false, "{no}");
    assert!(no["why"].as_str().unwrap().contains("clean hands"));
    // Washed clean, but the blood holds it at Marked.
    call_api(
        &mut app.world,
        "rpg.cure",
        json!({"id": "rot_lung", "force": true}),
    )
    .unwrap();
    call_api(&mut app.world, "rpg.corruption", json!({"set": 0})).unwrap();
    call_api(
        &mut app.world,
        "rpg.afflict",
        json!({"id": "vampirism", "at_once": true}),
    )
    .unwrap();
    app.update_n(2);
    assert_eq!(app.world.get::<Afflicted>(e).unwrap().stage, 2);
    assert!(afflictions::has_power(&app.world, e, "temples_refuse"));
}
