//! Enchanting in a running world: unmaking teaches, the vessel and the hand decide what binds;
//! an ember edge burns on and runs dry until recharged; frostbite freezes on the fifth blow and
//! an arc jumps; worn work wards and draws on mana; a hungry blade drinks then starves, a cursed
//! ring stays on until a healer lifts it; a scroll fires once and the accent names its maker.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::{LocalTimeScale, TimeSource};
use engine_rpg::enchanting::{EnchantMoment, Enchanter, Struck};
use engine_rpg::skills::SkillState;
use engine_rpg::*;
use engine_world::{DamageEvent, DamageKind, GameClock, Interactor, StoryEvent, WorldPlugin};
use serde_json::{Value, json};

#[derive(Resource, Default)]
struct Heard {
    story: Vec<StoryEvent>,
    moments: Vec<EnchantMoment>,
    damage: Vec<DamageEvent>,
}

fn hear(
    mut story: MessageReader<StoryEvent>,
    mut moments: MessageReader<EnchantMoment>,
    mut damage: MessageReader<DamageEvent>,
    mut heard: ResMut<Heard>,
) {
    heard.story.extend(story.read().cloned());
    heard.moments.extend(moments.read().cloned());
    heard.damage.extend(damage.read().cloned());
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

fn skill(app: &mut App, e: Entity, level: u32, perks: &[&str]) {
    let mut s = app.world.get_mut::<Skills>(e).unwrap();
    s.skills.insert(
        "enchanting".into(),
        SkillState {
            level,
            perks: perks.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        },
    );
}

fn bench(app: &mut App) -> Entity {
    app.world
        .spawn((
            Name::new("Enchanter's bench"),
            Station::new("Enchanter's bench", craft::Tier::Public, &["enchanting"]),
            Transform::from_translation(DVec3::new(1.0, 1.0, 0.0)),
        ))
        .id()
}

fn foe(app: &mut App, name: &str, x: f64) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            Vitals {
                health: 400.0,
                max_health: 400.0,
                ..Default::default()
            },
            Transform::from_translation(DVec3::new(x, 1.0, -2.0)),
        ))
        .id()
}

fn call(app: &mut App, name: &str, args: Value) -> Value {
    call_api(&mut app.world, name, args).unwrap()
}

fn give(app: &mut App, e: Entity, item: &str) {
    let records = app.world.resource::<RpgRecords>().clone();
    app.world
        .get_mut::<Belongings>(e)
        .unwrap()
        .add(&records, item, 1, None)
        .unwrap();
}

fn strike(app: &mut App, by: Entity, at: Entity) {
    app.world.write_message(DamageEvent {
        target: at,
        amount: 10.0,
        kind: DamageKind::Slash,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: Some(by),
    });
    app.update_n(2);
}

fn health(app: &App, e: Entity) -> f32 {
    app.world.get::<Vitals>(e).unwrap().health
}

fn charge(app: &App, e: Entity, item: &str) -> f32 {
    app.world
        .get::<Belongings>(e)
        .unwrap()
        .stacks
        .iter()
        .find(|s| s.item == item && s.enchant.is_some())
        .and_then(|s| s.enchant.as_ref())
        .map_or(-1.0, |en| en.charge)
}

fn moments(app: &App, what: &str) -> usize {
    app.world
        .resource::<Heard>()
        .moments
        .iter()
        .filter(|m| m.what == what)
        .count()
}

fn ok(v: &Value) -> bool {
    v["ok"] == true
}

#[test]
fn unmaking_teaches_and_the_vessel_and_the_hand_decide_what_binds() {
    let mut app = app();
    let e = hero(&mut app);
    // No bench, no binding.
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "club", "enchantment": "ember_edge"}),
    );
    assert!(!ok(&v));
    bench(&mut app);
    give(&mut app, e, "club");
    give(&mut app, e, "arming_sword");
    // Ember edge is not known yet.
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "club", "enchantment": "ember_edge"}),
    );
    assert!(!ok(&v), "{v}");
    assert!(v["why"].as_str().unwrap().contains("don't know"));
    // A found hatchet that carries it, unmade: it is gone and Ember edge is known.
    let found = call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "hatchet", "enchantments": ["ember_edge", "frostbite"], "maker": "Edda Moor"}),
    );
    assert!(ok(&found), "{found}");
    assert_eq!(found["name"], "Hatchet of Ember edge and Frostbite");
    let v = call(&mut app, "rpg.unmake", json!({"item": "hatchet"}));
    assert!(ok(&v), "{v}");
    assert_eq!(v["learned"], json!(["ember_edge", "frostbite"]));
    assert_eq!(app.world.get::<Belongings>(e).unwrap().count("hatchet"), 0);
    assert_eq!(app.world.get::<Enchanter>(e).unwrap().unmade, 1);
    // Frostbite is Apprentice work: an untrained hand can't bind it.
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "arming_sword", "enchantment": "frostbite"}),
    );
    assert!(
        v["why"].as_str().unwrap().contains("Apprentice work"),
        "{v}"
    );
    // At Apprentice, a wooden club (room 1) is too small for it, a steel sword (3) is not.
    skill(&mut app, e, 30, &[]);
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "club", "enchantment": "frostbite"}),
    );
    assert!(v["why"].as_str().unwrap().contains("holds 1"), "{v}");
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "club", "enchantment": "ember_edge"}),
    );
    assert!(ok(&v), "{v}");
    assert_eq!(v["name"], "Club of Ember edge");
    // Two in one is Expert work.
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "arming_sword", "enchantments": ["ember_edge", "frostbite"]}),
    );
    assert!(v["why"].as_str().unwrap().contains("Two spells"), "{v}");
    skill(&mut app, e, 80, &["two_spells"]);
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "arming_sword", "enchantments": ["ember_edge", "frostbite"]}),
    );
    assert!(ok(&v), "{v}");
    let power = v["enchant"]["power"].as_f64().unwrap();
    assert!(power > 1.1, "an Expert's hand binds strong: {power}");
    app.update();
    let told: Vec<String> = app
        .world
        .resource::<Heard>()
        .story
        .iter()
        .map(|s| s.kind.clone())
        .collect();
    assert!(told.contains(&"unmade".to_string()));
    assert!(told.contains(&"enchanted".to_string()));
    assert!(told.contains(&"enchantment_learned".to_string()));
    let skills = app.world.get::<Skills>(e).unwrap();
    assert!(skills.skills["enchanting"].xp > 0.0 || skills.level("enchanting") > 80);
}

#[test]
fn an_ember_edge_burns_on_runs_dry_and_is_filled_again() {
    let mut app = app();
    let e = hero(&mut app);
    let target = foe(&mut app, "A straw man", 1.5);
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "arming_sword", "enchantment": "ember_edge"}),
    );
    assert!(ok(&call(
        &mut app,
        "rpg.equip",
        json!({"item": "arming_sword"})
    )));
    app.update();
    let full = charge(&app, e, "arming_sword");
    assert!(full > 0.0);
    let before = health(&app, target);
    strike(&mut app, e, target);
    let after_blow = health(&app, target);
    // The blow (10) plus the fire on it (3).
    assert!(before - after_blow > 12.0, "{before} -> {after_blow}");
    assert!(
        app.world
            .get::<Struck>(target)
            .is_some_and(|s| s.burn_s > 0.0)
    );
    assert_eq!(charge(&app, e, "arming_sword"), full - 1.0);
    // It burns on for four seconds, then stops.
    app.update_n(300);
    let burnt = health(&app, target);
    assert!(after_blow - burnt >= 8.0, "{after_blow} -> {burnt}");
    assert!(app.world.get::<Struck>(target).is_none());
    // Run dry, it does nothing more.
    {
        let mut bag = app.world.get_mut::<Belongings>(e).unwrap();
        let s = bag.stacks.iter_mut().find(|s| s.enchant.is_some()).unwrap();
        s.enchant.as_mut().unwrap().charge = 1.0;
    }
    strike(&mut app, e, target);
    assert_eq!(moments(&app, "empty"), 1);
    let h = health(&app, target);
    strike(&mut app, e, target);
    assert!(
        (h - health(&app, target) - 10.0).abs() < 0.5,
        "a plain blow"
    );
    // A Wardhouse fills it for chits.
    app.world.get_mut::<Belongings>(e).unwrap().chits = 500;
    let v = call(
        &mut app,
        "rpg.recharge",
        json!({"item": "arming_sword", "how": "wardhouse"}),
    );
    assert!(ok(&v), "{v}");
    assert_eq!(charge(&app, e, "arming_sword"), full);
    assert!(app.world.get::<Belongings>(e).unwrap().chits < 500);
}

#[test]
fn frostbite_freezes_on_the_fifth_blow_and_an_arc_jumps_to_the_next() {
    let mut app = app();
    let e = hero(&mut app);
    let a = foe(&mut app, "The first", 1.5);
    let b = foe(&mut app, "The second", 4.0);
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "arming_sword", "enchantments": ["frostbite", "arc"]}),
    );
    call(&mut app, "rpg.equip", json!({"item": "arming_sword"}));
    app.update();
    let b_before = health(&app, b);
    for _ in 0..4 {
        strike(&mut app, e, a);
    }
    assert!(
        app.world
            .get::<LocalTimeScale>(a)
            .is_none_or(|t| t.factor == 1.0)
    );
    assert!(
        b_before - health(&app, b) > 10.0,
        "the arc jumped each time"
    );
    strike(&mut app, e, a);
    assert_eq!(moments(&app, "frozen"), 1);
    assert!(moments(&app, "arc") >= 5);
    app.update();
    let t = app.world.get::<LocalTimeScale>(a).copied().unwrap();
    assert!(t.factor < 0.2, "frozen: {}", t.factor);
    // Three seconds on, it thaws.
    app.update_n(200);
    assert!(
        app.world
            .get::<LocalTimeScale>(a)
            .is_none_or(|t| t.factor == 1.0)
    );
}

#[test]
fn worn_work_wards_quickens_mana_and_carries_more() {
    let mut app = app();
    let e = hero(&mut app);
    let limit = app.world.get::<CharacterStats>(e).unwrap().carry_limit_kg;
    let fire = app.world.get::<CharacterStats>(e).unwrap().resist_fire;
    let fall = app.world.get::<CharacterStats>(e).unwrap().safe_fall_m;
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "padded_jack", "enchantment": "emberward"}),
    );
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "plain_shoes", "enchantment": "featherfall"}),
    );
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "rope", "enchantment": "lightened_pack"}),
    );
    // Not worn yet: only the tool carried counts.
    app.update();
    let s = app.world.get::<CharacterStats>(e).unwrap().clone();
    assert!(
        s.carry_limit_kg > limit * 1.4,
        "{} vs {limit}",
        s.carry_limit_kg
    );
    assert_eq!(s.resist_fire, fire);
    call(&mut app, "rpg.equip", json!({"item": "padded_jack"}));
    call(&mut app, "rpg.equip", json!({"item": "plain_shoes"}));
    app.update();
    let s = app.world.get::<CharacterStats>(e).unwrap().clone();
    assert!(s.resist_fire > fire + 0.3, "{} vs {fire}", s.resist_fire);
    assert!(s.safe_fall_m > fall + 5.0);
    // Clarity quickens mana's return.
    let refill = |app: &mut App| {
        {
            let mut v = app.world.get_mut::<Vitals>(e).unwrap();
            v.mana = 0.0;
        }
        app.update_n(60);
        app.world.get::<Vitals>(e).unwrap().mana
    };
    let plain = refill(&mut app);
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "work_clothes", "enchantment": "clarity"}),
    );
    call(&mut app, "rpg.equip", json!({"item": "work_clothes"}));
    app.update();
    let quick = refill(&mut app);
    assert!(quick > plain * 1.15, "{quick} vs {plain}");
    let v = call(&mut app, "rpg.enchanting", json!({}));
    assert!(v["draw"].as_f64().unwrap() > 0.0);
    assert!(v["worn"]["mana_regen_scale"].as_f64().unwrap() > 1.4);
}

#[test]
fn a_hungry_blade_drinks_then_starves_and_a_cursed_ring_stays_on() {
    let mut app = app();
    let e = hero(&mut app);
    let target = foe(&mut app, "A wolf", 1.5);
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "hatchet", "enchantment": "hunger"}),
    );
    call(&mut app, "rpg.equip", json!({"item": "hatchet"}));
    app.update();
    app.world.get_mut::<Vitals>(e).unwrap().health = 50.0;
    strike(&mut app, e, target);
    assert!(health(&app, e) > 52.0, "it drinks: {}", health(&app, e));
    assert!(moments(&app, "drink") >= 1);
    // Four days unused, it starves and feeds on its holder.
    app.world.resource_mut::<GameClock>().seconds += 4.0 * 24.0 * 3600.0;
    app.update();
    let h = health(&app, e);
    app.update_n(200);
    assert!(health(&app, e) < h, "{h} -> {}", health(&app, e));
    assert_eq!(moments(&app, "starving"), 1);
    // A cursed ring will not come off until a healer lifts the curse.
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "ring", "enchantment": "binding_curse"}),
    );
    assert!(ok(&call(&mut app, "rpg.equip", json!({"item": "ring"}))));
    let off = call_api(&mut app.world, "rpg.unequip", json!({"item": "ring"}));
    let refused = match off {
        Ok(v) => !ok(&v),
        Err(why) => why.contains("cursed"),
    };
    assert!(refused);
    app.world.get_mut::<Belongings>(e).unwrap().chits = 200;
    let v = call(
        &mut app,
        "rpg.lift_curse",
        json!({"item": "ring", "healer": "Una Vell"}),
    );
    assert!(ok(&v), "{v}");
    let off = call_api(&mut app.world, "rpg.unequip", json!({"item": "ring"}));
    assert!(off.is_ok_and(|v| v["ok"] != false));
}

#[test]
fn a_scroll_fires_once_and_the_accent_names_its_maker() {
    let mut app = app();
    let e = hero(&mut app);
    bench(&mut app);
    skill(&mut app, e, 60, &[]);
    call(
        &mut app,
        "rpg.learn_enchantment",
        json!({"id": "ember_edge"}),
    );
    give(&mut app, e, "blank_scroll");
    let v = call(
        &mut app,
        "rpg.enchant",
        json!({"item": "blank_scroll", "enchantment": "ember_edge"}),
    );
    assert!(ok(&v), "{v}");
    let target = foe(&mut app, "A bandit", 6.0);
    let before = health(&app, target);
    let v = call(&mut app, "rpg.use_item", json!({"item": "blank_scroll"}));
    assert!(ok(&v), "{v}");
    assert_eq!(v["target"], target.to_bits());
    app.update_n(2);
    assert!(before - health(&app, target) > 20.0);
    assert_eq!(moments(&app, "bolt"), 1);
    assert_eq!(
        app.world
            .get::<Belongings>(e)
            .unwrap()
            .count("blank_scroll"),
        0
    );
    // The accent: your own hand, and a stranger's.
    give(&mut app, e, "arming_sword");
    call(
        &mut app,
        "rpg.enchant",
        json!({"item": "arming_sword", "enchantment": "ember_edge"}),
    );
    let v = call(&mut app, "rpg.read_accent", json!({"item": "arming_sword"}));
    assert!(
        v["says"].as_str().unwrap().starts_with("Your own hand"),
        "{v}"
    );
    call(
        &mut app,
        "rpg.give_enchanted",
        json!({"item": "dirk", "enchantment": "frostbite", "maker": "Edda Moor"}),
    );
    let v = call(&mut app, "rpg.read_accent", json!({"item": "dirk"}));
    assert_eq!(v["maker"], "Edda Moor");
    skill(&mut app, e, 10, &[]);
    let v = call(&mut app, "rpg.read_accent", json!({"item": "dirk"}));
    assert!(v["maker"].is_null());
}
