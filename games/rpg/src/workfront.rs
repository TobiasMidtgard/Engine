//! Crafts before the door: a piece bought from the maker, a turn at the joiner's saw, and one
//! lifted while the work stands out unminded.
//!
//! NPC AI takes the West End's crafts out of doors on a fair working day
//! ([`engine_npc::crafts`]): the potter throws at his wheel before the door with the pots
//! drying on a plank by the wall, the spinner sits at hers with the skeins in a basket, the
//! carpenter saws at his trestles with the boards done stacked beside. The hero could only
//! stand and watch. Now, at a work set out:
//!
//! * **Buying.** With the maker at work, "Buy a pot (3 chits)": paid (`pay`), handed over
//!   (`serve_board`, "There you are. Made this morning."), one fewer by the wall. Story word
//!   `buy`, as NPC AI's buyers say it.
//! * **A turn at the saw.** Across the trestles from the carpenter, "Take the other end of the
//!   saw": the hero saws with him (`saw`, [`HELP_S`]) and a board is done the sooner; he gives
//!   a chit for it, and the party sees a hand lent (`lent_a_hand`). Once a day a workshop.
//! * **Lifting.** The work left out while the maker is at their dinner, "Take a pot": stolen
//!   from them (`take_device`), the law told by anyone who saw (`crime`). Back at the work they
//!   see one gone ("Who's been at my work? There's one gone!"), and word goes round the watch.
//!
//! What a craft sets by the wall is the game's item ([`PIECES`]); one the game has no item
//! for is only to look at.
//!
//! The medieval craftsman sold from the street front of his workshop, what he made set out
//! before it (Salzman, *English Industries of the Middle Ages*, 1923), and a passer-by lent
//! a hand at the long saw for a coin; in Kingdom Come: Deliverance what stands unwatched
//! before a workshop is there for the taking.

use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, StoryEvent};
use engine_npc::crafts::{
    Craft, Crafts, GOODS_ALONG_M, GOODS_OUT_M, PITCH_ALONG_M, Pitch, Stage, WORK_OUT_M, Work,
};
use engine_rpg::{Belongings, Party, RpgRecords};

use crate::flow::hero;

/// The game's item for what each craft sets by the wall, and what one of it is called.
pub const PIECES: [(Craft, &str, &str); 3] = [
    (Craft::Potter, "clay_pot", "a pot"),
    (Craft::Spinner, "wool_yarn", "a skein of yarn"),
    (Craft::Joiner, "timber", "a sawn board"),
];
/// At a work from this near what is set by the wall, or the saw's far end (m, over the
/// ground).
pub const AT_WORK_M: f64 = 2.2;
/// The maker minds its work from this near (m): farther, or indoors, it is unminded.
pub const SEES_M: f64 = 5.0;
/// A turn at the saw takes this long (s), the hero kept within [`SAW_STAY_M`] of its end.
pub const HELP_S: f32 = 9.0;
pub const SAW_STAY_M: f64 = 0.9;
/// Across the plank from the carpenter: this far out from the wall (m).
pub const SAW_OUT_M: f64 = WORK_OUT_M + 0.6;
const SAW: &str = "Take the other end of the saw";
const SAW_PARAM: &str = "saw";
const DEED: &str = "help";
const THERE: [&str; 3] = [
    "There you are. Made this morning.",
    "Yours. Carry it careful, now.",
    "There. You'll not find better this side of the river.",
];
const THANKS: [&str; 3] = [
    "Many hands. Here, a chit for your trouble.",
    "That went quicker. Have a chit for it.",
    "You've done that before. A chit for you.",
];
const WHO: &str = "Who's been at my work? There's one gone!";

/// One taken from a work left out: the workshop, the maker, the item, the day, and whether
/// the maker has seen it gone.
#[derive(Debug, Clone, PartialEq)]
pub struct Lift {
    pub room: String,
    pub maker: Entity,
    pub item: &'static str,
    pub day: u64,
    pub seen: bool,
}

/// The hero at the saw: the workshop, the carpenter, where the hero saws from, and for how
/// long so far (s).
#[derive(Debug, Clone, PartialEq)]
pub struct Sawing {
    pub room: String,
    pub maker: Entity,
    pub at: DVec3,
    pub t: f32,
}

/// What the hero bought, sawed and lifted at the crafts out of doors.
#[derive(Resource, Debug, Clone, Default)]
pub struct Workfront {
    pub bought: Vec<(String, &'static str)>,
    pub lifted: Vec<Lift>,
    /// (workshop, day) the hero took a turn at the saw.
    pub sawn: Vec<(String, u64)>,
    pub sawing: Option<Sawing>,
}

/// The use point at the crafts.
#[derive(Component, Debug, Clone, Copy)]
struct WorkPoint;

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

/// The game's item for what a craft makes, and what one is called.
pub fn item_of(craft: Craft) -> Option<(&'static str, &'static str)> {
    PIECES
        .iter()
        .find(|(c, ..)| *c == craft)
        .map(|&(_, item, one)| (item, one))
}

/// Where a work's pieces stand by the wall (their middle, a little up).
pub fn goods(p: &Pitch) -> DVec3 {
    Pitch::at(p.door, p.out, p.side, GOODS_ALONG_M + 0.6, GOODS_OUT_M) + DVec3::Y * 0.3
}

/// The saw's far end: across the plank from the carpenter, facing the wall.
pub fn saw_end(p: &Pitch) -> (DVec3, DVec3) {
    (
        Pitch::at(p.door, p.out, p.side, PITCH_ALONG_M, SAW_OUT_M),
        -p.out,
    )
}

/// The works set out before their doors, and their pitches.
pub fn works(world: &World) -> Vec<(Work, Pitch)> {
    let Some(c) = world.get_resource::<Crafts>() else {
        return Vec::new();
    };
    c.works
        .iter()
        .filter(|w| w.laid)
        .filter_map(|w| Some((w.clone(), c.pitches.get(&w.room)?.clone()?)))
        .collect()
}

/// How near the hero is to a work: to its pieces, or a carpenter's saw end.
fn near(w: &Work, p: &Pitch, me: DVec3) -> f64 {
    let d = flat(goods(p), me);
    if w.craft == Craft::Joiner {
        d.min(flat(saw_end(p).0, me))
    } else {
        d
    }
}

/// The work the hero stands at, if any.
fn at_work(world: &World, me: DVec3) -> Option<(Work, Pitch)> {
    works(world)
        .into_iter()
        .filter(|(w, p)| near(w, p, me) <= AT_WORK_M)
        .min_by(|a, b| near(&a.0, &a.1, me).total_cmp(&near(&b.0, &b.1, me)))
}

/// The maker at its work and near it.
fn minded(world: &World, w: &Work, p: &Pitch) -> bool {
    w.stage == Stage::Working && pos(world, w.worker).is_some_and(|m| flat(m, goods(p)) <= SEES_M)
}

/// Nobody minding the work: the maker gone in (to its dinner, in its workshop behind the wall,
/// or away from it).
fn unwatched(world: &mut World, w: &Work, p: &Pitch) -> bool {
    if w.stage != Stage::Inside {
        return false;
    }
    let Some(m) = pos(world, w.worker) else {
        return true;
    };
    flat(m, goods(p)) > SEES_M || crate::owned::room_at(world, m).is_some_and(|r| r == w.room)
}

fn price(world: &World, item: &str) -> u64 {
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(item).map(|d| u64::from(d.value_chits)))
        .unwrap_or(1)
}

/// One fewer by the wall, or one more (up to the craft's most).
fn pieces(world: &mut World, room: &str, more: bool) {
    if let Some(mut c) = world.get_resource_mut::<Crafts>()
        && let Some(w) = c.works.iter_mut().find(|w| w.room == room)
    {
        w.made = if more {
            (w.made + 1).min(w.craft.most())
        } else {
            w.made.saturating_sub(1)
        };
    }
}

/// Into the hero's pack (stolen from `from` if so).
fn give(world: &mut World, h: Entity, item: &str, from: Option<&str>) -> bool {
    let given = world.resource_scope(|world, records: Mut<RpgRecords>| {
        world
            .get_mut::<Belongings>(h)
            .map(|mut b| b.add(&records, item, 1, from))
    });
    match given {
        Some(Ok(())) => true,
        Some(Err(e)) => {
            tracing::warn!("workfront: no {item} to give: {e}");
            false
        }
        None => false,
    }
}

fn say(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

fn set_param(world: &mut World, e: Entity, name: &str, v: f32) {
    if let Some(mut p) = world.get_mut::<AnimationParams>(e)
        && p.get(name) != v
    {
        p.set(name, v);
    }
}

/// The hero buys one of the pieces by the wall from the maker at work: paid, handed over, one
/// fewer there. False away from a work, with the maker not at it, none made, the purse short,
/// or a craft the game has no item for.
pub fn buy(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((w, p)) = at_work(world, me) else {
        return false;
    };
    let Some((item, _)) = item_of(w.craft) else {
        return false;
    };
    if !minded(world, &w, &p) || w.made == 0 {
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
    pieces(world, &w.room, false);
    crate::flow::face(world, h, (goods(&p) - me).as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "pay".into(),
    });
    world.write_message(AnimationTrigger {
        entity: w.worker,
        name: "serve_board".into(),
    });
    let n = world.resource::<Workfront>().bought.len();
    say(world, w.worker, h, THERE[n % THERE.len()]);
    world.write_message(StoryEvent {
        kind: "buy".into(),
        actor: Some(h),
        target: Some(w.worker),
        item: w.craft.name().into(),
        place: w.room.clone(),
        amount: cost as f64,
    });
    world
        .resource_mut::<Workfront>()
        .bought
        .push((w.room, item));
    true
}

/// Whether the hero may take a turn at the saw of this work now.
fn may_saw(world: &World, w: &Work, p: &Pitch, me: DVec3) -> bool {
    let day = today(world);
    let f = world.resource::<Workfront>();
    w.craft == Craft::Joiner
        && minded(world, w, p)
        && f.sawing.is_none()
        && !f.sawn.iter().any(|(r, d)| *r == w.room && *d == day)
        && flat(saw_end(p).0, me) <= AT_WORK_M * 0.6
}

/// The hero takes the other end of the carpenter's saw: sawing with him until the board is
/// through ([`HELP_S`]). False away from a carpenter at work, or sawn there today already.
pub fn saw(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((w, p)) = at_work(world, me) else {
        return false;
    };
    if !may_saw(world, &w, &p, me) {
        return false;
    }
    let (at, face) = saw_end(&p);
    crate::flow::face(world, h, face.as_vec3());
    set_param(world, h, SAW_PARAM, 1.0);
    world.resource_mut::<Workfront>().sawing = Some(Sawing {
        room: w.room,
        maker: w.worker,
        at,
        t: 0.0,
    });
    true
}

/// The turn at the saw: through, a board more by the wall and a chit for it; the hero
/// walked off, or the carpenter gone in, it stops (`Update`).
fn sawing(world: &mut World) {
    let Some(mut s) = world.resource::<Workfront>().sawing.clone() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.resource_mut::<Workfront>().sawing = None;
        return;
    };
    let still = pos(world, h).is_some_and(|me| flat(me, s.at) <= SAW_STAY_M);
    let working = world.get_resource::<Crafts>().is_some_and(|c| {
        c.works
            .iter()
            .any(|w| w.room == s.room && w.laid && w.stage == Stage::Working)
    });
    if !still || !working {
        set_param(world, h, SAW_PARAM, 0.0);
        world.resource_mut::<Workfront>().sawing = None;
        return;
    }
    s.t += world.resource::<Time>().delta_secs();
    if s.t < HELP_S {
        world.resource_mut::<Workfront>().sawing = Some(s);
        return;
    }
    set_param(world, h, SAW_PARAM, 0.0);
    pieces(world, &s.room, true);
    let day = today(world);
    let n = {
        let mut f = world.resource_mut::<Workfront>();
        f.sawing = None;
        f.sawn.push((s.room.clone(), day));
        f.sawn.len()
    };
    if let Some(mut b) = world.get_mut::<Belongings>(h) {
        b.chits += 1;
        b.dirty = true;
    }
    say(world, s.maker, h, THANKS[(n - 1) % THANKS.len()]);
    world.write_message(StoryEvent {
        kind: "lent_a_hand".into(),
        actor: Some(h),
        target: Some(s.maker),
        item: "sawing".into(),
        place: s.room,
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

/// The hero lifts one of the pieces left out while the maker is in: into the pack, stolen from
/// the maker, the law told by anyone who saw. False away from a work, with the maker minding
/// it, none made, or a craft the game has no item for.
pub fn lift(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some((w, p)) = at_work(world, me) else {
        return false;
    };
    let Some((item, _)) = item_of(w.craft) else {
        return false;
    };
    if !unwatched(world, &w, &p) || w.made == 0 {
        return false;
    }
    let whose = world
        .get::<crate::people::Person>(w.worker)
        .map_or_else(|| w.room.clone(), |p| p.id.clone());
    if !give(world, h, item, Some(whose.as_str())) {
        return false;
    }
    pieces(world, &w.room, false);
    crate::flow::face(world, h, (goods(&p) - me).as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "take_device".into(),
    });
    let value = price(world, item);
    world.write_message(StoryEvent {
        kind: "crime".into(),
        actor: Some(h),
        item: item.into(),
        place: w.room.clone(),
        amount: value as f64,
        ..Default::default()
    });
    let day = today(world);
    world.resource_mut::<Workfront>().lifted.push(Lift {
        room: w.room,
        maker: w.worker,
        item,
        day,
        seen: false,
    });
    true
}

/// A maker back at its work sees what the hero took gone: it calls out, and word goes round
/// the watch. Work taken in for the day keeps its secret till the next, then it is forgotten
/// (`Update`).
fn missed(world: &mut World) {
    let open: Vec<(usize, Lift)> = world
        .resource::<Workfront>()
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
    let all = works(world);
    for (k, l) in open {
        if l.day < day {
            world.resource_mut::<Workfront>().lifted[k].seen = true;
            continue;
        }
        let back = all
            .iter()
            .any(|(w, p)| w.room == l.room && minded(world, w, p));
        if !back {
            continue;
        }
        world.resource_mut::<Workfront>().lifted[k].seen = true;
        let name = name_of(world, l.maker);
        world.write_message(SpokenLine {
            kind: LineKind::Shout,
            ..SpokenLine::new(l.maker, name, WHO)
        });
        world.write_message(StoryEvent {
            kind: "work_robbed".into(),
            actor: Some(l.maker),
            item: l.item.into(),
            place: l.room.clone(),
            ..Default::default()
        });
        let whose = world
            .get::<crate::people::Person>(l.maker)
            .map_or_else(|| l.room.clone(), |p| p.id.clone());
        if let Some(mut word) = world.get_resource_mut::<crate::owned::StolenWord>() {
            word.goods
                .push((l.item.into(), whose, now_h + crate::owned::WORD_H));
        }
    }
}

/// What the hero may do at a work now; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(String, DVec3, f32)> {
    if world.resource::<Workfront>().sawing.is_some() {
        return None;
    }
    let h = hero(world)?;
    let me = pos(world, h)?;
    let (w, p) = at_work(world, me)?;
    let piece = item_of(w.craft);
    if let Some((_, one)) = piece
        && w.made > 0
        && unwatched(world, &w, &p)
    {
        return Some((format!("Take {one}"), goods(&p), 2.6));
    }
    if may_saw(world, &w, &p, me) {
        return Some((SAW.to_string(), p.piece(), 2.6));
    }
    let (item, one) = piece?;
    if !minded(world, &w, &p) || w.made == 0 {
        return None;
    }
    let cost = price(world, item);
    let chits = world.get::<Belongings>(h).map_or(0, |b| b.chits);
    let unit = if cost == 1 { "chit" } else { "chits" };
    (chits >= cost).then(|| (format!("Buy {one} ({cost} {unit})"), goods(&p), 2.6))
}

/// The use point at the crafts: one prompt at a time (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<WorkPoint>>()
        .iter(world)
        .next();
    let e = match (found, &want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("craft work use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                WorkPoint,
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

/// The use key on the crafts' use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<&Interactable, With<WorkPoint>>,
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
            } else if verb == SAW {
                saw(world, actor)
            } else {
                lift(world, actor)
            };
            if !done {
                tracing::debug!("workfront: nothing for {verb}");
            }
        });
    }
}

/// The works out of doors and the hero's dealings at them, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let all: Vec<String> = world.get_resource::<Crafts>().map_or_else(Vec::new, |c| {
        c.works
            .iter()
            .map(|w| {
                let pitch = c.pitches.get(&w.room).is_some_and(Option::is_some);
                format!(
                    "{} {} {:?} laid {} made {} pitch {pitch}",
                    w.room,
                    w.craft.name(),
                    w.stage,
                    w.laid,
                    w.made
                )
            })
            .collect()
    });
    let f = world.resource::<Workfront>().clone();
    let offered = offer(world).map(|o| o.0);
    let chits = hero(world).and_then(|h| world.get::<Belongings>(h).map(|p| p.chits));
    format!(
        "crafts {all:?}; bought {:?}, sawn {:?}, sawing {:?}, lifted {:?}, offered {offered:?}, \
         chits {chits:?}",
        f.bought, f.sawn, f.sawing, f.lifted
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Workfront>()
        .add_systems(Update, (prompts, use_point, sawing, missed).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the crafts set by the wall are items the game knows and prices; the saw's far end
    /// is across the plank from the carpenter, facing the wall.
    #[test]
    fn the_pieces_are_the_games_items_and_the_saw_end_faces_the_wall() {
        let records = RpgRecords::base();
        for (craft, item, one) in PIECES {
            let d = records
                .items
                .get(item)
                .unwrap_or_else(|| panic!("{craft:?}: no {item}"));
            assert!(d.value_chits >= 1, "{item} priced");
            assert!(one.starts_with("a "), "{one}");
        }
        assert!(item_of(Craft::Cooper).is_none());
        let p = Pitch {
            room: "westend.wainer".into(),
            door: DVec3::ZERO,
            out: DVec3::NEG_Z,
            side: 1.0,
            craft: Craft::Joiner,
            walk: 0.0,
        };
        let (at, face) = saw_end(&p);
        let worker = p.work(0.0);
        // Out past the worker, beyond the plank, and facing back toward the wall.
        assert!(at.z < worker.z - 1.0, "{at:?} vs {worker:?}");
        assert!((face - DVec3::Z).length() < 1e-9);
        assert!(flat(at, worker) < 2.0);
    }
}
