//! A good word cried: the hero pays the crier to tell their side at the cross.
//!
//! The wiki's way to change what people think (play/reputation.md, "Pay a crier ... to tell
//! your side"). By Fenwick Marsh between his cries, "Pay Fenwick to cry your side (5 chits)":
//! five chits, and at his next bell he cries it with the day's news ([`crate::cries`]), in
//! words that fit what the West End knows of the hero ([`words`]): with a wrong of theirs
//! known about the place, that the tales are false and they swear to keep the peace; else a
//! good word for an honest traveller. Once it is cried to the crowd it is a deed known all over
//! the region ([`WEIGHT`], kind `spoken_for`), set against whatever is said of them; story
//! words `paid_crier`, then `spoken_for`. Once in [`EVERY_DAYS`] days: cried too often, a good
//! word is worth nothing.
//!
//! As the crier's paid notices of the old towns, and the broadsheets of the Gilded Ascent and
//! Vantress the wiki names for the same.

use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, StoryEvent};
use engine_rpg::{Belongings, Reputation};
use serde_json::json;

use crate::flow::hero;

/// The crier's record id.
pub const CRIER: &str = "fenwick";
/// What it costs (chits).
pub const PRICE: u64 = 5;
/// The crier is paid from within this (m).
pub const NEAR_M: f64 = 2.6;
/// Once in this many days.
pub const EVERY_DAYS: u64 = 3;
/// The good word's weight as a deed (a help is 4).
pub const WEIGHT: f64 = 3.0;
/// A wrong this recent (game hours) is one the West End still talks of.
pub const WRONGS_H: f64 = 7.0 * 24.0;
const SIDE: &str = "the stranger at the inn says the tales told of them are false, and swears to keep the peace of the West End";
const GOOD: &str =
    "a good word for the stranger at the inn, an honest traveller and a friend to the West End";
const TAKEN: &str = "Five chits it is. You'll hear it at the next bell.";
const SHORT: &str = "Five chits, friend. Words cost.";

/// What the hero has paid for.
#[derive(Resource, Debug, Clone, Default)]
pub struct GoodWord {
    /// Days paid on.
    pub paid_on: Vec<u64>,
    /// Paid for and not yet cried.
    pub waiting: Vec<String>,
    /// Cried to the crowd.
    pub cried: Vec<String>,
}

/// The use point by the crier.
#[derive(Component, Debug, Clone, Copy)]
struct CrierPoint;

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn today(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

fn crier(world: &mut World) -> Option<Entity> {
    let mut q = world.query::<(Entity, &crate::people::Person)>();
    q.iter(world).find(|(_, p)| p.id == CRIER).map(|(e, _)| e)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn say(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

/// The words the crier is paid to cry: the hero's side when a wrong of theirs is talked of,
/// else a good word.
pub fn words(wronged: bool) -> &'static str {
    if wronged { SIDE } else { GOOD }
}

/// Whether the West End talks of a wrong of the hero's (a deed of theirs weighing against them,
/// this week).
pub fn talked_of(world: &World, h: Entity) -> bool {
    let now = world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.total_hours());
    world.get::<Reputation>(h).is_some_and(|r| {
        r.deeds
            .iter()
            .any(|d| d.weight < 0.0 && now - d.at_h <= WRONGS_H)
    })
}

/// Paid within the last [`EVERY_DAYS`] days.
pub fn paid_lately(g: &GoodWord, day: u64) -> bool {
    g.paid_on.iter().any(|d| day < d + EVERY_DAYS)
}

fn crying(world: &World) -> bool {
    world
        .get_resource::<engine_npc::crier::Criers>()
        .is_some_and(|c| c.crying().is_some())
}

/// The hero pays the crier near them to cry their side. False with the crier not near or
/// crying, paid lately, or the purse short (he says so).
pub fn pay(world: &mut World, h: Entity) -> bool {
    let day = today(world);
    if paid_lately(world.resource::<GoodWord>(), day) || crying(world) {
        return false;
    }
    let (Some(me), Some(c)) = (pos(world, h), crier(world)) else {
        return false;
    };
    if pos(world, c).is_none_or(|at| flat(at, me) > NEAR_M) {
        return false;
    }
    let purse = world.get::<Belongings>(h).map_or(0, |b| b.chits);
    if purse < PRICE {
        say(world, c, h, SHORT);
        return false;
    }
    let text = words(talked_of(world, h)).to_string();
    if !crate::cries::send(world, text.clone(), None) {
        return false;
    }
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.chits -= PRICE;
        b.dirty = true;
    }
    crate::flow::face(world, h, (pos(world, c).unwrap_or(me) - me).as_vec3());
    say(world, c, h, TAKEN);
    world.write_message(StoryEvent {
        kind: "paid_crier".into(),
        actor: Some(h),
        target: Some(c),
        amount: PRICE as f64,
        ..Default::default()
    });
    let mut g = world.resource_mut::<GoodWord>();
    g.paid_on.push(day);
    g.waiting.push(text);
    true
}

/// The crier cries what was paid for: a deed known all over the region (`Update`).
fn cried(mut commands: Commands, mut events: MessageReader<StoryEvent>) {
    for ev in events.read() {
        if ev.kind != "proclaim" {
            continue;
        }
        let item = ev.item.clone();
        let crier = ev.actor;
        commands.queue(move |world: &mut World| {
            let Some(k) = world
                .resource::<GoodWord>()
                .waiting
                .iter()
                .position(|w| *w == item)
            else {
                return;
            };
            let text = world.resource_mut::<GoodWord>().waiting.remove(k);
            world.resource_mut::<GoodWord>().cried.push(text);
            if let Err(e) = engine::core::registry::call_api(
                world,
                "rpg.deed",
                json!({"kind": "spoken_for", "weight": WEIGHT,
                       "text": "Had the crier speak for them at the West End's cross",
                       "known_by": 0}),
            ) {
                tracing::debug!("goodword: rpg.deed: {e}");
            }
            let h = hero(world);
            world.write_message(StoryEvent {
                kind: "spoken_for".into(),
                actor: crier,
                target: h,
                ..Default::default()
            });
        });
    }
}

/// What the hero may do now: the verb and where the prompt goes.
fn offer(world: &mut World) -> Option<(String, DVec3)> {
    let day = today(world);
    if paid_lately(world.resource::<GoodWord>(), day) || crying(world) {
        return None;
    }
    let h = hero(world)?;
    let me = pos(world, h)?;
    let c = crier(world)?;
    let at = pos(world, c)?;
    (flat(at, me) <= NEAR_M).then(|| {
        (
            format!(
                "Pay {} to cry your side ({PRICE} chits)",
                crate::rumours::called(&name_of(world, c))
            ),
            at + DVec3::Y * 1.2,
        )
    })
}

/// The use point by the crier (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<CrierPoint>>()
        .iter(world)
        .next();
    let e = match (found, &want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("crier use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                CrierPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new("Pay the crier").reach(NEAR_M as f32 + 0.4)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some((_, at)) = &want {
        let t = Transform::from_translation(*at);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        let on = want.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
        if let Some((verb, _)) = want
            && i.verb != verb
        {
            i.verb = verb;
        }
    }
}

/// The use key on the crier's use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<(), With<CrierPoint>>,
) {
    for u in used.read() {
        if points.get(u.target).is_err() {
            continue;
        }
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) == Some(actor) && !pay(world, actor) {
                tracing::debug!("goodword: not paid");
            }
        });
    }
}

/// What the hero paid for and what was cried, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let g = world.resource::<GoodWord>().clone();
    let offered = offer(world).map(|o| o.0);
    format!(
        "paid on {:?}, waiting {}, cried {:?}; offered {offered:?}",
        g.paid_on,
        g.waiting.len(),
        g.cried
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<GoodWord>()
        .add_systems(Update, (prompts, use_point, cried).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The crier reads the words after "Hear the news:" and closes them himself: no closing
    /// mark, no underscore; a wrong talked of gets the hero's side.
    #[test]
    fn the_good_word_fits_what_is_said() {
        for w in [words(true), words(false)] {
            assert!(
                !w.contains('_') && !w.ends_with('.') && !w.ends_with('!'),
                "{w}"
            );
        }
        assert!(words(true).contains("false"));
        assert!(words(false).contains("honest"));
        let mut g = GoodWord::default();
        assert!(!paid_lately(&g, 10));
        g.paid_on.push(10);
        assert!(paid_lately(&g, 12));
        assert!(!paid_lately(&g, 13));
    }
}
