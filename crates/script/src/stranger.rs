//! Strangers (Round 59, research §64). Twelve of the RPG's thirteen origins come to the Valley
//! from somewhere else, and a medieval village knew what to do with a stranger: "twa night
//! gest, thrid night agenhine", two nights a guest, the third night one of the household. For
//! two nights a host owes nothing for what a guest does; from the third the house answers for
//! them, so a host may well say no. A stranger who sleeps a third night under one roof (the inn,
//! Halfbell's stable, the shrine, the keeper's lodge, someone's home) is answered for by that
//! house if it will have them, or they can ask a host outright once the host knows them. The
//! next noon the reeve receives them at the court with their host standing by, and they are of
//! the Valley. Until then the watch asks a stranger out after dark who answers for them, and a
//! crime the player is seen doing while a house answers for them shames the house: twice, and
//! the host turns them out.
//!
//! The places files' `strangers`: hosts (who, the place they keep, its kind), the origins born
//! here (`locals`), and where and by whom a stranger is received (`court`, `reeve`). The lines
//! are in `stranger.yarn` (STAND-IN). Facts: `stranger` 1 while the player is one,
//! `stranger_host` (the name), `stranger_received` 1, `stranger_nights` (under the roof they
//! slept under last). Save key "strangers".
//!
//! Also the RPG's letter (its keepsake, `letter_opened`, ask D of c52c06f): opened, the story's
//! quest A Letter from Home starts with what the letter says for the player's origin.

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::{RegardTier, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, has_api, name_of, place_at, place_holding, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, errand, hour_of, where_is};
use crate::quest_world::{StoryWorld, game_hours, player};

pub const STRANGER_FILE: &str = "dialogue/shared/stranger";
/// The hour a night is counted: where the player is then is where they slept.
pub const NIGHT_H: f64 = 2.0;
/// A night is counted until this hour of the morning (a sleep that jumps the clock past
/// [`NIGHT_H`] still counts when the player wakes).
pub const MORNING_H: f64 = 10.0;
/// The third night: the house answers for its guest.
pub const THIRD: u32 = 3;
/// A host tells the player what they decided when the player comes within this, from
/// [`TELL_FROM_H`] in the morning.
pub const TELL_M: f64 = 6.0;
pub const TELL_FROM_H: f64 = 6.0;
/// The reception: at the noon court, the player within this of the court.
pub const COURT_HOUR: f64 = 12.0;
pub const COURT_AFTER_H: f64 = 3.0;
pub const AT_COURT_M: f64 = 12.0;
/// The host is sent for this long before the court.
pub const SUMMON_H: f64 = 1.0;
/// Seconds between two lines said over heads.
pub const SAY_S: f64 = 2.6;
/// Faults (crimes seen while a house answers for the player) before the host turns them out.
pub const FAULTS_OUT: u32 = 2;
/// The RPG deed's weight for shaming a host's house (its records weigh a theft -4).
pub const SHAME_WEIGHT: f64 = -4.0;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A house that takes guests: its keeper, the place (a place id: any place inside it counts),
/// and what kind of roof it is (inn, stable, shrine, home; a lockup's keeper is listed with
/// kind "lockup": a night in the cell is under nobody's roof).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostDef {
    pub who: String,
    pub place: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StrangerDefs {
    pub hosts: Vec<HostDef>,
    /// Origins born in the Valley: never strangers.
    pub locals: Vec<String>,
    /// Where the reeve receives a stranger (a place id), and the reeve.
    pub court: String,
    pub reeve: String,
}

impl StrangerDefs {
    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty() && self.court.is_empty()
    }

    pub fn extend(&mut self, o: StrangerDefs) {
        self.hosts.extend(o.hosts);
        self.locals.extend(o.locals);
        if !o.court.is_empty() {
            self.court = o.court;
        }
        if !o.reeve.is_empty() {
            self.reeve = o.reeve;
        }
    }

    pub fn host(&self, who: &str) -> Option<&HostDef> {
        self.hosts.iter().find(|h| h.who == who)
    }
}

fn defs(world: &World) -> StrangerDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.strangers.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------ the state

/// Nights under one roof in a row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Nights {
    pub host: String,
    pub n: u32,
    /// The game day the last of them was counted.
    pub day: i64,
}

/// A host who said no, and why.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Refusal {
    pub who: String,
    pub why: String,
    pub h: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Strangers {
    /// Whether the origin was read (a new game's origin comes as a fact).
    pub decided: bool,
    pub stranger: bool,
    pub origin: String,
    /// Game hours the player came (nights before it don't count).
    pub since_h: f64,
    pub nights: Nights,
    /// Every night counted, by roof (who keeps it).
    pub slept: Vec<(String, u32)>,
    /// Who answers for the player, how ("third_night", "asked", "offered") and since when.
    pub host: String,
    pub how: String,
    pub host_h: f64,
    /// What a host has to tell the player when next they meet: a node of stranger.yarn.
    pub tell: String,
    pub tell_who: String,
    /// The reception: due (game hours), and done.
    pub court_h: f64,
    pub summoned: bool,
    pub received: bool,
    pub received_h: f64,
    pub refused: Vec<Refusal>,
    pub faults: u32,
    pub turned_out: Vec<String>,
    pub letter: String,
    /// A stranger's work for their keep (the tiler mending Halfbell's gate): begun (game
    /// hours; 0 none) and for whom.
    pub work_h: f64,
    pub work_for: String,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    /// The reception's lines being said.
    #[serde(skip)]
    pub saying: bool,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    /// No nights counted by themselves (the editor's shots count them through the API).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Strangers {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// Whether the player is still a stranger who nobody answers for.
    pub fn unanswered(&self) -> bool {
        self.stranger && !self.received && self.host.is_empty()
    }
}

/// Who answers for the player now, a stranger not yet received ("" nobody): their host may
/// stand pledge or answer the watch for them though they barely know them.
pub fn host_of_player(world: &World) -> String {
    world
        .get_resource::<Strangers>()
        .filter(|s| s.stranger && !s.received)
        .map(|s| s.host.clone())
        .unwrap_or_default()
}

// ----------------------------------------------------------------------------- the helpers

fn fact(world: &World, name: &str) -> Option<Json> {
    world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.values.get(name).cloned())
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
    let mut s = world.resource_mut::<Strangers>();
    s.queue
        .extend(says.into_iter().filter(|s| !s.owner.is_empty()));
    s.next_say = s.next_say.max(real);
    s.version += 1;
}

fn say(owner: &str, node: &str) -> Say {
    Say {
        owner: owner.to_string(),
        node: node.to_string(),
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

/// The door of the cell the player is in, unlocked and opened (a lockup's keeper letting a
/// stranger go): the smallest place holding them, or one it is in, with a door.
fn let_out_here(world: &mut World) -> bool {
    let Some(at) = player(world).and_then(|e| crate::quest_world::pos_of(world, e)) else {
        return false;
    };
    let mut id = place_holding(world, at);
    while !id.is_empty() {
        let door = world
            .get_resource::<StoryWorld>()
            .and_then(|w| w.place(&id).map(|p| p.door.clone()))
            .unwrap_or_default();
        if !door.is_empty() {
            return has_api(world, "game.door")
                && call_api(
                    world,
                    "game.door",
                    json!({"name": door, "open": true, "locked": false}),
                )
                .is_ok();
        }
        id = id
            .rsplit_once('.')
            .map(|(a, _)| a.to_string())
            .unwrap_or_default();
    }
    false
}

/// The house the player is in now: the host whose place holds them.
fn roof_here(world: &mut World, d: &StrangerDefs) -> Option<HostDef> {
    let at = player(world).and_then(|e| crate::quest_world::pos_of(world, e))?;
    let here = place_holding(world, at);
    if here.is_empty() {
        return None;
    }
    d.hosts
        .iter()
        .filter(|h| here == h.place || here.starts_with(&format!("{}.", h.place)))
        .max_by_key(|h| h.place.len())
        .cloned()
}

fn regard(world: &mut World, who: &str) -> Option<RegardTier> {
    crate::story::named(world, who)
        .and_then(|e| crate::standing::regard_of(world, e))
        .map(|r| r.tier)
}

/// Why `who` won't answer for the player ("" if they will). `asked`: asked outright, before a
/// third night under their roof (they must know the player first).
pub fn host_why(world: &mut World, who: &str, asked: bool) -> String {
    let s = world.resource::<Strangers>().clone();
    if !s.stranger || s.received {
        return "not_stranger".into();
    }
    if s.host == who {
        return "hosting".into();
    }
    if !s.host.is_empty() {
        return "hosted".into();
    }
    if !alive(world, who) {
        return "dead".into();
    }
    if s.turned_out.iter().any(|t| t == who) {
        return "turned_out".into();
    }
    if s.refused.iter().any(|r| r.who == who) {
        return "refused".into();
    }
    if crate::case::grudges_of(world, who)
        .iter()
        .any(|g| g.against == PLAYER || g.against == "player")
    {
        return "grudge".into();
    }
    let tier = regard(world, who).unwrap_or_default();
    if tier < RegardTier::Unknown {
        return "distrust".into();
    }
    if asked && tier < RegardTier::Known {
        return "stranger".into();
    }
    String::new()
}

/// `who` answers for the player from now (`how`: third_night, asked, offered).
fn answer(world: &mut World, who: &str, how: &str) {
    let now = game_hours(world);
    let due = next_at(now, COURT_HOUR, COURT_AFTER_H);
    {
        let mut s = world.resource_mut::<Strangers>();
        s.host = who.to_string();
        s.how = how.to_string();
        s.host_h = now;
        s.court_h = due;
        s.summoned = false;
        s.note(format!(
            "{who} answers for you ({}); the court receives you at noon",
            match how {
                "third_night" => "a third night under their roof",
                "asked" => "asked",
                _ => "offered",
            }
        ));
    }
    set_fact(world, "stranger_host", json!(who));
    quest_event(
        world,
        "stranger_hosted",
        who,
        json!({"host": who, "how": how}),
    );
}

// ---------------------------------------------------------------------------- the arrival

/// The origin read once the RPG has told it: every origin but the Valley's own is a stranger.
fn decide(world: &mut World) {
    if world.resource::<Strangers>().decided {
        return;
    }
    let Some(origin) = fact(world, "origin")
        .and_then(|v| v.as_str().map(str::to_string))
        .filter(|o| !o.is_empty())
    else {
        return;
    };
    let d = defs(world);
    let stranger = !d.locals.contains(&origin);
    arrive(world, &origin, stranger);
}

fn arrive(world: &mut World, origin: &str, stranger: bool) {
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Strangers>();
        s.decided = true;
        s.stranger = stranger;
        s.origin = origin.to_string();
        s.since_h = now;
        if stranger {
            s.note("you came to the Valley a stranger: nobody here answers for you".into());
        }
    }
    set_fact(world, "stranger", json!(if stranger { 1 } else { 0 }));
}

// ------------------------------------------------------------------------------- the nights

fn night_step(world: &mut World) {
    let s = world.resource::<Strangers>().clone();
    if !s.stranger || s.received || s.quiet {
        return;
    }
    let now = game_hours(world);
    let day = day_of(now);
    let h = hour_of(now);
    if s.nights.day >= day || !(NIGHT_H..MORNING_H).contains(&h) {
        return;
    }
    // A night only counts once the player was here before it.
    if s.since_h > day as f64 * 24.0 + NIGHT_H {
        return;
    }
    let d = defs(world);
    // A night in the lockup is under nobody's roof.
    let roof = roof_here(world, &d).filter(|r| r.kind != "lockup");
    count_night(world, roof.as_ref().map(|r| r.who.as_str()), day);
}

/// A night counted: under `who`'s roof, or out (None).
pub fn count_night(world: &mut World, who: Option<&str>, day: i64) {
    let n = {
        let mut s = world.resource_mut::<Strangers>();
        let prev = s.nights.clone();
        s.nights = match who {
            Some(w) if prev.host == w && prev.day == day - 1 => Nights {
                host: w.to_string(),
                n: prev.n + 1,
                day,
            },
            Some(w) => Nights {
                host: w.to_string(),
                n: 1,
                day,
            },
            None => Nights {
                host: String::new(),
                n: 0,
                day,
            },
        };
        if let Some(w) = who {
            match s.slept.iter_mut().find(|(h, _)| h == w) {
                Some((_, n)) => *n += 1,
                None => s.slept.push((w.to_string(), 1)),
            }
        }
        let line = match who {
            Some(w) => format!("night {} under {w}'s roof", s.nights.n),
            None => "a night with no roof".into(),
        };
        s.note(line);
        s.nights.n
    };
    set_fact(world, "stranger_nights", json!(n));
    let Some(who) = who else {
        return;
    };
    if n == THIRD {
        third_night(world, who);
    }
}

/// The third night: the house answers for its guest, or says it won't.
fn third_night(world: &mut World, who: &str) {
    if !world.resource::<Strangers>().host.is_empty() {
        return;
    }
    let why = host_why(world, who, false);
    let now = game_hours(world);
    if why.is_empty() {
        answer(world, who, "third_night");
        let mut s = world.resource_mut::<Strangers>();
        s.tell = "HostAnswers".into();
        s.tell_who = who.to_string();
    } else if !matches!(why.as_str(), "not_stranger" | "hosting" | "hosted" | "dead") {
        let mut s = world.resource_mut::<Strangers>();
        s.refused.push(Refusal {
            who: who.to_string(),
            why: why.clone(),
            h: now,
        });
        s.nights.n = 0;
        s.tell = "HostRefuses".into();
        s.tell_who = who.to_string();
        s.note(format!("{who} won't answer for you ({why})"));
    }
}

/// A host's word when the player next comes near them in the morning or after.
fn tell_step(world: &mut World) {
    let s = world.resource::<Strangers>().clone();
    if s.tell.is_empty() || s.saying || !s.queue.is_empty() {
        return;
    }
    let now = game_hours(world);
    if hour_of(now) < TELL_FROM_H && day_of(now) == s.nights.day {
        return;
    }
    let (Some(at), Some(me)) = (
        where_is(world, &s.tell_who),
        player(world).and_then(|e| crate::quest_world::pos_of(world, e)),
    ) else {
        return;
    };
    if at.distance(me) > TELL_M {
        return;
    }
    {
        let mut st = world.resource_mut::<Strangers>();
        st.tell.clear();
    }
    queue(world, vec![say(&s.tell_who, &s.tell)]);
}

// ---------------------------------------------------------------------------- the reception

fn court_place(world: &mut World, d: &StrangerDefs) -> Option<DVec3> {
    let id = if d.court.is_empty() {
        "village.cross"
    } else {
        d.court.as_str()
    };
    world
        .get_resource::<StrangerPlaces>()
        .and_then(|p| p.court)
        .or_else(|| place_at(world, id))
}

fn court_step(world: &mut World) {
    let s = world.resource::<Strangers>().clone();
    if s.host.is_empty() || s.received || s.saying {
        return;
    }
    let now = game_hours(world);
    let d = defs(world);
    let Some(at) = court_place(world, &d) else {
        return;
    };
    if !s.summoned && now >= s.court_h - SUMMON_H {
        errand(world, &s.host, at, "stranger_court", 2.0);
        world.resource_mut::<Strangers>().summoned = true;
    }
    if now < s.court_h {
        return;
    }
    let me = player(world).and_then(|e| crate::quest_world::pos_of(world, e));
    if me.is_none_or(|p| p.distance(at) > AT_COURT_M) {
        // Not come: the next noon.
        if now >= s.court_h + 1.0 {
            let next = next_at(now, COURT_HOUR, COURT_AFTER_H);
            dismiss(world, &s.host);
            let mut st = world.resource_mut::<Strangers>();
            st.court_h = next;
            st.summoned = false;
            st.note("you weren't at the court; it receives you the next noon".into());
        }
        return;
    }
    receive(world);
}

/// The reeve receives the player into the Valley, the host standing by.
pub fn receive(world: &mut World) {
    let s = world.resource::<Strangers>().clone();
    let d = defs(world);
    let reeve = if d.reeve.is_empty() {
        "Aldous Penn".to_string()
    } else {
        d.reeve.clone()
    };
    let now = game_hours(world);
    {
        let mut st = world.resource_mut::<Strangers>();
        st.received = true;
        st.received_h = now;
        st.saying = true;
        st.note(format!(
            "received at the court by {reeve}, {} answering for you",
            s.host
        ));
    }
    set_fact(world, "stranger", json!(0));
    set_fact(world, "stranger_received", json!(1));
    let mut says = vec![say(&reeve, "ReceiveOpens"), say(&s.host, "ReceiveHost")];
    if alive(world, &reeve) {
        says.push(say(&reeve, "Received"));
    }
    queue(world, says);
    quest_event(
        world,
        "stranger_received",
        &s.host,
        json!({"host": s.host, "reeve": reeve}),
    );
    let court = if d.court.is_empty() {
        "village.cross".to_string()
    } else {
        d.court.clone()
    };
    crate::rumour::court_word(
        world,
        "stranger_received".into(),
        "received",
        PLAYER,
        &s.host,
        court,
        &[s.host.clone(), reeve],
    );
}

// --------------------------------------------------------------------------------- faults

/// A crime the player was seen doing: the house that answers for them is shamed.
fn fault(world: &mut World, crime: &str) {
    let s = world.resource::<Strangers>().clone();
    if s.host.is_empty() {
        return;
    }
    let n = s.faults + 1;
    {
        let mut st = world.resource_mut::<Strangers>();
        st.faults = n;
        st.note(format!(
            "{}'s house shamed: you were seen at {crime}",
            s.host
        ));
    }
    // The host thinks less of the player for it (the RPG's opinion of them).
    if has_api(world, "rpg.deed") {
        let _ = call_api(
            world,
            "rpg.deed",
            json!({"kind": "shamed_house", "weight": SHAME_WEIGHT, "to": s.host, "known_by": 1,
                   "text": format!("Shamed {}'s house, that answered for you", s.host)}),
        );
    }
    quest_event(
        world,
        "stranger_fault",
        &s.host,
        json!({"host": s.host, "crime": crime, "faults": n}),
    );
    if n >= FAULTS_OUT {
        let host = s.host.clone();
        {
            let mut st = world.resource_mut::<Strangers>();
            st.turned_out.push(host.clone());
            st.host.clear();
            st.how.clear();
            st.faults = 0;
            st.nights = Nights::default();
            st.tell = "TurnedOut".into();
            st.tell_who = host.clone();
            if st.received {
                // Received, then turned out: a stranger again till another house answers.
                st.received = false;
            }
            st.note(format!("{host} turns you out: nobody answers for you"));
        }
        dismiss(world, &host);
        crate::rumour::court_word(
            world,
            format!("turned_out_{}", crate::fair::slug(&host)),
            "turned_out",
            PLAYER,
            &host,
            defs(world)
                .host(&host)
                .map(|h| h.place.clone())
                .unwrap_or_default(),
            std::slice::from_ref(&host),
        );
        set_fact(world, "stranger_host", json!(""));
        set_fact(world, "stranger", json!(1));
        set_fact(world, "stranger_received", json!(0));
        quest_event(world, "stranger_turned_out", &host, json!({"host": host}));
    }
}

// --------------------------------------------------------------------------- the letter home

/// What the letter each origin carries says, and who wrote it (STAND-IN, after the RPG's
/// origins' `tie`): the story's quest log reads them.
pub const LETTERS: [(&str, &str, &str); 12] = [
    (
        "raft_runner",
        "Sef Orlo, the bridge clerk",
        "They came asking for you at the bridges, two of them, with the parcel's mark on their sleeves. Don't come back across.",
    ),
    (
        "lapsed_porter",
        "Brannoc Hale, at the Registry",
        "Your number is struck and I can't unstrike it. But I kept your page. If you ever need to be somebody again, it's in the third drawer.",
    ),
    (
        "pit_sweeper",
        "Mother Kell",
        "The sweepers miss you. The fighters don't. Eat, and don't fight anyone you haven't watched first.",
    ),
    (
        "hostel_child",
        "Sister Aldis of the third hostel",
        "Whichever road you took, the kitchens are still open. Come home when you're hungry; nobody here will ask where you've been.",
    ),
    (
        "washed_out_recruit",
        "Sergeant Ivo Brand",
        "Unfit, the paper says. I wrote it. The rope you fell from was frayed; I found it after. The Companies won't take it back, but I wanted you to know.",
    ),
    (
        "warren_gleaner",
        "Pell, the steward",
        "The harvest came back in the deep warrens after you went. The Ledger wants gleaners again. I put your name first.",
    ),
    (
        "rookery_groom",
        "Wren Kasso, the rookery master",
        "The young brinewing you raised won't take feed from anyone else. The gate won't open for you, but I'll keep the bird at the outer perch.",
    ),
    (
        "quarry_hauler",
        "Master Orrin of the hushstone quarry",
        "The mages want you back. Without you standing by, their accidents go off. Name your price.",
    ),
    (
        "pattern_tiler",
        "Ama Tesk, who tiled beside you",
        "The Pattern Office promoted the tile you set crooked. They think it's a new pattern. Everyone's copying it.",
    ),
    (
        "colony_keepers_hand",
        "Keeper Ralo",
        "They took the colony and they're counting the nest-metal. Sell what you carried before they come asking whose it was, and don't write back.",
    ),
    (
        "lamplighter",
        "Old Tam, who taught you the pole",
        "The Eaves asked after you. I said you'd gone south. Light your lamps somewhere they don't climb.",
    ),
    (
        "dismissed_servant",
        "Lady Orvane's steward",
        "The ring was found in the guest's own glove. The Lady won't own the mistake, but I will. There's a place here if you come back.",
    ),
];

/// How long a stranger's work for their keep takes (game hours).
pub const WORK_H: f64 = 1.0;

/// The chits the caravan master asks to carry an answer home.
pub const LETTER_CHITS: u64 = 2;
/// Who carries it: Halfbell's caravan master, whose caravans go south to the Chartered Road
/// (Kit Fenn, the Road's courier, is dead by then).
pub const COURIER: &str = "Imke Dunmore";

/// The RPG's letter opened: the story's A Letter from Home starts, its log filled with the
/// origin's home.
fn letter(world: &mut World, from: &str) {
    let origin = world.resource::<Strangers>().origin.clone();
    let origin = if origin.is_empty() {
        fact(world, "origin")
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    } else {
        origin
    };
    {
        let mut s = world.resource_mut::<Strangers>();
        if !s.letter.is_empty() {
            return;
        }
        s.letter = from.to_string();
        s.note(format!("the letter from {from} opened"));
    }
    set_fact(world, "letter_from", json!(from));
    let (writer, says) = LETTERS
        .iter()
        .find(|(o, ..)| *o == origin)
        .map(|(_, w, s)| (w.to_string(), s.to_string()))
        .unwrap_or_else(|| {
            (
                "someone at home".to_string(),
                "Only a few lines, smudged by the road: you're missed.".to_string(),
            )
        });
    quest_event(
        world,
        "letter_home",
        PLAYER,
        json!({"home": from, "origin": origin, "writer": writer, "says": says}),
    );
}

// ------------------------------------------------------------------------ asked after

/// How far from where they ask the askers find folk to ask.
pub const ASKED_M: f64 = 40.0;

/// Strangers come asking after the player (Round 60: the raft runner's pursuers at the jetty,
/// a day behind them): the house that answers for them lies for them; else the first of the
/// folk about who doesn't know them (regard below Known) or bears them a grudge tells. Who
/// told and who lied ("" none), and the lines said over heads.
pub fn ask_after(world: &mut World, askers: &[String], at: Option<DVec3>) -> (String, String) {
    let host = world.resource::<Strangers>().host.clone();
    let asker = askers.first().cloned().unwrap_or_default();
    let mut says = vec![say(&asker, "AskedAfter")];
    let (told, lied) = if !host.is_empty() && alive(world, &host) {
        (String::new(), host.clone())
    } else {
        let at = at.or_else(|| player(world).and_then(|e| crate::quest_world::pos_of(world, e)));
        let mut but: Vec<&str> = askers.iter().map(String::as_str).collect();
        but.push(PLAYER);
        let folk = at.map_or_else(Vec::new, |at| crate::fair::near(world, at, ASKED_M, &but));
        let mut told = String::new();
        for who in folk {
            let spite = crate::case::grudges_of(world, &who)
                .iter()
                .any(|g| g.against == PLAYER || g.against == "player");
            if spite || regard(world, &who).unwrap_or_default() < RegardTier::Known {
                told = who;
                break;
            }
        }
        (told, String::new())
    };
    let how = if !lied.is_empty() {
        says.push(say(&lied, "HostLies"));
        "lied"
    } else if !told.is_empty() {
        says.push(say(&told, "TellsThem"));
        "told"
    } else {
        says.push(say(&asker, "NobodyTells"));
        "nobody"
    };
    queue(world, says);
    let by = if lied.is_empty() { &told } else { &lied };
    world.resource_mut::<Strangers>().note(match how {
        "lied" => format!("{lied} lied for you to the ones asking after you"),
        "told" => format!("{told} told the ones asking after you where you were"),
        _ => "nobody told the ones asking after you anything".into(),
    });
    set_fact(world, "asked_after", json!(how));
    set_fact(world, "asked_after_by", json!(by));
    quest_event(world, "asked_after", by, json!({"how": how, "by": by}));
    (told, lied)
}

// ------------------------------------------------------------------------------- the lines

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<Strangers>();
        if s.queue.is_empty() {
            if s.saying && real >= s.next_say {
                drop_saying(world);
            }
            return;
        }
        if real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Strangers>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if !has_api(world, "story.bark") {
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
            json!({"path": STRANGER_FILE, "node": next.node, "owner": owner}),
        );
    }
}

/// The reception said: the host back to their day.
fn drop_saying(world: &mut World) {
    let host = {
        let mut s = world.resource_mut::<Strangers>();
        s.saying = false;
        s.version += 1;
        s.host.clone()
    };
    if !host.is_empty() {
        dismiss(world, &host);
    }
}

// ----------------------------------------------------------------------------------- step

/// Points the editor's shots put in (its yard is not the Valley's).
#[derive(Resource, Clone, Debug, Default)]
pub struct StrangerPlaces {
    pub court: Option<DVec3>,
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Strangers::default);
    let evs: Vec<StoryEvent> = {
        let mut cursor = world.resource::<Strangers>().cursor.clone();
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Strangers>().cursor = cursor;
        evs
    };
    let me = player(world);
    for ev in &evs {
        match ev.kind.as_str() {
            "letter_opened" => letter(world, &ev.place),
            // Answering a blow is no fault of theirs (wounds.rs).
            "witnessed" | "hue"
                if ev.item == "assault" && crate::wounds::answering(world).is_some() => {}
            "witnessed" | "hue" if me.is_some() && ev.actor == me => {
                let crime = if ev.item.is_empty() {
                    "trespass"
                } else {
                    ev.item.as_str()
                };
                fault(world, crime);
            }
            _ => {}
        }
    }
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    decide(world);
    night_step(world);
    tell_step(world);
    court_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Strangers::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    match what {
        "host_why" => json!(host_why(world, &me, true)),
        "is_host" => json!(world.resource::<Strangers>().host == me),
        "keeps_roof" => json!(defs(world).host(&me).is_some()),
        "roof_kind" => json!(
            defs(world)
                .host(&me)
                .map(|h| h.kind.clone())
                .unwrap_or_default()
        ),
        "nights_here" => {
            let s = world.resource::<Strangers>();
            json!(if s.nights.host == me { s.nights.n } else { 0 })
        }
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let s = world.resource::<Strangers>().clone();
    match what {
        "stranger" => json!(s.stranger && !s.received),
        "stranger_host" => json!(s.host),
        // How the host came to answer: third_night, asked, offered.
        "stranger_how" => json!(s.how),
        "stranger_received" => json!(s.received),
        "stranger_nights" => json!(s.nights.n),
        "stranger_roof" => json!(s.nights.host),
        "stranger_faults" => json!(s.faults),
        "unanswered" => json!(s.unanswered()),
        "received_when" => json!(crate::case::hour_words(hour_of(s.received_h))),
        "letter_from" => json!(s.letter),
        // The work for their keep begun and an hour of it done.
        "working" => json!(s.work_h > 0.0),
        "work_done" => json!(s.work_h > 0.0 && game_hours(world) >= s.work_h + WORK_H),
        // Game hours since the player came (0 before the origin is known).
        "arrived_hours" => json!(if s.decided {
            (game_hours(world) - s.since_h).max(0.0)
        } else {
            0.0
        }),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Strangers>() else {
        return json!({"stranger": false, "notes": []});
    };
    json!({"stranger": s.stranger, "origin": s.origin, "nights": s.nights, "slept": s.slept,
           "host": s.host, "how": s.how, "court_h": s.court_h, "received": s.received,
           "refused": s.refused, "faults": s.faults, "turned_out": s.turned_out,
           "letter": s.letter, "notes": s.notes, "saying": s.saying || !s.queue.is_empty()})
}

/// A save's strangers put back.
pub fn restore(world: &mut World, saved: Strangers) {
    let mut s = world.get_resource_or_insert_with(Strangers::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
    after_load(world);
}

pub fn after_load(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<Strangers>() {
        s.cursor = MessageCursor::default();
        s.queue.clear();
        s.saying = false;
    }
}

fn point(v: &Json) -> Option<DVec3> {
    let a: Vec<f64> = v.as_array()?.iter().filter_map(Json::as_f64).collect();
    (a.len() == 3).then(|| DVec3::new(a[0], a[1], a[2]))
}

pub fn register(app: &mut App) {
    app.init_resource::<Strangers>();
    app.init_resource::<StrangerPlaces>();
    app.register_api(
        "story.stranger",
        "Strangers: two nights a guest, the third night of the household. {act: \"arrive\", \
         origin?, stranger?} the player comes now (as the origin fact does); {act: \"night\", \
         who?} a night counted under who's roof (none: slept out); {act: \"ask\", who} asks who \
         to answer for the player; {act: \"offer\", who} who offers to (a quest's); {act: \
         \"court\"} the reception is due now; {act: \"fault\", crime?} a crime seen while \
         answered for; {act: \"letter\", from} the RPG's letter opened; {act: \"ask_after\", askers, \
         place | at} strangers ask after the player (the host lies, else one who doesn't know \
         them tells); {act: \"at\", court} the editor's court; {act: \"quiet\", quiet} no nights counted by themselves. Returns \
         the player's nights, host, reception and notes.",
        r#"{"act": "ask", "who": "Wenna Kell"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Strangers::default);
            let out = match s("act").as_str() {
                "arrive" => {
                    let origin = s("origin");
                    let stranger = args
                        .get("stranger")
                        .and_then(Json::as_bool)
                        .unwrap_or_else(|| !defs(world).locals.contains(&origin));
                    arrive(world, &origin, stranger);
                    json!({"ok": true})
                }
                "night" => {
                    let now = game_hours(world);
                    let day = day_of(now).max(world.resource::<Strangers>().nights.day + 1);
                    let who = s("who");
                    count_night(world, (!who.is_empty()).then_some(who.as_str()), day);
                    json!({"ok": true})
                }
                "ask" | "offer" => {
                    let who = s("who");
                    let why = host_why(world, &who, s("act") == "ask");
                    if why.is_empty() {
                        {
                            let mut st = world.resource_mut::<Strangers>();
                            if st.work_for == who {
                                st.work_h = 0.0;
                            }
                        }
                        // A lockup's keeper who answers for them lets them out too.
                        if defs(world).host(&who).is_some_and(|h| h.kind == "lockup") {
                            let_out_here(world);
                        }
                        answer(
                            world,
                            &who,
                            if s("act") == "ask" {
                                "asked"
                            } else {
                                "offered"
                            },
                        );
                        json!({"ok": true})
                    } else {
                        json!({"ok": false, "why": why})
                    }
                }
                "court" => {
                    let now = game_hours(world);
                    let mut st = world.resource_mut::<Strangers>();
                    if !st.host.is_empty() && !st.received {
                        st.court_h = now;
                        st.summoned = false;
                    }
                    json!({"ok": true})
                }
                "fault" => {
                    let crime = s("crime");
                    fault(world, if crime.is_empty() { "trespass" } else { &crime });
                    json!({"ok": true})
                }
                "letter" => {
                    letter(world, &s("from"));
                    json!({"ok": true})
                }
                "ask_after" => {
                    let askers: Vec<String> = match args.get("askers") {
                        Some(Json::Array(a)) => a
                            .iter()
                            .filter_map(Json::as_str)
                            .map(str::to_string)
                            .collect(),
                        Some(Json::String(one)) => vec![one.clone()],
                        _ => Vec::new(),
                    };
                    let at = args
                        .get("at")
                        .and_then(point)
                        .or_else(|| place_at(world, &s("place")));
                    let (told, lied) = ask_after(world, &askers, at);
                    json!({"ok": true, "told": told, "lied": lied})
                }
                "bring" => {
                    // A quest's: someone walks to a place (and stays till `dismiss`).
                    let who = s("who");
                    match place_at(world, &s("place")) {
                        Some(at) => {
                            errand(world, &who, at, "stranger_bring", 1.0);
                            json!({"ok": true})
                        }
                        None => json!({"ok": false, "why": "No such place."}),
                    }
                }
                "dismiss" => {
                    dismiss(world, &s("who"));
                    json!({"ok": true})
                }
                "unsay" => {
                    // A word about the player put right by the one who started it.
                    crate::rumour::unsay(world, &s("word"), &s("by"));
                    if !s("fact").is_empty() {
                        set_fact(world, &s("fact"), json!(true));
                    }
                    json!({"ok": true})
                }
                "feed" => {
                    for item in ["bread", "cheese_wedge"] {
                        if has_api(world, "rpg.give") {
                            let _ = call_api(world, "rpg.give", json!({"item": item, "count": 1}));
                        }
                    }
                    json!({"ok": true})
                }
                "letter_send" => match crate::fair::pay(world, LETTER_CHITS, COURIER) {
                    Ok(()) => {
                        set_fact(world, "letter_sent", json!(true));
                        world
                            .resource_mut::<Strangers>()
                            .note("an answer sent home with the caravan".into());
                        quest_event(world, "letter_sent", COURIER, json!({}));
                        json!({"ok": true})
                    }
                    Err(why) => json!({"ok": false, "why": why}),
                },
                "work" => {
                    // Work for their keep begun, for the speaker (`who`).
                    let now = game_hours(world);
                    let who = s("who");
                    {
                        let mut st = world.resource_mut::<Strangers>();
                        st.work_h = now;
                        st.work_for = who.clone();
                        st.note(format!("working for {who}"));
                    }
                    let_out_here(world);
                    json!({"ok": true})
                }
                "sent_on" => {
                    // Put out on the road: let out of the cell, nobody answering.
                    let_out_here(world);
                    set_fact(world, "stranger_sent_on", json!(true));
                    let who = s("who");
                    world
                        .resource_mut::<Strangers>()
                        .note(format!("{who} put you out on the road"));
                    json!({"ok": true})
                }
                "let_out" => {
                    // A cell's door unlocked and opened (a lockup's keeper letting a stranger
                    // go on their way).
                    let door = world
                        .get_resource::<StoryWorld>()
                        .and_then(|w| w.place(&s("place")).map(|p| p.door.clone()))
                        .unwrap_or_default();
                    let ok = !door.is_empty()
                        && has_api(world, "game.door")
                        && call_api(
                            world,
                            "game.door",
                            json!({"name": door, "open": true, "locked": false}),
                        )
                        .is_ok();
                    world
                        .resource_mut::<Strangers>()
                        .note(format!("let out of {}", s("place")));
                    json!({"ok": ok})
                }
                "at" => {
                    if let Some(p) = args.get("court").and_then(point) {
                        world.resource_mut::<StrangerPlaces>().court = Some(p);
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Strangers>().quiet = q;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_noon_is_three_hours_on_at_least() {
        assert_eq!(next_at(8.0, COURT_HOUR, COURT_AFTER_H), 12.0);
        assert_eq!(next_at(10.0, COURT_HOUR, COURT_AFTER_H), 36.0);
    }
}
