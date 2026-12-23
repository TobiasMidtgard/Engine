//! # engine_rpg
//!
//! The RPG's rules, as the player wiki writes them (wiki/src/play/attributes.md, skills.md,
//! progression.md, character-creation.md; wiki/src/items/*.md):
//!
//! * **Records** ([`records`]): items, skills, origins, keepsakes and leveled loot lists are
//!   the engine's records (`assets/records/rpg/`, made from the wiki by `data/from_wiki.py`),
//!   so plugins in the load order change them field by field; this module keeps a typed view.
//! * **Attributes and vitals** ([`stats`]): six attributes from 4, four vitals by the wiki's
//!   formulas, levels 1 to 60 as a human (to 100 later), one attribute point and five training
//!   points a level.
//! * **Skills** ([`skills`]): 42 skills that rise by use ([`SkillUse`]) with Skyrim's curve,
//!   harder uses teaching more and easy repeats less; ranks, perks at every rank and a choice
//!   of two at Adept and Master; trainers; breakthroughs.
//! * **Items** ([`items`]): [`Belongings`] (stacks and money), equipment in twelve slots,
//!   weight and carry limit; what is worn writes the combat contract (`Loadout`,
//!   `CombatSkills`), the look (`Appearance`) and [`CharacterStats`].
//! * **The world** ([`world`]): pickups ([`WorldItem`], "Take"), containers rolled from
//!   seeded leveled lists ([`ItemContainer`], "Search"), traders ([`Merchant`]) and trainers
//!   ([`Trainer`]). Everything is a registered component, so remembering cells and saves keep
//!   an item picked up and a chest emptied.
//! * **Hooks** ([`hooks`]): `DamageEvent` takes health (writing `Died` once) and teaches the
//!   attacker's weapon and the defender's armour; blocked `BodyHit`s teach shields; kills give
//!   character experience; sprinting, swimming, climbing, wall runs and falls teach the body
//!   skills.
//! * **Origins** ([`origins`]): the wiki's 13 origins and 6 keepsakes make a level 1 character.
//! * **Travel** ([`travel`]): waystations found by walking near their signposts, trips between
//!   them by the road's km, and the road's trouble on the way.
//! * **Party** ([`party`]): followers for a wage a day and the story's companions, as many as
//!   Presence allows; approval of the deeds they see; their pack.
//!
//! Everything a game or a script needs is in the `rpg.*` API ([`api`]): describe, new
//! character, use a skill, raise an attribute, choose a perk, train, give, take, equip, use an
//! item, buy and sell, checks, facts for dialogue and quests. Milestones go out as
//! [`RpgEvent`] messages (for toasts and the journal) and as `StoryEvent`s for quests (take,
//! crime, buy, sell, learn, skill_up, level_up, breakthrough).
//!
//! Time is the game's (`GameClock`): the rested bonus runs on game hours, and a wait
//! (`TimeSkipped`) heals and rests the body as the hours would.
//!
//! Systems run in `Update`, in `UpdateSet::Logic`.

pub mod afflictions;
pub mod api;
pub mod archery;
pub mod ascension;
pub mod calendar;
pub mod craft;
pub mod defeat;
pub mod dice;
pub mod disguise;
pub mod dungeons;
pub mod enchanting;
pub mod fishing;
pub mod foes;
pub mod guns;
pub mod homes;
pub mod hooks;
pub mod horses;
pub mod hunting;
pub mod items;
pub mod keepsakes;
pub mod loot;
pub mod market;
pub mod origins;
pub mod party;
pub mod potions;
pub mod power;
pub mod records;
pub mod reputation;
pub mod skills;
pub mod stats;
pub mod stealth;
pub mod survival;
pub mod takedowns;
pub mod thievery;
pub mod tinkering;
pub mod titles;
pub mod travel;
pub mod world;
pub mod wounds;

use std::collections::VecDeque;

use engine_core::prelude::*;
use thievery::lock_word;

pub use craft::{Gatherable, KnownEffects, Quality, RecipeDef, Station};
pub use defeat::{Defeats, Foe};
pub use disguise::Disguised;
pub use items::{Belongings, CharacterStats, ItemDef, Slot, Stack};
pub use origins::{Creation, NewCharacter};
pub use party::{Hireable, Party};
pub use records::RpgRecords;
pub use reputation::{Opinion, Reputation};
pub use skills::{Rank, SkillUse, Skills};
pub use stats::{Attributes, Being, Progress, Vitals};
pub use thievery::Lock;
pub use travel::{Travels, Waystation};
pub use world::{ItemContainer, Merchant, Trainer, WorldItem};

/// Tuning for the rules. A resource (`rpg.settings` reads and writes it).
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RpgSettings {
    /// Multiplier on all skill experience.
    pub skill_rate: f32,
    /// A skill's next point costs `improve_mult · (level + 1)^1.95 + improve_offset`.
    pub improve_mult: f32,
    pub improve_offset: f32,
    /// Seconds over which a subject's novelty heat halves.
    pub novelty_half_life_s: f32,
    /// Character experience for a kill, per level of the one killed.
    pub kill_xp: f32,
    /// Game seconds per world second for the rested bonus when there is no `GameClock`.
    pub timescale: f32,
    /// Vitals regenerate.
    pub regen: bool,
    /// Moving teaches the body skills.
    pub motion_xp: bool,
    /// Send `StoryEvent`s for quests.
    pub story_events: bool,
}

impl Default for RpgSettings {
    fn default() -> Self {
        Self {
            skill_rate: 1.0,
            improve_mult: 1.0,
            improve_offset: 0.0,
            novelty_half_life_s: 600.0,
            kill_xp: 5.0,
            timescale: 30.0,
            regen: true,
            motion_xp: true,
            story_events: true,
        }
    }
}

/// A milestone for the HUD, the journal and scripts.
#[derive(Message, Debug, Clone, PartialEq, Serialize)]
pub enum RpgEvent {
    SkillRaised {
        who: Entity,
        skill: String,
        level: u32,
    },
    PerkGained {
        who: Entity,
        skill: String,
        perk: String,
    },
    /// A choice of perks waits (Adept, Master): `rpg.choose_perk`.
    PerkChoice {
        who: Entity,
        skill: String,
        options: Vec<String>,
    },
    LevelUp {
        who: Entity,
        level: u32,
    },
    Took {
        who: Entity,
        item: String,
        count: u32,
        from: Option<String>,
    },
    Stole {
        who: Entity,
        item: String,
        count: u32,
        owner: String,
    },
    Locked {
        who: Entity,
        target: Entity,
        lock: u32,
    },
    Breakthrough {
        who: Entity,
        skill: String,
        what: String,
        from: u32,
        to: u32,
    },
    Down {
        who: Entity,
    },
    Bought {
        who: Entity,
        item: String,
        count: u32,
        chits: u64,
        /// Who sold it.
        merchant: Option<Entity>,
    },
    Sold {
        who: Entity,
        item: String,
        count: u32,
        chits: u64,
        /// Who bought it.
        merchant: Option<Entity>,
    },
    Trained {
        who: Entity,
        skill: String,
        level: u32,
        chits: u64,
    },
    /// `rpg.trade` asked the game to open its trade screen.
    OpenTrade {
        who: Entity,
        merchant: Entity,
    },
    /// One of an item eaten, drunk or applied (`rpg.use_item`); `stopped_bleeding` when a
    /// bandage closed bleeding wounds.
    Used {
        who: Entity,
        item: String,
        stopped_bleeding: bool,
    },
    /// A book opened to read (`rpg.read`): the game shows its pages. `taught` is the skill and
    /// the points it raised, the first time only.
    Read {
        who: Entity,
        item: String,
        taught: Option<(String, u32)>,
    },
    /// A lock opened: `how` is "key", "picked" or "skill" (a quick roll, `rpg.pick_lock`);
    /// `owner` whose it was.
    Unlocked {
        who: Entity,
        target: Entity,
        how: String,
        owner: Option<String>,
    },
    /// A lockpick snapped; `left` are carried still.
    PickBroke {
        who: Entity,
        left: u32,
    },
    /// A hand in someone's pocket was felt: `victim` knows, and raises the hue.
    Caught {
        who: Entity,
        victim: Entity,
        name: String,
        item: String,
    },
    /// Standing in a region or with a faction reached another tier (`key` a region's name or a
    /// faction id; `name` its name; `tier` the tier's name).
    Standing {
        who: Entity,
        key: String,
        name: String,
        tier: String,
        rose: bool,
    },
    /// One who saw what you did thinks otherwise of you now (`tier` in words: "distrusts you").
    Regard {
        who: Entity,
        person: Entity,
        name: String,
        tier: String,
        rose: bool,
    },
    /// A rank in a guild: joined (`index` 0) or promoted.
    Rank {
        who: Entity,
        faction: String,
        name: String,
        rank: String,
        index: u32,
    },
    /// A trader won't deal with you (they hate you, or turned you away).
    Refused {
        who: Entity,
        merchant: Entity,
        name: String,
    },
    /// Fame or infamy (`kind`) reached another level (`level` in words: "a little").
    Fame {
        who: Entity,
        kind: String,
        level: String,
        rose: bool,
    },
    /// The player went down: `by` (a name, or "a fall"), what they are (a
    /// [`defeat::FoeKind`] name) and what comes of it (a [`defeat::Outcome`] name).
    Defeated {
        who: Entity,
        by: String,
        kind: String,
        outcome: String,
    },
    /// The player came round after going down (`line`: where and what happened).
    Woke {
        who: Entity,
        outcome: String,
        line: String,
    },
    /// Robbed while down: `chits` and an item (an id, or empty).
    Robbed {
        who: Entity,
        by: String,
        chits: u64,
        item: String,
    },
    /// Something made (`craft`: alchemy, smithing, leatherwork, cooking) at a quality; `wild`
    /// for a wild brew.
    Crafted {
        who: Entity,
        item: String,
        count: u32,
        quality: String,
        craft: String,
        wild: bool,
        /// The station kind it was made at ("anvil", "bench", "fire", ...).
        station: String,
    },
    /// Left too long on the heat: the inputs are lost.
    Spoiled {
        who: Entity,
        item: String,
        craft: String,
    },
    /// Picked, mined or skinned.
    Gathered {
        who: Entity,
        item: String,
        count: u32,
    },
    /// An ingredient tasted: its first effect is known.
    Tasted {
        who: Entity,
        item: String,
        effect: String,
    },
    /// Clothes that pass the wearer off as someone went on (`what`: watch, guard, seal,
    /// priest, servant, hood), as good as `quality` (0 to 1) ([`disguise`]).
    Disguised {
        who: Entity,
        item: String,
        what: String,
        quality: f32,
    },
    /// ... and came off.
    Undisguised {
        who: Entity,
        item: String,
        what: String,
    },
    /// `member` travels with the player now ([`party`]): a follower for `wage` chits a day,
    /// paid `days` ahead.
    Joined {
        who: Entity,
        member: Entity,
        name: String,
        wage: u32,
        days: u32,
    },
    /// ... and doesn't any more (`why`: dismissed, unpaid, left).
    Parted {
        who: Entity,
        member: Entity,
        name: String,
        why: String,
    },
    /// What `member` thinks of the player moved by `delta` over `deed` (now `tier`).
    Approval {
        who: Entity,
        member: Entity,
        name: String,
        delta: i32,
        deed: String,
        tier: String,
    },
    /// A follower's paid days ran out: pay them within a day or they go home.
    WageDue {
        who: Entity,
        member: Entity,
        name: String,
        wage: u32,
    },
    /// A waystation found ([`travel`]).
    Discovered {
        who: Entity,
        id: String,
        name: String,
        region: String,
    },
    /// A trip made: `hours` on the road from `from` toward `to`, `along` of the way (1 there;
    /// less when `waylaid` by wolves or robbers). The game
    /// puts the player at the far signpost, or on the road where it happened.
    Travelled {
        who: Entity,
        from: String,
        to: String,
        to_name: String,
        hours: f64,
        along: f64,
        waylaid: Option<String>,
    },
    /// A merchant is shut at this hour ([`market`]); `opens` is the hour they open.
    Shut {
        who: Entity,
        merchant: Entity,
        name: String,
        opens: f32,
        /// Not the hour: barred (`rpg.bar`), and what they say.
        barred: Option<String>,
    },
    /// A merchant barred from trading for `days` (a market court's ban), or the bar lifted.
    Barred {
        merchant: Entity,
        name: String,
        days: f64,
        why: String,
        lifted: bool,
    },
    /// A foe killed: what it was worth, whether the first of its kind, a boss.
    Slain {
        who: Entity,
        foe: String,
        name: String,
        level: u32,
        xp: f32,
        first: bool,
        boss: bool,
    },
    /// A haggled deal: `saved` chits off (or over) the asking price.
    Haggled {
        who: Entity,
        merchant: Entity,
        name: String,
        item: String,
        saved: u64,
    },
    /// A home bought ([`homes`]).
    HomeBought {
        who: Entity,
        home: String,
        name: String,
        price: u64,
    },
    /// A stage of a home built; `done` when it stands.
    HomeBuilt {
        who: Entity,
        home: String,
        name: String,
        stage: usize,
        stage_name: String,
        done: bool,
    },
    /// A home furnished with an upgrade.
    Furnished {
        who: Entity,
        home: String,
        upgrade: String,
        name: String,
    },
    /// A need changed stage (`need` weary, chill, heat or hunger; `level` 0.. as its stages;
    /// `worse` when it went up).
    Need {
        who: Entity,
        need: String,
        stage: String,
        level: u8,
        worse: bool,
    },
    /// Food in the bag went off.
    WentOff {
        who: Entity,
        item: String,
        count: u32,
    },
    /// Food eaten poisoned the eater (no health from food for a while).
    Poisoned {
        who: Entity,
        item: String,
    },
    /// A body skinned: the pelt's grade and why ("one clean blow", "hacked about", "rotting").
    Graded {
        who: Entity,
        name: String,
        quality: craft::Quality,
        why: String,
    },
    /// First bell: a new day in the merchants' calendar (told on market and rest days and
    /// festivals; the story hears every day).
    DayBegins {
        who: Entity,
        /// "Market day, the 27th of Thaw, 420".
        date: String,
        weekday: String,
        market: bool,
        rest: bool,
        /// Festival ids kept where the player is.
        festivals: Vec<String>,
        /// The day's or the first festival's line.
        line: String,
    },
    /// Game killed in a preserve: poaching.
    Poached {
        who: Entity,
        preserve: String,
        owner: String,
        species: String,
    },
    /// A wait or sleep refused (enemies near, in the air, in the water).
    RestRefused {
        who: Entity,
        why: String,
    },
    /// A rough sleep cut short: woken by what came (wolves, robbers).
    Woken {
        who: Entity,
        by: String,
        slept_h: f64,
    },
    /// The lucky chit's one more try ([`keepsakes`]): at a haggle or a spell.
    Lucky {
        who: Entity,
        what: String,
    },
    /// A blade honed on a whetstone, for these game hours.
    Honed {
        who: Entity,
        blade: String,
        hours: f64,
    },
    /// The forged pass got them through a checkpoint, and is gone.
    PassUsed {
        who: Entity,
        at: String,
    },
    /// The letter they never opened, opened: from their home city.
    LetterOpened {
        who: Entity,
        from: String,
    },
    /// A dungeon found ([`dungeons`]): its id, name and the levels of what lives there.
    DungeonFound {
        who: Entity,
        dungeon: String,
        name: String,
        levels: [u32; 2],
    },
    /// A dungeon cleared: its boss beaten (`how`: killed, talked, asleep).
    Cleared {
        who: Entity,
        dungeon: String,
        name: String,
        how: String,
    },
    /// A trap seen: `trap` its entity, `kind` its [`dungeons::Trap::kind`] ("darts"),
    /// `dungeon` the dungeon's id.
    TrapFound {
        who: Entity,
        what: String,
        trap: Entity,
        kind: String,
        dungeon: String,
    },
    /// A trap made safe.
    TrapDisarmed {
        who: Entity,
        what: String,
        trap: Entity,
        kind: String,
        dungeon: String,
    },
    /// A trap set off on them (`damage` 0: it missed).
    TrapSprung {
        who: Entity,
        what: String,
        damage: f32,
        trap: Entity,
        kind: String,
        dungeon: String,
    },
}

/// Whose a thing is, in words: an owner as the rules keep it ("household.marsh",
/// "faction.village_watch", "npc.brannoc", "imke_dunmore", "Halfbell") as a sentence says it
/// ("the Marsh household", "the village watch", "Brannoc", "Imke Dunmore", "Halfbell").
pub fn owner_words(owner: &str) -> String {
    fn words(s: &str) -> String {
        s.split(['_', ' '])
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().chain(c).collect::<String>())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    match owner.split_once('.') {
        Some(("household", rest)) => format!("the {} household", words(rest)),
        Some(("faction", rest)) => format!("the {}", rest.replace('_', " ")),
        Some((_, rest)) => words(rest),
        None if owner.contains('_') || owner.starts_with(|c: char| c.is_lowercase()) => {
            words(owner)
        }
        None => owner.to_string(),
    }
}

impl RpgEvent {
    /// One line for a toast.
    pub fn text(&self, records: &RpgRecords) -> String {
        let item_name = |id: &str| {
            records
                .items
                .get(id)
                .map_or(id.to_string(), |d| d.name.clone())
        };
        let skill_name = |id: &str| {
            records
                .skills
                .get(id)
                .map_or(id.to_string(), |d| d.name.clone())
        };
        match self {
            RpgEvent::SkillRaised { skill, level, .. } => {
                format!("{} rose to {level}", skill_name(skill))
            }
            RpgEvent::PerkGained { skill, perk, .. } => {
                format!(
                    "New perk in {}: {}",
                    skill_name(skill),
                    perk_name(records, skill, perk)
                )
            }
            RpgEvent::PerkChoice { skill, .. } => {
                format!("{}: choose a perk", skill_name(skill))
            }
            RpgEvent::LevelUp { level, .. } => format!("Level {level}"),
            RpgEvent::Took { item, count, .. } if item == "chit" => {
                format!("+{}", items::money_text(u64::from(*count)))
            }
            RpgEvent::Took { item, count, .. } => {
                if *count > 1 {
                    format!("{} ({count})", item_name(item))
                } else {
                    item_name(item)
                }
            }
            RpgEvent::Stole { item, owner, .. } => {
                format!("Stolen from {}: {}", owner_words(owner), item_name(item))
            }
            RpgEvent::Locked { lock, .. } => format!("Locked ({})", lock_word(*lock)),
            RpgEvent::Breakthrough {
                skill, from, to, ..
            } => {
                format!("Breakthrough: {} {from} → {to}", skill_name(skill))
            }
            RpgEvent::Down { .. } => "Down".into(),
            RpgEvent::Bought { item, chits, .. } => {
                format!(
                    "Bought {} for {}",
                    item_name(item),
                    items::money_text(*chits)
                )
            }
            RpgEvent::Sold { item, chits, .. } => {
                format!("Sold {} for {}", item_name(item), items::money_text(*chits))
            }
            RpgEvent::Trained { skill, level, .. } => {
                format!("Trained {} to {level}", skill_name(skill))
            }
            RpgEvent::OpenTrade { .. } => "Trade".into(),
            RpgEvent::Used {
                stopped_bleeding: true,
                ..
            } => "The bleeding stops".into(),
            RpgEvent::Used { item, .. } => item_name(item),
            RpgEvent::Read {
                item,
                taught: Some((s, n)),
                ..
            } => format!("{}: {} +{n}", item_name(item), skill_name(s)),
            RpgEvent::Read { item, .. } => item_name(item),
            RpgEvent::Unlocked { how, .. } if how == "key" => "Unlocked with the key".into(),
            RpgEvent::Unlocked { .. } => "The lock gives".into(),
            RpgEvent::PickBroke { left: 0, .. } => "Your last lockpick snapped".into(),
            RpgEvent::PickBroke { left, .. } => format!("A lockpick snapped ({left} left)"),
            RpgEvent::Caught { name, .. } => format!("{name} felt your hand"),
            RpgEvent::Standing { name, tier, .. } => format!("{}: {tier}", capital(name)),
            RpgEvent::Regard { name, tier, .. } => format!("{name} {tier}"),
            RpgEvent::Refused { name, .. } => format!("{name} won't deal with you"),
            RpgEvent::Rank {
                name,
                rank,
                index: 0,
                ..
            } => format!("Joined {name} as {rank}"),
            RpgEvent::Rank { name, rank, .. } => format!("{rank} of {name}"),
            RpgEvent::Fame {
                kind,
                level,
                rose: true,
                ..
            } => format!("Word of you spreads: {level} {kind}"),
            RpgEvent::Fame { kind, level, .. } if level == "none" => {
                format!("Talk of your {kind} dies down")
            }
            RpgEvent::Fame { kind, level, .. } => format!("Talk of you dies down: {level} {kind}"),
            RpgEvent::Defeated { by, outcome, .. } if outcome == "death" => {
                format!("Killed by {by}")
            }
            RpgEvent::Defeated { by, .. } => format!("{} put you down", capital(by)),
            RpgEvent::Woke { line, .. } => line.clone(),
            RpgEvent::Robbed {
                by, chits, item, ..
            } => {
                let item = (!item.is_empty()).then(|| defeat::the(&item_name(item)));
                match (chits, item) {
                    (0, Some(i)) => format!("{by} took {i}"),
                    (c, None) => format!("{by} took {c} chits"),
                    (c, Some(i)) => format!("{by} took {c} chits and {i}"),
                }
            }
            RpgEvent::Crafted {
                item,
                count,
                quality,
                ..
            } => {
                let q = if quality == "Common" {
                    String::new()
                } else {
                    format!("{quality} ")
                };
                if *count > 1 {
                    format!("{q}{} ×{count}", item_name(item))
                } else {
                    format!("{q}{}", item_name(item))
                }
            }
            RpgEvent::Spoiled { item, craft, .. } => match craft.as_str() {
                "smithing" => format!("The {} cracked", item_name(item).to_lowercase()),
                "cooking" => format!("The {} burned", item_name(item).to_lowercase()),
                _ => format!("The {} spoiled", item_name(item).to_lowercase()),
            },
            RpgEvent::Gathered { item, count, .. } => {
                format!("{} ×{count}", item_name(item))
            }
            RpgEvent::Tasted { item, effect, .. } => {
                format!("{}: {effect}", item_name(item))
            }
            // The item's own toast says what went on; this says who it passes you for.
            RpgEvent::Disguised { what, quality, .. } => format!(
                "{} {}",
                disguise::passes_for(what),
                disguise::how_good(*quality)
            ),
            RpgEvent::Undisguised { .. } => "You look like yourself again".to_string(),
            RpgEvent::Joined { name, wage: 0, .. } => format!("{name} travels with you"),
            RpgEvent::Joined { name, wage, .. } => {
                format!("{name} travels with you, {wage} chits a day")
            }
            RpgEvent::Parted { name, why, .. } => match why.as_str() {
                "unpaid" => format!("{name} goes home unpaid"),
                "left" => format!("{name} has had enough of you"),
                _ => format!("{name} goes their own way"),
            },
            RpgEvent::Approval {
                name, delta, deed, ..
            } => {
                let verb = if *delta > 0 {
                    "approves"
                } else {
                    "disapproves"
                };
                if matches!(deed.as_str(), "" | "story") {
                    format!("{name} {verb}")
                } else {
                    format!("{name} {verb}: {}", party::deed_words(deed))
                }
            }
            RpgEvent::WageDue { name, wage, .. } => {
                format!("{name} wants paying: {wage} chits a day")
            }
            RpgEvent::Discovered { name, region, .. } if !region.is_empty() => {
                format!("{}, {region}", capital(name))
            }
            RpgEvent::Discovered { name, .. } => capital(name),
            RpgEvent::Travelled {
                to_name,
                waylaid: Some(kind),
                ..
            } => format!("{} on the road to {to_name}", travel::waylaid_words(kind)),
            RpgEvent::Travelled { to_name, hours, .. } => {
                format!("{} after {}", capital(to_name), travel::hours_words(*hours))
            }
            RpgEvent::Shut {
                name,
                barred: Some(why),
                ..
            } => format!("{name}: {why}"),
            RpgEvent::Shut { name, opens, .. } => {
                format!("{name} is shut. Open from {}", market::hour_words(*opens))
            }
            RpgEvent::Barred {
                name, lifted: true, ..
            } => format!("{name} may trade again"),
            RpgEvent::Barred { name, why, .. } => format!("{name}: {why}"),
            RpgEvent::Slain {
                name, boss: true, ..
            } => format!("{} defeated", capital(name)),
            RpgEvent::Slain {
                name,
                first: true,
                xp,
                ..
            } => format!("First {}: {xp:.0} experience", name.to_lowercase()),
            RpgEvent::Slain { name, xp, .. } => {
                format!("{}: {xp:.0} experience", capital(name))
            }
            RpgEvent::Haggled { name, saved, .. } => {
                format!("Haggled with {name}: {} better", items::money_text(*saved))
            }
            RpgEvent::HomeBought { name, .. } => format!("{} is yours", capital(name)),
            RpgEvent::HomeBuilt {
                name, done: true, ..
            } => format!("{} stands", capital(name)),
            RpgEvent::HomeBuilt { stage_name, .. } => format!("Built: {stage_name}"),
            RpgEvent::Furnished { name, .. } => format!("In the house: {name}"),
            RpgEvent::Need { need, stage, .. } => match need.as_str() {
                "weary" if stage == "Rested" => "Rested: no longer tired".into(),
                "chill" if stage == "Comfortable" || stage == "Warm" => "Warm again".into(),
                "heat" if stage == "Comfortable" => "Cooler again".into(),
                _ => stage.clone(),
            },
            RpgEvent::WentOff { item, count, .. } => {
                let name = records
                    .item(item)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|_| item.clone());
                if *count > 1 {
                    format!("{name} ({count}) went off")
                } else {
                    format!("{name} went off")
                }
            }
            RpgEvent::Poisoned { item, .. } => {
                let name = records
                    .item(item)
                    .map(|d| d.name.to_lowercase())
                    .unwrap_or_else(|_| item.clone());
                format!("Food poisoning from the {name}")
            }
            RpgEvent::Graded {
                name, quality, why, ..
            } => format!("{} pelt from {name}: {why}", hunting::pelt_word(*quality)),
            RpgEvent::DayBegins { date, line, .. } => {
                if line.is_empty() {
                    date.clone()
                } else {
                    format!("{date}. {line}")
                }
            }
            RpgEvent::Poached {
                preserve,
                owner,
                species,
                ..
            } => format!(
                "Poaching: the {species} was {owner}'s game in {preserve}, and what you skin \
                 from it is stolen"
            ),
            RpgEvent::RestRefused { why, .. } => capital(why),
            RpgEvent::Woken { by, slept_h, .. } => format!(
                "Woken after {} by {}",
                travel::hours_words(*slept_h),
                travel::waylaid_words(by).to_lowercase()
            ),
            RpgEvent::Lucky { what, .. } => match what.as_str() {
                "haggle" => "Your lucky chit: they let that offer pass, this once".to_string(),
                "spell" => "Your lucky chit: the spell holds for one more try".to_string(),
                w => format!("Your lucky chit: one more try at the {w}"),
            },
            RpgEvent::Honed { blade, hours, .. } => format!(
                "{} honed: it hits harder until it dulls, in {}",
                capital(blade),
                travel::hours_words(*hours)
            ),
            RpgEvent::PassUsed { at, .. } => {
                format!("The forged pass got you past {at}, and it is gone")
            }
            RpgEvent::LetterOpened { from, .. } => {
                if from.is_empty() {
                    "You opened the letter at last".to_string()
                } else {
                    format!("You opened the letter at last. It came from {from}")
                }
            }
            RpgEvent::DungeonFound { name, levels, .. } => {
                if levels[0] == levels[1] {
                    format!("{name}: what lives here is level {}", levels[0])
                } else {
                    format!(
                        "{name}: what lives here is level {} to {}",
                        levels[0], levels[1]
                    )
                }
            }
            RpgEvent::Cleared { name, how, .. } => match how.as_str() {
                "asleep" => format!("{name} cleared: its king sleeps again"),
                "talked" => format!("{name} cleared: its master talked down"),
                _ => format!("{name} cleared"),
            },
            RpgEvent::TrapFound { what, .. } => format!("You spot {what}"),
            RpgEvent::TrapDisarmed { what, .. } => format!("{} disarmed", capital(what)),
            RpgEvent::TrapSprung { what, damage, .. } => {
                format!("{} went off: {damage:.0} damage", capital(what))
            }
        }
    }

    pub fn who(&self) -> Entity {
        match self {
            RpgEvent::SkillRaised { who, .. }
            | RpgEvent::PerkGained { who, .. }
            | RpgEvent::PerkChoice { who, .. }
            | RpgEvent::LevelUp { who, .. }
            | RpgEvent::Took { who, .. }
            | RpgEvent::Stole { who, .. }
            | RpgEvent::Locked { who, .. }
            | RpgEvent::Breakthrough { who, .. }
            | RpgEvent::Down { who }
            | RpgEvent::Bought { who, .. }
            | RpgEvent::Sold { who, .. }
            | RpgEvent::Trained { who, .. }
            | RpgEvent::OpenTrade { who, .. }
            | RpgEvent::Used { who, .. }
            | RpgEvent::Read { who, .. }
            | RpgEvent::Unlocked { who, .. }
            | RpgEvent::PickBroke { who, .. }
            | RpgEvent::Caught { who, .. }
            | RpgEvent::Standing { who, .. }
            | RpgEvent::Regard { who, .. }
            | RpgEvent::Rank { who, .. }
            | RpgEvent::Refused { who, .. }
            | RpgEvent::Fame { who, .. }
            | RpgEvent::Defeated { who, .. }
            | RpgEvent::Woke { who, .. }
            | RpgEvent::Robbed { who, .. }
            | RpgEvent::Crafted { who, .. }
            | RpgEvent::Spoiled { who, .. }
            | RpgEvent::Gathered { who, .. }
            | RpgEvent::Tasted { who, .. }
            | RpgEvent::Disguised { who, .. }
            | RpgEvent::Undisguised { who, .. }
            | RpgEvent::Joined { who, .. }
            | RpgEvent::Parted { who, .. }
            | RpgEvent::Approval { who, .. }
            | RpgEvent::WageDue { who, .. }
            | RpgEvent::Discovered { who, .. }
            | RpgEvent::Travelled { who, .. }
            | RpgEvent::Shut { who, .. }
            | RpgEvent::Barred { merchant: who, .. }
            | RpgEvent::Slain { who, .. }
            | RpgEvent::Haggled { who, .. }
            | RpgEvent::HomeBought { who, .. }
            | RpgEvent::HomeBuilt { who, .. }
            | RpgEvent::Furnished { who, .. }
            | RpgEvent::Need { who, .. }
            | RpgEvent::WentOff { who, .. }
            | RpgEvent::Poisoned { who, .. }
            | RpgEvent::Graded { who, .. }
            | RpgEvent::DayBegins { who, .. }
            | RpgEvent::Poached { who, .. }
            | RpgEvent::RestRefused { who, .. }
            | RpgEvent::Woken { who, .. }
            | RpgEvent::Lucky { who, .. }
            | RpgEvent::Honed { who, .. }
            | RpgEvent::PassUsed { who, .. }
            | RpgEvent::LetterOpened { who, .. }
            | RpgEvent::DungeonFound { who, .. }
            | RpgEvent::Cleared { who, .. }
            | RpgEvent::TrapFound { who, .. }
            | RpgEvent::TrapDisarmed { who, .. }
            | RpgEvent::TrapSprung { who, .. } => *who,
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn perk_name(records: &RpgRecords, skill: &str, perk: &str) -> String {
    records
        .skills
        .get(skill)
        .and_then(|d| {
            let p = &d.perks;
            [&p.apprentice, &p.expert, &p.ascended]
                .into_iter()
                .chain(p.adept.iter())
                .chain(p.master.iter())
                .find(|x| x.id == perk)
                .map(|x| x.name.clone())
        })
        .unwrap_or_else(|| perk.to_string())
}

/// Events raised this frame, sent as [`RpgEvent`] messages (and story events) at the next
/// sync point.
#[derive(Resource, Debug, Default)]
pub struct RpgEvents(pub Vec<RpgEvent>);

impl RpgEvents {
    pub fn push(&mut self, e: RpgEvent) {
        self.0.push(e);
    }
}

/// The last events, for `rpg.events` and a game's log.
#[derive(Resource, Debug, Default)]
pub struct RpgLog {
    pub events: VecDeque<(f64, RpgEvent)>,
    pub total: u64,
}

/// How many events [`RpgLog`] keeps.
pub const LOG_CAP: usize = 64;

/// Facts change counter for `rpg.facts` (bumped on every event and API change).
#[derive(Resource, Debug, Default)]
pub struct FactsVersion(pub u64);

/// The RPG module.
#[derive(Default)]
pub struct RpgPlugin {
    /// Records to use instead of loading (tests, tools).
    pub records: Option<RpgRecords>,
}

impl Plugin for RpgPlugin {
    fn build(&self, app: &mut App) {
        app.world.init_resource::<RpgSettings>();
        // The built-in records stand until the engine's records load (`RecordsChanged`).
        let records = self.records.clone().unwrap_or_else(RpgRecords::base);
        for p in &records.problems {
            tracing::warn!("rpg records: {p}");
        }
        app.world.insert_resource(records);
        app.world
            .insert_resource(FollowRecords(self.records.is_none()));
        app.world.init_resource::<RpgEvents>();
        app.world.init_resource::<RpgLog>();
        app.world.init_resource::<FactsVersion>();
        app.world.init_resource::<reputation::Regions>();
        app.world.init_resource::<reputation::Heard>();
        app.add_message::<SkillUse>()
            .add_message::<RpgEvent>()
            .add_message::<engine_world::DamageEvent>()
            .add_message::<engine_world::Died>()
            .add_message::<engine_world::combat::BodyHit>()
            .add_message::<engine_world::Interact>()
            .add_message::<engine_world::StoryEvent>()
            .add_message::<engine_world::TimeSkipped>()
            .add_message::<engine_world::GameLoaded>()
            .add_message::<engine_world::records::RecordsChanged>();
        app.register_resource::<RpgSettings>(
            "RPG rules: skill_rate, improve_mult, improve_offset, novelty_half_life_s, kill_xp, \
             timescale (game s per world s without a GameClock), regen, motion_xp, \
             story_events.",
        )
        .register_component::<Attributes>(
            "Six attributes (strength, agility, endurance, perception, presence, attunement): \
             1..10 human, 15 Awakened; everyone starts at 4.",
        )
        .register_component::<Vitals>(
            "Health, stamina, mana, poise and their maxima (from attributes, level, magic, \
             armour); owns_health takes DamageEvents and sends Died once.",
        )
        .register_component::<Skills>(
            "The 42 skills by id: level 0..100, xp toward the next point, ascended 0..3, \
             perks taken, uses; novelty heat per subject.",
        )
        .register_component::<Progress>(
            "Character level, xp, being (Human, Awakened, Ascendant), attribute and training \
             points left, rested seconds, breakthroughs, name, origin, keepsake.",
        )
        .register_component::<Belongings>(
            "What a body carries and wears: stacks {item, count, condition, worn slot, \
             stolen_from} and chits (10 a mark, 100 an ascent).",
        )
        .register_component::<CharacterStats>(
            "Derived every frame (read-only): carried and limit kg, armour per piece, armour \
             weight and costs, resistances, melee damage, followers, safe fall.",
        )
        .register_component::<WorldItem>(
            "An item lying in the world ({item, count, condition, owner}); E takes it.",
        )
        .register_component::<ItemContainer>(
            "A container: label, stacks, chits, loot list rolled on first search from seed, \
             owner (taking is stealing), lock 0..100.",
        )
        .register_component::<Merchant>(
            "A trader: stock, chits, categories it buys, restock list and seed, fence.",
        )
        .register_component::<Trainer>(
            "A teacher: skills and rank 1 Apprentice (to 49), 2 Adept (74), 3 Expert (99), \
             4 Master (100).",
        )
        .register_component::<Lock>(
            "A lock on a door or box: level 0..100 (2 to 6 pins), key (the item that opens it), \
             owner (picking it is a crime when seen).",
        )
        .register_component::<Reputation>(
            "The player's reputation: deeds people know of (kind, weight, region, seen_by, \
             told_to, answered), standing given by quests, guild ranks, tiers last told.",
        )
        .register_component::<Opinion>(
            "What a person thinks of the player: outlook, faction, home place, beliefs (deed, \
             saw/told/heard), trade dealt, shun_until_h.",
        );
        // Saves keep what a body is and has, and what lies and is kept in the world (on the
        // entities marked `Saved`; `CharacterStats` is derived again).
        {
            use engine_world::SaveAppExt;
            app.save_component::<Attributes>()
                .save_component::<Vitals>()
                .save_component::<Skills>()
                .save_component::<Progress>()
                .save_component::<Belongings>()
                .save_component::<WorldItem>()
                .save_component::<ItemContainer>()
                .save_component::<Merchant>()
                .save_component::<Trainer>()
                .save_component::<Lock>()
                .save_component::<Reputation>()
                .save_component::<Opinion>();
        }
        app.add_systems(
            Update,
            (
                records_changed.pipe(engine_core::schedule::queue_when(records::refresh)),
                world::prompt,
                world::interact,
                hooks::take_damage,
                defeat::track_fight,
                defeat::has_went_down.pipe(engine_core::schedule::queue_when(defeat::fall)),
                hooks::blocks,
                hooks::kills,
                hooks::motion,
                hooks::skill_uses,
                hooks::equipment,
                disguise::track,
                hooks::vitals,
                hooks::waited,
                reputation::listen.pipe(engine_core::schedule::queue_when(reputation::hear)),
                party::watch,
                travel::find_now.pipe(engine_core::schedule::queue_when(travel::find)),
                party::due_now.pipe(engine_core::schedule::queue_when(party::judge)),
                has_events.pipe(engine_core::schedule::queue_when(flush)),
            )
                .chain()
                .in_set(UpdateSet::Logic),
        );
        api::register(app);
        thievery::register(app);
        reputation::register(app);
        defeat::register(app);
        craft::register(app);
        party::register(app);
        travel::register(app);
        horses::register(app);
        titles::register(app);
        dice::register(app);
        ascension::register(app);
        afflictions::register(app);
        enchanting::register(app);
        wounds::register(app);
        potions::register(app);
        takedowns::register(app);
        stealth::register(app);
        power::register(app);
        archery::register(app);
        guns::register(app);
        tinkering::register(app);
        homes::register(app);
        foes::register(app);
        survival::register(app);
        hunting::register(app);
        calendar::register(app);
        keepsakes::register(app);
        dungeons::register(app);
    }
}

fn has_events(e: Res<RpgEvents>) -> bool {
    !e.0.is_empty()
}

/// Whether to follow the engine's records (off when a test or tool gave its own).
#[derive(Resource, Debug, Clone, Copy)]
pub struct FollowRecords(pub bool);

fn records_changed(
    follow: Res<FollowRecords>,
    mut changed: MessageReader<engine_world::records::RecordsChanged>,
) -> bool {
    changed.read().count() > 0 && follow.0
}

/// Sends this frame's events as messages, keeps them in the log and tells the story
/// (`StoryEvent`).
pub fn flush(world: &mut World) {
    let events = std::mem::take(&mut world.resource_mut::<RpgEvents>().0);
    if events.is_empty() {
        return;
    }
    world.resource_mut::<FactsVersion>().0 += 1;
    let now = world.resource::<Time>().elapsed_secs_f64();
    let story = world.resource::<RpgSettings>().story_events;
    for ev in events {
        if story && let Some(s) = story_event(&ev) {
            world.write_message(s);
        }
        {
            let mut log = world.resource_mut::<RpgLog>();
            log.total += 1;
            log.events.push_back((now, ev.clone()));
            while log.events.len() > LOG_CAP {
                log.events.pop_front();
            }
        }
        world.write_message(ev);
    }
}

/// The story's view of a milestone. Items are named by record reference ("item.iron_sword"),
/// skills as "skill.<id>".
pub fn story_event(ev: &RpgEvent) -> Option<engine_world::StoryEvent> {
    use engine_world::StoryEvent;
    let item = |id: &str| format!("item.{id}");
    let skill = |id: &str| format!("skill.{id}");
    Some(match ev {
        RpgEvent::Took {
            who,
            item: i,
            count,
            ..
        } => StoryEvent {
            kind: "take".into(),
            actor: Some(*who),
            item: item(i),
            amount: f64::from(*count),
            ..Default::default()
        },
        RpgEvent::Stole {
            who,
            item: i,
            count,
            ..
        } => StoryEvent {
            kind: "crime".into(),
            actor: Some(*who),
            item: item(i),
            amount: f64::from(*count),
            ..Default::default()
        },
        RpgEvent::Bought {
            who,
            item: i,
            count,
            merchant,
            ..
        } => StoryEvent {
            kind: "buy".into(),
            actor: Some(*who),
            target: *merchant,
            item: item(i),
            amount: f64::from(*count),
            ..Default::default()
        },
        RpgEvent::Sold {
            who,
            item: i,
            count,
            merchant,
            ..
        } => StoryEvent {
            kind: "sell".into(),
            actor: Some(*who),
            target: *merchant,
            item: item(i),
            amount: f64::from(*count),
            ..Default::default()
        },
        RpgEvent::Trained {
            who,
            skill: s,
            level,
            ..
        } => StoryEvent {
            kind: "learn".into(),
            actor: Some(*who),
            item: skill(s),
            amount: f64::from(*level),
            ..Default::default()
        },
        RpgEvent::SkillRaised {
            who,
            skill: s,
            level,
        } => StoryEvent {
            kind: "skill_up".into(),
            actor: Some(*who),
            item: skill(s),
            amount: f64::from(*level),
            ..Default::default()
        },
        RpgEvent::Used { who, item: i, .. } => StoryEvent {
            kind: "use".into(),
            actor: Some(*who),
            item: item(i),
            amount: 1.0,
            ..Default::default()
        },
        RpgEvent::Read { who, item: i, .. } => StoryEvent {
            kind: "read".into(),
            actor: Some(*who),
            item: item(i),
            amount: 1.0,
            ..Default::default()
        },
        // `place`: the station kind, so the sound of the work is the right one (Audio).
        RpgEvent::Crafted {
            who,
            item: i,
            count,
            station,
            ..
        } => StoryEvent {
            kind: "craft".into(),
            actor: Some(*who),
            item: item(i),
            amount: f64::from(*count),
            place: station.clone(),
            ..Default::default()
        },
        RpgEvent::Gathered {
            who,
            item: i,
            count,
        } => StoryEvent {
            kind: "gather".into(),
            actor: Some(*who),
            item: item(i),
            amount: f64::from(*count),
            ..Default::default()
        },
        RpgEvent::Tasted { who, item: i, .. } => StoryEvent {
            kind: "taste".into(),
            actor: Some(*who),
            item: item(i),
            amount: 1.0,
            ..Default::default()
        },
        // NPC AI and the story read the disguise by what it passes for, not the item.
        RpgEvent::Disguised {
            who, what, quality, ..
        } => StoryEvent {
            kind: "disguise".into(),
            actor: Some(*who),
            item: what.clone(),
            amount: f64::from(*quality),
            ..Default::default()
        },
        RpgEvent::Undisguised { who, what, .. } => StoryEvent {
            kind: "undisguise".into(),
            actor: Some(*who),
            item: what.clone(),
            ..Default::default()
        },
        // The party, for the story: who joined and left, what they made of what you did.
        RpgEvent::Joined {
            who, member, days, ..
        } => StoryEvent {
            kind: "companion_joins".into(),
            actor: Some(*who),
            target: Some(*member),
            amount: f64::from(*days),
            ..Default::default()
        },
        RpgEvent::Parted {
            who, member, why, ..
        } => StoryEvent {
            kind: "companion_parts".into(),
            actor: Some(*who),
            target: Some(*member),
            item: why.clone(),
            ..Default::default()
        },
        RpgEvent::Approval {
            who,
            member,
            delta,
            deed,
            ..
        } => StoryEvent {
            kind: "approval".into(),
            actor: Some(*who),
            target: Some(*member),
            item: deed.clone(),
            amount: f64::from(*delta),
            ..Default::default()
        },
        RpgEvent::WageDue {
            who, member, wage, ..
        } => StoryEvent {
            kind: "wage_due".into(),
            actor: Some(*who),
            target: Some(*member),
            amount: f64::from(*wage),
            ..Default::default()
        },
        // Travel: places found, trips made, the road's trouble.
        RpgEvent::Discovered { who, id, .. } => StoryEvent {
            kind: "discover".into(),
            actor: Some(*who),
            place: id.clone(),
            amount: 1.0,
            ..Default::default()
        },
        RpgEvent::Travelled {
            who,
            to,
            hours,
            waylaid,
            ..
        } => StoryEvent {
            kind: if waylaid.is_some() {
                "waylaid"
            } else {
                "travel"
            }
            .into(),
            actor: Some(*who),
            place: to.clone(),
            item: waylaid.clone().unwrap_or_default(),
            amount: *hours,
            ..Default::default()
        },
        // A haggled deal, for the quests (a merchant who remembers a hard bargain).
        RpgEvent::Haggled {
            who,
            merchant,
            item,
            saved,
            ..
        } => StoryEvent {
            kind: "haggled".into(),
            actor: Some(*who),
            target: Some(*merchant),
            item: item.clone(),
            amount: *saved as f64,
            ..Default::default()
        },
        // A home bought, a stage of it built, an upgrade in it: for the quests (a homestead
        // quest's stages, a neighbour's visit).
        RpgEvent::HomeBought {
            who, home, price, ..
        } => StoryEvent {
            kind: "home_bought".into(),
            actor: Some(*who),
            place: home.clone(),
            amount: *price as f64,
            ..Default::default()
        },
        RpgEvent::HomeBuilt {
            who,
            home,
            stage,
            done,
            ..
        } => StoryEvent {
            kind: if *done { "home_standing" } else { "home_built" }.into(),
            actor: Some(*who),
            place: home.clone(),
            amount: *stage as f64,
            ..Default::default()
        },
        RpgEvent::Furnished {
            who, home, upgrade, ..
        } => StoryEvent {
            kind: "furnished".into(),
            actor: Some(*who),
            place: home.clone(),
            item: upgrade.clone(),
            ..Default::default()
        },
        // A need's stage: `item` "need.<need>", `place` the stage, `amount` its level.
        RpgEvent::Need {
            who,
            need,
            stage,
            level,
            ..
        } => StoryEvent {
            kind: "need".into(),
            actor: Some(*who),
            item: format!("need.{need}"),
            place: stage.clone(),
            amount: f64::from(*level),
            ..Default::default()
        },
        RpgEvent::WentOff {
            who,
            item: it,
            count,
        } => StoryEvent {
            kind: "spoiled".into(),
            actor: Some(*who),
            item: item(it),
            amount: f64::from(*count),
            ..Default::default()
        },
        RpgEvent::Poisoned { who, item: it } => StoryEvent {
            kind: "poisoned".into(),
            actor: Some(*who),
            item: item(it),
            amount: 1.0,
            ..Default::default()
        },
        // A skinned body's pelt: `place` its grade (common, fine, masterwork).
        RpgEvent::Graded { who, quality, .. } => StoryEvent {
            kind: "graded".into(),
            actor: Some(*who),
            place: quality.name().to_lowercase(),
            amount: 1.0,
            ..Default::default()
        },
        // First bell: `item` "weekday.<name>", `place` the date in words, `amount` 1 on a
        // market day, 2 on a rest day (festivals are `festival_<id>` facts).
        RpgEvent::DayBegins {
            who,
            date,
            weekday,
            market,
            rest,
            ..
        } => StoryEvent {
            kind: "day_begins".into(),
            actor: Some(*who),
            item: format!("weekday.{}", weekday.to_lowercase().replace(' ', "_")),
            place: date.clone(),
            amount: if *market {
                1.0
            } else if *rest {
                2.0
            } else {
                0.0
            },
            ..Default::default()
        },
        // Game killed in a preserve: `item` "species.<name>", `place` the preserve.
        RpgEvent::Poached {
            who,
            preserve,
            species,
            ..
        } => StoryEvent {
            kind: "poached".into(),
            actor: Some(*who),
            item: format!("species.{species}"),
            place: preserve.clone(),
            amount: 1.0,
            ..Default::default()
        },
        // A rough sleep cut short: `item` what came (wolves, bandits), `amount` hours slept.
        RpgEvent::Woken { who, by, slept_h } => StoryEvent {
            kind: "woken".into(),
            actor: Some(*who),
            item: by.clone(),
            amount: *slept_h,
            ..Default::default()
        },
        // The forged pass spent: `place` what it got them through.
        RpgEvent::PassUsed { who, at } => StoryEvent {
            kind: "pass_used".into(),
            actor: Some(*who),
            item: crate::keepsakes::PASS.into(),
            place: at.clone(),
            amount: 1.0,
            ..Default::default()
        },
        // A trap found, disarmed or sprung: `target` the trap (where its plate and darts are
        // heard), `item` its kind, `place` the dungeon, `amount` the damage when sprung (0: the
        // darts missed), else 1.
        RpgEvent::TrapFound {
            who,
            trap,
            kind,
            dungeon,
            ..
        }
        | RpgEvent::TrapDisarmed {
            who,
            trap,
            kind,
            dungeon,
            ..
        } => StoryEvent {
            kind: if matches!(ev, RpgEvent::TrapFound { .. }) {
                "trap_found"
            } else {
                "trap_disarmed"
            }
            .into(),
            actor: Some(*who),
            target: Some(*trap),
            item: kind.clone(),
            place: dungeon.clone(),
            amount: 1.0,
        },
        RpgEvent::TrapSprung {
            who,
            trap,
            kind,
            dungeon,
            damage,
            ..
        } => StoryEvent {
            kind: "trap_sprung".into(),
            actor: Some(*who),
            target: Some(*trap),
            item: kind.clone(),
            place: dungeon.clone(),
            amount: f64::from(*damage),
        },
        // A dungeon found: `place` its id.
        RpgEvent::DungeonFound { who, dungeon, .. } => StoryEvent {
            kind: "dungeon_entered".into(),
            actor: Some(*who),
            place: dungeon.clone(),
            amount: 1.0,
            ..Default::default()
        },
        // A dungeon cleared: `place` its id, `item` how ("killed", "talked", "asleep").
        RpgEvent::Cleared {
            who, dungeon, how, ..
        } => StoryEvent {
            kind: "dungeon_cleared".into(),
            actor: Some(*who),
            item: how.clone(),
            place: dungeon.clone(),
            amount: 1.0,
            ..Default::default()
        },
        // The keepsake letter opened (its quest starts on this): `place` the home city.
        RpgEvent::LetterOpened { who, from } => StoryEvent {
            kind: "letter_opened".into(),
            actor: Some(*who),
            item: crate::keepsakes::READ_LETTER.into(),
            place: from.clone(),
            amount: 1.0,
            ..Default::default()
        },
        // A merchant barred by a market court (or the bar lifted): the actor is the merchant.
        RpgEvent::Barred {
            merchant,
            days,
            lifted,
            ..
        } => StoryEvent {
            kind: if *lifted { "unbarred" } else { "barred" }.into(),
            actor: Some(*merchant),
            amount: *days,
            ..Default::default()
        },
        // A foe killed on the bestiary's numbers: `item` "foe.<kind>", `amount` its level,
        // `place` "boss" for a boss.
        RpgEvent::Slain {
            who,
            foe,
            level,
            boss,
            ..
        } => StoryEvent {
            kind: "slain".into(),
            actor: Some(*who),
            item: format!("foe.{foe}"),
            place: if *boss { "boss".into() } else { String::new() },
            amount: f64::from(*level),
            ..Default::default()
        },
        // Picking someone's lock is a crime when seen; any other opening is for the quests.
        RpgEvent::Unlocked {
            who,
            target,
            how,
            owner,
        } => StoryEvent {
            kind: if how == "picked" && owner.is_some() {
                "crime"
            } else {
                "unlock"
            }
            .into(),
            actor: Some(*who),
            target: Some(*target),
            item: format!("lock.{how}"),
            amount: 1.0,
            ..Default::default()
        },
        // A hand felt in a pocket: the victim (`target`) knows, whatever anyone saw.
        RpgEvent::Caught {
            who,
            victim,
            item: i,
            ..
        } => StoryEvent {
            kind: "crime".into(),
            actor: Some(*who),
            target: Some(*victim),
            item: item(i),
            amount: 1.0,
            ..Default::default()
        },
        RpgEvent::LevelUp { who, level } => StoryEvent {
            kind: "level_up".into(),
            actor: Some(*who),
            amount: f64::from(*level),
            ..Default::default()
        },
        RpgEvent::Standing { who, key, tier, .. } => StoryEvent {
            kind: "standing".into(),
            actor: Some(*who),
            item: format!("standing.{}", reputation::slug(key)),
            amount: f64::from(
                reputation::Tier::ALL
                    .iter()
                    .find(|t| t.name() == tier)
                    .map_or(0, |t| t.index()),
            ),
            ..Default::default()
        },
        RpgEvent::Rank {
            who,
            faction,
            index,
            ..
        } => StoryEvent {
            kind: "rank".into(),
            actor: Some(*who),
            item: format!("faction.{faction}"),
            amount: f64::from(*index + 1),
            ..Default::default()
        },
        RpgEvent::Fame {
            who, kind, level, ..
        } => StoryEvent {
            kind: kind.clone(),
            actor: Some(*who),
            amount: reputation::FAME_LEVELS
                .iter()
                .position(|(_, w)| w == level)
                .unwrap_or(0) as f64,
            ..Default::default()
        },
        RpgEvent::Breakthrough {
            who, skill: s, to, ..
        } => StoryEvent {
            kind: "breakthrough".into(),
            actor: Some(*who),
            item: skill(s),
            amount: f64::from(*to),
            ..Default::default()
        },
        _ => return None,
    })
}
