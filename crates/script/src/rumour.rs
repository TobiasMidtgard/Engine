//! Word gets round (Round 53, research §58): what people say of a deed, passed from one to the
//! next and changed on the way. NPC AI's villagers already pass on a crime they saw a hue and
//! cry for, exactly, in their talks (`engine_npc::word`: who did it and what, and how to treat
//! them); the story keeps the *telling*: what each person says, and from whom they had it.
//!
//! * **A word** starts with those who saw a deed (or whoever puts it about): a theft NPC AI's
//!   villagers know of (its `word` story words), a bout won or fought foul, someone held or
//!   punished for a case, a disguise seen through, or a quest's own (`story.rumour {act:
//!   "start"}`). Each holder keeps their own version ([`Heard`]).
//! * **Passing it on.** Every quarter hour of game time ([`TICK_H`]) each holder may tell one
//!   person they meet: anyone within [`TELL_M`] (talking in the lane), their household at home
//!   in the morning and evening, and now and then anyone of their village by day ([`P_ABOUT`]),
//!   the worst and newest news first. Telling one who knew it already dulls the teller's
//!   interest (Maki and Thompson's stifling); interest also fades by half a day
//!   ([`HALF_LIFE_H`]), and a word nobody cares to tell any more is dead.
//! * **Changing on the way** (Allport and Postman's serial reproduction): each telling may
//!   *level* it ([`P_LEVEL`]: the when goes first, then the where, then all but the core, the
//!   word's own `levels`), *sharpen* it ([`P_SHARP`]: its number grows to the next round one,
//!   its `hard` words grow worse), and a hearer who has a grudge *assimilates* it: told that
//!   someone did it, they know who.
//! * **Kin** of the one it is about don't believe it, and say so: a set-right version, which
//!   spreads more slowly ([`P_RIGHT`]) to those who hold the word. The player can set people
//!   right too (word.yarn's `#hearsay` check), or pass on what they heard.
//! * **"Who told you that?"** Each version knows who told it; asked, the player walks the word
//!   back to its source.
//! * **Common fame** (Lateran IV, canon 8: an inquest on report that comes "not once or twice"
//!   and "from prudent and upright persons", not from the spiteful): when [`FAME_N`] people of
//!   good report say the same of someone (no grudge against them, not set right, and not
//!   through a teller shown to be spiteful) it is common fame. A crime by common fame: the
//!   player is charged as for a crime seen; anyone else is held for the reeve's court by
//!   [`crate::case`] until nobody of good report says it. Showing the reeve that it came from
//!   spite (`<<rumour_expose>>`, once the player has traced it to a teller with a grudge) takes
//!   every version that came through them off the count.
//!
//! Facts: `rumour_<id>` (going, dead), `rumour_<id>_fame` (whom it is common fame of now, ""
//! none), `rumour_<id>_source` (whom the player traced it to), `rumour_<id>_exposed`,
//! `rumour_<id>_heard` (how many hold it). Story words: `fame` (actor the one it is about,
//! item the word's kind, amount its goodness -2..2). Saved under "rumours".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

use crate::case::{flat, has_api, name_of, people, set_fact, tell};
use crate::quest_world::{game_hours, player, pos_of};

/// Talk of what's going round: the gossip's barks, "Heard anything?", the reeve.
pub const WORD_FILE: &str = "dialogue/shared/word";
/// A word is passed on every this many game hours (a quarter hour).
pub const TICK_H: f64 = 0.25;
/// Those this near (meters) talk to each other.
pub const TELL_M: f64 = 6.0;
/// A telling this near the player (meters) is overheard: said over the teller's head.
pub const OVERHEAR_M: f64 = 12.0;
/// The chance a holder tells someone near this quarter hour...
pub const P_TELL: f64 = 0.55;
/// ...one of their household, at home in the morning or evening...
pub const P_HOME: f64 = 0.45;
/// ...anyone of their village by day (the well, the lane, the market).
pub const P_ABOUT: f64 = 0.04;
/// The chance a telling drops a level of detail, and sharpens what is left (more readily when
/// something was dropped: Allport's sharpening is levelling's other face).
pub const P_LEVEL: f64 = 0.45;
pub const P_SHARP: f64 = 0.3;
pub const P_SHARP_LEVELLED: f64 = 0.55;
/// A set-right version is passed on this much less readily than the word (the truth is dull).
pub const P_RIGHT: f64 = 0.45;
/// A teller who finds the hearer knew keeps this much of their interest (a spiteful one more).
pub const STIFLE: f64 = 0.6;
pub const STIFLE_SPITE: f64 = 0.85;
/// Interest halves in this many game hours; a word nobody holds above [`DEAD_INTEREST`] is dead.
pub const HALF_LIFE_H: f64 = 18.0;
pub const DEAD_INTEREST: f64 = 0.12;
/// Good reports that make a word common fame (a word may ask for more or fewer).
pub const FAME_N: usize = 5;
/// Quarter hours caught up at once after a wait (two days); older ones pass unspoken.
pub const CATCH_UP: usize = 192;
/// Notes kept, and tellings kept for the editor.
pub const KEEP: usize = 24;
/// The player, as a holder or the one a word is about.
pub const PLAYER: &str = crate::case::PLAYER;
/// Heard in the talk going round, from nobody in particular (NPC AI's villagers passed it).
pub const TALK: &str = "talk";
/// The player, as townsfolk say it ("you" doesn't fit their verbs).
pub const OUTLANDER: &str = "the outlander";
/// Round numbers a sharpened count grows to.
const ROUND: [f64; 24] = [
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0,
    100.0, 150.0, 200.0, 300.0, 500.0, 1000.0, 2000.0,
];

/// One person's version of a word.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Heard {
    pub who: String,
    /// Who told them ("" they saw it, or started it; [`TALK`] the talk going round).
    pub via: String,
    /// When they heard it (game hours).
    pub at_h: f64,
    /// Whom they say it of ("" someone).
    pub subject: String,
    /// How much detail is gone (an index into the word's levels), and how much worse it grew.
    pub level: usize,
    pub sharp: usize,
    /// Its number as they tell it.
    pub amount: f64,
    /// Why they'd say it of whom they say it of ("" no grudge): a spiteful report.
    pub spite: String,
    /// How keen they are to tell it (1 new, fading).
    pub interest: f64,
    /// Whom they told, in order.
    pub told: Vec<String>,
    /// They know it isn't so (kin, the player's word, or another set right), and from whom.
    pub right: bool,
    pub right_by: String,
    /// The player asked them who told them.
    pub asked: bool,
    /// The player overheard it said (only the player's own versions).
    pub overheard: bool,
}

/// A word going round.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rumour {
    pub id: String,
    pub title: String,
    /// What it is of ("theft", "bout_won", "lie", ...), and how good or ill (-2..2).
    pub kind: String,
    pub good: i32,
    /// Whom it is truly about ("" nobody knows; [`PLAYER`] the player).
    pub about: String,
    /// Its tellings, most detail first (each a verb phrase after the one it is said of):
    /// `{amount}`, `{hard}`, `{victim}`, `{what}`, `{where}`, `{when}`, `{crime}`, `{by}`.
    pub levels: Vec<String>,
    /// Words that grow worse with each sharpening (`{hard}`).
    pub hard: Vec<String>,
    pub amount: f64,
    /// The crime it charges, for common fame ("" none), what of, and whose.
    pub crime: String,
    pub what: String,
    pub victim: String,
    /// Where and when it was done (or said to be), and on whose word it was held ("{by}").
    pub place: String,
    pub place_name: String,
    pub region: String,
    pub when_h: f64,
    pub by: String,
    /// Nothing of it happened: put about.
    pub lie: bool,
    /// Who started it ("" those who saw it).
    pub started: String,
    pub fame_n: usize,
    pub heard: Vec<Heard>,
    /// Spiteful tellers the reeve has been shown.
    pub exposed: Vec<String>,
    /// Whom it is common fame of now ("" nobody), since when, and whom it ever was.
    pub fame: String,
    pub fame_h: f64,
    pub was_fame: Vec<String>,
    /// Nobody tells it any more.
    pub dead: bool,
    pub dead_h: f64,
    /// Whom the player traced it back to (a holder who had it from nobody).
    pub source_found: String,
}

impl Rumour {
    pub fn holder(&self, who: &str) -> Option<&Heard> {
        self.heard.iter().find(|h| h.who == who)
    }

    fn holder_mut(&mut self, who: &str) -> Option<&mut Heard> {
        self.heard.iter_mut().find(|h| h.who == who)
    }

    /// From `who` back to where they had it: [who, their teller, theirs, ...] (stops at the
    /// source, the talk, or a loop).
    pub fn chain(&self, who: &str) -> Vec<String> {
        let mut out = vec![who.to_string()];
        let mut at = who.to_string();
        while let Some(h) = self.holder(&at) {
            if h.via.is_empty() || h.via == TALK || out.contains(&h.via) {
                break;
            }
            out.push(h.via.clone());
            at = h.via.clone();
        }
        out
    }

    /// How many tellings from the source `who` heard it after (0 the source).
    pub fn hops(&self, who: &str) -> usize {
        self.chain(who).len().saturating_sub(1)
            + usize::from(self.holder(who).is_some_and(|h| h.via == TALK))
    }

    /// Does `h` count as good report before the reeve (Lateran IV canon 8)? They say it of
    /// someone, believe it, bear them no grudge, and didn't have it through a teller shown to
    /// be spiteful. The player's word is not report.
    pub fn good_report(&self, h: &Heard) -> bool {
        h.who != PLAYER
            && !h.subject.is_empty()
            && !h.right
            && h.spite.is_empty()
            && !self.chain(&h.who).iter().any(|c| self.exposed.contains(c))
    }

    /// How many of good report say it of `subject`.
    pub fn reports(&self, subject: &str) -> usize {
        self.heard
            .iter()
            .filter(|h| h.subject == subject && self.good_report(h))
            .count()
    }

    /// The one most say it of, with how many of good report do ("" nobody).
    pub fn most_said(&self) -> (String, usize) {
        let mut best = (String::new(), 0);
        for h in &self.heard {
            if h.subject.is_empty() {
                continue;
            }
            let n = self.reports(&h.subject);
            if n > best.1 {
                best = (h.subject.clone(), n);
            }
        }
        best
    }

    pub fn needed(&self) -> usize {
        if self.fame_n == 0 {
            FAME_N
        } else {
            self.fame_n
        }
    }

    /// Those who hold it, the player left out.
    pub fn holders(&self) -> usize {
        self.heard.iter().filter(|h| h.who != PLAYER).count()
    }

    /// The tellers the player knows passed it on (the asked said who told them; a source
    /// asked owned to it) and who have a grudge against whom they say it of.
    pub fn spiteful_traced(&self) -> Vec<String> {
        let mut known: Vec<String> = Vec::new();
        for h in self.heard.iter().filter(|h| h.asked) {
            let teller = if h.via.is_empty() {
                h.who.clone()
            } else {
                h.via.clone()
            };
            if teller != TALK && !known.contains(&teller) {
                known.push(teller);
            }
        }
        known
            .into_iter()
            .filter(|t| self.holder(t).is_some_and(|h| !h.spite.is_empty()))
            .filter(|t| !self.exposed.contains(t))
            .collect()
    }
}

/// A telling, for the editor and the overheard bark.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Told {
    pub word: String,
    pub teller: String,
    pub hearer: String,
    pub text: String,
    pub at_h: f64,
    /// Levelled, sharpened, put on someone (assimilated), or a setting right.
    pub levelled: bool,
    pub sharpened: bool,
    pub assimilated: bool,
    pub right: bool,
}

/// The words going round, as the story keeps them.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rumours {
    pub rumours: Vec<Rumour>,
    /// Households given at run time (NPC AI's residents' homes count first).
    pub homes: BTreeMap<String, String>,
    pub notes: Vec<String>,
    /// The newest tellings, newest first.
    pub told: Vec<Told>,
    /// The next quarter hour to pass words on at (game hours; 0 not started).
    pub next_h: f64,
    #[serde(skip)]
    cursor: MessageCursor<StoryEvent>,
    /// The word a talk is about: (speaker, word id, real seconds when asked).
    #[serde(skip)]
    talk: Option<(String, String, f64)>,
    /// What each teller said aloud last (the `Gossip` bark's words).
    #[serde(skip)]
    gossip: BTreeMap<String, String>,
    #[serde(skip)]
    pub version: u64,
}

impl Rumours {
    fn note(&mut self, s: String) {
        self.notes.insert(0, s);
        self.notes.truncate(KEEP);
        self.version += 1;
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.rumours.iter().rposition(|r| r.id == id)
    }

    /// The word `who` would tell the player now: one about the player first, then the worst,
    /// then the newest; none they know isn't so.
    pub fn top_for(&self, who: &str) -> Option<usize> {
        let mut best: Option<(usize, (u8, i32, f64))> = None;
        for (i, r) in self.rumours.iter().enumerate() {
            if r.dead {
                continue;
            }
            let Some(h) = r.holder(who) else { continue };
            if h.right || h.subject == who {
                continue;
            }
            let key = (u8::from(h.subject == PLAYER), -r.good, h.at_h);
            if best.as_ref().is_none_or(|b| {
                (key.0, key.1)
                    .cmp(&(b.1.0, b.1.1))
                    .then(key.2.total_cmp(&b.1.2))
                    .is_gt()
            }) {
                best = Some((i, key));
            }
        }
        best.map(|b| b.0)
    }
}

// ------------------------------------------------------------------------------- the telling

/// A seeded draw in 0..1, the same for the same parts (tests and replays see the same town).
pub fn roll(parts: &[&str], n: u64) -> f64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in p.bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let mut z = (h ^ n).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// A count grown in the telling: half as much again, up to the next round number.
pub fn sharpened(n: f64) -> f64 {
    let want = (n * 1.5).max(n + 1.0);
    ROUND
        .iter()
        .copied()
        .find(|r| *r >= want)
        .unwrap_or((want / 1000.0).ceil() * 1000.0)
}

/// A count as said: "three", "fifteen", "200".
pub fn count_words(n: f64) -> String {
    const SMALL: [&str; 21] = [
        "no",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    let r = n.round();
    if (0.0..=20.0).contains(&r) {
        SMALL[r as usize].to_string()
    } else if r == 30.0 {
        "thirty".into()
    } else if r == 40.0 {
        "forty".into()
    } else if r == 50.0 {
        "fifty".into()
    } else if r == 100.0 {
        "a hundred".into()
    } else {
        format!("{r}")
    }
}

/// When, as said `now` (game hours): "yesterday, about half past six in the evening".
pub fn when_words(when_h: f64, now: f64) -> String {
    let days = (now / 24.0).floor() - (when_h / 24.0).floor();
    let day = match days as i64 {
        i64::MIN..=0 => "today".to_string(),
        1 => "yesterday".to_string(),
        n => format!("{} days ago", count_words(n as f64)),
    };
    format!("{day}, about {}", crate::case::hour_words(when_h))
}

/// Whom a version is said of, as townsfolk say it.
pub fn subject_words(subject: &str) -> String {
    match subject {
        "" => "someone".to_string(),
        PLAYER => OUTLANDER.to_string(),
        s => s.to_string(),
    }
}

/// What `h` says (its level, sharpened): "sold five pots of tin washed with copper ..." (no
/// subject).
pub fn phrase(r: &Rumour, h: &Heard, now: f64) -> String {
    let Some(last) = r.levels.len().checked_sub(1) else {
        return r.kind.replace('_', " ");
    };
    let mut s = r.levels[h.level.min(last)].clone();
    let hard = if r.hard.is_empty() {
        String::new()
    } else {
        r.hard[h.sharp.min(r.hard.len() - 1)].clone()
    };
    let victim = match r.victim.as_str() {
        PLAYER => OUTLANDER.to_string(),
        v => v.to_string(),
    };
    let place = if r.place_name.is_empty() {
        r.place.clone()
    } else {
        r.place_name.clone()
    };
    for (k, v) in [
        ("{amount}", count_words(h.amount)),
        ("{hard}", hard),
        ("{victim}", victim),
        ("{what}", r.what.clone()),
        ("{where}", place),
        ("{when}", when_words(r.when_h, now)),
        ("{crime}", crate::case::crime_words(&r.crime)),
        ("{by}", r.by.clone()),
    ] {
        s = s.replace(k, &v);
    }
    s
}

/// `s` with its first letter a capital (a telling at the start of a line).
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// What `h` says, whole: "Corwen sold five pots of tin ...".
pub fn telling(r: &Rumour, h: &Heard, now: f64) -> String {
    format!("{} {}", subject_words(&h.subject), phrase(r, h, now))
}

// ------------------------------------------------------------------------------- the people

#[derive(Clone, Debug)]
struct Folk {
    name: String,
    at: Option<DVec3>,
    home: String,
    village: String,
}

fn folk(world: &mut World) -> Vec<Folk> {
    let homes = world
        .get_resource::<Rumours>()
        .map(|r| r.homes.clone())
        .unwrap_or_default();
    let all = people(world);
    all.into_iter()
        .map(|(e, name)| {
            let home = homes
                .get(&name)
                .cloned()
                .unwrap_or_else(|| crate::case::home_of(world, e));
            let village = home.split('.').next().unwrap_or_default().to_string();
            Folk {
                at: pos_of(world, e),
                name,
                home,
                village,
            }
        })
        .collect()
}

/// Every grudge the story knows: the places files' and those given at run time.
fn all_grudges(world: &World) -> Vec<crate::case::Grudge> {
    let mut g: Vec<crate::case::Grudge> = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .map(|w| w.grudges.clone())
        .unwrap_or_default();
    if let Some(c) = world.get_resource::<crate::case::Cases>() {
        g.extend(c.grudges.iter().cloned());
    }
    g
}

fn grudge(grudges: &[crate::case::Grudge], who: &str, against: &str) -> String {
    grudges
        .iter()
        .find(|g| g.who == who && g.against == against && !against.is_empty())
        .map(|g| g.why.clone())
        .unwrap_or_default()
}

/// Of one household (kin don't believe it of their own).
fn kin(folk: &[Folk], a: &str, b: &str) -> bool {
    let home = |n: &str| {
        folk.iter()
            .find(|f| f.name == n)
            .map(|f| f.home.clone())
            .unwrap_or_default()
    };
    let h = home(a);
    !h.is_empty() && a != b && h == home(b)
}

// ------------------------------------------------------------------------------- starting one

/// A word to start: everything but its holders.
#[derive(Clone, Debug, Default)]
pub struct Start {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub good: i32,
    pub about: String,
    pub levels: Vec<String>,
    pub hard: Vec<String>,
    pub amount: f64,
    pub crime: String,
    pub what: String,
    pub victim: String,
    pub place: String,
    pub when_h: f64,
    pub by: String,
    pub lie: bool,
    pub started: String,
    pub fame_n: usize,
}

/// A word starts with `holders` (who saw it, or put it about; none told). Adds holders to a
/// word of that id already going.
pub fn start(world: &mut World, s: Start, holders: &[String]) -> usize {
    let now = game_hours(world);
    let grudges = all_grudges(world);
    let place_name = crate::case::place_name(world, &s.place);
    let region = if s.place.is_empty() {
        String::new()
    } else {
        crate::bounty::region_of(world, &s.place, None)
    };
    world.get_resource_or_insert_with(Rumours::default);
    let mut rs = world.resource_mut::<Rumours>();
    let i = match rs.by_id(&s.id).filter(|&i| !rs.rumours[i].dead) {
        Some(i) => i,
        None => {
            rs.rumours.push(Rumour {
                id: s.id.clone(),
                title: s.title.clone(),
                kind: s.kind.clone(),
                good: s.good,
                about: s.about.clone(),
                levels: s.levels.clone(),
                hard: s.hard.clone(),
                amount: s.amount,
                crime: s.crime.clone(),
                what: s.what.clone(),
                victim: s.victim.clone(),
                place: s.place.clone(),
                place_name,
                region,
                when_h: if s.when_h > 0.0 { s.when_h } else { now },
                by: s.by.clone(),
                lie: s.lie,
                started: s.started.clone(),
                fame_n: s.fame_n,
                ..Default::default()
            });
            let title = if s.title.is_empty() {
                s.id.clone()
            } else {
                s.title.clone()
            };
            rs.note(format!("word goes round: {title}"));
            rs.rumours.len() - 1
        }
    };
    for who in holders {
        if who.is_empty() || rs.rumours[i].holder(who).is_some() {
            continue;
        }
        let r = &rs.rumours[i];
        let subject = r.about.clone();
        let spite = grudge(&grudges, who, &subject);
        let amount = r.amount;
        rs.rumours[i].heard.push(Heard {
            who: who.clone(),
            at_h: now,
            subject,
            amount,
            spite,
            interest: 1.0,
            ..Default::default()
        });
    }
    rs.version += 1;
    let (id, n) = (rs.rumours[i].id.clone(), rs.rumours[i].holders());
    set_fact(world, &format!("rumour_{id}"), json!("going"));
    set_fact(world, &format!("rumour_{id}_heard"), json!(n));
    i
}

fn start_json(world: &mut World, args: &Json) -> Result<Json, String> {
    let s = |k: &str| {
        args.get(k)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let list = |k: &str| -> Vec<String> {
        match args.get(k) {
            Some(Json::Array(a)) => a
                .iter()
                .filter_map(Json::as_str)
                .map(str::to_string)
                .collect(),
            Some(Json::String(s)) if !s.is_empty() => vec![s.clone()],
            _ => Vec::new(),
        }
    };
    let id = s("id");
    if id.is_empty() {
        return Err("story.rumour start: give the word an \"id\"".into());
    }
    let levels = list("levels");
    if levels.is_empty() {
        return Err(format!(
            "story.rumour start {id}: give its \"levels\", most detail first"
        ));
    }
    // Grudges it comes with (as story.case's): kept with the cases', for both.
    if let Some(Json::Array(gs)) = args.get("grudges") {
        let gs: Vec<crate::case::Grudge> = gs
            .iter()
            .filter_map(|g| serde_json::from_value(g.clone()).ok())
            .collect();
        let mut cs = world.get_resource_or_insert_with(crate::case::Cases::default);
        for g in gs {
            if !cs
                .grudges
                .iter()
                .any(|x| x.who == g.who && x.against == g.against)
            {
                cs.grudges.push(g);
            }
        }
    }
    // A quest's stage hands places in as points; a word wants the place.
    let (place, _) = crate::case::place_or_point(world, args.get("place"));
    let by = s("by");
    let mut holders = list("holders");
    if !by.is_empty() && !holders.contains(&by) {
        holders.insert(0, by.clone());
    }
    let start_ = Start {
        id: id.clone(),
        title: s("title"),
        kind: if s("kind").is_empty() {
            if args["lie"].as_bool() == Some(true) {
                "lie".into()
            } else {
                "news".into()
            }
        } else {
            s("kind")
        },
        good: args["good"].as_i64().unwrap_or(-1) as i32,
        about: s("about"),
        levels,
        hard: list("hard"),
        amount: args["amount"].as_f64().unwrap_or(0.0),
        crime: s("crime"),
        what: s("what"),
        victim: s("victim"),
        place,
        when_h: args["hour"]
            .as_f64()
            .map(|h| {
                let now = game_hours(world);
                let mut t = (now / 24.0).floor() * 24.0 + h;
                if t > now {
                    t -= 24.0;
                }
                t
            })
            .unwrap_or(0.0),
        by: s("named_by"),
        lie: args["lie"].as_bool().unwrap_or(false),
        started: by,
        fame_n: args["fame_n"].as_u64().unwrap_or(0) as usize,
    };
    let i = start(world, start_, &holders);
    Ok(json!(world.resource::<Rumours>().rumours[i]))
}

// --------------------------------------------------------------------- words from the world

/// A word's tellings for a kind of deed (STAND-IN wording, most detail first).
fn template(kind: &str) -> (i32, Vec<&'static str>, Vec<&'static str>) {
    match kind {
        // Market day (Round 56): a hard bargain, and what the market court found.
        "haggled" => (
            0,
            vec![
                "beat {victim} down {amount} chits for the {what}, {when}",
                "beat {victim} down {amount} chits",
                "{hard}",
            ],
            vec![
                "drives a hard bargain",
                "drives a hard bargain, and enjoys it",
                "would haggle the crust off a loaf",
            ],
        ),
        "short_weight" => (
            -1,
            vec![
                "sold short weight, and the market court found it so, {when}",
                "sold short weight",
                "{hard}",
            ],
            vec![
                "gives short weight",
                "gives short weight, and always has",
                "would sell you air and call it bread",
            ],
        ),
        // The lodge (Round 57): false work found and burnt, and a shop searched clean.
        "false_work" => (
            -1,
            vec![
                "had {what} found false by the searchers and burnt at the cross, {when}",
                "makes false work",
                "{hard}",
            ],
            vec![
                "makes false work",
                "makes false work and sells it for good",
                "would sell you a blade of butter",
            ],
        ),
        "searched_clean" => (
            1,
            vec![
                "was searched by the lodge and every piece was good, {when}",
                "was searched and found honest",
                "{hard}",
            ],
            vec![
                "makes honest work",
                "makes honest work, whatever was said",
                "makes the best work in the valley",
            ],
        ),
        // Strangers (Round 59): received at the reeve's court with a host answering for them,
        // or turned out by the house that did.
        "received" => (
            1,
            vec![
                "was received at the reeve's court, {what} answering for them, {when}",
                "is one of the Valley's now",
                "{hard}",
            ],
            vec![
                "came from away and stayed",
                "came from away, and {what}'s house answers for them",
                "is as good as born here",
            ],
        ),
        "turned_out" => (
            -1,
            vec![
                "was turned out by {what}, whose house answered for them, {when}",
                "was turned out of the house that took them in",
                "{hard}",
            ],
            vec![
                "is a stranger nobody answers for",
                "shamed the house that took them in",
                "would rob the roof off a shrine",
            ],
        ),
        // The toll book (Round 60): what the player sold through it turned out stolen, or
        // what they sold the fence came back to them along the book.
        "kiddle" => (
            -1,
            vec![
                "staked {what}, and the reeve had it pulled out, {when}",
                "staked a kiddle across the common water",
                "{hard}",
            ],
            vec![
                "fishes the river out for everyone",
                "takes every fish that comes down the river",
                "would stake the whole river if the reeve let them",
            ],
        ),
        // Bones at the inns' tables (Round 62): a cheat's dice tried false and the cheat
        // sentenced at the reeve's court; the friendly one who brought strangers to them.
        "false_dice" => (
            -1,
            vec![
                "played strangers with {what}, and stood in the pillory with the dice round their neck, {when}",
                "plays with false dice",
                "{hard}",
            ],
            vec![
                "plays with false dice",
                "has a die that comes up one whenever they want it",
                "would cheat their own mother at the bones",
            ],
        ),
        "taker_up" => (
            -1,
            vec![
                "brought strangers to {what}'s crooked table, and the reeve named them for it, {when}",
                "brings strangers to a crooked table",
                "{hard}",
            ],
            vec![
                "is too friendly to strangers by half",
                "brings strangers to a crooked game",
                "would sell a stranger the shirt off their own back",
            ],
        ),
        // The healer's hands and the beast in the lanes (Round 63): a witness of the beast,
        // the player named the beast, someone who woke bitten, a cure taken on trust unpaid.
        "beast_seen" => (
            0,
            vec![
                "saw a beast in the lanes near {where}, on all fours and then up on two, {when}",
                "saw the beast in the lanes",
                "{hard}",
            ],
            vec![
                "saw a beast in the lanes, big as a pony",
                "saw the beast, eyes like coals",
                "saw the beast tear a door off its pins",
            ],
        ),
        "werebeast" => (
            -2,
            vec![
                "was seen to turn into the beast near {where}, {when}",
                "is the beast in the lanes",
                "{hard}",
            ],
            vec![
                "turns into something at the full moon",
                "is a werebeast, and the reeve knows it",
                "would eat your children in their beds",
            ],
        ),
        "night_marks" => (
            0,
            vec![
                "woke cold with two marks at the throat and went to {what}, {when}",
                "woke with two marks at the throat",
                "{hard}",
            ],
            vec![
                "was bitten in the night by something",
                "was bitten in their bed, and there was no blood on the pillow",
                "was drunk half dry by the dead in the night",
            ],
        ),
        "owes_healer" => (
            -1,
            vec![
                "was mended by {what} on trust and never paid the rest, {when}",
                "won't pay the healer",
                "{hard}",
            ],
            vec![
                "won't pay the healer",
                "took the healer's cure and kept the chits",
                "would leave a healer to starve",
            ],
        ),
        // Wounds before the reeve (Round 64, wounds.rs): in mercy for blood drawn in a fray,
        // for a maiming, and what the court laid on them never paid.
        "drew_blood" => (
            -1,
            vec![
                "was in mercy at the cross for drawing blood in a fray, {when}",
                "drew blood in a fray",
                "{hard}",
            ],
            vec![
                "is quick to draw blood",
                "drew blood at the market and paid for it",
                "would knife you over a word",
            ],
        ),
        "maimed" => (
            -2,
            vec![
                "was in mercy at the cross for maiming someone in a fray, {when}",
                "maimed someone in a fray",
                "{hard}",
            ],
            vec![
                "took a hand off a neighbour",
                "maims for the sport of it",
                "would leave you a cripple for a look",
            ],
        ),
        "went_armed" => (
            -1,
            vec![
                "came armed to the market and the watch had it off them, {when}",
                "goes armed at the market",
                "{hard}",
            ],
            vec![
                "walks the market with a blade out",
                "came to the market dressed for a war",
                "would bring a sword to buy bread",
            ],
        ),
        "wore_stolen" => (
            -2,
            vec![
                "was seen wearing {what}, and it was stolen: its owner knew it on their back, {when}",
                "wore stolen goods in the open",
                "{hard}",
            ],
            vec![
                "wears what they steal",
                "walked past the owner in their own coat",
                "would steal the shirt off your back and wear it to church",
            ],
        ),
        // Titles the Valley gives (Round 66, offices.rs): the ale-taster honest at the view,
        // found out for a gallon taken, discharged, or who refused the office.
        "taster_honest" => (
            1,
            vec![
                "kept {what} honest, and the view said so, {when}",
                "is an honest ale-taster",
                "{hard}",
            ],
            vec![
                "tastes fair and says what they find",
                "can't be bought with a gallon",
                "is the honestest taster the Valley's had",
            ],
        ),
        "taster_bribed" => (
            -2,
            vec![
                "took a gallon to pass thin ale and lost {what} for it at the view, {when}",
                "takes ale to pass thin ale",
                "{hard}",
            ],
            vec![
                "can be bought for a gallon",
                "passed ditchwater for a free jug",
                "would sell the whole Valley for a gallon of thin ale",
            ],
        ),
        "office_discharged" => (
            -1,
            vec![
                "was put out of {what} at the view, {when}",
                "was put out of office at the view",
                "{hard}",
            ],
            vec![
                "couldn't keep the taster's office",
                "was put out of the taster's office for idling",
                "is no use for any office",
            ],
        ),
        "office_refused" => (
            -1,
            vec![
                "refused {what} at the view and was in mercy for it, {when}",
                "refused an office the homage gave them",
                "{hard}",
            ],
            vec![
                "won't do their turn",
                "thinks they're too good for an office",
                "would let the rest of us carry them",
            ],
        ),
        "constable_wrong" => (
            -1,
            vec![
                "gave the wrong word on {what}, {when}",
                "said a hue was raised one way, and it went the other",
                "{hard}",
            ],
            vec![
                "can't tell a thief from a neighbour",
                "put the wrong one in the wrong",
                "would put the one who lost a purse in the stocks",
            ],
        ),
        "constable_kept" => (
            -2,
            vec![
                "gathered pennies for {what} and kept them, {when}",
                "kept the stocks money, and the stocks still broken",
                "{hard}",
            ],
            vec![
                "keeps what's gathered for the township",
                "had a penny off every door and nothing to show for it",
                "would take the pennies off a dead man's eyes",
            ],
        ),
        "shrine_box_short" => (
            -2,
            vec![
                "carried {what} as King of the ale and handed in half, {when}",
                "kept back pence from the shrine's box",
                "{hard}",
            ],
            vec![
                "would rob the shrine's own roof",
                "was King for a day and a thief by evening",
                "counts the shrine's pence into their own purse",
            ],
        ),
        "bounds_ford_fight" => (
            -1,
            vec![
                "pushed the next walk back over the water at the bounds for {what}, {when}",
                "started a fight at the bound with the next place's walk",
                "{hard}",
            ],
            vec![
                "would fight a neighbour over a ditch",
                "put a cross in the river and a fist in a face",
                "beats the bounds with their fists",
            ],
        ),
        "owes_bot" => (
            -1,
            vec![
                "never paid what the court laid on them for a wound they gave {what}, {when}",
                "won't pay for the wounds they give",
                "{hard}",
            ],
            vec![
                "won't pay for the wounds they give",
                "cut a neighbour and left them the healer's bill",
                "would cut you and send you the bill",
            ],
        ),
        "receiving" => (
            -1,
            vec![
                "sold {what} at the market, and it was stolen: the toll book says so, {when}",
                "sold stolen goods at the market",
                "{hard}",
            ],
            vec![
                "sells stolen goods",
                "sells what was stolen, and the book says so",
                "would sell you back your own cart",
            ],
        ),
        "fenced" => (
            -1,
            vec![
                "sold {what} out the back to the fence, {when}",
                "sells to the fence",
                "{hard}",
            ],
            vec![
                "deals with the fence",
                "sells out the back, where nobody asks",
                "would fence the shrine's bell",
            ],
        ),
        // The reeve's chase (Round 58): amerced at the woodmote, and a township that sent
        // nobody to the inquest.
        "poached" => (
            -1,
            vec![
                "was amerced at the woodmote for {what} out of the reeve's chase, {when}",
                "poached in the reeve's chase",
                "{hard}",
            ],
            vec![
                "poaches the reeve's deer",
                "poaches the reeve's deer and sells the venison",
                "would snare the reeve's own hounds",
            ],
        ),
        "chase_absent" => (
            -1,
            vec![
                "sent nobody to the inquest on {what} in the reeve's chase, and was amerced, {when}",
                "sent nobody to the reeve's inquest",
                "{hard}",
            ],
            vec![
                "doesn't come when the reeve calls",
                "doesn't come when the reeve calls, and pays for it",
                "would sleep through the last trump",
            ],
        ),
        "forestalling" => (
            -1,
            vec![
                "bought up {what} on the road before the bell, and the market court found it so, {when}",
                "forestalled the market",
                "{hard}",
            ],
            vec![
                "buys up the road before the market",
                "buys up the road and sells it back dear",
                "would buy the rain before it fell",
            ],
        ),
        "theft" => (
            -1,
            vec![
                "was seen thieving at {where}, {when}",
                "was seen thieving at {where}",
                "{hard}",
            ],
            vec![
                "is a thief",
                "is a thief, and a bold one",
                "would steal the pennies off a dead man's eyes",
            ],
        ),
        "assault" => (
            -1,
            vec![
                "struck someone at {where}, {when}",
                "struck someone at {where}",
                "{hard} someone",
            ],
            vec!["struck", "beat", "near killed"],
        ),
        "murder" => (
            -2,
            vec![
                "killed someone at {where}, {when}",
                "killed someone",
                "{hard}",
            ],
            vec![
                "is a killer",
                "has killed before",
                "has killed more than once",
            ],
        ),
        "trespass" => (
            -1,
            vec![
                "was found where they'd no business, at {where}, {when}",
                "was found where they'd no business",
                "{hard}",
            ],
            vec!["sneaks about", "sneaks into houses", "is a housebreaker"],
        ),
        "bout_won" => (
            1,
            vec![
                "beat {victim} in the ring, {when}, fair and square",
                "beat {victim} in the ring",
                "{hard} {victim}",
            ],
            vec!["beat", "thrashed", "half killed"],
        ),
        "bout_foul" => (
            -1,
            vec![
                "fought {victim} foul in the ring, {when}",
                "fought {victim} foul",
                "{hard}",
            ],
            vec![
                "fights dirty",
                "fights dirty and laughs about it",
                "would knife you in a fair fight",
            ],
        ),
        "accused" => (
            -1,
            vec![
                "is held for {what}, on {by}'s word",
                "is held for {what}",
                "{hard}",
            ],
            vec![
                "is in the lockup",
                "is in the lockup, and won't be out soon",
                "is for the stocks",
            ],
        ),
        "punished" => (
            -1,
            vec![
                "was punished at the reeve's court for {what}",
                "was punished for {what}",
                "{hard}",
            ],
            vec![
                "was in the stocks",
                "was in the stocks, and deserved it",
                "was in the stocks, and has been before",
            ],
        ),
        "seen_through" => (
            -1,
            vec![
                "went about in a {what} that wasn't theirs, at {where}",
                "went about in a {what} that wasn't theirs",
                "{hard}",
            ],
            vec![
                "isn't what they seem",
                "goes about in other folk's clothes",
                "is a spy",
            ],
        ),
        "robbed" => (
            -1,
            vec![
                "robbed {victim} on the road, {when}, of {amount} chits",
                "robbed {victim} of {amount} chits",
                "{hard}",
            ],
            vec![
                "is a robber",
                "robs folk on the road",
                "has robbed half the travellers on the Bell Road",
            ],
        ),
        _ => (
            -1,
            vec![
                "broke the law at {where}, {when}",
                "broke the law",
                "{hard}",
            ],
            vec!["is trouble", "is bad trouble", "is wanted"],
        ),
    }
}

/// A word the market court starts (Round 56, fair.rs): what it found, held by those there.
/// It carries no crime of its own, so never reaches fame as one.
pub(crate) fn court_word(
    world: &mut World,
    id: String,
    kind: &str,
    about: &str,
    what: &str,
    place: String,
    holders: &[String],
) {
    world_word(
        world, id, kind, about, "", what, place, holders, "", 0.0, "", false,
    );
}

/// A court word of something done at `when_h` (game hours), not now: the beast seen last night
/// and told this morning (Round 63, sick.rs).
#[allow(clippy::too_many_arguments)]
pub(crate) fn court_word_at(
    world: &mut World,
    id: String,
    kind: &str,
    about: &str,
    what: &str,
    place: String,
    holders: &[String],
    when_h: f64,
) {
    court_word(world, id.clone(), kind, about, what, place, holders);
    let mut rs = world.resource_mut::<Rumours>();
    if let Some(r) = rs.rumours.iter_mut().find(|r| r.id == id) {
        r.when_h = when_h;
    }
}

/// A word of the world's: its kind's tellings, started with `holders` (a word of that id
/// going already gets them).
#[allow(clippy::too_many_arguments)]
fn world_word(
    world: &mut World,
    id: String,
    kind: &str,
    about: &str,
    victim: &str,
    what: &str,
    place: String,
    holders: &[String],
    via: &str,
    amount: f64,
    by: &str,
    from_npc: bool,
) {
    let (good, levels, hard) = template(kind);
    let crime = match kind {
        "theft" | "assault" | "murder" | "trespass" => kind.to_string(),
        _ => String::new(),
    };
    let s = Start {
        id: id.clone(),
        title: String::new(),
        kind: kind.to_string(),
        good,
        about: about.to_string(),
        levels: levels.into_iter().map(str::to_string).collect(),
        hard: hard.into_iter().map(str::to_string).collect(),
        amount,
        // NPC AI's hue already does the work of fame for a crime it knows; the word only talks.
        crime: if from_npc { String::new() } else { crime },
        what: what.to_string(),
        victim: victim.to_string(),
        place,
        when_h: 0.0,
        by: by.to_string(),
        lie: false,
        started: String::new(),
        fame_n: 0,
    };
    let i = start(world, s, holders);
    if via == TALK {
        let mut rs = world.resource_mut::<Rumours>();
        for h in rs.rumours[i]
            .heard
            .iter_mut()
            .filter(|h| holders.contains(&h.who) && h.via.is_empty() && h.told.is_empty())
        {
            h.via = TALK.into();
        }
    }
}

/// Those within `m` of `at` (names), the player and `but` left out.
fn near(world: &mut World, at: Option<DVec3>, m: f64, but: &[&str]) -> Vec<String> {
    let Some(at) = at else { return Vec::new() };
    let all = people(world);
    all.into_iter()
        .filter(|(_, n)| !but.contains(&n.as_str()))
        .filter(|(e, _)| pos_of(world, *e).is_some_and(|p| flat(p, at) <= m))
        .map(|(_, n)| n)
        .collect()
}

fn day_of(world: &World) -> i64 {
    (game_hours(world) / 24.0).floor() as i64
}

fn slug(s: &str) -> String {
    let s: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    s.trim_matches('_').to_string()
}

/// The world's story words that start a word going round.
fn heard_event(world: &mut World, ev: &StoryEvent, me: Option<Entity>) {
    let who = |world: &World, e: Option<Entity>| -> String {
        match e {
            Some(e) if Some(e) == me => PLAYER.to_string(),
            Some(e) => name_of(world, e),
            None => String::new(),
        }
    };
    let actor = who(world, ev.actor);
    let target = who(world, ev.target);
    let day = day_of(world);
    let place_at = |world: &mut World, e: Option<Entity>| -> String {
        if !ev.place.is_empty() {
            return ev.place.clone();
        }
        e.and_then(|e| pos_of(world, e))
            .map(|p| crate::case::place_holding(world, p))
            .unwrap_or_default()
    };
    match ev.kind.as_str() {
        // NPC AI's villager learnt of a culprit's crime (at first hand, or told in a talk).
        "word" if !actor.is_empty() && !target.is_empty() && target != PLAYER => {
            let crime = if ev.item.is_empty() {
                "theft"
            } else {
                ev.item.as_str()
            };
            let place = place_at(world, ev.actor);
            let via = if ev.amount >= 1.0 { "" } else { TALK };
            world_word(
                world,
                format!("{crime}_{}_{day}", slug(&actor)),
                crime,
                &actor,
                "",
                "",
                place,
                std::slice::from_ref(&target),
                via,
                0.0,
                "",
                true,
            );
        }
        // A bout ended: those round the ring saw it.
        "bout_over" if !actor.is_empty() => {
            let foul = ev.item.contains("foul");
            let kind = if foul { "bout_foul" } else { "bout_won" };
            if ev.item.contains("killed") || (!foul && target.is_empty()) {
                return;
            }
            let at = ev.actor.and_then(|e| pos_of(world, e));
            let mut seen = near(world, at, 25.0, &[actor.as_str(), target.as_str()]);
            if actor == PLAYER || target == PLAYER {
                seen.push(PLAYER.into());
            }
            let place = place_at(world, ev.actor);
            world_word(
                world,
                format!("{kind}_{}_{day}", slug(&actor)),
                kind,
                &actor,
                &target,
                "",
                place,
                &seen,
                "",
                0.0,
                "",
                false,
            );
        }
        // The case's named held, or punished: whoever named them, and those at the lockup.
        "accused" | "punished" if !actor.is_empty() && actor != PLAYER => {
            let case = world.get_resource::<crate::case::Cases>().and_then(|cs| {
                cs.cases
                    .iter()
                    .rev()
                    .find(|c| c.named == actor || c.outcome.starts_with(&actor))
                    .cloned()
            });
            let Some(c) = case else { return };
            // Held by common fame: that word is going round already.
            if !c.fame.is_empty() {
                return;
            }
            let at = ev.actor.and_then(|e| pos_of(world, e));
            let mut seen = near(world, at, 10.0, &[actor.as_str()]);
            for n in [&c.named_by, &c.victim] {
                if !n.is_empty() && *n != actor && !seen.contains(n) {
                    seen.push(n.clone());
                }
            }
            // The deed in words ("the theft of a purse"): the word carries no crime of its own, so
            // it never reaches fame as one.
            let deed = match (crate::case::crime_words(&c.crime), c.what.as_str()) {
                (cr, "") => format!("the {cr}"),
                (cr, what) => format!("the {cr} of {what}"),
            };
            world_word(
                world,
                format!("{}_{}", ev.kind, c.id),
                &ev.kind,
                &actor,
                &c.victim,
                &deed,
                c.place.clone(),
                &seen,
                "",
                0.0,
                &c.named_by,
                false,
            );
        }
        // A hard bargain (the RPG's haggle): the merchant beaten down tells it.
        "haggled"
            if actor == PLAYER && !target.is_empty() && ev.amount >= crate::fair::BARGAIN_WORD =>
        {
            let place = place_at(world, ev.target);
            let what = ev.item.trim_start_matches("item.").replace('_', " ");
            world_word(
                world,
                format!("haggled_{}_{day}", slug(&target)),
                "haggled",
                PLAYER,
                &target,
                &what,
                place,
                std::slice::from_ref(&target),
                "",
                ev.amount,
                "",
                false,
            );
        }
        // A disguise seen through: the one who saw through it.
        "seen_through" if actor == PLAYER && !target.is_empty() => {
            let what = crate::disguise::info(world, "on", None);
            let what = what.as_str().unwrap_or("coat").to_string();
            let place = place_at(world, ev.actor);
            world_word(
                world,
                format!("seen_through_{day}"),
                "seen_through",
                PLAYER,
                "",
                &format!("{what} coat"),
                place,
                std::slice::from_ref(&target),
                "",
                0.0,
                "",
                false,
            );
        }
        // Robbed on the road: the player knows who, and can tell it.
        "robbed" if target == PLAYER && !actor.is_empty() => {
            world_word(
                world,
                format!("robbed_{}_{day}", slug(&actor)),
                "robbed",
                &actor,
                PLAYER,
                "",
                String::new(),
                &[PLAYER.to_string()],
                "",
                ev.amount.max(0.0),
                "",
                false,
            );
        }
        _ => {}
    }
}

// --------------------------------------------------------------------------- passing it on

/// One quarter hour of talk at game hour `h`: who tells whom, what changes. `live`: the newest
/// quarter hour (tellings near the player are said aloud and overheard).
fn quarter(world: &mut World, h: f64, live: bool, folk: &[Folk]) {
    let n = (h / TICK_H).round() as u64;
    let hour = h.rem_euclid(24.0);
    let at_home = (6.0..8.5).contains(&hour) || (18.0..22.5).contains(&hour);
    let about = (8.5..18.0).contains(&hour);
    let me_at = player(world).and_then(|m| pos_of(world, m));
    let grudges = all_grudges(world);
    let fade = 0.5f64.powf(TICK_H / HALF_LIFE_H);
    let pos = |name: &str| folk.iter().find(|f| f.name == name).and_then(|f| f.at);
    let mut said: Vec<(String, String)> = Vec::new();
    let mut overheard: Vec<(usize, String, Heard)> = Vec::new();
    let mut busy: Vec<String> = Vec::new();
    let mut rs = world.resource_mut::<Rumours>();
    // The worst and newest first.
    let mut order: Vec<usize> = (0..rs.rumours.len())
        .filter(|&i| !rs.rumours[i].dead)
        .collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&rs.rumours[a], &rs.rumours[b]);
        x.good.cmp(&y.good).then(y.when_h.total_cmp(&x.when_h))
    });
    for i in order {
        for h in rs.rumours[i].heard.iter_mut() {
            if h.who != PLAYER {
                h.interest *= fade;
            }
        }
        let tellers: Vec<Heard> = rs.rumours[i]
            .heard
            .iter()
            .filter(|h| h.who != PLAYER && h.interest >= DEAD_INTEREST && !busy.contains(&h.who))
            .cloned()
            .collect();
        for t in tellers {
            let Some(me) = folk.iter().find(|f| f.name == t.who) else {
                continue;
            };
            // Whom they meet this quarter hour, and how likely they talk: the ones who haven't
            // heard first, those not of its subject's household before them, the nearest first.
            let r = &rs.rumours[i];
            let mut meet: Vec<(bool, bool, f64, f64, &Folk)> = folk
                .iter()
                .filter(|f| f.name != t.who && f.name != t.subject && f.name != r.about)
                // Each pair talks it over once.
                .filter(|f| !t.told.contains(&f.name))
                .filter_map(|f| {
                    let d = match (me.at, f.at) {
                        (Some(a), Some(b)) => flat(a, b),
                        _ => f64::MAX,
                    };
                    let p = if d <= TELL_M {
                        P_TELL
                    } else if at_home && !me.home.is_empty() && me.home == f.home {
                        P_HOME
                    } else if about && !me.village.is_empty() && me.village == f.village {
                        P_ABOUT
                    } else {
                        return None;
                    };
                    let has = r.holder(&f.name);
                    // One set right tells only those who still believe it.
                    if t.right && !has.is_some_and(|x| !x.right) {
                        return None;
                    }
                    let knows = has.is_some();
                    let kin_of = kin(folk, &f.name, &t.subject);
                    Some((knows, kin_of, d, p, f))
                })
                .collect();
            meet.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.total_cmp(&b.2)));
            let Some(&(knows, _, _, p, f)) = meet.first() else {
                continue;
            };
            let p = if t.right { p * P_RIGHT } else { p };
            if roll(&[&r.id, &t.who, &f.name, "tell"], n) >= p {
                continue;
            }
            busy.push(t.who.clone());
            let hearer = f.name.clone();
            let rid = r.id.clone();
            // The version said aloud (what an overhearing player takes away).
            let mut aloud: Option<Heard> = None;
            let mut told = Told {
                word: rid.clone(),
                teller: t.who.clone(),
                hearer: hearer.clone(),
                at_h: h,
                ..Default::default()
            };
            if knows {
                let r = &mut rs.rumours[i];
                let set_right = t.right && r.holder(&hearer).is_some_and(|x| !x.right);
                if set_right {
                    if let Some(x) = r.holder_mut(&hearer) {
                        x.right = true;
                        x.right_by = t.who.clone();
                    }
                    if let Some(x) = r.holder_mut(&t.who) {
                        x.told.push(hearer.clone());
                    }
                    told.right = true;
                    told.text = format!("set {hearer} right");
                } else {
                    // They knew: the teller cares a little less to tell it.
                    let keep = if t.spite.is_empty() {
                        STIFLE
                    } else {
                        STIFLE_SPITE
                    };
                    if let Some(x) = r.holder_mut(&t.who) {
                        x.interest *= keep;
                        x.told.push(hearer.clone());
                    }
                    continue;
                }
            } else {
                let r = &rs.rumours[i];
                let levelled = roll(&[&rid, &t.who, &hearer, "level"], n) < P_LEVEL
                    && t.level + 1 < r.levels.len();
                let sharp = roll(&[&rid, &t.who, &hearer, "sharp"], n)
                    < if levelled { P_SHARP_LEVELLED } else { P_SHARP };
                let mut v = Heard {
                    who: hearer.clone(),
                    via: t.who.clone(),
                    at_h: h,
                    subject: t.subject.clone(),
                    level: t.level + usize::from(levelled),
                    sharp: t.sharp + usize::from(sharp),
                    amount: if sharp && t.amount > 0.0 {
                        sharpened(t.amount)
                    } else {
                        t.amount
                    },
                    interest: 1.0,
                    ..Default::default()
                };
                // Assimilated: told someone did it, one with a grudge knows who.
                if v.subject.is_empty()
                    && let Some(g) = grudges
                        .iter()
                        .find(|g| g.who == hearer && folk.iter().any(|f| f.name == g.against))
                {
                    v.subject = g.against.clone();
                    told.assimilated = true;
                }
                v.spite = grudge(&grudges, &hearer, &v.subject);
                // Kin won't have it said of their own.
                if kin(folk, &hearer, &v.subject) {
                    v.right = true;
                    v.right_by = hearer.clone();
                }
                told.levelled = levelled;
                told.sharpened = sharp;
                told.text = telling(r, &v, h);
                aloud = Some(v.clone());
                rs.rumours[i].heard.push(v);
                if let Some(x) = rs.rumours[i].holder_mut(&t.who) {
                    x.told.push(hearer.clone());
                }
            }
            if live
                && let (Some(me), Some(at)) = (me_at, pos(&t.who))
                && flat(me, at) <= OVERHEAR_M
            {
                if let Some(v) = aloud {
                    said.push((t.who.clone(), told.text.clone()));
                    overheard.push((i, t.who.clone(), v));
                } else if told.right {
                    let about = subject_words(&t.subject);
                    said.push((
                        t.who.clone(),
                        format!("it isn't so, what they say of {about}"),
                    ));
                }
            }
            rs.told.insert(0, told);
            rs.told.truncate(KEEP * 2);
        }
    }
    // Overheard: the player has it from the teller (unless they have it already).
    for (i, teller, v) in overheard {
        if rs.rumours[i].holder(PLAYER).is_some() {
            continue;
        }
        rs.rumours[i].heard.push(Heard {
            who: PLAYER.into(),
            via: teller,
            at_h: h,
            interest: 1.0,
            overheard: true,
            told: Vec::new(),
            asked: false,
            right: false,
            right_by: String::new(),
            spite: String::new(),
            ..v
        });
    }
    rs.version += 1;
    for (teller, text) in said {
        gossip(world, &teller, &text);
    }
}

/// A telling said aloud over the teller's head (word.yarn's `Gossip` bark).
fn gossip(world: &mut World, teller: &str, text: &str) {
    world
        .resource_mut::<Rumours>()
        .gossip
        .insert(teller.to_string(), capital(text));
    if has_api(world, "story.bark") {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": WORD_FILE, "node": "Gossip", "owner": teller}),
        );
    }
}

/// After the talk: who it is common fame of, which words died, the facts.
fn reckon(world: &mut World) {
    let now = game_hours(world);
    let me = player(world);
    let mut changes: Vec<(usize, String, String)> = Vec::new();
    let mut facts: Vec<(String, Json)> = Vec::new();
    {
        let mut rs = world.resource_mut::<Rumours>();
        for (i, r) in rs.rumours.iter_mut().enumerate() {
            if r.dead {
                continue;
            }
            let (who, n) = r.most_said();
            let famous = if n >= r.needed() { who } else { String::new() };
            if famous != r.fame {
                changes.push((i, r.fame.clone(), famous.clone()));
                r.fame = famous;
                r.fame_h = now;
            }
            let alive = r
                .heard
                .iter()
                .any(|h| h.who != PLAYER && !h.right && h.interest >= DEAD_INTEREST);
            if !alive && !r.heard.is_empty() {
                r.dead = true;
                r.dead_h = now;
                facts.push((format!("rumour_{}", r.id), json!("dead")));
            }
            facts.push((format!("rumour_{}_heard", r.id), json!(r.holders())));
        }
        for (i, _, _) in &changes {
            let r = &rs.rumours[*i];
            let title = if r.title.is_empty() {
                r.id.clone()
            } else {
                r.title.clone()
            };
            let line = if r.fame.is_empty() {
                format!("{title}: no longer common fame")
            } else {
                format!(
                    "{title}: common fame of {} ({} of good report)",
                    subject_words(&r.fame),
                    r.reports(&r.fame)
                )
            };
            rs.note(line);
        }
        rs.version += 1;
    }
    for (k, v) in facts {
        set_fact(world, &k, v);
    }
    for (i, _was, now_fame) in changes {
        let r = world.resource::<Rumours>().rumours[i].clone();
        set_fact(world, &format!("rumour_{}_fame", r.id), json!(now_fame));
        crate::case::fame_holds(world, &r.id, !now_fame.is_empty());
        if now_fame.is_empty() {
            continue;
        }
        {
            let mut rs = world.resource_mut::<Rumours>();
            if !rs.rumours[i].was_fame.contains(&now_fame) {
                rs.rumours[i].was_fame.push(now_fame.clone());
            }
        }
        let e = if now_fame == PLAYER {
            me
        } else {
            crate::story::named(world, &now_fame)
        };
        if let Some(e) = e {
            tell(
                world,
                StoryEvent {
                    kind: "fame".into(),
                    actor: Some(e),
                    target: None,
                    item: r.kind.clone(),
                    place: r.place.clone(),
                    amount: f64::from(r.good),
                },
            );
        }
        if r.crime.is_empty() || r.good >= 0 {
            continue;
        }
        // A crime by common fame: the player charged as for a crime seen; anyone else held
        // for the reeve's court.
        if now_fame == PLAYER {
            if let Some(me) = me {
                crate::bounty::charge_crime(world, me, &r.crime, None, &r.place);
            }
        } else {
            let culprit = if r.lie || r.about != now_fame {
                r.about.clone()
            } else {
                now_fame.clone()
            };
            crate::case::open_by_fame(
                world,
                crate::case::FameCharge {
                    word: r.id.clone(),
                    title: if r.title.is_empty() {
                        r.id.clone()
                    } else {
                        r.title.clone()
                    },
                    named: now_fame.clone(),
                    crime: r.crime.clone(),
                    what: r.what.clone(),
                    victim: r.victim.clone(),
                    place: r.place.clone(),
                    region: r.region.clone(),
                    when_h: r.when_h,
                    culprit: if r.lie { String::new() } else { culprit },
                    no_crime: r.lie,
                },
            );
        }
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Rumours::default);
    let evs: Vec<StoryEvent> = {
        let mut cursor = world.resource::<Rumours>().cursor.clone();
        let evs = match world.get_resource::<Messages<StoryEvent>>() {
            Some(m) => cursor.read(m).cloned().collect(),
            None => Vec::new(),
        };
        world.resource_mut::<Rumours>().cursor = cursor;
        evs
    };
    let me = player(world);
    for ev in &evs {
        heard_event(world, ev, me);
    }
    let now = game_hours(world);
    let next = world.resource::<Rumours>().next_h;
    if next <= 0.0 {
        world.resource_mut::<Rumours>().next_h = (now / TICK_H).floor() * TICK_H + TICK_H;
        return;
    }
    if now < next {
        return;
    }
    let due = ((now - next) / TICK_H).floor() as usize + 1;
    let skip = due.saturating_sub(CATCH_UP);
    let any = world.resource::<Rumours>().rumours.iter().any(|r| !r.dead);
    if any {
        let people = folk(world);
        for k in skip..due {
            let h = next + k as f64 * TICK_H;
            quarter(world, h, k + 1 == due, &people);
        }
        reckon(world);
    }
    world.resource_mut::<Rumours>().next_h = next + due as f64 * TICK_H;
}

// ------------------------------------------------------------- for clearing a name (purge.rs)

/// Why `who` would speak ill of `against` ("" no grudge): the places files' and run time's.
pub(crate) fn grudge_of(world: &World, who: &str, against: &str) -> String {
    grudge(&all_grudges(world), who, against)
}

/// Whether `a` and `b` are of one household (NPC AI's residents', else the story's homes).
pub(crate) fn same_home(world: &mut World, a: &str, b: &str) -> bool {
    kin(&folk(world), a, b)
}

/// Whether `who` holds a word against `subject` and believes it (not set right).
pub(crate) fn believes(world: &World, who: &str, subject: &str) -> bool {
    world.get_resource::<Rumours>().is_some_and(|rs| {
        rs.rumours.iter().any(|r| {
            r.good < 0
                && r.holder(who)
                    .is_some_and(|h| h.subject == subject && !h.right)
        })
    })
}

/// Whether a bad word is going about `who` that someone still believes.
pub(crate) fn bad_word_about(world: &World, who: &str) -> bool {
    world.get_resource::<Rumours>().is_some_and(|rs| {
        rs.rumours
            .iter()
            .any(|r| !r.dead && r.good < 0 && r.heard.iter().any(|h| h.subject == who && !h.right))
    })
}

/// Whether the reeve has been shown `who` spoke from spite, in any word.
pub(crate) fn exposed_anywhere(world: &World, who: &str) -> bool {
    world.get_resource::<Rumours>().is_some_and(|rs| {
        rs.rumours
            .iter()
            .any(|r| r.exposed.iter().any(|x| x == who))
    })
}

/// A word's source, as far as anyone knows: who put it about, else the spiteful the reeve
/// was shown, else whom the player traced it to ("" nobody).
pub(crate) fn source_of(world: &World, word: &str) -> String {
    let Some(rs) = world.get_resource::<Rumours>() else {
        return String::new();
    };
    let Some(r) = rs.by_id(word).map(|i| &rs.rumours[i]) else {
        return String::new();
    };
    if !r.started.is_empty() {
        r.started.clone()
    } else if let Some(x) = r.exposed.first() {
        x.clone()
    } else {
        r.source_found.clone()
    }
}

/// Who started a word, as far as the player or the reeve knows (traced back to them, or shown
/// to the reeve as spite): whom the word can be laid at.
pub(crate) fn known_source(world: &World, word: &str) -> String {
    let Some(rs) = world.get_resource::<Rumours>() else {
        return String::new();
    };
    let Some(r) = rs.by_id(word).map(|i| &rs.rumours[i]) else {
        return String::new();
    };
    r.exposed
        .first()
        .cloned()
        .unwrap_or_else(|| r.source_found.clone())
}

/// Whom a word is said of: its common fame now, else the last it was, else whom it is about.
pub(crate) fn subject_of(world: &World, word: &str) -> String {
    let Some(rs) = world.get_resource::<Rumours>() else {
        return String::new();
    };
    let Some(r) = rs.by_id(word).map(|i| &rs.rumours[i]) else {
        return String::new();
    };
    if !r.fame.is_empty() {
        r.fame.clone()
    } else if let Some(x) = r.was_fame.last() {
        x.clone()
    } else {
        r.about.clone()
    }
}

/// What the word says, at its fullest, of whom it is said ("sold three pots of tin ...").
pub(crate) fn full_phrase(world: &World, word: &str) -> String {
    let now = game_hours(world);
    let Some(rs) = world.get_resource::<Rumours>() else {
        return String::new();
    };
    let Some(r) = rs.by_id(word).map(|i| &rs.rumours[i]) else {
        return String::new();
    };
    // The fullest but its when (said again days later, "today" would be wrong).
    let h = Heard {
        subject: r.about.clone(),
        amount: r.amount,
        level: usize::from(r.levels.len() > 1),
        ..Default::default()
    };
    phrase(r, &h, now)
}

/// Everyone who holds the word set right (`by`: an oath sworn, a penance done): nobody of
/// good report says it now, and it is no longer common fame once the story reckons.
pub(crate) fn unsay(world: &mut World, word: &str, by: &str) {
    let Some(mut rs) = world.get_resource_mut::<Rumours>() else {
        return;
    };
    let Some(i) = rs.by_id(word) else {
        return;
    };
    let mut n = 0;
    for h in rs.rumours[i].heard.iter_mut() {
        if h.who != PLAYER && !h.right {
            h.right = true;
            h.right_by = by.to_string();
            n += 1;
        }
    }
    let title = rs.rumours[i].title.clone();
    rs.note(format!("{title}: unsaid by {by} ({n} set right)"));
}

// ------------------------------------------------------------------------ the player's part

/// The word a talk with `who` is about: the one asked of last (within two minutes), else the
/// one they'd tell now.
fn talk_word(world: &mut World, who: &str) -> Option<usize> {
    let now = crate::case::real_now(world);
    let rs = world.get_resource::<Rumours>()?;
    if let Some((s, id, at)) = &rs.talk
        && s == who
        && *at >= 0.0
        && now - at < 120.0
        && let Some(i) = rs.by_id(id)
        && rs.rumours[i].holder(who).is_some()
    {
        return Some(i);
    }
    let i = rs.top_for(who)?;
    let id = rs.rumours[i].id.clone();
    world.resource_mut::<Rumours>().talk = Some((who.to_string(), id, now));
    Some(i)
}

/// The player hears `who`'s version.
fn listen(world: &mut World, who: &str) -> Json {
    let Some(i) = talk_word(world, who) else {
        return json!({"ok": false});
    };
    let now = game_hours(world);
    let mut rs = world.resource_mut::<Rumours>();
    let Some(t) = rs.rumours[i].holder(who).cloned() else {
        return json!({"ok": false});
    };
    let r = &mut rs.rumours[i];
    match r.holder_mut(PLAYER) {
        Some(p) => {
            // The player keeps the fullest they've heard.
            if t.level < p.level {
                p.level = t.level;
            }
        }
        None => r.heard.push(Heard {
            who: PLAYER.into(),
            via: who.to_string(),
            at_h: now,
            interest: 1.0,
            told: Vec::new(),
            asked: false,
            right: false,
            right_by: String::new(),
            overheard: false,
            ..t
        }),
    }
    rs.version += 1;
    json!({"ok": true})
}

/// The player asked `who` who told them.
fn asked(world: &mut World, who: &str) -> Json {
    let Some(i) = talk_word(world, who) else {
        return json!({"ok": false});
    };
    let (id, via, found) = {
        let mut rs = world.resource_mut::<Rumours>();
        let r = &mut rs.rumours[i];
        let Some(h) = r.holder_mut(who) else {
            return json!({"ok": false});
        };
        h.asked = true;
        let via = h.via.clone();
        let found = via.is_empty() && r.source_found.is_empty();
        if found {
            r.source_found = who.to_string();
        }
        let id = r.id.clone();
        let line = if via.is_empty() {
            format!("{who} had it from nobody: the source")
        } else if via == TALK {
            format!("{who} can't say who told them")
        } else {
            format!("{who} had it from {via}")
        };
        rs.note(line);
        (id, via, found)
    };
    if found {
        set_fact(world, &format!("rumour_{id}_source"), json!(who));
    }
    json!({"ok": true, "via": via})
}

/// `who` set right by the player.
fn set_right(world: &mut World, who: &str) -> Json {
    let Some(i) = talk_word(world, who) else {
        return json!({"ok": false});
    };
    let mut rs = world.resource_mut::<Rumours>();
    let Some(h) = rs.rumours[i].holder_mut(who) else {
        return json!({"ok": false});
    };
    h.right = true;
    h.right_by = PLAYER.into();
    let title = rs.rumours[i].title.clone();
    rs.note(format!("{who} set right about {title}"));
    json!({"ok": true})
}

/// What the player holds that `who` hasn't heard (not of `who`, not of the player): its index.
fn news_for(world: &World, who: &str) -> Option<usize> {
    let rs = world.get_resource::<Rumours>()?;
    rs.rumours.iter().rposition(|r| {
        !r.dead
            && r.holder(who).is_none()
            && r.holder(PLAYER)
                .is_some_and(|p| !p.right && p.subject != who && p.subject != PLAYER)
    })
}

/// The player tells `who` what they heard.
fn tell_it(world: &mut World, who: &str) -> Json {
    let Some(i) = news_for(world, who) else {
        return json!({"ok": false});
    };
    let now = game_hours(world);
    let grudges = all_grudges(world);
    let mut rs = world.resource_mut::<Rumours>();
    let Some(p) = rs.rumours[i].holder(PLAYER).cloned() else {
        return json!({"ok": false});
    };
    let spite = grudge(&grudges, who, &p.subject);
    rs.rumours[i].heard.push(Heard {
        who: who.to_string(),
        via: PLAYER.into(),
        at_h: now,
        spite,
        interest: 1.0,
        told: Vec::new(),
        asked: false,
        right: false,
        right_by: String::new(),
        overheard: false,
        ..p
    });
    if let Some(x) = rs.rumours[i].holder_mut(PLAYER) {
        x.told.push(who.to_string());
    }
    let title = rs.rumours[i].title.clone();
    rs.note(format!("the player told {who} {title}"));
    json!({"ok": true})
}

/// The reeve (or the watch) shown that a word came from spite: the spiteful tellers the player
/// traced it to are off the count, and one held on it let go if no good report holds them.
fn expose(world: &mut World, guard: &str) -> Json {
    let pick = world.get_resource::<Rumours>().and_then(|rs| {
        // The word someone is held for first, then the worst going round.
        let traced = |r: &Rumour| !r.dead && !r.spiteful_traced().is_empty();
        rs.rumours
            .iter()
            .rposition(|r| traced(r) && !r.fame.is_empty())
            .or_else(|| rs.rumours.iter().rposition(traced))
    });
    let Some(i) = pick else {
        return json!({"ok": false, "why": "You've nothing but your own word."});
    };
    let (id, names, left, needed) = {
        let mut rs = world.resource_mut::<Rumours>();
        let names = rs.rumours[i].spiteful_traced();
        let r = &mut rs.rumours[i];
        r.exposed.extend(names.iter().cloned());
        let (_, left) = r.most_said();
        let (id, needed) = (r.id.clone(), r.needed());
        rs.note(format!(
            "{guard} shown it came from spite: {} ({left} of good report left)",
            names.join(", ")
        ));
        (id, names, left, needed)
    };
    set_fact(world, &format!("rumour_{id}_exposed"), json!(true));
    reckon(world);
    let released = crate::case::clear_by_fame(world, &id);
    json!({"ok": true, "who": names.join(", "), "left": left, "needed": needed, "released": released})
}

pub fn state(world: &World) -> Json {
    let Some(rs) = world.get_resource::<Rumours>() else {
        return json!({"rumours": [], "notes": []});
    };
    json!({"rumours": rs.rumours, "notes": rs.notes, "told": rs.told})
}

/// `story_info("rumour", owner or word id, what)`: what Yarn and conditions ask.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, text: &str) -> Json {
    world.get_resource_or_insert_with(Rumours::default);
    let now = game_hours(world);
    // Of a word, by id (quest conditions).
    if owner.is_none() && !text.is_empty() {
        let rs = world.resource::<Rumours>();
        if let Some(i) = rs.by_id(text) {
            let r = &rs.rumours[i];
            match what {
                "state" => {
                    return json!(if r.dead { "dead" } else { "going" });
                }
                "fame" => return json!(r.fame),
                "source" => return json!(r.source_found),
                "exposed" => return json!(!r.exposed.is_empty()),
                "holders" => return json!(r.holders()),
                "reports" => return json!(r.most_said().1),
                "right" => return json!(r.heard.iter().filter(|h| h.right).count()),
                _ => {}
            }
        } else if matches!(
            what,
            "state" | "fame" | "source" | "exposed" | "holders" | "reports" | "right"
        ) {
            return match what {
                "state" | "fame" | "source" => json!(""),
                "exposed" => json!(false),
                _ => json!(0),
            };
        }
    }
    let who = owner
        .map(|e| name_of(world, e))
        .unwrap_or_else(|| text.to_string());
    // Of everything going round.
    match what {
        "famous" => {
            let rs = world.resource::<Rumours>();
            let f = rs
                .rumours
                .iter()
                .rev()
                .find(|r| !r.dead && !r.fame.is_empty())
                .map(|r| subject_words(&r.fame))
                .unwrap_or_default();
            return json!(f);
        }
        "exposable" => {
            let rs = world.resource::<Rumours>();
            let names: Vec<String> = rs
                .rumours
                .iter()
                .rev()
                .find(|r| !r.dead && !r.spiteful_traced().is_empty())
                .map(Rumour::spiteful_traced)
                .unwrap_or_default();
            return json!(names.join(" and "));
        }
        "exposable_why" => {
            let rs = world.resource::<Rumours>();
            let why = rs
                .rumours
                .iter()
                .rev()
                .find(|r| !r.dead && !r.spiteful_traced().is_empty())
                .and_then(|r| {
                    let t = r.spiteful_traced();
                    r.holder(t.first()?).map(|h| h.spite.clone())
                })
                .unwrap_or_default();
            return json!(why);
        }
        "gossip" => {
            let rs = world.resource::<Rumours>();
            return json!(rs.gossip.get(&who).cloned().unwrap_or_default());
        }
        "news_for" => {
            let Some(i) = news_for(world, &who) else {
                return json!("");
            };
            let rs = world.resource::<Rumours>();
            let r = &rs.rumours[i];
            return json!(
                r.holder(PLAYER)
                    .map(|p| telling(r, p, now))
                    .unwrap_or_default()
            );
        }
        _ => {}
    }
    if who.is_empty() {
        return Json::Null;
    }
    // Of the speaker's word (the one they'd tell, or the one the talk is about).
    let i = talk_word(world, &who);
    let rs = world.resource::<Rumours>();
    let Some((r, h)) = i.and_then(|i| {
        let r = &rs.rumours[i];
        r.holder(&who).map(|h| (r, h))
    }) else {
        return match what {
            "says" | "says_cap" | "phrase" | "subject" | "via" | "spite" | "title"
            | "spite_behind" => json!(""),
            "hops" => json!(0),
            _ => json!(false),
        };
    };
    match what {
        "heard" => json!(true),
        "about_me" => json!(h.subject == PLAYER && !h.right),
        "says" => json!(telling(r, h, now)),
        "says_cap" => json!(capital(&telling(r, h, now))),
        "phrase" => json!(phrase(r, h, now)),
        "subject" => json!(subject_words(&h.subject)),
        "title" => json!(r.title),
        "via" => json!(if h.via == TALK || h.via == PLAYER {
            String::new()
        } else {
            h.via.clone()
        }),
        "from_talk" => json!(h.via == TALK),
        "from_me" => json!(h.via == PLAYER),
        "source" => json!(h.via.is_empty()),
        "spite" => json!(h.spite),
        "hops" => json!(r.hops(&who)),
        "right" => json!(h.right),
        "asked" => json!(h.asked),
        "kin" => json!(h.right && h.right_by == who),
        "fame" => json!(!r.fame.is_empty()),
        "lie" => json!(r.lie),
        // The one in the chain the player knows spoke from spite (for the #hearsay bonus).
        "spite_behind" => json!(
            r.chain(&who)
                .iter()
                .skip(1)
                .find(|c| r.holder(c).is_some_and(|x| !x.spite.is_empty())
                    && r.spiteful_traced().contains(c)
                    || r.exposed.contains(c))
                .cloned()
                .unwrap_or_default()
        ),
        _ => Json::Null,
    }
}

/// After a load (or a skip past old messages): read only what comes next, and pass words on
/// from the next quarter hour (the wait a load is not caught up).
pub fn after_load(world: &mut World) {
    let story = world
        .get_resource::<Messages<StoryEvent>>()
        .map(Messages::get_cursor_current);
    let now = game_hours(world);
    let mut rs = world.get_resource_or_insert_with(Rumours::default);
    if let Some(c) = story {
        rs.cursor = c;
    }
    rs.next_h = (now / TICK_H).floor() * TICK_H + TICK_H;
    rs.talk = None;
    rs.version += 1;
}

pub fn register(app: &mut App) {
    app.init_resource::<Rumours>();
    app.register_api(
        "story.rumour",
        "Words going round: what people say of a deed, passed on each quarter hour to those \
         they meet and changed in the telling (detail dropped, the striking part grown, a \
         grudge putting it on someone). {act: \"start\", id, title, about, by (who puts it \
         about), holders: [...], levels: [\"most detail\", ..., \"the core\"], hard: [...], \
         amount, crime, what, victim, place, hour, lie, good, fame_n, grudges: [{who, \
         against, why}]} starts one; {act: \"listen\" | \"asked\" | \"right\" | \"tell\", who} \
         the player hears, asks who told, sets right, or tells; {act: \"expose\", guard} shows \
         the reeve it came from spite; {act: \"home\", who, home} a household (when NPC AI's \
         residents don't say); {act: \"pass\", hours} waits that long (the words go round as \
         it passes). Returns the words and notes.",
        r#"{"act": "asked", "who": "Hild Saddler"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Rumours::default);
            let out = match s("act").as_str() {
                "start" => start_json(world, &args)?,
                "listen" => listen(world, &s("who")),
                "asked" => asked(world, &s("who")),
                "right" => set_right(world, &s("who")),
                "tell" => tell_it(world, &s("who")),
                "expose" => expose(world, &s("guard")),
                "home" => {
                    let (who, home) = (s("who"), s("home"));
                    world.resource_mut::<Rumours>().homes.insert(who, home);
                    json!({"ok": true})
                }
                "pass" => {
                    // Time passed now, the words passed on as it goes (an editor's or a
                    // test's fast-forward: the game's wait, caught up next frame).
                    let hours = args["hours"].as_f64().unwrap_or(1.0).max(0.0);
                    crate::quest_world::wait_hours(world, hours);
                    json!({"ok": true, "hours": hours})
                }
                "" => json!({"ok": true}),
                other => return Err(format!("story.rumour: no act \"{other}\"")),
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
