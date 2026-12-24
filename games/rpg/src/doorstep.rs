//! Sitting out of an evening: the hero sat down on a household's bench by the door, and the
//! news told there.
//!
//! On a fine evening NPC AI's households bring themselves out to sit by the door
//! ([`engine_npc::evening`]): the West End's on the bench under each front window, talking
//! by turns. The hero could only walk past them. Now, at a household sat out with room on its
//! bench:
//!
//! * **Sitting down.** "Sit out with Hesse and Bryn": the hero sits at the free end of the
//!   bench (the dining module's sitting), bidden to ("Sit yourself down. Fine evening for
//!   it."). Story word `sat_out`. "Get up" stands them up again; when the household goes in,
//!   they say goodnight and the hero gets up too.
//! * **The news.** Sat with them, every [`TELL_S`] whoever's turn it is to talk tells the hero
//!   the next of the evening's news ([`news`]), up to [`MOST_NEWS`]: the crimes these
//!   neighbours know of others (NPC AI's word: "They say Col Fenner had a purse off somebody
//!   at the market."), what went missing off the shop boards and from the work set out, a
//!   scrap at the inn, a stranger who has been lending a hand about the place (the hero's own
//!   good deeds, as the Valley tells them), then the Valley's talk.
//! * **Turned away.** A household that knows the hero for a culprit (one of them has heard of
//!   their crime) won't have them: "We've heard what you did. Keep walking." Story word
//!   `shun`.
//!
//! As the gossips of the doorstep in the old town's long evenings (the Opies' *Children's
//! Games in Street and Playground*, Bruegel's street scenes), and the villagers on the benches
//! by their houses in Kingdom Come: Deliverance, who have heard what you did.

use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_npc::evening::{Evenings, Sitter};
use engine_npc::law::Crime;
use engine_npc::word::Word;
use engine_rpg::Reputation;

use crate::flow::hero;

/// The hero sits at a free bench seat from this near it (m, over the ground).
pub const SIT_REACH_M: f64 = 1.8;
/// A seat is taken if one sitting out sits this near it (m).
pub const TAKEN_M: f64 = 0.35;
/// Sat, the first news after this long (s), then one every [`TELL_S`], up to [`MOST_NEWS`].
pub const FIRST_S: f32 = 3.0;
pub const TELL_S: f32 = 7.0;
pub const MOST_NEWS: usize = 4;
/// The hero's good deeds the Valley tells of: done within this many game hours.
pub const DEEDS_H: f64 = 72.0;
const GUEST: &str = "rpg.doorstep_guest";
const WELCOME: [&str; 3] = [
    "Sit yourself down. Fine evening for it.",
    "There's room. Take the weight off.",
    "Evening. Sit, sit, the bench won't bite.",
];
const SHUN: [&str; 2] = [
    "We've heard what you did. Keep walking.",
    "Not at this door. We know about you.",
];
const GOODNIGHT: &str = "Well, that's us in. Goodnight to you.";
/// The Valley's talk, when there's no news (a stand-in until the story's own).
const VALLEY: [&str; 8] = [
    "The lake's down a hand this summer. Dace says the pike are hungry for it.",
    "Aldous wants the ditch along the gardens dug again before the rains. Again.",
    "The Halfbell caravans are late. Bad roads, or worse on them.",
    "Wolves on the ridge, the shepherd says. He's had the dogs in at night.",
    "There's a wedding in it before harvest, mark me. I've seen the way they look.",
    "Agnet's been at the shrine half the night. Something's troubling her.",
    "Rolf's put his loaf up a chit. Says the miller's put the flour up two.",
    "They say the old barrow on the hill hums of a still night. I don't go up there.",
];

/// The hero sat out: the house, the seat's use spot, the one who bade them sit, the news to
/// tell and how much is told, and the time since sitting and of the next telling (s).
#[derive(Debug, Clone, PartialEq)]
pub struct Sat {
    pub house: String,
    pub spot: Entity,
    pub host: Entity,
    pub news: Vec<String>,
    pub told: usize,
    pub t: f32,
    pub next: f32,
}

/// The hero's evenings out.
#[derive(Resource, Debug, Clone, Default)]
pub struct Doorstep {
    pub sat: Option<Sat>,
    /// (house, day) sat out with, and turned away from.
    pub visits: Vec<(String, u64)>,
    pub shunned: Vec<(String, u64)>,
    /// What was told the hero, in order.
    pub heard: Vec<String>,
}

/// The use point at the benches.
#[derive(Component, Debug, Clone, Copy)]
struct BenchPoint;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn first_name(world: &World, e: Entity) -> String {
    name_of(world, e)
        .split_whitespace()
        .next()
        .unwrap_or("Someone")
        .to_string()
}

fn today(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

/// "Hesse", "Hesse and Bryn", "Hesse, Bryn and Una".
pub fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The houses with folk sat out at them (sat down, not gone to call the children), and who.
pub fn sat_out(world: &World) -> Vec<(String, Vec<Sitter>)> {
    let Some(ev) = world.get_resource::<Evenings>() else {
        return Vec::new();
    };
    let mut out: Vec<(String, Vec<Sitter>)> = Vec::new();
    for s in ev.sitters.iter().filter(|s| s.sat.is_some() && !s.calling) {
        match out.iter_mut().find(|(h, _)| *h == s.at) {
            Some((_, v)) => v.push(s.clone()),
            None => out.push((s.at.clone(), vec![s.clone()])),
        }
    }
    out
}

/// The last free seat on `house`'s bench (where it is, the way it faces): NPC AI fills a
/// bench from its first seat, so a neighbour come over takes another.
pub fn free_seat(world: &World, house: &str, sitters: &[Sitter]) -> Option<(DVec3, DVec3)> {
    let ev = world.get_resource::<Evenings>()?;
    ev.benches
        .get(house)?
        .iter()
        .rfind(|(at, _)| sitters.iter().all(|s| flat(s.seat, *at) > TAKEN_M))
        .copied()
}

/// Whether any of `sitters` knows the hero for a culprit.
fn know_them(world: &World, sitters: &[Sitter], h: Entity) -> Option<Entity> {
    let word = world.get_resource::<Word>()?;
    sitters
        .iter()
        .find(|s| word.knows(s.who, h).is_some())
        .map(|s| s.who)
}

/// What one says of a crime someone did.
fn of_crime(name: &str, crime: Crime) -> String {
    match crime {
        Crime::Murder => format!("They say {name} killed a man. Bar your door tonight."),
        Crime::Assault => format!("{name} laid into somebody, I heard. Give them a wide berth."),
        Crime::Impersonation => {
            format!(
                "{name} went about in the watch's colours, bold as brass, till they were seen through."
            )
        }
        Crime::Trespass => format!("{name} was found where they'd no business, so they say."),
        Crime::Theft => {
            format!("They say {name} had something that wasn't theirs. Mind your purse.")
        }
    }
}

/// The evening's news at a house, as these neighbours would tell it the hero: crimes they
/// know of others, goods gone missing, a scrap at the inn, a stranger's good turns, then the
/// Valley's talk; at most [`MOST_NEWS`].
pub fn news(world: &World, house: &str, sitters: &[Sitter], h: Entity) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // What they know of others.
    if let Some(word) = world.get_resource::<Word>() {
        let mut told: Vec<Entity> = Vec::new();
        for (who, k) in &word.known {
            if k.culprit == h || told.contains(&k.culprit) || !sitters.iter().any(|s| s.who == *who)
            {
                continue;
            }
            told.push(k.culprit);
            out.push(of_crime(&name_of(world, k.culprit), k.crime));
        }
    }
    // Goods gone missing.
    if let Some(l) = world
        .get_resource::<crate::shopfront::Boards>()
        .and_then(|b| b.lifted.last())
    {
        let one = crate::shopfront::ITEMS
            .iter()
            .find(|(_, item, _)| *item == l.item)
            .map_or("something", |(_, _, one)| one);
        out.push(format!(
            "Somebody had {one} off {}'s board, broad day. Whatever next.",
            first_name(world, l.keeper)
        ));
    }
    if let Some(l) = world
        .get_resource::<crate::workfront::Workfront>()
        .and_then(|f| f.lifted.last())
    {
        out.push(format!(
            "Somebody's been at {}'s work while it stood out. Took one, bold as you like.",
            first_name(world, l.maker)
        ));
    }
    // A scrap at the inn.
    if let Some(b) = world
        .get_resource::<engine_npc::tavern::Taverns>()
        .and_then(|t| t.brawls.last())
    {
        out.push(format!(
            "There was a scrap at the inn. {} and {}, over nothing, as ever.",
            first_name(world, b.fighters[0]),
            first_name(world, b.fighters[1])
        ));
    }
    // The hero's good turns, as the Valley tells them.
    let now_h = world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.total_hours());
    let helped = world.get::<Reputation>(h).is_some_and(|r| {
        r.deeds.iter().any(|d| {
            matches!(d.kind.as_str(), "help" | "heal" | "rescue" | "defend")
                && now_h - d.at_h <= DEEDS_H
        })
    });
    if helped {
        out.push(
            "There's a stranger been lending folk a hand about the place. Good to see, that."
                .to_string(),
        );
    }
    // The Valley's talk, a different turn each evening and house.
    let day = today(world);
    let start = (day as usize).wrapping_add(house.len() * 3) % VALLEY.len();
    let mut k = 0;
    while out.len() < MOST_NEWS && k < VALLEY.len() {
        out.push(VALLEY[(start + k) % VALLEY.len()].to_string());
        k += 1;
    }
    out.truncate(MOST_NEWS);
    out
}

/// The house the hero could sit out at now, its sitters and the free seat.
fn bench_near(world: &World, me: DVec3) -> Option<(String, Vec<Sitter>, (DVec3, DVec3))> {
    sat_out(world)
        .into_iter()
        .filter_map(|(house, v)| {
            let seat = free_seat(world, &house, &v)?;
            (flat(seat.0, me) <= SIT_REACH_M).then_some((house, v, seat))
        })
        .min_by(|a, b| flat(a.2.0, me).total_cmp(&flat(b.2.0, me)))
}

fn say(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

/// The hero sits out with the household at the bench near them; one of them who knows the hero
/// for a culprit turns them away instead. False with no bench with room near, the hero sat or
/// busy, or turned away.
pub fn sit_out(world: &mut World, h: Entity) -> bool {
    if world.resource::<Doorstep>().sat.is_some() || crate::dining::seated(world, h) {
        return false;
    }
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((house, sitters, (at, face))) = bench_near(world, me) else {
        return false;
    };
    let day = today(world);
    if let Some(who) = know_them(world, &sitters, h) {
        let n = world.resource::<Doorstep>().shunned.len();
        say(world, who, h, SHUN[n % SHUN.len()]);
        world.write_message(StoryEvent {
            kind: "shun".into(),
            actor: Some(who),
            target: Some(h),
            place: house.clone(),
            ..Default::default()
        });
        world.resource_mut::<Doorstep>().shunned.push((house, day));
        return false;
    }
    let f = face.as_vec3();
    let t =
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y((-f.x).atan2(-f.z)));
    let spot = world
        .spawn((
            Name::new(format!("{house} bench, the hero's seat")),
            t,
            GlobalTransform::from(t),
            UseSpot {
                kind: SpotKind::Chair,
                owner: GUEST.into(),
                hours: [0.0, 0.0],
                action: "sit".into(),
                room: crate::village::LANE.into(),
            },
        ))
        .id();
    if !crate::dining::sit(world, h, spot) {
        world.despawn(spot);
        return false;
    }
    let host = sitters[0].who;
    let news = news(world, &house, &sitters, h);
    let n = world.resource::<Doorstep>().visits.len();
    say(world, host, h, WELCOME[n % WELCOME.len()]);
    world.write_message(StoryEvent {
        kind: "sat_out".into(),
        actor: Some(h),
        target: Some(host),
        place: house.clone(),
        ..Default::default()
    });
    let mut d = world.resource_mut::<Doorstep>();
    d.visits.push((house.clone(), day));
    d.sat = Some(Sat {
        house,
        spot,
        host,
        news,
        told: 0,
        t: 0.0,
        next: FIRST_S,
    });
    true
}

/// Sat out: the news told by turns; up when the hero gets up, or when the household goes in
/// (`Update`).
fn talk(world: &mut World) {
    let Some(mut s) = world.resource::<Doorstep>().sat.clone() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.resource_mut::<Doorstep>().sat = None;
        return;
    };
    let seat = world.get::<crate::dining::Seated>(h).cloned();
    match seat {
        // Still sat on the bench.
        Some(st) if st.spot == s.spot && st.up.is_none() => {}
        // Getting up: wait until they stand.
        Some(st) if st.spot == s.spot => return,
        // Stood up (or sat elsewhere): the seat goes.
        _ => {
            world.despawn(s.spot);
            world.resource_mut::<Doorstep>().sat = None;
            return;
        }
    }
    let here: Vec<Sitter> = sat_out(world)
        .into_iter()
        .find(|(house, _)| *house == s.house)
        .map(|(_, v)| v)
        .unwrap_or_default();
    if here.is_empty() {
        // The household gone in.
        say(world, s.host, h, GOODNIGHT);
        crate::dining::get_up(world, h);
        world.resource_mut::<Doorstep>().sat = Some(Sat {
            told: s.news.len(),
            ..s
        });
        return;
    }
    s.t += world.resource::<Time>().delta_secs();
    if s.t >= s.next && s.told < s.news.len() {
        let talker = world
            .get_resource::<Evenings>()
            .and_then(|e| e.talker(&s.house))
            .filter(|t| here.iter().any(|x| x.who == *t))
            .unwrap_or(here[s.told % here.len()].who);
        let line = s.news[s.told].clone();
        say(world, talker, h, &line);
        world.write_message(StoryEvent {
            kind: "news".into(),
            actor: Some(talker),
            target: Some(h),
            place: s.house.clone(),
            ..Default::default()
        });
        world.resource_mut::<Doorstep>().heard.push(line);
        s.told += 1;
        s.next = s.t + TELL_S;
    }
    world.resource_mut::<Doorstep>().sat = Some(s);
}

/// What the hero may do at a bench now; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(String, DVec3, f32)> {
    if world.resource::<Doorstep>().sat.is_some() {
        return None;
    }
    let h = hero(world)?;
    if crate::dining::seated(world, h) {
        return None;
    }
    let me = pos(world, h)?;
    let (_, sitters, (at, _)) = bench_near(world, me)?;
    let names: Vec<String> = sitters.iter().map(|s| first_name(world, s.who)).collect();
    Some((
        format!("Sit out with {}", and_list(&names)),
        at + DVec3::Y * 0.9,
        2.4,
    ))
}

/// The use point at the benches: one prompt at a time (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<BenchPoint>>()
        .iter(world)
        .next();
    let e = match (found, &want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("doorstep bench use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                BenchPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new("Sit out").reach(2.4)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some((_, at, _)) = &want {
        let t = Transform::from_translation(*at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let on = want.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
        if let Some((verb, _, reach)) = want {
            if i.verb != verb {
                i.verb = verb;
            }
            if i.reach_m != reach {
                i.reach_m = reach;
            }
        }
    }
}

/// The use key on the benches' use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<(), With<BenchPoint>>,
) {
    for u in used.read() {
        if points.get(u.target).is_err() {
            continue;
        }
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) == Some(actor) && !sit_out(world, actor) {
                tracing::debug!("doorstep: not sat out");
            }
        });
    }
}

/// Who sits out where, and the hero's evenings, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let houses: Vec<String> = sat_out(world)
        .iter()
        .map(|(house, v)| {
            let seats = world
                .get_resource::<Evenings>()
                .and_then(|e| e.benches.get(house).map(Vec::len))
                .unwrap_or(0);
            format!("{house}: {} sat, {seats} bench seats", v.len())
        })
        .collect();
    let d = world.resource::<Doorstep>().clone();
    let offered = offer(world).map(|o| o.0);
    format!(
        "sat out {houses:?}; hero sat {:?}, visits {:?}, shunned {:?}, heard {:?}, offered \
         {offered:?}",
        d.sat.as_ref().map(|s| (&s.house, s.told, s.news.len())),
        d.visits,
        d.shunned,
        d.heard
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Doorstep>()
        .add_systems(Update, (prompts, use_point, talk).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_listed_as_one_would_say_them() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(and_list(&n(&[])), "");
        assert_eq!(and_list(&n(&["Hesse"])), "Hesse");
        assert_eq!(and_list(&n(&["Hesse", "Bryn"])), "Hesse and Bryn");
        assert_eq!(
            and_list(&n(&["Hesse", "Bryn", "Una"])),
            "Hesse, Bryn and Una"
        );
    }

    /// With nothing happened, a house still has its evening's talk, a different turn on
    /// another evening; a crime known is told by name.
    #[test]
    fn the_news_is_the_valleys_talk_and_what_they_know() {
        let mut world = World::new();
        let h = world.spawn(Name::new("Hero")).id();
        let col = world.spawn(Name::new("Col Fenner")).id();
        let hesse = world.spawn(Name::new("Hesse Holm")).id();
        let sitter = Sitter {
            who: hesse,
            home: "westend.holm".into(),
            at: "westend.holm".into(),
            seat: DVec3::ZERO,
            face: DVec3::Z,
            sat: Some(0.0),
            since: 0.0,
            visit_until: None,
            calling: false,
            bench: true,
        };
        let quiet = news(&world, "westend.holm", std::slice::from_ref(&sitter), h);
        assert_eq!(quiet.len(), MOST_NEWS);
        assert!(quiet.iter().all(|l| VALLEY.contains(&l.as_str())));
        let mut word = Word::default();
        let known = engine_npc::word::Known {
            culprit: col,
            crime: Crime::Theft,
            firsthand: false,
            since: 0.0,
        };
        word.learn(hesse, known);
        // What they know of the hero is not news to tell the hero.
        word.learn(
            hesse,
            engine_npc::word::Known {
                culprit: h,
                ..known
            },
        );
        world.insert_resource(word);
        let told = news(&world, "westend.holm", std::slice::from_ref(&sitter), h);
        assert!(told[0].contains("Col Fenner"), "{told:?}");
        assert_eq!(told.len(), MOST_NEWS);
        assert!(!told.iter().any(|l| l.contains("Hero")), "{told:?}");
    }
}
