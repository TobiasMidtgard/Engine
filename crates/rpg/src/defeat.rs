//! Going down (wiki play/difficulty.md, "Going down"): when the player's health reaches 0, who
//! put them there decides what follows.
//!
//! | Who | What happens |
//! |---|---|
//! | the watch ([`FoeKind::Watch`]) | you wake in a cell (the story's law jails you) |
//! | bandits and thieves ([`FoeKind::Gang`]) | you wake by the road, robbed of your purse and something you liked, hurt |
//! | arena fighters, duellists ([`FoeKind::Duellist`]) | you lose the bout |
//! | folk you fought ([`FoeKind::Folk`]) | you come to where you fell |
//! | animals defending themselves ([`FoeKind::Beast`]) | mauled and left, on Easy and Medium; else you die |
//! | hunting beasts, monsters, the undead, a fall | you die |
//! | assassins ([`FoeKind::Assassin`]) | you die, unless someone paid for you to live |
//!
//! On Hard and above anyone in a real fight can kill you: on Hard if you killed one of theirs in
//! it, on Very hard also half the time if you drew their blood, on Extreme whenever you struck
//! back. Death sends you back to your last save (one life on Extreme: no going back).
//!
//! After Outward's defeat scenarios (you wake hours later at a third of your health, robbed of
//! your valuables, the robbers' camp nearby), Gothic's and Kingdom Come's knock-outs (people who
//! don't want you dead take your purse and leave you) and Shadow of Mordor's nemeses (the one who
//! beat you remembers it). What the robbers took is in their pockets: lift it back, or take it
//! off them, and it is yours again (not stolen).
//!
//! The rules here decide and apply; the game shows it ([`Defeats::down`] is set while you are
//! down; it calls [`wake`] when the screen is dark, moves you for a robbery, asks the story's
//! law for the cell, and shows a death screen).
//!
//! The player carries [`Defeats`] (saved): the defeats the world remembers, lives paid for, one
//! life. The fight now (who hit you, whom you struck, whom you killed) is kept beside it, not
//! saved: saving waits until the fight is over ([`in_fight`]).

use bevy_ecs::message::Messages;
use engine_core::math::Rng;
use engine_core::prelude::*;
use engine_world::combat::{CombatDifficulty, DifficultyTier};
use engine_world::{
    DamageEvent, DamageKind, Died, Faction, GameClock, MindEffect, MindKind, StoryEvent,
    WaitRequest,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::{arg_u32, bump, push_events, who};
use crate::items::Belongings;
use crate::reputation::{Opinion, Regions, game_hours, slug};
use crate::stats::Vitals;
use crate::{RpgEvent, RpgRecords};

/// A fight is over this long after the last blow, s.
pub const FIGHT_ENDS_S: f64 = 15.0;
/// A blow this recent says who put you down when the last one had no one behind it (you bled
/// out, you fell while fleeing), s.
pub const LAST_FOE_S: f64 = 30.0;
/// How many defeats the world remembers.
pub const KEEP: usize = 24;
/// What a robber leaves in your purse (they miss the coin in your boot), chits.
pub const LEFT_IN_BOOT: u64 = 0;

/// Who someone is, as a foe: what they do to you when you go down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoeKind {
    /// Guards and wardens: they take you to a cell.
    Watch,
    /// Bandits and thieves: they rob you and leave you by the road.
    Gang,
    /// Arena fighters and duellists: you lose the bout.
    Duellist,
    /// Ordinary people who fought you: they leave you where you fell.
    Folk,
    /// Animals defending themselves (a bear at its den, a boar): they maul you and go.
    Beast,
    /// Beasts that hunt (wolves): they kill.
    Hunter,
    /// Monsters and the undead: they kill.
    Monster,
    /// Assassins, the Last Writ, demons: they kill unless your life was paid for.
    Assassin,
    /// Nobody: a fall, a fire, drowning.
    #[default]
    World,
}

impl FoeKind {
    pub const ALL: [FoeKind; 9] = [
        FoeKind::Watch,
        FoeKind::Gang,
        FoeKind::Duellist,
        FoeKind::Folk,
        FoeKind::Beast,
        FoeKind::Hunter,
        FoeKind::Monster,
        FoeKind::Assassin,
        FoeKind::World,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FoeKind::Watch => "watch",
            FoeKind::Gang => "gang",
            FoeKind::Duellist => "duellist",
            FoeKind::Folk => "folk",
            FoeKind::Beast => "beast",
            FoeKind::Hunter => "hunter",
            FoeKind::Monster => "monster",
            FoeKind::Assassin => "assassin",
            FoeKind::World => "world",
        }
    }

    pub fn from_name(s: &str) -> Option<FoeKind> {
        FoeKind::ALL.into_iter().find(|k| k.name() == s)
    }
}

/// What going down came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// You wake in a cell.
    Cell,
    /// You wake by the road, robbed.
    Robbed,
    /// You lost the bout.
    Bout,
    /// You come to where you fell.
    Beaten,
    /// Mauled and left where you fell.
    Mauled,
    /// You should be dead: someone paid for you to live.
    Spared,
    /// You die.
    #[default]
    Death,
}

impl Outcome {
    pub const ALL: [Outcome; 7] = [
        Outcome::Cell,
        Outcome::Robbed,
        Outcome::Bout,
        Outcome::Beaten,
        Outcome::Mauled,
        Outcome::Spared,
        Outcome::Death,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Outcome::Cell => "cell",
            Outcome::Robbed => "robbed",
            Outcome::Bout => "bout",
            Outcome::Beaten => "beaten",
            Outcome::Mauled => "mauled",
            Outcome::Spared => "spared",
            Outcome::Death => "death",
        }
    }

    pub fn from_name(s: &str) -> Option<Outcome> {
        Outcome::ALL.into_iter().find(|o| o.name() == s)
    }

    /// How long you are out, game hours (least, most). A cell's time is the law's.
    pub fn hours(self) -> (f64, f64) {
        match self {
            Outcome::Robbed => (3.0, 6.0),
            Outcome::Beaten => (1.0, 2.0),
            Outcome::Mauled => (4.0, 8.0),
            Outcome::Bout => (0.25, 0.5),
            Outcome::Spared => (10.0, 16.0),
            Outcome::Cell | Outcome::Death => (0.0, 0.0),
        }
    }

    /// The share of your health you wake with (least, most).
    pub fn wake_health(self) -> (f32, f32) {
        match self {
            Outcome::Robbed => (0.3, 0.4),
            Outcome::Beaten => (0.4, 0.5),
            Outcome::Mauled => (0.25, 0.35),
            Outcome::Bout => (0.2, 0.3),
            Outcome::Spared => (0.5, 0.6),
            Outcome::Cell => (0.5, 0.5),
            Outcome::Death => (0.0, 0.0),
        }
    }

    /// The title while the screen darkens.
    pub fn title(self) -> &'static str {
        match self {
            Outcome::Death => "You died",
            Outcome::Bout => "You lost the bout",
            _ => "You are down",
        }
    }
}

/// What the rules say happens when a foe of `kind` puts you down, at difficulty `tier`, after a
/// fight in which you `struck` them (drew blood) or `killed` one of theirs. `paid`: a life has
/// been paid for. `roll` in 0..1 (Very hard's half chance).
pub fn decide(
    kind: FoeKind,
    tier: DifficultyTier,
    struck: bool,
    killed: bool,
    paid: bool,
    roll: f32,
) -> Outcome {
    // On Hard and above, anyone in a real fight can kill you.
    let real = match tier {
        DifficultyTier::Easy | DifficultyTier::Medium => false,
        DifficultyTier::Hard => killed,
        DifficultyTier::VeryHard => killed || (struck && roll < 0.5),
        DifficultyTier::Extreme => killed || struck,
    };
    let gentle = tier <= DifficultyTier::Medium;
    match kind {
        FoeKind::World | FoeKind::Monster | FoeKind::Hunter => Outcome::Death,
        FoeKind::Assassin if paid => Outcome::Spared,
        FoeKind::Assassin => Outcome::Death,
        FoeKind::Beast if gentle => Outcome::Mauled,
        FoeKind::Beast => Outcome::Death,
        FoeKind::Duellist => Outcome::Bout,
        FoeKind::Watch if real => Outcome::Death,
        FoeKind::Watch => Outcome::Cell,
        FoeKind::Gang if real => Outcome::Death,
        FoeKind::Gang => Outcome::Robbed,
        FoeKind::Folk if real => Outcome::Death,
        FoeKind::Folk => Outcome::Beaten,
    }
}

/// What a foe is, set by the game where the records can't tell (arena fighters, monsters, a
/// bear defending its den). Saved.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Foe(pub FoeKind);

/// One foe of the fight now.
#[derive(Debug, Clone, PartialEq)]
pub struct FightFoe {
    pub who: Entity,
    /// Their side: a faction record id, else "faction:<n>" (the engine's), else "".
    pub side: String,
    /// When they last hit you, s (world time).
    pub hit_you_s: Option<f64>,
    /// When you last hit them, s.
    pub struck_s: Option<f64>,
    /// You killed them.
    pub killed: bool,
}

/// The fight now: who is in it and what you did to them. Not saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fight {
    pub foes: Vec<FightFoe>,
    /// The last blow given or taken, s (world time).
    pub last_s: f64,
}

impl Fight {
    /// Still fighting at `now` (s).
    pub fn on(&self, now: f64) -> bool {
        !self.foes.is_empty() && now - self.last_s < FIGHT_ENDS_S
    }

    fn foe(&mut self, who: Entity, side: String) -> &mut FightFoe {
        if let Some(i) = self.foes.iter().position(|f| f.who == who) {
            return &mut self.foes[i];
        }
        self.foes.push(FightFoe {
            who,
            side,
            hit_you_s: None,
            struck_s: None,
            killed: false,
        });
        self.foes.last_mut().expect("just pushed")
    }

    /// Whether you struck, and whether you killed, anyone of `side` (or `who` themselves).
    pub fn against(&self, who: Option<Entity>, side: &str) -> (bool, bool) {
        let theirs = |f: &&FightFoe| Some(f.who) == who || (!side.is_empty() && f.side == side);
        let struck = self
            .foes
            .iter()
            .filter(theirs)
            .any(|f| f.struck_s.is_some());
        let killed = self.foes.iter().filter(theirs).any(|f| f.killed);
        (struck, killed)
    }

    /// Who hit you last, if within [`LAST_FOE_S`] of `now`.
    pub fn last_hitter(&self, now: f64) -> Option<Entity> {
        self.foes
            .iter()
            .filter_map(|f| f.hit_you_s.map(|t| (t, f.who)))
            .filter(|(t, _)| now - t < LAST_FOE_S)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e)| e)
    }
}

/// A defeat the world remembers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Defeat {
    /// When, game hours.
    pub at_h: f64,
    /// Who put you down (their name), or what ("a fall").
    pub by: String,
    pub kind: FoeKind,
    pub outcome: Outcome,
    /// Where you fell (a place id or room), and its region.
    pub place: String,
    pub region: String,
    /// Hours you were out.
    pub hours: f64,
    /// What they took: chits, and items (id, count).
    pub chits: u64,
    pub taken: Vec<(String, u32)>,
}

/// You are down now (not saved).
#[derive(Debug, Clone, PartialEq)]
pub struct Down {
    pub by: Option<Entity>,
    /// Their name ("Old Sorrel", "a wolf"), or what it was ("a fall").
    pub name: String,
    pub kind: FoeKind,
    pub outcome: Outcome,
    pub cause: DamageKind,
    pub point: DVec3,
    /// When you went down, s (world time).
    pub at_s: f64,
    /// [`wake`] has run (the defeat is recorded).
    pub woke: bool,
}

/// The player's defeats (saved), and the fight now and being down (not saved).
#[derive(Component, Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Defeats {
    /// The last [`KEEP`] defeats, oldest first.
    pub list: Vec<Defeat>,
    /// Lives paid for (the Last Writ's price): an assassin's killing blow spares you once each.
    pub paid_lives: u32,
    /// One life: the game keeps one save, and death ends the story.
    pub one_life: bool,
    #[serde(skip)]
    pub fight: Fight,
    #[serde(skip)]
    pub down: Option<Down>,
}

impl Defeats {
    /// How many times `name` has beaten you.
    pub fn beaten_by(&self, name: &str) -> usize {
        self.list.iter().filter(|d| d.by == name).count()
    }
}

/// Someone went down: the hooks send this for bodies with [`Defeats`] instead of [`Died`].
/// `outcome` forces the result (the story's `rpg.down`).
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct WentDown {
    pub who: Entity,
    pub by: Option<Entity>,
    pub cause: DamageKind,
    pub point: DVec3,
    pub outcome: Option<Outcome>,
}

fn side_of(opinion: Option<&Opinion>, faction: Option<&Faction>) -> String {
    match (opinion, faction) {
        (Some(o), _) if !o.faction.is_empty() => o.faction.clone(),
        (_, Some(f)) => format!("faction:{}", f.0),
        _ => String::new(),
    }
}

/// Keeps the fight: blows given and taken, kills, and when it ends.
pub fn track_fight(
    time: Res<Time>,
    mut hits: MessageReader<DamageEvent>,
    mut deaths: MessageReader<Died>,
    mut fighters: Query<&mut Defeats>,
    sides: Query<(Option<&Opinion>, Option<&Faction>)>,
) {
    let now = time.elapsed_secs_f64();
    let side = |e: Entity| sides.get(e).map(|(o, f)| side_of(o, f)).unwrap_or_default();
    for hit in hits.read() {
        if hit.amount <= 0.0 || hit.kind == DamageKind::Bleed {
            continue;
        }
        let Some(src) = hit.source.filter(|s| *s != hit.target) else {
            continue;
        };
        if let Ok(mut d) = fighters.get_mut(hit.target) {
            d.fight.foe(src, side(src)).hit_you_s = Some(now);
            d.fight.last_s = now;
        }
        if let Ok(mut d) = fighters.get_mut(src) {
            d.fight.foe(hit.target, side(hit.target)).struck_s = Some(now);
            d.fight.last_s = now;
        }
    }
    for died in deaths.read() {
        if let Some(k) = died.killer
            && let Ok(mut d) = fighters.get_mut(k)
        {
            d.fight.foe(died.entity, side(died.entity)).killed = true;
            d.fight.last_s = now;
        }
    }
    for mut d in &mut fighters {
        if !d.fight.foes.is_empty() && now - d.fight.last_s >= FIGHT_ENDS_S && d.down.is_none() {
            d.fight = Fight::default();
        }
    }
}

/// Whether `e` is in a fight now (saving waits) or down.
pub fn in_fight(world: &World, e: Entity) -> bool {
    let now = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64());
    world
        .get::<Defeats>(e)
        .is_some_and(|d| d.down.is_some() || d.fight.on(now))
}

/// What a foe is: its [`Foe`], else its faction record (watch, gang, the Last Writ, thieves),
/// else the engine's faction (hunters, prey, hostiles), else nobody (the world). With its side
/// and name.
pub fn classify(
    world: &World,
    foe: Option<Entity>,
    cause: DamageKind,
) -> (FoeKind, String, String) {
    let Some(e) = foe.filter(|e| world.get_entity(*e).is_ok()) else {
        let what = match cause {
            DamageKind::Fall => "a fall",
            DamageKind::Fire => "fire",
            DamageKind::Cold => "the cold",
            DamageKind::Bleed => "bleeding",
            _ => "your wounds",
        };
        return (FoeKind::World, String::new(), what.into());
    };
    let name = world
        .get::<Name>(e)
        .map_or("someone".to_string(), |n| n.as_str().to_string());
    let opinion = world.get::<Opinion>(e);
    let faction = world.get::<Faction>(e);
    let side = side_of(opinion, faction);
    if let Some(Foe(kind)) = world.get::<Foe>(e) {
        return (*kind, side, name);
    }
    if let Some(o) = opinion {
        let records = world.resource::<RpgRecords>();
        let def = records.factions.get(&o.faction);
        let group = def.map_or("", |d| d.group.as_str());
        let kind = if o.faction == "last_writ" || o.outlook == "assassins" {
            FoeKind::Assassin
        } else if group == "watch" || o.outlook == "watch" {
            FoeKind::Watch
        } else if group == "gang" || o.outlook == "bandits" || o.outlook == "thieves" {
            FoeKind::Gang
        } else {
            FoeKind::Folk
        };
        return (kind, side, name);
    }
    let kind = match faction {
        Some(&Faction::PREDATOR) => FoeKind::Hunter,
        Some(&Faction::PREY) => FoeKind::Beast,
        Some(_) => FoeKind::Gang,
        None => FoeKind::World,
    };
    (kind, side, name)
}

fn roll_for(world: &World, salt: &str) -> Rng {
    let h = game_hours(world);
    Rng::new(h.to_bits() ^ crate::loot::hash(salt).rotate_left(17) ^ 0x5eed_d0e5)
}

/// Those who went down: the rules decide what follows, the player is marked down, and a
/// death goes out as [`Died`].
pub fn fall(world: &mut World) {
    let went: Vec<WentDown> = world.resource_mut::<Messages<WentDown>>().drain().collect();
    for w in went {
        go_down(world, w);
    }
}

/// Whether anyone went down this frame (runs [`fall`]).
pub fn has_went_down(m: Res<Messages<WentDown>>) -> bool {
    !m.is_empty()
}

fn go_down(world: &mut World, w: WentDown) {
    let now = world.resource::<Time>().elapsed_secs_f64();
    let Some(d) = world.get::<Defeats>(w.who) else {
        return;
    };
    if d.down.as_ref().is_some_and(|d| !d.woke) {
        return;
    }
    let by =
        w.by.filter(|b| *b != w.who)
            .or_else(|| d.fight.last_hitter(now));
    let paid = d.paid_lives > 0;
    let fight = d.fight.clone();
    let (kind, side, name) = classify(world, by, w.cause);
    let (struck, killed) = fight.against(by, &side);
    let tier = world
        .get_resource::<CombatDifficulty>()
        .map_or(DifficultyTier::Medium, |c| c.tier);
    let roll = roll_for(world, &name).f32();
    let outcome = w
        .outcome
        .unwrap_or_else(|| decide(kind, tier, struck, killed, paid, roll));
    {
        let mut d = world.get_mut::<Defeats>(w.who).expect("checked");
        if outcome == Outcome::Spared {
            d.paid_lives = d.paid_lives.saturating_sub(1);
        }
        d.down = Some(Down {
            by,
            name: name.clone(),
            kind,
            outcome,
            cause: w.cause,
            point: w.point,
            at_s: now,
            woke: false,
        });
    }
    if let Some(mut v) = world.get_mut::<Vitals>(w.who) {
        v.health = 0.0;
        v.down = true;
    }
    let place = here_place(world);
    push_events(
        world,
        vec![RpgEvent::Defeated {
            who: w.who,
            by: name.clone(),
            kind: kind.name().into(),
            outcome: outcome.name().into(),
        }],
    );
    world.write_message(StoryEvent {
        kind: "defeated".into(),
        actor: by,
        target: Some(w.who),
        item: format!("outcome.{}", outcome.name()),
        place,
        amount: 0.0,
    });
    if outcome == Outcome::Death {
        world.write_message(Died {
            entity: w.who,
            killer: by,
            cause: w.cause,
            point: w.point,
        });
    } else {
        // Done with you: they leave you lying (and stay calm as you wake, `wake`).
        let foes: Vec<Entity> = fight.foes.iter().map(|f| f.who).collect();
        calm(world, w.who, foes.into_iter().chain(by));
    }
    bump(world);
}

fn here_place(world: &World) -> String {
    world
        .get_resource::<Regions>()
        .map_or(String::new(), |r| r.here_place.clone())
}

/// The robber takes your purse (all but [`LEFT_IN_BOOT`]) and the thing you carry that is
/// worth most (one of it; never a quest item), into their own pockets, still marked yours.
/// Returns (chits, item taken).
pub fn rob(world: &mut World, me: Entity, robber: Option<Entity>) -> (u64, Option<String>) {
    let records = world.resource::<RpgRecords>().clone();
    let my_name = world
        .get::<Name>(me)
        .map_or("you".to_string(), |n| n.as_str().to_string());
    let Some(mut bag) = world.get_mut::<Belongings>(me) else {
        return (0, None);
    };
    let chits = bag.chits.saturating_sub(LEFT_IN_BOOT);
    bag.chits -= chits;
    let liked = bag
        .stacks
        .iter()
        .filter_map(|s| {
            let d = records.items.get(&s.item)?;
            // Not the clothes on your back: a robber takes what comes off quick.
            let clothes = s.worn.is_some() && matches!(d.category.as_str(), "clothing" | "armour");
            (!d.quest && !clothes && d.category != "money" && d.value_chits > 0)
                .then(|| (d.value_chits as f32 * s.condition.max(0.1), s.item.clone()))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id);
    if let Some(id) = &liked {
        // The worn one if that is all there is; `remove` takes unworn first.
        let _ = bag.remove(id, 1);
    }
    bag.dirty = true;
    if let Some(r) = robber.filter(|r| world.get_entity(*r).is_ok()) {
        if world.get::<Belongings>(r).is_none() {
            world.entity_mut(r).insert(Belongings::default());
        }
        if let Some(mut theirs) = world.get_mut::<Belongings>(r) {
            theirs.chits += chits;
            if let Some(id) = &liked {
                let _ = theirs.add(&records, id, 1, Some(&my_name));
            }
        }
    }
    (chits, liked)
}

/// An item's name as a thing taken: "Pitchfork" -> "the pitchfork", "Your mother's whetstone"
/// -> "your mother's whetstone".
pub fn the(name: &str) -> String {
    let mut c = name.chars();
    let lower = match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect::<String>(),
        None => return String::new(),
    };
    if lower.starts_with("your ") || lower.starts_with("the ") || lower.starts_with("a ") {
        lower
    } else {
        format!("the {lower}")
    }
}

/// The line on the dark screen as you wake, for `outcome`.
pub fn wake_line(
    outcome: Outcome,
    by: &str,
    chits: u64,
    item: Option<&str>,
    place: Option<&str>,
) -> String {
    let at = place.map_or(String::new(), |p| format!(" at {p}"));
    match outcome {
        Outcome::Robbed => {
            let what = match (chits, item) {
                (0, None) => "found nothing worth taking".to_string(),
                (0, Some(i)) => format!("took {i}"),
                (c, None) => format!("took your purse ({c} chits)"),
                (c, Some(i)) => format!("took your purse ({c} chits) and {i}"),
            };
            format!("You wake by the road{at}. {by} {what}.")
        }
        Outcome::Beaten => format!("You come to where you fell{at}. {by} let you live."),
        Outcome::Mauled => {
            format!("You come to where you fell{at}, torn and bleeding. {by} left you.")
        }
        Outcome::Bout => format!("{by} won the bout. You'll live."),
        Outcome::Spared => "You wake alive. Someone paid for that.".into(),
        Outcome::Cell => format!("{by} dragged you to a cell."),
        Outcome::Death => format!("Killed by {by}{at}."),
    }
}

/// You come round: time passes, a robber takes what they take, you wake with some health,
/// and the defeat is remembered (the one who did it remembers too). Call it while the screen
/// is dark. Not for a death. Returns {outcome, by, hours, chits, item, item_name, line}.
pub fn wake(world: &mut World, me: Entity) -> Result<Value, String> {
    let Some(down) = world.get::<Defeats>(me).and_then(|d| d.down.clone()) else {
        return Err("not down".into());
    };
    if down.outcome == Outcome::Death {
        return Err("dead: load a save".into());
    }
    if down.woke {
        return Err("already awake".into());
    }
    let mut rng = roll_for(world, &format!("wake {}", down.name));
    let (lo, hi) = down.outcome.hours();
    let hours = if hi > 0.0 {
        lo + (hi - lo) * f64::from(rng.f32())
    } else {
        0.0
    };
    let (chits, item) = if down.outcome == Outcome::Robbed {
        rob(world, me, down.by)
    } else {
        (0, None)
    };
    let records = world.resource::<RpgRecords>().clone();
    let item_name = item
        .as_ref()
        .map(|id| the(&records.items.get(id).map_or(id.clone(), |d| d.name.clone())));
    if let Some(mut v) = world.get_mut::<Vitals>(me) {
        let (a, b) = down.outcome.wake_health();
        let share = a + (b - a) * rng.f32();
        v.health = (v.max_health * share).max(1.0);
        v.stamina = v.max_stamina * 0.5;
        v.poise = v.max_poise;
        v.down = false;
        v.since_hurt_s = 0.0;
    }
    if hours > 0.0 && world.contains_resource::<GameClock>() {
        world.write_message(WaitRequest { hours });
    }
    let (place, region) = world.get_resource::<Regions>().map_or_else(
        || (String::new(), String::new()),
        |r| (r.here_place.clone(), r.here.clone()),
    );
    let place_name = world
        .get_resource::<Regions>()
        .and_then(|r| r.place_name(&place).map(str::to_string));
    // Those who beat you leave you be a while (they didn't want you dead).
    let foes: Vec<Entity> = world
        .get::<Defeats>(me)
        .map(|d| d.fight.foes.iter().map(|f| f.who).collect())
        .unwrap_or_default();
    calm(world, me, foes.into_iter().chain(down.by));
    let at_h = game_hours(world);
    let defeat = Defeat {
        at_h,
        by: down.name.clone(),
        kind: down.kind,
        outcome: down.outcome,
        place: place.clone(),
        region,
        hours,
        chits,
        taken: item.iter().map(|i| (i.clone(), 1)).collect(),
    };
    {
        let mut d = world.get_mut::<Defeats>(me).expect("down");
        d.list.push(defeat);
        let over = d.list.len().saturating_sub(KEEP);
        d.list.drain(..over);
        if let Some(dn) = d.down.as_mut() {
            dn.woke = true;
        }
        d.fight = Fight::default();
    }
    let line = wake_line(
        down.outcome,
        &down.name,
        chits,
        item_name.as_deref(),
        place_name.as_deref(),
    );
    let mut events = vec![RpgEvent::Woke {
        who: me,
        outcome: down.outcome.name().into(),
        line: line.clone(),
    }];
    if down.outcome == Outcome::Robbed && (chits > 0 || item.is_some()) {
        events.push(RpgEvent::Robbed {
            who: me,
            by: down.name.clone(),
            chits,
            item: item.clone().unwrap_or_default(),
        });
        world.write_message(StoryEvent {
            kind: "robbed".into(),
            actor: down.by,
            target: Some(me),
            item: item.as_ref().map_or(String::new(), |i| format!("item.{i}")),
            place,
            amount: chits as f64,
        });
    }
    push_events(world, events);
    bump(world);
    Ok(json!({
        "ok": true,
        "outcome": down.outcome.name(),
        "by": down.name,
        "kind": down.kind.name(),
        "hours": hours,
        "chits": chits,
        "item": item,
        "item_name": item_name,
        "line": line,
    }))
}

/// How long those who put you down leave you be, world s.
pub const CALM_AFTER_S: f32 = 600.0;

/// Calms `foes` (the minds' contract) so they don't set on you again as you wake.
fn calm(world: &mut World, me: Entity, foes: impl Iterator<Item = Entity>) {
    let mut done = Vec::new();
    for f in foes {
        if f == me || done.contains(&f) || world.get_entity(f).is_err() {
            continue;
        }
        done.push(f);
        if let Some(mut m) = world.get_resource_mut::<Messages<MindEffect>>() {
            m.write(MindEffect {
                target: f,
                kind: MindKind::Calm,
                secs: CALM_AFTER_S,
                source: Some(me),
            });
        }
    }
}

/// You are up again: clears [`Defeats::down`] (the game calls it when its wake screen ends;
/// loading a save does too).
pub fn stand(world: &mut World, me: Entity) {
    if let Some(mut d) = world.get_mut::<Defeats>(me) {
        d.down = None;
        d.fight = Fight::default();
    }
}

/// Facts for quests and dialogue: defeats, robbed, beaten_by_<slug>, paid_lives, in_fight,
/// difficulty (0 Easy .. 4 Extreme), one_life, down.
pub fn facts(world: &World, me: Entity, f: &mut Map<String, Value>) {
    let tier = world
        .get_resource::<CombatDifficulty>()
        .map_or(DifficultyTier::Medium, |c| c.tier);
    f.insert("difficulty".into(), json!(tier as u8));
    let Some(d) = world.get::<Defeats>(me) else {
        return;
    };
    f.insert("defeats".into(), json!(d.list.len()));
    f.insert(
        "robbed".into(),
        json!(
            d.list
                .iter()
                .filter(|x| x.outcome == Outcome::Robbed)
                .count()
        ),
    );
    for x in &d.list {
        if !x.by.is_empty() {
            f.insert(
                format!("beaten_by_{}", slug(&x.by)),
                json!(d.beaten_by(&x.by)),
            );
        }
    }
    f.insert("paid_lives".into(), json!(d.paid_lives));
    f.insert("one_life".into(), json!(u8::from(d.one_life)));
    f.insert("in_fight".into(), json!(u8::from(in_fight(world, me))));
    f.insert("down".into(), json!(u8::from(d.down.is_some())));
}

fn tier_name(t: DifficultyTier) -> &'static str {
    match t {
        DifficultyTier::Easy => "easy",
        DifficultyTier::Medium => "medium",
        DifficultyTier::Hard => "hard",
        DifficultyTier::VeryHard => "very_hard",
        DifficultyTier::Extreme => "extreme",
    }
}

/// A difficulty by name ("easy", "medium", "hard", "very_hard", "extreme").
pub fn tier_from(s: &str) -> Option<DifficultyTier> {
    let s = s.to_ascii_lowercase().replace([' ', '-'], "_");
    [
        DifficultyTier::Easy,
        DifficultyTier::Medium,
        DifficultyTier::Hard,
        DifficultyTier::VeryHard,
        DifficultyTier::Extreme,
    ]
    .into_iter()
    .find(|t| tier_name(*t) == s || (s == "veryhard" && *t == DifficultyTier::VeryHard))
}

fn defeats_json(world: &World, me: Entity) -> Value {
    let d = world.get::<Defeats>(me).cloned().unwrap_or_default();
    let tier = world
        .get_resource::<CombatDifficulty>()
        .map_or(DifficultyTier::Medium, |c| c.tier);
    json!({
        "difficulty": tier_name(tier),
        "one_life": d.one_life,
        "paid_lives": d.paid_lives,
        "in_fight": in_fight(world, me),
        "fight": d.fight.foes.iter().map(|f| json!({
            "who": world.get::<Name>(f.who).map(|n| n.as_str().to_string()),
            "side": f.side, "struck": f.struck_s.is_some(), "killed": f.killed,
        })).collect::<Vec<_>>(),
        "down": d.down.as_ref().map(|x| json!({
            "by": x.name, "kind": x.kind.name(), "outcome": x.outcome.name(), "woke": x.woke,
        })),
        "list": d.list,
    })
}

/// The defeat rules' systems, APIs, and saving [`Defeats`] and [`Foe`].
pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<WentDown>()
        .register_component::<Defeats>(
            "The player's defeats: list {at_h, by, kind, outcome, place, region, hours, chits, \
             taken}, paid_lives, one_life; the fight now and being down are not saved.",
        )
        .register_component::<Foe>(
            "What a foe does when it puts you down: watch, gang, duellist, folk, beast, \
             hunter, monster, assassin, world (set where records can't tell).",
        )
        .save_component::<Defeats>()
        .save_component::<Foe>();
    app.register_api(
        "rpg.defeats",
        "The player's defeats and the fight now: {difficulty, one_life, paid_lives, in_fight, \
         fight: [{who, side, struck, killed}], down: {by, kind, outcome, woke}, list: [...]}.",
        r#"{}"#,
        |world, args| {
            let e = who(world, &args)?;
            Ok(defeats_json(world, e))
        },
    )
    .register_api(
        "rpg.down",
        "Puts the player down for the story (knocked out in a scene): {by: name or entity, \
         outcome: cell|robbed|bout|beaten|mauled|spared|death}; without an outcome the rules \
         decide from who did it.",
        r#"{"by": "Old Sorrel", "outcome": "robbed"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let by = match args.get("by") {
                Some(sel) => Some(engine_core::registry::resolve_entity(world, sel)?),
                None => None,
            };
            let outcome = match args.get("outcome").and_then(Value::as_str) {
                Some(s) => Some(Outcome::from_name(s).ok_or_else(|| {
                    format!("no outcome '{s}': {:?}", Outcome::ALL.map(Outcome::name))
                })?),
                None => None,
            };
            if world.get::<Defeats>(e).is_none() {
                world.entity_mut(e).insert(Defeats::default());
            }
            let point = world
                .get::<Transform>(e)
                .map_or(DVec3::ZERO, |t| t.translation);
            go_down(
                world,
                WentDown {
                    who: e,
                    by,
                    cause: DamageKind::Blunt,
                    point,
                    outcome,
                },
            );
            Ok(defeats_json(world, e)["down"].clone())
        },
    )
    .register_api(
        "rpg.wake",
        "Wakes the player who is down (the game calls it while the screen is dark): time \
         passes, robbers rob, the defeat is remembered. Returns {outcome, by, hours, chits, \
         item, line}.",
        r#"{}"#,
        |world, args| {
            let e = who(world, &args)?;
            wake(world, e)
        },
    )
    .register_api(
        "rpg.pay_life",
        "Someone paid for the player to live (the Last Writ's price): {count} lives; an \
         assassin's killing blow then spares them once each.",
        r#"{"count": 1}"#,
        |world, args| {
            let e = who(world, &args)?;
            let n = arg_u32(&args, "count", 1);
            if world.get::<Defeats>(e).is_none() {
                world.entity_mut(e).insert(Defeats::default());
            }
            let mut d = world.get_mut::<Defeats>(e).expect("inserted");
            d.paid_lives += n;
            let left = d.paid_lives;
            bump(world);
            Ok(json!({"ok": true, "paid_lives": left}))
        },
    )
    .register_api(
        "rpg.difficulty",
        "Reads or sets combat difficulty and one life: {tier: easy|medium|hard|very_hard|\
         extreme, one_life: bool}. The tier also tells enemies which tactics they may use.",
        r#"{"tier": "hard"}"#,
        |world, args| {
            if let Some(t) = args.get("tier") {
                let s = t.as_str().unwrap_or_default();
                let tier = tier_from(s).ok_or_else(|| format!("no difficulty '{s}'"))?;
                world
                    .get_resource_or_insert_with(CombatDifficulty::default)
                    .tier = tier;
            }
            let e = who(world, &args).ok();
            if let (Some(e), Some(one)) = (e, args.get("one_life").and_then(Value::as_bool)) {
                if world.get::<Defeats>(e).is_none() {
                    world.entity_mut(e).insert(Defeats::default());
                }
                world.get_mut::<Defeats>(e).expect("inserted").one_life = one;
            }
            bump(world);
            let tier = world
                .get_resource::<CombatDifficulty>()
                .map_or(DifficultyTier::Medium, |c| c.tier);
            let one = e
                .and_then(|e| world.get::<Defeats>(e))
                .is_some_and(|d| d.one_life);
            Ok(json!({"tier": tier_name(tier), "one_life": one}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_puts_you_down_decides() {
        use DifficultyTier::*;
        assert_eq!(
            decide(FoeKind::Watch, Medium, true, true, false, 0.0),
            Outcome::Cell
        );
        assert_eq!(
            decide(FoeKind::Gang, Easy, true, true, false, 0.0),
            Outcome::Robbed
        );
        assert_eq!(
            decide(FoeKind::Duellist, Extreme, true, true, false, 0.0),
            Outcome::Bout
        );
        assert_eq!(
            decide(FoeKind::Folk, Medium, true, false, false, 0.0),
            Outcome::Beaten
        );
        assert_eq!(
            decide(FoeKind::Beast, Medium, true, false, false, 0.0),
            Outcome::Mauled
        );
        assert_eq!(
            decide(FoeKind::Beast, Hard, false, false, false, 0.0),
            Outcome::Death
        );
        assert_eq!(
            decide(FoeKind::Hunter, Easy, false, false, false, 0.0),
            Outcome::Death
        );
        assert_eq!(
            decide(FoeKind::Monster, Easy, false, false, false, 0.0),
            Outcome::Death
        );
        assert_eq!(
            decide(FoeKind::World, Easy, false, false, false, 0.0),
            Outcome::Death
        );
        assert_eq!(
            decide(FoeKind::Assassin, Easy, false, false, true, 0.0),
            Outcome::Spared
        );
        assert_eq!(
            decide(FoeKind::Assassin, Easy, false, false, false, 0.0),
            Outcome::Death
        );
    }

    #[test]
    fn a_real_fight_can_kill_on_hard_and_up() {
        use DifficultyTier::*;
        // Hard: only if you killed one of theirs.
        assert_eq!(
            decide(FoeKind::Gang, Hard, true, false, false, 0.0),
            Outcome::Robbed
        );
        assert_eq!(
            decide(FoeKind::Gang, Hard, true, true, false, 0.9),
            Outcome::Death
        );
        // Very hard: drawing blood kills half the time.
        assert_eq!(
            decide(FoeKind::Watch, VeryHard, true, false, false, 0.2),
            Outcome::Death
        );
        assert_eq!(
            decide(FoeKind::Watch, VeryHard, true, false, false, 0.8),
            Outcome::Cell
        );
        // Extreme: striking back at all.
        assert_eq!(
            decide(FoeKind::Folk, Extreme, true, false, false, 0.9),
            Outcome::Death
        );
        // Going quietly is never a real fight.
        assert_eq!(
            decide(FoeKind::Watch, Extreme, false, false, false, 0.0),
            Outcome::Cell
        );
        // Medium: nobody who doesn't want you dead kills you.
        assert_eq!(
            decide(FoeKind::Gang, Medium, true, true, false, 0.0),
            Outcome::Robbed
        );
    }

    #[test]
    fn names_round_trip() {
        for o in Outcome::ALL {
            assert_eq!(Outcome::from_name(o.name()), Some(o));
        }
        for k in FoeKind::ALL {
            assert_eq!(FoeKind::from_name(k.name()), Some(k));
        }
        assert_eq!(tier_from("Very hard"), Some(DifficultyTier::VeryHard));
        assert_eq!(tier_from("EXTREME"), Some(DifficultyTier::Extreme));
    }

    #[test]
    fn wake_lines_say_what_was_taken() {
        let l = wake_line(
            Outcome::Robbed,
            "Old Sorrel",
            34,
            Some(&the("Pitchfork")),
            Some("Halfbell"),
        );
        assert_eq!(
            l,
            "You wake by the road at Halfbell. Old Sorrel took your purse (34 chits) and the pitchfork."
        );
        assert_eq!(the("Your mother's whetstone"), "your mother's whetstone");
        assert!(wake_line(Outcome::Death, "a wolf", 0, None, None).starts_with("Killed by a wolf"));
    }
}
