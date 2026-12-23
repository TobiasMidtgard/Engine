//! Beating the bounds: the Rogation walk round the Valley (Round 72, research §78).
//!
//! In Rogation week the parish walked its bounds behind its cross, bells and banners, stopping
//! at marked trees and stones to read a gospel and pray for the crops (John Mirk's sermon,
//! printed 1483: bells first, then banners, then the cross, then the people). The walk was the
//! parish's memory of where it ended: the young were beaten with wands or bumped on the stones
//! so they would remember them (Turnworth 1747, "stopping their cry with some half-pence"; a
//! West Tilbury boy whose ear was pinched at a stone remembered it sixty years on); the old
//! men said where the bound ran (Yardley 1495; Layston 1591); hedges set across the way were
//! thrown down on the walk (Coleby 1616, Old Buckenham 1617-19); and where two walks met they
//! lowered their crosses in respect (Stanton St John), read the gospel together with a foot
//! each on the stone (Pattingham), or fought for the strip (Runwell and Rettendon, 1578). The
//! 1559 Injunctions kept the walk with a curse on whoever moves a neighbour's landmark
//! (Deuteronomy 27:17).
//!
//! * **The asking.** For [`BoundsDefs::ask_days`] days before the walk the keeper asks the
//!   player to walk it.
//! * **The walk.** On the day the walkers set off from the first station at
//!   [`BoundsDefs::start_h`] and reach one station each [`BoundsDefs::pace_h`] (or as soon as
//!   the keeper is there, waiting at most [`WAIT_H`]). The player keeps up by being within
//!   [`KEEP_M`] of a station when it is reached; a station whose hour has passed (the player
//!   slept, or the day went by) is passed quietly.
//! * **The stations.** `start` (the order of the walk), `gospel` (the gospel read at a tree,
//!   the boys switched and given halfpence), `stone` (the newcomer bumped like the boys; the
//!   long field's stone that R69's dead moved: it stands true if that wrong was righted,
//!   otherwise the eldest sees it has crept, and it is set back, on the player's word if they
//!   know who moved it), `hedge` (a hedge across the way onto the common: thrown down, left
//!   on the reeve's word, or its maker talked into taking it up), `neighbour` (the next
//!   place's walk at the ford, and the strip both claim: the gospel read together, the
//!   eldest's memory, the constable's peace, or a push), `drink` (bread and ale, the walk's
//!   end: walked if the player kept up at all but one station).
//!
//! The places files' `bounds` {keeper, reeve, eldest, boys [..], walkers [..], day, start_h,
//! pace_h, ask_days, stations [{id, at, kind, name}], stone {by, wronged, feet}, hedge {who},
//! neighbour {place, keeper, walkers [..], strip}, bump_pay}. Lines in `bounds.yarn`
//! (STAND-IN). Facts: `bd_asked`, `bd_began`, `bd_station`, `bd_kept`, `bd_bumped`,
//! `bd_stone`, `bd_hedge`, `bd_ford`, `bd_walked`. Save key "bounds".

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, place_holding, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, entity_of, errand, hour_of, pay};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const BD_FILE: &str = "dialogue/shared/bounds";
/// Barks this far apart (real seconds).
pub const SAY_S: f64 = 2.6;
/// The player keeps up with the walk this near a station when it is reached (m).
pub const KEEP_M: f64 = 30.0;
/// The player hears a station's words this near (m).
pub const HEAR_M: f64 = 60.0;
/// A station is reached once the keeper is this near it (m)...
pub const ARRIVE_M: f64 = 12.0;
/// ... or this long after its hour, whoever is there (hours).
pub const WAIT_H: f64 = 0.5;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A stop on the walk: `kind` start, gospel, stone, hedge, neighbour or drink.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    pub id: String,
    pub at: String,
    pub kind: String,
    pub name: String,
}

/// The long field's stone: who moved it (R69's dead), into whose ground, how far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MovedStone {
    pub by: String,
    pub wronged: String,
    pub feet: u64,
}

/// The hedge across the way onto the common, and who set it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HedgeDef {
    pub who: String,
}

/// The next place's walk, met at its bound, and the strip both claim.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NeighbourDef {
    pub place: String,
    pub keeper: String,
    pub walkers: Vec<String>,
    pub strip: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoundsDefs {
    pub keeper: String,
    pub reeve: String,
    pub eldest: String,
    pub boys: Vec<String>,
    pub walkers: Vec<String>,
    pub day: i64,
    pub start_h: f64,
    pub pace_h: f64,
    pub ask_days: i64,
    pub stations: Vec<Station>,
    pub stone: MovedStone,
    pub hedge: HedgeDef,
    pub neighbour: NeighbourDef,
    pub bump_pay: u64,
}

impl BoundsDefs {
    pub fn is_empty(&self) -> bool {
        self.keeper.is_empty() || self.stations.is_empty()
    }

    /// A later places file's walk replaces an earlier one.
    pub fn extend(&mut self, o: BoundsDefs) {
        if !o.is_empty() {
            *self = o;
        }
    }

    pub fn start_h(&self) -> f64 {
        if self.start_h > 0.0 {
            self.start_h
        } else {
            8.0
        }
    }

    pub fn pace_h(&self) -> f64 {
        if self.pace_h > 0.0 { self.pace_h } else { 1.0 }
    }

    pub fn ask_days(&self) -> i64 {
        if self.ask_days > 0 { self.ask_days } else { 2 }
    }

    pub fn bump_pay(&self) -> u64 {
        self.bump_pay.max(1)
    }

    /// The hour (of the walk's day) station `i` is reached at the latest pace.
    pub fn at_h(&self, i: usize) -> f64 {
        self.start_h() + i as f64 * self.pace_h()
    }

    pub fn station(&self, kind: &str) -> Option<&Station> {
        self.stations.iter().find(|s| s.kind == kind)
    }

    pub fn boy(&self) -> String {
        self.boys.first().cloned().unwrap_or_default()
    }

    /// Everyone who walks: the keeper, the reeve, the eldest, the boys and the rest.
    pub fn all_walkers(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let named = [&self.keeper, &self.reeve, &self.eldest];
        for w in named
            .into_iter()
            .chain(self.boys.iter())
            .chain(self.walkers.iter())
        {
            if !w.is_empty() && !out.contains(w) {
                out.push(w.clone());
            }
        }
        out
    }
}

pub fn defs(world: &World) -> BoundsDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.bounds.clone())
        .unwrap_or_default()
}

/// Where the shots put the stations (by id).
#[derive(Resource, Clone, Debug, Default)]
pub struct BoundsPlaces {
    pub stations: BTreeMap<String, DVec3>,
}

// --------------------------------------------------------------------------------- the state

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bounds {
    /// The keeper asked the player to walk (the quest's start).
    pub asked: bool,
    /// The walk set off.
    pub began: bool,
    /// The next station to be reached, and how many the walkers were sent on to.
    pub next: usize,
    pub sent: usize,
    /// The stations reached, and those the player was at.
    pub reached: Vec<String>,
    pub kept: Vec<String>,
    pub reached_h: f64,
    /// The station kind whose talk waits for the barks (and any talk) to end.
    pub pending: String,
    /// "", "you", "paid", "refused".
    pub bumped: String,
    /// "", "true", "wrong", "set_back".
    pub stone: String,
    pub stone_told: bool,
    /// "", "standing", "down", "left", "merrit" (the player went to its maker), "taken",
    /// "kept".
    pub hedge: String,
    /// "", "shared", "settled", "peace", "ours", "theirs", "fought".
    pub ford: String,
    pub ended: bool,
    pub walked: bool,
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

impl Bounds {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn walking(&self) -> bool {
        self.began && !self.ended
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
    let mut s = world.resource_mut::<Bounds>();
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
        let s = world.resource::<Bounds>();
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
        let mut s = world.resource_mut::<Bounds>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": BD_FILE, "node": next.node, "owner": next.owner}),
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
        .get_resource::<BoundsPlaces>()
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

/// The days the keeper asks the player to walk (before the walk, not yet asked).
pub fn asking(world: &World) -> bool {
    let d = defs(world);
    if d.is_empty() {
        return false;
    }
    let (day, _) = now_day_hour(world);
    let s = world.get_resource::<Bounds>();
    let done = s.is_some_and(|s| s.asked || s.began || s.ended);
    !done && day >= d.day - d.ask_days() && day <= d.day
}

/// R69's wrong was told (the dead confessed it) but not set right: the player knows who
/// moved the stone.
pub fn confessed(world: &World) -> bool {
    world
        .get_resource::<crate::revenant::Revenant>()
        .is_some_and(|r| r.confessed() && !r.righted())
}

fn righted(world: &World) -> bool {
    world
        .get_resource::<crate::revenant::Revenant>()
        .is_some_and(|r| r.righted())
}

fn facts(world: &mut World) {
    let s = world.resource::<Bounds>().clone();
    set_fact(world, "bd_asked", json!(s.asked));
    set_fact(world, "bd_began", json!(s.began));
    set_fact(
        world,
        "bd_station",
        json!(s.reached.last().cloned().unwrap_or_default()),
    );
    set_fact(world, "bd_kept", json!(s.kept.len()));
    set_fact(world, "bd_bumped", json!(s.bumped));
    set_fact(world, "bd_stone", json!(s.stone));
    set_fact(world, "bd_hedge", json!(s.hedge));
    set_fact(world, "bd_ford", json!(s.ford));
    set_fact(
        world,
        "bd_walked",
        json!(if !s.ended {
            ""
        } else if s.walked {
            "yes"
        } else {
            "no"
        }),
    );
}

// ------------------------------------------------------------------------------- the asking

pub fn ask(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    if d.is_empty() {
        return Err("Nobody walks the bounds here.".into());
    }
    let s = world.resource::<Bounds>().clone();
    if s.asked {
        return Err("You said you'd walk.".into());
    }
    if s.ended {
        return Err("The bounds were beaten this year.".into());
    }
    {
        let mut s = world.resource_mut::<Bounds>();
        s.asked = true;
        s.note(format!("{} asked you to walk the bounds", d.keeper));
    }
    facts(world);
    quest_event(world, "bd_asked", &d.keeper, json!({"day": d.day}));
    Ok(())
}

// --------------------------------------------------------------------------------- the walk

/// The walkers sent on to station `i` (the next place's walk too, at its bound).
fn send(world: &mut World, i: usize) {
    let d = defs(world);
    world.resource_mut::<Bounds>().sent = i + 1;
    let Some(at) = station_at(world, i) else {
        return;
    };
    for (k, who) in d.all_walkers().iter().enumerate() {
        errand(world, who, at, "bounds", 1.2 + (k % 5) as f64 * 0.8);
    }
    if d.stations.get(i).is_some_and(|s| s.kind == "neighbour") {
        let theirs: Vec<String> = std::iter::once(d.neighbour.keeper.clone())
            .chain(d.neighbour.walkers.iter().cloned())
            .filter(|w| !w.is_empty())
            .collect();
        for (k, who) in theirs.iter().enumerate() {
            errand(world, who, at, "bounds_neighbour", 3.5 + k as f64 * 0.7);
        }
    }
}

fn walk_step(world: &mut World) {
    let d = defs(world);
    let (day, hour) = now_day_hour(world);
    let s = world.resource::<Bounds>().clone();
    if s.ended || d.day <= 0 && d.stations.is_empty() {
        return;
    }
    // The day went by: the rest of the walk passes without the player.
    if day > d.day {
        while world.resource::<Bounds>().next < d.stations.len()
            && !world.resource::<Bounds>().ended
        {
            let i = world.resource::<Bounds>().next;
            reach(world, i, true);
        }
        return;
    }
    if day != d.day {
        return;
    }
    let i = s.next;
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let talking = crate::arms::talking(world);
    if s.sent <= i {
        let ready = if i == 0 {
            hour >= d.start_h() - WAIT_H
        } else {
            (s.pending.is_empty() && !talking && s.queue.is_empty())
                || hour >= d.at_h(i - 1) + d.pace_h() * 0.5
        };
        if ready {
            send(world, i);
        }
    }
    if hour < d.at_h(i) {
        return;
    }
    let late = if i + 1 < d.stations.len() {
        hour >= d.at_h(i + 1)
    } else {
        hour >= d.at_h(i) + d.pace_h()
    };
    let at = station_at(world, i);
    let keeper = pos_named(world, &d.keeper);
    let there = at.zip(keeper).is_some_and(|(a, k)| flat(a, k) <= ARRIVE_M);
    if !late && !there && keeper.is_some() && hour < d.at_h(i) + WAIT_H {
        return;
    }
    // A talk still open at the last station waits, unless the walk is late.
    if !late && (talking || !world.resource::<Bounds>().pending.is_empty()) {
        return;
    }
    if world.resource::<Bounds>().sent <= i {
        send(world, i);
    }
    let _ = st;
    reach(world, i, late);
}

/// Station `i` reached (`late`: its hour passed, so nobody hears and the player wasn't
/// there).
pub fn reach(world: &mut World, i: usize, late: bool) {
    let d = defs(world);
    let Some(st) = d.stations.get(i).cloned() else {
        return;
    };
    let now = game_hours(world);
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
        let mut s = world.resource_mut::<Bounds>();
        s.next = s.next.max(i + 1);
        s.sent = s.sent.max(i + 1);
        s.reached.push(st.id.clone());
        s.reached_h = now;
        s.pending.clear();
        if kept {
            s.kept.push(st.id.clone());
        }
        s.version += 1;
    }
    let mut says = Vec::new();
    match st.kind.as_str() {
        "start" => {
            {
                let mut s = world.resource_mut::<Bounds>();
                s.began = true;
                s.note(format!("the walk set off from {name}"));
            }
            says.push(say(&d.keeper, "BdOrder"));
            says.push(say(&d.eldest, "BdMind"));
            quest_event(world, "bd_began", &d.keeper, json!({"kept": kept}));
        }
        "gospel" => {
            world
                .resource_mut::<Bounds>()
                .note(format!("the gospel read at {name}, the boys switched"));
            says.push(say(&d.keeper, "BdGospel"));
            says.push(say(&d.eldest, "BdWands"));
            says.push(say(&d.boy(), "BdOw"));
            says.push(say(&d.eldest, "BdHalfpence"));
        }
        "stone" => {
            let wrong = !righted(world) && !d.stone.by.is_empty();
            {
                let mut s = world.resource_mut::<Bounds>();
                s.stone = if wrong { "wrong" } else { "true" }.into();
                if kept {
                    s.pending = "stone".into();
                } else if wrong {
                    s.stone = "set_back".into();
                    s.note(format!(
                        "{} saw {name} had crept {} feet, and the walkers set it back",
                        d.eldest, d.stone.feet
                    ));
                } else {
                    s.note(format!("{name} stood true"));
                }
            }
            if kept && wrong {
                quest_event(
                    world,
                    "bd_stone_wrong",
                    &d.eldest,
                    json!({"feet": d.stone.feet}),
                );
            }
            if !kept && wrong {
                says.push(say(&d.keeper, "BdCurse"));
                says.push(say(&d.eldest, "BdAmen"));
            }
        }
        "hedge" => {
            {
                let mut s = world.resource_mut::<Bounds>();
                if kept {
                    s.hedge = "standing".into();
                    s.pending = "hedge".into();
                } else {
                    s.hedge = "left".into();
                    s.note(format!(
                        "{}'s hedge across the way left standing on {}'s word",
                        d.hedge.who, d.reeve
                    ));
                }
            }
            says.push(say(&d.eldest, "BdHedgeSeen"));
            says.push(say(&d.reeve, "BdHedgeReeve"));
            if kept {
                quest_event(world, "bd_hedge_seen", &d.hedge.who, json!({}));
            }
        }
        "neighbour" => {
            {
                let mut s = world.resource_mut::<Bounds>();
                if kept {
                    s.pending = "neighbour".into();
                } else {
                    s.ford = "fought".into();
                    s.note(format!(
                        "the walk met {}'s at {name}: blows over {}, and nothing settled",
                        d.neighbour.place, d.neighbour.strip
                    ));
                }
            }
            says.push(say(&d.neighbour.keeper, "BdTheirs"));
            says.push(say(&d.eldest, "BdOurs"));
            quest_event(
                world,
                "bd_ford_met",
                &d.neighbour.keeper,
                json!({"kept": kept}),
            );
        }
        "drink" => {
            says.push(say(&d.keeper, "BdDrink"));
        }
        _ => {}
    }
    if hear {
        queue(world, says);
    }
    if st.kind == "drink" || i + 1 >= d.stations.len() {
        end_walk(world);
    }
    facts(world);
}

fn end_walk(world: &mut World) {
    let d = defs(world);
    let walked = {
        let mut s = world.resource_mut::<Bounds>();
        if s.ended {
            return;
        }
        s.ended = true;
        s.walked = s.kept.len() + 1 >= d.stations.len();
        let n = s.kept.len();
        let line = if s.walked {
            "the bounds beaten, and you walked them".to_string()
        } else {
            format!("the bounds beaten; you were at {n} of {}", d.stations.len())
        };
        s.note(line);
        s.walked
    };
    if walked {
        deed(world, "good", 1.0, "walked the Valley's bounds", &d.keeper);
        deed(world, "good", 1.0, "walked the Valley's bounds", &d.eldest);
    }
    for w in d.all_walkers() {
        dismiss(world, &w);
    }
    dismiss(world, &d.neighbour.keeper);
    for w in &d.neighbour.walkers {
        dismiss(world, w);
    }
    facts(world);
    quest_event(world, "bd_walked", &d.keeper, json!({"walked": walked}));
}

/// The station's talk starts once its barks are said (and any other talk is over).
fn pending_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Bounds>().clone();
    if s.pending.is_empty() || !s.queue.is_empty() || crate::arms::talking(world) {
        return;
    }
    let (node, owner) = match s.pending.as_str() {
        "stone" => ("BdBump", d.eldest.clone()),
        "hedge" => ("BdHedge", d.eldest.clone()),
        "neighbour" => ("BdFord", d.keeper.clone()),
        _ => ("", String::new()),
    };
    world.resource_mut::<Bounds>().pending.clear();
    if node.is_empty() || !alive(world, &owner) || !has_api(world, "story.start") {
        return;
    }
    let _ = call_api(
        world,
        "story.start",
        json!({"path": BD_FILE, "node": node, "owner": owner}),
    );
}

// ------------------------------------------------------------------------- the choices

/// The newcomer bumped on the stone: `how` take, pay (a boy takes it for a chit) or refuse.
pub fn bump(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Bounds>().clone();
    if s.stone.is_empty() {
        return Err("There's no stone to be bumped on.".into());
    }
    if !s.bumped.is_empty() {
        return Err("That's done.".into());
    }
    let out = match how {
        "take" => {
            deed(
                world,
                "good",
                1.0,
                "took a bump on the merestone like the lads",
                &d.eldest,
            );
            "you"
        }
        "pay" => {
            pay(world, d.bump_pay(), &d.boy())?;
            "paid"
        }
        "refuse" => {
            deed(
                world,
                "bad",
                1.0,
                "wouldn't be bumped on the merestone",
                &d.eldest,
            );
            "refused"
        }
        _ => return Err(format!("No such answer: {how}.")),
    };
    {
        let mut s = world.resource_mut::<Bounds>();
        s.bumped = out.into();
        let line = match out {
            "you" => "you were bumped on the stone like the boys".to_string(),
            "paid" => format!("{} took your bump for a chit", d.boy()),
            _ => "you wouldn't be bumped on the stone".to_string(),
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "bd_bumped", &d.eldest, json!({"how": out}));
    Ok(out.into())
}

/// The crept stone set back: `how` tell (the player names who moved it) or set (where the
/// eldest remembers it).
pub fn stone(world: &mut World, how: &str) -> Result<(), String> {
    let d = defs(world);
    let s = world.resource::<Bounds>().clone();
    if s.stone != "wrong" {
        return Err("The stone stands where it stood.".into());
    }
    let told = match how {
        "tell" if confessed(world) => true,
        "tell" => return Err("You don't know who moved it.".into()),
        "set" => false,
        _ => return Err(format!("No such answer: {how}.")),
    };
    {
        let mut s = world.resource_mut::<Bounds>();
        s.stone = "set_back".into();
        s.stone_told = told;
        let line = if told {
            format!(
                "you told the walk {} moved the stone; it was set back {} feet",
                d.stone.by, d.stone.feet
            )
        } else {
            format!(
                "the stone set back {} feet where {} remembers it",
                d.stone.feet, d.eldest
            )
        };
        s.note(line);
    }
    let mut says = vec![say(&d.keeper, "BdCurse"), say(&d.eldest, "BdAmen")];
    if told {
        deed(
            world,
            "good",
            2.0,
            "told the walk who moved the merestone into their field",
            &d.stone.wronged,
        );
        says.push(say(&d.stone.wronged, "BdThanks"));
    }
    queue(world, says);
    facts(world);
    quest_event(world, "bd_stone_set", &d.eldest, json!({"told": told}));
    Ok(())
}

/// The hedge across the way: `how` down, leave, or merrit (the player goes to its maker).
pub fn hedge(world: &mut World, how: &str) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Bounds>().clone();
    if s.hedge != "standing" {
        return Err("There's no hedge to argue about.".into());
    }
    let who = d.hedge.who.clone();
    let out = match how {
        "down" => {
            deed(
                world,
                "bad",
                2.0,
                "threw down their hedge on the common",
                &who,
            );
            deed(
                world,
                "good",
                1.0,
                "threw down a hedge across the Valley's common",
                &d.eldest,
            );
            queue(world, vec![say(&d.boy(), "BdHedgeDown")]);
            "down"
        }
        "leave" => {
            deed(
                world,
                "bad",
                1.0,
                "let a hedge stand across the common",
                &d.eldest,
            );
            "left"
        }
        "merrit" => "merrit",
        _ => return Err(format!("No such answer: {how}.")),
    };
    {
        let mut s = world.resource_mut::<Bounds>();
        s.hedge = out.into();
        let line = match out {
            "down" => format!("the walkers threw down {who}'s hedge"),
            "left" => format!("{who}'s hedge left standing on {}'s word", d.reeve),
            _ => format!("you said you'd go to {who} about the hedge"),
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "bd_hedge", &who, json!({"how": out}));
    Ok(out.into())
}

/// At the hedge's maker: talked into taking it up (`pass`), or not.
pub fn merrit(world: &mut World, pass: bool) -> Result<String, String> {
    let d = defs(world);
    if world.resource::<Bounds>().hedge != "merrit" {
        return Err("Nobody's asked about the hedge.".into());
    }
    let who = d.hedge.who.clone();
    let out = if pass {
        deed(
            world,
            "good",
            1.0,
            "talked them into taking up their own hedge",
            &who,
        );
        deed(
            world,
            "good",
            1.0,
            "had a hedge taken off the common",
            &d.eldest,
        );
        "taken"
    } else {
        "kept"
    };
    {
        let mut s = world.resource_mut::<Bounds>();
        s.hedge = out.into();
        let line = if pass {
            format!("{who} will take the hedge up")
        } else {
            format!("{who} keeps the hedge")
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "bd_hedge", &who, json!({"how": out}));
    Ok(out.into())
}

/// At the neighbour's bound: `how` gospel (`pass` the persuasion), eldest, constable, or push
/// (`pass` the scuffle).
pub fn ford(world: &mut World, how: &str, pass: bool) -> Result<String, String> {
    let d = defs(world);
    let s = world.resource::<Bounds>().clone();
    let met = d
        .station("neighbour")
        .is_some_and(|st| s.reached.contains(&st.id));
    if !met || !s.ford.is_empty() {
        return Err("There's nobody at the ford to argue with.".into());
    }
    let theirs: Vec<String> = std::iter::once(d.neighbour.keeper.clone())
        .chain(d.neighbour.walkers.iter().cloned())
        .filter(|w| !w.is_empty())
        .collect();
    let out = match (how, pass) {
        ("gospel", true) => {
            deed(
                world,
                "good",
                1.0,
                "had the two walks read the gospel together",
                &d.neighbour.keeper,
            );
            deed(world, "good", 1.0, "kept the peace at the bound", &d.keeper);
            queue(world, vec![say(&d.keeper, "BdFootOnStone")]);
            "shared"
        }
        ("gospel", false) => "fought",
        ("eldest", _) => {
            if !alive(world, &d.eldest) {
                return Err("There's nobody old enough to remember.".into());
            }
            deed(
                world,
                "good",
                1.0,
                "asked the old men where the bound ran",
                &d.eldest,
            );
            "settled"
        }
        ("constable", _) => {
            if !crate::shrine_ale::constable(world) {
                return Err("You're not the constable.".into());
            }
            "peace"
        }
        ("push", true) => {
            for w in &theirs {
                deed(
                    world,
                    "bad",
                    2.0,
                    "pushed their walk back over the water",
                    w,
                );
            }
            let place = station_at_kind(world, "neighbour")
                .map(|p| place_holding(world, p))
                .unwrap_or_default();
            crate::rumour::court_word(
                world,
                format!("bounds_ford_fight_{}", d.day),
                "bounds_ford_fight",
                PLAYER,
                &d.neighbour.strip,
                place,
                &theirs,
            );
            "ours"
        }
        ("push", false) => "theirs",
        _ => return Err(format!("No such answer: {how}.")),
    };
    {
        let mut s = world.resource_mut::<Bounds>();
        s.ford = out.into();
        let strip = &d.neighbour.strip;
        let place = &d.neighbour.place;
        let line = match out {
            "shared" => {
                "the two walks read the gospel together, a foot each on the stone".to_string()
            }
            "settled" => format!(
                "{} said where the bound ran: the ford the Valley's, {strip} {place}'s",
                d.eldest
            ),
            "peace" => {
                format!("the constable kept the peace at the ford; {strip} left for the court")
            }
            "ours" => {
                format!("you pushed {place}'s walk back over the water: {strip} the Valley's")
            }
            "theirs" => format!("a bloody nose at the ford, and {strip} {place}'s"),
            _ => "the two walks came to blows at the ford".to_string(),
        };
        s.note(line);
    }
    facts(world);
    quest_event(world, "bd_ford", &d.neighbour.keeper, json!({"how": out}));
    Ok(out.into())
}

fn station_at_kind(world: &mut World, kind: &str) -> Option<DVec3> {
    let d = defs(world);
    let i = d.stations.iter().position(|s| s.kind == kind)?;
    station_at(world, i)
}

// ------------------------------------------------------------------------------ the frame

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Bounds::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if !world.resource::<Bounds>().quiet {
        walk_step(world);
        pending_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("bounds", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Bounds::default);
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
        "is_bd_keeper" => json!(!d.keeper.is_empty() && d.keeper == me),
        "is_bd_eldest" => json!(!d.eldest.is_empty() && d.eldest == me),
        "is_bd_hedger" => json!(!d.hedge.who.is_empty() && d.hedge.who == me),
        "is_bd_neighbour" => json!(!d.neighbour.keeper.is_empty() && d.neighbour.keeper == me),
        "is_bd_walker" => json!(d.all_walkers().contains(&me)),
        _ => global(world, what, arg),
    }
}

fn global(world: &mut World, what: &str, _arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Bounds>().clone();
    let (day, _) = now_day_hour(world);
    match what {
        "bd_asking" => json!(asking(world)),
        "bd_asked" => json!(s.asked),
        "bd_walk_day" => json!(day == d.day && !s.ended),
        "bd_walking" => json!(s.walking()),
        "bd_ended" => json!(s.ended),
        "bd_keeper" => json!(d.keeper),
        "bd_eldest" => json!(d.eldest),
        "bd_reeve" => json!(d.reeve),
        "bd_boy" => json!(d.boy()),
        "bd_you" => json!(you(world)),
        "bd_start_h" => json!(d.start_h().floor() as i64),
        "bd_first" => json!(
            d.stations
                .first()
                .map(|s| s.name.clone())
                .unwrap_or_default()
        ),
        "bd_station" => json!(s.reached.last().cloned().unwrap_or_default()),
        "bd_bumped" => json!(s.bumped),
        "bd_stone" => json!(s.stone),
        "bd_confessed" => json!(confessed(world)),
        "bd_stone_by" => json!(d.stone.by),
        "bd_wronged" => json!(d.stone.wronged),
        "bd_feet" => json!(d.stone.feet),
        "bd_hedge" => json!(s.hedge),
        "bd_hedger" => json!(d.hedge.who),
        "bd_ford" => json!(s.ford),
        "bd_constable" => json!(crate::shrine_ale::constable(world)),
        "bd_neighbour" => json!(d.neighbour.place),
        "bd_their_keeper" => json!(d.neighbour.keeper),
        "bd_strip" => json!(d.neighbour.strip),
        "bd_kept_n" => json!(s.kept.len()),
        "bd_stations_n" => json!(d.stations.len()),
        "bd_walked" => json!(s.walked),
        "bd_pay" => json!(d.bump_pay()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Bounds>() else {
        return json!({"reached": [], "kept": [], "notes": []});
    };
    json!({"asked": s.asked, "began": s.began, "next": s.next, "sent": s.sent,
           "reached": s.reached, "kept": s.kept, "pending": s.pending, "bumped": s.bumped,
           "stone": s.stone, "stone_told": s.stone_told, "hedge": s.hedge, "ford": s.ford,
           "ended": s.ended, "walked": s.walked, "notes": s.notes})
}

pub fn restore(world: &mut World, saved: Bounds) {
    let mut s = world.get_resource_or_insert_with(Bounds::default);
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
    app.init_resource::<Bounds>();
    app.register_api(
        "story.bounds",
        "Beating the bounds. {act: \"ask\"} the player said they'd walk; {act: \"bump\", how: \
         take|pay|refuse} at the stone; {act: \"stone\", how: tell|set} the crept stone set \
         back; {act: \"hedge\", how: down|leave|merrit}; {act: \"merrit\", pass} at the \
         hedge's maker; {act: \"ford\", how: gospel|eldest|constable|push, pass}; {act: \
         \"reach\"} the next station reached now; {act: \"at\", stations: {id: [x, y, z]}} the \
         shots' places; {act: \"quiet\", quiet}; {act: \"hush\"} the words not yet said \
         dropped. Returns the state.",
        r#"{"act": "bump", "how": "take"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let pass = args.get("pass").and_then(Json::as_bool).unwrap_or(false);
            world.get_resource_or_insert_with(Bounds::default);
            let out = match s("act").as_str() {
                "ask" => done(ask(world).map(|_| json!({"ok": true}))),
                "bump" => done(bump(world, &s("how")).map(|b| json!({"ok": true, "bumped": b}))),
                "stone" => done(stone(world, &s("how")).map(|_| json!({"ok": true}))),
                "hedge" => done(hedge(world, &s("how")).map(|h| json!({"ok": true, "hedge": h}))),
                "merrit" => done(merrit(world, pass).map(|h| json!({"ok": true, "hedge": h}))),
                "ford" => {
                    done(ford(world, &s("how"), pass).map(|f| json!({"ok": true, "ford": f})))
                }
                "reach" => {
                    let i = world.resource::<Bounds>().next;
                    if i < defs(world).stations.len() {
                        send(world, i);
                        reach(world, i, false);
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": "The walk is over."})
                    }
                }
                "at" => {
                    let mut p = world
                        .get_resource::<BoundsPlaces>()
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
                    world.resource_mut::<Bounds>().quiet = q;
                    json!({"ok": true})
                }
                "hush" => {
                    world.resource_mut::<Bounds>().queue.clear();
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
