//! Reputation in a running world: a theft the victim felt and the stable hands saw, the word
//! going round the inn, the trader who then asks more and at last won't deal, the fine paid,
//! a killing after a blow, a rescue that makes you known, and the Tangle's ranks.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::reputation::{Dealing, Evidence, Regions, Tier};
use engine_rpg::*;
use engine_world::{DamageKind, Died, Interactor, StoryEvent, WorldPlugin};
use serde_json::{Value, json};

#[derive(Resource, Default)]
struct Seen {
    events: Vec<RpgEvent>,
    story: Vec<StoryEvent>,
}

fn collect(
    mut ev: MessageReader<RpgEvent>,
    mut story: MessageReader<StoryEvent>,
    mut seen: ResMut<Seen>,
) {
    seen.events.extend(ev.read().cloned());
    seen.story.extend(story.read().cloned());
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
    for (place, region, name) in [
        ("farm", "the Valley", "the Ostrow farm"),
        ("westend", "the Valley", "the West End"),
        ("halfbell", "the Bell Road", "Halfbell"),
    ] {
        regions.of_place.insert(place.into(), region.into());
        regions.names.insert(place.into(), name.into());
    }
    regions.here = "the Bell Road".into();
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

fn person(app: &mut App, name: &str, faction: &str, outlook: &str, home: &str) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            Opinion::new(faction, outlook, home),
        ))
        .id()
}

fn say(app: &mut App, kind: &str, me: Entity, to: Option<Entity>, item: &str, place: &str) {
    app.world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(me),
        target: to,
        item: item.into(),
        place: place.into(),
        amount: 0.0,
    });
}

fn settle(app: &mut App) {
    for _ in 0..3 {
        app.update();
    }
}

fn opinion(app: &mut App, of: Entity) -> Value {
    call_api(&mut app.world, "rpg.opinion", json!({"of": of.to_bits()})).unwrap()
}

fn standing(rep: &Value, group: &str, key: &str) -> Value {
    rep[group]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == key)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn a_theft_seen_at_halfbell_goes_round_and_the_trader_asks_more_then_turns_you_away() {
    let mut app = app();
    let me = hero(&mut app);
    let hob = person(&mut app, "Hob Garrow", "villager", "folk", "halfbell.bunks");
    let pim = person(&mut app, "Pim", "villager", "folk", "halfbell.bunks");
    let imke = person(
        &mut app,
        "Imke Dunmore",
        "villager",
        "folk",
        "halfbell.bunks",
    );
    let farmer = person(&mut app, "Ostrow", "villager", "folk", "farm");
    app.world.entity_mut(imke).insert(Merchant {
        stock: vec![Stack::new("ration", 5)],
        chits: 500,
        ..Default::default()
    });
    let (buy0, _) = engine_rpg::api::prices(&app.world, me, 100);

    // The Valley hand starts known at home, unknown on the Bell Road.
    let rep = call_api(&mut app.world, "rpg.reputation", json!({})).unwrap();
    assert_eq!(standing(&rep, "regions", "the Valley")["tier"], "Known");
    assert_eq!(rep["infamy_level"], "none");

    // A hand in Hob's pocket, felt (the rules' crime, then the NPC AI's witness words).
    say(&mut app, "crime", me, Some(hob), "item.chit", "");
    say(
        &mut app,
        "witnessed",
        me,
        Some(hob),
        "theft",
        "halfbell.yard",
    );
    say(
        &mut app,
        "witnessed",
        me,
        Some(pim),
        "theft",
        "halfbell.yard",
    );
    settle(&mut app);
    let rep = call_api(&mut app.world, "rpg.reputation", json!({})).unwrap();
    let deed = &rep["deeds"][0];
    assert_eq!(deed["kind"], "theft");
    assert_eq!(deed["text"], "Caught stealing from Hob Garrow at Halfbell");
    assert_eq!(deed["seen_by"], 2);
    let road = standing(&rep, "regions", "the Bell Road");
    assert_eq!(road["tier"], "Distrusted", "{road}");
    assert_eq!(rep["infamy_level"], "a little");
    // The one it was done to thinks worse of you than one who only saw.
    let hob_op = opinion(&mut app, hob);
    let pim_op = opinion(&mut app, pim);
    assert!(
        hob_op["points"].as_f64() < pim_op["points"].as_f64(),
        "{hob_op} {pim_op}"
    );
    assert_eq!(hob_op["tier"], "Distrusted");
    // Minds read it as the engine's Regard.
    let regard = *app.world.get::<engine_world::Regard>(hob).unwrap();
    assert_eq!(regard.of, me);
    assert_eq!(regard.tier, engine_world::RegardTier::Distrusted);
    assert!(regard.tier.ill() && !regard.fears);
    // The ones who saw it are told of as they turn.
    let seen = app.world.resource::<Seen>();
    assert!(
        seen.events.iter().any(
            |e| matches!(e, RpgEvent::Regard { name, tier, rose: false, .. }
            if name == "Hob Garrow" && tier == "distrusts you")
        ),
        "{:?}",
        seen.events
    );
    assert!(
        seen.events
            .iter()
            .any(|e| matches!(e, RpgEvent::Fame { kind, rose: true, .. } if kind == "infamy"))
    );
    // Back home nobody has heard.
    assert_eq!(opinion(&mut app, farmer)["tier"], "Known");

    // Word goes round the inn: the region's standing falls to Distrusted, and Imke, told,
    // asks more.
    for _ in 0..4 {
        say(&mut app, "word", me, Some(imke), "theft", "");
    }
    say(&mut app, "report", me, Some(imke), "theft", "halfbell.yard");
    settle(&mut app);
    let rep = call_api(&mut app.world, "rpg.reputation", json!({})).unwrap();
    assert_eq!(rep["deeds"][0]["told_to"], 1, "told once, however often");
    let traded = call_api(
        &mut app.world,
        "rpg.trade",
        json!({"merchant": imke.to_bits()}),
    )
    .unwrap();
    assert_eq!(traded["ok"], true, "{traded}");
    assert_eq!(app.world.get::<Dealing>(me), Some(&Dealing(imke)));
    let imke_op = opinion(&mut app, imke);
    assert_eq!(imke_op["tier"], "Distrusted", "{imke_op}");
    let (buy1, _) = engine_rpg::api::prices(&app.world, me, 100);
    assert!(buy1 > buy0, "{buy0} -> {buy1}");

    // More of it, seen by all three: Imke won't deal.
    for _ in 0..3 {
        let now = engine_rpg::reputation::game_hours(&app.world);
        // An hour on: each is a theft of its own.
        app.world
            .get_mut::<Reputation>(me)
            .unwrap()
            .deeds
            .iter_mut()
            .for_each(|d| d.at_h = now - 1.0);
        say(
            &mut app,
            "witnessed",
            me,
            Some(imke),
            "theft",
            "halfbell.common",
        );
        say(
            &mut app,
            "witnessed",
            me,
            Some(pim),
            "theft",
            "halfbell.common",
        );
        say(
            &mut app,
            "witnessed",
            me,
            Some(hob),
            "theft",
            "halfbell.common",
        );
        settle(&mut app);
    }
    let refused = call_api(
        &mut app.world,
        "rpg.buy",
        json!({"merchant": imke.to_bits(), "item": "ration"}),
    )
    .unwrap();
    assert_eq!(refused["ok"], false, "{}", opinion(&mut app, imke));
    settle(&mut app);
    assert!(
        app.world
            .resource::<Seen>()
            .events
            .iter()
            .any(|e| matches!(e, RpgEvent::Refused { name, .. } if name == "Imke Dunmore"))
    );
    let rep = call_api(&mut app.world, "rpg.reputation", json!({})).unwrap();
    let before = standing(&rep, "regions", "the Bell Road")["points"]
        .as_f64()
        .unwrap();
    assert!(app.world.resource::<Seen>().events.iter().any(
        |e| matches!(e, RpgEvent::Standing { key, tier, rose: false, .. }
                if key == "the Bell Road" && tier == "Hated")
    ));

    // The fine paid: the crimes there count half.
    // (The bounties name the region.)
    say(&mut app, "settled", me, None, "paid", "the Bell Road");
    settle(&mut app);
    let rep = call_api(&mut app.world, "rpg.reputation", json!({})).unwrap();
    let after = standing(&rep, "regions", "the Bell Road")["points"]
        .as_f64()
        .unwrap();
    assert!(after > before, "{before} -> {after}");
    assert!(rep["deeds"][0]["answered"].as_bool().unwrap());
}

#[test]
fn a_blow_people_saw_becomes_a_murder_when_they_die_and_an_outlaw_slain_is_known() {
    let mut app = app();
    let me = hero(&mut app);
    let ewan = person(&mut app, "Ewan", "villager", "folk", "halfbell.bunks");
    let grete = person(&mut app, "Grete", "villager", "folk", "halfbell.bunks");
    let sorrel = person(&mut app, "Old Sorrel", "bandit", "bandits", "mill");
    say(&mut app, "crime", me, Some(ewan), "assault", "");
    say(
        &mut app,
        "witnessed",
        me,
        Some(grete),
        "assault",
        "halfbell.yard",
    );
    settle(&mut app);
    app.world.write_message(Died {
        entity: ewan,
        killer: Some(me),
        cause: DamageKind::default(),
        point: DVec3::ZERO,
    });
    app.world.write_message(Died {
        entity: sorrel,
        killer: Some(me),
        cause: DamageKind::default(),
        point: DVec3::ZERO,
    });
    settle(&mut app);
    let rep = app.world.get::<Reputation>(me).unwrap().clone();
    let murder = rep.deeds.iter().find(|d| d.kind == "murder").unwrap();
    assert_eq!(murder.to, "Ewan");
    assert_eq!(murder.text, "Killed Ewan at Halfbell");
    let slay = rep.deeds.iter().find(|d| d.kind == "slay").unwrap();
    assert!(slay.public);
    // Grete saw the blow; she thinks of it as the killing it was.
    let g = opinion(&mut app, grete);
    assert!(
        g["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["why"] == "Killed Ewan at Halfbell (saw it)"),
        "{g}"
    );
    // The town's own word of it (the NPC AI's `murder`) changes nothing more; Grete names you
    // to the watch at the body, and the watchman, told, counts it as the murder it was.
    let harl = person(&mut app, "Harl", "village_watch", "watch", "halfbell.yard");
    say(&mut app, "murder", me, Some(ewan), "murder", "");
    say(&mut app, "named", me, Some(harl), "murder", "npc.grete");
    settle(&mut app);
    let rep = app.world.get::<Reputation>(me).unwrap().clone();
    assert_eq!(rep.deeds.iter().filter(|d| d.kind == "murder").count(), 1);
    assert_eq!(
        rep.deeds
            .iter()
            .find(|d| d.kind == "murder")
            .unwrap()
            .told_to,
        1
    );
    let h = opinion(&mut app, harl);
    assert_eq!(h["tier"], "Hated", "{h}");
    let regard = app.world.get::<engine_world::Regard>(harl).unwrap();
    assert!(regard.fears && regard.tier == engine_world::RegardTier::Hated);
    // The bandits think less of you; nobody saw anything of the slaying but the dead.
    let rep = call_api(&mut app.world, "rpg.reputation", json!({})).unwrap();
    assert!(rep["fame"].as_f64().unwrap() > 0.0);
    assert!(rep["infamy"].as_f64().unwrap() > 0.0);
}

#[test]
fn a_rescue_makes_you_known_and_the_tangle_takes_you_in_and_raises_you() {
    let mut app = app();
    let _me = hero(&mut app);
    let r = call_api(
        &mut app.world,
        "rpg.deed",
        json!({"kind": "rescue", "text": "Brought the Halfbell carter home", "to": "Ewan"}),
    )
    .unwrap();
    assert_eq!(r["ok"], true);
    settle(&mut app);
    let rep = call_api(&mut app.world, "rpg.reputation", json!({})).unwrap();
    let road = standing(&rep, "regions", "the Bell Road");
    assert_eq!(road["tier"], "Respected", "{road}");
    assert_eq!(rep["fame_level"], "some");
    let facts = call_api(&mut app.world, "rpg.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["fame"], 2, "{facts}");
    assert_eq!(facts["tier_bell_road"], Tier::Respected.index());

    // The Tangle: joined at the bottom, promoted only with standing (or a quest's force).
    let joined = call_api(
        &mut app.world,
        "rpg.join",
        json!({"faction": "thieves_guild"}),
    )
    .unwrap();
    assert_eq!(joined["rank"], "Outside Hand");
    let early = call_api(
        &mut app.world,
        "rpg.promote",
        json!({"faction": "thieves_guild"}),
    )
    .unwrap();
    assert_eq!(early["ok"], false, "{early}");
    call_api(
        &mut app.world,
        "rpg.standing",
        json!({"key": "thieves_guild", "add": 20}),
    )
    .unwrap();
    let up = call_api(
        &mut app.world,
        "rpg.promote",
        json!({"faction": "thieves_guild"}),
    )
    .unwrap();
    assert_eq!(up["rank"], "Thread");
    settle(&mut app);
    let facts = call_api(&mut app.world, "rpg.facts", json!({})).unwrap()["facts"].clone();
    assert_eq!(facts["rank_thieves_guild"], 2);
    let seen = app.world.resource::<Seen>();
    assert!(
        seen.events
            .iter()
            .any(|e| matches!(e, RpgEvent::Rank { rank, .. } if rank == "Thread"))
    );
    assert!(
        seen.story
            .iter()
            .any(|s| s.kind == "rank" && s.item == "faction.thieves_guild")
    );
    // A fellow of the Tangle likes you for it, and a fence of theirs gives better prices.
    let fence = person(&mut app, "Nettle", "thieves_guild", "thieves", "halfbell");
    let n = opinion(&mut app, fence);
    assert!(n["points"].as_f64().unwrap() >= 30.0, "{n}");
    assert_eq!(n["tier"], "Respected");
    let _ = Evidence::Saw;
}
