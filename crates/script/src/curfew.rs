//! After the bell: the curfew, the taverns shut, the watch's night book and the eaves (Round 67,
//! research §73).
//!
//! Round 45 answers NPC AI's night watch ("Who goes there?", [`crate::bounty::night`]): passed
//! by a lodging, a word or a few chits, or held in the lockup till morning. This round gives
//! the night its law and sends it to the view of frankpledge ([`crate::offices::present`]).
//!
//! * **The bell.** At [`CurfewDefs::bell_h`] the watch cries the curfew at the cross (London,
//!   1285: none to go about the streets "after Curfew tolled"; Earls Colne's leet, 1578: none
//!   out of their houses "after the ninth hour", 12d). The fact `curfew` holds till dawn.
//! * **The taverns.** A quarter before the bell the taverner calls the last cup; at the bell
//!   they turn their drinkers out (no taverner to keep open or let anyone sit after curfew:
//!   40d the first time, then 6s 8d, 10s, 20s, then never to sell again). Still in the room
//!   after [`CurfewDefs::grace_h`], the player is told again; they can ask to sit on for
//!   [`CurfewDefs::sit`] chits ("on my head if the watch comes"). The watch meeting them later
//!   that night knows where they came from, and the taverner is presented; else, by dawn, word
//!   gets round half the time ([`KEPT_TOLD_P`]). Each time again the fine climbs.
//! * **The night book.** Every time the watch asks who they are after the bell it is written
//!   down ([`NightMet`]): passed with a light (no fault: "if no suspicion be found he shall go
//!   quit", Winchester 1285), passed with none (abroad without a light, [`CurfewDefs::dark`]),
//!   held till morning ([`CurfewDefs::held`]), walked off ([`CurfewDefs::evaded`]), or a
//!   watchman paid to see nobody (nothing to present). The worst of each night goes to the
//!   next view, doubled once a view has amerced the player for night-walking before.
//! * **The eaves.** After the bell, standing still for [`LISTEN_S`] at a house of the places
//!   file's `eaves` while its householder is in: "Who's out there?" Gone past [`SEEN_M`] within
//!   [`FLEE_S`], nobody knows who it was; still there, they are seen, and the householder will
//!   present an eavesdropper at the view (John Rexheth, 1425, "listening at night and snooping
//!   into the secrets of his neighbours"; Agnes Nevell, 1517, under Edward Node's windows).
//!
//! The places files' `curfew` {bell_h, dawn_h, by, at, grace_h, sit, dark, held, evaded,
//! eaves_fine, taverner [fines in turn], taverns [{who, room}], eaves [{house, who}]}. Lines in
//! `curfew.yarn` (STAND-IN); the view's in `offices.yarn`. Facts: `curfew`, `curfew_day`,
//! `sat_after_bell`, `kept_found`, `kept_quiet`, `night_presented`, `eaves_seen` (and the view's
//! `night_amerced`, `walk_amerced`, `eaves_amerced`). Save key "curfew".

use engine_core::prelude::*;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, hour_of, pay, where_is};
use crate::offices::Presentment;
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const CURFEW_FILE: &str = "dialogue/shared/curfew";
/// The bell (game hours): about nine at night, as in London's 1285 ordinances.
pub const BELL_H: f64 = 21.0;
/// The night ends (game hours).
pub const DAWN_H: f64 = 5.0;
/// The taverner calls the last cup this long before the bell (game hours).
pub const LAST_CALL_H: f64 = 0.25;
/// Still in the tavern this long after the bell (game hours): told again.
pub const GRACE_H: f64 = 0.2;
/// Chits a taverner takes to let the player sit on after the bell.
pub const SIT: u64 = 2;
/// Fines at the view: abroad without a light, held till morning, walked off from the watch,
/// an eavesdropper; a taverner who kept drinkers (the first time, then each time after).
pub const DARK: u64 = 1;
pub const HELD: u64 = 2;
pub const EVADED: u64 = 2;
pub const EAVES: u64 = 2;
pub const TAVERNER: [u64; 4] = [2, 4, 6, 12];
/// A kept drinker nobody of the watch met: word gets round by dawn this often.
pub const KEPT_TOLD_P: f64 = 0.5;
/// Under the eaves: this near a house's wall (meters past its radius), still (moved less than
/// [`STILL_M`]) for [`LISTEN_S`] real seconds; the householder asks; gone [`SEEN_M`] off in
/// [`FLEE_S`] real seconds, unseen.
pub const EAVES_M: f64 = 1.8;
pub const STILL_M: f64 = 0.35;
pub const LISTEN_S: f64 = 10.0;
pub const FLEE_S: f64 = 8.0;
pub const SEEN_M: f64 = 7.0;
/// A tavern room's reach when the places file gives none (meters).
pub const ROOM_M: f64 = 6.0;
/// The bell is cried to the player when they are this near the cross (meters); further off
/// they only hear it (the fact and the note).
pub const CRY_M: f64 = 60.0;
pub const SAY_S: f64 = 2.6;
const KEEP: usize = 24;
const NIGHTS: usize = 40;

// ------------------------------------------------------------------------------- the places

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TavernDef {
    /// The taverner.
    pub who: String,
    /// The room they keep (a place id).
    pub room: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EavesDef {
    /// The house (a place id).
    pub house: String,
    /// The householder who hears.
    pub who: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurfewDefs {
    pub bell_h: f64,
    pub dawn_h: f64,
    /// Who cries the bell (the watch), and where.
    pub by: String,
    pub at: String,
    pub grace_h: f64,
    pub sit: u64,
    pub dark: u64,
    pub held: u64,
    pub evaded: u64,
    pub eaves_fine: u64,
    pub taverner: Vec<u64>,
    pub taverns: Vec<TavernDef>,
    pub eaves: Vec<EavesDef>,
}

impl CurfewDefs {
    pub fn is_empty(&self) -> bool {
        self.by.is_empty() && self.taverns.is_empty() && self.eaves.is_empty()
    }

    pub fn extend(&mut self, o: CurfewDefs) {
        for (mine, theirs) in [(&mut self.by, o.by), (&mut self.at, o.at)] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.bell_h, o.bell_h),
            (&mut self.dawn_h, o.dawn_h),
            (&mut self.grace_h, o.grace_h),
        ] {
            if theirs > 0.0 {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.sit, o.sit),
            (&mut self.dark, o.dark),
            (&mut self.held, o.held),
            (&mut self.evaded, o.evaded),
            (&mut self.eaves_fine, o.eaves_fine),
        ] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
        if !o.taverner.is_empty() {
            self.taverner = o.taverner;
        }
        self.taverns.extend(o.taverns);
        self.eaves.extend(o.eaves);
    }

    fn or(v: f64, d: f64) -> f64 {
        if v > 0.0 { v } else { d }
    }
    fn or_n(v: u64, d: u64) -> u64 {
        if v > 0 { v } else { d }
    }
    pub fn bell_h(&self) -> f64 {
        Self::or(self.bell_h, BELL_H)
    }
    pub fn dawn_h(&self) -> f64 {
        Self::or(self.dawn_h, DAWN_H)
    }
    pub fn grace_h(&self) -> f64 {
        Self::or(self.grace_h, GRACE_H)
    }
    pub fn sit(&self) -> u64 {
        Self::or_n(self.sit, SIT)
    }
    pub fn fine(&self, kind: &str) -> u64 {
        match kind {
            "dark" => Self::or_n(self.dark, DARK),
            "held" => Self::or_n(self.held, HELD),
            "evaded" => Self::or_n(self.evaded, EVADED),
            "eaves" => Self::or_n(self.eaves_fine, EAVES),
            _ => 0,
        }
    }
    /// The taverner's fine the `n`th time (from 0); past the list, its last.
    pub fn taverner_fine(&self, n: usize) -> u64 {
        let list: &[u64] = if self.taverner.is_empty() {
            &TAVERNER
        } else {
            &self.taverner
        };
        list.get(n).or(list.last()).copied().unwrap_or(0)
    }
    pub fn tavern_of(&self, who: &str) -> Option<&TavernDef> {
        self.taverns.iter().find(|t| t.who == who)
    }
}

pub fn defs(world: &World) -> CurfewDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.curfew.clone())
        .unwrap_or_default()
}

/// Where the shots put the cross, the taverns and the houses (`story.curfew {act: "at"}`).
#[derive(Resource, Clone, Debug, Default)]
pub struct CurfewPlaces {
    pub at: Option<DVec3>,
    /// The taverner, where their room is and how far it reaches.
    pub taverns: Vec<(String, DVec3, f64)>,
    /// The house's words ("the healer's house"), the householder, where, how far.
    pub eaves: Vec<(String, String, DVec3, f64)>,
}

// ------------------------------------------------------------------------------- the book

/// The watch asked who they were after the bell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NightMet {
    /// The night (the day its evening fell on).
    pub night: i64,
    pub h: f64,
    pub guard: String,
    /// "passed", "bribed", "held", "evaded".
    pub how: String,
    /// No light on them but the watchman's lantern.
    pub dark: bool,
    /// Out of a tavern that kept them past the bell (the taverner).
    pub from: String,
}

/// A taverner let the player sit on after the bell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub night: i64,
    pub who: String,
    pub h: f64,
    /// The player has left the room since.
    pub left: bool,
    /// The watch knew, or word got round: presented.
    pub found: bool,
    /// Dawn came and nobody knew.
    pub quiet: bool,
}

/// Under a house's eaves after the bell.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Eaves {
    pub night: i64,
    pub h: f64,
    pub house: String,
    pub who: String,
    /// "asked" (the householder called out), "seen", "gone".
    pub how: String,
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Curfew {
    /// The night the bell last rang for.
    pub rung: i64,
    pub rung_h: f64,
    /// The night the last cup was called for.
    pub last_call: i64,
    pub nights: Vec<NightMet>,
    pub kept: Vec<Kept>,
    pub eaves: Vec<Eaves>,
    /// The tavern turned the player out tonight (the taverner, and how often told).
    pub told: Vec<(String, i64, u8)>,
    pub notes: Vec<String>,
    /// The line being said speaks of this.
    pub ctx: Json,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    /// At a house's wall: which, since when (real seconds), from where.
    #[serde(skip)]
    pub listen: Option<(String, f64, DVec3)>,
    /// Asked "Who's out there?": which house, when (real seconds).
    #[serde(skip)]
    pub asked: Option<(String, f64)>,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Default for Curfew {
    fn default() -> Self {
        Curfew {
            rung: -1,
            rung_h: 0.0,
            last_call: -1,
            nights: Vec::new(),
            kept: Vec::new(),
            eaves: Vec::new(),
            told: Vec::new(),
            notes: Vec::new(),
            ctx: Json::Null,
            queue: Vec::new(),
            next_say: 0.0,
            listen: None,
            asked: None,
            quiet: false,
            version: 0,
        }
    }
}

impl Curfew {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// Tonight's taverner who let the player sit on.
    pub fn kept_tonight(&self, night: i64) -> Option<&Kept> {
        self.kept.iter().rev().find(|k| k.night == night)
    }
}

// ----------------------------------------------------------------------------- the helpers

/// The night an hour belongs to: before dawn it is still last night.
pub fn night_of(world: &World, h: f64) -> i64 {
    let d = defs(world);
    let day = day_of(h);
    if hour_of(h) < d.dawn_h() {
        day - 1
    } else {
        day
    }
}

/// After the bell and before dawn, the bell rung for tonight.
pub fn after_bell(world: &World) -> bool {
    let now = game_hours(world);
    let Some(s) = world.get_resource::<Curfew>() else {
        return false;
    };
    s.rung >= 0 && s.rung == night_of(world, now) && !day_part(world, now)
}

/// Daytime: from dawn to the bell.
fn day_part(world: &World, h: f64) -> bool {
    let d = defs(world);
    let hr = hour_of(h);
    hr >= d.dawn_h() && hr < d.bell_h()
}

fn roll(who: &str, night: i64, what: &str) -> f64 {
    let mut x: u64 = 0xcbf29ce484222325;
    for b in who.bytes().chain(what.bytes()).chain(night.to_le_bytes()) {
        x ^= u64::from(b);
        x = x.wrapping_mul(0x100000001b3);
    }
    (x >> 11) as f64 / (1u64 << 53) as f64
}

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

fn fact_n(world: &World, name: &str) -> u64 {
    world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.values.get(name).and_then(Json::as_u64))
        .unwrap_or(0)
}

fn bump(world: &mut World, name: &str) {
    let n = fact_n(world, name) + 1;
    set_fact(world, name, json!(n));
}

fn queue(world: &mut World, says: Vec<Say>) {
    let real = real_now(world);
    let mut s = world.resource_mut::<Curfew>();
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
        let s = world.resource::<Curfew>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Curfew>();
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
            json!({"path": CURFEW_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn cross_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<CurfewPlaces>().and_then(|p| p.at) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.at).or_else(|| crate::arms::court_at(world))
}

/// The taverns: who keeps each, where its room is, how far it reaches.
fn taverns(world: &mut World) -> Vec<(String, DVec3, f64)> {
    if let Some(p) = world.get_resource::<CurfewPlaces>()
        && !p.taverns.is_empty()
    {
        return p.taverns.clone();
    }
    let d = defs(world);
    let mut out = Vec::new();
    for t in &d.taverns {
        let r = world
            .get_resource::<StoryWorld>()
            .and_then(|w| w.place(&t.room).map(|p| p.radius_m()))
            .unwrap_or(ROOM_M);
        if let Some(at) = place_at(world, &t.room) {
            out.push((t.who.clone(), at, r));
        }
    }
    out
}

/// The houses with ears: their words, the householder, where, how far the house reaches.
fn houses(world: &mut World) -> Vec<(String, String, DVec3, f64)> {
    if let Some(p) = world.get_resource::<CurfewPlaces>()
        && !p.eaves.is_empty()
    {
        return p.eaves.clone();
    }
    let d = defs(world);
    let mut out = Vec::new();
    for e in &d.eaves {
        let (name, r) = world
            .get_resource::<StoryWorld>()
            .and_then(|w| w.place(&e.house).map(|p| (p.title(), p.radius_m())))
            .unwrap_or_else(|| (e.house.clone(), 4.0));
        if let Some(at) = place_at(world, &e.house) {
            out.push((name, e.who.clone(), at, r));
        }
    }
    out
}

/// The tavern the player is in (its taverner), if any.
fn in_tavern(world: &mut World) -> Option<String> {
    let me = me_at(world)?;
    taverns(world)
        .into_iter()
        .find(|(_, at, r)| flat(me, *at) <= *r && (me.y - at.y).abs() < 2.4)
        .map(|t| t.0)
}

fn outdoors(world: &mut World) -> bool {
    let Some(me) = me_at(world) else {
        return true;
    };
    world
        .get_resource::<engine_world::Indoors>()
        .is_none_or(|i| !i.sheltered(me))
}

/// How the watch speaks of the player: their name, "the newcomer" once received or sworn, else
/// "the stranger" ([`crate::offices`]).
fn you(world: &mut World) -> String {
    crate::offices::you(world)
}

// ------------------------------------------------------------------------------- the bell

/// The bell rung now for tonight.
pub fn ring(world: &mut World) -> i64 {
    let now = game_hours(world);
    let night = night_of(world, now);
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Curfew>();
        s.rung = night;
        s.rung_h = now;
        s.told.retain(|t| t.1 == night);
        s.note("the curfew bell at the cross".into());
    }
    set_fact(world, "curfew", json!(true));
    set_fact(world, "curfew_day", json!(night));
    quest_event(world, "curfew_rung", &d.by, json!({"night": night}));
    let near = match (me_at(world), cross_at(world)) {
        (Some(p), Some(c)) => flat(p, c) <= CRY_M,
        _ => false,
    };
    let mut says = Vec::new();
    if near && !d.by.is_empty() {
        says.push(say(&d.by, "CurfewBell", json!({})));
    }
    if let Some(t) = in_tavern(world) {
        says.push(say(&t, "TavernShut", json!({"taverner": t})));
        world.resource_mut::<Curfew>().told.push((t, night, 1));
    }
    queue(world, says);
    night
}

fn bell_step(world: &mut World) {
    let now = game_hours(world);
    let d = defs(world);
    let night = night_of(world, now);
    let hr = hour_of(now);
    let rung = world.resource::<Curfew>().rung;
    if day_part(world, now) {
        // Dawn: the night closed.
        if rung >= 0 && rung < day_of(now) && fact_bool(world, "curfew") {
            dawn(world, rung);
        }
        // The last cup, a quarter before the bell.
        if hr >= d.bell_h() - LAST_CALL_H
            && world.resource::<Curfew>().last_call < night
            && let Some(t) = in_tavern(world)
        {
            world.resource_mut::<Curfew>().last_call = night;
            queue(
                world,
                vec![say(&t, "TavernLastCall", json!({"taverner": t}))],
            );
        }
        return;
    }
    if rung < night {
        ring(world);
    }
}

fn fact_bool(world: &World, name: &str) -> bool {
    world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.values.get(name).and_then(Json::as_bool))
        .unwrap_or(false)
}

/// The night ended: the curfew lifts; a kept drinker nobody of the watch met may be told.
fn dawn(world: &mut World, night: i64) {
    set_fact(world, "curfew", json!(false));
    let kept: Vec<Kept> = world
        .resource::<Curfew>()
        .kept
        .iter()
        .filter(|k| k.night == night && !k.found && !k.quiet)
        .cloned()
        .collect();
    for k in kept {
        let told = roll(&k.who, night, "kept_told") < KEPT_TOLD_P;
        if told {
            kept_found(world, &k.who, night, "");
            continue;
        }
        if let Some(x) = world
            .resource_mut::<Curfew>()
            .kept
            .iter_mut()
            .find(|x| x.night == night && x.who == k.who)
        {
            x.quiet = true;
        }
        set_fact(world, "kept_quiet", json!(k.who));
    }
    world
        .resource_mut::<Curfew>()
        .note("dawn: the curfew lifts".into());
}

// ----------------------------------------------------------------------------- the taverns

fn tavern_step(world: &mut World) {
    if !after_bell(world) {
        return;
    }
    let now = game_hours(world);
    let night = night_of(world, now);
    let d = defs(world);
    let here = in_tavern(world);
    // Left a tavern that let them sit on.
    {
        let mut s = world.resource_mut::<Curfew>();
        if let Some(k) = s
            .kept
            .iter_mut()
            .rev()
            .find(|k| k.night == night && !k.left)
            && here.as_deref() != Some(k.who.as_str())
        {
            k.left = true;
            s.version += 1;
        }
    }
    let Some(t) = here else {
        return;
    };
    let sitting = world
        .resource::<Curfew>()
        .kept
        .iter()
        .any(|k| k.night == night && k.who == t && !k.left);
    if sitting || crate::arms::talking(world) {
        return;
    }
    let (told, rung_h) = {
        let s = world.resource::<Curfew>();
        let told = s
            .told
            .iter()
            .find(|x| x.0 == t && x.1 == night)
            .map_or(0, |x| x.2);
        (told, s.rung_h)
    };
    // Came in after the bell, or still here after the grace: told (once more).
    let due = told == 0 || (told == 1 && now - rung_h >= d.grace_h());
    if !due {
        return;
    }
    {
        let mut s = world.resource_mut::<Curfew>();
        if let Some(x) = s.told.iter_mut().find(|x| x.0 == t && x.1 == night) {
            x.2 += 1;
        } else {
            s.told.push((t.clone(), night, 1));
        }
    }
    let node = if told == 0 {
        "TavernShut"
    } else {
        "TavernOutYou"
    };
    queue(world, vec![say(&t, node, json!({"taverner": t}))]);
}

/// The taverner lets the player sit on after the bell, for [`CurfewDefs::sit`] chits.
pub fn sit(world: &mut World, who: &str) -> Result<u64, String> {
    if !after_bell(world) {
        return Err("The bell's not rung yet.".into());
    }
    let d = defs(world);
    let now = game_hours(world);
    let night = night_of(world, now);
    if world
        .resource::<Curfew>()
        .kept
        .iter()
        .any(|k| k.night == night && k.who == who && !k.left)
    {
        return Err("You're sitting on already.".into());
    }
    let fee = d.sit();
    if crate::arms::have(world) < fee {
        return Err(format!("That's {fee} chits, and you haven't got it."));
    }
    pay(world, fee, who)?;
    {
        let mut s = world.resource_mut::<Curfew>();
        s.kept.push(Kept {
            night,
            who: who.into(),
            h: now,
            ..Default::default()
        });
        s.note(format!(
            "{who} lets you sit on after the bell ({fee} chits)"
        ));
    }
    set_fact(world, "sat_after_bell", json!(who));
    quest_event(world, "sat_after_bell", who, json!({"night": night}));
    Ok(fee)
}

/// The taverner who kept the player is found out: presented at the next view.
fn kept_found(world: &mut World, who: &str, night: i64, by: &str) {
    let d = defs(world);
    let n = crate::offices::presented_before(world, who, &["kept"]);
    let fine = d.taverner_fine(n);
    let now = game_hours(world);
    let by = if by.is_empty() {
        d.by.clone()
    } else {
        by.to_string()
    };
    crate::offices::present(
        world,
        Presentment {
            key: format!("kept_{who}_{night}"),
            by,
            who: who.into(),
            kind: "kept".into(),
            fault: "kept drinkers in after the curfew bell".into(),
            fine,
            still: n > 0,
            day: night,
            h: now,
            paid: false,
        },
    );
    {
        let mut s = world.resource_mut::<Curfew>();
        if let Some(k) = s.kept.iter_mut().find(|k| k.night == night && k.who == who) {
            k.found = true;
        }
        s.note(format!(
            "{who} will answer at the view for keeping you after the bell"
        ));
    }
    set_fact(world, "kept_found", json!(who));
    quest_event(world, "kept_found", who, json!({"night": night}));
}

// ---------------------------------------------------------------------------- the night book

/// The watch asked who goes there and it ended `how` ("passed", "bribed", "held", "evaded"):
/// written in the night book after the bell, and the worst of the night presented.
pub fn met(world: &mut World, guard: &str, how: &str, dark: bool) {
    world.get_resource_or_insert_with(Curfew::default);
    if defs(world).is_empty() || !after_bell(world) {
        return;
    }
    let now = game_hours(world);
    let night = night_of(world, now);
    let from = world
        .resource::<Curfew>()
        .kept_tonight(night)
        .filter(|k| k.left)
        .map(|k| k.who.clone())
        .unwrap_or_default();
    {
        let mut s = world.resource_mut::<Curfew>();
        // A watchman paid after he asked: the same meeting, bought off.
        let same = s
            .nights
            .last_mut()
            .filter(|m| m.night == night && m.guard == guard && now - m.h < 0.5);
        if let Some(m) = same {
            // Bought off: his letting them pass after it changes nothing.
            if m.how == "bribed" && how == "passed" {
                return;
            }
            m.how = how.into();
            m.dark |= dark;
        } else {
            s.nights.push(NightMet {
                night,
                h: now,
                guard: guard.into(),
                how: how.into(),
                dark,
                from: from.clone(),
            });
            if s.nights.len() > NIGHTS {
                s.nights.remove(0);
            }
        }
        s.note(format!(
            "{guard} met you after the bell: {}{}",
            match how {
                "passed" => "let you pass",
                "bribed" => "paid to see nobody",
                "held" => "held you till morning",
                "evaded" => "you walked off",
                other => other,
            },
            if dark { ", no light on you" } else { "" }
        ));
    }
    quest_event(
        world,
        "curfew_met",
        guard,
        json!({"how": how, "dark": dark, "night": night}),
    );
    // (A watchman paid to see nobody saw nobody come out of anywhere.)
    if !from.is_empty() && how != "bribed" {
        let found = world
            .resource::<Curfew>()
            .kept
            .iter()
            .any(|k| k.night == night && k.who == from && k.found);
        if !found {
            kept_found(world, &from.clone(), night, guard);
        }
    }
    // The worst of the night (a paid watchman saw nobody: nothing).
    let night_of_it: Vec<NightMet> = world
        .resource::<Curfew>()
        .nights
        .iter()
        .filter(|m| m.night == night && m.how != "bribed")
        .cloned()
        .collect();
    let worst = night_of_it
        .iter()
        .filter_map(|m| {
            let kind = match m.how.as_str() {
                "held" => "held",
                "evaded" => "evaded",
                "passed" if m.dark => "dark",
                _ => return None,
            };
            Some((kind, m.guard.clone()))
        })
        .max_by_key(|(k, _)| defs(world).fine(k));
    let Some((kind, by)) = worst else {
        return;
    };
    let d = defs(world);
    let before = crate::offices::presented_before(world, PLAYER, &["dark", "held", "evaded"]);
    let still = before > 0;
    let fine = d.fine(kind) * if still { 2 } else { 1 };
    let fault = match kind {
        "held" => "abroad after the curfew bell, and held by the watch till morning",
        "evaded" => "abroad after the curfew bell, and walked off from the watch",
        _ => "abroad after the curfew bell without a light",
    };
    let put = crate::offices::present(
        world,
        Presentment {
            key: format!("night_{night}"),
            by,
            who: PLAYER.into(),
            kind: kind.into(),
            fault: fault.into(),
            fine,
            still,
            day: night,
            h: now,
            paid: false,
        },
    );
    if put {
        bump(world, "night_presented");
        quest_event(
            world,
            "night_presented",
            guard,
            json!({"kind": kind, "fault": fault, "fine": fine}),
        );
    }
}

// ------------------------------------------------------------------------------- the eaves

fn eaves_step(world: &mut World) {
    let real = real_now(world);
    // A householder's question waiting on the player's going.
    if let Some((house, at)) = world.resource::<Curfew>().asked.clone() {
        if real - at < FLEE_S {
            return;
        }
        world.resource_mut::<Curfew>().asked = None;
        let Some((name, who, c, r)) = houses(world).into_iter().find(|h| h.0 == house) else {
            return;
        };
        let me = me_at(world);
        let gone = me.is_none_or(|p| flat(p, c) > r + SEEN_M);
        seen_or_gone(world, &name, &who, !gone);
        return;
    }
    if !after_bell(world) || !outdoors(world) || crate::arms::talking(world) {
        world.resource_mut::<Curfew>().listen = None;
        return;
    }
    let Some(me) = me_at(world) else {
        return;
    };
    let night = night_of(world, game_hours(world));
    let near = houses(world).into_iter().find(|(_, _, c, r)| {
        let d = flat(me, *c);
        d > r - 0.6 && d <= r + EAVES_M
    });
    let Some((name, who, _, _)) = near else {
        world.resource_mut::<Curfew>().listen = None;
        return;
    };
    // Once a night at each house.
    if world
        .resource::<Curfew>()
        .eaves
        .iter()
        .any(|e| e.night == night && e.house == name)
    {
        return;
    }
    let listen = world.resource::<Curfew>().listen.clone();
    match listen {
        Some((h, since, from)) if h == name && flat(me, from) <= STILL_M => {
            if real - since >= LISTEN_S && home(world, &who, &name) {
                ask(world, &name, &who, night);
            }
        }
        _ => world.resource_mut::<Curfew>().listen = Some((name, real, me)),
    }
}

/// Whether the householder is in: their body within the house's reach (or nowhere to be
/// found: abed in a house the game doesn't open).
fn home(world: &mut World, who: &str, house: &str) -> bool {
    if !alive(world, who) {
        return false;
    }
    let Some(p) = where_is(world, who) else {
        return true;
    };
    houses(world)
        .into_iter()
        .find(|h| h.0 == house)
        .is_some_and(|(_, _, c, r)| flat(p, c) <= r + 3.0)
}

/// "Who's out there?"
pub fn ask(world: &mut World, house: &str, who: &str, night: i64) {
    let now = game_hours(world);
    let real = real_now(world);
    {
        let mut s = world.resource_mut::<Curfew>();
        s.listen = None;
        s.asked = Some((house.into(), real));
        s.eaves.push(Eaves {
            night,
            h: now,
            house: house.into(),
            who: who.into(),
            how: "asked".into(),
        });
        s.note(format!("{who} heard someone at {house}'s wall"));
    }
    queue(
        world,
        vec![say(who, "EavesWho", json!({"house": house, "who": who}))],
    );
}

/// The householder looked out: still there, seen (presented at the view); gone, nobody.
fn seen_or_gone(world: &mut World, house: &str, who: &str, seen: bool) {
    let now = game_hours(world);
    let night = night_of(world, now);
    let you = you(world);
    {
        let mut s = world.resource_mut::<Curfew>();
        if let Some(e) = s
            .eaves
            .iter_mut()
            .rev()
            .find(|e| e.night == night && e.house == house)
        {
            e.how = if seen { "seen" } else { "gone" }.into();
        }
        s.note(if seen {
            format!("{who} saw you under the eaves of {house}")
        } else {
            format!("gone before {who} looked out")
        });
    }
    let ctx = json!({"house": house, "who": who, "you": you});
    queue(
        world,
        vec![say(who, if seen { "EavesSeen" } else { "EavesGone" }, ctx)],
    );
    if !seen {
        return;
    }
    let d = defs(world);
    let before = crate::offices::presented_before(world, PLAYER, &["eaves"]);
    let fine = d.fine("eaves") * if before > 0 { 2 } else { 1 };
    crate::offices::present(
        world,
        Presentment {
            key: format!("eaves_{night}_{house}"),
            by: who.into(),
            who: PLAYER.into(),
            kind: "eaves".into(),
            fault: format!("listening under the eaves of {house} at night"),
            fine,
            still: before > 0,
            day: night,
            h: now,
            paid: false,
        },
    );
    bump(world, "eaves_seen");
    quest_event(
        world,
        "eaves_seen",
        who,
        json!({"house": house, "fine": fine}),
    );
}

// ------------------------------------------------------------------------------- the step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Curfew::default);
    if defs(world).is_empty() && world.get_resource::<CurfewPlaces>().is_none() {
        say_step(world);
        return;
    }
    if !world.resource::<Curfew>().quiet {
        bell_step(world);
        tavern_step(world);
        eaves_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

fn ctx_str(s: &Curfew, k: &str) -> String {
    s.ctx[k].as_str().unwrap_or_default().to_string()
}

/// `story_info("curfew", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Curfew::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = crate::case::name_of(world, e);
    let d = defs(world);
    let now = game_hours(world);
    let night = night_of(world, now);
    let s = world.resource::<Curfew>().clone();
    match what {
        "is_taverner" => json!(!me.is_empty() && taverns(world).iter().any(|t| t.0 == me)),
        "is_curfew_watch" => json!(!me.is_empty() && d.by == me),
        "sitting_here" => json!(
            s.kept
                .iter()
                .any(|k| k.night == night && k.who == me && !k.left)
        ),
        "can_sit_here" => json!(
            after_bell(world)
                && taverns(world).iter().any(|t| t.0 == me)
                && in_tavern(world).as_deref() == Some(me.as_str())
                && !s
                    .kept
                    .iter()
                    .any(|k| k.night == night && k.who == me && !k.left)
        ),
        _ => global(world, what),
    }
}

/// "half an hour past the bell", "two hours past the bell": the time since it, as said.
pub fn past_words(h: f64) -> String {
    match h {
        h if h < 0.4 => "and the bell just rung",
        h if h < 0.8 => "half an hour past the bell",
        h if h < 1.25 => "an hour past the bell",
        h if h < 1.75 => "an hour and a half past the bell",
        h if h < 2.5 => "two hours past the bell",
        _ => "hours past the bell",
    }
    .into()
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    let now = game_hours(world);
    let night = night_of(world, now);
    let s = world.resource::<Curfew>().clone();
    match what {
        "curfew_rung" => json!(after_bell(world)),
        "curfew_sit" => json!(d.sit()),
        "curfew_have" => json!(crate::arms::have(world)),
        // Tonight: out of a tavern that kept them, the taverner ("" none).
        "curfew_from" => json!(
            s.kept_tonight(night)
                .filter(|k| k.left)
                .map(|k| k.who.clone())
                .unwrap_or_default()
        ),
        // How long since the bell, as the watch would say it.
        "curfew_past" => json!(past_words(now - s.rung_h)),
        "curfew_met_tonight" => json!(s.nights.iter().filter(|m| m.night == night).count()),
        "curfew_you" => json!(you(world)),
        "curfew_you_cap" => json!(crate::arms::cap(&you(world))),
        // A line in hand.
        "curfew_house" => json!(ctx_str(&s, "house")),
        "curfew_taverner" => json!(ctx_str(&s, "taverner")),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Curfew>() else {
        return json!({"nights": [], "kept": [], "eaves": [], "notes": []});
    };
    let now = game_hours(world);
    json!({"rung": s.rung, "rung_h": s.rung_h, "night": night_of(world, now),
           "after_bell": after_bell(world), "nights": s.nights, "kept": s.kept,
           "eaves": s.eaves, "notes": s.notes})
}

/// A save's book put back.
pub fn restore(world: &mut World, saved: Curfew) {
    let mut s = world.get_resource_or_insert_with(Curfew::default);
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

pub fn register(app: &mut App) {
    app.init_resource::<Curfew>();
    app.register_api(
        "story.curfew",
        "After the bell: the curfew, the taverns, the night book, the eaves. {act: \"ring\"} \
         the bell rung now; {act: \"dawn\"} the night over; {act: \"sit\", who} the taverner \
         lets the player sit on; {act: \"met\", guard, how: passed | bribed | held | evaded, \
         dark?} the watch met them; {act: \"listen\", house?} a householder hears them at the \
         wall now; {act: \"at\", at?, taverns?: [{who, at, radius?}], eaves?: [{house, who, at, \
         radius?}]} the shots' places; {act: \"quiet\", quiet}. Returns the book.",
        r#"{"act": "sit", "who": "Wenna Kell"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Curfew::default);
            let out = match s("act").as_str() {
                "ring" => json!({"ok": true, "night": ring(world)}),
                "dawn" => {
                    let night = world.resource::<Curfew>().rung;
                    dawn(world, night);
                    json!({"ok": true})
                }
                "sit" => match sit(world, &s("who")) {
                    Ok(fee) => json!({"ok": true, "paid": fee}),
                    Err(why) => json!({"ok": false, "why": why}),
                },
                "met" => {
                    let dark = args.get("dark").and_then(Json::as_bool).unwrap_or(false);
                    met(world, &s("guard"), &s("how"), dark);
                    json!({"ok": true})
                }
                "listen" => {
                    let night = night_of(world, game_hours(world));
                    let hs = houses(world);
                    let want = s("house");
                    match hs.into_iter().find(|h| want.is_empty() || h.0 == want) {
                        Some((name, who, _, _)) => {
                            ask(world, &name, &who, night);
                            json!({"ok": true, "house": name})
                        }
                        None => json!({"ok": false, "why": "no house"}),
                    }
                }
                "at" => {
                    let mut p = CurfewPlaces {
                        at: point(args.get("at")),
                        ..Default::default()
                    };
                    for t in args["taverns"].as_array().into_iter().flatten() {
                        if let Some(at) = point(t.get("at")) {
                            p.taverns.push((
                                t["who"].as_str().unwrap_or_default().into(),
                                at,
                                t["radius"].as_f64().unwrap_or(ROOM_M),
                            ));
                        }
                    }
                    for e in args["eaves"].as_array().into_iter().flatten() {
                        if let Some(at) = point(e.get("at")) {
                            p.eaves.push((
                                e["house"].as_str().unwrap_or_default().into(),
                                e["who"].as_str().unwrap_or_default().into(),
                                at,
                                e["radius"].as_f64().unwrap_or(3.0),
                            ));
                        }
                    }
                    world.insert_resource(p);
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Curfew>().quiet = q;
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

/// What the watch saw tonight, worst first, for the editor's panel: "Corran Pike let you
/// pass, no light on you".
pub fn met_words(m: &NightMet) -> String {
    format!(
        "{} {}{}",
        if m.guard.is_empty() {
            "the watch"
        } else {
            &m.guard
        },
        match m.how.as_str() {
            "passed" => "let you pass",
            "bribed" => "took chits to see nobody",
            "held" => "held you till morning",
            "evaded" => "asked, and you walked off",
            other => other,
        },
        if m.dark { ", no light on you" } else { "" }
    )
}
