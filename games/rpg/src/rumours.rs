//! Rumours: the Valley's old folk and its innkeeper tell of the places round it, and what is
//! told goes on the map.
//!
//! The Valley has places worth the walk that nothing in the game pointed the hero to: the
//! Barrows of Ruthven on the lake flats, the wolves' den and the smugglers' cut in the low hills
//! past it, Old Sorrel's camp in the Burnt Mill. None of them was on the map. Now:
//!
//! * **The old folk's bench.** Of a fine morning or after dinner the Valley's old go out to a
//!   bench in the lane and talk over the old days ([`engine_npc::daybench`]; Old Bryn Penn is
//!   one of them now). "Sit with Old Bryn": the hero sits beside them (the dining module's
//!   sitting) and every [`TELL_S`] the one whose turn it is tells the next of their tales
//!   ([`tales`]): the Valley as it was, and between, what they know of the places round it.
//!   When they go in, so does the hero. Story word `sat_with_the_old`.
//! * **News of the road.** "Ask Wenna for news of the road": the innkeeper tells what the
//!   carters and drovers bring in, a line at a time.
//! * **Heard of.** A place told of goes on the map (the local map and the minimap's badges)
//!   by its name, with the toast "Heard of ..."; story word `rumour`, the place its id.
//! * **Found.** Walking within [`FOUND_M`] of one of these places, heard of or not, finds it:
//!   on the map if it wasn't, the toast "Found ...", [`FOUND_XP`] experience, story word
//!   `place_found`.
//!
//! What was heard and found is kept in saves ([`Rumours`]). The tales and what they tell are
//! STAND-IN words until the story's own.
//!
//! As the rumours of the inn in Morrowind and Skyrim ("Heard any rumours?" puts the place on
//! the map) and the old men on the bench who remember where the old kings lie, of every
//! village tale (George Ewart Evans, *Ask the Fellows Who Cut the Hay*, 1956).

use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_npc::daybench::{Bencher, Daybench};
use engine_npc::street::Street;
use engine_ui::localmap::{LocalMap, MapPlace};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::flow::hero;
use crate::stage::Site;

/// A bench seat within this of the hero is offered (m).
pub const SIT_REACH_M: f64 = 1.8;
/// A seat this near one sat on it is taken (m).
pub const TAKEN_M: f64 = 0.35;
/// The first tale this long after sitting down (s), the next this long after (s).
pub const FIRST_S: f32 = 3.0;
pub const TELL_S: f32 = 7.5;
/// The innkeeper is asked from within this (m).
pub const ASK_M: f64 = 2.6;
/// A place is found within this of its middle (m), and is worth this much experience.
pub const FOUND_M: f64 = 30.0;
pub const FOUND_XP: f64 = 10.0;
/// The innkeeper's record id.
pub const INNKEEPER: &str = "innkeeper";
const GUEST: &str = "rpg.oldfolk_guest";
/// Said as the hero sits down.
const WELCOME: [&str; 2] = [
    "Sit down, sit down. There's room for a young back.",
    "You'll be wanting a tale, I suppose. Everybody does.",
];
/// Said once the tales are told and the hero sits on.
const ALL_TOLD: &str = "That's all I've got today. Come and sit again; I'll think of more.";
/// Said as the old folk go in.
const GOING_IN: &str = "Well. These old bones want the fire. Mind how you go.";
/// The innkeeper, with nothing new.
const NOTHING_NEW: &str =
    "Nothing new on the road, love. Ask me again when the carters come through.";

/// The old folk's tales of the Valley as it was, told between what they know of its places
/// (STAND-IN).
pub const TALES: [&str; 4] = [
    "Halfbell had two bells once. The other cracked the night the river rose, and they never cast another.",
    "The winter the lake froze, we walked across to the hills on the ice. My father carried me on his back the last of it.",
    "There were wolves at the fold every spring when I was small. There always are. The dogs were bigger then.",
    "The reeve's father wouldn't have a lantern on the lane. Said honest folk were abed by dark.",
];

/// A place the Valley tells of: its id, its name on the map and the map's mark for it,
/// where its middle is (in the farm's frame), who tells of it (the old folk, the innkeeper)
/// and what they say, a line a turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rumour {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub at: DVec3,
    pub old: bool,
    pub inn: bool,
    pub told: &'static [&'static str],
}

/// The places (STAND-IN words).
pub static RUMOURS: [Rumour; 4] = [
    Rumour {
        id: crate::barrow::ID,
        name: "The Barrows of Ruthven",
        icon: "gilt_poi_barrow",
        at: crate::barrow::BARROW,
        old: true,
        inn: false,
        told: &[
            "When I was a girl they said the old kings of Ruthven lie under the long mound on the lake flats, south past the farm, their swords on their breasts.",
            "There's diggers out there of a night now, with shaded lanterns. Robbers. They'll wake what's sleeping, you mark me.",
        ],
    },
    Rumour {
        id: "burnt_mill",
        name: "Old Sorrel's camp",
        icon: "gilt_poi_ruin",
        at: crate::mill::MILL,
        old: true,
        inn: false,
        told: &[
            "The mill above the falls burnt the winter I was wed. Nobody would build it again; they said the miller's luck went up with the roof.",
            "Old Sorrel sleeps in its cellar now, behind a wall of flour sacks, with a strongbox she never lets out of her sight.",
        ],
    },
    Rumour {
        id: "hollowfang_den",
        name: "Hollowfang Den",
        icon: "gilt_poi_den",
        at: crate::cave::CAVES[0].at,
        old: false,
        inn: true,
        told: &[
            "The wolves that have the Ostrows' sheep come down from a den in the low hills, south past the barrow. Hollowfang, the shepherds call it.",
            "Nobody goes in that wants to come out. There's iron in that rock, mind; the old miners knew it.",
        ],
    },
    Rumour {
        id: "smugglers_cut",
        name: "The Smugglers' Cut",
        icon: "gilt_poi_cut",
        at: crate::cave::CAVES[1].at,
        old: false,
        inn: true,
        told: &[
            "Boats put in on the lake shore under the hills of a dark night, and whatever they carry goes up into the rock.",
            "A cut, they say, with a gate in it, and a river pirate's strongbox at the end. Not that I'd know.",
        ],
    },
];

/// What the hero has heard and found, saved: (place, day heard, who told it), and the places
/// found.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rumours {
    pub heard: Vec<(String, u64, String)>,
    pub found: Vec<String>,
}

impl Rumours {
    pub fn heard_of(&self, id: &str) -> bool {
        self.heard.iter().any(|(h, ..)| h == id)
    }

    pub fn found(&self, id: &str) -> bool {
        self.found.iter().any(|f| f == id)
    }

    /// On the map: heard of or found.
    pub fn known(&self, id: &str) -> bool {
        self.heard_of(id) || self.found(id)
    }
}

/// A telling under way: who tells, the lines left (each with the place it tells of, when its
/// last), how many are said, and the time since it began and of the next line (s).
#[derive(Debug, Clone, PartialEq)]
pub struct Telling {
    pub teller: Entity,
    pub lines: Vec<(String, Option<&'static str>)>,
    pub said: usize,
    pub t: f32,
    pub next: f32,
}

/// The hero sat with the old folk: the bench, the seat's use spot.
#[derive(Debug, Clone, PartialEq)]
pub struct Sat {
    pub bench: usize,
    pub spot: Entity,
}

/// The tellings under way.
#[derive(Resource, Debug, Clone, Default)]
pub struct Tales {
    pub sat: Option<Sat>,
    pub telling: Option<Telling>,
    /// Sittings with the old folk, by day.
    pub sittings: Vec<u64>,
    /// Lines said, in order (for the tour's log).
    pub said: Vec<String>,
}

/// The use points: the bench's and the innkeeper's.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Point {
    Bench,
    Inn,
}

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

/// What the Valley calls them: "Old Bryn", "Wenna".
pub fn called(name: &str) -> String {
    let w: Vec<&str> = name.split_whitespace().collect();
    match w.as_slice() {
        [] => "Someone".to_string(),
        [title @ ("Old" | "Mother" | "Father" | "Young"), first, ..] => format!("{title} {first}"),
        [first, ..] => (*first).to_string(),
    }
}

fn today(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

/// The place `id`.
pub fn rumour(id: &str) -> Option<&'static Rumour> {
    RUMOURS.iter().find(|r| r.id == id)
}

/// Where a place's middle is in the world.
pub fn place_at(world: &World, r: &Rumour) -> DVec3 {
    world
        .get_resource::<Site>()
        .copied()
        .unwrap_or_default()
        .at(r.at)
}

/// The old folk's tales for a sitting: the Valley as it was, with what they know of the
/// places the hero hasn't heard of between (a place's lines one after another, the last
/// marked with it). Another day starts on another tale.
pub fn tales(rumours: &Rumours, day: u64) -> Vec<(String, Option<&'static str>)> {
    let mut out: Vec<(String, Option<&'static str>)> = Vec::new();
    let places: Vec<&Rumour> = RUMOURS
        .iter()
        .filter(|r| r.old && !rumours.known(r.id))
        .collect();
    let n = TALES.len();
    let first = (day as usize) % n;
    for k in 0..=places.len() {
        out.push((TALES[(first + k) % n].to_string(), None));
        if let Some(r) = places.get(k) {
            let last = r.told.len().saturating_sub(1);
            for (i, line) in r.told.iter().enumerate() {
                out.push(((*line).to_string(), (i == last).then_some(r.id)));
            }
        }
    }
    out
}

/// The innkeeper's news: the next place of theirs the hero hasn't heard of, or nothing new.
pub fn news_of_the_road(rumours: &Rumours) -> Vec<(String, Option<&'static str>)> {
    match RUMOURS.iter().find(|r| r.inn && !rumours.known(r.id)) {
        Some(r) => {
            let last = r.told.len().saturating_sub(1);
            r.told
                .iter()
                .enumerate()
                .map(|(i, l)| ((*l).to_string(), (i == last).then_some(r.id)))
                .collect()
        }
        None => vec![(NOTHING_NEW.to_string(), None)],
    }
}

/// The old folk sat on their benches now, by bench (sat down, not on their way).
pub fn on_the_benches(world: &World) -> Vec<(usize, Vec<Bencher>)> {
    let Some(d) = world.get_resource::<Daybench>() else {
        return Vec::new();
    };
    let mut out: Vec<(usize, Vec<Bencher>)> = Vec::new();
    for s in d.sitters.iter().filter(|s| s.sat.is_some()) {
        match out.iter_mut().find(|(b, _)| *b == s.bench) {
            Some((_, v)) => v.push(s.clone()),
            None => out.push((s.bench, vec![s.clone()])),
        }
    }
    out
}

/// The free seat beside those sat on `bench` (where it is, the way it faces).
pub fn free_seat(world: &World, bench: usize, sitters: &[Bencher]) -> Option<(DVec3, DVec3)> {
    let street = world.get_resource::<Street>()?;
    let first = sitters.first()?.seat;
    street
        .pieces
        .get(bench)?
        .seats()
        .into_iter()
        .filter(|(at, _)| sitters.iter().all(|s| flat(s.seat, *at) > TAKEN_M))
        .min_by(|a, b| flat(a.0, first).total_cmp(&flat(b.0, first)))
}

fn bench_near(world: &World, me: DVec3) -> Option<(usize, Vec<Bencher>, (DVec3, DVec3))> {
    on_the_benches(world)
        .into_iter()
        .filter_map(|(bench, v)| {
            let seat = free_seat(world, bench, &v)?;
            (flat(seat.0, me) <= SIT_REACH_M).then_some((bench, v, seat))
        })
        .min_by(|a, b| flat(a.2.0, me).total_cmp(&flat(b.2.0, me)))
}

/// The innkeeper, if about.
fn innkeeper(world: &mut World) -> Option<Entity> {
    let mut q = world.query::<(Entity, &crate::people::Person)>();
    q.iter(world)
        .find(|(_, p)| p.id == INNKEEPER)
        .map(|(e, _)| e)
}

fn say(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

fn toast(world: &mut World, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Info,
            "scroll",
            title,
            text,
            3.2,
        );
    }
}

/// The hero has heard of place `id` from `teller`: on the map, the toast, the story told.
/// False if it was known already.
pub fn hear(world: &mut World, id: &str, teller: Entity) -> bool {
    let Some(r) = rumour(id) else {
        return false;
    };
    if world.resource::<Rumours>().known(id) {
        return false;
    }
    let day = today(world);
    let who = name_of(world, teller);
    world
        .resource_mut::<Rumours>()
        .heard
        .push((id.to_string(), day, who));
    toast(world, &format!("Heard of {}", r.name), "Marked on your map");
    let h = hero(world);
    world.write_message(StoryEvent {
        kind: "rumour".into(),
        actor: Some(teller),
        target: h,
        place: id.to_string(),
        ..Default::default()
    });
    true
}

/// The hero sits with the old folk on the bench near them. False with no bench with room
/// near, or the hero sat or busy.
pub fn sit_with(world: &mut World, h: Entity) -> bool {
    if world.resource::<Tales>().sat.is_some() || crate::dining::seated(world, h) {
        return false;
    }
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((bench, sitters, (at, face))) = bench_near(world, me) else {
        return false;
    };
    let f = face.as_vec3();
    let t =
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y((-f.x).atan2(-f.z)));
    let spot = world
        .spawn((
            Name::new("the old folk's bench, the hero's seat"),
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
    let teller = sitters[0].who;
    let day = today(world);
    let n = world.resource::<Tales>().sittings.len();
    say(world, teller, h, WELCOME[n % WELCOME.len()]);
    world.write_message(StoryEvent {
        kind: "sat_with_the_old".into(),
        actor: Some(h),
        target: Some(teller),
        place: crate::village::LANE.into(),
        ..Default::default()
    });
    let lines = tales(world.resource::<Rumours>(), day);
    let mut tl = world.resource_mut::<Tales>();
    tl.sittings.push(day);
    tl.sat = Some(Sat { bench, spot });
    tl.telling = Some(Telling {
        teller,
        lines,
        said: 0,
        t: 0.0,
        next: FIRST_S,
    });
    true
}

/// The hero asks the innkeeper for news of the road. False with the innkeeper not near, or
/// a telling under way.
pub fn ask_the_road(world: &mut World, h: Entity) -> bool {
    if world.resource::<Tales>().telling.is_some() {
        return false;
    }
    let (Some(me), Some(k)) = (pos(world, h), innkeeper(world)) else {
        return false;
    };
    if pos(world, k).is_none_or(|at| flat(at, me) > ASK_M) {
        return false;
    }
    crate::flow::face(world, h, (pos(world, k).unwrap_or(me) - me).as_vec3());
    world.write_message(StoryEvent {
        kind: "asked_news".into(),
        actor: Some(h),
        target: Some(k),
        place: "tavern".into(),
        ..Default::default()
    });
    let lines = news_of_the_road(world.resource::<Rumours>());
    world.resource_mut::<Tales>().telling = Some(Telling {
        teller: k,
        lines,
        said: 0,
        t: 0.0,
        next: 0.6,
    });
    true
}

/// The tellings, a line a turn; the hero up from the bench when they get up, or when the old
/// folk go in (`Update`).
fn tell(world: &mut World) {
    let Some(h) = hero(world) else {
        let mut tl = world.resource_mut::<Tales>();
        tl.sat = None;
        tl.telling = None;
        return;
    };
    if let Some(s) = world.resource::<Tales>().sat.clone() {
        let seat = world.get::<crate::dining::Seated>(h).cloned();
        match seat {
            Some(st) if st.spot == s.spot && st.up.is_none() => {}
            // Getting up: wait until they stand.
            Some(st) if st.spot == s.spot => return,
            // Stood up (or sat elsewhere): the seat goes, and the tale with it.
            _ => {
                world.despawn(s.spot);
                let mut tl = world.resource_mut::<Tales>();
                tl.sat = None;
                tl.telling = None;
                return;
            }
        }
        let here: Vec<Bencher> = on_the_benches(world)
            .into_iter()
            .find(|(b, _)| *b == s.bench)
            .map(|(_, v)| v)
            .unwrap_or_default();
        if here.is_empty() {
            let teller = world.resource::<Tales>().telling.as_ref().map(|t| t.teller);
            if let Some(t) = teller {
                say(world, t, h, GOING_IN);
            }
            crate::dining::get_up(world, h);
            world.resource_mut::<Tales>().telling = None;
            return;
        }
        // The one whose turn it is tells (the bench's talker, or the first sat).
        let talker = world
            .get_resource::<Daybench>()
            .and_then(|d| d.talker(s.bench))
            .filter(|t| here.iter().any(|x| x.who == *t))
            .unwrap_or(here[0].who);
        if let Some(t) = world.resource_mut::<Tales>().telling.as_mut() {
            t.teller = talker;
        }
    }
    let Some(mut t) = world.resource::<Tales>().telling.clone() else {
        return;
    };
    t.t += world.resource::<Time>().delta_secs();
    if t.t < t.next {
        world.resource_mut::<Tales>().telling = Some(t);
        return;
    }
    let Some((line, place)) = t.lines.get(t.said).cloned() else {
        // All told: the bench says so once; the innkeeper's telling ends.
        let sat = world.resource::<Tales>().sat.is_some();
        if sat {
            say(world, t.teller, h, ALL_TOLD);
            t.lines.push((String::new(), None));
            t.said = t.lines.len();
            t.next = f32::INFINITY;
            world.resource_mut::<Tales>().telling = Some(t);
        } else {
            world.resource_mut::<Tales>().telling = None;
        }
        return;
    };
    say(world, t.teller, h, &line);
    world.resource_mut::<Tales>().said.push(line);
    if let Some(id) = place {
        hear(world, id, t.teller);
    }
    t.said += 1;
    t.next = t.t + TELL_S;
    world.resource_mut::<Tales>().telling = Some(t);
}

/// Every place heard of or found on the map (`Update`, each second or so).
fn on_the_map(world: &mut World, mut next: Local<f32>) {
    let dt = world.resource::<Time>().delta_secs();
    *next -= dt;
    if *next > 0.0 || !world.contains_resource::<LocalMap>() {
        return;
    }
    *next = 1.0;
    let places: Vec<MapPlace> = {
        let r = world.resource::<Rumours>();
        RUMOURS
            .iter()
            .filter(|x| r.known(x.id))
            .map(|x| {
                let p = place_at(world, x);
                MapPlace {
                    name: x.name.to_string(),
                    icon: x.icon.to_string(),
                    at: [p.x, p.z],
                    discovered: true,
                    rumoured: !r.found(x.id),
                }
            })
            .collect()
    };
    // Add what is new and bring the rest up to date (a place heard of, then found).
    let mut map = world.resource_mut::<LocalMap>();
    for p in places {
        match map.places.iter_mut().find(|q| q.name == p.name) {
            Some(q) if *q != p => *q = p,
            Some(_) => {}
            None => map.places.push(p),
        }
    }
}

/// The places the hero walks near, found (`Update`, every half second).
fn find(world: &mut World, mut next: Local<f32>) {
    let dt = world.resource::<Time>().delta_secs();
    *next -= dt;
    if *next > 0.0 {
        return;
    }
    *next = 0.5;
    let Some(h) = hero(world) else {
        return;
    };
    let Some(me) = pos(world, h) else {
        return;
    };
    let near = RUMOURS.iter().find(|r| {
        !world.resource::<Rumours>().found(r.id) && flat(place_at(world, r), me) <= FOUND_M
    });
    let Some(r) = near.copied() else {
        return;
    };
    world.resource_mut::<Rumours>().found.push(r.id.to_string());
    toast(world, &format!("Found {}", r.name), "On your map");
    if let Err(e) = engine::core::registry::call_api(
        world,
        "rpg.grant_xp",
        json!({"who": h.to_bits(), "xp": FOUND_XP}),
    ) {
        tracing::debug!("rumours: rpg.grant_xp: {e}");
    }
    world.write_message(StoryEvent {
        kind: "place_found".into(),
        actor: Some(h),
        place: r.id.to_string(),
        ..Default::default()
    });
}

/// What the hero may do now: the use point, its verb, where it goes and from how far.
fn offer(world: &mut World) -> Option<(Point, String, DVec3, f32)> {
    let tl = world.resource::<Tales>();
    if tl.sat.is_some() || tl.telling.is_some() {
        return None;
    }
    let h = hero(world)?;
    if crate::dining::seated(world, h) {
        return None;
    }
    let me = pos(world, h)?;
    if let Some((_, sitters, (at, _))) = bench_near(world, me) {
        let mut names: Vec<String> = sitters
            .iter()
            .map(|s| called(&name_of(world, s.who)))
            .collect();
        names.dedup();
        return Some((
            Point::Bench,
            format!("Sit with {}", crate::doorstep::and_list(&names)),
            at + DVec3::Y * 0.9,
            2.4,
        ));
    }
    let k = innkeeper(world)?;
    let at = pos(world, k)?;
    (flat(at, me) <= ASK_M).then(|| {
        (
            Point::Inn,
            format!("Ask {} for news of the road", called(&name_of(world, k))),
            at + DVec3::Y * 1.2,
            ASK_M as f32 + 0.4,
        )
    })
}

/// The use points: one prompt at a time, each where it is offered (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found: Vec<(Entity, Point)> = world
        .query::<(Entity, &Point)>()
        .iter(world)
        .map(|(e, p)| (e, *p))
        .collect();
    for kind in [Point::Bench, Point::Inn] {
        let mine = want.as_ref().filter(|w| w.0 == kind);
        let e = match (found.iter().find(|f| f.1 == kind), mine) {
            (Some((e, _)), _) => *e,
            (None, Some(_)) => world
                .spawn((
                    Name::new("rumours use point"),
                    Transform::IDENTITY,
                    GlobalTransform::IDENTITY,
                    kind,
                    Interactable {
                        enabled: false,
                        ..Interactable::new("Listen").reach(2.4)
                    },
                ))
                .id(),
            (None, None) => continue,
        };
        if let Some((_, _, at, _)) = mine {
            let t = Transform::from_translation(*at);
            world.entity_mut(e).insert((t, GlobalTransform::from(t)));
        }
        if let Some(mut i) = world.get_mut::<Interactable>(e) {
            let on = mine.is_some();
            if i.enabled != on {
                i.enabled = on;
            }
            if let Some((_, verb, _, reach)) = mine {
                if i.verb != *verb {
                    i.verb = verb.clone();
                }
                if i.reach_m != *reach {
                    i.reach_m = *reach;
                }
            }
        }
    }
}

/// The use key on the points (`Update`).
fn use_point(mut commands: Commands, mut used: MessageReader<Interact>, points: Query<&Point>) {
    for u in used.read() {
        let Ok(&kind) = points.get(u.target) else {
            continue;
        };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            let done = match kind {
                Point::Bench => sit_with(world, actor),
                Point::Inn => ask_the_road(world, actor),
            };
            if !done {
                tracing::debug!("rumours: {kind:?} not done");
            }
        });
    }
}

/// The old folk out, the tellings and what the hero has heard and found, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let benches: Vec<String> = on_the_benches(world)
        .iter()
        .map(|(b, v)| {
            let names: Vec<String> = v.iter().map(|s| name_of(world, s.who)).collect();
            format!("bench {b}: {names:?}")
        })
        .collect();
    let going = world
        .get_resource::<Daybench>()
        .map_or(0, |d| d.sitters.iter().filter(|s| s.sat.is_none()).count());
    let tl = world.resource::<Tales>().clone();
    let r = world.resource::<Rumours>().clone();
    let on_map: Vec<String> = world
        .get_resource::<LocalMap>()
        .map(|m| {
            m.places
                .iter()
                .filter(|p| RUMOURS.iter().any(|x| x.name == p.name))
                .map(|p| format!("{} {:?}", p.name, p.at))
                .collect()
        })
        .unwrap_or_default();
    let offered = offer(world).map(|o| o.1);
    format!(
        "benches {benches:?} ({going} on their way); sat {:?}, telling {:?}, said {}; heard \
         {:?}, found {:?}, on the map {on_map:?}; offered {offered:?}",
        tl.sat.as_ref().map(|s| s.bench),
        tl.telling.as_ref().map(|t| (t.said, t.lines.len())),
        tl.said.len(),
        r.heard,
        r.found,
    )
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<Rumours>()
        .init_resource::<Tales>()
        .save_resource::<Rumours>()
        .add_systems(Update, (prompts, use_point, tell, on_the_map, find).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_valley_calls_its_folk_by_their_first_names() {
        assert_eq!(called("Old Bryn Penn"), "Old Bryn");
        assert_eq!(called("Wenna Kell"), "Wenna");
        assert_eq!(called("Mother Agnet"), "Mother Agnet");
        assert_eq!(called(""), "Someone");
    }

    /// The old folk tell of each of their places not yet heard of, between their tales; the
    /// last line of a place marks it. Heard ones are left out, and the innkeeper has hers.
    #[test]
    fn the_tales_tell_of_the_places_not_yet_heard_of() {
        let mut r = Rumours::default();
        let t = tales(&r, 3);
        let old: Vec<&str> = RUMOURS.iter().filter(|x| x.old).map(|x| x.id).collect();
        let marked: Vec<&str> = t.iter().filter_map(|l| l.1).collect();
        assert_eq!(marked, old);
        assert_eq!(t.first().map(|l| l.1), Some(None));
        assert!(TALES.contains(&t[0].0.as_str()));
        r.heard
            .push((old[0].to_string(), 3, "Old Bryn Penn".into()));
        assert!(!tales(&r, 3).iter().any(|l| l.1 == Some(old[0])));
        let news = news_of_the_road(&r);
        assert_eq!(news.last().and_then(|l| l.1), Some("hollowfang_den"));
        r.found.push("hollowfang_den".into());
        r.found.push("smugglers_cut".into());
        assert_eq!(news_of_the_road(&r), vec![(NOTHING_NEW.to_string(), None)]);
    }

    /// The places are where the game builds them: the barrow's and the caves' middles, the
    /// mill's.
    #[test]
    fn the_places_are_the_valleys_own() {
        assert_eq!(
            rumour(crate::barrow::ID).map(|r| r.at),
            Some(crate::barrow::BARROW)
        );
        assert_eq!(
            rumour("hollowfang_den").map(|r| r.at),
            Some(crate::cave::CAVES[0].at)
        );
        assert_eq!(crate::cave::CAVES[0].id, "hollowfang_den");
        assert_eq!(crate::cave::CAVES[1].id, "smugglers_cut");
        assert!(
            RUMOURS
                .iter()
                .all(|r| !r.told.is_empty() && (r.old || r.inn))
        );
    }
}
