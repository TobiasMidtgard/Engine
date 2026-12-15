//! The old folk on the bench by day: of a fine morning and again after dinner the town's old
//! go out to a bench in the street, gather on the one where others of their age already sit,
//! talk over the old days by turns, watch the street go by and pass the time of day with
//! whoever comes past.
//!
//! * **Out to the bench.** An elder in its free hours (at home of a morning, about after
//!   dinner: [`WINDOWS_H`]), on a dry, mild day, most days ([`BENCH_IN_100`], each window its own,
//!   from its own hour), walks to a bench in the street ([`crate::street`]) within
//!   [`REACH_M`]: the one with the most of the old already on it first, then its own house's,
//!   then the nearest ([`GATHER_M`], [`OWN_M`]). It takes the free seat beside those sat
//!   (action `sit`, no stool: the bench is the seat) and sits a while ([`STAY_H`]), until the
//!   window ends, its day calls it away, or the rain.
//! * **The old days.** Two or more on one bench talk by turns ([`TURN_S`], param
//!   `talk_gesture`; the others turn their heads to whoever talks), each opening with
//!   something remembered ([`BarkLine::OldDays`]); now and then nobody says anything.
//! * **Watching the street.** Between turns each looks at the nearest one going by within
//!   [`WATCH_M`], following them along. One who comes within [`GREET_M`] may be greeted
//!   ([`BarkLine::PassingBy`], with a raised hand: the greeting `wave`), each pair decided
//!   once a day ([`GREET_IN_100`]).
//!
//! The bench by the door was the old folk's place in the European village and town street:
//! "the old men sat on the bench by the church wall and watched the world go by" is a
//! commonplace of the memoirs (Flora Thompson, *Lark Rise*, 1939, on the old men's seat;
//! George Ewart Evans, *Ask the Fellows Who Cut the Hay*, 1956). Mediterranean towns keep it
//! still: the row of old men on the bench in the square. In the games: the old men on the
//! benches of Kingdom Come: Deliverance's villages and Red Dead Redemption 2's porch sitters
//! who call out to Arthur as he rides by.

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};
use crate::street::{PieceKind, Street};

/// The windows of the day the old go out to a bench (hours): a morning's and an
/// afternoon's, between their meals.
pub const WINDOWS_H: [[f64; 2]; 2] = [[9.3, 11.35], [13.15, 14.95]];
/// Each goes out on this many fine days in a hundred (each window its own) ...
pub const BENCH_IN_100: u64 = 75;
/// ... from an hour this long after its window opens (by lot) ...
pub const START_SPREAD_H: f64 = 0.45;
/// ... and sits this long (hours, by lot), or until the window ends.
pub const STAY_H: [f64; 2] = [0.8, 1.6];
/// A bench this near (m) may be gone to.
pub const REACH_M: f64 = 45.0;
/// Choosing the bench: each of the old already on one makes it as good as one this much
/// nearer (m), and its own house's as good as one this much nearer.
pub const GATHER_M: f64 = 25.0;
pub const OWN_M: f64 = 8.0;
/// At its seat within this (m), or gives up getting there after this (s).
pub const THERE_M: f64 = 0.6;
pub const GOING_MOST_S: f64 = 120.0;
/// It sits this long after reaching its seat (s): turning to sit first.
pub const SIT_AFTER_S: f64 = 0.35;
/// Talking by turns: a turn this long (s, by lot); one turn in this many nobody talks.
pub const TURN_S: [f64; 2] = [3.0, 7.0];
pub const QUIET_IN_100: u64 = 22;
/// One going by within this (m) is watched ...
pub const WATCH_M: f64 = 9.0;
/// ... and within this, may be greeted (each pair decided once a day), the hand up this
/// long (s), and no other greeting from the same one for this long (s).
pub const GREET_M: f64 = 3.5;
pub const GREET_IN_100: u64 = 65;
pub const WAVE_S: f64 = 1.4;
pub const GREET_GAP_S: f64 = 12.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// One of the old as the bench sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Oldfolk {
    pub who: Entity,
    /// Its id (for what is drawn by lot).
    pub id: String,
    pub pos: DVec3,
    pub home: String,
    /// In its free hours (at home, or about), not caught up in anything else.
    pub idle: bool,
    /// Not alarmed, frightened, mourning or the like.
    pub calm: bool,
}

/// Anyone else out of doors, to be watched and greeted.
#[derive(Debug, Clone, PartialEq)]
pub struct Passer {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
}

/// One on a bench (or on its way to one).
#[derive(Debug, Clone, PartialEq)]
pub struct Bencher {
    pub who: Entity,
    pub id: String,
    /// The bench (its index among the street's pieces), its seat there and the way it faces.
    pub bench: usize,
    pub seat: DVec3,
    pub face: DVec3,
    pub since: f64,
    /// Sat down (since when).
    pub sat: Option<f64>,
    /// Goes home at this hour.
    pub until_h: f64,
    /// Said its piece about the old days this sitting.
    pub reminisced: bool,
    /// Its hand up in greeting until then; its last greeting.
    pub wave_until: f64,
    pub greeted_at: f64,
    /// The one going by it watches.
    pub watch: Option<Entity>,
}

/// Where one on a bench goes, what it looks at, and what it does there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub look: Option<DVec3>,
    pub face: Option<DVec3>,
    pub sit: bool,
    pub wave: bool,
    /// Its talking hands (lift, gesture).
    pub talk: (f32, u8),
}

/// The old folk's benches by day.
#[derive(Resource, Debug, Default, Clone)]
pub struct Daybench {
    /// Nobody out on the benches (a test or a scene that needs the street left alone).
    pub quiet: bool,
    /// Every elder out every fine window (`Some(100)`), none (`Some(0)`); `None`: by
    /// [`BENCH_IN_100`].
    pub in_100: Option<u64>,
    pub sitters: Vec<Bencher>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    day: u64,
    /// Today: (who, window) gone out.
    done: Vec<(Entity, usize)>,
    /// Today: (one on a bench, one going by) decided on greeting.
    told: Vec<(Entity, Entity)>,
    /// Talk on each bench with two or more sat: (bench, who talks or none, until, gesture).
    turns: Vec<(usize, Option<Entity>, f64, u8)>,
    left: Vec<Entity>,
    /// Where everyone is, as of the last step.
    at: std::collections::HashMap<Entity, DVec3>,
    now: f64,
}

impl Daybench {
    pub fn sitter(&self, who: Entity) -> Option<&Bencher> {
        self.sitters.iter().find(|s| s.who == who)
    }

    /// Is `who` out on (or going to) a bench?
    pub fn busy(&self, who: Entity) -> bool {
        self.sitter(who).is_some()
    }

    /// Those let go this step (back to their day): calm their poses.
    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Who talks on `bench` now.
    pub fn talker(&self, bench: usize) -> Option<Entity> {
        self.turns.iter().find(|t| t.0 == bench).and_then(|t| t.1)
    }

    fn gesture(&self, bench: usize) -> u8 {
        self.turns.iter().find(|t| t.0 == bench).map_or(0, |t| t.3)
    }

    /// The hour `id` goes out in `window` on `day`, if it does.
    pub fn out_hour(&self, id: &str, day: u64, window: usize) -> Option<f64> {
        let odds = self.in_100.unwrap_or(BENCH_IN_100);
        let [from, _] = WINDOWS_H[window];
        (mix((id, day, window, "bench")) % 100 < odds).then(|| {
            from + between(
                mix((id, day, window, "bench", "hour")),
                [0.0, START_SPREAD_H],
            )
        })
    }

    /// Held on its seat once near it (where, facing).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let s = self.sitter(who)?;
        (flat(pos, s.seat) < 1.5).then_some((s.seat, s.face))
    }

    /// One step.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Oldfolk],
        passers: &[Passer],
        street: &Street,
        day: u64,
        hour: f64,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        if day != self.day {
            self.day = day;
            self.done.clear();
            self.told.clear();
        }
        self.now = now;
        self.at.clear();
        self.at.extend(folk.iter().map(|f| (f.who, f.pos)));
        self.at.extend(passers.iter().map(|p| (p.who, p.pos)));
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        // Home again: the hour, the rain, its day, a fright, or never got there.
        let mut gone = Vec::new();
        self.sitters.retain(|s| {
            let keep = !self.quiet
                && fair
                && hour < s.until_h
                && find(s.who).is_some_and(|f| f.idle && f.calm)
                && (s.sat.is_some() || now - s.since < GOING_MOST_S);
            if !keep {
                gone.push(s.who);
            }
            keep
        });
        for who in gone {
            self.left.push(who);
            events.push(said("bench_home", who));
        }
        // Sat down at its seat.
        for s in &mut self.sitters {
            if s.sat.is_none() && find(s.who).is_some_and(|f| flat(f.pos, s.seat) < THERE_M) {
                s.sat = Some(now);
            }
        }
        // Out to a bench.
        if !self.quiet && fair {
            for f in folk.iter().filter(|f| f.idle && f.calm) {
                if self.busy(f.who) {
                    continue;
                }
                let Some((window, until)) = (0..WINDOWS_H.len()).find_map(|w| {
                    let start = self.out_hour(&f.id, day, w)?;
                    let end = WINDOWS_H[w][1];
                    (hour >= start && hour < end && !self.done.contains(&(f.who, w))).then(|| {
                        let stay = between(mix((&f.id, day, w, "stay")), STAY_H);
                        (w, (start + stay).min(end))
                    })
                }) else {
                    continue;
                };
                self.done.push((f.who, window));
                let Some((bench, seat, face)) = self.choose(street, f) else {
                    continue;
                };
                events.push(said("bench_out", f.who));
                self.sitters.push(Bencher {
                    who: f.who,
                    id: f.id.clone(),
                    bench,
                    seat,
                    face,
                    since: now,
                    sat: None,
                    until_h: until,
                    reminisced: false,
                    wave_until: f64::NEG_INFINITY,
                    greeted_at: f64::NEG_INFINITY,
                    watch: None,
                });
            }
        }
        self.talk(day, now);
        self.watch_and_greet(passers, day, now);
    }

    /// The bench `f` goes to, its seat there and the way it faces: the one with the most of
    /// the old on it, then its own, then the nearest, with a seat free.
    fn choose(&self, street: &Street, f: &Oldfolk) -> Option<(usize, DVec3, DVec3)> {
        let best = street
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind == PieceKind::Bench && flat(p.at, f.pos) <= REACH_M)
            .filter_map(|(k, p)| {
                let on: Vec<DVec3> = self
                    .sitters
                    .iter()
                    .filter(|s| s.bench == k)
                    .map(|s| s.seat)
                    .collect();
                let free: Vec<(DVec3, DVec3)> = p
                    .seats()
                    .into_iter()
                    .filter(|(at, _)| on.iter().all(|o| flat(*o, *at) > 0.2))
                    .collect();
                if free.is_empty() {
                    return None;
                }
                let own = p.home.as_deref() == Some(f.home.as_str());
                let score =
                    flat(p.at, f.pos) - GATHER_M * on.len() as f64 - if own { OWN_M } else { 0.0 };
                // The free seat beside those sat, else the one nearest it.
                let mid = (!on.is_empty()).then(|| on.iter().sum::<DVec3>() / on.len() as f64);
                let near = mid.unwrap_or(f.pos);
                let (seat, face) = free
                    .into_iter()
                    .min_by(|a, b| flat(a.0, near).total_cmp(&flat(b.0, near)))?;
                Some((score, k, seat, face))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
        Some((best.1, best.2, best.3))
    }

    /// Turns at talking on each bench with two or more sat.
    fn talk(&mut self, day: u64, now: f64) {
        let mut benches: Vec<usize> = self
            .sitters
            .iter()
            .filter(|s| s.sat.is_some())
            .map(|s| s.bench)
            .collect();
        benches.sort_unstable();
        benches.dedup();
        let sat_on = |b: usize, s: &Bencher| s.bench == b && s.sat.is_some();
        let busy: Vec<usize> = benches
            .into_iter()
            .filter(|b| self.sitters.iter().filter(|s| sat_on(*b, s)).count() >= 2)
            .collect();
        self.turns.retain(|t| busy.contains(&t.0));
        for b in busy {
            let held = self.turns.iter().position(|t| t.0 == b);
            let talker = held.and_then(|k| self.turns[k].1);
            let over = held.is_none_or(|k| now >= self.turns[k].2)
                || talker.is_some_and(|t| !self.sitters.iter().any(|s| s.who == t && sat_on(b, s)));
            if !over {
                continue;
            }
            let on: Vec<Entity> = self
                .sitters
                .iter()
                .filter(|s| sat_on(b, s))
                .map(|s| s.who)
                .collect();
            let n = (now / TURN_S[0]) as u64;
            let ids: Vec<&str> = self
                .sitters
                .iter()
                .filter(|s| sat_on(b, s))
                .map(|s| s.id.as_str())
                .collect();
            let lot = mix((&ids, day, n, "turn"));
            // Somebody else's turn than the last (or a quiet spell, but not two running).
            let quiet = talker.is_some() && lot % 100 < QUIET_IN_100;
            let next = if quiet {
                None
            } else {
                let others: Vec<Entity> =
                    on.iter().copied().filter(|e| Some(*e) != talker).collect();
                Some(others[(lot / 100) as usize % others.len()])
            };
            let until = now + between(lot / 7, TURN_S);
            let gesture = (lot / 11 % 4) as u8;
            match held {
                Some(k) => self.turns[k] = (b, next, until, gesture),
                None => self.turns.push((b, next, until, gesture)),
            }
            if let Some(t) = next
                && let Some(s) = self.sitters.iter_mut().find(|s| s.who == t)
                && !s.reminisced
            {
                s.reminisced = true;
                self.said.push((t, s.seat, BarkLine::OldDays));
            }
        }
    }

    /// Each sat watches the nearest going by, and greets those who come close.
    fn watch_and_greet(&mut self, passers: &[Passer], day: u64, now: f64) {
        let sat: Vec<Entity> = self.sitters.iter().map(|s| s.who).collect();
        for k in 0..self.sitters.len() {
            let s = &self.sitters[k];
            if s.sat.is_none() {
                continue;
            }
            let seat = s.seat;
            let by: Vec<&Passer> = passers
                .iter()
                .filter(|p| !sat.contains(&p.who) && flat(p.pos, seat) <= WATCH_M)
                .collect();
            let watch = by
                .iter()
                .min_by(|a, b| flat(a.pos, seat).total_cmp(&flat(b.pos, seat)))
                .map(|p| p.who);
            let talking = self.talker(s.bench) == Some(s.who);
            let mut greet = None;
            if !talking && now - s.greeted_at >= GREET_GAP_S {
                for p in by.iter().filter(|p| flat(p.pos, seat) <= GREET_M) {
                    if self.told.contains(&(s.who, p.who)) {
                        continue;
                    }
                    self.told.push((s.who, p.who));
                    if mix((&s.id, &p.id, day, "greet")) % 100 < GREET_IN_100 {
                        greet = Some(p.who);
                        break;
                    }
                }
            }
            let s = &mut self.sitters[k];
            s.watch = greet.or(watch);
            if greet.is_some() {
                s.greeted_at = now;
                s.wave_until = now + WAVE_S;
                self.said.push((s.who, s.seat, BarkLine::PassingBy));
            }
        }
    }

    /// Where `who` goes, what it looks at, the way it faces, and what it does.
    pub fn goal_of(&self, who: Entity) -> Option<Goal> {
        let s = self.sitter(who)?;
        let sat = s.sat.is_some_and(|t| self.now - t >= SIT_AFTER_S);
        let talker = self.talker(s.bench);
        let head = |e: Entity| self.at.get(&e).map(|p| *p + DVec3::Y * 1.2);
        let look = talker
            .filter(|t| *t != who)
            .and_then(head)
            .or_else(|| s.watch.and_then(head))
            .or(Some(s.seat + s.face * 6.0 + DVec3::Y * 1.0));
        let talking = sat && talker == Some(who);
        Some(Goal {
            at: s.seat,
            look,
            face: s.sat.is_some().then_some(s.face),
            sit: sat,
            wave: sat && self.now < s.wave_until,
            talk: if talking {
                (0.7, self.gesture(s.bench))
            } else {
                (0.0, 0)
            },
        })
    }
}

fn said(kind: &str, who: Entity) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(who),
        ..Default::default()
    }
}

/// Off with the bench's poses (sat, the talking hands, the greeting hand).
pub(crate) fn calm(mut anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim.as_deref_mut()
        && an.values.get("sit").copied().unwrap_or(0.0) != 0.0
    {
        an.set("sit", 0.0);
    }
    crate::chat::hands(anim.as_deref_mut(), 0.0, 0);
    if let Some(an) = anim
        && an.values.get("wave").copied().unwrap_or(0.0) != 0.0
    {
        an.set("wave", 0.0);
    }
}

/// What one going to or sat on a bench wants this step.
pub(crate) fn bench_want(
    d: &Daybench,
    a: &Around,
    mut anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = d.goal_of(a.me)?;
    if let Some(an) = anim.as_deref_mut() {
        let v = if g.sit { 1.0 } else { 0.0 };
        if an.values.get("sit").copied().unwrap_or(0.0) != v {
            an.set("sit", v);
        }
    }
    crate::chat::hands(anim.as_deref_mut(), g.talk.0, g.talk.1);
    crate::chat::wave(anim, g.wave, a.dt);
    Some(Want {
        activity: Activity::Bench,
        at: Some(g.at),
        facing: g.face.map(|f| f.as_vec3()),
        look: g.look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::{Piece, PlanPiece, SEAT_BACK_M, Street};

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    /// Two benches facing +Z: one at x 0 (house "a"'s), one at x 20 (house "c"'s).
    fn street() -> Street {
        let mut s = Street::default();
        for (x, home) in [(0.0, "a"), (20.0, "c")] {
            s.add(Piece::new(
                &PlanPiece {
                    kind: PieceKind::Bench,
                    at: DVec3::new(x, 0.0, 0.0),
                    yaw: 0.0,
                    half: DVec2::new(1.1, 0.22),
                    tall: 0.9,
                },
                Some(home.into()),
            ));
        }
        s
    }

    fn old(n: u32, x: f64, home: &str) -> Oldfolk {
        Oldfolk {
            who: e(n),
            id: format!("elder{n}"),
            pos: DVec3::new(x, 0.0, -4.0),
            home: home.into(),
            idle: true,
            calm: true,
        }
    }

    /// Steps from `from_h` to `to_h`, walking the old to their seats (home when not out) and
    /// a passer along the street before the benches.
    fn run(
        d: &mut Daybench,
        folk: &mut [Oldfolk],
        from_h: f64,
        to_h: f64,
        fair: impl Fn(f64) -> bool,
        events: &mut Vec<StoryEvent>,
        mut each: impl FnMut(&Daybench, &[Oldfolk], &[Passer], f64),
    ) {
        let st = street();
        let homes: Vec<DVec3> = folk.iter().map(|f| f.pos).collect();
        let mut now = 0.0;
        loop {
            let hour = from_h + now / 3600.0;
            if hour >= to_h {
                break;
            }
            // A walker goes up and down the street, 2 m before the benches.
            let x = -10.0 + (now * 1.2) % 40.0;
            let passers = [Passer {
                who: e(99),
                id: "walker".into(),
                pos: DVec3::new(x, 0.0, 2.0),
            }];
            d.tend(folk, &passers, &st, 3, hour, fair(hour), now, events);
            for (f, home) in folk.iter_mut().zip(&homes) {
                let to = d.goal_of(f.who).map_or(*home, |g| g.at);
                let dv = (to - f.pos).with_y(0.0);
                f.pos += dv.normalize_or_zero() * dv.length().min(1.2 * 0.5);
            }
            each(d, folk, &passers, hour);
            d.said.clear();
            now += 0.5;
        }
    }

    #[test]
    fn the_old_gather_on_one_bench_talk_by_turns_and_greet_one_going_by() {
        let mut d = Daybench {
            in_100: Some(100),
            ..Default::default()
        };
        // Two from near bench a, one from near bench c (its own): all three end on one bench.
        let mut folk = vec![old(1, 0.5, "a"), old(2, 6.0, "b"), old(3, 18.0, "c")];
        let mut events = Vec::new();
        let (mut most_on_one, mut talkers, mut lines) = (0, Vec::new(), Vec::new());
        let mut watched = 0;
        run(
            &mut d,
            &mut folk,
            9.3,
            11.5,
            |_| true,
            &mut events,
            |d, _, _, _| {
                for b in [0, 1] {
                    let n = d
                        .sitters
                        .iter()
                        .filter(|s| s.bench == b && s.sat.is_some())
                        .count();
                    most_on_one = most_on_one.max(n);
                    if let Some(t) = d.talker(b)
                        && !talkers.contains(&t)
                    {
                        talkers.push(t);
                    }
                }
                for s in &d.sitters {
                    if s.watch == Some(e(99)) {
                        watched += 1;
                    }
                }
                lines.extend(d.said.iter().map(|s| s.2));
            },
        );
        assert_eq!(most_on_one, 3, "all three gathered on one bench");
        assert_eq!(talkers.len(), 3, "each had a turn: {talkers:?}");
        assert!(
            lines.contains(&BarkLine::OldDays),
            "the old days: {lines:?}"
        );
        assert!(lines.contains(&BarkLine::PassingBy), "greeted the walker");
        assert!(watched > 100, "watched the walker go by: {watched}");
        assert!(
            d.sitters.is_empty(),
            "home when the morning's window closes"
        );
        let told = |k: &str| events.iter().filter(|x| x.kind == k).count();
        assert_eq!(told("bench_out"), 3);
        assert_eq!(told("bench_home"), 3);
    }

    #[test]
    fn the_seats_are_on_the_bench_facing_the_street_and_the_rain_sends_them_in() {
        let mut d = Daybench {
            in_100: Some(100),
            ..Default::default()
        };
        let mut folk = vec![old(1, 0.5, "a"), old(2, 3.0, "a")];
        let mut events = Vec::new();
        let mut seats_ok = true;
        let mut sat_then = 0;
        run(
            &mut d,
            &mut folk,
            13.15,
            14.0,
            |h| h < 13.8,
            &mut events,
            |d, folk, _, h| {
                for s in &d.sitters {
                    // Before bench a, where one stands to sit (the seat's middle behind), facing
                    // +Z.
                    seats_ok &= s.seat.x.abs() < 1.1 && (s.seat.z - SEAT_BACK_M).abs() < 0.05;
                    seats_ok &= s.face.dot(DVec3::Z) > 0.99;
                }
                if (13.75..13.8).contains(&h) {
                    sat_then = sat_then.max(d.sitters.iter().filter(|s| s.sat.is_some()).count());
                }
                if h >= 13.81 {
                    assert!(d.sitters.is_empty(), "in out of the rain");
                    let _ = folk;
                }
            },
        );
        assert!(seats_ok, "seats on the bench facing out");
        assert_eq!(sat_then, 2, "both sat before the rain");
        let left = d.let_go();
        assert!(left.contains(&e(1)) && left.contains(&e(2)));
    }

    #[test]
    fn each_goes_out_on_most_fine_days_from_its_own_hour() {
        let d = Daybench::default();
        let days = 0..200u64;
        let out = days
            .clone()
            .filter(|&day| d.out_hour("elder7", day, 0).is_some())
            .count();
        assert!(
            (120..=180).contains(&out),
            "about three days in four: {out}"
        );
        for day in days {
            for (w, [from, _]) in WINDOWS_H.iter().enumerate() {
                if let Some(h) = d.out_hour("elder7", day, w) {
                    assert!(h >= *from && h <= from + START_SPREAD_H);
                }
            }
        }
    }
}
