//! Bones at the inns' tables (Round 62, research §67). The RPG has Bones, the push-your-luck
//! dice game at the inns' tables (`dice_won` / `dice_lost`: the other's record, the room, the
//! stake). This is what the Valley makes of a game of dice:
//!
//! * **The book of games.** Every game the player plays: with whom, at which table, for how
//!   much, won or lost. A run of losses to one player ([`BonesDefs::run`] in a row) is talked
//!   about at the table, and starts A Run of Luck.
//! * **The crooked pair.** London's letter-books are full of the same trick (1311, 1376, 1382):
//!   a friendly one meets a stranger and brings them to a house where a partner plays them
//!   with false dice. In the Valley a carter greets strangers and brings them to a cook's
//!   table at Halfbell's, and one of the cook's dice comes up one more than it should (the
//!   RPG loads it through `rpg.dice_load` when it has it; the story keeps its own note).
//! * **Try the dice.** Dice taken off a player (seized by the watch on a run of losses or a
//!   refusal to show them, or lifted) are tried: each of the six thrown [`BonesDefs::try_n`]
//!   times and the ones counted. A die that shows a one two times in five is false; a fair one
//!   shows it about one time in six.
//! * **The sentence** (Richard Scot, 1382): at the reeve's noon court, every chit the cheat
//!   won off the player paid back, an hour in the pillory three days running with the false
//!   dice hung round their neck, barred from the Valley's tables a fortnight; the friendly one
//!   who brought the stranger named and amerced. Fair dice: the accuser has called an honest
//!   player a cheat in front of the table.
//! * **The servant's dice** (Statute of Cambridge, 1388: servants and labourers to the butts on
//!   holy days, not at the dice): a hired hand at the bones in the master's hours on a working
//!   day is told of to the master, who has a word. Twice, and the master has had enough.
//!
//! The places files' `bones`: the `tables` (room, keeper, words), the `crooked` (the dicer,
//! their dice record, the taker who brings them strangers, the table, how loaded the one die
//! is), the `servants` (origins, master, working hours, free days), the `court` place, the
//! `reeve` and the `watch`. The lines are in `bones.yarn` (STAND-IN). Facts: `bones_played`,
//! `bones_games`, `bones_hailed`, `bones_brought`, `bones_run`, `bones_refused`,
//! `bones_dice_taken`, `bones_dice_false`, `bones_dice_fair`, `bones_charged`,
//! `bones_sentenced`, `bones_paid_back`, `bones_taker_named`, `bones_master_heard`,
//! `bones_promised`, `bones_master_twice`. Save key "bones".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, hour_words, name_of, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, errand, give, hour_of, slug, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const BONES_FILE: &str = "dialogue/shared/bones";
/// Barks are this far apart (real seconds).
pub const SAY_S: f64 = 2.6;
/// The taker greets a stranger this near (metres).
pub const HAIL_M: f64 = 8.0;
/// The master has their word when the player comes this near.
pub const MASTER_M: f64 = 6.0;
/// Losses in a row to one player that make a run, when the places file gives none.
pub const RUN: u32 = 3;
/// Each die is thrown this often when tried, when the places file gives none.
pub const TRY_N: u32 = 30;
/// The first stake the taker stands a stranger (chits).
pub const FIRST_STAKE: u64 = 5;
/// The noon court: its hour, how long after the charge at least, how near the accuser stands.
pub const COURT_HOUR: f64 = 12.0;
pub const COURT_AFTER_H: f64 = 3.0;
pub const AT_COURT_M: f64 = 12.0;
/// Those named come to the court this long before it sits.
pub const SUMMON_H: f64 = 1.0;
/// Days in the pillory, an hour each (Richard Scot's three).
pub const PILLORY_DAYS: u32 = 3;
/// Days barred from the tables.
pub const BAR_DAYS: f64 = 14.0;
/// A promise to the master kept this long (game hours) is kept.
pub const KEPT_H: f64 = 168.0;
/// What the taker is amerced (chits, to the reeve).
pub const TAKER_FINE: u64 = 6;
const KEEP: usize = 24;
const GAMES: usize = 40;

// ------------------------------------------------------------------------- the places files

/// A table where Bones is played: its room (a place id, as the RPG's dice records name it),
/// who keeps it, and its words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableDef {
    pub place: String,
    pub keeper: String,
    pub words: String,
}

/// A crooked pair: the dicer (their name, and their dice record), the taker who brings them
/// strangers, the table they play at, how loaded their one die is (the chance it lands a one),
/// and the dice in words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrookedDef {
    pub dicer: String,
    pub record: String,
    pub taker: String,
    pub table: String,
    pub loaded: f64,
    pub words: String,
}

/// Hired hands: who counts as one (origins), their master, the master's hours and the days
/// that are their own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServantDef {
    pub origins: Vec<String>,
    pub master: String,
    pub from_h: f64,
    pub to_h: f64,
    pub free_days: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BonesDefs {
    pub tables: Vec<TableDef>,
    pub crooked: Vec<CrookedDef>,
    pub servants: ServantDef,
    pub court: String,
    pub reeve: String,
    pub watch: String,
    pub run: u32,
    pub try_n: u32,
}

impl BonesDefs {
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.crooked.is_empty()
    }

    pub fn extend(&mut self, o: BonesDefs) {
        self.tables.extend(o.tables);
        self.crooked.extend(o.crooked);
        if !o.servants.master.is_empty() {
            self.servants = o.servants;
        }
        for (mine, theirs) in [
            (&mut self.court, o.court),
            (&mut self.reeve, o.reeve),
            (&mut self.watch, o.watch),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        if o.run > 0 {
            self.run = o.run;
        }
        if o.try_n > 0 {
            self.try_n = o.try_n;
        }
    }

    /// The table a room is (or is in).
    pub fn table(&self, room: &str) -> Option<&TableDef> {
        if room.is_empty() {
            return None;
        }
        self.tables
            .iter()
            .find(|t| room == t.place || room.starts_with(&format!("{}.", t.place)))
            .or_else(|| {
                self.tables
                    .iter()
                    .find(|t| t.place.starts_with(&format!("{room}.")))
            })
    }

    pub fn crooked_of(&self, dicer: &str) -> Option<&CrookedDef> {
        self.crooked.iter().find(|c| c.dicer == dicer)
    }

    pub fn runs(&self) -> u32 {
        if self.run > 0 { self.run } else { RUN }
    }

    pub fn tries(&self) -> u32 {
        if self.try_n > 0 { self.try_n } else { TRY_N }
    }

    /// Ones in a trial that make a die false: two in five.
    pub fn false_at(&self) -> u32 {
        (self.tries() * 2).div_ceil(5)
    }

    fn reeve(&self) -> String {
        if self.reeve.is_empty() {
            "Aldous Penn".into()
        } else {
            self.reeve.clone()
        }
    }

    fn court(&self) -> String {
        if self.court.is_empty() {
            "village.cross".into()
        } else {
            self.court.clone()
        }
    }
}

fn defs(world: &World) -> BonesDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.bones.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------ the state

/// A game the player played.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub id: u32,
    /// Who with (a name), and their dice record.
    pub with: String,
    pub record: String,
    /// The table's room, and its words.
    pub table: String,
    pub words: String,
    pub stake: u64,
    pub won: bool,
    /// When (game hours).
    pub h: f64,
    /// Their dice were false then.
    pub crooked: bool,
    /// Who brought the player to the table, if a taker did.
    pub brought_by: String,
    /// Played in the master's hours on a working day.
    pub servant: bool,
    /// Paid back by the court.
    pub paid_back: bool,
}

/// A trial of a player's dice: who threw them, how many times each, the ones each showed,
/// and which die (0-based) showed false, if any (it stood out twice).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trial {
    pub by: String,
    pub n: u32,
    pub ones: Vec<u32>,
    pub false_die: Option<usize>,
    /// The false die's ones when it was thrown again.
    pub again: u32,
    pub h: f64,
}

impl Trial {
    pub fn verdict(&self) -> &'static str {
        if self.false_die.is_some() {
            "false"
        } else {
            "fair"
        }
    }
}

/// A player's dice as the story knows them: taken off them (by whom, how), tried, charged,
/// heard at the court, in the pillory, barred.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dicer {
    pub who: String,
    /// How loaded their one die is now (0 fair).
    pub loaded: f64,
    /// They wouldn't show their dice to the player.
    pub refused: bool,
    /// The player's eye caught one of their dice landing a one too often (the RPG's
    /// dice_noticed).
    pub noticed: bool,
    pub taken: bool,
    /// Who holds the dice now (the watch, "you"), and how they came by them: seized, lifted,
    /// shown.
    pub held_by: String,
    pub how: String,
    pub trial: Option<Trial>,
    pub charged: bool,
    pub court_h: f64,
    pub summoned: bool,
    pub heard: bool,
    /// Chits paid back to the player by the court.
    pub paid_back: u64,
    pub pillory_left: u32,
    pub pillory_next_h: f64,
    pub barred_until: f64,
}

/// A taker brought the player to a table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Brought {
    pub taker: String,
    pub dicer: String,
    pub table: String,
    pub h: f64,
    /// Named at the court.
    pub named: bool,
}

/// A bark to be said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bones {
    pub games: Vec<Game>,
    pub dicers: Vec<Dicer>,
    pub brought: Option<Brought>,
    pub hailed: bool,
    /// The players the player had a run of losses to.
    pub runs: Vec<String>,
    /// The master has heard (and had their word), the player promised, and played again.
    pub master_pending: bool,
    pub master_heard: bool,
    pub promised: bool,
    pub promised_h: f64,
    pub master_twice: bool,
    /// A week kept since the promise.
    pub kept: bool,
    /// The dicer the court is hearing (or last heard).
    pub court: String,
    pub next_id: u32,
    pub notes: Vec<String>,
    /// The RPG was told how loaded each crooked dicer's die is.
    pub loads_sent: bool,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub saying: bool,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    /// No court, no pillory days, no master's word by themselves (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Clone for Bones {
    fn clone(&self) -> Self {
        Bones {
            games: self.games.clone(),
            dicers: self.dicers.clone(),
            brought: self.brought.clone(),
            hailed: self.hailed,
            runs: self.runs.clone(),
            master_pending: self.master_pending,
            master_heard: self.master_heard,
            promised: self.promised,
            promised_h: self.promised_h,
            master_twice: self.master_twice,
            kept: self.kept,
            court: self.court.clone(),
            next_id: self.next_id,
            notes: self.notes.clone(),
            loads_sent: self.loads_sent,
            queue: self.queue.clone(),
            next_say: self.next_say,
            saying: self.saying,
            cursor: MessageCursor::default(),
            quiet: self.quiet,
            version: self.version,
        }
    }
}

impl Bones {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn dicer(&self, who: &str) -> Option<&Dicer> {
        self.dicers.iter().find(|d| d.who == who)
    }

    fn dicer_mut(&mut self, who: &str, loaded: f64) -> &mut Dicer {
        if let Some(i) = self.dicers.iter().position(|d| d.who == who) {
            return &mut self.dicers[i];
        }
        self.dicers.push(Dicer {
            who: who.into(),
            loaded,
            ..Default::default()
        });
        self.dicers.last_mut().expect("just pushed")
    }

    /// Losses in a row to `who`, counting back from their last game with the player.
    pub fn lost_in_a_row(&self, who: &str) -> u32 {
        self.games
            .iter()
            .rev()
            .filter(|g| g.with == who)
            .take_while(|g| !g.won)
            .count() as u32
    }

    /// Chits the player lost to `who` (not paid back).
    pub fn lost_to(&self, who: &str) -> u64 {
        self.games
            .iter()
            .filter(|g| g.with == who && !g.won && !g.paid_back)
            .map(|g| g.stake)
            .sum()
    }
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
    let mut b = world.resource_mut::<Bones>();
    for s in says {
        if !s.owner.is_empty() {
            b.queue.push(s);
        }
    }
    b.next_say = b.next_say.max(real);
    b.version += 1;
}

fn say(owner: &str, node: &str) -> Say {
    Say {
        owner: owner.into(),
        node: node.into(),
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let b = world.resource::<Bones>();
        if b.queue.is_empty() {
            if b.saying && real >= b.next_say {
                drop_saying(world);
            }
            return;
        }
        if real < b.next_say {
            return;
        }
        b.queue[0].clone()
    };
    {
        let mut b = world.resource_mut::<Bones>();
        b.queue.remove(0);
        b.next_say = real + SAY_S;
        b.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": BONES_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

/// The court said: those summoned back to their day, the sentence's pillory begun.
fn drop_saying(world: &mut World) {
    let who = {
        let mut b = world.resource_mut::<Bones>();
        b.saying = false;
        b.version += 1;
        b.court.clone()
    };
    let d = defs(world);
    let mut back = vec![d.watch.clone()];
    if let Some(br) = world.resource::<Bones>().brought.clone() {
        back.push(br.taker);
    }
    for w in back {
        if !w.is_empty() {
            dismiss(world, &w);
        }
    }
    if !who.is_empty()
        && world
            .resource::<Bones>()
            .dicer(&who)
            .is_some_and(|x| !x.heard)
    {
        dismiss(world, &who);
    }
}

/// A small sure dice of its own (splitmix64), so a trial of the same dice on the same day
/// throws the same.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in [0, 1).
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A face, 1 to 6; the loaded die lands a one with chance `loaded` first.
    fn face(&mut self, loaded: f64) -> u8 {
        if loaded > 0.0 && self.f() < loaded {
            return 1;
        }
        1 + (self.f() * 6.0).min(5.999) as u8
    }
}

fn seed_of(who: &str, day: i64) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in who.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(1099511628211);
    }
    h ^ (day as u64).wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// Throws a player's six dice `n` times each (the first carries the load) and counts the ones.
/// A die that stands out is thrown `n` times again, and is false only if it does it twice (a
/// fair die can have a lucky run once; twice in a row, hardly ever).
pub fn throw_trial(who: &str, day: i64, loaded: f64, n: u32, false_at: u32) -> Trial {
    let mut rng = Rng::new(seed_of(who, day));
    let load_of = |die: usize| if die == 0 { loaded } else { 0.0 };
    let ones: Vec<u32> = (0..6)
        .map(|die| (0..n).filter(|_| rng.face(load_of(die)) == 1).count() as u32)
        .collect();
    let mut odd: Vec<usize> = (0..6).filter(|i| ones[*i] >= false_at).collect();
    odd.sort_by_key(|i| std::cmp::Reverse(ones[*i]));
    let mut false_die = None;
    let mut again = 0;
    for i in odd {
        let k = (0..n).filter(|_| rng.face(load_of(i)) == 1).count() as u32;
        if k >= false_at {
            false_die = Some(i);
            again = k;
            break;
        }
    }
    Trial {
        by: String::new(),
        n,
        ones,
        false_die,
        again,
        h: 0.0,
    }
}

/// The name of whoever the RPG's game says the player played: the body, else the crooked
/// pair's record, else the RPG's dice records, else the record id.
fn dicer_name(world: &mut World, target: Option<Entity>, record: &str) -> String {
    if let Some(e) = target {
        let n = name_of(world, e);
        if !n.is_empty() {
            return n;
        }
    }
    let d = defs(world);
    if let Some(c) = d.crooked.iter().find(|c| c.record == record) {
        return c.dicer.clone();
    }
    if has_api(world, "rpg.dice")
        && let Ok(v) = call_api(world, "rpg.dice", json!({}))
        && let Some(p) = v["players"]
            .as_array()
            .and_then(|l| l.iter().find(|p| p["id"].as_str() == Some(record)))
        && let Some(n) = p["name"].as_str()
    {
        return n.to_string();
    }
    record.to_string()
}

/// Today's weekday name (fish.rs reads the RPG's calendar).
fn weekday(world: &mut World) -> String {
    crate::fish::weekday(world)
}

/// The player is a stranger nobody has received yet.
fn stranger(world: &World) -> bool {
    world
        .get_resource::<crate::stranger::Strangers>()
        .is_some_and(|s| s.stranger && !s.received)
        || fact(world, "stranger").and_then(|v| v.as_f64()) == Some(1.0)
}

/// Whether the player is a hired hand in the master's hours on a working day now.
fn in_masters_hours(world: &mut World) -> bool {
    let d = defs(world).servants;
    if d.master.is_empty() {
        return false;
    }
    let origin = fact(world, "origin")
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    if !d.origins.contains(&origin) {
        return false;
    }
    let today = weekday(world);
    if d.free_days.contains(&today) {
        return false;
    }
    let h = hour_of(game_hours(world));
    let (from, to) = if d.to_h > d.from_h {
        (d.from_h, d.to_h)
    } else {
        (6.0, 18.0)
    };
    h >= from && h < to
}

/// Tells the RPG how loaded a player's die is (`rpg.dice_load`, when it has it).
fn send_load(world: &mut World, record: &str, loaded: f64) {
    if record.is_empty() || !has_api(world, "rpg.dice_load") {
        return;
    }
    let l = if loaded > 0.0 {
        json!(loaded)
    } else {
        Json::Null
    };
    let _ = call_api(world, "rpg.dice_load", json!({"id": record, "loaded": l}));
}

fn court_place(world: &mut World, d: &BonesDefs) -> Option<DVec3> {
    world
        .get_resource::<BonesPlaces>()
        .and_then(|p| p.court)
        .or_else(|| place_at(world, &d.court()))
}

/// The next noon at least `after` hours from `now`.
fn next_noon(now: f64, after: f64) -> f64 {
    let mut day = day_of(now + after);
    loop {
        let t = day as f64 * 24.0 + COURT_HOUR;
        if t >= now + after {
            return t;
        }
        day += 1;
    }
}

// ------------------------------------------------------------------------------ the games

/// A game the RPG played (or the editor's shots write): the book takes it down.
pub fn played(world: &mut World, with: &str, record: &str, room: &str, stake: u64, won: bool) {
    let d = defs(world);
    let now = game_hours(world);
    let servant = in_masters_hours(world);
    let table = d.table(room).cloned().unwrap_or_default();
    let crooked = d.crooked_of(with).cloned();
    let (run, n, lost_now) = {
        let mut b = world.resource_mut::<Bones>();
        let loaded = crooked.as_ref().map_or(0.0, |c| c.loaded);
        let dicer = b.dicer_mut(with, loaded);
        let is_crooked = !dicer.taken && dicer.loaded > 0.0;
        let brought_by = b
            .brought
            .as_ref()
            .filter(|br| br.dicer == with)
            .map(|br| br.taker.clone())
            .unwrap_or_default();
        let id = b.next_id;
        b.next_id += 1;
        b.games.push(Game {
            id,
            with: with.into(),
            record: record.into(),
            table: if table.place.is_empty() {
                room.into()
            } else {
                table.place.clone()
            },
            words: table.words.clone(),
            stake,
            won,
            h: now,
            crooked: is_crooked,
            brought_by,
            servant,
            paid_back: false,
        });
        if b.games.len() > GAMES {
            b.games.remove(0);
        }
        let line = if won {
            format!("won {stake} chits off {with} at the bones")
        } else {
            format!("lost {stake} chits to {with} at the bones")
        };
        b.note(line);
        let in_a_row = b.lost_in_a_row(with);
        let run = !won && in_a_row >= d.runs() && !b.runs.iter().any(|r| r == with);
        if run {
            b.runs.push(with.into());
        }
        (run, b.games.len(), b.lost_to(with))
    };
    set_fact(world, "bones_played", json!(true));
    set_fact(world, "bones_games", json!(n));
    set_fact(
        world,
        &format!("bones_lost_{}", slug(with)),
        json!(lost_now),
    );
    if run {
        set_fact(world, "bones_run", json!(with));
        world.resource_mut::<Bones>().note(format!(
            "{} games straight to {with}: {lost_now} chits",
            d.runs()
        ));
        if !table.keeper.is_empty() && table.keeper != with {
            queue(world, vec![say(&table.keeper, "KeeperLuck")]);
        }
        quest_event(
            world,
            "bones_run",
            with,
            json!({"dicer": with, "keeper": table.keeper, "lost": lost_now}),
        );
    }
    if servant {
        let mut b = world.resource_mut::<Bones>();
        // Heard of the first time, or of a second after the promise.
        if !b.master_heard || (b.promised && !b.master_twice && !b.kept) {
            b.master_pending = true;
        }
    }
}

// --------------------------------------------------------------------------- the crooked

/// The taker greets a stranger near them, once.
fn hail_step(world: &mut World) {
    if world.resource::<Bones>().hailed || !stranger(world) {
        return;
    }
    let d = defs(world);
    let Some(me) = player(world).and_then(|e| pos_of(world, e)) else {
        return;
    };
    for c in d.crooked {
        if c.taker.is_empty() || !alive(world, &c.taker) {
            continue;
        }
        if let Some(at) = where_is(world, &c.taker)
            && flat(at, me) <= HAIL_M
        {
            world.resource_mut::<Bones>().hailed = true;
            set_fact(world, "bones_hailed", json!(true));
            queue(world, vec![say(&c.taker, "TakerHail")]);
            return;
        }
    }
}

/// The taker brings the player to their partner's table, and stands them a first stake.
pub fn bring(world: &mut World, taker: &str) -> Result<Brought, String> {
    let d = defs(world);
    let c = d
        .crooked
        .iter()
        .find(|c| c.taker == taker || taker.is_empty())
        .cloned()
        .ok_or("They've no table to bring you to.")?;
    if world.resource::<Bones>().brought.is_some() {
        return Err("brought".into());
    }
    let now = game_hours(world);
    let table = d
        .table(&c.table)
        .map(|t| t.words.clone())
        .unwrap_or_else(|| c.table.clone());
    let br = Brought {
        taker: c.taker.clone(),
        dicer: c.dicer.clone(),
        table: c.table.clone(),
        h: now,
        named: false,
    };
    {
        let mut b = world.resource_mut::<Bones>();
        b.brought = Some(br.clone());
        b.note(format!(
            "{} brought you to {}'s game at {table}, and stood you {FIRST_STAKE} chits",
            c.taker, c.dicer
        ));
    }
    give(world, FIRST_STAKE);
    set_fact(world, "bones_brought", json!(true));
    quest_event(
        world,
        "bones_brought",
        &c.taker,
        json!({"taker": c.taker, "dicer": c.dicer, "table": c.table}),
    );
    Ok(br)
}

/// The player asks to see a player's dice. A cheat won't show them; an honest player hands
/// them over and the player throws them (they're fair).
pub fn ask_dice(world: &mut World, who: &str) -> Result<Trial, String> {
    let d = defs(world);
    let loaded = d.crooked_of(who).map_or(0.0, |c| c.loaded);
    let now = game_hours(world);
    let (crooked, held) = {
        let mut b = world.resource_mut::<Bones>();
        let x = b.dicer_mut(who, loaded);
        (x.loaded > 0.0 && !x.taken, x.taken)
    };
    if held {
        return Err("taken".into());
    }
    if crooked {
        {
            let mut b = world.resource_mut::<Bones>();
            b.dicer_mut(who, loaded).refused = true;
            b.note(format!("{who} wouldn't let you see their dice"));
        }
        set_fact(world, "bones_refused", json!(who));
        return Err("refused".into());
    }
    let mut t = throw_trial(who, day_of(now), 0.0, d.tries(), d.false_at());
    t.by = PLAYER.into();
    t.h = now;
    {
        let mut b = world.resource_mut::<Bones>();
        let x = b.dicer_mut(who, 0.0);
        x.how = "shown".into();
        x.trial = Some(t.clone());
        b.note(format!(
            "{who} showed you their dice: {} throws each, none false",
            t.n
        ));
    }
    set_fact(world, "bones_dice_fair", json!(who));
    quest_event(world, "bones_dice_fair", who, json!({"dicer": who}));
    Ok(t)
}

/// The RPG's dice_noticed: the player's eye caught one of `who`'s dice landing a one too often.
/// A cause for the watch, as a run of losses is.
pub fn notice(world: &mut World, who: &str) {
    if who.is_empty() {
        return;
    }
    let loaded = defs(world).crooked_of(who).map_or(0.0, |c| c.loaded);
    {
        let mut b = world.resource_mut::<Bones>();
        let x = b.dicer_mut(who, loaded);
        if x.noticed || x.taken {
            return;
        }
        x.noticed = true;
        b.note(format!("you saw one of {who}'s dice come up one too often"));
    }
    set_fact(world, "bones_noticed", json!(who));
}

/// Why the watch would seize a player's dice: a run of losses to them, the player saw a die
/// land a one too often, or they wouldn't show them ("" no cause).
pub fn cause(world: &World, who: &str) -> &'static str {
    let Some(b) = world.get_resource::<Bones>() else {
        return "";
    };
    if b.dicer(who)
        .is_some_and(|d| d.taken || d.trial.as_ref().is_some_and(|t| t.false_die.is_none()))
    {
        return "";
    }
    if b.runs.iter().any(|r| r == who) {
        "run"
    } else if b.dicer(who).is_some_and(|d| d.noticed) {
        "noticed"
    } else if b.dicer(who).is_some_and(|d| d.refused) {
        "refused"
    } else {
        ""
    }
}

/// The one the player has cause against, if any: the last run, else a refusal.
fn cause_against(world: &World) -> String {
    let Some(b) = world.get_resource::<Bones>() else {
        return String::new();
    };
    b.runs
        .iter()
        .rev()
        .chain(
            b.dicers
                .iter()
                .filter(|d| d.noticed || d.refused)
                .map(|d| &d.who),
        )
        .find(|w| !cause(world, w).is_empty())
        .cloned()
        .unwrap_or_default()
}

/// Dice taken off a player: `seized` by the watch (on a cause), or `lifted` by the player.
pub fn take(world: &mut World, who: &str, how: &str, by: &str) -> Result<(), String> {
    let d = defs(world);
    if how == "seized" && cause(world, who).is_empty() {
        return Err("no_cause".into());
    }
    let c = d.crooked_of(who).cloned();
    let loaded = c.as_ref().map_or(0.0, |c| c.loaded);
    {
        let mut b = world.resource_mut::<Bones>();
        let x = b.dicer_mut(who, loaded);
        if x.taken {
            return Err("taken".into());
        }
        x.taken = true;
        x.how = how.into();
        x.held_by = if by.is_empty() {
            PLAYER.into()
        } else {
            by.into()
        };
        let line = match how {
            "seized" => format!("{} had the dice off {who}", x.held_by),
            _ => format!("you lifted {who}'s dice"),
        };
        b.note(line);
    }
    // Off the table: their game is as fair as anyone's now.
    if let Some(c) = c {
        send_load(world, &c.record, 0.0);
    }
    set_fact(world, "bones_dice_taken", json!(who));
    Ok(())
}

/// Dice that were taken tried: each thrown `try_n` times, the ones counted. False, the one
/// who tried them can charge their owner; fair, they go back.
pub fn try_dice(world: &mut World, who: &str, by: &str) -> Result<Trial, String> {
    let d = defs(world);
    let now = game_hours(world);
    let (loaded, taken) = world
        .resource::<Bones>()
        .dicer(who)
        .map(|x| (x.loaded, x.taken))
        .unwrap_or((0.0, false));
    if !taken {
        return Err("not_taken".into());
    }
    let mut t = throw_trial(who, day_of(now), loaded, d.tries(), d.false_at());
    t.by = if by.is_empty() {
        PLAYER.into()
    } else {
        by.into()
    };
    t.h = now;
    let verdict = t.verdict();
    {
        let mut b = world.resource_mut::<Bones>();
        let x = b.dicer_mut(who, loaded);
        x.trial = Some(t.clone());
        if verdict == "fair" {
            x.taken = false;
            x.held_by.clear();
        }
        let line = match t.false_die {
            Some(i) => format!(
                "{} threw {who}'s dice {} times each: die {} came up one {} times",
                who_words(&t.by),
                t.n,
                i + 1,
                t.ones[i]
            ),
            None => format!(
                "{} threw {who}'s dice {} times each: fair",
                who_words(&t.by),
                t.n
            ),
        };
        b.note(line);
    }
    if verdict == "false" {
        set_fact(world, "bones_dice_false", json!(who));
        quest_event(world, "bones_dice_false", who, json!({"dicer": who}));
    } else {
        set_fact(world, "bones_dice_fair", json!(who));
        quest_event(world, "bones_dice_fair", who, json!({"dicer": who}));
    }
    Ok(t)
}

/// A player whose dice were tried false charged before the reeve's next noon court.
pub fn charge(world: &mut World, who: &str) -> Result<f64, String> {
    let now = game_hours(world);
    let watch = defs(world).watch;
    let ok = world
        .resource::<Bones>()
        .dicer(who)
        .and_then(|x| x.trial.as_ref())
        .is_some_and(|t| t.false_die.is_some());
    if !ok {
        return Err("no_proof".into());
    }
    let at = next_noon(now, COURT_AFTER_H);
    {
        let mut b = world.resource_mut::<Bones>();
        let x = b.dicer_mut(who, 0.0);
        if x.charged {
            return Err("charged".into());
        }
        x.charged = true;
        if !watch.is_empty() {
            x.held_by = watch;
        }
        x.court_h = at;
        x.summoned = false;
        b.note(format!(
            "{who} charged with false dice: the reeve's court, {}",
            hour_words(hour_of(at))
        ));
    }
    set_fact(world, "bones_charged", json!(who));
    Ok(at)
}

/// The watch seizes the dice, tries them on the table, and charges their owner if false.
pub fn seize(world: &mut World, who: &str, by: &str) -> Result<Trial, String> {
    take(world, who, "seized", by)?;
    let t = try_dice(world, who, by)?;
    if t.false_die.is_some() {
        charge(world, who)?;
    }
    Ok(t)
}

fn who_words(who: &str) -> String {
    if who == PLAYER {
        "you".into()
    } else {
        who.to_string()
    }
}

// ------------------------------------------------------------------------------- the court

fn court_step(world: &mut World) {
    if world.resource::<Bones>().saying {
        return;
    }
    let now = game_hours(world);
    let d = defs(world);
    let due: Vec<Dicer> = world
        .resource::<Bones>()
        .dicers
        .iter()
        .filter(|x| x.charged && !x.heard)
        .cloned()
        .collect();
    let Some(at) = court_place(world, &d) else {
        return;
    };
    for x in due {
        if !x.summoned && now >= x.court_h - SUMMON_H {
            errand(world, &x.who, at, "bones_court", 2.0);
            if !d.watch.is_empty() {
                errand(world, &d.watch, at, "bones_court", 2.0);
            }
            if let Some(by) = x.trial.as_ref().map(|t| t.by.clone())
                && by != PLAYER
                && by != d.watch
            {
                errand(world, &by, at, "bones_court", 2.5);
            }
            if let Some(br) = world.resource::<Bones>().brought.clone()
                && br.dicer == x.who
            {
                errand(world, &br.taker, at, "bones_court", 2.5);
            }
            let mut b = world.resource_mut::<Bones>();
            if let Some(y) = b.dicers.iter_mut().find(|y| y.who == x.who) {
                y.summoned = true;
            }
            b.version += 1;
        }
        if now < x.court_h {
            continue;
        }
        let me = player(world).and_then(|e| pos_of(world, e));
        if me.is_none_or(|p| flat(p, at) > AT_COURT_M) {
            // The accuser not there: the next noon.
            if now >= x.court_h + 1.0 {
                let next = next_noon(now, COURT_AFTER_H);
                let mut b = world.resource_mut::<Bones>();
                if let Some(y) = b.dicers.iter_mut().find(|y| y.who == x.who) {
                    y.court_h = next;
                    y.summoned = false;
                }
                b.note(format!(
                    "you weren't at the court; {} answers the next noon",
                    x.who
                ));
            }
            continue;
        }
        hear(world, &x.who);
        return;
    }
}

/// The reeve hears the charge: the dice's trial, the sentence, the taker named.
pub fn hear(world: &mut World, who: &str) {
    let d = defs(world);
    let now = game_hours(world);
    let reeve = d.reeve();
    let x = world
        .resource::<Bones>()
        .dicer(who)
        .cloned()
        .unwrap_or_default();
    let trier = x
        .trial
        .as_ref()
        .map(|t| t.by.clone())
        .filter(|b| b != PLAYER)
        .unwrap_or_else(|| d.watch.clone());
    let taker = world
        .resource::<Bones>()
        .brought
        .clone()
        .filter(|br| br.dicer == who && !br.named)
        .map(|br| br.taker);
    let back = world.resource::<Bones>().lost_to(who);
    {
        let mut b = world.resource_mut::<Bones>();
        b.court = who.into();
        b.saying = true;
        for g in b.games.iter_mut().filter(|g| g.with == who && !g.won) {
            g.paid_back = true;
        }
        if let Some(y) = b.dicers.iter_mut().find(|y| y.who == who) {
            y.heard = true;
            y.paid_back = back;
            y.pillory_left = PILLORY_DAYS;
            y.pillory_next_h = now;
            y.barred_until = now + BAR_DAYS * 24.0;
        }
        if let Some(br) = b.brought.as_mut().filter(|br| br.dicer == who) {
            br.named = true;
        }
        b.note(format!(
            "{who} found to play false dice: {back} chits paid back to you, the pillory {PILLORY_DAYS} days with the dice round their neck, barred from the tables a fortnight"
        ));
    }
    if back > 0 {
        give(world, back);
    }
    let mut says = vec![
        say(&reeve, "CourtOpens"),
        say(&trier, "CourtTrial"),
        say(who, "CourtDicer"),
        say(&reeve, "CourtSentence"),
    ];
    if let Some(t) = &taker {
        says.push(say(&reeve, "CourtTaker"));
        says.push(say(t, "TakerNamed"));
    }
    queue(world, says);
    set_fact(world, "bones_sentenced", json!(who));
    set_fact(world, "bones_paid_back", json!(back));
    if has_api(world, "rpg.dice_bar")
        && let Some(c) = d.crooked_of(who)
    {
        let _ = call_api(
            world,
            "rpg.dice_bar",
            json!({"id": c.record, "days": BAR_DAYS, "why": "false dice"}),
        );
    }
    let words = d
        .crooked_of(who)
        .map(|c| c.words.clone())
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "false dice".into());
    crate::rumour::court_word(
        world,
        format!("false_dice_{}", slug(who)),
        "false_dice",
        who,
        &words,
        d.court(),
        &[reeve.clone(), trier.clone()],
    );
    if let Some(t) = taker {
        world.resource_mut::<Bones>().note(format!(
            "{t} named for bringing you to {who}'s table: {TAKER_FINE} chits"
        ));
        set_fact(world, "bones_taker_named", json!(t));
        crate::rumour::court_word(
            world,
            format!("taker_up_{}", slug(&t)),
            "taker_up",
            &t,
            who,
            d.court(),
            std::slice::from_ref(&reeve),
        );
        quest_event(
            world,
            "bones_taker_named",
            &t,
            json!({"taker": t, "dicer": who}),
        );
    }
    quest_event(
        world,
        "bones_sentenced",
        who,
        json!({"dicer": who, "back": back}),
    );
}

/// The sentence's pillory: an hour a day, three days running, from the court's hour.
fn pillory_step(world: &mut World) {
    if world.resource::<Bones>().saying {
        return;
    }
    let now = game_hours(world);
    let due: Vec<String> = world
        .resource::<Bones>()
        .dicers
        .iter()
        .filter(|x| x.heard && x.pillory_left > 0 && now >= x.pillory_next_h)
        .map(|x| x.who.clone())
        .collect();
    for who in due {
        if crate::fair::in_pillory(world, &who) {
            continue;
        }
        let d = defs(world);
        let keeper = d
            .crooked_of(&who)
            .and_then(|c| d.table(&c.table))
            .map(|t| t.keeper.clone())
            .unwrap_or_default();
        let jeer: Vec<String> = [keeper, d.watch.clone()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        if crate::fair::pillory_put(world, &who, "false dice", jeer) {
            let mut b = world.resource_mut::<Bones>();
            if let Some(y) = b.dicers.iter_mut().find(|y| y.who == who) {
                y.pillory_left -= 1;
                y.pillory_next_h += 24.0;
                let left = y.pillory_left;
                b.note(format!(
                    "{who} in the pillory with their dice round their neck ({} more days)",
                    left
                ));
            }
        }
    }
}

// ------------------------------------------------------------------------------ the master

fn master_step(world: &mut World) {
    let kept_now = {
        let b = world.resource::<Bones>();
        b.promised && !b.kept && !b.master_twice && game_hours(world) - b.promised_h >= KEPT_H
    };
    if kept_now {
        world.resource_mut::<Bones>().kept = true;
        set_fact(world, "bones_kept", json!(true));
    }
    let pending = world.resource::<Bones>().master_pending;
    if !pending || world.resource::<Bones>().saying {
        return;
    }
    let d = defs(world).servants;
    if d.master.is_empty() || !alive(world, &d.master) {
        return;
    }
    let Some(me) = player(world).and_then(|e| pos_of(world, e)) else {
        return;
    };
    let Some(at) = where_is(world, &d.master) else {
        return;
    };
    if flat(at, me) > MASTER_M {
        return;
    }
    let (heard, promised) = {
        let b = world.resource::<Bones>();
        (b.master_heard, b.promised)
    };
    {
        let mut b = world.resource_mut::<Bones>();
        b.master_pending = false;
        if !heard {
            b.master_heard = true;
            b.note(format!(
                "{} heard you were at the bones in their hours",
                d.master
            ));
        } else if promised {
            b.master_twice = true;
            b.note(format!(
                "{} heard you were at the bones again, after you promised",
                d.master
            ));
        }
    }
    if !heard {
        set_fact(world, "bones_master_heard", json!(true));
        queue(world, vec![say(&d.master, "MasterHeard")]);
        quest_event(
            world,
            "bones_master_heard",
            &d.master,
            json!({"master": d.master}),
        );
    } else if promised {
        set_fact(world, "bones_master_twice", json!(true));
        queue(world, vec![say(&d.master, "MasterTwice")]);
    }
}

/// The player promises the master to keep off the bones in their hours.
pub fn promise(world: &mut World) -> Result<(), String> {
    let master = defs(world).servants.master;
    let now = game_hours(world);
    {
        let mut b = world.resource_mut::<Bones>();
        if !b.master_heard {
            return Err("not_heard".into());
        }
        b.promised = true;
        b.promised_h = now;
        b.note(format!("you promised {master}: no bones in their hours"));
    }
    set_fact(world, "bones_promised", json!(true));
    Ok(())
}

// ----------------------------------------------------------------------------------- step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Bones::default);
    let d = defs(world);
    if d.is_empty() {
        return;
    }
    if !world.resource::<Bones>().loads_sent && has_api(world, "rpg.dice_load") {
        for c in &d.crooked {
            send_load(world, &c.record, c.loaded);
        }
        world.resource_mut::<Bones>().loads_sent = true;
    }
    let evs: Vec<StoryEvent> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Bones>().cursor);
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Bones>().cursor = cursor;
        evs
    };
    for ev in &evs {
        if ev.kind == "dice_noticed" {
            let who = dicer_name(world, ev.target, &ev.item);
            notice(world, &who);
            continue;
        }
        let won = match ev.kind.as_str() {
            "dice_won" => true,
            "dice_lost" => false,
            _ => continue,
        };
        let me = player(world);
        if ev.actor.is_some() && ev.actor != me {
            continue;
        }
        let with = dicer_name(world, ev.target, &ev.item);
        played(
            world,
            &with,
            &ev.item,
            &ev.place,
            ev.amount.max(0.0) as u64,
            won,
        );
    }
    hail_step(world);
    if !world.resource::<Bones>().quiet {
        court_step(world);
        pillory_step(world);
    }
    master_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("bones", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Bones::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let d = defs(world);
    let b = world.resource::<Bones>().clone();
    let x = b.dicer(&me).cloned();
    match what {
        "is_bones_keeper" => json!(d.tables.iter().any(|t| t.keeper == me)),
        "is_bones_taker" => json!(d.crooked.iter().any(|c| c.taker == me)),
        "is_bones_watch" => json!(!me.is_empty() && d.watch == me),
        "is_bones_master" => json!(!me.is_empty() && d.servants.master == me),
        // Someone who plays Bones: a crooked dicer, someone the player has played, or one of
        // the RPG's dice records.
        "is_bones_dicer" => {
            let known = d.crooked.iter().any(|c| c.dicer == me) || b.dicer(&me).is_some();
            if known {
                return json!(true);
            }
            if has_api(world, "rpg.dice")
                && let Ok(v) = call_api(world, "rpg.dice", json!({}))
                && let Some(l) = v["players"].as_array()
            {
                return json!(l.iter().any(|p| p["name"].as_str() == Some(me.as_str())));
            }
            json!(false)
        }
        "bones_lost_to_me" => json!(b.lost_to(&me)),
        "bones_in_a_row_me" => json!(b.lost_in_a_row(&me)),
        "bones_refused_me" => json!(x.as_ref().is_some_and(|x| x.refused)),
        "dice_taken_me" => json!(x.as_ref().is_some_and(|x| x.taken)),
        "dice_tried_me" => json!(
            x.as_ref()
                .and_then(|x| x.trial.as_ref())
                .map(Trial::verdict)
                .unwrap_or_default()
        ),
        "bones_charged_me" => json!(x.as_ref().is_some_and(|x| x.charged && !x.heard)),
        "bones_sentenced_me" => json!(x.as_ref().is_some_and(|x| x.heard)),
        "bones_cause_me" => json!(cause(world, &me)),
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    let b = world.resource::<Bones>().clone();
    let last_trial = b
        .dicers
        .iter()
        .filter_map(|x| x.trial.as_ref().map(|t| (x.who.clone(), t.clone())))
        .max_by(|a, b| a.1.h.total_cmp(&b.1.h));
    let brought = b.brought.clone().unwrap_or_default();
    let first = d.crooked.first().cloned().unwrap_or_default();
    match what {
        "bones_stranger" => json!(stranger(world)),
        "bones_brought" => json!(b.brought.is_some()),
        "bones_taker" => json!(if brought.taker.is_empty() {
            first.taker
        } else {
            brought.taker
        }),
        "bones_dicer" => json!(if brought.dicer.is_empty() {
            first.dicer
        } else {
            brought.dicer
        }),
        "bones_table_words" => json!(
            d.table(&first.table)
                .map(|t| t.words.clone())
                .unwrap_or_default()
        ),
        "bones_first_stake" => json!(FIRST_STAKE),
        "bones_games" => json!(b.games.len()),
        "bones_last_with" => json!(b.games.last().map(|g| g.with.clone()).unwrap_or_default()),
        "bones_last_won" => json!(b.games.last().is_some_and(|g| g.won)),
        "bones_last_stake" => json!(b.games.last().map_or(0, |g| g.stake)),
        "bones_run_with" => json!(b.runs.last().cloned().unwrap_or_default()),
        "bones_run_n" => json!(d.runs()),
        "bones_run_lost" => json!(b.runs.last().map_or(0, |w| b.lost_to(w))),
        // The one the player has cause against (a run, a refusal) whose dice aren't taken.
        "bones_cause_with" => json!(cause_against(world)),
        // Whose dice the player holds (lifted, untried or tried false and not yet charged).
        "bones_held" => json!(
            b.dicers
                .iter()
                .find(|x| x.taken && x.held_by == PLAYER && !x.charged)
                .map(|x| x.who.clone())
                .unwrap_or_default()
        ),
        "bones_cause" => {
            let w = cause_against(world);
            json!(cause(world, &w))
        }
        "bones_verdict" => json!(
            last_trial
                .as_ref()
                .map(|(_, t)| t.verdict())
                .unwrap_or_default()
        ),
        "bones_tried_who" => json!(
            last_trial
                .as_ref()
                .map(|(w, _)| w.clone())
                .unwrap_or_default()
        ),
        "bones_trial_n" => json!(last_trial.as_ref().map_or(0, |(_, t)| t.n)),
        "bones_trial_die" => json!(
            last_trial
                .as_ref()
                .and_then(|(_, t)| t.false_die)
                .map_or(0, |i| i + 1)
        ),
        "bones_trial_ones" => json!(
            last_trial
                .as_ref()
                .map_or(0, |(_, t)| t.ones.iter().copied().max().unwrap_or(0))
        ),
        // The false die's ones when it was thrown again.
        "bones_trial_again" => json!(last_trial.as_ref().map_or(0, |(_, t)| t.again)),
        // A fair die's ones in the same throws (the most of the rest).
        "bones_trial_fair_ones" => json!(last_trial.as_ref().map_or(0, |(_, t)| {
            t.ones
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != t.false_die)
                .map(|(_, n)| *n)
                .max()
                .unwrap_or(0)
        })),
        "bones_trial_by" => json!(
            last_trial
                .as_ref()
                .map(|(_, t)| who_words(&t.by))
                .unwrap_or_default()
        ),
        "bones_court_due" => json!(
            b.dicers
                .iter()
                .find(|x| x.charged && !x.heard)
                .map(|x| hour_words(hour_of(x.court_h)))
                .unwrap_or_default()
        ),
        "bones_court_who" => json!(b.court),
        "bones_paid_back" => json!(b.dicer(&b.court).map_or(0, |x| x.paid_back)),
        "bones_pillory_days" => json!(PILLORY_DAYS),
        "bones_bar_days" => json!(BAR_DAYS),
        "bones_taker_fine" => json!(TAKER_FINE),
        "bones_taker_named" => json!(b.brought.as_ref().is_some_and(|br| br.named)),
        "bones_master" => json!(d.servants.master),
        "bones_master_heard" => json!(b.master_heard),
        "bones_promised" => json!(b.promised),
        "bones_master_twice" => json!(b.master_twice),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(b) = world.get_resource::<Bones>() else {
        return json!({"games": [], "dicers": [], "notes": []});
    };
    json!({"games": b.games, "dicers": b.dicers, "brought": b.brought, "hailed": b.hailed,
           "runs": b.runs, "master_heard": b.master_heard, "promised": b.promised,
           "master_twice": b.master_twice, "court": b.court, "saying": b.saying,
           "notes": b.notes})
}

/// A save's book of games put back.
pub fn restore(world: &mut World, saved: Bones) {
    let mut b = world.get_resource_or_insert_with(Bones::default);
    let quiet = b.quiet;
    *b = saved;
    b.quiet = quiet;
    b.version += 1;
}

pub fn after_load(world: &mut World) {
    if let Some(mut b) = world.get_resource_mut::<Bones>() {
        b.version += 1;
    }
}

/// Points the editor's shots put in (its yard is not the Valley's).
#[derive(Resource, Clone, Debug, Default)]
pub struct BonesPlaces {
    pub court: Option<DVec3>,
}

pub fn register(app: &mut App) {
    app.init_resource::<Bones>();
    app.register_api(
        "story.bones",
        "Bones at the inns' tables: the book of games, the crooked pair, trying dice. {act: \
         \"played\", with, record?, room?, stake, won} a game written as the RPG's dice_won / \
         dice_lost would (the editor's shots); {act: \"bring\", taker?} the taker brings the \
         player to their partner's table and stands a first stake; {act: \"ask\", who} the \
         player asks to see a player's dice (refused by a cheat; an honest player's are thrown \
         and fair); {act: \"take\", who, how: seized | lifted, by?}; {act: \"try\", who, by?} \
         the taken dice thrown and their ones counted; {act: \"charge\", who} before the next \
         noon court; {act: \"seize\", who, by} the watch takes, tries and charges at once; \
         {act: \"hear\", who} the court now; {act: \"promise\"} to the master; {act: \"noticed\", who} as the RPG's \
         dice_noticed; {act: \"at\", court: \
         [x, y, z]} where the court sits (the editor's yard); {act: \"quiet\", quiet}. Returns the games, dicers, notes.",
        r#"{"act": "seize", "who": "Maddy Croft", "by": "Corran Pike"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Bones::default);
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
            let trial = |t: Trial| json!({"trial": t, "verdict": t.verdict()});
            let out = match s("act").as_str() {
                "played" => {
                    let stake = args["stake"].as_u64().unwrap_or(10);
                    let won = args["won"].as_bool().unwrap_or(false);
                    played(world, &s("with"), &s("record"), &s("room"), stake, won);
                    json!({"ok": true})
                }
                "bring" => res(bring(world, &s("taker")).map(|b| json!({"brought": b}))),
                "ask" => res(ask_dice(world, &s("who")).map(trial)),
                "take" => {
                    let how = if s("how").is_empty() {
                        "lifted".to_string()
                    } else {
                        s("how")
                    };
                    res(take(world, &s("who"), &how, &s("by")).map(|_| json!({})))
                }
                "try" => res(try_dice(world, &s("who"), &s("by")).map(trial)),
                "charge" => res(charge(world, &s("who")).map(|h| json!({"court_h": h}))),
                "seize" => res(seize(world, &s("who"), &s("by")).map(trial)),
                "hear" => {
                    hear(world, &s("who"));
                    json!({"ok": true})
                }
                "promise" => res(promise(world).map(|_| json!({}))),
                "noticed" => {
                    notice(world, &s("who"));
                    json!({"ok": true})
                }
                "at" => {
                    let court = args.get("court").and_then(|v| {
                        let a = v.as_array()?;
                        Some(DVec3::new(
                            a.first()?.as_f64()?,
                            a.get(1)?.as_f64()?,
                            a.get(2)?.as_f64()?,
                        ))
                    });
                    world.get_resource_or_insert_with(BonesPlaces::default).court = court;
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Bones>().quiet = q;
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
mod unit {
    use super::*;

    #[test]
    fn a_loaded_die_shows_itself_in_thirty_throws_and_fair_dice_do_not() {
        let d = BonesDefs::default();
        assert_eq!(d.tries(), 30);
        assert_eq!(d.false_at(), 12);
        let t = throw_trial("Maddy Croft", 3, 0.6, d.tries(), d.false_at());
        assert_eq!(t.false_die, Some(0), "{t:?}");
        assert!(t.ones[0] >= 12, "{t:?}");
        assert!(t.again >= 12, "{t:?}");
        for day in 0..200 {
            let f = throw_trial("Harl Brand", day, 0.0, d.tries(), d.false_at());
            assert_eq!(f.false_die, None, "day {day}: {f:?}");
            let l = throw_trial("Maddy Croft", day, 0.6, d.tries(), d.false_at());
            assert_eq!(l.false_die, Some(0), "day {day}: {l:?}");
        }
        // The same dice on the same day throw the same.
        assert_eq!(t, throw_trial("Maddy Croft", 3, 0.6, 30, 12));
        assert_eq!(next_noon(10.0, 3.0), 36.0);
        assert_eq!(next_noon(8.0, 3.0), 12.0);
    }
}
