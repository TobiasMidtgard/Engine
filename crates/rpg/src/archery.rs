//! Bows (wiki play/combat.md, Loadouts: "Bow: draw, hold and loose; aim sway falls with
//! Perception and Bows skill"; Weapons: "Bows: Pierce, draw time, very long reach, quiet
//! killing at range"; the Bows skill's perks in skills.json).
//!
//! A shot is drawn, held and loosed. How far the string came back ([`draw_frac`], full at the
//! bow's `draw_s`) decides how hard and how fast the arrow goes; a shot let go before
//! [`MIN_DRAW`] is no shot (the string is let down). Holding at full draw is steady for a while,
//! then the arms tremble and the aim wanders ([`sway_deg`]); Perception and the skill calm it.
//!
//! The perks: **Steady aim** (apprentice) holds full draw longer without trembling and hits a
//! little harder from it; **Hunter** (adept) looses without a sound and makes an unseen shot
//! hit harder still; **Volley** (adept) looses three arrows at once, each at
//! [`VOLLEY_DAMAGE_K`]; **Called shot** (expert) puts the arrow exactly where it is aimed;
//! **Ricochet** (master) bounces an arrow off stone at a glancing angle; **Eagle eye** (master)
//! steadies the aim and slows time while aiming; **Ascended**: "an arrow that crosses a
//! valley", faster and falling half as much.
//!
//! Arrows ([`ArrowKind`]): plain, bodkin (a quarter of armour ignored), broadhead (cuts that
//! bleed), and the three for a thief's work: water (puts out a flame where it strikes), fire
//! (lights what it strikes) and whistling (lands with a shriek that sends whoever hears it to
//! look).

use engine_core::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::who;
use crate::items::CharacterStats;
use crate::{Belongings, RpgRecords, Skills};

/// Below this share of a full draw, letting go lets the string down instead of shooting.
pub const MIN_DRAW: f32 = 0.35;
/// Arrows a Volley looses at once, how far apart they fan, degrees, and each one's share of
/// a single arrow's damage.
pub const VOLLEY: usize = 3;
pub const VOLLEY_SPREAD_DEG: f32 = 2.5;
pub const VOLLEY_DAMAGE_K: f32 = 0.6;
/// An unseen shot hits this many times as hard (with Hunter, [`SNEAK_HUNTER_K`]).
pub const SNEAK_K: f32 = 2.0;
pub const SNEAK_HUNTER_K: f32 = 2.5;
/// The loose's twang is heard this far, m (Hunter: not at all).
pub const LOOSE_HEARD_M: f32 = 3.0;
/// An arrow striking home is heard this far, m (a whistling arrow, [`WHISTLE_HEARD_M`]).
pub const THUD_HEARD_M: f32 = 5.0;
pub const WHISTLE_HEARD_M: f32 = 22.0;
/// Ricochet bounces arrows meeting stone at less than this angle, degrees.
pub const RICOCHET_DEG: f32 = 25.0;

/// What an arrow is: the item it is shot from the quiver as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ArrowKind {
    #[default]
    Plain,
    Bodkin,
    Broadhead,
    Water,
    Fire,
    Whistling,
}

impl ArrowKind {
    /// Every kind, in the quiver's order.
    pub const ALL: [ArrowKind; 6] = [
        ArrowKind::Plain,
        ArrowKind::Bodkin,
        ArrowKind::Broadhead,
        ArrowKind::Water,
        ArrowKind::Fire,
        ArrowKind::Whistling,
    ];

    /// The item record it is.
    pub fn item(self) -> &'static str {
        match self {
            ArrowKind::Plain => "arrow",
            ArrowKind::Bodkin => "bodkin_arrow",
            ArrowKind::Broadhead => "broadhead_arrow",
            ArrowKind::Water => "water_arrow",
            ArrowKind::Fire => "fire_arrow",
            ArrowKind::Whistling => "whistling_arrow",
        }
    }

    pub fn of(item: &str) -> Option<ArrowKind> {
        ArrowKind::ALL.into_iter().find(|k| k.item() == item)
    }

    pub fn label(self) -> &'static str {
        match self {
            ArrowKind::Plain => "Arrows",
            ArrowKind::Bodkin => "Bodkin arrows",
            ArrowKind::Broadhead => "Broadhead arrows",
            ArrowKind::Water => "Water arrows",
            ArrowKind::Fire => "Fire arrows",
            ArrowKind::Whistling => "Whistling arrows",
        }
    }

    /// Its share of the bow's damage (a water arrow's bulb, a whistle's head, hit softly).
    pub fn damage_k(self) -> f32 {
        match self {
            ArrowKind::Plain | ArrowKind::Bodkin => 1.0,
            ArrowKind::Broadhead => 1.05,
            ArrowKind::Fire => 0.9,
            ArrowKind::Whistling => 0.5,
            ArrowKind::Water => 0.25,
        }
    }

    /// The share of armour it goes through as if it weren't there.
    pub fn armour_ignored(self) -> f32 {
        match self {
            ArrowKind::Bodkin => 0.25,
            _ => 0.0,
        }
    }

    /// It cuts as it goes in, and the wound bleeds.
    pub fn bleeds(self) -> bool {
        self == ArrowKind::Broadhead
    }

    /// How far its striking home is heard, m.
    pub fn heard_m(self) -> f32 {
        match self {
            ArrowKind::Whistling => WHISTLE_HEARD_M,
            ArrowKind::Water => THUD_HEARD_M * 0.6,
            _ => THUD_HEARD_M,
        }
    }
}

/// How far back the string has come, 0..1: full at the bow's draw time.
pub fn draw_frac(held_s: f32, draw_s: f32) -> f32 {
    (held_s / draw_s.max(0.1)).clamp(0.0, 1.0)
}

/// Seconds at full draw before the arms start to tremble.
pub fn steady_s(steady_aim: bool) -> f32 {
    if steady_aim { 5.0 } else { 2.0 }
}

/// How far the aim wanders, degrees: 2.4 at Perception 0 and no skill, a tenth of a degree
/// less for each point of Perception and a seventieth for each skill level, never under a
/// quarter of a degree; trembling past [`steady_s`] adds up to three degrees more; Eagle eye
/// halves it.
pub fn sway_deg(
    perception: i32,
    bows: u32,
    held_full_s: f32,
    steady_aim: bool,
    eagle: bool,
) -> f32 {
    let calm =
        (2.4 - 0.1 * perception.clamp(0, 15) as f32 - bows.min(150) as f32 / 70.0).clamp(0.25, 2.4);
    let shake = ((held_full_s - steady_s(steady_aim)).max(0.0) * 0.8).min(3.0);
    (calm + shake) * if eagle { 0.5 } else { 1.0 }
}

/// How fast the arrow leaves the bow, m/s: a bow reaching 80 m (a hunting bow) looses at 55 at
/// full draw; a weak draw throws it at under half that. Ascended, half again as fast.
pub fn speed_mps(range_m: f32, frac: f32, ascended: bool) -> f32 {
    let full = 35.0 + range_m.max(20.0) * 0.25;
    full * (0.45 + 0.55 * frac.clamp(0.0, 1.0)) * if ascended { 1.5 } else { 1.0 }
}

/// How much of gravity the arrow feels (an Ascended archer's arrow crosses a valley).
pub fn gravity_k(ascended: bool) -> f32 {
    if ascended { 0.45 } else { 1.0 }
}

/// What a shot does: speed, fall, damage and how it is heard.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Loosed {
    pub kind: ArrowKind,
    pub frac: f32,
    pub speed_mps: f32,
    pub gravity_k: f32,
    /// Damage of one arrow on an unseen target, and on one who sees it coming.
    pub damage_unseen: f32,
    pub damage: f32,
    pub armour_ignored: f32,
    pub bleeds: bool,
    /// Arrows loosed at once (Volley).
    pub arrows: usize,
    pub sway_deg: f32,
    /// The loose heard this far, m.
    pub loose_heard_m: f32,
    /// Its striking home heard this far, m.
    pub heard_m: f32,
    /// It goes exactly where aimed (Called shot).
    pub exact: bool,
    pub ricochet: bool,
}

/// The archer's side of a shot: the bow's damage (the rules' main-hand damage with the bow,
/// by skill rank), its reach, Perception, the Bows skill and its perks.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Archer {
    pub bow_damage: f32,
    pub range_m: f32,
    pub draw_s: f32,
    pub perception: i32,
    pub bows: u32,
    pub steady_aim: bool,
    pub hunter: bool,
    pub volley: bool,
    pub called_shot: bool,
    pub ricochet: bool,
    pub eagle_eye: bool,
    pub ascended: bool,
}

/// One shot of `kind` from `archer`, drawn to `frac` and held at full draw `held_full_s`.
pub fn loose(
    archer: &Archer,
    kind: ArrowKind,
    frac: f32,
    held_full_s: f32,
    aiming: bool,
) -> Loosed {
    let frac = frac.clamp(0.0, 1.0);
    let steady_full = archer.steady_aim && frac >= 1.0 && held_full_s <= steady_s(true);
    let base = archer.bow_damage
        * (0.25 + 0.75 * frac * frac)
        * kind.damage_k()
        * if steady_full { 1.15 } else { 1.0 };
    let arrows = if archer.volley { VOLLEY } else { 1 };
    let each = if arrows > 1 { VOLLEY_DAMAGE_K } else { 1.0 };
    let sneak = if archer.hunter {
        SNEAK_HUNTER_K
    } else {
        SNEAK_K
    };
    Loosed {
        kind,
        frac,
        speed_mps: speed_mps(archer.range_m, frac, archer.ascended),
        gravity_k: gravity_k(archer.ascended),
        damage_unseen: base * each * sneak,
        damage: base * each,
        armour_ignored: kind.armour_ignored(),
        bleeds: kind.bleeds(),
        arrows,
        sway_deg: sway_deg(
            archer.perception,
            archer.bows,
            held_full_s,
            archer.steady_aim,
            archer.eagle_eye && aiming,
        ),
        loose_heard_m: if archer.hunter { 0.0 } else { LOOSE_HEARD_M },
        heard_m: kind.heard_m(),
        exact: archer.called_shot,
        ricochet: archer.ricochet,
    }
}

/// Whether an arrow meeting a hard surface at `angle_deg` (between its path and the surface)
/// bounces off, for an archer with Ricochet.
pub fn ricochets(ricochet: bool, hard: bool, angle_deg: f32) -> bool {
    ricochet && hard && angle_deg < RICOCHET_DEG
}

/// The archer `who` is, from the rules: the bow in their main hand (none: `None`).
pub fn archer_of(world: &World, who: Entity) -> Option<Archer> {
    let records = world.get_resource::<RpgRecords>()?;
    let bag = world.get::<Belongings>(who)?;
    let bow = bag
        .worn(records)
        .find(|(_, d)| d.class == engine_world::combat::ItemClass::Bow)
        .map(|(_, d)| d)?;
    let skills = world.get::<Skills>(who);
    let perk = |p: &str| skills.is_some_and(|s| s.has_perk("bows", p));
    let stats = world.get::<CharacterStats>(who);
    let perception = world
        .get::<crate::Attributes>(who)
        .map_or(5, |a| a.perception);
    Some(Archer {
        bow_damage: stats.map_or(bow.damage, |s| s.melee_damage),
        range_m: if bow.range_m > 0.0 { bow.range_m } else { 80.0 },
        draw_s: if bow.draw_s > 0.0 { bow.draw_s } else { 0.8 },
        perception,
        bows: skills.map_or(0, |s| s.level("bows")),
        steady_aim: perk("steady_aim"),
        hunter: perk("hunter"),
        volley: perk("volley"),
        called_shot: perk("called_shot"),
        ricochet: perk("ricochet"),
        eagle_eye: perk("eagle_eye"),
        ascended: skills
            .is_some_and(|s| matches!(s.rank("bows"), crate::skills::Rank::Ascended(_))),
    })
}

/// The arrows `who` carries, kind by kind (only kinds they have).
pub fn quiver(world: &World, who: Entity) -> Vec<(ArrowKind, u32)> {
    let Some(bag) = world.get::<Belongings>(who) else {
        return Vec::new();
    };
    ArrowKind::ALL
        .into_iter()
        .map(|k| (k, bag.count(k.item())))
        .filter(|(_, n)| *n > 0)
        .collect()
}

pub fn register(app: &mut App) {
    app.register_api(
        "rpg.arrow",
        "What a shot from the bow in the player's (or `who`'s) hand does (wiki combat.md): {who?, \
         kind? (arrow | bodkin_arrow | broadhead_arrow | water_arrow | fire_arrow | \
         whistling_arrow), draw? (0..1, default 1), held_full_s?, aiming?} -> {kind, frac, \
         speed_mps, gravity_k, damage, damage_unseen, armour_ignored, bleeds, arrows, sway_deg, \
         loose_heard_m, heard_m, exact, ricochet}, and the quiver.",
        r#"{"kind": "bodkin_arrow", "draw": 1.0}"#,
        |world, args: Value| {
            let e = who(world, &args)?;
            let archer = archer_of(world, e).ok_or("no bow in hand")?;
            let kind = match args.get("kind").and_then(Value::as_str) {
                Some(k) => ArrowKind::of(k).ok_or_else(|| format!("no arrow '{k}'"))?,
                None => ArrowKind::Plain,
            };
            let frac = args.get("draw").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            let held = args
                .get("held_full_s")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32;
            let aiming = args.get("aiming").and_then(Value::as_bool).unwrap_or(false);
            let quiver: Vec<Value> = quiver(world, e)
                .into_iter()
                .map(|(k, n)| json!({"item": k.item(), "label": k.label(), "count": n}))
                .collect();
            let mut out = json!(loose(&archer, kind, frac, held, aiming));
            out["quiver"] = json!(quiver);
            out["archer"] = json!(archer);
            Ok(out)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archer() -> Archer {
        Archer {
            bow_damage: 24.0,
            range_m: 80.0,
            draw_s: 0.8,
            perception: 5,
            bows: 20,
            ..Default::default()
        }
    }

    #[test]
    fn a_full_draw_hits_hard_and_fast_and_a_weak_one_barely() {
        let full = loose(&archer(), ArrowKind::Plain, 1.0, 0.0, false);
        let half = loose(&archer(), ArrowKind::Plain, 0.5, 0.0, false);
        assert!((full.speed_mps - 55.0).abs() < 0.01);
        assert!(half.speed_mps < full.speed_mps * 0.8);
        assert!((full.damage - 24.0).abs() < 0.01);
        assert!(half.damage < full.damage * 0.5);
        assert_eq!(full.damage_unseen, full.damage * SNEAK_K);
        assert_eq!(draw_frac(0.4, 0.8), 0.5);
        assert_eq!(draw_frac(2.0, 0.8), 1.0);
    }

    #[test]
    fn the_aim_steadies_with_perception_and_skill_and_trembles_when_held_too_long() {
        let green = sway_deg(2, 0, 0.0, false, false);
        let keen = sway_deg(9, 80, 0.0, false, false);
        assert!(keen < green * 0.5, "{keen} vs {green}");
        let held = sway_deg(5, 20, 4.0, false, false);
        assert!(held > sway_deg(5, 20, 0.0, false, false) + 1.0);
        // Steady aim holds the draw longer; Eagle eye halves the wander.
        assert_eq!(
            sway_deg(5, 20, 4.0, true, false),
            sway_deg(5, 20, 0.0, true, false)
        );
        assert!(sway_deg(5, 20, 0.0, false, true) < sway_deg(5, 20, 0.0, false, false));
    }

    #[test]
    fn the_perks_change_the_shot_as_the_skill_tree_says() {
        let mut a = archer();
        a.hunter = true;
        a.volley = true;
        a.called_shot = true;
        a.ascended = true;
        let l = loose(&a, ArrowKind::Plain, 1.0, 0.0, false);
        assert_eq!(l.loose_heard_m, 0.0, "a hunter's loose is silent");
        assert_eq!(l.arrows, VOLLEY);
        assert!((l.damage - 24.0 * VOLLEY_DAMAGE_K).abs() < 0.01);
        assert_eq!(l.damage_unseen, l.damage * SNEAK_HUNTER_K);
        assert!(l.exact);
        assert!(l.speed_mps > 80.0 && l.gravity_k < 0.5);
        let mut s = archer();
        s.steady_aim = true;
        let steady = loose(&s, ArrowKind::Plain, 1.0, 1.0, false);
        assert!(steady.damage > 24.0);
        assert!(ricochets(true, true, 12.0));
        assert!(!ricochets(true, true, 60.0));
        assert!(!ricochets(false, true, 5.0));
    }

    #[test]
    fn each_arrow_does_its_own_work() {
        for k in ArrowKind::ALL {
            assert_eq!(ArrowKind::of(k.item()), Some(k));
        }
        assert_eq!(ArrowKind::Bodkin.armour_ignored(), 0.25);
        assert!(ArrowKind::Broadhead.bleeds());
        assert!(ArrowKind::Whistling.heard_m() > 4.0 * ArrowKind::Plain.heard_m());
        assert!(ArrowKind::Water.damage_k() < 0.5);
    }
}
