//! Villagers stop to talk, talk at table, and greet you.
//!
//! * **Meeting in the street.** Two residents out and about (walking somewhere, or standing
//!   about) who come within [`MEET_M`] of each other and see each other may stop and talk:
//!   whether they do is a hash of the two and the day ([`STOP_CHANCE`]), so the same pair
//!   decides the same way all day, and each pair decides once a day. They step to the two
//!   sides of a small circle and face each other at a conversational distance, and talk for a
//!   while ([`CHAT_S`]), then go on to where their day was taking them. A third or fourth who
//!   passes may join ([`JOIN_CHANCE`]); the circle opens to take them, everyone spaced round it
//!   facing its middle (Kendon's F-formation: the members share the space between them, the
//!   "o-space", and stand on a ring round it). After a talk they don't stop again for a while
//!   ([`COOLDOWN_S`]).
//! * **Turns.** In every group one talks at a time, for a few seconds ([`TURN_S`]), with the
//!   hands (the `talk_gesture` param, `talk_gesture_kind` picking the gesture), and the others
//!   look at whoever is talking; now and then nobody does for a moment.
//! * **At table.** Those sitting near each other in one room to eat or drink (a household at
//!   dinner, a table in the inn) talk the same way, by turns, without getting up.
//! * **Greeting you.** A resident who passes close to you ([`GREET_M`]) and sees you greets you
//!   once a day ("Good day", [`BarkLine::Greet`], quietly: a greeting is no alarm), waving a
//!   hand as they say it.

use std::hash::Hash;

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::bark::Barks;
use crate::days::{Activity, Around, Phase, Want};
use crate::world_model::Sight;

/// Two who come this near and see each other meet (meters).
pub const MEET_M: f64 = 4.5;
/// The share of pairs who stop and talk when they meet (decided once a day for each pair).
pub const STOP_CHANCE: f64 = 0.4;
/// A passer this near a group may join it (meters), and does with this chance; groups take
/// up to [`GROUP_MAX`].
pub const JOIN_M: f64 = 5.0;
pub const JOIN_CHANCE: f64 = 0.5;
pub const GROUP_MAX: usize = 4;
/// How long a talk in the street lasts (seconds, between the two by a hash).
pub const CHAT_S: [f64; 2] = [25.0, 80.0];
/// After a talk, no new one for this long (seconds).
pub const COOLDOWN_S: f64 = 120.0;
/// Neighbours in a talking circle stand this far apart (meters); two face each other this far
/// apart.
pub const SPACING_M: f64 = 1.1;
/// A turn at talking lasts this long (seconds, by a hash); one turn in this many is a pause.
pub const TURN_S: [f64; 2] = [1.6, 4.5];
pub const PAUSE_EVERY: u64 = 7;
/// Seated within this of each other in one room is one table (meters).
pub const TABLE_M: f64 = 2.8;
/// A resident this near you who sees you greets you, once a day (meters); its hand stays up
/// this long (seconds).
pub const GREET_M: f64 = 4.0;
pub const GREET_S: f64 = 1.3;
/// How often residents look for someone to meet (seconds).
pub const LOOK_S: f64 = 0.5;

/// A group talking: in the street (standing round `centre`) or at table (seated).
#[derive(Debug, Clone, PartialEq)]
pub struct ChatGroup {
    pub key: u64,
    pub centre: DVec3,
    pub members: Vec<Entity>,
    pub seated: bool,
    pub began: f64,
    /// When it breaks up (seated: while they sit).
    pub until: f64,
    /// Who is talking (an index into `members`; `None`: a pause).
    pub speaker: Option<usize>,
    pub next_turn: f64,
    pub turns: u64,
    /// The ring's turn: member 0's place is this way from the middle (radians).
    pub turn: f64,
}

impl ChatGroup {
    /// Where member `k` of `n` stands: on a ring round the middle, spaced [`SPACING_M`] apart
    /// (two face each other across it), turned by [`ChatGroup::turn`].
    pub fn slot(&self, k: usize) -> DVec3 {
        let n = self.members.len().max(2);
        let r = if n == 2 {
            SPACING_M * 0.5
        } else {
            SPACING_M * 0.5 / (std::f64::consts::PI / n as f64).sin()
        };
        let a = self.turn + std::f64::consts::TAU * k as f64 / n as f64;
        self.centre + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
    }
}

/// The village's talk: the groups, who has met whom today, who has greeted you today.
#[derive(Resource, Debug, Default, Clone)]
pub struct Chats {
    /// No new talks or greetings (a cutscene; a film's "before").
    pub quiet: bool,
    pub groups: Vec<ChatGroup>,
    /// Pairs (and passers and groups) that have decided today: their hash, the day.
    met: Vec<(u64, u64)>,
    /// Residents who greeted a focus today (resident, focus, day), and the hands still up.
    pub greeted: Vec<(Entity, Entity, u64)>,
    hands: Vec<(Entity, f64)>,
    /// When the waving hands were last moved (seconds).
    waved: f64,
    next_look: f64,
    next_tables: f64,
}

impl Chats {
    pub fn group(&self, key: u64) -> Option<&ChatGroup> {
        self.groups.iter().find(|g| g.key == key)
    }

    fn decided(&mut self, h: u64, day: u64) -> bool {
        if self.met.iter().any(|&(m, d)| m == h && d == day) {
            return true;
        }
        self.met.retain(|&(_, d)| d + 1 >= day);
        self.met.push((h, day));
        false
    }
}

fn mix(parts: impl Hash) -> u64 {
    crate::errands::mix(parts)
}

/// Do the residents `a` and `b` stop to talk if they meet on `day`? (Each pair decides once a
/// day, the same way all that day.)
pub fn would_stop(a: &str, b: &str, day: u64) -> bool {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    unit(mix((mix((x, y, "meet")), day))) < STOP_CHANCE
}

/// 0..1 from a hash.
fn unit(h: u64) -> f64 {
    (h % 10_000) as f64 / 10_000.0
}

/// A resident as the talk sees it this step.
struct Person {
    e: Entity,
    id: String,
    pos: DVec3,
    facing: Vec3,
    room: String,
    /// Out and about: walking between places, or standing about.
    free: bool,
    /// Sitting to eat or drink.
    seated: bool,
    /// Not asleep.
    awake: bool,
    chat: Option<u64>,
    cool: bool,
}

/// The talk before each resident's own step: groups that break up, pairs that meet, passers
/// who join, tables, whose turn it is (the hands), and greetings.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_chats(
    c: &mut Chats,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    focus: &[Entity],
    indoors: Option<&engine_world::Indoors>,
    sight: &Sight,
    knows: &dyn Fn(Entity, Entity) -> bool,
    now: f64,
    day: u64,
    word: &crate::word::Word,
    night: &crate::watch::Night,
    regards: &crate::regard::Regards,
    plays: &crate::play::Plays,
    dances: &crate::merry::Dances,
    taverns: &crate::tavern::Taverns,
    engaged: &dyn Fn(Entity) -> bool,
    barks: &mut Barks,
) {
    // Who can talk: not fighting, not far, not on an errand, in a fire or a hue, nor keeping
    // an eye on someone.
    macro_rules! busy {
        ($item:expr) => {
            $item.8
                || $item.9.is_some_and(|n| n.active)
                || $item.10.is_some()
                || $item.2.alarm.is_some()
                || $item.2.hue.is_some()
                || $item.2.fright.is_some()
                || $item.2.at_body.is_some()
                || $item.2.mourning.is_some()
                || $item.2.dead
                || regards.busy($item.0)
                || night.busy($item.0)
                || word.wary_of($item.0).is_some()
                || plays.of($item.0).is_some()
                || dances.of($item.0).is_some()
                || taverns.busy($item.0)
                || engaged($item.0)
        };
    }
    // Groups whose members have gone elsewhere, or whose time is up, break up.
    let mut gone: Vec<(Entity, u64)> = Vec::new();
    for g in &mut c.groups {
        g.members.retain(|&m| {
            let ok = residents
                .get(m)
                .is_ok_and(|item| !busy!(item) && item.2.chat == Some(g.key));
            if !ok {
                gone.push((m, g.key));
            }
            ok
        });
    }
    c.groups.retain(|g| {
        let over = g.members.len() < 2 || (!g.seated && now >= g.until);
        if over {
            gone.extend(g.members.iter().map(|&m| (m, g.key)));
        }
        !over
    });
    for (m, key) in gone {
        if let Ok(mut item) = residents.get_mut(m)
            && item.2.chat == Some(key)
        {
            item.2.chat = None;
            item.2.chat_cool = now + COOLDOWN_S;
            hands(item.7.as_deref_mut(), 0.0, 0);
        }
    }
    let people: Vec<Person> = residents
        .iter()
        .filter(|item| !busy!(item))
        .map(|item| {
            let st = item.2;
            let walking = st.phase == Phase::Going && !st.running();
            // Not yet set going on its day (`Phase::New`, placed at its spot first): not about.
            let about =
                st.activity == Activity::Wander && matches!(st.phase, Phase::Idle | Phase::Using);
            let seated = st.phase == Phase::Using
                && st.action == "sit"
                && matches!(st.activity, Activity::Eat | Activity::Inn);
            Person {
                e: item.0,
                id: item.1.id.clone(),
                pos: item.3.translation,
                facing: (item.3.rotation * Vec3::NEG_Z)
                    .with_y(0.0)
                    .normalize_or_zero(),
                room: if seated {
                    indoors
                        .and_then(|i| i.room_at(item.3.translation))
                        .map(|r| r.name.clone())
                        .unwrap_or_default()
                } else {
                    String::new()
                },
                free: (walking || about) && st.activity != Activity::Sleep,
                seated,
                awake: st.activity != Activity::Sleep && st.phase != Phase::New,
                chat: st.chat,
                cool: now < st.chat_cool,
            }
        })
        .collect();
    let eye = |p: &Person| p.pos + DVec3::Y * 1.6;
    let mut join: Vec<(Entity, u64)> = Vec::new();
    if now >= c.next_look && !c.quiet {
        c.next_look = now + LOOK_S;
        // Passers join a group in the street.
        for p in people
            .iter()
            .filter(|p| p.free && p.chat.is_none() && !p.cool)
        {
            let Some(g) = c.groups.iter().find(|g| {
                !g.seated
                    && g.members.len() < GROUP_MAX
                    && g.centre.distance(p.pos) <= JOIN_M
                    && now < g.until - 8.0
            }) else {
                continue;
            };
            let h = mix((&p.id, g.key, "join"));
            let key = g.key;
            if !c.decided(h, day) && unit(h) < JOIN_CHANCE {
                join.push((p.e, key));
            }
        }
        // Two meet.
        let free: Vec<&Person> = people
            .iter()
            .filter(|p| p.free && p.chat.is_none() && !p.cool && !join.iter().any(|j| j.0 == p.e))
            .collect();
        let mut taken: Vec<Entity> = Vec::new();
        for (i, a) in free.iter().enumerate() {
            for b in &free[i + 1..] {
                if taken.contains(&a.e) || taken.contains(&b.e) {
                    continue;
                }
                if a.pos.distance(b.pos) > MEET_M || (a.pos.y - b.pos.y).abs() > 1.5 {
                    continue;
                }
                let seen = |x: &Person, y: &Person| {
                    crate::law::notices(
                        sight,
                        eye(x),
                        x.facing,
                        y.pos + DVec3::Y,
                        MEET_M,
                        false,
                        &[x.e, y.e],
                    )
                };
                if !seen(a, b) || !seen(b, a) {
                    continue;
                }
                let (x, y) = if a.id < b.id { (a, b) } else { (b, a) };
                let h = mix((x.id.as_str(), y.id.as_str(), "meet"));
                if c.decided(h, day) || !would_stop(&x.id, &y.id, day) {
                    continue;
                }
                let key = mix((h, day, (now * 10.0) as u64));
                let len = CHAT_S[0] + (CHAT_S[1] - CHAT_S[0]) * unit(key >> 8);
                let centre = (a.pos + b.pos) * 0.5;
                c.groups.push(ChatGroup {
                    key,
                    centre: DVec3::new(centre.x, a.pos.y.min(b.pos.y), centre.z),
                    // (Filled below, as those who join are, and laid out.)
                    members: Vec::new(),
                    seated: false,
                    began: now,
                    until: now + len,
                    speaker: None,
                    next_turn: now + 0.8,
                    turns: 0,
                    turn: 0.0,
                });
                taken.extend([a.e, b.e]);
                join.extend([(a.e, key), (b.e, key)]);
            }
        }
    }
    // Tables: those sitting together in one room.
    if now >= c.next_tables && !c.quiet {
        c.next_tables = now + 1.0;
        let seated: Vec<&Person> = people.iter().filter(|p| p.seated).collect();
        let mut tables: Vec<Vec<usize>> = Vec::new();
        for (i, p) in seated.iter().enumerate() {
            let near: Vec<usize> = tables
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.iter().any(|&j| {
                        seated[j].room == p.room && seated[j].pos.distance(p.pos) <= TABLE_M
                    })
                })
                .map(|(k, _)| k)
                .collect();
            match near.split_first() {
                None => tables.push(vec![i]),
                Some((&first, rest)) => {
                    // (Joining two tables it sits between.)
                    let mut merged = std::mem::take(&mut tables[first]);
                    merged.push(i);
                    for &k in rest.iter().rev() {
                        merged.extend(std::mem::take(&mut tables[k]));
                    }
                    tables[first] = merged;
                    tables.retain(|t| !t.is_empty());
                }
            }
        }
        let mut keep: Vec<u64> = Vec::new();
        for t in tables.iter().filter(|t| t.len() >= 2) {
            let mut ids: Vec<&str> = t.iter().map(|&j| seated[j].id.as_str()).collect();
            ids.sort();
            let key = mix((ids, "table"));
            keep.push(key);
            if c.group(key).is_none() {
                let centre = t.iter().map(|&j| seated[j].pos).sum::<DVec3>() / t.len() as f64;
                c.groups.push(ChatGroup {
                    key,
                    centre,
                    members: t.iter().map(|&j| seated[j].e).collect(),
                    seated: true,
                    began: now,
                    until: f64::INFINITY,
                    speaker: None,
                    next_turn: now + 0.5,
                    turns: 0,
                    turn: 0.0,
                });
                join.extend(t.iter().map(|&j| (seated[j].e, key)));
            }
        }
        // A table that has got up, or sits differently now, is over.
        for g in c
            .groups
            .iter_mut()
            .filter(|g| g.seated && !keep.contains(&g.key))
        {
            g.until = now;
            g.members.clear();
        }
        let ended: Vec<u64> = c
            .groups
            .iter()
            .filter(|g| g.seated && g.members.is_empty())
            .map(|g| g.key)
            .collect();
        c.groups.retain(|g| !ended.contains(&g.key));
        for mut item in residents.iter_mut() {
            if item.2.chat.is_some_and(|k| ended.contains(&k)) {
                item.2.chat = None;
                hands(item.7.as_deref_mut(), 0.0, 0);
            }
        }
    }
    let mut grown: Vec<u64> = Vec::new();
    for (e, key) in join {
        let Some(g) = c.groups.iter_mut().find(|g| g.key == key) else {
            continue;
        };
        if !g.members.contains(&e) {
            g.members.push(e);
            grown.push(key);
        }
        if let Ok(mut item) = residents.get_mut(e) {
            item.2.chat = Some(key);
        }
    }
    // A circle that has grown is laid out again: everyone keeps their side of it, in the
    // order they stand round it, so nobody crosses through the middle.
    for g in c
        .groups
        .iter_mut()
        .filter(|g| !g.seated && grown.contains(&g.key))
    {
        let centre = g.centre;
        let angle = |m: Entity| {
            bodies
                .get(m)
                .map(|t| {
                    let d = t.translation - centre;
                    d.z.atan2(d.x)
                })
                .unwrap_or(0.0)
        };
        let mut by: Vec<(f64, Entity)> = g.members.iter().map(|&m| (angle(m), m)).collect();
        by.sort_by(|x, y| x.0.total_cmp(&y.0));
        g.members = by.iter().map(|p| p.1).collect();
        // Turned so the places sit as near as can be to where each stands.
        let n = by.len() as f64;
        let (s, c2) = by
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(s, c2), (k, (a, _))| {
                let off = a - std::f64::consts::TAU * k as f64 / n;
                (s + off.sin(), c2 + off.cos())
            });
        g.turn = s.atan2(c2);
        g.speaker = None;
    }
    // Whose turn it is.
    for g in &mut c.groups {
        if now < g.next_turn {
            continue;
        }
        g.turns += 1;
        let h = mix((g.key, g.turns));
        let n = g.members.len() as u64;
        g.speaker = if h % PAUSE_EVERY == 0 {
            None
        } else {
            // Someone else than last time, mostly.
            let mut k = ((h >> 8) % n) as usize;
            if Some(k) == g.speaker && n > 1 {
                k = (k + 1 + ((h >> 16) % (n - 1)) as usize) % n as usize;
            }
            Some(k)
        };
        g.next_turn = now + TURN_S[0] + (TURN_S[1] - TURN_S[0]) * unit(h >> 24);
        for (k, &m) in g.members.iter().enumerate() {
            if c.hands.iter().any(|&(e, _)| e == m) {
                continue;
            }
            if let Ok(mut item) = residents.get_mut(m) {
                let talking = g.speaker == Some(k);
                let lift = if talking {
                    0.6 + 0.4 * unit(h >> 32)
                } else {
                    0.0
                };
                hands(item.7.as_deref_mut(), lift as f32, ((h >> 40) % 5) as u8);
            }
        }
    }
    // Greeting you: the hand waves up, and down again after a moment.
    let dt = (now - c.waved).clamp(0.0, 0.25) as f32;
    c.waved = now;
    c.hands.retain(|&(e, until)| {
        let Ok(mut item) = residents.get_mut(e) else {
            return false;
        };
        wave(item.7.as_deref_mut(), now < until, dt) || now < until
    });
    for &f in focus.iter().filter(|_| !c.quiet) {
        let Ok(ft) = bodies.get(f) else {
            continue;
        };
        let at = ft.translation;
        for p in &people {
            // (Nor does it greet one it knows for a thief, nor one it thinks ill of; the
            // known and the honoured it greets from further off.)
            let Some((greet_m, line)) = regards.greeting(p.e, f) else {
                continue;
            };
            if p.e == f
                || p.chat.is_some()
                || word.knows(p.e, f).is_some()
                || !p.awake
                || !knows(p.e, f)
                || p.pos.distance(at) > greet_m
                || c.greeted
                    .iter()
                    .any(|&(e, ff, d)| e == p.e && ff == f && d == day)
            {
                continue;
            }
            // (One of the household at home is no stranger, nor are you to yourself.)
            if !crate::law::notices(
                sight,
                eye(p),
                p.facing,
                at + DVec3::Y,
                greet_m,
                false,
                &[p.e, f],
            ) {
                continue;
            }
            c.greeted.retain(|&(_, _, d)| d + 1 >= day);
            c.greeted.push((p.e, f, day));
            barks.say_quietly(now, p.e, line, p.pos);
            c.hands.push((p.e, now + GREET_S));
        }
    }
}

/// The animation module's greeting wave (`wave`, 0 to 1, an upper-body layer over standing
/// and walking) is eased in and out over this long (seconds).
pub const WAVE_S: f32 = 0.3;

/// Eases the greeting wave up (`up`) or down by a step `dt` long (set only when it changes:
/// setting one allocates). Whether the hand is still up at all.
pub(crate) fn wave(anim: Option<&mut AnimationParams>, up: bool, dt: f32) -> bool {
    let Some(an) = anim else {
        return false;
    };
    let was = an.values.get("wave").copied().unwrap_or(0.0);
    let to = if up { 1.0 } else { 0.0 };
    let step = dt / WAVE_S;
    let v = was + (to - was).clamp(-step, step);
    if v != was {
        an.set("wave", v);
    }
    v > 0.0
}

/// The talking hands: how high, and which gesture (set only when they change: setting one
/// allocates).
pub(crate) fn hands(anim: Option<&mut AnimationParams>, lift: f32, kind: u8) {
    let Some(an) = anim else {
        return;
    };
    for (name, v) in [("talk_gesture", lift), ("talk_gesture_kind", kind as f32)] {
        if name == "talk_gesture_kind" && lift == 0.0 {
            continue;
        }
        if an.values.get(name).copied().unwrap_or(0.0) != v {
            an.set(name, v);
        }
    }
}

/// What a resident talking in the street does: stands at its place on the ring, looking at
/// whoever is talking (or round the circle when it talks itself). `None`: not in a group in
/// the street (at table it keeps its seat).
pub(crate) fn chat_want(
    key: u64,
    c: &Chats,
    a: &Around,
    bodies: &Query<&Transform>,
) -> Option<Want> {
    let g = c.group(key)?;
    if g.seated {
        return None;
    }
    let k = g.members.iter().position(|&m| m == a.me)?;
    let look = match g.speaker {
        Some(s) if s != k => g
            .members
            .get(s)
            .and_then(|&m| bodies.get(m).ok())
            .map(|t| t.translation),
        _ => {
            let n = g.members.len();
            g.members
                .get((k + 1 + (g.turns as usize % (n - 1).max(1))) % n)
                .and_then(|&m| bodies.get(m).ok())
                .map(|t| t.translation)
        }
    }
    .or(Some(g.centre));
    Some(Want {
        activity: Activity::Chat,
        at: Some(g.slot(k)),
        look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(n: usize) -> ChatGroup {
        ChatGroup {
            key: 12345,
            centre: DVec3::new(3.0, 0.0, -2.0),
            members: {
                let mut w = World::new();
                (0..n).map(|_| w.spawn_empty().id()).collect()
            },
            seated: false,
            began: 0.0,
            until: 60.0,
            speaker: None,
            next_turn: 0.0,
            turns: 0,
            turn: 0.7,
        }
    }

    #[test]
    fn a_talking_circle_keeps_its_neighbours_at_talking_distance() {
        for n in 2..=GROUP_MAX {
            let g = group(n);
            let slots: Vec<DVec3> = (0..n).map(|k| g.slot(k)).collect();
            for k in 0..n {
                let next = slots[(k + 1) % n];
                let d = slots[k].distance(next);
                assert!((d - SPACING_M).abs() < 1e-6, "{n}: {d}");
                assert!((slots[k].distance(g.centre) - slots[0].distance(g.centre)).abs() < 1e-9);
            }
        }
    }
}
