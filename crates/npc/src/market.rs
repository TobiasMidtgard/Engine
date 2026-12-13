//! Market day: stallholders cry their wares, shoppers go from stall to stall, haggle and carry
//! their buys in a basket.
//!
//! Whoever stands at a market stall (a [`SpotKind::Stall`] spot in the market) keeps it and
//! sells what their trade makes: the baker bread, the farmer greens, a fisher with a boat fish
//! ([`ware`]). Now and then, with nobody at the counter, they cry it ("Fresh bread!", story
//! event "cry" with the ware as its item).
//!
//! Everyone else at the market on market day goes shopping: two or three of the stalls, picked
//! by who they are and the day, one after the other. At each they step up to the counter
//! facing the stallholder and haggle, a line each in turn: "How much?", the price, then either
//! "Done!" or "Too dear!" and a better price ("For you, friend...") and "Done!"; now and then
//! "No, thank you" and on to the next. A sale is story event "bought" (the buyer, the seller,
//! the ware and the pennies), with animation triggers `pay` and `hand_over`; from the first sale
//! the buyer carries a basket (param `basket`). One haggles at a counter at a time; the next
//! waits a step back and to the side. Done with their round, they stand about the market for
//! a while, then go round again.
//!
//! [`SpotKind::Stall`]: engine_world::SpotKind::Stall

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3, Vec3};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// Where a shopper stands to haggle: this far out from the stall spot, toward the customers,
/// meters.
pub const FRONT_M: f64 = 1.35;
/// The next in line waits this much further out and to the side, meters.
pub const WAIT_BACK_M: f64 = 1.0;
pub const WAIT_SIDE_M: f64 = 1.3;
/// At its place within this, meters.
pub const THERE_M: f64 = 0.6;
/// Seconds between one haggling line and the next.
pub const STEP_S: f64 = 1.8;
/// Stalls on a shopper's round: one more than the hash of who and the day modulo this.
pub const MOST_STALLS: u64 = 3;
/// Percent of hagglings that go "Too dear!" first.
pub const DEAR_PERCENT: u64 = 35;
/// Percent that end in a sale.
pub const BUY_PERCENT: u64 = 85;
/// A stallholder cries its wares this often with nobody at the counter, seconds.
pub const CRY_S: [f64; 2] = [16.0, 40.0];
/// Looking over the goods at a counter before asking, seconds.
pub const LOOK_S: [f64; 2] = [3.0, 9.0];
/// Done with a round, another after this, seconds (a market morning is many rounds).
pub const AGAIN_S: [f64; 2] = [35.0, 90.0];
/// Gives up waiting for a counter after this, seconds, and goes on to the next.
pub const WAIT_MOST_S: f64 = 45.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// What a stallholder sells, by its trade group ("trade.baker") and whether it has a fishing
/// boat.
pub fn ware(groups: &[String], fisher: bool) -> &'static str {
    if fisher {
        return "fish";
    }
    // A stall's own trade (`ware.fish` for a fishmonger, [`stall_ware`]).
    if let Some(w) = groups.iter().find_map(|g| g.strip_prefix("ware.")) {
        return STALL_WARES
            .iter()
            .map(|&(_, w)| w)
            .find(|&known| known == w)
            .unwrap_or("wares");
    }
    let trade = groups
        .iter()
        .find_map(|g| g.strip_prefix("trade."))
        .unwrap_or("");
    match trade {
        "baker" => "bread",
        "farmer" => "greens",
        "herder" => "cheese",
        "smith" => "nails",
        "innkeeper" => "ale",
        "merchant" => "cloth",
        "crafter" => "pots",
        "homemaker" => "eggs",
        "elder" => "herbs",
        "labourer" => "firewood",
        _ => "wares",
    }
}

/// What a stallholder by trade sells, by words in its role: the fishmonger fish, the butcher
/// meat, the grocer greens, the chandler candles, the mercer cloth, the cheesemonger cheese.
const STALL_WARES: [(&str, &str); 7] = [
    ("fishmonger", "fish"),
    ("butcher", "meat"),
    ("grocer", "greens"),
    ("chandler", "candles"),
    ("mercer", "cloth"),
    ("draper", "cloth"),
    ("cheesemonger", "cheese"),
];

/// What a stallholder whose role is `role` sells, if its role names a stall trade
/// ([`ware`] reads it back from the group `ware.<it>`).
pub fn stall_ware(role: &str) -> Option<&'static str> {
    let role = role.to_lowercase();
    STALL_WARES
        .iter()
        .find(|(word, _)| role.contains(word))
        .map(|&(_, w)| w)
}

/// A stall with someone at it this step.
#[derive(Debug, Clone, PartialEq)]
pub struct Stall {
    /// The stall spot.
    pub spot: Entity,
    pub at: DVec3,
    /// The stallholder's facing (toward the customers).
    pub facing: Vec3,
    pub holder: Entity,
    pub ware: &'static str,
}

impl Stall {
    fn front(&self) -> DVec3 {
        self.at + self.facing.as_dvec3() * FRONT_M
    }
    fn wait(&self, k: usize) -> DVec3 {
        let f = self.facing.as_dvec3();
        let side = DVec3::new(-f.z, 0.0, f.x);
        let s = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
        self.front() + f * WAIT_BACK_M * (1 + k / 2) as f64 + side * WAIT_SIDE_M * s
    }
}

/// Someone at the market on market day without a stall ([`Markets::tend`]).
#[derive(Debug, Clone)]
pub struct Shopper {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Going,
    Waiting { since: f64 },
    Haggle { t0: f64, said: u8 },
}

#[derive(Debug, Clone)]
struct Visit {
    who: Entity,
    id: String,
    /// The stalls on its round (their spots), in order.
    round: Vec<Entity>,
    k: usize,
    stage: Stage,
    haggles: u64,
    basket: bool,
    /// Rounds begun today.
    rounds: u64,
    /// When the last round ended.
    done_at: Option<f64>,
}

/// Market day at every market.
#[derive(Resource, Debug, Default)]
pub struct Markets {
    /// Nobody shops or cries (tests and films that want the market without it).
    pub quiet: bool,
    stalls: Vec<Stall>,
    visits: Vec<Visit>,
    /// When each stall (by spot) next cries.
    next_cry: HashMap<Entity, f64>,
    /// Lines this step: (speaker, at, line).
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    /// What those lines say beyond the line (the ware).
    pub(crate) words: Vec<(Entity, BarkLine, crate::bark::Words)>,
    /// Animation triggers this step: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    /// Whose basket to put down (no longer shopping).
    left: Vec<Entity>,
}

impl Markets {
    /// Shopping on its round (not done).
    pub fn shopping(&self, who: Entity) -> bool {
        self.visits
            .iter()
            .any(|v| v.who == who && v.k < v.round.len())
    }

    /// How far round its stalls a shopper is: (stalls done, stalls on its round, what it is
    /// doing: "going", "waiting", "haggling").
    pub fn round_of(&self, who: Entity) -> Option<(usize, usize, &'static str)> {
        let v = self.visits.iter().find(|v| v.who == who)?;
        let doing = match v.stage {
            Stage::Going => "going",
            Stage::Waiting { .. } => "waiting",
            Stage::Haggle { .. } => "haggling",
        };
        Some((v.k, v.round.len(), doing))
    }

    /// Rounds of the stalls it has begun today.
    pub fn rounds(&self, who: Entity) -> u64 {
        self.visits
            .iter()
            .find(|v| v.who == who)
            .map_or(0, |v| v.rounds)
    }

    /// Haggling at a counter now.
    pub fn haggling(&self, who: Entity) -> bool {
        self.visits
            .iter()
            .any(|v| v.who == who && matches!(v.stage, Stage::Haggle { .. }))
    }

    /// The stalls with someone at them.
    pub fn stalls(&self) -> &[Stall] {
        &self.stalls
    }

    /// Those whose baskets to put down.
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    fn busy(&self, spot: Entity, except: Entity) -> bool {
        self.visits.iter().any(|v| {
            v.who != except
                && v.round.get(v.k) == Some(&spot)
                && matches!(v.stage, Stage::Haggle { .. })
        })
    }

    fn waiting_at(&self, spot: Entity, who: Entity) -> usize {
        self.visits
            .iter()
            .filter(|v| v.round.get(v.k) == Some(&spot) && matches!(v.stage, Stage::Waiting { .. }))
            .position(|v| v.who == who)
            .unwrap_or(0)
    }

    /// The step: who is shopping, haggling lines, sales, cries.
    pub(crate) fn tend(
        &mut self,
        stalls: Vec<Stall>,
        shoppers: &[Shopper],
        now: f64,
        day: u64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        if self.quiet {
            self.left.extend(self.visits.drain(..).map(|v| v.who));
            self.stalls.clear();
            return;
        }
        self.stalls = stalls;
        // Gone home, or called away: off the round, basket down.
        let mut left = Vec::new();
        self.visits.retain(|v| {
            let keep = shoppers.iter().any(|s| s.who == v.who);
            if !keep {
                left.push(v.who);
            }
            keep
        });
        self.left.extend(left);
        // New shoppers, and those whose rest is over: a round of stalls (not their own).
        for s in shoppers {
            let had = self.visits.iter().position(|v| v.who == s.who);
            let again = had.is_some_and(|i| {
                let v = &self.visits[i];
                v.done_at.is_some_and(|t| {
                    now - t >= between(mix((&v.id, day, v.rounds, "again")), AGAIN_S)
                })
            });
            if (had.is_some() && !again) || self.stalls.is_empty() {
                continue;
            }
            let rounds = had.map_or(0, |i| self.visits[i].rounds) + 1;
            let mut round: Vec<(u64, Entity)> = self
                .stalls
                .iter()
                .filter(|t| t.holder != s.who)
                .map(|t| {
                    let h = mix((&s.id, day, rounds, t.at.x.to_bits(), t.at.z.to_bits()));
                    (h, t.spot)
                })
                .collect();
            round.sort();
            let n = 1 + (mix((&s.id, day, rounds, "stalls")) % MOST_STALLS) as usize;
            let round = round.into_iter().take(n).map(|r| r.1).collect();
            match had {
                Some(i) => {
                    let v = &mut self.visits[i];
                    v.round = round;
                    v.k = 0;
                    v.stage = Stage::Going;
                    v.rounds = rounds;
                    v.done_at = None;
                }
                None => self.visits.push(Visit {
                    who: s.who,
                    id: s.id.clone(),
                    round,
                    k: 0,
                    stage: Stage::Going,
                    haggles: 0,
                    basket: false,
                    rounds,
                    done_at: None,
                }),
            }
        }
        for i in 0..self.visits.len() {
            let v = self.visits[i].clone();
            let Some(&spot) = v.round.get(v.k) else {
                continue;
            };
            let Some(stall) = self.stalls.iter().find(|t| t.spot == spot).cloned() else {
                // Nobody at that stall now: on to the next.
                self.next(i, now);
                continue;
            };
            let pos = shoppers
                .iter()
                .find(|s| s.who == v.who)
                .map_or(DVec3::NAN, |s| s.pos);
            match v.stage {
                Stage::Going => {
                    let busy = self.busy(spot, v.who);
                    if !busy && flat(pos, stall.front()) < THERE_M {
                        // A look over the goods first.
                        let h = mix((&v.id, day, v.haggles, "look"));
                        self.visits[i].stage = Stage::Haggle {
                            t0: now + between(h, LOOK_S),
                            said: 0,
                        };
                        self.visits[i].haggles += 1;
                    } else if busy && flat(pos, stall.front()) < 3.0 {
                        self.visits[i].stage = Stage::Waiting { since: now };
                    }
                }
                Stage::Waiting { since } => {
                    if !self.busy(spot, v.who) {
                        self.visits[i].stage = Stage::Going;
                    } else if now - since > WAIT_MOST_S {
                        self.next(i, now);
                    }
                }
                Stage::Haggle { t0, said } => {
                    let h = mix((&v.id, day, v.haggles, "haggle"));
                    let dear = h % 100 < DEAR_PERCENT;
                    let buys = (h / 100) % 100 < BUY_PERCENT;
                    if now < t0 {
                        continue;
                    }
                    let step = ((now - t0) / STEP_S) as u8;
                    if step < said {
                        continue;
                    }
                    let mut end = false;
                    match said {
                        0 => self.said.push((v.who, pos, BarkLine::HowMuch)),
                        1 => {
                            self.said.push((stall.holder, stall.at, BarkLine::Price));
                            self.words.push((
                                stall.holder,
                                BarkLine::Price,
                                crate::bark::Words::Ware(stall.ware),
                            ));
                        }
                        2 if dear => self.said.push((v.who, pos, BarkLine::TooDear)),
                        2 if buys => {
                            self.sell(i, &stall, pos, day, events);
                            end = true;
                        }
                        2 => {
                            self.said.push((v.who, pos, BarkLine::NoThanks));
                            end = true;
                        }
                        3 => self.said.push((stall.holder, stall.at, BarkLine::ForYou)),
                        _ => {
                            self.sell(i, &stall, pos, day, events);
                            end = true;
                        }
                    }
                    if end {
                        self.next(i, now);
                    } else {
                        self.visits[i].stage = Stage::Haggle { t0, said: said + 1 };
                    }
                }
            }
        }
        // Cries, from counters with nobody at them.
        let quiet_ones: Vec<Stall> = self
            .stalls
            .iter()
            .filter(|t| {
                !self.visits.iter().any(|v| {
                    v.round.get(v.k) == Some(&t.spot) && matches!(v.stage, Stage::Haggle { .. })
                })
            })
            .cloned()
            .collect();
        for t in quiet_ones {
            let h = mix((t.at.x.to_bits(), t.at.z.to_bits(), day, (now / 7.0) as u64));
            let next = *self
                .next_cry
                .entry(t.spot)
                .or_insert_with(|| now + between(h, [2.0, CRY_S[1]]));
            if now >= next {
                self.said.push((t.holder, t.at, BarkLine::Wares));
                self.words
                    .push((t.holder, BarkLine::Wares, crate::bark::Words::Ware(t.ware)));
                events.push(StoryEvent {
                    kind: "cry".into(),
                    actor: Some(t.holder),
                    item: t.ware.into(),
                    place: "market".into(),
                    ..Default::default()
                });
                self.next_cry.insert(t.spot, now + between(h, CRY_S));
            }
        }
        let held: Vec<Entity> = self.stalls.iter().map(|t| t.spot).collect();
        self.next_cry.retain(|s, _| held.contains(s));
    }

    fn sell(
        &mut self,
        i: usize,
        stall: &Stall,
        pos: DVec3,
        day: u64,
        events: &mut Vec<StoryEvent>,
    ) {
        let v = &mut self.visits[i];
        self.said.push((v.who, pos, BarkLine::Done));
        let price = 1 + mix((&v.id, day, v.haggles, "price")) % 6;
        events.push(StoryEvent {
            kind: "bought".into(),
            actor: Some(v.who),
            target: Some(stall.holder),
            item: stall.ware.into(),
            place: "market".into(),
            amount: price as f64,
        });
        self.triggers.push((v.who, "pay"));
        self.triggers.push((stall.holder, "hand_over"));
        v.basket = true;
    }

    fn next(&mut self, i: usize, now: f64) {
        let v = &mut self.visits[i];
        v.k += 1;
        v.stage = Stage::Going;
        if v.k >= v.round.len() {
            v.done_at = Some(now);
        }
    }
}

/// Where a shopper on its round goes this step, and its basket.
pub(crate) fn market_want(
    m: &mut Markets,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let v = m.visits.iter().find(|v| v.who == a.me)?;
    if let Some(an) = anim {
        let b = if v.basket { 1.0 } else { 0.0 };
        if an.values.get("basket").copied().unwrap_or(0.0) != b {
            an.set("basket", b);
        }
    }
    let spot = *v.round.get(v.k)?;
    let stall = m.stalls.iter().find(|t| t.spot == spot)?;
    let at = match v.stage {
        Stage::Waiting { .. } => stall.wait(m.waiting_at(spot, a.me)),
        _ => stall.front(),
    };
    let face = DVec3::new(stall.at.x - at.x, 0.0, stall.at.z - at.z);
    Some(Want {
        activity: Activity::Shop,
        at: Some(at),
        facing: Some(face.normalize_or_zero().as_vec3()),
        look: Some(stall.at + DVec3::Y * 1.55),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trades_sell_what_they_make() {
        assert_eq!(ware(&["trade.baker".into()], false), "bread");
        assert_eq!(ware(&["trade.homemaker".into()], true), "fish");
        assert_eq!(ware(&[], false), "wares");
        // A stall trade sells its own ware, not the merchants' cloth.
        assert_eq!(stall_ware("Fishmonger"), Some("fish"));
        assert_eq!(stall_ware("butcher"), Some("meat"));
        assert_eq!(stall_ware("smith"), None);
        let butcher = ["trade.merchant".into(), "ware.meat".into()];
        assert_eq!(ware(&butcher, false), "meat");
    }
}
