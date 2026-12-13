//! Keepsakes' uses (wiki play/character-creation.md, "Keepsake"; engine-design/rpg-gap-plan/
//! origins-rpg.md). Each is the one small thing a new character kept from before, and each
//! does something:
//!
//! * **A lucky chit**: once a game day, a failed haggle is taken back (the merchant doesn't walk
//!   off) and a fizzled spell gets one more try ([`second_try`]; Magic calls it with "spell").
//! * **Your mother's whetstone**: honing a blade ([`hone`]) takes a moment instead of a minute,
//!   and the edge lasts twice as long (the blade dulls half as fast). A plain whetstone hones
//!   too. A honed blade hits 10% harder ([`HONED_MULT`]) until it dulls.
//! * **A Brinewing feather**: animals start one step calmer around you ([`calm_factor`]: their
//!   flight distance from you times 0.7; the game applies it to the animals near you).
//! * **A forged pass**: gets you through one checkpoint once ([`spend_pass`]: the night watch's
//!   question answered, a gate opened); then it is gone.
//! * **A letter you never opened**: opened ([`open_letter`]), it becomes the read letter (a
//!   page naming someone in its city, STAND-IN) and the story hears "letter_opened".
//! * **Nothing**: ten marks more (`origins::create`).

use engine_core::prelude::*;
use serde_json::Value;

use crate::items::Belongings;
use crate::reputation::game_hours;
use crate::stats::Progress;
use crate::{RpgEvent, RpgEvents, RpgRecords};

pub const LUCKY_CHIT: &str = "lucky_chit";
pub const MOTHERS_WHETSTONE: &str = "mothers_whetstone";
/// The plain whetstone sold by smiths.
pub const WHETSTONE: &str = "whetstone";
pub const FEATHER: &str = "brinewing_feather";
pub const PASS: &str = "forged_pass";
pub const LETTER: &str = "unopened_letter";
pub const READ_LETTER: &str = "opened_letter";

/// A honed blade's damage.
pub const HONED_MULT: f32 = 1.1;
/// How long an edge honed on a plain whetstone lasts, game hours (twice on the keepsake).
pub const HONE_H: f64 = 6.0;
/// How long honing on a plain whetstone takes, game hours (a minute; the keepsake: none).
pub const HONE_TAKES_H: f64 = 1.0 / 60.0;
/// Animals' flight distance from someone carrying the feather.
pub const FEATHER_CALM: f32 = 0.7;

/// What the keepsakes have been used for. Saved, on the player.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeepsakeUses {
    /// The game day the lucky chit was last used.
    pub chit_day: Option<u64>,
    /// The forged pass has got them through.
    pub pass_spent: bool,
    /// The letter has been opened.
    pub letter_opened: bool,
}

/// An edge honed on the blade in hand (the main hand's), until this game hour. Saved.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Honed {
    pub until_h: f64,
}

/// Whether `who` carries one of `item`.
pub fn carries(world: &World, who: Entity, item: &str) -> bool {
    world
        .get::<Belongings>(who)
        .is_some_and(|b| b.count(item) > 0)
}

fn today(world: &World) -> u64 {
    (game_hours(world) / 24.0).floor().max(0.0) as u64
}

/// The lucky chit's one more try at `what` ("haggle" or "spell") today: true (and spent for
/// the day) when `who` carries it and hasn't used it since the day began.
pub fn second_try(world: &mut World, who: Entity, what: &str) -> bool {
    if !carries(world, who, LUCKY_CHIT) {
        return false;
    }
    let day = today(world);
    let mut uses = world.get::<KeepsakeUses>(who).cloned().unwrap_or_default();
    if uses.chit_day == Some(day) {
        return false;
    }
    uses.chit_day = Some(day);
    world.entity_mut(who).insert(uses);
    world.resource_mut::<RpgEvents>().push(RpgEvent::Lucky {
        who,
        what: what.to_string(),
    });
    true
}

/// Whether the blade in `bag`'s main hand can take an edge (blades, axes, daggers, spears).
pub fn sharp(records: &RpgRecords, bag: &Belongings) -> bool {
    use engine_world::ItemClass as C;
    bag.main_hand(records).is_some_and(|d| {
        matches!(
            d.class,
            C::OneHandedBlade | C::Axe | C::Dagger | C::Spear | C::TwoHandedBlade | C::TwoHandedAxe
        )
    })
}

/// Hones the blade in `who`'s hand on `stone` (the keepsake or a plain whetstone): returns the
/// game hours it took. The edge lasts [`HONE_H`] (twice on the keepsake).
pub fn hone(world: &mut World, who: Entity, stone: &str) -> Result<f64, String> {
    if !carries(world, who, stone) {
        return Err("no whetstone carried".into());
    }
    let records = world.resource::<RpgRecords>();
    let bag = world.get::<Belongings>(who).ok_or("carries nothing")?;
    if !sharp(records, bag) {
        return Err("nothing in hand that takes an edge".into());
    }
    let blade = bag
        .main_hand(records)
        .map(|d| d.name.clone())
        .unwrap_or_default();
    let mothers = stone == MOTHERS_WHETSTONE;
    let (lasts, takes) = if mothers {
        (HONE_H * 2.0, 0.0)
    } else {
        (HONE_H, HONE_TAKES_H)
    };
    let now = game_hours(world);
    world.entity_mut(who).insert(Honed {
        until_h: now + takes + lasts,
    });
    world.resource_mut::<RpgEvents>().push(RpgEvent::Honed {
        who,
        blade,
        hours: lasts,
    });
    Ok(takes)
}

/// The damage a honed edge adds now (1 when none, or dulled).
pub fn honed_mult(honed: Option<&Honed>, now_h: Option<f64>) -> f32 {
    match (honed, now_h) {
        (Some(h), Some(now)) if now < h.until_h => HONED_MULT,
        (Some(h), None) if h.until_h > 0.0 => HONED_MULT,
        _ => 1.0,
    }
}

/// How far animals keep from `who` (their flight distance times this): calmer with the
/// feather.
pub fn calm_factor(world: &World, who: Entity) -> f32 {
    if carries(world, who, FEATHER) {
        FEATHER_CALM
    } else {
        1.0
    }
}

/// The forged pass gets `who` through one checkpoint, once: true when it did (and it is gone).
pub fn spend_pass(world: &mut World, who: Entity, at: &str) -> bool {
    if !carries(world, who, PASS) {
        return false;
    }
    if let Some(mut bag) = world.get_mut::<Belongings>(who) {
        let _ = bag.remove(PASS, 1);
    }
    let mut uses = world.get::<KeepsakeUses>(who).cloned().unwrap_or_default();
    uses.pass_spent = true;
    world.entity_mut(who).insert(uses);
    world.resource_mut::<RpgEvents>().push(RpgEvent::PassUsed {
        who,
        at: at.to_string(),
    });
    true
}

/// Opens the letter: it becomes the read letter, and the story hears of it.
pub fn open_letter(world: &mut World, who: Entity) -> Result<(), String> {
    if !carries(world, who, LETTER) {
        return Err("no unopened letter carried".into());
    }
    let records = world.resource::<RpgRecords>().clone();
    if let Some(mut bag) = world.get_mut::<Belongings>(who) {
        bag.remove(LETTER, 1)?;
        bag.add(&records, READ_LETTER, 1, None)?;
    }
    let mut uses = world.get::<KeepsakeUses>(who).cloned().unwrap_or_default();
    uses.letter_opened = true;
    world.entity_mut(who).insert(uses);
    let from = world
        .get::<Progress>(who)
        .and_then(|p| records.origins.get(&p.origin))
        .map(|o| o.home.clone())
        .unwrap_or_default();
    world
        .resource_mut::<RpgEvents>()
        .push(RpgEvent::LetterOpened { who, from });
    Ok(())
}

/// The keepsakes' facts for the story: lucky_chit_ready, forged_pass (1 while unspent),
/// letter_opened, honed.
pub fn facts(world: &World, who: Entity, f: &mut serde_json::Map<String, Value>) {
    let uses = world.get::<KeepsakeUses>(who).cloned().unwrap_or_default();
    let ready = carries(world, who, LUCKY_CHIT) && uses.chit_day != Some(today(world));
    f.insert("lucky_chit_ready".into(), Value::from(u8::from(ready)));
    f.insert(
        "forged_pass".into(),
        Value::from(u8::from(carries(world, who, PASS))),
    );
    f.insert(
        "letter_opened".into(),
        Value::from(u8::from(uses.letter_opened)),
    );
    let honed = honed_mult(world.get::<Honed>(who), Some(game_hours(world))) > 1.0;
    f.insert("honed".into(), Value::from(u8::from(honed)));
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<KeepsakeUses>(
        "What a player's keepsakes have been used for: the lucky chit's day, the forged pass \
         spent, the letter opened.",
    )
    .save_component::<KeepsakeUses>();
    app.register_component::<Honed>("An edge honed on the blade in hand, until a game hour.")
        .save_component::<Honed>();
    app.register_api(
        "rpg.spend_pass",
        "The forged pass gets the player (or `who`) through one checkpoint once: {at: what it \
         got them through} -> {ok, spent}. ok false when they carry none (already spent).",
        r#"{"at": "the Halfbell night watch"}"#,
        |world, args| {
            let e = crate::api::who(world, &args)?;
            let at = args
                .get("at")
                .and_then(Value::as_str)
                .unwrap_or("a checkpoint");
            let ok = spend_pass(world, e, at);
            Ok(serde_json::json!({"ok": ok, "spent": ok}))
        },
    );
    app.register_api(
        "rpg.second_try",
        "The lucky chit: once a game day, a failed haggle or a fizzled spell gets one more try. \
         {what: haggle | spell} -> {ok}: true when it was there to use (and is now spent for \
         the day).",
        r#"{"what": "spell"}"#,
        |world, args| {
            let e = crate::api::who(world, &args)?;
            let what = args.get("what").and_then(Value::as_str).unwrap_or("spell");
            Ok(serde_json::json!({"ok": second_try(world, e, what)}))
        },
    );
}
