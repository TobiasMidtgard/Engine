//! The law in the story: what the player owes each region, and the watchman's word when NPC
//! AI's hue and cry stops them (Round 42, research §47).
//!
//! NPC AI's villagers see a crime, shout, fetch the watch and close in round the culprit
//! (`engine_npc::law`), and say what they do as story events; "the game keeps bounties, fines
//! and jail". This is that, by story events alone (neither crate depends on the other):
//!
//! * **Charges.** A crime is one once someone saw it (Kingdom Come: Deliverance): NPC AI's
//!   `witnessed` for the player, or its `hue` (a trespasser who would not go when told), adds
//!   the crime's fine to the bounty of the region where it was done (the place's `region`: one
//!   bounty for each, as Skyrim keeps one for each hold), once for each crime while the hue is
//!   up. Trespass [`TRESPASS`], assault [`ASSAULT`], theft [`THEFT`] and half what the goods
//!   the RPG says were stolen since are worth (Skyrim's half value; `rpg.describe`'s
//!   `value_chits`).
//! * **Stopped.** NPC AI's `accost` (the watchman come to talking distance) starts the
//!   watchman's conversation, `dialogue/shared/law.yarn`'s `Halt`, with them as its owner.
//!   There the player pays (`<<pay_bounty>>`: the bounty in chits, the stolen goods taken
//!   back), goes quietly (`<<go_to_jail>>`: [`jail_days`] in the region's lockup, passed on
//!   the clock, the goods taken back), talks their way out (a check, only for a bounty of
//!   [`LET_OFF_MAX`] or less and once in a region: `<<let_off>>`) or runs (`<<resist>>`:
//!   [`FLED`] more, and the hue goes on).
//! * **Settled.** Paying, the lockup and being let off send NPC AI's `settled` (the player as
//!   the actor, the watchman as the target, how in `item`, the chits in `amount`): everyone
//!   goes back to their day. A hue lost (`lost`: nobody saw them for a while) leaves the
//!   bounty owed, and a watchman can be paid later (law.yarn's `Settle` topic).
//! * **Taken in** (Round 43, research §48). Going quietly when the region has a lockup and the
//!   watchman is there, he walks the player to it (NPC AI's `go_to` errand, which outranks the
//!   hue; a stand-in glide without NPC AI) and the cry is called off (`settled`, item
//!   `arrested`). Like Dragon's Dogma's guides he waits when they fall [`LAG_M`] behind and
//!   says so (law.yarn `KeepUp`), and goes on once they are [`CATCH_M`] from him; [`RUN_M`]
//!   off is running ([`FLED`] more, `resisted`, `wanted`, law.yarn `Ran`). At the cell he opens
//!   its door (the place's `door`, by `game.door`) and says `InYouGo`; once they are in it
//!   the door shuts and locks (`Locked`), the days pass ([`LOCKED_S`] later) and the door opens
//!   again (`Released`); he stands by it while he says so ([`RELEASED_S`]), then goes back to
//!   his day. Without a lockup, or with no watchman, the days pass where they stand.
//! * **Fading, sanctuary, pardons** (Round 44, research §49). Word of a crime fades when the
//!   player stays out of the region and unseen (Kingdom Come 2's wanted status runs out in a few
//!   days): each charge is forgotten [`fade_days`] after the later of when it was charged and
//!   when the player was last in the region (trespass 2 days, a small theft 3, the rest 7).
//!   A shrine is sanctuary (a place of kind `shrine`, `church`, `chapel` or `sanctuary`): a
//!   watchman who comes for them there can't take them (law.yarn `Sanctuary`), and they can
//!   confess and abjure the region as a medieval fugitive did: the stolen goods and their chits
//!   up to the bounty are forfeit, the bounty is gone, the watch lets them go for [`LEAVE_H`]
//!   (the abjurer's road to the port), and once they are out they are banished until
//!   [`ABJURE_DAYS`] after the oath (`wanted`, item `returned`: seen back there it is
//!   [`RETURNED`] more, and the watch stops them; settling that lifts the bar). Word fades only
//!   while no hue is up; when it does NPC AI is told to forget the face (`settled`, item
//!   `forgotten`) and where they are still wanted. A quest's `<<pardon>>` (a lord's letter)
//!   clears a region outright.
//! * **The night watch** (Round 45, research §50, [`night`]). NPC AI's watchman asking who goes
//!   there after dark (`challenge`) starts law.yarn's `WhoGoesThere`, he its owner: a lodging
//!   in the region, a word that passes a check (harder in the dark or after walking off from
//!   the watch there) or a few chits, and he lets them pass (`answered`); else he holds them
//!   in the lockup till morning (no fine), when their pack is turned out.
//! * **The fence** (Round 46, research §51, [`fence`]). A fence who must know them first
//!   (fence.yarn), the stolen goods hot in their own region while word of them is about
//!   ([`Law::lifted`]), the speaker made the RPG's fence for one trade; goods given back to
//!   their owner for a reward, or none. NPC AI's `sanctuary` (a watchman waiting at the
//!   shrine's door) is noted.
//! * **The town's dead** (Round 47, research §52, [`dead`]). NPC AI's villagers finding a body,
//!   the watch viewing it and a witness naming the killer are remembered ([`Law::dead`]); a
//!   killing is charged as murder ([`dead::WERGILD`]: no fading, no paying the watch for it, the
//!   longest lockup) and answered by paying the dead's household their wergild
//!   (`<<pay_wergild>>`); the dead are buried the next morning, a grave made in the region's
//!   churchyard or beside its shrine, and the household mourns.
//! * **Robbed on the road** (Round 49, research §54, [`robbed`]). The RPG's robberies of the
//!   player are kept ([`Law::robbed`]): a quest to get it back, the robber's talk (give it
//!   back, sell it back), the watch told (a watchman fetches a robber near enough, takes them
//!   for robbery and holds the goods for the player), and the region answering for a robbery
//!   whose robber isn't taken in time (the Statute of Winchester's hundred).
//! * The ledger is saved with the story (`"law"` in story.save); a hue in progress is not (NPC
//!   AI's isn't either), nor a walk to the lockup: after a load the bounty is still owed.
//!
//! `story.law` reads and moves it; the console's `bounty` shows it; the Story tab's Law panel
//! draws it.

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use engine_core::App;
use engine_core::math::DVec3;
use engine_core::prelude::{Name, Time};
use engine_core::registry::{ApiRegistry, call_api};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_world::{StoryWorld, game_hours, place_around, player, pos_of};

pub mod dead;
pub mod fence;
pub mod night;
pub mod robbed;

/// Fines in chits (10 a mark; a bed for the night is 10).
pub const TRESPASS: u64 = 5;
pub const ASSAULT: u64 = 40;
/// A theft's fine before half the goods' worth.
pub const THEFT: u64 = 10;
/// Running from the watch when stopped.
pub const FLED: u64 = 20;
/// Seen through in the watch's colours (Round 51): the Town Police Clauses Act 1847 s.12 fined
/// whoever "not being a constable" wore a constable's dress.
pub const IMPERSONATION: u64 = 10;
/// The lockup: a day for each this many chits owed, at least one day and at most
/// [`MOST_DAYS`] (Oblivion's day for each 100 gold, Skyrim's seven at most).
pub const CHITS_A_DAY: u64 = 50;
pub const MOST_DAYS: u64 = 7;
/// A watchman can be talked out of a bounty this small, once in a region.
pub const LET_OFF_MAX: u64 = 30;
/// The watchman's conversation.
pub const LAW_FILE: &str = "dialogue/shared/law";
pub const HALT_NODE: &str = "Halt";
/// Where a watchman who finds them in sanctuary starts.
pub const SANCTUARY_NODE: &str = "Sanctuary";
/// The kinds of place that are sanctuary.
pub const SANCTUARY_KINDS: [&str; 4] = ["sanctuary", "shrine", "church", "chapel"];
/// Days a region is barred to someone who abjured it...
pub const ABJURE_DAYS: f64 = 7.0;
/// ...and what being seen back there before then costs.
pub const RETURNED: u64 = 60;
/// Game hours between looks at what has faded.
const FADE_CHECK_H: f64 = 0.25;
/// Game hours an abjurer has to get out of the region before the bar holds (the medieval
/// abjurer's safe road to the port).
pub const LEAVE_H: f64 = 24.0;
/// Taken to the lockup: the watchman waits once they are this far behind him (meters)...
pub const LAG_M: f64 = 6.0;
/// ...and goes on once they are this near again.
pub const CATCH_M: f64 = 3.5;
/// This far from him (and from the cell) they have run.
pub const RUN_M: f64 = 20.0;
/// He is at the cell's door this near the spot he waits at.
const ARRIVE_M: f64 = 1.3;
/// "Keep up" at most this often (real seconds).
const KEEP_UP_S: f64 = 8.0;
/// Seconds behind the locked door before the days pass.
pub const LOCKED_S: f64 = 2.5;
/// Seconds he stands by the opened door after letting them out.
pub const RELEASED_S: f64 = 4.0;
/// The errand's name (the `item` of NPC AI's `arrive`).
const ESCORT_ERRAND: &str = "law.escort";
/// The settlements kept in a region's history.
const HISTORY: usize = 8;
/// Notes kept for the Story tab.
const NOTES: usize = 16;

/// A crime charged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Charge {
    /// trespass, theft, assault, fled, returned, murder.
    pub crime: String,
    pub chits: u64,
    /// Where (a room or place id).
    pub place: String,
    /// Who saw it (their name).
    pub witness: String,
    /// What was taken ("Bolt of cloth"), for a theft.
    pub goods: String,
    /// Who was killed, for a murder.
    pub slain: String,
    /// Game hours.
    pub hours: f64,
}

/// How a bounty was settled.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settled {
    /// paid, jailed, let off.
    pub how: String,
    pub chits: u64,
    pub days: u64,
    pub hours: f64,
    /// The crimes it settled.
    pub crimes: Vec<String>,
}

/// One region's account with the law.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Region {
    /// Chits owed.
    pub bounty: u64,
    /// The crimes not yet settled.
    pub charges: Vec<Charge>,
    pub history: Vec<Settled>,
    /// A watchman here has let them off once.
    pub let_off: bool,
    /// Game hours: when the player was last in the region while something stood here (word
    /// fades from the later of this and the charge).
    pub last_seen: f64,
    /// Game hours: abjured, they are barred from the region until then (0: not barred).
    pub banned_until: f64,
    /// Game hours: abjured, they have until then to be gone, and the watch lets them go (0:
    /// gone, or not abjured). The bar is told to NPC AI once they are out or the time is up.
    pub leave_by: f64,
    /// The start of the rooms their crimes were done in, for the bar's `wanted`.
    pub barred_rooms: String,
    /// Times they walked off from the night watch's question here (NPC AI's `evaded`).
    pub evaded: u32,
    /// The crimes charged while the hue now up is up (each counts once).
    #[serde(skip)]
    pub open: Vec<String>,
}

impl Region {
    /// The worst crime owed ("" with none).
    pub fn worst(&self) -> &str {
        let rank = |c: &str| match c {
            "murder" => 5,
            "returned" => 4,
            "assault" => 3,
            "theft" => 2,
            "fled" => 1,
            _ => 0,
        };
        self.charges
            .iter()
            .map(|c| c.crime.as_str())
            .max_by_key(|c| rank(c))
            .unwrap_or("")
    }
}

/// The watchman who stopped the player, and their conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub guard: Entity,
    pub guard_name: String,
    pub region: String,
    /// The crime they were stopped for.
    pub crime: String,
    /// The conversation's id.
    pub talk: Option<u64>,
    /// Found in sanctuary: he can't take them there.
    pub sanctuary: bool,
}

/// Where the walk to the lockup has got to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// He walks to the cell, the player behind him.
    Leading,
    /// He waits for them to catch up.
    Waiting,
    /// At the cell, its door open: he waits for them to go in.
    AtCell,
    /// Behind the locked door: the days pass.
    Locked,
    /// Served and let out: he stands by the open door a moment.
    Released,
}

/// The watchman taking the player to the lockup.
#[derive(Clone, Debug, PartialEq)]
pub struct Escort {
    pub guard: Entity,
    pub guard_name: String,
    pub region: String,
    /// What was owed when they went quietly (served once locked in).
    pub owed: u64,
    /// The cell (a place id), its name and middle, and its door (`game.door`'s name, "" none).
    pub cell: String,
    pub cell_title: String,
    pub cell_at: DVec3,
    pub door: String,
    /// Where he waits while they go in.
    pub wait_at: DVec3,
    pub leg: Leg,
    /// Real seconds: when this leg began, and when he last said "keep up".
    pub since: f64,
    pub keep_up_said: f64,
    /// What was taken back when they were taken in.
    pub goods: String,
    /// Held till morning by the night watch ([`night`]): nothing owed, out at first light.
    pub night: bool,
}

/// The ledger: each region's bounty, the stop going on, what was stolen since the last charge.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Law {
    pub regions: BTreeMap<String, Region>,
    #[serde(skip)]
    pub stop: Option<Stop>,
    /// The watchman taking the player to the lockup.
    #[serde(skip)]
    pub escort: Option<Escort>,
    /// A night watchman asking who they are ([`night`]).
    #[serde(skip)]
    pub asked: Option<night::Asked>,
    /// The watchman the law holds where he stands (its errand), let go once nothing needs him.
    #[serde(skip)]
    pub holding: Option<Entity>,
    /// Night watchmen who let them pass, and when (game hours).
    #[serde(skip)]
    pub passed_by: Vec<(String, f64)>,
    /// A morning's find to ask about: the watchman, his name, the region.
    #[serde(skip)]
    pub found: Option<(Entity, String, String)>,
    /// Lines the watch says in the world, played at the end of the step: (his name, node).
    #[serde(skip)]
    pub says: Vec<(String, String)>,
    /// Game hours of the last look at what has faded.
    #[serde(skip)]
    pub checked: f64,
    /// The RPG's thefts by the player not yet charged: (item record, count).
    #[serde(skip)]
    pub taken: Vec<(String, u32)>,
    /// The player's thefts, where and when, until word of them fades ([`fence`]: hot goods).
    pub lifted: Vec<fence::Lifted>,
    /// What each fence makes of the player, by the fence's name.
    pub fences: fence::Fences,
    /// A fence's trade open now.
    #[serde(skip)]
    pub fencing: Option<fence::Fencing>,
    /// The dead, as NPC AI found them and the law knows them ([`dead`]).
    pub dead: Vec<dead::Death>,
    /// The graves standing (made, or found standing after a load), by the dead's name.
    #[serde(skip)]
    pub graves: std::collections::BTreeSet<String>,
    /// Robberies of the player ([`robbed`]).
    pub robbed: Vec<robbed::Robbery>,
    /// A watchman fetching a robber.
    #[serde(skip)]
    pub fetch: Option<robbed::Fetch>,
    /// Real seconds of the last look in robbers' pockets.
    #[serde(skip)]
    pub pockets_at: f64,
    /// The RPG's robberies are heard before the quests are ([`robbed::hear`]).
    #[serde(skip)]
    robbed_cursor: MessageCursor<engine_world::StoryEvent>,
    /// Who is being buried now (the priest's words name them).
    #[serde(skip)]
    pub burying: String,
    /// A burial going on (the priest at the grave).
    #[serde(skip)]
    pub burial: Option<dead::Burial>,
    #[serde(skip)]
    died: MessageCursor<engine_world::Died>,
    /// What happened, newest last, for the Story tab.
    #[serde(skip)]
    pub notes: Vec<String>,
    #[serde(skip)]
    cursor: MessageCursor<engine_world::StoryEvent>,
    /// Changes whenever any of it does.
    #[serde(skip)]
    pub version: u64,
}

impl Law {
    pub fn bounty(&self, region: &str) -> u64 {
        self.regions.get(region).map_or(0, |r| r.bounty)
    }

    fn note(&mut self, text: String) {
        engine_core::log::info!(target: "story.law", "{text}");
        self.notes.push(text);
        if self.notes.len() > NOTES {
            self.notes.remove(0);
        }
        self.version += 1;
    }
}

/// Days in the lockup for a bounty.
pub fn jail_days(bounty: u64) -> u64 {
    bounty.div_ceil(CHITS_A_DAY).clamp(1, MOST_DAYS)
}

/// Days in the lockup for what `region` owes: [`jail_days`], or the most there are for a murder.
pub fn days_owed(law: &Law, region: &str, owed: u64) -> u64 {
    if dead::murder_in(law, region).is_some() {
        MOST_DAYS
    } else {
        jail_days(owed)
    }
}

/// A crime's fine before any goods.
pub fn fine_for(crime: &str) -> u64 {
    match crime {
        "trespass" => TRESPASS,
        "assault" => ASSAULT,
        "theft" => THEFT,
        "fled" => FLED,
        "returned" => RETURNED,
        "murder" => dead::WERGILD,
        crate::disguise::IMPERSONATION => IMPERSONATION,
        _ => TRESPASS,
    }
}

/// The crimes NPC AI can name; any other of the story's (impersonation, fled, returned) reaches
/// its watch as a theft.
pub const NPC_CRIMES: [&str; 4] = ["trespass", "theft", "assault", "murder"];

/// The crime NPC AI's word is for: its "theft" is one of the story's crimes it can't name when
/// `region` (or, with `region` None, anywhere) holds that and no theft.
fn as_npc_meant(law: &Law, region: Option<&str>, crime: &str) -> String {
    if crime != "theft" {
        return crime.to_string();
    }
    let open = |r: &Region| {
        if r.open.iter().any(|c| c == "theft") {
            return None;
        }
        r.open
            .iter()
            .chain(r.charges.iter().map(|c| &c.crime))
            .find(|c| !NPC_CRIMES.contains(&c.as_str()))
            .cloned()
    };
    let theirs = match region {
        Some(name) => law.regions.get(name).and_then(open),
        None if law
            .regions
            .values()
            .any(|r| r.charges.iter().any(|c| c.crime == "theft")) =>
        {
            None
        }
        None => law.regions.values().find_map(open),
    };
    theirs.unwrap_or_else(|| crime.to_string())
}

/// Game days away from the region (and unseen there) before word of a charge fades: trespass
/// 2, a theft of 30 chits or less 3, a bigger theft, an assault, running from the watch or
/// impersonating it 7, coming back from abjuring 14. Word of a murder never fades.
pub fn fade_days(crime: &str, chits: u64) -> f64 {
    match crime {
        "murder" => f64::INFINITY,
        "trespass" => 2.0,
        "theft" if chits <= 30 => 3.0,
        "returned" => 14.0,
        _ => 7.0,
    }
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default()
}

/// The region a crime done at `place` (a room or place id) by someone at `at` belongs to: the
/// place's `region`, else that of the places round `at` (the smallest first), else the place's
/// first word ("town.ward": "town"), else "here".
pub fn region_of(world: &mut World, place: &str, at: Option<DVec3>) -> String {
    let sw = world
        .get_resource::<StoryWorld>()
        .cloned()
        .unwrap_or_default();
    if let Some(p) = sw.place(place).filter(|p| !p.region.is_empty()) {
        return p.region.clone();
    }
    if let Some(at) = at {
        if let Some(p) = place_around(world, &sw, at)
            .and_then(|id| sw.place(&id).cloned())
            .filter(|p| !p.region.is_empty())
        {
            return p.region;
        }
        let mut round: Vec<(f64, String)> = sw
            .places
            .iter()
            .filter(|p| !p.region.is_empty())
            .filter_map(|p| {
                let c = crate::quest_world::place_center(world, p)?;
                p.holds(c, at).then(|| (p.radius_m(), p.region.clone()))
            })
            .collect();
        round.sort_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, r)) = round.into_iter().next() {
            return r;
        }
    }
    match place.split('.').next() {
        Some(w) if !w.is_empty() => w.to_string(),
        _ => "here".into(),
    }
}

/// The player's stolen goods: (item record, name, count, worth in chits, owner).
pub fn stolen_goods(world: &mut World) -> Vec<(String, String, u64, u64, String)> {
    if !has_api(world, "rpg.describe") {
        return Vec::new();
    }
    let Ok(sheet) = call_api(world, "rpg.describe", json!({})) else {
        return Vec::new();
    };
    sheet["belongings"]["stacks"]
        .as_array()
        .map(|stacks| {
            stacks
                .iter()
                .filter_map(|s| {
                    let owner = s["stolen_from"].as_str()?;
                    Some((
                        s["item"].as_str().unwrap_or_default().to_string(),
                        s["name"].as_str().unwrap_or_default().to_string(),
                        s["count"].as_u64().unwrap_or(1),
                        s["value_chits"].as_u64().unwrap_or(0),
                        owner.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The player's chits (None without the RPG).
fn chits(world: &mut World) -> Option<u64> {
    if !has_api(world, "rpg.describe") {
        return None;
    }
    call_api(world, "rpg.describe", json!({}))
        .ok()
        .and_then(|s| s["belongings"]["chits"].as_u64())
}

/// Reads the story events NPC AI and the RPG sent this frame (after the story's own
/// [`crate::quest_world::gather`]).
pub fn step(world: &mut World) {
    robbed::hear(world);
    let told: Vec<engine_world::StoryEvent> = {
        let mut law = world.get_resource_or_insert_with(Law::default).clone();
        let evs = match world.get_resource::<Messages<engine_world::StoryEvent>>() {
            Some(m) => law.cursor.read(m).cloned().collect(),
            None => Vec::new(),
        };
        world.resource_mut::<Law>().cursor = law.cursor;
        evs
    };
    let Some(me) = player(world) else {
        return;
    };
    dead::died(world, me);
    for ev in told {
        if dead::told(world, &ev, me) || robbed::told(world, &ev, me) || ev.actor != Some(me) {
            continue;
        }
        match ev.kind.as_str() {
            "crime" => {
                let item = ev
                    .item
                    .strip_prefix("item.")
                    .unwrap_or(&ev.item)
                    .to_string();
                let n = ev.amount.max(1.0) as u32;
                world.resource_mut::<Law>().taken.push((item.clone(), n));
                fence::lifted(world, &item, n, me);
            }
            // NPC AI's watchman waits at the door of the shrine they took sanctuary in.
            "sanctuary" => {
                let guard = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
                let room = world
                    .get_resource::<StoryWorld>()
                    .and_then(|sw| sw.place(&ev.place).map(|p| p.title()))
                    .unwrap_or_else(|| ev.place.clone());
                world.resource_mut::<Law>().note(format!(
                    "{} waits outside {} for them to come out",
                    if guard.is_empty() {
                        "the watch"
                    } else {
                        guard.as_str()
                    },
                    if room.is_empty() {
                        "the shrine"
                    } else {
                        room.as_str()
                    }
                ));
            }
            // Answering a blow is no assault: the court hears the fray (wounds.rs).
            "witnessed" | "hue" | "accost"
                if ev.item == "assault" && crate::wounds::answering(world).is_some() => {}
            "witnessed" | "hue" => charge(world, &ev, me),
            "recognised" => recognised(world, &ev, me),
            // Being walked to the lockup, they are held already.
            "accost" | "lost" if world.resource::<Law>().escort.is_some() => {}
            "accost" => {
                // The hue outranks the night's question.
                if let Some(id) = world
                    .resource_mut::<Law>()
                    .asked
                    .take()
                    .and_then(|a| a.talk)
                {
                    let _ = call_api(world, "story.stop", json!({"id": id}));
                }
                stopped(world, &ev, me)
            }
            "challenge" => night::challenged(world, &ev, me),
            "evaded" => night::evaded(world, &ev, me),
            "passed" | "unanswered" => night::ended(world, &ev),
            "lost" => {
                let mut law = world.resource_mut::<Law>();
                for r in law.regions.values_mut() {
                    r.open.clear();
                }
                law.stop = None;
                let owed: u64 = law.regions.values().map(|r| r.bounty).sum();
                law.note(format!(
                    "got away from the hue and cry ({owed} chits still owed)"
                ));
                wanted(world, me);
            }
            _ => {}
        }
    }
    // A stop whose conversation ended without a word on it (walked off, or the talk closed):
    // nothing settled, the hue goes on.
    let talk = world.resource::<Law>().stop.as_ref().and_then(|s| s.talk);
    if talk.is_some() && talk_over(world, talk) {
        let mut law = world.resource_mut::<Law>();
        law.stop = None;
        law.note("the watchman's talk ended with nothing settled".into());
    }
    night::step(world);
    fence::step(world);
    dead::step(world);
    robbed::step(world);
    fade_step(world, me);
    escort_step(world, me);
    say_now(world);
}

/// Is the conversation `id` over (or was there none)?
fn talk_over(world: &World, id: Option<u64>) -> bool {
    let Some(id) = id else {
        return true;
    };
    world
        .get_resource::<crate::story::StoryRuns>()
        .is_none_or(|r| r.runs.iter().find(|x| x.id == id).is_none_or(|x| x.done))
}

/// Seen again for a crime still owed (NPC AI's word gets round: a guard or a first-hand witness
/// knows the face): the hue raised anew is for a crime already charged, so it is not charged
/// again, here or wherever it is owed.
fn recognised(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    let crime = if ev.item.is_empty() {
        "trespass".to_string()
    } else {
        as_npc_meant(world.resource::<Law>(), None, &ev.item)
    };
    let at = pos_of(world, me);
    let here = region_of(world, &ev.place, at);
    let who = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    // Back in a region they abjured, before their time: that is a crime of its own.
    let now = game_hours(world);
    let barred = world.resource::<Law>().regions.get(&here).is_some_and(|r| {
        r.banned_until > now
            && r.leave_by == 0.0
            && !r.charges.iter().any(|c| c.crime == "returned")
    });
    if barred {
        let mut seen = ev.clone();
        seen.kind = "witnessed".into();
        seen.item = "returned".into();
        charge(world, &seen, me);
        return;
    }
    let mut law = world.resource_mut::<Law>();
    let mut owed = Vec::new();
    for (name, r) in law.regions.iter_mut() {
        if (name == &here || r.charges.iter().any(|c| c.crime == crime)) && !r.open.contains(&crime)
        {
            r.open.push(crime.clone());
        }
        if r.charges.iter().any(|c| c.crime == crime) {
            owed.push(name.clone());
        }
    }
    if !law.regions.contains_key(&here) {
        law.regions
            .entry(here.clone())
            .or_default()
            .open
            .push(crime.clone());
    }
    let by = if who.is_empty() {
        String::new()
    } else {
        format!(" by {who}")
    };
    law.note(format!(
        "recognised{by} for the {crime} still owed in {}",
        if owed.is_empty() {
            "no region".to_string()
        } else {
            owed.join(", ")
        }
    ));
}

/// Tells NPC AI the player is wanted wherever a bounty or a bar stands, so that region's guards
/// know the face on sight (`wanted` {actor, item: the worst crime, place: the start of the rooms the
/// crime was done in, "" for every guard}).
fn wanted(world: &mut World, me: Entity) {
    let list: Vec<(String, String, u64)> = world
        .resource::<Law>()
        .regions
        .values()
        .flat_map(|r| {
            let mut out = Vec::new();
            if r.bounty > 0 {
                out.push((r.worst().to_string(), rooms_of(r), r.bounty));
            }
            // Barred (abjured and gone): known on sight if they come back.
            if r.banned_until > 0.0 && r.leave_by == 0.0 && r.worst() != "returned" {
                out.push(("returned".to_string(), r.barred_rooms.clone(), RETURNED));
            }
            out
        })
        .collect();
    let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() else {
        return;
    };
    for (crime, rooms, bounty) in list {
        m.write(engine_world::StoryEvent {
            kind: "wanted".into(),
            actor: Some(me),
            target: None,
            item: crime,
            place: rooms,
            amount: bounty as f64,
        });
    }
}

/// A crime the story saw (not NPC AI's witness: impersonating the watch, Round 51), seen by
/// `witness`: charged as NPC AI's `witnessed` is, and the watch told to know the face.
pub(crate) fn charge_crime(
    world: &mut World,
    me: Entity,
    crime: &str,
    witness: Option<Entity>,
    place: &str,
) {
    world.get_resource_or_insert_with(Law::default);
    let ev = engine_world::StoryEvent {
        kind: "witnessed".into(),
        actor: Some(me),
        target: witness,
        item: crime.to_string(),
        place: place.to_string(),
        amount: 0.0,
    };
    charge(world, &ev, me);
    wanted(world, me);
}

/// A crime seen: charged once while the hue is up.
fn charge(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    let crime = if ev.item.is_empty() {
        "trespass".to_string()
    } else {
        ev.item.clone()
    };
    let at = pos_of(world, me);
    let region = region_of(world, &ev.place, at);
    if world
        .resource::<Law>()
        .regions
        .get(&region)
        .is_some_and(|r| r.open.contains(&crime))
    {
        return;
    }
    let (mut chits, mut goods) = (fine_for(&crime), String::new());
    // A killing: the one they killed, unless every killing of theirs is answered (a wergild
    // paid: a witness naming them later charges nothing).
    let mut slain = String::new();
    if crime == "murder" {
        let law = world.resource::<Law>();
        match dead::slain_for_charge(law, &region) {
            Some(who) => slain = who,
            None if dead::answered(law) => return,
            None => {}
        }
    }
    if crime == "theft" {
        let taken = std::mem::take(&mut world.resource_mut::<Law>().taken);
        let carried = stolen_goods(world);
        let mut worth = 0;
        let mut names = Vec::new();
        for (item, n) in &taken {
            if let Some((_, name, count, value, _)) = carried.iter().find(|c| &c.0 == item) {
                worth += value / (*count).max(1) * u64::from(*n);
                names.push(if *n > 1 {
                    format!("{n} × {name}")
                } else {
                    name.clone()
                });
            }
        }
        chits += worth / 2;
        goods = names.join(", ");
    }
    let witness = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    let hours = game_hours(world);
    let mut law = world.resource_mut::<Law>();
    let r = law.regions.entry(region.clone()).or_default();
    r.open.push(crime.clone());
    r.bounty += chits;
    r.charges.push(Charge {
        crime: crime.clone(),
        chits,
        place: ev.place.clone(),
        witness: witness.clone(),
        goods: goods.clone(),
        slain: slain.clone(),
        hours,
    });
    let total = r.bounty;
    let seen = if witness.is_empty() {
        String::new()
    } else {
        format!(", seen by {witness}")
    };
    let what = if !slain.is_empty() {
        format!(" of {slain}")
    } else if goods.is_empty() {
        String::new()
    } else {
        format!(" ({goods})")
    };
    law.note(format!(
        "{crime}{what}{seen}: {chits} chits; {total} owed in {region}"
    ));
}

/// The watchman has stopped the player: their conversation.
fn stopped(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    let Some(guard) = ev.target else {
        return;
    };
    if world.resource::<Law>().stop.is_some() {
        return;
    }
    let at = pos_of(world, me);
    let region = region_of(world, &ev.place, at);
    // Stopped for a crime not charged yet (no word of the witness came): charge it now.
    let crime = if ev.item.is_empty() {
        "trespass".to_string()
    } else {
        as_npc_meant(world.resource::<Law>(), Some(&region), &ev.item)
    };
    if !world
        .resource::<Law>()
        .regions
        .get(&region)
        .is_some_and(|r| r.open.contains(&crime))
    {
        let mut seen = ev.clone();
        seen.kind = "witnessed".into();
        charge(world, &seen, me);
    }
    let guard_name = name_of(world, guard);
    // Stopped for a murder already answered (the wergild paid) and nothing else owed: the
    // watch lets them be.
    if crime == "murder" && world.resource::<Law>().bounty(&region) == 0 {
        world.resource_mut::<Law>().stop = Some(Stop {
            guard,
            guard_name: guard_name.clone(),
            region: region.clone(),
            crime: crime.clone(),
            talk: None,
            sanctuary: false,
        });
        settle(world, &region, "answered", 0, 0);
        world.resource_mut::<Law>().note(format!(
            "{} lets them be: the wergild is paid",
            if guard_name.is_empty() {
                "the watch"
            } else {
                guard_name.as_str()
            }
        ));
        return;
    }
    let sanctuary = sanctuary_at(world, at);
    let mut stop = Stop {
        guard,
        guard_name: guard_name.clone(),
        region: region.clone(),
        crime,
        talk: None,
        sanctuary: sanctuary.is_some(),
    };
    if let Some(s) = &sanctuary {
        world.resource_mut::<Law>().note(format!(
            "in sanctuary at {s}: the watch can't take them there"
        ));
    }
    if guard_name.is_empty() {
        world
            .resource_mut::<Law>()
            .note("stopped by a watchman with no name: no talk".into());
    } else {
        let node = if sanctuary.is_some() {
            SANCTUARY_NODE
        } else {
            HALT_NODE
        };
        // Stopped already while the talk's first lines are said (they ask whom it's for).
        world.resource_mut::<Law>().stop = Some(stop.clone());
        match call_api(
            world,
            "story.start",
            json!({"path": LAW_FILE, "node": node, "owner": guard_name}),
        ) {
            Ok(r) => stop.talk = r["id"].as_u64(),
            Err(e) => world
                .resource_mut::<Law>()
                .note(format!("the watchman's talk wouldn't start: {e}")),
        }
    }
    let owed = world.resource::<Law>().bounty(&region);
    let mut law = world.resource_mut::<Law>();
    law.note(format!(
        "stopped by {} in {region}: {owed} chits owed",
        if guard_name.is_empty() {
            "the watch"
        } else {
            guard_name.as_str()
        }
    ));
    law.stop = Some(stop);
}

/// The region the law talks of now: the stop's, else where the player stands.
pub fn current_region(world: &mut World) -> String {
    if let Some(s) = &world.resource::<Law>().stop {
        return s.region.clone();
    }
    if let Some(e) = &world.resource::<Law>().escort {
        return e.region.clone();
    }
    if let Some(a) = &world.resource::<Law>().asked {
        return a.region.clone();
    }
    let at = player(world).and_then(|p| pos_of(world, p));
    region_of(world, "", at)
}

/// Takes the stolen goods back (`rpg.confiscate`, else each stolen stack by `rpg.take`):
/// what was taken, in words.
fn confiscate(world: &mut World) -> String {
    let goods = stolen_goods(world);
    if goods.is_empty() {
        return String::new();
    }
    if has_api(world, "rpg.confiscate") {
        let _ = call_api(world, "rpg.confiscate", json!({}));
    } else if has_api(world, "rpg.take") {
        for (item, _, count, _, _) in &goods {
            let _ = call_api(world, "rpg.take", json!({"item": item, "count": count}));
        }
    }
    goods
        .iter()
        .map(|(_, name, n, _, _)| {
            if *n > 1 {
                format!("{n} × {name}")
            } else {
                name.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Settles the region's bounty and tells NPC AI (`settled`).
fn settle(world: &mut World, region: &str, how: &str, chits: u64, days: u64) {
    let me = player(world);
    let hours = game_hours(world);
    let guard = {
        let law = world.resource::<Law>();
        law.stop
            .as_ref()
            .map(|s| s.guard)
            .or(law.escort.as_ref().map(|e| e.guard))
    };
    {
        let mut law = world.resource_mut::<Law>();
        let r = law.regions.entry(region.to_string()).or_default();
        let crimes: Vec<String> = r.charges.drain(..).map(|c| c.crime).collect();
        r.bounty = 0;
        r.open.clear();
        // Paying for coming back (or the lockup, or a pardon) lifts the bar.
        if how != "abjured" {
            r.banned_until = 0.0;
            r.leave_by = 0.0;
            r.barred_rooms.clear();
        }
        r.history.push(Settled {
            how: how.into(),
            chits,
            days,
            hours,
            crimes,
        });
        if r.history.len() > HISTORY {
            r.history.remove(0);
        }
        law.stop = None;
    }
    if let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() {
        m.write(engine_world::StoryEvent {
            kind: "settled".into(),
            actor: me,
            target: guard,
            item: how.into(),
            place: region.into(),
            amount: chits as f64,
        });
    }
}

/// `story.law {act}`: what the watchman's conversation does.
pub fn act(world: &mut World, what: &str) -> Result<Json, String> {
    let region = current_region(world);
    let owed = world.resource::<Law>().bounty(&region);
    match what {
        "pay" => {
            if let Some((_, slain, _)) = dead::murder_in(world.resource::<Law>(), &region) {
                return Ok(json!({"ok": false, "why": format!(
                    "No coin pays the watch for a life: that's owed to {slain}'s kin."
                )}));
            }
            if owed > 0 && has_api(world, "rpg.pay") {
                let r = call_api(world, "rpg.pay", json!({"amount": owed}))?;
                if r["ok"] == json!(false) {
                    return Ok(json!({"ok": false, "why": r["why"]}));
                }
            }
            let goods = confiscate(world);
            settle(world, &region, "paid", owed, 0);
            world.resource_mut::<Law>().note(format!(
                "paid {owed} chits in {region}{}",
                taken_words(&goods)
            ));
            Ok(json!({"ok": true, "paid": owed, "taken": goods}))
        }
        "jail" => {
            let goods = confiscate(world);
            let cell = lockup(world, &region);
            let stop = world.resource::<Law>().stop.clone();
            let planning = world.contains_resource::<crate::quest_play::Planning>();
            if let (Some(c), Some(stop), false) = (&cell, &stop, planning)
                && let Some(out) = take_in(world, c, stop, &region, owed, &goods, false)
            {
                return Ok(out);
            }
            if let Some(c) = &cell {
                crate::quest_play::put_player(world, c.feet);
            }
            let guard = stop.as_ref().map(|s| s.guard_name.clone());
            let out = serve(world, &region, owed, cell.as_ref(), &goods);
            released(world, guard.as_deref());
            Ok(out)
        }
        "let_off" => {
            let goods = confiscate(world);
            if let Some(r) = world.resource_mut::<Law>().regions.get_mut(&region) {
                r.let_off = true;
            }
            settle(world, &region, "let off", 0, 0);
            world.resource_mut::<Law>().note(format!(
                "let off in {region} ({owed} chits forgiven){}",
                taken_words(&goods)
            ));
            Ok(json!({"ok": true, "forgiven": owed, "taken": goods}))
        }
        "resist" => {
            let guard = world.resource::<Law>().stop.as_ref().map(|s| s.guard);
            fled(world, &region, guard, "ran from the watch");
            Ok(json!({"ok": true}))
        }
        "abjure" => Ok(abjure(world, &region, owed)),
        "pardon" => Ok(pardon(world, &region)),
        "answer" => Ok(night::answer(world)),
        "bribe" => Ok(night::bribe(world)),
        "hold" => Ok(night::hold_till_morning(world)),
        "collect_goods" => Ok(robbed::collect(world)),
        "region_answers" => Ok(robbed::region_answers(world)),
        other => Err(format!(
            "story.law: act pay, jail, let_off, resist, abjure, pardon, answer, bribe, hold, \
             fence_known, fence_wary, fence_open, fence_close, return_goods, pay_wergild, \
             report_robbery, collect_goods, region_answers, give_back, buy_back or fight (not \
             '{other}')"
        )),
    }
}

/// "a day", "3 days".
pub fn days_words(days: u64) -> String {
    match days {
        1 => "a day".to_string(),
        n => format!("{n} days"),
    }
}

fn taken_words(goods: &str) -> String {
    if goods.is_empty() {
        String::new()
    } else {
        format!("; taken back: {goods}")
    }
}

/// The sanctuary (a shrine, church or chapel place) holding `at`: its name.
pub fn sanctuary_at(world: &mut World, at: Option<DVec3>) -> Option<String> {
    let at = at?;
    let sw = world.get_resource::<StoryWorld>().cloned()?;
    sw.places
        .iter()
        .filter(|p| SANCTUARY_KINDS.contains(&p.kind.as_str()))
        .find(|p| {
            if let Some(room) = world
                .get_resource::<engine_world::Indoors>()
                .and_then(|i| i.room(&p.id))
            {
                return room.contains(at);
            }
            crate::quest_world::place_center(world, p).is_some_and(|c| p.holds(c, at))
        })
        .map(|p| p.title())
}

/// The first part of the rooms a region's crimes were done in ("" for every guard): what NPC
/// AI's `wanted` keys its guards by.
fn rooms_of(r: &Region) -> String {
    r.charges
        .iter()
        .rev()
        .find_map(|c| c.place.split_once('.').map(|(a, _)| a.to_string()))
        .unwrap_or_default()
}

/// Confess and abjure the region (sanctuary's way out, as a medieval fugitive swore to leave
/// the realm): the stolen goods and their chits up to the bounty are forfeit, the bounty is
/// gone, and they have [`LEAVE_H`] to get out, the watch letting them go. Then they are barred
/// for [`ABJURE_DAYS`] from the day they swore: NPC AI is told they are wanted there
/// (`returned`), so its guards know them if they come back.
fn abjure(world: &mut World, region: &str, owed: u64) -> Json {
    let goods = confiscate(world);
    let have = chits(world).unwrap_or(0);
    let forfeit = have.min(owed);
    if forfeit > 0 && has_api(world, "rpg.pay") {
        let _ = call_api(world, "rpg.pay", json!({"amount": forfeit}));
    }
    let rooms = world
        .resource::<Law>()
        .regions
        .get(region)
        .map(rooms_of)
        .unwrap_or_default();
    settle(world, region, "abjured", forfeit, 0);
    let now = game_hours(world);
    let mut law = world.resource_mut::<Law>();
    if let Some(r) = law.regions.get_mut(region) {
        r.banned_until = now + ABJURE_DAYS * 24.0;
        r.leave_by = now + LEAVE_H;
        r.barred_rooms = rooms;
    }
    let lost = if forfeit > 0 {
        format!(": {forfeit} chits forfeit")
    } else {
        String::new()
    };
    law.note(format!(
        "abjured {region}{lost}{}; gone within a day, barred for {} days",
        taken_words(&goods),
        ABJURE_DAYS
    ));
    json!({"ok": true, "forfeit": forfeit, "taken": goods, "barred_days": ABJURE_DAYS,
           "leave_hours": LEAVE_H})
}

/// A pardon (a lord's letter, a quest's reward): the region's bounty and any bar are gone.
/// A charge struck off by oath (Round 54, [`crate::purge`]): the player purged of what common
/// fame said of them. Only that charge: anything else owed stands. With nothing left owed,
/// it is settled as "purged" (NPC AI is told, as for a pardon).
pub(crate) fn purge_charge(world: &mut World, region: &str, crime: &str) {
    world.get_resource_or_insert_with(Law::default);
    let region = if region.is_empty() {
        current_region(world)
    } else {
        region.to_string()
    };
    let left = {
        let mut law = world.resource_mut::<Law>();
        let Some(r) = law.regions.get_mut(&region) else {
            return;
        };
        let Some(k) = r.charges.iter().position(|c| c.crime == crime) else {
            return;
        };
        let c = r.charges.remove(k);
        r.bounty = r.bounty.saturating_sub(c.chits);
        r.open.retain(|o| o != crime);
        let left = r.charges.len();
        law.note(format!("{crime} in {region} struck off: purged by oath"));
        left
    };
    if left == 0 {
        settle(world, &region, "purged", 0, 0);
    }
}

pub fn pardon(world: &mut World, region: &str) -> Json {
    world.get_resource_or_insert_with(Law::default);
    let owed = world.resource::<Law>().bounty(region);
    settle(world, region, "pardoned", 0, 0);
    world
        .resource_mut::<Law>()
        .note(format!("pardoned in {region} ({owed} chits owed)"));
    json!({"ok": true, "pardoned": owed, "region": region})
}

/// Word fades: each charge is forgotten [`fade_days`] after the later of its hour and the last
/// time the player was in its region; an abjurer's day to get out ends (once they are out, or
/// the day is up), and a bar runs out. Not while a hue is up anywhere, a watchman is talking
/// to them or taking them in. When anything is forgotten NPC AI is told to forget the face
/// (`settled`, item `forgotten`, place "") and then where they are still wanted (`wanted`).
fn fade_step(world: &mut World, me: Entity) {
    let now = game_hours(world);
    if (now - world.resource::<Law>().checked).abs() < FADE_CHECK_H {
        return;
    }
    world.resource_mut::<Law>().checked = now;
    let at = pos_of(world, me);
    let here = region_of(world, "", at);
    let mut law = world.resource_mut::<Law>();
    for (name, r) in law.regions.iter_mut() {
        if *name == here && (r.bounty > 0 || r.banned_until > 0.0) {
            r.last_seen = now;
        }
    }
    let hue = law.stop.is_some()
        || law.escort.is_some()
        || law.regions.values().any(|r| !r.open.is_empty());
    if hue {
        return;
    }
    let mut said = Vec::new();
    let (mut forgot, mut gone_out) = (false, false);
    for (name, r) in law.regions.iter_mut() {
        if r.leave_by > 0.0 && (*name != here || now >= r.leave_by) {
            r.leave_by = 0.0;
            gone_out = true;
            said.push(if *name == here {
                format!("still in {name} past the day given: the bar holds")
            } else {
                format!("gone from {name}: the bar holds")
            });
        }
        if r.banned_until > 0.0 && now >= r.banned_until {
            r.banned_until = 0.0;
            r.leave_by = 0.0;
            r.barred_rooms.clear();
            forgot = true;
            said.push(format!("the bar on {name} has run out"));
        }
        let from = r.last_seen;
        let (gone, kept): (Vec<Charge>, Vec<Charge>) = r
            .charges
            .drain(..)
            .partition(|c| now - c.hours.max(from) >= fade_days(&c.crime, c.chits) * 24.0);
        r.charges = kept;
        if gone.is_empty() {
            continue;
        }
        let chits: u64 = gone.iter().map(|c| c.chits).sum();
        r.bounty = r.bounty.saturating_sub(chits);
        let crimes: Vec<String> = gone.into_iter().map(|c| c.crime).collect();
        said.push(format!(
            "word of the {} in {name} has faded: {chits} chits forgotten, {} owed",
            crimes.join(", "),
            r.bounty
        ));
        r.history.push(Settled {
            how: "forgotten".into(),
            chits,
            days: 0,
            hours: now,
            crimes,
        });
        if r.history.len() > HISTORY {
            r.history.remove(0);
        }
        forgot = true;
    }
    for n in said {
        law.note(n);
    }
    if forgot && let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() {
        m.write(engine_world::StoryEvent {
            kind: "settled".into(),
            actor: Some(me),
            target: None,
            item: "forgotten".into(),
            place: String::new(),
            amount: 0.0,
        });
    }
    if forgot || gone_out {
        wanted(world, me);
    }
}

/// A lockup's cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Its place id and name.
    pub id: String,
    pub title: String,
    /// Where the player's feet go in it.
    pub feet: DVec3,
    /// Its door (`game.door`'s name; "" none).
    pub door: String,
    /// Where the watchman waits while they go in: the region's guard post (a place of kind
    /// "guard_post"), else the middle of its guard room (kind "lockup"), when it has one.
    pub guard_room: Option<DVec3>,
}

/// The region's lockup: a place of kind "cell" in the region, else one of kind "lockup", else
/// another region's cell (Halfbell's on the Bell Road holds the Valley's thieves too): its
/// name, where the player's feet go (the middle of its room's floor, when the game built a
/// room of that id), its door and the guard's room by it.
pub fn lockup(world: &mut World, region: &str) -> Option<Cell> {
    let sw = world.get_resource::<StoryWorld>().cloned()?;
    let pick = sw
        .places
        .iter()
        .filter(|p| p.region == region || region.is_empty())
        .find(|p| p.kind == "cell")
        .or_else(|| {
            sw.places
                .iter()
                .filter(|p| p.region == region)
                .find(|p| p.kind == "lockup")
        })
        // A region with no lockup of its own sends them to another's cell.
        .or_else(|| sw.places.iter().find(|p| p.kind == "cell"))?
        .clone();
    let feet = crate::quest_world::place_center(world, &pick)?;
    // Where the watchman waits: the nearest "guard_post" place of the cell's region (a spot
    // clear of the open cell door and the way in, its `at`), else the middle of the nearest
    // "lockup" place there (the guard room; not the cell itself).
    let nearest = |world: &mut World, kind: &str| {
        let mut at: Vec<(f64, DVec3)> = sw
            .places
            .iter()
            .filter(|p| p.kind == kind && p.id != pick.id && p.region == pick.region)
            .filter_map(|p| crate::quest_world::place_center(world, p))
            .map(|c| (flat(c, feet), c))
            .collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        at.first().map(|a| a.1)
    };
    let wait = nearest(world, "guard_post").or_else(|| nearest(world, "lockup"));
    Some(Cell {
        id: pick.id.clone(),
        title: pick.title(),
        feet,
        door: pick.door.clone(),
        guard_room: wait.filter(|_| pick.kind == "cell"),
    })
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

fn real_now(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64())
}

/// The days served (the player already where they serve them): the game's jail moves its clock
/// on and takes its toll (the RPG: a skill's progress a day), else the story waits them out;
/// then the bounty is settled. What `story.law {act: "jail"}` answers.
fn serve(world: &mut World, region: &str, owed: u64, cell: Option<&Cell>, goods: &str) -> Json {
    let days = days_owed(world.resource::<Law>(), region, owed);
    let planning = world.contains_resource::<crate::quest_play::Planning>();
    let jailed = if has_api(world, "rpg.jail") && !planning {
        call_api(world, "rpg.jail", json!({"days": days}))
            .ok()
            .filter(|r| r["ok"] != false)
    } else {
        None
    };
    if jailed.is_none() {
        crate::quest_world::wait_hours(world, days as f64 * 24.0);
    }
    let lost: Vec<String> = jailed
        .as_ref()
        .and_then(|r| r["lost"].as_array())
        .map(|l| {
            l.iter()
                .filter_map(|x| x["skill"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    settle(world, region, "jailed", owed, days);
    let at = cell.map(|c| c.title.clone()).unwrap_or_default();
    world.resource_mut::<Law>().note(format!(
        "{} in {}{}{}",
        days_words(days),
        if at.is_empty() {
            "the lockup (none built: served where stopped)".to_string()
        } else {
            at.clone()
        },
        taken_words(goods),
        if lost.is_empty() {
            String::new()
        } else {
            format!("; progress lost in {}", lost.join(", "))
        }
    ));
    json!({"ok": true, "days": days, "cell": at, "taken": goods, "lost": lost})
}

/// The watchman says one of law.yarn's lines in the world (a scene: over his head, the player
/// walking about), at the end of the law's step (a scene can't start from inside the talk whose
/// command asked for it). A shout after a runaway doesn't wait for them to be in earshot.
fn say(world: &mut World, guard_name: &str, node: &str) {
    if guard_name.is_empty() {
        return;
    }
    world
        .resource_mut::<Law>()
        .says
        .push((guard_name.to_string(), node.to_string()));
}

/// Plays the lines [`say`] queued.
fn say_now(world: &mut World) {
    let says = std::mem::take(&mut world.resource_mut::<Law>().says);
    for (guard_name, node) in says {
        play(world, &guard_name, &node);
    }
}

fn play(world: &mut World, guard_name: &str, node: &str) {
    let earshot = if node == "Ran" { 0.0 } else { 14.0 };
    if let Err(e) = call_api(
        world,
        "story.scene",
        json!({"path": LAW_FILE, "node": node, "owner": guard_name, "actors": [guard_name],
               "earshot": earshot}),
    ) {
        world
            .resource_mut::<Law>()
            .note(format!("law.yarn {node} wouldn't play: {e}"));
    }
}

/// Let out: the cell's door opens and the watchman says so.
fn released(world: &mut World, guard_name: Option<&str>) {
    if let Some(g) = guard_name {
        say(world, g, "Released");
    }
}

/// The cell's door: open, shut and locked, or unlocked and open (`game.door`, the game's).
fn door(world: &mut World, name: &str, open: bool) {
    if name.is_empty() {
        return;
    }
    let args = json!({"name": name, "open": open, "locked": !open});
    let done = has_api(world, "game.door") && call_api(world, "game.door", args).is_ok();
    world.resource_mut::<Law>().note(format!(
        "the {name} {}{}",
        if open { "opened" } else { "shut and locked" },
        if done { "" } else { " (no game.door here)" }
    ));
}

/// Sends the watchman walking (NPC AI's `go_to` errand, else a stand-in glide), or stops him
/// where he stands.
fn walk_guard(world: &mut World, e: &Escort, to: Option<DVec3>) {
    let at = to.or_else(|| pos_of(world, e.guard));
    let Some(at) = at else {
        return;
    };
    if has_api(world, "npc.errand") {
        let mut args = json!({
            "who": e.guard.to_bits(),
            "task": "go_to",
            "at": [at.x, at.y, at.z],
            "name": ESCORT_ERRAND,
        });
        if to.is_some() {
            args["facing"] = json!([e.cell_at.x, e.cell_at.y, e.cell_at.z]);
        } else if let Some(p) = player(world).and_then(|p| pos_of(world, p)) {
            args["facing"] = json!([p.x, p.y, p.z]);
        }
        if call_api(world, "npc.errand", args).is_ok() {
            return;
        }
    }
    match to {
        Some(to) => {
            world
                .entity_mut(e.guard)
                .insert(crate::scenes::SceneWalk { to, speed: 1.4 });
        }
        None => {
            world
                .entity_mut(e.guard)
                .remove::<crate::scenes::SceneWalk>();
        }
    }
}

/// His errand done: back to his day.
fn let_guard_go(world: &mut World, e: &Escort) {
    let_go(world, e.guard);
}

/// The law's errand for `guard` is over (NPC AI's `off`), and any stand-in walk.
fn let_go(world: &mut World, guard: Entity) {
    if has_api(world, "npc.errand") {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": guard.to_bits(), "off": true}),
        );
    }
    if let Ok(mut g) = world.get_entity_mut(guard) {
        g.remove::<crate::scenes::SceneWalk>();
    }
}

/// Going quietly with a lockup to go to: the watchman walks them there. `None` when he can't
/// (gone, or the cell is where they stand already): the days pass at once. `night`: held till
/// morning by the night watch, nothing owed (no hue to call off).
fn take_in(
    world: &mut World,
    cell: &Cell,
    stop: &Stop,
    region: &str,
    owed: u64,
    goods: &str,
    night: bool,
) -> Option<Json> {
    let me = player(world)?;
    let p = pos_of(world, me)?;
    let g = pos_of(world, stop.guard)?;
    if stop.guard_name.is_empty() || flat(p, cell.feet) < 2.0 {
        return None;
    }
    // He waits in the guard room, else just outside the cell on the way they come.
    let wait_at = cell.guard_room.unwrap_or_else(|| {
        let mut out = DVec3::new(g.x - cell.feet.x, 0.0, g.z - cell.feet.z);
        if out.length() < 1e-3 {
            out = DVec3::Z;
        }
        cell.feet + out.normalize() * 2.2
    });
    let now = real_now(world);
    let escort = Escort {
        guard: stop.guard,
        guard_name: stop.guard_name.clone(),
        region: region.to_string(),
        owed,
        cell: cell.id.clone(),
        cell_title: cell.title.clone(),
        cell_at: cell.feet,
        door: cell.door.clone(),
        wait_at,
        leg: Leg::Leading,
        since: now,
        keep_up_said: f64::NEG_INFINITY,
        goods: goods.to_string(),
        night,
    };
    walk_guard(world, &escort, Some(wait_at));
    if night {
        let mut law = world.resource_mut::<Law>();
        law.stop = None;
        law.holding = None;
        law.note(format!(
            "{} holds them in {} till morning",
            stop.guard_name, cell.title
        ));
        law.escort = Some(escort);
        return Some(json!({"ok": true, "escort": true, "cell": cell.title, "night": true}));
    }
    // The cry is called off: he has them.
    if let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() {
        m.write(engine_world::StoryEvent {
            kind: "settled".into(),
            actor: Some(me),
            target: Some(stop.guard),
            item: "arrested".into(),
            place: region.into(),
            amount: 0.0,
        });
    }
    let days = days_owed(world.resource::<Law>(), region, owed);
    let mut law = world.resource_mut::<Law>();
    law.stop = None;
    law.note(format!(
        "{} takes them to {} ({} to serve{})",
        stop.guard_name,
        cell.title,
        days_words(days),
        taken_words(goods)
    ));
    law.escort = Some(escort);
    Some(json!({"ok": true, "escort": true, "cell": cell.title, "days": days, "taken": goods}))
}

/// Ran from the watch: [`FLED`] more owed, NPC AI told (`resisted`: the guards go for them)
/// and they are wanted.
fn fled(world: &mut World, region: &str, guard: Option<Entity>, how: &str) {
    let hours = game_hours(world);
    let me = player(world);
    {
        let mut law = world.resource_mut::<Law>();
        let r = law.regions.entry(region.to_string()).or_default();
        r.bounty += FLED;
        r.charges.push(Charge {
            crime: "fled".into(),
            chits: FLED,
            hours,
            ..Default::default()
        });
        law.stop = None;
        let total = law.bounty(region);
        law.note(format!(
            "{how}: {FLED} chits more, {total} owed in {region}"
        ));
    }
    if let Some(mut m) = world.get_resource_mut::<Messages<engine_world::StoryEvent>>() {
        m.write(engine_world::StoryEvent {
            kind: "resisted".into(),
            actor: me,
            target: guard,
            item: "fled".into(),
            place: region.to_string(),
            amount: FLED as f64,
        });
    }
    if let Some(me) = me {
        wanted(world, me);
    }
}

/// The walk to the lockup, a frame at a time.
fn escort_step(world: &mut World, me: Entity) {
    let Some(mut e) = world.resource::<Law>().escort.clone() else {
        return;
    };
    let now = real_now(world);
    let (Some(p), Some(g)) = (pos_of(world, me), pos_of(world, e.guard)) else {
        // He is gone (dead, or taken out of the world): nobody holds them.
        let mut law = world.resource_mut::<Law>();
        law.escort = None;
        law.note("the watchman taking them in is gone: still owed".into());
        return;
    };
    let gap = flat(p, g);
    let ran = gap > RUN_M && flat(p, e.cell_at) > RUN_M * 0.5;
    if ran && matches!(e.leg, Leg::Leading | Leg::Waiting | Leg::AtCell) {
        let_guard_go(world, &e);
        world.resource_mut::<Law>().escort = None;
        say(world, &e.guard_name, "Ran");
        fled(
            world,
            &e.region,
            Some(e.guard),
            "ran on the way to the lockup",
        );
        return;
    }
    let leg = e.leg;
    match leg {
        Leg::Leading => {
            if flat(g, e.wait_at) < ARRIVE_M {
                e.leg = Leg::AtCell;
                e.since = now;
                // The last step onto the spot, facing the cell.
                walk_guard(world, &e, Some(e.wait_at));
                door(world, &e.door.clone(), true);
                say(world, &e.guard_name, "InYouGo");
            } else if gap > LAG_M {
                e.leg = Leg::Waiting;
                e.since = now;
                walk_guard(world, &e, None);
                if now - e.keep_up_said > KEEP_UP_S {
                    e.keep_up_said = now;
                    say(world, &e.guard_name, "KeepUp");
                }
            }
        }
        Leg::Waiting => {
            if gap < CATCH_M {
                e.leg = Leg::Leading;
                e.since = now;
                walk_guard(world, &e, Some(e.wait_at));
            } else if now - e.keep_up_said > KEEP_UP_S {
                e.keep_up_said = now;
                say(world, &e.guard_name, "KeepUp");
            }
        }
        Leg::AtCell => {
            if crate::quest_world::at_place(world, "player", &e.cell) || flat(p, e.cell_at) < 0.8 {
                e.leg = Leg::Locked;
                e.since = now;
                door(world, &e.door.clone(), false);
                let node = if e.night {
                    "LockedTillMorning"
                } else {
                    "Locked"
                };
                say(world, &e.guard_name, node);
            }
        }
        Leg::Locked if e.night => {
            if now - e.since > LOCKED_S {
                // The night passes; at first light the door opens and their pack is turned out.
                night::until_morning(world);
                door(world, &e.door.clone(), true);
                let found = night::search(world, &e.region, &e.guard_name, &e.cell);
                if !found.is_empty() {
                    world.resource_mut::<Law>().escort = None;
                    night::found_talk(world, e.guard, &e.guard_name, &e.region);
                    return;
                }
                say(world, &e.guard_name, "Morning");
                e.leg = Leg::Released;
                e.since = now;
            }
        }
        Leg::Locked => {
            if now - e.since > LOCKED_S {
                let cell = Cell {
                    id: e.cell.clone(),
                    title: e.cell_title.clone(),
                    feet: e.cell_at,
                    door: e.door.clone(),
                    guard_room: None,
                };
                let goods = e.goods.clone();
                serve(world, &e.region, e.owed, Some(&cell), &goods);
                door(world, &e.door.clone(), true);
                released(world, Some(&e.guard_name));
                e.leg = Leg::Released;
                e.since = now;
            }
        }
        Leg::Released => {
            if now - e.since > RELEASED_S {
                let_guard_go(world, &e);
                world.resource_mut::<Law>().escort = None;
                return;
            }
        }
    }
    if e.leg != leg {
        world.resource_mut::<Law>().version += 1;
    }
    if let Some(x) = world.resource_mut::<Law>().escort.as_mut() {
        *x = e;
    }
}

/// What a conversation asks of the law (`story_info("law", what)`).
pub fn info(world: &mut World, what: &str, owner: Option<Entity>) -> Json {
    world.get_resource_or_insert_with(Law::default);
    let region = current_region(world);
    let owed = world.resource::<Law>().bounty(&region);
    match what {
        "bounty" => json!(owed),
        "region" => json!(region),
        "crime" => {
            let law = world.resource::<Law>();
            json!(law.stop.as_ref().map_or_else(
                || {
                    law.regions
                        .get(&region)
                        .map_or("", |r| r.worst())
                        .to_string()
                },
                |s| s.crime.clone()
            ))
        }
        "stolen" => json!(stolen_goods(world).iter().map(|g| g.2).sum::<u64>()),
        "goods" => json!(
            stolen_goods(world)
                .iter()
                .map(|g| g.1.clone())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "days" => json!(days_owed(world.resource::<Law>(), &region, owed)),
        "time" => json!(days_words(days_owed(
            world.resource::<Law>(),
            &region,
            owed
        ))),
        // The watch takes no coin for a life, and nobody talks their way out of one.
        "can_pay" => json!(
            dead::murder_in(world.resource::<Law>(), &region).is_none()
                && chits(world).is_none_or(|c| c >= owed)
        ),
        "can_let_off" => json!(
            owed <= LET_OFF_MAX
                && dead::murder_in(world.resource::<Law>(), &region).is_none()
                && !world
                    .resource::<Law>()
                    .regions
                    .get(&region)
                    .is_some_and(|r| r.let_off)
        ),
        "lockup" => json!(lockup(world, &region).map(|l| l.title).unwrap_or_default()),
        "sanctuary" => {
            if let Some(s) = &world.resource::<Law>().stop {
                return json!(s.sanctuary);
            }
            let at = player(world).and_then(|p| pos_of(world, p));
            json!(sanctuary_at(world, at).is_some())
        }
        // Days left of the bar on the region (0: not barred).
        "barred" => {
            let now = game_hours(world);
            let until = world
                .resource::<Law>()
                .regions
                .get(&region)
                .map_or(0.0, |r| r.banned_until);
            json!(((until - now) / 24.0).max(0.0).ceil() as u64)
        }
        "forfeit" => json!(chits(world).unwrap_or(0).min(owed)),
        "abjure_days" => json!(ABJURE_DAYS),
        "stopped" => json!(world.resource::<Law>().stop.is_some()),
        // The night watch (Round 45): out without a light, times they walked off from the watch
        // in the region, where they lodge there ("" nowhere), the bribe and whether they have it,
        // and what the morning's search found.
        "dark" => json!(
            world
                .resource::<Law>()
                .asked
                .as_ref()
                .is_some_and(|a| a.dark)
        ),
        "walked_off" => json!(
            world
                .resource::<Law>()
                .regions
                .get(&region)
                .map_or(0, |r| r.evaded)
        ),
        "lodging" => json!(night::lodging(world, &region)),
        "bribe" => json!(night::BRIBE),
        "can_bribe" => json!(chits(world).is_none_or(|c| c >= night::BRIBE)),
        "found" => json!(
            world
                .resource::<Law>()
                .regions
                .get(&region)
                .and_then(|r| r.charges.iter().rev().find(|c| c.crime == "theft"))
                .map(|c| c.goods.clone())
                .unwrap_or_default()
        ),
        // Whether the speaker keeps the watch: a guard's or watchman's group (NPC AI's
        // Resident, read through the registry), or a "watch" / "guard" talk tag.
        "watch" => json!(owner.is_some_and(|e| is_watch(world, e))),
        // The fence (Round 46).
        "fence_known" | "fence_trusted" | "fence_wary" | "fence_worth" | "hot" | "hot_days"
        | "has_stolen" | "returnable" | "return_reward" => fence::info(world, what, owner),
        // The town's dead (Round 47).
        "slain" | "wergild" | "can_pay_wergild" | "mourning" | "mourned" | "killed_kin"
        | "buried" => dead::info(world, what, owner),
        // Robbed on the road (Round 49).
        "robbed_by" | "robbed_goods" | "robbery_settled" | "robbery_reported" | "can_report"
        | "robbed_me" | "took_from_me" | "buy_back" | "can_buy_back" | "goods_held"
        | "region_owes" | "answer_days" | "fetching" => robbed::info(world, what, owner),
        _ => Json::Null,
    }
}

/// Whether `e` keeps the watch (NPC AI's `law::is_guard`, by its registered `Resident`).
pub fn is_watch(world: &World, e: Entity) -> bool {
    let watchy = |g: &str| g.contains("guard") || g.contains("watch");
    if world
        .get::<crate::quest_world::Talk>(e)
        .is_some_and(|t| t.tags.iter().any(|t| watchy(t)))
    {
        return true;
    }
    let Some(get) = world
        .get_resource::<engine_core::registry::TypeRegistry>()
        .and_then(|r| r.component("Resident").map(|c| c.get))
    else {
        return false;
    };
    let Some(r) = get(world, e) else {
        return false;
    };
    r["groups"]
        .as_array()
        .is_some_and(|gs| gs.iter().filter_map(Json::as_str).any(watchy))
        || r["schedule"]["blocks"]
            .as_array()
            .is_some_and(|bs| bs.iter().any(|b| b["activity"] == json!("guard")))
}

/// The ledger as JSON (story.law {}, the Story tab).
pub fn describe(world: &mut World) -> Json {
    world.get_resource_or_insert_with(Law::default);
    let region = current_region(world);
    let law = world.resource::<Law>().clone();
    let now = game_hours(world);
    let carried = if law.lifted.is_empty() {
        Vec::new()
    } else {
        stolen_goods(world)
    };
    // Each region as saved, and when word of it fades (hours, if they stay away), how long the
    // bar has to run and how long an abjurer has left to get out.
    let regions: serde_json::Map<String, Json> = law
        .regions
        .iter()
        .map(|(name, r)| {
            let mut j = serde_json::to_value(r).unwrap_or_default();
            let from = if *name == region { now } else { r.last_seen };
            let fade = r
                .charges
                .iter()
                .map(|c| c.hours.max(from) + fade_days(&c.crime, c.chits) * 24.0 - now)
                .fold(f64::INFINITY, f64::min);
            j["fades_in_h"] = if fade.is_finite() {
                json!(fade.max(0.0))
            } else {
                Json::Null
            };
            j["barred_h"] = json!((r.banned_until - now).max(0.0));
            j["leave_h"] = json!(if r.leave_by > 0.0 {
                (r.leave_by - now).max(0.0)
            } else {
                0.0
            });
            (name.clone(), j)
        })
        .collect();
    json!({
        "regions": regions,
        "here": region,
        "hours": now,
        "stop": law.stop.as_ref().map(|s| json!({
            "guard": s.guard_name, "region": s.region, "crime": s.crime, "talk": s.talk,
            "sanctuary": s.sanctuary,
        })),
        "escort": law.escort.as_ref().map(|e| json!({
            "guard": e.guard_name, "region": e.region, "cell": e.cell_title, "door": e.door,
            "leg": format!("{:?}", e.leg).to_lowercase(), "owed": e.owed, "night": e.night,
        })),
        "asked": law.asked.as_ref().map(|a| json!({
            "guard": a.guard_name, "region": a.region, "talk": a.talk, "dark": a.dark,
            "passed": a.passed,
        })),
        "fences": law.fences.iter().map(|(name, f)| json!({
            "name": name, "known": f.known, "worth": f.worth, "trusted": f.trusted(),
            "wary_h": (f.wary_until - now).max(0.0),
        })).collect::<Vec<_>>(),
        "lifted": law.lifted.iter().map(|l| json!({
            "item": l.item, "name": l.name, "owner": l.owner, "region": l.region,
            "hot_h": (l.hours + fade_days("theft", l.worth) * 24.0 - now).max(0.0),
            "carried": carried.iter().any(|c| c.0 == l.item),
        })).collect::<Vec<_>>(),
        "fencing": law.fencing.as_ref().map(|f| f.name.clone()),
        // The dead, with how long till each lying is buried and each household's mourning ends.
        "dead": law.dead.iter().map(|d| {
            let mut j = serde_json::to_value(d).unwrap_or_default();
            j["verdict"] = json!(d.verdict());
            j["bury_in_h"] = if d.buried_h.is_none() && d.found_h.is_some() {
                json!((d.bury_at() - now).max(0.0))
            } else {
                Json::Null
            };
            j["mourned_h"] = json!(d.kin.iter().map(|k| d.mourn_until(k.1) - now)
                .fold(0.0_f64, f64::max));
            j
        }).collect::<Vec<_>>(),
        // Robberies of the player, and a watchman fetching a robber now.
        "robbed": robbed::describe(&law, now),
        "fetching": robbed::fetch_line(world),
        "notes": law.notes,
        "fines": {"trespass": TRESPASS, "theft": THEFT, "assault": ASSAULT, "fled": FLED,
                  "returned": RETURNED, "chits_a_day": CHITS_A_DAY, "most_days": MOST_DAYS,
                  "let_off_max": LET_OFF_MAX, "abjure_days": ABJURE_DAYS,
                  "bribe": night::BRIBE, "morning_hour": night::MORNING_H,
                  "fence_trusted": fence::TRUSTED, "reward_share": fence::REWARD_SHARE,
                  "murder": dead::WERGILD, "bury_hour": dead::BURY_HOUR,
                  "answer_days": robbed::ANSWER_DAYS},
    })
}

/// The console's `bounty`: each region's bounty and charges.
pub fn console(world: &mut World, args: &[&str]) -> Result<String, String> {
    world.get_resource_or_insert_with(Law::default);
    if let ["pardon", region @ ..] = args {
        let region = if region.is_empty() {
            current_region(world)
        } else {
            region.join(" ")
        };
        let r = pardon(world, &region);
        return Ok(format!("{region}: pardoned ({} chits owed)", r["pardoned"]));
    }
    if let [region @ .., n] = args
        && let Ok(n) = n.parse::<u64>()
    {
        let region = if region.is_empty() {
            current_region(world)
        } else {
            region.join(" ")
        };
        let hours = game_hours(world);
        let mut law = world.resource_mut::<Law>();
        let r = law.regions.entry(region.clone()).or_default();
        r.bounty = n;
        if r.charges.is_empty() && n > 0 {
            r.charges.push(Charge {
                crime: "trespass".into(),
                chits: n,
                hours,
                ..Default::default()
            });
        }
        law.version += 1;
        return Ok(format!("{region}: {n} chits owed"));
    }
    let law = world.resource::<Law>().clone();
    if law
        .regions
        .values()
        .all(|r| r.bounty == 0 && r.history.is_empty())
    {
        return Ok("no bounties".into());
    }
    let mut out = Vec::new();
    for (name, r) in &law.regions {
        out.push(format!("{name}: {} chits owed", r.bounty));
        for c in &r.charges {
            out.push(format!(
                "  {} {} chits{}{}",
                c.crime,
                c.chits,
                if c.goods.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", c.goods)
                },
                if c.witness.is_empty() {
                    String::new()
                } else {
                    format!(", seen by {}", c.witness)
                }
            ));
        }
        if r.banned_until > 0.0 {
            out.push(format!(
                "  barred until hour {:.0}{}",
                r.banned_until,
                if r.leave_by > 0.0 {
                    format!(" (to be gone by hour {:.0})", r.leave_by)
                } else {
                    String::new()
                }
            ));
        }
        for s in &r.history {
            out.push(format!(
                "  settled: {} ({} chits{})",
                s.how,
                s.chits,
                if s.days > 0 {
                    format!(", {} days", s.days)
                } else {
                    String::new()
                }
            ));
        }
    }
    Ok(out.join("\n"))
}

/// After a load: the events before it belong to the world that was left; no hue is up.
pub fn after_load(world: &mut World) {
    let cursor = world
        .get_resource::<Messages<engine_world::StoryEvent>>()
        .map(Messages::get_cursor_current);
    let died = world
        .get_resource::<Messages<engine_world::Died>>()
        .map(Messages::get_cursor_current);
    let mut law = world.get_resource_or_insert_with(Law::default);
    if let Some(c) = cursor {
        law.cursor = c.clone();
        law.robbed_cursor = c;
    }
    law.stop = None;
    law.escort = None;
    law.asked = None;
    law.holding = None;
    law.found = None;
    law.fencing = None;
    if let Some(c) = died {
        law.died = c;
    }
    law.graves.clear();
    law.burying.clear();
    law.burial = None;
    law.fetch = None;
    law.passed_by.clear();
    law.taken.clear();
    for r in law.regions.values_mut() {
        r.open.clear();
    }
    law.version += 1;
}

pub fn register(app: &mut App) {
    app.init_resource::<Law>();
    app.register_api(
        "story.law",
        "The law's ledger: each region's bounty, its charges and how it was settled, when word \
         of it fades, any bar, the watchman's stop going on, notes. {act: \"pay\" | \"jail\" | \
         \"let_off\" | \"resist\" | \"abjure\"} does what the watchman's conversation does (pay \
         the bounty, the lockup, let off, run, confess and leave the region from sanctuary); \
         {act: \"answer\" | \"bribe\" | \"hold\"} answers the night watch's question (passed, \
         a few chits to pass, held till morning); {act: \"fence_known\" | \"fence_wary\" | \
         \"fence_open\" | \"fence_close\" | \"return_goods\", fence, reward?} deals with a fence \
         (the speaker's name) or gives an owner back their goods; {act: \"pay_wergild\", kin?} \
         pays the wergild of a murder to the slain's household (the speaker, if one of it); \
         {act: \"report_robbery\", guard} tells the watchman of a robbery of the player (he \
         goes for a robber near enough), {act: \"collect_goods\"} gives back what the watch \
         took off a robber, {act: \"region_answers\"} pays a robbery the region didn't take \
         the robber for in time, {act: \"give_back\" | \"buy_back\", robber} the robber gives \
         back what they took, or sells back the thing for its worth, {act: \"fight\", robber} \
         they set on the player; \
         {act: \"pardon\", region?} clears a region (the one the player is in by default).",
        r#"{"act": "pay"}"#,
        |world, args| {
            let region = args
                .get("region")
                .and_then(Json::as_str)
                .map(str::to_string);
            match (args.get("act").and_then(Json::as_str), region) {
                (Some("pardon"), Some(r)) => Ok(pardon(world, &r)),
                (Some(a), _) if a.starts_with("fence_") || a == "return_goods" => {
                    fence::act(world, a, &args)
                }
                (Some("pay_wergild"), _) => Ok(dead::pay_wergild(world, &args)),
                (Some("report_robbery"), _) => Ok(robbed::report(world, &args)),
                (Some("give_back"), _) => Ok(robbed::give_back(world, &args)),
                (Some("buy_back"), _) => Ok(robbed::buy_back(world, &args)),
                (Some("fight"), _) => Ok(robbed::fight(world, &args)),
                (Some(what), _) => act(world, what),
                (None, _) => Ok(describe(world)),
            }
        },
    );
}
