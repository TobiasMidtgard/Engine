//! Lady Day and Easter: the spring sowing, the boon harrow, the rooks and the Easter eggs
//! (Round 78, research §84).
//!
//! Oats and barley were "the spring or etch corn", and the virgaters owed "customary ploughing
//! and harrowing services for a few days in the year in winter and spring" (VCH Wilts iv). The
//! hayward "ought to sow the lands, and be over the plowers and harrowers at the time of each
//! sowing" (Walter of Henley, c.1275), the harrow came behind the sower to cover the seed, and
//! behind the harrow someone with a sling kept the crows off (Luttrell Psalter f.171). At Easter
//! the tenants brought eggs: "At Easter, two thousand one hundred eggs" from Frindsbury's 21
//! yokes (Rochester, c.1235), "300 eggs at Easter" from a hide at Walton (1297), and at
//! Collingbourne Ducis "an Easter payment called 'rental penny'".
//!
//! * **The asking.** For [`LadyDayDefs::ask_days`] days before Lady Day the hayward asks the
//!   player to help with the spring sowing.
//! * **The day.** The folk are sent to each station in turn; a station is reached at its hour
//!   once its leader is there, or [`WAIT_H`] late. The player is at it within [`KEEP_M`].
//! * **The stations.** `sow` (the hayward sows the spring field broadcast, and the poor house
//!   ate its seed corn in Lent), `harrow` (the boon harrow wants the richest holder's horse,
//!   and Round 77's horse on the meadow comes back), `crows` (rooks on the sown strips, and the
//!   crow-keeper asleep under the hedge), `eggs` (Easter under the court oak: a score of
//!   eggs a house, and the fox had one house's hens in Lent).
//!
//! The places files' `lady_day` {reeve, hayward, horse_owner, stable, poor, crow_keeper, short_house,
//! penny_house, day, easter, ask_days, stations [{id, at, kind, name, h}], houses [..], hire,
//! seed, wage, eggs, short, egg_price}. Lines in `lady_day.yarn` (STAND-IN). Facts:
//! `ld_asked`, `ld_began`, `ld_station`, `ld_kept`, `ld_seed`, `ld_harrow`, `ld_crows`,
//! `ld_field`, `ld_eggs`, `ld_ended`. Save key "lady_day".

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, entity_of, errand, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const LD_FILE: &str = "dialogue/shared/lady_day";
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

/// A station: `kind` sow, harrow, crows or eggs; `h` its hour. The eggs are at Easter, the
/// rest on Lady Day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LdStation {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub name: String,
    pub h: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LadyDayDefs {
    /// The reeve when no Michaelmas chose one.
    pub reeve: String,
    pub hayward: String,
    /// Whose horse draws the boon harrow (the richest holder, whose horse grazed the meadow
    /// at Candlemas).
    pub horse_owner: String,
    /// Who hires out a horse (the inn's stable).
    pub stable: String,
    /// The house that ate its seed corn in Lent.
    pub poor: String,
    /// The crow-keeper.
    pub crow_keeper: String,
    /// The house whose hens the fox had in Lent.
    pub short_house: String,
    /// The house that keeps no hens and pays the rental penny for its eggs.
    pub penny_house: String,
    pub day: i64,
    pub easter: i64,
    pub ask_days: i64,
    pub stations: Vec<LdStation>,
    /// The houses that bring eggs at Easter.
    pub houses: Vec<String>,
    /// A horse hired for the day, a bushel of seed oats, the crow-keeper's week, a score of
    /// eggs at market (pennies); eggs a house, and the short house's eggs short.
    pub hire: u64,
    pub seed: u64,
    pub wage: u64,
    pub eggs: u64,
    pub short: u64,
    pub egg_price: u64,
}

impl LadyDayDefs {
    pub fn is_empty(&self) -> bool {
        self.hayward.is_empty() || self.stations.is_empty()
    }

    /// A later places file's lady_day replaces an earlier one.
    pub fn extend(&mut self, o: LadyDayDefs) {
        if !o.is_empty() {
            *self = o;
        }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 2 }
    }

    pub fn hire(&self) -> u64 {
        self.hire.max(1)
    }

    pub fn seed(&self) -> u64 {
        self.seed.max(1)
    }

    pub fn wage(&self) -> u64 {
        self.wage.max(1)
    }

    pub fn egg_price(&self) -> u64 {
        self.egg_price.max(1)
    }

    pub fn eggs(&self) -> u64 {
        if self.eggs > 0 { self.eggs } else { 20 }
    }

    pub fn easter(&self) -> i64 {
        if self.easter > self.day {
            self.easter
        } else {
            self.day + 16
        }
    }

    pub fn station(&self, kind: &str) -> Option<&LdStation> {
        self.stations.iter().find(|s| s.kind == kind)
    }

    pub fn h(&self, kind: &str, or: f64) -> f64 {
        self.station(kind).map(|s| s.h).unwrap_or(or)
    }

    /// The day station `kind` falls on: the eggs at Easter.
    pub fn day_of(&self, kind: &str) -> i64 {
        if kind == "eggs" {
            self.easter()
        } else {
            self.day
        }
    }

    /// Who goes to a station of `kind` (the reeve is the year's, given).
    pub fn folk(&self, kind: &str, reeve: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |w: &str| {
            if !w.is_empty() && !out.iter().any(|o| o == w) {
                out.push(w.to_string());
            }
        };
        match kind {
            "sow" => {
                add(&self.hayward);
                add(&self.poor);
            }
            "harrow" => {
                add(&self.hayward);
                add(&self.horse_owner);
            }
            "crows" => {
                add(&self.hayward);
                add(&self.crow_keeper);
            }
            _ => {
                add(reeve);
                for w in &self.houses {
                    add(w);
                }
                add(&self.short_house);
                add(&self.penny_house);
            }
        }
        out
    }

    pub fn everyone(&self, reeve: &str) -> Vec<String> {
        let mut out = Vec::new();
        for k in ["sow", "harrow", "crows", "eggs"] {
            for w in self.folk(k, reeve) {
                if !out.contains(&w) {
                    out.push(w);
                }
            }
        }
        out
    }
}

pub fn defs(world: &World) -> LadyDayDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.lady_day.clone())
        .unwrap_or_default()
}

/// Where the shots put the stations (by id).
#[derive(Resource, Clone, Debug, Default)]
pub struct LadyDayPlaces {
    pub stations: BTreeMap<String, DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LadyDay {
    /// The hayward asked the player to help with the spring sowing (the quest's start).
    pub asked: bool,
    /// The sowing began.
    pub began: bool,
    pub next: usize,
    pub sent: usize,
    /// The stations whose folk went home (once their words were said).
    pub home: usize,
    pub reached: Vec<String>,
    pub kept: Vec<String>,
    /// The talk that waits for the barks (and any talk) to end.
    pub pending: String,
    /// "", "seen", "lent" (the hayward lent the poor house seed from the lord's granary on the
    /// player's word), "bought" (the player bought them a bushel), "told" (the reeve had the
    /// strip sown from the granary, and the house amerced), "unsown" (the strip lies bare),
    /// "passed".
    pub seed: String,
    /// The richest holder won't lend their horse (Round 77: the player drove it off the meadow
    /// or had it to the pinfold).
    pub grudge: bool,
    /// "", "seen", "lent" (the richest holder's horse drew it), "hired" (the player hired the
    /// stable's horse), "hand" (harrowed with rakes: the seed lay bare), "passed" (nobody
    /// found a horse: rakes, and late).
    pub harrow: String,
    /// "", "seen", "slung" (the player kept the rooks off with the sling), "paid" (the player
    /// paid the crow-keeper for the week), "missed" (the player's sling missed and the crow-keeper slept on),
    /// "left", "passed".
    pub crows: String,
    /// "", "seen", "given" (the player gave a score of eggs for the short house), "pleaded"
    /// (the player spoke for them: the rest till Michaelmas), "distrained" (the reeve took a
    /// pot for the eggs short), "passed".
    pub eggs: String,
    /// Round 77's gap presented: its house amerced at the Easter court.
    pub amerced: String,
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

impl LadyDay {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// The seed lay uncovered (harrowed by hand, or late).
    pub fn bare(&self) -> bool {
        matches!(self.harrow.as_str(), "hand" | "passed")
    }

    /// The spring field come harvest: "sown" (every strip sown and kept from the rooks),
    /// "thin" (a strip unsown, or the rooks had the seed), "" (not yet sown).
    pub fn field(&self) -> &'static str {
        if matches!(self.seed.as_str(), "" | "seen") {
            return "";
        }
        let unsown = matches!(self.seed.as_str(), "unsown" | "passed");
        let rooks = matches!(self.crows.as_str(), "missed" | "left" | "passed");
        if unsown || rooks { "thin" } else { "sown" }
    }

    /// The short house's eggs were made good, or forgiven till Michaelmas.
    pub fn eggs_kept(&self) -> bool {
        matches!(self.eggs.as_str(), "given" | "pleaded")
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
    let mut s = world.resource_mut::<LadyDay>();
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
        let s = world.resource::<LadyDay>();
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
        let mut s = world.resource_mut::<LadyDay>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": LD_FILE, "node": next.node, "owner": next.owner}),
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
        .get_resource::<LadyDayPlaces>()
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

/// A hard reeve: Candlemas's (the richest holder, or the holder whose horse grazed the
/// meadow), or the holder whose horse draws the harrow.
pub fn hard_reeve(world: &World) -> bool {
    let owner = defs(world).horse_owner;
    crate::candlemas::hard_reeve(world) || (!owner.is_empty() && reeve(world) == owner)
}

/// The richest holder won't lend their horse for the harrow: at Candlemas the player drove it
/// off the meadow, or had it to the pinfold (Round 77).
pub fn grudged(world: &World) -> bool {
    world
        .get_resource::<crate::candlemas::Candlemas>()
        .is_some_and(|c| matches!(c.horse.as_str(), "driven" | "pound"))
}

/// Round 77's gap in the meadow's hedge was presented: its house is amerced at the Easter
/// court.
fn gap_presented(world: &World) -> bool {
    world
        .get_resource::<crate::candlemas::Candlemas>()
        .is_some_and(|c| c.gap == "presented")
}

/// Who leads station `kind` (is waited for there).
fn leader(world: &World, kind: &str) -> String {
    let d = defs(world);
    let pick = match kind {
        "sow" | "harrow" | "crows" => d.hayward.clone(),
        _ => String::new(),
    };
    if pick.is_empty() { reeve(world) } else { pick }
}

/// The days the hayward asks the player's help (before Lady Day, not yet asked).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let s = world.get_resource::<LadyDay>();
    let done = s.is_some_and(|s| s.asked || s.began || s.ended);
    !done && day >= d.day - d.ask_days() && day <= d.day
}

fn facts(world: &mut World) {
    let s = world.resource::<LadyDay>().clone();
    set_fact(world, "ld_asked", json!(s.asked));
    set_fact(world, "ld_began", json!(s.began));
    set_fact(
        world,
        "ld_station",
        json!(s.reached.last().cloned().unwrap_or_default()),
    );
    set_fact(world, "ld_kept", json!(s.kept.len()));
    set_fact(world, "ld_seed", json!(s.seed));
    set_fact(world, "ld_harrow", json!(s.harrow));
    set_fact(world, "ld_crows", json!(s.crows));
    set_fact(world, "ld_field", json!(s.field()));
    set_fact(world, "ld_eggs", json!(s.eggs));
    set_fact(world, "ld_ended", json!(s.ended));
}

fn was_at(world: &World, kind: &str) -> bool {
    let d = defs(world);
    d.station(kind)
        .is_some_and(|st| world.resource::<LadyDay>().kept.contains(&st.id))
}

// ------------------------------------------------------------------------------- the asking

pub fn ask(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    if d.is_empty() {
        return Err("There's no spring field to sow here.".into());
    }
    let s = world.resource::<LadyDay>().clone();
    if s.asked {
        return Err("You said you'd come.".into());
    }
    if s.began || s.ended {
        return Err("Lady Day has come.".into());
    }
    {
        let mut s = world.resource_mut::<LadyDay>();
        s.asked = true;
        s.note(format!(
            "{} asked your help with the spring sowing on Lady Day",
            d.hayward
        ));
    }
    facts(world);
    quest_event(world, "ld_asked", &d.hayward, json!({"day": d.day}));
    Ok(())
}

// --------------------------------------------------------------------------------- the days

fn send(world: &mut World, i: usize) {
    let d = defs(world);
    world.resource_mut::<LadyDay>().sent = i + 1;
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let Some(at) = station_at(world, i) else {
        return;
    };
    let reeve = reeve(world);
    for (k, who) in d.folk(&st.kind, &reeve).iter().enumerate() {
        errand(world, who, at, "lady_day", 1.5 + (k % 6) as f64 * 0.9);
    }
}

fn day_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<LadyDay>().clone();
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
    if !late && (talking || !world.resource::<LadyDay>().pending.is_empty()) {
        return;
    }
    if world.resource::<LadyDay>().sent <= i {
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
        let mut s = world.resource_mut::<LadyDay>();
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
        "sow" => {
            {
                let mut s = world.resource_mut::<LadyDay>();
                s.began = true;
                s.note(format!(
                    "the spring field sown with oats and barley, {} sowing",
                    d.hayward
                ));
            }
            says.push(say(&d.hayward, "LdSowOpen"));
            says.push(say(&d.poor, "LdNoSeed"));
            if kept {
                let mut s = world.resource_mut::<LadyDay>();
                s.seed = "seen".into();
                s.pending = "seed".into();
            } else {
                settle_seed(world, "passed");
            }
            if kept {
                quest_event(world, "ld_sow", &d.poor, json!({}));
            }
        }
        "harrow" => {
            if matches!(world.resource::<LadyDay>().seed.as_str(), "" | "seen") {
                settle_seed(world, "passed");
            }
            let grudge = grudged(world);
            world.resource_mut::<LadyDay>().grudge = grudge;
            says.push(say(&d.hayward, "LdHarrowOpen"));
            if grudge {
                says.push(say(&d.horse_owner, "LdHorseGrudge"));
            } else {
                says.push(say(&d.horse_owner, "LdHorseLent"));
            }
            if kept {
                quest_event(
                    world,
                    "ld_harrow",
                    &d.horse_owner,
                    json!({"grudge": grudge}),
                );
            }
            if !grudge {
                settle_harrow(world, "lent");
            } else if kept {
                let mut s = world.resource_mut::<LadyDay>();
                s.harrow = "seen".into();
                s.pending = "harrow".into();
            } else {
                settle_harrow(world, "passed");
            }
        }
        "crows" => {
            if matches!(world.resource::<LadyDay>().harrow.as_str(), "" | "seen") {
                settle_harrow(world, "passed");
            }
            says.push(say(&d.hayward, "LdRooksOpen"));
            if world.resource::<LadyDay>().bare() {
                says.push(say(&d.hayward, "LdSeedBare"));
            }
            says.push(say(&d.crow_keeper, "LdCrowerAsleep"));
            if kept {
                let mut s = world.resource_mut::<LadyDay>();
                s.crows = "seen".into();
                s.pending = "crows".into();
            } else {
                settle_crows(world, "passed");
            }
            if kept {
                quest_event(world, "ld_crows", &d.crow_keeper, json!({}));
            }
        }
        "eggs" => {
            if matches!(world.resource::<LadyDay>().crows.as_str(), "" | "seen") {
                settle_crows(world, "passed");
            }
            says.push(say(&reeve, "LdEggsOpen"));
            says.push(say(&d.penny_house, "LdRentalPenny"));
            if gap_presented(world) {
                let gap_house = crate::candlemas::defs(world).gap_house;
                if !gap_house.is_empty() {
                    let mut s = world.resource_mut::<LadyDay>();
                    s.amerced = gap_house.clone();
                    s.note(format!(
                        "{gap_house} amerced at the Easter court for the gap in the meadow's \
                         hedge"
                    ));
                    says.push(say(&reeve, "LdGapAmerced"));
                }
            }
            says.push(say(&d.short_house, "LdFoxHens"));
            if hard_reeve(world) {
                says.push(say(&reeve, "LdEggsHard"));
            }
            if kept {
                let mut s = world.resource_mut::<LadyDay>();
                s.eggs = "seen".into();
                s.pending = "eggs".into();
            } else {
                settle_eggs(world, "passed");
            }
            if kept {
                quest_event(world, "ld_eggs", &d.short_house, json!({}));
            }
        }
        _ => {}
    }
    if hear {
        queue(world, says);
    }
    if i + 1 >= d.stations.len() && world.resource::<LadyDay>().pending.is_empty() {
        end_days(world);
    }
    facts(world);
}

fn end_days(world: &mut World) {
    let d = defs(world);
    let reeve = reeve(world);
    {
        let s = world.resource::<LadyDay>().clone();
        if s.ended {
            return;
        }
        if matches!(s.eggs.as_str(), "" | "seen") {
            settle_eggs(world, "passed");
        }
    }
    let kept = {
        let mut s = world.resource_mut::<LadyDay>();
        s.ended = true;
        let kept = s.kept.len();
        let line = format!(
            "Easter done, the spring field {}; you were at {kept} of {} stations",
            if s.field() == "sown" {
                "sown"
            } else {
                "sown thin"
            },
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
            "helped sow the spring field",
            &d.hayward,
        );
    }
    for w in d.everyone(&reeve) {
        dismiss(world, &w);
    }
    facts(world);
    quest_event(world, "ld_ended", &d.hayward, json!({"kept": kept}));
}

/// A station's folk go home once its words are said, unless the next station is the same day
/// (its errands take them on).
fn home_step(world: &mut World) {
    let d = defs(world);
    let i = {
        let s = world.resource::<LadyDay>();
        if s.home >= s.next || !s.pending.is_empty() || !s.queue.is_empty() {
            return;
        }
        s.home
    };
    if crate::arms::talking(world) {
        return;
    }
    let Some(st) = d.stations.get(i).cloned() else {
        world.resource_mut::<LadyDay>().home = i + 1;
        return;
    };
    world.resource_mut::<LadyDay>().home = i + 1;
    let reeve = reeve(world);
    let next_folk: Vec<String> = d
        .stations
        .get(i + 1)
        .filter(|n| d.day_of(&n.kind) == d.day_of(&st.kind))
        .map(|n| d.folk(&n.kind, &reeve))
        .unwrap_or_default();
    for w in d.folk(&st.kind, &reeve) {
        if !next_folk.contains(&w) {
            dismiss(world, &w);
        }
    }
}

/// The station's talk starts once its barks are said (and any other talk is over).
fn pending_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<LadyDay>().clone();
    if s.pending.is_empty() || !s.queue.is_empty() || crate::arms::talking(world) {
        return;
    }
    let reeve = reeve(world);
    let (node, owner) = match s.pending.as_str() {
        "seed" => ("LdSeed", d.hayward.clone()),
        "harrow" => ("LdHarrow", d.hayward.clone()),
        "crows" => ("LdCrows", d.hayward.clone()),
        "eggs" => ("LdEggs", reeve.clone()),
        _ => ("", String::new()),
    };
    world.resource_mut::<LadyDay>().pending.clear();
    if node.is_empty() || !alive(world, &owner) || !has_api(world, "story.start") {
        // Nobody to put it to: it settles as it stands.
        match s.pending.as_str() {
            "seed" => settle_seed(world, "passed"),
            "harrow" => settle_harrow(world, "passed"),
            "crows" => settle_crows(world, "passed"),
            "eggs" => settle_eggs(world, "passed"),
            _ => {}
        }
        let d = defs(world);
        if world.resource::<LadyDay>().next >= d.stations.len() {
            end_days(world);
        }
        facts(world);
        return;
    }
    let _ = call_api(
        world,
        "story.start",
        json!({"path": LD_FILE, "node": node, "owner": owner}),
    );
}

// -------------------------------------------------------------------------------- the seed

fn settle_seed(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<LadyDay>();
        if !matches!(s.seed.as_str(), "" | "seen") {
            return;
        }
        s.seed = out.into();
        let poor = &d.poor;
        let line = match out {
            "lent" => {
                format!("{poor}'s strip sown with seed lent from the lord's granary on your word")
            }
            "bought" => {
                format!("you bought {poor} a bushel of seed oats, and their strip was sown")
            }
            "told" => format!("{poor}'s strip sown from the lord's granary, and {poor} amerced"),
            "unsown" => format!("{poor}'s strip left unsown"),
            _ => format!("{poor}'s strip left unsown, nobody's seed to sow it"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "sow") {
        quest_event(world, "ld_seed", &d.poor, json!({"how": out}));
    }
}

/// At the sowing, the poor house ate its seed corn in Lent: `how` lend (`pass` the persuasion:
/// the hayward lends seed from the lord's granary on the player's word; failed, the hayward
/// tells the reeve), buy (the player buys a bushel), tell, or leave.
pub fn seed(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<LadyDay>().seed != "seen" {
        return Err("The strip's seen to.".into());
    }
    let out = match (how, pass) {
        ("lend", true) => {
            deed(
                world,
                "good",
                1.0,
                "stood surety for their seed corn",
                &d.poor,
            );
            queue(world, vec![say(&d.poor, "LdSeedLent")]);
            "lent"
        }
        ("buy", _) => {
            pay(world, d.seed(), &d.hayward)?;
            deed(
                world,
                "good",
                2.0,
                "bought them seed for their strip",
                &d.poor,
            );
            queue(world, vec![say(&d.poor, "LdSeedLent")]);
            "bought"
        }
        ("lend", false) | ("tell", _) => {
            if how == "tell" {
                deed(
                    world,
                    "bad",
                    1.0,
                    "told the hayward they'd eaten their seed",
                    &d.poor,
                );
            }
            queue(world, vec![say(&d.hayward, "LdSeedTold")]);
            "told"
        }
        ("leave", _) => {
            queue(world, vec![say(&d.poor, "LdSeedNone")]);
            "unsown"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_seed(world, out);
    Ok(out.into())
}

// ------------------------------------------------------------------------------ the harrow

fn settle_harrow(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<LadyDay>();
        if !matches!(s.harrow.as_str(), "" | "seen") {
            return;
        }
        s.harrow = out.into();
        let owner = &d.horse_owner;
        let line = match out {
            "lent" => format!("{owner}'s horse drew the boon harrow behind the sower"),
            "hired" => format!("you hired {}'s horse for the harrow", d.stable),
            "hand" => "the spring field harrowed with rakes, the seed lying bare till noon".into(),
            _ => "nobody found a horse, and the spring field was raked late".to_string(),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "harrow") {
        quest_event(world, "ld_harrow_done", &d.horse_owner, json!({"how": out}));
    }
}

/// At the harrow, the richest holder won't lend their horse: `how` ask (`pass` the persuasion:
/// lent after all; failed, rakes), hire (the player hires the stable's horse), or hand.
pub fn harrow(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<LadyDay>().harrow != "seen" {
        return Err("The harrow's seen to.".into());
    }
    let out = match (how, pass) {
        ("ask", true) => {
            deed(
                world,
                "good",
                1.0,
                "made it up over the horse",
                &d.horse_owner,
            );
            queue(world, vec![say(&d.horse_owner, "LdHorseRelents")]);
            "lent"
        }
        ("hire", _) => {
            pay(world, d.hire(), &d.stable)?;
            deed(
                world,
                "good",
                1.0,
                "hired a horse for the boon harrow",
                &d.hayward,
            );
            queue(world, vec![say(&d.hayward, "LdHorseHired")]);
            "hired"
        }
        ("ask", false) | ("hand", _) => {
            queue(world, vec![say(&d.hayward, "LdRakes")]);
            "hand"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_harrow(world, out);
    Ok(out.into())
}

// ------------------------------------------------------------------------------- the rooks

fn settle_crows(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<LadyDay>();
        if !matches!(s.crows.as_str(), "" | "seen") {
            return;
        }
        s.crows = out.into();
        let ck = &d.crow_keeper;
        let line = match out {
            "slung" => "you kept the rooks off the sown strips with the sling".to_string(),
            "paid" => format!("you paid {ck} to keep the rooks off for the week"),
            "missed" => "the rooks had the seed while you missed with the sling".into(),
            "left" => "the rooks had the seed off the sown strips".into(),
            _ => format!("the rooks had the seed while {ck} slept"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "crows") {
        quest_event(world, "ld_crows_done", &d.crow_keeper, json!({"how": out}));
    }
}

/// At the sown strips, the rooks down on them and the crow-keeper asleep: `how` sling (`pass`
/// the aim: the rooks kept off; failed, they have the seed), pay (the player pays the crow-keeper
/// for the week), or leave.
pub fn crows(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<LadyDay>().crows != "seen" {
        return Err("The rooks are seen to.".into());
    }
    let out = match (how, pass) {
        ("sling", true) => {
            deed(
                world,
                "good",
                1.0,
                "kept the rooks off the spring field",
                &d.hayward,
            );
            queue(world, vec![say(&d.crow_keeper, "LdSlung")]);
            "slung"
        }
        ("sling", false) => {
            queue(world, vec![say(&d.crow_keeper, "LdMissed")]);
            "missed"
        }
        ("pay", _) => {
            pay(world, d.wage(), &d.crow_keeper)?;
            deed(
                world,
                "good",
                1.0,
                "paid them to keep the crows",
                &d.crow_keeper,
            );
            queue(world, vec![say(&d.crow_keeper, "LdCrowerPaid")]);
            "paid"
        }
        ("leave", _) => {
            deed(world, "bad", 1.0, "left the rooks to the seed", &d.hayward);
            "left"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_crows(world, out);
    Ok(out.into())
}

// -------------------------------------------------------------------------------- the eggs

fn settle_eggs(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<LadyDay>();
        if !matches!(s.eggs.as_str(), "" | "seen") {
            return;
        }
        s.eggs = out.into();
        let house = &d.short_house;
        let line = match out {
            "given" => format!("you made {house}'s Easter eggs good"),
            "pleaded" => format!("{house}'s eggs short let stand till Michaelmas"),
            "distrained" => format!("the reeve took {house}'s pot for the eggs short"),
            _ => format!("{house}'s eggs short, and the reeve took a pot for them"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "eggs") {
        quest_event(world, "ld_eggs_done", &d.short_house, json!({"how": out}));
    }
}

/// At the Easter court, the fox had the short house's hens: `how` give (the player buys them a
/// score at market), plead (`pass` the persuasion: the rest till Michaelmas; failed, or a hard
/// reeve, distrained), or leave.
pub fn eggs(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<LadyDay>().eggs != "seen" {
        return Err("The eggs are reckoned.".into());
    }
    let reeve = reeve(world);
    let hard = hard_reeve(world);
    let out = match (how, pass && !hard) {
        ("give", _) => {
            pay(world, d.egg_price(), &reeve)?;
            deed(
                world,
                "good",
                2.0,
                "made their Easter eggs good",
                &d.short_house,
            );
            queue(world, vec![say(&d.short_house, "LdEggsGiven")]);
            "given"
        }
        ("plead", true) => {
            deed(
                world,
                "good",
                1.0,
                "spoke for them at the Easter court",
                &d.short_house,
            );
            queue(world, vec![say(&reeve, "LdEggsPleaded")]);
            "pleaded"
        }
        ("plead", false) | ("leave", _) => {
            queue(world, vec![say(&reeve, "LdDistrained")]);
            "distrained"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_eggs(world, out);
    let d = defs(world);
    if world.resource::<LadyDay>().next >= d.stations.len() {
        end_days(world);
    }
    Ok(out.into())
}

// ------------------------------------------------------------------------------ the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(LadyDay::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<LadyDay>().quiet {
        day_step(world);
        pending_step(world);
        end_step(world);
        home_step(world);
    }
    say_step(world);
}

/// An Easter talk the player walked away from settles once its hour is long past, and the
/// round ends.
fn end_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<LadyDay>().clone();
    if s.ended || s.next < d.stations.len() || !s.pending.is_empty() {
        return;
    }
    if crate::arms::talking(world) {
        return;
    }
    let (day, hour) = now_day_hour(world);
    let h = d.h("eggs", 10.0);
    if day > d.day_of("eggs") || hour >= h + LATE_H {
        settle_eggs(world, "passed");
        end_days(world);
    }
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("lady_day", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(LadyDay::default);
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
        "is_ld_reeve" => json!(reeve(world) == me),
        "is_ld_hayward" => json!(!d.hayward.is_empty() && d.hayward == me),
        "is_ld_horse_owner" => json!(!d.horse_owner.is_empty() && d.horse_owner == me),
        "is_ld_poor" => json!(!d.poor.is_empty() && d.poor == me),
        "is_ld_crow_keeper" => json!(!d.crow_keeper.is_empty() && d.crow_keeper == me),
        "is_ld_short_house" => json!(!d.short_house.is_empty() && d.short_house == me),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, _arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<LadyDay>().clone();
    let (day, _) = now_day_hour(world);
    let hour = |h: f64| h.floor() as i64;
    let have = d.eggs().saturating_sub(d.short);
    match what {
        "ld_asking" => json!(asking(world)),
        "ld_asked" => json!(s.asked),
        "ld_day" => json!(day == d.day && !s.ended),
        "ld_season" => json!(day >= d.day - d.ask_days() && day <= d.easter() && !s.ended),
        "ld_easter" => json!(day == d.easter() && !s.ended),
        "ld_ended" => json!(s.ended),
        "ld_reeve" => json!(reeve(world)),
        "ld_hayward" => json!(d.hayward),
        "ld_horse_owner" => json!(d.horse_owner),
        "ld_stable" => json!(d.stable),
        "ld_poor" => json!(d.poor),
        "ld_crow_keeper" => json!(d.crow_keeper),
        "ld_short_house" => json!(d.short_house),
        "ld_penny_house" => json!(d.penny_house),
        "ld_amerced" => json!(s.amerced),
        "ld_sow_h" => json!(hour(d.h("sow", 8.0))),
        "ld_harrow_h" => json!(hour(d.h("harrow", 9.0))),
        "ld_crows_h" => json!(hour(d.h("crows", 11.0))),
        "ld_eggs_h" => json!(hour(d.h("eggs", 10.0))),
        "ld_hire" => json!(d.hire()),
        "ld_seed_price" => json!(d.seed()),
        "ld_wage" => json!(d.wage()),
        "ld_eggs_due" => json!(d.eggs()),
        "ld_eggs_have" => json!(have),
        "ld_egg_price" => json!(d.egg_price()),
        "ld_grudge" => json!(s.grudge || grudged(world)),
        "ld_seed" => json!(s.seed),
        "ld_harrow" => json!(s.harrow),
        "ld_bare" => json!(s.bare()),
        "ld_crows" => json!(s.crows),
        "ld_field" => json!(s.field()),
        "ld_eggs" => json!(s.eggs),
        "ld_eggs_kept" => json!(s.eggs_kept()),
        "ld_hard_reeve" => json!(hard_reeve(world)),
        "ld_kept_n" => json!(s.kept.len()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<LadyDay>() else {
        return json!({"reached": [], "kept": [], "notes": []});
    };
    json!({"asked": s.asked, "began": s.began, "next": s.next, "sent": s.sent,
           "reached": s.reached, "kept": s.kept, "pending": s.pending, "seed": s.seed,
           "grudge": s.grudge, "harrow": s.harrow, "bare": s.bare(), "crows": s.crows,
           "field": s.field(), "eggs": s.eggs, "eggs_kept": s.eggs_kept(),
           "amerced": s.amerced, "ended": s.ended, "reeve": reeve(world), "notes": s.notes})
}

pub fn restore(world: &mut World, saved: LadyDay) {
    let mut s = world.get_resource_or_insert_with(LadyDay::default);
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
    app.init_resource::<LadyDay>();
    app.register_api(
        "story.lady_day",
        "Lady Day and Easter: the spring sowing, the boon harrow, the rooks and the Easter eggs. \
         {act: \"ask\"} the player said they'd help; {act: \"seed\", how: lend|buy|tell|leave, \
         pass} at the sowing; {act: \"harrow\", how: ask|hire|hand, pass} at the harrow; {act: \
         \"crows\", how: sling|pay|leave, pass} on the sown strips; {act: \"eggs\", how: \
         give|plead|leave, pass} at the Easter court; {act: \"reach\"} the next station reached \
         now; {act: \"at\", stations: {id: [x, y, z]}} the shots' places; {act: \"quiet\", \
         quiet}; {act: \"hold\", hold} the words not yet said held back; {act: \"hush\"} \
         dropped. Returns the state.",
        r#"{"act": "crows", "how": "sling", "pass": true}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let pass = args.get("pass").and_then(Json::as_bool).unwrap_or(false);
            world.get_resource_or_insert_with(LadyDay::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world).map(|_| json!({"ok": true}))),
                "seed" => {
                    done(seed(world, &s("how"), pass).map(|r| json!({"ok": true, "seed": r})))
                }
                "harrow" => {
                    done(harrow(world, &s("how"), pass).map(|r| json!({"ok": true, "harrow": r})))
                }
                "crows" => {
                    done(crows(world, &s("how"), pass).map(|r| json!({"ok": true, "crows": r})))
                }
                "eggs" => {
                    done(eggs(world, &s("how"), pass).map(|r| json!({"ok": true, "eggs": r})))
                }
                "reach" => {
                    let i = world.resource::<LadyDay>().next;
                    if i < defs(world).stations.len() {
                        send(world, i);
                        reach(world, i, false);
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": "Easter is past."})
                    }
                }
                "at" => {
                    let mut p = world
                        .get_resource::<LadyDayPlaces>()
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
                    world.resource_mut::<LadyDay>().quiet = q;
                    json!({"ok": true})
                }
                "hold" => {
                    let h = args.get("hold").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<LadyDay>().held = h;
                    json!({"ok": true})
                }
                "hush" => {
                    world.resource_mut::<LadyDay>().queue.clear();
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
