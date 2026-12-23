//! Chests whose lids lift. A chest that holds things (a furniture look `Chest` with an
//! [`ItemContainer`]) is drawn as its body, iron-banded, and a lid hung on hinges along the back
//! of its rim. Opened by the hero (delve.rs), it is turned so its hasp faces them, they kneel at
//! its front, and the lid goes up with their hands through the animation's `open_chest`
//! ([`chest_lid`]), falls back open, and drops shut once they have walked away. Story events
//! `lid_opened` and `lid_shut` (target the chest) for the ears.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::StoryEvent;
use engine_anim::build::humanoid::{CHEST_AHEAD, CHEST_DEPTH, OPEN_CHEST_SECS, chest_lid};
use engine_rpg::ItemContainer;
use showcase::furniture::Kind;

use crate::builder::FurnitureLook;
use crate::flow::hero;
use crate::stage::mat;

/// How far the hero walks off before an opened lid drops shut, m.
const SHUT_AWAY_M: f64 = 4.5;
/// How long the lid takes to drop, s.
const SHUT_S: f32 = 0.45;

/// A chest drawn with a lid that lifts: its lid's hinge and its size.
#[derive(Component, Debug, Clone, Copy)]
pub struct Lidded {
    /// The lid's hinge (pivot) entity.
    pub hinge: Entity,
    pub size: Vec3,
}

/// A chest's lid hinge: how far open (degrees) and what it is doing.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Lid {
    pub angle: f32,
    /// Seconds into being heaved up by the hands.
    pub opening: Option<f32>,
    /// Open, waiting for whoever opened it to walk away.
    pub open: bool,
    /// Who opened it (the hero when none is named).
    pub by: Option<Entity>,
}

fn iron() -> StandardMaterial {
    crate::lamps::iron()
}

fn part(world: &mut World, of: Entity, name: &str, at: Vec3, shape: Shape, m: StandardMaterial) {
    world.spawn((
        Name::new(name.to_string()),
        Transform::from_translation(at.as_dvec3()),
        MeshRenderer::new(shape, m),
        ChildOf(of),
    ));
}

/// The chest's body, bands and hasp, and its lid on a hinge along the back of the rim (local
/// +Z is its front).
fn build(world: &mut World, chest: Entity, size: Vec3, wood: StandardMaterial) -> Lidded {
    let lid_h = (size.y * 0.25).clamp(0.08, 0.16);
    let (hx, hy, hz) = (size.x * 0.5, size.y * 0.5, size.z * 0.5);
    let body_h = size.y - lid_h;
    part(
        world,
        chest,
        "chest body",
        Vec3::new(0.0, -hy + body_h * 0.5, 0.0),
        Shape::RoundedCuboid {
            size: [size.x - 0.02, body_h, size.z - 0.02],
            radius: 0.012,
            segments: 0,
        },
        wood,
    );
    // Iron: two bands down the front, under and up the back; corner angles; the hasp.
    for x in [-hx * 0.55, hx * 0.55] {
        part(
            world,
            chest,
            "chest band",
            Vec3::new(x, -hy + body_h * 0.5, 0.0),
            Shape::Cuboid {
                size: [0.05, body_h + 0.004, size.z + 0.002],
            },
            iron(),
        );
    }
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        part(
            world,
            chest,
            "chest corner",
            Vec3::new(x * (hx - 0.02), -hy + body_h * 0.5, z * (hz - 0.02)),
            Shape::Cuboid {
                size: [0.045, body_h + 0.002, 0.045],
            },
            iron(),
        );
    }
    part(
        world,
        chest,
        "chest hasp plate",
        Vec3::new(0.0, -hy + body_h - 0.05, hz + 0.004),
        Shape::Cuboid {
            size: [0.07, 0.09, 0.012],
        },
        iron(),
    );
    // The hinge along the back of the rim, the lid on it reaching forward.
    let hinge = world
        .spawn((
            Name::new("chest lid hinge"),
            Transform::from_translation(DVec3::new(0.0, f64::from(-hy + body_h), f64::from(-hz))),
            Lid::default(),
            ChildOf(chest),
        ))
        .id();
    part(
        world,
        hinge,
        "chest lid",
        Vec3::new(0.0, lid_h * 0.5, hz),
        Shape::RoundedCuboid {
            size: [size.x, lid_h, size.z],
            radius: 0.02,
            segments: 0,
        },
        wood,
    );
    for x in [-hx * 0.55, hx * 0.55] {
        part(
            world,
            hinge,
            "chest lid band",
            Vec3::new(x, lid_h * 0.5, hz),
            Shape::Cuboid {
                size: [0.05, lid_h + 0.006, size.z + 0.006],
            },
            iron(),
        );
    }
    part(
        world,
        hinge,
        "chest hasp",
        Vec3::new(0.0, lid_h * 0.2, size.z + 0.008),
        Shape::Cuboid {
            size: [0.04, lid_h + 0.06, 0.012],
        },
        iron(),
    );
    Lidded { hinge, size }
}

/// Chests that hold things get their lids (`Update`).
fn give_lids(world: &mut World) {
    let chests: Vec<(Entity, Vec3, u64)> = {
        let mut q = world.query_filtered::<(Entity, &FurnitureLook), (
            With<ItemContainer>,
            With<MeshRenderer>,
            Without<Lidded>,
        )>();
        q.iter(world)
            .filter(|(_, f)| f.kind == Kind::Chest)
            .map(|(e, f)| (e, f.size, f.seed))
            .collect()
    };
    for (e, size, seed) in chests {
        let tint = [[0.36, 0.26, 0.18], [0.3, 0.22, 0.15], [0.4, 0.3, 0.2]][seed as usize % 3];
        let wood = mat(MaterialPreset::WoodPlanks, tint);
        let l = build(world, e, size, wood);
        let mut em = world.entity_mut(e);
        em.remove::<FurnitureLook>();
        if let Some(mut r) = em.get_mut::<MeshRenderer>() {
            r.visible = false;
        }
        em.insert(l);
    }
}

/// `h` (the hero, or a searcher) opens `chest`: turned so its front (hasp) faces them, and its
/// lid starts up with their hands. Where they kneel (feet) and the way they face, if it has a
/// lid.
pub fn open(world: &mut World, chest: Entity, h: Entity) -> Option<(DVec3, Vec3)> {
    let l = *world.get::<Lidded>(chest)?;
    let me = world.get::<Transform>(h)?.translation;
    let mut t = *world.get::<Transform>(chest)?;
    let front = t.rotation * Vec3::Z;
    let to_me = (me - t.translation).as_vec3().with_y(0.0);
    if to_me.dot(front) < 0.0 {
        // The hasp the other side: the chest turned about (its box the same either way).
        t.rotation *= Quat::from_rotation_y(std::f32::consts::PI);
        world.entity_mut(chest).insert(t);
    }
    let front = (t.rotation * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
    if let Some(mut lid) = world.get_mut::<Lid>(l.hinge) {
        lid.opening = Some(0.0);
        lid.open = false;
        lid.by = Some(h);
    }
    // The lid's front edge where the clip's is: `CHEST_AHEAD - CHEST_DEPTH / 2` ahead.
    let ahead = l.size.z * 0.5 + CHEST_AHEAD - CHEST_DEPTH * 0.5;
    let floor = t.translation.y - f64::from(l.size.y * 0.5);
    let at = t.translation + (front * ahead).as_dvec3();
    Some((DVec3::new(at.x, floor, at.z), -front))
}

/// `chest`'s lid lifted by `by` from inside it, `from` s into the hands' heave (it rises from
/// there on the same curve), and left open.
pub fn lift(world: &mut World, chest: Entity, by: Entity, from: f32) {
    let Some(l) = world.get::<Lidded>(chest).copied() else {
        return;
    };
    if let Some(mut lid) = world.get_mut::<Lid>(l.hinge) {
        lid.opening = Some(from.max(0.0));
        lid.open = false;
        lid.by = Some(by);
    }
    // (The creak is told for a heave from its start only.)
    world.write_message(StoryEvent {
        kind: "lid_opened".into(),
        actor: Some(by),
        target: Some(chest),
        amount: 1.0,
        ..Default::default()
    });
}

/// `chest`'s lid dropped shut now (one hiding inside pulls it down over them).
pub fn shut(world: &mut World, chest: Entity) {
    let Some(l) = world.get::<Lidded>(chest).copied() else {
        return;
    };
    if let Some(mut lid) = world.get_mut::<Lid>(l.hinge) {
        lid.opening = None;
        lid.open = false;
    }
}

/// Lids heaved up with the hands, left open, dropped shut when the hero has gone (`Update`).
fn swing_lids(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let me = hero(world).and_then(|h| world.get::<Transform>(h).map(|t| t.translation));
    let lids: Vec<(Entity, Lid, Option<Entity>)> = {
        let mut q = world.query::<(Entity, &Lid, Option<&ChildOf>)>();
        q.iter(world)
            .map(|(e, l, c)| (e, *l, c.map(|c| c.parent())))
            .collect()
    };
    for (e, mut l, chest) in lids {
        let before = l;
        if let Some(t) = l.opening {
            let t = t + dt;
            l.angle = chest_lid(t.min(OPEN_CHEST_SECS));
            if t >= OPEN_CHEST_SECS {
                l.opening = None;
                l.open = true;
            } else {
                l.opening = Some(t);
            }
        } else if l.open {
            let by =
                l.by.and_then(|b| world.get::<Transform>(b).map(|t| t.translation))
                    .or(me);
            let away = match (by, chest.and_then(|c| world.get::<Transform>(c))) {
                (Some(by), Some(ct)) => by.distance(ct.translation) > SHUT_AWAY_M,
                _ => true,
            };
            if away {
                l.open = false;
            }
        } else if l.angle > 0.0 {
            l.angle = (l.angle - dt / SHUT_S * 105.0).max(0.0);
        }
        // For the ears: the creak as it goes up, the slam as it comes down.
        let said = if before.opening == Some(0.0) {
            Some("lid_opened")
        } else if before.angle > 0.0 && l.angle <= 0.0 && !l.open && l.opening.is_none() {
            Some("lid_shut")
        } else {
            None
        };
        if let Some(kind) = said {
            let actor = l.by.or_else(|| hero(world));
            world.write_message(StoryEvent {
                kind: kind.into(),
                actor,
                target: chest,
                amount: 1.0,
                ..Default::default()
            });
        }
        if l.angle != before.angle
            && let Some(mut t) = world.get_mut::<Transform>(e)
        {
            t.rotation = Quat::from_rotation_x(-l.angle.to_radians());
        }
        if l.angle != before.angle || l.opening != before.opening || l.open != before.open {
            world.entity_mut(e).insert(l);
        }
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (give_lids, swing_lids).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_anim::build::humanoid::LID_OPEN;

    /// A chest gets a lid on its back hinge; opened from behind it turns to face the hero, the
    /// lid goes up with the clip and stays, then drops when the hero walks off.
    #[test]
    fn a_chest_turns_its_hasp_to_you_lifts_its_lid_and_drops_it_when_you_go() {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        register(&mut app);
        let chest = app
            .world
            .spawn((
                Name::new("chest"),
                Transform::from_translation(DVec3::new(0.0, 0.28, 0.0)),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [0.9, 0.56, 0.6],
                    },
                    iron(),
                ),
                FurnitureLook {
                    kind: Kind::Chest,
                    size: Vec3::new(0.9, 0.56, 0.6),
                    seed: 1,
                },
                ItemContainer::default(),
            ))
            .id();
        let h = app
            .world
            .spawn((
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, -1.5)),
            ))
            .id();
        app.update();
        let l = *app.world.get::<Lidded>(chest).expect("a lid");
        assert!(!app.world.get::<MeshRenderer>(chest).unwrap().visible);
        // From behind (local -Z): turned about, the hero kneeling at its front.
        let (feet, dir) = open(&mut app.world, chest, h).unwrap();
        let front = app.world.get::<Transform>(chest).unwrap().rotation * Vec3::Z;
        assert!(front.z < -0.99, "{front}");
        assert!(feet.z < -0.8 && feet.y.abs() < 1e-6, "{feet}");
        assert!(dir.z > 0.99);
        app.update_n((OPEN_CHEST_SECS / 0.05) as usize + 2);
        let lid = *app.world.get::<Lid>(l.hinge).unwrap();
        assert!(lid.open && (lid.angle - LID_OPEN).abs() < 0.5, "{lid:?}");
        // The lid's front edge is up over the back.
        let r = app.world.get::<Transform>(l.hinge).unwrap().rotation;
        assert!((r * Vec3::Z).y > 0.9);
        app.world.get_mut::<Transform>(h).unwrap().translation.z = -8.0;
        app.update_n(20);
        let lid = *app.world.get::<Lid>(l.hinge).unwrap();
        assert!(!lid.open && lid.angle == 0.0, "{lid:?}");
    }
}
