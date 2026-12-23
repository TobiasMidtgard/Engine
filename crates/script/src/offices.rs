//! Titles the Valley gives: the tithing and the ale-taster (Round 66, research §72).
//!
//! * **Sworn into a tithing.** From the Laws of Henry I every man over twelve was in a
//!   tithing, ten or so households under a chief pledge who answered for each other, and the
//!   view of frankpledge (the leet) asked first whether all of twelve and over were in one.
//!   On the view-of-arms day, after the noon court, the reeve holds the view of frankpledge at
//!   the cross ([`LeetDef`]): each chief pledge answers for their tithing (a fault amerced),
//!   and a player received into the Valley (strangers.rs) but in no tithing is brought by
//!   their host's chief pledge, swears, and pays the tithing penny. Then the Valley calls them
//!   "of the Valley". Absent, the reeve says the tithing failed to bring them, and the next
//!   view tries again. Someone born here has been in a tithing since they were twelve.
//! * **Chosen ale-taster.** Ale conners were chosen at the leet for the year and sworn to
//!   taste each brew before it was sold; nobody wanted an office, so men paid not to serve
//!   (Horstead's 2s 8d) and were amerced for refusing. At the same view, once in a tithing,
//!   the homage names the player ale-taster with [`OfficesDefs::with`] ("newcomers get the
//!   jobs nobody wants"): serve, pay [`OfficesDefs::excuse`] to be excused, or refuse and be
//!   amerced [`OfficesDefs::refuse`]. Silence is serving. The office runs to the next view;
//!   one served clean, the homage asks again, and the player may stand down.
//! * **The tasting.** The brewers ([`BrewerDef`]: Wenna Kell, Maddy Croft, Gerda Lowe) brew
//!   on their days, put the ale-stake out and cry for the taster when the player comes near.
//!   The player tastes (good, thin or sour, the quart sealed or not: a fixed roll per brew),
//!   sets the price (full, half, not to be sold), and notes the faults for the court or lets
//!   them go. A brewer who bribes offers a gallon to pass thin ale; a defiant one has sold
//!   before the taster came, and says so (Gillian Pykard of Wakefield, 1275). A brew nobody
//!   tasted in [`OfficesDefs::wait_h`] is sold anyway: the taster's neglect.
//! * **The next view.** The taster's presentments are read and the brewers amerced (sold
//!   before tasting, a quart not sealed: Earls Colne, 1406); a fault the taster let go, or thin
//!   ale passed at full price, may be told by the drinkers (amerced for concealing), a gallon
//!   taken found out; brews left untasted are neglect. Amerced twice in a view, or bribed, and
//!   the reeve discharges the taster.
//! * **What others bring** (Round 67, [`present`]). After the oath the view hears what the
//!   watch and the neighbours present ([`Presentment`]): the night-walkers the watch met after
//!   the curfew bell, an eavesdropper under a householder's eaves, a taverner who kept
//!   drinkers past the bell ([`crate::curfew`]). The player's fines are paid there or owed.
//!
//! Styles: "of the Valley", "ale-taster" ([`style`]); folk greet the taster by the office
//! (arms.rs's notices). The places files' `offices` {reeve, with, instead, penny, excuse,
//! refuse, conceal, neglect, early, measure, out_after, wait_h, view {every_days, offset,
//! hour}, tithings [{pledge, of, hosts, fault}], brewers [{who, at, every_days, offset, hour,
//! good, thin, sealed, bribes, defiant}]}. Lines in `offices.yarn` (STAND-IN). Facts:
//! `tithing`, `tithing_due`, `tithing_absent`, `offices_style`, `ale_taster`, `office_answer`,
//! `office_discharged`, `ale_up`, `ale_tasted`, `ale_verdict`, `ale_untasted`, `leet_done`.
//! Save key "offices".

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::{Say, cap};
use crate::case::{PLAYER, flat, has_api, name_of, place_holding, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, errand, hour_of, pay, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const OFFICES_FILE: &str = "dialogue/shared/offices";
/// The view of frankpledge sits after the noon court on its day.
pub const LEET_HOUR: f64 = 13.0;
/// The tithings come for this long before the reeve calls them (game hours, real s).
pub const GATHER_H: f64 = 0.4;
pub const GATHER_S: f64 = 30.0;
/// How long the view waits for a player due to swear (game hours from its call).
pub const ABSENT_H: f64 = 1.5;
/// At the view: the player within this of the court (m).
pub const AT_COURT_M: f64 = 12.0;
/// The view waits this long for the player's answer to the homage (real s, game hours).
pub const ANSWER_S: f64 = 45.0;
pub const ANSWER_H: f64 = 0.75;
/// Unanswered this long after being chosen, the player serves.
pub const ANSWER_DAY_H: f64 = 24.0;
/// The tithing penny, the fee to be excused office, the fine for refusing it (chits).
pub const PENNY: u64 = 1;
pub const EXCUSE: u64 = 6;
pub const REFUSE: u64 = 12;
/// Amercements: a fault concealed by the taster, a brew left untasted, a brewer who sold
/// before tasting (twice over the second time), a quart not sealed.
pub const CONCEAL: u64 = 2;
pub const NEGLECT: u64 = 1;
pub const EARLY: u64 = 2;
pub const MEASURE: u64 = 1;
/// Amercements at one view that see the taster discharged.
pub const OUT_AFTER: u32 = 2;
/// A brewer waits this long for the taster, then sells (game hours).
pub const WAIT_H: f64 = 6.0;
/// The brewer cries for the taster when the player is within this (m), and again this long
/// after the ale went up (game hours).
pub const CRY_M: f64 = 18.0;
pub const AGAIN_H: f64 = 2.0;
/// The chances drinkers tell a fault the taster let pass, and that a gallon taken comes out.
pub const FOUND_P: f64 = 0.5;
pub const BRIBE_FOUND_P: f64 = 0.7;
/// A defiant brewer sells before the taster comes this often.
pub const EARLY_P: f64 = 0.75;
/// Ale given for passing thin ale (bottles: a gallon).
pub const GALLON: u64 = 2;
/// Views a player excused, refused or standing down is passed over for; discharged, longer.
pub const REST_VIEWS: i64 = 1;
pub const OUT_VIEWS: i64 = 3;
/// Seconds between two lines said over heads.
pub const SAY_S: f64 = 2.6;
pub const ALE_TASTER: &str = "ale_taster";
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A tithing: its chief pledge, where its households are, the hosts whose guests join it,
/// and its fault at the view if it has one ("Tobb Lowe not come").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TithingDef {
    pub pledge: String,
    pub of: String,
    pub hosts: Vec<String>,
    pub fault: String,
}

/// Someone who brews for sale.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrewerDef {
    pub who: String,
    /// Where they sell (a place id).
    pub at: String,
    /// Brew days are those where `day % every_days == offset`, from `hour`.
    pub every_days: i64,
    pub offset: i64,
    pub hour: f64,
    /// The chances of a good brew and of a thin one (the rest is sour), and of a sealed quart.
    pub good: f64,
    pub thin: f64,
    pub sealed: f64,
    /// They offer the taster a gallon to pass thin ale.
    pub bribes: bool,
    /// They sell before the taster comes, and say so.
    pub defiant: bool,
}

impl BrewerDef {
    fn every(&self) -> i64 {
        if self.every_days > 0 {
            self.every_days
        } else {
            3
        }
    }

    fn hour(&self) -> f64 {
        if self.hour > 0.0 { self.hour } else { 9.0 }
    }

    pub fn brews_on(&self, day: i64) -> bool {
        day.rem_euclid(self.every()) == self.offset.rem_euclid(self.every())
    }

    fn odds(&self) -> (f64, f64, f64) {
        let good = if self.good > 0.0 { self.good } else { 0.55 };
        let thin = if self.thin > 0.0 { self.thin } else { 0.3 };
        let sealed = if self.sealed > 0.0 { self.sealed } else { 0.75 };
        (good, thin, sealed)
    }
}

/// When the view of frankpledge sits (none given: the view of arms' days).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeetDef {
    pub every_days: i64,
    pub offset: i64,
    pub hour: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OfficesDefs {
    pub reeve: String,
    /// The other ale-taster, chosen with the player.
    pub with: String,
    /// Who serves when the player won't.
    pub instead: String,
    pub penny: u64,
    pub excuse: u64,
    pub refuse: u64,
    pub conceal: u64,
    pub neglect: u64,
    pub early: u64,
    pub measure: u64,
    pub out_after: u32,
    pub wait_h: f64,
    pub view: LeetDef,
    pub tithings: Vec<TithingDef>,
    pub brewers: Vec<BrewerDef>,
}

impl OfficesDefs {
    pub fn is_empty(&self) -> bool {
        self.tithings.is_empty() && self.brewers.is_empty()
    }

    pub fn extend(&mut self, o: OfficesDefs) {
        for (mine, theirs) in [
            (&mut self.reeve, o.reeve),
            (&mut self.with, o.with),
            (&mut self.instead, o.instead),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.penny, o.penny),
            (&mut self.excuse, o.excuse),
            (&mut self.refuse, o.refuse),
            (&mut self.conceal, o.conceal),
            (&mut self.neglect, o.neglect),
            (&mut self.early, o.early),
            (&mut self.measure, o.measure),
        ] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
        if o.out_after > 0 {
            self.out_after = o.out_after;
        }
        if o.wait_h > 0.0 {
            self.wait_h = o.wait_h;
        }
        if o.view.every_days > 0 {
            self.view.every_days = o.view.every_days;
            self.view.offset = o.view.offset;
        }
        if o.view.hour > 0.0 {
            self.view.hour = o.view.hour;
        }
        self.tithings.extend(o.tithings);
        self.brewers.extend(o.brewers);
    }

    fn or(v: u64, d: u64) -> u64 {
        if v > 0 { v } else { d }
    }

    pub fn penny(&self) -> u64 {
        Self::or(self.penny, PENNY)
    }
    pub fn excuse(&self) -> u64 {
        Self::or(self.excuse, EXCUSE)
    }
    pub fn refuse(&self) -> u64 {
        Self::or(self.refuse, REFUSE)
    }
    pub fn conceal(&self) -> u64 {
        Self::or(self.conceal, CONCEAL)
    }
    pub fn neglect(&self) -> u64 {
        Self::or(self.neglect, NEGLECT)
    }
    pub fn early(&self) -> u64 {
        Self::or(self.early, EARLY)
    }
    pub fn measure(&self) -> u64 {
        Self::or(self.measure, MEASURE)
    }
    pub fn out_after(&self) -> u32 {
        if self.out_after > 0 {
            self.out_after
        } else {
            OUT_AFTER
        }
    }
    pub fn wait_h(&self) -> f64 {
        if self.wait_h > 0.0 {
            self.wait_h
        } else {
            WAIT_H
        }
    }
    pub fn leet_hour(&self) -> f64 {
        if self.view.hour > 0.0 {
            self.view.hour
        } else {
            LEET_HOUR
        }
    }

    pub fn brewer(&self, who: &str) -> Option<&BrewerDef> {
        self.brewers.iter().find(|b| b.who == who)
    }

    /// The tithing a guest of `host` joins: the one that lists the host or has them as its
    /// chief pledge, else the first.
    pub fn tithing_for(&self, host: &str) -> Option<&TithingDef> {
        self.tithings
            .iter()
            .find(|t| !host.is_empty() && (t.pledge == host || t.hosts.iter().any(|h| h == host)))
            .or_else(|| self.tithings.first())
    }
}

pub fn defs(world: &World) -> OfficesDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.offices.clone())
        .unwrap_or_default()
}

/// The reeve who holds the view: the offices' own, else the arms reeve's.
fn reeve(world: &World) -> String {
    let d = defs(world);
    if d.reeve.is_empty() {
        crate::arms::defs(world).reeve()
    } else {
        d.reeve
    }
}

// ------------------------------------------------------------------------------- the book

/// A brew put up for sale while the player is ale-taster.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brew {
    pub id: u32,
    pub who: String,
    pub at: String,
    pub day: i64,
    /// When the ale-stake went out (game hours).
    pub h: f64,
    /// "good", "thin" or "sour".
    pub quality: String,
    pub sealed: bool,
    /// Sold before the taster came.
    pub early: bool,
    pub tasted: bool,
    pub tasted_h: f64,
    /// The price the taster set: "full", "half", "none" ("" not yet).
    pub verdict: String,
    /// The taster took a gallon to pass it.
    pub bribed: bool,
    /// Faults ("early", "measure") the taster noted for the court, and let go.
    pub noted: Vec<String>,
    pub let_go: Vec<String>,
    /// Nobody tasted it, and it was sold anyway.
    pub untasted: bool,
    /// The brewer's cries for the taster (0, 1, 2).
    pub cried: u8,
    /// Gone before a view.
    pub accounted: bool,
}

impl Brew {
    pub fn open(&self) -> bool {
        !self.tasted && !self.untasted
    }

    /// Faults it has that a taster could see: sold early, the quart not sealed.
    pub fn faults(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.early {
            v.push("early");
        }
        if !self.sealed {
            v.push("measure");
        }
        v
    }

    /// Thin or sour ale let go at the full price.
    pub fn passed(&self) -> bool {
        self.verdict == "full" && self.quality != "good"
    }
}

/// A fault read at a view: whose, what, the fine, and whether they were amerced for it before.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presented {
    pub who: String,
    pub fault: String,
    pub fine: u64,
    pub still: bool,
}

/// A fault someone else brings to the next view (Round 67): the watch's night-walkers, a
/// householder's eavesdropper, a taverner who kept drinkers past the curfew bell
/// ([`crate::curfew`]). Read after the oath, before the taster's account.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presentment {
    /// One a night for each person and fault: a worse one the same night takes its place.
    pub key: String,
    /// Who presents it (the watchman, the householder).
    pub by: String,
    /// Whose fault ([`PLAYER`] for the player).
    pub who: String,
    /// "dark", "held", "evaded", "eaves", "kept"; "trove" (treasure concealed, necromancer.rs).
    pub kind: String,
    /// The words the view reads: "abroad after the bell without a light".
    pub fault: String,
    pub fine: u64,
    /// Amerced for the like at an earlier view: the fine doubled.
    pub still: bool,
    pub day: i64,
    pub h: f64,
    /// Read at a view: the player's fine paid there, or owed.
    pub paid: bool,
}

/// A view of frankpledge.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Leet {
    pub day: i64,
    pub h: f64,
    pub called_real: f64,
    pub gathered: bool,
    /// The player's oath: "" not yet, "sworn", "absent", "none" (nothing to swear).
    pub oath: String,
    pub accounted: bool,
    /// What others brought read (the watch, householders), and what it was.
    pub watched: bool,
    pub watch: Vec<Presentment>,
    /// The homage's choice: "" not yet, "you", "none".
    pub chose: String,
    pub chose_h: f64,
    pub chose_real: f64,
    /// The player was at the cross when chosen.
    pub chose_here: bool,
    pub presented: Vec<Presented>,
    pub concealed: Vec<Presented>,
    pub bribes: Vec<String>,
    pub neglect: u32,
    pub taster_fine: u64,
    pub discharged: bool,
    pub done: bool,
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Offices {
    /// In a tithing: since when, how ("born", "oath"), under whom.
    pub sworn: bool,
    pub sworn_day: i64,
    pub how: String,
    pub pledge: String,
    pub tithing_of: String,
    /// The player was told to come to the view to be sworn.
    pub due_told: bool,
    /// The office held ("ale_taster" or ""), since which view, how many served clean.
    pub office: String,
    pub term_day: i64,
    pub terms: u32,
    /// The answer to the homage ("" not yet, "serve", ...), when chosen, and whether again.
    pub answer: String,
    pub chosen_h: f64,
    pub again: bool,
    /// Not chosen on or before this day (excused, refused, stood down, discharged).
    pub rest_until: i64,
    pub discharged: u32,
    /// Brewers amerced for selling before tasting.
    pub early_before: Vec<String>,
    pub brews: Vec<Brew>,
    pub leets: Vec<Leet>,
    /// What the player owes the court (the penny, a refusal, a taster's fines unpaid).
    pub owed: u64,
    /// Faults waiting for the next view (the watch's, householders').
    pub presents: Vec<Presentment>,
    pub next_id: u32,
    pub notes: Vec<String>,
    /// The line being said speaks of this.
    pub ctx: Json,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    /// No view, brews or cries by themselves (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Default for Offices {
    fn default() -> Self {
        Offices {
            sworn: false,
            sworn_day: -1,
            how: String::new(),
            pledge: String::new(),
            tithing_of: String::new(),
            due_told: false,
            office: String::new(),
            term_day: -1,
            terms: 0,
            answer: String::new(),
            chosen_h: 0.0,
            again: false,
            rest_until: -1,
            discharged: 0,
            early_before: Vec::new(),
            brews: Vec::new(),
            leets: Vec::new(),
            owed: 0,
            presents: Vec::new(),
            next_id: 1,
            notes: Vec::new(),
            ctx: Json::Null,
            queue: Vec::new(),
            next_say: 0.0,
            quiet: false,
            version: 0,
        }
    }
}

impl Offices {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn taster(&self) -> bool {
        self.office == ALE_TASTER
    }

    /// Chosen and not yet answered.
    pub fn pending(&self) -> bool {
        self.taster() && self.answer.is_empty()
    }

    /// Serving as ale-taster: the office taken (or held from last year while the homage asks
    /// again).
    pub fn serving(&self) -> bool {
        self.taster() && (!self.pending() || self.again)
    }

    pub fn leet(&self) -> Option<&Leet> {
        self.leets.last()
    }

    fn leet_mut(&mut self) -> Option<&mut Leet> {
        self.leets.last_mut()
    }

    /// The brewer's brew waiting for the taster.
    pub fn open_brew(&self, who: &str) -> Option<&Brew> {
        self.brews.iter().rev().find(|b| b.who == who && b.open())
    }

    /// The brewer's brew tasted, the price not yet set (or the latest tasted).
    pub fn tasted_brew(&self, who: &str) -> Option<&Brew> {
        self.brews.iter().rev().find(|b| b.who == who && b.tasted)
    }

    fn tasted_brew_mut(&mut self, who: &str) -> Option<&mut Brew> {
        self.brews
            .iter_mut()
            .rev()
            .find(|b| b.who == who && b.tasted)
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
    let mut s = world.resource_mut::<Offices>();
    for x in says {
        if !x.owner.is_empty() {
            s.queue.push(x);
        }
    }
    s.next_say = s.next_say.max(real);
    s.version += 1;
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
        let s = world.resource::<Offices>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Offices>();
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
            json!({"path": OFFICES_FILE, "node": next.node, "owner": next.owner}),
        );
    }
    if next.node.starts_with("LeetSworn") {
        let pledge = next.ctx["who"].as_str().unwrap_or_default().to_string();
        sworn_said(world, &pledge);
    }
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn at_court(world: &mut World) -> bool {
    match (me_at(world), crate::arms::court_at(world)) {
        (Some(p), Some(c)) => flat(p, c) <= AT_COURT_M,
        _ => false,
    }
}

fn day_word(day: i64) -> String {
    day.to_string()
}

/// The seeded draw for something about a brew (the same brew rolls the same).
fn brew_roll(who: &str, day: i64, what: &str) -> f64 {
    crate::rumour::roll(&[who, &day_word(day), what], 1)
}

/// The words for a fault at the view.
pub fn fault_words(fault: &str) -> &'static str {
    match fault {
        "early" => "sold their ale before the tasters came",
        "measure" => "sold by a quart not sealed",
        "thin" => "sold thin ale at the full price",
        "sour" => "sold ale gone sour",
        _ => "broke the assize",
    }
}

fn price_words(price: &str) -> &'static str {
    match price {
        "full" => "the full price",
        "half" => "half the price",
        "none" => "not to be sold",
        _ => "",
    }
}

/// The player's office in words ("ale-taster", or "").
pub fn office_words(world: &World) -> String {
    if crate::constable::holds(world) {
        return "constable".into();
    }
    match world.get_resource::<Offices>() {
        Some(s) if s.serving() => "ale-taster".into(),
        _ => String::new(),
    }
}

/// What the Valley calls the player: "ale-taster of the Valley", "of the Valley", or "".
pub fn style(world: &World) -> String {
    if crate::constable::holds(world) {
        return "constable of the Valley".into();
    }
    let Some(s) = world.get_resource::<Offices>() else {
        return String::new();
    };
    match (s.serving(), s.sworn) {
        (true, _) => "ale-taster of the Valley".into(),
        (false, true) => "of the Valley".into(),
        _ => String::new(),
    }
}

pub(crate) fn style_fact(world: &mut World) {
    let st = style(world);
    set_fact(world, "offices_style", json!(st));
    let t = world.resource::<Offices>().serving();
    set_fact(world, "ale_taster", json!(if t { 1 } else { 0 }));
}

/// Whether the player is settled enough to swear: received into the Valley (strangers.rs),
/// and their host. Born here: `Some("")` with `born`.
fn settled(world: &World) -> Option<(bool, String)> {
    let s = world.get_resource::<crate::stranger::Strangers>()?;
    if !s.decided {
        return None;
    }
    if !s.stranger {
        return Some((true, String::new()));
    }
    s.received.then(|| (false, s.host.clone()))
}

// ------------------------------------------------------------------------------- the tithing

fn swear(world: &mut World, t: &TithingDef, how: &str) {
    let day = day_of(game_hours(world));
    {
        let mut s = world.resource_mut::<Offices>();
        s.sworn = true;
        s.sworn_day = day;
        s.how = how.into();
        s.pledge = t.pledge.clone();
        s.tithing_of = t.of.clone();
        if how == "born" {
            s.note(format!("in {}'s tithing since you were twelve", t.pledge));
        } else {
            s.note(format!("sworn into {}'s tithing at the view", t.pledge));
        }
    }
    set_fact(world, "tithing", json!(t.pledge));
    set_fact(world, "tithing_due", json!(""));
    style_fact(world);
}

/// The reeve has said "Sworn" (or a save came between the oath and his word): the player is
/// in `pledge`'s tithing from now, and the quest told.
fn sworn_said(world: &mut World, pledge: &str) {
    if world.resource::<Offices>().sworn {
        return;
    }
    let d = defs(world);
    let Some(t) = d.tithings.iter().find(|t| t.pledge == pledge).cloned() else {
        return;
    };
    swear(world, &t, "oath");
    quest_event(
        world,
        "tithing_sworn",
        &t.pledge,
        json!({"pledge": t.pledge, "of": t.of}),
    );
}

/// The oath taken and "Sworn" never said (the queue lost to a save): sworn now.
fn sworn_mend(world: &mut World) {
    let s = world.resource::<Offices>();
    let taken = s.leets.iter().any(|l| l.oath == "sworn");
    if s.sworn || !taken || s.queue.iter().any(|q| q.node.starts_with("LeetSworn")) {
        return;
    }
    if let Some((_, host)) = settled(world) {
        let pledge = defs(world).tithing_for(&host).map(|t| t.pledge.clone());
        if let Some(p) = pledge {
            sworn_said(world, &p);
        }
    }
}

fn settle_step(world: &mut World) {
    sworn_mend(world);
    if world.resource::<Offices>().sworn {
        return;
    }
    let Some((born, host)) = settled(world) else {
        return;
    };
    let d = defs(world);
    let Some(t) = d.tithing_for(&host).cloned() else {
        return;
    };
    if born {
        swear(world, &t, "born");
        return;
    }
    if world.resource::<Offices>().due_told {
        return;
    }
    let when = next_leet_words(world);
    {
        let mut s = world.resource_mut::<Offices>();
        s.due_told = true;
        s.note(format!(
            "received: to be sworn into {}'s tithing at the view, {when}",
            t.pledge
        ));
    }
    set_fact(world, "tithing_due", json!(t.pledge));
    quest_event(
        world,
        "tithing_due",
        &t.pledge,
        json!({"pledge": t.pledge, "of": t.of, "when": when}),
    );
}

// ------------------------------------------------------------------------------- the view

/// Whether the view of frankpledge sits on `day`.
pub fn leet_day(world: &World, day: i64) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    if d.view.every_days > 0 {
        return day.rem_euclid(d.view.every_days) == d.view.offset.rem_euclid(d.view.every_days);
    }
    crate::arms::view_day(world, day)
}

fn next_leet_day(world: &World) -> i64 {
    let today = day_of(game_hours(world));
    let d = defs(world);
    // Today's view counts till it's over (or the hours it may be called in are past).
    let over = world
        .get_resource::<Offices>()
        .and_then(|s| s.leet())
        .is_some_and(|l| l.day == today && l.done);
    let start = if hour_of(game_hours(world)) < d.leet_hour() + 3.0 && !over {
        today
    } else {
        today + 1
    };
    (start..start + 400)
        .find(|&x| leet_day(world, x))
        .unwrap_or(start)
}

fn next_leet_words(world: &World) -> String {
    let now = game_hours(world);
    crate::wounds::day_words(next_leet_day(world) as f64 * 24.0 + 1.0, now)
}

/// What the reeve calls the player: their name if the Valley knows it, the newcomer once
/// received or sworn, else the stranger.
pub(crate) fn you(world: &mut World) -> String {
    let words = crate::arms::you_words(world);
    let known = world.resource::<Offices>().sworn || settled(world).is_some();
    if words == "the stranger" && known {
        "the newcomer".into()
    } else {
        words
    }
}

/// The view begins: the reeve calls the tithings to the cross.
pub fn call_leet(world: &mut World) -> Result<i64, String> {
    let d = defs(world);
    let now = game_hours(world);
    let day = day_of(now);
    if world
        .resource::<Offices>()
        .leet()
        .is_some_and(|l| l.day == day)
    {
        return Err("held today".into());
    }
    let reeve = reeve(world);
    let real = real_now(world);
    let answer_brewers: Vec<String> = {
        let s = world.resource::<Offices>();
        s.brews
            .iter()
            .filter(|b| !b.accounted && !b.noted.is_empty())
            .map(|b| b.who.clone())
            .collect()
    };
    {
        let mut s = world.resource_mut::<Offices>();
        s.leets.push(Leet {
            day,
            h: now,
            called_real: real,
            ..Default::default()
        });
        if s.leets.len() > 6 {
            s.leets.remove(0);
        }
        s.note("the view of frankpledge called at the cross".into());
    }
    if let Some(at) = crate::arms::court_at(world) {
        errand(world, &reeve, at, "leet", 1.6);
        for (i, t) in d.tithings.iter().enumerate() {
            errand(world, &t.pledge, at, "leet", 2.6 + (i % 3) as f64 * 0.9);
        }
        if !d.with.is_empty() {
            errand(world, &d.with, at, "leet", 3.1);
        }
        for b in &answer_brewers {
            errand(world, b, at, "leet", 3.6);
        }
    }
    set_fact(world, "leet_done", json!(0));
    queue(world, vec![say_with(&reeve, "LeetCalls", Json::Null)]);
    quest_event(world, "leet_called", &reeve, json!({"day": day}));
    Ok(day)
}

/// Each chief pledge answers for their tithing.
pub fn tithings(world: &mut World) {
    let d = defs(world);
    let reeve = reeve(world);
    let mut says = Vec::new();
    for t in &d.tithings {
        if !alive(world, &t.pledge) {
            continue;
        }
        let ctx = json!({"who": t.pledge, "of": t.of, "fault": t.fault, "fine": d.penny()});
        says.push(say_with(&reeve, "LeetCallTithing", ctx.clone()));
        if t.fault.is_empty() {
            says.push(say_with(&t.pledge, "LeetTithingAnswers", ctx.clone()));
        } else {
            says.push(say_with(&t.pledge, "LeetTithingFault", ctx.clone()));
            says.push(say_with(&reeve, "LeetTithingAmerced", ctx.clone()));
        }
    }
    {
        let mut s = world.resource_mut::<Offices>();
        if let Some(l) = s.leet_mut() {
            l.gathered = true;
        }
        s.version += 1;
    }
    queue(world, says);
}

/// The player sworn into their host's tithing (`here`), or the tithing faulted for not
/// bringing them.
pub fn oath(world: &mut World, here: bool) -> Result<String, String> {
    let s = world.resource::<Offices>();
    if s.sworn || s.leets.iter().any(|l| l.oath == "sworn") {
        return Err("sworn already".into());
    }
    let Some((_, host)) = settled(world) else {
        return Err("not received".into());
    };
    let d = defs(world);
    let Some(t) = d.tithing_for(&host).cloned() else {
        return Err("no tithing".into());
    };
    let reeve = reeve(world);
    let you = you(world);
    let ctx = json!({"who": t.pledge, "of": t.of, "you": you, "fine": d.penny()});
    let mut says = Vec::new();
    if !here {
        says.push(say_with(&reeve, "LeetNotBrought", ctx));
        {
            let mut s = world.resource_mut::<Offices>();
            if let Some(l) = s.leet_mut() {
                l.oath = "absent".into();
            }
            s.note(format!(
                "not at the view: {}'s tithing failed to bring you",
                t.pledge
            ));
        }
        let day = day_of(game_hours(world));
        set_fact(world, "tithing_absent", json!(day + 1));
        queue(world, says);
        return Ok("absent".into());
    }
    says.push(say_with(&t.pledge, "LeetBrings", ctx.clone()));
    says.push(say_with(&reeve, "LeetOath", ctx.clone()));
    let penny = d.penny();
    let paid = crate::arms::have(world) >= penny && pay(world, penny, &reeve).is_ok();
    if !paid {
        world.resource_mut::<Offices>().owed += penny;
    }
    says.push(say_with(
        &reeve,
        if paid { "LeetSworn" } else { "LeetSwornOwes" },
        ctx.clone(),
    ));
    // Sworn when the reeve says so (say_step).
    if let Some(l) = world.resource_mut::<Offices>().leet_mut() {
        l.oath = "sworn".into();
    }
    queue(world, says);
    Ok("sworn".into())
}

/// The taster's account: the presentments read, the brewers amerced; what the drinkers tell,
/// a gallon found out, brews left untasted; discharged when it comes to enough.
pub fn account(world: &mut World) {
    let d = defs(world);
    let reeve = reeve(world);
    let you = you(world);
    let day = day_of(game_hours(world));
    let with = if !d.with.is_empty() && alive(world, &d.with) {
        d.with.clone()
    } else {
        reeve.clone()
    };
    let (brews, early_before) = {
        let s = world.resource::<Offices>();
        let b: Vec<Brew> = s
            .brews
            .iter()
            .filter(|b| !b.accounted && (b.tasted || b.untasted))
            .cloned()
            .collect();
        (b, s.early_before.clone())
    };
    let mut presented: Vec<Presented> = Vec::new();
    let mut concealed: Vec<Presented> = Vec::new();
    let mut bribes: Vec<String> = Vec::new();
    for b in &brews {
        for f in &b.noted {
            let still = f == "early" && early_before.contains(&b.who);
            let fine = match f.as_str() {
                "early" => d.early() * if still { 2 } else { 1 },
                "measure" => d.measure(),
                _ => 1,
            };
            presented.push(Presented {
                who: b.who.clone(),
                fault: f.clone(),
                fine,
                still,
            });
        }
        for f in &b.let_go {
            if brew_roll(&b.who, b.day, &format!("{f}_told")) < FOUND_P {
                concealed.push(Presented {
                    who: b.who.clone(),
                    fault: f.clone(),
                    fine: d.conceal(),
                    still: false,
                });
            }
        }
        if b.passed() {
            if b.bribed {
                if brew_roll(&b.who, b.day, "gallon_told") < BRIBE_FOUND_P {
                    bribes.push(b.who.clone());
                }
            } else if brew_roll(&b.who, b.day, "passed_told") < FOUND_P {
                concealed.push(Presented {
                    who: b.who.clone(),
                    fault: b.quality.clone(),
                    fine: d.conceal(),
                    still: false,
                });
            }
        }
    }
    let neglect = brews.iter().filter(|b| b.untasted).count() as u32;
    let mut says = vec![say_with(&reeve, "LeetAskTaster", json!({"you": you}))];
    if presented.is_empty() {
        says.push(say_with(
            &reeve,
            "LeetNothingPresented",
            json!({"you": you}),
        ));
    }
    for p in &presented {
        let ctx = json!({"brewer": p.who, "fault": fault_words(&p.fault), "kind": p.fault,
                         "fine": p.fine, "still": p.still, "you": you});
        says.push(say_with(&reeve, "LeetPresent", ctx.clone()));
        let defiant = d.brewer(&p.who).is_some_and(|b| b.defiant) && p.fault == "early";
        says.push(say_with(
            &p.who,
            if defiant { "LeetDefies" } else { "LeetPleads" },
            ctx.clone(),
        ));
        says.push(say_with(&reeve, "LeetBrewerAmerced", ctx));
    }
    for c in &concealed {
        let ctx = json!({"brewer": c.who, "fault": fault_words(&c.fault), "fine": c.fine,
                         "you": you, "with": with});
        says.push(say_with(&with, "LeetTellsConcealed", ctx.clone()));
        says.push(say_with(&reeve, "LeetConcealed", ctx));
    }
    for b in &bribes {
        let ctx = json!({"brewer": b, "fine": d.conceal() * 2, "you": you, "with": with});
        says.push(say_with(&with, "LeetTellsGallon", ctx.clone()));
        says.push(say_with(&reeve, "LeetGallon", ctx));
    }
    let neglect_fine = neglect as u64 * d.neglect();
    if neglect > 0 {
        says.push(say_with(
            &reeve,
            "LeetNeglect",
            json!({"n": neglect, "fine": neglect_fine, "you": you}),
        ));
    }
    let taster_fine = concealed.iter().map(|c| c.fine).sum::<u64>()
        + bribes.len() as u64 * d.conceal() * 2
        + neglect_fine;
    let amercements = concealed.len() as u32 + u32::from(neglect > 0) + 2 * bribes.len() as u32;
    let out = !bribes.is_empty() || amercements >= d.out_after();
    if taster_fine == 0 {
        says.push(say_with(&reeve, "LeetTasterWell", json!({"you": you})));
    } else {
        let paid =
            crate::arms::have(world) >= taster_fine && pay(world, taster_fine, &reeve).is_ok();
        if !paid {
            world.resource_mut::<Offices>().owed += taster_fine;
        }
        says.push(say_with(
            &reeve,
            if paid {
                "LeetTasterPays"
            } else {
                "LeetTasterOwes"
            },
            json!({"fine": taster_fine, "you": you}),
        ));
    }
    if out {
        says.push(say_with(&reeve, "LeetDischarged", json!({"you": you})));
    }
    let every = leet_every(world);
    {
        let mut s = world.resource_mut::<Offices>();
        for p in &presented {
            if p.fault == "early" && !s.early_before.contains(&p.who) {
                s.early_before.push(p.who.clone());
            }
        }
        for b in s.brews.iter_mut() {
            if b.tasted || b.untasted {
                b.accounted = true;
            }
        }
        s.brews.retain(|b| !b.accounted || b.day >= day - 60);
        if out {
            s.office = String::new();
            s.answer = String::new();
            s.discharged += 1;
            s.rest_until = day + every * OUT_VIEWS;
            s.note("discharged of the ale-taster's office at the view".into());
        } else {
            s.terms += 1;
            s.note(format!(
                "your account as ale-taster: {} presented, {} told on you, {} untasted",
                presented.len(),
                concealed.len() + bribes.len(),
                neglect
            ));
        }
        if let Some(l) = s.leet_mut() {
            l.accounted = true;
            l.presented = presented.clone();
            l.concealed = concealed.clone();
            l.bribes = bribes.clone();
            l.neglect = neglect;
            l.taster_fine = taster_fine;
            l.discharged = out;
        }
    }
    queue(world, says);
    let place = me_at(world)
        .map(|p| place_holding(world, p))
        .unwrap_or_default();
    if out {
        set_fact(world, "office_discharged", json!(day + 1));
        let kind = if bribes.is_empty() {
            "office_discharged"
        } else {
            "taster_bribed"
        };
        crate::rumour::court_word(
            world,
            format!("{kind}_{day}"),
            kind,
            PLAYER,
            "the ale-taster's office",
            place,
            std::slice::from_ref(&with),
        );
    } else if taster_fine == 0 && !brews.is_empty() {
        crate::rumour::court_word(
            world,
            format!("taster_honest_{day}"),
            "taster_honest",
            PLAYER,
            "the ale-taster's office",
            place,
            std::slice::from_ref(&with),
        );
    }
    style_fact(world);
    quest_event(
        world,
        "taster_accounted",
        &reeve,
        json!({"presented": presented.len(), "concealed": concealed.len(),
               "bribes": bribes.len(), "neglect": neglect, "fine": taster_fine,
               "discharged": out}),
    );
}

/// A fault brought for the next view. A worse one with the same key (the same person, night
/// and kind of thing) replaces a lighter one; a lighter one is dropped. Whether it went in.
pub fn present(world: &mut World, p: Presentment) -> bool {
    world.get_resource_or_insert_with(Offices::default);
    let mut s = world.resource_mut::<Offices>();
    if let Some(i) = s.presents.iter().position(|x| x.key == p.key) {
        if s.presents[i].fine >= p.fine {
            return false;
        }
        s.presents.remove(i);
    }
    let whose = if p.who == PLAYER {
        "you".to_string()
    } else {
        p.who.clone()
    };
    s.note(format!(
        "{} will present {whose} at the next view: {}",
        if p.by.is_empty() { "the watch" } else { &p.by },
        p.fault
    ));
    s.presents.push(p);
    true
}

/// How many times a view has read one of these faults against `who`.
pub fn presented_before(world: &World, who: &str, kinds: &[&str]) -> usize {
    world.get_resource::<Offices>().map_or(0, |s| {
        s.leets
            .iter()
            .flat_map(|l| l.watch.iter())
            .filter(|p| p.who == who && kinds.contains(&p.kind.as_str()))
            .count()
    })
}

/// The view hears what the watch and the neighbours bring: each presents, the one presented
/// answers (a taverner pleads; the player's fine is paid or owed), the reeve amerces.
fn watch_presents(world: &mut World) {
    let reeve = reeve(world);
    let you = you(world);
    let waiting = std::mem::take(&mut world.resource_mut::<Offices>().presents);
    let mut says = Vec::new();
    let mut read = Vec::new();
    let mut mine = 0u32;
    for mut p in waiting {
        let me = p.who == PLAYER;
        let who = if me { you.clone() } else { p.who.clone() };
        let ctx = json!({"by": p.by, "who": who, "fault": p.fault, "kind": p.kind,
                         "fine": p.fine, "still": p.still, "you": you});
        let by = if p.by.is_empty() {
            reeve.clone()
        } else {
            p.by.clone()
        };
        let node = match p.kind.as_str() {
            "eaves" => "LeetNeighbourPresents",
            // Treasure concealed (Round 68, necromancer.rs).
            "trove" => "LeetTrovePresents",
            _ => "LeetWatchPresents",
        };
        says.push(say_with(&by, node, ctx.clone()));
        if me {
            mine += 1;
            p.paid = crate::arms::have(world) >= p.fine && pay(world, p.fine, &reeve).is_ok();
            if !p.paid {
                world.resource_mut::<Offices>().owed += p.fine;
            }
            says.push(say_with(
                &reeve,
                match (p.kind == "trove", p.paid) {
                    (true, true) => "LeetTrovePays",
                    (true, false) => "LeetTroveOwes",
                    (false, true) => "LeetNightPays",
                    (false, false) => "LeetNightOwes",
                },
                ctx,
            ));
        } else {
            says.push(say_with(&p.who, "LeetKeptPleads", ctx.clone()));
            says.push(say_with(&reeve, "LeetAmerced", ctx));
        }
        read.push(p);
    }
    {
        let mut s = world.resource_mut::<Offices>();
        if !read.is_empty() {
            let n = read.len();
            s.note(format!(
                "the view heard {n} presented by the watch and the neighbours"
            ));
        }
        if let Some(l) = s.leet_mut() {
            l.watched = true;
            l.watch = read.clone();
        }
    }
    queue(world, says);
    if mine > 0 {
        let nights = read
            .iter()
            .filter(|p| p.who == PLAYER && p.kind != "trove")
            .count() as u64;
        let before = world
            .get_resource::<crate::story::StoryFacts>()
            .and_then(|f| f.values.get("night_amerced").and_then(Json::as_u64))
            .unwrap_or(0);
        if nights > 0 {
            set_fact(world, "night_amerced", json!(before + nights));
        }
        for p in read.iter().filter(|p| p.who == PLAYER) {
            let fact = match p.kind.as_str() {
                "eaves" => "eaves_amerced",
                "trove" => "trove_amerced",
                _ => "walk_amerced",
            };
            let n = world
                .get_resource::<crate::story::StoryFacts>()
                .and_then(|f| f.values.get(fact).and_then(Json::as_u64))
                .unwrap_or(0);
            set_fact(world, fact, json!(n + 1));
            quest_event(
                world,
                if p.kind == "trove" {
                    "trove_amerced"
                } else {
                    "night_amerced"
                },
                &p.by,
                json!({"kind": p.kind, "fault": p.fault, "fine": p.fine}),
            );
        }
    }
}

fn leet_every(world: &World) -> i64 {
    let d = defs(world);
    if d.view.every_days > 0 {
        d.view.every_days
    } else {
        crate::arms::defs(world).view_every()
    }
}

/// The homage names the player ale-taster (again, if they served the last term clean).
pub fn choose(world: &mut World) -> Result<bool, String> {
    let d = defs(world);
    let now = game_hours(world);
    let day = day_of(now);
    let s = world.resource::<Offices>().clone();
    if !s.sworn {
        return Err("not in a tithing".into());
    }
    if s.rest_until >= day {
        return Err("passed over this time".into());
    }
    if s.taster() && s.term_day == day {
        return Err("chosen today".into());
    }
    let again = s.taster();
    let reeve = reeve(world);
    let you = you(world);
    let here = at_court(world);
    let ctx = json!({"you": you, "with": d.with, "fee": d.excuse(), "fine": d.refuse(),
                     "again": again});
    let node = match (again, here) {
        (true, _) => "LeetChosenAgain",
        (false, true) => "LeetChooses",
        (false, false) => "LeetChosenAbsent",
    };
    let real = real_now(world);
    {
        let mut s = world.resource_mut::<Offices>();
        s.office = ALE_TASTER.into();
        s.term_day = day;
        s.answer = String::new();
        s.chosen_h = now;
        s.again = again;
        s.note(if again {
            "the homage named you ale-taster again".into()
        } else {
            format!("the homage named you ale-taster, with {}", d.with)
        });
        if let Some(l) = s.leet_mut() {
            l.chose = "you".into();
            l.chose_h = now;
            l.chose_real = real;
            l.chose_here = here;
        }
    }
    queue(world, vec![say_with(&reeve, node, ctx)]);
    set_fact(world, "office_answer", json!(""));
    style_fact(world);
    quest_event(
        world,
        "office_chosen",
        &reeve,
        json!({"again": again, "with": d.with}),
    );
    Ok(again)
}

/// The player answers the homage: "serve", "excuse" (pays to be excused), "refuse" (amerced),
/// "stand_down" (once a term is served). `by`: "court" (the reeve answers over heads), "talk"
/// (in a conversation, which says its own lines), "silence" (a day gone by unanswered).
pub fn answer(world: &mut World, how: &str, by: &str) -> Result<String, String> {
    let silent = by == "silence";
    let d = defs(world);
    let s = world.resource::<Offices>().clone();
    if !s.pending() {
        return Err("There's nothing to answer.".into());
    }
    let reeve = reeve(world);
    let you = you(world);
    let day = day_of(game_hours(world));
    let every = leet_every(world);
    let instead = if d.instead.is_empty() {
        "another".to_string()
    } else {
        d.instead.clone()
    };
    let ctx = json!({"you": you, "with": d.with, "fee": d.excuse(), "fine": d.refuse(),
                     "instead": instead});
    let node = match how {
        "serve" => "LeetServes",
        "excuse" => {
            let fee = d.excuse();
            if crate::arms::have(world) < fee {
                return Err(format!(
                    "{fee} chits to be excused, and you haven't got it."
                ));
            }
            pay(world, fee, &reeve)?;
            "LeetExcused"
        }
        "refuse" => {
            world.resource_mut::<Offices>().owed += d.refuse();
            "LeetRefused"
        }
        "stand_down" => {
            if !s.again {
                return Err("You've not served your term yet.".into());
            }
            "LeetStandsDown"
        }
        other => return Err(format!("no answer '{other}'")),
    };
    {
        let mut st = world.resource_mut::<Offices>();
        st.answer = how.into();
        if how != "serve" {
            st.office = String::new();
            st.rest_until = day + every * REST_VIEWS;
        }
        st.note(match how {
            "serve" if silent => "you said nothing, and so you serve as ale-taster".into(),
            "serve" => "you took the ale-taster's office".into(),
            "excuse" => format!("excused the office for {} chits", d.excuse()),
            "refuse" => format!("refused the office: in mercy, {} chits", d.refuse()),
            _ => "stood down from the ale-taster's office".into(),
        });
    }
    if by == "court" {
        queue(world, vec![say_with(&reeve, node, ctx)]);
    }
    if how == "refuse" {
        let place = me_at(world)
            .map(|p| place_holding(world, p))
            .unwrap_or_default();
        crate::rumour::court_word(
            world,
            format!("office_refused_{day}"),
            "office_refused",
            PLAYER,
            "the ale-taster's office",
            place,
            std::slice::from_ref(&reeve),
        );
    }
    set_fact(world, "office_answer", json!(how));
    style_fact(world);
    quest_event(world, "office_answered", &reeve, json!({"how": how}));
    Ok(how.into())
}

/// The view over: everyone home.
pub fn end_leet(world: &mut World) {
    let d = defs(world);
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Offices>();
        let Some(l) = s.leet_mut() else {
            return;
        };
        if l.done {
            return;
        }
        l.done = true;
        s.version += 1;
    }
    queue(world, vec![say_with(&reeve, "LeetDone", Json::Null)]);
    dismiss(world, &reeve);
    for t in &d.tithings {
        dismiss(world, &t.pledge);
    }
    if !d.with.is_empty() {
        dismiss(world, &d.with);
    }
    for b in &d.brewers {
        dismiss(world, &b.who);
    }
    let day = day_of(game_hours(world));
    set_fact(world, "leet_done", json!(day + 1));
    quest_event(world, "leet_done", &reeve, json!({"day": day}));
}

/// The other courts of the day have had their say (the view of arms, a reception).
fn others_quiet(world: &World, day: i64) -> bool {
    let arms_busy = world
        .get_resource::<crate::arms::Arms>()
        .is_some_and(|a| !a.queue.is_empty() || a.view().is_some_and(|v| v.day == day && !v.done));
    let strangers_busy = world
        .get_resource::<crate::stranger::Strangers>()
        .is_some_and(|s| !s.queue.is_empty());
    !arms_busy && !strangers_busy
}

fn leet_step(world: &mut World) {
    let now = game_hours(world);
    let day = day_of(now);
    let d = defs(world);
    let l = world.resource::<Offices>().leet().cloned();
    // A view still open from an earlier day (the player talking at the reeve past midnight):
    // closed now.
    if l.as_ref().is_some_and(|l| l.day < day && !l.done) {
        end_leet(world);
        return;
    }
    let today = l.filter(|l| l.day == day);
    let Some(l) = today else {
        if leet_day(world, day)
            && hour_of(now) >= d.leet_hour()
            && hour_of(now) < d.leet_hour() + 3.0
            && others_quiet(world, day)
        {
            let _ = call_leet(world);
        }
        return;
    };
    if l.done || !world.resource::<Offices>().queue.is_empty() {
        return;
    }
    let real = real_now(world);
    if !l.gathered {
        if now - l.h >= GATHER_H || real - l.called_real >= GATHER_S {
            tithings(world);
        }
        return;
    }
    if l.oath.is_empty() {
        let due =
            !world.resource::<Offices>().sworn && settled(world).is_some_and(|(born, _)| !born);
        if !due {
            if let Some(l) = world.resource_mut::<Offices>().leet_mut() {
                l.oath = "none".into();
            }
            return;
        }
        if at_court(world) {
            let _ = oath(world, true);
        } else if now - l.h >= ABSENT_H {
            let _ = oath(world, false);
        }
        return;
    }
    if !l.watched {
        watch_presents(world);
        return;
    }
    if !l.accounted {
        let s = world.resource::<Offices>();
        let held = s.taster() && s.term_day >= 0 && s.term_day < day;
        if held {
            account(world);
        } else if let Some(l) = world.resource_mut::<Offices>().leet_mut() {
            l.accounted = true;
        }
        return;
    }
    if l.chose.is_empty() {
        // The homage has the constable's staff for the player (constable.rs): no taster's
        // choosing for them this time, and a taster's term served ends here.
        if crate::constable::takes_staff(world, day) {
            {
                let mut s = world.resource_mut::<Offices>();
                if s.taster() && s.term_day < day {
                    s.office = String::new();
                    s.answer = String::new();
                    s.note("your term as ale-taster ended".into());
                }
                if let Some(l) = s.leet_mut() {
                    l.chose = "constable".into();
                }
            }
            style_fact(world);
            return;
        }
        if choose(world).is_err() {
            let out = {
                let s = world.resource::<Offices>();
                s.taster() && s.term_day < day
            };
            // A term served and not chosen again (passed over): the office ends.
            if out {
                let mut s = world.resource_mut::<Offices>();
                s.office = String::new();
                s.note("your term as ale-taster ended".into());
            }
            if let Some(l) = world.resource_mut::<Offices>().leet_mut() {
                l.chose = "none".into();
            }
            style_fact(world);
        }
        return;
    }
    if l.chose == "you" && l.chose_here && world.resource::<Offices>().pending() {
        let waited = real - l.chose_real >= ANSWER_S || now - l.chose_h >= ANSWER_H;
        if !waited {
            return;
        }
    }
    // The reeve lets the player finish a word with them (their answer, say) before closing.
    if crate::arms::talking(world) {
        return;
    }
    // The constable's turn: their presentments, or the homage naming them.
    let here = at_court(world);
    if !crate::constable::leet_step(world, day, here) {
        return;
    }
    end_leet(world);
}

/// Chosen and never answered: the player serves.
fn answer_step(world: &mut World) {
    let s = world.resource::<Offices>();
    if s.pending() && game_hours(world) - s.chosen_h >= ANSWER_DAY_H {
        let _ = answer(world, "serve", "silence");
    }
}

// ------------------------------------------------------------------------------- the brews

/// The brewer's ale goes up now (`force`: quality, sealed, early, for the shots and tests).
pub fn start_brew(
    world: &mut World,
    who: &str,
    force: Option<(String, bool, bool)>,
) -> Result<u32, String> {
    let d = defs(world);
    let Some(b) = d.brewer(who).cloned() else {
        return Err(format!("{who} brews nothing for sale"));
    };
    let now = game_hours(world);
    let day = day_of(now);
    let (quality, sealed, early) = force.unwrap_or_else(|| {
        let (good, thin, sealed) = b.odds();
        let r = brew_roll(who, day, "quality");
        let q = if r < good {
            "good"
        } else if r < good + thin {
            "thin"
        } else {
            "sour"
        };
        (
            q.to_string(),
            brew_roll(who, day, "sealed") < sealed,
            b.defiant && brew_roll(who, day, "early") < EARLY_P,
        )
    });
    let id = {
        let mut s = world.resource_mut::<Offices>();
        let id = s.next_id;
        s.next_id += 1;
        s.brews.push(Brew {
            id,
            who: who.into(),
            at: b.at.clone(),
            day,
            h: now,
            quality,
            sealed,
            early,
            ..Default::default()
        });
        s.note(format!("{who}'s ale is up, the ale-stake out"));
        id
    };
    set_fact(world, "ale_up", json!(who));
    quest_event(
        world,
        "ale_up",
        who,
        json!({"brewer": who, "at": b.at, "id": id}),
    );
    Ok(id)
}

/// The brewer cries for the taster now.
pub fn cry(world: &mut World, who: &str) -> Result<u8, String> {
    let (cried, early) = {
        let s = world.resource::<Offices>();
        let Some(b) = s.open_brew(who) else {
            return Err("no ale up".into());
        };
        (b.cried, b.early)
    };
    let node = match (cried, early) {
        (0, true) => "AleUpEarly",
        (0, false) => "AleUp",
        _ => "AleUpAgain",
    };
    let you = you(world);
    {
        let mut s = world.resource_mut::<Offices>();
        if let Some(b) = s.brews.iter_mut().rev().find(|b| b.who == who && b.open()) {
            b.cried = (b.cried + 1).min(2);
        }
    }
    queue(
        world,
        vec![say_with(who, node, json!({"brewer": who, "you": you}))],
    );
    Ok(cried + 1)
}

/// What the taster finds: quality, the quart, and whether it was sold before they came.
pub fn taste(world: &mut World, who: &str) -> Result<Json, String> {
    let d = defs(world);
    {
        let s = world.resource::<Offices>();
        if s.pending() && !s.again {
            return Err("Answer the reeve first: serve, or be excused.".into());
        }
        if !s.serving() {
            return Err("You're not the ale-taster.".into());
        }
    }
    let Some(b) = world.resource::<Offices>().open_brew(who).cloned() else {
        return Err("There's nothing brewed to taste.".into());
    };
    let now = game_hours(world);
    let bribe = d.brewer(who).is_some_and(|x| x.bribes) && b.quality == "thin";
    let ctx = json!({"brewer": who, "quality": b.quality, "sealed": b.sealed, "early": b.early,
                     "bribe": bribe, "verdict": ""});
    {
        let mut s = world.resource_mut::<Offices>();
        if let Some(x) = s.brews.iter_mut().find(|x| x.id == b.id) {
            x.tasted = true;
            x.tasted_h = now;
        }
        s.ctx = ctx.clone();
        s.note(format!("you tasted {who}'s ale: {}", b.quality));
    }
    set_fact(world, "ale_tasted", json!(who));
    quest_event(
        world,
        "ale_tasted",
        who,
        json!({"brewer": who, "quality": b.quality}),
    );
    Ok(ctx)
}

/// The taster sets the price: "full", "half" or "none" (`bribe`: a gallon taken to pass
/// thin ale at the full price).
pub fn verdict(world: &mut World, who: &str, price: &str, bribe: bool) -> Result<String, String> {
    let d = defs(world);
    if !matches!(price, "full" | "half" | "none") {
        return Err(format!("no price '{price}'"));
    }
    let Some(b) = world.resource::<Offices>().tasted_brew(who).cloned() else {
        return Err("You've tasted nothing of theirs.".into());
    };
    if !b.verdict.is_empty() {
        return Err("You've set the price already.".into());
    }
    if bribe && !(b.quality == "thin" && d.brewer(who).is_some_and(|x| x.bribes)) {
        return Err("Nobody offered you a gallon.".into());
    }
    let price = if bribe { "full" } else { price };
    if bribe && has_api(world, "rpg.give") {
        let _ = call_api(world, "rpg.give", json!({"item": "ale", "count": GALLON}));
    }
    {
        let mut s = world.resource_mut::<Offices>();
        if let Some(x) = s.tasted_brew_mut(who) {
            x.verdict = price.into();
            x.bribed = bribe;
        }
        s.ctx["verdict"] = json!(price);
        s.note(format!(
            "{who}'s {} ale: {}{}",
            b.quality,
            price_words(price),
            if bribe { ", for a gallon" } else { "" }
        ));
    }
    set_fact(world, "ale_verdict", json!(price));
    quest_event(
        world,
        "ale_verdict",
        who,
        json!({"brewer": who, "price": price, "bribe": bribe, "quality": b.quality}),
    );
    Ok(price.into())
}

/// A fault the taster saw: noted for the court (`keep`), or let go.
pub fn mark(world: &mut World, who: &str, fault: &str, keep: bool) -> Result<String, String> {
    let Some(b) = world.resource::<Offices>().tasted_brew(who).cloned() else {
        return Err("You've tasted nothing of theirs.".into());
    };
    if !b.faults().contains(&fault) {
        return Err(format!("no such fault: {fault}"));
    }
    if b.noted.iter().chain(&b.let_go).any(|f| f == fault) {
        return Err("decided already".into());
    }
    {
        let mut s = world.resource_mut::<Offices>();
        if let Some(x) = s.tasted_brew_mut(who) {
            if keep {
                x.noted.push(fault.into());
            } else {
                x.let_go.push(fault.into());
            }
        }
        s.note(format!(
            "{who} {}: {}",
            fault_words(fault),
            if keep {
                "noted for the court"
            } else {
                "let go"
            }
        ));
    }
    Ok(fault.into())
}

fn brew_step(world: &mut World) {
    let s = world.resource::<Offices>().clone();
    if !s.serving() {
        return;
    }
    let d = defs(world);
    let now = game_hours(world);
    let day = day_of(now);
    let h = hour_of(now);
    let wait = d.wait_h();
    for b in &d.brewers {
        if b.brews_on(day)
            && h >= b.hour()
            && h < b.hour() + wait
            // A new taster's office starts the day after the view (that morning's brews went
            // up before they were chosen).
            && (day > s.term_day || s.again)
            && !s.brews.iter().any(|x| x.who == b.who && x.day == day)
            && alive(world, &b.who)
        {
            let _ = start_brew(world, &b.who, None);
        }
    }
    let open: Vec<Brew> = world
        .resource::<Offices>()
        .brews
        .iter()
        .filter(|b| b.open())
        .cloned()
        .collect();
    let me = me_at(world);
    for b in open {
        if now - b.h >= wait {
            {
                let mut s = world.resource_mut::<Offices>();
                if let Some(x) = s.brews.iter_mut().find(|x| x.id == b.id) {
                    x.untasted = true;
                }
                s.note(format!(
                    "{}'s ale sold untasted: the taster never came",
                    b.who
                ));
            }
            set_fact(world, "ale_untasted", json!(b.who));
            quest_event(world, "ale_untasted", &b.who, json!({"brewer": b.who}));
            continue;
        }
        let near = match (me, where_is(world, &b.who)) {
            (Some(p), Some(q)) => flat(p, q) <= CRY_M,
            _ => false,
        };
        let talking = crate::arms::talking(world);
        // Nobody cries ale at the cross while the view sits.
        let viewing = world
            .resource::<Offices>()
            .leet()
            .is_some_and(|l| l.day == day && !l.done);
        if near && !talking && !viewing && (b.cried == 0 || (b.cried == 1 && now - b.h >= AGAIN_H))
        {
            let _ = cry(world, &b.who);
        }
    }
}

/// The player pays what they owe the court.
pub fn pay_owed(world: &mut World) -> Result<u64, String> {
    let owed = world.resource::<Offices>().owed;
    if owed == 0 {
        return Err("You owe the court nothing.".into());
    }
    if crate::arms::have(world) < owed {
        return Err(format!("That's {owed} chits, and you haven't got it."));
    }
    let reeve = reeve(world);
    pay(world, owed, &reeve)?;
    let mut s = world.resource_mut::<Offices>();
    s.owed = 0;
    s.note(format!("you paid the court the {owed} chits you owed"));
    Ok(owed)
}

// ------------------------------------------------------------------------------- the step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Offices::default);
    let d = defs(world);
    if d.is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Offices>().quiet {
        settle_step(world);
        leet_step(world);
        answer_step(world);
        brew_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

fn ctx_str(s: &Offices, k: &str) -> String {
    s.ctx[k].as_str().unwrap_or_default().to_string()
}

/// `story_info("offices", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Offices::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let d = defs(world);
    let s = world.resource::<Offices>().clone();
    let brewer = d.brewer(&me).cloned();
    match what {
        "is_offices_reeve" => json!(!me.is_empty() && reeve(world) == me),
        "is_chief_pledge" => json!(!me.is_empty() && d.tithings.iter().any(|t| t.pledge == me)),
        "is_my_pledge" => json!(!me.is_empty() && s.pledge == me),
        "is_brewer" => json!(brewer.is_some()),
        "is_defiant_brewer" => json!(brewer.as_ref().is_some_and(|b| b.defiant)),
        "is_bribing_brewer" => json!(brewer.as_ref().is_some_and(|b| b.bribes)),
        "is_other_taster" => json!(!me.is_empty() && d.with == me),
        "is_due_pledge" => {
            let host = world
                .get_resource::<crate::stranger::Strangers>()
                .map(|x| x.host.clone())
                .unwrap_or_default();
            let due = !s.sworn && settled(world).is_some_and(|(born, _)| !born);
            json!(due && !me.is_empty() && d.tithing_for(&host).is_some_and(|t| t.pledge == me))
        }
        "ale_up_me" => json!(s.serving() && s.open_brew(&me).is_some()),
        "ale_tasted_me" => json!(
            s.tasted_brew(&me)
                .is_some_and(|b| b.verdict.is_empty() && b.day == day_of(game_hours(world)))
        ),
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Offices>().clone();
    let host = world
        .get_resource::<crate::stranger::Strangers>()
        .map(|x| x.host.clone())
        .unwrap_or_default();
    match what {
        "offices_style" => json!(style(world)),
        "offices_office" => json!(office_words(world)),
        "offices_you" => json!(you(world)),
        "offices_reeve" => json!(reeve(world)),
        "tithing_sworn" => json!(s.sworn),
        "tithing_pledge" => json!(if s.sworn {
            s.pledge.clone()
        } else {
            d.tithing_for(&host)
                .map(|t| t.pledge.clone())
                .unwrap_or_default()
        }),
        "tithing_of" => json!(if s.sworn {
            s.tithing_of.clone()
        } else {
            d.tithing_for(&host)
                .map(|t| t.of.clone())
                .unwrap_or_default()
        }),
        "tithing_due" => json!(!s.sworn && settled(world).is_some_and(|(born, _)| !born)),
        "office_held" => json!(s.taster()),
        "office_pending" => json!(s.pending()),
        "office_again" => json!(s.again),
        "office_terms" => json!(s.terms),
        "office_excuse" => json!(d.excuse()),
        "office_refuse" => json!(d.refuse()),
        "office_with" => json!(d.with),
        "office_have" => json!(crate::arms::have(world)),
        "offices_owed" => json!(s.owed),
        "leet_next_day" => json!(next_leet_words(world)),
        "leet_penny" => json!(d.penny()),
        // The tasting in hand.
        "ale_brewer" => json!(ctx_str(&s, "brewer")),
        "ale_quality" => json!(ctx_str(&s, "quality")),
        "ale_sealed" => json!(s.ctx["sealed"].as_bool().unwrap_or(true)),
        "ale_early" => json!(s.ctx["early"].as_bool().unwrap_or(false)),
        "ale_bribe" => json!(s.ctx["bribe"].as_bool().unwrap_or(false)),
        "ale_price" => json!(ctx_str(&s, "verdict")),
        // A line of the view.
        "leet_who" => json!(ctx_str(&s, "who")),
        "leet_of" => json!(ctx_str(&s, "of")),
        "leet_you" => json!(ctx_str(&s, "you")),
        "leet_you_cap" => json!(crate::arms::cap(&ctx_str(&s, "you"))),
        "leet_with" => json!(ctx_str(&s, "with")),
        "leet_instead" => json!(ctx_str(&s, "instead")),
        "leet_brewer" => json!(ctx_str(&s, "brewer")),
        "leet_fault" => json!(ctx_str(&s, "fault")),
        "leet_fault_kind" => json!(ctx_str(&s, "kind")),
        "leet_fine" => json!(s.ctx["fine"].as_u64().unwrap_or(0)),
        "leet_fee" => json!(s.ctx["fee"].as_u64().unwrap_or(0)),
        "leet_still" => json!(s.ctx["still"].as_bool().unwrap_or(false)),
        "leet_n" => json!(s.ctx["n"].as_u64().unwrap_or(0)),
        "leet_by" => json!(ctx_str(&s, "by")),
        "leet_who_cap" => json!(crate::arms::cap(&ctx_str(&s, "who"))),
        "offices_presents" => json!(s.presents.len()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Offices>() else {
        return json!({"brews": [], "leets": [], "presents": [], "notes": []});
    };
    json!({"sworn": s.sworn, "how": s.how, "pledge": s.pledge, "tithing_of": s.tithing_of,
           "office": s.office, "answer": s.answer, "term_day": s.term_day, "terms": s.terms,
           "again": s.again, "rest_until": s.rest_until, "discharged": s.discharged,
           "owed": s.owed, "presents": s.presents, "brews": s.brews, "leets": s.leets,
           "notes": s.notes,
           "style": style(world)})
}

/// A save's book put back.
pub fn restore(world: &mut World, saved: Offices) {
    let mut s = world.get_resource_or_insert_with(Offices::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
    for l in s.leets.iter_mut() {
        l.called_real = 0.0;
        l.chose_real = 0.0;
    }
    s.version += 1;
}

pub fn register(app: &mut App) {
    app.init_resource::<Offices>();
    app.register_api(
        "story.offices",
        "Titles the Valley gives: the tithing and the ale-taster. {act: \"leet\"} the view of \
         frankpledge called now; {act: \"tithings\"}; {act: \"oath\", absent?} the player \
         sworn into their host's tithing; {act: \"account\"} the taster's presentments; {act: \
         \"choose\"} the homage names the player ale-taster; {act: \"answer\", how: serve | \
         excuse | refuse | stand_down, talk?} (talk: said in a conversation, no bark); {act: \
         \"end\"}; {act: \"swear\", pledge?} sworn \
         straight away; {act: \"office\"} ale-taster straight away (serving); {act: \"brew\", \
         who, quality?, sealed?, early?} the brewer's ale up now; {act: \"cry\", who}; {act: \
         \"taste\", who}; {act: \"verdict\", who, price: full | half | none, bribe?}; {act: \
         \"note\", who, fault: early | measure}; {act: \"let\", who, fault}; {act: \
         \"pay_owed\"}; {act: \"quiet\", quiet}. Returns the book.",
        r#"{"act": "taste", "who": "Wenna Kell"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Offices::default);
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
            let who = s("who");
            let out = match s("act").as_str() {
                "leet" => res(call_leet(world).map(|d| json!({"day": d}))),
                "tithings" => {
                    tithings(world);
                    json!({"ok": true})
                }
                "oath" => {
                    let absent = args.get("absent").and_then(Json::as_bool).unwrap_or(false);
                    res(oath(world, !absent).map(|o| json!({"oath": o})))
                }
                "account" => {
                    account(world);
                    if let Some(l) = world.resource_mut::<Offices>().leet_mut() {
                        l.accounted = true;
                    }
                    json!({"ok": true})
                }
                "choose" => res(choose(world).map(|a| json!({"again": a}))),
                "answer" => {
                    let by = if args.get("talk").and_then(Json::as_bool) == Some(true) {
                        "talk"
                    } else {
                        "court"
                    };
                    res(answer(world, &s("how"), by).map(|h| json!({"how": h})))
                }
                "end" => {
                    end_leet(world);
                    json!({"ok": true})
                }
                "swear" => {
                    let d = defs(world);
                    let pledge = s("pledge");
                    match d.tithing_for(&pledge).cloned() {
                        Some(t) => {
                            swear(world, &t, "oath");
                            json!({"ok": true})
                        }
                        None => json!({"ok": false, "why": "no tithing"}),
                    }
                }
                "office" => {
                    let day = day_of(game_hours(world));
                    let now = game_hours(world);
                    {
                        let mut st = world.resource_mut::<Offices>();
                        st.office = ALE_TASTER.into();
                        st.answer = "serve".into();
                        st.term_day = day;
                        st.chosen_h = now;
                    }
                    style_fact(world);
                    json!({"ok": true})
                }
                "brew" => {
                    let force = args.get("quality").and_then(Json::as_str).map(|q| {
                        (
                            q.to_string(),
                            args.get("sealed").and_then(Json::as_bool).unwrap_or(true),
                            args.get("early").and_then(Json::as_bool).unwrap_or(false),
                        )
                    });
                    res(start_brew(world, &who, force).map(|id| json!({"id": id})))
                }
                "cry" => res(cry(world, &who).map(|n| json!({"cried": n}))),
                "taste" => res(taste(world, &who)),
                "verdict" => {
                    let bribe = args.get("bribe").and_then(Json::as_bool).unwrap_or(false);
                    res(verdict(world, &who, &s("price"), bribe).map(|p| json!({"price": p})))
                }
                "note" => res(mark(world, &who, &s("fault"), true).map(|f| json!({"fault": f}))),
                "let" => res(mark(world, &who, &s("fault"), false).map(|f| json!({"fault": f}))),
                "pay_owed" => res(pay_owed(world).map(|p| json!({"paid": p}))),
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Offices>().quiet = q;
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

/// The style in a title line: "Ostrow's tithing", for the editor's panel.
pub fn tithing_words(world: &World) -> String {
    match world.get_resource::<Offices>() {
        Some(s) if s.sworn => format!("{}'s tithing", s.pledge),
        _ => String::new(),
    }
}

/// The first letter upper case (re-exported for the yarn's words).
pub fn upper(s: &str) -> String {
    cap(s)
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_book_round_trips_through_a_save() {
        let mut a = Offices::default();
        a.brews.push(Brew {
            id: 1,
            who: "Wenna Kell".into(),
            quality: "thin".into(),
            noted: vec!["measure".into()],
            ..Default::default()
        });
        let v = serde_json::to_value(&a).unwrap();
        let b: Offices = serde_json::from_value(v).unwrap();
        assert_eq!(b.rest_until, -1);
        assert_eq!(b.term_day, -1);
        assert_eq!(b.brews, a.brews);
    }

    #[test]
    fn a_brew_knows_its_faults_and_whether_it_was_passed() {
        let mut b = Brew {
            quality: "thin".into(),
            sealed: false,
            early: true,
            ..Default::default()
        };
        assert_eq!(b.faults(), vec!["early", "measure"]);
        assert!(!b.passed());
        b.verdict = "full".into();
        assert!(b.passed());
        b.quality = "good".into();
        assert!(!b.passed());
        assert!(b.open());
        b.tasted = true;
        assert!(!b.open());
    }

    #[test]
    fn a_guest_joins_their_hosts_tithing() {
        let d = OfficesDefs {
            tithings: vec![
                TithingDef {
                    pledge: "Ostrow".into(),
                    of: "the farm".into(),
                    ..Default::default()
                },
                TithingDef {
                    pledge: "Imke Dunmore".into(),
                    of: "Halfbell".into(),
                    hosts: vec!["Pim Hale".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(d.tithing_for("Pim Hale").unwrap().pledge, "Imke Dunmore");
        assert_eq!(
            d.tithing_for("Imke Dunmore").unwrap().pledge,
            "Imke Dunmore"
        );
        assert_eq!(d.tithing_for("Mother Agnet").unwrap().pledge, "Ostrow");
        assert_eq!(d.tithing_for("").unwrap().pledge, "Ostrow");
    }

    #[test]
    fn brewers_brew_on_their_days() {
        let b = BrewerDef {
            who: "Gerda Lowe".into(),
            every_days: 7,
            offset: 2,
            ..Default::default()
        };
        assert!(b.brews_on(2));
        assert!(b.brews_on(9));
        assert!(!b.brews_on(3));
    }
}
