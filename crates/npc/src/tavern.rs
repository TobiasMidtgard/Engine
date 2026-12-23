//! Evenings at the inn. Those who sit at the inn of an evening drink, and it goes to their
//! heads: the tables toast each other, late on the room sings, now and then two who have had
//! too much come to blows while the room stands round, and on the way home the drinkers weave.
//!
//! * **Ale.** Sat at the inn (its block, at its spot) one drinks at its own pace, a little or a
//!   lot that evening ([`RATE_H`]); away from it the ale wears off ([`SOBER_H`]). How drunk it
//!   is ([`Taverns::drunk`], 0 to 1) shows in `drunk` and in its walk: slower, weaving from side
//!   to side ([`sway`]).
//! * **Toasts.** Now and then ([`TOAST_S`]) one at a room of drinkers raises its cup
//!   ("Your health!") and the room drinks with it (`toast`).
//! * **Songs.** Late ([`SONG_H`]), a merry room ([`SONG_ALE`]) strikes up a song: one leads and
//!   the merry sing along (`sing`) for [`SONG_S`].
//! * **Brawls.** Two in one room who have had far too much ([`BRAWL_ALE`]), not of one
//!   household, may fall out, at most once a night in a room: "What did you say?" They square
//!   up (`brawl`) and circle, swinging ([`SWING_S`], AnimationTrigger `punch`, `flinch` on a
//!   hit); the room stands round them in a ring and cheers (`cheer`). The innkeeper comes
//!   between them ([`PART_S`]): "Take it outside!"; else the one hit [`DOWN_AFTER`] times goes
//!   down (`knocked_down`) and the other says so. `brawl` {actor, target, place}, `brawl_over`
//!   {actor: the winner, target: the loser; amount 0 if parted}.
//! * **The game's drinks.** Story words the game writes: `drink` {actor: who, amount: ale}
//!   (one drinks), `round` {place: the inn's room, amount: ale each} (a round stood for the
//!   house: everyone sat there drinks).
//!
//! After the English alehouse of the late middle ages and after (Peter Clark, *The English
//! Alehouse: A Social History 1200-1830*, 1983; Judith Bennett, *Ale, Beer, and Brewsters in
//! England*, 1996): the evening's drinking, healths drunk round the room, singing, and the
//! quarrels and affrays the manor courts fined; and after the tavern brawls of Kingdom Come:
//! Deliverance and Red Dead Redemption 2, where the room rings round and the keeper breaks it up.

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Want};

/// Ale drunk in a game hour sat at the inn, the slowest and the quickest drinker.
pub const RATE_H: [f32; 2] = [0.15, 0.6];
/// Ale worn off in a game hour away from it.
pub const SOBER_H: f32 = 0.3;
/// Drunk from this much ale on, fully at [`FULL_ALE`].
pub const TIPSY_ALE: f32 = 0.4;
pub const FULL_ALE: f32 = 1.2;
/// A toast in a room of drinkers this often (s, the room's own pace in this span) ...
pub const TOAST_S: [f64; 2] = [40.0, 90.0];
/// ... from this many drinkers.
pub const TOAST_FEWEST: usize = 2;
/// Cups held up this long (s).
pub const RAISED_S: f64 = 1.6;
/// Songs from this hour, in a room with this many this merry (ale), this long (s), this
/// far apart (s).
pub const SONG_H: f64 = 20.0;
pub const SONG_ALE: f32 = 0.4;
pub const SONG_FEWEST: usize = 3;
pub const SONG_S: f64 = 35.0;
pub const SONG_GAP_S: f64 = 150.0;
/// Two this drunk may come to blows ...
pub const BRAWL_ALE: f32 = 1.0;
/// ... standing this far apart (m), circling at this (rad/s) ...
pub const SQUARE_M: f64 = 1.3;
pub const CIRCLE_RAD_S: f64 = 0.35;
/// ... swinging this often (s, each its own pace in this span) ...
pub const SWING_S: [f64; 2] = [1.1, 1.9];
/// ... the one hit this often goes down ...
pub const DOWN_AFTER: u32 = 4;
/// ... and lies there this long (s).
pub const DOWN_S: f64 = 6.0;
/// The innkeeper comes between them after this long (s).
pub const PART_S: f64 = 8.0;
/// The room stands round them this far off (m).
pub const RING_M: f64 = 2.4;
/// A brawl that hasn't ended by now ends (s).
pub const BRAWL_MOST_S: f64 = 40.0;
/// On its place in the fight within this, it is held there (m).
pub const HELD_M: f64 = 0.8;

/// A song at the inn.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub room: String,
    pub since: f64,
    pub singers: Vec<Entity>,
}

/// A brawl.
#[derive(Debug, Clone, PartialEq)]
pub struct Brawl {
    pub room: String,
    /// The two, the one who started it first.
    pub fighters: [Entity; 2],
    /// Where they square up, and which way they face at first.
    pub at: DVec3,
    pub turn: f64,
    pub since: f64,
    /// Hits each has taken; when each swings next.
    pub hits: [u32; 2],
    pub next_swing: [f64; 2],
    /// Those standing round; the innkeeper coming to part them.
    pub ring: Vec<Entity>,
    pub keeper: Option<Entity>,
    /// Over: the one down (and till when), or parted.
    pub down: Option<(usize, f64)>,
    pub parted: bool,
}

impl Brawl {
    fn over(&self) -> bool {
        self.down.is_some() || self.parted
    }

    /// Where a fighter stands now (feet), and the way it faces.
    pub fn place_of(&self, k: usize, now: f64) -> (DVec3, Vec3) {
        let a = self.turn + (now - self.since) * CIRCLE_RAD_S;
        let d = DVec3::new(a.cos(), 0.0, a.sin()) * (SQUARE_M * 0.5);
        let at = if k == 0 { self.at + d } else { self.at - d };
        let face = if k == 0 { -d } else { d };
        (at, face.normalize_or(DVec3::X).as_vec3())
    }
}

/// The inns of an evening.
#[derive(Resource, Debug, Default, Clone)]
pub struct Taverns {
    /// No drinking (films, tests that aren't about it).
    pub quiet: bool,
    /// Ale in each drinker.
    pub ale: Vec<(Entity, f32)>,
    last_h: Option<f64>,
    /// When each room toasts next; cups up till when.
    next_toast: Vec<(String, f64)>,
    pub raised: Vec<(Entity, f64)>,
    pub songs: Vec<Song>,
    sung: Vec<(String, f64)>,
    pub brawls: Vec<Brawl>,
    /// (room, night): a brawl there that night already.
    brawled: Vec<(String, i64)>,
    /// Rounds stood for a room, not yet drunk: (room, ale each).
    rounds: Vec<(String, f32)>,
    /// Brawl losers still lying on the floor as their brawl ends ([`crate::hurt`] takes
    /// them up), this step.
    pub(crate) knocked_out: Vec<Entity>,
}

impl Taverns {
    /// How much ale is in `who`.
    pub fn ale_of(&self, who: Entity) -> f32 {
        self.ale.iter().find(|a| a.0 == who).map_or(0.0, |a| a.1)
    }

    /// Give `who` this much ale (the game's drinks, tests).
    pub fn pour(&mut self, who: Entity, ale: f32) {
        match self.ale.iter_mut().find(|a| a.0 == who) {
            Some(a) => a.1 = ale.max(0.0),
            None => self.ale.push((who, ale.max(0.0))),
        }
    }

    /// The game's story words: `drink`, `round`.
    pub(crate) fn hear(&mut self, ev: &StoryEvent) {
        let amount = (ev.amount as f32).max(0.0);
        match ev.kind.as_str() {
            "drink" => {
                if let Some(who) = ev.actor {
                    let a = self.ale_of(who);
                    self.pour(who, a + amount);
                }
            }
            "round" => self.rounds.push((ev.place.clone(), amount)),
            _ => {}
        }
    }

    /// How drunk `who` is (0 to 1).
    pub fn drunk(&self, who: Entity) -> f32 {
        ((self.ale_of(who) - TIPSY_ALE) / (FULL_ALE - TIPSY_ALE)).clamp(0.0, 1.0)
    }

    /// In a brawl: fighting, standing round or parting it.
    pub fn brawl_of(&self, who: Entity) -> Option<&Brawl> {
        self.brawls
            .iter()
            .find(|b| b.fighters.contains(&who) || b.ring.contains(&who) || b.keeper == Some(who))
    }

    /// Busy at the inn beyond its seat (a brawl): no chats, no other plans.
    pub fn busy(&self, who: Entity) -> bool {
        self.brawl_of(who).is_some()
    }

    /// A fighter on its place: where it is held and the way it faces.
    pub(crate) fn held(&self, who: Entity, pos: DVec3, now: f64) -> Option<(DVec3, Vec3)> {
        let b = self.brawls.iter().find(|b| b.fighters.contains(&who))?;
        if b.over() {
            return None;
        }
        let k = b.fighters.iter().position(|f| *f == who)?;
        let (at, face) = b.place_of(k, now);
        (DVec2::new(at.x - pos.x, at.z - pos.z).length() < HELD_M).then_some((at, face))
    }
}

/// The drinker's weave: how far off its way it turns now (radians), and how much slower it
/// goes (a factor), for how drunk it is and a phase of its own.
pub fn sway(drunk: f32, now: f64, phase: f64) -> (f32, f32) {
    let d = drunk.clamp(0.0, 1.0) as f64;
    let turn = d * (0.55 * (now * 1.7 + phase).sin() + 0.25 * (now * 0.63 + phase * 2.3).sin());
    (turn as f32, (1.0 - 0.35 * d) as f32)
}

/// One at the inn this step, as the inn sees it.
pub(crate) struct Drinker {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// Sat at the inn: its room's name.
    pub at_inn: Option<String>,
    /// Its household (none: a household of its own).
    pub house: Option<String>,
    /// Keeps this inn (at work in the room).
    pub keeper_of: Option<String>,
    /// Free to be drawn into a brawl round it.
    pub free: bool,
}

/// The inns' evening: the ale, the toasts and songs, the brawls.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_taverns(
    t: &mut Taverns,
    folk: &[Drinker],
    total_h: f64,
    hour: f64,
    day: u64,
    now: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    if t.quiet {
        t.ale.clear();
        t.songs.clear();
        t.brawls.clear();
        return;
    }
    let dh = t.last_h.map_or(0.0, |l| (total_h - l).clamp(0.0, 0.5)) as f32;
    t.last_h = Some(total_h);
    // The ale: drunk at the inn, worn off away from it.
    for f in folk {
        let rate = {
            let u = (crate::errands::mix((&f.id, day, "ale")) >> 11) as f32 / (1u64 << 53) as f32;
            RATE_H[0] + (RATE_H[1] - RATE_H[0]) * u
        };
        let now_ale = t.ale_of(f.who);
        let next = if f.at_inn.is_some() {
            now_ale + rate * dh
        } else {
            (now_ale - SOBER_H * dh).max(0.0)
        };
        if next != now_ale {
            t.pour(f.who, next);
        }
    }
    // Rounds stood for the house.
    for (room, ale) in std::mem::take(&mut t.rounds) {
        for f in folk
            .iter()
            .filter(|f| f.at_inn.as_deref() == Some(room.as_str()))
        {
            let a = t.ale_of(f.who);
            t.pour(f.who, a + ale);
        }
    }
    t.ale
        .retain(|a| a.1 > 0.0 && folk.iter().any(|f| f.who == a.0));
    let pos_of = |e: Entity| folk.iter().find(|f| f.who == e).map(|f| f.pos);
    // The rooms of drinkers.
    let mut rooms: Vec<String> = folk.iter().filter_map(|f| f.at_inn.clone()).collect();
    rooms.sort();
    rooms.dedup();
    let sat_in = |room: &str| -> Vec<&Drinker> {
        folk.iter()
            .filter(|f| f.at_inn.as_deref() == Some(room))
            .collect()
    };
    t.raised.retain(|r| r.1 > now);
    t.next_toast.retain(|n| rooms.contains(&n.0));
    for room in &rooms {
        let sat = sat_in(room);
        // A toast.
        let next = match t.next_toast.iter().find(|n| &n.0 == room) {
            Some(n) => n.1,
            None => {
                let first = now + pace(room, day, 0, TOAST_S) * 0.5;
                t.next_toast.push((room.clone(), first));
                first
            }
        };
        if now >= next && sat.len() >= TOAST_FEWEST {
            let k = (now * 10.0) as u64;
            let by = sat[(crate::errands::mix((room, k)) as usize) % sat.len()];
            barks.say_quietly(now, by.who, BarkLine::Cheers, by.pos);
            for s in &sat {
                t.raised.push((s.who, now + RAISED_S));
            }
            if let Some(n) = t.next_toast.iter_mut().find(|n| &n.0 == room) {
                n.1 = now + pace(room, day, k, TOAST_S);
            }
        }
        // A song, late, in a merry room.
        let merry: Vec<&&Drinker> = sat.iter().filter(|s| t.ale_of(s.who) >= SONG_ALE).collect();
        let lately = t
            .sung
            .iter()
            .any(|s| &s.0 == room && now - s.1 < SONG_GAP_S);
        if hour >= SONG_H
            && merry.len() >= SONG_FEWEST
            && !lately
            && !t.songs.iter().any(|s| &s.room == room)
        {
            let lead = merry[0];
            barks.say_quietly(now, lead.who, BarkLine::Song, lead.pos);
            t.songs.push(Song {
                room: room.clone(),
                since: now,
                singers: merry.iter().map(|m| m.who).collect(),
            });
            t.sung.retain(|s| &s.0 != room);
            t.sung.push((room.clone(), now));
            events.push(StoryEvent {
                kind: "song".into(),
                actor: Some(lead.who),
                place: room.clone(),
                ..Default::default()
            });
        }
        // Two who have had far too much fall out.
        let night = ((total_h - 12.0) / 24.0).floor() as i64;
        if !t.brawls.iter().any(|b| &b.room == room) && !t.brawled.contains(&(room.clone(), night))
        {
            let mut drunk: Vec<&&Drinker> = sat
                .iter()
                .filter(|s| t.ale_of(s.who) >= BRAWL_ALE && s.free)
                .collect();
            drunk.sort_by(|a, b| a.id.cmp(&b.id));
            let pair = drunk.iter().enumerate().find_map(|(i, a)| {
                drunk[i + 1..]
                    .iter()
                    .find(|b| a.house.is_none() || a.house != b.house)
                    .map(|b| (*a, *b))
            });
            if let Some((a, b)) = pair
                // Not every drunken night comes to blows.
                && !crate::errands::mix((room, night, "brawl")).is_multiple_of(3)
            {
                let (a, b): (&Drinker, &Drinker) = (a, b);
                t.brawled.push((room.clone(), night));
                let at = (a.pos + b.pos) * 0.5;
                let d = b.pos - a.pos;
                let turn = d.z.atan2(d.x) + std::f64::consts::PI;
                barks.say_quietly(now, a.who, BarkLine::WhatDidYouSay, a.pos);
                events.push(StoryEvent {
                    kind: "brawl".into(),
                    actor: Some(a.who),
                    target: Some(b.who),
                    place: room.clone(),
                    ..Default::default()
                });
                let ring: Vec<Entity> = sat
                    .iter()
                    .filter(|s| s.who != a.who && s.who != b.who && s.free)
                    .map(|s| s.who)
                    .collect();
                let keeper = folk
                    .iter()
                    .find(|f| f.keeper_of.as_deref() == Some(room.as_str()) && f.free)
                    .map(|f| f.who);
                let swing = |e: &Drinker, k: u64| now + 0.6 + pace(&e.id, day, k, SWING_S) * 0.5;
                t.brawls.push(Brawl {
                    room: room.clone(),
                    fighters: [a.who, b.who],
                    at: DVec3::new(at.x, a.pos.y.min(b.pos.y), at.z),
                    turn,
                    since: now,
                    hits: [0, 0],
                    next_swing: [swing(a, 1), swing(b, 2)],
                    ring,
                    keeper,
                    down: None,
                    parted: false,
                });
            }
        }
    }
    t.brawled
        .retain(|b| b.1 >= ((total_h - 12.0) / 24.0).floor() as i64 - 1);
    // Songs end; those who went home stop singing.
    t.songs.retain(|s| now - s.since < SONG_S);
    for s in &mut t.songs {
        s.singers.retain(|e| {
            folk.iter()
                .any(|f| f.who == *e && f.at_inn.as_deref() == Some(&s.room))
        });
    }
    // Brawls end: one down long enough, parted, or gone on too long; one who left (taken by
    // the law, gone) ends it too.
    let mut ended = Vec::new();
    for (k, b) in t.brawls.iter().enumerate() {
        let gone = b.fighters.iter().any(|f| pos_of(*f).is_none());
        let done = match b.down {
            Some((_, until)) => now >= until,
            None => b.parted && now - b.since > PART_S + 3.0,
        };
        if gone || done || now - b.since > BRAWL_MOST_S {
            ended.push(k);
        }
    }
    for k in ended.into_iter().rev() {
        let b = t.brawls.remove(k);
        if let Some((loser, _)) = b.down
            && pos_of(b.fighters[loser]).is_some()
        {
            t.knocked_out.push(b.fighters[loser]);
        }
        if b.down.is_none() && !b.parted {
            events.push(StoryEvent {
                kind: "brawl_over".into(),
                actor: Some(b.fighters[0]),
                target: Some(b.fighters[1]),
                place: b.room.clone(),
                amount: 0.0,
                ..Default::default()
            });
        }
        // A fight takes the heat out of them.
        for f in b.fighters {
            let a = t.ale_of(f);
            if a > 0.0 {
                t.pour(f, a - 0.3);
            }
        }
    }
    for b in &mut t.brawls {
        b.ring.retain(|e| pos_of(*e).is_some());
    }
}

/// A span's pace for `key`: somewhere in `span`, the same for the same key.
fn pace(key: &str, day: u64, k: u64, span: [f64; 2]) -> f64 {
    let u = (crate::errands::mix((key, day, k, "pace")) >> 11) as f64 / (1u64 << 53) as f64;
    span[0] + (span[1] - span[0]) * u
}

/// What one in a brawl wants this step: the fighters square up, circle and swing; the room
/// stands round; the innkeeper comes between them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn brawl_want(
    t: &mut Taverns,
    a: &Around,
    id: &str,
    day: u64,
    anim: Option<&mut AnimationParams>,
    triggers: &mut Vec<AnimationTrigger>,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) -> Option<Want> {
    let now = a.now;
    let me = a.me;
    let k = t
        .brawls
        .iter()
        .position(|b| b.fighters.contains(&me) || b.ring.contains(&me) || b.keeper == Some(me))?;
    let b = &mut t.brawls[k];
    let mut want = Want {
        activity: Activity::Brawl,
        ..Default::default()
    };
    fn set(name: &str, on: bool, anim: &mut Option<&mut AnimationParams>) {
        if let Some(an) = anim.as_deref_mut() {
            let v = if on { 1.0 } else { 0.0 };
            if an.values.get(name).copied().unwrap_or(0.0) != v {
                an.set(name, v);
            }
        }
    }
    let mut anim = anim;
    if let Some(i) = b.fighters.iter().position(|f| *f == me) {
        let other = b.fighters[1 - i];
        let (place, face) = b.place_of(i, now);
        match b.down {
            Some((loser, _)) if loser == i => {
                set("brawl", false, &mut anim);
                set("knocked_down", true, &mut anim);
                want.at = Some(a.pos);
                return Some(want);
            }
            Some(_) => {
                // Stands over it.
                set("brawl", false, &mut anim);
                want.at = Some(a.pos);
                want.look = Some(b.at);
                return Some(want);
            }
            None if b.parted => {
                set("brawl", false, &mut anim);
                want.at = Some(a.pos);
                return Some(want);
            }
            None => {}
        }
        set("brawl", true, &mut anim);
        let close = DVec2::new(place.x - a.pos.x, place.z - a.pos.z).length() < HELD_M * 1.5;
        if close && now >= b.next_swing[i] {
            triggers.push(AnimationTrigger {
                entity: me,
                name: "punch".into(),
            });
            let swings = (b.hits[1 - i] + b.hits[i]) as u64;
            // Two in three land.
            if !crate::errands::mix((id, day, swings, "hit")).is_multiple_of(3) {
                b.hits[1 - i] += 1;
                triggers.push(AnimationTrigger {
                    entity: other,
                    name: "flinch".into(),
                });
                if b.hits[1 - i] >= DOWN_AFTER {
                    b.down = Some((1 - i, now + DOWN_S));
                    barks.say_quietly(now, me, BarkLine::AndStayDown, a.pos);
                    events.push(StoryEvent {
                        kind: "brawl_over".into(),
                        actor: Some(me),
                        target: Some(other),
                        place: b.room.clone(),
                        amount: 1.0,
                        ..Default::default()
                    });
                }
            }
            b.next_swing[i] = now + pace(id, day, swings + 7, SWING_S);
        }
        want.at = Some(place);
        want.facing = Some(face);
        want.look = Some(b.at + DVec3::Y * 1.5);
        return Some(want);
    }
    if b.keeper == Some(me) {
        if now - b.since < PART_S || (b.over() && !b.parted) {
            return None;
        }
        let d = DVec2::new(b.at.x - a.pos.x, b.at.z - a.pos.z).length();
        if !b.parted && d < 1.0 {
            b.parted = true;
            barks.say_quietly(now, me, BarkLine::TakeItOutside, a.pos);
            events.push(StoryEvent {
                kind: "brawl_over".into(),
                actor: Some(b.fighters[0]),
                target: Some(b.fighters[1]),
                place: b.room.clone(),
                amount: 0.0,
                ..Default::default()
            });
        }
        want.at = Some(if b.parted { a.pos } else { b.at });
        want.run = !b.parted;
        want.look = Some(b.at + DVec3::Y * 1.5);
        return Some(want);
    }
    // Standing round, cheering them on.
    let n = b.ring.len().max(1);
    let i = b.ring.iter().position(|e| *e == me).unwrap_or(0);
    let ang = b.turn + std::f64::consts::TAU * (i as f64 + 0.5) / n as f64;
    let spot = b.at + DVec3::new(ang.cos(), 0.0, ang.sin()) * RING_M;
    set("cheer", !b.over(), &mut anim);
    want.at = Some(spot);
    want.facing = Some((b.at - spot).as_vec3().with_y(0.0).normalize_or_zero());
    want.look = Some(b.at + DVec3::Y * 1.4);
    Some(want)
}

/// The inn's poses for anyone this step: cups up, singing, how drunk; and out of a brawl,
/// fists down, no cheering, up off the floor (unless `kept_down`: hurt, [`crate::hurt`]).
pub(crate) fn poses(
    t: &Taverns,
    me: Entity,
    now: f64,
    kept_down: bool,
    anim: Option<&mut AnimationParams>,
) {
    let Some(an) = anim else { return };
    let toast = t.raised.iter().any(|r| r.0 == me && r.1 > now);
    let sing = t.songs.iter().any(|s| s.singers.contains(&me));
    let drunk = (t.drunk(me) * 10.0).round() / 10.0;
    let fighting = t.brawl_of(me).is_some();
    let names = [
        ("toast", if toast { 1.0 } else { 0.0 }),
        ("sing", if sing { 1.0 } else { 0.0 }),
        ("drunk", drunk),
        ("brawl", 0.0),
        ("cheer", 0.0),
        ("knocked_down", 0.0),
    ];
    let n = if fighting {
        3
    } else if kept_down {
        5
    } else {
        6
    };
    for (name, v) in names.into_iter().take(n) {
        if an.values.get(name).copied().unwrap_or(0.0) != v {
            an.set(name, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drunk_weave_and_slow_and_the_sober_walk_straight() {
        let (turn, pace) = sway(0.0, 3.0, 1.0);
        assert_eq!((turn, pace), (0.0, 1.0));
        let mut most = 0.0f32;
        let mut flips = 0;
        let mut last = 0.0f32;
        for k in 0..600 {
            let (turn, pace) = sway(1.0, k as f64 * 0.05, 0.7);
            assert!(pace < 0.7);
            most = most.max(turn.abs());
            if turn.signum() != last.signum() && last != 0.0 {
                flips += 1;
            }
            last = turn;
        }
        assert!(most > 0.5 && most < 0.85, "{most}");
        assert!(flips >= 8, "{flips}");
    }

    #[test]
    fn fighters_square_up_across_the_middle_and_face_each_other() {
        let e = |i| Entity::from_raw_u32(i).unwrap();
        let b = Brawl {
            room: "inn".into(),
            fighters: [e(1), e(2)],
            at: DVec3::ZERO,
            turn: 0.3,
            since: 0.0,
            hits: [0, 0],
            next_swing: [0.0, 0.0],
            ring: Vec::new(),
            keeper: None,
            down: None,
            parted: false,
        };
        for now in [0.0, 5.0, 11.0] {
            let (a, fa) = b.place_of(0, now);
            let (c, fc) = b.place_of(1, now);
            assert!((a.distance(c) - SQUARE_M).abs() < 1e-9);
            assert!(fa.dot((c - a).as_vec3().normalize()) > 0.99);
            assert!(fc.dot((a - c).as_vec3().normalize()) > 0.99);
        }
    }
}
