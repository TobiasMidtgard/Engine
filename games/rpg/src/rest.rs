//! Where the player may rest, and nights that go wrong (engine-design/rpg-gap-plan/
//! calendar-rpg.md): the game tells the rules ([`RestHere`]) whether a rest is allowed here now
//! (no enemy after you within 40 m, not in the air or swimming) and whether a rough sleep here
//! is out in the wild (no roof, no signpost's settlement within 150 m, and what the nearest
//! road holds); a rough sleep the rules cut short brings what woke you ([`woken`]). Poaching:
//! the preserves' rings ([`PRESERVES`]) in the farm's frame.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::{LocomotionMode, LocomotionState};
use engine_npc::NpcBrain;
use engine_rpg::RpgEvent;
use engine_rpg::survival::RestHere;

use crate::flow::hero;

/// An enemy after you within this forbids a rest (m).
pub const ENEMY_M: f64 = 40.0;
/// A signpost's settlement reaches this far (m): a rough sleep within it is safe.
pub const SETTLED_M: f64 = 150.0;

/// The preserves' rings: record id, centre in the farm's frame (m), radius (m). The Reeve's
/// Chase is the open woods and meadow east of the farm gate (STAND-IN).
pub const PRESERVES: [(&str, [f64; 3], f64); 1] = [("reeves_chase", [40.0, 0.0, 40.0], 40.0)];

/// Why no rest is allowed while anyone's fight is with the hero (and what holds the big
/// cards back, titles.rs and beyond.rs).
pub const ENEMIES_NEAR: &str = "you can't rest with enemies near";

/// Whether a fight is on round the hero (as of the last look, a quarter second ago).
pub fn fight_on(world: &World) -> bool {
    world
        .get_resource::<RestHere>()
        .is_some_and(|r| r.blocked.as_deref() == Some(ENEMIES_NEAR))
}

/// The preserve whose ring holds `p` (world), if any.
pub fn preserve_at(world: &World, p: DVec3) -> Option<&'static str> {
    let site = world.get_resource::<crate::stage::Site>()?;
    PRESERVES
        .iter()
        .find(|(_, c, r)| {
            let c = site.at(DVec3::from_array(*c));
            DVec2::new(p.x - c.x, p.z - c.z).length() <= *r
        })
        .map(|(id, _, _)| *id)
}

/// Writes [`RestHere`] for the hero (`Update`, every 15 frames).
pub fn watch_rest(world: &mut World, mut every: Local<u32>) {
    *every += 1;
    if !(*every).is_multiple_of(15) {
        return;
    }
    let Some(h) = hero(world) else { return };
    let Some(at) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let near = |p: DVec3| p.distance(at) < ENEMY_M;
    // Anyone whose fight is with you, or a pack hunting you.
    let fighting = {
        let mut q = world.query::<(&GlobalTransform, &NpcBrain, Option<&engine_npc::NpcVitals>)>();
        q.iter(world).any(|(t, b, v)| {
            b.target == Some(h) && near(t.translation()) && v.is_none_or(|v| v.health > 0.0)
        })
    };
    let hunted = {
        let mut q = world.query::<(
            &GlobalTransform,
            &engine_npc::stalk::Stalker,
            Option<&engine_npc::NpcVitals>,
        )>();
        q.iter(world).any(|(t, s, v)| {
            s.prey == h && near(t.translation()) && v.is_none_or(|v| v.health > 0.0)
        })
    };
    let mode = world
        .get::<LocomotionState>(h)
        .map_or(LocomotionMode::Idle, |l| l.mode);
    let blocked = if fighting || hunted {
        Some(ENEMIES_NEAR.to_string())
    } else if matches!(mode, LocomotionMode::Air) {
        Some("you can't rest in the air".to_string())
    } else if matches!(mode, LocomotionMode::Swim) {
        Some("you can't rest in the water".to_string())
    } else {
        None
    };
    let indoors = world
        .get_resource::<engine::world::interior::Indoors>()
        .is_some_and(|i| !i.focus_room.is_empty());
    // The nearest signpost: within its settlement you are safe; past it, its road's danger.
    let nearest = {
        let mut q = world.query::<(&GlobalTransform, &engine_rpg::travel::Waystation)>();
        q.iter(world)
            .map(|(t, w)| (t.translation().distance(at), w.clone()))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let (wild, danger, waits) = match nearest {
        Some((d, w)) => (!indoors && d > SETTLED_M, w.danger, w.waits),
        None => (!indoors, 0.0, Vec::new()),
    };
    world.insert_resource(RestHere {
        blocked,
        wild,
        danger,
        waits,
    });
}

/// What woke a rough sleeper comes on, a little way off (`Update`).
pub fn woken(world: &mut World, mut cursor: Local<MessageCursor<RpgEvent>>) {
    let evs: Vec<RpgEvent> = match world.get_resource::<Messages<RpgEvent>>() {
        Some(m) => cursor.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for ev in evs {
        let RpgEvent::Woken { who, by, .. } = ev else {
            continue;
        };
        if who != h {
            continue;
        }
        let Some(t) = world.get::<Transform>(h).copied() else {
            continue;
        };
        let facing = (t.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        let at = t.translation + facing.as_dvec3() * 14.0;
        crate::travel::loose(
            world,
            h,
            &crate::travel::Foes {
                kind: by,
                at,
                facing: -facing,
            },
        );
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Update, (watch_rest, woken));
}
