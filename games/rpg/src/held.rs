//! The tools in the hero's hands while it acts ([`crate::acts`]).
//!
//! The animation module draws a worker's tools only on the bodies it animates. The hero is the
//! movement module's rig, so even with its acts played, the pick swung at a seam, the picks in
//! a lock and the hammer on the anvil were air. Here the game makes them: the same tools in the
//! same grips as the animation module's villagers hold (its `tools::held_parts`),
//! each made to follow one of the hero's hands, which [`crate::hands`] places every frame after
//! the act's pose is laid over the rig.
//!
//! * The miner's pick while mining; the hooked pick and the wrench at a lock.
//! * The smith's hammer and the tongs with the bar, glowing (and lighting the hands) until the
//!   quench puts it out.
//! * The skinning knife over a kill; the purse out of a chest, from taking it to stowing it.
//! * The blade and the whetstone, honing.
//! * The dagger through a killing takedown until it is sheathed, or twisted out of the hand.
//! * Over a body on the ground: its purse, tugged off its belt; its cloak, bundled in the
//!   fist; the coil of rope while its wrists are wound. (The animation module draws those on
//!   its own bodies only; these are made here in its shapes.)
//!
//! The tools come once the act is a third of the way over the rig, and go with it.

use engine::prelude::*;
use engine::render::{MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_anim::BoneAttachment;
use engine_anim::build::humanoid as clips;
use engine_anim::tools::{Tool, held_parts};

use crate::acts::Acts;
use crate::flow::hero;

/// How far an act is over the rig before its tools are in the hands.
const SHOWN_FROM: f32 = 0.3;
/// The layers' weights over which their tools are held (the animation module's).
const TOOL_LAYER: f32 = 0.3;
const KNIFE_LAYER: f32 = 0.5;

/// A tool the hero holds for an act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kit {
    MinePick,
    Lockpicks,
    /// The hammer, and the tongs with the bar (`hot` until quenched).
    Smithing {
        hot: bool,
    },
    SkinKnife,
    /// The purse out of a chest.
    Loot,
    /// The blade and the whetstone.
    Whet,
    Dagger,
    /// A body's purse, tugged off its belt (a pat-down).
    Purse,
    /// A body's cloak, bundled in the right fist.
    Cloak,
    /// A coil of rope hanging from the right fist (tying wrists).
    Rope,
    /// A bandage roll, its free end hanging (binding a wound, tend.rs).
    Roll,
    /// A stopped leather flask (giving one fainted a drink).
    Flask,
    /// A door key, turned in the lock.
    Key,
    /// A wooden spoon, eating at a table (dining.rs).
    Spoon,
    /// The tankard off the table, drunk from or raised (dining.rs).
    Tankard,
    /// The axe, splitting firewood at a block (woodcut.rs).
    Axe,
    /// A rotten cabbage thrown at one in the stocks (stocks.rs).
    Pelt,
    /// The shepherd's pipe at the lips, played along at the dance (dancing.rs).
    Pipe,
}

/// The coil is in the fist from here until the knot is pulled tight (the animation's tie, s).
const ROPE_FROM: f32 = 2.6;
const LEATHER: u32 = 0x6a4428;
const CORD: u32 = 0xc9a35a;
const WOOL: u32 = 0x5c2328;
const HEMP: u32 = 0x9a8458;
/// The roll is in the fist while the linen is wound, the flask while it is held out (the
/// animation's first aid, s).
const ROLL_FROM: f32 = 2.6;
const FLASK_HELD: (f32, f32) = (1.8, 5.2);
const LINEN: u32 = 0xd8cfbd;
const FLASK_LEATHER: u32 = 0x5a3a22;
const CORK: u32 = 0x9a7a52;

/// A part of a tool in the hero's hand.
#[derive(Component, Debug, Clone, Copy)]
pub struct HeldKit;

/// What the hero holds now and its parts.
#[derive(Resource, Default)]
pub struct Held {
    pub kit: Option<Kit>,
    by: Option<Entity>,
    parts: Vec<Entity>,
}

/// The tool for the act playing: by the clip played over the body and how far it has run
/// (s), else by the acts' layers (their eased weights).
pub fn kit_for(layer: impl Fn(&str) -> f32, overlay: Option<(&str, f32)>) -> Option<Kit> {
    if let Some((clip, t)) = overlay {
        let kit = match clip {
            clips::QUENCH_CLIP => Some(Kit::Smithing {
                hot: t < clips::QUENCHED_AT,
            }),
            clips::WHETSTONE_CLIP => Some(Kit::Whet),
            clips::OPEN_CHEST_CLIP => (clips::LOOT_TAKEN_AT..clips::LOOT_STOWED_AT)
                .contains(&t)
                .then_some(Kit::Loot),
            clips::TAKEDOWN_LETHAL => (t < clips::DAGGER_SHEATHED_AT).then_some(Kit::Dagger),
            clips::TAKEDOWN_KNIFE_TWISTED => (t < clips::DAGGER_DROPPED_AT).then_some(Kit::Dagger),
            clips::TAKEDOWN_SLEEPER_LETHAL => {
                (t < clips::SLEEPER_SHEATHED_AT).then_some(Kit::Dagger)
            }
            clips::TAKEDOWN_DROP_LETHAL => (t < clips::DROP_SHEATHED_AT).then_some(Kit::Dagger),
            clips::PAT_DOWN => (clips::PURSE_TAKEN_AT..clips::PAT_DOWN_SECS)
                .contains(&t)
                .then_some(Kit::Purse),
            clips::STRIP_CLOAK => (t >= clips::CLOAK_TAKEN_AT).then_some(Kit::Cloak),
            clips::TIE_WRISTS => (ROPE_FROM..clips::BOUND_TIGHT_AT)
                .contains(&t)
                .then_some(Kit::Rope),
            clips::BIND_LEG => (ROLL_FROM..clips::BOUND_AT)
                .contains(&t)
                .then_some(Kit::Roll),
            clips::GIVE_DRINK => (FLASK_HELD.0..FLASK_HELD.1)
                .contains(&t)
                .then_some(Kit::Flask),
            clips::CUT_ROPE => (t < clips::KNIFE_AWAY_AT).then_some(Kit::Dagger),
            clips::UNLOCK_DOOR => (clips::KEY_TAKEN_AT..clips::KEY_STOWED_AT)
                .contains(&t)
                .then_some(Kit::Key),
            clips::EAT => (clips::SPOON_TAKEN_AT..clips::SPOON_LAID_AT)
                .contains(&t)
                .then_some(Kit::Spoon),
            clips::DRINK_SEATED => (clips::TANKARD_TAKEN_AT..clips::DRINK_SET_DOWN_AT)
                .contains(&t)
                .then_some(Kit::Tankard),
            clips::TOAST_SEATED => (clips::TANKARD_TAKEN_AT..clips::TOAST_SET_DOWN_AT)
                .contains(&t)
                .then_some(Kit::Tankard),
            clips::CHOP_CLIP => Some(Kit::Axe),
            // In the fist until it leaves it; the cup held up while they drink.
            clips::PELT_CLIP => (t < clips::PELT_RELEASE).then_some(Kit::Pelt),
            clips::GIVE_CLIP => (t < clips::GIVE_SECS - 0.2).then_some(Kit::Tankard),
            // The purse out while the chits are counted (street.rs).
            clips::PAY_CLIP => (t < clips::PAY_SECS - 0.3).then_some(Kit::Purse),
            // The tankard up to a wedding's couple (wedding.rs).
            clips::TOAST_ONCE_CLIP => (t < clips::TOAST_SECS - 0.2).then_some(Kit::Tankard),
            _ => None,
        };
        if kit.is_some() {
            return kit;
        }
    }
    if layer(clips::FORGING) > TOOL_LAYER {
        Some(Kit::Smithing { hot: true })
    } else if layer(clips::MINING) > TOOL_LAYER {
        Some(Kit::MinePick)
    } else if layer(clips::PICKING_LOCK) > TOOL_LAYER {
        Some(Kit::Lockpicks)
    } else if layer(clips::SKINNING) > KNIFE_LAYER {
        Some(Kit::SkinKnife)
    } else if layer(clips::MENACING) > TOOL_LAYER {
        Some(Kit::Dagger)
    } else if layer(clips::HOLDING_AXE) > TOOL_LAYER {
        Some(Kit::Axe)
    } else if layer(clips::PIPING) > TOOL_LAYER {
        Some(Kit::Pipe)
    } else {
        None
    }
}

/// The animation module's tool for a kit (none for what it draws only on its own bodies).
pub fn tool(kit: Kit) -> Option<Tool> {
    Some(match kit {
        Kit::MinePick => Tool::MinePick,
        Kit::Lockpicks => Tool::Lockpicks,
        Kit::Smithing { hot } => Tool::Smithing { hot },
        Kit::SkinKnife => Tool::SkinKnife,
        Kit::Loot => Tool::Loot,
        Kit::Whet => Tool::Whet,
        Kit::Dagger => Tool::Dagger,
        Kit::Key => Tool::DoorKey,
        Kit::Spoon => Tool::Spoon,
        Kit::Tankard => Tool::Cup,
        Kit::Axe => Tool::Axe,
        Kit::Pelt => Tool::Pelt,
        Kit::Pipe => Tool::Pipe,
        Kit::Purse | Kit::Cloak | Kit::Rope | Kit::Roll | Kit::Flask => return None,
    })
}

type Part = (&'static str, Shape, StandardMaterial, Vec3, Quat);

/// A tool's parts: (bone, shape, material, offset and turn in the fist). The animation
/// module's own, so the hero's tools are its villagers'.
pub fn parts(kit: Kit) -> Vec<Part> {
    match tool(kit) {
        Some(t) => held_parts(t),
        None => own_parts(kit),
    }
}

/// The purse, the cloak, the coil, the roll and the flask, in the animation module's shapes
/// and colours.
fn own_parts(kit: Kit) -> Vec<Part> {
    let leather = || StandardMaterial::hex(LEATHER).with_roughness(0.8);
    let cord = || StandardMaterial::hex(CORD).with_roughness(0.9);
    let wool = || StandardMaterial::hex(WOOL).with_roughness(0.97);
    let hemp = || StandardMaterial::hex(HEMP).with_roughness(0.95);
    let linen = || StandardMaterial::hex(LINEN).with_roughness(0.95);
    let flask = || StandardMaterial::hex(FLASK_LEATHER).with_roughness(0.75);
    match kit {
        Kit::Roll => vec![
            (
                "hand_r",
                Shape::Cylinder {
                    radius: 0.028,
                    height: 0.075,
                    segments: 20,
                },
                linen(),
                Vec3::new(0.0, -0.075, -0.02),
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            ),
            (
                "hand_r",
                Shape::Cuboid {
                    size: [0.05, 0.16, 0.004],
                },
                linen(),
                Vec3::new(0.0, -0.17, -0.03),
                Quat::from_rotation_x(0.2),
            ),
        ],
        Kit::Flask => vec![
            (
                "hand_r",
                Shape::RoundedCuboid {
                    size: [0.06, 0.15, 0.11],
                    radius: 0.028,
                    segments: 0,
                },
                flask(),
                Vec3::new(0.0, -0.08, -0.03),
                Quat::IDENTITY,
            ),
            (
                "hand_r",
                Shape::Cylinder {
                    radius: 0.013,
                    height: 0.05,
                    segments: 14,
                },
                flask(),
                Vec3::new(0.0, 0.01, -0.06),
                Quat::IDENTITY,
            ),
            (
                "hand_r",
                Shape::Cylinder {
                    radius: 0.011,
                    height: 0.02,
                    segments: 12,
                },
                StandardMaterial::hex(CORK).with_roughness(0.9),
                Vec3::new(0.0, 0.04, -0.06),
                Quat::IDENTITY,
            ),
        ],
        Kit::Purse => {
            // In the palm, the neck up past the thumb.
            let at = Vec3::new(0.0, -0.08, -0.03);
            let up = Vec3::new(0.0, 0.3, -1.0).normalize();
            let along = Quat::from_rotation_arc(Vec3::Y, up);
            vec![
                (
                    "hand_r",
                    Shape::Sphere {
                        radius: 0.045,
                        segments: 14,
                    },
                    leather(),
                    at,
                    Quat::IDENTITY,
                ),
                (
                    "hand_r",
                    Shape::Cylinder {
                        radius: 0.015,
                        height: 0.035,
                        segments: 12,
                    },
                    leather(),
                    at + up * 0.05,
                    along,
                ),
                (
                    "hand_r",
                    Shape::Torus {
                        radius: 0.017,
                        tube: 0.003,
                        segments: 12,
                    },
                    cord(),
                    at + up * 0.058,
                    along,
                ),
            ]
        }
        Kit::Cloak => {
            // Gathered in the fingers and hanging in folds below the fist.
            let sheet = |w: f32, h: f32, t: f32| Shape::RoundedCuboid {
                size: [w, h, t],
                radius: (t.min(w).min(h) * 0.45).min(0.03),
                segments: 0,
            };
            vec![
                (
                    "hand_r",
                    sheet(0.13, 0.3, 0.24),
                    wool(),
                    Vec3::new(-0.01, -0.17, 0.0),
                    Quat::from_rotation_y(0.2),
                ),
                (
                    "hand_r",
                    sheet(0.1, 0.2, 0.18),
                    wool(),
                    Vec3::new(0.03, -0.26, 0.06),
                    Quat::from_rotation_x(0.35),
                ),
            ]
        }
        Kit::Rope => vec![
            (
                "hand_r",
                Shape::Torus {
                    radius: 0.08,
                    tube: 0.014,
                    segments: 24,
                },
                hemp(),
                Vec3::new(0.0, -0.1, -0.02),
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            ),
            (
                "hand_r",
                Shape::Torus {
                    radius: 0.075,
                    tube: 0.013,
                    segments: 24,
                },
                hemp(),
                Vec3::new(0.012, -0.105, -0.025),
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 + 0.15),
            ),
        ],
        _ => Vec::new(),
    }
}

/// Put the act's tool in the hero's hands, or take it away (`PostUpdate`, after the act is
/// laid over the rig and before the hands place what they hold).
pub fn hold_kit(world: &mut World) {
    let h = hero(world);
    let want = match (h, world.get_resource::<Acts>()) {
        (Some(_), Some(acts)) if acts.weight >= SHOWN_FROM => kit_for(
            |n| acts.layer(n),
            acts.overlay.as_ref().map(|(c, t)| (c.as_str(), *t)),
        ),
        _ => None,
    };
    let mut held = world.remove_resource::<Held>().unwrap_or_default();
    let whole = held.parts.iter().all(|p| world.get_entity(*p).is_ok());
    if held.kit == want && held.by == h && whole {
        world.insert_resource(held);
        return;
    }
    for p in held.parts.drain(..) {
        if let Ok(e) = world.get_entity_mut(p) {
            e.despawn();
        }
    }
    held.kit = want;
    held.by = h;
    if let (Some(kit), Some(h)) = (want, h) {
        let at = world
            .get::<GlobalTransform>(h)
            .map_or(DVec3::ZERO, |g| g.translation());
        let t = Transform::from_translation(at);
        let list = parts(kit);
        let last = list.len().saturating_sub(1);
        for (i, (bone, shape, material, offset, rotation)) in list.into_iter().enumerate() {
            let attach = BoneAttachment::new(h, bone).with_offset(offset, rotation);
            let attach = if bone.starts_with("hand") {
                attach.in_fist()
            } else {
                attach
            };
            let mut e = world.spawn((
                Name::new("Tool in hand"),
                HeldKit,
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(shape, material),
                attach,
            ));
            if kit == (Kit::Smithing { hot: true }) && i == last {
                // The bar's glow on the hands and the anvil.
                e.insert(PointLight {
                    color: [1.0, 0.4, 0.1],
                    intensity_lm: 90.0,
                    range: 3.0,
                    radius: 0.03,
                });
            }
            held.parts.push(e.id());
        }
    }
    world.insert_resource(held);
}

pub fn register(app: &mut App) {
    app.init_resource::<Held>().add_systems(
        PostUpdate,
        hold_kit.after(crate::acts::play).before(crate::hands::hold),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::world::animation::AnimationParams;

    #[test]
    fn each_act_puts_its_own_tool_in_hand() {
        let mut p = AnimationParams::default();
        let none = kit_for(|n| p.get(n), None);
        assert_eq!(none, None);
        p.set(clips::MINING, 0.6);
        assert_eq!(kit_for(|n| p.get(n), None), Some(Kit::MinePick));
        p.set(clips::FORGING, 0.4);
        assert_eq!(
            kit_for(|n| p.get(n), None),
            Some(Kit::Smithing { hot: true }),
            "the anvil before the seam"
        );
        let mut q = AnimationParams::default();
        q.set(clips::PICKING_LOCK, 0.31);
        assert_eq!(kit_for(|n| q.get(n), None), Some(Kit::Lockpicks));
        let mut s = AnimationParams::default();
        s.set(clips::SKINNING, 0.4);
        assert_eq!(kit_for(|n| s.get(n), None), None, "the knife comes later");
        s.set(clips::SKINNING, 0.6);
        assert_eq!(kit_for(|n| s.get(n), None), Some(Kit::SkinKnife));
    }

    #[test]
    fn the_clips_over_the_body_hold_their_tools_for_their_moments() {
        let z = AnimationParams::default();
        let at = |clip: &str, t: f32| kit_for(|n| z.get(n), Some((clip, t)));
        assert_eq!(
            at(clips::QUENCH_CLIP, 0.2),
            Some(Kit::Smithing { hot: true })
        );
        assert_eq!(
            at(clips::QUENCH_CLIP, clips::QUENCHED_AT + 0.1),
            Some(Kit::Smithing { hot: false })
        );
        assert_eq!(at(clips::OPEN_CHEST_CLIP, 0.5), None, "the lid first");
        assert_eq!(
            at(clips::OPEN_CHEST_CLIP, clips::LOOT_TAKEN_AT + 0.1),
            Some(Kit::Loot)
        );
        assert_eq!(
            at(clips::OPEN_CHEST_CLIP, clips::LOOT_STOWED_AT + 0.1),
            None
        );
        assert_eq!(at(clips::TAKEDOWN_LETHAL, 1.0), Some(Kit::Dagger));
        assert_eq!(
            at(clips::TAKEDOWN_LETHAL, clips::DAGGER_SHEATHED_AT + 0.05),
            None,
            "sheathed"
        );
        // Over a body: the purse once it is tugged free, the cloak once it is off, the coil
        // while the rope is wound.
        assert_eq!(at(clips::PAT_DOWN, 2.0), None);
        assert_eq!(
            at(clips::PAT_DOWN, clips::PURSE_TAKEN_AT + 0.1),
            Some(Kit::Purse)
        );
        assert_eq!(at(clips::STRIP_CLOAK, 2.0), None);
        assert_eq!(
            at(clips::STRIP_CLOAK, clips::CLOAK_TAKEN_AT + 0.1),
            Some(Kit::Cloak)
        );
        assert_eq!(at(clips::TIE_WRISTS, 3.0), Some(Kit::Rope));
        assert_eq!(at(clips::TIE_WRISTS, clips::BOUND_TIGHT_AT + 0.1), None);
        assert_eq!(
            at(
                clips::TAKEDOWN_KNIFE_TWISTED,
                clips::DAGGER_DROPPED_AT + 0.05
            ),
            None,
            "twisted out of the hand"
        );
        assert_eq!(at(clips::TAKEDOWN_SLEEPER_LETHAL, 1.0), Some(Kit::Dagger));
        assert_eq!(at(clips::TAKEDOWN_DROP_LETHAL, 1.0), Some(Kit::Dagger));
        assert_eq!(
            at(clips::TAKEDOWN_DROP_LETHAL, clips::DROP_SHEATHED_AT + 0.1),
            None,
            "back at the belt"
        );
        assert_eq!(at(clips::TAKEDOWN_DROP, 1.0), None, "bare hands");
        assert_eq!(at(clips::WHETSTONE_CLIP, 1.0), Some(Kit::Whet));
        assert_eq!(at(clips::TAKEDOWN_CHOKE, 1.0), None, "bare hands");
    }

    #[test]
    fn every_tool_is_held_in_the_hands_and_the_hot_bar_is_last() {
        for kit in [
            Kit::MinePick,
            Kit::Lockpicks,
            Kit::Smithing { hot: true },
            Kit::Smithing { hot: false },
            Kit::SkinKnife,
            Kit::Loot,
            Kit::Whet,
            Kit::Dagger,
            Kit::Purse,
            Kit::Cloak,
            Kit::Rope,
        ] {
            let list = parts(kit);
            assert!(!list.is_empty(), "{kit:?}");
            assert!(list.iter().any(|p| p.0.starts_with("hand")), "{kit:?}");
            for (bone, _, _, offset, _) in &list {
                assert!(offset.length() < 1.0, "{kit:?} {bone}: {offset}");
            }
        }
        // Two-handed tools use both hands.
        for kit in [Kit::Lockpicks, Kit::Smithing { hot: true }, Kit::Whet] {
            let list = parts(kit);
            assert!(list.iter().any(|p| p.0 == "hand_l") && list.iter().any(|p| p.0 == "hand_r"));
        }
        let smith = parts(Kit::Smithing { hot: true });
        assert_eq!(
            smith.last().unwrap().0,
            "hand_l",
            "the bar in the tongs, last"
        );
    }

    #[test]
    fn the_tool_comes_and_goes_with_the_act() {
        let mut w = World::new();
        let h = w
            .spawn((
                crate::Hero,
                Transform::default(),
                GlobalTransform::default(),
            ))
            .id();
        let mut acts = Acts::default();
        acts.weight = 1.0;
        acts.set_layer(clips::MINING, 0.8);
        w.insert_resource(acts);
        w.init_resource::<Held>();
        hold_kit(&mut w);
        let count = |w: &mut World| {
            w.query::<(&HeldKit, &BoneAttachment)>()
                .iter(w)
                .filter(|(_, b)| b.target == Some(h))
                .count()
        };
        let pick = parts(Kit::MinePick).len();
        assert_eq!(count(&mut w), pick);
        assert_eq!(w.resource::<Held>().kit, Some(Kit::MinePick));
        // Still mining: the same parts.
        hold_kit(&mut w);
        assert_eq!(count(&mut w), pick);
        // The act goes off the rig: the pick goes.
        w.resource_mut::<Acts>().weight = 0.1;
        hold_kit(&mut w);
        assert_eq!(count(&mut w), 0);
        assert_eq!(w.resource::<Held>().kit, None);
    }

    /// At the block: the axe in the fists while it is held there, and through a stroke.
    #[test]
    fn the_axe_is_in_hand_at_the_block_and_through_a_stroke() {
        let none = |_: &str| 0.0;
        let holding = |n: &str| if n == clips::HOLDING_AXE { 0.8 } else { 0.0 };
        assert_eq!(kit_for(holding, None), Some(Kit::Axe));
        assert_eq!(kit_for(none, Some((clips::CHOP_CLIP, 0.6))), Some(Kit::Axe));
        assert_eq!(kit_for(none, None), None);
        assert!(matches!(tool(Kit::Axe), Some(Tool::Axe)));
        assert!(!parts(Kit::Axe).is_empty());
    }

    /// At the stocks: the cabbage in the fist until it is let go, the cup held up while they
    /// drink (stocks.rs).
    #[test]
    fn the_pelt_leaves_the_hand_and_the_cup_is_held_up() {
        let none = |_: &str| 0.0;
        assert_eq!(
            kit_for(none, Some((clips::PELT_CLIP, 0.3))),
            Some(Kit::Pelt)
        );
        assert_eq!(
            kit_for(none, Some((clips::PELT_CLIP, clips::PELT_RELEASE + 0.05))),
            None
        );
        assert_eq!(
            kit_for(none, Some((clips::GIVE_CLIP, 1.5))),
            Some(Kit::Tankard)
        );
        assert!(matches!(tool(Kit::Pelt), Some(Tool::Pelt)));
        assert!(!parts(Kit::Pelt).is_empty());
    }

    /// Piping along at the dance: the pipe at the lips (the head's, not a fist's) while the
    /// layer is on (dancing.rs).
    #[test]
    fn the_pipe_is_at_the_lips_while_piping() {
        let piping = |n: &str| if n == clips::PIPING { 0.9 } else { 0.0 };
        assert_eq!(kit_for(piping, None), Some(Kit::Pipe));
        assert!(matches!(tool(Kit::Pipe), Some(Tool::Pipe)));
        let parts = parts(Kit::Pipe);
        assert!(!parts.is_empty() && parts.iter().all(|p| p.0 == "head"));
    }

    /// At a table: the spoon in the fist through the spoonfuls, the tankard while it is off
    /// the table (drunk from, or raised to someone across it).
    #[test]
    fn at_table_the_spoon_and_the_tankard_are_in_hand_while_held() {
        let none = |_: &str| 0.0;
        assert_eq!(kit_for(none, Some((clips::EAT, 0.1))), None);
        assert_eq!(kit_for(none, Some((clips::EAT, 2.0))), Some(Kit::Spoon));
        assert_eq!(
            kit_for(none, Some((clips::EAT, clips::EAT_SECS - 0.1))),
            None
        );
        assert_eq!(
            kit_for(none, Some((clips::DRINK_SEATED, 2.0))),
            Some(Kit::Tankard)
        );
        assert_eq!(
            kit_for(
                none,
                Some((clips::DRINK_SEATED, clips::DRINK_SEATED_SECS - 0.1))
            ),
            None
        );
        assert_eq!(
            kit_for(none, Some((clips::TOAST_SEATED, clips::CLINK_AT))),
            Some(Kit::Tankard)
        );
        assert!(matches!(tool(Kit::Spoon), Some(Tool::Spoon)));
        assert!(matches!(tool(Kit::Tankard), Some(Tool::Cup)));
        assert!(!parts(Kit::Spoon).is_empty());
    }
}
