//! Shops open onto the street. In the morning the shopkeeper comes out, lets the shutter beside
//! the door down into a board on its brackets (the upper half raised into a pent over it) and
//! lays the wares out on it; through the morning it stands by its board crying to those who
//! pass, households send someone round for the day's bread or what they need, passers-by stop
//! to look the wares over and some buy; at the end of the day the wares go in and the shutter
//! comes up again.
//!
//! * **The shops.** The workplace of anyone who sells for a living (trade `merchant`, else
//!   `baker`) with a way out to the street ([`Front`]): the board on whichever side of the door
//!   has room for it ([`BOARD_ALONG_M`], away from the woodpile when the shop is a home too).
//!   What it sells ([`Ware`]): the baker bread, a stallholder by trade its own ware, any other
//!   shop one of the shop wares by its lot.
//! * **Opening.** On working days, out of the rain, from its hour ([`OPEN_H`], the baker
//!   earlier, [`BAKER_OPEN_H`]) while the keeper is at work: it comes out to its board, lets
//!   it down (trigger `open_shutter`; story word `shop_open`) and lays the wares out in
//!   [`LAYS`] goes (trigger `lay_out`, [`LAY_S`] apart).
//! * **Tending.** Until [`TEND_UNTIL_H`] (the baker until it shuts) it stands at the end of its
//!   board facing the street and calls to whoever passes within [`CRY_M`] ("What d'ye lack?",
//!   [`BarkLine::WhatDyeLack`], trigger `cry_wares`, every [`CRY_S`]); later it keeps to its
//!   counter inside and comes out when a buyer at the board calls "Shop!"
//!   ([`BarkLine::ShopCall`]). It lays out more when the board runs low ([`RESTOCK_AT`]).
//! * **Buyers.** A household near a shop ([`SHOP_M`]) sends someone free at home round on some
//!   days ([`Ware::buy_in_100`], the bread most mornings) at an hour of its own; one passing in
//!   its free hours within [`BROWSE_M`] of an open board may stop ([`BROWSE_IN_100`]) and look
//!   the wares over ([`BROWSE_S`]), and some of them buy ([`BUY_IN_100`]). They stand along the
//!   board, the later ones behind; one at a time they are served ([`SERVE_S`]; trigger `serve_board`
//!   on the keeper at its start, the ware handed at [`HANDED_AT`] of it, then `pay` on the
//!   buyer; [`BarkLine::ThereYouAre`]), and walk off
//!   with it (param `carry_loaf` for bread, else `carry_parcel`). Story word `buy` {actor the
//!   buyer, target the keeper, item the ware, place the shop}.
//! * **Shutting.** At its hour ([`CLOSE_H`], the baker's at noon, [`BAKER_CLOSE_H`]), when
//!   its work is over, or at once when it rains, the keeper comes out and takes the wares in
//!   (trigger `take_in`) and puts the shutter up (story word `shop_shut`).
//!
//! The shops of the medieval and early modern town were rooms open to the street through a wide
//! window whose shutters were hinged top and bottom: by day the lower let down onto brackets as
//! a stall-board for the wares and the upper was propped up as a pent over it, and the
//! shopkeeper or the apprentice stood at it calling to passers-by "What d'ye lack?" (Salzman,
//! *English Life in the Middle Ages*, 1926; Keene, "Sites of Desire: Shops, Selds and
//! Wardrobes in London and Other English Cities, 1100-1550", 2006; Stow's *Survey of London*
//! and the city comedies for the cry). The baker sold the night's bread in the morning. In the
//! games: the shopfronts of Kingdom Come: Deliverance's towns and the Witcher 3's Novigrad.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The board's middle this far along the wall from the door's middle (m), this long and deep
/// (m), its top this high (m).
pub const BOARD_ALONG_M: f64 = 1.5;
pub const BOARD_LEN_M: f64 = 1.5;
pub const BOARD_DEEP_M: f64 = 0.4;
pub const BOARD_TOP_M: f64 = 0.86;
/// The keeper stands this far short of the board's end (m, along the wall), the board running
/// on to its right as it faces the street (the hands' reach in the keeper's own cues), and
/// this far out.
pub const KEEPER_ALONG_M: f64 = 0.2;
pub const KEEPER_OUT_M: f64 = 0.55;
/// The first wares laid lie this far to the keeper's right (m) and this far out from the wall,
/// the rest further along in two rows.
pub const LAID_RIGHT_M: [f64; 3] = [0.36, 0.58, 0.8];
pub const LAID_OUT_M: f64 = 0.22;
/// In a lay, the ware is down this far into it (s); in a serve or a take, up off the board.
pub const LAID_AT_S: f64 = 1.05;
pub const LIFTED_AT_S: f64 = 0.95;
/// The board swings down from standing against the wall between these (s into its cue).
pub const SWING_S: [f64; 2] = [0.4, 1.0];
/// Buyers stand this far out from the wall (m), along the board, the later ones a row behind.
pub const BUYER_OUT_M: f64 = 1.05;
pub const BUYER_BEHIND_M: f64 = 0.75;
pub const SLOTS: usize = 5;
/// Opening (h, between, each shop its own each day), the baker's; shutting.
pub const OPEN_H: [f64; 2] = [6.6, 7.4];
pub const BAKER_OPEN_H: [f64; 2] = [6.1, 6.5];
pub const CLOSE_H: [f64; 2] = [17.0, 17.4];
pub const BAKER_CLOSE_H: [f64; 2] = [11.6, 11.9];
/// The keeper stands out at its board until this hour (h), the baker all its hours.
pub const TEND_UNTIL_H: f64 = 11.5;
/// Letting the board down (s), then the wares laid out in this many goes, this far apart (s);
/// taking them in, the same.
pub const DOWN_S: f64 = 1.4;
pub const LAYS: u8 = 3;
pub const LAY_S: f64 = 2.2;
/// The wares on a full board; it lays out more at this few.
pub const STOCK: u8 = 9;
pub const RESTOCK_AT: u8 = 3;
/// It calls to passers this near (m), this often (s, between).
pub const CRY_M: f64 = 9.0;
pub const CRY_S: [f64; 2] = [16.0, 28.0];
/// Households this near a shop (m) buy there.
pub const SHOP_M: f64 = 70.0;
/// One passing this near an open board (m) may stop, this many in a hundred, to look this long
/// (s, between); this many in a hundred of them buy.
pub const BROWSE_M: f64 = 6.0;
pub const BROWSE_IN_100: u64 = 35;
pub const BROWSE_S: [f64; 2] = [6.0, 14.0];
pub const BUY_IN_100: u64 = 40;
/// Serving one (s), the thing handed over this far into it.
pub const SERVE_S: f64 = 4.5;
pub const HANDED_AT: f64 = 0.6;
/// A buyer at the board with no keeper out calls after this (s) and gives up after this (s).
pub const CALL_AFTER_S: f64 = 3.0;
pub const KEEPER_WAIT_S: f64 = 40.0;
/// At its place within this (m); gives up getting there after this (s); let go walking off
/// after this (s).
pub const THERE_M: f64 = 0.6;
pub const COME_MOST_S: f64 = 60.0;
pub const BACK_MOST_S: f64 = 40.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// What a shop sells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ware {
    Bread,
    Cloth,
    Candles,
    Pots,
    Shoes,
    Cheese,
    Fish,
    Meat,
    Greens,
    Baskets,
}

impl Ware {
    pub const ALL: [Ware; 10] = [
        Ware::Bread,
        Ware::Cloth,
        Ware::Candles,
        Ware::Pots,
        Ware::Shoes,
        Ware::Cheese,
        Ware::Fish,
        Ware::Meat,
        Ware::Greens,
        Ware::Baskets,
    ];
    /// What a shop with no ware of its own sells, by its lot.
    const SHOP: [Ware; 5] = [
        Ware::Cloth,
        Ware::Candles,
        Ware::Pots,
        Ware::Shoes,
        Ware::Baskets,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Ware::Bread => "bread",
            Ware::Cloth => "cloth",
            Ware::Candles => "candles",
            Ware::Pots => "pots",
            Ware::Shoes => "shoes",
            Ware::Cheese => "cheese",
            Ware::Fish => "fish",
            Ware::Meat => "meat",
            Ware::Greens => "greens",
            Ware::Baskets => "baskets",
        }
    }

    pub fn from_name(name: &str) -> Option<Ware> {
        Ware::ALL.into_iter().find(|w| w.name() == name)
    }

    /// What the shop `room` sells: bread for a baker, the keeper's own ware (its group
    /// `ware.<it>`), else one of the shop wares by the room's lot.
    pub fn of(baker: bool, own: Option<&str>, room: &str) -> Ware {
        if baker {
            return Ware::Bread;
        }
        own.and_then(Ware::from_name)
            .unwrap_or(Ware::SHOP[(mix((room, "ware")) % Ware::SHOP.len() as u64) as usize])
    }

    /// In a hundred, the days a household near sends round for some.
    pub fn buy_in_100(self) -> u64 {
        match self {
            Ware::Bread => 60,
            Ware::Fish | Ware::Meat | Ware::Greens | Ware::Cheese => 30,
            _ => 12,
        }
    }

    /// The param a buyer carries it home by.
    pub fn carry(self) -> &'static str {
        match self {
            Ware::Bread => "carry_loaf",
            _ => "carry_parcel",
        }
    }
}

/// A shop's front on the street: the door's ground point and the way out of it, the board's
/// side (+1 the door's right as one comes out), what it sells.
#[derive(Debug, Clone, PartialEq)]
pub struct Front {
    pub room: String,
    pub door: DVec3,
    pub out: DVec3,
    pub side: f64,
    pub ware: Ware,
}

impl Front {
    /// On the ground at the foot of the wall, `along` the wall from the door's middle (toward
    /// the board) and `out` from it.
    pub fn at(door: DVec3, out: DVec3, side: f64, along: f64, from_wall: f64) -> DVec3 {
        let right = DVec3::new(-out.z, 0.0, out.x);
        door - out * crate::chores::DOOR_OUT_M + right * side * along + out * from_wall
    }

    fn here(&self, along: f64, from_wall: f64) -> DVec3 {
        Self::at(self.door, self.out, self.side, along, from_wall)
    }

    /// The ground under the board's middle.
    pub fn board(&self) -> DVec3 {
        self.here(BOARD_ALONG_M, BOARD_DEEP_M * 0.5)
    }

    /// How far along the wall the keeper stands: at the board's end with the board on its
    /// right as it faces the street (the door's right is +along on side +1).
    pub fn keeper_along(side: f64) -> f64 {
        BOARD_ALONG_M - side.signum() * (BOARD_LEN_M * 0.5 + KEEPER_ALONG_M)
    }

    /// `right` to the keeper's right of its place along the wall, `from_wall` out.
    fn by_keeper(&self, right: f64, from_wall: f64) -> DVec3 {
        self.here(Self::keeper_along(self.side) + self.side * right, from_wall)
    }

    /// Where the keeper stands.
    pub fn stand(&self) -> DVec3 {
        self.by_keeper(0.0, KEEPER_OUT_M)
    }

    /// A buyer's place: before the board where the keeper hands over, on along it, then a row
    /// behind.
    pub fn slot(&self, k: usize) -> DVec3 {
        let (right, row) = match k {
            0 => (0.6, 0),
            1 => (1.2, 0),
            2 => (1.8, 0),
            3 => (0.9, 1),
            _ => (1.5, 1),
        };
        self.by_keeper(right, BUYER_OUT_M + BUYER_BEHIND_M * f64::from(row))
    }

    /// The wares on the board (to look at).
    pub fn wares(&self) -> DVec3 {
        self.board() + DVec3::Y * (BOARD_TOP_M + 0.08)
    }

    /// The points that must be clear for a board on `side` (the wall's run under it, the
    /// keeper's place, the buyers').
    pub fn needs(door: DVec3, out: DVec3, side: f64) -> [DVec3; 6] {
        let at = |a: f64, o: f64| Self::at(door, out, side, a, o);
        [
            at(BOARD_ALONG_M, 0.35),
            at(BOARD_ALONG_M - BOARD_LEN_M * 0.5, 0.6),
            at(BOARD_ALONG_M + BOARD_LEN_M * 0.5, 0.6),
            at(Self::keeper_along(side), KEEPER_OUT_M),
            at(BOARD_ALONG_M, BUYER_OUT_M),
            at(BOARD_ALONG_M, BUYER_OUT_M + BUYER_BEHIND_M),
        ]
    }
}

/// One who sells from a shop, this step (from the planner).
#[derive(Debug, Clone)]
pub struct Keeper {
    pub who: Entity,
    pub id: String,
    /// The shop (its work room).
    pub room: String,
    pub pos: DVec3,
    /// At its work now (its block's work at the shop).
    pub at_work: bool,
    /// Awake, calm and not taken up by anything else.
    pub calm: bool,
}

/// Someone who might buy, this step (from the planner).
#[derive(Debug, Clone)]
pub struct Shopper {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    pub home: String,
    /// At home and at leisure (may be sent round).
    pub at_home: bool,
    /// Out of doors in its free hours (may stop at a board it passes).
    pub passing: bool,
    /// Calm and not taken up by anything else.
    pub free: bool,
    pub child: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeepStage {
    /// Inside at its counter (not held).
    Inside,
    /// Going out to its board (to open, to shut, to serve).
    Going,
    /// Letting the board down and laying out (since, goes laid).
    Opening { since: f64, laid: u8 },
    /// Stood at its board.
    Tending,
    /// Taking the wares in and the shutter up (since, goes taken).
    Closing { since: f64, took: u8 },
}

/// A shop this step.
#[derive(Debug, Clone, PartialEq)]
pub struct Shop {
    pub room: String,
    pub keeper: Entity,
    pub ware: Ware,
    /// The board let down (else the shutter up).
    pub open: bool,
    /// Wares on the board.
    pub stock: u8,
    pub stage: KeepStage,
    /// Going out to shut, not to open or serve.
    pub shutting: bool,
    pub since: f64,
    next_cry: f64,
    /// The day it last opened.
    opened: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuyStage {
    Coming {
        since: f64,
    },
    /// At the board, since when; looking until (a passer-by).
    Waiting {
        since: f64,
        until: f64,
    },
    Served {
        since: f64,
        handed: bool,
    },
    Back {
        since: f64,
    },
}

/// One come to a shop.
#[derive(Debug, Clone, PartialEq)]
pub struct Buyer {
    pub who: Entity,
    pub id: String,
    pub room: String,
    pub slot: usize,
    /// Where it came from (and goes back to, sent round from home).
    pub from: DVec3,
    /// Sent round (else a passer-by).
    pub sent: bool,
    /// Will buy (a passer-by may only look).
    pub buys: bool,
    pub stage: BuyStage,
    called: bool,
}

/// The town's shops, their keepers and buyers.
#[derive(Resource, Debug, Default)]
pub struct Shops {
    /// No shop opens (the shutters stay up).
    pub quiet: bool,
    /// Households sending round, in a hundred (instead of [`Ware::buy_in_100`]); passers-by
    /// stopping (instead of [`BROWSE_IN_100`]).
    pub buy_in_100: Option<u64>,
    pub browse_in_100: Option<u64>,
    /// The shops' fronts by room (`None`: no way out found, or no room for a board).
    pub fronts: HashMap<String, Option<Front>>,
    pub shops: Vec<Shop>,
    pub buyers: Vec<Buyer>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    /// Sent round or stopped today: (who or household, room).
    done: Vec<(String, String)>,
    day: u64,
    /// Drawn: each front's root and what it shows (the board's swing in eighths, wares).
    drawn: HashMap<String, (Entity, u8, u8)>,
    now: f64,
}

impl Shops {
    pub fn keeper(&self, who: Entity) -> Option<&Shop> {
        self.shops
            .iter()
            .find(|s| s.keeper == who && s.stage != KeepStage::Inside)
    }

    pub fn buyer(&self, who: Entity) -> Option<&Buyer> {
        self.buyers.iter().find(|b| b.who == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.keeper(who).is_some() || self.buyer(who).is_some()
    }

    /// A keeper stood at its board with nobody there to serve.
    pub fn idle_keeper(&self, who: Entity) -> bool {
        self.keeper(who).is_some_and(|s| {
            s.stage == KeepStage::Tending
                && !self.buyers.iter().any(|b| {
                    b.room == s.room
                        && matches!(b.stage, BuyStage::Waiting { .. } | BuyStage::Served { .. })
                })
        })
    }

    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The rooms whose fronts are not known yet.
    pub fn unknown<'a>(&'a self, rooms: &'a [String]) -> impl Iterator<Item = &'a str> + 'a {
        rooms
            .iter()
            .filter(|r| !self.fronts.contains_key(r.as_str()))
            .map(String::as_str)
    }

    pub fn open_hour(room: &str, day: u64, ware: Ware) -> f64 {
        let span = if ware == Ware::Bread {
            BAKER_OPEN_H
        } else {
            OPEN_H
        };
        between(mix((room, day, "open")), span)
    }

    pub fn close_hour(room: &str, day: u64, ware: Ware) -> f64 {
        let span = if ware == Ware::Bread {
            BAKER_CLOSE_H
        } else {
            CLOSE_H
        };
        between(mix((room, day, "shut")), span)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        keepers: &[Keeper],
        folk: &[Shopper],
        day: u64,
        hour: f64,
        working_day: bool,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.now = now;
        if self.day != day {
            self.day = day;
            self.done.clear();
        }
        let said =
            |kind: &str, who: Entity, target: Option<Entity>, item: &str, place: &str| StoryEvent {
                kind: kind.into(),
                actor: Some(who),
                target,
                item: item.into(),
                place: place.into(),
                ..Default::default()
            };
        // The shops: one to each keeper with a front.
        for k in keepers {
            let Some(Some(f)) = self.fronts.get(&k.room) else {
                continue;
            };
            if !self.shops.iter().any(|s| s.room == k.room) {
                self.shops.push(Shop {
                    room: k.room.clone(),
                    keeper: k.who,
                    ware: f.ware,
                    open: false,
                    stock: 0,
                    stage: KeepStage::Inside,
                    shutting: false,
                    since: now,
                    next_cry: now,
                    opened: None,
                });
            }
        }
        let keeper_of = |who: Entity| keepers.iter().find(|k| k.who == who);
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        // The keepers: opening, tending, serving, shutting.
        for s in &mut self.shops {
            let Some(Some(f)) = self.fronts.get(&s.room) else {
                continue;
            };
            let k = keeper_of(s.keeper);
            let calm = k.is_some_and(|k| k.calm);
            let at_work = k.is_some_and(|k| k.at_work);
            let pos = k.map_or(f.stand(), |k| k.pos);
            let open_h = Self::open_hour(&s.room, day, s.ware);
            let close_h = Self::close_hour(&s.room, day, s.ware);
            let hours = working_day && (open_h..close_h).contains(&hour);
            let should_open = !self.quiet && fair && hours && at_work && s.opened != Some(day);
            let should_shut = s.open && (!fair || !hours || self.quiet);
            let waiting = self
                .buyers
                .iter()
                .any(|b| b.room == s.room && b.buys && matches!(b.stage, BuyStage::Waiting { .. }));
            let tend_until = if s.ware == Ware::Bread {
                close_h
            } else {
                TEND_UNTIL_H
            };
            let there = flat(pos, f.stand()) < THERE_M;
            if !calm {
                if s.stage != KeepStage::Inside {
                    // Called away: the board is left as it is.
                    s.stage = KeepStage::Inside;
                    self.left.push(s.keeper);
                }
                continue;
            }
            match s.stage {
                KeepStage::Inside => {
                    if should_shut {
                        s.stage = KeepStage::Going;
                        s.shutting = true;
                        s.since = now;
                    } else if should_open || (s.open && waiting && at_work) {
                        s.stage = KeepStage::Going;
                        s.shutting = false;
                        s.since = now;
                    }
                }
                KeepStage::Going => {
                    if there {
                        if s.shutting {
                            s.stage = KeepStage::Closing {
                                since: now,
                                took: 0,
                            };
                        } else if !s.open {
                            s.stage = KeepStage::Opening {
                                since: now,
                                laid: 0,
                            };
                            self.triggers.push((s.keeper, "open_shutter"));
                        } else {
                            s.stage = KeepStage::Tending;
                            s.next_cry = now + 4.0;
                        }
                    } else if now - s.since > COME_MOST_S {
                        s.stage = KeepStage::Inside;
                        self.left.push(s.keeper);
                    }
                }
                KeepStage::Opening { since, laid } => {
                    let t = now - since;
                    if !s.open && t >= DOWN_S {
                        s.open = true;
                        s.opened = Some(day);
                        events.push(said("shop_open", s.keeper, None, s.ware.name(), &s.room));
                    }
                    if laid < LAYS && t >= DOWN_S + LAY_S * f64::from(laid) {
                        self.triggers.push((s.keeper, "lay_out"));
                        let laid = laid + 1;
                        s.stock = (u32::from(STOCK) * u32::from(laid) / u32::from(LAYS)) as u8;
                        s.stage = KeepStage::Opening { since, laid };
                    } else if laid >= LAYS && t >= DOWN_S + LAY_S * f64::from(LAYS) {
                        s.stage = KeepStage::Tending;
                        s.next_cry = now + 2.0;
                    }
                    if should_shut {
                        s.stage = KeepStage::Closing {
                            since: now,
                            took: 0,
                        };
                    }
                }
                KeepStage::Tending => {
                    if should_shut {
                        s.stage = KeepStage::Closing {
                            since: now,
                            took: 0,
                        };
                        continue;
                    }
                    let serving = self.buyers.iter().any(|b| {
                        b.room == s.room
                            && (matches!(b.stage, BuyStage::Served { .. })
                                || (b.buys && matches!(b.stage, BuyStage::Waiting { .. })))
                    });
                    if !serving && (hour >= tend_until || !at_work) {
                        // In to the counter for the rest of the day.
                        s.stage = KeepStage::Inside;
                        self.left.push(s.keeper);
                        continue;
                    }
                    if s.stock <= RESTOCK_AT && !serving {
                        self.triggers.push((s.keeper, "lay_out"));
                        s.stock = STOCK;
                    }
                    // A call to whoever passes.
                    if now >= s.next_cry && !serving {
                        let passer = folk.iter().any(|p| {
                            p.passing
                                && flat(p.pos, f.board()) < CRY_M
                                && !self.buyers.iter().any(|b| b.who == p.who)
                        });
                        if passer {
                            self.said.push((s.keeper, pos, BarkLine::WhatDyeLack));
                            self.triggers.push((s.keeper, "cry_wares"));
                        }
                        s.next_cry = now + between(mix((&s.room, now.to_bits())), CRY_S);
                    }
                }
                KeepStage::Closing { since, took } => {
                    let t = now - since;
                    if took < LAYS && t >= LAY_S * f64::from(took) {
                        self.triggers.push((s.keeper, "take_in"));
                        let took = took + 1;
                        s.stock = s.stock.saturating_sub(STOCK / LAYS + 1);
                        s.stage = KeepStage::Closing { since, took };
                    } else if took >= LAYS && t >= LAY_S * f64::from(LAYS) {
                        s.stock = 0;
                        if s.open {
                            s.open = false;
                            self.triggers.push((s.keeper, "close_shutter"));
                            events.push(said("shop_shut", s.keeper, None, s.ware.name(), &s.room));
                        }
                        if t >= LAY_S * f64::from(LAYS) + DOWN_S {
                            s.stage = KeepStage::Inside;
                            s.shutting = false;
                            self.left.push(s.keeper);
                        }
                    }
                }
            }
        }
        // New buyers: sent round from home, or stopping in passing.
        let fronts: Vec<(String, Front, Entity, bool)> = self
            .shops
            .iter()
            .filter_map(|s| {
                let f = self.fronts.get(&s.room)?.clone()?;
                let selling = s.open && !matches!(s.stage, KeepStage::Closing { .. });
                Some((s.room.clone(), f, s.keeper, selling))
            })
            .collect();
        let mut homes: Vec<&str> = folk
            .iter()
            .filter(|f| !f.home.is_empty())
            .map(|f| f.home.as_str())
            .collect();
        homes.sort_unstable();
        homes.dedup();
        let sends = self.buy_in_100;
        for (room, f, keeper, selling) in &fronts {
            if !*selling {
                continue;
            }
            let used = |b: &Vec<Buyer>, k: usize| b.iter().any(|x| &x.room == room && x.slot == k);
            // Households near: one of them round at its own hour.
            for home in &homes {
                let key = (home.to_string(), room.clone());
                if self.done.contains(&key) {
                    continue;
                }
                let members: Vec<&Shopper> = folk.iter().filter(|p| p.home == *home).collect();
                let near = members.iter().any(|p| flat(p.pos, f.board()) < SHOP_M);
                if !near || members.iter().any(|p| p.who == *keeper) {
                    continue;
                }
                let odds = sends.unwrap_or(f.ware.buy_in_100());
                let open_h = Self::open_hour(room, day, f.ware);
                let close_h = Self::close_hour(room, day, f.ware);
                let at = open_h
                    + 0.15
                    + (close_h - open_h - 0.6)
                        * between(mix((home, room, day, "when")), [0.0, 1.0]);
                if hour < at {
                    continue;
                }
                self.done.push(key);
                if mix((home, room, day, "buys")) % 100 >= odds {
                    continue;
                }
                // The nearest free at home, a grown one before a child.
                let pick = members
                    .iter()
                    .filter(|p| p.at_home && p.free && !self.busy_now(p.who))
                    .min_by(|a, b| {
                        (a.child, flat(a.pos, f.board()))
                            .partial_cmp(&(b.child, flat(b.pos, f.board())))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                let Some(p) = pick else {
                    continue;
                };
                let Some(slot) = (0..SLOTS).find(|&k| !used(&self.buyers, k)) else {
                    continue;
                };
                self.buyers.push(Buyer {
                    who: p.who,
                    id: p.id.clone(),
                    room: room.clone(),
                    slot,
                    from: p.pos,
                    sent: true,
                    buys: true,
                    stage: BuyStage::Coming { since: now },
                    called: false,
                });
                events.push(said("to_shop", p.who, Some(*keeper), f.ware.name(), room));
            }
            // Passers-by.
            let browse = self.browse_in_100.unwrap_or(BROWSE_IN_100);
            for p in folk {
                if !p.passing
                    || !p.free
                    || p.who == *keeper
                    || flat(p.pos, f.board()) > BROWSE_M
                    || self.busy_now(p.who)
                {
                    continue;
                }
                let key = (p.id.clone(), room.clone());
                if self.done.contains(&key) {
                    continue;
                }
                self.done.push(key);
                if mix((&p.id, room, day, "browse")) % 100 >= browse {
                    continue;
                }
                let Some(slot) = (0..SLOTS).find(|&k| !used(&self.buyers, k)) else {
                    continue;
                };
                self.buyers.push(Buyer {
                    who: p.who,
                    id: p.id.clone(),
                    room: room.clone(),
                    slot,
                    from: p.pos,
                    sent: false,
                    buys: mix((&p.id, room, day, "buy")) % 100 < BUY_IN_100,
                    stage: BuyStage::Coming { since: now },
                    called: false,
                });
                events.push(said("browse", p.who, Some(*keeper), f.ware.name(), room));
            }
        }
        // The buyers: come, look, wait, served, off with it.
        let mut gone = Vec::new();
        // The one being served at each shop (or next).
        let mut serving: Vec<String> = self
            .buyers
            .iter()
            .filter(|b| matches!(b.stage, BuyStage::Served { .. }))
            .map(|b| b.room.clone())
            .collect();
        let order: Vec<usize> = {
            let mut v: Vec<usize> = (0..self.buyers.len()).collect();
            v.sort_by(|&a, &b| {
                let s = |b: &Buyer| match b.stage {
                    BuyStage::Waiting { since, .. } => since,
                    _ => f64::MAX,
                };
                s(&self.buyers[a]).total_cmp(&s(&self.buyers[b]))
            });
            v
        };
        for k in order {
            let b = self.buyers[k].clone();
            let Some(p) = find(b.who) else {
                gone.push(k);
                continue;
            };
            let Some((_, f, keeper, selling)) = fronts.iter().find(|x| x.0 == b.room) else {
                gone.push(k);
                continue;
            };
            let shop = self.shops.iter().find(|s| s.room == b.room);
            let keeper_there = shop.is_some_and(|s| s.stage == KeepStage::Tending)
                && keeper_of(*keeper).is_some_and(|kp| flat(kp.pos, f.stand()) < 1.0);
            if !p.free {
                gone.push(k);
                continue;
            }
            match b.stage {
                BuyStage::Coming { since } => {
                    if !selling {
                        gone.push(k);
                    } else if flat(p.pos, f.slot(b.slot)) < THERE_M {
                        let until = if b.sent {
                            now
                        } else {
                            now + between(mix((&b.id, &b.room, day, "look")), BROWSE_S)
                        };
                        self.buyers[k].stage = BuyStage::Waiting { since: now, until };
                    } else if now - since > COME_MOST_S {
                        gone.push(k);
                    }
                }
                BuyStage::Waiting { since, until } => {
                    if !selling {
                        gone.push(k);
                        continue;
                    }
                    if now < until {
                        continue;
                    }
                    if !b.buys {
                        // Looked them over: on its way.
                        gone.push(k);
                        continue;
                    }
                    if keeper_there && !serving.contains(&b.room) {
                        serving.push(b.room.clone());
                        self.buyers[k].stage = BuyStage::Served {
                            since: now,
                            handed: false,
                        };
                        self.said.push((b.who, p.pos, BarkLine::AskFor));
                        // Over the board, its ware handed at HANDED_AT of the serve.
                        self.triggers.push((*keeper, "serve_board"));
                    } else if !keeper_there && !b.called && now - since > CALL_AFTER_S {
                        self.buyers[k].called = true;
                        self.said.push((b.who, p.pos, BarkLine::ShopCall));
                    } else if now - since > KEEPER_WAIT_S {
                        gone.push(k);
                    }
                }
                BuyStage::Served { since, handed } => {
                    let t = now - since;
                    if !handed && t >= SERVE_S * HANDED_AT {
                        self.buyers[k].stage = BuyStage::Served {
                            since,
                            handed: true,
                        };
                        self.triggers.push((b.who, "pay"));
                        if let Some(kp) = keeper_of(*keeper) {
                            self.said.push((*keeper, kp.pos, BarkLine::ThereYouAre));
                        }
                        if let Some(s) = self.shops.iter_mut().find(|s| s.room == b.room) {
                            s.stock = s.stock.saturating_sub(1);
                        }
                        events.push(said("buy", b.who, Some(*keeper), f.ware.name(), &b.room));
                    } else if t >= SERVE_S {
                        if b.sent {
                            self.buyers[k].stage = BuyStage::Back { since: now };
                        } else {
                            gone.push(k);
                        }
                    }
                }
                BuyStage::Back { since } => {
                    if flat(p.pos, b.from) < 1.0 || now - since > BACK_MOST_S {
                        gone.push(k);
                    }
                }
            }
        }
        gone.sort_unstable();
        gone.dedup();
        for k in gone.into_iter().rev() {
            let b = self.buyers.remove(k);
            self.left.push(b.who);
        }
    }

    /// Taken up by a shop now (keeping one, or at one).
    fn busy_now(&self, who: Entity) -> bool {
        self.busy(who)
    }

    /// Where `who` goes and how, if it is at a shop.
    pub fn goal_of(&self, who: Entity) -> Option<Goal> {
        if let Some(s) = self.keeper(who) {
            let f = self.fronts.get(&s.room)?.as_ref()?;
            // Toward the one it serves, else out at the street.
            let look = self
                .buyers
                .iter()
                .find(|b| b.room == s.room && matches!(b.stage, BuyStage::Served { .. }))
                .map(|b| f.slot(b.slot) + DVec3::Y * 1.5)
                .or_else(|| {
                    matches!(
                        s.stage,
                        KeepStage::Opening { .. } | KeepStage::Closing { .. }
                    )
                    .then(|| f.wares())
                });
            return Some(Goal {
                at: f.stand(),
                face: Some(f.out),
                look,
                carry: None,
            });
        }
        let b = self.buyer(who)?;
        let f = self.fronts.get(&b.room)?.as_ref()?;
        Some(match b.stage {
            BuyStage::Back { .. } => Goal {
                at: b.from,
                face: None,
                look: None,
                carry: Some(f.ware.carry()),
            },
            _ => Goal {
                at: f.slot(b.slot),
                face: Some(-f.out),
                look: Some(f.wares()),
                carry: None,
            },
        })
    }

    /// Draw each shop's front: the shutter up, or the board down on its brackets under its
    /// pent with the wares on it.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let wanted: Vec<(String, Front, u8, u8)> = self
            .shops
            .iter()
            .filter_map(|s| {
                let f = self.fronts.get(&s.room)?.clone()?;
                let (down, stock) = if self.quiet {
                    (0.0, 0)
                } else {
                    (self.swing(s), self.shown(s))
                };
                Some((s.room.clone(), f, (down * 8.0).round() as u8, stock))
            })
            .collect();
        for (room, f, down, stock) in wanted {
            let stock = if down == 8 { stock } else { 0 };
            if let Some(&(e, d, n)) = self.drawn.get(&room) {
                if d == down && n == stock {
                    continue;
                }
                if let Ok(mut ec) = commands.get_entity(e) {
                    ec.despawn();
                }
            }
            let root = draw_front(commands, &f, f64::from(down) / 8.0, stock);
            self.drawn.insert(room, (root, down, stock));
        }
    }

    /// How far down the board is (0 standing shut against the wall, 1 down): it follows the
    /// keeper's hand through the middle of its open or shut cue.
    pub fn swing(&self, s: &Shop) -> f64 {
        let follow = |t: f64| ((t - SWING_S[0]) / (SWING_S[1] - SWING_S[0])).clamp(0.0, 1.0);
        match s.stage {
            KeepStage::Opening { since, .. } => follow(self.now - since),
            KeepStage::Closing { since, .. } => {
                let t = self.now - since - LAY_S * f64::from(LAYS);
                if t < 0.0 { 1.0 } else { 1.0 - follow(t) }
            }
            _ if s.open => 1.0,
            _ => 0.0,
        }
    }

    /// The wares to be seen on the board: each laid one put down, and each sold or taken in
    /// lifted off, when the keeper's hand does it.
    pub fn shown(&self, s: &Shop) -> u8 {
        match s.stage {
            KeepStage::Opening { since, laid } => {
                let t = self.now - since;
                let down = (0..laid)
                    .filter(|&k| t >= DOWN_S + LAY_S * f64::from(k) + LAID_AT_S)
                    .count() as u32;
                (u32::from(STOCK) * down / u32::from(LAYS)) as u8
            }
            KeepStage::Closing { since, took } if took > 0 && took <= LAYS => {
                let t = self.now - since - LAY_S * f64::from(took - 1);
                if t < LIFTED_AT_S {
                    s.stock.saturating_add(STOCK / LAYS + 1).min(STOCK)
                } else {
                    s.stock
                }
            }
            _ => {
                let lifted = self
                    .buyers
                    .iter()
                    .filter(|b| {
                        b.room == s.room
                            && matches!(b.stage, BuyStage::Served { since, handed: false }
                                if self.now - since >= LIFTED_AT_S)
                    })
                    .count();
                s.stock.saturating_sub(lifted as u8)
            }
        }
    }
}

/// Where one at a shop goes and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub face: Option<DVec3>,
    pub look: Option<DVec3>,
    /// The param it carries its buy home by.
    pub carry: Option<&'static str>,
}

/// The front's root (at the wall's foot below the board's middle, local +Z out of the wall,
/// the keeper's right toward local -X) with the board `down` (0 standing up against the wall
/// as the lower shutter, 1 let down on its brackets), the upper shutter swinging up with it
/// into the pent, and the wares on the board.
fn draw_front(commands: &mut Commands, f: &Front, down: f64, stock: u8) -> Entity {
    let wood = StandardMaterial::hex(0x6b5036).with_roughness(0.85);
    let dark = StandardMaterial::hex(0x1e1712).with_roughness(0.95);
    let at = Front::at(f.door, f.out, f.side, BOARD_ALONG_M, 0.0);
    let yaw = f.out.x.atan2(f.out.z) as f32;
    let root = commands
        .spawn((
            Name::new("shopfront"),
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
    let len = BOARD_LEN_M as f32;
    let top = BOARD_TOP_M;
    let deep = BOARD_DEEP_M;
    // The window behind (dark while either shutter is off it).
    let sill = top + deep;
    let lintel = 2.12;
    if down > 0.0 {
        part(
            commands,
            Shape::Cuboid {
                size: [len - 0.1, (lintel - top - 0.08) as f32, 0.02],
            },
            &dark,
            Transform::from_translation(DVec3::new(0.0, (top + lintel) * 0.5, 0.012)),
        );
    }
    // The board, hinged along the wall at its top: standing up it is the lower shutter.
    let r = Quat::from_rotation_x((-(1.0 - down) * std::f64::consts::FRAC_PI_2) as f32);
    let hinge = DVec3::new(0.0, top, 0.0);
    part(
        commands,
        Shape::Cuboid {
            size: [len, 0.05, deep as f32],
        },
        &wood,
        Transform {
            translation: hinge + r.as_dquat() * DVec3::new(0.0, -0.025, deep * 0.5),
            rotation: r,
            ..Default::default()
        },
    );
    if down >= 1.0 {
        for x in [-0.6, 0.6] {
            part(
                commands,
                Shape::Cuboid {
                    size: [0.05, 0.05, 0.48],
                },
                &wood,
                Transform {
                    translation: DVec3::new(x, top - 0.2, 0.17),
                    rotation: Quat::from_rotation_x(-0.8),
                    ..Default::default()
                },
            );
        }
    }
    // The upper shutter, hinged at the lintel: hanging shut over the window down to the
    // board's edge, or propped out as the pent over the board.
    let up = lintel - sill;
    let r = Quat::from_rotation_x(
        (std::f64::consts::FRAC_PI_2 + (0.3 - std::f64::consts::FRAC_PI_2) * down) as f32,
    );
    let hinge = DVec3::new(0.0, lintel, 0.03);
    part(
        commands,
        Shape::Cuboid {
            size: [len, 0.05, up as f32],
        },
        &wood,
        Transform {
            translation: hinge + r.as_dquat() * DVec3::new(0.0, 0.0, up * 0.5),
            rotation: r,
            ..Default::default()
        },
    );
    if down <= 0.0 {
        // Its iron bar across both, shut.
        part(
            commands,
            Shape::Cuboid {
                size: [len + 0.04, 0.07, 0.03],
            },
            &dark,
            Transform::from_translation(DVec3::new(0.0, sill, 0.07)),
        );
    }
    // The wares: the first laid where the keeper's hand puts them, beside it, the rest on
    // along the board in two rows (the last laid is the farthest, the first sold).
    let keeper_x = BOARD_LEN_M * 0.5 + KEEPER_ALONG_M;
    for i in 0..stock.min(STOCK) {
        let (right, out) = match LAID_RIGHT_M.get(usize::from(i)) {
            Some(&r) => (r, LAID_OUT_M),
            None => {
                let j = i - LAID_RIGHT_M.len() as u8;
                (
                    1.02 + 0.22 * f64::from(j / 2),
                    0.11 + 0.19 * f64::from(j % 2),
                )
            }
        };
        let base = DVec3::new(keeper_x - right, top, out);
        ware_piece(commands, root, f.ware, base, i);
    }
    root
}

/// One of a ware on the board, its foot at `base` (the root's frame).
fn ware_piece(commands: &mut Commands, root: Entity, ware: Ware, base: DVec3, i: u8) {
    let tint = |hexes: &[u32]| {
        StandardMaterial::hex(hexes[usize::from(i) % hexes.len()]).with_roughness(0.8)
    };
    let mut put = |shape: Shape, mat: StandardMaterial, up: f64, rot: Quat, scale: Vec3| {
        commands.spawn((
            Transform {
                translation: base + DVec3::Y * up,
                rotation: rot,
                scale,
            },
            MeshRenderer::new(shape, mat),
            ChildOf(root),
        ));
    };
    let lying = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    match ware {
        Ware::Bread => put(
            Shape::Sphere {
                radius: 0.09,
                segments: 12,
            },
            tint(&[0xa8692e, 0xb87a3a, 0x9a5c28]),
            0.045,
            Quat::IDENTITY,
            Vec3::new(1.2, 0.55, 0.9),
        ),
        Ware::Cloth => put(
            Shape::RoundedCuboid {
                size: [0.24, 0.1, 0.18],
                radius: 0.02,
                segments: 2,
            },
            tint(&[0x7a2e2e, 0x2e4a7a, 0x6b6b2e, 0xd8d0b8, 0x4a6b4a]),
            0.05,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
        Ware::Candles => {
            for (dx, dz) in [(-0.03, 0.0), (0.0, 0.025), (0.03, 0.0), (0.0, -0.025)] {
                commands.spawn((
                    Transform::from_translation(base + DVec3::new(dx, 0.11, dz)),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.014,
                            height: 0.22,
                            segments: 8,
                        },
                        StandardMaterial::hex(0xeee6cc).with_roughness(0.6),
                    ),
                    ChildOf(root),
                ));
            }
        }
        Ware::Pots => put(
            Shape::Cylinder {
                radius: 0.08,
                height: 0.15,
                segments: 14,
            },
            tint(&[0x9a5a3a, 0x8a4a2e, 0xa86a44]),
            0.075,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
        Ware::Shoes => {
            for dx in [-0.05, 0.05] {
                commands.spawn((
                    Transform::from_translation(base + DVec3::new(dx, 0.035, 0.0)),
                    MeshRenderer::new(
                        Shape::RoundedCuboid {
                            size: [0.08, 0.07, 0.24],
                            radius: 0.025,
                            segments: 2,
                        },
                        StandardMaterial::hex(0x4a3020).with_roughness(0.7),
                    ),
                    ChildOf(root),
                ));
            }
        }
        Ware::Cheese => put(
            Shape::Cylinder {
                radius: 0.1,
                height: 0.08,
                segments: 16,
            },
            tint(&[0xe8c870, 0xd8b45a]),
            0.04,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
        Ware::Fish => put(
            Shape::Capsule {
                radius: 0.035,
                height: 0.2,
                segments: 8,
            },
            tint(&[0xa9b3b8, 0x8f9aa0]),
            0.035,
            lying,
            Vec3::new(1.0, 1.0, 0.6),
        ),
        Ware::Meat => put(
            Shape::RoundedCuboid {
                size: [0.18, 0.08, 0.13],
                radius: 0.03,
                segments: 2,
            },
            tint(&[0x9a3a32, 0x8a2e2a]),
            0.04,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
        Ware::Greens => put(
            Shape::Sphere {
                radius: 0.075,
                segments: 10,
            },
            tint(&[0x5f8a3a, 0x6f9a44, 0x4f7a30]),
            0.07,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
        Ware::Baskets => put(
            Shape::Cylinder {
                radius: 0.11,
                height: 0.12,
                segments: 14,
            },
            tint(&[0xb89458, 0xa88448]),
            0.06,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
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

/// Off with the shop's poses (a buy carried home).
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(anim, &[("carry_loaf", false), ("carry_parcel", false)]);
}

/// What one at a shop wants this step.
pub(crate) fn shop_want(s: &Shops, a: &Around, anim: Option<&mut AnimationParams>) -> Option<Want> {
    let g = s.goal_of(a.me)?;
    poses(
        anim,
        &[
            ("carry_loaf", g.carry == Some("carry_loaf")),
            ("carry_parcel", g.carry == Some("carry_parcel")),
        ],
    );
    Some(Want {
        activity: Activity::Shopfront,
        at: Some(g.at),
        facing: g.face.map(|f| f.as_vec3()),
        look: g.look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn front() -> Front {
        Front {
            room: "town.shop".into(),
            door: DVec3::new(0.0, 0.0, 1.2),
            out: DVec3::Z,
            side: 1.0,
            ware: Ware::Bread,
        }
    }

    #[test]
    fn the_board_lies_beside_the_door_and_the_buyers_before_it() {
        let f = front();
        let b = f.board();
        assert!((b.z - 0.2).abs() < 1e-9, "board out from the wall: {b}");
        assert!(b.x.abs() > 0.7, "beside the door, not before it: {b}");
        assert!(f.slot(0).z > b.z + 0.5 && flat(f.slot(0), b) < 1.0);
        // On either side of the door the keeper stands at the board's end with the board on
        // its right as it faces the street (where its cues put the hands), and the first
        // buyer where it hands over, 0.6 m to its right.
        for side in [1.0, -1.0] {
            let f = Front { side, ..front() };
            let right = DVec3::new(-f.out.z, 0.0, f.out.x);
            let k = f.stand();
            let to_board = (f.board() - k).dot(right);
            assert!(
                (to_board - (BOARD_LEN_M * 0.5 + KEEPER_ALONG_M)).abs() < 1e-9,
                "side {side}: the board's middle {to_board} m to the keeper's right"
            );
            assert!(((f.slot(0) - k).dot(right) - 0.6).abs() < 1e-9);
            assert!(((f.slot(0) - k).dot(f.out) - (BUYER_OUT_M - KEEPER_OUT_M)).abs() < 1e-9);
        }
        assert_eq!(Ware::of(true, None, "x"), Ware::Bread);
        assert_eq!(Ware::of(false, Some("fish"), "x"), Ware::Fish);
    }

    #[test]
    fn the_board_swings_down_with_the_hand_and_each_ware_shows_as_it_is_laid() {
        let mut shops = Shops::default();
        let shop = |stage: KeepStage, open: bool, stock: u8| Shop {
            room: "town.shop".into(),
            keeper: e(1),
            ware: Ware::Bread,
            open,
            stock,
            stage,
            shutting: false,
            since: 0.0,
            next_cry: 0.0,
            opened: None,
        };
        let opening = shop(
            KeepStage::Opening {
                since: 10.0,
                laid: 1,
            },
            true,
            STOCK / LAYS,
        );
        for (t, down) in [(10.3, 0.0), (10.7, 0.5), (11.0, 1.0), (13.0, 1.0)] {
            shops.now = t;
            assert!((shops.swing(&opening) - down).abs() < 1e-9, "{t}: {down}");
        }
        // The first lay's trigger at DOWN_S: its wares on the board only once the hand is down.
        shops.now = 10.0 + DOWN_S + LAID_AT_S - 0.05;
        assert_eq!(shops.shown(&opening), 0);
        shops.now = 10.0 + DOWN_S + LAID_AT_S + 0.05;
        assert_eq!(shops.shown(&opening), STOCK / LAYS);
        // Shutting: up again after the last ware is in.
        let closing = shop(
            KeepStage::Closing {
                since: 20.0,
                took: LAYS,
            },
            false,
            0,
        );
        shops.now = 20.0 + LAY_S * f64::from(LAYS) + 1.2;
        assert_eq!(shops.swing(&closing), 0.0);
        shops.now = 20.0 + LAY_S * f64::from(LAYS - 1) + 0.5;
        assert!(
            shops.shown(&closing) > 0,
            "the last taken still on the board"
        );
        // Serving: the ware off the board when the hand lifts it, before it is handed.
        let tending = shop(KeepStage::Tending, true, 5);
        shops.buyers.push(Buyer {
            who: e(2),
            id: "b".into(),
            room: "town.shop".into(),
            slot: 0,
            from: DVec3::ZERO,
            sent: true,
            buys: true,
            stage: BuyStage::Served {
                since: 30.0,
                handed: false,
            },
            called: false,
        });
        shops.now = 30.5;
        assert_eq!(shops.shown(&tending), 5);
        shops.now = 31.0;
        assert_eq!(shops.shown(&tending), 4);
    }

    #[test]
    fn the_baker_opens_sells_bread_to_a_household_and_shuts_at_noon() {
        let mut s = Shops::default();
        s.fronts.insert("town.shop".into(), Some(front()));
        s.buy_in_100 = Some(100);
        let f = front();
        let mut keeper = Keeper {
            who: e(1),
            id: "npc.baker".into(),
            room: "town.shop".into(),
            pos: DVec3::new(0.0, 0.0, -2.0),
            at_work: true,
            calm: true,
        };
        let mut folk = vec![Shopper {
            who: e(2),
            id: "npc.anna".into(),
            pos: DVec3::new(10.0, 0.0, 8.0),
            home: "town.anna".into(),
            at_home: true,
            passing: false,
            free: true,
            child: false,
        }];
        let mut ev = Vec::new();
        let day = 1;
        let open_h = Shops::open_hour("town.shop", day, Ware::Bread);
        let mut now = 0.0;
        let step = |s: &mut Shops,
                    keeper: &Keeper,
                    folk: &[Shopper],
                    hour: f64,
                    now: f64,
                    ev: &mut Vec<StoryEvent>| {
            s.tend(
                std::slice::from_ref(keeper),
                folk,
                day,
                hour,
                true,
                true,
                now,
                ev,
            );
        };
        step(&mut s, &keeper, &folk, open_h + 0.01, now, &mut ev);
        assert!(s.busy(e(1)), "out to open");
        keeper.pos = f.stand();
        for _ in 0..40 {
            now += 0.5;
            step(&mut s, &keeper, &folk, open_h + 0.01, now, &mut ev);
        }
        assert!(
            s.shops[0].open && s.shops[0].stock == STOCK,
            "{:?}",
            s.shops[0]
        );
        assert!(s.triggers.contains(&(e(1), "open_shutter")));
        // Anna sent round for bread.
        let hour = Shops::close_hour("town.shop", day, Ware::Bread) - 0.3;
        step(&mut s, &keeper, &folk, hour, now, &mut ev);
        let b = s.buyer(e(2)).expect("sent round").clone();
        folk[0].pos = f.slot(b.slot);
        for _ in 0..30 {
            now += 0.5;
            step(&mut s, &keeper, &folk, hour, now, &mut ev);
        }
        assert!(ev.iter().any(|x| x.kind == "buy" && x.actor == Some(e(2))));
        assert_eq!(s.goal_of(e(2)).unwrap().carry, Some("carry_loaf"));
        assert_eq!(s.shops[0].stock, STOCK - 1);
        // Noon: the wares in and the shutter up.
        folk[0].pos = b.from;
        for _ in 0..30 {
            now += 0.5;
            step(&mut s, &keeper, &folk, 12.2, now, &mut ev);
        }
        assert!(!s.shops[0].open && s.shops[0].stock == 0);
        assert!(ev.iter().any(|x| x.kind == "shop_shut"));
        assert!(!s.busy(e(1)) && !s.busy(e(2)));
    }

    #[test]
    fn a_passer_by_stops_to_look_and_rain_shuts_the_shop() {
        let mut s = Shops::default();
        s.fronts.insert(
            "town.shop".into(),
            Some(Front {
                ware: Ware::Cloth,
                ..front()
            }),
        );
        s.browse_in_100 = Some(100);
        s.buy_in_100 = Some(0);
        let f = front();
        let keeper = Keeper {
            who: e(1),
            id: "npc.mercer".into(),
            room: "town.shop".into(),
            pos: f.stand(),
            at_work: true,
            calm: true,
        };
        let mut folk = vec![Shopper {
            who: e(3),
            id: "npc.tom".into(),
            pos: f.board() + DVec3::new(0.0, 0.0, 3.0),
            home: "town.tom".into(),
            at_home: false,
            passing: true,
            free: true,
            child: false,
        }];
        let mut ev = Vec::new();
        let mut now = 0.0;
        for _ in 0..40 {
            now += 0.5;
            s.tend(
                std::slice::from_ref(&keeper),
                &folk,
                1,
                9.0,
                true,
                true,
                now,
                &mut ev,
            );
        }
        assert!(s.shops[0].open);
        assert!(s.buyer(e(3)).is_some(), "stops to look");
        folk[0].pos = f.slot(s.buyer(e(3)).unwrap().slot);
        now += 0.5;
        s.tend(
            std::slice::from_ref(&keeper),
            &folk,
            1,
            9.0,
            true,
            true,
            now,
            &mut ev,
        );
        assert!(matches!(
            s.buyer(e(3)).unwrap().stage,
            BuyStage::Waiting { .. }
        ));
        // Rain: in with the wares.
        for _ in 0..30 {
            now += 0.5;
            s.tend(
                std::slice::from_ref(&keeper),
                &folk,
                1,
                9.0,
                true,
                false,
                now,
                &mut ev,
            );
        }
        assert!(!s.shops[0].open && s.buyer(e(3)).is_none());
    }
}
