//! Enchanted blades (magic round 25): the element on the sword in the hero's hand.
//!
//! `engine_magic::edge` draws an element along a real weapon: the steel glows, the element's
//! look rides the length of the blade, a light rides its middle and a fast swing leaves a
//! ribbon behind the edge. It finds the weapon by the world's `WeaponPiece` on its meshes.
//! Here the game says which meshes those are and when the blade wears what:
//!
//! * **The hero's sword** is the movement module's pilot blade ([`mark`]): its pieces get a
//!   `WeaponPiece`, and a [`BladeLine`] from the rig's own numbers (the blade runs from the
//!   blade bone to `rig::blade_tip`), so nothing is guessed from the mesh.
//! * **A spell on the blade** (Flame blade, Frost blade, Storm blade: the Imbue cast) is the
//!   engine's own: the spell rides the weapon, its blows land it, and it is drawn along the
//!   blade for as long as it lasts.
//! * **An enchanted weapon** (`engine_rpg::enchanting`, worn in the main hand with charge
//!   left) wears its enchantment's element and colour whenever no spell rides it ([`wear`]).
//!   What its blows do stays the rules'.
//! * **One thing on a blade at a time, the last put on** ([`last_on`]): a spell cast on a
//!   coated blade burns the coat off; a coat worked into a blade a spell rides puts the spell
//!   out. (`engine_rpg::potions` asked for one rule; this is it, kept in one place.)
//!
//! Off in a film of the game as it was ([`BladeLooks::off`]).

use engine::prelude::*;
use engine::world::combat::WeaponPiece;
use engine_magic::blades::Imbued;
use engine_magic::edge::{self, BladeLine, Edge};
use engine_movement::look::person::BodyPart;
use engine_movement::look::rig::{self, Bone};
use engine_rpg::potions::Effects;
use engine_rpg::{Belongings, RpgRecords, Slot};
use engine_ui::toast::{self, ToastKind};

use crate::flow::hero;

/// What the game has put on the hero's blade, and what was on it a frame ago.
#[derive(Resource, Debug, Default)]
pub struct BladeLooks {
    /// Nothing is drawn (a film of the game as it was).
    pub off: bool,
    /// The edge on the hero's weapon is the enchantment's (ours to take off).
    ours: bool,
    had_spell: bool,
    had_coat: bool,
}

/// The look an enchantment's element is drawn with (the rules' element names).
pub fn look_of(element: &str) -> &'static str {
    match element {
        "fire" => "fire",
        "frost" => "frost",
        "storm" => "storm",
        "life" => "life",
        "dark" => "blood",
        "mind" => "phantasm",
        _ => "light",
    }
}

/// The pilot's blade pieces are marked as their owner's weapon, with the rig's own line.
pub fn mark(world: &mut World) {
    let mut q = world.query_filtered::<(Entity, &BodyPart), (
        With<engine::render::MeshRenderer>,
        Without<BladeLine>,
    )>();
    let new: Vec<(Entity, Entity)> = q
        .iter(world)
        .filter(|(_, p)| p.bone == Bone::Blade)
        .map(|(e, p)| (e, p.owner))
        .collect();
    for (e, holder) in new {
        world.entity_mut(e).insert((
            WeaponPiece { holder },
            BladeLine {
                base: Vec3::ZERO,
                tip: rig::blade_tip(),
            },
        ));
    }
}

/// The enchantment on the weapon in `who`'s main hand, as a look and a colour, while it has
/// charge left.
pub fn enchantment(world: &World, who: Entity) -> Option<(&'static str, [f32; 3])> {
    let records = world.get_resource::<RpgRecords>()?;
    let (_, s) = world
        .get::<Belongings>(who)?
        .worn_in(records, Slot::MainHand)?;
    let e = s.enchant.as_ref()?;
    if e.max_charge > 0.0 && e.charge <= 0.0 {
        return None;
    }
    let d = e.ids.first().and_then(|i| records.enchantments.get(i))?;
    Some((look_of(&d.element), d.colour))
}

/// One thing on a blade at a time, the last put on.
fn last_on(world: &mut World, h: Entity) {
    let spell = world.get::<Imbued>(h).is_some();
    let coat = world.get::<Effects>(h).is_some_and(|f| f.coat.is_some());
    let (had_spell, had_coat) = {
        let b = world.resource::<BladeLooks>();
        (b.had_spell, b.had_coat)
    };
    let mut now = (spell, coat);
    if spell && coat {
        if had_coat && !had_spell {
            // The spell came onto a coated blade: the coat burns off.
            if let Some(mut f) = world.get_mut::<Effects>(h) {
                f.coat = None;
            }
            now.1 = false;
            say(world, "The coat burns off", "A spell rides the blade now");
        } else {
            // A coat worked into a blade a spell rides: the spell goes out.
            world.entity_mut(h).remove::<Imbued>();
            now.0 = false;
            say(world, "The spell goes out", "The coat smothers it");
        }
    }
    let mut b = world.resource_mut::<BladeLooks>();
    (b.had_spell, b.had_coat) = now;
}

fn say(world: &mut World, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::ScreenRegistry>() {
        toast::notify(world, ToastKind::Info, "sparkle", title, text, 3.5);
    }
}

/// The hero's blade wears its enchantment whenever no spell rides it.
pub fn wear(world: &mut World) {
    let Some(h) = hero(world) else { return };
    last_on(world, h);
    if world.get::<Imbued>(h).is_some() {
        // The spell's own edge is on it (the engine draws it); ours comes back after.
        world.resource_mut::<BladeLooks>().ours = false;
        return;
    }
    let want = enchantment(world, h);
    let have = world
        .get::<Edge>(h)
        .map(|e| (e.look.clone(), e.color, e.of_imbue, e.left() > 0.0));
    let ours = world.resource::<BladeLooks>().ours;
    match (want, have) {
        (Some((look, color)), have)
            if have
                .as_ref()
                .is_none_or(|(l, c, spell, on)| *spell || !*on || l != look || *c != color) =>
        {
            edge::imbue(world, h, look, Some(color), 0.0);
            world.resource_mut::<BladeLooks>().ours = true;
        }
        (None, Some((_, _, false, true))) if ours => {
            edge::unimbue(world, h);
            world.resource_mut::<BladeLooks>().ours = false;
        }
        _ => {}
    }
}

/// `Update`: the blade is marked, and wears what is on it.
pub fn tend(world: &mut World) {
    if world.get_resource::<BladeLooks>().is_none_or(|b| b.off) {
        return;
    }
    mark(world);
    wear(world);
}

pub fn register(app: &mut App) {
    app.init_resource::<BladeLooks>().add_systems(Update, tend);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_element_of_the_rules_has_a_look_magic_draws() {
        for (element, look) in [
            ("fire", "fire"),
            ("frost", "frost"),
            ("storm", "storm"),
            ("dark", "blood"),
        ] {
            assert_eq!(look_of(element), look);
            assert!(engine_magic::Element::from_key(look).is_some(), "{look}");
        }
        // The rest are domains, drawn in their own colours.
        assert_eq!(look_of("clean"), "light");
        assert_ne!(edge::color_of("light"), edge::color_of("life"));
    }
}
