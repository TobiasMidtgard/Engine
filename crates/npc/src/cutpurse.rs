//! The cutpurse: a light-fingered lodger at the inn who works the crowds round the street
//! players ([`crate::busker`]), and what the town does when one is caught at it.
//!
//! * **Working a crowd.** A cutpurse ([`is_cutpurse`]: a resident whose role names one, group
//!   [`GROUP`]) idles about the market ([`crate::trades`] gives it a market-and-inn day) until
//!   a show has played a while ([`SETTLE_S`]) and its crowd is rapt. It picks a grown one at
//!   the back of the ring (never a child, never one it has robbed today) and sidles up behind
//!   them as if to watch too ([`BEHIND_M`], a little to one side), watches a while
//!   ([`LINGER_S`]), and makes the lift ([`LIFT_S`], trigger `cut_purse`, param `pick`): at a
//!   laugh, a gasp or the clapping at the bow when one comes, when every eye is on the show.
//!   Then it strolls off out of the crowd to somewhere well away ([`SLIP_M`]), keeps its head
//!   down a while ([`COOL_S`]) and tries again, [`LIFTS_A_DAY`] times a day at most.
//! * **The purse.** Its mark wears a small leather purse at the belt, to the side the
//!   cutpurse stands ([`PURSE_SIDE_M`]); the cutpurse stands so that purse is where the
//!   animation's hand reaches ([`REACH_AHEAD_M`], [`REACH_SIDE_M`], param `pick_side` +1 to its
//!   right, -1 to its left). The purse leaves the mark as the strings are cut ([`LIFT_AT_S`]);
//!   the one in its hand is the animation's, and from [`TUCKED_AT_S`] it hangs at the
//!   cutpurse's own belt ([`BELT_PURSE`]) until it is back to its day. A mark that feels it
//!   claps a hand to where it was (trigger `pat_purse`).
//! * **Felt, or seen.** The one robbed feels the hand at their belt one time in
//!   [`FELT_IN_100`] (fewer while they laugh or clap, [`STIRRED_FELT_IN_100`]), and anyone
//!   else who happens to be looking may see it: the theft goes to the law ([`crate::law`]) as
//!   a [`Told`] whose `felt` is the one robbed, and the law's witnesses raise the hue and cry
//!   ("Thief! Stop, thief!"). Not felt and not seen, they find out at the hat: reaching for a
//!   coin, the purse is gone ([`crate::busker::Busking::robbed`], "My purse! It's gone!").
//! * **The chase.** With the hue up the cutpurse runs ([`Activity::Flee`]): away from those
//!   after it, to the open place that is farthest from them for the ground it has to cover
//!   ([`flee_to`]), and once nobody is close ([`HIDE_CLEAR_M`]) into a hiding place near by
//!   ([`Activity::Hide`]), where the law's hunt may still find it. Two of the hue at its heels
//!   ([`SEIZE_N`] within [`SEIZE_M`] for [`SEIZE_S`]), one with a hand on it ([`GRAB_M`]) or
//!   the watch stopping it, and it is caught: hands up ([`Activity::Caught`], param
//!   `hands_up`, trigger `give_up`, "All right, all right! I'll come quiet!"). Out of sight
//!   long enough ([`crate::law::LOSE_S`]), it got away, and lies low the rest of the day.
//! * **The town's justice.** Caught and held a while ([`HOLD_S`]), the matter is settled the
//!   way a market town settled it: the purse back to its owner, and an afternoon in the stocks
//!   ([`crate::stocks`]) with the town pelting them, unless the game keeps its own court
//!   ([`Cutpurses::own_court`]).
//!
//! Story events (actor the cutpurse): `cut_purse` (target the one robbed, item `purse`, amount
//! the coins), `fled`, `seized` (target the one who caught them, amount the coins given back),
//! `got_away`, `taken` (item the crime, as they are given over to the stocks).
//!
//! The cutpurse of Elizabethan London cut the strings of a purse hung at the belt with a
//! horn thumb-guard and a sharp knife, and worked where people stood packed and looking one
//! way: fairs, plays, sermons at Paul's Cross, executions, a juggler or a puppet booth.
//! Robert Greene's cony-catching pamphlets (1591-92) tell how a "nip" worked with the crowd's
//! eyes on something else, how the crowd cried "Stop thief!" when one was taken in the act,
//! and how a caught nip was carted, stocked or whipped. In the games: Assassin's Creed's
//! pickpockets and thieves who bolt through the crowd while the cry goes up, and Kingdom
//! Come: Deliverance's townsfolk who chase down and corner one seen stealing.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::busker::Rapt;
use crate::days::{Activity, Around, Want};
use crate::law::{Crime, Crimes, HueRole, Told};

/// The group of a cutpurse at work in a town.
pub const GROUP: &str = "trade.cutpurse";
/// The hours it works the crowds (game hours).
pub const WORK_H: [f64; 2] = [9.0, 17.5];
/// At most this many lifts a day.
pub const LIFTS_A_DAY: u32 = 3;
/// It goes for a crowd once its show has played this long (s): the crowd has settled.
pub const SETTLE_S: f64 = 10.0;
/// The mark's purse hangs at its belt this far to one side, this far back of its middle and
/// this high (meters, for a body 1.8 m tall).
pub const PURSE_SIDE_M: f64 = 0.17;
pub const PURSE_BACK_M: f64 = 0.09;
pub const PURSE_H: f64 = 0.93;
/// The cutpurse reaches the purse this far ahead of it and this far to the purse's side
/// (the animation's `PURSE_AT`).
pub const REACH_AHEAD_M: f64 = 0.46;
pub const REACH_SIDE_M: f64 = 0.1;
/// So it stands this far behind its mark, and this far to the purse's side (meters).
pub const BEHIND_M: f64 = PURSE_BACK_M + REACH_AHEAD_M;
pub const SIDE_M: f64 = PURSE_SIDE_M - REACH_SIDE_M;
/// The cut purse is tucked in its own belt this far into the lift (s), there at this place in
/// its frame (the animation's `PURSE_TUCKED` and `BELT_PURSE`).
pub const TUCKED_AT_S: f64 = 1.2;
pub const BELT_PURSE: [f64; 3] = [-0.1, 0.88, -0.14];
/// The purse drawn: a leather bag about this round (meters).
pub const PURSE_R: f32 = 0.05;
/// Gives up getting there after this (s).
pub const GOING_MOST_S: f64 = 45.0;
/// At its place behind them within this (meters; others in the crowd may be in the way).
pub const THERE_M: f64 = 1.1;
/// Watches with them between these (s) before the lift, at least the first.
pub const LINGER_S: [f64; 2] = [5.0, 11.0];
pub const LINGER_MIN_S: f64 = 2.5;
/// The lift takes this long (s); the strings are cut this far in.
pub const LIFT_S: f64 = 1.4;
pub const LIFT_AT_S: f64 = 0.75;
/// The one robbed feels it about this many times in a hundred; while laughing or clapping.
pub const FELT_IN_100: u64 = 35;
pub const STIRRED_FELT_IN_100: u64 = 15;
/// Coins in a purse cut: 1 up to this many.
pub const PURSE_MOST: u64 = 9;
/// It slips away to a place between these from the crowd (meters), for at most this (s).
pub const SLIP_M: [f64; 2] = [22.0, 60.0];
pub const SLIP_MOST_S: f64 = 70.0;
/// Then keeps its head down this long before the next (s).
pub const COOL_S: f64 = 240.0;
/// After a crowd or mark it wanted slips away from it, it looks again after this (s).
pub const RETRY_S: f64 = 15.0;
/// The hue up this long (s) and it runs.
pub const FLEE_AFTER_S: f64 = 0.4;
/// It looks for a new way to run this often (s), or on getting near where it ran to.
pub const REPICK_S: f64 = 1.5;
/// Where it runs to: this near and this far at most (meters).
pub const FLEE_M: [f64; 2] = [7.0, 70.0];
/// Nobody of the hue this near (meters): it goes to ground in a hiding place this near.
pub const HIDE_CLEAR_M: f64 = 12.0;
pub const HIDE_M: f64 = 18.0;
/// Caught: [`SEIZE_N`] of the hue within [`SEIZE_M`] (meters) for [`SEIZE_S`] (s), or one
/// within [`GRAB_M`] (meters).
pub const SEIZE_N: usize = 2;
pub const SEIZE_M: f64 = 5.0;
pub const SEIZE_S: f64 = 3.0;
pub const GRAB_M: f64 = 1.5;
/// Nobody lays hands on it for this long after it bolts (s): the crowd gapes a moment.
pub const GRACE_S: f64 = 2.5;
/// Held this long (s) before it is given over.
pub const HOLD_S: f64 = 8.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Does `role` name a cutpurse?
pub fn is_cutpurse(role: &str) -> bool {
    let r = role.to_lowercase();
    ["cutpurse", "pickpocket", "nip", "foist"]
        .iter()
        .any(|w| r.split(|c: char| !c.is_alphanumeric()).any(|t| t == *w))
}

/// A cutpurse as it is this step.
#[derive(Debug, Clone, PartialEq)]
pub struct Thief {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    /// Free to work (awake, not caught up in anything else, not in the stocks).
    pub calm: bool,
}

/// One standing in a rapt crowd: a resident, or a stroller from the market crowd
/// ([`crate::crowd`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// The way it faces.
    pub facing: DVec3,
    /// The show it watches ([`Rapt::key`]).
    pub show: u64,
    pub child: bool,
    /// A stroller: it cries out itself when it feels the hand (the law hears residents).
    pub stroller: bool,
}

/// One of the hue and cry after a culprit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chaser {
    pub who: Entity,
    pub pos: DVec3,
    pub culprit: Entity,
    pub role: HueRole,
}

/// What a cutpurse is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Job {
    /// Sidling up behind its mark (at `stand`).
    Going {
        mark: Entity,
        key: u64,
        since: f64,
        stand: DVec3,
        look: DVec3,
        face: DVec3,
        /// The side of the mark its purse hangs (+1 its right, -1 its left).
        side: f64,
    },
    /// Watching with them, waiting for its moment.
    Lingering {
        mark: Entity,
        key: u64,
        since: f64,
        until: f64,
        stand: DVec3,
        look: DVec3,
        face: DVec3,
        side: f64,
    },
    /// The lift: the purse on the mark's `side` (+1 its right, -1 its left).
    Lifting {
        mark: Entity,
        since: f64,
        cut: bool,
        stand: DVec3,
        purse: DVec3,
        face: DVec3,
        side: f64,
    },
    /// Strolling off out of the crowd.
    Slipping { to: DVec3, since: f64 },
    /// Running from the hue; `hide`: gone to ground there.
    Fleeing {
        to: DVec3,
        since: f64,
        picked: f64,
        close_since: Option<f64>,
        hide: bool,
    },
    /// Caught, hands up, where it was taken.
    Caught {
        since: f64,
        at: DVec3,
        by: Option<Entity>,
    },
}

/// A cutpurse's day.
#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub who: Entity,
    pub id: String,
    pub job: Option<Job>,
    pub day: u64,
    pub lifts: u32,
    /// Robbed today.
    pub marks: Vec<Entity>,
    /// Its next try, not before.
    pub next_try: f64,
    /// Got away or was caught: lies low the rest of the day.
    pub low: bool,
    /// Coins in the last purse cut (given back if caught).
    pub haul: u32,
}

/// The town's cutpurses at work.
#[derive(Resource, Debug, Default, Clone)]
pub struct Cutpurses {
    /// No thieving (a test or a scene that needs the crowds left alone).
    pub quiet: bool,
    /// The game settles with caught cutpurses itself (its court): they are only held.
    pub own_court: bool,
    /// Every lift felt (`Some(100)`), never (`Some(0)`); `None`: by [`FELT_IN_100`].
    pub felt_in_100: Option<u64>,
    pub at_work: Vec<Work>,
    /// Purses cut: (cutpurse, the one robbed, coins).
    pub lifted: Vec<(Entity, Entity, u32)>,
    /// Lines to bark, triggers to fire, for days to send.
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    /// The purses drawn: (whose, the purse, its side on a mark; `None` at a cutpurse's belt).
    purses: Vec<(Entity, Entity, Option<f64>)>,
    /// The purses to draw as of this step.
    wanted: Vec<(Entity, Option<f64>)>,
}

impl Cutpurses {
    fn work(&self, who: Entity) -> Option<&Work> {
        self.at_work.iter().find(|w| w.who == who)
    }

    /// Is `who` a cutpurse at it (working a crowd, running, caught)?
    pub fn busy(&self, who: Entity) -> bool {
        self.work(who).is_some_and(|w| w.job.is_some())
    }

    /// What `who` is doing.
    pub fn job(&self, who: Entity) -> Option<Job> {
        self.work(who).and_then(|w| w.job)
    }

    /// The purses to draw: on the mark from when the cutpurse makes for it until the strings
    /// are cut; at the cutpurse's belt from when it is tucked away until it is given back or
    /// the cutpurse is back to its day.
    fn want_purses(&mut self, now: f64) {
        self.wanted.clear();
        for w in &self.at_work {
            match w.job {
                Some(Job::Going { mark, side, .. } | Job::Lingering { mark, side, .. }) => {
                    self.wanted.push((mark, Some(side)));
                }
                Some(Job::Lifting {
                    mark, since, side, ..
                }) => {
                    if now - since < LIFT_AT_S {
                        self.wanted.push((mark, Some(side)));
                    } else if now - since >= TUCKED_AT_S {
                        self.wanted.push((w.who, None));
                    }
                }
                Some(Job::Slipping { .. } | Job::Fleeing { .. } | Job::Caught { .. })
                    if w.haul > 0 =>
                {
                    self.wanted.push((w.who, None));
                }
                _ => {}
            }
        }
    }

    /// Those let go this step (back to their day): calm their poses.
    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Where `who` goes, whether it runs, what it looks at and the way it faces.
    pub fn goal_of(&self, who: Entity) -> Option<(DVec3, bool, Option<DVec3>, Option<DVec3>)> {
        Some(match self.job(who)? {
            Job::Going {
                stand, look, face, ..
            }
            | Job::Lingering {
                stand, look, face, ..
            } => (stand, false, Some(look), Some(face)),
            Job::Lifting {
                stand, purse, face, ..
            } => (stand, false, Some(purse), Some(face)),
            Job::Slipping { to, .. } => (to, false, None, None),
            Job::Fleeing { to, .. } => (to, true, None, None),
            Job::Caught { at, .. } => (at, false, None, None),
        })
    }

    fn felt_in_100(&self, stirred: bool) -> u64 {
        self.felt_in_100.unwrap_or(if stirred {
            STIRRED_FELT_IN_100
        } else {
            FELT_IN_100
        })
    }

    /// One step: choosing a crowd and a mark, the lift, slipping off, the run, being caught
    /// and given over. `places` are open places to make for (spots out of doors, hiding
    /// places), `robbed` the hat's list of purses gone, `to_stocks` the stocks' sentences.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        thieves: &[Thief],
        rapt: &[Rapt],
        marks: &[Mark],
        chasers: &[Chaser],
        places: &[DVec3],
        hides: &[DVec3],
        crimes: &mut Crimes,
        robbed: &mut Vec<Entity>,
        to_stocks: &mut Vec<(Entity, String)>,
        day: u64,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.at_work
            .retain(|w| thieves.iter().any(|t| t.who == w.who) || w.job.is_some());
        let mut thieves: Vec<&Thief> = thieves.iter().collect();
        thieves.sort_by(|a, b| a.id.cmp(&b.id));
        let said =
            |kind: &str, who: Entity, target: Option<Entity>, item: &str, amount: f64| StoryEvent {
                kind: kind.into(),
                actor: Some(who),
                target,
                item: item.into(),
                place: String::new(),
                amount,
            };
        for t in thieves {
            let k = match self.at_work.iter().position(|w| w.who == t.who) {
                Some(k) => k,
                None => {
                    self.at_work.push(Work {
                        who: t.who,
                        id: t.id.clone(),
                        job: None,
                        day,
                        lifts: 0,
                        marks: Vec::new(),
                        next_try: now,
                        low: false,
                        haul: 0,
                    });
                    self.at_work.len() - 1
                }
            };
            let felt_rate = |stirred| self.felt_in_100(stirred);
            let felt_rates = [felt_rate(false), felt_rate(true)];
            let w = &mut self.at_work[k];
            if w.day != day {
                w.day = day;
                w.lifts = 0;
                w.marks.clear();
                w.low = false;
            }
            let hue = crimes
                .hue(t.who)
                .filter(|_| !crimes.settled.contains(&t.who))
                .cloned();
            let on_me: Vec<&Chaser> = chasers
                .iter()
                .filter(|c| c.culprit == t.who && c.role != HueRole::Keep)
                .collect();
            if let Some(h) = hue {
                match w.job {
                    Some(Job::Caught { since, .. }) => {
                        if now - since >= HOLD_S && !self.own_court {
                            // Given over: the purse back, and the stocks.
                            crimes.settled.push(t.who);
                            to_stocks.push((t.who, h.crime.name().into()));
                            events.push(said("taken", t.who, None, h.crime.name(), 0.0));
                            w.job = None;
                            w.low = true;
                            self.left.push(t.who);
                        }
                    }
                    Some(Job::Fleeing {
                        mut to,
                        since,
                        mut picked,
                        mut close_since,
                        mut hide,
                    }) => {
                        let near = |m: f64| on_me.iter().filter(move |c| flat(c.pos, t.pos) <= m);
                        // (Off through the crowd while it gapes, at first.)
                        let started = now - since >= GRACE_S;
                        let grabbed = (started && near(GRAB_M).next().is_some()) || h.accosted;
                        if started && near(SEIZE_M).count() >= SEIZE_N {
                            close_since.get_or_insert(now);
                        } else {
                            close_since = None;
                        }
                        if grabbed || close_since.is_some_and(|s| now - s >= SEIZE_S) {
                            let by = on_me
                                .iter()
                                .min_by(|a, b| flat(a.pos, t.pos).total_cmp(&flat(b.pos, t.pos)))
                                .map(|c| c.who);
                            w.job = Some(Job::Caught {
                                since: now,
                                at: t.pos,
                                by,
                            });
                            self.said.push((t.who, t.pos, BarkLine::ComeQuiet));
                            self.triggers.push((t.who, "give_up"));
                            events.push(said("seized", t.who, by, "purse", f64::from(w.haul)));
                            continue;
                        }
                        let from: Vec<DVec3> = on_me.iter().map(|c| c.pos).collect();
                        let clear = from.iter().all(|p| flat(*p, t.pos) > HIDE_CLEAR_M);
                        if !hide && clear {
                            // Nobody close: to ground in a hiding place near by, if one is
                            // farther from them than it is.
                            if let Some(hp) = hides
                                .iter()
                                .filter(|p| flat(**p, t.pos) <= HIDE_M)
                                .filter(|p| {
                                    from.iter().all(|f| flat(*f, **p) > flat(t.pos, **p) + 2.0)
                                })
                                .min_by(|a, b| flat(**a, t.pos).total_cmp(&flat(**b, t.pos)))
                            {
                                to = *hp;
                                hide = true;
                                picked = now;
                            }
                        }
                        if !hide
                            && (now - picked >= REPICK_S || flat(to, t.pos) < 2.5)
                            && let Some(p) = flee_to(t.pos, &from, places)
                        {
                            to = p;
                            picked = now;
                        }
                        w.job = Some(Job::Fleeing {
                            to,
                            since,
                            picked,
                            close_since,
                            hide,
                        });
                    }
                    _ => {
                        if now - h.began >= FLEE_AFTER_S {
                            let from: Vec<DVec3> = on_me.iter().map(|c| c.pos).collect();
                            let to = flee_to(t.pos, &from, places).unwrap_or(t.pos);
                            w.job = Some(Job::Fleeing {
                                to,
                                since: now,
                                picked: now,
                                close_since: None,
                                hide: false,
                            });
                            events.push(said("fled", t.who, None, h.crime.name(), 0.0));
                        }
                    }
                }
                continue;
            }
            // No hue on it.
            match w.job {
                Some(Job::Fleeing { .. }) => {
                    events.push(said("got_away", t.who, None, "purse", f64::from(w.haul)));
                    w.job = None;
                    w.low = true;
                    self.left.push(t.who);
                    continue;
                }
                Some(Job::Caught { .. }) => {
                    w.job = None;
                    w.low = true;
                    self.left.push(t.who);
                    continue;
                }
                _ => {}
            }
            if !t.calm || self.quiet {
                if w.job.take().is_some() {
                    self.left.push(t.who);
                }
                continue;
            }
            let mark_of = |mark: Entity| marks.iter().find(|m| m.who == mark);
            let crowd_of = |mark: Entity, key: Option<u64>| {
                let m = mark_of(mark)?;
                rapt.iter()
                    .find(|r| r.key == m.show && key.is_none_or(|k| r.key == k))
            };
            // Which side of the mark its purse hangs (+1 the right).
            let purse_side = |m: &Mark, id: &str| {
                if mix((id, &m.id, "side")).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                }
            };
            // Behind them, a little to the purse's side; looking where they look.
            let behind = |m: &Mark, r: &Rapt, id: &str| {
                let f = m
                    .facing
                    .with_y(0.0)
                    .normalize_or((r.middle - m.pos).with_y(0.0));
                let f = f.normalize_or(DVec3::Z);
                let side = purse_side(m, id);
                let right = DVec3::new(-f.z, 0.0, f.x);
                (
                    m.pos - f * BEHIND_M + right * (side * SIDE_M),
                    r.middle + DVec3::Y * 1.4,
                    f,
                    side,
                )
            };
            match w.job {
                None => {
                    if w.low
                        || w.lifts >= LIFTS_A_DAY
                        || now < w.next_try
                        || !(WORK_H[0]..WORK_H[1]).contains(&hour)
                    {
                        continue;
                    }
                    // A grown one at the back of a settled crowd, not robbed today.
                    let mut best: Option<(f64, Entity, u64)> = None;
                    for r in rapt.iter().filter(|r| r.played_s >= SETTLE_S) {
                        for m in marks.iter().filter(|m| m.show == r.key) {
                            let e = m.who;
                            if m.child || e == t.who || w.marks.contains(&e) {
                                continue;
                            }
                            let back = flat(m.pos, r.middle);
                            let jitter = (mix((&w.id, &m.id, day, w.lifts)) % 100) as f64 / 200.0;
                            let score = back + jitter - 0.02 * flat(m.pos, t.pos);
                            if best.is_none_or(|b| score > b.0) {
                                best = Some((score, e, r.key));
                            }
                        }
                    }
                    if let Some((_, mark, key)) = best
                        && let (Some(m), Some(r)) = (mark_of(mark), crowd_of(mark, Some(key)))
                    {
                        let (stand, look, face, side) = behind(m, r, &w.id);
                        w.job = Some(Job::Going {
                            mark,
                            key,
                            since: now,
                            stand,
                            look,
                            face,
                            side,
                        });
                    } else {
                        w.next_try = now + RETRY_S * 0.3;
                    }
                }
                Some(Job::Going {
                    mark, key, since, ..
                }) => {
                    let (Some(m), Some(r)) = (mark_of(mark), crowd_of(mark, Some(key))) else {
                        w.job = None;
                        w.next_try = now + RETRY_S;
                        self.left.push(t.who);
                        continue;
                    };
                    let (stand, look, face, side) = behind(m, r, &w.id);
                    if flat(t.pos, stand) <= THERE_M {
                        let wait = between(mix((&w.id, day, w.lifts, "linger")), LINGER_S);
                        w.job = Some(Job::Lingering {
                            mark,
                            key,
                            since: now,
                            until: now + wait,
                            stand,
                            look,
                            face,
                            side,
                        });
                    } else if now - since > GOING_MOST_S {
                        w.job = None;
                        w.next_try = now + RETRY_S;
                        self.left.push(t.who);
                    } else {
                        w.job = Some(Job::Going {
                            mark,
                            key,
                            since,
                            stand,
                            look,
                            face,
                            side,
                        });
                    }
                }
                Some(Job::Lingering {
                    mark,
                    key,
                    since,
                    until,
                    ..
                }) => {
                    let (Some(m), Some(r)) = (mark_of(mark), crowd_of(mark, Some(key))) else {
                        w.job = None;
                        w.next_try = now + RETRY_S;
                        self.left.push(t.who);
                        continue;
                    };
                    let (stand, look, face, side) = behind(m, r, &w.id);
                    if now >= until || (r.stirred && now - since >= LINGER_MIN_S) {
                        self.triggers.push((t.who, "cut_purse"));
                        let right = DVec3::new(-face.z, 0.0, face.x);
                        w.job = Some(Job::Lifting {
                            mark,
                            since: now,
                            cut: false,
                            stand,
                            purse: m.pos + right * (side * PURSE_SIDE_M) - face * PURSE_BACK_M
                                + DVec3::Y * PURSE_H,
                            face,
                            side,
                        });
                    } else {
                        w.job = Some(Job::Lingering {
                            mark,
                            key,
                            since,
                            until,
                            stand,
                            look,
                            face,
                            side,
                        });
                    }
                }
                Some(Job::Lifting {
                    mark,
                    since,
                    cut,
                    stand,
                    purse,
                    face,
                    side,
                }) => {
                    let mut cut = cut;
                    if !cut && now - since >= LIFT_AT_S {
                        cut = true;
                        let stirred = crowd_of(mark, None).is_some_and(|r| r.stirred);
                        let rate = felt_rates[usize::from(stirred)];
                        let m = mark_of(mark);
                        let mid = m.map(|m| m.id.as_str());
                        let felt = mix((&w.id, mid, day, w.lifts, "felt")) % 100 < rate;
                        let coins =
                            1 + (mix((&w.id, mid, day, w.lifts, "coins")) % PURSE_MOST) as u32;
                        w.lifts += 1;
                        w.marks.push(mark);
                        w.haul = coins;
                        self.lifted.push((t.who, mark, coins));
                        events.push(said(
                            "cut_purse",
                            t.who,
                            Some(mark),
                            "purse",
                            f64::from(coins),
                        ));
                        if felt {
                            // A hand at the belt: it claps a hand to where the purse was.
                            self.triggers.push((mark, "pat_purse"));
                        }
                        // Felt, it is a witness whatever it could see; others may see it.
                        let stroller = m.is_some_and(|m| m.stroller);
                        crimes.told.push(Told {
                            culprit: t.who,
                            crime: Crime::Theft,
                            item: "purse".into(),
                            felt: (felt && !stroller).then_some(mark),
                        });
                        // A stroller cries out itself, and the town hears it.
                        if felt
                            && stroller
                            && let Some(m) = m
                        {
                            crimes.raise(t.who, Crime::Theft, t.pos, "", now);
                            if let Some(h) = crimes.hue_mut(t.who) {
                                h.shouts.push((m.pos, now));
                            }
                            self.said.push((m.who, m.pos, BarkLine::HueAndCry));
                            events.push(said("hue", t.who, Some(m.who), "theft", 0.0));
                        }
                        if !felt && !robbed.contains(&mark) {
                            robbed.push(mark);
                        }
                    }
                    if now - since >= LIFT_S {
                        let from = crowd_of(mark, None).map_or(t.pos, |r| r.middle);
                        let to = slip_to(t.pos, from, places, &w.id, day, w.lifts).unwrap_or(t.pos);
                        w.job = Some(Job::Slipping { to, since: now });
                    } else {
                        w.job = Some(Job::Lifting {
                            mark,
                            since,
                            cut,
                            stand,
                            purse,
                            face,
                            side,
                        });
                    }
                }
                Some(Job::Slipping { to, since }) => {
                    if flat(t.pos, to) < 1.5 || now - since > SLIP_MOST_S {
                        w.job = None;
                        w.next_try = now + COOL_S;
                        self.left.push(t.who);
                    }
                }
                Some(Job::Fleeing { .. } | Job::Caught { .. }) => {}
            }
        }
        self.want_purses(now);
    }

    /// The purses shown as wanted: a small leather purse at the mark's belt, then at the
    /// cutpurse's own (the one in its hand between is the animation's).
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let wanted = std::mem::take(&mut self.wanted);
        self.purses.retain(|&(who, e, side)| {
            let keep = wanted.contains(&(who, side));
            if !keep && let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
            keep
        });
        let leather = StandardMaterial::hex(0x5c3a21).with_roughness(0.8);
        for &(who, side) in &wanted {
            if self.purses.iter().any(|p| (p.0, p.2) == (who, side)) {
                continue;
            }
            if commands.get_entity(who).is_err() {
                continue;
            }
            // In the holder's frame (-Z ahead, +X its right).
            let at = match side {
                Some(side) => DVec3::new(side * PURSE_SIDE_M, PURSE_H, PURSE_BACK_M),
                None => DVec3::from_array(BELT_PURSE),
            };
            let e = commands
                .spawn((
                    Transform {
                        translation: at,
                        scale: Vec3::new(1.0, 1.3, 0.75),
                        ..Default::default()
                    },
                    MeshRenderer::new(
                        Shape::Sphere {
                            radius: PURSE_R,
                            segments: 10,
                        },
                        leather,
                    ),
                    ChildOf(who),
                ))
                .id();
            self.purses.push((who, e, side));
        }
        self.wanted = wanted;
    }
}

/// Where to run from those at `from`: of `places` between [`FLEE_M`] off, the one farthest
/// from them for the ground to cover, the way away from them first.
pub fn flee_to(me: DVec3, from: &[DVec3], places: &[DVec3]) -> Option<DVec3> {
    // Hemmed in (a crowd all round): any way not straight through one of them.
    flee_by(me, from, places, true).or_else(|| flee_by(me, from, places, false))
}

fn flee_by(me: DVec3, from: &[DVec3], places: &[DVec3], wary: bool) -> Option<DVec3> {
    let mut away = DVec3::ZERO;
    for f in from {
        let d = (me - *f).with_y(0.0);
        away += d.normalize_or_zero() / d.length().max(1.0);
    }
    // (Caught between them, no way is away.)
    let away = if away.length() < 0.1 {
        DVec3::ZERO
    } else {
        away.normalize()
    };
    places
        .iter()
        .filter_map(|p| {
            let d = flat(me, *p);
            if !(FLEE_M[0]..=FLEE_M[1]).contains(&d) {
                return None;
            }
            let dir = (*p - me).with_y(0.0) / d;
            let theirs = from
                .iter()
                .map(|f| flat(*f, *p))
                .fold(f64::INFINITY, f64::min);
            // Not past one of them, nor near by them.
            let past = from.iter().any(|f| {
                let to = (*f - me).with_y(0.0);
                let along = to.dot(dir);
                let off = (to - dir * along).length();
                along > 0.0
                    && along < d
                    && if wary {
                        off < 2.5 || along > 0.5 * to.length()
                    } else {
                        off < 1.0
                    }
            });
            if past {
                return None;
            }
            let lead = (theirs - d).min(20.0);
            Some((lead + 10.0 * dir.dot(away) + 0.05 * d, *p))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// Somewhere well away from the crowd at `crowd` to stroll off to: one of the nearer
/// places [`SLIP_M`] from it, by the cutpurse's choice.
fn slip_to(me: DVec3, crowd: DVec3, places: &[DVec3], id: &str, day: u64, n: u32) -> Option<DVec3> {
    let mut far: Vec<(f64, DVec3)> = places
        .iter()
        .filter(|p| (SLIP_M[0]..=SLIP_M[1]).contains(&flat(**p, crowd)))
        .map(|p| (flat(*p, me), *p))
        .collect();
    far.sort_by(|a, b| a.0.total_cmp(&b.0));
    far.truncate(3);
    if far.is_empty() {
        return None;
    }
    Some(far[(mix((id, day, n, "slip")) % far.len() as u64) as usize].1)
}

fn poses(anim: Option<&mut AnimationParams>, poses: &[(&str, bool)]) {
    if let Some(an) = anim {
        for &(n, on) in poses {
            let v = if on { 1.0 } else { 0.0 };
            if an.values.get(n).copied().unwrap_or(0.0) != v {
                an.set(n, v);
            }
        }
    }
}

/// Off with the cutpurse's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(anim, &[("pick", false), ("hands_up", false)]);
}

/// What a cutpurse at it wants this step.
pub(crate) fn cutpurse_want(
    c: &Cutpurses,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let job = c.job(a.me)?;
    let (at, run, look, face) = c.goal_of(a.me)?;
    let activity = match job {
        Job::Lingering { .. } => Activity::Onlook,
        Job::Going { .. } | Job::Lifting { .. } | Job::Slipping { .. } => Activity::Prowl,
        Job::Fleeing { hide: true, to, .. } if flat(a.pos, to) < 1.5 => Activity::Hide,
        Job::Fleeing { .. } => Activity::Flee,
        Job::Caught { .. } => Activity::Caught,
    };
    // The purse ahead on its right (+1) or left (-1): the animation's hand reaches to it.
    let pick_side = match job {
        Job::Going { side, .. } | Job::Lingering { side, .. } | Job::Lifting { side, .. } => side,
        _ => 1.0,
    };
    let mut anim = anim;
    if let Some(an) = anim.as_deref_mut()
        && an.values.get("pick_side").copied().unwrap_or(1.0) as f64 != pick_side
    {
        an.set("pick_side", pick_side as f32);
    }
    poses(
        anim,
        &[
            ("pick", matches!(job, Job::Lifting { .. })),
            ("hands_up", matches!(job, Job::Caught { .. })),
        ],
    );
    Some(Want {
        activity,
        at: Some(at),
        facing: face.map(|f| f.as_vec3()),
        look,
        run,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn crowd() -> (Vec<Rapt>, Vec<Mark>) {
        // A show at the origin facing +Z; a ring of five at 2.2 and 3.1 m, facing it.
        let mut marks = Vec::new();
        let mut ring = Vec::new();
        for (k, (d, a)) in [
            (2.2, 0.0),
            (2.2, 0.5),
            (2.2, -0.5),
            (3.1, 0.25),
            (3.1, -0.3),
        ]
        .into_iter()
        .enumerate()
        {
            let (s, c): (f64, f64) = f64::sin_cos(a);
            let pos = DVec3::new(s * d, 0.0, c * d);
            let who = e(10 + k as u32);
            ring.push((who, k == 0));
            marks.push(Mark {
                who,
                id: format!("npc.m{k}"),
                pos,
                facing: (-pos).normalize(),
                show: 1,
                child: k == 0,
                stroller: false,
            });
        }
        (
            vec![Rapt {
                key: 1,
                middle: DVec3::ZERO,
                facing: DVec3::Z,
                crowd: ring,
                played_s: 30.0,
                stirred: false,
            }],
            marks,
        )
    }

    fn places() -> Vec<DVec3> {
        let mut v = Vec::new();
        for i in -6..=6 {
            for j in -6..=6 {
                v.push(DVec3::new(i as f64 * 8.0, 0.0, j as f64 * 8.0));
            }
        }
        v
    }

    #[test]
    fn it_sidles_up_behind_one_at_the_back_lifts_and_strolls_off_unfelt() {
        let mut c = Cutpurses {
            felt_in_100: Some(0),
            ..Default::default()
        };
        let (rapt, marks) = crowd();
        let mut crimes = Crimes::default();
        let (mut robbed, mut stocks, mut ev) = (Vec::new(), Vec::new(), Vec::new());
        let me = e(1);
        let mut pos = DVec3::new(-15.0, 0.0, 12.0);
        let mut now = 0.0;
        let mut seen_behind = None;
        let mut lifted_seen = false;
        while now < 60.0 {
            let thief = Thief {
                who: me,
                pos,
                id: "npc.nip".into(),
                calm: true,
            };
            c.tend(
                &[thief],
                &rapt,
                &marks,
                &[],
                &places(),
                &[],
                &mut crimes,
                &mut robbed,
                &mut stocks,
                1,
                10.5,
                now,
                &mut ev,
            );
            if let Some((at, run, ..)) = c.goal_of(me) {
                assert!(!run, "it never runs unless the hue is up");
                // Walks there at a stroll.
                let d = at - pos;
                pos += d.normalize_or_zero() * d.length().min(1.3 * 0.25);
            }
            if let Some(Job::Lingering { mark, .. }) = c.job(me) {
                seen_behind.get_or_insert(mark);
            }
            // The purse drawn on the mark until the strings are cut, at its belt once tucked.
            match c.job(me) {
                Some(Job::Going { mark, side, .. } | Job::Lingering { mark, side, .. }) => {
                    assert_eq!(c.wanted, vec![(mark, Some(side))]);
                }
                Some(Job::Lifting {
                    mark,
                    since,
                    stand,
                    purse,
                    face,
                    side,
                    ..
                }) => {
                    // Where the animation's hand reaches: ahead of it, to the purse's side.
                    let right = DVec3::new(-face.z, 0.0, face.x);
                    let off = purse - stand;
                    assert!((off.dot(face) - REACH_AHEAD_M).abs() < 1e-6, "{off}");
                    assert!((off.dot(right) - side * REACH_SIDE_M).abs() < 1e-6, "{off}");
                    let t = now - since;
                    let want = if t < LIFT_AT_S {
                        vec![(mark, Some(side))]
                    } else if t >= TUCKED_AT_S {
                        vec![(me, None)]
                    } else {
                        vec![]
                    };
                    assert_eq!(c.wanted, want, "{t} s into the lift");
                    lifted_seen = true;
                }
                Some(Job::Slipping { .. }) => assert_eq!(c.wanted, vec![(me, None)]),
                _ => {}
            }
            now += 0.25;
        }
        assert!(lifted_seen);
        let mark = seen_behind.expect("it got behind someone");
        let m = marks.iter().find(|m| m.who == mark).unwrap();
        // One at the back, a grown one.
        assert!(m.pos.length() > 3.0, "the back row: {}", m.pos);
        assert_ne!(mark, e(10), "never a child");
        let cut = ev
            .iter()
            .find(|x| x.kind == "cut_purse")
            .expect("a purse cut");
        assert_eq!(cut.target, Some(mark));
        assert!(cut.amount >= 1.0);
        assert_eq!(crimes.told.len(), 1);
        assert_eq!(crimes.told[0].felt, None, "unfelt");
        assert_eq!(robbed, vec![mark], "they find out at the hat");
        // Strolled well away from the crowd.
        assert!(pos.length() > SLIP_M[0] - 2.0, "slipped off: {pos}");
        assert!(c.lifted.len() == 1 && c.lifted[0].1 == mark);
    }

    #[test]
    fn felt_it_runs_from_the_hue_and_two_at_its_heels_catch_it_for_the_stocks() {
        let mut c = Cutpurses {
            felt_in_100: Some(100),
            ..Default::default()
        };
        let (rapt, marks) = crowd();
        let mut crimes = Crimes::default();
        let (mut robbed, mut stocks, mut ev) = (Vec::new(), Vec::new(), Vec::new());
        let me = e(1);
        let mut pos = DVec3::new(0.0, 0.0, 6.0);
        let mut now = 0.0;
        let mut ran = false;
        let mut chasers: Vec<Chaser> = Vec::new();
        while now < 120.0 && stocks.is_empty() {
            // The law's part: a felt lift raises the hue at once; two give chase.
            if crimes.told.iter().any(|t| t.felt.is_some()) && crimes.hues.is_empty() {
                crimes.raise(me, Crime::Theft, pos, "", now);
                for k in 0..2 {
                    chasers.push(Chaser {
                        who: e(30 + k),
                        pos: pos + DVec3::new(k as f64 * 2.0 - 1.0, 0.0, -2.5),
                        culprit: me,
                        role: HueRole::Chase,
                    });
                }
            }
            let thief = Thief {
                who: me,
                pos,
                id: "npc.nip".into(),
                calm: true,
            };
            c.tend(
                &[thief],
                &rapt,
                &marks,
                &chasers,
                &places(),
                &[],
                &mut crimes,
                &mut robbed,
                &mut stocks,
                1,
                10.5,
                now,
                &mut ev,
            );
            let speed = |run: bool| if run { 4.0 } else { 1.3 };
            if let Some((at, run, ..)) = c.goal_of(me) {
                ran |= run;
                let d = at - pos;
                pos += d.normalize_or_zero() * d.length().min(speed(run) * 0.25);
            }
            // The chasers run a little faster than it, at its heels.
            for ch in &mut chasers {
                let d = pos - ch.pos;
                if d.length() > 1.8 {
                    ch.pos += d.normalize() * 4.4 * 0.25;
                }
            }
            now += 0.25;
        }
        assert!(ran, "it ran");
        assert!(ev.iter().any(|x| x.kind == "fled"));
        let seized = ev.iter().find(|x| x.kind == "seized").expect("caught");
        assert!(seized.target.is_some_and(|t| t == e(30) || t == e(31)));
        assert!(ev.iter().any(|x| x.kind == "taken"));
        assert_eq!(stocks, vec![(me, "theft".to_string())], "to the stocks");
        assert!(crimes.settled.contains(&me), "the hue is over");
        assert!(robbed.is_empty(), "felt: no surprise at the hat");
        assert!(!c.busy(me));
    }

    #[test]
    fn it_runs_away_from_those_after_it_and_never_past_them() {
        let me = DVec3::ZERO;
        let from = [DVec3::new(-4.0, 0.0, 0.0), DVec3::new(-3.0, 0.0, 2.0)];
        let p = flee_to(me, &from, &places()).expect("somewhere");
        assert!(p.x > 5.0, "away from them: {p}");
        // Hemmed in from the east too: the way out is north or south.
        let from = [DVec3::new(-4.0, 0.0, 0.0), DVec3::new(5.0, 0.0, 0.0)];
        let p = flee_to(me, &from, &places()).expect("somewhere");
        assert!(p.z.abs() > p.x.abs(), "out to the side: {p}");
    }

    #[test]
    fn cutpurses_are_named_by_their_trade() {
        assert!(is_cutpurse("cutpurse"));
        assert!(is_cutpurse("a Pickpocket"));
        assert!(!is_cutpurse("purse maker"));
        assert!(!is_cutpurse("snipe hunter"));
    }
}
