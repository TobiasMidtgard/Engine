//! The harvest: the boon reaping, the tithe sheaf, the last sheaf and the gleaners (Round 73,
//! research §79).
//!
//! The lord's corn was reaped first, by boon: every house turned out its reapers, women and
//! children binding, all but the "so old or so weak", and a house that sent nobody was fined
//! (Geoffrey Gamel, sixpence). The lord fed them in the field: at Elton in 1298, 329 reapers
//! ate thirty-two bushels of wheat, a bull, a cow, a calf, doves and seven cheeses, and on the
//! second day 800 herrings; at Holywell two men shared three loaves; at Broughton in 1291 the
//! tenants downed their sickles over short bread until the abbey's book was read to them. One
//! binder to four reapers, about two acres a day. The tithe was "payable by the tenth shock,
//! cock or sheaf", left in the field with the parson's share "marked with a green bough"
//! (Barrow, Suffolk). The last handful was cut and cried ("I have 'un! ... A neck!"), and the
//! hock-cart crowned and brought home to beef, frumenty and beer (Herrick, 1648). After the
//! sheaves were carried the stubble was gleaned, but only by the old, the young and the poor:
//! the bylaws barred anyone who could earn a penny a day at the harvest (Islip 1407,
//! Wymeswold c.1425), and strangers, welcome as reapers, were barred as gleaners (Elton:
//! Parnel fined sixpence for gleaning against the statutes).
//!
//! * **The asking.** For [`HarvestDefs::ask_days`] days before, the reeve asks the player to
//!   reap at the boon: they live under a Valley roof, so they are a hand.
//! * **The day.** The field's folk are sent to each station in turn; a station is reached at
//!   its hour once the reeve (the hayward at the gleaning) is there, or [`WAIT_H`] late. The
//!   player is at it within [`KEEP_M`]; a station whose hour went by passes quietly.
//! * **The acre.** From the horn the reapers cut [`HarvestDefs::reaper_hours`] worth of corn,
//!   one share an hour each, the player too when they are in the field; nobody reaps during
//!   the meal or a strike. The last handful stands when the acre is cut.
//! * **The stations.** `horn` (the hayward's horn: to the acre), `meal` (the boon meal: the
//!   baker baked short of the custom, and the reapers' spokesman says down sickles: the
//!   keeper's custumal read, the player's own loaf shared, a strike, or back to work on the
//!   reeve's word), `tithe` (at a strip whose holder carts the boughed sheaves with their own:
//!   set out on the player's word, told to the hayward, or not seen), `neck` (the last
//!   handful, offered to the player if they reaped from the horn, else cut by the eldest, and
//!   cried), `home` (the hock-cart and the supper: reaped if the player was at all but one),
//!   `glean` (the next morning, the gleaning bell: the hayward and the bylaw; the player can
//!   glean anyway and be fined, have an able gleaner sent off, carry for the poorest, or let
//!   them be).
//!
//! The places files' `harvest` {reeve, hayward, keeper, sexton, baker, eldest, spokesman,
//! reapers [..], binders [..], acre, field, day, ask_days, reaper_hours, meal_h, stations [{id,
//! at, kind, name, h, day}], loaves {custom, per, baked}, tithe {who, hidden}, gleaners [..],
//! able, fine}. Lines in `harvest.yarn` (STAND-IN). Facts: `hv_asked`, `hv_began`,
//! `hv_station`, `hv_kept`, `hv_cut`, `hv_meal`, `hv_tithe`, `hv_neck`, `hv_reaped`,
//! `hv_glean`. Save key "harvest".

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, entity_of, errand, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const HV_FILE: &str = "dialogue/shared/harvest";
/// Barks this far apart (real seconds).
pub const SAY_S: f64 = 2.6;
/// The player is at a station (and reaps) this near it (m).
pub const KEEP_M: f64 = 30.0;
/// The player hears a station's words this near (m).
pub const HEAR_M: f64 = 60.0;
/// A station is reached once its leader is this near it (m)...
pub const ARRIVE_M: f64 = 12.0;
/// ... or this long after its hour, whoever is there (hours).
pub const WAIT_H: f64 = 0.5;
/// A station this long past its hour passes without anyone hearing (hours).
pub const LATE_H: f64 = 1.5;
/// A strike lasts this long (hours).
pub const STRIKE_H: f64 = 1.0;
/// The acre counts as cut at this share (rounding).
const CUT: f64 = 0.999;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A station of the harvest: `kind` horn, meal, tithe, neck, home or glean; `h` its hour, on
/// the harvest's day plus `day`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HvStation {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub name: String,
    pub h: f64,
    pub day: i64,
}

/// The boon loaves: `custom` loaves to every `per` reapers, and what the baker baked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Loaves {
    pub custom: u64,
    pub per: u64,
    pub baked: u64,
}

/// Who carts their tithe sheaves with their own, and how many.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitheDef {
    pub who: String,
    pub hidden: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HarvestDefs {
    pub reeve: String,
    pub hayward: String,
    pub keeper: String,
    pub sexton: String,
    pub baker: String,
    pub eldest: String,
    pub spokesman: String,
    pub reapers: Vec<String>,
    pub binders: Vec<String>,
    pub acre: String,
    pub field: String,
    pub day: i64,
    pub ask_days: i64,
    pub reaper_hours: f64,
    pub meal_h: f64,
    pub stations: Vec<HvStation>,
    pub loaves: Loaves,
    pub tithe: TitheDef,
    pub gleaners: Vec<String>,
    pub able: String,
    pub fine: u64,
}

impl HarvestDefs {
    pub fn is_empty(&self) -> bool {
        self.reeve.is_empty() || self.stations.is_empty()
    }

    /// A later places file's harvest replaces an earlier one.
    pub fn extend(&mut self, o: HarvestDefs) {
        if !o.is_empty() {
            *self = o;
        }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 2 }
    }

    pub fn reaper_hours(&self) -> f64 {
        if self.reaper_hours > 0.0 {
            self.reaper_hours
        } else {
            88.0
        }
    }

    pub fn meal_h(&self) -> f64 {
        if self.meal_h > 0.0 { self.meal_h } else { 1.0 }
    }

    pub fn fine(&self) -> u64 {
        self.fine.max(1)
    }

    pub fn station(&self, kind: &str) -> Option<&HvStation> {
        self.stations.iter().find(|s| s.kind == kind)
    }

    /// The hour of station `kind` (on its own day), or `or`.
    pub fn h(&self, kind: &str, or: f64) -> f64 {
        self.station(kind).map(|s| s.h).unwrap_or(or)
    }

    /// The day station `i` falls on.
    pub fn day_of(&self, i: usize) -> i64 {
        self.day + self.stations.get(i).map(|s| s.day).unwrap_or(0)
    }

    /// The boon's reapers: the spokesman and the rest.
    pub fn hands(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for w in std::iter::once(&self.spokesman).chain(self.reapers.iter()) {
            if !w.is_empty() && !out.contains(w) {
                out.push(w.clone());
            }
        }
        out
    }

    /// The poorest gleaner (the first).
    pub fn poor(&self) -> String {
        self.gleaners.first().cloned().unwrap_or_default()
    }

    /// Who goes to the field at a station of `kind`.
    pub fn folk(&self, kind: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |w: &String| {
            if !w.is_empty() && !out.contains(w) {
                out.push(w.clone());
            }
        };
        if kind == "glean" {
            add(&self.hayward);
            add(&self.sexton);
            for g in &self.gleaners {
                add(g);
            }
            add(&self.able);
            return out;
        }
        for w in [
            &self.reeve,
            &self.hayward,
            &self.keeper,
            &self.eldest,
            &self.spokesman,
        ] {
            add(w);
        }
        for w in self.reapers.iter().chain(self.binders.iter()) {
            add(w);
        }
        if matches!(kind, "meal" | "home") {
            add(&self.baker);
        }
        if matches!(kind, "tithe" | "neck" | "home") {
            add(&self.tithe.who);
            add(&self.sexton);
        }
        out
    }

    /// Everyone who has a part in the harvest.
    pub fn everyone(&self) -> Vec<String> {
        let mut out = self.folk("home");
        for w in self.folk("glean") {
            if !out.contains(&w) {
                out.push(w);
            }
        }
        out
    }
}

pub fn defs(world: &World) -> HarvestDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.harvest.clone())
        .unwrap_or_default()
}

/// Where the shots put the stations (by id).
#[derive(Resource, Clone, Debug, Default)]
pub struct HarvestPlaces {
    pub stations: BTreeMap<String, DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Harvest {
    /// The reeve asked the player to reap (the quest's start).
    pub asked: bool,
    /// The horn blew: the boon began.
    pub began: bool,
    /// The next station to be reached, and how many the folk were sent on to.
    pub next: usize,
    pub sent: usize,
    /// The stations reached, and those the player was at.
    pub reached: Vec<String>,
    pub kept: Vec<String>,
    /// Of the acre cut (0 to 1), up to the game hour `cut_h`; the player's share of it.
    pub cut: f64,
    pub cut_h: f64,
    pub mine: f64,
    /// Nobody reaps until this game hour (a strike).
    pub strike_to: f64,
    /// The station kind whose talk waits for the barks (and any talk) to end.
    pub pending: String,
    /// "", "short" (eaten short, nobody spoke), "custom", "shared", "struck", "back".
    pub meal: String,
    /// "", "seen", "set_out", "told", "hid".
    pub tithe: String,
    /// "", "you", "eldest".
    pub neck: String,
    pub ended: bool,
    pub reaped: bool,
    /// "", "rung", "gleaned", "turned_out", "carried", "left".
    pub glean: String,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Harvest {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn reaping(&self) -> bool {
        self.began && !self.neck_cut()
    }

    pub fn neck_cut(&self) -> bool {
        !self.neck.is_empty()
    }

    pub fn cut_pct(&self) -> i64 {
        (self.cut.clamp(0.0, 1.0) * 100.0).round() as i64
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
    let mut s = world.resource_mut::<Harvest>();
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
        let s = world.resource::<Harvest>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    // Barks wait for the talk the player is in to end.
    if crate::arms::talking(world) {
        return;
    }
    {
        let mut s = world.resource_mut::<Harvest>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": HV_FILE, "node": next.node, "owner": next.owner}),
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
        .get_resource::<HarvestPlaces>()
        .and_then(|p| p.stations.get(&st.id).copied())
    {
        return Some(p);
    }
    place_at(world, &st.at)
}

fn station_at_kind(world: &mut World, kind: &str) -> Option<DVec3> {
    let d = defs(world);
    let i = d.stations.iter().position(|s| s.kind == kind)?;
    station_at(world, i)
}

/// The player is in the acre (within [`KEEP_M`] of the horn's station).
fn in_acre(world: &mut World) -> bool {
    let acre = station_at_kind(world, "horn");
    let me = me_at(world);
    acre.zip(me).is_some_and(|(a, p)| flat(a, p) <= KEEP_M)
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

/// The days the reeve asks the player to reap (before the boon, not yet asked).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let s = world.get_resource::<Harvest>();
    let done = s.is_some_and(|s| s.asked || s.began || s.ended);
    !done && day >= d.day - d.ask_days() && day <= d.day
}

/// The tithe's holder owes the player: they named who moved the stone into that holder's
/// barley at Rogation (Round 72).
pub fn owes_you(world: &World) -> bool {
    let d = defs(world);
    let b = crate::bounds::defs(world);
    !d.tithe.who.is_empty()
        && b.stone.wronged == d.tithe.who
        && world
            .get_resource::<crate::bounds::Bounds>()
            .is_some_and(|s| s.stone_told)
}

fn facts(world: &mut World) {
    let s = world.resource::<Harvest>().clone();
    set_fact(world, "hv_asked", json!(s.asked));
    set_fact(world, "hv_began", json!(s.began));
    set_fact(
        world,
        "hv_station",
        json!(s.reached.last().cloned().unwrap_or_default()),
    );
    set_fact(world, "hv_kept", json!(s.kept.len()));
    set_fact(world, "hv_cut", json!(s.cut_pct()));
    set_fact(world, "hv_meal", json!(s.meal));
    set_fact(world, "hv_tithe", json!(s.tithe));
    set_fact(world, "hv_neck", json!(s.neck));
    set_fact(
        world,
        "hv_reaped",
        json!(if !s.ended {
            ""
        } else if s.reaped {
            "yes"
        } else {
            "no"
        }),
    );
    set_fact(world, "hv_glean", json!(s.glean));
}

// ------------------------------------------------------------------------------- the asking

pub fn ask(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    if d.is_empty() {
        return Err("There's no boon to reap here.".into());
    }
    let s = world.resource::<Harvest>().clone();
    if s.asked {
        return Err("You said you'd reap.".into());
    }
    if s.ended {
        return Err("The harvest's in.".into());
    }
    {
        let mut s = world.resource_mut::<Harvest>();
        s.asked = true;
        s.note(format!("{} asked you to reap at the boon", d.reeve));
    }
    facts(world);
    quest_event(world, "hv_asked", &d.reeve, json!({"day": d.day}));
    Ok(())
}

// ---------------------------------------------------------------------------------- the acre

/// The acre's reaping since the last frame: every reaper alive, and the player in the field,
/// cut a share an hour, except in the meal and a strike.
fn cut_step(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    let s = world.resource::<Harvest>().clone();
    if s.cut_h <= 0.0 || now < s.cut_h {
        world.resource_mut::<Harvest>().cut_h = now;
        return;
    }
    if !s.reaping() || s.cut >= CUT {
        world.resource_mut::<Harvest>().cut_h = now;
        return;
    }
    let horn = d.h("horn", 6.0);
    let meal = d.h("meal", 12.0);
    let meal_end = meal + d.meal_h();
    let reapers = d.hands().iter().filter(|w| alive(world, w)).count().max(1) as f64;
    let me = if in_acre(world) { 1.0 } else { 0.0 };
    let per_h = 1.0 / d.reaper_hours();
    let (mut t, mut cut, mut mine) = (s.cut_h, s.cut, s.mine);
    while t < now && cut < CUT {
        let dt = (now - t).min(0.25);
        let mid = t + dt * 0.5;
        let h = hour_of(mid);
        let working =
            day_of(mid) == d.day && h >= horn && !(h >= meal && h < meal_end) && mid >= s.strike_to;
        if working {
            cut += (reapers + me) * dt * per_h;
            mine += me * dt * per_h;
        }
        t += dt;
    }
    let was = s.cut_pct();
    let pct = {
        let mut s = world.resource_mut::<Harvest>();
        s.cut = cut.min(1.0);
        s.mine = mine;
        s.cut_h = now;
        s.version += 1;
        s.cut_pct()
    };
    // The facts follow the reaping a percent at a time (not only at the stations).
    if pct != was {
        facts(world);
    }
}

// ---------------------------------------------------------------------------------- the day

/// The folk sent on to station `i`.
fn send(world: &mut World, i: usize) {
    let d = defs(world);
    world.resource_mut::<Harvest>().sent = i + 1;
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let Some(at) = station_at(world, i) else {
        return;
    };
    for (k, who) in d.folk(&st.kind).iter().enumerate() {
        errand(world, who, at, "harvest", 1.5 + (k % 6) as f64 * 0.9);
    }
}

/// Who must be at station `kind` for it to be reached.
fn leader(d: &HarvestDefs, kind: &str) -> String {
    if kind == "glean" {
        d.hayward.clone()
    } else {
        d.reeve.clone()
    }
}

fn day_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<Harvest>().clone();
    let Some(st) = d.stations.get(s.next).cloned() else {
        return;
    };
    let i = s.next;
    let st_day = d.day_of(i);
    // Its day went by: the station passes without the player.
    if day > st_day {
        reach(world, i, true);
        return;
    }
    if day != st_day {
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
    // The last handful stands only when the acre is cut (the day's end at the latest).
    if st.kind == "neck" && s.cut < CUT && day == d.day && hour < 23.5 {
        return;
    }
    let late = st.kind != "neck" && hour >= st.h + LATE_H;
    let at = station_at(world, i);
    let lead = pos_named(world, &leader(&d, &st.kind));
    let there = at.zip(lead).is_some_and(|(a, k)| flat(a, k) <= ARRIVE_M);
    if !late && !there && lead.is_some() && hour < st.h + WAIT_H {
        return;
    }
    // A talk still open waits, unless the station is late.
    if !late && (talking || !world.resource::<Harvest>().pending.is_empty()) {
        return;
    }
    if world.resource::<Harvest>().sent <= i {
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
    let name = if st.name.is_empty() {
        st.id.clone()
    } else {
        st.name.clone()
    };
    {
        let mut s = world.resource_mut::<Harvest>();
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
        "horn" => {
            let now = game_hours(world);
            {
                let mut s = world.resource_mut::<Harvest>();
                s.began = true;
                if s.cut_h <= 0.0 {
                    s.cut_h = now;
                }
                s.note(format!("the hayward's horn: the boon began on {name}"));
            }
            says.push(say(&d.hayward, "HvHorn"));
            says.push(say(&d.reeve, "HvBoon"));
            quest_event(world, "hv_began", &d.reeve, json!({"kept": kept}));
        }
        "meal" => {
            {
                let mut s = world.resource_mut::<Harvest>();
                if kept {
                    s.pending = "meal".into();
                } else {
                    s.meal = "short".into();
                    s.note(format!(
                        "the boon meal came short ({} loaves to {} reapers, the custom {}), \
                         and they ate it",
                        d.loaves.baked, d.loaves.per, d.loaves.custom
                    ));
                }
            }
            says.push(say(&d.keeper, "HvGrace"));
            says.push(say(&d.spokesman, "HvShort"));
            says.push(say(&d.reeve, "HvReeveShort"));
        }
        "tithe" => {
            {
                let mut s = world.resource_mut::<Harvest>();
                if kept {
                    s.tithe = "seen".into();
                    s.pending = "tithe".into();
                } else {
                    s.tithe = "hid".into();
                    s.note(format!(
                        "{} carted {} of the shrine's sheaves with their own, and nobody saw",
                        d.tithe.who, d.tithe.hidden
                    ));
                }
            }
            says.push(say(&d.hayward, "HvBoughs"));
            if kept {
                quest_event(
                    world,
                    "hv_tithe_seen",
                    &d.tithe.who,
                    json!({"hidden": d.tithe.hidden}),
                );
            }
        }
        "neck" => {
            let offer = kept && world.resource::<Harvest>().kept.iter().any(|k| k == "horn");
            if offer && alive(world, &d.eldest) {
                world.resource_mut::<Harvest>().pending = "neck".into();
            } else {
                cut_neck(world, "eldest", hear);
            }
        }
        "home" => {
            says.push(say(&d.reeve, "HvHome"));
            says.push(say(&d.spokesman, "HvHockCart"));
            end_boon(world);
        }
        "glean" => {
            {
                let mut s = world.resource_mut::<Harvest>();
                if kept {
                    s.glean = "rung".into();
                    s.pending = "glean".into();
                } else {
                    s.glean = "left".into();
                    s.note(format!(
                        "the gleaning bell rang, and {} gleaned the stubble with the rest",
                        d.able
                    ));
                }
            }
            says.push(say(&d.sexton, "HvBell"));
            if kept {
                quest_event(world, "hv_glean_bell", &d.hayward, json!({}));
            }
        }
        _ => {}
    }
    if hear {
        queue(world, says);
    }
    // The boon ended with the day if the home station never came.
    if late && st.kind == "home" {
        end_boon(world);
    }
    if i + 1 >= d.stations.len() {
        for w in d.everyone() {
            dismiss(world, &w);
        }
    }
    facts(world);
}

fn end_boon(world: &mut World) {
    let d = defs(world);
    let reaped = {
        let mut s = world.resource_mut::<Harvest>();
        if s.ended {
            return;
        }
        s.ended = true;
        let day: Vec<&HvStation> = d.stations.iter().filter(|x| x.day == 0).collect();
        let kept = s
            .kept
            .iter()
            .filter(|k| day.iter().any(|x| &x.id == *k))
            .count();
        s.reaped = kept > 0 && kept + 1 >= day.len();
        let line = if s.reaped {
            "the harvest home, and you reaped it".to_string()
        } else {
            format!(
                "the harvest home; you were at {kept} of {} stations of the boon",
                day.len()
            )
        };
        s.note(line);
        s.reaped
    };
    if reaped {
        deed(world, "good", 1.0, "reaped at the boon", &d.reeve);
        deed(world, "good", 1.0, "reaped at the boon", &d.eldest);
    }
    facts(world);
    quest_event(world, "hv_reaped", &d.reeve, json!({"reaped": reaped}));
}

/// The station's talk starts once its barks are said (and any other talk is over).
fn pending_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Harvest>().clone();
    if s.pending.is_empty() || !s.queue.is_empty() || crate::arms::talking(world) {
        return;
    }
    let (node, owner) = match s.pending.as_str() {
        "meal" => ("HvMeal", d.spokesman.clone()),
        "tithe" => ("HvTithe", d.tithe.who.clone()),
        "neck" => ("HvNeck", d.eldest.clone()),
        "glean" => ("HvGlean", d.hayward.clone()),
        _ => ("", String::new()),
    };
    world.resource_mut::<Harvest>().pending.clear();
    if node.is_empty() || !alive(world, &owner) || !has_api(world, "story.start") {
        if s.pending == "neck" {
            cut_neck(world, "eldest", true);
        }
        return;
    }
    let _ = call_api(
        world,
        "story.start",
        json!({"path": HV_FILE, "node": node, "owner": owner}),
    );
}

/// The strike's end: the reeve gives in and sends for the bread.
fn strike_step(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    let ended = {
        let s = world.resource::<Harvest>();
        s.meal == "struck" && s.strike_to > 0.0 && now >= s.strike_to
    };
    if !ended {
        return;
    }
    {
        let mut s = world.resource_mut::<Harvest>();
        s.strike_to = -s.strike_to;
        s.note(format!(
            "{} gave in after an hour and sent to {} for the bread",
            d.reeve, d.baker
        ));
    }
    let hear = in_acre(world);
    if hear {
        queue(world, vec![say(&d.reeve, "HvGiveIn")]);
    }
}

// ------------------------------------------------------------------------- the choices

/// The short boon meal: `how` custom (the keeper's custumal read), share (the player's loaf),
/// strike, or back (to work on the reeve's word).
pub fn meal(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Harvest>().clone();
    let met = d
        .station("meal")
        .is_some_and(|st| s.reached.contains(&st.id));
    if !met || !s.meal.is_empty() {
        return Err("There's no bread to argue about.".into());
    }
    let now = game_hours(world);
    let out = match how {
        "custom" => {
            if !alive(world, &d.keeper) {
                return Err("Nobody here can read the custumal.".into());
            }
            deed(
                world,
                "good",
                1.0,
                "had the custumal read over the boon bread",
                &d.spokesman,
            );
            queue(world, vec![say(&d.reeve, "HvBread")]);
            "custom"
        }
        "share" => {
            deed(
                world,
                "good",
                1.0,
                "gave up their own loaf at the boon",
                &d.spokesman,
            );
            "shared"
        }
        "strike" => {
            deed(
                world,
                "good",
                1.0,
                "downed sickles with the reapers",
                &d.spokesman,
            );
            deed(
                world,
                "bad",
                1.0,
                "stopped the boon over the bread",
                &d.reeve,
            );
            let meal_end = (now - hour_of(now)) + d.h("meal", 12.0) + d.meal_h();
            world.resource_mut::<Harvest>().strike_to = meal_end.max(now) + STRIKE_H;
            queue(world, vec![say(&d.spokesman, "HvSickles")]);
            "struck"
        }
        "back" => {
            deed(
                world,
                "bad",
                1.0,
                "sided with the reeve over the boon bread",
                &d.spokesman,
            );
            deed(world, "good", 1.0, "kept the boon at work", &d.reeve);
            "back"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    {
        let mut s = world.resource_mut::<Harvest>();
        s.meal = out.into();
        let line = match out {
            "custom" => format!(
                "{} read the custumal: {} loaves to every {} reapers; {} sent for the rest",
                d.keeper, d.loaves.custom, d.loaves.per, d.reeve
            ),
            "shared" => "you gave your own loaf, and the reapers went back to it".to_string(),
            "struck" => "the reapers downed sickles over the bread, and you with them".to_string(),
            _ => format!("the reapers went back to it on {}'s word", d.reeve),
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "hv_meal", &d.spokesman, json!({"how": out}));
    Ok(out.into())
}

/// The boughed sheaves in the holder's cart: `how` set (out for the shrine; `pass` the
/// persuasion, or owed, or the constable's word), tell (the hayward), or blind.
pub fn tithe(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Harvest>().tithe != "seen" {
        return Err("There's no tithe to argue about.".into());
    }
    let who = d.tithe.who.clone();
    let out = match (how, pass) {
        ("set", true) | ("owed", _) | ("constable", _) => {
            if how == "owed" && !owes_you(world) {
                return Err("They owe you nothing.".into());
            }
            if how == "constable" && !crate::shrine_ale::constable(world) {
                return Err("You're not the constable.".into());
            }
            deed(
                world,
                "good",
                1.0,
                "saw the shrine's sheaves set out",
                &d.keeper,
            );
            "set_out"
        }
        ("set", false) | ("blind", _) => {
            if how == "blind" {
                deed(
                    world,
                    "good",
                    1.0,
                    "looked the other way at the harvest",
                    &who,
                );
            }
            "hid"
        }
        ("tell", _) => {
            deed(
                world,
                "bad",
                2.0,
                "told the hayward of the sheaves in their cart",
                &who,
            );
            deed(
                world,
                "good",
                1.0,
                "kept the shrine's tithe whole",
                &d.keeper,
            );
            queue(world, vec![say(&d.hayward, "HvFined")]);
            "told"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    {
        let mut s = world.resource_mut::<Harvest>();
        s.tithe = out.into();
        let n = d.tithe.hidden;
        let line = match out {
            "set_out" => format!("{who} set the {n} boughed sheaves out for the shrine"),
            "told" => format!("{who} fined at the view for {n} of the shrine's sheaves"),
            _ => format!("{who} carted {n} of the shrine's sheaves with their own"),
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "hv_tithe", &who, json!({"how": out}));
    Ok(out.into())
}

/// The last handful cut and cried: by `who` "you" or "eldest" (`hear`: the player hears the
/// eldest cry it).
fn cut_neck(world: &mut World, who: &str, hear: bool) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Harvest>();
        if s.neck_cut() {
            return;
        }
        s.neck = who.into();
        s.cut = 1.0;
        let line = if who == "you" {
            "you cut the last handful and cried the neck".to_string()
        } else {
            format!("{} cut the last handful and cried the neck", d.eldest)
        };
        s.note(line);
    }
    if hear {
        let says = if who == "you" {
            vec![say(&d.spokesman, "HvHurrah"), say(&d.eldest, "HvHangIt")]
        } else {
            vec![
                say(&d.eldest, "HvNeckCry"),
                say(&d.spokesman, "HvNeckWhat"),
                say(&d.eldest, "HvNeckNeck"),
                say(&d.spokesman, "HvHurrah"),
            ]
        };
        queue(world, says);
    }
    facts(world);
    quest_event(world, "hv_neck", &d.eldest, json!({"who": who}));
}

/// The last handful: `how` you (the player cuts it and cries it) or eldest.
pub fn neck(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Harvest>().clone();
    let met = d
        .station("neck")
        .is_some_and(|st| s.reached.contains(&st.id));
    if !met || s.neck_cut() {
        return Err("There's no handful left standing.".into());
    }
    match how {
        "you" => {
            deed(
                world,
                "good",
                1.0,
                "cut and cried the neck at the harvest",
                &d.reeve,
            );
            cut_neck(world, "you", true);
        }
        "eldest" => {
            deed(
                world,
                "good",
                1.0,
                "gave them the last handful to cut",
                &d.eldest,
            );
            cut_neck(world, "eldest", true);
        }
        _ => return Err(format!("No such answer: {how}.")),
    }
    Ok(how.into())
}

/// At the gleaning: `how` glean (the player gleans anyway and is fined), off (the able
/// gleaner sent off), carry (the poorest's gleanings carried home), or leave.
pub fn glean(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Harvest>().glean != "rung" {
        return Err("Nobody's gleaning.".into());
    }
    let poor = d.poor();
    let out = match how {
        "glean" => {
            pay(world, d.fine(), &d.hayward)?;
            deed(
                world,
                "bad",
                1.0,
                "gleaned the stubble with the poor, able as they are",
                &poor,
            );
            "gleaned"
        }
        "off" => {
            deed(world, "bad", 1.0, "had them sent off the stubble", &d.able);
            deed(
                world,
                "good",
                1.0,
                "kept the stubble for those who can't reap",
                &poor,
            );
            queue(world, vec![say(&d.able, "HvSentOff")]);
            "turned_out"
        }
        "carry" => {
            deed(world, "good", 1.0, "carried their gleanings home", &poor);
            deed(
                world,
                "good",
                1.0,
                "carried their mother's gleanings",
                &d.reeve,
            );
            "carried"
        }
        "leave" => "left",
        _ => return Err(format!("No such answer: {how}.")),
    };
    {
        let mut s = world.resource_mut::<Harvest>();
        s.glean = out.into();
        let line = match out {
            "gleaned" => format!(
                "you gleaned with the poor, and {} fined you {} chit",
                d.hayward,
                d.fine()
            ),
            "turned_out" => format!("{} sent off the stubble by the bylaw", d.able),
            "carried" => format!("you carried {poor}'s gleanings home"),
            _ => "the gleaners left to the stubble".to_string(),
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "hv_glean", &d.hayward, json!({"how": out}));
    Ok(out.into())
}

// ------------------------------------------------------------------------------ the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Harvest::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Harvest>().quiet {
        day_step(world);
        cut_step(world);
        strike_step(world);
        pending_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("harvest", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Harvest::default);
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
        "is_hv_reeve" => json!(!d.reeve.is_empty() && d.reeve == me),
        "is_hv_hayward" => json!(!d.hayward.is_empty() && d.hayward == me),
        "is_hv_reaper" => json!(d.reapers.contains(&me) || d.spokesman == me),
        "is_hv_gleaner" => json!(d.gleaners.contains(&me)),
        "is_hv_tither" => json!(!d.tithe.who.is_empty() && d.tithe.who == me),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, _arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Harvest>().clone();
    let (day, _) = now_day_hour(world);
    let hour = |h: f64| h.floor() as i64;
    match what {
        "hv_asking" => json!(asking(world)),
        "hv_asked" => json!(s.asked),
        "hv_boon_day" => json!(day == d.day && !s.ended),
        "hv_reaping" => json!(s.reaping()),
        "hv_ended" => json!(s.ended),
        "hv_reeve" => json!(d.reeve),
        "hv_hayward" => json!(d.hayward),
        "hv_keeper" => json!(d.keeper),
        "hv_sexton" => json!(d.sexton),
        "hv_baker" => json!(d.baker),
        "hv_eldest" => json!(d.eldest),
        "hv_spokesman" => json!(d.spokesman),
        "hv_acre" => json!(d.acre),
        "hv_field" => json!(d.field),
        "hv_you" => json!(you(world)),
        "hv_horn_h" => json!(hour(d.h("horn", 6.0))),
        "hv_glean_h" => json!(hour(d.h("glean", 8.0))),
        "hv_station" => json!(s.reached.last().cloned().unwrap_or_default()),
        "hv_cut" => json!(s.cut_pct()),
        "hv_custom" => json!(d.loaves.custom),
        "hv_per" => json!(d.loaves.per),
        "hv_baked" => json!(d.loaves.baked),
        "hv_keeper_here" => json!(alive(world, &d.keeper)),
        "hv_meal" => json!(s.meal),
        "hv_tither" => json!(d.tithe.who),
        "hv_hidden" => json!(d.tithe.hidden),
        "hv_owes_you" => json!(owes_you(world)),
        "hv_constable" => json!(crate::shrine_ale::constable(world)),
        "hv_tithe" => json!(s.tithe),
        "hv_neck" => json!(s.neck),
        "hv_reaped" => json!(s.reaped),
        "hv_glean" => json!(s.glean),
        "hv_poor" => json!(d.poor()),
        "hv_able" => json!(d.able),
        "hv_fine" => json!(d.fine()),
        "hv_kept_n" => json!(s.kept.len()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Harvest>() else {
        return json!({"reached": [], "kept": [], "notes": []});
    };
    json!({"asked": s.asked, "began": s.began, "next": s.next, "sent": s.sent,
           "reached": s.reached, "kept": s.kept, "cut": s.cut, "cut_pct": s.cut_pct(),
           "mine": s.mine, "strike_to": s.strike_to, "pending": s.pending, "meal": s.meal,
           "tithe": s.tithe, "neck": s.neck, "ended": s.ended, "reaped": s.reaped,
           "glean": s.glean, "notes": s.notes})
}

pub fn restore(world: &mut World, saved: Harvest) {
    let mut s = world.get_resource_or_insert_with(Harvest::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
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
    app.init_resource::<Harvest>();
    app.register_api(
        "story.harvest",
        "The harvest. {act: \"ask\"} the player said they'd reap at the boon; {act: \"meal\", \
         how: custom|share|strike|back} over the short bread; {act: \"tithe\", how: \
         set|owed|constable|tell|blind, pass} at the boughed sheaves; {act: \"neck\", how: \
         you|eldest} the last handful; {act: \"glean\", how: glean|off|carry|leave} at the \
         gleaning; {act: \"reach\"} the next station reached now; {act: \"cut\", cut} the \
         acre's share cut set (0 to 1); {act: \"at\", stations: {id: [x, y, z]}} the shots' \
         places; {act: \"quiet\", quiet}; {act: \"hush\"} the words not yet said dropped. \
         Returns the state.",
        r#"{"act": "meal", "how": "custom"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let pass = args.get("pass").and_then(Json::as_bool).unwrap_or(false);
            world.get_resource_or_insert_with(Harvest::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world).map(|_| json!({"ok": true}))),
                "meal" => done(meal(world, &s("how")).map(|m| json!({"ok": true, "meal": m}))),
                "tithe" => {
                    done(tithe(world, &s("how"), pass).map(|t| json!({"ok": true, "tithe": t})))
                }
                "neck" => done(neck(world, &s("how")).map(|n| json!({"ok": true, "neck": n}))),
                "glean" => done(glean(world, &s("how")).map(|g| json!({"ok": true, "glean": g}))),
                "reach" => {
                    let i = world.resource::<Harvest>().next;
                    if i < defs(world).stations.len() {
                        send(world, i);
                        reach(world, i, false);
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": "The harvest is in."})
                    }
                }
                "cut" => {
                    let c = args.get("cut").and_then(Json::as_f64).unwrap_or(0.0);
                    let now = game_hours(world);
                    let mut h = world.resource_mut::<Harvest>();
                    h.cut = c.clamp(0.0, 1.0);
                    h.cut_h = now;
                    h.version += 1;
                    json!({"ok": true})
                }
                "at" => {
                    let mut p = world
                        .get_resource::<HarvestPlaces>()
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
                    world.resource_mut::<Harvest>().quiet = q;
                    json!({"ok": true})
                }
                "hush" => {
                    world.resource_mut::<Harvest>().queue.clear();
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
