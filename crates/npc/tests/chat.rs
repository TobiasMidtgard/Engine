//! Villagers talking (`engine_npc::chat`): two who meet in the lane and decide to stop step to
//! talking distance face to face, take turns talking with their hands, and after a while go on
//! to where they were going; a pair who decide not to walk on past; passers join a talk and the
//! circle opens to take them, everyone the same distance from their neighbours; a household at
//! table talks by turns without getting up; and villagers greet you once a day. Two who stop
//! greet each other as they come up (kin of other households embrace, other grown folk mostly
//! shake hands, face to face at the greeting's distance); listening, they nod and fold their
//! arms by habit, the one talking shrugs or points now and then, and they part with a wave.
//! Standing about they fidget, but not while they talk.

mod town;

use engine_core::prelude::*;
use engine_npc::chat::{self, CHAT_S, GREET_M, Greeting, Kin, SPACING_M, Stance};
use engine_npc::days::{Activity, Block, Phase, Resident, ResidentState, Schedule};
use engine_npc::trades::MARKET_DAY;
use engine_npc::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{GameClock, SimulationFocus, SpotKind, UseSpot};
use town::*;

/// Two ids that do (or don't) stop to talk on day 0, found by the same rule the village
/// uses.
fn pair(stop: bool) -> (String, String) {
    for k in 0..200 {
        let (a, b) = (format!("npc.a{k}"), format!("npc.b{k}"));
        if chat::would_stop(&a, &b, 0) == stop {
            return (a, b);
        }
    }
    unreachable!()
}

/// An open green with a lane along z 0: each walker stands about at a lean spot where they
/// start until ten, then goes to stand at one at the far end, so they pass each other
/// halfway. The clock starts just before ten, running.
fn green() -> App {
    let mut app = town::app();
    app.insert_resource(GameClock {
        timescale: 60.0,
        ..GameClock::at(0, 9.97)
    });
    app.world.spawn((
        Transform::from_translation(DVec3::new(0.0, 0.0, 60.0)),
        SimulationFocus::default(),
    ));
    app
}

fn walker(app: &mut App, id: &str, from: DVec3, to: DVec3) -> Entity {
    for (at, room) in [(from, "start"), (to, "end")] {
        app.world.spawn((
            Transform::from_translation(at),
            UseSpot {
                kind: SpotKind::Lean,
                owner: id.to_string(),
                room: format!("{id}.{room}"),
                ..Default::default()
            },
        ));
    }
    let day = Schedule {
        blocks: vec![
            Block::new(0.0, 10.0, Activity::Wander)
                .at([SpotKind::Lean])
                .in_room(format!("{id}.start")),
            Block::new(10.0, 0.0, Activity::Wander)
                .at([SpotKind::Lean])
                .in_room(format!("{id}.end")),
        ],
        ..Default::default()
    };
    let mut r = Resident::new(id, day);
    r.stagger_h = 0.0;
    app.world
        .spawn((
            Transform::from_translation(from),
            r,
            AnimationParams::default(),
        ))
        .id()
}

fn state(app: &App, e: Entity) -> &ResidentState {
    app.world.get::<ResidentState>(e).unwrap()
}

fn talking(app: &App, e: Entity) -> bool {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get("talk_gesture").copied())
        .unwrap_or(0.0)
        > 0.0
}

fn waving(app: &App, e: Entity) -> bool {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get("wave").copied())
        .unwrap_or(0.0)
        > 0.0
}

fn facing(app: &App, e: Entity) -> Vec3 {
    let t = app.world.get::<Transform>(e).unwrap();
    (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero()
}

#[test]
fn two_who_meet_stop_face_to_face_take_turns_and_go_on() {
    let mut app = green();
    let (ia, ib) = pair(true);
    let a = walker(
        &mut app,
        &ia,
        DVec3::new(-14.0, 0.0, 0.0),
        DVec3::new(14.0, 0.0, 0.4),
    );
    let b = walker(
        &mut app,
        &ib,
        DVec3::new(14.0, 0.0, 0.3),
        DVec3::new(-14.0, 0.0, 0.0),
    );
    // Walking, they meet halfway and stop.
    let mut met = None;
    for step in 0..60 * 20 {
        app.update();
        if state(&app, a).chat.is_some() && state(&app, b).chat.is_some() {
            met = Some(step as f64 / 60.0);
            break;
        }
    }
    let met = met.expect("they never stopped to talk");
    eprintln!(
        "met after {met:.1} s at x {:.1}",
        (pos(&app, a).x + pos(&app, b).x) * 0.5
    );
    assert!(
        (pos(&app, a).x + pos(&app, b).x).abs() < 8.0,
        "they met far from the middle"
    );
    seconds(&mut app, 4.0);
    let d = flat(pos(&app, a), pos(&app, b));
    let ab = (pos(&app, b) - pos(&app, a))
        .as_vec3()
        .with_y(0.0)
        .normalize();
    let (fa, fb) = (facing(&app, a).dot(ab), facing(&app, b).dot(-ab));
    eprintln!("standing {d:.2} m apart, facing {fa:.2} / {fb:.2}");
    assert!((d - SPACING_M).abs() < 0.35, "{d:.2} m apart");
    assert!(
        fa > 0.8 && fb > 0.8,
        "not facing each other: {fa:.2} {fb:.2}"
    );
    assert_eq!(state(&app, a).activity, Activity::Chat);
    // One talks at a time, and both do.
    let (mut ta, mut tb, mut both) = (0, 0, 0);
    for _ in 0..60 * 15 {
        app.update();
        let (x, y) = (talking(&app, a), talking(&app, b));
        ta += x as u32;
        tb += y as u32;
        both += (x && y) as u32;
    }
    eprintln!(
        "in 15 s: a talked {:.1} s, b {:.1} s",
        ta as f64 / 60.0,
        tb as f64 / 60.0
    );
    assert!(ta > 60 && tb > 60, "one never talked");
    assert_eq!(both, 0, "they talked over each other");
    // Then on their way.
    seconds(&mut app, CHAT_S[1]);
    assert!(state(&app, a).chat.is_none() && state(&app, b).chat.is_none());
    seconds(&mut app, 25.0);
    for (e, to) in [(a, 14.0), (b, -14.0)] {
        let st = state(&app, e);
        assert_eq!(st.phase, Phase::Using, "{:?} never got there", st.activity);
        assert!((pos(&app, e).x - to).abs() < 1.0);
        assert!(!talking(&app, e));
    }
}

#[test]
fn a_pair_who_decide_not_to_stop_walk_on_past() {
    let mut app = green();
    let (ia, ib) = pair(false);
    let a = walker(
        &mut app,
        &ia,
        DVec3::new(-14.0, 0.0, 0.0),
        DVec3::new(14.0, 0.0, 0.4),
    );
    let b = walker(
        &mut app,
        &ib,
        DVec3::new(14.0, 0.0, 0.3),
        DVec3::new(-14.0, 0.0, 0.0),
    );
    for _ in 0..60 * 30 {
        app.update();
        assert!(state(&app, a).chat.is_none() && state(&app, b).chat.is_none());
    }
    assert_eq!(state(&app, a).phase, Phase::Using);
}

#[test]
fn passers_join_a_talk_and_the_circle_opens_to_take_them() {
    let mut app = green();
    let (ia, ib) = pair(true);
    let a = walker(
        &mut app,
        &ia,
        DVec3::new(-6.0, 0.0, 0.0),
        DVec3::new(14.0, 0.0, 0.4),
    );
    let _b = walker(
        &mut app,
        &ib,
        DVec3::new(6.0, 0.0, 0.3),
        DVec3::new(-14.0, 0.0, 0.0),
    );
    // Passers come across the lane from either side, one after another.
    let passers: Vec<Entity> = (0..6)
        .map(|k| {
            let side = if k % 2 == 0 { -1.0 } else { 1.0 };
            let x = -1.0 + k as f64 * 0.4;
            walker(
                &mut app,
                &format!("npc.p{k}"),
                DVec3::new(x, 0.0, side * (14.0 + k as f64 * 5.0)),
                DVec3::new(x, 0.0, -side * 16.0),
            )
        })
        .collect();
    seconds(&mut app, 8.0);
    assert!(state(&app, a).chat.is_some(), "the two never stopped");
    seconds(&mut app, 14.0);
    let key = state(&app, a).chat.expect("the talk broke up");
    let group = app
        .world
        .resource::<chat::Chats>()
        .group(key)
        .unwrap()
        .clone();
    let joined = passers
        .iter()
        .filter(|&&p| state(&app, p).chat == Some(key))
        .count();
    eprintln!(
        "{joined} of 6 passers joined; the group is {}",
        group.members.len()
    );
    assert!(joined >= 1, "nobody joined");
    assert!(group.members.len() <= chat::GROUP_MAX);
    seconds(&mut app, 3.0);
    let at: Vec<DVec3> = group.members.iter().map(|&m| pos(&app, m)).collect();
    for (k, p) in at.iter().enumerate() {
        let nearest = at
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .map(|(_, q)| flat(*p, *q))
            .fold(f64::MAX, f64::min);
        eprintln!("member {k}: nearest neighbour {nearest:.2} m");
        assert!((nearest - SPACING_M).abs() < 0.4, "{nearest:.2}");
    }
}

#[test]
fn a_household_at_table_talks_by_turns_without_getting_up() {
    // Noon: the smith and his wife at dinner.
    let (mut app, people, _) = settled_town(0, 12.5, DVec3::new(-3.0, 0.0, 9.0));
    let (smith, wife) = (who(&people, "smith"), who(&people, "wife"));
    for e in [smith, wife] {
        app.world.entity_mut(e).insert(AnimationParams::default());
    }
    seconds(&mut app, 2.0);
    let (mut ts, mut tw, mut both) = (0, 0, 0);
    for _ in 0..60 * 30 {
        app.update();
        let (x, y) = (talking(&app, smith), talking(&app, wife));
        ts += x as u32;
        tw += y as u32;
        both += (x && y) as u32;
        for e in [smith, wife] {
            assert_eq!(state(&app, e).phase, Phase::Using, "got up from the table");
        }
    }
    eprintln!(
        "at table in 30 s: the smith talked {:.1} s, his wife {:.1} s",
        ts as f64 / 60.0,
        tw as f64 / 60.0
    );
    assert!(ts > 120 && tw > 120);
    assert_eq!(both, 0);
}

#[test]
fn villagers_greet_you_once_a_day() {
    let (mut app, people, player) =
        settled_town(MARKET_DAY as u64, 9.5, DVec3::new(-3.0, 0.0, 9.0));
    let merchant = who(&people, "merchant");
    app.world
        .entity_mut(merchant)
        .insert(AnimationParams::default());
    seconds(&mut app, 1.0);
    let greets = |app: &App| {
        app.world
            .resource::<bark::Barks>()
            .by(merchant, 0.0)
            .filter(|b| b.line == bark::BarkLine::Greet)
            .count()
    };
    // Up to the stall.
    let stall = pos(&app, merchant);
    put(
        &mut app,
        player,
        stall + DVec3::new(0.3, 0.0, -(GREET_M - 1.5)),
    );
    // A moment to make you out (notice.rs), then the greeting.
    seconds(&mut app, 1.5);
    assert_eq!(greets(&app), 1, "the merchant didn't greet you");
    assert!(waving(&app, merchant), "no hand raised");
    // Away and back: once is enough today.
    put(&mut app, player, stall + DVec3::new(0.0, 0.0, -20.0));
    seconds(&mut app, 3.0);
    assert!(!waving(&app, merchant));
    put(
        &mut app,
        player,
        stall + DVec3::new(0.3, 0.0, -(GREET_M - 1.5)),
    );
    seconds(&mut app, 2.0);
    assert_eq!(greets(&app), 1, "the merchant greeted you again");
    // Nobody greets you twice in a day (others about may greet you once).
    let g = &app.world.resource::<chat::Chats>().greeted;
    for (k, a) in g.iter().enumerate() {
        assert!(
            g[k + 1..].iter().all(|b| b != a),
            "greeted twice today: {a:?}"
        );
    }
}

fn kin<'a>(id: &'a str, surname: &'a str) -> Kin<'a> {
    Kin {
        id,
        house: id,
        surname,
        child: false,
    }
}

/// Two ids that stop to talk on day 0 and greet each other `how`, with their surnames.
fn greeters(how: Greeting) -> (String, String, &'static str, &'static str) {
    let (sa, sb) = match how {
        Greeting::Embrace => ("Miller", "Miller"),
        _ => ("Miller", "Cooper"),
    };
    for k in 0..400 {
        let (a, b) = (format!("npc.g{k}"), format!("npc.h{k}"));
        if chat::would_stop(&a, &b, 0) && chat::greeting(&kin(&a, sa), &kin(&b, sb), 0) == Some(how)
        {
            return (a, b, sa, sb);
        }
    }
    unreachable!()
}

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

/// Two walking the lane toward each other who stop and greet: (a, b).
fn meeting(app: &mut App, how: Greeting) -> (Entity, Entity) {
    let (ia, ib, sa, sb) = greeters(how);
    let a = walker(
        app,
        &ia,
        DVec3::new(-14.0, 0.0, 0.0),
        DVec3::new(14.0, 0.0, 0.4),
    );
    let b = walker(
        app,
        &ib,
        DVec3::new(14.0, 0.0, 0.3),
        DVec3::new(-14.0, 0.0, 0.0),
    );
    app.world
        .entity_mut(a)
        .insert(Name::new(format!("Ada {sa}")));
    app.world
        .entity_mut(b)
        .insert(Name::new(format!("Tam {sb}")));
    (a, b)
}

#[test]
fn of_one_blood_they_embrace_grown_folk_mostly_shake_hands_a_child_gets_a_nod() {
    let one = |id, house, surname, child| Kin {
        id,
        house,
        surname,
        child,
    };
    // One household: they just talk.
    let (a, b) = (
        one("a", "mill", "Miller", false),
        one("b", "mill", "Miller", false),
    );
    assert_eq!(chat::greeting(&a, &b, 3), None);
    // Kin of another household.
    let c = one("c", "forge", "Miller", false);
    assert_eq!(chat::greeting(&a, &c, 3), Some(Greeting::Embrace));
    // A child.
    let d = one("d", "forge", "Miller", true);
    assert_eq!(chat::greeting(&a, &d, 3), Some(Greeting::Nod));
    // The rest: mostly a handshake, else a nod, the same both ways.
    let mut shakes = 0;
    for k in 0..400 {
        let (x, y) = (format!("x{k}"), format!("y{k}"));
        let g = chat::greeting(&kin(&x, "Cooper"), &kin(&y, "Fletcher"), k);
        assert_eq!(
            g,
            chat::greeting(&kin(&y, "Fletcher"), &kin(&x, "Cooper"), k)
        );
        assert_ne!(g, Some(Greeting::Embrace));
        shakes += (g == Some(Greeting::Shake)) as u32;
    }
    eprintln!("{shakes} of 400 shook hands");
    assert!((240..=320).contains(&shakes), "{shakes}");
}

#[test]
fn two_who_stop_greet_each_other_face_to_face_at_the_greetings_distance() {
    for how in [Greeting::Embrace, Greeting::Shake] {
        let mut app = green();
        let (a, b) = meeting(&mut app, how);
        let mut cursor = app
            .world
            .resource::<Messages<AnimationTrigger>>()
            .get_cursor();
        let mut began = None;
        for step in 0..60 * 30 {
            app.update();
            let fired: Vec<(Entity, String)> = cursor
                .read(app.world.resource::<Messages<AnimationTrigger>>())
                .map(|t| (t.entity, t.name.clone()))
                .collect();
            let by = |e: Entity| fired.iter().any(|f| f.0 == e && f.1 == how.trigger());
            // Both at once, or not at all.
            assert_eq!(by(a), by(b), "{how:?}: only one greeted");
            if by(a) {
                began = Some(step);
                break;
            }
        }
        let began = began.unwrap_or_else(|| panic!("{how:?}: they never greeted each other"));
        eprintln!("{how:?} after {:.1} s", began as f64 / 60.0);
        assert!(state(&app, a).chat.is_some());
        // In the middle of it: the greeting's distance apart, face to face.
        seconds(&mut app, 1.4);
        let d = flat(pos(&app, a), pos(&app, b));
        let ab = (pos(&app, b) - pos(&app, a))
            .as_vec3()
            .with_y(0.0)
            .normalize();
        let (fa, fb) = (facing(&app, a).dot(ab), facing(&app, b).dot(-ab));
        eprintln!("{how:?}: {d:.2} m apart, facing {fa:.2} / {fb:.2}");
        assert!((d - how.apart().unwrap()).abs() < 0.08, "{how:?}: {d:.2} m");
        assert!(fa > 0.97 && fb > 0.97, "{how:?}: {fa:.2} {fb:.2}");
        assert!(!talking(&app, a) && !talking(&app, b), "talking over it");
        // Done, they step back to talk.
        seconds(&mut app, how.secs() + 3.0);
        let d = flat(pos(&app, a), pos(&app, b));
        eprintln!("{how:?}: then {d:.2} m apart");
        assert!((d - SPACING_M).abs() < 0.3, "{how:?}: {d:.2} m");
        assert_eq!(state(&app, a).activity, Activity::Chat);
    }
}

#[test]
fn listening_they_nod_and_fold_their_arms_the_talker_shrugs_and_they_part_with_a_wave() {
    let mut app = green();
    let (a, b) = meeting(&mut app, Greeting::Nod);
    let ids: Vec<String> = [a, b]
        .iter()
        .map(|&e| app.world.get::<Resident>(e).unwrap().id.clone())
        .collect();
    let mut cursor = app
        .world
        .resource::<Messages<AnimationTrigger>>()
        .get_cursor();
    let mut fired: Vec<(Entity, String)> = Vec::new();
    let mut folded = [0u32; 2];
    let mut talk_folded = 0;
    let mut met = false;
    let mut parted_waving = [false; 2];
    for _ in 0..60 * 120 {
        app.update();
        fired.extend(
            cursor
                .read(app.world.resource::<Messages<AnimationTrigger>>())
                .map(|t| (t.entity, t.name.clone())),
        );
        let chatting = state(&app, a).chat.is_some();
        met |= chatting;
        for (k, e) in [a, b].into_iter().enumerate() {
            let s = param(&app, e, "cross_arms") + param(&app, e, "hands_on_hips");
            assert!(s <= 1.0, "both stances at once");
            if s > 0.0 {
                folded[k] += 1;
                if talking(&app, e) {
                    talk_folded += 1;
                }
                // Only listening in a talk, or standing about.
                assert!(
                    state(&app, e).chat.is_some()
                        || matches!(state(&app, e).phase, Phase::Idle | Phase::Using),
                    "arms folded walking about"
                );
            }
            if met && !chatting && state(&app, e).chat.is_none() {
                parted_waving[k] |= waving(&app, e);
            }
        }
        if met && !chatting && fired.len() > 2 {
            // A moment for the hands to come up.
            if parted_waving.iter().all(|w| *w) {
                break;
            }
        }
    }
    assert!(met, "they never stopped");
    let count = |e: Entity, names: &[&str]| {
        fired
            .iter()
            .filter(|f| f.0 == e && names.contains(&f.1.as_str()))
            .count()
    };
    let heads = ["nod_yes", "shake_head"];
    let hands = ["shrug", "point_at", "scratch_head"];
    eprintln!(
        "heads {} / {}, hands {} / {}, folded {:.1} / {:.1} s, habits {:?} {:?}",
        count(a, &heads),
        count(b, &heads),
        count(a, &hands),
        count(b, &hands),
        folded[0] as f64 / 60.0,
        folded[1] as f64 / 60.0,
        chat::habit(&ids[0], false),
        chat::habit(&ids[1], false),
    );
    // The nod as they meet, then nods listening.
    assert!(count(a, &heads) >= 3 && count(b, &heads) >= 3);
    assert!(count(a, &hands) + count(b, &hands) >= 1, "never a shrug");
    for k in 0..2 {
        if chat::habit(&ids[k], false) != Stance::Down {
            assert!(folded[k] > 60 * 3, "{} never stood so", ids[k]);
        }
    }
    assert_eq!(talk_folded, 0, "talked with folded arms");
    assert_eq!(parted_waving, [true, true], "no wave parting");
    // On their way: hands free again.
    seconds(&mut app, 6.0);
    for e in [a, b] {
        assert_eq!(param(&app, e, "cross_arms"), 0.0);
        assert_eq!(param(&app, e, "hands_on_hips"), 0.0);
    }
}

#[test]
fn standing_about_they_fidget_but_not_while_they_talk() {
    let mut app = green();
    let (ia, ib) = pair(true);
    let a = walker(
        &mut app,
        &ia,
        DVec3::new(-14.0, 0.0, 0.0),
        DVec3::new(14.0, 0.0, 0.4),
    );
    let b = walker(
        &mut app,
        &ib,
        DVec3::new(14.0, 0.0, 0.3),
        DVec3::new(-14.0, 0.0, 0.0),
    );
    // Waiting at their spots before ten: idle, so they look about, rub their hands...
    seconds(&mut app, 0.5);
    assert_eq!(param(&app, a, "fidget"), 1.0, "idle and still");
    assert_eq!(param(&app, b, "fidget"), 1.0);
    // ...but not once they stop to talk (they gesture instead).
    let mut met = false;
    for _ in 0..60 * 20 {
        app.update();
        if state(&app, a).chat.is_some() && state(&app, b).chat.is_some() {
            met = true;
            break;
        }
    }
    assert!(met, "they never stopped to talk");
    seconds(&mut app, 0.5);
    assert_eq!(param(&app, a, "fidget"), 0.0, "fidgeting in a talk");
    assert_eq!(param(&app, b, "fidget"), 0.0);
    // Kept still (the film's before), none.
    app.world.resource_mut::<chat::Chats>().still = true;
    seconds(&mut app, CHAT_S[1] + 25.0);
    assert!(state(&app, a).chat.is_none());
    assert_eq!(param(&app, a, "fidget"), 0.0);
}
