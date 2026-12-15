//! The town's dog: a dog that belongs to the inn (or to a household) and has the run of the
//! streets. It lies by its door most of the day; now and then it gets up and goes its rounds:
//! it sits at a food stall and begs (the fishmonger, the cheesemaker or the baker tosses it a
//! scrap about half the time), trots after the children at their games, goes up to someone
//! standing about to have its head patted, or ambles from corner to corner with its nose down.
//! At night it lies at its door. When the hue and cry goes up, it runs after the culprit with
//! the crowd and stands off it, barking, until it is taken.
//!
//! Field studies of free-ranging town dogs (Bhadra and colleagues in West Bengal, from 2014)
//! find them resting through most of the day, active round dawn and dusk, foraging mostly where
//! people sell and eat food, and begging by coming close, sitting and gazing up; most people
//! give nothing, some throw a scrap, and dogs go back to those who do.
//!
//! The dog is an [`Animal`](crate::wildlife::Animal) of [`Species::Dog`](crate::Species) with a
//! [`TownDog`]; the town's goings-on reach it through [`TownCues`], which the townsfolk's day
//! ([`crate::days`]) writes each step. What it does it decides in [`step`]: a
//! [`raid::Order`](crate::raid::Order) for its body, plus a cue for the person it begs from or
//! greets (triggers `toss_scrap`, `pat_dog`) and a story event (`toss_scrap`, `pat_dog`,
//! `dog_bays`). Its own triggers: `beg`, `catch`, `wag`, `play_bow`, `sniff`, `bark`.

use engine_core::prelude::*;

use crate::raid::Order;
use crate::wildlife::AnimalState;

/// A food stall the dog may beg at: who keeps it, where they stand, which way they face (out
/// over the counter) and what they sell.
#[derive(Debug, Clone, PartialEq)]
pub struct FoodCue {
    pub holder: Entity,
    pub at: DVec3,
    pub facing: Vec3,
    pub ware: &'static str,
}

/// What is going on in town for its dog, written by the townsfolk's day each step.
#[derive(Resource, Debug, Clone, Default)]
pub struct TownCues {
    /// No dog goes its rounds (tests about other things).
    pub quiet: bool,
    /// The hour of the day.
    pub hour: f32,
    /// Raining: the dog keeps to its door.
    pub raining: bool,
    /// Food stalls kept this step.
    pub food: Vec<FoodCue>,
    /// Children at play (who, where).
    pub kids: Vec<(Entity, DVec3)>,
    /// Grown-ups standing about out of doors (who, where, facing).
    pub idle: Vec<(Entity, DVec3, Vec3)>,
    /// Hue and cry up: the culprit, where last seen, and whether it is taken.
    pub hues: Vec<(Entity, DVec3, bool)>,
    /// Places out of doors to amble to (corners, lamps, doorsteps, the pitches).
    pub haunts: Vec<DVec3>,
    /// Guts thrown down at a landing this while ([`crate::catch`]): the gulls come down to
    /// them.
    pub scraps: Vec<DVec3>,
    /// One in this many hundred begged from gives (tests and films; [`GIVE_IN_100`] if not).
    pub give_in_100: Option<f64>,
}

/// What the dog is about.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum DogJob {
    /// Lying at its door.
    #[default]
    Lie,
    /// Going back to its door.
    Home,
    /// Ambling, nose down, to somewhere.
    Sniff { to: DVec3 },
    /// Sitting at a stall, begging; `asking` once it sits there.
    Beg {
        holder: Entity,
        at: DVec3,
        asking: Option<f64>,
    },
    /// Eating a scrap (caught at the time given).
    Eat { caught: f64 },
    /// Trotting after a child at play.
    Follow { child: Entity },
    /// Gone up to someone standing about; `there` once beside them.
    Greet { who: Entity, there: Option<f64> },
    /// Barking at a culprit with the hue and cry.
    Bay { culprit: Entity },
}

/// A dog with the run of a town.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct TownDog {
    /// Where it lies (beside its door) and which way it faces there.
    pub rest: DVec3,
    pub facing: Vec3,
    /// Its people (the innkeeper): it greets them first.
    pub owner: Option<Entity>,
    pub job: DogJob,
    /// When the job began, and when it ends (lying, ambling, following).
    pub since: f64,
    pub until: f64,
    /// Its own stream of rolls (never the entity's id).
    pub seed: u64,
    /// Rounds gone (salts its rolls).
    pub rounds: u32,
    /// Who it begged from or greeted lately, and when (it lets them be a while).
    lately: Vec<(Entity, f64)>,
    /// Culprits it has barked at (each told once).
    bayed: Vec<Entity>,
    next_cue: f64,
    /// Whom it is after went out of the town's news this long ago, and where it was last
    /// (the news can miss someone for a step or two).
    lost: Option<f64>,
    last_at: DVec3,
    pub scraps: u32,
    pub pats: u32,
    pub barks: u32,
}

impl TownDog {
    pub fn new(rest: DVec3, facing: Vec3, owner: Option<Entity>, seed: u64) -> Self {
        Self {
            rest,
            facing,
            owner,
            job: DogJob::Lie,
            since: 0.0,
            until: 0.0,
            seed,
            rounds: 0,
            lately: Vec::new(),
            bayed: Vec::new(),
            next_cue: 0.0,
            lost: None,
            last_at: DVec3::ZERO,
            scraps: 0,
            pats: 0,
            barks: 0,
        }
    }

    fn set(&mut self, job: DogJob, now: f64, lasts: f64) {
        self.job = job;
        self.since = now;
        self.until = now + lasts;
        self.next_cue = now;
        self.lost = None;
    }

    /// Where whom it is after is, `found` this step: else where it was last seen, for a
    /// moment ([`LOST_S`]).
    fn track(&mut self, found: Option<DVec3>, now: f64) -> Option<DVec3> {
        match found {
            Some(at) => {
                self.lost = None;
                self.last_at = at;
                Some(at)
            }
            None => {
                let since = *self.lost.get_or_insert(now);
                (now - since < LOST_S).then_some(self.last_at)
            }
        }
    }

    /// A 0..1 roll for this round.
    fn roll(&self, salt: u64) -> f64 {
        let h = hash_u64(self.seed ^ (self.rounds as u64).wrapping_mul(0x9e37_79b9) ^ salt);
        (h >> 11) as f64 / (1u64 << 53) as f64
    }

    fn lately(&self, who: Entity, now: f64) -> bool {
        self.lately
            .iter()
            .any(|&(e, at)| e == who && now - at < LET_BE_S)
    }
}

/// What came of a step besides its body's order: a cue for a person and a story event.
#[derive(Debug, Clone, Default)]
pub struct DogStep {
    pub order: Order,
    /// A trigger for someone else's body (the stallholder's toss, a pat).
    pub person: Option<(Entity, &'static str)>,
    /// A story event: kind, actor, item.
    pub event: Option<(&'static str, Option<Entity>, &'static str)>,
}

/// Lying at its door between rounds, seconds (by day).
pub const LIE_S: [f64; 2] = [70.0, 200.0];
/// Out of doors from this hour to that; it lies at its door the rest of the night.
pub const ABOUT_H: [f32; 2] = [6.0, 21.0];
/// It lets someone it begged from or greeted be this long, seconds.
pub const LET_BE_S: f64 = 420.0;
/// Begging: it sits this long (s) before the stallholder gives in or it gives up; one in this
/// many hundred is tossed a scrap.
pub const ASK_S: [f64; 2] = [6.0, 13.0];
pub const GIVE_IN_100: f64 = 50.0;
/// It sits this far out from the stallholder (m), facing them across the counter: the
/// animation's toss lands a scrap 1.6 m ahead of the tosser, in the jaws of a dog sat here.
pub const BEG_OUT_M: f64 = 2.1;
pub const BEG_SIDE_M: f64 = 0.0;
/// The scrap lands in its jaws this long after the toss (s); it eats it this long.
pub const CATCH_S: f64 = 0.6;
pub const EAT_S: f64 = 5.0;
/// It follows a child this long (s), this far behind (m).
pub const FOLLOW_S: [f64; 2] = [35.0, 75.0];
pub const FOLLOW_M: f64 = 2.2;
/// It stands this far before someone it greets (m; the animation's squatting pat reaches its
/// head there), is patted after this long there (s), wags this long into the pat (s), and
/// stays this long (s).
pub const GREET_M: f64 = 1.3;
pub const PAT_AFTER_S: f64 = 1.2;
pub const WAG_AT_PAT_S: f64 = 0.7;
pub const GREET_S: f64 = 6.0;
/// It hears the hue and cry this far (m), stands off the culprit this far (m), barks this
/// often (s) and its barking carries this far (m); after the culprit is taken it keeps on this
/// long (s).
pub const HUE_M: f64 = 45.0;
pub const BAY_OFF_M: f64 = 2.4;
pub const BAY_S: f64 = 0.6;
pub const BAY_HEARD_M: f32 = 60.0;
pub const BAY_AFTER_S: f64 = 4.0;
/// Whom it is after may be out of the town's news this long (s) before it gives them up.
pub const LOST_S: f64 = 3.0;
/// Gives up getting anywhere after this long (s).
pub const GOING_MOST_S: f64 = 45.0;
/// Its paces (fractions of a run): an amble, a trot.
pub const AMBLE: f32 = 0.3;
pub const TROT: f32 = 0.5;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// How much a dog wants what a stall sells (0: nothing for a dog).
pub fn smell(ware: &str) -> f64 {
    match ware {
        "fish" | "meat" => 3.0,
        "cheese" | "eggs" => 2.0,
        "bread" => 1.5,
        "pies" => 2.5,
        _ => 0.0,
    }
}

/// Where it sits to beg at a stall.
fn beg_place(f: &FoodCue, k: u32) -> DVec3 {
    let out = f.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z);
    let side = DVec3::new(-out.z, 0.0, out.x) * if k.is_multiple_of(2) { 1.0 } else { -1.0 };
    f.at + out * BEG_OUT_M + side * BEG_SIDE_M
}

/// What the town dog `d` at `pos` does this step (`now`: its own clock, seconds).
pub fn step(d: &mut TownDog, pos: DVec3, now: f64, cues: &TownCues) -> DogStep {
    let mut s = DogStep {
        order: Order {
            pace: TROT,
            ..Default::default()
        },
        ..Default::default()
    };
    d.lately.retain(|&(_, at)| now - at < LET_BE_S);
    // The hue and cry, over everything: after the nearest culprit it hears of.
    let hue = cues
        .hues
        .iter()
        .filter(|h| {
            flat(h.1, pos) < HUE_M || matches!(d.job, DogJob::Bay { culprit } if culprit == h.0)
        })
        .min_by(|a, b| flat(a.1, pos).total_cmp(&flat(b.1, pos)))
        .copied();
    if let Some((culprit, at, taken)) = hue {
        if !matches!(d.job, DogJob::Bay { culprit: c } if c == culprit) {
            d.set(DogJob::Bay { culprit }, now, f64::INFINITY);
        }
        if taken && d.until.is_infinite() {
            d.until = now + BAY_AFTER_S;
        }
        let gap = flat(at, pos);
        s.order.look = Some(at);
        s.order.state = Some(AnimalState::Chase);
        if gap > BAY_OFF_M + 0.6 {
            let toward = (at - pos).with_y(0.0).normalize_or_zero();
            s.order.to = Some(at - toward * BAY_OFF_M);
            s.order.sprint = gap > 6.0;
            s.order.pace = 1.0;
            s.order.direct = gap < 5.0;
        } else {
            s.order.state = Some(AnimalState::Alert);
        }
        if gap < 15.0 && now >= d.next_cue {
            d.next_cue = now + BAY_S;
            d.barks += 1;
            s.order.noise = Some(BAY_HEARD_M);
            s.order.trigger = Some("bark");
            if !d.bayed.contains(&culprit) {
                d.bayed.push(culprit);
                s.event = Some(("dog_bays", Some(culprit), "hue"));
            }
        }
        if now < d.until {
            return s;
        }
        d.set(DogJob::Home, now, GOING_MOST_S);
    } else if matches!(d.job, DogJob::Bay { .. }) {
        d.set(DogJob::Home, now, GOING_MOST_S);
    }
    let about = !cues.raining && (ABOUT_H[0]..ABOUT_H[1]).contains(&cues.hour);
    match d.job {
        DogJob::Lie | DogJob::Bay { .. } => {
            let home_gap = flat(d.rest, pos);
            if home_gap > 1.0 {
                d.set(DogJob::Home, now, GOING_MOST_S);
                return step(d, pos, now, cues);
            }
            s.order.state = Some(AnimalState::Rest);
            s.order.look = Some(pos + d.facing.as_dvec3());
            if about && now >= d.until {
                pick_round(d, pos, now, cues);
                if d.job != DogJob::Lie {
                    return step(d, pos, now, cues);
                }
            }
        }
        DogJob::Home => {
            if flat(d.rest, pos) < 0.6 || now >= d.until {
                let lie = LIE_S[0] + (LIE_S[1] - LIE_S[0]) * d.roll(1);
                d.rounds += 1;
                d.set(DogJob::Lie, now, lie);
                s.order.state = Some(AnimalState::Rest);
                return s;
            }
            s.order.to = Some(d.rest);
            s.order.pace = AMBLE;
            s.order.state = Some(AnimalState::Wander);
        }
        DogJob::Sniff { to } => {
            if flat(to, pos) < 1.0 || now >= d.until || !about {
                d.set(DogJob::Home, now, GOING_MOST_S);
                return step(d, pos, now, cues);
            }
            s.order.to = Some(to);
            s.order.pace = AMBLE;
            s.order.state = Some(AnimalState::Wander);
            if now >= d.next_cue {
                d.next_cue = now + 6.0 + 5.0 * d.roll(now as u64);
                s.order.trigger = Some("sniff");
            }
        }
        DogJob::Beg { holder, at, asking } => {
            let stall = cues.food.iter().find(|f| f.holder == holder).cloned();
            let Some(counter) = d.track(stall.as_ref().map(|f| f.at), now) else {
                d.set(DogJob::Home, now, GOING_MOST_S);
                return step(d, pos, now, cues);
            };
            let ware = stall.as_ref().map_or("wares", |f| f.ware);
            s.order.look = Some(counter + DVec3::Y);
            match asking {
                None => {
                    if flat(at, pos) < 0.45 {
                        d.job = DogJob::Beg {
                            holder,
                            at,
                            asking: Some(now),
                        };
                        d.until = now + ASK_S[0] + (ASK_S[1] - ASK_S[0]) * d.roll(2);
                        d.next_cue = now;
                    } else if now - d.since > GOING_MOST_S {
                        d.set(DogJob::Home, now, GOING_MOST_S);
                        return step(d, pos, now, cues);
                    } else {
                        s.order.to = Some(at);
                        s.order.state = Some(AnimalState::Wander);
                        return s;
                    }
                    s.order.state = Some(AnimalState::Alert);
                }
                Some(_) => {
                    s.order.state = Some(AnimalState::Alert);
                    if now >= d.until {
                        d.lately.push((holder, now));
                        if d.roll(3) * 100.0 < cues.give_in_100.unwrap_or(GIVE_IN_100) {
                            d.scraps += 1;
                            s.person = Some((holder, "toss_scrap"));
                            s.event = Some(("toss_scrap", Some(holder), ware));
                            d.set(
                                DogJob::Eat {
                                    caught: now + CATCH_S,
                                },
                                now,
                                CATCH_S + EAT_S,
                            );
                        } else {
                            d.set(DogJob::Home, now, GOING_MOST_S);
                        }
                        return s;
                    }
                    if now >= d.next_cue {
                        d.next_cue = now + 4.0;
                        s.order.trigger = Some("beg");
                    }
                }
            }
        }
        DogJob::Eat { caught } => {
            s.order.state = Some(if now < caught {
                AnimalState::Alert
            } else {
                AnimalState::Feed
            });
            if now >= caught && d.next_cue <= caught {
                d.next_cue = f64::INFINITY;
                s.order.trigger = Some("catch");
            }
            if now >= d.until {
                d.set(DogJob::Home, now, GOING_MOST_S);
            }
        }
        DogJob::Follow { child } => {
            let found = cues.kids.iter().find(|k| k.0 == child).map(|k| k.1);
            let Some(at) = d.track(found, now) else {
                d.set(DogJob::Home, now, GOING_MOST_S);
                return step(d, pos, now, cues);
            };
            if now >= d.until || !about {
                d.set(DogJob::Home, now, GOING_MOST_S);
                return step(d, pos, now, cues);
            }
            let gap = flat(at, pos);
            s.order.look = Some(at);
            if gap > FOLLOW_M + 0.5 {
                let toward = (at - pos).with_y(0.0).normalize_or_zero();
                s.order.to = Some(at - toward * FOLLOW_M);
                s.order.pace = if gap > 6.0 { 1.0 } else { 0.7 };
                s.order.state = Some(AnimalState::Wander);
            } else {
                s.order.state = Some(AnimalState::Alert);
                if now >= d.next_cue {
                    d.next_cue = now + 7.0 + 8.0 * d.roll(now as u64 ^ 5);
                    // (No noise for the townsfolk to go and look for: it is only a dog.)
                    s.order.trigger = Some("play_bow");
                }
            }
        }
        DogJob::Greet { who, there } => {
            let found = cues
                .idle
                .iter()
                .find(|p| p.0 == who)
                .map(|p| p.1 + p.2.as_dvec3().with_y(0.0).normalize_or(DVec3::Z) * GREET_M);
            let Some(spot) = d.track(found, now) else {
                d.set(DogJob::Home, now, GOING_MOST_S);
                return step(d, pos, now, cues);
            };
            let at = spot;
            s.order.look = Some(at + DVec3::Y);
            match there {
                None => {
                    if flat(spot, pos) < 0.4 {
                        d.job = DogJob::Greet {
                            who,
                            there: Some(now),
                        };
                        d.until = now + GREET_S;
                        d.next_cue = now + PAT_AFTER_S;
                        s.order.trigger = Some("wag");
                        s.order.state = Some(AnimalState::Alert);
                    } else if now - d.since > GOING_MOST_S {
                        d.set(DogJob::Home, now, GOING_MOST_S);
                    } else {
                        s.order.to = Some(spot);
                        s.order.state = Some(AnimalState::Wander);
                    }
                }
                Some(t) => {
                    s.order.state = Some(AnimalState::Alert);
                    if now >= d.next_cue && d.next_cue <= t + PAT_AFTER_S {
                        // The pat, and a wag as the hand comes down on its head.
                        d.next_cue = now + WAG_AT_PAT_S;
                        d.pats += 1;
                        d.lately.push((who, now));
                        s.person = Some((who, "pat_dog"));
                        s.event = Some(("pat_dog", Some(who), ""));
                    } else if now >= d.next_cue {
                        d.next_cue = f64::INFINITY;
                        s.order.trigger = Some("wag");
                    }
                    if now >= d.until {
                        d.set(DogJob::Home, now, GOING_MOST_S);
                    }
                }
            }
        }
    }
    s
}

/// Up from lying: what it goes to do (or lies on a while if nothing calls).
fn pick_round(d: &mut TownDog, pos: DVec3, now: f64, cues: &TownCues) {
    d.rounds += 1;
    let food = cues
        .food
        .iter()
        .filter(|f| smell(f.ware) > 0.0 && !d.lately(f.holder, now))
        .max_by(|a, b| {
            let w = |f: &FoodCue| smell(f.ware) / (8.0 + flat(f.at, pos));
            w(a).total_cmp(&w(b))
        })
        .cloned();
    let kid = cues
        .kids
        .iter()
        .min_by(|a, b| flat(a.1, pos).total_cmp(&flat(b.1, pos)))
        .copied();
    // Its own people first, else whoever stands nearest.
    let person = cues
        .idle
        .iter()
        .filter(|p| !d.lately(p.0, now) && flat(p.1, pos) < 30.0)
        .min_by(|a, b| {
            let w = |p: &(Entity, DVec3, Vec3)| {
                flat(p.1, pos) - if Some(p.0) == d.owner { 20.0 } else { 0.0 }
            };
            w(a).total_cmp(&w(b))
        })
        .copied();
    let haunt = (!cues.haunts.is_empty()).then(|| {
        let k = (d.roll(11) * cues.haunts.len() as f64) as usize;
        cues.haunts[k.min(cues.haunts.len() - 1)]
    });
    let weights = [
        food.as_ref().map_or(0.0, |_| 0.45),
        kid.map_or(0.0, |_| 0.25),
        person.map_or(0.0, |_| 0.2),
        haunt.map_or(0.0, |_| 0.25),
    ];
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        d.until = now + LIE_S[0];
        return;
    }
    let mut r = d.roll(7) * total;
    let mut pick = 3;
    for (k, w) in weights.iter().enumerate() {
        if r < *w {
            pick = k;
            break;
        }
        r -= w;
    }
    match pick {
        0 => {
            let f = food.expect("weighed");
            let at = beg_place(&f, d.rounds);
            d.set(
                DogJob::Beg {
                    holder: f.holder,
                    at,
                    asking: None,
                },
                now,
                GOING_MOST_S,
            );
        }
        1 => {
            let (child, _) = kid.expect("weighed");
            let lasts = FOLLOW_S[0] + (FOLLOW_S[1] - FOLLOW_S[0]) * d.roll(8);
            d.set(DogJob::Follow { child }, now, lasts);
        }
        2 => {
            let (who, ..) = person.expect("weighed");
            d.set(DogJob::Greet { who, there: None }, now, GOING_MOST_S);
        }
        _ => {
            let to = haunt.expect("weighed");
            d.set(DogJob::Sniff { to }, now, GOING_MOST_S);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(k: u32) -> Entity {
        Entity::from_raw_u32(k).unwrap()
    }

    fn cues() -> TownCues {
        TownCues {
            hour: 11.0,
            ..Default::default()
        }
    }

    #[test]
    fn it_lies_at_its_door_at_night_and_in_the_rain() {
        let mut d = TownDog::new(DVec3::ZERO, Vec3::Z, None, 3);
        let mut c = cues();
        c.haunts = vec![DVec3::new(10.0, 0.0, 0.0)];
        c.hour = 23.0;
        for k in 0..400 {
            let s = step(&mut d, DVec3::ZERO, k as f64, &c);
            assert_eq!(s.order.state, Some(AnimalState::Rest));
        }
        c.hour = 11.0;
        c.raining = true;
        for k in 400..800 {
            step(&mut d, DVec3::ZERO, k as f64, &c);
        }
        assert_eq!(d.job, DogJob::Lie);
    }

    #[test]
    fn a_stallholder_it_begs_from_tosses_a_scrap_about_half_the_time() {
        let (mut given, mut asked) = (0, 0);
        for seed in 0..200u64 {
            let mut d = TownDog::new(DVec3::ZERO, Vec3::Z, None, seed);
            let mut c = cues();
            c.food = vec![FoodCue {
                holder: e(9),
                at: DVec3::new(6.0, 0.0, 0.0),
                facing: Vec3::NEG_X,
                ware: "fish",
            }];
            d.until = 0.0;
            let mut pos = DVec3::ZERO;
            for k in 0..(60 * 30) {
                let now = k as f64 / 30.0;
                let s = step(&mut d, pos, now, &c);
                if let Some(to) = s.order.to {
                    // A quick stand-in for its walk.
                    let d = to - pos;
                    if d.length() > 0.05 {
                        pos += d.normalize() * d.length().min(0.1);
                    }
                }
                if let Some((who, cue)) = s.person {
                    assert_eq!((who, cue), (e(9), "toss_scrap"));
                    given += 1;
                }
                if matches!(
                    d.job,
                    DogJob::Beg {
                        asking: Some(_),
                        ..
                    }
                ) && k % 30 == 0
                {
                    // Sits out over the counter, facing where the stallholder stands, where a
                    // tossed scrap comes down.
                    let gap = flat(pos, DVec3::new(6.0, 0.0, 0.0));
                    assert!((gap - BEG_OUT_M).abs() < 0.45, "sat {gap} m off");
                }
            }
            asked += usize::from(d.lately.iter().any(|l| l.0 == e(9)));
        }
        assert!(asked > 150, "begged {asked} of 200 times");
        let share = given as f64 / asked as f64;
        assert!((0.35..0.65).contains(&share), "given {given} of {asked}");
    }

    #[test]
    fn it_runs_barking_at_a_culprit_with_the_hue_and_stops_once_taken() {
        let mut d = TownDog::new(DVec3::ZERO, Vec3::Z, None, 1);
        let mut c = cues();
        c.hues = vec![(e(4), DVec3::new(20.0, 0.0, 0.0), false)];
        let s = step(&mut d, DVec3::ZERO, 0.0, &c);
        assert!(matches!(d.job, DogJob::Bay { .. }));
        assert!(s.order.sprint && s.order.to.is_some_and(|t| t.x > 15.0));
        let s = step(&mut d, DVec3::new(18.0, 0.0, 0.0), 1.0, &c);
        assert_eq!(s.order.trigger, Some("bark"));
        assert_eq!(s.event.map(|e| e.0), Some("dog_bays"));
        // Told once only.
        let s = step(&mut d, DVec3::new(18.0, 0.0, 0.0), 2.0, &c);
        assert!(s.event.is_none());
        c.hues[0].2 = true;
        step(&mut d, DVec3::new(18.0, 0.0, 0.0), 3.0, &c);
        step(
            &mut d,
            DVec3::new(18.0, 0.0, 0.0),
            3.0 + BAY_AFTER_S + 0.1,
            &c,
        );
        assert_eq!(d.job, DogJob::Home);
    }
}
