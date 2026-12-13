//! The party in a running world: a follower hired for days paid ahead, as many as Presence
//! allows; wages falling due and, unpaid, the follower going home; deeds seen near moving
//! approval and said once, deeds done far off unseen; NPC AI's parting let go; their pack.

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_core::time::TimeSource;
use engine_rpg::party::{self, Kind};
use engine_rpg::*;
use engine_world::{Interactor, StoryEvent, WorldPlugin};
use serde_json::json;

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
    app
}

fn at(x: f64) -> (Transform, GlobalTransform) {
    let t = Transform::from_translation(DVec3::new(x, 0.0, 0.0));
    (t, GlobalTransform::from(t))
}

fn hero(app: &mut App) -> Entity {
    let e = app
        .world
        .spawn((Name::new("Wren"), Interactor, at(0.0)))
        .id();
    call_api(
        &mut app.world,
        "rpg.new_character",
        json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "endurance"],
               "keepsake": "nothing"}),
    )
    .unwrap();
    app.update();
    app.world.get_mut::<Belongings>(e).unwrap().chits = 100;
    e
}

fn guard(app: &mut App, name: &str, key: &str, x: f64) -> Entity {
    app.world
        .spawn((
            Name::new(name.to_string()),
            at(x),
            Hireable {
                key: key.into(),
                kind: Kind::Follower,
                wage: 12,
                style: "tank".into(),
                likes: vec!["bandits".into(), "paid".into()],
                dislikes: vec!["theft".into(), "murder".into()],
            },
        ))
        .id()
}

fn steps(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

/// What the rules said since the last look.
fn events(app: &mut App) -> Vec<RpgEvent> {
    let mut seen = app.world.resource_mut::<Seen>();
    seen.story.clear();
    std::mem::take(&mut seen.events)
}

fn story(app: &mut App, kind: &str) -> Vec<StoryEvent> {
    let seen = app.world.resource::<Seen>();
    seen.story
        .iter()
        .filter(|s| s.kind == kind)
        .cloned()
        .collect()
}

fn member(app: &App, h: Entity) -> party::Member {
    app.world.get::<Party>(h).unwrap().members[0].clone()
}

fn steal(app: &mut App, h: Entity) {
    app.world.resource_mut::<RpgEvents>().push(RpgEvent::Stole {
        who: h,
        item: "bread".into(),
        count: 1,
        owner: "the baker".into(),
    });
}

#[test]
fn a_follower_comes_for_days_paid_ahead_and_presence_makes_room() {
    let mut app = app();
    let h = hero(&mut app);
    let vessa = guard(&mut app, "Vessa Thorn", "vessa", 2.0);
    let hob = guard(&mut app, "Hob Garrow", "hob", 3.0);

    let terms = call_api(
        &mut app.world,
        "rpg.hire_terms",
        json!({"who": vessa.to_bits()}),
    )
    .unwrap();
    assert_eq!(terms["wage"], 12);
    assert_eq!(terms["can"], true, "{terms}");

    call_api(
        &mut app.world,
        "rpg.recruit",
        json!({"who": vessa.to_bits(), "days": 2}),
    )
    .unwrap();
    steps(&mut app, 2);
    assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 76);
    let joins = story(&mut app, "companion_joins");
    assert_eq!(joins.len(), 1, "told to the story once");
    assert_eq!(joins[0].target, Some(vessa));
    let said = events(&mut app);
    assert!(
        said.iter()
            .any(|e| matches!(e, RpgEvent::Joined { member, days: 2, .. } if *member == vessa)),
        "{said:?}"
    );
    let m = member(&app, h);
    assert_eq!(m.key, "vessa");
    assert!(m.paid_until_h > 47.0, "two days ahead: {}", m.paid_until_h);

    let facts = call_api(&mut app.world, "rpg.facts", json!({})).unwrap();
    let f = &facts["facts"];
    assert_eq!(f["party_size"], 1, "{facts}");
    assert_eq!(f["in_party_vessa"], 1);
    assert_eq!(f["approval_tier_vessa"], "Neutral");
    assert_eq!(f["party_room"], 0);

    // One at Presence 4; two at 7.
    let r = call_api(&mut app.world, "rpg.recruit", json!({"who": hob.to_bits()}));
    assert!(r.is_err(), "no room: {r:?}");
    app.world.get_mut::<Attributes>(h).unwrap().presence = 7;
    call_api(&mut app.world, "rpg.recruit", json!({"who": hob.to_bits()})).unwrap();
    steps(&mut app, 2);
    assert_eq!(app.world.get::<Party>(h).unwrap().members.len(), 2);
    let r = call_api(&mut app.world, "rpg.recruit", json!({"who": hob.to_bits()}));
    assert!(r.is_err(), "already with you: {r:?}");
}

#[test]
fn wages_fall_due_and_unpaid_the_follower_goes_home() {
    let mut app = app();
    let h = hero(&mut app);
    let vessa = guard(&mut app, "Vessa Thorn", "vessa", 2.0);
    call_api(
        &mut app.world,
        "rpg.recruit",
        json!({"who": vessa.to_bits()}),
    )
    .unwrap();
    steps(&mut app, 2);
    events(&mut app);

    // The paid day runs out.
    app.world.get_mut::<Party>(h).unwrap().members[0].paid_until_h = -1.0;
    steps(&mut app, 150);
    let said = events(&mut app);
    assert_eq!(
        said.iter()
            .filter(|e| matches!(e, RpgEvent::WageDue { .. }))
            .count(),
        1,
        "said once: {said:?}"
    );
    assert!(member(&app, h).due_since_h.is_some());

    // Paid late: no thanks for it, but she stays.
    call_api(
        &mut app.world,
        "rpg.pay_wage",
        json!({"who": vessa.to_bits()}),
    )
    .unwrap();
    steps(&mut app, 2);
    let m = member(&app, h);
    assert!(m.due_since_h.is_none());
    assert_eq!(m.approval, 0, "late pay earns nothing");

    // Owed a day and more: she goes home.
    {
        let mut p = app.world.get_mut::<Party>(h).unwrap();
        p.members[0].paid_until_h = -30.0;
        p.members[0].due_since_h = Some(-30.0);
    }
    steps(&mut app, 150);
    assert!(app.world.get::<Party>(h).unwrap().members.is_empty());
    let said = events(&mut app);
    assert!(
        said.iter()
            .any(|e| matches!(e, RpgEvent::Parted { why, .. } if why == "unpaid")),
        "{said:?}"
    );
}

#[test]
fn a_theft_seen_is_minded_once_and_one_unseen_is_not() {
    let mut app = app();
    let h = hero(&mut app);
    let vessa = guard(&mut app, "Vessa Thorn", "vessa", 2.0);
    call_api(
        &mut app.world,
        "rpg.recruit",
        json!({"who": vessa.to_bits()}),
    )
    .unwrap();
    // Paid on time, she approves.
    call_api(
        &mut app.world,
        "rpg.pay_wage",
        json!({"who": vessa.to_bits()}),
    )
    .unwrap();
    steps(&mut app, 2);
    assert_eq!(member(&app, h).approval, party::LIKE);
    events(&mut app);

    steal(&mut app, h);
    steps(&mut app, 3);
    let m = member(&app, h);
    assert_eq!(m.approval, party::LIKE + party::DISLIKE);
    assert!(m.known.contains(&"theft".to_string()));
    let said = events(&mut app);
    let toast: Vec<_> = said
        .iter()
        .filter(|e| matches!(e, RpgEvent::Approval { .. }))
        .collect();
    assert_eq!(toast.len(), 1, "{said:?}");
    assert_eq!(
        toast[0].text(&RpgRecords::base()),
        "Vessa Thorn disapproves: theft"
    );

    // Far off, she doesn't see it.
    let far = at(party::SEE_M + 20.0);
    app.world.entity_mut(vessa).insert(far);
    steps(&mut app, 200);
    steal(&mut app, h);
    steps(&mut app, 3);
    assert_eq!(member(&app, h).approval, party::LIKE + party::DISLIKE);
}

#[test]
fn npc_ai_saying_they_left_lets_them_go_and_the_pack_changes_hands() {
    let mut app = app();
    let h = hero(&mut app);
    let vessa = guard(&mut app, "Vessa Thorn", "vessa", 2.0);
    call_api(
        &mut app.world,
        "rpg.recruit",
        json!({"who": vessa.to_bits()}),
    )
    .unwrap();
    steps(&mut app, 2);

    call_api(
        &mut app.world,
        "rpg.give",
        json!({"item": "bread", "count": 3}),
    )
    .unwrap();
    call_api(
        &mut app.world,
        "rpg.give_to",
        json!({"who": vessa.to_bits(), "item": "bread", "count": 2}),
    )
    .unwrap();
    assert_eq!(
        app.world.get::<Belongings>(vessa).unwrap().count("bread"),
        2
    );
    assert_eq!(app.world.get::<Belongings>(h).unwrap().count("bread"), 1);
    call_api(
        &mut app.world,
        "rpg.take_from",
        json!({"who": vessa.to_bits(), "item": "bread"}),
    )
    .unwrap();
    assert_eq!(app.world.get::<Belongings>(h).unwrap().count("bread"), 2);
    let j = call_api(&mut app.world, "rpg.party", json!({})).unwrap();
    assert_eq!(j["members"][0]["carry"][0]["item"], "bread", "{j}");

    app.world.write_message(StoryEvent {
        kind: "companion_leaves".into(),
        actor: Some(vessa),
        ..Default::default()
    });
    steps(&mut app, 3);
    assert!(app.world.get::<Party>(h).unwrap().members.is_empty());
    let said = events(&mut app);
    assert!(
        said.iter()
            .any(|e| matches!(e, RpgEvent::Parted { why, .. } if why == "left")),
        "{said:?}"
    );
}
