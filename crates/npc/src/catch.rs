//! Landing the catch. A fisher who rows home with fish ([`crate::boats`]) does not just go
//! back to the bench: on the bank by the landing it sets up a board on trestles, lays the
//! catch out on it and cries it; the neighbours who hear come down with their baskets, stand
//! in a little knot before the board and are served one at a time, and walk home with their
//! fish. Between buyers the fisher guts at the board and throws the offal aside, and the gulls
//! come down for it. When the fish are gone (or the sale has gone on long enough, or it rains,
//! or the light goes) the board is taken in and the fisher carries the wet net to a net rack on
//! the quay, hangs it out to dry and stands mending it a while.
//!
//! * **The stall.** Set up at the landing ([`crate::boats::FishingBoat::landing`]), on the
//!   land side of it (from the mooring toward the landing): the fisher stands [`STAND_IN_M`]
//!   in from the water with the board's near edge before its hands at Animation's bench
//!   distance, the buyers [`QUEUE_IN_M`] in, beside and behind each other. No stall where
//!   that ground is not walkable, nor with no fish, nor in the rain, nor with no
//!   household about within [`HEAR_M`] to sell to.
//! * **The cry.** [`CRIES`] cries [`CRY_EVERY_S`] apart ([`BarkLine::FreshFish`]; trigger
//!   `cry_wares`; story word `fish_sale`). At each, every household with someone free within
//!   [`HEAR_M`] of the board that has not yet been asked today decides ([`BUY_IN_100`]): the
//!   nearest of them free comes down with its basket (param `basket`).
//! * **Served.** The first in the knot is served: it pays (trigger `pay`), the fisher hands
//!   the fish over (`hand_over`) and says so ([`BarkLine::ThereYouAre`]), and it takes
//!   [`FISH_EACH`] (story word `buy`, item `fish`) and walks home with them.
//! * **Gutting.** With nobody at the board the fisher guts (param `chop`; `sell` while it
//!   serves, the cries over it) and every [`TOSS_S`] throws the guts aside (trigger `toss_scrap`): a
//!   scrap on the ground beside it for [`SCRAP_S`], which the gulls see and come down to
//!   ([`crate::town_dog::TownCues::scraps`]). The town's dog comes to beg at the board too.
//! * **The net.** The board packed (trigger `lift_load`; story word `fish_sold`), the fisher
//!   carries the net (param `carry_sack`) to the nearest free net rack within
//!   [`RACK_REACH_M`] ([`crate::street::PieceKind::NetRack`]), hangs it on it (trigger `hang`)
//!   and mends it standing before it (param `mend`) for [`MEND_H`]. The net stays hung to dry
//!   until the next morning ([`NET_DOWN_H`]).
//!
//! The fishing towns sold off the boat: the catch was laid on the shingle or a board at the
//! landing and the wives and servants of the town came down with baskets, the price called
//! and the fish handed over while the boats were still being drawn up; the gutting was done on
//! the spot and the gulls stood round for it (Starkey, *England's Sea Fisheries*, 2000; the
//! herring gutters of the Scottish ports; the fish market at Billingsgate before the hall). The
//! nets, cotton or hemp, rotted if put away wet, so every fishing beach had its drying poles
//! and the fisher spent the afternoon at them mending what the sea had torn.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};
use crate::street::{PieceKind, Street};

/// The fisher stands this far in from the landing (m), the board's middle this far (its near
/// edge [`BENCH_AHEAD_M`] before the fisher), the first buyer this far.
pub const STAND_IN_M: f64 = 0.5;
pub const BENCH_AHEAD_M: f64 = 0.3;
pub const BOARD_HALF_M: [f64; 2] = [0.55, 0.28];
pub const BOARD_TALL_M: f64 = 0.86;
pub const BOARD_IN_M: f64 = STAND_IN_M + BENCH_AHEAD_M + BOARD_HALF_M[1];
pub const QUEUE_IN_M: f64 = BOARD_IN_M + BOARD_HALF_M[1] + 0.5;
/// The knot of buyers: beside (m) and behind (m) the first, at most this many.
pub const QUEUE_SIDE_M: f64 = 0.7;
pub const QUEUE_BACK_M: f64 = 0.55;
pub const BUYERS_MOST: usize = 6;
/// Each fish the boat brings in (a fine one, landed: [`crate::boats`]) comes with this many
/// smaller ones netted along with it, all laid out on the board.
pub const FISH_PER_LANDED: u32 = 3;
/// The cries, this far apart (s).
pub const CRIES: u8 = 3;
pub const CRY_EVERY_S: f64 = 14.0;
/// Heard by households this near the board (m); this many in a hundred come down.
pub const HEAR_M: f64 = 45.0;
pub const BUY_IN_100: u64 = 55;
/// A buyer is served in this long (s), the fish handed over this far in; takes this many.
pub const SERVE_S: f64 = 5.5;
pub const HANDED_AT: f64 = 0.6;
pub const FISH_EACH: [u32; 2] = [1, 3];
/// A buyer not at the board in this long gives up; one walking home is let go after this (s).
pub const COME_MOST_S: f64 = 70.0;
pub const BACK_MOST_S: f64 = 45.0;
/// The sale lasts at most this long (game hours); none after this hour.
pub const SELL_MOST_H: f64 = 1.25;
pub const DUSK_H: f64 = 20.0;
/// Guts thrown aside this often while gutting (s), there this far to the side (m), lying
/// there this long (s).
pub const TOSS_S: [f64; 2] = [9.0, 20.0];
pub const TOSS_FIRST_S: [f64; 2] = [2.0, 5.0];
pub const SCRAP_SIDE_M: f64 = 1.6;
pub const SCRAP_S: f64 = 90.0;
/// Net racks this near the landing are used (m); the fisher stands this far out before the
/// net (Animation's needle reach).
pub const RACK_REACH_M: f64 = 40.0;
pub const NET_REACH_M: f64 = 0.68;
/// Hanging the net takes this long (s), the net up this far in; mended this long (game h).
pub const HANG_S: f64 = 3.6;
pub const HANG_UP_S: f64 = 1.6;
pub const MEND_H: [f64; 2] = [0.6, 1.3];
/// A hung net is taken down after this hour the next day.
pub const NET_DOWN_H: f64 = 5.5;
/// Close enough (m); given up going after (s); held exactly on its place within (m).
pub const THERE_M: f64 = 0.6;
pub const GOING_MOST_S: f64 = 90.0;
pub const HOLD_M: f64 = 1.2;

/// Every param this sets (cleared when one is let go).
const PARAMS: [&str; 5] = ["sell", "chop", "mend", "carry_sack", "basket"];

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * ((h >> 11) as f64 / (1u64 << 53) as f64)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A boat come home this step.
#[derive(Debug, Clone, PartialEq)]
pub struct Landed {
    pub who: Entity,
    pub id: String,
    /// Where its fisher steps ashore, and where the boat lies.
    pub landing: DVec3,
    pub mooring: DVec3,
    pub fish: u32,
}

/// One of the town as the landing sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Folk {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// Its household (its home room).
    pub house: String,
    /// Awake, at home or at leisure, not taken up by something else.
    pub free: bool,
    /// Not alarmed, frightened, mourning or the like.
    pub calm: bool,
    pub child: bool,
}

/// Where a fisher is with its catch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Going to its place behind the board.
    ToStall {
        since: f64,
    },
    /// Selling: the cries made, the next guts thrown at.
    Selling {
        since: f64,
        cries: u8,
        toss_at: f64,
    },
    /// Carrying the net to the rack.
    ToRack {
        since: f64,
    },
    Hanging {
        since: f64,
    },
    Mending {
        until_h: f64,
    },
}

/// A fisher home with its catch.
#[derive(Debug, Clone, PartialEq)]
pub struct Stall {
    pub who: Entity,
    pub id: String,
    pub landing: DVec3,
    /// The way in from the water, and across.
    pub inland: DVec3,
    pub side: DVec3,
    /// The fish left on the board, and sold.
    pub fish: u32,
    pub sold: u32,
    pub step: Step,
    /// The ground under the board (the fisher's feet once there).
    pub floor: f64,
    /// When the sale must end (game hours, the clock's total).
    pub sell_until_h: f64,
    /// The rack it hangs its net on, where it stands there and the way it faces.
    pub rack: Option<(usize, DVec3, DVec3)>,
    /// The guts it last threw: where, until when.
    pub scrap: Option<(DVec3, f64)>,
    /// Asked who would buy at this many cries.
    asked_at: u8,
}

impl Stall {
    /// Where the fisher stands behind the board, and the way it faces (inland).
    pub fn stand(&self) -> DVec3 {
        self.landing + self.inland * STAND_IN_M
    }

    /// The board's middle (on the ground).
    pub fn board(&self) -> DVec3 {
        let b = self.landing + self.inland * BOARD_IN_M;
        DVec3::new(b.x, self.floor, b.z)
    }

    /// Where buyer `slot` stands: the first before the board, the rest beside and behind.
    pub fn place(&self, slot: usize) -> DVec3 {
        // (across in side widths, back in rows): the first, two beside a little back, one
        // behind the first, two behind those beside.
        const KNOT: [(f64, f64); BUYERS_MOST] = [
            (0.0, 0.0),
            (-1.0, 0.45),
            (1.0, 0.45),
            (0.0, 1.35),
            (-1.07, 1.8),
            (1.07, 1.8),
        ];
        let (across, back) = KNOT[slot.min(BUYERS_MOST - 1)];
        self.landing
            + self.inland * (QUEUE_IN_M + QUEUE_BACK_M * back)
            + self.side * (QUEUE_SIDE_M * across)
    }

    pub fn selling(&self) -> bool {
        matches!(self.step, Step::Selling { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuyStage {
    Coming { since: f64 },
    Waiting,
    Served { since: f64, handed: bool },
    Back { since: f64 },
}

/// One come down to buy fish.
#[derive(Debug, Clone, PartialEq)]
pub struct Buyer {
    pub who: Entity,
    pub id: String,
    /// The fisher.
    pub of: Entity,
    pub slot: usize,
    pub place: DVec3,
    /// Where it came from (it walks back there).
    pub from: DVec3,
    pub stage: BuyStage,
    pub took: u32,
}

/// A net hung to dry on a rack.
#[derive(Debug, Clone, PartialEq)]
pub struct Net {
    pub rack: usize,
    pub owner: Entity,
    pub day: u64,
    /// Up since (s): drawn from [`HANG_UP_S`] into hanging it.
    pub since: f64,
}

/// Where one at the landing goes, what it faces, and what its hands do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub face: Option<DVec3>,
    pub look: Option<DVec3>,
    /// The params it holds up (the rest of [`PARAMS`] down).
    pub params: [&'static str; 2],
}

/// The fishers home with their catch, their buyers, and the nets on the racks.
#[derive(Resource, Debug, Default, Clone)]
pub struct Catch {
    /// None of it (a test or a scene about something else).
    pub quiet: bool,
    /// In a hundred, the households that come down (else [`BUY_IN_100`]).
    pub buy_in_100: Option<u64>,
    pub stalls: Vec<Stall>,
    pub buyers: Vec<Buyer>,
    pub nets: Vec<Net>,
    /// All sold, ever.
    pub sold: u32,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    /// Households asked today: (house, fisher, day).
    asked: Vec<(String, Entity, u64)>,
    left: Vec<Entity>,
    /// Drawn: each stall's board (fisher, root, fish shown), each net (rack, root).
    boards: Vec<(Entity, Entity, u32)>,
    net_roots: Vec<(usize, Entity)>,
    /// Guts drawn where they lie.
    guts: Vec<(DVec3, Entity)>,
    at: std::collections::HashMap<Entity, DVec3>,
    now: f64,
}

impl Catch {
    pub fn stall(&self, who: Entity) -> Option<&Stall> {
        self.stalls.iter().find(|s| s.who == who)
    }

    pub fn buyer(&self, who: Entity) -> Option<&Buyer> {
        self.buyers.iter().find(|b| b.who == who)
    }

    /// Is `who` at the landing (selling, mending, or come down to buy)?
    pub fn busy(&self, who: Entity) -> bool {
        self.stall(who).is_some() || self.buyer(who).is_some()
    }

    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The boards with fish on them (for the town's dog): who, where it stands, and the way
    /// the dog is to sit off it (to the fisher's side, by the guts, out of the buyers' way).
    pub fn food(&self) -> impl Iterator<Item = (Entity, DVec3, DVec3)> + '_ {
        self.stalls
            .iter()
            .filter(|s| s.selling() && s.fish > 0)
            .map(|s| (s.who, s.stand(), -s.side))
    }

    /// Guts lying where they were thrown (for the gulls).
    pub fn scraps(&self, now: f64) -> impl Iterator<Item = DVec3> + '_ {
        self.stalls
            .iter()
            .filter_map(move |s| s.scrap.filter(|x| now < x.1).map(|x| x.0))
    }

    /// Held on its place once near it.
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let g = self.goal_of(who)?;
        let face = g.face?;
        (flat(pos, g.at) < HOLD_M).then_some((g.at, face))
    }

    /// One step: boats in, stalls set up, cries, buyers, guts, the board in, the net out.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Folk],
        landed: &[Landed],
        street: &Street,
        mut open: impl FnMut(DVec3) -> bool,
        fair: bool,
        day: u64,
        hour: f64,
        total_h: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.now = now;
        self.at.clear();
        self.at.extend(folk.iter().map(|f| (f.who, f.pos)));
        self.asked.retain(|a| a.2 + 1 >= day);
        self.nets
            .retain(|n| n.day == day || (n.day + 1 == day && hour < NET_DOWN_H));
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        // Fishers taken up by something else (or gone): the stall packs up where it is.
        let mut ended = Vec::new();
        for (k, s) in self.stalls.iter().enumerate() {
            if self.quiet || find(s.who).is_none_or(|f| !f.calm) {
                ended.push(k);
            }
        }
        for k in ended.into_iter().rev() {
            let s = self.stalls.remove(k);
            self.drop_buyers(s.who);
            self.left.push(s.who);
        }
        // Buyers taken up by something else.
        let mut gone = Vec::new();
        for (k, b) in self.buyers.iter().enumerate() {
            let free = find(b.who).is_some_and(|f| f.free);
            let back = matches!(b.stage, BuyStage::Back { .. });
            if (!free && !back) || find(b.who).is_none() {
                gone.push(k);
            }
        }
        for k in gone.into_iter().rev() {
            let b = self.buyers.remove(k);
            self.left.push(b.who);
        }
        if self.quiet {
            return;
        }
        // Boats in.
        for l in landed {
            if self.stall(l.who).is_some() {
                continue;
            }
            let Some(f) = find(l.who).filter(|f| f.calm) else {
                continue;
            };
            let inland = (l.landing - l.mooring).with_y(0.0).normalize_or_zero();
            if inland == DVec3::ZERO {
                continue;
            }
            let side = DVec3::new(inland.z, 0.0, -inland.x);
            let mut s = Stall {
                who: l.who,
                id: l.id.clone(),
                landing: l.landing,
                inland,
                side,
                fish: l.fish * FISH_PER_LANDED,
                sold: 0,
                step: Step::ToStall { since: now },
                floor: f.pos.y,
                sell_until_h: total_h + SELL_MOST_H,
                rack: None,
                scrap: None,
                asked_at: 0,
            };
            let room = open(s.stand()) && open(s.place(0)) && open(s.board());
            // Somebody about to sell to (else the catch goes home with it).
            let board = s.board();
            let custom = folk.iter().any(|o| {
                o.free
                    && o.who != l.who
                    && !o.house.is_empty()
                    && o.house != f.house
                    && flat(o.pos, board) < HEAR_M
            });
            events.push(StoryEvent {
                kind: "catch_landed".into(),
                actor: Some(l.who),
                item: "fish".into(),
                amount: f64::from(l.fish * FISH_PER_LANDED),
                ..Default::default()
            });
            if l.fish == 0 || !fair || hour >= DUSK_H || !room || !custom {
                // Nothing to sell (or nowhere): straight to the rack with the net.
                if !self.to_rack(&mut s, street, &mut open, day, now) {
                    continue;
                }
            }
            self.stalls.push(s);
        }
        // The stalls.
        let mut done = Vec::new();
        for k in 0..self.stalls.len() {
            let Some(p) = find(self.stalls[k].who).map(|f| f.pos) else {
                continue;
            };
            match self.stalls[k].step {
                Step::ToStall { since } => {
                    let s = &mut self.stalls[k];
                    if flat(p, s.stand()) < THERE_M {
                        s.floor = p.y;
                        s.step = Step::Selling {
                            since: now,
                            cries: 0,
                            toss_at: now + between(mix((&s.id, day, "toss0")), TOSS_FIRST_S),
                        };
                        self.triggers.push((s.who, "set_down_load"));
                    } else if now - since > GOING_MOST_S {
                        let mut s = self.stalls[k].clone();
                        if self.to_rack(&mut s, street, &mut open, day, now) {
                            self.stalls[k] = s;
                        } else {
                            done.push(k);
                        }
                    }
                }
                Step::Selling {
                    since,
                    cries,
                    toss_at,
                } => {
                    let (who, stand) = (self.stalls[k].who, self.stalls[k].stand());
                    if cries < CRIES && now - since >= f64::from(cries) * CRY_EVERY_S {
                        self.stalls[k].step = Step::Selling {
                            since,
                            cries: cries + 1,
                            toss_at,
                        };
                        if self.stalls[k].fish > 0 {
                            self.triggers.push((who, "cry_wares"));
                            self.said.push((who, stand, BarkLine::FreshFish));
                        }
                        if cries == 0 {
                            events.push(StoryEvent {
                                kind: "fish_sale".into(),
                                actor: Some(who),
                                item: "fish".into(),
                                amount: f64::from(self.stalls[k].fish),
                                ..Default::default()
                            });
                        }
                    }
                    if self.stalls[k].asked_at < cries.min(CRIES) {
                        self.stalls[k].asked_at = cries;
                        let s = self.stalls[k].clone();
                        self.call_out(&s, folk, day, now);
                    }
                    // Gutting while nobody is at the board: the guts thrown aside now and then.
                    let serving = self.buyers.iter().any(|b| {
                        b.of == who
                            && matches!(b.stage, BuyStage::Waiting | BuyStage::Served { .. })
                    });
                    if !serving && now >= toss_at {
                        let s = &mut self.stalls[k];
                        let n = (now / TOSS_S[0]) as u64;
                        let along = if mix((&s.id, day, n, "side")).is_multiple_of(2) {
                            1.0
                        } else {
                            -1.0
                        };
                        let at = s.landing + s.side * (SCRAP_SIDE_M * along) + s.inland * 0.2;
                        s.scrap = Some((DVec3::new(at.x, s.floor, at.z), now + SCRAP_S));
                        s.step = Step::Selling {
                            since,
                            cries,
                            toss_at: now + between(mix((&s.id, day, n, "toss")), TOSS_S),
                        };
                        self.triggers.push((who, "toss_scrap"));
                    }
                    let waiting = self
                        .buyers
                        .iter()
                        .any(|b| b.of == who && !matches!(b.stage, BuyStage::Back { .. }));
                    let s = &self.stalls[k];
                    let sold_out = s.fish == 0 && !waiting;
                    let over = total_h >= s.sell_until_h
                        || !fair
                        || hour >= DUSK_H
                        || (cries >= CRIES && !waiting && now - since > CRY_EVERY_S * 6.0);
                    if sold_out || (over && !serving) {
                        self.triggers.push((who, "lift_load"));
                        events.push(StoryEvent {
                            kind: "fish_sold".into(),
                            actor: Some(who),
                            item: "fish".into(),
                            amount: f64::from(s.sold),
                            ..Default::default()
                        });
                        self.drop_buyers(who);
                        let mut s = self.stalls[k].clone();
                        s.scrap = None;
                        if self.to_rack(&mut s, street, &mut open, day, now) {
                            self.stalls[k] = s;
                        } else {
                            done.push(k);
                        }
                    }
                }
                Step::ToRack { since } => {
                    let s = &mut self.stalls[k];
                    let Some((rack, at, _)) = s.rack else {
                        done.push(k);
                        continue;
                    };
                    if flat(p, at) < THERE_M {
                        s.step = Step::Hanging { since: now };
                        self.triggers.push((s.who, "hang"));
                        self.nets.retain(|n| n.rack != rack);
                        self.nets.push(Net {
                            rack,
                            owner: s.who,
                            day,
                            since: now,
                        });
                        events.push(StoryEvent {
                            kind: "net_hung".into(),
                            actor: Some(s.who),
                            amount: rack as f64,
                            ..Default::default()
                        });
                    } else if now - since > GOING_MOST_S {
                        done.push(k);
                    }
                }
                Step::Hanging { since } => {
                    if now - since >= HANG_S {
                        let s = &mut self.stalls[k];
                        s.step = Step::Mending {
                            until_h: total_h + between(mix((&s.id, day, "mend")), MEND_H),
                        };
                    }
                }
                Step::Mending { until_h } => {
                    if total_h >= until_h || !fair || hour >= DUSK_H {
                        done.push(k);
                    }
                }
            }
        }
        for k in done.into_iter().rev() {
            let s = self.stalls.remove(k);
            self.drop_buyers(s.who);
            self.left.push(s.who);
        }
        self.serve(folk, day, now, events);
    }

    /// Off to the nearest free net rack with the net, if there is one in reach.
    fn to_rack(
        &self,
        s: &mut Stall,
        street: &Street,
        open: &mut impl FnMut(DVec3) -> bool,
        day: u64,
        now: f64,
    ) -> bool {
        let taken = |k: usize| {
            self.nets.iter().any(|n| n.rack == k && n.day == day)
                || self
                    .stalls
                    .iter()
                    .any(|o| o.who != s.who && o.rack.is_some_and(|r| r.0 == k))
        };
        let pick = street
            .pieces
            .iter()
            .enumerate()
            .filter(|(k, p)| p.kind == PieceKind::NetRack && !taken(*k))
            .filter(|(_, p)| flat(p.at, s.landing) <= RACK_REACH_M)
            .filter_map(|(k, p)| {
                // Before its front, else behind it: the net is hung across its middle.
                [1.0, -1.0].into_iter().find_map(|sign| {
                    let face = -p.front() * sign;
                    let at = p.at - face * (p.half.y + NET_REACH_M);
                    open(at).then_some((flat(p.at, s.landing), k, at, face))
                })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let Some((_, k, at, face)) = pick else {
            return false;
        };
        s.rack = Some((k, at, face));
        s.step = Step::ToRack { since: now };
        true
    }

    fn drop_buyers(&mut self, of: Entity) {
        let mut gone = Vec::new();
        for (k, b) in self.buyers.iter_mut().enumerate() {
            if b.of != of {
                continue;
            }
            match b.stage {
                BuyStage::Back { .. } => {}
                BuyStage::Coming { .. } | BuyStage::Waiting => gone.push(k),
                BuyStage::Served { .. } => b.stage = BuyStage::Back { since: self.now },
            }
        }
        for k in gone.into_iter().rev() {
            let b = self.buyers.remove(k);
            self.left.push(b.who);
        }
    }

    /// Who hears the cry and comes down.
    fn call_out(&mut self, s: &Stall, folk: &[Folk], day: u64, now: f64) {
        if s.fish == 0 {
            return;
        }
        let odds = self.buy_in_100.unwrap_or(BUY_IN_100);
        let board = s.board();
        let mut houses: Vec<&str> = folk
            .iter()
            .filter(|f| f.free && f.who != s.who && !f.house.is_empty())
            .filter(|f| flat(f.pos, board) < HEAR_M)
            .map(|f| f.house.as_str())
            .collect();
        houses.sort_unstable();
        houses.dedup();
        let fisher_house = folk
            .iter()
            .find(|f| f.who == s.who)
            .map(|f| f.house.clone())
            .unwrap_or_default();
        for house in houses {
            if house == fisher_house
                || self
                    .asked
                    .iter()
                    .any(|a| a.0 == house && a.1 == s.who && a.2 == day)
            {
                continue;
            }
            self.asked.push((house.to_string(), s.who, day));
            if mix((house, &s.id, day, "fish")) % 100 >= odds {
                continue;
            }
            // The nearest grown one free, else a child.
            let pick = folk
                .iter()
                .filter(|f| f.free && f.house == house && !self.busy(f.who))
                .min_by(|a, b| {
                    (a.child, flat(a.pos, board))
                        .partial_cmp(&(b.child, flat(b.pos, board)))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            let Some(f) = pick else {
                continue;
            };
            let taken: Vec<usize> = self
                .buyers
                .iter()
                .filter(|b| b.of == s.who && !matches!(b.stage, BuyStage::Back { .. }))
                .map(|b| b.slot)
                .collect();
            let Some(slot) = (0..BUYERS_MOST).find(|k| !taken.contains(k)) else {
                break;
            };
            self.buyers.push(Buyer {
                who: f.who,
                id: f.id.clone(),
                of: s.who,
                slot,
                place: s.place(slot),
                from: f.pos,
                stage: BuyStage::Coming { since: now },
                took: 0,
            });
        }
    }

    /// The buyers: come, wait, served, home.
    fn serve(&mut self, folk: &[Folk], day: u64, now: f64, events: &mut Vec<StoryEvent>) {
        let pos = |e: Entity| folk.iter().find(|f| f.who == e).map(|f| f.pos);
        let serving: Vec<Entity> = self
            .buyers
            .iter()
            .filter(|b| matches!(b.stage, BuyStage::Served { .. }))
            .map(|b| b.of)
            .collect();
        let mut first_up: Vec<(Entity, usize)> = Vec::new();
        for b in &self.buyers {
            let ready = self
                .stalls
                .iter()
                .any(|s| s.who == b.of && s.selling() && s.fish > 0);
            if b.stage == BuyStage::Waiting && ready && !serving.contains(&b.of) {
                match first_up.iter_mut().find(|f| f.0 == b.of) {
                    Some(f) if f.1 <= b.slot => {}
                    Some(f) => f.1 = b.slot,
                    None => first_up.push((b.of, b.slot)),
                }
            }
        }
        let mut home = Vec::new();
        for k in 0..self.buyers.len() {
            let b = self.buyers[k].clone();
            let Some(p) = pos(b.who) else {
                home.push(k);
                continue;
            };
            match b.stage {
                BuyStage::Coming { since } => {
                    if flat(p, b.place) < THERE_M {
                        self.buyers[k].stage = BuyStage::Waiting;
                    } else if now - since > COME_MOST_S {
                        self.buyers[k].stage = BuyStage::Back { since: now };
                    }
                }
                BuyStage::Waiting => {
                    if first_up.contains(&(b.of, b.slot)) {
                        self.buyers[k].stage = BuyStage::Served {
                            since: now,
                            handed: false,
                        };
                        self.triggers.push((b.who, "pay"));
                    } else if self
                        .stalls
                        .iter()
                        .find(|s| s.who == b.of)
                        .is_none_or(|s| s.fish == 0)
                    {
                        self.buyers[k].stage = BuyStage::Back { since: now };
                    }
                }
                BuyStage::Served { since, handed } => {
                    if !handed && now - since >= SERVE_S * HANDED_AT {
                        self.buyers[k].stage = BuyStage::Served {
                            since,
                            handed: true,
                        };
                        let Some(s) = self.stalls.iter_mut().find(|s| s.who == b.of) else {
                            continue;
                        };
                        let want = FISH_EACH[0]
                            + (mix((&b.id, day, "fish_each"))
                                % u64::from(FISH_EACH[1] - FISH_EACH[0] + 1))
                                as u32;
                        let took = want.min(s.fish);
                        s.fish -= took;
                        s.sold += took;
                        self.sold += took;
                        self.buyers[k].took = took;
                        self.triggers.push((b.of, "hand_over"));
                        self.said.push((b.of, s.stand(), BarkLine::ThereYouAre));
                        events.push(StoryEvent {
                            kind: "buy".into(),
                            actor: Some(b.who),
                            target: Some(b.of),
                            item: "fish".into(),
                            amount: f64::from(took),
                            ..Default::default()
                        });
                    }
                    if now - since >= SERVE_S {
                        self.buyers[k].stage = BuyStage::Back { since: now };
                    }
                }
                BuyStage::Back { since } => {
                    if flat(p, b.from) < 1.0 || now - since > BACK_MOST_S {
                        home.push(k);
                    }
                }
            }
        }
        for k in home.into_iter().rev() {
            let b = self.buyers.remove(k);
            self.left.push(b.who);
        }
    }

    /// Where `who` goes and what it does there.
    pub fn goal_of(&self, who: Entity) -> Option<Goal> {
        if let Some(s) = self.stall(who) {
            let head = |e: Entity| self.at.get(&e).map(|p| *p + DVec3::Y * 1.5);
            return Some(match s.step {
                Step::ToStall { .. } => Goal {
                    at: s.stand(),
                    face: None,
                    look: None,
                    params: ["", ""],
                },
                Step::Selling { cries, .. } => {
                    let up = self
                        .buyers
                        .iter()
                        .filter(|b| b.of == who)
                        .find(|b| matches!(b.stage, BuyStage::Served { .. }))
                        .or_else(|| {
                            self.buyers
                                .iter()
                                .filter(|b| b.of == who && b.stage == BuyStage::Waiting)
                                .min_by_key(|b| b.slot)
                        });
                    let calling = cries < CRIES && s.fish > 0;
                    let look = up
                        .and_then(|b| head(b.who))
                        .or_else(|| (!calling).then(|| s.board() + DVec3::Y * BOARD_TALL_M));
                    Goal {
                        at: s.stand(),
                        face: Some(s.inland),
                        look,
                        params: [if up.is_some() { "sell" } else { "chop" }, ""],
                    }
                }
                Step::ToRack { .. } => {
                    let (_, at, _) = s.rack?;
                    Goal {
                        at,
                        face: None,
                        look: None,
                        params: ["carry_sack", ""],
                    }
                }
                Step::Hanging { .. } | Step::Mending { .. } => {
                    let (_, at, face) = s.rack?;
                    Goal {
                        at,
                        face: Some(face),
                        look: Some(at + face * NET_REACH_M + DVec3::Y * 1.2),
                        params: [
                            if matches!(s.step, Step::Mending { .. }) {
                                "mend"
                            } else {
                                ""
                            },
                            "",
                        ],
                    }
                }
            });
        }
        let b = self.buyer(who)?;
        let s = self.stall(b.of);
        Some(match b.stage {
            BuyStage::Back { .. } => Goal {
                at: b.from,
                face: None,
                look: None,
                params: ["basket", ""],
            },
            _ => {
                let fisher = s.map(|s| s.stand()).unwrap_or(b.place).with_y(b.place.y);
                let face = (fisher - b.place).with_y(0.0).normalize_or_zero();
                Goal {
                    at: b.place,
                    face: (!matches!(b.stage, BuyStage::Coming { .. }) && face != DVec3::ZERO)
                        .then_some(face),
                    look: self.at.get(&b.of).map(|p| *p + DVec3::Y * 1.5),
                    params: ["basket", ""],
                }
            }
        })
    }

    /// The boards with the fish on them, and the nets hung on the racks.
    pub(crate) fn show(&mut self, street: &Street, commands: &mut Commands) {
        let now = self.now;
        // Boards.
        let want: Vec<(Entity, u32)> = self
            .stalls
            .iter()
            .filter(|s| s.selling())
            .map(|s| (s.who, s.fish.min(12)))
            .collect();
        self.boards.retain(|(who, root, shown)| {
            let keep = want.iter().any(|w| w.0 == *who && w.1 == *shown);
            if !keep && let Ok(mut ec) = commands.get_entity(*root) {
                ec.despawn();
            }
            keep
        });
        for (who, n) in want {
            if self.boards.iter().any(|b| b.0 == who) {
                continue;
            }
            let Some(s) = self.stall(who) else { continue };
            let root = draw_board(commands, s.board(), s.inland, n);
            self.boards.push((who, root, n));
        }
        // Guts on the ground.
        let lying: Vec<DVec3> = self.scraps(now).collect();
        self.guts.retain(|(at, e)| {
            let keep = lying.iter().any(|l| l.distance(*at) < 1e-6);
            if !keep && let Ok(mut ec) = commands.get_entity(*e) {
                ec.despawn();
            }
            keep
        });
        for at in lying {
            if self.guts.iter().any(|g| g.0.distance(at) < 1e-6) {
                continue;
            }
            let red = StandardMaterial::hex(0x8c2f2a).with_roughness(0.35);
            let root = commands
                .spawn((Name::new("guts"), Transform::from_translation(at)))
                .id();
            for (k, (dx, dz)) in [(0.0, 0.0), (0.09, 0.05), (-0.06, 0.08), (0.03, -0.09)]
                .into_iter()
                .enumerate()
            {
                commands.spawn((
                    Transform {
                        translation: DVec3::new(dx, 0.02, dz),
                        rotation: Quat::from_rotation_y(k as f32 * 1.3),
                        scale: Vec3::new(0.16, 0.05, 0.09),
                    },
                    MeshRenderer::new(
                        Shape::Sphere {
                            radius: 0.5,
                            segments: 8,
                        },
                        red,
                    ),
                    ChildOf(root),
                ));
            }
            self.guts.push((at, root));
        }
        // Nets.
        let up: Vec<usize> = self
            .nets
            .iter()
            .filter(|n| now - n.since >= HANG_UP_S)
            .map(|n| n.rack)
            .collect();
        self.net_roots.retain(|(k, root)| {
            let keep = up.contains(k);
            if !keep && let Ok(mut ec) = commands.get_entity(*root) {
                ec.despawn();
            }
            keep
        });
        for k in up {
            if self.net_roots.iter().any(|n| n.0 == k) {
                continue;
            }
            let Some(p) = street.pieces.get(k) else {
                continue;
            };
            let root = draw_net(commands, p);
            self.net_roots.push((k, root));
        }
    }
}

/// A board on trestles at `at` (its middle on the ground), `inland` its local +Z (the
/// buyers' side), with `fish` laid out on it.
fn draw_board(commands: &mut Commands, at: DVec3, inland: DVec3, fish: u32) -> Entity {
    let wood = StandardMaterial::hex(0x7a5c3e).with_roughness(0.85);
    let wet = StandardMaterial::hex(0x5e4a36).with_roughness(0.55);
    let scale = StandardMaterial::hex(0xa9b4ba)
        .with_roughness(0.28)
        .with_metallic(0.35);
    let back = StandardMaterial::hex(0x46525a).with_roughness(0.4);
    let yaw = inland.x.atan2(inland.z) as f32;
    let root = commands
        .spawn((
            Name::new("fish board"),
            Transform {
                translation: at,
                rotation: Quat::from_rotation_y(yaw),
                ..Default::default()
            },
        ))
        .id();
    let part = |commands: &mut Commands, shape: Shape, mat: &StandardMaterial, t: Transform| {
        commands.spawn((t, MeshRenderer::new(shape, *mat), ChildOf(root)));
    };
    let [hx, hz] = BOARD_HALF_M;
    let top = BOARD_TALL_M;
    part(
        commands,
        Shape::Cuboid {
            size: [(hx * 2.0) as f32, 0.04, (hz * 2.0) as f32],
        },
        &wet,
        Transform::from_translation(DVec3::new(0.0, top - 0.02, 0.0)),
    );
    // Two trestles, each an A of legs.
    for x in [-hx + 0.1, hx - 0.1] {
        for z in [-1.0, 1.0] {
            part(
                commands,
                Shape::Cuboid {
                    size: [0.045, (top - 0.04) as f32, 0.045],
                },
                &wood,
                Transform {
                    translation: DVec3::new(x, (top - 0.04) * 0.5, z * (hz - 0.06)),
                    rotation: Quat::from_rotation_x(z as f32 * 0.16),
                    ..Default::default()
                },
            );
        }
        part(
            commands,
            Shape::Cuboid {
                size: [0.05, 0.05, (hz * 2.0 - 0.1) as f32],
            },
            &wood,
            Transform::from_translation(DVec3::new(x, top - 0.08, 0.0)),
        );
    }
    // The fish, heads to the buyers, in rows along the board.
    for i in 0..fish {
        let (col, row) = (i % 4, i / 4);
        let x = -hx + 0.14 + f64::from(col) * 0.27 + if row % 2 == 1 { 0.06 } else { 0.0 };
        let z = -0.12 + f64::from(row) * 0.12 - 0.12 * (f64::from(row) / 3.0).floor();
        let y = top + 0.03 + 0.04 * (f64::from(row) / 3.0).floor();
        let turn = ((i * 37 % 11) as f32 - 5.0) * 0.04;
        part(
            commands,
            Shape::Sphere {
                radius: 0.5,
                segments: 10,
            },
            &scale,
            Transform {
                translation: DVec3::new(x, y, z),
                rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 + turn),
                scale: Vec3::new(0.11, 0.06, 0.36),
            },
        );
        // The dark back along the top.
        part(
            commands,
            Shape::Sphere {
                radius: 0.5,
                segments: 8,
            },
            &back,
            Transform {
                translation: DVec3::new(x, y + 0.018, z),
                rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 + turn),
                scale: Vec3::new(0.06, 0.032, 0.31),
            },
        );
    }
    // The fish box on the ground beside it.
    part(
        commands,
        Shape::Cuboid {
            size: [0.42, 0.24, 0.34],
        },
        &wood,
        Transform::from_translation(DVec3::new(hx + 0.35, 0.12, -0.1)),
    );
    root
}

/// A net hung across a rack's middle, the corks along its head.
fn draw_net(commands: &mut Commands, p: &crate::street::Piece) -> Entity {
    let net = StandardMaterial::hex(0x34423a).with_roughness(1.0);
    let cork = StandardMaterial::hex(0xc29a62).with_roughness(0.9);
    let lead = StandardMaterial::hex(0x55585a).with_roughness(0.6);
    let root = commands
        .spawn((
            Name::new("net drying"),
            Transform {
                translation: p.at,
                rotation: Quat::from_rotation_y(p.yaw),
                ..Default::default()
            },
        ))
        .id();
    let cuboid = |commands: &mut Commands, size: [f32; 3], mat: &StandardMaterial, c: DVec3| {
        commands.spawn((
            Transform::from_translation(c),
            MeshRenderer::new(Shape::Cuboid { size }, *mat),
            ChildOf(root),
        ));
    };
    let w = (p.half.x * 2.0 * 0.9).max(0.6);
    let head = (p.tall * 0.92).clamp(1.2, 2.2);
    let foot = 0.35_f64.min(head - 0.6);
    let cols = ((w / 0.11) as usize).max(4);
    let rows = (((head - foot) / 0.11) as usize).max(4);
    for i in 0..=cols {
        let x = -w * 0.5 + w * i as f64 / cols as f64;
        // A little sag between the head rope's ties.
        let sag = 0.05 * (std::f64::consts::PI * i as f64 / cols as f64).sin();
        let h = head - foot - sag;
        cuboid(
            commands,
            [0.01, h as f32, 0.01],
            &net,
            DVec3::new(x, foot + h * 0.5, 0.0),
        );
    }
    for j in 0..=rows {
        let y = foot + (head - foot) * j as f64 / rows as f64;
        cuboid(
            commands,
            [w as f32, 0.01, 0.01],
            &net,
            DVec3::new(0.0, y, 0.0),
        );
    }
    let floats = ((w / 0.3) as usize).max(2);
    for i in 0..=floats {
        let x = -w * 0.5 + w * i as f64 / floats as f64;
        cuboid(
            commands,
            [0.07, 0.05, 0.05],
            &cork,
            DVec3::new(x, head, 0.0),
        );
        cuboid(
            commands,
            [0.03, 0.03, 0.03],
            &lead,
            DVec3::new(x, foot, 0.0),
        );
    }
    root
}

/// Off with the landing's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in PARAMS {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// What one at the landing (selling, buying, at the rack) wants this step.
pub(crate) fn catch_want(
    c: &Catch,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = c.goal_of(a.me)?;
    if let Some(an) = anim {
        for p in PARAMS {
            let v = if g.params.contains(&p) { 1.0 } else { 0.0 };
            if an.values.get(p).copied().unwrap_or(0.0) != v {
                an.set(p, v);
            }
        }
    }
    Some(Want {
        activity: Activity::Catch,
        at: Some(g.at),
        facing: g.face.map(|f| f.as_vec3()),
        look: g.look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::street::{Piece, PlanPiece};

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn rack_street() -> Street {
        let mut s = Street::default();
        s.add(Piece::new(
            &PlanPiece {
                kind: PieceKind::NetRack,
                at: DVec3::new(8.0, 0.0, -2.0),
                yaw: 0.0,
                half: DVec2::new(1.2, 0.15),
                tall: 1.9,
            },
            None,
        ));
        s
    }

    fn folk(n: u32, house: &str, pos: DVec3) -> Folk {
        Folk {
            who: e(n),
            id: format!("f{n}"),
            pos,
            house: house.into(),
            free: true,
            calm: true,
            child: false,
        }
    }

    /// Walks everyone toward their goal.
    fn walk(c: &Catch, town: &mut [Folk], dt: f64) {
        for f in town.iter_mut() {
            if let Some(g) = c.goal_of(f.who) {
                let d = (g.at - f.pos).with_y(0.0);
                f.pos += d.normalize_or_zero() * d.length().min(1.4 * dt);
            }
        }
    }

    #[test]
    fn the_catch_is_laid_out_cried_sold_and_the_net_hung_on_the_rack() {
        let st = rack_street();
        let mut c = Catch {
            buy_in_100: Some(100),
            ..Default::default()
        };
        // The fisher at the landing (water toward +Z), six households up the street.
        let landing = DVec3::new(0.0, 0.0, 5.0);
        let mut town = vec![folk(1, "h.fisher", landing)];
        for n in 2..=7 {
            town.push(folk(
                n,
                &format!("h.{n}"),
                DVec3::new(n as f64 * 4.0 - 10.0, 0.0, -14.0),
            ));
        }
        let landed = [Landed {
            who: e(1),
            id: "f1".into(),
            landing,
            mooring: DVec3::new(0.0, 0.0, 7.5),
            fish: 2,
        }];
        let mut events = Vec::new();
        let (mut now, mut total_h) = (0.0, 100.0);
        let (mut most_waiting, mut tossed, mut gutting, mut cried) = (0, 0, false, false);
        let mut first = true;
        while now < 900.0 {
            let l: &[Landed] = if first { &landed } else { &[] };
            first = false;
            c.tend(
                &town,
                l,
                &st,
                |_| true,
                true,
                3,
                11.0,
                total_h,
                now,
                &mut events,
            );
            walk(&c, &mut town, 0.5);
            most_waiting = most_waiting.max(
                c.buyers
                    .iter()
                    .filter(|b| matches!(b.stage, BuyStage::Waiting | BuyStage::Served { .. }))
                    .count(),
            );
            for t in c.triggers.drain(..) {
                tossed += usize::from(t.1 == "toss_scrap");
            }
            cried |= c.said.drain(..).any(|s| s.2 == BarkLine::FreshFish);
            gutting |= c.goal_of(e(1)).is_some_and(|g| g.params[0] == "chop");
            now += 0.5;
            total_h += 0.5 * 30.0 / 3600.0;
        }
        assert!(cried, "the catch cried");
        assert!(most_waiting >= 2, "a knot of buyers: {most_waiting}");
        let bought: f64 = events
            .iter()
            .filter(|e| e.kind == "buy")
            .map(|e| e.amount)
            .sum();
        assert_eq!(bought, f64::from(2 * FISH_PER_LANDED), "all sold");
        assert_eq!(c.sold, 2 * FISH_PER_LANDED);
        assert!(events.iter().any(|e| e.kind == "fish_sold"));
        assert!(
            gutting && tossed >= 1,
            "gutted and threw the guts: {tossed}"
        );
        // The net on the rack, and the fisher let go after mending it.
        assert_eq!(c.nets.len(), 1);
        assert_eq!(c.nets[0].rack, 0);
        assert!(events.iter().any(|e| e.kind == "net_hung"));
        assert!(c.stalls.is_empty() && c.buyers.is_empty(), "all done");
        let left = c.let_go();
        assert!(left.contains(&e(1)), "the fisher let go");
        // Taken down the next morning.
        c.tend(
            &town,
            &[],
            &st,
            |_| true,
            true,
            4,
            6.0,
            total_h,
            now,
            &mut events,
        );
        assert!(c.nets.is_empty());
    }

    #[test]
    fn the_buyers_stand_in_a_knot_before_the_board_facing_the_fisher() {
        let s = Stall {
            who: e(1),
            id: "f1".into(),
            landing: DVec3::ZERO,
            inland: DVec3::NEG_Z,
            side: DVec3::new(-1.0, 0.0, 0.0),
            fish: 3,
            sold: 0,
            step: Step::ToStall { since: 0.0 },
            floor: 0.0,
            sell_until_h: 1.0,
            rack: None,
            scrap: None,
            asked_at: 0,
        };
        let places: Vec<DVec3> = (0..BUYERS_MOST).map(|k| s.place(k)).collect();
        for (i, a) in places.iter().enumerate() {
            assert!(
                -a.z >= QUEUE_IN_M - 1e-9,
                "on the land side of the board: {a}"
            );
            for b in &places[i + 1..] {
                assert!(flat(*a, *b) >= 0.6, "not on each other: {a} {b}");
            }
        }
        // The board's near edge is at Animation's bench distance before the fisher.
        let near = -(s.board().z) - BOARD_HALF_M[1];
        assert!((near - (STAND_IN_M + BENCH_AHEAD_M)).abs() < 1e-9);
    }

    #[test]
    fn in_the_rain_or_with_nothing_caught_the_net_goes_straight_to_the_rack() {
        let st = rack_street();
        let mut c = Catch::default();
        let landing = DVec3::new(0.0, 0.0, 5.0);
        let town = vec![folk(1, "h.fisher", landing)];
        let landed = [Landed {
            who: e(1),
            id: "f1".into(),
            landing,
            mooring: DVec3::new(0.0, 0.0, 7.5),
            fish: 0,
        }];
        let mut events = Vec::new();
        c.tend(
            &town,
            &landed,
            &st,
            |_| true,
            true,
            3,
            11.0,
            50.0,
            0.0,
            &mut events,
        );
        assert!(matches!(c.stalls[0].step, Step::ToRack { .. }));
        // No rack in reach: nothing at all.
        let mut c = Catch::default();
        c.tend(
            &town,
            &landed,
            &Street::default(),
            |_| true,
            true,
            3,
            11.0,
            50.0,
            0.0,
            &mut events,
        );
        assert!(c.stalls.is_empty());
    }
}
