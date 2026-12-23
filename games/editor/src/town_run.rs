//! Vantress to run, not only to look at.
//!
//! The kit's catwalks, masts and lines are marked for the movement system by `kit_moves`
//! (the movement module's glue, added in `main`). What still stood between the city and a
//! runner were the generated models (houses, landmarks, boats, goods): pictures without
//! bodies, so a character fell through a roof.
//!
//! [`sync`] gives every model out of the Vantress folder a collider fitted to its shape
//! ([`wrap`]), every frame, for whatever is in the world and however it got there (the city's
//! script, a ward stamped with one click, a model placed by hand, a scene put back after
//! Play): houses and landmarks in convex pieces (V-HACD, so a gable is a gable and a gallery
//! can be stood on), goods and boats one hull, a cypress its trunk, a lamp post its post (with
//! its top marked as somewhere to land), hanging things nothing.
//! Shapes are fitted once per file ([`crate::collision::Fitted`]) and shared. A collider made
//! here is never saved (a scene keeps the model) and is made again where it is missing.
//! `VANTRESS_SOLID=off` leaves the models as they were.
//!
//! And the Build tool's "Run from here" ([`run_from_view`]): Play, with the movement system's
//! pilot set down before the view.

use std::collections::HashSet;

use crate::models::Model;
use engine::prelude::*;
use engine::world::physics::{Collider, ColliderShape, RigidBody};

/// Where the generated models of the cities live, under the asset root (Vantress's, and
/// every city's after it: a roof in Arena City or the Second City is stood on as well).
const HOME: &str = "fetched/city/";

/// On a model's root: it has been looked at (its collider, if it gets one, is a child).
#[derive(Component, Debug, Clone, Copy)]
pub struct Solid;

/// A collider made here. Never saved.
#[derive(Component, Debug, Clone, Copy)]
pub struct RunPart;

/// The model files a shape has been fitted for (a first fit takes a moment: one a frame).
#[derive(Resource, Default)]
struct Fitted(HashSet<String>);

/// How a model is wrapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    /// Convex pieces: hollows, galleries and gables keep their shape.
    Pieces,
    /// One convex hull.
    Hull,
    /// A tree: only its trunk is in the way.
    Trunk,
    /// A lamp post: its post, to its top.
    Post,
    /// Nothing: cloth, hides on frames, fish.
    Nothing,
}

/// How the Vantress model `name` (its file's stem) is wrapped.
pub fn wrap(name: &str) -> Wrap {
    match name {
        "cypress" | "plane_tree" | "cypress_planter" => Wrap::Trunk,
        "gas_lamp" | "lamp_standard" => Wrap::Post,
        "tannery_frame" | "carp_sign" | "bell" | "eels" | "fish" | "greens" | "lotus_roots" => {
            Wrap::Nothing
        }
        "basket" | "cask" | "casks" | "crate_empty" | "lotus_crate" | "planter_box"
        | "garden_planter" | "rice_sack" | "rice_sack_open" | "rain_jar" | "fish_baskets"
        | "cargo_boat" | "skiff" | "statue" | "laurel_statue" | "handcart" | "tan_vat"
        | "carriage" => Wrap::Hull,
        _ => Wrap::Pieces,
    }
}

/// Whether models are made solid (`VANTRESS_SOLID=off`: not).
fn solid() -> bool {
    std::env::var("VANTRESS_SOLID").map_or(true, |v| v != "off")
}

/// The stem of a model's key: "fetched/city/vantress/parts/tavern.glb" is "tavern".
fn stem(key: &str) -> &str {
    let file = key.rsplit('/').next().unwrap_or(key);
    file.split('.').next().unwrap_or(file)
}

/// The lowest and highest corner of a shape's points.
fn corners(shape: &ColliderShape) -> Option<(Vec3, Vec3)> {
    match shape {
        ColliderShape::ConvexHull { points } if !points.is_empty() => {
            let low = points.iter().copied().reduce(Vec3::min)?;
            let high = points.iter().copied().reduce(Vec3::max)?;
            Some((low, high))
        }
        ColliderShape::Compound(parts) => parts
            .iter()
            .filter_map(|(at, _, s)| corners(s).map(|(l, h)| (l + *at, h + *at)))
            .reduce(|(l, h), (l2, h2)| (l.min(l2), h.max(h2))),
        _ => None,
    }
}

/// The shape model `key` under `root` is wrapped in, in the root's space.
fn shape(world: &mut World, root: Entity, key: &str) -> Option<ColliderShape> {
    let hull = |world: &mut World| crate::collision::fit(world, root, key, "convex");
    match wrap(stem(key)) {
        Wrap::Nothing => None,
        Wrap::Hull => hull(world),
        Wrap::Pieces => {
            crate::collision::fit(world, root, key, "convex parts").or_else(|| hull(world))
        }
        Wrap::Post => {
            let (low, high) = corners(&hull(world)?)?;
            let size = high - low;
            let mid = (low + high) * 0.5;
            Some(ColliderShape::Compound(vec![(
                mid,
                Quat::IDENTITY,
                ColliderShape::Cylinder {
                    radius: (size.x.min(size.z) * 0.12).max(0.06),
                    half_height: size.y * 0.5,
                },
            )]))
        }
        Wrap::Trunk => {
            // A swamp cypress: a flared foot, a straight bole, and a crown to run through.
            let (low, high) = corners(&hull(world)?)?;
            let size = high - low;
            let mid = (low + high) * 0.5;
            let bole = size.y * 0.3;
            Some(ColliderShape::Compound(vec![(
                Vec3::new(mid.x, low.y + bole, mid.z),
                Quat::IDENTITY,
                ColliderShape::Cylinder {
                    radius: size.x.min(size.z) * 0.075,
                    half_height: bole,
                },
            )]))
        }
    }
}

/// Give every city model that has none its collider. A file seen for the first time is
/// fitted (V-HACD takes a moment), so only one such a frame unless `all` at once is asked for.
fn solid_models(world: &mut World, all: bool) {
    let mut q = world.query_filtered::<(Entity, &Model), Without<Solid>>();
    let todo: Vec<(Entity, String)> = q
        .iter(world)
        .filter(|(_, m)| m.path.starts_with(HOME))
        .map(|(e, m)| (e, m.path.clone()))
        .collect();
    if todo.is_empty() {
        return;
    }
    world.init_resource::<Fitted>();
    let mut fresh = false;
    for (e, key) in todo {
        if !world.resource::<Fitted>().0.contains(&key) {
            if fresh && !all {
                continue;
            }
            fresh = true;
            world.resource_mut::<Fitted>().0.insert(key.clone());
        }
        if let Some(shape) = shape(world, e, &key) {
            // A lamp post's top is somewhere to land and stand (as the kit's lamps are).
            if wrap(stem(&key)) == Wrap::Post
                && let ColliderShape::Compound(parts) = &shape
                && let Some((mid, _, ColliderShape::Cylinder { half_height, .. })) = parts.first()
            {
                use engine_movement::markup::{self, Feature, Way};
                let top = *mid + Vec3::Y * *half_height;
                let mut queue = engine::core::ecs::world::CommandQueue::default();
                markup::mark(
                    &mut Commands::new(&mut queue, world),
                    e,
                    [Feature::point(Way::Perch, top, 0.3)],
                );
                queue.apply(world);
            }
            world.spawn((
                RunPart,
                Transform::IDENTITY,
                RigidBody::fixed(),
                Collider {
                    shape,
                    ..Default::default()
                },
                ChildOf(e),
            ));
        }
        world.entity_mut(e).insert(Solid);
    }
}

/// A runner asked for from the Build tool: set down when this many frames of Play have
/// passed (the physics takes the city's bodies in on its first steps).
#[derive(Resource, Debug, Clone, Copy)]
struct Pending(u32);

/// Every frame: bodies for the models, and the runner's coming and going (`playing`: the
/// editor is in Play).
pub fn sync(world: &mut World, playing: bool) {
    if solid() {
        solid_models(world, false);
    }
    one_rope(world);
    if !playing {
        // Stop took the runner away with everything else Play made: give the mouse back.
        world.remove_resource::<Pending>();
        let play = world.get_resource::<engine_movement::Play>().copied();
        if play.is_some_and(|p| p.pilot.is_some() || p.camera.is_some()) {
            engine_movement::play::stop(world);
        }
        return;
    }
    if let Some(Pending(frames)) = world.get_resource::<Pending>().copied() {
        if frames > 0 {
            world.insert_resource(Pending(frames - 1));
        } else {
            world.remove_resource::<Pending>();
            put_runner(world, None, Vec3::ZERO, true);
        }
    }
}

/// The movement system draws the line somebody is on, pressed down under their weight. The
/// kit's own rope or cable, which hangs there as if nobody were, is out of sight as long.
fn one_rope(world: &mut World) {
    let on: Vec<Entity> = world
        .query::<&engine_movement::mover::Mover>()
        .iter(world)
        .flat_map(|m| {
            [
                m.line.map(|l| l.element),
                m.bar.map(|b| b.element),
                m.zip.and_then(|z| z.line),
            ]
        })
        .flatten()
        .collect();
    let pieces: Vec<Entity> = on
        .into_iter()
        .filter_map(|e| world.get::<ChildOf>(e).map(ChildOf::parent))
        .collect();
    let mut strands =
        world.query_filtered::<(&ChildOf, &mut MeshRenderer), With<engine_kit::KitStrand>>();
    for (of, mut renderer) in strands.iter_mut(world) {
        let shown = !pieces.contains(&of.parent());
        if renderer.visible != shown {
            renderer.visible = shown;
        }
    }
}

/// The Build tool's "Run from here": Play, with a runner set down on whatever is under a
/// point six meters before the view (a deck, a roof, a catwalk), its camera over its shoulder.
/// Stop puts the scene back and takes the runner away.
pub fn run_from_view(world: &mut World, editor: &mut crate::editor::Editor) {
    sync_now(world);
    crate::editor::play(world, editor);
    world.insert_resource(Pending(4));
}

/// [`sync`] without waiting a frame for each new model file (a script that goes on to play).
/// Says how many models there are to stand on.
pub fn sync_now(world: &mut World) {
    if solid() {
        solid_models(world, true);
    }
    let bodies = world.query::<(&RunPart, &Collider)>().iter(world).count();
    engine::core::log::info!("town run: {bodies} models solid");
}

/// Put the movement system's pilot on its feet at `feet`, or with `None` on what is under a
/// point six meters before the view (Play must be on). With `along` it
/// walks that way by itself, for a picture; with zero it stands and waits for the player's
/// hands. `own_view` keeps the pilot's camera (behind its shoulder); without, the view stays
/// the editor's.
pub fn put_runner(
    world: &mut World,
    feet: Option<DVec3>,
    along: Vec3,
    own_view: bool,
) -> Option<Entity> {
    let pilot = match engine_movement::play::start(world, feet) {
        Ok(p) => p,
        Err(e) => {
            engine::core::log::warn!("town run: no runner: {e}");
            return None;
        }
    };
    if !own_view {
        // A picture from the editor's view: no camera of its own, no cross hair, no hands
        // on it.
        let camera = world.resource::<engine_movement::Play>().camera;
        if let Some(camera) = camera.filter(|&c| world.get_entity(c).is_ok()) {
            world.despawn(camera);
        }
        world.resource_mut::<engine_movement::Play>().camera = None;
        world
            .entity_mut(pilot)
            .remove::<engine_movement::PlayerControlled>()
            .insert(engine::world::MoveIntent::default());
    }
    if let Some(way) = along.try_normalize() {
        let flat = Vec3::new(way.x, 0.0, way.z)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let mut e = world.entity_mut(pilot);
        e.remove::<engine_movement::PlayerControlled>();
        e.insert(engine::world::MoveIntent {
            direction: flat * along.length().min(1.0),
            look: Some(flat),
            jump: way.y > 0.5,
            ..Default::default()
        });
        if let Some(mut t) = e.get_mut::<Transform>()
            && let Some(r) = engine::core::transform::look_rotation(flat, Vec3::Y)
        {
            t.rotation = r;
        }
    }
    Some(pilot)
}

/// Lets go of the jump `put_runner` was told to start with (a way that leans up): held on, it
/// would be a second jump at the first chance.
pub fn release_jump(world: &mut World) {
    let pilot = world
        .get_resource::<engine_movement::Play>()
        .and_then(|p| p.pilot);
    if let Some(pilot) = pilot
        && let Some(mut intent) = world.get_mut::<engine::world::MoveIntent>(pilot)
    {
        intent.jump = false;
    }
}

/// Where the runner is and what it is doing, into the log (a script's pictures say less).
pub fn tell_runner(world: &mut World) {
    let Some(pilot) = world
        .get_resource::<engine_movement::Play>()
        .and_then(|p| p.pilot)
    else {
        return;
    };
    let at = world.get::<Transform>(pilot).map(|t| t.translation);
    let state = world.get::<engine::world::LocomotionState>(pilot).copied();
    // On a ladder: how far up it, how fast, and where its line runs.
    let mover = world.get::<engine_movement::mover::Mover>(pilot);
    let ladder = mover.and_then(|m| m.ladder).map(|l| {
        let line = l.entity.and_then(|e| {
            let c = world.get::<engine::world::Climbable>(e)?;
            let t = world.get::<Transform>(e)?;
            let to = |p: Vec3| t.translation + (t.rotation * p).as_dvec3();
            Some(
                [to(c.bottom), to(c.top), to(c.exit)].map(|p| [p.x as f32, p.y as f32, p.z as f32]),
            )
        });
        (l.climbed, l.speed, l.secs, line)
    });
    let hangs = mover.is_some_and(|m| m.hang.is_some());
    let on_line = mover.is_some_and(|m| m.line.is_some());
    let zip = mover.is_some_and(|m| m.zip.is_some());
    engine::core::log::info!(
        "town run: runner at {:?}, {:?}, ladder {:?}, hangs {hangs}, on a line {on_line}, rides a zip line {zip}",
        at.map(|p| [p.x as f32, p.y as f32, p.z as f32]),
        state.map(|s| (s.mode, s.grounded, s.velocity)),
        ladder
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_models_stem_says_how_it_is_wrapped() {
        assert_eq!(stem("fetched/city/vantress/parts/tavern.glb"), "tavern");
        assert_eq!(stem("fetched/city/vantress/parts1k/cypress.glb"), "cypress");
        assert_eq!(wrap("tavern"), Wrap::Pieces);
        assert_eq!(wrap("cypress"), Wrap::Trunk);
        assert_eq!(wrap("cask"), Wrap::Hull);
        assert_eq!(wrap("tannery_frame"), Wrap::Nothing);
    }

    /// The rope somebody rides is drawn once; every other hangs as it did, and so does this
    /// one when it is let go of.
    #[test]
    fn a_line_someone_is_on_is_not_drawn_twice() {
        use engine_movement::mover::{Mover, Zip, ZipLanding};
        let mut world = World::new();
        let [ridden, free] = [0, 1].map(|_| {
            let piece = world.spawn(Transform::IDENTITY).id();
            let rope = world
                .spawn((
                    engine_kit::KitStrand,
                    MeshRenderer::new(MeshRef::Asset(String::new()), MaterialRef::default()),
                    ChildOf(piece),
                ))
                .id();
            let line = world.spawn((Transform::IDENTITY, ChildOf(piece))).id();
            (rope, line)
        });
        let rider = world.spawn(Mover::default()).id();
        world.get_mut::<Mover>(rider).unwrap().zip = Some(Zip {
            line: Some(ridden.1),
            s: 0.5,
            dir: 1.0,
            speed: 8.0,
            heading: Vec3::X,
            secs: 1.0,
            landing: ZipLanding::default(),
            dragged: 0.0,
        });
        let shown = |world: &World| {
            [ridden.0, free.0].map(|e| world.get::<MeshRenderer>(e).unwrap().visible)
        };
        one_rope(&mut world);
        assert_eq!(shown(&world), [false, true]);
        world.get_mut::<Mover>(rider).unwrap().zip = None;
        one_rope(&mut world);
        assert_eq!(shown(&world), [true, true]);
    }
}
