//! Power you can see (wiki play/combat.md, "Power you can see"): "The stronger you are, the
//! more the world reacts to you. An ordinary person's blows touch nothing but their target. At
//! high levels a missed strike bends the grass; after Awakening it cracks stone, topples trees
//! and sends out shockwaves. Ascendants fight in a world that bends around them."
//!
//! The rules here say how much: a body's [`Might`] (from its level and what it has become) and,
//! for one blow, a [`Blow`]: how far the grass is pushed flat, how hard and how far the air is
//! thrown, the energy left to break things and fell trees, the cracks, the crater, the chips
//! of stone, and how hard the view shakes. The game turns a blow into the engine's messages
//! (a `WorldImpulse` the physics, foliage, smoke, water, weather, vfx and audio modules all
//! read, a `TerrainEdit` for the crater) and its own marks (`games/rpg` `power`).
//!
//! The tiers are distinct on purpose (the games that do this well, God of War's axe and
//! Wukong's staff, make each jump in power a threshold you can see, not a slope): ordinary
//! blows do nothing to the world; from level [`FELT_FROM`] a swing pushes the grass and lifts a
//! little dust; an Awakened blow cracks the ground, throws chips and strips saplings; an
//! Ascendant's craters the land and topples grown trees within a couple of metres.
//!
//! Numbers: a foliage blast takes `energy × falloff² / 5000` chop points and a grown oak falls
//! at about 100 to 140, so an Ascendant's 0.6 to 1.4 MJ fells one within two metres from the
//! middle of the tier on, and an Awakened 60 to 300 kJ fells only saplings (about 16 points)
//! unless the tree is struck again.

use engine_core::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::who;
use crate::foes::FoeLevel;
use crate::stats::{Being, Progress};

/// The level from which a human's blows are felt by the world around them.
pub const FELT_FROM: u32 = 25;

/// Levels past which a foe (who has no [`Being`]) counts as Awakened, and as an Ascendant.
pub const FOE_AWAKENED_FROM: u32 = 61;
pub const FOE_ASCENDANT_FROM: u32 = 81;

/// The fall speed from which an Awakened body's landing strikes the ground, m/s.
pub const LANDING_FROM_MPS: f32 = 9.0;

/// How much of the world a body's blows touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Might {
    /// Blows touch nothing but their target.
    #[default]
    Ordinary,
    /// A missed strike bends the grass.
    Felt,
    /// Blows crack stone, topple saplings and send out shockwaves.
    Awakened,
    /// The world bends around them.
    Ascendant,
}

impl Might {
    /// A character's might, from its level and what it has become.
    pub fn of(level: u32, being: Being) -> Might {
        match being {
            Being::Ascendant => Might::Ascendant,
            Being::Awakened => Might::Awakened,
            Being::Human if level >= FELT_FROM => Might::Felt,
            Being::Human => Might::Ordinary,
        }
    }

    /// A foe's might, from its level alone (the bestiary's bosses past 60 fight as the
    /// Awakened do).
    pub fn of_foe(level: u32) -> Might {
        if level >= FOE_ASCENDANT_FROM {
            Might::Ascendant
        } else if level >= FOE_AWAKENED_FROM {
            Might::Awakened
        } else if level >= FELT_FROM {
            Might::Felt
        } else {
            Might::Ordinary
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Might::Ordinary => "ordinary",
            Might::Felt => "felt",
            Might::Awakened => "awakened",
            Might::Ascendant => "ascendant",
        }
    }

    pub fn parse(s: &str) -> Option<Might> {
        Some(match s {
            "ordinary" => Might::Ordinary,
            "felt" => Might::Felt,
            "awakened" => Might::Awakened,
            "ascendant" => Might::Ascendant,
            _ => return None,
        })
    }

    /// The words for the sheet.
    pub fn label(self) -> &'static str {
        match self {
            Might::Ordinary => "Your blows touch nothing but their target",
            Might::Felt => "A missed strike bends the grass",
            Might::Awakened => "Your blows crack stone and send out shockwaves",
            Might::Ascendant => "The world bends around you",
        }
    }

    /// The grass parts around an Ascendant as they walk, this far, m (0: not at all).
    pub fn aura_m(self) -> f32 {
        match self {
            Might::Ascendant => 1.4,
            _ => 0.0,
        }
    }
}

/// What one blow does to the world around it. All zero for an ordinary blow.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Blow {
    pub might: Might,
    /// Grass and plants pushed flat out to this far, m.
    pub bend_m: f32,
    /// How long the grass stays down before it springs back, s.
    pub flat_s: f32,
    /// The air thrown out (`WorldImpulse::strength`), m/s.
    pub air_mps: f32,
    /// How far the air goes (`WorldImpulse::radius`), m.
    pub reach_m: f32,
    /// Energy for breaking things and felling trees (`WorldImpulse::energy_j`), J.
    pub energy_j: f32,
    /// Cracks run this far out across the ground, m (0: none).
    pub crack_m: f32,
    /// A crater this wide (its radius at the surface) and this deep, m (0: none).
    pub crater_m: f32,
    pub crater_depth_m: f32,
    /// Chips of stone and clods thrown.
    pub chips: u32,
    /// How fast the chips fly out, m/s.
    pub chip_mps: f32,
    /// A ring of air seen running out across the ground.
    pub ring: bool,
    /// The view shakes this hard (camera trauma 0..1).
    pub trauma: f32,
    /// The world all but stops for this long at the blow (hit-stop), s.
    pub stop_s: f32,
}

impl Blow {
    /// Nothing in the world moves but the target.
    pub fn is_nothing(&self) -> bool {
        self.bend_m <= 0.0 && self.air_mps <= 0.0
    }

    /// Scales the blow's size by `k` (energy by `k`, distances by its square root, so twice
    /// the energy throws the air not quite half as far again).
    fn scaled(mut self, k: f32) -> Blow {
        let k = k.max(0.0);
        let d = k.sqrt();
        self.bend_m *= d;
        self.air_mps *= d;
        self.reach_m *= d;
        self.energy_j *= k;
        self.crack_m *= d;
        self.crater_m *= d;
        self.crater_depth_m *= d;
        self.chips = (self.chips as f32 * k).round() as u32;
        self.chip_mps *= d;
        self.trauma = (self.trauma * d).min(1.0);
        self
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

/// Where in its tier a level sits, 0..1.
fn within(level: u32, from: u32, to: u32) -> f32 {
    (level.saturating_sub(from) as f32 / (to - from) as f32).clamp(0.0, 1.0)
}

/// One swing's blow at full weight, from the striker's might and level.
fn base(might: Might, level: u32) -> Blow {
    match might {
        Might::Ordinary => Blow::default(),
        Might::Felt => {
            let t = within(level, FELT_FROM, 60);
            let bend = lerp(0.9, 2.4, t);
            Blow {
                might,
                bend_m: bend,
                flat_s: 0.5,
                air_mps: lerp(1.5, 5.0, t),
                reach_m: bend * 1.25,
                trauma: lerp(0.04, 0.12, t),
                ..Blow::default()
            }
        }
        Might::Awakened => {
            let t = within(level, 61, 80);
            let crater = if level >= 75 {
                lerp(0.5, 0.8, within(level, 75, 80))
            } else {
                0.0
            };
            Blow {
                might,
                bend_m: lerp(2.8, 4.5, t),
                flat_s: lerp(2.5, 4.0, t),
                air_mps: lerp(7.0, 14.0, t),
                reach_m: lerp(4.0, 7.0, t),
                energy_j: lerp(60e3, 300e3, t),
                crack_m: lerp(1.0, 2.2, t),
                crater_m: crater,
                crater_depth_m: crater * 0.14,
                chips: lerp(5.0, 10.0, t).round() as u32,
                chip_mps: lerp(3.5, 6.0, t),
                ring: true,
                trauma: lerp(0.25, 0.4, t),
                stop_s: lerp(0.05, 0.07, t),
            }
        }
        Might::Ascendant => {
            let t = within(level, 81, 100);
            let crater = lerp(1.1, 2.2, t);
            Blow {
                might,
                bend_m: lerp(5.0, 8.0, t),
                flat_s: lerp(5.0, 8.0, t),
                air_mps: lerp(16.0, 28.0, t),
                reach_m: lerp(7.0, 12.0, t),
                energy_j: lerp(0.6e6, 1.4e6, t),
                crack_m: lerp(2.4, 4.5, t),
                crater_m: crater,
                crater_depth_m: lerp(0.18, 0.45, t),
                chips: lerp(12.0, 24.0, t).round() as u32,
                chip_mps: lerp(6.0, 9.0, t),
                ring: true,
                trauma: lerp(0.5, 0.8, t),
                stop_s: lerp(0.08, 0.12, t),
            }
        }
    }
}

/// How much of a blow that lands on a body goes past it into the world: the target takes the
/// rest.
pub const LANDED_SHARE: f32 = 0.5;

/// One swing's blow: `weight` is the swing's heft (a plain swing 1, a dash or a heavy weapon
/// more, a dagger less, 0.6 to 1.6); `landed` when it struck someone (the target takes half).
pub fn blow(might: Might, level: u32, weight: f32, landed: bool) -> Blow {
    let b = base(might, level);
    if b.is_nothing() {
        return b;
    }
    let k = weight.clamp(0.6, 1.6) * if landed { LANDED_SHARE } else { 1.0 };
    b.scaled(k)
}

/// The heft of a swing with a weapon of `weapon_kg` (none: a fist), `dash` when run in with.
pub fn swing_weight(weapon_kg: Option<f32>, dash: bool) -> f32 {
    let kg = weapon_kg.unwrap_or(0.5);
    let w = (0.8 + kg / 8.0).clamp(0.6, 1.4);
    if dash { (w * 1.2).min(1.6) } else { w }
}

/// What an Awakened or Ascendant body's landing does to the ground, falling at `fall_mps`
/// (positive down). Nothing below [`LANDING_FROM_MPS`] or below Awakened.
pub fn landing(might: Might, level: u32, fall_mps: f32) -> Blow {
    if might < Might::Awakened || fall_mps < LANDING_FROM_MPS {
        return Blow::default();
    }
    let k = (fall_mps / 15.0).clamp(0.5, 1.5);
    let mut b = base(might, level).scaled(k);
    // Feet spread the blow: no crater below Ascendant, and fewer chips.
    if might < Might::Ascendant {
        b.crater_m = 0.0;
        b.crater_depth_m = 0.0;
    }
    b.chips /= 2;
    b
}

/// A crater as a sphere taken out of the ground: its radius, and how far below the surface its
/// centre sits, for a bowl `width_m` across at the surface (radius) and `depth_m` deep.
pub fn crater_sphere(width_m: f32, depth_m: f32) -> (f32, f32) {
    let d = depth_m.max(0.01);
    let r = (width_m * width_m + d * d) / (2.0 * d);
    (r, r - d)
}

/// A body's might: a character's from its [`Progress`], a foe's from its [`FoeLevel`], and its
/// level.
pub fn might_of(world: &World, who: Entity) -> (Might, u32) {
    if let Some(p) = world.get::<Progress>(who) {
        return (Might::of(p.level, p.being), p.level);
    }
    if let Some(f) = world.get::<FoeLevel>(who) {
        return (Might::of_foe(f.level), f.level);
    }
    (Might::Ordinary, 1)
}

pub fn register(app: &mut App) {
    app.register_api(
        "rpg.power",
        "How much of the world the player's (or `who`'s) blows touch (wiki combat.md, Power you \
         can see): {who?, level?, might? (ordinary | felt | awakened | ascendant), weight? (0.6 \
         to 1.6), landed?} -> {might, label, level, blow: {bend_m, flat_s, air_mps, reach_m, \
         energy_j, crack_m, crater_m, crater_depth_m, chips, chip_mps, ring, trauma, stop_s}, \
         landing (falling at 14 m/s), aura_m}.",
        r#"{"might": "awakened", "level": 70}"#,
        |world, args: Value| {
            // Without a character (or `who`), an ordinary body of level 1.
            let body = match args.get("who") {
                Some(_) => Some(who(world, &args)?),
                None => who(world, &args).ok(),
            };
            let (now, level_now) = body.map_or((Might::Ordinary, 1), |e| might_of(world, e));
            let level = args
                .get("level")
                .and_then(Value::as_u64)
                .map_or(level_now, |l| l as u32);
            let might = match args.get("might").and_then(Value::as_str) {
                Some(m) => Might::parse(m).ok_or_else(|| format!("no might '{m}'"))?,
                None if args.get("level").is_some() => Might::of(level, Being::Human).max(now),
                None => now,
            };
            let weight = args.get("weight").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            let landed = args.get("landed").and_then(Value::as_bool).unwrap_or(false);
            Ok(json!({
                "might": might.id(),
                "label": might.label(),
                "level": level,
                "blow": blow(might, level, weight, landed),
                "landing": landing(might, level, 14.0),
                "aura_m": might.aura_m(),
            }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn might_follows_the_level_and_what_the_body_has_become() {
        assert_eq!(Might::of(10, Being::Human), Might::Ordinary);
        assert_eq!(Might::of(FELT_FROM, Being::Human), Might::Felt);
        assert_eq!(Might::of(60, Being::Human), Might::Felt);
        assert_eq!(Might::of(61, Being::Awakened), Might::Awakened);
        assert_eq!(Might::of(90, Being::Ascendant), Might::Ascendant);
        assert_eq!(Might::of_foe(70), Might::Awakened);
        assert_eq!(Might::of_foe(85), Might::Ascendant);
        for m in [
            Might::Ordinary,
            Might::Felt,
            Might::Awakened,
            Might::Ascendant,
        ] {
            assert_eq!(Might::parse(m.id()), Some(m));
        }
    }

    #[test]
    fn an_ordinary_blow_touches_nothing_and_a_felt_one_only_bends_the_grass() {
        assert!(blow(Might::Ordinary, 20, 1.0, false).is_nothing());
        let felt = blow(Might::Felt, 45, 1.0, false);
        assert!(felt.bend_m > 1.0 && felt.air_mps > 2.0);
        assert_eq!(felt.energy_j, 0.0, "a human's miss breaks nothing");
        assert_eq!(felt.crack_m, 0.0);
        assert_eq!(felt.chips, 0);
    }

    #[test]
    fn each_tier_is_a_step_you_can_see_and_a_landed_blow_spends_itself_on_the_target() {
        let felt = blow(Might::Felt, 60, 1.0, false);
        let awake = blow(Might::Awakened, 61, 1.0, false);
        let ascend = blow(Might::Ascendant, 81, 1.0, false);
        assert!(awake.bend_m > felt.bend_m && ascend.bend_m > awake.bend_m);
        assert!(awake.crack_m > 0.0 && awake.ring && awake.chips > 0);
        assert!(ascend.crater_m > 1.0 && ascend.crater_depth_m > 0.15);
        let hit = blow(Might::Awakened, 70, 1.0, true);
        let miss = blow(Might::Awakened, 70, 1.0, false);
        assert!((hit.energy_j - miss.energy_j * LANDED_SHARE).abs() < 1.0);
    }

    #[test]
    fn an_ascendant_fells_a_grown_oak_close_by_and_the_awakened_only_saplings() {
        // Foliage: points = energy × (1 − d / r)² / 5000; an oak (toughness 100, size 1)
        // falls at 100, a sapling (size 0.3) at about 16.
        let points = |b: Blow, d: f32| b.energy_j * (1.0 - d / b.reach_m).powi(2) / 5000.0;
        let ascend = blow(Might::Ascendant, 90, 1.0, false);
        assert!(points(ascend, 2.0) >= 100.0, "{}", points(ascend, 2.0));
        let awake = blow(Might::Awakened, 70, 1.0, false);
        assert!(points(awake, 1.5) < 100.0);
        assert!(points(awake, 1.5) > 16.0, "{}", points(awake, 1.5));
    }

    #[test]
    fn only_the_awakened_strike_the_ground_by_landing_and_a_crater_is_a_shallow_bowl() {
        assert!(landing(Might::Felt, 50, 20.0).is_nothing());
        assert!(landing(Might::Awakened, 70, 5.0).is_nothing());
        let l = landing(Might::Awakened, 70, 14.0);
        assert!(l.crack_m > 0.0 && l.crater_m == 0.0);
        assert!(landing(Might::Ascendant, 90, 14.0).crater_m > 0.0);
        let (r, below) = crater_sphere(2.0, 0.4);
        // The sphere cuts the surface at the crater's width and dips to its depth.
        assert!(((r * r - below * below).sqrt() - 2.0).abs() < 1e-3);
        assert!((r - below - 0.4).abs() < 1e-4);
    }
}
