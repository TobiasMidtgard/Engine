//! An evening at the inn: a round for the house, cups up, a song, and a wager on a brawl.
//!
//! NPC AI keeps the inn's evenings ([`engine_npc::tavern`]): those sat drinking grow merry, a
//! room drinks a health now and then ("Your health!"), late on a merry room sings, and two who
//! have had far too much may come to blows while the room rings round them and cheers, until
//! the innkeeper parts them or one goes down. The hero only ever watched. Now, in the tavern's
//! common room:
//!
//! * **A round for the house.** At the bar of an evening with drinkers sat, "Stand a round for
//!   the house" ([`ROUND_EACH`] a head): the room's cups go up to the hero ("To the
//!   stranger!"), everyone drinks it (NPC AI's `round`), and the party sees the hero stand
//!   drink. Once an evening.
//! * **Cups up.** When the room drinks a health, "Raise your cup": the hero's goes up with
//!   theirs (the animation's `toast`) and they drink.
//! * **A song.** When the room sings, "Sing along": the hero sings with them to its end.
//! * **A wager.** Two at it in a brawl, "Put a chit on Tobb" on the one the hero looks to: the
//!   ring takes it, and the hero cheers them on. If the other goes down the hero has
//!   [`PAYS`] back; parted, the chit back. Right by them, "Step between them" parts them as the
//!   innkeeper would ("Enough! Take it outside!"), and the party sees mercy.
//! * **The hero's own cup.** What they drink here makes them merry ([`Merry`]: the
//!   animation's `drunk` loll), and it wears off as NPC AI's ale does.
//!
//! As the English alehouse of an evening, the healths and the songs and the affrays the manor
//! courts fined (Peter Clark, *The English Alehouse*), and the tavern of Kingdom Come:
//! Deliverance, where you can buy the house a round and the room rings round a fight.

use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::{GameClock, LineKind, SpokenLine, StoryEvent};
use engine_npc::tavern::{Brawl, FULL_ALE, RAISED_S, RING_M, SOBER_H, TIPSY_ALE, Taverns};
use engine_rpg::{Belongings, Party};

use crate::flow::hero;

/// The room it all happens in.
const ROOM: &str = crate::tavern::COMMON;
/// A round costs this many chits a head sat drinking.
pub const ROUND_EACH: u64 = 1;
/// A round is this much ale in each (NPC AI's measure).
pub const ROUND_ALE: f32 = 0.25;
/// The hero's cup: this much ale a drink.
pub const CUP_ALE: f32 = 0.15;
/// A round wants this many sat drinking.
pub const ROUND_FEWEST: usize = 3;
/// "Stand a round" from this near the bar's spot (m, the innkeeper's place behind the
/// counter), from this hour of the evening.
pub const BAR_M: f64 = 2.6;
pub const EVENING_H: f64 = 17.0;
/// The bar's spot, by name.
const BAR: &str = "tavern bar spot";
/// A winning chit brings this many back.
pub const PAYS: u64 = 3;
/// "Step between them" from this near the brawl's middle (m).
pub const PART_M: f64 = 1.6;
const ROUND: &str = "Stand a round for the house";
const CUP: &str = "Raise your cup";
const SING: &str = "Sing along";
const PART: &str = "Step between them";
const TO_THE_HERO: [&str; 3] = [
    "To the stranger! Your health!",
    "A round! Here's to you, friend!",
    "Drink up, lads, it's on our friend here!",
];
const ENOUGH: &str = "Enough! Take it outside!";
const PAID: &str = "There's your winnings. Don't spend it all in here.";

/// The hero's merriment: their ale, the cup up till when, the song they sing in, an evening's
/// round stood, the toast already joined.
#[derive(Resource, Debug, Clone, Default)]
pub struct Merry {
    pub ale: f32,
    pub cup_until: f64,
    pub singing: Option<f64>,
    pub round_day: Option<u64>,
    pub toasted: f64,
    last_h: Option<f64>,
    /// A chit on a fighter: the brawl (when it began), the one backed.
    pub bet: Option<(f64, Entity)>,
    /// The poses last given the hero (toast, sing, cheer, drunk): only a change is written,
    /// so others' poses aren't fought over.
    shown: [f32; 4],
}

impl Merry {
    /// How merry, 0 to 1, as NPC AI reckons its drinkers.
    pub fn drunk(&self) -> f32 {
        ((self.ale - TIPSY_ALE) / (FULL_ALE - TIPSY_ALE)).clamp(0.0, 1.0)
    }
}

/// The use point at the inn.
#[derive(Component, Debug, Clone, Copy)]
struct InnPoint;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

fn now(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// Is `e` in the common room?
fn in_room(world: &mut World, e: Entity) -> bool {
    pos(world, e).is_some_and(|p| crate::owned::room_at(world, p).as_deref() == Some(ROOM))
}

/// Those drinking in the common room now (NPC AI's ale in them and sat there).
pub fn drinkers(world: &mut World) -> Vec<Entity> {
    let ale: Vec<Entity> = world
        .get_resource::<Taverns>()
        .map(|t| t.ale.iter().filter(|a| a.1 > 0.0).map(|a| a.0).collect())
        .unwrap_or_default();
    ale.into_iter().filter(|&e| in_room(world, e)).collect()
}

/// The room's brawl, while it goes on.
pub fn brawl(world: &World) -> Option<Brawl> {
    world
        .get_resource::<Taverns>()?
        .brawls
        .iter()
        .find(|b| b.room == ROOM && b.down.is_none() && !b.parted)
        .cloned()
}

/// Which of two fighters the hero looks to more.
pub fn looked_to(me: DVec3, facing: Vec3, a: DVec3, b: DVec3) -> usize {
    let along = |p: DVec3| {
        let d = (p - me).with_y(0.0).normalize_or(DVec3::Z).as_vec3();
        facing.dot(d)
    };
    usize::from(along(b) > along(a))
}

/// What a chit on `backed` brings back once `b` is over: [`PAYS`] if the other went down, the
/// chit if they were parted, none if `backed` went down (or it isn't over).
pub fn payout(b: &Brawl, backed: Entity) -> u64 {
    match b.down {
        Some((k, _)) if b.fighters[k] != backed => PAYS,
        Some(_) => 0,
        None if b.parted => 1,
        None => 0,
    }
}

/// Pays `cost` from the hero's purse, if it holds it.
fn pay(world: &mut World, h: Entity, cost: u64) -> bool {
    let Some(mut b) = world.get_mut::<Belongings>(h) else {
        return false;
    };
    if b.chits < cost {
        return false;
    }
    b.chits -= cost;
    b.dirty = true;
    true
}

fn approve(world: &mut World, h: Entity, deed: &str) {
    let members: Vec<Entity> = world
        .get::<Party>(h)
        .map(|party| party.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    for m in members {
        engine_rpg::party::approve(world, h, m, deed, None);
    }
}

/// The hero drinks a cup.
fn drink(world: &mut World, h: Entity) {
    world.resource_mut::<Merry>().ale += CUP_ALE;
    world.write_message(StoryEvent {
        kind: "drink".into(),
        actor: Some(h),
        place: ROOM.into(),
        amount: f64::from(CUP_ALE),
        ..Default::default()
    });
}

/// The bar's spot (world, its floor).
fn bar(world: &mut World) -> Option<DVec3> {
    world
        .query::<(&Name, &GlobalTransform)>()
        .iter(world)
        .find(|(n, _)| n.as_str() == BAR)
        .map(|(_, g)| g.translation())
}

/// Is `p` at the bar?
fn at_bar(world: &mut World, p: DVec3) -> bool {
    bar(world).is_some_and(|b| flat(b, p) <= BAR_M)
}

/// The hour of the evening (from [`EVENING_H`] to two after midnight).
fn evening(world: &World) -> bool {
    world
        .get_resource::<GameClock>()
        .is_some_and(|c| c.hour() >= EVENING_H || c.hour() < 2.0)
}

fn today(world: &World) -> u64 {
    world.get_resource::<GameClock>().map_or(0, |c| c.day())
}

/// The hero stands the house a round: paid for each sat drinking, everyone's cup up to them,
/// drunk. False away from the bar, by day, with too few sat, one stood already this evening,
/// or the purse short.
pub fn stand_round(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    if !evening(world)
        || world.resource::<Merry>().round_day == Some(today(world))
        || !at_bar(world, me)
    {
        return false;
    }
    let folk = drinkers(world);
    if folk.len() < ROUND_FEWEST || !pay(world, h, ROUND_EACH * folk.len() as u64) {
        return false;
    }
    world.write_message(StoryEvent {
        kind: "round".into(),
        actor: Some(h),
        place: ROOM.into(),
        amount: f64::from(ROUND_ALE),
        ..Default::default()
    });
    let (t, day) = (now(world), today(world));
    if let Some(mut tv) = world.get_resource_mut::<Taverns>() {
        for &e in &folk {
            tv.raised.push((e, t + RAISED_S * 1.5));
        }
    }
    let by = folk[(t as usize) % folk.len()];
    let name = name_of(world, by);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(by, name, TO_THE_HERO[day as usize % TO_THE_HERO.len()])
    });
    {
        let mut m = world.resource_mut::<Merry>();
        m.round_day = Some(day);
        m.cup_until = t + RAISED_S * 1.5;
        m.toasted = t + RAISED_S * 1.5;
    }
    drink(world, h);
    approve(world, h, "drink");
    true
}

/// When the room has its cups up: until when.
fn toast_until(world: &mut World) -> Option<f64> {
    let t = now(world);
    let up: Vec<(Entity, f64)> = world
        .get_resource::<Taverns>()?
        .raised
        .iter()
        .filter(|r| r.1 > t)
        .copied()
        .collect();
    up.into_iter()
        .filter(|&(e, _)| in_room(world, e))
        .map(|(_, until)| until)
        .max_by(f64::total_cmp)
}

/// The hero raises their cup with the room's health and drinks. False with no health drunk
/// now, or joined already.
pub fn raise_cup(world: &mut World, h: Entity) -> bool {
    if !in_room(world, h) {
        return false;
    }
    let Some(until) = toast_until(world) else {
        return false;
    };
    if world.resource::<Merry>().toasted >= until {
        return false;
    }
    let t = now(world);
    {
        let mut m = world.resource_mut::<Merry>();
        m.cup_until = until.max(t + RAISED_S);
        m.toasted = until;
    }
    drink(world, h);
    true
}

/// The room's song, while it goes on: since when.
fn song(world: &World) -> Option<f64> {
    world
        .get_resource::<Taverns>()?
        .songs
        .iter()
        .find(|s| s.room == ROOM)
        .map(|s| s.since)
}

/// The hero sings along with the room's song, to its end. False with none sung, or singing.
pub fn sing(world: &mut World, h: Entity) -> bool {
    if !in_room(world, h) {
        return false;
    }
    let Some(since) = song(world) else {
        return false;
    };
    if world.resource::<Merry>().singing == Some(since) {
        return false;
    }
    world.resource_mut::<Merry>().singing = Some(since);
    true
}

/// The fighter the hero would back now (the one they look to), if a brawl is on near them
/// and they have no chit on it yet.
fn to_back(world: &World, h: Entity) -> Option<(Brawl, usize)> {
    let b = brawl(world)?;
    let me = pos(world, h)?;
    if flat(me, b.at) > RING_M + 2.5
        || world
            .resource::<Merry>()
            .bet
            .is_some_and(|(since, _)| since == b.since)
    {
        return None;
    }
    let t = now(world);
    let (a, z) = (b.place_of(0, t).0, b.place_of(1, t).0);
    let k = looked_to(me, crate::flow::facing(world, h), a, z);
    Some((b, k))
}

/// The hero puts a chit on the fighter they look to. False with no brawl near, a chit on it
/// already, or none in the purse.
pub fn bet(world: &mut World, h: Entity) -> bool {
    let Some((b, k)) = to_back(world, h) else {
        return false;
    };
    if !pay(world, h, 1) {
        return false;
    }
    world.resource_mut::<Merry>().bet = Some((b.since, b.fighters[k]));
    true
}

/// The hero steps between the two and parts them. False with no brawl, or not right by it.
pub fn part(world: &mut World, h: Entity) -> bool {
    let Some(me) = pos(world, h) else {
        return false;
    };
    let Some(b) = brawl(world) else {
        return false;
    };
    if flat(me, b.at) > PART_M {
        return false;
    }
    if let Some(mut tv) = world.get_resource_mut::<Taverns>()
        && let Some(x) = tv.brawls.iter_mut().find(|x| x.since == b.since)
    {
        x.parted = true;
    }
    let name = name_of(world, h);
    world.write_message(SpokenLine {
        kind: LineKind::Shout,
        ..SpokenLine::new(h, name, ENOUGH)
    });
    // As NPC AI tells it when the innkeeper parts them (none won), and the hero's part.
    world.write_message(StoryEvent {
        kind: "brawl_over".into(),
        actor: Some(b.fighters[0]),
        target: Some(b.fighters[1]),
        place: ROOM.into(),
        amount: 0.0,
        ..Default::default()
    });
    world.write_message(StoryEvent {
        kind: "brawl_parted".into(),
        actor: Some(h),
        target: Some(b.fighters[0]),
        place: ROOM.into(),
        ..Default::default()
    });
    approve(world, h, "mercy");
    true
}

/// The ring settles the hero's chit once the brawl it was on is over (`Update`).
fn settle(world: &mut World) {
    let Some((since, backed)) = world.resource::<Merry>().bet else {
        return;
    };
    let Some(b) = world
        .get_resource::<Taverns>()
        .and_then(|t| t.brawls.iter().find(|b| b.since == since).cloned())
    else {
        // Over with nobody down and nobody parting them (it went on too long, one was taken
        // away): the stakes go back.
        world.resource_mut::<Merry>().bet = None;
        if let Some(h) = hero(world)
            && let Some(mut p) = world.get_mut::<Belongings>(h)
        {
            p.chits += 1;
            p.dirty = true;
        }
        return;
    };
    if b.down.is_none() && !b.parted {
        return;
    }
    world.resource_mut::<Merry>().bet = None;
    let won = payout(&b, backed);
    let Some(h) = hero(world) else { return };
    if won == 0 {
        return;
    }
    if let Some(mut p) = world.get_mut::<Belongings>(h) {
        p.chits += won;
        p.dirty = true;
    }
    if let Some(k) = b.keeper.or_else(|| b.ring.first().copied()) {
        let name = name_of(world, k);
        world.write_message(SpokenLine {
            kind: LineKind::Bark,
            to: Some(h),
            ..SpokenLine::new(k, name, PAID)
        });
    }
    world.write_message(StoryEvent {
        kind: "wager_won".into(),
        actor: Some(h),
        target: Some(backed),
        place: ROOM.into(),
        amount: won as f64,
        ..Default::default()
    });
}

/// The hero's poses at the inn: the cup up, singing, cheering their man on, and how merry; the
/// ale wearing off (`Update`).
fn poses(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let t = now(world);
    let total_h = world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.total_hours());
    let song_on = song(world);
    let brawl_on = brawl(world).map(|b| b.since);
    let (want, shown) = {
        let mut m = world.resource_mut::<Merry>();
        let dh = m.last_h.map_or(0.0, |l| (total_h - l).clamp(0.0, 0.5)) as f32;
        m.last_h = Some(total_h);
        m.ale = (m.ale - SOBER_H * dh).max(0.0);
        if m.singing.is_some() && m.singing != song_on {
            m.singing = None;
        }
        let cheer = m.bet.is_some_and(|(since, _)| Some(since) == brawl_on);
        let on = |b: bool| f32::from(u8::from(b));
        let want = [
            on(m.cup_until > t),
            on(m.singing.is_some()),
            on(cheer),
            (m.drunk() * 10.0).round() / 10.0,
        ];
        let shown = m.shown;
        m.shown = want;
        (want, shown)
    };
    if want == shown {
        return;
    }
    let mut p = world.get::<AnimationParams>(h).cloned().unwrap_or_default();
    for (k, name) in ["toast", "sing", "cheer", "drunk"].into_iter().enumerate() {
        if want[k] != shown[k] {
            p.set(name, want[k]);
        }
    }
    world.entity_mut(h).insert(p);
}

/// What the hero may do at the inn now; where the prompt goes and from how far.
fn offer(world: &mut World) -> Option<(String, DVec3, f32)> {
    let h = hero(world)?;
    let me = pos(world, h)?;
    if let Some(b) = brawl(world)
        && flat(me, b.at) <= PART_M
    {
        return Some((PART.into(), b.at + DVec3::Y * 1.2, PART_M as f32 + 0.4));
    }
    let chits = world.get::<Belongings>(h).map_or(0, |p| p.chits);
    if let Some((b, k)) = to_back(world, h)
        && chits > 0
    {
        let t = now(world);
        let at = b.place_of(k, t).0 + DVec3::Y * 1.9;
        let name = name_of(world, b.fighters[k]);
        let first = name.split(' ').next().unwrap_or("him").to_string();
        return Some((format!("Put a chit on {first}"), at, (RING_M + 4.0) as f32));
    }
    if !in_room(world, h) {
        return None;
    }
    let m = world.resource::<Merry>().clone();
    // At the hero: whatever they look at, a toast or a song is theirs to join while it lasts.
    let here = me + DVec3::Y * 0.3;
    if let Some(since) = song(world)
        && m.singing != Some(since)
    {
        return Some((SING.into(), here, 3.0));
    }
    if let Some(until) = toast_until(world)
        && m.toasted < until
    {
        return Some((CUP.into(), here, 3.0));
    }
    let b = bar(world)?;
    if evening(world) && m.round_day != Some(today(world)) && flat(b, me) <= BAR_M {
        let n = drinkers(world).len();
        if n >= ROUND_FEWEST && chits >= ROUND_EACH * n as u64 {
            // Over the counter before the innkeeper.
            let toward = (me - b).with_y(0.0).normalize_or(DVec3::NEG_X);
            let top = b + toward * 0.5 + DVec3::Y * 1.1;
            return Some((ROUND.into(), top, BAR_M as f32 + 0.6));
        }
    }
    None
}

/// The use point at the inn: one prompt at a time (`Update`).
fn prompts(world: &mut World) {
    let want = offer(world);
    let found = world
        .query_filtered::<Entity, With<InnPoint>>()
        .iter(world)
        .next();
    let e = match (found, &want) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("inn use point"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                InnPoint,
                Interactable {
                    enabled: false,
                    ..Interactable::new(ROUND).reach(3.0)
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

/// The use key on the inn's use point (`Update`).
fn use_point(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    points: Query<&Interactable, With<InnPoint>>,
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
            let done = match verb.as_str() {
                ROUND => stand_round(world, actor),
                CUP => raise_cup(world, actor),
                SING => sing(world, actor),
                PART => part(world, actor),
                _ => bet(world, actor),
            };
            if !done {
                tracing::debug!("alehouse: nothing for {verb}");
            }
        });
    }
}

/// The room's evening and the hero's part in it, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let folk = drinkers(world);
    let names: Vec<String> = folk.iter().map(|&e| name_of(world, e)).collect();
    let (toasts, songs, brawls) = world.get_resource::<Taverns>().map_or((0, 0, 0), |t| {
        (t.raised.len(), t.songs.len(), t.brawls.len())
    });
    let b = brawl(world).map(|b| {
        let n = [name_of(world, b.fighters[0]), name_of(world, b.fighters[1])];
        format!(
            "{} v {} hits {:?} ring {}",
            n[0],
            n[1],
            b.hits,
            b.ring.len()
        )
    });
    let m = world.resource::<Merry>().clone();
    let chits = hero(world).and_then(|h| world.get::<Belongings>(h).map(|p| p.chits));
    let offered = offer(world).map(|o| o.0);
    format!(
        "drinkers {names:?}, cups up {toasts}, songs {songs}, brawls {brawls} {b:?}, merry {:.2} \
         singing {:?} bet {:?} round {:?}, chits {chits:?}, offered {offered:?}",
        m.ale, m.singing, m.bet, m.round_day
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Merry>()
        .init_resource::<Taverns>()
        .add_systems(Update, (prompts, use_point, settle, poses).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brawl(down: Option<usize>, parted: bool, a: Entity, b: Entity) -> Brawl {
        Brawl {
            room: ROOM.into(),
            fighters: [a, b],
            at: DVec3::ZERO,
            turn: 0.0,
            since: 1.0,
            hits: [0, 0],
            next_swing: [0.0, 0.0],
            ring: Vec::new(),
            keeper: None,
            down: down.map(|k| (k, 9.0)),
            parted,
        }
    }

    /// A chit on the one left standing pays three; on the one down, nothing; parted, the chit
    /// back; still going, nothing yet.
    #[test]
    fn the_ring_pays_the_one_who_backed_the_winner() {
        let mut w = World::new();
        let (a, b) = (w.spawn_empty().id(), w.spawn_empty().id());
        assert_eq!(payout(&brawl(Some(1), false, a, b), a), PAYS);
        assert_eq!(payout(&brawl(Some(0), false, a, b), a), 0);
        assert_eq!(payout(&brawl(None, true, a, b), b), 1);
        assert_eq!(payout(&brawl(None, false, a, b), b), 0);
    }

    /// The chit goes on the fighter the hero looks to.
    #[test]
    fn the_chit_goes_on_the_one_looked_to() {
        let me = DVec3::ZERO;
        let (a, b) = (DVec3::new(-1.0, 0.0, -3.0), DVec3::new(1.0, 0.0, -3.0));
        assert_eq!(
            looked_to(me, Vec3::new(-0.3, 0.0, -1.0).normalize(), a, b),
            0
        );
        assert_eq!(
            looked_to(me, Vec3::new(0.3, 0.0, -1.0).normalize(), a, b),
            1
        );
    }

    /// Merry as NPC AI's drinkers are: sober under a tipsy measure, full at its full one.
    #[test]
    fn the_hero_grows_merry_as_the_drinkers_do() {
        let mut m = Merry::default();
        assert_eq!(m.drunk(), 0.0);
        m.ale = TIPSY_ALE + (FULL_ALE - TIPSY_ALE) * 0.5;
        assert!((m.drunk() - 0.5).abs() < 1e-5);
        m.ale = FULL_ALE * 2.0;
        assert_eq!(m.drunk(), 1.0);
        const { assert!(CUP_ALE * 3.0 > TIPSY_ALE) };
    }
}
