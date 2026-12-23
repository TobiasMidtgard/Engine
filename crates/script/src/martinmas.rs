//! Martinmas: the pannage, the pinfold, rent day and the slaughter (Round 75, research §81).
//!
//! From Michaelmas to Martinmas the swine went into the lord's wood for the mast, "one pence a
//! year for every pig that uses the wood", and "all pigs must have iron rings placed in their
//! nose" (the Yalding custumal; Earls Colne 1429: "for each pig 4d and each sow 2d and each
//! piglet 1d"). Pigs that went unringed were presented for "rooting up the grazing" and their
//! owners amerced (Earls Colne, 1453), and a beast found where it shouldn't be went to the
//! pinfold until its owner paid the pound loose (the Lancaster glossary). Martinmas was a term
//! day "when rent had to be paid" (Wikipedia, Martinmas), and a tenant who couldn't pay was
//! distrained; a distress had to be reasonable, and an excessive one was amerced by the excess
//! (the Statute of Marlborough 1267, c. 4). Then the slaughter for the winter: "Martilmass
//! Beefe" hung in the chimney, a cow bought between neighbours, the black puddings sent round
//! as gifts (Hone, after Brand); and St Martin, who at the gate of Amiens "divided his cloak
//! into two equal parts, and gave one part to the poor man" (Sulpicius Severus, ch. 3).
//!
//! * **The asking.** For [`MartinmasDefs::ask_days`] days before the pannage, the reeve (the
//!   one Michaelmas chose, Round 74) asks the player to keep the second tally at the wood gate.
//! * **The days.** The folk are sent to each station in turn; a station is reached at its hour
//!   once the reeve (the keeper at the slaughter) is there, or [`WAIT_H`] late. The player is at
//!   it within [`KEEP_M`].
//! * **The stations.** `pannage` (the houses' pigs counted into the wood by tally, a penny a
//!   pig: one house drives more than it pays for, and the player keeps the foil; the poor
//!   house's pigs have no rings, and the hayward would drive them to the pinfold), `rent` (on
//!   Martinmas under the oak: the poor house can't pay if the pinfold or the amercement took its
//!   pennies, or else the old reeve owes the vill what it paid for them at Michaelmas; the reeve
//!   takes a distress, the pig or the plough ox, unless the player pays or wins them grace),
//!   `slaughter` (on the green: the mart cow and the pig, the puddings sent round, and the last
//!   share to the poor house, the reeve, the one distrained, or the player's own fire).
//!
//! The places files' `martinmas` {reeve, hayward, keeper, constable, swineherd, foreman,
//! pannage_day, day, ask_days, stations [{id, at, kind, name, h}], penny, houses [{who, pigs,
//! pays, unringed}], ring_cost, pound_loose, rent, debt, poor, mart [..]}. Lines in
//! `martinmas.yarn` (STAND-IN). Facts: `mt_asked`, `mt_began`, `mt_station`, `mt_kept`,
//! `mt_count`, `mt_rings`, `mt_debtor`, `mt_rent`, `mt_taken`, `mt_share`, `mt_ended`. Save key
//! "martinmas".

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, entity_of, errand, give, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const MT_FILE: &str = "dialogue/shared/martinmas";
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

/// A station: `kind` pannage, rent or slaughter; `h` its hour. The pannage is on
/// [`MartinmasDefs::pannage_day`], the others on Martinmas ([`MartinmasDefs::day`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MtStation {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub name: String,
    pub h: f64,
}

/// A house's pigs at the wood gate: `pigs` driven in, `pays` the pennies it owns to (0: all
/// of them), `unringed` no iron in their snouts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Herd {
    pub who: String,
    pub pigs: u64,
    pub pays: u64,
    pub unringed: bool,
}

impl Herd {
    /// The pigs the house says it drives.
    pub fn says(&self) -> u64 {
        if self.pays > 0 && self.pays < self.pigs {
            self.pays
        } else {
            self.pigs
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MartinmasDefs {
    /// The reeve when no Michaelmas chose one.
    pub reeve: String,
    pub hayward: String,
    pub keeper: String,
    pub constable: String,
    pub swineherd: String,
    pub foreman: String,
    pub pannage_day: i64,
    pub day: i64,
    pub ask_days: i64,
    pub stations: Vec<MtStation>,
    pub penny: u64,
    pub houses: Vec<Herd>,
    pub ring_cost: u64,
    pub pound_loose: u64,
    /// The poor house's Martinmas rent (pennies), and what the old reeve owes the vill.
    pub rent: u64,
    pub debt: u64,
    pub poor: String,
    /// The houses that went in on the mart cow.
    pub mart: Vec<String>,
}

impl MartinmasDefs {
    pub fn is_empty(&self) -> bool {
        self.reeve.is_empty() || self.stations.is_empty()
    }

    /// A later places file's martinmas replaces an earlier one.
    pub fn extend(&mut self, o: MartinmasDefs) {
        if !o.is_empty() {
            *self = o;
        }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 2 }
    }

    pub fn penny(&self) -> u64 {
        self.penny.max(1)
    }

    pub fn station(&self, kind: &str) -> Option<&MtStation> {
        self.stations.iter().find(|s| s.kind == kind)
    }

    pub fn h(&self, kind: &str, or: f64) -> f64 {
        self.station(kind).map(|s| s.h).unwrap_or(or)
    }

    /// The day station `kind` falls on.
    pub fn day_of(&self, kind: &str) -> i64 {
        if kind == "pannage" {
            self.pannage_day
        } else {
            self.day
        }
    }

    /// The house that drives more pigs than it pays for.
    pub fn short(&self) -> Option<&Herd> {
        self.houses.iter().find(|h| h.says() < h.pigs)
    }

    /// The house whose pigs go unringed (the poor house's, as a rule).
    pub fn unringed(&self) -> Option<&Herd> {
        self.houses.iter().find(|h| h.unringed)
    }

    pub fn pigs(&self) -> u64 {
        self.houses.iter().map(|h| h.pigs).sum()
    }

    /// Who goes to a station of `kind` (the reeve is the year's, given).
    pub fn folk(&self, kind: &str, reeve: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |w: &str| {
            if !w.is_empty() && !out.iter().any(|o| o == w) {
                out.push(w.to_string());
            }
        };
        add(reeve);
        match kind {
            "pannage" => {
                add(&self.hayward);
                add(&self.swineherd);
                for h in &self.houses {
                    add(&h.who);
                }
            }
            "rent" => {
                add(&self.keeper);
                add(&self.hayward);
                add(&self.constable);
                add(&self.poor);
                for h in &self.houses {
                    add(&h.who);
                }
            }
            _ => {
                add(&self.keeper);
                add(&self.foreman);
                add(&self.poor);
                for w in &self.mart {
                    add(w);
                }
            }
        }
        out
    }

    pub fn everyone(&self, reeve: &str) -> Vec<String> {
        let mut out = Vec::new();
        for k in ["pannage", "rent", "slaughter"] {
            for w in self.folk(k, reeve) {
                if !out.contains(&w) {
                    out.push(w);
                }
            }
        }
        out
    }
}

pub fn defs(world: &World) -> MartinmasDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.martinmas.clone())
        .unwrap_or_default()
}

/// Where the shots put the stations (by id).
#[derive(Resource, Clone, Debug, Default)]
pub struct MartinmasPlaces {
    pub stations: BTreeMap<String, DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Martinmas {
    /// The reeve asked the player to keep the second tally (the quest's start).
    pub asked: bool,
    /// The pigs went in.
    pub began: bool,
    pub next: usize,
    pub sent: usize,
    /// The stations whose folk went home (once their words were said).
    pub home: usize,
    pub reached: Vec<String>,
    pub kept: Vec<String>,
    /// The talk that waits for the barks (and any talk) to end.
    pub pending: String,
    /// The notches on the reeve's stock and on the player's foil.
    pub stock: u64,
    pub foil: u64,
    /// "", "seen", "true" (every pig notched), "let" (the short house's word taken), "bribed"
    /// (its word taken for a penny), "passed".
    pub count: String,
    /// "", "seen", "rung" (the player paid for the rings), "pinfold" (impounded, pound loose
    /// paid out of the rent), "unringed" (let in, presented at Martinmas), "passed" (the
    /// hayward impounded them without the player), "none" (every snout ringed).
    pub rings: String,
    /// Who can't pay at Martinmas, what they owe (pennies).
    pub debtor: String,
    pub owed: u64,
    /// The beast distrained for it: "", "pig", "ox".
    pub taken: String,
    /// "", "seen", "none" (every house paid), "paid" (the player paid it), "grace" (till
    /// Christmas), "pig" (the pig distrained, a reasonable distress), "ox" (the plough ox,
    /// excessive), "passed" (settled without the player: [`Martinmas::taken`] says what went).
    pub rent: String,
    /// "", "seen", "poor", "debtor", "reeve", "kept", "passed".
    pub share: String,
    pub ended: bool,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub held: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Martinmas {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// A distress taken (the pig or the ox).
    pub fn distrained(&self) -> bool {
        !self.taken.is_empty()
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
    let mut s = world.resource_mut::<Martinmas>();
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
        let s = world.resource::<Martinmas>();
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
        let mut s = world.resource_mut::<Martinmas>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": MT_FILE, "node": next.node, "owner": next.owner}),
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
        .get_resource::<MartinmasPlaces>()
        .and_then(|p| p.stations.get(&st.id).copied())
    {
        return Some(p);
    }
    place_at(world, &st.at)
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

/// The year's reeve: the one Michaelmas chose (Round 74), else the places files'.
pub fn reeve(world: &World) -> String {
    world
        .get_resource::<crate::michaelmas::Michaelmas>()
        .map(|m| m.reeve.clone())
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| defs(world).reeve)
}

/// The old reeve whose roll was found short at Michaelmas, owing the vill its pennies.
pub fn old_reeve_owes(world: &World) -> Option<String> {
    let m = world.get_resource::<crate::michaelmas::Michaelmas>()?;
    if m.account != "found" || !m.vill_paid {
        return None;
    }
    let old = crate::michaelmas::defs(world).reeve;
    (!old.is_empty()).then_some(old)
}

/// The year's reeve is the richest holder (the homage's man at Michaelmas): a hard reeve.
pub fn hard_reeve(world: &World) -> bool {
    let rich = crate::michaelmas::defs(world).richest;
    !rich.is_empty() && reeve(world) == rich
}

/// Who leads station `kind` (is waited for there).
fn leader(world: &World, kind: &str) -> String {
    let d = defs(world);
    if kind == "slaughter" && !d.keeper.is_empty() {
        d.keeper
    } else {
        reeve(world)
    }
}

/// The days the reeve asks the player to the wood gate (before it, not yet asked).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let s = world.get_resource::<Martinmas>();
    let done = s.is_some_and(|s| s.asked || s.began || s.ended);
    !done && day >= d.pannage_day - d.ask_days() && day <= d.pannage_day
}

/// The poor house kept its rent pennies (the rings were bought for its pigs, or it had none
/// unringed).
pub fn poor_can_pay(world: &World) -> bool {
    let d = defs(world);
    let s = world.resource::<Martinmas>();
    d.unringed().is_none() || s.rings == "rung"
}

fn facts(world: &mut World) {
    let s = world.resource::<Martinmas>().clone();
    set_fact(world, "mt_asked", json!(s.asked));
    set_fact(world, "mt_began", json!(s.began));
    set_fact(
        world,
        "mt_station",
        json!(s.reached.last().cloned().unwrap_or_default()),
    );
    set_fact(world, "mt_kept", json!(s.kept.len()));
    set_fact(world, "mt_count", json!(s.count));
    set_fact(world, "mt_rings", json!(s.rings));
    set_fact(world, "mt_debtor", json!(s.debtor));
    set_fact(world, "mt_rent", json!(s.rent));
    set_fact(world, "mt_taken", json!(s.taken));
    set_fact(world, "mt_share", json!(s.share));
    set_fact(world, "mt_ended", json!(s.ended));
}

fn was_at(world: &World, kind: &str) -> bool {
    let d = defs(world);
    d.station(kind)
        .is_some_and(|st| world.resource::<Martinmas>().kept.contains(&st.id))
}

// ------------------------------------------------------------------------------- the asking

pub fn ask(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    if d.is_empty() {
        return Err("There's no pannage here.".into());
    }
    let s = world.resource::<Martinmas>().clone();
    if s.asked {
        return Err("You said you'd be there.".into());
    }
    if s.began || s.ended {
        return Err("The pigs are in the wood already.".into());
    }
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Martinmas>();
        s.asked = true;
        s.note(format!(
            "{reeve} asked you to keep the second tally at the wood gate"
        ));
    }
    facts(world);
    quest_event(world, "mt_asked", &reeve, json!({"day": d.pannage_day}));
    Ok(())
}

// --------------------------------------------------------------------------------- the days

fn send(world: &mut World, i: usize) {
    let d = defs(world);
    world.resource_mut::<Martinmas>().sent = i + 1;
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let Some(at) = station_at(world, i) else {
        return;
    };
    let reeve = reeve(world);
    for (k, who) in d.folk(&st.kind, &reeve).iter().enumerate() {
        errand(world, who, at, "martinmas", 1.5 + (k % 6) as f64 * 0.9);
    }
}

fn day_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<Martinmas>().clone();
    let Some(st) = d.stations.get(s.next).cloned() else {
        return;
    };
    let i = s.next;
    let on = d.day_of(&st.kind);
    // Its day went by: the station passes without the player.
    if day > on {
        reach(world, i, true);
        return;
    }
    if day != on {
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
    let lead_name = leader(world, &st.kind);
    let lead = pos_named(world, &lead_name);
    let there = at.zip(lead).is_some_and(|(a, k)| flat(a, k) <= ARRIVE_M);
    if !late && !there && lead.is_some() && hour < st.h + WAIT_H {
        return;
    }
    if !late && (talking || !world.resource::<Martinmas>().pending.is_empty()) {
        return;
    }
    if world.resource::<Martinmas>().sent <= i {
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
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Martinmas>();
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
        "pannage" => {
            {
                let honest: u64 = d
                    .houses
                    .iter()
                    .filter(|h| h.says() == h.pigs)
                    .map(|h| h.pigs)
                    .sum();
                let mut s = world.resource_mut::<Martinmas>();
                s.began = true;
                s.stock = honest;
                s.foil = honest;
                if d.unringed().is_none() {
                    s.rings = "none".into();
                }
                let line =
                    format!("the pigs counted into the wood at the gate by {reeve}, a penny a pig");
                s.note(line);
            }
            says.push(say(&reeve, "MtGate"));
            says.push(say(&d.swineherd, "MtHorn"));
            if let Some(h) = d.short() {
                says.push(say(&h.who, "MtThree"));
            }
            if kept && d.short().is_some() {
                let mut s = world.resource_mut::<Martinmas>();
                s.count = "seen".into();
                s.pending = "count".into();
            } else {
                settle_count(world, "passed");
                if kept && d.unringed().is_some() {
                    let mut s = world.resource_mut::<Martinmas>();
                    s.rings = "seen".into();
                    s.pending = "rings".into();
                } else if d.unringed().is_some() {
                    settle_rings(world, "passed");
                }
            }
            if kept {
                quest_event(world, "mt_gate", &reeve, json!({}));
            }
        }
        "rent" => {
            // Talks never finished at the gate settle as they stand.
            {
                let s = world.resource::<Martinmas>().clone();
                if matches!(s.count.as_str(), "" | "seen") {
                    settle_count(world, "passed");
                }
                if d.unringed().is_some() && matches!(s.rings.as_str(), "" | "seen") {
                    settle_rings(world, "passed");
                }
            }
            says.push(say(&reeve, "MtRentOpen"));
            let (debtor, owed) = if !poor_can_pay(world) {
                (d.poor.clone(), d.rent)
            } else if let Some(old) = old_reeve_owes(world) {
                (old, d.debt)
            } else {
                (String::new(), 0)
            };
            if world.resource::<Martinmas>().rings == "unringed" {
                says.push(say(&d.hayward, "MtPresent"));
            }
            {
                let mut s = world.resource_mut::<Martinmas>();
                s.debtor = debtor.clone();
                s.owed = owed;
                s.version += 1;
            }
            if debtor.is_empty() {
                settle_rent(world, "none");
                says.push(say(&reeve, "MtAllPaid"));
            } else {
                says.push(say(
                    &debtor,
                    if debtor == d.poor {
                        "MtCantPay"
                    } else {
                        "MtOldReeve"
                    },
                ));
                says.push(say(&reeve, "MtDistrain"));
                if kept {
                    let mut s = world.resource_mut::<Martinmas>();
                    s.rent = "seen".into();
                    s.pending = "distress".into();
                } else {
                    let how = if hard_reeve(world) { "ox" } else { "pig" };
                    take_distress(world, how);
                    world.resource_mut::<Martinmas>().rent = "passed".into();
                }
            }
            if kept {
                // The quest's role: the debtor (the reeve when every house paid).
                let who = if debtor.is_empty() { &reeve } else { &debtor };
                quest_event(world, "mt_rent_day", who, json!({}));
            }
        }
        "slaughter" => {
            {
                let s = world.resource::<Martinmas>().clone();
                if matches!(s.rent.as_str(), "" | "seen") {
                    let how = if hard_reeve(world) { "ox" } else { "pig" };
                    if !s.debtor.is_empty() {
                        take_distress(world, how);
                    }
                    world.resource_mut::<Martinmas>().rent = "passed".into();
                }
            }
            let keeper = leader(world, "slaughter");
            says.push(say(&d.foreman, "MtMart"));
            says.push(say(&keeper, "MtPuddings"));
            if kept {
                let mut s = world.resource_mut::<Martinmas>();
                s.share = "seen".into();
                s.pending = "share".into();
            } else {
                settle_share(world, "passed");
                end_day(world);
            }
            if kept {
                quest_event(world, "mt_slaughter", &d.poor, json!({}));
            }
        }
        _ => {}
    }
    if hear {
        queue(world, says);
    }
    if i + 1 >= d.stations.len() && world.resource::<Martinmas>().share != "seen" {
        end_day(world);
    }
    facts(world);
}

fn end_day(world: &mut World) {
    let d = defs(world);
    let reeve = reeve(world);
    {
        let s = world.resource::<Martinmas>().clone();
        if s.ended {
            return;
        }
        if matches!(s.share.as_str(), "" | "seen") {
            settle_share(world, "passed");
        }
    }
    let kept = {
        let mut s = world.resource_mut::<Martinmas>();
        s.ended = true;
        let kept = s.kept.len();
        let line = format!(
            "Martinmas kept: the beef in the chimney, the rent in the box; you were at {kept} \
             of {} stations",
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
            "kept Martinmas with the vill",
            &d.keeper,
        );
    }
    for w in d.everyone(&reeve) {
        dismiss(world, &w);
    }
    facts(world);
    quest_event(world, "mt_ended", &d.keeper, json!({"kept": kept}));
}

/// A station's folk go home once its words are said, unless the next station is the same day
/// (its errands take them on).
fn home_step(world: &mut World) {
    let d = defs(world);
    let i = {
        let s = world.resource::<Martinmas>();
        if s.home >= s.next || !s.pending.is_empty() || !s.queue.is_empty() {
            return;
        }
        s.home
    };
    if crate::arms::talking(world) {
        return;
    }
    world.resource_mut::<Martinmas>().home = i + 1;
    let Some(st) = d.stations.get(i) else {
        return;
    };
    let same_day = d
        .stations
        .get(i + 1)
        .is_some_and(|n| d.day_of(&n.kind) == d.day_of(&st.kind));
    if same_day {
        return;
    }
    let reeve = reeve(world);
    for w in d.folk(&st.kind, &reeve) {
        dismiss(world, &w);
    }
}

/// The station's talk starts once its barks are said (and any other talk is over).
fn pending_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Martinmas>().clone();
    if s.pending.is_empty() || !s.queue.is_empty() || crate::arms::talking(world) {
        return;
    }
    let reeve = reeve(world);
    let (node, owner) = match s.pending.as_str() {
        "count" => ("MtCount", reeve.clone()),
        "rings" => ("MtRings", d.hayward.clone()),
        "distress" => ("MtDistress", reeve.clone()),
        "share" => ("MtShare", leader(world, "slaughter")),
        _ => ("", String::new()),
    };
    world.resource_mut::<Martinmas>().pending.clear();
    if node.is_empty() || !alive(world, &owner) || !has_api(world, "story.start") {
        // Nobody to put it to: it settles as it stands.
        match s.pending.as_str() {
            "count" => {
                settle_count(world, "passed");
                after_count(world);
            }
            "rings" => settle_rings(world, "passed"),
            "distress" => {
                let how = if hard_reeve(world) { "ox" } else { "pig" };
                take_distress(world, how);
                world.resource_mut::<Martinmas>().rent = "passed".into();
            }
            "share" => {
                settle_share(world, "passed");
                end_day(world);
            }
            _ => {}
        }
        facts(world);
        return;
    }
    let _ = call_api(
        world,
        "story.start",
        json!({"path": MT_FILE, "node": node, "owner": owner}),
    );
}

// --------------------------------------------------------------------------- the pannage

fn settle_count(world: &mut World, out: &str) {
    let d = defs(world);
    let Some(h) = d.short().cloned() else {
        world.resource_mut::<Martinmas>().count = "true".into();
        return;
    };
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Martinmas>();
        if !matches!(s.count.as_str(), "" | "seen") {
            return;
        }
        s.count = out.into();
        let notched = if out == "true" { h.pigs } else { h.says() };
        s.stock += notched;
        s.foil += notched;
        let who = &h.who;
        let line = match out {
            "true" => format!(
                "{who} drove {} pigs and said {}: you notched {}, and {who} paid for every one",
                h.pigs,
                h.says(),
                h.pigs
            ),
            "let" => format!(
                "{who} drove {} pigs and said {}, and you notched {}",
                h.pigs,
                h.says(),
                h.says()
            ),
            "bribed" => format!(
                "{who} drove {} pigs, put a penny in your hand, and you notched {}",
                h.pigs,
                h.says()
            ),
            _ => format!(
                "{reeve} counted the pigs in alone: {who} said {} and drove {}",
                h.says(),
                h.pigs
            ),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "pannage") {
        quest_event(world, "mt_count", &h.who, json!({"how": out}));
    }
}

/// After the count: the rings checked at the gate.
fn after_count(world: &mut World) {
    let d = defs(world);
    if d.unringed().is_none() {
        return;
    }
    let mut s = world.resource_mut::<Martinmas>();
    if s.rings.is_empty() {
        s.rings = "seen".into();
        s.pending = "rings".into();
        s.version += 1;
    }
}

/// At the wood gate, the short house's pigs: `how` true (notch every pig), let (notch what
/// they say), bribed (what they say, for a penny).
pub fn count(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Martinmas>().count != "seen" {
        return Err("There's nothing to count.".into());
    }
    let Some(h) = d.short().cloned() else {
        return Err("Every house said true.".into());
    };
    let reeve = reeve(world);
    let out = match how {
        "true" => {
            deed(
                world,
                "good",
                1.0,
                "kept a true tally at the pannage",
                &reeve,
            );
            deed(world, "bad", 1.0, "notched every pig they drove", &h.who);
            queue(world, vec![say(&h.who, "MtCaught")]);
            "true"
        }
        "let" => {
            deed(world, "good", 1.0, "took their word at the gate", &h.who);
            "let"
        }
        "bribed" => {
            give(world, d.penny());
            deed(
                world,
                "bad",
                1.0,
                "took a penny to notch short at the pannage",
                &d.swineherd,
            );
            "bribed"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_count(world, out);
    after_count(world);
    facts(world);
    Ok(out.into())
}

fn settle_rings(world: &mut World, out: &str) {
    let d = defs(world);
    let Some(h) = d.unringed().cloned() else {
        return;
    };
    {
        let mut s = world.resource_mut::<Martinmas>();
        if !matches!(s.rings.as_str(), "" | "seen") {
            return;
        }
        s.rings = out.into();
        let who = &h.who;
        let line = match out {
            "rung" => format!("you paid the smith to ring {who}'s pigs, and they went in"),
            "pinfold" => format!(
                "{who}'s pigs went to the pinfold unringed; the pound loose came out of their \
                 rent"
            ),
            "unringed" => format!("{who}'s pigs went in unringed, rooting up the grazing"),
            _ => format!(
                "{} drove {who}'s unringed pigs to the pinfold; the pound loose came out of their \
                 rent",
                d.hayward
            ),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "pannage") {
        quest_event(world, "mt_rings", &h.who, json!({"how": out}));
    }
}

/// At the gate, the unringed pigs: `how` ring (the player pays the smith), pinfold, or let.
pub fn rings(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Martinmas>().rings != "seen" {
        return Err("Every snout's ringed.".into());
    }
    let Some(h) = d.unringed().cloned() else {
        return Err("Every snout's ringed.".into());
    };
    let out = match how {
        "ring" => {
            pay(world, d.ring_cost.max(1), &d.hayward)?;
            deed(
                world,
                "good",
                2.0,
                "paid for the rings in their pigs",
                &h.who,
            );
            queue(world, vec![say(&h.who, "MtRung")]);
            "rung"
        }
        "pinfold" => {
            deed(
                world,
                "good",
                1.0,
                "held to the custom at the gate",
                &d.hayward,
            );
            queue(world, vec![say(&d.hayward, "MtToPinfold")]);
            "pinfold"
        }
        "let" => {
            deed(
                world,
                "bad",
                1.0,
                "let unringed pigs into the lord's wood",
                &d.hayward,
            );
            "unringed"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_rings(world, out);
    Ok(out.into())
}

// ------------------------------------------------------------------------------ rent day

/// The reeve takes a distress from the debtor: `how` pig (reasonable) or ox (the plough ox,
/// excessive).
fn take_distress(world: &mut World, how: &str) {
    let d = defs(world);
    let reeve = reeve(world);
    let (debtor, owed) = {
        let s = world.resource::<Martinmas>();
        (s.debtor.clone(), s.owed)
    };
    if debtor.is_empty() {
        return;
    }
    {
        let mut s = world.resource_mut::<Martinmas>();
        if s.distrained() {
            return;
        }
        s.taken = how.into();
        s.rent = how.into();
        let line = if how == "ox" {
            format!(
                "{reeve} took {debtor}'s plough ox to the pinfold for {owed} pennies: a distress \
                 past all reason"
            )
        } else {
            format!("{reeve} took {debtor}'s pig to the pinfold for {owed} pennies")
        };
        s.note(line);
    }
    if how == "ox" && was_at(world, "rent") {
        queue(world, vec![say(&d.keeper, "MtExcess")]);
    }
    facts(world);
}

fn settle_rent(world: &mut World, out: &str) {
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Martinmas>();
        let debtor = s.debtor.clone();
        let owed = s.owed;
        s.rent = out.into();
        let line = match out {
            "none" => format!("every house paid its Martinmas rent to {reeve}"),
            "paid" => format!("you paid {debtor}'s {owed} pennies, and nothing was distrained"),
            "grace" => format!("{reeve} gave {debtor} till Christmas to pay"),
            _ => String::new(),
        };
        if !line.is_empty() {
            s.note(line);
        }
    }
    facts(world);
}

/// Rent day, the debtor: `how` pay (the player pays), grace (`pass` the persuasion: till
/// Christmas; failed, the reeve takes what they choose), pig (the player holds the reeve to a
/// reasonable distress), or leave (the reeve takes what they choose).
pub fn distress(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Martinmas>().clone();
    if s.rent != "seen" || s.debtor.is_empty() {
        return Err("Nobody's being distrained.".into());
    }
    let reeve = reeve(world);
    let hard = hard_reeve(world);
    let out = match (how, pass) {
        ("pay", _) => {
            pay(world, s.owed.max(1), &reeve)?;
            deed(world, "good", 2.0, "paid their Martinmas debt", &s.debtor);
            queue(world, vec![say(&s.debtor, "MtPaidFor")]);
            settle_rent(world, "paid");
            "paid"
        }
        ("grace", true) => {
            deed(world, "good", 1.0, "won them time to pay", &s.debtor);
            queue(world, vec![say(&reeve, "MtGrace")]);
            settle_rent(world, "grace");
            "grace"
        }
        ("pig", _) => {
            deed(
                world,
                "good",
                1.0,
                "held the reeve to a reasonable distress",
                &d.keeper,
            );
            take_distress(world, "pig");
            "pig"
        }
        ("grace", false) | ("leave", _) => {
            let what = if hard { "ox" } else { "pig" };
            if how == "leave" && what == "ox" {
                deed(
                    world,
                    "bad",
                    1.0,
                    "stood by while their plough ox was taken",
                    &s.debtor,
                );
            }
            take_distress(world, what);
            what
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    facts(world);
    quest_event(world, "mt_distress", &s.debtor, json!({"how": out}));
    Ok(out.into())
}

// --------------------------------------------------------------------------- the slaughter

fn settle_share(world: &mut World, out: &str) {
    let d = defs(world);
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Martinmas>();
        if !matches!(s.share.as_str(), "" | "seen") {
            return;
        }
        s.share = out.into();
        let debtor = s.debtor.clone();
        let line = match out {
            "poor" => format!("the last share went to {}'s door", d.poor),
            "debtor" => format!("the last share went to {debtor}, distrained that morning"),
            "reeve" => format!("the last share went to {reeve}"),
            "kept" => "you kept the last share for your own fire".to_string(),
            _ => format!("{} sent the last share where it always goes", d.keeper),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "slaughter") {
        quest_event(world, "mt_share", &d.poor, json!({"how": out}));
    }
}

/// The last share of the mart and the puddings: `how` poor, debtor (the one distrained that
/// morning), reeve, or keep.
pub fn share(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Martinmas>().clone();
    if s.share != "seen" {
        return Err("There's nothing left to share.".into());
    }
    let reeve = reeve(world);
    let keeper = leader(world, "slaughter");
    let out = match how {
        "poor" => {
            deed(
                world,
                "good",
                2.0,
                "sent them the last share at Martinmas",
                &d.poor,
            );
            queue(
                world,
                vec![say(&keeper, "MtCloak"), say(&d.poor, "MtThanks")],
            );
            "poor"
        }
        "debtor" => {
            if !s.distrained() || s.debtor.is_empty() {
                return Err("Nobody was distrained.".into());
            }
            deed(
                world,
                "good",
                2.0,
                "sent them the last share at Martinmas",
                &s.debtor,
            );
            if s.debtor == d.poor {
                queue(
                    world,
                    vec![say(&keeper, "MtCloak"), say(&d.poor, "MtThanks")],
                );
            }
            "debtor"
        }
        "reeve" => {
            deed(world, "good", 1.0, "sent them the last share", &reeve);
            deed(
                world,
                "bad",
                1.0,
                "sent the last share to the reeve's table",
                &keeper,
            );
            "reeve"
        }
        "keep" => {
            deed(
                world,
                "bad",
                1.0,
                "kept the last share for their own fire",
                &keeper,
            );
            "kept"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_share(world, out);
    queue(world, vec![say(&d.foreman, "MtEnd")]);
    end_day(world);
    Ok(out.into())
}

// ------------------------------------------------------------------------------ the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Martinmas::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Martinmas>().quiet {
        day_step(world);
        pending_step(world);
        home_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("martinmas", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Martinmas::default);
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
        "is_mt_reeve" => json!(reeve(world) == me),
        "is_mt_hayward" => json!(!d.hayward.is_empty() && d.hayward == me),
        "is_mt_swineherd" => json!(!d.swineherd.is_empty() && d.swineherd == me),
        "is_mt_keeper" => json!(!d.keeper.is_empty() && d.keeper == me),
        "is_mt_foreman" => json!(!d.foreman.is_empty() && d.foreman == me),
        "is_mt_poor" => json!(!d.poor.is_empty() && d.poor == me),
        "mt_pigs_of" => json!(
            d.houses
                .iter()
                .find(|h| h.who == me)
                .map(|h| h.pigs)
                .unwrap_or(0)
        ),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, _arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Martinmas>().clone();
    let (day, _) = now_day_hour(world);
    let hour = |h: f64| h.floor() as i64;
    let short = d.short().cloned().unwrap_or_default();
    let unringed = d.unringed().cloned().unwrap_or_default();
    match what {
        "mt_asking" => json!(asking(world)),
        "mt_asked" => json!(s.asked),
        "mt_pannage_day" => json!(day == d.pannage_day && !s.ended),
        "mt_martinmas" => json!(day == d.day && !s.ended),
        "mt_season" => json!(day >= d.pannage_day && day <= d.day && !s.ended),
        "mt_ended" => json!(s.ended),
        "mt_reeve" => json!(reeve(world)),
        "mt_hayward" => json!(d.hayward),
        "mt_keeper" => json!(d.keeper),
        "mt_swineherd" => json!(d.swineherd),
        "mt_foreman" => json!(d.foreman),
        "mt_poor" => json!(d.poor),
        "mt_gate_h" => json!(hour(d.h("pannage", 9.0))),
        "mt_rent_h" => json!(hour(d.h("rent", 9.0))),
        "mt_mart_h" => json!(hour(d.h("slaughter", 13.0))),
        "mt_penny" => json!(d.penny()),
        "mt_pigs" => json!(d.pigs()),
        "mt_short_house" => json!(short.who),
        "mt_short_drove" => json!(short.pigs),
        "mt_short_says" => json!(short.says()),
        "mt_unringed_house" => json!(unringed.who),
        "mt_unringed_n" => json!(unringed.pigs),
        "mt_ring_cost" => json!(d.ring_cost.max(1)),
        "mt_pound_loose" => json!(d.pound_loose.max(1)),
        "mt_stock" => json!(s.stock),
        "mt_foil" => json!(s.foil),
        "mt_count" => json!(s.count),
        "mt_rings" => json!(s.rings),
        "mt_debtor" => json!(s.debtor),
        "mt_debtor_poor" => json!(!s.debtor.is_empty() && s.debtor == d.poor),
        "mt_owed" => json!(s.owed),
        "mt_rent" => json!(s.rent),
        "mt_hard_reeve" => json!(hard_reeve(world)),
        "mt_distrained" => json!(s.distrained()),
        "mt_taken" => json!(s.taken),
        "mt_share" => json!(s.share),
        "mt_kept_n" => json!(s.kept.len()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Martinmas>() else {
        return json!({"reached": [], "kept": [], "notes": []});
    };
    json!({"asked": s.asked, "began": s.began, "next": s.next, "sent": s.sent,
           "reached": s.reached, "kept": s.kept, "pending": s.pending, "stock": s.stock,
           "foil": s.foil, "count": s.count, "rings": s.rings, "debtor": s.debtor,
           "owed": s.owed, "taken": s.taken, "rent": s.rent, "share": s.share, "ended": s.ended,
           "reeve": reeve(world), "notes": s.notes})
}

pub fn restore(world: &mut World, saved: Martinmas) {
    let mut s = world.get_resource_or_insert_with(Martinmas::default);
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
    app.init_resource::<Martinmas>();
    app.register_api(
        "story.martinmas",
        "Martinmas: the pannage, rent day and the slaughter. {act: \"ask\"} the player said \
         they'd keep the second tally; {act: \"count\", how: true|let|bribed} at the wood gate; \
         {act: \"rings\", how: ring|pinfold|let} for the unringed pigs; {act: \"distress\", how: \
         pay|grace|pig|leave, pass} on rent day; {act: \"share\", how: poor|debtor|reeve|keep} \
         at the slaughter; {act: \"reach\"} the next station reached now; {act: \"at\", \
         stations: {id: [x, y, z]}} the shots' places; {act: \"quiet\", quiet}; {act: \
         \"hold\", hold} the words not yet said held back; {act: \"hush\"} dropped. Returns the \
         state.",
        r#"{"act": "count", "how": "true"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let pass = args.get("pass").and_then(Json::as_bool).unwrap_or(false);
            world.get_resource_or_insert_with(Martinmas::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world).map(|_| json!({"ok": true}))),
                "count" => done(count(world, &s("how")).map(|c| json!({"ok": true, "count": c}))),
                "rings" => done(rings(world, &s("how")).map(|r| json!({"ok": true, "rings": r}))),
                "distress" => {
                    done(distress(world, &s("how"), pass).map(|r| json!({"ok": true, "rent": r})))
                }
                "share" => done(share(world, &s("how")).map(|r| json!({"ok": true, "share": r}))),
                "reach" => {
                    let i = world.resource::<Martinmas>().next;
                    if i < defs(world).stations.len() {
                        send(world, i);
                        reach(world, i, false);
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": "Martinmas is past."})
                    }
                }
                "at" => {
                    let mut p = world
                        .get_resource::<MartinmasPlaces>()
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
                    world.resource_mut::<Martinmas>().quiet = q;
                    json!({"ok": true})
                }
                "hold" => {
                    let h = args.get("hold").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Martinmas>().held = h;
                    json!({"ok": true})
                }
                "hush" => {
                    world.resource_mut::<Martinmas>().queue.clear();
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
