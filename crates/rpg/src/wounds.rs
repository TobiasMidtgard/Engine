//! Wounds that stay, and gear that wears (wiki play/injuries.md; crafting/smithing.md,
//! "Condition and repair").
//!
//! * **Armour by the part that is hit.** Each piece's rating comes off the physical blows that
//!   land on what it covers: in full against a cut, half against a stab (the gaps), a quarter
//!   against a crushing blow, and always a tenth gets through ([`armour_cut`]). The rules apply
//!   it to blows nobody else judged (bites, arrows, traps); the combat module judges melee on
//!   its own zones, and the game hands it the same armour. Where a blow landed comes from the
//!   combat module's `BodyHit`, or from how high it struck ([`zone_at`]).
//! * **Wounds stay.** The combat module writes `BodyInjuries` (0..1 per zone). A scratch
//!   (under [`INJURED`]) fades on its own within hours; anything worse doesn't heal until it is
//!   treated. A zone is **injured** from [`INJURED`] and **crippled** from [`CRIPPLED`]; what
//!   that costs is [`effects`] (a hurt head fizzles spells, a hurt sword arm hits softer, a hurt
//!   chest breathes short). Dressed wounds heal over a day or two, three times faster asleep.
//!   The world's people bind their own an hour after a fight ([`SELF_BIND_H`]); those who
//!   travel with the player wait for them (or a healer) to see to it.
//! * **Treatment** (`rpg.treat`, on the player or anyone else, `from` whose pack): a bandage
//!   stops the bleeding and dresses every open wound; a
//!   splint frees a locked joint for a day ([`SPLINT_H`]); a healer closes every wound for a
//!   price and leaves no scar; a strong healing potion closes the worst one; Vitalism's Mend,
//!   Regrow and the necromancer's bone graft (which corrupts) are for the magic module to call.
//!   A cut-off limb comes back only by Regrow, a graft or a master healer.
//! * **Scars.** A bad wound that heals without a healer leaves a scar ([`Scar`]): where, from
//!   what and when. A healer takes one off for [`SCAR_CHITS`].
//! * **Condition.** Every weapon and piece of armour wears with the blows it gives or takes
//!   ([`ARMOUR_WEAR`], [`WEAPON_WEAR`]; Fine lasts 1.4 times as long, Masterwork twice). Below
//!   half it does a quarter less ([`condition_keeps`]); at nothing it breaks: a strap gives and
//!   the piece falls off, or the blade snaps.
//! * **Repair** (`rpg.repair`): a smith mends anything to full for a tenth of its value; a
//!   repair kit (the Repair perk, five uses) or a whetstone (blades) to three quarters
//!   ([`KIT_TO`]); your own forge to full for one material.

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_world::combat::{BodyHit, BodyInjuries, BodyZone, ZoneInjury};
use engine_world::{DamageEvent, DamageKind, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, fail, who};
use crate::items::Slot;
use crate::reputation::game_hours;
use crate::{Belongings, CharacterStats, Quality, RpgRecords, Skills};

/// A strong healing potion closes the worst wound to this (a scratch). Anything under
/// [`INJURED`] is a scratch and fades on its own.
pub const SCRATCH: f32 = 0.15;
/// From this a zone is injured (the wiki's "a quarter of your health").
pub const INJURED: f32 = 0.25;
/// From this it is crippled ("half").
pub const CRIPPLED: f32 = 0.5;
/// A scratch fades this much an hour awake.
pub const SCRATCH_PER_H: f32 = 0.05;
/// Someone other than the player binds their own wounds this long after the last blow, game
/// hours (they heal, and scar, as the player's would).
pub const SELF_BIND_H: f64 = 1.0;
/// A dressed wound heals this much an hour awake.
pub const DRESSED_PER_H: f32 = 0.012;
/// Asleep, wounds heal this many times faster.
pub const ASLEEP: f32 = 3.0;
/// Bone-knit salve on the body: a wound this many times faster, dressed or not.
pub const KNIT: f32 = 4.0;
/// A sleeping brew: sleep heals this many times faster again.
pub const SLEEP_WELL: f32 = 1.5;
/// A splint holds a locked joint free this long, game hours.
pub const SPLINT_H: f64 = 24.0;
/// A healer asks this many chits for a whole ruined zone (less for less).
pub const HEALER_PER_WOUND: f32 = 100.0;
/// The least a healer asks.
pub const HEALER_LEAST: u64 = 10;
/// What a healer asks to take off a scar.
pub const SCAR_CHITS: u64 = 50;
/// Condition a piece of armour loses per point of a blow that lands on it.
pub const ARMOUR_WEAR: f32 = 0.0025;
/// Condition a weapon loses per point of a blow it gives.
pub const WEAPON_WEAR: f32 = 0.0012;
/// Below this condition gear does a quarter less.
pub const WORN_BELOW: f32 = 0.5;
/// A kit or a whetstone mends to this.
pub const KIT_TO: f32 = 0.75;
/// Each use of a repair kit or a healer's satchel takes this off its own condition.
pub const KIT_USE: f32 = 0.2;
/// A smith asks this share of the item's value.
pub const SMITH_SHARE: f64 = 0.1;
/// However good the armour, this share of a blow gets through.
pub const LEAST_THROUGH: f32 = 0.1;
/// A healing potion that heals at least this much closes the worst injury.
pub const STRONG_POTION: f32 = 50.0;
/// How far away a healer or a smith can be, m.
pub const HANDS_M: f64 = 6.0;

pub const BANDAGE: &str = "bandage";
pub const SPLINT: &str = "splint";
pub const SATCHEL: &str = "healers_satchel";
pub const REPAIR_KIT: &str = "repair_kit";

/// Every zone's display name.
pub fn zone_name(z: BodyZone) -> &'static str {
    use BodyZone::*;
    match z {
        Head => "head",
        Neck => "neck",
        Chest => "chest",
        Belly => "belly",
        UpperArmL => "left upper arm",
        UpperArmR => "right upper arm",
        ForearmL => "left forearm",
        ForearmR => "right forearm",
        HandL => "left hand",
        HandR => "right hand",
        ThighL => "left thigh",
        ThighR => "right thigh",
        KneeL => "left knee",
        KneeR => "right knee",
        ShinL => "left shin",
        ShinR => "right shin",
    }
}

/// A zone by its display name or a short id ("left knee", "knee_l", "KneeL").
pub fn zone_named(s: &str) -> Option<BodyZone> {
    let k: String = s
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    BodyZone::ALL.into_iter().find(|z| {
        let name: String = zone_name(*z)
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        let dbg = format!("{z:?}").to_lowercase();
        // "left knee" -> "leftknee"; "knee_l" -> "kneel"; "KneeL" -> "kneel".
        k == name || k == dbg
    })
}

/// The armour piece (index into [`CharacterStats::armour`] and [`Slot::PIECES`]) over a zone.
pub fn piece_of(z: BodyZone) -> usize {
    use BodyZone::*;
    match z {
        Head => 0,
        Neck => 1,
        Chest | Belly => 2,
        UpperArmL | UpperArmR | ForearmL | ForearmR => 3,
        HandL | HandR => 4,
        ThighL | ThighR | KneeL | KneeR => 5,
        ShinL | ShinR => 6,
    }
}

fn is_joint(z: BodyZone) -> bool {
    matches!(
        z,
        BodyZone::KneeL | BodyZone::KneeR | BodyZone::ForearmL | BodyZone::ForearmR
    )
}

/// Where a blow struck `dy` m above a body's middle (a standing person's middle is about
/// 0.95 m up): head, neck, chest, belly, thigh, knee or shin.
pub fn zone_at(dy: f64) -> BodyZone {
    match dy {
        d if d > 0.62 => BodyZone::Head,
        d if d > 0.5 => BodyZone::Neck,
        d if d > 0.18 => BodyZone::Chest,
        d if d > -0.02 => BodyZone::Belly,
        d if d > -0.42 => BodyZone::ThighL,
        d if d > -0.58 => BodyZone::KneeL,
        _ => BodyZone::ShinL,
    }
}

/// "scratch", "injured", "crippled", "severed", or "" for unhurt.
pub fn state(w: &ZoneInjury) -> &'static str {
    if w.severed {
        "severed"
    } else if w.wound >= CRIPPLED {
        "crippled"
    } else if w.wound >= INJURED {
        "injured"
    } else if w.wound > 0.005 {
        "scratch"
    } else {
        ""
    }
}

/// A blow armour can stop: a cut, a stab, a shot or a crushing blow.
pub fn physical(kind: DamageKind) -> bool {
    matches!(
        kind,
        DamageKind::Blunt | DamageKind::Slash | DamageKind::Pierce | DamageKind::Ballistic
    )
}

/// What `rating` leaves of a blow of `kind`: the rating comes off in full against a cut, half
/// against a stab or a shot (the gaps), a quarter against a crushing blow; magic, fire, falls
/// and bleeding go through. A tenth always gets through.
pub fn armour_cut(amount: f32, rating: f32, kind: DamageKind) -> f32 {
    let share = match kind {
        DamageKind::Slash => 1.0,
        DamageKind::Pierce | DamageKind::Ballistic => 0.5,
        DamageKind::Blunt => 0.25,
        _ => return amount,
    };
    (amount - rating.max(0.0) * share).max(amount * LEAST_THROUGH)
}

/// The rating a foe's own armour gives every part of it, from the bestiary's word for it
/// ("none", "light", "medium", "heavy"): a hide or a mail shirt, where it wears nothing better.
pub fn bestiary_armour(word: &str) -> f32 {
    match word {
        "light" => 6.0,
        "medium" => 12.0,
        "heavy" => 20.0,
        _ => 0.0,
    }
}

/// What gear in this condition does: all of it, three quarters below half, nothing broken.
pub fn condition_keeps(condition: f32) -> f32 {
    if condition <= 0.0 {
        0.0
    } else if condition < WORN_BELOW {
        0.75
    } else {
        1.0
    }
}

/// How long gear of this quality lasts, against Common.
pub fn lasts(q: Quality) -> f32 {
    [1.0, 1.4, 2.0][q as usize]
}

/// "worn", "battered", "broken" or "" for gear in this condition.
pub fn condition_word(c: f32) -> &'static str {
    if c <= 0.0 {
        "broken"
    } else if c < WORN_BELOW {
        "battered"
    } else if c < 0.85 {
        "worn"
    } else {
        ""
    }
}

// ---------------------------------------------------------------- what a wound costs

/// What a body's wounds take off its numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hurt {
    /// Added to the spell fizzle chance (a hurt head).
    pub fizzle: f32,
    /// Mana's return, times.
    pub mana_regen: f32,
    /// Stamina's return, times (a hurt chest).
    pub stamina_regen: f32,
    /// Melee damage, times (a hurt sword arm or hand).
    pub damage: f32,
    /// Swing speed, times (a hurt sword forearm).
    pub swing: f32,
}

impl Default for Hurt {
    fn default() -> Self {
        Self {
            fizzle: 0.0,
            mana_regen: 1.0,
            stamina_regen: 1.0,
            damage: 1.0,
            swing: 1.0,
        }
    }
}

impl Hurt {
    pub fn apply(&self, s: &mut CharacterStats) {
        s.fizzle += self.fizzle;
        s.damage_mult *= self.damage;
        s.melee_damage *= self.damage;
        s.swing_speed *= self.swing;
    }
}

fn level(inj: &BodyInjuries, z: BodyZone) -> usize {
    let w = inj.get(z);
    if w.severed || w.wound >= CRIPPLED {
        2
    } else if w.wound >= INJURED {
        1
    } else {
        0
    }
}

/// What the wounds on a body cost it (the wiki's body-zone table, the parts the rules keep:
/// legs, grip and breath in a fight are the movement and combat modules').
pub fn effects(inj: &BodyInjuries) -> Hurt {
    let mut h = Hurt::default();
    let head = level(inj, BodyZone::Head);
    h.fizzle += [0.0, 0.15, 0.35][head];
    h.mana_regen *= [1.0, 0.8, 0.5][head];
    h.stamina_regen *= [1.0, 0.6, 0.4][level(inj, BodyZone::Chest)];
    h.damage *= [1.0, 0.85, 0.6][level(inj, BodyZone::UpperArmR)];
    h.damage *= [1.0, 0.92, 0.8][level(inj, BodyZone::HandR)];
    h.swing *= [1.0, 0.85, 0.7][level(inj, BodyZone::ForearmR)];
    h
}

/// What an injured or crippled zone does to you, in words (for the body screen).
pub fn what_it_does(z: BodyZone, state: &str) -> &'static str {
    use BodyZone::*;
    let crippled = matches!(state, "crippled" | "severed");
    match (z, crippled) {
        (Head, false) => "Blurred sight; spells harder to hold",
        (Head, true) => "Dazed: spells slip, mana slow to return",
        (Neck, _) => "Bleeding fast",
        (Chest, false) => "Stamina returns slower",
        (Chest, true) => "Short of breath: no sprinting",
        (Belly, false) => "Bleeding",
        (Belly, true) => "Doubled over: no heavy attacks",
        (UpperArmL | UpperArmR, false) => "Weaker swings with that arm",
        (UpperArmL | UpperArmR, true) => "Can't raise it: no shield, no two-handed grip",
        (ForearmL | ForearmR, false) => "Slower attacks",
        (ForearmL | ForearmR, true) => "The grip fails",
        (HandL | HandR, false) => "Fumbles: slower locks and reloads",
        (HandL | HandR, true) => "Drops what it holds",
        (ThighL | ThighR, false) => "Slower running",
        (ThighL | ThighR, true) => "Limping",
        (KneeL | KneeR, false) => "Can't sprint",
        (KneeL | KneeR, true) => "The joint locks: walking stiff-legged, no climbing",
        (ShinL | ShinR, false) => "Slower turning",
        (ShinL | ShinR, true) => "Hobbling",
    }
}

// ---------------------------------------------------------------- care and scars

/// What has been done for one zone.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ZoneCare {
    /// Bound or treated: it heals now.
    pub dressed: bool,
    /// A splint holds the joint free until this game hour.
    pub splint_until_h: Option<f64>,
    /// The worst it has been since it was last whole.
    pub peak: f32,
    /// The wound as last seen (a fresh blow on a dressed wound opens it again).
    pub last: f32,
    /// What did it ("a wolf", "Bram Tull"), and how ("bite", "cut", "stab", "blow").
    pub by: String,
    pub how: String,
}

/// A scar: where, from what, and the day it closed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scar {
    pub zone: BodyZone,
    pub what: String,
    pub day: u64,
}

impl Scar {
    pub fn text(&self) -> String {
        format!("{} on the {}", self.what, zone_name(self.zone))
    }
}

/// What has been done for a body's wounds, and the scars they left (saved).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Care {
    pub zones: [ZoneCare; 16],
    pub scars: Vec<Scar>,
    /// The game hour it was last tended.
    pub last_h: Option<f64>,
    /// The last blow's giver and kind, for a wound that opens where no blow was placed (a
    /// bite the game put on the arm).
    pub last_by: String,
    pub last_how: String,
    /// The game hour a fresh blow last landed.
    pub struck_h: Option<f64>,
}

/// Something wounds or wear did, for the game to show: "dressed", "splinted", "healed",
/// "closed" (a potion), "scarred", "scar_removed", "regrown", "worn" (gear below half),
/// "broke", "repaired".
#[derive(Message, Debug, Clone)]
pub struct WoundMoment {
    pub who: Entity,
    pub what: String,
    pub zone: Option<BodyZone>,
    pub item: String,
    pub text: String,
    pub amount: f64,
}

fn moment(
    world: &mut World,
    who: Entity,
    what: &str,
    zone: Option<BodyZone>,
    item: &str,
    text: String,
    amount: f64,
) {
    world.write_message(WoundMoment {
        who,
        what: what.into(),
        zone,
        item: item.into(),
        text,
        amount,
    });
}

fn story(
    world: &mut World,
    kind: &str,
    actor: Entity,
    target: Option<Entity>,
    item: &str,
    amount: f64,
) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target,
        item: item.into(),
        place: String::new(),
        amount,
    });
}

fn how_of(kind: DamageKind, by: &str) -> &'static str {
    let beast = by.starts_with("a ") || by.starts_with("an ") || by.starts_with("the ");
    match kind {
        DamageKind::Slash if beast => "claw",
        DamageKind::Slash => "cut",
        DamageKind::Pierce if beast => "bite",
        DamageKind::Pierce => "stab",
        DamageKind::Ballistic => "shot",
        DamageKind::Blunt => "blow",
        DamageKind::Fire => "burn",
        _ => "wound",
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// The scar a zone's wound leaves ("A wolf's bite", "A cut from Bram Tull").
fn scar_what(c: &ZoneCare) -> String {
    let how = if c.how.is_empty() {
        "wound"
    } else {
        c.how.as_str()
    };
    if c.by.is_empty() {
        format!("An old {how}")
    } else if c.by.starts_with("a ") || c.by.starts_with("an ") || c.by.starts_with("the ") {
        format!("{}'s {how}", capital(&c.by))
    } else {
        format!("A {how} from {}", c.by)
    }
}

// ---------------------------------------------------------------- systems

fn zone_from(world: &World, target: Entity, point: DVec3) -> BodyZone {
    let Some(t) = world.get::<Transform>(target) else {
        return BodyZone::Chest;
    };
    if point == DVec3::ZERO || point == t.translation {
        return BodyZone::Chest;
    }
    zone_at(point.y - t.translation.y)
}

/// The worn stack covering armour piece `piece` with the best rating.
fn piece_stack(bag: &Belongings, records: &RpgRecords, piece: usize) -> Option<usize> {
    let slot = Slot::PIECES[piece];
    bag.stacks
        .iter()
        .enumerate()
        .filter(|(_, s)| s.worn.is_some())
        .filter_map(|(i, s)| {
            let d = records.items.get(&s.item)?;
            let a = d.armour?;
            (d.slots.contains(&slot) && !d.slots.contains(&Slot::Clothes)).then_some((i, a.rating))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Takes `wear` (before quality) off stack `i`: whether it fell below half, and whether it
/// broke (and came off).
fn wear_stack(bag: &mut Belongings, i: usize, wear: f32) -> (bool, bool) {
    let Some(s) = bag.stacks.get_mut(i) else {
        return (false, false);
    };
    let before = s.condition;
    s.condition = (s.condition - wear / lasts(s.quality)).max(0.0);
    let worn = before >= WORN_BELOW && s.condition < WORN_BELOW && s.condition > 0.0;
    let broke = before > 0.0 && s.condition <= 0.0;
    if broke {
        s.worn = None;
        bag.dirty = true;
    }
    (worn, broke)
}

/// Blows wear the armour they land on and the weapons that give them; each blow is
/// remembered on the zone it struck (for the scar). `Update`.
pub fn wear(
    world: &mut World,
    mut seen: Local<MessageCursor<DamageEvent>>,
    mut seen_hits: Local<MessageCursor<BodyHit>>,
) {
    let hits: Vec<DamageEvent> = match world.get_resource::<Messages<DamageEvent>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let judged: Vec<BodyHit> = match world.get_resource::<Messages<BodyHit>>() {
        Some(m) => seen_hits.read(m).cloned().collect(),
        None => Vec::new(),
    };
    if hits.is_empty() {
        return;
    }
    let Some(records) = world.get_resource::<RpgRecords>().cloned() else {
        return;
    };
    for hit in hits {
        if !physical(hit.kind) || hit.amount <= 0.0 {
            continue;
        }
        let zone = judged
            .iter()
            .find(|b| b.target == hit.target && b.attacker == hit.source)
            .map_or_else(|| zone_from(world, hit.target, hit.point), |b| b.zone);
        let by = hit
            .source
            .filter(|s| *s != hit.target)
            .and_then(|s| world.get::<Name>(s))
            .map(|n| n.as_str().to_string())
            .unwrap_or_default();
        if world.get::<Belongings>(hit.target).is_some() {
            if world.get::<Care>(hit.target).is_none() {
                world.entity_mut(hit.target).insert(Care::default());
            }
            if let Some(mut care) = world.get_mut::<Care>(hit.target) {
                let how = how_of(hit.kind, &by);
                let c = &mut care.zones[zone.index()];
                c.how = how.into();
                c.by = by.clone();
                care.last_how = how.into();
                care.last_by = by.clone();
            }
            let piece = piece_of(zone);
            let worn = world
                .get::<Belongings>(hit.target)
                .and_then(|b| piece_stack(b, &records, piece));
            if let Some(i) = worn {
                let (half, broke, item) = {
                    let mut bag = world.get_mut::<Belongings>(hit.target).expect("checked");
                    let (half, broke) = wear_stack(&mut bag, i, ARMOUR_WEAR * hit.amount);
                    (half, broke, bag.stacks[i].item.clone())
                };
                gear_news(world, hit.target, &records, &item, half, broke, false);
            }
        }
        // The weapon that gave it.
        if let Some(src) = hit.source.filter(|s| *s != hit.target)
            && let Some(i) = world.get::<Belongings>(src).and_then(|b| {
                let (i, s) = b.worn_in(&records, Slot::MainHand)?;
                records.items.get(&s.item).filter(|d| d.damage > 0.0)?;
                Some(i)
            })
        {
            let (half, broke, item) = {
                let mut bag = world.get_mut::<Belongings>(src).expect("checked");
                let (half, broke) = wear_stack(&mut bag, i, WEAPON_WEAR * hit.amount);
                (half, broke, bag.stacks[i].item.clone())
            };
            gear_news(world, src, &records, &item, half, broke, true);
        }
    }
}

fn gear_news(
    world: &mut World,
    who: Entity,
    records: &RpgRecords,
    item: &str,
    half: bool,
    broke: bool,
    weapon: bool,
) {
    let name = records
        .items
        .get(item)
        .map_or(item.to_string(), |d| d.name.clone());
    if broke {
        let text = if weapon {
            format!("Your {} snaps.", name.to_lowercase())
        } else {
            format!("A strap gives: your {} falls off.", name.to_lowercase())
        };
        moment(world, who, "broke", None, item, text, 0.0);
        story(world, "gear_broke", who, None, item, 0.0);
    } else if half {
        let text = format!(
            "Your {} is battered: it {} a quarter less until it is mended.",
            name.to_lowercase(),
            if weapon { "cuts" } else { "stops" }
        );
        moment(world, who, "worn", None, item, text, 0.0);
        story(world, "gear_worn", who, None, item, 0.0);
    }
}

/// Wounds heal (scratches on their own, dressed wounds by the hour, faster asleep), splints
/// run out, and wounds that close without a healer leave scars. `Update`.
pub fn tend(world: &mut World) {
    let fresh: Vec<Entity> = world
        .query_filtered::<Entity, (With<BodyInjuries>, With<Belongings>, Without<Care>)>()
        .iter(world)
        .collect();
    for e in fresh {
        world.entity_mut(e).insert(Care::default());
    }
    let now = game_hours(world);
    let day = world
        .get_resource::<engine_world::GameClock>()
        .map_or(0, |c| c.day());
    let bodies: Vec<Entity> = world
        .query_filtered::<Entity, (With<BodyInjuries>, With<Care>)>()
        .iter(world)
        .collect();
    // Those who travel with the player wait for them to see to their wounds.
    let party: Vec<Entity> = world
        .query::<&crate::party::Party>()
        .iter(world)
        .flat_map(|p| p.members.iter().filter_map(|m| m.who))
        .collect();
    for e in bodies {
        let asleep = world
            .get::<crate::survival::Needs>(e)
            .is_some_and(|n| n.sleeping_h > 0.0);
        let player = world.get::<engine_world::Interactor>(e).is_some();
        // Bone-knit salve knits what it is rubbed on; a sleeping brew deepens sleep
        // (crate::potions).
        let knit = crate::potions::has(world, e, "knit");
        let sleep_well = crate::potions::has(world, e, "sleep_well");
        let mut care = world.get::<Care>(e).cloned().expect("queried");
        let mut inj = *world.get::<BodyInjuries>(e).expect("queried");
        let dt = care.last_h.map_or(0.0, |l| (now - l).max(0.0)) as f32;
        care.last_h = Some(now);
        let k = if asleep {
            ASLEEP * if sleep_well { SLEEP_WELL } else { 1.0 }
        } else {
            1.0
        } * if knit { KNIT } else { 1.0 };
        let mut scarred = Vec::new();
        let (last_by, last_how) = (care.last_by.clone(), care.last_how.clone());
        // The world's people bind their own wounds an hour after the fight.
        let binds =
            !player && !party.contains(&e) && care.struck_h.is_none_or(|t| now - t >= SELF_BIND_H);
        let mut struck = false;
        for z in BodyZone::ALL {
            let w = inj.get_mut(z);
            let c = &mut care.zones[z.index()];
            if w.wound > c.last + 0.02 {
                // A fresh blow opens it again.
                c.dressed = false;
                struck = true;
                if c.by.is_empty() && c.how.is_empty() {
                    c.by = last_by.clone();
                    c.how = last_how.clone();
                }
            } else if binds && !c.dressed && !w.severed && w.wound >= INJURED {
                c.dressed = true;
                w.bleeding = 0.0;
            }
            c.peak = c.peak.max(w.wound);
            if let Some(until) = c.splint_until_h {
                if now < until {
                    w.joint_locked = false;
                } else {
                    c.splint_until_h = None;
                    if is_joint(z) && w.wound >= CRIPPLED && !w.severed {
                        w.joint_locked = true;
                    }
                }
            }
            if !w.severed && w.wound > 0.0 && dt > 0.0 {
                let rate = if w.wound < INJURED {
                    SCRATCH_PER_H
                } else if c.dressed || knit {
                    DRESSED_PER_H
                } else {
                    0.0
                };
                w.wound = (w.wound - rate * k * dt).max(0.0);
                if c.dressed && w.wound < INJURED {
                    w.joint_locked = false;
                }
                if w.wound <= 0.0 {
                    if c.peak >= INJURED {
                        scarred.push(Scar {
                            zone: z,
                            what: scar_what(c),
                            day,
                        });
                    }
                    *c = ZoneCare::default();
                    w.bleeding = 0.0;
                    w.joint_locked = false;
                }
            }
            c.last = w.wound;
        }
        if struck {
            care.struck_h = Some(now);
        }
        care.scars.extend(scarred.iter().cloned());
        if let Some(mut was) = world.get_mut::<BodyInjuries>(e)
            && *was != inj
        {
            *was = inj;
        }
        if let Some(mut was) = world.get_mut::<Care>(e) {
            *was = care;
        }
        for s in scarred {
            let text = format!(
                "{}: it closed without a healer and left its mark.",
                s.text()
            );
            moment(world, e, "scarred", Some(s.zone), "", text, 0.0);
            story(world, "scarred", e, None, zone_name(s.zone), 0.0);
        }
    }
}

// ---------------------------------------------------------------- treatment

fn injuries(world: &mut World, e: Entity) -> BodyInjuries {
    match world.get::<BodyInjuries>(e) {
        Some(i) => *i,
        None => {
            world.entity_mut(e).insert(BodyInjuries::default());
            BodyInjuries::default()
        }
    }
}

fn care_of(world: &mut World, e: Entity) -> Care {
    world.get::<Care>(e).cloned().unwrap_or_default()
}

fn put(world: &mut World, e: Entity, inj: BodyInjuries, care: Care) {
    world.entity_mut(e).insert((inj, care));
    bump(world);
}

/// A wound on one zone from outside a fight (a trap's jaws, a snare): never lessens a worse
/// wound already there. `by` and `how` are what the body screen says did it.
#[allow(clippy::too_many_arguments)]
pub fn hurt(
    world: &mut World,
    e: Entity,
    z: BodyZone,
    wound: f32,
    bleeding: f32,
    locked: bool,
    by: &str,
    how: &str,
) {
    let mut inj = injuries(world, e);
    let mut care = care_of(world, e);
    let w = inj.get_mut(z);
    w.wound = w.wound.max(wound.clamp(0.0, 1.0));
    w.bleeding = w.bleeding.max(bleeding.clamp(0.0, 1.0));
    w.joint_locked |= locked;
    let c = &mut care.zones[z.index()];
    c.by = by.into();
    c.how = how.into();
    c.dressed = false;
    c.peak = c.peak.max(inj.get(z).wound);
    c.last = inj.get(z).wound;
    put(world, e, inj, care);
}

/// Dresses every open wound and stops the bleeding (a bandage): how many it dressed.
pub fn dress(world: &mut World, e: Entity) -> usize {
    let mut inj = injuries(world, e);
    let mut care = care_of(world, e);
    let mut n = 0;
    for z in BodyZone::ALL {
        let w = inj.get_mut(z);
        let c = &mut care.zones[z.index()];
        if (w.wound > SCRATCH || w.bleeding > 0.0) && !c.dressed && !w.severed {
            c.dressed = true;
            n += 1;
        }
        w.bleeding = 0.0;
    }
    put(world, e, inj, care);
    if n > 0 {
        moment(
            world,
            e,
            "dressed",
            None,
            BANDAGE,
            format!(
                "{n} wound{} bound: {} heal now.",
                if n == 1 { "" } else { "s" },
                if n == 1 { "it will" } else { "they will" }
            ),
            n as f64,
        );
        story(world, "wound_dressed", e, None, BANDAGE, n as f64);
    }
    n
}

/// Closes the worst injury to a scratch (a strong healing potion): the zone, if any.
pub fn close_worst(world: &mut World, e: Entity) -> Option<BodyZone> {
    let mut inj = injuries(world, e);
    let z = BodyZone::ALL
        .into_iter()
        .filter(|z| !inj.get(*z).severed && inj.get(*z).wound > SCRATCH)
        .max_by(|a, b| inj.get(*a).wound.total_cmp(&inj.get(*b).wound))?;
    let mut care = care_of(world, e);
    let w = inj.get_mut(z);
    w.wound = SCRATCH;
    w.bleeding = 0.0;
    w.joint_locked = false;
    care.zones[z.index()].dressed = true;
    put(world, e, inj, care);
    moment(
        world,
        e,
        "closed",
        Some(z),
        "",
        format!("The {} closes to a scratch.", zone_name(z)),
        0.0,
    );
    Some(z)
}

/// What a healer would ask for every wound (and the scars, if `scars`).
pub fn healer_price(inj: &BodyInjuries, care: &Care, scars: bool) -> u64 {
    let wounds: f32 = BodyZone::ALL
        .iter()
        .filter(|z| !inj.get(**z).severed)
        .map(|z| inj.get(*z).wound)
        .sum();
    let mut p = if wounds > 0.005 {
        ((wounds * HEALER_PER_WOUND).round() as u64).max(HEALER_LEAST)
    } else {
        0
    };
    if scars {
        p += SCAR_CHITS * care.scars.len() as u64;
    }
    p
}

/// Heals every wound but cut-off limbs at once, without scars (a healer, or Vitalism's Mend);
/// with `regrow`, the cut-off limbs come back too. The zones it healed.
pub fn heal_all(world: &mut World, e: Entity, regrow: bool) -> Vec<BodyZone> {
    let mut inj = injuries(world, e);
    let mut care = care_of(world, e);
    let mut healed = Vec::new();
    for z in BodyZone::ALL {
        let w = inj.get_mut(z);
        if w.severed && !regrow {
            continue;
        }
        if w.wound > 0.005 || w.bleeding > 0.0 || w.joint_locked || w.severed {
            healed.push(z);
        }
        *w = ZoneInjury::default();
        care.zones[z.index()] = ZoneCare::default();
    }
    put(world, e, inj, care);
    healed
}

fn near(world: &World, a: Entity, b: Entity) -> bool {
    let at = |e| world.get::<Transform>(e).map(|t| t.translation);
    match (at(a), at(b)) {
        (Some(x), Some(y)) => x.distance(y) <= HANDS_M,
        _ => true,
    }
}

/// An anvil within reach (a smithy's, or your own forge's).
fn anvil_near(world: &mut World, e: Entity) -> bool {
    let Some(at) = world.get::<Transform>(e).map(|t| t.translation) else {
        return false;
    };
    world
        .query::<(&crate::craft::Station, &Transform)>()
        .iter(world)
        .any(|(s, t)| s.offers("anvil") && t.translation.distance(at) <= 3.5)
}

/// Uses one of `item` from the bag (a satchel or kit loses a fifth of itself instead).
fn spend(world: &mut World, e: Entity, items: &[&str]) -> Option<String> {
    let mut bag = world.get_mut::<Belongings>(e)?;
    for id in items {
        if let Some(s) = bag.stacks.iter_mut().find(|s| s.item == *id && s.count > 0) {
            if matches!(*id, SATCHEL | REPAIR_KIT) {
                s.condition -= KIT_USE;
                if s.condition <= 0.01 {
                    let item = s.item.clone();
                    let _ = bag.remove(&item, 1);
                }
            } else {
                let _ = bag.remove(id, 1);
            }
            return Some(id.to_string());
        }
    }
    None
}

fn api_treat(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    // Whose pack the linen or the splint comes out of (a companion bound from the player's);
    // else their own.
    let from = match args.get("from") {
        Some(sel) => engine_core::registry::resolve_entity(world, sel)?,
        None => e,
    };
    let how = arg_str(&args, "how")?.to_string();
    let inj = injuries(world, e);
    match how.as_str() {
        "bandage" => {
            let Some(used) = spend(world, from, &[BANDAGE, SATCHEL]) else {
                return Ok(fail("No bandage."));
            };
            let bleeding = inj.zones.iter().any(|z| z.bleeding > 0.0);
            let n = dress(world, e);
            // As if used from the pack: the game binds the linen on.
            world
                .resource_mut::<crate::RpgEvents>()
                .push(crate::RpgEvent::Used {
                    who: e,
                    item: used.clone(),
                    stopped_bleeding: bleeding,
                });
            Ok(json!({"ok": true, "dressed": n, "used": used}))
        }
        "splint" => {
            let want = args
                .get("zone")
                .and_then(Value::as_str)
                .and_then(zone_named);
            let z = want.or_else(|| {
                BodyZone::ALL
                    .into_iter()
                    .filter(|z| !inj.get(*z).severed)
                    .filter(|z| inj.get(*z).joint_locked || inj.get(*z).wound >= CRIPPLED)
                    .max_by(|a, b| inj.get(*a).wound.total_cmp(&inj.get(*b).wound))
            });
            let Some(z) = z else {
                return Ok(fail("Nothing locked or crippled to splint."));
            };
            if inj.get(z).severed {
                return Ok(fail("There is nothing left there to splint."));
            }
            let Some(used) = spend(world, from, &[SPLINT, SATCHEL]) else {
                return Ok(fail("No splint."));
            };
            let now = game_hours(world);
            let mut inj = inj;
            let mut care = care_of(world, e);
            inj.get_mut(z).joint_locked = false;
            inj.get_mut(z).bleeding = 0.0;
            let c = &mut care.zones[z.index()];
            c.splint_until_h = Some(now + SPLINT_H);
            c.dressed = true;
            put(world, e, inj, care);
            moment(
                world,
                e,
                "splinted",
                Some(z),
                &used,
                format!("The {} splinted: it holds for a day.", zone_name(z)),
                SPLINT_H,
            );
            story(world, "splinted", e, None, zone_name(z), SPLINT_H);
            Ok(json!({"ok": true, "zone": zone_name(z), "hours": SPLINT_H, "used": used}))
        }
        "healer" => {
            let healer = engine_core::registry::resolve_entity(
                world,
                args.get("healer").ok_or("'healer' (who heals) needed")?,
            )?;
            if !near(world, e, healer) {
                return Ok(fail("The healer is too far away."));
            }
            if world
                .get::<crate::afflictions::Afflicted>(e)
                .is_some_and(|a| a.has("clean_healers_refuse"))
            {
                return Ok(fail(
                    "The healer won't lay a hand on you: whatever is in you has gone too deep for clean hands.",
                ));
            }
            let scars = args.get("scars").and_then(Value::as_bool).unwrap_or(false);
            let master = args.get("master").and_then(Value::as_bool).unwrap_or(false);
            let care = care_of(world, e);
            let price = healer_price(&inj, &care, scars);
            let severed: Vec<&str> = BodyZone::ALL
                .into_iter()
                .filter(|z| inj.get(*z).severed)
                .map(zone_name)
                .collect();
            let have = world.get::<Belongings>(e).map_or(0, |b| b.chits);
            if args.get("ask").and_then(Value::as_bool).unwrap_or(false) {
                return Ok(
                    json!({"ok": true, "asked": true, "price": price, "have": have,
                    "scars": care.scars.len(), "severed": severed}),
                );
            }
            if price == 0 && !(master && !severed.is_empty()) {
                return Ok(fail("Nothing a healer's hands need to mend."));
            }
            if have < price {
                return Ok(
                    json!({"ok": false, "why": format!("{price} chits, and you have {have}"), "price": price}),
                );
            }
            if let Some(mut b) = world.get_mut::<Belongings>(e) {
                b.chits -= price;
            }
            if let Some(mut b) = world.get_mut::<Belongings>(healer) {
                b.chits += price;
            }
            let healed = heal_all(world, e, master);
            let removed = if scars {
                let mut care = care_of(world, e);
                let n = care.scars.len();
                care.scars.clear();
                world.entity_mut(e).insert(care);
                n
            } else {
                0
            };
            let name = world
                .get::<Name>(healer)
                .map_or("The healer".to_string(), |n| n.as_str().to_string());
            let mut text = format!(
                "{name} closes {} for {price} chits. No scars.",
                match healed.len() {
                    0 => "nothing".to_string(),
                    1 => format!("the {}", zone_name(healed[0])),
                    n => format!("{n} wounds"),
                }
            );
            if removed > 0 {
                text.push_str(&format!(
                    " {removed} old scar{} gone.",
                    if removed == 1 { "" } else { "s" }
                ));
            }
            if !severed.is_empty() && !master {
                text.push_str(" A cut-off limb needs a master healer or Vitalism's Regrow.");
            }
            moment(world, e, "healed", None, "", text, price as f64);
            story(world, "healed", e, Some(healer), "wounds", price as f64);
            Ok(
                json!({"ok": true, "healed": healed.iter().map(|z| zone_name(*z)).collect::<Vec<_>>(),
                "price": price, "scars_removed": removed,
                "severed": if master { Vec::new() } else { severed }}),
            )
        }
        "potion" => match close_worst(world, e) {
            Some(z) => Ok(json!({"ok": true, "closed": zone_name(z)})),
            None => Ok(fail("No injury to close.")),
        },
        "mend" | "regrow" => {
            let healed = heal_all(world, e, how == "regrow");
            if healed.is_empty() {
                return Ok(fail("Nothing to mend."));
            }
            let text = if how == "regrow" {
                "Bone and flesh grow back.".to_string()
            } else {
                format!(
                    "{} wound{} mended.",
                    healed.len(),
                    if healed.len() == 1 { "" } else { "s" }
                )
            };
            moment(
                world,
                e,
                if how == "regrow" { "regrown" } else { "healed" },
                None,
                "",
                text,
                0.0,
            );
            story(
                world,
                if how == "regrow" {
                    "limb_regrown"
                } else {
                    "healed"
                },
                e,
                None,
                &how,
                0.0,
            );
            Ok(
                json!({"ok": true, "healed": healed.iter().map(|z| zone_name(*z)).collect::<Vec<_>>()}),
            )
        }
        "graft" => {
            let mut inj = inj;
            let mut care = care_of(world, e);
            let mut grafted = Vec::new();
            for z in BodyZone::ALL {
                let w = inj.get_mut(z);
                if w.severed {
                    *w = ZoneInjury {
                        wound: 0.3,
                        ..Default::default()
                    };
                    care.zones[z.index()] = ZoneCare {
                        dressed: true,
                        peak: 1.0,
                        how: "graft".into(),
                        by: "bone".into(),
                        ..Default::default()
                    };
                    grafted.push(zone_name(z));
                }
            }
            if grafted.is_empty() {
                return Ok(fail("Nothing cut off to graft."));
            }
            put(world, e, inj, care);
            let _ = engine_core::registry::call_api(world, "rpg.corruption", json!({"add": 5}));
            moment(
                world,
                e,
                "regrown",
                None,
                "",
                "Bone grafted where the limb was: it works, and it is cold.".into(),
                0.0,
            );
            story(world, "limb_regrown", e, None, "graft", 0.0);
            Ok(json!({"ok": true, "grafted": grafted, "corruption": 5}))
        }
        other => Err(format!(
            "how: bandage, splint, healer, potion, mend, regrow or graft (not {other})"
        )),
    }
}

fn api_wounds(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let inj = injuries(world, e);
    let care = care_of(world, e);
    let now = game_hours(world);
    let zones: Vec<Value> = BodyZone::ALL
        .into_iter()
        .filter(|z| !state(inj.get(*z)).is_empty() || inj.get(*z).bleeding > 0.0)
        .map(|z| {
            let w = inj.get(z);
            let c = &care.zones[z.index()];
            let st = state(w);
            let needs = if w.severed {
                "a master healer or Regrow"
            } else if w.bleeding > 0.0 {
                "a bandage"
            } else if w.joint_locked {
                "a splint or a healer"
            } else if st == "scratch" || c.dressed {
                "time"
            } else {
                "a bandage or a healer"
            };
            json!({
                "zone": zone_name(z), "id": format!("{z:?}"), "wound": w.wound, "state": st,
                "bleeding": w.bleeding, "locked": w.joint_locked, "severed": w.severed,
                "dressed": c.dressed,
                "splint_h": c.splint_until_h.map(|u| (u - now).max(0.0)),
                "by": c.by, "how": c.how, "needs": needs,
                "does": if matches!(st, "injured" | "crippled" | "severed") { what_it_does(z, st) } else { "" },
            })
        })
        .collect();
    let records = world.resource::<RpgRecords>().clone();
    let gear: Vec<Value> = world
        .get::<Belongings>(e)
        .map(|b| {
            b.stacks
                .iter()
                .filter(|s| s.worn.is_some() || s.condition < 1.0)
                .filter_map(|s| {
                    let d = records.items.get(&s.item)?;
                    (d.armour.is_some() || d.damage > 0.0).then(|| {
                        json!({"item": s.item, "name": d.name, "condition": s.condition,
                            "word": condition_word(s.condition), "worn": s.worn.is_some(),
                            "weapon": d.damage > 0.0})
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let h = effects(&inj);
    Ok(json!({
        "zones": zones,
        "scars": care.scars.iter().map(|s| json!({"zone": zone_name(s.zone), "what": s.what, "day": s.day, "text": s.text()})).collect::<Vec<_>>(),
        "gear": gear,
        "healer_price": healer_price(&inj, &care, false),
        "effects": {"fizzle": h.fizzle, "mana_regen": h.mana_regen, "stamina_regen": h.stamina_regen,
            "damage": h.damage, "swing": h.swing},
    }))
}

/// Hurts a zone directly, as a story or a tour does: {zone, wound, bleeding?, locked?,
/// severed?, by?, how?}.
fn api_hurt_zone(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let z = zone_named(arg_str(&args, "zone")?)
        .ok_or("zone: head, neck, chest, belly, left knee, right forearm ..")?;
    let mut inj = injuries(world, e);
    let mut care = care_of(world, e);
    let w = inj.get_mut(z);
    if let Some(v) = args.get("wound").and_then(Value::as_f64) {
        w.wound = (v as f32).clamp(0.0, 1.0);
    }
    if let Some(v) = args.get("bleeding").and_then(Value::as_f64) {
        w.bleeding = (v as f32).clamp(0.0, 1.0);
    }
    if let Some(v) = args.get("locked").and_then(Value::as_bool) {
        w.joint_locked = v;
    }
    if let Some(v) = args.get("severed").and_then(Value::as_bool) {
        w.severed = v;
    }
    let c = &mut care.zones[z.index()];
    if let Some(by) = args.get("by").and_then(Value::as_str) {
        c.by = by.into();
    }
    if let Some(how) = args.get("how").and_then(Value::as_str) {
        c.how = how.into();
    }
    c.dressed = false;
    c.peak = c.peak.max(inj.get(z).wound);
    c.last = inj.get(z).wound;
    put(world, e, inj, care);
    Ok(json!({"ok": true, "zone": zone_name(z), "state": state(inj.get(z))}))
}

// ---------------------------------------------------------------- repair

fn api_repair(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let how = args
        .get("how")
        .and_then(Value::as_str)
        .unwrap_or("smith")
        .to_string();
    let records = world.resource::<RpgRecords>().clone();
    let def = records.item(&item)?.clone();
    if def.armour.is_none() && def.damage <= 0.0 {
        return Ok(fail(format!("{} doesn't wear.", def.name)));
    }
    let Some(i) = world.get::<Belongings>(e).and_then(|b| {
        b.stacks
            .iter()
            .enumerate()
            .filter(|(_, s)| s.item == item)
            .min_by(|a, b| a.1.condition.total_cmp(&b.1.condition))
            .map(|(i, _)| i)
    }) else {
        return Ok(fail(format!("You have no {}.", def.name.to_lowercase())));
    };
    let before = world.get::<Belongings>(e).expect("checked").stacks[i].condition;
    let blade = def.damage > 0.0
        && matches!(
            def.class,
            engine_world::combat::ItemClass::OneHandedBlade
                | engine_world::combat::ItemClass::TwoHandedBlade
                | engine_world::combat::ItemClass::Dagger
                | engine_world::combat::ItemClass::Axe
                | engine_world::combat::ItemClass::TwoHandedAxe
        );
    let (to, price, used, by) = match how.as_str() {
        "smith" => {
            let smith = engine_core::registry::resolve_entity(
                world,
                args.get("smith").ok_or("'smith' (who mends it) needed")?,
            )?;
            if !near(world, e, smith) {
                return Ok(fail("The smith is too far away."));
            }
            let price = ((f64::from(def.value_chits) * SMITH_SHARE).ceil() as u64).max(1);
            (1.0, price, String::new(), Some(smith))
        }
        "kit" => {
            let perk = world
                .get::<Skills>(e)
                .is_some_and(|s| s.has_perk("smithing", "repair"));
            if !perk {
                return Ok(fail(
                    "Mending on the road wants the Repair perk (Smithing, Apprentice).",
                ));
            }
            if before >= KIT_TO {
                return Ok(fail("A kit gets it no better than three quarters."));
            }
            let Some(used) = spend(world, e, &[REPAIR_KIT]) else {
                return Ok(fail("No repair kit."));
            };
            (KIT_TO, 0, used, None)
        }
        "whetstone" => {
            if !blade {
                return Ok(fail("A whetstone mends an edge, not that."));
            }
            if before >= KIT_TO {
                return Ok(fail("A whetstone gets it no better than three quarters."));
            }
            let has = world.get::<Belongings>(e).is_some_and(|b| {
                b.count(crate::keepsakes::WHETSTONE) > 0
                    || b.count(crate::keepsakes::MOTHERS_WHETSTONE) > 0
            });
            if !has {
                return Ok(fail("No whetstone."));
            }
            (KIT_TO, 2, String::new(), None)
        }
        "forge" => {
            if !anvil_near(world, e) {
                return Ok(fail("No anvil here."));
            }
            let stuff = if def
                .armour
                .is_some_and(|a| a.weight <= crate::items::ArmourWeight::Light)
            {
                "leather"
            } else {
                "iron_ingot"
            };
            let Some(used) = spend(world, e, &[stuff]) else {
                let n = records
                    .items
                    .get(stuff)
                    .map_or(stuff.to_string(), |d| d.name.to_lowercase());
                return Ok(fail(format!("Mending it at the forge takes one {n}.")));
            };
            (1.0, 0, used, None)
        }
        other => return Err(format!("how: smith, kit, whetstone or forge (not {other})")),
    };
    if before >= to {
        return Ok(fail(format!(
            "Your {} needs no mending.",
            def.name.to_lowercase()
        )));
    }
    let have = world.get::<Belongings>(e).map_or(0, |b| b.chits);
    if have < price {
        return Ok(
            json!({"ok": false, "why": format!("{price} chits, and you have {have}"), "price": price}),
        );
    }
    if let Some(mut b) = world.get_mut::<Belongings>(e) {
        b.chits -= price;
        if let Some(s) = b.stacks.get_mut(i) {
            s.condition = to;
        }
        b.dirty = true;
    }
    if let Some(s) = by
        && let Some(mut b) = world.get_mut::<Belongings>(s)
    {
        b.chits += price;
    }
    let who_mends = by
        .and_then(|s| world.get::<Name>(s))
        .map_or("You".to_string(), |n| n.as_str().to_string());
    let text = format!(
        "{who_mends} {} your {} to {}{}.",
        if by.is_some() { "mends" } else { "mend" },
        def.name.to_lowercase(),
        if to >= 1.0 { "full" } else { "three quarters" },
        if price > 0 {
            format!(" for {price} chits")
        } else {
            String::new()
        }
    );
    moment(world, e, "repaired", None, &item, text, price as f64);
    story(world, "repaired", e, by, &item, price as f64);
    bump(world);
    Ok(json!({"ok": true, "condition": to, "price": price, "used": used}))
}

/// Sets an item's condition, as a story or a tour does: {item, condition}.
fn api_wear(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let c = args
        .get("condition")
        .and_then(Value::as_f64)
        .ok_or("'condition' (0..1) needed")? as f32;
    let mut bag = world.get_mut::<Belongings>(e).ok_or("nothing carried")?;
    let s = bag
        .stacks
        .iter_mut()
        .filter(|s| s.item == item)
        .max_by_key(|s| s.worn.is_some())
        .ok_or_else(|| format!("no {item}"))?;
    s.condition = c.clamp(0.0, 1.0);
    if s.condition <= 0.0 {
        s.worn = None;
    }
    bag.dirty = true;
    bump(world);
    Ok(json!({"ok": true}))
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<WoundMoment>();
    app.register_component::<Care>(
        "What has been done for a body's wounds (dressed, splinted, the worst each zone has \
         been, what did it) and the scars they left.",
    )
    .save_component::<Care>();
    app.add_systems(Update, (wear, tend).chain());
    app.register_api(
        "rpg.wounds",
        "The player's wounds and gear: {zones [{zone, id, wound, state (scratch|injured|crippled|\
         severed), bleeding, locked, severed, dressed, splint_h, by, how, needs, does}], scars \
         [{zone, what, day, text}], gear [{item, name, condition, word, worn, weapon}], \
         healer_price, effects}.",
        "{}",
        api_wounds,
    )
    .register_api(
        "rpg.treat",
        "Treats wounds (the player's, or who's; from: whose pack, else theirs): {how: bandage \
         (stops bleeding, dresses every open wound) | splint (frees \
         a locked joint for a day; zone?) | healer (healer, ask?, scars?: also takes scars off, \
         master?: gives back a cut-off limb) | potion (closes the worst injury) | mend | regrow \
         | graft (bone where a limb was; corrupts)}.",
        r#"{"how": "healer", "healer": "Una Vell"}"#,
        api_treat,
    )
    .register_api(
        "rpg.hurt_zone",
        "Hurts one part of the player's body, as a story does: {zone, wound 0..1, bleeding?, \
         locked?, severed?, by?, how?}.",
        r#"{"zone": "left knee", "wound": 0.6, "locked": true, "by": "a wolf", "how": "bite"}"#,
        api_hurt_zone,
    )
    .register_api(
        "rpg.repair",
        "Mends a weapon or a piece of armour: {item, how: smith (smith; a tenth of its value, to \
         full) | kit (Repair perk, a repair kit's use, to three quarters) | whetstone (blades, to \
         three quarters) | forge (at an anvil, one iron ingot or leather, to full)}.",
        r#"{"item": "mail_shirt", "how": "smith", "smith": "Garr Holm"}"#,
        api_repair,
    )
    .register_api(
        "rpg.wear",
        "Sets how worn an item is, as a story does: {item, condition 0..1} (0 breaks it).",
        r#"{"item": "mail_shirt", "condition": 0.4}"#,
        api_wear,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armour_takes_cuts_most_and_crushing_blows_least() {
        assert_eq!(armour_cut(20.0, 14.0, DamageKind::Slash), 6.0);
        assert_eq!(armour_cut(20.0, 14.0, DamageKind::Pierce), 13.0);
        assert_eq!(armour_cut(20.0, 14.0, DamageKind::Blunt), 16.5);
        assert_eq!(
            armour_cut(10.0, 28.0, DamageKind::Slash),
            1.0,
            "a tenth gets through"
        );
        assert_eq!(armour_cut(10.0, 28.0, DamageKind::Fire), 10.0);
    }

    #[test]
    fn zones_by_name_and_height() {
        assert_eq!(zone_named("left knee"), Some(BodyZone::KneeL));
        assert_eq!(zone_named("KneeR"), Some(BodyZone::KneeR));
        assert_eq!(zone_named("head"), Some(BodyZone::Head));
        assert_eq!(zone_at(0.7), BodyZone::Head);
        assert_eq!(zone_at(0.3), BodyZone::Chest);
        assert_eq!(zone_at(-0.5), BodyZone::KneeL);
        assert_eq!(piece_of(BodyZone::ShinR), 6);
    }

    #[test]
    fn a_hurt_head_and_sword_arm_cost_spells_and_blows() {
        let mut inj = BodyInjuries::default();
        assert_eq!(effects(&inj), Hurt::default());
        inj.get_mut(BodyZone::Head).wound = 0.3;
        inj.get_mut(BodyZone::UpperArmR).wound = 0.6;
        let h = effects(&inj);
        assert!((h.fizzle - 0.15).abs() < 1e-6);
        assert!((h.damage - 0.6).abs() < 1e-6);
        assert_eq!(condition_keeps(0.4), 0.75);
        assert_eq!(condition_keeps(0.0), 0.0);
    }
}
