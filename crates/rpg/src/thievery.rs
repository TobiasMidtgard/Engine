//! Thievery's rules (wiki play/thievery.md, play/stealth.md, the Lockcraft and Pickpocket rows of
//! play/skills.md): picking a lock pin by pin, opening one with its key, and lifting things from
//! someone's pockets.
//!
//! **Locks.** A lock has a difficulty 0..100 (Novice to Master, as containers' `lock`) and is
//! picked pin by pin, as real pin-tumbler locks are: under a little turning pressure only one
//! pin binds at a time (machining is never perfect, so the pins bind in an order of their own),
//! and lifting the binding pin to the shear line sets it, the plug turning a hair until the next
//! one binds. A lock has 2 pins (Novice) to 6 (Master). Pins that don't bind lift loosely and
//! drop back; the binding one is stiff. Let go of the binding pin with its top at the shear line
//! and it sets; push it past and it oversets: the plug slips back, every set pin drops, and the
//! pick may snap. The window at the shear line widens with Lockcraft and better picks and
//! narrows with the lock's difficulty; the Feel perk halves the breaks. This is the
//! single-pin picking of locksport rather than Oblivion's timing tumblers or Skyrim's sweep for
//! an angle: the feel of which pin binds is the skill, and the window is the hands.
//!
//! **Keys.** A lock with a `key` opens for anyone carrying that item; no skill, no crime.
//!
//! **Pockets.** Each thing in a pocket has its own chance, from Pickpocket, its weight and
//! worth, how alert the mark is, whether they sleep, whether you are behind them, and how much
//! light is on you. Worn things can't be lifted (until Strip); keys and seals need Keyring at
//! half chance otherwise; weapons need the Expert perk. A miss is felt: the mark knows, and it is
//! a crime (Kingdom Come: Deliverance's pickpockets are caught by the mark, not by a roll you
//! never see).

use engine_core::math::Rng;
use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_world::PersistentId;
use engine_world::interact::Interactable;
use serde_json::{Value, json};

use crate::RpgEvent;
use crate::api::{arg_str, arg_u32, bump, fail, push_events, teach, who};
use crate::items::Belongings;
use crate::records::RpgRecords;
use crate::skills::{SkillUse, Skills};
use crate::world::ItemContainer;

/// A lock on a door or a box: how hard it is (0..100), the key that opens it, whose it is
/// (picking someone else's is a crime when seen), and whether it is locked now. Registered and
/// saved, so a lock picked stays open. A container's `lock` level becomes one of these when the
/// container is first seen; a door's game keeps its door shut while its lock is locked.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lock {
    pub level: u32,
    /// The item id of its key ("halfbell_cell_key").
    pub key: Option<String>,
    pub owner: Option<String>,
    pub locked: bool,
}

impl Default for Lock {
    fn default() -> Self {
        Self {
            level: 0,
            key: None,
            owner: None,
            locked: true,
        }
    }
}

impl Lock {
    pub fn new(level: u32) -> Self {
        Self {
            level: level.min(100),
            ..Default::default()
        }
    }

    pub fn key(mut self, item: &str) -> Self {
        self.key = Some(item.into());
        self
    }

    pub fn owner(mut self, who: &str) -> Self {
        self.owner = Some(who.into());
        self
    }
}

/// The lock's rank by difficulty, as the wiki names them.
pub fn lock_word(level: u32) -> &'static str {
    match level {
        0..=24 => "Novice",
        25..=49 => "Apprentice",
        50..=74 => "Adept",
        75..=99 => "Expert",
        _ => "Master",
    }
}

/// Pins in a lock of this difficulty: 2 (Novice) .. 6 (Master).
pub fn pin_count(level: u32) -> usize {
    2 + (level.min(100) / 25) as usize
}

/// Half the height of the window at the shear line, as a fraction of a pin's travel: wide for an
/// easy lock in skilled hands with good picks, a hair for a master lock.
pub fn window(level: u32, lockcraft: u32, quality: f32) -> f32 {
    let base = 0.10 - 0.065 * level.min(100) as f32 / 100.0;
    let hands = 0.6 + 0.8 * lockcraft.min(100) as f32 / 100.0;
    (base * hands * quality.clamp(0.5, 2.0)).clamp(0.012, 0.16)
}

/// The chance an overset snaps the pick.
pub fn break_chance(level: u32, lockcraft: u32, feel: bool, quality: f32) -> f32 {
    let hard = 0.25 + 0.35 * level.min(100) as f32 / 100.0;
    let hands = 1.0 - 0.5 * lockcraft.min(100) as f32 / 100.0;
    let feel = if feel { 0.5 } else { 1.0 };
    (hard * hands * feel / quality.clamp(0.5, 2.0)).clamp(0.02, 0.9)
}

/// How fast a pin rises under the pick, its travel a second: the binding pin is stiff.
pub const LIFT_LOOSE: f32 = 1.6;
pub const LIFT_BINDING: f32 = 0.55;
/// How fast a pin that isn't held or set drops back, its travel a second.
pub const DROP: f32 = 2.5;

/// What the pick felt this step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickNote {
    /// A pin that doesn't bind: it springs up and drops back.
    Loose,
    /// The binding pin, lifting stiffly.
    Binding,
    /// The binding pin at the shear line (the hands feel the plug give).
    AtLine,
    /// A pin set; the next one binds.
    Set,
    /// Pushed past the line: every set pin dropped.
    Overset,
    /// The pick snapped.
    Broke,
    /// Every pin set: the plug turns.
    Opened,
}

/// A pick in a lock: the minigame's rules. The game draws it and feeds it the keys
/// ([`PickSession::step`]).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickSession {
    pub level: u32,
    /// Each pin's shear height, 0..1 of its travel.
    pub shear: Vec<f32>,
    /// The order the pins bind in.
    pub order: Vec<usize>,
    /// How far each pin is lifted, 0..1.
    pub lift: Vec<f32>,
    pub set: Vec<bool>,
    /// The pin under the pick.
    pub at: usize,
    /// Half the window at the shear line.
    pub window: f32,
    pub break_chance: f32,
    /// Lifting the pin under the pick.
    pub lifting: bool,
    pub oversets: u32,
    pub broken: u32,
    pub opened: bool,
    /// The last thing felt.
    pub note: Option<PickNote>,
    rng: Rng,
}

impl PickSession {
    /// A lock of `level` (its pins from `seed`: the same lock always has the same pins) in hands
    /// of `lockcraft` with picks of `quality` (1 common); `feel` is the Apprentice perk.
    pub fn new(level: u32, seed: u64, lockcraft: u32, feel: bool, quality: f32) -> Self {
        let n = pin_count(level);
        let mut rng = Rng::new(seed ^ 0x6c6f_636b_7069_6e73);
        let shear = (0..n).map(|_| 0.35 + 0.45 * rng.f32()).collect();
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = (rng.f32() * (i + 1) as f32) as usize;
            order.swap(i, j.min(i));
        }
        Self {
            level,
            shear,
            order,
            lift: vec![0.0; n],
            set: vec![false; n],
            at: 0,
            window: window(level, lockcraft, quality),
            break_chance: break_chance(level, lockcraft, feel, quality),
            lifting: false,
            oversets: 0,
            broken: 0,
            opened: false,
            note: None,
            rng: Rng::new(seed.rotate_left(17) ^ u64::from(lockcraft)),
        }
    }

    pub fn pins(&self) -> usize {
        self.shear.len()
    }

    /// The pin that binds now (the first in the order not yet set).
    pub fn binding(&self) -> Option<usize> {
        self.order.iter().copied().find(|&i| !self.set[i])
    }

    /// Moves the pick under pin `pin` (letting go of the one it held).
    pub fn move_to(&mut self, pin: usize) {
        self.at = pin.min(self.pins().saturating_sub(1));
        self.lifting = false;
    }

    /// One step of `dt` seconds with the pick lifting (`lift` held) or not. Returns what was felt
    /// when something happened (a set, an overset, a snap, the lock opening).
    pub fn step(&mut self, dt: f32, lift: bool) -> Option<PickNote> {
        if self.opened {
            return None;
        }
        let was = self.lifting;
        self.lifting = lift;
        let binding = self.binding();
        let at = self.at;
        let mut out = None;
        if lift && !self.set[at] {
            let stiff = binding == Some(at);
            let rate = if stiff { LIFT_BINDING } else { LIFT_LOOSE };
            self.lift[at] = (self.lift[at] + rate * dt).min(1.0);
            self.note = Some(if !stiff {
                PickNote::Loose
            } else if (self.lift[at] - self.shear[at]).abs() <= self.window {
                PickNote::AtLine
            } else {
                PickNote::Binding
            });
            if stiff && self.lift[at] > self.shear[at] + self.window {
                out = Some(self.overset());
            }
        } else if was && !lift && binding == Some(at) && !self.set[at] {
            // Let go: the binding pin sets if its top is at the shear line.
            if (self.lift[at] - self.shear[at]).abs() <= self.window {
                self.set[at] = true;
                self.lift[at] = self.shear[at];
                out = Some(if self.set.iter().all(|s| *s) {
                    self.opened = true;
                    PickNote::Opened
                } else {
                    PickNote::Set
                });
                self.note = out;
            }
        }
        for i in 0..self.pins() {
            if !self.set[i] && !(lift && i == at) {
                self.lift[i] = (self.lift[i] - DROP * dt).max(0.0);
            }
        }
        out
    }

    fn overset(&mut self) -> PickNote {
        self.oversets += 1;
        for i in 0..self.pins() {
            self.set[i] = false;
            self.lift[i] = 0.0;
        }
        self.lifting = false;
        let note = if self.rng.f32() < self.break_chance {
            self.broken += 1;
            PickNote::Broke
        } else {
            PickNote::Overset
        };
        self.note = Some(note);
        note
    }

    /// Set pins, for the screen.
    pub fn set_count(&self) -> usize {
        self.set.iter().filter(|s| **s).count()
    }
}

/// The chance a skilled hand opens a lock without the pins (an NPC, a companion, a script's
/// "pick it" for the player): even at equal skill, better than not.
pub fn auto_chance(level: u32, lockcraft: u32) -> f32 {
    (0.55 + (lockcraft as f32 - level as f32) / 60.0).clamp(0.03, 0.97)
}

/// The base experience for a lock opened by picking (more for harder locks).
pub fn lock_xp(level: u32) -> f32 {
    10.0 + 0.3 * level.min(100) as f32
}

// ------------------------------------------------------------------------------- pockets

/// One lift from someone's pockets, as the hands and the moment make it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PocketTry {
    /// Pickpocket, 0..100.
    pub skill: u32,
    pub weight_kg: f32,
    pub value_chits: u64,
    /// Worn or held (only Strip takes it).
    pub worn: bool,
    /// A key or a seal (Keyring).
    pub key: bool,
    /// A weapon (the Expert perk).
    pub weapon: bool,
    /// How alert the mark is, 0 (their own business) .. 1 (watching you).
    pub aware: f32,
    pub asleep: bool,
    /// You are behind them.
    pub behind: bool,
    /// How much light is on you, 0 (dark) .. 1 (lamp-lit or day).
    pub light: f32,
    /// Perks: light_touch, keyring, lift_weapons_and_components, strip.
    pub light_touch: bool,
    pub keyring: bool,
    pub lift_weapons: bool,
    pub strip: bool,
}

impl Default for PocketTry {
    fn default() -> Self {
        Self {
            skill: 15,
            weight_kg: 0.1,
            value_chits: 1,
            worn: false,
            key: false,
            weapon: false,
            aware: 0.0,
            asleep: false,
            behind: true,
            light: 0.5,
            light_touch: false,
            keyring: false,
            lift_weapons: false,
            strip: false,
        }
    }
}

/// The chance of lifting it unfelt, 0..0.95.
pub fn pocket_chance(t: &PocketTry) -> f32 {
    if (t.worn && !t.strip) || (t.weapon && !t.lift_weapons) {
        return 0.0;
    }
    let skill = t.skill.min(100) as f32 / 100.0;
    let mut p = 0.35 + 0.5 * skill;
    // Weight: a purse and a ring come easily; a loaf less so; a kilo of anything is hard.
    let small = if t.light_touch { 0.5 } else { 1.0 };
    p -= 0.22 * (t.weight_kg - 0.15).max(0.0).sqrt() * small;
    // Worth: people keep a hand on what matters to them.
    p -= 0.06 * (1.0 + t.value_chits as f32 / 10.0).log10();
    if t.key && !t.keyring {
        p *= 0.5;
    }
    p *= 1.0 - 0.75 * t.aware.clamp(0.0, 1.0);
    if t.asleep {
        p += 0.25;
    }
    if t.behind {
        p += 0.1;
    } else {
        p -= 0.15;
    }
    p *= 1.1 - 0.3 * t.light.clamp(0.0, 1.0);
    p.clamp(0.0, 0.95)
}

/// The base experience for a lift (more for worth).
pub fn pocket_xp(value_chits: u64) -> f32 {
    (4.0 + value_chits as f32 / 8.0).min(40.0)
}

/// A pocket try for `item` in the hands of someone with these skills.
pub fn pocket_try(records: &RpgRecords, skills: Option<&Skills>, item: &str) -> PocketTry {
    let def = records.items.get(item);
    let category = def.map(|d| d.category.as_str()).unwrap_or("");
    let has = |perk: &str| skills.is_some_and(|s| s.has_perk("pickpocket", perk));
    PocketTry {
        skill: skills.map_or(15, |s| s.level("pickpocket")),
        weight_kg: def.map_or(0.1, |d| d.weight_kg),
        value_chits: def.map_or(1, |d| u64::from(d.value_chits)),
        key: category == "key" || item.ends_with("_key") || item.contains("seal"),
        weapon: category == "weapon",
        light_touch: has("light_touch"),
        keyring: has("keyring"),
        lift_weapons: has("lift_weapons_and_components"),
        strip: has("strip"),
        ..Default::default()
    }
}

// ------------------------------------------------------------------------------- in the world

/// The item a pick is.
pub const LOCKPICK: &str = "lockpicks";

/// The lock on `target`: its [`Lock`], else its container's lock level (before the container
/// was first seen).
pub fn lock_on(world: &World, target: Entity) -> Option<Lock> {
    if let Some(l) = world.get::<Lock>(target) {
        return Some(l.clone());
    }
    world
        .get::<ItemContainer>(target)
        .filter(|c| c.lock > 0)
        .map(|c| Lock {
            owner: c.owner.clone(),
            ..Lock::new(c.lock)
        })
}

pub fn is_locked(world: &World, target: Entity) -> bool {
    lock_on(world, target).is_some_and(|l| l.locked)
}

/// What a lock is on, for subjects and screens: its name, else its container's label.
pub fn lock_name(world: &World, target: Entity) -> String {
    world
        .get::<Name>(target)
        .map(|n| n.as_str().to_string())
        .or_else(|| world.get::<ItemContainer>(target).map(|c| c.label.clone()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "lock".into())
}

/// The seed of a lock's pins, so the same lock always has the same pins: its saved id, else its
/// name and place.
pub fn lock_seed(world: &World, target: Entity) -> u64 {
    if let Some(id) = world.get::<PersistentId>(target) {
        return id.0;
    }
    let at = world
        .get::<Transform>(target)
        .map_or(DVec3::ZERO, |t| t.translation);
    crate::loot::hash(&format!(
        "lock:{}:{:.0},{:.0},{:.0}",
        lock_name(world, target),
        at.x * 10.0,
        at.y * 10.0,
        at.z * 10.0
    ))
}

/// Lockpicks `who` carries.
pub fn picks(world: &World, who: Entity) -> u32 {
    world
        .get::<Belongings>(who)
        .map_or(0, |b| b.count(LOCKPICK))
}

/// Whether `who` carries the key to `lock`.
pub fn has_key(world: &World, who: Entity, lock: &Lock) -> bool {
    lock.key
        .as_deref()
        .is_some_and(|k| world.get::<Belongings>(who).is_some_and(|b| b.count(k) > 0))
}

/// The pins of `target`'s lock in `who`'s hands, for the lock screen.
pub fn session(world: &World, who: Entity, target: Entity) -> Option<PickSession> {
    let lock = lock_on(world, target)?;
    let skills = world.get::<Skills>(who);
    let lockcraft = skills.map_or(0, |s| s.level("lockcraft"));
    let feel = skills.is_some_and(|s| s.has_perk("lockcraft", "feel"));
    // Steadied hands (a steadying brew) widen the window; shaking ones narrow it.
    Some(PickSession::new(
        lock.level,
        lock_seed(world, target),
        lockcraft,
        feel,
        crate::potions::steadiness(world, who),
    ))
}

/// Whether hands open a lock of `level` without feeling for the pins: Quick hands (Novice
/// locks), Master key (any lock short of Master).
pub fn opens_at_once(skills: Option<&Skills>, level: u32) -> bool {
    let has = |p: &str| skills.is_some_and(|s| s.has_perk("lockcraft", p));
    (has("quick_hands") && level < 25) || (has("master_key") && level < 100)
}

/// Opens `target`'s lock (a key, a pick, the story). It stays open: the lock is saved.
pub fn open_lock(world: &mut World, target: Entity) {
    set_locked(world, target, false);
}

fn set_locked(world: &mut World, target: Entity, locked: bool) {
    let mut verb = None;
    if let Some(mut c) = world.get_mut::<ItemContainer>(target) {
        if !locked {
            c.lock = 0;
        }
        verb = Some(crate::world::container_verb(&c, locked));
    }
    if let Some(mut l) = world.get_mut::<Lock>(target) {
        l.locked = locked;
    }
    if let (Some(v), Some(mut i)) = (verb, world.get_mut::<Interactable>(target)) {
        i.verb = v;
    }
}

/// What came of picking `target`'s lock, at the lock screen or by a quick roll: the snapped
/// picks are used up, an open lock teaches Lockcraft by its difficulty and is opened, and it is
/// told (a crime when it was someone's and someone saw).
pub fn picked(
    world: &mut World,
    who: Entity,
    target: Entity,
    opened: bool,
    broken: u32,
) -> Result<Value, String> {
    let lock = lock_on(world, target).ok_or("no lock there")?;
    let mut events = Vec::new();
    let mut left = picks(world, who);
    let broken = broken.min(left);
    if broken > 0 {
        if let Some(mut b) = world.get_mut::<Belongings>(who) {
            b.remove(LOCKPICK, broken)?;
        }
        left -= broken;
        events.push(RpgEvent::PickBroke { who, left });
    }
    let opened = opened && lock.locked;
    if opened {
        open_lock(world, target);
        events.push(RpgEvent::Unlocked {
            who,
            target,
            how: "picked".into(),
            owner: lock.owner.clone(),
        });
    }
    push_events(world, events);
    if opened {
        let name = lock_name(world, target);
        teach(
            world,
            who,
            SkillUse::new(who, "lockcraft", lock_xp(lock.level))
                .on(format!("lock:{name}"))
                .difficulty(lock.level as f32),
        );
    }
    bump(world);
    Ok(json!({"ok": true, "opened": opened, "broken": broken, "picks": left}))
}

/// Picks `target`'s lock with one roll (a companion, a script, the game without its screen): the
/// key if carried, at once with Quick hands or Master key, else [`auto_chance`] with a pick
/// that snaps on a miss. `roll` (0..1) is for tests.
pub fn pick_lock(
    world: &mut World,
    who: Entity,
    target: Entity,
    roll: Option<f32>,
) -> Result<Value, String> {
    let Some(lock) = lock_on(world, target).filter(|l| l.locked) else {
        return Ok(fail("not locked"));
    };
    if has_key(world, who, &lock) {
        return unlock(world, who, target);
    }
    let skills = world.get::<Skills>(who);
    if opens_at_once(skills, lock.level) {
        return picked(world, who, target, true, 0);
    }
    if picks(world, who) == 0 {
        return Ok(fail("no lockpicks"));
    }
    let lockcraft = skills.map_or(0, |s| s.level("lockcraft"));
    let chance = auto_chance(lock.level, lockcraft);
    let roll = roll.unwrap_or_else(|| {
        let now = world
            .get_resource::<Time>()
            .map_or(0, |t| t.elapsed_secs_f64().to_bits());
        Rng::new(now ^ who.to_bits() ^ lock_seed(world, target).rotate_left(7)).f32()
    });
    let opened = roll < chance;
    let mut out = picked(world, who, target, opened, u32::from(!opened))?;
    out["chance"] = json!(chance);
    Ok(out)
}

/// Opens `target`'s lock with its key, if `who` carries it.
pub fn unlock(world: &mut World, who: Entity, target: Entity) -> Result<Value, String> {
    let Some(lock) = lock_on(world, target).filter(|l| l.locked) else {
        return Ok(fail("not locked"));
    };
    if lock.key.is_none() {
        return Ok(fail("it has no key"));
    }
    if !has_key(world, who, &lock) {
        return Ok(fail("you don't have its key"));
    }
    open_lock(world, target);
    push_events(
        world,
        vec![RpgEvent::Unlocked {
            who,
            target,
            how: "key".into(),
            owner: lock.owner,
        }],
    );
    bump(world);
    Ok(json!({"ok": true, "opened": true}))
}

/// The moment of a lift, as the game sees it: how alert the mark is, asleep, whether you are
/// behind them, and the light on you (0 dark .. 1 day).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moment {
    pub aware: f32,
    pub asleep: bool,
    pub behind: bool,
    pub light: f32,
}

impl Default for Moment {
    fn default() -> Self {
        Self {
            aware: 0.0,
            asleep: false,
            behind: true,
            light: 0.5,
        }
    }
}

impl Moment {
    fn on(self, mut t: PocketTry) -> PocketTry {
        t.aware = self.aware;
        t.asleep = self.asleep;
        t.behind = self.behind;
        t.light = self.light;
        t
    }

    fn from_args(args: &Value) -> Self {
        let d = Self::default();
        let f = |k: &str, d: f32| args.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32);
        let b = |k: &str, d: bool| args.get(k).and_then(Value::as_bool).unwrap_or(d);
        Self {
            aware: f("aware", d.aware),
            asleep: b("asleep", d.asleep),
            behind: b("behind", d.behind),
            light: f("light", d.light),
        }
    }
}

/// One thing in someone's pockets, and the chance of lifting it unfelt.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InPocket {
    /// The item id ("chit" for the purse).
    pub item: String,
    pub name: String,
    pub count: u32,
    pub worn: bool,
    pub weight_kg: f32,
    pub value_chits: u64,
    pub chance: f32,
}

/// What a purse weighs, whatever is in it.
pub const PURSE_KG: f32 = 0.15;

/// What `victim` carries, and `who`'s chance at each in this moment. The purse first.
pub fn pockets(world: &World, who: Entity, victim: Entity, mut m: Moment) -> Vec<InPocket> {
    let records = world.resource::<RpgRecords>();
    let skills = world.get::<Skills>(who);
    // Light Fingers (a title): a mark notices a hand in their pocket less.
    if let Some(t) = world.get::<crate::titles::Titles>(who) {
        m.aware *= t.scale("mark_aware_scale");
    }
    // A mark put to sleep (a nightcap, a smoke) sleeps (crate::potions).
    if crate::potions::has(world, victim, "asleep") {
        m.asleep = true;
        m.aware = 0.0;
    }
    let Some(bag) = world.get::<Belongings>(victim) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if bag.chits > 0 {
        let t = m.on(PocketTry {
            weight_kg: PURSE_KG,
            value_chits: bag.chits,
            ..pocket_try(records, skills, "chit")
        });
        out.push(InPocket {
            item: "chit".into(),
            name: "Purse".into(),
            count: bag.chits.min(u64::from(u32::MAX)) as u32,
            worn: false,
            weight_kg: PURSE_KG,
            value_chits: bag.chits,
            chance: pocket_chance(&t),
        });
    }
    for s in &bag.stacks {
        let def = records.items.get(&s.item);
        let mut t = pocket_try(records, skills, &s.item);
        t.worn = s.worn.is_some();
        t.weight_kg *= s.count as f32;
        t.value_chits *= u64::from(s.count);
        let t = m.on(t);
        out.push(InPocket {
            item: s.item.clone(),
            name: def.map_or(s.item.clone(), |d| d.name.clone()),
            count: s.count,
            worn: t.worn,
            weight_kg: t.weight_kg,
            value_chits: t.value_chits,
            chance: pocket_chance(&t),
        });
    }
    out
}

/// `who` reaches into `victim`'s pockets for `item` (all of that stack; "chit" for the purse).
/// Unfelt, it is theirs, marked stolen, and Pickpocket learns by its worth; felt, nothing is
/// taken and the victim knows ([`RpgEvent::Caught`], a crime). `roll` (0..1) is for tests.
pub fn pickpocket(
    world: &mut World,
    who: Entity,
    victim: Entity,
    item: &str,
    m: Moment,
    roll: Option<f32>,
) -> Result<Value, String> {
    let list = pockets(world, who, victim, m);
    // Of several stacks of it, the loose one.
    let Some(p) = list
        .iter()
        .filter(|p| p.item == item)
        .min_by_key(|p| p.worn)
        .cloned()
    else {
        return Ok(fail("they don't carry that"));
    };
    if p.chance <= 0.0 {
        return Ok(fail(if p.worn {
            "they are wearing it"
        } else {
            "your hands can't lift that yet"
        }));
    }
    let name = world
        .get::<Name>(victim)
        .map_or("someone".to_string(), |n| n.as_str().to_string());
    let roll = roll.unwrap_or_else(|| {
        let now = world
            .get_resource::<Time>()
            .map_or(0, |t| t.elapsed_secs_f64().to_bits());
        Rng::new(now ^ who.to_bits() ^ victim.to_bits().rotate_left(13) ^ crate::loot::hash(item))
            .f32()
    });
    if roll >= p.chance {
        push_events(
            world,
            vec![RpgEvent::Caught {
                who,
                victim,
                name,
                item: item.to_string(),
            }],
        );
        bump(world);
        return Ok(json!({"ok": true, "lifted": false, "caught": true, "chance": p.chance}));
    }
    let records = world.resource::<RpgRecords>().clone();
    // What a robber took off you is yours again when you lift it back (not stolen).
    let my_name = world
        .get::<Name>(who)
        .map_or(String::new(), |n| n.as_str().to_string());
    let yours = item != "chit"
        && !my_name.is_empty()
        && world.get::<Belongings>(victim).is_some_and(|b| {
            b.stacks.iter().any(|s| {
                s.item == item && s.worn.is_none() && s.stolen_from.as_deref() == Some(&my_name)
            })
        });
    {
        let Some(mut theirs) = world.get_mut::<Belongings>(victim) else {
            return Ok(fail("they carry nothing"));
        };
        if item == "chit" {
            theirs.chits -= p.value_chits;
            theirs.dirty = true;
        } else {
            theirs.remove(item, p.count)?;
        }
    }
    if world.get::<Belongings>(who).is_none() {
        world.entity_mut(who).insert(Belongings::default());
    }
    if let Some(mut mine) = world.get_mut::<Belongings>(who) {
        if item == "chit" {
            mine.chits += p.value_chits;
            mine.dirty = true;
        } else {
            mine.add(&records, item, p.count, (!yours).then_some(name.as_str()))?;
        }
    }
    let count = if item == "chit" {
        p.value_chits.min(u64::from(u32::MAX)) as u32
    } else {
        p.count
    };
    push_events(
        world,
        vec![RpgEvent::Took {
            who,
            item: item.to_string(),
            count,
            from: Some(name.clone()),
        }]
        .into_iter()
        .chain((!yours).then(|| RpgEvent::Stole {
            who,
            item: item.to_string(),
            count,
            owner: name.clone(),
        }))
        .collect(),
    );
    // A pocket picked unfelt counts toward Light Fingers (not one taken back from a robber).
    if !yours {
        crate::titles::count(world, who, "pockets", 1.0);
    }
    teach(
        world,
        who,
        SkillUse::new(who, "pickpocket", pocket_xp(p.value_chits))
            .on(format!("pocket:{name}"))
            .difficulty((1.0 - p.chance) * 100.0),
    );
    bump(world);
    Ok(
        json!({"ok": true, "lifted": true, "caught": false, "chance": p.chance,
              "item": item, "count": count, "yours": yours}),
    )
}

// ------------------------------------------------------------------------------ slipping in

/// How much easier slipping a thing in is than lifting it: nothing has to come out, and nobody
/// keeps a hand on what they don't know they have.
pub const PLANT_EASE: f32 = 0.1;

/// What `who` could slip into `victim`'s pockets (what they carry loose: not worn, not money,
/// not a quest's), each once, with the chance of doing it unfelt in this moment: stolen things
/// first (the point of it), then by worth. Weight tells as for a lift; worth doesn't.
pub fn slips(world: &World, who: Entity, victim: Entity, mut m: Moment) -> Vec<InPocket> {
    if world.get::<Belongings>(victim).is_none() {
        return Vec::new();
    }
    let Some(bag) = world.get::<Belongings>(who) else {
        return Vec::new();
    };
    let records = world.resource::<RpgRecords>();
    let skills = world.get::<Skills>(who);
    if let Some(t) = world.get::<crate::titles::Titles>(who) {
        m.aware *= t.scale("mark_aware_scale");
    }
    if crate::potions::has(world, victim, "asleep") {
        m.asleep = true;
        m.aware = 0.0;
    }
    let mut out: Vec<(bool, InPocket)> = Vec::new();
    for s in &bag.stacks {
        let def = records.items.get(&s.item);
        let category = def.map_or("", |d| d.category.as_str());
        if s.worn.is_some() || category == "quest" || category == "money" {
            continue;
        }
        let stolen = s.stolen_from.is_some();
        if let Some(at) = out.iter().position(|(_, p)| p.item == s.item) {
            // One row a thing: the stolen stack's if any.
            out[at].0 |= stolen;
            continue;
        }
        let mut t = pocket_try(records, skills, &s.item);
        t.value_chits = 0;
        // Slipping a blade in needs no perk; its weight still tells.
        t.weapon = false;
        let t = m.on(t);
        let chance = pocket_chance(&t);
        out.push((
            stolen,
            InPocket {
                item: s.item.clone(),
                name: def.map_or(s.item.replace('_', " "), |d| d.name.clone()),
                count: 1,
                worn: false,
                weight_kg: t.weight_kg,
                value_chits: def.map_or(0, |d| u64::from(d.value_chits)),
                chance: if chance > 0.0 {
                    (chance + PLANT_EASE).min(0.95)
                } else {
                    0.0
                },
            },
        ));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.value_chits.cmp(&a.1.value_chits)));
    out.into_iter().map(|(_, p)| p).collect()
}

/// Slips one `item` of `who`'s into `victim`'s pockets. Unfelt, it goes as it was: a stolen
/// thing stays its owner's wherever it is (the stolen stack goes first). Felt, nothing moves
/// and they know a hand was in their pocket ([`RpgEvent::Caught`], as for a lift). `roll`
/// (0..1) for tests.
pub fn plant(
    world: &mut World,
    who: Entity,
    victim: Entity,
    item: &str,
    m: Moment,
    roll: Option<f32>,
) -> Result<Value, String> {
    let Some(p) = slips(world, who, victim, m)
        .into_iter()
        .find(|p| p.item == item)
    else {
        return Ok(fail("you carry none of that loose"));
    };
    if p.chance <= 0.0 {
        return Ok(fail("your hands can't slip that in yet"));
    }
    let name = world
        .get::<Name>(victim)
        .map_or("someone".to_string(), |n| n.as_str().to_string());
    let roll = roll.unwrap_or_else(|| {
        let now = world
            .get_resource::<Time>()
            .map_or(0, |t| t.elapsed_secs_f64().to_bits());
        Rng::new(now ^ who.to_bits().rotate_left(7) ^ victim.to_bits() ^ crate::loot::hash(item))
            .f32()
    });
    if roll >= p.chance {
        push_events(
            world,
            vec![RpgEvent::Caught {
                who,
                victim,
                name,
                item: item.to_string(),
            }],
        );
        bump(world);
        return Ok(json!({"ok": true, "planted": false, "caught": true, "chance": p.chance}));
    }
    let one = {
        let mut mine = world
            .get_mut::<Belongings>(who)
            .ok_or("you carry nothing")?;
        let loose = |s: &crate::items::Stack| s.item == item && s.worn.is_none();
        let at = mine
            .stacks
            .iter()
            .position(|s| loose(s) && s.stolen_from.is_some())
            .or_else(|| mine.stacks.iter().position(loose))
            .ok_or("you carry none of that loose")?;
        let mut one = mine.stacks[at].clone();
        one.count = 1;
        if mine.stacks[at].count > 1 {
            mine.stacks[at].count -= 1;
        } else {
            mine.stacks.remove(at);
        }
        mine.dirty = true;
        one
    };
    let stolen_from = one.stolen_from.clone();
    {
        let mut theirs = world
            .get_mut::<Belongings>(victim)
            .ok_or("they have no pockets")?;
        match theirs.stacks.iter_mut().find(|s| {
            s.item == one.item
                && s.worn.is_none()
                && s.stolen_from == one.stolen_from
                && s.quality == one.quality
                && s.enchant.is_none()
                && one.enchant.is_none()
        }) {
            Some(s) => s.count += 1,
            None => theirs.stacks.push(one),
        }
        theirs.dirty = true;
    }
    teach(
        world,
        who,
        SkillUse::new(who, "pickpocket", pocket_xp(0) * 0.5)
            .on(format!("plant:{name}"))
            .difficulty((1.0 - p.chance) * 100.0),
    );
    bump(world);
    Ok(
        json!({"ok": true, "planted": true, "caught": false, "chance": p.chance, "item": item,
              "stolen_from": stolen_from}),
    )
}

fn target(world: &mut World, args: &Value, key: &str) -> Result<Entity, String> {
    let sel = args
        .get(key)
        .ok_or_else(|| format!("'{key}' (an entity id or name) is needed"))?;
    resolve_entity(world, sel)
}

/// The thief's calls: `rpg.lock_info`, `rpg.lock`, `rpg.unlock`, `rpg.pick_lock`, `rpg.picked`,
/// `rpg.pockets`, `rpg.pickpocket`, `rpg.slips`, `rpg.plant`.
pub fn register(app: &mut App) {
    app.register_api(
        "rpg.lock_info",
        "A lock and the player's (or `who`'s) hands on it: {target} -> {locked, level, word, \
         pins, key, has_key, owner, picks, lockcraft, window, break_chance, chance (a quick \
         roll's), at_once}.",
        r#"{"target": "Halfbell cell door"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let t = target(world, &args, "target")?;
            let Some(lock) = lock_on(world, t) else {
                return Ok(json!({"locked": false, "level": 0}));
            };
            let skills = world.get::<Skills>(e);
            let lockcraft = skills.map_or(0, |s| s.level("lockcraft"));
            let feel = skills.is_some_and(|s| s.has_perk("lockcraft", "feel"));
            Ok(json!({
                "locked": lock.locked, "level": lock.level, "word": lock_word(lock.level),
                "pins": pin_count(lock.level), "key": lock.key, "has_key": has_key(world, e, &lock),
                "owner": lock.owner, "picks": picks(world, e), "lockcraft": lockcraft,
                "window": window(lock.level, lockcraft, 1.0),
                "break_chance": break_chance(lock.level, lockcraft, feel, 1.0),
                "chance": auto_chance(lock.level, lockcraft),
                "at_once": opens_at_once(skills, lock.level),
            }))
        },
    )
    .register_api(
        "rpg.lock",
        "Puts a lock on a door or a box, or changes it: {target, level (0..100), key (item id), \
         owner, locked (default true)}. Fields left out stay as they are.",
        r#"{"target": "Halfbell cell door", "level": 40, "key": "halfbell_cell_key", "locked": true}"#,
        |world, args| {
            let t = target(world, &args, "target")?;
            let mut lock = lock_on(world, t).unwrap_or_default();
            if let Some(level) = args.get("level").and_then(Value::as_u64) {
                lock.level = (level as u32).min(100);
            }
            if let Some(key) = args.get("key").and_then(Value::as_str) {
                lock.key = Some(key.to_string()).filter(|k| !k.is_empty());
            }
            if let Some(owner) = args.get("owner").and_then(Value::as_str) {
                lock.owner = Some(owner.to_string()).filter(|o| !o.is_empty());
            }
            let locked = args.get("locked").and_then(Value::as_bool).unwrap_or(true);
            world.entity_mut(t).insert(lock.clone());
            set_locked(world, t, locked);
            bump(world);
            Ok(json!({"ok": true, "locked": locked, "level": lock.level}))
        },
    )
    .register_api(
        "rpg.unlock",
        "Opens a lock with its key, if the player (or `who`) carries it: {target} -> {ok, why}.",
        r#"{"target": "Halfbell cell door"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let t = target(world, &args, "target")?;
            unlock(world, e, t)
        },
    )
    .register_api(
        "rpg.pick_lock",
        "Picks a lock in one roll, without the lock screen (companions, scripts): the key if \
         carried, at once with Quick hands or Master key, else by Lockcraft against the lock, \
         a pick snapping on a miss: {target} -> {ok, opened, broken, picks, chance, why}.",
        r#"{"target": "Strongbox"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let t = target(world, &args, "target")?;
            let roll = args.get("roll").and_then(Value::as_f64).map(|r| r as f32);
            pick_lock(world, e, t, roll)
        },
    )
    .register_api(
        "rpg.picked",
        "The lock screen's outcome: {target, opened, broken (picks snapped)}. Snapped picks are \
         used up; an opened lock teaches Lockcraft and stays open; picking someone's is a crime \
         when seen.",
        r#"{"target": "Strongbox", "opened": true, "broken": 1}"#,
        |world, args| {
            let e = who(world, &args)?;
            let t = target(world, &args, "target")?;
            let opened = args.get("opened").and_then(Value::as_bool).unwrap_or(false);
            picked(world, e, t, opened, arg_u32(&args, "broken", 0))
        },
    )
    .register_api(
        "rpg.pockets",
        "What someone carries and the player's (or `who`'s) chance at each, in this moment: \
         {victim, aware (0..1), asleep, behind (default true), light (0 dark..1 day)} -> \
         [{item, name, count, worn, weight_kg, value_chits, chance}], the purse (\"chit\") first.",
        r#"{"victim": "Hob Garrow", "behind": true, "light": 0.2}"#,
        |world, args| {
            let e = who(world, &args)?;
            let v = target(world, &args, "victim")?;
            let m = Moment::from_args(&args);
            Ok(serde_json::to_value(pockets(world, e, v, m)).unwrap_or_default())
        },
    )
    .register_api(
        "rpg.pickpocket",
        "Lifts a thing (all of that stack; \"chit\" the purse) from someone's pockets: {victim, \
         item, aware, asleep, behind, light} -> {ok, lifted, caught, chance, why}. Unfelt, it is \
         the thief's, marked stolen; felt, nothing is taken and the victim raises the hue.",
        r#"{"victim": "Hob Garrow", "item": "halfbell_cell_key"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let v = target(world, &args, "victim")?;
            let item = arg_str(&args, "item")?.to_string();
            let roll = args.get("roll").and_then(Value::as_f64).map(|r| r as f32);
            pickpocket(world, e, v, &item, Moment::from_args(&args), roll)
        },
    )
    .register_api(
        "rpg.slips",
        "What the player (or `who`) could slip into someone's pockets, in this moment: {victim, \
         aware, asleep, behind, light} -> [{item, name, chance, ...}], stolen things first.",
        r#"{"victim": "Hob Garrow"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let v = target(world, &args, "victim")?;
            let m = Moment::from_args(&args);
            Ok(serde_json::to_value(slips(world, e, v, m)).unwrap_or_default())
        },
    )
    .register_api(
        "rpg.plant",
        "Slips one thing the player carries loose into someone's pockets: {victim, item, aware, \
         asleep, behind, light} -> {ok, planted, caught, chance, stolen_from}. Unfelt, it is \
         theirs to carry, a stolen thing still its owner's; felt, nothing moves and the victim \
         raises the hue.",
        r#"{"victim": "Hob Garrow", "item": "good_coat"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let v = target(world, &args, "victim")?;
            let item = arg_str(&args, "item")?.to_string();
            let roll = args.get("roll").and_then(Value::as_f64).map(|r| r as f32);
            plant(world, e, v, &item, Moment::from_args(&args), roll)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a session as a careful hand would: under each pin in turn, lift; a loose pin is let
    /// go and the next tried; the binding pin is let go as soon as it is felt at the line.
    fn careful(s: &mut PickSession, dt: f32) -> Vec<PickNote> {
        let mut felt = Vec::new();
        let mut steps = 0;
        while !s.opened && steps < 200_000 && s.broken == 0 {
            steps += 1;
            let note = s.step(dt, true);
            if let Some(n) = note {
                felt.push(n);
                continue;
            }
            match s.note {
                Some(PickNote::AtLine) => {
                    if let Some(n) = s.step(dt, false) {
                        felt.push(n);
                    }
                }
                Some(PickNote::Loose) if s.lift[s.at] >= 1.0 => {
                    let next = (s.at + 1) % s.pins();
                    s.move_to(next);
                }
                _ => {}
            }
            if s.set[s.at] {
                let next = (s.at + 1) % s.pins();
                s.move_to(next);
            }
        }
        felt
    }

    #[test]
    fn harder_locks_have_more_pins_and_a_narrower_line() {
        assert_eq!(pin_count(0), 2);
        assert_eq!(pin_count(30), 3);
        assert_eq!(pin_count(100), 6);
        assert!(window(10, 20, 1.0) > window(90, 20, 1.0));
        assert!(window(50, 80, 1.0) > window(50, 10, 1.0));
        assert!(break_chance(50, 20, true, 1.0) < break_chance(50, 20, false, 1.0));
        // The same lock always has the same pins.
        let a = PickSession::new(60, 7, 20, false, 1.0);
        let b = PickSession::new(60, 7, 80, true, 1.0);
        assert_eq!((a.shear.clone(), a.order.clone()), (b.shear, b.order));
        assert_ne!(a.shear, PickSession::new(60, 8, 20, false, 1.0).shear);
        let mut order = a.order.clone();
        order.sort_unstable();
        assert_eq!(order, (0..a.pins()).collect::<Vec<_>>());
    }

    #[test]
    fn a_careful_hand_opens_a_lock_pin_by_pin() {
        let mut s = PickSession::new(40, 99, 30, false, 1.0);
        let felt = careful(&mut s, 1.0 / 120.0);
        assert!(s.opened, "{felt:?}");
        assert_eq!(
            felt.iter().filter(|n| **n == PickNote::Set).count(),
            s.pins() - 1
        );
        assert_eq!(felt.last(), Some(&PickNote::Opened));
        assert_eq!(s.oversets, 0);
    }

    #[test]
    fn only_the_binding_pin_sets_and_pushing_past_the_line_drops_them_all() {
        let mut s = PickSession::new(60, 3, 20, false, 1.0);
        let first = s.binding().unwrap();
        let other = (0..s.pins()).find(|&i| i != first).unwrap();
        // A loose pin lifts fast and drops back when let go.
        s.move_to(other);
        for _ in 0..30 {
            s.step(1.0 / 60.0, true);
        }
        assert_eq!(s.note, Some(PickNote::Loose));
        assert!(s.lift[other] > 0.7);
        assert_eq!(s.step(1.0 / 60.0, false), None);
        assert!(!s.set[other]);
        for _ in 0..60 {
            s.step(1.0 / 60.0, false);
        }
        assert_eq!(s.lift[other], 0.0);
        // Set the binding pin, then push the next one past its line.
        s.move_to(first);
        while s.note != Some(PickNote::AtLine) {
            s.step(1.0 / 240.0, true);
        }
        assert_eq!(s.step(1.0 / 240.0, false), Some(PickNote::Set));
        let second = s.binding().unwrap();
        s.move_to(second);
        let mut got = None;
        for _ in 0..2000 {
            if let Some(n) = s.step(1.0 / 60.0, true) {
                got = Some(n);
                break;
            }
        }
        assert!(
            matches!(got, Some(PickNote::Overset | PickNote::Broke)),
            "{got:?}"
        );
        assert_eq!(s.set_count(), 0, "an overset drops every set pin");
        assert_eq!(s.oversets, 1);
    }

    #[test]
    fn rough_hands_snap_picks_on_hard_locks_and_feel_saves_them() {
        let breaks = |feel: bool| {
            (0..400u64)
                .filter(|&seed| {
                    let mut s = PickSession::new(80, seed, 10, feel, 1.0);
                    let pin = s.binding().unwrap();
                    s.move_to(pin);
                    // The first overset: does the pick survive it?
                    (0..1000).find_map(|_| s.step(1.0 / 30.0, true)) == Some(PickNote::Broke)
                })
                .count()
        };
        let (rough, felt) = (breaks(false), breaks(true));
        assert!(rough > 120 && felt < rough * 2 / 3, "{rough} {felt}");
    }

    #[test]
    fn pockets_give_by_skill_weight_worth_and_the_moment() {
        let purse = PocketTry {
            weight_kg: 0.1,
            value_chits: 12,
            ..Default::default()
        };
        let p = pocket_chance(&purse);
        assert!((0.3..0.7).contains(&p), "{p}");
        let skilled = pocket_chance(&PocketTry { skill: 80, ..purse });
        assert!(skilled > p + 0.2);
        let heavy = pocket_chance(&PocketTry {
            weight_kg: 1.5,
            ..purse
        });
        assert!(heavy < p - 0.15, "{heavy} {p}");
        let watched = pocket_chance(&PocketTry {
            aware: 1.0,
            ..purse
        });
        assert!(watched < p * 0.4);
        let asleep_dark = pocket_chance(&PocketTry {
            asleep: true,
            light: 0.0,
            ..purse
        });
        assert!(asleep_dark > p + 0.25);
        let face_to_face = pocket_chance(&PocketTry {
            behind: false,
            ..purse
        });
        assert!(face_to_face < p - 0.2);
        assert_eq!(
            pocket_chance(&PocketTry {
                worn: true,
                ..purse
            }),
            0.0
        );
        assert!(
            pocket_chance(&PocketTry {
                worn: true,
                strip: true,
                ..purse
            }) > 0.0
        );
        assert_eq!(
            pocket_chance(&PocketTry {
                weapon: true,
                ..purse
            }),
            0.0
        );
        let key = pocket_chance(&PocketTry { key: true, ..purse });
        let keyring = pocket_chance(&PocketTry {
            key: true,
            keyring: true,
            ..purse
        });
        assert!(key < p * 0.75 && keyring > key, "{key} {keyring} {p}");
    }
}
