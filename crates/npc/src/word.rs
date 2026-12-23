//! Word gets round: what villagers know of crimes, passed on in talk, and how they treat a
//! culprit they know when they see them again.
//!
//! * **Knowing.** Everyone who takes up a hue and cry ([`crate::law`]: a witness, one who
//!   heard the shout, the guard fetched) knows the culprit and the crime at first hand.
//! * **Passing it on.** In a talk ([`crate::chat`]: in the street or at table) the one whose
//!   turn it is tells the others the worst thing they know that someone there hasn't heard
//!   ([`BarkLine::Gossip`], quietly). A teller who finds everyone already knows it stops
//!   telling that news: the Maki-Thompson rumour model, in which a rumour dies out with about a
//!   fifth of a town never hearing it.
//! * **Knowing them again.** A villager who knows of a culprit and sees them again within
//!   [`KNOW_M`] (in front in the clear, as the law sees, while no hue is up for them):
//!   - a guard, or one who saw it done, raises the hue and cry again ("recognised"; the guard
//!     goes to stop them);
//!   - one who only heard of it is wary: stops what it is doing, keeps them in sight for
//!     [`WATCH_S`] after it last saw them, steps back to [`BACK_M`] when they come within
//!     [`WARY_M`], mutters ([`BarkLine::Wary`]), and won't greet them; one keeping a stall or
//!     a counter turns them away ("shun", for the game to refuse trade).
//! * **Wanted.** The game's `wanted` (a bounty owed where the culprit is) makes every guard of
//!   that place know them, so the first to see them stops them.
//! * **A description.** One who only heard of a culprit knows them by what it was told: when
//!   the game says they no longer fit it (`likeness` 0: another coat, a hood up), only up
//!   close ([`crate::disguise::FACE_M`] after a look of [`crate::disguise::FACE_S`]), as
//!   through a disguise. One who saw it done knows the face.
//! * **Forgetting.** The game settling with the culprit (`settled`) clears what everyone knows
//!   of them; so does the culprit going from the world.
//!
//! Story words ([`StoryEvent`]; actor = culprit, target = the villager, item = the crime):
//! `word` (told by someone; `amount` 1 when told at first hand), `recognised`, `wary`,
//! `shun`. Not saved: what the town knows is the game's to keep across a load (it has the
//! events).

use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::bark::{BarkLine, Barks};
use crate::chat::Chats;
use crate::days::{Activity, Around, Want};
use crate::law::{Crime, Crimes, Hue, HueRole};
use crate::world_model::Sight;

/// A villager knows a culprit's face this far off (meters; in front, in the clear).
pub const KNOW_M: f64 = 14.0;
/// A wary villager steps back when a known culprit comes this near (meters), to this far.
pub const WARY_M: f64 = 3.5;
pub const BACK_M: f64 = 5.5;
/// It keeps a known culprit in sight this long after it last saw them (seconds).
pub const WATCH_S: f64 = 8.0;
/// A stall keeper turns a known culprit away within this (meters), once a while (seconds).
pub const SHUN_M: f64 = 4.0;
pub const SHUN_EVERY_S: f64 = 60.0;
/// How often villagers look for culprits they know (seconds).
pub const LOOK_S: f64 = 0.5;

/// What one villager knows of one culprit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Known {
    pub culprit: Entity,
    pub crime: Crime,
    /// Saw it, or took up the hue itself (not only told).
    pub firsthand: bool,
    pub since: f64,
}

/// A villager keeping a known culprit in sight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wary {
    pub culprit: Entity,
    /// Where it last saw them, and when.
    pub seen: (DVec3, f64),
    /// Where it stopped when it saw them.
    pub stay: DVec3,
    /// Where it stepped back to (kept until they come near again).
    pub back: Option<DVec3>,
    pub muttered: bool,
}

/// What the village knows of its culprits, and who is keeping an eye on one.
#[derive(Resource, Debug, Default, Clone)]
pub struct Word {
    /// (villager, what it knows), in the order learnt.
    pub known: Vec<(Entity, Known)>,
    /// Villagers keeping an eye on a culprit.
    pub wary: Vec<(Entity, Wary)>,
    /// (teller, culprit): found everyone knew already, tells it no more.
    pub(crate) stifled: Vec<(Entity, Entity)>,
    /// Talks and the turn last looked at (a new turn is a chance to tell).
    pub(crate) turns: Vec<(u64, u64)>,
    /// Keepers who turned a culprit away (keeper, culprit, when).
    pub(crate) shunned: Vec<(Entity, Entity, f64)>,
    /// (villager, culprit, since, last): looking close at one who no longer fits what it was
    /// told of them.
    pub(crate) peering: Vec<(Entity, Entity, f64, f64)>,
    pub(crate) next_look: f64,
}

impl Word {
    /// What `who` knows of `culprit`.
    pub fn knows(&self, who: Entity, culprit: Entity) -> Option<&Known> {
        self.known
            .iter()
            .find(|(e, k)| *e == who && k.culprit == culprit)
            .map(|(_, k)| k)
    }

    /// How many know of `culprit`.
    pub fn count(&self, culprit: Entity) -> usize {
        self.known
            .iter()
            .filter(|(_, k)| k.culprit == culprit)
            .count()
    }

    /// `who` keeping an eye on someone.
    pub fn wary_of(&self, who: Entity) -> Option<&Wary> {
        self.wary.iter().find(|(e, _)| *e == who).map(|(_, w)| w)
    }

    /// `who` learns `k` (the worse crime of two, at first hand if either was): whether it
    /// was news to it.
    pub fn learn(&mut self, who: Entity, k: Known) -> bool {
        match self
            .known
            .iter_mut()
            .find(|(e, o)| *e == who && o.culprit == k.culprit)
        {
            Some((_, o)) => {
                let worse = k.crime.rank() > o.crime.rank();
                if worse {
                    o.crime = k.crime;
                }
                o.firsthand |= k.firsthand;
                worse
            }
            None => {
                self.known.push((who, k));
                true
            }
        }
    }

    /// Everyone forgets `culprit` (settled with, or gone).
    pub fn forget(&mut self, culprit: Entity) {
        self.known.retain(|(_, k)| k.culprit != culprit);
        self.wary.retain(|(_, w)| w.culprit != culprit);
        self.stifled.retain(|&(_, c)| c != culprit);
        self.shunned.retain(|&(_, c, _)| c != culprit);
        self.peering.retain(|p| p.1 != culprit);
    }
}

fn said(kind: &str, culprit: Entity, who: Entity, crime: Crime, amount: f64) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(culprit),
        target: Some(who),
        item: crime.name().into(),
        place: String::new(),
        amount,
    }
}

/// Before the hues are raised this step: those the game has settled with, and those gone
/// from the world, are forgotten.
pub(crate) fn forget_settled(word: &mut Word, crimes: &Crimes, bodies: &Query<&Transform>) {
    for &e in &crimes.settled {
        word.forget(e);
    }
    let gone: Vec<Entity> = word
        .known
        .iter()
        .map(|(_, k)| k.culprit)
        .filter(|&c| bodies.get(c).is_err())
        .collect();
    for e in gone {
        word.forget(e);
    }
}

/// After the hues and the talk this step: those in a hue know; tellers tell; villagers who
/// know a culprit and see them again raise the hue or keep an eye on them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_word(
    word: &mut Word,
    crimes: &mut Crimes,
    chats: &Chats,
    residents: &mut Query<crate::days::ResidentItem, Without<crate::dead::Dead>>,
    bodies: &Query<&Transform>,
    sight: &Sight,
    indoors: Option<&engine_world::Indoors>,
    knows: &dyn Fn(Entity, Entity) -> bool,
    now: f64,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
) {
    // Wanted where they are: the guards of that place know them.
    for w in std::mem::take(&mut crimes.wanted) {
        for item in residents.iter() {
            if crate::law::is_guard(item.1)
                && (w.place.is_empty() || item.1.home.starts_with(&w.place))
            {
                word.learn(
                    item.0,
                    Known {
                        culprit: w.culprit,
                        crime: w.crime,
                        firsthand: false,
                        since: now,
                    },
                );
            }
        }
    }
    // Those in a hue and cry know of it at first hand.
    for item in residents.iter() {
        if let Some(h) = item.2.hue
            && h.role != HueRole::Warn
            && let Some(hc) = crimes.hue(h.culprit)
        {
            word.learn(
                item.0,
                Known {
                    culprit: h.culprit,
                    crime: hc.crime,
                    firsthand: true,
                    since: now,
                },
            );
        }
    }
    if word.known.is_empty() {
        // (Those keeping clear of someone they think ill of stay so a while: crate::regard.)
        word.wary.retain(|(_, w)| now - w.seen.1 <= WATCH_S);
        word.turns.clear();
        return;
    }
    // Told in talk: at each new turn, the one talking tells what the others haven't heard.
    word.turns
        .retain(|&(key, _)| chats.groups.iter().any(|g| g.key == key));
    for g in &chats.groups {
        let last = word.turns.iter_mut().find(|(k, _)| *k == g.key);
        let fresh = match last {
            Some((_, t)) if *t == g.turns => false,
            Some((_, t)) => {
                *t = g.turns;
                true
            }
            None => {
                word.turns.push((g.key, g.turns));
                true
            }
        };
        let Some(teller) = g.speaker.and_then(|s| g.members.get(s)).copied() else {
            continue;
        };
        if !fresh {
            continue;
        }
        // The worst it knows and still tells, newest first among equals.
        let mut news: Vec<Known> = word
            .known
            .iter()
            .filter(|(e, k)| *e == teller && !word.stifled.contains(&(teller, k.culprit)))
            .map(|(_, k)| *k)
            .filter(|k| !g.members.contains(&k.culprit))
            .collect();
        news.sort_by(|a, b| {
            b.crime
                .rank()
                .cmp(&a.crime.rank())
                .then(b.since.total_cmp(&a.since))
        });
        let Some(k) = news.first().copied() else {
            continue;
        };
        let hearers: Vec<Entity> = g
            .members
            .iter()
            .copied()
            .filter(|&m| {
                m != teller
                    && word
                        .knows(m, k.culprit)
                        .is_none_or(|o| o.crime.rank() < k.crime.rank())
            })
            .collect();
        if hearers.is_empty() {
            // Everyone here knew: it stops telling it.
            word.stifled.push((teller, k.culprit));
            continue;
        }
        if let Ok(t) = bodies.get(teller) {
            barks.say_quietly(now, teller, BarkLine::Gossip, t.translation);
        }
        for m in hearers {
            word.learn(
                m,
                Known {
                    firsthand: false,
                    since: now,
                    ..k
                },
            );
            events.push(said(
                "word",
                k.culprit,
                m,
                k.crime,
                if k.firsthand { 1.0 } else { 0.0 },
            ));
        }
    }
    // Knowing them again.
    word.wary.retain(|(e, w)| {
        now - w.seen.1 <= WATCH_S
            && crimes.hue(w.culprit).is_none()
            && residents.get(*e).is_ok_and(|item| {
                item.2.hue.is_none() && item.2.alarm.is_none() && item.10.is_none()
            })
    });
    if now < word.next_look {
        return;
    }
    word.next_look = now + LOOK_S;
    let culprits: Vec<(Entity, DVec3)> = {
        let mut v: Vec<Entity> = word.known.iter().map(|(_, k)| k.culprit).collect();
        v.sort();
        v.dedup();
        v.into_iter()
            .filter(|&c| crimes.hue(c).is_none())
            .filter_map(|c| bodies.get(c).ok().map(|t| (c, t.translation)))
            .collect()
    };
    if culprits.is_empty() {
        return;
    }
    let mut raised: Vec<Entity> = Vec::new();
    for mut item in residents.iter_mut() {
        let me = item.0;
        if item.8
            || item.9.is_some_and(|n| n.active)
            || item.10.is_some()
            || item.2.alarm.is_some()
            || item.2.hue.is_some()
            || (item.2.activity == Activity::Sleep && item.2.phase == crate::days::Phase::Using)
        {
            continue;
        }
        let pos = item.3.translation;
        let facing = (item.3.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or_zero();
        let guard = crate::law::is_guard(item.1);
        let frail = crate::errands::frail(&item.1.groups);
        for &(c, at) in &culprits {
            if c == me {
                continue;
            }
            let Some(k) = word.knows(me, c).copied() else {
                continue;
            };
            if !crate::law::notices(
                sight,
                pos + DVec3::Y * 1.6,
                facing,
                at + DVec3::Y,
                crimes.seen_far(c, KNOW_M),
                false,
                &[me, c],
            ) || !knows(me, c)
            {
                continue;
            }
            // Only told of them, and they no longer look as told: only a long look up close.
            if !k.firsthand && crimes.unlike.contains(&c) {
                let d = DVec2::new(at.x - pos.x, at.z - pos.z).length();
                let p = word.peering.iter().position(|p| p.0 == me && p.1 == c);
                if d > crate::disguise::FACE_M {
                    if let Some(p) = p {
                        word.peering.swap_remove(p);
                    }
                    continue;
                }
                let since = match p {
                    Some(p) => {
                        let e = &mut word.peering[p];
                        if now - e.3 > LOOK_S * 2.0 + 1e-6 {
                            e.2 = now;
                        }
                        e.3 = now;
                        e.2
                    }
                    None => {
                        word.peering.push((me, c, now, now));
                        now
                    }
                };
                if now - since < crate::disguise::FACE_S - 1e-6 {
                    continue;
                }
            }
            // (A trespass known again is only watched; a theft or a blow is called out.)
            let felony = k.crime != Crime::Trespass;
            if felony && (guard || k.firsthand) {
                // The hue and cry again (once a step per culprit; others take it up).
                if !raised.contains(&c) {
                    raised.push(c);
                    let place = indoors
                        .and_then(|i| i.room_at(at))
                        .map(|r| r.name.clone())
                        .unwrap_or_default();
                    crimes.raise(c, k.crime, at, &place, now);
                }
                let role = if guard {
                    HueRole::Guard
                } else if frail {
                    HueRole::Keep
                } else {
                    HueRole::Chase
                };
                let mut hue = Hue::new(c, k.crime, role, now);
                hue.seen = Some((at, now));
                hue.next_shout = now;
                hue.aghast_until = now + 1.0;
                item.2.hue = Some(hue);
                item.2.chat = None;
                word.wary.retain(|(e, _)| *e != me);
                events.push(said("recognised", c, me, k.crime, 0.0));
                break;
            }
            // Only heard of it: keep an eye on them.
            match word.wary.iter_mut().find(|(e, _)| *e == me) {
                Some((_, w)) if w.culprit == c => w.seen = (at, now),
                Some(_) => {}
                None => {
                    word.wary.push((
                        me,
                        Wary {
                            culprit: c,
                            seen: (at, now),
                            stay: pos,
                            back: None,
                            muttered: false,
                        },
                    ));
                    item.2.chat = None;
                    events.push(said("wary", c, me, k.crime, 0.0));
                }
            }
            // A keeper at its stall or counter turns them away.
            let keeping = item.2.phase == crate::days::Phase::Using
                && matches!(item.2.action.as_str(), "sell" | "serve");
            if keeping
                && pos.distance(at) <= SHUN_M
                && !word
                    .shunned
                    .iter()
                    .any(|&(e, cc, t)| e == me && cc == c && now - t < SHUN_EVERY_S)
            {
                word.shunned.retain(|&(_, _, t)| now - t < SHUN_EVERY_S);
                word.shunned.push((me, c, now));
                events.push(said("shun", c, me, k.crime, 0.0));
            }
        }
    }
}

/// What a wary villager does: stays (at its stall if it keeps one), keeps the culprit in
/// sight, steps back from them if they come near, and mutters once. `None`: not wary.
pub(crate) fn wary_want(
    word: &mut Word,
    a: &Around,
    culprit_at: Option<DVec3>,
    keeping: bool,
    barks: &mut Barks,
) -> Option<Want> {
    let (_, w) = word.wary.iter_mut().find(|(e, _)| *e == a.me)?;
    let them = culprit_at.unwrap_or(w.seen.0);
    let flat = DVec2::new(them.x - a.pos.x, them.z - a.pos.z).length();
    if !w.muttered && flat <= KNOW_M * 0.6 {
        w.muttered = true;
        barks.say_quietly(a.now, a.me, BarkLine::Wary, a.pos);
    }
    if keeping {
        // (Behind its stall: it stays, and watches.)
        return None;
    }
    if flat < WARY_M && w.back.is_none_or(|b| b.distance(them) < WARY_M) {
        let away = DVec3::new(a.pos.x - them.x, 0.0, a.pos.z - them.z);
        let dir = if away.length() > 0.2 {
            away.normalize()
        } else {
            DVec3::new(a.facing.x as f64, 0.0, a.facing.z as f64) * -1.0
        };
        w.back = Some(DVec3::new(
            them.x + dir.x * BACK_M,
            a.pos.y,
            them.z + dir.z * BACK_M,
        ));
    }
    Some(Want {
        activity: Activity::Wary,
        at: Some(w.back.unwrap_or(w.stay)),
        look: Some(them),
        ..Default::default()
    })
}
