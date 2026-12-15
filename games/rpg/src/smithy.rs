//! The smithy and the still room as the hero's body does them (the animation module's smithy
//! cues), on the craft screen's heat:
//!
//! * smithing at the forge's anvil: squared up to the anvil, the tongs holding the bar on it and
//!   the hammer coming down three times a loop while the thing is on the heat (`forge`, sparks
//!   at each blow); taken off, the bar is turned and plunged into the slack tub at the anvil's
//!   left (`quench`, hissing steam);
//! * smelting: the bellows pumped while the ore is on the heat (`bellows`, the coals flaring at
//!   each blow);
//! * at a herb table or a bench: herbs ground in the mortar while a brew is on the heat
//!   (`mortar`), poured from the flask into a vial when it comes off (`pour_flask`);
//! * and the cave work's moments: chips of rock where the pick bites a seam.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::render::{MaterialPreset, PointLight};
use engine::world::SmokeEmission;
use engine::world::animation::{AnimationEvent, AnimationParams, AnimationTrigger};
use engine::world::physics::{Collider, RigidBody};
use engine_anim::build::humanoid::{
    ANVIL_AHEAD, ANVIL_TOP, BELLOWS, BENCH_TOP, FLASK_DOWN_AT, FLASK_FROM, FORGE, MORTAR,
    MORTAR_AT, POUR_SECS, QUENCH_AT, SEAM_AHEAD, SEAM_HEIGHT, TAKEN_UP_AT, VIAL_DOWN_AT, VIAL_FROM,
};
use engine_vfx::ParticleEffect;

use crate::builder::FurnitureLook;
use crate::craft::{Crafting, StationOf, Tab};
use crate::flow::hero;
use crate::stage::mat;
use crate::tinker::Flash;

/// The West End smithy's anvil (village.rs's block; its frame is the smithy's).
pub const ANVIL: &str = "westend anvil";
/// The slack tub the game sets at the anvil's left for quenching.
pub const TUB: &str = "westend slack tub";
/// The anvil block's middle in the smithy's frame (village.rs: `[ax - 0.32, 0.5, az - 0.14]` to
/// `[ax + 0.22, 0.82, az + 0.14]`, `(ax, az) = (-1.0, 0.1)`).
const ANVIL_MIDDLE: [f64; 3] = [-1.05, 0.66, 0.1];
/// Where the hero stands to pump the bellows (their tail at the hero's right front), from the
/// anvil's middle in the smithy's frame, facing the forge (the smithy's -X).
const BELLOWS_STAND: [f64; 2] = [0.39, -1.35];
/// The forge's coals in the smithy's frame (village.rs: the hearth at `(-hx + 1.05, 0.85,
/// -hz + 1.05)`, `(hx, hz) = (3.6, 2.6)`).
const COALS: [f64; 3] = [-2.55, 0.92, -1.55];
/// The slack tub: its radius and height (its water at the rim, just over the quench's depth).
const TUB_R: f32 = 0.21;
const TUB_H: f32 = 0.62;

/// What the hands are at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    /// Hammering at the anvil.
    Forge,
    /// Pumping the forge's bellows (smelting).
    Bellows,
    /// Grinding herbs at a bench.
    Mortar,
}

/// The hands at work: what, at which thing (the station's), for how long.
#[derive(Resource, Debug, Default, Clone)]
pub struct Working {
    pub now: Option<(Work, Entity)>,
    /// The tour's work, without the craft screen.
    pub tour: Option<(Work, Entity)>,
    /// The flask and the vial set on the bench by the mortar (the hands take them up to pour).
    pub bench: Vec<Entity>,
    /// Seconds into pouring, while it plays.
    pub pour_t: Option<f32>,
}

/// What a station's open craft screen has the hands at while its thing is on the heat.
fn crafting_work(world: &World, h: Entity) -> Option<(Work, Entity)> {
    let c = world.get_resource::<Crafting>()?;
    c.heat?;
    let thing = world.get::<StationOf>(c.station).map_or(c.station, |s| s.0);
    let work = match c.tabs.get(c.tab).copied()? {
        Tab::Recipes("smithing") => {
            let smelting = crate::craft::recipes_of(world, h, c)
                .get(c.sel)
                .is_some_and(|r| r.id.starts_with("smelt"));
            if smelting { Work::Bellows } else { Work::Forge }
        }
        Tab::Brew | Tab::Recipes("alchemy") => Work::Mortar,
        _ => return None,
    };
    Some((work, thing))
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn set_param(world: &mut World, e: Entity, key: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if (p.get(key) - v).abs() > 0.02 {
        p.set(key, v);
        world.entity_mut(e).insert(p);
    }
}

fn named(world: &mut World, name: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Name)>();
    q.iter(world)
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

/// A point in the smithy's frame (from the anvil's middle) in the world.
fn smithy_point(t: &Transform, local: [f64; 3]) -> DVec3 {
    let d = DVec3::new(
        local[0] - ANVIL_MIDDLE[0],
        local[1] - ANVIL_MIDDLE[1],
        local[2] - ANVIL_MIDDLE[2],
    );
    t.translation + (t.rotation.as_dquat() * d)
}

/// The hero's feet and the way they face.
fn feet_and_facing(world: &World, h: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(h)?;
    Some((
        t.translation - DVec3::Y * 0.95,
        crate::flow::facing(world, h),
    ))
}

/// A point in the hero's frame (the clips' character frame: +X right, -Z ahead; a 1.8 m body,
/// scaled to the hero's height).
fn hero_point(world: &World, h: Entity, local: Vec3) -> Option<DVec3> {
    let (feet, f) = feet_and_facing(world, h)?;
    let local = local * crate::takedown::scale(world, h);
    let right = f.cross(Vec3::Y);
    Some(feet + (right * local.x + Vec3::Y * local.y - f * local.z).as_dvec3())
}

/// Stands the hero at `at` (feet kept at their height) facing `dir`, if it is within a few
/// steps (they are at the station already); else only turns them.
fn stand(world: &mut World, h: Entity, at: DVec3, dir: Vec3) {
    let Some((feet, _)) = feet_and_facing(world, h) else {
        return;
    };
    let at = DVec3::new(at.x, feet.y, at.z);
    if at.distance(feet) < 3.0 {
        crate::flow::place_hero(world, h, at, dir);
    } else {
        crate::flow::face(world, h, dir);
    }
}

/// Squares the hero up to the thing for the work: the anvil's face [`ANVIL_AHEAD`] ahead, the
/// bellows' tail at the right front, a bench's mortar [`MORTAR_AT`] ahead over its near edge.
fn square_up(world: &mut World, h: Entity, work: Work, thing: Entity) {
    let Some(t) = world.get::<Transform>(thing).copied() else {
        return;
    };
    // The clips' reach is a 1.8 m body's.
    let k = crate::takedown::scale(world, h);
    let anvil = world
        .get::<Name>(thing)
        .is_some_and(|n| n.as_str() == ANVIL);
    let rot = t.rotation;
    match work {
        Work::Forge | Work::Bellows if anvil => {
            let (at, dir) = if work == Work::Forge {
                (
                    smithy_point(
                        &t,
                        [
                            ANVIL_MIDDLE[0],
                            0.0,
                            ANVIL_MIDDLE[2] + f64::from(ANVIL_AHEAD * k),
                        ],
                    ),
                    rot * Vec3::NEG_Z,
                )
            } else {
                (
                    smithy_point(
                        &t,
                        [
                            ANVIL_MIDDLE[0] + BELLOWS_STAND[0],
                            0.0,
                            ANVIL_MIDDLE[2] + BELLOWS_STAND[1],
                        ],
                    ),
                    rot * Vec3::NEG_X,
                )
            };
            stand(world, h, at, dir);
        }
        _ => {
            // A table or a block: stand off its nearer long face, on the hero's side of it.
            let size = world
                .get::<FurnitureLook>(thing)
                .map_or(Vec3::new(0.6, BENCH_TOP, 0.6), |f| f.size);
            let Some((feet, _)) = feet_and_facing(world, h) else {
                return;
            };
            let (ax, az) = (rot * Vec3::X, rot * Vec3::Z);
            let (axis, depth) = if size.x <= size.z {
                (ax, size.x)
            } else {
                (az, size.z)
            };
            let to_me = (feet - t.translation).as_vec3().with_y(0.0);
            let n = if to_me.dot(axis) >= 0.0 { axis } else { -axis };
            // The mortar a hand's breadth in from the near edge; an anvil's middle at the reach.
            let off = match work {
                Work::Mortar => depth * 0.5 + (MORTAR_AT.z.abs() - 0.2) * k,
                _ => ANVIL_AHEAD * k,
            };
            let at = t.translation + (n * off).as_dvec3();
            stand(world, h, at, -n);
        }
    }
}

/// The work is done (taken off the heat): the bar quenched, the brew poured.
fn finish(world: &mut World, h: Entity, work: Work) {
    match work {
        Work::Forge => trigger(world, h, "quench"),
        Work::Mortar => {
            trigger(world, h, "pour_flask");
            world.init_resource::<Working>();
            world.resource_mut::<Working>().pour_t = Some(0.0);
        }
        Work::Bellows => {}
    }
}

/// A flask of the brew and an empty vial on the bench where the pouring's hands take them up.
fn set_bench(world: &mut World, h: Entity) {
    let glass = |c: [f32; 3]| StandardMaterial::color(c[0], c[1], c[2]).with_roughness(0.12);
    let mut out = Vec::new();
    if let Some(at) = hero_point(world, h, FLASK_FROM) {
        let flask = world
            .spawn((
                Name::new("bench flask"),
                Transform::from_translation(at + DVec3::Y * 0.055),
                MeshRenderer::new(
                    Shape::Sphere {
                        radius: 0.055,
                        segments: 12,
                    },
                    glass([0.3, 0.45, 0.28]),
                ),
            ))
            .id();
        world.spawn((
            Name::new("bench flask neck"),
            Transform::from_xyz(0.0, 0.075, 0.0),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.014,
                    height: 0.06,
                    segments: 8,
                },
                glass([0.3, 0.45, 0.28]),
            ),
            ChildOf(flask),
        ));
        out.push(flask);
    }
    if let Some(at) = hero_point(world, h, VIAL_FROM) {
        out.push(
            world
                .spawn((
                    Name::new("bench vial"),
                    Transform::from_translation(at + DVec3::Y * 0.04),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.014,
                            height: 0.08,
                            segments: 8,
                        },
                        glass([0.75, 0.8, 0.82]),
                    ),
                ))
                .id(),
        );
    }
    world.init_resource::<Working>();
    let old = std::mem::replace(&mut world.resource_mut::<Working>().bench, out);
    for e in old {
        if world.get_entity(e).is_ok() {
            world.entity_mut(e).despawn();
        }
    }
}

/// The bench's flask and vial hidden while in the hands, cleared away once the bench is left
/// (`Update`).
fn bench(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    world.init_resource::<Working>();
    let mut w = world.resource::<Working>().clone();
    if let Some(t) = w.pour_t {
        let t = t + dt;
        w.pour_t = (t < POUR_SECS).then_some(t);
    }
    let t = w.pour_t.unwrap_or(-1.0);
    for (i, &e) in w.bench.iter().enumerate() {
        let down = if i == 0 { FLASK_DOWN_AT } else { VIAL_DOWN_AT };
        let shown = !(TAKEN_UP_AT..down).contains(&t);
        if let Some(mut r) = world.get_mut::<MeshRenderer>(e)
            && r.visible != shown
        {
            r.visible = shown;
        }
        let kids: Vec<Entity> = world
            .get::<Children>(e)
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        for k in kids {
            if let Some(mut r) = world.get_mut::<MeshRenderer>(k)
                && r.visible != shown
            {
                r.visible = shown;
            }
        }
    }
    let left = w.now.is_none() && w.pour_t.is_none() && !world.contains_resource::<Crafting>();
    if left && !w.bench.is_empty() {
        for e in std::mem::take(&mut w.bench) {
            if world.get_entity(e).is_ok() {
                world.entity_mut(e).despawn();
            }
        }
    }
    let mut r = world.resource_mut::<Working>();
    r.pour_t = w.pour_t;
    r.bench = w.bench;
}

/// The hands at the craft screen's work, or the tour's (`Update`).
fn hands(world: &mut World) {
    let Some(h) = hero(world) else { return };
    world.init_resource::<Working>();
    let w = world.resource::<Working>().clone();
    let now = w.tour.or_else(|| crafting_work(world, h));
    if now != w.now {
        // Taken off the heat with the screen still up (not walked away from).
        if let Some((work, _)) = w.now
            && w.tour.is_none()
            && world
                .get_resource::<Crafting>()
                .is_some_and(|c| c.heat.is_none())
        {
            finish(world, h, work);
        }
        if let Some((work, thing)) = now {
            square_up(world, h, work, thing);
            match work {
                Work::Forge => trigger(world, h, "heat_iron"),
                Work::Mortar if world.resource::<Working>().bench.is_empty() => {
                    set_bench(world, h);
                }
                _ => {}
            }
        }
        world.resource_mut::<Working>().now = now;
    }
    let on = |k: Work| now.is_some_and(|(w, _)| w == k);
    for (key, k) in [
        (FORGE, Work::Forge),
        (BELLOWS, Work::Bellows),
        (MORTAR, Work::Mortar),
    ] {
        set_param(world, h, key, if on(k) { 1.0 } else { 0.0 });
    }
}

/// The tour puts the hands to `work` at the thing named `thing` (None: stops; `finish` plays the
/// quench or the pouring as it stops).
pub fn tour_work(world: &mut World, work: Option<(Work, &str)>, finish_it: bool) {
    let at = work.and_then(|(w, name)| named(world, name).map(|e| (w, e)));
    world.init_resource::<Working>();
    let was = world.resource::<Working>().tour;
    world.resource_mut::<Working>().tour = at;
    if finish_it && let (Some((w, _)), Some(h)) = (was, hero(world)) {
        finish(world, h, w);
    }
}

/// A puff of steam off the quench a moment after the bar goes in.
#[derive(Component, Debug, Clone, Copy)]
struct Steam {
    left: f32,
    puffs: u32,
}

/// Sparks off the hammer, steam off the quench, the coals flaring at the bellows' blow, chips
/// off the seam where the pick bites (`Update`).
fn moments(world: &mut World, mut seen: Local<MessageCursor<AnimationEvent>>) {
    let evs: Vec<AnimationEvent> = match world.get_resource::<Messages<AnimationEvent>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for ev in evs.iter().filter(|e| e.entity == h) {
        match ev.name.as_str() {
            "hammer_strike" => {
                if let Some(at) = hero_point(world, h, Vec3::new(0.0, ANVIL_TOP, -ANVIL_AHEAD)) {
                    world.spawn((
                        Name::new("hammer sparks"),
                        Transform::from_translation(at),
                        ParticleEffect::once("impact.sparks").with_scale(0.28),
                    ));
                }
            }
            "quenched" => {
                if let Some(at) = hero_point(world, h, QUENCH_AT) {
                    world.spawn((
                        Name::new("quench steam"),
                        Transform::from_translation(at),
                        Steam {
                            left: 1.6,
                            puffs: 0,
                        },
                    ));
                }
            }
            "bellows_blow" => {
                let coals = named(world, ANVIL)
                    .and_then(|a| world.get::<Transform>(a).copied())
                    .map(|t| smithy_point(&t, COALS));
                if let Some(at) = coals {
                    world.spawn((
                        Name::new("coals flare"),
                        Transform::from_translation(at + DVec3::Y * 0.2),
                        PointLight {
                            color: [1.0, 0.5, 0.18],
                            intensity_lm: 2400.0,
                            range: 6.0,
                            radius: 0.3,
                        },
                        Flash {
                            left: 0.55,
                            total: 0.55,
                            lm: 2400.0,
                        },
                    ));
                    world.spawn((
                        Name::new("coals sparks"),
                        Transform::from_translation(at + DVec3::Y * 0.1),
                        ParticleEffect::once("impact.sparks").with_scale(0.22),
                    ));
                }
            }
            "pick_strike" => {
                if let Some(at) = hero_point(world, h, Vec3::new(0.05, SEAM_HEIGHT, -SEAM_AHEAD)) {
                    world.spawn((
                        Name::new("pick chips"),
                        Transform::from_translation(at),
                        ParticleEffect::once("impact.rock").with_scale(0.3),
                    ));
                }
            }
            _ => {}
        }
    }
    // Steam rising off the tub in puffs.
    let dt = world.resource::<Time>().delta_secs();
    let steams: Vec<(Entity, Steam, DVec3)> = {
        let mut q = world.query::<(Entity, &Steam, &Transform)>();
        q.iter(world)
            .map(|(e, s, t)| (e, *s, t.translation))
            .collect()
    };
    for (e, mut s, at) in steams {
        s.left -= dt;
        let due = ((1.6 - s.left) / 0.3) as u32 + 1;
        while s.puffs < due.min(5) {
            s.puffs += 1;
            world.write_message(SmokeEmission {
                position: at + DVec3::Y * 0.05,
                velocity: Vec3::new(0.0, 0.9, 0.0),
                radius: 0.12,
                mass_kg: 0.012,
                temperature_c: 100.0,
                darkness: 0.0,
            });
            world.spawn((
                Name::new("quench mist"),
                Transform::from_translation(at + DVec3::Y * 0.1),
                ParticleEffect::once("water.mist").with_scale(0.3),
            ));
        }
        if s.left <= 0.0 {
            world.despawn(e);
        } else {
            world.entity_mut(e).insert(s);
        }
    }
}

/// The slack tub at the anvil's left, where the quench's bar goes in (`Update`, once the
/// smithy is built).
fn place_tub(world: &mut World, mut tries: Local<u32>) {
    if *tries > 600 {
        return;
    }
    *tries += 1;
    if *tries % 30 != 1 {
        return;
    }
    if named(world, TUB).is_some() {
        *tries = 601;
        return;
    }
    let Some(t) = named(world, ANVIL).and_then(|a| world.get::<Transform>(a).copied()) else {
        return;
    };
    // The hero at the anvil faces the smithy's -Z with its +X at the right: the quench's water
    // point in that frame.
    let stand = [
        ANVIL_MIDDLE[0],
        0.0,
        ANVIL_MIDDLE[2] + f64::from(ANVIL_AHEAD),
    ];
    let local = [
        stand[0] + f64::from(QUENCH_AT.x),
        0.0,
        stand[2] + f64::from(QUENCH_AT.z),
    ];
    let floor = t.translation.y - ANVIL_MIDDLE[1];
    let mut at = smithy_point(&t, local);
    at.y = floor;
    let tub = world
        .spawn((
            Name::new(TUB),
            Transform::from_translation(at + DVec3::Y * f64::from(TUB_H * 0.5))
                .with_rotation(t.rotation),
            // A cut-down barrel: staves and hoops (the furniture look's), open-topped
            // with the water in it.
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: TUB_R,
                    height: TUB_H,
                    segments: 18,
                },
                mat(MaterialPreset::WoodPlanks, [0.4, 0.3, 0.21]),
            ),
            FurnitureLook {
                kind: showcase::furniture::Kind::Barrel,
                size: Vec3::new(TUB_R * 2.0, TUB_H, TUB_R * 2.0),
                seed: 2,
            },
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(TUB_R, TUB_H * 0.5, TUB_R)),
        ))
        .id();
    // The water at the rim, where the quench's bar goes in.
    world.spawn((
        Name::new("slack tub water"),
        Transform::from_xyz(0.0, f64::from(TUB_H * 0.5 + 0.004), 0.0),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: TUB_R - 0.025,
                height: 0.012,
                segments: 18,
            },
            StandardMaterial::hex(0x101a1c).with_roughness(0.05),
        ),
        ChildOf(tub),
    ));
    *tries = 601;
}

pub fn register(app: &mut App) {
    app.init_resource::<Working>();
    app.add_systems(Update, (place_tub, hands, bench, moments).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;
    use serde_json::json;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    fn param(app: &App, h: Entity, key: &str) -> f32 {
        app.world
            .get::<AnimationParams>(h)
            .map_or(0.0, |p| p.get(key))
    }

    fn anvil(app: &mut App, yaw: f32) -> Entity {
        app.world
            .spawn((
                Name::new(ANVIL),
                Transform::from_translation(DVec3::new(0.5, 0.66, -0.9))
                    .with_rotation(Quat::from_rotation_y(yaw)),
            ))
            .id()
    }

    /// At the smithy's anvil the hero stands at its face and hammers while the iron is on the
    /// heat, and the tub stands at their left where the quench puts the bar.
    #[test]
    fn the_smith_hammers_at_the_anvil_and_quenches_in_the_tub_at_the_left() {
        let (mut app, h) = app();
        anvil(&mut app, 0.6);
        app.update_n(31);
        let tub = named(&mut app.world, TUB).expect("a slack tub at the anvil");
        tour_work(&mut app.world, Some((Work::Forge, ANVIL)), false);
        app.update_n(2);
        assert_eq!(param(&app, h, FORGE), 1.0);
        // The anvil's middle at the clip's reach ahead of the feet, at the clip's height.
        let ahead = hero_point(&app.world, h, Vec3::new(0.0, ANVIL_TOP, -ANVIL_AHEAD)).unwrap();
        let anvil_e = named(&mut app.world, ANVIL).unwrap();
        let a = app.world.get::<Transform>(anvil_e).unwrap().translation;
        assert!(
            DVec3::new(ahead.x - a.x, 0.0, ahead.z - a.z).length() < 0.05,
            "{ahead} {a}"
        );
        // The quench's water point is over the tub.
        let water = hero_point(&app.world, h, QUENCH_AT).unwrap();
        let t = app.world.get::<Transform>(tub).unwrap().translation;
        assert!(
            DVec3::new(water.x - t.x, 0.0, water.z - t.z).length() < 0.05,
            "{water} {t}"
        );
        // Taken off: the hands stop, the quench's steam rises when the bar goes in.
        tour_work(&mut app.world, None, true);
        app.update();
        assert_eq!(param(&app, h, FORGE), 0.0);
        app.world.write_message(AnimationEvent {
            entity: h,
            name: "quenched".into(),
            bone: None,
        });
        app.update_n(3);
        let steam = app.world.query::<&Steam>().iter(&app.world).count();
        assert_eq!(steam, 1);
        app.update_n(40);
        let steam = app.world.query::<&Steam>().iter(&app.world).count();
        assert_eq!(steam, 0, "and it clears");
    }

    /// Smelting pumps the bellows facing the forge; a bench's brew grinds the mortar over the
    /// table's near edge.
    #[test]
    fn smelting_pumps_the_bellows_and_brewing_grinds_the_mortar() {
        let (mut app, h) = app();
        anvil(&mut app, 0.0);
        tour_work(&mut app.world, Some((Work::Bellows, ANVIL)), false);
        app.update_n(2);
        assert_eq!(param(&app, h, BELLOWS), 1.0);
        assert_eq!(param(&app, h, FORGE), 0.0);
        let f = crate::flow::facing(&app.world, h);
        assert!(f.dot(Vec3::NEG_X) > 0.99, "{f}");

        let table = app
            .world
            .spawn((
                Name::new("herb table"),
                FurnitureLook {
                    kind: showcase::furniture::Kind::Table,
                    size: Vec3::new(0.65, 0.85, 1.4),
                    seed: 1,
                },
                Transform::from_translation(DVec3::new(-1.0, 0.0, 0.0)),
            ))
            .id();
        let _ = table;
        tour_work(&mut app.world, Some((Work::Mortar, "herb table")), false);
        app.update_n(2);
        assert_eq!(param(&app, h, MORTAR), 1.0);
        assert_eq!(param(&app, h, BELLOWS), 0.0);
        // Facing the table across its depth, the mortar over the table near its edge.
        let f = crate::flow::facing(&app.world, h);
        assert!(f.dot(Vec3::NEG_X).abs() > 0.99, "{f}");
        let m = hero_point(&app.world, h, MORTAR_AT).unwrap();
        let edge = -1.0 + 0.325 * f64::from(-f.x.signum());
        assert!(
            (m.x - edge).abs() < 0.25 && (m.x + 1.0).abs() < 0.325,
            "{m} {edge}"
        );
        // A flask and a vial stand on the bench; poured, they are in the hands a while, then
        // back on the bench, and cleared away once the bench is left.
        let bench = app.world.resource::<Working>().bench.clone();
        assert_eq!(bench.len(), 2);
        let shown = |app: &App| app.world.get::<MeshRenderer>(bench[0]).unwrap().visible;
        assert!(shown(&app));
        tour_work(&mut app.world, None, true);
        app.update_n(((TAKEN_UP_AT + 0.3) / 0.05) as usize);
        assert!(!shown(&app), "the flask in the hand");
        app.update_n(((POUR_SECS - TAKEN_UP_AT) / 0.05) as usize + 2);
        assert!(app.world.resource::<Working>().pour_t.is_none());
        assert!(app.world.get_entity(bench[0]).is_err(), "cleared away");
    }
}
