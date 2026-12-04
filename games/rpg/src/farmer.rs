//! The farmer: Ostrow lives his day on the farm by the NPC module's schedules ([`Resident`]).
//! He sleeps in the farmhouse bed, eats on the stool by the hearth, mends tools at his bench
//! under the east window all morning, hoes the vegetable rows in the afternoon (at the hearth
//! when it rains) and leans on the house wall in the evening. Where he is follows from the
//! clock, so a save keeps only the clock and a walk under way, and a save made while he works
//! behind the farmhouse door reloads him at work.
//!
//! His body is the animation module's person ([`BodyRequest`]) with a face and clothes from
//! the character module ([`AppearanceRequest`]); the spots' actions (`sleep`, `sit`, `hammer`,
//! `hoe`, `lean`) are the animation module's chores.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::animation::BodyRequest;
use engine::world::character::{AppearanceRequest, CharacterQuality, Outfit};
use engine::world::physics::{Collider, RigidBody};
use engine::world::{Saved, SpotKind, UseSpot};
use engine_npc::days::{Activity, Block, Resident, Schedule};

use crate::stage::{FARMHOUSE, block, mat, prop, stage_id};

/// His name: quests find him by it.
pub const FARMER: &str = "Ostrow";
/// His record id: the owner of his bed, bench and rows.
pub const FARMER_ID: &str = "npc.ostrow";
const HOUSEHOLD: &str = "household.ostrow";
/// The seed of his face and build (never an entity id).
const SEED: u64 = 0x05_7a0e;

/// Where his spots are, in the farm's frame (the farmhouse's floor is 0.2 m up).
pub const BENCH_SPOT: DVec3 = DVec3::new(-5.19, 0.2, -9.0);
pub const BED_SPOT: DVec3 = DVec3::new(-10.7, 0.2, -10.6);
pub const STOOL_SPOT: DVec3 = DVec3::new(-5.6, 0.2, -10.2);
pub const ROWS_SPOT: DVec3 = DVec3::new(8.2, 0.0, 4.4);
pub const WALL_SPOT: DVec3 = DVec3::new(-6.2, 0.0, -5.63);
/// The vegetable rows: center and half size in the farm's frame.
pub const ROWS: ([f64; 2], [f64; 2]) = ([9.5, 4.5], [3.1, 2.1]);

/// Ostrow's day. Breakfast, dinner and supper by the hearth; the bench in the morning, the
/// rows in the afternoon, the house wall in the evening, bed at ten.
pub fn day() -> Schedule {
    Schedule {
        blocks: vec![
            Block::new(22.0, 6.0, Activity::Sleep).in_room(FARMHOUSE),
            Block::new(6.0, 7.0, Activity::Eat).in_room(FARMHOUSE),
            Block::new(7.0, 12.0, Activity::Work).at([SpotKind::Workbench]),
            Block::new(12.0, 13.0, Activity::Eat).in_room(FARMHOUSE),
            Block::new(13.0, 18.0, Activity::Work).at([SpotKind::Field]),
            Block::new(18.0, 19.0, Activity::Eat).in_room(FARMHOUSE),
            Block::new(19.0, 22.0, Activity::Wander),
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

    commands.spawn((
        Name::new(FARMER),
        Transform::from_translation(BENCH_SPOT),
        Resident::new(FARMER_ID, day())
            .of(HOUSEHOLD)
            .home(FARMHOUSE),
        BodyRequest::new("human").with_seed(SEED),
        AppearanceRequest {
            seed: SEED,
            sex: Some(1.0),
            age: Some([56.0, 64.0]),
            outfit: Some(Outfit {
                top: "shirt".into(),
                top_color: [0.2, 0.15, 0.09],
                bottom: "trousers".into(),
                bottom_color: [0.06, 0.05, 0.045],
                accent_on: "none".into(),
                ..Default::default()
            }),
            headgear: Some("none".into()),
            ..Default::default()
        },
        CharacterQuality::Mid,
        Saved,
        stage_id(FARMER_ID),
    ));
}

/// Six ridges of dark soil, the first four planted with cabbages, the last two freshly hoed.
fn rows(commands: &mut Commands) {
    let ([cx, cz], [hx, hz]) = ROWS;
    let soil = mat(MaterialPreset::ForestSoil, [0.55, 0.45, 0.38]);
    prop(
        commands,
        "vegetable rows soil",
        Transform::from_xyz(cx, 0.02, cz),
        Shape::Cuboid {
            size: [hx as f32 * 2.0, 0.04, hz as f32 * 2.0],
        },
        soil,
    );
    // A cabbage: a pale heart in a rosette of blue-green outer leaves.
    let heart = StandardMaterial::hex(0x87a45c).with_roughness(0.65);
    let leaves = StandardMaterial::hex(0x3e5e44).with_roughness(0.8);
    for r in 0..6 {
        let z = cz - hz + 0.45 + f64::from(r) * 0.66;
        prop(
            commands,
            "vegetable ridge",
            Transform::from_xyz(cx, 0.07, z),
            Shape::RoundedCuboid {
                size: [hx as f32 * 2.0 - 0.4, 0.14, 0.36],
                radius: 0.05,
                segments: 0,
            },
            soil,
        );
        if r >= 4 {
            continue;
        }
        let mut x = cx - hx + 0.5;
        let mut k = 0u32;
        while x < cx + hx - 0.4 {
            let jitter = ((f64::from(r * 31 + k) * 12.9898).sin() * 43_758.545).fract();
            let size = 0.1 + 0.04 * jitter as f32;
            let base = 0.14 + f64::from(size) * 0.2;
            // Five outer leaves round the heart, cupped up and out, each turned a little.
            for leaf in 0..5 {
                let a = (leaf as f32 + jitter as f32) * std::f32::consts::TAU / 5.0;
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let reach = f64::from(size) * 0.85;
                prop(
                    commands,
                    "cabbage leaf",
                    Transform::from_xyz(
                        x + f64::from(out.x) * reach,
                        base,
                        z + f64::from(out.z) * reach,
                    )
                    .with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(0.45))
                    .with_scale(Vec3::new(1.25, 0.3, 0.85)),
                    Shape::Sphere {
                        radius: size,
                        segments: 0,
                    },
                    leaves,
                );
            }
            prop(
                commands,
                "cabbage",
                Transform::from_xyz(x, base + f64::from(size) * 0.55, z)
                    .with_scale(Vec3::new(0.9, 0.8, 0.9)),
                Shape::Sphere {
                    radius: size,
                    segments: 0,
                },
                heart,
            );
            x += 0.55;
            k += 1;
        }
    }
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
