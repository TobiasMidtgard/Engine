//! The farmer: Ostrow lives his day on the farm by the NPC module's schedules ([`Resident`]).
//! He sleeps in the farmhouse bed, eats on the stool by the hearth, mends tools at his bench
//! under the east window all morning, hoes the vegetable rows in the afternoon (at the hearth
//! when it rains) and leans on the house wall in the evening. Where he is follows from the
//! clock, so a save keeps only the clock and a walk under way, and a save made while he works
//! behind the farmhouse door reloads him at work.
//!
//! He comes from his person record (`people`, `assets/records/rpg/people.json`): his body is the
//! animation module's person with a face and clothes from the character module, and his day
//! there is [`day`]. This module builds his spots, bench, stool and rows; the spots' actions (`sleep`, `sit`, `hammer`,
//! `hoe`, `lean`) are the animation module's chores.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::physics::{Collider, RigidBody};
use engine::world::{SpotKind, UseSpot};
#[cfg(test)]
use engine_npc::days::{Activity, Block, Schedule};

use crate::stage::{FARMHOUSE, block, mat, prop};

/// His name: quests and the map find him by it (his record gives it; a test keeps the two
/// the same).
pub const FARMER: &str = "Ostrow";
/// His record id: the owner of his bed, bench and rows.
pub const FARMER_ID: &str = "npc.ostrow";
const HOUSEHOLD: &str = "household.ostrow";

/// Where his spots are, in the farm's frame (the farmhouse's floor is 0.2 m up).
pub const BENCH_SPOT: DVec3 = DVec3::new(-5.19, 0.2, -9.0);
pub const BED_SPOT: DVec3 = DVec3::new(-10.7, 0.2, -10.6);
pub const STOOL_SPOT: DVec3 = DVec3::new(-5.6, 0.2, -10.2);
pub const ROWS_SPOT: DVec3 = DVec3::new(8.2, 0.0, 4.4);
pub const WALL_SPOT: DVec3 = DVec3::new(-6.2, 0.0, -5.63);
/// The vegetable rows: center and half size in the farm's frame.
pub const ROWS: ([f64; 2], [f64; 2]) = ([9.5, 4.5], [3.1, 2.1]);

/// Ostrow's day, as his person record writes it (a test keeps the two the same). Breakfast, dinner and supper by the hearth; the bench in the morning, the
/// rows in the afternoon, the house wall in the evening, bed at half past nine.
#[cfg(test)]
pub fn day() -> Schedule {
    Schedule {
        blocks: vec![
            // Up before light: breakfast at five (the Valley hand comes in from the fold to
            // it on the first morning, and hears the farm is sold).
            Block::new(21.5, 5.0, Activity::Sleep).in_room(FARMHOUSE),
            Block::new(5.0, 6.5, Activity::Eat).in_room(FARMHOUSE),
            Block::new(6.5, 12.0, Activity::Work).at([SpotKind::Workbench]),
            Block::new(12.0, 13.0, Activity::Eat).in_room(FARMHOUSE),
            Block::new(13.0, 18.0, Activity::Work).at([SpotKind::Field]),
            Block::new(18.0, 19.0, Activity::Eat).in_room(FARMHOUSE),
            Block::new(19.0, 21.5, Activity::Wander),
        ],
        week: 7,
    }
}

fn spot(commands: &mut Commands, name: &str, at: DVec3, facing: Vec3, s: UseSpot) {
    commands.spawn((
        Name::new(name.to_string()),
        Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y((-facing.x).atan2(-facing.z))),
        s,
    ));
}

fn use_spot(kind: SpotKind, owner: &str, action: &str, room: &str) -> UseSpot {
    UseSpot {
        kind,
        owner: owner.into(),
        action: action.into(),
        room: room.into(),
        ..Default::default()
    }
}

/// The farmer, his spots, his bench and stool, and the vegetable rows (the farm's frame).
pub fn build(commands: &mut Commands) {
    let wood = mat(MaterialPreset::WoodPlanks, [0.5, 0.38, 0.28]);
    // The bench under the east window, a mallet and a hoe blade on it.
    block(
        commands,
        "farmhouse workbench",
        DVec3::new(-4.55, 0.6, -9.0),
        [0.55, 0.8, 1.2],
        0.0,
        wood,
    );
    prop(
        commands,
        "bench mallet",
        Transform::from_xyz(-4.62, 1.04, -9.35).with_rotation(Quat::from_rotation_y(0.4)),
        Shape::Cylinder {
            radius: 0.035,
            height: 0.3,
            segments: 0,
        },
        mat(MaterialPreset::Bark, [0.7, 0.6, 0.5]),
    );
    prop(
        commands,
        "bench hoe blade",
        Transform::from_xyz(-4.6, 1.01, -8.8).with_rotation(Quat::from_rotation_y(-0.3)),
        Shape::RoundedCuboid {
            size: [0.2, 0.02, 0.16],
            radius: 0.006,
            segments: 0,
        },
        StandardMaterial::hex(0x4a4f55)
            .with_roughness(0.45)
            .with_metallic(0.9),
    );
    // The stool by the hearth: drawn, not in the way (he sits on it).
    prop(
        commands,
        "hearth stool",
        Transform::from_xyz(STOOL_SPOT.x, 0.2 + 0.225, STOOL_SPOT.z + 0.38),
        Shape::RoundedCuboid {
            size: [0.38, 0.45, 0.38],
            radius: 0.03,
            segments: 0,
        },
        wood,
    );
    rows(commands);

    spot(
        commands,
        "Ostrow's bed",
        BED_SPOT,
        Vec3::Z,
        use_spot(SpotKind::Bed, FARMER_ID, "sleep", FARMHOUSE).during(21.5, 7.0),
    );
    spot(
        commands,
        "hearth stool spot",
        STOOL_SPOT,
        Vec3::NEG_Z,
        use_spot(SpotKind::Chair, HOUSEHOLD, "sit", FARMHOUSE),
    );
    spot(
        commands,
        "Ostrow's bench",
        BENCH_SPOT,
        Vec3::X,
        use_spot(SpotKind::Workbench, FARMER_ID, "hammer", FARMHOUSE).during(6.0, 20.0),
    );
    spot(
        commands,
        "Ostrow's rows",
        ROWS_SPOT,
        Vec3::NEG_X,
        use_spot(SpotKind::Field, FARMER_ID, "hoe", "").during(6.0, 20.0),
    );
    spot(
        commands,
        "house wall",
        WALL_SPOT,
        Vec3::Z,
        use_spot(SpotKind::Lean, FARMER_ID, "lean", ""),
    );
    // Ostrow himself comes from his person record (`people`).
}

/// Six ridges of dark soil, the first four planted with cabbages, the last two freshly hoed.
fn rows(commands: &mut Commands) {
    let ([cx, cz], [hx, hz]) = ROWS;
    // Six ridges of dug earth along the rows, the four nearest the house in cabbages and
    // the last two freshly hoed (the plot's earth and crops as meshes in the village's
    // soil and plants materials).
    let (earth, plants) =
        showcase::garden::vegetable_rows(Vec2::new(hx as f32, hz as f32), 6, 4, 0xfa23);
    commands.spawn((
        Name::new("vegetable rows"),
        Transform::from_xyz(cx, 0.0, cz),
        showcase::cottage::Planting { earth, plants },
    ));
    // A low wattle edge on the near side keeps the hens out.
    commands.spawn((
        Name::new("vegetable rows edge"),
        Transform::from_xyz(cx, 0.15, cz + hz),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [hx as f32 * 2.0, 0.3, 0.05],
            },
            mat(MaterialPreset::Bark, [0.6, 0.52, 0.42]),
        ),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(hx as f32, 0.15, 0.025)),
    ));
}
