//! Children at play (`engine_npc::play`): out after dinner the town's children find each other
//! and play tag (one is it, chases, touches, "You're it!"), then hide and seek (the seeker
//! counts with its back turned while the others hide out of its sight, then finds them); at
//! supper time they go in, and the grown-ups never play.

mod town;

use engine_core::prelude::*;
use engine_npc::bark::{BarkLine, Barks};
use engine_npc::days::{Activity, Resident, ResidentState};
use engine_npc::play::{COUNT_S, Kind, PLAY_R, Plays, TAG_S};
use town::*;

const POST: DVec3 = DVec3::new(-3.0, 0.0, 9.0);

/// A plain weekday (not market day, not the rest day).
const WEEKDAY: u64 = 1;

/// The town at `hour` with three more children (the smith's two and the baker's boy) out in
/// the lane with the farmer's girl.
fn town_with_children(hour: f64) -> (App, Vec<Entity>, Vec<Entity>) {
    let (mut app, people, _player) = settled_town(WEEKDAY, hour, POST);
    let mut kids = vec![who(&people, "girl")];
    for (k, (id, role, home, house)) in [
        ("npc.tom", "the smith's son", "town.ward", "household.ward"),
        (
            "npc.ann",
            "the smith's daughter",
            "town.ward",
            "household.ward",
        ),
        ("npc.wat", "the baker's boy", "town.bakery", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let mut r = Resident::living(id, role, home, "");
        if !house.is_empty() {
            r = r.of(house);
        }
        let at = DVec3::new(-6.0 + k as f64 * 4.0, 0.0, 8.0);
        kids.push(app.world.spawn((Transform::from_translation(at), r)).id());
    }
    (app, people, kids)
}

fn activity(app: &App, e: Entity) -> Activity {
    app.world.get::<ResidentState>(e).unwrap().activity
}

fn said(app: &App, line: BarkLine) -> usize {
    app.world
        .resource::<Barks>()
        .said
        .iter()
        .filter(|b| b.line == line)
        .count()
}

#[test]
fn children_out_after_dinner_play_tag() {
    let (mut app, people, kids) = town_with_children(14.0);
    let mut fastest = 0.0f64;
    let mut far = 0.0f64;
    let mut last: Vec<DVec3> = kids.iter().map(|&k| pos(&app, k)).collect();
    let mut youre_it = 0;
    for step in 0..(60 * 70) {
        app.update();
        if step % 30 == 0 {
            youre_it = youre_it.max(said(&app, BarkLine::YoureIt));
            for (n, &k) in kids.iter().enumerate() {
                let p = pos(&app, k);
                fastest = fastest.max(flat(p, last[n]) / 0.5);
                last[n] = p;
            }
            if let Some(g) = app.world.resource::<Plays>().of(kids[0]).cloned()
                && step > 60 * 15
            {
                for &k in &g.kids {
                    far = far.max(flat(pos(&app, k), g.base));
                }
            }
        }
    }
    let play = told(&app, "play");
    assert!(play.iter().any(|e| e.item == "tag"), "{play:?}");
    let plays = app.world.resource::<Plays>();
    let g = plays.of(kids[0]).expect("not playing");
    assert_eq!(g.kind, Kind::Tag);
    assert_eq!(g.kids.len(), 4, "not all four play");
    let tagged = told(&app, "tagged");
    let taggers: std::collections::HashSet<Entity> =
        tagged.iter().filter_map(|e| e.actor).collect();
    eprintln!(
        "{} tags by {} children in 70 s; ran up to {fastest:.1} m/s; at most {far:.1} m out",
        tagged.len(),
        taggers.len()
    );
    assert!(tagged.len() >= 3, "{tagged:?}");
    assert!(taggers.len() >= 2);
    assert!(youre_it >= 1);
    assert!(fastest > 2.5, "nobody ran: {fastest:.1} m/s");
    assert!(far < PLAY_R + 4.0, "ran off the ground: {far:.1} m");
    for &k in &kids {
        assert_eq!(activity(&app, k), Activity::Play);
    }
    // The grown-ups don't play.
    for &e in &people {
        if e != kids[0] {
            assert_ne!(activity(&app, e), Activity::Play);
        }
    }
}

#[test]
fn after_tag_they_play_hide_and_seek_and_the_seeker_finds_them() {
    let (mut app, _people, kids) = town_with_children(14.0);
    // Tag first, then it is time to hide.
    let mut hidden_at_count = None;
    let mut found = 0;
    for _ in 0..(60 * ((TAG_S + COUNT_S) as usize + 90)) {
        app.update();
        let now = app.world.resource::<Time>().elapsed_secs_f64();
        let Some(g) = app.world.resource::<Plays>().of(kids[0]).cloned() else {
            continue;
        };
        if g.kind != Kind::HideAndSeek {
            continue;
        }
        // At the end of the count: how many are where the seeker can't see them.
        if hidden_at_count.is_none() && now >= g.since + COUNT_S - 0.05 {
            let seeker = pos(&app, g.it);
            let far = g
                .hiding
                .iter()
                .filter(|h| flat(pos(&app, h.0), seeker) > 5.0)
                .count();
            hidden_at_count = Some((far, g.hiding.len()));
        }
        found = told(&app, "found_you").len();
        if found >= 2 {
            break;
        }
    }
    let (far, n) = hidden_at_count.expect("never played hide and seek");
    eprintln!("{far} of {n} hiders away from the seeker at the count; {found} found");
    assert_eq!(n, 3);
    assert!(far >= 2, "{far} of {n} hid");
    assert!(told(&app, "play").iter().any(|e| e.item == "hide_and_seek"));
    assert!(found >= 1, "nobody found");
}

#[test]
fn at_supper_the_children_go_in() {
    let (mut app, _people, kids) = town_with_children(17.7);
    seconds(&mut app, 20.0);
    assert!(told(&app, "play").is_empty());
    for &k in &kids {
        assert_ne!(activity(&app, k), Activity::Play);
    }
}
