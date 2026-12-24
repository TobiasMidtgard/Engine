//! The world around the story (scripting-research.md §31): the places the player goes and has
//! been, what happens (story events, which start quests and count objectives), the people,
//! places and things a quest fills its roles with when it starts (Skyrim's aliases), who can
//! be talked to ([`Talk`]), the RPG module's state mirrored into facts, and the quests' points
//! on the UI's map.
//!
//! Places are files (`places/*.places`) until the lead's records (E1) and rooms (E3) land.
//! Events come from `story.event` (engine_rpg: take, craft, crime, skill_up, level_up) and from
//! what scripting sees itself: `kill` (engine_world's `Died`), `use` (`Interact`), `enter` and
//! `leave` (places), `talk`, `check`, `quest_done` and `quest_failed`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::time::SystemTime;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::prelude::{Name, Time};
use engine_core::registry::{ApiRegistry, TypeRegistry, call_api};
use engine_world::{Died, GameClock, Indoors, Interact, Interactable};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::story::{Problem, QuestBook, QuestDef, QuestState, StoryFacts, find_files};

/// Where place files live in the scripts folder.
pub const PLACE_FOLDER: &str = "places";
/// Game hours per real hour while there is no game clock (a 48-minute day).
pub const TIMESCALE: f64 = 30.0;
/// How often the player's place and the RPG module's facts are looked at, seconds.
const SCAN_SECS: f64 = 0.25;
/// Events kept for the console and the editor.
const LOG_LEN: usize = 60;

// ------------------------------------------------------------------------------ places

/// A place: a town, an inn, a camp, a cave mouth. Entering one is the story event `enter`
/// and marks it visited; quest roles pick places by kind, keywords and region.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceDef {
    pub id: String,
    pub name: String,
    /// town, inn, camp, cave, farm, den...
    pub kind: String,
    pub keywords: Vec<String>,
    pub region: String,
    /// Its middle: an entity's name, or `[x, y, z]`.
    pub at: Json,
    /// How far from its middle it reaches, meters (25 unless given).
    pub radius: f32,
    /// How far above and below its middle it reaches, meters (0: any height). A cellar under
    /// a room, a floor above one: `"height": 1.5` keeps them apart.
    pub height: f32,
    /// The door that shuts it, by the name `game.door` knows it: a lockup cell's barred door.
    pub door: String,
}

impl PlaceDef {
    pub fn radius_m(&self) -> f64 {
        if self.radius > 0.0 {
            self.radius as f64
        } else {
            25.0
        }
    }

    /// Whether `at` is in it, its middle at `c`.
    pub fn holds(&self, c: DVec3, at: DVec3) -> bool {
        flat(at, c) <= self.radius_m()
            && (self.height <= 0.0 || (at.y - c.y).abs() <= self.height as f64)
    }

    pub fn title(&self) -> String {
        if self.name.is_empty() {
            self.id.clone()
        } else {
            self.name.clone()
        }
    }
}

/// Something that happened, for quests to start from and count (Skyrim's Story Manager
/// events). Entities are named (`actor`, `target`), places by id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoryEvent {
    /// kill, enter, leave, use, talk, check, take, craft, crime, skill_up, level_up,
    /// quest_done, quest_failed, or a game's own.
    pub kind: String,
    pub actor: String,
    pub target: String,
    pub place: String,
    pub item: String,
    pub amount: f64,
    /// Anything else (`{"skill": "persuasion", "passed": true}`).
    pub data: Json,
    /// Game hours when it happened.
    pub at: f64,
}

impl StoryEvent {
    pub fn new(kind: &str) -> Self {
        Self {
            kind: kind.into(),
            ..Default::default()
        }
    }

    /// From `{kind, actor, target, place, item, amount, ...anything else}`.
    pub fn from_json(args: &Json) -> Result<Self, String> {
        let kind = args
            .get("kind")
            .and_then(Json::as_str)
            .filter(|k| !k.is_empty())
            .ok_or("name the event's \"kind\" (kill, take, craft, crime...)")?;
        let s = |k: &str| match args.get(k) {
            Some(Json::String(s)) => s.clone(),
            Some(Json::Null) | None => String::new(),
            Some(v) => v.to_string(),
        };
        let mut data = serde_json::Map::new();
        if let Some(o) = args.as_object() {
            for (k, v) in o {
                if !matches!(
                    k.as_str(),
                    "kind" | "actor" | "target" | "place" | "item" | "amount" | "data" | "at"
                ) {
                    data.insert(k.clone(), v.clone());
                }
            }
            if let Some(Json::Object(d)) = o.get("data") {
                data.extend(d.clone());
            }
        }
        Ok(Self {
            kind: kind.to_string(),
            actor: s("actor"),
            target: s("target"),
            place: s("place"),
            item: s("item"),
            amount: args.get("amount").and_then(Json::as_f64).unwrap_or(1.0),
            data: if data.is_empty() {
                Json::Null
            } else {
                Json::Object(data)
            },
            at: 0.0,
        })
    }

    /// A field by name, as conditions read it with `event("target")`.
    pub fn field(&self, name: &str) -> Json {
        match name {
            "" | "kind" => json!(self.kind),
            "actor" => json!(self.actor),
            "target" => json!(self.target),
            "place" => json!(self.place),
            "item" => json!(self.item),
            "amount" => json!(self.amount),
            _ => self.data.get(name).cloned().unwrap_or(Json::Null),
        }
    }

    /// One line for the console and the editor: `kill  Wolf by Player at den`.
    pub fn describe(&self) -> String {
        let mut s = self.kind.clone();
        if !self.target.is_empty() {
            s += &format!(" {}", self.target);
        }
        if !self.item.is_empty() {
            s += &format!(" {}", self.item);
        }
        if self.amount != 1.0 && self.amount != 0.0 {
            s += &format!(" ×{}", self.amount);
        }
        if !self.actor.is_empty() {
            s += &format!(" by {}", self.actor);
        }
        if !self.place.is_empty() {
            s += &format!(" at {}", self.place);
        }
        if let Some(o) = self.data.as_object() {
            for (k, v) in o {
                s += &format!(
                    " {k}={}",
                    v.as_str().map_or_else(|| v.to_string(), str::to_string)
                );
            }
        }
        s
    }
}

/// The story's world: places (and which the player has been to and is in), the dead, the
/// events waiting to be handled and the last few handled. Saved, but for the files and the
/// queue.
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoryWorld {
    /// Each place visited, with the game hour of the first visit.
    pub visited: BTreeMap<String, f64>,
    /// The places the player is in now.
    pub inside: Vec<String>,
    /// Who has died (by name): roles skip them unless they allow the dead.
    pub dead: BTreeSet<String>,
    /// What has happened, for `happened(kind, who)`: each story event's kind with its actor,
    /// its target and its place ("surrender\u{1}Old Sorrel", "room_flashover\u{1}tavern.common").
    pub happened: BTreeSet<String>,
    /// The random picks' state (roles, pools, chances), so a run replays the same way.
    pub seed: u64,
    /// What the quests' stages brought into the world (`spawn`) or put scripts on, kept
    /// there and brought back after a load ([`crate::quest_do`]).
    pub standing: Vec<crate::quest_do::Standing>,
    /// The errands the quests' stages gave people ([`crate::quest_errands`]), by person.
    pub errands: Vec<crate::quest_do::Standing>,
    /// Stage steps waiting their `after` seconds ([`crate::quest_do`]).
    pub delayed: Vec<crate::quest_do::Delayed>,
    /// People on their way out ([`crate::quest_sight`]): taken out once out of sight.
    pub leaving: Vec<crate::quest_sight::Leaving>,
    /// Who watches for the player while a stage lasts ([`crate::quest_sight`]), by person.
    pub watches: Vec<crate::quest_do::Standing>,
    #[serde(skip)]
    pub last_sight: f64,
    #[serde(skip)]
    pub next_standing: f64,
    #[serde(skip)]
    pub places: Vec<PlaceDef>,
    /// Who would name whom for a figure seen in the dark (the places files' `grudges`,
    /// [`crate::case`]).
    #[serde(skip)]
    pub grudges: Vec<crate::case::Grudge>,
    /// Who knows the way where, the carts, letters of conduct and who asks where the player is
    /// bound (the places files' `road`, [`crate::road`]).
    #[serde(skip)]
    pub road: crate::road::RoadDefs,
    /// The markets, the assize, who sells short and who forestalls (the places files' `fair`,
    /// [`crate::fair`]).
    #[serde(skip)]
    pub fair: crate::fair::FairDefs,
    /// The lodges, their false work and contracts (the places files' `guild`,
    /// [`crate::guild`]).
    #[serde(skip)]
    pub guild: crate::guild::GuildDefs,
    /// The reeve's chase: its keeper, beasts, townships and poachers (the places files'
    /// `chase`, [`crate::chase`]).
    #[serde(skip)]
    pub chase: crate::chase::ChaseDefs,
    /// Strangers: the hosts who take guests, the origins born here, where the reeve receives
    /// one (the places files' `strangers`, [`crate::stranger`]).
    #[serde(skip)]
    pub strangers: crate::stranger::StrangerDefs,
    /// The markets' toll books: who keeps them, the fence, the goods they price (the places
    /// files' `warrant`, [`crate::warrant`]).
    #[serde(skip)]
    pub warrant: crate::warrant::WarrantDefs,
    /// Fish days: the waters and whose they are, who buys fish, the fish rents and the kiddles
    /// (the places files' `fish`, [`crate::fish`]).
    #[serde(skip)]
    pub fish: crate::fish::FishDefs,
    /// Bones at the inns' tables: the tables and their keepers, the crooked pairs, the hired
    /// hands' hours (the places files' `bones`, [`crate::bones`]).
    #[serde(skip)]
    pub bones: crate::bones::BonesDefs,
    /// The healer's hands and the beast in the lanes: the healers, the reeve, the crier, the
    /// night watch, the beasts' kinds (the places files' `sick`, [`crate::sick`]).
    #[serde(skip)]
    pub sick: crate::sick::SickDefs,
    /// Wounds before the reeve, wear at the anvil: the healer who swears, the court, the
    /// tariffs, the smiths (the places files' `wounds`, [`crate::wounds`]).
    #[serde(skip)]
    pub wounds: crate::wounds::WoundsDefs,
    /// Armed in the market, the view of arms: the square, the watch, the court, the fines, the
    /// view's households (the places files' `arms`, [`crate::arms`]).
    #[serde(skip)]
    pub arms: crate::arms::ArmsDefs,
    /// Titles the Valley gives: the tithings, the brewers, the fees and fines of office (the
    /// places files' `offices`, [`crate::offices`]).
    #[serde(skip)]
    pub offices: crate::offices::OfficesDefs,
    /// After the bell: the curfew's hour, the taverns, the houses with ears, the fines (the
    /// places files' `curfew`, [`crate::curfew`]).
    #[serde(skip)]
    pub curfew: crate::curfew::CurfewDefs,
    /// The lights on the barrow: the hill-digger, the signs, the warrant, the court (the
    /// places files' `necromancer`, [`crate::necromancer`]).
    #[serde(skip)]
    pub necromancer: crate::necromancer::NecromancerDefs,
    /// The dead who walk: the dead, the household, the keeper's way and the bold's (the places
    /// files' `revenant`, [`crate::revenant`]).
    #[serde(skip)]
    pub revenant: crate::revenant::RevenantDefs,
    /// The constable's staff: the watch rota, the stocks, the hue (the places files'
    /// `constable`, [`crate::constable`]).
    #[serde(skip)]
    pub constable: crate::constable::ConstableDefs,
    /// The shrine ale: the wardens, the houses, the King, the games (the places files'
    /// `shrine_ale`, [`crate::shrine_ale`]).
    #[serde(skip)]
    pub shrine_ale: crate::shrine_ale::AleDefs,
    /// Beating the bounds: the walkers, the stations, the stone, the hedge, the neighbour
    /// (the places files' `bounds`, [`crate::bounds`]).
    #[serde(skip)]
    pub bounds: crate::bounds::BoundsDefs,
    /// The harvest: the boon, the tithe, the last sheaf, the gleaners (the places files'
    /// `harvest`, [`crate::harvest`]).
    #[serde(skip)]
    pub harvest: crate::harvest::HarvestDefs,
    /// Michaelmas: the reeve's account, the choosing and the hiring fair (the places files'
    /// `michaelmas`, [`crate::michaelmas`]).
    #[serde(skip)]
    pub michaelmas: crate::michaelmas::MichaelmasDefs,
    /// Martinmas: the pannage, rent day and the slaughter (the places files' `martinmas`,
    /// [`crate::martinmas`]).
    #[serde(skip)]
    pub martinmas: crate::martinmas::MartinmasDefs,
    /// Christmas: the Yule log, the Christmas hens, the lord's dinner and the plough (the
    /// places files' `christmas`, [`crate::christmas`]).
    #[serde(skip)]
    pub christmas: crate::christmas::ChristmasDefs,
    /// Candlemas: the candles, the meadow put in defence, the gap in the hedge and the
    /// lambing fold (the places files' `candlemas`, [`crate::candlemas`]).
    #[serde(skip)]
    pub candlemas: crate::candlemas::CandlemasDefs,
    /// Lady Day and Easter: the spring sowing, the boon harrow, the rooks and the Easter
    /// eggs (the places files' `lady_day`, [`crate::lady_day`]).
    #[serde(skip)]
    pub lady_day: crate::lady_day::LadyDayDefs,
    /// Places added at run time (`story.places {add}`), kept across file reloads.
    #[serde(skip)]
    pub added: Vec<PlaceDef>,
    #[serde(skip)]
    pub problems: Vec<(String, Problem)>,
    #[serde(skip)]
    stamps: Vec<(String, Option<(SystemTime, u64)>)>,
    #[serde(skip)]
    loaded: bool,
    #[serde(skip)]
    checked: f64,
    #[serde(skip)]
    pub queue: Vec<StoryEvent>,
    #[serde(skip)]
    pub log: VecDeque<StoryEvent>,
    #[serde(skip)]
    died: MessageCursor<Died>,
    #[serde(skip)]
    interacts: MessageCursor<Interact>,
    #[serde(skip)]
    told: MessageCursor<engine_world::StoryEvent>,
    #[serde(skip)]
    next_scan: f64,
    #[serde(skip)]
    rpg_version: Option<u64>,
    /// The facts the RPG module gave last time (one it no longer gives, an item no longer
    /// carried, reads 0 again).
    #[serde(skip)]
    rpg_keys: BTreeSet<String>,
    /// Changes whenever any of it does.
    #[serde(skip)]
    pub version: u64,
}

impl StoryWorld {
    pub fn place(&self, id: &str) -> Option<&PlaceDef> {
        self.places.iter().find(|p| p.id == id)
    }

    /// Reads the place files again if any changed (and keeps the places added at run time).
    pub fn reload(&mut self, root: &Path) {
        let files = find_files(root, PLACE_FOLDER, "places");
        let stamps: Vec<_> = files
            .iter()
            .map(|f| (f.clone(), crate::mods::stamp(root, f)))
            .collect();
        if self.loaded && stamps == self.stamps {
            return;
        }
        self.loaded = true;
        self.stamps = stamps;
        self.places.clear();
        self.grudges.clear();
        self.road = crate::road::RoadDefs::default();
        self.fair = crate::fair::FairDefs::default();
        self.guild = crate::guild::GuildDefs::default();
        self.chase = crate::chase::ChaseDefs::default();
        self.strangers = crate::stranger::StrangerDefs::default();
        self.warrant = crate::warrant::WarrantDefs::default();
        self.fish = crate::fish::FishDefs::default();
        self.bones = crate::bones::BonesDefs::default();
        self.sick = crate::sick::SickDefs::default();
        self.wounds = crate::wounds::WoundsDefs::default();
        self.arms = crate::arms::ArmsDefs::default();
        self.offices = crate::offices::OfficesDefs::default();
        self.curfew = crate::curfew::CurfewDefs::default();
        self.necromancer = crate::necromancer::NecromancerDefs::default();
        self.revenant = crate::revenant::RevenantDefs::default();
        self.constable = crate::constable::ConstableDefs::default();
        self.shrine_ale = crate::shrine_ale::AleDefs::default();
        self.bounds = crate::bounds::BoundsDefs::default();
        self.harvest = crate::harvest::HarvestDefs::default();
        self.michaelmas = crate::michaelmas::MichaelmasDefs::default();
        self.martinmas = crate::martinmas::MartinmasDefs::default();
        self.christmas = crate::christmas::ChristmasDefs::default();
        self.candlemas = crate::candlemas::CandlemasDefs::default();
        self.lady_day = crate::lady_day::LadyDayDefs::default();
        self.problems.clear();
        for f in files {
            // Whole-line `//` comments are allowed (blanked, so error lines still match).
            let text: String = crate::mods::read(root, &f)
                .unwrap_or_default()
                .lines()
                .map(|l| {
                    if l.trim_start().starts_with("//") {
                        ""
                    } else {
                        l
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            // Parsed once per file and dropped: its size doesn't matter.
            #[allow(clippy::large_enum_variant)]
            #[derive(Deserialize)]
            #[serde(untagged)]
            enum File {
                List(Vec<PlaceDef>),
                Doc {
                    places: Vec<PlaceDef>,
                    #[serde(default)]
                    grudges: Vec<crate::case::Grudge>,
                    #[serde(default)]
                    road: crate::road::RoadDefs,
                    #[serde(default)]
                    fair: crate::fair::FairDefs,
                    #[serde(default)]
                    guild: crate::guild::GuildDefs,
                    #[serde(default)]
                    chase: crate::chase::ChaseDefs,
                    #[serde(default)]
                    strangers: crate::stranger::StrangerDefs,
                    #[serde(default)]
                    warrant: crate::warrant::WarrantDefs,
                    #[serde(default)]
                    fish: crate::fish::FishDefs,
                    #[serde(default)]
                    bones: crate::bones::BonesDefs,
                    #[serde(default)]
                    sick: crate::sick::SickDefs,
                    #[serde(default)]
                    wounds: crate::wounds::WoundsDefs,
                    #[serde(default)]
                    arms: crate::arms::ArmsDefs,
                    #[serde(default)]
                    offices: crate::offices::OfficesDefs,
                    #[serde(default)]
                    curfew: crate::curfew::CurfewDefs,
                    #[serde(default)]
                    necromancer: crate::necromancer::NecromancerDefs,
                    #[serde(default)]
                    revenant: crate::revenant::RevenantDefs,
                    #[serde(default)]
                    constable: crate::constable::ConstableDefs,
                    #[serde(default)]
                    shrine_ale: crate::shrine_ale::AleDefs,
                    #[serde(default)]
                    bounds: crate::bounds::BoundsDefs,
                    #[serde(default)]
                    harvest: crate::harvest::HarvestDefs,
                    #[serde(default)]
                    michaelmas: crate::michaelmas::MichaelmasDefs,
                    #[serde(default)]
                    martinmas: crate::martinmas::MartinmasDefs,
                    #[serde(default)]
                    christmas: crate::christmas::ChristmasDefs,
                    #[serde(default)]
                    candlemas: crate::candlemas::CandlemasDefs,
                    #[serde(default)]
                    lady_day: crate::lady_day::LadyDayDefs,
                },
            }
            match serde_json::from_str::<File>(&text) {
                Ok(doc @ (File::List(_) | File::Doc { .. })) => {
                    let l = match doc {
                        File::List(l) => l,
                        File::Doc {
                            places,
                            grudges,
                            road,
                            fair,
                            guild,
                            chase,
                            strangers,
                            warrant,
                            fish,
                            bones,
                            sick,
                            wounds,
                            arms,
                            offices,
                            curfew,
                            necromancer,
                            revenant,
                            constable,
                            shrine_ale,
                            bounds,
                            harvest,
                            michaelmas,
                            martinmas,
                            christmas,
                            candlemas,
                            lady_day,
                        } => {
                            self.grudges.extend(grudges);
                            self.road.extend(road);
                            self.fair.extend(fair);
                            self.guild.extend(guild);
                            self.chase.extend(chase);
                            self.strangers.extend(strangers);
                            self.warrant.extend(warrant);
                            self.fish.extend(fish);
                            self.bones.extend(bones);
                            self.sick.extend(sick);
                            self.wounds.extend(wounds);
                            self.arms.extend(arms);
                            self.offices.extend(offices);
                            self.curfew.extend(curfew);
                            self.necromancer.extend(necromancer);
                            self.revenant.extend(revenant);
                            self.constable.extend(constable);
                            self.shrine_ale.extend(shrine_ale);
                            self.bounds.extend(bounds);
                            self.harvest.extend(harvest);
                            self.michaelmas.extend(michaelmas);
                            self.martinmas.extend(martinmas);
                            self.christmas.extend(christmas);
                            self.candlemas.extend(candlemas);
                            self.lady_day.extend(lady_day);
                            places
                        }
                    };
                    for p in l {
                        if p.id.is_empty() {
                            self.problems.push((
                                f.clone(),
                                Problem {
                                    line: 0,
                                    message: format!("a place with no \"id\" ({})", p.name),
                                },
                            ));
                        } else {
                            self.places.push(p);
                        }
                    }
                }
                Err(e) => self.problems.push((
                    f.clone(),
                    Problem {
                        line: e.line() as u32,
                        message: e.to_string(),
                    },
                )),
            }
        }
        for p in &self.added {
            self.places.retain(|q| q.id != p.id);
            self.places.push(p.clone());
        }
        self.version += 1;
    }

    /// Queues an event (handled after the scripts, this frame or the next).
    pub fn push(&mut self, mut ev: StoryEvent, hours: f64) {
        ev.at = hours;
        self.queue.push(ev);
    }

    fn remember(&mut self, ev: &StoryEvent) {
        // The item too: NPC AI's errands say what happened with the errand's name as it
        // (`happened("searched", "wardens.search")`).
        for who in [&ev.actor, &ev.target, &ev.place, &ev.item] {
            if !who.is_empty() {
                self.happened.insert(happened_key(&ev.kind, who));
            }
        }
        self.log.push_back(ev.clone());
        while self.log.len() > LOG_LEN {
            self.log.pop_front();
        }
        self.version += 1;
    }

    /// A number in 0..1 from the saved seed (splitmix64).
    pub fn random(&mut self) -> f64 {
        self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Queues a story event (from anywhere with the world).
pub fn push_event(world: &mut World, ev: StoryEvent) {
    let hours = game_hours(world);
    world
        .get_resource_or_insert_with(StoryWorld::default)
        .push(ev, hours);
}

/// The game's hour count: the game's `GameClock` when it has one, else the quest book's own
/// (game time × [`TIMESCALE`], plus waits).
pub fn game_hours(world: &World) -> f64 {
    let book = world.get_resource::<QuestBook>();
    match world.get_resource::<GameClock>() {
        Some(c) => c.total_hours() + book.map_or(0.0, |b| b.ahead),
        None => book.map_or(0.0, |b| b.hours),
    }
}

/// Passes `hours` of game time: a wait on the game's clock (its modules catch up), or the quest
/// book's own clock.
pub fn wait_hours(world: &mut World, hours: f64) {
    // The planner playing a way through: only the story's clock moves on (see QuestBook::ahead).
    if world.contains_resource::<crate::quest_play::Planning>()
        && world.contains_resource::<GameClock>()
    {
        if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
            b.hours += hours;
            b.ahead += hours;
            b.refresh_repeats();
        }
        return;
    }
    if world.contains_resource::<GameClock>()
        && let Some(mut m) = world.get_resource_mut::<Messages<engine_world::WaitRequest>>()
    {
        m.write(engine_world::WaitRequest { hours });
        // The quests see it now (the clock itself jumps next frame).
        if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
            b.hours += hours;
            b.refresh_repeats();
        }
        return;
    }
    if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
        b.hours += hours;
        b.refresh_repeats();
    }
}

// ------------------------------------------------------------------------- positions

/// The player's body (the `Interactor`).
pub fn player(world: &mut World) -> Option<Entity> {
    crate::spots::find_chooser(world, None)
}

pub fn pos_of(world: &World, e: Entity) -> Option<DVec3> {
    crate::cutscene::world_pose(world, e).map(|t| t.translation)
}

/// How far above their feet someone's position is: a character controller's body is centred on
/// it (the physics backend's capsule: the movement module's player, people who walk with one),
/// as is a capsule stand-in (the editor's); anyone else stands on theirs.
pub fn lift_of(world: &World, e: Entity) -> f64 {
    use engine_render::{MeshRef, MeshRenderer, Shape};
    if let Some(c) = world.get::<engine_world::physics::CharacterController>(e) {
        return f64::from(c.height) * 0.5;
    }
    if let Some(MeshRenderer {
        mesh: MeshRef::Shape(Shape::Capsule { radius, height, .. }),
        ..
    }) = world.get::<MeshRenderer>(e)
    {
        let scale = world
            .get::<engine_core::prelude::Transform>(e)
            .map_or(1.0, |t| f64::from(t.scale.y));
        return (f64::from(*height) * 0.5 + f64::from(*radius)) * scale;
    }
    0.0
}

/// Where someone's feet are (see [`lift_of`]).
pub fn feet_of(world: &World, e: Entity) -> Option<DVec3> {
    Some(pos_of(world, e)? - DVec3::Y * lift_of(world, e))
}

/// Puts someone with their feet at `feet`: a place's spot or a floor is where feet go, and a
/// body centred on its position set there would stand half in the floor (the player fell
/// through the tavern's upper floor that way). False when they have no Transform.
pub fn put_feet(world: &mut World, e: Entity, feet: DVec3) -> bool {
    let lift = lift_of(world, e);
    match world.get_mut::<engine_core::prelude::Transform>(e) {
        Some(mut t) => {
            t.translation = feet + DVec3::Y * lift;
            true
        }
        None => false,
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    (d.x * d.x + d.z * d.z).sqrt()
}

/// Where a place's middle is now: the room of its id when the game has built one
/// (engine_world's interiors), else its `at`.
pub fn place_center(world: &mut World, p: &PlaceDef) -> Option<DVec3> {
    if let Some(c) = crate::quest_do::room_center(world, &p.id) {
        return Some(c);
    }
    match &p.at {
        Json::String(name) => match crate::story::named(world, name) {
            Some(e) => pos_of(world, e),
            None => crate::quest_do::room_center(world, name),
        },
        Json::Array(a) => {
            let v: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
            (v.len() == 3).then(|| DVec3::new(v[0], v[1], v[2]))
        }
        // No middle given: the room of the place's id (engine_world's interiors).
        Json::Null => crate::quest_do::room_center(world, &p.id),
        _ => None,
    }
}

/// Where a role's filling is: an entity's position or a place's middle.
pub fn fill_pos(world: &mut World, f: &RoleFill) -> Option<DVec3> {
    match f.kind.as_str() {
        "entity" => {
            let e = crate::story::named(world, &f.name)?;
            pos_of(world, e)
        }
        "place" => {
            let p = world.get_resource::<StoryWorld>()?.place(&f.name)?.clone();
            place_center(world, &p)
        }
        _ => None,
    }
}

// ------------------------------------------------------------------------------- roles

/// A role a quest fills when it starts (Skyrim's alias): a person or thing in the world, a
/// place, or a value. Required roles that can't fill keep the quest from starting.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleDef {
    pub id: String,
    /// An entity's name, or a pattern with `*` ("Wolf*", "*Guard*").
    pub name: Option<String>,
    /// Registered components it must have (`{"Merchant": null}`), or their fields
    /// (`{"Trainer.rank": 3}`, `{"Trainer": {"rank": 3}}`).
    pub with: BTreeMap<String, Json>,
    /// [`Talk`] tags it must have.
    #[serde(deserialize_with = "crate::story::one_or_many")]
    pub tag: Vec<String>,
    /// Inside this place (a place role's id, or a place's id).
    #[serde(rename = "in")]
    pub inside: Option<String>,
    /// Within `radius` of the player ("player") or of another role.
    pub near: Option<String>,
    pub radius: f32,
    /// Filled from the field of the event that started the quest ("target", "place").
    pub event: Option<String>,
    /// A place instead of an entity.
    pub place: Option<PlaceFilter>,
    /// A value instead (the item a job asks for): one of these.
    pub one_of: Vec<Json>,
    /// closest (to the player; the default), random, first (by name) or farthest.
    pub pick: String,
    /// Not what filled it in the quest's last run, when something else fits (a radiant job
    /// sends you somewhere new).
    pub fresh: bool,
    pub optional: bool,
    /// While its quest runs, no other quest's role may take what fills it.
    pub reserve: bool,
    /// Allow the dead.
    pub dead: bool,
}

/// Which places a place role may take.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceFilter {
    pub id: Option<String>,
    pub kind: Option<String>,
    pub keywords: Vec<String>,
    pub region: Option<String>,
    /// `false`: only places never visited; `true`: only places visited.
    pub visited: Option<bool>,
}

/// What filled a role: an entity (by name), a place (by id) or a value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleFill {
    /// entity, place or value.
    pub kind: String,
    pub name: String,
    /// As text shows it (`{keeper}`): the entity's name, the place's name, the value.
    pub text: String,
}

/// `*` matches any run of characters (case kept).
pub fn glob(pattern: &str, s: &str) -> bool {
    if !pattern.contains('*') {
        return pattern == s;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut at = 0;
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() {
            continue;
        }
        if i == 0 {
            if !s.starts_with(p) {
                return false;
            }
            at = p.len();
        } else if i == parts.len() - 1 {
            return s.len() >= at + p.len() && s[at..].ends_with(p);
        } else {
            match s[at..].find(p) {
                Some(k) => at += k + p.len(),
                None => return false,
            }
        }
    }
    true
}

/// Whether `e` has the registered component `name` (with `fields` equal, when an object),
/// or for `"Comp.field"` whether that field equals `want`.
pub fn entity_with(world: &World, e: Entity, key: &str, want: &Json) -> bool {
    let Some(reg) = world.get_resource::<TypeRegistry>() else {
        return false;
    };
    let (comp, field) = match key.split_once('.') {
        Some((c, f)) => (c, Some(f)),
        None => (key, None),
    };
    let Some(entry) = reg.component(comp) else {
        // Talk's tags read as a component too.
        return false;
    };
    if !(entry.has)(world, e) {
        return false;
    }
    if field.is_none() && want.is_null() {
        return true;
    }
    let Some(value) = (entry.get)(world, e) else {
        return false;
    };
    let matches = |got: &Json, want: &Json| match (got, want) {
        (Json::Array(a), w) if !w.is_array() => a.contains(w),
        (g, w) => g == w || (g.as_f64().is_some() && g.as_f64() == w.as_f64()),
    };
    match field {
        Some(path) => {
            let mut v = &value;
            for k in path.split('.') {
                match v.get(k) {
                    Some(x) => v = x,
                    None => return false,
                }
            }
            matches(v, want)
        }
        None => match want.as_object() {
            Some(fields) => fields
                .iter()
                .all(|(k, w)| value.get(k).is_some_and(|g| matches(g, w))),
            None => true,
        },
    }
}

/// The names reserved by running quests' roles (other than `except`).
fn reserved(world: &World, except: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Some(book) = world.get_resource::<QuestBook>() else {
        return out;
    };
    for d in &book.defs {
        if d.id == except {
            continue;
        }
        let Some(run) = book.runs.get(&d.id) else {
            continue;
        };
        if run.state != QuestState::Active {
            continue;
        }
        for r in d.roles.iter().filter(|r| r.reserve) {
            if let Some(f) = run.roles.get(&r.id) {
                out.insert(format!("{}:{}", f.kind, f.name));
            }
        }
    }
    out
}

/// Fills a quest's roles, in order, for a start from `event` (if any). Err names the first
/// required role nothing fits, and why.
pub fn fill_roles(
    world: &mut World,
    def: &QuestDef,
    event: Option<&StoryEvent>,
) -> Result<BTreeMap<String, RoleFill>, String> {
    let mut out: BTreeMap<String, RoleFill> = BTreeMap::new();
    if def.roles.is_empty() {
        return Ok(out);
    }
    let held = reserved(world, &def.id);
    let player_at = player(world).and_then(|p| pos_of(world, p));
    // What the last run had (a `fresh` role takes something else when it can).
    let last: BTreeMap<String, String> = world
        .get_resource::<crate::story::QuestBook>()
        .and_then(|b| b.runs.get(&def.id))
        .map(|run| {
            run.roles
                .iter()
                .map(|(k, f)| (k.clone(), f.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    for r in &def.roles {
        let before = if r.fresh { last.get(&r.id) } else { None };
        match fill_one(world, r, &out, event, &held, player_at, before) {
            Some(f) => {
                out.insert(r.id.clone(), f);
            }
            None if r.optional => {}
            None => {
                return Err(format!(
                    "quest {}: nothing fits its role '{}' ({})",
                    def.id,
                    r.id,
                    describe_role(r)
                ));
            }
        }
    }
    // A role an objective goes to ("@recipient") must be somewhere: a value won't do.
    for stage in def.stage_list() {
        for o in &stage.objectives {
            let target = o.target();
            let names: Vec<&str> = match &target {
                Json::Array(a) => a.iter().filter_map(Json::as_str).collect(),
                t => t.as_str().into_iter().collect(),
            };
            for id in names.iter().filter_map(|n| n.strip_prefix('@')) {
                if let Some(f) = out.get(id)
                    && f.kind == "value"
                {
                    let names = def
                        .roles
                        .iter()
                        .find(|r| r.id == id)
                        .filter(|r| !r.one_of.is_empty())
                        .map(|r| {
                            r.one_of
                                .iter()
                                .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
                                .collect::<Vec<_>>()
                                .join(" or ")
                        })
                        .unwrap_or_else(|| f.name.clone());
                    return Err(format!(
                        "quest {}: an objective goes to its role '{id}', and no {names} is in \
                         the world",
                        def.id
                    ));
                }
            }
        }
    }
    Ok(out)
}

/// A game loaded: what was said before the load (deaths, uses, the game's story events still
/// waiting to be read) belongs to the world that was left, so the story skips it.
pub fn skip_messages_before_load(world: &mut World) {
    let died = world
        .get_resource::<Messages<Died>>()
        .map(Messages::get_cursor_current);
    let interacts = world
        .get_resource::<Messages<Interact>>()
        .map(Messages::get_cursor_current);
    let told = world
        .get_resource::<Messages<engine_world::StoryEvent>>()
        .map(Messages::get_cursor_current);
    let Some(mut sw) = world.get_resource_mut::<StoryWorld>() else {
        return;
    };
    if let Some(c) = died {
        sw.died = c;
    }
    if let Some(c) = interacts {
        sw.interacts = c;
    }
    if let Some(c) = told {
        sw.told = c;
    }
    sw.queue.clear();
    crate::bounty::after_load(world);
    crate::bout::after_load(world);
    crate::disguise::after_load(world);
    crate::case::after_load(world);
    crate::rumour::after_load(world);
    crate::purge::after_load(world);
    crate::companion::after_load(world);
    crate::road::after_load(world);
    crate::fair::after_load(world);
    crate::guild::after_load(world);
    crate::chase::after_load(world);
    crate::stranger::after_load(world);
    crate::warrant::after_load(world);
    crate::fish::after_load(world);
    crate::bones::after_load(world);
    crate::sick::after_load(world);
    crate::wounds::after_load(world);
}

/// Optional roles nothing fitted when the quest started, filled once something fits (a stage
/// spawned the innkeeper its role asks for, so `"@innkeeper"` names them from then on). Roles
/// filled from the starting event stay as they were.
pub fn fill_late(world: &mut World, quest: &str) {
    let Some((def, mut filled)) = world.get_resource::<QuestBook>().and_then(|b| {
        let run = b.runs.get(quest)?;
        (run.state == QuestState::Active).then(|| (b.def(quest).cloned(), run.roles.clone()))
    }) else {
        return;
    };
    let Some(def) = def else {
        return;
    };
    let open: Vec<RoleDef> = def
        .roles
        .iter()
        .filter(|r| r.optional && r.event.is_none() && !filled.contains_key(&r.id))
        .cloned()
        .collect();
    if open.is_empty() {
        return;
    }
    let held = reserved(world, quest);
    let player_at = player(world).and_then(|p| pos_of(world, p));
    let mut changed = false;
    for r in &open {
        if let Some(f) = fill_one(world, r, &filled, None, &held, player_at, None)
            && f.kind != "value"
        {
            filled.insert(r.id.clone(), f);
            changed = true;
        }
    }
    if changed
        && let Some(mut b) = world.get_resource_mut::<QuestBook>()
        && let Some(run) = b.runs.get_mut(quest)
    {
        run.roles = filled;
    }
}

/// What a role asks for, in words.
pub fn describe_role(r: &RoleDef) -> String {
    let mut parts = Vec::new();
    if let Some(e) = &r.event {
        parts.push(format!("the event's {e}"));
    }
    if let Some(n) = &r.name {
        parts.push(format!("named {n}"));
    }
    for (k, v) in &r.with {
        if v.is_null() {
            parts.push(format!("with {k}"));
        } else {
            parts.push(format!("{k} = {v}"));
        }
    }
    if !r.tag.is_empty() {
        parts.push(format!("tagged {}", r.tag.join(", ")));
    }
    if let Some(p) = &r.place {
        let mut s = String::from("a place");
        if let Some(id) = &p.id {
            s += &format!(" {id}");
        }
        if let Some(k) = &p.kind {
            s += &format!(" of kind {k}");
        }
        if !p.keywords.is_empty() {
            s += &format!(" with {}", p.keywords.join(", "));
        }
        if let Some(rg) = &p.region {
            s += &format!(" in {rg}");
        }
        match p.visited {
            Some(false) => s += " never visited",
            Some(true) => s += " visited",
            None => {}
        }
        parts.push(s);
    }
    if let Some(i) = &r.inside {
        parts.push(format!("in {i}"));
    }
    if let Some(n) = &r.near {
        parts.push(format!("within {} m of {n}", r.radius_or(30.0)));
    }
    if !r.one_of.is_empty() {
        parts.push(format!("one of {} values", r.one_of.len()));
    }
    if parts.is_empty() {
        "anything".into()
    } else {
        parts.join(", ")
    }
}

impl RoleDef {
    fn radius_or(&self, d: f32) -> f32 {
        if self.radius > 0.0 { self.radius } else { d }
    }

    pub fn is_place(&self) -> bool {
        self.place.is_some()
    }
}

fn fill_one(
    world: &mut World,
    r: &RoleDef,
    filled: &BTreeMap<String, RoleFill>,
    event: Option<&StoryEvent>,
    held: &BTreeSet<String>,
    player_at: Option<DVec3>,
    before: Option<&String>,
) -> Option<RoleFill> {
    // From the event.
    if let Some(field) = &r.event {
        let v = event?.field(field);
        let name = v.as_str().map_or_else(|| v.to_string(), str::to_string);
        if name.is_empty() || v.is_null() {
            return None;
        }
        let place = r.is_place()
            || world
                .get_resource::<StoryWorld>()
                .is_some_and(|w| w.place(&name).is_some() && field == "place");
        if place {
            let text = world
                .get_resource::<StoryWorld>()
                .and_then(|w| w.place(&name).map(PlaceDef::title))
                .unwrap_or_else(|| name.clone());
            return Some(RoleFill {
                kind: "place".into(),
                name,
                text,
            });
        }
        let kind = if crate::story::named(world, &name).is_some() {
            "entity"
        } else {
            "value"
        };
        return Some(RoleFill {
            kind: kind.into(),
            text: name.clone(),
            name,
        });
    }
    // A value (an entity's or a place's name when one is called that). When some of the list
    // are in the world, only those: a letter for the Keeper or the Captain goes to one who is
    // here.
    if !r.one_of.is_empty() {
        let mut list: Vec<String> = r
            .one_of
            .iter()
            .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
            .collect();
        let found: Vec<String> = list
            .iter()
            .filter(|n| {
                world
                    .get_resource::<StoryWorld>()
                    .is_some_and(|w| w.place(n).is_some())
                    || crate::story::named(world, n).is_some()
            })
            .cloned()
            .collect();
        if !found.is_empty() {
            list = found;
        }
        if let Some(b) = before
            && list.iter().any(|v| v != b)
        {
            list.retain(|v| v != b);
        }
        let i = if r.pick == "first" {
            0
        } else {
            let mut w = world.get_resource_or_insert_with(StoryWorld::default);
            ((w.random() * list.len() as f64) as usize).min(list.len() - 1)
        };
        let name = list.swap_remove(i);
        let place = world
            .get_resource::<StoryWorld>()
            .and_then(|w| w.place(&name).map(PlaceDef::title));
        let (kind, text) = match place {
            Some(t) => ("place", t),
            None if crate::story::named(world, &name).is_some() => ("entity", name.clone()),
            None => ("value", name.clone()),
        };
        return Some(RoleFill {
            kind: kind.into(),
            name,
            text,
        });
    }
    // Where it must be: inside a place, near something.
    let inside = match &r.inside {
        Some(id) => {
            let pid = match filled.get(id) {
                Some(f) if f.kind == "place" => f.name.clone(),
                Some(_) => return None,
                None => id.clone(),
            };
            let p = world.get_resource::<StoryWorld>()?.place(&pid)?.clone();
            Some((place_center(world, &p)?, p.radius_m()))
        }
        None => None,
    };
    let near = match &r.near {
        Some(n) if n == "player" => Some((player_at?, r.radius_or(30.0) as f64)),
        Some(n) => {
            let f = filled.get(n)?.clone();
            Some((fill_pos(world, &f)?, r.radius_or(30.0) as f64))
        }
        None => None,
    };
    let fits = |at: Option<DVec3>| {
        inside.is_none_or(|(c, rad)| at.is_some_and(|a| flat(a, c) <= rad))
            && near.is_none_or(|(c, rad)| at.is_some_and(|a| flat(a, c) <= rad))
    };
    // (name, text, where) for every candidate that passes.
    let mut cands: Vec<(String, String, Option<DVec3>, bool)> = Vec::new();
    if let Some(pf) = &r.place {
        let places = world
            .get_resource::<StoryWorld>()
            .map(|w| (w.places.clone(), w.visited.clone()))
            .unwrap_or_default();
        for p in &places.0 {
            let ok = pf.id.as_ref().is_none_or(|id| id == &p.id)
                && pf.kind.as_ref().is_none_or(|k| k == &p.kind)
                && pf.region.as_ref().is_none_or(|rg| rg == &p.region)
                && pf.keywords.iter().all(|k| p.keywords.contains(k))
                && pf.visited.is_none_or(|v| v == places.1.contains_key(&p.id))
                && !held.contains(&format!("place:{}", p.id));
            if !ok {
                continue;
            }
            let at = place_center(world, p);
            if fits(at) {
                cands.push((p.id.clone(), p.title(), at, places.1.contains_key(&p.id)));
            }
        }
    } else {
        let dead = world
            .get_resource::<StoryWorld>()
            .map(|w| w.dead.clone())
            .unwrap_or_default();
        let named: Vec<(Entity, String)> = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .map(|(e, n)| (e, n.as_str().to_string()))
            .collect();
        for (e, n) in named {
            if r.name.as_ref().is_some_and(|p| !glob(p, &n))
                || (!r.dead && dead.contains(&n))
                || held.contains(&format!("entity:{n}"))
                || !r.with.iter().all(|(k, v)| entity_with(world, e, k, v))
                || !r
                    .tag
                    .iter()
                    .all(|t| world.get::<Talk>(e).is_some_and(|k| k.tags.contains(t)))
            {
                continue;
            }
            // Something must say what it is: a name pattern, components or tags.
            if r.name.is_none() && r.with.is_empty() && r.tag.is_empty() {
                continue;
            }
            let at = pos_of(world, e);
            if fits(at) {
                cands.push((n.clone(), n, at, false));
            }
        }
    }
    if cands.is_empty() {
        return None;
    }
    if let Some(b) = before
        && cands.iter().any(|c| &c.0 != b)
    {
        cands.retain(|c| &c.0 != b);
    }
    cands.sort_by(|a, b| a.0.cmp(&b.0));
    cands.dedup_by(|a, b| a.0 == b.0);
    let dist = |c: &(String, String, Option<DVec3>, bool)| match (player_at, c.2) {
        (Some(p), Some(a)) => flat(p, a),
        _ => f64::MAX,
    };
    let pick = match r.pick.as_str() {
        "first" => 0,
        "random" => {
            let mut w = world.get_resource_or_insert_with(StoryWorld::default);
            ((w.random() * cands.len() as f64) as usize).min(cands.len() - 1)
        }
        "farthest" => (0..cands.len())
            .max_by(|&a, &b| dist(&cands[a]).total_cmp(&dist(&cands[b])))
            .unwrap_or(0),
        _ => (0..cands.len())
            .min_by(|&a, &b| dist(&cands[a]).total_cmp(&dist(&cands[b])))
            .unwrap_or(0),
    };
    let (name, text, _, _) = cands.swap_remove(pick);
    Some(RoleFill {
        kind: if r.is_place() { "place" } else { "entity" }.into(),
        name,
        text,
    })
}

/// `{role}` in `text` replaced by what filled it.
pub fn fill_text(text: &str, roles: &BTreeMap<String, RoleFill>) -> String {
    if roles.is_empty() || !text.contains('{') {
        return text.to_string();
    }
    let mut out = text.to_string();
    for (id, f) in roles {
        out = out.replace(&format!("{{{id}}}"), &f.text);
    }
    out
}

// ------------------------------------------------------------------------------- talk

/// Someone (or something) the player can talk to: pressing the `interact` key on it starts its
/// conversation in the UI's conversation screen, with it as the conversation's owner. With no
/// `path`, `dialogue/shared/talk.yarn` greets and lists the topics that fit it.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Talk {
    /// The `.yarn` file (`"dialogue/innkeeper"`); empty for the shared one.
    pub path: String,
    /// Where it starts ("Talk" in the shared file, else "Start").
    pub node: String,
    /// What they are, for topics (`speaker_tag("innkeeper")`) and quest roles (`tag`).
    pub tags: Vec<String>,
    /// The prompt's verb.
    pub verb: String,
}

impl Default for Talk {
    fn default() -> Self {
        Self {
            path: String::new(),
            node: String::new(),
            tags: Vec::new(),
            verb: "Talk".into(),
        }
    }
}

pub const SHARED_FOLDER: &str = "dialogue/shared";
pub const SHARED_TALK: &str = "dialogue/shared/talk";

impl Talk {
    /// The file and node its conversation starts at.
    pub fn start(&self) -> (String, String) {
        if self.path.is_empty() {
            (
                SHARED_TALK.into(),
                if self.node.is_empty() {
                    "Talk".into()
                } else {
                    self.node.clone()
                },
            )
        } else {
            (
                self.path.clone(),
                if self.node.is_empty() {
                    "Start".into()
                } else {
                    self.node.clone()
                },
            )
        }
    }
}

/// Starts a conversation with `e` (its [`Talk`]), unless one with it is going. Returns its id.
pub fn talk_to(world: &mut World, e: Entity) -> Result<Option<u64>, String> {
    let Some(talk) = world.get::<Talk>(e).cloned() else {
        return Err("it has no Talk component".into());
    };
    let name = world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default();
    let going = world
        .get_resource::<crate::story::StoryRuns>()
        .is_some_and(|r| {
            r.runs
                .iter()
                .any(|x| !x.done && !x.bark && !name.is_empty() && x.owner == name)
        });
    if going {
        return Ok(None);
    }
    let (path, node) = talk.start();
    let id = crate::with_runtime(world, |world, rt, _| {
        let _lent = crate::access::lend_world(&rt.lua, world);
        let d: mlua::Table = rt.lua.globals().get("dialogue")?;
        let f: mlua::Function = d.get("start")?;
        let opts = rt.lua.create_table()?;
        opts.set("owner", crate::entity::EntityRef(e))?;
        let h: mlua::Table = f.call((path, node, opts))?;
        h.get::<u64>("id")
    })?
    .map_err(|e| e.to_string())?;
    let mut ev = StoryEvent::new("talk");
    ev.target = name;
    push_event(world, ev);
    Ok(Some(id))
}

/// Gives every [`Talk`] without an `Interactable` one (its verb).
fn offer_talk(world: &mut World) {
    let bare: Vec<(Entity, String)> = world
        .query_filtered::<(Entity, &Talk), Without<Interactable>>()
        .iter(world)
        .map(|(e, t)| (e, t.verb.clone()))
        .collect();
    for (e, verb) in bare {
        let verb = if verb.is_empty() { "Talk".into() } else { verb };
        world
            .entity_mut(e)
            .insert(Interactable::new(verb).reach(2.5));
    }
}

// ----------------------------------------------------------------------- each frame

/// The story clock moves on: the game's `GameClock` when it has one, else game time ×
/// [`TIMESCALE`].
pub fn advance_clock(world: &mut World) {
    if let Some(h) = world
        .get_resource::<GameClock>()
        .map(GameClock::total_hours)
    {
        if let Some(mut book) = world.get_resource_mut::<QuestBook>()
            && (book.hours - h - book.ahead).abs() > 1e-9
        {
            book.hours = h + book.ahead;
        }
        return;
    }
    let dt = world
        .get_resource::<Time>()
        .map(|t| t.delta_secs_f64())
        .unwrap_or(0.0);
    if let Some(mut book) = world.get_resource_mut::<QuestBook>() {
        book.hours += dt * TIMESCALE / 3600.0;
    }
}

/// Looks at the player's place now (not waiting for the next scan).
pub fn scan_now(world: &mut World) {
    if let Some(mut sw) = world.get_resource_mut::<StoryWorld>() {
        sw.next_scan = 0.0;
    }
    gather(world);
}

/// Before the quests' tick: the place files, deaths and uses as events, the player's place,
/// talking, and the RPG module's facts.
pub fn gather(world: &mut World) {
    let root = crate::scripts_root(world);
    let now = world
        .get_resource::<Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0);
    let hours = game_hours(world);
    let mut sw = world.remove_resource::<StoryWorld>().unwrap_or_default();
    if now - sw.checked >= 0.5 || !sw.loaded {
        sw.checked = now;
        sw.reload(&root);
    }
    // Deaths: `kill` events, and the dead remembered.
    let deaths: Vec<Died> = match world.get_resource::<Messages<Died>>() {
        Some(m) => sw.died.read(m).copied().collect(),
        None => Vec::new(),
    };
    for d in deaths {
        let victim = name_of(world, d.entity);
        if !victim.is_empty() {
            sw.dead.insert(victim.clone());
        }
        let mut ev = StoryEvent::new("kill");
        ev.target = victim;
        ev.actor = d.killer.map(|k| name_of(world, k)).unwrap_or_default();
        // Where it fell (else where the player is).
        ev.place = pos_of(world, d.entity)
            .and_then(|p| place_around(world, &sw, p))
            .or_else(|| sw.inside.last().cloned())
            .unwrap_or_default();
        ev.data = json!({ "cause": format!("{:?}", d.cause).to_lowercase() });
        sw.push(ev, hours);
    }
    // Uses: `use` events, and conversations with what can be talked to.
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => sw.interacts.read(m).copied().collect(),
        None => Vec::new(),
    };
    let mut talks = Vec::new();
    for u in uses {
        if world.get::<Talk>(u.target).is_some() {
            talks.push(u.target);
            continue;
        }
        let mut ev = StoryEvent::new("use");
        ev.target = name_of(world, u.target);
        ev.actor = name_of(world, u.actor);
        ev.place = sw.inside.last().cloned().unwrap_or_default();
        sw.push(ev, hours);
    }
    // What other modules say happened (engine_rpg: take, crime, buy, sell, learn...).
    let told: Vec<engine_world::StoryEvent> =
        match world.get_resource::<Messages<engine_world::StoryEvent>>() {
            Some(m) => sw.told.read(m).cloned().collect(),
            None => Vec::new(),
        };
    for t in told {
        let mut ev = StoryEvent::new(&t.kind);
        ev.actor = t.actor.map(|e| name_of(world, e)).unwrap_or_default();
        ev.target = t.target.map(|e| name_of(world, e)).unwrap_or_default();
        ev.item = t.item;
        ev.place = if t.place.is_empty() {
            sw.inside.last().cloned().unwrap_or_default()
        } else {
            t.place
        };
        ev.amount = t.amount;
        sw.push(ev, hours);
    }
    let scan = now >= sw.next_scan;
    if scan {
        sw.next_scan = now + SCAN_SECS;
        scan_places(world, &mut sw, hours);
    }
    world.insert_resource(sw);
    offer_talk(world);
    for e in talks {
        if let Err(err) = talk_to(world, e) {
            engine_core::log::warn!("talk: {err}");
        }
    }
    if scan {
        pull_rpg_facts(world);
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default()
}

/// Whether the entity of that name (`"player"`: the player) is in a place: in its room
/// (engine_world's interiors) when there is a room of that name, else within its radius.
pub fn at_place(world: &mut World, name: &str, place: &str) -> bool {
    let e = if name.eq_ignore_ascii_case("player") {
        player(world)
    } else {
        crate::story::named(world, name)
    };
    let Some(at) = e.and_then(|e| pos_of(world, e)) else {
        return false;
    };
    if let Some(room) = world.get_resource::<Indoors>().and_then(|i| i.room(place)) {
        return room.contains(at);
    }
    let Some(p) = world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.place(place).cloned())
    else {
        return false;
    };
    place_center(world, &p).is_some_and(|c| p.holds(c, at))
}

/// The places the player is in: `enter` and `leave` events, visits.
/// The smallest place around a point: a room, else the place file entry of least radius.
pub fn place_around(world: &mut World, sw: &StoryWorld, at: DVec3) -> Option<String> {
    if let Some(room) = world
        .get_resource::<Indoors>()
        .and_then(|i| i.room_at(at).map(|r| r.name.clone()))
        .filter(|n| !n.is_empty())
    {
        return Some(room);
    }
    let mut best: Option<(f64, String)> = None;
    for p in &sw.places {
        if let Some(c) = place_center(world, p)
            && p.holds(c, at)
            && best.as_ref().is_none_or(|(r, _)| p.radius_m() < *r)
        {
            best = Some((p.radius_m(), p.id.clone()));
        }
    }
    best.map(|(_, id)| id)
}

fn scan_places(world: &mut World, sw: &mut StoryWorld, hours: f64) {
    let rooms = world.contains_resource::<Indoors>();
    if sw.places.is_empty() && sw.inside.is_empty() && !rooms {
        return;
    }
    let Some(at) = player(world).and_then(|p| pos_of(world, p)) else {
        return;
    };
    let mut now_in = Vec::new();
    let room = world
        .get_resource::<Indoors>()
        .and_then(|i| i.room_at(at).map(|r| r.name.clone()))
        .filter(|n| !n.is_empty());
    // Larger places first, so the last is the one the player is most precisely in.
    let mut around: Vec<(f64, String)> = Vec::new();
    for p in sw.places.clone() {
        // A place that is a room is in by the room (below), not by its radius.
        if world
            .get_resource::<Indoors>()
            .is_some_and(|i| i.room(&p.id).is_some())
        {
            continue;
        }
        if let Some(c) = place_center(world, &p)
            && p.holds(c, at)
        {
            around.push((p.radius_m(), p.id.clone()));
        }
    }
    around.sort_by(|a, b| b.0.total_cmp(&a.0));
    now_in.extend(around.into_iter().map(|(_, id)| id));
    // The room the player is in (engine_world's interiors) is a place too, by its name, and
    // the most precise one.
    now_in.extend(room);
    for id in sw.inside.clone() {
        if !now_in.contains(&id) {
            let mut ev = StoryEvent::new("leave");
            ev.place = id;
            sw.push(ev, hours);
        }
    }
    for id in &now_in {
        if !sw.inside.contains(id) {
            let mut ev = StoryEvent::new("enter");
            ev.place = id.clone();
            ev.data = json!({ "first": !sw.visited.contains_key(id) });
            sw.push(ev, hours);
            sw.visited.entry(id.clone()).or_insert(hours);
        }
    }
    if now_in != sw.inside {
        sw.inside = now_in;
        sw.version += 1;
    }
}

/// The key of `kind` happening to or by `who` (or at a place) in [`StoryWorld::happened`].
pub fn happened_key(kind: &str, who: &str) -> String {
    format!("{kind}\u{1}{who}")
}

/// Whether a story event of `kind` has happened with `who` as its actor, its target or its
/// place (`"Bandit*"` matches any name that starts so).
pub fn has_happened(sw: &StoryWorld, kind: &str, who: &str) -> bool {
    if !who.ends_with('*') {
        return sw.happened.contains(&happened_key(kind, who));
    }
    let prefix = happened_key(kind, "");
    sw.happened
        .range(prefix.clone()..)
        .take_while(|k| k.starts_with(&prefix))
        .any(|k| glob(who, &k[prefix.len()..]))
}

/// The RPG module's state as facts (`rpg.facts`: skill_*, attr_*, level, chits, ...), when it
/// is there and has changed.
pub fn pull_rpg_facts(world: &mut World) {
    let has = world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get("rpg.facts").is_some());
    if !has {
        return;
    }
    let out = match call_api(world, "rpg.facts", json!({})) {
        Ok(o) => o,
        Err(e) => {
            engine_core::log::warn!("rpg.facts: {e}");
            return;
        }
    };
    let version = out.get("version").and_then(Json::as_u64);
    let mut sw = world.get_resource_or_insert_with(StoryWorld::default);
    if version.is_some() && version == sw.rpg_version {
        return;
    }
    sw.rpg_version = version;
    let Some(facts) = out.get("facts").and_then(Json::as_object).cloned() else {
        return;
    };
    let keys: BTreeSet<String> = facts.keys().cloned().collect();
    let gone: Vec<String> = sw.rpg_keys.difference(&keys).cloned().collect();
    sw.rpg_keys = keys;
    let mut f = world.get_resource_or_insert_with(StoryFacts::default);
    for (k, v) in facts {
        f.set(&k, v);
    }
    // `has_kits_case` once the case is handed over: 0, not the last count.
    for k in gone {
        f.set(&k, json!(0));
    }
}

/// Takes the events waiting (to be handled now), remembering them in the log.
pub fn take_events(world: &mut World) -> Vec<StoryEvent> {
    let Some(mut sw) = world.get_resource_mut::<StoryWorld>() else {
        return Vec::new();
    };
    let evs = std::mem::take(&mut sw.queue);
    for e in &evs {
        sw.remember(e);
    }
    evs
}

// --------------------------------------------------------------------------------- map

/// Ties the world to the UI's map (degrees on a planet): north is +Z, east +X.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MapLink {
    pub planet: String,
    /// Where the world's origin is on the map.
    pub lon: f64,
    pub lat: f64,
    pub meters_per_degree: f64,
    /// Keep the player's place and heading on the map too.
    pub follow: bool,
}

impl Default for MapLink {
    fn default() -> Self {
        Self {
            planet: String::new(),
            lon: 0.0,
            lat: 0.0,
            meters_per_degree: 111_000.0,
            follow: true,
        }
    }
}

impl MapLink {
    pub fn lon_lat(&self, p: DVec3) -> (f64, f64) {
        let m = self.meters_per_degree.max(1.0);
        (self.lon + p.x / m, self.lat + p.z / m)
    }
}

/// The map points the quests put up (`quest_<quest>_<n>`), and where they were put.
#[derive(Resource, Debug, Default)]
pub struct QuestPois {
    pub shown: BTreeMap<String, (DVec3, String)>,
    next: f64,
}

/// The map's POI id for a quest's objective.
pub fn poi_id(quest: &str, objective: usize) -> String {
    format!("quest_{quest}_{objective}")
}

/// Puts the quests' objectives on the UI's map (and keeps the player there) when the world is
/// tied to it (`story.settings {map}`).
pub fn sync_map(world: &mut World, want: &[(String, String, String, DVec3)]) {
    let Some(link) = world
        .get_resource::<crate::story::StorySettings>()
        .and_then(|s| s.map.clone())
    else {
        return;
    };
    let has = |world: &World, n: &str| {
        world
            .get_resource::<ApiRegistry>()
            .is_some_and(|r| r.get(n).is_some())
    };
    if !has(world, "map.add_poi") {
        return;
    }
    let now = world
        .get_resource::<Time>()
        .map(|t| t.elapsed_secs_f64())
        .unwrap_or(0.0);
    let mut pois = world.remove_resource::<QuestPois>().unwrap_or_default();
    if now < pois.next && pois.shown.len() == want.len() {
        world.insert_resource(pois);
        return;
    }
    pois.next = now + 0.5;
    for (id, title, quest, at) in want {
        let moved = pois
            .shown
            .get(id)
            .is_none_or(|(p, t)| p.distance(*at) > 2.0 || t != title);
        if !moved {
            continue;
        }
        let (lon, lat) = link.lon_lat(*at);
        let args = json!({
            "planet": link.planet, "id": id, "name": title, "kind": "quest",
            "lon": lon, "lat": lat, "description": quest,
        });
        match call_api(world, "map.add_poi", args) {
            Ok(_) => {
                pois.shown.insert(id.clone(), (*at, title.clone()));
            }
            Err(e) => {
                engine_core::log::warn!("quest map point {id}: {e}");
                pois.shown.insert(id.clone(), (*at, title.clone()));
            }
        }
    }
    let gone: Vec<String> = pois
        .shown
        .keys()
        .filter(|k| !want.iter().any(|w| &w.0 == *k))
        .cloned()
        .collect();
    if !gone.is_empty() {
        remove_pois(world, &gone);
        for g in gone {
            pois.shown.remove(&g);
        }
    }
    if link.follow && has(world, "map.set_player") {
        follow_player(world, &link);
    }
    world.insert_resource(pois);
}

/// Takes map points off the UI's map (it has no call for that: through its registered
/// resource).
fn remove_pois(world: &mut World, ids: &[String]) {
    let Some(entry) = world
        .get_resource::<TypeRegistry>()
        .and_then(|r| r.resource("MapData").cloned())
    else {
        return;
    };
    let Some(mut data) = (entry.get)(world) else {
        return;
    };
    let mut changed = false;
    if let Some(systems) = data.get_mut("systems").and_then(Json::as_array_mut) {
        for s in systems {
            if let Some(planets) = s.get_mut("planets").and_then(Json::as_array_mut) {
                for p in planets {
                    if let Some(list) = p.get_mut("pois").and_then(Json::as_array_mut) {
                        let n = list.len();
                        list.retain(|q| {
                            !q.get("id")
                                .and_then(Json::as_str)
                                .is_some_and(|id| ids.iter().any(|x| x == id))
                        });
                        changed |= list.len() != n;
                    }
                }
            }
        }
    }
    if changed {
        let systems = data["systems"].take();
        if let Err(e) = (entry.patch)(world, json!({ "systems": systems })) {
            engine_core::log::warn!("quest map points: {e}");
        }
    }
}

/// The player's place and heading on the map.
fn follow_player(world: &mut World, link: &MapLink) {
    let Some(p) = player(world) else {
        return;
    };
    let Some(pose) = crate::cutscene::world_pose(world, p) else {
        return;
    };
    let (lon, lat) = link.lon_lat(pose.translation);
    let fwd = pose.rotation * engine_core::math::Vec3::NEG_Z;
    let heading = (fwd.x as f64)
        .atan2(fwd.z as f64)
        .to_degrees()
        .rem_euclid(360.0);
    let _ = call_api(
        world,
        "map.set_player",
        json!({ "planet": link.planet, "lon": lon, "lat": lat }),
    );
    if world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get("ui.set_data").is_some())
    {
        let _ = call_api(
            world,
            "ui.set_data",
            json!({ "path": "player.heading_deg", "value": heading }),
        );
    }
}
