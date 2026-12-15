//! Tinkering in a running world: a snare kills a rabbit and only nips a wolf; a spring trap
//! bites a villager's shin and holds them until it lets go, and never springs on the player
//! who set it; a cage holds the player until they break out; a tripwire bell rings and rests;
//! a noisemaker rattles after its delay; a smoke mine bursts its smoke; a powder charge hurts
//! what is near and blows a lock open; a clockwork decoy walks off coughing and winds down;
//! a fitted lock is as good as its maker's Engineering; patterns come from sheets and from
//! taking a working one apart at a tinker's table.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::craft::{Station, Tier};
use engine_rpg::foes::FoeLevel;
use engine_rpg::thievery::Lock;
use engine_rpg::tinkering::{Decoy, Device, Held, Patterns, TinkerMoment};
use engine_rpg::world::{ItemContainer, WorldItem};
use engine_rpg::*;
use engine_world::combat::{BodyInjuries, BodyZone};
use engine_world::{
    Faction, GameClock, Interactor, NoiseEvent, StoryEvent, WorldImpulse, WorldPlugin,
};
use serde_json::{Value, json};

#[derive(Resource, Default)]
struct Heard {
    story: Vec<StoryEvent>,
    moments: Vec<TinkerMoment>,
    noise: Vec<NoiseEvent>,
    blasts: usize,
}

fn hear(
    mut story: MessageReader<StoryEvent>,
    mut moments: MessageReader<TinkerMoment>,
    mut noise: MessageReader<NoiseEvent>,
    mut blasts: MessageReader<WorldImpulse>,
    mut heard: ResMut<Heard>,
) {
    heard.story.extend(story.read().cloned());
    heard.moments.extend(moments.read().cloned());
    heard.noise.extend(noise.read().cloned());
    heard.blasts += blasts.read().count();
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
    app.world.insert_resource(GameClock::at(3, 12.0));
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
            Transform::from_translation(DVec3::new(0.0, 0.0, 0.0)),
        ))
        .id();
    api(
        app,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
               "keepsake": "nothing"}),
    );
    app.update();
    e
}

fn api(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn villager(app: &mut App, name: &str, at: DVec3) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            Vitals {
                health: 100.0,
                max_health: 100.0,
                ..Default::default()
            },
            Belongings::default(),
            Transform::from_translation(at),
        ))
        .id()
}

/// A beast on the bestiary's numbers, with the health the game would give its body.
fn beast(app: &mut App, kind: &str, at: DVec3) -> Entity {
    let e = app
        .world
        .spawn((Name::new(kind.to_string()), Transform::from_translation(at)))
        .id();
    api(
        app,
        "rpg.make_foe",
        json!({"of": e.to_bits(), "kind": kind, "zone": "valley"}),
    );
    let health = app.world.get::<FoeLevel>(e).unwrap().health;
    app.world.entity_mut(e).insert(Vitals {
        health,
        max_health: health,
        ..Default::default()
    });
    e
}

fn give(app: &mut App, item: &str, count: u32) {
    let r = api(app, "rpg.give", json!({"item": item, "count": count}));
    assert_eq!(r["ok"], true, "{item}: {r}");
}

fn train(app: &mut App, skill: &str, level: u32) {
    api(
        app,
        "rpg.train_free",
        json!({"skills": [skill], "to": level}),
    );
}

/// Sets `item` down at `at`.
fn set(app: &mut App, item: &str, at: [f64; 3], extra: Value) -> Entity {
    let mut args = json!({"item": item, "at": at});
    if let (Some(a), Some(b)) = (args.as_object_mut(), extra.as_object()) {
        a.extend(b.clone());
    }
    let r = api(app, "rpg.set_device", args);
    assert_eq!(r["ok"], true, "{item}: {r}");
    app.update();
    Entity::from_bits(r["device"].as_u64().unwrap())
}

/// World seconds pass, in eighth-second steps (a longer frame than the fixed loop's eight
/// steps drops world time).
fn secs(app: &mut App, s: f32) {
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.125 });
    for _ in 0..(s / 0.125).ceil() as usize {
        app.update();
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 60.0,
        });
    app.update();
}

/// `e` walks to `to` in a few steps (a trap springs on a body that moves onto it).
fn walk(app: &mut App, e: Entity, to: DVec3) {
    let from = app.world.get::<Transform>(e).unwrap().translation;
    for i in 1..=6 {
        let p = from.lerp(to, i as f64 / 6.0);
        app.world.get_mut::<Transform>(e).unwrap().translation = p;
        app.update();
    }
}

fn health(app: &App, e: Entity) -> f32 {
    app.world.get::<Vitals>(e).unwrap().health
}

fn told(app: &App, kind: &str) -> usize {
    app.world
        .resource::<Heard>()
        .story
        .iter()
        .filter(|s| s.kind == kind)
        .count()
}

fn moments(app: &App, what: &str) -> usize {
    app.world
        .resource::<Heard>()
        .moments
        .iter()
        .filter(|m| m.what == what)
        .count()
}

fn bag(app: &App, e: Entity) -> Belongings {
    app.world.get::<Belongings>(e).unwrap().clone()
}

/// Every device names a real item and kind, and every tinkering recipe is made at a tinker's
/// table from things that exist.
#[test]
fn the_tinkers_records_hang_together() {
    let r = RpgRecords::base();
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(r.devices.len() >= 12, "{}", r.devices.len());
    let tinkering: Vec<_> = r
        .recipes
        .values()
        .filter(|x| x.craft == "tinkering")
        .collect();
    assert!(tinkering.len() >= 15, "{}", tinkering.len());
    for x in &tinkering {
        assert_eq!(x.station, "tinker", "{}", x.id);
        assert!(r.items.contains_key(&x.output), "{}", x.output);
        for i in &x.inputs {
            assert!(r.items.contains_key(&i.item), "{}: {}", x.id, i.item);
        }
    }
    // Every pattern sheet teaches a real recipe.
    for (id, _) in r.items.iter().filter(|(_, d)| d.type_name == "Pattern") {
        let p = id.trim_start_matches("pattern_");
        assert!(
            tinkering.iter().any(|x| x.id == p || x.output == p),
            "{id} teaches nothing"
        );
    }
}

/// A snare kills a rabbit that runs into it; a wolf only gets a nip and a moment's hold.
#[test]
fn a_snare_kills_a_rabbit_and_only_nips_a_wolf() {
    let mut app = app();
    hero(&mut app);
    give(&mut app, "snare", 2);
    set(&mut app, "snare", [6.0, 0.0, 0.0], json!({}));
    set(&mut app, "snare", [-6.0, 0.0, 0.0], json!({}));
    let rabbit = beast(&mut app, "rabbit", DVec3::new(9.0, 0.0, 0.0));
    let wolf = beast(&mut app, "wolf", DVec3::new(-9.0, 0.0, 0.0));
    secs(&mut app, 2.5);
    walk(&mut app, rabbit, DVec3::new(6.1, 0.0, 0.0));
    app.update_n(2);
    let r = app.world.get::<Vitals>(rabbit).unwrap();
    assert!(r.health <= 0.0 || r.down, "the noose: {}", r.health);
    assert_eq!(moments(&app, "caught"), 1);

    walk(&mut app, wolf, DVec3::new(-6.1, 0.0, 0.0));
    app.update_n(2);
    assert!(health(&app, wolf) > 50.0, "a nip: {}", health(&app, wolf));
    assert!(app.world.get::<Held>(wolf).is_some(), "caught a moment");
    secs(&mut app, 3.0);
    assert!(app.world.get::<Held>(wolf).is_none(), "and gone");
    assert_eq!(told(&app, "freed"), 1);
}

/// A spring trap bites a villager's shin and holds them where they are for its time; the
/// player who set it walks over it freely.
#[test]
fn a_spring_trap_holds_and_cripples_but_never_its_setter() {
    let mut app = app();
    let me = hero(&mut app);
    give(&mut app, "spring_trap", 1);
    let trap = set(&mut app, "spring_trap", [0.0, 0.0, -3.0], json!({}));
    secs(&mut app, 2.5);
    // The setter steps on it: nothing.
    walk(&mut app, me, DVec3::new(0.0, 0.0, -3.0));
    walk(&mut app, me, DVec3::new(0.0, 0.0, 0.0));
    assert!(!app.world.get::<Device>(trap).unwrap().sprung);
    assert!(app.world.get::<Held>(me).is_none());

    let ostrow = villager(&mut app, "Ostrow", DVec3::new(0.0, 0.0, -7.0));
    app.update();
    walk(&mut app, ostrow, DVec3::new(0.05, 0.0, -3.1));
    app.update_n(2);
    let h = health(&app, ostrow);
    assert!((60.0..=95.0).contains(&h), "a bite of about 20: {h}");
    let inj = app.world.get::<BodyInjuries>(ostrow).unwrap();
    let shin = inj
        .get(BodyZone::ShinL)
        .wound
        .max(inj.get(BodyZone::ShinR).wound);
    assert!(shin >= 0.6, "{shin}");
    let held = app.world.get::<Held>(ostrow).cloned().expect("held");
    assert_eq!(held.by, "spring_trap");
    // Held where he is.
    app.world.get_mut::<Transform>(ostrow).unwrap().translation = DVec3::new(4.0, 0.0, -3.0);
    app.update_n(2);
    let at = app.world.get::<Transform>(ostrow).unwrap().translation;
    assert!((at.x - held.at.x).abs() < 1e-6, "{at}");
    assert_eq!(app.world.get::<Device>(trap).unwrap().holding, Some(ostrow));
    // Out after its 40 seconds.
    secs(&mut app, 41.0);
    assert!(app.world.get::<Held>(ostrow).is_none());
    assert!(told(&app, "device_sprung") >= 1);
    assert_eq!(told(&app, "freed"), 1);

    // Taken back: in the bag again.
    let r = api(
        &mut app,
        "rpg.take_device",
        json!({"device": trap.to_bits()}),
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["how"], "taken_back");
    assert_eq!(bag(&app, me).count("spring_trap"), 1);
    assert!(app.world.get_entity(trap).is_err());
}

/// Someone else's cage holds the player until they break its door (or are let out).
#[test]
fn a_cage_holds_the_player_until_they_break_out() {
    let mut app = app();
    let me = hero(&mut app);
    let poacher = villager(&mut app, "Poacher", DVec3::new(10.0, 0.0, 0.0));
    let records = app.world.resource::<RpgRecords>().clone();
    app.world
        .get_mut::<Belongings>(poacher)
        .unwrap()
        .add(&records, "cage_trap", 1, None)
        .unwrap();
    let r = api(
        &mut app,
        "rpg.set_device",
        json!({"who": poacher.to_bits(), "item": "cage_trap", "at": [0.0, 0.0, -2.0]}),
    );
    assert_eq!(r["ok"], true, "{r}");
    secs(&mut app, 2.5);
    walk(&mut app, me, DVec3::new(0.0, 0.0, -2.0));
    app.update_n(2);
    let held = app.world.get::<Held>(me).cloned().expect("caged");
    assert_eq!(held.kind, "cage");
    assert!(held.left_s < 0.0, "a cage holds until it is opened");
    let d = api(&mut app, "rpg.devices", json!({}));
    assert_eq!(d["held"]["kind"], "cage", "{d}");
    let facts = api(&mut app, "rpg.facts", json!({}));
    assert_eq!(facts["facts"]["held"], true, "{facts}");
    // Trying costs breath; enough tries get out (or a friend lets you out).
    let mut out = false;
    for _ in 0..30 {
        app.world.get_mut::<Vitals>(me).unwrap().stamina = 100.0;
        let r = api(&mut app, "rpg.free", json!({}));
        assert_eq!(r["ok"], true, "{r}");
        secs(&mut app, 0.25);
        if r["free"] == true {
            out = true;
            break;
        }
    }
    if !out {
        api(&mut app, "rpg.free", json!({"release": true}));
    }
    assert!(app.world.get::<Held>(me).is_none());
}

/// A tripwire bell rings for whoever crosses it, rests, and rings again; a smoke mine bursts
/// the smoke loaded into it.
#[test]
fn a_bell_rings_and_rests_and_a_smoke_mine_bursts() {
    let mut app = app();
    hero(&mut app);
    give(&mut app, "tripwire_bell", 1);
    give(&mut app, "smoke_mine", 1);
    give(&mut app, "smoke_jar", 1);
    set(&mut app, "tripwire_bell", [5.0, 0.0, 0.0], json!({}));
    let mine = set(&mut app, "smoke_mine", [-5.0, 0.0, 0.0], json!({}));
    assert_eq!(
        app.world.get::<Device>(mine).unwrap().load.as_deref(),
        Some("smoke_jar")
    );
    let ida = villager(&mut app, "Ida", DVec3::new(5.0, 0.0, 4.0));
    secs(&mut app, 2.5);
    let heard = |app: &App| {
        app.world
            .resource::<Heard>()
            .noise
            .iter()
            .filter(|n| n.radius >= 29.0 && n.source.is_none())
            .count()
    };
    walk(&mut app, ida, DVec3::new(5.0, 0.0, -4.0));
    assert_eq!(heard(&app), 1);
    assert_eq!(told(&app, "bell_rang"), 1);
    // Back across at once: it rests.
    walk(&mut app, ida, DVec3::new(5.0, 0.0, 4.0));
    assert_eq!(heard(&app), 1);
    secs(&mut app, 9.0);
    walk(&mut app, ida, DVec3::new(5.0, 0.0, -4.0));
    assert_eq!(heard(&app), 2);

    walk(&mut app, ida, DVec3::new(-5.0, 0.0, -4.0));
    walk(&mut app, ida, DVec3::new(-5.0, 0.0, 0.0));
    app.update_n(2);
    let clouds = app
        .world
        .query::<&engine_rpg::potions::Cloud>()
        .iter(&app.world)
        .count();
    assert_eq!(clouds, 1);
    assert!(app.world.get::<Device>(mine).unwrap().sprung);
}

/// A noisemaker set for ten seconds is quiet for ten, then rattles for eight and is spent.
#[test]
fn a_noisemaker_rattles_after_its_delay() {
    let mut app = app();
    hero(&mut app);
    give(&mut app, "noisemaker", 1);
    let n = set(
        &mut app,
        "noisemaker",
        [0.0, 0.0, -10.0],
        json!({"delay_s": 10.0}),
    );
    let rattles = |app: &App| {
        app.world
            .resource::<Heard>()
            .noise
            .iter()
            .filter(|n| (n.radius - 25.0).abs() < 0.1)
            .count()
    };
    secs(&mut app, 9.0);
    assert_eq!(rattles(&app), 0);
    secs(&mut app, 10.0);
    let r = rattles(&app);
    assert!((7..=9).contains(&r), "{r}");
    assert!(app.world.get::<Device>(n).unwrap().sprung, "spent");
    secs(&mut app, 3.0);
    assert_eq!(rattles(&app), r);
}

/// A powder charge: hurt to those near (less at its edge), none to those far, a lock blown
/// open, a blast for the world.
#[test]
fn a_powder_charge_hurts_the_near_and_blows_a_lock() {
    let mut app = app();
    hero(&mut app);
    give(&mut app, "powder_charge", 1);
    let chest = app
        .world
        .spawn((
            Name::new("a strongbox"),
            Lock::new(90),
            Transform::from_translation(DVec3::new(1.0, 0.5, -10.0)),
        ))
        .id();
    let near = villager(&mut app, "Near", DVec3::new(0.0, 0.0, -11.0));
    let edge = villager(&mut app, "Edge", DVec3::new(0.0, 0.0, -12.8));
    let far = villager(&mut app, "Far", DVec3::new(0.0, 0.0, -20.0));
    let c = set(
        &mut app,
        "powder_charge",
        [0.0, 0.0, -10.0],
        json!({"delay_s": 5.0}),
    );
    secs(&mut app, 4.0);
    assert!(app.world.get_entity(c).is_ok());
    assert!(app.world.get::<Lock>(chest).unwrap().locked);
    secs(&mut app, 1.5);
    app.update_n(2);
    assert!(app.world.get_entity(c).is_err(), "gone up");
    assert!(!app.world.get::<Lock>(chest).unwrap().locked, "blown open");
    let (hn, he, hf) = (health(&app, near), health(&app, edge), health(&app, far));
    assert!(hn < 70.0, "{hn}");
    assert!(he > hn && he < 100.0, "{he} {hn}");
    assert_eq!(hf, 100.0);
    assert_eq!(app.world.resource::<Heard>().blasts, 1);
    assert_eq!(told(&app, "blast"), 1);
    assert_eq!(told(&app, "lock_blown"), 1);
}

/// A clockwork decoy walks off the way it was set facing, coughing like a careless player,
/// and winds down where it can be picked up again.
#[test]
fn a_clockwork_decoy_walks_off_coughing_and_winds_down() {
    let mut app = app();
    hero(&mut app);
    give(&mut app, "clockwork_decoy", 1);
    set(&mut app, "clockwork_decoy", [0.0, 0.0, -2.0], json!({}));
    secs(&mut app, 2.5);
    let (decoy, start) = {
        let mut q = app
            .world
            .query_filtered::<(Entity, &Transform), With<Decoy>>();
        let (e, t) = q.iter(&app.world).next().expect("let go");
        (e, t.translation)
    };
    assert_eq!(app.world.get::<Faction>(decoy), Some(&Faction::PLAYER));
    secs(&mut app, 10.0);
    let now = app.world.get::<Transform>(decoy).unwrap().translation;
    let walked = now.distance(start);
    assert!((6.0..=9.0).contains(&walked), "{walked}");
    let coughs = app
        .world
        .resource::<Heard>()
        .noise
        .iter()
        .filter(|n| n.source == Some(decoy))
        .count();
    assert!(coughs >= 2, "{coughs}");
    secs(&mut app, 55.0);
    assert!(app.world.get_entity(decoy).is_err(), "wound down");
    let dropped = app
        .world
        .query::<&WorldItem>()
        .iter(&app.world)
        .filter(|w| w.item == "clockwork_decoy")
        .count();
    assert_eq!(dropped, 1);
    assert_eq!(told(&app, "decoy_down"), 1);
}

/// A lock you fit is as good as your Engineering and never better than its kind; your keys
/// open it; a door lock won't go on a chest, and nobody else's chest takes your lock.
#[test]
fn a_fitted_lock_is_as_good_as_its_maker() {
    let mut app = app();
    let me = hero(&mut app);
    train(&mut app, "engineering", 30);
    give(&mut app, "padlock", 1);
    give(&mut app, "strongbox_lock", 1);
    give(&mut app, "door_lock", 1);
    let chest = |app: &mut App, name: &str, owner: Option<&str>| {
        app.world
            .spawn((
                Name::new(name.to_string()),
                ItemContainer {
                    label: "Chest".into(),
                    owner: owner.map(str::to_string),
                    ..Default::default()
                },
                Transform::from_translation(DVec3::new(0.0, 0.0, -1.0)),
            ))
            .id()
    };
    let mine = chest(&mut app, "My chest", None);
    let theirs = chest(&mut app, "Ostrow's chest", Some("ostrow"));
    let r = api(
        &mut app,
        "rpg.fit_lock",
        json!({"item": "door_lock", "target": mine.to_bits()}),
    );
    assert_eq!(r["ok"], false, "{r}");
    let r = api(
        &mut app,
        "rpg.fit_lock",
        json!({"item": "padlock", "target": theirs.to_bits()}),
    );
    assert_eq!(r["ok"], false, "{r}");
    let r = api(
        &mut app,
        "rpg.fit_lock",
        json!({"item": "padlock", "target": mine.to_bits()}),
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["level"], 25, "a padlock's best: {r}");
    let r = api(
        &mut app,
        "rpg.fit_lock",
        json!({"item": "strongbox_lock", "target": mine.to_bits()}),
    );
    assert_eq!(r["level"], 30, "the maker's skill: {r}");
    let lock = app.world.get::<Lock>(mine).cloned().unwrap();
    assert!(lock.locked);
    assert_eq!(lock.key.as_deref(), Some("own_keys"));
    assert_eq!(app.world.get::<ItemContainer>(mine).unwrap().lock, 30);
    assert_eq!(bag(&app, me).count("own_keys"), 1, "one ring of keys");
    app.update();
    assert_eq!(told(&app, "lock_fitted"), 2);
}

/// An Apprentice pattern must be learned: from a working one taken apart at a tinker's table
/// (half its parts back) or from a sheet; a sheet beyond your rank stays a sheet.
#[test]
fn patterns_come_from_sheets_and_from_taking_one_apart() {
    let mut app = app();
    let me = hero(&mut app);
    train(&mut app, "engineering", 25);
    let table = app
        .world
        .spawn((
            Name::new("Tinker's table"),
            Station::new("Tinker's table", Tier::Public, &["tinker"]),
        ))
        .id();
    give(&mut app, "springs_and_gears", 4);
    give(&mut app, "iron_ingot", 4);
    let craft = |app: &mut App, recipe: &str| {
        let r = api(
            app,
            "rpg.craft",
            json!({"recipe": recipe, "station": table.to_bits(), "timing": "centre"}),
        );
        app.update();
        r
    };
    // A snare is a Novice's: no pattern needed.
    give(&mut app, "wire", 1);
    let r = craft(&mut app, "snare");
    assert_eq!(r["ok"], true, "{r}");
    let r = craft(&mut app, "spring_trap");
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["why"].as_str().unwrap().contains("pattern"), "{r}");

    give(&mut app, "spring_trap", 1);
    let before = bag(&app, me).count("springs_and_gears");
    let r = api(
        &mut app,
        "rpg.take_apart",
        json!({"item": "spring_trap", "station": table.to_bits()}),
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["learned"], true, "{r}");
    assert_eq!(bag(&app, me).count("spring_trap"), 0);
    assert_eq!(bag(&app, me).count("springs_and_gears"), before + 1);
    assert!(
        app.world
            .get::<Patterns>(me)
            .unwrap()
            .known
            .contains("spring_trap")
    );
    let r = craft(&mut app, "spring_trap");
    assert_eq!(r["ok"], true, "{r}");

    give(&mut app, "pattern_door_lock", 1);
    let r = api(
        &mut app,
        "rpg.use_item",
        json!({"item": "pattern_door_lock"}),
    );
    assert_eq!(r["learned"], "door_lock", "{r}");
    assert_eq!(bag(&app, me).count("pattern_door_lock"), 0);
    give(&mut app, "pattern_cage_trap", 1);
    let r = api(
        &mut app,
        "rpg.use_item",
        json!({"item": "pattern_cage_trap"}),
    );
    assert_eq!(r["ok"], false, "an Adept's drawing: {r}");
    assert_eq!(bag(&app, me).count("pattern_cage_trap"), 1);
    let d = api(&mut app, "rpg.devices", json!({}));
    let known: Vec<&str> = d["patterns"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["known"] == true)
        .map(|p| p["recipe"].as_str().unwrap())
        .collect();
    assert!(
        known.contains(&"door_lock") && known.contains(&"snare"),
        "{known:?}"
    );
    assert!(!known.contains(&"cage_trap"));
    app.update();
    assert_eq!(told(&app, "pattern_learned"), 2);
}
