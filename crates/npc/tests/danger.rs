//! Villagers run from danger (`engine_npc::danger`): a wolf in the market sends everyone who
//! sees it, or hears a neighbour's "Run!", indoors; the farmer runs to fetch his daughter
//! from the lane first and she comes home with him; the watchman with a body stands to; a
//! blow struck in the street frightens those about; and when it has been quiet a while they
//! come out again.

mod town;

use engine_core::prelude::*;
use engine_npc::danger::{Dangers, QUIET_S};
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_npc::trades::MARKET_DAY;
use engine_npc::wildlife::{Animal, Species};
use engine_npc::*;
use engine_world::{AttackEvent, AttackKind, Indoors};
use town::*;

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

fn activity(app: &App, e: Entity) -> Activity {
    app.world.get::<ResidentState>(e).unwrap().activity
}

fn frightened(app: &App, e: Entity) -> bool {
    app.world.get::<ResidentState>(e).unwrap().fright.is_some()
}

fn inside(app: &App, e: Entity) -> bool {
    app.world.resource::<Indoors>().sheltered(pos(app, e))
}

/// A wolf, kept where it is put (its own mind would have it roam).
fn wolf(app: &mut App, at: DVec3) -> Entity {
    app.world
        .spawn((
            Transform::from_translation(at),
            Animal {
                home: Some(at),
                range: 1.0,
                ..Animal::new(Species::Wolf)
            },
        ))
        .id()
}

/// `s` seconds with the wolf held at `at`.
fn held(app: &mut App, wolf: Entity, at: DVec3, s: f64) {
    for _ in 0..(s * 60.0).round() as usize {
        put(app, wolf, at);
        app.update();
    }
}

#[test]
fn a_wolf_in_the_market_sends_the_village_indoors() {
    let (mut app, people, _) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let out: Vec<Entity> = people
        .iter()
        .copied()
        .filter(|&e| !inside(&app, e))
        .collect();
    eprintln!("{} out of doors", out.len());
    assert!(out.len() >= 3, "nobody about");
    let at = DVec3::new(2.0, 0.0, 15.0);
    let w = wolf(&mut app, at);
    held(&mut app, w, at, 2.0);
    let danger = told(&app, "danger");
    assert!(
        danger
            .iter()
            .all(|e| e.actor == Some(w) && e.item == "beast"),
        "{danger:?}"
    );
    let scared: Vec<Entity> = danger.iter().filter_map(|e| e.target).collect();
    for &e in &out {
        assert!(scared.contains(&e), "one out in the lane never ran");
    }
    let barks = app.world.resource::<bark::Barks>();
    assert!(
        barks.said.iter().any(|b| b.line == bark::BarkLine::Run),
        "nobody shouted"
    );
    held(&mut app, w, at, 25.0);
    let sheltered = told(&app, "sheltered");
    let mut got_in = 0;
    for &e in &out {
        if e == who(&people, "watchman") {
            continue;
        }
        let r = app.world.get::<Resident>(e).unwrap().id.clone();
        let d = flat(pos(&app, e), at);
        eprintln!(
            "{r}: {:?} {d:.1} m from the wolf, inside {}",
            activity(&app, e),
            inside(&app, e)
        );
        assert_eq!(activity(&app, e), Activity::Hide);
        assert!(d > 8.0, "{r} still by the wolf");
        if inside(&app, e) && sheltered.iter().any(|s| s.target == Some(e)) {
            got_in += 1;
        }
    }
    assert!(got_in >= 2, "only {got_in} got indoors");
}

#[test]
fn the_farmer_fetches_his_daughter_first_and_she_comes_home_with_him() {
    let (mut app, people, _) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let farmer = who(&people, "farmer");
    let girl = who(&people, "girl");
    put(&mut app, farmer, DVec3::new(8.0, 0.0, 9.0));
    put(&mut app, girl, DVec3::new(-2.0, 0.0, 11.0));
    let at = DVec3::new(14.0, 0.0, 12.0);
    let w = wolf(&mut app, at);
    held(&mut app, w, at, 1.0);
    let fetch = told(&app, "fetch");
    assert!(
        fetch
            .iter()
            .any(|e| e.target == Some(farmer) && e.place == "npc.girl"),
        "{fetch:?}"
    );
    // He goes to her before he goes in.
    let start = flat(pos(&app, farmer), pos(&app, girl));
    held(&mut app, w, at, 4.0);
    let then = flat(pos(&app, farmer), pos(&app, girl));
    eprintln!("farmer to girl: {start:.1} m, then {then:.1} m");
    assert!(then < start.min(3.0), "he never went to her");
    held(&mut app, w, at, 30.0);
    let (f, g) = (pos(&app, farmer), pos(&app, girl));
    eprintln!(
        "home: farmer inside {}, girl inside {}, {:.1} m apart",
        inside(&app, farmer),
        inside(&app, girl),
        flat(f, g)
    );
    assert!(inside(&app, farmer) && inside(&app, girl), "not both in");
    let room = |p: DVec3| {
        app.world
            .resource::<Indoors>()
            .room_at(p)
            .map(|r| r.name.clone())
    };
    assert_eq!(
        room(g),
        Some("town.miller".to_string()),
        "she went elsewhere"
    );
    assert_eq!(room(f), room(g), "they're not together");
}

#[test]
fn the_watchman_stands_to_and_everyone_comes_out_when_it_has_been_quiet() {
    let (mut app, people, _) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    app.world.entity_mut(watchman).insert((
        Npc {
            active: false,
            ..Default::default()
        },
        NpcWeapon::fists(),
    ));
    let at = DVec3::new(-3.0, 0.0, 20.0);
    let w = wolf(&mut app, at);
    held(&mut app, w, at, 2.0);
    assert!(
        app.world.get::<Npc>(watchman).unwrap().active,
        "the watch never stood to"
    );
    assert!(app.world.resource::<Dangers>().armed.contains(&watchman));
    held(&mut app, w, at, 10.0);
    let hiding: Vec<Entity> = people
        .iter()
        .copied()
        .filter(|&e| frightened(&app, e))
        .collect();
    assert!(hiding.len() >= 3);
    // The wolf is gone (killed, or off back to the woods).
    app.world.despawn(w);
    seconds(&mut app, QUIET_S - 5.0);
    assert!(hiding.iter().all(|&e| frightened(&app, e)), "out too soon");
    seconds(&mut app, 8.0);
    let clear = told(&app, "all_clear");
    for &e in &hiding {
        assert!(!frightened(&app, e));
        assert!(clear.iter().any(|c| c.target == Some(e)));
        assert_ne!(activity(&app, e), Activity::Hide);
    }
    assert!(
        !app.world.get::<Npc>(watchman).unwrap().active,
        "the watch never stood down"
    );
}

#[test]
fn a_blow_struck_in_the_street_frightens_those_about() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    let merchant = who(&people, "merchant");
    app.world.write_message(AttackEvent {
        attacker: player,
        target: Some(merchant),
        windup_secs: 0.3,
        reach: 1.5,
        kind: AttackKind::Melee,
    });
    seconds(&mut app, 1.0);
    let danger = told(&app, "danger");
    assert!(!danger.is_empty(), "nobody minded");
    assert!(
        danger
            .iter()
            .all(|e| e.actor == Some(player) && e.item == "fight")
    );
    assert!(frightened(&app, merchant));
}

#[test]
fn the_watch_at_grips_with_a_thief_frightens_nobody() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    app.world.entity_mut(watchman).insert((
        Npc {
            active: false,
            ..Default::default()
        },
        NpcWeapon::fists(),
    ));
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    app.world.write_message(engine_world::StoryEvent {
        kind: "crime".into(),
        actor: Some(player),
        item: "item.bolt_of_cloth".into(),
        amount: 1.0,
        ..Default::default()
    });
    seconds(&mut app, 20.0);
    app.world.write_message(engine_world::StoryEvent {
        kind: "resisted".into(),
        actor: Some(player),
        target: Some(watchman),
        ..Default::default()
    });
    for _ in 0..4 {
        app.world.write_message(AttackEvent {
            attacker: player,
            target: Some(watchman),
            windup_secs: 0.3,
            reach: 1.5,
            kind: AttackKind::Melee,
        });
        seconds(&mut app, 1.0);
    }
    assert!(
        told(&app, "danger").is_empty(),
        "{:?}",
        told(&app, "danger")
    );
}

#[test]
fn a_deer_frightens_nobody() {
    let (mut app, _, _) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let at = DVec3::new(2.0, 0.0, 15.0);
    app.world
        .spawn((Transform::from_translation(at), Animal::new(Species::Deer)));
    seconds(&mut app, 3.0);
    assert!(told(&app, "danger").is_empty());
}
