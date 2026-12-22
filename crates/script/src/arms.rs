//! Armed in the market, what folk notice, the view of arms (Round 65, research §71).
//!
//! * **No going armed at the market.** The Statute of Northampton (1328) forbade anyone "great
//!   nor small" to "go nor ride armed by night nor by day, in fairs, markets", on pain of
//!   forfeiting their armour and prison at the king's pleasure, saving the king's ministers and
//!   those who answer "a cry made for arms to keep the peace". In the Valley's market square,
//!   while the market is open (its bell to its close), a weapon or a shield in hand, or mail or
//!   plate on the body, is going armed: the watch comes and warns once (put it up, or leave it
//!   with your host), and a quarter hour on takes the arms to the reeve. At the next noon court
//!   the reeve gives them back for a fine, a fifth of their worth ([`ArmsDefs::fine_part`]);
//!   a second time within seven days they are kept unless bought back at their full worth, and
//!   the player pays a pledge or spends the night in the lockup. A hue raised in the last hour
//!   lets the player go armed (answering the cry), and so does the reeve's leave for the day.
//! * **The host who must warn.** London's proclamation of 1353 had every hosteler warn their
//!   guests to "leave their arms and armour in their hostels where they are lodging", on pain
//!   of the host's own imprisonment. The roof the player slept under last night is their host
//!   (the places files' `strangers` hosts); on a market morning the host warns them, keeps what
//!   they leave and gives it back; a guest taken armed whose host never warned them sees the
//!   host amerced at the same court.
//! * **What folk notice.** A passer-by says the one thing about the player that stands out
//!   most, once a game hour each: their own stolen goods on the player's back (they take them
//!   back and lay the charge: the old hand-having thief), bleeding, a blade in hand, broken or
//!   battered gear, a worn title, armour, a bandage, a scar, fine work. From the RPG's
//!   `rpg.describe`, `rpg.wounds` and `rpg.titles`; warmer or colder by the speaker's regard.
//! * **The view of arms.** The Assize of Arms (1181) and the Statute of Winchester (1285) had
//!   every household keep arms by its worth and the constables view them twice a year. Every
//!   [`ViewDef::every_days`] days at the view hour the constable views the households' arms at
//!   the cross: each says what they keep, a default (a rusted spear head, a bow with no string)
//!   is amerced, and the player, if of the Valley, shows theirs: what they should keep by their
//!   worth, battered or broken pieces presented as defaults until mended.
//!
//! The places files' `arms` {market, square, radius, watch, reeve, court, hold, fine_part,
//! least, again_days, pledge, host_fine, leave_fee, view {every_days, offset, hour, constable,
//! fine, households [{who, of, arms, default}]}}. Lines in `arms.yarn` (STAND-IN). Facts:
//! `arms_warned`, `arms_seized`, `arms_heard`, `arms_handed`, `arms_forfeit`, `arms_left`,
//! `arms_host_fined`, `arms_licence`, `arms_noticed`, `arms_stolen_seen`, `view_done`,
//! `view_defaults`. Save key "arms".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, name_of, place_at, place_holding, real_now, set_fact};
use crate::fair::{alive, come, day_of, dismiss, errand, hour_of, pay, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};
use crate::sick::and_list;

pub const ARMS_FILE: &str = "dialogue/shared/arms";
/// Seconds between one bark and the next.
pub const SAY_S: f64 = 2.6;
/// The market square: within this of its cross (m).
pub const SQUARE_M: f64 = 20.0;
/// After the warning, this long to put the arms up (game hours).
pub const GRACE_H: f64 = 0.25;
/// The watch warns within this of the player, or after this long on the way (real seconds).
pub const WATCH_M: f64 = 4.0;
pub const WATCH_WAIT_S: f64 = 25.0;
/// The fine: a fifth of the arms' worth, at least this.
pub const FINE_PART: u64 = 5;
pub const LEAST: u64 = 5;
/// Taken twice within this many days: kept unless bought back at full worth.
pub const AGAIN_DAYS: f64 = 7.0;
/// The second time: this pledge, or the night in the lockup.
pub const PLEDGE: u64 = 20;
/// A host who never warned their guest, amerced.
pub const HOST_FINE: u64 = 2;
/// The reeve's leave to go armed for a day.
pub const LEAVE_FEE: u64 = 3;
/// Arms not bought back this long after the court are sold (game days).
pub const REDEEM_DAYS: f64 = 7.0;
pub const COURT_HOUR: f64 = 12.0;
/// The court sits at the first noon at least this long after the arms were taken.
pub const COURT_AFTER_H: f64 = 1.0;
pub const AT_COURT_M: f64 = 12.0;
pub const SUMMON_H: f64 = 1.0;
/// A hue raised this recently lets the player go armed (game hours).
pub const CRY_H: f64 = 1.0;
/// The night a guest is under a roof for: from this hour until [`MORNING_H`].
pub const NIGHT_H: f64 = 2.0;
pub const MORNING_H: f64 = 10.0;
/// A host warns from this hour on a market morning, within this of the player.
pub const HOST_FROM_H: f64 = 5.0;
/// ... until this long after the market bell (the morning the guest sets out).
pub const HOST_UNTIL_H: f64 = 2.0;
pub const HOST_M: f64 = 6.0;
/// Passers-by: within this; each says something once a game hour, the same thing once a day;
/// the next anyone says it this long after the last (real seconds), looked for this often.
pub const NOTICE_M: f64 = 5.0;
pub const NOTICE_EACH_H: f64 = 1.0;
pub const NOTICE_SAME_H: f64 = 24.0;
pub const NOTICE_GAP_S: f64 = 20.0;
pub const LOOK_S: f64 = 1.0;
/// A weapon worth this or more is arms (a kitchen knife, a broom, a pitchfork are not).
pub const WAR_VALUE: u64 = 25;
/// A piece worth this or more is fine work.
pub const FINE_VALUE: u64 = 300;
/// Gear in this condition or worse is battered (the RPG's `WORN_BELOW`).
pub const BATTERED_BELOW: f64 = 0.5;
/// The view: every this many days (a market day of every fourth week), at this hour.
pub const VIEW_EVERY_DAYS: i64 = 28;
pub const VIEW_HOUR: f64 = 10.0;
pub const VIEW_FINE: u64 = 2;
/// The households come for this long before the constable calls them (game hours, real s).
pub const VIEW_GATHER_H: f64 = 0.4;
pub const VIEW_GATHER_S: f64 = 30.0;
/// Game hours from the view's call in which nobody passes remarks on arms (all just saw them).
pub const VIEW_QUIET_H: f64 = 2.0;
/// By worth (chits and all carried): a person of substance, a householder.
pub const SUBSTANCE: u64 = 600;
pub const HOUSEHOLDER: u64 = 150;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A household at the view: who answers for it, where it is ("of the farm"), what it keeps,
/// and its default if it has one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HouseholdDef {
    pub who: String,
    pub of: String,
    pub arms: String,
    pub default: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewDef {
    pub every_days: i64,
    /// The view falls on days where `day % every_days == offset`.
    pub offset: i64,
    pub hour: f64,
    pub constable: String,
    pub fine: u64,
    pub households: Vec<HouseholdDef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArmsDefs {
    /// The fair.rs market whose hours the rule keeps.
    pub market: String,
    /// Its square (a place id) and how far it reaches.
    pub square: String,
    pub radius: f64,
    pub watch: String,
    pub reeve: String,
    pub court: String,
    pub hold: String,
    pub fine_part: u64,
    pub least: u64,
    pub again_days: f64,
    pub pledge: u64,
    pub host_fine: u64,
    pub leave_fee: u64,
    pub view: ViewDef,
}

impl ArmsDefs {
    pub fn is_empty(&self) -> bool {
        self.square.is_empty() && self.reeve.is_empty() && self.view.households.is_empty()
    }

    pub fn extend(&mut self, o: ArmsDefs) {
        for (mine, theirs) in [
            (&mut self.market, o.market),
            (&mut self.square, o.square),
            (&mut self.watch, o.watch),
            (&mut self.reeve, o.reeve),
            (&mut self.court, o.court),
            (&mut self.hold, o.hold),
            (&mut self.view.constable, o.view.constable),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.fine_part, o.fine_part),
            (&mut self.least, o.least),
            (&mut self.pledge, o.pledge),
            (&mut self.host_fine, o.host_fine),
            (&mut self.leave_fee, o.leave_fee),
            (&mut self.view.fine, o.view.fine),
        ] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.radius, o.radius),
            (&mut self.again_days, o.again_days),
            (&mut self.view.hour, o.view.hour),
        ] {
            if theirs > 0.0 {
                *mine = theirs;
            }
        }
        if o.view.every_days > 0 {
            self.view.every_days = o.view.every_days;
            self.view.offset = o.view.offset;
        }
        self.view.households.extend(o.view.households);
    }

    fn or(v: u64, d: u64) -> u64 {
        if v > 0 { v } else { d }
    }

    pub fn reeve(&self) -> String {
        if self.reeve.is_empty() {
            "Aldous Penn".into()
        } else {
            self.reeve.clone()
        }
    }

    pub fn court(&self) -> String {
        if self.court.is_empty() {
            "village.cross".into()
        } else {
            self.court.clone()
        }
    }

    pub fn constable(&self) -> String {
        if self.view.constable.is_empty() {
            self.watch.clone()
        } else {
            self.view.constable.clone()
        }
    }

    pub fn radius(&self) -> f64 {
        if self.radius > 0.0 {
            self.radius
        } else {
            SQUARE_M
        }
    }

    pub fn fine_part(&self) -> u64 {
        Self::or(self.fine_part, FINE_PART)
    }
    pub fn least(&self) -> u64 {
        Self::or(self.least, LEAST)
    }
    pub fn again_days(&self) -> f64 {
        if self.again_days > 0.0 {
            self.again_days
        } else {
            AGAIN_DAYS
        }
    }
    pub fn pledge(&self) -> u64 {
        Self::or(self.pledge, PLEDGE)
    }
    pub fn host_fine(&self) -> u64 {
        Self::or(self.host_fine, HOST_FINE)
    }
    pub fn leave_fee(&self) -> u64 {
        Self::or(self.leave_fee, LEAVE_FEE)
    }
    pub fn view_fine(&self) -> u64 {
        Self::or(self.view.fine, VIEW_FINE)
    }
    pub fn view_every(&self) -> i64 {
        if self.view.every_days > 0 {
            self.view.every_days
        } else {
            VIEW_EVERY_DAYS
        }
    }
    pub fn view_hour(&self) -> f64 {
        if self.view.hour > 0.0 {
            self.view.hour
        } else {
            VIEW_HOUR
        }
    }

    /// The fine for arms worth `worth`: a fifth, at least [`LEAST`].
    pub fn fine_for(&self, worth: u64) -> u64 {
        (worth / self.fine_part()).max(self.least())
    }
}

pub fn defs(world: &World) -> ArmsDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.arms.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------- the pieces

/// A piece of the player's gear that counts: a weapon, a shield or armour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub item: String,
    pub name: String,
    /// "weapon", "shield" or "armour" (or a worn thing's own category: "clothing").
    pub kind: String,
    /// blade, knife, bow, polearm, axe, mace, gun, torch, tool (weapons); body, head, limbs
    /// (armour); shield.
    pub sort: String,
    /// Mail or plate (the RPG's Medium and Heavy).
    pub heavy: bool,
    pub value: u64,
    pub condition: f64,
    /// Where it is worn ("" carried).
    pub worn: String,
    /// Whose it was, if the player stole it.
    pub stolen_from: String,
}

impl Piece {
    /// A weapon of war, a shield, or iron on the body: what the market forbids.
    pub fn is_arms(&self) -> bool {
        match self.kind.as_str() {
            "weapon" => !matches!(self.sort.as_str(), "torch" | "tool") && self.value >= WAR_VALUE,
            "shield" => true,
            "armour" => self.heavy && matches!(self.sort.as_str(), "body" | "head"),
            _ => false,
        }
    }

    pub fn worn(&self) -> bool {
        !self.worn.is_empty()
    }

    /// "worn", "battered", "broken" or "".
    pub fn word(&self) -> &'static str {
        if self.condition <= 0.0 {
            "broken"
        } else if self.condition < BATTERED_BELOW {
            "battered"
        } else if self.condition < 0.85 {
            "worn"
        } else {
            ""
        }
    }

    /// "your arming sword", "your battered mail shirt", "an arming sword" (`whose` "a").
    pub fn words(&self, whose: &str) -> String {
        let w = self.word();
        let name = self.name.to_lowercase();
        let rest = if w.is_empty() || w == "worn" {
            name
        } else {
            format!("{w} {name}")
        };
        if whose == "a" {
            a_or_an(&rest)
        } else {
            format!("{whose} {rest}")
        }
    }
}

/// The first letter upper case.
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// "an arming sword", "a mail shirt".
pub fn a_or_an(w: &str) -> String {
    let an = w.starts_with(['a', 'e', 'i', 'o', 'u']);
    format!("{} {w}", if an { "an" } else { "a" })
}

/// What a record or the item's own name says a weapon or armour is.
fn sort_of(id: &str, category: &str, rec: Option<&Json>) -> (String, bool) {
    let ty = rec
        .and_then(|r| r.get("type"))
        .and_then(Json::as_str)
        .unwrap_or_default();
    let slots: Vec<String> = rec
        .and_then(|r| r.get("slots"))
        .and_then(Json::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let weight = rec
        .and_then(|r| r.pointer("/armour/weight"))
        .and_then(Json::as_str)
        .unwrap_or_default();
    let has = |words: &[&str]| words.iter().any(|w| id.contains(w));
    if !matches!(category, "weapon" | "shield" | "armour") {
        // Clothes and the rest: worn, but not arms.
        return (category.to_string(), false);
    }
    match category {
        "shield" => ("shield".into(), false),
        "armour" => {
            let sort = if slots.iter().any(|s| s == "body") {
                "body"
            } else if slots.iter().any(|s| s == "head") {
                "head"
            } else if !slots.is_empty() {
                "limbs"
            } else if has(&["helm", "cap", "coif", "hood"]) {
                "head"
            } else if has(&[
                "shirt",
                "coat",
                "jack",
                "cuirass",
                "brigandine",
                "jerkin",
                "vest",
                "hauberk",
                "plate",
            ]) {
                "body"
            } else {
                "limbs"
            };
            let heavy = if weight.is_empty() {
                has(&["mail", "plate", "helm", "cuirass", "brigandine", "hauberk"])
            } else {
                matches!(weight, "Medium" | "Heavy")
            };
            (sort.into(), heavy)
        }
        _ => {
            let sort = match ty {
                "One-handed blades" | "Two-handed blades" => "blade",
                "Daggers" => "knife",
                "Bows" => "bow",
                "Spears" => "polearm",
                "Axes" | "Great axes and hammers" => "axe",
                "Maces" => "mace",
                "Firearms" => "gun",
                "Torches" => "torch",
                "Unarmed" => "tool",
                _ if has(&["sword", "sabre", "rapier", "cutlass", "blade"]) => "blade",
                _ if has(&["knife", "dirk", "dagger", "stiletto"]) => "knife",
                _ if has(&["bow"]) => "bow",
                _ if has(&["spear", "pike", "pole", "fork", "hook"]) => "polearm",
                _ if has(&["axe", "hatchet"]) => "axe",
                _ if has(&["mace", "hammer", "maul", "club"]) => "mace",
                _ if has(&["pistol", "carbine", "gun"]) => "gun",
                _ if has(&["torch"]) => "torch",
                _ => "tool",
            };
            (sort.into(), false)
        }
    }
}

/// The record of an item (engine_world's records, kind "item").
fn item_record(world: &World, id: &str) -> Option<Json> {
    let r = world.get_resource::<engine_world::Records>()?;
    r.get("item", id).map(|rec| Json::Object(rec.data.clone()))
}

/// The player's chits and every weapon, shield and piece of armour they carry.
pub fn pieces(world: &mut World) -> (u64, u64, Vec<Piece>) {
    if !has_api(world, "rpg.describe") {
        return (0, 0, Vec::new());
    }
    let d = call_api(world, "rpg.describe", json!({})).unwrap_or(Json::Null);
    let b = &d["belongings"];
    let chits = b["chits"].as_u64().unwrap_or(0);
    let mut worth = chits;
    let mut out = Vec::new();
    for s in b["stacks"].as_array().cloned().unwrap_or_default() {
        let item = s["item"].as_str().unwrap_or_default().to_string();
        let count = s["count"].as_u64().unwrap_or(1).max(1);
        let value = s["value_chits"].as_u64().unwrap_or(0);
        worth += value;
        let category = s["category"].as_str().unwrap_or_default();
        let worn = s["worn"].as_str().unwrap_or_default().to_string();
        if !matches!(category, "weapon" | "shield" | "armour") && worn.is_empty() {
            continue;
        }
        let rec = item_record(world, &item);
        let (sort, heavy) = sort_of(&item, category, rec.as_ref());
        out.push(Piece {
            name: s["name"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| item.replace('_', " ")),
            item,
            kind: category.into(),
            sort,
            heavy,
            value: value / count,
            condition: s["condition"].as_f64().unwrap_or(1.0),
            worn,
            stolen_from: s["stolen_from"].as_str().unwrap_or_default().to_string(),
        });
    }
    (chits, worth, out)
}

/// What the player goes armed with now (worn or in hand).
pub fn armed(world: &mut World) -> Vec<Piece> {
    pieces(world)
        .2
        .into_iter()
        .filter(|p| p.worn() && p.is_arms())
        .collect()
}

/// "your arming sword and your mail shirt".
pub fn pieces_words(ps: &[Piece], whose: &str) -> String {
    let words: Vec<String> = ps.iter().map(|p| p.words(whose)).collect();
    and_list(&words)
}

fn worth_of(ps: &[Piece]) -> u64 {
    ps.iter().map(|p| p.value).sum()
}

// ------------------------------------------------------------------------------ the state

/// Arms the watch took to the reeve, and what the court made of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seizure {
    pub id: u32,
    pub h: f64,
    pub pieces: Vec<Piece>,
    /// Who keeps them (the reeve).
    pub keeper: String,
    pub court_h: f64,
    pub summoned: bool,
    pub heard: bool,
    pub absent: bool,
    /// Taken twice within [`AGAIN_DAYS`]: kept unless bought back at full worth.
    pub second: bool,
    pub fine: u64,
    pub paid: bool,
    /// Given back to the player.
    pub handed: bool,
    /// Not bought back in time: sold.
    pub forfeit: bool,
    /// The second time: "pledge" paid or "lockup".
    pub bail: String,
    /// The host the player slept under last night, whether they warned them that morning, and
    /// whether the court amerced them for not.
    pub host: String,
    pub host_warned: bool,
    pub host_fined: bool,
    pub led: bool,
}

/// Arms left with a host.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Left {
    pub host: String,
    pub pieces: Vec<Piece>,
    pub h: f64,
}

/// Someone remarked on something about the player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Noticed {
    pub who: String,
    pub kind: String,
    pub what: String,
    pub h: f64,
}

/// One line of the view's book.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewRow {
    pub who: String,
    pub of: String,
    pub arms: String,
    pub default: String,
    pub fine: u64,
    pub me: bool,
    pub absent: bool,
    /// A default found at the last view too.
    pub still: bool,
}

/// The view of arms: when, and its book.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub day: i64,
    pub h: f64,
    /// Called, the households viewed, the player viewed, done.
    pub called: bool,
    pub called_real: f64,
    pub viewed: bool,
    pub me_viewed: bool,
    pub done: bool,
    pub rows: Vec<ViewRow>,
    /// The player's class by worth, what that should keep, and what they showed.
    pub class: String,
    pub needs: String,
    pub has: String,
}

impl View {
    pub fn me(&self) -> Option<&ViewRow> {
        self.rows.iter().find(|r| r.me)
    }

    pub fn defaults(&self) -> usize {
        self.rows.iter().filter(|r| !r.default.is_empty()).count()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Say {
    pub owner: String,
    pub node: String,
    /// What the line speaks of, read by its functions when it is said.
    pub ctx: Json,
}

#[derive(Resource, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Arms {
    /// The day the watch warned the player, when, and the arms it warned of.
    pub warned_day: i64,
    pub warned_h: f64,
    pub warned_of: Vec<Piece>,
    pub seized: Vec<Seizure>,
    pub left: Vec<Left>,
    /// The roof the player slept under, and the day it was counted.
    pub lodged: String,
    pub lodged_day: i64,
    /// The day the host warned the player.
    pub host_warned_day: i64,
    /// The day the player, warned, put their arms up (or left the square).
    pub put_up_day: i64,
    /// The day the reeve gave leave to go armed.
    pub leave_day: i64,
    /// When a hue was last raised (on someone not the player).
    pub cry_h: f64,
    /// What the player owes the court (view defaults not paid).
    pub owed: u64,
    pub views: Vec<View>,
    pub noticed: Vec<Noticed>,
    pub stolen_seen: Vec<String>,
    pub next_id: u32,
    pub notes: Vec<String>,
    /// The seizure the court speaks of.
    pub focus: u32,
    /// The line being said speaks of this.
    pub ctx: Json,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    /// The watch on its way to warn (real seconds it was sent).
    #[serde(skip)]
    pub warn_sent: Option<f64>,
    #[serde(skip)]
    pub next_look: f64,
    #[serde(skip)]
    pub last_notice: f64,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    /// The market open or shut whatever the clock says (the editor's shots).
    #[serde(skip)]
    pub open: Option<bool>,
    /// No watch, court, view or notices by themselves (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Default for Arms {
    fn default() -> Self {
        Arms {
            warned_day: -1,
            warned_h: 0.0,
            warned_of: Vec::new(),
            seized: Vec::new(),
            left: Vec::new(),
            lodged: String::new(),
            lodged_day: -1,
            host_warned_day: -1,
            put_up_day: -1,
            leave_day: -1,
            // Long ago (a save keeps it: JSON has no infinity).
            cry_h: -1.0e9,
            owed: 0,
            views: Vec::new(),
            noticed: Vec::new(),
            stolen_seen: Vec::new(),
            next_id: 0,
            notes: Vec::new(),
            focus: 0,
            ctx: Json::Null,
            queue: Vec::new(),
            next_say: 0.0,
            warn_sent: None,
            next_look: 0.0,
            last_notice: f64::NEG_INFINITY,
            cursor: MessageCursor::default(),
            open: None,
            quiet: false,
            version: 0,
        }
    }
}

impl Clone for Arms {
    fn clone(&self) -> Self {
        Arms {
            warned_day: self.warned_day,
            warned_h: self.warned_h,
            warned_of: self.warned_of.clone(),
            seized: self.seized.clone(),
            left: self.left.clone(),
            lodged: self.lodged.clone(),
            lodged_day: self.lodged_day,
            host_warned_day: self.host_warned_day,
            put_up_day: self.put_up_day,
            leave_day: self.leave_day,
            cry_h: self.cry_h,
            owed: self.owed,
            views: self.views.clone(),
            noticed: self.noticed.clone(),
            stolen_seen: self.stolen_seen.clone(),
            next_id: self.next_id,
            notes: self.notes.clone(),
            focus: self.focus,
            ctx: self.ctx.clone(),
            queue: self.queue.clone(),
            next_say: self.next_say,
            warn_sent: self.warn_sent,
            next_look: self.next_look,
            last_notice: self.last_notice,
            cursor: MessageCursor::default(),
            open: self.open,
            quiet: self.quiet,
            version: self.version,
        }
    }
}

impl Arms {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn seizure(&self, id: u32) -> Option<&Seizure> {
        self.seized.iter().find(|s| s.id == id)
    }

    fn seizure_mut(&mut self, id: u32) -> Option<&mut Seizure> {
        self.seized.iter_mut().find(|s| s.id == id)
    }

    /// Arms the reeve still keeps for the player (heard or not, not given back, not sold).
    pub fn held(&self) -> Option<&Seizure> {
        self.seized.iter().rev().find(|s| !s.handed && !s.forfeit)
    }

    /// The seizure the talk is about: the focus, else the latest.
    pub fn current(&self) -> Option<&Seizure> {
        self.seizure(self.focus).or_else(|| self.seized.last())
    }

    pub fn left_with(&self, host: &str) -> Option<&Left> {
        self.left.iter().find(|l| l.host == host)
    }

    /// The view going on, or the latest.
    pub fn view(&self) -> Option<&View> {
        self.views.last()
    }

    fn view_mut(&mut self) -> Option<&mut View> {
        self.views.last_mut()
    }
}

// ----------------------------------------------------------------------------- the helpers

fn quest_event(world: &mut World, kind: &str, actor: &str, data: Json) {
    let now = game_hours(world);
    crate::quest_world::push_event(
        world,
        crate::quest_world::StoryEvent {
            kind: kind.into(),
            actor: actor.into(),
            target: PLAYER.into(),
            data,
            at: now,
            ..Default::default()
        },
    );
}

fn queue(world: &mut World, says: Vec<Say>) {
    let real = real_now(world);
    let mut s = world.resource_mut::<Arms>();
    for x in says {
        if !x.owner.is_empty() {
            s.queue.push(x);
        }
    }
    s.next_say = s.next_say.max(real);
    s.version += 1;
}

fn say(owner: &str, node: &str) -> Say {
    Say {
        owner: owner.into(),
        node: node.into(),
        ctx: Json::Null,
    }
}

fn say_with(owner: &str, node: &str, ctx: Json) -> Say {
    Say {
        owner: owner.into(),
        node: node.into(),
        ctx,
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<Arms>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Arms>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        if !next.ctx.is_null() {
            s.ctx = next.ctx.clone();
        }
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": ARMS_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

/// The next noon at least `after` hours from `now`.
pub fn next_noon(now: f64, after: f64) -> f64 {
    crate::wounds::next_noon(now, after)
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn my_name(world: &mut World) -> String {
    player(world).map(|e| name_of(world, e)).unwrap_or_default()
}

/// How the court speaks of the player: "the stranger" while they are one, else their name.
pub(crate) fn you_words(world: &mut World) -> String {
    let stranger = world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.values.get("stranger").cloned())
        .and_then(|v| v.as_f64())
        .is_some_and(|v| v >= 1.0);
    let name = my_name(world);
    if stranger || name.is_empty() || name == "Player" {
        "the stranger".into()
    } else {
        name
    }
}

/// Points the editor's shots put in (its yard is not the Valley's).
#[derive(Resource, Clone, Debug, Default)]
pub struct ArmsPlaces {
    pub square: Option<DVec3>,
    pub court: Option<DVec3>,
    pub hold: Option<DVec3>,
}

fn square_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<ArmsPlaces>().and_then(|p| p.square) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.square).or_else(|| court_at(world))
}

pub(crate) fn court_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<ArmsPlaces>().and_then(|p| p.court) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.court())
}

fn hold_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<ArmsPlaces>().and_then(|p| p.hold) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.hold).or_else(|| court_at(world))
}

/// Whether the market is open now: by its bell and close (fair.rs), unless the shots say.
pub fn market_open(world: &mut World) -> bool {
    if let Some(o) = world.resource::<Arms>().open {
        return o;
    }
    let d = defs(world);
    let Some(m) = crate::fair::market_of(world, &d.market) else {
        return false;
    };
    let h = hour_of(game_hours(world));
    let close = if m.close > m.bell { m.close } else { 16.0 };
    m.bell > 0.0 && h >= m.bell && h < close
}

/// Whether the player is in the market square now.
pub fn in_square(world: &mut World) -> bool {
    let r = defs(world).radius();
    match (me_at(world), square_at(world)) {
        (Some(me), Some(sq)) => flat(me, sq) <= r,
        _ => false,
    }
}

/// Why the player may go armed now ("" they may not): answering a cry, the reeve's leave, or
/// the view of arms (bearing them to it on its morning, and home again after).
pub fn excused(world: &mut World) -> &'static str {
    let now = game_hours(world);
    let day = day_of(now);
    let d = defs(world);
    let view_morning = view_day(world, day)
        && hour_of(now) >= d.view_hour() - 2.0
        && hour_of(now) < d.view_hour() + 3.0;
    let s = world.resource::<Arms>();
    let viewing = match s.view().filter(|v| v.day == day) {
        Some(v) => !v.done || now - v.h < VIEW_QUIET_H,
        None => view_morning,
    };
    if now - s.cry_h <= CRY_H {
        "cry"
    } else if s.leave_day == day {
        "leave"
    } else if viewing {
        "view"
    } else {
        ""
    }
}

/// The host whose roof the player slept under last night ("" none).
pub fn host_now(world: &mut World) -> String {
    let today = day_of(game_hours(world));
    let s = world.resource::<Arms>();
    if s.lodged_day == today {
        s.lodged.clone()
    } else {
        String::new()
    }
}

/// Moves `pieces` from the player to `to` (the reeve, a host), taking them off first.
fn hand_over(world: &mut World, to: &str, ps: &[Piece]) {
    for p in ps {
        if p.worn() && has_api(world, "rpg.unequip") {
            let _ = call_api(world, "rpg.unequip", json!({"item": p.item}));
        }
        if has_api(world, "rpg.give_to") {
            let _ = call_api(
                world,
                "rpg.give_to",
                json!({"who": to, "item": p.item, "count": 1}),
            );
        } else if has_api(world, "rpg.take") {
            let _ = call_api(world, "rpg.take", json!({"item": p.item, "count": 1}));
        }
    }
}

/// Gives `pieces` back to the player from `from`, whole where the RPG can (rpg.hand_back),
/// else new ones worn as they were.
fn hand_back(world: &mut World, from: &str, ps: &[Piece]) {
    for p in ps {
        if has_api(world, "rpg.hand_back") {
            let _ = call_api(
                world,
                "rpg.hand_back",
                json!({"from": from, "item": p.item, "count": 1, "wear": p.worn()}),
            );
            continue;
        }
        if has_api(world, "rpg.take") {
            let _ = call_api(
                world,
                "rpg.take",
                json!({"who": from, "item": p.item, "count": 1}),
            );
        }
        if has_api(world, "rpg.give") {
            let _ = call_api(world, "rpg.give", json!({"item": p.item, "count": 1}));
        }
        if p.condition < 1.0 && has_api(world, "rpg.wear") {
            let _ = call_api(
                world,
                "rpg.wear",
                json!({"item": p.item, "condition": p.condition}),
            );
        }
    }
}

pub(crate) fn have(world: &mut World) -> u64 {
    pieces(world).0
}

// ------------------------------------------------------------------------- the market's watch

/// The watch warns the player now (the shots and the API; the step sends the watch first).
pub fn warn(world: &mut World) -> Result<String, String> {
    let ps = armed(world);
    if ps.is_empty() {
        return Err("not armed".into());
    }
    let d = defs(world);
    let now = game_hours(world);
    let host = host_now(world);
    let words = pieces_words(&ps, "your");
    {
        let mut s = world.resource_mut::<Arms>();
        s.warned_day = day_of(now);
        s.warned_h = now;
        s.warned_of = ps.clone();
        s.warn_sent = None;
        s.ctx = json!({"what": words, "host": host});
        s.note(format!("the watch warned you: {words}, at the market"));
    }
    for (k, v) in [
        ("arms_seized", json!("")),
        ("arms_handed", json!("")),
        ("arms_forfeit", json!("")),
        ("arms_kept", json!(0)),
        ("arms_put_up", json!(0)),
    ] {
        set_fact(world, k, v);
    }
    set_fact(world, "arms_warned", json!(words));
    quest_event(world, "arms_warned", &d.watch, json!({"what": words}));
    queue(
        world,
        vec![say_with(
            &d.watch,
            "ArmsWarn",
            json!({"what": words, "host": host}),
        )],
    );
    Ok(words)
}

/// The watch takes the arms to the reeve.
pub fn seize(world: &mut World) -> Result<u32, String> {
    let ps = armed(world);
    if ps.is_empty() {
        return Err("not armed".into());
    }
    let d = defs(world);
    let now = game_hours(world);
    let keeper = d.reeve();
    hand_over(world, &keeper, &ps);
    let host = host_now(world);
    let host_warned = {
        let s = world.resource::<Arms>();
        !host.is_empty() && s.host_warned_day == day_of(now)
    };
    let again = d.again_days() * 24.0;
    let second = world
        .resource::<Arms>()
        .seized
        .iter()
        .any(|s| now - s.h <= again);
    let words = pieces_words(&ps, "your");
    let id = {
        let mut s = world.resource_mut::<Arms>();
        let id = s.id();
        s.seized.push(Seizure {
            id,
            h: now,
            pieces: ps.clone(),
            keeper: keeper.clone(),
            court_h: next_noon(now, COURT_AFTER_H),
            second,
            host: host.clone(),
            host_warned,
            ..Default::default()
        });
        s.focus = id;
        s.ctx = json!({"what": words});
        s.note(format!("the watch took {words} to {keeper}"));
        id
    };
    set_fact(world, "arms_seized", json!(words));
    quest_event(
        world,
        "arms_seized",
        &d.watch,
        json!({"what": words, "second": second}),
    );
    queue(
        world,
        vec![say_with(&d.watch, "ArmsSeize", json!({"what": words}))],
    );
    Ok(id)
}

fn market_step(world: &mut World) {
    let d = defs(world);
    if d.square.is_empty() && world.get_resource::<ArmsPlaces>().is_none() {
        return;
    }
    let now = game_hours(world);
    let today = day_of(now);
    let real = real_now(world);
    let watching = market_open(world) && in_square(world) && excused(world).is_empty();
    let ps = if watching { armed(world) } else { Vec::new() };
    if ps.is_empty() {
        // Gone, or put up: the watch on its way turns back.
        if world.resource_mut::<Arms>().warn_sent.take().is_some() {
            dismiss(world, &d.watch);
        }
        let put_up = {
            let s = world.resource::<Arms>();
            s.warned_day == today
                && s.put_up_day != today
                && !s.seized.iter().any(|x| day_of(x.h) == today)
        };
        if put_up {
            {
                let mut s = world.resource_mut::<Arms>();
                s.put_up_day = today;
                s.note("you put your arms up".into());
            }
            set_fact(world, "arms_put_up", json!(1));
        }
        return;
    }
    let (warned_day, warned_h, sent) = {
        let s = world.resource::<Arms>();
        (s.warned_day, s.warned_h, s.warn_sent)
    };
    if warned_day != today {
        match sent {
            None => {
                if let Some(me) = me_at(world) {
                    errand(world, &d.watch, me, "arms_warn", 1.2);
                }
                world.resource_mut::<Arms>().warn_sent = Some(real);
            }
            Some(t) => {
                let me = me_at(world);
                if come(world, &d.watch, me, WATCH_M) || real - t >= WATCH_WAIT_S {
                    let _ = warn(world);
                }
            }
        }
        return;
    }
    let taken_today = world
        .resource::<Arms>()
        .seized
        .iter()
        .any(|s| day_of(s.h) == today);
    if !taken_today && now - warned_h >= GRACE_H {
        let _ = seize(world);
        dismiss(world, &d.watch);
    }
}

// ---------------------------------------------------------------------------------- the host

/// The roof the player is under now (a host of the places files' `strangers`).
fn roof_here(world: &mut World) -> Option<crate::stranger::HostDef> {
    let at = me_at(world)?;
    let here = place_holding(world, at);
    if here.is_empty() {
        return None;
    }
    let hosts = world
        .get_resource::<StoryWorld>()
        .map(|w| w.strangers.hosts.clone())
        .unwrap_or_default();
    hosts
        .into_iter()
        .filter(|h| h.kind != "lockup")
        .filter(|h| here == h.place || here.starts_with(&format!("{}.", h.place)))
        .max_by_key(|h| h.place.len())
}

/// The night counted: the roof the player is under in the small hours is their host's.
fn lodge_step(world: &mut World) {
    let now = game_hours(world);
    let day = day_of(now);
    let h = hour_of(now);
    if world.resource::<Arms>().lodged_day >= day || !(NIGHT_H..MORNING_H).contains(&h) {
        return;
    }
    let roof = roof_here(world).map(|r| r.who).unwrap_or_default();
    lodge(world, &roof);
}

/// The player lodged with `host` last night ("" under nobody's roof).
pub fn lodge(world: &mut World, host: &str) {
    let day = day_of(game_hours(world));
    let mut s = world.resource_mut::<Arms>();
    s.lodged = host.to_string();
    s.lodged_day = day;
    if !host.is_empty() {
        s.note(format!("a night under {host}'s roof"));
    }
    s.version += 1;
}

/// The host warns their guest on a market morning: leave your arms with me.
pub fn host_warn(world: &mut World) -> Result<String, String> {
    let host = host_now(world);
    if host.is_empty() {
        return Err("no host".into());
    }
    let ps: Vec<Piece> = pieces(world)
        .2
        .into_iter()
        .filter(|p| p.worn() && p.is_arms())
        .collect();
    let words = pieces_words(&ps, "your");
    let today = day_of(game_hours(world));
    {
        let mut s = world.resource_mut::<Arms>();
        s.host_warned_day = today;
        s.ctx = json!({"what": words, "host": host});
        s.note(format!("{host} warned you to leave your arms with them"));
    }
    queue(
        world,
        vec![say_with(
            &host,
            "ArmsHostWarns",
            json!({"what": words, "host": host}),
        )],
    );
    Ok(host)
}

fn host_step(world: &mut World) {
    let now = game_hours(world);
    let today = day_of(now);
    let host = host_now(world);
    if host.is_empty() || world.resource::<Arms>().host_warned_day == today {
        return;
    }
    let d = defs(world);
    let Some(m) = crate::fair::market_of(world, &d.market) else {
        return;
    };
    // Mornings, as the guest sets out (before the watch has had the arms off them).
    let h = hour_of(now);
    let close = if m.close > m.bell { m.close } else { 16.0 };
    let taken = world
        .resource::<Arms>()
        .seized
        .iter()
        .any(|x| day_of(x.h) == today);
    if h < HOST_FROM_H || h >= (m.bell + HOST_UNTIL_H).min(close) || taken {
        return;
    }
    let near = match (me_at(world), where_is(world, &host)) {
        (Some(a), Some(b)) => flat(a, b) <= HOST_M,
        _ => false,
    };
    if !near || armed(world).is_empty() {
        return;
    }
    let _ = host_warn(world);
}

/// The player leaves their arms with `host`.
pub fn leave_with(world: &mut World, host: &str) -> Result<String, String> {
    if host.is_empty() {
        return Err("Leave them with whom?".into());
    }
    let ps: Vec<Piece> = pieces(world)
        .2
        .into_iter()
        .filter(|p| p.is_arms())
        .collect();
    if ps.is_empty() {
        return Err("You carry nothing they'd call arms.".into());
    }
    hand_over(world, host, &ps);
    let now = game_hours(world);
    let words = pieces_words(&ps, "your");
    {
        let mut s = world.resource_mut::<Arms>();
        match s.left.iter_mut().find(|l| l.host == host) {
            Some(l) => l.pieces.extend(ps.clone()),
            None => s.left.push(Left {
                host: host.to_string(),
                pieces: ps.clone(),
                h: now,
            }),
        }
        s.ctx = json!({"what": words, "host": host});
        s.note(format!("you left {words} with {host}"));
    }
    set_fact(world, "arms_left", json!(host));
    quest_event(world, "arms_left", host, json!({"what": words}));
    Ok(words)
}

/// The player takes back what they left with `host`.
pub fn take_back(world: &mut World, host: &str) -> Result<String, String> {
    let Some(l) = world.resource::<Arms>().left_with(host).cloned() else {
        return Err("You left nothing with them.".into());
    };
    hand_back(world, host, &l.pieces);
    let words = pieces_words(&l.pieces, "your");
    {
        let mut s = world.resource_mut::<Arms>();
        s.left.retain(|x| x.host != host);
        s.ctx = json!({"what": words, "host": host});
        s.note(format!("{host} gave you back {words}"));
    }
    set_fact(world, "arms_left", json!(""));
    quest_event(world, "arms_taken_back", host, json!({"what": words}));
    Ok(words)
}

// ------------------------------------------------------------------------------- the court

fn court_step(world: &mut World) {
    let now = game_hours(world);
    let d = defs(world);
    let due: Vec<Seizure> = world
        .resource::<Arms>()
        .seized
        .iter()
        .filter(|s| !s.heard)
        .cloned()
        .collect();
    let Some(at) = court_at(world) else {
        return;
    };
    for s in due {
        if !s.summoned && now >= s.court_h - SUMMON_H {
            errand(world, &d.reeve(), at, "arms_court", 1.4);
            errand(world, &d.watch, at, "arms_court", 2.4);
            if !s.host.is_empty() && !s.host_warned {
                errand(world, &s.host, at, "arms_court", 2.8);
            }
            if let Some(x) = world.resource_mut::<Arms>().seizure_mut(s.id) {
                x.summoned = true;
            }
        }
        if now < s.court_h {
            continue;
        }
        let here = me_at(world).is_some_and(|p| flat(p, at) <= AT_COURT_M);
        if here {
            hear(world, s.id, false);
            return;
        }
        if now >= s.court_h + 1.0 {
            hear(world, s.id, true);
            return;
        }
    }
}

/// The reeve hears it: the fine, the host who never warned, the arms given back if paid.
pub fn hear(world: &mut World, id: u32, absent: bool) {
    let Some(x) = world.resource::<Arms>().seizure(id).cloned() else {
        return;
    };
    if x.heard {
        return;
    }
    let d = defs(world);
    let reeve = d.reeve();
    let you = you_words(world);
    let worth = worth_of(&x.pieces);
    let fine = if x.second { worth } else { d.fine_for(worth) };
    let words = pieces_words(&x.pieces, "their");
    let host_fine = !x.host.is_empty() && !x.host_warned;
    let ctx = json!({"what": words, "you": you, "fine": fine, "worth": worth,
                     "host": x.host, "host_fine": d.host_fine(), "pledge": d.pledge()});
    {
        let mut s = world.resource_mut::<Arms>();
        let y = s.seizure_mut(id).expect("found");
        y.heard = true;
        y.absent = absent;
        y.fine = fine;
        y.host_fined = host_fine;
        s.focus = id;
        s.ctx = ctx.clone();
        s.note(format!(
            "the court{}: {} for {words}{}",
            if absent { ", you absent" } else { "" },
            if x.second {
                format!("kept unless bought back at {worth} chits")
            } else {
                format!("{fine} chits")
            },
            if host_fine {
                format!("; {} amerced {} for not warning you", x.host, d.host_fine())
            } else {
                String::new()
            }
        ));
    }
    let mut says = vec![say_with(&reeve, "ArmsCourt", ctx.clone())];
    if host_fine {
        says.push(say_with(&reeve, "ArmsHostAsked", ctx.clone()));
        says.push(say_with(&x.host, "ArmsHostSorry", ctx.clone()));
        says.push(say_with(&reeve, "ArmsHostAmerced", ctx.clone()));
        set_fact(world, "arms_host_fined", json!(x.host));
    }
    if absent {
        says.push(say_with(&reeve, "ArmsAbsent", ctx.clone()));
    } else if x.second {
        says.push(say_with(&reeve, "ArmsSecond", ctx.clone()));
    } else {
        says.push(say_with(&reeve, "ArmsFined", ctx.clone()));
    }
    queue(world, says);
    set_fact(world, "arms_heard", json!(fine));
    quest_event(
        world,
        "arms_heard",
        &reeve,
        json!({"fine": fine, "second": x.second, "absent": absent}),
    );
    crate::rumour::court_word(
        world,
        format!("went_armed_{id}"),
        "went_armed",
        PLAYER,
        "went armed at the market",
        d.court(),
        &[reeve.clone(), d.watch.clone()],
    );
    if absent {
        set_fact(world, "arms_kept", json!(1));
        return;
    }
    // The second time: the pledge, or the night in the lockup.
    if x.second {
        let bail = if have(world) >= d.pledge() && pay(world, d.pledge(), &reeve).is_ok() {
            queue(world, vec![say_with(&reeve, "ArmsPledge", ctx.clone())]);
            "pledge"
        } else {
            queue(world, vec![say_with(&reeve, "ArmsLockup", ctx.clone())]);
            "lockup"
        };
        if let Some(y) = world.resource_mut::<Arms>().seizure_mut(id) {
            y.bail = bail.into();
        }
        set_fact(world, "arms_kept", json!(1));
        return;
    }
    if have(world) >= fine {
        let _ = redeem(world);
    } else {
        queue(world, vec![say_with(&reeve, "ArmsKept", ctx)]);
        set_fact(world, "arms_kept", json!(1));
    }
}

/// The player pays the fine (or the full worth, the second time) and the reeve gives the arms
/// back.
pub fn redeem(world: &mut World) -> Result<u64, String> {
    let Some(x) = world.resource::<Arms>().held().cloned() else {
        return Err("The reeve keeps nothing of yours.".into());
    };
    if !x.heard {
        return Err("The court hasn't sat on it yet.".into());
    }
    if have(world) < x.fine {
        return Err(format!("That's {} chits, and you haven't got it.", x.fine));
    }
    pay(world, x.fine, &x.keeper)?;
    hand_back(world, &x.keeper, &x.pieces);
    let words = pieces_words(&x.pieces, "your");
    {
        let mut s = world.resource_mut::<Arms>();
        let y = s.seizure_mut(x.id).expect("found");
        y.paid = true;
        y.handed = true;
        s.ctx = json!({"what": words, "fine": x.fine});
        s.note(format!("you paid {} and had {words} back", x.fine));
    }
    queue(
        world,
        vec![say_with(
            &x.keeper,
            "ArmsHanded",
            json!({"what": words, "fine": x.fine}),
        )],
    );
    set_fact(world, "arms_handed", json!(words));
    quest_event(
        world,
        "arms_handed",
        &x.keeper,
        json!({"what": words, "fine": x.fine}),
    );
    Ok(x.fine)
}

/// After the court: the one taken twice who can't pay the pledge goes to the lockup; arms
/// not bought back in time are sold.
fn after_step(world: &mut World) {
    if !world.resource::<Arms>().queue.is_empty() {
        return;
    }
    let now = game_hours(world);
    let d = defs(world);
    let todo: Vec<Seizure> = world
        .resource::<Arms>()
        .seized
        .iter()
        .filter(|s| s.heard && !s.led)
        .cloned()
        .collect();
    for x in todo {
        if let Some(y) = world.resource_mut::<Arms>().seizure_mut(x.id) {
            y.led = true;
        }
        dismiss(world, &d.reeve());
        if !x.host.is_empty() {
            dismiss(world, &x.host);
        }
        if x.bail == "lockup" {
            if let Some(p) = hold_at(world) {
                errand(world, &d.watch, p, "arms_lockup", 1.6);
            }
            if has_api(world, "rpg.jail") {
                let _ = call_api(world, "rpg.jail", json!({"days": 1}));
            }
            set_fact(world, "arms_lockup", json!(1));
        } else {
            dismiss(world, &d.watch);
        }
    }
    let stale: Vec<u32> = world
        .resource::<Arms>()
        .seized
        .iter()
        .filter(|s| s.heard && !s.handed && !s.forfeit && now - s.court_h >= REDEEM_DAYS * 24.0)
        .map(|s| s.id)
        .collect();
    for id in stale {
        let words = {
            let mut s = world.resource_mut::<Arms>();
            let y = s.seizure_mut(id).expect("found");
            y.forfeit = true;
            let w = pieces_words(&y.pieces, "your");
            s.note(format!("{w}: never bought back, sold"));
            w
        };
        set_fact(world, "arms_forfeit", json!(words));
        quest_event(world, "arms_forfeit", &d.reeve(), json!({"what": words}));
    }
}

/// The reeve's leave to go armed today, for a fee.
pub fn licence(world: &mut World) -> Result<u64, String> {
    let d = defs(world);
    let fee = d.leave_fee();
    let today = day_of(game_hours(world));
    if world.resource::<Arms>().leave_day == today {
        return Err("You've my leave already.".into());
    }
    if have(world) < fee {
        return Err(format!(
            "{fee} chits for the leave, and you haven't got it."
        ));
    }
    pay(world, fee, &d.reeve())?;
    {
        let mut s = world.resource_mut::<Arms>();
        s.leave_day = today;
        s.note(format!("the reeve's leave to go armed today, {fee} chits"));
    }
    set_fact(world, "arms_licence", json!(today));
    Ok(fee)
}

// ---------------------------------------------------------------------------- what folk notice

/// What someone would remark on: the kind (a node of arms.yarn, after "Notice") and the
/// words, most striking first.
pub fn notable(world: &mut World, speaker: &str) -> Vec<(String, String)> {
    let (_, _, ps) = pieces(world);
    let mut out: Vec<(String, String)> = Vec::new();
    if let Some(p) = ps
        .iter()
        .find(|p| p.worn() && !speaker.is_empty() && p.stolen_from == speaker)
    {
        out.push(("Mine".into(), p.name.to_lowercase()));
    }
    let w = if has_api(world, "rpg.wounds") {
        call_api(world, "rpg.wounds", json!({})).unwrap_or(Json::Null)
    } else {
        Json::Null
    };
    let zones = w["zones"].as_array().cloned().unwrap_or_default();
    if let Some(z) = zones
        .iter()
        .find(|z| z["bleeding"].as_f64().unwrap_or(0.0) > 0.05)
    {
        out.push((
            "Bleeding".into(),
            z["zone"].as_str().unwrap_or("arm").to_string(),
        ));
    }
    if let Some(p) = ps
        .iter()
        .find(|p| p.worn() && p.kind == "weapon" && p.is_arms())
    {
        out.push(("Blade".into(), p.name.to_lowercase()));
    }
    if let Some(p) = ps.iter().find(|p| p.worn() && p.condition <= 0.0) {
        out.push(("Broken".into(), p.name.to_lowercase()));
    }
    if let Some(p) = ps
        .iter()
        .find(|p| p.worn() && p.condition > 0.0 && p.condition < BATTERED_BELOW)
    {
        out.push(("Battered".into(), p.name.to_lowercase()));
    }
    if has_api(world, "rpg.titles") {
        let t = call_api(world, "rpg.titles", json!({})).unwrap_or(Json::Null);
        if let Some(name) = t["titles"].as_array().and_then(|ts| {
            ts.iter()
                .find(|x| x["worn"].as_bool() == Some(true))
                .and_then(|x| x["name"].as_str())
        }) {
            out.push(("Title".into(), name.to_string()));
        }
    }
    // The office the Valley gave them (offices.rs): "Good day to you, ale-taster."
    let office = crate::offices::office_words(world);
    if !office.is_empty() {
        out.push(("Office".into(), office));
    }
    if let Some(p) = ps
        .iter()
        .find(|p| p.worn() && p.kind == "armour" && p.heavy && p.sort == "body")
    {
        out.push(("Armour".into(), p.name.to_lowercase()));
    }
    if let Some(z) = zones.iter().find(|z| {
        z["dressed"].as_bool() == Some(true) || z["splint_h"].as_f64().unwrap_or(0.0) > 0.0
    }) {
        out.push((
            "Bound".into(),
            z["zone"].as_str().unwrap_or("arm").to_string(),
        ));
    }
    if let Some(sc) = w["scars"].as_array().and_then(|s| s.first()) {
        out.push((
            "Scar".into(),
            sc["zone"].as_str().unwrap_or("face").to_string(),
        ));
    }
    if let Some(p) = ps
        .iter()
        .filter(|p| p.worn() && p.value >= FINE_VALUE)
        .max_by_key(|p| p.value)
    {
        out.push(("Fine".into(), p.name.to_lowercase()));
    }
    out
}

/// `who` remarks on the player now: the most striking thing they haven't said today (or
/// `kind`). The owner of stolen goods takes them back and lays the charge.
pub fn notice(world: &mut World, who: &str, kind: &str) -> Result<String, String> {
    let now = game_hours(world);
    let said: Vec<String> = world
        .resource::<Arms>()
        .noticed
        .iter()
        .filter(|n| n.who == who && now - n.h < NOTICE_SAME_H)
        .map(|n| n.kind.clone())
        .collect();
    let list = notable(world, who);
    let Some((k, what)) = list.into_iter().find(|(k, _)| {
        if kind.is_empty() {
            !said.contains(k)
        } else {
            k == kind
        }
    }) else {
        return Err("nothing to say".into());
    };
    let d = defs(world);
    let smith = world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.wounds.smiths.first().map(|s| s.who.clone()))
        .unwrap_or_default();
    let healer = world
        .get_resource::<StoryWorld>()
        .map(|w| w.wounds.healer.clone())
        .unwrap_or_default();
    let ctx = json!({"notice": k, "what": what, "smith": smith, "healer": healer,
                     "who": who, "watch": d.watch});
    {
        let mut s = world.resource_mut::<Arms>();
        s.noticed.push(Noticed {
            who: who.to_string(),
            kind: k.clone(),
            what: what.clone(),
            h: now,
        });
        if s.noticed.len() > 64 {
            s.noticed.remove(0);
        }
        s.note(format!("{who} noticed: {} ({what})", k.to_lowercase()));
    }
    let real = real_now(world);
    world.resource_mut::<Arms>().last_notice = real;
    set_fact(world, "arms_noticed", json!(k.to_lowercase()));
    queue(world, vec![say_with(who, &format!("Notice{k}"), ctx)]);
    if k == "Mine" {
        mine(world, who, &what);
    }
    Ok(k)
}

/// The owner knows their goods on the player's back: takes them back and lays the charge.
fn mine(world: &mut World, owner: &str, what: &str) {
    if has_api(world, "rpg.confiscate") {
        let _ = call_api(world, "rpg.confiscate", json!({"owner": owner}));
    }
    let me = player(world);
    let them = crate::story::named(world, owner);
    let place = me_at(world)
        .map(|p| place_holding(world, p))
        .unwrap_or_default();
    if let Some(mut m) = world.get_resource_mut::<Messages<StoryEvent>>() {
        m.write(StoryEvent {
            kind: "witnessed".into(),
            actor: me,
            target: them,
            item: "theft".into(),
            place: place.clone(),
            amount: 1.0,
        });
    }
    {
        let mut s = world.resource_mut::<Arms>();
        s.stolen_seen.push(owner.to_string());
        s.note(format!(
            "{owner} knew their {what} on your back and took it"
        ));
    }
    set_fact(world, "arms_stolen_seen", json!(owner));
    set_fact(world, "arms_charge_settled", json!(0));
    quest_event(world, "arms_stolen_seen", owner, json!({"what": what}));
    crate::rumour::court_word(
        world,
        format!("wore_stolen_{}", crate::fair::slug(owner)),
        "wore_stolen",
        PLAYER,
        &format!("their {what}"),
        place,
        &[owner.to_string()],
    );
}

/// Whether the player is in a conversation now.
pub(crate) fn talking(world: &mut World) -> bool {
    has_api(world, "story.state")
        && call_api(world, "story.state", json!({}))
            .is_ok_and(|s| s["current"].is_object() && s["current"]["ended"] != true)
}

fn notice_step(world: &mut World) {
    let real = real_now(world);
    {
        let s = world.resource::<Arms>();
        if real < s.next_look || real - s.last_notice < NOTICE_GAP_S || !s.queue.is_empty() {
            return;
        }
    }
    world.resource_mut::<Arms>().next_look = real + LOOK_S;
    if !has_api(world, "rpg.describe") || !has_api(world, "story.bark") {
        return;
    }
    // Nobody passes remarks at the view (nor as it breaks up: they have all just seen the arms),
    // while the court sits on the player's arms, or while the player is talking to someone.
    let now = game_hours(world);
    let busy = talking(world) || {
        let s = world.resource::<Arms>();
        s.view()
            .is_some_and(|v| v.called && (!v.done || now - v.h < VIEW_QUIET_H))
            || s.seized.iter().any(|x| x.summoned && !x.led)
    };
    if busy {
        return;
    }
    let Some(me) = me_at(world) else {
        return;
    };
    let d = defs(world);
    let folk = crate::fair::near(world, me, NOTICE_M, &[]);
    for who in folk {
        if who == d.watch || who == my_name(world) {
            continue;
        }
        let recent = world
            .resource::<Arms>()
            .noticed
            .iter()
            .any(|n| n.who == who && now - n.h < NOTICE_EACH_H);
        if recent || !talks(world, &who) {
            continue;
        }
        if notice(world, &who, "").is_ok() {
            return;
        }
    }
}

/// Whether `who` is someone who talks (a Talk; not a bout's opponent, a captive or the dead).
fn talks(world: &mut World, who: &str) -> bool {
    crate::story::named(world, who)
        .is_some_and(|e| world.get::<crate::quest_world::Talk>(e).is_some())
}

// ------------------------------------------------------------------------------ the view

/// What a person of the player's worth should keep, by the Assize and Winchester: their class
/// and the sorts of piece, in words.
pub fn class_of(worth: u64) -> (&'static str, Vec<(&'static str, &'static str)>) {
    if worth >= SUBSTANCE {
        (
            "substance",
            vec![
                ("mail", "a mail shirt or better"),
                ("head", "a helm"),
                ("blade", "a sword"),
            ],
        )
    } else if worth >= HOUSEHOLDER {
        (
            "householder",
            vec![
                ("body", "a padded jack or better"),
                ("war", "a spear, an axe or a sword"),
            ],
        )
    } else {
        ("poor", vec![("bow_or_knife", "a bow, or a knife at least")])
    }
}

fn meets(p: &Piece, need: &str) -> bool {
    match need {
        "mail" => p.kind == "armour" && p.sort == "body" && p.heavy,
        "head" => p.kind == "armour" && p.sort == "head",
        "blade" => p.kind == "weapon" && p.sort == "blade",
        "body" => p.kind == "armour" && p.sort == "body",
        "war" => {
            p.kind == "weapon"
                && matches!(p.sort.as_str(), "blade" | "axe" | "polearm" | "mace")
                && p.value >= WAR_VALUE
        }
        "bow_or_knife" => p.kind == "weapon" && p.sort != "torch",
        _ => false,
    }
}

/// The player's arms viewed: their class, what they should keep, what they showed, and each
/// default (missing, battered or broken).
pub fn view_me(world: &mut World) -> (String, String, String, Vec<String>) {
    let (_, worth, ps) = pieces(world);
    let (class, needs) = class_of(worth);
    let mut has = Vec::new();
    let mut defaults = Vec::new();
    for (need, words) in &needs {
        let mut fits: Vec<&Piece> = ps.iter().filter(|p| meets(p, need)).collect();
        fits.sort_by(|a, b| b.condition.total_cmp(&a.condition));
        match fits.first() {
            None => defaults.push(format!("no {}", words.trim_start_matches("a "))),
            Some(p) if p.condition < BATTERED_BELOW => defaults.push(p.words("a")),
            Some(p) => has.push(a_or_an(&p.name.to_lowercase())),
        }
    }
    let needs_words: Vec<String> = needs.iter().map(|(_, w)| w.to_string()).collect();
    (
        class.into(),
        and_list(&needs_words),
        and_list(&has),
        defaults,
    )
}

/// Whether the player is of the Valley (born here or received), so is viewed.
fn of_valley(world: &World) -> bool {
    world
        .get_resource::<crate::stranger::Strangers>()
        .is_none_or(|s| !s.stranger || s.received)
}

/// The view begins: the constable calls the households to the cross.
pub fn call_view(world: &mut World) -> Result<i64, String> {
    let d = defs(world);
    let now = game_hours(world);
    let day = day_of(now);
    if world
        .resource::<Arms>()
        .view()
        .is_some_and(|v| v.day == day)
    {
        return Err("viewed today".into());
    }
    let constable = d.constable();
    let real = real_now(world);
    {
        let mut s = world.resource_mut::<Arms>();
        s.views.push(View {
            day,
            h: now,
            called: true,
            called_real: real,
            ..Default::default()
        });
        if s.views.len() > 6 {
            s.views.remove(0);
        }
        s.note("the view of arms called at the cross".into());
    }
    if let Some(at) = court_at(world) {
        errand(world, &constable, at, "arms_view", 1.0);
        errand(world, &d.reeve(), at, "arms_view", 1.6);
        for (i, h) in d.view.households.iter().enumerate() {
            let spread = 2.6 + (i % 3) as f64 * 0.9;
            errand(world, &h.who, at, "arms_view", spread);
        }
    }
    set_fact(world, "view_defaults", json!(""));
    set_fact(world, "view_done", json!(0));
    queue(world, vec![say(&constable, "ViewCalls")]);
    quest_event(world, "view_called", &constable, json!({"day": day}));
    Ok(day)
}

/// The constable views each household in turn.
pub fn view_households(world: &mut World) {
    let d = defs(world);
    let constable = d.constable();
    let reeve = d.reeve();
    let last: Vec<ViewRow> = {
        let s = world.resource::<Arms>();
        let n = s.views.len();
        if n >= 2 {
            s.views[n - 2].rows.clone()
        } else {
            Vec::new()
        }
    };
    let mut rows = Vec::new();
    let mut says = Vec::new();
    for h in &d.view.households {
        let absent = !alive(world, &h.who);
        let still = !h.default.is_empty()
            && last
                .iter()
                .any(|r| r.who == h.who && r.default == h.default);
        let fine = if h.default.is_empty() {
            0
        } else if still {
            d.view_fine() * 2
        } else {
            d.view_fine()
        };
        let row = ViewRow {
            who: h.who.clone(),
            of: h.of.clone(),
            arms: h.arms.clone(),
            default: h.default.clone(),
            fine,
            absent,
            still,
            ..Default::default()
        };
        let ctx = json!({"who": row.who, "of": row.of, "arms": cap(&row.arms),
                         "default": row.default, "fine": fine, "still": still});
        if absent {
            rows.push(row);
            continue;
        }
        says.push(say_with(&constable, "ViewCall", ctx.clone()));
        says.push(say_with(&h.who, "ViewShows", ctx.clone()));
        if h.default.is_empty() {
            says.push(say_with(&constable, "ViewInOrder", ctx.clone()));
        } else {
            says.push(say_with(&constable, "ViewDefault", ctx.clone()));
            says.push(say_with(&reeve, "ViewAmerced", ctx.clone()));
        }
        rows.push(row);
    }
    {
        let mut s = world.resource_mut::<Arms>();
        if let Some(v) = s.view_mut() {
            v.viewed = true;
            v.rows.extend(rows);
        }
        s.version += 1;
    }
    queue(world, says);
}

/// The constable views the player's arms.
pub fn view_player(world: &mut World, absent: bool) {
    let d = defs(world);
    let constable = d.constable();
    let reeve = d.reeve();
    let you = you_words(world);
    let (class, needs, has, defaults) = view_me(world);
    let last_me: Option<ViewRow> = {
        let s = world.resource::<Arms>();
        let n = s.views.len();
        (n >= 2).then(|| s.views[n - 2].me().cloned()).flatten()
    };
    let default = if absent {
        "not at the view".to_string()
    } else {
        and_list(&defaults)
    };
    let still = !default.is_empty()
        && last_me
            .as_ref()
            .is_some_and(|r| !r.default.is_empty() && !absent && r.default == default);
    let fine = if default.is_empty() {
        0
    } else {
        let n = if absent { 1 } else { defaults.len() as u64 };
        d.view_fine() * n * if still { 2 } else { 1 }
    };
    let ctx = json!({"who": you, "class": class, "needs": needs, "arms": cap(&has),
                     "default": default, "fine": fine, "still": still});
    {
        let mut s = world.resource_mut::<Arms>();
        if let Some(v) = s.view_mut() {
            v.me_viewed = true;
            v.class = class.clone();
            v.needs = needs.clone();
            v.has = has.clone();
            v.rows.push(ViewRow {
                who: you.clone(),
                of: String::new(),
                arms: has.clone(),
                default: default.clone(),
                fine,
                me: true,
                absent,
                still,
            });
        }
        s.note(if default.is_empty() {
            format!("the view: your arms in order ({has})")
        } else {
            format!("the view: a default, {default}; {fine} chits")
        });
    }
    let mut says = Vec::new();
    if absent {
        says.push(say_with(&reeve, "ViewYouAbsent", ctx.clone()));
    } else {
        says.push(say_with(&constable, "ViewYou", ctx.clone()));
        if default.is_empty() {
            says.push(say_with(&constable, "ViewYouInOrder", ctx.clone()));
        } else {
            says.push(say_with(&constable, "ViewYouDefault", ctx.clone()));
        }
    }
    if fine > 0 {
        let paid = !absent && have(world) >= fine && pay(world, fine, &reeve).is_ok();
        if !paid {
            world.resource_mut::<Arms>().owed += fine;
        }
        says.push(say_with(
            &reeve,
            if paid { "ViewYouPaid" } else { "ViewYouOwe" },
            ctx.clone(),
        ));
        set_fact(world, "view_defaults", json!(default));
    }
    queue(world, says);
    quest_event(
        world,
        "view_viewed",
        &constable,
        json!({"default": default, "fine": fine, "class": class}),
    );
}

/// The view over: everyone home.
fn end_view(world: &mut World) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Arms>();
        let Some(v) = s.view_mut() else {
            return;
        };
        v.done = true;
        s.version += 1;
    }
    queue(world, vec![say(&d.constable(), "ViewDone")]);
    dismiss(world, &d.constable());
    dismiss(world, &d.reeve());
    for h in &d.view.households {
        dismiss(world, &h.who);
    }
    let day = day_of(game_hours(world));
    set_fact(world, "view_done", json!(day + 1));
    quest_event(world, "view_done", &d.constable(), json!({"day": day}));
}

/// Whether today is a view day.
pub fn view_day(world: &World, day: i64) -> bool {
    let d = defs(world);
    if d.view.households.is_empty() && d.view.constable.is_empty() {
        return false;
    }
    day.rem_euclid(d.view_every()) == d.view.offset.rem_euclid(d.view_every())
}

fn view_step(world: &mut World) {
    let now = game_hours(world);
    let day = day_of(now);
    let d = defs(world);
    let v = world.resource::<Arms>().view().cloned();
    let today = v.as_ref().filter(|v| v.day == day).cloned();
    let Some(v) = today else {
        if view_day(world, day)
            && hour_of(now) >= d.view_hour()
            && hour_of(now) < d.view_hour() + 3.0
        {
            let _ = call_view(world);
        }
        return;
    };
    if v.done || !world.resource::<Arms>().queue.is_empty() {
        return;
    }
    let real = real_now(world);
    if !v.viewed {
        if now - v.h >= VIEW_GATHER_H || real - v.called_real >= VIEW_GATHER_S {
            view_households(world);
        }
        return;
    }
    let at = court_at(world);
    let here = match (me_at(world), at) {
        (Some(p), Some(c)) => flat(p, c) <= AT_COURT_M,
        _ => false,
    };
    if !v.me_viewed && of_valley(world) {
        if here {
            view_player(world, false);
            return;
        }
        if now - v.h < 2.0 {
            return;
        }
        view_player(world, true);
        return;
    }
    end_view(world);
}

/// The player pays what they owe the court for the view.
pub fn pay_owed(world: &mut World) -> Result<u64, String> {
    let owed = world.resource::<Arms>().owed;
    if owed == 0 {
        return Err("You owe the court nothing.".into());
    }
    if have(world) < owed {
        return Err(format!("That's {owed} chits, and you haven't got it."));
    }
    let reeve = defs(world).reeve();
    pay(world, owed, &reeve)?;
    let mut s = world.resource_mut::<Arms>();
    s.owed = 0;
    s.note(format!("you paid the court the {owed} chits you owed"));
    Ok(owed)
}

// ------------------------------------------------------------------------------- the step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Arms::default);
    let evs: Vec<StoryEvent> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Arms>().cursor);
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Arms>().cursor = cursor;
        evs
    };
    let d = defs(world);
    if d.is_empty() {
        say_step(world);
        return;
    }
    let me = player(world);
    let now = game_hours(world);
    for ev in &evs {
        // A cry for arms to keep the peace: a hue raised on someone else.
        if ev.kind == "hue" && (ev.actor.is_none() || ev.actor != me) {
            world.resource_mut::<Arms>().cry_h = now;
        }
        // The charge an owner laid settled with the watch.
        if ev.kind == "settled"
            && me.is_some()
            && ev.actor == me
            && !world.resource::<Arms>().stolen_seen.is_empty()
        {
            set_fact(world, "arms_charge_settled", json!(1));
        }
    }
    if !world.resource::<Arms>().quiet {
        lodge_step(world);
        host_step(world);
        market_step(world);
        court_step(world);
        view_step(world);
        notice_step(world);
    }
    after_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("arms", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Arms::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let d = defs(world);
    let s = world.resource::<Arms>().clone();
    match what {
        "is_arms_reeve" => json!(!me.is_empty() && d.reeve() == me),
        "is_arms_watch" => json!(!me.is_empty() && d.watch == me),
        "is_arms_host" => json!(!me.is_empty() && host_now(world) == me),
        "is_arms_constable" => json!(!me.is_empty() && d.constable() == me),
        "arms_left_with_me" => json!(s.left_with(&me).is_some()),
        "arms_left_words" => json!(
            s.left_with(&me)
                .map(|l| pieces_words(&l.pieces, "your"))
                .unwrap_or_default()
        ),
        _ => global(world, what),
    }
}

fn ctx_str(s: &Arms, k: &str) -> String {
    s.ctx[k].as_str().unwrap_or_default().to_string()
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Arms>().clone();
    let now = game_hours(world);
    let cur = s.current().cloned().unwrap_or_default();
    let held = s.held().cloned();
    let v = s.view().cloned().unwrap_or_default();
    match what {
        // What the line in hand speaks of.
        "arms_what" => json!(ctx_str(&s, "what")),
        "arms_ctx_host" => json!(ctx_str(&s, "host")),
        "arms_you" => json!(you_words(world)),
        "arms_reeve" => json!(d.reeve()),
        "arms_watch" => json!(d.watch),
        "arms_host" => json!(host_now(world)),
        "arms_armed" => json!(!armed(world).is_empty()),
        "arms_carried" => json!(pieces(world).2.iter().any(Piece::is_arms)),
        "arms_in_market" => json!(market_open(world) && in_square(world)),
        "arms_market_open" => json!(market_open(world)),
        "arms_excused" => json!(excused(world)),
        "arms_fine" => json!(cur.fine),
        "arms_worth" => json!(worth_of(&cur.pieces)),
        "arms_second" => json!(cur.second),
        "arms_absent" => json!(cur.absent),
        "arms_held" => json!(held.is_some()),
        "arms_held_heard" => json!(held.as_ref().is_some_and(|h| h.heard)),
        "arms_held_what" => json!(
            held.as_ref()
                .map(|h| pieces_words(&h.pieces, "your"))
                .unwrap_or_default()
        ),
        "arms_held_fine" => json!(held.as_ref().map_or(0, |h| h.fine)),
        "arms_court_day" => json!(crate::wounds::day_words(cur.court_h, now)),
        "arms_host_fine" => json!(d.host_fine()),
        "arms_pledge" => json!(d.pledge()),
        "arms_leave_fee" => json!(d.leave_fee()),
        "arms_leave_today" => json!(s.leave_day == day_of(now)),
        "arms_have" => json!(have(world)),
        "arms_owed" => json!(s.owed),
        "arms_redeem_days" => json!(REDEEM_DAYS as u64),
        "arms_left_any" => json!(!s.left.is_empty()),
        // A notice.
        "notice_what" => json!(ctx_str(&s, "what")),
        "notice_smith" => json!(ctx_str(&s, "smith")),
        "notice_healer" => json!(ctx_str(&s, "healer")),
        "notice_watch" => json!(ctx_str(&s, "watch")),
        // The view.
        "view_who" => json!(ctx_str(&s, "who")),
        "view_of" => json!(ctx_str(&s, "of")),
        "view_arms" => json!(ctx_str(&s, "arms")),
        "view_default" => json!(ctx_str(&s, "default")),
        "view_fine" => json!(s.ctx["fine"].as_u64().unwrap_or(0)),
        "view_still" => json!(s.ctx["still"].as_bool().unwrap_or(false)),
        "view_class" => json!(ctx_str(&s, "class")),
        "view_needs" => json!(ctx_str(&s, "needs")),
        "view_defaults" => json!(v.defaults()),
        "view_next_day" => {
            let every = d.view_every();
            let today = day_of(now);
            let mut next = today + 1;
            while !view_day(world, next) && next - today <= every {
                next += 1;
            }
            json!(crate::wounds::day_words(next as f64 * 24.0 + 1.0, now))
        }
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Arms>() else {
        return json!({"seized": [], "views": [], "notes": []});
    };
    json!({"warned_day": s.warned_day, "seized": s.seized, "left": s.left,
           "lodged": s.lodged, "lodged_day": s.lodged_day, "host_warned_day": s.host_warned_day,
           "leave_day": s.leave_day, "owed": s.owed, "views": s.views, "noticed": s.noticed,
           "stolen_seen": s.stolen_seen, "focus": s.focus, "notes": s.notes})
}

/// A save's book put back.
pub fn restore(world: &mut World, saved: Arms) {
    let mut s = world.get_resource_or_insert_with(Arms::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
    s.version += 1;
}

fn point(v: Option<&Json>) -> Option<DVec3> {
    let a = v?.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

pub fn register(app: &mut App) {
    app.init_resource::<Arms>();
    app.register_api(
        "story.arms",
        "Armed in the market, what folk notice, the view of arms. {act: \"warn\"} the watch \
         warns the player armed in the market now; {act: \"seize\"} the watch takes the arms \
         to the reeve; {act: \"hear\", id?} the court sits on it now; {act: \"redeem\"} the \
         fine paid, the arms given back; {act: \"licence\"} the reeve's leave to go armed \
         today; {act: \"lodge\", host} the player slept under the host's roof last night; \
         {act: \"host_warn\"} the host warns them; {act: \"leave_with\", host} arms left with \
         the host; {act: \"take_back\", host}; {act: \"notice\", who, kind?} someone remarks \
         on the player now (kind: Mine, Bleeding, Blade, Broken, Battered, Title, Office, \
         Armour, Bound, Scar, Fine); {act: \"view\"} the view of arms called now; {act: \
         \"view_households\"}; {act: \"view_me\", absent?}; {act: \"view_end\"}; {act: \
         \"pay_owed\"}; {act: \"market\", open: true|false|null} the market open whatever the \
         clock says; {act: \"cry\"} a hue raised now; {act: \"at\", square?, court?, hold?: \
         [x, y, z]} the editor's yard; {act: \"quiet\", quiet}. Returns the book.",
        r#"{"act": "warn"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Arms::default);
            let res = |r: Result<Json, String>| match r {
                Ok(v) => {
                    let mut o = json!({"ok": true});
                    if let (Json::Object(o), Json::Object(v)) = (&mut o, v) {
                        o.extend(v);
                    }
                    o
                }
                Err(why) => json!({"ok": false, "why": why}),
            };
            let out = match s("act").as_str() {
                "warn" => res(warn(world).map(|w| json!({"what": w}))),
                "seize" => res(seize(world).map(|id| json!({"id": id}))),
                "hear" => {
                    let id = args
                        .get("id")
                        .and_then(Json::as_u64)
                        .map(|i| i as u32)
                        .unwrap_or_else(|| {
                            world.resource::<Arms>().seized.last().map_or(0, |x| x.id)
                        });
                    hear(world, id, false);
                    json!({"ok": true, "id": id})
                }
                "redeem" => res(redeem(world).map(|p| json!({"paid": p}))),
                "licence" => res(licence(world).map(|p| json!({"paid": p}))),
                "lodge" => {
                    lodge(world, &s("host"));
                    json!({"ok": true})
                }
                "host_warn" => res(host_warn(world).map(|h| json!({"host": h}))),
                "leave_with" => res(leave_with(world, &s("host")).map(|w| json!({"what": w}))),
                "take_back" => res(take_back(world, &s("host")).map(|w| json!({"what": w}))),
                "notice" => res(notice(world, &s("who"), &s("kind")).map(|k| json!({"kind": k}))),
                "view" => res(call_view(world).map(|d| json!({"day": d}))),
                "view_households" => {
                    view_households(world);
                    json!({"ok": true})
                }
                "view_me" => {
                    let absent = args.get("absent").and_then(Json::as_bool).unwrap_or(false);
                    view_player(world, absent);
                    json!({"ok": true})
                }
                "view_end" => {
                    end_view(world);
                    json!({"ok": true})
                }
                "pay_owed" => res(pay_owed(world).map(|p| json!({"paid": p}))),
                "market" => {
                    let open = args.get("open").and_then(Json::as_bool);
                    world.resource_mut::<Arms>().open = open;
                    json!({"ok": true})
                }
                "cry" => {
                    let now = game_hours(world);
                    world.resource_mut::<Arms>().cry_h = now;
                    json!({"ok": true})
                }
                "at" => {
                    let mut p = world.get_resource_or_insert_with(ArmsPlaces::default);
                    if let Some(c) = point(args.get("square")) {
                        p.square = Some(c);
                    }
                    if let Some(c) = point(args.get("court")) {
                        p.court = Some(c);
                    }
                    if let Some(c) = point(args.get("hold")) {
                        p.hold = Some(c);
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Arms>().quiet = q;
                    json!({"ok": true})
                }
                "" => json!({"ok": true, "excused": excused(world), "open": market_open(world),
                             "in_square": in_square(world)}),
                other => json!({"ok": false, "why": format!("no act '{other}'")}),
            };
            let mut o = out;
            if let (Json::Object(o), Json::Object(st)) = (&mut o, state(world)) {
                for (k, v) in st {
                    o.entry(k).or_insert(v);
                }
            }
            Ok(o)
        },
    );
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_book_round_trips_through_a_save() {
        let a = Arms::default();
        let v = serde_json::to_value(&a).unwrap();
        let b: Arms = serde_json::from_value(v).unwrap();
        assert_eq!(b.cry_h, a.cry_h);
        assert_eq!(b.warned_day, -1);
        assert_eq!(b.lodged_day, -1);
    }

    fn piece(item: &str, kind: &str, value: u64, condition: f64, worn: &str) -> Piece {
        let (sort, heavy) = sort_of(item, kind, None);
        Piece {
            item: item.into(),
            name: item.replace('_', " "),
            kind: kind.into(),
            sort,
            heavy,
            value,
            condition,
            worn: worn.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_blade_a_buckler_and_mail_are_arms_a_kitchen_knife_and_a_jerkin_are_not() {
        assert!(piece("arming_sword", "weapon", 80, 1.0, "main_hand").is_arms());
        assert!(piece("buckler", "shield", 30, 1.0, "off_hand").is_arms());
        assert!(piece("mail_shirt", "armour", 88, 1.0, "body").is_arms());
        assert!(piece("helm", "armour", 120, 1.0, "head").is_arms());
        assert!(!piece("kitchen_knife", "weapon", 3, 1.0, "main_hand").is_arms());
        assert!(!piece("pitch_torch", "weapon", 3, 1.0, "main_hand").is_arms());
        assert!(!piece("jerkin", "armour", 19, 1.0, "body").is_arms());
        assert!(!piece("mail_mittens", "armour", 15, 1.0, "hands").is_arms());
        assert_eq!(piece("hunting_bow", "weapon", 90, 1.0, "").sort, "bow");
        assert_eq!(piece("dirk", "weapon", 30, 1.0, "").sort, "knife");
    }

    #[test]
    fn the_fine_is_a_fifth_of_the_worth_and_never_under_the_least() {
        let d = ArmsDefs::default();
        assert_eq!(d.fine_for(80), 16);
        assert_eq!(d.fine_for(10), LEAST);
        assert_eq!(d.fine_for(88 + 80), 33);
    }

    #[test]
    fn the_view_asks_by_worth_and_counts_battered_pieces_as_defaults() {
        assert_eq!(class_of(700).0, "substance");
        assert_eq!(class_of(200).0, "householder");
        assert_eq!(class_of(40).0, "poor");
        let mail = piece("mail_shirt", "armour", 88, 0.3, "body");
        assert!(meets(&mail, "mail") && meets(&mail, "body"));
        assert_eq!(mail.words("a"), "a battered mail shirt");
        assert_eq!(
            pieces_words(
                &[
                    piece("arming_sword", "weapon", 80, 1.0, "main_hand"),
                    piece("mail_shirt", "armour", 88, 0.0, "body")
                ],
                "your"
            ),
            "your arming sword and your broken mail shirt"
        );
    }
}
