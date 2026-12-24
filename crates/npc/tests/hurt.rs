//! The hurt are helped home (`engine_npc::hurt`): one knocked flat in the market lies there
//! calling until her own household comes running, kneels by her, gets her up and walks her
//! home leaning on him, and she keeps to her bed; one hurt less sits slumped and whoever sees
//! him gets him up; one hurt where nobody is gets up alone and limps home.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, ResidentState};
use engine_npc::hurt::{self, Hurt};
use engine_npc::trades::MARKET_DAY;
use engine_world::animation::AnimationParams;
use engine_world::{DamageEvent, DamageKind, WaitRequest};
use town::*;

/// The watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);
/// The middle of the market.
const MARKET: DVec3 = DVec3::new(3.0, 0.05, 15.0);

fn param(app: &App, e: Entity, name: &str) -> f32 {
    app.world
        .get::<AnimationParams>(e)
        .and_then(|a| a.values.get(name).copied())
        .unwrap_or(0.0)
}

fn said(app: &App, who: Entity, line: BarkLine) -> bool {
    app.world
        .resource::<Barks>()
        .said
        .iter()
        .any(|b| b.speaker == who && b.line == line)
}

fn blow(app: &mut App, target: Entity, amount: f32) {
    let at = pos(app, target);
    app.world.write_message(DamageEvent {
        target,
        amount,
        kind: DamageKind::Blunt,
        point: at + DVec3::Y,
        impulse: Vec3::ZERO,
        // (A blow from nobody the law can chase: no hue and cry.)
        source: None,
    });
}

/// The market at half past nine on market day, `id` standing at `at`.
fn market_with(id: &str, at: DVec3) -> (App, Vec<Entity>, Entity) {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    put(&mut app, player, DVec3::new(-10.0, 0.05, 32.0));
    let e = who(&people, id);
    put(&mut app, e, at);
    seconds(&mut app, 0.5);
    put(&mut app, e, at);
    (app, people, e)
}

#[test]
fn knocked_flat_in_the_market_her_own_come_see_to_her_and_walk_her_home_to_bed() {
    let (mut app, people, wife) = market_with("wife", MARKET);
    let smith = who(&people, "smith");
    blow(&mut app, wife, 40.0);
    seconds(&mut app, 0.3);
    let fell = told(&app, "fell_hurt");
    assert_eq!(fell.len(), 1, "{fell:?}");
    assert_eq!((fell[0].actor, fell[0].item.as_str()), (Some(wife), "flat"));
    assert_eq!(param(&app, wife, "knocked_down"), 1.0, "not down");
    let lies = pos(&app, wife);
    // She lies there calling; her husband at the smithy comes running.
    let mut tended_at = None;
    let mut kneeling = false;
    let mut called = false;
    let mut eased = false;
    for k in 0..(60 * 40) {
        app.update();
        called |= said(&app, wife, BarkLine::HelpMe);
        eased |= said(&app, smith, BarkLine::EasyNow);
        if k % 10 == 0 {
            assert!(flat(pos(&app, wife), lies) < 0.05, "she slid while down");
        }
        if tended_at.is_none() && !told(&app, "tended").is_empty() {
            tended_at = Some(k);
        }
        let tending = app
            .world
            .resource::<Hurt>()
            .case_of(wife)
            .is_some_and(|c| c.tended());
        if tended_at.is_some() && tending {
            // (Settled at her side.)
            seconds(&mut app, 0.6);
            kneeling = true;
            break;
        }
    }
    // (She calls till someone comes: unless they were by her at once.)
    assert!(
        called || tended_at.is_some_and(|k| k < 60 * 2),
        "she never called"
    );
    let t = told(&app, "tended");
    assert_eq!(t.len(), 1, "nobody came: {t:?}");
    assert_eq!(t[0].actor, Some(smith), "not her own household");
    assert!(kneeling, "he didn't kneel by her");
    assert!(eased);
    // At her head with water, or by the leg she limps on to bind it: at her right, turned to
    // her; or (no room there) by her chest.
    let c = app.world.resource::<Hurt>().case_of(wife).cloned().unwrap();
    let her = app.world.get::<Transform>(wife).unwrap().rotation;
    let ahead = (her * Vec3::NEG_Z).as_dvec3().with_y(0.0);
    let spot = match c.aid {
        hurt::Aid::Water => hurt::in_frame(lies, c.yaw, hurt::WATERER_AT),
        hurt::Aid::Bind => hurt::in_frame(lies, c.yaw, hurt::BINDER_AT),
        hurt::Aid::Kneel => lies - ahead * hurt::CHEST_M,
    };
    eprintln!("aid {:?}", c.aid);
    assert_ne!(
        c.aid,
        hurt::Aid::Kneel,
        "room enough in the market for first aid"
    );
    assert!(flat(pos(&app, smith), spot) < 0.5, "kneels away from her");
    let his = (app.world.get::<Transform>(smith).unwrap().rotation * Vec3::NEG_Z).as_dvec3();
    let right = DVec3::new(-ahead.z, 0.0, ahead.x);
    assert!(his.dot(-right) > 0.9, "not turned to her: {his:.2?}");
    // She comes round, gets up and is walked home on his arm.
    let mut led = 0;
    let mut gap = (f64::MAX, 0.0f64);
    let mut moved = 0.0f64;
    let mut fast = 0.0f64;
    let mut last = pos(&app, wife);
    let mut rest_now = false;
    for k in 0..(60 * 240) {
        app.update();
        rest_now |= said(&app, smith, BarkLine::RestNow);
        if k % 30 != 0 {
            continue;
        }
        let p = pos(&app, wife);
        if param(&app, wife, "supported") == 1.0 && param(&app, smith, "supporting") == 1.0 {
            led += 1;
            // (Settled in at his side once they set off.)
            if led > 4 {
                let d = flat(p, pos(&app, smith));
                gap = (gap.0.min(d), gap.1.max(d));
                fast = fast.max(flat(p, last) / 0.5);
            }
            assert_eq!(state_activity(&app, wife), Activity::Hurt);
            let lame = param(&app, wife, "lame_l").max(param(&app, wife, "lame_r"));
            assert_eq!(lame, 1.0, "not limping");
        }
        moved = moved.max(flat(p, lies));
        last = p;
        if !told(&app, "helped_home").is_empty() {
            break;
        }
    }
    eprintln!(
        "led {led} looks, {gap:?} apart, at most {fast:.2} m/s, {moved:.1} m from the market"
    );
    assert!(led >= 10, "never walked home on his arm");
    assert!(
        gap.0 > 0.35 && gap.1 < 0.6,
        "not side by side: {gap:?} m apart"
    );
    assert!(fast < 1.0, "hurried her: {fast:.2} m/s");
    let home = told(&app, "helped_home");
    assert_eq!(home.len(), 1, "never got her home");
    assert_eq!((home[0].actor, home[0].target), (Some(smith), Some(wife)));
    assert!(rest_now);
    assert!(moved > 8.0, "went nowhere: {moved:.1} m");
    // Their door is at the ward's front.
    assert!(
        flat(pos(&app, wife), DVec3::new(-20.0, 0.0, 4.5)) < 3.0,
        "let go away from the door: {:?}",
        pos(&app, wife)
    );
    assert_eq!(told(&app, "laid_up").len(), 1);
    // She goes in to bed; he goes back to his day.
    seconds(&mut app, 40.0);
    let st = app.world.get::<ResidentState>(wife).unwrap();
    assert_eq!(st.activity, Activity::Sleep, "not abed: {:?}", st.activity);
    assert!(
        st.target.is_some_and(|t| t.z < 0.0 && t.x < -16.0),
        "{:?}",
        st.target
    );
    assert_eq!(param(&app, wife, "supported"), 0.0);
    assert_eq!(param(&app, smith, "supporting"), 0.0);
    assert!(!app.world.resource::<Hurt>().busy(smith));
    assert_ne!(state_activity(&app, smith), Activity::Tend);
    // Half a day abed, then up and about.
    app.world.write_message(WaitRequest {
        hours: hurt::ABED_H + 1.0,
    });
    seconds(&mut app, 1.0);
    assert_eq!(told(&app, "mended").len(), 1);
    assert!(!app.world.resource::<Hurt>().abed(wife));
}

fn state_activity(app: &App, e: Entity) -> Activity {
    app.world.get::<ResidentState>(e).unwrap().activity
}

#[test]
fn hurt_less_he_sits_slumped_and_whoever_sees_him_gets_him_up() {
    let (mut app, _, merchant) = market_with("merchant", MARKET);
    blow(&mut app, merchant, 18.0);
    seconds(&mut app, 0.5);
    assert!(
        told(&app, "fell_hurt").is_empty(),
        "a light blow sat him down"
    );
    blow(&mut app, merchant, 14.0);
    seconds(&mut app, 0.5);
    let fell = told(&app, "fell_hurt");
    assert_eq!(fell.len(), 1);
    assert_eq!(fell[0].item, "slumped");
    assert_eq!(param(&app, merchant, "slumped"), 1.0);
    assert_eq!(param(&app, merchant, "knocked_down"), 0.0);
    let mut helper = None;
    for _ in 0..(60 * 40) {
        app.update();
        if let Some(c) = app.world.resource::<Hurt>().case_of(merchant)
            && c.led()
        {
            helper = c.helper();
            break;
        }
    }
    let helper = helper.expect("nobody got him up");
    let t = told(&app, "tended");
    assert_eq!(t[0].actor, Some(helper));
    assert!(said(&app, helper, BarkLine::LeanOnMe));
    // Up off the ground, leaning on whoever it was.
    assert_eq!(param(&app, merchant, "slumped"), 0.0);
    assert_eq!(param(&app, merchant, "supported"), 1.0);
    assert_eq!(param(&app, helper, "supporting"), 1.0);
    // The one who helped him was grown and able.
    let r = app.world.get::<engine_npc::days::Resident>(helper).unwrap();
    assert!(!engine_npc::play::child(r) && !engine_npc::errands::frail(&r.groups));
}

#[test]
fn hurt_where_nobody_is_he_gets_up_alone_and_limps_home_to_bed() {
    // Out past the fields' edge, out of sight of the lane and the market.
    let out = DVec3::new(16.0, 0.05, 45.0);
    let (mut app, _, baker) = market_with("baker", out);
    blow(&mut app, baker, 30.0);
    seconds(&mut app, 1.0);
    assert_eq!(param(&app, baker, "slumped"), 1.0);
    seconds(&mut app, hurt::ALONE_S - 5.0);
    assert!(told(&app, "tended").is_empty(), "someone came after all");
    assert!(flat(pos(&app, baker), out) < 0.1);
    seconds(&mut app, 10.0);
    let c = app.world.resource::<Hurt>().case_of(baker).cloned();
    assert!(c.as_ref().is_some_and(|c| c.limping()), "still down: {c:?}");
    assert_eq!(param(&app, baker, "slumped"), 0.0);
    let lame = param(&app, baker, "lame_l").max(param(&app, baker, "lame_r"));
    assert_eq!(lame, 1.0, "not limping");
    // Slow, but home: the bakery's door.
    let from = pos(&app, baker);
    seconds(&mut app, 10.0);
    let pace = flat(pos(&app, baker), from) / 10.0;
    assert!(pace > 0.3 && pace < 0.75, "{pace:.2} m/s");
    for _ in 0..(60 * 120) {
        app.update();
        if !told(&app, "laid_up").is_empty() {
            break;
        }
    }
    assert_eq!(told(&app, "laid_up").len(), 1, "never got home");
    assert!(flat(pos(&app, baker), DVec3::new(16.0, 0.0, 4.5)) < 2.5);
}

#[test]
fn the_game_can_knock_someone_flat_and_the_dead_are_past_help() {
    let (mut app, _, wife) = market_with("wife", MARKET);
    app.world.write_message(engine_world::StoryEvent {
        kind: "hurt".into(),
        target: Some(wife),
        amount: 0.8,
        ..Default::default()
    });
    seconds(&mut app, 0.5);
    assert_eq!(told(&app, "fell_hurt")[0].item, "flat");
    assert_eq!(param(&app, wife, "knocked_down"), 1.0);
    app.world.write_message(engine_world::Died {
        entity: wife,
        killer: None,
        cause: DamageKind::Blunt,
        point: pos(&app, wife),
    });
    seconds(&mut app, 0.5);
    assert!(!app.world.resource::<Hurt>().busy(wife));
    seconds(&mut app, 20.0);
    assert!(told(&app, "tended").is_empty(), "tended the dead");
}

#[test]
fn knocked_flat_with_her_back_to_a_wall_she_falls_away_from_it() {
    // Before the smithy's front wall (z 3.7 to 4), her back to it.
    let at = DVec3::new(1.5, 0.0, 4.6);
    let (mut app, _, wife) = market_with("wife", at);
    app.world.get_mut::<Transform>(wife).unwrap().rotation =
        Quat::from_rotation_y(std::f32::consts::PI);
    blow(&mut app, wife, 40.0);
    seconds(&mut app, 0.3);
    let c = app
        .world
        .resource::<Hurt>()
        .case_of(wife)
        .cloned()
        .expect("not hurt");
    let back = Quat::from_rotation_y(c.yaw).as_dquat() * DVec3::Z;
    assert!(back.z > -0.01, "laid into the wall: lies toward {back:.2?}");
    // And held so.
    let f = app.world.get::<Transform>(wife).unwrap().rotation * Vec3::NEG_Z;
    assert!(f.as_dvec3().dot(-back) > 0.9, "{f:?}");
}

#[test]
fn one_the_game_holds_still_is_left_to_the_game() {
    // Put to sleep (or fainted in the game's own care): hurt then is the game's business.
    let (mut app, _, wife) = market_with("wife", MARKET);
    // (The test town's folk carry no mind for spells till given one.)
    if app
        .world
        .get::<engine_npc::minds::Spellbound>(wife)
        .is_none()
    {
        app.world.entity_mut(wife).insert((
            engine_npc::minds::Spellbound::default(),
            engine_npc::NpcClock::default(),
        ));
    }
    app.world.write_message(engine_world::MindEffect {
        target: wife,
        kind: engine_world::MindKind::Sleep,
        secs: 30.0,
        source: None,
    });
    seconds(&mut app, 1.0);
    // (A blow wakes a sleeper: the game's own word for the hurt does not.)
    app.world.write_message(engine_world::StoryEvent {
        kind: "hurt".into(),
        target: Some(wife),
        amount: 0.8,
        ..Default::default()
    });
    seconds(&mut app, 2.0);
    assert!(told(&app, "fell_hurt").is_empty());
    assert!(app.world.resource::<Hurt>().case_of(wife).is_none());
}

#[test]
fn a_child_struck_at_is_never_knocked_down_she_cries_out_and_runs_home_and_her_father_goes_for_her()
{
    let (mut app, people, girl) = market_with("girl", MARKET);
    app.world
        .get_mut::<engine_npc::days::Resident>(girl)
        .unwrap()
        .groups
        .push("trade.child".into());
    let farmer = who(&people, "farmer");
    put(&mut app, farmer, MARKET + DVec3::new(-6.0, 0.0, 2.0));
    seconds(&mut app, 0.3);
    let from = pos(&app, girl);
    // A blow that would knock anyone grown flat, then the game's own hurt.
    blow(&mut app, girl, 60.0);
    seconds(&mut app, 0.3);
    app.world.write_message(engine_world::StoryEvent {
        kind: "hurt".into(),
        target: Some(girl),
        amount: 1.0,
        ..Default::default()
    });
    let (mut cried, mut cowered, mut fled, mut fetched) = (false, false, 0.0f64, false);
    for _ in 0..(60 * 12) {
        app.update();
        assert_eq!(
            param(&app, girl, "knocked_down"),
            0.0,
            "a child knocked flat"
        );
        assert_eq!(param(&app, girl, "slumped"), 0.0, "a child slumped");
        assert!(
            app.world.resource::<Hurt>().case_of(girl).is_none(),
            "taken up as hurt"
        );
        cried |= said(&app, girl, BarkLine::Cry);
        cowered |= param(&app, girl, "cower") > 0.5;
        fled = fled.max(flat(pos(&app, girl), from));
        fetched |= app
            .world
            .get::<ResidentState>(farmer)
            .and_then(|s| s.fright)
            .is_some_and(|f| f.fetch == Some(girl));
    }
    let struck = told(&app, "child_struck");
    eprintln!(
        "cried {cried}, cowered {cowered}, fled {fled:.1} m, fetched {fetched}, struck told {}",
        struck.len()
    );
    assert!(told(&app, "fell_hurt").is_empty(), "nobody fell hurt");
    assert!(!struck.is_empty() && struck[0].actor == Some(girl));
    assert!(cried, "she didn't cry out");
    assert!(cowered, "she didn't flinch");
    assert!(
        app.world
            .get::<ResidentState>(girl)
            .unwrap()
            .fright
            .is_some(),
        "not frightened"
    );
    assert!(fled > 6.0, "ran off home: {fled:.1} m");
    assert!(fetched, "her father didn't go for her");
}
