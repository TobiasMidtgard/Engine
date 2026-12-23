//! Wounds and wear in a running world: armour stops blows by the part they land on; wounds stay
//! until treated, scratches fade; a bandage dresses, a splint frees a joint for a day, a healer
//! closes everything for a price, a strong potion the worst; what heals alone scars; a hurt
//! sword arm hits softer; gear wears with blows and breaks, comes off and stays off until a
//! smith mends it.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::wounds::{self, Care, WoundMoment};
use engine_rpg::*;
use engine_world::combat::{BodyInjuries, BodyZone};
use engine_world::{DamageEvent, DamageKind, GameClock, Interactor, StoryEvent, WorldPlugin};
use serde_json::json;

#[derive(Resource, Default)]
struct Heard {
    story: Vec<StoryEvent>,
    moments: Vec<WoundMoment>,
}

fn hear(
    mut story: MessageReader<StoryEvent>,
    mut moments: MessageReader<WoundMoment>,
    mut heard: ResMut<Heard>,
) {
    heard.story.extend(story.read().cloned());
    heard.moments.extend(moments.read().cloned());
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

/// The hero, standing with the middle of the body 1 m up.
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

fn give(app: &mut App, item: &str, count: u32) {
    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": item, "count": count}),
    )
    .unwrap();
}

fn wear(app: &mut App, item: &str) {
    give(app, item, 1);
    let r = call_api(&mut app.world, "rpg.equip", json!({"item": item})).unwrap();
    assert_eq!(r["ok"], true, "{r}");
    app.update_n(2);
}

fn hours(app: &mut App, h: f64) {
    // In steps, as a wait does, so each step's healing is reckoned at its own rate.
    let steps = (h / 2.0).ceil().max(1.0) as usize;
    for _ in 0..steps {
        app.world.resource_mut::<GameClock>().seconds += h / steps as f64 * 3600.0;
        app.update();
    }
}

fn health(app: &App, e: Entity) -> f32 {
    app.world.get::<Vitals>(e).unwrap().health
}

fn injuries(app: &App, e: Entity) -> BodyInjuries {
    app.world
        .get::<BodyInjuries>(e)
        .copied()
        .unwrap_or_default()
}

/// A blow of `amount` landing `dy` m above the hero's middle, from `from`.
fn blow(
    app: &mut App,
    target: Entity,
    from: Option<Entity>,
    amount: f32,
    kind: DamageKind,
    dy: f64,
) {
    let at = app.world.get::<Transform>(target).unwrap().translation;
    app.world.write_message(DamageEvent {
        target,
        amount,
        kind,
        point: at + DVec3::new(0.0, dy, 0.1),
        impulse: Vec3::ZERO,
        source: from,
    });
    app.update();
}

fn hurt(app: &mut App, zone: &str, wound: f32, by: &str, how: &str) {
    let r = call_api(
        &mut app.world,
        "rpg.hurt_zone",
        json!({"zone": zone, "wound": wound, "by": by, "how": how}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
}

/// A helm takes most of a cut to the head, less of a crushing blow; a bare shin takes it all;
/// a wolf with a heavy hide shrugs off part of an arrow.
#[test]
fn armour_stops_blows_by_the_part_they_land_on() {
    let mut app = app();
    let e = hero(&mut app);
    wear(&mut app, "helm");
    let lost = |app: &mut App, kind: DamageKind, dy: f64| {
        let before = health(app, e);
        blow(app, e, None, 30.0, kind, dy);
        let l = before - health(app, e);
        app.world.get_mut::<Vitals>(e).unwrap().health = before;
        l
    };
    let head_cut = lost(&mut app, DamageKind::Slash, 0.75);
    let head_blunt = lost(&mut app, DamageKind::Blunt, 0.75);
    let shin_cut = lost(&mut app, DamageKind::Slash, -0.75);
    assert!(head_cut < shin_cut * 0.4, "head {head_cut} shin {shin_cut}");
    assert!(
        head_blunt > head_cut * 2.0,
        "blunt {head_blunt} cut {head_cut}"
    );
    assert!(head_cut >= shin_cut * wounds::LEAST_THROUGH * 0.99);
    // Magic goes through.
    let head_fire = lost(&mut app, DamageKind::Fire, 0.75);
    assert!(head_fire > head_cut * 3.0, "fire {head_fire}");
    // A foe's hide, from the bestiary.
    let heavy = app
        .world
        .resource::<RpgRecords>()
        .foes
        .iter()
        .find(|(_, d)| d.armour == "heavy")
        .map(|(k, _)| k.clone())
        .expect("a heavy foe");
    assert_eq!(wounds::bestiary_armour("heavy"), 20.0);
    assert!(wounds::armour_cut(30.0, 20.0, DamageKind::Pierce) < 30.0);
    let foe = app
        .world
        .spawn((
            Name::new("a brute"),
            Vitals {
                health: 500.0,
                max_health: 500.0,
                ..Default::default()
            },
            engine_rpg::foes::FoeLevel {
                kind: heavy,
                ..Default::default()
            },
            Transform::from_translation(DVec3::new(0.0, 1.0, -3.0)),
        ))
        .id();
    blow(&mut app, foe, None, 30.0, DamageKind::Pierce, 0.2);
    let took = 500.0 - health(&app, foe);
    assert!(took < 25.0 && took > 0.0, "{took}");
}

/// A scratch fades on its own; an injury stays until bound, then heals over a day or two and
/// leaves a scar naming what did it.
#[test]
fn wounds_stay_until_treated_and_heal_into_scars() {
    let mut app = app();
    let e = hero(&mut app);
    hurt(&mut app, "left forearm", 0.4, "a wolf", "bite");
    hurt(&mut app, "right shin", 0.1, "a bramble", "cut");
    app.update();
    hours(&mut app, 10.0);
    let inj = injuries(&app, e);
    assert!(
        (inj.get(BodyZone::ForearmL).wound - 0.4).abs() < 1e-3,
        "{inj:?}"
    );
    assert_eq!(inj.get(BodyZone::ShinR).wound, 0.0, "the scratch faded");
    assert!(
        app.world.get::<Care>(e).unwrap().scars.is_empty(),
        "no scar from a scratch"
    );
    let v = call_api(&mut app.world, "rpg.wounds", json!({})).unwrap();
    assert_eq!(v["zones"][0]["state"], "injured", "{v}");
    assert_eq!(v["zones"][0]["needs"], "a bandage or a healer", "{v}");
    // Bound, it heals.
    give(&mut app, "bandage", 1);
    let r = call_api(&mut app.world, "rpg.treat", json!({"how": "bandage"})).unwrap();
    assert_eq!(r["dressed"], 1, "{r}");
    app.update();
    hours(&mut app, 40.0);
    let inj = injuries(&app, e);
    assert_eq!(inj.get(BodyZone::ForearmL).wound, 0.0, "{inj:?}");
    let care = app.world.get::<Care>(e).unwrap().clone();
    assert_eq!(care.scars.len(), 1);
    assert_eq!(care.scars[0].text(), "A wolf's bite on the left forearm");
    let heard = app.world.resource::<Heard>();
    assert!(heard.moments.iter().any(|m| m.what == "dressed"));
    assert!(heard.moments.iter().any(|m| m.what == "scarred"));
    assert!(heard.story.iter().any(|s| s.kind == "scarred"));
}

/// A crippled knee locks; a splint frees it for a day, then it locks again if still crippled.
/// A strong potion closes the worst wound to a scratch.
#[test]
fn a_splint_holds_a_day_and_a_potion_closes_the_worst() {
    let mut app = app();
    let e = hero(&mut app);
    call_api(
        &mut app.world,
        "rpg.hurt_zone",
        json!({"zone": "left knee", "wound": 0.95, "locked": true}),
    )
    .unwrap();
    app.update();
    give(&mut app, "splint", 1);
    let r = call_api(&mut app.world, "rpg.treat", json!({"how": "splint"})).unwrap();
    assert_eq!(r["zone"], "left knee", "{r}");
    app.update();
    assert!(!injuries(&app, e).get(BodyZone::KneeL).joint_locked);
    hours(&mut app, 12.0);
    assert!(
        !injuries(&app, e).get(BodyZone::KneeL).joint_locked,
        "still held"
    );
    hours(&mut app, 14.0);
    let k = *injuries(&app, e).get(BodyZone::KneeL);
    assert!(
        k.wound >= wounds::CRIPPLED && k.joint_locked,
        "locks again: {k:?}"
    );
    // No more splints.
    let r = call_api(&mut app.world, "rpg.treat", json!({"how": "splint"})).unwrap();
    assert_eq!(r["ok"], false);
    // A healing potion closes it.
    give(&mut app, "healing_potion", 1);
    call_api(
        &mut app.world,
        "rpg.use_item",
        json!({"item": "healing_potion"}),
    )
    .unwrap();
    app.update();
    let k = *injuries(&app, e).get(BodyZone::KneeL);
    assert!(
        (k.wound - wounds::SCRATCH).abs() < 0.01 && !k.joint_locked,
        "{k:?}"
    );
}

/// A healer closes every wound for the price and leaves no scar, takes scars off for more,
/// won't reach from across the yard, and can't give back a cut-off hand unless a master.
#[test]
fn a_healer_closes_everything_for_a_price() {
    let mut app = app();
    let e = hero(&mut app);
    let una = app
        .world
        .spawn((
            Name::new("Una Vell"),
            Belongings::default(),
            Transform::from_translation(DVec3::new(1.0, 1.0, 0.0)),
        ))
        .id();
    hurt(&mut app, "chest", 0.5, "Bram Tull", "cut");
    hurt(&mut app, "right thigh", 0.3, "a boar", "gore");
    call_api(
        &mut app.world,
        "rpg.hurt_zone",
        json!({"zone": "left hand", "severed": true}),
    )
    .unwrap();
    app.update();
    let asked = call_api(
        &mut app.world,
        "rpg.treat",
        json!({"how": "healer", "healer": "Una Vell", "ask": true}),
    )
    .unwrap();
    assert_eq!(asked["price"], 80, "{asked}");
    assert_eq!(asked["severed"][0], "left hand");
    give(&mut app, "chit", 200);
    let had = app.world.get::<Belongings>(e).unwrap().chits;
    let r = call_api(
        &mut app.world,
        "rpg.treat",
        json!({"how": "healer", "healer": "Una Vell"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    app.update();
    let inj = injuries(&app, e);
    assert_eq!(inj.get(BodyZone::Chest).wound, 0.0);
    assert!(inj.get(BodyZone::HandL).severed, "a hand needs a master");
    assert_eq!(app.world.get::<Belongings>(e).unwrap().chits, had - 80);
    assert_eq!(app.world.get::<Belongings>(una).unwrap().chits, 80);
    assert!(app.world.get::<Care>(e).unwrap().scars.is_empty());
    // A master gives the hand back.
    let r = call_api(
        &mut app.world,
        "rpg.treat",
        json!({"how": "healer", "healer": "Una Vell", "master": true}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert!(!injuries(&app, e).get(BodyZone::HandL).severed);
    // Too far.
    app.world.get_mut::<Transform>(una).unwrap().translation = DVec3::new(40.0, 1.0, 0.0);
    hurt(&mut app, "belly", 0.4, "", "");
    let r = call_api(
        &mut app.world,
        "rpg.treat",
        json!({"how": "healer", "healer": "Una Vell"}),
    )
    .unwrap();
    assert_eq!(r["ok"], false);
}

/// A crippled sword arm hits softer and a hurt head fizzles spells, until healed.
#[test]
fn a_hurt_sword_arm_hits_softer() {
    let mut app = app();
    let e = hero(&mut app);
    wear(&mut app, "arming_sword");
    let whole = app.world.get::<CharacterStats>(e).unwrap().clone();
    hurt(&mut app, "right upper arm", 0.6, "a bandit", "cut");
    hurt(&mut app, "head", 0.3, "a bandit", "blow");
    app.update_n(2);
    let hurt_stats = app.world.get::<CharacterStats>(e).unwrap().clone();
    assert!(
        (hurt_stats.melee_damage - whole.melee_damage * 0.6).abs() < 0.05 * whole.melee_damage,
        "{} vs {}",
        hurt_stats.melee_damage,
        whole.melee_damage
    );
    assert!((hurt_stats.fizzle - whole.fizzle - 0.15).abs() < 1e-4);
    call_api(&mut app.world, "rpg.treat", json!({"how": "mend"})).unwrap();
    app.update_n(2);
    let healed = app.world.get::<CharacterStats>(e).unwrap().clone();
    assert!((healed.melee_damage - whole.melee_damage).abs() < 1e-3);
}

/// Blows wear the armour they land on and the sword that gives them; battered gear does a
/// quarter less, broken gear falls off and won't go back on until a smith mends it.
#[test]
fn gear_wears_breaks_and_is_mended() {
    let mut app = app();
    let e = hero(&mut app);
    wear(&mut app, "jerkin");
    let rating = app.world.get::<CharacterStats>(e).unwrap().armour[2];
    assert!(rating > 0.0);
    let foe = app
        .world
        .spawn((
            Name::new("Bram Tull"),
            Transform::from_translation(DVec3::new(0.0, 1.0, -1.0)),
        ))
        .id();
    for _ in 0..8 {
        blow(&mut app, e, Some(foe), 20.0, DamageKind::Slash, 0.3);
        let mut v = app.world.get_mut::<Vitals>(e).unwrap();
        v.health = v.max_health;
    }
    let jerkin = |app: &App| {
        app.world
            .get::<Belongings>(e)
            .unwrap()
            .stacks
            .iter()
            .find(|s| s.item == "jerkin")
            .cloned()
            .unwrap()
    };
    let c = jerkin(&app).condition;
    assert!(c < 0.75 && c > 0.5, "{c}");
    // Battered.
    call_api(
        &mut app.world,
        "rpg.wear",
        json!({"item": "jerkin", "condition": 0.3}),
    )
    .unwrap();
    app.update_n(2);
    let battered = app.world.get::<CharacterStats>(e).unwrap().armour[2];
    assert!(battered < rating * 0.8, "{battered} vs {rating}");
    // One more blow at the edge breaks it.
    call_api(
        &mut app.world,
        "rpg.wear",
        json!({"item": "jerkin", "condition": 0.001}),
    )
    .unwrap();
    blow(&mut app, e, Some(foe), 20.0, DamageKind::Slash, 0.3);
    app.update();
    assert_eq!(jerkin(&app).condition, 0.0);
    assert!(jerkin(&app).worn.is_none(), "it fell off");
    let r = call_api(&mut app.world, "rpg.equip", json!({"item": "jerkin"}));
    assert!(
        r.as_ref().is_err_and(|e| e.contains("broken"))
            || r.as_ref().is_ok_and(|v| v["ok"] == false),
        "{r:?}"
    );
    let heard = app.world.resource::<Heard>();
    assert!(heard.moments.iter().any(|m| m.what == "broke"));
    assert!(heard.story.iter().any(|s| s.kind == "gear_broke"));
    // The smith.
    let garr = app
        .world
        .spawn((
            Name::new("Garr Holm"),
            Belongings::default(),
            Transform::from_translation(DVec3::new(1.5, 1.0, 0.0)),
        ))
        .id();
    give(&mut app, "chit", 10);
    let r = call_api(
        &mut app.world,
        "rpg.repair",
        json!({"item": "jerkin", "how": "smith", "smith": "Garr Holm"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["price"], 2, "a tenth of 19 chits, rounded up");
    assert_eq!(jerkin(&app).condition, 1.0);
    assert_eq!(app.world.get::<Belongings>(garr).unwrap().chits, 2);
    wear(&mut app, "jerkin");
    // A kit needs the perk; a whetstone mends an edge only.
    let r = call_api(
        &mut app.world,
        "rpg.repair",
        json!({"item": "jerkin", "how": "kit"}),
    )
    .unwrap();
    assert_eq!(r["ok"], false);
    let r = call_api(
        &mut app.world,
        "rpg.repair",
        json!({"item": "jerkin", "how": "whetstone"}),
    )
    .unwrap();
    assert_eq!(r["ok"], false);
}

/// One who travels with the player doesn't bind their own wounds an hour after the fight, as
/// the world's people do: they wait, and are bound from the player's pack (`from`).
#[test]
fn a_companion_waits_to_be_bound_from_the_players_pack() {
    let mut app = app();
    let e = hero(&mut app);
    let mut inj = BodyInjuries::default();
    inj.get_mut(BodyZone::ForearmL).wound = 0.55;
    let v = app
        .world
        .spawn((
            Name::new("Vessa Thorn"),
            Belongings::default(),
            inj,
            Transform::from_translation(DVec3::new(1.0, 1.0, 0.0)),
        ))
        .id();
    let mut bram = BodyInjuries::default();
    bram.get_mut(BodyZone::ForearmL).wound = 0.55;
    let b = app
        .world
        .spawn((
            Name::new("Bram Tull"),
            Belongings::default(),
            bram,
            Transform::from_translation(DVec3::new(3.0, 1.0, 0.0)),
        ))
        .id();
    app.world.entity_mut(e).insert(Party {
        members: vec![party::Member {
            who: Some(v),
            name: "Vessa Thorn".into(),
            ..Default::default()
        }],
    });
    app.update();
    hours(&mut app, 3.0);
    let dressed = |app: &App, x: Entity| {
        app.world.get::<Care>(x).unwrap().zones[BodyZone::ForearmL.index()].dressed
    };
    assert!(dressed(&app, b), "a villager binds his own");
    assert!(!dressed(&app, v), "she waits for the player");
    give(&mut app, "bandage", 1);
    let r = call_api(
        &mut app.world,
        "rpg.treat",
        json!({"how": "bandage", "who": v.to_bits(), "from": e.to_bits()}),
    )
    .unwrap();
    assert_eq!(r["dressed"], 1, "{r}");
    assert_eq!(app.world.get::<Belongings>(e).unwrap().count("bandage"), 0);
    app.update();
    assert!(dressed(&app, v));
}
