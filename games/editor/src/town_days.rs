//! Who holds which use spot in a building, quarter hour by quarter hour: the people's days
//! (their records', or their trade's) run over the building's beds, chairs and work places by
//! the NPC module's rules (crates/npc `choose_spot`): a block takes spots of its kinds, open
//! then, in its room (or, for an evening out or worship with no room, in a room named like an
//! inn or a church); a bed or a work place only if it is theirs or their household's, other
//! spots anyone's too; one person to a spot.
//!
//! Each quarter, the people who want a spot here are matched to the spots they may use (the
//! most that can be seated at once, keeping whoever held a spot the quarter before on it).
//! Whoever is left over waits: the town checks name them, the building panel draws the day,
//! and "Hand out" gives the free spots to the people who wait (or to whoever holds the spot
//! they need, when that one can move to a free spot of their own).

use std::collections::BTreeMap;

use engine::world::UseSpot;
use engine_npc::days::{Activity, Block};
use engine_npc::trades::{MARKET_DAY, REST_DAY};

use crate::town::{Person, SpotAt, hour, kind_name};

pub const PER_HOUR: usize = 4;
pub const QUARTERS: usize = 24 * PER_HOUR;
/// Days of the game's week the checks run.
pub const WEEK: u64 = 7;

pub fn hour_of(q: usize) -> f64 {
    q as f64 / PER_HOUR as f64
}

/// One person in the building for a quarter hour.
#[derive(Debug, Clone, PartialEq)]
pub struct Hold {
    /// Index into the people given to [`day`].
    pub person: usize,
    /// Index into their schedule's blocks.
    pub block: usize,
    pub activity: Activity,
    /// Index into the spots given to [`day`]; `None`: waiting, every spot they may use is held.
    pub spot: Option<usize>,
    /// The spots they may use then, best first (free or not).
    pub may: Vec<usize>,
}

/// A building's day: for each quarter hour, everyone who wants one of its spots.
#[derive(Debug, Clone, Default)]
pub struct Day {
    pub weekday: u64,
    pub quarters: Vec<Vec<Hold>>,
}

/// The spots of `spots` that `p`'s `block` may use at `h`, best first: theirs, then their
/// household's, then anyone's (not for sleep or work); a better kind before a worse one.
pub fn may_use(p: &Person, block: &Block, h: f64, spots: &[SpotAt]) -> Vec<usize> {
    let kinds = block.kinds();
    let own_only = block.activity.own_only();
    let public = block
        .room
        .is_empty()
        .then(|| block.activity.public_rooms())
        .flatten();
    if block.room.is_empty() && public.is_none() && !own_only {
        // Anywhere at all (a stroll): not a building's to count.
        return Vec::new();
    }
    let mut out: Vec<(usize, usize, usize)> = spots
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let rank = kinds.iter().position(|k| *k == s.spot.kind)?;
            if !s.spot.open_at(h) {
                return None;
            }
            let room_ok = match public {
                Some(words) => {
                    let r = s.spot.room.to_lowercase();
                    words.iter().any(|w| r.contains(w))
                }
                // No room: their own bed or work place wherever it is.
                None => s.spot.room.starts_with(&block.room),
            };
            if !room_ok {
                return None;
            }
            let tier = tier(p, &s.spot, own_only)?;
            Some((tier, rank, i))
        })
        .collect();
    out.sort();
    out.into_iter().map(|(_, _, i)| i).collect()
}

/// 0 theirs, 1 their household's, 2 anyone's; `None` not for them.
fn tier(p: &Person, s: &UseSpot, own_only: bool) -> Option<usize> {
    if s.owner == p.npc() {
        Some(0)
    } else if !s.owner.is_empty() && s.owner == p.household {
        Some(1)
    } else if s.owner.is_empty() && !own_only {
        Some(2)
    } else {
        None
    }
}

/// Run everyone's day on `weekday` over `spots` (one building's).
pub fn day(people: &[Person], spots: &[SpotAt], weekday: u64) -> Day {
    let mut quarters: Vec<Vec<Hold>> = Vec::with_capacity(QUARTERS);
    let mut before: Vec<Option<usize>> = vec![None; people.len()];
    for q in 0..QUARTERS {
        let h = hour_of(q);
        let mut holds: Vec<Hold> = Vec::new();
        for (pi, p) in people.iter().enumerate() {
            let Some(s) = &p.schedule else {
                continue;
            };
            let Some(bi) = s.block_at(h, weekday) else {
                continue;
            };
            let block = &s.blocks[bi];
            let mut may = may_use(p, block, h, spots);
            if may.is_empty() {
                continue;
            }
            // The spot held a quarter ago comes first: people stay put.
            if let Some(prev) = before[pi]
                && let Some(at) = may.iter().position(|&i| i == prev)
            {
                may.remove(at);
                may.insert(0, prev);
            }
            holds.push(Hold {
                person: pi,
                block: bi,
                activity: block.activity,
                spot: None,
                may,
            });
        }
        // Those who held a spot go first, so they keep it unless someone has no other way.
        let mut order: Vec<usize> = (0..holds.len()).collect();
        order.sort_by_key(|&i| (before[holds[i].person].is_none(), i));
        let may: Vec<Vec<usize>> = order.iter().map(|&i| holds[i].may.clone()).collect();
        let got = assign(&may, spots.len());
        for (k, &i) in order.iter().enumerate() {
            holds[i].spot = got[k];
        }
        before = vec![None; people.len()];
        for hd in &holds {
            before[hd.person] = hd.spot;
        }
        quarters.push(holds);
    }
    Day { weekday, quarters }
}

/// The most people seated at once: each takes the first spot of theirs that is free, or one a
/// person already seated can give up for another of theirs (augmenting paths).
fn assign(may: &[Vec<usize>], spots: usize) -> Vec<Option<usize>> {
    fn seat(
        i: usize,
        may: &[Vec<usize>],
        held_by: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for &s in &may[i] {
            if seen[s] {
                continue;
            }
            seen[s] = true;
            if held_by[s].is_none_or(|j| seat(j, may, held_by, seen)) {
                held_by[s] = Some(i);
                return true;
            }
        }
        false
    }
    let mut held_by: Vec<Option<usize>> = vec![None; spots];
    for i in 0..may.len() {
        let mut seen = vec![false; spots];
        seat(i, may, &mut held_by, &mut seen);
    }
    let mut out = vec![None; may.len()];
    for (s, by) in held_by.iter().enumerate() {
        if let Some(i) = by {
            out[*i] = Some(s);
        }
    }
    out
}

/// Quarters `[from, to)`.
type Span = (usize, usize);

/// Someone left without a spot for a run of quarters.
#[derive(Debug, Clone, PartialEq)]
pub struct Wait {
    pub person: usize,
    pub block: usize,
    pub activity: Activity,
    /// Quarters `[from, to)`; `to` past [`QUARTERS`] wraps into the next morning.
    pub from: usize,
    pub to: usize,
    /// The spots they may use, and the people who hold them.
    pub spots: Vec<usize>,
    pub holders: Vec<usize>,
}

/// Everyone who waits on a day, a run of quarters each (joined across midnight).
pub fn waits(day: &Day) -> Vec<Wait> {
    let mut out: Vec<Wait> = Vec::new();
    for (q, holds) in day.quarters.iter().enumerate() {
        for hd in holds.iter().filter(|h| h.spot.is_none()) {
            let mut holders: Vec<usize> = hd
                .may
                .iter()
                .filter_map(|&s| holds.iter().find(|o| o.spot == Some(s)).map(|o| o.person))
                .collect();
            holders.sort();
            holders.dedup();
            let mut spots = hd.may.clone();
            spots.sort();
            if let Some(w) = out.iter_mut().find(|w| {
                w.person == hd.person && w.block == hd.block && w.to == q && w.spots == spots
            }) {
                w.to = q + 1;
                for h in holders {
                    if !w.holders.contains(&h) {
                        w.holders.push(h);
                    }
                }
                continue;
            }
            out.push(Wait {
                person: hd.person,
                block: hd.block,
                activity: hd.activity,
                from: q,
                to: q + 1,
                spots,
                holders,
            });
        }
    }
    // A wait that runs to midnight and one from midnight on: one wait.
    let mut i = 0;
    while i < out.len() {
        let morning = (out[i].to == QUARTERS)
            .then(|| {
                out.iter().position(|w| {
                    w.from == 0 && w.person == out[i].person && w.block == out[i].block
                })
            })
            .flatten()
            .filter(|&j| j != i);
        if let Some(j) = morning {
            let morning = out.remove(j);
            if j < i {
                i -= 1;
            }
            out[i].to = QUARTERS + morning.to;
            for h in morning.holders {
                if !out[i].holders.contains(&h) {
                    out[i].holders.push(h);
                }
            }
        }
        i += 1;
    }
    out
}

/// The most people who want a spot here at once for an activity that may take anyone's
/// (meals, evenings out, worship), when it is more than there are: (activity, people, spots,
/// first quarter it happens).
pub fn crowds(day: &Day) -> Vec<(Activity, usize, usize, usize)> {
    let mut out: Vec<(Activity, usize, usize, usize)> = Vec::new();
    for (q, holds) in day.quarters.iter().enumerate() {
        for hd in holds.iter().filter(|h| !h.activity.own_only()) {
            let same: Vec<&Hold> = holds.iter().filter(|o| o.activity == hd.activity).collect();
            let mut spots: Vec<usize> = same.iter().flat_map(|o| o.may.clone()).collect();
            spots.sort();
            spots.dedup();
            if same.len() <= spots.len() {
                continue;
            }
            match out.iter_mut().find(|c| c.0 == hd.activity) {
                Some(c) if c.1 < same.len() => *c = (hd.activity, same.len(), spots.len(), q),
                Some(_) => {}
                None => out.push((hd.activity, same.len(), spots.len(), q)),
            }
        }
    }
    out
}

/// "7:30–13" for quarters.
pub fn span(from: usize, to: usize) -> String {
    let to = if to > QUARTERS { to - QUARTERS } else { to };
    format!(
        "{}–{}",
        hour(from as f32 / PER_HOUR as f32),
        hour(to as f32 / PER_HOUR as f32)
    )
}

/// " on market day", " on the rest day", "" for every day, " on 5 days a week".
pub fn days_text(days: &[u64]) -> String {
    match days {
        d if d.len() as u64 >= WEEK => String::new(),
        [d] if *d == MARKET_DAY as u64 => " on market day".into(),
        [d] if *d == REST_DAY as u64 => " on the rest day".into(),
        d if d.len() as u64 == WEEK - 1 && !d.contains(&(REST_DAY as u64)) => {
            " on working days".into()
        }
        d if d.len() as u64 == WEEK - 2
            && !d.contains(&(REST_DAY as u64))
            && !d.contains(&(MARKET_DAY as u64)) =>
        {
            " on working days but market day".into()
        }
        d => format!(" on {} days a week", d.len()),
    }
}

/// "a hearth or workbench".
pub fn kinds_text(block: &Block) -> String {
    let kinds: Vec<String> = block.kinds().iter().map(kind_name).collect();
    let first = kinds.first().cloned().unwrap_or_default();
    let a = if first.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{a} {}", kinds.join(" or "))
}

pub fn activity_name(a: Activity) -> String {
    let name = match a {
        Activity::Sleep => "sleep",
        Activity::Eat => "meals",
        Activity::Work => "work",
        Activity::Inn => "evenings out",
        Activity::Worship => "worship",
        Activity::Wander => "standing about",
        Activity::Shelter => "shelter from rain",
        Activity::Guard => "the watch",
        Activity::Errand => "errands",
        Activity::Fire => "fire",
        // Kinds the NPC module adds later: their own name.
        other => return format!("{other:?}").to_lowercase(),
    };
    name.to_string()
}

/// The town checks' lines for a building: who waits for a bed or a work place (over the
/// week), and where more want a seat at once than there are. `(ok, text)`.
pub fn check_lines(people: &[Person], spots: &[SpotAt]) -> Vec<(bool, String)> {
    let days: Vec<Day> = (0..WEEK).map(|d| day(people, spots, d)).collect();
    // The same wait on several days: one line.
    let mut seen: Vec<(Wait, Vec<u64>)> = Vec::new();
    for d in &days {
        for w in waits(d) {
            match seen.iter_mut().find(|(o, _)| {
                o.person == w.person && o.block == w.block && o.from == w.from && o.to == w.to
            }) {
                Some((o, on)) => {
                    on.push(d.weekday);
                    for h in &w.holders {
                        if !o.holders.contains(h) {
                            o.holders.push(*h);
                        }
                    }
                }
                None => seen.push((w, vec![d.weekday])),
            }
        }
    }
    // One line a person and what they wait for: the hours of the days it happens most,
    // and whether other days have other hours.
    struct Line {
        person: usize,
        kinds: String,
        holders: Vec<usize>,
        spots: usize,
        /// Each weekday's waits.
        per_day: BTreeMap<u64, Vec<Span>>,
    }
    let mut lines: Vec<Line> = Vec::new();
    for (w, on) in &seen {
        if !w.activity.own_only() {
            continue;
        }
        let Some(block) = people[w.person]
            .schedule
            .as_ref()
            .and_then(|s| s.blocks.get(w.block))
        else {
            continue;
        };
        let kinds = format!("{} to {}", kinds_text(block), activity_name(w.activity));
        let i = match lines
            .iter()
            .position(|l| l.person == w.person && l.kinds == kinds)
        {
            Some(i) => i,
            None => {
                lines.push(Line {
                    person: w.person,
                    kinds,
                    holders: Vec::new(),
                    spots: 0,
                    per_day: BTreeMap::new(),
                });
                lines.len() - 1
            }
        };
        let l = &mut lines[i];
        for h in &w.holders {
            if !l.holders.contains(h) {
                l.holders.push(*h);
            }
        }
        l.spots = l.spots.max(w.spots.len());
        for d in on {
            l.per_day.entry(*d).or_default().push((w.from, w.to));
        }
    }
    let mut out = Vec::new();
    for l in &mut lines {
        // Days with the same hours together; the hours of the most days first.
        let mut by_days: Vec<(Vec<u64>, Vec<Span>)> = Vec::new();
        for (d, spans) in &mut l.per_day {
            spans.sort();
            match by_days.iter_mut().find(|(_, s)| s == spans) {
                Some((days, _)) => days.push(*d),
                None => by_days.push((vec![*d], spans.clone())),
            }
        }
        by_days.sort_by_key(|(d, s)| (std::cmp::Reverse(d.len()), std::cmp::Reverse(s.len())));
        let (days, spans) = by_days[0].clone();
        let hours: Vec<String> = spans.iter().map(|&(a, b)| span(a, b)).collect();
        let other: Vec<u64> = by_days[1..]
            .iter()
            .flat_map(|(d, _)| d.iter().copied())
            .collect();
        let more = if other.is_empty() {
            String::new()
        } else {
            format!(" (other hours{})", days_text(&other))
        };
        let names: Vec<&str> = l.holders.iter().map(|&h| people[h].name.as_str()).collect();
        let n = l.spots;
        out.push((
            false,
            format!(
                "{} waits {}{} for {}{more}: the {n} there {} held by {}",
                people[l.person].name,
                and_list(&hours.iter().map(String::as_str).collect::<Vec<_>>()),
                days_text(&days),
                l.kinds,
                if n == 1 { "is" } else { "are" },
                and_list(&names)
            ),
        ));
    }
    // (activity, people, spots, quarter, the days it happens)
    let mut crowd: Vec<(Activity, usize, usize, usize, Vec<u64>)> = Vec::new();
    for d in &days {
        for (a, many, spots, q) in crowds(d) {
            match crowd.iter_mut().find(|c| c.0 == a) {
                Some(c) if (c.1, c.2, c.3) == (many, spots, q) => c.4.push(d.weekday),
                Some(c) if c.1 < many => *c = (a, many, spots, q, vec![d.weekday]),
                Some(_) => {}
                None => crowd.push((a, many, spots, q, vec![d.weekday])),
            }
        }
    }
    for (a, many, spots, q, on) in crowd {
        out.push((
            false,
            format!(
                "{}{}: {many} want a spot here at {}, {spots} {} open to them",
                capital(&activity_name(a)),
                days_text(&on),
                hour(q as f32 / PER_HOUR as f32),
                if spots == 1 { "is" } else { "are" }
            ),
        ));
    }
    let kept = days
        .iter()
        .flat_map(|d| d.quarters.iter().flatten())
        .any(|h| h.activity.own_only());
    if out.is_empty() && kept {
        out.push((
            true,
            "Nobody waits for a bed or a work place: every day of the week, hour by hour".into(),
        ));
    }
    out
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

pub fn and_list(names: &[&str]) -> String {
    match names {
        [] => "no one".into(),
        [a] => a.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::entity::Entity;
    use engine::prelude::DVec3;
    use engine::world::SpotKind;
    use engine_npc::days::Schedule;

    fn spot(kind: SpotKind, owner: &str, room: &str) -> SpotAt {
        SpotAt {
            entity: Entity::PLACEHOLDER,
            spot: UseSpot {
                kind,
                owner: owner.into(),
                room: room.into(),
                ..Default::default()
            },
            at: DVec3::ZERO,
            building: None,
            outdoors: false,
        }
    }

    fn person(id: &str, household: &str, blocks: Vec<Block>) -> Person {
        Person {
            id: id.into(),
            name: id.into(),
            household: household.into(),
            schedule: Some(Schedule { blocks, week: 7 }),
            ..Default::default()
        }
    }

    #[test]
    fn two_at_one_hearth_one_waits_and_a_second_hearth_seats_both() {
        let work = |from, to| {
            Block::new(from, to, Activity::Work)
                .at([SpotKind::Hearth])
                .in_room("w.inn")
        };
        let people = vec![
            person("hedda", "household.crane", vec![work(8.0, 12.0)]),
            person("nell", "household.crane", vec![work(10.0, 14.0)]),
        ];
        let one = vec![spot(SpotKind::Hearth, "household.crane", "w.inn")];
        let d = day(&people, &one, 0);
        let w = waits(&d);
        assert_eq!(w.len(), 1, "{w:?}");
        // Hedda came first and keeps it; Nell waits from 10 until Hedda leaves at 12.
        assert_eq!((w[0].person, w[0].from, w[0].to), (1, 40, 48));
        assert_eq!(w[0].holders, vec![0]);
        let lines = check_lines(&people, &one);
        assert!(
            lines[0]
                .1
                .starts_with("nell waits 10–12 for a hearth to work"),
            "{lines:?}"
        );
        let two = vec![
            one[0].clone(),
            spot(SpotKind::Hearth, "household.crane", "w.inn"),
        ];
        assert!(waits(&day(&people, &two, 0)).is_empty());
        assert!(check_lines(&people, &two)[0].0);
    }

    #[test]
    fn work_takes_only_their_own_spots_and_meals_take_anyones() {
        let people = vec![person(
            "corwen",
            "",
            vec![
                Block::new(9.0, 16.0, Activity::Work)
                    .at([SpotKind::Stall])
                    .in_room("market"),
                Block::new(16.0, 17.0, Activity::Eat).in_room("market"),
            ],
        )];
        let spots = vec![
            spot(SpotKind::Stall, "", "market"),
            spot(SpotKind::Chair, "", "market"),
        ];
        let d = day(&people, &spots, 0);
        assert!(
            d.quarters[40].is_empty(),
            "an anyone's stall is not a work place"
        );
        assert_eq!(
            d.quarters[64][0].spot,
            Some(1),
            "but anyone's chair is a seat"
        );
    }

    #[test]
    fn a_seated_person_moves_over_so_another_can_sit() {
        // A may use the counter or the hearth, B only the counter: both are seated.
        let a = Block::new(8.0, 12.0, Activity::Work)
            .at([SpotKind::Counter, SpotKind::Hearth])
            .in_room("w.inn");
        let b = Block::new(8.0, 12.0, Activity::Work)
            .at([SpotKind::Counter])
            .in_room("w.inn");
        let people = vec![person("a", "h", vec![a]), person("b", "h", vec![b])];
        let spots = vec![
            spot(SpotKind::Counter, "h", "w.inn"),
            spot(SpotKind::Hearth, "h", "w.inn"),
        ];
        assert!(waits(&day(&people, &spots, 0)).is_empty());
    }

    #[test]
    fn market_day_waits_are_said_once_and_night_waits_join() {
        let stall = Block::new(9.0, 12.0, Activity::Work)
            .at([SpotKind::Stall])
            .in_room("market")
            .on([MARKET_DAY]);
        let people = vec![
            person("a", "h", vec![stall.clone()]),
            person("b", "h", vec![stall]),
        ];
        let spots = vec![spot(SpotKind::Stall, "h", "market")];
        let lines = check_lines(&people, &spots);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(
            lines[0].1,
            "b waits 9–12 on market day for a stall to work: the 1 there is held by a"
        );
        assert_eq!(days_text(&[0, 1, 2, 3, 4, 5]), " on working days");
        assert_eq!(
            days_text(&[0, 1, 2, 4, 5]),
            " on working days but market day"
        );
        // Two sleepers, one household bed: the wait runs from 22 to 6.
        let sleep = Block::new(22.0, 6.0, Activity::Sleep).in_room("w.house");
        let people = vec![
            person("a", "h", vec![sleep.clone()]),
            person("b", "h", vec![sleep]),
        ];
        let bed = vec![spot(SpotKind::Bed, "h", "w.house")];
        let w = waits(&day(&people, &bed, 0));
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!(span(w[0].from, w[0].to), "22–6");
    }
}
