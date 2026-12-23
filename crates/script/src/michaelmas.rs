//! Michaelmas: the reeve's account, the choosing of the reeve and the hiring fair (Round 74,
//! research §80).
//!
//! The manor's year ran from Michaelmas to Michaelmas, and at Michaelmas the reeve rendered
//! the account: what the reeve was charged with and what they had spent, checked by the lord's auditor
//! against the tallies, for the reeve might not "buy, sell, receive, or deliver anything
//! unless by tally and good witness", and the hayward was to "tally with the reeve all the
//! seed, and boon-work, and customs, and labor" (the Seneschaucy). A split tally keeps its two
//! halves apart, and only the true halves fit: a notch cut in one shows missing on the other.
//! The old reeve stepped down quit (Brough Sowerby, 1424-5: "recessit quietus") or owing; and
//! because the villeins "elect as reeve such a one as they will answer for", a reeve who could
//! not pay was paid for by the vill that chose them (Redgrave 1260, the Stoneleigh custumal).
//! The homage named two or three and the lord took one, "the better" (Worfield 1393, Downham
//! 1378, Coltishall 1309), and a holder of "not sufficient property" was turned down (Wakefield
//! 1316). Then the hiring: servants were to "serve by a whole year ... and not by the day",
//! hired "in a common place and not privy" at the wages of the old year (the Statute of
//! Labourers 1351), and at the fairs they stood with the tokens of their trades, a shepherd's
//! crook, a carter's whip-cord round the hat, a maid's mop, until a handshake and the
//! fasten-penny bound the year and the hired put on ribbons.
//!
//! * **The asking.** For [`MichaelmasDefs::ask_days`] days before, the reeve tells the player
//!   that every house owes suit of court: be there when the auditor sits.
//! * **The day.** The court's folk are sent to each station in turn; a station is reached at
//!   its hour once the auditor (or, with no auditor in the world, the keeper, who reads the
//!   roll) is there, or [`WAIT_H`] late. The player is at it within [`KEEP_M`].
//! * **The stations.** `account` (the reeve's roll read against the hayward's tally: the boon
//!   bread of Round 73 charged at the custom; the player can speak to it, have the tallies
//!   laid together, vouch for the roll, or keep quiet; a roll found false is disallowed, the
//!   reeve can't pay and the vill answers for them, a penny a house), `choose` (the homage
//!   names three and the auditor takes the better; the player can speak for one, or against
//!   one), `fair` (the hiring on the green: the wages proclaimed; a householder offers a
//!   neighbour's carter twice the statute; the gleaner sent off the stubble stands with a mop
//!   head and nobody fastens them), `ribbons` (the hired show their ribbons, the year bound).
//!
//! The places files' `michaelmas` {auditor, reeve, hayward, keeper, foreman, homage [..],
//! constable, day, ask_days, stations [{id, at, kind, name, h}], candidates [..], richest,
//! servants [{who, token, trade}], hirers [..], lure {by, who, from, offer, statute}, seeker,
//! hires_seeker, fasten}. Lines in `michaelmas.yarn` (STAND-IN). Facts: `mc_asked`,
//! `mc_began`, `mc_station`, `mc_kept`, `mc_account`, `mc_reeve`, `mc_lure`, `mc_ash`,
//! `mc_ended`. Save key "michaelmas".

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, entity_of, errand, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const MC_FILE: &str = "dialogue/shared/michaelmas";
/// Barks this far apart (real seconds).
pub const SAY_S: f64 = 2.6;
/// The player is at a station this near it (m).
pub const KEEP_M: f64 = 30.0;
/// The player hears a station's words this near (m).
pub const HEAR_M: f64 = 60.0;
/// A station is reached once its leader is this near it (m)...
pub const ARRIVE_M: f64 = 12.0;
/// ... or this long after its hour, whoever is there (hours).
pub const WAIT_H: f64 = 0.5;
/// A station this long past its hour passes without anyone hearing (hours).
pub const LATE_H: f64 = 1.5;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A station of the day: `kind` account, choose, fair or ribbons; `h` its hour.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct McStation {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub name: String,
    pub h: f64,
}

/// A servant standing at the fair with the token of their trade.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Servant {
    pub who: String,
    pub token: String,
    pub trade: String,
}

/// The householder (`by`) who offers `who`, the servant of `from`, `offer` shillings the
/// year, the statute's `statute`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lure {
    pub by: String,
    pub who: String,
    pub from: String,
    pub offer: u64,
    pub statute: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MichaelmasDefs {
    pub auditor: String,
    pub reeve: String,
    pub hayward: String,
    pub keeper: String,
    pub foreman: String,
    pub homage: Vec<String>,
    pub constable: String,
    pub day: i64,
    pub ask_days: i64,
    pub stations: Vec<McStation>,
    pub candidates: Vec<String>,
    pub richest: String,
    pub servants: Vec<Servant>,
    pub hirers: Vec<String>,
    pub lure: Lure,
    pub seeker: String,
    pub hires_seeker: String,
    pub fasten: u64,
}

impl MichaelmasDefs {
    pub fn is_empty(&self) -> bool {
        self.reeve.is_empty() || self.stations.is_empty()
    }

    /// A later places file's michaelmas replaces an earlier one.
    pub fn extend(&mut self, o: MichaelmasDefs) {
        if !o.is_empty() {
            *self = o;
        }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 2 }
    }

    pub fn fasten(&self) -> u64 {
        self.fasten.max(1)
    }

    pub fn station(&self, kind: &str) -> Option<&McStation> {
        self.stations.iter().find(|s| s.kind == kind)
    }

    /// The hour of station `kind`, or `or`.
    pub fn h(&self, kind: &str, or: f64) -> f64 {
        self.station(kind).map(|s| s.h).unwrap_or(or)
    }

    /// The first candidate the homage names besides the old reeve (the honest holder).
    pub fn holder(&self) -> String {
        self.candidates.first().cloned().unwrap_or_default()
    }

    /// The second (the poor one, whom the vill would answer for).
    pub fn poor(&self) -> String {
        self.candidates.get(1).cloned().unwrap_or_default()
    }

    /// Who goes to a station of `kind`.
    pub fn folk(&self, kind: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |w: &String| {
            if !w.is_empty() && !out.contains(w) {
                out.push(w.clone());
            }
        };
        if matches!(kind, "fair" | "ribbons") {
            add(&self.auditor);
            add(&self.reeve);
            add(&self.constable);
            for s in &self.servants {
                add(&s.who);
            }
            add(&self.seeker);
            for h in &self.hirers {
                add(h);
            }
            add(&self.lure.by);
            add(&self.lure.from);
            add(&self.lure.who);
            return out;
        }
        for w in [
            &self.auditor,
            &self.reeve,
            &self.hayward,
            &self.keeper,
            &self.foreman,
        ] {
            add(w);
        }
        for w in &self.homage {
            add(w);
        }
        for w in &self.candidates {
            add(w);
        }
        add(&self.richest);
        out
    }

    /// Everyone who has a part in the day.
    pub fn everyone(&self) -> Vec<String> {
        let mut out = self.folk("account");
        for w in self.folk("fair") {
            if !out.contains(&w) {
                out.push(w);
            }
        }
        out
    }

    pub fn token_of(&self, who: &str) -> Option<&Servant> {
        self.servants.iter().find(|s| s.who == who)
    }
}

pub fn defs(world: &World) -> MichaelmasDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.michaelmas.clone())
        .unwrap_or_default()
}

/// Where the shots put the stations (by id).
#[derive(Resource, Clone, Debug, Default)]
pub struct MichaelmasPlaces {
    pub stations: BTreeMap<String, DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Michaelmas {
    /// The reeve told the player to be at the court (the quest's start).
    pub asked: bool,
    /// The court sat.
    pub began: bool,
    /// The next station to be reached, and how many the folk were sent on to.
    pub next: usize,
    pub sent: usize,
    /// The stations reached, and those the player was at.
    pub reached: Vec<String>,
    pub kept: Vec<String>,
    /// The station kind whose talk waits for the barks (and any talk) to end.
    pub pending: String,
    /// "", "true" (the tallies fit), "found" (the roll found false), "vouched" (false, and the
    /// player swore to it), "quiet" (false, and the player said nothing), "passed" (false, and
    /// the player wasn't there).
    pub account: String,
    /// What was disallowed (pennies), and whether the vill answered for the reeve.
    pub owed: u64,
    pub vill_paid: bool,
    /// The three the homage named, and the one the auditor took; how ("again", "better",
    /// "holder", "poor", "struck", "homage").
    pub named: Vec<String>,
    pub reeve: String,
    pub chose: String,
    /// "", "seen", "statute", "constable", "sold", "passed".
    pub lure: String,
    /// "", "seen", "you", "corin", "orm", "unhired", "passed".
    pub ash: String,
    /// Who wore the ribbons at the end (hired this Michaelmas).
    pub hired: Vec<String>,
    pub ended: bool,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub quiet: bool,
    /// The words not yet said held back (the shots: one bark at a time, each caught in the
    /// air).
    #[serde(skip)]
    pub held: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Michaelmas {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// The roll was false and stood.
    pub fn false_stood(&self) -> bool {
        matches!(self.account.as_str(), "vouched" | "quiet" | "passed")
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
    let mut s = world.resource_mut::<Michaelmas>();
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

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<Michaelmas>();
        if s.queue.is_empty() || real < s.next_say || s.held {
            return;
        }
        s.queue[0].clone()
    };
    // Barks wait for the talk the player is in to end.
    if crate::arms::talking(world) {
        return;
    }
    {
        let mut s = world.resource_mut::<Michaelmas>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": MC_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn pos_named(world: &mut World, who: &str) -> Option<DVec3> {
    entity_of(world, who).and_then(|e| pos_of(world, e))
}

/// Where station `i` is (the shots' place for it, else its place in the places files).
pub fn station_at(world: &mut World, i: usize) -> Option<DVec3> {
    let d = defs(world);
    let st = d.stations.get(i)?;
    if let Some(p) = world
        .get_resource::<MichaelmasPlaces>()
        .and_then(|p| p.stations.get(&st.id).copied())
    {
        return Some(p);
    }
    place_at(world, &st.at)
}

fn you(world: &mut World) -> String {
    crate::offices::you(world)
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

fn now_day_hour(world: &World) -> (i64, f64) {
    let now = game_hours(world);
    (day_of(now), hour_of(now))
}

/// Who reads the roll and lays the tallies: the lord's auditor, or with no auditor in the
/// world, the keeper (who reads the custumal too).
pub fn reader(world: &mut World) -> String {
    let d = defs(world);
    if !d.auditor.is_empty() && alive(world, &d.auditor) {
        d.auditor
    } else {
        d.keeper
    }
}

/// The days the reeve tells the player of the court (before it, not yet told).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let s = world.get_resource::<Michaelmas>();
    let done = s.is_some_and(|s| s.asked || s.began || s.ended);
    !done && day >= d.day - d.ask_days() && day <= d.day
}

// ------------------------------------------------------------------- what the boon left

/// The boon's bread on the reeve's roll: (charged at the custom, on the hayward's foil).
/// Round 73's harvest: the bread was sent for when the custumal was read or the reapers
/// struck; otherwise the reapers ate what was baked and the roll still charges the custom.
pub fn loaves(world: &World) -> (u64, u64) {
    let h = crate::harvest::defs(world);
    if h.is_empty() || h.loaves.per == 0 {
        return (0, 0);
    }
    let n = h.hands().len() as u64;
    let per = h.loaves.per;
    let charged = (n * h.loaves.custom).div_ceil(per);
    let baked = (n * h.loaves.baked).div_ceil(per);
    let sent = world
        .get_resource::<crate::harvest::Harvest>()
        .is_some_and(|s| matches!(s.meal.as_str(), "custom" | "struck"));
    (charged, if sent { charged } else { baked })
}

/// The reeve's roll is true: the notches on the stock and the foil are the same.
pub fn honest(world: &World) -> bool {
    let (charged, foil) = loaves(world);
    charged == foil
}

/// The player ate at the boon (was at its meal) and the bread was short.
pub fn ate_short(world: &World) -> bool {
    let h = crate::harvest::defs(world);
    let Some(meal) = h.station("meal") else {
        return false;
    };
    !honest(world)
        && world
            .get_resource::<crate::harvest::Harvest>()
            .is_some_and(|s| s.kept.contains(&meal.id))
}

/// The player saw the shrine's sheaves in the richest holder's cart at the harvest.
pub fn saw_tithe(world: &World) -> bool {
    let d = defs(world);
    let h = crate::harvest::defs(world);
    let Some(st) = h.station("tithe") else {
        return false;
    };
    !d.richest.is_empty()
        && h.tithe.who == d.richest
        && world
            .get_resource::<crate::harvest::Harvest>()
            .is_some_and(|s| s.kept.contains(&st.id))
}

/// The seeker was sent off the stubble at the gleaning (Round 73).
pub fn sent_off(world: &World) -> bool {
    let d = defs(world);
    let h = crate::harvest::defs(world);
    !d.seeker.is_empty()
        && h.able == d.seeker
        && world
            .get_resource::<crate::harvest::Harvest>()
            .is_some_and(|s| s.glean == "turned_out")
}

fn facts(world: &mut World) {
    let s = world.resource::<Michaelmas>().clone();
    set_fact(world, "mc_asked", json!(s.asked));
    set_fact(world, "mc_began", json!(s.began));
    set_fact(
        world,
        "mc_station",
        json!(s.reached.last().cloned().unwrap_or_default()),
    );
    set_fact(world, "mc_kept", json!(s.kept.len()));
    set_fact(world, "mc_account", json!(s.account));
    set_fact(world, "mc_reeve", json!(s.reeve));
    set_fact(world, "mc_chose", json!(s.chose));
    set_fact(world, "mc_lure", json!(s.lure));
    set_fact(world, "mc_ash", json!(s.ash));
    set_fact(world, "mc_ended", json!(s.ended));
}

// ------------------------------------------------------------------------------- the asking

pub fn ask(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    if d.is_empty() {
        return Err("There's no court to keep here.".into());
    }
    let s = world.resource::<Michaelmas>().clone();
    if s.asked {
        return Err("You said you'd be there.".into());
    }
    if s.ended {
        return Err("Michaelmas is past.".into());
    }
    {
        let mut s = world.resource_mut::<Michaelmas>();
        s.asked = true;
        s.note(format!(
            "{} told you to be at the Michaelmas court",
            d.reeve
        ));
    }
    facts(world);
    quest_event(world, "mc_asked", &d.reeve, json!({"day": d.day}));
    Ok(())
}

// ---------------------------------------------------------------------------------- the day

/// The folk sent on to station `i`.
fn send(world: &mut World, i: usize) {
    let d = defs(world);
    world.resource_mut::<Michaelmas>().sent = i + 1;
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let Some(at) = station_at(world, i) else {
        return;
    };
    for (k, who) in d.folk(&st.kind).iter().enumerate() {
        errand(world, who, at, "michaelmas", 1.5 + (k % 6) as f64 * 0.9);
    }
}

fn day_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<Michaelmas>().clone();
    let Some(st) = d.stations.get(s.next).cloned() else {
        return;
    };
    let i = s.next;
    // Its day went by: the station passes without the player.
    if day > d.day {
        reach(world, i, true);
        return;
    }
    if day != d.day {
        return;
    }
    let talking = crate::arms::talking(world);
    if s.sent <= i {
        let ready = hour >= st.h - 1.0 && (s.pending.is_empty() && !talking || hour >= st.h);
        if ready {
            send(world, i);
        }
    }
    if hour < st.h {
        return;
    }
    let late = hour >= st.h + LATE_H;
    let at = station_at(world, i);
    let lead_name = reader(world);
    let lead = pos_named(world, &lead_name);
    let there = at.zip(lead).is_some_and(|(a, k)| flat(a, k) <= ARRIVE_M);
    if !late && !there && lead.is_some() && hour < st.h + WAIT_H {
        return;
    }
    // A talk still open waits, unless the station is late.
    if !late && (talking || !world.resource::<Michaelmas>().pending.is_empty()) {
        return;
    }
    if world.resource::<Michaelmas>().sent <= i {
        send(world, i);
    }
    reach(world, i, late);
}

/// Station `i` reached (`late`: its hour went by, so nobody hears and the player wasn't
/// there).
pub fn reach(world: &mut World, i: usize, late: bool) {
    let d = defs(world);
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let at = station_at(world, i);
    let me = me_at(world);
    let near = |m: f64| at.zip(me).is_some_and(|(a, p)| flat(a, p) <= m);
    let kept = !late && near(KEEP_M);
    let hear = !late && near(HEAR_M);
    let reader = reader(world);
    {
        let mut s = world.resource_mut::<Michaelmas>();
        s.next = s.next.max(i + 1);
        s.sent = s.sent.max(i + 1);
        s.reached.push(st.id.clone());
        s.pending.clear();
        if kept {
            s.kept.push(st.id.clone());
        }
        s.version += 1;
    }
    let mut says = Vec::new();
    match st.kind.as_str() {
        "account" => {
            world.resource_mut::<Michaelmas>().began = true;
            says.push(say(&reader, "McOpen"));
            says.push(say(&d.reeve, "McRoll"));
            if kept {
                world.resource_mut::<Michaelmas>().pending = "account".into();
            } else {
                let out = if honest(world) { "true" } else { "passed" };
                settle_account(world, out);
            }
            quest_event(world, "mc_court", &d.reeve, json!({"kept": kept}));
        }
        "choose" => {
            let found = world.resource::<Michaelmas>().account == "found";
            let first = if found {
                d.richest.clone()
            } else {
                d.reeve.clone()
            };
            let named: Vec<String> = std::iter::once(first)
                .chain(d.candidates.iter().cloned())
                .filter(|w| !w.is_empty())
                .collect();
            world.resource_mut::<Michaelmas>().named = named;
            says.push(say(
                &d.foreman,
                if found { "McNamedNew" } else { "McNamed" },
            ));
            if kept && found {
                world.resource_mut::<Michaelmas>().pending = "choose".into();
            } else {
                let how = if found { "better" } else { "again" };
                let who = if found {
                    d.richest.clone()
                } else {
                    d.reeve.clone()
                };
                take(world, &who, how);
                says.push(say(
                    &reader,
                    if found {
                        "McTakenBetter"
                    } else {
                        "McTakenAgain"
                    },
                ));
            }
        }
        "fair" => {
            says.push(say(&reader, "McWages"));
            says.push(say(&d.lure.by, "McLure"));
            says.push(say(&d.lure.from, "McTwice"));
            if kept {
                {
                    let mut s = world.resource_mut::<Michaelmas>();
                    s.lure = "seen".into();
                    s.pending = "lure".into();
                    s.version += 1;
                }
                quest_event(world, "mc_fair", &d.seeker, json!({}));
            } else {
                settle_lure(world, "passed");
                settle_ash(world, "passed");
            }
        }
        "ribbons" => {
            // A talk the player never finished at the fair settles as it stands.
            {
                let s = world.resource::<Michaelmas>().clone();
                if matches!(s.lure.as_str(), "" | "seen") {
                    settle_lure(world, "passed");
                }
                if matches!(s.ash.as_str(), "" | "seen") {
                    settle_ash(world, "passed");
                }
            }
            // The rest of the servants fastened through the afternoon at the statute's wages.
            let rest: Vec<String> = d
                .servants
                .iter()
                .map(|sv| sv.who.clone())
                .filter(|w| *w != d.lure.who && !w.is_empty())
                .collect();
            {
                let mut s = world.resource_mut::<Michaelmas>();
                let mut new = Vec::new();
                for w in rest {
                    if !s.hired.contains(&w) {
                        s.hired.push(w.clone());
                        new.push(w);
                    }
                }
                if !new.is_empty() {
                    let line = format!(
                        "{} fastened for the year at the statute's wages",
                        new.join(", ")
                    );
                    s.note(line);
                }
            }
            let s = world.resource::<Michaelmas>().clone();
            if s.hired.contains(&d.seeker) {
                says.push(say(&d.seeker, "McRibbons"));
            }
            says.push(say(&d.foreman, "McYear"));
            end_day(world);
        }
        _ => {}
    }
    if hear {
        queue(world, says);
    }
    if late && st.kind == "ribbons" {
        end_day(world);
    }
    if i + 1 >= d.stations.len() {
        end_day(world);
        for w in d.everyone() {
            dismiss(world, &w);
        }
    }
    facts(world);
}

fn end_day(world: &mut World) {
    let d = defs(world);
    {
        let s = world.resource::<Michaelmas>().clone();
        if s.ended {
            return;
        }
        if matches!(s.lure.as_str(), "" | "seen") {
            settle_lure(world, "passed");
        }
        if matches!(s.ash.as_str(), "" | "seen") {
            settle_ash(world, "passed");
        }
        if s.reeve.is_empty() {
            let found = s.account == "found";
            let who = if found {
                d.richest.clone()
            } else {
                d.reeve.clone()
            };
            take(world, &who, if found { "better" } else { "again" });
        }
    }
    let kept = {
        let mut s = world.resource_mut::<Michaelmas>();
        s.ended = true;
        let kept = s.kept.len();
        let line = format!(
            "Michaelmas kept: {} reeve for the year; you were at {kept} of {} stations",
            s.reeve,
            d.stations.len()
        );
        s.note(line);
        kept
    };
    if kept > 0 {
        deed(
            world,
            "good",
            1.0,
            "kept suit of court at Michaelmas",
            &d.foreman,
        );
    }
    facts(world);
    quest_event(world, "mc_ended", &d.foreman, json!({"kept": kept}));
}

/// The station's talk starts once its barks are said (and any other talk is over).
fn pending_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Michaelmas>().clone();
    if s.pending.is_empty() || !s.queue.is_empty() || crate::arms::talking(world) {
        return;
    }
    let reader = reader(world);
    let (node, owner) = match s.pending.as_str() {
        "account" => ("McAccount", reader),
        "choose" => ("McChoose", reader),
        "lure" => ("McLureTalk", d.lure.from.clone()),
        "ash" => ("McAsh", d.seeker.clone()),
        _ => ("", String::new()),
    };
    world.resource_mut::<Michaelmas>().pending.clear();
    if node.is_empty() || !alive(world, &owner) || !has_api(world, "story.start") {
        // Nobody to put it to: it settles as it stands.
        match s.pending.as_str() {
            "account" => {
                let out = if honest(world) { "true" } else { "quiet" };
                settle_account(world, out);
            }
            "choose" => {
                take(world, &d.richest, "better");
            }
            "lure" => settle_lure(world, "sold"),
            "ash" => settle_ash(world, "unhired"),
            _ => {}
        }
        facts(world);
        return;
    }
    let _ = call_api(
        world,
        "story.start",
        json!({"path": MC_FILE, "node": node, "owner": owner}),
    );
}

// ------------------------------------------------------------------------- the account

/// The account settled `out` (see [`Michaelmas::account`]).
fn settle_account(world: &mut World, out: &str) {
    let d = defs(world);
    let (charged, foil) = loaves(world);
    let short = charged.saturating_sub(foil);
    {
        let mut s = world.resource_mut::<Michaelmas>();
        s.account = out.into();
        let line = match out {
            "true" => format!(
                "{}'s roll and {}'s tally fit, notch for notch: {} stepped down quit",
                d.reeve, d.hayward, d.reeve
            ),
            "found" => format!(
                "the boon bread on {}'s roll ({charged} loaves) and {}'s tally ({foil}) don't \
                 fit: {short} disallowed, and the vill answered for the reeve",
                d.reeve, d.hayward
            ),
            "vouched" => format!(
                "you swore to {}'s roll, {short} loaves of boon bread that were never baked",
                d.reeve
            ),
            "quiet" => format!(
                "you held your tongue, and {}'s roll stood, {short} loaves of boon bread that \
                 were never baked",
                d.reeve
            ),
            _ => format!("the Michaelmas court sat, and {}'s roll stood", d.reeve),
        };
        s.note(line);
        if out == "found" {
            s.owed = short;
        }
    }
    facts(world);
    // The quests follow the account only if the player heard it.
    let kept = d
        .station("account")
        .is_some_and(|st| world.resource::<Michaelmas>().kept.contains(&st.id));
    if kept {
        quest_event(world, "mc_account", &d.reeve, json!({"how": out}));
    }
}

/// At the account: `how` speak (the player ate the short bread), tally (the hayward's foil
/// laid to the reeve's stock), vouch (the roll is right), or quiet.
pub fn account(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Michaelmas>().clone();
    let met = d
        .station("account")
        .is_some_and(|st| s.reached.contains(&st.id));
    if !met || !s.account.is_empty() {
        return Err("There's no account to speak to.".into());
    }
    let true_roll = honest(world);
    let reader = reader(world);
    let out = match how {
        "speak" => {
            if !ate_short(world) {
                return Err("You didn't eat at the boon.".into());
            }
            "found"
        }
        "tally" => {
            if true_roll {
                deed(
                    world,
                    "bad",
                    1.0,
                    "had the reeve's tallies laid together",
                    &d.reeve,
                );
                "true"
            } else {
                "found"
            }
        }
        "vouch" => {
            if true_roll {
                deed(world, "good", 1.0, "spoke for the reeve's roll", &d.reeve);
                "true"
            } else {
                deed(
                    world,
                    "bad",
                    1.0,
                    "swore to the reeve's roll over the boon bread",
                    &d.foreman,
                );
                deed(world, "good", 1.0, "swore to the reeve's roll", &d.reeve);
                "vouched"
            }
        }
        "quiet" => {
            if true_roll {
                "true"
            } else {
                "quiet"
            }
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    if out == "found" {
        deed(
            world,
            "good",
            1.0,
            "brought out the short boon bread at the account",
            &d.foreman,
        );
        deed(
            world,
            "bad",
            2.0,
            "had the reeve's roll disallowed",
            &d.reeve,
        );
        // The vill that chose the reeve answers for what they can't pay: a penny a house.
        let paid = pay(world, 1, &reader).is_ok();
        {
            let mut m = world.resource_mut::<Michaelmas>();
            m.vill_paid = true;
            m.note(if paid {
                "you paid your penny with every other house".to_string()
            } else {
                "you owe your penny, with every other house".to_string()
            });
        }
        queue(
            world,
            vec![
                say(&reader, "McNotches"),
                say(&d.reeve, "McCaught"),
                say(&d.foreman, "McPenny"),
            ],
        );
    }
    settle_account(world, out);
    Ok(out.into())
}

// ------------------------------------------------------------------------- the choosing

/// `who` taken as reeve for the year, `how`.
fn take(world: &mut World, who: &str, how: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Michaelmas>();
        if !s.reeve.is_empty() {
            return;
        }
        s.reeve = who.into();
        s.chose = how.into();
        let line = match how {
            "again" => format!("{who} taken as reeve again: a clean roll keeps the office"),
            "better" => format!("{who} taken as reeve, the better of the three: the most land"),
            "holder" => format!("{who} taken as reeve on your word: a yardland, and owes nobody"),
            "poor" => format!("{who} taken as reeve on your word, and the vill answers for them"),
            "struck" => format!(
                "{} struck for the shrine's sheaves; {who} taken as reeve, the better of two",
                d.richest
            ),
            _ => format!("{who} taken as reeve, as the homage left it"),
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "mc_reeve", who, json!({"how": how}));
}

/// The homage named three after a false roll: `how` holder (the honest yardlander), poor
/// (the reapers' spokesman; `pass` the persuasion), struck (the richest named for the
/// shrine's sheaves at the harvest), or homage (the auditor takes the better).
pub fn choose(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Michaelmas>().clone();
    let met = d
        .station("choose")
        .is_some_and(|st| s.reached.contains(&st.id));
    if !met || !s.reeve.is_empty() {
        return Err("The reeve's chosen.".into());
    }
    let reader = reader(world);
    let (who, out) = match (how, pass) {
        ("holder", _) => {
            deed(
                world,
                "good",
                1.0,
                "spoke for them at the choosing",
                &d.holder(),
            );
            (d.holder(), "holder")
        }
        ("poor", true) => {
            deed(
                world,
                "good",
                1.0,
                "spoke for them at the choosing",
                &d.poor(),
            );
            (d.poor(), "poor")
        }
        ("poor", false) => (d.richest.clone(), "better"),
        ("struck", _) => {
            if !saw_tithe(world) {
                return Err("You saw nothing at the harvest.".into());
            }
            deed(
                world,
                "bad",
                2.0,
                "named their hidden sheaves before the auditor",
                &d.richest,
            );
            deed(
                world,
                "good",
                1.0,
                "named the shrine's hidden sheaves",
                &d.keeper,
            );
            (d.holder(), "struck")
        }
        ("homage", _) => (d.richest.clone(), "better"),
        _ => return Err(format!("No such answer: {how}.")),
    };
    take(world, &who, out);
    let node = match out {
        "holder" | "struck" => "McTakenHolder",
        "poor" => "McTakenPoor",
        _ => "McTakenBetter",
    };
    queue(world, vec![say(&reader, node)]);
    Ok(out.into())
}

// ----------------------------------------------------------------------------- the fair

fn settle_lure(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Michaelmas>();
        s.lure = out.into();
        let l = &d.lure;
        let line = match out {
            "statute" | "constable" => format!(
                "{} kept {} at the statute's {} shillings; {} offered {} and was stopped",
                l.from, l.who, l.statute, l.by, l.offer
            ),
            "sold" => format!(
                "{} went to {} for {} shillings, twice the statute, and {} lost their carter",
                l.who, l.by, l.offer, l.from
            ),
            _ => format!("{} went to {} for {} shillings", l.who, l.by, l.offer),
        };
        s.note(line);
        // Kept or sold, the carter is fastened for the year.
        let hired = l.who.clone();
        if !hired.is_empty() && !s.hired.contains(&hired) {
            s.hired.push(hired);
        }
    }
    facts(world);
    quest_event(world, "mc_lure", &d.lure.by, json!({"how": out}));
}

/// The carter lured over the statute: `how` statute (the player's staff), constable (the
/// constable called), or sold (it's the carter's year to sell).
pub fn lure(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Michaelmas>().lure != "seen" {
        return Err("Nobody's bargaining.".into());
    }
    let out = match how {
        "statute" => {
            if !crate::shrine_ale::constable(world) {
                return Err("You're not the constable.".into());
            }
            deed(
                world,
                "bad",
                1.0,
                "held them to the statute wage",
                &d.lure.by,
            );
            deed(
                world,
                "good",
                1.0,
                "kept their carter at the fair",
                &d.lure.from,
            );
            queue(world, vec![say(&d.lure.by, "McStatute")]);
            "statute"
        }
        "constable" => {
            if d.constable.is_empty() || !alive(world, &d.constable) {
                return Err("There's no constable here.".into());
            }
            deed(
                world,
                "bad",
                1.0,
                "called the constable on their bargain",
                &d.lure.by,
            );
            deed(
                world,
                "good",
                1.0,
                "kept their carter at the fair",
                &d.lure.from,
            );
            queue(
                world,
                vec![
                    say(&d.constable, "McConstable"),
                    say(&d.lure.by, "McStatute"),
                ],
            );
            "constable"
        }
        "sold" => {
            deed(
                world,
                "good",
                1.0,
                "let them strike their bargain",
                &d.lure.by,
            );
            queue(world, vec![say(&d.lure.who, "McSold")]);
            "sold"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_lure(world, out);
    // The seeker's turn: the gleaner nobody fastens.
    if !d.seeker.is_empty() && world.resource::<Michaelmas>().ash.is_empty() {
        let mut s = world.resource_mut::<Michaelmas>();
        s.ash = "seen".into();
        s.pending = "ash".into();
        s.version += 1;
    }
    facts(world);
    Ok(out.into())
}

fn settle_ash(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Michaelmas>();
        s.ash = out.into();
        let who = &d.seeker;
        let line = match out {
            "you" => format!("you fastened {who} for the year with a penny"),
            "corin" => format!("{who} went to {} as their carter for the year", d.lure.from),
            "orm" => format!("{} fastened {who} for the year", d.hires_seeker),
            "unhired" => format!("nobody fastened {who}"),
            _ => format!("{who} stood all day with a mop head, and nobody fastened them"),
        };
        s.note(line);
        if matches!(out, "you" | "corin" | "orm") && !s.hired.contains(who) {
            s.hired.push(who.clone());
        }
    }
    facts(world);
    quest_event(world, "mc_ash", &d.seeker, json!({"how": out}));
}

/// The gleaner nobody fastens: `how` you (the player fastens them, a penny), corin (sent to
/// the householder who lost their carter), show (`pass` the persuasion: a householder takes
/// them), or leave.
pub fn ash(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Michaelmas>().ash != "seen" {
        return Err("Nobody's asking you.".into());
    }
    let out = match (how, pass) {
        ("you", _) => {
            pay(world, d.fasten(), &d.seeker)?;
            deed(world, "good", 1.0, "fastened them for the year", &d.seeker);
            queue(world, vec![say(&d.seeker, "McFastened")]);
            "you"
        }
        ("corin", _) => {
            if world.resource::<Michaelmas>().lure != "sold" {
                return Err("Nobody's short a carter.".into());
            }
            deed(
                world,
                "good",
                1.0,
                "found them a place at the fair",
                &d.seeker,
            );
            deed(world, "good", 1.0, "found them a carter", &d.lure.from);
            queue(world, vec![say(&d.lure.from, "McTakeAsh")]);
            "corin"
        }
        ("show", true) => {
            deed(
                world,
                "good",
                1.0,
                "found them a place at the fair",
                &d.seeker,
            );
            queue(world, vec![say(&d.hires_seeker, "McOrmTakes")]);
            "orm"
        }
        ("show", false) | ("leave", _) => {
            if how == "leave" {
                deed(
                    world,
                    "bad",
                    1.0,
                    "left them standing at the fair",
                    &d.seeker,
                );
            }
            "unhired"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_ash(world, out);
    Ok(out.into())
}

// ------------------------------------------------------------------------------ the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Michaelmas::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Michaelmas>().quiet {
        day_step(world);
        pending_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("michaelmas", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Michaelmas::default);
    let (what, arg) = what.split_once(':').unwrap_or((what, ""));
    let Some(e) = owner else {
        return global(world, what, arg);
    };
    let me = crate::case::name_of(world, e);
    if me.is_empty() {
        return global(world, what, arg);
    }
    let d = defs(world);
    match what {
        "is_mc_reeve" => json!(!d.reeve.is_empty() && d.reeve == me),
        "is_mc_hayward" => json!(!d.hayward.is_empty() && d.hayward == me),
        "is_mc_servant" => json!(d.token_of(&me).is_some() || d.seeker == me),
        "is_mc_seeker" => json!(!d.seeker.is_empty() && d.seeker == me),
        "is_mc_homage" => json!(d.homage.contains(&me) || d.foreman == me),
        "mc_token" => json!(d.token_of(&me).map(|s| s.token.clone()).unwrap_or_default()),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, _arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Michaelmas>().clone();
    let (day, _) = now_day_hour(world);
    let (charged, foil) = loaves(world);
    let hour = |h: f64| h.floor() as i64;
    match what {
        "mc_asking" => json!(asking(world)),
        "mc_asked" => json!(s.asked),
        "mc_court_day" => json!(day == d.day && !s.ended),
        "mc_ended" => json!(s.ended),
        "mc_auditor" => json!(reader(world)),
        "mc_old_reeve" => json!(d.reeve),
        "mc_hayward" => json!(d.hayward),
        "mc_keeper" => json!(d.keeper),
        "mc_foreman" => json!(d.foreman),
        "mc_constable" => json!(d.constable),
        "mc_you" => json!(you(world)),
        "mc_court_h" => json!(hour(d.h("account", 9.0))),
        "mc_fair_h" => json!(hour(d.h("fair", 14.0))),
        "mc_charged" => json!(charged),
        "mc_foil" => json!(foil),
        "mc_short" => json!(charged.saturating_sub(foil)),
        "mc_honest" => json!(charged == foil),
        "mc_ate_short" => json!(ate_short(world)),
        "mc_saw_tithe" => json!(saw_tithe(world)),
        "mc_account" => json!(s.account),
        "mc_named" => json!(s.named.join(", ")),
        "mc_reeve" => json!(s.reeve),
        "mc_richest" => json!(d.richest),
        "mc_holder" => json!(d.holder()),
        "mc_poor" => json!(d.poor()),
        "mc_is_constable" => json!(crate::shrine_ale::constable(world)),
        "mc_constable_here" => json!(!d.constable.is_empty() && alive(world, &d.constable)),
        "mc_lurer" => json!(d.lure.by),
        "mc_carter" => json!(d.lure.who),
        "mc_master" => json!(d.lure.from),
        "mc_offer" => json!(d.lure.offer),
        "mc_statute" => json!(d.lure.statute),
        "mc_lure" => json!(s.lure),
        "mc_seeker" => json!(d.seeker),
        "mc_hires_seeker" => json!(d.hires_seeker),
        "mc_sent_off" => json!(sent_off(world)),
        "mc_ash" => json!(s.ash),
        "mc_fasten" => json!(d.fasten()),
        "mc_kept_n" => json!(s.kept.len()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Michaelmas>() else {
        return json!({"reached": [], "kept": [], "notes": []});
    };
    let (charged, foil) = loaves(world);
    json!({"asked": s.asked, "began": s.began, "next": s.next, "sent": s.sent,
           "reached": s.reached, "kept": s.kept, "pending": s.pending, "account": s.account,
           "owed": s.owed, "vill_paid": s.vill_paid, "named": s.named, "reeve": s.reeve,
           "chose": s.chose, "lure": s.lure, "ash": s.ash, "hired": s.hired,
           "ended": s.ended, "charged": charged, "foil": foil, "notes": s.notes})
}

pub fn restore(world: &mut World, saved: Michaelmas) {
    let mut s = world.get_resource_or_insert_with(Michaelmas::default);
    let (quiet, held) = (s.quiet, s.held);
    *s = saved;
    s.quiet = quiet;
    s.held = held;
    s.version += 1;
}

fn point(v: &Json) -> Option<DVec3> {
    let a = v.as_array()?;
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
    app.init_resource::<Michaelmas>();
    app.register_api(
        "story.michaelmas",
        "Michaelmas: the reeve's account, the choosing and the hiring fair. {act: \"ask\"} the \
         player said they'd keep the court; {act: \"account\", how: speak|tally|vouch|quiet} \
         at the reeve's roll; {act: \"choose\", how: holder|poor|struck|homage, pass} at the \
         choosing; {act: \"lure\", how: statute|constable|sold} at the carter's bargain; \
         {act: \"ash\", how: you|corin|show|leave, pass} for the gleaner nobody fastens; \
         {act: \"reach\"} the next station reached now; {act: \"at\", stations: {id: [x, y, \
         z]}} the shots' places; {act: \"quiet\", quiet}; {act: \"hold\", hold} the words not \
         yet said held back; {act: \"hush\"} dropped. Returns the state.",
        r#"{"act": "account", "how": "tally"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let pass = args.get("pass").and_then(Json::as_bool).unwrap_or(false);
            world.get_resource_or_insert_with(Michaelmas::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world).map(|_| json!({"ok": true}))),
                "account" => {
                    done(account(world, &s("how")).map(|a| json!({"ok": true, "account": a})))
                }
                "choose" => {
                    done(choose(world, &s("how"), pass).map(|c| json!({"ok": true, "chose": c})))
                }
                "lure" => done(lure(world, &s("how")).map(|l| json!({"ok": true, "lure": l}))),
                "ash" => done(ash(world, &s("how"), pass).map(|a| json!({"ok": true, "ash": a}))),
                "reach" => {
                    let i = world.resource::<Michaelmas>().next;
                    if i < defs(world).stations.len() {
                        send(world, i);
                        reach(world, i, false);
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": "Michaelmas is past."})
                    }
                }
                "at" => {
                    let mut p = world
                        .get_resource::<MichaelmasPlaces>()
                        .cloned()
                        .unwrap_or_default();
                    if let Some(m) = args.get("stations").and_then(Json::as_object) {
                        for (id, v) in m {
                            if let Some(at) = point(v) {
                                p.stations.insert(id.clone(), at);
                            }
                        }
                    }
                    world.insert_resource(p);
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Michaelmas>().quiet = q;
                    json!({"ok": true})
                }
                "hold" => {
                    let h = args.get("hold").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Michaelmas>().held = h;
                    json!({"ok": true})
                }
                "hush" => {
                    world.resource_mut::<Michaelmas>().queue.clear();
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
                other => json!({"ok": false, "why": format!("No such act: {other}.")}),
            };
            let mut st = state(world);
            if let (Some(o), Some(m)) = (out.as_object(), st.as_object_mut()) {
                for (k, v) in o {
                    m.insert(k.clone(), v.clone());
                }
            }
            Ok(st)
        },
    );
}
