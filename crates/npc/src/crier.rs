//! The town crier: three times a day the crier rings a handbell at the market cross (or the
//! square, the green, the church door), the town gathers round, and the day's news is cried.
//!
//! * **Who and where.** A resident of the trade `crier` ("trade.crier", given to anyone whose
//!   role names a crier: "Town crier"), else, in a town with a
//!   market cross, a guard who is free (the bellman's duty fell to the watch in many towns; a
//!   town with no cross and no crier keeps its watch on the posts). The place is a spot the game marks
//!   `cross` (a [`UseSpot`] of kind `Other("cross")`, its facing the way the crier faces), else
//!   before the market's stalls, else the green, else the church door, else the inn's door.
//! * **When.** At [`CRY_H`] (morning, noon and the end of the working day), within [`LATE_H`]
//!   of the hour, dry and in daylight; each once a day.
//! * **The cry.** The crier walks there, rings the bell ([`RING_S`]; param `bell`, a noise
//!   heard [`BELL_M`] off), calls "Oyez! Oyez! Oyez!" ([`BarkLine::Oyez`]), unrolls the paper
//!   (trigger `unroll`, param `read`) and reads each piece of news ([`ITEM_S`] each,
//!   [`BarkLine::Proclaim`], story event `proclaim`), then "God save the King!"
//!   ([`BarkLine::GodSaveTheKing`]), rolls it up (trigger `roll_up`) and goes back to the day.
//! * **The news.** What the town has seen in the last [`KEEP_H`] game hours, newest first, at
//!   most [`ITEMS_MOST`], none cried more than [`TOLD_MOST`] times: a burial (`buried`), a
//!   wedding (`wedded`), one put in the stocks (`stocks`), a theft (`crime`), one wanted
//!   (`wanted`), wolves on the road (`wolves_gone`); then a market tomorrow, or the rest day.
//!   With nothing to tell: "All's well". Each `proclaim` event's item is the news's word and
//!   what it is about after a colon ("burial:npc.miller", "stocks:theft", "wolves:hurt",
//!   "wedding:npc.ann npc.tom", "market_tomorrow"), its actor the crier, its target whom the
//!   news is of, its amount how many stood listening: for a game to show the words.
//! * **The crowd.** Whoever is at leisure within [`GATHER_M`] and one in [`PASSERS_IN`] of
//!   those passing come and stand in a half ring before the crier, facing them, at most
//!   [`CROWD_MOST`], and go back to their day when it is over.
//!
//! As the English town crier or bellman: the handbell, the thrice-called "Oyez" (Old French
//! *oyez*, "hear ye"), the market-day proclamations at the market cross, the news of the
//! parish, lost goods and wanted men, and the closing "God save the King".
//!
//! [`UseSpot`]: engine_world::UseSpot

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The [`UseSpot`](engine_world::UseSpot) kind of a town's market cross (`SpotKind::Other`).
pub const CROSS_KIND: &str = "cross";
/// The hours it is cried (game hours).
pub const CRY_H: [f64; 3] = [9.0, 12.0, 17.0];
/// Started within this after the hour (game hours), or not that time.
pub const LATE_H: f64 = 0.6;
/// The crier gives up getting there after this (s).
pub const GOING_MOST_S: f64 = 90.0;
/// At its place within this (meters).
pub const THERE_M: f64 = 0.8;
/// Ringing the bell this long (s), heard this far (meters).
pub const RING_S: f64 = 5.0;
pub const BELL_M: f32 = 70.0;
/// "Oyez!" this long (s), each piece of news this long, the close this long.
pub const OYEZ_S: f64 = 4.0;
pub const ITEM_S: f64 = 7.0;
pub const CLOSE_S: f64 = 3.5;
/// News is kept this long (game hours), at most this many cried at once, each at most this
/// many times.
pub const KEEP_H: f64 = 30.0;
pub const ITEMS_MOST: usize = 3;
pub const TOLD_MOST: u32 = 2;
/// Townsfolk this near the place (meters) hear the bell and may come; at most this many.
pub const GATHER_M: f64 = 45.0;
pub const CROWD_MOST: usize = 12;
/// One in this many of those passing by stops.
pub const PASSERS_IN: u64 = 2;
/// The half ring before the crier: rows this far out (meters), at these bearings (radians).
pub const RING_M: [f64; 2] = [3.6, 5.0];
pub const RING_RAD: [f32; 6] = [0.0, -0.5, 0.5, -0.95, 0.95, -0.25];
/// The crier stands this far out from the stalls' line when crying before them (meters).
pub const STALLS_OUT_M: f64 = 6.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A resident as the crier sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hearer {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    /// Of the trade `crier`.
    pub crier: bool,
    pub guard: bool,
    /// Free for it (not fleeing, fighting, in a rite or at work it can't leave).
    pub calm: bool,
    /// With nothing to do just now.
    pub at_leisure: bool,
    /// On the way somewhere.
    pub passing: bool,
}

/// A piece of news.
#[derive(Debug, Clone, PartialEq)]
pub struct News {
    /// What it is: "burial", "wedding", "stocks", "theft", "wanted", "wolves",
    /// "market_tomorrow", "rest_day_tomorrow", "all_well".
    pub word: String,
    /// What it is about (an id, a crime, why the wolves left).
    pub about: String,
    /// Whom it is of.
    pub of: Option<Entity>,
    /// When it was heard (game hours since the start).
    pub at_h: f64,
    pub told: u32,
}

impl News {
    /// The `proclaim` event's item.
    pub fn item(&self) -> String {
        if self.about.is_empty() {
            self.word.clone()
        } else {
            format!("{}:{}", self.word, self.about)
        }
    }
}

/// How far a cry has got.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Going { since: f64 },
    Ringing { since: f64 },
    Oyez { since: f64 },
    Reading { k: usize, since: f64 },
    Closing { since: f64 },
}

/// One standing round to hear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub who: Entity,
    pub slot: usize,
}

/// A cry under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Cry {
    pub crier: Entity,
    /// Where the crier stands, and the way they face (toward the crowd).
    pub at: DVec3,
    pub facing: DVec3,
    pub stage: Stage,
    pub items: Vec<News>,
    pub crowd: Vec<Listener>,
    /// The time of day it is (0, 1, 2 of [`CRY_H`]).
    pub slot: usize,
}

impl Cry {
    /// Where listener slot `k` stands.
    pub fn ring(&self, k: usize) -> DVec3 {
        let row = k / RING_RAD.len();
        let r = RING_M[row.min(1)] + 1.2 * row.saturating_sub(1) as f64;
        let a = RING_RAD[k % RING_RAD.len()] + if row % 2 == 1 { 0.22 } else { 0.0 };
        let f = self.facing;
        let (s, c) = (a.sin() as f64, a.cos() as f64);
        let d = DVec3::new(f.x * c - f.z * s, 0.0, f.x * s + f.z * c);
        self.at + d * r
    }

    /// Ringing, calling or reading: the crowd stands to hear.
    pub fn crying(&self) -> bool {
        !matches!(self.stage, Stage::Going { .. })
    }

    pub fn reading(&self) -> bool {
        matches!(self.stage, Stage::Reading { .. })
    }

    pub fn ringing(&self) -> bool {
        matches!(self.stage, Stage::Ringing { .. })
    }
}

/// The town crier's day.
#[derive(Resource, Debug, Default, Clone)]
pub struct Criers {
    /// No crying (a test or a scene that needs the square still).
    pub quiet: bool,
    /// News heard and not yet sorted (from the story events).
    pub heard: Vec<StoryEvent>,
    pub news: Vec<News>,
    pub cry: Option<Cry>,
    /// The times cried: (day, slot).
    pub cried: Vec<(u64, usize)>,
    /// Lines to bark, triggers to fire, noises to make, story events, for days to send.
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    /// The news each proclamation this step cries.
    pub(crate) words: Vec<(Entity, BarkLine, crate::bark::Words)>,
    pub triggers: Vec<(Entity, &'static str)>,
    pub bell: Option<(Entity, DVec3)>,
    /// A stroke of the bell loud enough to send as a noise this step (about once a second).
    pub rang: Option<(Entity, DVec3)>,
    rung_at: f64,
    left: Vec<Entity>,
}

impl Criers {
    /// The story events the crier makes news of.
    pub fn hear(&mut self, ev: &StoryEvent) {
        if matches!(
            ev.kind.as_str(),
            "buried" | "wedded" | "stocks" | "crime" | "wanted" | "wolves_gone"
        ) {
            self.heard.push(ev.clone());
        }
    }

    /// Is `who` the crier or in the crowd?
    pub fn busy(&self, who: Entity) -> bool {
        self.cry
            .as_ref()
            .is_some_and(|c| c.crier == who || c.crowd.iter().any(|l| l.who == who))
    }

    pub fn crying(&self) -> Option<&Cry> {
        self.cry.as_ref()
    }

    /// The heard news sorted into [`Criers::news`], the stale let go.
    pub(crate) fn sort_news(&mut self, total_h: f64) {
        for ev in std::mem::take(&mut self.heard) {
            let (word, about, of) = match ev.kind.as_str() {
                "buried" => ("burial", ev.item.clone(), ev.target),
                "wedded" => ("wedding", ev.item.clone(), ev.actor),
                "stocks" => ("stocks", ev.item.clone(), ev.actor),
                "crime" => ("theft", ev.item.clone(), ev.actor),
                "wanted" => ("wanted", ev.item.clone(), ev.actor),
                "wolves_gone" => ("wolves", ev.item.clone(), ev.target),
                _ => continue,
            };
            // Once a story: the same word of the same one is news once.
            if self
                .news
                .iter()
                .any(|n| n.word == word && n.about == about && n.of == of)
            {
                continue;
            }
            self.news.push(News {
                word: word.into(),
                about,
                of,
                at_h: total_h,
                told: 0,
            });
        }
        self.news
            .retain(|n| total_h - n.at_h <= KEEP_H && n.told < TOLD_MOST);
    }

    /// The time of day due to be cried now, if any.
    pub(crate) fn due(&self, day: u64, hour: f64, fair: bool) -> Option<usize> {
        if self.quiet || !fair || self.cry.is_some() {
            return None;
        }
        (0..CRY_H.len()).find(|&k| {
            (CRY_H[k]..CRY_H[k] + LATE_H).contains(&hour) && !self.cried.contains(&(day, k))
        })
    }

    /// Whom to send to cry it: the crier, else (where the town has a market cross, `cross`) the
    /// guard nearest the place, if free. Without a cross the watch keeps its posts.
    pub(crate) fn pick(folk: &[Hearer], at: DVec3, cross: bool) -> Option<Entity> {
        let free = |f: &&Hearer| f.calm;
        folk.iter()
            .filter(|f| f.crier)
            .find(free)
            .or_else(|| {
                folk.iter()
                    .filter(|f| cross && f.guard)
                    .filter(free)
                    .min_by(|a, b| flat(a.pos, at).total_cmp(&flat(b.pos, at)))
            })
            .map(|f| f.who)
    }

    /// Begins the cry of slot `slot` on `day`: `crier` to `at`, facing `facing`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin(
        &mut self,
        crier: Entity,
        at: DVec3,
        facing: DVec3,
        day: u64,
        slot: usize,
        now: f64,
        market_tomorrow: bool,
        rest_tomorrow: bool,
    ) {
        self.cried.push((day, slot));
        self.cried.retain(|c| c.0 + 1 >= day);
        // Newest first, the least told first among the same.
        let mut picks: Vec<usize> = (0..self.news.len()).collect();
        picks.sort_by(|&a, &b| {
            let (na, nb) = (&self.news[a], &self.news[b]);
            na.told.cmp(&nb.told).then(nb.at_h.total_cmp(&na.at_h))
        });
        picks.truncate(ITEMS_MOST);
        let mut items: Vec<News> = picks
            .iter()
            .map(|&k| {
                self.news[k].told += 1;
                self.news[k].clone()
            })
            .collect();
        // What everyone needs to hear tomorrow.
        let standing = if market_tomorrow {
            Some("market_tomorrow")
        } else if rest_tomorrow {
            Some("rest_day_tomorrow")
        } else {
            None
        };
        if let Some(w) = standing.filter(|_| slot == CRY_H.len() - 1) {
            items.push(News {
                word: w.into(),
                about: String::new(),
                of: None,
                at_h: 0.0,
                told: 0,
            });
        }
        if items.is_empty() {
            items.push(News {
                word: "all_well".into(),
                about: String::new(),
                of: None,
                at_h: 0.0,
                told: 0,
            });
        }
        let facing = DVec3::new(facing.x, 0.0, facing.z).normalize_or(DVec3::Z);
        self.cry = Some(Cry {
            crier,
            at,
            facing,
            stage: Stage::Going { since: now },
            items,
            crowd: Vec::new(),
            slot,
        });
    }

    /// One step of the cry under way: the crier to their place, the bell, the news; the crowd
    /// gathering.
    pub(crate) fn tend(
        &mut self,
        folk: &[Hearer],
        now: f64,
        fair: bool,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.words.clear();
        self.triggers.clear();
        self.bell = None;
        self.rang = None;
        let Some(cry) = self.cry.as_mut() else {
            return;
        };
        let pos = |e: Entity| folk.iter().find(|f| f.who == e).map(|f| f.pos);
        let Some(cpos) = pos(cry.crier) else {
            self.end();
            return;
        };
        let mouth = cpos;
        // Rain sends everyone home; a crier taken by something else ends it.
        if !fair || folk.iter().any(|f| f.who == cry.crier && !f.calm) {
            self.end();
            return;
        }
        match cry.stage {
            Stage::Going { since } => {
                if flat(cpos, cry.at) < THERE_M {
                    cry.stage = Stage::Ringing { since: now };
                } else if now - since > GOING_MOST_S {
                    self.end();
                    return;
                }
            }
            Stage::Ringing { since } => {
                self.bell = Some((cry.crier, mouth));
                if now - self.rung_at >= 1.0 || now < self.rung_at {
                    self.rung_at = now;
                    self.rang = Some((cry.crier, mouth));
                }
                if now - since >= RING_S {
                    cry.stage = Stage::Oyez { since: now };
                    self.said.push((cry.crier, mouth, BarkLine::Oyez));
                }
            }
            Stage::Oyez { since } => {
                if now - since >= OYEZ_S {
                    cry.stage = Stage::Reading { k: 0, since: now };
                    self.triggers.push((cry.crier, "unroll"));
                    Self::proclaim(cry, 0, mouth, (&mut self.said, &mut self.words), events);
                }
            }
            Stage::Reading { k, since } => {
                if now - since >= ITEM_S {
                    if k + 1 < cry.items.len() {
                        cry.stage = Stage::Reading {
                            k: k + 1,
                            since: now,
                        };
                        Self::proclaim(
                            cry,
                            k + 1,
                            mouth,
                            (&mut self.said, &mut self.words),
                            events,
                        );
                    } else {
                        cry.stage = Stage::Closing { since: now };
                        self.said.push((cry.crier, mouth, BarkLine::GodSaveTheKing));
                        self.triggers.push((cry.crier, "roll_up"));
                    }
                }
            }
            Stage::Closing { since } => {
                if now - since >= CLOSE_S {
                    self.end();
                    return;
                }
            }
        }
        // The crowd: whoever hears the bell and is free comes, while it lasts.
        let Some(cry) = self.cry.as_mut() else {
            return;
        };
        if cry.crying() && !matches!(cry.stage, Stage::Closing { .. }) {
            let taken: Vec<usize> = cry.crowd.iter().map(|l| l.slot).collect();
            let mut free_slots = (0..CROWD_MOST).filter(|k| !taken.contains(k));
            let mut come: Vec<&Hearer> = folk
                .iter()
                .filter(|f| {
                    f.who != cry.crier
                        && f.calm
                        && flat(f.pos, cry.at) <= GATHER_M
                        && !cry.crowd.iter().any(|l| l.who == f.who)
                        && (f.at_leisure
                            || f.passing && mix((&f.id, cry.slot, "crier")) % PASSERS_IN == 0)
                })
                .collect();
            come.sort_by(|a, b| flat(a.pos, cry.at).total_cmp(&flat(b.pos, cry.at)));
            for f in come {
                if cry.crowd.len() >= CROWD_MOST {
                    break;
                }
                if let Some(slot) = free_slots.next() {
                    cry.crowd.push(Listener { who: f.who, slot });
                }
            }
        }
        // One called away (or gone) leaves the crowd.
        let gone: Vec<Entity> = cry
            .crowd
            .iter()
            .filter(|l| folk.iter().find(|f| f.who == l.who).is_none_or(|f| !f.calm))
            .map(|l| l.who)
            .collect();
        cry.crowd.retain(|l| !gone.contains(&l.who));
        self.left.extend(gone);
    }

    fn proclaim(
        cry: &Cry,
        k: usize,
        mouth: DVec3,
        (said, words): (
            &mut Vec<(Entity, DVec3, BarkLine)>,
            &mut crate::bark::Detailed,
        ),
        events: &mut Vec<StoryEvent>,
    ) {
        let Some(n) = cry.items.get(k) else {
            return;
        };
        said.push((cry.crier, mouth, BarkLine::Proclaim));
        words.push((
            cry.crier,
            BarkLine::Proclaim,
            crate::bark::Words::News(n.clone()),
        ));
        events.push(StoryEvent {
            kind: "proclaim".into(),
            actor: Some(cry.crier),
            target: n.of,
            item: n.item(),
            place: String::new(),
            amount: cry.crowd.len() as f64,
        });
    }

    fn end(&mut self) {
        if let Some(c) = self.cry.take() {
            self.left.push(c.crier);
            self.left.extend(c.crowd.iter().map(|l| l.who));
        }
    }

    /// Those done with it, to go back to their day (their poses put away).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }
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

/// Off with the crier's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(anim, &[("bell", false), ("read", false)]);
}

/// The crier to their place and crying; the crowd standing round to hear.
pub(crate) fn crier_want(
    c: &Criers,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let cry = c.cry.as_ref()?;
    if cry.crier == a.me {
        poses(anim, &[("bell", cry.ringing()), ("read", cry.reading())]);
        return Some(Want {
            activity: Activity::Proclaim,
            at: Some(cry.at),
            facing: Some(cry.facing.as_vec3()),
            look: Some(cry.at + cry.facing * 4.0 + DVec3::Y * 1.5),
            run: false,
            ..Default::default()
        });
    }
    let l = cry.crowd.iter().find(|l| l.who == a.me)?;
    let at = cry.ring(l.slot);
    let face = DVec3::new(cry.at.x - at.x, 0.0, cry.at.z - at.z).normalize_or_zero();
    Some(Want {
        activity: Activity::Hearken,
        at: Some(at),
        facing: Some(face.as_vec3()),
        look: Some(cry.at + DVec3::Y * 1.6),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::Vec3;

    fn ev(kind: &str, actor: u32, item: &str) -> StoryEvent {
        StoryEvent {
            kind: kind.into(),
            actor: Entity::from_raw_u32(actor),
            target: None,
            item: item.into(),
            place: String::new(),
            amount: 0.0,
        }
    }

    #[test]
    fn the_news_is_the_towns_last_day_newest_first_each_told_twice_at_most() {
        let mut c = Criers::default();
        c.hear(&ev("stocks", 5, "theft"));
        c.hear(&ev("bought", 6, "bread"));
        c.hear(&ev("stocks", 5, "theft"));
        c.sort_news(10.0);
        c.hear(&ev("wedded", 7, "npc.ann npc.tom"));
        c.sort_news(12.0);
        assert_eq!(c.news.len(), 2, "the purchase is no news, the stocks once");
        let crier = Entity::from_raw_u32(1).unwrap();
        c.begin(
            crier,
            DVec3::ZERO,
            Vec3::Z.as_dvec3(),
            0,
            1,
            0.0,
            false,
            false,
        );
        let cry = c.cry.take().unwrap();
        assert_eq!(cry.items[0].item(), "wedding:npc.ann npc.tom");
        assert_eq!(cry.items[1].item(), "stocks:theft");
        c.begin(
            crier,
            DVec3::ZERO,
            Vec3::Z.as_dvec3(),
            0,
            2,
            0.0,
            true,
            false,
        );
        let cry = c.cry.take().unwrap();
        assert_eq!(cry.items.last().unwrap().word, "market_tomorrow");
        c.sort_news(13.0);
        assert!(c.news.is_empty(), "told twice: no more news");
        c.begin(
            crier,
            DVec3::ZERO,
            Vec3::Z.as_dvec3(),
            1,
            0,
            0.0,
            false,
            false,
        );
        assert_eq!(c.cry.as_ref().unwrap().items[0].word, "all_well");
        assert_eq!(c.due(1, 9.1, true), None, "under way");
        c.cry = None;
        assert_eq!(c.due(1, 9.1, true), None, "cried this morning");
        assert_eq!(c.due(1, 12.2, true), Some(1));
        assert_eq!(c.due(1, 12.7, true), None, "too late");
        assert_eq!(c.due(1, 12.2, false), None, "rain");
    }
}
