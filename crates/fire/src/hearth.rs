//! Kept fires of a house: a hearth with its chimney, a smithy's forge with its bellows.
//!
//! A kept fire ([`ContainedFire`]) burns for as long as someone tends it, lights the room and
//! warms whoever sits by it, but is no room fire: it never sets its room alight or fills its
//! smoke layer. With a [`Flue`] its smoke leaves at the top of the chimney, pale and slow,
//! as a village's chimneys smoke on a still evening; without one it smokes where it burns (a
//! brazier, a campfire).
//!
//! ```ignore
//! // A fireplace 1.1 m wide, its chimney top 4.2 m over the fire and 0.3 m back.
//! commands.spawn((hearth(1.1, Vec3::new(0.0, 4.2, -0.3)), Transform::from_translation(at)));
//! // A forge whose bellows blow every 3 s.
//! commands.spawn((forge(Vec3::new(0.0, 3.6, 0.0)), Transform::from_translation(at)));
//! ```

use engine_assets::Assets;
use engine_core::math::Vec3;
use engine_core::prelude::*;
use engine_render::{Image, Mesh, MeshRenderer};
use engine_world::{BurnState, Combustible};

use crate::objects::{BurnTime, Burning, ContainedFire, FlameLines, FlameShape};
use crate::props::{firewood_material, hearth_flame_lines, hearth_wood};

/// Where a kept fire's smoke leaves: the top of its chimney, in the fire's own frame (its
/// entity's transform, so it moves and turns with the house).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flue {
    /// The chimney's top, from the fire, m (its own frame).
    pub outlet: Vec3,
    /// How fast the smoke leaves it, m/s (a house chimney draws at 1 to 3 m/s).
    pub draft_m_s: f32,
    /// The chimney's inner radius, m.
    pub radius_m: f32,
    /// What shows above the chimney, kg per kg of wood burnt: smoke, and the tar and steam of
    /// a slow fire that condense in the cool evening air into a pale plume (a kilogram of
    /// seasoned wood burnt gives off over half a kilogram of water vapour, and a fire in a
    /// grate burns less cleanly than one in the open). Charcoal burns clean: a forge's is
    /// smaller.
    pub plume: f32,
}

impl Default for Flue {
    fn default() -> Self {
        Self {
            outlet: Vec3::new(0.0, 4.0, 0.0),
            draft_m_s: 2.0,
            radius_m: 0.2,
            plume: 0.9,
        }
    }
}

impl Flue {
    /// A chimney whose top is `outlet` from the fire.
    pub fn at(outlet: Vec3) -> Self {
        Self {
            outlet,
            ..Default::default()
        }
    }
}

/// A forge's bellows: every `period_s` a breath of air makes the fire flare up (its flames
/// stand `boost` times taller, its coals burn hotter) and settle again.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bellows {
    pub period_s: f32,
    /// How much taller the flames stand at the top of a breath (1 = no change).
    pub boost: f32,
    /// The flames' height between breaths, m (taken from the fire's shape when first seen).
    pub rest_height_m: f32,
}

impl Default for Bellows {
    fn default() -> Self {
        Self {
            period_s: 3.0,
            boost: 2.2,
            rest_height_m: 0.0,
        }
    }
}

impl Bellows {
    /// How strongly it blows `t` seconds in (0..1): a quick push, a slower fall, a pause.
    pub fn breath(&self, t: f32) -> f32 {
        let period = self.period_s.max(0.5);
        let u = (t / period).fract();
        if u < 0.15 {
            let k = u / 0.15;
            k * k * (3.0 - 2.0 * k)
        } else if u < 0.6 {
            let k = (u - 0.15) / 0.45;
            1.0 - k * k * (3.0 - 2.0 * k)
        } else {
            0.0
        }
    }
}

/// Logs on a bed of charcoal laid in a kept fire when it is first seen: a fireplace's, a
/// firebox `width_m` wide, its front toward −Z (turn the fire's entity to face its room).
/// The fire's [`FlameLines`] stand on the same logs (same `seed`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Firewood {
    pub width_m: f32,
    pub seed: u64,
    /// Logs on the charcoal (false: a forge's bed of coals alone).
    pub logs: bool,
}

impl Default for Firewood {
    fn default() -> Self {
        Self {
            width_m: 1.0,
            seed: 0x4EA7,
            logs: true,
        }
    }
}

/// The wood once laid (a child of the fire holding the mesh).
#[derive(Component, Debug, Clone, Copy)]
pub struct FirewoodLaid;

/// A fireplace's fire, `width_m` across, kept burning, its smoke up the chimney whose top is
/// `outlet` from it. Logs of about 6 kg, flames to half a meter, some 15 kW: a cottage's
/// hearth in the evening. Put it on the hearthstone; its light comes with it (drop any lamp
/// standing in for it).
pub fn hearth(width_m: f32, outlet: Vec3) -> impl Bundle {
    (
        Name::new("Hearth fire"),
        Combustible {
            fuel_kg: 6.0,
            moisture: 0.08,
            ignition_c: 250.0,
            temperature_c: 800.0,
            state: BurnState::Burning,
        },
        lit(6.0),
        BurnTime(3600.0),
        FlameShape {
            radius: (width_m * 0.3).clamp(0.15, 0.6),
            height: 0.55,
            offset: [0.0; 3],
        },
        ContainedFire { perpetual: true },
        Flue::at(outlet),
        FlameLines(hearth_flame_lines(width_m, Firewood::default().seed)),
        Firewood {
            width_m,
            ..Default::default()
        },
    )
}

/// A smithy's forge: a bed of coals with short flames, its bellows blowing every few
/// seconds, its smoke up the hood's chimney whose top is `outlet` from it.
pub fn forge(outlet: Vec3) -> impl Bundle {
    (
        Name::new("Forge fire"),
        Combustible {
            fuel_kg: 3.0,
            moisture: 0.0,
            ignition_c: 300.0,
            temperature_c: 1000.0,
            state: BurnState::Burning,
        },
        lit(3.0),
        BurnTime(3600.0),
        FlameShape {
            radius: 0.3,
            height: 0.22,
            offset: [0.0; 3],
        },
        ContainedFire { perpetual: true },
        Flue {
            outlet,
            draft_m_s: 2.5,
            radius_m: 0.25,
            plume: 0.3,
        },
        Bellows::default(),
        Firewood {
            width_m: 0.7,
            logs: false,
            ..Default::default()
        },
    )
}

/// A kept fire already burning well when the house is first seen (not a fire just lit).
fn lit(fuel_kg: f32) -> Burning {
    Burning {
        fuel0_kg: fuel_kg,
        intensity: 0.85,
        glow: 1.0,
        ..Default::default()
    }
}

/// Lay the wood in kept fires that have none yet: one mesh per size, shared.
pub fn lay_firewood(
    mut commands: Commands,
    q: Query<(Entity, &Firewood), Without<FirewoodLaid>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut images: Option<ResMut<Assets<Image>>>,
) {
    if q.is_empty() {
        return;
    }
    let (Some(meshes), Some(images)) = (meshes.as_deref_mut(), images.as_deref_mut()) else {
        return;
    };
    let material = firewood_material(images);
    for (e, wood) in &q {
        let key = format!(
            "fire/hearth/wood/{:08x}/{:x}/{}",
            wood.width_m.to_bits(),
            wood.seed,
            wood.logs
        );
        let mesh =
            meshes.get_or_insert_keyed(&key, || hearth_wood(wood.width_m, wood.seed, wood.logs));
        commands.entity(e).insert(FirewoodLaid);
        commands.spawn((
            Name::new("Firewood"),
            Transform::default(),
            MeshRenderer::new(mesh, material),
            ChildOf(e),
        ));
    }
}

/// Bellows blow: the fire's flames stand taller and its coals glow brighter with each breath.
pub fn blow_bellows(time: Res<Time>, mut q: Query<(&mut Bellows, &mut FlameShape, &mut Burning)>) {
    let t = time.elapsed_secs();
    for (mut bellows, mut shape, mut b) in &mut q {
        if bellows.rest_height_m <= 0.0 {
            bellows.rest_height_m = shape.height.max(0.05);
        }
        let breath = bellows.breath(t);
        let height = bellows.rest_height_m * (1.0 + (bellows.boost - 1.0) * breath);
        if (shape.height - height).abs() > 1e-3 {
            shape.height = height;
        }
        if b.intensity > 0.0 {
            b.glow = b.glow.max(0.6 + 0.4 * breath);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bellows_push_then_settle_then_rest() {
        let b = Bellows::default();
        assert_eq!(b.breath(0.0), 0.0);
        assert!(
            (b.breath(0.45) - 1.0).abs() < 1e-3,
            "full at 15% of the period"
        );
        assert!(b.breath(1.0) > 0.2 && b.breath(1.0) < 0.9);
        assert_eq!(b.breath(2.5), 0.0, "a pause before the next");
        assert!(b.breath(3.3) > 0.0, "and again");
    }
}
