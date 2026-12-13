//! The town crier: at nine, noon and five the crier walks to the market cross, rings the bell,
//! calls "Oyez" and reads the town's news to the folk who gather in front; the evening cry
//! before market day tells of the market (`engine_npc::crier`).

mod town;

use std::collections::HashSet;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::crier::{CROSS_KIND, Criers};
use engine_npc::days::{Activity, Block, Resident, ResidentState, Schedule};
use engine_world::animation::AnimationParams;
use engine_world::{GameClock, SimulationFocus, SpotKind, StoryEvent, WeatherState};
use town::{app, flat, pos, seconds, spot, told, yard};

/// The market cross in the middle of the square, its steps facing south (+Z).
const CROSS: DVec3 = DVec3::new(0.0, 0.0, -2.0);

struct Square {
    app: App,
    crier: Entity,
    guard: Entity,
    folk: Vec<Entity>,
}

fn person(app: &mut App, id: &str, groups: &[&str], block: Block, at: DVec3) -> Entity {
    let mut r = Resident::new(
        id,
        Schedule {
            blocks: vec![block],
            week: 7,
        },
    );
    r.groups.extend(groups.iter().map(|g| g.to_string()));
    app.world
        .spawn((
            Transform::from_translation(at),
            r,
            AnimationParams::default(),
        ))
        .id()
}

/// The square at `hour` on `day`: the cross in the middle, the crier (if `with_crier`) at the
/// inn's corner, the watchman at his post, eight townsfolk idling round the edge.
fn square(day: u64, hour: f64, with_crier: bool, news: &[StoryEvent]) -> Square {
    let mut app = app();
    app.insert_resource(GameClock {
        timescale: 1.0,
        ..GameClock::at(day, hour)
    });
    app.world.resource_mut::<engine_npc::chat::Chats>().quiet = true;
    app.world
        .resource_mut::<engine_npc::market::Markets>()
        .quiet = true;
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 30.0)),
        SimulationFocus::default(),
    ));
    yard(
        &mut app,
        "square",
        DVec3::new(0.0, 1.5, 0.0),
        Vec3::new(16.0, 1.5, 12.0),
    );
    spot(
        &mut app,
        CROSS,
        SpotKind::Other(CROSS_KIND.into()),
        "",
        "square",
    );
    for k in 0..10 {
        spot(
            &mut app,
            DVec3::new(-13.0 + k as f64 * 2.9, 0.0, 10.0),
            SpotKind::Lean,
            "",
            "square",
        );
    }
    spot(
        &mut app,
        DVec3::new(13.0, 0.0, -9.0),
        SpotKind::Post,
        "npc.watchman",
        "square",
    );
    let idle = || {
        Block::new(0.0, 24.0, Activity::Wander)
            .in_room("square")
            .at([SpotKind::Lean])
    };
    let crier = if with_crier {
        person(
            &mut app,
            "npc.crier",
            &["trade.crier"],
            Block::new(0.0, 24.0, Activity::Wander).in_room("square"),
            DVec3::new(-13.0, 0.0, -10.0),
        )
    } else {
        Entity::PLACEHOLDER
    };
    let guard = person(
        &mut app,
        "npc.watchman",
        &["trade.guard"],
        Block::new(0.0, 24.0, Activity::Guard).in_room("square"),
        DVec3::new(13.0, 0.0, -9.0),
    );
    let folk = (0..8)
        .map(|k| {
            person(
                &mut app,
                &format!("npc.town{k}"),
                &["trade.labourer"],
                idle(),
                DVec3::new(-12.0 + k as f64 * 3.4, 0.0, 10.5),
            )
        })
        .collect();
    for ev in news {
        app.world.write_message(ev.clone());
    }
    Square {
        app,
        crier,
        guard,
        folk,
    }
}

fn wedding() -> StoryEvent {
    StoryEvent {
        kind: "wedded".into(),
        item: "npc.ann npc.tom".into(),
        ..Default::default()
    }
}

/// What happened over `s` seconds: the lines barked, the most of the crowd stood in front of
/// the crier facing them, whether the crier's bell pose was up while ringing.
struct Seen {
    lines: Vec<(Entity, BarkLine)>,
    crowd_most: usize,
    crier_there: bool,
    bell_up: bool,
    reading_up: bool,
}

fn watch(app: &mut App, crier: Entity, folk: &[Entity], s: f64) -> Seen {
    let mut seen = Seen {
        lines: Vec::new(),
        crowd_most: 0,
        crier_there: false,
        bell_up: false,
        reading_up: false,
    };
    let mut heard = HashSet::new();
    for _ in 0..(s * 4.0) as usize {
        seconds(app, 0.25);
        for b in &app.world.resource::<Barks>().said {
            if heard.insert((b.speaker, b.line.name(), (b.time * 100.0) as i64)) {
                seen.lines.push((b.speaker, b.line));
            }
        }
        let c = pos(app, crier);
        seen.crier_there |= flat(c, CROSS) < 1.2;
        let an = app.world.get::<AnimationParams>(crier).unwrap();
        seen.bell_up |= an.values.get("bell").copied().unwrap_or(0.0) > 0.5;
        seen.reading_up |= an.values.get("read").copied().unwrap_or(0.0) > 0.5;
        // In front (+Z of the cross), near, and facing the crier.
        let crowd = folk
            .iter()
            .filter(|&&e| {
                let p = pos(app, e);
                let st = app.world.get::<ResidentState>(e).unwrap();
                let fwd = app.world.get::<Transform>(e).unwrap().forward().as_dvec3();
                let to = (c - p).with_y(0.0).normalize_or_zero();
                st.activity == Activity::Hearken
                    && flat(p, c) < 7.5
                    && p.z > c.z + 1.0
                    && fwd.dot(to) > 0.6
            })
            .count();
        seen.crowd_most = seen.crowd_most.max(crowd);
    }
    seen
}

#[test]
fn at_nine_the_crier_rings_the_bell_at_the_cross_and_cries_the_news_to_a_crowd() {
    let Square {
        mut app,
        crier,
        guard,
        folk,
    } = square(1, 9.0 - 20.0 / 3600.0, true, &[wedding()]);
    // Settled about the square first; at nine the crier walks over.
    seconds(&mut app, 15.0);
    assert!(flat(pos(&app, crier), CROSS) > 6.0);
    let seen = watch(&mut app, crier, &folk, 80.0);
    assert!(seen.crier_there, "the crier went to the cross");
    assert!(seen.bell_up, "rang the bell");
    assert!(seen.reading_up, "read from the scroll");
    let said: Vec<BarkLine> = seen
        .lines
        .iter()
        .filter(|l| l.0 == crier)
        .map(|l| l.1)
        .collect();
    let first = |l: BarkLine| said.iter().position(|&x| x == l);
    let (oyez, cry, close) = (
        first(BarkLine::Oyez),
        first(BarkLine::Proclaim),
        first(BarkLine::GodSaveTheKing),
    );
    assert!(
        oyez.is_some() && cry.is_some() && close.is_some(),
        "Oyez, the news, God save the King: {said:?}"
    );
    assert!(oyez < cry && cry < close, "in that order: {said:?}");
    assert!(
        seen.crowd_most >= 4,
        "the folk idling about the square came and stood in front, facing the crier: {}",
        seen.crowd_most
    );
    let cried = told(&app, "proclaim");
    assert_eq!(cried.len(), 1, "one item: the wedding: {cried:?}");
    assert_eq!(cried[0].item, "wedding:npc.ann npc.tom");
    assert_eq!(cried[0].actor, Some(crier));
    assert!(cried[0].amount >= 3.0, "to a crowd: {}", cried[0].amount);
    assert!(
        !seen.lines.iter().any(|l| l.0 == guard),
        "the watchman left it to the crier"
    );
    // Done: the crowd went back to their day, the crier too.
    seconds(&mut app, 10.0);
    assert!(app.world.resource::<Criers>().cry.is_none());
    for &e in &folk {
        let st = app.world.get::<ResidentState>(e).unwrap();
        assert_ne!(st.activity, Activity::Hearken);
    }
    let an = app.world.get::<AnimationParams>(crier).unwrap();
    assert_eq!(an.values.get("bell").copied().unwrap_or(0.0), 0.0);
    assert_eq!(an.values.get("read").copied().unwrap_or(0.0), 0.0);
}

#[test]
fn with_no_crier_the_watchman_cries_and_the_evening_cry_before_market_day_tells_of_it() {
    // The day before market day. No news but the market.
    let Square {
        mut app,
        guard,
        folk,
        ..
    } = square(
        u64::from(engine_npc::trades::MARKET_DAY) - 1,
        17.0,
        false,
        &[],
    );
    let seen = watch(&mut app, guard, &folk, 55.0);
    assert!(seen.crier_there, "the watchman went to the cross");
    assert!(seen.bell_up);
    let cried = told(&app, "proclaim");
    assert_eq!(cried.len(), 1, "{cried:?}");
    assert_eq!(cried[0].item, "market_tomorrow");
    assert_eq!(cried[0].actor, Some(guard));
    // Back to his post after.
    seconds(&mut app, 30.0);
    assert!(app.world.resource::<Criers>().cry.is_none());
    let st = app.world.get::<ResidentState>(guard).unwrap();
    assert_eq!(st.activity, Activity::Guard);
}

#[test]
fn news_is_cried_twice_at_most_and_all_is_well_when_there_is_none() {
    // Nine: the wedding; noon: the wedding again; five (not before market day): all is well.
    let Square {
        mut app,
        crier,
        folk,
        ..
    } = square(1, 9.0, true, &[wedding()]);
    watch(&mut app, crier, &folk, 60.0);
    for (hour, want) in [(12.0, "wedding:npc.ann npc.tom"), (17.0, "all_well")] {
        app.world.resource_mut::<GameClock>().set_hour(hour);
        watch(&mut app, crier, &folk, 60.0);
        let cried = told(&app, "proclaim");
        assert_eq!(
            cried.last().map(|c| c.item.as_str()),
            Some(want),
            "{hour}: {cried:?}"
        );
    }
    assert_eq!(told(&app, "proclaim").len(), 3);
}

#[test]
fn no_cry_in_the_rain_or_when_the_square_is_kept_quiet() {
    let Square {
        mut app,
        crier,
        folk,
        ..
    } = square(1, 9.0, true, &[wedding()]);
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 5.0;
    let seen = watch(&mut app, crier, &folk, 30.0);
    assert!(!seen.bell_up);
    assert!(told(&app, "proclaim").is_empty());

    let Square {
        mut app,
        crier,
        folk,
        ..
    } = square(1, 12.0, true, &[]);
    app.world.resource_mut::<Criers>().quiet = true;
    let seen = watch(&mut app, crier, &folk, 30.0);
    assert!(!seen.bell_up && !seen.crier_there);
    assert!(told(&app, "proclaim").is_empty());
}

#[test]
fn a_town_crier_by_role_is_the_crier() {
    let r = Resident::living("npc.hob", "Town crier", "house", "");
    assert!(
        r.groups.iter().any(|g| g == "trade.crier"),
        "{:?}",
        r.groups
    );
    let r = Resident::living("npc.ann", "baker", "house", "");
    assert!(!r.groups.iter().any(|g| g == "trade.crier"));
}

/// Every line said aloud, as Audio and the subtitles get them.
#[derive(Resource, Default)]
struct Spoken(Vec<engine_world::SpokenLine>);

fn hear_lines(mut lines: MessageReader<engine_world::SpokenLine>, mut spoken: ResMut<Spoken>) {
    spoken.0.extend(lines.read().cloned());
}

#[test]
fn the_cry_is_said_aloud_in_the_criers_name_with_the_news_in_words() {
    use engine_world::LineKind;
    let Square { mut app, crier, .. } = square(1, 9.0 - 20.0 / 3600.0, true, &[wedding()]);
    app.init_resource::<Spoken>();
    app.add_systems(Last, hear_lines);
    seconds(&mut app, 95.0);
    let spoken = &app.world.resource::<Spoken>().0;
    let by_crier: Vec<_> = spoken.iter().filter(|l| l.speaker == Some(crier)).collect();
    let texts: Vec<&str> = by_crier.iter().map(|l| l.text.as_str()).collect();
    assert!(
        texts.contains(&"Oyez! Oyez! Oyez!")
            && texts.contains(&"Married this day, Ann and Tom! Joy to them both!")
            && texts.contains(&"God save the King!"),
        "the crier's words: {texts:?}"
    );
    for l in &by_crier {
        assert_eq!(l.speaker_name, "Crier", "named from the record id");
        assert!(l.line_id.starts_with("bark:"), "{}", l.line_id);
        let cry = ["bark:oyez", "bark:proclaim", "bark:god_save_the_king"]
            .iter()
            .any(|k| l.line_id.starts_with(k));
        if cry {
            assert_eq!(l.kind, LineKind::Shout, "cried out: {}", l.text);
        }
    }
    assert!(
        by_crier
            .iter()
            .any(|l| l.line_id == "bark:proclaim:wedding"),
        "the proclamation's voice key names its news"
    );
    // Every bark said this while was said aloud, once.
    assert!(
        spoken.len() >= by_crier.len() && by_crier.len() >= 3,
        "{} lines, {} by the crier",
        spoken.len(),
        by_crier.len()
    );
}
