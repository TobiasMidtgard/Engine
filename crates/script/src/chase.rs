//! The reeve's chase (Round 58, research §63): vert and venison, a wood's own law.
//!
//! * **The chase**: a lord's game preserve (the RPG's `preserves`: the Reeve's Chase east of
//!   the Ostrow farm, STAND-IN), its keeper who walks it and its lord. Game the player kills
//!   in it the RPG tells as `poached` (its skins are the lord's, stolen goods).
//! * **Taken with the manner** (Manwood's bloody-hand and back-bear): the keeper who saw the
//!   kill, or meets the player near it soon after (carrying its meat or hide, or blood on the
//!   hands), attaches them on the spot: the head and skin taken for the woodmote, and pledges
//!   asked, two for a first offence, four for a second, eight for a third (the Staffordshire
//!   forest pleas); a fourth is held.
//! * **The inquest**: a kill nobody took in the act is found on the keeper's round. The next
//!   morning the men of the four nearest townships come to where it lay, with the keeper and
//!   the lord: whoever saw it says so, the player can tell what they know, and nobody named it
//!   is "by persons unknown". A township that stayed away is amerced; the flesh goes to the
//!   sick (the Charter of the Forest's lepers, the poor and the sick of the place).
//! * **The woodmote**: the lord's court for the chase, at noon at least six hours after an
//!   attachment. The keeper presents, witnesses are heard, and the Charter's rule holds: no
//!   one loses life or limb for venison. Proved, the one attached is amerced by the beast
//!   (double in the fence month, the fortnight either side of Midsummer when the hinds fawn,
//!   and double again for every offence before); nothing to pay it with, held (the Charter's
//!   year and a day: a day in the RPG's jail, STAND-IN); not come, the fine doubled and the
//!   pledges amerced. Not proved, all go home.
//! * **The lord's leave**: the reeve can give leave to take a beast. Told to the keeper first,
//!   the kill is the reeve's own; untold, the keeper attaches and the leave clears it at the
//!   woodmote.
//! * **The poacher** (the places file's `poachers`): goes to a stand in the chase at dusk on
//!   their days, takes a beast and carries it home, leaving a blood trail (the RPG's
//!   `rpg.lay_trail`) to where it hangs, and sells venison at the back door. Seen at the stand,
//!   the trail followed or the venison bought, the player can tell the keeper, who names them
//!   at the inquest.
//!
//! Defined by the places files' `chase` {chases}. Facts: chase_kills, chase_taken (manner),
//! chase_attached_<slug>, chase_pledges, chase_court (the hour), chase_judged_<slug> (verdict),
//! chase_owed, chase_leave, chase_saw_<slug>, chase_trail_<slug>, chase_bought_<slug>,
//! chase_told_<slug>, chase_amerced_<slug> (a township). Save key "chase".

use std::collections::HashMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::{Died, RegardTier, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, hour_words, name_of, place_at, real_now, set_fact};
use crate::fair::{alive, come, day_of, dismiss, errand, hour_of, near, pay, slug, where_is};
use crate::quest_world::{StoryWorld, game_hours, player};

/// The chase's talk (the keeper's lines, the inquest's and the woodmote's).
pub const CHASE_FILE: &str = "dialogue/shared/chase";
/// Those summoned come within this of where they are called.
pub const COME_M: f64 = 5.0;
/// A gathering waits this long for the last of them (game hours, or real seconds).
pub const WAIT_H: f64 = 0.5;
pub const WAIT_S: f64 = 40.0;
/// One line over a head every this many real seconds.
pub const SAY_S: f64 = 2.6;
/// Taken with the manner: the keeper within this of the player (m), within this of the kill
/// (game hours).
pub const MANNER_M: f64 = 12.0;
pub const MANNER_H: f64 = 1.0;
/// Who saw a kill: folk within this of it (m).
pub const SAW_M: f64 = 30.0;
/// The keeper walks the chase at these hours of the day.
pub const ROUNDS: [f64; 2] = [7.0, 17.0];
/// The keeper finds a kill within this of it (m).
pub const FOUND_M: f64 = 3.0;
/// The inquest sits at this hour, at least this long after the kill was found.
pub const INQUEST_HOUR: f64 = 9.0;
pub const INQUEST_AFTER_H: f64 = 2.0;
/// Those called come this long before (game hours).
pub const SUMMON_H: f64 = 1.0;
/// A township with nobody within this of the inquest stayed away (m).
pub const SENT_M: f64 = 8.0;
/// The woodmote sits at this hour, at least this long after the attachment.
pub const COURT_HOUR: f64 = 12.0;
pub const COURT_AFTER_H: f64 = 6.0;
/// The player at the woodmote: within this of its place (m).
pub const AT_COURT_M: f64 = 12.0;
/// Pledges asked, by offence; past the last, held.
pub const PLEDGES: [usize; 3] = [2, 4, 8];
/// Held for want of the fine: days in the RPG's jail (the Charter's year and a day, STAND-IN).
pub const HELD_DAYS: u64 = 1;
/// The poacher sets out this long before the hour (game hours) and is seen within this (m).
pub const POACH_BEFORE_H: f64 = 0.75;
pub const SEE_POACH_M: f64 = 25.0;
/// The player at the end of a blood trail: within this of where it hangs (m), within this of
/// the kill (game hours).
pub const TRAIL_M: f64 = 4.0;
pub const TRAIL_H: f64 = 24.0;
/// The meat and skins of a kill (the RPG's items) the keeper takes for the woodmote.
pub const REMAINS: [&str; 7] = [
    "venison",
    "deer_hide",
    "antler",
    "boar_meat",
    "boar_hide",
    "rabbit_meat",
    "rabbit_pelt",
];
const KEEP: usize = 24;

// ------------------------------------------------------------------------------ the defs

/// A beast of the chase and its amercement.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BeastDef {
    /// The RPG's species name ("deer", "boar", "rabbit").
    pub kind: String,
    /// "a hind", "a boar".
    pub words: String,
    /// Chits for a first offence.
    pub fine: u64,
}

/// A township that sends men to the inquest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TownshipDef {
    pub name: String,
    /// Where it lies (a place id): the nearest are called.
    pub place: String,
    /// Who it sends.
    pub sends: Vec<String>,
}

/// One who takes the chase's game for themselves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PoacherDef {
    pub who: String,
    /// The stand in the chase (a place id) and where the meat hangs (a place id).
    pub stand: String,
    pub hangs: String,
    /// The hour they take it (dusk) and the beast.
    pub hour: f64,
    pub beast: String,
    /// Every this many days (counted from the first).
    pub every: u32,
    /// What venison costs at their back door (0: they sell none).
    pub sells: u64,
}

/// A lord's chase.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChaseDef {
    pub id: String,
    pub name: String,
    /// The RPG's preserve this is (its `poached` place).
    pub preserve: String,
    pub lord: String,
    pub keeper: String,
    /// Who sits with the lord at the woodmote.
    pub verderers: Vec<String>,
    /// The chase's ring: a place id, else a point and radius (STAND-IN, as the RPG's).
    pub place: String,
    pub at: Option<[f64; 3]>,
    pub radius: f64,
    /// Where the woodmote sits (a place id).
    pub court: String,
    /// Who the flesh of a found kill goes to.
    pub poor: String,
    pub beasts: Vec<BeastDef>,
    pub townships: Vec<TownshipDef>,
    /// How many townships the inquest calls (the nearest).
    pub inquest_n: usize,
    /// A township that stays away from the inquest pays this.
    pub absent_fine: u64,
    /// The fence month, [[month, day], [month, day]] of the RPG's calendar (from, to).
    pub fence: Vec<[u32; 2]>,
    pub poachers: Vec<PoacherDef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChaseDefs {
    pub chases: Vec<ChaseDef>,
}

impl ChaseDefs {
    pub fn extend(&mut self, o: ChaseDefs) {
        self.chases.extend(o.chases);
    }

    pub fn is_empty(&self) -> bool {
        self.chases.is_empty()
    }
}

fn defs(world: &World) -> ChaseDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.chase.clone())
        .unwrap_or_default()
}

fn chase_of(world: &World, id: &str) -> Option<ChaseDef> {
    let d = defs(world);
    d.chases
        .iter()
        .find(|c| c.id == id || (!id.is_empty() && c.preserve == id))
        .or_else(|| id.is_empty().then(|| d.chases.first()).flatten())
        .cloned()
}

// ----------------------------------------------------------------------------- the state

/// A beast killed in a chase.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kill {
    pub id: String,
    pub chase: String,
    pub beast: String,
    /// Who killed it (the player, or a poacher).
    pub who: String,
    pub at: [f64; 3],
    pub h: f64,
    /// Who was near enough to see it.
    pub saw: Vec<String>,
    pub fence: bool,
    /// Its meat or hide carried off.
    pub carried: bool,
    /// fresh, seeking (the keeper on the way), found, inquest, named, unknown, taken (with the
    /// manner), leave (by the lord's leave).
    pub state: String,
    /// bloody_hand, back_bear (taken with the manner).
    pub manner: String,
    pub found_h: Option<f64>,
}

/// An inquest on a found kill.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inquest {
    pub kill: String,
    pub chase: String,
    pub at: [f64; 3],
    pub due_h: f64,
    /// Who was called, and the townships called.
    pub summoned: Vec<String>,
    pub townships: Vec<String>,
    /// Townships with nobody there, amerced.
    pub absent: Vec<String>,
    /// Witnesses there who saw it.
    pub witnesses: Vec<String>,
    /// Who it named ("" by persons unknown), and on whose word ("" a witness's).
    pub named: String,
    pub told: String,
    /// set, summoned, gathering, saying, done.
    pub state: String,
    pub started_h: f64,
    pub started_real: f64,
}

/// One attached for the woodmote.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Attachment {
    pub id: String,
    pub kill: String,
    pub chase: String,
    pub who: String,
    /// bloody_hand, back_bear, named, owned (owned up).
    pub how: String,
    /// The witness the inquest heard, or what the player told.
    pub by: String,
    pub offence: u32,
    pub need: usize,
    pub pledges: Vec<String>,
    /// Held for the woodmote (no pledges allowed: a fourth offence).
    pub held: bool,
    pub court_h: f64,
    /// pledges, held, summoned, gathering, saying, judged.
    pub state: String,
    pub came: bool,
    /// amerced, cleared (by leave), not_proved, held (for want of the fine).
    pub verdict: String,
    pub fine: u64,
    pub paid: bool,
    pub started_h: f64,
    pub started_real: f64,
}

impl Attachment {
    pub fn short(&self) -> usize {
        self.need.saturating_sub(self.pledges.len())
    }

    pub fn open(&self) -> bool {
        self.state != "judged"
    }
}

/// The lord's leave to take a beast.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Leave {
    pub chase: String,
    pub beast: String,
    pub left: u32,
    /// Told to the keeper before the kill.
    pub told: bool,
    pub used: u32,
}

/// A poacher out tonight.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Poach {
    pub who: String,
    pub chase: String,
    pub day: i64,
    /// going, home, done.
    pub state: String,
    pub kill: String,
    pub started_h: f64,
}

/// What the player knows of a poacher: saw them at the stand, followed the trail, bought
/// their venison; and whether they told the keeper.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub saw: bool,
    pub trail: bool,
    pub bought: u32,
    pub told: String,
}

/// A line to say over a head.
#[derive(Clone, Debug)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Chase {
    pub kills: Vec<Kill>,
    pub inquests: Vec<Inquest>,
    pub attachments: Vec<Attachment>,
    pub leaves: Vec<Leave>,
    /// Offences judged, by who.
    pub offences: HashMap<String, u32>,
    /// What is owed to a lord, by who (unpaid amercements).
    pub owed: HashMap<String, u64>,
    pub poaches: Vec<Poach>,
    pub known: HashMap<String, Known>,
    /// The last round walked (game hours), by chase.
    pub rounds: HashMap<String, f64>,
    pub notes: Vec<String>,
    pub next_id: u32,
    /// What the talk reads: the attachment or inquest it is about now.
    pub last_attach: String,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    #[serde(skip)]
    pub died: MessageCursor<Died>,
    /// The player's kills lately: where each body fell and when (real seconds).
    #[serde(skip)]
    pub fell: Vec<(DVec3, f64)>,
    /// No poachers, no rounds (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Chase {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    pub fn kill(&self, id: &str) -> Option<usize> {
        self.kills.iter().position(|k| k.id == id)
    }

    pub fn attachment(&self, id: &str) -> Option<usize> {
        self.attachments.iter().position(|a| a.id == id)
    }

    /// The player's open attachment.
    pub fn mine(&self) -> Option<usize> {
        self.attachments
            .iter()
            .rposition(|a| a.who == PLAYER && a.open())
    }
}

fn keep<T>(v: &mut Vec<T>) {
    while v.len() > KEEP {
        v.remove(0);
    }
}

// ----------------------------------------------------------------------------- the helpers

/// Points the editor's shots put in for the chase, the woodmote, stands and where meat hangs
/// (its yard is not the Valley's).
#[derive(Resource, Clone, Debug, Default)]
pub struct ChasePlaces {
    pub ring: HashMap<String, (DVec3, f64)>,
    pub court: HashMap<String, DVec3>,
    pub spots: HashMap<String, DVec3>,
}

fn v3(p: DVec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn p3(a: [f64; 3]) -> DVec3 {
    DVec3::new(a[0], a[1], a[2])
}

/// A place by id, or the shots' point for it.
fn spot(world: &mut World, id: &str) -> Option<DVec3> {
    if let Some(p) = world
        .get_resource::<ChasePlaces>()
        .and_then(|c| c.spots.get(id).copied())
    {
        return Some(p);
    }
    place_at(world, id)
}

fn ring_of(world: &mut World, c: &ChaseDef) -> Option<(DVec3, f64)> {
    if let Some(r) = world
        .get_resource::<ChasePlaces>()
        .and_then(|p| p.ring.get(&c.id).copied())
    {
        return Some(r);
    }
    if let Some(a) = c.at {
        return Some((p3(a), c.radius.max(1.0)));
    }
    let p = place_at(world, &c.place)?;
    let r = world
        .get_resource::<StoryWorld>()
        .and_then(|w| {
            w.places
                .iter()
                .find(|x| x.id == c.place)
                .map(|x| x.radius as f64)
        })
        .unwrap_or(c.radius)
        .max(c.radius)
        .max(1.0);
    Some((p, r))
}

fn court_at(world: &mut World, c: &ChaseDef) -> Option<DVec3> {
    if let Some(p) = world
        .get_resource::<ChasePlaces>()
        .and_then(|g| g.court.get(&c.id).copied())
    {
        return Some(p);
    }
    place_at(world, &c.court)
}

/// The chase holding `p`, if any.
fn chase_at(world: &mut World, p: DVec3) -> Option<ChaseDef> {
    defs(world)
        .chases
        .into_iter()
        .find(|c| ring_of(world, c).is_some_and(|(at, r)| flat(at, p) <= r))
}

fn beast_of(c: &ChaseDef, kind: &str) -> BeastDef {
    c.beasts
        .iter()
        .find(|b| b.kind.eq_ignore_ascii_case(kind))
        .cloned()
        .unwrap_or_else(|| BeastDef {
            kind: kind.to_string(),
            words: format!("a {kind}"),
            fine: 4,
        })
}

/// The RPG's calendar day: (month, day of month), from its facts, else counted from the first
/// day (the 22nd of Thaw; thirty-day months, the five quiet days after Coldwake).
fn calendar(world: &mut World) -> (u32, u32) {
    if has_api(world, "rpg.date")
        && let Ok(d) = call_api(world, "rpg.date", json!({}))
        && let (Some(m), Some(dm)) = (d["month"].as_u64(), d["day_of_month"].as_u64())
    {
        return (m as u32, dm as u32);
    }
    let day = day_of(game_hours(world)).max(0) as u32;
    let doy = (21 + day) % 365;
    if doy >= 360 {
        return (12, doy - 359);
    }
    (doy / 30, doy % 30 + 1)
}

/// Whether today is in the chase's fence month.
pub fn fence_now(world: &mut World, c: &ChaseDef) -> bool {
    let (Some(from), Some(to)) = (c.fence.first(), c.fence.get(1)) else {
        return false;
    };
    let (m, d) = calendar(world);
    let n = |a: [u32; 2]| a[0] * 31 + a[1];
    let today = m * 31 + d;
    if n(*from) <= n(*to) {
        today >= n(*from) && today <= n(*to)
    } else {
        today >= n(*from) || today <= n(*to)
    }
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

fn queue(world: &mut World, says: Vec<Say>) {
    let real = real_now(world);
    let mut c = world.resource_mut::<Chase>();
    c.queue
        .extend(says.into_iter().filter(|s| !s.owner.is_empty()));
    c.next_say = c.next_say.max(real);
    c.version += 1;
}

fn say(owner: &str, node: &str) -> Say {
    Say {
        owner: owner.to_string(),
        node: node.to_string(),
    }
}

fn who_words(who: &str) -> String {
    if who == PLAYER {
        "you".into()
    } else {
        who.to_string()
    }
}

/// The next `hour` of the day at least `after` hours from `now`.
fn next_at(now: f64, hour: f64, after: f64) -> f64 {
    let mut t = (now / 24.0).floor() * 24.0 + hour;
    while t < now + after {
        t += 24.0;
    }
    t
}

/// Whether a talk is going with the player now (so the keeper doesn't start another).
fn talking(world: &mut World) -> bool {
    has_api(world, "story.state")
        && call_api(world, "story.state", json!({}))
            .is_ok_and(|s| s["current"].is_object() && s["current"]["ended"] != true)
}

/// The keeper speaks to the player now: a talk from the chase's file, if none is going.
fn keeper_talk(world: &mut World, c: &ChaseDef, node: &str) -> bool {
    if !has_api(world, "story.start") || talking(world) || !alive(world, &c.keeper) {
        return false;
    }
    call_api(
        world,
        "story.start",
        json!({"path": CHASE_FILE, "node": node, "owner": c.keeper}),
    )
    .is_ok()
}

// ------------------------------------------------------------------------------- kills

/// The RPG's `poached`: game the player killed in a preserve.
fn poached(world: &mut World, ev: &StoryEvent) {
    let me = player(world);
    if ev.actor.is_some() && ev.actor != me {
        return;
    }
    let real = real_now(world);
    let here = me.and_then(|e| crate::quest_world::pos_of(world, e));
    // Where it fell: the player's last kill (the engine's Died), else where they stand.
    let fell = world
        .resource::<Chase>()
        .fell
        .iter()
        .rev()
        .find(|(_, t)| real - *t <= 3.0)
        .map(|(p, _)| *p);
    let Some(at) = fell.or(here) else {
        return;
    };
    let c = chase_of(world, &ev.place).or_else(|| chase_at(world, at));
    let Some(c) = c else {
        return;
    };
    let beast = ev.item.trim_start_matches("species.").to_string();
    record_kill(world, &c, &beast, PLAYER, at);
}

/// A kill in chase `c`: who saw it, the fence month, the lord's leave.
fn record_kill(world: &mut World, c: &ChaseDef, beast: &str, who: &str, at: DVec3) -> String {
    let now = game_hours(world);
    let saw = near(world, at, SAW_M, &[who]);
    let mut saw: Vec<String> = saw.into_iter().filter(|s| s != who).collect();
    if who != PLAYER
        && player(world)
            .and_then(|e| crate::quest_world::pos_of(world, e))
            .is_some_and(|p| flat(p, at) <= SEE_POACH_M)
    {
        saw.insert(0, PLAYER.into());
    }
    let fence = fence_now(world, c);
    let words = beast_of(c, beast).words;
    let leave = if who == PLAYER {
        let mut ch = world.resource_mut::<Chase>();
        ch.leaves
            .iter_mut()
            .find(|l| l.chase == c.id && l.left > 0 && l.beast.eq_ignore_ascii_case(beast))
            .map(|l| {
                l.left -= 1;
                l.used += 1;
                l.told
            })
    } else {
        None
    };
    let id = {
        let mut ch = world.resource_mut::<Chase>();
        let n = ch.id();
        let id = format!("kill_{n}");
        ch.kills.push(Kill {
            id: id.clone(),
            chase: c.id.clone(),
            beast: beast.to_string(),
            who: who.to_string(),
            at: v3(at),
            h: now,
            saw: saw.clone(),
            fence,
            state: if leave.is_some() { "leave" } else { "fresh" }.into(),
            ..Default::default()
        });
        keep(&mut ch.kills);
        ch.note(format!(
            "{} took {words} in {}{}",
            who_words(who),
            c.name,
            if leave.is_some() {
                " by the lord's leave"
            } else {
                ""
            }
        ));
        id
    };
    let kills = world
        .resource::<Chase>()
        .kills
        .iter()
        .filter(|k| k.who == PLAYER)
        .count();
    if who == PLAYER {
        set_fact(world, "chase_kills", json!(kills));
        quest_event(
            world,
            "chase_poached",
            PLAYER,
            json!({"chase": c.name, "beast": words, "leave": leave.is_some()}),
        );
        // Told before, the keeper knows it for the lord's; untold, the keeper attaches if they
        // come on it and the leave clears it at the woodmote.
        if leave == Some(false) {
            let i = world.resource::<Chase>().kill(&id).expect("just pushed");
            world.resource_mut::<Chase>().kills[i].state = "fresh".into();
        }
        // The keeper saw it: after the player.
        if saw.contains(&c.keeper) && leave != Some(true) {
            let p = player(world).and_then(|e| crate::quest_world::pos_of(world, e));
            if let Some(p) = p {
                errand(world, &c.keeper, p, "chase.after", 1.4);
                queue(world, vec![say(&c.keeper, "KeeperHold")]);
            }
        }
    } else if saw.iter().any(|s| s == PLAYER) {
        let mut ch = world.resource_mut::<Chase>();
        ch.known.entry(who.to_string()).or_default().saw = true;
        ch.version += 1;
        set_fact(world, &format!("chase_saw_{}", slug(who)), json!(true));
        quest_event(
            world,
            "chase_saw",
            who,
            json!({"poacher": who, "beast": words}),
        );
    }
    id
}

/// The RPG's `take` of a kill's meat or hide soon after: carried off (back-bear).
fn took(world: &mut World, ev: &StoryEvent) {
    let me = player(world);
    if ev.actor.is_some() && ev.actor != me {
        return;
    }
    let item = ev.item.trim_start_matches("item.");
    if !REMAINS.contains(&item) {
        return;
    }
    let now = game_hours(world);
    let mut ch = world.resource_mut::<Chase>();
    if let Some(k) = ch
        .kills
        .iter_mut()
        .rev()
        .find(|k| k.who == PLAYER && k.state == "fresh" && now - k.h <= MANNER_H)
    {
        k.carried = true;
        ch.version += 1;
    }
}

/// Taken with the manner: the keeper on the player soon after a kill.
fn manner_step(world: &mut World) {
    let now = game_hours(world);
    let fresh: Vec<Kill> = world
        .resource::<Chase>()
        .kills
        .iter()
        .filter(|k| k.who == PLAYER && k.state == "fresh" && now - k.h <= MANNER_H)
        .cloned()
        .collect();
    let Some(p) = player(world).and_then(|e| crate::quest_world::pos_of(world, e)) else {
        return;
    };
    for k in fresh {
        let Some(c) = chase_of(world, &k.chase) else {
            continue;
        };
        let close = where_is(world, &c.keeper).is_some_and(|q| flat(q, p) <= MANNER_M);
        if !close || !alive(world, &c.keeper) {
            continue;
        }
        let manner = if k.carried {
            "back_bear"
        } else {
            "bloody_hand"
        };
        if let Some(i) = world.resource::<Chase>().kill(&k.id) {
            let mut ch = world.resource_mut::<Chase>();
            ch.kills[i].state = "taken".into();
            ch.kills[i].manner = manner.into();
        }
        dismiss(world, &c.keeper);
        // Close enough to take them at once: no shout of "Hold there!" after the talk starts.
        world
            .resource_mut::<Chase>()
            .queue
            .retain(|s| !(s.owner == c.keeper && s.node == "KeeperHold"));
        // The head and the skin for the woodmote.
        if has_api(world, "rpg.take") {
            for item in REMAINS {
                let _ = call_api(world, "rpg.take", json!({"item": item, "count": 99}));
            }
        }
        set_fact(world, "chase_taken", json!(manner));
        attach(world, &k.id, PLAYER, manner, &c.keeper);
        keeper_talk(world, &c, "KeeperTakes");
    }
}

// ---------------------------------------------------------------------- the keeper's round

/// At the round's hours the keeper walks to any kill not yet found, and finds it.
fn round_step(world: &mut World) {
    let now = game_hours(world);
    let quiet = world.resource::<Chase>().quiet;
    for c in defs(world).chases {
        let last = world
            .resource::<Chase>()
            .rounds
            .get(&c.id)
            .copied()
            .unwrap_or(now);
        let due = ROUNDS.iter().any(|h| {
            (day_of(now) as f64 * 24.0 + h) > last && (day_of(now) as f64 * 24.0 + h) <= now
        });
        world
            .resource_mut::<Chase>()
            .rounds
            .insert(c.id.clone(), now);
        if due && !quiet {
            go_round(world, &c);
        }
        seek_step(world, &c);
    }
}

/// The keeper sets out for the first kill nobody has found.
pub fn go_round(world: &mut World, c: &ChaseDef) -> bool {
    let k = world
        .resource::<Chase>()
        .kills
        .iter()
        .find(|k| k.chase == c.id && k.state == "fresh")
        .cloned();
    let Some(k) = k else {
        return false;
    };
    if !alive(world, &c.keeper) {
        return false;
    }
    let real = real_now(world);
    let now = game_hours(world);
    errand(world, &c.keeper, p3(k.at), "chase.round", 1.0);
    if let Some(i) = world.resource::<Chase>().kill(&k.id) {
        let mut ch = world.resource_mut::<Chase>();
        ch.kills[i].state = "seeking".into();
        ch.kills[i].found_h = Some(now);
        ch.note(format!("{} walks {}", c.keeper, c.name));
        // When they set out (real seconds) rides on the round's hour.
        ch.rounds.insert(format!("{}_real", k.id), real);
    }
    true
}

/// The keeper on the way to a kill: found on arrival (or after a while).
fn seek_step(world: &mut World, c: &ChaseDef) {
    let now = game_hours(world);
    let real = real_now(world);
    let seeking: Vec<Kill> = world
        .resource::<Chase>()
        .kills
        .iter()
        .filter(|k| k.chase == c.id && k.state == "seeking")
        .cloned()
        .collect();
    for k in seeking {
        let set_out = k.found_h.unwrap_or(now);
        let set_real = world
            .resource::<Chase>()
            .rounds
            .get(&format!("{}_real", k.id))
            .copied()
            .unwrap_or(real);
        let there = come(world, &c.keeper, Some(p3(k.at)), FOUND_M);
        if !there && now - set_out < WAIT_H * 2.0 && real - set_real < WAIT_S * 2.0 {
            continue;
        }
        found(world, c, &k);
    }
}

/// The keeper finds a kill: the inquest set for the next morning.
fn found(world: &mut World, c: &ChaseDef, k: &Kill) {
    let now = game_hours(world);
    let due = next_at(now, INQUEST_HOUR, INQUEST_AFTER_H);
    if let Some(i) = world.resource::<Chase>().kill(&k.id) {
        let mut ch = world.resource_mut::<Chase>();
        ch.kills[i].state = "found".into();
        ch.kills[i].found_h = Some(now);
        ch.inquests.push(Inquest {
            kill: k.id.clone(),
            chase: c.id.clone(),
            at: k.at,
            due_h: due,
            state: "set".into(),
            ..Default::default()
        });
        keep(&mut ch.inquests);
        ch.note(format!(
            "{} found {} in {}: the inquest at {}",
            c.keeper,
            beast_of(c, &k.beast).words,
            c.name,
            hour_words(hour_of(due))
        ));
    }
    dismiss(world, &c.keeper);
    queue(
        world,
        vec![
            say(&c.keeper, "KeeperFound"),
            say(&c.keeper, "KeeperInquest"),
        ],
    );
    set_fact(world, "chase_inquest", json!(hour_words(hour_of(due))));
    quest_event(
        world,
        "chase_found",
        &c.keeper,
        json!({"chase": c.name, "beast": beast_of(c, &k.beast).words,
               "when": hour_words(hour_of(due))}),
    );
}

// ------------------------------------------------------------------------------ the inquest

/// The nearest townships to a point (the inquest's), up to the chase's number.
fn townships_near(world: &mut World, c: &ChaseDef, at: DVec3) -> Vec<TownshipDef> {
    let mut ts: Vec<(f64, TownshipDef)> = c
        .townships
        .iter()
        .map(|t| {
            let d = spot(world, &t.place).map_or(f64::MAX / 2.0, |p| flat(p, at));
            (d, t.clone())
        })
        .collect();
    ts.sort_by(|a, b| a.0.total_cmp(&b.0));
    ts.into_iter()
        .take(c.inquest_n.max(1))
        .map(|x| x.1)
        .collect()
}

fn inquest_step(world: &mut World) {
    let now = game_hours(world);
    let real = real_now(world);
    let n = world.resource::<Chase>().inquests.len();
    for i in 0..n {
        let q = world.resource::<Chase>().inquests[i].clone();
        let Some(c) = chase_of(world, &q.chase) else {
            continue;
        };
        match q.state.as_str() {
            "set" if now >= q.due_h - SUMMON_H => {
                let ts = townships_near(world, &c, p3(q.at));
                let kill = world
                    .resource::<Chase>()
                    .kill(&q.kill)
                    .map(|k| world.resource::<Chase>().kills[k].clone())
                    .unwrap_or_default();
                let mut called: Vec<String> = vec![c.keeper.clone(), c.lord.clone()];
                for t in &ts {
                    called.extend(t.sends.iter().cloned());
                }
                // Whoever saw it is called too (not the one who took it).
                called.extend(kill.saw.iter().filter(|s| **s != PLAYER).cloned());
                let mut seen = std::collections::HashSet::new();
                called.retain(|w| !w.is_empty() && *w != kill.who && seen.insert(w.clone()));
                called.retain(|w| alive(world, w));
                for w in &called {
                    errand(world, w, p3(q.at), "chase.inquest", 2.6);
                }
                let mut ch = world.resource_mut::<Chase>();
                let qq = &mut ch.inquests[i];
                qq.summoned = called;
                qq.townships = ts.iter().map(|t| t.name.clone()).collect();
                qq.state = "summoned".into();
                ch.version += 1;
            }
            "summoned" if now >= q.due_h => {
                let mut ch = world.resource_mut::<Chase>();
                let qq = &mut ch.inquests[i];
                qq.state = "gathering".into();
                qq.started_h = now;
                qq.started_real = real;
                ch.version += 1;
            }
            "gathering" => {
                let at = Some(p3(q.at));
                let all = q
                    .summoned
                    .iter()
                    .all(|w| !alive(world, w) || come(world, w, at, COME_M));
                let waited = now - q.started_h >= WAIT_H || real - q.started_real >= WAIT_S;
                if all || waited {
                    inquest_sits(world, i, &c);
                }
            }
            _ => {}
        }
    }
}

/// The inquest heard: who stayed away, who saw it, what the player told; named or unknown.
fn inquest_sits(world: &mut World, i: usize, c: &ChaseDef) {
    let q = world.resource::<Chase>().inquests[i].clone();
    let at = p3(q.at);
    let kill = world
        .resource::<Chase>()
        .kill(&q.kill)
        .map(|k| world.resource::<Chase>().kills[k].clone())
        .unwrap_or_default();
    let here = near(world, at, SENT_M, &[]);
    let ts = townships_near(world, c, at);
    let absent: Vec<String> = ts
        .iter()
        .filter(|t| !t.sends.iter().any(|s| here.contains(s)))
        .map(|t| t.name.clone())
        .collect();
    let witnesses: Vec<String> = kill
        .saw
        .iter()
        .filter(|s| **s != PLAYER && here.contains(s) && **s != kill.who)
        .cloned()
        .collect();
    let told = world
        .resource::<Chase>()
        .known
        .get(&kill.who)
        .map(|k| k.told.clone())
        .unwrap_or_default();
    let named = if !witnesses.is_empty() || !told.is_empty() {
        kill.who.clone()
    } else {
        String::new()
    };
    {
        let mut ch = world.resource_mut::<Chase>();
        let qq = &mut ch.inquests[i];
        qq.absent = absent.clone();
        qq.witnesses = witnesses.clone();
        qq.named = named.clone();
        qq.told = told.clone();
        qq.state = "saying".into();
        ch.last_attach = q.kill.clone();
        ch.version += 1;
    }
    let mut says = vec![say(&c.keeper, "InquestOpens")];
    for t in &ts {
        if absent.contains(&t.name) {
            continue;
        }
        let first = t.sends.iter().find(|s| here.contains(*s)).cloned();
        if let Some(f) = first
            && !witnesses.contains(&f)
        {
            says.push(say(&f, "InquestTownship"));
        }
    }
    for w in &witnesses {
        says.push(say(w, "InquestSaw"));
    }
    if !told.is_empty() {
        says.push(say(&c.keeper, "InquestTold"));
    }
    if !absent.is_empty() {
        says.push(say(&c.keeper, "InquestAbsent"));
    }
    says.push(say(
        &c.lord,
        if named.is_empty() {
            "InquestUnknown"
        } else {
            "InquestNamed"
        },
    ));
    says.push(say(&c.keeper, "InquestFlesh"));
    queue(world, says);
    for t in &absent {
        set_fact(
            world,
            &format!("chase_amerced_{}", slug(t)),
            json!(c.absent_fine),
        );
        crate::rumour::court_word(
            world,
            format!("chase_absent_{}_{}", slug(t), q.kill),
            "chase_absent",
            t,
            &beast_of(c, &kill.beast).words,
            c.place.clone(),
            &here,
        );
    }
    let ki = world.resource::<Chase>().kill(&q.kill);
    if let Some(k) = ki {
        world.resource_mut::<Chase>().kills[k].state =
            if named.is_empty() { "unknown" } else { "named" }.into();
    }
    world.resource_mut::<Chase>().note(if named.is_empty() {
        format!("the inquest in {}: by persons unknown", c.name)
    } else {
        format!("the inquest in {}: {} named", c.name, who_words(&named))
    });
    if !named.is_empty() {
        let by = witnesses.first().cloned().unwrap_or_else(|| PLAYER.into());
        attach(world, &q.kill, &named, "named", &by);
    }
    quest_event(
        world,
        "chase_inquest",
        &c.keeper,
        json!({"named": named, "absent": absent, "chase": c.name}),
    );
}

/// The inquest's lines said: those called go home.
fn inquest_done(world: &mut World) {
    let saying = world.resource::<Chase>().queue.is_empty();
    if !saying {
        return;
    }
    let n = world.resource::<Chase>().inquests.len();
    for i in 0..n {
        let q = world.resource::<Chase>().inquests[i].clone();
        if q.state != "saying" {
            continue;
        }
        for w in &q.summoned {
            dismiss(world, w);
        }
        world.resource_mut::<Chase>().inquests[i].state = "done".into();
    }
}

// --------------------------------------------------------------------- attached and pledged

/// `who` attached for the woodmote on `by`'s word: pledges asked by offence, the court set.
fn attach(world: &mut World, kill: &str, who: &str, how: &str, by: &str) {
    let now = game_hours(world);
    let k = world
        .resource::<Chase>()
        .kill(kill)
        .map(|i| world.resource::<Chase>().kills[i].clone())
        .unwrap_or_default();
    let offence = world
        .resource::<Chase>()
        .offences
        .get(who)
        .copied()
        .unwrap_or(0)
        + 1;
    let need = PLEDGES.get(offence as usize - 1).copied();
    let held = need.is_none();
    let court_h = next_at(now, COURT_HOUR, COURT_AFTER_H);
    // Kin stand pledge for one of the village (their household, as frankpledge's tithing did).
    let mut pledges: Vec<String> = Vec::new();
    if who != PLAYER
        && let Some(n) = need
    {
        for (_, name) in crate::case::people(world) {
            if name != who && crate::rumour::same_home(world, &name, who) && pledges.len() < n {
                pledges.push(name);
            }
        }
    }
    let id = {
        let mut ch = world.resource_mut::<Chase>();
        let n = ch.id();
        let id = format!("attach_{n}");
        ch.attachments.push(Attachment {
            id: id.clone(),
            kill: kill.to_string(),
            chase: k.chase.clone(),
            who: who.to_string(),
            how: how.to_string(),
            by: by.to_string(),
            offence,
            need: need.unwrap_or(0),
            pledges,
            held,
            court_h,
            state: if held { "held" } else { "pledges" }.into(),
            ..Default::default()
        });
        keep(&mut ch.attachments);
        ch.last_attach = id.clone();
        ch.note(format!(
            "{} attached for the woodmote ({}), {}",
            who_words(who),
            manner_words(how),
            hour_words(hour_of(court_h))
        ));
        id
    };
    if held && who != PLAYER {
        hold(world, who);
    }
    let i = world.resource::<Chase>().attachment(&id).expect("pushed");
    pledged_check(world, i);
    let slugw = if who == PLAYER {
        "player".to_string()
    } else {
        slug(who)
    };
    set_fact(world, &format!("chase_attached_{slugw}"), json!(true));
    if who == PLAYER {
        set_fact(world, "chase_court", json!(hour_words(hour_of(court_h))));
        set_fact(world, "chase_pledges", json!(need.unwrap_or(0)));
    }
    quest_event(
        world,
        "chase_attached",
        who,
        json!({"who": who, "how": manner_words(how), "when": hour_words(hour_of(court_h))}),
    );
}

pub fn manner_words(how: &str) -> &'static str {
    match how {
        "bloody_hand" => "bloody hand",
        "back_bear" => "back-bear",
        "named" => "named at the inquest",
        "owned" => "owned up",
        _ => "attached",
    }
}

/// One of the village held in the lockup for the woodmote (NPC AI told to keep them there).
fn hold(world: &mut World, who: &str) {
    let Some(e) = crate::story::named(world, who) else {
        return;
    };
    let region = world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.places.first().map(|p| p.region.clone()))
        .unwrap_or_default();
    if let Some(cell) = crate::bounty::lockup(world, &region) {
        crate::quest_world::put_feet(world, e, cell.feet);
        if has_api(world, "npc.errand") {
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": e.to_bits(), "task": "go_to", "name": "chase.held",
                       "at": [cell.feet.x, cell.feet.y, cell.feet.z]}),
            );
        }
    }
}

/// Enough pledges found: on pledges until the woodmote.
fn pledged_check(world: &mut World, i: usize) {
    let a = world.resource::<Chase>().attachments[i].clone();
    if a.state == "pledges" && a.short() == 0 {
        let mut ch = world.resource_mut::<Chase>();
        ch.attachments[i].state = "on_pledges".into();
        ch.note(format!(
            "{} on pledges: {}",
            who_words(&a.who),
            a.pledges.join(", ")
        ));
    }
}

/// Why `who` won't stand pledge for the player ("" they will).
pub fn pledge_why(world: &mut World, who: &str) -> String {
    let Some(i) = world.resource::<Chase>().mine() else {
        return "none".into();
    };
    let a = world.resource::<Chase>().attachments[i].clone();
    let c = chase_of(world, &a.chase).unwrap_or_default();
    if a.pledges.iter().any(|p| p == who) {
        return "pledged".into();
    }
    if who == c.keeper || who == c.lord || c.verderers.iter().any(|v| v == who) {
        return "officer".into();
    }
    if !alive(world, who) {
        return "dead".into();
    }
    let k = world
        .resource::<Chase>()
        .kill(&a.kill)
        .map(|j| world.resource::<Chase>().kills[j].clone())
        .unwrap_or_default();
    if k.saw.iter().any(|s| s == who) {
        return "witness".into();
    }
    let knows = crate::story::named(world, who)
        .and_then(|e| crate::standing::regard_of(world, e))
        .is_some_and(|r| r.tier >= RegardTier::Known);
    // A stranger's host answers for them (stranger.rs): they'll stand pledge too.
    if !knows && crate::stranger::host_of_player(world) != who {
        return "stranger".into();
    }
    String::new()
}

/// `who` stands pledge for the player.
pub fn pledge(world: &mut World, who: &str) -> Result<usize, String> {
    let why = pledge_why(world, who);
    if !why.is_empty() {
        return Err(why);
    }
    let i = world.resource::<Chase>().mine().ok_or("none")?;
    {
        let mut ch = world.resource_mut::<Chase>();
        ch.attachments[i].pledges.push(who.to_string());
        ch.note(format!("{who} stands pledge for you"));
    }
    pledged_check(world, i);
    let a = world.resource::<Chase>().attachments[i].clone();
    set_fact(world, "chase_pledges", json!(a.short()));
    quest_event(
        world,
        "chase_pledge",
        who,
        json!({"who": who, "short": a.short()}),
    );
    Ok(a.pledges.len())
}

/// The player owns up to a kill (at the inquest or to the keeper).
pub fn own_up(world: &mut World) -> Result<String, String> {
    let k = world
        .resource::<Chase>()
        .kills
        .iter()
        .rev()
        .find(|k| {
            k.who == PLAYER && matches!(k.state.as_str(), "fresh" | "seeking" | "found" | "unknown")
        })
        .cloned()
        .ok_or("Nothing to own up to.")?;
    let c = chase_of(world, &k.chase).unwrap_or_default();
    if let Some(i) = world.resource::<Chase>().kill(&k.id) {
        world.resource_mut::<Chase>().kills[i].state = "named".into();
    }
    attach(world, &k.id, PLAYER, "owned", &c.keeper);
    Ok(k.id)
}

// ------------------------------------------------------------------------------ the woodmote

fn court_step(world: &mut World) {
    let now = game_hours(world);
    let real = real_now(world);
    let n = world.resource::<Chase>().attachments.len();
    for i in 0..n {
        let a = world.resource::<Chase>().attachments[i].clone();
        let Some(c) = chase_of(world, &a.chase) else {
            continue;
        };
        let at = court_at(world, &c);
        match a.state.as_str() {
            "pledges" | "on_pledges" | "held" if now >= a.court_h - SUMMON_H => {
                let called = court_called(world, &a, &c);
                if let Some(at) = at {
                    for w in &called {
                        errand(world, w, at, "chase.woodmote", 2.8);
                    }
                }
                let mut ch = world.resource_mut::<Chase>();
                ch.attachments[i].state = "summoned".into();
                ch.version += 1;
            }
            "summoned" if now >= a.court_h => {
                let mut ch = world.resource_mut::<Chase>();
                let aa = &mut ch.attachments[i];
                aa.state = "gathering".into();
                aa.started_h = now;
                aa.started_real = real;
                ch.version += 1;
            }
            "gathering" => {
                let called = court_called(world, &a, &c);
                let all = called
                    .iter()
                    .all(|w| !alive(world, w) || come(world, w, at, COME_M));
                let waited = now - a.started_h >= WAIT_H || real - a.started_real >= WAIT_S;
                if all || waited {
                    woodmote_sits(world, i, &c, at);
                }
            }
            "saying" if world.resource::<Chase>().queue.is_empty() => {
                for w in court_called(world, &a, &c) {
                    dismiss(world, &w);
                }
                world.resource_mut::<Chase>().attachments[i].state = "judged".into();
            }
            _ => {}
        }
    }
}

/// Who the woodmote calls: the lord, the verderers, the keeper, the witness, the one attached
/// (one of the village) and their pledges.
fn court_called(world: &mut World, a: &Attachment, c: &ChaseDef) -> Vec<String> {
    let mut called = vec![c.lord.clone(), c.keeper.clone()];
    called.extend(c.verderers.iter().cloned());
    if a.by != PLAYER {
        called.push(a.by.clone());
    }
    if a.who != PLAYER {
        called.push(a.who.clone());
        called.extend(a.pledges.iter().cloned());
    }
    let mut seen = std::collections::HashSet::new();
    called.retain(|w| !w.is_empty() && *w != PLAYER && seen.insert(w.clone()));
    called.retain(|w| alive(world, w));
    called
}

/// The woodmote heard: proved or not, the Charter's amercement, paid or held.
fn woodmote_sits(world: &mut World, i: usize, c: &ChaseDef, at: Option<DVec3>) {
    let a = world.resource::<Chase>().attachments[i].clone();
    let k = world
        .resource::<Chase>()
        .kill(&a.kill)
        .map(|j| world.resource::<Chase>().kills[j].clone())
        .unwrap_or_default();
    let came = if a.who == PLAYER {
        let p = player(world).and_then(|e| crate::quest_world::pos_of(world, e));
        matches!((p, at), (Some(p), Some(at)) if flat(p, at) <= AT_COURT_M)
            || (p.is_some() && at.is_none())
    } else {
        come(world, &a.who, at, COME_M * 2.0) || a.held
    };
    let witness_here = a.by != PLAYER && come(world, &a.by, at, COME_M * 2.0);
    let leave = a.who == PLAYER && k.state == "taken" && {
        let ch = world.resource::<Chase>();
        ch.leaves
            .iter()
            .any(|l| l.chase == c.id && l.used > 0 && l.beast.eq_ignore_ascii_case(&k.beast))
    };
    let proved = match a.how.as_str() {
        "bloody_hand" | "back_bear" | "owned" => true,
        _ => witness_here || a.by == PLAYER,
    };
    let beast = beast_of(c, &k.beast);
    let mut fine = beast.fine.max(1) << (a.offence.saturating_sub(1)).min(4);
    if k.fence {
        fine *= 2;
    }
    if !came {
        fine *= 2;
    }
    let verdict = if leave {
        "cleared"
    } else if !proved {
        "not_proved"
    } else {
        "amerced"
    };
    let mut says = vec![
        say(&c.lord, "WoodmoteOpens"),
        say(&c.keeper, "WoodmotePresents"),
    ];
    if witness_here {
        says.push(say(&a.by, "WoodmoteWitness"));
    }
    if a.who != PLAYER && came {
        says.push(say(&a.who, "WoodmoteAnswers"));
    }
    if !came {
        says.push(say(&c.lord, "WoodmoteAbsent"));
    }
    let mut paid = false;
    let mut held = false;
    match verdict {
        "cleared" => says.push(say(&c.lord, "WoodmoteLeave")),
        "not_proved" => says.push(say(&c.lord, "WoodmoteNotProved")),
        _ => {
            says.push(say(&c.lord, "WoodmoteCharter"));
            if k.fence {
                says.push(say(&c.lord, "WoodmoteFence"));
            }
            if a.who == PLAYER {
                if came {
                    paid = pay(world, fine, &c.lord).is_ok();
                    if !paid {
                        held = true;
                    }
                } else {
                    *world
                        .resource_mut::<Chase>()
                        .owed
                        .entry(PLAYER.into())
                        .or_default() += fine;
                }
            } else {
                // One of the village: their household pays a first fine; after that, held.
                paid = a.offence <= 1;
                held = !paid;
            }
            says.push(say(
                &c.lord,
                if held {
                    "WoodmoteHeld"
                } else if paid {
                    "WoodmotePaid"
                } else {
                    "WoodmoteOwed"
                },
            ));
        }
    }
    {
        let mut ch = world.resource_mut::<Chase>();
        let aa = &mut ch.attachments[i];
        aa.came = came;
        aa.verdict = if held { "held" } else { verdict }.into();
        aa.fine = if verdict == "amerced" { fine } else { 0 };
        aa.paid = paid;
        aa.state = "saying".into();
        ch.last_attach = a.id.clone();
        if verdict == "amerced" {
            *ch.offences.entry(a.who.clone()).or_default() += 1;
        }
        let w = who_words(&a.who);
        ch.note(match verdict {
            "cleared" => format!("the woodmote: {w} cleared by the lord's leave"),
            "not_proved" => format!("the woodmote: nothing proved against {w}"),
            _ => format!(
                "the woodmote: {w} amerced {fine} chits for {}{}",
                beast.words,
                if held { ", held" } else { "" }
            ),
        });
    }
    queue(world, says);
    let slugw = if a.who == PLAYER {
        "player".to_string()
    } else {
        slug(&a.who)
    };
    set_fact(
        world,
        &format!("chase_judged_{slugw}"),
        json!(if held { "held" } else { verdict }),
    );
    let owed = world
        .resource::<Chase>()
        .owed
        .get(PLAYER)
        .copied()
        .unwrap_or(0);
    set_fact(world, "chase_owed", json!(owed));
    if verdict == "amerced" {
        let holders = near(world, at.unwrap_or_default(), SAW_M, &[a.who.as_str()]);
        crate::rumour::court_word(
            world,
            format!("chase_{}", a.id),
            "poached",
            if a.who == PLAYER { PLAYER } else { &a.who },
            &beast.words,
            c.court.clone(),
            &holders,
        );
    }
    if held {
        if a.who == PLAYER {
            if has_api(world, "rpg.jail") {
                let _ = call_api(world, "rpg.jail", json!({"days": HELD_DAYS}));
            }
        } else {
            hold(world, &a.who);
        }
    } else if a.held && a.who != PLAYER {
        dismiss(world, &a.who);
    }
    quest_event(
        world,
        "chase_judged",
        &a.who,
        json!({"who": a.who, "verdict": if held { "held" } else { verdict }, "fine": fine}),
    );
}

/// The player pays what the woodmote amerced them in their absence.
pub fn pay_owed(world: &mut World) -> Result<u64, String> {
    let owed = world
        .resource::<Chase>()
        .owed
        .get(PLAYER)
        .copied()
        .unwrap_or(0);
    if owed == 0 {
        return Err("Nothing owed.".into());
    }
    let lord = chase_of(world, "").map(|c| c.lord).unwrap_or_default();
    pay(world, owed, &lord)?;
    world.resource_mut::<Chase>().owed.remove(PLAYER);
    set_fact(world, "chase_owed", json!(0));
    Ok(owed)
}

// --------------------------------------------------------------------------- the lord's leave

/// The lord gives the player leave to take `count` of `beast`.
pub fn give_leave(world: &mut World, chase: &str, beast: &str, count: u32) -> Result<(), String> {
    let c = chase_of(world, chase).ok_or("No chase.")?;
    {
        let mut ch = world.resource_mut::<Chase>();
        ch.leaves.retain(|l| !(l.chase == c.id && l.left == 0));
        ch.leaves.push(Leave {
            chase: c.id.clone(),
            beast: beast.to_string(),
            left: count.max(1),
            ..Default::default()
        });
        ch.note(format!(
            "the lord's leave to take {} {beast} in {}",
            count.max(1),
            c.name
        ));
    }
    set_fact(world, "chase_leave", json!(count.max(1)));
    quest_event(
        world,
        "chase_leave",
        &c.lord,
        json!({"beast": beast, "chase": c.name}),
    );
    Ok(())
}

/// The player tells the keeper of their leave.
pub fn tell_leave(world: &mut World) -> Result<(), String> {
    let mut ch = world.resource_mut::<Chase>();
    let l = ch
        .leaves
        .iter_mut()
        .rev()
        .find(|l| l.left > 0)
        .ok_or("No leave.")?;
    l.told = true;
    ch.note("the keeper told of the lord's leave".into());
    Ok(())
}

// ------------------------------------------------------------------------------ the poacher

fn poacher_step(world: &mut World) {
    let now = game_hours(world);
    let day = day_of(now);
    let quiet = world.resource::<Chase>().quiet;
    for c in defs(world).chases {
        for d in &c.poachers {
            let going = world
                .resource::<Chase>()
                .poaches
                .iter()
                .rposition(|p| p.who == d.who && p.day == day);
            match going {
                None => {
                    let every = i64::from(d.every.max(1));
                    let start = day as f64 * 24.0 + d.hour - POACH_BEFORE_H;
                    if quiet || day % every != 0 || now < start || now > start + POACH_BEFORE_H {
                        continue;
                    }
                    set_out(world, &c, d);
                }
                Some(i) => poach_go(world, &c, d, i),
            }
        }
    }
}

/// A poacher sets out for their stand.
pub fn set_out(world: &mut World, c: &ChaseDef, d: &PoacherDef) -> bool {
    if !alive(world, &d.who) {
        return false;
    }
    let Some(stand) = spot(world, &d.stand) else {
        return false;
    };
    let now = game_hours(world);
    errand(world, &d.who, stand, "chase.poach", 0.6);
    let mut ch = world.resource_mut::<Chase>();
    ch.poaches.push(Poach {
        who: d.who.clone(),
        chase: c.id.clone(),
        day: day_of(now),
        state: "going".into(),
        started_h: now,
        ..Default::default()
    });
    keep(&mut ch.poaches);
    ch.note(format!("{} goes out at dusk", d.who));
    true
}

fn poach_go(world: &mut World, c: &ChaseDef, d: &PoacherDef, i: usize) {
    let now = game_hours(world);
    let p = world.resource::<Chase>().poaches[i].clone();
    let stand = spot(world, &d.stand);
    let hangs = spot(world, &d.hangs);
    match p.state.as_str() {
        "going" => {
            let at_hour = p.day as f64 * 24.0 + d.hour;
            let there = come(world, &d.who, stand, 6.0);
            if !(there && now >= at_hour) && now < at_hour + WAIT_H {
                return;
            }
            take_beast(world, c, d, i);
        }
        "home" => {
            let there = come(world, &d.who, hangs, 3.0);
            if there || now - p.started_h > 3.0 {
                dismiss(world, &d.who);
                world.resource_mut::<Chase>().poaches[i].state = "done".into();
            }
        }
        _ => {}
    }
    trail_step(world, c, d);
}

/// The poacher takes a beast at the stand: a kill for the keeper to find, a blood trail to
/// where it hangs, home with it on their back.
pub fn take_beast(world: &mut World, c: &ChaseDef, d: &PoacherDef, i: usize) {
    let Some(stand) = spot(world, &d.stand) else {
        return;
    };
    let id = record_kill(world, c, &d.beast, &d.who, stand);
    if let Some(k) = world.resource::<Chase>().kill(&id) {
        world.resource_mut::<Chase>().kills[k].carried = true;
    }
    let seen = world.resource::<Chase>().kill(&id).is_some_and(|k| {
        world.resource::<Chase>().kills[k]
            .saw
            .iter()
            .any(|s| s == PLAYER)
    });
    if seen {
        queue(world, vec![say(&d.who, "PoachQuiet")]);
    }
    if let Some(hangs) = spot(world, &d.hangs) {
        if has_api(world, "rpg.lay_trail") {
            let _ = call_api(
                world,
                "rpg.lay_trail",
                json!({"species": d.beast, "from": [stand.x, stand.z],
                       "to": [hangs.x, hangs.z], "age_min": 5, "blood": true}),
            );
        }
        errand(world, &d.who, hangs, "chase.home", 0.5);
    }
    let now = game_hours(world);
    let mut ch = world.resource_mut::<Chase>();
    let p = &mut ch.poaches[i];
    p.state = "home".into();
    p.kill = id;
    p.started_h = now;
    ch.version += 1;
}

/// The player at the end of the blood trail: the meat hanging where it leads.
fn trail_step(world: &mut World, c: &ChaseDef, d: &PoacherDef) {
    let now = game_hours(world);
    let fresh =
        world.resource::<Chase>().kills.iter().any(|k| {
            k.who == d.who && k.chase == c.id && now - k.h <= TRAIL_H && k.state != "judged"
        });
    let known = world
        .resource::<Chase>()
        .known
        .get(&d.who)
        .is_some_and(|k| k.trail);
    if !fresh || known {
        return;
    }
    let Some(hangs) = spot(world, &d.hangs) else {
        return;
    };
    let near_it = player(world)
        .and_then(|e| crate::quest_world::pos_of(world, e))
        .is_some_and(|p| flat(p, hangs) <= TRAIL_M);
    if !near_it {
        return;
    }
    {
        let mut ch = world.resource_mut::<Chase>();
        ch.known.entry(d.who.clone()).or_default().trail = true;
        ch.note(format!("the blood trail ends where {} hangs meat", d.who));
    }
    queue(world, vec![say(PLAYER, "TrailEnds")]);
    set_fact(world, &format!("chase_trail_{}", slug(&d.who)), json!(true));
    quest_event(world, "chase_trail", &d.who, json!({"poacher": d.who}));
}

fn poacher_def(world: &World, who: &str) -> Option<(ChaseDef, PoacherDef)> {
    defs(world).chases.into_iter().find_map(|c| {
        c.poachers
            .iter()
            .find(|p| p.who == who)
            .cloned()
            .map(|p| (c.clone(), p))
    })
}

/// The player buys venison at the poacher's back door.
pub fn buy(world: &mut World, who: &str) -> Result<u64, String> {
    let (_, d) = poacher_def(world, who).ok_or("They sell no venison.")?;
    if d.sells == 0 {
        return Err("They sell no venison.".into());
    }
    pay(world, d.sells, who)?;
    if has_api(world, "rpg.give") {
        let _ = call_api(world, "rpg.give", json!({"item": "venison", "count": 1}));
    }
    {
        let mut ch = world.resource_mut::<Chase>();
        ch.known.entry(who.to_string()).or_default().bought += 1;
        ch.note(format!("venison bought at {who}'s back door"));
    }
    set_fact(world, &format!("chase_bought_{}", slug(who)), json!(true));
    quest_event(world, "chase_bought", who, json!({"poacher": who}));
    Ok(d.sells)
}

/// What the player can tell of a poacher: "saw", "trail", "bought" ("" nothing).
pub fn proof_of(world: &World, who: &str) -> String {
    world
        .get_resource::<Chase>()
        .and_then(|c| c.known.get(who))
        .map(|k| {
            if k.saw {
                "saw"
            } else if k.trail {
                "trail"
            } else if k.bought > 0 {
                "bought"
            } else {
                ""
            }
        })
        .unwrap_or_default()
        .to_string()
}

/// The player tells the keeper who is taking the lord's game, and how they know.
pub fn tell(world: &mut World, who: &str) -> Result<String, String> {
    let how = proof_of(world, who);
    if how.is_empty() {
        return Err("You've nothing to show for it.".into());
    }
    let (c, _) = poacher_def(world, who).ok_or("No poacher.")?;
    {
        let mut ch = world.resource_mut::<Chase>();
        ch.known.entry(who.to_string()).or_default().told = how.clone();
        ch.note(format!(
            "told {} that {who} takes the lord's game",
            c.keeper
        ));
    }
    set_fact(world, &format!("chase_told_{}", slug(who)), json!(how));
    quest_event(
        world,
        "chase_told",
        who,
        json!({"poacher": who, "how": how}),
    );
    // The keeper goes to find what was taken.
    go_round(world, &c);
    Ok(how)
}

// --------------------------------------------------------------------------- said over heads

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let c = world.resource::<Chase>();
        if c.queue.is_empty() || real < c.next_say {
            return;
        }
        c.queue[0].clone()
    };
    {
        let mut c = world.resource_mut::<Chase>();
        c.queue.remove(0);
        c.next_say = real + SAY_S;
        c.version += 1;
    }
    if next.owner.is_empty() || !has_api(world, "story.bark") {
        return;
    }
    let owner = if next.owner == PLAYER {
        player(world).map(|e| json!(e.to_bits()))
    } else {
        Some(json!(next.owner))
    };
    if let Some(owner) = owner {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": CHASE_FILE, "node": next.node, "owner": owner}),
        );
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Chase::default);
    if defs(world).is_empty() {
        return;
    }
    let real = real_now(world);
    let me = player(world);
    let fell: Vec<DVec3> = {
        let mut cursor = world.resource::<Chase>().died.clone();
        let v = world
            .get_resource::<Messages<Died>>()
            .map(|m| {
                cursor
                    .read(m)
                    .filter(|d| me.is_some() && d.killer == me)
                    .map(|d| d.point)
                    .collect()
            })
            .unwrap_or_default();
        world.resource_mut::<Chase>().died = cursor;
        v
    };
    if !fell.is_empty() {
        let mut ch = world.resource_mut::<Chase>();
        ch.fell.extend(fell.into_iter().map(|p| (p, real)));
        let n = ch.fell.len();
        if n > 8 {
            ch.fell.drain(..n - 8);
        }
    }
    let evs: Vec<StoryEvent> = {
        let mut cursor = world.resource::<Chase>().cursor.clone();
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Chase>().cursor = cursor;
        evs
    };
    for ev in &evs {
        match ev.kind.as_str() {
            "poached" => poached(world, ev),
            "take" => took(world, ev),
            _ => {}
        }
    }
    manner_step(world);
    round_step(world);
    poacher_step(world);
    inquest_step(world);
    inquest_done(world);
    court_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

fn attach_now(world: &World) -> Option<Attachment> {
    let c = world.get_resource::<Chase>()?;
    c.attachments
        .iter()
        .find(|a| a.id == c.last_attach)
        .or_else(|| c.attachments.last())
        .cloned()
}

fn inquest_now(world: &World) -> Option<Inquest> {
    let c = world.get_resource::<Chase>()?;
    c.inquests
        .iter()
        .rev()
        .find(|q| q.state != "done")
        .or_else(|| c.inquests.last())
        .cloned()
}

fn kill_of(world: &World, id: &str) -> Option<Kill> {
    let c = world.get_resource::<Chase>()?;
    c.kills.iter().find(|k| k.id == id).cloned()
}

/// `story_info("chase", owner, what)`. Of the player and the first chase: `chase_name`,
/// `lord`, `keeper`, `in_chase`, `fence`, `attached`, `how`, `pledges_need`, `pledges_have`,
/// `pledges_short`, `court_hour`, `offence`, `verdict`, `fine`, `owed`, `leave_left`,
/// `leave_told`, `inquest_on`, `inquest_hour`, `named`, `named_by`, `told`, `absent`,
/// `witness`, `beast` (the kill talked of), `kill_hour`, `poacher`, `saw_poacher`,
/// `trail_followed`, `bought_venison`, `told_poacher`, `can_tell`, `proof`, `poor`. Of the
/// speaker: `is_keeper`, `is_lord`, `pledge_why` ("" they will), `pledged`, `is_poacher`,
/// `sells_venison`, `saw_kill`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Chase::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let c = chase_of(world, "").unwrap_or_default();
    match what {
        "is_keeper" => json!(c.keeper == me),
        "is_lord" => json!(c.lord == me),
        "pledge_why" => json!(pledge_why(world, &me)),
        "pledged" => json!(world.resource::<Chase>().mine().is_some_and(|i| {
            world.resource::<Chase>().attachments[i]
                .pledges
                .contains(&me)
        })),
        "is_poacher" => json!(poacher_def(world, &me).is_some()),
        "sells_venison" => json!(poacher_def(world, &me).is_some_and(|(_, d)| d.sells > 0)),
        "saw_kill" => json!(
            world
                .resource::<Chase>()
                .kills
                .last()
                .is_some_and(|k| k.saw.contains(&me))
        ),
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let c = chase_of(world, "").unwrap_or_default();
    let mine = world
        .resource::<Chase>()
        .mine()
        .map(|i| world.resource::<Chase>().attachments[i].clone());
    let a = attach_now(world).unwrap_or_default();
    let q = inquest_now(world).unwrap_or_default();
    let talked = if !a.kill.is_empty() && what != "inquest_on" {
        a.kill.clone()
    } else {
        q.kill.clone()
    };
    let k = kill_of(world, &talked)
        .or_else(|| world.resource::<Chase>().kills.last().cloned())
        .unwrap_or_default();
    let poacher = c
        .poachers
        .first()
        .map(|p| p.who.clone())
        .unwrap_or_default();
    let known = world
        .resource::<Chase>()
        .known
        .get(&poacher)
        .cloned()
        .unwrap_or_default();
    let leave = world
        .resource::<Chase>()
        .leaves
        .iter()
        .rev()
        .find(|l| l.chase == c.id)
        .cloned()
        .unwrap_or_default();
    match what {
        "chase_name" => json!(c.name),
        "lord" => json!(c.lord),
        "keeper" => json!(c.keeper),
        "in_chase" => {
            let p = player(world).and_then(|e| crate::quest_world::pos_of(world, e));
            json!(p.is_some_and(|p| chase_at(world, p).is_some()))
        }
        "fence" => json!(fence_now(world, &c)),
        "attached" => json!(mine.is_some()),
        "how" => json!(manner_words(&mine.clone().unwrap_or(a.clone()).how)),
        "pledges_need" => json!(mine.as_ref().map_or(0, |a| a.need)),
        "pledges_have" => json!(mine.as_ref().map_or(0, |a| a.pledges.len())),
        "pledges_short" => json!(mine.as_ref().map_or(0, |a| a.short())),
        "court_hour" => json!(hour_words(hour_of(
            mine.as_ref().map_or(a.court_h, |m| m.court_h)
        ))),
        "offence" => json!(a.offence),
        "verdict" => json!(a.verdict),
        "fine" => json!(a.fine),
        "owed" => json!(
            world
                .resource::<Chase>()
                .owed
                .get(PLAYER)
                .copied()
                .unwrap_or(0)
        ),
        "accused" => json!(who_words(&a.who)),
        "leave_left" => json!(leave.left),
        "leave_told" => json!(leave.told),
        "inquest_on" => json!(!q.kill.is_empty() && q.state != "done"),
        "inquest_hour" => json!(hour_words(hour_of(q.due_h))),
        "named" => json!(who_words(&q.named)),
        "named_by" => json!(q.witnesses.first().cloned().unwrap_or_default()),
        "told" => json!(q.told),
        "absent" => json!(q.absent.join(" and ")),
        "absent_fine" => json!(c.absent_fine),
        "witness" => json!(a.by),
        "beast" => json!(beast_of(&c, &k.beast).words),
        "kill_hour" => json!(hour_words(hour_of(k.h))),
        "kill_who" => json!(who_words(&k.who)),
        "poacher" => json!(poacher),
        "saw_poacher" => json!(known.saw),
        "trail_followed" => json!(known.trail),
        "bought_venison" => json!(known.bought > 0),
        "told_poacher" => json!(!known.told.is_empty()),
        "can_tell" => json!(!proof_of(world, &poacher).is_empty() && known.told.is_empty()),
        "proof" => json!(proof_of(world, &poacher)),
        "poor" => json!(c.poor),
        "venison_price" => json!(c.poachers.first().map_or(0, |p| p.sells)),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(c) = world.get_resource::<Chase>() else {
        return json!({"kills": [], "inquests": [], "attachments": [], "leaves": [],
                      "notes": []});
    };
    json!({"kills": c.kills, "inquests": c.inquests, "attachments": c.attachments,
           "leaves": c.leaves, "offences": c.offences, "owed": c.owed, "poaches": c.poaches,
           "known": c.known, "notes": c.notes, "saying": !c.queue.is_empty()})
}

/// A save's chase put back (what isn't saved kept as it is).
pub fn restore(world: &mut World, saved: Chase) {
    let mut c = world.get_resource_or_insert_with(Chase::default);
    c.kills = saved.kills;
    c.inquests = saved.inquests;
    c.attachments = saved.attachments;
    c.leaves = saved.leaves;
    c.offences = saved.offences;
    c.owed = saved.owed;
    c.poaches = saved.poaches;
    c.known = saved.known;
    c.rounds = saved.rounds;
    c.notes = saved.notes;
    c.next_id = saved.next_id;
    c.last_attach = saved.last_attach;
    after_load(world);
}

pub fn after_load(world: &mut World) {
    if let Some(mut c) = world.get_resource_mut::<Chase>() {
        c.cursor = MessageCursor::default();
        c.died = MessageCursor::default();
        c.queue.clear();
        c.fell.clear();
        // What was being said when it was saved is heard again.
        for q in c.inquests.iter_mut().filter(|q| q.state == "saying") {
            q.state = "done".into();
        }
        for a in c.attachments.iter_mut().filter(|a| a.state == "saying") {
            a.state = "judged".into();
        }
    }
}

fn point(v: &Json) -> Option<DVec3> {
    let a: Vec<f64> = v.as_array()?.iter().filter_map(Json::as_f64).collect();
    (a.len() == 3).then(|| DVec3::new(a[0], a[1], a[2]))
}

pub fn register(app: &mut App) {
    app.init_resource::<Chase>();
    app.init_resource::<ChasePlaces>();
    app.register_api(
        "story.chase",
        "The reeve's chase: poaching, the keeper, the inquest and the woodmote. {act: \"kill\", \
         beast, at?, who?} a beast taken in the chase (as the RPG's poached; who: a poacher); \
         {act: \"take\", item} its meat or hide picked up (as the RPG's take); {act: \"round\"} \
         the keeper walks the chase now; {act: \"inquest\"} the found kill's inquest sits now \
         (those called come); {act: \"court\"} the woodmote sits now; {act: \"pledge\", who} \
         stands pledge for the player; {act: \"own_up\"}; {act: \"pay\"} what was amerced in \
         the player's absence; {act: \"leave\", beast, count} the lord's leave; {act: \
         \"tell_leave\"}; {act: \"poach\", who} a poacher sets out now; {act: \"buy\", who} \
         venison at the back door; {act: \"tell\", who} tells the keeper; {act: \"at\", ring?, \
         radius?, court?, spot?, id?} moves the chase's ring, the woodmote or a place (the \
         editor's); {act: \"quiet\", quiet} no rounds or poachers by themselves. Returns kills, \
         inquests, attachments, leaves, poaches, what the player knows and notes.",
        r#"{"act": "round"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Chase::default);
            let c = chase_of(world, &s("chase"));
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
            let out = match s("act").as_str() {
                "kill" => match &c {
                    Some(c) => {
                        let who = if s("who").is_empty() {
                            PLAYER.to_string()
                        } else {
                            s("who")
                        };
                        let at = args
                            .get("at")
                            .and_then(point)
                            .or_else(|| where_is(world, &who));
                        match at {
                            Some(at) => {
                                let id = record_kill(world, c, &s("beast"), &who, at);
                                json!({"ok": true, "kill": id})
                            }
                            None => json!({"ok": false, "why": "Nowhere."}),
                        }
                    }
                    None => json!({"ok": false, "why": "No chase."}),
                },
                "take" => {
                    let ev = StoryEvent {
                        kind: "take".into(),
                        actor: player(world),
                        item: format!("item.{}", s("item")),
                        ..Default::default()
                    };
                    took(world, &ev);
                    json!({"ok": true})
                }
                "round" => json!({"ok": c.is_some_and(|c| go_round(world, &c))}),
                "inquest" => {
                    let now = game_hours(world);
                    let mut ch = world.resource_mut::<Chase>();
                    if let Some(q) = ch.inquests.iter_mut().rev().find(|q| q.state == "set") {
                        q.due_h = now;
                    }
                    json!({"ok": true})
                }
                "court" => {
                    let now = game_hours(world);
                    let mut ch = world.resource_mut::<Chase>();
                    if let Some(a) = ch
                        .attachments
                        .iter_mut()
                        .rev()
                        .find(|a| matches!(a.state.as_str(), "pledges" | "on_pledges" | "held"))
                    {
                        a.court_h = now;
                    }
                    json!({"ok": true})
                }
                "pledge" => res(pledge(world, &s("who")).map(|n| json!({"pledges": n}))),
                "own_up" => res(own_up(world).map(|k| json!({"kill": k}))),
                "pay" => res(pay_owed(world).map(|n| json!({"paid": n}))),
                "leave" => res(give_leave(
                    world,
                    &s("chase"),
                    &s("beast"),
                    args["count"].as_u64().unwrap_or(1) as u32,
                )
                .map(|_| json!({}))),
                "tell_leave" => res(tell_leave(world).map(|_| json!({}))),
                "poach" => match poacher_def(world, &s("who")) {
                    Some((c, d)) => json!({"ok": set_out(world, &c, &d)}),
                    None => json!({"ok": false, "why": "No poacher."}),
                },
                "buy" => res(buy(world, &s("who")).map(|n| json!({"paid": n}))),
                "tell" => res(tell(world, &s("who")).map(|h| json!({"how": h}))),
                "at" => {
                    let id = c.map(|c| c.id).unwrap_or_default();
                    let mut cp = world.resource_mut::<ChasePlaces>();
                    if let Some(p) = args.get("ring").and_then(point) {
                        let r = args["radius"].as_f64().unwrap_or(20.0);
                        cp.ring.insert(id.clone(), (p, r));
                    }
                    if let Some(p) = args.get("court").and_then(point) {
                        cp.court.insert(id.clone(), p);
                    }
                    if let Some(p) = args.get("spot").and_then(point) {
                        cp.spots.insert(s("id"), p);
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    world.resource_mut::<Chase>().quiet = args["quiet"].as_bool().unwrap_or(true);
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
                other => return Err(format!("story.chase: no act \"{other}\"")),
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
