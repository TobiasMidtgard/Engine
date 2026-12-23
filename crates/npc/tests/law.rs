//! Villagers and the law in a small town (`engine_npc::law`): someone walking into a house is
//! told to get out by those who live there, and is watched off the doorstep when they go; one
//! who stays is told again and then the hue and cry is raised. A theft nobody sees is no crime;
//! one seen in the market has the witnesses shouting, the watchman coming to stop the thief,
//! the grown folk closing in round them and the children keeping well back. With the watchman
//! out of earshot a witness runs to fetch him. A thief who gets out of everyone's sight gets
//! away, a blow struck at a villager is an assault, and once the game has settled with the
//! culprit everyone goes back to their day.

mod town;

use engine_core::prelude::*;
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_npc::law::{self, HueRole, KEEP_M, LOSE_S, RING_M, TALK_M};
use engine_npc::trades::MARKET_DAY;
use engine_npc::*;
use engine_world::{DamageEvent, DamageKind, StoryEvent};
use town::*;

fn hue_of(app: &App, e: Entity) -> Option<law::Hue> {
    app.world.get::<ResidentState>(e)?.hue
}

fn theft(app: &mut App, thief: Entity) {
    app.world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(thief),
        item: "item.bolt_of_cloth".into(),
        amount: 1.0,
        ..Default::default()
    });
}

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

#[test]
fn someone_in_a_house_is_told_to_get_out_and_watched_off_the_doorstep() {
    // Noon: the smith and his wife are at their table.
    let (mut app, people, player) = settled_town(0, 12.5, POST);
    let (smith, wife) = (who(&people, "smith"), who(&people, "wife"));
    // In at their door and a step into the room.
    put(&mut app, player, DVec3::new(-20.0, 0.05, 1.5));
    seconds(&mut app, 5.0);
    let warned = told(&app, "trespass");
    eprintln!("told: {warned:?}");
    assert!(!warned.is_empty(), "nobody told the trespasser to go");
    let teller = warned[0].target.unwrap();
    assert!(teller == smith || teller == wife);
    assert_eq!(warned[0].actor, Some(player));
    assert_eq!(warned[0].amount, 1.0);
    assert_eq!(warned[0].place, "town.ward");
    let d = flat(pos(&app, teller), pos(&app, player));
    eprintln!("the teller stands {d:.2} m from the trespasser");
    assert!(d <= TALK_M + 0.6, "told from {d:.2} m");
    // Out they go: watched off, then back to the day.
    put(&mut app, player, DVec3::new(-20.0, 0.05, 9.0));
    seconds(&mut app, 2.0);
    assert_eq!(told(&app, "left").len(), 1);
    assert!(
        told(&app, "hue").is_empty(),
        "a trespasser who went was chased"
    );
    seconds(&mut app, law::LEFT_WATCH_S + 4.0);
    for e in [smith, wife] {
        assert!(hue_of(&app, e).is_none());
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_ne!(st.activity, Activity::Hue);
    }
    // The open houses are open: the inn of an evening, the bakery while it is kept.
    let n = told(&app, "trespass").len();
    put(&mut app, player, DVec3::new(19.0, 0.05, 1.0));
    seconds(&mut app, 4.0);
    assert_eq!(
        told(&app, "trespass").len(),
        n,
        "the baker turned out a customer"
    );
}

#[test]
fn a_free_camera_carrying_the_focus_through_a_house_is_nobody() {
    // The editor's camera in play mode: it streams the world round it but has no body.
    let (mut app, _, player) = settled_town(0, 12.5, POST);
    app.world
        .entity_mut(player)
        .insert(engine_render::Camera::perspective(60.0));
    put(&mut app, player, DVec3::new(-20.0, 0.05, 1.5));
    seconds(&mut app, 8.0);
    assert!(
        told(&app, "trespass").is_empty(),
        "the camera told to get out"
    );
    assert!(told(&app, "hue").is_empty());
}

#[test]
fn one_who_stays_is_told_twice_then_the_hue_is_raised_and_the_watch_comes() {
    let (mut app, people, player) = settled_town(0, 12.5, POST);
    let watchman = who(&people, "watchman");
    put(&mut app, player, DVec3::new(-20.0, 0.05, 1.5));
    seconds(&mut app, 4.0 + 2.0 * law::WARN_S);
    let warned = told(&app, "trespass");
    let hue = told(&app, "hue");
    eprintln!(
        "warnings {:?}, hue {:?}",
        warned.iter().map(|e| e.amount).collect::<Vec<_>>(),
        hue
    );
    assert!(warned.iter().any(|e| e.amount == 2.0), "not told twice");
    assert_eq!(hue.len(), 1, "the hue was not raised");
    assert_eq!(hue[0].item, "trespass");
    seconds(&mut app, 25.0);
    let accost = told(&app, "accost");
    eprintln!(
        "accost {accost:?}; the watchman {:.1} m from the trespasser",
        flat(pos(&app, watchman), pos(&app, player))
    );
    assert_eq!(accost.len(), 1, "the watch never came");
    assert_eq!(accost[0].target, Some(watchman));
    assert!(flat(pos(&app, watchman), pos(&app, player)) <= TALK_M + 0.8);
}

#[test]
fn a_theft_nobody_sees_is_no_crime() {
    // Three in the morning: the town asleep but for the baker at his oven.
    let (mut app, people, player) = settled_town(0, 3.0, POST);
    put(&mut app, player, DVec3::new(0.5, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 5.0);
    assert!(
        told(&app, "witnessed").is_empty(),
        "{:?}",
        told(&app, "witnessed")
    );
    assert!(told(&app, "hue").is_empty());
    assert!(people.iter().all(|&e| hue_of(&app, e).is_none()));
}

#[test]
fn a_theft_seen_at_market_has_the_town_shout_close_in_and_the_watch_stop_the_thief() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    // At the cloth stall, among the market folk.
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 1.0);
    let seen: Vec<Entity> = told(&app, "witnessed")
        .iter()
        .filter_map(|e| e.target)
        .collect();
    eprintln!("witnesses: {}", seen.len());
    assert!(seen.len() >= 2, "{seen:?}");
    assert_eq!(told(&app, "hue").len(), 1);
    let barks = app.world.resource::<bark::Barks>();
    assert!(
        barks
            .said
            .iter()
            .any(|b| b.line == bark::BarkLine::HueAndCry),
        "nobody shouted"
    );
    seconds(&mut app, 20.0);
    let watchman = who(&people, "watchman");
    assert_eq!(told(&app, "accost").len(), 1, "the watch never came");
    assert!(flat(pos(&app, watchman), pos(&app, player)) <= TALK_M + 0.8);
    // The grown folk round the thief, the girl well back.
    let thief = pos(&app, player);
    let mut ring = 0;
    for &e in &people {
        let Some(h) = hue_of(&app, e) else { continue };
        let d = flat(pos(&app, e), thief);
        eprintln!(
            "{}: {:?} {d:.1} m",
            app.world.get::<Resident>(e).unwrap().id,
            h.role
        );
        match h.role {
            HueRole::Chase => {
                assert!(d <= RING_M[1] + 0.8, "a chaser {d:.1} m off");
                ring += 1;
            }
            HueRole::Keep => assert!(d >= KEEP_M[0] - 1.0, "a child {d:.1} m off"),
            _ => {}
        }
    }
    assert!(ring >= 2, "nobody closed in");
    let girl = who(&people, "girl");
    assert_eq!(hue_of(&app, girl).map(|h| h.role), Some(HueRole::Keep));
    // The game settles: everyone back to their day.
    app.world.write_message(StoryEvent {
        kind: "settled".into(),
        actor: Some(player),
        ..Default::default()
    });
    seconds(&mut app, 1.0);
    assert!(people.iter().all(|&e| hue_of(&app, e).is_none()));
    assert!(app.world.resource::<law::Crimes>().hues.is_empty());
}

#[test]
fn an_impostor_in_the_watchs_colours_is_cried_as_one_and_stopped_for_it() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    // The story charges it when someone sees through the watch coat.
    app.world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(player),
        item: "impersonation".into(),
        ..Default::default()
    });
    let mut cried = false;
    let mut thief = false;
    for _ in 0..60 {
        app.update();
        for b in &app.world.resource::<bark::Barks>().said {
            cried |= b.line == bark::BarkLine::NoWatchman;
            thief |= b.line == bark::BarkLine::HueAndCry;
        }
    }
    assert!(cried, "nobody cried the impostor");
    assert!(!thief, "nobody cries an impostor a thief");
    let hue = told(&app, "hue");
    assert_eq!(hue.len(), 1);
    assert_eq!(hue[0].item, "impersonation", "the hue is for what it is");
    seconds(&mut app, 20.0);
    let accost = told(&app, "accost");
    assert_eq!(accost.len(), 1, "the watch never came");
    assert_eq!(accost[0].item, "impersonation");
    let watchman = who(&people, "watchman");
    assert!(flat(pos(&app, watchman), pos(&app, player)) <= TALK_M + 0.8);
}

#[test]
fn with_the_watch_out_of_earshot_a_witness_runs_to_fetch_him() {
    // The watchman's post far down the lane.
    let post = DVec3::new(-75.0, 0.0, 9.0);
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, post);
    let watchman = who(&people, "watchman");
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 2.0);
    let runner = people
        .iter()
        .find(|&&e| matches!(hue_of(&app, e).map(|h| h.role), Some(HueRole::Fetch(_))))
        .copied();
    assert!(runner.is_some(), "nobody ran for the watch");
    seconds(&mut app, 40.0);
    let report = told(&app, "report");
    eprintln!("report {report:?}");
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].target, Some(watchman));
    seconds(&mut app, 40.0);
    let accost = told(&app, "accost");
    assert_eq!(accost.len(), 1, "the watchman fetched never came");
    let _ = runner;
}

#[test]
fn a_thief_who_gets_out_of_sight_gets_away() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 1.0);
    assert!(!told(&app, "witnessed").is_empty());
    // Gone over the hill.
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    seconds(&mut app, LOSE_S + 3.0);
    assert_eq!(told(&app, "lost").len(), 1);
    assert!(people.iter().all(|&e| hue_of(&app, e).is_none()));
    assert!(app.world.resource::<law::Crimes>().hues.is_empty());
}

#[test]
fn a_blow_at_a_villager_is_an_assault() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let wife = who(&people, "wife");
    let at = pos(&app, wife);
    put(&mut app, player, at + DVec3::new(1.0, 0.0, 0.0));
    seconds(&mut app, 0.5);
    app.world.write_message(DamageEvent {
        target: wife,
        amount: 4.0,
        kind: DamageKind::Blunt,
        point: at + DVec3::Y,
        impulse: Vec3::ZERO,
        source: Some(player),
    });
    seconds(&mut app, 1.0);
    let seen = told(&app, "witnessed");
    assert!(!seen.is_empty());
    assert!(
        seen.iter()
            .all(|e| e.item == "assault" && e.actor == Some(player))
    );
}

#[test]
fn a_thief_who_resists_the_watch_is_fought_and_the_town_closes_in_to_grab_them() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    // His body, which can fight.
    app.world.entity_mut(watchman).insert((
        Npc {
            active: false,
            ..Default::default()
        },
        NpcWeapon::fists(),
    ));
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 20.0);
    assert_eq!(told(&app, "accost").len(), 1, "the watch never came");
    app.world.write_message(StoryEvent {
        kind: "resisted".into(),
        actor: Some(player),
        target: Some(watchman),
        ..Default::default()
    });
    seconds(&mut app, 0.5);
    assert!(
        app.world.get::<Npc>(watchman).unwrap().active,
        "he doesn't fight"
    );
    assert_eq!(
        app.world.get::<NpcBrain>(watchman).unwrap().order,
        Some(NpcOrder::Attack {
            target: player.to_bits()
        })
    );
    seconds(&mut app, 6.0);
    let thief = pos(&app, player);
    let mut grab = 0;
    for &e in &people {
        if hue_of(&app, e).is_some_and(|h| h.role == HueRole::Chase) {
            let d = flat(pos(&app, e), thief);
            eprintln!("{}: {d:.1} m", app.world.get::<Resident>(e).unwrap().id);
            if d <= law::GRAB_M + 0.7 {
                grab += 1;
            }
        }
    }
    assert!(grab >= 2, "nobody closed in to grab");
    // Settled: he stands down.
    app.world.write_message(StoryEvent {
        kind: "settled".into(),
        actor: Some(player),
        ..Default::default()
    });
    seconds(&mut app, 1.0);
    assert!(!app.world.get::<Npc>(watchman).unwrap().active);
    assert_eq!(app.world.get::<NpcBrain>(watchman).unwrap().order, None);
}

#[test]
fn a_watchman_knows_one_who_is_wanted_here_on_sight() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    app.world.write_message(StoryEvent {
        kind: "wanted".into(),
        actor: Some(player),
        item: "theft".into(),
        place: "town".into(),
        ..Default::default()
    });
    seconds(&mut app, 0.5);
    let k = app
        .world
        .resource::<word::Word>()
        .knows(watchman, player)
        .copied();
    assert_eq!(k.map(|k| k.crime), Some(law::Crime::Theft));
    // Nobody else was told.
    assert_eq!(app.world.resource::<word::Word>().count(player), 1);
    let at = pos(&app, watchman);
    let face = (app.world.get::<Transform>(watchman).unwrap().rotation * Vec3::NEG_Z).as_dvec3();
    put(&mut app, player, at + face * 9.0 + DVec3::Y * 0.05);
    seconds(&mut app, 12.0);
    assert_eq!(told(&app, "recognised").len(), 1);
    assert_eq!(told(&app, "accost").len(), 1, "he never stopped them");
}

#[test]
fn the_watch_stops_a_thief_who_keeps_stepping_off_a_little() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    let mut at = DVec3::new(1.0, 0.05, 13.0);
    put(&mut app, player, at);
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    // Each time he comes near, a short step on (under a stride's re-aim), away from him.
    let mut stepped = 0;
    for _ in 0..(60 * 60) {
        put(&mut app, player, at);
        app.update();
        if !told(&app, "accost").is_empty() {
            break;
        }
        let w = pos(&app, watchman);
        if stepped < 3 && flat(w, at) < 2.6 {
            let away = DVec3::new(at.x - w.x, 0.0, at.z - w.z).normalize_or_zero();
            at += away * 1.3;
            stepped += 1;
        }
    }
    eprintln!(
        "stepped {stepped}, watchman {:.1} m off",
        flat(pos(&app, watchman), at)
    );
    assert_eq!(stepped, 3);
    assert_eq!(
        told(&app, "accost").len(),
        1,
        "he stopped short and never spoke"
    );
}

/// Who saw a theft by `player` standing at `at`, with `lux` on them (`None`: not measured).
fn witnesses_of_theft(lux: Option<f32>, at: DVec3) -> (Vec<Entity>, Vec<f64>) {
    let (mut app, _, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    if let Some(lux) = lux {
        app.world
            .entity_mut(player)
            .insert(engine_world::LightOnBody { lux });
    }
    put(&mut app, player, at);
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 0.5);
    let w: Vec<Entity> = told(&app, "witnessed")
        .iter()
        .filter_map(|e| e.target)
        .collect();
    let d = w.iter().map(|&e| flat(pos(&app, e), at)).collect();
    (w, d)
}

#[test]
fn a_thief_in_the_dark_is_seen_only_close_by_and_one_under_a_lamp_from_afar() {
    // In among the market-day crowd before the cloth stall.
    let at = DVec3::new(2.0, 0.05, 14.0);
    let (sky, _) = witnesses_of_theft(None, at);
    let (lamp, _) = witnesses_of_theft(Some(60.0), at);
    let (dark, near) = witnesses_of_theft(Some(0.02), at);
    eprintln!(
        "witnesses: sky {}, lamp {}, dark {} at {near:.1?} m",
        sky.len(),
        lamp.len(),
        dark.len()
    );
    assert!(lamp.len() >= 2);
    assert_eq!(lamp.len(), sky.len(), "a lamp-lit thief is seen as by day");
    assert!(dark.len() < lamp.len(), "the dark hid nothing");
    assert!(near.iter().all(|&d| d <= law::NEAR_M + 0.6), "{near:?}");
}

#[test]
fn one_whose_purse_is_picked_feels_it_and_raises_the_hue_in_the_dark() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let priest = who(&people, "priest");
    // Behind him at his altar, out of reach of his eyes and in the dark.
    let p = pos(&app, priest);
    put(&mut app, player, p + DVec3::new(0.0, 0.05, 3.6));
    app.world
        .entity_mut(player)
        .insert(engine_world::LightOnBody { lux: 0.02 });
    seconds(&mut app, 1.0);
    app.world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(player),
        target: Some(priest),
        item: "item.purse".into(),
        ..Default::default()
    });
    seconds(&mut app, 0.5);
    let w = told(&app, "witnessed");
    assert!(w.iter().any(|e| e.target == Some(priest)), "{w:?}");
    assert!(hue_of(&app, priest).is_some(), "he never turned");
}

#[test]
fn a_thief_who_takes_sanctuary_is_waited_for_at_the_church_door() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    put(&mut app, player, DVec3::new(1.0, 0.05, 13.0));
    seconds(&mut app, 1.0);
    theft(&mut app, player);
    seconds(&mut app, 20.0);
    assert_eq!(told(&app, "accost").len(), 1, "the watch never came");
    // Into the chapel (its door at x -32 on the lane side, z 4).
    put(&mut app, player, DVec3::new(-32.0, 0.05, 0.0));
    seconds(&mut app, 3.0);
    let s = told(&app, "sanctuary");
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].actor, Some(player));
    assert_eq!(s[0].place, "town.chapel");
    seconds(&mut app, law::LOSE_S + 10.0);
    assert!(told(&app, "lost").is_empty(), "they gave up on him");
    let w = pos(&app, watchman);
    eprintln!("the watchman waits at {w:.1}");
    assert!(
        flat(w, DVec3::new(-32.0, 0.0, 5.6)) < 1.2,
        "not at the door"
    );
    let mut outside = 0;
    for &e in &people {
        if hue_of(&app, e).is_some_and(|h| h.role == HueRole::Chase) {
            let p = pos(&app, e);
            assert!(p.z > 4.0, "a chaser went in after him");
            if flat(p, DVec3::new(-32.0, 0.0, 4.0)) < 8.0 {
                outside += 1;
            }
        }
    }
    eprintln!("{outside} wait round the door");
    assert!(outside >= 1);
    // Out again: stopped again.
    put(&mut app, player, DVec3::new(-32.0, 0.05, 7.0));
    seconds(&mut app, 4.0);
    assert_eq!(told(&app, "accost").len(), 2, "not stopped coming out");
}

#[test]
fn one_welcomed_in_is_let_be_till_the_welcome_runs_out() {
    let (mut app, people, player) = settled_town(0, 12.5, POST);
    let (smith, wife) = (who(&people, "smith"), who(&people, "wife"));
    // Asked in for a few minutes (the game's word) and a step into the room.
    app.world.write_message(StoryEvent {
        kind: "welcome".into(),
        target: Some(player),
        place: "town.ward".into(),
        amount: 0.05,
        ..Default::default()
    });
    put(&mut app, player, DVec3::new(-20.0, 0.05, 1.5));
    seconds(&mut app, 6.0);
    assert!(told(&app, "trespass").is_empty(), "a guest was told to go");
    for e in [smith, wife] {
        assert!(hue_of(&app, e).is_none());
    }
    // The time gone, the welcome with it.
    {
        let mut clock = app.world.resource_mut::<engine_world::GameClock>();
        clock.seconds += 200.0;
    }
    seconds(&mut app, 5.0);
    assert!(!told(&app, "trespass").is_empty(), "outstayed and not told");
    // Welcomed again while being told: the telling stops.
    app.world.write_message(StoryEvent {
        kind: "welcome".into(),
        target: Some(player),
        place: "town.ward".into(),
        ..Default::default()
    });
    seconds(&mut app, 1.0);
    let n = told(&app, "trespass").len();
    seconds(&mut app, law::WARN_S * 2.0 + 1.0);
    assert_eq!(
        told(&app, "trespass").len(),
        n,
        "told again after the welcome"
    );
    assert!(told(&app, "hue").is_empty());
    for e in [smith, wife] {
        assert!(hue_of(&app, e).is_none(), "still watching a guest");
    }
    // Sent away: told again.
    app.world.write_message(StoryEvent {
        kind: "unwelcome".into(),
        target: Some(player),
        ..Default::default()
    });
    seconds(&mut app, 5.0);
    assert!(told(&app, "trespass").len() > n, "sent away and not told");
}
