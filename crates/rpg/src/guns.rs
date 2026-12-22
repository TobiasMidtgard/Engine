//! Firearms (wiki play/combat.md, Loadouts: "Firearm: Carbines and rifles, held in both hands,
//! slow to reload, loud, and banned without a licence in most cities"; Weapons: "Firearms:
//! Pierce, slow to reload, very long reach, punching through armour and thin walls"; the
//! Firearms skill's perks in skills.json).
//!
//! A gun is loaded, aimed and fired, one shot at a time: then a paper round (ball and powder)
//! goes from the pouch into the breech again, in the gun's own `reload_s` shortened by the
//! skill ([`reload_secs`]). The ball leaves the muzzle fast and flies flat ([`muzzle_mps`]),
//! goes through half of any armour ([`ARMOUR_IGNORED`]), and the bang is heard [`HEARD_M`]
//! off. Aimed (the guard held) the gun holds still; from the hip, or walking, it wanders far
//! more ([`sway_deg`]); each shot kicks the aim up ([`kick_deg`]).
//!
//! The perks: **Steady** (apprentice) halves the kick; **Marksman** (adept) steadies an aimed
//! shot and keeps it flat further; **Close quarters** (adept) fires on the move as if
//! standing; **Quick reload** (expert) loads in [`QUICK_RELOAD_K`] of the time; **Piercing
//! round** (master) goes through cover (planks, a door, a body) and on, and through most of
//! any armour; **Suppression** (master) sends foes near where the shot passes to ground for
//! a moment; **Ascended**: "shots that bend around cover", a ball that finds what it was aimed
//! at past what is in the way.
//!
//! Rounds ([`ROUNDS`]) come in packets of [`SHOTS_PER_PACKET`]: a packet opened is a stack of
//! its own in the pack, its condition the share of the packet still in it ([`rounds_left`],
//! [`spend_round`]).

use engine_core::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::who;
use crate::items::{CharacterStats, Stack};
use crate::{Belongings, RpgRecords, Skills};

/// The rounds a powder gun fires: twenty lead balls in paper with their powder, a packet.
pub const ROUNDS: &str = "powder_rounds";
/// The rounds a pattern carbine fires: twenty ceramic rounds (Tessara's).
pub const CERAMIC: &str = "ceramic_rounds";
pub const SHOTS_PER_PACKET: u32 = 20;
/// A powder shot is heard this far, m (the NPC module's wildlife hears gunfire as far).
pub const HEARD_M: f32 = 90.0;
/// The share of armour a ball goes through as if it weren't there (a Piercing round's,
/// [`PIERCING_ARMOUR`]).
pub const ARMOUR_IGNORED: f32 = 0.5;
pub const PIERCING_ARMOUR: f32 = 0.8;
/// The aim's jump at the shot, degrees (Steady halves it).
pub const KICK_DEG: f32 = 6.0;
/// Quick reload loads in this share of the time.
pub const QUICK_RELOAD_K: f32 = 0.6;
/// No reload is quicker than this, s.
pub const MIN_RELOAD_S: f32 = 1.2;
/// Suppression: foes within this of the ball's path keep their heads down this long.
pub const SUPPRESS_M: f32 = 2.5;
pub const SUPPRESS_S: f32 = 3.0;
/// Ascended: a ball bends at most this far off its line to find the mark round cover, degrees.
pub const BEND_DEG: f32 = 30.0;
/// An unseen shot hits this many times as hard (a sleeper, a back turned).
pub const SNEAK_K: f32 = 2.0;

/// The shooter's side of a shot: the gun's damage (the rules' main-hand damage with it, by
/// skill rank), reach and load time, Perception, the Firearms skill and its perks.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Gunner {
    /// The gun's item id.
    pub gun: String,
    pub damage: f32,
    pub range_m: f32,
    pub reload_s: f32,
    /// A carbine or rifle in both hands (not a pistol).
    pub long_gun: bool,
    pub perception: i32,
    pub firearms: u32,
    pub steady: bool,
    pub marksman: bool,
    pub close_quarters: bool,
    pub quick_reload: bool,
    pub piercing_round: bool,
    pub suppression: bool,
    pub ascended: bool,
}

/// What one shot does.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Shot {
    pub speed_mps: f32,
    /// How much of gravity the ball feels.
    pub gravity_k: f32,
    pub damage: f32,
    pub damage_unseen: f32,
    pub armour_ignored: f32,
    /// It goes through cover and on (Piercing round).
    pub through_cover: bool,
    pub heard_m: f32,
    /// The aim's wander now, degrees.
    pub sway_deg: f32,
    /// The aim's jump at the shot, degrees.
    pub kick_deg: f32,
    /// Foes near its path keep their heads down this long, s (0: no Suppression).
    pub suppress_s: f32,
    /// How far it may bend round cover to the mark, degrees (0: it flies straight).
    pub bend_deg: f32,
    /// Seconds to load again after it.
    pub reload_s: f32,
}

/// How fast the ball leaves the muzzle, m/s: a carbine reaching 120 m fires at about 350, a
/// pattern carbine (200 m) at 400, a pistol (25 m) under 300; Ascended, a third faster.
pub fn muzzle_mps(g: &Gunner) -> f32 {
    (280.0 + g.range_m.clamp(10.0, 400.0) * 0.6) * if g.ascended { 1.3 } else { 1.0 }
}

/// How much of gravity a ball feels: all of it, less for a Marksman's (who reads the drop)
/// and an Ascended shooter's.
pub fn gravity_k(g: &Gunner) -> f32 {
    if g.ascended {
        0.3
    } else if g.marksman {
        0.6
    } else {
        1.0
    }
}

/// How far the aim wanders, degrees: Perception and the skill calm it; aimed down the barrel it
/// holds far stiller than from the hip, and walking makes it worse (not with Close quarters);
/// a Marksman's aimed shot stiller still. A pistol held out wanders a little more than a long
/// gun at the shoulder.
pub fn sway_deg(g: &Gunner, aiming: bool, moving: bool) -> f32 {
    let calm = (2.2 - 0.1 * g.perception.clamp(0, 15) as f32 - g.firearms.min(150) as f32 / 60.0)
        .clamp(0.2, 2.2);
    let hip = if aiming { 1.0 } else { 2.6 };
    let walk = match (moving, g.close_quarters) {
        (false, _) => 1.0,
        (true, true) => 1.15,
        (true, false) => 2.2,
    };
    let marksman = if aiming && g.marksman { 0.6 } else { 1.0 };
    let pistol = if g.long_gun { 1.0 } else { 1.25 };
    calm * hip * walk * marksman * pistol
}

/// The aim's jump at the shot, degrees: Steady halves it, and the skill takes off a little more.
pub fn kick_deg(g: &Gunner) -> f32 {
    KICK_DEG
        * if g.steady { 0.5 } else { 1.0 }
        * (1.0 - g.firearms.min(100) as f32 / 400.0)
        * if g.long_gun { 1.0 } else { 0.8 }
}

/// Seconds to load again: the gun's own time, a fifth shorter at skill 50 and two fifths at
/// 100, and Quick reload's share of that; never under [`MIN_RELOAD_S`].
pub fn reload_secs(g: &Gunner) -> f32 {
    let base = if g.reload_s > 0.0 { g.reload_s } else { 4.0 };
    let skill = 1.0 - g.firearms.min(100) as f32 / 250.0;
    let quick = if g.quick_reload { QUICK_RELOAD_K } else { 1.0 };
    (base * skill * quick).max(MIN_RELOAD_S)
}

/// One shot from `g`, aimed down the barrel or not, standing or walking.
pub fn fire(g: &Gunner, aiming: bool, moving: bool) -> Shot {
    Shot {
        speed_mps: muzzle_mps(g),
        gravity_k: gravity_k(g),
        damage: g.damage,
        damage_unseen: g.damage * SNEAK_K,
        armour_ignored: if g.piercing_round {
            PIERCING_ARMOUR
        } else {
            ARMOUR_IGNORED
        },
        through_cover: g.piercing_round,
        heard_m: HEARD_M,
        sway_deg: sway_deg(g, aiming, moving),
        kick_deg: kick_deg(g),
        suppress_s: if g.suppression { SUPPRESS_S } else { 0.0 },
        bend_deg: if g.ascended { BEND_DEG } else { 0.0 },
        reload_s: reload_secs(g),
    }
}

/// The shooter `who` is, from the rules: the gun in their hands (none: `None`).
pub fn gunner_of(world: &World, who: Entity) -> Option<Gunner> {
    let records = world.get_resource::<RpgRecords>()?;
    let bag = world.get::<Belongings>(who)?;
    let gun = bag
        .worn(records)
        .find(|(_, d)| d.class == engine_world::combat::ItemClass::Firearm)
        .map(|(_, d)| d)?;
    let skills = world.get::<Skills>(who);
    let perk = |p: &str| skills.is_some_and(|s| s.has_perk("firearms", p));
    let stats = world.get::<CharacterStats>(who);
    Some(Gunner {
        gun: gun.id.clone(),
        damage: stats.map_or(gun.damage, |s| s.melee_damage),
        range_m: if gun.range_m > 0.0 {
            gun.range_m
        } else {
            120.0
        },
        reload_s: gun.reload_s,
        long_gun: gun.two_handed,
        perception: world
            .get::<crate::Attributes>(who)
            .map_or(5, |a| a.perception),
        firearms: skills.map_or(0, |s| s.level("firearms")),
        steady: perk("steady"),
        marksman: perk("marksman"),
        close_quarters: perk("close_quarters"),
        quick_reload: perk("quick_reload"),
        piercing_round: perk("piercing_round"),
        suppression: perk("suppression"),
        ascended: skills
            .is_some_and(|s| matches!(s.rank("firearms"), crate::skills::Rank::Ascended(_))),
    })
}

/// The rounds the gun `gun` fires.
pub fn rounds_for(gun: &str) -> &'static str {
    if gun == "pattern_carbine" {
        CERAMIC
    } else {
        ROUNDS
    }
}

/// Shots left in a packet stack's condition.
fn shots_in(s: &Stack) -> u32 {
    (s.condition.clamp(0.0, 1.0) * SHOTS_PER_PACKET as f32).round() as u32
}

/// The shots of `rounds` that `bag` holds: every packet's, the opened ones' by their
/// condition.
pub fn rounds_left(bag: &Belongings, rounds: &str) -> u32 {
    bag.stacks
        .iter()
        .filter(|s| s.item == rounds)
        .map(|s| s.count * shots_in(s))
        .sum()
}

/// Takes one shot's round of `rounds` from `bag`: from an opened packet (the emptiest first),
/// else a new packet is opened (its own stack, nineteen in it). `false` when there are none.
pub fn spend_round(bag: &mut Belongings, rounds: &str) -> bool {
    let opened = bag
        .stacks
        .iter()
        .enumerate()
        .filter(|(_, s)| s.item == rounds && s.count > 0 && s.condition < 0.999 && shots_in(s) > 0)
        .min_by(|a, b| a.1.condition.total_cmp(&b.1.condition))
        .map(|(i, _)| i);
    let i = match opened {
        Some(i) => i,
        None => {
            let Some(j) = bag
                .stacks
                .iter()
                .position(|s| s.item == rounds && s.count > 0 && shots_in(s) > 0)
            else {
                return false;
            };
            if bag.stacks[j].count > 1 {
                bag.stacks[j].count -= 1;
                let one = Stack {
                    count: 1,
                    worn: None,
                    ..bag.stacks[j].clone()
                };
                bag.stacks.push(one);
                bag.stacks.len() - 1
            } else {
                j
            }
        }
    };
    let left = shots_in(&bag.stacks[i]).saturating_sub(1);
    if left == 0 {
        bag.stacks.remove(i);
    } else {
        bag.stacks[i].condition = left as f32 / SHOTS_PER_PACKET as f32;
    }
    bag.dirty = true;
    true
}

pub fn register(app: &mut App) {
    app.register_api(
        "rpg.gun",
        "What a shot from the gun in the player's (or `who`'s) hands does (wiki combat.md): \
         {who?, aiming? (default true), moving?} -> {speed_mps, gravity_k, damage, \
         damage_unseen, armour_ignored, through_cover, heard_m, sway_deg, kick_deg, \
         suppress_s, bend_deg, reload_s}, the shooter, and the shots left in the pouch.",
        r#"{"aiming": true}"#,
        |world, args: Value| {
            let e = who(world, &args)?;
            let g = gunner_of(world, e).ok_or("no gun in hand")?;
            let aiming = args.get("aiming").and_then(Value::as_bool).unwrap_or(true);
            let moving = args.get("moving").and_then(Value::as_bool).unwrap_or(false);
            let mut out = json!(fire(&g, aiming, moving));
            let rounds = rounds_for(&g.gun);
            out["rounds"] = json!(
                world
                    .get::<Belongings>(e)
                    .map_or(0, |b| rounds_left(b, rounds))
            );
            out["gunner"] = json!(g);
            Ok(out)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carbine() -> Gunner {
        Gunner {
            gun: "powder_carbine".into(),
            damage: 60.0,
            range_m: 120.0,
            reload_s: 4.0,
            long_gun: true,
            perception: 5,
            firearms: 15,
            ..Default::default()
        }
    }

    #[test]
    fn a_carbine_fires_fast_and_flat_through_half_the_armour_and_is_heard_far_off() {
        let s = fire(&carbine(), true, false);
        assert!((s.speed_mps - 352.0).abs() < 0.5, "{}", s.speed_mps);
        assert_eq!(s.armour_ignored, ARMOUR_IGNORED);
        assert_eq!(s.heard_m, HEARD_M);
        assert_eq!(s.damage_unseen, s.damage * SNEAK_K);
        assert!(!s.through_cover && s.bend_deg == 0.0 && s.suppress_s == 0.0);
        // Slow to load: most of the gun's own four seconds at skill 15.
        assert!(s.reload_s > 3.5 && s.reload_s < 4.0, "{}", s.reload_s);
    }

    #[test]
    fn aimed_and_still_it_holds_far_steadier_than_from_the_hip_or_walking() {
        let g = carbine();
        let aimed = sway_deg(&g, true, false);
        let hip = sway_deg(&g, false, false);
        let walking = sway_deg(&g, true, true);
        assert!(
            hip > aimed * 2.0 && walking > aimed * 2.0,
            "{aimed} {hip} {walking}"
        );
        let mut cq = carbine();
        cq.close_quarters = true;
        assert!(sway_deg(&cq, true, true) < walking * 0.6);
        let mut m = carbine();
        m.marksman = true;
        assert!(sway_deg(&m, true, false) < aimed);
        assert_eq!(
            sway_deg(&m, false, false),
            hip,
            "the hip shot isn't a marksman's"
        );
    }

    #[test]
    fn the_perks_change_the_shot_as_the_skill_tree_says() {
        let plain = fire(&carbine(), true, false);
        let mut g = carbine();
        g.steady = true;
        g.quick_reload = true;
        g.piercing_round = true;
        g.suppression = true;
        g.ascended = true;
        let s = fire(&g, true, false);
        assert!((s.kick_deg - plain.kick_deg * 0.5).abs() < 1e-4);
        assert!((s.reload_s - plain.reload_s * QUICK_RELOAD_K).abs() < 1e-4);
        assert!(s.through_cover && s.armour_ignored == PIERCING_ARMOUR);
        assert_eq!(s.suppress_s, SUPPRESS_S);
        assert_eq!(s.bend_deg, BEND_DEG);
        assert!(s.speed_mps > plain.speed_mps && s.gravity_k < plain.gravity_k);
        // Nothing loads quicker than the least a breech takes.
        let mut fast = g.clone();
        fast.firearms = 100;
        fast.reload_s = 1.0;
        assert_eq!(reload_secs(&fast), MIN_RELOAD_S);
    }

    #[test]
    fn rounds_come_twenty_to_a_packet_and_an_opened_one_keeps_its_count() {
        let mut bag = Belongings {
            stacks: vec![Stack::new(ROUNDS, 2)],
            ..Default::default()
        };
        assert_eq!(rounds_left(&bag, ROUNDS), 40);
        assert!(spend_round(&mut bag, ROUNDS));
        assert_eq!(rounds_left(&bag, ROUNDS), 39);
        // The opened packet is its own stack; the other stays whole.
        assert_eq!(bag.stacks.len(), 2);
        assert_eq!(bag.count(ROUNDS), 2);
        for _ in 0..19 {
            assert!(spend_round(&mut bag, ROUNDS));
        }
        assert_eq!(rounds_left(&bag, ROUNDS), 20);
        assert_eq!(bag.count(ROUNDS), 1, "the empty packet is gone");
        for _ in 0..20 {
            assert!(spend_round(&mut bag, ROUNDS));
        }
        assert_eq!(rounds_left(&bag, ROUNDS), 0);
        assert!(!spend_round(&mut bag, ROUNDS));
        assert_eq!(rounds_for("pattern_carbine"), CERAMIC);
        assert_eq!(rounds_for("powder_carbine"), ROUNDS);
        assert!(bag.dirty);
    }
}
