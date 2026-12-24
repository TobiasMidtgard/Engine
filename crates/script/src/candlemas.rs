//! Candlemas: the candles, the meadow put in defence, the gap in the hedge and the lambing fold
//! (Round 77, research §83).
//!
//! On many manors the meadow was common from the hay harvest to Candlemas, the Purification
//! (2 February): at Eynsham the abbot's tenants had common "in pratis post fenum levatum et
//! asportatum usque ad festum purificacionis beate Marie" (43 Edw. III, after Vinogradoff).
//! Then it went into "defence", every beast off it and the gaps stopped, and "the time of the
//! 'defence' extends commonly to 'Lammas-day'; hence the expression 'Lammas-meadow'". At
//! Yatesbury in 1309 the ox pasture was common for the tenants' sheep from 11 November to
//! 2 February (VCH Wilts iv). Lambing came on in the fold, and lambs died: on three of the
//! bishop of Winchester's manors in 1235, 1,051 of 2,418 lambs and yearlings; shepherds were
//! paid in wages, grain and lambs, and lambs were to be "treated kindly and without violence"
//! (Jean de Brie, 1379). And the folk saying, half your wood and half your hay at Candlemas.
//!
//! * **The asking.** For [`CandlemasDefs::ask_days`] days before Candlemas the hayward asks the
//!   player to help put the meadow in defence.
//! * **The day.** The folk are sent to each station in turn; a station is reached at its hour
//!   once its leader is there, or [`WAIT_H`] late. The player is at it within [`KEEP_M`].
//! * **The stations.** `candles` (the candles blessed at the shrine, the plough light Round 76's
//!   plough pennies bought), `mead` (the meadow put in defence: the richest holder's horse stays
//!   on, and the poor house's ewe with no hay left), `gap` (a gap in the meadow's hedge where a
//!   house's stretch is unmended), `fold` (the night in the lord's lambing fold: a ewe dies and
//!   leaves a twin, another's lamb is born dead, and the shepherd sets the twin on), `count`
//!   (first light, the reeve counts the ewes for the roll: one short, and was she sold?).
//!
//! The places files' `candlemas` {reeve, hayward, keeper, shepherd, poor, horse_owner, gap_house,
//! day, ask_days, stations [{id, at, kind, name, h}], houses [..], ewes, lambs, truss, pound}.
//! Lines in `candlemas.yarn` (STAND-IN). Facts: `cm_asked`, `cm_began`, `cm_station`,
//! `cm_kept`, `cm_horse`, `cm_ewe`, `cm_gap`, `cm_mead`, `cm_fold`, `cm_count`, `cm_ended`. Save
//! key "candlemas".

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, entity_of, errand, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const CM_FILE: &str = "dialogue/shared/candlemas";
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

/// A station: `kind` candles, mead, gap, fold or count; `h` its hour. The count is the morning
/// after Candlemas, the rest on [`CandlemasDefs::day`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CmStation {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub name: String,
    pub h: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CandlemasDefs {
    /// The reeve when no Michaelmas chose one.
    pub reeve: String,
    pub hayward: String,
    pub keeper: String,
    /// Who keeps the lord's ewes (the shepherd hired at Michaelmas, Round 74).
    pub shepherd: String,
    pub poor: String,
    /// Whose horse stays on the meadow (the richest holder).
    pub horse_owner: String,
    /// The house whose acre butts on the gap in the meadow's hedge.
    pub gap_house: String,
    pub day: i64,
    pub ask_days: i64,
    pub stations: Vec<CmStation>,
    /// The houses that bring a candle to the shrine.
    pub houses: Vec<String>,
    /// The lord's ewes on the roll at Michaelmas, and the lambs dropped before Candlemas night.
    pub ewes: u64,
    pub lambs: u64,
    /// A truss of hay (pennies), and the pound loose at the pinfold (pennies).
    pub truss: u64,
    pub pound: u64,
}

impl CandlemasDefs {
    pub fn is_empty(&self) -> bool {
        self.hayward.is_empty() || self.stations.is_empty()
    }

    /// A later places file's candlemas replaces an earlier one.
    pub fn extend(&mut self, o: CandlemasDefs) {
        if !o.is_empty() {
            *self = o;
        }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 2 }
    }

    pub fn truss(&self) -> u64 {
        self.truss.max(1)
    }

    pub fn pound(&self) -> u64 {
        self.pound.max(1)
    }

    pub fn station(&self, kind: &str) -> Option<&CmStation> {
        self.stations.iter().find(|s| s.kind == kind)
    }

    pub fn h(&self, kind: &str, or: f64) -> f64 {
        self.station(kind).map(|s| s.h).unwrap_or(or)
    }

    /// The day station `kind` falls on: the count the morning after.
    pub fn day_of(&self, kind: &str) -> i64 {
        if kind == "count" {
            self.day + 1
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
            "candles" => {
                add(&self.keeper);
                add(&self.hayward);
                add(&self.poor);
                for w in &self.houses {
                    add(w);
                }
            }
            "mead" => {
                add(&self.hayward);
                add(&self.horse_owner);
                add(&self.poor);
                add(reeve);
            }
            "gap" => {
                add(&self.hayward);
                add(&self.gap_house);
            }
            "fold" => add(&self.shepherd),
            _ => {
                add(reeve);
                add(&self.shepherd);
            }
        }
        out
    }

    pub fn everyone(&self, reeve: &str) -> Vec<String> {
        let mut out = Vec::new();
        for k in ["candles", "mead", "gap", "fold", "count"] {
            for w in self.folk(k, reeve) {
                if !out.contains(&w) {
                    out.push(w);
                }
            }
        }
        out
    }
}

pub fn defs(world: &World) -> CandlemasDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.candlemas.clone())
        .unwrap_or_default()
}

/// Where the shots put the stations (by id).
#[derive(Resource, Clone, Debug, Default)]
pub struct CandlemasPlaces {
    pub stations: BTreeMap<String, DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Candlemas {
    /// The hayward asked the player to help put the meadow in defence (the quest's start).
    pub asked: bool,
    /// The candles were blessed.
    pub began: bool,
    pub next: usize,
    pub sent: usize,
    /// The stations whose folk went home (once their words were said).
    pub home: usize,
    pub reached: Vec<String>,
    pub kept: Vec<String>,
    /// The talk that waits for the barks (and any talk) to end.
    pub pending: String,
    /// Who came to the shrine without a candle ("" everyone had one).
    pub unlit: String,
    /// The plough light burned (Round 76's plough was drawn forth).
    pub plough_light: bool,
    /// "", "seen", "driven" (the player drove it off), "pound" (to the pinfold, the owner pays
    /// the pound loose), "left" (it grazed on), "passed" (nobody moved the richest holder's horse).
    pub horse: String,
    /// "", "seen", "truss" (the player bought the poor house a truss of hay), "verge" (the
    /// reeve let it graze the lane verge), "pound" (to the pinfold: the ewe is sold), "passed".
    pub ewe: String,
    /// "", "seen", "stopped" (the player stopped it with hurdles), "presented" (the house to be
    /// amerced at the next court), "left" (beasts in by night), "passed".
    pub gap: String,
    /// "", "seen", "lantern" (the player held the lantern and the twin was set on), "ewe" (the
    /// player held the ewe while the shepherd tied the coat on), "home" (the player went home:
    /// the twin died), "passed" (the shepherd alone: the twin died).
    pub fold: String,
    /// "", "seen", "vouched" (the player saw the ewe die: the fell on the roll and the
    /// shepherd's lamb of the year given), "believed" (the shepherd's word taken), "docked"
    /// (the shepherd's lamb kept back for the ewe), "passed".
    pub count: String,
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

impl Candlemas {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// The meadow come Lammas: "kept" (in defence from Candlemas), "bitten" (a horse grazed on,
    /// or beasts in through the gap), "" (not yet put in defence).
    pub fn mead(&self) -> &'static str {
        let horse_on = matches!(self.horse.as_str(), "left" | "passed");
        let gap_open = matches!(self.gap.as_str(), "left" | "passed");
        if matches!(self.horse.as_str(), "" | "seen") {
            ""
        } else if horse_on || gap_open {
            "bitten"
        } else {
            "kept"
        }
    }

    /// The twin was set on the ewe that lost her lamb, and lives.
    pub fn fostered(&self) -> bool {
        matches!(self.fold.as_str(), "lantern" | "ewe")
    }

    /// The shepherd had their lamb of the year.
    pub fn lamb_given(&self) -> bool {
        matches!(self.count.as_str(), "vouched" | "believed")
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
    let mut s = world.resource_mut::<Candlemas>();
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
        let s = world.resource::<Candlemas>();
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
        let mut s = world.resource_mut::<Candlemas>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": CM_FILE, "node": next.node, "owner": next.owner}),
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
        .get_resource::<CandlemasPlaces>()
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

/// The year's reeve is the richest holder (the homage's choice at Michaelmas), or the holder
/// whose horse grazes the meadow: a hard reeve.
pub fn hard_reeve(world: &World) -> bool {
    let owner = defs(world).horse_owner;
    crate::martinmas::hard_reeve(world) || (!owner.is_empty() && reeve(world) == owner)
}

/// The shepherd was hired at the Michaelmas fair (Round 74): they wear its ribbons.
pub fn shepherd_hired(world: &World) -> bool {
    let d = defs(world);
    world
        .get_resource::<crate::michaelmas::Michaelmas>()
        .is_some_and(|m| m.hired.contains(&d.shepherd))
}

/// Who leads station `kind` (is waited for there).
fn leader(world: &World, kind: &str) -> String {
    let d = defs(world);
    let pick = match kind {
        "candles" => d.keeper.clone(),
        "mead" | "gap" => d.hayward.clone(),
        "fold" => d.shepherd.clone(),
        _ => String::new(),
    };
    if pick.is_empty() { reeve(world) } else { pick }
}

/// The days the hayward asks the player's help (before Candlemas, not yet asked).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let s = world.get_resource::<Candlemas>();
    let done = s.is_some_and(|s| s.asked || s.began || s.ended);
    !done && day >= d.day - d.ask_days() && day <= d.day
}

fn facts(world: &mut World) {
    let s = world.resource::<Candlemas>().clone();
    set_fact(world, "cm_asked", json!(s.asked));
    set_fact(world, "cm_began", json!(s.began));
    set_fact(
        world,
        "cm_station",
        json!(s.reached.last().cloned().unwrap_or_default()),
    );
    set_fact(world, "cm_kept", json!(s.kept.len()));
    set_fact(world, "cm_horse", json!(s.horse));
    set_fact(world, "cm_ewe", json!(s.ewe));
    set_fact(world, "cm_gap", json!(s.gap));
    set_fact(world, "cm_mead", json!(s.mead()));
    set_fact(world, "cm_fold", json!(s.fold));
    set_fact(world, "cm_count", json!(s.count));
    set_fact(world, "cm_ended", json!(s.ended));
}

fn was_at(world: &World, kind: &str) -> bool {
    let d = defs(world);
    d.station(kind)
        .is_some_and(|st| world.resource::<Candlemas>().kept.contains(&st.id))
}

// ------------------------------------------------------------------------------- the asking

pub fn ask(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    if d.is_empty() {
        return Err("There's no meadow to put in defence here.".into());
    }
    let s = world.resource::<Candlemas>().clone();
    if s.asked {
        return Err("You said you'd come.".into());
    }
    if s.began || s.ended {
        return Err("Candlemas has come.".into());
    }
    {
        let mut s = world.resource_mut::<Candlemas>();
        s.asked = true;
        s.note(format!(
            "{} asked your help to put the meadow in defence at Candlemas",
            d.hayward
        ));
    }
    facts(world);
    quest_event(world, "cm_asked", &d.hayward, json!({"day": d.day}));
    Ok(())
}

// --------------------------------------------------------------------------------- the days

fn send(world: &mut World, i: usize) {
    let d = defs(world);
    world.resource_mut::<Candlemas>().sent = i + 1;
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let Some(at) = station_at(world, i) else {
        return;
    };
    let reeve = reeve(world);
    for (k, who) in d.folk(&st.kind, &reeve).iter().enumerate() {
        errand(world, who, at, "candlemas", 1.5 + (k % 6) as f64 * 0.9);
    }
}

fn day_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<Candlemas>().clone();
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
    if !late && (talking || !world.resource::<Candlemas>().pending.is_empty()) {
        return;
    }
    if world.resource::<Candlemas>().sent <= i {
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
        let mut s = world.resource_mut::<Candlemas>();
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
        "candles" => {
            let (unlit, light) = {
                let ch = world.get_resource::<crate::christmas::Christmas>();
                let unlit = if ch.is_some_and(|c| c.pot_taken() && c.debtor == d.poor) {
                    d.poor.clone()
                } else {
                    String::new()
                };
                (unlit, ch.is_some_and(|c| c.ploughed))
            };
            {
                let mut s = world.resource_mut::<Candlemas>();
                s.began = true;
                s.unlit = unlit.clone();
                s.plough_light = light;
                let line = if light {
                    format!(
                        "the candles blessed at the shrine by {}, and the plough light lit",
                        d.keeper
                    )
                } else {
                    format!("the candles blessed at the shrine by {}", d.keeper)
                };
                s.note(line);
            }
            says.push(say(&d.keeper, "CmCandlesOpen"));
            if light {
                says.push(say(&d.keeper, "CmPloughLight"));
            }
            if !unlit.is_empty() {
                says.push(say(&unlit, "CmNoCandle"));
            }
            says.push(say(&d.hayward, "CmHalfHay"));
            if kept {
                quest_event(world, "cm_candles", &d.keeper, json!({}));
            }
        }
        "mead" => {
            says.push(say(&d.hayward, "CmMeadOpen"));
            says.push(say(&d.horse_owner, "CmHorseStays"));
            if kept {
                let mut s = world.resource_mut::<Candlemas>();
                s.horse = "seen".into();
                s.ewe = "seen".into();
                s.pending = "horse".into();
            } else {
                settle_horse(world, "passed");
                settle_ewe(world, "passed");
            }
            if kept {
                quest_event(world, "cm_mead", &d.horse_owner, json!({}));
            }
        }
        "gap" => {
            settle_mead_unsaid(world);
            says.push(say(&d.hayward, "CmGapOpen"));
            says.push(say(&d.gap_house, "CmGapHouse"));
            if kept {
                let mut s = world.resource_mut::<Candlemas>();
                s.gap = "seen".into();
                s.pending = "gap".into();
            } else {
                settle_gap(world, "passed");
            }
            if kept {
                quest_event(world, "cm_gap", &d.gap_house, json!({}));
            }
        }
        "fold" => {
            if matches!(world.resource::<Candlemas>().gap.as_str(), "" | "seen") {
                settle_gap(world, "passed");
            }
            says.push(say(&d.shepherd, "CmFoldOpen"));
            says.push(say(&d.shepherd, "CmEweDead"));
            if kept {
                let mut s = world.resource_mut::<Candlemas>();
                s.fold = "seen".into();
                s.pending = "fold".into();
            } else {
                settle_fold(world, "passed");
            }
            if kept {
                quest_event(world, "cm_fold", &d.shepherd, json!({}));
            }
        }
        "count" => {
            if matches!(world.resource::<Candlemas>().fold.as_str(), "" | "seen") {
                settle_fold(world, "passed");
            }
            says.push(say(&reeve, "CmCountOpen"));
            says.push(say(&d.shepherd, "CmShepherdWord"));
            if hard_reeve(world) {
                says.push(say(&reeve, "CmCountHard"));
            }
            if kept {
                let mut s = world.resource_mut::<Candlemas>();
                s.count = "seen".into();
                s.pending = "count".into();
            } else {
                settle_count(world, "passed");
            }
        }
        _ => {}
    }
    if hear {
        queue(world, says);
    }
    if i + 1 >= d.stations.len() && world.resource::<Candlemas>().pending.is_empty() {
        end_days(world);
    }
    facts(world);
}

/// Talks at the meadow never finished settle as they stand.
fn settle_mead_unsaid(world: &mut World) {
    let s = world.resource::<Candlemas>().clone();
    if matches!(s.horse.as_str(), "" | "seen") {
        settle_horse(world, "passed");
    }
    if matches!(s.ewe.as_str(), "" | "seen") {
        settle_ewe(world, "passed");
    }
}

fn end_days(world: &mut World) {
    let d = defs(world);
    let reeve = reeve(world);
    {
        let s = world.resource::<Candlemas>().clone();
        if s.ended {
            return;
        }
        if matches!(s.count.as_str(), "" | "seen") {
            settle_count(world, "passed");
        }
    }
    let kept = {
        let mut s = world.resource_mut::<Candlemas>();
        s.ended = true;
        let kept = s.kept.len();
        let line = format!(
            "Candlemas done, the meadow in defence till Lammas; you were at {kept} of {} \
             stations",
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
            "put the meadow in defence with the vill",
            &d.hayward,
        );
    }
    for w in d.everyone(&reeve) {
        dismiss(world, &w);
    }
    facts(world);
    quest_event(world, "cm_ended", &d.hayward, json!({"kept": kept}));
}

/// A station's folk go home once its words are said, unless the next station is the same day
/// (its errands take them on).
fn home_step(world: &mut World) {
    let d = defs(world);
    let i = {
        let s = world.resource::<Candlemas>();
        if s.home >= s.next || !s.pending.is_empty() || !s.queue.is_empty() {
            return;
        }
        s.home
    };
    if crate::arms::talking(world) {
        return;
    }
    let Some(st) = d.stations.get(i).cloned() else {
        world.resource_mut::<Candlemas>().home = i + 1;
        return;
    };
    world.resource_mut::<Candlemas>().home = i + 1;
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
    let s = world.resource::<Candlemas>().clone();
    if s.pending.is_empty() || !s.queue.is_empty() || crate::arms::talking(world) {
        return;
    }
    let reeve = reeve(world);
    let (node, owner) = match s.pending.as_str() {
        "horse" => ("CmHorse", d.hayward.clone()),
        "ewe" => ("CmEwe", d.hayward.clone()),
        "gap" => ("CmGap", d.hayward.clone()),
        "fold" => ("CmFold", d.shepherd.clone()),
        "count" => ("CmCount", reeve.clone()),
        _ => ("", String::new()),
    };
    world.resource_mut::<Candlemas>().pending.clear();
    if node.is_empty() || !alive(world, &owner) || !has_api(world, "story.start") {
        // Nobody to put it to: it settles as it stands.
        match s.pending.as_str() {
            "horse" => {
                settle_horse(world, "passed");
                settle_ewe(world, "passed");
            }
            "ewe" => settle_ewe(world, "passed"),
            "gap" => settle_gap(world, "passed"),
            "fold" => settle_fold(world, "passed"),
            "count" => settle_count(world, "passed"),
            _ => {}
        }
        let d = defs(world);
        if world.resource::<Candlemas>().next >= d.stations.len() {
            end_days(world);
        }
        facts(world);
        return;
    }
    let _ = call_api(
        world,
        "story.start",
        json!({"path": CM_FILE, "node": node, "owner": owner}),
    );
}

// ------------------------------------------------------------------------------ the meadow

fn settle_horse(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Candlemas>();
        if !matches!(s.horse.as_str(), "" | "seen") {
            return;
        }
        s.horse = out.into();
        let owner = &d.horse_owner;
        let line = match out {
            "driven" => format!("you drove {owner}'s horse off the meadow"),
            "pound" => format!(
                "{}'s horse went to the pinfold, and {owner} paid the pound loose",
                owner
            ),
            "left" => format!("{owner}'s horse grazed on in the meadow put in defence"),
            _ => format!("nobody moved {owner}'s horse off the meadow"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "mead") {
        quest_event(world, "cm_horse", &d.horse_owner, json!({"how": out}));
    }
}

fn settle_ewe(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Candlemas>();
        if !matches!(s.ewe.as_str(), "" | "seen") {
            return;
        }
        s.ewe = out.into();
        let poor = &d.poor;
        let line = match out {
            "truss" => {
                format!("you bought {poor} a truss of hay, and their ewe came off the meadow")
            }
            "verge" => format!("{poor}'s ewe went to graze the lane verge till the grass comes"),
            "pound" => format!("{poor}'s ewe went to the pinfold, to be sold"),
            _ => format!("{poor}'s ewe went to the pinfold with no hay to go home to"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "mead") {
        quest_event(world, "cm_ewe", &d.poor, json!({"how": out}));
    }
}

/// At the meadow, the richest holder's horse still on it: `how` drive (`pass` the intimidation:
/// driven off; failed, it grazes on), pound (to the pinfold), or leave.
pub fn horse(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Candlemas>().horse != "seen" {
        return Err("The horse is seen to.".into());
    }
    let out = match (how, pass) {
        ("drive", true) => {
            deed(
                world,
                "good",
                1.0,
                "drove the horse off the meadow in defence",
                &d.hayward,
            );
            deed(
                world,
                "bad",
                1.0,
                "drove their horse off the meadow",
                &d.horse_owner,
            );
            queue(world, vec![say(&d.horse_owner, "CmHorseDriven")]);
            "driven"
        }
        ("drive", false) => {
            queue(world, vec![say(&d.horse_owner, "CmHorseDares")]);
            "left"
        }
        ("pound", _) => {
            deed(
                world,
                "good",
                1.0,
                "kept the custom with the richest",
                &d.hayward,
            );
            deed(
                world,
                "bad",
                2.0,
                "had their horse to the pinfold",
                &d.horse_owner,
            );
            queue(world, vec![say(&d.hayward, "CmHorsePound")]);
            "pound"
        }
        ("leave", _) => {
            deed(
                world,
                "bad",
                1.0,
                "let the richest holder's horse graze the meadow",
                &d.hayward,
            );
            "left"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_horse(world, out);
    // Then the poor house's ewe.
    {
        let mut s = world.resource_mut::<Candlemas>();
        if s.ewe == "seen" {
            s.queue.push(say(&d.poor, "CmEweStays"));
            s.pending = "ewe".into();
        }
    }
    facts(world);
    Ok(out.into())
}

/// At the meadow, the poor house's ewe with no hay left: `how` truss (the player buys a truss
/// of hay), verge (`pass` the persuasion: the reeve lets it graze the lane verge; failed, the
/// pinfold), or pound.
pub fn ewe(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Candlemas>().ewe != "seen" {
        return Err("The ewe is seen to.".into());
    }
    let reeve = reeve(world);
    let out = match (how, pass) {
        ("truss", _) => {
            pay(world, d.truss(), &d.hayward)?;
            deed(
                world,
                "good",
                2.0,
                "bought hay for their ewe at Candlemas",
                &d.poor,
            );
            queue(world, vec![say(&d.poor, "CmEweTruss")]);
            "truss"
        }
        ("verge", true) => {
            deed(
                world,
                "good",
                1.0,
                "found their ewe the lane verge",
                &d.poor,
            );
            queue(world, vec![say(&reeve, "CmEweVerge")]);
            "verge"
        }
        ("verge", false) | ("pound", _) => {
            if how == "pound" {
                deed(world, "bad", 1.0, "sent their ewe to the pinfold", &d.poor);
            }
            queue(world, vec![say(&d.poor, "CmEwePound")]);
            "pound"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_ewe(world, out);
    Ok(out.into())
}

// --------------------------------------------------------------------------------- the gap

fn settle_gap(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Candlemas>();
        if !matches!(s.gap.as_str(), "" | "seen") {
            return;
        }
        s.gap = out.into();
        let house = &d.gap_house;
        let line = match out {
            "stopped" => "you stopped the gap in the meadow's hedge with hurdles".to_string(),
            "presented" => format!("{house}'s gap presented, to be amerced at the next court"),
            "left" => format!("{house}'s gap left open, and beasts in the meadow by night"),
            _ => format!("{house}'s gap left open"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "gap") {
        quest_event(world, "cm_gap_done", &d.gap_house, json!({"how": out}));
    }
}

/// At the meadow's hedge, a gap where a house's stretch is unmended: `how` stop (the player
/// stops it with hurdles), present (to the court), or leave.
pub fn gap(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Candlemas>().gap != "seen" {
        return Err("The gap is seen to.".into());
    }
    let out = match how {
        "stop" => {
            deed(
                world,
                "good",
                1.0,
                "stopped the gap in the meadow's hedge",
                &d.hayward,
            );
            deed(
                world,
                "good",
                1.0,
                "stopped the gap in their stretch",
                &d.gap_house,
            );
            queue(world, vec![say(&d.gap_house, "CmGapStopped")]);
            "stopped"
        }
        "present" => {
            deed(
                world,
                "bad",
                1.0,
                "presented their gap at the court",
                &d.gap_house,
            );
            queue(world, vec![say(&d.hayward, "CmGapPresented")]);
            "presented"
        }
        "leave" => "left",
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_gap(world, out);
    Ok(out.into())
}

// ---------------------------------------------------------------------------- the fold

fn settle_fold(world: &mut World, out: &str) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Candlemas>();
        if !matches!(s.fold.as_str(), "" | "seen") {
            return;
        }
        s.fold = out.into();
        let shepherd = &d.shepherd;
        let line = match out {
            "lantern" => format!(
                "you held the lantern in the fold, and {shepherd} set the twin on the ewe \
                 that lost her lamb"
            ),
            "ewe" => format!(
                "you held the ewe while {shepherd} tied the dead lamb's coat on the twin, and \
                 she let it suck"
            ),
            "home" => format!("you went home from the fold, and {shepherd} lost the twin"),
            _ => format!("{shepherd} alone in the fold all night, and the twin died"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "fold") {
        quest_event(world, "cm_fold_done", &d.shepherd, json!({"how": out}));
    }
}

/// In the lambing fold, a ewe dead and her twin left, another's lamb born dead: `how` lantern
/// (the player holds the lantern), ewe (the player holds the ewe), or home.
pub fn fold(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Candlemas>().fold != "seen" {
        return Err("The night's over.".into());
    }
    let out = match how {
        "lantern" => {
            deed(
                world,
                "good",
                1.0,
                "held the lantern in the lambing fold",
                &d.shepherd,
            );
            queue(world, vec![say(&d.shepherd, "CmSuck")]);
            "lantern"
        }
        "ewe" => {
            deed(
                world,
                "good",
                2.0,
                "held the ewe while the twin was set on",
                &d.shepherd,
            );
            queue(world, vec![say(&d.shepherd, "CmSuck")]);
            "ewe"
        }
        "home" => {
            queue(world, vec![say(&d.shepherd, "CmTwinDies")]);
            "home"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_fold(world, out);
    Ok(out.into())
}

// --------------------------------------------------------------------------- the count

fn settle_count(world: &mut World, out: &str) {
    let d = defs(world);
    let reeve = reeve(world);
    let hard = hard_reeve(world);
    {
        let mut s = world.resource_mut::<Candlemas>();
        if !matches!(s.count.as_str(), "" | "seen") {
            return;
        }
        // Without the player a hard reeve docks the shepherd; another takes their word.
        let out = if out == "passed" && !hard {
            "believed"
        } else {
            out
        };
        s.count = out.into();
        let shepherd = &d.shepherd;
        let line = match out {
            "vouched" => format!(
                "you vouched for {shepherd} at the count: the ewe's fell on the roll, and their \
                 lamb of the year given"
            ),
            "believed" => format!(
                "{reeve} took {shepherd}'s word for the ewe that died lambing, and gave them \
                 their lamb of the year"
            ),
            _ => format!("{reeve} kept back {shepherd}'s lamb of the year for the ewe short"),
        };
        s.note(line);
    }
    facts(world);
    if was_at(world, "count") {
        let out = world.resource::<Candlemas>().count.clone();
        quest_event(world, "cm_count", &d.shepherd, json!({"how": out}));
    }
}

/// At first light, the reeve counts the ewes and one is short: `how` vouch (the player was in
/// the fold), word (`pass` the persuasion: the shepherd's word taken; failed, docked), or
/// leave.
pub fn count(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Candlemas>().count != "seen" {
        return Err("The roll's made up.".into());
    }
    let reeve = reeve(world);
    let out = match (how, pass) {
        ("vouch", _) => {
            if !was_at(world, "fold") {
                return Err("You weren't in the fold.".into());
            }
            deed(
                world,
                "good",
                2.0,
                "vouched for them at the count",
                &d.shepherd,
            );
            queue(world, vec![say(&reeve, "CmLambGiven")]);
            "vouched"
        }
        ("word", true) => {
            deed(
                world,
                "good",
                1.0,
                "spoke for them at the count",
                &d.shepherd,
            );
            queue(world, vec![say(&reeve, "CmLambGiven")]);
            "believed"
        }
        ("word", false) | ("leave", _) => {
            queue(world, vec![say(&d.shepherd, "CmDocked")]);
            "docked"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    settle_count(world, out);
    let d = defs(world);
    if world.resource::<Candlemas>().next >= d.stations.len() {
        end_days(world);
    }
    Ok(out.into())
}

// ------------------------------------------------------------------------------ the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Candlemas::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Candlemas>().quiet {
        day_step(world);
        pending_step(world);
        end_step(world);
        home_step(world);
    }
    say_step(world);
}

/// A count talk the player walked away from settles once the count's hour is long past, and
/// Candlemas ends.
fn end_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Candlemas>().clone();
    if s.ended || s.next < d.stations.len() || !s.pending.is_empty() {
        return;
    }
    if crate::arms::talking(world) {
        return;
    }
    let (day, hour) = now_day_hour(world);
    let h = d.h("count", 7.0);
    if day > d.day_of("count") || hour >= h + LATE_H {
        settle_count(world, "passed");
        end_days(world);
    }
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("candlemas", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Candlemas::default);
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
        "is_cm_reeve" => json!(reeve(world) == me),
        "is_cm_hayward" => json!(!d.hayward.is_empty() && d.hayward == me),
        "is_cm_keeper" => json!(!d.keeper.is_empty() && d.keeper == me),
        "is_cm_shepherd" => json!(!d.shepherd.is_empty() && d.shepherd == me),
        "is_cm_poor" => json!(!d.poor.is_empty() && d.poor == me),
        "is_cm_horse_owner" => json!(!d.horse_owner.is_empty() && d.horse_owner == me),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, _arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Candlemas>().clone();
    let (day, _) = now_day_hour(world);
    let hour = |h: f64| h.floor() as i64;
    let lambs = d.lambs + u64::from(s.fostered());
    match what {
        "cm_asking" => json!(asking(world)),
        "cm_asked" => json!(s.asked),
        "cm_day" => json!(day == d.day && !s.ended),
        "cm_season" => json!(day >= d.day - d.ask_days() && day <= d.day + 1 && !s.ended),
        "cm_ended" => json!(s.ended),
        "cm_reeve" => json!(reeve(world)),
        "cm_hayward" => json!(d.hayward),
        "cm_keeper" => json!(d.keeper),
        "cm_shepherd" => json!(d.shepherd),
        "cm_poor" => json!(d.poor),
        "cm_horse_owner" => json!(d.horse_owner),
        "cm_gap_house" => json!(d.gap_house),
        "cm_candles_h" => json!(hour(d.h("candles", 8.0))),
        "cm_mead_h" => json!(hour(d.h("mead", 10.0))),
        "cm_gap_h" => json!(hour(d.h("gap", 13.0))),
        "cm_fold_h" => json!(hour(d.h("fold", 20.0))),
        "cm_ewes" => json!(d.ewes),
        "cm_ewes_left" => json!(d.ewes.saturating_sub(1)),
        "cm_lambs" => json!(lambs),
        "cm_truss" => json!(d.truss()),
        "cm_pound" => json!(d.pound()),
        "cm_unlit" => json!(s.unlit),
        "cm_plough_light" => json!(s.plough_light),
        "cm_horse" => json!(s.horse),
        "cm_ewe" => json!(s.ewe),
        "cm_gap" => json!(s.gap),
        "cm_mead" => json!(s.mead()),
        "cm_fold" => json!(s.fold),
        "cm_fostered" => json!(s.fostered()),
        "cm_at_fold" => json!(was_at(world, "fold")),
        "cm_count" => json!(s.count),
        "cm_hired" => json!(shepherd_hired(world)),
        "cm_hard_reeve" => json!(hard_reeve(world)),
        "cm_kept_n" => json!(s.kept.len()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Candlemas>() else {
        return json!({"reached": [], "kept": [], "notes": []});
    };
    let d = defs(world);
    json!({"asked": s.asked, "began": s.began, "next": s.next, "sent": s.sent,
           "reached": s.reached, "kept": s.kept, "pending": s.pending, "unlit": s.unlit,
           "plough_light": s.plough_light, "horse": s.horse, "ewe": s.ewe, "gap": s.gap,
           "mead": s.mead(), "fold": s.fold, "fostered": s.fostered(), "count": s.count,
           "lamb_given": s.lamb_given(), "ewes": d.ewes,
           "lambs": d.lambs + u64::from(s.fostered()), "ended": s.ended,
           "reeve": reeve(world), "notes": s.notes})
}

pub fn restore(world: &mut World, saved: Candlemas) {
    let mut s = world.get_resource_or_insert_with(Candlemas::default);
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
    app.init_resource::<Candlemas>();
    app.register_api(
        "story.candlemas",
        "Candlemas: the candles, the meadow put in defence, the gap in the hedge and the lambing \
         fold. {act: \"ask\"} the player said they'd help; {act: \"horse\", how: \
         drive|pound|leave, pass} and {act: \"ewe\", how: truss|verge|pound, pass} at the \
         meadow; {act: \"gap\", how: stop|present|leave} at the hedge; {act: \"fold\", how: \
         lantern|ewe|home} in the lambing fold; {act: \"count\", how: vouch|word|leave, pass} at \
         the count; {act: \"reach\"} the next station reached now; {act: \"at\", stations: {id: \
         [x, y, z]}} the shots' places; {act: \"quiet\", quiet}; {act: \"hold\", hold} the \
         words not yet said held back; {act: \"hush\"} dropped. Returns the state.",
        r#"{"act": "fold", "how": "lantern"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let pass = args.get("pass").and_then(Json::as_bool).unwrap_or(false);
            world.get_resource_or_insert_with(Candlemas::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world).map(|_| json!({"ok": true}))),
                "horse" => {
                    done(horse(world, &s("how"), pass).map(|r| json!({"ok": true, "horse": r})))
                }
                "ewe" => done(ewe(world, &s("how"), pass).map(|r| json!({"ok": true, "ewe": r}))),
                "gap" => done(gap(world, &s("how")).map(|r| json!({"ok": true, "gap": r}))),
                "fold" => done(fold(world, &s("how")).map(|r| json!({"ok": true, "fold": r}))),
                "count" => {
                    done(count(world, &s("how"), pass).map(|r| json!({"ok": true, "count": r})))
                }
                "reach" => {
                    let i = world.resource::<Candlemas>().next;
                    if i < defs(world).stations.len() {
                        send(world, i);
                        reach(world, i, false);
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": "Candlemas is past."})
                    }
                }
                "at" => {
                    let mut p = world
                        .get_resource::<CandlemasPlaces>()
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
                    world.resource_mut::<Candlemas>().quiet = q;
                    json!({"ok": true})
                }
                "hold" => {
                    let h = args.get("hold").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Candlemas>().held = h;
                    json!({"ok": true})
                }
                "hush" => {
                    world.resource_mut::<Candlemas>().queue.clear();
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
