//! Potions and poisons in a running world: a bull tonic hits harder and leaves shaking hands; a
//! viper-coated blade paralyses on the first cut and poisons on the second; a nightcap slipped
//! into a cup puts a mark to sleep (a blow wakes them), and a slip seen is an assault; sleeping
//! smoke builds and drops a room; Blackroot kills in a day unless a Masterwork clean-blood
//! tonic comes in the first hour; warmth keeps the cold out and a frost-ward halves frost;
//! bone-knit salve frees a joint and knits a bone overnight; acid opens a lock in a minute;
//! quickening slows the world and leaves you exhausted.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::{LocalTimeScale, TimeDilation, TimeSource};
use engine_rpg::potions::{self, Effects, PotionMoment};
use engine_rpg::*;
use engine_world::combat::BodyInjuries;
use engine_world::{
    DamageEvent, DamageKind, GameClock, Interactor, NoiseEvent, StoryEvent, WorldPlugin,
};
use serde_json::json;

#[derive(Resource, Default)]
struct Heard {
    story: Vec<StoryEvent>,
    moments: Vec<PotionMoment>,
    noise: usize,
}

fn hear(
    mut story: MessageReader<StoryEvent>,
    mut moments: MessageReader<PotionMoment>,
    mut noise: MessageReader<NoiseEvent>,
    mut heard: ResMut<Heard>,
) {
    heard.story.extend(story.read().cloned());
    heard.moments.extend(moments.read().cloned());
    heard.noise += noise.read().count();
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
    app.world.init_resource::<TimeDilation>();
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

fn villager(app: &mut App, name: &str, at: DVec3) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            Vitals {
                health: 100.0,
                max_health: 100.0,
                ..Default::default()
            },
            Belongings {
                chits: 40,
                ..Default::default()
            },
            Transform::from_translation(at),
        ))
        .id()
}

fn give(app: &mut App, item: &str, count: u32, quality: &str) {
    let r = call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": item, "count": count, "quality": quality}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
}

fn use_item(app: &mut App, item: &str) -> serde_json::Value {
    let r = call_api(&mut app.world, "rpg.use_item", json!({"item": item})).unwrap();
    app.update();
    r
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

fn hours(app: &mut App, h: f64) {
    let steps = (h / 2.0).ceil().max(1.0) as usize;
    for _ in 0..steps {
        app.world.resource_mut::<GameClock>().seconds += h / steps as f64 * 3600.0;
        app.update();
    }
}

fn effects(app: &App, e: Entity) -> Effects {
    app.world.get::<Effects>(e).cloned().unwrap_or_default()
}

fn stats(app: &App, e: Entity) -> CharacterStats {
    app.world.get::<CharacterStats>(e).cloned().unwrap()
}

fn cut(app: &mut App, from: Entity, target: Entity, kind: DamageKind) {
    let at = app.world.get::<Transform>(target).unwrap().translation;
    app.world.write_message(DamageEvent {
        target,
        amount: 3.0,
        kind,
        point: at,
        impulse: Vec3::ZERO,
        source: Some(from),
    });
    app.update_n(2);
}

/// Every potion and poison in the records does something: a use, a brew or a cure.
#[test]
fn every_potion_and_poison_does_something() {
    let records = RpgRecords::base();
    let brew_problems: Vec<&String> = records
        .problems
        .iter()
        .filter(|p| p.starts_with("brew"))
        .collect();
    assert!(brew_problems.is_empty(), "{brew_problems:?}");
    let cures: Vec<&String> = records
        .afflictions
        .values()
        .flat_map(|a| a.cures.iter())
        .collect();
    let idle: Vec<&String> = records
        .items
        .values()
        .filter(|d| matches!(d.category.as_str(), "potion" | "poison"))
        .filter(|d| {
            d.use_.is_none() && !records.brews.contains_key(&d.id) && !cures.contains(&&d.id)
        })
        .map(|d| &d.id)
        .collect();
    assert!(idle.is_empty(), "these do nothing: {idle:?}");
    assert!(records.brews.len() >= 50);
}

/// A minute of harder blows, then a minute of shaking hands.
#[test]
fn a_bull_tonic_hits_harder_then_leaves_the_hands_shaking() {
    let mut app = app();
    let e = hero(&mut app);
    give(&mut app, "arming_sword", 1, "Common");
    call_api(&mut app.world, "rpg.equip", json!({"item": "arming_sword"})).unwrap();
    app.update_n(2);
    let base = stats(&app, e).melee_damage;
    give(&mut app, "bull_tonic", 1, "Common");
    let r = use_item(&mut app, "bull_tonic");
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["effects"], json!(["strength"]));
    app.update();
    let strong = stats(&app, e).melee_damage;
    assert!((strong / base - 1.25).abs() < 0.01, "{strong} vs {base}");
    secs(&mut app, 61.0);
    let fx = effects(&app, e);
    assert!(!fx.has("strength"), "{fx:?}");
    assert!(fx.has("shaking"), "{fx:?}");
    assert!(potions::steadiness(&app.world, e) < 1.0);
    assert!((stats(&app, e).melee_damage - base).abs() < 0.01);
    let listed = call_api(&mut app.world, "rpg.effects", json!({})).unwrap();
    assert_eq!(listed["on"][0]["name"], "Shaking hands", "{listed}");
    assert_eq!(listed["on"][0]["catch"], true);
    secs(&mut app, 61.0);
    assert!(effects(&app, e).empty());
}

/// Viper venom on a blade: the first cut paralyses (the body's time nearly stops), the second
/// fills the poison's bar; it bites every second, then the body moves again.
#[test]
fn a_viper_coated_blade_paralyses_then_poisons() {
    let mut app = app();
    let e = hero(&mut app);
    give(&mut app, "arming_sword", 1, "Common");
    call_api(&mut app.world, "rpg.equip", json!({"item": "arming_sword"})).unwrap();
    app.update_n(2);
    give(&mut app, "marsh_viper_venom", 1, "Common");
    let r = call_api(
        &mut app.world,
        "rpg.coat",
        json!({"item": "marsh_viper_venom"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["doses"], 2);
    let wolf = villager(&mut app, "a wolf", DVec3::new(0.0, 1.0, -1.5));
    cut(&mut app, e, wolf, DamageKind::Slash);
    let fx = effects(&app, wolf);
    assert!(fx.has("paralysed"), "{fx:?}");
    assert!(!fx.has("poisoned"));
    assert!((fx.build["poisoned"] - 0.5).abs() < 0.05);
    let t = app.world.get::<LocalTimeScale>(wolf).unwrap().factor;
    assert!((t - potions::PARALYSED_TIME).abs() < 1e-4);
    assert_eq!(effects(&app, e).coat.unwrap().doses, 1);
    cut(&mut app, e, wolf, DamageKind::Slash);
    assert!(effects(&app, wolf).has("poisoned"));
    assert!(effects(&app, e).coat.is_none(), "the venom is spent");
    let before = app.world.get::<Vitals>(wolf).unwrap().health;
    secs(&mut app, 4.0);
    let after = app.world.get::<Vitals>(wolf).unwrap().health;
    assert!(before - after >= 5.0, "{before} -> {after}");
    let t = app.world.get::<LocalTimeScale>(wolf).unwrap().factor;
    assert!((t - 1.0).abs() < 1e-4, "moves again: {t}");
    assert!(
        app.world
            .resource::<Heard>()
            .story
            .iter()
            .any(|s| s.kind == "poisoned" && s.actor == Some(e) && s.target == Some(wolf))
    );
}

/// A nightcap in a cup: unseen, it takes hold after a while and the mark sleeps (a lift is
/// easier); a blow wakes them. Seen, the cup goes flying and it is an assault.
#[test]
fn a_nightcap_slipped_into_a_cup_puts_a_mark_to_sleep() {
    let mut app = app();
    let e = hero(&mut app);
    let mark = villager(&mut app, "Ostrow", DVec3::new(0.0, 1.0, -1.0));
    give(&mut app, "nightcap", 2, "Common");
    let r = call_api(
        &mut app.world,
        "rpg.slip",
        json!({"target": "Ostrow", "item": "nightcap", "roll": 0.0}),
    )
    .unwrap();
    assert_eq!(r["slipped"], true, "{r}");
    assert!(!effects(&app, mark).has("asleep"));
    let awake = engine_rpg::thievery::pockets(&app.world, e, mark, Default::default())[0].chance;
    secs(&mut app, 21.0);
    assert!(effects(&app, mark).has("asleep"));
    let asleep = engine_rpg::thievery::pockets(&app.world, e, mark, Default::default())[0].chance;
    assert!(asleep > awake, "{asleep} vs {awake}");
    cut(&mut app, e, mark, DamageKind::Blunt);
    assert!(!effects(&app, mark).has("asleep"), "a blow wakes them");
    let r = call_api(
        &mut app.world,
        "rpg.slip",
        json!({"target": "Ostrow", "item": "nightcap", "roll": 0.99}),
    )
    .unwrap();
    assert_eq!(r["seen"], true, "{r}");
    app.update();
    assert!(
        app.world
            .resource::<Heard>()
            .story
            .iter()
            .any(|s| s.kind == "witnessed" && s.item == "assault" && s.target == Some(mark))
    );
}

/// Sleeping smoke where two people stand: the bar builds over a few seconds, then both drop;
/// the thrower, well back, stays awake.
#[test]
fn sleeping_smoke_builds_and_sends_a_room_to_sleep() {
    let mut app = app();
    let e = hero(&mut app);
    let a = villager(&mut app, "a guard", DVec3::new(0.0, 1.0, -8.0));
    let b = villager(&mut app, "another guard", DVec3::new(1.5, 1.0, -8.5));
    give(&mut app, "sleeping_smoke", 1, "Common");
    let r = call_api(
        &mut app.world,
        "rpg.throw",
        json!({"item": "sleeping_smoke", "at": [0.5, 1.0, -8.0]}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    secs(&mut app, 1.0);
    assert!(!effects(&app, a).has("asleep"));
    assert!(effects(&app, a).build.get("asleep").copied().unwrap_or(0.0) > 0.2);
    secs(&mut app, 3.0);
    assert!(effects(&app, a).has("asleep"));
    assert!(effects(&app, b).has("asleep"));
    assert!(!effects(&app, e).has("asleep"));
    assert!(app.world.resource::<Heard>().noise > 0, "the jar is heard");
    // Asleep, nobody saw it.
    assert!(
        !app.world
            .resource::<Heard>()
            .story
            .iter()
            .any(|s| s.kind == "witnessed")
    );
}

/// Blackroot: dead in a day. A Masterwork clean-blood tonic in the first hour saves you; a
/// Common one doesn't.
#[test]
fn blackroot_kills_in_a_day_unless_a_masterwork_tonic_comes_in_the_first_hour() {
    let mut app = app();
    let e = hero(&mut app);
    give(&mut app, "blackroot", 1, "Common");
    give(&mut app, "clean_blood_tonic", 1, "Common");
    give(&mut app, "clean_blood_tonic", 1, "Masterwork");
    let r = use_item(&mut app, "blackroot");
    assert_eq!(r["ok"], true, "{r}");
    secs(&mut app, 21.0);
    assert!(effects(&app, e).has("blackroot"));
    // The best made is drunk first: the Masterwork one saves.
    use_item(&mut app, "clean_blood_tonic");
    assert!(!effects(&app, e).has("blackroot"));
    hours(&mut app, 25.0);
    assert!(app.world.get::<Vitals>(e).unwrap().health > 0.0);

    let mut app2 = app_with_blackroot();
    let e2 = api_player(&mut app2);
    give(&mut app2, "clean_blood_tonic", 1, "Common");
    use_item(&mut app2, "clean_blood_tonic");
    assert!(effects(&app2, e2).has("blackroot"), "a Common tonic can't");
    hours(&mut app2, 25.0);
    app2.update_n(3);
    let v = app2.world.get::<Vitals>(e2).unwrap();
    assert!(v.health <= 0.0 || v.down, "{v:?}");
    assert!(
        app2.world
            .resource::<Heard>()
            .story
            .iter()
            .any(|s| s.kind == "blackroot_death")
    );
}

fn app_with_blackroot() -> App {
    let mut app = app();
    hero(&mut app);
    give(&mut app, "blackroot", 1, "Common");
    use_item(&mut app, "blackroot");
    secs(&mut app, 21.0);
    app
}

fn api_player(app: &mut App) -> Entity {
    app.world
        .query_filtered::<Entity, With<Interactor>>()
        .iter(&app.world)
        .next()
        .unwrap()
}

/// Warmth keeps the cold from going past chilly; a frost-ward halves frost.
#[test]
fn warmth_keeps_the_cold_out_and_a_frost_ward_halves_frost() {
    let mut app = app();
    let e = hero(&mut app);
    give(&mut app, "warmth", 1, "Common");
    give(&mut app, "frost_ward", 1, "Common");
    use_item(&mut app, "warmth");
    app.world
        .get_mut::<engine_rpg::survival::Needs>(e)
        .unwrap()
        .chill = 600.0;
    app.update_n(2);
    let chill = app
        .world
        .get::<engine_rpg::survival::Needs>(e)
        .unwrap()
        .chill;
    assert!(chill <= potions::WARM_CHILL, "{chill}");
    let bare = stats(&app, e).resist_frost;
    use_item(&mut app, "frost_ward");
    app.update();
    let warded = stats(&app, e).resist_frost;
    assert!((warded - bare - 0.5).abs() < 0.01, "{bare} -> {warded}");
}

/// Bone-knit salve frees a locked knee at once and knits it overnight.
#[test]
fn bone_knit_salve_frees_a_joint_and_knits_a_bone_overnight() {
    let mut app = app();
    let e = hero(&mut app);
    let r = call_api(
        &mut app.world,
        "rpg.hurt_zone",
        json!({"zone": "left knee", "wound": 0.6, "locked": true, "by": "a fall", "how": "fall"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    app.update();
    give(&mut app, "bone_knit_salve", 1, "Common");
    let r = use_item(&mut app, "bone_knit_salve");
    assert_eq!(r["effects"], json!(["knit"]), "{r}");
    let knee = |app: &App| {
        app.world.get::<BodyInjuries>(e).unwrap().zones
            [engine_world::combat::BodyZone::KneeL.index()]
    };
    assert!(!knee(&app).joint_locked);
    hours(&mut app, 8.0);
    assert!(
        knee(&app).wound < engine_rpg::wounds::INJURED,
        "{:?}",
        knee(&app)
    );
}

/// Acid on a lock: a minute of hissing, heard far off, and it opens.
#[test]
fn lock_acid_opens_a_lock_in_a_minute() {
    let mut app = app();
    hero(&mut app);
    let chest = app
        .world
        .spawn((
            Name::new("a strongbox"),
            Lock::new(90),
            Transform::from_translation(DVec3::new(0.0, 0.5, -1.2)),
        ))
        .id();
    give(&mut app, "lock_acid", 1, "Common");
    let r = use_item(&mut app, "lock_acid");
    assert_eq!(r["ok"], true, "{r}");
    secs(&mut app, 30.0);
    assert!(app.world.get::<Lock>(chest).unwrap().locked);
    secs(&mut app, 31.0);
    assert!(!app.world.get::<Lock>(chest).unwrap().locked);
    assert!(app.world.resource::<Heard>().noise >= 2);
}

/// Quickening: the world runs a fifth slower round you for half a minute, then you are
/// exhausted.
#[test]
fn quickening_slows_the_world_then_leaves_you_exhausted() {
    let mut app = app();
    let e = hero(&mut app);
    give(&mut app, "quickening", 1, "Common");
    use_item(&mut app, "quickening");
    app.update();
    assert!(
        app.world
            .resource::<TimeDilation>()
            .is_active(potions::QUICKEN_KEY)
    );
    secs(&mut app, 31.0);
    let fx = effects(&app, e);
    assert!(fx.has("exhausted"), "{fx:?}");
    assert!(fx.stamina_regen() < 1.0);
    let d = app.world.resource::<TimeDilation>();
    assert!(
        !d.requests()
            .iter()
            .any(|r| r.key == potions::QUICKEN_KEY && r.hold.is_none() && d.factor() < 0.9),
        "released"
    );
}
