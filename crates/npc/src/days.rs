//! NPC days: villagers keep a schedule on the game clock. They sleep in their own beds, eat,
//! go to work at their anvil, stall or field, sit in the inn in the evening, go to the altar,
//! and come in out of the rain, walking there over the layered grid (up and down stairs,
//! opening the doors on the way and shutting them behind them) and using the spot they came
//! for ([`UseSpot`]: they claim it with [`SpotTaken`] and play its action).
//!
//! * A [`Schedule`] is a stack of [`Block`]s (from, to, activity, which spots, which room,
//!   which weekdays): the first block that matches the hour and the day runs, as the Creation
//!   Kit's package stack runs the first package whose conditions pass, and Gothic's daily
//!   routines (`TA_Min(start, end, state, waypoint)`) are such lists.
//! * Where a resident is and what it does follows from its schedule, the clock
//!   ([`GameClock`]), the weather and a hash of its id and the day, never from a random
//!   generator or from where it happened to walk. So a resident far from every focus (or
//!   whose cell is not loaded) costs nothing: when it is needed again, after a wait or a sleep
//!   ([`TimeSkipped`]) or when it wakes from [`Resting`], it is placed at its block's spot,
//!   mid-task, as Gothic places its far ("shrunk") NPCs and Bethesda's NPCs re-evaluate their
//!   packages after a wait. A save needs only the clock and what deviates (a walk under way:
//!   [`ResidentState`]); a villager at work behind a door reloads at work.
//! * Spots: of the block's kinds, open at the hour, usable by the resident (its own id, a
//!   household or faction it belongs to, or anyone's); for sleep and work only its own or its
//!   groups'. Its own before its group's before anyone's, then a hash of its id, the spot and
//!   the day (so villagers sit in different chairs each evening, the same on every load).
//!   Residents choose in the order of their ids, so two never pick the same spot.
//! * Rain and snow: a block whose spot is not under a roof ([`Indoors::sheltered`]) gives way
//!   to sheltering, in its home room (a chair or the hearth there, else the room itself), else
//!   any roofed spot it may use.
//! * A resident that is also an active [`Npc`](crate::Npc) is left to the fighter brain; an
//!   inactive one (`Npc::active` false: a villager given a fighter's body and looks) lives its
//!   day here.

use std::hash::{Hash, Hasher};

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{
    Douse, GameClock, Ground, GroundWear, HeatField, Indoors, Interact, Interactable, MoveIntent,
    PersistentIds, Portal, PortalKind, SpotKind, SpotTaken, StoryEvent, TimeSkipped, UseSpot,
    Water, WeatherState,
};

use crate::agent::{Npc, NpcMotor};
use crate::errands::{self, Alarm, Errand, ErrandProgress, FireRole, Task};
use crate::locomotion::{Footfall, MoverState};
use crate::nav::{NavAgent, NavGrid, NavLinkKind, NavLinks, PathStatus};
use crate::rest::Resting;
use crate::world_model::TacticalWorld;
use engine_world::locomotion::LocomotionState;

/// What a resident does during a [`Block`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Sleep,
    Eat,
    Work,
    /// The inn or the tavern: sit, drink, talk.
    Inn,
    Worship,
    /// Stand about near its spot (a wall to lean on, the well).
    #[default]
    Wander,
    /// Out of the rain: home, or any roof.
    Shelter,
    /// Keep watch at a post.
    Guard,
    /// On an errand the story gave it ([`Errand`]).
    Errand,
    /// Getting out of a fire, fetching water for it or watching it burn.
    Fire,
    /// Telling someone to get out of its house, or in a hue and cry ([`crate::law`]).
    Hue,
    /// Stopped to talk in the street ([`crate::chat`]).
    Chat,
    /// Keeping an eye on someone it has heard is a thief ([`crate::word`]).
    Wary,
    /// Running from a wolf, a bear or a fight, or in out of its way ([`crate::danger`]).
    Hide,
    /// Woken in the night by a noise, looking out of its door ([`crate::watch`]).
    Roused,
    /// The watch asking someone abroad after dark who they are ([`crate::watch`]).
    Challenge,
    /// At a body: found it, come at the cry, viewing it, keening over it ([`crate::dead`]).
    Gather,
    /// Mourning one of its household at home ([`crate::dead`]).
    Mourn,
    /// Come up to hail someone it honours ([`crate::regard`]).
    Greet,
    /// The watch following someone it thinks ill of ([`crate::regard`]).
    Shadow,
    /// Stopped to look at something it half saw or heard ([`crate::notice`]).
    Curious,
    /// Gone to look where it half saw or heard something ([`crate::notice`]), or hunting
    /// one the hue lost sight of ([`crate::hunt`]).
    Search,
    /// A child at play: tag, hide and seek ([`crate::play`]).
    Play,
    /// At the rest day's dance on the green: in the ring, piping or looking on
    /// ([`crate::merry`]).
    Dance,
    /// In a brawl at the inn: fighting, standing round it or parting it ([`crate::tavern`]).
    Brawl,
    /// Down at the water's edge for a spell: fishing, sitting, skipping stones
    /// ([`crate::waterside`]).
    Waterside,
    /// Going round the stalls on market day, haggling at the counters ([`crate::market`]).
    Shop,
    /// Walked to the stocks and sitting a sentence in them ([`crate::stocks`]).
    Stocks,
    /// Standing round one in the stocks, jeering and throwing ([`crate::stocks`]).
    Jeer,
    /// In a funeral, at a grave, or bowing as one passes ([`crate::funeral`]).
    Funeral,
    /// Wed, a guest at a wedding, or waving to the wedding party ([`crate::wedding`]).
    Wedding,
    /// Wash day: washing, pegging the washing out, taking it in ([`crate::laundry`]).
    Laundry,
    /// The town crier ringing the bell and crying the news ([`crate::crier`]).
    Proclaim,
    /// Standing round the town crier to hear the news ([`crate::crier`]).
    Hearken,
    /// Fetching water from the well ([`crate::fetch`]).
    Fetch,
    /// Carrying goods off the barge or on to a doorstep ([`crate::haul`]).
    Haul,
    /// The lamplighter's round, lighting or putting out the lamps ([`crate::lamp`]).
    Lamps,
    /// A street player at its pitch: calling, playing, bowing, the hat ([`crate::busker`]).
    Busk,
    /// Watching a street player, or giving to its hat ([`crate::busker`]).
    Onlook,
    /// A street hawker crying its wares round the town, or one come out to buy
    /// ([`crate::hawker`]).
    Hawk,
    /// A chore out of doors: sweeping the step, shaking the cloth, splitting firewood
    /// ([`crate::chores`]).
    Chore,
    /// Out of doors of an evening: sat by the door, over at a neighbour's, out to play,
    /// called in ([`crate::evening`]).
    Evening,
    /// Caught in a shower: running for a doorway, waiting it out under the lintel, stepping
    /// out after ([`crate::showers`]).
    Shower,
    /// At a shop's board on the street: the keeper opening, tending, shutting; a buyer looking
    /// the wares over, served, off home with it ([`crate::shops`]).
    Shopfront,
    /// At its craft before the workshop door, or stopped to watch one ([`crate::crafts`]).
    Craft,
    /// A cutpurse working a crowd: sidling up, the lift, slipping away ([`crate::cutpurse`]).
    Prowl,
    /// A culprit running from the hue and cry ([`crate::cutpurse`]).
    Flee,
    /// A culprit caught by the crowd or the watch, hands up ([`crate::cutpurse`]).
    Caught,
    /// The old folk out on a bench by day, talking and watching the street go by
    /// ([`crate::daybench`]).
    Bench,
    /// Stood round a brazier on a cold day warming its hands ([`crate::cold`]).
    Warm,
    /// At the landing with the catch: selling it off a board, come down to buy, or hanging
    /// and mending the net on the rack ([`crate::catch`]).
    Catch,
    /// Down on the quay taking a neighbour's boat in: the line thrown, the boat fended off
    /// with the hook, the rope made fast ([`crate::boats`]).
    Moor,
    /// Out in the snow: clearing the way before the door, rolling a snowman, throwing
    /// snowballs ([`crate::snow`]).
    Snow,
    /// At church on the day of rest: in its pew, the priest at the altar or the door, or
    /// stood talking outside after ([`crate::service`]).
    Service,
    /// Raising a neighbour's house frame: carrying the timbers, heaving the bents up, the
    /// topping out and the cup after, or watching ([`crate::raising`]).
    Raising,
    /// Making ready as a storm brews: sheeting the woodpile or the stall, calling the
    /// children in, running home, looking at the sky ([`crate::storm`]).
    Storm,
    /// Hurt: lying or sitting where it fell, helped home, limping there ([`crate::hurt`]).
    Hurt,
    /// Seeing to one hurt and walking it home ([`crate::hurt`]).
    Tend,
    /// A beggar sat on the ground by the church door asking alms, or one going by stopped
    /// to drop a coin in its bowl ([`crate::alms`]).
    Alms,
}

impl Activity {
    pub const ALL: [Activity; 59] = [
        Activity::Sleep,
        Activity::Eat,
        Activity::Work,
        Activity::Inn,
        Activity::Worship,
        Activity::Wander,
        Activity::Shelter,
        Activity::Guard,
        Activity::Errand,
        Activity::Fire,
        Activity::Hue,
        Activity::Chat,
        Activity::Wary,
        Activity::Hide,
        Activity::Roused,
        Activity::Challenge,
        Activity::Gather,
        Activity::Mourn,
        Activity::Greet,
        Activity::Shadow,
        Activity::Curious,
        Activity::Search,
        Activity::Play,
        Activity::Dance,
        Activity::Brawl,
        Activity::Waterside,
        Activity::Shop,
        Activity::Stocks,
        Activity::Jeer,
        Activity::Funeral,
        Activity::Wedding,
        Activity::Laundry,
        Activity::Proclaim,
        Activity::Hearken,
        Activity::Fetch,
        Activity::Haul,
        Activity::Lamps,
        Activity::Busk,
        Activity::Onlook,
        Activity::Hawk,
        Activity::Chore,
        Activity::Evening,
        Activity::Shower,
        Activity::Shopfront,
        Activity::Craft,
        Activity::Prowl,
        Activity::Flee,
        Activity::Caught,
        Activity::Bench,
        Activity::Warm,
        Activity::Catch,
        Activity::Moor,
        Activity::Snow,
        Activity::Service,
        Activity::Raising,
        Activity::Storm,
        Activity::Hurt,
        Activity::Tend,
        Activity::Alms,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Activity::Sleep => "sleep",
            Activity::Eat => "eat",
            Activity::Work => "work",
            Activity::Inn => "inn",
            Activity::Worship => "worship",
            Activity::Wander => "wander",
            Activity::Shelter => "shelter",
            Activity::Guard => "guard",
            Activity::Errand => "errand",
            Activity::Fire => "fire",
            Activity::Hue => "hue",
            Activity::Chat => "chat",
            Activity::Wary => "wary",
            Activity::Hide => "hide",
            Activity::Roused => "roused",
            Activity::Challenge => "challenge",
            Activity::Gather => "gather",
            Activity::Mourn => "mourn",
            Activity::Greet => "greet",
            Activity::Shadow => "shadow",
            Activity::Curious => "curious",
            Activity::Search => "search",
            Activity::Play => "play",
            Activity::Dance => "dance",
            Activity::Brawl => "brawl",
            Activity::Waterside => "waterside",
            Activity::Shop => "shop",
            Activity::Stocks => "stocks",
            Activity::Jeer => "jeer",
            Activity::Funeral => "funeral",
            Activity::Wedding => "wedding",
            Activity::Laundry => "laundry",
            Activity::Proclaim => "proclaim",
            Activity::Hearken => "hearken",
            Activity::Fetch => "fetch",
            Activity::Haul => "haul",
            Activity::Lamps => "lamps",
            Activity::Busk => "busk",
            Activity::Hawk => "hawk",
            Activity::Chore => "chore",
            Activity::Evening => "evening",
            Activity::Shower => "shower",
            Activity::Shopfront => "shopfront",
            Activity::Craft => "craft",
            Activity::Prowl => "prowl",
            Activity::Flee => "flee",
            Activity::Caught => "caught",
            Activity::Bench => "bench",
            Activity::Warm => "warm",
            Activity::Catch => "catch",
            Activity::Moor => "moor",
            Activity::Snow => "snow",
            Activity::Service => "service",
            Activity::Raising => "raising",
            Activity::Storm => "storm",
            Activity::Onlook => "onlook",
            Activity::Hurt => "hurt",
            Activity::Tend => "tend",
            Activity::Alms => "alms",
        }
    }

    /// The spot kinds it looks for when its block names none, best first.
    pub fn spots(self) -> Vec<SpotKind> {
        use SpotKind::*;
        match self {
            Activity::Sleep => vec![Bed],
            Activity::Eat => vec![Chair, Hearth],
            Activity::Work => vec![Anvil, Workbench, Stall, Counter, Field],
            Activity::Inn => vec![Chair, Counter, Lean],
            Activity::Worship => vec![Altar, Chair],
            Activity::Wander => vec![Lean],
            Activity::Shelter => vec![Chair, Hearth, Lean],
            Activity::Guard => vec![Post],
            Activity::Errand
            | Activity::Fire
            | Activity::Hue
            | Activity::Chat
            | Activity::Wary
            | Activity::Hide
            | Activity::Roused
            | Activity::Challenge
            | Activity::Gather
            | Activity::Greet
            | Activity::Shadow
            | Activity::Curious
            | Activity::Search
            | Activity::Play
            | Activity::Dance
            | Activity::Brawl
            | Activity::Waterside
            | Activity::Shop
            | Activity::Stocks
            | Activity::Jeer
            | Activity::Funeral
            | Activity::Wedding
            | Activity::Laundry
            | Activity::Proclaim
            | Activity::Hearken
            | Activity::Fetch
            | Activity::Haul
            | Activity::Lamps
            | Activity::Busk
            | Activity::Onlook
            | Activity::Hawk
            | Activity::Chore
            | Activity::Evening
            | Activity::Shower
            | Activity::Shopfront
            | Activity::Craft
            | Activity::Prowl
            | Activity::Flee
            | Activity::Caught
            | Activity::Bench
            | Activity::Warm
            | Activity::Catch
            | Activity::Moor
            | Activity::Snow
            | Activity::Service
            | Activity::Raising
            | Activity::Storm
            | Activity::Hurt
            | Activity::Tend
            | Activity::Alms => Vec::new(),
            Activity::Mourn => vec![Chair, Hearth],
        }
    }

    /// Words in the names of the rooms it goes out to when its block names no room: an inn
    /// or a tavern, a church or a chapel.
    pub fn public_rooms(self) -> Option<&'static [&'static str]> {
        match self {
            Activity::Inn => Some(&["inn", "tavern", "alehouse", "taproom", "pub"]),
            Activity::Worship => Some(&[
                "church",
                "chapel",
                "temple",
                "shrine",
                "kirk",
                "abbey",
                "priory",
                "minster",
                "cathedral",
            ]),
            _ => None,
        }
    }

    /// Only its own spots, or its household's or faction's (a bed, a workplace), never just
    /// anyone's.
    pub fn own_only(self) -> bool {
        matches!(self, Activity::Sleep | Activity::Work)
    }
}

/// One entry of a [`Schedule`]: from when to when, what, where.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    /// Hours of the day `[from, to)`; wraps past midnight when `to < from` (sleep 22 to 6);
    /// equal is the whole day.
    pub from: f32,
    pub to: f32,
    pub activity: Activity,
    /// The spot kinds wanted, best first; empty takes the activity's own ([`Activity::spots`]).
    pub spots: Vec<SpotKind>,
    /// Only spots in this room, or in rooms whose names begin with it ("valley.inn" takes the
    /// taproom and the rooms upstairs); empty: anywhere.
    pub room: String,
    /// Only on these days of the week (0 = the weekday of the game's first day); empty: every
    /// day.
    pub days: Vec<u8>,
    /// In rain or snow, a spot that is not under a roof gives way to sheltering.
    pub shelter_in_rain: bool,
}

impl Default for Block {
    fn default() -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            activity: Activity::Wander,
            spots: Vec::new(),
            room: String::new(),
            days: Vec::new(),
            shelter_in_rain: true,
        }
    }
}

impl Block {
    pub fn new(from: f32, to: f32, activity: Activity) -> Self {
        Self {
            from,
            to,
            activity,
            ..Default::default()
        }
    }

    /// Only spots in `room` (or the rooms whose names begin with it).
    pub fn in_room(mut self, room: impl Into<String>) -> Self {
        self.room = room.into();
        self
    }

    /// Only spots of these kinds.
    pub fn at(mut self, spots: impl IntoIterator<Item = SpotKind>) -> Self {
        self.spots = spots.into_iter().collect();
        self
    }

    /// Only on these weekdays.
    pub fn on(mut self, days: impl IntoIterator<Item = u8>) -> Self {
        self.days = days.into_iter().collect();
        self
    }

    /// The spot kinds it takes, best first.
    pub fn kinds(&self) -> Vec<SpotKind> {
        if self.spots.is_empty() {
            self.activity.spots()
        } else {
            self.spots.clone()
        }
    }

    /// Does it run at `hour` on `weekday`?
    pub fn runs(&self, hour: f64, weekday: u64) -> bool {
        (self.days.is_empty() || self.days.iter().any(|&d| d as u64 == weekday))
            && engine_world::clock::hour_in(hour, self.from as f64, self.to as f64)
    }

    fn room_matches(&self, room: &str) -> bool {
        self.room.is_empty() || room.starts_with(&self.room)
    }
}

/// A resident's day: a stack of [`Block`]s, the first that runs wins (put the market day
/// before the everyday work). An hour no block covers is spent wandering near home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub blocks: Vec<Block>,
    /// Days in the game's week.
    pub week: u8,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            blocks: Vec::new(),
            week: 7,
        }
    }
}

impl Schedule {
    /// The block running at `hour` on `weekday`, by index.
    pub fn block_at(&self, hour: f64, weekday: u64) -> Option<usize> {
        self.blocks.iter().position(|b| b.runs(hour, weekday))
    }

    /// A day for someone of `role` living in `home` and working in `work`
    /// ([`crate::trades::day`]).
    pub fn for_trade(role: &str, home: &str, work: &str) -> Self {
        crate::trades::day(role, home, work)
    }

    /// A working villager's day: sleep from 22 to 6, breakfast at home, work from 7 to 12 and
    /// from 13 to 18 (lunch at home between), the inn from 18 to 21, then home.
    pub fn villager(home: &str, inn: &str) -> Self {
        Self {
            blocks: vec![
                Block::new(22.0, 6.0, Activity::Sleep),
                Block::new(6.0, 7.0, Activity::Eat).in_room(home),
                Block::new(7.0, 12.0, Activity::Work),
                Block::new(12.0, 13.0, Activity::Eat).in_room(home),
                Block::new(13.0, 18.0, Activity::Work),
                Block::new(18.0, 21.0, Activity::Inn).in_room(inn),
                Block::new(21.0, 22.0, Activity::Wander).in_room(home),
            ],
            week: 7,
        }
    }
}

/// Someone who lives in the world by a [`Schedule`]: a villager, a smith, an innkeeper. Its body
/// is moved by the fallback mover (or a movement module) from the `MoveIntent` it is given.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[require(
    ResidentState,
    MoveIntent,
    NpcMotor,
    LocomotionState,
    MoverState,
    NavAgent,
    AnimationParams,
    Footfall
)]
#[serde(default)]
pub struct Resident {
    /// Its record id ("npc.ilse"): the owner [`UseSpot`]s name, and the seed of its choices.
    pub id: String,
    /// Households and factions it belongs to ("household.smith", "faction.millers").
    pub groups: Vec<String>,
    /// Its home room, by [`engine_world::Room::name`] (where it shelters).
    pub home: String,
    pub schedule: Schedule,
    /// Each day it keeps its schedule up to this many hours early or late (a hash of its id
    /// and the day), so not everyone in a street goes out on the hour; 0 keeps it exactly.
    pub stagger_h: f32,
}

impl Resident {
    pub fn new(id: impl Into<String>, schedule: Schedule) -> Self {
        Self {
            id: id.into(),
            schedule,
            ..Default::default()
        }
    }

    pub fn of(mut self, group: impl Into<String>) -> Self {
        self.groups.push(group.into());
        self
    }

    pub fn home(mut self, room: impl Into<String>) -> Self {
        self.home = room.into();
        self
    }

    /// Someone who lives in `home`, works in `work` and does what `role` says
    /// ([`crate::trades`]): their day from their trade, kept a little early or late each day.
    /// For a person record that names a home and work but no day (a town built in the
    /// editor).
    pub fn living(id: impl Into<String>, role: &str, home: &str, work: &str) -> Self {
        let id: String = id.into();
        // A street player: what it plays as a group too ("busker.puppets").
        let act = crate::busker::plays(role)
            .then(|| format!("busker.{}", crate::busker::Act::of(role, &id).name()));
        // A street hawker: what it sells as a group too ("hawker.milk").
        let hawks: Vec<String> = crate::hawker::Ware::of(role, &id)
            .into_iter()
            .flat_map(|w| {
                [
                    crate::hawker::GROUP.to_string(),
                    format!("hawker.{}", w.name()),
                ]
            })
            .collect();
        Self {
            id,
            home: home.to_string(),
            schedule: Schedule::for_trade(role, home, work),
            stagger_h: crate::trades::STAGGER_H,
            // Its trade as a group ("trade.child", "trade.guard"), so the fire and the law
            // know the children, the old and the watch.
            // A town crier or bellman by day keeps a labourer's hours between cries.
            groups: std::iter::once(format!("trade.{}", crate::trades::Trade::of(role).name()))
                .chain(
                    role.to_lowercase()
                        .contains("crier")
                        .then(|| "trade.crier".to_string()),
                )
                .chain(
                    role.to_lowercase()
                        .contains("lamplighter")
                        .then(|| "trade.lamplighter".to_string()),
                )
                .chain(crate::busker::plays(role).then(|| "trade.busker".to_string()))
                .chain(crate::cutpurse::is_cutpurse(role).then(|| "trade.cutpurse".to_string()))
                .chain(crate::alms::is_beggar(role).then(|| crate::alms::GROUP.to_string()))
                .chain(hawks)
                .chain(crate::market::stall_ware(role).map(|w| format!("ware.{w}")))
                .chain(
                    matches!(
                        crate::trades::Trade::of(role),
                        crate::trades::Trade::Crafter | crate::trades::Trade::Labourer
                    )
                    .then(|| crate::crafts::Craft::of_role(role))
                    .flatten()
                    .map(|c| format!("craft.{}", c.name())),
                )
                .chain(act)
                .collect(),
        }
    }

    /// The hour its day is at when the clock says `hour` on `day` (shifted by its
    /// [`Resident::stagger_h`] for that day).
    pub fn own_hour(&self, hour: f64, day: u64) -> f64 {
        if self.stagger_h <= 0.0 {
            return hour;
        }
        let u = (mix((&self.id, day, "stagger")) >> 11) as f64 / (1u64 << 53) as f64;
        (hour + (u * 2.0 - 1.0) * self.stagger_h as f64).rem_euclid(24.0)
    }

    /// The block it keeps at `hour` of `day` (its [`Resident::own_hour`]).
    pub fn block_for(&self, hour: f64, day: u64, weekday: u64) -> Option<usize> {
        self.schedule.block_at(self.own_hour(hour, day), weekday)
    }
}

/// Where a resident is in its day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Not placed yet (just spawned or loaded).
    #[default]
    New,
    /// Walking to its spot.
    Going,
    /// At its spot, doing what it came for.
    Using,
    /// No spot to go to: standing about where it is.
    Idle,
}

/// What a resident is doing. Saved with the game (`ResidentState` is registered), so a walk
/// under way goes on after a load; its spot is found again by where it is.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResidentState {
    /// The running block, by index into the schedule.
    pub block: Option<usize>,
    pub activity: Activity,
    /// Sheltering from the rain instead of the block's own spot.
    pub sheltering: bool,
    /// Where its spot is (the spot is found again by it after a load).
    pub target: Option<DVec3>,
    /// Which way to face there.
    pub facing: Option<Vec3>,
    pub phase: Phase,
    /// The action it plays at the spot ("sleep", "sit", "hammer").
    pub action: String,
    /// The spot it holds.
    #[serde(skip)]
    pub spot: Option<Entity>,
    /// A door it opened on the way and shuts once through it.
    #[serde(skip)]
    door: Option<Entity>,
    /// A ladder or doorway it is crossing: from, to, progress 0..1, seconds it takes, and
    /// whether it climbs (a ladder) or walks (a door).
    #[serde(skip)]
    crossing: Option<(DVec3, DVec3, f32, f32, bool)>,
    /// World time of its next path plan.
    #[serde(skip)]
    next_plan: f64,
    /// It stood aside to give way: its path is planned afresh once it walks on.
    #[serde(skip)]
    stood_aside: bool,
    /// Where it was and when, checked every [`STALL_S`]: one that has not got on is pressed
    /// against something off its line and plans its way afresh.
    #[serde(skip)]
    stall: (DVec3, f64),
    /// The road points it follows on a long trip, and the target they lead to.
    #[serde(skip)]
    road: Vec<DVec2>,
    #[serde(skip)]
    road_for: Option<DVec3>,
    /// Getting up from the spot it left: kept there (where, facing) until this world time.
    #[serde(skip)]
    rise: Option<(DVec3, Option<f32>, f64)>,
    /// Where the mover puts it this step instead of walking it (placed, at its spot, on a
    /// ladder): written here, applied by the NPC mover, the one system that moves residents.
    #[serde(skip)]
    pub(crate) hold: Option<Hold>,
    /// How far its [`Errand`] has got.
    pub errand: ErrandProgress,
    /// A fire it knows of, and what it does about it (raised again by the heat after a load).
    #[serde(skip)]
    pub alarm: Option<Alarm>,
    /// A trespasser in its house or a hue and cry it has taken up ([`crate::law`]).
    #[serde(skip)]
    pub hue: Option<crate::law::Hue>,
    /// A danger it is running from or hiding from ([`crate::danger`]).
    #[serde(skip)]
    pub fright: Option<crate::danger::Fright>,
    /// At a body ([`crate::dead`]).
    #[serde(skip)]
    pub at_body: Option<crate::dead::AtBody>,
    /// Mourning one of its household ([`crate::dead`]).
    #[serde(skip)]
    pub mourning: Option<crate::dead::Mourning>,
    /// Died this step (out of its day from the next on: [`crate::dead::Dead`]).
    #[serde(skip)]
    pub(crate) dead: bool,
    /// The talk it is in ([`crate::chat::ChatGroup::key`]), and when it may stop to talk
    /// again.
    #[serde(skip)]
    pub chat: Option<u64>,
    #[serde(skip)]
    pub(crate) chat_cool: f64,
    /// When it next looks round for fire (world seconds).
    #[serde(skip)]
    next_fire_look: f64,
    /// What it looks at where it stands (an errand's quarry, the fire), and whether it runs.
    #[serde(skip)]
    look: Option<DVec3>,
    #[serde(skip)]
    run: bool,
    /// A long walk the clock carries it along while nobody is near ([`Trip`]).
    #[serde(skip)]
    pub(crate) trip: Option<Trip>,
}

/// A long walk (to another village, down the road to town) that a resident far from every
/// focus makes by the clock, as Watch Dogs: Legion's far people move along the way between
/// their places: where it is follows from when it set out and its walking pace, the same pace
/// it walks at near (so it gets there when it would have with someone following it, not twice
/// as fast as Oblivion's travellers did), and wherever someone meets it on the road, there it
/// is, walking on.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Trip {
    /// The way (X/Z): where it set out from, the road, its goal.
    pub way: Vec<DVec2>,
    /// The way's length so far at each point (m).
    lengths: Vec<f64>,
    /// When it set out (game hours, `GameClock::total_hours`).
    pub set_out: f64,
    /// Its pace, meters per world second, and the clock's game seconds per world second.
    pub pace: f64,
    pub timescale: f64,
    /// When it is next moved on (world seconds).
    next: f64,
}

impl Trip {
    pub(crate) fn new(way: Vec<DVec2>, set_out: f64, pace: f64, timescale: f64) -> Self {
        let mut lengths = Vec::with_capacity(way.len());
        let mut sum = 0.0;
        for (i, p) in way.iter().enumerate() {
            if i > 0 {
                sum += way[i - 1].distance(*p);
            }
            lengths.push(sum);
        }
        Self {
            way,
            lengths,
            set_out,
            pace,
            timescale,
            next: 0.0,
        }
    }

    pub(crate) fn length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// Meters walked by game hour `hours`.
    pub(crate) fn walked(&self, hours: f64) -> f64 {
        ((hours - self.set_out) * 3600.0 / self.timescale.max(1e-6) * self.pace).max(0.0)
    }

    /// Where it is (X/Z) and which way it goes at game hour `hours`; `None` once it is there.
    pub(crate) fn at(&self, hours: f64) -> Option<(DVec2, DVec2)> {
        let d = self.walked(hours);
        if d >= self.length() {
            return None;
        }
        let i = self.lengths.partition_point(|&l| l <= d).max(1);
        let (a, b) = (self.way[i - 1], self.way[i]);
        let seg = (self.lengths[i] - self.lengths[i - 1]).max(1e-9);
        let k = (d - self.lengths[i - 1]) / seg;
        Some((a.lerp(b, k), (b - a).normalize_or_zero()))
    }

    fn shift(&mut self, s: &engine_world::WorldShift) {
        for p in &mut self.way {
            *p = crate::shift::flat_point(s, *p);
        }
    }
}

/// The trip a resident placed by the clock (far, after a wait, just spawned) is on, from
/// `from` to its block's `to`, if the way is long: set out when its block began, or now
/// (`fresh`: one left behind halfway, which goes on from where it is).
#[allow(clippy::too_many_arguments)]
fn plan_trip(
    who: &Resident,
    clock: &GameClock,
    block: Option<usize>,
    from: DVec3,
    to: DVec3,
    pace: f64,
    roads: Option<&crate::roads::NavRoads>,
    fresh: bool,
) -> Option<Trip> {
    let (a, b) = (DVec2::new(from.x, from.z), DVec2::new(to.x, to.z));
    if a.distance(b) <= TRIP_M {
        return None;
    }
    let blk = who.schedule.blocks.get(block?)?;
    let since = if fresh {
        0.0
    } else {
        (clock.hour() - blk.from as f64).rem_euclid(24.0)
    };
    let mut way = vec![a];
    if let Some(r) = roads {
        way.extend(r.route(a, b));
    }
    way.push(b);
    Some(Trip::new(
        way,
        clock.total_hours() - since,
        pace,
        clock.timescale,
    ))
}

/// Trips longer than this (meters across) are walked by the clock while nobody is near.
const TRIP_M: f64 = 80.0;
/// A far traveller is moved on along its way this often (world seconds).
const TRIP_STEP_S: f64 = 0.5;

impl ResidentState {
    /// Running where it goes (a fire, a hue), not walking.
    pub fn running(&self) -> bool {
        self.run
    }

    /// Into a new frame (`WorldShift`): its spot, crossing, road, hold, errand and alarm.
    pub(crate) fn shift(&mut self, s: &engine_world::WorldShift) {
        let p = |v: DVec3| s.point(v);
        self.target = self.target.map(p);
        self.facing = self.facing.map(|f| crate::shift::level(s, f));
        if let Some(c) = &mut self.crossing {
            c.0 = p(c.0);
            c.1 = p(c.1);
        }
        for r in &mut self.road {
            *r = crate::shift::flat_point(s, *r);
        }
        self.road_for = self.road_for.map(p);
        if let Some(r) = &mut self.rise {
            r.0 = p(r.0);
            r.1 = r.1.map(|y| crate::shift::yaw(s, y));
        }
        if let Some(h) = &mut self.hold {
            h.at = p(h.at);
            h.yaw = h.yaw.map(|y| crate::shift::yaw(s, y));
        }
        self.errand.shift(s);
        if let Some(a) = &mut self.alarm {
            a.shift(s);
        }
        self.look = self.look.map(p);
        if let Some(t) = &mut self.trip {
            t.shift(s);
        }
    }
}

/// A resident held in place for a step ([`ResidentState::hold`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hold {
    pub at: DVec3,
    /// Yaw to face (radians about +Y, 0 faces -Z).
    pub yaw: Option<f32>,
    /// How far to go there this step: 1 = at once.
    pub blend: f32,
    /// Walking there (the mover shows the step as a walk); otherwise placed, sat or climbing.
    pub walk: bool,
}

impl Hold {
    /// Where `t` goes this step.
    pub(crate) fn apply(&self, t: &mut Transform) {
        if self.blend >= 1.0 {
            t.translation = self.at;
        } else {
            t.translation = t.translation.lerp(self.at, self.blend as f64);
        }
        if let Some(yaw) = self.yaw {
            let q = Quat::from_rotation_y(yaw);
            t.rotation = if self.blend >= 1.0 {
                q
            } else {
                t.rotation.slerp(q, self.blend)
            };
        }
    }
}

/// A woodpile, its block and the chopper keep this clear of the street's furniture (m).
const PILE_CLEAR_M: f64 = 0.6;

/// The action a resident plays at a spot: the spot's own, else its kind's (a bed is slept in,
/// a chair sat on); the animation module plays the param of that name. Empty: it stands.
pub fn spot_action(s: &UseSpot) -> &str {
    if !s.action.is_empty() {
        return &s.action;
    }
    match s.kind {
        SpotKind::Bed => "sleep",
        SpotKind::Chair => "sit",
        SpotKind::Anvil => "hammer",
        SpotKind::Field => "hoe",
        SpotKind::Lean => "lean",
        // The animation module's work loops, each taking up and putting away its own tool
        // (a ladle, a knife, a cloth and tankard, a staff).
        SpotKind::Hearth => "cook",
        SpotKind::Workbench => "chop",
        SpotKind::Counter => "serve",
        SpotKind::Stall => "sell",
        SpotKind::Altar => "pray",
        SpotKind::Post => "watch",
        SpotKind::Other(_) => "",
    }
}

/// How long getting up from a spot's action takes before walking off, seconds (the
/// animation module's get-up clips: out of a chair, out of bed).
fn get_up_secs(action: &str) -> Option<f64> {
    match action {
        "sit" => Some(1.0),
        "sleep" => Some(1.5),
        // Up off the knees.
        "pray" => Some(2.0),
        _ => None,
    }
}

fn yaw_of(f: Option<Vec3>) -> Option<f32> {
    f.map(|f| (-f.x).atan2(-f.z))
}

/// What the schedule asks for right now: the activity, the spot (entity, position, facing,
/// action) or a place without a spot.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Want {
    pub(crate) block: Option<usize>,
    pub(crate) activity: Activity,
    pub(crate) sheltering: bool,
    pub(crate) spot: Option<Entity>,
    pub(crate) at: Option<DVec3>,
    pub(crate) facing: Option<Vec3>,
    pub(crate) action: String,
    /// What to look at there (an errand's quarry, the fire).
    pub(crate) look: Option<DVec3>,
    /// Run there.
    pub(crate) run: bool,
}

/// A spot as the planner sees it this step.
struct SpotInfo {
    entity: Entity,
    spot: UseSpot,
    at: DVec3,
    facing: Vec3,
    taken_by: Option<Entity>,
    sheltered: bool,
    room: String,
}

fn mix(parts: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// A home's way out: on the ground just outside its door ([`crate::chores::DOOR_OUT_M`] out
/// from the wall), and the way out of it. By its door portal, else by the house's marked way
/// out (a town laid without door portals: [`crate::chores::DOOR_KIND`]).
fn way_out(
    indoors: Option<&Indoors>,
    infos: &[SpotInfo],
    ground: &Ground,
    home: &str,
) -> Option<(DVec3, DVec3)> {
    indoors
        .and_then(|i| {
            i.portals_of(home)
                .find(|p| p.portal.front.is_empty() || p.portal.back.is_empty())
                .map(|p| {
                    let n = p.normal.as_dvec3();
                    let out = if p.portal.back == home { n } else { -n };
                    let out = out.with_y(0.0).normalize_or_zero();
                    // The sill: the opening's foot.
                    let sill = p.center.y - f64::from(p.axis_y.length());
                    let c = DVec3::new(p.center.x, sill, p.center.z)
                        + out * crate::chores::DOOR_OUT_M;
                    let y = ground
                        .height(c)
                        .filter(|h| (h - sill).abs() < 0.8)
                        .unwrap_or(sill);
                    (DVec3::new(c.x, y, c.z), out)
                })
        })
        .or_else(|| {
            infos
                .iter()
                .find(|s| {
                    s.spot.owner == home
                        && matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::chores::DOOR_KIND)
                })
                .map(|s| {
                    let out = (-s.facing.as_dvec3()).with_y(0.0).normalize_or(DVec3::Z);
                    (s.at, out)
                })
        })
}

/// Flat distance between two points (meters).
fn flat_dist(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Centimeters, for hashing a position.
fn cm(p: DVec3) -> [i64; 3] {
    [p.x, p.y, p.z].map(|c| (c * 100.0).round() as i64)
}

/// Is it raining or snowing hard enough to come in?
fn wet(weather: Option<&WeatherState>) -> bool {
    weather.is_some_and(|w| w.is_raining() || w.precipitation_mm_h > 1.0)
}

/// The best free spot of `kinds` for `who` (see the module docs), or `None`.
#[allow(clippy::too_many_arguments)]
fn choose_spot<'a>(
    who: &Resident,
    me: Entity,
    kinds: &[SpotKind],
    room: &dyn Fn(&str) -> bool,
    own_only: bool,
    need_roof: bool,
    hour: f64,
    day: u64,
    spots: &'a [SpotInfo],
    claimed: &[Entity],
) -> Option<&'a SpotInfo> {
    let mut best: Option<(u64, &SpotInfo)> = None;
    for s in spots {
        let Some(rank) = kinds.iter().position(|k| *k == s.spot.kind) else {
            continue;
        };
        if s.taken_by.is_some_and(|by| by != me) || claimed.contains(&s.entity) {
            continue;
        }
        if !s.spot.open_at(hour) || !room(&s.room) || (need_roof && !s.sheltered) {
            continue;
        }
        let tier = if s.spot.owner == who.id {
            0
        } else if !s.spot.owner.is_empty() && who.groups.contains(&s.spot.owner) {
            1
        } else if s.spot.owner.is_empty() && !own_only {
            2
        } else {
            continue;
        };
        // Its own before its group's before anyone's, a better kind before a worse one, then
        // a hash of who, which spot and the day.
        let score = (tier as u64) << 60
            | (rank.min(15) as u64) << 56
            | (mix((&who.id, cm(s.at), day)) >> 8);
        if best.is_none_or(|b| score < b.0) {
            best = Some((score, s));
        }
    }
    best.map(|b| b.1)
}

/// One mourning ([`crate::dead`]) sits at home by the hearth or in a chair instead of its
/// day (it still sleeps when it sleeps).
fn mourn_want(
    who: &Resident,
    me: Entity,
    day: Want,
    hour: f64,
    today: u64,
    spots: &[SpotInfo],
    claimed: &[Entity],
) -> Want {
    if day.activity == Activity::Sleep || who.home.is_empty() {
        return day;
    }
    let home = |room: &str| crate::law::in_home(room, &who.home);
    let mine: Vec<Entity> = day.spot.into_iter().collect();
    let claimed: Vec<Entity> = claimed
        .iter()
        .copied()
        .filter(|c| !mine.contains(c))
        .collect();
    let Some(s) = choose_spot(
        who,
        me,
        &Activity::Mourn.spots(),
        &home,
        false,
        false,
        hour,
        today,
        spots,
        &claimed,
    ) else {
        return day;
    };
    Want {
        activity: Activity::Mourn,
        spot: Some(s.entity),
        at: Some(s.at),
        facing: Some(s.facing),
        action: "sit".into(),
        ..Default::default()
    }
}

/// One laid up ([`crate::hurt`]) keeps to its bed at home instead of its day (or sits by
/// the hearth, with no bed).
fn abed_want(
    who: &Resident,
    me: Entity,
    day: Want,
    hour: f64,
    today: u64,
    spots: &[SpotInfo],
    claimed: &[Entity],
) -> Want {
    if day.activity == Activity::Sleep || who.home.is_empty() {
        return day;
    }
    let home = |room: &str| crate::law::in_home(room, &who.home);
    let mine: Vec<Entity> = day.spot.into_iter().collect();
    let claimed: Vec<Entity> = claimed
        .iter()
        .copied()
        .filter(|c| !mine.contains(c))
        .collect();
    for (activity, action) in [(Activity::Sleep, "sleep"), (Activity::Mourn, "sit")] {
        if let Some(s) = choose_spot(
            who,
            me,
            &activity.spots(),
            &home,
            false,
            false,
            hour,
            today,
            spots,
            &claimed,
        ) {
            return Want {
                activity: Activity::Sleep,
                spot: Some(s.entity),
                at: Some(s.at),
                facing: Some(s.facing),
                action: if s.spot.action.is_empty() {
                    action.into()
                } else {
                    s.spot.action.clone()
                },
                ..Default::default()
            };
        }
    }
    day
}

/// The middle of a room's first box, world space.
fn room_center(indoors: &Indoors, name: &str) -> Option<DVec3> {
    let r = indoors.room(name)?;
    let b = r.boxes.first()?;
    let c = r.to_local.inverse().transform_point3(b.center.as_dvec3());
    Some(
        c - r
            .to_local
            .inverse()
            .transform_vector3(DVec3::Y * b.half_extents.y as f64),
    )
}

/// Someone standing about in a room keeps this far (m) from its seats and places.
pub const STAND_CLEAR_M: f64 = 1.0;

/// What `who` wants at `hour`, given the spots and the weather.
#[allow(clippy::too_many_arguments)]
fn want(
    who: &Resident,
    me: Entity,
    clock: &GameClock,
    raining: bool,
    indoors: Option<&Indoors>,
    spots: &[SpotInfo],
    claimed: &[Entity],
) -> Want {
    let day = clock.day();
    let hour = who.own_hour(clock.hour(), day);
    let weekday = clock.weekday(who.schedule.week.max(1) as u64);
    let block = who.schedule.block_at(hour, weekday);
    let b = block.map(|i| &who.schedule.blocks[i]);
    let activity = b.map_or(Activity::Wander, |b| b.activity);
    let to_want = |s: &SpotInfo, activity: Activity, sheltering: bool| Want {
        block,
        activity,
        sheltering,
        spot: Some(s.entity),
        at: Some(s.at),
        facing: Some(s.facing),
        action: spot_action(&s.spot).to_string(),
        ..Default::default()
    };
    let found = b.and_then(|b| {
        let pick = |room: &dyn Fn(&str) -> bool| {
            choose_spot(
                who,
                me,
                &b.kinds(),
                room,
                activity.own_only(),
                false,
                hour,
                day,
                spots,
                claimed,
            )
        };
        // An evening out or a service with no room named: in a room that is an inn or a
        // church by its name, if the town has one (not a chair at home or in the chapel).
        let public = b.room.is_empty().then(|| activity.public_rooms()).flatten();
        public
            .and_then(|words| {
                pick(&|room: &str| {
                    let r = room.to_lowercase();
                    words.iter().any(|w| r.contains(w))
                })
            })
            .or_else(|| pick(&|room: &str| b.room_matches(room)))
    });
    let shelter = raining
        && b.is_none_or(|b| b.shelter_in_rain)
        && found.is_none_or(|s| !s.sheltered)
        && indoors.is_some();
    if !shelter {
        if let Some(s) = found {
            return to_want(s, activity, false);
        }
        // No spot: stand about in its block's room, or at home.
        let room = b.map(|b| b.room.as_str()).filter(|r| !r.is_empty());
        // Spread about the room (a full taproom stands round its tables, not in one heap).
        let name = room.unwrap_or(&who.home);
        // Clear of the room's seats and places (where others sit or lean), a few tries.
        let at = indoors.and_then(|i| {
            let r = i.room(name)?;
            let clear = |p: DVec3| {
                spots.iter().all(|s| {
                    DVec2::new(s.at.x - p.x, s.at.z - p.z).length() > STAND_CLEAR_M
                        || (s.at.y - p.y).abs() > 1.5
                })
            };
            let first = errands::room_point(r, mix((&who.id, day, block)), 0.6)?;
            if clear(first) {
                return Some(first);
            }
            Some(
                (1..8u32)
                    .filter_map(|k| errands::room_point(r, mix((&who.id, day, block, k)), 0.6))
                    .find(|&p| clear(p))
                    .unwrap_or(first),
            )
        });
        return Want {
            block,
            activity,
            sheltering: false,
            spot: None,
            at,
            facing: None,
            action: String::new(),
            ..Default::default()
        };
    }
    // In out of the rain: a seat at home, then home itself, then any roofed seat it may use.
    let kinds = Activity::Shelter.spots();
    let home = &who.home;
    let in_home = |room: &str| !home.is_empty() && room.starts_with(home.as_str());
    let any = |_: &str| true;
    if let Some(s) = choose_spot(
        who, me, &kinds, &in_home, false, true, hour, day, spots, claimed,
    ) {
        return to_want(s, Activity::Shelter, true);
    }
    if let Some(at) = indoors.and_then(|i| room_center(i, home)) {
        return Want {
            block,
            activity: Activity::Shelter,
            sheltering: true,
            spot: None,
            at: Some(at),
            facing: None,
            action: String::new(),
            ..Default::default()
        };
    }
    if let Some(s) = choose_spot(
        who, me, &kinds, &any, false, true, hour, day, spots, claimed,
    ) {
        return to_want(s, Activity::Shelter, true);
    }
    // Nowhere dry: stay at the block's own spot.
    match found {
        Some(s) => to_want(s, activity, false),
        None => Want {
            block,
            activity,
            sheltering: false,
            spot: None,
            at: None,
            facing: None,
            action: String::new(),
            ..Default::default()
        },
    }
}

/// What the world tells a resident's errand or alarm this step.
pub(crate) struct Around<'a> {
    pub(crate) me: Entity,
    pub(crate) pos: DVec3,
    /// The way its body faces.
    pub(crate) facing: Vec3,
    pub(crate) now: f64,
    pub(crate) dt: f32,
    pub(crate) indoors: Option<&'a Indoors>,
    pub(crate) sight: crate::world_model::Sight<'a>,
    /// Hiding places (where, room) and wells (where).
    pub(crate) hides: &'a [(DVec3, String)],
    pub(crate) wells: &'a [DVec3],
    /// The errand's quarry: who, where (feet), and the hiding place it is tucked into.
    pub(crate) quarry: Option<(Entity, DVec3, Option<DVec3>)>,
    /// Where it was going, and whether it stands there (arrived, not walking).
    pub(crate) target: Option<DVec3>,
    pub(crate) standing: bool,
}

impl Around<'_> {
    /// It has got to `goal` and stands there.
    fn arrived_at(&self, goal: DVec3) -> bool {
        self.standing
            && self.target.is_some_and(|t| t.distance(goal) < 0.3)
            && DVec2::new(goal.x - self.pos.x, goal.z - self.pos.z).length() < 0.8
    }
}

/// A story event from a resident.
fn told(kind: &str, a: &Around, target: Option<Entity>, errand: &Errand) -> StoryEvent {
    StoryEvent {
        kind: kind.into(),
        actor: Some(a.me),
        target,
        item: errand.name.clone(),
        place: a
            .indoors
            .and_then(|i| i.room_at(a.pos))
            .map(|r| r.name.clone())
            .unwrap_or_default(),
        amount: 0.0,
    }
}

/// What an [`Errand`] asks of a resident now (its progress kept in `p`), and the story events
/// it gives rise to.
fn errand_want(
    errand: &Errand,
    p: &mut ErrandProgress,
    a: &Around,
    out: &mut Vec<StoryEvent>,
) -> Want {
    if p.of.as_ref() != Some(&errand.task) {
        *p = ErrandProgress {
            of: Some(errand.task.clone()),
            ..Default::default()
        };
    }
    let mut want = Want {
        activity: Activity::Errand,
        run: errand.run,
        ..Default::default()
    };
    let quarry = a.quarry.map(|q| q.0);
    let them = a.quarry.map(|q| q.1);
    match &errand.task {
        Task::GoTo { at, facing, action } => {
            want.at = Some(*at);
            want.facing = *facing;
            want.action = action.clone();
            if a.arrived_at(*at) && !p.done {
                p.done = true;
                out.push(told("arrive", a, None, errand));
            }
        }
        Task::Ask { .. } | Task::Follow { .. } => {
            let (gap, again) = match errand.task {
                Task::Follow { gap, .. } => (gap.max(1.0) as f64, gap.max(1.0) as f64 + 2.0),
                _ => (errands::ASK_GAP_M, errands::ASK_FOLLOW_M),
            };
            let Some(them) = them else {
                if !p.done {
                    p.done = true;
                    out.push(told("lost", a, None, errand));
                }
                want.at = p.goal;
                return want;
            };
            let flat = DVec2::new(them.x - a.pos.x, them.z - a.pos.z).length();
            let asking = matches!(errand.task, Task::Ask { .. });
            // A new goal when the quarry has moved on from where it was marked (or, once
            // asked, walked off), else the one it has.
            let moved = p
                .mark
                .is_none_or(|m| m.distance(them) > errands::FOLLOW_STEP_M);
            if p.goal.is_none() || (moved && (!asking || !p.done || flat > again)) {
                p.mark = Some(them);
                p.goal = Some(errands::gap_point(a.pos, them, gap));
            }
            if asking && !p.done && flat <= gap + 0.45 {
                p.done = true;
                p.goal = Some(a.pos);
                out.push(told("ask", a, quarry, errand));
            }
            want.at = p.goal;
            want.look = Some(them);
            // Far behind on the road: it hurries.
            want.run |= !asking && flat > gap + 30.0;
        }
        Task::Search { rooms, .. } => {
            // The rooms are known once the world has gathered them (not on the first step).
            if p.stops.is_empty() && !p.done {
                if let Some(ind) = a.indoors {
                    p.stops = errands::search_stops(ind, rooms, a.hides);
                }
                if p.stops.is_empty() {
                    return want;
                }
            }
            if p.done {
                want.at = p.goal;
                want.look = them.filter(|_| p.stop == usize::MAX);
                return want;
            }
            if let Some((who, at, hiding)) = a.quarry {
                let eye = a.pos + DVec3::Y * 1.6;
                let chest = at + DVec3::Y * 1.0;
                if errands::sees(&a.sight, eye, a.facing, chest, hiding, &[a.me, who]) {
                    p.done = true;
                    p.stop = usize::MAX;
                    p.goal = Some(a.pos);
                    out.push(told("found", a, Some(who), errand));
                    want.at = p.goal;
                    want.look = Some(at);
                    return want;
                }
            }
            let Some(&stop) = p.stops.get(p.stop) else {
                p.done = true;
                p.goal = Some(a.pos);
                out.push(told("searched", a, None, errand));
                want.at = p.goal;
                return want;
            };
            p.goal = Some(stop);
            want.at = Some(stop);
            if a.arrived_at(stop) {
                // A look round: the head sweeps from side to side.
                p.looked += a.dt;
                let swing = (p.looked * 2.4).sin() * 1.1;
                let dir = Quat::from_rotation_y(swing) * a.facing;
                want.look = Some(a.pos + dir.as_dvec3() * 3.0);
                if p.looked >= errands::LOOK_S {
                    p.looked = 0.0;
                    p.stop += 1;
                }
            }
        }
    }
    want
}

/// What a resident does about the fire its alarm is for.
fn fire_want(
    who: &Resident,
    alarm: &mut Alarm,
    heat: Option<&HeatField>,
    a: &Around,
    anim: Option<&mut AnimationParams>,
    triggers: &mut Vec<AnimationTrigger>,
    douses: &mut Vec<Douse>,
) -> Want {
    let fire = alarm.fire;
    let frail = errands::frail(&who.groups);
    let flat = DVec2::new(a.pos.x - fire.x, a.pos.z - fire.z).length();
    let scorched = heat.is_some_and(|h| h.sample(a.pos) > errands::SCORCH_C);
    let mut want = Want {
        activity: Activity::Fire,
        look: Some(fire),
        ..Default::default()
    };
    let (mut carry, mut smoke, mut aghast, mut draw) = (0.0, 0.0, 0.0, 0.0);
    // Something came down right beside it: it drops where it stands, hands over its head,
    // and only then runs.
    let cower = if a.now < alarm.cower_until { 1.0 } else { 0.0 };
    if cower > 0.0 {
        want.at = None;
        alarm.next_cough = alarm.cower_until;
    }
    // Out: whoever fought it fetches its bucket from the pile at the well first; then they all
    // come up to look at what is left.
    if let Some(out) = alarm.out.filter(|_| cower == 0.0) {
        alarm.link = None;
        let fetching = alarm.role == FireRole::Water && alarm.step < 2;
        if fetching && let Some(well) = alarm.well {
            let pile = errands::Chain::new(well, fire, Vec::new(), Vec::new())
                .piles()
                .1;
            want.at = Some(pile);
            if alarm.step == 0 && a.arrived_at(pile) {
                alarm.step = 1;
                alarm.step_at = a.now;
            }
            if alarm.step == 1 {
                want.look = Some(pile);
                draw = 0.5;
                if a.now - alarm.step_at >= errands::PICK_S {
                    alarm.step = 2;
                }
            }
        } else {
            let (at, face) = *alarm
                .watch
                .get_or_insert_with(|| errands::look_point(fire, a.pos, &who.id));
            want.at = Some(at);
            want.facing = Some(face);
            want.look = Some(fire);
        }
        // Its own bucket in hand, empty.
        carry = if alarm.role == FireRole::Water && alarm.step >= 2 {
            1.0
        } else {
            0.0
        };
        let _ = out;
        put_params(anim, [carry, 0.0, 0.0, draw, 0.0]);
        return want;
    }
    // In a bucket chain: where it stands, which way it turns, and what it has in hand.
    if let Some(l) = alarm
        .link
        .filter(|_| cower == 0.0 && matches!(alarm.role, FireRole::Water | FireRole::Empties))
    {
        use errands::Hand;
        want.at = Some(l.at);
        want.facing = Some(l.face);
        want.look = Some(a.pos + l.face.as_dvec3() * 3.0);
        want.run = DVec2::new(l.at.x - a.pos.x, l.at.z - a.pos.z).length() > 4.0;
        carry = match l.hand {
            Hand::Full | Hand::Giving | Hand::Taking | Hand::Throwing | Hand::Empties => 1.0,
            Hand::Empty | Hand::Drawing => 0.0,
        };
        draw = if l.hand == Hand::Drawing { 1.0 } else { 0.0 };
        put_params(anim, [carry, 0.0, 0.0, draw, 0.0]);
        return want;
    }
    if alarm.role == FireRole::Empties {
        // The chain is gone: it stands back and watches.
        alarm.role = FireRole::Watch;
    }
    match alarm.role {
        _ if cower > 0.0 => {}
        FireRole::Flee => {
            if flat >= errands::CLEAR_M && !scorched {
                alarm.role = errands::fire_role(&who.id, !a.wells.is_empty(), frail);
                alarm.step = 0;
                alarm.step_at = a.now;
                alarm.goal = None;
                alarm.well = a
                    .wells
                    .iter()
                    .copied()
                    .min_by(|x, y| x.distance(a.pos).total_cmp(&y.distance(a.pos)));
            } else {
                let goal = *alarm
                    .goal
                    .get_or_insert_with(|| errands::flee_point(fire, a.pos));
                want.at = Some(goal);
                want.run = true;
                // Out through the smoke: an arm over the face, coughing now and then.
                smoke = 1.0;
                if a.now >= alarm.next_cough {
                    if a.now > alarm.since + 0.5 {
                        triggers.push(AnimationTrigger {
                            entity: a.me,
                            name: "cough".into(),
                        });
                    }
                    alarm.next_cough =
                        errands::next_cough(&who.id, a.now, a.now.to_bits() & 0xffff);
                }
            }
        }
        FireRole::Watch | FireRole::Water | FireRole::Empties => {}
    }
    match alarm.role {
        _ if cower > 0.0 => {}
        FireRole::Flee | FireRole::Empties => {}
        FireRole::Watch => {
            let (at, face) = *alarm
                .watch
                .get_or_insert_with(|| errands::watch_point(fire, a.pos, &who.id, frail));
            want.at = Some(at);
            want.facing = Some(face);
            // At the watch point, watching in horror.
            if a.arrived_at(at) {
                aghast = 1.0;
            }
        }
        FireRole::Water => {
            let Some(well) = alarm.well else {
                alarm.role = FireRole::Watch;
                return want;
            };
            let since = a.now - alarm.step_at;
            match alarm.step {
                // To the well.
                0 => {
                    want.at = Some(well);
                    want.run = true;
                    if a.arrived_at(well) {
                        alarm.step = 1;
                        alarm.step_at = a.now;
                    }
                }
                // Drawing a bucket.
                1 => {
                    want.at = Some(well);
                    want.look = None;
                    draw = 1.0;
                    if since >= errands::DRAW_S {
                        alarm.step = 2;
                        alarm.step_at = a.now;
                        alarm.goal = None;
                    }
                }
                // Carrying it to the fire's edge.
                2 => {
                    carry = 1.0;
                    let goal = *alarm.goal.get_or_insert_with(|| {
                        let d = DVec3::new(a.pos.x - fire.x, 0.0, a.pos.z - fire.z);
                        let d = if d.length() > 0.3 {
                            d.normalize()
                        } else {
                            DVec3::X
                        };
                        fire + d * errands::THROW_M
                    });
                    want.at = Some(goal);
                    want.run = true;
                    if a.arrived_at(goal) {
                        alarm.step = 3;
                        alarm.step_at = a.now;
                        triggers.push(AnimationTrigger {
                            entity: a.me,
                            name: "throw".into(),
                        });
                    }
                }
                // Throwing it, then back to the well.
                _ => {
                    carry = if since < errands::THROW_S * 0.5 {
                        1.0
                    } else {
                        0.0
                    };
                    want.at = alarm.goal;
                    if since >= errands::THROW_S {
                        // The water lands short of the fire's middle, on the flames' edge
                        // toward it (the fire module cools and wets what it falls on).
                        if let Some(goal) = alarm.goal {
                            douses.push(errands::bucket(goal, fire, a.me, heat));
                        }
                        alarm.step = 0;
                        alarm.step_at = a.now;
                        alarm.throws += 1;
                    }
                }
            }
        }
    }
    put_params(anim, [carry, smoke, aghast, draw, cower]);
    want
}

/// The bucket chains at the fires going now, and the fires already told out.
#[derive(Default)]
pub(crate) struct FireChains {
    chains: Vec<errands::Chain>,
    told: Vec<(DVec3, f64)>,
}

/// Form, keep and work the bucket chains: once enough fetch water from one well for one fire
/// they stand in a line from it, more come from among the watchers, and the buckets go up the
/// line full and come back empty.
fn tend_chains(
    fires: &mut FireChains,
    residents: &mut Query<ResidentItem, Without<crate::dead::Dead>>,
    heat: Option<&HeatField>,
    now: f64,
    douses: &mut Vec<Douse>,
    triggers: &mut Vec<AnimationTrigger>,
) {
    use errands::{Chain, Hand, Link};
    // (Each knows the fire by the hottest place it saw: a burning house's width apart.)
    const SAME_FIRE_M: f64 = 14.0;
    struct Hands {
        well: DVec3,
        fire: DVec3,
        line: Vec<(String, Entity)>,
        carriers: Vec<(String, Entity)>,
    }
    let fighting = |a: &Alarm| a.out.is_none() && now >= a.cower_until;
    // Who fetches water, from which well, for which fire.
    let mut groups: Vec<Hands> = Vec::new();
    for (e, who, st, ..) in residents.iter() {
        let Some(a) = st
            .alarm
            .filter(|a| fighting(a) && a.role == FireRole::Water)
        else {
            continue;
        };
        let Some(well) = a.well else { continue };
        match groups
            .iter_mut()
            .find(|g| g.well.distance(well) < 1.0 && g.fire.distance(a.fire) < SAME_FIRE_M)
        {
            Some(g) => g.line.push((who.id.clone(), e)),
            None => groups.push(Hands {
                well,
                fire: a.fire,
                line: vec![(who.id.clone(), e)],
                carriers: Vec::new(),
            }),
        }
    }
    groups.retain(|g| g.line.len() >= errands::CHAIN_MIN);
    // Once there is a chain more come to it from among those watching; the frail carry the
    // empties back.
    for (e, who, mut st, ..) in residents.iter_mut() {
        let Some(a) = st.alarm.as_mut().filter(|a| fighting(a)) else {
            continue;
        };
        let Some(g) = groups
            .iter_mut()
            .find(|g| g.fire.distance(a.fire) < SAME_FIRE_M)
        else {
            if a.role == FireRole::Empties {
                a.link = None;
            }
            continue;
        };
        if a.role == FireRole::Watch
            && let Some(role) = errands::joins_chain(&who.id, errands::frail(&who.groups))
        {
            a.role = role;
            a.well = Some(g.well);
            a.step = 0;
            a.watch = None;
            if role == FireRole::Water {
                g.line.push((who.id.clone(), e));
            }
        }
        if a.role == FireRole::Empties {
            g.carriers.push((who.id.clone(), e));
        }
    }
    let mut kept = Vec::new();
    for mut g in groups {
        g.line.sort();
        g.carriers.sort();
        g.carriers.truncate(errands::CARRIERS);
        let line: Vec<Entity> = g.line.iter().map(|x| x.1).collect();
        let carriers: Vec<Entity> = g.carriers.iter().map(|x| x.1).collect();
        // The same hands at the same well and fire keep their chain (and its buckets).
        let mut chain = match fires.chains.iter().position(|c| {
            c.well.distance(g.well) < 1.0
                && c.fire.distance(g.fire) < SAME_FIRE_M
                && c.line.iter().chain(&c.back).eq(line.iter())
                && c.carriers.iter().map(|c| c.0).eq(carriers.iter().copied())
        }) {
            Some(i) => fires.chains.swap_remove(i),
            None => {
                let throws = fires
                    .chains
                    .iter()
                    .find(|c| c.well.distance(g.well) < 1.0)
                    .map_or(0, |c| c.throws);
                let mut c = Chain::new(g.well, g.fire, line, carriers);
                c.throws = throws;
                c
            }
        };
        work_chain(&mut chain, residents, heat, now, douses, triggers);
        // Each hand's place and what it holds.
        let (front, up, _) = Chain::ends(chain.well, chain.fire);
        let n = chain.line.len();
        for (i, &e) in chain.line.iter().enumerate() {
            let Ok((_, _, mut st, ..)) = residents.get_mut(e) else {
                continue;
            };
            let hand = chain.hands[i];
            // Turned to the one it gives to (up the line, the fire) or takes from (the well).
            let toward_fire = matches!(hand, Hand::Full | Hand::Giving | Hand::Throwing);
            let face = if toward_fire { -up } else { up }.as_vec3();
            let mut at = chain.stations[i];
            if i == 0 && chain.carries && matches!(hand, Hand::Empty | Hand::Drawing) {
                at = chain.well - up * 0.9;
            }
            if let Some(a) = st.alarm.as_mut() {
                a.link = Some(Link {
                    slot: i as u16,
                    at,
                    face: if i + 1 == n && hand == Hand::Throwing {
                        (chain.fire - front)
                            .as_vec3()
                            .with_y(0.0)
                            .normalize_or_zero()
                    } else {
                        face
                    },
                    hand,
                });
            }
        }
        // The empty line: turned to the fire to take an empty, to the well to toss it on.
        for (i, &e) in chain.back.iter().enumerate() {
            let Ok((_, _, mut st, ..)) = residents.get_mut(e) else {
                continue;
            };
            let hand = chain.back_hands[i];
            let face = if matches!(hand, Hand::Empties | Hand::Giving) {
                up
            } else {
                -up
            };
            if let Some(a) = st.alarm.as_mut() {
                a.link = Some(Link {
                    slot: 1000 + i as u16,
                    at: chain.back_stations[i],
                    face: face.as_vec3(),
                    hand,
                });
            }
        }
        let (fire_pile, well_pile) = chain.piles();
        for &(e, count, _) in &chain.carriers {
            let Ok((_, _, mut st, ..)) = residents.get_mut(e) else {
                continue;
            };
            let to = if count > 0 { well_pile } else { fire_pile };
            if let Some(a) = st.alarm.as_mut() {
                a.link = Some(Link {
                    slot: u16::MAX,
                    at: to,
                    face: (to - if count > 0 { fire_pile } else { well_pile })
                        .as_vec3()
                        .with_y(0.0)
                        .normalize_or_zero(),
                    hand: if count > 0 {
                        Hand::Empties
                    } else {
                        Hand::Empty
                    },
                });
            }
        }
        kept.push(chain);
    }
    // Chains nobody stands in any more are gone (their hands back to their own ways).
    let member = |c: &Chain, e: Entity| {
        c.line.contains(&e) || c.back.contains(&e) || c.carriers.iter().any(|x| x.0 == e)
    };
    for c in &fires.chains {
        for &e in c
            .line
            .iter()
            .chain(&c.back)
            .chain(c.carriers.iter().map(|c| &c.0))
        {
            if kept.iter().any(|k| member(k, e)) {
                continue;
            }
            if let Ok((_, _, mut st, ..)) = residents.get_mut(e)
                && let Some(a) = st.alarm.as_mut()
            {
                a.link = None;
                a.step = 0;
            }
        }
    }
    // A chain just gone keeps its count of buckets thrown a little (for the story).
    for c in fires.chains.drain(..) {
        if !kept.iter().any(|k| k.well.distance(c.well) < 1.0) {
            kept.push(Chain {
                line: Vec::new(),
                back: Vec::new(),
                carriers: Vec::new(),
                ..c
            });
        }
    }
    kept.retain(|c| !c.line.is_empty() || now - c.busy.iter().copied().fold(0.0, f64::max) < 120.0);
    fires.chains = kept;
}

/// One step of a bucket chain: the first of the line draws at the well (and carries it to its
/// place when the line falls short of the well), each hands a full bucket on to the next when
/// both are in their places and free, the last throws it, and the empties go back.
fn work_chain(
    c: &mut errands::Chain,
    residents: &Query<ResidentItem, Without<crate::dead::Dead>>,
    heat: Option<&HeatField>,
    now: f64,
    douses: &mut Vec<Douse>,
    triggers: &mut Vec<AnimationTrigger>,
) {
    use errands::Hand;
    let n = c.line.len();
    if n < 2 {
        return;
    }
    let pos_of = |e: Entity| residents.get(e).ok().map(|r| r.3.translation);
    let near = |p: Option<DVec3>, to: DVec3, r: f64| {
        p.is_some_and(|p| DVec2::new(p.x - to.x, p.z - to.z).length() < r)
    };
    let placed: Vec<bool> = (0..n)
        .map(|i| near(pos_of(c.line[i]), c.stations[i], 0.9))
        .collect();
    let way = DVec2::new(
        c.well.x - c.stations[n - 1].x,
        c.well.z - c.stations[n - 1].z,
    )
    .length();
    // What was under way is done.
    for i in 0..n {
        if c.busy[i] > now {
            continue;
        }
        match c.hands[i] {
            Hand::Drawing | Hand::Taking => c.hands[i] = Hand::Full,
            Hand::Giving => c.hands[i] = Hand::Empty,
            Hand::Throwing => {
                c.hands[i] = Hand::Empty;
                douses.push(errands::bucket(c.stations[i], c.fire, c.line[i], heat));
                c.throws += 1;
                if c.carriers.is_empty() && c.back.is_empty() {
                    c.coming.push(now + way / errands::EMPTIES_BACK_MS);
                } else {
                    c.at_fire += 1;
                }
            }
            _ => {}
        }
    }
    // The last throws.
    let last = n - 1;
    if c.hands[last] == Hand::Full && c.busy[last] <= now && placed[last] {
        c.hands[last] = Hand::Throwing;
        c.busy[last] = now + errands::THROW_S;
        triggers.push(AnimationTrigger {
            entity: c.line[last],
            name: "throw".into(),
        });
    }
    // Hands on, from the fire's end down (a bucket moves one place a pass): both step in,
    // their fists meet on the bail, and the one taking it stays turned to the giver till the
    // pass is over (the clips draw the bucket in the right hand either side of the handing).
    for i in (0..last).rev() {
        if c.hands[i] == Hand::Full
            && c.busy[i] <= now
            && c.hands[i + 1] == Hand::Empty
            && c.busy[i + 1] <= now
            && placed[i]
            && placed[i + 1]
        {
            c.hands[i] = Hand::Giving;
            c.busy[i] = now + errands::PASS_S;
            c.hands[i + 1] = Hand::Taking;
            c.busy[i + 1] = now + errands::PASS_S;
            for (who, name) in [
                (c.line[i], "hand_on_bucket"),
                (c.line[i + 1], "take_bucket"),
            ] {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
    }
    // The first draws at the well (from where it stands, or at the well itself when the line
    // falls short of it).
    let at_well = if c.carries {
        near(pos_of(c.line[0]), c.well, 1.6)
    } else {
        placed[0]
    };
    if c.hands[0] == Hand::Empty && c.busy[0] <= now && at_well && c.at_well > 0 {
        c.at_well -= 1;
        c.hands[0] = Hand::Drawing;
        c.busy[0] = now + errands::DRAW_S;
    }
    // The empty line tosses the empties down to the well, one to the next.
    let m = c.back.len();
    let back_placed: Vec<bool> = (0..m)
        .map(|i| near(pos_of(c.back[i]), c.back_stations[i], 0.9))
        .collect();
    for i in 0..m {
        if c.back_busy[i] <= now && c.back_hands[i] == Hand::Giving {
            c.back_hands[i] = Hand::Empty;
        }
    }
    if m > 0 {
        let last = m - 1;
        if c.back_hands[last] == Hand::Empties && c.back_busy[last] <= now && back_placed[last] {
            c.at_well += 1;
            c.back_hands[last] = Hand::Giving;
            c.back_busy[last] = now + errands::PASS_S * 0.5;
        }
        for i in (0..last).rev() {
            if c.back_hands[i] == Hand::Empties
                && c.back_busy[i] <= now
                && c.back_hands[i + 1] == Hand::Empty
                && c.back_busy[i + 1] <= now
                && back_placed[i]
                && back_placed[i + 1]
            {
                let gap = c.back_stations[i].distance(c.back_stations[i + 1]);
                let t = errands::PASS_S.max(gap / errands::TOSS_MS);
                c.back_hands[i] = Hand::Giving;
                c.back_busy[i] = now + t;
                c.back_hands[i + 1] = Hand::Empties;
                c.back_busy[i + 1] = now + t;
            }
        }
        if c.back_hands[0] == Hand::Empty
            && c.back_busy[0] <= now
            && back_placed[0]
            && c.at_fire > 0
        {
            c.at_fire -= 1;
            c.back_hands[0] = Hand::Empties;
            c.back_busy[0] = now + errands::PICK_S * 0.5;
        }
    }
    // Empties back: down the line by hand, or carried by the children and the old.
    let back = c.coming.iter().filter(|&&t| t <= now).count() as u32;
    c.coming.retain(|&t| t > now);
    c.at_well += back;
    let (fire_pile, well_pile) = c.piles();
    for k in 0..c.carriers.len() {
        let (e, count, until) = c.carriers[k];
        if until > now {
            continue;
        }
        let p = pos_of(e);
        if count == 0 && near(p, fire_pile, 1.2) && c.at_fire > 0 {
            let take = c.at_fire.min(errands::EMPTIES_AT_ONCE);
            c.at_fire -= take;
            c.carriers[k] = (e, take, now + errands::PICK_S);
        } else if count > 0 && near(p, well_pile, 1.2) {
            c.at_well += count;
            c.carriers[k] = (e, 0, now + errands::PICK_S);
        }
    }
}

/// The fire's animation params, each set only when it changes (setting one allocates).
fn put_params(anim: Option<&mut AnimationParams>, values: [f32; 5]) {
    let Some(an) = anim else {
        return;
    };
    for (name, v) in ["carry", "smoke", "aghast", "draw_water", "cower"]
        .into_iter()
        .zip(values)
    {
        if an.values.get(name).copied().unwrap_or(0.0) != v {
            an.set(name, v);
        }
    }
}

/// What the residents' part in the law needs ([`crate::law`]).
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct LawWorld<'w, 's> {
    crimes: ResMut<'w, crate::law::Crimes>,
    chats: ResMut<'w, crate::chat::Chats>,
    word: ResMut<'w, crate::word::Word>,
    dangers: ResMut<'w, crate::danger::Dangers>,
    night: ResMut<'w, crate::watch::Night>,
    lights: Query<'w, 's, (Entity, &'static engine_world::LightOnBody)>,
    animals: Query<'w, 's, (Entity, &'static Transform, &'static crate::wildlife::Animal)>,
    fighters: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static Npc,
            &'static crate::NpcBrain,
        ),
        Without<crate::wildlife::Animal>,
    >,
    attacks: MessageReader<'w, 's, engine_world::AttackEvent>,
    barks: ResMut<'w, crate::bark::Barks>,
    noise: MessageWriter<'w, engine_world::NoiseEvent>,
    /// The players: what the world simulates round that has a body to be seen. A camera
    /// carrying the focus (the editor's free camera, a tour camera) is nobody, so nobody tells
    /// it to get out of their house, talks to it or stares at it.
    focus: Query<
        'w,
        's,
        Entity,
        (
            With<engine_world::SimulationFocus>,
            Without<engine_render::Camera>,
        ),
    >,
    deaths: ResMut<'w, crate::dead::Deaths>,
    died: MessageReader<'w, 's, engine_world::Died>,
    vitals: Query<'w, 's, (&'static crate::agent::NpcVitals, Has<crate::dead::Dead>)>,
    regards: ResMut<'w, crate::regard::Regards>,
    regard_of: Query<'w, 's, (Entity, &'static engine_world::Regard)>,
    notices: ResMut<'w, crate::notice::Notices>,
    disguises: ResMut<'w, crate::disguise::Disguises>,
    plays: ResMut<'w, crate::play::Plays>,
    dances: ResMut<'w, crate::merry::Dances>,
    taverns: ResMut<'w, crate::tavern::Taverns>,
    passing: ResMut<'w, crate::passing::Passing>,
    ferries: ResMut<'w, crate::ferry::Ferries>,
    waterside: ResMut<'w, crate::waterside::Waterside>,
    markets: ResMut<'w, crate::market::Markets>,
    stocks: ResMut<'w, crate::stocks::Stocks>,
    hurt: ResMut<'w, crate::hurt::Hurt>,
    funerals: ResMut<'w, crate::funeral::Funerals>,
    weddings: ResMut<'w, crate::wedding::Weddings>,
    laundry: ResMut<'w, crate::laundry::Laundry>,
    criers: ResMut<'w, crate::crier::Criers>,
    farming: ResMut<'w, crate::farming::Farming>,
    fetching: ResMut<'w, crate::fetch::Wells>,
    haul: ResMut<'w, crate::haul::Haul>,
    lamps: ResMut<'w, crate::lamp::Lamps>,
    busking: ResMut<'w, crate::busker::Busking>,
    cutpurses: ResMut<'w, crate::cutpurse::Cutpurses>,
    town: ResMut<'w, crate::town_dog::TownCues>,
    hawkers: ResMut<'w, crate::hawker::Hawkers>,
    chores: ResMut<'w, crate::chores::Chores>,
    evenings: ResMut<'w, crate::evening::Evenings>,
    showers: ResMut<'w, crate::showers::Showers>,
    shops: ResMut<'w, crate::shops::Shops>,
    crafts: ResMut<'w, crate::crafts::Crafts>,
    limewash: ResMut<'w, crate::limewash::Limewash>,
    street: Res<'w, crate::street::Street>,
    cookouts: ResMut<'w, crate::street::Cookouts>,
    daybench: ResMut<'w, crate::daybench::Daybench>,
    alms: ResMut<'w, crate::alms::Alms>,
    hands: ResMut<'w, crate::hands::Hands>,
    /// The water disturbed by bathers, for the water module (when it runs).
    splashes: Option<ResMut<'w, Messages<engine_world::WaterDisturbance>>>,
    cold: ResMut<'w, crate::cold::Cold>,
    catch: ResMut<'w, crate::catch::Catch>,
    snow: ResMut<'w, crate::snow::Snow>,
    service: ResMut<'w, crate::service::Service>,
    raising: ResMut<'w, crate::raising::Raising>,
    storm: ResMut<'w, crate::storm::Storm>,
    sleepers: ResMut<'w, crate::minds::Sleepers>,
    surface: Option<ResMut<'w, engine_world::SurfaceLayers>>,
    /// The market's strollers, for a cutpurse working a show's crowd.
    strollers: Query<
        'w,
        's,
        (
            Entity,
            &'static Transform,
            &'static crate::crowd::CrowdAgent,
        ),
    >,
    rafts: Query<'w, 's, (Entity, &'static crate::ferry::Ferry)>,
    boats: ResMut<'w, crate::boats::Boats>,
    boat_q: Query<'w, 's, (Entity, &'static crate::boats::FishingBoat)>,
    /// How the player moves (crouched, still), for how soon they are made out.
    focus_moves: Query<'w, 's, &'static LocomotionState, With<engine_world::SimulationFocus>>,
    wary: Query<'w, 's, &'static crate::notice::Wary>,
    /// Names, for the family name two greeting each other share.
    names: Query<'w, 's, &'static Name>,
}

/// World resources the planner reads.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct DaysWorld<'w> {
    time: Res<'w, Time>,
    clock: Option<Res<'w, GameClock>>,
    weather: Option<Res<'w, WeatherState>>,
    indoors: Option<Res<'w, Indoors>>,
    nav: ResMut<'w, NavGrid>,
    world: Res<'w, TacticalWorld>,
    ground: Res<'w, Ground>,
    water: Res<'w, Water>,
    wear: Option<Res<'w, GroundWear>>,
    links: Option<Res<'w, NavLinks>>,
    roads: Option<Res<'w, crate::roads::NavRoads>>,
    heat: Option<Res<'w, HeatField>>,
    ids: Option<Res<'w, PersistentIds>>,
}

pub(crate) type ResidentItem<'a> = (
    Entity,
    &'a Resident,
    &'a mut ResidentState,
    &'a Transform,
    &'a mut MoveIntent,
    &'a mut NavAgent,
    Option<&'a NpcMotor>,
    Option<&'a mut AnimationParams>,
    Has<Resting>,
    Option<&'a Npc>,
    Option<&'a Errand>,
);

type SpotItem<'a> = (
    Entity,
    &'a UseSpot,
    &'a Transform,
    &'a GlobalTransform,
    Has<ChildOf>,
    Option<&'a SpotTaken>,
);

/// Seconds between path plans of a walking resident.
const REPLAN_S: f64 = 1.0;

/// A shop's board, its keeper's and buyers' places keep this far from any spot (the goods left
/// at the door, a bench, a woodpile's).
const SHOP_SPOT_CLEAR_M: f64 = 0.7;

/// A pitch for a craft before a workshop door keeps this far from any spot, as a shop's board.
const CRAFT_SPOT_CLEAR_M: f64 = 0.8;
/// How often a walker checks it is getting on, and how far it must have got meanwhile.
const STALL_S: f64 = 2.0;
const STALL_M: f64 = 0.3;
/// Close enough to a spot to take it, meters.
pub(crate) const ARRIVE_M: f64 = 0.45;
/// How near a shut door a resident stops to open it, meters.
const DOOR_REACH_M: f64 = 1.1;
/// Ladder pace, meters a second (the animation module's climb reads best at 0.3 to 0.45).
const CLIMB_MPS: f32 = 0.38;
/// Trips longer than this (meters across) go by road when roads join the ends: the grid
/// searches about a hundred meters round a walker.
const ROAD_TRIP_M: f64 = 80.0;
/// A road point this near (meters) is passed.
const ROAD_PASS_M: f64 = 6.0;

/// Keep every resident's day (`FixedUpdate`, `NpcSet::Prepare`, after the far ones rest).
#[allow(clippy::too_many_arguments)]
pub(crate) fn live_days(
    mut commands: Commands,
    mut w: DaysWorld,
    mut skipped: MessageReader<TimeSkipped>,
    mut residents: Query<ResidentItem, Without<crate::dead::Dead>>,
    spots: Query<SpotItem, Without<Resident>>,
    mut portals: Query<(&mut Portal, Has<Interactable>)>,
    mut interact: MessageWriter<Interact>,
    bodies: Query<&Transform>,
    mut story: MessageWriter<StoryEvent>,
    mut anim_triggers: MessageWriter<AnimationTrigger>,
    mut douse: MessageWriter<Douse>,
    mut fires: Local<FireChains>,
    mut law: LawWorld,
) {
    let skip = skipped.read().count() > 0;
    // The sleeping say nothing.
    law.barks.hush.clear();
    let hush = law.sleepers.out.iter().filter(|x| x.1).map(|x| x.0);
    law.barks.hush.extend(hush);
    let Some(clock) = w.clock.as_deref().copied() else {
        return;
    };
    if residents.is_empty() {
        return;
    }
    let now = w.time.elapsed_secs_f64();
    let rain_now = wet(w.weather.as_deref());
    // A storm brewing keeps folk in as rain does (the washing in, the stalls packed up).
    if let Some(ws) = w.weather.as_deref() {
        law.storm.watch(ws.storm, ws.wind, now);
    }
    let raining = rain_now || law.storm.brewing;
    // How warm it feels out of doors, and whether it is a day for sitting out.
    let feels = w.weather.as_deref().map_or(15.0, |ws| {
        crate::cold::feels_c(ws.temperature_c, ws.wind.length(), rain_now)
    });
    let fine = !raining && crate::cold::mild(feels);
    let indoors = w.indoors.as_deref();
    let mut infos: Vec<SpotInfo> = spots
        .iter()
        .map(|(e, s, t, g, child, taken)| {
            // A root spot by its own transform (current at once, before transforms
            // propagate: a spot spawned this step counts); a spot on a house by the house's.
            let (at, fwd) = if child {
                (g.translation(), g.forward())
            } else {
                (t.translation, t.rotation * Vec3::NEG_Z)
            };
            SpotInfo {
                entity: e,
                spot: s.clone(),
                at,
                facing: Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero(),
                taken_by: taken.map(|t| t.by),
                sheltered: indoors.is_some_and(|i| i.sheltered(at)),
                room: if s.room.is_empty() {
                    indoors
                        .and_then(|i| i.room_at(at))
                        .map(|r| r.name.clone())
                        .unwrap_or_default()
                } else {
                    s.room.clone()
                },
            }
        })
        .collect();
    let hides: Vec<(DVec3, String)> = infos
        .iter()
        .filter(|s| s.spot.kind == errands::hide_kind())
        .map(|s| (s.at, s.room.clone()))
        .collect();
    let wells: Vec<DVec3> = infos
        .iter()
        .filter(|s| s.spot.kind == errands::well_kind())
        .map(|s| s.at)
        .collect();
    // Who has an alarm, to pass it on: where they are, the fire, since when, last burning.
    let alarmed: Vec<(DVec3, DVec3, f64, f64)> = residents
        .iter()
        .filter_map(|item| {
            let a = item.2.alarm?;
            Some((item.3.translation, a.fire, a.since, a.burning))
        })
        .collect();
    let mut events: Vec<StoryEvent> = Vec::new();
    let mut triggers: Vec<AnimationTrigger> = Vec::new();
    let mut douses: Vec<Douse> = Vec::new();
    // Those woken from a drugged or spellbound sleep: dazed, they say so.
    for e in std::mem::take(&mut law.sleepers.woke) {
        events.push(StoryEvent {
            kind: "woke".into(),
            actor: Some(e),
            ..Default::default()
        });
        if let Ok(t) = bodies.get(e) {
            law.barks.say(
                now,
                e,
                crate::bark::BarkLine::Woken,
                t.translation,
                &mut law.noise,
            );
        }
    }
    // Bucket chains: those fetching water from one well for one fire stand in line.
    if w.heat.is_some() {
        tend_chains(
            &mut fires,
            &mut residents,
            w.heat.as_deref(),
            now,
            &mut douses,
            &mut triggers,
        );
    }
    // The law: crimes told of, trespassers in houses, the hue passed on.
    {
        let open: Vec<String> = residents
            .iter()
            .filter(|item| item.2.activity == Activity::Work)
            .filter_map(|item| {
                let s = item.2.spot?;
                infos.iter().find(|i| i.entity == s).map(|i| i.room.clone())
            })
            .collect();
        let focus: Vec<Entity> = law.focus.iter().collect();
        // The dead of this step drop out of their day; the revived get up again.
        let died: Vec<engine_world::Died> = law.died.read().copied().collect();
        law.hurt.died.extend(died.iter().map(|d| d.entity));
        let freed = crate::dead::take_in(
            &mut law.deaths,
            died,
            &mut law.crimes,
            &mut law.word,
            &mut residents,
            &bodies,
            &law.animals,
            &focus,
            indoors,
            now,
            &mut events,
        );
        for (e, spot) in freed {
            commands
                .entity(e)
                .try_insert(crate::dead::Dead { since: now });
            if let Some(s) = spot {
                if let Some(i) = infos.iter_mut().find(|i| i.entity == s) {
                    i.taken_by = None;
                }
                if let Ok(mut ec) = commands.get_entity(s) {
                    ec.remove::<SpotTaken>();
                }
            }
        }
        for b in &law.deaths.bodies {
            if b.gone.is_none()
                && law
                    .vitals
                    .get(b.who)
                    .is_ok_and(|(v, dead)| dead && !v.downed)
            {
                commands.entity(b.who).remove::<crate::dead::Dead>();
            }
        }
        let sight = crate::world_model::Sight {
            world: &w.world,
            physics: None,
            ground: &w.ground,
            obscurance: None,
        };
        law.regards.of.clear();
        law.regards
            .of
            .extend(law.regard_of.iter().map(|(e, r)| (e, *r)));
        // Places to hide, for a hunt.
        law.crimes.hides.clear();
        if !law.crimes.hues.is_empty() {
            law.crimes.hides.extend(
                infos
                    .iter()
                    .filter(
                        |i| matches!(&i.spot.kind, SpotKind::Other(k) if k == crate::hunt::HIDE),
                    )
                    .map(|i| i.at),
            );
        }
        law.crimes.lit.clear();
        law.crimes
            .lit
            .extend(law.lights.iter().map(|(e, l)| (e, l.visibility())));
        crate::word::forget_settled(&mut law.word, &law.crimes, &bodies);
        // Who half sees or hears the player (or a noise), and who knows they are there.
        // (Kept till the next look: villagers look about every few steps.)
        law.notices.noises.extend_from_slice(&law.night.noises);
        {
            let (crimes, night, regards, word) = (&law.crimes, &law.night, &law.regards, &law.word);
            let moves = &law.focus_moves;
            let wary = &law.wary;
            crate::notice::tend_notice(
                &mut law.notices,
                &mut residents,
                &bodies,
                &|f| moves.get(f).ok().copied(),
                &focus,
                &|f, far| crimes.seen_far(f, far),
                &|e| night.busy(e) || regards.busy(e) || word.wary_of(e).is_some(),
                &|e| wary.get(e).ok().copied(),
                indoors,
                &sight,
                now,
                &mut events,
                &mut law.barks,
            );
        }
        // Those in disguise: known faces seen up close, the real thing growing suspicious.
        {
            let homes: Vec<String> = residents.iter().map(|i| i.1.home.clone()).collect();
            let notices = &law.notices;
            let moves = &law.focus_moves;
            crate::disguise::tend_disguise(
                &mut law.disguises,
                &mut residents,
                &bodies,
                &|f| moves.get(f).ok().copied(),
                &|e, who| !focus.contains(&who) || notices.knows(e, who),
                &|at| {
                    let room = indoors
                        .and_then(|i| i.room_at(at))
                        .map(|r| r.name.as_str())
                        .unwrap_or_default();
                    !room.is_empty()
                        && !crate::law::public_room(room)
                        && homes.iter().any(|h| crate::law::in_home(room, h))
                },
                now,
                &mut events,
                &mut law.barks,
            );
        }
        let notices = &law.notices;
        let disguises = &law.disguises;
        let knows = |e: Entity, who: Entity| !focus.contains(&who) || notices.knows(e, who);
        // Knows them for who they are: made out, and not hidden in another's clothes.
        let recognises = |e: Entity, who: Entity| knows(e, who) && disguises.known(e, who);
        // Asks "who goes there": not one it takes for one of the watch.
        let asks = |e: Entity, who: Entity| {
            knows(e, who) && !disguises.passes_as(e, who, &["guard", "watch"])
        };
        crate::law::raise_hues(
            &mut law.crimes,
            &mut residents,
            &bodies,
            &focus,
            indoors,
            &sight,
            &open,
            &knows,
            now,
            &mut events,
        );
        // Funerals: the dead carried to the grave, the street bowing as they pass.
        {
            let deaths = &law.deaths;
            let due = law
                .funerals
                .due(|e| deaths.body(e).map(|b| (b.id.clone(), b.households.clone())));
            let wedding_hour = (clock.day(), clock.weekday(7), clock.hour());
            // (A town with no church weds nobody.)
            let has_church =
                indoors.is_some_and(|i| i.rooms.iter().any(|r| crate::law::sanctuary(&r.name)));
            let weds = (has_church
                && law.weddings.looking(
                    wedding_hour.0,
                    wedding_hour.1,
                    wedding_hour.2,
                    !raining,
                    now,
                ))
                || !law.weddings.weddings().is_empty();
            let folk: Vec<crate::funeral::Mourner> =
                if due.is_empty() && law.funerals.funerals().is_empty() && !weds {
                    Vec::new()
                } else {
                    let (hour, day) = (clock.hour(), clock.day());
                    residents
                        .iter()
                        .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                        .map(|i| {
                            let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                            let calm = !i.8
                                && i.10.is_none()
                                && i.2.alarm.is_none()
                                && i.2.hue.is_none()
                                && i.2.fright.is_none()
                                && i.2.at_body.is_none()
                                && !law.stocks.busy(i.0)
                                && !law.hurt.busy(i.0)
                                && !law.ferries.busy(i.0)
                                && !law.boats.busy(i.0)
                                && !law.taverns.busy(i.0)
                                && !law.funerals.busy(i.0)
                                && !law.weddings.busy(i.0)
                                && !law.laundry.busy(i.0)
                                && !law.fetching.busy(i.0)
                                && !law.haul.busy(i.0)
                                && !law.lamps.busy(i.0)
                                && !law.hawkers.busy(i.0)
                                && !law.chores.busy(i.0)
                                && !law.limewash.busy(i.0)
                                && !law.cookouts.busy(i.0)
                                && !law.daybench.busy(i.0)
                                && !law.alms.busy(i.0)
                                && !law.cold.busy(i.0)
                                && !law.snow.busy(i.0)
                                && !law.service.busy(i.0)
                                && !law.raising.busy(i.0)
                                && !law.storm.busy(i.0)
                                && !law.catch.busy(i.0)
                                && !law.evenings.busy(i.0)
                                && !law.showers.busy(i.0)
                                && !law.shops.busy(i.0)
                                && !law.crafts.busy(i.0)
                                && !law.busking.busy(i.0)
                                && !law.cutpurses.busy(i.0)
                                && !law.criers.busy(i.0);
                            let mut households: Vec<String> =
                                i.1.groups
                                    .iter()
                                    .filter(|g| g.starts_with("household."))
                                    .cloned()
                                    .collect();
                            if !i.1.home.is_empty() {
                                households.push(format!("home:{}", i.1.home));
                            }
                            crate::funeral::Mourner {
                                who: i.0,
                                pos: i.3.translation,
                                id: i.1.id.clone(),
                                households,
                                child: crate::play::child(i.1),
                                elder: i.1.groups.iter().any(|g| g.contains("elder")),
                                priest: i.1.groups.iter().any(|g| g == "trade.priest"),
                                calm,
                                at_leisure: calm
                                    && law.plays.of(i.0).is_none()
                                    && law.dances.of(i.0).is_none()
                                    && i.1.block_for(hour, day, wd).is_some_and(|b| {
                                        i.1.schedule.blocks[b].activity == Activity::Wander
                                    }),
                            }
                        })
                        .collect()
                };
            // Before a room's way out (meters out from it).
            let outside = |room: &str| {
                let i = indoors?;
                i.portals_of(room)
                    .find(|p| p.portal.front.is_empty() || p.portal.back.is_empty())
                    .map(|p| {
                        let n = p.normal.as_dvec3();
                        let out = if p.portal.back == room { n } else { -n };
                        DVec3::new(p.center.x, 0.0, p.center.z)
                            + out.with_y(0.0).normalize_or_zero() * crate::funeral::DOOR_OUT_M
                    })
            };
            let church = indoors.and_then(|i| {
                i.rooms
                    .iter()
                    .find(|r| crate::law::sanctuary(&r.name))
                    .map(|r| r.name.clone())
            });
            let church_door = church.as_deref().and_then(outside);
            // A way between two points on the ground, from the grid.
            let mut way_between = |from: DVec3, to: DVec3, place: String, grave: Option<Entity>| {
                let ground = &w.ground;
                let from = DVec3::new(from.x, ground.height(from).unwrap_or(from.y), from.z);
                let mut points = vec![from];
                let mut out = Vec::new();
                let mut ctx = w.nav.ctx(&w.world, ground, &w.water);
                let _ = ctx.find_path(from, to, &mut |_| 0.0, &mut out);
                points.extend(out);
                if points
                    .last()
                    .is_none_or(|p| p.with_y(0.0).distance(to.with_y(0.0)) > 0.5)
                {
                    points.push(to);
                }
                crate::funeral::Way {
                    from,
                    to,
                    grave,
                    place,
                    points,
                }
            };
            for (id, households) in due {
                // Before the door of the dead's home (else the church), to a grave (else
                // before the church door).
                // Its home, else the home its household keeps.
                let home = households
                    .iter()
                    .find_map(|h| h.strip_prefix("home:"))
                    .or_else(|| {
                        folk.iter()
                            .filter(|m| m.households.iter().any(|h| households.contains(h)))
                            .find_map(|m| m.households.iter().find_map(|h| h.strip_prefix("home:")))
                    })
                    .and_then(outside);
                let Some(from) = home.or(church_door) else {
                    continue;
                };
                let grave = infos
                    .iter()
                    .filter(|s| {
                        matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::funeral::GRAVE_KIND)
                            && s.taken_by.is_none()
                    })
                    .min_by(|a, b| {
                        let near = church_door.unwrap_or(from);
                        a.at.distance(near).total_cmp(&b.at.distance(near))
                    })
                    .map(|s| (s.entity, s.at));
                let Some(to) = grave.map(|g| g.1).or(church_door) else {
                    continue;
                };
                let way = way_between(
                    from,
                    to,
                    church.clone().unwrap_or_else(|| "grave".into()),
                    grave.map(|g| g.0),
                );
                law.funerals
                    .begin(&id, &households, way, &folk, now, &mut events);
            }
            law.funerals
                .tend(&folk, now, w.time.delta_secs_f64(), &mut events);
            law.funerals.show(&mut commands);
            for (who, at, line) in std::mem::take(&mut law.funerals.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, name) in std::mem::take(&mut law.funerals.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.funerals.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::funeral::calm(i.7.as_deref_mut());
                }
            }
            // Weddings: wed at the church door, out under the grain, the party through the
            // streets to the green (else the inn's door, else back at the church door).
            let (day, wd, hour) = wedding_hour;
            // (None until the town has a church door to be wed at.)
            let couples = match church_door {
                Some(_) => law.weddings.due(&folk, day, wd, hour, !raining, now),
                None => Vec::new(),
            };
            if let (false, Some(door)) = (couples.is_empty(), church_door) {
                let greens = crate::merry::greens(
                    infos
                        .iter()
                        .filter(|s| s.spot.kind == crate::merry::dance_kind())
                        .map(|s| s.at),
                    indoors,
                    &|p| w.ground.height(p),
                );
                let inn = indoors.and_then(|i| {
                    let words = Activity::Inn.public_rooms().unwrap_or(&[]);
                    i.rooms
                        .iter()
                        .filter(|r| {
                            let n = r.name.to_lowercase();
                            r.indoor && words.iter().any(|w| n.contains(w))
                        })
                        .filter_map(|r| outside(&r.name).map(|d| (d, r.name.clone())))
                        .min_by(|a, b| a.0.distance(door).total_cmp(&b.0.distance(door)))
                });
                let feast = crate::merry::green_near(&greens, door)
                    .cloned()
                    .or(inn)
                    .unwrap_or((door, church.clone().unwrap_or_default()));
                for couple in couples {
                    let way = way_between(door, feast.0, feast.1.clone(), None);
                    law.weddings.begin(couple, way, &folk, now, &mut events);
                }
            }
            law.weddings
                .tend(&folk, now, w.time.delta_secs_f64(), &mut events);
            for (who, at, line) in std::mem::take(&mut law.weddings.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, name) in std::mem::take(&mut law.weddings.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.weddings.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::wedding::calm(i.7.as_deref_mut());
                }
            }
        }
        // The stocks: the court's petty culprits sit their sentence, the town comes to look.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let fair = !raining && (7.0..20.0).contains(&hour);
            let frames: Vec<crate::stocks::Frame> = infos
                .iter()
                .filter(|s| {
                    matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::stocks::STOCKS_KIND)
                })
                .map(|s| crate::stocks::Frame {
                    spot: s.entity,
                    at: s.at,
                    facing: s.facing,
                    action: s.spot.action.clone(),
                    taken_by: s.taken_by,
                })
                .collect();
            let folk: Vec<crate::stocks::Townsfolk> = if frames.is_empty() {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .map(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let calm = !i.8
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && i.2.chat.is_none()
                            && law.plays.of(i.0).is_none()
                            && law.dances.of(i.0).is_none()
                            && !law.taverns.busy(i.0)
                            && !law.ferries.busy(i.0)
                            && !law.boats.busy(i.0);
                        let leisure = calm
                            && i.1.block_for(hour, day, wd).is_some_and(|b| {
                                i.1.schedule.blocks[b].activity == Activity::Wander
                            });
                        crate::stocks::Townsfolk {
                            who: i.0,
                            pos: i.3.translation,
                            id: i.1.id.clone(),
                            house: i
                                .1
                                .groups
                                .iter()
                                .find(|g| g.starts_with("household."))
                                .cloned()
                                .unwrap_or_else(|| i.1.home.clone()),
                            child: crate::play::child(i.1),
                            elder: i
                                .1
                                .groups
                                .iter()
                                .any(|g| g.contains("elder") || g.contains("priest")),
                            guard: crate::law::is_guard(i.1),
                            calm,
                            at_leisure: leisure,
                            passing: calm && !leisure && i.2.phase == Phase::Going,
                        }
                    })
                    .collect()
            };
            // Those sentenced who are not townsfolk (the hero): by their bodies.
            let mut folk = folk;
            if !frames.is_empty() {
                let outside: Vec<Entity> = law
                    .stocks
                    .culprits()
                    .filter(|&e| !folk.iter().any(|f| f.who == e))
                    .collect();
                for who in outside {
                    let Ok(t) = bodies.get(who) else { continue };
                    folk.push(crate::stocks::Townsfolk {
                        who,
                        pos: t.translation,
                        id: law
                            .names
                            .get(who)
                            .map_or("stranger".into(), |n| n.as_str().to_string()),
                        house: String::new(),
                        child: false,
                        elder: false,
                        guard: false,
                        calm: true,
                        at_leisure: false,
                        passing: false,
                    });
                }
            }
            law.stocks
                .tend(&frames, &folk, now, clock.total_hours(), fair, &mut events);
            for (who, at, line) in std::mem::take(&mut law.stocks.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, name) in std::mem::take(&mut law.stocks.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        // Wash day: the washing out at the water or the tub, on the lines, and in again.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let weekday = clock.weekday(7);
            let looking = law.laundry.wash_day(weekday, hour, !raining);
            let folk: Vec<crate::laundry::Homefolk> = if !looking && law.laundry.washes().is_empty()
            {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .map(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let calm = !i.8
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && !law.stocks.busy(i.0)
                            && !law.hurt.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0);
                        let home = i.1.home.clone();
                        let at_home = calm
                            && !home.is_empty()
                            && i.1.block_for(hour, day, wd).is_some_and(|b| {
                                let b = &i.1.schedule.blocks[b];
                                b.room == home && b.activity != Activity::Sleep
                            });
                        let house =
                            i.1.groups
                                .iter()
                                .find(|g| g.starts_with("household."))
                                .cloned()
                                .or_else(|| (!home.is_empty()).then(|| format!("home:{home}")))
                                .unwrap_or_default();
                        crate::laundry::Homefolk {
                            who: i.0,
                            pos: i.3.translation,
                            id: i.1.id.clone(),
                            house,
                            home,
                            homemaker: i.1.groups.iter().any(|g| g == "trade.homemaker"),
                            at_home,
                        }
                    })
                    .collect()
            };
            let due = law.laundry.due(&folk, day, weekday, hour, !raining);
            if !due.is_empty() {
                let ground = &w.ground;
                let water = &w.water;
                let mut ctx = w.nav.ctx(&w.world, ground, water);
                // Somewhere to stand at about its height (the ground, a deck), out of the water
                // and out of doors.
                let mut open = |p: DVec3| {
                    ctx.walkable(p)
                        && water.sample(p).is_none_or(|w| w.surface_height < p.y - 0.2)
                        && indoors.is_none_or(|i| i.room_at(p).is_none_or(|r| !r.indoor))
                };
                for (house, washer) in due {
                    let Some(home) = folk
                        .iter()
                        .find(|f| f.who == washer)
                        .map(|f| f.home.clone())
                    else {
                        continue;
                    };
                    // Before the house's way out, and the way out of it.
                    let Some((door, out)) = way_out(indoors, &infos, ground, &home) else {
                        continue;
                    };
                    let side = DVec3::new(-out.z, 0.0, out.x);
                    // A line on whichever side of the door has room for one.
                    let line = [side, -side].into_iter().find_map(|s| {
                        let [a, b] = crate::laundry::Yard::line_on(door, out, s);
                        let ok = [a, a.lerp(b, 0.5), b, b + s * 0.5]
                            .into_iter()
                            .all(&mut open);
                        ok.then(|| {
                            // On the ground there, or level with the door (a deck).
                            let g = |p: DVec3| {
                                let y = ground
                                    .height(p)
                                    .filter(|h| (h - door.y).abs() < 0.8)
                                    .unwrap_or(door.y);
                                DVec3::new(p.x, y, p.z)
                            };
                            (s, [g(a), g(b)])
                        })
                    });
                    let away = line.map_or(side, |l| l.0);
                    // The water's edge or a well near the door, else a tub before it.
                    let edge = law
                        .waterside
                        .edges()
                        .filter(|e| flat_dist(e.at, door) < crate::laundry::WATER_M)
                        .min_by(|a, b| flat_dist(a.at, door).total_cmp(&flat_dist(b.at, door)))
                        .map(|e| {
                            (
                                flat_dist(e.at, door),
                                crate::laundry::Site::Water(e.at, e.out),
                            )
                        });
                    let well = wells
                        .iter()
                        .filter(|p| flat_dist(**p, door) < crate::laundry::WATER_M)
                        .min_by(|a, b| flat_dist(**a, door).total_cmp(&flat_dist(**b, door)))
                        .map(|p| (flat_dist(*p, door), crate::laundry::Site::Well(*p)));
                    let own = law
                        .street
                        .of(&home, crate::street::PieceKind::WashTub)
                        .map(|t| {
                            let (at, face) = t.wash_place();
                            crate::laundry::Site::Own(at, face)
                        });
                    let site = own
                        .or(match (edge, well) {
                            (Some(e), Some(w)) => Some(if e.0 <= w.0 { e.1 } else { w.1 }),
                            (e, w) => e.or(w).map(|x| x.1),
                        })
                        .unwrap_or_else(|| {
                            let t = crate::laundry::Yard::tub(door, out, away);
                            let t = if open(t) {
                                t
                            } else {
                                door + out * crate::laundry::TUB_OUT_M
                            };
                            crate::laundry::Site::Tub(DVec3::new(
                                t.x,
                                ground
                                    .height(t)
                                    .filter(|h| (h - door.y).abs() < 0.8)
                                    .unwrap_or(door.y),
                                t.z,
                            ))
                        });
                    let yard = crate::laundry::Yard {
                        door,
                        out,
                        site,
                        line: line.map(|l| l.1),
                    };
                    law.laundry.begin(&house, washer, yard, day);
                }
            }
            law.laundry
                .tend(&folk, now, day, hour, !raining, &mut events);
            law.laundry.show(&mut commands);
            for (who, at, line) in std::mem::take(&mut law.laundry.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, name) in std::mem::take(&mut law.laundry.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.laundry.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::laundry::calm(i.7.as_deref_mut());
                }
            }
        }
        // The town crier: the bell at the cross, the crowd, the news.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let fair = !raining && (7.0..20.0).contains(&hour);
            law.criers.sort_news(clock.total_hours());
            let due = law.criers.due(day, hour, fair);
            let folk: Vec<crate::crier::Hearer> = if due.is_none() && law.criers.cry.is_none() {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .map(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let calm = !i.8
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && i.2.chat.is_none()
                            && law.plays.of(i.0).is_none()
                            && law.dances.of(i.0).is_none()
                            && !law.taverns.busy(i.0)
                            && !law.ferries.busy(i.0)
                            && !law.boats.busy(i.0)
                            && !law.stocks.busy(i.0)
                            && !law.hurt.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.laundry.busy(i.0)
                            && !law.fetching.busy(i.0)
                            && !law.haul.busy(i.0)
                            && !law.lamps.busy(i.0)
                            && !law.hawkers.busy(i.0)
                            && !law.chores.busy(i.0)
                            && !law.limewash.busy(i.0)
                            && !law.cookouts.busy(i.0)
                            && !law.daybench.busy(i.0)
                            && !law.alms.busy(i.0)
                            && !law.cold.busy(i.0)
                            && !law.snow.busy(i.0)
                            && !law.service.busy(i.0)
                            && !law.raising.busy(i.0)
                            && !law.storm.busy(i.0)
                            && !law.catch.busy(i.0)
                            && !law.evenings.busy(i.0)
                            && !law.showers.busy(i.0)
                            && !law.shops.busy(i.0)
                            && !law.crafts.busy(i.0)
                            && !law.busking.busy(i.0)
                            && !law.cutpurses.busy(i.0);
                        let block = i.1.block_for(hour, day, wd);
                        let leisure = calm
                            && block.is_some_and(|b| {
                                i.1.schedule.blocks[b].activity == Activity::Wander
                            });
                        crate::crier::Hearer {
                            who: i.0,
                            pos: i.3.translation,
                            id: i.1.id.clone(),
                            crier: i.1.groups.iter().any(|g| g == "trade.crier"),
                            guard: crate::law::is_guard(i.1),
                            calm: calm
                                && block.is_none_or(|b| {
                                    i.1.schedule.blocks[b].activity != Activity::Sleep
                                }),
                            at_leisure: leisure,
                            passing: calm && !leisure && i.2.phase == Phase::Going,
                        }
                    })
                    .collect()
            };
            if let Some(slot) = due {
                // Where: the market cross, before the stalls, the green, the church door, the
                // inn's door.
                let cross = infos
                    .iter()
                    .find(|s| {
                        matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::crier::CROSS_KIND)
                    })
                    .map(|s| (s.at, s.facing.as_dvec3()));
                let stalls = || {
                    let st: Vec<&SpotInfo> = infos
                        .iter()
                        .filter(|s| s.spot.kind == SpotKind::Stall)
                        .collect();
                    if st.is_empty() {
                        return None;
                    }
                    let n = st.len() as f64;
                    let mid = st.iter().map(|s| s.at).sum::<DVec3>() / n;
                    let out = st.iter().map(|s| s.facing.as_dvec3()).sum::<DVec3>();
                    let out = DVec3::new(out.x, 0.0, out.z).normalize_or(DVec3::Z);
                    Some((mid + out * crate::crier::STALLS_OUT_M, out))
                };
                let green = || {
                    let greens = crate::merry::greens(
                        infos
                            .iter()
                            .filter(|s| s.spot.kind == crate::merry::dance_kind())
                            .map(|s| s.at),
                        indoors,
                        &|p| w.ground.height(p),
                    );
                    greens.first().map(|g| (g.0, DVec3::Z))
                };
                let door = |room: Option<String>| {
                    let i = indoors?;
                    let room = room?;
                    i.portals_of(&room)
                        .find(|p| p.portal.front.is_empty() || p.portal.back.is_empty())
                        .map(|p| {
                            let n = p.normal.as_dvec3();
                            let out = if p.portal.back == room { n } else { -n };
                            let out = out.with_y(0.0).normalize_or(DVec3::Z);
                            (DVec3::new(p.center.x, 0.0, p.center.z) + out * 3.0, out)
                        })
                };
                let church = indoors.and_then(|i| {
                    i.rooms
                        .iter()
                        .find(|r| crate::law::sanctuary(&r.name))
                        .map(|r| r.name.clone())
                });
                let inn = indoors.and_then(|i| {
                    let words = Activity::Inn.public_rooms().unwrap_or(&[]);
                    i.rooms
                        .iter()
                        .find(|r| {
                            let n = r.name.to_lowercase();
                            r.indoor && words.iter().any(|w| n.contains(w))
                        })
                        .map(|r| r.name.clone())
                });
                let place = cross
                    .or_else(stalls)
                    .or_else(green)
                    .or_else(|| door(church))
                    .or_else(|| door(inn));
                if let Some((at, facing)) = place
                    && let Some(crier) = crate::crier::Criers::pick(&folk, at, cross.is_some())
                {
                    let tomorrow = (clock.weekday(7) + 1) % 7;
                    law.criers.begin(
                        crier,
                        at,
                        facing,
                        day,
                        slot,
                        now,
                        tomorrow == crate::trades::MARKET_DAY as u64,
                        tomorrow == crate::trades::REST_DAY as u64,
                    );
                } else {
                    // Nowhere to cry it, or nobody to: not this time.
                    law.criers.cried.push((day, slot));
                }
            }
            law.criers.tend(&folk, now, fair, &mut events);
            if let Some((who, at)) = law.criers.rang {
                law.noise.write(engine_world::NoiseEvent {
                    position: at + DVec3::Y * 1.8,
                    radius: crate::crier::BELL_M,
                    source: Some(who),
                });
            }
            for (who, at, line) in std::mem::take(&mut law.criers.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, line, words) in std::mem::take(&mut law.criers.words) {
                law.barks.detail(who, line, words);
            }
            for (who, name) in std::mem::take(&mut law.criers.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.criers.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::crier::calm(i.7.as_deref_mut());
                }
            }
        }
        // Water from the well, morning and evening.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let part = crate::fetch::window(hour);
            let folk: Vec<crate::fetch::Homebody> =
                if part.is_none() && law.fetching.fetches.is_empty() {
                    Vec::new()
                } else {
                    residents
                        .iter()
                        .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                        .map(|i| {
                            let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                            let calm = !i.8
                                && i.10.is_none()
                                && i.2.alarm.is_none()
                                && i.2.hue.is_none()
                                && i.2.fright.is_none()
                                && i.2.at_body.is_none()
                                && i.2.mourning.is_none()
                                && i.2.chat.is_none()
                                && law.plays.of(i.0).is_none()
                                && law.dances.of(i.0).is_none()
                                && !law.taverns.busy(i.0)
                                && !law.ferries.busy(i.0)
                                && !law.boats.busy(i.0)
                                && !law.stocks.busy(i.0)
                                && !law.hurt.busy(i.0)
                                && !law.funerals.busy(i.0)
                                && !law.weddings.busy(i.0)
                                && !law.laundry.busy(i.0)
                                && !law.criers.busy(i.0)
                                && !law.farming.busy(i.0)
                                && !law.busking.busy(i.0)
                                && !law.cutpurses.busy(i.0);
                            let home = i.1.home.clone();
                            let at_home = calm
                                && !home.is_empty()
                                && i.1.block_for(hour, day, wd).is_some_and(|b| {
                                    let b = &i.1.schedule.blocks[b];
                                    b.room == home && b.activity != Activity::Sleep
                                });
                            let house =
                                i.1.groups
                                    .iter()
                                    .find(|g| g.starts_with("household."))
                                    .cloned()
                                    .or_else(|| (!home.is_empty()).then(|| format!("home:{home}")))
                                    .unwrap_or_default();
                            crate::fetch::Homebody {
                                who: i.0,
                                pos: i.3.translation,
                                house,
                                home,
                                homemaker: i.1.groups.iter().any(|g| g == "trade.homemaker"),
                                child: i.1.groups.iter().any(|g| g == "trade.child"),
                                at_home,
                                calm,
                            }
                        })
                        .collect()
                };
            let due = law.fetching.due(&folk, day, hour, !raining);
            if let Some(part) = part {
                let ground = &w.ground;
                for (house, who) in due {
                    let Some(home) = folk.iter().find(|f| f.who == who).map(|f| f.home.clone())
                    else {
                        continue;
                    };
                    let door = indoors.and_then(|i| {
                        i.portals_of(&home)
                            .find(|p| p.portal.front.is_empty() || p.portal.back.is_empty())
                            .map(|p| {
                                let n = p.normal.as_dvec3();
                                let out = if p.portal.back == home { n } else { -n };
                                let out = out.with_y(0.0).normalize_or_zero();
                                let c = DVec3::new(p.center.x, 0.0, p.center.z) + out * 1.0;
                                (DVec3::new(c.x, ground.height(c).unwrap_or(0.0), c.z), out)
                            })
                    });
                    let Some((door, out)) = door else {
                        law.fetching.pass(&house, day, part);
                        continue;
                    };
                    let well = wells
                        .iter()
                        .filter(|p| flat_dist(**p, door) < crate::fetch::WATER_M)
                        .min_by(|a, b| flat_dist(**a, door).total_cmp(&flat_dist(**b, door)))
                        .map(|p| crate::fetch::Source::Well(*p));
                    let source = well.or_else(|| {
                        law.waterside
                            .edges()
                            .filter(|e| flat_dist(e.at, door) < crate::fetch::WATER_M)
                            .min_by(|a, b| flat_dist(a.at, door).total_cmp(&flat_dist(b.at, door)))
                            .map(|e| crate::fetch::Source::Edge(e.at, e.out.as_dvec3()))
                    });
                    match source {
                        Some(src) => law
                            .fetching
                            .begin(&house, who, src, door, out, day, part, now),
                        None => law.fetching.pass(&house, day, part),
                    }
                }
            }
            law.fetching.tend(&folk, now, !raining, &mut events);
            for (who, at, line) in std::mem::take(&mut law.fetching.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, name) in std::mem::take(&mut law.fetching.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.fetching.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::fetch::calm(i.7.as_deref_mut());
                }
            }
        }
        // Goods: the barge unloaded at the quay, porters to the doorsteps.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let sites: Vec<crate::haul::Site> = infos
                .iter()
                .filter_map(|s| {
                    let kind = crate::haul::SiteKind::of(&s.spot.kind)?;
                    Some(crate::haul::Site {
                        spot: s.entity,
                        kind,
                        owner: s.spot.owner.clone(),
                        at: s.at,
                        facing: s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z),
                        goods: crate::haul::Goods::from_name(&s.spot.action),
                    })
                })
                .collect();
            if !sites.is_empty() || !law.haul.piles.is_empty() {
                law.haul.sites(&sites);
                let crews: Vec<String> = sites
                    .iter()
                    .filter(|s| s.kind != crate::haul::SiteKind::Doorstep)
                    .map(|s| s.owner.clone())
                    .collect();
                let hands: Vec<crate::haul::Hand> = residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .filter(|i| {
                        crews
                            .iter()
                            .any(|c| *c == i.1.id || i.1.groups.iter().any(|g| g == c))
                    })
                    .map(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let calm = !i.8
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && i.2.chat.is_none()
                            && law.plays.of(i.0).is_none()
                            && law.dances.of(i.0).is_none()
                            && !law.taverns.busy(i.0)
                            && !law.ferries.busy(i.0)
                            && !law.boats.busy(i.0)
                            && !law.stocks.busy(i.0)
                            && !law.hurt.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.laundry.busy(i.0)
                            && !law.criers.busy(i.0)
                            && !law.farming.busy(i.0)
                            && !law.fetching.busy(i.0)
                            && !law.busking.busy(i.0)
                            && !law.cutpurses.busy(i.0);
                        let at_work = !raining
                            && i.1
                                .block_for(hour, day, wd)
                                .is_some_and(|b| i.1.schedule.blocks[b].activity == Activity::Work);
                        crate::haul::Hand {
                            who: i.0,
                            pos: i.3.translation,
                            id: i.1.id.clone(),
                            groups: i.1.groups.clone(),
                            at_work,
                            calm,
                        }
                    })
                    .collect();
                let working_day = clock.weekday(7) != crate::trades::REST_DAY as u64;
                law.haul
                    .tend(&hands, day, hour, working_day, now, &mut events);
                law.haul.show(&mut commands);
                for (who, at, line) in std::mem::take(&mut law.haul.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.haul.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.haul.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::haul::calm(i.7.as_deref_mut());
                    }
                }
            }
        }
        // The lamps: lit at dusk, put out at dawn, by the lamplighter's rounds.
        {
            let hour = clock.hour();
            let sites: Vec<crate::lamp::LampSite> = infos
                .iter()
                .filter(|s| s.spot.kind == engine_world::SpotKind::Other("lamp".into()))
                .map(|s| crate::lamp::LampSite {
                    spot: s.entity,
                    at: s.at,
                    facing: s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z),
                    post: s.spot.action == "post",
                })
                .collect();
            if !sites.is_empty() || !law.lamps.lamps.is_empty() {
                law.lamps.sites(&sites, hour);
                let lighters: Vec<crate::lamp::Lighter> = residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .filter(|i| i.1.groups.iter().any(|g| g == "trade.lamplighter"))
                    .map(|i| crate::lamp::Lighter {
                        who: i.0,
                        pos: i.3.translation,
                        calm: !i.8
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && i.2.chat.is_none()
                            && law.plays.of(i.0).is_none()
                            && law.dances.of(i.0).is_none()
                            && !law.taverns.busy(i.0)
                            && !law.ferries.busy(i.0)
                            && !law.boats.busy(i.0)
                            && !law.stocks.busy(i.0)
                            && !law.hurt.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.laundry.busy(i.0)
                            && !law.criers.busy(i.0)
                            && !law.farming.busy(i.0)
                            && !law.fetching.busy(i.0)
                            && !law.haul.busy(i.0)
                            && !law.busking.busy(i.0)
                            && !law.cutpurses.busy(i.0)
                            && !law.hawkers.busy(i.0)
                            && !law.chores.busy(i.0)
                            && !law.limewash.busy(i.0)
                            && !law.cookouts.busy(i.0)
                            && !law.daybench.busy(i.0)
                            && !law.alms.busy(i.0)
                            && !law.cold.busy(i.0)
                            && !law.snow.busy(i.0)
                            && !law.service.busy(i.0)
                            && !law.raising.busy(i.0)
                            && !law.storm.busy(i.0)
                            && !law.catch.busy(i.0),
                    })
                    .collect();
                law.lamps.tend(&lighters, hour, now, &mut events);
                law.lamps.show(&mut commands);
                for (who, name) in std::mem::take(&mut law.lamps.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.lamps.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::lamp::calm(i.7.as_deref_mut());
                    }
                }
            }
        }
        // Street hawkers: the milk in the morning, hot pies at dinner and supper, cried at
        // the stops round the town; those at home come out to buy.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let stops: Vec<crate::hawker::Stop> = infos
                .iter()
                .filter(
                    |s| matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::hawker::STOP_KIND),
                )
                .map(|s| crate::hawker::Stop {
                    spot: s.entity,
                    at: s.at,
                    facing: s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z),
                })
                .collect();
            let idle = law.hawkers.rounds.is_empty() && law.hawkers.buyers.is_empty();
            if !stops.is_empty() || !idle {
                macro_rules! free_of {
                    ($i:expr) => {{
                        let i = &$i;
                        !i.8 && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && i.2.chat.is_none()
                            && law.plays.of(i.0).is_none()
                            && law.dances.of(i.0).is_none()
                            && !law.taverns.busy(i.0)
                            && !law.ferries.busy(i.0)
                            && !law.boats.busy(i.0)
                            && !law.stocks.busy(i.0)
                            && !law.hurt.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.laundry.busy(i.0)
                            && !law.criers.busy(i.0)
                            && !law.farming.busy(i.0)
                            && !law.fetching.busy(i.0)
                            && !law.haul.busy(i.0)
                            && !law.lamps.busy(i.0)
                            && !law.busking.busy(i.0)
                            && !law.cutpurses.busy(i.0)
                            && !law.chores.busy(i.0)
                            && !law.limewash.busy(i.0)
                            && !law.cookouts.busy(i.0)
                            && !law.daybench.busy(i.0)
                            && !law.alms.busy(i.0)
                            && !law.cold.busy(i.0)
                            && !law.snow.busy(i.0)
                            && !law.service.busy(i.0)
                            && !law.raising.busy(i.0)
                            && !law.storm.busy(i.0)
                            && !law.catch.busy(i.0)
                            && !law.evenings.busy(i.0)
                            && !law.showers.busy(i.0)
                            && !law.shops.busy(i.0)
                            && !law.crafts.busy(i.0)
                    }};
                }
                let hawkers: Vec<crate::hawker::Hawker> = residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .filter(|i| i.1.groups.iter().any(|g| g == crate::hawker::GROUP))
                    .filter_map(|i| {
                        let ware = i.1.groups.iter().find_map(|g| {
                            g.strip_prefix("hawker.")
                                .and_then(crate::hawker::Ware::from_name)
                        })?;
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let asleep = i
                            .1
                            .block_for(hour, day, wd)
                            .is_some_and(|b| i.1.schedule.blocks[b].activity == Activity::Sleep);
                        Some(crate::hawker::Hawker {
                            who: i.0,
                            pos: i.3.translation,
                            id: i.1.id.clone(),
                            ware,
                            calm: free_of!(i) && !asleep,
                        })
                    })
                    .collect();
                let customers: Vec<crate::hawker::Customer> = if hawkers.is_empty() && idle {
                    Vec::new()
                } else {
                    residents
                        .iter()
                        .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                        .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                        .map(|i| {
                            let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                            let block =
                                i.1.block_for(hour, day, wd)
                                    .map(|b| &i.1.schedule.blocks[b]);
                            let at_home = block.is_some_and(|b| {
                                b.activity != Activity::Sleep
                                    && (b.room == i.1.home
                                        || matches!(
                                            b.activity,
                                            Activity::Eat | Activity::Wander | Activity::Play
                                        ))
                            });
                            crate::hawker::Customer {
                                who: i.0,
                                pos: i.3.translation,
                                house: i.1.home.clone(),
                                free: at_home && free_of!(i),
                                child: crate::play::child(i.1),
                            }
                        })
                        .collect()
                };
                let fair = !raining;
                let working_day = clock.weekday(7) != crate::trades::REST_DAY as u64;
                law.hawkers.tend(
                    &hawkers,
                    &customers,
                    &stops,
                    day,
                    hour,
                    working_day,
                    fair,
                    now,
                    &mut events,
                );
                for (who, at, line) in std::mem::take(&mut law.hawkers.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.hawkers.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.hawkers.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::hawker::calm(i.7.as_deref_mut());
                    }
                }
            }
        }
        // Shops open onto the street: the shutter let down into a board, the wares laid out,
        // the keeper calling to passers-by; households sending round, passers-by stopping.
        {
            let (hour, day) = (clock.hour(), clock.day());
            macro_rules! free_of {
                ($i:expr) => {{
                    let i = &$i;
                    !i.8 && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && i.2.chat.is_none()
                        && law.plays.of(i.0).is_none()
                        && law.dances.of(i.0).is_none()
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.busking.busy(i.0)
                        && !law.cutpurses.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.chores.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.alms.busy(i.0)
                        && !law.cold.busy(i.0)
                        && !law.snow.busy(i.0)
                        && !law.service.busy(i.0)
                        && !law.raising.busy(i.0)
                        && !law.storm.busy(i.0)
                        && !law.catch.busy(i.0)
                        && !law.evenings.busy(i.0)
                        && !law.showers.busy(i.0)
                }};
            }
            // Those who sell for a living, and their shops (their work rooms).
            let keepers: Vec<crate::shops::Keeper> = residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                .filter(|i| {
                    i.1.groups
                        .iter()
                        .any(|g| g == "trade.merchant" || g == "trade.baker")
                })
                .filter_map(|i| {
                    let room =
                        i.1.schedule
                            .blocks
                            .iter()
                            .find(|b| b.activity == Activity::Work && !b.room.is_empty())?
                            .room
                            .clone();
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let block =
                        i.1.block_for(hour, day, wd)
                            .map(|b| &i.1.schedule.blocks[b]);
                    let at_work =
                        block.is_some_and(|b| b.activity == Activity::Work && b.room == room);
                    let asleep = block.is_some_and(|b| b.activity == Activity::Sleep);
                    Some(crate::shops::Keeper {
                        who: i.0,
                        id: i.1.id.clone(),
                        room,
                        pos: i.3.translation,
                        at_work,
                        calm: free_of!(i) && !asleep,
                    })
                })
                .collect();
            if !keepers.is_empty() {
                // The fronts not known yet, a few a step: the way out of the shop and a side of
                // its door with room for a board (away from a woodpile).
                let rooms: Vec<String> = keepers.iter().map(|k| k.room.clone()).collect();
                let unknown: Vec<String> = law
                    .shops
                    .unknown(&rooms)
                    .take(4)
                    .map(str::to_string)
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                if !unknown.is_empty() {
                    let ground = &w.ground;
                    let water = &w.water;
                    let mut ctx = w.nav.ctx(&w.world, ground, water);
                    let mut open = |p: DVec3| {
                        ctx.walkable(p)
                            && water.sample(p).is_none_or(|w| w.surface_height < p.y - 0.2)
                            && indoors.is_none_or(|i| i.room_at(p).is_none_or(|r| !r.indoor))
                    };
                    for room in unknown {
                        let k = keepers.iter().find(|k| k.room == room);
                        let groups = k
                            .and_then(|k| residents.get(k.who).ok())
                            .map(|i| i.1.groups.clone())
                            .unwrap_or_default();
                        let baker = groups.iter().any(|g| g == "trade.baker");
                        let own = groups.iter().find_map(|g| g.strip_prefix("ware."));
                        let ware = crate::shops::Ware::of(baker, own, &room);
                        let pile = law.chores.yards.get(&room).and_then(|y| y.as_ref()?.pile);
                        let front =
                            way_out(indoors, &infos, ground, &room).and_then(|(door, out)| {
                                let sides = match pile {
                                    Some(p) => [-p, p],
                                    None => [1.0, -1.0],
                                };
                                sides
                                    .into_iter()
                                    .filter(|&s| Some(s) != pile)
                                    .find(|&s| {
                                        crate::shops::Front::needs(door, out, s)
                                            .into_iter()
                                            .all(|p| {
                                                open(p)
                                                    && !infos.iter().any(|i| {
                                                        !matches!(&i.spot.kind, SpotKind::Other(k) if k == crate::chores::DOOR_KIND)
                                                            && flat_dist(i.at, p) < SHOP_SPOT_CLEAR_M
                                                    })
                                            })
                                    })
                                    .map(|side| crate::shops::Front {
                                        room: room.clone(),
                                        door,
                                        out,
                                        side,
                                        ware,
                                    })
                            });
                        law.shops.fronts.insert(room, front);
                    }
                }
            }
            let folk: Vec<crate::shops::Shopper> = if law.shops.shops.is_empty() {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                    .map(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let block =
                            i.1.block_for(hour, day, wd)
                                .map(|b| &i.1.schedule.blocks[b]);
                        let at_home = block.is_some_and(|b| {
                            b.activity != Activity::Sleep
                                && (b.room == i.1.home
                                    || matches!(b.activity, Activity::Eat | Activity::Wander))
                        });
                        let pos = i.3.translation;
                        let out = indoors.is_none_or(|ind| !ind.sheltered(pos));
                        let passing = out
                            && block.is_some_and(|b| {
                                matches!(b.activity, Activity::Wander | Activity::Shop)
                            });
                        crate::shops::Shopper {
                            who: i.0,
                            id: i.1.id.clone(),
                            pos,
                            home: i.1.home.clone(),
                            at_home,
                            passing,
                            free: free_of!(i),
                            child: crate::play::child(i.1),
                        }
                    })
                    .collect()
            };
            let working_day = clock.weekday(7) != crate::trades::REST_DAY as u64;
            law.shops.tend(
                &keepers,
                &folk,
                day,
                hour,
                working_day,
                !raining,
                now,
                &mut events,
            );
            law.shops.show(&mut commands);
            for (who, at, line) in std::mem::take(&mut law.shops.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for (who, name) in std::mem::take(&mut law.shops.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.shops.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::shops::calm(i.7.as_deref_mut());
                }
            }
        }
        // Crafts out of doors: the work carried out before the workshop door, the cooper's
        // casks, the tanner's beam, the nets on their poles, the ropewalk; watchers stopping.
        {
            let (hour, day) = (clock.hour(), clock.day());
            macro_rules! free_of {
                ($i:expr) => {{
                    let i = &$i;
                    !i.8 && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && i.2.chat.is_none()
                        && law.plays.of(i.0).is_none()
                        && law.dances.of(i.0).is_none()
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.busking.busy(i.0)
                        && !law.cutpurses.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.chores.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.alms.busy(i.0)
                        && !law.cold.busy(i.0)
                        && !law.snow.busy(i.0)
                        && !law.service.busy(i.0)
                        && !law.raising.busy(i.0)
                        && !law.storm.busy(i.0)
                        && !law.catch.busy(i.0)
                        && !law.evenings.busy(i.0)
                        && !law.showers.busy(i.0)
                        && !law.shops.busy(i.0)
                }};
            }
            // Those who work a craft (not those who keep a shop), and their workshops.
            let workers: Vec<crate::crafts::Worker> = residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                .filter(|i| {
                    !i.1.groups
                        .iter()
                        .any(|g| g == "trade.merchant" || g == "trade.baker")
                })
                .filter_map(|i| {
                    let craft =
                        i.1.groups
                            .iter()
                            .find_map(|g| g.strip_prefix("craft."))
                            .and_then(crate::crafts::Craft::from_name)?;
                    let room =
                        i.1.schedule
                            .blocks
                            .iter()
                            .find(|b| b.activity == Activity::Work && !b.room.is_empty())?
                            .room
                            .clone();
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let block =
                        i.1.block_for(hour, day, wd)
                            .map(|b| &i.1.schedule.blocks[b]);
                    let at_work =
                        block.is_some_and(|b| b.activity == Activity::Work && b.room == room);
                    Some(crate::crafts::Worker {
                        who: i.0,
                        id: i.1.id.clone(),
                        room,
                        craft,
                        pos: i.3.translation,
                        at_work,
                        calm: free_of!(i),
                    })
                })
                .collect();
            if !workers.is_empty() {
                // The pitches not known yet, a few a step: the way out of the workshop and a
                // side of its door with room before it (and the ropewalk's length).
                let rooms: Vec<String> = workers.iter().map(|k| k.room.clone()).collect();
                let unknown: Vec<String> = law
                    .crafts
                    .unknown(&rooms)
                    .take(4)
                    .map(str::to_string)
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                if !unknown.is_empty() {
                    let ground = &w.ground;
                    let water = &w.water;
                    let mut ctx = w.nav.ctx(&w.world, ground, water);
                    let mut open = |p: DVec3| {
                        ctx.walkable(p)
                            && water.sample(p).is_none_or(|w| w.surface_height < p.y - 0.2)
                            && indoors.is_none_or(|i| i.room_at(p).is_none_or(|r| !r.indoor))
                            && !infos.iter().any(|i| {
                                !matches!(&i.spot.kind, SpotKind::Other(k) if k == crate::chores::DOOR_KIND)
                                    && flat_dist(i.at, p) < CRAFT_SPOT_CLEAR_M
                            })
                    };
                    for room in unknown {
                        let Some(k) = workers.iter().find(|k| k.room == room) else {
                            continue;
                        };
                        let craft = k.craft;
                        let pile = law.chores.yards.get(&room).and_then(|y| y.as_ref()?.pile);
                        // Not where a shop's board stands.
                        let board = law
                            .shops
                            .fronts
                            .get(&room)
                            .and_then(|f| f.as_ref().map(|f| f.side));
                        let pitch =
                            way_out(indoors, &infos, ground, &room).and_then(|(door, out)| {
                                let sides: Vec<f64> = [1.0, -1.0]
                                    .into_iter()
                                    .filter(|&s| Some(s) != pile && Some(s) != board)
                                    .filter(|&s| {
                                        crate::crafts::Pitch::needs(door, out, s)
                                            .into_iter()
                                            .all(&mut open)
                                    })
                                    .collect();
                                let walk_of = |s: f64, open: &mut dyn FnMut(DVec3) -> bool| {
                                    crate::crafts::Pitch::walk_points(door, out, s)
                                        .take_while(|(_, p)| open(*p))
                                        .last()
                                        .map_or(0.0, |(d, _)| d)
                                };
                                let (side, craft, walk) =
                                    if craft == crate::crafts::Craft::Ropemaker {
                                        let best = sides
                                            .iter()
                                            .map(|&s| (s, walk_of(s, &mut open)))
                                            .max_by(|a, b| a.1.total_cmp(&b.1));
                                        match best {
                                            Some((s, d)) if d >= crate::crafts::ROPE_LEAST_M => {
                                                (s, craft, d)
                                            }
                                            Some((s, _)) => (s, crate::crafts::Craft::Joiner, 0.0),
                                            None => return None,
                                        }
                                    } else {
                                        (*sides.first()?, craft, 0.0)
                                    };
                                Some(crate::crafts::Pitch {
                                    room: room.clone(),
                                    door,
                                    out,
                                    side,
                                    craft,
                                    walk,
                                })
                            });
                        law.crafts.pitches.insert(room, pitch);
                    }
                }
            }
            let folk: Vec<crate::crafts::Passer> = if law.crafts.works.is_empty() {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                    .map(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let block =
                            i.1.block_for(hour, day, wd)
                                .map(|b| &i.1.schedule.blocks[b]);
                        let pos = i.3.translation;
                        let out = indoors.is_none_or(|ind| !ind.sheltered(pos));
                        // Out walking, at its own hour for it or between other things.
                        let passing = out
                            && (block.is_some_and(|b| {
                                matches!(b.activity, Activity::Wander | Activity::Shop)
                            }) || matches!(i.2.activity, Activity::Wander | Activity::Shop));
                        crate::crafts::Passer {
                            who: i.0,
                            id: i.1.id.clone(),
                            pos,
                            passing,
                            free: free_of!(i),
                            child: crate::play::child(i.1),
                        }
                    })
                    .collect()
            };
            let working_day = clock.weekday(7) != crate::trades::REST_DAY as u64;
            law.crafts.tend(
                &workers,
                &folk,
                day,
                hour,
                working_day,
                !raining,
                now,
                &mut events,
            );
            law.crafts.show(&mut commands);
            for (who, at, line) in std::mem::take(&mut law.crafts.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for (who, name) in std::mem::take(&mut law.crafts.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.crafts.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::crafts::calm(i.7.as_deref_mut());
                }
            }
        }
        // Chores out of doors: the step swept, the cloth shaken, the firewood split and
        // carried in; neighbours calling across.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let mut out_kids: Vec<Entity> = Vec::new();
            let folk: Vec<crate::chores::Homebody> = residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active) && !i.1.home.is_empty())
                .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                .map(|i| {
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let calm = !i.8
                        && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0);
                    let at_home = i.1.block_for(hour, day, wd).is_some_and(|b| {
                        let b = &i.1.schedule.blocks[b];
                        b.room == i.1.home && b.activity != Activity::Sleep
                    });
                    let child = crate::play::child(i.1);
                    // A child whose time is its own, though out and about: free for the snow.
                    let wandering = child
                        && i.1
                            .block_for(hour, day, wd)
                            .is_some_and(|b| i.1.schedule.blocks[b].activity == Activity::Wander);
                    let rest = i.2.chat.is_none()
                        && law.plays.of(i.0).is_none()
                        && law.dances.of(i.0).is_none()
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.busking.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.alms.busy(i.0)
                        && !law.cold.busy(i.0)
                        && !law.catch.busy(i.0);
                    if calm && rest && wandering {
                        out_kids.push(i.0);
                    }
                    crate::chores::Homebody {
                        who: i.0,
                        id: i.1.id.clone(),
                        pos: i.3.translation,
                        home: i.1.home.clone(),
                        homemaker: i.1.groups.iter().any(|g| g == "trade.homemaker"),
                        child,
                        free: calm
                            && at_home
                            && rest
                            && !law.snow.busy(i.0)
                            && !law.service.busy(i.0)
                            && !law.raising.busy(i.0)
                            && !law.storm.busy(i.0),
                        calm,
                    }
                })
                .collect();
            // The yards not known yet, a few a step: the way out of each home, and room for a
            // woodpile beside the door.
            let unknown: Vec<String> = law
                .chores
                .unknown(&folk)
                .take(4)
                .map(str::to_string)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            if !unknown.is_empty() {
                let ground = &w.ground;
                let water = &w.water;
                let mut ctx = w.nav.ctx(&w.world, ground, water);
                // Somewhere to stand at about its height (the ground, a deck), out of the water
                // and out of doors.
                let mut open = |p: DVec3| {
                    ctx.walkable(p)
                        && water.sample(p).is_none_or(|w| w.surface_height < p.y - 0.2)
                        && indoors.is_none_or(|i| i.room_at(p).is_none_or(|r| !r.indoor))
                };
                for home in unknown {
                    let yard = way_out(indoors, &infos, ground, &home)
                        .filter(|(door, _)| open(*door))
                        .map(|(door, out)| {
                            // The woodpile on the side wash day leaves free first.
                            let pile = [-1.0, 1.0].into_iter().find(|&s| {
                                let [pile, block, stand] = crate::chores::Yard::wood(door, out, s);
                                let along = DVec3::new(-out.z, 0.0, out.x);
                                let half = crate::chores::PILE_LEN_M * 0.5;
                                [
                                    pile + along * half + out * 0.3,
                                    pile - along * half + out * 0.3,
                                    block,
                                    stand,
                                    stand + out * 0.5,
                                ]
                                .into_iter()
                                .all(|q| open(q) && !law.street.near(q, PILE_CLEAR_M))
                            });
                            crate::chores::Yard { door, out, pile }
                        });
                    law.chores.yards.insert(home, yard);
                }
            }
            let working = clock.weekday(7) != crate::trades::REST_DAY as u64;
            law.chores
                .tend(&folk, day, hour, working, !raining, now, &mut events);
            law.chores.show(&mut commands);
            // A snow day: the snow trodden into paths, the fronts swept, the children's snowman
            // and snowball fight.
            if !law.snow.quiet && law.surface.is_some() {
                let yards: Vec<crate::chores::Yard> =
                    law.chores.yards.values().flatten().copied().collect();
                if let Some(l) = law.surface.as_deref() {
                    law.snow.look(l, &yards, now);
                }
                if law.snow.at_work() {
                    let falling = w.weather.as_deref().map_or(0.0, |ws| {
                        if matches!(ws.precipitation_kind, engine_world::PrecipitationKind::Snow) {
                            ws.precipitation_mm_h
                        } else {
                            0.0
                        }
                    });
                    let ground = &w.ground;
                    let water = &w.water;
                    let mut ctx = w.nav.ctx(&w.world, ground, water);
                    let street = &law.street;
                    let open = |p: DVec3| {
                        ctx.walkable(p)
                            && water.sample(p).is_none_or(|w| w.surface_height < p.y - 0.2)
                            && indoors.is_none_or(|i| i.room_at(p).is_none_or(|r| !r.indoor))
                            && !street.near(p, 0.3)
                    };
                    let (snow, chores) = (&mut law.snow, &law.chores);
                    if let Some(layers) = law.surface.as_deref_mut() {
                        // Trodden: everyone out of doors.
                        let mut out = Vec::new();
                        for i in residents.iter() {
                            let p = i.3.translation;
                            if i.2.dead
                                || indoors.is_some_and(|d| d.room_at(p).is_some_and(|r| r.indoor))
                            {
                                continue;
                            }
                            out.push(i.0);
                            snow.tread(layers, i.0, p);
                        }
                        snow.keep_treading(&out);
                        snow.out_kids = std::mem::take(&mut out_kids);
                        snow.tend(
                            &folk,
                            &chores.yards,
                            layers,
                            falling,
                            open,
                            day,
                            hour,
                            now,
                            &mut events,
                        );
                    }
                }
                law.snow.show(&mut commands);
                for (who, at, line) in std::mem::take(&mut law.snow.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.snow.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.snow.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::snow::calm(i.7.as_deref_mut());
                    }
                }
            }
            for (who, at, line) in std::mem::take(&mut law.chores.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, name) in std::mem::take(&mut law.chores.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.chores.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::chores::calm(i.7.as_deref_mut());
                }
            }
            // Church on the day of rest: the bell, the pews, the service, talk outside.
            if !law.service.quiet
                && let Some(ind) = indoors
            {
                let altars: Vec<crate::service::Altar> = infos
                    .iter()
                    .filter(|a| a.spot.kind == SpotKind::Altar && crate::law::sanctuary(&a.room))
                    .map(|a| crate::service::Altar {
                        room: a.room.clone(),
                        at: a.at,
                        facing: a.facing,
                        chairs: infos
                            .iter()
                            .filter(|c| c.room == a.room && c.spot.kind == SpotKind::Chair)
                            .map(|c| (c.at, c.facing))
                            .collect(),
                        door: way_out(indoors, &infos, &w.ground, &a.room),
                    })
                    .collect();
                let rest_day = clock.weekday(7) == crate::trades::REST_DAY as u64;
                if !altars.is_empty() || !law.service.runs.is_empty() {
                    let ground = &w.ground;
                    let water = &w.water;
                    let mut ctx = w.nav.ctx(&w.world, ground, water);
                    let mut open = |p: DVec3| {
                        ctx.walkable(p)
                            && water.sample(p).is_none_or(|w| w.surface_height < p.y - 0.2)
                    };
                    law.service.know(&altars, ind, &mut open);
                    if rest_day || !law.service.runs.is_empty() {
                        let bell = crate::service::BELL_H;
                        let attendees: Vec<crate::service::Attendee> = residents
                            .iter()
                            .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                            .map(|i| {
                                let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                                let worship = [hour, hour + bell].into_iter().find_map(|h| {
                                    let b = i.1.block_for(h, day, wd)?;
                                    let b = &i.1.schedule.blocks[b];
                                    (b.activity == Activity::Worship)
                                        .then_some((f64::from(b.from), f64::from(b.to)))
                                });
                                crate::service::Attendee {
                                    who: i.0,
                                    pos: i.3.translation,
                                    home: i.1.home.clone(),
                                    priest: i.1.groups.iter().any(|g| g == "trade.priest"),
                                    worship,
                                    calm: !i.8
                                        && i.10.is_none()
                                        && i.2.alarm.is_none()
                                        && i.2.hue.is_none()
                                        && i.2.fright.is_none()
                                        && i.2.at_body.is_none()
                                        && i.2.mourning.is_none()
                                        && i.2.chat.is_none()
                                        && !law.stocks.busy(i.0)
                                        && !law.hurt.busy(i.0)
                                        && !law.funerals.busy(i.0)
                                        && !law.weddings.busy(i.0),
                                }
                            })
                            .collect();
                        law.service.tend(
                            &attendees,
                            &mut open,
                            rest_day,
                            day,
                            hour,
                            now,
                            &mut events,
                        );
                    }
                }
                law.service.show(&mut commands);
                for (who, at, line) in std::mem::take(&mut law.service.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.service.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.service.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::service::calm(i.7.as_deref_mut());
                    }
                }
            }
            // A frame raised on a building plot: the neighbours carry the timbers, heave the
            // bents up and top it out.
            {
                let plots: Vec<crate::raising::Plot> = infos
                    .iter()
                    .filter(|s| {
                        matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::raising::PLOT_KIND)
                    })
                    .map(|s| crate::raising::Plot {
                        at: s.at,
                        fwd: s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z),
                        owner: s.spot.owner.clone(),
                    })
                    .collect();
                if !plots.is_empty() || !law.raising.frames.is_empty() {
                    law.raising.know(&plots, &mut commands);
                }
                if !law.raising.quiet
                    && (!law.raising.runs.is_empty()
                        || law.raising.frames.iter().any(|f| f.finished.is_none()))
                {
                    let homes: std::collections::HashMap<String, DVec3> = law
                        .chores
                        .yards
                        .iter()
                        .filter_map(|(h, y)| y.map(|y| (h.clone(), y.door)))
                        .collect();
                    let hands: Vec<crate::raising::Hand> = residents
                        .iter()
                        .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                        .map(|i| {
                            let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                            let doing =
                                i.1.block_for(hour, day, wd)
                                    .map(|b| i.1.schedule.blocks[b].activity);
                            let home = folk.iter().find(|f| f.who == i.0);
                            let elsewhere = i.2.chat.is_some()
                                || law.plays.of(i.0).is_some()
                                || law.dances.of(i.0).is_some()
                                || law.taverns.busy(i.0)
                                || law.ferries.busy(i.0)
                                || law.boats.busy(i.0)
                                || law.laundry.busy(i.0)
                                || law.criers.busy(i.0)
                                || law.farming.busy(i.0)
                                || law.fetching.busy(i.0)
                                || law.haul.busy(i.0)
                                || law.lamps.busy(i.0)
                                || law.busking.busy(i.0)
                                || law.hawkers.busy(i.0)
                                || law.chores.busy(i.0)
                                || law.limewash.busy(i.0)
                                || law.cookouts.busy(i.0)
                                || law.daybench.busy(i.0)
                                || law.alms.busy(i.0)
                                || law.cold.busy(i.0)
                                || law.catch.busy(i.0)
                                || law.snow.busy(i.0)
                                || law.service.busy(i.0);
                            let mine = law.raising.busy(i.0);
                            crate::raising::Hand {
                                who: i.0,
                                pos: i.3.translation,
                                home: i.1.home.clone(),
                                child: home.is_some_and(|h| h.child),
                                master: i.1.groups.iter().any(|g| {
                                    matches!(
                                        g.as_str(),
                                        "trade.joiner"
                                            | "trade.carpenter"
                                            | "trade.boatwright"
                                            | "trade.wheelwright"
                                            | "trade.cooper"
                                    )
                                }),
                                kept: !mine
                                    && (elsewhere
                                        || matches!(
                                            doing,
                                            Some(
                                                Activity::Sleep
                                                    | Activity::Guard
                                                    | Activity::Worship
                                            )
                                        )
                                        || i.1.groups.iter().any(|g| g == "trade.priest")),
                                free: home.is_some_and(|h| h.free),
                                far: i.8,
                                calm: i.10.is_none()
                                    && i.2.alarm.is_none()
                                    && i.2.hue.is_none()
                                    && i.2.fright.is_none()
                                    && i.2.at_body.is_none()
                                    && i.2.mourning.is_none()
                                    && !law.stocks.busy(i.0)
                                    && !law.hurt.busy(i.0)
                                    && !law.funerals.busy(i.0)
                                    && !law.weddings.busy(i.0),
                            }
                        })
                        .collect();
                    let working = clock.weekday(7) != crate::trades::REST_DAY as u64;
                    law.raising.tend(
                        &hands,
                        &homes,
                        working,
                        !raining,
                        day,
                        hour,
                        now,
                        &mut events,
                    );
                }
                law.raising.show(&mut commands);
                for (who, at, line) in std::mem::take(&mut law.raising.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.raising.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.raising.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::raising::calm(i.7.as_deref_mut());
                    }
                }
            }
            // A storm brewing: the woodpiles sheeted, the children called in, the stalls'
            // goods covered, a few at their doors looking at the sky; the sheets off after.
            if !law.storm.quiet
                && (law.storm.brewing
                    || !law.storm.tasks.is_empty()
                    || law.storm.over_at.is_some()
                    || !law.storm.piles.is_empty()
                    || !law.storm.stalls.is_empty())
            {
                let storm_folk: Vec<crate::storm::Folk> = residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active) && !i.1.home.is_empty())
                    .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                    .map(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let doing =
                            i.1.block_for(hour, day, wd)
                                .map(|b| i.1.schedule.blocks[b].activity);
                        let home = folk.iter().find(|f| f.who == i.0);
                        let elsewhere = i.2.chat.is_some()
                            || law.taverns.busy(i.0)
                            || law.ferries.busy(i.0)
                            || law.boats.busy(i.0)
                            || law.criers.busy(i.0)
                            || law.farming.busy(i.0)
                            || law.fetching.busy(i.0)
                            || law.haul.busy(i.0)
                            || law.lamps.busy(i.0)
                            || law.busking.busy(i.0)
                            || law.hawkers.busy(i.0)
                            || law.chores.busy(i.0)
                            || law.limewash.busy(i.0)
                            || law.cookouts.busy(i.0)
                            || law.daybench.busy(i.0)
                            || law.alms.busy(i.0)
                            || law.cold.busy(i.0)
                            || law.catch.busy(i.0)
                            || law.snow.busy(i.0)
                            || law.service.busy(i.0)
                            || law.raising.busy(i.0);
                        let mine = law.storm.busy(i.0);
                        let pos = i.3.translation;
                        crate::storm::Folk {
                            who: i.0,
                            pos,
                            home: i.1.home.clone(),
                            homemaker: home.is_some_and(|h| h.homemaker),
                            child: home.is_some_and(|h| h.child),
                            out: indoors.is_none_or(|ind| !ind.sheltered(pos)),
                            kept: !mine
                                && (elsewhere
                                    || matches!(
                                        doing,
                                        Some(Activity::Sleep | Activity::Guard | Activity::Worship)
                                    )
                                    || i.1.groups.iter().any(|g| g == "trade.priest")),
                            calm: i.10.is_none()
                                && i.2.alarm.is_none()
                                && i.2.hue.is_none()
                                && i.2.fright.is_none()
                                && i.2.at_body.is_none()
                                && i.2.mourning.is_none()
                                && !law.stocks.busy(i.0)
                                && !law.hurt.busy(i.0)
                                && !law.funerals.busy(i.0)
                                && !law.weddings.busy(i.0),
                            far: i.8,
                        }
                    })
                    .collect();
                let stalls: Vec<crate::storm::Stall> = infos
                    .iter()
                    .filter(|s| {
                        s.spot.kind == SpotKind::Stall
                            && s.room.starts_with(crate::trades::MARKET_ROOM)
                    })
                    .filter_map(|s| {
                        let keeper = s.taken_by?;
                        let k = storm_folk.iter().find(|f| f.who == keeper)?;
                        (k.pos.distance(s.at) < 2.0).then(|| crate::storm::Stall {
                            keeper,
                            at: s.at,
                            facing: s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z),
                        })
                    })
                    .collect();
                let piles_out = !law.chores.quiet;
                law.storm.tend(
                    &storm_folk,
                    &law.chores.yards,
                    piles_out,
                    &stalls,
                    !rain_now,
                    hour,
                    now,
                    &mut events,
                );
                law.storm.show(&mut commands);
                for (who, at, line) in std::mem::take(&mut law.storm.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.storm.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.storm.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::storm::calm(i.7.as_deref_mut());
                    }
                }
            }
            // Limewashing the house front now and then: the wall's stretch on the door's
            // other side from the woodpile, not where a shop's board or a craft stands.
            let walls: Vec<String> = law
                .limewash
                .unknown(&folk)
                .filter(|h| law.chores.yards.contains_key(*h))
                .take(4)
                .map(str::to_string)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            if !walls.is_empty() {
                let ground = &w.ground;
                let water = &w.water;
                let mut ctx = w.nav.ctx(&w.world, ground, water);
                let mut open = |p: DVec3| {
                    ctx.walkable(p)
                        && water.sample(p).is_none_or(|w| w.surface_height < p.y - 0.2)
                        && indoors.is_none_or(|i| i.room_at(p).is_none_or(|r| !r.indoor))
                        && !infos.iter().any(|i| {
                            !matches!(&i.spot.kind, SpotKind::Other(k) if k == crate::chores::DOOR_KIND)
                                && flat_dist(i.at, p) < CRAFT_SPOT_CLEAR_M
                        })
                };
                for home in walls {
                    let yard = law.chores.yards.get(&home).cloned().flatten();
                    let board = law
                        .shops
                        .fronts
                        .get(&home)
                        .and_then(|f| f.as_ref().map(|f| f.side));
                    let pitch = law
                        .crafts
                        .pitches
                        .get(&home)
                        .and_then(|p| p.as_ref().map(|p| p.side));
                    // The wall's run on a side: as far as the house's room goes behind it
                    // (the whole stretch where the room is not known there).
                    let run = |door: DVec3, out: DVec3, s: f64| {
                        let mut inside = crate::limewash::Wall::wall_points(door, out, s)
                            .map(|(a, p)| {
                                let home_at = indoors.and_then(|i| i.room_at(p + DVec3::Y));
                                (a, home_at.is_some_and(|r| r.name == home))
                            })
                            .peekable();
                        if inside.peek().is_none_or(|(_, by_home)| !by_home) {
                            return crate::limewash::WASH_W_M;
                        }
                        // The room stops a wall's thickness short of the corner.
                        inside
                            .take_while(|(_, by_home)| *by_home)
                            .last()
                            .map_or(0.0, |(a, _)| {
                                (a + crate::limewash::WALL_THICK_M).min(crate::limewash::WASH_W_M)
                            })
                    };
                    let wall = yard.and_then(|y| {
                        [-1.0, 1.0]
                            .into_iter()
                            .filter(|&s| Some(s) != y.pile && Some(s) != board && Some(s) != pitch)
                            .map(|s| (s, run(y.door, y.out, s)))
                            .find(|&(s, len)| {
                                len >= crate::limewash::WASH_LEAST_M
                                    && crate::limewash::Wall::needs(y.door, y.out, s, len)
                                        .into_iter()
                                        .all(&mut open)
                            })
                            .map(|(side, len)| crate::limewash::Wall {
                                home: home.clone(),
                                door: y.door,
                                out: y.out,
                                side,
                                len,
                            })
                    });
                    law.limewash.walls.insert(home, wall);
                }
            }
            let washers: Vec<crate::chores::Homebody> = folk
                .iter()
                .cloned()
                .map(|mut f| {
                    f.free = f.free && !law.chores.busy(f.who) && !law.evenings.busy(f.who);
                    f
                })
                .collect();
            law.limewash
                .tend(&washers, day, hour, fine, now, &mut events);
            law.limewash.show(&mut commands);
            for (who, at, line) in std::mem::take(&mut law.limewash.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for (who, name) in std::mem::take(&mut law.limewash.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.limewash.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::limewash::calm(i.7.as_deref_mut());
                }
            }
            // Suppers cooked out of doors at the households' cook stands.
            let cooks: Vec<crate::chores::Homebody> = washers
                .iter()
                .cloned()
                .map(|mut f| {
                    f.free = f.free && !law.limewash.busy(f.who);
                    f
                })
                .collect();
            // (The grid bound only when a supper table is looked for a place for.)
            let mut clear = |q: DVec3| w.nav.ctx(&w.world, &w.ground, &w.water).walkable(q);
            law.cookouts.tend(
                &cooks,
                &law.street,
                day,
                hour,
                fine,
                now,
                &mut clear,
                &mut events,
            );
            for (who, at, line) in std::mem::take(&mut law.cookouts.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for (who, name) in std::mem::take(&mut law.cookouts.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.cookouts.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::street::calm(i.7.as_deref_mut());
                }
            }
            law.cookouts.show(&mut commands, &|e| {
                residents
                    .get(e)
                    .ok()
                    .and_then(|i| i.7.map(|a| a.get("tankard_in_hand")))
                    .unwrap_or(0.0)
                    > 0.5
            });
        }
        // Fine evenings out of doors: sat by the door, a neighbour over, the children out to
        // play until they are called in.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let folk: Vec<crate::evening::Homefolk> = residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active) && !i.1.home.is_empty())
                .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                .map(|i| {
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let calm = !i.8
                        && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0);
                    // Its free hours at home (not its meal, not its bed), or an evening at the
                    // inn given up for one at home.
                    let about = i.1.block_for(hour, day, wd).is_some_and(|b| {
                        let b = &i.1.schedule.blocks[b];
                        (b.room == i.1.home && b.activity == Activity::Wander)
                            || (b.activity == Activity::Inn
                                && law.evenings.stays_home(&i.1.id, day))
                    });
                    let idle = calm
                        && about
                        && law.dances.of(i.0).is_none()
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.busking.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.chores.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.alms.busy(i.0)
                        && !law.cold.busy(i.0)
                        && !law.snow.busy(i.0)
                        && !law.service.busy(i.0)
                        && !law.raising.busy(i.0)
                        && !law.storm.busy(i.0)
                        && !law.catch.busy(i.0)
                        && !law.showers.busy(i.0)
                        && !law.shops.busy(i.0)
                        && !law.crafts.busy(i.0);
                    crate::evening::Homefolk {
                        who: i.0,
                        pos: i.3.translation,
                        home: i.1.home.clone(),
                        child: crate::play::child(i.1),
                        idle,
                        calm,
                        playing: law.plays.of(i.0).is_some(),
                    }
                })
                .collect();
            if law.evenings.benches_from != law.street.version {
                law.evenings.benches = law.street.bench_seats();
                law.evenings.benches_from = law.street.version;
            }
            law.evenings
                .tend(&folk, &law.chores.yards, day, hour, fine, now, &mut events);
            law.evenings.show(&mut commands);
            // (Said without a noise: a neighbour's talk or a mother calling her children in
            // sends nobody to see what it was.)
            for (who, at, line) in std::mem::take(&mut law.evenings.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for (who, name) in std::mem::take(&mut law.evenings.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.evenings.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::evening::calm(i.7.as_deref_mut());
                }
            }
        }
        // The old folk out on a bench by day: talking over the old days, watching the street.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let mut folk: Vec<crate::daybench::Oldfolk> = Vec::new();
            let mut passers: Vec<crate::daybench::Passer> = Vec::new();
            for i in residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
            {
                let pos = i.3.translation;
                let elder = !i.1.home.is_empty()
                    && i.1.groups.iter().any(|g| g == "trade.elder")
                    && !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP);
                if !elder {
                    if indoors.is_none_or(|ind| !ind.sheltered(pos)) {
                        passers.push(crate::daybench::Passer {
                            who: i.0,
                            id: i.1.id.clone(),
                            pos,
                        });
                    }
                    continue;
                }
                let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                let calm = !i.8
                    && i.10.is_none()
                    && i.2.alarm.is_none()
                    && i.2.hue.is_none()
                    && i.2.fright.is_none()
                    && i.2.at_body.is_none()
                    && i.2.mourning.is_none()
                    && !law.stocks.busy(i.0)
                    && !law.hurt.busy(i.0)
                    && !law.funerals.busy(i.0)
                    && !law.weddings.busy(i.0);
                // Its free hours: at home by the fire, or about (not at the market, the inn).
                let free_hours = i.1.block_for(hour, day, wd).is_some_and(|b| {
                    let b = &i.1.schedule.blocks[b];
                    matches!(b.activity, Activity::Shelter | Activity::Wander)
                        && (b.room == i.1.home || b.room.is_empty())
                });
                let idle = calm
                    && free_hours
                    && i.2.chat.is_none()
                    && law.plays.of(i.0).is_none()
                    && law.dances.of(i.0).is_none()
                    && !law.taverns.busy(i.0)
                    && !law.ferries.busy(i.0)
                    && !law.boats.busy(i.0)
                    && !law.laundry.busy(i.0)
                    && !law.criers.busy(i.0)
                    && !law.farming.busy(i.0)
                    && !law.fetching.busy(i.0)
                    && !law.haul.busy(i.0)
                    && !law.lamps.busy(i.0)
                    && !law.busking.busy(i.0)
                    && !law.hawkers.busy(i.0)
                    && !law.chores.busy(i.0)
                    && !law.limewash.busy(i.0)
                    && !law.cookouts.busy(i.0)
                    && !law.evenings.busy(i.0)
                    && !law.cold.busy(i.0)
                    && !law.snow.busy(i.0)
                    && !law.service.busy(i.0)
                    && !law.raising.busy(i.0)
                    && !law.storm.busy(i.0)
                    && !law.catch.busy(i.0)
                    && !law.showers.busy(i.0)
                    && !law.shops.busy(i.0)
                    && !law.crafts.busy(i.0);
                folk.push(crate::daybench::Oldfolk {
                    who: i.0,
                    id: i.1.id.clone(),
                    pos,
                    home: i.1.home.clone(),
                    idle,
                    calm,
                });
            }
            law.daybench.tend(
                &folk,
                &passers,
                &law.street,
                day,
                hour,
                fine,
                now,
                &mut events,
            );
            for (who, at, line) in std::mem::take(&mut law.daybench.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for e in law.daybench.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::daybench::calm(i.7.as_deref_mut());
                }
            }
        }
        // The beggar at the church door: sat by it asking alms, and those who give.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let pitches: Vec<crate::alms::Pitch> = infos
                .iter()
                .filter(
                    |s| matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::alms::PITCH_KIND),
                )
                .map(|s| crate::alms::Pitch {
                    at: s.at,
                    face: s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z),
                    owner: (!s.spot.owner.is_empty()).then(|| s.spot.owner.clone()),
                })
                .collect();
            if !pitches.is_empty() || !law.alms.beggars.is_empty() {
                let mut folk: Vec<crate::alms::Asker> = Vec::new();
                let mut passers: Vec<crate::alms::Passer> = Vec::new();
                for i in residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                {
                    let pos = i.3.translation;
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let calm = !i.8
                        && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0);
                    let free = calm
                        && i.2.chat.is_none()
                        && law.plays.of(i.0).is_none()
                        && law.dances.of(i.0).is_none()
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.busking.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.chores.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.evenings.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.cold.busy(i.0)
                        && !law.showers.busy(i.0)
                        && !law.shops.busy(i.0)
                        && !law.crafts.busy(i.0)
                        && !law.cutpurses.busy(i.0);
                    // Walking in to church may stop at the door to give on the way.
                    let unbusy = free;
                    let free = unbusy && !law.service.busy(i.0);
                    if i.1.groups.iter().any(|g| g == crate::alms::GROUP) {
                        // Its own hours: awake, about the porch.
                        let about = i
                            .1
                            .block_for(hour, day, wd)
                            .is_some_and(|b| i.1.schedule.blocks[b].activity == Activity::Wander);
                        folk.push(crate::alms::Asker {
                            who: i.0,
                            id: i.1.id.clone(),
                            pos,
                            free: free && about,
                            calm,
                        });
                        continue;
                    }
                    if indoors.is_some_and(|ind| ind.sheltered(pos)) {
                        continue;
                    }
                    // On its way somewhere on its day's business (not running from anything).
                    let passing = unbusy
                        && !i.1.groups.iter().any(|g| g == "trade.priest")
                        && i.2.phase == Phase::Going
                        && !i.2.run
                        && matches!(
                            i.2.activity,
                            Activity::Wander
                                | Activity::Work
                                | Activity::Inn
                                | Activity::Worship
                                | Activity::Shop
                                | Activity::Eat
                                | Activity::Service
                        );
                    passers.push(crate::alms::Passer {
                        who: i.0,
                        id: i.1.id.clone(),
                        pos,
                        passing: passing || law.alms.busy(i.0),
                        child: crate::play::child(i.1),
                    });
                }
                let rest_day = clock.weekday(7) == crate::trades::REST_DAY as u64;
                law.alms.tend(
                    &folk,
                    &passers,
                    &pitches,
                    day,
                    hour,
                    !raining,
                    rest_day,
                    now,
                    &mut events,
                );
                law.alms.show(&mut commands);
                for (who, at, line) in std::mem::take(&mut law.alms.said) {
                    law.barks.say_quietly(now, who, line, at);
                }
                for (who, name) in std::mem::take(&mut law.alms.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.alms.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::alms::calm(i.7.as_deref_mut());
                    }
                }
            }
        }
        // Cold days: the braziers lit, and those out and about going over to warm their hands.
        {
            let (hour, day) = (clock.hour(), clock.day());
            if law.cold.rings_stale(law.street.version, now) {
                let ground = &w.ground;
                let water = &w.water;
                let mut ctx = w.nav.ctx(&w.world, ground, water);
                let street = &law.street;
                let rings: std::collections::HashMap<usize, Vec<(DVec3, DVec3)>> = street
                    .pieces
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        matches!(
                            p.kind,
                            crate::street::PieceKind::Brazier | crate::street::PieceKind::FirePit
                        )
                    })
                    .map(|(k, p)| {
                        // A place in the ring is come to from just outside it (where the
                        // ground is walkable; the place itself is under the basket's rim).
                        // Round a fire pit, room to sit leant back.
                        let pit = p.kind == crate::street::PieceKind::FirePit;
                        let out = if pit {
                            crate::cold::PIT_M + crate::cold::LEANT_BACK_M + 0.3
                        } else {
                            crate::cold::FROM_M
                        };
                        let ring = crate::cold::Cold::ring(p, |q| {
                            let from = p.at + (q - p.at).normalize_or_zero() * out;
                            ctx.walkable(from) && (!pit || ctx.walkable(q)) && !street.near(q, 0.25)
                        });
                        (k, ring)
                    })
                    .collect();
                law.cold.rings = rings;
                law.cold.rings_from = law.street.version;
                law.cold.rings_at = now;
            }
            let folk: Vec<crate::cold::Warmfolk> = residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                .map(|i| {
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let pos = i.3.translation;
                    let calm = !i.8
                        && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0);
                    // Out and about with nothing in hand (its block's standing about).
                    let about =
                        i.1.block_for(hour, day, wd)
                            .is_some_and(|b| i.1.schedule.blocks[b].activity == Activity::Wander);
                    let free = calm
                        && i.2.chat.is_none()
                        && law.plays.of(i.0).is_none()
                        && law.dances.of(i.0).is_none()
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.busking.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.chores.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.evenings.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.alms.busy(i.0)
                        && !law.showers.busy(i.0)
                        && !law.shops.busy(i.0)
                        && !law.crafts.busy(i.0)
                        && !law.cutpurses.busy(i.0);
                    // On its way somewhere on its day's business (not running from anything).
                    let passing = free
                        && i.2.phase == Phase::Going
                        && !i.2.run
                        && matches!(
                            i.2.activity,
                            Activity::Wander
                                | Activity::Work
                                | Activity::Inn
                                | Activity::Worship
                                | Activity::Shop
                                | Activity::Eat
                        );
                    crate::cold::Warmfolk {
                        who: i.0,
                        id: i.1.id.clone(),
                        pos,
                        free,
                        idle: free && about,
                        passing,
                        calm,
                        out: indoors.is_none_or(|ind| !ind.sheltered(pos)),
                        child: crate::play::child(i.1),
                    }
                })
                .collect();
            law.cold.tend(
                &folk,
                &law.street,
                feels,
                raining,
                day,
                hour,
                now,
                &mut events,
            );
            law.cold.show(&law.street, &mut commands);
            for (who, at, line) in std::mem::take(&mut law.cold.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for e in law.cold.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::cold::calm(i.7.as_deref_mut());
                }
            }
        }
        // Caught in a shower: those out in the street run for a doorway, wait it out under the
        // lintel, and step out when it has passed.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let folk: Vec<crate::showers::Walker> = residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                .map(|i| {
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let calm = !i.8
                        && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0);
                    // Its block keeps it out in the wet (the watch): it stays out.
                    let stays_out =
                        i.1.block_for(hour, day, wd)
                            .is_some_and(|b| !i.1.schedule.blocks[b].shelter_in_rain);
                    let free = calm
                        && !stays_out
                        && i.2.chat.is_none()
                        && law.plays.of(i.0).is_none()
                        && law.dances.of(i.0).is_none()
                        && !law.night.busy(i.0)
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.busking.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.chores.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.alms.busy(i.0)
                        && !law.cold.busy(i.0)
                        && !law.snow.busy(i.0)
                        && !law.service.busy(i.0)
                        && !law.raising.busy(i.0)
                        && !law.storm.busy(i.0)
                        && !law.catch.busy(i.0)
                        && !law.evenings.busy(i.0)
                        && !law.cutpurses.busy(i.0);
                    let pos = i.3.translation;
                    crate::showers::Walker {
                        who: i.0,
                        id: i.1.id.clone(),
                        pos,
                        home: i.1.home.clone(),
                        out: indoors.is_none_or(|ind| !ind.sheltered(pos)),
                        free,
                        calm,
                    }
                })
                .collect();
            // The town's doorways: each household's, and every door out of a building.
            let seen = (
                indoors.map_or(0, |i| i.portals.len()),
                law.chores.yards.len(),
            );
            if law.showers.seen != seen {
                law.showers.seen = seen;
                let ground = &w.ground;
                let mut keys: Vec<String> = Vec::new();
                let doors: Vec<(String, DVec3, DVec3)> = indoors
                    .into_iter()
                    .flat_map(|i| i.portals.iter())
                    .filter(|p| p.portal.kind != engine_world::PortalKind::Window)
                    .filter(|p| p.portal.front.is_empty() != p.portal.back.is_empty())
                    .map(|p| {
                        let room = if p.portal.front.is_empty() {
                            &p.portal.back
                        } else {
                            &p.portal.front
                        };
                        let n = p.normal.as_dvec3();
                        let out = if p.portal.back == *room { n } else { -n };
                        let out = out.with_y(0.0).normalize_or_zero();
                        let sill = p.center.y - f64::from(p.axis_y.length());
                        let c = DVec3::new(p.center.x, sill, p.center.z)
                            + out * crate::chores::DOOR_OUT_M;
                        let y = ground
                            .height(c)
                            .filter(|h| (h - sill).abs() < 0.8)
                            .unwrap_or(sill);
                        let k = keys.iter().filter(|r| *r == room).count();
                        keys.push(room.clone());
                        let key = if k == 0 {
                            room.clone()
                        } else {
                            format!("{room}#{k}")
                        };
                        (key, DVec3::new(c.x, y, c.z), out)
                    })
                    .collect();
                law.showers.covers = crate::showers::Cover::gather(&law.chores.yards, doors);
            }
            let covers = std::mem::take(&mut law.showers.covers);
            law.showers.tend(
                &folk,
                &covers,
                &law.chores.yards,
                rain_now,
                now,
                &mut events,
            );
            law.showers.covers = covers;
            // (Remarks passed under a doorway send nobody to see what it was.)
            for (who, at, line) in std::mem::take(&mut law.showers.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for (who, name) in std::mem::take(&mut law.showers.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.showers.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::showers::calm(i.7.as_deref_mut());
                }
            }
        }
        // Street players at the market: the puppets, the juggler, the crowd, the hat.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let pitches: Vec<crate::busker::Pitch> = infos
                .iter()
                .filter(|s| {
                    matches!(&s.spot.kind, SpotKind::Other(k) if k == crate::busker::PITCH_KIND)
                })
                .map(|s| crate::busker::Pitch {
                    spot: s.entity,
                    at: s.at,
                    facing: s.facing.as_dvec3().with_y(0.0).normalize_or(DVec3::Z),
                })
                .collect();
            let idle = law.busking.shows.is_empty() && law.busking.booths.is_empty();
            macro_rules! calm_of {
                ($i:expr) => {{
                    let i = &$i;
                    !i.8 && i.10.is_none()
                        && i.2.alarm.is_none()
                        && i.2.hue.is_none()
                        && i.2.fright.is_none()
                        && i.2.at_body.is_none()
                        && i.2.mourning.is_none()
                        && i.2.chat.is_none()
                        && law.plays.of(i.0).is_none()
                        && law.dances.of(i.0).is_none()
                        && !law.taverns.busy(i.0)
                        && !law.ferries.busy(i.0)
                        && !law.boats.busy(i.0)
                        && !law.stocks.busy(i.0)
                        && !law.hurt.busy(i.0)
                        && !law.funerals.busy(i.0)
                        && !law.weddings.busy(i.0)
                        && !law.laundry.busy(i.0)
                        && !law.criers.busy(i.0)
                        && !law.farming.busy(i.0)
                        && !law.fetching.busy(i.0)
                        && !law.haul.busy(i.0)
                        && !law.lamps.busy(i.0)
                        && !law.hawkers.busy(i.0)
                        && !law.chores.busy(i.0)
                        && !law.limewash.busy(i.0)
                        && !law.cookouts.busy(i.0)
                        && !law.daybench.busy(i.0)
                        && !law.alms.busy(i.0)
                        && !law.cold.busy(i.0)
                        && !law.snow.busy(i.0)
                        && !law.service.busy(i.0)
                        && !law.raising.busy(i.0)
                        && !law.storm.busy(i.0)
                        && !law.catch.busy(i.0)
                        && !law.evenings.busy(i.0)
                        && !law.showers.busy(i.0)
                        && !law.shops.busy(i.0)
                        && !law.crafts.busy(i.0)
                }};
            }
            let players: Vec<crate::busker::Player> = if pitches.is_empty() && idle {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .filter(|i| i.1.groups.iter().any(|g| g == "trade.busker"))
                    .map(|i| {
                        let act = if i.1.groups.iter().any(|g| g == "busker.puppets") {
                            crate::busker::Act::Puppets
                        } else if i.1.groups.iter().any(|g| g == "busker.juggling") {
                            crate::busker::Act::Juggling
                        } else {
                            crate::busker::Act::of("", &i.1.id)
                        };
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let asleep = i
                            .1
                            .block_for(hour, day, wd)
                            .is_some_and(|b| i.1.schedule.blocks[b].activity == Activity::Sleep);
                        crate::busker::Player {
                            who: i.0,
                            pos: i.3.translation,
                            id: i.1.id.clone(),
                            act,
                            calm: calm_of!(i) && !asleep,
                        }
                    })
                    .collect()
            };
            if !players.is_empty() || !idle {
                let folk: Vec<crate::busker::Onlooker> = if law.busking.shows.is_empty() {
                    Vec::new()
                } else {
                    residents
                        .iter()
                        .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                        .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                        .map(|i| {
                            let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                            let block = i.1.block_for(hour, day, wd);
                            let calm = calm_of!(i)
                                && block.is_none_or(|b| {
                                    i.1.schedule.blocks[b].activity != Activity::Sleep
                                });
                            let leisure = calm
                                && block.is_some_and(|b| {
                                    i.1.schedule.blocks[b].activity == Activity::Wander
                                });
                            crate::busker::Onlooker {
                                who: i.0,
                                pos: i.3.translation,
                                id: i.1.id.clone(),
                                calm,
                                at_leisure: leisure,
                                passing: calm && !leisure && i.2.phase == Phase::Going,
                                child: crate::play::child(i.1),
                            }
                        })
                        .collect()
                };
                let fair = !raining && (7.0..20.0).contains(&hour);
                let working_day = clock.weekday(7) != crate::trades::REST_DAY as u64;
                law.busking.tend(
                    &players,
                    &folk,
                    &pitches,
                    day,
                    hour,
                    working_day,
                    fair,
                    now,
                    &mut events,
                );
                law.busking.show(&mut commands, now);
                for (who, at, line) in std::mem::take(&mut law.busking.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.busking.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.busking.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::busker::calm(i.7.as_deref_mut());
                    }
                }
            }
            // Cutpurses working the crowds round the players; the chase, and the town's
            // justice when one is caught.
            let thieves: Vec<crate::cutpurse::Thief> = residents
                .iter()
                .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                .filter(|i| i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
                .map(|i| {
                    let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                    let asleep =
                        i.1.block_for(hour, day, wd)
                            .is_some_and(|b| i.1.schedule.blocks[b].activity == Activity::Sleep);
                    crate::cutpurse::Thief {
                        who: i.0,
                        pos: i.3.translation,
                        id: i.1.id.clone(),
                        calm: calm_of!(i) && !asleep,
                    }
                })
                .collect();
            if !thieves.is_empty() || !law.cutpurses.at_work.is_empty() {
                let rapt = law.busking.rapt(now);
                let mut marks: Vec<crate::cutpurse::Mark> = rapt
                    .iter()
                    .flat_map(|r| r.crowd.iter().map(move |c| (r.key, c.0, c.1)))
                    .filter_map(|(key, e, child)| {
                        let i = residents.get(e).ok()?;
                        Some(crate::cutpurse::Mark {
                            who: i.0,
                            id: i.1.id.clone(),
                            pos: i.3.translation,
                            facing: (i.3.rotation * Vec3::NEG_Z).as_dvec3().with_y(0.0),
                            show: key,
                            child,
                            stroller: false,
                        })
                    })
                    .collect();
                if !rapt.is_empty() && !thieves.is_empty() {
                    for (e, t, a) in law.strollers.iter() {
                        if let crate::crowd::Errand::Watch { face, show, .. } = a.errand
                            && rapt.iter().any(|r| r.key == show)
                        {
                            marks.push(crate::cutpurse::Mark {
                                who: e,
                                id: format!("stroller.{}.{}", a.group, a.slot),
                                pos: t.translation,
                                facing: face.as_dvec3(),
                                show,
                                child: false,
                                stroller: true,
                            });
                        }
                    }
                }
                let chasers: Vec<crate::cutpurse::Chaser> = if law.crimes.hues.is_empty() {
                    Vec::new()
                } else {
                    residents
                        .iter()
                        .filter_map(|i| {
                            let h = i.2.hue?;
                            thieves.iter().any(|t| t.who == h.culprit).then_some(
                                crate::cutpurse::Chaser {
                                    who: i.0,
                                    pos: i.3.translation,
                                    culprit: h.culprit,
                                    role: h.role,
                                },
                            )
                        })
                        .collect()
                };
                let places: Vec<DVec3> = infos
                    .iter()
                    .filter(|s| s.room.is_empty() || crate::law::public_room(&s.room))
                    .map(|s| s.at)
                    .collect();
                let hides = law.crimes.hides.clone();
                law.cutpurses.tend(
                    &thieves,
                    &rapt,
                    &marks,
                    &chasers,
                    &places,
                    &hides,
                    &mut law.crimes,
                    &mut law.busking.robbed,
                    &mut law.stocks.heard,
                    day,
                    hour,
                    now,
                    &mut events,
                );
                law.cutpurses.show(&mut commands);
                for (who, at, line) in std::mem::take(&mut law.cutpurses.said) {
                    law.barks.say(now, who, line, at, &mut law.noise);
                }
                for (who, name) in std::mem::take(&mut law.cutpurses.triggers) {
                    triggers.push(AnimationTrigger {
                        entity: who,
                        name: name.into(),
                    });
                }
                for e in law.cutpurses.let_go() {
                    if let Ok(mut i) = residents.get_mut(e) {
                        crate::cutpurse::calm(i.7.as_deref_mut());
                    }
                }
            }
        }
        // The fields: sowing, weeding, the harvest, as the season wants.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let task = crate::farming::task_on(clock.day_of_year());
            let plots: Vec<crate::farming::Plot> =
                if task.is_none() && law.farming.fields.is_empty() {
                    Vec::new()
                } else {
                    indoors
                        .map(|i| {
                            i.rooms
                                .iter()
                                .filter_map(crate::farming::Plot::of)
                                .collect()
                        })
                        .unwrap_or_default()
                };
            let hands: Vec<crate::farming::Farmhand> = if plots.is_empty() || task.is_none() {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .filter_map(|i| {
                        let calm = !i.8
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.chat.is_none()
                            && law.plays.of(i.0).is_none()
                            && law.dances.of(i.0).is_none()
                            && !law.taverns.busy(i.0)
                            && !law.ferries.busy(i.0)
                            && !law.boats.busy(i.0)
                            && !law.stocks.busy(i.0)
                            && !law.hurt.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.laundry.busy(i.0)
                            && !law.fetching.busy(i.0)
                            && !law.haul.busy(i.0)
                            && !law.lamps.busy(i.0)
                            && !law.hawkers.busy(i.0)
                            && !law.chores.busy(i.0)
                            && !law.limewash.busy(i.0)
                            && !law.cookouts.busy(i.0)
                            && !law.daybench.busy(i.0)
                            && !law.alms.busy(i.0)
                            && !law.cold.busy(i.0)
                            && !law.snow.busy(i.0)
                            && !law.service.busy(i.0)
                            && !law.raising.busy(i.0)
                            && !law.storm.busy(i.0)
                            && !law.catch.busy(i.0)
                            && !law.evenings.busy(i.0)
                            && !law.showers.busy(i.0)
                            && !law.shops.busy(i.0)
                            && !law.crafts.busy(i.0)
                            && !law.busking.busy(i.0)
                            && !law.cutpurses.busy(i.0)
                            && !law.criers.busy(i.0);
                        if !calm {
                            return None;
                        }
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        let b = &i.1.schedule.blocks[i.1.block_for(hour, day, wd)?];
                        if b.activity != Activity::Work || !b.kinds().contains(&SpotKind::Field) {
                            return None;
                        }
                        let pos = i.3.translation;
                        let room = plots
                            .iter()
                            .find(|p| p.room == b.room)
                            .or_else(|| {
                                let r = indoors.and_then(|ind| ind.room_at(pos))?;
                                plots.iter().find(|p| p.room == r.name)
                            })?
                            .room
                            .clone();
                        Some(crate::farming::Farmhand {
                            who: i.0,
                            pos,
                            room,
                        })
                    })
                    .collect()
            };
            law.farming.tend(
                &plots,
                &hands,
                task,
                clock.year(),
                day,
                now,
                !raining,
                &mut events,
            );
            law.farming.show(&mut commands);
            for (who, name) in std::mem::take(&mut law.farming.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.farming.let_go() {
                if let Ok(mut i) = residents.get_mut(e) {
                    crate::farming::calm(i.7.as_deref_mut());
                }
            }
        }
        // What goes on in town for its dog ([`crate::town_dog`]): food stalls kept, children
        // at play, grown-ups standing about, the hue and cry, and corners to amble to.
        if !law.town.quiet {
            let in_market = |room: &str| room.starts_with(crate::trades::MARKET_ROOM);
            let town = &mut *law.town;
            town.hour = clock.hour() as f32;
            town.raining = raining;
            town.food.clear();
            town.kids.clear();
            town.idle.clear();
            town.hues.clear();
            town.haunts.clear();
            for s in &infos {
                if s.spot.kind == SpotKind::Stall && in_market(&s.room) && !raining {
                    let Some(i) = s.taken_by.and_then(|e| residents.get(e).ok()) else {
                        continue;
                    };
                    if i.3.translation.distance(s.at) < 1.5 && i.2.alarm.is_none() && !i.2.dead {
                        let ware = crate::market::ware(&i.1.groups, law.boats.owns(&i.1.id));
                        town.food.push(crate::town_dog::FoodCue {
                            holder: i.0,
                            at: s.at,
                            facing: s.facing,
                            ware,
                        });
                    }
                } else if s.room.is_empty() && town.haunts.len() < 48 {
                    town.haunts.push(s.at);
                }
            }
            // Hot pies carried round, stopped at a corner.
            if !raining {
                for (holder, at, facing, ware) in law.hawkers.food() {
                    town.food.push(crate::town_dog::FoodCue {
                        holder,
                        at,
                        facing: facing.as_vec3(),
                        ware,
                    });
                }
                for (holder, at, facing) in law.catch.food() {
                    town.food.push(crate::town_dog::FoodCue {
                        holder,
                        at,
                        facing: facing.as_vec3(),
                        ware: "fish",
                    });
                }
            }
            for i in residents.iter() {
                if i.2.dead || i.9.is_some_and(|n| n.active) || i.2.alarm.is_some() {
                    continue;
                }
                let still = i.4.direction.length() < 0.05;
                match i.2.activity {
                    Activity::Play if crate::play::child(i.1) => {
                        town.kids.push((i.0, i.3.translation));
                    }
                    Activity::Wander
                    | Activity::Chat
                    | Activity::Onlook
                    | Activity::Hearken
                    | Activity::Jeer
                    | Activity::Gather
                        if still && !crate::play::child(i.1) =>
                    {
                        let f = (i.3.rotation * Vec3::NEG_Z)
                            .with_y(0.0)
                            .normalize_or(Vec3::Z);
                        town.idle.push((i.0, i.3.translation, f));
                    }
                    _ => {}
                }
            }
            for h in &law.crimes.hues {
                let taken = law.crimes.settled.contains(&h.culprit)
                    || matches!(
                        law.cutpurses.job(h.culprit),
                        Some(crate::cutpurse::Job::Caught { .. })
                    );
                let at = bodies
                    .get(h.culprit)
                    .map_or(h.last_seen.0, |t| t.translation);
                town.hues.push((h.culprit, at, taken));
            }
        }
        // Free time at the water's edge: fishing, sitting, skipping stones.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let daylight = (7.0..19.5).contains(&hour);
            // (Not in a frost: nobody sits about at the water's edge.)
            let at_ease = |i: &bevy_ecs::query::ROQueryItem<'_, '_, ResidentItem<'_>>| {
                !i.8 && i.9.is_none_or(|n| !n.active)
                    && i.10.is_none()
                    && i.2.alarm.is_none()
                    && i.2.hue.is_none()
                    && i.2.fright.is_none()
                    && i.2.at_body.is_none()
                    && i.2.mourning.is_none()
                    && !i.2.dead
                    && (crate::play::child(i.1) || law.plays.of(i.0).is_none())
                    && law.dances.of(i.0).is_none()
                    && !law.ferries.busy(i.0)
                    && !law.boats.busy(i.0)
                    && !law.stocks.busy(i.0)
                    && !law.hurt.busy(i.0)
                    && !law.funerals.busy(i.0)
                    && !law.weddings.busy(i.0)
                    && !law.laundry.busy(i.0)
                    && !law.fetching.busy(i.0)
                    && !law.haul.busy(i.0)
                    && !law.lamps.busy(i.0)
                    && !law.hawkers.busy(i.0)
                    && !law.chores.busy(i.0)
                    && !law.limewash.busy(i.0)
                    && !law.cookouts.busy(i.0)
                    && !law.daybench.busy(i.0)
                    && !law.alms.busy(i.0)
                    && !law.cold.busy(i.0)
                    && !law.snow.busy(i.0)
                    && !law.service.busy(i.0)
                    && !law.raising.busy(i.0)
                    && !law.storm.busy(i.0)
                    && !law.catch.busy(i.0)
                    && !law.evenings.busy(i.0)
                    && !law.showers.busy(i.0)
                    && !law.shops.busy(i.0)
                    && !law.crafts.busy(i.0)
                    && !law.busking.busy(i.0)
                    && !law.cutpurses.busy(i.0)
                    && !law.criers.busy(i.0)
            };
            let free_of = |i: bevy_ecs::query::ROQueryItem<'_, '_, ResidentItem<'_>>| {
                crate::waterside::Free {
                    who: i.0,
                    pos: i.3.translation,
                    id: i.1.id.clone(),
                    child: crate::play::child(i.1),
                }
            };
            let free: Vec<crate::waterside::Free> = if !fine || !daylight {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        at_ease(i)
                            && i.1.block_for(hour, day, wd).is_some_and(|b| {
                                let b = &i.1.schedule.blocks[b];
                                b.activity == Activity::Wander
                                    && !b.room.starts_with(crate::trades::MARKET_ROOM)
                            })
                    })
                    .map(free_of)
                    .collect()
            };
            // On their way somewhere on their day's business (or knelt at a bank already),
            // who may stop for a drink on a warm day.
            let passing: Vec<crate::waterside::Free> = if !fine || !daylight {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| {
                        at_ease(i)
                            && !law.hands.busy(i.0)
                            && (law
                                .waterside
                                .of(i.0)
                                .is_some_and(|s| s.pastime == crate::waterside::Pastime::Drink)
                                || i.2.phase == Phase::Going
                                    && !i.2.run
                                    && matches!(
                                        i.2.activity,
                                        Activity::Wander
                                            | Activity::Work
                                            | Activity::Inn
                                            | Activity::Shop
                                            | Activity::Eat
                                    ))
                    })
                    .map(free_of)
                    .collect()
            };
            let ground = &w.ground;
            let water = &w.water;
            let deep = |p: DVec3| {
                let s = water.sample(p)?;
                let bed = ground.height(p).unwrap_or(s.surface_height - 1.0);
                Some((s.surface_height - bed, s.surface_height))
            };
            let mut ctx = w.nav.ctx(&w.world, ground, water);
            let mut walkable = |p: DVec3| {
                let y = deep(p).map_or_else(|| ground.height(p).unwrap_or(p.y), |(_, s)| s + 0.5);
                let (h, ok) = ctx.sample_lip(DVec3::new(p.x, y, p.z));
                ok.then_some(h)
            };
            law.waterside.tend(
                &free,
                &passing,
                now,
                clock.total_hours(),
                day,
                fine,
                feels >= crate::waterside::BATHE_C,
                &mut walkable,
                &deep,
                &mut events,
            );
            law.waterside.show(&mut commands, |p| {
                water.sample(p).map_or(p.y - 0.6, |s| s.surface_height)
            });
            for (who, at, line) in std::mem::take(&mut law.waterside.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            let splashes = std::mem::take(&mut law.waterside.splashes);
            if let Some(m) = law.splashes.as_deref_mut() {
                for (position, velocity, radius, mass_kg) in splashes {
                    m.write(engine_world::WaterDisturbance {
                        position,
                        velocity,
                        radius,
                        mass_kg,
                        source: None,
                    });
                }
            }
            for (who, name) in std::mem::take(&mut law.waterside.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.waterside.let_go() {
                if let Ok(mut i) = residents.get_mut(e)
                    && let Some(an) = i.7.as_deref_mut()
                {
                    for n in ["fish", "sit_edge", "skip", "climb", "kneel_water"] {
                        if an.values.get(n).copied().unwrap_or(0.0) != 0.0 {
                            an.set(n, 0.0);
                        }
                    }
                }
            }
        }
        // Market day: stallholders cry their wares, shoppers go round the stalls and haggle.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let in_market = |room: &str| room.starts_with(crate::trades::MARKET_ROOM);
            let stalls: Vec<crate::market::Stall> = if raining {
                Vec::new()
            } else {
                infos
                    .iter()
                    .filter(|s| s.spot.kind == SpotKind::Stall && in_market(&s.room))
                    .filter_map(|s| {
                        let holder = residents.get(s.taken_by?).ok()?;
                        let fit = holder.2.alarm.is_none()
                            && holder.2.hue.is_none()
                            && holder.2.fright.is_none()
                            && !holder.2.dead
                            && holder.3.translation.distance(s.at) < 1.5;
                        fit.then(|| crate::market::Stall {
                            spot: s.entity,
                            at: s.at,
                            facing: s.facing,
                            holder: holder.0,
                            ware: crate::market::ware(
                                &holder.1.groups,
                                law.boats.owns(&holder.1.id),
                            ),
                        })
                    })
                    .collect()
            };
            let shoppers: Vec<crate::market::Shopper> = if stalls.is_empty() {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        !i.8 && i.9.is_none_or(|n| !n.active)
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && !i.2.dead
                            && !stalls.iter().any(|t| t.holder == i.0)
                            && law.plays.of(i.0).is_none()
                            && law.dances.of(i.0).is_none()
                            && !law.ferries.busy(i.0)
                            && !law.boats.busy(i.0)
                            && !law.stocks.busy(i.0)
                            && !law.hurt.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.laundry.busy(i.0)
                            && !law.fetching.busy(i.0)
                            && !law.haul.busy(i.0)
                            && !law.lamps.busy(i.0)
                            && !law.hawkers.busy(i.0)
                            && !law.chores.busy(i.0)
                            && !law.limewash.busy(i.0)
                            && !law.cookouts.busy(i.0)
                            && !law.daybench.busy(i.0)
                            && !law.alms.busy(i.0)
                            && !law.cold.busy(i.0)
                            && !law.snow.busy(i.0)
                            && !law.service.busy(i.0)
                            && !law.raising.busy(i.0)
                            && !law.storm.busy(i.0)
                            && !law.catch.busy(i.0)
                            && !law.evenings.busy(i.0)
                            && !law.showers.busy(i.0)
                            && !law.shops.busy(i.0)
                            && !law.crafts.busy(i.0)
                            && !law.busking.busy(i.0)
                            && !law.cutpurses.busy(i.0)
                            && !law.criers.busy(i.0)
                            && i.1.block_for(hour, day, wd).is_some_and(|b| {
                                let b = &i.1.schedule.blocks[b];
                                b.activity == Activity::Wander && in_market(&b.room)
                            })
                            && stalls.iter().any(|t| {
                                t.at.with_y(0.0).distance(i.3.translation.with_y(0.0)) < 30.0
                            })
                    })
                    .map(|i| crate::market::Shopper {
                        who: i.0,
                        pos: i.3.translation,
                        id: i.1.id.clone(),
                    })
                    .collect()
            };
            law.markets.tend(stalls, &shoppers, now, day, &mut events);
            for (who, at, line) in std::mem::take(&mut law.markets.said) {
                law.barks.say(now, who, line, at, &mut law.noise);
            }
            for (who, line, words) in std::mem::take(&mut law.markets.words) {
                law.barks.detail(who, line, words);
            }
            for (who, name) in std::mem::take(&mut law.markets.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
            for e in law.markets.let_go() {
                if let Ok(mut i) = residents.get_mut(e)
                    && let Some(an) = i.7.as_deref_mut()
                    && an.values.get("basket").copied().unwrap_or(0.0) != 0.0
                {
                    an.set("basket", 0.0);
                }
            }
        }
        // The children find each other and play.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let clock = &clock;
            let waterside = &law.waterside;
            let stocks = &law.stocks;
            let funerals = &law.funerals;
            let weddings = &law.weddings;
            let laundry = &law.laundry;
            let fetching = &law.fetching;
            let hauling = &law.haul;
            let lighting = &law.lamps;
            let hawking = &law.hawkers;
            let choring = &law.chores;
            let evenings = &law.evenings;
            let showers = &law.showers;
            let shops = &law.shops;
            let crafts = &law.crafts;
            let busking = &law.busking;
            let cutpurses = &law.cutpurses;
            let snow = &law.snow;
            let snowday = snow.games_off(hour);
            let free = |e: Entity, who: &Resident, st: &ResidentState| {
                !raining
                    && !snowday
                    && !snow.busy(e)
                    && waterside.of(e).is_none()
                    && !stocks.busy(e)
                    && !funerals.busy(e)
                    && !weddings.busy(e)
                    && !laundry.busy(e)
                    && !fetching.busy(e)
                    && !hauling.busy(e)
                    && !lighting.busy(e)
                    && !hawking.busy(e)
                    && !choring.busy(e)
                    && !evenings.holds(e)
                    && !showers.busy(e)
                    && !shops.busy(e)
                    && !crafts.busy(e)
                    && !busking.busy(e)
                    && !cutpurses.busy(e)
                    && st.alarm.is_none()
                    && st.hue.is_none()
                    && st.fright.is_none()
                    && st.at_body.is_none()
                    && st.mourning.is_none()
                    && !st.dead
                    && who
                        .block_for(hour, day, clock.weekday(who.schedule.week.max(1) as u64))
                        .is_some_and(|b| who.schedule.blocks[b].activity == Activity::Wander)
            };
            crate::play::tend_play(
                &mut law.plays,
                &residents,
                &free,
                &hides,
                &sight,
                &|p| indoors.is_some_and(|i| i.sheltered(p)),
                now,
                &mut events,
                &mut law.barks,
            );
        }
        // The rest day's dance on the green.
        {
            let (hour, day) = (clock.hour(), clock.day());
            let greens = crate::merry::greens(
                infos
                    .iter()
                    .filter(|s| s.spot.kind == crate::merry::dance_kind())
                    .map(|s| s.at),
                indoors,
                &|p| w.ground.height(p),
            );
            let free: Vec<crate::merry::Free> = if greens.is_empty() || raining {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| {
                        let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                        !i.8 && i.9.is_none_or(|n| !n.active)
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && !i.2.dead
                            && !crate::play::child(i.1)
                            && law.plays.of(i.0).is_none()
                            && law.waterside.of(i.0).is_none()
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.laundry.busy(i.0)
                            && !law.fetching.busy(i.0)
                            && !law.haul.busy(i.0)
                            && !law.lamps.busy(i.0)
                            && !law.hawkers.busy(i.0)
                            && !law.chores.busy(i.0)
                            && !law.limewash.busy(i.0)
                            && !law.cookouts.busy(i.0)
                            && !law.daybench.busy(i.0)
                            && !law.alms.busy(i.0)
                            && !law.cold.busy(i.0)
                            && !law.snow.busy(i.0)
                            && !law.service.busy(i.0)
                            && !law.raising.busy(i.0)
                            && !law.storm.busy(i.0)
                            && !law.catch.busy(i.0)
                            && !law.evenings.busy(i.0)
                            && !law.showers.busy(i.0)
                            && !law.shops.busy(i.0)
                            && !law.crafts.busy(i.0)
                            && !law.busking.busy(i.0)
                            && !law.cutpurses.busy(i.0)
                            && !law.criers.busy(i.0)
                            && crate::merry::dance_hours(i.1, hour, day, wd)
                    })
                    .map(|i| crate::merry::Free {
                        who: i.0,
                        pos: i.3.translation,
                        looks_on: crate::merry::looks_on(i.1, day),
                        id: i.1.id.clone(),
                    })
                    .collect()
            };
            crate::merry::tend_dances(
                &mut law.dances,
                &free,
                &greens,
                day,
                now,
                &mut events,
                &mut law.barks,
            );
            // Those who have left the dance stop dancing, piping and clapping.
            for e in law.dances.let_go() {
                if let Ok(mut i) = residents.get_mut(e)
                    && let Some(an) = i.7.as_deref_mut()
                {
                    for n in ["dance", "pipe", "clap"] {
                        if an.values.get(n).copied().unwrap_or(0.0) != 0.0 {
                            an.set(n, 0.0);
                        }
                    }
                }
            }
        }
        // Evenings at the inn: who drinks where, who keeps it, who is in a brawl.
        {
            let room_at = |p: DVec3| indoors.and_then(|i| i.room_at(p)).map(|r| r.name.clone());
            let taverns = &law.taverns;
            let folk: Vec<crate::tavern::Drinker> = residents
                .iter()
                .filter(|i| !i.2.dead)
                .filter_map(|i| {
                    let pos = i.3.translation;
                    let at_inn = (i.2.activity == Activity::Inn && i.2.phase == Phase::Using)
                        .then(|| room_at(pos))
                        .flatten();
                    let keeper_of = (i.2.activity == Activity::Work
                        && i.1.groups.iter().any(|g| g == "trade.innkeeper"))
                    .then(|| room_at(pos))
                    .flatten();
                    let wanted = at_inn.is_some()
                        || keeper_of.is_some()
                        || taverns.ale_of(i.0) > 0.0
                        || taverns.busy(i.0);
                    wanted.then(|| crate::tavern::Drinker {
                        who: i.0,
                        id: i.1.id.clone(),
                        pos,
                        at_inn,
                        house: i
                            .1
                            .groups
                            .iter()
                            .find(|g| g.starts_with("household."))
                            .cloned(),
                        keeper_of,
                        free: !i.8
                            && i.9.is_none_or(|n| !n.active)
                            && i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && i.2.mourning.is_none()
                            && !law.hurt.busy(i.0),
                    })
                })
                .collect();
            crate::tavern::tend_taverns(
                &mut law.taverns,
                &folk,
                clock.total_hours(),
                clock.hour(),
                clock.day(),
                now,
                &mut events,
                &mut law.barks,
            );
        }
        // The hurt: down where they fell, seen to, walked home, abed. (Children struck at
        // instead run home, below.)
        let mut struck_kids: Vec<(Entity, Option<Entity>)> = Vec::new();
        if std::env::var("NOHURT").is_err() {
            let knocked = std::mem::take(&mut law.taverns.knocked_out);
            law.hurt.knocked.extend(knocked);
            let hurt = &law.hurt;
            let stirring = !hurt.cases().is_empty()
                || !hurt.blows.is_empty()
                || !hurt.heard.is_empty()
                || !hurt.knocked.is_empty();
            let folk: Vec<crate::hurt::Folk> = if !stirring || hurt.quiet {
                Vec::new()
            } else {
                residents
                    .iter()
                    .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
                    .map(|i| crate::hurt::Folk {
                        who: i.0,
                        pos: i.3.translation,
                        facing: (i.3.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero(),
                        id: i.1.id.clone(),
                        house: i
                            .1
                            .groups
                            .iter()
                            .find(|g| g.starts_with("household."))
                            .cloned()
                            .unwrap_or_else(|| i.1.home.clone()),
                        child: crate::play::child(i.1),
                        frail: crate::errands::frail(&i.1.groups),
                        calm: i.10.is_none()
                            && i.2.alarm.is_none()
                            && i.2.hue.is_none()
                            && i.2.fright.is_none()
                            && i.2.at_body.is_none()
                            && !law.night.busy(i.0)
                            && !law.stocks.busy(i.0)
                            && !law.funerals.busy(i.0)
                            && !law.weddings.busy(i.0)
                            && !law.cutpurses.busy(i.0)
                            && law.taverns.brawl_of(i.0).is_none(),
                        asleep: i.2.activity == Activity::Sleep && i.2.phase == Phase::Using,
                        resting: i.8,
                        held: law.sleepers.holds(i.0),
                    })
                    .collect()
            };
            // Each one hurt: its door (outside its home), else its bed.
            let doors: Vec<(Entity, Option<DVec3>)> = hurt
                .cases()
                .iter()
                .filter_map(|c| {
                    let r = residents.get(c.who).ok()?;
                    let home = r.1.home.as_str();
                    if home.is_empty() {
                        return Some((c.who, None));
                    }
                    let door = way_out(indoors, &infos, &w.ground, home)
                        .map(|d| d.0)
                        .or_else(|| {
                            infos
                                .iter()
                                .filter(|s| {
                                    matches!(s.spot.kind, SpotKind::Bed | SpotKind::Chair)
                                        && crate::law::in_home(&s.room, home)
                                })
                                .map(|s| s.at)
                                .next()
                        });
                    Some((c.who, door))
                })
                .collect();
            let sees = |f: &crate::hurt::Folk, mark: DVec3| {
                crate::law::notices(
                    &sight,
                    f.pos + DVec3::Y * 1.6,
                    f.facing,
                    mark,
                    crate::hurt::SEE_M,
                    false,
                    &[f.who],
                )
            };
            // Bound only when asked: binding the grid early drops stale chunks out of turn.
            let mut clear = |q: DVec3| w.nav.ctx(&w.world, &w.ground, &w.water).walkable(q);
            law.hurt.tend(
                &folk,
                &doors,
                &sees,
                &mut clear,
                now,
                clock.total_hours(),
                &mut events,
            );
            struck_kids = std::mem::take(&mut law.hurt.struck);
            for (who, at, line) in std::mem::take(&mut law.hurt.said) {
                law.barks.say_quietly(now, who, line, at);
            }
            for (who, name) in std::mem::take(&mut law.hurt.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        crate::chat::tend_chats(
            &mut law.chats,
            &mut residents,
            &bodies,
            &focus,
            indoors,
            &sight,
            &knows,
            now,
            clock.day(),
            &law.word,
            &law.night,
            &law.regards,
            &law.plays,
            &law.dances,
            &law.taverns,
            // (Nobody stops for a word on the way to their pitch, the well, the lamps.)
            &|e| {
                law.stocks.busy(e)
                    || law.hurt.busy(e)
                    || law.funerals.busy(e)
                    || law.weddings.busy(e)
                    || law.laundry.busy(e)
                    || law.criers.busy(e)
                    || law.farming.busy(e)
                    || law.fetching.busy(e)
                    || law.haul.busy(e)
                    || law.lamps.busy(e)
                    || law.hawkers.busy(e)
                    || law.chores.busy(e)
                    || law.limewash.busy(e)
                    || law.cookouts.busy(e)
                    || law.daybench.busy(e)
                    || law.alms.busy(e)
                    || law.cold.busy(e)
                    || law.snow.busy(e)
                    || law.service.busy(e)
                    || law.raising.busy(e)
                    || law.storm.busy(e)
                    || law.catch.busy(e)
                    || law.evenings.busy(e)
                    || law.showers.busy(e)
                    || law.shops.busy(e)
                    || law.crafts.busy(e)
                    || law.busking.busy(e)
                    || law.cutpurses.busy(e)
                    || law.ferries.busy(e)
                    || law.boats.busy(e)
            },
            &law.names,
            &mut law.barks,
        );
        for (who, name) in std::mem::take(&mut law.chats.triggers) {
            triggers.push(AnimationTrigger {
                entity: who,
                name: name.into(),
            });
        }
        crate::word::tend_word(
            &mut law.word,
            &mut law.crimes,
            &law.chats,
            &mut residents,
            &bodies,
            &sight,
            indoors,
            &recognises,
            now,
            &mut events,
            &mut law.barks,
        );
        {
            let night = &law.night;
            crate::regard::tend_regard(
                &mut law.regards,
                &mut law.word,
                &mut residents,
                &bodies,
                &focus,
                &sight,
                &|e| night.busy(e),
                &recognises,
                now,
                clock.day(),
                &mut events,
                &mut law.barks,
            );
        }
        // Those who know someone for a killer run from them.
        let afraid = law.regards.afraid();
        let feared: Vec<(Entity, DVec3)> = afraid
            .iter()
            .filter_map(|&(_, f)| Some((f, bodies.get(f).ok()?.translation)))
            .collect();
        let mut blows: Vec<(Entity, DVec3)> = law
            .attacks
            .read()
            .filter_map(|a| Some((a.attacker, bodies.get(a.attacker).ok()?.translation)))
            .collect();
        // A child struck at: a blow struck there, for its household and those about to run
        // from and go for it.
        for &(kid, by) in &struck_kids {
            let from = by.unwrap_or(kid);
            if let Ok(b) = bodies.get(from)
                && !blows.iter().any(|x| x.0 == from)
            {
                blows.push((from, b.translation));
            }
        }
        crate::danger::sense_danger(
            &mut law.dangers,
            &mut residents,
            &law.animals,
            &law.fighters,
            &blows,
            &law.crimes.fighting,
            &afraid,
            &feared,
            indoors,
            &sight,
            now,
            &mut events,
            &mut law.barks,
        );
        // The child itself: cries out, cowers a moment, and runs home.
        for (kid, by) in struck_kids {
            let at = by.and_then(|b| bodies.get(b).ok()).map(|b| b.translation);
            let Ok(mut i) = residents.get_mut(kid) else {
                continue;
            };
            let pos = i.3.translation;
            law.barks
                .say(now, kid, crate::bark::BarkLine::Cry, pos, &mut law.noise);
            let f = i.2.fright.get_or_insert(crate::danger::Fright {
                from: by.unwrap_or(kid),
                kind: crate::danger::ThreatKind::Fight,
                at: at.unwrap_or(pos),
                near: now,
                since: now,
                cower_until: now,
                goal: None,
                inside: false,
                sheltered: false,
                fetch: None,
                in_hand: false,
                follow: None,
                guard: false,
            });
            f.near = now;
            f.cower_until = f.cower_until.max(now + crate::danger::COWER_S);
            i.2.chat = None;
        }
        {
            let night = &law.night;
            let vitals = &law.vitals;
            crate::dead::tend_dead(
                &mut law.deaths,
                &mut law.crimes,
                &mut law.word,
                &|e| night.busy(e),
                &|e| vitals.get(e).is_ok_and(|(v, _)| !v.downed),
                &mut residents,
                &bodies,
                &sight,
                now,
                clock.day() as f64 * 24.0 + clock.hour(),
                &mut events,
                &mut law.barks,
            );
        }
        // Takes them for one of the watch: made out, in its coat, not seen through.
        let passes = |e: Entity, who: Entity| {
            knows(e, who) && disguises.passes_as(e, who, &["guard", "watch"])
        };
        crate::watch::tend_night(
            &mut law.night,
            &law.word,
            &law.crimes,
            &mut residents,
            &bodies,
            &focus,
            indoors,
            &sight,
            clock.hour(),
            &asks,
            &passes,
            now,
            &mut events,
        );
    }
    // In the order of their ids, so the same residents get the same spots every time.
    let mut order: Vec<(String, Entity)> = residents
        .iter()
        .filter(|item| item.9.is_none_or(|n| !n.active) && !item.2.dead)
        .map(|(e, r, ..)| (r.id.clone(), e))
        .collect();
    order.sort();
    let mut claimed: Vec<Entity> = Vec::new();
    let mut released: Vec<Entity> = Vec::new();
    // Spots held by residents keep them for this step's choices. After a time skip those whose
    // block has ended give theirs up first, so a bed someone leaves at the new hour is free for
    // whoever comes to it then, whatever the order (a watchman's bed by day, a sleeper's by
    // night): everyone is where the new hour puts them at once.
    for (_, e) in &order {
        if let Ok((_, who, st, ..)) = residents.get(*e)
            && let Some(s) = st.spot
        {
            let weekday = clock.weekday(who.schedule.week.max(1) as u64);
            if skip && who.block_for(clock.hour(), clock.day(), weekday) != st.block {
                if let Some(i) = infos.iter_mut().find(|i| i.entity == s) {
                    i.taken_by = None;
                }
                released.push(s);
            } else {
                claimed.push(s);
            }
        }
    }
    // The rope ferries: who steps aboard and ashore, when each punt sets off, where it is.
    if !law.rafts.is_empty() {
        let LawWorld { ferries, rafts, .. } = &mut law;
        ferries.sync(rafts.iter());
        ferries.tend(now, w.time.delta_secs_f64(), |fm| {
            let (_, _, st, t, ..) = residents.get(fm).ok()?;
            let spot = st
                .spot
                .and_then(|s| bodies.get(s).ok())
                .map(|t| t.translation);
            Some((spot, t.translation))
        });
        for (who, at, line) in std::mem::take(&mut law.ferries.said) {
            law.barks.say(now, who, line, at, &mut law.noise);
        }
        for (ferry, riders, to) in std::mem::take(&mut law.ferries.crossed) {
            events.push(StoryEvent {
                kind: "ferry".into(),
                target: Some(ferry),
                place: if to == 1 { "over" } else { "back" }.into(),
                amount: riders as f64,
                ..Default::default()
            });
        }
    }
    // The townsfolk about (free or not), for the hands ashore taking the boats in and the
    // buyers at the landing.
    let folk: Vec<crate::catch::Folk> = if law.boats.wants_hands()
        || (!law.catch.quiet
            && (!law.catch.stalls.is_empty()
                || !law.catch.buyers.is_empty()
                || !law.catch.nets.is_empty()))
    {
        let (hour, day) = (clock.hour(), clock.day());
        residents
            .iter()
            .filter(|i| !i.2.dead && i.9.is_none_or(|n| !n.active))
            .filter(|i| !i.1.groups.iter().any(|g| g == crate::cutpurse::GROUP))
            .map(|i| {
                let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                let block =
                    i.1.block_for(hour, day, wd)
                        .map(|b| &i.1.schedule.blocks[b]);
                let at_home = block.is_some_and(|b| {
                    b.activity != Activity::Sleep
                        && (b.room == i.1.home
                            || matches!(
                                b.activity,
                                Activity::Eat | Activity::Wander | Activity::Play
                            ))
                });
                let calm = !i.8
                    && i.10.is_none()
                    && i.2.alarm.is_none()
                    && i.2.hue.is_none()
                    && i.2.fright.is_none()
                    && i.2.at_body.is_none()
                    && i.2.mourning.is_none()
                    && !law.stocks.busy(i.0)
                    && !law.hurt.busy(i.0)
                    && !law.funerals.busy(i.0)
                    && !law.weddings.busy(i.0);
                let free = at_home
                    && calm
                    && i.2.chat.is_none()
                    && law.plays.of(i.0).is_none()
                    && law.dances.of(i.0).is_none()
                    && !law.taverns.busy(i.0)
                    && !law.ferries.busy(i.0)
                    && !law.boats.busy(i.0)
                    && !law.laundry.busy(i.0)
                    && !law.criers.busy(i.0)
                    && !law.farming.busy(i.0)
                    && !law.fetching.busy(i.0)
                    && !law.haul.busy(i.0)
                    && !law.lamps.busy(i.0)
                    && !law.busking.busy(i.0)
                    && !law.hawkers.busy(i.0)
                    && !law.chores.busy(i.0)
                    && !law.limewash.busy(i.0)
                    && !law.cookouts.busy(i.0)
                    && !law.evenings.busy(i.0)
                    && !law.daybench.busy(i.0)
                    && !law.alms.busy(i.0)
                    && !law.cold.busy(i.0)
                    && !law.snow.busy(i.0)
                    && !law.service.busy(i.0)
                    && !law.raising.busy(i.0)
                    && !law.storm.busy(i.0)
                    && !law.showers.busy(i.0)
                    && !law.shops.busy(i.0)
                    && !law.crafts.busy(i.0)
                    && !law.cutpurses.busy(i.0);
                crate::catch::Folk {
                    who: i.0,
                    id: i.1.id.clone(),
                    pos: i.3.translation,
                    house: i.1.home.clone(),
                    free,
                    calm,
                    child: crate::play::child(i.1),
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    // The fishing boats: who rows out, where each boat is, bites, coming home.
    let mut landed: Vec<crate::catch::Landed> = Vec::new();
    if !law.boat_q.is_empty() {
        let told_from = events.len();
        // The folk free to come down to the quay (not at the catch's board already).
        let hands: Vec<crate::catch::Folk> = folk
            .iter()
            .map(|f| crate::catch::Folk {
                free: f.free && !law.catch.busy(f.who),
                ..f.clone()
            })
            .collect();
        let LawWorld { boats, boat_q, .. } = &mut law;
        boats.sync(boat_q.iter());
        let owners: Vec<String> = boat_q.iter().map(|(_, b)| b.owner.clone()).collect();
        let (hour, day) = (clock.hour(), clock.day());
        let fishers: Vec<(String, crate::boats::Fisher)> = residents
            .iter()
            .filter(|i| owners.contains(&i.1.id) && !i.2.dead)
            .map(|i| {
                let wd = clock.weekday(i.1.schedule.week.max(1) as u64);
                let work_left_h =
                    i.1.block_for(hour, day, wd)
                        .map(|b| &i.1.schedule.blocks[b])
                        .filter(|b| b.activity == Activity::Work)
                        .map_or(0.0, |b| {
                            (b.to as f64 - i.1.own_hour(hour, day)).rem_euclid(24.0)
                        });
                let spot =
                    i.2.spot
                        .and_then(|s| bodies.get(s).ok())
                        .map(|t| t.translation);
                (
                    i.1.id.clone(),
                    crate::boats::Fisher {
                        who: i.0,
                        spot,
                        pos: i.3.translation,
                        work_left_h,
                    },
                )
            })
            .collect();
        let ground = &w.ground;
        let water = &w.water;
        let deep = |p: DVec3| {
            let s = water.sample(p)?;
            let bed = ground.height(p).unwrap_or(s.surface_height - 1.0);
            Some((s.surface_height - bed, s.surface_height))
        };
        boats.tend(
            now,
            w.time.delta_secs_f64(),
            hour,
            clock.total_hours(),
            day,
            !raining,
            |id| fishers.iter().find(|f| f.0 == id).map(|f| f.1),
            &hands,
            &deep,
            &mut events,
        );
        for (who, name) in std::mem::take(&mut law.boats.triggers) {
            triggers.push(AnimationTrigger {
                entity: who,
                name: name.into(),
            });
        }
        law.boats.show(&mut commands);
        for (who, at, line) in std::mem::take(&mut law.boats.said) {
            law.barks.say(now, who, line, at, &mut law.noise);
        }
        for e in law.boats.let_go() {
            if let Ok(mut i) = residents.get_mut(e) {
                crate::boats::calm(i.7.as_deref_mut());
            }
        }
        // Boats come in this step: their fishers ashore with the catch.
        for ev in &events[told_from..] {
            if ev.kind != "boat" || ev.place != "in" {
                continue;
            }
            let (Some(who), Some(boat)) = (ev.actor, ev.target) else {
                continue;
            };
            let Some((landing, mooring)) = law.boats.berth(boat) else {
                continue;
            };
            let Some(id) = residents.get(who).ok().map(|i| i.1.id.clone()) else {
                continue;
            };
            landed.push(crate::catch::Landed {
                who,
                id,
                landing,
                mooring,
                fish: ev.amount.max(0.0) as u32,
            });
        }
    }
    // Landing the catch: the board at the landing, buyers come down, the net on the rack.
    if !law.catch.quiet
        && (!landed.is_empty()
            || !law.catch.stalls.is_empty()
            || !law.catch.buyers.is_empty()
            || !law.catch.nets.is_empty())
    {
        let (hour, day) = (clock.hour(), clock.day());
        let ground = &w.ground;
        let water = &w.water;
        let mut ctx = w.nav.ctx(&w.world, ground, water);
        let open = |q: DVec3| ctx.walkable(q) && !law.street.near(q, 0.2);
        law.catch.tend(
            &folk,
            &landed,
            &law.street,
            open,
            !raining,
            day,
            hour,
            clock.total_hours(),
            now,
            &mut events,
        );
        law.catch.show(&law.street, &mut commands);
        for (who, at, line) in std::mem::take(&mut law.catch.said) {
            law.barks.say(now, who, line, at, &mut law.noise);
        }
        for (who, name) in std::mem::take(&mut law.catch.triggers) {
            triggers.push(AnimationTrigger {
                entity: who,
                name: name.into(),
            });
        }
        for e in law.catch.let_go() {
            if let Ok(mut i) = residents.get_mut(e) {
                crate::catch::calm(i.7.as_deref_mut());
            }
        }
    }
    law.town.scraps.clear();
    let scraps = law.catch.scraps(now).collect::<Vec<_>>();
    law.town.scraps.extend(scraps);
    // Hand in hand: a grown-up and a child of one household walking the same way.
    {
        let walkers: Vec<crate::hands::Walker> = if law.hands.quiet {
            Vec::new()
        } else {
            residents
                .iter()
                .filter(|i| {
                    i.9.is_none_or(|n| !n.active)
                        && !i.2.dead
                        && i.2.phase == Phase::Going
                        && !i.2.run
                        // (Up on a grown-up's shoulders, it is held there.)
                        && (i.2.hold.is_none()
                            || law.hands.led(i.0).is_some_and(|p| p.riding()))
                        && i.2.alarm.is_none()
                        && i.2.fright.is_none()
                        && i.2.hue.is_none()
                        && !law.hurt.busy(i.0)
                        && !law.weddings.busy(i.0)
                        && !law.funerals.busy(i.0)
                })
                .filter_map(|(e, r, st, t, _, nav, m, ..)| {
                    Some(crate::hands::Walker {
                        who: e,
                        id: r.id.clone(),
                        pos: t.translation,
                        goal: st.target?,
                        households: r
                            .groups
                            .iter()
                            .filter(|g| g.starts_with("household."))
                            .cloned()
                            .collect(),
                        child: crate::play::child(r),
                        small: m.is_some_and(|m| m.height < crate::hands::SMALL_M),
                        height: m.map_or(1.75, |m| m.height),
                        facing: (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero(),
                        ahead: std::iter::once(t.translation)
                            .chain(nav.path.iter().take(4).copied())
                            .collect(),
                    })
                })
                .collect()
        };
        {
            let (ground, water, world) = (&w.ground, &w.water, &w.world);
            // Over what one would stand on there at about this height: a deck, a bank, the bed.
            let depth = |p: DVec3| {
                water.sample(p).map_or(0.0, |s| {
                    let floor = world.surface_height(p, p.y + 0.3, 0.6, ground);
                    (s.surface_height - floor).max(0.0) as f32
                })
            };
            law.hands.tend(&walkers, now, &depth);
        }
        for (who, name) in std::mem::take(&mut law.hands.triggers) {
            triggers.push(AnimationTrigger {
                entity: who,
                name: name.into(),
            });
        }
        // Hand in hand; or the child up on the shoulders (the grown-up holding its shins).
        let paired: Vec<(Entity, [(&str, bool); 3])> = law
            .hands
            .pairs
            .iter()
            .flat_map(|p| {
                let (j, r) = (p.joined(), p.riding());
                [
                    (
                        p.grown,
                        [
                            ("hold_hands", j),
                            ("child_on_shoulders", r),
                            ("on_shoulders", false),
                        ],
                    ),
                    (
                        p.child,
                        [
                            ("hold_hands", j),
                            ("child_on_shoulders", false),
                            ("on_shoulders", r),
                        ],
                    ),
                ]
            })
            .collect();
        for (e, params) in paired {
            if let Ok(mut i) = residents.get_mut(e)
                && let Some(an) = i.7.as_deref_mut()
            {
                for (name, on) in params {
                    let v = if on { 1.0 } else { 0.0 };
                    if an.get(name) != v {
                        an.set(name, v);
                    }
                }
            }
        }
        for e in law.hands.let_go() {
            if !law.hands.busy(e)
                && let Ok(mut i) = residents.get_mut(e)
                && let Some(an) = i.7.as_deref_mut()
            {
                for name in ["hold_hands", "child_on_shoulders", "on_shoulders"] {
                    if an.get(name) != 0.0 {
                        an.set(name, 0.0);
                    }
                }
            }
        }
    }
    // The street this step: who is walking where, for stepping round and giving way.
    if !law.passing.quiet {
        let players: Vec<(Entity, DVec3, Vec3)> = law
            .focus
            .iter()
            .filter_map(|f| {
                let at = bodies.get(f).ok()?.translation;
                let v = law.focus_moves.get(f).map_or(Vec3::ZERO, |m| m.velocity);
                Some((f, at, v))
            })
            .collect();
        law.passing.observe(
            now,
            residents
                .iter()
                .filter(|item| item.9.is_none_or(|n| !n.active) && !item.2.dead)
                .map(|(e, r, st, t, ..)| {
                    (
                        e,
                        t.translation,
                        st.phase == Phase::Going,
                        crate::passing::rank(&r.id),
                    )
                }),
            players.into_iter(),
        );
    }
    for (_, e) in order {
        let Ok((me, who, mut st, t, mut intent, mut nav, motor, mut anim, resting, _, errand)) =
            residents.get_mut(e)
        else {
            continue;
        };
        let pos = t.translation;
        // Fire: it feels the heat or sees the flames near, or someone near runs from it.
        if let Some(heat) = w.heat.as_deref()
            && now >= st.next_fire_look
        {
            st.next_fire_look = now + errands::FIRE_LOOK_S;
            let (at, hot) = errands::hottest(heat, pos);
            if hot > errands::FIRE_C || heat.sample(pos) > errands::SCORCH_C {
                match st.alarm.as_mut() {
                    Some(a) => {
                        a.burning = now;
                        if hot > errands::FIRE_C && at.distance(a.fire) > 3.0 {
                            a.fire = at;
                        }
                    }
                    None => st.alarm = Some(Alarm::new(at, now)),
                }
            }
            // It keeps an eye on the fire it knows of, wherever it stands (at the well too).
            if let Some(a) = st.alarm.as_mut() {
                let (seen, hot) = errands::hottest(heat, a.fire);
                if hot > errands::FIRE_C {
                    a.burning = now;
                    a.out = None;
                    // (Where its middle is, so all know it by the same place.)
                    let (mid, h) = errands::fire_middle(heat, seen);
                    if h > errands::FIRE_C && mid.distance(a.fire) > 0.5 {
                        a.fire = DVec3::new(mid.x, a.fire.y, mid.z);
                    }
                }
            }
        }
        // Cold a while: out. (Told once for each fire.)
        if w.heat.is_some()
            && let Some(a) = st.alarm.as_mut()
            && a.out.is_none()
            && now - a.burning > errands::OUT_S
        {
            a.out = Some(now);
            a.watch = None;
            a.goal = None;
            a.link = None;
            if a.role == FireRole::Water {
                a.step = 0;
            }
            if !fires
                .told
                .iter()
                .any(|(f, t)| f.distance(a.fire) < 12.0 && now - t < 600.0)
            {
                fires.told.push((a.fire, now));
                events.push(StoryEvent {
                    kind: "fire_out".into(),
                    actor: Some(me),
                    target: None,
                    item: String::new(),
                    place: indoors
                        .and_then(|i| i.room_at(a.fire))
                        .map(|r| r.name.clone())
                        .unwrap_or_default(),
                    amount: fires
                        .chains
                        .iter()
                        .find(|c| c.fire.distance(a.fire) < 12.0)
                        .map_or(0.0, |c| f64::from(c.throws)),
                });
            }
        }
        if st.alarm.is_none()
            && let Some(&(_, fire, _, burning)) = alarmed.iter().find(|(at, _, since, _)| {
                at.distance(pos) < errands::ALARM_PASS_M && now - since >= errands::ALARM_PASS_S
            })
        {
            let mut a = Alarm::new(fire, now);
            a.burning = burning;
            st.alarm = Some(a);
        }
        if st
            .alarm
            .is_some_and(|a| now - a.burning > errands::ALARM_END_S)
        {
            st.alarm = None;
            if let Some(an) = anim.as_deref_mut() {
                for p in ["carry", "smoke", "aghast", "draw_water", "cower"] {
                    an.set(p, 0.0);
                }
            }
        }
        // Where the mover holds it this step, if anywhere (it walks otherwise).
        let mut hold: Option<Hold> = None;
        // Its own spot is free for it to keep (one it gave up is someone else's claim now).
        if !st.spot.is_some_and(|s| released.contains(&s)) {
            claimed.retain(|&s| Some(s) != st.spot);
        }
        // A spot found again after a load (by where it is).
        if st.spot.is_none()
            && let Some(at) = st.target
            && let Some(s) = infos.iter().find(|s| s.at.distance(at) < 0.05)
            && s.taken_by.is_none_or(|by| by == me)
        {
            st.spot = Some(s.entity);
        }
        // A fire, then an errand, then the day.
        let quarry = errand.and_then(|er| {
            let q = er.whom()?.resolve(w.ids.as_deref())?;
            let at = bodies.get(q).ok()?.translation;
            let hiding = hides
                .iter()
                .map(|h| h.0)
                .find(|h| h.distance(at) <= errands::IN_HIDE_M);
            Some((q, at, hiding))
        });
        let around = Around {
            me,
            pos,
            facing: (t.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero(),
            now,
            dt: w.time.delta_secs(),
            indoors,
            sight: crate::world_model::Sight {
                world: &w.world,
                physics: None,
                ground: &w.ground,
                obscurance: None,
            },
            hides: &hides,
            wells: &wells,
            quarry,
            target: st.target,
            standing: matches!(st.phase, Phase::Idle | Phase::Using),
        };
        // Cups up, singing, how drunk.
        crate::tavern::poses(
            &law.taverns,
            me,
            now,
            law.hurt.keeps_down(me),
            anim.as_deref_mut(),
        );
        // Down hurt, leaning on a helper, limping; kneeling by one, holding one up.
        if let Some(an) = anim.as_deref_mut() {
            law.hurt.pose(me, now, an);
        }
        let emergency = st.alarm.is_some()
            || errand.is_some()
            || st.fright.is_some()
            || law.night.busy(me)
            || st.hue.is_some()
            || st.chat.is_some()
            || st.at_body.is_some()
            || law.hurt.case_of(me).is_some()
            || law.hurt.helping(me).is_some()
            || law.regards.busy(me)
            || law.notices.busy(me)
            || law.word.wary_of(me).is_some()
            || law.disguises.closing_in(me)
            || law.plays.of(me).is_some()
            || law.dances.of(me).is_some()
            || law.taverns.busy(me)
            || law.ferries.busy(me)
            || law.boats.busy(me)
            || law.stocks.busy(me)
            || law.funerals.busy(me)
            || law.weddings.busy(me)
            || law.laundry.busy(me)
            || law.fetching.busy(me)
            || law.haul.busy(me)
            || law.lamps.busy(me)
            || law.hawkers.busy(me)
            || law.chores.busy(me)
            || law.limewash.busy(me)
            || law.cookouts.busy(me)
            || law.daybench.busy(me)
            || law.alms.busy(me)
            || law.cold.busy(me)
            || law.snow.busy(me)
            || law.raising.busy(me)
            || law.storm.busy(me)
            || law.catch.busy(me)
            || law.evenings.busy(me)
            || law.showers.busy(me)
            || law.shops.busy(me)
            || law.crafts.busy(me)
            || law.busking.busy(me)
            || law.cutpurses.busy(me);
        // The law's: where the culprit is, and the guard it runs to fetch.
        let culprit_at = st
            .hue
            .and_then(|h| bodies.get(h.culprit).ok())
            .map(|t| t.translation);
        let fetch_at = st.hue.and_then(|h| match h.role {
            crate::law::HueRole::Fetch(g) => bodies.get(g).ok().map(|t| t.translation),
            _ => None,
        });
        let wanted = if let Some(wn) = crate::stocks::held_want(&law.stocks, &around) {
            // Locked in the stocks, or walked there: nothing else.
            wn
        } else if let Some(wn) = law.hurt.want(&around) {
            // Hurt and down, helped home; or seeing to one hurt.
            wn
        } else if let Some(mut alarm) = st.alarm {
            let wn = fire_want(
                who,
                &mut alarm,
                w.heat.as_deref(),
                &around,
                anim.as_deref_mut(),
                &mut triggers,
                &mut douses,
            );
            st.alarm = Some(alarm);
            wn
        } else if let Some(er) = errand {
            let mut p = std::mem::take(&mut st.errand);
            let wn = errand_want(er, &mut p, &around, &mut events);
            st.errand = p;
            wn
        } else if let Some(mut f) = st.fright {
            let wn = crate::danger::fright_want(
                &mut f,
                who,
                &around,
                &bodies,
                &mut events,
                anim.as_deref_mut(),
            );
            st.fright = Some(f);
            wn
        } else {
            // A cutpurse at it: working a crowd, running from the hue, caught.
            let mut by_law =
                crate::cutpurse::cutpurse_want(&law.cutpurses, &around, anim.as_deref_mut());
            if let Some(mut hue) = st.hue {
                by_law = crate::law::hue_want(
                    &mut hue,
                    &mut law.crimes,
                    who,
                    &around,
                    culprit_at,
                    fetch_at,
                    &mut events,
                    &mut law.barks,
                    &mut law.noise,
                    anim.as_deref_mut(),
                );
                st.hue = by_law.is_some().then_some(hue);
                if by_law.is_none() {
                    crate::law::calm(anim.as_deref_mut());
                }
            }
            let keeping =
                st.phase == Phase::Using && matches!(st.action.as_str(), "sell" | "serve");
            let by_night = if by_law.is_none() {
                crate::watch::night_want(
                    &mut law.night,
                    &around,
                    &bodies,
                    &mut events,
                    &mut law.barks,
                )
            } else {
                None
            };
            let by_law = by_law.or(by_night);
            // At a body: found it, came at the cry, views it, keens over it.
            let by_body = match st.at_body {
                Some(mut ab) if by_law.is_none() => {
                    let guard_at = match ab.role {
                        crate::dead::BodyRole::Fetch(g) => {
                            bodies.get(g).ok().map(|t| t.translation)
                        }
                        _ => None,
                    };
                    let wn = crate::dead::body_want(
                        &mut ab,
                        &law.deaths,
                        who,
                        &around,
                        guard_at,
                        &mut events,
                        &mut law.barks,
                        anim.as_deref_mut(),
                    );
                    st.at_body = wn.is_some().then_some(ab);
                    wn
                }
                _ => None,
            };
            let by_law = by_law.or(by_body);
            // Stopped to look at something half seen or heard, or gone to look.
            let by_law = by_law.or_else(|| crate::notice::notice_want(&mut law.notices, &around));
            // Half sure of a face in the watch's coat: comes up for a closer look.
            let by_law = by_law.or_else(|| crate::disguise::disguise_want(&law.disguises, &around));
            // Come up to hail one it honours; the watch following one it thinks ill of.
            let by_law = by_law.or_else(|| {
                crate::regard::regard_want(&mut law.regards, &around, &bodies, anim.as_deref_mut())
            });
            let by_word = if by_law.is_none() {
                let them = law
                    .word
                    .wary_of(me)
                    .and_then(|w| bodies.get(w.culprit).ok())
                    .map(|t| t.translation);
                crate::word::wary_want(&mut law.word, &around, them, keeping, &mut law.barks)
            } else {
                None
            };
            // A child at play.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::play::play_want(
                    &mut law.plays,
                    &around,
                    &bodies,
                    &who.id,
                    anim.as_deref_mut(),
                )
            });
            // In a brawl at the inn.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::tavern::brawl_want(
                    &mut law.taverns,
                    &around,
                    &who.id,
                    clock.day(),
                    anim.as_deref_mut(),
                    &mut triggers,
                    &mut events,
                    &mut law.barks,
                )
            });
            // At the dance.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::merry::dance_want(&mut law.dances, &around, anim.as_deref_mut())
            });
            // A funeral: walking in it, at the grave, or bowing as it passes.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::funeral::funeral_want(&law.funerals, &around, anim.as_deref_mut())
            });
            // A wedding: wed, a guest, or waving to the party as it passes.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::wedding::wedding_want(&law.weddings, &around, anim.as_deref_mut())
            });
            // Caught in a shower: running for a doorway, under the lintel, stepping out.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::showers::shower_want(&law.showers, &around, anim.as_deref_mut())
            });
            // Wash day: at the washing.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::laundry::laundry_want(&law.laundry, &around, anim.as_deref_mut())
            });
            // Fetching water: to the well, in the line, drawing, carrying it home.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::fetch::fetch_want(&law.fetching, &around, anim.as_deref_mut())
            });
            // Hauling: off the barge to the store, from the store to a doorstep.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::haul::haul_want(&law.haul, &around, anim.as_deref_mut())
            });
            // The lamplighter's round.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::lamp::lamp_want(&law.lamps, &around, anim.as_deref_mut())
            });
            // Street players: playing at the pitch, watching, giving to the hat.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::busker::busker_want(&law.busking, &around, anim.as_deref_mut())
            });
            // Street hawkers on their rounds, and those come out to buy.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::hawker::hawker_want(&law.hawkers, &around, anim.as_deref_mut())
            });
            // At a shop's board: opening, tending, shutting; looking, buying, off home.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::shops::shop_want(&law.shops, &around, anim.as_deref_mut())
            });
            // At its craft before the door, or watching one.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::crafts::craft_want(&law.crafts, &around, anim.as_deref_mut())
            });
            // Chores out of doors.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::chores::chores_want(&law.chores, &around, anim.as_deref_mut())
            });
            // Limewashing the house front.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::limewash::limewash_want(&law.limewash, &around, anim.as_deref_mut())
            });
            // Cooking the supper at the cook stand before the door.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::street::cookout_want(&law.cookouts, &around, anim.as_deref_mut())
            });
            // Out of doors of an evening.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::evening::evening_want(&law.evenings, &around, anim.as_deref_mut())
            });
            // The beggar at the church door, and one stopped to give.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::alms::alms_want(&law.alms, &around, anim.as_deref_mut())
            });
            // Out on a bench by day, the old folk.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::daybench::bench_want(&law.daybench, &around, anim.as_deref_mut())
            });
            // Warming its hands at a brazier on a cold day.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::cold::warm_want(&law.cold, &around, anim.as_deref_mut())
            });
            // At the landing with the catch: selling, buying, or at the net rack.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::catch::catch_want(&law.catch, &around, anim.as_deref_mut())
            });
            // At church on the day of rest: the pews, the altar, talk outside after.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::service::service_want(&law.service, &around, anim.as_deref_mut())
            });
            // Raising a neighbour's frame: under a timber, at the bent, watching.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::raising::raising_want(&law.raising, &around, anim.as_deref_mut())
            });
            // Making ready for a storm: the woodpile sheeted, the children called in.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::storm::storm_want(&law.storm, &around, anim.as_deref_mut())
            });
            // Out in the snow: the front swept, the snowman, snowballs.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::snow::snow_want(&law.snow, &around, anim.as_deref_mut())
            });
            // Down on the quay taking a neighbour's boat in.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::boats::moor_want(&law.boats, &around, anim.as_deref_mut())
            });
            // The town crier: crying the news, or standing round to hear it.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::crier::crier_want(&law.criers, &around, anim.as_deref_mut())
            });
            // At work in the fields: the season's work along the field.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::farming::farming_want(&law.farming, &around, anim.as_deref_mut())
            });
            // The stocks: walking a culprit there, standing round, bringing water.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::stocks::town_want(&law.stocks, &around)
            });
            // Down at the water's edge.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::waterside::waterside_want(&mut law.waterside, &around, anim.as_deref_mut())
            });
            // Round the stalls on market day.
            let by_word = by_word.or_else(|| {
                if by_law.is_some() {
                    return None;
                }
                crate::market::market_want(&mut law.markets, &around, anim.as_deref_mut())
            });
            match by_law.or(by_word).or_else(|| {
                st.chat
                    .and_then(|k| crate::chat::chat_want(k, &law.chats, &around, &bodies))
            }) {
                Some(wn) => wn,
                None => {
                    let mut day = want(who, me, &clock, raining, indoors, &infos, &claimed);
                    if st.mourning.is_some() {
                        day = mourn_want(who, me, day, clock.hour(), clock.day(), &infos, &claimed);
                    }
                    // Laid up: abed at home.
                    if law.hurt.abed(me) {
                        day = abed_want(who, me, day, clock.hour(), clock.day(), &infos, &claimed);
                    }
                    // A watch with two posts or more walks them in a ring.
                    let posts: Vec<(DVec3, Vec3)> = match day.block {
                        Some(b) if day.activity == Activity::Guard && !day.sheltering => {
                            let blk = &who.schedule.blocks[b];
                            infos
                                .iter()
                                .filter(|s| {
                                    s.spot.kind == SpotKind::Post
                                        && blk.room_matches(&s.room)
                                        && crate::watch::owns(who, &s.spot.owner)
                                })
                                .map(|s| (s.at, s.facing))
                                .collect()
                        }
                        _ => Vec::new(),
                    };
                    crate::watch::round_want(
                        &mut law.night,
                        who,
                        &around,
                        &day,
                        &posts,
                        clock.hour(),
                        &mut events,
                        &mut law.barks,
                    )
                    .unwrap_or(day)
                }
            }
        };
        // Called off from hailing: the hand comes down.
        if st.activity == Activity::Greet && wanted.activity != Activity::Greet {
            crate::chat::wave(anim.as_deref_mut(), false, crate::chat::WAVE_S);
        }
        // Called off from a body by something more pressing: up off its knees.
        if st.at_body.is_some()
            && wanted.activity != Activity::Gather
            && let Some(an) = anim.as_deref_mut()
        {
            for p in ["pray", "mourn"] {
                if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                    an.set(p, 0.0);
                }
            }
        }
        // The crowd at the stocks: a fist shaken, the other hand on the hip.
        if let Some(an) = anim.as_deref_mut() {
            let j = if wanted.activity == Activity::Jeer {
                1.0
            } else {
                0.0
            };
            if an.values.get("jeer").copied().unwrap_or(0.0) != j {
                an.set("jeer", j);
            }
        }
        // Standing about with the hands free (listening in the street, watching a show,
        // hearing the crier, a keeper with nobody at its board): arms folded or hands on the
        // hips, by its habit.
        {
            use crate::chat::{SHIFT_S, Stance, stance};
            let child = who.groups.iter().any(|g| g == "trade.child");
            let standing = matches!(st.phase, Phase::Idle | Phase::Using)
                && st.action.is_empty()
                && !st.running();
            let s = if law.chats.bare {
                Stance::Down
            } else if let Some(beat) = law.chats.listening(me) {
                stance(&who.id, child, beat)
            } else if standing
                && wanted.activity == st.activity
                && matches!(
                    wanted.activity,
                    Activity::Wander | Activity::Onlook | Activity::Hearken
                )
            {
                let off = (mix((&who.id, "beat")) % 1000) as f64 / 1000.0;
                stance(&who.id, child, (now / SHIFT_S + off) as u64)
            } else if law.shops.idle_keeper(me) {
                Stance::Hips
            } else {
                Stance::Down
            };
            crate::chat::set_stance(anim.as_deref_mut(), s);
            crate::chat::fidget(
                anim.as_deref_mut(),
                !law.chats.still && st.chat.is_none() && st.activity != Activity::Sleep,
            );
        }
        let on_round = law.night.round_of(me).is_some() && wanted.activity == Activity::Guard;
        // After dark a lantern, out of doors on the move or on watch, at the door or asking.
        {
            let out = indoors.is_none_or(|i| !i.sheltered(pos));
            let lit = crate::watch::dark(clock.hour())
                && (matches!(
                    wanted.activity,
                    Activity::Roused | Activity::Challenge | Activity::Search
                ) || (out
                    && (matches!(
                        wanted.activity,
                        Activity::Guard | Activity::Errand | Activity::Gather
                    ) || st.phase == Phase::Going)));
            crate::watch::lantern(
                &mut law.night,
                &mut commands,
                me,
                &who.id,
                lit,
                anim.as_deref_mut(),
            );
        }
        let changed = st.phase == Phase::New
            || wanted.activity != st.activity
            || ((emergency
                || on_round
                || wanted.activity == Activity::Shop
                || law.farming.busy(me)
                || law.service.busy(me))
                && wanted
                    .at
                    .zip(st.target)
                    .is_some_and(|(a, b)| a.distance(b) > 0.3))
            || wanted.block != st.block
            || wanted.sheltering != st.sheltering
            || wanted.at.is_some() != st.target.is_some()
            || (wanted.spot != st.spot && st.phase != Phase::Using)
            || st
                .spot
                .is_some_and(|s| !infos.iter().any(|i| i.entity == s));
        if changed {
            // Leave the old spot.
            if let Some(old) = st.spot.take()
                && Some(old) != wanted.spot
                && !claimed.contains(&old)
                && let Ok(mut ec) = commands.get_entity(old)
            {
                ec.remove::<SpotTaken>();
            }
            if let Some(a) = anim.as_deref_mut()
                && !st.action.is_empty()
            {
                a.set(&st.action, 0.0);
            }
            // A resident that was placed (loaded) mid-walk to this very block goes on walking.
            let resume = st.phase == Phase::New
                && st.block == wanted.block
                && st
                    .target
                    .zip(wanted.at)
                    .is_some_and(|(a, b)| a.distance(b) < 0.05);
            // Sent on an errand or out of a fire it walks (or runs) there, unless far.
            let place = skip || resting || (st.phase == Phase::New && !resume && !emergency);
            // Out of a chair or a bed, it gets up where it was before it walks off.
            st.rise = None;
            if !place
                && st.phase == Phase::Using
                && let (Some(secs), Some(at)) = (get_up_secs(&st.action), st.target)
            {
                st.rise = Some((at, yaw_of(st.facing), now + secs));
            }
            st.block = wanted.block;
            st.activity = wanted.activity;
            st.sheltering = wanted.sheltering;
            st.spot = wanted.spot;
            st.target = wanted.at;
            st.facing = wanted.facing;
            st.action = wanted.action.clone();
            st.crossing = None;
            nav.clear();
            if let Some(s) = st.spot {
                if let Ok(mut ec) = commands.get_entity(s) {
                    ec.insert(SpotTaken { by: me });
                }
                claimed.push(s);
            }
            st.phase = if st.target.is_some() {
                Phase::Going
            } else {
                Phase::Idle
            };
            // A long way to go since its block began: on the way, where its walk has got to.
            let on_the_way = st
                .target
                .filter(|_| place && !emergency)
                .and_then(|at| {
                    plan_trip(
                        who,
                        &clock,
                        st.block,
                        t.translation,
                        at,
                        motor.map_or(1.6, |m| m.walk_speed) as f64,
                        w.roads.as_deref(),
                        false,
                    )
                })
                .and_then(|tr| tr.at(clock.total_hours()).map(|p| (tr, p)));
            if let Some((tr, (p, dir))) = on_the_way {
                let y = w
                    .ground
                    .height(DVec3::new(p.x, t.translation.y, p.y))
                    .unwrap_or(t.translation.y);
                hold = Some(Hold {
                    at: DVec3::new(p.x, y, p.y),
                    yaw: yaw_of(Some(Vec3::new(dir.x as f32, 0.0, dir.y as f32))),
                    blend: 1.0,
                    walk: false,
                });
                st.phase = Phase::Going;
                st.trip = resting.then_some(tr);
            } else if place && let Some(at) = st.target {
                // Where the clock puts it, at once: nobody is looking (far, or the time was
                // skipped, or it was just spawned).
                let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
                let at = if st.spot.is_some() {
                    at
                } else {
                    ctx.nearest_walkable(at, 3.0).unwrap_or(at)
                };
                hold = Some(Hold {
                    at,
                    yaw: yaw_of(st.facing),
                    blend: 1.0,
                    walk: false,
                });
                st.phase = if st.spot.is_some() {
                    Phase::Using
                } else {
                    Phase::Idle
                };
            }
            // A body moved by a time skip goes straight into what it is doing there (in bed,
            // at the bench), not through the one-shot of getting there.
            if hold.is_some() && !resting {
                triggers.push(AnimationTrigger {
                    entity: me,
                    name: "settle".into(),
                });
            }
        } else if let Some(s) = st.spot {
            claimed.push(s);
            // Claimed again after a load (claims are not saved).
            if infos.iter().any(|i| i.entity == s && i.taken_by.is_none())
                && let Ok(mut ec) = commands.get_entity(s)
            {
                ec.insert(SpotTaken { by: me });
            }
        }
        st.look = wanted.look;
        st.run = wanted.run;
        // The cold on its body (out of doors, its hands free, away from a fire), and yawns as
        // its bed comes on.
        {
            let out = indoors.is_none_or(|ind| !ind.sheltered(pos));
            let warm = w
                .heat
                .as_deref()
                .is_some_and(|h| h.sample(pos + DVec3::Y) > crate::cold::WARM_HEAT_C)
                || law.cold.by_a_fire(&law.street, pos);
            let chill = if out && !warm && crate::cold::hands_free(st.activity) {
                crate::cold::chill_at(feels)
            } else {
                0.0
            };
            let hour = clock.hour();
            let weekday = clock.weekday(who.schedule.week.max(1) as u64);
            let bed_in = who
                .schedule
                .blocks
                .iter()
                .filter(|b| b.activity == Activity::Sleep)
                .filter(|b| b.days.is_empty() || b.days.contains(&(weekday as u8)))
                .map(|b| (f64::from(b.from) - hour).rem_euclid(24.0))
                .min_by(f64::total_cmp);
            let awake = st.activity != Activity::Sleep
                && st.alarm.is_none()
                && st.fright.is_none()
                && st.hue.is_none();
            let sleepy = awake && crate::cold::Cold::sleepy(hour, bed_in);
            law.cold.body(
                me,
                &who.id,
                chill,
                sleepy,
                now,
                w.time.delta_secs(),
                anim.as_deref_mut(),
            );
            for (who, name) in std::mem::take(&mut law.cold.triggers) {
                triggers.push(AnimationTrigger {
                    entity: who,
                    name: name.into(),
                });
            }
        }
        'body: {
            // Asleep (a drugged cup, sleeping smoke) or getting up from it: where it lies.
            if law.sleepers.holds(me) {
                hold = Some(Hold {
                    at: t.translation,
                    yaw: None,
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Hurt where it fell, or beside its helper; a helper kneeling by it.
            let pose_of = |e: Entity| {
                bodies.get(e).ok().map(|b| {
                    (
                        b.translation,
                        (b.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero(),
                    )
                })
            };
            if let Some(h) = law.hurt.hold(me, now, &pose_of) {
                hold = Some(Hold {
                    at: h.at,
                    yaw: h.yaw,
                    blend: h.blend,
                    walk: h.walk,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Up on a grown-up's shoulders (or being lifted there, or set down): on them.
            if let Some((at, yaw)) = law.hands.rider_hold(me, now, &|e| {
                bodies.get(e).ok().map(|b| (b.translation, b.rotation))
            }) {
                hold = Some(Hold {
                    at,
                    yaw: Some(yaw),
                    blend: 1.0,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Shaking hands, embracing: face to face at the greeting's distance.
            if let Some((at, yaw, blend, walk)) = law.chats.hold(me, now, t.translation.y) {
                hold = Some(Hold {
                    at,
                    yaw: Some(yaw),
                    blend,
                    walk,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Far and on its way: the clock walks it along (and once there, it is placed at its
            // spot as anyone far is: from scratch, next step). Woken, it walks on itself.
            if !resting {
                st.trip = None;
            } else if st.trip.is_none()
                && st.phase == Phase::Going
                && !emergency
                && let Some(at) = st.target
            {
                // Left behind halfway there: it goes on from where it is, from now.
                st.trip = plan_trip(
                    who,
                    &clock,
                    st.block,
                    t.translation,
                    at,
                    motor.map_or(1.6, |m| m.walk_speed) as f64,
                    w.roads.as_deref(),
                    true,
                );
            } else if let Some(tr) = &mut st.trip
                && now >= tr.next
            {
                tr.next = now + TRIP_STEP_S;
                match tr.at(clock.total_hours()) {
                    Some((p, dir)) => {
                        let y = w
                            .ground
                            .height(DVec3::new(p.x, t.translation.y, p.y))
                            .unwrap_or(t.translation.y);
                        hold = Some(Hold {
                            at: DVec3::new(p.x, y, p.y),
                            yaw: yaw_of(Some(Vec3::new(dir.x as f32, 0.0, dir.y as f32))),
                            blend: 1.0,
                            walk: false,
                        });
                    }
                    None => {
                        st.trip = None;
                        st.phase = Phase::New;
                    }
                }
            }
            if resting {
                *intent = MoveIntent::default();
                break 'body;
            }
            if let Some((at, yaw, until)) = st.rise {
                if now < until {
                    hold = Some(Hold {
                        at,
                        yaw,
                        blend: 1.0,
                        walk: false,
                    });
                    *intent = MoveIntent::default();
                    break 'body;
                }
                st.rise = None;
            }
            // At a ferry: queueing along the bank, stepping aboard or ashore, riding, hauling.
            if let Some(act) =
                law.ferries
                    .act(me, t.translation, nav.goal, st.phase == Phase::Going, now)
            {
                let haul = match act {
                    crate::ferry::FerryAct::Held {
                        at,
                        yaw,
                        walk,
                        haul,
                    } => {
                        hold = Some(Hold {
                            at,
                            yaw: Some(yaw),
                            blend: 1.0,
                            walk,
                        });
                        *intent = MoveIntent::default();
                        haul
                    }
                    crate::ferry::FerryAct::Walk { to, face } => {
                        let d = DVec3::new(to.x - t.translation.x, 0.0, to.z - t.translation.z);
                        *intent = if d.length() > 0.25 {
                            let dir = d.as_vec3().normalize_or_zero();
                            MoveIntent {
                                direction: dir * (d.length() as f32 / 0.6).clamp(0.3, 1.0),
                                look: Some(dir),
                                ..Default::default()
                            }
                        } else {
                            MoveIntent {
                                look: Some(face),
                                ..Default::default()
                            }
                        };
                        false
                    }
                };
                if let Some(an) = anim.as_deref_mut() {
                    let v = if haul { 1.0 } else { 0.0 };
                    if an.get("haul") != v {
                        an.set("haul", v);
                    }
                }
                break 'body;
            }
            if let Some(an) = anim.as_deref_mut()
                && an.get("haul") != 0.0
                && !law.boats.hauling(me)
                && !law.raising.hauling(me)
            {
                an.set("haul", 0.0);
            }
            if law.ferries.landed(me) {
                // Ashore from the punt: on from the landing.
                nav.goal = None;
            }
            // In its boat: stepping aboard or ashore, rowing, fishing over the side.
            if let Some(act) = law.boats.act(me, now) {
                hold = Some(Hold {
                    at: act.at,
                    yaw: Some(act.yaw),
                    blend: 1.0,
                    walk: act.walk,
                });
                *intent = MoveIntent::default();
                if let Some(an) = anim.as_deref_mut() {
                    for n in crate::boats::PARAMS {
                        let v = if n == act.param { 1.0 } else { 0.0 };
                        if an.get(n) != v {
                            an.set(n, v);
                        }
                    }
                    // Sitting in the boat (not stepping aboard or ashore, nor on its feet
                    // hauling in): the animation module seats a fisher over the side.
                    for (n, on) in [("in_boat", act.seated), ("haul", act.haul)] {
                        let v = if on { 1.0 } else { 0.0 };
                        if an.get(n) != v {
                            an.set(n, v);
                        }
                    }
                }
                break 'body;
            }
            if law.boats.landed(me) {
                // Ashore from the boat: off to the bench.
                nav.goal = None;
                if let Some(an) = anim.as_deref_mut() {
                    for n in ["row", "fish", "in_boat", "coil_rope", "haul"] {
                        if an.get(n) != 0.0 {
                            an.set(n, 0.0);
                        }
                    }
                }
            }
            // On its place in a walking cortege: held there, at the funeral's pace.
            if st.activity == Activity::Funeral
                && let Some((at, face)) = law.funerals.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face)),
                    blend: 0.3,
                    walk: true,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // At work in a field: along the land, or stepping on with the band.
            if st.activity == Activity::Work
                && let Some((at, face, walk)) = law.farming.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face)),
                    blend: 0.3,
                    walk,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // At its craft before the door: on its place, or down the ropewalk backward from
            // the wheel at the yarn's pace.
            if st.activity == Activity::Craft
                && let Some((at, face, walk)) = law.crafts.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Limewashing: on its place before the wall, stepping along with the fresh edge.
            if st.activity == Activity::Chore
                && let Some((at, face)) = law.limewash.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Sat out on the house's bench: on its seat.
            if st.activity == Activity::Evening
                && let Some((at, face)) = law.evenings.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // At the landing: behind the board, in the knot before it, at the net rack.
            if st.activity == Activity::Catch
                && let Some((at, face)) = law.catch.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // At church: in its pew, at the altar, in a knot before the door.
            if st.activity == Activity::Service
                && let Some((at, face)) = law.service.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // At a raising: on its place, under a timber walking it in, under a rising bent.
            if st.activity == Activity::Raising
                && let Some((at, face, walk)) = law.raising.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Making ready for a storm: at the woodpile, the stall, the door.
            if st.activity == Activity::Storm
                && let Some((at, face)) = law.storm.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Out in the snow: at its place sweeping, rolling, packing, throwing.
            if st.activity == Activity::Snow
                && let Some((at, face)) = law.snow.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // On the quay taking a boat in: at the edge, then at the bollard.
            if st.activity == Activity::Moor
                && let Some(g) = law.boats.hand_goal(me)
                && flat_dist(t.translation, g.at) < 1.2
            {
                hold = Some(Hold {
                    at: DVec3::new(g.at.x, t.translation.y, g.at.z),
                    yaw: yaw_of(Some(g.face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // At a brazier: its place in the ring, the fire before its hands.
            if st.activity == Activity::Warm
                && let Some((at, face)) = law.cold.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Bathing: off the edge into the water, swimming about, up the ladder out.
            if st.activity == Activity::Waterside
                && let Some(c) = law.waterside.swim_ctl(
                    me,
                    t.translation,
                    now,
                    w.water.sample(t.translation).map(|s| s.surface_height),
                    crate::play::child(who),
                )
            {
                use crate::waterside::SwimCtl;
                let climbing = matches!(c, SwimCtl::Hold { climb: true, .. });
                match c {
                    SwimCtl::Dash(to) => {
                        *intent = MoveIntent {
                            dash_to: Some(to),
                            look: Some(
                                (to - t.translation)
                                    .with_y(0.0)
                                    .normalize_or_zero()
                                    .as_vec3(),
                            ),
                            ..Default::default()
                        };
                    }
                    SwimCtl::Swim { dir, pace, face } => {
                        *intent = MoveIntent {
                            direction: dir * pace,
                            look: (face != Vec3::ZERO).then_some(face),
                            ..Default::default()
                        };
                    }
                    SwimCtl::Hold { at, yaw, .. } => {
                        hold = Some(Hold {
                            at,
                            yaw: Some(yaw),
                            blend: 1.0,
                            walk: false,
                        });
                        *intent = MoveIntent::default();
                    }
                }
                if let Some(an) = anim.as_deref_mut() {
                    let v = if climbing { 1.0 } else { 0.0 };
                    if an.values.get("climb").copied().unwrap_or(0.0) != v {
                        an.set("climb", v);
                    }
                }
                break 'body;
            }
            // Knelt at a bank for a drink: on its place, facing the water.
            if st.activity == Activity::Waterside
                && let Some((at, face)) = law.waterside.kneel_at(me, t.translation)
            {
                // (Down on the bank's own ground: off a step it may not have settled yet.)
                hold = Some(Hold {
                    at,
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // The beggar sat by the church door, and one at its bowl.
            if st.activity == Activity::Alms
                && let Some((at, face)) = law.alms.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Out on a bench by day: on its seat.
            if st.activity == Activity::Bench
                && let Some((at, face)) = law.daybench.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Cooking at the stand before the door: at the pot.
            if st.activity == Activity::Chore
                && let Some((at, face)) = law.cookouts.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face.as_vec3())),
                    blend: 0.3,
                    walk: false,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Walking with a wedding party: the couple, and the guests fallen in behind.
            if st.activity == Activity::Wedding
                && let Some((at, face)) = law.weddings.held(me, t.translation)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face)),
                    blend: 0.3,
                    walk: true,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // On its place in the ring: held there, stepping round with the dance.
            if st.activity == Activity::Dance
                && let Some((at, face, steps)) = law.dances.on_ring(me, t.translation, now)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face)),
                    blend: 0.3,
                    walk: steps,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            // Squared up in a brawl: held on its place, circling the other.
            if st.activity == Activity::Brawl
                && let Some((at, face)) = law.taverns.held(me, t.translation, now)
            {
                hold = Some(Hold {
                    at: DVec3::new(at.x, t.translation.y, at.z),
                    yaw: yaw_of(Some(face)),
                    blend: 0.25,
                    walk: true,
                });
                *intent = MoveIntent::default();
                break 'body;
            }
            match st.phase {
                Phase::New | Phase::Idle => {
                    // Facing what it watches (an errand's quarry, the fire), else its way.
                    let look = st
                        .look
                        .map(|l| {
                            (l - t.translation)
                                .as_vec3()
                                .with_y(0.0)
                                .normalize_or_zero()
                        })
                        .filter(|l| *l != Vec3::ZERO)
                        .or(st.facing);
                    *intent = MoveIntent {
                        look,
                        ..Default::default()
                    };
                    // In a talking circle it eases onto its exact place on the ring (it stops
                    // walking within a step or so of it), so the circle keeps its spacing.
                    if st.activity == Activity::Chat
                        && hold.is_none()
                        && let Some(at) = st.target
                        && DVec2::new(at.x - t.translation.x, at.z - t.translation.z).length() < 0.8
                    {
                        hold = Some(Hold {
                            at: DVec3::new(at.x, t.translation.y, at.z),
                            yaw: look.map(|l| (-l.x).atan2(-l.z)),
                            blend: 0.08,
                            walk: false,
                        });
                    }
                }
                Phase::Using => {
                    *intent = MoveIntent {
                        look: st.facing,
                        ..Default::default()
                    };
                    // Settle onto the spot (unless it was just put there).
                    if hold.is_none()
                        && let Some(at) = st.target
                        && st.spot.is_some()
                    {
                        hold = Some(Hold {
                            at,
                            yaw: yaw_of(st.facing),
                            blend: 0.2,
                            walk: false,
                        });
                    }
                    if let Some(a) = anim.as_deref_mut()
                        && !st.action.is_empty()
                    {
                        a.set(&st.action, 1.0);
                    }
                }
                Phase::Going => {
                    let Some(goal) = st.target else {
                        st.phase = Phase::Idle;
                        break 'body;
                    };
                    let dt = w.time.delta_secs();
                    let walk = motor.map_or(1.6, |m| m.walk_speed);
                    let run = motor.map_or(4.5, |m| m.run_speed).max(0.1);
                    // Crossing a ladder (up or down it at a ladder's pace) or a doorway (single
                    // file, at a walk), held on the line between its ends.
                    if let Some((a, b, k, secs, climb)) = st.crossing {
                        let k = (k + dt / secs.max(0.1)).min(1.0);
                        // Through a door it faces its way; on a ladder it faces the rungs (from
                        // the foot toward the top, whichever way it climbs).
                        let mut dir = (b - a).as_vec3().with_y(0.0).normalize_or_zero();
                        if climb && b.y < a.y {
                            dir = -dir;
                        }
                        hold = Some(Hold {
                            at: a.lerp(b, k as f64),
                            yaw: (dir != Vec3::ZERO).then(|| (-dir.x).atan2(-dir.z)),
                            blend: 1.0,
                            walk: !climb,
                        });
                        *intent = MoveIntent::default();
                        if climb && let Some(an) = anim.as_deref_mut() {
                            an.set("climb", if k < 1.0 { 1.0 } else { 0.0 });
                        }
                        if k >= 1.0 {
                            st.crossing = None;
                            if nav.path.len() > 1 {
                                nav.path.remove(0);
                            }
                        } else {
                            st.crossing = Some((a, b, k, secs, climb));
                        }
                        break 'body;
                    }
                    let pos = t.translation;
                    let flat = DVec2::new(goal.x - pos.x, goal.z - pos.z).length();
                    if flat < ARRIVE_M && (goal.y - pos.y).abs() < 1.0 {
                        st.phase = if st.spot.is_some() {
                            Phase::Using
                        } else {
                            Phase::Idle
                        };
                        nav.clear();
                        *intent = MoveIntent::default();
                        break 'body;
                    }
                    // A long trip: by road, the grid walking from road point to road point.
                    if st.road_for != Some(goal) {
                        st.road_for = Some(goal);
                        st.road = match w.roads.as_deref() {
                            Some(r)
                                if DVec2::new(goal.x - pos.x, goal.z - pos.z).length()
                                    > ROAD_TRIP_M =>
                            {
                                r.route(DVec2::new(pos.x, pos.z), DVec2::new(goal.x, goal.z))
                            }
                            _ => Vec::new(),
                        };
                    }
                    while let Some(&p) = st.road.first() {
                        let here = DVec2::new(pos.x, pos.z);
                        // Passed: near it, or nearer the one after it than it is.
                        let passed = here.distance(p) < ROAD_PASS_M
                            || st
                                .road
                                .get(1)
                                .is_some_and(|&q| here.distance(q) < p.distance(q));
                        if !passed {
                            break;
                        }
                        st.road.remove(0);
                    }
                    let goal = match st.road.first() {
                        Some(p) => {
                            let at = DVec3::new(p.x, pos.y, p.y);
                            DVec3::new(p.x, w.ground.height(at).unwrap_or(pos.y), p.y)
                        }
                        None => goal,
                    };
                    if nav.goal.is_none_or(|g| g.distance(goal) > 0.5)
                        || (nav.path.is_empty() && now >= st.next_plan)
                        || (nav.status == Some(PathStatus::Partial) && now >= st.next_plan)
                    {
                        let mut ctx = w
                            .nav
                            .ctx(&w.world, &w.ground, &w.water)
                            .worn(w.wear.as_deref())
                            .linked(w.links.as_deref());
                        let mut path = std::mem::take(&mut nav.path);
                        let status = ctx.find_path(pos, goal, &mut |_| 0.0, &mut path);
                        nav.path = path;
                        nav.status = Some(status);
                        nav.goal = Some(goal);
                        nav.planned_at = now;
                        st.next_plan = now + REPLAN_S;
                    }
                    let Some(next) = nav.next_waypoint(pos, 0.35) else {
                        *intent = MoveIntent::default();
                        break 'body;
                    };
                    // A ladder or a doorway from here to the next waypoint: crossed on its line.
                    let link = w.links.as_deref().and_then(|l| {
                        let (link, back) = l.at(pos, next)?;
                        let (a, b) = if back {
                            (link.b, link.a)
                        } else {
                            (link.a, link.b)
                        };
                        match link.kind {
                            NavLinkKind::Ladder => Some((a, b, true)),
                            NavLinkKind::Door => Some((a, b, false)),
                            NavLinkKind::Jump | NavLinkKind::Ferry => None,
                        }
                    });
                    // At a ferry's landing: into its queue.
                    if let Some((a, b)) = w.links.as_deref().and_then(|l| {
                        let (link, back) = l.at(pos, next)?;
                        (link.kind == NavLinkKind::Ferry).then_some(if back {
                            (link.b, link.a)
                        } else {
                            (link.a, link.b)
                        })
                    }) {
                        if !law.ferries.join(me, a, b, nav.goal, now) {
                            // Not running any more: find another way.
                            nav.goal = None;
                        }
                        *intent = MoveIntent::default();
                        break 'body;
                    }
                    // A shut door between here and the next waypoint: stop at it and open it.
                    if let Some(ind) = indoors
                        && let Some((door, d)) = door_ahead(ind, pos, next)
                        // At a doorway's link it is as near as it gets before going through.
                        && (d <= DOOR_REACH_M || link.is_some_and(|l| !l.2))
                        && let Ok((mut p, game_door)) = portals.get_mut(door)
                        && p.open < 0.6
                    {
                        if !game_door {
                            p.open = 1.0;
                        } else if st.door != Some(door) {
                            interact.write(Interact {
                                actor: me,
                                target: door,
                                from: pos,
                            });
                        }
                        st.door = Some(door);
                        *intent = MoveIntent {
                            look: Some((next - pos).as_vec3().with_y(0.0).normalize_or_zero()),
                            ..Default::default()
                        };
                        break 'body;
                    }
                    if let Some((a, b, climb)) = link
                        && DVec2::new(a.x - pos.x, a.z - pos.z).length() < 0.5
                    {
                        let pace = if climb { CLIMB_MPS } else { walk };
                        let secs = (pos.distance(b) as f32 / pace.max(0.1)).max(0.5);
                        st.crossing = Some((pos, b, 0.0, secs, climb));
                        *intent = MoveIntent::default();
                        break 'body;
                    }
                    // Through a door it opened: shut it behind it.
                    if let Some(door) = st.door
                        && let Some(ind) = indoors
                        && let Some(pe) = ind.portals.iter().find(|p| p.entity == door)
                        && pe.center.distance(pos) > 1.6
                    {
                        if let Ok((mut p, game_door)) = portals.get_mut(door) {
                            if game_door {
                                interact.write(Interact {
                                    actor: me,
                                    target: door,
                                    from: pos,
                                });
                            } else {
                                p.open = 0.0;
                            }
                        }
                        st.door = None;
                    }
                    let dir = (next - pos).as_vec3().with_y(0.0);
                    let len = dir.length();
                    // Slow down onto the spot.
                    let pace = if nav.path.len() <= 1 {
                        (len / 1.5).clamp(0.35, 1.0)
                    } else {
                        1.0
                    };
                    let mut speed = if st.run { pace } else { walk / run * pace };
                    // Walking one hurt home, or limping: their pace.
                    if law.hurt.slow(me) {
                        speed = speed.min(crate::hurt::SUPPORT_MPS / run);
                    }
                    // Home from the inn the worse for drink: slower, weaving.
                    let mut dir = dir.normalize_or_zero();
                    let drunk = law.taverns.drunk(me);
                    if drunk > 0.0 {
                        let phase = (mix((&who.id, "sway")) % 6283) as f64 / 1000.0;
                        let (turn, slow) = crate::tavern::sway(drunk, now, phase);
                        dir = Quat::from_rotation_y(turn) * dir;
                        speed *= slow;
                    }
                    // In the street: step round whoever is in the way, and give way on a
                    // narrow way to whoever is on it or there first.
                    let mut v = dir * speed * run;
                    let mut look = (len > 0.05).then_some(dir);
                    // (Walking one hurt home on its arm, it keeps its line: the street gives
                    // way to them, and it doesn't step away from the one on its arm.)
                    let leading = law.hurt.helping(me).is_some_and(|c| c.led());
                    if !law.passing.quiet && !leading {
                        let way = if law.passing.needs_scan(me, now) {
                            let mut ctx = w.nav.ctx(&w.world, &w.ground, &w.water);
                            law.passing.scan_for(me, now, pos, &nav.path, &mut ctx)
                        } else {
                            law.passing.way_from(me, pos)
                        };
                        let rank = crate::passing::rank(&who.id);
                        if let Some((wait, say)) = law.passing.give_way(me, rank, pos, way, now) {
                            st.stood_aside = true;
                            let to = DVec3::new(wait.at.x - pos.x, 0.0, wait.at.z - pos.z);
                            if to.length() > 0.3 {
                                let d = to.as_vec3().normalize_or_zero();
                                v = d * walk.min(1.2) * (to.length() as f32 / 0.8).min(1.0);
                                look = Some(d);
                            } else {
                                v = Vec3::ZERO;
                                look = Some(wait.face);
                            }
                            if say {
                                law.barks.say_quietly(
                                    now,
                                    me,
                                    crate::bark::BarkLine::AfterYou,
                                    pos,
                                );
                            }
                        } else {
                            let stalled = if now - st.stall.1 >= STALL_S {
                                let stuck = st.stall.0.distance(pos) < STALL_M;
                                st.stall = (pos, now);
                                stuck
                            } else {
                                false
                            };
                            if std::mem::take(&mut st.stood_aside) || stalled {
                                // Off its line from standing aside, or pushed against a wall
                                // in a crowd: plan from here next step.
                                nav.goal = None;
                            }
                            let on = way.is_some_and(|w| w.ahead <= 0.25);
                            v = law.passing.steer(me, pos, v, on, flat);
                            if v.length() > 0.2 {
                                look = Some(v.normalize());
                            }
                            if law.passing.thank(me, pos).is_some() {
                                law.barks.say_quietly(
                                    now,
                                    me,
                                    crate::bark::BarkLine::ThankYou,
                                    pos,
                                );
                            }
                        }
                    }
                    // Hand in hand: the grown-up at the child's pace, the child at its side.
                    v = law.hands.lead_velocity(me, v);
                    if let Some((fv, way)) = law.hands.follow_velocity(me, pos, walk * 1.4) {
                        v = fv;
                        look = way.or(look);
                    }
                    *intent = MoveIntent {
                        direction: v / run,
                        look,
                        ..Default::default()
                    };
                }
            }
        }
        st.hold = hold;
    }
    for e in events {
        story.write(e);
    }
    for t in triggers {
        anim_triggers.write(t);
    }
    for d in douses {
        douse.write(d);
    }
}

/// The nearest door ([`PortalKind::Door`]) the straight walk from `a` to `b` goes through,
/// and how far it is from `a` (meters, across).
fn door_ahead(indoors: &Indoors, a: DVec3, b: DVec3) -> Option<(Entity, f64)> {
    let mut best: Option<(Entity, f64)> = None;
    for p in &indoors.portals {
        if p.portal.kind != PortalKind::Door {
            continue;
        }
        let n = p.normal.as_dvec3();
        let (da, db) = ((a - p.center).dot(n), (b - p.center).dot(n));
        // Coming up to it: the far side of it, or the walk ends right at it.
        let crosses = (da > 0.0) != (db > 0.0);
        let near = da.abs().min(db.abs()) < 0.3;
        if !crosses && !near {
            continue;
        }
        let t = if crosses { da / (da - db) } else { 0.0 };
        let hit = a + (b - a) * t;
        let off = hit - p.center;
        let (hx, hy) = (p.axis_x.as_dvec3(), p.axis_y.as_dvec3());
        let (ux, uy) = (
            off.dot(hx) / hx.length_squared(),
            off.dot(hy) / hy.length_squared(),
        );
        if ux.abs() > 1.3 || uy.abs() > 1.6 {
            continue;
        }
        let d = DVec2::new(p.center.x - a.x, p.center.z - a.z).length();
        if best.is_none_or(|b| d < b.1) {
            best = Some((p.entity, d));
        }
    }
    best
}

/// A resident's state for `npc.days` and the page's overlay.
pub fn describe(who: &Resident, st: &ResidentState) -> serde_json::Value {
    serde_json::json!({
        "id": who.id,
        "activity": st.activity.name(),
        "sheltering": st.sheltering,
        "phase": st.phase,
        "action": st.action,
        "target": st.target.map(|p| [p.x, p.y, p.z]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_spot_but_a_games_own_has_work_for_the_hands() {
        for (kind, action) in [
            (SpotKind::Hearth, "cook"),
            (SpotKind::Workbench, "chop"),
            (SpotKind::Counter, "serve"),
            (SpotKind::Stall, "sell"),
            (SpotKind::Altar, "pray"),
            (SpotKind::Post, "watch"),
            (SpotKind::Anvil, "hammer"),
            (SpotKind::Other("loom".into()), ""),
        ] {
            assert_eq!(spot_action(&UseSpot::new(kind.clone())), action, "{kind:?}");
        }
        // The spot's own word wins.
        let mut bench = UseSpot::new(SpotKind::Workbench);
        bench.action = "saw".into();
        assert_eq!(spot_action(&bench), "saw");
        assert_eq!(get_up_secs("pray"), Some(2.0));
    }

    #[test]
    fn the_first_block_that_runs_wins() {
        let mut s = Schedule::villager("home", "inn");
        // A market on weekday 3 from 8 to 14, before the everyday work.
        s.blocks.insert(
            0,
            Block::new(8.0, 14.0, Activity::Work)
                .at([SpotKind::Stall])
                .on([3]),
        );
        assert_eq!(s.block_at(23.0, 0), Some(1));
        assert_eq!(s.block_at(3.0, 0), Some(1), "sleep wraps past midnight");
        assert_eq!(
            s.blocks[s.block_at(9.0, 0).unwrap()].kinds()[0],
            SpotKind::Anvil
        );
        assert_eq!(s.block_at(9.0, 3), Some(0), "market day");
        assert_eq!(
            s.blocks[s.block_at(19.0, 3).unwrap()].activity,
            Activity::Inn
        );
    }

    #[test]
    fn schedules_read_as_records() {
        let json = serde_json::json!({
            "blocks": [
                {"from": 22, "to": 6, "activity": "sleep"},
                {"from": 6, "to": 22, "activity": "work", "spots": ["field"], "room": ""}
            ]
        });
        let s: Schedule = serde_json::from_value(json).unwrap();
        assert_eq!(s.week, 7);
        assert_eq!(s.blocks[1].kinds(), vec![SpotKind::Field]);
        assert!(s.blocks[0].shelter_in_rain);
    }
}
