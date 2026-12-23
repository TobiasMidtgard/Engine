//! Doors that open: a plank leaf hung in a doorway [`Portal`], swung open or shut by the use key
//! (E) or by a villager walking through (the NPC module sets `Portal::open` and shuts it behind
//! it). The portal is the truth: the leaf swings to follow its `open`, and while it is shut a
//! solid board stands in the doorway. A portal with `Saved` and a [`PersistentId`] keeps its
//! state in saves (`saves` saves `Portal`). A portal laid flat (its front up) makes a trap
//! door that lifts. The story opens, shuts, locks and unlocks doors by name with
//! `game.door {name, open, locked}`. A door with an [`engine_rpg::Lock`] can be picked or opened
//! with its key while locked (`crate::thief`).
//!
//! The hero opens a shut door by hand where the animation's door clips fit (standing on the
//! side it swings away from, its hinge on their left): square to it, the latch lifted and the
//! door pushed (`open_door`), the leaf following the clip's swing ([`door_swing`]) and let go
//! to swing on by itself. A house's outside doors open inward, as cottage doors do, so they fit
//! from the street. From the other side, or for anyone else, it swings as before. A house
//! whose household is in and awake is knocked at instead (`crate::knock`).
//!
//! [`door_swing`]: engine_anim::build::humanoid::door_swing
//!
//! [`PersistentId`]: engine::world::PersistentId

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::AnimationTrigger;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::Portal;
use engine::world::physics::{Collider, RigidBody};
use engine_anim::build::humanoid as clip;
use serde_json::{Value, json};

/// A doorway's leaf: hinged on the opening's left as seen from its front (+Z), swinging
/// `swing_deg` (positive: toward the front) when open. Lives on the portal's entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Hinged {
    pub leaf: Entity,
    /// The board that closes the doorway while it is shut.
    pub blocker: Entity,
    pub swing_deg: f32,
    /// The leaf's size (width, height, thickness), m.
    pub size: Vec3,
    /// How far it has swung, 0 shut .. 1 open (follows the portal's `open`).
    pub angle: f32,
    /// Locked: E does nothing (the story unlocks it).
    pub locked: bool,
}

/// Seconds a full swing takes.
const SWING_SECS: f32 = 0.8;

/// Hangs a door in `portal` (an entity with a [`Portal`] and a `Transform`), open or shut.
/// `swing_deg` > 0 swings it out toward the portal's front.
pub fn hang(
    commands: &mut Commands,
    portal: Entity,
    at: &Transform,
    half: Vec2,
    swing_deg: f32,
    material: StandardMaterial,
    open: bool,
) {
    let size = Vec3::new(half.x * 2.0 - 0.04, half.y * 2.0 - 0.03, 0.06);
    let leaf = commands
        .spawn((
            Name::new("door leaf"),
            leaf_transform(at, size, if open { 1.0 } else { 0.0 }, swing_deg),
            MeshRenderer::new(
                Shape::RoundedCuboid {
                    size: size.to_array(),
                    radius: 0.01,
                    segments: 0,
                },
                material,
            ),
        ))
        .id();
    hinge(commands, portal, at, half, swing_deg, size, leaf, open);
}

/// Hangs a glazed casement in `portal`, as [`hang`]: a timber frame and a cross of glazing
/// bars round a pane of the windows' clear glass, so the room is lit through it and the sky
/// shows in it (an opaque leaf reads as a black slab against a bright morning).
pub fn hang_glazed(
    commands: &mut Commands,
    portal: Entity,
    at: &Transform,
    half: Vec2,
    swing_deg: f32,
    open: bool,
) {
    let size = Vec3::new(half.x * 2.0 - 0.04, half.y * 2.0 - 0.03, 0.05);
    let glass = StandardMaterial::color(0.03, 0.04, 0.04)
        .with_roughness(0.05)
        .with_alpha(0.12);
    let leaf = commands
        .spawn((
            Name::new("door leaf"),
            leaf_transform(at, size, if open { 1.0 } else { 0.0 }, swing_deg),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [size.x - 0.08, size.y - 0.08, 0.02],
                },
                glass,
            ),
        ))
        .id();
    let stile = 0.055;
    let mut bar = |name: &str, x: f32, y: f32, w: f32, h: f32, d: f32| {
        commands.spawn((
            Name::new(name.to_string()),
            Transform::from_xyz(f64::from(x), f64::from(y), 0.0),
            MeshRenderer::new(Shape::Cuboid { size: [w, h, d] }, crate::builder::timber()),
            ChildOf(leaf),
        ));
    };
    let (hx, hy) = (size.x * 0.5 - stile * 0.5, size.y * 0.5 - stile * 0.5);
    for x in [-hx, hx] {
        bar("casement stile", x, 0.0, stile, size.y, size.z);
    }
    for y in [-hy, hy] {
        bar("casement rail", 0.0, y, size.x, stile, size.z);
    }
    bar(
        "casement glazing bar",
        0.0,
        0.0,
        0.03,
        size.y - stile,
        0.035,
    );
    bar(
        "casement glazing bar",
        0.0,
        0.0,
        size.x - stile,
        0.03,
        0.035,
    );
    hinge(commands, portal, at, half, swing_deg, size, leaf, open);
}

/// Hangs a door of iron bars (a cell's) in `portal`, as [`hang`]: a rail across its middle,
/// top and foot, and uprights a hand apart, so the cell is seen through it.
pub fn hang_bars(
    commands: &mut Commands,
    portal: Entity,
    at: &Transform,
    half: Vec2,
    swing_deg: f32,
    open: bool,
) {
    let size = Vec3::new(half.x * 2.0 - 0.04, half.y * 2.0 - 0.03, 0.04);
    let iron = || {
        StandardMaterial::hex(0x2a2a2d)
            .with_metallic(0.85)
            .with_roughness(0.55)
    };
    let rail = Shape::Cuboid {
        size: [size.x, 0.05, 0.04],
    };
    let leaf = commands
        .spawn((
            Name::new("door leaf"),
            leaf_transform(at, size, if open { 1.0 } else { 0.0 }, swing_deg),
            MeshRenderer::new(rail, iron()),
        ))
        .id();
    let up = size.y * 0.5 - 0.025;
    for y in [-up, up] {
        commands.spawn((
            Name::new("door bar"),
            Transform::from_xyz(0.0, f64::from(y), 0.0),
            MeshRenderer::new(rail, iron()),
            ChildOf(leaf),
        ));
    }
    let bars = ((size.x - 0.06) / BAR_GAP).floor().max(1.0) as usize;
    for k in 0..=bars {
        let x = -size.x * 0.5 + 0.03 + (size.x - 0.06) * k as f32 / bars as f32;
        commands.spawn((
            Name::new("door bar"),
            Transform::from_xyz(f64::from(x), 0.0, 0.0),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.012,
                    height: size.y,
                    segments: 0,
                },
                iron(),
            ),
            ChildOf(leaf),
        ));
    }
    hinge(commands, portal, at, half, swing_deg, size, leaf, open);
}

/// Bars a hand apart: no one gets through, everyone sees in.
pub const BAR_GAP: f32 = 0.12;

/// The board that shuts the doorway, and the hinge on the portal.
#[allow(clippy::too_many_arguments)]
fn hinge(
    commands: &mut Commands,
    portal: Entity,
    at: &Transform,
    half: Vec2,
    swing_deg: f32,
    size: Vec3,
    leaf: Entity,
    open: bool,
) {
    let mut blocker = commands.spawn((Name::new("door board"), *at));
    if !open {
        blocker.insert((
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(half.x, half.y, 0.05)),
        ));
    }
    let blocker = blocker.id();
    commands.entity(portal).insert((
        Hinged {
            leaf,
            blocker,
            swing_deg,
            size,
            angle: if open { 1.0 } else { 0.0 },
            locked: false,
        },
        Interactable::new(if open { "Shut" } else { "Open" }).reach(2.2),
    ));
}

/// The leaf `angle` (0..1) of the way open, in the world: its hinge on the opening's left
/// edge, at the leaf's middle height.
fn leaf_transform(portal: &Transform, size: Vec3, angle: f32, swing_deg: f32) -> Transform {
    let a = (swing_deg * smooth(angle)).to_radians();
    let turn = portal.rotation * Quat::from_rotation_y(-a);
    let hinge = portal.translation
        + (portal.rotation * Vec3::new(-size.x * 0.5 - 0.02, 0.0, 0.0)).as_dvec3();
    Transform::from_translation(hinge + (turn * Vec3::new(size.x * 0.5, 0.0, 0.0)).as_dvec3())
        .with_rotation(turn)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A door being pushed open by hand (the animation's `open_door`): its leaf follows the clip
/// until it is let go and swings on by itself.
#[derive(Component, Debug, Clone, Copy)]
pub struct Pushed {
    pub t: f32,
}

/// Where someone at `at` stands to work `door` from their side of it (feet, below the opening,
/// [`clip::DOOR_AHEAD`] × `k` out from its face), the way they face, and whether the door clips
/// fit from there: the hinge on their left, the door swinging away from them.
pub fn door_spot(world: &World, door: Entity, at: DVec3, k: f32) -> Option<(DVec3, Vec3, bool)> {
    let t = world.get::<Transform>(door)?;
    let p = world.get::<Portal>(door)?;
    let h = world.get::<Hinged>(door)?;
    let n = (t.rotation * Vec3::Z)
        .with_y(0.0)
        .normalize_or(Vec3::Z)
        .as_dvec3();
    let front = (at - t.translation).dot(n) >= 0.0;
    let out = if front { n } else { -n };
    let mut feet = t.translation + out * f64::from(clip::DOOR_AHEAD * k + h.size.z * 0.5);
    feet.y = t.translation.y - f64::from(p.half_size.y);
    Some((feet, (-out).as_vec3(), front && h.swing_deg < 0.0))
}

/// The hero (or anyone with the clips) pushes `door` open by hand from where they stand: put
/// square to it, `open_door` played, the leaf on the clip. False if it is locked, open, being
/// pushed, or the clip doesn't fit from their side.
pub fn push_open(world: &mut World, door: Entity, by: Entity) -> bool {
    let Some(h) = world.get::<Hinged>(door).copied() else {
        return false;
    };
    if h.locked || h.angle > 0.02 || world.get::<Pushed>(door).is_some() {
        return false;
    }
    let hero = world.get::<crate::Hero>(by).is_some();
    let Some(at) = world.get::<Transform>(by).map(|t| t.translation) else {
        return false;
    };
    let at = if hero { at - DVec3::Y * 0.95 } else { at };
    let k = crate::takedown::scale(world, by);
    let Some((feet, face, true)) = door_spot(world, door, at, k) else {
        return false;
    };
    if hero {
        crate::flow::place_hero(world, by, feet, face);
    } else if let Some(mut t) = world.get_mut::<Transform>(by) {
        t.translation = feet;
        if let Some(q) = crate::alarm::facing_turn(face) {
            t.rotation = q;
        }
    }
    world.write_message(AnimationTrigger {
        entity: by,
        name: clip::OPEN_DOOR.into(),
    });
    world.entity_mut(door).insert(Pushed { t: 0.0 });
    true
}

/// The share of the way (0..1) [`smooth`] gives `f` at (its inverse, by halving).
fn unsmooth(f: f32) -> f32 {
    let f = f.clamp(0.0, 1.0);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        if smooth(mid) < f {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) * 0.5
}

/// Doors pushed by hand swing as the clip pushes them: the latch up and the push from
/// [`clip::PUSH_FROM`] (open from then: the doorway clear), let go at [`clip::DOOR_LET_GO`]
/// and swinging on, then left to swing the rest of the way (`Update`, after the doors swing).
pub fn push_doors(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let pushed: Vec<(Entity, Pushed)> = world
        .query::<(Entity, &Pushed)>()
        .iter(world)
        .map(|(e, p)| (e, *p))
        .collect();
    for (door, mut p) in pushed {
        p.t += dt;
        let (Some(at), Some(mut h)) = (
            world.get::<Transform>(door).copied(),
            world.get::<Hinged>(door).copied(),
        ) else {
            world.entity_mut(door).remove::<Pushed>();
            continue;
        };
        let full = h.swing_deg.abs().max(1.0);
        let deg = clip::door_swing(p.t).min(full);
        h.angle = h.angle.max(unsmooth(deg / full));
        if let Ok(mut leaf) = world.get_entity_mut(h.leaf)
            && let Some(mut t) = leaf.get_mut::<Transform>()
        {
            *t = leaf_transform(&at, h.size, h.angle, h.swing_deg);
        }
        world.entity_mut(door).insert(h);
        if p.t >= clip::PUSH_FROM
            && let Some(mut portal) = world.get_mut::<Portal>(door)
            && portal.open < 0.5
        {
            portal.open = 1.0;
            if let Ok(mut b) = world.get_entity_mut(h.blocker) {
                b.remove::<(RigidBody, Collider)>();
            }
            if let Some(mut i) = world.get_mut::<Interactable>(door) {
                i.verb = "Shut".into();
            }
        }
        if p.t >= clip::OPEN_DOOR_SECS {
            world.entity_mut(door).remove::<Pushed>();
        } else {
            world.entity_mut(door).insert(p);
        }
    }
}

/// The use key on a door opens or shuts it: the hero pushes it open by hand where the clip
/// fits, and knocks where the household is in (`crate::knock`).
pub fn use_doors(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        let (Some(p), Some(h)) = (
            world.get::<Portal>(u.target).cloned(),
            world.get::<Hinged>(u.target).copied(),
        ) else {
            continue;
        };
        if h.locked || world.get::<Pushed>(u.target).is_some() {
            continue;
        }
        let hero = world.get::<crate::Hero>(u.actor).is_some();
        if hero && world.get::<crate::knock::KnockHere>(u.target).is_some() {
            crate::knock::knock(world, u.target);
            continue;
        }
        if p.open < 0.5 && hero && push_open(world, u.target, u.actor) {
            continue;
        }
        if let Some(mut p) = world.get_mut::<Portal>(u.target) {
            p.open = if p.open > 0.5 { 0.0 } else { 1.0 };
        }
    }
}

/// Leaves swing to follow their portals; a shut door's board stands in the doorway.
#[allow(clippy::type_complexity)]
pub fn swing_doors(
    time: Res<Time>,
    mut commands: Commands,
    mut doors: Query<(
        &Portal,
        &Transform,
        &mut Hinged,
        &mut Interactable,
        Has<engine_rpg::Lock>,
        Has<Pushed>,
    )>,
    mut leaves: Query<&mut Transform, Without<Hinged>>,
) {
    let dt = time.delta_secs().max(0.0);
    for (p, at, mut h, mut use_it, has_lock, pushed) in &mut doors {
        // A locked door is shut to E, unless it has a lock to pick or a key to fit
        // (`crate::thief`).
        let usable = !h.locked || has_lock;
        if use_it.enabled != usable {
            use_it.enabled = usable;
        }
        let target = if p.open > 0.5 { 1.0 } else { 0.0 };
        // A door pushed by hand swings on its clip (`push_doors`).
        if pushed || (h.angle - target).abs() < 1e-4 {
            continue;
        }
        let was_open = h.angle > 0.5;
        let step = dt / SWING_SECS;
        h.angle = if h.angle < target {
            (h.angle + step).min(target)
        } else {
            (h.angle - step).max(target)
        };
        if let Ok(mut t) = leaves.get_mut(h.leaf) {
            *t = leaf_transform(at, h.size, h.angle, h.swing_deg);
        }
        let open = h.angle > 0.5;
        if open != was_open {
            use_it.verb = if open { "Shut" } else { "Open" }.into();
            if open {
                commands.entity(h.blocker).remove::<(RigidBody, Collider)>();
            } else {
                let half = Vec3::new(h.size.x * 0.5 + 0.02, h.size.y * 0.5 + 0.015, 0.05);
                commands
                    .entity(h.blocker)
                    .insert((RigidBody::fixed(), Collider::cuboid(half)));
            }
        }
    }
}

/// The door called `name` (any case).
fn named_door(world: &mut World, name: &str) -> Option<Entity> {
    let want = name.trim().to_lowercase();
    let mut q = world.query_filtered::<(Entity, &Name), With<Hinged>>();
    q.iter(world)
        .find(|(_, n)| n.as_str().to_lowercase() == want)
        .map(|(e, _)| e)
}

/// The door systems.
pub fn register(app: &mut App) {
    app.add_systems(Update, (use_doors, swing_doors, push_doors).chain());
    app.register_api(
        "game.door",
        "A door by name: {name, open: bool, locked: bool} -> {open, locked}. Either field may be \
         left out (then it stays); a locked door ignores the use key but the story can still \
         open it.",
        r#"{"name": "Coal store back door", "open": true}"#,
        |world, args: Value| {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or("name: the door's name")?;
            let e = named_door(world, name).ok_or_else(|| format!("no door called '{name}'"))?;
            if let Some(open) = args.get("open").and_then(Value::as_bool)
                && let Some(mut p) = world.get_mut::<Portal>(e)
            {
                p.open = if open { 1.0 } else { 0.0 };
            }
            if let Some(locked) = args.get("locked").and_then(Value::as_bool) {
                if let Some(mut h) = world.get_mut::<Hinged>(e) {
                    h.locked = locked;
                }
                // Its lock (if it has one) follows, so saves keep it and the lock screen knows.
                if let Some(mut l) = world.get_mut::<engine_rpg::Lock>(e) {
                    l.locked = locked;
                }
            }
            let open = world.get::<Portal>(e).is_some_and(|p| p.open > 0.5);
            let locked = world.get::<Hinged>(e).is_some_and(|h| h.locked);
            Ok(json!({"open": open, "locked": locked}))
        },
    );
}
