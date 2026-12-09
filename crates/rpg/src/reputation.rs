//! Reputation: what people think of you, and why.
//!
//! * **Deeds.** What you do that people see or are told of becomes a [`Deed`] on your
//!   [`Reputation`]: a theft, a blow struck, a killing, help given, a fine paid. Its weight
//!   ([`DEEDS`]) follows Fallout: New Vegas's steps (1, 2, 4, 7, 12): a trespass -2, a theft -4,
//!   an assault -7, a murder -12; help +4, defending someone +7, a rescue +12. A crime nobody
//!   saw is not a deed (Kingdom Come: Deliverance). The NPC AI's villagers are the eyes and the
//!   tongues: `witnessed` (saw it, or felt it), `word` (told; first hand or hearsay), `report`,
//!   `accost` and `named` (the guard told) each make that person believe the deed
//!   ([`Belief`]), and `settled` (the fine paid, the time served) answers the crimes of that
//!   region (they count half). Killing someone after striking them turns the assault into a
//!   murder (on the death, or the town's `murder`); killing a bandit is known where it was done
//!   (`slay`). Quests add their own (`rpg.deed`).
//! * **Each person's opinion** ([`Opinion`], on everyone the game makes a person): what is
//!   said of you where they live (their region's standing, and their guild's), what they
//!   themselves saw or were told ([`Evidence`]: saw 1, told 0.6, heard 0.35; half again for
//!   the one it was done to), weighed by their outlook ([`OutlookDef`]: the watch minds a theft one and
//!   a half times; thieves think better of you for one), plus trade (each trade with them a
//!   little, up to [`DEALT_MAX`]) and fellowship (a fellow member of their guild). Kingdom
//!   Come's per-person reputation rolled up to its town, and Morrowind's disposition.
//! * **Standing** per region ("the Valley") and per faction (the guilds and local groups in
//!   `assets/records/rpg/factions.json`, made from the wiki): the deeds known there, by how
//!   many saw or were told (a theft one person saw counts 0.6 until word gets round), weighed
//!   by the region's folk or the faction's outlook, fading by half every
//!   [`HALF_LIFE_DAYS`] game days. Your home region knows you ([`KNOWN_AT_HOME`]).
//!   Seven [`Tier`]s: Hated, Distrusted, Unknown, Known, Respected, Honoured, Revered.
//! * **Guild ranks** from the records (`rpg.join`, `rpg.promote` when standing reaches the next
//!   rank's); a quest gives guild standing with `rpg.standing`.
//! * **Fame and infamy** (Fallout: New Vegas): every known deed, good and bad apart, wider the
//!   more regions know it, fading slowly ([`FAME_HALF_LIFE_DAYS`]); five levels from none to
//!   legendary.
//! * **What it does.** A trader's opinion sets the prices ([`Tier::prices`]: 15% worse when
//!   they distrust you, up to 15% better when they revere you) and one who hates you, or
//!   turned you away (`shun`), won't trade. A change of tier is told ([`RpgEvent::Standing`],
//!   [`RpgEvent::Regard`] for those who saw it, [`RpgEvent::Rank`], [`RpgEvent::Fame`]) as a
//!   toast and a story event, and the facts (`fame`, `infamy`, `standing_<key>`,
//!   `rank_<faction>`) are there for dialogue and quests. Each person's opinion is written as
//!   [`Regard`] (engine_world) for minds: greet, shun, pull the children away, flee a murderer.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_world::{Died, GameClock, GameLoaded, Regard, RegardTier, StoryEvent};
use serde_json::{Map, Value, json};

use crate::api::{arg_str, bump, fail, push_events, who};
use crate::records::RpgRecords;
use crate::stats::Progress;
use crate::{RpgEvent, RpgSettings};

/// Deed kinds and their weights (Fallout: New Vegas's steps 1, 2, 4, 7, 12).
pub const DEEDS: [(&str, f32); 13] = [
    ("trespass", -2.0),
    ("theft", -4.0),
    ("assault", -7.0),
    ("jailbreak", -7.0),
    ("murder", -12.0),
    ("trade", 1.0),
    ("gift", 2.0),
    ("paid", 2.0),
    ("help", 4.0),
    ("heal", 4.0),
    ("slay", 4.0),
    ("defend", 7.0),
    ("rescue", 12.0),
];

/// Standing points per point of a deed's weight.
pub const SCALE: f32 = 5.0;
/// Fame and infamy points per point of a deed's weight.
pub const FAME_SCALE: f32 = 3.0;
/// Standing fades by half in this many game days; fame and infamy in this many.
pub const HALF_LIFE_DAYS: f64 = 40.0;
pub const FAME_HALF_LIFE_DAYS: f64 = 240.0;
/// A crime answered for (fine paid, time served) counts this much.
pub const ANSWERED: f32 = 0.5;
/// Standing in the region you come from, before you do anything.
pub const KNOWN_AT_HOME: f32 = 15.0;
/// What one who was wronged makes of it, besides what they saw.
pub const VICTIM: f32 = 1.5;
/// Opinion points each trade with someone adds, up to [`DEALT_MAX`].
pub const DEALT_STEP: f32 = 0.5;
pub const DEALT_MAX: f32 = 10.0;
/// A fellow member of someone's guild: this, and this per rank.
pub const FELLOW: f32 = 10.0;
pub const FELLOW_PER_RANK: f32 = 5.0;
/// Witnesses within this many game hours of each other saw the same deed (a killing, found
/// and cried over for a while after, within [`JOIN_MURDER_H`]).
pub const JOIN_H: f64 = 0.25;
pub const JOIN_MURDER_H: f64 = 3.0;
/// One who turns you away (`shun`) won't trade for this many game hours.
pub const SHUN_H: f64 = 2.0;
/// Fame and infamy levels: the points each starts at, and its words.
pub const FAME_LEVELS: [(f32, &str); 5] = [
    (0.0, "none"),
    (10.0, "a little"),
    (30.0, "some"),
    (60.0, "a lot"),
    (120.0, "legendary"),
];

/// A deed kind's weight (0 for one not in [`DEEDS`]).
pub fn deed_weight(kind: &str) -> f32 {
    DEEDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(0.0, |(_, w)| *w)
}

/// A rank in a faction (from its wiki page's table).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RankDef {
    pub name: String,
    pub text: String,
    /// The standing it takes (0..100).
    pub standing: f32,
}

/// A faction record: a guild from the wiki, or a local group (villagers, the watch, a gang).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FactionDef {
    pub id: String,
    pub name: String,
    /// `guild`, `folk`, `watch` or `gang`.
    pub group: String,
    /// The wiki's type ("Thieves' guild").
    #[serde(rename = "type")]
    pub kind: String,
    pub base: String,
    pub leader: String,
    pub joinable: bool,
    /// How its members weigh deeds (an outlook record).
    pub outlook: String,
    pub summary: String,
    pub wiki: String,
    pub ranks: Vec<RankDef>,
    pub note: String,
}

impl FactionDef {
    /// Shown on the reputation screen apart from the regions (guilds, the watch, gangs).
    pub fn shown(&self) -> bool {
        self.group != "folk"
    }
}

/// How a kind of people weigh deeds: a multiplier per deed kind (1 for one not named).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OutlookDef {
    pub id: String,
    pub name: String,
    pub deeds: BTreeMap<String, f32>,
}

impl OutlookDef {
    pub fn weigh(&self, kind: &str) -> f32 {
        self.deeds.get(kind).copied().unwrap_or(1.0)
    }
}

/// A standing's tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    Hated,
    Distrusted,
    Unknown,
    Known,
    Respected,
    Honoured,
    Revered,
}

impl Tier {
    pub const ALL: [Tier; 7] = [
        Tier::Hated,
        Tier::Distrusted,
        Tier::Unknown,
        Tier::Known,
        Tier::Respected,
        Tier::Honoured,
        Tier::Revered,
    ];

    /// The tier of a standing or an opinion (-100..100).
    pub fn of(points: f32) -> Tier {
        match points {
            p if p <= -50.0 => Tier::Hated,
            p if p <= -15.0 => Tier::Distrusted,
            p if p < 10.0 => Tier::Unknown,
            p if p < 30.0 => Tier::Known,
            p if p < 60.0 => Tier::Respected,
            p if p < 90.0 => Tier::Honoured,
            _ => Tier::Revered,
        }
    }

    /// -2 (Hated) .. 4 (Revered); 0 is Unknown.
    pub fn index(self) -> i32 {
        self as i32 - 2
    }

    pub fn from_index(i: i32) -> Tier {
        Tier::ALL[(i + 2).clamp(0, 6) as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            Tier::Hated => "Hated",
            Tier::Distrusted => "Distrusted",
            Tier::Unknown => "Unknown",
            Tier::Known => "Known",
            Tier::Respected => "Respected",
            Tier::Honoured => "Honoured",
            Tier::Revered => "Revered",
        }
    }

    /// What one person of this opinion does with you, in words.
    pub fn person(self) -> &'static str {
        match self {
            Tier::Hated => "hates you",
            Tier::Distrusted => "distrusts you",
            Tier::Unknown => "doesn't know you",
            Tier::Known => "knows you",
            Tier::Respected => "thinks well of you",
            Tier::Honoured => "holds you in honour",
            Tier::Revered => "reveres you",
        }
    }

    /// The engine's word for it ([`Regard`], for minds).
    pub fn regard(self) -> RegardTier {
        match self {
            Tier::Hated => RegardTier::Hated,
            Tier::Distrusted => RegardTier::Distrusted,
            Tier::Unknown => RegardTier::Unknown,
            Tier::Known => RegardTier::Known,
            Tier::Respected => RegardTier::Respected,
            Tier::Honoured => RegardTier::Honoured,
            Tier::Revered => RegardTier::Revered,
        }
    }

    /// What a trader of this opinion asks and gives, as factors on the usual (buy, sell);
    /// `None`: they won't trade.
    pub fn prices(self) -> Option<(f32, f32)> {
        match self {
            Tier::Hated => None,
            Tier::Distrusted => Some((1.15, 0.85)),
            Tier::Unknown | Tier::Known => Some((1.0, 1.0)),
            Tier::Respected => Some((0.95, 1.05)),
            Tier::Honoured => Some((0.9, 1.1)),
            Tier::Revered => Some((0.85, 1.15)),
        }
    }
}

/// The fame or infamy level (0..4) of some points.
pub fn fame_level(points: f32) -> usize {
    FAME_LEVELS
        .iter()
        .rposition(|(at, _)| points >= *at)
        .unwrap_or(0)
}

/// How someone came to know of a deed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Evidence {
    /// Was told by someone who heard it from someone.
    #[default]
    Heard,
    /// Was told by one who saw it.
    Told,
    /// Saw it (or felt it).
    Saw,
}

impl Evidence {
    pub fn weight(self) -> f32 {
        match self {
            Evidence::Saw => 1.0,
            Evidence::Told => 0.6,
            Evidence::Heard => 0.35,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Evidence::Saw => "saw it",
            Evidence::Told => "was told",
            Evidence::Heard => "heard talk",
        }
    }
}

/// Something you did that people know of.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Deed {
    pub id: u32,
    /// `theft`, `assault`, `murder`, `help`, ... ([`DEEDS`], or a quest's own).
    pub kind: String,
    /// Its weight, signed (bad deeds below 0).
    pub weight: f32,
    /// The game hour it was done (the last witness's).
    pub at_h: f64,
    /// Where: a place id or a room name, and its region.
    pub place: String,
    pub region: String,
    /// Whom it was done to (a name), if anyone.
    pub to: String,
    /// In words, for the reputation screen.
    pub text: String,
    /// Other regions whose people know of it, and the factions whose members do.
    pub known_in: Vec<String>,
    pub factions: Vec<String>,
    /// How many saw it, and were told of it.
    pub seen_by: u32,
    pub told_to: u32,
    /// Known in its region without witnesses (a quest's deed, a bandit chief slain).
    pub public: bool,
    /// A crime answered for.
    pub answered: bool,
}

impl Deed {
    /// Its standing points now (signed), before reach and outlook.
    pub fn value(&self, now_h: f64) -> f32 {
        let answered = if self.answered && self.weight < 0.0 {
            ANSWERED
        } else {
            1.0
        };
        self.weight * SCALE * fade(now_h - self.at_h, HALF_LIFE_DAYS) * answered
    }

    /// How much of its region knows of it (0..1): 0.6 for one witness, all once three have
    /// seen it or word has gone round.
    pub fn spread(&self) -> f32 {
        if self.public {
            return 1.0;
        }
        let seen = self.seen_by as f32;
        let told = self.told_to as f32;
        if seen <= 0.0 {
            return (0.1 * told).min(0.5);
        }
        (0.6 + 0.2 * (seen - 1.0) + 0.1 * told).min(1.0)
    }

    /// How much `region` knows of it (0..1).
    pub fn reach_region(&self, region: &str) -> f32 {
        if region.is_empty() {
            0.0
        } else if self.region.eq_ignore_ascii_case(region) {
            self.spread()
        } else if self.known_in.iter().any(|r| r.eq_ignore_ascii_case(region)) {
            0.5 * self.spread().max(0.5)
        } else {
            0.0
        }
    }

    /// Whether anyone knows of it.
    pub fn known(&self) -> bool {
        self.public || self.seen_by > 0 || self.told_to > 0
    }
}

/// How much is left after `age_h` game hours of a half-life of `half_days`.
pub fn fade(age_h: f64, half_days: f64) -> f32 {
    0.5f64.powf(age_h.max(0.0) / (half_days * 24.0)) as f32
}

/// The player's reputation: the deeds people know of, standing given outright by quests, guild
/// ranks, and what was last told (for toasts). On the player; saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reputation {
    pub deeds: Vec<Deed>,
    pub next: u32,
    /// Standing given by quests and stories (`rpg.standing`), by region name or faction id.
    pub given: BTreeMap<String, f32>,
    /// The guilds you belong to and your rank in each (0: the first).
    pub ranks: BTreeMap<String, u32>,
    /// The tier (or fame level) last told, by key ("the Valley", "thieves_guild", "fame").
    pub told: BTreeMap<String, i32>,
}

impl Reputation {
    pub fn deed(&self, id: u32) -> Option<&Deed> {
        self.deeds.iter().find(|d| d.id == id)
    }

    /// Adds a deed and gives back its id.
    pub fn add(&mut self, mut d: Deed) -> u32 {
        d.id = self.next;
        self.next += 1;
        let id = d.id;
        self.deeds.push(d);
        id
    }
}

/// One deed someone knows of, and how.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Belief {
    pub deed: u32,
    pub evidence: Evidence,
    pub at_h: f64,
}

/// What one person thinks of the player: who they are (outlook, faction, home place) and what
/// they know. On every person; saved.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opinion {
    /// How they weigh deeds (an outlook record id).
    pub outlook: String,
    /// Their faction (a faction record id).
    pub faction: String,
    /// Their home: a place id or room name, whose region they are of.
    pub place: String,
    pub beliefs: Vec<Belief>,
    /// Trade done with them (opinion points).
    pub dealt: f32,
    /// They turned you away and won't trade until this game hour.
    pub shun_until_h: f64,
    /// The tier last told of them (toasts), once they know anything.
    pub shown: Option<i32>,
}

impl Default for Opinion {
    fn default() -> Self {
        Self {
            outlook: "folk".into(),
            faction: String::new(),
            place: String::new(),
            beliefs: Vec::new(),
            dealt: 0.0,
            shun_until_h: f64::NEG_INFINITY,
            shown: None,
        }
    }
}

impl Opinion {
    pub fn new(faction: &str, outlook: &str, place: &str) -> Self {
        Self {
            outlook: if outlook.is_empty() { "folk" } else { outlook }.to_string(),
            faction: faction.to_string(),
            place: place.to_string(),
            ..Default::default()
        }
    }
}

/// The trader the player is dealing with now (set by `rpg.trade`, `rpg.buy`, `rpg.sell`):
/// their opinion sets the prices.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dealing(pub Entity);

/// The regions of places, and the player's region now. Filled by the game from its places.
#[derive(Resource, Debug, Clone, Default)]
pub struct Regions {
    /// Place id (or room name) -> region name.
    pub of_place: BTreeMap<String, String>,
    /// Place id -> its name ("Halfbell"), for deeds in words.
    pub names: BTreeMap<String, String>,
    /// The region the player is in now, and the smallest place they are in (a deed seen
    /// outdoors, where no room names it, was done there).
    pub here: String,
    pub here_place: String,
}

impl Regions {
    /// The region of a place or room ("halfbell.yard"): its own, else its parent's.
    pub fn of(&self, place: &str) -> Option<&str> {
        let mut p = place;
        loop {
            if let Some(r) = self.of_place.get(p) {
                return Some(r.as_str());
            }
            p = &p[..p.rfind('.')?];
        }
    }

    /// The region of a place, else the player's.
    pub fn of_or_here(&self, place: &str) -> String {
        self.of(place).unwrap_or(&self.here).to_string()
    }

    /// The name of the place a room is in ("halfbell.yard" -> "Halfbell").
    pub fn place_name(&self, place: &str) -> Option<&str> {
        let top = place.split('.').next()?;
        self.names.get(top).map(String::as_str)
    }
}

/// The story events and deaths waiting for [`hear`].
#[derive(Resource, Debug, Default)]
pub struct Heard {
    pub story: Vec<StoryEvent>,
    pub died: Vec<Died>,
    /// Real seconds of the next check for standings that faded.
    next_check_s: f64,
    /// The one your hand was last felt on or struck (name, game hour): a theft's victim.
    victim: Option<(String, f64)>,
}

/// The story words that move reputation.
const WORDS: [&str; 9] = [
    "witnessed",
    "murder",
    "named",
    "word",
    "report",
    "accost",
    "settled",
    "shun",
    "crime",
];

/// Gathers the words and deaths for [`hear`]; true when there is something to hear, or it is
/// time to look at standings again (`Update`).
pub fn listen(
    mut story: MessageReader<StoryEvent>,
    mut died: MessageReader<Died>,
    mut loaded: MessageReader<GameLoaded>,
    time: Res<Time>,
    mut heard: ResMut<Heard>,
) -> bool {
    let words = story
        .read()
        .filter(|e| WORDS.contains(&e.kind.as_str()))
        .cloned();
    heard.story.extend(words);
    let deaths = died.read().filter(|d| d.killer.is_some()).copied();
    heard.died.extend(deaths);
    // A load: what was said before belongs to the world that was left.
    if loaded.read().count() > 0 {
        heard.story.clear();
        heard.died.clear();
        heard.victim = None;
        return false;
    }
    let now = time.elapsed_secs_f64();
    let due = now >= heard.next_check_s;
    if due {
        heard.next_check_s = now + 5.0;
    }
    due || !heard.story.is_empty() || !heard.died.is_empty()
}

/// Game hours now (the game's clock, else world time at the rules' timescale).
pub fn game_hours(world: &World) -> f64 {
    if let Some(c) = world.get_resource::<GameClock>() {
        return c.total_hours();
    }
    let t = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64());
    let scale = world
        .get_resource::<RpgSettings>()
        .map_or(30.0, |s| f64::from(s.timescale));
    t * scale / 3600.0
}

/// The deed kind a story word's item names (the NPC AI's crimes), if it is one.
fn crime_kind(item: &str) -> Option<&'static str> {
    match item {
        "theft" => Some("theft"),
        "trespass" => Some("trespass"),
        "assault" => Some("assault"),
        "murder" => Some("murder"),
        _ => None,
    }
}

/// Whether a deed of kind `deed` is the crime a villager names `said` (they call a killing an
/// assault).
fn same_crime(deed: &str, said: &str) -> bool {
    deed == said || (said == "assault" && deed == "murder")
}

/// Hears what people saw, told and settled, and the player's killings; tells what changed.
pub fn hear(world: &mut World) {
    let (story, died) = {
        let mut h = world.resource_mut::<Heard>();
        (std::mem::take(&mut h.story), std::mem::take(&mut h.died))
    };
    let Some(me) = crate::api::player(world) else {
        return;
    };
    if world.get::<Reputation>(me).is_none() {
        if world.get::<Progress>(me).is_none() {
            return;
        }
        world.entity_mut(me).insert(Reputation::default());
    }
    let now = game_hours(world);
    let mut saw = Vec::new();
    for ev in &story {
        let mine = ev.actor == Some(me);
        match ev.kind.as_str() {
            // Your own crime, told by the rules: whose pocket, whom you struck.
            "crime" if mine => {
                if let Some(t) = ev.target
                    && world.get::<Opinion>(t).is_some()
                    && let Some(n) = world.get::<Name>(t)
                {
                    let n = n.as_str().to_string();
                    world.resource_mut::<Heard>().victim = Some((n, now));
                }
            }
            "witnessed" if mine => {
                if let (Some(t), Some(k)) = (ev.target, crime_kind(&ev.item))
                    && believe(world, me, t, k, &ev.place, Evidence::Saw, now).is_some()
                {
                    saw.push(t);
                }
            }
            "word" if mine => {
                if let (Some(t), Some(k)) = (ev.target, crime_kind(&ev.item)) {
                    let ev_ = if ev.amount >= 1.0 {
                        Evidence::Told
                    } else {
                        Evidence::Heard
                    };
                    believe(world, me, t, k, &ev.place, ev_, now);
                }
            }
            // The town's word that a blow it knew of killed (the NPC AI's `murder`).
            "murder" if mine => {
                if let Some(t) = ev.target {
                    let name = world
                        .get::<Name>(t)
                        .map(|n| n.as_str().to_string())
                        .unwrap_or_default();
                    murdered(world, me, &name, now);
                }
            }
            "report" | "accost" | "named" if mine => {
                if let (Some(t), Some(k)) = (ev.target, crime_kind(&ev.item)) {
                    believe(world, me, t, k, &ev.place, Evidence::Told, now);
                }
            }
            "shun" if mine => {
                if let Some(t) = ev.target
                    && let Some(mut op) = world.get_mut::<Opinion>(t)
                {
                    op.shun_until_h = now + SHUN_H;
                }
            }
            // Paid, served or pardoned (a bounty the law forgot is not answered for).
            "settled" if (mine || ev.target == Some(me)) && ev.item != "forgotten" => {
                answer(world, me, &ev.place)
            }
            _ => {}
        }
    }
    for d in &died {
        if d.killer == Some(me) {
            slain(world, me, d.entity, now);
        }
    }
    tell(world, me, now, &saw);
    write_regard(world, me, now);
}

/// Each person's [`Regard`] of the player, for minds (greet, shun, flee), written where it
/// changed (after what they heard, and as it fades; again after a load, as it isn't saved).
pub fn write_regard(world: &mut World, me: Entity, now: f64) {
    let mut q = world.query::<(Entity, &Opinion, Option<&Name>, Option<&Regard>)>();
    let world_ref: &World = world;
    let Some(v) = View::of(world_ref, me, now) else {
        return;
    };
    let changed: Vec<(Entity, Regard)> = q
        .iter(world_ref)
        .filter_map(|(e, op, name, old)| {
            let name = name.map_or("", |n| n.as_str());
            let points = v.opinion(op, name);
            let fears = op
                .beliefs
                .iter()
                .any(|b| v.rep.deed(b.deed).is_some_and(|d| d.kind == "murder"));
            let r = Regard {
                of: me,
                value: points.round().clamp(-100.0, 100.0) as i8,
                tier: Tier::of(points).regard(),
                fears,
            };
            (old != Some(&r)).then_some((e, r))
        })
        .collect();
    for (e, r) in changed {
        world.entity_mut(e).insert(r);
    }
}

/// `person` comes to know of your `kind` of deed at `place`, by `evidence`: the deed they saw
/// (one of that kind done there just now, else a new one), or the last of that kind they
/// hadn't known. Gives back the deed's id.
pub fn believe(
    world: &mut World,
    me: Entity,
    person: Entity,
    kind: &str,
    place: &str,
    evidence: Evidence,
    now: f64,
) -> Option<u32> {
    if person == me || world.get_entity(person).is_err() {
        return None;
    }
    if world.get::<Opinion>(person).is_none() {
        world.entity_mut(person).insert(Opinion::default());
    }
    let regions = world.get_resource::<Regions>().cloned().unwrap_or_default();
    let op = world.get::<Opinion>(person)?.clone();
    let name = world
        .get::<Name>(person)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default();
    // What they thought before they knew anything (so the first deed's change is told).
    let shown = match op.shown {
        Some(s) => s,
        None => {
            let v = View::of(world, me, now)?;
            Tier::of(v.opinion(&op, &name)).index()
        }
    };
    let place = if place.is_empty() {
        regions.here_place.as_str()
    } else {
        place
    };
    let region = regions.of_or_here(place);
    let victim = world
        .resource::<Heard>()
        .victim
        .clone()
        .filter(|(_, at)| (now - at).abs() <= JOIN_H)
        .map(|(n, _)| n);
    let their_region = regions.of(&op.place).map(str::to_string);
    let mut rep = world.get_mut::<Reputation>(me)?;
    let found = match evidence {
        Evidence::Saw => rep.deeds.iter().rposition(|d| {
            same_crime(&d.kind, kind)
                && d.region.eq_ignore_ascii_case(&region)
                && (now - d.at_h).abs()
                    <= if kind == "murder" {
                        JOIN_MURDER_H
                    } else {
                        JOIN_H
                    }
        }),
        _ => rep
            .deeds
            .iter()
            .rposition(|d| same_crime(&d.kind, kind) && !op.beliefs.iter().any(|b| b.deed == d.id))
            .or_else(|| rep.deeds.iter().rposition(|d| same_crime(&d.kind, kind))),
    };
    let i = match found {
        Some(i) => i,
        // Only what someone saw makes a new deed; talk of one we never had is talk.
        None if evidence == Evidence::Saw => {
            let to = if kind == "theft" || kind == "assault" {
                victim.unwrap_or_default()
            } else {
                String::new()
            };
            let text = deed_words(kind, &to, regions.place_name(place));
            rep.add(Deed {
                kind: kind.to_string(),
                weight: deed_weight(kind),
                at_h: now,
                place: place.to_string(),
                region: region.clone(),
                to,
                text,
                ..Default::default()
            });
            rep.deeds.len() - 1
        }
        None => return None,
    };
    let id = rep.deeds[i].id;
    let had = op.beliefs.iter().find(|b| b.deed == id).map(|b| b.evidence);
    if had.is_some_and(|h| h >= evidence) {
        return Some(id);
    }
    {
        let d = &mut rep.deeds[i];
        match (had, evidence) {
            (_, Evidence::Saw) => {
                d.seen_by += 1;
                d.at_h = d.at_h.max(now);
            }
            (None, _) => d.told_to += 1,
            _ => {}
        }
        if let Some(r) = &their_region
            && !d.region.eq_ignore_ascii_case(r)
            && !d.known_in.iter().any(|k| k.eq_ignore_ascii_case(r))
        {
            d.known_in.push(r.clone());
        }
        if !op.faction.is_empty() && !d.factions.contains(&op.faction) {
            d.factions.push(op.faction.clone());
        }
    }
    let mut op = world.get_mut::<Opinion>(person)?;
    op.beliefs.retain(|b| b.deed != id);
    op.beliefs.push(Belief {
        deed: id,
        evidence,
        at_h: now,
    });
    op.shown = Some(shown);
    Some(id)
}

/// A deed in words: "Caught stealing from Hob Garrow at Halfbell".
pub fn deed_words(kind: &str, to: &str, place: Option<&str>) -> String {
    let mut s = match (kind, to.is_empty()) {
        ("theft", false) => format!("Caught stealing from {to}"),
        ("theft", true) => "Seen stealing".to_string(),
        ("trespass", _) => "Found where you had no business".to_string(),
        ("assault", false) => format!("Struck {to}"),
        ("assault", true) => "Seen striking someone".to_string(),
        ("murder", false) => format!("Killed {to}"),
        ("murder", true) => "Seen killing someone".to_string(),
        ("slay", false) => format!("Killed {to}"),
        ("slay", true) => "Killed an outlaw".to_string(),
        ("paid", _) => "Paid what you owed".to_string(),
        (k, false) => format!("{} {to}", capital(k)),
        (k, true) => capital(k),
    };
    if let Some(p) = place.filter(|p| !p.is_empty()) {
        s.push_str(" at ");
        s.push_str(p);
    }
    s
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The crimes of a region are answered for: `place` is the region (the bounties say it so) or a
/// place in it; none, all of them.
fn answer(world: &mut World, me: Entity, place: &str) {
    let region = world.get_resource::<Regions>().and_then(|r| {
        r.of(place).map(str::to_string).or_else(|| {
            r.of_place
                .values()
                .find(|v| v.eq_ignore_ascii_case(place))
                .cloned()
        })
    });
    let region = region.or_else(|| (!place.is_empty()).then(|| place.to_string()));
    if let Some(mut rep) = world.get_mut::<Reputation>(me) {
        for d in rep.deeds.iter_mut().filter(|d| d.weight < 0.0) {
            if region
                .as_deref()
                .is_none_or(|r| d.region.eq_ignore_ascii_case(r))
            {
                d.answered = true;
            }
        }
    }
}

/// You killed `victim`: an outlaw's death is known where it was done; anyone else's turns the
/// blow people saw into a murder (none seen: nobody knows).
fn slain(world: &mut World, me: Entity, victim: Entity, now: f64) {
    let Some(op) = world.get::<Opinion>(victim).cloned() else {
        return;
    };
    let name = world
        .get::<Name>(victim)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default();
    if op.outlook != "bandits" {
        murdered(world, me, &name, now);
        return;
    }
    let regions = world.get_resource::<Regions>().cloned().unwrap_or_default();
    if let Some(mut rep) = world.get_mut::<Reputation>(me) {
        let region = regions.of_or_here(&op.place);
        let text = deed_words("slay", &name, regions.place_name(&op.place));
        rep.add(Deed {
            kind: "slay".into(),
            weight: deed_weight("slay"),
            at_h: now,
            place: op.place.clone(),
            region,
            to: name,
            text,
            public: true,
            ..Default::default()
        });
    }
}

/// The blow people saw (on `name`, or on someone unnamed, within the hour) killed: a murder.
fn murdered(world: &mut World, me: Entity, name: &str, now: f64) {
    let regions = world.get_resource::<Regions>().cloned().unwrap_or_default();
    let Some(mut rep) = world.get_mut::<Reputation>(me) else {
        return;
    };
    if let Some(d) =
        rep.deeds.iter_mut().rev().find(|d| {
            d.kind == "assault" && (d.to.is_empty() || d.to == name) && now - d.at_h <= 1.0
        })
    {
        d.kind = "murder".into();
        d.weight = deed_weight("murder");
        d.to = name.to_string();
        let place = regions.place_name(&d.place).map(str::to_string);
        d.text = deed_words("murder", name, place.as_deref());
    }
}

/// A read-only look at the player's reputation for sums.
pub struct View<'a> {
    pub rep: &'a Reputation,
    pub records: &'a RpgRecords,
    pub regions: Option<&'a Regions>,
    pub now: f64,
    /// The region the player comes from (their origin's home).
    pub home: String,
}

static NO_OUTLOOK: std::sync::LazyLock<OutlookDef> = std::sync::LazyLock::new(OutlookDef::default);

impl<'a> View<'a> {
    pub fn of(world: &'a World, me: Entity, now: f64) -> Option<View<'a>> {
        let rep = world.get::<Reputation>(me)?;
        let records = world.get_resource::<RpgRecords>()?;
        let home = world
            .get::<Progress>(me)
            .and_then(|p| records.origins.get(&p.origin))
            .map(|o| o.home.clone())
            .unwrap_or_default();
        Some(View {
            rep,
            records,
            regions: world.get_resource::<Regions>(),
            now,
            home,
        })
    }

    fn outlook(&self, id: &str) -> &OutlookDef {
        self.records
            .outlooks
            .get(id)
            .or_else(|| self.records.outlooks.get("folk"))
            .unwrap_or(&NO_OUTLOOK)
    }

    /// Standing (-100..100) in a region (by name) or with a faction (by id).
    pub fn standing(&self, key: &str) -> f32 {
        let mut s = self.rep.given.get(key).copied().unwrap_or(0.0);
        match self.records.factions.get(key) {
            Some(f) => {
                let o = self.outlook(&f.outlook);
                for d in &self.rep.deeds {
                    if d.factions.iter().any(|x| x == key) {
                        s += d.value(self.now) * o.weigh(&d.kind);
                    }
                }
            }
            None => {
                if !self.home.is_empty() && key.eq_ignore_ascii_case(&self.home) {
                    s += KNOWN_AT_HOME;
                }
                let o = self.outlook("folk");
                for d in &self.rep.deeds {
                    let reach = d.reach_region(key);
                    if reach > 0.0 {
                        s += d.value(self.now) * o.weigh(&d.kind) * reach;
                    }
                }
            }
        }
        s.clamp(-100.0, 100.0)
    }

    /// What one person (called `name`) thinks of you (-100..100), and why, in parts.
    pub fn opinion_parts(&self, op: &Opinion, name: &str) -> Vec<(f32, String)> {
        let mut parts = Vec::new();
        let region = self
            .regions
            .and_then(|r| r.of(&op.place))
            .map(str::to_string);
        let faction = self.records.factions.get(&op.faction).filter(|f| f.shown());
        let r = region.as_deref().map(|r| self.standing(r));
        let f = faction.map(|f| self.standing(&f.id));
        match (r, f) {
            (Some(r), Some(f)) => {
                parts.push((0.5 * r, format!("what {} says of you", region.unwrap())));
                parts.push((0.5 * f, format!("what {} says", faction.unwrap().name)));
            }
            (Some(r), None) => parts.push((r, format!("what {} says of you", region.unwrap()))),
            (None, Some(f)) => parts.push((f, format!("what {} says", faction.unwrap().name))),
            (None, None) => {}
        }
        if let Some(rank) = self.rep.ranks.get(&op.faction) {
            parts.push((
                FELLOW + FELLOW_PER_RANK * *rank as f32,
                "a fellow member".to_string(),
            ));
        }
        let o = self.outlook(&op.outlook);
        for b in &op.beliefs {
            let Some(d) = self.rep.deed(b.deed) else {
                continue;
            };
            let victim = if !d.to.is_empty() && d.to == name {
                VICTIM
            } else {
                1.0
            };
            let v = d.value(self.now) * o.weigh(&d.kind) * b.evidence.weight() * victim;
            if v.abs() >= 0.05 {
                let how = if victim > 1.0 {
                    "it was done to them"
                } else {
                    b.evidence.word()
                };
                parts.push((v, format!("{} ({how})", d.text)));
            }
        }
        if op.dealt > 0.0 {
            parts.push((op.dealt, "trade with them".to_string()));
        }
        parts
    }

    pub fn opinion(&self, op: &Opinion, name: &str) -> f32 {
        self.opinion_parts(op, name)
            .iter()
            .map(|(v, _)| v)
            .sum::<f32>()
            .clamp(-100.0, 100.0)
    }

    /// Fame and infamy points.
    pub fn fame(&self) -> (f32, f32) {
        let folk = self.outlook("folk");
        let (mut fame, mut infamy) = (0.0, 0.0);
        for d in self.rep.deeds.iter().filter(|d| d.known()) {
            let answered = if d.answered && d.weight < 0.0 {
                ANSWERED
            } else {
                1.0
            };
            let wide = 1.0 + 0.5 * d.known_in.len() as f32;
            let v = d.weight
                * FAME_SCALE
                * folk.weigh(&d.kind)
                * wide
                * answered
                * fade(self.now - d.at_h, FAME_HALF_LIFE_DAYS);
            if v > 0.0 {
                fame += v;
            } else {
                infamy -= v;
            }
        }
        (fame, infamy)
    }

    /// The regions anyone knows you in (your home first), and the factions shown with any
    /// standing or a rank.
    pub fn keys(&self) -> (Vec<String>, Vec<String>) {
        let mut regions: Vec<String> = Vec::new();
        let add = |r: &str, regions: &mut Vec<String>| {
            if !r.is_empty() && !regions.iter().any(|x| x.eq_ignore_ascii_case(r)) {
                regions.push(r.to_string());
            }
        };
        if let Some(r) = self.regions {
            // The home region by the places' spelling ("the Valley", not "The Valley").
            let home = r
                .of_place
                .values()
                .find(|v| v.eq_ignore_ascii_case(&self.home))
                .cloned()
                .unwrap_or_else(|| self.home.clone());
            add(&home, &mut regions);
            add(&r.here, &mut regions);
        } else {
            add(&self.home, &mut regions);
        }
        let mut factions: Vec<String> = Vec::new();
        for d in &self.rep.deeds {
            add(&d.region, &mut regions);
            for r in &d.known_in {
                add(r, &mut regions);
            }
            for f in &d.factions {
                if !factions.contains(f) {
                    factions.push(f.clone());
                }
            }
        }
        for k in self.rep.given.keys() {
            if self.records.factions.contains_key(k) {
                if !factions.contains(k) {
                    factions.push(k.clone());
                }
            } else {
                add(k, &mut regions);
            }
        }
        for k in self.rep.ranks.keys() {
            if !factions.contains(k) {
                factions.push(k.clone());
            }
        }
        factions.retain(|f| self.records.factions.get(f).is_some_and(FactionDef::shown));
        (regions, factions)
    }

    /// The rank you hold in a faction (its index), if a member.
    pub fn rank(&self, faction: &str) -> Option<u32> {
        self.rep.ranks.get(faction).copied()
    }
}

/// A key's slug for facts: "the Bell Road" -> "bell_road", "thieves_guild" stays.
pub fn slug(key: &str) -> String {
    let lower = key.to_lowercase();
    let lower = lower.strip_prefix("the ").unwrap_or(&lower);
    let mut s = String::new();
    for c in lower.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('_') {
            s.push('_');
        }
    }
    s.trim_matches('_').to_string()
}

/// Tells the tiers, fame and opinions that changed since last told (toasts, story events).
pub fn tell(world: &mut World, me: Entity, now: f64, saw: &[Entity]) {
    let mut events = Vec::new();
    let mut told: Vec<(String, i32)> = Vec::new();
    let mut shown: Vec<(Entity, i32)> = Vec::new();
    // Everyone who knows anything.
    let knowing: Vec<(Entity, Opinion, String)> = {
        let mut q = world.query::<(Entity, &Opinion, Option<&Name>)>();
        q.iter(world)
            .filter(|(_, op, _)| op.shown.is_some())
            .map(|(e, op, n)| {
                let n = n.map(|n| n.as_str().to_string()).unwrap_or_default();
                (e, op.clone(), n)
            })
            .collect()
    };
    {
        let Some(v) = View::of(world, me, now) else {
            return;
        };
        let (regions, factions) = v.keys();
        let home = |k: &str| !v.home.is_empty() && k.eq_ignore_ascii_case(&v.home);
        for key in regions.iter().chain(factions.iter()) {
            let points = v.standing(key);
            let tier = Tier::of(points).index();
            let base = if home(key) {
                Tier::of(KNOWN_AT_HOME).index()
            } else {
                0
            };
            let before = v.rep.told.get(key).copied().unwrap_or(base);
            if tier != before {
                let name = v
                    .records
                    .factions
                    .get(key)
                    .map_or_else(|| key.clone(), |f| f.name.clone());
                events.push(RpgEvent::Standing {
                    who: me,
                    key: key.clone(),
                    name,
                    tier: Tier::from_index(tier).name().to_string(),
                    rose: tier > before,
                });
                told.push((key.clone(), tier));
            }
        }
        let (fame, infamy) = v.fame();
        for (key, points) in [("fame", fame), ("infamy", infamy)] {
            let level = fame_level(points) as i32;
            let before = v.rep.told.get(key).copied().unwrap_or(0);
            if level != before {
                events.push(RpgEvent::Fame {
                    who: me,
                    kind: key.to_string(),
                    level: FAME_LEVELS[level as usize].1.to_string(),
                    rose: level > before,
                });
                told.push((key.to_string(), level));
            }
        }
        // Told when one who saw it changed their mind.
        let mut regard = 0;
        for (e, op, name) in knowing {
            let Some(was) = op.shown else {
                continue;
            };
            let tier = Tier::of(v.opinion(&op, &name)).index();
            if tier == was {
                continue;
            }
            shown.push((e, tier));
            if saw.contains(&e) && regard < 3 && !name.is_empty() {
                regard += 1;
                events.push(RpgEvent::Regard {
                    who: me,
                    person: e,
                    name,
                    tier: Tier::from_index(tier).person().to_string(),
                    rose: tier > was,
                });
            }
        }
    }
    if let Some(mut rep) = world.get_mut::<Reputation>(me) {
        for (k, t) in told {
            rep.told.insert(k, t);
        }
    }
    for (e, t) in shown {
        if let Some(mut op) = world.get_mut::<Opinion>(e) {
            op.shown = Some(t);
        }
    }
    if !events.is_empty() {
        push_events(world, events);
        bump(world);
    }
}

/// What a trader's opinion makes of the prices: (buy, sell) factors, `None` if they won't
/// trade (they hate you, or turned you away).
pub fn trade_terms(world: &World, buyer: Entity, merchant: Entity) -> Option<(f32, f32)> {
    let Some(op) = world.get::<Opinion>(merchant) else {
        return Some((1.0, 1.0));
    };
    let now = game_hours(world);
    if now < op.shun_until_h {
        return None;
    }
    let Some(v) = View::of(world, buyer, now) else {
        return Some((1.0, 1.0));
    };
    let name = world
        .get::<Name>(merchant)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default();
    Tier::of(v.opinion(op, &name)).prices()
}

/// A trade with `merchant` warms them a little.
pub fn dealt(world: &mut World, merchant: Entity) {
    if let Some(mut op) = world.get_mut::<Opinion>(merchant) {
        op.dealt = (op.dealt + DEALT_STEP).min(DEALT_MAX);
    }
}

/// Facts for dialogue and quests: `fame`, `infamy` (levels 0..4), `standing_<key>` (points),
/// `tier_<key>` (-2..4), `rank_<faction>` (1 for the first rank; 0 not a member).
pub fn facts(world: &World, me: Entity, f: &mut Map<String, Value>) {
    let now = game_hours(world);
    let Some(v) = View::of(world, me, now) else {
        return;
    };
    let (fame, infamy) = v.fame();
    f.insert("fame".into(), json!(fame_level(fame)));
    f.insert("infamy".into(), json!(fame_level(infamy)));
    let (regions, factions) = v.keys();
    for k in regions.iter().chain(factions.iter()) {
        let s = v.standing(k);
        f.insert(format!("standing_{}", slug(k)), json!(s.round()));
        f.insert(format!("tier_{}", slug(k)), json!(Tier::of(s).index()));
    }
    for (k, r) in &v.rep.ranks {
        f.insert(format!("rank_{k}"), json!(r + 1));
    }
}

fn standing_json(v: &View, key: &str) -> Value {
    let points = v.standing(key);
    let tier = Tier::of(points);
    let mut out = json!({
        "key": key, "slug": slug(key), "points": points.round(), "tier": tier.name(),
        "index": tier.index(),
    });
    if let Some(f) = v.records.factions.get(key) {
        out["name"] = json!(f.name);
        out["group"] = json!(f.group);
        out["type"] = json!(f.kind);
        out["joinable"] = json!(f.joinable);
        let rank = v.rank(key);
        out["member"] = json!(rank.is_some());
        if let Some(r) = rank.and_then(|r| f.ranks.get(r as usize)) {
            out["rank"] = json!(r.name);
            out["rank_text"] = json!(r.text);
        }
        let next = rank.map_or(0, |r| r as usize + 1);
        if let Some(n) = f.ranks.get(next) {
            out["next_rank"] = json!(n.name);
            out["next_standing"] = json!(n.standing);
        }
    } else {
        out["name"] = json!(key);
    }
    out
}

/// The player's whole reputation as JSON (`rpg.reputation`, the reputation screen).
pub fn summary(world: &World, me: Entity) -> Option<Value> {
    let now = game_hours(world);
    let v = View::of(world, me, now)?;
    let (fame, infamy) = v.fame();
    let (regions, factions) = v.keys();
    let mut deeds: Vec<&Deed> = v.rep.deeds.iter().filter(|d| d.known()).collect();
    deeds.sort_by(|a, b| b.at_h.total_cmp(&a.at_h));
    Some(json!({
        "fame": fame.round(), "fame_level": FAME_LEVELS[fame_level(fame)].1,
        "infamy": infamy.round(), "infamy_level": FAME_LEVELS[fame_level(infamy)].1,
        "here": v.regions.map(|r| r.here.clone()).unwrap_or_default(),
        "home": v.home,
        "regions": regions.iter().map(|k| standing_json(&v, k)).collect::<Vec<_>>(),
        "factions": factions.iter().map(|k| standing_json(&v, k)).collect::<Vec<_>>(),
        "deeds": deeds.iter().map(|d| json!({
            "id": d.id, "kind": d.kind, "text": d.text, "region": d.region,
            "at_h": d.at_h, "seen_by": d.seen_by, "told_to": d.told_to,
            "answered": d.answered, "good": d.weight > 0.0,
            "value": (d.value(now) * d.spread()).round(),
        })).collect::<Vec<_>>(),
    }))
}

/// One person's opinion of the player as JSON (`rpg.opinion`).
pub fn opinion_json(world: &World, me: Entity, person: Entity) -> Result<Value, String> {
    let op = world
        .get::<Opinion>(person)
        .cloned()
        .unwrap_or_else(|| Opinion::new("", "folk", ""));
    let now = game_hours(world);
    let v = View::of(world, me, now).ok_or("no reputation yet (rpg.new_character)")?;
    let name = world
        .get::<Name>(person)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default();
    let parts = v.opinion_parts(&op, &name);
    let points = v.opinion(&op, &name);
    let tier = Tier::of(points);
    Ok(json!({
        "name": name, "points": points.round(), "tier": tier.name(), "index": tier.index(),
        "words": tier.person(), "faction": op.faction, "outlook": op.outlook,
        "trades": now >= op.shun_until_h && tier.prices().is_some(),
        "parts": parts.iter().map(|(v, why)| json!({"value": v.round(), "why": why})).collect::<Vec<_>>(),
    }))
}

fn reputation_of(world: &mut World, me: Entity) -> Result<(), String> {
    if world.get::<Reputation>(me).is_none() {
        if world.get::<Progress>(me).is_none() {
            return Err("no character yet: rpg.new_character makes one".into());
        }
        world.entity_mut(me).insert(Reputation::default());
    }
    Ok(())
}

fn faction_arg(world: &World, args: &Value) -> Result<FactionDef, String> {
    let id = arg_str(args, "faction")?;
    world
        .resource::<RpgRecords>()
        .factions
        .get(id)
        .cloned()
        .ok_or_else(|| {
            format!("no faction '{id}' (records.list {{\"kind\": \"faction\"}} lists them)")
        })
}

fn told_now(world: &mut World, me: Entity) {
    let now = game_hours(world);
    tell(world, me, now, &[]);
}

pub fn register(app: &mut App) {
    app.register_api(
        "rpg.reputation",
        "The player's reputation: fame and infamy (points and words), standing per region and \
         faction ({points -100..100, tier, rank, next_rank}), and the deeds people know of.",
        r#"{}"#,
        |world, args| {
            let e = who(world, &args)?;
            reputation_of(world, e)?;
            summary(world, e).ok_or_else(|| "no reputation".into())
        },
    )
    .register_api(
        "rpg.opinion",
        "What one person thinks of the player: {of} -> {points, tier, words, trades, parts \
         [{value, why}]} (their region's word, their guild's, what they saw or were told).",
        r#"{"of": "Hob Garrow"}"#,
        |world, args| {
            let e = who(world, &args)?;
            reputation_of(world, e)?;
            let p = resolve_entity(world, args.get("of").ok_or("'of' (a person) is needed")?)?;
            opinion_json(world, e, p)
        },
    )
    .register_api(
        "rpg.deed",
        "A deed known where it was done (a quest's): {kind (help, defend, rescue, heal, gift, \
         paid, slay, theft, assault, murder, jailbreak, or your own with a weight), weight?, \
         text?, to?, region? (else where the player is), faction? (whose members know it), \
         known_by? (people who saw it: 0 makes it known all over its region)}.",
        r#"{"kind": "rescue", "text": "Brought the Ostrow lamb back from the wolves", "to": "Ostrow"}"#,
        |world, args| {
            let e = who(world, &args)?;
            reputation_of(world, e)?;
            let kind = arg_str(&args, "kind")?.to_string();
            let weight = args
                .get("weight")
                .and_then(Value::as_f64)
                .map_or_else(|| deed_weight(&kind), |w| w as f32);
            if weight == 0.0 {
                return Err(format!(
                    "'{kind}' has no weight: pass one, or use one of {:?}",
                    DEEDS.iter().map(|(k, _)| *k).collect::<Vec<_>>()
                ));
            }
            let regions = world.get_resource::<Regions>().cloned().unwrap_or_default();
            let region = args
                .get("region")
                .and_then(Value::as_str)
                .map_or_else(|| regions.here.clone(), str::to_string);
            let to = args.get("to").and_then(Value::as_str).unwrap_or("").to_string();
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .map_or_else(|| deed_words(&kind, &to, None), str::to_string);
            let seen = args.get("known_by").and_then(Value::as_u64).unwrap_or(0) as u32;
            let mut factions = Vec::new();
            if let Some(f) = args.get("faction").and_then(Value::as_str) {
                factions.push(f.to_string());
            }
            let now = game_hours(world);
            let id = world.get_mut::<Reputation>(e).unwrap().add(Deed {
                kind,
                weight,
                at_h: now,
                region,
                to,
                text,
                factions,
                seen_by: seen,
                public: seen == 0,
                ..Default::default()
            });
            told_now(world, e);
            Ok(json!({"ok": true, "deed": id}))
        },
    )
    .register_api(
        "rpg.standing",
        "Gives (or takes) standing outright: {key (a region's name or a faction id), add}; \
         gives back the standing now.",
        r#"{"key": "thieves_guild", "add": 10}"#,
        |world, args| {
            let e = who(world, &args)?;
            reputation_of(world, e)?;
            let key = arg_str(&args, "key")?.to_string();
            let add = args.get("add").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            *world
                .get_mut::<Reputation>(e)
                .unwrap()
                .given
                .entry(key.clone())
                .or_default() += add;
            told_now(world, e);
            let now = game_hours(world);
            let v = View::of(world, e, now).ok_or("no reputation")?;
            Ok(standing_json(&v, &key))
        },
    )
    .register_api(
        "rpg.join",
        "Joins a guild at its first rank: {faction}.",
        r#"{"faction": "thieves_guild"}"#,
        |world, args| {
            let e = who(world, &args)?;
            reputation_of(world, e)?;
            let f = faction_arg(world, &args)?;
            if !f.joinable || f.ranks.is_empty() {
                return Ok(fail(format!("{} takes no members", f.name)));
            }
            let mut rep = world.get_mut::<Reputation>(e).unwrap();
            if rep.ranks.contains_key(&f.id) {
                return Ok(fail(format!("already of {}", f.name)));
            }
            rep.ranks.insert(f.id.clone(), 0);
            push_events(
                world,
                vec![RpgEvent::Rank {
                    who: e,
                    faction: f.id.clone(),
                    name: f.name.clone(),
                    rank: f.ranks[0].name.clone(),
                    index: 0,
                }],
            );
            told_now(world, e);
            Ok(json!({"ok": true, "rank": f.ranks[0].name}))
        },
    )
    .register_api(
        "rpg.promote",
        "Raises the player's rank in a guild when their standing with it reaches the next \
         rank's: {faction, force? (whatever the standing)}.",
        r#"{"faction": "thieves_guild"}"#,
        |world, args| {
            let e = who(world, &args)?;
            reputation_of(world, e)?;
            let f = faction_arg(world, &args)?;
            let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
            let now = game_hours(world);
            let (rank, standing) = {
                let v = View::of(world, e, now).ok_or("no reputation")?;
                (v.rank(&f.id), v.standing(&f.id))
            };
            let Some(rank) = rank else {
                return Ok(fail(format!("not of {} (rpg.join)", f.name)));
            };
            let Some(next) = f.ranks.get(rank as usize + 1) else {
                return Ok(fail(format!("{} is the highest rank", f.ranks[rank as usize].name)));
            };
            if !force && standing < next.standing {
                return Ok(fail(format!(
                    "{} takes standing {} (you have {})",
                    next.name,
                    next.standing,
                    standing.round()
                )));
            }
            world
                .get_mut::<Reputation>(e)
                .unwrap()
                .ranks
                .insert(f.id.clone(), rank + 1);
            push_events(
                world,
                vec![RpgEvent::Rank {
                    who: e,
                    faction: f.id.clone(),
                    name: f.name.clone(),
                    rank: next.name.clone(),
                    index: rank + 1,
                }],
            );
            bump(world);
            Ok(json!({"ok": true, "rank": next.name}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_follow_the_points() {
        assert_eq!(Tier::of(-60.0), Tier::Hated);
        assert_eq!(Tier::of(-16.0), Tier::Distrusted);
        assert_eq!(Tier::of(0.0), Tier::Unknown);
        assert_eq!(Tier::of(15.0), Tier::Known);
        assert_eq!(Tier::of(95.0), Tier::Revered);
        for t in Tier::ALL {
            assert_eq!(Tier::from_index(t.index()), t);
        }
        assert!(Tier::Hated.prices().is_none());
        assert_eq!(fame_level(0.0), 0);
        assert_eq!(fame_level(10.0), 1);
        assert_eq!(fame_level(500.0), 4);
    }

    #[test]
    fn a_room_is_of_its_places_region() {
        let mut r = Regions::default();
        r.of_place.insert("halfbell".into(), "the Bell Road".into());
        r.names.insert("halfbell".into(), "Halfbell".into());
        r.here = "the Valley".into();
        assert_eq!(r.of("halfbell.lockup.cell"), Some("the Bell Road"));
        assert_eq!(r.of("farm"), None);
        assert_eq!(r.of_or_here("farm"), "the Valley");
        assert_eq!(r.place_name("halfbell.yard"), Some("Halfbell"));
        assert_eq!(slug("the Bell Road"), "bell_road");
        assert_eq!(slug("thieves_guild"), "thieves_guild");
    }

    #[test]
    fn word_of_one_witness_counts_less_until_it_goes_round() {
        let mut d = Deed {
            kind: "theft".into(),
            weight: -4.0,
            region: "the Bell Road".into(),
            seen_by: 1,
            ..Default::default()
        };
        assert!((d.spread() - 0.6).abs() < 1e-6);
        d.told_to = 5;
        assert_eq!(d.spread(), 1.0);
        assert!(d.reach_region("the Valley") == 0.0);
        d.known_in.push("the Valley".into());
        assert_eq!(d.reach_region("the valley"), 0.5);
        let fresh = d.value(0.0);
        let later = d.value(HALF_LIFE_DAYS * 24.0);
        assert!((later / fresh - 0.5).abs() < 1e-4);
        d.answered = true;
        assert!((d.value(0.0) / fresh - ANSWERED).abs() < 1e-4);
    }
}
