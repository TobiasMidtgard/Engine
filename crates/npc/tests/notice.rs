//! Noticing takes a moment (`notice.rs`): seen close and in good light is quick, far off is
//! slow; crouched in the dark one is only half made out ("Hm?") and forgotten once gone;
//! footsteps behind a villager turn it, crouched steps don't; a noise it can't place sends it
//! to look, and when nothing is there it gives up; nobody looks up at a balcony but one on
//! its guard (`Wary`), who also makes people out further off.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::Activity;
use engine_npc::notice::{Notices, Stage, Wary};
use engine_npc::trades::MARKET_DAY;
use engine_world::locomotion::{LocomotionMode, LocomotionState};
use engine_world::{LightOnBody, NoiseEvent, StoryEvent};
use town::*;

/// The day watchman's post in the lane by the market.
const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

fn facing(app: &App, e: Entity) -> DVec3 {
    (app.world.get::<Transform>(e).unwrap().rotation * Vec3::NEG_Z)
        .as_dvec3()
        .with_y(0.0)
        .normalize()
}

fn activity(app: &App, e: Entity) -> Activity {
    app.world
        .get::<engine_npc::days::ResidentState>(e)
        .unwrap()
        .activity
}

fn said(app: &App, who: Entity, line: BarkLine) -> bool {
    app.world
        .resource::<Barks>()
        .by(who, 0.0)
        .any(|b| b.line == line)
}

fn of(app: &App, kind: &str, by: Entity) -> Vec<StoryEvent> {
    told(app, kind)
        .into_iter()
        .filter(|e| e.target == Some(by))
        .collect()
}

fn stage(app: &App, e: Entity) -> Option<Stage> {
    app.world.resource::<Notices>().of(e).map(|s| s.stage)
}

/// Seconds until the merchant at her stall makes out the player standing still at `off` from
/// her (in front of her).
fn time_to_notice(off: DVec3) -> f64 {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let merchant = who(&people, "merchant");
    let at = pos(&app, merchant);
    assert!(facing(&app, merchant).dot(off.normalize()) > 0.5);
    put(&mut app, player, at + off + DVec3::Y * 0.05);
    for k in 1..=600 {
        app.update();
        if !of(&app, "noticed", merchant).is_empty() {
            return k as f64 / 60.0;
        }
    }
    f64::INFINITY
}

#[test]
fn close_by_one_is_known_at_once_far_off_it_takes_a_while() {
    // (She faces the lane; 14 m off is past the smithy's corner, in the open.)
    let near = time_to_notice(DVec3::new(0.0, 0.0, -2.0));
    let far = time_to_notice(DVec3::new(11.0, 0.0, -8.8));
    eprintln!("made out at 2 m in {near:.2} s, at 14 m in {far:.2} s");
    assert!(near < 1.2, "{near}");
    assert!((2.5..6.0).contains(&far), "{far}");
}

/// Seconds until the merchant makes out the player held at `off` from her (in front of her,
/// maybe up in the air), with `wary` on her if given; never in ten seconds: infinity.
fn time_held(off: DVec3, wary: Option<Wary>) -> f64 {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let merchant = who(&people, "merchant");
    if let Some(w) = wary {
        app.world.entity_mut(merchant).insert(w);
    }
    let at = pos(&app, merchant);
    assert!(facing(&app, merchant).dot(off.with_y(0.0).normalize()) > 0.5);
    for k in 1..=600 {
        put(&mut app, player, at + off + DVec3::Y * 0.05);
        app.update();
        if !of(&app, "noticed", merchant).is_empty() {
            return k as f64 / 60.0;
        }
    }
    f64::INFINITY
}

#[test]
fn nobody_looks_up_at_a_balcony_but_one_on_guard_who_sees_further_too() {
    let guard = Wary {
        sight_mul: 1.6,
        cone_add_deg: 15.0,
        look_up: true,
    };
    // Six metres up, four out in front of her stall.
    let above = DVec3::new(0.0, 6.0, -4.0);
    let unwary = time_held(above, None);
    let wary = time_held(above, Some(guard));
    eprintln!("over her head: unwary {unwary:.2} s, on her guard {wary:.2} s");
    assert!(unwary.is_infinite(), "looked up: {unwary}");
    assert!(wary < 2.5, "{wary}");
    // 14 m off in the open: on her guard she makes them out sooner.
    let far = DVec3::new(11.0, 0.0, -8.8);
    let (unwary, wary) = (time_held(far, None), time_held(far, Some(guard)));
    eprintln!("at 14 m: unwary {unwary:.2} s, on her guard {wary:.2} s");
    assert!(wary < unwary * 0.75, "{wary} vs {unwary}");
}

#[test]
fn crouched_in_the_dark_one_is_half_made_out_and_forgotten_once_gone() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let merchant = who(&people, "merchant");
    let at = pos(&app, merchant);
    let face = facing(&app, merchant);
    app.world.entity_mut(player).insert((
        LightOnBody { lux: 0.3 },
        LocomotionState {
            mode: LocomotionMode::Crouch,
            ..Default::default()
        },
    ));
    put(&mut app, player, at + face * 6.0 + DVec3::Y * 0.05);
    seconds(&mut app, 9.0);
    // "Hm?": it stares, unsure.
    assert_eq!(of(&app, "curious", merchant).len(), 1);
    assert!(said(&app, merchant, BarkLine::Huh));
    assert!(
        of(&app, "noticed", merchant).is_empty(),
        "made out in the dark"
    );
    assert_eq!(activity(&app, merchant), Activity::Curious);
    let look = facing(&app, merchant);
    let to = (pos(&app, player) - pos(&app, merchant))
        .with_y(0.0)
        .normalize();
    assert!(look.dot(to) > 0.8, "not looking: {}", look.dot(to));
    // Gone: it forgets, and the market goes on.
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    seconds(&mut app, 12.0);
    assert_eq!(stage(&app, merchant), Some(Stage::Unaware));
    assert!(of(&app, "noticed", merchant).is_empty());
    assert_ne!(activity(&app, merchant), Activity::Curious);
}

/// Walks the player past behind the watchman, 4 m off, crouched or upright.
fn pass_behind(crouched: bool) -> bool {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    let at = pos(&app, watchman);
    let face = facing(&app, watchman);
    let side = DVec3::new(-face.z, 0.0, face.x);
    let (speed, mode) = if crouched {
        (1.0, LocomotionMode::Crouch)
    } else {
        (1.4, LocomotionMode::Walk)
    };
    app.world.entity_mut(player).insert(LocomotionState {
        mode,
        velocity: (side * speed).as_vec3(),
        ..Default::default()
    });
    let from = at - face * 4.0 - side * 4.0 + DVec3::Y * 0.05;
    for k in 0..(60 * 8) {
        put(&mut app, player, from + side * (speed * k as f64 / 60.0));
        app.update();
    }
    !of(&app, "noticed", watchman).is_empty()
}

#[test]
fn steps_behind_turn_a_villager_but_crouched_ones_go_unheard() {
    assert!(pass_behind(false), "walked past behind him unheard");
    assert!(!pass_behind(true), "heard crouched steps");
}

#[test]
fn a_noise_it_cant_place_sends_it_to_look_and_then_it_gives_up() {
    let (mut app, people, player) = settled_town(MARKET_DAY as u64, 9.5, POST);
    let watchman = who(&people, "watchman");
    // (The player well away: nobody to find.)
    put(&mut app, player, DVec3::new(0.0, 0.05, 140.0));
    seconds(&mut app, 0.5);
    let at = pos(&app, watchman);
    let face = facing(&app, watchman);
    let side = DVec3::new(-face.z, 0.0, face.x);
    // Behind him and to one side, in the lane.
    let noise = at - face * 3.0 - side * 3.0;
    app.world.write_message(NoiseEvent {
        position: noise,
        radius: 8.0,
        source: None,
    });
    seconds(&mut app, 0.5);
    let s = of(&app, "search", watchman);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].item, "noise");
    assert!(said(&app, watchman, BarkLine::WhoThere));
    // Goes and looks there.
    let mut closest = f64::MAX;
    let mut searched = 0;
    for _ in 0..(60 * 35) {
        app.update();
        closest = closest.min(flat(pos(&app, watchman), noise));
        searched += (activity(&app, watchman) == Activity::Search) as u32;
        if !of(&app, "gave_up", watchman).is_empty() {
            break;
        }
    }
    eprintln!(
        "came within {closest:.1} m, searched {:.1} s",
        searched as f64 / 60.0
    );
    assert!(closest < 1.4, "never went to look: {closest:.1} m");
    // Nothing there: "must have been the wind", and back to his post.
    assert_eq!(of(&app, "gave_up", watchman).len(), 1);
    assert!(said(&app, watchman, BarkLine::Nothing));
    assert!(searched as f64 / 60.0 > 8.0, "looked about too briefly");
    seconds(&mut app, 2.0);
    assert_ne!(activity(&app, watchman), Activity::Search);
    // Calmer a while: a second noise makes him look, not go.
    app.world.write_message(NoiseEvent {
        position: noise,
        radius: 8.0,
        source: None,
    });
    seconds(&mut app, 0.5);
    assert_eq!(of(&app, "search", watchman).len(), 1);
}
