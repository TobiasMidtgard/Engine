//! Christmas: the Yule log, the Christmas hens, the lord's dinner and the plough drawn forth
//! (Round 76, research §82).
//!
//! Christmas was a term day ("even rents had to be paid at Christmas"), and the bond tenants
//! owed "a fowl (or a penny)" with it (Acklington; the *wodehen*, "one fowl at Christmas",
//! 1281-2). Then the Twelve Days, when no works were owed ("exceptis 12 diebus natalis", the
//! Glastonbury custumal), and on some manors a dinner in the lord's hall: the tenants "cut and
//! carried logs for the Yule fire", and each "brought a faggot of brushwood as well as his own
//! trencher, a mug" and "a napkin of some kind if he would eat off a cloth" (Bennett, after the
//! Glastonbury custumals). At Wells the lord gave "two candles to burn one after the other
//! 'while they sit and drink'", and the poorer tenant took away "all that is left on his own
//! cloth" (Gies). The wood was dead wood, taken "with hook and crook to lop and crop" (the
//! Bodmin petition). When the Twelve Days were done the plough was drawn forth, "with ale and
//! food" for the plough team (the forthdrawe, Bewley and Billingham 1296-7).
//!
//! * **The asking.** For [`ChristmasDefs::ask_days`] days before Christmas Eve the keeper
//!   bids the player to the lord's dinner, and to bring their faggot.
//! * **The days.** The folk are sent to each station in turn; a station is reached at its hour
//!   once its leader is there, or [`WAIT_H`] late. The player is at it within [`KEEP_M`].
//! * **The stations.** `yule` (Christmas Eve at the chase: the dead oak limb by custom, or the
//!   standing ash the lord's timber; a faggot for the poor house "by hook or by crook"),
//!   `hens` (the Christmas hens at the court oak, a fowl or a penny a house; a rent given grace
//!   at Martinmas, Round 75, comes due), `dinner` (Christmas Day in the hall: the fire the log
//!   makes, the two candles, and the poor house's cloth), `plough` (the plough drawn forth when
//!   the Twelve Days are done; grace for the Twelve Days is paid out of the plough pennies).
//!
//! The places files' `christmas` {reeve, hayward, keeper, foreman, poor, eve, day, plough_day,
//! ask_days, stations [{id, at, kind, name, h}], houses [{who, hen}], hands [..], team
//! [..], rent, candle_h}. Lines in `christmas.yarn` (STAND-IN). Facts: `ch_asked`, `ch_began`,
//! `ch_station`, `ch_kept`, `ch_yule`, `ch_fire`, `ch_due`, `ch_cloth`, `ch_ended`. Save key
//! "christmas".

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, entity_of, errand, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const CH_FILE: &str = "dialogue/shared/christmas";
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

/// A station: `kind` yule, hens, dinner or plough; `h` its hour. The Yule log and the hens are
/// on Christmas Eve ([`ChristmasDefs::eve`]), the dinner on Christmas Day, the plough on
/// [`ChristmasDefs::plough_day`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChStation {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub name: String,
    pub h: f64,
}

/// A house at the court oak on Christmas Eve: a hen, or (`hen` false) a penny for it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HenHouse {
    pub who: String,
    pub hen: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChristmasDefs {
    /// The reeve when no Michaelmas chose one.
    pub reeve: String,
    pub hayward: String,
    pub keeper: String,
    pub foreman: String,
    pub poor: String,
    pub eve: i64,
    pub day: i64,
    pub plough_day: i64,
    pub ask_days: i64,
    pub stations: Vec<ChStation>,
    pub houses: Vec<HenHouse>,
    /// Who carries the Yule log with the foreman.
    pub hands: Vec<String>,
    /// The plough team, who draw the plough forth.
    pub team: Vec<String>,
    /// The rent that comes due when no Martinmas says what it was (pennies).
    pub rent: u64,
    /// How long each of the lord's two candles burns (hours).
    pub candle_h: f64,
}

impl ChristmasDefs {
    pub fn is_empty(&self) -> bool {
        self.reeve.is_empty() || self.stations.is_empty()
    }

    /// A later places file's christmas replaces an earlier one.
    pub fn extend(&mut self, o: ChristmasDefs) {
        if !o.is_empty() {
            *self = o;
        }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 2 }
    }

    pub fn candle_h(&self) -> f64 {
        if self.candle_h > 0.0 {
            self.candle_h
        } else {
            1.0
        }
    }

    pub fn station(&self, kind: &str) -> Option<&ChStation> {
        self.stations.iter().find(|s| s.kind == kind)
    }

    pub fn h(&self, kind: &str, or: f64) -> f64 {
        self.station(kind).map(|s| s.h).unwrap_or(or)
    }

    /// The day station `kind` falls on.
    pub fn day_of(&self, kind: &str) -> i64 {
        match kind {
            "yule" | "hens" => self.eve,
            "plough" => self.plough_day,
            _ => self.day,
        }
    }

    /// The hens brought, and the pennies paid for hens.
    pub fn hens(&self) -> u64 {
        self.houses.iter().filter(|h| h.hen).count() as u64
    }

    pub fn pennies(&self) -> u64 {
        self.houses.iter().filter(|h| !h.hen).count() as u64
    }

    /// The first house that pays a penny for its hen.
    pub fn penny_house(&self) -> Option<&HenHouse> {
        self.houses.iter().find(|h| !h.hen)
    }

    /// The first house with a hen that isn't the poor house.
    pub fn hen_house(&self) -> Option<&HenHouse> {
        self.houses.iter().find(|h| h.hen && h.who != self.poor)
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
            "yule" => {
                add(&self.foreman);
                add(reeve);
                add(&self.poor);
                for w in &self.hands {
                    add(w);
                }
            }
            "hens" => {
                add(reeve);
                add(&self.hayward);
                add(&self.poor);
                for h in &self.houses {
                    add(&h.who);
                }
            }
            "plough" => {
                add(&self.hayward);
                add(reeve);
                add(&self.keeper);
                add(&self.poor);
                for w in &self.team {
                    add(w);
                }
            }
            _ => {
                add(&self.keeper);
                add(reeve);
                add(&self.hayward);
                add(&self.foreman);
                add(&self.poor);
                for h in &self.houses {
                    add(&h.who);
                }
            }
        }
        out
    }

    pub fn everyone(&self, reeve: &str) -> Vec<String> {
        let mut out = Vec::new();
        for k in ["yule", "hens", "dinner", "plough"] {
            for w in self.folk(k, reeve) {
                if !out.contains(&w) {
                    out.push(w);
                }
            }
        }
        out
    }
}

pub fn defs(world: &World) -> ChristmasDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.christmas.clone())
        .unwrap_or_default()
}

/// Where the shots put the stations (by id).
#[derive(Resource, Clone, Debug, Default)]
pub struct ChristmasPlaces {
    pub stations: BTreeMap<String, DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Christmas {
    /// The keeper bade the player to the lord's dinner (the quest's start).
    pub asked: bool,
    /// The Yule log went into the hall.
    pub began: bool,
    pub next: usize,
    pub sent: usize,
    /// The stations whose folk went home (once their words were said).
    pub home: usize,
    pub reached: Vec<String>,
    pub kept: Vec<String>,
    /// The talk that waits for the barks (and any talk) to end.
    pub pending: String,
    /// "", "seen", "dead" (the fallen oak limb, custom's wood), "gerda" (and a faggot for the
    /// poor house), "green" (the standing ash felled, the lord's timber), "late" (the dead oak
    /// without the player's back under it), "passed" (green: a hard reeve felled the ash).
    pub yule: String,
    /// The poor house has a faggot for the hall fire.
    pub faggot: bool,
    /// The hens and the pennies for hens at the court oak.
    pub hens: u64,
    pub pennies: u64,
    /// Whose Martinmas rent comes due, and how much (pennies).
    pub debtor: String,
    pub owed: u64,
    /// "", "none" (nothing due), "seen", "paid" (the player paid it), "twelve" (no distress in
    /// the Twelve Days: till the plough goes out), "ploughed" (the plough pennies paid it),
    /// "pot" (the reeve took the brass pot), "passed" (the pot went without the player).
    pub due: String,
    /// "", "seen", "cloth" (the player's cloth, and what's left on it, went home with the poor
    /// house), "share" (one cloth between them), "none" (bread at the door end), "passed".
    pub cloth: String,
    /// When the first of the lord's candles was lit (game hours; 0: not yet).
    pub lit: f64,
    /// The second candle lit, and burnt out (the drinking done).
    pub second: bool,
    pub out: bool,
    pub ploughed: bool,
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

impl Christmas {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// The fire the log makes in the hall: "bright", "smoke" (green ash), "low" (came late),
    /// "" (no log yet).
    pub fn fire(&self) -> &'static str {
        match self.yule.as_str() {
            "dead" | "gerda" => "bright",
            "green" | "passed" => "smoke",
            "late" => "low",
            _ => "",
        }
    }

    /// The pot went for the rent.
    pub fn pot_taken(&self) -> bool {
        matches!(self.due.as_str(), "pot" | "passed")
    }

    /// The candles at `now` (game hours): 0 unlit, 1 the first burning, 2 the second, 3 out.
    pub fn candle(&self, now: f64, candle_h: f64) -> u8 {
        if self.lit <= 0.0 {
            0
        } else if self.out || now >= self.lit + 2.0 * candle_h {
            3
        } else if self.second || now >= self.lit + candle_h {
            2
        } else {
            1
        }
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
    let mut s = world.resource_mut::<Christmas>();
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
        let s = world.resource::<Christmas>();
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
        let mut s = world.resource_mut::<Christmas>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": CH_FILE, "node": next.node, "owner": next.owner}),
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
        .get_resource::<ChristmasPlaces>()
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

/// The year's reeve is the richest holder (the homage's man at Michaelmas): a hard reeve.
pub fn hard_reeve(world: &World) -> bool {
    crate::martinmas::hard_reeve(world)
}

/// The rent given grace till Christmas at Martinmas (Round 75): who owes it and how much.
pub fn grace_due(world: &World) -> Option<(String, u64)> {
    let m = world.get_resource::<crate::martinmas::Martinmas>()?;
    if m.rent != "grace" || m.debtor.is_empty() {
        return None;
    }
    let owed = if m.owed > 0 {
        m.owed
    } else {
        defs(world).rent.max(1)
    };
    Some((m.debtor.clone(), owed))
}

/// Who leads station `kind` (is waited for there).
fn leader(world: &World, kind: &str) -> String {
    let d = defs(world);
    let pick = match kind {
        "yule" => d.foreman.clone(),
        "dinner" => d.keeper.clone(),
        "plough" => d.hayward.clone(),
        _ => String::new(),
    };
    if pick.is_empty() { reeve(world) } else { pick }
}

/// The days the keeper bids the player to the dinner (before Christmas Eve, not yet asked).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let s = world.get_resource::<Christmas>();
    let done = s.is_some_and(|s| s.asked || s.began || s.ended);
    !done && day >= d.eve - d.ask_days() && day <= d.eve
}

fn facts(world: &mut World) {
    let s = world.resource::<Christmas>().clone();
    set_fact(world, "ch_asked", json!(s.asked));
    set_fact(world, "ch_began", json!(s.began));
    set_fact(
        world,
        "ch_station",
        json!(s.reached.last().cloned().unwrap_or_default()),
    );
    set_fact(world, "ch_kept", json!(s.kept.len()));
    set_fact(world, "ch_yule", json!(s.yule));
    set_fact(world, "ch_fire", json!(s.fire()));
    set_fact(world, "ch_due", json!(s.due));
    set_fact(world, "ch_cloth", json!(s.cloth));
    set_fact(world, "ch_ended", json!(s.ended));
}

fn was_at(world: &World, kind: &str) -> bool {
    let d = defs(world);
    d.station(kind)
        .is_some_and(|st| world.resource::<Christmas>().kept.contains(&st.id))
}

// ------------------------------------------------------------------------------- the asking

pub fn ask(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    if d.is_empty() {
        return Err("There's no dinner in the hall here.".into());
    }
    let s = world.resource::<Christmas>().clone();
    if s.asked {
        return Err("You said you'd come.".into());
    }
    if s.began || s.ended {
        return Err("The log's in the hall already.".into());
    }
    {
        let mut s = world.resource_mut::<Christmas>();
        s.asked = true;
        s.note(format!(
            "{} bade you to the lord's dinner, and to carry the Yule log on Christmas Eve",
            d.keeper
        ));
    }
    facts(world);
    quest_event(world, "ch_asked", &d.keeper, json!({"day": d.day}));
    Ok(())
}

// --------------------------------------------------------------------------------- the days

fn send(world: &mut World, i: usize) {
    let d = defs(world);
    world.resource_mut::<Christmas>().sent = i + 1;
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let Some(at) = station_at(world, i) else {
        return;
    };
    let reeve = reeve(world);
    for (k, who) in d.folk(&st.kind, &reeve).iter().enumerate() {
        errand(world, who, at, "christmas", 1.5 + (k % 6) as f64 * 0.9);
    }
}

fn day_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<Christmas>().clone();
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
    if !late && (talking || !world.resource::<Christmas>().pending.is_empty()) {
        return;
    }
    if world.resource::<Christmas>().sent <= i {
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
        let mut s = world.resource_mut::<Christmas>();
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
        "yule" => {
            world.resource_mut::<Christmas>().began = true;
            says.push(say(&d.foreman, "ChYuleOpen"));
            if hard_reeve(world) {
                says.push(say(&reeve, "ChAshWord"));
            }
            says.push(say(&d.foreman, "ChHookCrook"));
            if kept {
                let mut s = world.resource_mut::<Christmas>();
                s.yule = "seen".into();
                s.pending = "yule".into();
            } else {
                settle_yule(world, if hard_reeve(world) { "passed" } else { "late" });
            }
            if kept {
                quest_event(world, "ch_yule_log", &d.foreman, json!({}));
            }
        }
        "hens" => {
            // A talk never finished at the chase settles as it stands.
            if matches!(world.resource::<Christmas>().yule.as_str(), "" | "seen") {
                settle_yule(world, if hard_reeve(world) { "passed" } else { "late" });
            }
            {
                let mut s = world.resource_mut::<Christmas>();
                s.hens = d.hens();
                s.pennies = d.pennies();
                let line = format!(
                    "the Christmas hens brought to {reeve} under the oak: {} hens and {} \
                     pennies for hens",
                    d.hens(),
                    d.pennies()
                );
                s.note(line);
            }
            says.push(say(&reeve, "ChHensOpen"));
            if let Some(h) = d.hen_house() {
                says.push(say(&h.who, "ChHen"));
            }
            if let Some(h) = d.penny_house() {
                says.push(say(&h.who, "ChPenny"));
            }
            says.push(say(&d.hayward, "ChTally"));
            let due = grace_due(world);
            match &due {
                Some((debtor, owed)) => {
                    {
                        let mut s = world.resource_mut::<Christmas>();
                        s.debtor = debtor.clone();
                        s.owed = *owed;
                        s.version += 1;
                    }
                    says.push(say(&reeve, "ChDueNow"));
                    says.push(say(debtor, "ChCantYet"));
                    if kept {
                        let mut s = world.resource_mut::<Christmas>();
                        s.due = "seen".into();
                        s.pending = "due".into();
                    } else {
                        take_pot(world, "passed");
                    }
                }
                None => settle_due(world, "none"),
            }
            if kept {
                // The quest's role: the debtor (the reeve when nothing is due).
                let who = due.map(|(w, _)| w).unwrap_or_else(|| reeve.clone());
                quest_event(world, "ch_hens", &who, json!({}));
            }
        }
        "dinner" => {
            if world.resource::<Christmas>().due == "seen" {
                take_pot(world, "passed");
            }
            let now = game_hours(world);
            let fire = {
                let mut s = world.resource_mut::<Christmas>();
                s.lit = now;
                let line = format!(
                    "the lord's dinner in the hall: {} lit the first of two candles \"while they \
                     sit and drink\"",
                    d.keeper
                );
                s.note(line);
                s.fire()
            };
            says.push(say(&d.keeper, "ChDinnerOpen"));
            says.push(say(
                &d.foreman,
                match fire {
                    "smoke" => "ChFireSmoke",
                    "low" => "ChFireLow",
                    _ => "ChFireBright",
                },
            ));
            says.push(say(&d.keeper, "ChCandle"));
            if kept {
                let mut s = world.resource_mut::<Christmas>();
                s.cloth = "seen".into();
                s.pending = "cloth".into();
            } else {
                settle_cloth(world, "passed");
            }
            if kept {
                quest_event(world, "ch_dinner", &d.poor, json!({}));
            }
        }
        "plough" => {
            if matches!(world.resource::<Christmas>().cloth.as_str(), "" | "seen") {
                settle_cloth(world, "passed");
            }
            let first = d.team.first().cloned().unwrap_or_default();
            says.push(say(&first, "ChForth"));
            says.push(say(&d.keeper, "ChPloughAle"));
            world.resource_mut::<Christmas>().ploughed = true;
            if world.resource::<Christmas>().due == "twelve" {
                if kept {
                    settle_due(world, "ploughed");
                    says.push(say(&first, "ChPloughPays"));
                    let debtor = world.resource::<Christmas>().debtor.clone();
                    says.push(say(&debtor, "ChThanks"));
                } else {
                    take_pot(world, "passed");
                }
            }
            says.push(say(&reeve, "ChTwelveDone"));
        }
        _ => {}
    }
    if hear {
        queue(world, says);
    }
    if i + 1 >= d.stations.len() && world.resource::<Christmas>().pending.is_empty() {
        end_days(world);
    }
    facts(world);
}

fn end_days(world: &mut World) {
    let d = defs(world);
    let reeve = reeve(world);
    {
        let s = world.resource::<Christmas>().clone();
        if s.ended {
            return;
        }
        if matches!(s.cloth.as_str(), "" | "seen") {
            settle_cloth(world, "passed");
        }
        if s.due == "twelve" {
            take_pot(world, "passed");
        }
    }
    let kept = {
        let mut s = world.resource_mut::<Christmas>();
        s.ended = true;
        let kept = s.kept.len();
        let line = format!(
            "the Twelve Days done and the plough out; you were at {kept} of {} stations",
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
            "kept Christmas with the vill",
            &d.keeper,
        );
    }
    for w in d.everyone(&reeve) {
        dismiss(world, &w);
    }
    facts(world);
    quest_event(world, "ch_ended", &d.keeper, json!({"kept": kept}));
}

/// A station's folk go home once its words are said, unless the next station is the same day
/// (its errands take them on). The dinner's folk sit till the second candle is out.
fn home_step(world: &mut World) {
    let d = defs(world);
    let i = {
        let s = world.resource::<Christmas>();
        if s.home >= s.next || !s.pending.is_empty() || !s.queue.is_empty() {
            return;
        }
        s.home
    };
    if crate::arms::talking(world) {
        return;
    }
    let Some(st) = d.stations.get(i).cloned() else {
        world.resource_mut::<Christmas>().home = i + 1;
        return;
    };
    if st.kind == "dinner" && !world.resource::<Christmas>().out {
        return;
    }
    world.resource_mut::<Christmas>().home = i + 1;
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

/// The lord's candles: the second lit when the first burns down, and the drinking done when
/// the second is out.
fn candle_step(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    let s = world.resource::<Christmas>().clone();
    if s.lit <= 0.0 || s.out {
        return;
    }
    let c = s.candle(now, d.candle_h());
    let hear = {
        let i = d.stations.iter().position(|x| x.kind == "dinner");
        let at = i.and_then(|i| station_at(world, i));
        let me = me_at(world);
        at.zip(me).is_some_and(|(a, p)| flat(a, p) <= HEAR_M)
    };
    if c >= 2 && !s.second {
        world.resource_mut::<Christmas>().second = true;
        if hear {
            queue(world, vec![say(&d.keeper, "ChSecond")]);
        }
    }
    if c >= 3 {
        {
            let mut s = world.resource_mut::<Christmas>();
            s.second = true;
            s.out = true;
            s.note("the second candle burnt out, and the drinking was done".into());
        }
        if hear {
            queue(world, vec![say(&d.keeper, "ChCandleOut")]);
        }
        facts(world);
    }
}

/// The station's talk starts once its barks are said (and any other talk is over).
fn pending_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Christmas>().clone();
    if s.pending.is_empty() || !s.queue.is_empty() || crate::arms::talking(world) {
        return;
    }
    let reeve = reeve(world);
    let (node, owner) = match s.pending.as_str() {
        "yule" => ("ChYule", d.foreman.clone()),
        "due" => ("ChDue", reeve.clone()),
        "cloth" => ("ChCloth", d.poor.clone()),
        _ => ("", String::new()),
    };
    world.resource_mut::<Christmas>().pending.clear();
    if node.is_empty() || !alive(world, &owner) || !has_api(world, "story.start") {
        // Nobody to put it to: it settles as it stands.
        match s.pending.as_str() {
            "yule" => settle_yule(world, if hard_reeve(world) { "passed" } else { "late" }),
            "due" => take_pot(world, "passed"),
            "cloth" => settle_cloth(world, "passed"),
            _ => {}
        }
        facts(world);
        return;
    }
    let _ = call_api(
        world,
        "story.start",
        json!({"path": CH_FILE, "node": node, "owner": owner}),
    );
}

// ----------------------------------------------------------------------------- the Yule log

fn settle_yule(world: &mut World, out: &str) {
    let d = defs(world);
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Christmas>();
        if !matches!(s.yule.as_str(), "" | "seen") {
            return;
        }
        s.yule = out.into();
        s.faggot = out == "gerda";
        let foreman = &d.foreman;
        let poor = &d.poor;
        let line = match out {
            "dead" => {
                "the fallen oak limb went to the hall on every back, yours with them, by noon"
                    .to_string()
            }
            "gerda" => format!(
                "the fallen oak limb went to the hall by noon, and a faggot of dead wood for \
                 {poor}, by hook or by crook"
            ),
            "green" => {
                format!("{foreman} felled the standing ash for the Yule fire: the lord's timber")
            }
            "late" => "the fallen oak limb came to the hall late, a hand short".to_string(),
            _ => format!("{reeve} had the standing ash down for the Yule fire: the lord's timber"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "yule") {
        quest_event(world, "ch_yule", &d.foreman, json!({"how": out}));
    }
}

/// At the chase, the Yule log: `how` dead (the fallen oak limb, every back to it), gerda
/// (`pass` the persuasion: and a faggot for the poor house; failed, just the oak), green (the
/// standing ash).
pub fn yule(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Christmas>().yule != "seen" {
        return Err("The log's cut.".into());
    }
    let out = match (how, pass) {
        ("dead", _) | ("gerda", false) => {
            deed(
                world,
                "good",
                1.0,
                "put their back under the Yule log",
                &d.foreman,
            );
            "dead"
        }
        ("gerda", true) => {
            deed(
                world,
                "good",
                1.0,
                "put their back under the Yule log",
                &d.foreman,
            );
            deed(
                world,
                "good",
                2.0,
                "gathered them a faggot for the hall fire",
                &d.poor,
            );
            queue(world, vec![say(&d.poor, "ChFaggot")]);
            "gerda"
        }
        ("green", _) => {
            deed(
                world,
                "bad",
                1.0,
                "felled a standing tree in the lord's chase",
                &d.hayward,
            );
            queue(world, vec![say(&d.hayward, "ChPresentAsh")]);
            "green"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_yule(world, out);
    Ok(out.into())
}

// ------------------------------------------------------------------------- the Christmas hens

fn settle_due(world: &mut World, out: &str) {
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Christmas>();
        let debtor = s.debtor.clone();
        let owed = s.owed;
        s.due = out.into();
        let line = match out {
            "paid" => format!("you paid {debtor}'s {owed} pennies under the oak"),
            "twelve" => format!(
                "{reeve} let {debtor}'s rent stand till the plough goes out: no distress in the \
                 Twelve Days"
            ),
            "ploughed" => {
                format!("the plough pennies gathered at the doors paid {debtor}'s {owed} pennies")
            }
            _ => String::new(),
        };
        if !line.is_empty() {
            s.note(line);
        }
    }
    facts(world);
}

/// The reeve takes the debtor's brass pot for the rent (`out` pot, or passed without the
/// player).
fn take_pot(world: &mut World, out: &str) {
    let reeve = reeve(world);
    {
        let mut s = world.resource_mut::<Christmas>();
        if s.debtor.is_empty() || s.pot_taken() || matches!(s.due.as_str(), "paid" | "ploughed") {
            return;
        }
        s.due = out.into();
        let line = format!(
            "{reeve} took {}'s brass pot for {} pennies of Martinmas rent",
            s.debtor, s.owed
        );
        s.note(line);
    }
    facts(world);
}

/// Under the oak, the rent given grace at Martinmas: `how` pay (the player pays), twelve
/// (`pass` the persuasion: no distress in the Twelve Days; failed, the pot goes), or leave.
pub fn due(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let s = world.resource::<Christmas>().clone();
    if s.due != "seen" || s.debtor.is_empty() {
        return Err("Nothing's due.".into());
    }
    let reeve = reeve(world);
    let out = match (how, pass) {
        ("pay", _) => {
            pay(world, s.owed.max(1), &reeve)?;
            deed(
                world,
                "good",
                2.0,
                "paid their rent at Christmas",
                &s.debtor,
            );
            queue(world, vec![say(&s.debtor, "ChPaidFor")]);
            settle_due(world, "paid");
            "paid"
        }
        ("twelve", true) => {
            deed(world, "good", 1.0, "won them the Twelve Days", &s.debtor);
            queue(world, vec![say(&reeve, "ChTwelveGrace")]);
            settle_due(world, "twelve");
            "twelve"
        }
        ("twelve", false) | ("leave", _) => {
            if how == "leave" {
                deed(
                    world,
                    "bad",
                    1.0,
                    "stood by while their pot was taken at Christmas",
                    &s.debtor,
                );
            }
            queue(world, vec![say(&s.debtor, "ChPot")]);
            take_pot(world, "pot");
            "pot"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    facts(world);
    quest_event(world, "ch_due", &s.debtor, json!({"how": out}));
    Ok(out.into())
}

// ----------------------------------------------------------------------- the lord's dinner

fn settle_cloth(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Christmas>();
        if !matches!(s.cloth.as_str(), "" | "seen") {
            return;
        }
        s.cloth = out.into();
        let poor = &d.poor;
        let line = match out {
            "cloth" => format!(
                "you gave {poor} your cloth, and all that was left on it went home with them"
            ),
            "share" => format!("you and {poor} ate off one cloth"),
            "none" => format!("{poor} ate bread at the door end, with no cloth to carry home"),
            _ => format!("{poor} ate at the door end"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "dinner") {
        quest_event(world, "ch_cloth", &d.poor, json!({"how": out}));
    }
}

/// At the dinner, the poor house came without a cloth: `how` cloth (the player's own, to take
/// home what's left on it), share (eat off one cloth), or none.
pub fn cloth(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Christmas>().cloth != "seen" {
        return Err("Every cloth is spread.".into());
    }
    let out = match how {
        "cloth" => {
            deed(
                world,
                "good",
                2.0,
                "gave them their cloth at the lord's dinner",
                &d.poor,
            );
            queue(world, vec![say(&d.foreman, "ChLeftOnCloth")]);
            "cloth"
        }
        "share" => {
            deed(
                world,
                "good",
                1.0,
                "shared their cloth at the lord's dinner",
                &d.poor,
            );
            "share"
        }
        "none" => {
            deed(
                world,
                "bad",
                1.0,
                "left them at the door end at the lord's dinner",
                &d.keeper,
            );
            "none"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_cloth(world, out);
    Ok(out.into())
}

// ------------------------------------------------------------------------------ the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Christmas::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Christmas>().quiet {
        day_step(world);
        pending_step(world);
        candle_step(world);
        home_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("christmas", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Christmas::default);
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
        "is_ch_reeve" => json!(reeve(world) == me),
        "is_ch_hayward" => json!(!d.hayward.is_empty() && d.hayward == me),
        "is_ch_keeper" => json!(!d.keeper.is_empty() && d.keeper == me),
        "is_ch_foreman" => json!(!d.foreman.is_empty() && d.foreman == me),
        "is_ch_poor" => json!(!d.poor.is_empty() && d.poor == me),
        "is_ch_team" => json!(d.team.contains(&me)),
        "ch_hen_of" => json!(d.houses.iter().any(|h| h.who == me && h.hen)),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, _arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Christmas>().clone();
    let (day, _) = now_day_hour(world);
    let now = game_hours(world);
    let hour = |h: f64| h.floor() as i64;
    match what {
        "ch_asking" => json!(asking(world)),
        "ch_asked" => json!(s.asked),
        "ch_eve" => json!(day == d.eve && !s.ended),
        "ch_christmas" => json!(day == d.day && !s.ended),
        "ch_twelve" => json!(day >= d.day && day < d.plough_day),
        "ch_season" => json!(day >= d.eve - d.ask_days() && day <= d.plough_day && !s.ended),
        "ch_ended" => json!(s.ended),
        "ch_reeve" => json!(reeve(world)),
        "ch_hayward" => json!(d.hayward),
        "ch_keeper" => json!(d.keeper),
        "ch_foreman" => json!(d.foreman),
        "ch_poor" => json!(d.poor),
        "ch_yule_h" => json!(hour(d.h("yule", 9.0))),
        "ch_hens_h" => json!(hour(d.h("hens", 15.0))),
        "ch_dinner_h" => json!(hour(d.h("dinner", 12.0))),
        "ch_plough_h" => json!(hour(d.h("plough", 8.0))),
        "ch_houses" => json!(d.houses.len()),
        "ch_hens" => json!(d.hens()),
        "ch_pennies" => json!(d.pennies()),
        "ch_pennies_for" => json!(match d.pennies() {
            0 => "no pennies".to_string(),
            1 => "a penny in place of a hen".to_string(),
            n => format!("{n} pennies in place of hens"),
        }),
        "ch_penny_house" => json!(d.penny_house().map(|h| h.who.clone()).unwrap_or_default()),
        "ch_yule" => json!(s.yule),
        "ch_fire" => json!(s.fire()),
        "ch_faggot" => json!(s.faggot),
        "ch_debtor" => json!(s.debtor),
        "ch_debtor_poor" => json!(!s.debtor.is_empty() && s.debtor == d.poor),
        "ch_owed" => json!(s.owed),
        "ch_due" => json!(s.due),
        "ch_pot_taken" => json!(s.pot_taken()),
        "ch_cloth" => json!(s.cloth),
        "ch_candle" => json!(s.candle(now, d.candle_h())),
        "ch_hard_reeve" => json!(hard_reeve(world)),
        "ch_kept_n" => json!(s.kept.len()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Christmas>() else {
        return json!({"reached": [], "kept": [], "notes": []});
    };
    let now = game_hours(world);
    let candle = s.candle(now, defs(world).candle_h());
    json!({"asked": s.asked, "began": s.began, "next": s.next, "sent": s.sent,
           "reached": s.reached, "kept": s.kept, "pending": s.pending, "yule": s.yule,
           "fire": s.fire(), "faggot": s.faggot, "hens": s.hens, "pennies": s.pennies,
           "debtor": s.debtor, "owed": s.owed, "due": s.due, "cloth": s.cloth, "lit": s.lit,
           "candle": candle, "ploughed": s.ploughed, "ended": s.ended,
           "reeve": reeve(world), "notes": s.notes})
}

pub fn restore(world: &mut World, saved: Christmas) {
    let mut s = world.get_resource_or_insert_with(Christmas::default);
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
    app.init_resource::<Christmas>();
    app.register_api(
        "story.christmas",
        "Christmas: the Yule log, the Christmas hens, the lord's dinner and the plough. {act: \
         \"ask\"} the player said they'd come to the dinner; {act: \"yule\", how: \
         dead|gerda|green, pass} at the chase; {act: \"due\", how: pay|twelve|leave, pass} for \
         the rent given grace at Martinmas; {act: \"cloth\", how: cloth|share|none} at the \
         dinner; {act: \"reach\"} the next station reached now; {act: \"at\", stations: {id: \
         [x, y, z]}} the shots' places; {act: \"quiet\", quiet}; {act: \"hold\", hold} the \
         words not yet said held back; {act: \"hush\"} dropped. Returns the state.",
        r#"{"act": "cloth", "how": "cloth"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let pass = args.get("pass").and_then(Json::as_bool).unwrap_or(false);
            world.get_resource_or_insert_with(Christmas::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world).map(|_| json!({"ok": true}))),
                "yule" => {
                    done(yule(world, &s("how"), pass).map(|r| json!({"ok": true, "yule": r})))
                }
                "due" => done(due(world, &s("how"), pass).map(|r| json!({"ok": true, "due": r}))),
                "cloth" => done(cloth(world, &s("how")).map(|r| json!({"ok": true, "cloth": r}))),
                "reach" => {
                    let i = world.resource::<Christmas>().next;
                    if i < defs(world).stations.len() {
                        send(world, i);
                        reach(world, i, false);
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": "Christmas is past."})
                    }
                }
                "at" => {
                    let mut p = world
                        .get_resource::<ChristmasPlaces>()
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
                    world.resource_mut::<Christmas>().quiet = q;
                    json!({"ok": true})
                }
                "hold" => {
                    let h = args.get("hold").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Christmas>().held = h;
                    json!({"ok": true})
                }
                "hush" => {
                    world.resource_mut::<Christmas>().queue.clear();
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
