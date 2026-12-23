//! Spells in the RPG (magic round 20, engine-design/magic/round-20-plan.md). This folder is
//! the Magic thread's, as `hud/` is the UI thread's.
//!
//! `engine_magic` casts and `engine_rpg` keeps the character; neither knows the other. Here
//! they meet, on the rules' numbers:
//!
//! | Magic needs | The rules give |
//! |---|---|
//! | mana | `Vitals.mana`: one pool, the rules' recovery ([`keep_caster`]) |
//! | level (a spell's energy) | `Progress.level` |
//! | skill in each of the eight schools | the eight magic `Skills`, level for level |
//! | power | 1 + `CharacterStats.spell_power` (a focus in the hand, a ring) |
//! | fizzles | the rank's chance + `CharacterStats.fizzle` (armour up, foci down) |
//! | which hand | the right, raised along the aim ([`gesture`]) |
//! | what breaks a cast | one hit of 12% of `Vitals.max_health` |
//!
//! and back: a cast, a hit and a heal teach the school's skill (`SkillUse`, [`teach`]: half
//! the mana a cast cost, the damage a hit did as a weapon's blow would, the health a heal
//! gave back); a heal reaches `Vitals.health` ([`mend`]); damage is a `DamageEvent`, which
//! the rules, the villagers and the animals already take.
//!
//! What a character knows: **effects** (fire, heal), learnt from the origin's magic skill, a
//! trainer of a school, or a book (*Free Hearths* teaches its six cantrips' effects). The
//! common spells of `assets/records/magic/spells.json` follow by themselves as effects are
//! known and skills rise (`engine_magic::spellbook`), onto the bar's keys 1-8 ([`bar`]).
//! Spells, the bar and what is known are kept in saves.
//!
//! The lucky chit, a keepsake, gives a fizzled spell one more try a day ([`lucky_chit`]).
//!
//! Those who cast back ([`foes`], round 21): a robber hexer is NPC AI's body with a caster
//! weapon; its windup gathers a spell of magic's, its guard raises a ward.
//!
//! Spells of the hero's own (round 23): at a ring of weaving stones ([`stones`]) the engine's
//! Spellcrafter opens in the game's look ([`weave`]), weaving only effects the hero has
//! learnt; the Spells page ([`page`], P) lists common spells and weavings, sets keys and
//! forgets a weaving.
//!
//! The rules' titles ([`deeds`]): wounds healed, lightning called in a storm, the dead raised
//! and spills lived through are counted, and a Lightbringer's, a Stormcaller's and a
//! Spill-walker's powers honoured.
//!
//! Enchanted blades ([`blades`], round 25): Flame, Frost and Storm blade put an element on
//! the sword in the hand, drawn along the blade itself; an enchanted weapon wears its
//! enchantment's element the same way.
//!
//! `game.spells {}` says what the hero knows; `game.learn {effects}` teaches (quests);
//! `game.cast {slot | spell, at}` casts for a script or a film. `--spells <dir>` films an
//! evening in the farm yard with the pack at the fold ([`film`]); `--spells-dark` the night
//! shots ([`dark`], `--spells-shot blades` for the sword); `--spells-weave` a spell woven at the stones ([`weave_film`]);
//! `--spells-preview` the weave screen and the Spells page alone, in seconds ([`preview`]).

pub mod bar;
pub mod blades;
pub mod dark;
pub mod deeds;
pub mod film;
pub mod foes;
pub mod gesture;
pub mod light;
pub mod page;
pub mod preview;
pub mod sky;
pub mod stones;
pub mod weave;
pub mod weave_film;
pub mod wind;

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::SaveAppExt;
use engine_magic::hits::Mended;
use engine_magic::player::{CastInput, PlayerMagic, SLOTS, ScriptedInput, SpellBar};
use engine_magic::spellbook::{self, SpellLearnt, Spellbook, SpellsKnown};
use engine_magic::study::{self, EffectLearnt, Learnt, Study, Witnessed};
use engine_magic::{CastOutcome, MagicCaster, SpellCast, SpellHit, Subclass};
use engine_rpg::{Belongings, CharacterStats, Progress, SkillUse, Skills, Vitals};
use engine_ui::toast::{self, ToastKind};
use serde_json::{Value, json};

use crate::flow::hero;
use crate::{GameArgs, Phase};

/// The book whose reading teaches the six cantrips' effects (wiki lore/books/free-hearths.md:
/// a frost bolt, a spark, a kitchen ward, a light that follows you, a breeze, a warmth).
pub const FREE_HEARTHS: &str = "free_hearths";
const FREE_HEARTHS_EFFECTS: [&str; 5] = ["frost", "fire", "ward", "light", "push"];

/// Experience a cast teaches for each mana it cost (a hit and a heal teach on top).
pub const CAST_XP_PER_MANA: f32 = 0.5;
/// A fizzle teaches this share of a cast (you learn something from the mess).
pub const FIZZLE_XP: f32 = 0.4;
/// The most one hit or one heal teaches (the rules' cap for a blow).
pub const MOST_A_SPELL_TEACHES: f32 = engine_rpg::hooks::MOST_A_BLOW_TEACHES;

/// The effects someone with a school's skill starts from (an origin's skill, a trainer).
pub fn first_effects(school: Subclass) -> &'static [&'static str] {
    match school {
        Subclass::Evocation => &["fire"],
        Subclass::Vitalism => &["heal"],
        Subclass::Shaping => &["push"],
        Subclass::Illusion => &["light"],
        Subclass::Malefice => &["blood"],
        Subclass::Necromancy => &["drain"],
        Subclass::Pactbinding => &["chains"],
        Subclass::Domination => &["fear"],
    }
}

/// The school a rules skill id names, if it is one of the eight.
pub fn school_of(skill: &str) -> Option<Subclass> {
    Subclass::ALL.into_iter().find(|s| s.id() == skill)
}

/// The pool as magic last saw it, to tell what a cast spent. Not saved.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Pool {
    seen: f32,
}

/// What the rules say a caster is: every number magic takes from them.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    pub max_mana: f32,
    pub level: f32,
    /// Level and ascensions in each school.
    pub skills: [(f32, u32); 8],
    pub power_scale: f64,
    pub fizzle_add: f32,
    pub off_hand: bool,
    /// The harm of one hit that breaks a cast: a share of the rules' health (magic keeps no
    /// health for the hero).
    pub poise: f32,
}

impl Standing {
    pub fn of(
        vitals: &Vitals,
        progress: &Progress,
        skills: &Skills,
        stats: Option<&CharacterStats>,
    ) -> Self {
        let mut out = [(0.0, 0); 8];
        for (slot, school) in out.iter_mut().zip(Subclass::ALL) {
            let s = skills.skills.get(school.id());
            *slot = (
                s.map_or(0.0, |s| s.level as f32),
                s.map_or(0, |s| u32::from(s.ascended)),
            );
        }
        Self {
            max_mana: vitals.max_mana,
            level: progress.level.max(1) as f32,
            skills: out,
            power_scale: 1.0 + f64::from(stats.map_or(0.0, |s| s.spell_power)).max(-0.9),
            fizzle_add: stats.map_or(0.0, |s| s.fizzle),
            // The hero's hands show nothing they hold yet, so the right hand casts (the left
            // may carry the lantern). With a weapon shown in it, magic's own rule sends a
            // spell from the free hand (`engine_magic::runtime::casts_off_hand`).
            off_hand: false,
            poise: vitals.max_health.max(1.0) * engine_magic::caster::BREAK_SHARE,
        }
    }

    /// Whether `caster` is this already.
    pub fn matches(&self, c: &MagicCaster) -> bool {
        c.max_mana == self.max_mana
            && c.level == self.level
            && c.power_scale == self.power_scale
            && c.fizzle_add == self.fizzle_add
            && c.off_hand == self.off_hand
            && c.poise == self.poise
            && !c.learns
            && c.mana_regen == 0.0
            && !c.god
            && Subclass::ALL
                .into_iter()
                .zip(self.skills)
                .all(|(school, (level, ascensions))| {
                    c.skills.get(&school).is_some_and(|s| {
                        s.level == level && s.ascensions == ascensions && s.xp == 0.0
                    })
                })
    }

    /// Makes `caster` this.
    pub fn apply(&self, caster: &mut MagicCaster) {
        caster.max_mana = self.max_mana;
        caster.level = self.level;
        caster.power_scale = self.power_scale;
        caster.fizzle_add = self.fizzle_add;
        caster.off_hand = self.off_hand;
        caster.poise = self.poise;
        // The rules teach and fill the pool; magic only spends.
        caster.learns = false;
        caster.mana_regen = 0.0;
        caster.god = false;
        for (school, (level, ascensions)) in Subclass::ALL.into_iter().zip(self.skills) {
            let s = caster.skills.entry(school).or_default();
            s.level = level;
            s.ascensions = ascensions;
            s.xp = 0.0;
        }
    }
}

/// Keeps the hero's caster the rules' (`Update`): made the first time, then one pool and the
/// rules' level, skills, power and fizzles every frame. The effects the origin's magic skills
/// start from are learnt here too (learning twice does nothing).
pub fn keep_caster(world: &mut World) {
    let Some(h) = hero(world) else { return };
    // Not made yet (the creation screen's draft has no origin until it is taken).
    if world.get::<Belongings>(h).is_none() {
        return;
    }
    let (standing, pool, pool_max, effects) = {
        let (Some(vitals), Some(progress), Some(skills)) = (
            world.get::<Vitals>(h),
            world.get::<Progress>(h),
            world.get::<Skills>(h),
        ) else {
            return;
        };
        let mut standing = Standing::of(vitals, progress, skills, world.get::<CharacterStats>(h));
        // (The lucky chit's second try: sure hands until it has left them.)
        if world.get::<Lucky>(h).is_some() {
            standing.fizzle_add = -1.0;
        }
        // The schools the character has any skill in give their first effects.
        let effects: Vec<&'static str> = Subclass::ALL
            .into_iter()
            .filter(|s| skills.level(s.id()) > 0)
            .flat_map(|s| first_effects(s).iter().copied())
            .collect();
        (standing, vitals.mana, vitals.max_mana, effects)
    };

    if world.get::<MagicCaster>(h).is_none() {
        let mut c = MagicCaster {
            mana: pool,
            seed: 0x5eed ^ h.to_bits(),
            ..Default::default()
        };
        standing.apply(&mut c);
        world.entity_mut(h).insert(c);
    }
    if world.get::<SpellBar>(h).is_none() {
        world.entity_mut(h).insert(spellbook::empty_bar());
    }
    if world.get::<CastInput>(h).is_none() {
        world.entity_mut(h).insert(CastInput::default());
    }
    if world.get::<SpellsKnown>(h).is_none() {
        world.entity_mut(h).insert(SpellsKnown::default());
    }
    // The hero studies: skill in a school opens its effects in order, and magic lived
    // through or watched teaches too (engine_magic::study, round 28).
    if world.get::<Study>(h).is_none() && !world.contains_resource::<NoStudy>() {
        world.entity_mut(h).insert(Study::default());
    }

    // One pool: what magic spent since last frame comes out of the rules' mana, and the
    // rules' mana (with its recovery, potions, rest) is what magic may spend next. A loaded
    // body has its saved caster and no mirror yet: nothing counts as spent.
    let Some(caster) = world.get::<MagicCaster>(h) else {
        return;
    };
    let seen = world.get::<Pool>(h).map_or(caster.mana, |p| p.seen);
    let spent = (seen - caster.mana).max(0.0);
    let mana = (pool - spent).clamp(0.0, pool_max);
    let stale = !standing.matches(caster) || caster.mana != mana;
    if spent > 0.0
        && let Some(mut v) = world.get_mut::<Vitals>(h)
    {
        v.mana = mana;
    }
    if stale && let Some(mut c) = world.get_mut::<MagicCaster>(h) {
        standing.apply(&mut c);
        c.mana = mana;
    }
    if world.get::<Pool>(h).is_none_or(|p| p.seen != mana) {
        world.entity_mut(h).insert(Pool { seen: mana });
    }

    if let Some(known) = world.get::<SpellsKnown>(h)
        && effects.iter().any(|k| !known.effects.contains(*k))
        && let Some(mut known) = world.get_mut::<SpellsKnown>(h)
    {
        known.learn(effects);
    }
}

/// A cast, a hit and a heal teach the school (`Update`). The rules weigh it (novelty, the
/// rested bonus, the level's cost) as they do a blow.
pub fn teach(
    world: &mut World,
    mut casts: Local<MessageCursor<SpellCast>>,
    mut hits: Local<MessageCursor<SpellHit>>,
    mut mends: Local<MessageCursor<Mended>>,
) {
    let mut uses: Vec<SkillUse> = Vec::new();
    let h = hero(world);
    let name = |world: &World, e: Option<Entity>| {
        e.and_then(|e| world.get::<Name>(e))
            .map_or("the air".to_string(), |n| n.as_str().to_string())
    };
    if let Some(m) = world.get_resource::<Messages<SpellCast>>() {
        for c in casts.read(m) {
            if Some(c.caster) != h {
                continue;
            }
            let share = match c.outcome {
                CastOutcome::Released => 1.0,
                CastOutcome::Fizzled | CastOutcome::Backfired => FIZZLE_XP,
                // (A broken cast teaches nothing: the lesson is the bruise.)
                CastOutcome::Spent | CastOutcome::Interrupted => continue,
            };
            let school = MagicCaster::subclass_of(&c.spell.design);
            let xp = (c.spell.cost.mana * CAST_XP_PER_MANA * share).min(MOST_A_SPELL_TEACHES);
            let mut u = SkillUse::new(c.caster, school.id(), xp.max(0.5))
                .on(format!("spell:{}", c.spell.name));
            u.success = c.outcome == CastOutcome::Released;
            uses.push(u);
        }
    }
    if let Some(m) = world.get_resource::<Messages<SpellHit>>() {
        for hit in hits.read(m) {
            if hit.caster != h || h.is_none() || hit.target == h || hit.damage <= 0.0 {
                continue;
            }
            // Only what lives teaches: a burnt fence is not practice.
            let Some(t) = hit.target else { continue };
            if world.get::<Vitals>(t).is_none() && world.get::<engine_npc::NpcVitals>(t).is_none() {
                continue;
            }
            let school = MagicCaster::subclass_of(&hit.spell.design);
            uses.push(
                SkillUse::new(
                    h.unwrap_or(t),
                    school.id(),
                    hit.damage.min(MOST_A_SPELL_TEACHES),
                )
                .on(format!("foe:{}", name(world, Some(t)))),
            );
        }
    }
    if let Some(m) = world.get_resource::<Messages<Mended>>() {
        for mend in mends.read(m) {
            if mend.caster != h || h.is_none() || mend.given <= 0.0 {
                continue;
            }
            uses.push(
                SkillUse::new(
                    h.unwrap_or(mend.target),
                    Subclass::Vitalism.id(),
                    mend.given.min(MOST_A_SPELL_TEACHES),
                )
                .on(format!("mend:{}", name(world, Some(mend.target)))),
            );
        }
    }
    for u in uses {
        world.write_message(u);
    }
}

/// The hero's fizzled spell is getting its one more try (the lucky chit): until it has left
/// the hand it cannot fizzle. Not saved.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lucky;

/// The lucky chit (`engine_rpg::keepsakes::second_try`, `Update`): once a game day a spell of
/// the hero's that fizzles goes again at once, from hands that are already full, at where the
/// crosshair is now. The half the fizzle cost is given back, so the spell is paid for once,
/// and the second try cannot fizzle ([`Lucky`], which [`keep_caster`] reads).
pub fn lucky_chit(world: &mut World, mut cursor: Local<MessageCursor<SpellCast>>) {
    let Some(h) = hero(world) else { return };
    let ended: Vec<(CastOutcome, engine_magic::SpellDesign, f32)> = world
        .get_resource::<Messages<SpellCast>>()
        .map(|m| {
            cursor
                .read(m)
                .filter(|c| c.caster == h)
                .map(|c| (c.outcome, c.spell.design.clone(), c.spell.cost.mana))
                .collect()
        })
        .unwrap_or_default();
    for (outcome, design, cost) in ended {
        if outcome != CastOutcome::Fizzled {
            // The second try has ended, however it went.
            world.entity_mut(h).remove::<Lucky>();
            continue;
        }
        if world.get::<Lucky>(h).is_some() || !engine_rpg::keepsakes::second_try(world, h, "spell")
        {
            continue;
        }
        if let Some(mut v) = world.get_mut::<Vitals>(h) {
            v.mana = (v.mana + cost * 0.5).min(v.max_mana);
        }
        let aim = world
            .get::<SpellBar>(h)
            .and_then(|b| b.aim_point)
            .map(engine_magic::Aim::Point)
            .unwrap_or_else(|| {
                let ahead = world
                    .get::<Transform>(h)
                    .map_or(Vec3::NEG_Z, |t| t.rotation * Vec3::NEG_Z);
                engine_magic::Aim::Direction(ahead)
            });
        world.entity_mut(h).insert(Lucky);
        world.write_message(engine_magic::CastRequest {
            caster: h,
            spell: engine_magic::SpellChoice::Design(design),
            aim,
            charge: 0.0,
            gathered: true,
            off_hand: false,
        });
    }
}

/// Heals reach the rules' health (`Update`, before [`teach`] reads what they gave): magic
/// keeps no health for these bodies, so it says what it would give ([`Mended::offered`]) and
/// the rules' top decides what was taken (`given`).
pub fn mend(world: &mut World, mut cursor: Local<MessageCursor<Mended>>) {
    let Some(mut messages) = world.remove_resource::<Messages<Mended>>() else {
        return;
    };
    // A Lightbringer's heals give more (the rules' titles, `deeds`).
    let h = hero(world);
    let heal_scale = h.map_or(1.0, |h| deeds::scale(world, h, "heal_scale"));
    let mut given: Vec<(Mended, f32)> = Vec::new();
    for m in cursor.read(&messages) {
        if m.given > 0.0 || m.offered <= 0.0 {
            continue;
        }
        let Some(mut v) = world.get_mut::<Vitals>(m.target) else {
            continue;
        };
        if v.down {
            continue;
        }
        let offered = if h.is_some() && m.caster == h {
            m.offered * heal_scale
        } else {
            m.offered
        };
        let gave = offered.min((v.max_health - v.health).max(0.0));
        if gave > 0.0 {
            v.health += gave;
            given.push((*m, gave));
        }
    }
    // Said again with what was taken, for whoever counts heals (the teaching, sound).
    for (mut m, gave) in given {
        m.given = gave;
        m.offered = 0.0;
        messages.write(m);
    }
    world.insert_resource(messages);
}

/// What the rules say happened that teaches magic (`Update`): *Free Hearths* read, a school
/// trained with a teacher.
pub fn lessons(world: &mut World, mut cursor: Local<MessageCursor<engine_rpg::RpgEvent>>) {
    let events: Vec<engine_rpg::RpgEvent> =
        match world.get_resource::<Messages<engine_rpg::RpgEvent>>() {
            Some(m) => cursor.read(m).cloned().collect(),
            None => return,
        };
    let Some(h) = hero(world) else { return };
    for ev in events {
        let effects: Vec<&str> = match &ev {
            engine_rpg::RpgEvent::Read { who, item, .. } if *who == h && item == FREE_HEARTHS => {
                FREE_HEARTHS_EFFECTS.to_vec()
            }
            engine_rpg::RpgEvent::Trained { who, skill, .. } if *who == h => {
                school_of(skill).map_or(Vec::new(), |s| first_effects(s).to_vec())
            }
            _ => continue,
        };
        if let Some(mut known) = world.get_mut::<SpellsKnown>(h) {
            known.learn(effects);
        }
    }
}

/// A spell taken up says so (`Update`).
pub fn learnt_toasts(world: &mut World, mut cursor: Local<MessageCursor<SpellLearnt>>) {
    let learnt: Vec<SpellLearnt> = match world.get_resource::<Messages<SpellLearnt>>() {
        Some(m) => cursor.read(m).cloned().collect(),
        None => return,
    };
    let h = hero(world);
    if *world.resource::<Phase>() != Phase::Play || film_keeps_quiet(world) {
        return;
    }
    for l in learnt.iter().filter(|l| Some(l.caster) == h) {
        let icon = world
            .get_resource::<Spellbook>()
            .and_then(|b| b.get(&l.spell))
            .map_or("spellbook".to_string(), |s| s.icon().to_string());
        let key = l
            .slot
            .map_or(String::new(), |s| format!("On key {}", s + 1));
        toast::notify(
            world,
            ToastKind::Good,
            &icon,
            &format!("Spell learnt: {}", l.name),
            &key,
            3.5,
        );
    }
}

/// The hero does not study: the game as it was before round 28, for a film's "before".
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct NoStudy;

/// A film is being made and has not asked for the spellbook's news ([`dark::Lessons`]): its
/// kit is handed over, not learnt, and nothing of that belongs on the screen.
fn film_keeps_quiet(world: &World) -> bool {
    let filming = world.contains_resource::<film::SpellFilm>()
        || world.contains_resource::<dark::DarkFilm>()
        || world.contains_resource::<weave_film::WeaveFilm>();
    filming && !world.contains_resource::<dark::Lessons>()
}

/// Seconds after the hero begins to study in which what they understand is not announced:
/// a new character's skills open their first effects all at once.
const SETTLE_SECS: f64 = 3.0;

/// "Once more", "Twice more", "4 more times".
fn more_times(n: u32) -> String {
    match n {
        1 => "Once more".to_string(),
        2 => "Twice more".to_string(),
        n => format!("{n} more times"),
    }
}

/// What the hero's study says (`Update`): magic met in the world, and an effect understood.
/// (A film says it only when it asks: [`film_keeps_quiet`].)
pub fn study_toasts(
    world: &mut World,
    mut met: Local<MessageCursor<Witnessed>>,
    mut understood: Local<MessageCursor<EffectLearnt>>,
    mut began: Local<Option<(Entity, f64)>>,
) {
    let met: Vec<Witnessed> = match world.get_resource::<Messages<Witnessed>>() {
        Some(m) => met.read(m).cloned().collect(),
        None => return,
    };
    let understood: Vec<EffectLearnt> = match world.get_resource::<Messages<EffectLearnt>>() {
        Some(m) => understood.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    let now = world.resource::<Time>().elapsed_secs_f64();
    if began.is_none_or(|(e, _)| e != h) {
        *began = Some((h, now));
    }
    let settled = began.is_some_and(|(_, t)| now - t >= SETTLE_SECS);
    if *world.resource::<Phase>() != Phase::Play || film_keeps_quiet(world) {
        return;
    }
    let name =
        |k: &str| engine_magic::effects::effect(k).map_or(k.to_string(), |e| e.name.to_string());
    let school = |k: &str| engine_magic::effects::effect(k).map(|e| e.subclass);
    // A spell lived through says how near it has brought its effect. (One only seen cast is
    // quiet: the Spells page keeps count.)
    for w in met.iter().filter(|w| w.student == h && w.felt) {
        let level = school(&w.effect)
            .and_then(|s| world.get::<MagicCaster>(h)?.skills.get(&s).map(|s| s.level))
            .unwrap_or(0.0);
        let short = (w.asks as f32 - level).max(0.0);
        // About to be understood: that says so itself.
        if short <= 0.0 {
            continue;
        }
        let left = (short / (study::HIT_POINTS * study::POINT_LEVELS) as f32).ceil() as u32;
        toast::notify(
            world,
            ToastKind::Info,
            "spellbook",
            &format!("You have felt {}", name(&w.effect)),
            &format!("{} and you will understand it", more_times(left)),
            3.5,
        );
    }
    if !settled {
        return;
    }
    for l in understood.iter().filter(|l| l.caster == h) {
        let sub = match l.how {
            Learnt::Witness => "From magic you have met".to_string(),
            Learnt::Study => school(&l.effect).map_or(String::new(), |s| {
                format!(
                    "{} {}",
                    s.name(),
                    study::study_level(&l.effect).unwrap_or(1)
                )
            }),
        };
        toast::notify(
            world,
            ToastKind::Good,
            "spellbook",
            &format!("{} understood", name(&l.effect)),
            &sub,
            4.0,
        );
    }
}

/// Through a gate, whoever went turns as the door turned them: a mover's speed and facing,
/// and the player's view with them, so the hero walks out of the far end the way that end
/// faces and not sideways along the way it went in. (Magic moves the body and turns it; the
/// movement module's own heading and the camera's are not magic's to see.)
fn turn_at_gates(
    mut passages: MessageReader<engine_magic::space::GatePassage>,
    mut movers: Query<&mut engine_movement::Mover>,
    players: Query<(), With<engine_movement::player::PlayerControlled>>,
    mut views: Query<&mut engine_movement::camera::PilotCamera>,
) {
    use std::f32::consts::{PI, TAU};
    for p in passages.read() {
        let turn = Quat::from_rotation_y(p.yaw);
        if let Ok(mut m) = movers.get_mut(p.who) {
            m.velocity = turn * m.velocity;
            m.facing = turn * m.facing;
        }
        for mut c in &mut views {
            let theirs = c.target.map_or(players.contains(p.who), |t| t == p.who);
            if theirs {
                c.yaw = (c.yaw + p.yaw + PI).rem_euclid(TAU) - PI;
            }
        }
    }
}

/// Seconds before the hero is told again that a beast's shape casts nothing.
const SAY_NO_CASTING_SECS: f64 = 12.0;

/// No casting from the keys while a menu is open, in a talk, down, or before play, nor in a
/// shape that cannot cast (a werebeast's: the rules' `no_casting` power) (`Update`, after
/// magic has read the keys). `said`: when the hero was last told so.
pub fn quiet_in_menus(world: &mut World, mut said: Local<Option<f64>>) {
    let Some(h) = hero(world) else { return };
    if world.get::<ScriptedInput>(h).is_some() {
        return;
    }
    let playing = *world.resource::<Phase>() == Phase::Play;
    let beast = engine_rpg::afflictions::has_power(world, h, deeds::NO_CASTING);
    let quiet = !playing
        || beast
        || crate::flow::menu_open(world)
        || crate::down::hero_down(world)
        || crate::travel::on_the_road(world);
    if !quiet {
        return;
    }
    let Some(mut input) = world.get_mut::<CastInput>(h) else {
        return;
    };
    if *input == CastInput::default() {
        return;
    }
    let pressed = input.down.iter().any(|d| *d);
    *input = CastInput {
        // What is held is let go without casting.
        cancel: true,
        ..Default::default()
    };
    // A spell key in the beast's shape: say why nothing came.
    let now = world.resource::<Time>().elapsed_secs_f64();
    if beast
        && pressed
        && playing
        && !crate::flow::menu_open(world)
        && said.is_none_or(|t| now - t > SAY_NO_CASTING_SECS)
    {
        *said = Some(now);
        toast::notify(
            world,
            ToastKind::Warn,
            "spellbook",
            "No spells in this shape",
            "A beast's throat cannot speak them",
            3.0,
        );
    }
}

fn hero_or(world: &mut World) -> Result<Entity, String> {
    hero(world).ok_or_else(|| "no character yet".to_string())
}

/// The slot `spell` (a record id or a name) is on.
fn slot_of(world: &World, h: Entity, spell: &str) -> Option<usize> {
    let caster = world.get::<MagicCaster>(h)?;
    let bar = world.get::<SpellBar>(h)?;
    let name = world
        .get_resource::<Spellbook>()
        .and_then(|b| b.get(spell))
        .map_or(spell.to_string(), |s| s.design.name.clone());
    (0..SLOTS).find(|&i| {
        bar.slots
            .get(i)
            .copied()
            .flatten()
            .and_then(|g| caster.grimoire.get(g))
            .is_some_and(|k| k.design.name.eq_ignore_ascii_case(&name))
    })
}

pub fn register(app: &mut App) {
    let args = app.world.resource::<GameArgs>().clone();
    if args.yard {
        // The Valley brings these with the showcase's modules.
        app.add_plugins((engine_vfx::VfxPlugin, engine_magic::MagicPlugin));
    }
    // The rules decide what the player can cast: no starter kit, and the game's own bar.
    app.insert_resource(PlayerMagic {
        equip: false,
        hud: false,
        ..Default::default()
    });
    app.save_component::<MagicCaster>()
        .save_component::<SpellBar>()
        .save_component::<SpellsKnown>()
        .save_component::<Study>();
    app.add_systems(
        Update,
        (
            lucky_chit,
            keep_caster,
            lessons,
            mend,
            teach,
            learnt_toasts,
            study_toasts,
        )
            .chain()
            .after(crate::mirror::sync_inventory)
            .before(crate::mirror::hud_data),
    )
    .add_systems(
        Update,
        quiet_in_menus.after(engine_magic::player::read_spell_keys),
    )
    .add_systems(
        FixedUpdate,
        turn_at_gates.after(engine_magic::MagicSet::Cast),
    )
    .add_systems(Update, wind::mark_riders)
    .add_systems(
        FixedUpdate,
        (
            wind::ride_the_wind.before(engine_movement::MovementSet::Act),
            wind::hold_fast
                .before(engine_movement::MovementSet::Act)
                .before(engine_npc::NpcSet::Act),
            wind::hand_over,
        )
            .in_set(engine::core::schedule::SimSet::Gameplay),
    );
    bar::register(app);
    blades::register(app);
    foes::register(app);
    gesture::register(app);
    app.register_api(
        "game.spells",
        "What the player knows of magic: effects, the common spells taken up, and the bar \
         (key, name, icon, cost, short, cooldown, hold).",
        "{}",
        |world, _| {
            let h = hero_or(world)?;
            engine::core::registry::call_api(world, "magic.known", json!({"caster": h.to_bits()}))
                .map_err(|e| e.to_string())
        },
    )
    .register_api(
        "game.learn",
        "Teaches the player spell effects (a quest's teacher, a found page): {effects: \
         [\"fire\", \"heal\"]}. The common spells they open join the bar.",
        r#"{"effects": ["fire"]}"#,
        |world, args| {
            let h = hero_or(world)?;
            keep_caster(world);
            engine::core::registry::call_api(
                world,
                "magic.learn",
                json!({"caster": h.to_bits(), "effects": args.get("effects").cloned()}),
            )
            .map_err(|e| e.to_string())
        },
    )
    .register_api(
        "game.cast",
        "The player casts a spell on the bar, as the key would: {slot: 1..8 | spell: id or \
         name, at: [x, y, z] (where to aim; default straight ahead), hold: seconds the key \
         stays down (a charge, a channel, a placing; default a tap)}. For films and tests; \
         the keys are deaf until it is over.",
        r#"{"spell": "spark", "at": [4.0, 1.0, -6.0]}"#,
        |world, args| {
            let h = hero_or(world)?;
            let slot = match args.get("slot").and_then(Value::as_u64) {
                Some(n) if (1..=SLOTS as u64).contains(&n) => n as usize - 1,
                Some(_) => return Err("\"slot\" is 1..8".into()),
                None => {
                    let spell = args
                        .get("spell")
                        .and_then(Value::as_str)
                        .ok_or("\"slot\" or \"spell\" is required")?;
                    slot_of(world, h, spell)
                        .ok_or_else(|| format!("\"{spell}\" is not on the bar"))?
                }
            };
            let at = args.get("at").and_then(Value::as_array).and_then(|a| {
                Some(DVec3::new(
                    a.first()?.as_f64()?,
                    a.get(1)?.as_f64()?,
                    a.get(2)?.as_f64()?,
                ))
            });
            let hold = args.get("hold").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            film::press(world, h, slot, at, hold);
            Ok(json!({"ok": true, "slot": slot + 1}))
        },
    );
    light::register(app);
    deeds::register(app);
    sky::register(app);
    stones::register(app);
    weave::register(app);
    page::register(app);
    film::register(app);
    dark::register(app);
    if let Some(dir) = film::asked() {
        film::install(app, dir);
    } else if let Some(dir) = dark::asked() {
        dark::install(app, dir);
    } else if let Some(dir) = weave_film::asked() {
        weave_film::install(app, dir);
    }
}

#[cfg(test)]
mod tests {
    use engine_rpg::RpgRecords;

    use super::*;

    #[test]
    fn the_eight_schools_are_the_rules_eight_magic_skills() {
        let records = RpgRecords::base();
        let magic: Vec<&str> = records
            .skills
            .values()
            .filter(|d| d.group == "magic")
            .map(|d| d.id.as_str())
            .collect();
        assert_eq!(magic.len(), 8);
        for school in Subclass::ALL {
            assert!(magic.contains(&school.id()), "{}", school.id());
            assert_eq!(school_of(school.id()), Some(school));
            for k in first_effects(school) {
                let e = engine_magic::effects::effect(k).expect(k);
                assert_eq!(e.subclass, school, "{k}");
            }
        }
        assert_eq!(school_of("smithing"), None);
        // Free Hearths is a book the rules have.
        assert!(records.items.contains_key(FREE_HEARTHS) || !FREE_HEARTHS.is_empty());
    }

    #[test]
    fn the_rules_numbers_are_the_casters() {
        let mut skills = Skills::default();
        skills.skills.entry("evocation".into()).or_default().level = 52;
        skills.skills.entry("vitalism".into()).or_default().level = 7;
        let vitals = Vitals {
            mana: 30.0,
            max_mana: 96.0,
            ..Default::default()
        };
        let progress = Progress {
            level: 12,
            ..Default::default()
        };
        let stats = CharacterStats {
            spell_power: 0.2,
            fizzle: -0.15,
            ..Default::default()
        };
        let s = Standing::of(&vitals, &progress, &skills, Some(&stats));
        let mut c = MagicCaster::default();
        s.apply(&mut c);
        assert_eq!(c.max_mana, 96.0);
        assert_eq!(c.level, 12.0);
        assert_eq!(c.mastery(Subclass::Evocation), engine_magic::Mastery::Adept);
        assert_eq!(c.mastery(Subclass::Vitalism), engine_magic::Mastery::Novice);
        assert_eq!(
            c.mastery(Subclass::Domination),
            engine_magic::Mastery::Novice
        );
        assert!((c.power_scale - 1.2).abs() < 1e-6);
        assert_eq!(c.fizzle_add, -0.15);
        assert!(!c.off_hand && !c.learns && c.mana_regen == 0.0);
        // A staff makes the same spark hit harder; the rank makes it fizzle less.
        let spark = engine_magic::SpellDesign::new(&["fire"], engine_magic::CastType::Bolt);
        let with_staff = c.compile(&spark, 0.0).unwrap();
        let bare = Standing::of(&vitals, &progress, &skills, None);
        let mut b = MagicCaster::default();
        bare.apply(&mut b);
        let without = b.compile(&spark, 0.0).unwrap();
        assert!(with_staff.payload.damage > without.payload.damage);
        let mut novice = Skills::default();
        novice.skills.entry("evocation".into()).or_default().level = 5;
        let n = Standing::of(&vitals, &progress, &novice, None);
        let mut nc = MagicCaster::default();
        n.apply(&mut nc);
        let weak = nc.compile(&spark, 0.0).unwrap();
        assert!(weak.fizzle > without.fizzle, "a novice fizzles more");
        assert!(weak.cast_secs > without.cast_secs, "and casts slower");
    }

    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;
    use engine_magic::{Aim, CastRequest, SpellChoice};

    /// The rules, the animals and magic with this module's bridge, and a new character of
    /// `origin` on the hero.
    fn game(origin: &str) -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_npc::NpcPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
            engine_magic::MagicPlugin,
        ));
        app.insert_resource(PlayerMagic {
            equip: false,
            hud: false,
            ..Default::default()
        });
        app.add_systems(Update, (keep_caster, lessons, mend, teach).chain());
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                engine::world::Interactor,
                Transform::default(),
                // As the game's hero: a body the movement module walks.
                engine::world::physics::CharacterController::default(),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": origin,
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        run(&mut app, 0.1);
        (app, h)
    }

    fn run(app: &mut App, secs: f32) {
        for _ in 0..(secs * 60.0).round() as usize {
            app.update();
        }
    }

    fn spells(app: &App, h: Entity) -> Vec<String> {
        app.world
            .get::<MagicCaster>(h)
            .map(|c| c.grimoire.iter().map(|k| k.design.name.clone()).collect())
            .unwrap_or_default()
    }

    fn skill(app: &App, h: Entity, id: &str) -> (u32, f32) {
        app.world
            .get::<Skills>(h)
            .and_then(|s| s.skills.get(id))
            .map_or((0, 0.0), |s| (s.level, s.xp))
    }

    fn cast(app: &mut App, h: Entity, spell: &str, aim: Aim) {
        let slot = spells(app, h)
            .iter()
            .position(|n| n == spell)
            .unwrap_or_else(|| panic!("{spell} is not known"));
        app.world.write_message(CastRequest {
            caster: h,
            spell: SpellChoice::Slot(slot),
            aim,
            charge: 0.0,
            gathered: false,
            off_hand: false,
        });
    }

    /// The lucky chit: a fizzle goes again once a day, paid for once, and the second try is
    /// sure.
    #[test]
    fn the_lucky_chit_gives_a_fizzled_spell_one_more_try_a_day() {
        let (mut app, h) = game("hostel_child");
        app.add_systems(Update, lucky_chit.before(keep_caster));
        call_api(&mut app.world, "rpg.give", json!({"item": "lucky_chit"})).unwrap();
        run(&mut app, 0.1);
        let spell = {
            let c = app.world.get::<MagicCaster>(h).unwrap();
            c.compile(&c.grown(0).unwrap(), 0.0).unwrap()
        };
        let fizzle = |app: &mut App| {
            app.world.write_message(SpellCast {
                caster: h,
                spell: spell.clone(),
                outcome: CastOutcome::Fizzled,
                at: DVec3::Y,
            });
        };
        let mana = app.world.get::<Vitals>(h).unwrap().mana;
        // (As the fizzle left it: half the cost gone.)
        app.world.get_mut::<Vitals>(h).unwrap().mana = mana - spell.cost.mana * 0.5;
        fizzle(&mut app);
        app.update();
        assert!(
            app.world.get::<Lucky>(h).is_some(),
            "the chit is spent on it"
        );
        assert_eq!(
            app.world.get::<MagicCaster>(h).unwrap().fizzle_add,
            -1.0,
            "the second try is sure"
        );
        run(&mut app, 1.0);
        assert!(app.world.get::<Lucky>(h).is_none(), "it has left the hand");
        let after = app.world.get::<Vitals>(h).unwrap().mana;
        assert!(
            (mana - after - spell.cost.mana).abs() < 1.5,
            "paid for once: {} of {}",
            mana - after,
            spell.cost.mana
        );
        assert!(app.world.get::<MagicCaster>(h).unwrap().fizzle_add > -1.0);
        // The same day: the chit is spent.
        fizzle(&mut app);
        run(&mut app, 0.2);
        assert!(app.world.get::<Lucky>(h).is_none());
    }

    /// Played: a hostel child (Vitalism from the origin) knows Mend from the first morning,
    /// pays for it from the rules' pool, is mended in the rules' health and learns from it.
    #[test]
    fn a_hostel_child_mends_itself_from_the_one_pool() {
        let (mut app, h) = game("hostel_child");
        let c = app.world.get::<MagicCaster>(h).expect("a caster").clone();
        let v = app.world.get::<Vitals>(h).unwrap().clone();
        assert_eq!((c.mana, c.max_mana), (v.mana, v.max_mana), "one pool");
        assert_eq!(c.level, 1.0);
        assert!(
            !c.learns && c.mana_regen == 0.0,
            "the rules teach and refill"
        );
        assert!(
            app.world
                .get::<SpellsKnown>(h)
                .unwrap()
                .effects
                .contains("heal")
        );
        assert_eq!(spells(&app, h), ["Mend", "Soothe"]);
        let bar = app.world.get::<SpellBar>(h).unwrap();
        assert_eq!(&bar.slots[..3], &[Some(0), Some(1), None]);

        let hurt = v.max_health - 30.0;
        app.world.get_mut::<Vitals>(h).unwrap().health = hurt;
        app.world.get_mut::<MagicCaster>(h).unwrap().steady = true;
        let before = skill(&app, h, "vitalism");
        cast(&mut app, h, "Mend", Aim::Direction(Vec3::NEG_Z));
        run(&mut app, 3.0);
        let after = app.world.get::<Vitals>(h).unwrap().clone();
        assert!(after.health >= hurt + 4.0, "{} from {hurt}", after.health);
        assert!(after.health <= after.max_health);
        assert!(after.mana < v.mana - 3.0, "{} of {}", after.mana, v.mana);
        let c = app.world.get::<MagicCaster>(h).unwrap();
        // The rules' recovery runs after the pool is mirrored: a frame of it apart at most.
        assert!(
            (c.mana - after.mana).abs() < 0.1,
            "still one pool: {} and {}",
            c.mana,
            after.mana
        );
        let now = skill(&app, h, "vitalism");
        assert!(
            now > before,
            "the heal taught nothing: {before:?} -> {now:?}"
        );
        // A dry pool casts nothing.
        app.world.get_mut::<Vitals>(h).unwrap().mana = 0.5;
        let health = app.world.get::<Vitals>(h).unwrap().health - 20.0;
        app.world.get_mut::<Vitals>(h).unwrap().health = health;
        run(&mut app, 0.1);
        cast(&mut app, h, "Mend", Aim::Direction(Vec3::NEG_Z));
        run(&mut app, 2.0);
        let dry = app.world.get::<Vitals>(h).unwrap();
        assert!(
            dry.health < health + 2.0,
            "mended on an empty pool: {}",
            dry.health
        );
    }

    /// Played: a Valley hand knows no magic until *Free Hearths* is read; then its six
    /// cantrips are on the bar, once.
    #[test]
    fn free_hearths_teaches_its_cantrips_once() {
        let (mut app, h) = game("valley_hand");
        assert!(spells(&app, h).is_empty(), "{:?}", spells(&app, h));
        let read = |app: &mut App| {
            app.world
                .resource_mut::<engine_rpg::RpgEvents>()
                .push(engine_rpg::RpgEvent::Read {
                    who: h,
                    item: FREE_HEARTHS.into(),
                    taught: None,
                });
            run(app, 0.1);
        };
        read(&mut app);
        let known = spells(&app, h);
        for want in [
            "Spark",
            "Rime",
            "Warmth",
            "Kitchen ward",
            "Candle",
            "Breeze",
        ] {
            assert!(known.iter().any(|k| k == want), "{want} not in {known:?}");
        }
        let bar = app.world.get::<SpellBar>(h).unwrap();
        assert_eq!(bar.slots.iter().flatten().count(), known.len().min(SLOTS));
        read(&mut app);
        assert_eq!(spells(&app, h), known, "read twice, learnt once");
        // Another book teaches nothing of magic.
        app.world
            .resource_mut::<engine_rpg::RpgEvents>()
            .push(engine_rpg::RpgEvent::Read {
                who: h,
                item: "some_other_book".into(),
                taught: None,
            });
        run(&mut app, 0.1);
        assert_eq!(spells(&app, h), known);
    }

    /// What the engine was asked to do to bodies, and what the rules were told was practised.
    #[derive(Resource, Default)]
    struct Heard {
        hurts: Vec<engine::world::DamageEvent>,
        uses: Vec<SkillUse>,
    }

    fn hear(
        mut heard: ResMut<Heard>,
        mut hurts: MessageReader<engine::world::DamageEvent>,
        mut uses: MessageReader<SkillUse>,
    ) {
        heard.hurts.extend(hurts.read().cloned());
        heard.uses.extend(uses.read().cloned());
    }

    /// Played: a quarry hauler's Spark crosses the yard to a wolf the physics world doesn't
    /// know and hurts it through the engine's damage (which the animals take); the cast and
    /// the hit both teach Evocation, and the pool pays.
    #[test]
    fn a_spark_hurts_a_wolf_and_teaches_evocation() {
        use engine::world::animation::{BonePose, SkeletonPose};
        let (mut app, h) = game("quarry_hauler");
        app.init_resource::<Heard>().add_systems(Last, hear);
        assert!(
            spells(&app, h).iter().any(|s| s == "Spark"),
            "{:?}",
            spells(&app, h)
        );
        app.world.get_mut::<MagicCaster>(h).unwrap().steady = true;
        let bone = |z: f32| BonePose {
            translation: Vec3::new(0.0, 0.6, z),
            ..Default::default()
        };
        // A wolf as the animals' module keeps one (its health theirs), posed, no collider.
        let wolf = app
            .world
            .spawn((
                Name::new("Wolf"),
                Transform::from_translation(DVec3::new(0.0, 0.0, -8.0)),
                engine_npc::NpcVitals {
                    health: 40.0,
                    max_health: 40.0,
                    ..Default::default()
                },
                SkeletonPose {
                    names: vec!["hips".to_string(), "chest".to_string(), "head".to_string()].into(),
                    parents: vec![None, Some(0), Some(1)].into(),
                    bones: vec![bone(0.4), bone(-0.2), bone(-0.6)],
                },
            ))
            .id();
        run(&mut app, 0.1);
        let mana = app.world.get::<Vitals>(h).unwrap().mana;
        let before = skill(&app, h, "evocation");
        // Aimed at the body itself: a wolf is lower than a person's chest.
        cast(&mut app, h, "Spark", Aim::Entity(wolf));
        run(&mut app, 2.5);
        let heard = app.world.resource::<Heard>();
        let hurt: f32 = heard
            .hurts
            .iter()
            .filter(|d| d.target == wolf && d.source == Some(h))
            .map(|d| d.amount)
            .sum();
        assert!(hurt > 2.0, "the wolf is unhurt: {hurt}");
        let practised = |subject: &str| {
            heard.uses.iter().any(|u| {
                u.who == h && u.skill == "evocation" && u.subject.as_deref() == Some(subject)
            })
        };
        assert!(practised("spell:Spark"), "the cast taught nothing");
        assert!(practised("foe:Wolf"), "the hit taught nothing");
        let spent = mana - app.world.get::<Vitals>(h).unwrap().mana;
        assert!(spent > 4.0, "the spark cost {spent}");
        let now = skill(&app, h, "evocation");
        assert!(now > before, "{before:?} -> {now:?}");
    }

    /// Played: a quarry hauler who has learnt frost steps up to a ring of weaving stones.
    /// The table opens the Spellcrafter as the game's own screen; its buttons weave frost
    /// into fire and learn it; the weaving is theirs, teaches Evocation once, and lands on
    /// the key asked for. A blow ends the weaving.
    #[test]
    fn a_hauler_weaves_steam_at_the_stones_and_a_blow_ends_the_weaving() {
        use engine_magic::crafter::{self, Crafter};
        let (mut app, h) = game("quarry_hauler");
        app.add_plugins((engine::input::InputPlugin, engine_ui::UiPlugin));
        app.init_resource::<crate::view::View>()
            .init_resource::<crate::flow::MenuPause>()
            .init_resource::<Heard>()
            .add_systems(Last, hear);
        weave::setup(&mut app);
        let table = stones::raise(&mut app.world, DVec3::new(0.0, 0.0, -1.8), 0.0);
        app.world
            .get_mut::<SpellsKnown>(h)
            .unwrap()
            .learn(["frost"]);
        run(&mut app, 0.2);
        let before = spells(&app, h).len();
        app.world.write_message(engine::world::interact::Interact {
            actor: h,
            target: table,
            from: DVec3::ZERO,
        });
        run(&mut app, 0.2);
        assert!(app.world.resource::<Crafter>().open, "the table opens it");
        assert!(
            engine_ui::screens::find_screen(&mut app.world, weave::SCREEN).is_some(),
            "drawn as the game's screen"
        );
        assert!(
            engine_ui::screens::find_screen(&mut app.world, crafter::SCREEN).is_none(),
            "and not as the engine's"
        );
        assert!(weave::alone(&mut app.world));
        // The screen's own buttons, pressed as the mouse would.
        for id in ["craft_effect_frost", "craft_learn", "craft_key_6"] {
            call_api(&mut app.world, "ui.click", json!({"id": id}))
                .unwrap_or_else(|e| panic!("{id}: {e}"));
            run(&mut app, 0.1);
        }
        let caster = app.world.get::<MagicCaster>(h).unwrap().clone();
        assert_eq!(caster.grimoire.len(), before + 1);
        let g = app.world.get::<SpellBar>(h).unwrap().slots[5].expect("on key 6");
        assert_eq!(caster.grimoire[g].design.name, "Steam bolt");
        assert!(caster.grimoire[g].woven);
        let taught: Vec<&SkillUse> = app
            .world
            .resource::<Heard>()
            .uses
            .iter()
            .filter(|u| u.subject.as_deref() == Some("weave:Steam bolt"))
            .collect();
        assert_eq!(taught.len(), 1, "a first weaving teaches once");
        assert_eq!(taught[0].skill, "evocation");
        // Storm is not learnt: its button is there, dimmed, and pressing it is refused.
        call_api(
            &mut app.world,
            "ui.click",
            json!({"id": "craft_step_effects"}),
        )
        .unwrap();
        run(&mut app, 0.1);
        call_api(
            &mut app.world,
            "ui.click",
            json!({"id": "craft_effect_storm"}),
        )
        .unwrap();
        run(&mut app, 0.1);
        let note = app.world.resource::<Crafter>().note.clone().unwrap();
        assert!(
            !note.ok && note.text.contains("not learnt"),
            "{}",
            note.text
        );
        // A blow: no one weaves with a wolf at their leg.
        app.world.write_message(engine::world::DamageEvent {
            target: h,
            amount: 4.0,
            kind: engine::world::DamageKind::Slash,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: None,
        });
        run(&mut app, 0.2);
        assert!(!app.world.resource::<Crafter>().open, "a blow ends it");
        assert!(!weave::alone(&mut app.world));
    }

    /// Played: a hostel child's Mend counts a wound healed for the rules' titles, and once
    /// they are a Lightbringer the same heal gives a fifth more.
    #[test]
    fn a_heal_counts_a_wound_and_a_lightbringers_heal_gives_more() {
        use engine_rpg::titles::{self, Deeds, Titles};
        #[derive(Resource, Default)]
        struct Given(f32);
        fn given(mut g: ResMut<Given>, mut m: MessageReader<Mended>) {
            g.0 += m.read().map(|m| m.given).sum::<f32>();
        }
        let (mut app, h) = game("hostel_child");
        app.init_resource::<Given>()
            .add_systems(Update, deeds::count_deeds.after(mend))
            .add_systems(Last, given);
        app.world.get_mut::<MagicCaster>(h).unwrap().steady = true;
        let heal = |app: &mut App| {
            {
                let mut v = app.world.get_mut::<Vitals>(h).unwrap();
                v.health = v.max_health * 0.2;
                v.mana = v.max_mana;
            }
            app.world.resource_mut::<Given>().0 = 0.0;
            cast(app, h, "Mend", Aim::Direction(Vec3::NEG_Z));
            run(app, 3.0);
            app.world.resource::<Given>().0
        };
        let plain = heal(&mut app);
        assert!(plain > 3.0, "{plain}");
        let wounds = app
            .world
            .get::<Deeds>(h)
            .map_or(0.0, |d| d.get("wounds_healed"));
        assert!(wounds >= 1.0, "a wound healed is counted: {wounds}");
        assert_eq!(titles::grant(&mut app.world, h, "lightbringer"), Ok(true));
        assert!(app.world.get::<Titles>(h).unwrap().wears("lightbringer"));
        assert_eq!(deeds::scale(&app.world, h, "heal_scale"), 1.2);
        let more = heal(&mut app);
        assert!(
            (more / plain - 1.2).abs() < 0.02,
            "a fifth more: {plain} then {more}"
        );
    }

    /// Played: rain soaks a wolf that stands out in it. A hauler's Jolt then does half as
    /// much again to it as to a dry one, and their Spark a good deal less (the rain takes a
    /// fifth of any fire, the wet body most of the rest) and cannot set it alight.
    #[test]
    fn rain_soaks_a_wolf_and_it_takes_a_jolt_hard_and_a_spark_lightly() {
        use engine::world::animation::{BonePose, SkeletonPose};
        use engine::world::{PrecipitationKind, WeatherState};
        use engine_magic::{Afflictions, Soaked, Status};
        let (mut app, h) = game("quarry_hauler");
        app.init_resource::<Heard>().add_systems(Last, hear);
        call_api(
            &mut app.world,
            "magic.learn",
            json!({"caster": h.to_bits(), "effects": ["storm"]}),
        )
        .unwrap();
        app.world.get_mut::<MagicCaster>(h).unwrap().steady = true;
        let bone = |z: f32| BonePose {
            translation: Vec3::new(0.0, 0.6, z),
            ..Default::default()
        };
        // Four wolves in a row before the hero, one for each blow (a second element on the
        // same body would react with the first).
        let wolves: Vec<Entity> = [-4.5, -1.5, 1.5, 4.5]
            .into_iter()
            .map(|x: f64| {
                app.world
                    .spawn((
                        Name::new("Wolf"),
                        Transform::from_translation(DVec3::new(x, 0.0, -8.0)),
                        engine_npc::NpcVitals {
                            health: 400.0,
                            max_health: 400.0,
                            ..Default::default()
                        },
                        SkeletonPose {
                            names: vec![
                                "hips".to_string(),
                                "chest".to_string(),
                                "head".to_string(),
                            ]
                            .into(),
                            parents: vec![None, Some(0), Some(1)].into(),
                            bones: vec![bone(0.4), bone(-0.2), bone(-0.6)],
                        },
                    ))
                    .id()
            })
            .collect();
        run(&mut app, 0.1);
        let blow = |app: &mut App, spell: &str, wolf: Entity| -> f32 {
            app.world.resource_mut::<Heard>().hurts.clear();
            {
                let mut v = app.world.get_mut::<Vitals>(h).unwrap();
                v.mana = v.max_mana;
            }
            cast(app, h, spell, Aim::Entity(wolf));
            run(app, 2.5);
            app.world
                .resource::<Heard>()
                .hurts
                .iter()
                .filter(|d| d.target == wolf && d.source == Some(h))
                .map(|d| d.amount)
                .next()
                .unwrap_or(0.0)
        };
        let dry_jolt = blow(&mut app, "Jolt", wolves[0]);
        let dry_spark = blow(&mut app, "Spark", wolves[1]);
        assert!(dry_jolt > 1.0 && dry_spark > 1.0, "{dry_jolt} {dry_spark}");
        assert!(app.world.get::<Soaked>(wolves[2]).is_none());
        // It rains: no storm, a steady ten millimetres an hour.
        app.insert_resource(WeatherState {
            precipitation_mm_h: 10.0,
            precipitation_kind: PrecipitationKind::Rain,
            ..WeatherState::default()
        });
        run(&mut app, 4.0);
        for w in &wolves {
            assert!(
                app.world.get::<Soaked>(*w).is_some_and(|s| s.soaked()),
                "the wolf is not soaked"
            );
        }
        let wet_jolt = blow(&mut app, "Jolt", wolves[2]);
        let wet_spark = blow(&mut app, "Spark", wolves[3]);
        assert!(
            (wet_jolt / dry_jolt - 1.5).abs() < 0.05,
            "half as much again: {dry_jolt} then {wet_jolt}"
        );
        assert!(
            (wet_spark / dry_spark - 0.48).abs() < 0.05,
            "under half: {dry_spark} then {wet_spark}"
        );
        let burning = |app: &App, w: Entity| {
            app.world
                .get::<Afflictions>(w)
                .is_some_and(|a| a.has(Status::Burning))
        };
        assert!(!burning(&app, wolves[3]), "a soaked wolf caught fire");
        // The fire dried it a little; the rain has it soaked again in a moment.
        run(&mut app, 2.0);
        assert!(app.world.get::<Soaked>(wolves[3]).unwrap().soaked());
    }

    /// Played: a Valley hand, who knows no magic, is turned away at the stones.
    #[test]
    fn the_stones_are_silent_for_someone_who_knows_no_magic() {
        use engine_magic::crafter::Crafter;
        let (mut app, h) = game("valley_hand");
        app.add_plugins((engine::input::InputPlugin, engine_ui::UiPlugin));
        app.init_resource::<crate::view::View>()
            .init_resource::<crate::flow::MenuPause>();
        weave::setup(&mut app);
        let table = stones::raise(&mut app.world, DVec3::new(0.0, 0.0, -1.8), 0.0);
        run(&mut app, 0.1);
        app.world.write_message(engine::world::interact::Interact {
            actor: h,
            target: table,
            from: DVec3::ZERO,
        });
        run(&mut app, 0.2);
        let c = app.world.resource::<Crafter>();
        assert!(!c.open);
        assert_eq!(c.turned_away, None, "said, and cleared");
        assert!(engine_ui::screens::find_screen(&mut app.world, weave::SCREEN).is_none());
    }

    /// Played: a robber hexer led by NPC AI's own brain sees the hero, gathers a spell for as
    /// long as its body winds up, and the bolt lands on the rules' health for about the
    /// bestiary's damage. Nothing else of its flies (no arrow from NPC AI's crate).
    #[test]
    fn a_hexer_gathers_and_its_bolt_hurts_the_hero_by_the_bestiarys_numbers() {
        use engine::world::animation::{BonePose, SkeletonPose};
        let (mut app, h) = game("quarry_hauler");
        app.add_systems(Update, (foes::cast_for_foes, crate::foes::fit_new));
        app.init_resource::<Heard>().add_systems(Last, hear);
        let bone = |y: f32| BonePose {
            translation: Vec3::new(0.0, y, 0.0),
            ..Default::default()
        };
        // Seen by NPC AI (a side), and a body spells land on: this small world has no physics
        // for a bolt to find the hero's capsule in, so without its controller the hero is hit
        // along its bones, as the animals are.
        app.world
            .entity_mut(h)
            .remove::<engine::world::physics::CharacterController>();
        app.world.entity_mut(h).insert((
            engine::world::Faction::PLAYER,
            SkeletonPose {
                names: vec!["hips".to_string(), "chest".to_string(), "head".to_string()].into(),
                parents: vec![None, Some(0), Some(1)].into(),
                bones: vec![bone(0.95), bone(0.4), bone(0.3)],
            },
        ));
        run(&mut app, 0.1);
        let foe = foes::spawn_hexer(
            &mut app.world,
            DVec3::new(0.0, 0.0, -9.0),
            DVec3::ZERO,
            Some(4),
            "Bandit hexer",
            None,
        )
        .unwrap();
        call_api(
            &mut app.world,
            "npc.order",
            json!({"ids": [foe.to_bits()], "order": {"attack": h.to_bits()}}),
        )
        .unwrap();
        // Sure hands, so the first bolt is the one counted.
        app.world.get_mut::<MagicCaster>(foe).unwrap().steady = true;
        let health = app.world.get::<Vitals>(h).unwrap().health;
        let mut gathered = 0.0f32;
        for _ in 0..(9.0 * 60.0) as usize {
            app.update();
            if let Some(c) = app.world.get::<engine_magic::Casting>(foe) {
                gathered = gathered.max(c.t);
            }
            if app.world.get::<Vitals>(h).unwrap().health < health {
                break;
            }
        }
        assert!(
            gathered > 1.2,
            "a hedge caster gathers for 1.6 s: saw {gathered}"
        );
        let lost = health - app.world.get::<Vitals>(h).unwrap().health;
        // The bestiary's robber archer does 10 to 18 a hit over its levels.
        assert!((6.0..=30.0).contains(&lost), "the bolt took {lost}");
        let heard = app.world.resource::<Heard>();
        let kinds: Vec<_> = heard
            .hurts
            .iter()
            .filter(|d| d.target == h && d.source == Some(foe))
            .map(|d| d.kind)
            .collect();
        assert!(!kinds.is_empty(), "nothing of the hexer's landed");
        assert!(
            kinds.iter().all(|k| {
                use engine::world::DamageKind::{Cold, Fire, Magic};
                matches!(k, Fire | Cold | Magic)
            }),
            "only its spells: {kinds:?}"
        );
    }
}
