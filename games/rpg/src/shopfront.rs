//! Shop boards on the street: bought from, or lifted from while the keeper is inside.
//!
//! NPC AI opens the shops onto the street ([`engine_npc::shops`]): of a morning the keeper
//! lets the shutter beside the door down into a board, lays the wares out and stands at its
//! end crying "What d'ye lack?" to whoever passes; households send round for the day's bread,
//! passers-by stop and buy; after the morning the keeper keeps to the counter inside, the
//! board still out, and at the day's end takes the wares in. The hero could only walk past.
//! Now, at an open board:
//!
//! * **Buying.** With the keeper at the board, "Buy a loaf (2 chits)": the hero pays (the
//!   animation's `pay`), the keeper hands it over (`serve_board`, "There you are."), and it is
//!   one fewer on the board. NPC AI's story word `buy` says so as its buyers' do.
//! * **Lifting.** With the keeper inside, or busy handing another their bread, "Take a loaf":
//!   it comes off the board into the hero's pack (`take_device`), stolen from the keeper, and
//!   anyone who saw it done tells the law (`crime`). When the keeper is next free at the board
//!   it sees one gone ("Who's had one off my board?"), and word of it goes round the watch.
//!
//! The wares are the game's items ([`ITEMS`]); a ware the game has no item for (pots,
//! baskets) is only for looking at.
//!
//! As the shops of the medieval town, whose stall-boards stood out unwatched while the
//! shopkeeper worked within (Salzman, *English Life in the Middle Ages*), and the shopfronts
//! of Kingdom Come: Deliverance, where what lies on a counter is there for the taking if no
//! one is looking.

use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, StoryEvent};
use engine_npc::shops::{BuyStage, Front, KeepStage, Shop, Shops, Ware};
use engine_rpg::{Belongings, RpgRecords};

use crate::flow::hero;

/// The game's item for each ware, and what one of it is called on the board.
pub const ITEMS: [(Ware, &str, &str); 8] = [
    (Ware::Bread, "bread", "a loaf"),
    (Ware::Cloth, "cloth", "a length of linen"),
    (Ware::Candles, "candle", "a candle"),
    (Ware::Shoes, "plain_shoes", "a pair of shoes"),
    (Ware::Cheese, "cheese_wedge", "a wedge of cheese"),
    (Ware::Fish, "smoked_fish", "a smoked fish"),
    (Ware::Meat, "goat_meat", "a cut of meat"),
    (Ware::Greens, "turnip", "a bunch of turnips"),
];
/// At a board from this near its middle (m, over the ground).
pub const AT_BOARD_M: f64 = 1.9;
/// The keeper sees what's gone from this near its board once it is out at it (m).
pub const SEES_M: f64 = 4.0;
const THERE: [&str; 3] = [
    "There you are.",
    "There you go, mind how you carry it.",
    "Good choice. There you are.",
];
const WHO: &str = "Who's had one off my board? Thief!";

/// One taken off a board: the shop, the keeper, the item, the day, and whether the keeper has
/// seen it gone.
#[derive(Debug, Clone, PartialEq)]
pub struct Lift {
    pub room: String,
    pub keeper: Entity,
    pub item: &'static str,
    pub day: u64,
    pub seen: bool,
}

/// What the hero bought and lifted at the boards.
#[derive(Resource, Debug, Clone, Default)]
pub struct Boards {
    pub bought: Vec<(String, &'static str)>,
    pub lifted: Vec<Lift>,
}

/// The use point at the boards.
#[derive(Component, Debug, Clone, Copy)]
struct BoardPoint;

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

fn today(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

/// The game's item for a ware, and what one is called.
pub fn item_of(ware: Ware) -> Option<(&'static str, &'static str)> {
    ITEMS
        .iter()
        .find(|(w, ..)| *w == ware)
        .map(|&(_, item, one)| (item, one))
}

/// The open boards with wares on them, and their fronts.
pub fn boards(world: &World) -> Vec<(Shop, Front)> {
    let Some(s) = world.get_resource::<Shops>() else {
        return Vec::new();
    };
    s.shops
        .iter()
        .filter(|x| x.open && x.stock > 0)
        .filter_map(|x| {
            let f = s.fronts.get(&x.room)?.clone()?;
            Some((x.clone(), f))
        })
        .collect()
}

/// The board the hero stands at, if any.
fn at_board(world: &World, me: DVec3) -> Option<(Shop, Front)> {
    boards(world)
        .into_iter()
        .filter(|(_, f)| flat(f.board(), me) <= AT_BOARD_M)
        .min_by(|a, b| flat(a.1.board(), me).total_cmp(&flat(b.1.board(), me)))
}

/// Is the keeper of `room` handing a buyer their wares now?
fn serving(world: &World, room: &str) -> bool {
    world.get_resource::<Shops>().is_some_and(|s| {
        s.buyers
            .iter()
            .any(|b| b.room == room && matches!(b.stage, BuyStage::Served { .. }))
    })
}

/// Nobody minding the board: the keeper inside, or busy with another at it.
fn unwatched(world: &World, s: &Shop) -> bool {
    s.stage == KeepStage::Inside || (s.stage == KeepStage::Tending && serving(world, &s.room))
}

/// Whose a board's wares are (the keeper, by its record).
fn owner(world: &World, s: &Shop) -> String {
    world
        .get::<crate::people::Person>(s.keeper)
        .map_or_else(|| s.room.clone(), |p| p.id.clone())
}

fn price(world: &World, item: &str) -> u64 {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item).map(|d| u64::from(d.value_chits)))
        .unwrap_or(1)
}

/// One fewer on a board.
fn one_off(world: &mut World, room: &str) {
    if let Some(mut s) = world.get_resource_mut::<Shops>()
        && let Some(x) = s.shops.iter_mut().find(|x| x.room == room)
    {
        x.stock = x.stock.saturating_sub(1);
    }
}

/// Into the hero's pack (stolen from `owner` if so).
fn give(world: &mut World, h: Entity, item: &str, from: Option<&str>) -> bool {
    let given = world.resource_scope(|world, records: Mut<RpgRecords>| {
        world
            .get_mut::<Belongings>(h)
            .map(|mut b| b.add(&records, item, 1, from))
    });
    match given {
        Some(Ok(())) => true,
        Some(Err(e)) => {
            tracing::warn!("shopfront: no {item} to give: {e}");
            false
        }
        None => false,
    }
}

/// The hero buys one of the board's wares from the keeper stood at it: paid, handed over,
/// one fewer on the board. False away from a board, with the keeper not at it, the purse
/// short, or a ware the game has no item for.
pub fn buy(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((s, f)) = at_board(world, me) else {
        return false;
    };
    let Some((item, _)) = item_of(s.ware) else {
        return false;
    };
    if s.stage != KeepStage::Tending || serving(world, &s.room) {
        return false;
    }
    let cost = price(world, item);
    {
        let Some(mut b) = world.get_mut::<Belongings>(h) else {
            return false;
        };
        if b.chits < cost {
            return false;
        }
        b.chits -= cost;
        b.dirty = true;
    }
    if !give(world, h, item, None) {
        if let Some(mut b) = world.get_mut::<Belongings>(h) {
            b.chits += cost;
        }
        return false;
    }
    one_off(world, &s.room);
    crate::flow::face(world, h, (f.wares() - me).as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "pay".into(),
    });
    world.write_message(AnimationTrigger {
        entity: s.keeper,
        name: "serve_board".into(),
    });
    let n = world.resource::<Boards>().bought.len();
    let name = name_of(world, s.keeper);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(s.keeper, name, THERE[n % THERE.len()])
    });
    world.write_message(StoryEvent {
        kind: "buy".into(),
        actor: Some(h),
        target: Some(s.keeper),
        item: s.ware.name().into(),
        place: s.room.clone(),
        amount: cost as f64,
    });
    world.resource_mut::<Boards>().bought.push((s.room, item));
    true
}

/// The hero lifts one of the board's wares while nobody minds it: into the pack, stolen from
/// the keeper, the law told by anyone who saw. False away from a board, with the keeper
/// minding it or on the way, or a ware the game has no item for.
pub fn lift(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((s, f)) = at_board(world, me) else {
        return false;
    };
    let Some((item, _)) = item_of(s.ware) else {
        return false;
    };
    if !unwatched(world, &s) {
        return false;
    }
    let whose = owner(world, &s);
    if !give(world, h, item, Some(whose.as_str())) {
        return false;
    }
    one_off(world, &s.room);
    crate::flow::face(world, h, (f.wares() - me).as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "take_device".into(),
    });
    let value = price(world, item);
    // Told to the law with no victim who felt it: a witness is one who saw it done.
    world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(h),
        item: item.into(),
        place: s.room.clone(),
        amount: value as f64,
        ..Default::default()
    });
    let day = today(world);
    world.resource_mut::<Boards>().lifted.push(Lift {
        room: s.room,
        keeper: s.keeper,
        item,
        day,
        seen: false,
    });
    true
}

/// A keeper free at its board (out at it and serving nobody) sees what the hero took off it
/// gone: it calls out, and word goes round the watch. A board gone in for the day with nobody out at it keeps its secret
/// till the next day, then it is forgotten (`Update`).
fn missed(world: &mut World) {
    let open: Vec<(usize, Lift)> = world
        .resource::<Boards>()
        .lifted
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, l)| !l.seen)
        .collect();
    if open.is_empty() {
        return;
    }
    let day = today(world);
    let now_h = world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.total_hours());
    for (k, l) in open {
        let (out, near) = {
            let s = world.get_resource::<Shops>();
            let shop = s.and_then(|s| s.shops.iter().find(|x| x.room == l.room));
            let front = world
                .get_resource::<Shops>()
                .and_then(|s| s.fronts.get(&l.room).cloned().flatten());
            let out = shop.is_some_and(|x| {
                matches!(
                    x.stage,
                    KeepStage::Tending | KeepStage::Closing { .. } | KeepStage::Opening { .. }
                )
            }) && !serving(world, &l.room);
            let near = match (pos(world, l.keeper), front) {
                (Some(p), Some(f)) => flat(p, f.board()) <= SEES_M,
                _ => false,
            };
            (out, near)
        };
        if l.day < day {
            // A day gone: put down to the mice, or forgotten.
            world.resource_mut::<Boards>().lifted[k].seen = true;
            continue;
        }
        if !(out && near) {
            continue;
        }
        world.resource_mut::<Boards>().lifted[k].seen = true;
        let name = name_of(world, l.keeper);
        world.write_message(SpokenLine {
            kind: LineKind::Shout,
            ..SpokenLine::new(l.keeper, name, WHO)
        });
        world.write_message(StoryEvent {
            kind: "board_robbed".into(),
            actor: Some(l.keeper),
            item: l.item.into(),
            place: l.room.clone(),
            ..Default::default()
        });
        let whose = world
            .get::<crate::people::Person>(l.keeper)
            .map_or_else(|| l.room.clone(), |p| p.id.clone());
        if let Some(mut word) = world.get_resource_mut::<crate::owned::StolenWord>() {
            word.goods
                .push((l.item.into(), whose, now_h + crate::owned::WORD_H));
        }
    }
}

/// What the hero may do at a board now; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(String, DVec3, f32)> {
    let h = hero(world)?;
    let me = pos(world, h)?;
    let (s, f) = at_board(world, me)?;
    let (item, one) = item_of(s.ware)?;
    let at = f.wares();
    if unwatched(world, &s) {
        return Some((format!("Take {one}"), at, 2.6));
    }
    if s.stage != KeepStage::Tending {
        return None;
    }
    let cost = price(world, item);
    let chits = world.get::<Belongings>(h).map_or(0, |b| b.chits);
    let unit = if cost == 1 { "chit" } else { "chits" };
    (chits >= cost).then(|| (format!("Buy {one} ({cost} {unit})"), at, 2.6))
}

/// The use point at the boards: one prompt at a time (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<BoardPoint>>()
        .iter(world)
        .next();
    let e = match (found, &want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("shop board use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                BoardPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new("Buy").reach(2.6)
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

/// The use key on the boards' use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<&Interactable, With<BoardPoint>>,
) {
    for u in used.read() {
        let Ok(i) = points.get(u.target) else {
            continue;
        };
        let (actor, verb) = (u.actor, i.verb.clone());
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            let done = if verb.starts_with("Buy") {
                buy(world, actor)
            } else {
                lift(world, actor)
            };
            if !done {
                tracing::debug!("shopfront: nothing for {verb}");
            }
        });
    }
}

/// The boards and the hero's dealings at them, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let all: Vec<String> = world.get_resource::<Shops>().map_or_else(Vec::new, |s| {
        s.shops
            .iter()
            .map(|x| {
                let front = s.fronts.get(&x.room).is_some_and(Option::is_some);
                format!(
                    "{} {} {:?} open {} stock {} front {front}",
                    x.room,
                    x.ware.name(),
                    x.stage,
                    x.open,
                    x.stock
                )
            })
            .collect()
    });
    let b = world.resource::<Boards>().clone();
    let offered = offer(world).map(|o| o.0);
    let chits = hero(world).and_then(|h| world.get::<Belongings>(h).map(|p| p.chits));
    format!(
        "shops {all:?}; bought {:?}, lifted {:?}, offered {offered:?}, chits {chits:?}",
        b.bought, b.lifted
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Boards>()
        .add_systems(Update, (prompts, use_point, missed).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every ware the game sells off a board is an item it knows, priced, and food or
    /// something to wear or use.
    #[test]
    fn the_wares_on_the_boards_are_the_games_items() {
        let records = RpgRecords::base();
        for (ware, item, one) in ITEMS {
            let d = records
                .items
                .get(item)
                .unwrap_or_else(|| panic!("{ware:?}: no {item}"));
            assert!(d.value_chits >= 1, "{item} priced");
            assert!(one.starts_with("a "), "{one}");
        }
        assert_eq!(item_of(Ware::Bread), Some(("bread", "a loaf")));
        assert!(item_of(Ware::Pots).is_none() && item_of(Ware::Baskets).is_none());
    }
}
