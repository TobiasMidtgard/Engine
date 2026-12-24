//! Wash day in the West End, a hand with the pegs, and a shirt off the line.
//!
//! * **Wash day.** On the first day of the week NPC AI's households wash
//!   ([`engine_npc::laundry`]): the one who keeps house carries the washing out in a basket,
//!   kneels at the green's well and beats it, pegs it out on a line beside the house, and takes
//!   it in again in the afternoon, or in a hurry when it rains. Nobody in the Valley kept house
//!   (NPC AI's group `trade.homemaker`), so wash day never came: the spinner, the weaver, the
//!   baker's wife, the reeve's mother, the laundress's daughter and the healer keep house now
//!   ([`HOMEMAKERS`], people.json), each at home that morning.
//! * **A hand with the pegs.** By one pegging out, "Help peg out the washing": the hero takes a
//!   piece from her basket and pegs it on the line beside her (the animation's `hang`), and she
//!   thanks them; the party sees a hand lent (`help`). Once a wash.
//! * **Off the line.** Washing out on a line with nobody at it, "Take the shirt" by a shirt or a
//!   smock: the hero unpegs it (the animation's `take_in`) and has a linen shirt
//!   ([`SHIRT`]), the household's, stolen. It passes in a crowd as nobody in particular (a
//!   disguise, as a hood is), anyone who saw it taken tells the law (`crime`), and the household
//!   knows it on the hero ([`crate::owned`]). Taking the washing in, the washer finds it gone
//!   ("Someone's had our shirt off the line!") and word of it goes round the watch.
//!
//! Monday was wash day in the old week, the linen beaten at the well or the stream and hung on
//! lines and hedges between the houses, as in Bruegel's and Avercamp's villages; and many a
//! rogue in the old tales came by a change of clothes off somebody's line.

use engine::prelude::*;
use engine::render::MeshRenderer;
use engine::world::animation::AnimationTrigger;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, StoryEvent};
use engine_npc::laundry::{HANG_S, Laundry, Wash};
use engine_rpg::{Belongings, Party, RpgRecords};

use crate::flow::hero;

/// The West End's homemakers (their records): one in each of six households.
pub const HOMEMAKERS: [&str; 6] = ["hesse", "mira", "ama", "bryn", "bee", "una"];
/// What a shirt or a smock off a line is.
pub const SHIRT: &str = "linen_shirt";
/// "Help peg out the washing" from this near the one pegging out (m).
pub const HELP_M: f64 = 3.0;
/// "Take the shirt" from this near it (m).
pub const TAKE_M: f64 = 1.6;
/// One pegging out stands within this of the next piece's place (m).
const AT_LINE_M: f64 = 1.6;
/// Pegging out, the hero stands this far from the line, toward the house (NPC AI's reach).
const REACH_M: f64 = 0.45;
const HELP: &str = "Help peg out the washing";
const TAKE: &str = "Take the shirt";
const DEED: &str = "help";
const THANKS: [&str; 3] = [
    "Many hands! Thank you, love.",
    "Bless you. That goes quicker with two.",
    "Mind the pegs, they bite. Thank you!",
];
const MISSED: &str = "Where's our shirt? Someone's had it off the line!";

/// A shirt or a smock: it hangs long and narrow (width, drop, m).
pub fn wearable(size: [f32; 2]) -> bool {
    size[1] >= 0.7 && size[0] <= 0.7
}

/// What the hero has done on wash days.
#[derive(Resource, Debug, Clone, Default)]
pub struct Washday {
    /// Washes the hero lent a hand with: (household, day).
    pub helped: Vec<(String, u64)>,
    /// Shirts the hero took off a line.
    pub taken: Vec<Taken>,
}

/// A shirt the hero took: whose, the day, which piece on the line, and whether the household
/// has found it gone.
#[derive(Debug, Clone, PartialEq)]
pub struct Taken {
    pub house: String,
    pub day: u64,
    pub piece: usize,
    pub found: bool,
}

/// The hero pegging a piece out beside a washer, `t` seconds in.
#[derive(Resource, Debug, Clone)]
struct Pegging {
    washer: Entity,
    house: String,
    t: f32,
}

/// The use point over the washing.
#[derive(Component, Debug, Clone, Copy)]
struct WashPoint;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn today(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// Is `w`'s washer pegging it out now (at the line with pieces still in the basket)?
pub fn pegging(world: &World, w: &Wash) -> bool {
    if w.washing() || w.out() || w.taking_in().is_some() || w.hung >= w.pieces.len() {
        return false;
    }
    pos(world, w.washer).is_some_and(|at| flat(at, w.pieces[w.hung].at) < AT_LINE_M)
}

/// The washes, cloned (the hero's acts change the world under them).
fn washes(world: &World) -> Vec<Wash> {
    world
        .get_resource::<Laundry>()
        .map(|l| l.washes().to_vec())
        .unwrap_or_default()
}

/// Has the hero taken a shirt off `house`'s line on `day`?
fn took(world: &World, house: &str, day: u64) -> bool {
    world
        .get_resource::<Washday>()
        .is_some_and(|d| d.taken.iter().any(|t| t.house == house && t.day == day))
}

/// The wash being pegged out near `me` that the hero hasn't helped with today.
fn to_help(world: &World, me: DVec3) -> Option<Wash> {
    let day = today(world);
    let helped = world.get_resource::<Washday>();
    washes(world).into_iter().find(|w| {
        pegging(world, w)
            && !helped.is_some_and(|d| d.helped.iter().any(|x| x.0 == w.house && x.1 == day))
            && pos(world, w.washer).is_some_and(|p| flat(p, me) <= HELP_M)
    })
}

/// The shirt or smock nearest `me` on a line left out, within reach: its wash and its piece.
fn to_take(world: &World, me: DVec3) -> Option<(Wash, usize)> {
    let day = today(world);
    washes(world)
        .into_iter()
        .filter(|w| w.out() && !took(world, &w.house, day))
        .flat_map(|w| {
            (0..w.hung.min(w.pieces.len()))
                .filter(|&k| wearable(w.pieces[k].size))
                .map(|k| (w.clone(), k))
                .collect::<Vec<_>>()
        })
        .filter(|(w, k)| flat(w.pieces[*k].at, me) <= TAKE_M)
        .min_by(|a, b| flat(a.0.pieces[a.1].at, me).total_cmp(&flat(b.0.pieces[b.1].at, me)))
}

/// The hero lends a hand to the one pegging out near them: stood at the line beside her,
/// pegging a piece out. False with nobody pegging out near, or helped with already today.
pub fn help(world: &mut World, h: Entity) -> bool {
    if world.contains_resource::<Pegging>() {
        return false;
    }
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some(w) = to_help(world, me) else {
        return false;
    };
    // At the next piece but one along the line (or the one before), facing out over it.
    let n = w.pieces.len();
    let k = if w.hung + 1 < n {
        w.hung + 1
    } else {
        w.hung.saturating_sub(1)
    };
    let p = w.pieces[k].at;
    let at = DVec3::new(p.x, w.yard.door.y, p.z) - w.yard.out * REACH_M;
    crate::flow::place_hero(world, h, at, w.yard.out.as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "hang".into(),
    });
    let day = today(world);
    world
        .resource_mut::<Washday>()
        .helped
        .push((w.house.clone(), day));
    world.insert_resource(Pegging {
        washer: w.washer,
        house: w.house,
        t: 0.0,
    });
    true
}

/// The piece pegged out: the washer's thanks and the party's eye on it (`Update`).
fn peg(world: &mut World) {
    let Some(mut p) = world.get_resource::<Pegging>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<Pegging>();
        return;
    };
    p.t += world.resource::<Time>().delta_secs();
    if f64::from(p.t) < HANG_S {
        world.insert_resource(p);
        return;
    }
    world.remove_resource::<Pegging>();
    let n = world.resource::<Washday>().helped.len();
    let name = name_of(world, p.washer);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(p.washer, name, THANKS[n % THANKS.len()])
    });
    world.write_message(StoryEvent {
        kind: "lent_a_hand".into(),
        actor: Some(h),
        target: Some(p.washer),
        item: "washing".into(),
        place: p.house,
        ..Default::default()
    });
    let members: Vec<Entity> = world
        .get::<Party>(h)
        .map(|party| party.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    for m in members {
        engine_rpg::party::approve(world, h, m, DEED, None);
    }
}

/// Where NPC AI draws piece `k` of `w` (the middle of the cloth under the line).
fn drawn_at(w: &Wash, k: usize) -> DVec3 {
    let p = w.pieces[k];
    p.at - DVec3::Y * (f64::from(p.size[1]) * 0.5 + 0.01)
}

/// The hero takes the shirt or smock nearest them off a line left out: unpegged, theirs,
/// stolen from the household, the law told by any who saw. False with none in reach, or one
/// taken off that line today already.
pub fn take(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((w, k)) = to_take(world, me) else {
        return false;
    };
    let given = world.resource_scope(|world, records: Mut<RpgRecords>| {
        world
            .get_mut::<Belongings>(h)
            .map(|mut b| b.add(&records, SHIRT, 1, Some(w.house.as_str())))
    });
    match given {
        Some(Ok(())) => {}
        Some(Err(e)) => {
            tracing::warn!("washday: no shirt to take: {e}");
            return false;
        }
        None => return false,
    }
    // The piece gone from the line (NPC AI takes it away when the line comes in).
    let at = drawn_at(&w, k);
    let mut q = world.query::<(&Transform, &mut MeshRenderer)>();
    for (t, mut m) in q.iter_mut(world) {
        if t.translation.distance(at) < 0.003 && m.visible {
            m.visible = false;
            break;
        }
    }
    let p = w.pieces[k].at;
    crate::flow::face(world, h, (p - me).as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "take_in".into(),
    });
    let value = world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(SHIRT).map(|d| d.value_chits))
        .unwrap_or(0);
    // Told to the law with no victim who felt it: a witness is one who saw it done.
    world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(h),
        item: SHIRT.into(),
        place: w.house.clone(),
        amount: f64::from(value),
        ..Default::default()
    });
    let day = today(world);
    world.resource_mut::<Washday>().taken.push(Taken {
        house: w.house,
        day,
        piece: k,
        found: false,
    });
    true
}

/// Taking the washing in, the washer finds the shirt gone, and word of it goes round the
/// watch (`Update`).
fn missed(world: &mut World) {
    let open: Vec<(usize, Taken)> = world
        .resource::<Washday>()
        .taken
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, t)| !t.found)
        .collect();
    if open.is_empty() {
        return;
    }
    let all = washes(world);
    let now_h = world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.total_hours());
    for (i, t) in open {
        let w = all.iter().find(|w| w.house == t.house);
        let found = match w {
            // Down to it on the line.
            Some(w) => w.taking_in().is_some() && w.hung <= t.piece,
            // The washing in and gone, unremarked.
            None => {
                world.resource_mut::<Washday>().taken[i].found = true;
                continue;
            }
        };
        if !found {
            continue;
        }
        world.resource_mut::<Washday>().taken[i].found = true;
        let Some(w) = w else { continue };
        let name = name_of(world, w.washer);
        world.write_message(SpokenLine {
            kind: LineKind::Bark,
            ..SpokenLine::new(w.washer, name, MISSED)
        });
        world.write_message(StoryEvent {
            kind: "washing_missed".into(),
            actor: Some(w.washer),
            item: SHIRT.into(),
            place: t.house.clone(),
            ..Default::default()
        });
        if let Some(mut word) = world.get_resource_mut::<crate::owned::StolenWord>() {
            word.goods
                .push((SHIRT.into(), t.house.clone(), now_h + crate::owned::WORD_H));
        }
    }
}

/// What the hero may do at the washing now; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(&'static str, DVec3, f32)> {
    if world.contains_resource::<Pegging>() {
        return None;
    }
    let h = hero(world)?;
    let me = pos(world, h)?;
    if let Some(w) = to_help(world, me) {
        let p = pos(world, w.washer)?;
        return Some((HELP, p + DVec3::Y * 1.2, HELP_M as f32));
    }
    let (w, k) = to_take(world, me)?;
    Some((TAKE, drawn_at(&w, k), TAKE_M as f32))
}

/// The use point over the washing: one prompt at a time (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<WashPoint>>()
        .iter(world)
        .next();
    let e = match (found, want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("washing use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                WashPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new(HELP).reach(HELP_M as f32)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some((_, at, _)) = want {
        let t = Transform::from_translation(at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let on = want.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
        if let Some((verb, _, reach)) = want {
            if i.verb != verb {
                i.verb = verb.to_string();
            }
            if i.reach_m != reach {
                i.reach_m = reach;
            }
        }
    }
}

/// The use key on the washing's use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<&Interactable, With<WashPoint>>,
) {
    for u in used.read() {
        let Ok(i) = points.get(u.target) else {
            continue;
        };
        let (actor, helping) = (u.actor, i.verb == HELP);
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            let done = if helping {
                help(world, actor)
            } else {
                take(world, actor)
            };
            if !done {
                tracing::debug!("washday: nothing to help with or take");
            }
        });
    }
}

/// The washes and how far along, what the hero did, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let ws: Vec<String> = washes(world)
        .iter()
        .map(|w| {
            let stage = if w.washing() {
                "washing"
            } else if w.out() {
                "out"
            } else if w.taking_in().is_some() {
                "taking in"
            } else if pegging(world, w) {
                "pegging"
            } else {
                "on the way"
            };
            let line = w.yard.line.map(|[a, b]| (a + b) * 0.5);
            format!(
                "{} {stage} {}/{} line {line:?}",
                w.house,
                w.hung,
                w.pieces.len()
            )
        })
        .collect();
    let d = world.resource::<Washday>().clone();
    let offered = offer(world).map(|o| o.0);
    let shirts = hero(world)
        .and_then(|h| world.get::<Belongings>(h).map(|b| b.count(SHIRT)))
        .unwrap_or(0);
    format!(
        "washes {ws:?}, helped {:?}, taken {:?}, offered {offered:?}, shirts {shirts}",
        d.helped, d.taken
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Washday>()
        .init_resource::<Laundry>()
        .add_systems(Update, (prompts, use_point, peg, missed).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each homemaker keeps house for a West End household, at home through wash day's
    /// morning (not asleep), so every one of those households washes.
    #[test]
    fn six_west_end_households_have_one_at_home_on_wash_day() {
        let file: serde_json::Value = serde_json::from_str(crate::people::BASE).unwrap();
        let recs = file["records"].as_array().unwrap();
        let mut houses = Vec::new();
        for id in HOMEMAKERS {
            let p = recs.iter().find(|r| r["id"] == id).expect(id);
            let groups = p["groups"].as_array().unwrap();
            assert!(groups.iter().any(|g| g == "trade.homemaker"), "{id}");
            let home = p["home"].as_str().unwrap();
            assert!(home.starts_with("westend."), "{id}: {home}");
            // At home (not asleep) at some hour of the morning's washing window on the first
            // day of the week.
            let blocks = p["day"]["blocks"].as_array().unwrap();
            let at_home = |hour: f64| {
                blocks.iter().any(|b| {
                    let (from, to) = (b["from"].as_f64().unwrap(), b["to"].as_f64().unwrap());
                    let on = b["days"]
                        .as_array()
                        .is_none_or(|d| d.iter().any(|x| x.as_u64() == Some(0)));
                    on && from <= hour && hour < to && b["room"] == home && b["activity"] != "sleep"
                })
            };
            assert!(
                [7.6, 8.2, 8.6].into_iter().any(at_home),
                "{id} out on wash day"
            );
            let house = p["household"].as_str().unwrap();
            assert!(!houses.contains(&house), "two in {house}");
            houses.push(house);
        }
    }

    /// The shirt is clothes worn as nobody in particular; only shirts and smocks are taken.
    #[test]
    fn a_shirt_off_the_line_is_a_disguise() {
        let records = RpgRecords::base();
        let d = records.items.get(SHIRT).expect("the shirt");
        assert_eq!(d.category, "clothing");
        let g = d.disguise.as_ref().expect("a disguise");
        assert_eq!(g.what, "hood");
        assert!(wearable([0.55, 0.72]) && wearable([0.62, 0.95]));
        assert!(!wearable([1.15, 0.95]) && !wearable([0.48, 0.45]));
    }
}
