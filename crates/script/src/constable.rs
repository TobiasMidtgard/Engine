//! The constable's staff: the player holds the village's unpaid office for a year (Round 70,
//! research §76).
//!
//! The constable of a vill was chosen at the leet by the jurors or the homage, unpaid and
//! obliged to serve, and carried what the Statute of Winchester (1285) laid on the township:
//! the watch, the hue and cry, and the stocks (the Statute of Labourers, 1351). The court rolls
//! show what came of it: three men presented for not keeping the watch after the constable's
//! summons (Downham, 1363), the constable amerced for not overseeing the watchmen (1398), two
//! constables amerced for collecting money for stocks and keeping it, and told to build them
//! (1412). A hue was entered as raised justly (the one it was raised on in mercy) or unjustly
//! (the raiser in mercy).
//!
//! * **Chosen.** At a view of frankpledge ([`crate::offices`]) where the player is sworn and
//!   has served [`ConstableDefs::after_terms`] terms as ale-taster, the homage names them
//!   constable after the taster's account (the taster's office passes to another). They serve,
//!   pay to be excused, or refuse and are amerced; a day's silence is service.
//! * **The watch.** The townsmen keep the watch at the cross the first
//!   [`ConstableDefs::watch_nights`] nights of the term, two a night by turns from the rota.
//!   The constable tells the night's two before the bell; told, they stand at the cross with a
//!   lantern till dawn, but the rota's defaulter never comes on their night. A night not set
//!   is the constable's own neglect.
//! * **The stocks.** Broken when the term begins. The constable gathers a penny a house (one
//!   householder won't pay) and pays the wright, who has new stocks up the next morning; or
//!   keeps the pennies, and the jurors present it.
//! * **The hue.** A householder raises the hue on a neighbour for a thing gone
//!   ([`HueDef`]); the neighbours turn out, but one stays at work. The constable asks about,
//!   finds the thing (where the truth put it) or doesn't, and gives the word: raised justly
//!   (the accused punished: NPC AI's stocks once there are stocks, else held for the view) or
//!   unjustly (the raiser presented). A wrong word comes out with the truth.
//! * **The presentments.** At the next view the constable presents, in talk with the reeve,
//!   each fault they know of, or keeps quiet: the presented are amerced and think less of the
//!   constable; a concealed fault the jurors know anyway ([`KNOWN_P`]) costs the constable,
//!   one that stays hidden earns a favour. The jurors present the constable's own neglect and
//!   any stocks money kept. The term ends.
//!
//! The places files' `constable` {reeve, instead, after_terms, excuse, refuse, at, watch [..],
//! defaulter, watch_nights, houses [..], refuser, penny, wright, cost, fine, neglect, conceal,
//! kept_x, hue {by, on, what, at, lost, kept, truth, saw, follow [..], idle, after_days, hour,
//! crime}}. Lines in `constable.yarn` (STAND-IN). Facts: `con_office`, `con_watch_set`,
//! `con_stocks`, `con_pennies`, `con_hue`, `con_hue_came`, `con_hue_right`, `con_presented`,
//! `con_kept`, `con_known`. Save key "constable".

use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent as WorldEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, place_holding, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, errand, give, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const CON_FILE: &str = "dialogue/shared/constable";
/// The hue is heard this far off (m).
pub const HEAR_M: f64 = 40.0;
/// The constable came to the hue: this near where it was raised (m).
pub const CAME_M: f64 = 12.0;
/// The thing gone is found this near where it lies (m).
pub const FOUND_M: f64 = 2.5;
/// A raised hue not answered in this long goes cold (game hours).
pub const COLD_H: f64 = 8.0;
/// The neighbours stand at the hue this long, then go home (game hours).
pub const TURNED_OUT_H: f64 = 1.0;
/// The watch greets the constable this near the cross (m).
pub const WATCH_M: f64 = 10.0;
/// A concealed fault the jurors know anyway.
pub const KNOWN_P: f64 = 0.5;
/// Unanswered this long after being chosen: the player serves (game hours).
pub const ANSWER_DAY_H: f64 = 24.0;
/// The view waits this long for an answer from a player chosen there (real s, game hours).
pub const ANSWER_S: f64 = 45.0;
pub const ANSWER_H: f64 = 0.75;
/// The wright's stocks stand this hour the day after they are paid.
pub const MENDED_H: f64 = 8.0;
pub const SAY_S: f64 = 2.6;
const KEEP: usize = 24;

// ---------------------------------------------------------------------------------- the defs

/// A hue raised on a neighbour (the places files' `constable.hue`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HueDef {
    /// Raises it, and on whom.
    pub by: String,
    pub on: String,
    /// The thing gone ("the purse").
    pub what: String,
    /// Where it is raised (a place id: the stall).
    pub at: String,
    /// Where the thing lies if the hue was raised wrongly (dropped), and if rightly (taken).
    pub lost: String,
    pub kept: String,
    /// "wrongly" or "rightly".
    pub truth: String,
    /// Saw something that morning.
    pub saw: String,
    /// The neighbours who turn out, and one who doesn't.
    pub follow: Vec<String>,
    pub idle: String,
    /// Days into the term, and the hour.
    pub after_days: i64,
    pub hour: f64,
    /// The crime for NPC AI's stocks ("theft").
    pub crime: String,
}

impl HueDef {
    pub fn is_empty(&self) -> bool {
        self.by.is_empty() || self.on.is_empty()
    }

    pub fn rightly(&self) -> bool {
        self.truth == "rightly"
    }

    /// Where the thing lies, as the truth has it.
    pub fn lies(&self) -> &str {
        if self.rightly() {
            &self.kept
        } else {
            &self.lost
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConstableDefs {
    /// Holds the view and gives the staff.
    pub reeve: String,
    /// Serves if the player won't.
    pub instead: String,
    /// Terms served as ale-taster before the homage names the player constable.
    pub after_terms: Option<u32>,
    pub excuse: u64,
    pub refuse: u64,
    /// Where the watch stands (a place id; the curfew's cross if empty).
    pub at: String,
    /// The townsmen on the rota, two a night, and the one who never comes.
    pub watch: Vec<String>,
    pub defaulter: String,
    pub watch_nights: i64,
    /// The householders asked for the penny, and the one who won't pay.
    pub houses: Vec<String>,
    pub refuser: String,
    pub penny: u64,
    /// Makes the stocks, for so much.
    pub wright: String,
    pub cost: u64,
    /// A neighbour presented; a night unset; a fault concealed and known; pennies kept (times).
    pub fine: u64,
    pub neglect: u64,
    pub conceal: u64,
    pub kept_x: u64,
    pub hue: HueDef,
}

impl ConstableDefs {
    pub fn is_empty(&self) -> bool {
        self.reeve.is_empty() && self.watch.is_empty() && self.houses.is_empty()
    }

    pub fn extend(&mut self, o: ConstableDefs) {
        for (mine, theirs) in [
            (&mut self.reeve, o.reeve),
            (&mut self.instead, o.instead),
            (&mut self.at, o.at),
            (&mut self.defaulter, o.defaulter),
            (&mut self.refuser, o.refuser),
            (&mut self.wright, o.wright),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.excuse, o.excuse),
            (&mut self.refuse, o.refuse),
            (&mut self.penny, o.penny),
            (&mut self.cost, o.cost),
            (&mut self.fine, o.fine),
            (&mut self.neglect, o.neglect),
            (&mut self.conceal, o.conceal),
            (&mut self.kept_x, o.kept_x),
        ] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
        if o.after_terms.is_some() {
            self.after_terms = o.after_terms;
        }
        if o.watch_nights > 0 {
            self.watch_nights = o.watch_nights;
        }
        if !o.watch.is_empty() {
            self.watch = o.watch;
        }
        if !o.houses.is_empty() {
            self.houses = o.houses;
        }
        if !o.hue.is_empty() {
            self.hue = o.hue;
        }
    }

    pub fn excuse(&self) -> u64 {
        if self.excuse > 0 { self.excuse } else { 10 }
    }
    pub fn refuse(&self) -> u64 {
        if self.refuse > 0 { self.refuse } else { 20 }
    }
    pub fn penny(&self) -> u64 {
        self.penny.max(1)
    }
    pub fn cost(&self) -> u64 {
        if self.cost > 0 { self.cost } else { 6 }
    }
    pub fn fine(&self) -> u64 {
        self.fine.max(1)
    }
    pub fn neglect(&self) -> u64 {
        self.neglect.max(1)
    }
    pub fn conceal(&self) -> u64 {
        if self.conceal > 0 { self.conceal } else { 2 }
    }
    pub fn kept_x(&self) -> u64 {
        if self.kept_x > 0 { self.kept_x } else { 2 }
    }
    pub fn after_terms(&self) -> u32 {
        self.after_terms.unwrap_or(1)
    }
    pub fn watch_nights(&self) -> i64 {
        if self.watch_nights > 0 {
            self.watch_nights
        } else {
            3
        }
    }

    /// The night's two from the rota (`k` nights into the term).
    pub fn rota(&self, k: i64) -> Vec<String> {
        let n = self.watch.len() as i64;
        if n == 0 || k < 0 {
            return Vec::new();
        }
        let a = &self.watch[((2 * k) % n) as usize];
        let b = &self.watch[((2 * k + 1) % n) as usize];
        if a == b {
            vec![a.clone()]
        } else {
            vec![a.clone(), b.clone()]
        }
    }
}

pub fn defs(world: &World) -> ConstableDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.constable.clone())
        .unwrap_or_default()
}

/// Where the shots put the watch's stand, the hue and where the thing lies
/// (`story.constable {act: "at"}`).
#[derive(Resource, Clone, Debug, Default)]
pub struct ConPlaces {
    pub watch: Option<DVec3>,
    pub hue: Option<DVec3>,
    pub lies: Option<DVec3>,
}

// ------------------------------------------------------------------------------- the state

/// One of the term's watch nights.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchNight {
    pub night: i64,
    pub on: Vec<String>,
    pub told: Vec<String>,
    /// Judged at the bell: who came, who didn't.
    pub judged: bool,
    pub kept: Vec<String>,
    pub defaulted: Vec<String>,
    pub greeted: bool,
    pub home: bool,
}

/// A fault the constable knows of (or their own, which the jurors bring).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConFault {
    pub key: String,
    pub who: String,
    /// "watch", "hue", "stocks", "hue_false", "thief"; the constable's own "neglect", "kept".
    pub kind: String,
    pub fault: String,
    pub fine: u64,
    /// "" open, "presented", "kept" (concealed, unknown), "known" (concealed, the jurors knew).
    pub state: String,
}

/// The hue as it went.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HueState {
    pub raised_h: f64,
    pub heard: bool,
    pub came: bool,
    pub found: bool,
    pub asked: Vec<String>,
    /// "" none yet, "justly", "unjustly", "cold".
    pub word: String,
    pub right: Option<bool>,
    /// The wrong word found out (a rumour, a grudge).
    pub wrong_out: bool,
    pub punished: bool,
    pub home: bool,
}

impl Default for HueState {
    fn default() -> Self {
        Self {
            raised_h: -1.0,
            heard: false,
            came: false,
            found: false,
            asked: Vec::new(),
            word: String::new(),
            right: None,
            wrong_out: false,
            punished: false,
            home: false,
        }
    }
}

impl HueState {
    pub fn raised(&self) -> bool {
        self.raised_h >= 0.0
    }
    pub fn open(&self) -> bool {
        self.raised() && self.word.is_empty()
    }
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Constable {
    /// "" never, "chosen" (unanswered), "serving", "excused", "refused", "done".
    pub office: String,
    /// The view that chose the player (its day), when, and whether they were there.
    pub term_day: i64,
    pub chosen_h: f64,
    pub chosen_real: f64,
    pub chosen_here: bool,
    /// Answered by silence.
    pub silent: bool,
    /// The last view this module had its say at.
    pub leet_day: i64,
    pub nights: Vec<WatchNight>,
    /// "" (not the constable's yet), "broken", "paid", "mended", "kept".
    pub stocks: String,
    pub pennies: u64,
    pub asked: Vec<String>,
    pub refused: Vec<String>,
    pub paid_day: Option<i64>,
    pub hue: HueState,
    pub faults: Vec<ConFault>,
    /// The view's presentments: begun (the talk started), done.
    pub presenting: bool,
    pub presented: bool,
    /// When the presentments' talk was started (real s).
    #[serde(skip)]
    pub talk_real: f64,
    /// The last presented, for the reeve's word in the talk.
    pub last: Option<ConFault>,
    pub notes: Vec<String>,
    pub ctx: Json,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Default for Constable {
    fn default() -> Self {
        Self {
            office: String::new(),
            term_day: -1,
            chosen_h: -1.0,
            chosen_real: 0.0,
            chosen_here: false,
            silent: false,
            leet_day: -1,
            nights: Vec::new(),
            stocks: String::new(),
            pennies: 0,
            asked: Vec::new(),
            refused: Vec::new(),
            paid_day: None,
            hue: HueState::default(),
            faults: Vec::new(),
            presenting: false,
            presented: false,
            talk_real: 0.0,
            last: None,
            notes: Vec::new(),
            ctx: Json::Null,
            queue: Vec::new(),
            next_say: 0.0,
            quiet: false,
            version: 0,
        }
    }
}

impl Constable {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn serving(&self) -> bool {
        self.office == "serving"
    }

    pub fn pending(&self) -> bool {
        self.office == "chosen"
    }

    /// The first open fault of a kind (someone else's).
    pub fn open_fault(&self, kind: &str) -> Option<&ConFault> {
        self.faults
            .iter()
            .find(|f| f.kind == kind && f.who != PLAYER && f.state.is_empty())
    }

    pub fn open_faults(&self) -> usize {
        self.faults
            .iter()
            .filter(|f| f.who != PLAYER && f.state.is_empty())
            .count()
    }

    pub fn count(&self, state: &str) -> usize {
        self.faults
            .iter()
            .filter(|f| f.who != PLAYER && f.state == state)
            .count()
    }

    fn fault(&mut self, f: ConFault) {
        if self.faults.iter().any(|x| x.key == f.key) {
            return;
        }
        self.faults.push(f);
        self.version += 1;
    }

    pub fn night(&self, night: i64) -> Option<&WatchNight> {
        self.nights.iter().find(|n| n.night == night)
    }

    fn night_mut(&mut self, night: i64) -> Option<&mut WatchNight> {
        self.nights.iter_mut().find(|n| n.night == night)
    }

    pub fn nights_set(&self) -> usize {
        self.nights
            .iter()
            .filter(|n| n.on.iter().all(|w| n.told.contains(w)) && !n.on.is_empty())
            .count()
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
    let mut s = world.resource_mut::<Constable>();
    for x in says {
        if !x.owner.is_empty() {
            s.queue.push(x);
        }
    }
    s.next_say = s.next_say.max(real);
    s.version += 1;
}

fn say(owner: &str, node: &str, ctx: Json) -> Say {
    Say {
        owner: owner.into(),
        node: node.into(),
        ctx,
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<Constable>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    // Barks wait for the talk the player is in to end (the reeve's, at the view).
    if next.node != "ConPresents" && crate::arms::talking(world) {
        return;
    }
    {
        let mut s = world.resource_mut::<Constable>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        if !next.ctx.is_null() {
            s.ctx = next.ctx.clone();
        }
        s.version += 1;
    }
    // The presentments are a talk with the reeve, not a bark.
    if next.node == "ConPresents" {
        world.resource_mut::<Constable>().talk_real = real;
        if has_api(world, "story.start") {
            let _ = call_api(
                world,
                "story.start",
                json!({"path": CON_FILE, "node": "ConPresents", "owner": next.owner}),
            );
        }
        return;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": CON_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn reeve(world: &World) -> String {
    let d = defs(world);
    if d.reeve.is_empty() {
        crate::offices::defs(world).reeve
    } else {
        d.reeve
    }
}

fn you(world: &mut World) -> String {
    crate::offices::you(world)
}

fn watch_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<ConPlaces>().and_then(|p| p.watch) {
        return Some(p);
    }
    let d = defs(world);
    let id = if d.at.is_empty() {
        crate::curfew::defs(world).at
    } else {
        d.at
    };
    place_at(world, &id)
}

fn hue_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<ConPlaces>().and_then(|p| p.hue) {
        return Some(p);
    }
    let id = defs(world).hue.at;
    place_at(world, &id)
}

fn lies_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<ConPlaces>().and_then(|p| p.lies) {
        return Some(p);
    }
    let id = defs(world).hue.lies().to_string();
    place_at(world, &id)
}

fn bell_h(world: &World) -> f64 {
    let c = crate::curfew::defs(world);
    if c.bell_h > 0.0 { c.bell_h } else { 21.0 }
}

fn dawn_h(world: &World) -> f64 {
    let c = crate::curfew::defs(world);
    if c.dawn_h > 0.0 { c.dawn_h } else { 5.0 }
}

/// The night now (a night belongs to the day it began on, till dawn).
pub fn tonight(world: &World) -> i64 {
    let now = game_hours(world);
    if hour_of(now) < dawn_h(world) {
        day_of(now) - 1
    } else {
        day_of(now)
    }
}

/// "the first night", "the second night"… of the term.
pub fn night_words(k: i64) -> String {
    let ord = match k {
        0 => "first",
        1 => "second",
        2 => "third",
        3 => "fourth",
        4 => "fifth",
        5 => "sixth",
        6 => "seventh",
        _ => return format!("night {} of the term", k + 1),
    };
    format!("the {ord} night of the term")
}

fn names(v: &[String]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        2 => format!("{} and {}", v[0], v[1]),
        n => format!("{}, and {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

fn deed(world: &mut World, kind: &str, weight: f64, text: &str, to: &str) {
    if to.is_empty() || !has_api(world, "rpg.deed") {
        return;
    }
    let _ = call_api(
        world,
        "rpg.deed",
        json!({"kind": kind, "weight": weight, "text": text, "to": to, "known_by": 4}),
    );
}

/// The player pays the court (or owes it, on the view's roll).
fn amerce_me(world: &mut World, fine: u64) -> bool {
    let reeve = reeve(world);
    let paid = crate::arms::have(world) >= fine && pay(world, fine, &reeve).is_ok();
    if !paid {
        world
            .get_resource_or_insert_with(crate::offices::Offices::default)
            .owed += fine;
    }
    paid
}

fn facts(world: &mut World) {
    let s = world.resource::<Constable>().clone();
    set_fact(world, "con_office", json!(s.office));
    set_fact(world, "con_watch_set", json!(s.nights_set()));
    set_fact(world, "con_stocks", json!(s.stocks));
    set_fact(world, "con_pennies", json!(s.pennies));
    set_fact(world, "con_hue", json!(hue_word(&s)));
    set_fact(world, "con_hue_came", json!(s.hue.came));
    set_fact(world, "con_hue_right", json!(s.hue.right.unwrap_or(false)));
    set_fact(world, "con_presented", json!(s.count("presented")));
    set_fact(world, "con_kept", json!(s.count("kept")));
    set_fact(world, "con_known", json!(s.count("known")));
    crate::offices::style_fact(world);
}

fn hue_word(s: &Constable) -> String {
    if !s.hue.raised() {
        String::new()
    } else if !s.hue.word.is_empty() {
        s.hue.word.clone()
    } else if s.hue.found {
        "found".into()
    } else {
        "raised".into()
    }
}

/// The player holds the staff (for the style "constable of the Valley").
pub fn holds(world: &World) -> bool {
    world
        .get_resource::<Constable>()
        .is_some_and(|s| s.serving())
}

// ------------------------------------------------------------------------------- the choosing

/// Whether the homage names the player constable at the view of `day` (or they hold it
/// already): the taster's choosing passes them over then.
pub fn takes_staff(world: &World, day: i64) -> bool {
    let Some(s) = world.get_resource::<Constable>() else {
        return false;
    };
    if s.serving() || s.pending() {
        return true;
    }
    s.leet_day != day && eligible(world)
}

fn eligible(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let s = world.resource::<Constable>();
    if !s.office.is_empty() {
        return false;
    }
    let o = world
        .get_resource::<crate::offices::Offices>()
        .cloned()
        .unwrap_or_default();
    let day = day_of(game_hours(world));
    o.sworn && o.terms >= d.after_terms() && o.rest_until < day
}

/// The homage names the player constable.
pub fn choose(world: &mut World, here: bool) -> Result<(), String> {
    let d = defs(world);
    let now = game_hours(world);
    let day = day_of(now);
    let reeve = reeve(world);
    let you = you(world);
    let ctx = json!({"you": you, "fee": d.excuse(), "fine": d.refuse(), "instead": d.instead});
    let real = real_now(world);
    {
        let mut s = world.resource_mut::<Constable>();
        if s.serving() {
            return Err("You hold the staff already.".into());
        }
        s.office = "chosen".into();
        s.term_day = day;
        s.chosen_h = now;
        s.chosen_real = real;
        s.chosen_here = here;
        s.leet_day = day;
        s.note("the homage named you constable".into());
    }
    // The taster's office passes to another.
    if let Some(mut o) = world.get_resource_mut::<crate::offices::Offices>()
        && o.taster()
    {
        o.office = String::new();
    }
    queue(
        world,
        vec![say(
            &reeve,
            if here {
                "ConChooses"
            } else {
                "ConChosenAbsent"
            },
            ctx,
        )],
    );
    facts(world);
    quest_event(world, "con_chosen", &reeve, json!({}));
    Ok(())
}

/// The player answers: "serve", "excuse" (pays), "refuse" (amerced). `by`: "talk" (the talk
/// says its own lines), "court" (the reeve answers aloud), "silence".
pub fn answer(world: &mut World, how: &str, by: &str) -> Result<String, String> {
    let d = defs(world);
    if !world.resource::<Constable>().pending() {
        return Err("There's nothing to answer.".into());
    }
    let reeve = reeve(world);
    let you = you(world);
    let ctx = json!({"you": you, "fee": d.excuse(), "fine": d.refuse(), "instead": d.instead});
    let node = match how {
        "serve" => "ConServes",
        "excuse" => {
            let fee = d.excuse();
            if crate::arms::have(world) < fee {
                return Err(format!(
                    "{fee} chits to be excused, and you haven't got it."
                ));
            }
            pay(world, fee, &reeve)?;
            "ConExcused"
        }
        "refuse" => {
            world
                .get_resource_or_insert_with(crate::offices::Offices::default)
                .owed += d.refuse();
            "ConRefused"
        }
        other => return Err(format!("no answer '{other}'")),
    };
    {
        let mut s = world.resource_mut::<Constable>();
        s.office = match how {
            "serve" => "serving",
            "excuse" => "excused",
            _ => "refused",
        }
        .into();
        s.silent = by == "silence";
        s.note(match how {
            "serve" if by == "silence" => "you said nothing, and so you hold the staff".into(),
            "serve" => "you took the constable's staff".into(),
            "excuse" => format!("excused the staff for {} chits", d.excuse()),
            _ => format!("refused the staff: in mercy, {} chits", d.refuse()),
        });
    }
    if by == "court" {
        queue(world, vec![say(&reeve, node, ctx)]);
    }
    if how == "serve" {
        begin_term(world);
    } else if how == "refuse" {
        let day = day_of(game_hours(world));
        let place = me_at(world)
            .map(|p| place_holding(world, p))
            .unwrap_or_default();
        crate::rumour::court_word(
            world,
            format!("constable_refused_{day}"),
            "office_refused",
            PLAYER,
            "the constable's staff",
            place,
            std::slice::from_ref(&reeve),
        );
    }
    facts(world);
    quest_event(world, "con_answered", &reeve, json!({"how": how}));
    Ok(how.into())
}

/// The term begins: the watch nights laid out, the stocks broken.
fn begin_term(world: &mut World) {
    let d = defs(world);
    let first = world.resource::<Constable>().term_day.max(0);
    {
        let mut s = world.resource_mut::<Constable>();
        s.nights = (0..d.watch_nights())
            .map(|k| WatchNight {
                night: first + k,
                on: d.rota(k),
                ..Default::default()
            })
            .filter(|n| !n.on.is_empty())
            .collect();
        if s.stocks.is_empty() && !d.houses.is_empty() {
            s.stocks = "broken".into();
        }
    }
    let reeve = reeve(world);
    quest_event(world, "con_stocks_broken", &reeve, json!({}));
}

// ---------------------------------------------------------------------------------- the watch

/// The speaker is told they keep tonight's watch.
pub fn set_watch(world: &mut World, who: &str) -> Result<usize, String> {
    let night = tonight(world);
    let mut s = world.resource_mut::<Constable>();
    if !s.serving() {
        return Err("You don't hold the staff.".into());
    }
    let Some(n) = s.night_mut(night) else {
        return Err("There's no watch to set tonight.".into());
    };
    if !n.on.iter().any(|w| w == who) {
        return Err(format!("{who} isn't on tonight's watch."));
    }
    if n.judged {
        return Err("The bell's rung.".into());
    }
    if !n.told.iter().any(|w| w == who) {
        n.told.push(who.into());
    }
    let left = n.on.iter().filter(|w| !n.told.contains(w)).count();
    s.note(format!("told {who} they keep the watch tonight"));
    facts(world);
    quest_event(
        world,
        "con_watch_set",
        who,
        json!({"night": night, "left": left}),
    );
    Ok(left)
}

fn watch_step(world: &mut World) {
    let s = world.resource::<Constable>().clone();
    if !s.serving() {
        return;
    }
    let d = defs(world);
    let now = game_hours(world);
    let night = tonight(world);
    let at = watch_at(world);
    // The bell: who was told comes; the defaulter never does; a night not set is neglect.
    // (A night slept or waited through is judged all the same.)
    let bell = bell_h(world);
    let due = s
        .nights
        .iter()
        .find(|n| !n.judged && now >= n.night as f64 * 24.0 + bell)
        .cloned();
    if let Some(n) = due {
        let night = n.night;
        let still_night = now < (night + 1) as f64 * 24.0 + dawn_h(world);
        let mut kept = Vec::new();
        let mut defaulted = Vec::new();
        for w in &n.told {
            if *w == d.defaulter {
                defaulted.push(w.clone());
            } else {
                kept.push(w.clone());
            }
        }
        for w in &kept {
            if let Some(at) = at
                && still_night
            {
                errand(world, w, at, "keep the watch", 2.0);
            }
        }
        let day_words = night_words(night - s.term_day);
        let mut st = world.resource_mut::<Constable>();
        if let Some(x) = st.night_mut(night) {
            x.judged = true;
            x.kept = kept.clone();
            x.defaulted = defaulted.clone();
        }
        for w in &defaulted {
            st.fault(ConFault {
                key: format!("watch_{night}_{w}"),
                who: w.clone(),
                kind: "watch".into(),
                fault: format!("was told for the watch on {day_words} and never came"),
                fine: d.fine(),
                state: String::new(),
            });
            st.note(format!("{w} never came to keep the watch"));
        }
        let unset: Vec<String> =
            n.on.iter()
                .filter(|w| !n.told.contains(w))
                .cloned()
                .collect();
        if !unset.is_empty() {
            st.fault(ConFault {
                key: format!("neglect_{night}"),
                who: PLAYER.into(),
                kind: "neglect".into(),
                fault: format!("left the watch unset on {day_words}"),
                fine: d.neglect(),
                state: String::new(),
            });
            st.note(format!("nobody told {} to keep the watch", names(&unset)));
        }
        quest_event(
            world,
            "con_watch_kept",
            "",
            json!({"night": night, "kept": kept, "defaulted": defaulted}),
        );
        facts(world);
        return;
    }
    // The watch greets the constable at the cross, once a night.
    if let Some(n) = s.night(night).cloned()
        && n.judged
        && !n.greeted
        && !n.kept.is_empty()
        && !n.home
        && let (Some(at), Some(me)) = (at, me_at(world))
        && flat(at, me) <= WATCH_M
    {
        let first = n.kept[0].clone();
        let ctx = json!({"who": first, "missing": names(&n.defaulted)});
        if let Some(x) = world.resource_mut::<Constable>().night_mut(night) {
            x.greeted = true;
        }
        let node = if n.defaulted.is_empty() {
            "ConWatchHere"
        } else {
            "ConWatchShort"
        };
        queue(world, vec![say(&first, node, ctx)]);
    }
    // Dawn: the watch goes home.
    for n in s.nights.iter().filter(|n| n.judged && !n.home) {
        if now >= (n.night + 1) as f64 * 24.0 + dawn_h(world) {
            for w in &n.kept {
                dismiss(world, w);
            }
            if let Some(x) = world.resource_mut::<Constable>().night_mut(n.night) {
                x.home = true;
            }
        }
    }
}

// --------------------------------------------------------------------------------- the stocks

/// The speaker is asked for their penny for the stocks: "paid" or "refused".
pub fn penny(world: &mut World, who: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Constable>().clone();
    if !s.serving() {
        return Err("You don't hold the staff.".into());
    }
    if s.stocks != "broken" {
        return Err("The stocks are seen to.".into());
    }
    if !d.houses.iter().any(|h| h == who) {
        return Err(format!("{who} isn't a householder here."));
    }
    if s.asked.iter().any(|h| h == who) {
        return Err(format!("{who} has been asked."));
    }
    let refused = who == d.refuser;
    {
        let mut st = world.resource_mut::<Constable>();
        st.asked.push(who.into());
        if refused {
            st.refused.push(who.into());
            st.fault(ConFault {
                key: format!("stocks_{who}"),
                who: who.into(),
                kind: "stocks".into(),
                fault: "would not pay the penny for the stocks".into(),
                fine: d.fine(),
                state: String::new(),
            });
            st.note(format!("{who} would not pay the penny for the stocks"));
        } else {
            st.pennies += d.penny();
            st.note(format!("{who} paid a penny for the stocks"));
        }
    }
    if !refused {
        give(world, d.penny());
    }
    facts(world);
    quest_event(
        world,
        "con_penny",
        who,
        json!({"paid": !refused, "pennies": world.resource::<Constable>().pennies}),
    );
    Ok(if refused { "refused" } else { "paid" }.into())
}

/// The wright paid for new stocks (up the next morning).
pub fn pay_wright(world: &mut World) -> Result<u64, String> {
    let d = defs(world);
    let s = world.resource::<Constable>().clone();
    if !s.serving() {
        return Err("You don't hold the staff.".into());
    }
    if s.stocks != "broken" {
        return Err("The stocks are seen to.".into());
    }
    let cost = d.cost();
    if crate::arms::have(world) < cost {
        return Err(format!(
            "{cost} chits for the stocks, and you haven't got it."
        ));
    }
    pay(world, cost, &d.wright)?;
    let day = day_of(game_hours(world));
    {
        let mut st = world.resource_mut::<Constable>();
        st.stocks = "paid".into();
        st.paid_day = Some(day);
        st.note(format!("paid {} {cost} chits for new stocks", d.wright));
    }
    facts(world);
    quest_event(world, "con_wright_paid", &d.wright, json!({"cost": cost}));
    Ok(cost)
}

fn stocks_step(world: &mut World) {
    let s = world.resource::<Constable>().clone();
    let Some(paid) = s.paid_day else {
        return;
    };
    if s.stocks != "paid" {
        return;
    }
    let now = game_hours(world);
    if now < (paid + 1) as f64 * 24.0 + MENDED_H {
        return;
    }
    let d = defs(world);
    {
        let mut st = world.resource_mut::<Constable>();
        st.stocks = "mended".into();
        st.note(format!("{} set up new stocks", d.wright));
    }
    facts(world);
    quest_event(world, "con_stocks_mended", &d.wright, json!({}));
}

// ------------------------------------------------------------------------------------ the hue

/// The hue raised now (the places file's day and hour, or the shots' and tests' word).
pub fn raise(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    let h = d.hue.clone();
    if h.is_empty() {
        return Err("no hue in the places files".into());
    }
    if world.resource::<Constable>().hue.raised() {
        return Err("The hue's been raised.".into());
    }
    let now = game_hours(world);
    let at = hue_at(world);
    let heard = matches!((at, me_at(world)), (Some(a), Some(m)) if flat(a, m) <= HEAR_M);
    let ctx = json!({"by": h.by, "on": h.on, "what": h.what, "idle": h.idle});
    {
        let mut s = world.resource_mut::<Constable>();
        s.hue.raised_h = now;
        s.hue.heard = heard;
        if !h.idle.is_empty() {
            s.fault(ConFault {
                key: format!("hue_{}", h.idle),
                who: h.idle.clone(),
                kind: "hue".into(),
                fault: "heard the hue and never turned out".into(),
                fine: d.fine(),
                state: String::new(),
            });
        }
        s.note(format!(
            "{} raised the hue on {}: {} gone",
            h.by, h.on, h.what
        ));
    }
    if let Some(at) = at {
        for w in &h.follow {
            errand(world, w, at, "turn out for the hue", 3.0);
        }
    }
    queue(world, vec![say(&h.by, "ConHueRaised", ctx)]);
    facts(world);
    quest_event(
        world,
        "con_hue_raised",
        &h.by,
        json!({"on": h.on, "what": h.what}),
    );
    Ok(())
}

/// The player asked `who` about the hue.
pub fn ask(world: &mut World, who: &str) {
    let mut s = world.resource_mut::<Constable>();
    if s.hue.open() && !s.hue.asked.iter().any(|x| x == who) {
        s.hue.asked.push(who.into());
        s.version += 1;
    }
}

/// The thing gone turns up where it lay.
pub fn found(world: &mut World) -> bool {
    let h = defs(world).hue;
    {
        let mut s = world.resource_mut::<Constable>();
        if !s.hue.raised() || s.hue.found {
            return false;
        }
        s.hue.found = true;
        s.note(format!("found {}", h.what));
    }
    let ctx = json!({"by": h.by, "on": h.on, "what": h.what});
    let node = if h.rightly() {
        "ConFoundOn"
    } else {
        "ConFoundLost"
    };
    let speaker = if h.rightly() {
        h.on.clone()
    } else {
        h.saw.clone()
    };
    queue(world, vec![say(&speaker, node, ctx)]);
    wrong_out(world);
    facts(world);
    quest_event(world, "con_hue_found", &speaker, json!({"truth": h.truth}));
    true
}

/// The constable's word on the hue: "justly" or "unjustly".
pub fn word(world: &mut World, how: &str) -> Result<bool, String> {
    let d = defs(world);
    let h = d.hue.clone();
    let s = world.resource::<Constable>().clone();
    if !s.serving() {
        return Err("You don't hold the staff.".into());
    }
    if !s.hue.open() {
        return Err("There's no hue to settle.".into());
    }
    let right = match how {
        "justly" => h.rightly(),
        "unjustly" => !h.rightly(),
        other => return Err(format!("no word '{other}'")),
    };
    {
        let mut st = world.resource_mut::<Constable>();
        st.hue.word = how.into();
        st.hue.right = Some(right);
        if how == "unjustly" {
            st.fault(ConFault {
                key: format!("hue_false_{}", h.by),
                who: h.by.clone(),
                kind: "hue_false".into(),
                fault: format!("raised the hue on {} wrongly", h.on),
                fine: d.fine(),
                state: String::new(),
            });
        }
        st.note(format!("you said the hue was raised {how}"));
    }
    if how == "justly" {
        // The stocks if there are stocks; else held for the view.
        let stocks = world.resource::<Constable>().stocks == "mended";
        if stocks && let Some(e) = crate::story::named(world, &h.on) {
            crate::case::tell(
                world,
                WorldEvent {
                    kind: "punished".into(),
                    actor: Some(e),
                    target: None,
                    item: if h.crime.is_empty() {
                        "theft".into()
                    } else {
                        h.crime.clone()
                    },
                    place: String::new(),
                    amount: 0.0,
                },
            );
            let mut st = world.resource_mut::<Constable>();
            st.hue.punished = true;
            st.note(format!("{} put in the stocks", h.on));
        } else {
            world.resource_mut::<Constable>().fault(ConFault {
                key: format!("thief_{}", h.on),
                who: h.on.clone(),
                kind: "thief".into(),
                fault: format!("took {} from {}", h.what, h.by),
                fine: d.fine() * 2,
                state: String::new(),
            });
        }
    }
    wrong_out(world);
    facts(world);
    quest_event(
        world,
        "con_hue_word",
        &h.by,
        json!({"how": how, "right": right}),
    );
    Ok(right)
}

/// A wrong word found out once the thing turns up: the wronged hold it against the constable,
/// and it gets about.
fn wrong_out(world: &mut World) {
    let h = defs(world).hue;
    let s = world.resource::<Constable>().clone();
    if s.hue.wrong_out || !s.hue.found || s.hue.right != Some(false) {
        return;
    }
    let wronged = if s.hue.word == "justly" { &h.on } else { &h.by };
    world.resource_mut::<Constable>().hue.wrong_out = true;
    deed(
        world,
        "slight",
        -2.0,
        "the constable gave the wrong word on the hue",
        wronged,
    );
    let place = place_at(world, &h.at)
        .map(|p| place_holding(world, p))
        .unwrap_or_default();
    crate::rumour::court_word(
        world,
        format!("constable_wrong_{}", h.on),
        "constable_wrong",
        PLAYER,
        &format!("the hue {} raised on {}", h.by, h.on),
        place,
        &[h.by.clone(), h.on.clone()],
    );
    let ctx = json!({"by": h.by, "on": h.on, "what": h.what});
    queue(world, vec![say(wronged, "ConWrongOut", ctx)]);
    world
        .resource_mut::<Constable>()
        .note(format!("{wronged} won't forget the word you gave"));
}

fn hue_step(world: &mut World) {
    let d = defs(world);
    let h = d.hue.clone();
    if h.is_empty() {
        return;
    }
    let s = world.resource::<Constable>().clone();
    if !s.serving() {
        return;
    }
    let now = game_hours(world);
    if !s.hue.raised() {
        let day = s.term_day + h.after_days.max(0);
        let hour = if h.hour > 0.0 { h.hour } else { 10.0 };
        if now >= day as f64 * 24.0 + hour && now < (day + 1) as f64 * 24.0 {
            let _ = raise(world);
        }
        return;
    }
    let me = me_at(world);
    // The thing turns up where it lies, before the word or after it.
    if !s.hue.found
        && s.hue.word != "cold"
        && let (Some(l), Some(m)) = (lies_at(world), me)
        && flat(l, m) <= FOUND_M
    {
        found(world);
    }
    if !s.hue.open() {
        if !s.hue.home && now - s.hue.raised_h >= TURNED_OUT_H {
            for w in &h.follow {
                dismiss(world, w);
            }
            world.resource_mut::<Constable>().hue.home = true;
        }
        return;
    }
    let at = hue_at(world);
    // Not heard: cried again when the constable comes by.
    if !s.hue.heard
        && let (Some(a), Some(m)) = (at, me)
        && flat(a, m) <= HEAR_M
    {
        let ctx = json!({"by": h.by, "on": h.on, "what": h.what});
        world.resource_mut::<Constable>().hue.heard = true;
        queue(world, vec![say(&h.by, "ConHueAgain", ctx)]);
    }
    if !s.hue.came
        && let (Some(a), Some(m)) = (at, me)
        && flat(a, m) <= CAME_M
    {
        world.resource_mut::<Constable>().hue.came = true;
        facts(world);
    }
    if !s.hue.home && now - s.hue.raised_h >= TURNED_OUT_H {
        for w in &h.follow {
            dismiss(world, w);
        }
        world.resource_mut::<Constable>().hue.home = true;
    }
    if now - s.hue.raised_h >= COLD_H && !s.hue.came {
        let mut st = world.resource_mut::<Constable>();
        st.hue.word = "cold".into();
        st.note("the hue went cold: the constable never came".into());
        facts(world);
        quest_event(
            world,
            "con_hue_word",
            &h.by,
            json!({"how": "cold", "right": false}),
        );
    }
}

// ---------------------------------------------------------------------------- the presentments

/// The constable presents the first open fault of `kind`.
pub fn present(world: &mut World, kind: &str) -> Result<ConFault, String> {
    let s = world.resource::<Constable>().clone();
    if !s.presenting || s.presented {
        return Err("The view isn't hearing you now.".into());
    }
    let Some(f) = s.open_fault(kind).cloned() else {
        return Err(format!("Nothing of that kind to present ({kind})."));
    };
    {
        let mut st = world.resource_mut::<Constable>();
        if let Some(x) = st.faults.iter_mut().find(|x| x.key == f.key) {
            x.state = "presented".into();
        }
        st.last = Some(f.clone());
        st.ctx = json!({"who": f.who, "fault": f.fault, "fine": f.fine});
        st.note(format!("you presented {}: {}", f.who, f.fault));
    }
    deed(
        world,
        "slight",
        -1.0,
        "the constable presented them at the view",
        &f.who,
    );
    if f.kind == "thief" {
        world.resource_mut::<Constable>().hue.punished = true;
    }
    facts(world);
    quest_event(
        world,
        "con_presented",
        &f.who,
        json!({"kind": f.kind, "fault": f.fault, "fine": f.fine}),
    );
    Ok(f)
}

/// Nothing more to present: what is left is concealed; the jurors present what they know,
/// and the constable's own faults; the term ends.
pub fn presents_done(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Constable>().clone();
    if !s.presenting || s.presented {
        return;
    }
    // A talk not yet begun has nothing left to hear.
    world
        .resource_mut::<Constable>()
        .queue
        .retain(|x| x.node != "ConPresents" && x.node != "ConCalls");
    let reeve = reeve(world);
    let juror = crate::offices::defs(world)
        .tithings
        .iter()
        .map(|t| t.pledge.clone())
        .find(|p| !p.is_empty() && *p != reeve)
        .unwrap_or_else(|| reeve.clone());
    let mut says = Vec::new();
    let mut known = Vec::new();
    let mut kept = Vec::new();
    for f in s
        .faults
        .iter()
        .filter(|f| f.who != PLAYER && f.state.is_empty())
    {
        let k = crate::rumour::roll(&[&f.key, "known"], 1) < KNOWN_P;
        if k {
            known.push(f.clone());
        } else {
            kept.push(f.clone());
        }
    }
    // The constable's own: nights unset, pennies kept for stocks never built.
    let mut own: Vec<ConFault> = s
        .faults
        .iter()
        .filter(|f| f.who == PLAYER && f.state.is_empty())
        .cloned()
        .collect();
    if s.pennies > 0 && s.stocks == "broken" {
        own.push(ConFault {
            key: "kept_pennies".into(),
            who: PLAYER.into(),
            kind: "kept".into(),
            fault: format!(
                "gathered {} pennies for the stocks, and the stocks stand broken",
                s.pennies
            ),
            fine: s.pennies * d.kept_x(),
            state: String::new(),
        });
    }
    let you = you(world);
    for f in &known {
        let ctx = json!({"who": f.who, "fault": f.fault, "fine": d.conceal(), "you": you});
        says.push(say(&juror, "ConJurorsKnew", ctx));
    }
    for f in &own {
        let ctx = json!({"who": you, "fault": f.fault, "fine": f.fine, "you": you});
        says.push(say(&juror, "ConJurorsOwn", ctx));
    }
    let mut fines = 0;
    {
        let mut st = world.resource_mut::<Constable>();
        for f in st.faults.iter_mut() {
            if known.iter().any(|k| k.key == f.key) {
                f.state = "known".into();
            } else if kept.iter().any(|k| k.key == f.key) {
                f.state = "kept".into();
            } else if f.who == PLAYER && f.state.is_empty() {
                f.state = "presented".into();
            }
        }
        for f in own.iter().filter(|f| f.kind == "kept") {
            st.faults.push(ConFault {
                state: "presented".into(),
                ..f.clone()
            });
            st.stocks = "kept".into();
        }
        st.presented = true;
        st.office = "done".into();
        let n = st.count("presented");
        st.note(format!(
            "the view: {n} presented, {} kept quiet, {} the jurors knew anyway",
            kept.len(),
            known.len()
        ));
    }
    fines += known.len() as u64 * d.conceal();
    fines += own.iter().map(|f| f.fine).sum::<u64>();
    if fines > 0 {
        amerce_me(world, fines);
    }
    if own.iter().any(|f| f.kind == "kept") {
        let place = me_at(world)
            .map(|p| place_holding(world, p))
            .unwrap_or_default();
        let day = day_of(game_hours(world));
        crate::rumour::court_word(
            world,
            format!("constable_kept_{day}"),
            "constable_kept",
            PLAYER,
            "the stocks",
            place,
            std::slice::from_ref(&juror),
        );
    }
    for f in &kept {
        deed(
            world,
            "favour",
            1.0,
            "the constable kept quiet about them at the view",
            &f.who,
        );
    }
    let ctx = json!({"you": you, "instead": d.instead, "fine": fines});
    says.push(say(&reeve, "ConTermDone", ctx));
    queue(world, says);
    // A breath after the talk's last word before the jurors speak.
    let real = real_now(world);
    {
        let mut st = world.resource_mut::<Constable>();
        st.next_say = st.next_say.max(real + SAY_S);
    }
    facts(world);
    quest_event(
        world,
        "con_term_done",
        &reeve,
        json!({"kept": kept.len(), "known": known.len(), "fines": fines}),
    );
}

/// The view's presentments begin (the reeve calls on the constable, then the talk).
pub fn begin_presents(world: &mut World) -> Result<(), String> {
    let reeve = reeve(world);
    let you = you(world);
    {
        let mut s = world.resource_mut::<Constable>();
        if !s.serving() {
            return Err("You don't hold the staff.".into());
        }
        if s.presenting {
            return Err("The view is hearing you.".into());
        }
        s.presenting = true;
        s.note("the view called on the constable to present".into());
    }
    let ctx = json!({"you": you});
    queue(
        world,
        vec![
            say(&reeve, "ConCalls", ctx.clone()),
            say(&reeve, "ConPresents", ctx),
        ],
    );
    Ok(())
}

/// The view of frankpledge's turn for the constable (from [`crate::offices`]): the
/// presentments of a term served, then the choosing. True once this module is done with the
/// view of `day`.
pub fn leet_step(world: &mut World, day: i64, here: bool) -> bool {
    world.get_resource_or_insert_with(Constable::default);
    if defs(world).is_empty() {
        return true;
    }
    let s = world.resource::<Constable>().clone();
    // The last word still in the air (the constable's year done, say): the view's farewell
    // waits for it.
    if !s.queue.is_empty() || real_now(world) < s.next_say {
        return false;
    }
    if s.serving() && s.term_day < day {
        if !s.presenting {
            let _ = begin_presents(world);
            return false;
        }
        if !s.presented {
            // The talk ended without "nothing more": what's left is kept quiet.
            let real = real_now(world);
            if s.talk_real > 0.0 && real - s.talk_real >= 1.0 && !crate::arms::talking(world) {
                presents_done(world);
            }
            return false;
        }
    }
    if s.leet_day != day && eligible(world) {
        let _ = choose(world, here);
        return false;
    }
    if s.pending() && s.term_day == day && s.chosen_here {
        let real = real_now(world);
        let now = game_hours(world);
        let waited = real - s.chosen_real >= ANSWER_S || now - s.chosen_h >= ANSWER_H;
        if !waited || crate::arms::talking(world) {
            return false;
        }
    }
    true
}

fn answer_step(world: &mut World) {
    let s = world.resource::<Constable>();
    if s.pending() && game_hours(world) - s.chosen_h >= ANSWER_DAY_H {
        let _ = answer(world, "serve", "silence");
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Constable::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Constable>().quiet {
        answer_step(world);
        watch_step(world);
        stocks_step(world);
        hue_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("constable", owner, what)`; `what` may carry an argument after a colon
/// ("con_open:watch").
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Constable::default);
    let (what, arg) = what.split_once(':').unwrap_or((what, ""));
    let Some(e) = owner else {
        return global(world, what, arg);
    };
    let me = crate::case::name_of(world, e);
    if me.is_empty() {
        return global(world, what, arg);
    }
    let d = defs(world);
    let s = world.resource::<Constable>().clone();
    let night = tonight(world);
    match what {
        "is_con_reeve" => json!(me == reeve(world)),
        "is_con_wright" => json!(me == d.wright),
        "is_con_defaulter" => json!(me == d.defaulter),
        "is_con_refuser" => json!(me == d.refuser),
        "con_on_watch" => json!(
            s.serving()
                && s.night(night)
                    .is_some_and(|n| !n.judged && n.on.contains(&me) && !n.told.contains(&me))
        ),
        "con_told_watch" => json!(
            s.serving()
                && s.night(night)
                    .is_some_and(|n| !n.judged && n.told.contains(&me))
        ),
        "con_penny_due" => json!(
            s.serving() && s.stocks == "broken" && d.houses.contains(&me) && !s.asked.contains(&me)
        ),
        "is_hue_by" => json!(me == d.hue.by),
        "is_hue_on" => json!(me == d.hue.on),
        "is_hue_saw" => json!(me == d.hue.saw),
        "con_hue_open" => json!(s.serving() && s.hue.open()),
        "con_asked_me" => json!(s.hue.asked.contains(&me)),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Constable>().clone();
    let night = tonight(world);
    match what {
        "con_office" => json!(s.office),
        "con_serving" => json!(s.serving()),
        "con_pending" => json!(s.pending()),
        "con_you" => json!(you(world)),
        "con_you_cap" => json!(crate::arms::cap(&you(world))),
        "con_reeve" => json!(reeve(world)),
        "con_instead" => json!(if d.instead.is_empty() {
            "another".to_string()
        } else {
            d.instead.clone()
        }),
        "con_excuse" => json!(d.excuse()),
        "con_refuse" => json!(d.refuse()),
        "con_have" => json!(crate::arms::have(world)),
        "con_wright" => json!(d.wright),
        "con_cost" => json!(d.cost()),
        "con_penny" => json!(d.penny()),
        "con_pennies" => json!(s.pennies),
        "con_houses" => json!(d.houses.len()),
        "con_asked" => json!(s.asked.len()),
        "con_refused" => json!(names(&s.refused)),
        "con_stocks" => json!(s.stocks),
        "con_watch_nights" => json!(d.watch_nights()),
        "con_watch_tonight" => json!(s.night(night).map(|n| names(&n.on)).unwrap_or_default()),
        "con_watch_left" => json!(
            s.night(night)
                .map(|n| {
                    let left: Vec<String> =
                        n.on.iter()
                            .filter(|w| !n.told.contains(w))
                            .cloned()
                            .collect();
                    names(&left)
                })
                .unwrap_or_default()
        ),
        "con_watch_first" => json!(d.rota(0).first().cloned().unwrap_or_default()),
        "con_hue" => json!(hue_word(&s)),
        "con_hue_by" => json!(d.hue.by),
        "con_hue_on" => json!(d.hue.on),
        "con_hue_what" => json!(d.hue.what),
        "con_hue_saw" => json!(d.hue.saw),
        "con_hue_idle" => json!(d.hue.idle),
        "con_hue_rightly" => json!(d.hue.rightly()),
        "con_hue_found" => json!(s.hue.found),
        "con_hue_right" => json!(s.hue.right.unwrap_or(false)),
        "con_open" => json!(s.presenting && !s.presented && s.open_fault(arg).is_some()),
        "con_open_n" => json!(s.open_faults()),
        "con_fault" => json!(
            s.open_fault(arg)
                .map(|f| f.fault.clone())
                .unwrap_or_default()
        ),
        "con_fault_who" => json!(s.open_fault(arg).map(|f| f.who.clone()).unwrap_or_default()),
        "con_last_who" => json!(s.last.as_ref().map(|f| f.who.clone()).unwrap_or_default()),
        "con_last_fine" => json!(s.last.as_ref().map(|f| f.fine).unwrap_or(0)),
        "con_who" => json!(s.ctx["who"].as_str().unwrap_or_default()),
        "con_what" => json!(s.ctx["fault"].as_str().unwrap_or_default()),
        "con_missing" => json!(s.ctx["missing"].as_str().unwrap_or_default()),
        "con_fine" => json!(s.ctx["fine"].as_u64().unwrap_or(0)),
        "con_presented" => json!(s.count("presented")),
        "con_kept" => json!(s.count("kept")),
        "con_known" => json!(s.count("known")),
        _ => Json::Null,
    }
}

/// The office as said, for the editor's panel: "constable of the Valley, chosen today".
pub fn office_words(world: &World) -> String {
    let s = world
        .get_resource::<Constable>()
        .cloned()
        .unwrap_or_default();
    match s.office.as_str() {
        "chosen" => "named constable, not yet answered".into(),
        "serving" if s.silent => "constable (said nothing, and so serves)".into(),
        "serving" => "constable of the Valley".into(),
        "excused" => "excused the staff".into(),
        "refused" => "refused the staff, in mercy".into(),
        "done" => "served the year out".into(),
        _ => "not chosen".into(),
    }
}

/// The stocks as they stand: "broken: 5 pennies of 8 gathered".
pub fn stocks_words(world: &World) -> String {
    let s = world
        .get_resource::<Constable>()
        .cloned()
        .unwrap_or_default();
    let d = defs(world);
    match s.stocks.as_str() {
        "broken" => format!(
            "broken: {} of {} houses asked, {} pennies in hand",
            s.asked.len(),
            d.houses.len(),
            s.pennies
        ),
        "paid" => format!("{} paid, the stocks up tomorrow morning", d.wright),
        "mended" => "new stocks at the cross".into(),
        "kept" => "the pennies kept, the stocks still broken".into(),
        _ => "not the constable's to see to yet".into(),
    }
}

/// The hue as it stands, for the panel.
pub fn hue_words(world: &World) -> String {
    let s = world
        .get_resource::<Constable>()
        .cloned()
        .unwrap_or_default();
    let h = defs(world).hue;
    if !s.hue.raised() {
        return "no hue raised".into();
    }
    let base = format!("{} raised the hue on {}: {} gone", h.by, h.on, h.what);
    match s.hue.word.as_str() {
        "justly" | "unjustly" => format!(
            "{base}; you said {}, {}",
            s.hue.word,
            if s.hue.right == Some(true) {
                "rightly"
            } else {
                "wrongly"
            }
        ),
        "cold" => format!("{base}; it went cold"),
        _ if s.hue.found => format!("{base}; found"),
        _ => base,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Constable>() else {
        return json!({"office": "", "nights": [], "faults": [], "notes": []});
    };
    json!({"office": s.office, "term_day": s.term_day, "nights": s.nights,
           "stocks": s.stocks, "pennies": s.pennies, "asked": s.asked, "refused": s.refused,
           "hue": s.hue, "faults": s.faults, "presenting": s.presenting,
           "presented": s.presented, "notes": s.notes})
}

pub fn restore(world: &mut World, saved: Constable) {
    let mut s = world.get_resource_or_insert_with(Constable::default);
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

fn done(r: Result<Json, String>) -> Json {
    match r {
        Ok(v) => v,
        Err(why) => json!({"ok": false, "why": why}),
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Constable>();
    app.register_api(
        "story.constable",
        "The constable's staff. {act: \"choose\", here?} the homage names the player; \
         {act: \"answer\", how: serve|excuse|refuse, by?}; {act: \"set_watch\", who}; \
         {act: \"penny\", who}; {act: \"wright\"} the stocks paid for; {act: \"raise\"} the hue \
         raised now; {act: \"ask\", who}; {act: \"found\"}; {act: \"word\", how: \
         justly|unjustly}; {act: \"presents\"} the view hears the constable now; {act: \
         \"present\", kind}; {act: \"presents_done\"}; {act: \"at\", watch?, hue?, lies?} the \
         shots' places; {act: \"quiet\", quiet}. Returns the state.",
        r#"{"act": "set_watch", "who": "Cobb Marsh"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Constable::default);
            let out = match s("act").as_str() {
                "choose" => {
                    let here = args.get("here").and_then(Json::as_bool).unwrap_or(true);
                    done(choose(world, here).map(|_| json!({"ok": true})))
                }
                "answer" => {
                    let by = if s("by").is_empty() {
                        "talk".to_string()
                    } else {
                        s("by")
                    };
                    done(answer(world, &s("how"), &by).map(|h| json!({"ok": true, "how": h})))
                }
                "set_watch" => {
                    done(set_watch(world, &s("who")).map(|n| json!({"ok": true, "left": n})))
                }
                "penny" => done(penny(world, &s("who")).map(|h| json!({"ok": true, "how": h}))),
                "wright" => done(pay_wright(world).map(|c| json!({"ok": true, "cost": c}))),
                "raise" => done(raise(world).map(|_| json!({"ok": true}))),
                "ask" => {
                    ask(world, &s("who"));
                    json!({"ok": true})
                }
                "found" => json!({"ok": found(world)}),
                "word" => done(word(world, &s("how")).map(|r| json!({"ok": true, "right": r}))),
                "presents" => done(begin_presents(world).map(|_| json!({"ok": true}))),
                "present" => done(present(world, &s("kind")).map(|f| {
                    json!({"ok": true,
                    "who": f.who, "fine": f.fine})
                })),
                "presents_done" => {
                    presents_done(world);
                    json!({"ok": true})
                }
                "at" => {
                    let mut p = world
                        .get_resource::<ConPlaces>()
                        .cloned()
                        .unwrap_or_default();
                    for (key, slot) in [
                        ("watch", &mut p.watch),
                        ("hue", &mut p.hue),
                        ("lies", &mut p.lies),
                    ] {
                        if args.get(key).is_some() {
                            *slot = point(args.get(key));
                        }
                    }
                    world.insert_resource(p);
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Constable>().quiet = q;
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
