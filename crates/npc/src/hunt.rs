//! The hunt: a culprit the hue has lost sight of is searched for, not just walked after.
//!
//! * **Where they were.** For [`GRACE_S`] after anyone last saw them the hue still runs to
//!   where they were (one knows where someone is for a moment after they slip out of sight).
//! * **Spread out.** Then the first to get there shouts "Where'd they go? Spread out!"
//!   ([`BarkLine::SpreadOut`], `hunt`) and the guards and the able-bodied each take a different
//!   place to look ([`SearchSpot`]): the hiding places about (spots the game marks `hide`: a hay
//!   pile, a cart, a stack of barrels), the rooms one could slip into, and the corners round
//!   the place they were last seen. Nearest the last sighting first, then nearest the searcher;
//!   no two take the same place. At each it goes in, looks about, and says "Not here"
//!   ([`BarkLine::NotHere`]). Places a searcher passes close by count as looked at.
//! * **Wider.** All looked at, the ring widens ([`RING_M`] a time, [`RINGS`] times).
//! * **Found.** Seen again, they shout and the hue goes on (`found`, the target the finder).
//!   Not seen for [`crate::law::LOSE_S`], they got away (`lost`).
//!
//! As Rich Welsh's search in *Game AI Pro 2* ("Looking for Trouble": a last known position,
//! spots handed out one each, the ones in view cleared), The Last of Us's hunters fanning out
//! and Thief's guards who look behind the crates.

use engine_core::prelude::*;
use engine_world::{Indoors, NoiseEvent, StoryEvent};

use crate::bark::{BarkLine, Barks};
use crate::days::{Activity, Around, Resident, Want};
use crate::law::{Crimes, Hue, HueAndCry};

/// One knows where someone went this long after losing sight of them (s).
pub const GRACE_S: f64 = 2.5;
/// Each ring of places reaches this much further from the last sighting (m).
pub const RING_M: f64 = 9.0;
/// It widens this many times.
pub const RINGS: u8 = 3;
/// Looks about this long at each place (s) ...
pub const LOOK_S: f64 = 2.4;
/// ... and gives a place up it can't get to after this long (s).
pub const SPOT_S: f64 = 10.0;
/// A place a searcher passes this near counts as looked at (m).
pub const PASS_M: f64 = 2.2;
/// The `kind` of a [`engine_world::UseSpot`] that is a place to hide ([`engine_world::SpotKind::Other`]).
pub const HIDE: &str = "hide";

/// A place to look.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchSpot {
    /// Where to stand ...
    pub at: DVec3,
    /// ... and what to look at.
    pub look: DVec3,
    /// The room it is in (empty: out of doors).
    pub room: String,
    /// Who has taken it.
    pub by: Option<Entity>,
    pub done: bool,
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn room_of(indoors: Option<&Indoors>, p: DVec3) -> String {
    indoors
        .and_then(|i| i.room_at(p))
        .map(|r| r.name.clone())
        .unwrap_or_default()
}

/// The places to look in the next ring out from where they were last seen.
pub(crate) fn widen(h: &mut HueAndCry, indoors: Option<&Indoors>, hides: &[DVec3]) {
    h.rings += 1;
    let lkp = h.last_seen.0;
    let r = RING_M * f64::from(h.rings);
    let mut new: Vec<SearchSpot> = Vec::new();
    let add = |at: DVec3, look: DVec3, room: String, new: &mut Vec<SearchSpot>| {
        if h.search
            .iter()
            .chain(new.iter())
            .all(|s| flat(s.at, at) > 2.5)
        {
            new.push(SearchSpot {
                at,
                look,
                room,
                by: None,
                done: false,
            });
        }
    };
    // Hiding places: beside them, looking at them.
    for &p in hides {
        if flat(p, lkp) <= r + 2.0 {
            let away = DVec3::new(lkp.x - p.x, 0.0, lkp.z - p.z).normalize_or(DVec3::X);
            let at = p + away * 1.0;
            add(at, p + DVec3::Y * 0.6, room_of(indoors, at), &mut new);
        }
    }
    // Rooms one could slip into (with a way in; not a church: sanctuary is the law's).
    if let Some(ind) = indoors {
        for room in &ind.rooms {
            let Some(b) = room.boxes.first() else {
                continue;
            };
            if !room.indoor
                || crate::law::sanctuary(&room.name)
                || ind.portals_of(&room.name).next().is_none()
            {
                continue;
            }
            let c = room
                .to_local
                .inverse()
                .transform_point3(b.center.as_dvec3());
            let at = DVec3::new(c.x, lkp.y, c.z);
            if flat(at, lkp) <= r + 3.0 && room_of(indoors, at) == room.name {
                add(at, at + DVec3::Y * 1.2, room.name.clone(), &mut new);
            }
        }
    }
    // The corners round where they were, out of doors.
    let turn = f64::from(h.rings) * 0.5;
    for k in 0..6 {
        let ang = turn + k as f64 * std::f64::consts::TAU / 6.0;
        let dir = DVec3::new(ang.cos(), 0.0, ang.sin());
        let at = lkp + dir * (r * 0.7);
        if indoors.is_some_and(|i| i.sheltered(at + DVec3::Y)) {
            continue;
        }
        add(at, at + dir * 5.0 + DVec3::Y * 1.2, String::new(), &mut new);
    }
    h.search.extend(new);
}

/// A guard or one of the able-bodied in the hue, who hasn't seen the culprit for a while,
/// looks for them. `None`: not lost yet (or nowhere left to look).
#[allow(clippy::too_many_arguments)]
pub(crate) fn hunt_want(
    hue: &mut Hue,
    c: &mut Crimes,
    who: &Resident,
    a: &Around,
    want: &Want,
    events: &mut Vec<StoryEvent>,
    barks: &mut Barks,
    noise: &mut MessageWriter<NoiseEvent>,
) -> Option<Want> {
    let now = a.now;
    let culprit = hue.culprit;
    let Crimes { hues, hides, .. } = c;
    let h = hues.iter_mut().find(|h| h.culprit == culprit)?;
    if h.sanctuary || now - h.last_seen.1 < GRACE_S {
        hue.hunt = None;
        return None;
    }
    // Places a searcher passes close by count as looked at.
    let here = room_of(a.indoors, a.pos);
    for s in h.search.iter_mut() {
        if !s.done && s.by.is_none() && s.room == here && flat(s.at, a.pos) < PASS_M {
            s.done = true;
        }
    }
    let mine = hue.hunt.filter(|&(k, ..)| {
        h.search
            .get(k as usize)
            .is_some_and(|s| !s.done && s.by == Some(a.me))
    });
    let (k, taken, arrived) = match mine {
        Some(m) => m,
        None => {
            if h.search.iter().all(|s| s.done || s.by.is_some()) {
                if h.rings >= RINGS {
                    // Nowhere left to look: wait where they were.
                    hue.hunt = None;
                    return None;
                }
                // (The others still at theirs, it goes on further out.)
                let first = h.rings == 0;
                widen(h, a.indoors, hides);
                if first {
                    barks.say(now, a.me, BarkLine::SpreadOut, a.pos, noise);
                }
            }
            let lkp = h.last_seen.0;
            let k = h
                .search
                .iter()
                .enumerate()
                .filter(|(_, s)| !s.done && s.by.is_none())
                .min_by(|x, y| {
                    let score = |s: &SearchSpot| flat(s.at, lkp) + 0.6 * flat(s.at, a.pos);
                    score(x.1).total_cmp(&score(y.1))
                })?
                .0;
            h.search[k].by = Some(a.me);
            if !hue.hunted {
                hue.hunted = true;
                events.push(StoryEvent {
                    kind: "hunt".into(),
                    actor: Some(culprit),
                    target: Some(a.me),
                    item: h.crime.name().into(),
                    place: h.search[k].room.clone(),
                    amount: 0.0,
                });
            }
            (k as u16, now, f64::NAN)
        }
    };
    let s = &mut h.search[k as usize];
    let d = flat(a.pos, s.at);
    let inside = here == s.room;
    let stopped = a.standing && a.target.is_some_and(|t| flat(t, s.at) < 0.5);
    let arrived = if arrived.is_nan() && inside && (d <= 1.0 || (stopped && d <= 3.0)) {
        now
    } else {
        arrived
    };
    if (!arrived.is_nan() && now - arrived >= LOOK_S) || now - taken > SPOT_S {
        s.done = true;
        hue.hunt = None;
        // "Not here." (now and then; quietly, to themselves.)
        if crate::errands::mix((&who.id, k)) % 3 == 0 {
            barks.say_quietly(now, a.me, BarkLine::NotHere, a.pos);
        }
        // On to the next, from here.
        return Some(Want {
            activity: Activity::Search,
            at: Some(a.pos),
            look: Some(s.look),
            ..want.clone()
        });
    }
    hue.hunt = Some((k, taken, arrived));
    let look = if arrived.is_nan() {
        s.look
    } else {
        // Looks about: the place, then either side of it.
        let base = (s.look - a.pos).with_y(0.0).normalize_or(DVec3::X);
        let ang = [0.0f64, 1.0, -1.0][(((now - arrived) / 0.8) as usize) % 3];
        let dir = DVec3::new(
            base.x * ang.cos() - base.z * ang.sin(),
            0.0,
            base.x * ang.sin() + base.z * ang.cos(),
        );
        a.pos + dir * 4.0 + DVec3::Y * 1.2
    };
    Some(Want {
        activity: Activity::Search,
        at: Some(if arrived.is_nan() { s.at } else { a.pos }),
        look: Some(look),
        run: d > 6.0,
        ..want.clone()
    })
}
