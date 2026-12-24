//! The farm: a fenced yard, a farmhouse you walk into (a [`Room`] with a door [`Portal`], so it
//! is an interior without a load), a shed, a well, things to pick up and containers whose
//! contents are rolled from the leveled lists the first time they are opened.
//!
//! It stands in the Valley (the showcase's world, loaded as a library) on the flat pad east of
//! the village where the showcase's cloth yard is when its demos run, or alone on open grass
//! ringed by trees (`--yard`: quick to start, for tests). It is built round its own origin and
//! moved to the [`Site`].
//!
//! Everything the player can change here has a [`PersistentId`] from its name, the same on
//! every run, so a save finds it again (`saves`).

use crate::builder::FurnitureLook;
use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::interior::{Portal, PortalKind, Room, RoomBox};
use engine::world::physics::{Collider, RigidBody};
use engine::world::{PersistentId, Saved};
use engine_rpg::{ItemContainer, WorldItem};
use showcase::cottage::{self, Cottage, CottageLook, Face, FixedOpening, HouseSpec};
use showcase::furniture::Kind;

/// Where the farm stands.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Site {
    /// The yard's center on the ground, in the world.
    pub origin: DVec3,
    /// In the Valley (the Valley gives the ground, the grass and the trees).
    pub valley: bool,
}

impl Site {
    /// On the Valley's pad east of the village (its cloth yard's, flat at 0 m).
    pub const VALLEY: Site = Site {
        origin: DVec3::new(125.0, 0.0, -35.0),
        valley: true,
    };
    /// Alone on open grass at the world's origin.
    pub const ALONE: Site = Site {
        origin: DVec3::ZERO,
        valley: false,
    };

    /// A point of the farm (its own frame) in the world.
    pub fn at(&self, local: DVec3) -> DVec3 {
        self.origin + local
    }

    /// A point of the world in the farm's frame.
    pub fn local(&self, world: DVec3) -> DVec3 {
        world - self.origin
    }
}

impl Default for Site {
    fn default() -> Self {
        Self::ALONE
    }
}

/// The ground the farm builds over, as rectangles in its own frame (center x z, half size x z,
/// yaw as `Quat::from_rotation_y`): the farmhouse, the shed, the well, the two paths and the
/// vegetable rows, the sheepfold, the tavern, Halfbell, the Burnt Mill, the old paddock's
/// plot, the Barrows of Ruthven and the caves' knolls. No grass grows through them in the
/// Valley.
pub const BUILT_OVER: [([f64; 2], [f64; 2], f64); 15] = [
    ([-8.0, -9.0], [4.5, 3.5], 0.0),
    ([9.0, -8.0], [3.2, 2.7], 0.0),
    ([4.0, 0.5], [1.2, 1.2], 0.0),
    ([0.0, 8.5], [1.1, 5.7], 0.0),
    ([-4.6, 2.4], [1.1, 5.4], -0.62),
    (crate::farmer::ROWS.0, crate::farmer::ROWS.1, 0.0),
    (
        [crate::sheepfold::FOLD.x, crate::sheepfold::FOLD.z],
        crate::sheepfold::FOLD_HALF,
        0.0,
    ),
    (
        [crate::tavern::TAVERN.x, crate::tavern::TAVERN.z],
        crate::tavern::TAVERN_HALF,
        0.0,
    ),
    (
        [crate::halfbell::HALFBELL.x, crate::halfbell::HALFBELL.z],
        crate::halfbell::HALFBELL_HALF,
        0.0,
    ),
    // The mill turns with its stream, -7.7 degrees.
    (
        [crate::mill::MILL.x, crate::mill::MILL.z],
        crate::mill::MILL_HALF,
        -0.13439,
    ),
    // The plot behind the farmhouse, where the player can build (`homes`).
    (
        [crate::homes::PLOT.x, crate::homes::PLOT.z],
        crate::homes::PLOT_HALF,
        0.0,
    ),
    // The long barrow and its forecourt (`barrow`).
    (
        [crate::barrow::BARROW.x, crate::barrow::BARROW.z],
        crate::barrow::BARROW_HALF,
        0.0,
    ),
    // The caves' knolls (`cave`).
    cave_over(0),
    cave_over(1),
    // The West End's chapel and its porch (`chapel`).
    crate::chapel::FOOTPRINT,
];

const fn cave_over(i: usize) -> ([f64; 2], [f64; 2], f64) {
    let s = crate::cave::CAVES[i];
    (
        [s.at.x, s.at.z],
        s.half,
        s.yaw_deg * (std::f64::consts::PI / 180.0),
    )
}

/// Everything the game builds over (the farm's [`BUILT_OVER`] and the West End's), as the
/// Valley's ground takes it: middle (x, z), half size (x, z), yaw (radians), farm frame.
pub fn built_over() -> Vec<([f64; 2], [f64; 2], f64)> {
    BUILT_OVER
        .iter()
        .copied()
        .chain(
            crate::village::built_over()
                .into_iter()
                .map(|o| (o.center, o.half, o.yaw)),
        )
        .collect()
}

/// What each of [`BUILT_OVER`] is, in order: an id, a name for maps, and its kind.
pub const BUILT_NAMES: [(&str, &str, &str); 15] = [
    ("farmhouse", "Farmhouse", "building"),
    ("shed", "Shed", "building"),
    ("well", "Well", "well"),
    ("farm_track", "Track to the gate", "path"),
    ("farm_path", "Path to the shed", "path"),
    ("vegetable_rows", "Vegetable rows", "field"),
    ("sheepfold", "Sheepfold", "yard"),
    ("tavern", "Tavern", "building"),
    ("halfbell", "Halfbell", "compound"),
    ("burnt_mill", "The Burnt Mill", "compound"),
    ("old_paddock", "The old paddock", "plot"),
    ("barrows_of_ruthven", "The Barrows of Ruthven", "mound"),
    ("hollowfang_den", "Hollowfang Den", "cave"),
    ("smugglers_cut", "The Smugglers' Cut", "cave"),
    ("westend_chapel", "West End chapel", "building"),
];

/// The footprints of what the game builds, in the world at `site`, for maps (the editor's
/// Places map reads `assets/rpg/footprints.json`, written by `rpg --footprints <file>`).
/// `center` and `half` are x and z in meters; `yaw_deg` turns about +Y as
/// `Quat::from_rotation_y` does (local +X points along world (cos, -sin) in x and z).
pub fn footprints(site: &Site) -> serde_json::Value {
    let farm = BUILT_OVER
        .iter()
        .zip(BUILT_NAMES)
        .map(|(&(c, h, yaw), (id, name, kind))| {
            (id.to_string(), name.to_string(), kind, c, h, yaw)
        });
    let village = crate::village::built_over()
        .into_iter()
        .map(|o| (o.id, o.name, o.kind, o.center, o.half, o.yaw));
    let list: Vec<serde_json::Value> = farm
        .chain(village)
        .map(|(id, name, kind, c, h, yaw)| {
            let w = site.at(DVec3::new(c[0], 0.0, c[1]));
            let r = |v: f64| (v * 1000.0).round() / 1000.0;
            serde_json::json!({
                "id": id,
                "name": name,
                "kind": kind,
                "center": [r(w.x), r(w.z)],
                "half": [r(h[0]), r(h[1])],
                "yaw_deg": r(yaw.to_degrees()),
            })
        })
        .collect();
    serde_json::json!({
        "about": "What the RPG builds in the Valley (rpg --footprints): world x z, meters; yaw_deg about +Y as Quat::from_rotation_y.",
        "buildings": list,
    })
}

/// Where a new character stands (feet, the farm's frame).
pub const SPAWN: DVec3 = DVec3::new(1.5, 0.0, 7.0);
/// The farmhouse's room name (scripts, quests and saves use it).
pub const FARMHOUSE: &str = "yard.farmhouse";
/// The place name the saves and the HUD show.
pub const PLACE: &str = "Ostrow farm";

/// A stable id for something placed by name.
pub fn stage_id(name: &str) -> PersistentId {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in "yard:".bytes().chain(name.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    PersistentId(h)
}

pub(crate) fn mat(preset: MaterialPreset, tint: [f32; 3]) -> StandardMaterial {
    StandardMaterial::preset(preset)
        .with_triplanar_world()
        .with_tint(tint[0], tint[1], tint[2])
}

fn wood() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.72, 0.56, 0.42])
}

fn dark_wood() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.42, 0.32, 0.25])
}

fn plaster() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.96, 0.92, 0.84])
}

fn stone() -> StandardMaterial {
    mat(MaterialPreset::Cobblestone, [0.85, 0.82, 0.78])
}

/// A box that stands in the way: drawn, and solid to the player.
pub(crate) fn block(
    commands: &mut Commands,
    name: &str,
    center: DVec3,
    size: [f32; 3],
    yaw_deg: f32,
    material: StandardMaterial,
) -> Entity {
    let r = (size[0].min(size[1]).min(size[2]) * 0.12).min(0.03);
    commands
        .spawn((
            Name::new(name.to_string()),
            Transform::from_translation(center)
                .with_rotation(Quat::from_rotation_y(yaw_deg.to_radians())),
            MeshRenderer::new(
                Shape::RoundedCuboid {
                    size,
                    radius: r,
                    segments: 0,
                },
                material,
            ),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::from(size) * 0.5),
        ))
        .id()
}

/// Where the farmhouse's flour lies spilt (the middle of the spill), on its floor.
pub const FARM_FLOUR: DVec3 = DVec3::new(-8.0 - 2.7, 0.2, -9.0 + 1.05);

/// A split sack slumped at `sack` (on the floor) and its flour spilt round `spill`: a few
/// soft white drifts, the middle one a [`crate::traces::FlourSpill`].
pub(crate) fn flour_spill(commands: &mut Commands, sack: DVec3, spill: DVec3) {
    let cloth = mat(MaterialPreset::Plaster, [0.74, 0.66, 0.52]);
    prop(
        commands,
        "split flour sack",
        Transform::from_translation(sack + DVec3::Y * 0.22)
            .with_rotation(Quat::from_rotation_z(0.25) * Quat::from_rotation_y(0.4)),
        Shape::RoundedCuboid {
            size: [0.42, 0.44, 0.62],
            radius: 0.16,
            segments: 0,
        },
        cloth,
    );
    let flour = StandardMaterial::hex(0xeeeae0).with_roughness(1.0);
    for (i, (dx, dz, r, s)) in [
        (0.0, 0.0, 0.55, 1.0),
        (-0.35, 0.18, 0.32, 0.8),
        (0.3, -0.28, 0.26, 0.7),
        (0.42, 0.25, 0.18, 0.6),
    ]
    .into_iter()
    .enumerate()
    {
        let p = spill + DVec3::new(dx, 0.008 + 0.002 * i as f64, dz);
        let mut e = commands.spawn((
            Name::new("spilt flour"),
            Transform::from_translation(p)
                .with_rotation(Quat::from_rotation_y(i as f32 * 1.1))
                .with_scale(Vec3::new(r, 1.0, r * (0.7 + 0.1 * i as f32))),
            MeshRenderer {
                cast_shadows: false,
                ..MeshRenderer::new(
                    Shape::Cylinder {
                        radius: 1.0,
                        height: 0.012 * s,
                        segments: 24,
                    },
                    flour,
                )
            },
        ));
        if i == 0 {
            e.insert(crate::traces::FlourSpill { radius: 0.7 });
        }
    }
}

/// A drawn shape that nothing collides with (roofs, rails up high, small props).
pub(crate) fn prop(
    commands: &mut Commands,
    name: &str,
    transform: Transform,
    shape: Shape,
    material: StandardMaterial,
) -> Entity {
    commands
        .spawn((
            Name::new(name.to_string()),
            transform,
            MeshRenderer::new(shape, material),
        ))
        .id()
}

/// Window size (width, height) and sill height over the floor, m.
const WINDOW: (f64, f64, f64) = (1.0, 0.95, 1.05);

/// A plaster wall `size` (length, height, thickness) standing on `base` (its middle at floor
/// level), turned `yaw_deg` (0 runs along X), with an open window whose middle is `along` m
/// from the wall's middle: a [`PortalKind::Window`] between the farmhouse (the side `inside`
/// is on) and the outside.
fn window_wall(
    commands: &mut Commands,
    name: &str,
    base: DVec3,
    yaw_deg: f32,
    size: [f32; 3],
    along: f64,
    inside: DVec3,
) {
    let (len, h, t) = (f64::from(size[0]), f64::from(size[1]), f64::from(size[2]));
    let (ww, wh, sill) = WINDOW;
    let rot = Quat::from_rotation_y(yaw_deg.to_radians());
    let place =
        |x: f64, y: f64| base + (rot * Vec3::new(x as f32, 0.0, 0.0)).as_dvec3() + DVec3::Y * y;
    let top = sill + wh;
    // Under the window, over it, and either side of it.
    block(
        commands,
        name,
        place(0.0, sill * 0.5),
        [size[0], sill as f32, size[2]],
        yaw_deg,
        plaster(),
    );
    block(
        commands,
        name,
        place(0.0, (top + h) * 0.5),
        [size[0], (h - top) as f32, size[2]],
        yaw_deg,
        plaster(),
    );
    let left = (along - ww * 0.5) + len * 0.5;
    let right = len * 0.5 - (along + ww * 0.5);
    block(
        commands,
        name,
        place(-len * 0.5 + left * 0.5, sill + wh * 0.5),
        [left as f32, wh as f32, size[2]],
        yaw_deg,
        plaster(),
    );
    block(
        commands,
        name,
        place(len * 0.5 - right * 0.5, sill + wh * 0.5),
        [right as f32, wh as f32, size[2]],
        yaw_deg,
        plaster(),
    );
    // A sill and a lintel (inside the wall: the shell frames the window outside).
    for (y, n) in [(sill, "window sill"), (top, "window lintel")] {
        prop(
            commands,
            n,
            Transform::from_translation(place(along, y)).with_rotation(rot),
            Shape::Cuboid {
                size: [(ww + 0.2) as f32, 0.08, (t - 0.02) as f32],
            },
            dark_wood(),
        );
    }
    // The opening: light and sound pass, people don't. Its front (+Z) faces the room or the
    // outside, as the wall is turned.
    let faces_in = (rot * Vec3::Z).as_dvec3().dot(inside - base) > 0.0;
    let (front, back) = if faces_in {
        (FARMHOUSE.to_string(), String::new())
    } else {
        (String::new(), FARMHOUSE.to_string())
    };
    commands.spawn((
        Name::new(format!("{name} window")),
        Transform::from_translation(place(along, sill + wh * 0.5)).with_rotation(rot),
        Portal {
            kind: PortalKind::Window,
            half_size: Vec2::new((ww * 0.5) as f32, (wh * 0.5) as f32),
            open: 1.0,
            front,
            back,
            ..Default::default()
        },
    ));
}

/// The farmhouse's middle (x, z), its walls' outer size along x and z (measured on the walls'
/// middles), height over its floor and thickness; its doorway's middle along the front.
const FARM_XZ: (f64, f64) = (-8.0, -9.0);
const FARM_SIZE: (f32, f32, f32, f32) = (8.0, 6.0, 2.9, 0.25);
const FARM_DOOR_X: f64 = -1.2;
/// Where the hearth's chimney stands (x, z from the middle): in the back right corner.
const FARM_FLUE: [f64; 2] = [3.3, -2.7];

/// The farmhouse's outside: a thatched cottage of the village fitted round its walls, its
/// door and windows where the room has them, the chimney over the hearth.
pub fn farmhouse_shell() -> HouseSpec {
    let (w, d, h, t) = FARM_SIZE;
    let mut s = cottage::plan(0xfa2e_0001, Vec2::new(w - t, d - t), t, 0.2 + h, true);
    s.door_leaf = false;
    s.glass = false;
    s.shutters = true;
    s.chimney_xz = Some(Vec2::new(FARM_FLUE[0] as f32, FARM_FLUE[1] as f32));
    let (ww, wh, sill) = WINDOW;
    let o = |face, a: f64, b: f64, y0: f64, y1: f64, door| FixedOpening {
        face,
        along: (a as f32, b as f32),
        y: (y0 as f32, y1 as f32),
        door,
        bare: false,
    };
    let win = |face, mid: f64| {
        o(
            face,
            mid - ww * 0.5,
            mid + ww * 0.5,
            0.2 + sill,
            0.2 + sill + wh,
            false,
        )
    };
    s.fixed = vec![
        o(
            Face::Front,
            FARM_DOOR_X - 0.6,
            FARM_DOOR_X + 0.6,
            0.2,
            2.3,
            true,
        ),
        win(Face::Back, 1.2),
        win(Face::Right, 0.0),
    ];
    s
}

/// The farmhouse: plaster walls on a stone footing, a plank floor, a door standing open, a
/// thatched shell round it; inside a table, a bed, a chest and a lamp.
fn farmhouse(commands: &mut Commands) {
    let (cx, cz) = FARM_XZ;
    let (w, d, h, t) = FARM_SIZE;
    let at = |x: f64, y: f64, z: f64| DVec3::new(cx + x, y, cz + z);
    let wall_y = f64::from(h) * 0.5 + 0.2;
    // Footing and floor.
    block(
        commands,
        "farmhouse footing",
        at(0.0, 0.1, 0.0),
        [w + 0.3, 0.2, d + 0.3],
        0.0,
        stone(),
    );
    prop(
        commands,
        "farmhouse floor",
        Transform::from_translation(at(0.0, 0.205, 0.0)),
        Shape::Cuboid {
            size: [w - 0.2, 0.01, d - 0.2],
        },
        wood(),
    );
    let hw = f64::from(w) * 0.5;
    let hd = f64::from(d) * 0.5;
    // Back and side walls; a window in the back wall over the table and one to the east,
    // for the morning sun.
    window_wall(
        commands,
        "farmhouse back wall",
        at(0.0, 0.2, -hd),
        0.0,
        [w, h, t],
        1.2,
        at(0.0, 1.0, 0.0),
    );
    block(
        commands,
        "farmhouse west wall",
        at(-hw, wall_y, 0.0),
        [t, h, d],
        0.0,
        plaster(),
    );
    window_wall(
        commands,
        "farmhouse east wall",
        at(hw, 0.2, 0.0),
        90.0,
        [d, h, t],
        0.0,
        at(0.0, 1.0, 0.0),
    );
    // The front wall with a doorway 1.2 m wide, 2.1 m high, left of middle.
    let door_x = FARM_DOOR_X;
    let door_w = 1.2_f64;
    let left = (door_x - door_w * 0.5) + hw;
    let right = hw - (door_x + door_w * 0.5);
    block(
        commands,
        "farmhouse front wall west",
        at(-hw + left * 0.5, wall_y, hd),
        [left as f32, h, t],
        0.0,
        plaster(),
    );
    block(
        commands,
        "farmhouse front wall east",
        at(hw - right * 0.5, wall_y, hd),
        [right as f32, h, t],
        0.0,
        plaster(),
    );
    block(
        commands,
        "farmhouse lintel",
        at(door_x, 0.2 + 2.1 + (f64::from(h) - 2.1) * 0.5, hd),
        [door_w as f32, h - 2.1, t],
        0.0,
        plaster(),
    );
    // The door, swung open into the room.
    let hinge = at(door_x - door_w * 0.5 + 0.04, 0.2 + 1.05, hd - 0.06);
    prop(
        commands,
        "farmhouse door",
        Transform::from_translation(hinge + DVec3::new(0.3 * 0.5f64.cos() * 1.1, 0.0, -0.55 * 1.0))
            .with_rotation(Quat::from_rotation_y(70f32.to_radians())),
        Shape::Cuboid {
            size: [1.12, 2.08, 0.06],
        },
        dark_wood(),
    );
    // The shell: plinth, frame, plaster, casements, the thatch and the chimney.
    let eaves = 0.2 + f64::from(h);
    let shell = cottage::house(&farmhouse_shell(), false);
    commands.spawn((
        Name::new("farmhouse shell"),
        Transform::from_translation(at(0.0, 0.0, 0.0)),
        Cottage {
            parts: shell.parts,
            look: CottageLook {
                plaster: 2,
                timber: 4,
                roof: 0,
                slate: false,
            },
        },
    ));
    let flue = shell.chimney_top.as_dvec3();
    // Ceiling, so the room is dark under the roof.
    prop(
        commands,
        "farmhouse ceiling",
        Transform::from_translation(at(0.0, eaves - 0.02, 0.0)),
        Shape::Cuboid { size: [w, 0.04, d] },
        wood(),
    );
    // Inside: table and benches, a bed, a hearth stone, a lamp. Drawn as joined timber in
    // their boxes (the boxes stay their colliders).
    let table = block(
        commands,
        "farmhouse table",
        at(1.2, 0.2 + 0.38, -0.6),
        [1.6, 0.76, 0.9],
        0.0,
        wood(),
    );
    joined(commands, table, Kind::Table, [1.6, 0.76, 0.9], 1);
    for (i, z) in [-1.35, 0.15].into_iter().enumerate() {
        let bench = block(
            commands,
            "farmhouse bench",
            at(1.2, 0.2 + 0.22, z),
            [1.5, 0.44, 0.32],
            0.0,
            dark_wood(),
        );
        joined(
            commands,
            bench,
            Kind::Bench,
            [1.5, 0.44, 0.32],
            i as u64 + 2,
        );
    }
    // The bed is drawn to the mattress's height but solid only to 0.3 m, a step: the farmer walks
    // onto it to lie down (the NPC module's paths step up at most 0.4 m).
    // A joined bed frame, its head board to the back wall; the straw tick, bolster and
    // blanket on it are drawn by `farmhouse_dressing`.
    let bed = prop(
        commands,
        "farmhouse bed",
        Transform::from_translation(at(-2.7, 0.2 + 0.15, -1.6)),
        Shape::RoundedCuboid {
            size: [1.0, 0.3, 2.0],
            radius: 0.03,
            segments: 0,
        },
        dark_wood(),
    );
    joined(commands, bed, Kind::Bed, [1.0, 0.3, 2.0], 0);
    commands.spawn((
        Name::new("farmhouse bed frame"),
        Transform::from_translation(at(-2.7, 0.2 + 0.15, -1.6)),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(0.5, 0.15, 1.0)),
    ));
    // The hearth in the back corner: an open fireplace with a kept fire, its smoke up a
    // chimney through the roof.
    let mut b = crate::builder::Builder::at(commands, at(0.0, 0.2, 0.0));
    b.fireplace(
        "farmhouse hearth",
        [3.3, 0.0, -hd + f64::from(t) * 0.5 + 0.3],
        Vec3::Z,
        [0.85, 0.85, 0.6],
        0.175,
        eaves - 0.22,
        // The chimney's top, the shell's flue (this frame is on the floor, 0.2 up).
        [flue.x, flue.y - 0.2, flue.z],
    );
    // The stack as a solid (the shell draws it): from the ceiling to the pots' tops.
    let stack = b.bx(
        "farmhouse chimney",
        [flue.x - 0.27, eaves - 0.2, flue.z - 0.33],
        [flue.x + 0.27, flue.y - 0.2, flue.z + 0.33],
        stone(),
    );
    b.c.entity(stack).remove::<MeshRenderer>();
    // A sack of flour by the west wall, split at the seam: flour spilt over the boards in
    // front of it, which walks on into white prints (crate::traces).
    flour_spill(commands, at(-3.3, 0.2, 1.25), at(-2.7, 0.2, 1.05));
    // A lantern on a chain from the ceiling over the table, lit at dusk and before light.
    let mut b = crate::builder::Builder::at(commands, at(0.0, 0.2, 0.0));
    b.hung_lantern(
        "farmhouse lantern",
        [1.2, 2.05, -0.6],
        crate::lamps::Hook::Chain(eaves - 0.24),
        crate::lamps::lantern(crate::lamps::HALL_LANTERN_LM),
        1.1,
        crate::lamps::LitHours::household(),
    );
    // The room and its door: indoors without a load.
    commands.spawn((
        Name::new("farmhouse room"),
        Transform::from_translation(at(0.0, 0.2 + f64::from(h) * 0.5, 0.0)),
        Room {
            name: FARMHOUSE.into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(w * 0.5 - t, h * 0.5, d * 0.5 - t),
            }],
            indoor: true,
            reverb_s: 0.5,
            exposure_ev: -1.0,
            ..Default::default()
        },
    ));
    commands.spawn((
        Name::new("farmhouse door portal"),
        Transform::from_translation(at(door_x, 0.2 + 1.05, hd)),
        Portal {
            kind: PortalKind::Door,
            half_size: Vec2::new(0.6, 1.05),
            open: 0.8,
            front: String::new(),
            back: FARMHOUSE.into(),
            ..Default::default()
        },
    ));
    // The chest at the foot of the bed.
    container(
        commands,
        "farmhouse chest",
        "Chest",
        "valley_farm_chest",
        at(-2.7, 0.2 + 0.28, 0.0),
        [0.9, 0.56, 0.55],
        90.0,
    );
    // On the table.
    item(
        commands,
        "table knife",
        "kitchen_knife",
        1,
        at(0.9, 0.2 + 0.78, -0.5),
        20.0,
    );
    item(
        commands,
        "table bread",
        "festival_bread",
        1,
        at(1.5, 0.2 + 0.8, -0.7),
        0.0,
    );
    item(
        commands,
        "table apples",
        "apple",
        3,
        at(1.7, 0.2 + 0.8, -0.35),
        0.0,
    );
    // Over the hearth: the old sword.
    item(
        commands,
        "hearth sword",
        "arming_sword",
        1,
        at(3.3, 0.2 + 1.24, -2.35),
        90.0,
    );
    farmhouse_dressing(commands, at(0.0, 0.2, 0.0));
}

/// Draw a box-centered piece as joined timber filling its box ([`FurnitureLook`]).
fn joined(commands: &mut Commands, e: Entity, kind: Kind, size: [f32; 3], seed: u64) {
    commands.entity(e).insert(FurnitureLook {
        kind,
        size: Vec3::from(size),
        seed,
    });
}

/// The farmhouse lived in, in the village's materials, in a frame on its floor's middle:
/// limewash over the plaster, hewn joists, the bed made up, Ostrow's cloak and hat on pegs, a
/// shelf of crocks and bowls, a pot crane and cauldron in the fireplace, logs and a bucket by
/// it, herbs drying, the table laid and a rag rug under it.
fn farmhouse_dressing(commands: &mut Commands, floor: DVec3) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::{FRAC_PI_2, PI};
    let (w, d, h, t) = FARM_SIZE;
    // The walls' inner faces and the ceiling's underside, from the floor's middle.
    let (ix, iz) = (w * 0.5 - t * 0.5, d * 0.5 - t * 0.5);
    let ceiling = h - 0.04;
    let (ww, wh, sill) = WINDOW;
    let (ww, wh, sill) = (ww as f32, wh as f32, sill as f32);
    let seed = 0xfa2e_0d00u64;
    let mut k = Kit::new();
    // Limewash on the four walls, the windows, the door and the fireplace left open.
    let fire = [3.3 - 0.72, 3.3 + 0.72];
    let walls: [(Vec3, f32, f32, Vec<[f32; 4]>); 4] = [
        // Back, from the west corner.
        (
            Vec3::new(-ix, 0.0, -iz + 0.003),
            0.0,
            2.0 * ix,
            vec![
                [ix + 1.2 - ww * 0.5, ix + 1.2 + ww * 0.5, sill, sill + wh],
                [ix + fire[0], 2.0 * ix + 0.01, -0.01, h],
            ],
        ),
        // East, from the back corner: the window in its middle, the fireplace's cheek.
        (
            Vec3::new(ix - 0.003, 0.0, -iz),
            -FRAC_PI_2,
            2.0 * iz,
            vec![
                [iz - ww * 0.5, iz + ww * 0.5, sill, sill + wh],
                [-0.01, 0.7, -0.01, h],
            ],
        ),
        // Front, from the east corner: the doorway.
        (
            Vec3::new(ix, 0.0, iz - 0.003),
            PI,
            2.0 * ix,
            vec![[
                ix - FARM_DOOR_X as f32 - 0.6,
                ix - FARM_DOOR_X as f32 + 0.6,
                -0.01,
                2.1,
            ]],
        ),
        // West, from the front corner.
        (Vec3::new(-ix + 0.003, 0.0, iz), FRAC_PI_2, 2.0 * iz, vec![]),
    ];
    for (i, (at, yaw, len, holes)) in walls.iter().enumerate() {
        k.place(ob::at(*at, *yaw), |k| {
            rk::limewash(k, *len, ceiling, holes, seed ^ i as u64);
        });
    }
    // Joists front to back, clear of the chimney breast in the back east corner.
    k.place(ob::at(Vec3::new(-ix, ceiling, -iz), 0.0), |k| {
        rk::joists(k, 2.0 * ix - 1.4, 2.0 * iz, 0.6, 0.13, seed ^ 8);
    });
    // The bed made up, its head to the back wall.
    let top = crate::builder::MATTRESS as f32;
    let head = -2.6f32;
    k.place(ob::at(Vec3::new(-2.7, 0.3, head), 0.0), |k| {
        rk::straw_tick(k, 0.86, 1.94, top - 0.3, seed ^ 9);
    });
    k.place(ob::at(Vec3::new(-2.7, top - 0.03, head + 0.2), 0.0), |k| {
        rk::bolster(k, 0.78, 0.075);
    });
    k.place(ob::at(Vec3::new(-2.7, top + 0.03, head + 0.4), 0.0), |k| {
        rk::blanket(k, 0.9, 1.5, 0.24, WOOLS[0], seed ^ 10);
    });
    k.place(ob::at(Vec3::new(-2.05, 0.0, -0.35), 0.4), |k| {
        rk::boots(k, true, seed ^ 11);
    });
    // Pegs on the west wall toward the door: his cloak, his hat, a second cloak.
    let (rail0, rail1) = (2.45f32, 0.75f32);
    k.place(ob::at(Vec3::new(-ix + 0.003, 0.0, rail0), FRAC_PI_2), |k| {
        let pegs = rk::peg_rail(k, rail0 - rail1, 1.66, 0.42);
        for (i, &px) in pegs.iter().enumerate() {
            let at = Vec3::new(px, 1.66, 0.12);
            match i % 3 {
                0 => k.place(ob::at(at, 0.0), |k| {
                    rk::cloak(k, 1.0, 0.46, WOOLS[2] * 0.8, seed ^ (20 + i as u64));
                }),
                1 => k.place(ob::at(at + Vec3::Z * -0.02, 0.0), |k| {
                    rk::hat(k, 0.19, WOOLS[1] * 0.6);
                }),
                _ => k.place(ob::at(at, 0.0), |k| {
                    rk::cloak(k, 0.9, 0.42, WOOLS[4] * 0.85, seed ^ (20 + i as u64));
                }),
            }
        }
    });
    // A shelf on the back wall between the bed and the window: crocks, bowls, a plate.
    let shelf_y = 1.62;
    k.place(ob::at(Vec3::new(-1.85, 0.0, -iz), 0.0), |k| {
        rk::shelf(k, 1.4, 0.28, shelf_y);
        let glazes = [
            Vec3::new(0.48, 0.24, 0.13),
            Vec3::new(0.3, 0.36, 0.26),
            Vec3::new(0.56, 0.45, 0.28),
            Vec3::new(0.42, 0.3, 0.2),
        ];
        for (i, (x, r, hgt)) in [
            (0.16, 0.08, 0.26),
            (0.4, 0.07, 0.32),
            (0.64, 0.09, 0.2),
            (0.86, 0.06, 0.18),
        ]
        .into_iter()
        .enumerate()
        {
            k.place(ob::at(Vec3::new(x, shelf_y, 0.14), 0.0), |k| {
                rk::crock(k, r, hgt, glazes[i])
            });
        }
        for j in 0..3 {
            k.place(
                ob::at(Vec3::new(1.08, shelf_y + j as f32 * 0.045, 0.15), j as f32),
                |k| rk::bowl(k, 0.08 - j as f32 * 0.006),
            );
        }
        k.place(ob::at(Vec3::new(1.3, shelf_y, 0.03), 0.0), |k| {
            rk::plate(k, 0.12)
        });
    });
    // In the fireplace: a pot crane on its west cheek, the cauldron over the fire.
    let hearth = 0.175f32;
    k.place(
        ob::at(Vec3::new(3.3 - 0.36, hearth, -iz + 0.32), 0.0),
        |k| {
            let hook = rk::crane(k, 0.66, 0.34);
            k.place(ob::at(hook, 0.0), |k| rk::cauldron(k, 0.14, 0.3));
        },
    );
    // Split logs against the back wall beside the fireplace, a bucket by the east wall.
    k.place(ob::at(Vec3::new(1.9, 0.0, -iz + 0.002), 0.0), |k| {
        rk::log_pile(k, 0.62, 0.55, 0.38, seed ^ 12)
    });
    k.place(ob::at(Vec3::new(3.45, 0.0, -1.7), 0.5), |k| {
        rk::bucket(k, 0.15, 0.3, seed ^ 13)
    });
    // Herbs drying from a joist toward the hearth.
    for (i, (x, z)) in [(2.05f32, -1.9f32), (2.35, -1.75), (2.6, -1.95)]
        .into_iter()
        .enumerate()
    {
        k.place(ob::at(Vec3::new(x, ceiling - 0.14, z), i as f32), |k| {
            rk::herbs(k, seed ^ (30 + i as u64))
        });
    }
    // The table laid at the back side (the bread, knife and apples are things to take).
    let (tx, tz, ty) = (1.2f32, -0.6f32, 0.76f32);
    for (i, along) in [-0.5f32, 0.05].into_iter().enumerate() {
        k.place(ob::at(Vec3::new(tx + along, ty, tz - 0.26), 0.0), |k| {
            rk::bowl(k, 0.075)
        });
        k.place(
            ob::at(Vec3::new(tx + along + 0.18, ty, tz - 0.3), i as f32 + 0.6),
            rk::tankard,
        );
    }
    k.place(ob::at(Vec3::new(tx, 0.0, tz), FRAC_PI_2), |k| {
        rk::rug(k, 1.9, 2.7, seed ^ 14)
    });
    commands.spawn((
        Name::new("farmhouse dressing"),
        Transform::from_translation(floor),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 0,
                roof: 0,
                slate: false,
            },
        },
    ));
}

/// An open shed with hay, a crate of tools and a rope.
fn shed(commands: &mut Commands) {
    let (cx, cz) = (9.0, -8.0);
    let at = |x: f64, y: f64, z: f64| DVec3::new(cx + x, y, cz + z);
    // The solids; the shed is drawn by `shed_timber` round them.
    for (x, z) in [(-2.5, -2.0), (2.5, -2.0), (-2.5, 2.0), (2.5, 2.0)] {
        let post = block(
            commands,
            "shed post",
            at(x, 1.3, z),
            [0.22, 2.6, 0.22],
            0.0,
            dark_wood(),
        );
        commands.entity(post).remove::<MeshRenderer>();
    }
    let back = block(
        commands,
        "shed back wall",
        at(0.0, 1.2, -2.05),
        [5.0, 2.4, 0.08],
        0.0,
        wood(),
    );
    commands.entity(back).remove::<MeshRenderer>();
    shed_timber(commands, Vec3::new(cx as f32, 0.0, cz as f32));
    let hay = StandardMaterial::hex(0xc8a75a).with_roughness(1.0);
    for (i, (x, z)) in [(-1.6, -1.2), (-0.4, -1.3), (-1.0, -1.25)]
        .iter()
        .enumerate()
    {
        let y = if i == 2 { 1.05 } else { 0.4 };
        let bale = prop(
            commands,
            "hay bale",
            Transform::from_translation(at(*x, y, *z))
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            Shape::Cylinder {
                radius: 0.4,
                height: 1.1,
                segments: 0,
            },
            hay,
        );
        // Drawn as the hay heap (`shed_stores`); the bale stays, for the torch to catch.
        commands.entity(bale).remove::<MeshRenderer>();
    }
    container(
        commands,
        "shed crate",
        "Crate",
        "tools_farm",
        at(1.6, 0.3, -1.3),
        [0.8, 0.6, 0.6],
        8.0,
    );
    item(
        commands,
        "shed rope",
        "coil_of_rope",
        1,
        at(0.7, 0.05, -0.8),
        0.0,
    );
    // A chopping block with a hatchet by the shed.
    let chopping = block(
        commands,
        "chopping block",
        at(3.6, 0.3, 1.6),
        [0.6, 0.6, 0.6],
        0.0,
        mat(MaterialPreset::Bark, [0.8, 0.7, 0.6]),
    );
    commands.entity(chopping).remove::<MeshRenderer>();
    shed_stores(commands, Vec3::new(cx as f32, 0.0, cz as f32));
    item(
        commands,
        "block hatchet",
        "hatchet",
        1,
        at(3.6, 0.63, 1.6),
        35.0,
    );
}

/// The well, a barrel by the house, herbs by the fence, a fence round it all, a path.
fn yard(commands: &mut Commands, ground: bool) {
    if ground {
        ground_plane(commands);
    }
    yard_things(commands);
}

/// Grass to the horizon, solid underfoot (alone; in the Valley the land is the ground).
fn ground_plane(commands: &mut Commands) {
    prop(
        commands,
        "ground",
        Transform::default(),
        Shape::Plane {
            size: [600.0, 600.0],
            subdivisions: 1,
        },
        StandardMaterial::preset(MaterialPreset::Grass).with_tint(0.85, 0.95, 0.8),
    );
    commands.spawn((
        Name::new("ground collider"),
        Transform::from_xyz(0.0, -0.5, 0.0),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(300.0, 0.5, 300.0)),
    ));
}

fn yard_things(commands: &mut Commands) {
    // The path from the gate to the door.
    let path = mat(MaterialPreset::Cobblestone, [0.8, 0.78, 0.74]);
    prop(
        commands,
        "path to gate",
        Transform::from_xyz(0.0, 0.01, 8.5),
        Shape::Cuboid {
            size: [1.8, 0.02, 11.0],
        },
        path,
    );
    prop(
        commands,
        "path to door",
        Transform::from_xyz(-4.6, 0.012, 2.4).with_rotation(Quat::from_rotation_y(-0.62)),
        Shape::Cuboid {
            size: [1.8, 0.02, 10.4],
        },
        path,
    );
    // The well.
    let (wx, wz) = (4.0, 0.5);
    let well = block(
        commands,
        "well",
        DVec3::new(wx, 0.4, wz),
        [1.7, 0.8, 1.7],
        0.0,
        stone(),
    );
    commands.entity(well).remove::<MeshRenderer>();
    prop(
        commands,
        "well water",
        Transform::from_xyz(wx, 0.45, wz),
        Shape::Cylinder {
            radius: 0.58,
            height: 0.01,
            segments: 0,
        },
        StandardMaterial::hex(0x10181c).with_roughness(0.05),
    );
    item(
        commands,
        "well herbs",
        "herbs",
        2,
        DVec3::new(wx - 1.3, 0.04, wz + 0.9),
        0.0,
    );
    // A barrel of food by the house.
    container(
        commands,
        "yard barrel",
        "Barrel",
        "food_farm",
        DVec3::new(-2.9, 0.45, -5.4),
        [0.7, 0.9, 0.7],
        0.0,
    );
    // The fence: posts every 2 m round 32 x 28 m, two rails, a gate gap in front, one on the
    // east side facing the sheepfold's gate and one at the back toward the old paddock.
    let (x0, x1, z0, z1) = (-16.0_f64, 16.0_f64, -14.0_f64, 14.0_f64);
    let post = mat(MaterialPreset::Bark, [0.75, 0.65, 0.55]);
    let rail = dark_wood();
    let mut posts = Vec::new();
    let mut x = x0;
    while x <= x1 + 1e-6 {
        posts.push(DVec3::new(x, 0.0, z0));
        if x.abs() > 1.6 {
            posts.push(DVec3::new(x, 0.0, z1));
        }
        x += 2.0;
    }
    let fold_z = crate::sheepfold::FOLD.z;
    let mut z = z0 + 2.0;
    while z < z1 - 1e-6 {
        posts.push(DVec3::new(x0, 0.0, z));
        if (z - fold_z).abs() > 1.0 {
            posts.push(DVec3::new(x1, 0.0, z));
        }
        z += 2.0;
    }
    for p in &posts {
        let e = block(
            commands,
            "fence post",
            *p + DVec3::Y * 0.6,
            [0.14, 1.2, 0.14],
            0.0,
            post,
        );
        commands.entity(e).remove::<MeshRenderer>();
    }
    // Rails: whole sides, the front in two halves either side of the gate.
    // The east gap: from the post before the fold's gate to the one after it.
    let (g0, g1) = (fold_z - 2.0, fold_z + 2.0);
    // The back gap: between the posts at x 0 and 2, behind the yard toward the paddock.
    let rails: [(DVec3, f32, f32); 7] = [
        (DVec3::new(x0 * 0.5, 0.0, z0), -x0 as f32, 0.0),
        (
            DVec3::new((2.0 + x1) * 0.5, 0.0, z0),
            (x1 - 2.0) as f32,
            0.0,
        ),
        (DVec3::new(x0, 0.0, 0.0), 28.0, 90.0),
        (DVec3::new(x1, 0.0, (z0 + g0) * 0.5), (g0 - z0) as f32, 90.0),
        (DVec3::new(x1, 0.0, (g1 + z1) * 0.5), (z1 - g1) as f32, 90.0),
        (DVec3::new(-8.8, 0.0, z1), 14.4, 0.0),
        (DVec3::new(8.8, 0.0, z1), 14.4, 0.0),
    ];
    for (c, len, yaw) in rails {
        for y in [0.5, 1.0] {
            let e = block(
                commands,
                "fence rail",
                c + DVec3::Y * y,
                [len, 0.09, 0.06],
                yaw,
                rail,
            );
            commands.entity(e).remove::<MeshRenderer>();
        }
    }
    yard_timber(
        commands,
        &posts,
        &rails,
        Vec3::new(wx as f32, 0.0, wz as f32),
    );
    // Firewood stacked against the house.
    for i in 0..3 {
        prop(
            commands,
            "firewood",
            Transform::from_xyz(-12.6, 0.2 + f64::from(i) * 0.36, -5.2)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            Shape::Cylinder {
                radius: 0.18,
                height: 1.6,
                segments: 0,
            },
            mat(MaterialPreset::Bark, [0.7, 0.6, 0.5]),
        );
    }
}

/// The farm's look in the village's materials: the outbuilding kit's pieces gathered into one
/// [`Cottage`] in the farm's frame (moved to the site with the rest).
fn spawn_kit(commands: &mut Commands, name: &str, k: showcase::outbuilding::Kit) {
    commands.spawn((
        Name::new(name.to_string()),
        Transform::default(),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 4,
                roof: 0,
                slate: false,
            },
        },
    ));
}

/// The shed at `c`: braced posts on stone pads, a boarded back up to the roof, a tiled
/// lean-to falling to the open front on its rafters.
fn shed_timber(commands: &mut Commands, c: Vec3) {
    use showcase::outbuilding::{self as ob, BoardWall, Kit, LeanRoof, PostRow, RoofTop};
    let mut k = Kit::new();
    let (eaves, top) = (Vec2::new(2.45, 2.45), Vec2::new(-2.4, 3.05));
    let line = |z: f32| eaves.y + (z - eaves.x) * (top.y - eaves.y) / (top.x - eaves.x);
    for (z, seed) in [(2.0f32, 1u64), (-2.0, 2)] {
        k.place(ob::at(c + Vec3::Z * z, 0.0), |k| {
            ob::post_row(
                k,
                &PostRow {
                    xs: vec![-2.5, 2.5],
                    y_top: line(z),
                    post: 0.22,
                    plate: Vec2::new(0.2, 0.24),
                    braces: true,
                    seed: 0x5ead_0000 + seed,
                },
            );
        });
    }
    // Turned round so its battens face out behind.
    k.place(ob::at(c - Vec3::Z * 2.05, std::f32::consts::PI), |k| {
        ob::board_wall(
            k,
            &BoardWall {
                len: 5.0,
                t: 0.1,
                bottom: 0.0,
                top: (line(-2.1), line(-2.1)),
                faces: [true, true],
                seed: 0x5ead_0003,
            },
        );
    });
    k.place(ob::at(c, 0.0), |k| {
        ob::lean_roof(
            k,
            &LeanRoof {
                x: (-2.85, 2.85),
                eaves,
                top,
                rafters: true,
                top_edge: RoofTop::Board,
                seed: 0x5ead_0004,
            },
        );
    });
    spawn_kit(commands, "shed timber", k);
}

/// What the shed keeps, at `c`: a heap of hay against its back (where the bales' solids are),
/// straw trodden over its floor, a hay fork against the boards, two sacks by the tool crate,
/// and the chopping block as a sawn stump with chips round it.
fn shed_stores(commands: &mut Commands, c: Vec3) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::{roomkit as rk, tradekit as tk};
    let mut k = Kit::new();
    k.place(ob::at(c + Vec3::new(-1.0, 0.0, -1.15), 0.3), |k| {
        tk::haycock(k, 0.95, 1.4, 0x5ead_0101)
    });
    k.place(ob::at(c + Vec3::new(-0.4, 0.0, -0.5), 0.0), |k| {
        rk::straw_litter(k, 3.4, 2.4, 380, 0x5ead_0102)
    });
    k.place(ob::at(c + Vec3::new(0.35, 0.0, -1.98), 0.0), |k| {
        tk::pitchfork(k, 1.75, 0x5ead_0103)
    });
    for (i, (x, z, yaw)) in [(2.35f32, -1.55f32, 0.4f32), (2.0, -0.95, -0.6)]
        .into_iter()
        .enumerate()
    {
        k.place(ob::at(c + Vec3::new(x, 0.0, z), yaw), |k| {
            rk::sack(k, 0.42, 0.62, 0x5ead_0110 + i as u64)
        });
    }
    ob::log_post(&mut k, c + Vec3::new(3.6, 0.0, 1.6), 0.6, 0.3, 0x5ead_0120);
    spawn_kit(commands, "shed stores", k);
}

/// The fence as split-log posts and riven rails from post to post, and the well as a round
/// stone head under a little ridged roof on two posts, with its windlass.
fn yard_timber(commands: &mut Commands, posts: &[DVec3], rails: &[(DVec3, f32, f32)], well: Vec3) {
    use showcase::outbuilding::{self as ob, Kit, LeanRoof, RoofTop, RoundWall};
    let mut k = Kit::new();
    for (i, p) in posts.iter().enumerate() {
        ob::log_post(&mut k, p.as_vec3(), 1.22, 0.075, 0xfe2c_0000 + i as u64);
    }
    let mut seed = 0xfe2c_8000u64;
    for &(c, len, yaw) in rails {
        let yaw = yaw.to_radians();
        let d = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let n = (len / 2.0).round().max(1.0) as usize;
        let step = len / n as f32;
        for y in [0.5f32, 1.0] {
            for i in 0..n {
                seed += 1;
                let jitter = |s: u64| (engine::core::math::hash01(s as i64, 0, 0, 7) - 0.5) * 0.06;
                let a = c.as_vec3()
                    + d * (-len * 0.5 + i as f32 * step - 0.08)
                    + Vec3::Y * (y + jitter(seed));
                let b = c.as_vec3()
                    + d * (-len * 0.5 + (i + 1) as f32 * step + 0.08)
                    + Vec3::Y * (y + jitter(seed + 7919));
                ob::rail(&mut k, a, b, 0.07, 0.1, seed);
            }
        }
    }
    // The well head, its posts, beam, windlass and roof, built about the well's middle.
    k.place(ob::at(well, 0.0), |k| {
        ob::round_wall(
            k,
            &RoundWall {
                r: 0.85,
                t: 0.28,
                bottom: -0.2,
                top: 0.72,
                coping: true,
                seed: 0xfe2c_0100,
            },
        );
        for x in [-0.72f32, 0.72] {
            ob::log_post(
                k,
                Vec3::new(x, 0.0, 0.0),
                2.12,
                0.07,
                0xfe2c_0200 + (x > 0.0) as u64,
            );
        }
        ob::rail(
            k,
            Vec3::new(-0.8, 2.1, 0.0),
            Vec3::new(0.8, 2.1, 0.0),
            0.1,
            0.12,
            0xfe2c_0203,
        );
        ob::rail(
            k,
            Vec3::new(-0.68, 1.45, 0.0),
            Vec3::new(0.68, 1.45, 0.0),
            0.14,
            0.14,
            0xfe2c_0204,
        );
        for (yaw, top_edge) in [(0.0, RoofTop::Ridge), (std::f32::consts::PI, RoofTop::Open)] {
            k.place(ob::at(Vec3::ZERO, yaw), |k| {
                ob::lean_roof(
                    k,
                    &LeanRoof {
                        x: (-1.0, 1.0),
                        eaves: Vec2::new(0.8, 2.0),
                        top: Vec2::new(0.0, 2.48),
                        rafters: true,
                        top_edge,
                        seed: 0xfe2c_0300,
                    },
                );
            });
        }
    });
    spawn_kit(commands, "yard timber and stone", k);
}

/// Something lying in the world to pick up.
fn item(commands: &mut Commands, name: &str, id: &str, count: u32, at: DVec3, yaw_deg: f32) {
    commands.spawn((
        Name::new(name.to_string()),
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw_deg.to_radians())),
        WorldItem::new(id, count),
        stage_id(name),
        Saved,
    ));
}

/// A container whose contents are rolled from `list` the first time it is opened.
fn container(
    commands: &mut Commands,
    name: &str,
    label: &str,
    list: &str,
    center: DVec3,
    size: [f32; 3],
    yaw_deg: f32,
) {
    let e = block(commands, name, center, size, yaw_deg, wood());
    commands
        .entity(e)
        .insert((ItemContainer::with_loot(label, list), stage_id(name), Saved));
    if let Some(kind) = Kind::from_name(name) {
        joined(commands, e, kind, size, 1);
    }
}

/// Builds the farm at the [`Site`] (`Startup`).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let before: std::collections::HashSet<Entity> = world.query::<Entity>().iter(world).collect();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        yard(&mut commands, !site.valley);
        farmhouse(&mut commands);
        shed(&mut commands);
        crate::farmer::build(&mut commands);
    }
    queue.apply(world);
    if site.origin != DVec3::ZERO {
        // Everything the farm built is a root in its frame: moved to the site.
        let built: Vec<Entity> = world
            .query::<Entity>()
            .iter(world)
            .filter(|e| !before.contains(e))
            .collect();
        for e in built {
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation += site.origin;
            }
        }
    }
    // The fold and the tavern are built in the world's frame (the sheep keep a world point as
    // home).
    crate::sheepfold::build(world);
    crate::tavern::build(world);
    crate::halfbell::build(world);
    crate::mill::build(world);
    crate::barrow::build(world);
    crate::cave::build(world);
    crate::archery::build(world);
    crate::village::build(world);
    // The stocks and the market cross on the West End green (stocks.rs).
    crate::stocks::build(world);
    // The street players' pitches and the hawkers' stops along the lane (street.rs).
    crate::street::build(world);
    // The dancing ground behind the shrine, for the rest day's dance (dancing.rs).
    crate::dancing::build(world);
    // The chapel beyond it and its churchyard, for the rest day's service, weddings and
    // funerals (chapel.rs).
    crate::chapel::build(world);
    // The fire pit on the green between them, lit of a dry evening (firepit.rs).
    crate::firepit::build(world);
    // A cook stand by each cottage door and the benches under the front windows, for
    // the households' suppers out of doors (suppers.rs).
    crate::suppers::build(world);
    // A building plot by the east road past the bakery, where the neighbours raise a
    // timber frame in a morning (raising.rs).
    crate::raising::build(world);
    // The West End beggar's pitch by the chapel porch, his bed and seat in it (alms.rs).
    crate::alms::build(world);
    // The street players' pitches on the market square and their bench seats (busking.rs).
    crate::busking::build(world);
    // The market cutpurse's lean by the square's south-east oak (cutpurse.rs).
    crate::cutpurse::build(world);
}

/// Trees round the yard alone, from the foliage module (after its plugin has started); the
/// Valley has its own woods. The West End's trees either way.
pub fn plant_trees(world: &mut World) {
    crate::village::plant_trees(world);
    crate::chapel::plant_trees(world);
    if world.get_resource::<Site>().is_some_and(|s| s.valley) {
        return;
    }
    let species = ["oak", "birch", "beech", "rowan", "alder", "spruce", "hazel"];
    let mut n = 0u32;
    for ring in 0..2 {
        let count = if ring == 0 { 14 } else { 20 };
        for i in 0..count {
            n += 1;
            let jitter = ((n as f64 * 12.9898).sin() * 43_758.545).fract();
            let a = (i as f64 + jitter * 0.6) / count as f64 * std::f64::consts::TAU;
            let r = 31.0 + ring as f64 * 14.0 + jitter * 7.0;
            let at = [a.cos() * r, 0.0, a.sin() * r];
            // Keep the view from the gate open, and the sheepfold clear.
            if at[2] > 0.0 && at[0].abs() < 9.0 {
                continue;
            }
            let fold = crate::sheepfold::FOLD;
            let [fx, fz] = crate::sheepfold::FOLD_HALF;
            if (at[0] - fold.x).abs() < fx + 4.0 && (at[2] - fold.z).abs() < fz + 4.0 {
                continue;
            }
            // And the flock's way out to its pasture.
            if crate::sheepfold::on_the_flocks_way(DVec3::from_array(at)) {
                continue;
            }
            let s = species[(n as usize * 7 + ring) % species.len()];
            let _ = engine::core::registry::call_api(
                world,
                "foliage.plant",
                serde_json::json!({"species": s, "at": at, "size": 0.75 + jitter * 0.25}),
            );
        }
    }
}

/// Whether a point (the farm's frame) is inside the farmhouse's walls.
pub fn in_farmhouse(p: DVec3) -> bool {
    (p.x + 8.0).abs() < 3.9 && (p.z + 9.0).abs() < 2.9 && p.y < 3.4
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The footprints the editor's map draws (assets/rpg/footprints.json) are what is built;
    /// `rpg --footprints assets/rpg/footprints.json` writes them again.
    #[test]
    fn the_footprints_file_is_what_the_game_builds() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/rpg/footprints.json"
        );
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            file,
            footprints(&Site::VALLEY),
            "run rpg --footprints {path}"
        );
        assert_eq!(
            file["buildings"][7]["center"],
            serde_json::json!([75.0, 70.0]),
            "the tavern"
        );
    }
}
