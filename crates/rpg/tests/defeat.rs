//! Going down in a running world: a bandit's blows leave you robbed (your purse and the thing
//! worth most in their pockets, still yours: lift it back and it isn't stolen), the watch's
//! leave you for the cell, a wolf's kill you, a real fight on Hard kills you, saving waits for
//! the fight to end, and the story can knock you out.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::defeat::{Defeats, FoeKind, Outcome};
use engine_rpg::reputation::Regions;
use engine_rpg::*;
use engine_world::combat::{CombatDifficulty, DifficultyTier};
use engine_world::{DamageEvent, DamageKind, Died, Faction, Interactor, StoryEvent, WorldPlugin};
use serde_json::{Value, json};

#[derive(Resource, Default)]
struct Seen {
    events: Vec<RpgEvent>,
    story: Vec<StoryEvent>,
    died: Vec<Died>,
}

fn collect(
    mut ev: MessageReader<RpgEvent>,
    mut story: MessageReader<StoryEvent>,
    mut died: MessageReader<Died>,
    mut seen: ResMut<Seen>,
) {
    seen.events.extend(ev.read().cloned());
    seen.story.extend(story.read().cloned());
    seen.died.extend(died.read().copied());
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
    app.world.init_resource::<Seen>();
    app.add_systems(Last, collect);
    for (_, schedule) in app.world.resource_mut::<Schedules>().iter_mut() {
        schedule.set_executor(engine_core::ecs::schedule::SingleThreadedExecutor::new());
    }
    let mut regions = Regions::default();
    regions
        .of_place
        .insert("halfbell".into(), "the Bell Road".into());
    regions.names.insert("halfbell".into(), "Halfbell".into());
    regions.here = "the Bell Road".into();
    regions.here_place = "halfbell".into();
    app.world.insert_resource(regions);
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

fn person(app: &mut App, name: &str, faction: &str, outlook: &str) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            Opinion::new(faction, outlook, "halfbell"),
        ))
        .id()
}

fn blow(app: &mut App, from: Option<Entity>, to: Entity, amount: f32) {
    app.world.write_message(DamageEvent {
        target: to,
        amount,
        kind: DamageKind::Blunt,
        point: DVec3::ZERO,
        impulse: Vec3::ZERO,
        source: from,
    });
}

fn beat_down(app: &mut App, from: Option<Entity>, me: Entity) {
    let max = app.world.get::<Vitals>(me).unwrap().max_health;
    blow(app, from, me, max * 10.0);
    app.update();
    app.update();
}

fn down(app: &App, me: Entity) -> Option<engine_rpg::defeat::Down> {
    app.world.get::<Defeats>(me).and_then(|d| d.down.clone())
}

fn facts(app: &mut App) -> Value {
    call_api(&mut app.world, "rpg.facts", json!({})).unwrap()["facts"].clone()
}

#[test]
fn a_bandit_robs_you_and_you_lift_it_back() {
    let mut app = app();
    let me = hero(&mut app);
    for (item, n) in [
        ("chit", 40),
        ("pitchfork", 1),
        ("brinewing_feather", 1),
        ("bandage", 2),
    ] {
        call_api(
            &mut app.world,
            "rpg.give",
            json!({"item": item, "count": n}),
        )
        .unwrap();
    }
    let chits = app.world.get::<Belongings>(me).unwrap().chits;
    assert!(chits >= 40);
    let forks = app.world.get::<Belongings>(me).unwrap().count("pitchfork");
    let feathers = app
        .world
        .get::<Belongings>(me)
        .unwrap()
        .count("brinewing_feather");
    let sorrel = person(&mut app, "Old Sorrel", "bandit", "bandits");

    // You strike her once (a fight, not a killing), then she beats you down.
    blow(&mut app, Some(me), sorrel, 5.0);
    app.update();
    assert!(
        engine_rpg::defeat::in_fight(&app.world, me),
        "a fight is on"
    );
    beat_down(&mut app, Some(sorrel), me);
    let d = down(&app, me).expect("down");
    assert_eq!(d.kind, FoeKind::Gang);
    assert_eq!(d.outcome, Outcome::Robbed);
    assert_eq!(d.name, "Old Sorrel");
    {
        let seen = app.world.resource::<Seen>();
        assert!(
            seen.died.iter().all(|x| x.entity != me),
            "robbed is not dead"
        );
        assert!(seen.story.iter().any(|s| s.kind == "defeated"
            && s.item == "outcome.robbed"
            && s.actor == Some(sorrel)));
        assert!(
            seen.events
                .iter()
                .any(|e| matches!(e, RpgEvent::Defeated { outcome, .. } if outcome == "robbed"))
        );
    }
    // No saving while down.
    assert!(engine_rpg::defeat::in_fight(&app.world, me));

    let clock_before = app
        .world
        .get_resource::<engine_world::GameClock>()
        .map(|c| c.seconds);
    let woke = call_api(&mut app.world, "rpg.wake", json!({})).unwrap();
    app.update();
    assert_eq!(woke["outcome"], "robbed");
    assert_eq!(woke["chits"].as_u64(), Some(chits));
    assert_eq!(
        woke["item"], "brinewing_feather",
        "the thing worth most: {woke}"
    );
    let h = woke["hours"].as_f64().unwrap();
    assert!((3.0..=6.0).contains(&h), "{h}");
    if let (Some(a), Some(b)) = (
        clock_before,
        app.world
            .get_resource::<engine_world::GameClock>()
            .map(|c| c.seconds),
    ) {
        assert!(
            b - a >= 3.0 * 3600.0 - 1.0,
            "time passed while you were out"
        );
    }
    // The clock's jump for the hours out (the clock module answers the wake's WaitRequest)
    // heals nothing: those hours were spent knocked out.
    app.world.write_message(engine_world::TimeSkipped {
        hours: h,
        from_s: 0.0,
        to_s: h * 3600.0,
    });
    app.update();
    let v = app.world.get::<Vitals>(me).unwrap();
    assert!(
        !v.down && v.health > 0.25 * v.max_health && v.health < 0.45 * v.max_health,
        "{} of {}",
        v.health,
        v.max_health
    );
    let mine = app.world.get::<Belongings>(me).unwrap();
    assert_eq!(mine.chits, 0);
    assert_eq!(mine.count("brinewing_feather"), feathers - 1);
    assert_eq!(mine.count("pitchfork"), forks, "only the best thing goes");
    assert_eq!(mine.count("bandage"), 2, "only the best thing goes");
    let hers = app.world.get::<Belongings>(sorrel).unwrap();
    assert_eq!(hers.chits, chits);
    let fork = hers
        .stacks
        .iter()
        .find(|s| s.item == "brinewing_feather")
        .unwrap();
    assert_eq!(fork.stolen_from.as_deref(), Some("Wren"));
    {
        let seen = app.world.resource::<Seen>();
        assert!(seen.story.iter().any(|s| s.kind == "robbed"
            && s.item == "item.brinewing_feather"
            && s.amount == chits as f64));
        assert!(
            seen.events
                .iter()
                .any(|e| matches!(e, RpgEvent::Robbed { by, .. } if by == "Old Sorrel"))
        );
    }
    let f = facts(&mut app);
    assert_eq!(f["defeats"], 1);
    assert_eq!(f["robbed"], 1);
    assert_eq!(f["beaten_by_old_sorrel"], 1);
    engine_rpg::defeat::stand(&mut app.world, me);
    assert!(down(&app, me).is_none());

    // Lifted back from her pockets, the feather is yours, not stolen.
    let out = call_api(
        &mut app.world,
        "rpg.pickpocket",
        json!({"victim": sorrel.to_bits(), "item": "brinewing_feather", "behind": true, "aware": 0.0,
               "light": 0.0, "roll": 0.0}),
    )
    .unwrap();
    assert_eq!(out["lifted"], true, "{out}");
    assert_eq!(out["yours"], true);
    let mine = app.world.get::<Belongings>(me).unwrap();
    let fork = mine
        .stacks
        .iter()
        .find(|s| s.item == "brinewing_feather")
        .unwrap();
    assert_eq!(fork.stolen_from, None);
}

#[test]
fn the_watch_jails_a_wolf_kills_and_a_real_fight_on_hard_kills() {
    // The watch: the cell (the story's law does the jailing).
    let mut app = app();
    let me = hero(&mut app);
    let hob = person(&mut app, "Hob Garrow", "village_watch", "watch");
    beat_down(&mut app, Some(hob), me);
    let d = down(&app, me).unwrap();
    assert_eq!((d.kind, d.outcome), (FoeKind::Watch, Outcome::Cell));
    call_api(&mut app.world, "rpg.wake", json!({})).unwrap();
    engine_rpg::defeat::stand(&mut app.world, me);

    // A wolf: dead, and the world hears a death.
    let wolf = app
        .world
        .spawn((Name::new("a wolf"), Faction::PREDATOR))
        .id();
    beat_down(&mut app, Some(wolf), me);
    let d = down(&app, me).unwrap();
    assert_eq!((d.kind, d.outcome), (FoeKind::Hunter, Outcome::Death));
    assert!(
        app.world
            .resource::<Seen>()
            .died
            .iter()
            .any(|x| x.entity == me && x.killer == Some(wolf))
    );
    assert!(
        call_api(&mut app.world, "rpg.wake", json!({})).is_err(),
        "no waking from death"
    );

    // Hard: kill one of the gang, and the gang kills you.
    let mut app = self::app();
    let me = hero(&mut app);
    app.world
        .get_resource_or_insert_with(CombatDifficulty::default)
        .tier = DifficultyTier::Hard;
    let a = person(&mut app, "Cutter", "bandit", "bandits");
    let b = person(&mut app, "Brannoc", "bandit", "bandits");
    blow(&mut app, Some(me), a, 50.0);
    app.update();
    app.world.write_message(Died {
        entity: a,
        killer: Some(me),
        cause: DamageKind::Slash,
        point: DVec3::ZERO,
    });
    app.update();
    beat_down(&mut app, Some(b), me);
    let d = down(&app, me).unwrap();
    assert_eq!(
        (d.kind, d.outcome),
        (FoeKind::Gang, Outcome::Death),
        "{d:?}"
    );
}

#[test]
fn fights_end_and_the_story_can_knock_you_out() {
    let mut app = app();
    let me = hero(&mut app);
    let brawler = person(&mut app, "Tam Holm", "villager", "folk");
    blow(&mut app, Some(brawler), me, 3.0);
    app.update();
    assert!(engine_rpg::defeat::in_fight(&app.world, me));
    assert_eq!(facts(&mut app)["in_fight"], 1);
    // Fifteen quiet seconds end it.
    for _ in 0..(16 * 60) {
        app.update();
    }
    assert!(!engine_rpg::defeat::in_fight(&app.world, me));

    // A folk brawl: beaten, where you fell.
    beat_down(&mut app, Some(brawler), me);
    assert_eq!(down(&app, me).unwrap().outcome, Outcome::Beaten);
    call_api(&mut app.world, "rpg.wake", json!({})).unwrap();
    engine_rpg::defeat::stand(&mut app.world, me);

    // The story: knocked out by name, the outcome forced.
    let out = call_api(
        &mut app.world,
        "rpg.down",
        json!({"by": "Tam Holm", "outcome": "spared"}),
    )
    .unwrap();
    assert_eq!(out["outcome"], "spared");
    assert!(app.world.get::<Vitals>(me).unwrap().down);
    call_api(&mut app.world, "rpg.wake", json!({})).unwrap();
    // A life paid for spares you from an assassin once.
    call_api(&mut app.world, "rpg.pay_life", json!({"count": 1})).unwrap();
    engine_rpg::defeat::stand(&mut app.world, me);
    let writ = person(&mut app, "A Last Writ blade", "last_writ", "assassins");
    beat_down(&mut app, Some(writ), me);
    assert_eq!(down(&app, me).unwrap().outcome, Outcome::Spared);
    assert_eq!(app.world.get::<Defeats>(me).unwrap().paid_lives, 0);
    let diff = call_api(
        &mut app.world,
        "rpg.difficulty",
        json!({"tier": "very hard", "one_life": true}),
    )
    .unwrap();
    assert_eq!(diff["tier"], "very_hard");
    assert_eq!(diff["one_life"], true);
    assert_eq!(facts(&mut app)["difficulty"], 3);
}
