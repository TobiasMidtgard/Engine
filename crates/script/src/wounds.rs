//! Wounds before the reeve, wear at the anvil (Round 64, research §69). The RPG keeps wounds by
//! the part of the body (`engine_rpg::wounds`: a cut in the right forearm, a locked left knee, a
//! severed hand), remembers who gave each and how, keeps them until a bandage, a splint or a
//! healer closes them (`rpg.treat`), and wears every weapon and piece of armour until a smith
//! mends it (`rpg.repair`). The law already fines a blow seen (bounty.rs), but not one that
//! answered a blow: a hue the villagers raise on the player for a fray the other started is let
//! be ([`answering`], a `settled` story event, item `fray`), and the court hears the fray. This
//! is what the Valley does about the wound itself:
//!
//! * **The healer's look at wounds** ("I'm hurt."). The healer names each wound, where, how and
//!   from whom, what it does (`rpg.wounds`), and the price to close them (`rpg.treat`'s ask);
//!   the cheap way is to have the bleeding bound ([`WoundsDefs::bind`] chits, the healer's own
//!   linen), and old scars come off for [`SCAR_CHITS`] each. A wound from a named hand: the
//!   healer will swear to it before the reeve.
//! * **Frays.** Blows between the player and a named person (not a bout's opponent, not the
//!   watch) are a fray, over [`FRAY_S`] after the last blow: who struck first, and what each
//!   took (the zones that grew worse since the first blow). The one the player wounded goes to
//!   the healer within the hour (by day) and complains to the reeve if the player struck first,
//!   or struck back harder than they were struck; one who started it and got the worse lets it
//!   lie. The player wounded by a named hand can complain to the reeve themselves.
//! * **The noon court.** The next noon at least [`COURT_AFTER_H`] on (Valencia's Furs, 1329:
//!   the surgeon swears "ab sagrament sens alcun salari" whether the wounded is out of danger).
//!   The healer swears to each wound. The one who struck first is in mercy for drawing blood
//!   ([`WoundsDefs::bloodwite`]; a blow without blood [`WoundsDefs::struck`]: Brightwaltham,
//!   1293) and pays the one they wounded the bot, by the wound ([`bot_for`], after Æthelberht's
//!   tariff), the leech's fee (what a healer asks to close those wounds, [`leech_for`]) and the
//!   days lost ([`days_for`] × [`WoundsDefs::day_wage`]: Exodus 21:18-19, kept in Alfred's
//!   prologue). One who struck back harder than they were struck is in mercy too and pays
//!   likewise (Lincolnshire, 1287: Hugh could have got away without his dagger; both fined a
//!   mark). A wounded one not out of danger (a crippled or severed part, or bleeding unbound,
//!   and not yet closed by a healer): the striker is held at [`WoundsDefs::hold`], or pledges
//!   [`WoundsDefs::pledge`] chits, until the healer swears them out of danger at a later noon.
//!   What the player can't pay is owed for [`CREDIT_DAYS`] days, and talked of after.
//! * **The anvil** ("Can you mend this?"). The smith names each worn weapon and piece of armour
//!   (the RPG's condition words) and the price (a tenth of its value, the RPG's), mends the worst
//!   or all of it (`rpg.repair`), hails the player when their blade broke and they pass the
//!   smithy, and keeps a book.
//!
//! The places files' `wounds`: `healer` (who swears; the healers' first, `sick`, by default),
//! `court`, `reeve`, `watch`, `hold`, `bind`, `day_wage`, `bloodwite`, `struck`, `pledge` and
//! `smiths` [{who, place}]. Lines in `wounds.yarn` (STAND-IN). Facts: `wounds_looked`,
//! `wounds_bound`, `wounds_closed`, `wounds_scars_off`, `wounds_fray`, `wounds_complained`,
//! `wounds_summoned`, `wounds_heard`, `wounds_held`, `wounds_pledged`, `wounds_out_of_danger`,
//! `wounds_owed`, `wounds_settled`, `wounds_defaulted`, `anvil_looked`, `anvil_mended`,
//! `anvil_broke`, `anvil_worn`. Save key "wounds".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::{DamageEvent, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, hour_words, name_of, place_at, real_now, set_fact};
use crate::fair::{alive, come, day_of, dismiss, errand, give, hour_of, pay, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};
use crate::sick::{and_list, due_words, where_words};

pub const WOUNDS_FILE: &str = "dialogue/shared/wounds";
/// Seconds between one bark and the next.
pub const SAY_S: f64 = 2.6;
/// A fray is over this long after its last blow (real seconds).
pub const FRAY_S: f64 = 20.0;
/// What a healer asks for each whole ruined part, and the least: the RPG's `rpg.treat` price
/// (engine_rpg::wounds' `HEALER_PER_WOUND` and `HEALER_LEAST`), for the wounds the court prices.
pub const PER_WOUND: f64 = 100.0;
pub const LEECH_LEAST: u64 = 10;
/// What a healer asks to take off a scar (the RPG's `SCAR_CHITS`).
pub const SCAR_CHITS: u64 = 50;
/// The healer's linen round the bleeding.
pub const BIND: u64 = 3;
/// A day's work, for the days a wound lays someone up.
pub const DAY_WAGE: u64 = 2;
/// In mercy for drawing blood, and for a blow without it.
pub const BLOODWITE: u64 = 5;
pub const STRUCK: u64 = 2;
/// Left with the reeve until the wounded is sworn out of danger.
pub const PLEDGE: u64 = 30;
pub const COURT_HOUR: f64 = 12.0;
pub const COURT_AFTER_H: f64 = 3.0;
/// How long after a fray's last blow (game hours) a hue or a witness's word of an assault by the
/// player is about that fray.
pub const ANSWER_H: f64 = 1.0;
/// The player is at the court within this of it.
pub const AT_COURT_M: f64 = 12.0;
/// The summons this long before the court.
pub const SUMMON_H: f64 = 1.0;
/// The one wounded goes to the healer this long after the fray (by day: the healer's hours).
pub const TO_HEALER_H: f64 = 1.0;
pub const HEALER_FROM: f64 = 7.0;
pub const HEALER_TO: f64 = 19.0;
/// Days to pay what the court laid on the player.
pub const CREDIT_DAYS: f64 = 3.0;
/// A wound can still be taken to the reeve this long after the fray.
pub const COMPLAIN_H: f64 = 48.0;
/// The smith hails a broken blade within this.
pub const HAIL_M: f64 = 8.0;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A smith: who, and where their anvil is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmithDef {
    pub who: String,
    pub place: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WoundsDefs {
    pub healer: String,
    pub court: String,
    pub reeve: String,
    pub watch: String,
    pub hold: String,
    pub bind: u64,
    pub day_wage: u64,
    pub bloodwite: u64,
    pub struck: u64,
    pub pledge: u64,
    pub smiths: Vec<SmithDef>,
}

impl WoundsDefs {
    pub fn is_empty(&self) -> bool {
        self.healer.is_empty() && self.reeve.is_empty() && self.smiths.is_empty()
    }

    pub fn extend(&mut self, o: WoundsDefs) {
        self.smiths.extend(o.smiths);
        for (mine, theirs) in [
            (&mut self.healer, o.healer),
            (&mut self.court, o.court),
            (&mut self.reeve, o.reeve),
            (&mut self.watch, o.watch),
            (&mut self.hold, o.hold),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.bind, o.bind),
            (&mut self.day_wage, o.day_wage),
            (&mut self.bloodwite, o.bloodwite),
            (&mut self.struck, o.struck),
            (&mut self.pledge, o.pledge),
        ] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
    }

    pub fn smith(&self, who: &str) -> Option<&SmithDef> {
        self.smiths.iter().find(|s| s.who == who)
    }

    fn reeve(&self) -> String {
        if self.reeve.is_empty() {
            "Aldous Penn".into()
        } else {
            self.reeve.clone()
        }
    }

    fn court(&self) -> String {
        if self.court.is_empty() {
            "village.cross".into()
        } else {
            self.court.clone()
        }
    }

    fn or(v: u64, d: u64) -> u64 {
        if v > 0 { v } else { d }
    }

    pub fn bind(&self) -> u64 {
        Self::or(self.bind, BIND)
    }
    pub fn wage(&self) -> u64 {
        Self::or(self.day_wage, DAY_WAGE)
    }
    pub fn bloodwite(&self) -> u64 {
        Self::or(self.bloodwite, BLOODWITE)
    }
    pub fn struck(&self) -> u64 {
        Self::or(self.struck, STRUCK)
    }
    pub fn pledge(&self) -> u64 {
        Self::or(self.pledge, PLEDGE)
    }
}

fn defs(world: &World) -> WoundsDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.wounds.clone())
        .unwrap_or_default()
}

/// Who swears to wounds: the places files' `healer`, else the first of `sick`'s healers.
fn healer_of(world: &World) -> String {
    let d = defs(world);
    if !d.healer.is_empty() {
        return d.healer;
    }
    world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.sick.healers.first().map(|h| h.who.clone()))
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------ the wounds

/// A wound as the healer sees it (one of `rpg.wounds`' zones).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hurt {
    pub zone: String,
    /// scratch, injured, crippled, severed.
    pub state: String,
    /// cut, stab, claw, bite, shot, blow, burn ("" not known).
    pub how: String,
    pub by: String,
    pub wound: f64,
    pub bleeding: bool,
    pub locked: bool,
    pub dressed: bool,
    pub does: String,
}

impl Hurt {
    /// It drew blood (Brightwaltham's *traxit sanguinem*): an edge, a point, teeth or claws, or
    /// it bled.
    pub fn blood(&self) -> bool {
        matches!(
            self.how.as_str(),
            "cut" | "stab" | "claw" | "bite" | "shot" | "wound"
        ) || self.bleeding
    }

    pub fn rank(&self) -> u8 {
        rank_of(&self.state)
    }

    /// Bleeding and not bound.
    pub fn open(&self) -> bool {
        self.bleeding && !self.dressed
    }

    /// A crippled or severed part, or bleeding unbound.
    pub fn dangerous(&self) -> bool {
        self.rank() >= 3 || self.open()
    }

    fn by_person(&self) -> bool {
        is_person_name(&self.by)
    }
}

pub fn rank_of(state: &str) -> u8 {
    match state {
        "scratch" => 1,
        "injured" => 2,
        "crippled" => 3,
        "severed" => 4,
        _ => 0,
    }
}

/// A person's name, not a beast's ("a wolf", "the boar").
fn is_person_name(by: &str) -> bool {
    !by.is_empty() && !by.starts_with("a ") && !by.starts_with("an ") && !by.starts_with("the ")
}

/// Æthelberht's bot, by the part and how bad (chits): "an injury of the bone four shillings,
/// the belly twelve, a broken thigh twelve".
pub fn bot_for(zone: &str, state: &str) -> u64 {
    let base = if zone == "belly" {
        6
    } else if zone == "head" || zone == "neck" {
        4
    } else if zone == "chest"
        || zone.ends_with("hand")
        || zone.ends_with("thigh")
        || zone.ends_with("knee")
    {
        3
    } else {
        2
    };
    match state {
        "injured" => base,
        "crippled" => base * 3,
        "severed" => base * 10,
        _ => 0,
    }
}

/// Days a wound lays someone up (the worst of them counts).
pub fn days_for(hurts: &[Hurt]) -> u64 {
    hurts
        .iter()
        .map(|h| match h.state.as_str() {
            "injured" => 1,
            "crippled" => 3,
            "severed" => 7,
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// What a healer asks to close these wounds: the RPG's price (a hundred chits a whole ruined
/// part, a cut-off one not counted, ten at least).
pub fn leech_for(hurts: &[Hurt]) -> u64 {
    let w: f64 = hurts
        .iter()
        .filter(|h| h.state != "severed")
        .map(|h| h.wound)
        .sum();
    if hurts.is_empty() {
        0
    } else if w > 0.005 {
        ((w * PER_WOUND).round() as u64).max(LEECH_LEAST)
    } else {
        LEECH_LEAST
    }
}

pub fn bot_of(hurts: &[Hurt]) -> u64 {
    hurts.iter().map(|h| bot_for(&h.zone, &h.state)).sum()
}

/// "a cut to the bone in your right forearm, from Ewan Dray, still bleeding": `whose` is
/// "your" (the healer to the player, who gave it said) or "the" (on oath, the court knows).
pub fn hurt_words(h: &Hurt, whose: &str) -> String {
    let z = &h.zone;
    let a_how = match h.how.as_str() {
        "cut" => "a cut",
        "stab" => "a stab wound",
        "claw" => "claw marks",
        "bite" => "a bite",
        "shot" => "a shot wound",
        "burn" => "a burn",
        _ => "a wound",
    };
    let blow = h.how == "blow";
    let mut s = match (h.state.as_str(), blow) {
        ("severed", _) => format!("{whose} {z} cut off"),
        ("crippled", true) if z.ends_with("knee") => format!("a smashed {z}"),
        ("crippled", true) => format!("a broken {z}"),
        ("crippled", false) => format!("{a_how} to the bone in {whose} {z}"),
        ("injured", true) => format!("a bad bruise on {whose} {z}"),
        ("injured", false) => format!("{a_how} in {whose} {z}"),
        (_, true) => format!("a bruise on {whose} {z}"),
        _ => format!("a scratch on {whose} {z}"),
    };
    if whose == "your" && !h.by.is_empty() {
        s.push_str(&format!(", from {}", h.by));
    }
    // On oath the wound as it was found: what it does now is the healer's look.
    if whose == "your" && h.open() {
        s.push_str(", still bleeding");
    }
    if whose == "your" && h.locked {
        s.push_str(", the joint locked");
    }
    s
}

/// The worst wounds first, said as a list ("and two lesser" past three).
pub fn hurts_words(hurts: &[Hurt], whose: &str) -> String {
    let mut v: Vec<Hurt> = hurts.iter().filter(|h| h.rank() > 0).cloned().collect();
    v.sort_by(|a, b| b.rank().cmp(&a.rank()).then(b.wound.total_cmp(&a.wound)));
    // All from one hand: said once, after (the healer's next line names it).
    if v.len() > 1 && v.iter().all(|h| h.by == v[0].by) {
        for h in v.iter_mut() {
            h.by.clear();
        }
    }
    let mut parts: Vec<String> = v.iter().take(3).map(|h| hurt_words(h, whose)).collect();
    if v.len() > 3 {
        let more = v.len() - 3;
        parts.push(format!(
            "{} lesser",
            if more == 1 {
                "one".to_string()
            } else {
                count_word(more)
            }
        ));
    }
    // Parts with commas of their own are kept apart with semicolons.
    let s = if parts.iter().any(|p| p.contains(',')) && parts.len() > 1 {
        let (last, rest) = parts.split_last().expect("two or more");
        format!("{}; and {last}", rest.join("; "))
    } else {
        and_list(&parts)
    };
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn count_word(n: usize) -> String {
    match n {
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        5 => "five".into(),
        6 => "six".into(),
        7 => "seven".into(),
        _ => n.to_string(),
    }
}

fn hurt_of(z: &Json) -> Hurt {
    let s = |k: &str| z[k].as_str().unwrap_or_default().to_string();
    let bleeding = z["bleeding"]
        .as_f64()
        .map(|b| b > 0.01)
        .or_else(|| z["bleeding"].as_bool())
        .unwrap_or(false);
    Hurt {
        zone: s("zone"),
        state: s("state"),
        how: s("how"),
        by: s("by"),
        wound: z["wound"].as_f64().unwrap_or(0.0),
        bleeding,
        locked: z["locked"].as_bool().unwrap_or(false),
        dressed: z["dressed"].as_bool().unwrap_or(false),
        does: s("does"),
    }
}

/// `rpg.wounds` for the player (`who` = [`PLAYER`]) or someone by name.
fn wounds_of(world: &mut World, who: &str) -> Json {
    if !has_api(world, "rpg.wounds") {
        return Json::Null;
    }
    let args = if who == PLAYER {
        json!({})
    } else {
        json!({"who": who})
    };
    call_api(world, "rpg.wounds", args).unwrap_or(Json::Null)
}

/// Someone's wounds now (unhurt parts left out).
pub fn hurts_of(world: &mut World, who: &str) -> Vec<Hurt> {
    let w = wounds_of(world, who);
    w["zones"]
        .as_array()
        .map(|zs| zs.iter().map(hurt_of).filter(|h| h.rank() > 0).collect())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------ the state

/// The healer's look at the player's wounds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WoundLook {
    pub healer: String,
    pub hurts: Vec<Hurt>,
    pub price: u64,
    pub have: u64,
    pub scars: u32,
    pub scar_words: Vec<String>,
    pub severed: Vec<String>,
    pub refused: String,
    pub h: f64,
}

impl WoundLook {
    pub fn bleeding(&self) -> bool {
        self.hurts.iter().any(Hurt::open)
    }

    /// The worst wound from a named hand.
    pub fn by_person(&self) -> Option<&Hurt> {
        self.hurts
            .iter()
            .filter(|h| h.by_person())
            .max_by(|a, b| a.rank().cmp(&b.rank()).then(a.wound.total_cmp(&b.wound)))
    }

    pub fn worst(&self) -> Option<&Hurt> {
        self.hurts
            .iter()
            .max_by(|a, b| a.rank().cmp(&b.rank()).then(a.wound.total_cmp(&b.wound)))
    }
}

/// What the court laid on each side of a fray.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Judgement {
    /// Who struck first (the player is [`PLAYER`]).
    pub striker: String,
    /// The one struck first struck back harder than they were struck (1287: both in mercy).
    pub harder: bool,
    /// What the other pays the player: the bot, the leech's fee, the days lost (and their chits).
    pub bot_to_me: u64,
    pub leech_to_me: u64,
    pub days_to_me: u64,
    pub wage_to_me: u64,
    /// What the player pays the other.
    pub bot_from_me: u64,
    pub leech_from_me: u64,
    pub days_from_me: u64,
    pub wage_from_me: u64,
    /// In mercy (to the lord, by the reeve).
    pub mercy_me: u64,
    pub mercy_them: u64,
    pub mayhem: bool,
    /// Who wasn't out of danger at the hearing ("" nobody).
    pub danger: String,
    pub absent: bool,
    /// Paid to the player, paid by the player, still owed by the player (and when).
    pub got: u64,
    pub paid: u64,
    pub owed: u64,
    pub due_h: f64,
    pub settled: bool,
    pub defaulted: bool,
}

impl Judgement {
    pub fn to_me(&self) -> u64 {
        self.bot_to_me + self.leech_to_me + self.wage_to_me
    }
    pub fn from_me(&self) -> u64 {
        self.bot_from_me + self.leech_from_me + self.wage_from_me
    }
}

/// Blows between the player and a named person.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fray {
    pub id: u32,
    pub other: String,
    /// Who struck first ([`PLAYER`] or the other).
    pub first: String,
    pub place: String,
    pub from_h: f64,
    pub last_h: f64,
    pub blows_me: u32,
    pub blows_them: u32,
    /// The parts' wounds when the first blow fell (zone, wound, severed).
    pub before_me: Vec<(String, f64)>,
    pub before_them: Vec<(String, f64)>,
    pub closed: bool,
    /// What each took in it.
    pub on_me: Vec<Hurt>,
    pub on_them: Vec<Hurt>,
    pub died: bool,
    /// The healer closed their wounds.
    pub me_healed_h: Option<f64>,
    pub them_healed_h: Option<f64>,
    /// When the other goes to the healer (0: they don't), and whether they were sent.
    pub to_healer_h: f64,
    pub sent: bool,
    /// Who took it to the reeve ([`PLAYER`], the other, "" nobody) and when.
    pub complaint: String,
    pub complaint_h: f64,
    /// The other let it lie (they started it and got the worse).
    pub let_lie: bool,
    pub court_h: f64,
    pub summoned: bool,
    pub heard: bool,
    pub moved: u32,
    pub dropped: bool,
    pub judgement: Option<Judgement>,
    /// The other held, or the player's pledge, until the wounded is sworn out of danger.
    pub held: bool,
    pub pledge: u64,
    pub out_court_h: f64,
    pub out_h: Option<f64>,
    /// The court's last word said: the held one led off, the rest gone back to their day.
    pub led: bool,
    /// A hue raised on the player for this fray, which the other started, was let be.
    pub hue_let_be: bool,
    #[serde(skip)]
    pub last_real: f64,
}

impl Fray {
    pub fn me_first(&self) -> bool {
        self.first == PLAYER
    }

    /// The most either side took (the highest rank).
    fn worst(hurts: &[Hurt]) -> u8 {
        hurts.iter().map(Hurt::rank).max().unwrap_or(0)
    }

    /// The one struck first struck back harder than they were struck.
    pub fn harder(&self) -> bool {
        if self.me_first() {
            Self::worst(&self.on_me) > Self::worst(&self.on_them)
        } else {
            Self::worst(&self.on_them) > Self::worst(&self.on_me)
        }
    }

    pub fn wounded(&self) -> bool {
        !self.on_me.is_empty() || !self.on_them.is_empty()
    }

    pub fn pending(&self) -> bool {
        !self.complaint.is_empty() && !self.heard && !self.dropped
    }
}

/// A piece the smith looked at.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Worn {
    pub item: String,
    pub name: String,
    pub condition: f64,
    pub word: String,
    pub price: u64,
    pub weapon: bool,
}

impl Worn {
    pub fn broke(&self) -> bool {
        self.condition <= 0.0
    }
}

/// The smith's look at what the player carries.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnvilLook {
    pub smith: String,
    pub worn: Vec<Worn>,
    pub have: u64,
    pub h: f64,
}

impl AnvilLook {
    pub fn total(&self) -> u64 {
        self.worn.iter().map(|w| w.price).sum()
    }
}

/// A line of the smith's book.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mend {
    pub id: u32,
    pub smith: String,
    pub item: String,
    pub name: String,
    pub before: f64,
    pub price: u64,
    pub h: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Wounds {
    pub look: Option<WoundLook>,
    pub frays: Vec<Fray>,
    pub anvil: Option<AnvilLook>,
    pub mends: Vec<Mend>,
    /// Broken pieces not mended yet (items), and those the smith has hailed.
    pub broke: Vec<String>,
    pub hailed: Vec<String>,
    /// The fray the barks and the court speak of.
    pub focus: u32,
    pub next_id: u32,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    #[serde(skip)]
    pub damage: MessageCursor<DamageEvent>,
    /// A mend of ours under way: the RPG's `repaired` is ours, not the book's twice.
    #[serde(skip)]
    pub mending: bool,
    /// Whom the player last struck, fray or not ([`answering`]: a hue for a later blow at
    /// someone else is not let be for an earlier fray).
    pub struck_last: String,
    /// No court, healer's visits or debts by themselves (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Clone for Wounds {
    fn clone(&self) -> Self {
        Wounds {
            look: self.look.clone(),
            frays: self.frays.clone(),
            anvil: self.anvil.clone(),
            mends: self.mends.clone(),
            broke: self.broke.clone(),
            hailed: self.hailed.clone(),
            focus: self.focus,
            next_id: self.next_id,
            notes: self.notes.clone(),
            queue: self.queue.clone(),
            next_say: self.next_say,
            cursor: MessageCursor::default(),
            damage: MessageCursor::default(),
            mending: self.mending,
            struck_last: self.struck_last.clone(),
            quiet: self.quiet,
            version: self.version,
        }
    }
}

impl Wounds {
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

    pub fn fray(&self, id: u32) -> Option<&Fray> {
        self.frays.iter().find(|f| f.id == id)
    }

    fn fray_mut(&mut self, id: u32) -> Option<&mut Fray> {
        self.frays.iter_mut().find(|f| f.id == id)
    }

    /// The fray open with `other` (blows still falling).
    pub fn open_with(&self, other: &str) -> Option<&Fray> {
        self.frays
            .iter()
            .rev()
            .find(|f| f.other == other && !f.closed)
    }

    /// The fray the talk is about: the focus, else the latest closed one with wounds.
    pub fn current(&self) -> Option<&Fray> {
        self.fray(self.focus).or_else(|| {
            self.frays
                .iter()
                .rev()
                .find(|f| f.closed && f.wounded() && !f.died)
        })
    }

    /// What the player owes the court.
    pub fn owed(&self) -> u64 {
        self.frays
            .iter()
            .filter_map(|f| f.judgement.as_ref())
            .filter(|j| !j.settled && !j.defaulted)
            .map(|j| j.owed)
            .sum()
    }

    /// A fray the player can still take to the reeve: they took a wound from the other, it
    /// isn't before the court yet, and it is fresh.
    pub fn complainable(&self, now: f64) -> Option<&Fray> {
        self.frays.iter().rev().find(|f| {
            f.closed
                && !f.on_me.is_empty()
                && f.complaint.is_empty()
                && !f.died
                && now - f.last_h <= COMPLAIN_H
        })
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
    let mut s = world.resource_mut::<Wounds>();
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
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<Wounds>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Wounds>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": WOUNDS_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

/// The next noon at least `after` hours from `now`.
pub fn next_noon(now: f64, after: f64) -> f64 {
    let mut day = day_of(now + after);
    loop {
        let t = day as f64 * 24.0 + COURT_HOUR;
        if t >= now + after {
            return t;
        }
        day += 1;
    }
}

/// Which day `at` falls on, said from `now`: "today", "tomorrow", "in three days".
pub fn day_words(at: f64, now: f64) -> String {
    let days = (at / 24.0).floor() - (now / 24.0).floor();
    match days as i64 {
        i64::MIN..=0 => "today".into(),
        1 => "tomorrow".into(),
        n => format!("in {} days", crate::rumour::count_words(n as f64)),
    }
}

/// When someone hurt at `now` goes to the healer: an hour on by day, else the next morning.
pub fn healer_hour(now: f64) -> f64 {
    let t = now + TO_HEALER_H;
    let h = hour_of(t);
    if (HEALER_FROM..HEALER_TO).contains(&h) {
        t
    } else if h >= HEALER_TO {
        (day_of(t) + 1) as f64 * 24.0 + HEALER_FROM
    } else {
        day_of(t) as f64 * 24.0 + HEALER_FROM
    }
}

fn court_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<WoundsPlaces>().and_then(|p| p.court) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.court())
}

fn healer_at(world: &mut World, healer: &str) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<WoundsPlaces>().and_then(|p| p.healer) {
        return Some(p);
    }
    let place = world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.sick.healer(healer).map(|h| h.place.clone()))
        .unwrap_or_default();
    place_at(world, &place).or_else(|| where_is(world, healer))
}

fn hold_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<WoundsPlaces>().and_then(|p| p.hold) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.hold).or_else(|| court_at(world))
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn my_name(world: &mut World) -> String {
    player(world).map(|e| name_of(world, e)).unwrap_or_default()
}

/// How the court speaks of the player: "the stranger" while they are one, else their name.
fn you_words(world: &mut World) -> String {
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

/// Someone a fray can be with: a named person of the place (a talk or a day), alive, not the
/// watch, not a bout's opponent.
fn fray_person(world: &mut World, e: Entity) -> Option<String> {
    let name = name_of(world, e);
    if !is_person_name(&name) || name.is_empty() {
        return None;
    }
    let dead = world
        .get_resource::<StoryWorld>()
        .is_some_and(|w| w.dead.contains(&name));
    if dead {
        return None;
    }
    let person = world.get::<crate::quest_world::Talk>(e).is_some()
        || crate::case::people(world).iter().any(|(x, _)| *x == e);
    if !person || crate::bounty::is_watch(world, e) {
        return None;
    }
    let bout = world
        .get_resource::<crate::bout::Bouts>()
        .and_then(|b| b.now.as_ref())
        .and_then(|b| b.opponent);
    if bout == Some(e) {
        return None;
    }
    Some(name)
}

// ----------------------------------------------------------------------------- the healer

/// The healer looks the player's wounds over: each one, the price to close them, the scars.
pub fn look(world: &mut World, healer: &str) -> Result<WoundLook, String> {
    world.get_resource_or_insert_with(Wounds::default);
    if healer.is_empty() {
        return Err("no healer".into());
    }
    let now = game_hours(world);
    let w = wounds_of(world, PLAYER);
    let mut l = WoundLook {
        healer: healer.into(),
        h: now,
        ..Default::default()
    };
    l.hurts = w["zones"]
        .as_array()
        .map(|zs| zs.iter().map(hurt_of).filter(|h| h.rank() > 0).collect())
        .unwrap_or_default();
    l.scar_words = w["scars"]
        .as_array()
        .map(|s| {
            s.iter()
                .filter_map(|x| x["text"].as_str().or_else(|| x["what"].as_str()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    l.scars = l.scar_words.len() as u32;
    l.price = w["healer_price"].as_u64().unwrap_or(0);
    if has_api(world, "rpg.treat") {
        let r = call_api(
            world,
            "rpg.treat",
            json!({"how": "healer", "healer": healer, "ask": true}),
        )?;
        if r["ok"] == false {
            l.refused = r["why"].as_str().unwrap_or("No.").to_string();
        }
        l.price = r["price"].as_u64().unwrap_or(l.price);
        l.have = r["have"].as_u64().unwrap_or(0);
        if let Some(n) = r["scars"].as_u64() {
            l.scars = n as u32;
        }
        l.severed = r["severed"]
            .as_array()
            .map(|s| {
                s.iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
    }
    {
        let mut s = world.resource_mut::<Wounds>();
        s.look = Some(l.clone());
        s.version += 1;
    }
    set_fact(world, "wounds_looked", json!(healer));
    Ok(l)
}

fn current_look(world: &mut World, healer: &str) -> Result<WoundLook, String> {
    let l = world
        .resource::<Wounds>()
        .look
        .clone()
        .filter(|l| l.healer == healer);
    match l {
        Some(l) => Ok(l),
        None => look(world, healer),
    }
}

/// The healer binds the bleeding with their own linen, for [`WoundsDefs::bind`] chits.
pub fn bind(world: &mut World, healer: &str) -> Result<u64, String> {
    let l = current_look(world, healer)?;
    if !l.bleeding() {
        return Err("Nothing's bleeding.".into());
    }
    let price = defs(world).bind();
    pay(world, price, healer)?;
    if has_api(world, "rpg.give") {
        let _ = call_api(world, "rpg.give", json!({"item": "bandage", "count": 1}));
    }
    if has_api(world, "rpg.treat") {
        let r = call_api(world, "rpg.treat", json!({"how": "bandage"}))?;
        if r["ok"] == false {
            return Err(r["why"].as_str().unwrap_or("No.").to_string());
        }
    }
    {
        let mut s = world.resource_mut::<Wounds>();
        s.note(format!("{healer} bound the bleeding for {price} chits"));
    }
    set_fact(world, "wounds_bound", json!(healer));
    let _ = look(world, healer);
    Ok(price)
}

/// The healer closes every wound for the price (and the scars, with `scars`).
pub fn close(world: &mut World, healer: &str, scars: bool) -> Result<u64, String> {
    let l = current_look(world, healer)?;
    if !l.refused.is_empty() {
        return Err(l.refused);
    }
    let price = l.price
        + if scars {
            SCAR_CHITS * l.scars as u64
        } else {
            0
        };
    if price == 0 {
        return Err("Nothing a healer's hands need to mend.".into());
    }
    if l.have < price {
        return Err(format!("{price} chits, and you have {}", l.have));
    }
    let mut paid = price;
    if has_api(world, "rpg.treat") {
        let r = call_api(
            world,
            "rpg.treat",
            json!({"how": "healer", "healer": healer, "scars": scars}),
        )?;
        if r["ok"] == false {
            return Err(r["why"].as_str().unwrap_or("No.").to_string());
        }
        paid = r["price"].as_u64().unwrap_or(price);
    }
    healed(world, PLAYER);
    {
        let mut s = world.resource_mut::<Wounds>();
        let what = if l.hurts.is_empty() {
            format!("{} scar{}", l.scars, if l.scars == 1 { "" } else { "s" })
        } else {
            format!(
                "{} wound{}{}",
                l.hurts.len(),
                if l.hurts.len() == 1 { "" } else { "s" },
                if scars && l.scars > 0 {
                    " and the scars"
                } else {
                    ""
                }
            )
        };
        s.note(format!("{healer} closed {what} for {paid} chits"));
    }
    set_fact(world, "wounds_closed", json!(paid));
    if scars && l.scars > 0 {
        set_fact(world, "wounds_scars_off", json!(l.scars));
    }
    let _ = look(world, healer);
    Ok(paid)
}

/// The healer has closed `who`'s wounds: every fray they were hurt in knows it.
fn healed(world: &mut World, who: &str) {
    let now = game_hours(world);
    if who == PLAYER {
        set_fact(world, "wounds_me_healed", json!(1));
    }
    let mut s = world.resource_mut::<Wounds>();
    for f in s.frays.iter_mut().filter(|f| f.closed) {
        if who == PLAYER && !f.on_me.is_empty() && f.me_healed_h.is_none() {
            f.me_healed_h = Some(now);
        }
        if f.other == who && !f.on_them.is_empty() && f.them_healed_h.is_none() {
            f.them_healed_h = Some(now);
        }
    }
    s.version += 1;
}

// ------------------------------------------------------------------------------ the frays

fn snapshot(world: &mut World, who: &str) -> Vec<(String, f64)> {
    hurts_of(world, who)
        .into_iter()
        .map(|h| {
            let w = if h.state == "severed" { 2.0 } else { h.wound };
            (h.zone, w)
        })
        .collect()
}

/// A blow between the player and someone (`from` struck `to`; one of them [`PLAYER`]).
pub fn blow(world: &mut World, from: &str, to: &str) -> Result<u32, String> {
    world.get_resource_or_insert_with(Wounds::default);
    let other = if from == PLAYER { to } else { from };
    if other == PLAYER || other.is_empty() || (from != PLAYER && to != PLAYER) {
        return Err("a fray is the player's".into());
    }
    let now = game_hours(world);
    let real = real_now(world);
    if let Some(id) = world.resource::<Wounds>().open_with(other).map(|f| f.id) {
        let mut s = world.resource_mut::<Wounds>();
        if let Some(f) = s.fray_mut(id) {
            if from == PLAYER {
                f.blows_me += 1;
            } else {
                f.blows_them += 1;
            }
            f.last_h = now;
            f.last_real = real;
        }
        s.version += 1;
        return Ok(id);
    }
    let before_me = snapshot(world, PLAYER);
    let before_them = snapshot(world, other);
    let place = me_at(world)
        .map(|p| crate::case::place_holding(world, p))
        .unwrap_or_default();
    let mut s = world.resource_mut::<Wounds>();
    let id = s.id();
    s.frays.push(Fray {
        id,
        other: other.into(),
        first: from.into(),
        place,
        from_h: now,
        last_h: now,
        blows_me: u32::from(from == PLAYER),
        blows_them: u32::from(from != PLAYER),
        before_me,
        before_them,
        last_real: real,
        ..Default::default()
    });
    if s.frays.len() > 24 {
        s.frays.remove(0);
    }
    let who = if from == PLAYER {
        format!("you struck {other}")
    } else {
        format!("{other} struck you")
    };
    s.note(format!("a fray: {who} first"));
    Ok(id)
}

/// The parts that grew worse since `before` (wounds from someone else left out).
fn grown(now: Vec<Hurt>, before: &[(String, f64)], giver: &str) -> Vec<Hurt> {
    now.into_iter()
        .filter(|h| {
            let was = before
                .iter()
                .find(|(z, _)| *z == h.zone)
                .map_or(0.0, |(_, w)| *w);
            let w = if h.state == "severed" { 2.0 } else { h.wound };
            w > was + 0.004 && (h.by.is_empty() || h.by == giver)
        })
        .map(|mut h| {
            if h.by.is_empty() {
                h.by = giver.to_string();
            }
            h
        })
        .collect()
}

/// The fray is over: what each took, the other to the healer, the other's complaint.
pub fn close_fray(world: &mut World, id: u32) {
    let Some(f) = world.resource::<Wounds>().fray(id).cloned() else {
        return;
    };
    if f.closed {
        return;
    }
    let me = my_name(world);
    let now = game_hours(world);
    let died = !alive(world, &f.other);
    let on_me = grown(hurts_of(world, PLAYER), &f.before_me, &f.other);
    let on_them = if died {
        Vec::new()
    } else {
        grown(hurts_of(world, &f.other), &f.before_them, &me)
    };
    let mut g = f.clone();
    g.closed = true;
    g.died = died;
    g.on_me = on_me;
    g.on_them = on_them;
    if died {
        let mut s = world.resource_mut::<Wounds>();
        if let Some(x) = s.fray_mut(id) {
            *x = g;
        }
        s.note(format!(
            "the fray with {} ended in a death: the crowner's, not the reeve's",
            f.other
        ));
        return;
    }
    if !g.wounded() {
        let mut s = world.resource_mut::<Wounds>();
        if let Some(x) = s.fray_mut(id) {
            *x = g;
        }
        s.note(format!("the fray with {}: blows, and no wound", f.other));
        return;
    }
    // The one the player wounded goes to the healer, and to the reeve if the player started
    // it or struck back harder.
    let mut says = Vec::new();
    if !g.on_them.is_empty() {
        g.to_healer_h = healer_hour(now);
        if g.me_first() || g.harder() {
            g.complaint = g.other.clone();
            g.complaint_h = now;
            g.court_h = next_noon(now, COURT_AFTER_H);
            says.push(say(&g.other, "FrayThreat"));
        } else {
            g.let_lie = true;
            says.push(say(&g.other, "FrayLetLie"));
        }
    }
    let blood_me = g.on_me.iter().any(Hurt::blood);
    let blood_them = g.on_them.iter().any(Hurt::blood);
    let court = g.court_h;
    let complained = !g.complaint.is_empty();
    {
        let mut s = world.resource_mut::<Wounds>();
        if let Some(x) = s.fray_mut(id) {
            *x = g.clone();
        }
        s.focus = id;
        let me_took = if g.on_me.is_empty() {
            "nothing".to_string()
        } else {
            hurts_words(&g.on_me, "your").to_lowercase()
        };
        let they_took = if g.on_them.is_empty() {
            "nothing".to_string()
        } else {
            hurts_words(&g.on_them, "the").to_lowercase()
        };
        s.note(format!(
            "the fray with {}: you took {me_took}; they took {they_took}",
            g.other
        ));
        if complained {
            s.note(format!(
                "{} goes to the reeve: the court, {}",
                g.other,
                hour_words(hour_of(court))
            ));
        }
    }
    queue(world, says);
    set_fact(world, "wounds_fray", json!(g.other));
    if complained {
        // A new case: what the last one left in the facts is gone.
        for (k, v) in [
            ("wounds_heard", json!("")),
            ("wounds_owed", json!(0)),
            ("wounds_settled", json!(0)),
            ("wounds_defaulted", json!(0)),
        ] {
            set_fact(world, k, v);
        }
        set_fact(world, "wounds_summoned", json!(g.other));
    }
    quest_event(
        world,
        "wounds_fray",
        &g.other,
        json!({"other": g.other, "first": g.first, "blood_me": blood_me,
               "blood_them": blood_them, "complaint": g.complaint}),
    );
    if complained {
        quest_event(
            world,
            "wounds_accused",
            &g.other,
            json!({"other": g.other, "court_h": court}),
        );
    }
}

/// The player takes the latest wound from a named hand to the reeve.
pub fn complain(world: &mut World) -> Result<f64, String> {
    world.get_resource_or_insert_with(Wounds::default);
    let now = game_hours(world);
    let Some(id) = world.resource::<Wounds>().complainable(now).map(|f| f.id) else {
        return Err("Nothing to take to the reeve.".into());
    };
    let at = next_noon(now, COURT_AFTER_H);
    let other = {
        let mut s = world.resource_mut::<Wounds>();
        let f = s.fray_mut(id).expect("found");
        f.complaint = PLAYER.into();
        f.complaint_h = now;
        f.court_h = at;
        let other = f.other.clone();
        s.focus = id;
        s.note(format!(
            "you took {other}'s blow to the reeve: the court, {}",
            hour_words(hour_of(at))
        ));
        other
    };
    set_fact(world, "wounds_heard", json!(""));
    set_fact(world, "wounds_dropped", json!(""));
    set_fact(world, "wounds_complained", json!(other));
    quest_event(
        world,
        "wounds_complained",
        &other,
        json!({"other": other, "court_h": at}),
    );
    Ok(at)
}

fn damage_step(world: &mut World) {
    let hits: Vec<DamageEvent> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Wounds>().damage);
        let hits = world
            .get_resource::<Messages<DamageEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Wounds>().damage = cursor;
        hits
    };
    if hits.is_empty() {
        return;
    }
    let Some(me) = player(world) else {
        return;
    };
    for d in hits {
        if d.amount <= 0.0 {
            continue;
        }
        let Some(src) = d.source else {
            continue;
        };
        if src == d.target {
            continue;
        }
        if src == me {
            let n = name_of(world, d.target);
            world.resource_mut::<Wounds>().struck_last = n;
            if let Some(n) = fray_person(world, d.target) {
                let _ = blow(world, PLAYER, &n);
            }
        } else if d.target == me
            && let Some(n) = fray_person(world, src)
        {
            let _ = blow(world, &n, PLAYER);
        }
    }
}

fn fray_step(world: &mut World) {
    let real = real_now(world);
    let over: Vec<u32> = world
        .resource::<Wounds>()
        .frays
        .iter()
        .filter(|f| !f.closed && real - f.last_real >= FRAY_S)
        .map(|f| f.id)
        .collect();
    for id in over {
        close_fray(world, id);
    }
}

/// The one the player wounded goes to the healer, who closes it.
fn healer_step(world: &mut World) {
    let now = game_hours(world);
    let healer = healer_of(world);
    if healer.is_empty() {
        return;
    }
    let due: Vec<(u32, String, bool)> = world
        .resource::<Wounds>()
        .frays
        .iter()
        .filter(|f| {
            f.to_healer_h > 0.0 && f.them_healed_h.is_none() && !f.died && now >= f.to_healer_h
        })
        .map(|f| (f.id, f.other.clone(), f.sent))
        .collect();
    let Some(at) = healer_at(world, &healer) else {
        return;
    };
    for (id, other, sent) in due {
        if !alive(world, &other) {
            continue;
        }
        if !sent {
            errand(world, &other, at, "wounds_healer", 1.4);
            let mut s = world.resource_mut::<Wounds>();
            if let Some(f) = s.fray_mut(id) {
                f.sent = true;
            }
            s.version += 1;
        }
        if !come(world, &other, Some(at), 4.0) {
            continue;
        }
        tend(world, id);
    }
}

/// The healer closes the wounds of the one the player wounded.
pub fn tend(world: &mut World, id: u32) {
    let Some(f) = world.resource::<Wounds>().fray(id).cloned() else {
        return;
    };
    let healer = healer_of(world);
    if has_api(world, "rpg.treat") {
        let _ = call_api(world, "rpg.treat", json!({"who": f.other, "how": "mend"}));
    }
    healed(world, &f.other);
    {
        let mut s = world.resource_mut::<Wounds>();
        s.focus = id;
        s.note(format!(
            "{healer} closed {}'s wounds: {} chits by the healer's price",
            f.other,
            leech_for(&f.on_them)
        ));
    }
    queue(
        world,
        vec![say(&healer, "HealerTends"), say(&f.other, "TendedSays")],
    );
    dismiss(world, &f.other);
}

/// Whether `who` ([`PLAYER`] or the other) is still in danger from the fray's wounds.
pub fn in_danger(world: &mut World, f: &Fray, who: &str) -> bool {
    let (mine, healed) = if who == PLAYER {
        (&f.on_me, f.me_healed_h)
    } else {
        (&f.on_them, f.them_healed_h)
    };
    if mine.is_empty() || healed.is_some() {
        return false;
    }
    let zones: Vec<String> = mine.iter().map(|h| h.zone.clone()).collect();
    let live = hurts_of(world, who);
    if live.is_empty() && !has_api(world, "rpg.wounds") {
        return mine.iter().any(Hurt::dangerous);
    }
    live.iter()
        .filter(|h| zones.contains(&h.zone))
        .any(Hurt::dangerous)
}

// ------------------------------------------------------------------------------- the court

fn court_step(world: &mut World) {
    let now = game_hours(world);
    let d = defs(world);
    let healer = healer_of(world);
    let due: Vec<Fray> = world
        .resource::<Wounds>()
        .frays
        .iter()
        .filter(|f| f.pending())
        .cloned()
        .collect();
    let Some(at) = court_at(world) else {
        return;
    };
    for f in due {
        if !f.summoned && now >= f.court_h - SUMMON_H {
            errand(world, &f.other, at, "wounds_court", 2.2);
            errand(world, &healer, at, "wounds_court", 2.6);
            errand(world, &d.reeve(), at, "wounds_court", 1.4);
            let mut s = world.resource_mut::<Wounds>();
            if let Some(g) = s.fray_mut(f.id) {
                g.summoned = true;
            }
            s.version += 1;
        }
        if now < f.court_h {
            continue;
        }
        let here = me_at(world).is_some_and(|p| flat(p, at) <= AT_COURT_M);
        if !here {
            if now < f.court_h + 1.0 {
                continue;
            }
            if f.complaint == PLAYER {
                // The one who complained not there: the next noon, then it lies.
                let next = next_noon(now, COURT_AFTER_H);
                let mut s = world.resource_mut::<Wounds>();
                let g = s.fray_mut(f.id).expect("found");
                g.moved += 1;
                if g.moved >= 2 {
                    g.dropped = true;
                    s.note(format!(
                        "you didn't come to the court twice: the reeve let {}'s blow lie",
                        f.other
                    ));
                    set_fact(world, "wounds_dropped", json!(f.other));
                } else {
                    g.court_h = next;
                    g.summoned = false;
                    s.note(format!(
                        "you weren't at the court; {} answers the next noon",
                        f.other
                    ));
                }
                continue;
            }
            hear(world, f.id, true);
            return;
        }
        hear(world, f.id, false);
        return;
    }
}

/// The reeve hears the fray: the healer's oath, who struck first, what each pays.
pub fn hear(world: &mut World, id: u32, absent: bool) {
    let Some(f) = world.resource::<Wounds>().fray(id).cloned() else {
        return;
    };
    let d = defs(world);
    let now = game_hours(world);
    let reeve = d.reeve();
    let healer = healer_of(world);
    let harder = f.harder();
    let wage = d.wage();
    let side = |hurts: &[Hurt]| (bot_of(hurts), leech_for(hurts), days_for(hurts));
    let (bot_me, leech_me, days_me) = side(&f.on_me);
    let (bot_them, leech_them, days_them) = side(&f.on_them);
    let mercy_for = |hurts: &[Hurt], blows: u32| {
        if hurts.iter().any(Hurt::blood) {
            d.bloodwite()
        } else if blows > 0 && !hurts.is_empty() {
            d.struck()
        } else {
            0
        }
    };
    let mut j = Judgement {
        striker: f.first.clone(),
        harder,
        absent,
        mayhem: f
            .on_me
            .iter()
            .chain(f.on_them.iter())
            .any(|h| h.state == "severed"),
        ..Default::default()
    };
    // The striker pays for what they did; the one struck only if they struck back harder.
    let me_pays = f.me_first() || harder;
    let they_pay = !f.me_first() || harder;
    if they_pay {
        j.bot_to_me = bot_me;
        j.leech_to_me = leech_me;
        j.days_to_me = days_me;
        j.wage_to_me = days_me * wage;
        j.mercy_them = mercy_for(&f.on_me, f.blows_them);
    }
    if me_pays {
        j.bot_from_me = bot_them;
        j.leech_from_me = leech_them;
        j.days_from_me = days_them;
        j.wage_from_me = days_them * wage;
        j.mercy_me = mercy_for(&f.on_them, f.blows_me);
    }
    // Who is owed and not out of danger: the one struck first (and the striker too, if the
    // one struck struck back harder).
    let defender = if f.me_first() {
        f.other.clone()
    } else {
        PLAYER.into()
    };
    if in_danger(world, &f, &defender) {
        j.danger = defender.clone();
    }
    // The chits: what the other pays the player, and what the player pays (the other, net,
    // and the reeve).
    let to_me = j.to_me();
    let from_me = j.from_me();
    let net_out = from_me.saturating_sub(to_me);
    let net_in = to_me.saturating_sub(from_me);
    if net_in > 0 {
        give(world, net_in);
        j.got = net_in;
    }
    let mut owe = 0;
    if net_out > 0 {
        match pay(world, net_out, &f.other) {
            Ok(()) => j.paid += net_out,
            Err(_) => owe += net_out,
        }
    }
    if j.mercy_me > 0 {
        match pay(world, j.mercy_me, &reeve) {
            Ok(()) => j.paid += j.mercy_me,
            Err(_) => owe += j.mercy_me,
        }
    }
    if owe > 0 {
        j.owed = owe;
        j.due_h = now + CREDIT_DAYS * 24.0;
    }
    // Held, or pledged, until the healer swears the wounded out of danger.
    let mut held = false;
    let mut pledge = 0;
    if !j.danger.is_empty() {
        if f.me_first() {
            let p = d.pledge();
            if pay(world, p, &reeve).is_ok() {
                pledge = p;
            }
        } else {
            held = true;
        }
    }
    let striker_words = if f.me_first() {
        "you".to_string()
    } else {
        f.other.clone()
    };
    {
        let mut s = world.resource_mut::<Wounds>();
        s.focus = id;
        if let Some(g) = s.fray_mut(id) {
            g.heard = true;
            g.judgement = Some(j.clone());
            g.held = held;
            g.pledge = pledge;
        }
        let mut line = format!(
            "the court: {striker_words} struck first; {} to you, {} from you, {} in mercy",
            j.to_me(),
            j.from_me(),
            j.mercy_me
        );
        if harder {
            line.push_str("; struck back harder, both in mercy");
        }
        if held {
            line.push_str(&format!(
                "; {} held till you are sworn out of danger",
                f.other
            ));
        }
        if pledge > 0 {
            line.push_str(&format!(
                "; your pledge of {pledge} till {} is out of danger",
                f.other
            ));
        }
        if owe > 0 {
            line.push_str(&format!(
                "; {owe} owed, due {}",
                due_words(now + CREDIT_DAYS * 24.0, now)
            ));
        }
        s.note(line);
    }
    let mut says = vec![
        say(
            &reeve,
            if absent {
                "WoundsAbsent"
            } else {
                "WoundsCourt"
            },
        ),
        say(&healer, "WoundsSworn"),
    ];
    if harder {
        says.push(say(&healer, "WoundsSwornBoth"));
    }
    says.push(say(
        &f.other,
        if f.me_first() {
            "WoundsAccuses"
        } else {
            "WoundsOwned"
        },
    ));
    says.push(say(&reeve, "WoundsJudged"));
    if harder {
        says.push(say(&reeve, "WoundsBoth"));
    }
    if held {
        says.push(say(&reeve, "WoundsHeld"));
        says.push(say(&f.other, "HeldSays"));
    }
    if pledge > 0 {
        says.push(say(&reeve, "WoundsPledge"));
    }
    if owe > 0 {
        says.push(say(&reeve, "WoundsOwe"));
    }
    queue(world, says);
    let striker = if f.me_first() {
        PLAYER.to_string()
    } else {
        f.other.clone()
    };
    let what = if j.mayhem {
        "maimed someone in a fray"
    } else {
        "drew blood in a fray"
    };
    crate::rumour::court_word(
        world,
        format!("drew_blood_{id}"),
        if j.mayhem { "maimed" } else { "drew_blood" },
        &striker,
        what,
        d.court(),
        &[reeve.clone(), healer.clone()],
    );
    if held {
        set_fact(world, "wounds_me_healed", json!(0));
        set_fact(world, "wounds_out_of_danger", json!(""));
        set_fact(world, "wounds_held", json!(f.other));
    }
    set_fact(world, "wounds_heard", json!(f.other));
    if pledge > 0 {
        set_fact(world, "wounds_pledged", json!(pledge));
    }
    if owe > 0 {
        set_fact(world, "wounds_owed", json!(owe));
    }
    if held {
        quest_event(
            world,
            "wounds_held_over",
            &f.other,
            json!({"other": f.other, "healer": healer}),
        );
    }
    quest_event(
        world,
        "wounds_heard",
        &f.other,
        json!({"other": f.other, "striker": striker, "to_me": j.to_me(),
               "from_me": j.from_me(), "held": held, "pledge": pledge, "owed": owe}),
    );
}

/// The wounded sworn out of danger at a later noon: the held let go, the pledge given back.
/// Once the court's last word is said: the one held led to the hold by the watch, everyone
/// else summoned back to their day (nobody walks off mid-hearing).
fn led_step(world: &mut World) {
    let done: Vec<Fray> = {
        let s = world.resource::<Wounds>();
        if !s.queue.is_empty() {
            return;
        }
        s.frays
            .iter()
            .filter(|f| f.heard && !f.led)
            .cloned()
            .collect()
    };
    if done.is_empty() {
        return;
    }
    let d = defs(world);
    let healer = healer_of(world);
    for f in done {
        {
            let mut s = world.resource_mut::<Wounds>();
            if let Some(g) = s.fray_mut(f.id) {
                g.led = true;
            }
            s.version += 1;
        }
        dismiss(world, &healer);
        dismiss(world, &d.reeve());
        let hold = if f.held && f.out_h.is_none() {
            hold_at(world)
        } else {
            None
        };
        match hold {
            Some(p) => {
                errand(world, &f.other, p, "wounds_held", 0.8);
                if !d.watch.is_empty() {
                    errand(world, &d.watch, p, "wounds_held", 2.0);
                }
            }
            None => dismiss(world, &f.other),
        }
    }
}

fn out_step(world: &mut World) {
    let now = game_hours(world);
    let waiting: Vec<Fray> = world
        .resource::<Wounds>()
        .frays
        .iter()
        .filter(|f| f.heard && (f.held || f.pledge > 0) && f.out_h.is_none())
        .cloned()
        .collect();
    for f in waiting {
        let defender = if f.me_first() {
            f.other.clone()
        } else {
            PLAYER.to_string()
        };
        if defender != PLAYER && !alive(world, &defender) {
            let mut s = world.resource_mut::<Wounds>();
            if let Some(g) = s.fray_mut(f.id) {
                g.out_h = Some(now);
                g.died = true;
            }
            s.note(format!(
                "{defender} died before they were out of danger: the crowner's now, and your pledge forfeit"
            ));
            continue;
        }
        if f.out_court_h <= 0.0 {
            if !in_danger(world, &f, &defender) {
                let at = next_noon(now, 0.5);
                let mut s = world.resource_mut::<Wounds>();
                if let Some(g) = s.fray_mut(f.id) {
                    g.out_court_h = at;
                }
                s.note(format!(
                    "the healer will swear {} out of danger at the court, {}",
                    if defender == PLAYER {
                        "you".to_string()
                    } else {
                        defender.clone()
                    },
                    hour_words(hour_of(at))
                ));
            }
            continue;
        }
        if now < f.out_court_h {
            continue;
        }
        swear_out(world, f.id);
    }
}

/// The healer swears the wounded out of danger before the reeve.
pub fn swear_out(world: &mut World, id: u32) {
    let Some(f) = world.resource::<Wounds>().fray(id).cloned() else {
        return;
    };
    let now = game_hours(world);
    let d = defs(world);
    let healer = healer_of(world);
    if f.pledge > 0 {
        give(world, f.pledge);
    }
    if f.held {
        dismiss(world, &f.other);
        if !d.watch.is_empty() {
            dismiss(world, &d.watch);
        }
    }
    {
        let mut s = world.resource_mut::<Wounds>();
        s.focus = id;
        if let Some(g) = s.fray_mut(id) {
            g.out_h = Some(now);
        }
        let what = if f.held {
            format!("{} let go", f.other)
        } else {
            format!("your pledge of {} given back", f.pledge)
        };
        s.note(format!("{healer} swore out of danger at the court: {what}"));
    }
    let mut says = vec![say(&healer, "WoundsOutOfDanger")];
    says.push(say(
        &d.reeve(),
        if f.held {
            "WoundsLetGo"
        } else {
            "WoundsPledgeBack"
        },
    ));
    queue(world, says);
    set_fact(world, "wounds_out_of_danger", json!(f.other));
    quest_event(
        world,
        "wounds_out_of_danger",
        &f.other,
        json!({"other": f.other, "held": f.held, "pledge": f.pledge}),
    );
}

/// What the court laid on the player, paid at the reeve's.
pub fn settle(world: &mut World) -> Result<u64, String> {
    let owed = world.resource::<Wounds>().owed();
    if owed == 0 {
        return Err("You owe the court nothing.".into());
    }
    let reeve = defs(world).reeve();
    pay(world, owed, &reeve)?;
    {
        let mut s = world.resource_mut::<Wounds>();
        for f in s.frays.iter_mut() {
            if let Some(j) = f.judgement.as_mut().filter(|j| j.owed > 0 && !j.settled) {
                j.paid += j.owed;
                j.settled = true;
            }
        }
        s.note(format!("you paid the court the {owed} chits you owed"));
    }
    set_fact(world, "wounds_settled", json!(owed));
    quest_event(world, "wounds_settled", &reeve, json!({"paid": owed}));
    Ok(owed)
}

fn debts_step(world: &mut World) {
    let now = game_hours(world);
    let due: Vec<(u32, String, u64)> = world
        .resource::<Wounds>()
        .frays
        .iter()
        .filter_map(|f| f.judgement.as_ref().map(|j| (f, j)))
        .filter(|(_, j)| j.owed > 0 && !j.settled && !j.defaulted && now >= j.due_h)
        .map(|(f, j)| (f.id, f.other.clone(), j.owed))
        .collect();
    let reeve = defs(world).reeve();
    for (id, other, owed) in due {
        {
            let mut s = world.resource_mut::<Wounds>();
            if let Some(j) = s.fray_mut(id).and_then(|f| f.judgement.as_mut()) {
                j.defaulted = true;
            }
            s.note(format!(
                "the {owed} chits the court laid on you came due unpaid"
            ));
        }
        set_fact(world, "wounds_defaulted", json!(owed));
        crate::rumour::court_word(
            world,
            format!("owes_bot_{id}"),
            "owes_bot",
            PLAYER,
            &other,
            String::new(),
            &[reeve.clone(), other.clone()],
        );
        quest_event(
            world,
            "wounds_defaulted",
            &other,
            json!({"other": other, "owed": owed}),
        );
    }
}

// ------------------------------------------------------------------------------- the anvil

/// The player's worn weapons and armour, with the smith's price (a tenth of the value, the
/// RPG's `rpg.repair`), the worst first.
pub fn worn_gear(world: &mut World) -> Vec<Worn> {
    let w = wounds_of(world, PLAYER);
    let stacks = if has_api(world, "rpg.describe") {
        call_api(world, "rpg.describe", json!({}))
            .ok()
            .and_then(|v| {
                v["belongings"]["stacks"]
                    .as_array()
                    .or_else(|| v["stacks"].as_array())
                    .cloned()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let value_of = |item: &str| {
        stacks
            .iter()
            .find(|s| s["item"].as_str() == Some(item))
            .map(|s| {
                let n = s["count"].as_f64().unwrap_or(1.0).max(1.0);
                s["value_chits"].as_f64().unwrap_or(0.0) / n
            })
            .unwrap_or(0.0)
    };
    let mut out: Vec<Worn> = w["gear"]
        .as_array()
        .map(|g| {
            g.iter()
                .filter(|x| x["condition"].as_f64().unwrap_or(1.0) < 0.999)
                .map(|x| {
                    let item = x["item"].as_str().unwrap_or_default().to_string();
                    let price = ((value_of(&item) * 0.1).ceil() as u64).max(1);
                    Worn {
                        name: x["name"].as_str().unwrap_or(&item).to_string(),
                        condition: x["condition"].as_f64().unwrap_or(1.0),
                        word: x["word"].as_str().unwrap_or_default().to_string(),
                        weapon: x["weapon"].as_bool().unwrap_or(false),
                        price,
                        item,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.condition.total_cmp(&b.condition));
    out
}

/// The smith looks over what the player carries.
pub fn anvil_look(world: &mut World, smith: &str) -> Result<AnvilLook, String> {
    world.get_resource_or_insert_with(Wounds::default);
    if smith.is_empty() {
        return Err("no smith".into());
    }
    let now = game_hours(world);
    let worn = worn_gear(world);
    let have = if has_api(world, "rpg.describe") {
        call_api(world, "rpg.describe", json!({}))
            .ok()
            .and_then(|v| {
                v["belongings"]["chits"]
                    .as_u64()
                    .or_else(|| v["chits"].as_u64())
            })
            .unwrap_or(0)
    } else {
        0
    };
    let l = AnvilLook {
        smith: smith.into(),
        worn,
        have,
        h: now,
    };
    {
        let mut s = world.resource_mut::<Wounds>();
        s.anvil = Some(l.clone());
        s.version += 1;
    }
    set_fact(world, "anvil_looked", json!(smith));
    Ok(l)
}

/// The smith mends `item` ("" the worst, "all" everything worn): what it cost.
pub fn mend(world: &mut World, smith: &str, item: &str) -> Result<u64, String> {
    let l = anvil_look(world, smith)?;
    if l.worn.is_empty() {
        return Err("Nothing here wants the hammer.".into());
    }
    let todo: Vec<Worn> = match item {
        "" => l.worn.iter().take(1).cloned().collect(),
        "all" => l.worn.clone(),
        i => l.worn.iter().filter(|w| w.item == i).cloned().collect(),
    };
    if todo.is_empty() {
        return Err("You've nothing like that wants mending.".into());
    }
    let price: u64 = todo.iter().map(|w| w.price).sum();
    if l.have < price && has_api(world, "rpg.describe") {
        return Err(format!("{price} chits, and you have {}", l.have));
    }
    let now = game_hours(world);
    let mut paid = 0;
    world.resource_mut::<Wounds>().mending = true;
    for w in &todo {
        let mut p = w.price;
        if has_api(world, "rpg.repair") {
            let r = call_api(
                world,
                "rpg.repair",
                json!({"item": w.item, "how": "smith", "smith": smith}),
            );
            match r {
                Ok(v) if v["ok"] != false => p = v["price"].as_u64().unwrap_or(p),
                Ok(v) => {
                    world.resource_mut::<Wounds>().mending = false;
                    return Err(v["why"].as_str().unwrap_or("No.").to_string());
                }
                Err(e) => {
                    world.resource_mut::<Wounds>().mending = false;
                    return Err(e);
                }
            }
        }
        paid += p;
        book(world, smith, w, p, now);
    }
    world.resource_mut::<Wounds>().mending = false;
    let names: Vec<String> = todo.iter().map(|w| w.name.to_lowercase()).collect();
    set_fact(world, "anvil_mended", json!(and_list(&names)));
    quest_event(
        world,
        "anvil_mended",
        smith,
        json!({"smith": smith, "what": and_list(&names), "paid": paid}),
    );
    let _ = anvil_look(world, smith);
    Ok(paid)
}

fn book(world: &mut World, smith: &str, w: &Worn, price: u64, now: f64) {
    let mut s = world.resource_mut::<Wounds>();
    let id = s.id();
    s.mends.push(Mend {
        id,
        smith: smith.into(),
        item: w.item.clone(),
        name: w.name.clone(),
        before: w.condition,
        price,
        h: now,
    });
    if s.mends.len() > 40 {
        s.mends.remove(0);
    }
    s.broke.retain(|b| *b != w.item);
    s.hailed.retain(|b| *b != w.item);
    s.note(format!(
        "{smith} mended your {} ({}) for {price} chits",
        w.name.to_lowercase(),
        if w.broke() {
            "broken".to_string()
        } else {
            w.word.clone()
        }
    ));
}

/// A smith hails the player passing with a broken piece.
fn hail_step(world: &mut World) {
    let todo: Vec<String> = {
        let s = world.resource::<Wounds>();
        s.broke
            .iter()
            .filter(|b| !s.hailed.contains(b))
            .cloned()
            .collect()
    };
    if todo.is_empty() {
        return;
    }
    let Some(me) = me_at(world) else {
        return;
    };
    let smiths: Vec<String> = defs(world).smiths.iter().map(|s| s.who.clone()).collect();
    for smith in smiths {
        let Some(at) = where_is(world, &smith) else {
            continue;
        };
        if flat(at, me) > HAIL_M {
            continue;
        }
        {
            let mut s = world.resource_mut::<Wounds>();
            s.hailed.extend(todo.iter().cloned());
            s.version += 1;
        }
        queue(world, vec![say(&smith, "AnvilHail")]);
        return;
    }
}

fn item_name(world: &mut World, item: &str) -> String {
    let w = wounds_of(world, PLAYER);
    w["gear"]
        .as_array()
        .and_then(|g| g.iter().find(|x| x["item"].as_str() == Some(item)))
        .and_then(|x| x["name"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| item.replace('_', " "))
}

// ------------------------------------------------------------------------------- the step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Wounds::default);
    let d = defs(world);
    let evs: Vec<StoryEvent> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Wounds>().cursor);
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Wounds>().cursor = cursor;
        evs
    };
    if d.is_empty() {
        // Read and drop the blows, so a world that gains the defs later starts fresh.
        let mut cursor = std::mem::take(&mut world.resource_mut::<Wounds>().damage);
        if let Some(m) = world.get_resource::<Messages<DamageEvent>>() {
            cursor.read(m).for_each(drop);
        }
        world.resource_mut::<Wounds>().damage = cursor;
        return;
    }
    let me = player(world);
    for ev in &evs {
        let mine = ev.actor.is_none() || ev.actor == me;
        match ev.kind.as_str() {
            "healed" => {
                if mine {
                    healed(world, PLAYER);
                } else if let Some(a) = ev.actor {
                    let n = name_of(world, a);
                    healed(world, &n);
                }
            }
            "gear_broke" if mine => {
                let name = item_name(world, &ev.item);
                {
                    let mut s = world.resource_mut::<Wounds>();
                    if !s.broke.contains(&ev.item) {
                        s.broke.push(ev.item.clone());
                    }
                    s.note(format!("your {} broke", name.to_lowercase()));
                }
                set_fact(world, "anvil_mended", json!(""));
                set_fact(world, "anvil_broke", json!(name.to_lowercase()));
                quest_event(
                    world,
                    "anvil_broke",
                    "",
                    json!({"item": ev.item, "what": name.to_lowercase()}),
                );
            }
            "gear_worn" if mine => {
                let name = item_name(world, &ev.item);
                set_fact(world, "anvil_worn", json!(name.to_lowercase()));
                quest_event(world, "anvil_worn", "", json!({"item": ev.item}));
            }
            "repaired" if mine && !world.resource::<Wounds>().mending => {
                let smith = ev.target.map(|t| name_of(world, t)).unwrap_or_default();
                if !smith.is_empty() {
                    let name = item_name(world, &ev.item);
                    let now = game_hours(world);
                    let w = Worn {
                        item: ev.item.clone(),
                        name,
                        ..Default::default()
                    };
                    book(world, &smith, &w, ev.amount.max(0.0) as u64, now);
                }
            }
            // A hue raised (its witnesses come with it) or the watch stopping them.
            "hue" | "accost" if ev.actor.is_some() && ev.actor == me && ev.item == "assault" => {
                let_be(world, ev);
            }
            _ => {}
        }
    }
    damage_step(world);
    fray_step(world);
    if !world.resource::<Wounds>().quiet {
        healer_step(world);
        court_step(world);
        led_step(world);
        out_step(world);
        debts_step(world);
    }
    hail_step(world);
    say_step(world);
}

/// The player's latest fray, if the other started it, its last blow is fresh ([`ANSWER_H`]) and
/// the player has struck nobody else since: who started it. Answering a blow is no crime of theirs: the watch charges
/// nothing for it (bounty.rs), a host doesn't count it (stranger.rs), and the court hears the
/// fray.
pub fn answering(world: &World) -> Option<String> {
    let s = world.get_resource::<Wounds>()?;
    let now = game_hours(world);
    let f = s
        .frays
        .iter()
        .filter(|f| f.blows_me > 0)
        .max_by(|a, b| a.last_h.total_cmp(&b.last_h))?;
    (!f.me_first() && !f.first.is_empty() && s.struck_last == f.other && now - f.last_h <= ANSWER_H)
        .then(|| f.first.clone())
}

/// A hue raised on the player, or the watch stopping them, for an assault that answered a blow:
/// the villagers let them be (a `settled` story event, item `fray`, for them and the one who
/// started it), each time; the fray's book says so once.
fn let_be(world: &mut World, ev: &StoryEvent) {
    let Some(first) = answering(world) else {
        return;
    };
    let other = crate::story::named(world, &first);
    let id = {
        let mut s = world.resource_mut::<Wounds>();
        let Some(f) = s
            .frays
            .iter_mut()
            .filter(|f| f.blows_me > 0)
            .max_by(|a, b| a.last_h.total_cmp(&b.last_h))
        else {
            return;
        };
        let fresh = !f.hue_let_be;
        f.hue_let_be = true;
        let id = f.id;
        if fresh {
            s.note(format!("the hue on you let be: {first} struck first"));
            s.version += 1;
        }
        id
    };
    if let Some(mut m) = world.get_resource_mut::<Messages<StoryEvent>>() {
        m.write(StoryEvent {
            kind: "settled".into(),
            actor: ev.actor,
            target: other,
            item: "fray".into(),
            place: ev.place.clone(),
            amount: f64::from(id),
        });
    }
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("wounds", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Wounds::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let d = defs(world);
    let s = world.resource::<Wounds>().clone();
    let healer = healer_of(world);
    let latest = s
        .frays
        .iter()
        .rev()
        .find(|f| f.other == me && f.closed)
        .cloned();
    match what {
        "is_smith" => json!(d.smith(&me).is_some()),
        "is_wounds_healer" => json!(!me.is_empty() && me == healer),
        "is_wounds_reeve" => json!(!me.is_empty() && d.reeve() == me),
        "fray_with_me" => json!(latest.as_ref().is_some_and(|f| f.wounded())),
        "fray_first_me" => json!(latest.as_ref().is_some_and(|f| !f.me_first())),
        "wounds_held_me" => json!(
            s.frays
                .iter()
                .any(|f| f.other == me && f.held && f.out_h.is_none())
        ),
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Wounds>().clone();
    let now = game_hours(world);
    let healer = healer_of(world);
    let l = s.look.clone().unwrap_or_default();
    let f = s.current().cloned().unwrap_or_default();
    let j = f.judgement.clone().unwrap_or_default();
    let a = s.anvil.clone().unwrap_or_default();
    let fray_by = l.by_person().map(|h| h.by.clone()).unwrap_or_default();
    match what {
        // The healer's look.
        "wounds_hurt" => {
            let hurts = hurts_of(world, PLAYER);
            let scars = wounds_of(world, PLAYER)["scars"]
                .as_array()
                .map_or(0, Vec::len);
            json!(!hurts.is_empty() || scars > 0)
        }
        "wounds_found" => json!(!l.hurts.is_empty()),
        "wounds_named" => json!(hurts_words(&l.hurts, "your")),
        "wounds_count" => json!(l.hurts.len()),
        "wounds_worst_does" => json!(l.worst().map(does_words).unwrap_or_default()),
        "wounds_bleeding" => json!(l.bleeding()),
        "wounds_bind_price" => json!(d.bind()),
        "wounds_price" => json!(l.price),
        "wounds_have" => json!(l.have),
        "wounds_refused" => json!(!l.refused.is_empty()),
        "wounds_why" => json!(l.refused),
        "wounds_scars" => json!(l.scars),
        "wounds_scar_price" => json!(SCAR_CHITS * u64::from(l.scars)),
        "wounds_all_price" => json!(l.price + SCAR_CHITS * u64::from(l.scars)),
        "wounds_scar_words" => json!(l.scar_words.first().cloned().unwrap_or_default()),
        "wounds_severed" => json!(and_list(&l.severed)),
        "wounds_by" => json!(fray_by),
        "wounds_by_first" => json!(
            !fray_by.is_empty()
                && s.frays
                    .iter()
                    .rev()
                    .find(|f| f.other == fray_by && f.closed)
                    .is_some_and(|f| !f.me_first())
        ),
        "wounds_can_complain" => json!(s.complainable(now).is_some()),
        "wounds_complain_other" => json!(
            s.complainable(now)
                .map(|f| f.other.clone())
                .unwrap_or_default()
        ),
        "wounds_healer" => json!(healer),
        // The fray and its court.
        "wounds_other" => json!(f.other),
        "wounds_place_words" => json!(where_words(world, &f.place)),
        "wounds_me_first" => json!(f.me_first()),
        "wounds_complained_by_me" => json!(f.complaint == PLAYER),
        "wounds_pending" => json!(f.pending()),
        "wounds_court_day" => json!(if f.court_h > 0.0 {
            day_words(f.court_h, now)
        } else {
            String::new()
        }),
        "wounds_you" => json!(you_words(world)),
        "wounds_took_me" => json!(hurts_words(&f.on_me, "your")),
        "wounds_took_them" => json!(hurts_words(&f.on_them, "the")),
        "wounds_sworn" => {
            // The healer's oath on the one owed (the one struck first).
            let (who, hurts) = if f.me_first() {
                (f.other.clone(), &f.on_them)
            } else {
                (you_words(world), &f.on_me)
            };
            json!(sworn_words(&who, hurts))
        }
        "wounds_sworn_striker" => {
            let (who, hurts) = if f.me_first() {
                (you_words(world), &f.on_me)
            } else {
                (f.other.clone(), &f.on_them)
            };
            json!(sworn_words(&who, hurts))
        }
        "wounds_danger" => json!(!j.danger.is_empty()),
        "wounds_harder" => json!(j.harder),
        "wounds_mayhem" => json!(j.mayhem),
        // The reeve to the player: "You struck first", "To you".
        "wounds_striker" => json!(if f.me_first() {
            "You".to_string()
        } else {
            f.other.clone()
        }),
        "wounds_struck" => json!(if f.me_first() {
            f.other.clone()
        } else {
            "you".to_string()
        }),
        "wounds_mercy" => json!(if f.me_first() {
            j.mercy_me
        } else {
            j.mercy_them
        }),
        "wounds_mercy_back" => json!(if f.me_first() {
            j.mercy_them
        } else {
            j.mercy_me
        }),
        "wounds_blood" => json!(if f.me_first() {
            f.on_them.iter().any(Hurt::blood)
        } else {
            f.on_me.iter().any(Hurt::blood)
        }),
        // What the striker pays the one struck (and back, if harder).
        "wounds_bot" => json!(if f.me_first() {
            j.bot_from_me
        } else {
            j.bot_to_me
        }),
        "wounds_leech" => json!(if f.me_first() {
            j.leech_from_me
        } else {
            j.leech_to_me
        }),
        "wounds_days" => json!(if f.me_first() {
            j.days_from_me
        } else {
            j.days_to_me
        }),
        "wounds_wage" => json!(if f.me_first() {
            j.wage_from_me
        } else {
            j.wage_to_me
        }),
        "wounds_days_words" => {
            let (days, wage) = if f.me_first() {
                (j.days_from_me, j.wage_from_me)
            } else {
                (j.days_to_me, j.wage_to_me)
            };
            json!(days_words(days, wage))
        }
        "wounds_back" => json!(if f.me_first() { j.to_me() } else { j.from_me() }),
        "wounds_to_me" => json!(j.to_me()),
        "wounds_from_me" => json!(j.from_me()),
        "wounds_got" => json!(j.got),
        "wounds_paid" => json!(j.paid),
        "wounds_owed" => json!(s.owed()),
        "wounds_due" => json!(
            s.frays
                .iter()
                .filter_map(|f| f.judgement.as_ref())
                .find(|j| j.owed > 0 && !j.settled && !j.defaulted)
                .map(|j| due_words(j.due_h, now))
                .unwrap_or_default()
        ),
        "wounds_held" => json!(if f.held {
            f.other.clone()
        } else {
            String::new()
        }),
        "wounds_hold_place" => json!(if d.hold.is_empty() {
            "by the watch".to_string()
        } else {
            format!("at {}", crate::case::place_name(world, &d.hold))
        }),
        "wounds_pledge" => json!(f.pledge),
        "wounds_absent" => json!(j.absent),
        "wounds_out" => json!(f.out_h.is_some()),
        "wounds_reeve" => json!(d.reeve()),
        // The anvil.
        "anvil_found" => json!(!a.worn.is_empty()),
        "anvil_named" => json!(anvil_words(&a.worn)),
        "anvil_count" => json!(a.worn.len()),
        "anvil_worst" => json!(
            a.worn
                .first()
                .map(|w| w.name.to_lowercase())
                .unwrap_or_default()
        ),
        "anvil_worst_price" => json!(a.worn.first().map_or(0, |w| w.price)),
        "anvil_worst_broke" => json!(a.worn.first().is_some_and(Worn::broke)),
        "anvil_total" => json!(a.total()),
        "anvil_have" => json!(a.have),
        "anvil_worn" => json!(!worn_gear(world).is_empty()),
        "anvil_broke" => json!(
            s.broke
                .last()
                .map(|i| item_name(world, i).to_lowercase())
                .unwrap_or_default()
        ),
        "anvil_last" => json!(
            s.mends
                .last()
                .map(|m| m.name.to_lowercase())
                .unwrap_or_default()
        ),
        "anvil_last_price" => json!(s.mends.last().map_or(0, |m| m.price)),
        "anvil_mended_n" => json!(s.mends.len()),
        _ => Json::Null,
    }
}

/// "That left knee won't serve you till it's closed. The joint locks, walking stiff-legged, no
/// climbing." (the RPG's `does`, in the healer's mouth).
pub fn does_words(h: &Hurt) -> String {
    if h.does.is_empty() {
        return String::new();
    }
    let what = h.does.replace(": ", ", ");
    let mut c = what.chars();
    let what: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    format!("That {} won't serve you till it's closed. {what}.", h.zone)
}

/// ", 6 for three days lost" ("" for none).
pub fn days_words(days: u64, wage: u64) -> String {
    match days {
        0 => String::new(),
        1 => format!(", {wage} for a day lost"),
        n => format!(", {wage} for {} days lost", count_word(n as usize)),
    }
}

/// "Ewan Dray has a bad bruise on the left upper arm."
pub fn sworn_words(who: &str, hurts: &[Hurt]) -> String {
    if hurts.is_empty() {
        return format!("{who}: not a mark");
    }
    let list = hurts_words(hurts, "the");
    let mut c = list.chars();
    let lower: String = c
        .next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default();
    format!("{who} has {lower}")
}

/// "your arming sword (battered, 3 chits) and your mail shirt (broken, 9 chits)".
pub fn anvil_words(worn: &[Worn]) -> String {
    let parts: Vec<String> = worn
        .iter()
        .take(4)
        .map(|w| {
            let word = if w.broke() {
                "broken".to_string()
            } else if w.word.is_empty() {
                format!("{}% worn", ((1.0 - w.condition) * 100.0).round())
            } else {
                w.word.to_lowercase()
            };
            format!(
                "your {} ({word}, {} chit{})",
                w.name.to_lowercase(),
                w.price,
                if w.price == 1 { "" } else { "s" }
            )
        })
        .collect();
    let s = and_list(&parts);
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Wounds>() else {
        return json!({"frays": [], "mends": [], "notes": []});
    };
    json!({"look": s.look, "frays": s.frays, "anvil": s.anvil, "mends": s.mends,
           "broke": s.broke, "owed": s.owed(), "focus": s.focus, "notes": s.notes})
}

/// A save's book put back.
pub fn restore(world: &mut World, saved: Wounds) {
    let mut s = world.get_resource_or_insert_with(Wounds::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
    s.version += 1;
}

pub fn after_load(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<Wounds>() {
        // A fray left open in the save is over.
        for f in s.frays.iter_mut() {
            f.last_real = f64::NEG_INFINITY;
        }
        s.version += 1;
    }
}

/// Points the editor's shots put in (its yard is not the Valley's).
#[derive(Resource, Clone, Debug, Default)]
pub struct WoundsPlaces {
    pub court: Option<DVec3>,
    pub healer: Option<DVec3>,
    pub hold: Option<DVec3>,
    /// Not read by the story (the smith hails from where they stand); the editor's yard.
    pub smithy: Option<DVec3>,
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
    app.init_resource::<Wounds>();
    app.register_api(
        "story.wounds",
        "Wounds before the reeve, wear at the anvil. {act: \"look\", healer} the healer looks \
         the player's wounds over (rpg.wounds, rpg.treat's ask); {act: \"bind\", healer} the \
         bleeding bound; {act: \"close\", healer, scars?} every wound closed for the price; \
         {act: \"blow\", from, to} a blow between the player (\"player\") and someone, as a \
         DamageEvent is read; {act: \"close_fray\", id?} the fray over now; {act: \"complain\"} \
         the player's wound taken to the reeve; {act: \"tend\", id?} the one wounded closed by \
         the healer now; {act: \"hear\", id?} the court sits now; {act: \"out\", id?} sworn out \
         of danger now; {act: \"settle\"} what the court laid on the player paid; {act: \
         \"anvil\", smith} the smith looks over the player's gear; {act: \"mend\", smith, item?} \
         the worst (or `item`, or \"all\") mended; {act: \"at\", court?, healer?, hold?, \
         smithy?: [x, y, z]} the editor's yard; {act: \"quiet\", quiet}. Returns the book.",
        r#"{"act": "look", "healer": "Una Vell"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Wounds::default);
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
            let healer = if s("healer").is_empty() {
                healer_of(world)
            } else {
                s("healer")
            };
            let smith = if s("smith").is_empty() {
                defs(world)
                    .smiths
                    .first()
                    .map(|x| x.who.clone())
                    .unwrap_or_default()
            } else {
                s("smith")
            };
            let id_or_focus = |world: &mut World| {
                args.get("id")
                    .and_then(Json::as_u64)
                    .map(|i| i as u32)
                    .unwrap_or_else(|| {
                        let w = world.resource::<Wounds>();
                        w.frays.last().map_or(0, |f| f.id)
                    })
            };
            let out = match s("act").as_str() {
                "look" => res(look(world, &healer).map(|l| json!({"found": l}))),
                "bind" => res(bind(world, &healer).map(|p| json!({"paid": p}))),
                "close" => {
                    let scars = args.get("scars").and_then(Json::as_bool).unwrap_or(false);
                    res(close(world, &healer, scars).map(|p| json!({"paid": p})))
                }
                "blow" => res(blow(world, &s("from"), &s("to")).map(|id| json!({"id": id}))),
                "close_fray" => {
                    let id = id_or_focus(world);
                    close_fray(world, id);
                    json!({"ok": true, "id": id})
                }
                "complain" => res(complain(world).map(|h| json!({"court_h": h}))),
                "tend" => {
                    let id = id_or_focus(world);
                    tend(world, id);
                    json!({"ok": true})
                }
                "hear" => {
                    let id = id_or_focus(world);
                    hear(world, id, false);
                    json!({"ok": true})
                }
                "out" => {
                    let id = id_or_focus(world);
                    swear_out(world, id);
                    json!({"ok": true})
                }
                "settle" => res(settle(world).map(|p| json!({"paid": p}))),
                "anvil" => res(anvil_look(world, &smith).map(|l| json!({"anvil_look": l}))),
                "mend" => res(mend(world, &smith, &s("item")).map(|p| json!({"paid": p}))),
                "at" => {
                    let mut p = world.get_resource_or_insert_with(WoundsPlaces::default);
                    if let Some(c) = point(args.get("court")) {
                        p.court = Some(c);
                    }
                    if let Some(h) = point(args.get("healer")) {
                        p.healer = Some(h);
                    }
                    if let Some(h) = point(args.get("hold")) {
                        p.hold = Some(h);
                    }
                    if let Some(h) = point(args.get("smithy")) {
                        p.smithy = Some(h);
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Wounds>().quiet = q;
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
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

    fn hurt(zone: &str, state: &str, how: &str, wound: f64) -> Hurt {
        Hurt {
            zone: zone.into(),
            state: state.into(),
            how: how.into(),
            wound,
            ..Default::default()
        }
    }

    #[test]
    fn the_bot_the_leechs_fee_and_the_days_are_priced_by_the_wound() {
        // Æthelberht: the belly dearer than a bone; a crippled part three times, a lost one ten.
        assert_eq!(bot_for("belly", "injured"), 6);
        assert_eq!(bot_for("left knee", "crippled"), 9);
        assert_eq!(bot_for("right hand", "severed"), 30);
        assert_eq!(bot_for("left shin", "scratch"), 0);
        let hs = vec![
            hurt("right forearm", "injured", "cut", 0.35),
            hurt("left knee", "crippled", "blow", 0.55),
        ];
        assert_eq!(bot_of(&hs), 2 + 9);
        assert_eq!(leech_for(&hs), 90);
        assert_eq!(days_for(&hs), 3);
        assert_eq!(leech_for(&[hurt("head", "scratch", "blow", 0.02)]), 10);
        assert_eq!(leech_for(&[]), 0);
        assert!(hs[0].blood() && !hs[1].blood());
        assert_eq!(
            hurts_words(&hs, "your"),
            "A smashed left knee and a cut in your right forearm"
        );
        assert_eq!(
            sworn_words("Ewan Dray", &hs[..1]),
            "Ewan Dray has a cut in the right forearm"
        );
        assert_eq!(next_noon(9.0, 3.0), 12.0);
        assert_eq!(next_noon(10.0, 3.0), 36.0);
        assert_eq!(healer_hour(10.0), 11.0);
        assert_eq!(healer_hour(19.5), 31.0);
        assert_eq!(healer_hour(2.0), 7.0);
    }
}
