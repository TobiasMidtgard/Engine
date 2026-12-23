//! A villager's day from what they do for a living: a person whose record names only their
//! home, their work and their trade (`role`) gets a [`Schedule`] here, so a town built in the
//! editor, whose people are linked to homes and workplaces but have no hand-written day,
//! comes alive: the baker at the oven before dawn, the farmers out to the fields at first
//! light, the smith at the anvil, the innkeeper at the counter until the curfew, everyone at
//! home for dinner at noon, at the altar on the rest day and at the market on market day.
//!
//! The hours follow what is known of working days before clocks ruled them:
//!
//! * The Statute of Labourers of 1495 (11 Hen. VII c. 22) set a labourer's day from mid-March
//!   to mid-September at 5 in the morning until 7 or 8 at night, with half an hour for
//!   breakfast and an hour and a half for dinner (with a sleep in the hottest months), and in
//!   winter "from the springing of the day" until night; craftsmen's guild ordinances kept to
//!   about the same light-bound day. Farm hands rose earliest and kept the longest days.
//! * Dinner, the main meal, was at about noon and supper at about six; most people were in
//!   bed soon after dark.
//! * Bakers worked through the night so the bread was out at dawn, then sold it in the
//!   morning and slept in the afternoon.
//! * Taverns were to shut at the curfew bell (in London by the 1285 ordinances, about nine in
//!   the evening), so innkeepers kept the latest hours.
//! * Sunday was kept from work, with mass in the morning; the market was held once a week,
//!   mostly in the morning, and the women of a household did most of its marketing.
//!
//! Not everyone moves on the hour: [`Resident::living`] gives them a
//! [`Resident::stagger_h`] of [`STAGGER_H`], which shifts each person's day by up to that
//! much, a different amount each day (a hash of their id and the day), so a street empties
//! over half an hour rather than in one step.

use engine_world::SpotKind;

#[cfg(doc)]
use crate::days::Resident;
use crate::days::{Activity, Block, Schedule};

/// How far each person's day is shifted, at most, either way, hours (a hash of their id and
/// the day).
pub const STAGGER_H: f32 = 0.35;
/// The weekday kept from work (0 is the weekday of the game's first day).
pub const REST_DAY: u8 = 6;
/// The weekday of the market: the merchants' calendar's Market day (0 is Clayday, the
/// game's first day), when the shops restock.
pub const MARKET_DAY: u8 = 5;
/// The room the market is held in (a yard), by convention: the editor's town builder names
/// its market yard so.
pub const MARKET_ROOM: &str = "market";

/// What someone does for a living, read from the `role` of their record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trade {
    /// Ploughs, sows, hoes and reaps the fields.
    Farmer,
    /// Keeps sheep, cattle, pigs or geese out on the grazing.
    Herder,
    /// Smith or farrier: the anvil.
    Smith,
    /// Bakes through the night, sells in the morning.
    Baker,
    /// Keeps the inn or the tavern: the counter until the curfew.
    Innkeeper,
    /// Sells at a stall or behind a shop counter.
    Merchant,
    /// Says the hours at the altar.
    Priest,
    /// Keeps watch at a post.
    Guard,
    /// Walks the town's rounds by night with a lantern and calls the hours; sleeps by day.
    NightWatch,
    /// Works at a bench: carpenter, cooper, weaver, tailor, cobbler, potter, mason, miller.
    Crafter,
    /// Keeps the house: cooks at the hearth, spins and mends, goes to market.
    Homemaker,
    Child,
    Elder,
    /// Anyone else: works where their record says, by the labourer's day.
    Labourer,
}

impl Trade {
    pub const ALL: [Trade; 14] = [
        Trade::Farmer,
        Trade::Herder,
        Trade::Smith,
        Trade::Baker,
        Trade::Innkeeper,
        Trade::Merchant,
        Trade::Priest,
        Trade::Guard,
        Trade::NightWatch,
        Trade::Crafter,
        Trade::Homemaker,
        Trade::Child,
        Trade::Elder,
        Trade::Labourer,
    ];

    /// The trade a role names ("farmer", "the smith's wife", "Blacksmith", "alewife"): the
    /// first word list it matches, else a labourer.
    pub fn of(role: &str) -> Trade {
        let r = role.to_lowercase();
        let any = |words: &[&str]| words.iter().any(|w| r.contains(w));
        // Whole words only, for the short ones ("son" is in "parson" and "mason").
        let word = |words: &[&str]| {
            r.split(|c: char| !c.is_alphanumeric())
                .any(|t| words.contains(&t))
        };
        // Most particular first: "innkeeper's boy" is a child, "the smith's wife" keeps
        // the house, a "farrier" is a smith.
        if any(&["child", "daughter"]) || word(&["boy", "girl", "son", "lad", "lass"]) {
            Trade::Child
        } else if any(&["elder", "grand", "widow"]) || word(&["old"]) {
            Trade::Elder
        } else if !any(&["alewife"]) && any(&["wife", "homemaker", "mother", "husband"]) {
            Trade::Homemaker
        } else if any(&["bake"]) {
            Trade::Baker
        } else if any(&["smith", "farrier"]) {
            Trade::Smith
        } else if any(&[
            "inn", "tavern", "alewife", "barkeep", "brewer", "publican", "host",
        ]) {
            Trade::Innkeeper
        } else if any(&[
            "priest", "monk", "nun", "chaplain", "vicar", "friar", "parson", "abbot",
        ]) {
            Trade::Priest
        } else if any(&["night watch", "nightwatch", "bellman", "night guard"]) {
            Trade::NightWatch
        } else if any(&[
            "guard",
            "warden",
            "watch",
            "soldier",
            "sentry",
            "constable",
            "reeve",
        ]) {
            Trade::Guard
        } else if any(&["shepherd", "herd", "drover", "goose"]) {
            Trade::Herder
        } else if any(&["farm", "plough", "peasant", "field", "cottar", "harvest"]) {
            Trade::Farmer
        } else if any(&[
            "merchant",
            "trader",
            "seller",
            "stall",
            "shop",
            "grocer",
            "chandler",
            "pedlar",
            "butcher",
            "fishmonger",
            "mercer",
            "vendor",
        ]) {
            Trade::Merchant
        } else if any(&[
            "carpenter",
            "cooper",
            "weaver",
            "tailor",
            "cobbler",
            "potter",
            "mason",
            "joiner",
            "wright",
            "tanner",
            "spinner",
            "dyer",
            "miller",
            "fletcher",
            "bowyer",
            "saddler",
            "thatcher",
            "craft",
        ]) {
            Trade::Crafter
        } else {
            Trade::Labourer
        }
    }

    /// The spots it works at, best first.
    pub fn work_spots(self) -> Vec<SpotKind> {
        use SpotKind::*;
        match self {
            Trade::Farmer | Trade::Herder => vec![Field, Lean],
            Trade::Smith => vec![Anvil, Workbench],
            Trade::Baker => vec![Hearth, Workbench, Counter],
            Trade::Innkeeper => vec![Counter, Hearth],
            Trade::Merchant => vec![Stall, Counter],
            Trade::Priest => vec![Altar],
            Trade::Guard | Trade::NightWatch => vec![Post],
            Trade::Crafter => vec![Workbench, Anvil],
            Trade::Homemaker => vec![Hearth, Workbench],
            Trade::Child | Trade::Elder => vec![Lean, Chair],
            Trade::Labourer => vec![Workbench, Field, Anvil, Stall, Counter],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Trade::Farmer => "farmer",
            Trade::Herder => "herder",
            Trade::Smith => "smith",
            Trade::Baker => "baker",
            Trade::Innkeeper => "innkeeper",
            Trade::Merchant => "merchant",
            Trade::Priest => "priest",
            Trade::Guard => "guard",
            Trade::NightWatch => "nightwatch",
            Trade::Crafter => "crafter",
            Trade::Homemaker => "homemaker",
            Trade::Child => "child",
            Trade::Elder => "elder",
            Trade::Labourer => "labourer",
        }
    }
}

/// A cutpurse lodging at the inn: up late, about the market all day where the crowds are,
/// a bite at the inn at noon and the evening there ([`crate::cutpurse`]), rest day or not.
fn cutpurse_day(home: &str) -> Schedule {
    use Activity::*;
    let market = |from: f32, to: f32| {
        Block::new(from, to, Wander)
            .in_room(MARKET_ROOM)
            .at([SpotKind::Lean, SpotKind::Stall])
    };
    Schedule {
        blocks: vec![
            Block::new(23.0, 7.5, Sleep),
            Block::new(7.5, 8.5, Eat).in_room(home),
            market(8.5, 12.0),
            Block::new(12.0, 13.0, Inn),
            market(13.0, 18.0),
            Block::new(18.0, 23.0, Inn),
        ],
        week: 7,
    }
}

/// A beggar sleeping rough in the church porch: up at first light, about the porch all day
/// (where [`crate::alms`] sits it down by the door to ask alms in the daylight hours),
/// every day alike.
fn beggar_day(home: &str) -> Schedule {
    use Activity::*;
    Schedule {
        blocks: vec![
            Block::new(21.5, 6.5, Sleep).in_room(home),
            Block::new(6.5, 21.5, Wander).in_room(home),
        ],
        week: 7,
    }
}

/// A day for someone of `role` who lives in `home` and works in `work` (room names or
/// place ids; empty work: wherever their spots are). The rest day and the market day come
/// first, so they win on their days.
pub fn day(role: &str, home: &str, work: &str) -> Schedule {
    if crate::cutpurse::is_cutpurse(role) {
        return cutpurse_day(home);
    }
    if crate::alms::is_beggar(role) {
        return beggar_day(home);
    }
    let trade = Trade::of(role);
    use Activity::*;
    let at_home = |from: f32, to: f32, a: Activity| Block::new(from, to, a).in_room(home);
    let at_work = |from: f32, to: f32| {
        let b = Block::new(from, to, Work).at(trade.work_spots());
        if work.is_empty() { b } else { b.in_room(work) }
    };
    // Home work (the hearth, the spinning wheel): their own household's spots there.
    let house = |from: f32, to: f32| at_home(from, to, Work).at(Trade::Homemaker.work_spots());
    let inn = |from: f32, to: f32| Block::new(from, to, Inn);
    let about = |from: f32, to: f32| at_home(from, to, Wander);
    let rest_day = || {
        vec![
            Block::new(9.0, 11.0, Worship).on([REST_DAY]),
            about(11.0, 12.0).on([REST_DAY]),
            at_home(12.0, 13.0, Eat).on([REST_DAY]),
            Block::new(13.0, 17.0, Wander).on([REST_DAY]),
        ]
    };
    let market = |from: f32, to: f32| {
        Block::new(from, to, Wander)
            .in_room(MARKET_ROOM)
            .at([SpotKind::Stall, SpotKind::Lean])
            .on([MARKET_DAY])
    };
    let mut blocks = Vec::new();
    match trade {
        // Dawn to dusk, the longest day; dinner at home at noon.
        Trade::Farmer | Trade::Herder => {
            blocks.extend(rest_day());
            blocks.extend([
                Block::new(21.0, 4.5, Sleep),
                at_home(4.5, 5.0, Eat),
                at_work(5.0, 11.5),
                at_home(11.5, 13.0, Eat),
                at_work(13.0, 19.0),
                at_home(19.0, 20.0, Eat),
                about(20.0, 21.0),
            ]);
        }
        // The labourer's day of 1495, and an evening at the inn.
        Trade::Smith | Trade::Crafter | Trade::Labourer => {
            blocks.extend(rest_day());
            blocks.extend([
                Block::new(21.5, 5.0, Sleep),
                at_home(5.0, 5.5, Eat),
                at_work(5.5, 12.0),
                at_home(12.0, 13.0, Eat),
                at_work(13.0, 18.0),
                at_home(18.0, 18.75, Eat),
                inn(18.75, 21.0),
                about(21.0, 21.5),
            ]);
        }
        // Bakes through the night, sells in the morning, sleeps in the afternoon. Still at
        // the oven on the rest day's morning (the bread), at the altar after.
        Trade::Baker => {
            blocks.extend([
                Block::new(10.0, 11.5, Worship).on([REST_DAY]),
                Block::new(19.0, 2.0, Sleep),
                at_work(2.0, 8.5),
                at_home(8.5, 9.0, Eat),
                at_work(9.0, 12.0),
                at_home(12.0, 13.0, Eat),
                Block::new(13.0, 16.5, Sleep),
                about(16.5, 17.5),
                at_home(17.5, 18.5, Eat),
                about(18.5, 19.0),
            ]);
        }
        // Behind the counter until the curfew, then clearing up.
        Trade::Innkeeper => {
            blocks.extend([
                Block::new(23.0, 7.0, Sleep),
                at_home(7.0, 7.5, Eat),
                at_work(7.5, 13.0),
                at_home(13.0, 14.0, Eat),
                at_work(14.0, 23.0),
            ]);
        }
        // Stall hours; at the market stall on market day too (it is their work).
        Trade::Merchant => {
            blocks.extend(rest_day());
            blocks.extend([
                Block::new(21.5, 5.5, Sleep),
                at_home(5.5, 6.0, Eat),
                at_work(6.0, 12.0),
                at_home(12.0, 13.0, Eat),
                at_work(13.0, 17.5),
                at_home(17.5, 18.5, Eat),
                inn(18.5, 21.0),
                about(21.0, 21.5),
            ]);
        }
        // The hours at the altar from before dawn to the evening; mass on the rest day.
        // (At the altar as worship: a church's altar is anyone's, not the priest's own.)
        Trade::Priest => {
            let altar = |from: f32, to: f32| {
                let b = Block::new(from, to, Worship).at([SpotKind::Altar, SpotKind::Chair]);
                if work.is_empty() { b } else { b.in_room(work) }
            };
            blocks.extend([
                Block::new(20.5, 4.5, Sleep),
                altar(4.5, 6.0),
                at_home(6.0, 6.5, Eat),
                altar(6.5, 12.0),
                at_home(12.0, 13.0, Eat),
                about(13.0, 15.0),
                altar(15.0, 17.5),
                at_home(17.5, 18.5, Eat),
                about(18.5, 20.5),
            ]);
        }
        // The day watch, the inn after.
        Trade::Guard => {
            blocks.extend([
                Block::new(23.0, 6.5, Sleep),
                at_home(6.5, 7.0, Eat),
                Block::new(7.0, 19.0, Guard)
                    .at([SpotKind::Post])
                    .in_room(work),
                at_home(19.0, 19.75, Eat),
                inn(19.75, 23.0),
            ]);
        }
        // The night watch: its rounds from dusk to dawn, its bed by day.
        Trade::NightWatch => {
            blocks.extend([
                Block::new(7.0, 14.0, Sleep),
                at_home(14.0, 14.5, Eat),
                about(14.5, 18.0),
                at_home(18.0, 18.75, Eat),
                inn(18.75, 20.5),
                Block::new(20.5, 6.5, Guard)
                    .at([SpotKind::Post])
                    .in_room(work),
                at_home(6.5, 7.0, Eat),
            ]);
        }
        // Up first to light the fire, at the hearth and the wheel all day, the market on
        // market day.
        Trade::Homemaker => {
            blocks.extend(rest_day());
            blocks.push(market(8.0, 11.0));
            blocks.extend([
                Block::new(21.0, 4.75, Sleep),
                house(4.75, 5.5),
                at_home(5.5, 6.0, Eat),
                house(6.0, 11.5),
                at_home(11.5, 13.0, Eat),
                house(13.0, 17.5),
                at_home(17.5, 18.5, Eat),
                about(18.5, 21.0),
            ]);
        }
        // Chores about the house in the morning, out to play after dinner, to the market with
        // their mother.
        Trade::Child => {
            blocks.extend(rest_day());
            blocks.push(market(8.0, 11.0));
            blocks.extend([
                Block::new(20.0, 6.0, Sleep),
                at_home(6.0, 6.5, Eat),
                about(6.5, 11.5),
                at_home(11.5, 13.0, Eat),
                Block::new(13.0, 17.5, Wander).at([SpotKind::Lean]),
                at_home(17.5, 18.5, Eat),
                about(18.5, 20.0),
            ]);
        }
        // By the fire at home, out to the market and the inn of an afternoon.
        Trade::Elder => {
            blocks.extend(rest_day());
            blocks.push(market(9.0, 11.0));
            blocks.extend([
                Block::new(20.5, 6.5, Sleep),
                at_home(6.5, 7.0, Eat),
                at_home(7.0, 11.5, Shelter),
                at_home(11.5, 13.0, Eat),
                Block::new(13.0, 15.0, Wander).at([SpotKind::Lean, SpotKind::Chair]),
                inn(15.0, 18.0),
                at_home(18.0, 19.0, Eat),
                about(19.0, 20.5),
            ]);
        }
    }
    // The lamplighter keeps the labourer's day, but home of an evening, not at the inn: the
    // lamps are lit at nightfall ([`crate::lamp`]).
    if role.to_lowercase().contains("lamplighter") {
        for b in &mut blocks {
            if b.activity == Inn {
                *b = about(b.from, b.to);
            }
        }
    }
    Schedule { blocks, week: 7 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_read_as_trades() {
        for (role, t) in [
            ("Blacksmith", Trade::Smith),
            ("farrier", Trade::Smith),
            ("the smith's wife", Trade::Homemaker),
            ("innkeeper's boy", Trade::Child),
            ("innkeeper", Trade::Innkeeper),
            ("alewife", Trade::Innkeeper),
            ("baker", Trade::Baker),
            ("shepherd", Trade::Herder),
            ("tenant farmer", Trade::Farmer),
            ("cooper", Trade::Crafter),
            ("miller", Trade::Crafter),
            ("parish priest", Trade::Priest),
            ("seal warden", Trade::Guard),
            ("night watchman", Trade::NightWatch),
            ("the bellman", Trade::NightWatch),
            ("knight", Trade::Labourer),
            ("fishmonger", Trade::Merchant),
            ("old widow", Trade::Elder),
            ("", Trade::Labourer),
            ("wanderer", Trade::Labourer),
        ] {
            assert_eq!(Trade::of(role), t, "{role}");
        }
    }

    #[test]
    fn every_trade_has_every_hour_of_every_day() {
        for t in Trade::ALL {
            let s = day(t.name(), "town.home", "town.work");
            for wd in 0..7u64 {
                for q in 0..96 {
                    let h = q as f64 * 0.25;
                    assert!(s.block_at(h, wd).is_some(), "{} at {h} on {wd}", t.name());
                }
                // Asleep in the small hours (the baker and the innkeeper too, at their own).
                let asleep = (0..96)
                    .filter(|&q| {
                        s.block_at(q as f64 * 0.25, wd)
                            .is_some_and(|i| s.blocks[i].activity == Activity::Sleep)
                    })
                    .count() as f64
                    * 0.25;
                assert!(
                    (6.5..=11.5).contains(&asleep),
                    "{} sleeps {asleep} h",
                    t.name()
                );
            }
        }
    }

    #[test]
    fn the_rest_day_is_kept_and_the_market_is_kept() {
        let s = day("farmer", "h", "f");
        let b = |h: f64, wd: u64| s.blocks[s.block_at(h, wd).unwrap()].activity;
        assert_eq!(b(10.0, 0), Activity::Work);
        assert_eq!(b(10.0, REST_DAY as u64), Activity::Worship);
        let m = day("the miller's wife", "h", "");
        let i = m.block_at(9.0, MARKET_DAY as u64).unwrap();
        assert_eq!(m.blocks[i].room, MARKET_ROOM);
        let i = m.block_at(9.0, 0).unwrap();
        assert_eq!(
            (m.blocks[i].activity, m.blocks[i].room.as_str()),
            (Activity::Work, "h")
        );
        // The baker is at the oven at three in the morning, the innkeeper at ten at night.
        let baker = day("baker", "h", "bakery");
        assert_eq!(baker.blocks[baker.block_at(3.0, 0).unwrap()].room, "bakery");
        let inn = day("innkeeper", "h", "inn");
        assert_eq!(inn.blocks[inn.block_at(22.0, 0).unwrap()].room, "inn");
    }
}
