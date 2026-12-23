//! What hides you besides the dark (the wiki's Stealth, "Being seen": "Cover: tall grass,
//! crowds, steam, smoke and curtains all hide you. Leaves hide you from the side but not from
//! above." and "What you look like: dark clothes in the dark ... Bright armour in a dark room is
//! a lantern.").
//!
//! * **Your clothes.** What you wear gives back the light that falls on it: the coat's colour,
//!   by its brightness against a mid-grey ([`MID_GREY`]), scales the light the watch's eyes go
//!   by, from half for a black coat to half again for a pale one ([`look_of`]); a hood shades
//!   the face. Mail and plate catch a lamp: by lamplight they count for up to [`GLINT`] more
//!   again ([`glint`]). Kingdom Come: Deliverance gives every piece of clothing a visibility for
//!   the same reason.
//! * **What grows round you.** The ground's cover (foliage's [`GroundCover`]: tall grass,
//!   bracken, sedge, long dry grass) hides as much of you as stands over your eyes
//!   ([`CoverCell::hides`] at your stance, [`eye_m`]): little standing, most of you crouched in
//!   tall grass, all of you lying in it. From the side only: an eye looking down at you from
//!   [`SIDE_TO`] rad or steeper (one near, or up on a wall) sees over it ([`side`]). A body
//!   left lying in tall grass is found later for the same reason.
//! * **Smoke, fog and dust.** Between the eye and you (the world's [`Obscurance`]), what light
//!   gets through is all they see by; under [`HAZE_BLIND`] they see nothing ([`haze`]).
//!
//! The game's own eyes ([`crate::bodies::sees`]) weigh all three for each looker. NPC AI's read
//! the light on the body ([`engine::world::LightOnBody`]), which [`crate::sneak::measure`]
//! writes with the clothes and the cover (as seen from the side) in it. The sneak eye shows the
//! sum and says what helps or gives you away ([`words`]: "IN THE TALL GRASS", "ARMOUR CATCHES
//! THE LIGHT", "DARK CLOTHES").

use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::{CoverKind, GroundCover, MoveIntent, Obscurance};
use engine_anim::build::humanoid::PRONED;
use engine_rpg::{Belongings, RpgRecords, Slot};

/// A coat this bright (linear reflectance) looks as the light says; darker hides, paler shows.
pub const MID_GREY: f32 = 0.18;
/// The clothes scale the light the watch goes by within this.
pub const LOOK_MIN: f32 = 0.5;
pub const LOOK_MAX: f32 = 1.5;
/// Mail or plate by lamplight counts for up to this much more.
pub const GLINT: f32 = 0.9;
/// A hood over the face: the face's pale skin hidden, this much less.
pub const HOOD: f32 = 0.9;
/// Cover over all of you takes this much off how far you're seen.
pub const COVER_HIDES: f32 = 0.8;
/// Looked at from below this angle (rad, down from level) the cover hides all it can; from
/// [`SIDE_TO`] or steeper, none.
pub const SIDE_FROM: f32 = 0.3;
pub const SIDE_TO: f32 = 0.6;
/// Less light than this getting through the haze and nothing is seen.
pub const HAZE_BLIND: f32 = 0.2;

/// What someone wears, as eyes see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// How much the clothes scale the light (1 a mid-grey coat).
    pub factor: f32,
    /// 0 cloth .. 1 mail or plate.
    pub shine: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            factor: 1.0,
            shine: 0.0,
        }
    }
}

/// What `e` wears, as eyes see it: the coat's brightness (the armour over the clothes, else the
/// clothes), a hood, and the shine of mail or plate.
pub fn look_of(world: &World, e: Entity) -> Look {
    let Some(b) = world.get::<Belongings>(e) else {
        return Look::default();
    };
    let records = world.get_resource::<RpgRecords>();
    let look = |item: &str| {
        records
            .and_then(|r| r.items.get(item))
            .and_then(|d| d.look.clone())
    };
    let worn = |slot: Slot| b.stacks.iter().find(|s| s.worn == Some(slot));
    let mut shine: f32 = 0.0;
    let coat = worn(Slot::Body).or_else(|| worn(Slot::Clothes));
    let albedo = match coat.and_then(|s| look(&s.item)) {
        Some(l) => {
            let metal = l.top.as_deref() == Some("mail");
            if metal {
                shine = 1.0;
            }
            match l.top_color {
                // Steel rings read grey whatever is under them.
                Some([r, g, bl]) if metal => (0.2126 * r + 0.7152 * g + 0.0722 * bl).max(0.25),
                Some([r, g, bl]) => 0.2126 * r + 0.7152 * g + 0.0722 * bl,
                None if metal => 0.25,
                None if l.top.as_deref() == Some("shirt") => 0.35,
                None => 0.14,
            }
        }
        // A plain shirt, or something with no look.
        None => 0.3,
    };
    let mut factor = (albedo.max(0.0) / MID_GREY).sqrt();
    if let Some(l) = worn(Slot::Head).and_then(|s| look(&s.item)) {
        match l.headgear.as_deref() {
            Some(g) if g.contains("coif") || g.contains("helm") => shine = (shine + 0.4).min(1.0),
            Some(g) if g.contains("hood") => factor *= HOOD,
            _ => {}
        }
    }
    Look {
        factor: factor.clamp(LOOK_MIN, LOOK_MAX),
        shine,
    }
}

/// How much more mail or plate counts for in this light: by the lamps' share of it.
pub fn glint(look: &Look, lamps: f32, lux: f32) -> f32 {
    look.shine * GLINT * (lamps / lux.max(1e-3)).clamp(0.0, 1.0)
}

/// How high `e`'s eyes are over the ground, m: lying 0.35 (a body 0.3), crouched 1.0, standing
/// 1.6.
pub fn eye_m(world: &World, e: Entity) -> f32 {
    let prone = world
        .get::<AnimationParams>(e)
        .is_some_and(|p| p.get(PRONED) >= 0.5);
    if crate::bodies::body(world, e).is_some() {
        0.3
    } else if prone {
        0.35
    } else if world.get::<MoveIntent>(e).is_some_and(|m| m.crouch) {
        1.0
    } else {
        1.6
    }
}

/// `e`'s feet (the hero's transform is at their middle).
pub fn feet_of(world: &World, e: Entity) -> Option<DVec3> {
    let t = world.get::<Transform>(e)?.translation;
    Some(if world.get::<crate::Hero>(e).is_some() {
        t - DVec3::Y * 0.95
    } else {
        t
    })
}

/// How much of someone with eyes `eye_m` up the ground's cover at `feet` hides, 0..1, and what
/// grows there.
pub fn cover_at(world: &World, feet: DVec3, eye_m: f32) -> (f32, CoverKind) {
    world
        .get_resource::<GroundCover>()
        .and_then(|c| c.sample(feet))
        .map_or((0.0, CoverKind::Bare), |cell| {
            (cell.hides(eye_m), cell.kind)
        })
}

/// How much of the cover's hiding an eye at `eye` gets, looking at feet at `feet`: all of it
/// from the side, none looking steeply down.
pub fn side(eye: DVec3, feet: DVec3) -> f32 {
    let flat = (eye - feet).with_y(0.0).length().max(1e-3);
    let down = ((eye.y - feet.y).max(0.0) / flat).atan() as f32;
    ((SIDE_TO - down) / (SIDE_TO - SIDE_FROM)).clamp(0.0, 1.0)
}

/// How much of `e` the ground's cover hides from an eye at `eye`, 0..1.
pub fn hidden_from(world: &World, e: Entity, eye: DVec3) -> f32 {
    let Some(feet) = feet_of(world, e) else {
        return 0.0;
    };
    let (hides, _) = cover_at(world, feet, eye_m(world, e));
    if hides <= 0.0 {
        return 0.0;
    }
    hides * side(eye, feet)
}

/// The share of light that gets from `from` to `to` through smoke, fog and dust.
pub fn haze(world: &World, from: DVec3, to: DVec3) -> f32 {
    world
        .get_resource::<Obscurance>()
        .map_or(1.0, |o| o.transmittance(from, to))
}

/// How much the hero's clothes add to a visibility measured from the light alone (eyes see
/// light by its logarithm: the clothes scale the lux).
pub fn clothes_lift(world: &World, e: Entity) -> f32 {
    if world.get::<crate::Hero>(e).is_none() {
        return 0.0;
    }
    let look = world
        .get_resource::<crate::sneak::LightOnYou>()
        .map_or(1.0, |l| l.look);
    look.max(1e-3).log10() / 3.0
}

/// Lux that reads as visibility `v` (the [`crate::sneak::visibility`] scale turned back);
/// `dark` for nothing seen.
pub fn lux_of(v: f32, dark: f32) -> f32 {
    if v <= 0.0 {
        dark.min(0.1)
    } else {
        10f32.powf(3.0 * v.min(1.0) - 1.0)
    }
}

/// What the sneak eye says helps or gives you away, if anything does.
pub fn words(look: &Look, glint: f32, cover: f32, kind: CoverKind) -> Option<&'static str> {
    if cover >= 0.4 {
        return Some(match kind {
            CoverKind::TallGrass => "in the tall grass",
            CoverKind::Bracken => "in the bracken",
            CoverKind::Sedge => "in the reeds",
            CoverKind::DryGrass => "in the long grass",
            CoverKind::Heather => "in the heather",
            _ => "in cover",
        });
    }
    if glint >= 0.25 {
        Some("armour catches the light")
    } else if look.factor <= 0.75 {
        Some("dark clothes")
    } else if look.factor >= 1.25 {
        Some("pale clothes")
    } else {
        None
    }
}

/// Finds tall cover near `around` (within `within` m): the cell that hides a crouched body
/// most, nearest first (for the tour).
pub fn tall_cover_near(world: &World, around: DVec3, within: f64) -> Option<DVec3> {
    let cover = world.get_resource::<GroundCover>()?;
    let g = &cover.grid;
    let mut best: Option<(f32, f64, DVec3)> = None;
    for z in 0..g.height {
        for x in 0..g.width {
            let cell = g.data[(z * g.width + x) as usize];
            let hides = cell.hides(1.0);
            if hides < 0.45 {
                continue;
            }
            let c = g.origin + (DVec2::new(f64::from(x), f64::from(z)) + 0.5) * f64::from(g.cell);
            let p = DVec3::new(c.x, around.y, c.y);
            let d = p.distance(around);
            if d > within {
                continue;
            }
            let better =
                best.is_none_or(|(h, bd, _)| hides > h + 0.05 || (hides >= h - 0.05 && d < bd));
            if better {
                best = Some((hides, d, p));
            }
        }
    }
    best.map(|(_, _, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::world::{CoverCell, ObscuranceQuery};

    fn worn(world: &mut World, items: &[(&str, Slot)]) -> Entity {
        let mut b = Belongings::default();
        for (item, slot) in items {
            b.stacks.push(engine_rpg::Stack {
                item: (*item).into(),
                count: 1,
                worn: Some(*slot),
                ..Default::default()
            });
        }
        world.spawn((b, crate::Hero)).id()
    }

    #[test]
    fn dark_clothes_hide_pale_show_and_mail_catches_a_lamp() {
        let mut world = World::new();
        world.insert_resource(RpgRecords::base());
        let dark = worn(&mut world, &[("good_coat", Slot::Clothes)]);
        let pale = worn(&mut world, &[("servants_livery", Slot::Clothes)]);
        let mail = worn(&mut world, &[("mail_shirt", Slot::Body)]);
        let hooded = worn(
            &mut world,
            &[("good_coat", Slot::Clothes), ("plain_hood", Slot::Head)],
        );
        let [dark, pale, mail, hooded] = [dark, pale, mail, hooded].map(|e| look_of(&world, e));
        assert_eq!(dark.factor, LOOK_MIN, "a near-black coat");
        assert!(pale.factor > 1.4, "a pale livery: {}", pale.factor);
        assert!(hooded.factor <= dark.factor);
        assert_eq!(mail.shine, 1.0);
        assert_eq!(dark.shine, 0.0);
        // By a lamp the mail glints; under the moon alone it doesn't.
        assert!(glint(&mail, 9.0, 10.0) > 0.7);
        assert!(glint(&mail, 0.0, 0.3) == 0.0 && glint(&dark, 9.0, 10.0) == 0.0);
        assert_eq!(
            words(&dark, 0.0, 0.0, CoverKind::Bare),
            Some("dark clothes")
        );
        assert_eq!(
            words(&mail, 0.8, 0.0, CoverKind::Bare),
            Some("armour catches the light")
        );
        assert_eq!(
            words(&pale, 0.0, 0.0, CoverKind::Bare),
            Some("pale clothes")
        );
    }

    #[test]
    fn tall_grass_hides_the_crouched_from_the_side_not_from_above() {
        let mut world = World::new();
        let mut cover = GroundCover::around(DVec2::ZERO, 32.0, 1.0);
        let tall = CoverCell {
            kind: CoverKind::TallGrass,
            height_m: 1.1,
            density: 0.9,
            ..Default::default()
        };
        for c in cover.grid.data.iter_mut() {
            *c = tall;
        }
        world.insert_resource(cover);
        let h = world
            .spawn((
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
                MoveIntent {
                    crouch: true,
                    ..Default::default()
                },
            ))
            .id();
        let from_the_side = DVec3::new(8.0, 1.6, 0.0);
        let close_above = DVec3::new(1.5, 1.6, 0.0);
        let side_on = hidden_from(&world, h, from_the_side);
        assert!(side_on > 0.5, "crouched in tall grass: {side_on}");
        assert_eq!(hidden_from(&world, h, close_above), 0.0, "looked down into");
        assert!(tall_cover_near(&world, DVec3::new(3.0, 0.0, 3.0), 10.0).is_some());
        // Standing, the grass hides little.
        world.get_mut::<MoveIntent>(h).unwrap().crouch = false;
        assert!(hidden_from(&world, h, from_the_side) < side_on * 0.5);
    }

    struct Fog;
    /// A wall of smoke 2 m thick across x = 0.
    impl ObscuranceQuery for Fog {
        fn transmittance(&self, from: DVec3, to: DVec3) -> f32 {
            let (a, b) = (from.x.min(to.x), from.x.max(to.x));
            let inside = (b.min(1.0) - a.max(-1.0)).max(0.0);
            let len = inside / (to.x - from.x).abs().max(1e-9) * from.distance(to);
            (-3.0 * len as f32).exp()
        }
        fn extinction(&self, p: DVec3) -> f32 {
            if p.x.abs() < 1.0 { 3.0 } else { 0.0 }
        }
    }

    #[test]
    fn thick_smoke_between_hides_and_light_reads_back() {
        let mut world = World::new();
        assert_eq!(haze(&world, DVec3::ZERO, DVec3::X * 10.0), 1.0);
        let mut o = Obscurance::default();
        o.set("smoke", std::sync::Arc::new(Fog));
        world.insert_resource(o);
        let through = haze(
            &world,
            DVec3::new(-5.0, 1.0, 0.0),
            DVec3::new(5.0, 1.0, 0.0),
        );
        assert!(through < HAZE_BLIND, "through the smoke: {through}");
        assert!(haze(&world, DVec3::new(2.0, 1.0, 0.0), DVec3::new(8.0, 1.0, 0.0)) > 0.99);
        for lux in [0.5_f32, 3.0, 40.0] {
            let v = crate::sneak::visibility(lux);
            assert!((lux_of(v, 0.0) - lux).abs() / lux < 0.01, "{lux}");
        }
        assert_eq!(lux_of(0.0, 0.05), 0.05);
    }
}
